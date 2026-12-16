use super::footnote_extractor;
use crate::scraping::html_scraper::souper;
use md_curation::content_processor::footnote::helper::define_footnotes_near_use;
use md_curation::file::{MdFile, Metadata};
use regex::Regex;
use scraper::{Html, Node, Selector};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn get_content(doc: &Html) -> Result<String, String> {
    let para_sel = Selector::parse("#scontent > p").unwrap();
    let multi_num_re = Regex::new(r"\d+\. ").unwrap();
    let para_num_re = Regex::new(r"^(\d[^ \[\.]*)").unwrap();
    let mut content_out = String::new();

    for para in doc.select(&para_sel) {
        let ptxt: String = para.text().collect();
        if multi_num_re.find_iter(ptxt.trim()).count() > 2 {
            continue;
        }
        if let Some(cap) = para_num_re.captures(ptxt.trim()) {
            let pt = &cap[1];
            let hdr = if let Ok(n) = pt.parse::<usize>() {
                format!("{n:02}")
            } else {
                pt.to_string()
            };
            content_out.push_str(&format!("## {hdr}\n"));
        }
        for child in para.children() {
            match child.value() {
                Node::Text(t) => content_out.push_str(t),
                Node::Element(el) if el.name() == "sup" => {
                    let s: String = scraper::ElementRef::wrap(child)
                        .map(|er| er.text().collect::<Vec<_>>().join(""))
                        .unwrap_or_default();
                    content_out.push_str(&format!(" {} ", s.replace('[', "[^")));
                }
                _ => {}
            }
        }
        content_out.push_str("\n\n");
    }
    content_out.push_str(&footnote_extractor(doc));
    content_out = define_footnotes_near_use(&content_out, false).map_err(|e| e.to_string())?;
    Ok(content_out.replace('—', " - "))
}

pub fn dump(url: &str, outfile_path: &Path, dry_run: bool) -> Result<Option<Html>, String> {
    if outfile_path.exists() {
        return Ok(None);
    }
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let content = get_content(&doc)?;
    let title = souper::title_from_element(&doc, Some("h1"), "");
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title));
    let mut mf = MdFile::new(outfile_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())?;
    Ok(Some(doc))
}

pub fn dump_serially(
    start_url: &str,
    base_dir: &Path,
    dest_path_maker: &dyn Fn(&str, &Path) -> PathBuf,
    dry_run: bool,
) -> Result<(), String> {
    let mut next_url = Some(start_url.to_string());
    while let Some(url) = next_url {
        let dest = dest_path_maker(&url, base_dir);
        let doc = match dump(&url, &dest, dry_run)? {
            Some(d) => d,
            None => Html::parse_document(&souper::get_html(&url)?),
        };
        next_url = souper::anchor_url_from_soup_css(
            &doc,
            "div.order-3 a",
            "https://www.wisdomlib.org/",
            None,
        );
    }
    Ok(())
}
