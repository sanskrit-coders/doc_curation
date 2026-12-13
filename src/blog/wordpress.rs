//! Pure helpers ported from `doc_curation.blog.wordpress`.

use regex::Regex;

pub fn month_str_from_url(url: &str) -> Option<String> {
    let re = Regex::new(r".+/(2\d\d\d/\d\d)/").ok()?;
    let caps = re.captures(url)?;
    Some(caps.get(1)?.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_month_str_from_url() {
        assert_eq!(month_str_from_url("https://example.com/2021/12/").as_deref(), Some("2021/12"));
        assert_eq!(month_str_from_url("https://example.com/nope/"), None);
    }
}
