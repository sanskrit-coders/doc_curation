//! Bhakti List / `ramanuja.org` mail-stream archiver
//! ported from `doc_curation_projects/sites/ramanuja_org.py`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use chrono::{Datelike, NaiveDate};
use curation_utils::file_helper::get_storage_name;
use md_curation::file::{MdFile, Metadata};
use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::blocking::Client;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;
use walkdir::WalkDir;

pub const BASE_URL: &str = "https://www.ramanuja.org/sri/BhaktiListArchives/Article";
pub const HOME_URL: &str =
    "https://www.ramanuja.org/sri/BhaktiListArchives/HomePage?from=Web.BhaktiListArchives";
pub const DEST_BASE: &str = "/home/vvasuki/gitland/hindu-comm/mail_stream/rAmAnuja_org";

#[derive(Debug, Clone)]
pub struct ThreadArticleRef {
    pub p: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct ScrapedArticle {
    pub title: String,
    pub index_title: String,
    pub author: Option<String>,
    pub date_str: Option<String>,
    pub date: Option<NaiveDate>,
    pub body: String,
    pub url: String,
}

fn build_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0")
        .build()
        .map_err(|e| e.to_string())
}

fn get_html(client: &Client, url: &str, retries: usize, delay_secs: u64) -> Result<Html, String> {
    for attempt in 1..=retries {
        if let Ok(resp) = client.get(url).send() {
            if resp.status().is_success() {
                if let Ok(text) = resp.text() {
                    return Ok(Html::parse_document(&text));
                }
            }
        }
        if attempt < retries {
            thread::sleep(Duration::from_secs(delay_secs * attempt as u64));
        }
    }
    Err(format!("Failed to fetch {url}"))
}

fn p_from_href(href: &str) -> Option<String> {
    let base = Url::parse("https://www.ramanuja.org/sri/BhaktiListArchives/").ok()?;
    let full = base.join(href).ok()?;
    full.query_pairs()
        .find(|(k, _)| k == "p")
        .map(|(_, v)| v.into_owned())
}

pub fn parse_home(client: &Client) -> Result<Vec<(String, String)>, String> {
    let doc = get_html(client, HOME_URL, 5, 5)?;
    let sel = Selector::parse("a[href]").unwrap();
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for a in doc.select(&sel) {
        let Some(href) = a.value().attr("href") else { continue };
        if !href.contains("Article?p=") {
            continue;
        }
        let Some(p) = p_from_href(href) else { continue };
        if !p.ends_with("/index.html") {
            continue;
        }
        let stream = if p.starts_with("poetry/") {
            "poetry"
        } else if p.starts_with("rituals/") {
            "rituals"
        } else {
            "bhakti-list"
        }
        .to_string();
        if seen.insert((stream.clone(), p.clone())) {
            entries.push((stream, p));
        }
    }
    Ok(entries)
}

pub fn parse_month_index(client: &Client, p_param: &str) -> Result<Vec<Vec<ThreadArticleRef>>, String> {
    let url = format!("{BASE_URL}?p={p_param}");
    let doc = get_html(client, &url, 5, 5)?;
    let month_dir = p_param.replace("/index.html", "");
    let month_unquoted = percent_decode_str(&month_dir).decode_utf8_lossy().into_owned();
    let sel = Selector::parse("a[href*='Article?p=']").unwrap();
    let mut seen = HashSet::new();
    let mut items: Vec<(usize, String, String)> = Vec::new();

    for a in doc.select(&sel) {
        let Some(href) = a.value().attr("href") else { continue };
        let Some(p) = p_from_href(href) else { continue };
        if p.ends_with("/index.html") || p.ends_with('/') {
            continue;
        }
        let pu = percent_decode_str(&p).decode_utf8_lossy().into_owned();
        if !pu.starts_with(&format!("{month_unquoted}/")) || !seen.insert(p.clone()) {
            continue;
        }
        let base = Path::new(&pu).file_name().and_then(|s| s.to_str()).unwrap_or("");
        if matches!(base, "date.html" | "subject.html" | "author.html" | "attachment.html") {
            continue;
        }
        let mut depth = 0usize;
        let mut cur = a.parent();
        let mut skipped_first_li = false;
        while let Some(node) = cur {
            if let Some(el) = node.value().as_element() {
                if el.name() == "li" {
                    if skipped_first_li {
                        depth += 1;
                    } else {
                        skipped_first_li = true;
                    }
                }
            }
            cur = node.parent();
        }
        let title: String = a.text().collect::<Vec<_>>().join(" ");
        let title = Regex::new(r"\s+").unwrap().replace_all(title.trim(), " ").into_owned();
        items.push((depth, p, title));
    }

    let mut threads: Vec<Vec<ThreadArticleRef>> = Vec::new();
    let mut current: Vec<ThreadArticleRef> = Vec::new();
    for (depth, p, title) in items {
        if depth == 0 || current.is_empty() {
            if !current.is_empty() {
                threads.push(std::mem::take(&mut current));
            }
        }
        current.push(ThreadArticleRef { p, title });
    }
    if !current.is_empty() {
        threads.push(current);
    }
    Ok(threads)
}

