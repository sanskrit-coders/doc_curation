//! Pure-Rust Chrome DevTools Protocol (CDP) driver for unattended Colab execution
//! via the logged-in `chrome-agent` profile (`http://127.0.0.1:9222`).

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub const DEFAULT_CDP_URL: &str = "http://127.0.0.1:9222";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CdpTarget {
    pub id: String,
    #[serde(rename = "type", default)]
    pub target_type: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(rename = "webSocketDebuggerUrl", default)]
    pub web_socket_debugger_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColabCellState {
    pub code_index: usize,
    pub rb_text: String,
    pub running: bool,
    pub done: bool,
    pub err: bool,
    pub out: String,
}

#[derive(Debug, Clone)]
pub struct ColabRunOptions {
    pub notebook: String,
    pub cdp_url: String,
    pub cells: Option<String>,
    pub per_cell_timeout_s: u64,
    pub poll_interval_ms: u64,
    pub account_hint: Option<String>,
    pub skip_completed: bool,
    pub disconnect_runtime: bool,
    pub close_tab: bool,
    pub screenshot_on_error: Option<PathBuf>,
    /// Keep a browser-level CDP WebSocket open with `Browser.setDownloadBehavior(allow)`
    /// pointing at this directory for the entire run (prevents Chrome headless download drops).
    pub download_dir: Option<PathBuf>,
    /// Optional filename expected inside `download_dir` (e.g. `results.zip`).
    /// When set, waits until the file exists, has no `.crdownload` sibling, and stabilizes
    /// before disconnecting the runtime or closing the tab.
    pub wait_download_file: Option<String>,
    pub wait_download_timeout_s: u64,
}

impl Default for ColabRunOptions {
    fn default() -> Self {
        let dl_dir = PathBuf::from(crate::hugo_site::expanduser("~/Downloads"));
        Self {
            notebook: String::new(),
            cdp_url: DEFAULT_CDP_URL.to_string(),
            cells: None,
            per_cell_timeout_s: 1800,
            poll_interval_ms: 4000,
            account_hint: None,
            skip_completed: true,
            disconnect_runtime: true,
            close_tab: true,
            screenshot_on_error: Some(PathBuf::from("/tmp/opencode/colab_cdp_error.png")),
            download_dir: Some(dl_dir),
            wait_download_file: None,
            wait_download_timeout_s: 300,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromeAgentAccount {
    pub alias: String,
    pub port: u16,
    pub email: String,
    pub profile_dir: String,
}

impl ChromeAgentAccount {
    pub fn cdp_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColabRunResult {
    pub notebook_url: String,
    pub cells_run: Vec<usize>,
    pub cell_outputs: Vec<ColabCellState>,
    pub disconnected_runtime: bool,
    pub closed_tab: bool,
}

/// Normalize either a Drive notebook ID (`1L8on...`) or a full Colab URL.
pub fn normalize_colab_url(notebook: &str) -> String {
    let s = notebook.trim();
    if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("https://colab.research.google.com/drive/{s}")
    }
}

/// Parse 1-based cell selector like `"1,2,3"` or `"1-5"` against `total_cells`.
pub fn parse_cell_indices(spec: Option<&str>, total_cells: usize) -> Result<Vec<usize>, String> {
    if total_cells == 0 {
        return Err("No code cells found in notebook".to_string());
    }
    let Some(raw) = spec.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok((1..=total_cells).collect());
    };
    let mut out = Vec::new();
    for part in raw.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            let lo: usize = a.trim().parse().map_err(|_| format!("Invalid cell range: {p}"))?;
            let hi: usize = b.trim().parse().map_err(|_| format!("Invalid cell range: {p}"))?;
            if lo == 0 || hi < lo || hi > total_cells {
                return Err(format!("Cell range {p} out of 1..={total_cells}"));
            }
            out.extend(lo..=hi);
        } else {
            let idx: usize = p.parse().map_err(|_| format!("Invalid cell index: {p}"))?;
            if idx == 0 || idx > total_cells {
                return Err(format!("Cell index {idx} out of 1..={total_cells}"));
            }
            out.push(idx);
        }
    }
    if out.is_empty() {
        return Err("Empty cell selection".to_string());
    }
    Ok(out)
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())
}

pub fn cdp_is_listening(cdp_url: &str) -> bool {
    let base = cdp_url.trim_end_matches('/');
    let Ok(client) = http_client() else {
        return false;
    };
    client
        .get(format!("{base}/json/version"))
        .send()
        .is_ok_and(|r| r.status().is_success())
}

