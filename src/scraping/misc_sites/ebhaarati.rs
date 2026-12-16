use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::scraping::html_scraper::souper;
use curation_utils::file_helper::get_storage_name;
use curation_utils::scraping::BrowserSession;
use fancy_regex::Regex as FRegex;
use md_curation::content_processor::footnote::helper::{
    define_footnotes_near_use, inline_comments_to_footnotes, REF_PATTERN,
};
use md_curation::content_processor::ocr_helper::misc_sanskrit_typos;
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::arrangement;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use url::Url;

pub const BASE_URL: &str = "https://www.ebharatisampat.in/";
pub const DEST_DIR: &str = "/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/ebhAratI-sampat";

pub fn remove_dummy_lines(text: &str) -> String {
    let mut s = Regex::new(r"\n[^\n]*include/loader\.gif[^\n]*\n")
        .unwrap()
        .replace_all(text, "\n")
        .into_owned();
    s = Regex::new(r"\n\*\*End Of Book\*\*\n*")
        .unwrap()
        .replace_all(&s, "\n")
        .into_owned();
    s
}

pub fn fix_footnotes(content: &str) -> Result<String, String> {
    let mut c = Regex::new(r"\]\(http://\u{0952} *")
        .unwrap()
        .replace_all(content, "](")
        .into_owned();
    let old = c.clone();
    c = Regex::new(r"!\[\]\(([^\)]+?)\)")
        .unwrap()
        .replace_all(&c, r#"<MISSING_FIG href="$1"/>"#)
        .into_owned();
    c = FRegex::new(&format!(r"({REF_PATTERN})\("))
        .unwrap()
        .replace_all(&c, "$1 (")
        .into_owned();
    c = inline_comments_to_footnotes(&c, r"(?<=\])\(((?!https?://|mailto:)[^\n\)]+?)\)")
        .map_err(|e| e.to_string())?;
    if c != old {
        c = define_footnotes_near_use(&c, false).map_err(|e| e.to_string())?;
        c = FRegex::new(r"\[([^\]]+)\](?=\[\^)")
            .unwrap()
            .replace_all(&c, "$1")
            .into_owned();
    }
    Ok(c)
}

pub fn get_article(url: &str, browser: &BrowserSession, scroll_pause: f64) -> Result<Option<(String, String)>, String> {
    let html = browser
        .scroll_until_stable(Some(url), scroll_pause, "#content", None, 3, 1500.0)
        .map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let tsel = Selector::parse("li.title").unwrap();
    let Some(t_el) = doc.select(&tsel).next() else {
        return Ok(None);
    };
    let title = t_el.text().collect::<Vec<_>>().join("");
    let csel = Selector::parse("div.page-content").unwrap();
    let c_html: String = doc.select(&csel).map(|e| e.html()).collect::<Vec<_>>().join("\n");
    let mut content = get_md_with_pandoc(&c_html, Some("html-native_divs-native_spans"), None)?;
    content = misc_sanskrit_typos(&content, false);
    content = remove_dummy_lines(&content);
    content = Regex::new(r"\n +").unwrap().replace_all(&content, "\n").into_owned();
    content = FRegex::new(r"\n(>[^\n]+)>(?=\n)")
        .unwrap()
        .replace_all(&content, "\n$1  ")
        .replace(" > ", " ");
    content = fix_footnotes(&content)?;
    content = format!("[[{title}\tSource: [EB]({url})]]\n\n{content}");
    Ok(Some((content, title)))
}

pub fn get_metadata(url: &str) -> Result<HashMap<String, String>, String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse(".product__info__main h5").unwrap();
    let split_re = Regex::new(r"\s*:\s*").unwrap();
    let mut meta = HashMap::new();
    for el in doc.select(&sel) {
        let txt = el.text().collect::<Vec<_>>().join("");
        let parts: Vec<&str> = split_re.split(&txt).collect();
        if parts.is_empty() {
            continue;
        }
        let key = parts[0].trim().to_lowercase();
        let mut val = parts[1..].join(":").trim().to_string();
        if sanscript::detect(&val).as_str() == "devanagari" {
            val = misc_sanskrit_typos(&val, false);
        }
        meta.insert(key, val);
    }
    let bsel = Selector::parse(".wn__single__product a#btn").unwrap();
    if let Some(btn) = doc.select(&bsel).next() {
        if let Some(href) = btn.value().attr("href") {
            if let Ok(u) = Url::parse(BASE_URL).and_then(|b| b.join(href)) {
                meta.insert("source_url".to_string(), u.to_string());
            }
        }
    }
    Ok(meta)
}

pub fn dump_article(
    url: &str,
    outfile_path: &Path,
    browser: &BrowserSession,
    title_prefix: &str,
    metadata: &HashMap<String, String>,
    dry_run: bool,
) -> Result<bool, String> {
    let Some((page_content, page_title)) = get_article(url, browser, 5.0)? else {
        return Ok(false);
    };
    let file_path = if outfile_path.to_string_lossy().ends_with(".md") {
        outfile_path.to_path_buf()
    } else {
        let sname = get_storage_name(&page_title, Some("devanagari"), None, "", false)
            .map_err(|e| e.to_string())?;
        outfile_path.join(format!("{sname}.md"))
    };
    let mut meta = Metadata::new();
    for (k, v) in metadata {
        meta.insert(k.clone(), Value::String(v.clone()));
    }
    meta.insert(
        "title".to_string(),
        Value::String(format!("{title_prefix} {page_title}").trim().to_string()),
    );
    let mut mf = MdFile::new(file_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &page_content, dry_run, false)
        .map_err(|e| e.to_string())?;
    if let Some(gp) = file_path.parent().and_then(|p| p.parent()) {
        let _ = arrangement::fix_index_files(
            &gp.to_string_lossy(),
            FrontmatterType::Toml,
            None,
            false,
            dry_run,
        );
    }
    Ok(true)
}
