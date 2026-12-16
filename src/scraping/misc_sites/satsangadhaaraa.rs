use curation_utils::scraping::BrowserSession;
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::{arrangement, metadata_helper};
use scraper::{Html, Selector};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub fn dump_text(browser: &BrowserSession, url: &str, out_path: &Path, overwrite: bool) -> Result<(), String> {
    if !overwrite && out_path.exists() {
        return Ok(());
    }
    browser.get(url).map_err(|e| e.to_string())?;
    let html = browser.page_source().map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let sam_sel = Selector::parse("div.sam").unwrap();
    let mut els: Vec<_> = doc.select(&sam_sel).collect();
    if els.is_empty() {
        let tbl_sel = Selector::parse("table").unwrap();
        if let Some(last_tbl) = doc.select(&tbl_sel).last() {
            els.push(last_tbl);
        }
    }
    if let Some(p) = out_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let mut text = format!("[[Source: [SS]({url})]]\n\n");
    for el in els {
        let t = el.text().collect::<Vec<_>>().join("");
        text.push_str(&t.replace('\n', "  \n"));
        text.push('\n');
    }
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(String::new()));
    let mut mf = MdFile::new(out_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &text, false, false)
        .map_err(|e| e.to_string())?;
    metadata_helper::set_title_from_filename(&mut mf, None, true, false, None)
        .map_err(|e| e.to_string())
}

pub fn dump_book(browser: &BrowserSession, init_url: &str, out_path: &Path, overwrite: bool) -> Result<(), String> {
    browser.get(init_url).map_err(|e| e.to_string())?;
    let html = browser.page_source().map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let div_sel = Selector::parse("div").unwrap();
    let a_sel = Selector::parse("a").unwrap();
    let mut part_urls = Vec::new();
    for div in doc.select(&div_sel) {
        let is_links = div.value().attr("class").is_some_and(|c| c.contains("Links"));
        let is_left = div.value().attr("id").is_some_and(|id| id.contains("left"));
        if is_links || is_left {
            for a in div.select(&a_sel) {
                if let Some(href) = a.value().attr("href") {
                    part_urls.push(href.to_string());
                }
            }
        }
    }
    for url in part_urls {
        let stem = url.rsplit('/').next().unwrap_or("part").split('.').next().unwrap_or("part");
        dump_text(browser, &url, &out_path.join(format!("{stem}.md")), overwrite)?;
    }
    if let Some(gp) = out_path.parent().and_then(|p| p.parent()) {
        let _ = arrangement::fix_index_files(
            &gp.to_string_lossy(),
            FrontmatterType::Toml,
            None,
            false,
            false,
        );
    }
    Ok(())
}