/// Ensure `chrome-agent` is reachable on `cdp_url`, launching `~/.local/bin/chrome-agent` if local.
pub fn ensure_chrome_agent(cdp_url: &str) -> Result<(), String> {
    if cdp_is_listening(cdp_url) {
        return Ok(());
    }
    if !cdp_url.contains("127.0.0.1") && !cdp_url.contains("localhost") {
        return Err(format!("Remote CDP endpoint not reachable: {cdp_url}"));
    }
    let launcher = crate::hugo_site::expanduser("~/.local/bin/chrome-agent");
    if !Path::new(&launcher).is_file() {
        return Err(format!("CDP not listening at {cdp_url} and missing {launcher}"));
    }
    let st = Command::new(&launcher)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Failed to start {launcher}: {e}"))?;
    if !st.success() {
        return Err(format!("{launcher} exited with {:?}", st.code()));
    }
    for _ in 0..20 {
        if cdp_is_listening(cdp_url) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(format!("Timed out waiting for CDP at {cdp_url}"))
}

pub fn list_targets(cdp_url: &str) -> Result<Vec<CdpTarget>, String> {
    let base = cdp_url.trim_end_matches('/');
    http_client()?
        .get(format!("{base}/json/list"))
        .send()
        .map_err(|e| format!("CDP /json/list failed: {e}"))?
        .json::<Vec<CdpTarget>>()
        .map_err(|e| format!("CDP /json/list parse failed: {e}"))
}

pub fn open_target(cdp_url: &str, url: &str) -> Result<CdpTarget, String> {
    let base = cdp_url.trim_end_matches('/');
    let enc = percent_encoding::utf8_percent_encode(url, percent_encoding::NON_ALPHANUMERIC);
    let endpoint = format!("{base}/json/new?{enc}");
    let client = http_client()?;
    let resp = client.put(&endpoint).send().map_err(|e| e.to_string())?;
    let resp = if resp.status().as_u16() == 405 {
        client.get(&endpoint).send().map_err(|e| e.to_string())?
    } else {
        resp
    };
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().unwrap_or_default();
        return Err(format!("CDP /json/new failed ({st}): {body}"));
    }
    resp.json::<CdpTarget>().map_err(|e| e.to_string())
}

pub fn activate_target(cdp_url: &str, id: &str) -> Result<(), String> {
    let base = cdp_url.trim_end_matches('/');
    let _ = http_client()?.get(format!("{base}/json/activate/{id}")).send();
    Ok(())
}

pub fn close_target(cdp_url: &str, id: &str) -> Result<(), String> {
    let base = cdp_url.trim_end_matches('/');
    let _ = http_client()?.get(format!("{base}/json/close/{id}")).send();
    Ok(())
}

pub struct CdpSession {
    rt: tokio::runtime::Runtime,
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next_id: u64,
}

impl CdpSession {
    pub fn connect(ws_url: &str) -> Result<Self, String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let ws = rt.block_on(async {
            let (ws, _) = tokio::time::timeout(
                Duration::from_secs(15),
                tokio_tungstenite::connect_async(ws_url),
            )
            .await
            .map_err(|_| format!("CDP WebSocket connect timeout: {ws_url}"))?
            .map_err(|e| format!("CDP WebSocket connect error: {e}"))?;
            Ok::<_, String>(ws)
        })?;
        Ok(Self { rt, ws, next_id: 1 })
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.call_with_timeout(method, params, 30)
    }

    pub fn call_with_timeout(
        &mut self,
        method: &str,
        params: Value,
        timeout_s: u64,
    ) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({
            "id": id,
            "method": method,
            "params": params,
        });
        let dur = Duration::from_secs(timeout_s.max(5));
        self.rt.block_on(async {
            self.ws
                .send(WsMessage::Text(payload.to_string().into()))
                .await
                .map_err(|e| e.to_string())?;

            let deadline = tokio::time::Instant::now() + dur;
            while tokio::time::Instant::now() < deadline {
                let frame = tokio::time::timeout(dur, self.ws.next())
                    .await
                    .map_err(|_| format!("CDP {method} timed out"))?;
                let Some(msg_res) = frame else {
                    return Err("CDP WebSocket closed".to_string());
                };
                let msg = msg_res.map_err(|e| e.to_string())?;
                if let WsMessage::Text(txt) = msg {
                    let Ok(v) = serde_json::from_str::<Value>(&txt) else {
                        continue;
                    };
                    if v.get("id").and_then(|x| x.as_u64()) != Some(id) {
                        continue;
                    }
                    if let Some(err) = v.get("error") {
                        return Err(format!("CDP {method} error: {err}"));
                    }
                    return Ok(v.get("result").cloned().unwrap_or(Value::Null));
                }
            }
            Err(format!("CDP {method} response timeout"))
        })
    }

    /// Wait up to `wait` for one incoming CDP WebSocket JSON event/message.
    pub fn next_event(&mut self, wait: Duration) -> Result<Option<Value>, String> {
        self.rt.block_on(async {
            match tokio::time::timeout(wait, self.ws.next()).await {
                Err(_) => Ok(None),
                Ok(None) => Err("CDP WebSocket closed".to_string()),
                Ok(Some(Err(e))) => Err(e.to_string()),
                Ok(Some(Ok(WsMessage::Text(txt)))) => Ok(serde_json::from_str::<Value>(&txt).ok()),
                Ok(Some(Ok(_))) => Ok(None),
            }
        })
    }

    pub fn eval_js(&mut self, expression: &str, await_promise: bool) -> Result<Value, String> {
        self.eval_js_with_timeout(expression, await_promise, 30)
    }

    pub fn eval_js_with_timeout(
        &mut self,
        expression: &str,
        await_promise: bool,
        timeout_s: u64,
    ) -> Result<Value, String> {
        let res = self.call_with_timeout(
            "Runtime.evaluate",
            json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": await_promise,
                "userGesture": true,
            }),
            timeout_s,
        )?;
        if let Some(exc) = res.get("exceptionDetails") {
            return Err(format!("JS exception: {exc}"));
        }
        Ok(res
            .pointer("/result/value")
            .cloned()
            .unwrap_or(Value::Null))
    }

    pub fn bring_to_front(&mut self) -> Result<(), String> {
        self.call("Page.bringToFront", json!({})).map(|_| ())
    }

    pub fn click_xy(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.call(
            "Input.dispatchMouseEvent",
            json!({"type": "mouseMoved", "x": x, "y": y}),
        )?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({"type": "mousePressed", "x": x, "y": y, "button": "left", "clickCount": 1}),
        )?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({"type": "mouseReleased", "x": x, "y": y, "button": "left", "clickCount": 1}),
        )?;
        Ok(())
    }

    /// Type `text` at the current focus (composer / status editors) via `Input.insertText`.
    pub fn insert_text(&mut self, text: &str) -> Result<(), String> {
        self.call("Input.insertText", json!({"text": text}))
            .map(|_| ())
    }

    pub fn capture_screenshot(&mut self, dest: &Path) -> Result<(), String> {
        let res = self.call("Page.captureScreenshot", json!({"format": "png"}))?;
        let b64 = res
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing screenshot data".to_string())?;
        let bytes = B64.decode(b64).map_err(|e| e.to_string())?;
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(dest, bytes).map_err(|e| e.to_string())
    }
}

