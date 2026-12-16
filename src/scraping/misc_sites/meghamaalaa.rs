use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::sanskrit::fixer::{fix_bad_anunaasikas, fix_bad_visargas, fix_bad_vyanjanaantas};
use crate::scraping::html_scraper::souper;
use curation_utils::file_helper::get_storage_name;
use md_curation::content_processor::{section_helper, space_helper, transliterate};
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::arrangement;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::path::Path;

pub fn fix_text(text: &str, source_script: &str) -> String {
    let mut s = text.replace("\\|", "।");
    s = Regex::new(r"।।+").unwrap().replace_all(&s, "॥").into_owned();
    if source_script == "devanagari" {
        s = s
            .replace('ळ', "ल")
            .replace(':', "ः")
            .replace('s', "ऽ")
            .replace('ॆ', "े")
            .replace('ॊ', "ो");
        s = fix_bad_anunaasikas(&s);
        s = fix_bad_visargas(&s);
        s = fix_bad_vyanjanaantas(&s);
    } else if source_script.starts_with("tamil") {
        s = Regex::new(r"\*\*([²³⁴₂₃₄])\*\*")
            .unwrap()
            .replace_all(&s, "$1")
            .replace("श्रिय:", "श्रियः")
            .replace("&nbsp;", "");
        s = Regex::new(r"[sS]").unwrap().replace_all(&s, "ऽ").into_owned();
        s = transliterate(&s, source_script, "devanagari").unwrap_or(s);
    }
    s = Regex::new(r"</?div[^>]*>").unwrap().replace_all(&s, "").into_owned();
    s = Regex::new(r"\*\*ः").unwrap().replace_all(&s, "ः**").into_owned();
    s = section_helper::bold_to_headings(&s, 2, true).unwrap_or(s);
    s = space_helper::fix_markup(&s);
    s = Regex::new(r"\n[^\n]+Audio Archive[^\n]+\n").unwrap().replace_all(&s, "").into_owned();
    Regex::new(r"\n{3,}").unwrap().replace_all(&s, "\n\n").into_owned()
}

pub fn get_text(url: &str, source_script: &str) -> Result<(String, String), String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let tsel = Selector::parse("h1.elementor-heading-title").unwrap();
    let title = doc
        .select(&tsel)
        .next()
        .map(|e| fix_text(&e.text().collect::<Vec<_>>().join(""), source_script))
        .ok_or_else(|| format!("Can't grok title for {url}"))?;
    let csel = Selector::parse(".elementor-widget-theme-post-content .elementor-widget-container").unwrap();
    let c_html = doc
        .select(&csel)
        .next()
        .map(|e| e.html())
        .unwrap_or_default();
    let md = get_md_with_pandoc(&c_html, Some("html"), None)?;
    Ok((title, fix_text(md.trim(), source_script)))
}

pub fn dump_text(
    url: &str,
    dest_path: &Path,
    source_script: &str,
    overwrite: bool,
    dry_run: bool,
) -> Result<(), String> {
    if dest_path.exists() && !overwrite {
        return Ok(());
    }
    let (title, content) = get_text(url, source_script)?;
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title));
    let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())
}

pub fn dump_series(
    url: &str,
    dest_path: &Path,
    start_index: Option<usize>,
    end_index: Option<usize>,
    source_script: &str,
    overwrite: bool,
) -> Result<(), String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse(".related-posts-meghamala a").unwrap();
    let starts_num = Regex::new(r"^\d+").unwrap();
    for (idx0, a) in doc.select(&sel).enumerate() {
        let index = idx0 + 1;
        if start_index.is_some_and(|s| index < s) || end_index.is_some_and(|e| index > e) {
            continue;
        }
        let ltxt: String = a.text().collect();
        let mut fname = format!(
            "{}.md",
            get_storage_name(ltxt.trim(), Some(source_script), Some(20), "", false)
                .unwrap_or_else(|_| format!("{index:02}"))
        );
        if !starts_num.is_match(&fname) {
            fname = format!("{index:02}b_{fname}");
        }
        fname = fname.replace("_.", ".");
        if let Some(href) = a.value().attr("href") {
            dump_text(href, &dest_path.join(fname), source_script, overwrite, false)?;
        }
    }
    if let Some(p) = dest_path.parent() {
        let _ = arrangement::fix_index_files(
            &p.to_string_lossy(),
            FrontmatterType::Toml,
            None,
            false,
            false,
        );
    }
    Ok(())
}