pub fn parse_date_loose(date_str: Option<&str>) -> Option<NaiveDate> {
    let s = date_str?.trim();
    if s.is_empty() {
        return None;
    }
    let re = Regex::new(r"(?i)\b(\d{1,2})\s+([A-Za-z]{3,9})\s+(\d{4})\b").unwrap();
    if let Some(cap) = re.captures(s) {
        let day: u32 = cap[1].parse().ok()?;
        let year: i32 = cap[3].parse().ok()?;
        let m_low = cap[2].to_lowercase();
        let month = match &m_low[..m_low.len().min(3)] {
            "jan" => 1,
            "feb" => 2,
            "mar" => 3,
            "apr" => 4,
            "may" => 5,
            "jun" => 6,
            "jul" => 7,
            "aug" => 8,
            "sep" => 9,
            "oct" => 10,
            "nov" => 11,
            "dec" => 12,
            _ => return None,
        };
        return NaiveDate::from_ymd_opt(year, month, day);
    }
    let re_iso = Regex::new(r"\b(\d{4})-(\d{2})-(\d{2})\b").unwrap();
    if let Some(cap) = re_iso.captures(s) {
        return NaiveDate::from_ymd_opt(
            cap[1].parse().ok()?,
            cap[2].parse().ok()?,
            cap[3].parse().ok()?,
        );
    }
    None
}

pub fn scrape_article(client: &Client, p_param: &str) -> Result<ScrapedArticle, String> {
    let url = format!("{BASE_URL}?p={p_param}");
    let doc = get_html(client, &url, 5, 5)?;
    let sel_h1 = Selector::parse("h1").unwrap();
    let title = doc
        .select(&sel_h1)
        .next()
        .map(|el| el.text().collect::<Vec<_>>().join(" ").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "UNKNOWN".to_string());

    let sel_auth = Selector::parse("a[href*='google.com/search']").unwrap();
    let mut author = None;
    for a in doc.select(&sel_auth) {
        let txt = a.text().collect::<Vec<_>>().join(" ").trim().to_string();
        if !txt.is_empty() && !txt.to_lowercase().contains("ramanuja.org") {
            author = Some(txt);
            break;
        }
    }

    let sel_time = Selector::parse("#atime, .atime").unwrap();
    let date_str = doc.select(&sel_time).next().map(|el| {
        el.text()
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .trim_start_matches('•')
            .trim()
            .to_string()
    });
    let date = parse_date_loose(date_str.as_deref());

    let sel_msg = Selector::parse("div.bhakti-list-message").unwrap();
    let sel_pre = Selector::parse("pre").unwrap();
    let body = if let Some(msg) = doc.select(&sel_msg).next() {
        if let Some(pre) = msg.select(&sel_pre).next() {
            pre.text().collect::<String>()
        } else {
            msg.text().collect::<Vec<_>>().join("\n")
        }
    } else if let Some(pre) = doc.select(&sel_pre).next() {
        pre.text().collect::<String>()
    } else {
        String::new()
    };

    Ok(ScrapedArticle {
        title,
        index_title: String::new(),
        author,
        date_str,
        date,
        body: body.trim_matches('\n').to_string(),
        url,
    })
}

fn thread_dir_path(
    dest_base: &Path,
    stream: &str,
    first_dt: Option<NaiveDate>,
    thread_title: &str,
    thread_id: &str,
) -> PathBuf {
    let subject_slug = get_storage_name(
        if thread_title.is_empty() { "unknown" } else { thread_title },
        None,
        None,
        "auto",
        false,
    )
    .unwrap_or_else(|_| "unknown".to_string());
    let tid8: String = thread_id.chars().take(8).collect();
    let sub = format!("{subject_slug}__{tid8}");
    match first_dt {
        Some(dt) => dest_base
            .join(stream)
            .join(format!("{}", dt.year()))
            .join(format!("{:02}", dt.month()))
            .join(format!("{:02}", dt.day()))
            .join(sub),
        None => dest_base.join(stream).join("undated").join(sub),
    }
}

