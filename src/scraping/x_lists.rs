//! Pure-Rust X (`x.com`) curated list scraper and Hugo report generator.
//!
//! Uses `colab_cdp` (`chrome-agent` over CDP WebSocket at `http://127.0.0.1:9222`)
//! to read curated lists from X accounts (`dyugangaa`, `agnimaan`, `vahnimaan`),
//! gathers posts within a configurable lookback period (default `7d`, weekly
//! cadence anchored to Monday `YYYY-MM-DD.md`), merges updates into existing
//! per-list files by `status_id`, and writes/updates prefilled
//! `overall/YYYY-MM-DD.md` digests via `md_curation`.

use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use crate::colab_cdp::{
    close_target, ensure_chrome_agent, open_target, CdpSession, DEFAULT_CDP_URL,
};
use crate::hugo_site::audit::audit_markdown_tree;
use crate::hugo_site::expanduser;

const TWITTER_EPOCH_MS: i64 = 1_288_834_974_657;

pub const DEFAULT_ACCOUNTS: &[&str] = &["dyugangaa", "agnimaan", "vahnimaan"];
pub const DEFAULT_OUT_CONTENT_DIR: &str = "~/gitland/hindutva/xnews/content";
pub const DEFAULT_PERIOD: &str = "7d";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Cadence {
    Weekly,
    Daily,
}

