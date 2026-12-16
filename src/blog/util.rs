//! Pure helpers ported from `doc_curation.blog.__init__`.

use chrono::{Datelike, DateTime, NaiveDate};
use regex::Regex;

pub fn is_valid_article_date_year(year: i32, current_year: i32) -> bool {
    year >= 1995 && year <= current_year + 1
}

pub fn is_valid_article_date(date: NaiveDate) -> bool {
    let cur_year = chrono::Local::now().year();
    is_valid_article_date_year(date.year(), cur_year)
}

/// Flexible date parser supporting ISO-8601, RFC 2822/3339, and common English formats.
pub fn parse_date_flexible(s: &str) -> Option<NaiveDate> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.date_naive());
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(trimmed) {
        return Some(dt.date_naive());
    }
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Some(d);
    }
    if let Some(d) = trimmed.get(..10).and_then(|sub| NaiveDate::parse_from_str(sub, "%Y-%m-%d").ok()) {
        return Some(d);
    }
    for fmt in [
        "%Y/%m/%d",
        "%B %d, %Y",
        "%b %d, %Y",
        "%B %d %Y",
        "%b %d %Y",
        "%d %B %Y",
        "%d %b %Y",
        "%A, %B %d, %Y",
        "%a, %d %b %Y %H:%M:%S %Z",
        "%a, %d %b %Y %H:%M:%S %z",
    ] {
        if let Ok(d) = NaiveDate::parse_from_str(trimmed, fmt) {
            return Some(d);
        }
        if let Ok(dt) = DateTime::parse_from_str(trimmed, fmt) {
            return Some(dt.date_naive());
        }
    }
    extract_date_with_regex(trimmed).and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d))
}

/// Extract a plausible article date string from text, returning (year, month, day) if found.
pub fn extract_date_with_regex(text: &str) -> Option<(i32, u32, u32)> {
    let p1 = r"\b(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-zA-Z]*\.?\s+\d{1,2},?\s+\d{4}\b";
    let p2 = r"\b\d{1,2}\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-zA-Z]*\.?\s+\d{4}\b";
    let p3 = r"\b\d{4}[-/]\d{1,2}[-/]\d{1,2}\b";
    let combined = format!("({})|({})|({})", p1, p2, p3);
    let re = Regex::new(&format!("(?i){}", combined)).ok()?;
    let m = re.find(text)?;
    parse_date_token(m.as_str())
}

fn month_from_name(name: &str) -> Option<u32> {
    let n = name.to_lowercase();
    let n3 = &n[..n.len().min(3)];
    match n3 {
        "jan" => Some(1), "feb" => Some(2), "mar" => Some(3), "apr" => Some(4),
        "may" => Some(5), "jun" => Some(6), "jul" => Some(7), "aug" => Some(8),
        "sep" => Some(9), "oct" => Some(10), "nov" => Some(11), "dec" => Some(12),
        _ => None,
    }
}

fn parse_date_token(token: &str) -> Option<(i32, u32, u32)> {
    let s = token.trim().trim_end_matches('.').trim();
    let re_iso = Regex::new(r"^(?P<y>\d{4})[-/](?P<m>\d{1,2})[-/](?P<d>\d{1,2})$").ok()?;
    if let Some(c) = re_iso.captures(s) {
        let y: i32 = c.name("y")?.as_str().parse().ok()?;
        let m: u32 = c.name("m")?.as_str().parse().ok()?;
        let d: u32 = c.name("d")?.as_str().parse().ok()?;
        return Some((y, m, d));
    }
    let re_mdy = Regex::new(r"(?i)^(?P<mon>[A-Za-z]+)\.?\s+(?P<d>\d{1,2}),?\s+(?P<y>\d{4})$").ok()?;
    if let Some(c) = re_mdy.captures(s) {
        let y: i32 = c.name("y")?.as_str().parse().ok()?;
        let m: u32 = month_from_name(c.name("mon")?.as_str())?;
        let d: u32 = c.name("d")?.as_str().parse().ok()?;
        return Some((y, m, d));
    }
    let re_dmy = Regex::new(r"(?i)^(?P<d>\d{1,2})\s+(?P<mon>[A-Za-z]+)\.?\s+(?P<y>\d{4})$").ok()?;
    if let Some(c) = re_dmy.captures(s) {
        let y: i32 = c.name("y")?.as_str().parse().ok()?;
        let m: u32 = month_from_name(c.name("mon")?.as_str())?;
        let d: u32 = c.name("d")?.as_str().parse().ok()?;
        return Some((y, m, d));
    }
    None
}

pub fn fix_special_markup(content: &str) -> String {
    let mut out = Regex::new(r"!\[\\(_\d)\]\(.+?\)").unwrap().replace_all(content, "$1").to_string();
    out = Regex::new(r"!\[\]\(data:image/svg\+xml;.+").unwrap().replace_all(&out, "").to_string();
    out = Regex::new(r"\[\]\(https://medium\.com/m/signin.+").unwrap().replace_all(&out, "").to_string();
    out = Regex::new(r".+resize:fill.+").unwrap().replace_all(&out, "").to_string();
    let re_get = Regex::new(r"(?si)##\s*Get\s+.*?stories.*?Remember\s+me\s+for\s+faster\s+sign\s+in").unwrap();
    out = re_get.replace_all(&out, "").to_string();
    let re_source = Regex::new(r"(?si)\n+.*?source=post_page---(?:author|read_next)_recirc[\s\S]*$").unwrap();
    out = re_source.replace(&out, "\n").to_string();
    out
}

/// Regex for stripping trailing date prefix (YYYY-MM-DD_ or Y-M-D_).
pub fn strip_date_prefix(file_name: &str) -> String {
    let mut name = file_name.to_string();
    let re = Regex::new(r"^\d{1,4}-\d\d-\d\d_(.*)$").unwrap();
    loop {
        if let Some(caps) = re.captures(&name) {
            name = caps.get(1).unwrap().as_str().to_string();
        } else {
            return name;
        }
    }
}

pub fn normalize_title(title: &str) -> String {
    let re = Regex::new(r"[^a-z0-9 ]+").unwrap();
    re.replace_all(&title.to_lowercase(), "").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_fix_special_markup() {
        let s = "V![\\_4](https://s0.wp.com/latex.php?latex=_4&bg=ffffff&fg=333333&s=0&c=20201002)";
        assert_eq!(fix_special_markup(s), "V_4");
    }
    #[test]
    fn test_extract_date() {
        assert_eq!(extract_date_with_regex("Posted on May 24, 2026 here"), Some((2026,5,24)));
        assert_eq!(extract_date_with_regex("2026-05-24"), Some((2026,5,24)));
    }
    #[test]
    fn test_parse_date_flexible() {
        assert_eq!(
            parse_date_flexible("2023-03-05T15:29:11.601Z"),
            NaiveDate::from_ymd_opt(2023, 3, 5)
        );
        assert_eq!(
            parse_date_flexible("Mon, 01 Jan 2024 10:00:00 +0000"),
            NaiveDate::from_ymd_opt(2024, 1, 1)
        );
    }
    #[test]
    fn test_strip_date_prefix() {
        assert_eq!(strip_date_prefix("2024-01-02_foo.md"), "foo.md");
        assert_eq!(strip_date_prefix("1-01-01_foo.md"), "foo.md");
    }
}
