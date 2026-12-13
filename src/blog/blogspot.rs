//! Pure helpers ported from `doc_curation.blog.blogspot`.

use regex::Regex;

pub static POST_URL_PATTERN: &str = r".*/\d{4}/\d{2}/[^/]+\.html";
pub const FEED_PAGE_SIZE: usize = 500;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FeedPost {
    pub url: String,
    pub title: Option<String>,
    /// ISO-ish date string as found (pubDate raw) - Python parses with dateutil; shell can parse.
    pub pub_date_raw: Option<String>,
}

/// Parse a Blogspot RSS/Atom-like feed XML string and return post entries.
/// Keeps parsing pure; HTTP fetching stays in Python.
pub fn parse_feed_posts(xml: &str) -> Result<(Vec<FeedPost>, Option<usize>), String> {
    // Minimal XML extraction without adding an XML crate dependency.
    // We look for <channel>...</channel>, <totalResults>...</totalResults>, and <item> blocks.
    let mut posts: Vec<FeedPost> = Vec::new();
    let total_re = Regex::new(r"(?s)<(?:[A-Za-z0-9_\-]+:)?totalResults[^>]*>([^<]+)<").map_err(|e| e.to_string())?;
    let total_results = total_re.captures(xml)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().trim().parse::<usize>().ok());

    let item_re = Regex::new(r"(?s)<item\b[^>]*>(.*?)</item>").map_err(|e| e.to_string())?;
    let link_re = Regex::new(r"(?s)<link[^>]*>([^<]*)</link>|<link[^>]*/>").map_err(|e| e.to_string())?;
    let title_re = Regex::new(r"(?s)<title[^>]*>(.*?)</title>").map_err(|e| e.to_string())?;
    let pub_re = Regex::new(r"(?s)<pubDate[^>]*>(.*?)</pubDate>").map_err(|e| e.to_string())?;
    let post_url_re = Regex::new(POST_URL_PATTERN).map_err(|e| e.to_string())?;

    for caps in item_re.captures_iter(xml) {
        let item = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let link = link_re.captures(item)
            .and_then(|c| c.get(1))
            .map(|m| decode_xml_entities(m.as_str().trim()))
            .unwrap_or_default();
        if link.is_empty() { continue; }
        if !post_url_re.is_match(&link) { continue; }
        let title = title_re.captures(item)
            .and_then(|c| c.get(1))
            .map(|m| decode_xml_entities(m.as_str().trim()))
            .filter(|s| !s.is_empty());
        let pub_date_raw = pub_re.captures(item)
            .and_then(|c| c.get(1))
            .map(|m| decode_xml_entities(m.as_str().trim()))
            .filter(|s| !s.is_empty());
        posts.push(FeedPost { url: link, title, pub_date_raw });
    }
    Ok((posts, total_results))
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

/// Derive a readable title from a Blogspot post URL slug (untitled posts).
pub fn title_from_url_slug(url: &str) -> Option<String> {
    // Get path
    let path = url.split("://").nth(1).unwrap_or(url);
    let path = path.splitn(2, '/').nth(1).unwrap_or(path);
    let path = path.split('?').next().unwrap_or(path).split('#').next().unwrap_or(path);
    let slug = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    // url decode minimal: %XX and +
    let slug = percent_decode(slug);
    let slug = Regex::new(r"(?i)\.html?$").unwrap().replace(&slug, "").to_string();
    let title = Regex::new(r"[-_]+").unwrap().replace_all(&slug, " ").trim().to_string();
    if title.is_empty() { None } else { Some(title) }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i+1]), hex_val(bytes[i+2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' { out.push(b' '); i += 1; continue; }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_title_from_url_slug() {
        assert_eq!(title_from_url_slug("https://x.blogspot.com/2021/06/resume-spring-2021.html").as_deref(), Some("resume spring 2021"));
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
