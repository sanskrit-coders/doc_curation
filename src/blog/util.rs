//! Pure helpers ported from `doc_curation.blog.__init__`.

use regex::Regex;

pub fn is_valid_article_date_year(year: i32, current_year: i32) -> bool {
    year >= 1995 && year <= current_year + 1
}

/// Extract a plausible article date string from text, returning (year, month, day) if found.
/// Mirrors Python `extract_date_with_regex` + parser.parse(fuzzy=False) for the matched token.
pub fn extract_date_with_regex(text: &str) -> Option<(i32, u32, u32)> {
    // Pattern 1: Month Day, Year
    let p1 = r"\b(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-zA-Z]*\.?\s+\d{1,2},?\s+\d{4}\b";
    // Pattern 2: Day Month Year
    let p2 = r"\b\d{1,2}\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-zA-Z]*\.?\s+\d{4}\b";
    // Pattern 3: ISO/YMD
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
    // ISO
    let re_iso = Regex::new(r"^(?P<y>\d{4})[-/](?P<m>\d{1,2})[-/](?P<d>\d{1,2})$").ok()?;
    if let Some(c) = re_iso.captures(s) {
        let y: i32 = c.name("y")?.as_str().parse().ok()?;
        let m: u32 = c.name("m")?.as_str().parse().ok()?;
        let d: u32 = c.name("d")?.as_str().parse().ok()?;
        return Some((y, m, d));
    }
    // Month Day, Year
    let re_mdy = Regex::new(r"(?i)^(?P<mon>[A-Za-z]+)\.?\s+(?P<d>\d{1,2}),?\s+(?P<y>\d{4})$").ok()?;
    if let Some(c) = re_mdy.captures(s) {
        let y: i32 = c.name("y")?.as_str().parse().ok()?;
        let m: u32 = month_from_name(c.name("mon")?.as_str())?;
        let d: u32 = c.name("d")?.as_str().parse().ok()?;
        return Some((y, m, d));
    }
    // Day Month Year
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
    // V![\_4](https://s0.wp.com/latex.php?latex=_4&bg=ffffff&fg=333333&s=0&c=20201002)
    let mut out = Regex::new(r"!\[\\(_\d)\]\(.+?\)").unwrap().replace_all(content, "$1").to_string();
    // Medium.com stuff
    out = Regex::new(r"!\[\]\(data:image/svg\+xml;.+").unwrap().replace_all(&out, "").to_string();
    out = Regex::new(r"\[\]\(https://medium\.com/m/signin.+").unwrap().replace_all(&out, "").to_string();
    out = Regex::new(r".+resize:fill.+").unwrap().replace_all(&out, "").to_string();
    // re.DOTALL | re.IGNORECASE
    let re_get = Regex::new(r"(?si)##\s*Get\s+.*?stories.*?Remember\s+me\s+for\s+faster\s+sign\s+in").unwrap();
    out = re_get.replace_all(&out, "").to_string();
    let re_source = Regex::new(r"(?si)\n+.*?source=post_page---(?:author|read_next)_recirc[\s\S]*$").unwrap();
    out = re_source.replace(&out, "\n").to_string();
    out
}

/// Regex for stripping trailing date prefix (YYYY-MM-DD_ or Y-M-D_).
pub fn strip_date_prefix(file_name: &str) -> String {
    let mut name = file_name.to_string();
    loop {
        let re = Regex::new(r"^\d{1,4}-\d\d-\d\d_(.*)$").unwrap();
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
    fn test_strip_date_prefix() {
        assert_eq!(strip_date_prefix("2024-01-02_foo.md"), "foo.md");
        assert_eq!(strip_date_prefix("1-01-01_foo.md"), "foo.md");
    }
}
