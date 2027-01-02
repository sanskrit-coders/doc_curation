//! Invision Community (IPS4) forum archiver for `indiadivine.org`
//! (e.g. `https://www.indiadivine.org/content/forum/3-the-sri-vaishnava-forum/`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Datelike, NaiveDateTime};
use curation_utils::file_helper::get_storage_name;
use futures_util::stream::{self, StreamExt};
use md_curation::file::{MdFile, Metadata};
use regex::Regex;
use reqwest::Client;
use scraper::node::Node;
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use walkdir::WalkDir;

pub const DEFAULT_FORUM_URL: &str =
    "https://www.indiadivine.org/content/forum/3-the-sri-vaishnava-forum/";
pub const DEST_BASE: &str = "/home/vvasuki/gitland/hindu-comm/mail_stream/india-divine-sv";
pub const DEFAULT_CACHE_DIR: &str = "/tmp/opencode/india-divine-sv-cache";

fn ws_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s+").unwrap())
}

fn topic_id_from_url_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"/topic/(\d+)(?:-[^/?#]+)?/?").unwrap())
}

fn multi_nl_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\n{3,}").unwrap())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TopicListing {
    pub topic_id: String,
    pub url: String,
    pub title: String,
    pub replies: usize,
    pub start_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumPost {
    pub post_id: String,
    pub author: String,
    pub datetime: Option<NaiveDateTime>,
    pub date_display: String,
    pub comment_url: String,
    pub body_md: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScrapeStats {
    pub index_pages_total: usize,
    pub index_pages_fetched: usize,
    pub topics_discovered: usize,
    pub topics_skipped_existing: usize,
    pub topics_scraped: usize,
    pub topics_failed: usize,
    pub posts_written: usize,
}

#[derive(Debug, Clone)]
pub struct IndiaDivineConfig {
    pub forum_url: String,
    pub dest_base: PathBuf,
    pub cache_dir: PathBuf,
    pub workers: usize,
    pub start_page: usize,
    pub end_page: Option<usize>,
    pub max_topics: Option<usize>,
    pub refresh_index: bool,
    pub dry_run: bool,
}

impl Default for IndiaDivineConfig {
    fn default() -> Self {
        Self {
            forum_url: DEFAULT_FORUM_URL.to_string(),
            dest_base: PathBuf::from(DEST_BASE),
            cache_dir: PathBuf::from(DEFAULT_CACHE_DIR),
            workers: 16,
            start_page: 1,
            end_page: None,
            max_topics: None,
            refresh_index: false,
            dry_run: false,
        }
    }
}

pub fn normalize_topic_url(url: &str) -> String {
    let base = url.split(['?', '#']).next().unwrap_or(url).trim();
    if base.ends_with('/') {
        base.to_string()
    } else {
        format!("{base}/")
    }
}

pub fn extract_topic_id(url: &str) -> Option<String> {
    topic_id_from_url_re()
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

pub fn forum_page_url(forum_url: &str, page: usize) -> String {
    let base = normalize_topic_url(forum_url);
    if page <= 1 {
        base
    } else {
        format!("{base}page/{page}/")
    }
}

pub fn topic_page_url(topic_url: &str, page: usize) -> String {
    let base = normalize_topic_url(topic_url);
    if page <= 1 {
        base
    } else {
        format!("{base}page/{page}/")
    }
}

pub fn parse_pagination_total_pages(doc: &Html) -> usize {
    let pag_sel = Selector::parse("ul.ipsPagination[data-ipspagination-pages]").unwrap();
    if let Some(el) = doc.select(&pag_sel).next() {
        if let Some(pages_str) = el.value().attr("data-ipspagination-pages") {
            if let Ok(n) = pages_str.trim().parse::<usize>() {
                if n > 0 {
                    return n;
                }
            }
        }
    }
    let last_sel = Selector::parse(r#"link[rel="last"][href]"#).unwrap();
    if let Some(el) = doc.select(&last_sel).next() {
        if let Some(href) = el.value().attr("href") {
            let re = Regex::new(r"/page/(\d+)/?").unwrap();
            if let Some(caps) = re.captures(href) {
                if let Ok(n) = caps[1].parse::<usize>() {
                    if n > 0 {
                        return n;
                    }
                }
            }
        }
    }
    1
}

pub fn parse_forum_index_page(html: &str) -> (usize, Vec<TopicListing>) {
    let doc = Html::parse_document(html);
    let total_pages = parse_pagination_total_pages(&doc);

    let row_sel = Selector::parse("ol.cTopicList li.ipsDataItem").unwrap();
    let title_a_sel = Selector::parse("h4.ipsDataItem_title a[href]").unwrap();
    let replies_sel =
        Selector::parse(r#"li[data-statType="forums_comments"] .ipsDataItem_stats_number"#)
            .unwrap();
    let time_sel = Selector::parse(".ipsDataItem_meta time[datetime]").unwrap();

    let mut topics = Vec::new();
    for row in doc.select(&row_sel) {
        let Some(anchor) = row.select(&title_a_sel).next() else {
            continue;
        };
        let Some(raw_href) = anchor.value().attr("href") else {
            continue;
        };
        let url = normalize_topic_url(raw_href);
        if !url.contains("/topic/") {
            continue;
        }
        let topic_id = row
            .value()
            .attr("data-rowid")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| extract_topic_id(&url));
        let Some(topic_id) = topic_id else {
            continue;
        };
        let raw_title: String = anchor.text().collect::<Vec<_>>().join(" ");
        let title = ws_re().replace_all(raw_title.trim(), " ").into_owned();
        let replies = row
            .select(&replies_sel)
            .next()
            .and_then(|el| {
                let s: String = el.text().collect();
                s.replace(',', "").trim().parse::<usize>().ok()
            })
            .unwrap_or(0);
        let start_date = row
            .select(&time_sel)
            .next()
            .and_then(|el| el.value().attr("datetime"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        topics.push(TopicListing {
            topic_id,
            url,
            title,
            replies,
            start_date,
        });
    }
    (total_pages, topics)
}

fn clean_author_name(raw: &str) -> String {
    let collapsed = ws_re().replace_all(raw.trim(), " ").into_owned();
    if collapsed.is_empty() || collapsed.eq_ignore_ascii_case("guest guest") {
        "Guest".to_string()
    } else {
        collapsed
    }
}

fn parse_rfc3339_naive(dt_str: &str) -> Option<NaiveDateTime> {
    DateTime::parse_from_rfc3339(dt_str.trim())
        .ok()
        .map(|dt| dt.naive_utc())
}

fn normalize_link_url(raw: &str) -> String {
    let s = raw.trim();
    if s.starts_with("//") {
        format!("https:{s}")
    } else {
        s.to_string()
    }
}

fn render_inline_children(el: ElementRef<'_>, out: &mut String, quote_depth: usize) {
    for child in el.children() {
        match child.value() {
            Node::Text(t) => {
                let mut s = t.text.replace('\u{00a0}', " ");
                if out.is_empty() || out.ends_with('\n') {
                    s = s.trim_start_matches(['\t', '\r', '\n', ' ']).to_string();
                }
                out.push_str(&s);
            }
            Node::Element(_) => {
                if let Some(cel) = ElementRef::wrap(child) {
                    render_element(cel, out, quote_depth);
                }
            }
            _ => {}
        }
    }
}

fn ensure_block_break(out: &mut String) {
    if out.is_empty() {
        return;
    }
    let trimmed = out.trim_end_matches([' ', '\t']);
    let trailing_nls = trimmed.chars().rev().take_while(|&c| c == '\n').count();
    if trailing_nls == 0 {
        out.push_str("\n\n");
    } else if trailing_nls == 1 {
        out.push('\n');
    }
}

fn render_element(el: ElementRef<'_>, out: &mut String, quote_depth: usize) {
    let el_data = el.value();
    let tag = el_data.name.local.as_ref();
    match tag {
                "script" | "style" | "noscript" => {}
                "br" => {
                    out.push('\n');
                }
                "hr" => {
                    ensure_block_break(out);
                    out.push_str("---\n\n");
                }
                "p" | "div" => {
                    let is_quote_hdr = el_data
                        .attr("class")
                        .map(|c| c.contains("ipsQuote_citation"))
                        .unwrap_or(false);
                    if is_quote_hdr {
                        let txt = ws_re()
                            .replace_all(&el.text().collect::<Vec<_>>().join(" "), " ")
                            .trim()
                            .to_string();
                        if !txt.is_empty() {
                            ensure_block_break(out);
                            out.push_str(&format!("**{txt}**\n\n"));
                        }
                        return;
                    }
                    ensure_block_break(out);
                    render_inline_children(el, out, quote_depth);
                    ensure_block_break(out);
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    let level: usize = tag[1..].parse().unwrap_or(3);
                    let hashes = "#".repeat(level.clamp(1, 6));
                    ensure_block_break(out);
                    out.push_str(&hashes);
                    out.push(' ');
                    render_inline_children(el, out, quote_depth);
                    ensure_block_break(out);
                }
                "blockquote" => {
                    ensure_block_break(out);
                    let mut inner = String::new();
                    if let Some(cite) = el_data.attr("data-cite") {
                        let cite_clean = ws_re().replace_all(cite.trim(), " ").into_owned();
                        if !cite_clean.is_empty() {
                            inner.push_str(&format!("**Quote ({cite_clean}):**\n\n"));
                        }
                    }
                    render_inline_children(el, &mut inner, quote_depth + 1);
                    let inner_trimmed = inner.trim();
                    if !inner_trimmed.is_empty() {
                        for line in inner_trimmed.lines() {
                            if line.trim().is_empty() {
                                out.push_str(">\n");
                            } else {
                                out.push_str("> ");
                                out.push_str(line);
                                out.push('\n');
                            }
                        }
                        out.push('\n');
                    }
                }
                "pre" => {
                    ensure_block_break(out);
                    let code_txt = el.text().collect::<String>().replace('\u{00a0}', " ");
                    out.push_str("```\n");
                    out.push_str(code_txt.trim_matches('\n'));
                    out.push_str("\n```\n\n");
                }
                "code" => {
                    let parent_is_pre = el
                        .parent()
                        .and_then(|p| p.value().as_element())
                        .map(|pe| &*pe.name.local == "pre")
                        .unwrap_or(false);
                    if parent_is_pre {
                        render_inline_children(el, out, quote_depth);
                    } else {
                        let code_txt = el.text().collect::<String>().replace('\u{00a0}', " ");
                        if !code_txt.is_empty() {
                            out.push('`');
                            out.push_str(&code_txt);
                            out.push('`');
                        }
                    }
                }
                "ul" | "ol" => {
                    ensure_block_break(out);
                    let ordered = tag == "ol";
                    let mut idx = 1usize;
                    for child in el.children() {
                        if let Some(cel) = ElementRef::wrap(child) {
                            if &*cel.value().name.local == "li" {
                                let mut item_buf = String::new();
                                render_inline_children(cel, &mut item_buf, quote_depth);
                                let item_clean = item_buf.trim();
                                if !item_clean.is_empty() {
                                    let prefix = if ordered {
                                        format!("{idx}. ")
                                    } else {
                                        "- ".to_string()
                                    };
                                    let mut first = true;
                                    for l in item_clean.lines() {
                                        if first {
                                            out.push_str(&prefix);
                                            out.push_str(l);
                                            out.push('\n');
                                            first = false;
                                        } else {
                                            out.push_str("  ");
                                            out.push_str(l);
                                            out.push('\n');
                                        }
                                    }
                                    idx += 1;
                                }
                            }
                        }
                    }
                    out.push('\n');
                }
                "strong" | "b" => {
                    let mut inner = String::new();
                    render_inline_children(el, &mut inner, quote_depth);
                    let trimmed = inner.trim();
                    if !trimmed.is_empty() {
                        if inner.starts_with(char::is_whitespace) {
                            out.push(' ');
                        }
                        out.push_str("**");
                        out.push_str(trimmed);
                        out.push_str("**");
                        if inner.ends_with(char::is_whitespace) {
                            out.push(' ');
                        }
                    }
                }
                "em" | "i" => {
                    let mut inner = String::new();
                    render_inline_children(el, &mut inner, quote_depth);
                    let trimmed = inner.trim();
                    if !trimmed.is_empty() {
                        if inner.starts_with(char::is_whitespace) {
                            out.push(' ');
                        }
                        out.push('*');
                        out.push_str(trimmed);
                        out.push('*');
                        if inner.ends_with(char::is_whitespace) {
                            out.push(' ');
                        }
                    }
                }
                "a" => {
                    let href = normalize_link_url(el_data.attr("href").unwrap_or(""));
                    let mut inner = String::new();
                    render_inline_children(el, &mut inner, quote_depth);
                    let inner_trim = inner.trim();
                    if href.is_empty()
                        || href.starts_with('#')
                        || href.eq_ignore_ascii_case("mailto:%7Boption%7D")
                        || href.eq_ignore_ascii_case("mailto:{option}")
                    {
                        out.push_str(inner_trim);
                    } else if inner_trim.is_empty() {
                        out.push_str(&href);
                    } else {
                        out.push('[');
                        out.push_str(inner_trim);
                        out.push_str("](");
                        out.push_str(&href);
                        out.push(')');
                    }
                }
                "img" => {
                    let src_raw = el_data.attr("src").unwrap_or("").trim();
                    let data_src = el_data.attr("data-src").unwrap_or("").trim();
                    let src = normalize_link_url(
                        if !data_src.is_empty()
                            && (src_raw.is_empty()
                                || src_raw.contains("spacer.png")
                                || src_raw.starts_with("data:image/"))
                        {
                            data_src
                        } else {
                            src_raw
                        },
                    );
                    let alt = el_data.attr("alt").unwrap_or("").trim();
                    if src.contains("/emoticons/") || src.contains("emoticons/") {
                        if !alt.is_empty() {
                            out.push_str(alt);
                        }
                    } else if !src.is_empty() && !src.starts_with("data:image/") {
                        out.push_str(&format!("![{alt}]({src})"));
                    }
                }
                "table" => {
                    ensure_block_break(out);
                    render_inline_children(el, out, quote_depth);
                    ensure_block_break(out);
                }
                "tr" => {
                    let mut cells = Vec::new();
                    for child in el.children() {
                        if let Some(cel) = ElementRef::wrap(child) {
                            let cname: &str = cel.value().name.local.as_ref();
                            if cname == "td" || cname == "th" {
                                let mut cbuf = String::new();
                                render_inline_children(cel, &mut cbuf, quote_depth);
                                let clean = ws_re()
                                    .replace_all(cbuf.trim(), " ")
                                    .replace('|', "\\|");
                                cells.push(clean);
                            }
                        }
                    }
                    if !cells.is_empty() {
                        out.push_str("| ");
                        out.push_str(&cells.join(" | "));
                        out.push_str(" |\n");
                    }
                }
                _ => {
                    render_inline_children(el, out, quote_depth);
                }
            }
}

pub fn html_fragment_to_markdown(el: ElementRef<'_>) -> String {
    let mut raw = String::new();
    render_inline_children(el, &mut raw, 0);
    let cleaned_lines: Vec<String> = raw
        .lines()
        .map(|l| l.trim_start_matches('\t').trim_end().to_string())
        .collect();
    let joined = cleaned_lines.join("\n");
    multi_nl_re()
        .replace_all(joined.trim(), "\n\n")
        .into_owned()
}

pub fn parse_topic_page(html: &str, page_url: &str) -> (Option<String>, usize, Vec<ForumPost>) {
    let doc = Html::parse_document(html);
    let total_pages = parse_pagination_total_pages(&doc);

    let h1_sel = Selector::parse("h1.ipsType_pageTitle").unwrap();
    let title = doc
        .select(&h1_sel)
        .next()
        .map(|el| {
            let t: String = el.text().collect::<Vec<_>>().join(" ");
            ws_re().replace_all(t.trim(), " ").into_owned()
        })
        .filter(|s| !s.is_empty());

    let post_sel = Selector::parse("article.cPost").unwrap();
    let auth_sel = Selector::parse("aside.ipsComment_author h3, .cAuthorPane_mobile h3").unwrap();
    let time_sel = Selector::parse(".ipsComment_meta time[datetime], time[datetime]").unwrap();
    let link_sel = Selector::parse(r##".ipsComment_meta a[href*="#findComment-"], a[href*="#findComment-"]"##).unwrap();
    let content_sel = Selector::parse(r#"[data-role="commentContent"]"#).unwrap();

    let mut posts = Vec::new();
    let base_url = normalize_topic_url(page_url);
    for art in doc.select(&post_sel) {
        let raw_id = art.value().attr("id").unwrap_or("");
        let post_id = raw_id
            .strip_prefix("elComment_")
            .unwrap_or(raw_id)
            .to_string();
        let author = art
            .select(&auth_sel)
            .next()
            .map(|el| clean_author_name(&el.text().collect::<Vec<_>>().join(" ")))
            .unwrap_or_else(|| "Guest".to_string());
        let dt_raw = art
            .select(&time_sel)
            .next()
            .and_then(|el| el.value().attr("datetime"))
            .unwrap_or("");
        let datetime = parse_rfc3339_naive(dt_raw);
        let date_display = datetime
            .map(|d| d.format("%Y-%m-%d, %H:%M:%S").to_string())
            .unwrap_or_else(|| {
                if dt_raw.is_empty() {
                    "UNKNOWN_DATE".to_string()
                } else {
                    dt_raw.to_string()
                }
            });
        let comment_url = art
            .select(&link_sel)
            .next()
            .and_then(|el| el.value().attr("href"))
            .map(str::to_string)
            .unwrap_or_else(|| {
                if post_id.is_empty() {
                    base_url.clone()
                } else {
                    format!("{base_url}#findComment-{post_id}")
                }
            });
        let body_md = art
            .select(&content_sel)
            .next()
            .map(html_fragment_to_markdown)
            .unwrap_or_default();

        posts.push(ForumPost {
            post_id,
            author,
            datetime,
            date_display,
            comment_url,
            body_md,
        });
    }
    (title, total_pages, posts)
}

pub fn topic_dir_path(
    dest_base: &Path,
    first_dt: Option<NaiveDateTime>,
    topic_title: &str,
    topic_id: &str,
) -> PathBuf {
    let raw_slug = get_storage_name(
        if topic_title.trim().is_empty() {
            "topic"
        } else {
            topic_title
        },
        None,
        Some(80),
        "auto",
        false,
    )
    .unwrap_or_else(|_| "topic".to_string());
    let slug = if raw_slug.trim_matches(['_', '-']).is_empty() {
        "topic".to_string()
    } else {
        raw_slug
    };
    let sub = format!("{slug}__{topic_id}");
    match first_dt {
        Some(dt) => dest_base
            .join(format!("{:04}", dt.year()))
            .join(format!("{:02}", dt.month()))
            .join(format!("{:02}", dt.day()))
            .join(sub),
        None => dest_base.join("undated").join(sub),
    }
}

pub fn post_file_path(topic_dir: &Path, idx: usize, author: &str) -> (String, PathBuf) {
    let title = format!("{idx:03} {author}");
    let raw_slug = get_storage_name(&title, None, Some(80), "auto", false)
        .unwrap_or_else(|_| format!("{idx:03}_post"));
    let slug = if raw_slug.trim_matches(['_', '-']).is_empty() {
        format!("{idx:03}_post")
    } else {
        raw_slug
    };
    (title, topic_dir.join(format!("{slug}.md")))
}

/// Scan `dest_base` once and return `topic_id -> (topic_dir, md_file_count)`.
pub fn scan_existing_topics(dest_base: &Path) -> HashMap<String, (PathBuf, usize)> {
    let mut map: HashMap<String, (PathBuf, usize)> = HashMap::new();
    if !dest_base.is_dir() {
        return map;
    }
    for ent in WalkDir::new(dest_base)
        .min_depth(2)
        .max_depth(5)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !ent.file_type().is_dir() {
            continue;
        }
        let dname = ent.file_name().to_string_lossy();
        if dname == ".git" {
            continue;
        }
        let Some((_, tid)) = dname.rsplit_once("__") else {
            continue;
        };
        if tid.is_empty() || !tid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let md_count = fs::read_dir(ent.path())
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let p = e.path();
                p.extension().and_then(|s| s.to_str()) == Some("md")
                    && p.file_name().and_then(|s| s.to_str()) != Some("_index.md")
            })
            .count();
        map.insert(tid.to_string(), (ent.into_path(), md_count));
    }
    map
}

fn load_done_counts(done_file: &Path) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    let Ok(txt) = fs::read_to_string(done_file) else {
        return map;
    };
    for line in txt.lines() {
        let mut parts = line.split('\t');
        if let (Some(tid), Some(cnt_s)) = (parts.next(), parts.next()) {
            if let Ok(cnt) = cnt_s.trim().parse::<usize>() {
                map.insert(tid.trim().to_string(), cnt);
            }
        }
    }
    map
}

fn build_async_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(15))
        .pool_max_idle_per_host(32)
        .user_agent("Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0")
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch_html_async(client: &Client, url: &str, retries: usize) -> Result<String, String> {
    let mut last_err = String::new();
    for attempt in 1..=retries {
        match client.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    match resp.text().await {
                        Ok(txt) => return Ok(txt),
                        Err(e) => last_err = format!("Body read error for {url}: {e}"),
                    }
                } else if status.as_u16() == 404 || status.as_u16() == 403 || status.as_u16() == 410
                {
                    return Err(format!("HTTP {status} for {url}"));
                } else {
                    last_err = format!("HTTP {status} for {url}");
                }
            }
            Err(e) => last_err = format!("Request error for {url}: {e}"),
        }
        if attempt < retries {
            let backoff_ms = 500u64 * (1u64 << (attempt - 1).min(4));
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
        }
    }
    Err(last_err)
}

