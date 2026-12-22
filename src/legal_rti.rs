//! Pure-Rust Tamil Nadu RTI Online (`https://rtionline.tn.gov.in/`) status checker.
//!
//! Uses `colab_cdp` (`chrome-agent` over CDP WebSocket) to load `view_status.php`
//! (Unified Application Status) or `status.php` (single registration check),
//! solves the 6-character CAPTCHA via Gemini Vision (or an explicit `--captcha`),
//! reads the 1-minute OTP from the signed-in Gmail tab in `chrome-agent` (or `--otp`),
//! and returns structured status tables.

use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use crate::colab_cdp::{
    close_target, ensure_chrome_agent, open_target, CdpSession, DEFAULT_CDP_URL,
};
use crate::llm::backend::{LlmBackend, LlmPart};
use crate::llm::gemini::GeminiBackend;

const TN_VIEW_STATUS_URL: &str = "https://rtionline.tn.gov.in/request/view_status.php?lan=E";
const TN_SINGLE_STATUS_URL: &str = "https://rtionline.tn.gov.in/request/status.php?lan=E&new=MQ==";
const GMAIL_RTI_SEARCH_URL: &str =
    "https://mail.google.com/mail/u/0/#search/from%3Artionline+OR+RTIONLINE";
pub const DEFAULT_CAPTCHA_MODEL: &str = "gemini-3.5-flash-lite";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TnRtiEntry {
    pub reg_no: String,
    pub applicant_name: String,
    pub public_authority: String,
    pub filed_on: String,
    pub disposal_date: String,
    pub status: String,
    pub extra_details: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rti_request_no: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TnRtiSummary {
    pub email: String,
    pub status_as_of: String,
    pub requests: Vec<TnRtiEntry>,
    pub appeals: Vec<TnRtiEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TnRtiSingleStatus {
    pub reg_no: String,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct TnRtiOptions {
    pub email: String,
    pub mobile: Option<String>,
    pub reg_no: Option<String>,
    pub cdp_url: String,
    pub model: String,
    pub api_key_path: String,
    pub captcha: Option<String>,
    pub otp: Option<String>,
    pub otp_timeout_secs: u64,
}

impl Default for TnRtiOptions {
    fn default() -> Self {
        Self {
            email: String::new(),
            mobile: None,
            reg_no: None,
            cdp_url: DEFAULT_CDP_URL.to_string(),
            model: DEFAULT_CAPTCHA_MODEL.to_string(),
            api_key_path: "gemini.vv".to_string(),
            captcha: None,
            otp: None,
            otp_timeout_secs: 45,
        }
    }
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

fn collapse_ws(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
        .replace_all(s.trim(), " ")
        .to_string()
}

/// Extract a 6-digit OTP even when immediately followed by `OTP` (e.g. `is 216542OTP will`).
pub fn extract_six_digit_otp(text: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?:^|\D)(\d{6})(?:\D|$)").unwrap());
    re.captures(text).map(|c| c[1].to_string())
}

fn cell_text_with_breaks(el: scraper::ElementRef) -> String {
    collapse_ws(&el.text().collect::<Vec<_>>().join(" "))
}

/// Parse the expanded RTI Requests and First Appeals tables from `status_summary.php` HTML.
pub fn parse_summary_tables(email: &str, html: &str) -> Result<TnRtiSummary, String> {
    let doc = Html::parse_document(html);
    let body_text = collapse_ws(&doc.root_element().text().collect::<Vec<_>>().join(" "));
    let status_as_of = Regex::new(r"Status as of\s+([0-9]{1,2}\s+[A-Za-z]+\s+[0-9]{4})")
        .unwrap()
        .captures(&body_text)
        .map(|c| c[1].to_string())
        .unwrap_or_default();

    let table_sel = Selector::parse("table").unwrap();
    let thead_th_sel = Selector::parse("thead th").unwrap();
    let tr_sel = Selector::parse("tbody tr").unwrap();
    let td_sel = Selector::parse("td").unwrap();

    let mut requests = Vec::new();
    let mut appeals = Vec::new();

    for table in doc.select(&table_sel) {
        let headers: Vec<String> = table
            .select(&thead_th_sel)
            .map(|th| cell_text_with_breaks(th).to_lowercase())
            .collect();
        if headers.is_empty() {
            continue;
        }
        let is_appeal = headers.iter().any(|h| h.contains("appeal no"));
        let is_request = headers.iter().any(|h| h.contains("request no"));
        if !is_appeal && !is_request {
            continue;
        }

        for tr in table.select(&tr_sel) {
            let cells: Vec<String> = tr.select(&td_sel).map(cell_text_with_breaks).collect();
            if cells.len() < 6 {
                continue;
            }
            if is_appeal && cells.len() >= 8 {
                let (status, extra) = split_status_and_details(&cells[7]);
                appeals.push(TnRtiEntry {
                    reg_no: cells[1].clone(),
                    applicant_name: cells[2].clone(),
                    public_authority: cells[3].clone(),
                    rti_request_no: Some(cells[4].clone()),
                    filed_on: cells[5].clone(),
                    disposal_date: cells[6].clone(),
                    status,
                    extra_details: extra,
                });
            } else if is_request && cells.len() >= 7 {
                let (status, extra) = split_status_and_details(&cells[6]);
                requests.push(TnRtiEntry {
                    reg_no: cells[1].clone(),
                    applicant_name: cells[2].clone(),
                    public_authority: cells[3].clone(),
                    rti_request_no: None,
                    filed_on: cells[4].clone(),
                    disposal_date: cells[5].clone(),
                    status,
                    extra_details: extra,
                });
            }
        }
    }

    Ok(TnRtiSummary {
        email: email.to_string(),
        status_as_of,
        requests,
        appeals,
    })
}

fn split_status_and_details(raw: &str) -> (String, String) {
    for marker in ["Nodal Details", "Action Details"] {
        if let Some(idx) = raw.find(marker) {
            let st = raw[..idx].trim().to_string();
            let ex = raw[idx..].trim().to_string();
            return (st, ex);
        }
    }
    (raw.trim().to_string(), String::new())
}

/// Parse the result table from `status.php` for a single registration number.
pub fn parse_single_status_html(reg_no: &str, html: &str) -> Result<TnRtiSingleStatus, String> {
    let doc = Html::parse_document(html);
    let tr_sel = Selector::parse("table tr").unwrap();
    let cell_sel = Selector::parse("th, td").unwrap();
    let mut fields = Vec::new();
    for tr in doc.select(&tr_sel) {
        let cells: Vec<String> = tr.select(&cell_sel).map(cell_text_with_breaks).collect();
        if cells.len() >= 2 && !cells[0].is_empty() {
            fields.push((cells[0].clone(), cells[1..].join(" | ")));
        }
    }
    if fields.is_empty() {
        let body = collapse_ws(&doc.root_element().text().collect::<Vec<_>>().join(" "));
        if body.is_empty() {
            return Err(format!("Empty status page for {reg_no}"));
        }
        fields.push(("raw".to_string(), body));
    }
    Ok(TnRtiSingleStatus {
        reg_no: reg_no.to_string(),
        fields,
    })
}

fn navigate_and_wait(sess: &mut CdpSession, url: &str, wait_ms: u64) -> Result<(), String> {
    let _ = sess.call("Page.enable", json!({}));
    sess.call("Page.navigate", json!({ "url": url }))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if let Ok(Value::String(st)) = sess.eval_js("document.readyState", false) {
            if st == "complete" || st == "interactive" {
                break;
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
    thread::sleep(Duration::from_millis(wait_ms));
    Ok(())
}

fn capture_captcha_b64(sess: &mut CdpSession) -> Result<String, String> {
    let js = r#"(() => {
        const img = document.getElementById('captcha_cd');
        if (!img || !img.complete || img.naturalWidth === 0) return '';
        const c = document.createElement('canvas');
        c.width = img.naturalWidth;
        c.height = img.naturalHeight;
        c.getContext('2d').drawImage(img, 0, 0);
        return c.toDataURL('image/png');
    })()"#;
    let val = sess.eval_js(js, false)?;
    let data_url = val
        .as_str()
        .ok_or_else(|| "Captcha canvas returned non-string".to_string())?;
    let b64 = data_url
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(data_url);
    if b64.is_empty() {
        return Err("Captcha image #captcha_cd not loaded".to_string());
    }
    Ok(b64.to_string())
}

fn solve_captcha_with_gemini(
    b64_png: &str,
    model: &str,
    api_key_path: &str,
) -> Result<String, String> {
    let backend = GeminiBackend::new(Some(api_key_path), Some(model), None);
    let mut chat = backend
        .new_chat("", Some(model))
        .map_err(|e| format!("Gemini init failed: {e}"))?;
    let reply = chat
        .send_parts(&[
            LlmPart::InlineBase64 {
                media_type: "image/png".to_string(),
                data: b64_png.to_string(),
            },
            LlmPart::Text(
                "Read the 6-character uppercase alphanumeric CAPTCHA code in this image. Return ONLY the 6 characters with no spaces or punctuation."
                    .to_string(),
            ),
        ])
        .map_err(|e| format!("Gemini captcha read failed: {e}"))?;
    let code: String = reply
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    if code.len() < 4 {
        return Err(format!("Unexpected captcha decode result: {reply:?}"));
    }
    Ok(code)
}

fn top_gmail_row(mail_sess: &mut CdpSession) -> String {
    let js = r#"(() => {
        const rows = Array.from(document.querySelectorAll('tr.zA')).filter(r => r.offsetParent !== null);
        return rows.length ? rows[0].innerText : '';
    })()"#;
    mail_sess
        .eval_js(js, false)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_default()
}

fn wait_for_gmail_top_row(mail_sess: &mut CdpSession, max_wait_ms: u64) -> String {
    let deadline = Instant::now() + Duration::from_millis(max_wait_ms);
    while Instant::now() < deadline {
        if let Ok(Value::String(st)) = mail_sess.eval_js("document.readyState", false) {
            if st == "complete" {
                let row = top_gmail_row(mail_sess);
                if !row.is_empty() {
                    return row;
                }
            }
        }
        thread::sleep(Duration::from_millis(400));
    }
    top_gmail_row(mail_sess)
}

fn poll_gmail_for_otp(
    mail_sess: &mut CdpSession,
    prev_top: &str,
    timeout_secs: u64,
) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        let _ = mail_sess.call("Page.reload", json!({}));
        thread::sleep(Duration::from_millis(1500));
        let cur = wait_for_gmail_top_row(mail_sess, 8000);
        if !cur.is_empty()
            && cur != prev_top
            && (cur.contains("OTP") || cur.contains("One Time Password"))
        {
            if let Some(otp) = extract_six_digit_otp(&cur) {
                return Ok(otp);
            }
        }
        thread::sleep(Duration::from_millis(1200));
    }
    Err(format!(
        "Timed out waiting {timeout_secs}s for RTIONLINE OTP email in Gmail"
    ))
}

