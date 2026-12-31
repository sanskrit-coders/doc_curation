//! Pure-Rust X (`x.com`) live web inspection (`notifications`, `with_replies`, `/i/chat`)
//! via `chrome-agent` CDP (`http://127.0.0.1:9222` for `@dyugangaa`, `http://127.0.0.1:9223` for `@agnimaan`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::colab_cdp::{
    cdp_is_listening, close_target, ensure_chrome_agent, eval_rect_center, open_target,
    texts_match_after_normalize, CdpSession, DEFAULT_CDP_URL,
};

pub fn default_cdp_url_for_account(account: &str) -> &'static str {
    if account.eq_ignore_ascii_case("agnimaan") || account.eq_ignore_ascii_case("kashcid") {
        "http://127.0.0.1:9223"
    } else {
        DEFAULT_CDP_URL
    }
}

fn ensure_chrome_agent_for_x(cdp_url: &str, account: &str) -> Result<(), String> {
    if cdp_is_listening(cdp_url) {
        return Ok(());
    }
    if account.eq_ignore_ascii_case("agnimaan")
        || account.eq_ignore_ascii_case("kashcid")
        || cdp_url.contains(":9223")
    {
        let launcher = crate::hugo_site::expanduser("~/.local/bin/chrome-agent");
        if !Path::new(&launcher).is_file() {
            return Err(format!("CDP not listening at {cdp_url} and missing {launcher}"));
        }
        let st = Command::new(&launcher)
            .args(["--account", "kashcid"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("Failed to start {launcher} --account kashcid: {e}"))?;
        if !st.success() {
            return Err(format!("{launcher} --account kashcid exited with {:?}", st.code()));
        }
        for _ in 0..20 {
            if cdp_is_listening(cdp_url) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(500));
        }
        return Err(format!("Timed out waiting for CDP at {cdp_url}"));
    }
    ensure_chrome_agent(cdp_url)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XWebPost {
    pub handle: String,
    pub permalink: String,
    pub datetime: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XWebNotification {
    pub text: String,
    pub links: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XWebChatItem {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XWebReport {
    pub account: String,
    pub cdp_url: String,
    pub logged_in_handle: String,
    pub notifications: Vec<XWebNotification>,
    pub replies: Vec<XWebPost>,
    pub chat_pin_locked: bool,
    pub chat_items: Vec<XWebChatItem>,
}

fn wait_for_url_ready(
    cdp: &mut CdpSession,
    url: &str,
    ready_js: &str,
    timeout_s: u64,
) -> Result<String, String> {
    let _ = cdp.eval_js("window.__xWebOld = true;", false);
    cdp.call("Page.navigate", json!({ "url": url }))?;
    let poll_js = format!(
        r#"(async () => {{
            const deadline = Date.now() + {ms};
            while (Date.now() < deadline) {{
                try {{
                    if (!window.__xWebOld && ({ready_js})) {{
                        return location.href;
                    }}
                }} catch (_) {{}}
                await new Promise(r => setTimeout(r, 350));
            }}
            return location.href;
        }})()"#,
        ms = timeout_s * 1000
    );
    let val = cdp.eval_js_with_timeout(&poll_js, true, timeout_s + 5)?;
    thread::sleep(Duration::from_millis(600));
    Ok(val.as_str().unwrap_or("").to_string())
}

fn check_not_login(cur_url: &str, account: &str) -> Result<(), String> {
    if cur_url.contains("/i/flow/login")
        || cur_url.contains("/login")
        || cur_url.contains("/onboarding/web")
    {
        let acct_flag = if account.eq_ignore_ascii_case("agnimaan") {
            " --account kashcid"
        } else {
            ""
        };
        return Err(format!(
            "Not logged into x.com for @{account} (landed on {cur_url}). Run `chrome-agent{acct_flag} --headed https://x.com/i/flow/login` first."
        ));
    }
    Ok(())
}

pub fn scrape_x_web(
    account: &str,
    cdp_url_opt: Option<&str>,
    mode: &str,
    limit: usize,
    scrolls: usize,
) -> Result<XWebReport, String> {
    let acct = account.trim().trim_start_matches('@');
    let cdp_url = cdp_url_opt
        .map(|s| s.to_string())
        .unwrap_or_else(|| default_cdp_url_for_account(acct).to_string());
    ensure_chrome_agent_for_x(&cdp_url, acct)?;

    let target = open_target(&cdp_url, "about:blank")?;
    let tab_id = target.id.clone();
    let res = (|| -> Result<XWebReport, String> {
        let mut cdp = CdpSession::connect(&target.web_socket_debugger_url)?;
        cdp.call("Page.enable", json!({}))?;
        cdp.call("Runtime.enable", json!({}))?;

        let mut logged_in_handle = String::new();
        let mut notifications = Vec::new();
        let mut replies = Vec::new();
        let mut chat_pin_locked = false;
        let mut chat_items = Vec::new();

        let want_notif = matches!(mode, "all" | "notifications");
        let want_replies = matches!(mode, "all" | "replies");
        let want_chat = matches!(mode, "all" | "chat");

        fn detect_handle(cdp: &mut CdpSession, logged_in_handle: &mut String) {
            if !logged_in_handle.is_empty() {
                return;
            }
            if let Ok(v) = cdp.eval_js(
                r#"(() => {
                  const prof = document.querySelector('a[data-testid="AppTabBar_Profile_Link"]');
                  if (prof) return (prof.getAttribute('href') || '').replace(/^\//, '');
                  const txt = document.body ? document.body.innerText : '';
                  const m = txt.match(/@[A-Za-z0-9_]{2,20}/);
                  return m ? m[0].slice(1) : '';
                })()"#,
                false,
            ) {
                if let Some(h) = v.as_str() {
                    if !h.is_empty() {
                        *logged_in_handle = h.to_string();
                    }
                }
            }
        }

        if want_notif {
            let cur = wait_for_url_ready(
                &mut cdp,
                "https://x.com/notifications",
                r#"document.querySelectorAll('article, [data-testid="notification"]').length > 0 || location.href.includes('login') || location.href.includes('onboarding')"#,
                20,
            )?;
            check_not_login(&cur, acct)?;
            detect_handle(&mut cdp, &mut logged_in_handle);
            let mut seen = HashSet::new();
            for step in 0..=scrolls {
                let val = cdp.eval_js(
                    r#"(() => {
                      const nodes = Array.from(document.querySelectorAll('article, [data-testid="notification"]'));
                      return nodes.map(n => ({
                        text: (n.innerText || '').replace(/\n+/g, ' | ').trim(),
                        links: Array.from(n.querySelectorAll('a[href*="/status/"], a[href^="/"]'))
                          .map(a => a.getAttribute('href') || '')
                          .filter(h => h.includes('/status/'))
                      })).filter(x => x.text.length > 0);
                    })()"#,
                    false,
                )?;
                if let Ok(items) = serde_json::from_value::<Vec<XWebNotification>>(val) {
                    for it in items {
                        if notifications.len() >= limit {
                            break;
                        }
                        if seen.insert(it.text.clone()) {
                            notifications.push(it);
                        }
                    }
                }
                if notifications.len() >= limit || step == scrolls {
                    break;
                }
                let _ = cdp.eval_js("window.scrollBy(0, 1200);", false);
                thread::sleep(Duration::from_millis(1200));
            }
        }

        if want_replies {
            let handle_for_url = if !logged_in_handle.is_empty() {
                logged_in_handle.as_str()
            } else {
                acct
            };
            let url = format!("https://x.com/{handle_for_url}/with_replies");
            let cur = wait_for_url_ready(
                &mut cdp,
                &url,
                r#"document.querySelectorAll('article').length > 0 || location.href.includes('login') || location.href.includes('onboarding')"#,
                20,
            )?;
            check_not_login(&cur, acct)?;
            detect_handle(&mut cdp, &mut logged_in_handle);
            let mut seen = HashSet::new();
            for step in 0..=scrolls {
                let val = cdp.eval_js(
                    r#"(() => {
                      const tweets = Array.from(document.querySelectorAll('article'));
                      return tweets.map(t => {
                        const timeEl = t.querySelector('time');
                        const dt = timeEl ? (timeEl.getAttribute('datetime') || '') : '';
                        const linkEl = timeEl ? timeEl.closest('a') : t.querySelector('a[href*="/status/"]');
                        const perm = linkEl ? (linkEl.getAttribute('href') || '') : '';
                        const userEl = t.querySelector('[data-testid="User-Name"]') || t;
                        const userTxt = userEl ? userEl.innerText : '';
                        const hm = userTxt.match(/@[A-Za-z0-9_]+/);
                        const handle = hm ? hm[0] : '';
                        const txtEl = t.querySelector('[data-testid="tweetText"]') || t;
                        const text = txtEl ? txtEl.innerText.replace(/\n+/g, ' ').trim() : '';
                        return { handle, permalink: perm ? ('https://x.com' + perm) : '', datetime: dt, text };
                      }).filter(x => x.permalink || x.text);
                    })()"#,
                    false,
                )?;
                if let Ok(items) = serde_json::from_value::<Vec<XWebPost>>(val) {
                    for it in items {
                        if replies.len() >= limit {
                            break;
                        }
                        let key = if !it.permalink.is_empty() {
                            it.permalink.clone()
                        } else {
                            it.text.clone()
                        };
                        if seen.insert(key) {
                            replies.push(it);
                        }
                    }
                }
                if replies.len() >= limit || step == scrolls {
                    break;
                }
                let _ = cdp.eval_js("window.scrollBy(0, 1400);", false);
                thread::sleep(Duration::from_millis(1200));
            }
        }

        if want_chat {
            let cur = wait_for_url_ready(
                &mut cdp,
                "https://x.com/i/chat",
                r#"location.href.includes('pin/recovery') || document.querySelectorAll('[data-testid="conversation"], a[href*="/messages/"], a[href*="/i/chat/"]').length > 0 || location.href.includes('login')"#,
                18,
            )?;
            check_not_login(&cur, acct)?;
            detect_handle(&mut cdp, &mut logged_in_handle);
            if cur.contains("pin/recovery") {
                chat_pin_locked = true;
            } else {
                let val = cdp.eval_js(
                    r#"(() => {
                      const rows = Array.from(document.querySelectorAll('[data-testid="conversation"], a[href*="/messages/"], a[href*="/i/chat/"]'));
                      return rows.slice(0, 40).map(r => ({
                        text: (r.innerText || '').replace(/\n+/g, ' | ').trim(),
                        href: r.getAttribute('href') || (r.querySelector('a') ? (r.querySelector('a').getAttribute('href') || '') : '')
                      })).filter(x => x.text.length > 0);
                    })()"#,
                    false,
                )?;
                if let Ok(items) = serde_json::from_value::<Vec<XWebChatItem>>(val) {
                    chat_items = items.into_iter().take(limit).collect();
                }
            }
        }

        Ok(XWebReport {
            account: acct.to_string(),
            cdp_url: cdp_url.clone(),
            logged_in_handle,
            notifications,
            replies,
            chat_pin_locked,
            chat_items,
        })
    })();

    let _ = close_target(&cdp_url, &tab_id);
    res
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XPostReport {
    pub account: String,
    pub cdp_url: String,
    pub logged_in_handle: String,
    pub dry_run: bool,
    pub posted: bool,
    pub tweet_url: String,
    pub text_chars: usize,
}

