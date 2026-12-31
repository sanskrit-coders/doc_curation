//! Pure-Rust X (`x.com`) live web inspection (`notifications`, `with_replies`, `/i/chat`)
//! via `chrome-agent` CDP (`http://127.0.0.1:9222` for `@dyugangaa`, `http://127.0.0.1:9223` for `@agnimaan`).

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::colab_cdp::{
    cdp_is_listening, close_target, ensure_chrome_agent, open_target, CdpSession, DEFAULT_CDP_URL,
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
}
