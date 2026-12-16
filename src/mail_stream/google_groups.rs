//! Port of `doc_curation.mail_stream.google_groups`.

use chrono::{Datelike, Duration as ChronoDuration, NaiveDate, NaiveDateTime};
use curation_utils::file_helper::get_storage_name;
use curation_utils::scraping::BrowserSession;
use md_curation::file::{MdFile, Metadata};
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::ebook::pandoc_helper;

pub const MARKER_FILE_NAME: &str = ".groups_scrape_state.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GroupMessage {
    pub author: String,
    pub date: Option<NaiveDateTime>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompletionMarker {
    pub completed_on: NaiveDate,
    pub cutoff_used: Option<NaiveDate>,
}

fn source_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[Source\]\((https://groups\.google\.com[^)]+)\)").unwrap())
}
fn date_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^\]]*?(\d{4}-\d{2}-\d{2}), \d{2}:\d{2}:\d{2}").unwrap())
}

pub fn get_thread_id_from_url(url: &str) -> String {
    let no_frag = Regex::new(r"[?#].*$").unwrap().replace(url, "").to_string();
    let trimmed = no_frag.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed).to_string()
}

/// Scan archive: returns (thread_id -> count, list of message dates as YYYY-MM-DD).
pub fn scan_archive(dest_dir: &Path) -> (BTreeMap<String, usize>, Vec<String>) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut dates: Vec<String> = Vec::new();
    if !dest_dir.is_dir() {
        return (counts, dates);
    }
    let mut stack = vec![dest_dir.to_path_buf()];
    while let Some(p) = stack.pop() {
        let rd = match fs::read_dir(&p) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".md") {
                continue;
            }
            let content = match fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            if let Some(caps) = source_re().captures(&content) {
                let url = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let tid = get_thread_id_from_url(url);
                *counts.entry(tid).or_insert(0) += 1;
            }
            if let Some(caps) = date_re().captures(&content) {
                let d = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                if parse_iso_date(d).is_some() {
                    dates.push(d.to_string());
                }
            }
        }
    }
    (counts, dates)
}

pub fn get_archived_message_counts(dest_dir: &Path) -> BTreeMap<String, usize> {
    scan_archive(dest_dir).0
}

fn parse_iso_date(s: &str) -> Option<(i32, i32, i32)> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    Some((
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ))
}

