//! Port of `doc_curation.blog.substack`.

use chrono::NaiveDate;
use curation_utils::file_helper::get_storage_name;
use curation_utils::scraping;
use md_curation::file::{FrontmatterType, MdFile};
use md_curation::library;
use md_curation::utils::text_utils;
use regex::Regex;
use reqwest::blocking::Client;
use scraper::Selector;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::util::{is_valid_article_date, parse_date_flexible};
use super::{get_file_path, scrape_index_from_anchors, scrape_post_markdown};

pub fn get_publication_root(url: &str) -> String {
    if let Some(idx) = url.find("://") {
        let scheme = &url[..idx];
        let rest = &url[idx + 3..];
        let netloc = rest.split('/').next().unwrap_or(rest);
        return format!("{scheme}://{netloc}");
    }
    let netloc = url.split('/').next().unwrap_or(url);
    format!("https://{netloc}")
}

pub fn get_slug_from_url(url: &str) -> Option<String> {
    let path = if let Some(idx) = url.find("://") {
        let rest = &url[idx + 3..];
        rest.splitn(2, '/').nth(1).unwrap_or("")
    } else {
        url
    };
    let path = path
        .split('?')
        .next()
        .unwrap_or(path)
        .split('#')
        .next()
        .unwrap_or(path);
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    while let Some(last) = parts.last() {
        if *last == "comments" || *last == "comment" {
            parts.pop();
        } else {
            break;
        }
    }
    parts.last().map(|s| s.to_string())
}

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