/// Evaluate a JS snippet that returns `JSON.stringify({x, y})` (element center)
/// or `""` when the element is absent/hidden; `None` in the latter case.
/// Pairs with [`CdpSession::click_xy`] for posting flows (X composer, WhatsApp Status).
pub fn eval_rect_center(
    cdp: &mut CdpSession,
    expression: &str,
) -> Result<Option<(f64, f64)>, String> {
    let v = cdp.eval_js(expression, false)?;
    let s = v.as_str().unwrap_or("");
    if s.is_empty() {
        return Ok(None);
    }
    let obj: Value = serde_json::from_str(s).unwrap_or_default();
    let x = obj.get("x").and_then(|v| v.as_f64());
    let y = obj.get("y").and_then(|v| v.as_f64());
    Ok(match (x, y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    })
}

/// Compare composer/editor read-back text with the intended text, ignoring
/// CRLF-vs-LF and leading/trailing whitespace differences between the
/// inserted text and the DOM (`innerText` / `value`) representation.
pub fn texts_match_after_normalize(a: &str, b: &str) -> bool {
    fn norm(s: &str) -> String {
        s.replace("\r\n", "\n").trim().to_string()
    }
    norm(a) == norm(b)
}

const JS_LIST_CODE_CELLS: &str = r#"(() => {
    const codeCells = [...document.querySelectorAll('div.cell.code')];
    return codeCells.map((cell, idx) => {
        const rb = cell.querySelector('colab-run-button');
        const t = rb ? (((rb.shadowRoot && rb.shadowRoot.textContent) || rb.textContent || '').replace(/\s+/g, ' ').trim()) : '';
        const hasErrBox = !!cell.querySelector('.output_error');
        const out = ((cell.querySelector('.output_area, .output, .output-content')?.innerText) || '').trim();
        const err = hasErrBox || t.includes('error') || t.includes('warning');
        const done = t.includes('check');
        const running = !done && !err && !!rb && (
            rb.hasAttribute('running') || t.includes('stop') || t.includes('Executing') || /^\[\d+\]$/.test(t)
        );
        return {
            code_index: idx + 1,
            rb_text: t,
            running,
            done,
            err,
            out,
        };
    });
})()"#;

fn js_scroll_and_box_for_code_cell(code_index_1based: usize) -> String {
    format!(
        r#"(() => {{
            const cells = [...document.querySelectorAll('div.cell.code')];
            const cell = cells[{idx}];
            if (!cell) return null;
            const rb = cell.querySelector('colab-run-button');
            if (!rb) return null;
            rb.scrollIntoView({{block: 'center'}});
            const r = rb.getBoundingClientRect();
            return {{x: r.left + r.width / 2, y: r.top + r.height / 2, width: r.width, height: r.height}};
        }})()"#,
        idx = code_index_1based - 1
    )
}

const JS_FIND_COLAB_DIALOG_BUTTON: &str = r#"(() => {
    const labels = ['Run anyway', 'Connect to Google Drive', 'Allow', 'Continue', 'Yes'];
    function walk(root) {
        for (const el of root.querySelectorAll('button, md-text-button, md-filled-button, mwc-button, [role="button"]')) {
            const t = (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
            if (labels.includes(t)) {
                const r = el.getBoundingClientRect();
                if (r.width > 0 && r.height > 0) {
                    return {label: t, x: r.left + r.width / 2, y: r.top + r.height / 2};
                }
            }
        }
        for (const el of root.querySelectorAll('*')) {
            if (el.shadowRoot) {
                const hit = walk(el.shadowRoot);
                if (hit) return hit;
            }
        }
        return null;
    }
    return walk(document);
})()"#;

const JS_CHECK_COLAB_GPU_LIMIT_DIALOG: &str = r#"(() => {
    function deepText(node) {
        let out = '';
        if (!node) return out;
        if (node.shadowRoot) out += ' ' + deepText(node.shadowRoot);
        if (node.nodeType === 3) return node.textContent || '';
        for (const c of (node.childNodes || [])) out += ' ' + deepText(c);
        return out;
    }
    function walkText(root) {
        const dialogs = root.querySelectorAll('md-dialog, mwc-dialog, colab-dialog, [role="dialog"], .colab-dialog');
        for (const d of dialogs) {
            const r = d.getBoundingClientRect();
            const txt = deepText(d).replace(/\s+/g, ' ').trim();
            const visible = (r.width > 0 && r.height > 0) || d.hasAttribute('open');
            if (visible && (
                txt.includes('Cannot connect to GPU backend') ||
                txt.includes('due to usage limits in Colab') ||
                txt.includes('Connect without GPU')
            )) {
                return txt;
            }
        }
        for (const el of root.querySelectorAll('*')) {
            if (el.shadowRoot) {
                const hit = walkText(el.shadowRoot);
                if (hit) return hit;
            }
        }
        return null;
    }
    return walkText(document);
})()"#;

