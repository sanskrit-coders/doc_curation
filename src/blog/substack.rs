//! Pure helpers ported from `doc_curation.blog.substack`.

use regex::Regex;

pub fn get_publication_root(url: &str) -> String {
    // urlsplit
    if let Some(idx) = url.find("://") {
        let scheme = &url[..idx];
        let rest = &url[idx+3..];
        let netloc = rest.split('/').next().unwrap_or(rest);
        return format!("{}://{}", scheme, netloc);
    }
    // fallback
    let netloc = url.split('/').next().unwrap_or(url);
    format!("https://{}", netloc)
}

pub fn get_slug_from_url(url: &str) -> Option<String> {
    let path = if let Some(idx) = url.find("://") {
        let rest = &url[idx+3..];
        rest.splitn(2, '/').nth(1).unwrap_or("")
    } else {
        url
    };
    let path = path.split('?').next().unwrap_or(path).split('#').next().unwrap_or(path);
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    while let Some(last) = parts.last() {
        if *last == "comments" || *last == "comment" { parts.pop(); } else { break; }
    }
    parts.last().map(|s| s.to_string())
}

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
    fn test_get_publication_root() {
        assert_eq!(get_publication_root("https://foo.substack.com/p/bar"), "https://foo.substack.com");
    }
    #[test]
    fn test_get_slug_from_url() {
        assert_eq!(get_slug_from_url("https://foo.substack.com/p/my-post").as_deref(), Some("my-post"));
        assert_eq!(get_slug_from_url("https://foo.substack.com/p/my-post/comments").as_deref(), Some("my-post"));
    }
}
