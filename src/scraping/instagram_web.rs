//! Pure-Rust Instagram (`instagram.com`) feed posting via `chrome-agent` CDP.
//! When no explicit image is passed, renders a Sanskrit/Devanāgarī quote card
//! PNG via Chrome's own HarfBuzz text shaper (`Page.setDocumentContent` +
//! `Emulation.setDeviceMetricsOverride` + `Page.captureScreenshot`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::colab_cdp::{
    close_target, ensure_chrome_agent, eval_rect_center, open_target,
    texts_match_after_normalize, CdpSession, DEFAULT_CDP_URL,
};

pub const DEFAULT_INSTAGRAM_ACCOUNT: &str = "vishvaasah";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstagramPostReport {
    pub account: String,
    pub cdp_url: String,
    pub image_path: String,
    pub generated_card: bool,
    pub dry_run: bool,
    pub posted: bool,
    pub post_url: String,
    pub caption_chars: usize,
}

pub fn validate_instagram_caption(caption: &str) -> Result<String, String> {
    let t = caption
        .trim_end_matches(|c| c == '\n' || c == '\r')
        .to_string();
    if t.trim().is_empty() {
        return Err("Instagram caption is empty".to_string());
    }
    let n = t.chars().count();
    if n > 2200 {
        return Err(format!(
            "Instagram caption is {n} chars; limit is 2200 (shorten --body-file)"
        ));
    }
    Ok(t)
}

/// Split `text` into `(main_lines, trailer_line)`: when the last non-empty block
/// is separated by a blank line (e.g. a verse followed by "इत्य् अद्भुता ऋक्"),
/// return that final block separately so the quote card styles it as a colophon.
fn split_quote_card_lines(text: &str) -> (Vec<String>, Option<String>) {
    let trimmed = text.trim();
    if let Some((head, tail)) = trimmed.rsplit_once("\n\n") {
        let head_lines: Vec<String> = head
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect();
        let tail_clean = tail.lines().map(str::trim).collect::<Vec<_>>().join(" ");
        if !head_lines.is_empty() && !tail_clean.is_empty() {
            return (head_lines, Some(tail_clean));
        }
    }
    let all_lines: Vec<String> = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect();
    (all_lines, None)
}

pub fn build_quote_card_html(text: &str) -> String {
    let (main_lines, trailer) = split_quote_card_lines(text);
    let max_line_chars = main_lines.iter().map(|l| l.chars().count()).max().unwrap_or(20);
    // Scale font down gently for longer lines so 1080x1080 avoids clipping.
    let font_px = if max_line_chars > 42 || main_lines.len() > 6 {
        42
    } else if max_line_chars > 30 || main_lines.len() > 4 {
        48
    } else {
        56
    };
    let lines_html: String = main_lines
        .iter()
        .map(|l| format!("<div class=\"line\">{}</div>", html_escape::encode_text(l)))
        .collect::<Vec<_>>()
        .join("\n        ");
    let trailer_html = match trailer {
        Some(t) => format!(
            "\n        <div class=\"trailer\">{}</div>",
            html_escape::encode_text(&t)
        ),
        None => String::new(),
    };
    format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  html, body {{
    width: 1080px; height: 1080px; overflow: hidden;
    background: #faf5e8;
    font-family: 'Siddhanta', 'Adishila SanVedic', 'Noto Serif Devanagari', 'Tiro Devanagari Sanskrit', serif;
  }}
  .outer {{
    width: 1080px; height: 1080px; padding: 36px;
    display: flex; align-items: stretch; justify-content: stretch;
  }}
  .border1 {{
    flex: 1; border: 3px solid #a88048; padding: 11px;
    display: flex; align-items: stretch; justify-content: stretch;
  }}
  .border2 {{
    flex: 1; border: 1px solid #d2b482; padding: 48px 56px;
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    text-align: center;
  }}
  .line {{
    font-size: {font_px}px; line-height: 1.75; color: #2a1c10;
    white-space: pre-wrap;
  }}
  .trailer {{
    margin-top: 40px; font-size: 40px; line-height: 1.5; color: #84441c;
    white-space: pre-wrap;
  }}
</style>
</head>
<body>
  <div class="outer">
    <div class="border1">
      <div class="border2">
        {lines_html}{trailer_html}
      </div>
    </div>
  </div>
</body>
</html>"#
    )
}