pub fn write_topic_posts(
    dest_base: &Path,
    existing_dir: Option<&Path>,
    topic: &TopicListing,
    canonical_title: Option<&str>,
    posts: &[ForumPost],
    dry_run: bool,
) -> Result<usize, String> {
    if posts.is_empty() {
        return Ok(0);
    }
    let title = canonical_title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&topic.title);
    let first_dt = posts
        .iter()
        .find_map(|p| p.datetime)
        .or_else(|| topic.start_date.as_deref().and_then(parse_rfc3339_naive));

    let tdir = match existing_dir {
        Some(d) => d.to_path_buf(),
        None => topic_dir_path(dest_base, first_dt, title, &topic.topic_id),
    };

    let mut written = 0usize;
    for (idx, post) in posts.iter().enumerate() {
        let (post_title, fpath) = post_file_path(&tdir, idx, &post.author);
        if fpath.exists() {
            continue;
        }
        let content = format!(
            "[[{}\t{} [Source]({})]]\n\n{}\n",
            post.author, post.date_display, post.comment_url, post.body_md
        );
        let mut mf = MdFile::new(fpath.to_string_lossy().into_owned(), None);
        let mut meta = Metadata::new();
        meta.insert("title".to_string(), Value::String(post_title));
        mf.dump_to_file(&meta, &content, dry_run, false)
            .map_err(|e| e.to_string())?;
        written += 1;
    }
    Ok(written)
}

