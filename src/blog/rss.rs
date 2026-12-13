//! Pure helpers ported from `doc_curation.blog.rss`.

/// Derive the RSS feed URL from a Medium profile or publication URL.
pub fn get_rss_url(profile_url: &str) -> String {
    let base_url = profile_url.trim_end_matches('/');
    if base_url.contains("medium.com/@") {
        let parts: Vec<&str> = base_url.split('/').collect();
        if let Some(username) = parts.iter().find(|p| p.starts_with('@')) {
            return format!("https://medium.com/feed/{}", username);
        }
    } else if base_url.contains(".medium.com") {
        return format!("{}/feed", base_url);
    }
    format!("{}/feed", base_url)
}

/// Strip query/fragment and trailing slash so feed links match archived upstream_urls.
pub fn normalize_url(url: &str) -> String {
    let no_frag = url.split('#').next().unwrap_or(url);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    no_query.trim_end_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_normalize_url() {
        assert_eq!(normalize_url("https://a.medium.com/slug-hash?source=rss-1"), "https://a.medium.com/slug-hash");
        assert_eq!(normalize_url("https://a.medium.com/slug-hash?source=user_profile#frag"), "https://a.medium.com/slug-hash");
        assert_eq!(normalize_url("https://a.medium.com/slug-hash/"), "https://a.medium.com/slug-hash");
    }
    #[test]
    fn test_get_rss_url() {
        assert_eq!(get_rss_url("https://medium.com/@user/"), "https://medium.com/feed/@user");
        assert_eq!(get_rss_url("https://blog.medium.com"), "https://blog.medium.com/feed");
        assert_eq!(get_rss_url("https://example.com/blog"), "https://example.com/blog/feed");
    }
}
