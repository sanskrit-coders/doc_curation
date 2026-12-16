//! Port of `doc_curation.blog.rss`.

use chrono::NaiveDate;
use curation_utils::scraping;
use md_curation::file::{MdFile, Metadata};
use md_curation::library;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use super::util::parse_date_flexible;
use super::{file_name_from_url, get_file_path};
use crate::ebook::pandoc_helper;

/// Derive the RSS feed URL from a Medium profile or publication URL.
pub fn get_rss_url(profile_url: &str) -> String {
    let base_url = profile_url.trim_end_matches('/');
    if base_url.contains("medium.com/@") {
        let parts: Vec<&str> = base_url.split('/').collect();
        if let Some(username) = parts.iter().find(|p| p.starts_with('@')) {
            return format!("https://medium.com/feed/{}", username);
        }
    } else if base_url.contains(".medium.com") {
        return format!("{}/feed", base_url);
    }
    format!("{}/feed", base_url)
}

/// Strip query/fragment and trailing slash so feed links match archived upstream_urls.
pub fn normalize_url(url: &str) -> String {
    let no_frag = url.split('#').next().unwrap_or(url);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    no_query.trim_end_matches('/').to_string()
}

/// Normalized upstream_urls already saved under `dist_dir` (for dedup across scrapers).
pub fn get_archived_urls(dist_dir: &Path) -> HashSet<String> {
    let mut urls = HashSet::new();
    if !dist_dir.is_dir() {
        return urls;
    }
    let Ok(md_files) = library::get_md_files_from_path(&dist_dir.to_string_lossy(), "**/*.md", None) else {
        return urls;
    };
    for mut mf in md_files {
        if let Ok((meta, _)) = mf.read() {
            if let Some(u) = meta.get("upstream_url").and_then(|v| v.as_str()) {
                urls.insert(normalize_url(u));
            }
        }
    }
    urls
}

#[derive(Debug, Clone)]
pub struct RssEntry {
    pub title: String,
    pub link: String,
    pub published: String,
    pub html_content: String,
}