impl Cadence {
    pub fn as_str(&self) -> &'static str {
        match self {
            Cadence::Weekly => "weekly",
            Cadence::Daily => "daily",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_lowercase().as_str() {
            "weekly" | "week" | "w" => Ok(Cadence::Weekly),
            "daily" | "day" | "d" => Ok(Cadence::Daily),
            other => Err(format!(
                "Invalid cadence '{other}' (expected 'weekly' or 'daily')"
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct XListMeta {
    pub account: String,
    pub list_id: String,
    pub title: String,
    pub slug: String,
    pub url: String,
    pub owner_handle: String,
    pub member_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct XQuotedPost {
    pub author_name: String,
    pub author_handle: String,
    pub permalink: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct XExternalLink {
    pub href: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct XMediaImage {
    pub src: String,
    pub alt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct XPost {
    pub status_id: String,
    pub author_name: String,
    pub author_handle: String,
    pub permalink: String,
    pub time_label: String,
    pub created_utc: DateTime<Utc>,
    pub reposted_by: Option<String>,
    pub text: String,
    pub quoted: Option<XQuotedPost>,
    pub external_links: Vec<XExternalLink>,
    pub images: Vec<XMediaImage>,
    pub has_video: bool,
}

#[derive(Debug, Clone)]
pub struct XNewsOptions {
    pub accounts: Vec<String>,
    pub period: String,
    pub cadence: Cadence,
    pub date: String,
    pub out_content_dir: PathBuf,
    pub cdp_url: String,
    pub list_filters: Vec<String>,
    pub owned_only: bool,
    pub include_empty: bool,
    pub max_scrolls: usize,
    pub prefill: bool,
    pub reformat_only: bool,
    pub dry_run: bool,
}

impl Default for XNewsOptions {
    fn default() -> Self {
        Self {
            accounts: DEFAULT_ACCOUNTS.iter().map(|s| s.to_string()).collect(),
            period: DEFAULT_PERIOD.to_string(),
            cadence: Cadence::Weekly,
            date: Local::now().format("%Y-%m-%d").to_string(),
            out_content_dir: PathBuf::from(expanduser(DEFAULT_OUT_CONTENT_DIR)),
            cdp_url: DEFAULT_CDP_URL.to_string(),
            list_filters: Vec::new(),
            owned_only: false,
            include_empty: false,
            max_scrolls: 60,
            prefill: true,
            reformat_only: false,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XListRunSummary {
    pub account: String,
    pub list_id: String,
    pub title: String,
    pub slug: String,
    pub url: String,
    pub post_count: usize,
    pub pages_updated: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XNewsRunSummary {
    pub compiled_at_local: String,
    pub date: String,
    pub cadence: Cadence,
    pub period: String,
    pub window_start_utc: String,
    pub window_end_utc: String,
    pub lists_discovered: usize,
    pub lists_with_posts: usize,
    pub total_posts: usize,
    pub overall_paths: Vec<PathBuf>,
    pub lists: Vec<XListRunSummary>,
}

struct TargetGuard {
    cdp_url: String,
    ids: Vec<String>,
}

impl TargetGuard {
    fn new(cdp_url: &str) -> Self {
        Self {
            cdp_url: cdp_url.to_string(),
            ids: Vec::new(),
        }
    }
    fn track(&mut self, id: String) {
        self.ids.push(id);
    }
}

impl Drop for TargetGuard {
    fn drop(&mut self) {
        for id in self.ids.iter().rev() {
            let _ = close_target(&self.cdp_url, id);
        }
    }
}

/// Decode an X/Twitter Snowflake status ID into its UTC creation timestamp.
pub fn snowflake_to_utc(status_id: &str) -> Option<DateTime<Utc>> {
    let id_u64: u64 = status_id.trim().parse().ok()?;
    let ms = ((id_u64 >> 22) as i64) + TWITTER_EPOCH_MS;
    DateTime::<Utc>::from_timestamp_millis(ms)
}

/// Return the Monday (ISO week start) for a `NaiveDate`.
pub fn week_start_monday(d: NaiveDate) -> NaiveDate {
    let offset = d.weekday().num_days_from_monday() as i64;
    d - ChronoDuration::days(offset)
}

/// Parse a period string like `7d`, `1d`, `24h`, `30m`, `2w` into a `chrono::Duration`.
pub fn parse_period_duration(spec: &str) -> Result<ChronoDuration, String> {
    let s = spec.trim().to_lowercase();
    if s.is_empty() {
        return Err("Empty period specification".to_string());
    }
    let (num_str, unit) = s.split_at(s.len() - 1);
    let n: i64 = num_str
        .parse()
        .map_err(|_| format!("Invalid period '{spec}' (expected e.g. 7d, 1d, 24h, 30m)"))?;
    if n <= 0 {
        return Err(format!("Period '{spec}' must be positive"));
    }
    match unit {
        "d" => Ok(ChronoDuration::days(n)),
        "h" => Ok(ChronoDuration::hours(n)),
        "m" => Ok(ChronoDuration::minutes(n)),
        "w" => Ok(ChronoDuration::weeks(n)),
        _ => Err(format!(
            "Unsupported period unit '{unit}' in '{spec}' (use d, h, m, or w)"
        )),
    }
}

pub fn has_devanagari(text: &str) -> bool {
    text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
}

/// Derive a clean Hugo directory slug from an X list title.
///
/// Prefers ASCII/Optitrans tokens when present (e.g. `"vArtAH news वार्ताः"` -> `"vArtAH-news"`),
/// falling back to `curation_utils::file_helper::get_storage_name` for pure Indic titles.
pub fn list_dir_slug(title: &str) -> String {
    let mut tokens: Vec<String> = Vec::new();
    for word in title.split_whitespace() {
        let cleaned: String = word
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let cleaned = cleaned.trim_matches(|c| c == '-' || c == '_').to_string();
        if !cleaned.is_empty() {
            tokens.push(cleaned);
        }
    }
    let mut slug = if !tokens.is_empty() {
        tokens.join("-")
    } else {
        curation_utils::file_helper::get_storage_name(title, None, Some(50), "yes", true)
            .unwrap_or_else(|_| "list".to_string())
    };
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        slug = "list".to_string();
    }
    if slug.eq_ignore_ascii_case("overall") {
        slug = "overall-list".to_string();
    }
    slug
}

fn assign_unique_slugs(lists: &mut [XListMeta]) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for m in lists.iter() {
        *counts.entry(m.slug.clone()).or_insert(0) += 1;
    }
    let mut seen: HashSet<String> = HashSet::new();
    for m in lists.iter_mut() {
        if counts.get(&m.slug).copied().unwrap_or(0) > 1 {
            let candidate = format!("{}-{}", m.slug, m.account);
            if seen.insert(candidate.clone()) {
                m.slug = candidate;
            } else {
                let candidate2 = format!("{}-{}", m.slug, m.list_id);
                seen.insert(candidate2.clone());
                m.slug = candidate2;
            }
        } else {
            seen.insert(m.slug.clone());
        }
    }
}

fn sanitize_md_text(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let escaped = normalized.replace('<', "&lt;");
    let mut out_lines = Vec::new();
    for line in escaped.lines() {
        let trimmed = line.trim_start();
        if trimmed == "---" || trimmed == "+++" {
            out_lines.push(format!("\\{trimmed}"));
        } else {
            out_lines.push(line.trim_end().to_string());
        }
    }
    out_lines.join("\n").trim().to_string()
}

fn escape_toml_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn escape_html_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn wait_for_x_page(
    cdp: &mut CdpSession,
    url: &str,
    expected_substr: &str,
    ready_js: &str,
    timeout_s: u64,
) -> Result<(), String> {
    let _ = cdp.eval_js("window.__xNewsOldPage = true;", false);
    cdp.call("Page.navigate", json!({ "url": url }))?;
    let expected_json = serde_json::to_string(expected_substr).unwrap_or_else(|_| "\"\"".into());
    let poll_js = format!(
        r#"(async () => {{
            const deadline = Date.now() + {ms};
            while (Date.now() < deadline) {{
                try {{
                    if (!window.__xNewsOldPage && location.href.includes({expected_json}) && ({ready_js})) {{
                        return true;
                    }}
                }} catch (_) {{}}
                await new Promise(r => setTimeout(r, 300));
            }}
            return false;
        }})()"#,
        ms = timeout_s * 1000
    );
    let ok = cdp
        .eval_js_with_timeout(&poll_js, true, timeout_s + 5)?
        .as_bool()
        .unwrap_or(false);
    if !ok {
        eprintln!("[x-news]   warn: readiness timed out on {url}");
    }
    thread::sleep(Duration::from_millis(500));
    Ok(())
}

fn parse_member_count(lines: &[String]) -> Option<usize> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)\b(\d+)\s+members?\b").unwrap());
    for l in lines {
        if let Some(caps) = re.captures(l) {
            if let Ok(n) = caps[1].parse::<usize>() {
                return Some(n);
            }
        }
    }
    None
}

fn parse_owner_handle(lines: &[String], fallback_account: &str) -> String {
    for l in lines {
        let t = l.trim();
        if t.starts_with('@') && !t.contains(' ') {
            return t.to_string();
        }
    }
    format!("@{fallback_account}")
}

#[derive(Debug, Deserialize)]
struct RawListCard {
    href: String,
    lines: Vec<String>,
}

pub fn discover_account_lists(
    cdp: &mut CdpSession,
    account: &str,
    owned_only: bool,
) -> Result<Vec<XListMeta>, String> {
    let profile_lists_url = format!("https://x.com/{account}/lists");
    wait_for_x_page(
        cdp,
        &profile_lists_url,
        &format!("/{account}/lists"),
        r#"document.querySelectorAll('a[href^="/i/lists/"]').length > 0 || (document.body && document.body.innerText.includes('Lists'))"#,
        25,
    )?;

    let check_login = cdp.eval_js("location.href", false)?;
    let cur_url = check_login.as_str().unwrap_or("");
    if cur_url.contains("/i/flow/login") || cur_url.contains("/login") {
        return Err(format!(
            "Not logged into x.com in chrome-agent (landed on {cur_url}). Sign in via chrome-agent --headed first."
        ));
    }

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut collected: Vec<XListMeta> = Vec::new();
    let mut stagnant = 0usize;

    for _step in 0..20 {
        let raw_val = cdp.eval_js(
            r#"(() => {
                const res = [];
                const links = document.querySelectorAll('a[href^="/i/lists/"]');
                for (const a of links) {
                    const href = a.getAttribute('href') || '';
                    if (!/^\/i\/lists\/\d+$/.test(href)) continue;
                    const li = a.closest('li[data-index]');
                    const liText = li ? (li.innerText || '') : '';
                    if (liText.startsWith('Discover new Lists')) continue;
                    let card = a;
                    for (let i = 0; i < 4 && card.parentElement; i++) {
                        const txt = (card.innerText || '').trim();
                        if (txt.includes('member')) break;
                        card = card.parentElement;
                    }
                    const lines = (card.innerText || a.innerText || '')
                        .trim()
                        .split('\n')
                        .map(s => s.trim())
                        .filter(Boolean);
                    res.push({ href, lines });
                }
                const at_bottom = (window.scrollY + window.innerHeight) >= (document.documentElement.scrollHeight - 40);
                return { res, at_bottom };
            })()"#,
            false,
        )?;
        let cards: Vec<RawListCard> = serde_json::from_value(
            raw_val.get("res").cloned().unwrap_or_else(|| json!([])),
        )
        .unwrap_or_default();
        let at_bottom = raw_val
            .get("at_bottom")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let before = seen_ids.len();
        for card in cards {
            let list_id = card
                .href
                .trim_start_matches("/i/lists/")
                .trim()
                .to_string();
            if list_id.is_empty() || !seen_ids.insert(list_id.clone()) {
                continue;
            }
            let member_count = parse_member_count(&card.lines);
            if member_count == Some(0) {
                continue;
            }
            let owner_handle = parse_owner_handle(&card.lines, account);
            if owned_only && !owner_handle.eq_ignore_ascii_case(&format!("@{account}")) {
                continue;
            }
            let title = card
                .lines
                .first()
                .cloned()
                .unwrap_or_else(|| list_id.clone());
            let slug = list_dir_slug(&title);
            collected.push(XListMeta {
                account: account.to_string(),
                list_id: list_id.clone(),
                title,
                slug,
                url: format!("https://x.com/i/lists/{list_id}"),
                owner_handle,
                member_count,
            });
        }
        if seen_ids.len() == before {
            stagnant += 1;
            if (at_bottom && stagnant >= 2) || stagnant >= 4 {
                break;
            }
        } else {
            stagnant = 0;
        }
        let _ = cdp.eval_js("window.scrollBy(0, 700)", false);
        thread::sleep(Duration::from_millis(850));
    }

    Ok(collected)
}

#[derive(Debug, Deserialize)]
struct RawQuoted {
    author_name: String,
    author_handle: String,
    permalink: String,
    text: String,
}

#[derive(Debug, Deserialize)]
struct RawArticle {
    status_id: String,
    author_name: String,
    author_handle: String,
    permalink: String,
    time_label: String,
    reposted_by: Option<String>,
    text: String,
    quoted: Option<RawQuoted>,
    external_links: Vec<XExternalLink>,
    images: Vec<XMediaImage>,
    has_video: bool,
}

#[derive(Debug, Deserialize)]
struct ScrollBatch {
    articles: Vec<RawArticle>,
    at_bottom: bool,
    empty_list: bool,
}

pub fn scrape_list_posts(
    cdp: &mut CdpSession,
    list: &XListMeta,
    cutoff_utc: DateTime<Utc>,
    now_utc: DateTime<Utc>,
    max_scrolls: usize,
) -> Result<Vec<XPost>, String> {
    wait_for_x_page(
        cdp,
        &list.url,
        &list.list_id,
        r#"document.querySelector('article') || (document.body && (document.body.innerText.includes('Waiting for posts') || document.body.innerText.includes('Nothing to see here') || document.body.innerText.includes('Something went wrong')))"#,
        25,
    )?;

    let mut posts_by_id: HashMap<String, usize> = HashMap::new();
    let mut seen_any_ids: HashSet<String> = HashSet::new();
    let mut posts: Vec<XPost> = Vec::new();
    let mut consecutive_old_non_reposts = 0usize;
    let mut stagnant_steps = 0usize;

    for _step in 0..max_scrolls {
        let batch_val = cdp.eval_js(
            r#"(() => {
                const bodyTxt = document.body ? document.body.innerText : '';
                const empty_list = bodyTxt.includes('Waiting for posts') || bodyTxt.includes('Nothing to see here');
                const topArts = Array.from(document.querySelectorAll('article')).filter(
                    a => !a.parentElement || !a.parentElement.closest('article')
                );
                const articles = [];
                for (const art of topArts) {
                    let primary = null;
                    let primaryEl = null;
                    for (const a of art.querySelectorAll('a[href*="/status/"]')) {
                        const href = a.getAttribute('href') || '';
                        const m = href.match(/^\/([^/]+)\/status\/(\d+)$/);
                        if (m) {
                            primaryEl = a;
                            primary = {
                                handle: m[1],
                                status_id: m[2],
                                permalink: 'https://x.com' + href,
                                time_label: (a.innerText || '').trim(),
                            };
                            break;
                        }
                    }
                    if (!primary || !primaryEl) continue;

                    // On reposts in late-2026 X DOM, art wraps an inner <article> containing the reposted post
                    const mainArt = primaryEl.closest('article') || art;

                    let reposted_by = null;
                    for (const a of art.querySelectorAll('a[href]')) {
                        if (a.closest('article') !== art && mainArt !== art) continue;
                        const t = (a.innerText || '').trim();
                        if (t.endsWith(' reposted')) {
                            reposted_by = t.slice(0, -' reposted'.length).trim();
                            break;
                        }
                    }

                    let author_name = primary.handle;
                    for (const a of mainArt.querySelectorAll('a[href]')) {
                        if (a.closest('article') !== mainArt) continue;
                        const href = a.getAttribute('href') || '';
                        if (href.toLowerCase() === '/' + primary.handle.toLowerCase()) {
                            const t = (a.innerText || '').trim();
                            if (t && !t.startsWith('@') && !t.endsWith(' reposted')) {
                                author_name = t.split('\n')[0].trim();
                                break;
                            }
                        }
                    }

                    const langTexts = [];
                    for (const el of mainArt.querySelectorAll('[lang]')) {
                        if (el.closest('article') !== mainArt) continue;
                        const t = (el.innerText || '').trim();
                        if (t) langTexts.push(t);
                    }
                    const text = langTexts.join('\n\n');

                    let quoted = null;
                    const qArt = mainArt.querySelector('article');
                    if (qArt) {
                        let qPrimary = null;
                        for (const a of qArt.querySelectorAll('a[href*="/status/"]')) {
                            const href = a.getAttribute('href') || '';
                            const m = href.match(/^\/([^/]+)\/status\/(\d+)$/);
                            if (m) {
                                qPrimary = { handle: m[1], permalink: 'https://x.com' + href };
                                break;
                            }
                        }
                        let qName = qPrimary ? qPrimary.handle : '';
                        if (qPrimary) {
                            for (const a of qArt.querySelectorAll('a[href]')) {
                                const href = a.getAttribute('href') || '';
                                if (href.toLowerCase() === '/' + qPrimary.handle.toLowerCase()) {
                                    const t = (a.innerText || '').trim();
                                    if (t && !t.startsWith('@')) {
                                        qName = t.split('\n')[0].trim();
                                        break;
                                    }
                                }
                            }
                        }
                        const qLangs = Array.from(qArt.querySelectorAll('[lang]'))
                            .map(el => (el.innerText || '').trim())
                            .filter(Boolean);
                        if (qPrimary || qLangs.length > 0) {
                            quoted = {
                                author_name: qName,
                                author_handle: qPrimary ? qPrimary.handle : '',
                                permalink: qPrimary ? qPrimary.permalink : '',
                                text: qLangs.join('\n\n'),
                            };
                        }
                    }

                    const external_links = [];
                    const seenHref = new Set();
                    for (const a of mainArt.querySelectorAll('a[href^="https://t.co/"]')) {
                        if (a.closest('article') !== mainArt) continue;
                        const href = a.getAttribute('href') || '';
                        const label = (a.innerText || '').trim();
                        if (href && !seenHref.has(href)) {
                            seenHref.add(href);
                            external_links.push({ href, label });
                        }
                    }

                    const images = [];
                    const seenSrc = new Set();
                    for (const img of mainArt.querySelectorAll('img[src]')) {
                        const src = img.getAttribute('src') || '';
                        if (!src || src.includes('profile_images') || src.includes('/emoji/')) continue;
                        if (seenSrc.has(src)) continue;
                        seenSrc.add(src);
                        images.push({ src, alt: (img.getAttribute('alt') || '').trim() });
                    }
                    const has_video = !!mainArt.querySelector('video');

                    articles.push({
                        status_id: primary.status_id,
                        author_name,
                        author_handle: primary.handle,
                        permalink: primary.permalink,
                        time_label: primary.time_label,
                        reposted_by,
                        text,
                        quoted,
                        external_links,
                        images,
                        has_video,
                    });
                }
                const at_bottom = (window.scrollY + window.innerHeight) >= (document.documentElement.scrollHeight - 40);
                return { articles, at_bottom, empty_list };
            })()"#,
            false,
        )?;
        let batch: ScrollBatch = serde_json::from_value(batch_val)
            .map_err(|e| format!("Failed parsing X article DOM batch: {e}"))?;

        if batch.empty_list && batch.articles.is_empty() {
            break;
        }

        let prev_seen_any = seen_any_ids.len();
        for art in batch.articles {
            let Some(created_utc) = snowflake_to_utc(&art.status_id) else {
                continue;
            };
            let is_new_overall = seen_any_ids.insert(art.status_id.clone());
            if let Some(&idx) = posts_by_id.get(&art.status_id) {
                if posts[idx].reposted_by.is_some() && art.reposted_by.is_none() {
                    posts[idx].reposted_by = None;
                }
                continue;
            }
            if !is_new_overall {
                continue;
            }
            if art.reposted_by.is_none() {
                if created_utc < cutoff_utc {
                    consecutive_old_non_reposts += 1;
                } else {
                    consecutive_old_non_reposts = 0;
                }
            }

            let keep = (created_utc >= cutoff_utc && created_utc <= now_utc)
                || (art.reposted_by.is_some() && consecutive_old_non_reposts < 3);
            if keep {
                let post = XPost {
                    status_id: art.status_id.clone(),
                    author_name: art.author_name,
                    author_handle: art.author_handle,
                    permalink: art.permalink,
                    time_label: art.time_label,
                    created_utc,
                    reposted_by: art.reposted_by,
                    text: art.text,
                    quoted: art.quoted.map(|q| XQuotedPost {
                        author_name: q.author_name,
                        author_handle: q.author_handle,
                        permalink: q.permalink,
                        text: q.text,
                    }),
                    external_links: art.external_links,
                    images: art.images,
                    has_video: art.has_video,
                };
                posts_by_id.insert(art.status_id, posts.len());
                posts.push(post);
            }
        }

        if consecutive_old_non_reposts >= 3 {
            break;
        }
        if seen_any_ids.len() == prev_seen_any {
            stagnant_steps += 1;
            if stagnant_steps >= 3 || (batch.at_bottom && stagnant_steps >= 2) {
                break;
            }
            thread::sleep(Duration::from_millis(1400));
        } else {
            stagnant_steps = 0;
        }

        let _ = cdp.eval_js("window.scrollBy(0, 1400)", false);
        thread::sleep(Duration::from_millis(800));
    }

    Ok(posts)
}

pub fn render_list_index(list: &XListMeta) -> String {
    let mut fm = format!("+++\ntitle = \"{}\"\n", escape_toml_str(&list.title));
    if has_devanagari(&list.title) {
        fm.push_str("unicode_script = \"devanagari\"\n");
    }
    fm.push_str("+++\n\n");
    format!(
        "{fm}Curated X list [{title}]({url}) (list ID `{id}`).\n",
        title = list.title,
        url = list.url,
        id = list.list_id
    )
}

#[derive(Debug, Clone)]
pub struct RenderedPostEntry {
    pub status_id: String,
    pub author_name: String,
    pub author_handle: String,
    pub sort_ts_ms: i64,
    pub section_md: String,
}

pub fn render_post_section(post: &XPost) -> RenderedPostEntry {
    let ts = post.created_utc.format("%Y-%m-%d %H:%M UTC").to_string();
    let author_name = sanitize_md_text(&post.author_name).replace('\n', " ");
    let mut sec = format!("###### {ts} · [post]({})\n", post.permalink);
    if let Some(reposter) = &post.reposted_by {
        let rep = sanitize_md_text(reposter).replace('\n', " ");
        sec.push_str(&format!("\n*Reposted by {rep} (original post {ts})*\n"));
    }
    let main_txt = sanitize_md_text(&post.text);
    if !main_txt.is_empty() {
        sec.push_str(&format!("\n{main_txt}\n"));
    }
    if let Some(q) = &post.quoted {
        let q_name = sanitize_md_text(&q.author_name).replace('\n', " ");
        let q_hdr = if !q.permalink.is_empty() {
            format!(
                "> **{q_name} (`@{}`)** · [quoted]({})",
                q.author_handle, q.permalink
            )
        } else {
            format!("> **{q_name}**")
        };
        sec.push_str(&format!("\n{q_hdr}\n"));
        let q_txt = sanitize_md_text(&q.text);
        if !q_txt.is_empty() {
            for line in q_txt.lines() {
                sec.push_str(&format!("> {line}\n"));
            }
        }
    }
    if !post.external_links.is_empty() {
        let links_md: Vec<String> = post
            .external_links
            .iter()
            .map(|l| {
                let lbl = if l.label.is_empty() {
                    l.href.clone()
                } else {
                    sanitize_md_text(&l.label).replace('\n', " ")
                };
                format!("[{lbl}]({})", l.href)
            })
            .collect();
        sec.push_str(&format!("\nLinks: {}\n", links_md.join(" · ")));
    }
    let mut media_notes: Vec<String> = Vec::new();
    if !post.images.is_empty() {
        let alts: Vec<String> = post
            .images
            .iter()
            .filter(|im| !im.alt.is_empty() && !im.alt.eq_ignore_ascii_case("Image"))
            .map(|im| sanitize_md_text(&im.alt).replace('\n', " "))
            .collect();
        if alts.is_empty() {
            media_notes.push(format!("{} image(s)", post.images.len()));
        } else {
            media_notes.push(format!(
                "{} image(s) (alt: {})",
                post.images.len(),
                alts.join("; ")
            ));
        }
    }
    if post.has_video {
        media_notes.push("video".to_string());
    }
    if !media_notes.is_empty() {
        sec.push_str(&format!("\n*Media: {}*\n", media_notes.join(", ")));
    }
    RenderedPostEntry {
        status_id: post.status_id.clone(),
        author_name,
        author_handle: post.author_handle.clone(),
        sort_ts_ms: post.created_utc.timestamp_millis(),
        section_md: sec.trim_end().to_string(),
    }
}

/// Extract an existing `<details...><summary>Summary...</summary>...</details>` block (if present)
/// so refreshes preserve list summaries (`Summary` or `Summary - <MODEL_NAME>`) until regenerated.
pub fn extract_summary_details_block(md_content: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?s)<details\b[^>]*>\s*<summary>\s*Summary(?:\s*-\s*[^<]+)?\s*</summary>.*?</details>").unwrap()
    });
    re.find(md_content).map(|m| m.as_str().trim().to_string())
}