async fn scrape_single_topic(
    client: &Client,
    listing: &TopicListing,
) -> Result<(Option<String>, Vec<ForumPost>), String> {
    let p1_url = topic_page_url(&listing.url, 1);
    let html1 = fetch_html_async(client, &p1_url, 5).await?;
    let (title, total_pages, mut all_posts) = parse_topic_page(&html1, &p1_url);

    for page in 2..=total_pages {
        let purl = topic_page_url(&listing.url, page);
        let html = fetch_html_async(client, &purl, 5).await?;
        let (_, _, posts) = parse_topic_page(&html, &purl);
        all_posts.extend(posts);
    }
    Ok((title, all_posts))
}

async fn archive_forum_async(cfg: &IndiaDivineConfig) -> Result<ScrapeStats, String> {
    let client = build_async_client()?;
    let index_cache_dir = cfg.cache_dir.join("index_pages");
    if !cfg.dry_run {
        fs::create_dir_all(&index_cache_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&cfg.dest_base).map_err(|e| e.to_string())?;
    }

    let p1_cache = index_cache_dir.join("page_00001.json");
    let (detected_last_page, _p1_topics) = if !cfg.refresh_index && p1_cache.is_file() {
        let meta_file = cfg.cache_dir.join("forum_meta.json");
        let total = fs::read_to_string(&meta_file)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("total_pages").and_then(|x| x.as_u64()))
            .map(|n| n as usize)
            .unwrap_or(1);
        let p1: Vec<TopicListing> = serde_json::from_str(
            &fs::read_to_string(&p1_cache).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        (total, p1)
    } else {
        let url1 = forum_page_url(&cfg.forum_url, 1);
        let html1 = fetch_html_async(&client, &url1, 5).await?;
        let (total, p1) = parse_forum_index_page(&html1);
        if !cfg.dry_run {
            let meta_file = cfg.cache_dir.join("forum_meta.json");
            let _ = fs::write(
                &meta_file,
                serde_json::json!({ "forum_url": cfg.forum_url, "total_pages": total }).to_string(),
            );
            let _ = fs::write(&p1_cache, serde_json::to_string(&p1).unwrap());
        }
        (total, p1)
    };

    let start_page = cfg.start_page.max(1);
    let end_page = cfg
        .end_page
        .unwrap_or(detected_last_page)
        .min(detected_last_page);

    let mut stats = ScrapeStats {
        index_pages_total: end_page.saturating_sub(start_page) + 1,
        ..Default::default()
    };

    let workers = cfg.workers.max(1);
    let pages_to_fetch: Vec<usize> = (start_page..=end_page)
        .filter(|&p| cfg.refresh_index || !index_cache_dir.join(format!("page_{p:05}.json")).is_file())
        .collect();

    if !pages_to_fetch.is_empty() {
        eprintln!(
            "Fetching {} index pages ({}..={}) with {} workers...",
            pages_to_fetch.len(),
            start_page,
            end_page,
            workers
        );
        let fetched_counter = Arc::new(AtomicUsize::new(0));
        let total_to_fetch = pages_to_fetch.len();
        let forum_url = cfg.forum_url.clone();
        let idx_dir = index_cache_dir.clone();
        let dry_run = cfg.dry_run;
        let client_ref = &client;

        let results: Vec<Result<(usize, Vec<TopicListing>), (usize, String)>> =
            stream::iter(pages_to_fetch)
                .map(|p| {
                    let furl = forum_url.clone();
                    let c = client_ref.clone();
                    let idir = idx_dir.clone();
                    let cnt = Arc::clone(&fetched_counter);
                    async move {
                        let purl = forum_page_url(&furl, p);
                        match fetch_html_async(&c, &purl, 5).await {
                            Ok(html) => {
                                let (_, topics) = parse_forum_index_page(&html);
                                if !dry_run {
                                    let pfile = idir.join(format!("page_{p:05}.json"));
                                    let _ = fs::write(
                                        &pfile,
                                        serde_json::to_string(&topics).unwrap_or_default(),
                                    );
                                }
                                let n = cnt.fetch_add(1, Ordering::Relaxed) + 1;
                                if n % 100 == 0 || n == total_to_fetch {
                                    eprintln!("Index progress: {n}/{total_to_fetch} pages");
                                }
                                Ok((p, topics))
                            }
                            Err(e) => Err((p, e)),
                        }
                    }
                })
                .buffer_unordered(workers)
                .collect()
                .await;

        for r in results {
            match r {
                Ok(_) => stats.index_pages_fetched += 1,
                Err((p, e)) => eprintln!("WARN: Failed index page {p}: {e}"),
            }
        }
    }

    // Load and deduplicate all topics from cached index pages
    let mut seen_ids = HashSet::new();
    let mut all_topics = Vec::new();
    for p in start_page..=end_page {
        let pfile = index_cache_dir.join(format!("page_{p:05}.json"));
        if let Ok(raw) = fs::read_to_string(&pfile) {
            if let Ok(list) = serde_json::from_str::<Vec<TopicListing>>(&raw) {
                for t in list {
                    if seen_ids.insert(t.topic_id.clone()) {
                        all_topics.push(t);
                    }
                }
            }
        }
    }
    if let Some(max_t) = cfg.max_topics {
        all_topics.truncate(max_t);
    }
    stats.topics_discovered = all_topics.len();

    let existing_map = scan_existing_topics(&cfg.dest_base);
    let done_file = cfg.cache_dir.join("done_topics.tsv");
    let done_counts = load_done_counts(&done_file);

    let mut pending_topics: Vec<(TopicListing, Option<PathBuf>)> = Vec::new();
    for t in all_topics {
        if let Some((edir, md_count)) = existing_map.get(&t.topic_id) {
            let expected_from_index = t.replies + 1;
            let expected_from_done = done_counts.get(&t.topic_id).copied();
            let is_complete = *md_count >= expected_from_index
                || expected_from_done.map(|dc| *md_count >= dc).unwrap_or(false);
            if is_complete {
                stats.topics_skipped_existing += 1;
                continue;
            }
            pending_topics.push((t, Some(edir.clone())));
        } else {
            pending_topics.push((t, None));
        }
    }

    eprintln!(
        "Topics discovered: {}, skipped (already archived): {}, pending: {}",
        stats.topics_discovered,
        stats.topics_skipped_existing,
        pending_topics.len()
    );

    if pending_topics.is_empty() {
        return Ok(stats);
    }

    let total_pending = pending_topics.len();
    let done_counter = Arc::new(AtomicUsize::new(0));
    let failed_counter = Arc::new(AtomicUsize::new(0));
    let posts_counter = Arc::new(AtomicUsize::new(0));
    let dest_base = cfg.dest_base.clone();
    let dry_run = cfg.dry_run;
    let done_tx_mutex = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
    let fail_tx_mutex = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));

    let done_file_arc = Arc::new(done_file);
    let fail_file_arc = Arc::new(cfg.cache_dir.join("failed_topics.tsv"));

    stream::iter(pending_topics)
        .map(|(listing, existing_dir)| {
            let c = client.clone();
            let db = dest_base.clone();
            let dc = Arc::clone(&done_counter);
            let fc = Arc::clone(&failed_counter);
            let pc = Arc::clone(&posts_counter);
            let d_buf = Arc::clone(&done_tx_mutex);
            let f_buf = Arc::clone(&fail_tx_mutex);
            let df = Arc::clone(&done_file_arc);
            let ff = Arc::clone(&fail_file_arc);
            async move {
                match scrape_single_topic(&c, &listing).await {
                    Ok((canon_title, posts)) => {
                        let post_count = posts.len();
                        let res = tokio::task::spawn_blocking(move || {
                            write_topic_posts(
                                &db,
                                existing_dir.as_deref(),
                                &listing,
                                canon_title.as_deref(),
                                &posts,
                                dry_run,
                            )
                            .map(|w| (listing.topic_id, w, post_count))
                        })
                        .await;
                        match res {
                            Ok(Ok((tid, written, pcnt))) => {
                                pc.fetch_add(written, Ordering::Relaxed);
                                let n = dc.fetch_add(1, Ordering::Relaxed) + 1;
                                if !dry_run {
                                    let mut guard = d_buf.lock().await;
                                    guard.push(format!("{tid}\t{pcnt}\n"));
                                    if guard.len() >= 100 {
                                        let batch: String = guard.drain(..).collect();
                                        let _ = append_file(&df, &batch);
                                    }
                                }
                                if n % 500 == 0 || n == total_pending {
                                    eprintln!(
                                        "Topic progress: {n}/{total_pending} scraped ({} posts written, {} failed)",
                                        pc.load(Ordering::Relaxed),
                                        fc.load(Ordering::Relaxed)
                                    );
                                }
                            }
                            Ok(Err(e)) => {
                                fc.fetch_add(1, Ordering::Relaxed);
                                eprintln!("WARN: Write error: {e}");
                            }
                            Err(e) => {
                                fc.fetch_add(1, Ordering::Relaxed);
                                eprintln!("WARN: Join error: {e}");
                            }
                        }
                    }
                    Err(e) => {
                        fc.fetch_add(1, Ordering::Relaxed);
                        if !dry_run {
                            let mut guard = f_buf.lock().await;
                            guard.push(format!("{}\t{}\t{e}\n", listing.topic_id, listing.url));
                            if guard.len() >= 20 {
                                let batch: String = guard.drain(..).collect();
                                let _ = append_file(&ff, &batch);
                            }
                        }
                    }
                }
            }
        })
        .buffer_unordered(workers)
        .collect::<Vec<()>>()
        .await;

    if !dry_run {
        let d_rem: String = done_tx_mutex.lock().await.drain(..).collect();
        if !d_rem.is_empty() {
            let _ = append_file(&done_file_arc, &d_rem);
        }
        let f_rem: String = fail_tx_mutex.lock().await.drain(..).collect();
        if !f_rem.is_empty() {
            let _ = append_file(&fail_file_arc, &f_rem);
        }
    }

    stats.topics_scraped = done_counter.load(Ordering::Relaxed);
    stats.topics_failed = failed_counter.load(Ordering::Relaxed);
    stats.posts_written = posts_counter.load(Ordering::Relaxed);
    Ok(stats)
}