fn js_click_oauth_step(account_hint: Option<&str>) -> String {
    let hint_json = serde_json::to_string(&account_hint.unwrap_or("")).unwrap();
    format!(
        r#"(() => {{
            const hint = {hint_json};
            const txt = (document.body?.innerText || '');
            if (txt.includes('Choose an account') || (hint && txt.includes(hint))) {{
                let acct = hint ? document.querySelector(`[data-email="${{hint}}"], [data-identifier="${{hint}}"]`) : null;
                if (!acct) acct = document.querySelector('[data-email], [data-identifier]');
                if (acct) {{
                    const r = acct.getBoundingClientRect();
                    if (r.width > 0 && r.height > 0) {{
                        acct.click();
                        return 'account';
                    }}
                }}
            }}
            const selAll = [...document.querySelectorAll('input[type="checkbox"]')].find(cb => {{
                const lbl = (cb.getAttribute('aria-label') || cb.closest('label')?.innerText || '').toLowerCase();
                return lbl.includes('select all') && !cb.checked;
            }});
            if (selAll) {{
                selAll.click();
                return 'select_all';
            }}
            for (const lbl of ['Continue', 'Allow', 'Next']) {{
                const btn = [...document.querySelectorAll('button, [role="button"]')].find(el => {{
                    const t = (el.innerText || el.textContent || '').trim();
                    const r = el.getBoundingClientRect();
                    return t === lbl && r.width > 0 && r.height > 0;
                }});
                if (btn) {{
                    btn.click();
                    return 'btn:' + lbl;
                }}
            }}
            return '';
        }})()"#
    )
}

fn handle_oauth_popups(cdp_url: &str, account_hint: Option<&str>) -> Result<bool, String> {
    let targets = list_targets(cdp_url)?;
    let mut acted = false;
    for t in targets {
        if t.target_type != "page" || !t.url.contains("accounts.google.com") {
            continue;
        }
        if t.web_socket_debugger_url.is_empty() {
            continue;
        }
        let _ = activate_target(cdp_url, &t.id);
        if let Ok(mut pop) = CdpSession::connect(&t.web_socket_debugger_url) {
            let _ = pop.bring_to_front();
            if let Ok(val) = pop.eval_js(&js_click_oauth_step(account_hint), false) {
                if let Some(s) = val.as_str().filter(|s| !s.is_empty()) {
                    eprintln!("[colab-cdp] OAuth popup action: {s}");
                    acted = true;
                    std::thread::sleep(Duration::from_millis(2000));
                }
            }
        }
    }
    Ok(acted)
}

fn maybe_click_colab_dialog(sess: &mut CdpSession) -> Result<bool, String> {
    let hit = sess.eval_js(JS_FIND_COLAB_DIALOG_BUTTON, false)?;
    if hit.is_null() {
        return Ok(false);
    }
    let label = hit.get("label").and_then(|v| v.as_str()).unwrap_or("");
    let x = hit.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let y = hit.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if x > 0.0 && y > 0.0 {
        eprintln!("[colab-cdp] Clicking Colab dialog button: {label}");
        sess.click_xy(x, y)?;
        std::thread::sleep(Duration::from_millis(1500));
        return Ok(true);
    }
    Ok(false)
}

fn disconnect_colab_runtime(sess: &mut CdpSession) -> bool {
    let menu_box = sess.eval_js(
        r#"(() => {
            const b = document.querySelector('#runtime-menu-button');
            if (!b) return null;
            const r = b.getBoundingClientRect();
            return {x: r.left + r.width / 2, y: r.top + r.height / 2};
        })()"#,
        false,
    );
    let Ok(mb) = menu_box else {
        return false;
    };
    let (Some(mx), Some(my)) = (mb.get("x").and_then(|v| v.as_f64()), mb.get("y").and_then(|v| v.as_f64())) else {
        return false;
    };
    if sess.click_xy(mx, my).is_err() {
        return false;
    }
    std::thread::sleep(Duration::from_millis(700));
    let item_box = sess.eval_js(
        r#"(() => {
            const items = [...document.querySelectorAll('[role="menuitem"]')];
            const hit = items.find(el => (el.innerText || '').includes('Disconnect and delete runtime'));
            if (!hit) return null;
            const r = hit.getBoundingClientRect();
            if (r.width <= 0 || r.height <= 0) return null;
            return {x: r.left + r.width / 2, y: r.top + r.height / 2};
        })()"#,
        false,
    );
    if let Ok(ib) = item_box {
        if let (Some(ix), Some(iy)) = (ib.get("x").and_then(|v| v.as_f64()), ib.get("y").and_then(|v| v.as_f64())) {
            let _ = sess.click_xy(ix, iy);
            std::thread::sleep(Duration::from_millis(1500));
            let _ = maybe_click_colab_dialog(sess);
            return true;
        }
    }
    false
}

/// Parse `~/.local/bin/chrome-agent --list-accounts` tabular output into account entries.
pub fn parse_chrome_agent_accounts_output(stdout: &str) -> Vec<ChromeAgentAccount> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("ALIAS") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 4 {
            if let Ok(port) = parts[1].parse::<u16>() {
                out.push(ChromeAgentAccount {
                    alias: parts[0].to_string(),
                    port,
                    email: parts[2].to_string(),
                    profile_dir: crate::hugo_site::expanduser(parts[3]),
                });
            }
        }
    }
    out
}

