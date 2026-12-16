use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::scraping::html_scraper::souper;
use curation_utils::scraping::BrowserSession;
use fancy_regex::Regex as FRegex;
use md_curation::file::{MdFile, Metadata};
use md_curation::library::combination;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::path::Path;
use url::Url;

pub fn get_article(url: &str) -> Result<(String, String), String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let h1_sel = Selector::parse("h1").unwrap();
    let title = doc
        .select(&h1_sel)
        .next()
        .map(|e| e.text().collect::<Vec<_>>().join(""))
        .unwrap_or_default();
    let f_sel = Selector::parse("article .field").unwrap();
    let c_html = doc
        .select(&f_sel)
        .next()
        .map(|e| e.html())
        .unwrap_or_default();
    let mut content = get_md_with_pandoc(&c_html, Some("html"), None)?;
    content = content.replace("\\|\\|", "॥").replace("\\|", "।");
    content = FRegex::new(r"\n(>[^\n]+)>(?=\n)")
        .unwrap()
        .replace_all(&content, "\n$1  ")
        .replace(" > ", " ");
    content = Regex::new(r"\[\\\[(\d+)\\\]\]\([^\)]+?\)")
        .unwrap()
        .replace_all(&content, "[^$1]")
        .into_owned();
    content = Regex::new(r"(\n\[\^\d+\])")
        .unwrap()
        .replace_all(&content, "$1:")
        .into_owned();
    content = format!("[[{title}\tSource: [prekshaa]({url})]]\n\n{content}");
    content = Regex::new(r"</?div[^>]*>")
        .unwrap()
        .replace_all(&content, "")
        .into_owned();
    Ok((content, title))
}

pub fn dump_series(
    dest_path: &Path,
    url: &str,
    title: Option<&str>,
    dry_run: bool,
) -> Result<(), String> {
    let browser = BrowserSession::new_chrome(true).map_err(|e| e.to_string())?;
    let html = browser
        .scroll_until_stable(Some(url), 2.0, "body", None, 3, 120.0)
        .map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse("#block-system-main .views-field-title a").unwrap();
    let base = Url::parse("https://www.prekshaa.in/").unwrap();
    let mut urls: Vec<String> = doc
        .select(&sel)
        .filter_map(|a| a.value().attr("href"))
        .filter_map(|h| base.join(h).ok().map(|u| u.to_string()))
        .collect();
    urls.reverse();

    let is_single_file = dest_path.to_string_lossy().ends_with(".md");
    let mut combined = format!("Source: [prekshaa series]({url})");
    let mut resolved_title = title.map(str::to_string);
    let cont_re = Regex::new(r"\n[^\n]+To be continued[^\n]+\n").unwrap();
    let fn_re = Regex::new(r"\[\^(\d+)\]").unwrap();

    for (index, page_url) in urls.iter().enumerate() {
        let dest_file = dest_path.join(format!("{}.md", page_url.rsplit('/').next().unwrap_or("page")));
        if !is_single_file && dest_file.exists() {
            continue;
        }
        let (mut pc, pt) = get_article(page_url)?;
        if resolved_title.is_none() {
            resolved_title = Some(pt.clone());
        }
        pc = fn_re
            .replace_all(&pc, format!("\n[^{}.$1]", index + 1).as_str())
            .into_owned();
        pc = cont_re.replace_all(&pc, "").into_owned();
        if is_single_file {
            combined.push_str("\n\n");
            combined.push_str(&pc);
        } else {
            let mut meta = Metadata::new();
            meta.insert("title".to_string(), Value::String(pt));
            let mut mf = MdFile::new(dest_file.to_string_lossy().into_owned(), None);
            mf.dump_to_file(&meta, &pc, dry_run, false)
                .map_err(|e| e.to_string())?;
        }
    }
    if is_single_file {
        let mut meta = Metadata::new();
        meta.insert(
            "title".to_string(),
            Value::String(resolved_title.unwrap_or_default()),
        );
        let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
        mf.dump_to_file(&meta, &combined, dry_run, false)
            .map_err(|e| e.to_string())?;
    } else {
        combination::combine_parts(&dest_path.to_string_lossy(), "*.md", dry_run)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
