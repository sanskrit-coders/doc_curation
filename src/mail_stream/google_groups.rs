//! Pure helpers ported from `doc_curation.mail_stream.google_groups`.
//! Selenium/browser interaction and live fetching stay in Python shell.

use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn source_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[Source\]\((https://groups\.google\.com[^)]+)\)").unwrap())
}
fn date_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^\]]*?(\d{4}-\d{2}-\d{2}), \d{2}:\d{2}:\d{2}").unwrap())
}

pub fn get_thread_id_from_url(url: &str) -> String {
    // regex.sub(r"[?#].*$", "", url.rstrip("/")).rsplit("/", 1)[-1]
    let no_frag = Regex::new(r"[?#].*$").unwrap().replace(url, "").to_string();
    let trimmed = no_frag.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed).to_string()
}

/// Scan archive: returns (thread_id -> count, list of message dates as YYYY-MM-DD).
pub fn scan_archive(dest_dir: &Path) -> (BTreeMap<String, usize>, Vec<String>) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut dates: Vec<String> = Vec::new();
    if !dest_dir.is_dir() { return (counts, dates); }
    let mut stack = vec![dest_dir.to_path_buf()];
    while let Some(p) = stack.pop() {
        let rd = match fs::read_dir(&p) { Ok(r) => r, Err(_) => continue };
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() { stack.push(path); continue; }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".md") { continue; }
            let content = match fs::read_to_string(&path) { Ok(s) => s, Err(_) => continue };
            if let Some(caps) = source_re().captures(&content) {
                let url = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let tid = get_thread_id_from_url(url);
                *counts.entry(tid).or_insert(0) += 1;
            }
            if let Some(caps) = date_re().captures(&content) {
                let d = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                // validate
                if parse_iso_date(d).is_some() {
                    dates.push(d.to_string());
                }
            }
        }
    }
    (counts, dates)
}

fn parse_iso_date(s: &str) -> Option<(i32, i32, i32)> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 { return None; }
    Some((parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?))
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
    let (y,m,d) = parse_iso_date(s)?;
    Some(days_from_civil(y,m,d))
}
fn days_to_iso(mut days: i64) -> String {
    // Howard Hinnant civil_from_days
    days += 719468;
    let era = if days >= 0 { days } else { days - 146096 } / 146097;
    let doe = (days - era * 146097) as u64;
    let yoe = (doe - doe/1460 + doe/36524 - doe/146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365*yoe + yoe/4 - yoe/100);
    let mp = (5*doy + 2)/153;
    let d = doy - (153*mp+2)/5 + 1;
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
    // Month name formats
    let re = Regex::new(r"(?i)^(?P<mon>[A-Za-z]{3,9})\.?\s+(?P<day>\d{1,2})(?:,?\s+(?P<year>\d{4}))?$").ok()?;
    if let Some(caps) = re.captures(token) {
        let mon_str = caps.name("mon")?.as_str().to_lowercase();
        let day: i32 = caps.name("day")?.as_str().parse().ok()?;
        let month = month_from_name(&mon_str)?;
        let year: i32 = if let Some(y) = caps.name("year") { y.as_str().parse().ok()? } else {
            // infer year relative to today
            let mut y = ty;
            let candidate = days_from_civil(y, month, day);
            let today_days = iso_to_days(today_iso)?;
            if candidate > today_days { y -= 1; }
            y
        };
        let iso = format!("{:04}-{:02}-{:02}", year, month, day);
        // validate roundtrip-ish
        if parse_iso_date(&iso).is_some() { return Some(iso); }
    }
    // numeric formats
    let re2 = Regex::new(r"^(?P<m>\d{1,2})/(?P<d>\d{1,2})/(?P<y>\d{2,4})$").ok()?;
    if let Some(caps) = re2.captures(token) {
        let m: i32 = caps.name("m")?.as_str().parse().ok()?;
        let d: i32 = caps.name("d")?.as_str().parse().ok()?;
        let mut y: i32 = caps.name("y")?.as_str().parse().ok()?;
        if y < 100 { y += 2000; }
        return Some(format!("{:04}-{:02}-{:02}", y, m, d));
    }
    None
}

fn month_from_name(name: &str) -> Option<i32> {
    let n = name.to_lowercase();
    let names = ["january","february","march","april","may","june","july","august","september","october","november","december"];
    for (i, full) in names.iter().enumerate() {
        if n == *full || n == &full[..3] || (full.len() > 3 && n == &full[..4]) || (full.starts_with(&n) && n.len() >= 3) {
            return Some((i+1) as i32);
        }
    }
    // handle "sept"
    if n == "sept" { return Some(9); }
    None
}

/// Find last-activity date shown in text (last date-like token). `today_iso` bounds plausibility.
pub fn parse_listed_activity_date_from_text(text: &str, today_iso: &str) -> Option<String> {
    let months_pat = r"(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)";
    let pat = format!(r"(?i)\b{}\.?\s+\d{{1,2}}(?:,?\s+\d{{4}})?\b|\b\d{{1,2}}/\d{{1,2}}/\d{{2,4}}\b", months_pat);
    let re = Regex::new(&pat).ok()?;
    let mut best: Option<String> = None;
    for m in re.find_iter(text) {
        if let Some(parsed) = parse_date_token(m.as_str(), today_iso) {
            if let (Some(days), Some(today_days), Some(min_days)) = (iso_to_days(&parsed), iso_to_days(today_iso), iso_to_days("2000-01-01")) {
                if days >= min_days && days <= today_days {
                    best = Some(parsed);
                }
            }
        }
    }
    best
}

/// Parse message count from an aria-label or text lines.
pub fn parse_listed_message_count_from_aria_labels(labels: &[String], text_lines: &[String]) -> Option<i64> {
    let re = Regex::new(r"(?i)(\d+)\s+messages?").ok()?;
    for label in labels {
        if let Some(caps) = re.captures(label) {
            if let Ok(n) = caps.get(1).unwrap().as_str().parse::<i64>() { return Some(n); }
        }
    }
    for line in text_lines {
        let t = line.trim();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = t.parse::<i64>() { return Some(n); }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_get_thread_id_from_url() {
        assert_eq!(get_thread_id_from_url("https://groups.google.com/g/foo/c/abc123?pli=1"), "abc123");
        assert_eq!(get_thread_id_from_url("https://groups.google.com/g/foo/c/abc123/"), "abc123");
    }
    #[test]
    fn test_find_oldest_gap() {
        let dates = vec!["2024-01-01".to_string(), "2024-01-02".to_string(), "2024-02-01".to_string()];
        let gap = find_oldest_gap(&dates, 14);
        assert_eq!(gap, Some(("2024-01-02".to_string(), "2024-02-01".to_string())));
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
        let d = parse_listed_activity_date_from_text("Something\nJan 5, 2024\n", "2026-12-13");
        assert_eq!(d.as_deref(), Some("2024-01-05"));
    }
}