fn validate_x_post_text(text: &str) -> Result<String, String> {
    let t = text
        .trim_end_matches(|c| c == '\n' || c == '\r')
        .to_string();
    if t.trim().is_empty() {
        return Err("Post text is empty".to_string());
    }
    let n = t.chars().count();
    if n > 280 {
        return Err(format!(
            "Post text is {n} chars; X limit is 280 (shorten --body-file)"
        ));
    }
    Ok(t)
}

/// Distinctive prefix of the first line, used to spot the new post in the
/// timeline/profile after clicking Post.
fn first_line_needle(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    first.chars().take(16).collect()
}

fn detect_logged_in_handle(cdp: &mut CdpSession) -> Result<String, String> {
    // The AppTabBar/SideNav testids are absent in the post-Nov-2026 sidebar
    // design; fall back to an anchor whose single-segment href handle matches
    // the "@handle" text it contains (the account switcher), then any @handle.
    let v = cdp.eval_js(
        r#"(() => {
          const prof = document.querySelector('a[data-testid="AppTabBar_Profile_Link"], a[data-testid="SideNav_AccountSwitcher"]');
          if (prof) {
            const h = (prof.getAttribute('href') || '').replace(/^\//, '');
            if (h) return h;
          }
          for (const a of document.querySelectorAll('a[href]')) {
            const m = (a.getAttribute('href') || '').match(/^\/([A-Za-z0-9_]{2,20})$/);
            if (m && (a.innerText || '').includes('@' + m[1])) return m[1];
          }
          const txt = document.body ? document.body.innerText : '';
          const m = txt.match(/@([A-Za-z0-9_]{2,20})/);
          return m ? m[1] : '';
        })()"#,
        false,
    )?;
    Ok(v.as_str().unwrap_or("").to_string())
}