/// Render a 1080x1080 parchment quote-card PNG for `text` via Chrome CDP
/// (using Chrome's HarfBuzz shaping for Vedic Devanāgarī accents).
pub fn render_quote_card_png(
    cdp_url: &str,
    text: &str,
    out_path: &Path,
) -> Result<PathBuf, String> {
    ensure_chrome_agent(cdp_url)?;
    let html = build_quote_card_html(text);
    let target = open_target(cdp_url, "about:blank")?;
    let tab_id = target.id.clone();
    let res = (|| -> Result<PathBuf, String> {
        let mut cdp = CdpSession::connect(&target.web_socket_debugger_url)?;
        cdp.call("Page.enable", json!({}))?;
        cdp.call("Runtime.enable", json!({}))?;
        cdp.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": 1080,
                "height": 1080,
                "deviceScaleFactor": 1,
                "mobile": false
            }),
        )?;
        let tree = cdp.call("Page.getFrameTree", json!({}))?;
        let frame_id = tree
            .pointer("/frameTree/frame/id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing main frame id from Page.getFrameTree".to_string())?
            .to_string();
        cdp.call(
            "Page.setDocumentContent",
            json!({ "frameId": frame_id, "html": html }),
        )?;
        let _ = cdp.eval_js("document.fonts.ready.then(() => true)", true);
        thread::sleep(Duration::from_millis(400));
        cdp.capture_screenshot(out_path)?;
        fs::canonicalize(out_path).map_err(|e| format!("canonicalize {}: {e}", out_path.display()))
    })();
    let _ = close_target(cdp_url, &tab_id);
    res
}

const IG_POST_ICON_RECT_JS: &str = r#"(() => {
  const g = document.querySelector('svg[aria-label="Post"]');
  const a = g ? (g.closest('a, [role="button"], button') || g) : null;
  if (!a) return "";
  const r = a.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return "";
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

const IG_POST_SUBMENU_RECT_JS: &str = r#"(() => {
  const el = Array.from(document.querySelectorAll('a, div[role="button"], button, span'))
    .find(e => (e.innerText || '').trim() === 'Post'
      && e.getBoundingClientRect().width > 0
      && e.getBoundingClientRect().left < 300);
  if (!el) return "";
  const r = el.getBoundingClientRect();
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

const IG_NEXT_RECT_JS: &str = r#"(() => {
  const btns = Array.from(document.querySelectorAll('div[role="button"], button'))
    .filter(e => (e.innerText || '').trim() === 'Next' && e.getBoundingClientRect().width > 0);
  if (!btns.length) return "";
  const b = btns[btns.length - 1];
  const r = b.getBoundingClientRect();
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

const IG_CAPTION_RECT_JS: &str = r#"(() => {
  const eds = Array.from(document.querySelectorAll('div[role="textbox"][contenteditable="true"], textarea'))
    .filter(e => e.getBoundingClientRect().width > 0);
  if (!eds.length) return "";
  const e = eds[0];
  e.focus();
  const r = e.getBoundingClientRect();
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

const IG_CAPTION_VALUE_JS: &str = r#"(() => {
  const eds = Array.from(document.querySelectorAll('div[role="textbox"][contenteditable="true"], textarea'))
    .filter(e => e.getBoundingClientRect().width > 0);
  if (!eds.length) return "";
  const e = eds[0];
  return e.tagName === 'TEXTAREA' ? (e.value || '') : (e.innerText || '');
})()"#;

const IG_SHARE_CANDS_JS: &str = r#"JSON.stringify(Array.from(document.querySelectorAll('div[role="button"], button'))
  .filter(e => (e.innerText || '').trim() === 'Share' && e.getBoundingClientRect().width > 0)
  .map(b => { const r = b.getBoundingClientRect(); return {x: r.left + r.width / 2, y: r.top + r.height / 2}; }))"#;

