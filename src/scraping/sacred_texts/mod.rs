pub mod para_translation;

use crate::scraping::html_scraper::souper;
use md_curation::content_processor::footnote::helper::define_footnotes_near_use;
use md_curation::file::{MdFile, Metadata};
use md_curation::library::metadata_helper;
use regex::Regex;
use sanscript::extras::sacred_texts_scheme;
use scraper::{Html, Node, Selector};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub fn get_text_from_node<'a>(node: scraper::ElementRef<'a>) -> String {
    let mut out = String::new();
    let el = node.value();
    let name = el.name();
    if name == "i" {
        let txt: String = node
            .children()
            .map(|ch| match ch.value() {
                Node::Text(t) => t.to_string(),
                _ => scraper::ElementRef::wrap(ch).map(get_text_from_node).unwrap_or_default(),
            })
            .collect();
        if txt.chars().count() <= 2 {
            out.push_str(&sacred_texts_scheme::decode_italicized_text(&txt));
        } else {
            out.push_str(&format!("_{txt}_"));
        }
    } else if name == "br" {
        out.push_str("  \n");
    } else {
        for ch in node.children() {
            match ch.value() {
                Node::Text(t) => out.push_str(t),
                Node::Element(ce) => {
                    if ce.name() == "p" {
                        out.push_str("\n\n");
                    }
                    if let Some(er) = scraper::ElementRef::wrap(ch) {
                        out.push_str(&get_text_from_node(er));
                    }
                }
                _ => {}
            }
        }
    }
    sacred_texts_scheme::decode_nonitalicized(&out)
}

pub fn get_footnote_definitions(footnote_html: &str) -> BTreeMap<String, String> {
    let frag = Html::parse_fragment(footnote_html);
    let p_sel = Selector::parse("p").unwrap();
    let a_sel = Selector::parse("a").unwrap();
    let mut defs: BTreeMap<String, String> = BTreeMap::new();
    let mut prev: Option<String> = None;
    for p in frag.select(&p_sel) {
        let anchors: Vec<_> = p.select(&a_sel).collect();
        if anchors.len() < 2 {
            continue;
        }
        let fid = anchors[0].value().attr("name").map(|s| s.trim().to_string());
        let first_a_html = anchors[0].html();
        let p_inner = p.inner_html().replacen(&first_a_html, "", 1);
        let p_doc = Html::parse_fragment(&p_inner);
        let def = get_text_from_node(p_doc.root_element()).trim().to_string();
        if let Some(id) = fid {
            defs.insert(id.clone(), def);
            prev = Some(id);
        } else if let Some(ref pid) = prev {
            defs.entry(pid.clone()).or_default().push_str(&def);
        }
    }
    defs
}

pub fn get_footnote_def_text(footnote_html: &str) -> String {
    let mut out = String::new();
    for (id, def) in get_footnote_definitions(footnote_html) {
        out.push_str(&format!("\n\n[^{id}]: {def}"));
    }
    out.replace('—', " - ")
}

pub fn get_content(html: &str) -> Result<String, String> {
    let hr_re = Regex::new(r"(?i)<hr\b[^>]*/?>").unwrap();
    let parts: Vec<&str> = hr_re.split(html).collect();
    let (main_part, fn_part) = if let Some(fn_idx) = parts.iter().position(|p| p.contains("Footnote")) {
        (parts.get(fn_idx.saturating_sub(1)).copied().unwrap_or(""), Some(parts[fn_idx]))
    } else if parts.len() > 1 {
        (parts[parts.len() - 2], None)
    } else {
        (parts.first().copied().unwrap_or(""), None)
    };

    let marker_re = Regex::new(r#"(?is)<a\b[^>]*href="([^"]*)"[^>]*>\s*<font\b[^>]*size=['"]?1['"]?[^>]*>.*?</font>\s*</a>"#).unwrap();
    let main_fixed = marker_re
        .replace_all(main_part, |caps: &regex::Captures| {
            let id = caps[1].replace('#', "");
            format!("[^{id}]")
        })
        .into_owned();
    let doc = Html::parse_fragment(&main_fixed);
    let mut content_out = get_text_from_node(doc.root_element());
    if let Some(fp) = fn_part {
        content_out.push_str(&get_footnote_def_text(fp));
    }
    content_out = define_footnotes_near_use(&content_out, false).map_err(|e| e.to_string())?;
    let nl_re = Regex::new(r"\n\n+").unwrap();
    Ok(nl_re.replace_all(&content_out, "\n\n").into_owned())
}

pub fn title_from_element(doc: &Html, css: &str, prefix: &str) -> String {
    let Ok(sel) = Selector::parse(css) else {
        return String::new();
    };
    let titles: Vec<String> = doc
        .select(&sel)
        .map(|el| get_text_from_node(el.into()))
        .filter(|t| t.trim() != "Footnotes")
        .collect();
    if titles.is_empty() {
        format!("{prefix} UNKNOWN_TITLE").trim().to_string()
    } else {
        format!("{prefix} {}", titles.join(" ")).trim().to_string()
    }
}

pub fn dump(url: &str, outfile_path: &Path, dry_run: bool, overwrite: bool) -> Result<Option<Html>, String> {
    if !overwrite && outfile_path.exists() {
        return Ok(None);
    }
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let full_title = title_from_element(&doc, "h3,h4", "");
    let title = metadata_helper::title_from_text(&full_title, 3, Some(30), None, true, Some("iast"))
        .ok()
        .flatten()
        .unwrap_or_else(|| full_title.clone());
    let mut content = get_content(&html)?;
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title.clone()));
    if full_title != title {
        meta.insert("full_title".to_string(), Value::String(full_title.clone()));
        content = format!("{full_title}\n\n{content}");
    }
    let mut mf = MdFile::new(outfile_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())?;
    let _ = metadata_helper::prepend_file_index_to_title(&mut mf, "iast", dry_run);
    Ok(Some(doc))
}