/// Focus the home-timeline composer and return its center point (JS `""` if absent).
/// The bare `textarea[aria-label*="What's happening?"]` is the post-Nov-2026
/// composer shape; older `tweetTextarea*` testids are kept as fallback.
const X_COMPOSER_RECT_JS: &str = r#"(() => {
  const tas = Array.from(document.querySelectorAll('textarea'));
  const ta = tas.find(t => (t.getAttribute('aria-label') || '').includes("What's happening?"))
    || tas.find(t => (t.getAttribute('data-testid') || '').startsWith('tweetTextarea'))
    || tas[0];
  if (!ta) return "";
  ta.scrollIntoView({block: 'center'});
  ta.focus();
  const r = ta.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return "";
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

const X_COMPOSER_VALUE_JS: &str = r#"(() => {
  const tas = Array.from(document.querySelectorAll('textarea'));
  const ta = tas.find(t => (t.getAttribute('aria-label') || '').includes("What's happening?"))
    || tas.find(t => (t.getAttribute('data-testid') || '').startsWith('tweetTextarea'))
    || tas[0];
  return ta ? ta.value : "";
})()"#;

const X_POST_BUTTON_RECT_JS: &str = r#"(() => {
  const legacy = document.querySelector('[data-testid="tweetButton"]');
  let b = (legacy && !legacy.disabled) ? legacy : null;
  if (!b) {
    const cands = Array.from(document.querySelectorAll('button'))
      .filter(x => (x.innerText || '').trim() === 'Post' && !x.disabled);
    b = cands[cands.length - 1] || null;
  }
  if (!b) return "";
  b.scrollIntoView({block: 'center'});
  const r = b.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return "";
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