fn days_from_civil(y: i32, m: i32, d: i32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = m as i64;
    let doy = (153 * (if mp > 2 { mp - 3 } else { mp + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as u64;
    era * 146097 + doe as i64 - 719468
}
fn iso_to_days(s: &str) -> Option<i64> {
    let (y, m, d) = parse_iso_date(s)?;
    Some(days_from_civil(y, m, d))
}
fn days_to_iso(mut days: i64) -> String {
    days += 719468;
    let era = if days >= 0 { days } else { days - 146096 } / 146097;
    let doe = (days - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02}", year, m, d)
}

/// Oldest (start, end) span without archived messages; None if dates are dense.
pub fn find_oldest_gap(dates: &[String], gap_days: i64) -> Option<(String, String)> {
    let mut unique: Vec<i64> = dates.iter().filter_map(|d| iso_to_days(d)).collect();
    unique.sort();
    unique.dedup();
    for w in unique.windows(2) {
        let (start, end) = (w[0], w[1]);
        if end - start > gap_days {
            return Some((days_to_iso(start), days_to_iso(end)));
        }
    }
    None
}

pub fn load_completion_marker(dest_dir: &Path) -> Option<CompletionMarker> {
    let path = dest_dir.join(MARKER_FILE_NAME);
    let raw = fs::read_to_string(path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let completed_on =
        NaiveDate::parse_from_str(val.get("completed_on")?.as_str()?, "%Y-%m-%d").ok()?;
    let cutoff_used = match val.get("cutoff_used").and_then(|v| v.as_str()) {
        Some(s) => Some(NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?),
        None => None,
    };
    Some(CompletionMarker {
        completed_on,
        cutoff_used,
    })
}

pub fn save_completion_marker(dest_dir: &Path, cutoff_used: Option<NaiveDate>) {
    if !dest_dir.is_dir() {
        return;
    }
    let today = chrono::Local::now().date_naive().format("%Y-%m-%d").to_string();
    let payload = json!({
        "completed_on": today,
        "cutoff_used": cutoff_used.map(|d| d.format("%Y-%m-%d").to_string()),
    });
    let tmp = dest_dir.join(format!("{MARKER_FILE_NAME}.tmp"));
    if fs::write(&tmp, payload.to_string()).is_ok() {
        let _ = fs::rename(&tmp, dest_dir.join(MARKER_FILE_NAME));
    }
}

pub fn cutoff_for_run(
    dates: &[String],
    marker: Option<&CompletionMarker>,
    gap_days: i64,
    overlap_days: i64,
    stale_days: i64,
    today: Option<NaiveDate>,
) -> Option<NaiveDate> {
    let today = today.unwrap_or_else(|| chrono::Local::now().date_naive());
    let mut candidates: Vec<NaiveDate> = Vec::new();
    let mut verified_through = NaiveDate::MIN;
    if let Some(m) = marker {
        verified_through = m.cutoff_used.unwrap_or(NaiveDate::MAX);
        candidates.push(m.completed_on - ChronoDuration::days(overlap_days));
    }
    if let Some((g_start, g_end)) = find_oldest_gap(dates, gap_days) {
        if let (Ok(gs), Ok(ge)) = (
            NaiveDate::parse_from_str(&g_start, "%Y-%m-%d"),
            NaiveDate::parse_from_str(&g_end, "%Y-%m-%d"),
        ) {
            if ge > verified_through {
                candidates.push(gs - ChronoDuration::days(overlap_days));
            }
        }
    }
    let parsed_dates: Vec<NaiveDate> = dates
        .iter()
        .filter_map(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .collect();
    if let Some(&newest) = parsed_dates.iter().max() {
        if (today - newest).num_days() > stale_days {
            candidates.push(newest - ChronoDuration::days(overlap_days));
        }
    }
    candidates.into_iter().min()
}

pub fn is_next_page_disabled_attr(aria_disabled: Option<&str>, disabled: Option<&str>) -> bool {
    for val in [aria_disabled, disabled].into_iter().flatten() {
        let v = val.trim().to_lowercase();
        if !v.is_empty() && v != "false" && v != "0" {
            return true;
        }
    }
    false
}

/// Parse a date token like "Jan 5, 2024", "January 5, 2024", "1/5/24" given today's iso.
pub fn parse_date_token(token: &str, today_iso: &str) -> Option<String> {
    let token = token.trim();
    let (ty, _tm, _td) = parse_iso_date(today_iso)?;
    let re = Regex::new(
        r"(?i)^(?P<mon>[A-Za-z]{3,9})\.?\s+(?P<day>\d{1,2})(?:,?\s+(?P<year>\d{4}))?$",
    )
    .ok()?;
    if let Some(caps) = re.captures(token) {
        let mon_str = caps.name("mon")?.as_str().to_lowercase();
        let day: i32 = caps.name("day")?.as_str().parse().ok()?;
        let month = month_from_name(&mon_str)?;
        let year: i32 = if let Some(y) = caps.name("year") {
            y.as_str().parse().ok()?
        } else {
            let mut y = ty;
            let candidate = days_from_civil(y, month, day);
            let today_days = iso_to_days(today_iso)?;
            if candidate > today_days {
                y -= 1;
            }
            y
        };
        let iso = format!("{:04}-{:02}-{:02}", year, month, day);
        if parse_iso_date(&iso).is_some() {
            return Some(iso);
        }
    }
    let re2 = Regex::new(r"^(?P<m>\d{1,2})/(?P<d>\d{1,2})/(?P<y>\d{2,4})$").ok()?;
    if let Some(caps) = re2.captures(token) {
        let m: i32 = caps.name("m")?.as_str().parse().ok()?;
        let d: i32 = caps.name("d")?.as_str().parse().ok()?;
        let mut y: i32 = caps.name("y")?.as_str().parse().ok()?;
        if y < 100 {
            y += 2000;
        }
        return Some(format!("{:04}-{:02}-{:02}", y, m, d));
    }
    None
}

fn month_from_name(name: &str) -> Option<i32> {
    let n = name.to_lowercase();
    let names = [
        "january", "february", "march", "april", "may", "june", "july", "august", "september",
        "october", "november", "december",
    ];
    for (i, full) in names.iter().enumerate() {
        if n == *full
            || n == &full[..3]
            || (full.len() > 3 && n == &full[..4])
            || (full.starts_with(&n) && n.len() >= 3)
        {
            return Some((i + 1) as i32);
        }
    }
    if n == "sept" {
        return Some(9);
    }
    None
}

/// Find last-activity date shown in text (last date-like token). `today_iso` bounds plausibility.
pub fn parse_listed_activity_date_from_text(text: &str, today_iso: &str) -> Option<String> {
    let months_pat = r"(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)";
    let pat = format!(
        r"(?i)\b{}\.?\s+\d{{1,2}}(?:,?\s+\d{{4}})?\b|\b\d{{1,2}}/\d{{1,2}}/\d{{2,4}}\b",
        months_pat
    );
    let re = Regex::new(&pat).ok()?;
    let mut best: Option<String> = None;
    for m in re.find_iter(text) {
        if let Some(parsed) = parse_date_token(m.as_str(), today_iso) {
            if let (Some(days), Some(today_days), Some(min_days)) = (
                iso_to_days(&parsed),
                iso_to_days(today_iso),
                iso_to_days("2000-01-01"),
            ) {
                if days >= min_days && days <= today_days {
                    best = Some(parsed);
                }
            }
        }
    }
    best
}

pub fn parse_listed_activity_date_html(row_html: &str, today_iso: &str) -> Option<NaiveDate> {
    let doc = Html::parse_fragment(row_html);
    let text = doc.root_element().text().collect::<Vec<_>>().join("\n");
    let iso = parse_listed_activity_date_from_text(&text, today_iso)?;
    NaiveDate::parse_from_str(&iso, "%Y-%m-%d").ok()
}

/// Parse message count from an aria-label or text lines.
pub fn parse_listed_message_count_from_aria_labels(
    labels: &[String],
    text_lines: &[String],
) -> Option<i64> {
    let re = Regex::new(r"(?i)(\d+)\s+messages?").ok()?;
    for label in labels {
        if let Some(caps) = re.captures(label) {
            if let Ok(n) = caps.get(1).unwrap().as_str().parse::<i64>() {
                return Some(n);
            }
        }
    }
    for line in text_lines {
        let t = line.trim();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = t.parse::<i64>() {
                return Some(n);
            }
        }
    }
    None
}

pub fn parse_listed_message_count_html(row_html: &str) -> Option<i64> {
    let doc = Html::parse_fragment(row_html);
    let sel = Selector::parse("[aria-label]").unwrap();
    let labels: Vec<String> = doc
        .select(&sel)
        .filter_map(|el| el.value().attr("aria-label").map(str::to_string))
        .collect();
    let txt: Vec<String> = doc
        .root_element()
        .text()
        .map(str::to_string)
        .collect();
    parse_listed_message_count_from_aria_labels(&labels, &txt)
}

pub fn get_date_from_section(doc: &Html) -> Option<NaiveDateTime> {
    let span_sel = Selector::parse("span").unwrap();
    let full_re = Regex::new(r"^[A-Z][a-z][a-z] \d+, \d{4},.+").unwrap();
    let time_re = Regex::new(r"^\d+:\d+").unwrap();
    let paren_re = Regex::new(r"\(.+?\)").unwrap();

    let mut matched: Option<String> = None;
    for sp in doc.select(&span_sel) {
        let t = sp.text().collect::<Vec<_>>().join("").trim().to_string();
        if full_re.is_match(&t) {
            matched = Some(t);
            break;
        }
    }
    if matched.is_none() {
        for sp in doc.select(&span_sel) {
            let t = sp.text().collect::<Vec<_>>().join("").trim().to_string();
            if time_re.is_match(&t) {
                matched = Some(t);
                break;
            }
        }
    }
    let raw = matched?;
    let cleaned = paren_re.replace_all(&raw, "").trim().to_string();
    for fmt in [
        "%b %d, %Y, %I:%M:%S %p",
        "%b %d, %Y, %I:%M %p",
        "%b %d, %Y, %H:%M:%S",
        "%b %d, %Y, %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(&cleaned, fmt) {
            return Some(dt);
        }
    }
    crate::blog::util::parse_date_flexible(&cleaned).and_then(|d| d.and_hms_opt(0, 0, 0))
}

pub fn parse_thread_sections(
    section_htmls: &[String],
    subject: &str,
    url: &str,
) -> Vec<GroupMessage> {
    let h3_sel = Selector::parse("h3").unwrap();
    let region_sel = Selector::parse("div[role='region']").unwrap();
    let mut messages: Vec<GroupMessage> = Vec::new();
    for sec_html in section_htmls {
        let doc = Html::parse_fragment(sec_html);
        let dt = get_date_from_section(&doc);
        let author_el = doc.select(&h3_sel).next();
        if author_el.is_none() {
            let body_txt = doc.root_element().text().collect::<Vec<_>>().join("");
            if messages.is_empty() {
                let d_str = dt
                    .map(|d| d.format("%Y-%m-%d, %H:%M:%S").to_string())
                    .unwrap_or_else(|| "UNKNOWN_DATE".to_string());
                messages.push(GroupMessage {
                    author: "UNKNOWN_AUTHOR".to_string(),
                    date: dt,
                    content: format!("[[UNKNOWN_AUTHOR\t{d_str} [Source]({url})]]\n\n{body_txt}"),
                });
            } else if let Some(last) = messages.last_mut() {
                last.content = format!("{}\n\n{body_txt}", last.content);
            }
            continue;
        }
        let author = author_el
            .unwrap()
            .text()
            .collect::<Vec<_>>()
            .join("")
            .trim()
            .to_string();
        let region = doc.select(&region_sel).next();
        let body = if let Some(reg) = region {
            let rhtml = reg.html();
            pandoc_helper::get_md_with_pandoc(&rhtml, Some("html"), None)
                .unwrap_or_else(|_| reg.text().collect::<Vec<_>>().join(""))
        } else {
            String::new()
        };
        let d_str = dt
            .map(|d| d.format("%Y-%m-%d, %H:%M:%S").to_string())
            .unwrap_or_else(|| "UNKNOWN_DATE".to_string());
        let content = format!("[[{author}\t{d_str} [Source]({url})]]\n\n{body}");
        messages.push(GroupMessage {
            author,
            date: dt,
            content,
        });
    }
    let _ = subject;
    messages
}

pub fn dump_messages_to_files(
    messages: &[GroupMessage],
    subject: &str,
    dest_dir: &Path,
    url: &str,
    dry_run: bool,
) -> Result<(), String> {
    if messages.is_empty() {
        return Ok(());
    }
    let subj_slug = get_storage_name(subject, None, Some(100), "auto", false)
        .unwrap_or_else(|_| "thread".to_string());
    let base_url = url.rsplit('/').next().unwrap_or("");
    let suffix: String = base_url.chars().take(2).collect();
    let thread_subdir = format!("{subj_slug}__{suffix}");

    let dated = messages.iter().find_map(|m| m.date);
    let thread_dir = match dated {
        Some(d) => dest_dir.join(format!(
            "{}/{:02}/{:02}/{thread_subdir}",
            d.year(),
            d.month(),
            d.day()
        )),
        None => dest_dir.join("undated").join(thread_subdir),
    };
    for (index, msg) in messages.iter().enumerate() {
        let title = format!("{index:03} {}", msg.author);
        let slug = get_storage_name(&title, None, Some(100), "auto", false)
            .unwrap_or_else(|_| format!("{index:03}"));
        let fp = thread_dir.join(format!("{slug}.md"));
        let mut mf = MdFile::new(fp.to_string_lossy().into_owned(), None);
        let mut meta = Metadata::new();
        meta.insert("title".into(), Value::String(title));
        mf.dump_to_file(&meta, &msg.content, dry_run, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn dump_messages_by_subject(
    messages: &[GroupMessage],
    subject: &str,
    dest_dir: &Path,
    dry_run: bool,
) -> Result<(), String> {
    let Some(last) = messages.last() else {
        return Ok(());
    };
    let slug = get_storage_name(subject, None, Some(100), "auto", false)
        .unwrap_or_else(|_| "thread".to_string());
    let fp = dest_dir.join(format!("{slug}.md"));
    let mut mf = MdFile::new(fp.to_string_lossy().into_owned(), None);
    let mut meta = Metadata::new();
    meta.insert("title".into(), Value::String(subject.to_string()));
    mf.dump_to_file(&meta, &last.content, dry_run, false)
        .map_err(|e| e.to_string())
}

pub fn get_thread_messages_browser(
    url: &str,
    browser: &BrowserSession,
) -> Result<(Vec<GroupMessage>, String), String> {
    browser.get(url).map_err(|e| e.to_string())?;
    let _ = browser.execute_script(
        "var links = document.querySelectorAll('a'); for (var i=0;i<links.length;i++){ if (links[i].textContent==='\\uE946') { links[i].click(); break; } }",
        vec![],
    );
    std::thread::sleep(Duration::from_secs(2));
    let html = browser.page_source().map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let h1_sel = Selector::parse("h1").unwrap();
    let subject = doc
        .select(&h1_sel)
        .next()
        .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
        .unwrap_or_default();
    let sec_sel = Selector::parse("section").unwrap();
    let sections: Vec<String> = doc.select(&sec_sel).map(|el| el.inner_html()).collect();
    let msgs = parse_thread_sections(&sections, &subject, url);
    Ok((msgs, subject))
}

#[allow(clippy::too_many_arguments)]
pub fn scrape_threads_backwards(
    url: &str,
    dest_dir: &Path,
    dry_run: bool,
    headless: bool,
    start_url: Option<&str>,
    shard: Option<(usize, usize)>,
) -> Result<Vec<String>, String> {
    let base_browser = BrowserSession::new_chrome(headless).map_err(|e| e.to_string())?;
    let thread_browser = BrowserSession::new_firefox(headless).map_err(|e| e.to_string())?;
    let (archived_counts, archive_dates) = scan_archive(dest_dir);
    let cutoff = if start_url.is_some() {
        None
    } else {
        cutoff_for_run(
            &archive_dates,
            load_completion_marker(dest_dir).as_ref(),
            14,
            7,
            30,
            None,
        )
    };
    if let Some((idx, total)) = shard {
        if idx >= total {
            return Err(format!("Invalid shard ({idx}, {total})"));
        }
    }

    base_browser.get(url).map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_secs(2));

    let mut seen_thread_urls = HashSet::new();
    let mut failed_urls = Vec::new();
    let mut pending_start = start_url.map(|s| s.to_string());
    let mut start_matched = start_url.is_none();
    let mut stalled_pages = 0usize;
    let mut stalled_out = false;
    let row_sel = Selector::parse(r#"[role="row"]"#).unwrap();
    let a_sel = Selector::parse("a").unwrap();
    let next_sel = Selector::parse(r#"[aria-label="Next page"]"#).unwrap();
    let base_gg = url::Url::parse("https://groups.google.com/").unwrap();
    let today_iso = chrono::Local::now().date_naive().format("%Y-%m-%d").to_string();

    loop {
        let html = base_browser.page_source().map_err(|e| e.to_string())?;
        let doc = Html::parse_document(&html);
        let mut page_urls = Vec::new();
        let mut stop_reached = false;

        for row in doc.select(&row_sel) {
            let Some(anchor) = row.select(&a_sel).next() else {
                continue;
            };
            let Some(href) = anchor.value().attr("href") else {
                continue;
            };
            let thread_url = base_gg
                .join(href)
                .map(|u| u.to_string())
                .unwrap_or_else(|_| href.to_string());
            let row_html = row.html();
            if let Some(c) = cutoff {
                if let Some(ad) = parse_listed_activity_date_html(&row_html, &today_iso) {
                    if ad < c {
                        stop_reached = true;
                        break;
                    }
                }
            }
            page_urls.push(thread_url.clone());
            if seen_thread_urls.contains(&thread_url) {
                continue;
            }
            if let Some(ref s_suf) = pending_start {
                if !thread_url.ends_with(s_suf) {
                    continue;
                }
                pending_start = None;
                start_matched = true;
            }
            if let Some((shard_idx, shard_total)) = shard {
                let digest = md5_or_sha256_mod(&thread_url, shard_total);
                if digest != shard_idx {
                    continue;
                }
            }
            let tid = get_thread_id_from_url(&thread_url);
            let archived_cnt = archived_counts.get(&tid).copied();
            let listed_cnt = parse_listed_message_count_html(&row_html);
            if let Some(ac) = archived_cnt {
                if listed_cnt.map(|lc| lc <= ac as i64).unwrap_or(true) {
                    continue;
                }
            }
            match get_thread_messages_browser(&thread_url, &thread_browser) {
                Ok((msgs, subj)) => {
                    let _ = dump_messages_to_files(&msgs, &subj, dest_dir, &thread_url, dry_run);
                }
                Err(_) => failed_urls.push(thread_url),
            }
        }
        if stop_reached {
            break;
        }
        let new_urls: Vec<String> = page_urls
            .iter()
            .filter(|u| !seen_thread_urls.contains(*u))
            .cloned()
            .collect();
        seen_thread_urls.extend(page_urls);
        if new_urls.is_empty() {
            stalled_pages += 1;
            if stalled_pages >= 2 {
                stalled_out = true;
                break;
            }
        } else {
            stalled_pages = 0;
        }

        let Some(next_btn) = doc.select(&next_sel).next() else {
            break;
        };
        if is_next_page_disabled_attr(
            next_btn.value().attr("aria-disabled"),
            next_btn.value().attr("disabled"),
        ) {
            break;
        }
        let _ = base_browser.execute_script(
            "var b = document.querySelector('[aria-label=\"Next page\"]'); if (b) b.click();",
            vec![],
        );
        std::thread::sleep(Duration::from_secs(2));
    }

    if start_url.is_some() && !start_matched {
        failed_urls.push(format!("backfill-start:{}", start_url.unwrap()));
    }
    if failed_urls.is_empty() && !dry_run && !stalled_out && shard.is_none() {
        save_completion_marker(dest_dir, cutoff);
    }
    Ok(failed_urls)
}

fn md5_or_sha256_mod(s: &str, m: usize) -> usize {
    let h = sha2::Sha256::digest(s.as_bytes());
    let mut acc = 0usize;
    for &b in h.iter() {
        acc = (acc * 256 + (b as usize)) % m;
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_msg(dest: &Path, date_path: &str, thread_dir: &str, fname: &str, tid: Option<&str>) {
        let fp = dest.join(date_path).join(thread_dir).join(fname);
        fs::create_dir_all(fp.parent().unwrap()).unwrap();
        let content = match tid {
            None => "[[author\t2022-01-01, 10:00:00]]\n\nbody without a source link\n".to_string(),
            Some(id) => format!(
                "[[author\t2022-01-01, 10:00:00 [Source](https://groups.google.com/g/testgroup/c/{id})]]\n\nbody\n"
            ),
        };
        fs::write(fp, content).unwrap();
    }

    #[test]
    fn test_get_thread_id_from_url() {
        assert_eq!(get_thread_id_from_url("https://groups.google.com/g/foo/c/abc123?pli=1"), "abc123");
        assert_eq!(get_thread_id_from_url("https://groups.google.com/g/foo/c/abc123/"), "abc123");
    }

    #[test]
    fn test_get_archived_message_counts() {
        let tmp = tempfile::tempdir().unwrap();
        write_msg(tmp.path(), "2022/01/01", "thread", "000_a.md", Some("AAA"));
        write_msg(tmp.path(), "2022/01/01", "thread", "001_b.md", Some("AAA"));
        write_msg(tmp.path(), "2022/01/02", "thread", "000_a.md", Some("BBB?pli=1"));
        write_msg(tmp.path(), "2022/01/03", "thread", "000_a.md", None);
        let counts = get_archived_message_counts(tmp.path());
        assert_eq!(counts.get("AAA"), Some(&2));
        assert_eq!(counts.get("BBB"), Some(&1));
        assert_eq!(counts.len(), 2);
        assert!(get_archived_message_counts(&tmp.path().join("no-such")).is_empty());
    }

    #[test]
    fn test_parse_listed_message_count() {
        assert_eq!(
            parse_listed_message_count_html(r#"<div><a href="/g/x/c/AAA">t</a><span aria-label="it has 112 messages">112</span></div>"#),
            Some(112)
        );
        assert_eq!(
            parse_listed_message_count_html(r#"<div><a href="/g/x/c/AAA">t</a><span aria-label="it has 1 message">1</span></div>"#),
            Some(1)
        );
        assert_eq!(parse_listed_message_count_html(r#"<div><a href="/g/x/c/AAA">t</a></div>"#), None);
    }

    #[test]
    fn test_find_oldest_gap_and_cutoff_for_run() {
        let gap_dates = vec!["2020-09-12".into(), "2020-09-01".into(), "2026-11-13".into()];
        let dense_dates = vec!["2026-11-13".into(), "2026-11-10".into(), "2026-11-01".into()];
        assert_eq!(
            find_oldest_gap(&gap_dates, 14),
            Some(("2020-09-12".into(), "2026-11-13".into()))
        );
        assert_eq!(find_oldest_gap(&dense_dates, 14), None);

        let today = NaiveDate::from_ymd_opt(2026, 11, 14).unwrap();
        assert_eq!(
            cutoff_for_run(&gap_dates, None, 14, 7, 30, Some(today)),
            NaiveDate::from_ymd_opt(2020, 9, 5)
        );
        assert_eq!(cutoff_for_run(&dense_dates, None, 14, 7, 30, Some(today)), None);
    }

    #[test]
    fn test_is_next_page_disabled_attr() {
        assert!(is_next_page_disabled_attr(Some("true"), None));
        assert!(!is_next_page_disabled_attr(Some("false"), None));
        assert!(!is_next_page_disabled_attr(None, None));
        assert!(is_next_page_disabled_attr(None, Some("disabled")));
    }

    #[test]
    fn test_parse_listed_activity_date_from_text() {
        let today = "2026-11-14";
        assert_eq!(
            parse_listed_activity_date_from_text("<div>Nov 13</div>", today).as_deref(),
            Some("2026-11-13")
        );
        assert_eq!(
            parse_listed_activity_date_from_text("Dec 20", "2026-01-05").as_deref(),
            Some("2025-12-20")
        );
        assert_eq!(
            parse_listed_activity_date_from_text("11/14/25", today).as_deref(),
            Some("2025-11-14")
        );
        assert_eq!(
            parse_listed_activity_date_from_text("Oct 17, 2021", today).as_deref(),
            Some("2021-10-17")
        );
        assert_eq!(parse_listed_activity_date_from_text("Junaid 7", today), None);
        assert_eq!(parse_listed_activity_date_from_text("3/4/40", today), None);
        assert_eq!(
            parse_listed_activity_date_from_text("met on Nov 1\nNov 13", today).as_deref(),
            Some("2026-11-13")
        );
    }
}