fn append_file(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(content.as_bytes())
}

pub fn archive_forum(cfg: &IndiaDivineConfig) -> Result<ScrapeStats, String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(archive_forum_async(cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_forum_index_page() {
        let html = r#"
        <html><head><link rel="last" href="https://www.indiadivine.org/content/forum/3-the-sri-vaishnava-forum/page/2810/" /></head>
        <body>
        <ul class="ipsPagination" data-ipsPagination-pages="2810"></ul>
        <ol class="ipsClear ipsDataList cForumTopicTable cTopicList">
          <li class="ipsDataItem" data-rowID="2190953">
            <div class="ipsDataItem_main">
              <h4 class="ipsDataItem_title">
                <span class="ipsType_break"><a href="https://www.indiadivine.org/content/topic/2190953-rahasyathrayam/"><span>Rahasyathrayam</span></a></span>
              </h4>
              <div class="ipsDataItem_meta">
                <span>By Guest Sujatha, </span><time datetime="2018-08-16T08:00:01Z">Aug 16</time>
              </div>
            </div>
            <ul class="ipsDataItem_stats">
              <li data-statType="forums_comments"><span class="ipsDataItem_stats_number">1,234</span></li>
            </ul>
          </li>
        </ol>
        </body></html>"#;
        let (pages, topics) = parse_forum_index_page(html);
        assert_eq!(pages, 2810);
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].topic_id, "2190953");
        assert_eq!(topics[0].title, "Rahasyathrayam");
        assert_eq!(topics[0].replies, 1234);
        assert_eq!(topics[0].start_date.as_deref(), Some("2018-08-16T08:00:01Z"));
    }

    #[test]
    fn test_parse_topic_page_and_markdown() {
        let html = r#"
        <html><body>
        <h1 class="ipsType_pageTitle"><span>Bhakta's charitra</span></h1>
        <ul class="ipsPagination" data-ipsPagination-pages="4"></ul>
        <article id="elComment_5745750" class="cPost">
          <aside class="ipsComment_author"><h3>guliaditya</h3></aside>
          <div class="ipsComment_meta">
            <a href="https://www.indiadivine.org/content/topic/1311710-bhaktas-charitra/#findComment-5745750">
              Posted <time datetime="2008-02-19T04:58:27Z">Feb 19, 2008</time>
            </a>
          </div>
          <div data-role="commentContent">
            <p>Respected All,</p>
            <blockquote class="ipsQuote" data-cite="Sriman"><p>Quoted text here.</p></blockquote>
            <p>See <a href="https://example.com/a">this link</a> and <img alt=":)" src="https://www.indiadivine.org/content/uploads/emoticons/default_smile.png"/></p>
            <p><img alt="pic" src="https://www.indiadivine.org/content/uploads/pic.jpg"/></p>
          </div>
        </article>
        <article id="elComment_5745751" class="cPost">
          <aside class="ipsComment_author"><h3>Guest guest</h3></aside>
          <div class="ipsComment_meta">
            <time datetime="2008-02-20T01:59:28Z">Feb 20, 2008</time>
          </div>
          <div data-role="commentContent"><p>Reply <b>bold</b> &amp; <i>italic</i></p></div>
        </article>
        </body></html>"#;

        let (title, total_pages, posts) = parse_topic_page(
            html,
            "https://www.indiadivine.org/content/topic/1311710-bhaktas-charitra/",
        );
        assert_eq!(title.as_deref(), Some("Bhakta's charitra"));
        assert_eq!(total_pages, 4);
        assert_eq!(posts.len(), 2);

        assert_eq!(posts[0].author, "guliaditya");
        assert_eq!(posts[0].date_display, "2008-02-19, 04:58:27");
        assert!(posts[0].body_md.contains("> **Quote (Sriman):**"));
        assert!(posts[0].body_md.contains("> Quoted text here."));
        assert!(posts[0].body_md.contains("[this link](https://example.com/a) and :)"));
        assert!(posts[0].body_md.contains("![pic](https://www.indiadivine.org/content/uploads/pic.jpg)"));

        assert_eq!(posts[1].author, "Guest");
        assert_eq!(posts[1].date_display, "2008-02-20, 01:59:28");
        assert_eq!(posts[1].body_md, "Reply **bold** & *italic*");
    }

    #[test]
    fn test_write_topic_and_scan_resume() {
        let tmp = tempfile::tempdir().unwrap();
        let listing = TopicListing {
            topic_id: "2190953".to_string(),
            url: "https://www.indiadivine.org/content/topic/2190953-rahasyathrayam/".to_string(),
            title: "Rahasyathrayam".to_string(),
            replies: 0,
            start_date: Some("2018-08-16T08:00:01Z".to_string()),
        };
        let posts = vec![ForumPost {
            post_id: "7563800".to_string(),
            author: "Guest Sujatha Thiruvengadam".to_string(),
            datetime: parse_rfc3339_naive("2018-08-16T08:00:01Z"),
            date_display: "2018-08-16, 08:00:01".to_string(),
            comment_url: "https://www.indiadivine.org/content/topic/2190953-rahasyathrayam/#findComment-7563800".to_string(),
            body_md: "Had Dr. Mathi Srinivasan written books on Rahasyathrayam.".to_string(),
        }];

        let written = write_topic_posts(tmp.path(), None, &listing, None, &posts, false).unwrap();
        assert_eq!(written, 1);

        let scanned = scan_existing_topics(tmp.path());
        assert_eq!(scanned.get("2190953").map(|(_, c)| *c), Some(1));
        let tdir = &scanned.get("2190953").unwrap().0;
        assert!(tdir.ends_with("2018/08/16/Rahasyathrayam__2190953"));
    }
}
