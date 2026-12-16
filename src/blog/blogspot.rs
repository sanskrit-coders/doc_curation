//! Port of `doc_curation.blog.blogspot`.

use chrono::NaiveDate;
use curation_utils::scraping;
use regex::Regex;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use super::util::{extract_date_with_regex, is_valid_article_date, parse_date_flexible};
use super::{get_post_metadata, scrape_post_markdown};

pub static POST_URL_PATTERN: &str = r".*/\d{4}/\d{2}/[^/]+\.html";
pub const FEED_PAGE_SIZE: usize = 500;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FeedPost {
    pub url: String,
    pub title: Option<String>,
    pub pub_date_raw: Option<String>,
}

pub fn parse_feed_posts(xml: &str) -> Result<(Vec<FeedPost>, Option<usize>), String> {
    let mut posts: Vec<FeedPost> = Vec::new();
    let total_re = Regex::new(r"(?s)<(?:[A-Za-z0-9_\-]+:)?totalResults[^>]*>([^<]+)<")
        .map_err(|e| e.to_string())?;
    let total_results = total_re
        .captures(xml)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().trim().parse::<usize>().ok());

    let item_re = Regex::new(r"(?s)<item\b[^>]*>(.*?)</item>").map_err(|e| e.to_string())?;
    let link_re =
        Regex::new(r"(?s)<link[^>]*>([^<]*)</link>|<link[^>]*/>").map_err(|e| e.to_string())?;
    let title_re = Regex::new(r"(?s)<title[^>]*>(.*?)</title>").map_err(|e| e.to_string())?;
    let pub_re = Regex::new(r"(?s)<pubDate[^>]*>(.*?)</pubDate>").map_err(|e| e.to_string())?;
    let post_url_re = Regex::new(POST_URL_PATTERN).map_err(|e| e.to_string())?;

    for caps in item_re.captures_iter(xml) {
        let item = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let link = link_re
            .captures(item)
            .and_then(|c| c.get(1))
            .map(|m| decode_xml_entities(m.as_str().trim()))
            .unwrap_or_default();
        if link.is_empty() || !post_url_re.is_match(&link) {
            continue;
        }
        let title = title_re
            .captures(item)
            .and_then(|c| c.get(1))
            .map(|m| decode_xml_entities(m.as_str().trim()))
            .filter(|s| !s.is_empty());
        let pub_date_raw = pub_re
            .captures(item)
            .and_then(|c| c.get(1))
            .map(|m| decode_xml_entities(m.as_str().trim()))
            .filter(|s| !s.is_empty());
        posts.push(FeedPost {
            url: link,
            title,
            pub_date_raw,
        });
    }
    Ok((posts, total_results))
}

fn decode_xml_entities(s: &str) -> String {
    html_escape::decode_html_entities(s).into_owned()
}

pub fn title_from_url_slug(url: &str) -> Option<String> {
    let path = url.split("://").nth(1).unwrap_or(url);
    let path = path.splitn(2, '/').nth(1).unwrap_or(path);
    let path = path
        .split('?')
        .next()
        .unwrap_or(path)
        .split('#')
        .next()
        .unwrap_or(path);
    let slug = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let slug = percent_encoding::percent_decode_str(&slug.replace('+', " "))
        .decode_utf8_lossy()
        .into_owned();
    let slug = Regex::new(r"(?i)\.html?$")
        .unwrap()
        .replace(&slug, "")
        .into_owned();
    let title = Regex::new(r"[-_]+")
        .unwrap()
        .replace_all(&slug, " ")
        .trim()
        .to_string();
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}

pub fn get_feed_posts(site_url: &str) -> Vec<FeedPost> {
    let base_url = site_url.trim_end_matches('/');
    let mut posts = Vec::new();
    let mut seen_urls = HashSet::new();
    let mut start_index = 1usize;
    let mut total_results: Option<usize> = None;

    loop {
        let feed_url = format!(
            "{base_url}/feeds/posts/default?alt=rss&max-results={FEED_PAGE_SIZE}&start-index={start_index}"
        );
        let Ok(resp) = scraping::get_url_backoffed(&feed_url, "GET", 30.0, false) else {
            break;
        };
        if !(200..300).contains(&resp.status_code) {
            break;
        }
        let Ok((parsed, tot)) = parse_feed_posts(&resp.text) else {
            break;
        };
        if total_results.is_none() {
            total_results = tot;
        }
        if parsed.is_empty() {
            break;
        }
        let mut new_count = 0usize;
        let page_len = parsed.len();
        for p in parsed {
            if seen_urls.insert(p.url.clone()) {
                posts.push(p);
                new_count += 1;
            }
        }
        start_index += page_len;
        if new_count == 0 {
            break;
        }
        if let Some(t) = total_results {
            if posts.len() >= t {
                break;
            }
        }
    }

    let mut dedup: HashMap<String, FeedPost> = HashMap::new();
    let mut out = Vec::new();
    for p in posts {
        if dedup.insert(p.url.clone(), p.clone()).is_none() {
            out.push(p);
        }
    }
    out
}

