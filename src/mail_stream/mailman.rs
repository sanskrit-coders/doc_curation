//! Pure helpers ported from `doc_curation.mail_stream.mailman`.
//! Network fetching/parsing stays in Python shell.

use regex::Regex;

pub static MONTHS: &[&str] = &[
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];

fn month_url_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"/?(\d{4})-([a-zA-Z]+)/").unwrap())
}

/// Extract `YYYY/MM` from a mailman archive URL like `.../2020-January/`.
pub fn extract_year_month_numeric(url: &str) -> Option<String> {
    let caps = month_url_re().captures(url)?;
    let year = caps.get(1)?.as_str();
    let month_name = caps.get(2)?.as_str();
    // Try full month name then abbreviated
    let month_num = month_name_to_num(month_name)?;
    Some(format!("{}/{:02}", year, month_num))
}

fn month_name_to_num(name: &str) -> Option<u32> {
    let lower = name.to_lowercase();
    let full = ["january","february","march","april","may","june","july","august","september","october","november","december"];
    if let Some(i) = full.iter().position(|m| *m == lower) { return Some((i + 1) as u32); }
    let abbr = ["jan","feb","mar","apr","may","jun","jul","aug","sep","oct","nov","dec"];
    if let Some(i) = abbr.iter().position(|m| *m == lower) { return Some((i + 1) as u32); }
    // Also try %B/%b style: case-insensitive prefix match for 3+ chars
    if lower.len() >= 3 {
        for (i, m) in full.iter().enumerate() {
            if m.starts_with(&lower) || lower.starts_with(&m[..3]) { return Some((i + 1) as u32); }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_extract_year_month_numeric() {
        assert_eq!(extract_year_month_numeric("https://list.org/pipermail/list/2020-January/").as_deref(), Some("2020/01"));
        assert_eq!(extract_year_month_numeric("/2019-Sep/thread.html").as_deref(), Some("2019/09"));
        assert_eq!(extract_year_month_numeric("nope"), None);
    }
}
