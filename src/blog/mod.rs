//! Port of `doc_curation.blog` — HTML/RSS/JSON blog scraping and archiving.

pub mod blogspot;
pub mod json_importer;
pub mod rss;
pub mod substack;
pub mod targets;
pub mod util;
pub mod wordpress;

use chrono::NaiveDate;
use curation_utils::file_helper::{clean_file_path, get_storage_name};
use curation_utils::scraping::{self, BrowserSession};
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::{self as md_library, metadata_helper};
use md_curation::utils::text_utils;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::ebook::pandoc_helper;
use util::{is_valid_article_date, parse_date_flexible};

pub const DEFAULT_ENTRY_CSS: &[&str] = &[
    "div.entry-content",
    "div.entrybody",
    "div.post-entry",
    "div.post",
    "div.available-content",
    "div.entry",
    "div.main",
    "div.card-body",
];

pub fn replace_iframes_with_links_html(html: &str) -> String {
    let iframe_re = Regex::new(r"(?is)<iframe\b([^>]*)>.*?</iframe>|<iframe\b([^>]*)/?>").unwrap();
    let src_re = Regex::new(r#"(?i)\bsrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).unwrap();
    iframe_re
        .replace_all(html, |caps: &regex::Captures| {
            let attrs = caps
                .get(1)
                .or_else(|| caps.get(2))
                .map(|m| m.as_str())
                .unwrap_or("");
            if let Some(sc) = src_re.captures(attrs) {
                let src = sc
                    .get(1)
                    .or_else(|| sc.get(2))
                    .or_else(|| sc.get(3))
                    .map(|m| m.as_str().trim())
                    .unwrap_or("");
                if !src.is_empty() {
                    return format!(r#"<a href="{src}">Embedded video: {src}</a>"#);
                }
            }
            String::new()
        })
        .into_owned()
}

pub fn get_tags_matching_first_css(doc: &Html, css_selector_list: &[&str]) -> Vec<String> {
    for sel_str in css_selector_list {
        if let Ok(sel) = Selector::parse(sel_str) {
            let matches: Vec<String> = doc.select(&sel).map(|el| el.inner_html()).collect();
            if !matches.is_empty() {
                return matches;
            }
        }
    }
    Vec::new()
}

pub fn extract_post_html_from_str(
    raw_html: &str,
    entry_css_list: Option<&[&str]>,
) -> (Option<String>, Html) {
    let doc = Html::parse_document(raw_html);
    let css = entry_css_list.unwrap_or(DEFAULT_ENTRY_CSS);
    let divs = get_tags_matching_first_css(&doc, css);
    if divs.is_empty() {
        return (None, doc);
    }
    let joined = divs.join("\n\n");
    let cleaned = replace_iframes_with_links_html(&joined);
    (Some(cleaned), doc)
}

pub fn fetch_html(url: &str, browser: Option<&BrowserSession>) -> Result<String, String> {
    if let Some(drv) = browser {
        return drv
            .scroll_until_stable(Some(url), 2.0, "body", None, 3, 60.0)
            .map_err(|e| e.to_string());
    }
    let resp = scraping::get_url_backoffed(url, "GET", 30.0, false)
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&resp.status_code) {
        return Err(format!("HTTP {} for {url}", resp.status_code));
    }
    Ok(resp.text)
}

pub fn get_post_html(
    url: &str,
    entry_css_list: Option<&[&str]>,
    browser: Option<&BrowserSession>,
) -> (Option<String>, Option<Html>) {
    let Ok(raw_html) = fetch_html(url, browser) else {
        return (None, None);
    };
    let (post_html, doc) = extract_post_html_from_str(&raw_html, entry_css_list);
    (post_html, Some(doc))
}

pub fn get_post_metadata(doc: &Html) -> (Option<NaiveDate>, Option<String>) {
    let mut title: Option<String> = None;
    for sel_str in [".post-title", ".entry-title", "h1", "h2", ".card-header", "h3", "h4"] {
        if let Ok(sel) = Selector::parse(sel_str) {
            if let Some(el) = doc.select(&sel).next() {
                let txt = el
                    .text()
                    .collect::<Vec<_>>()
                    .join("\n")
                    .replace('\u{a0}', " ")
                    .trim()
                    .to_string();
                if !txt.is_empty() {
                    title = Some(txt);
                    break;
                }
            }
        }
    }

    let mut date: Option<NaiveDate> = None;

    // 1. JSON-LD
    if let Ok(sel) = Selector::parse("script[type='application/ld+json']") {
        for tag in doc.select(&sel) {
            let txt: String = tag.text().collect();
            if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                let mut candidates = Vec::new();
                match &val {
                    Value::Object(map) => {
                        candidates.push(val.clone());
                        if let Some(Value::Array(g)) = map.get("@graph") {
                            candidates.extend(g.iter().cloned());
                        }
                    }
                    Value::Array(arr) => candidates.extend(arr.iter().cloned()),
                    _ => {}
                }
                for item in candidates {
                    for field in ["datePublished", "dateCreated", "dateModified"] {
                        if let Some(ds) = item.get(field).and_then(|v| v.as_str()) {
                            if let Some(d) = parse_date_flexible(ds) {
                                if is_valid_article_date(d) {
                                    date = Some(d);
                                    break;
                                }
                            }
                        }
                    }
                    if date.is_some() {
                        break;
                    }
                }
            }
            if date.is_some() {
                break;
            }
        }
    }

    // 2b. Substack embedded script post_date
    if date.is_none() {
        let pd_re = Regex::new(r#""post_date"\s*:\s*"([^"]+)""#).unwrap();
        if let Ok(sel) = Selector::parse("script") {
            for tag in doc.select(&sel) {
                let txt: String = tag.text().collect();
                if txt.contains("post_date") {
                    if let Some(caps) = pd_re.captures(&txt) {
                        if let Some(d) = parse_date_flexible(&caps[1]) {
                            if is_valid_article_date(d) {
                                date = Some(d);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. HTML head meta tags
    if date.is_none() {
        for sel_str in [
            "meta[property='article:published_time']",
            "meta[name='publication_date']",
            "meta[name='publish-date']",
            "meta[property='og:pubdate']",
            "meta[property='article:modified_time']",
            "meta[property='og:updated_time']",
        ] {
            if let Ok(sel) = Selector::parse(sel_str) {
                for tag in doc.select(&sel) {
                    if let Some(content) = tag.value().attr("content") {
                        if let Some(d) = parse_date_flexible(content) {
                            if is_valid_article_date(d) {
                                date = Some(d);
                                break;
                            }
                        }
                    }
                }
            }
            if date.is_some() {
                break;
            }
        }
    }

    // 4. <time> and CSS selectors
    if date.is_none() {
        let mut matched_strs = Vec::new();
        if let Ok(sel) = Selector::parse("time") {
            for el in doc.select(&sel) {
                if let Some(dt) = el.value().attr("datetime") {
                    matched_strs.push(dt.to_string());
                } else {
                    matched_strs.push(el.text().collect::<Vec<_>>().join(" "));
                }
            }
        }
        if matched_strs.is_empty() {
            for sel_str in [".entry-date", ".post-date", ".published", "div.card-body>center"] {
                if let Ok(sel) = Selector::parse(sel_str) {
                    for el in doc.select(&sel) {
                        if let Some(dt) = el.value().attr("datetime") {
                            matched_strs.push(dt.to_string());
                        } else {
                            matched_strs.push(el.text().collect::<Vec<_>>().join(" "));
                        }
                    }
                    if !matched_strs.is_empty() {
                        break;
                    }
                }
            }
        }
        for s in matched_strs {
            if let Some(d) = parse_date_flexible(&s) {
                if is_valid_article_date(d) {
                    date = Some(d);
                    break;
                }
            }
        }
    }

    // 5. Fallback regex on article / .post text
    if date.is_none() {
        for sel_str in ["article", ".post"] {
            if let Ok(sel) = Selector::parse(sel_str) {
                if let Some(el) = doc.select(&sel).next() {
                    let txt = el.text().collect::<Vec<_>>().join("\n");
                    if let Some((y, m, d)) = util::extract_date_with_regex(&txt) {
                        if let Some(nd) = NaiveDate::from_ymd_opt(y, m, d) {
                            if is_valid_article_date(nd) {
                                date = Some(nd);
                            }
                        }
                    }
                    break;
                }
            }
        }
    }

    (date, title)
}

pub fn file_name_from_url(url: &str, max_title_length: Option<usize>) -> String {
    let parsed = url::Url::parse(url).ok();
    let mut post_id = if let Some(u) = &parsed {
        let parts: Vec<&str> = u.path().split('/').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            u.host_str().unwrap_or("post").to_string()
        } else {
            percent_encoding::percent_decode_str(parts[parts.len() - 1])
                .decode_utf8_lossy()
                .into_owned()
        }
    } else {
        url.rsplit('/').next().unwrap_or("post").to_string()
    };
    let html_re = Regex::new(r"(?i)\.html?$").unwrap();
    post_id = html_re.replace(&post_id, "").into_owned();
    let storage = get_storage_name(&post_id, None, max_title_length, "auto", false)
        .unwrap_or(post_id);
    format!("{storage}.md")
}

pub fn get_file_path(date: Option<NaiveDate>, dir_path: &Path, file_name: &str) -> PathBuf {
    let trail_re = Regex::new(r"_+(\.md)$").unwrap();
    let norm_name = trail_re.replace(file_name, "$1").into_owned();
    let raw = match date {
        None => dir_path.join("undated").join(norm_name),
        Some(d) => dir_path.join(format!(
            "{}/{}_{}",
            d.format("%Y/%m"),
            d.format("%Y-%m-%d"),
            norm_name
        )),
    };
    let cleaned = clean_file_path(&raw.to_string_lossy());
    PathBuf::from(cleaned)
}

#[allow(clippy::too_many_arguments)]
pub fn scrape_post_markdown(
    url: &str,
    dir_path: &Path,
    max_title_length: usize,
    dry_run: bool,
    entry_css_list: Option<&[&str]>,
    browser: Option<&BrowserSession>,
    date_override: Option<NaiveDate>,
    title_override: Option<&str>,
    undated: bool,
) -> bool {
    let ym_re = Regex::new(r"/(\d{4})/(\d{2})/").unwrap();
    let ymd_re = Regex::new(r"(\d{4})/(\d{2})/(\d{2})").unwrap();

    if let (Some(d_ov), Some(t_ov)) = (date_override, title_override) {
        if !ym_re.is_match(url) {
            let st = get_storage_name(t_ov, None, Some(max_title_length), "auto", false)
                .unwrap_or_else(|_| t_ov.to_string());
            let fname = format!("{st}.md");
            if get_file_path(Some(d_ov), dir_path, &fname).exists() {
                return true;
            }
        }
    }

    let mut post_html: Option<String> = None;
    let mut date_obj: Option<NaiveDate> = None;
    let mut title: Option<String> = None;
    let file_name: String;

    if ym_re.is_match(url) {
        file_name = file_name_from_url(url, Some(max_title_length));
        if let Some(c) = ymd_re.captures(url) {
            date_obj = NaiveDate::parse_from_str(
                &format!("{}-{}-{}", &c[1], &c[2], &c[3]),
                "%Y-%m-%d",
            )
            .ok();
        } else if let Some(c) = ym_re.captures(url) {
            date_obj = NaiveDate::parse_from_str(
                &format!("{}-{}-01", &c[1], &c[2]),
                "%Y-%m-%d",
            )
            .ok();
        }
    } else {
        let (ph, doc_opt) = get_post_html(url, entry_css_list, browser);
        let Some(doc) = doc_opt else {
            return false;
        };
        post_html = ph;
        let (d, t) = get_post_metadata(&doc);
        date_obj = d;
        title = title_override.map(|s| s.to_string()).or(t);
        let Some(ref tit) = title else {
            return false;
        };
        let st = get_storage_name(tit, None, Some(max_title_length), "auto", false)
            .unwrap_or_else(|_| tit.clone());
        file_name = format!("{st}.md");
    }

    if date_override.is_some() {
        date_obj = date_override;
    }
    if undated {
        date_obj = None;
    }
    if let Some(d) = date_obj {
        if !is_valid_article_date(d) {
            date_obj = None;
        }
    }

    let mut file_path = get_file_path(date_obj, dir_path, &file_name);
    if file_path.exists() {
        return post_html.is_some();
    }

    if post_html.is_none() {
        let (ph, doc_opt) = get_post_html(url, entry_css_list, browser);
        let (Some(ph_str), Some(doc)) = (ph, doc_opt) else {
            return false;
        };
        post_html = Some(ph_str);
        let (d_alt, t) = get_post_metadata(&doc);
        title = title_override.map(|s| s.to_string()).or(t);
        let d_effective = date_override.or(d_alt);
        if let Some(da) = d_effective {
            if is_valid_article_date(da) {
                date_obj = Some(da);
                file_path = get_file_path(date_obj, dir_path, &file_name);
            }
        }
    }

    let Some(ref title_str) = title else {
        return false;
    };
    if file_path.exists() {
        return post_html.is_some();
    }

    let short_title = text_utils::title_from_text(title_str, 5, None, true, None, None)
        .ok()
        .flatten()
        .unwrap_or_else(|| title_str.clone());
    let full_title = text_utils::title_from_text(title_str, 50, Some(200), true, None, None)
        .ok()
        .flatten()
        .unwrap_or_else(|| title_str.clone());
    let mut metadata = Metadata::new();
    metadata.insert("title".into(), Value::String(short_title));
    metadata.insert("full_title".into(), Value::String(full_title));
    metadata.insert("upstream_url".into(), Value::String(url.to_string()));
    if let Some(d) = date_obj {
        metadata.insert("date".into(), Value::String(d.format("%Y-%m-%d").to_string()));
    }
    let html_body = post_html.as_deref().unwrap_or("");
    let Ok(md_body) = pandoc_helper::get_md_with_pandoc(html_body, Some("html"), None) else {
        return false;
    };
    let fixed = util::fix_special_markup(&md_body);
    let content = format!("Source: [here]({url}).\n\n{title_str}\n\n{fixed}");
    let mut md_file = MdFile::new(file_path.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
    let _ = md_file.dump_to_file(&metadata, &content, dry_run, false);
    post_html.is_some()
}

#[allow(clippy::too_many_arguments)]
pub fn scrape_index_from_anchors<F, A>(
    url: &str,
    dir_path: &Path,
    article_scraper: &F,
    browser: Option<&BrowserSession>,
    entry_css_list: Option<&[&str]>,
    anchor_css_list: Option<&[&str]>,
    anchor_filter: &A,
    urlpattern: Option<&str>,
    delay_secs: Option<f64>,
    dry_run: bool,
) where
    F: Fn(&str, &Path, bool) -> bool,
    A: Fn(&scraper::ElementRef<'_>) -> bool,
{
    if dir_path.is_dir() {
        if let Ok(files) = md_library::get_md_files_from_path(&dir_path.to_string_lossy(), "**/*.md", None) {
            for mut mf in files {
                let _ = metadata_helper::truncate_file_name(&mut mf, 50 + "2020-02-10_".len(), dry_run);
            }
        }
    }
    let (post_html, doc_opt) = get_post_html(url, entry_css_list, browser);
    let Some(doc) = doc_opt else {
        return;
    };
    let base_url = url::Url::parse(url).ok();
    let pat_re = urlpattern.and_then(|p| Regex::new(p).ok());

    let anchor_doc = if anchor_css_list.is_some() {
        post_html.as_deref().map(Html::parse_document)
    } else {
        None
    };
    let scan_doc = anchor_doc.as_ref().unwrap_or(&doc);
    let selectors = anchor_css_list.unwrap_or(&[".entry-title a", "h1.title a", "h2 a", "h3 a"]);

    let mut processed = HashSet::new();
    for sel_str in selectors {
        let Ok(sel) = Selector::parse(sel_str) else {
            continue;
        };
        for anchor in scan_doc.select(&sel) {
            let Some(href) = anchor.value().attr("href") else {
                continue;
            };
            if href.contains("share=") {
                continue;
            }
            if let Some(ref re) = pat_re {
                if !re.is_match(href) {
                    continue;
                }
            }
            let post_url = base_url
                .as_ref()
                .and_then(|b| b.join(href).ok())
                .map(|u| u.to_string())
                .unwrap_or_else(|| href.to_string());
            if !processed.insert(post_url.clone()) {
                continue;
            }
            if !anchor_filter(&anchor) {
                continue;
            }
            if post_url != url {
                let ok = article_scraper(&post_url, dir_path, dry_run);
                if ok {
                    if let Some(d) = delay_secs {
                        std::thread::sleep(Duration::from_secs_f64(d));
                    }
                }
            }
        }
    }

    if let Ok(prev_sel) = Selector::parse(".nav-previous a[href]") {
        if let Some(prev) = doc.select(&prev_sel).next() {
            if let Some(href) = prev.value().attr("href") {
                if let Some(d) = delay_secs {
                    std::thread::sleep(Duration::from_secs_f64(d));
                }
                let next_url = base_url
                    .as_ref()
                    .and_then(|b| b.join(href).ok())
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| href.to_string());
                scrape_index_from_anchors(
                    &next_url,
                    dir_path,
                    article_scraper,
                    browser,
                    entry_css_list,
                    anchor_css_list,
                    anchor_filter,
                    urlpattern,
                    delay_secs,
                    dry_run,
                );
            }
        }
    }
}

pub fn organize_by_date(dir_path: &Path, dry_run: bool) -> Result<(), String> {
    let md_files = md_library::get_md_files_from_path(&dir_path.to_string_lossy(), "**/*.md", None)
        .map_err(|e| e.to_string())?;
    for mut mf in md_files {
        let (meta, _) = mf.read().map_err(|e| e.to_string())?;
        let Some(date_val) = meta.get("date") else {
            continue;
        };
        let date_str = match date_val {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let parts: Vec<&str> = date_str.split('-').collect();
        if parts.len() < 2 {
            continue;
        }
        let sub_path = parts[..parts.len() - 1].join("/");
        let fname = Path::new(&mf.file_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("post.md");
        let new_path = dir_path.join(sub_path).join(format!("{date_str}_{fname}"));
        if new_path == Path::new(&mf.file_path) {
            continue;
        }
        if !dry_run {
            if let Some(parent) = new_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::rename(&mf.file_path, &new_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_name_from_url() {
        assert_eq!(
            file_name_from_url("https://koenraadelst.blogspot.com/2021/06/resume-spring-2021.html", Some(50)),
            "resume-spring-2021.md"
        );
    }

    #[test]
    fn test_replace_iframes_with_links_html() {
        let out = replace_iframes_with_links_html(r#"<p>Hi</p><iframe src="https://youtu.be/abc"></iframe>"#);
        assert!(out.contains(r#"<a href="https://youtu.be/abc">Embedded video: https://youtu.be/abc</a>"#));
    }

    #[test]
    fn test_get_post_metadata_json_ld() {
        let html = r#"<html><head><script type="application/ld+json">{"datePublished":"2024-03-15T10:00:00Z"}</script></head><body><h1>Title Here</h1></body></html>"#;
        let doc = Html::parse_document(html);
        let (d, t) = get_post_metadata(&doc);
        assert_eq!(d, NaiveDate::from_ymd_opt(2024, 3, 15));
        assert_eq!(t.as_deref(), Some("Title Here"));
    }
}