fn find_existing_thread_dir(
    dest_base: &Path,
    stream: &str,
    thread_id: &str,
    expected_count: usize,
    root_p: &str,
) -> Option<(PathBuf, usize)> {
    let tid8: String = thread_id.chars().take(8).collect();
    let suffix = format!("__{tid8}");
    let stream_dir = dest_base.join(stream);
    if !stream_dir.is_dir() {
        return None;
    }
    let root_unq = percent_decode_str(root_p).decode_utf8_lossy().into_owned();
    for ent in WalkDir::new(&stream_dir).into_iter().filter_map(|e| e.ok()) {
        if !ent.file_type().is_dir() {
            continue;
        }
        let dname = ent.file_name().to_string_lossy();
        if !dname.ends_with(&suffix) {
            continue;
        }
        let existing: Vec<PathBuf> = fs::read_dir(ent.path())
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
            .collect();
        if existing.len() < expected_count {
            continue;
        }
        if let Some(first_md) = existing.first() {
            if let Ok(txt) = fs::read_to_string(first_md) {
                let head: String = txt.chars().take(500).collect();
                if head.contains(&format!("p={root_p}")) || head.contains(&format!("p={root_unq}")) {
                    return Some((ent.into_path(), existing.len()));
                }
            }
        }
    }
    None
}

pub fn dump_thread(
    client: &Client,
    dest_base: &Path,
    stream: &str,
    articles: &[ThreadArticleRef],
    dry_run: bool,
) -> Result<usize, String> {
    if articles.is_empty() {
        return Ok(0);
    }
    let root_p = percent_decode_str(&articles[0].p).decode_utf8_lossy().into_owned();
    let thread_id = Path::new(&root_p)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("0000");
    if let Some((_, cnt)) = find_existing_thread_dir(dest_base, stream, thread_id, articles.len(), &root_p) {
        return Ok(cnt);
    }

    let mut root = scrape_article(client, &articles[0].p)?;
    root.index_title = articles[0].title.clone();
    let thread_title = if !root.title.is_empty() {
        root.title.clone()
    } else if !root.index_title.is_empty() {
        root.index_title.clone()
    } else {
        "UNKNOWN".to_string()
    };
    let mut first_dt = root.date;
    let tdir_init = thread_dir_path(dest_base, stream, first_dt, &thread_title, thread_id);
    if tdir_init.is_dir() {
        let cnt = fs::read_dir(&tdir_init)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("md"))
            .count();
        if cnt >= articles.len() {
            return Ok(cnt);
        }
    }

    let mut messages = vec![root];
    for art in &articles[1..] {
        thread::sleep(Duration::from_millis(300));
        if let Ok(mut data) = scrape_article(client, &art.p) {
            data.index_title = art.title.clone();
            messages.push(data);
        }
    }
    if first_dt.is_none() {
        first_dt = messages.iter().find_map(|m| m.date);
    }
    let tdir = thread_dir_path(dest_base, stream, first_dt, &thread_title, thread_id);
    for (idx, msg) in messages.iter().enumerate() {
        let author = msg.author.as_deref().unwrap_or("UNKNOWN_AUTHOR");
        let date_str = msg.date_str.as_deref().unwrap_or("UNKNOWN_DATE");
        let title = format!("{idx:03} {author}");
        let fname = format!(
            "{}.md",
            get_storage_name(&title, None, None, "auto", false).unwrap_or_else(|_| format!("{idx:03}"))
        );
        let fpath = tdir.join(fname);
        if fpath.exists() {
            continue;
        }
        let content = format!("[[{author}\t{date_str} [Source]({})]]\n\n{}\n", msg.url, msg.body);
        let mut mf = MdFile::new(fpath.to_string_lossy().into_owned(), None);
        let mut meta = Metadata::new();
        meta.insert("title".to_string(), Value::String(title));
        mf.dump_to_file(&meta, &content, dry_run, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(messages.len())
}

pub fn archive_bhakti_list(
    dest_base: Option<&Path>,
    streams: Option<&[&str]>,
    dry_run: bool,
) -> Result<usize, String> {
    let client = build_client()?;
    let base = dest_base.unwrap_or_else(|| Path::new(DEST_BASE));
    let mut entries = parse_home(&client)?;
    if let Some(st) = streams {
        let set: HashSet<&str> = st.iter().copied().collect();
        entries.retain(|(s, _)| set.contains(s.as_str()));
    }
    let mut total = 0usize;
    for (stream, p_param) in entries {
        let Ok(threads) = parse_month_index(&client, &p_param) else {
            continue;
        };
        for th in threads {
            if let Ok(cnt) = dump_thread(&client, base, &stream, &th, dry_run) {
                total += cnt;
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
    Ok(total)
}