fn wait_for_ig_ready(cdp: &mut CdpSession, acct: &str) -> Result<String, String> {
    let acct_sel_json = serde_json::to_string(&format!(r#"a[href="/{acct}/"]"#))
        .unwrap_or_else(|_| "\"a\"".into());
    let mut last_err = String::new();
    for _ in 0..15 {
        let js = format!(
            r#"JSON.stringify({{
              url: location.href,
              ready: document.readyState,
              has_login: location.href.includes('accounts/login') || !!document.querySelector('input[name="username"]'),
              has_acct: !!document.querySelector({acct_sel_json}),
              has_post_icon: !!document.querySelector('svg[aria-label="Post"]')
            }})"#
        );
        match cdp.eval_js(&js, false) {
            Ok(v) => {
                let obj: Value =
                    serde_json::from_str(v.as_str().unwrap_or("{}")).unwrap_or_default();
                let cur = obj.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if obj.get("has_login").and_then(|x| x.as_bool()) == Some(true) {
                    return Err(format!(
                        "Not logged into instagram.com as @{acct} (landed on {cur}). Run `~/.local/bin/chrome-agent --headed https://www.instagram.com/accounts/login/` first, then switch back to `--headless`."
                    ));
                }
                if obj.get("has_acct").and_then(|x| x.as_bool()) == Some(true)
                    && obj.get("has_post_icon").and_then(|x| x.as_bool()) == Some(true)
                {
                    return Ok(cur);
                }
            }
            Err(e) => last_err = e,
        }
        thread::sleep(Duration::from_secs(2));
    }
    Err(format!(
        "Timed out waiting for Instagram logged-in UI (@{acct} + Post icon); verify login in `chrome-agent`{}",
        if last_err.is_empty() {
            String::new()
        } else {
            format!(" (last eval error: {last_err})")
        }
    ))
}