pub fn parse_rss_entries(xml: &str) -> Vec<RssEntry> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut entries = Vec::new();
    let mut in_item = false;
    let mut cur_tag = String::new();
    let mut cur = RssEntry {
        title: String::new(),
        link: String::new(),
        published: String::new(),
        html_content: String::new(),
    };
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().to_string();
                if name == "item" || name == "entry" {
                    in_item = true;
                    cur = RssEntry {
                        title: String::new(),
                        link: String::new(),
                        published: String::new(),
                        html_content: String::new(),
                    };
                } else if in_item {
                    cur_tag = name;
                    if cur_tag == "link" {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == "href" {
                                if let Ok(v) = attr.unescape_value() {
                                    cur.link = v.into_owned();
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if in_item && e.name().as_ref() == "link" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "href" {
                            if let Ok(v) = attr.unescape_value() {
                                cur.link = v.into_owned();
                            }
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name().as_ref().to_string();
                if (name == "item" || name == "entry") && in_item {
                    if cur.title.is_empty() {
                        cur.title = "Untitled".to_string();
                    }
                    entries.push(cur.clone());
                    in_item = false;
                }
                cur_tag.clear();
            }
            Ok(Event::Text(e)) if in_item => {
                let s = html_escape::decode_html_entities(e.as_ref()).into_owned();
                match cur_tag.as_str() {
                    "title" if cur.title.is_empty() => cur.title = s,
                    "link" if cur.link.is_empty() => cur.link = s,
                    "pubDate" | "published" | "updated" | "dc:date" if cur.published.is_empty() => {
                        cur.published = s
                    }
                    "content:encoded" | "content" => cur.html_content = s,
                    "description" | "summary" if cur.html_content.is_empty() => cur.html_content = s,
                    _ => {}
                }
            }
            Ok(Event::CData(e)) if in_item => {
                let s = e.as_ref().to_string();
                match cur_tag.as_str() {
                    "title" if cur.title.is_empty() => cur.title = s,
                    "content:encoded" | "content" => cur.html_content = s,
                    "description" | "summary" if cur.html_content.is_empty() => cur.html_content = s,
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    entries
}

pub fn scrape(profile_url: &str, dist_dir: &Path, dry_run: bool) -> Result<usize, String> {
    fs::create_dir_all(dist_dir).map_err(|e| e.to_string())?;
    let rss_url = get_rss_url(profile_url);
    let resp = scraping::get_url_backoffed(&rss_url, "GET", 30.0, false)
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&resp.status_code) {
        return Err(format!("RSS fetch HTTP {} for {rss_url}", resp.status_code));
    }
    let entries = parse_rss_entries(&resp.text);
    let mut archived_urls = get_archived_urls(dist_dir);
    let mut written = 0usize;
    for entry in entries {
        let link = normalize_url(&entry.link);
        if link.is_empty() || archived_urls.contains(&link) || entry.html_content.is_empty() {
            continue;
        }
        let date_obj: Option<NaiveDate> = parse_date_flexible(&entry.published);
        let date_str = date_obj
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| "Unknown Date".to_string());
        let Ok(md_body) = pandoc_helper::get_md_with_pandoc(&entry.html_content, Some("html"), None) else {
            continue;
        };
        if md_body.trim().is_empty() {
            continue;
        }
        let markdown_content = format!(
            "{}  \n{}  \nSource: [here]({})\n\n{}",
            entry.title, date_str, link, md_body
        );
        let file_name = file_name_from_url(&link, Some(50));
        let file_path = get_file_path(date_obj, dist_dir, &file_name);
        if file_path.exists() {
            archived_urls.insert(link);
            continue;
        }
        let mut metadata = Metadata::new();
        metadata.insert("title".into(), Value::String(entry.title));
        metadata.insert("date".into(), Value::String(date_str));
        metadata.insert("upstream_url".into(), Value::String(link.clone()));
        let mut md_file = MdFile::new(file_path.to_string_lossy().into_owned(), None);
        md_file
            .dump_to_file(&metadata, &markdown_content, dry_run, false)
            .map_err(|e| e.to_string())?;
        archived_urls.insert(link);
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_url() {
        assert_eq!(normalize_url("https://a.medium.com/slug-hash?source=rss-1"), "https://a.medium.com/slug-hash");
        assert_eq!(normalize_url("https://a.medium.com/slug-hash?source=user_profile#frag"), "https://a.medium.com/slug-hash");
        assert_eq!(normalize_url("https://a.medium.com/slug-hash/"), "https://a.medium.com/slug-hash");
    }

    #[test]
    fn test_get_rss_url() {
        assert_eq!(get_rss_url("https://medium.com/@user/"), "https://medium.com/feed/@user");
        assert_eq!(get_rss_url("https://blog.medium.com"), "https://blog.medium.com/feed");
        assert_eq!(get_rss_url("https://example.com/blog"), "https://example.com/blog/feed");
    }

    #[test]
    fn test_get_archived_urls_matches_feed_links_to_archived_posts() {
        let dir = tempfile::tempdir().unwrap();
        let write_archived = |rel: &str, url: &str| {
            let fp = dir.path().join(rel);
            fs::create_dir_all(fp.parent().unwrap()).unwrap();
            let mut meta = Metadata::new();
            meta.insert("title".into(), Value::String("t".into()));
            meta.insert("upstream_url".into(), Value::String(url.into()));
            MdFile::new(fp.to_string_lossy().into_owned(), None)
                .dump_to_file(&meta, "body", false, false)
                .unwrap();
        };
        write_archived(
            "2026/08/2026-08-11_Old_title.md",
            "https://satyan-sharma.medium.com/some-slug-dc4f847a6fde?source=user_profile_page---0---5ac5a06ffac---",
        );
        write_archived(
            "2026/06/2026-06-04_Other.md",
            "https://satyan-sharma.medium.com/other-ad3845b90de2",
        );
        let archived = get_archived_urls(dir.path());
        assert!(archived.contains(&normalize_url(
            "https://satyan-sharma.medium.com/some-slug-dc4f847a6fde?source=rss-5ac5a06ffac------2"
        )));
        assert!(archived.contains("https://satyan-sharma.medium.com/other-ad3845b90de2"));
        assert!(!archived.contains("https://satyan-sharma.medium.com/brand-new-084ebffddbec"));
    }

    #[test]
    fn test_get_archived_urls_missing_dir() {
        let dir = tempfile::tempdir().unwrap();
        assert!(get_archived_urls(&dir.path().join("no-such-dir")).is_empty());
    }
}