/// Parse existing post sections (`###### ... [post](...)` or legacy `## ... [post](...)`) from an
/// existing list report so refreshing merges new posts and upgrades legacy formats seamlessly.
pub fn parse_existing_post_sections(md_content: &str) -> Vec<RenderedPostEntry> {
    static STATUS_RE: OnceLock<Regex> = OnceLock::new();
    static GROUP_RE: OnceLock<Regex> = OnceLock::new();
    static LEGACY_HDR_RE: OnceLock<Regex> = OnceLock::new();
    let status_re = STATUS_RE
        .get_or_init(|| Regex::new(r"https://x\.com/([^/\s)]+)/status/(\d+)").unwrap());
    let group_re =
        GROUP_RE.get_or_init(|| Regex::new(r"^######\s+(.+?)\s+\(`@([^`]+)`\)\s*$").unwrap());
    let legacy_hdr_re = LEGACY_HDR_RE.get_or_init(|| {
        Regex::new(r"^##\s+(\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}\s+UTC)\s+—\s+(.+?)\s+\(`@([^`]+)`\)\s+·\s+\[post\]\(([^)]+)\)").unwrap()
    });

    let Some(details_end) = md_content.rfind("</details>") else {
        return Vec::new();
    };
    let after_details = &md_content[details_end + "</details>".len()..];
    let normalized = after_details.replace("\r\n", "\n");

    let mut chunks: Vec<(Option<(String, String)>, String)> = Vec::new();
    let mut cur_group: Option<(String, String)> = None;
    let mut cur_chunk_group: Option<(String, String)> = None;
    let mut cur = String::new();

    for line in normalized.lines() {
        let is_post_hdr =
            line.starts_with("## ") || (line.starts_with("###### ") && status_re.is_match(line));
        if is_post_hdr {
            if !cur.trim().is_empty() {
                chunks.push((cur_chunk_group.clone(), cur.trim().to_string()));
            }
            cur_chunk_group = cur_group.clone();
            cur = format!("{line}\n");
        } else if line.starts_with("###### ") {
            if !cur.trim().is_empty() {
                chunks.push((cur_chunk_group.clone(), cur.trim().to_string()));
                cur.clear();
            }
            if let Some(gcaps) = group_re.captures(line) {
                cur_group = Some((gcaps[1].trim().to_string(), gcaps[2].trim().to_string()));
            }
        } else if !cur.is_empty() {
            cur.push_str(line);
            cur.push('\n');
        }
    }
    if !cur.trim().is_empty() {
        chunks.push((cur_chunk_group, cur.trim().to_string()));
    }

    let mut out = Vec::new();
    for (grp, sec) in chunks {
        let mut lines_it = sec.lines();
        let first_line = lines_it.next().unwrap_or("");
        let Some(caps) = status_re.captures(first_line) else {
            continue;
        };
        let url_handle = caps[1].to_string();
        let status_id = caps[2].to_string();
        let sort_ts_ms = snowflake_to_utc(&status_id)
            .map(|dt| dt.timestamp_millis())
            .unwrap_or(0);

        let (author_name, author_handle, normalized_sec) =
            if let Some(lcaps) = legacy_hdr_re.captures(first_line) {
                let ts = &lcaps[1];
                let name = lcaps[2].trim().to_string();
                let handle = lcaps[3].trim().to_string();
                let url = &lcaps[4];
                let rest: Vec<&str> = lines_it.collect();
                let mut new_sec = format!("###### {ts} · [post]({url})");
                if !rest.is_empty() {
                    new_sec.push('\n');
                    new_sec.push_str(&rest.join("\n"));
                }
                (name, handle, new_sec.trim_end().to_string())
            } else {
                let (name, handle) = grp.unwrap_or_else(|| (url_handle.clone(), url_handle.clone()));
                (name, handle, sec)
            };

        out.push(RenderedPostEntry {
            status_id,
            author_name,
            author_handle,
            sort_ts_ms,
            section_md: normalized_sec,
        });
    }
    out
}