/// Post an image (or auto-rendered quote card of `caption`) to Instagram via
/// `chrome-agent` Web UI (`@vishvaasah` on `9222` by default). With `dry_run`,
/// verifies login + Post icon (and renders the quote card if `image_path` is
/// `None`) without opening the share flow or uploading anything.
pub fn post_instagram_web(
    account: &str,
    cdp_url_opt: Option<&str>,
    caption: &str,
    image_path: Option<&Path>,
    dry_run: bool,
) -> Result<InstagramPostReport, String> {
    let acct = account.trim().trim_start_matches('@').to_string();
    let caption = validate_instagram_caption(caption)?;
    let caption_chars = caption.chars().count();
    let cdp_url = cdp_url_opt.unwrap_or(DEFAULT_CDP_URL).to_string();
    ensure_chrome_agent(&cdp_url)?;

    let (abs_img, generated_card) = match image_path {
        Some(p) => {
            if !p.is_file() {
                return Err(format!("Instagram image file not found: {}", p.display()));
            }
            let abs = fs::canonicalize(p)
                .map_err(|e| format!("canonicalize {}: {e}", p.display()))?;
            (abs, false)
        }
        None => {
            let out = PathBuf::from("/tmp/opencode/instagram_quote_card.png");
            let abs = render_quote_card_png(&cdp_url, &caption, &out)?;
            (abs, true)
        }
    };
    let abs_img_str = abs_img.to_string_lossy().to_string();

    let target = open_target(&cdp_url, "about:blank")?;
    let tab_id = target.id.clone();
    let res = (|| -> Result<InstagramPostReport, String> {
        let mut cdp = CdpSession::connect(&target.web_socket_debugger_url)?;
        cdp.call("Page.enable", json!({}))?;
        cdp.call("DOM.enable", json!({}))?;
        cdp.call("Runtime.enable", json!({}))?;
        cdp.call("Page.navigate", json!({ "url": "https://www.instagram.com/" }))?;
        wait_for_ig_ready(&mut cdp, &acct)?;

        if dry_run {
            return Ok(InstagramPostReport {
                account: acct.clone(),
                cdp_url: cdp_url.clone(),
                image_path: abs_img_str.clone(),
                generated_card,
                dry_run: true,
                posted: false,
                post_url: String::new(),
                caption_chars,
            });
        }

        // Dismiss any blocking modal (e.g. "Turn on Notifications" -> "Not Now")
        // that sits over the left rail before clicking the Post icon.
        let dismiss_js = r#"(() => {
          const dlg = document.querySelector('[role="dialog"]');
          if (!dlg) return false;
          const btn = Array.from(dlg.querySelectorAll('button, div[role="button"]'))
            .find(b => /^(Not Now|Cancel|Dismiss)$/i.test((b.innerText || '').trim()));
          if (!btn) return false;
          btn.click();
          return true;
        })()"#;
        if cdp.eval_js(dismiss_js, false).ok().and_then(|v| v.as_bool()) == Some(true) {
            thread::sleep(Duration::from_secs(2));
        }

        let post_btn = eval_rect_center(&mut cdp, IG_POST_ICON_RECT_JS)?
            .ok_or_else(|| "Instagram left-rail Post icon not found".to_string())?;
        cdp.click_xy(post_btn.0, post_btn.1)?;
        thread::sleep(Duration::from_secs(3));

        // Only click the "Post" submenu item if the file-upload modal hasn't already opened
        // (newer IG Web opens "Create new post" directly on clicking the left-rail Post icon).
        let mut has_file_input = cdp
            .eval_js("document.querySelectorAll('input[type=\"file\"]').length > 0", false)
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !has_file_input {
            if let Some(sub) = eval_rect_center(&mut cdp, IG_POST_SUBMENU_RECT_JS)? {
                cdp.click_xy(sub.0, sub.1)?;
                thread::sleep(Duration::from_secs(3));
            }
            has_file_input = cdp
                .eval_js("document.querySelectorAll('input[type=\"file\"]').length > 0", false)
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        }
        if !has_file_input {
            // Fallback: direct DOM click on the Post anchor in case a transparent backdrop intercepted click_xy.
            let _ = cdp.eval_js(
                r#"(() => { const g = document.querySelector('svg[aria-label="Post"]'); const a = g ? (g.closest('a, [role="button"], button') || g) : null; if (a) a.click(); })()"#,
                false,
            );
            thread::sleep(Duration::from_secs(3));
        }

        let mut file_node = None;
        for _ in 0..5 {
            let doc = cdp.call("DOM.getDocument", json!({"depth": -1, "pierce": true}))?;
            if let Some(root_id) = doc.pointer("/root/nodeId").and_then(|v| v.as_i64()) {
                let q = cdp.call(
                    "DOM.querySelectorAll",
                    json!({"nodeId": root_id, "selector": "input[type=\"file\"]"}),
                )?;
                let node_ids = q
                    .get("nodeIds")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                if let Some(id) = node_ids.last().and_then(|v| v.as_i64()) {
                    file_node = Some(id);
                    break;
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
        let file_node = file_node
            .ok_or_else(|| "Instagram file upload <input type=file> not found".to_string())?;
        cdp.call(
            "DOM.setFileInputFiles",
            json!({"nodeId": file_node, "files": [abs_img_str.as_str()]}),
        )?;
        thread::sleep(Duration::from_secs(4));

        // Crop -> Filters -> Details/Caption
        for step in 0..2 {
            let mut nxt = None;
            for _ in 0..5 {
                nxt = eval_rect_center(&mut cdp, IG_NEXT_RECT_JS)?;
                if nxt.is_some() {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
            let nxt = nxt.ok_or_else(|| {
                format!("Instagram 'Next' button not found at create step {step}")
            })?;
            cdp.click_xy(nxt.0, nxt.1)?;
            thread::sleep(Duration::from_secs(3));
        }

        let cap = eval_rect_center(&mut cdp, IG_CAPTION_RECT_JS)?
            .ok_or_else(|| "Instagram caption editor not found".to_string())?;
        cdp.click_xy(cap.0, cap.1)?;
        cdp.insert_text(&caption)?;
        thread::sleep(Duration::from_millis(1500));
        let val = cdp.eval_js(IG_CAPTION_VALUE_JS, false)?;
        let val_s = val.as_str().unwrap_or("");
        if !texts_match_after_normalize(val_s, &caption) {
            return Err(format!(
                "Instagram caption mismatch after insert (got {} chars, want {caption_chars}); not sharing",
                val_s.chars().count()
            ));
        }

        let share_val = cdp.eval_js(IG_SHARE_CANDS_JS, false)?;
        let shares: Vec<Value> =
            serde_json::from_str(share_val.as_str().unwrap_or("[]")).unwrap_or_default();
        if shares.len() != 1 {
            return Err(format!(
                "Expected exactly 1 visible Instagram Share button, found {}; not sharing",
                shares.len()
            ));
        }
        let sx = shares[0].get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let sy = shares[0].get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
        cdp.click_xy(sx, sy)?;

        let mut shared = false;
        for i in 0..15 {
            thread::sleep(Duration::from_secs(3));
            let st = cdp
                .eval_js(
                    r#"JSON.stringify({
                      confirmed: /Your post has been shared|Post shared/i.test(document.body ? document.body.innerText : ''),
                      modal: !!Array.from(document.querySelectorAll('div[role="dialog"]')).find(d => /(Create new post|Sharing)/.test(d.innerText || ''))
                    })"#,
                    false,
                )
                .unwrap_or(Value::Null);
            let obj: Value =
                serde_json::from_str(st.as_str().unwrap_or("{}")).unwrap_or_default();
            if obj.get("confirmed").and_then(|x| x.as_bool()) == Some(true)
                || (i >= 2 && obj.get("modal").and_then(|x| x.as_bool()) == Some(false))
            {
                shared = true;
                break;
            }
        }
        if !shared {
            return Err(
                "Clicked Share on Instagram but did not see confirmation or modal close within 45s; check profile manually before reposting"
                    .to_string(),
            );
        }

        let prof_url = format!("https://www.instagram.com/{acct}/");
        cdp.call("Page.navigate", json!({ "url": prof_url }))?;
        thread::sleep(Duration::from_secs(6));
        let post_url = cdp
            .eval_js(
                r#"(() => {
                  const a = document.querySelector('a[href*="/p/"]');
                  return a ? a.href : '';
                })()"#,
                false,
            )
            .ok()
            .and_then(|v| v.as_str().map(ToString::to_string))
            .unwrap_or_default();

        Ok(InstagramPostReport {
            account: acct.clone(),
            cdp_url: cdp_url.clone(),
            image_path: abs_img_str,
            generated_card,
            dry_run: false,
            posted: true,
            post_url,
            caption_chars,
        })
    })();
    let _ = close_target(&cdp_url, &tab_id);
    res
}

