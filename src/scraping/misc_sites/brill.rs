use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::scraping::html_scraper::souper;
use md_curation::content_processor::details::model::Detail;
use md_curation::content_processor::footnote::helper::define_footnotes_near_use;
use md_curation::file::{MdFile, Metadata};
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::path::Path;

pub fn fix_footnote_refs_html(html: &str) -> String {
    let re = Regex::new(r#"(?is)<a\b[^>]*href="([^"]*)"[^>]*>\s*<sup\b[^>]*>.*?</sup>\s*</a>"#).unwrap();
    re.replace_all(html, |c: &regex::Captures| {
        format!("[^{}]", c[1].replace('#', ""))
    })
    .into_owned()
}

pub fn get_footnote_def_md(html: &str) -> Result<String, String> {
    let doc = Html::parse_fragment(html);
    let mut sel = Selector::parse(".tableWrapFoot>div").unwrap();
    let mut divs: Vec<_> = doc.select(&sel).collect();
    if divs.is_empty() {
        sel = Selector::parse(".footnoteGroup>div").unwrap();
        divs = doc.select(&sel).collect();
    }
    let mut mds = Vec::new();
    for div in divs {
        let id = div.value().attr("id").unwrap_or("");
        let mut inner = div.html();
        inner = Regex::new(r"(?is)<(?:sup|a)\b[^>]*>.*?</(?:sup|a)>")
            .unwrap()
            .replace(&inner, "")
            .into_owned();
        let md = get_md_with_pandoc(&inner, Some("html"), None)?;
        let indented: String = md
            .lines()
            .map(|l| format!("    {l}\n"))
            .collect();
        mds.push(format!("[^{id}]:\n\n{indented}"));
    }
    Ok(mds.join("\n\n"))
}

pub fn get_devanaagarii_page_md(core_html: &str, comment_detail: &Detail) -> Result<String, String> {
    let fixed = fix_footnote_refs_html(core_html);
    let mut md = get_md_with_pandoc(&fixed, Some("html"), None)?;
    md = md.replace("\\[", "[").replace("\\]", "]").replace("\\|", "|");
    md = sanscript::transliterate_named(&md, "iast", "devanagari").unwrap_or(md);
    md = md.replace("।।", "॥");
    let prastuti = Detail::new(Some("विश्वास-प्रस्तुतिः".to_string()), md.clone())
        .to_md_html(None)
        .map_err(|e| e.to_string())?;
    let comm = comment_detail.to_md_html(None).map_err(|e| e.to_string())?;
    let core = Detail::new(Some("मूलम्".to_string()), md)
        .to_md_html(None)
        .map_err(|e| e.to_string())?;
    Ok(format!("{prastuti}\n\n{comm}\n\n{core}"))
}

pub fn get_two_page_md(two_page_html: &str) -> Result<String, String> {
    let doc = Html::parse_fragment(two_page_html);
    let td_sel = Selector::parse("table td").unwrap();
    let tds: Vec<_> = doc.select(&td_sel).collect();
    let (core_html, comm_htmls) = if tds.len() <= 1 {
        (String::new(), tds.into_iter().map(|t| t.html()).collect::<Vec<_>>())
    } else {
        (tds[0].html(), vec![tds[1].html()])
    };
    let mut comment_md = String::new();
    for ch in comm_htmls {
        let fixed = fix_footnote_refs_html(&ch);
        let md = get_md_with_pandoc(&fixed, Some("html"), None)?;
        comment_md = if comment_md.is_empty() {
            md.trim().to_string()
        } else {
            format!("{}\n\n{comment_md}", md.trim())
        };
    }
    let comment_detail = Detail::new(Some("Broo".to_string()), comment_md);
    let core_md = get_devanaagarii_page_md(&core_html, &comment_detail)?;
    let fn_def = get_footnote_def_md(two_page_html)?;
    let combined = format!("{core_md}\n\n{fn_def}");
    define_footnotes_near_use(&combined, false).map_err(|e| e.to_string())
}

pub fn dump_chapter(url: &str, dest_path: &Path, dry_run: bool, overwrite: bool) -> Result<(), String> {
    if dest_path.exists() && !overwrite {
        return Ok(());
    }
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let title = souper::title_from_element(&doc, Some("h1.title"), "");
    let two_sel = Selector::parse("#chapterBody div.tableWrap").unwrap();
    let two_divs: Vec<_> = doc.select(&two_sel).collect();
    let content = if two_divs.is_empty() {
        let body_sel = Selector::parse("#chapterBody").unwrap();
        let ch_html = doc.select(&body_sel).next().map(|e| e.html()).unwrap_or(html);
        let fixed = fix_footnote_refs_html(&ch_html);
        let mut c = get_md_with_pandoc(&fixed, Some("html"), None)?
            .replace("\\[", "[")
            .replace("\\]", "]");
        c.push_str("\n\n");
        c.push_str(&get_footnote_def_md(&ch_html)?);
        define_footnotes_near_use(&c, false).map_err(|e| e.to_string())?
    } else {
        let mut parts = Vec::new();
        for d in two_divs {
            parts.push(get_two_page_md(&d.html())?);
        }
        parts.join("\n\n")
    };
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title));
    let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())
}