pub fn get_post_date(doc: &Html) -> Option<NaiveDate> {
    if let Ok(sel) = Selector::parse("abbr.published") {
        if let Some(el) = doc.select(&sel).next() {
            if let Some(t) = el.value().attr("title") {
                if let Some(d) = parse_date_flexible(t) {
                    if is_valid_article_date(d) {
                        return Some(d);
                    }
                }
            }
        }
    }
    if let Ok(sel) = Selector::parse(".date-header") {
        if let Some(el) = doc.select(&sel).next() {
            let txt = el.text().collect::<Vec<_>>().join("\n");
            if let Some((y, m, d)) = extract_date_with_regex(&txt) {
                if let Some(nd) = NaiveDate::from_ymd_opt(y, m, d) {
                    if is_valid_article_date(nd) {
                        return Some(nd);
                    }
                }
            }
        }
    }
    None
}

pub fn scrape_post(
    url: &str,
    dir_path: &Path,
    dry_run: bool,
    date_override: Option<NaiveDate>,
    title_override: Option<&str>,
) -> bool {
    let mut eff_date = date_override;
    let mut eff_title = title_override.map(|s| s.to_string());
    if eff_date.is_none() || eff_title.is_none() {
        let Ok(resp) = scraping::get_url_backoffed(url, "GET", 30.0, false) else {
            return false;
        };
        if !(200..300).contains(&resp.status_code) {
            return false;
        }
        let doc = Html::parse_document(&resp.text);
        if eff_date.is_none() {
            eff_date = get_post_date(&doc);
        }
        if eff_title.is_none() {
            let has_post_title = Selector::parse("h3.post-title, .post-title")
                .ok()
                .map(|s| doc.select(&s).next().is_some())
                .unwrap_or(false);
            if !has_post_title {
                eff_title = title_from_url_slug(url);
            } else {
                let (_, t) = get_post_metadata(&doc);
                eff_title = t;
            }
        }
    }
    scrape_post_markdown(
        url,
        dir_path,
        50,
        dry_run,
        Some(&["div.post-body", "div.entry-content"]),
        None,
        eff_date,
        eff_title.as_deref(),
        false,
    )
}

pub fn scrape_index(
    url: &str,
    dir_path: &Path,
    dry_run: bool,
    delay_secs: Option<f64>,
    use_feed: bool,
) {
    let site_url = url::Url::parse(url)
        .ok()
        .map(|u| format!("{}://{}", u.scheme(), u.host_str().unwrap_or("")))
        .unwrap_or_else(|| url.to_string());
    let posts = if use_feed {
        get_feed_posts(&site_url)
    } else {
        Vec::new()
    };
    if !posts.is_empty() {
        for p in posts {
            let d = p
                .pub_date_raw
                .as_deref()
                .and_then(parse_date_flexible)
                .filter(|dt| is_valid_article_date(*dt));
            let ok = scrape_post(&p.url, dir_path, dry_run, d, p.title.as_deref());
            if ok {
                if let Some(delay) = delay_secs {
                    std::thread::sleep(Duration::from_secs_f64(delay));
                }
            }
        }
        return;
    }

    let post_re = Regex::new(POST_URL_PATTERN).unwrap();
    let mut page_url = Some(site_url);
    let mut visited = HashSet::new();
    while let Some(cur_url) = page_url {
        if !visited.insert(cur_url.clone()) {
            break;
        }
        let Ok(resp) = scraping::get_url_backoffed(&cur_url, "GET", 30.0, false) else {
            break;
        };
        if !(200..300).contains(&resp.status_code) {
            break;
        }
        let doc = Html::parse_document(&resp.text);
        let mut seen = HashSet::new();
        if let Ok(sel) = Selector::parse("h3.post-title a[href], .post-title a[href]") {
            for a in doc.select(&sel) {
                if let Some(href) = a.value().attr("href") {
                    if post_re.is_match(href) && seen.insert(href.to_string()) {
                        let ok = scrape_post(href, dir_path, dry_run, None, None);
                        if ok {
                            if let Some(delay) = delay_secs {
                                std::thread::sleep(Duration::from_secs_f64(delay));
                            }
                        }
                    }
                }
            }
        }
        page_url = Selector::parse("a.blog-pager-older-link[href]")
            .ok()
            .and_then(|sel| doc.select(&sel).next())
            .and_then(|el| el.value().attr("href").map(|s| s.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_title_from_url_slug() {
        assert_eq!(
            title_from_url_slug("https://x.blogspot.com/2021/06/resume-spring-2021.html").as_deref(),
            Some("resume spring 2021")
        );
    }
    #[test]
    fn test_parse_feed_posts() {
        let xml = r#"<rss><channel><openSearch:totalResults>2</openSearch:totalResults>
        <item><title>My Post</title><link>https://x.blogspot.com/2021/06/my-post.html</link><pubDate>Mon, 01 Jan 2024 10:00:00 +0000</pubDate></item>
        <item><title>Other</title><link>https://x.blogspot.com/not-a-post</link></item>
        </channel></rss>"#;
        let (posts, total) = parse_feed_posts(xml).unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].url, "https://x.blogspot.com/2021/06/my-post.html");
        assert_eq!(posts[0].title.as_deref(), Some("My Post"));
        assert_eq!(total, Some(2));
    }
}