pub fn format_instagram_post_report(r: &InstagramPostReport) -> String {
    let mut out = format!(
        "Instagram @{} via {} | image={} (generated={}) | dry_run={} posted={} chars={}\n",
        r.account, r.cdp_url, r.image_path, r.generated_card, r.dry_run, r.posted, r.caption_chars
    );
    if r.posted && !r.post_url.is_empty() {
        out.push_str(&format!("post_url: {}\n", r.post_url));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_instagram_caption() {
        assert_eq!(validate_instagram_caption("hi\n\n").unwrap(), "hi");
        assert_eq!(
            validate_instagram_caption(&"a".repeat(2200))
                .unwrap()
                .chars()
                .count(),
            2200
        );
        assert!(validate_instagram_caption(&"a".repeat(2201)).is_err());
        assert!(validate_instagram_caption("  \n").is_err());
    }

    #[test]
    fn test_split_and_build_quote_card_html() {
        let txt = "ना᳓म नामैव᳓ ना᳓म मे ।\nन᳓पुँसकं पु᳓माँस्त्र्य᳙स्मि ।\n\nइत्य् अद्भुता ऋक्";
        let (main, tr) = split_quote_card_lines(txt);
        assert_eq!(main.len(), 2);
        assert_eq!(tr.as_deref(), Some("इत्य् अद्भुता ऋक्"));
        let html = build_quote_card_html("a < b & c");
        assert!(html.contains("a &lt; b &amp; c"));
        assert!(!html.contains("class=\"trailer\""));
        let html2 = build_quote_card_html(txt);
        assert!(html2.contains("class=\"trailer\">इत्य् अद्भुता ऋक्</div>"));
    }
}