/// Query `~/.local/bin/chrome-agent --list-accounts` for configured agent profiles.
pub fn list_chrome_agent_accounts() -> Result<Vec<ChromeAgentAccount>, String> {
    let launcher = crate::hugo_site::expanduser("~/.local/bin/chrome-agent");
    let out = Command::new(&launcher)
        .arg("--list-accounts")
        .output()
        .map_err(|e| format!("Failed to run {launcher} --list-accounts: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{launcher} --list-accounts exited with {:?}",
            out.status.code()
        ));
    }
    Ok(parse_chrome_agent_accounts_output(
        &String::from_utf8_lossy(&out.stdout),
    ))
}

/// Launch `~/.local/bin/chrome-agent --account <alias> --headless` and wait until its CDP port responds.
pub fn start_chrome_agent_account(acct: &ChromeAgentAccount) -> Result<(), String> {
    let launcher = crate::hugo_site::expanduser("~/.local/bin/chrome-agent");
    let st = Command::new(&launcher)
        .args(["--account", &acct.alias, "--headless"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Failed to launch chrome-agent [{}]: {e}", acct.alias))?;
    if !st.success() {
        return Err(format!(
            "chrome-agent [{}] exited with {:?}",
            acct.alias,
            st.code()
        ));
    }
    let url = acct.cdp_url();
    for _ in 0..20 {
        if cdp_is_listening(&url) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(format!("Timed out waiting for CDP at {url}"))
}

/// Stop a secondary `chrome-agent` profile cleanly (no-op for `default` on 9222).
pub fn stop_secondary_chrome_agent(acct: &ChromeAgentAccount) {
    if acct.alias == "default" {
        return;
    }
    let pat = format!("user-data-dir={}( |$)", acct.profile_dir);
    let _ = Command::new("pkill")
        .args(["-TERM", "-f", &pat])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CdpDownloadedFile {
    pub guid: String,
    pub suggested_filename: String,
    pub file_path: String,
    pub total_bytes: u64,
    pub state: String,
}

/// Keep a browser-level CDP WebSocket open with `Browser.setDownloadBehavior(allow)`
/// so headless Chrome does not drop downloads initiated by Colab `files.download` or
/// WhatsApp Web attachment clicks.
pub struct BrowserDownloadGuard {
    session: CdpSession,
    download_dir: PathBuf,
    active: HashMap<String, String>,
    completed: Vec<CdpDownloadedFile>,
}

impl BrowserDownloadGuard {
    pub fn attach(cdp_url: &str, download_dir: &Path) -> Result<Self, String> {
        let base = cdp_url.trim_end_matches('/');
        let ver: Value = http_client()?
            .get(format!("{base}/json/version"))
            .send()
            .map_err(|e| format!("CDP /json/version failed: {e}"))?
            .json()
            .map_err(|e| format!("CDP /json/version parse failed: {e}"))?;
        let ws_url = ver
            .get("webSocketDebuggerUrl")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "CDP /json/version missing webSocketDebuggerUrl".to_string())?;
        let _ = fs::create_dir_all(download_dir);
        let mut sess = CdpSession::connect(ws_url)?;
        sess.call(
            "Browser.setDownloadBehavior",
            json!({
                "behavior": "allow",
                "downloadPath": download_dir.to_string_lossy(),
                "eventsEnabled": true
            }),
        )?;
        Ok(Self {
            session: sess,
            download_dir: download_dir.to_path_buf(),
            active: HashMap::new(),
            completed: Vec::new(),
        })
    }

    pub fn download_dir(&self) -> &Path {
        &self.download_dir
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn completed(&self) -> &[CdpDownloadedFile] {
        &self.completed
    }

    pub fn drain_events(&mut self, wait: Duration) -> Result<(), String> {
        let deadline = Instant::now() + wait;
        loop {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if rem.is_zero() {
                break;
            }
            let step = rem.min(Duration::from_millis(500));
            let Some(ev) = self.session.next_event(step)? else {
                continue;
            };
            let method = ev.get("method").and_then(|v| v.as_str()).unwrap_or("");
            let params = ev.get("params").cloned().unwrap_or(Value::Null);
            match method {
                "Browser.downloadWillBegin" => {
                    let guid = params
                        .get("guid")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let suggested = params
                        .get("suggestedFilename")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !guid.is_empty() {
                        self.active.insert(guid, suggested);
                    }
                }
                "Browser.downloadProgress" => {
                    let state = params
                        .get("state")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if state == "completed" || state == "canceled" {
                        let guid = params
                            .get("guid")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let suggested = self.active.remove(&guid).unwrap_or_default();
                        let raw_fp = params
                            .get("filePath")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let file_path = if !raw_fp.is_empty() {
                            raw_fp.to_string()
                        } else if !suggested.is_empty() {
                            self.download_dir
                                .join(&suggested)
                                .to_string_lossy()
                                .into_owned()
                        } else {
                            String::new()
                        };
                        let total_bytes = params
                            .get("totalBytes")
                            .and_then(|v| v.as_u64())
                            .or_else(|| params.get("receivedBytes").and_then(|v| v.as_u64()))
                            .unwrap_or(0);
                        self.completed.push(CdpDownloadedFile {
                            guid,
                            suggested_filename: suggested,
                            file_path,
                            total_bytes,
                            state: state.to_string(),
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn wait_for_active(&mut self, max_wait: Duration) -> Result<(), String> {
        let started = Instant::now();
        while !self.active.is_empty() && started.elapsed() < max_wait {
            self.drain_events(Duration::from_secs(1))?;
        }
        Ok(())
    }
}

/// Wait until `download_dir/<filename>` exists, has non-zero size, has no `.crdownload`
/// partial transfer file, and stabilizes across `stabilize_ms`.
pub fn wait_for_download_file(
    download_dir: &Path,
    filename: &str,
    timeout_s: u64,
    stabilize_ms: u64,
) -> Result<PathBuf, String> {
    let target = download_dir.join(filename);
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let started = Instant::now();
    while started.elapsed().as_secs() <= timeout_s {
        let has_crdownload = fs::read_dir(download_dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .any(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.ends_with(".crdownload") && n.contains(stem)
            });
        if !has_crdownload && target.is_file() {
            if let Ok(m1) = fs::metadata(&target) {
                let sz1 = m1.len();
                if sz1 > 0 {
                    std::thread::sleep(Duration::from_millis(stabilize_ms));
                    if let Ok(m2) = fs::metadata(&target) {
                        if m2.len() == sz1 {
                            return Ok(target);
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1000.min(stabilize_ms.max(50))));
    }
    Err(format!(
        "Timed out after {timeout_s}s waiting for download {}",
        target.display()
    ))
}

pub fn is_colab_gpu_exhausted_err(err: &str) -> bool {
    err.contains("Colab GPU quota exhausted")
        || err.contains("Cannot connect to GPU backend")
        || err.contains("due to usage limits in Colab")
}

/// Rotate through one or more `chrome-agent --account` aliases (or `"all"`), failing fast
/// on GPU-limited accounts and running `run_colab_notebook_via_cdp` on the first account
/// that allocates a GPU.
pub fn run_colab_with_account_rotation(
    base_opts: &ColabRunOptions,
    account_spec: &str,
) -> Result<(String, ColabRunResult), String> {
    let all = list_chrome_agent_accounts()?;
    if all.is_empty() {
        return Err("No accounts returned by chrome-agent --list-accounts".to_string());
    }
    let selected: Vec<ChromeAgentAccount> = if account_spec.trim().eq_ignore_ascii_case("all") {
        all
    } else {
        let mut chosen = Vec::new();
        for tok in account_spec
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let found = all
                .iter()
                .find(|a| a.alias.eq_ignore_ascii_case(tok))
                .ok_or_else(|| format!("Unknown chrome-agent account alias: {tok}"))?;
            chosen.push(found.clone());
        }
        chosen
    };

    let mut quota_errors = Vec::new();
    for acct in &selected {
        eprintln!(
            "[colab-cdp] Trying account {} ({}, port {})",
            acct.alias, acct.email, acct.port
        );
        start_chrome_agent_account(acct)?;
        let mut run_opts = base_opts.clone();
        run_opts.cdp_url = acct.cdp_url();
        run_opts.account_hint = Some(acct.email.clone());
        let res = run_colab_notebook_via_cdp(&run_opts);
        stop_secondary_chrome_agent(acct);
        match res {
            Ok(ok) => return Ok((acct.alias.clone(), ok)),
            Err(e) if is_colab_gpu_exhausted_err(&e) => {
                eprintln!("[colab-cdp] Account {} GPU-limited; rotating...", acct.alias);
                quota_errors.push(format!("{}: {e}", acct.alias));
            }
            Err(e) => return Err(format!("Account {} failed: {e}", acct.alias)),
        }
    }

    Err(format!(
        "All {} Colab accounts GPU-limited: {}",
        selected.len(),
        quota_errors.join(" | ")
    ))
}

pub fn run_colab_notebook_via_cdp(opts: &ColabRunOptions) -> Result<ColabRunResult, String> {
    if opts.notebook.trim().is_empty() {
        return Err("Colab notebook ID or URL is required".to_string());
    }
    ensure_chrome_agent(&opts.cdp_url)?;
    // Keep browser-level CDP download permission open for the full run (prevents headless drops).
    let _dl_guard = opts
        .download_dir
        .as_deref()
        .and_then(|d| match BrowserDownloadGuard::attach(&opts.cdp_url, d) {
            Ok(g) => {
                eprintln!("[colab-cdp] BrowserDownloadGuard active -> {}", d.display());
                Some(g)
            }
            Err(e) => {
                eprintln!("[colab-cdp] WARN BrowserDownloadGuard skipped: {e}");
                None
            }
        });
    let nb_url = normalize_colab_url(&opts.notebook);
    let match_key = opts
        .notebook
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(opts.notebook.trim())
        .split('?')
        .next()
        .unwrap_or(opts.notebook.trim());

    let existing = list_targets(&opts.cdp_url)?
        .into_iter()
        .find(|t| t.target_type == "page" && t.url.contains(match_key));
    let target = match existing {
        Some(t) => t,
        None => {
            let t = open_target(&opts.cdp_url, &nb_url)?;
            std::thread::sleep(Duration::from_secs(5));
            t
        }
    };
    let _ = activate_target(&opts.cdp_url, &target.id);
    if target.web_socket_debugger_url.is_empty() {
        return Err(format!("Target {} has empty webSocketDebuggerUrl", target.id));
    }
    let mut sess = CdpSession::connect(&target.web_socket_debugger_url)?;
    sess.bring_to_front()?;

    // Wait for code cells to load in Colab DOM.
    let mut cells: Vec<ColabCellState> = Vec::new();
    for _ in 0..25 {
        let v = sess.eval_js(JS_LIST_CODE_CELLS, false)?;
        if let Ok(parsed) = serde_json::from_value::<Vec<ColabCellState>>(v) {
            if !parsed.is_empty() {
                cells = parsed;
                break;
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    if cells.is_empty() {
        if let Some(ref sc) = opts.screenshot_on_error {
            let _ = sess.capture_screenshot(sc);
        }
        return Err(format!("Timed out waiting for code cells at {nb_url}"));
    }

    let selected = parse_cell_indices(opts.cells.as_deref(), cells.len())?;
    let mut cells_run = Vec::new();

    for &idx in &selected {
        let cur_v = sess.eval_js(JS_LIST_CODE_CELLS, false)?;
        let cur_cells: Vec<ColabCellState> = serde_json::from_value(cur_v).unwrap_or_default();
        let st0 = cur_cells.get(idx - 1).cloned().ok_or_else(|| format!("Missing cell {idx}"))?;
        eprintln!("[colab-cdp] Cell {idx}/{}: initial state={:?}", cells.len(), st0.rb_text);

        if opts.skip_completed && st0.done && !st0.err && idx < cells.len() {
            eprintln!("[colab-cdp] Cell {idx} already completed; skipping.");
            continue;
        }
        if !st0.running {
            let b_val = sess.eval_js(&js_scroll_and_box_for_code_cell(idx), false)?;
            let x = b_val.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let y = b_val.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if x <= 0.0 || y <= 0.0 {
                return Err(format!("Could not locate colab-run-button for cell {idx}"));
            }
            sess.click_xy(x, y)?;
            std::thread::sleep(Duration::from_millis(1500));
        }
        cells_run.push(idx);

        let started = Instant::now();
        let mut last_out = String::new();
        let mut consec_cdp_errs = 0u32;
        loop {
            if started.elapsed().as_secs() >= opts.per_cell_timeout_s {
                if let Some(ref sc) = opts.screenshot_on_error {
                    let _ = sess.capture_screenshot(sc);
                }
                if opts.disconnect_runtime {
                    let _ = disconnect_colab_runtime(&mut sess);
                }
                return Err(format!("Cell {idx} timed out after {}s", opts.per_cell_timeout_s));
            }

            let _ = maybe_click_colab_dialog(&mut sess);
            if let Ok(val) = sess.eval_js(JS_CHECK_COLAB_GPU_LIMIT_DIALOG, false) {
                if let Some(msg) = val.as_str().filter(|s| !s.is_empty()) {
                    if let Some(ref sc) = opts.screenshot_on_error {
                        let _ = sess.capture_screenshot(sc);
                    }
                    if opts.close_tab {
                        let _ = close_target(&opts.cdp_url, &target.id);
                    }
                    return Err(format!("Colab GPU quota exhausted: {msg}"));
                }
            }
            if let Ok(true) = handle_oauth_popups(&opts.cdp_url, opts.account_hint.as_deref()) {
                let _ = activate_target(&opts.cdp_url, &target.id);
                let _ = sess.bring_to_front();
            }

            let cur_v = match sess.eval_js(JS_LIST_CODE_CELLS, false) {
                Ok(v) => {
                    consec_cdp_errs = 0;
                    v
                }
                Err(e) => {
                    consec_cdp_errs += 1;
                    eprintln!(
                        "[colab-cdp] WARN Cell {idx} poll failed ({consec_cdp_errs}/6): {e}"
                    );
                    if consec_cdp_errs >= 6 {
                        return Err(e);
                    }
                    if consec_cdp_errs >= 2 {
                        if let Ok(targets) = list_targets(&opts.cdp_url) {
                            if let Some(t) = targets.into_iter().find(|t| t.id == target.id) {
                                if !t.web_socket_debugger_url.is_empty() {
                                    if let Ok(new_sess) =
                                        CdpSession::connect(&t.web_socket_debugger_url)
                                    {
                                        sess = new_sess;
                                        let _ = activate_target(&opts.cdp_url, &target.id);
                                    }
                                }
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(opts.poll_interval_ms.max(4000)));
                    continue;
                }
            };
            let cur_cells: Vec<ColabCellState> = serde_json::from_value(cur_v).unwrap_or_default();
            if let Some(st) = cur_cells.get(idx - 1) {
                if !st.out.is_empty() && st.out != last_out {
                    let tail: String = st.out.chars().rev().take(600).collect::<Vec<_>>().into_iter().rev().collect();
                    eprintln!("[colab-cdp] Cell {idx} ({}s): {}", started.elapsed().as_secs(), tail.replace('\n', " | "));
                    last_out = st.out.clone();
                }
                if (st.done || st.err) && !st.running && started.elapsed() >= Duration::from_secs(3) {
                    eprintln!("[colab-cdp] Cell {idx} finished: rb={:?} err={}", st.rb_text, st.err);
                    if st.err {
                        if let Some(ref sc) = opts.screenshot_on_error {
                            let _ = sess.capture_screenshot(sc);
                        }
                        if opts.disconnect_runtime {
                            let _ = disconnect_colab_runtime(&mut sess);
                        }
                        return Err(format!("Cell {idx} failed: {}", st.out));
                    }
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(opts.poll_interval_ms));
        }
    }

    if let (Some(ref dl_dir), Some(ref fname)) = (&opts.download_dir, &opts.wait_download_file) {
        eprintln!(
            "[colab-cdp] Waiting up to {}s for download {}...",
            opts.wait_download_timeout_s,
            dl_dir.join(fname).display()
        );
        let landed = wait_for_download_file(dl_dir, fname, opts.wait_download_timeout_s, 3000)?;
        eprintln!("[colab-cdp] Download verified: {}", landed.display());
    }

    let final_v = sess.eval_js(JS_LIST_CODE_CELLS, false)?;
    let cell_outputs: Vec<ColabCellState> = serde_json::from_value(final_v).unwrap_or_default();
    let disconnected_runtime = if opts.disconnect_runtime {
        disconnect_colab_runtime(&mut sess)
    } else {
        false
    };
    let closed_tab = if opts.close_tab {
        close_target(&opts.cdp_url, &target.id).is_ok()
    } else {
        false
    };

    Ok(ColabRunResult {
        notebook_url: nb_url,
        cells_run,
        cell_outputs,
        disconnected_runtime,
        closed_tab,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn test_normalize_colab_url_and_parse_cells() {
        assert_eq!(
            normalize_colab_url("1L8onWR_eH5BtyRx5dB2X8dj7XyGEmZLE"),
            "https://colab.research.google.com/drive/1L8onWR_eH5BtyRx5dB2X8dj7XyGEmZLE"
        );
        assert_eq!(
            normalize_colab_url("https://colab.research.google.com/drive/abc?usp=sharing"),
            "https://colab.research.google.com/drive/abc?usp=sharing"
        );
        assert_eq!(parse_cell_indices(None, 5).unwrap(), vec![1, 2, 3, 4, 5]);
        assert_eq!(parse_cell_indices(Some("1,3-5"), 5).unwrap(), vec![1, 3, 4, 5]);
        assert!(parse_cell_indices(Some("0"), 5).is_err());
        assert!(parse_cell_indices(Some("6"), 5).is_err());
        assert!(parse_cell_indices(Some("bad"), 5).is_err());
    }

    #[test]
    fn test_texts_match_after_normalize() {
        assert!(texts_match_after_normalize("a\r\nb\n", "a\nb"));
        assert!(texts_match_after_normalize("  padded  ", "padded"));
        assert!(!texts_match_after_normalize("abc", "abd"));
        assert!(!texts_match_after_normalize("abc", "abcd"));
    }

    #[test]
    fn test_parse_accounts_and_wait_download() {
        let sample = "ALIAS PORT EMAIL PROFILE_DIR\ndefault 9222 a@example.com ~/.config/agent\nalt 9223 b@example.com ~/.config/agent-alt\n";
        let accts = parse_chrome_agent_accounts_output(sample);
        assert_eq!(accts.len(), 2);
        assert_eq!(accts[0].alias, "default");
        assert_eq!(accts[0].cdp_url(), "http://127.0.0.1:9222");
        assert_eq!(accts[1].alias, "alt");
        assert_eq!(accts[1].port, 9223);
        assert!(is_colab_gpu_exhausted_err(
            "Colab GPU quota exhausted: Cannot connect to GPU backend"
        ));
        assert!(!is_colab_gpu_exhausted_err("Cell 3 failed: syntax error"));

        let td = tempfile::tempdir().unwrap();
        let target = td.path().join("results.zip");
        fs::write(&target, b"zip-payload").unwrap();
        let got = wait_for_download_file(td.path(), "results.zip", 2, 20).unwrap();
        assert_eq!(got, target);
    }

    #[test]
    fn test_cdp_http_and_websocket_eval_against_mock_server() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (ws_port, http_port, _srv) = rt.block_on(async {
            let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let ws_port = ws_listener.local_addr().unwrap().port();
            let http_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let http_port = http_listener.local_addr().unwrap().port();

            let ws_task = tokio::spawn(async move {
                if let Ok((stream, _)) = ws_listener.accept().await {
                    let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                    while let Some(Ok(WsMessage::Text(txt))) = ws.next().await {
                        let req: Value = serde_json::from_str(&txt).unwrap();
                        let id = req["id"].as_u64().unwrap();
                        let resp = json!({
                            "id": id,
                            "result": {"result": {"type": "number", "value": 42}}
                        });
                        ws.send(WsMessage::Text(resp.to_string().into())).await.unwrap();
                    }
                }
            });

            let http_task = tokio::spawn(async move {
                for _ in 0..4 {
                    let Ok((mut sock, _)) = http_listener.accept().await else { break; };
                    let mut buf = [0u8; 1024];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let body = if req.contains("/json/version") {
                        json!({"Browser": "MockChrome/1.0"}).to_string()
                    } else {
                        json!([{
                            "id": "tab1",
                            "type": "page",
                            "url": "https://colab.research.google.com/drive/demo",
                            "title": "demo",
                            "webSocketDebuggerUrl": format!("ws://127.0.0.1:{ws_port}/devtools/page/tab1")
                        }])
                        .to_string()
                    };
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(reply.as_bytes()).await;
                }
            });

            (ws_port, http_port, (ws_task, http_task))
        });

        let base = format!("http://127.0.0.1:{http_port}");
        assert!(cdp_is_listening(&base));
        let targets = list_targets(&base).unwrap();
        assert_eq!(targets.len(), 1);
        assert!(targets[0].web_socket_debugger_url.contains(&ws_port.to_string()));

        let mut sess = CdpSession::connect(&targets[0].web_socket_debugger_url).unwrap();
        let val = sess.eval_js("21 * 2", false).unwrap();
        assert_eq!(val, json!(42));
    }
}