pub fn get_archive_posts(url: &str, limit: usize, max_retries: usize) -> Result<Vec<Map<String, Value>>, String> {
    let root = get_publication_root(url);
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent("Mozilla/5.0")
        .build()
        .map_err(|e| e.to_string())?;
    let mut posts = Vec::new();
    let mut seen_slugs = HashSet::new();
    let mut cursor: Option<String> = None;
    let mut empty_pages = 0usize;

    loop {
        let mut req_url = format!("{root}/api/v1/archive?sort=new&limit={limit}");
        if let Some(ref c) = cursor {
            req_url.push_str("&cursor=");
            req_url.push_str(&percent_encoding::utf8_percent_encode(c, percent_encoding::NON_ALPHANUMERIC).to_string());
        }
        let mut data: Option<Value> = None;
        for attempt in 0..max_retries {
            if let Ok(resp) = client.get(&req_url).send() {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<Value>() {
                        data = Some(v);
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_secs((2 * (attempt + 1)) as u64));
        }
        let Some(d) = data else {
            return Err(format!("Could not fetch archive API for {root} (cursor={cursor:?})"));
        };
        let page_posts = d
            .get("posts")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        for p in &page_posts {
            if let Some(obj) = p.as_object() {
                if let Some(slug) = obj.get("slug").and_then(|v| v.as_str()) {
                    if seen_slugs.insert(slug.to_string()) {
                        posts.push(obj.clone());
                    }
                }
            }
        }
        let next_cursor = d
            .get("nextCursor")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        if page_posts.is_empty() && next_cursor.is_some() {
            empty_pages += 1;
            if empty_pages >= max_retries {
                break;
            }
            std::thread::sleep(Duration::from_secs((2 * empty_pages) as u64));
            continue;
        }
        empty_pages = 0;
        if next_cursor.is_none() || next_cursor == cursor {
            break;
        }
        cursor = next_cursor;
    }
    Ok(posts)
}

pub fn get_posts_by_slug(url: &str) -> Result<HashMap<String, Map<String, Value>>, String> {
    let mut map = HashMap::new();
    for post in get_archive_posts(url, 25, 6)? {
        if let Some(slug) = post.get("slug").and_then(|v| v.as_str()) {
            map.insert(slug.to_string(), post);
        }
    }
    Ok(map)
}

pub fn get_post_dates(url: &str) -> Result<HashMap<String, NaiveDate>, String> {
    let mut dates = HashMap::new();
    for (slug, post) in get_posts_by_slug(url)? {
        if let Some(pd) = post.get("post_date").and_then(|v| v.as_str()) {
            if let Some(d) = parse_date_flexible(pd) {
                dates.insert(slug, d);
            }
        }
    }
    Ok(dates)
}

fn similarity_ratio(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.is_empty() && bc.is_empty() {
        return 1.0;
    }
    if ac.is_empty() || bc.is_empty() {
        return 0.0;
    }
    // Simple LCS length for difflib-like ratio
    let m = ac.len();
    let n = bc.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in 0..m {
        for j in 0..n {
            dp[i + 1][j + 1] = if ac[i] == bc[j] {
                dp[i][j] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    2.0 * (dp[m][n] as f64) / ((m + n) as f64)
}

pub fn resolve_slug(
    slug: Option<&str>,
    posts: &HashMap<String, Map<String, Value>>,
    title: Option<&str>,
) -> Option<String> {
    let s = slug?;
    if posts.contains_key(s) {
        return Some(s.to_string());
    }
    let prefix_matches: Vec<&String> = posts
        .keys()
        .filter(|cand| cand.starts_with(s) || s.starts_with(cand.as_str()))
        .collect();
    if prefix_matches.len() == 1 {
        return Some(prefix_matches[0].clone());
    }
    if let Some(t) = title {
        let norm_t = normalize_title(t);
        let mut by_title: HashMap<String, Vec<String>> = HashMap::new();
        for (cslug, post) in posts {
            let ct = post.get("title").and_then(|v| v.as_str()).unwrap_or("");
            by_title
                .entry(normalize_title(ct))
                .or_default()
                .push(cslug.clone());
        }
        let mut scored: Vec<(f64, &String)> = by_title
            .keys()
            .map(|k| (similarity_ratio(&norm_t, k), k))
            .filter(|(r, _)| *r >= 0.85)
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((_, best_k)) = scored.first() {
            if let Some(slugs) = by_title.get(*best_k) {
                if slugs.len() == 1
                    && (scored.len() == 1 || scored[1].1 != *best_k)
                {
                    return Some(slugs[0].clone());
                }
            }
        }
    }
    None
}

pub fn fix_archive(
    urls: &[String],
    dir_path: &Path,
    dry_run: bool,
    quarantine_dir: Option<&Path>,
) -> Result<BTreeMap<String, usize>, String> {
    let mut posts: HashMap<String, Map<String, Value>> = HashMap::new();
    for u in urls {
        let pub_posts = get_posts_by_slug(u)?;
        if pub_posts.is_empty() {
            return Err(format!("No posts found via archive API for {u}"));
        }
        posts.extend(pub_posts);
    }

    let mut stats: BTreeMap<String, usize> = ["ok", "moved", "duplicates", "unmatched", "undated", "conflicts"]
        .into_iter()
        .map(|k| (k.to_string(), 0))
        .collect();
    if !dir_path.is_dir() {
        return Ok(stats);
    }

    let md_files = library::get_md_files_from_path(&dir_path.to_string_lossy(), "**/*.md", None)
        .map_err(|e| e.to_string())?;
    let date_prefix_re = Regex::new(r"^\d{4}-\d\d-\d\d_").unwrap();
    let ymd_re = Regex::new(r"^\d{4}-\d\d-\d\d").unwrap();

    type Entry = (PathBuf, Map<String, Value>);
    let mut files_by_key: BTreeMap<(Option<String>, Option<String>, Option<String>), Vec<Entry>> = BTreeMap::new();
    let mut basename_slugs: HashMap<String, HashSet<Option<String>>> = HashMap::new();

    for mut mf in md_files {
        let (meta, _) = mf.read().map_err(|e| e.to_string())?;
        let upstream = meta.get("upstream_url").and_then(|v| v.as_str());
        let slug = upstream.and_then(get_slug_from_url);
        let title = meta
            .get("full_title")
            .or_else(|| meta.get("title"))
            .and_then(|v| v.as_str());
        let resolved = resolve_slug(slug.as_deref(), &posts, title);
        let key = if let Some(ref rs) = resolved {
            (Some(rs.clone()), None, None)
        } else {
            (None, slug.clone(), title.map(normalize_title))
        };
        let fp = PathBuf::from(&mf.file_path);
        files_by_key.entry(key).or_default().push((fp.clone(), meta));
        let base = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let stripped = date_prefix_re.replace(base, "").into_owned();
        basename_slugs
            .entry(stripped)
            .or_default()
            .insert(resolved.or(slug));
    }

    let generic_basenames: HashSet<String> = basename_slugs
        .into_iter()
        .filter(|(_, s)| s.len() > 1)
        .map(|(b, _)| b)
        .collect();

    for ((resolved_opt, _, _), mut entries) in files_by_key {
        let mut post_date = resolved_opt
            .as_ref()
            .and_then(|rs| posts.get(rs))
            .and_then(|p| p.get("post_date"))
            .and_then(|v| v.as_str())
            .and_then(parse_date_flexible);
        let api_date_bogus = post_date.map(|d| !is_valid_article_date(d)).unwrap_or(false);
        if api_date_bogus {
            post_date = None;
        }
        let date_str = post_date.map(|d| d.format("%Y-%m-%d").to_string());

        entries.sort_by(|a, b| {
            let sz_a = fs::metadata(&a.0).map(|m| m.len()).unwrap_or(0);
            let sz_b = fs::metadata(&b.0).map(|m| m.len()).unwrap_or(0);
            let ok_a = date_str
                .as_deref()
                .map(|ds| a.1.get("date").and_then(|v| v.as_str()) == Some(ds))
                .unwrap_or(false);
            let ok_b = date_str
                .as_deref()
                .map(|ds| b.1.get("date").and_then(|v| v.as_str()) == Some(ds))
                .unwrap_or(false);
            (sz_b, ok_b).cmp(&(sz_a, ok_a))
        });

        let (keeper_path, keeper_meta) = entries[0].clone();
        if post_date.is_none() {
            *stats.get_mut("unmatched").unwrap() += 1;
        }

        for (dup_path, _) in entries.iter().skip(1) {
            *stats.get_mut("duplicates").unwrap() += 1;
            if dry_run {
                continue;
            }
            if let Some(qdir) = quarantine_dir {
                let rel = dup_path.strip_prefix(dir_path).unwrap_or(dup_path.as_path());
                let base_dir = dir_path.file_name().unwrap_or_default();
                let dest = qdir.join(base_dir).join(rel);
                if let Some(p) = dest.parent() {
                    let _ = fs::create_dir_all(p);
                }
                let _ = fs::rename(dup_path, dest);
            } else {
                let _ = fs::remove_file(dup_path);
            }
        }

        if post_date.is_none() {
            let meta_date = keeper_meta.get("date").and_then(|v| v.as_str());
            let meta_date_obj = meta_date
                .filter(|s| ymd_re.is_match(s))
                .and_then(parse_date_flexible);
            let already_undated = keeper_path.parent() == Some(dir_path.join("undated").as_path());
            if !already_undated
                && (api_date_bogus
                    || meta_date_obj.map(|d| !is_valid_article_date(d)).unwrap_or(true))
            {
                let base = keeper_path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                let undated_path = dir_path.join("undated").join(strip_date_prefix(base));
                *stats.get_mut("undated").unwrap() += 1;
                if !dry_run {
                    if let Some(p) = undated_path.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    fs::rename(&keeper_path, &undated_path).map_err(|e| e.to_string())?;
                    let mut mf = MdFile::new(undated_path.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
                    let (mut m, c) = mf.read().map_err(|e| e.to_string())?;
                    m.remove("date");
                    let _ = mf.dump_to_file(&m, &c, false, true);
                }
            }
            continue;
        }

        let ds = date_str.unwrap();
        let mut file_name = keeper_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let mut target_path = get_file_path(post_date, dir_path, &strip_date_prefix(&file_name));

        if generic_basenames.contains(&strip_date_prefix(&file_name)) {
            if let Some(ref rs) = resolved_opt {
                if let Some(api_title) = posts.get(rs).and_then(|p| p.get("title")).and_then(|v| v.as_str()) {
                    let st = get_storage_name(api_title, None, Some(50), "auto", false)
                        .unwrap_or_else(|_| api_title.to_string());
                    let api_fn = format!("{st}.md");
                    let api_tp = get_file_path(post_date, dir_path, &strip_date_prefix(&api_fn));
                    if api_tp != target_path {
                        file_name = api_fn;
                        target_path = api_tp;
                        if !dry_run {
                            let mut mf = MdFile::new(keeper_path.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
                            let short_t = text_utils::title_from_text(api_title, 5, None, true, None, None)
                                .ok()
                                .flatten()
                                .unwrap_or_else(|| api_title.to_string());
                            let full_t = text_utils::title_from_text(api_title, 50, Some(200), true, None, None)
                                .ok()
                                .flatten()
                                .unwrap_or_else(|| api_title.to_string());
                            let _ = mf.set_frontmatter_field_value(
                                "title",
                                &Value::String(short_t),
                                true,
                                false,
                            );
                            let _ = mf.set_frontmatter_field_value(
                                "full_title",
                                &Value::String(full_t),
                                true,
                                false,
                            );
                        }
                    }
                }
            }
        }
        let _ = file_name;

        if target_path == keeper_path
            && keeper_meta.get("date").and_then(|v| v.as_str()) == Some(ds.as_str())
        {
            *stats.get_mut("ok").unwrap() += 1;
            continue;
        }
        if !dry_run && target_path.exists() && target_path != keeper_path {
            *stats.get_mut("conflicts").unwrap() += 1;
            continue;
        }
        *stats.get_mut("moved").unwrap() += 1;
        if !dry_run {
            if let Some(p) = target_path.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::rename(&keeper_path, &target_path).map_err(|e| e.to_string())?;
            let mut mf = MdFile::new(target_path.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
            let _ = mf.set_frontmatter_field_value("date", &Value::String(ds), true, false);
        }
    }
    Ok(stats)
}

pub fn scrape_free_articles_from_index_anchors(
    urls: &[String],
    dir_path: &Path,
    dry_run: bool,
) -> Result<(), String> {
    let browser = scraping::BrowserSession::new_chrome(true).map_err(|e| e.to_string())?;
    let mut posts: HashMap<String, Map<String, Value>> = HashMap::new();
    for u in urls {
        posts.extend(get_posts_by_slug(u)?);
    }

    let lock_sel = Selector::parse(".audience-lock").unwrap();
    let article_scraper = |article_url: &str, dpath: &Path, dr: bool| -> bool {
        let slug = get_slug_from_url(article_url).unwrap_or_default();
        let post = posts.get(&slug);
        let mut pd = post
            .and_then(|p| p.get("post_date"))
            .and_then(|v| v.as_str())
            .and_then(parse_date_flexible);
        let mut undated = false;
        if let Some(d) = pd {
            if !is_valid_article_date(d) {
                pd = None;
                undated = true;
            }
        }
        let title_ov = post.and_then(|p| p.get("title")).and_then(|v| v.as_str());
        scrape_post_markdown(
            article_url,
            dpath,
            50,
            dr,
            Some(&[".single-post", "div.body.markup"]),
            Some(&browser),
            pd,
            title_ov,
            undated,
        )
    };
    let anchor_filter = |anchor: &scraper::ElementRef<'_>| -> bool {
        if let Some(parent) = anchor.parent().and_then(scraper::ElementRef::wrap) {
            return parent.select(&lock_sel).next().is_none();
        }
        true
    };

    for pub_url in urls {
        scrape_index_from_anchors(
            pub_url,
            dir_path,
            &article_scraper,
            Some(&browser),
            Some(&[]),
            Some(&[r#"a[data-testid="post-preview-title"]"#, ".portable-archive-list a"]),
            &anchor_filter,
            Some(r".*/p/[^/]+/?$"),
            None,
            dry_run,
        );
    }
    Ok(())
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