/// Check Unified Application Status (`view_status.php` -> `status_summary.php`) in pure Rust via CDP.
pub fn check_tn_rti_unified(opts: &TnRtiOptions) -> Result<TnRtiSummary, String> {
    if opts.email.trim().is_empty() {
        return Err("--email is required".to_string());
    }
    ensure_chrome_agent(&opts.cdp_url)?;
    let mut guard = TargetGuard::new(&opts.cdp_url);

    let mut mail_sess_opt = None;
    let mut prev_top = String::new();
    if opts.otp.is_none() {
        let t_mail = open_target(&opts.cdp_url, "about:blank")?;
        guard.track(t_mail.id.clone());
        let mut ms = CdpSession::connect(&t_mail.web_socket_debugger_url)?;
        navigate_and_wait(&mut ms, GMAIL_RTI_SEARCH_URL, 1500)?;
        prev_top = wait_for_gmail_top_row(&mut ms, 10000);
        mail_sess_opt = Some(ms);
    }

    let t_rti = open_target(&opts.cdp_url, "about:blank")?;
    guard.track(t_rti.id.clone());
    let mut rti = CdpSession::connect(&t_rti.web_socket_debugger_url)?;
    navigate_and_wait(&mut rti, TN_VIEW_STATUS_URL, 2000)?;

    let captcha_code = match &opts.captcha {
        Some(c) if !c.trim().is_empty() => c.trim().to_uppercase(),
        _ => {
            let b64 = capture_captcha_b64(&mut rti)?;
            solve_captcha_with_gemini(&b64, &opts.model, &opts.api_key_path)?
        }
    };

    let email_json = serde_json::to_string(opts.email.trim()).unwrap();
    let mobile_json = serde_json::to_string(opts.mobile.as_deref().unwrap_or("")).unwrap();
    let cap_json = serde_json::to_string(&captcha_code).unwrap();
    let submit_js = format!(
        r#"(() => {{
            const e = document.getElementById('email');
            const m = document.getElementById('mobile');
            const c = document.getElementById('captchaInput');
            const b = document.getElementById('submitBtn');
            if (!e || !c || !b) return 'MISSING_FIELDS';
            e.value = {email_json};
            if (m && {mobile_json}) m.value = {mobile_json};
            c.value = {cap_json};
            b.click();
            return 'CLICKED';
        }})()"#
    );
    let click_res = rti.eval_js(&submit_js, false)?;
    if click_res.as_str() != Some("CLICKED") {
        return Err(format!("Failed submitting view_status form: {click_res}"));
    }

    // Wait for .otp-box to become visible (check for error banner if captcha failed)
    let mut otp_ready = false;
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(500));
        let st = rti.eval_js(
            "(() => { const p = document.getElementById('otpPanel'); return p && p.classList.contains('show') ? 'SHOW' : (document.body.innerText.includes('Invalid Captcha') ? 'BAD_CAPTCHA' : 'WAIT'); })()",
            false,
        )?;
        match st.as_str() {
            Some("SHOW") => {
                otp_ready = true;
                break;
            }
            Some("BAD_CAPTCHA") => {
                return Err(format!("Portal rejected CAPTCHA decode ({captcha_code})"));
            }
            _ => {}
        }
    }
    if !otp_ready {
        return Err("OTP panel did not appear after submitting view_status.php".to_string());
    }

    let otp = match &opts.otp {
        Some(o) if !o.trim().is_empty() => o.trim().to_string(),
        _ => {
            let ms = mail_sess_opt.as_mut().unwrap();
            poll_gmail_for_otp(ms, &prev_top, opts.otp_timeout_secs)?
        }
    };

    let otp_json = serde_json::to_string(&otp).unwrap();
    let verify_js = format!(
        r#"(() => {{
            const boxes = document.querySelectorAll('.otp-box');
            const code = {otp_json};
            if (boxes.length < 6) return 'NO_BOXES';
            for (let i = 0; i < 6; i++) {{
                boxes[i].value = code[i] || '';
                boxes[i].dispatchEvent(new Event('input', {{ bubbles: true }}));
            }}
            document.getElementById('verifyOtpBtn')?.click();
            return 'VERIFYING';
        }})()"#
    );
    let vres = rti.eval_js(&verify_js, false)?;
    if vres.as_str() != Some("VERIFYING") {
        return Err(format!("OTP entry failed: {vres}"));
    }

    // Wait for navigation to status_summary.php
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if let Ok(Value::String(url)) = rti.eval_js("location.href", false) {
            if url.contains("status_summary.php") {
                break;
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
    thread::sleep(Duration::from_millis(2000));

    // Click both "View all" buttons to expand RTI Requests and First Appeals tables
    let _ = rti.eval_js(
        r#"(() => {
            const btns = Array.from(document.querySelectorAll('a, button')).filter(el => el.textContent.includes('View all'));
            if (btns[0]) btns[0].click();
            return btns.length;
        })()"#,
        false,
    );
    thread::sleep(Duration::from_millis(1800));
    let _ = rti.eval_js(
        r#"(() => {
            const btns = Array.from(document.querySelectorAll('a, button')).filter(el => el.textContent.includes('View all'));
            if (btns[1]) btns[1].click();
            return btns.length;
        })()"#,
        false,
    );
    thread::sleep(Duration::from_millis(1800));

    let html_val = rti.eval_js(
        "document.querySelector('main')?.outerHTML || document.body.outerHTML",
        false,
    )?;
    let html = html_val
        .as_str()
        .ok_or_else(|| "Missing status_summary HTML".to_string())?;
    parse_summary_tables(&opts.email, html)
}

