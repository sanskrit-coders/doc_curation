use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::scraping::html_scraper::souper;
use curation_utils::file_helper::{clear_bad_chars, get_storage_name};
use md_curation::content_processor::section_helper;
use md_curation::file::{MdFile, Metadata};
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use std::path::Path;
use url::Url;

pub const BASE_URL: &str = "https://sambhashanasandesha.in";

pub fn get_title(div: ElementRef<'_>) -> String {
    let doc = Html::parse_fragment(&div.html());
    let paras = souper::get_tags_matching_first_css(&doc, &["h1", "h2", "h3", "h4", "h5", "h6", "p"]);
    let mut parts: Vec<String> = paras
        .iter()
        .take_while(|el| el.value().name().to_lowercase().starts_with('h'))
        .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
        .collect();
    if parts.is_empty() {
        parts = paras
            .iter()
            .take_while(|el| el.value().attr("style") == Some("text-align:center"))
            .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
            .collect();
    }
    if parts.is_empty() {
        parts = paras
            .iter()
            .take_while(|el| el.value().attr("style") == Some("strong"))
            .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
            .collect();
    }
    if parts.is_empty() {
        parts = paras
            .iter()
            .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
            .collect();
    }
    clear_bad_chars(&parts.join(" "))
        .chars()
        .take(30)
        .collect()
}

pub fn dump_month(url: &str, dest_path_month: &Path) -> Result<(), String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse("#showData>div").unwrap();
    let divs: Vec<_> = doc.select(&sel).collect();
    if divs.is_empty() {
        return Ok(());
    }
    for (idx, div) in divs.into_iter().enumerate() {
        let title = format!("{:02} {}", idx + 1, get_title(div));
        let sname = get_storage_name(&title, Some("devanagari"), Some(20), "", false)
            .unwrap_or_else(|_| format!("{:02}", idx + 1));
        let dest = dest_path_month.join(format!("{sname}.md"));
        if dest.exists() {
            continue;
        }
        let mut content = get_md_with_pandoc(&div.html(), Some("html"), None)?;
        content = content.replace(':', "ः");
        content = section_helper::fix_headers(&content, "2").unwrap_or(content);
        let mut meta = Metadata::new();
        meta.insert("title".to_string(), Value::String(title));
        let mut mf = MdFile::new(dest.to_string_lossy().into_owned(), None);
        mf.dump_to_file(&meta, &content, false, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn dump_year(year: usize, dest_path: &Path) -> Result<(), String> {
    let url = format!("{BASE_URL}/months?year={year}");
    let html = souper::get_html(&url)?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse("a").unwrap();
    let base = Url::parse(BASE_URL).unwrap();
    let month_urls: Vec<String> = doc
        .select(&sel)
        .filter(|a| a.text().collect::<Vec<_>>().join("").trim() == "Unicode")
        .filter_map(|a| a.value().attr("href"))
        .filter_map(|h| base.join(h).ok().map(|u| u.to_string()))
        .collect();
    let n = month_urls.len();
    for (idx, murl) in month_urls.into_iter().enumerate() {
        dump_month(&murl, &dest_path.join(year.to_string()).join(format!("{:02}", n - idx)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_title() {
        let html = "<div id='a'><h1>परीक्षा लेखः</h1><p>विषयः अस्ति।</p></div>";
        let doc = Html::parse_fragment(html);
        let sel = Selector::parse("#a").unwrap();
        let div = doc.select(&sel).next().unwrap();
        assert_eq!(get_title(div), "परीक्षा लेखः");
    }
}