/// Post `text` to X from the home composer in a fresh chrome-agent tab.
/// Verifies the logged-in handle matches `account` and the inserted text
/// round-trips exactly before clicking Post; with `dry_run` it only verifies
/// the session/handle/composer (nothing is typed, so no draft is created).
pub fn post_x_web(
    account: &str,
    cdp_url_opt: Option<&str>,
    text: &str,
    dry_run: bool,
) -> Result<XPostReport, String> {
    let acct = account.trim().trim_start_matches('@').to_string();
    let text = validate_x_post_text(text)?;
    let text_chars = text.chars().count();
    let needle = first_line_needle(&text);
    let cdp_url = cdp_url_opt
        .map(|s| s.to_string())
        .unwrap_or_else(|| default_cdp_url_for_account(&acct).to_string());
    ensure_chrome_agent_for_x(&cdp_url, &acct)?;

    let target = open_target(&cdp_url, "about:blank")?;
    let tab_id = target.id.clone();
    let res = (|| -> Result<XPostReport, String> {
        let mut cdp = CdpSession::connect(&target.web_socket_debugger_url)?;
        cdp.call("Page.enable", json!({}))?;
        cdp.call("Runtime.enable", json!({}))?;

        let cur = wait_for_url_ready(
            &mut cdp,
            "https://x.com/home",
            r#"!!document.querySelector('textarea') || location.href.includes('login') || location.href.includes('onboarding')"#,
            25,
        )?;
        check_not_login(&cur, &acct)?;
        let logged_in_handle = detect_logged_in_handle(&mut cdp)?;
        if logged_in_handle.is_empty() {
            return Err(format!(
                "Could not detect logged-in X handle on {cur} (CDP {cdp_url}); refusing to post"
            ));
        }
        if !logged_in_handle.eq_ignore_ascii_case(&acct) {
            return Err(format!(
                "Logged-in X handle @{logged_in_handle} != requested @{acct} (CDP {cdp_url}); refusing to post — check --account / chrome-agent profile"
            ));
        }

        let composer = eval_rect_center(&mut cdp, X_COMPOSER_RECT_JS)?
            .ok_or_else(|| "X composer textarea not found on home timeline".to_string())?;

        let mut posted = false;
        let mut tweet_url = String::new();
        if !dry_run {
            cdp.click_xy(composer.0, composer.1)?;
            cdp.insert_text(&text)?;
            thread::sleep(Duration::from_millis(1500));
            let val = cdp.eval_js(X_COMPOSER_VALUE_JS, false)?;
            let val_s = val.as_str().unwrap_or("");
            if !texts_match_after_normalize(val_s, &text) {
                return Err(format!(
                    "Composer text mismatch after insert (got {} chars, want {text_chars}); not posting",
                    val_s.chars().count()
                ));
            }
            let btn = eval_rect_center(&mut cdp, X_POST_BUTTON_RECT_JS)?.ok_or_else(|| {
                "X Post button not found/enabled with text inserted; not posting".to_string()
            })?;
            cdp.click_xy(btn.0, btn.1)?;
            thread::sleep(Duration::from_secs(6));

            // Verify: composer cleared and/or the new article appeared in the timeline.
            let mut composer_cleared = false;
            for _ in 0..4 {
                let v = cdp.eval_js(X_COMPOSER_VALUE_JS, false).unwrap_or(Value::Null);
                if v.as_str().unwrap_or("").trim().is_empty() {
                    composer_cleared = true;
                }
                let needle_js =
                    serde_json::to_string(&needle).unwrap_or_else(|_| "\"\"".to_string());
                let found_js = format!(
                    r#"Array.from(document.querySelectorAll('article')).some(a => (a.innerText || '').includes({needle_js}))"#
                );
                let in_timeline = cdp
                    .eval_js(&found_js, false)
                    .ok()
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if composer_cleared && in_timeline {
                    break;
                }
                thread::sleep(Duration::from_secs(3));
            }

            // Locate the permalink on the profile (also final verification).
            let prof_url = format!("https://x.com/{logged_in_handle}");
            let _ = wait_for_url_ready(
                &mut cdp,
                &prof_url,
                r#"document.querySelectorAll('article').length > 0 || location.href.includes('login')"#,
                20,
            );
            for _ in 0..3 {
                let needle_js =
                    serde_json::to_string(&needle).unwrap_or_else(|_| "\"\"".to_string());
                let link_js = format!(
                    r#"(() => {{
                      const needle = {needle_js};
                      const art = Array.from(document.querySelectorAll('article')).find(a => (a.innerText || '').includes(needle));
                      if (!art) return '';
                      const link = art.querySelector('a[href*="/status/"]');
                      return link ? link.href : '';
                    }})()"#
                );
                let v = cdp.eval_js(&link_js, false).unwrap_or(Value::Null);
                let href = v.as_str().unwrap_or("").to_string();
                if href.contains("/status/") {
                    tweet_url = href;
                    break;
                }
                let _ = cdp.eval_js("window.scrollBy(0, 700);", false);
                thread::sleep(Duration::from_secs(3));
            }
            if !tweet_url.is_empty() || composer_cleared {
                posted = true;
            } else {
                return Err(
                    "Clicked Post but composer did not clear and the new post was not found on the profile; check x.com manually before reposting"
                        .to_string(),
                );
            }
        }

        Ok(XPostReport {
            account: acct.clone(),
            cdp_url: cdp_url.clone(),
            logged_in_handle,
            dry_run,
            posted,
            tweet_url,
            text_chars,
        })
    })();
    let _ = close_target(&cdp_url, &tab_id);
    res
}