/// Check single registration status (`status.php`) in pure Rust via CDP.
pub fn check_tn_rti_single(opts: &TnRtiOptions) -> Result<TnRtiSingleStatus, String> {
    let reg_no = opts
        .reg_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "--reg-no is required".to_string())?;
    if opts.email.trim().is_empty() {
        return Err("--email is required".to_string());
    }
    ensure_chrome_agent(&opts.cdp_url)?;
    let mut guard = TargetGuard::new(&opts.cdp_url);

    let mut mail_sess_opt = None;
    let mut prev_top = String::new();
    if opts.otp.is_none() {
        let t_mail = open_target(&opts.cdp_url, "about:blank")?;
        guard.track(t_mail.id.clone());
        let mut ms = CdpSession::connect(&t_mail.web_socket_debugger_url)?;
        navigate_and_wait(&mut ms, GMAIL_RTI_SEARCH_URL, 1500)?;
        prev_top = wait_for_gmail_top_row(&mut ms, 10000);
        mail_sess_opt = Some(ms);
    }

    let t_rti = open_target(&opts.cdp_url, "about:blank")?;
    guard.track(t_rti.id.clone());
    let mut rti = CdpSession::connect(&t_rti.web_socket_debugger_url)?;
    navigate_and_wait(&mut rti, TN_SINGLE_STATUS_URL, 2000)?;

    let captcha_code = match &opts.captcha {
        Some(c) if !c.trim().is_empty() => c.trim().to_uppercase(),
        _ => {
            let b64 = capture_captcha_b64(&mut rti)?;
            solve_captcha_with_gemini(&b64, &opts.model, &opts.api_key_path)?
        }
    };

    let reg_json = serde_json::to_string(reg_no).unwrap();
    let email_json = serde_json::to_string(opts.email.trim()).unwrap();
    let cap_json = serde_json::to_string(&captcha_code).unwrap();
    let submit_js = format!(
        r#"(() => {{
            const r = document.getElementById('registration_no');
            const e = document.getElementById('Email');
            const c = document.getElementById('captcha');
            const b = document.getElementById('Status');
            if (!r || !e || !c || !b) return 'MISSING_FIELDS';
            r.value = {reg_json};
            e.value = {email_json};
            c.value = {cap_json};
            b.click();
            return 'CLICKED';
        }})()"#
    );
    let click_res = rti.eval_js(&submit_js, false)?;
    if click_res.as_str() != Some("CLICKED") {
        return Err(format!("Failed submitting status.php form: {click_res}"));
    }
    thread::sleep(Duration::from_millis(2500));

    let otp_count = rti
        .eval_js("document.querySelectorAll('.form-control.otpinp').length", false)?
        .as_u64()
        .unwrap_or(0);
    if otp_count < 6 {
        let msg = rti
            .eval_js("document.querySelector('main')?.innerText || ''", false)?
            .as_str()
            .unwrap_or("")
            .to_string();
        return Err(format!("OTP screen did not appear on status.php: {msg}"));
    }

    let otp = match &opts.otp {
        Some(o) if !o.trim().is_empty() => o.trim().to_string(),
        _ => {
            let ms = mail_sess_opt.as_mut().unwrap();
            poll_gmail_for_otp(ms, &prev_top, opts.otp_timeout_secs)?
        }
    };

    let otp_json = serde_json::to_string(&otp).unwrap();
    let enter_otp_js = format!(
        r#"(() => {{
            const boxes = document.querySelectorAll('.form-control.otpinp');
            const code = {otp_json};
            for (let i = 0; i < 6; i++) {{
                boxes[i].disabled = false;
                boxes[i].value = code[i] || '';
                boxes[i].dispatchEvent(new Event('keyup', {{ bubbles: true }}));
            }}
            const btn = document.getElementById('submit_btn');
            if (btn) {{
                btn.disabled = false;
                btn.style.pointerEvents = 'auto';
                btn.click();
            }}
            return 'SUBMITTED';
        }})()"#
    );
    let _ = rti.eval_js(&enter_otp_js, false)?;
    thread::sleep(Duration::from_millis(3000));

    let html_val = rti.eval_js(
        "document.querySelector('main')?.outerHTML || document.body.outerHTML",
        false,
    )?;
    let html = html_val
        .as_str()
        .ok_or_else(|| "Missing status.php result HTML".to_string())?;
    parse_single_status_html(reg_no, html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_six_digit_otp() {
        assert_eq!(
            extract_six_digit_otp("One Time Password(OTP) is 216542OTP will be valid"),
            Some("216542".to_string())
        );
        assert_eq!(
            extract_six_digit_otp("is 789485.OTP will be valid"),
            Some("789485".to_string())
        );
        assert_eq!(extract_six_digit_otp("no code here 12345"), None);
    }

    #[test]
    fn test_parse_summary_tables() {
        let html = r#"
        <main>
          <div>Status as of 22 Dec 2026</div>
          <table>
            <thead><tr>
              <th>Sl.no</th><th>Request No.</th><th>Applicant Name</th>
              <th>Public Authority</th><th>Filed On</th><th>Disposal Date</th><th>Status as on date</th>
            </tr></thead>
            <tbody>
              <tr>
                <td>1</td><td>HRACE/R/2026/60110</td><td>Vishvas V</td>
                <td>THE COMMISSIONER OF HRCE</td><td>15/06/2026</td><td>15/06/2026</td>
                <td>REQUEST TRANSFERRED TO OTHER PUBLIC AUTHORITY Action Details Reg-no: AEODK/R/2026/80002</td>
              </tr>
              <tr>
                <td>2</td><td>AEODK/R/2026/80002</td><td>Vishvas V</td>
                <td>AC EO OFFICE</td><td>15/06/2026</td><td></td>
                <td>RTI REQUEST RECEIVED Nodal Details Name: R. Rajalakshmi</td>
              </tr>
            </tbody>
          </table>
          <table>
            <thead><tr>
              <th>Sl.no</th><th>Appeal No.</th><th>Petitioner Name</th><th>Public Authority</th>
              <th>RTI Request no</th><th>Appealed On</th><th>Disposal Date</th><th>Status as on date</th>
            </tr></thead>
            <tbody>
              <tr>
                <td>1</td><td>AEODK/A/2026/60002</td><td>Vishvas V</td><td>AC EO OFFICE</td>
                <td>AEODK/R/2026/80002</td><td>22/12/2026</td><td></td><td>RTI REQUEST RECEIVED</td>
              </tr>
            </tbody>
          </table>
        </main>
        "#;
        let rep = parse_summary_tables("vishvas.vasuki@gmail.com", html).unwrap();
        assert_eq!(rep.status_as_of, "22 Dec 2026");
        assert_eq!(rep.requests.len(), 2);
        assert_eq!(rep.requests[0].reg_no, "HRACE/R/2026/60110");
        assert_eq!(rep.requests[0].status, "REQUEST TRANSFERRED TO OTHER PUBLIC AUTHORITY");
        assert!(rep.requests[0].extra_details.contains("AEODK/R/2026/80002"));
        assert_eq!(rep.appeals.len(), 1);
        assert_eq!(rep.appeals[0].reg_no, "AEODK/A/2026/60002");
        assert_eq!(rep.appeals[0].rti_request_no.as_deref(), Some("AEODK/R/2026/80002"));
    }

    #[test]
    fn test_parse_single_status_html() {
        let html = r#"<main><table>
          <tr><th>Registration Number</th><td>AEODK/R/2026/80002</td></tr>
          <tr><th>Status</th><td>RTI REQUEST RECEIVED</td></tr>
        </table></main>"#;
        let st = parse_single_status_html("AEODK/R/2026/80002", html).unwrap();
        assert_eq!(st.fields.len(), 2);
        assert_eq!(st.fields[1].1, "RTI REQUEST RECEIVED");
    }
}