pub fn merge_post_entries(
    existing: Vec<RenderedPostEntry>,
    fresh: Vec<RenderedPostEntry>,
) -> Vec<RenderedPostEntry> {
    let mut map: HashMap<String, RenderedPostEntry> = HashMap::new();
    for e in existing {
        map.insert(e.status_id.clone(), e);
    }
    for f in fresh {
        map.insert(f.status_id.clone(), f);
    }
    let mut merged: Vec<RenderedPostEntry> = map.into_values().collect();
    merged.sort_by(|a, b| {
        b.sort_ts_ms
            .cmp(&a.sort_ts_ms)
            .then_with(|| b.status_id.cmp(&a.status_id))
    });
    merged
}

pub fn render_list_report_from_entries(
    list: &XListMeta,
    entries: &[RenderedPostEntry],
    page_date: &str,
    cadence: Cadence,
    period: &str,
    compiled_at_local: &str,
    window_start_utc: DateTime<Utc>,
    window_end_utc: DateTime<Utc>,
) -> String {
    render_list_report_from_entries_with_summary(
        list,
        entries,
        page_date,
        cadence,
        period,
        compiled_at_local,
        window_start_utc,
        window_end_utc,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_list_report_from_entries_with_summary(
    list: &XListMeta,
    entries: &[RenderedPostEntry],
    page_date: &str,
    cadence: Cadence,
    period: &str,
    compiled_at_local: &str,
    window_start_utc: DateTime<Utc>,
    window_end_utc: DateTime<Utc>,
    summary_block: Option<&str>,
) -> String {
    let title = format!("{page_date} — {}", list.title);
    let mut body_check = title.clone();
    if let Some(sb) = summary_block {
        body_check.push_str(sb);
    }
    for e in entries {
        body_check.push_str(&e.section_md);
    }
    let mut out = format!("+++\ntitle = \"{}\"\n", escape_toml_str(&title));
    if has_devanagari(&body_check) {
        out.push_str("unicode_script = \"devanagari\"\n");
    }
    out.push_str("+++\n\n");

    out.push_str("<details open><summary>Compilation metadata</summary>\n\n");
    out.push_str(&format!("- **Compilation date**: `{compiled_at_local}`\n"));
    let period_desc = match cadence {
        Cadence::Weekly => {
            if let Ok(ws) = NaiveDate::parse_from_str(page_date, "%Y-%m-%d") {
                let we = ws + ChronoDuration::days(6);
                format!(
                    "`weekly` (week `{ws}` to `{we}`; fetch `{period}`: `{}` to `{}`)",
                    window_start_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    window_end_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                )
            } else {
                format!("`weekly` (`{period}`)")
            }
        }
        Cadence::Daily => format!(
            "`daily` (`{period}`: `{}` to `{}`)",
            window_start_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            window_end_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ),
    };
    out.push_str(&format!("- **Period**: {period_desc}\n"));
    out.push_str(&format!(
        "- **Source list**: [{}]({})\n",
        list.title, list.url
    ));
    out.push_str(&format!("- **Posts**: {}\n\n</details>\n", entries.len()));

    if let Some(sb) = summary_block.map(str::trim).filter(|s| !s.is_empty()) {
        out.push('\n');
        out.push_str(sb);
        out.push('\n');
    }

    if entries.is_empty() {
        out.push_str("\nNo posts in this period.\n");
        return out;
    }

    let mut groups: HashMap<String, Vec<&RenderedPostEntry>> = HashMap::new();
    for entry in entries {
        let key = entry.author_handle.to_lowercase();
        groups.entry(key).or_default().push(entry);
    }
    let mut grouped_list: Vec<(String, String, i64, Vec<&RenderedPostEntry>)> = groups
        .into_iter()
        .map(|(_key, mut items)| {
            items.sort_by(|a, b| {
                b.sort_ts_ms
                    .cmp(&a.sort_ts_ms)
                    .then_with(|| b.status_id.cmp(&a.status_id))
            });
            let max_ts = items.first().map(|e| e.sort_ts_ms).unwrap_or(0);
            let display_handle = items
                .first()
                .map(|e| e.author_handle.clone())
                .unwrap_or_default();
            let display_name = items
                .iter()
                .map(|e| e.author_name.clone())
                .find(|n| !n.is_empty() && !n.eq_ignore_ascii_case(&display_handle))
                .unwrap_or_else(|| display_handle.clone());
            (display_name, display_handle, max_ts, items)
        })
        .collect();
    grouped_list.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });

    for (display_name, display_handle, _max_ts, items) in grouped_list {
        let clean_name = sanitize_md_text(&display_name).replace('\n', " ");
        out.push_str(&format!("\n###### {clean_name} (`@{display_handle}`)\n"));
        for entry in items {
            out.push('\n');
            out.push_str(&entry.section_md);
            out.push('\n');
        }
    }

    out
}