pub fn format_x_post_report(r: &XPostReport) -> String {
    let mut out = format!(
        "X post @{} via {} | logged_in=@{} | dry_run={} posted={} chars={}\n",
        r.account, r.cdp_url, r.logged_in_handle, r.dry_run, r.posted, r.text_chars
    );
    if r.posted {
        if r.tweet_url.is_empty() {
            out.push_str("tweet_url: (not captured — see the profile timeline)\n");
        } else {
            out.push_str(&format!("tweet_url: {}\n", r.tweet_url));
        }
    }
    out
}

pub fn format_x_web_report(r: &XWebReport) -> String {
    let mut out = format!(
        "X Web (@{}) via {} | logged_in=@{}\n",
        r.account, r.cdp_url, r.logged_in_handle
    );
    if !r.notifications.is_empty() {
        out.push_str(&format!("\n=== NOTIFICATIONS: {} ===\n", r.notifications.len()));
        for n in &r.notifications {
            let ltag = if n.links.is_empty() {
                String::new()
            } else {
                format!(" [{}]", n.links.join(", "))
            };
            out.push_str(&format!("  - {}{}\n", n.text, ltag));
        }
    }
    if !r.replies.is_empty() {
        out.push_str(&format!("\n=== POSTS / REPLIES: {} ===\n", r.replies.len()));
        for p in &r.replies {
            out.push_str(&format!(
                "  [{}] {} | {} | {}\n",
                p.datetime, p.handle, p.permalink, p.text
            ));
        }
    }
    if r.chat_pin_locked {
        out.push_str("\n=== X CHAT: PIN LOCKED (/i/chat/pin/recovery — enter 4-digit PIN once in --headed mode) ===\n");
    } else if !r.chat_items.is_empty() {
        out.push_str(&format!("\n=== X CHAT CONVERSATIONS: {} ===\n", r.chat_items.len()));
        for c in &r.chat_items {
            out.push_str(&format!("  - {} ({})\n", c.text, c.href));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_cdp_url_for_account() {
        assert_eq!(default_cdp_url_for_account("dyugangaa"), "http://127.0.0.1:9222");
        assert_eq!(default_cdp_url_for_account("agnimaan"), "http://127.0.0.1:9223");
    }

    #[test]
    fn test_validate_x_post_text() {
        assert_eq!(validate_x_post_text("hello\n\n").unwrap(), "hello");
        assert_eq!(
            validate_x_post_text(&"x".repeat(280)).unwrap().chars().count(),
            280
        );
        assert!(validate_x_post_text(&"x".repeat(281)).is_err());
        assert!(validate_x_post_text("  \n").is_err());
        assert!(validate_x_post_text("").is_err());
    }

    #[test]
    fn test_first_line_needle() {
        let n = first_line_needle("ना᳓म नामैव᳓ ना᳓म मे । [50]\nsecond line");
        assert_eq!(n.chars().count(), 16);
        assert!(n.starts_with("ना"));
        assert_eq!(first_line_needle("short\nline"), "short");
    }
}