pub fn render_list_report(
    list: &XListMeta,
    posts: &[XPost],
    page_date: &str,
    cadence: Cadence,
    period: &str,
    compiled_at_local: &str,
    window_start_utc: DateTime<Utc>,
    window_end_utc: DateTime<Utc>,
) -> String {
    let entries: Vec<RenderedPostEntry> = posts.iter().map(render_post_section).collect();
    render_list_report_from_entries(
        list,
        &entries,
        page_date,
        cadence,
        period,
        compiled_at_local,
        window_start_utc,
        window_end_utc,
    )
}

#[derive(Debug, Clone)]
pub struct OverallListRow {
    pub account: String,
    pub title: String,
    pub slug: String,
    pub url: String,
    pub post_count: usize,
    pub has_report: bool,
}

pub fn render_overall_report(
    rows: &[OverallListRow],
    page_date: &str,
    cadence: Cadence,
    period: &str,
    compiled_at_local: &str,
    window_start_utc: DateTime<Utc>,
    window_end_utc: DateTime<Utc>,
    _accounts: &[String],
) -> String {
    let total_posts: usize = rows.iter().map(|r| r.post_count).sum();
    let lists_with_posts = rows.iter().filter(|r| r.has_report && r.post_count > 0).count();
    let mut out = format!(
        "+++\ntitle = \"{page_date} — Overall X News\"\nunicode_script = \"devanagari\"\n+++\n\n"
    );

    out.push_str("<details open><summary>Compilation metadata</summary>\n\n");
    out.push_str(&format!("- **Compilation date**: `{compiled_at_local}`\n"));
    let period_desc = match cadence {
        Cadence::Weekly => {
            if let Ok(ws) = NaiveDate::parse_from_str(page_date, "%Y-%m-%d") {
                let we = ws + ChronoDuration::days(6);
                format!(
                    "`weekly` (week `{ws}` to `{we}`; fetch `{period}`: `{}` to `{}`)",
                    window_start_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    window_end_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                )
            } else {
                format!("`weekly` (`{period}`)")
            }
        }
        Cadence::Daily => format!(
            "`daily` (`{period}`: `{}` to `{}`)",
            window_start_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            window_end_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ),
    };
    out.push_str(&format!("- **Period**: {period_desc}\n"));
    out.push_str(&format!(
        "- **Lists with posts**: {lists_with_posts} / {} ({total_posts} total posts)\n\n",
        rows.len()
    ));

    let mut sorted_rows: Vec<&OverallListRow> = rows.iter().collect();
    sorted_rows.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.slug.cmp(&b.slug))
    });

    out.push_str("| List | Posts | Report |\n|---|---:|---|\n");
    for r in &sorted_rows {
        let rep_link = if r.has_report {
            format!("[`{}/{page_date}`](/xnews/{}/{page_date}/)", r.slug, r.slug)
        } else {
            "—".to_string()
        };
        out.push_str(&format!(
            "| [{}]({}) | {} | {} |\n",
            r.title.replace('|', "\\|"),
            r.url,
            r.post_count,
            rep_link
        ));
    }
    out.push_str("\n</details>\n");

    for r in sorted_rows {
        if !r.has_report {
            continue;
        }
        let inc_url = format!("/xnews/{}/{page_date}", r.slug);
        let title_attr = escape_html_attr(&r.title);
        let title_html = sanitize_md_text(&r.title);
        out.push_str(&format!(
            "\n<div class=\"js_include\" url=\"{inc_url}\" newLevelForH1=\"2\" includeTitle=\"true\" title=\"{title_attr}\"><details open><summary><h2>{title_html} …{{Loading}}…</h2></summary>\n\n</details></div>\n"
        ));
    }

    out
}

fn page_date_for_post(post: &XPost, cadence: Cadence, default_page_date: &str) -> String {
    match cadence {
        Cadence::Daily => default_page_date.to_string(),
        Cadence::Weekly => {
            if post.reposted_by.is_some() {
                default_page_date.to_string()
            } else {
                let local_date = post.created_utc.with_timezone(&Local).date_naive();
                week_start_monday(local_date).format("%Y-%m-%d").to_string()
            }
        }
    }
}

fn extract_post_count_from_report(md: &str) -> usize {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?m)^-\s+\*\*Posts\*\*:\s+(\d+)").unwrap());
    if let Some(caps) = re.captures(md) {
        if let Ok(n) = caps[1].parse::<usize>() {
            return n;
        }
    }
    parse_existing_post_sections(md).len()
}

fn read_disk_list_metas(out_content_dir: &PathBuf) -> Vec<XListMeta> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(out_content_dir) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for p in dirs {
        let Some(slug) = p.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        if slug == "overall" || slug.starts_with('.') {
            continue;
        }
        let idx_p = p.join("_index.md");
        let idx_raw = fs::read_to_string(&idx_p).unwrap_or_default();
        static TITLE_RE: OnceLock<Regex> = OnceLock::new();
        static URL_RE: OnceLock<Regex> = OnceLock::new();
        static ID_RE: OnceLock<Regex> = OnceLock::new();
        static ACCT_RE: OnceLock<Regex> = OnceLock::new();
        static OWNER_RE: OnceLock<Regex> = OnceLock::new();
        let title = TITLE_RE
            .get_or_init(|| Regex::new(r#"(?m)^title\s*=\s*"([^"]+)""#).unwrap())
            .captures(&idx_raw)
            .map(|c| c[1].replace("\\\"", "\"").replace("\\\\", "\\"))
            .unwrap_or_else(|| slug.clone());
        let url = URL_RE
            .get_or_init(|| Regex::new(r"(https://x\.com/i/lists/\d+)").unwrap())
            .captures(&idx_raw)
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        let list_id = ID_RE
            .get_or_init(|| Regex::new(r"/i/lists/(\d+)").unwrap())
            .captures(&url)
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        let account = ACCT_RE
            .get_or_init(|| Regex::new(r"via `@([^`]+)`").unwrap())
            .captures(&idx_raw)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| "other".to_string());
        let owner_handle = OWNER_RE
            .get_or_init(|| Regex::new(r"from `([^`]+)`").unwrap())
            .captures(&idx_raw)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| format!("@{account}"));
        out.push(XListMeta {
            account,
            list_id,
            title,
            slug,
            url,
            owner_handle,
            member_count: None,
        });
    }
    out
}

pub fn run_x_news(opts: &XNewsOptions) -> Result<XNewsRunSummary, String> {
    let dur = parse_period_duration(&opts.period)?;
    let now_utc = Utc::now();
    let cutoff_utc = now_utc - dur;
    let compiled_at_local = Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);

    let ref_naive = NaiveDate::parse_from_str(&opts.date, "%Y-%m-%d")
        .map_err(|e| format!("Invalid --date '{}' (expected YYYY-MM-DD): {e}", opts.date))?;
    let default_page_date = match opts.cadence {
        Cadence::Weekly => week_start_monday(ref_naive).format("%Y-%m-%d").to_string(),
        Cadence::Daily => opts.date.clone(),
    };

    let mut all_lists: Vec<XListMeta> = Vec::new();
    let mut affected_page_dates: BTreeSet<String> = BTreeSet::new();
    let mut summaries: Vec<XListRunSummary> = Vec::new();

    if opts.reformat_only {
        all_lists = read_disk_list_metas(&opts.out_content_dir);
        if !opts.list_filters.is_empty() {
            let needles: Vec<String> = opts.list_filters.iter().map(|s| s.to_lowercase()).collect();
            all_lists.retain(|l| {
                let slug_l = l.slug.to_lowercase();
                let title_l = l.title.to_lowercase();
                needles
                    .iter()
                    .any(|n| slug_l.contains(n) || title_l.contains(n) || l.list_id == *n)
            });
        }
        for list in &all_lists {
            let list_dir = opts.out_content_dir.join(&list.slug);
            let mut pages_updated: BTreeMap<String, usize> = BTreeMap::new();
            let mut list_total = 0usize;
            if let Ok(rd) = fs::read_dir(&list_dir) {
                let mut files: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && p.extension().and_then(|s| s.to_str()) == Some("md")
                            && p.file_name().and_then(|s| s.to_str()) != Some("_index.md")
                    })
                    .collect();
                files.sort();
                for fp in files {
                    let Some(pd) = fp.file_stem().and_then(|s| s.to_str()).map(str::to_string)
                    else {
                        continue;
                    };
                    let raw = fs::read_to_string(&fp).map_err(|e| e.to_string())?;
                    let existing_summary = extract_summary_details_block(&raw);
                    let parsed = parse_existing_post_sections(&raw);
                    let merged = merge_post_entries(Vec::new(), parsed);
                    let n = merged.len();
                    list_total += n;
                    pages_updated.insert(pd.clone(), n);
                    affected_page_dates.insert(pd.clone());
                    if !opts.dry_run {
                        let idx_p = list_dir.join("_index.md");
                        fs::write(&idx_p, render_list_index(list)).map_err(|e| e.to_string())?;
                        let md = render_list_report_from_entries_with_summary(
                            list,
                            &merged,
                            &pd,
                            opts.cadence,
                            &opts.period,
                            &compiled_at_local,
                            cutoff_utc,
                            now_utc,
                            existing_summary.as_deref(),
                        );
                        fs::write(&fp, md).map_err(|e| e.to_string())?;
                    }
                }
            }
            summaries.push(XListRunSummary {
                account: list.account.clone(),
                list_id: list.list_id.clone(),
                title: list.title.clone(),
                slug: list.slug.clone(),
                url: list.url.clone(),
                post_count: list_total,
                pages_updated,
            });
        }
    } else {
        ensure_chrome_agent(&opts.cdp_url)?;
        let mut guard = TargetGuard::new(&opts.cdp_url);
        let target = open_target(&opts.cdp_url, "about:blank")?;
        guard.track(target.id.clone());

        let mut cdp = CdpSession::connect(&target.web_socket_debugger_url)?;
        cdp.call("Page.enable", json!({}))?;
        cdp.call("Runtime.enable", json!({}))?;

        for acct in &opts.accounts {
            eprintln!("[x-news] Discovering lists for @{acct}...");
            let discovered = discover_account_lists(&mut cdp, acct, opts.owned_only)?;
            eprintln!("[x-news]   Found {} list(s) on @{acct}", discovered.len());
            all_lists.extend(discovered);
        }
        assign_unique_slugs(&mut all_lists);

        if !opts.list_filters.is_empty() {
            let needles: Vec<String> = opts.list_filters.iter().map(|s| s.to_lowercase()).collect();
            all_lists.retain(|l| {
                let slug_l = l.slug.to_lowercase();
                let title_l = l.title.to_lowercase();
                needles
                    .iter()
                    .any(|n| slug_l.contains(n) || title_l.contains(n) || l.list_id == *n)
            });
        }

        if !opts.dry_run {
            fs::create_dir_all(&opts.out_content_dir).map_err(|e| e.to_string())?;
            let overall_dir = opts.out_content_dir.join("overall");
            fs::create_dir_all(&overall_dir).map_err(|e| e.to_string())?;
            let overall_idx = overall_dir.join("_index.md");
            if !overall_idx.is_file() {
                fs::write(
                    &overall_idx,
                    "+++\ntitle = \"Overall\"\n+++\n\nCombined periodic digests across all curated X lists (prefilled via `js_include`).\n",
                )
                .map_err(|e| e.to_string())?;
            }
        }

        affected_page_dates.insert(default_page_date.clone());

        for list in &all_lists {
            eprintln!(
                "[x-news] Scraping @{}/{} ({})...",
                list.account, list.slug, list.list_id
            );
            let posts = scrape_list_posts(&mut cdp, list, cutoff_utc, now_utc, opts.max_scrolls)?;
            eprintln!(
                "[x-news]   Collected {} post(s) in {}",
                posts.len(),
                opts.period
            );

            let mut bucketed: BTreeMap<String, Vec<RenderedPostEntry>> = BTreeMap::new();
            for p in &posts {
                let pd = page_date_for_post(p, opts.cadence, &default_page_date);
                bucketed
                    .entry(pd)
                    .or_default()
                    .push(render_post_section(p));
            }
            if opts.include_empty && !bucketed.contains_key(&default_page_date) {
                bucketed.insert(default_page_date.clone(), Vec::new());
            }

            let mut pages_updated: BTreeMap<String, usize> = BTreeMap::new();
            let list_dir = opts.out_content_dir.join(&list.slug);

            for (pd, fresh_entries) in bucketed {
                affected_page_dates.insert(pd.clone());
                let rp = list_dir.join(format!("{pd}.md"));
                let (existing_entries, existing_summary) = if rp.is_file() {
                    fs::read_to_string(&rp)
                        .map(|raw| {
                            (
                                parse_existing_post_sections(&raw),
                                extract_summary_details_block(&raw),
                            )
                        })
                        .unwrap_or_default()
                } else {
                    (Vec::new(), None)
                };
                let merged = merge_post_entries(existing_entries, fresh_entries);
                let merged_len = merged.len();
                pages_updated.insert(pd.clone(), merged_len);

                if !opts.dry_run {
                    fs::create_dir_all(&list_dir).map_err(|e| e.to_string())?;
                    let idx_path = list_dir.join("_index.md");
                    fs::write(&idx_path, render_list_index(list)).map_err(|e| e.to_string())?;
                    let md = render_list_report_from_entries_with_summary(
                        list,
                        &merged,
                        &pd,
                        opts.cadence,
                        &opts.period,
                        &compiled_at_local,
                        cutoff_utc,
                        now_utc,
                        existing_summary.as_deref(),
                    );
                    fs::write(&rp, md).map_err(|e| e.to_string())?;
                }
            }

            summaries.push(XListRunSummary {
                account: list.account.clone(),
                list_id: list.list_id.clone(),
                title: list.title.clone(),
                slug: list.slug.clone(),
                url: list.url.clone(),
                post_count: posts.len(),
                pages_updated,
            });
        }
    }

    let lists_with_posts = summaries.iter().filter(|s| s.post_count > 0).count();
    let total_posts: usize = summaries.iter().map(|s| s.post_count).sum();
    let mut overall_paths: Vec<PathBuf> = Vec::new();

    if !opts.dry_run {
        let hugo_base_dir = opts
            .out_content_dir
            .parent()
            .and_then(|p| p.parent())
            .ok_or_else(|| {
                format!(
                    "Cannot derive hugo_base_dir from {}",
                    opts.out_content_dir.display()
                )
            })?
            .to_string_lossy()
            .to_string();

        let disk_metas = read_disk_list_metas(&opts.out_content_dir);
        let disk_meta_by_slug: BTreeMap<String, XListMeta> = disk_metas
            .into_iter()
            .map(|m| (m.slug.clone(), m))
            .collect();

        for pd in &affected_page_dates {
            let mut rows: Vec<OverallListRow> = Vec::new();
            let mut seen_slugs: HashSet<String> = HashSet::new();
            for list in &all_lists {
                seen_slugs.insert(list.slug.clone());
                let rp = opts.out_content_dir.join(&list.slug).join(format!("{pd}.md"));
                let (has_report, post_count) = if rp.is_file() {
                    let count = fs::read_to_string(&rp)
                        .map(|raw| extract_post_count_from_report(&raw))
                        .unwrap_or(0);
                    (true, count)
                } else {
                    (false, 0)
                };
                rows.push(OverallListRow {
                    account: list.account.clone(),
                    title: list.title.clone(),
                    slug: list.slug.clone(),
                    url: list.url.clone(),
                    post_count,
                    has_report,
                });
            }
            for (slug, m) in &disk_meta_by_slug {
                if seen_slugs.contains(slug) {
                    continue;
                }
                let rp = opts.out_content_dir.join(slug).join(format!("{pd}.md"));
                if rp.is_file() {
                    let count = fs::read_to_string(&rp)
                        .map(|raw| extract_post_count_from_report(&raw))
                        .unwrap_or(0);
                    rows.push(OverallListRow {
                        account: m.account.clone(),
                        title: m.title.clone(),
                        slug: slug.clone(),
                        url: m.url.clone(),
                        post_count: count,
                        has_report: true,
                    });
                }
            }

            let overall_path = opts.out_content_dir.join("overall").join(format!("{pd}.md"));
            let mut overall_md = render_overall_report(
                &rows,
                pd,
                opts.cadence,
                &opts.period,
                &compiled_at_local,
                cutoff_utc,
                now_utc,
                &opts.accounts,
            );
            if opts.prefill {
                let overall_fp = overall_path.to_string_lossy().to_string();
                let (prefilled, n_edits) =
                    md_curation::content_processor::include::transformer::surgical_prefill_content(
                        &overall_md,
                        &overall_fp,
                        None,
                        &hugo_base_dir,
                        false,
                        false,
                        true,
                    )
                    .map_err(|e| format!("Prefill failed for {}: {e}", overall_path.display()))?;
                eprintln!(
                    "[x-news] Prefilled {n_edits} include(s) in {}",
                    overall_path.display()
                );
                overall_md = prefilled;
            }
            fs::write(&overall_path, overall_md).map_err(|e| e.to_string())?;
            overall_paths.push(overall_path);
        }

        let audit = audit_markdown_tree(
            &[opts.out_content_dir.to_string_lossy().to_string()],
            true,
            true,
            true,
        );
        if !audit.collisions.is_empty()
            || !audit.missing_index.is_empty()
            || !audit.bad_frontmatter.is_empty()
            || !audit.unbalanced_details.is_empty()
        {
            return Err(format!(
                "Generated Hugo tree failed audit: collisions={}, missing_index={}, bad_frontmatter={}, unbalanced_details={}",
                audit.collisions.len(),
                audit.missing_index.len(),
                audit.bad_frontmatter.len(),
                audit.unbalanced_details.len(),
            ));
        }
    }

    Ok(XNewsRunSummary {
        compiled_at_local,
        date: opts.date.clone(),
        cadence: opts.cadence,
        period: opts.period.clone(),
        window_start_utc: cutoff_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        window_end_utc: now_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        lists_discovered: all_lists.len(),
        lists_with_posts,
        total_posts,
        overall_paths,
        lists: summaries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snowflake_to_utc() {
        let dt = snowflake_to_utc("2137745434349072579").unwrap();
        assert_eq!(dt.year(), 2026);
        assert_eq!(dt.month(), 12);
        assert_eq!(dt.day(), 29);
    }

    #[test]
    fn test_week_start_monday() {
        // Tue 2026-12-29 -> Mon 2026-12-28
        let tue = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        assert_eq!(
            week_start_monday(tue),
            NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()
        );
        // Sun 2026-12-27 -> Mon 2026-12-21
        let sun = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        assert_eq!(
            week_start_monday(sun),
            NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()
        );
    }

    #[test]
    fn test_parse_period_duration() {
        assert_eq!(parse_period_duration("7d").unwrap(), ChronoDuration::days(7));
        assert_eq!(parse_period_duration("1d").unwrap(), ChronoDuration::days(1));
        assert_eq!(
            parse_period_duration("12h").unwrap(),
            ChronoDuration::hours(12)
        );
        assert_eq!(
            parse_period_duration("30m").unwrap(),
            ChronoDuration::minutes(30)
        );
        assert_eq!(
            parse_period_duration("1w").unwrap(),
            ChronoDuration::weeks(1)
        );
        assert!(parse_period_duration("0d").is_err());
        assert!(parse_period_duration("abc").is_err());
    }

    #[test]
    fn test_list_dir_slug() {
        assert_eq!(list_dir_slug("vArtAH news वार्ताः"), "vArtAH-news");
        assert_eq!(list_dir_slug("BLR off BLR अधिकारिणः"), "BLR-off-BLR");
        assert_eq!(list_dir_slug("saMskRtam संस्कृतम्"), "saMskRtam");
        assert_eq!(list_dir_slug("overall"), "overall-list");
    }

    #[test]
    fn test_merge_and_prefill_and_audit() {
        let tmp = std::env::temp_dir().join(format!("xnews_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let site_content = tmp.join("xnews").join("content");
        let list_dir = site_content.join("vArtAH-news");
        let overall_dir = site_content.join("overall");
        fs::create_dir_all(&list_dir).unwrap();
        fs::create_dir_all(&overall_dir).unwrap();
        fs::write(site_content.join("_index.md"), "+++\ntitle = \"X News\"\n+++\n").unwrap();
        fs::write(
            overall_dir.join("_index.md"),
            "+++\ntitle = \"Overall\"\n+++\n",
        )
        .unwrap();

        let meta = XListMeta {
            account: "vahnimaan".into(),
            list_id: "1516663402575196162".into(),
            title: "vArtAH news वार्ताः".into(),
            slug: "vArtAH-news".into(),
            url: "https://x.com/i/lists/1516663402575196162".into(),
            owner_handle: "@vahnimaan".into(),
            member_count: Some(10),
        };
        fs::write(list_dir.join("_index.md"), render_list_index(&meta)).unwrap();

        let now = Utc::now();
        let cutoff = now - ChronoDuration::days(7);
        let post1 = XPost {
            status_id: "2137562153427058711".into(),
            author_name: "First Author".into(),
            author_handle: "first_user".into(),
            permalink: "https://x.com/first_user/status/2137562153427058711".into(),
            time_label: "12h".into(),
            created_utc: snowflake_to_utc("2137562153427058711").unwrap(),
            reposted_by: None,
            text: "Older post in same week".into(),
            quoted: None,
            external_links: vec![],
            images: vec![],
            has_video: false,
        };
        let initial_md = render_list_report(
            &meta,
            &[post1],
            "2026-12-28",
            Cadence::Weekly,
            "7d",
            "2026-12-29T08:00:00+05:30",
            cutoff,
            now,
        );
        let parsed_existing = parse_existing_post_sections(&initial_md);
        assert_eq!(parsed_existing.len(), 1);

        let post2 = XPost {
            status_id: "2137745434349072579".into(),
            author_name: "OpIndia.com".into(),
            author_handle: "OpIndia_com".into(),
            permalink: "https://x.com/OpIndia_com/status/2137745434349072579".into(),
            time_label: "24m".into(),
            created_utc: snowflake_to_utc("2137745434349072579").unwrap(),
            reposted_by: None,
            text: "Sample headline <script>alert(1)</script>".into(),
            quoted: Some(XQuotedPost {
                author_name: "Quoted User".into(),
                author_handle: "quoted_user".into(),
                permalink: "https://x.com/quoted_user/status/123".into(),
                text: "Quoted body".into(),
            }),
            external_links: vec![XExternalLink {
                href: "https://t.co/abc".into(),
                label: "example.com/news".into(),
            }],
            images: vec![],
            has_video: false,
        };
        let merged = merge_post_entries(parsed_existing, vec![render_post_section(&post2)]);
        assert_eq!(merged.len(), 2);

        let list_md = render_list_report_from_entries_with_summary(
            &meta,
            &merged,
            "2026-12-28",
            Cadence::Weekly,
            "7d",
            "2026-12-29T09:00:00+05:30",
            cutoff,
            now,
            Some("<details open><summary>Summary - Muse Ember 1.1</summary>\n\n- Key takeaway.\n\n</details>"),
        );
        assert!(list_md.contains("<details open><summary>Compilation metadata</summary>"));
        assert!(list_md.contains("<details open><summary>Summary - Muse Ember 1.1</summary>"));
        assert_eq!(
            extract_summary_details_block(&list_md).as_deref(),
            Some("<details open><summary>Summary - Muse Ember 1.1</summary>\n\n- Key takeaway.\n\n</details>")
        );
        assert!(!list_md.contains("via `@"));
        assert!(list_md.contains("- **Posts**: 2"));
        assert!(list_md.contains("###### OpIndia.com (`@OpIndia_com`)"));
        assert!(list_md.contains("###### First Author (`@first_user`)"));
        assert!(list_md.contains("https://x.com/OpIndia_com/status/2137745434349072579"));
        assert!(!list_md.contains("\n## "));
        assert!(list_md.contains("&lt;script>"));
        assert_eq!(extract_post_count_from_report(&list_md), 2);
        let reparsed_new = parse_existing_post_sections(&list_md);
        assert_eq!(reparsed_new.len(), 2);
        let rp = list_dir.join("2026-12-28.md");
        fs::write(&rp, &list_md).unwrap();

        let rows = vec![OverallListRow {
            account: "vahnimaan".into(),
            title: meta.title.clone(),
            slug: meta.slug.clone(),
            url: meta.url.clone(),
            post_count: 2,
            has_report: true,
        }];
        let overall_raw = render_overall_report(
            &rows,
            "2026-12-28",
            Cadence::Weekly,
            "7d",
            "2026-12-29T09:00:00+05:30",
            cutoff,
            now,
            &["vahnimaan".into()],
        );
        let overall_fp = overall_dir.join("2026-12-28.md");
        let (prefilled, n_edits) =
            md_curation::content_processor::include::transformer::surgical_prefill_content(
                &overall_raw,
                &overall_fp.to_string_lossy(),
                None,
                &tmp.to_string_lossy(),
                false,
                false,
                true,
            )
            .unwrap();
        assert_eq!(n_edits, 1);
        assert!(prefilled.contains("Sample headline"));
        assert!(prefilled.contains("Older post in same week"));
        assert!(prefilled.contains("…{Loading}…"));
        assert!(!prefilled.contains("## @"));
        assert!(!prefilled.contains("**Accounts**"));
        fs::write(&overall_fp, &prefilled).unwrap();

        let audit = audit_markdown_tree(
            &[site_content.to_string_lossy().to_string()],
            true,
            true,
            true,
        );
        assert!(audit.collisions.is_empty());
        assert!(audit.missing_index.is_empty());
        assert!(audit.bad_frontmatter.is_empty());
        assert!(audit.unbalanced_details.is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }
}
