//! Opencode backend (`doc_curation.llm.opencode`) driving `opencode run`.

use curation_utils::creds;
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::backend::{LlmBackend, LlmChat, LlmError, LlmPart};
use super::gemini::resolve_secret;

pub const DEFAULT_MODEL: &str = "opencode-go/muse-spark-1.3-contributor";
pub const REQUEST_TIMEOUT_SECS: u64 = 1800;
pub const UPLOAD_BASE: &str = "/tmp/opencode";

fn find_opencode_bin() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join("opencode");
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

pub fn is_policy_block(text: &str) -> bool {
    Regex::new(r"(?i)trains on request data|privacy settings|permission denied|not allowed|forbidden|not enabled")
        .unwrap()
        .is_match(text)
}

pub fn classify_output(text: &str) -> Option<u16> {
    if Regex::new(r"(?i)invalid credential").unwrap().is_match(text) {
        return Some(401);
    }
    if let Some(c) = Regex::new(r"(?i)error\s*code\s*[:=]\s*(\d{3})")
        .unwrap()
        .captures(text)
    {
        if let Ok(code) = c[1].parse::<u16>() {
            return Some(code);
        }
    }
    if let Some(c) = Regex::new(r"(?i)status(?:\s*code)?\s*[:=]\s*(\d{3})")
        .unwrap()
        .captures(text)
    {
        if let Ok(code) = c[1].parse::<u16>() {
            return Some(code);
        }
    }
    let lowered = text.to_lowercase();
    if lowered.contains("rate limit")
        || lowered.contains("rate_limit")
        || lowered.contains("too many requests")
    {
        return Some(429);
    }
    if lowered.contains("overloaded") {
        return Some(529);
    }
    if lowered.contains("unavailable") {
        return Some(503);
    }
    None
}

fn sniff_log(data_home: &Path) -> String {
    let log_path = data_home.join("opencode/log/opencode.log");
    let Ok(raw) = fs::read_to_string(&log_path) else {
        return String::new();
    };
    let lines: Vec<&str> = raw.lines().rev().take(40).collect();
    let pat = Regex::new(r"(?i)(429|401|403|500|502|503|504|529|rate.?limit|overloaded|quota)")
        .unwrap();
    for line in lines {
        if line.contains("Invalid credential") {
            return "Log tail reports: Invalid credential.".to_string();
        }
        if pat.is_match(line) {
            let trimmed = line.trim();
            let tail: String = trimmed
                .chars()
                .rev()
                .take(200)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            return format!("Log tail reports: {tail}");
        }
    }
    String::new()
}

#[allow(clippy::too_many_arguments)]
fn run_opencode(
    api_key: &str,
    data_home: &Path,
    model: &str,
    message: &str,
    files: &[String],
    session_id: Option<&str>,
    timeout_secs: u64,
    variant: Option<&str>,
) -> Result<(String, BTreeMap<String, Value>), LlmError> {
    let bin = find_opencode_bin()
        .ok_or_else(|| LlmError::new("opencode binary not found on PATH"))?;
    let mut cmd = Command::new(bin);
    cmd.args(["run", "-m", model, "--format", "json"]);
    if let Some(v) = variant {
        if !v.is_empty() {
            cmd.args(["--variant", v]);
        }
    }
    if let Some(sid) = session_id {
        if !sid.is_empty() {
            cmd.args(["-s", sid]);
        }
    }
    cmd.arg(message);
    for f in files {
        cmd.args(["-f", f]);
    }
    cmd.env("OPENCODE_API_KEY", api_key)
        .env("XDG_DATA_HOME", data_home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| LlmError::new(e.to_string()))?;
    let deadline = std::time::Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        if let Some(_status) = child.try_wait().map_err(|e| LlmError::new(e.to_string()))? {
            break;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let hint = sniff_log(data_home);
            let mut err = LlmError::new(format!(
                "opencode run timed out after {timeout_secs}s (model {model}). {hint}"
            ));
            err.is_timeout = true;
            return Err(err);
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    let out = child
        .wait_with_output()
        .map_err(|e| LlmError::new(e.to_string()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    let mut texts = Vec::new();
    let mut session: Option<String> = None;
    let mut tokens: Value = Value::Object(Default::default());
    let mut cost: Value = Value::from(0.0);
    let mut err_texts = Vec::new();
    let mut err_code: Option<u16> = None;
    let mut stdout_tail = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tail: String = trimmed
            .chars()
            .rev()
            .take(200)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        stdout_tail.push(tail);
        let Ok(evt) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(sid) = evt.get("sessionID").and_then(|v| v.as_str()) {
            session = Some(sid.to_string());
        }
        match evt.get("type").and_then(|v| v.as_str()) {
            Some("text") => {
                if let Some(t) = evt.pointer("/part/text").and_then(|v| v.as_str()) {
                    texts.push(t.to_string());
                }
            }
            Some("step_finish") => {
                if let Some(tk) = evt.pointer("/part/tokens") {
                    if !tk.is_null() {
                        tokens = tk.clone();
                    }
                }
                if let Some(c) = evt.pointer("/part/cost") {
                    if !c.is_null() {
                        cost = c.clone();
                    }
                }
            }
            Some("error") => {
                if let Some(m) = evt.pointer("/error/message").and_then(|v| v.as_str()) {
                    err_texts.push(m.to_string());
                }
                if let Some(m) = evt.pointer("/error/data/message").and_then(|v| v.as_str()) {
                    err_texts.push(m.to_string());
                }
                for k in ["statusCode", "status", "code"] {
                    if let Some(c) = evt
                        .pointer(&format!("/error/data/{k}"))
                        .and_then(|v| v.as_u64())
                    {
                        err_code = Some(c as u16);
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    if !out.status.success() || texts.is_empty() {
        let reasoning = tokens.get("reasoning").and_then(|v| v.as_u64()).unwrap_or(0);
        let output_tok = tokens.get("output").and_then(|v| v.as_u64()).unwrap_or(0);
        if out.status.success() && err_texts.is_empty() && reasoning > 0 && output_tok == 0 {
            return Err(LlmError::new(format!(
                "opencode run produced no answer: model {model} spent its budget on reasoning ({reasoning} tokens). session {session:?}"
            )));
        }
        let mut blob_parts = err_texts.clone();
        blob_parts.push(stderr.into_owned());
        let st_len = stdout_tail.len();
        blob_parts.extend(stdout_tail.into_iter().skip(st_len.saturating_sub(10)));
        blob_parts.push(sniff_log(data_home));
        let blob = blob_parts.join("\n");
        let code = err_code.or_else(|| classify_output(&blob));
        let mut err = LlmError::new(format!(
            "opencode run failed ({}, model {model}, session {session:?}): {}",
            out.status,
            blob.trim()
                .chars()
                .rev()
                .take(1500)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        ));
        err.status_code = code;
        err.rotate_without_persist = !err_texts.is_empty() && code == Some(400) && is_policy_block(&blob);
        return Err(err);
    }

    let mut meta = BTreeMap::new();
    meta.insert("model".into(), Value::String(model.to_string()));
    meta.insert(
        "session".into(),
        session.map(Value::String).unwrap_or(Value::Null),
    );
    meta.insert("tokens".into(), tokens);
    meta.insert("cost".into(), cost);
    Ok((texts.concat(), meta))
}

pub struct OpencodeChat {
    api_key: String,
    data_home: PathBuf,
    system: String,
    model: String,
    timeout_secs: u64,
    variant: Option<String>,
    session_id: Option<String>,
    metadata: BTreeMap<String, Value>,
    first: bool,
}

impl OpencodeChat {
    fn send_msg(&mut self, message: &str, files: &[String]) -> Result<String, LlmError> {
        let full_msg = if self.first && !self.system.is_empty() {
            format!("{}\n\n{message}", self.system)
        } else {
            message.to_string()
        };
        self.first = false;
        let (text, meta) = run_opencode(
            &self.api_key,
            &self.data_home,
            &self.model,
            &full_msg,
            files,
            self.session_id.as_deref(),
            self.timeout_secs,
            self.variant.as_deref(),
        )?;
        if let Some(sid) = meta.get("session").and_then(|v| v.as_str()) {
            self.session_id = Some(sid.to_string());
        }
        self.metadata = meta;
        Ok(text)
    }
}

impl LlmChat for OpencodeChat {
    fn send_text(&mut self, text: &str) -> Result<String, LlmError> {
        self.send_msg(text, &[])
    }

    fn send_parts(&mut self, parts: &[LlmPart]) -> Result<String, LlmError> {
        let mut files = Vec::new();
        let mut texts = Vec::new();
        for p in parts {
            match p {
                LlmPart::FileRef {
                    local_path: Some(lp),
                    ..
                } => files.push(lp.clone()),
                LlmPart::FileRef { uri, .. } => files.push(uri.clone()),
                LlmPart::Text(t) => texts.push(t.clone()),
                _ => {}
            }
        }
        self.send_msg(&texts.join("\n\n"), &files)
    }

    fn last_metadata(&self) -> BTreeMap<String, Value> {
        self.metadata.clone()
    }
}

pub struct OpencodeBackend {
    pub api_key_path: String,
    pub model: String,
    pub cred_path: Option<String>,
    pub timeout_secs: u64,
    pub variant: Option<String>,
    data_home: PathBuf,
    upload_seq: AtomicUsize,
}

impl OpencodeBackend {
    pub fn normalize_model(model_id: Option<&str>) -> String {
        match model_id {
            None | Some("") => DEFAULT_MODEL.to_string(),
            Some(m) if !m.contains('/') => format!("opencode-go/{m}"),
            Some(m) => m.to_string(),
        }
    }

    pub fn new(
        api_key_path: Option<&str>,
        model_id: Option<&str>,
        cred_path: Option<&str>,
        timeout_secs: Option<u64>,
        variant: Option<&str>,
    ) -> Result<Self, LlmError> {
        fs::create_dir_all(UPLOAD_BASE).map_err(|e| LlmError::new(e.to_string()))?;
        let uniq: u64 = rand::random();
        let data_home = PathBuf::from(UPLOAD_BASE).join(format!("opencode-{uniq:016x}"));
        fs::create_dir_all(&data_home).map_err(|e| LlmError::new(e.to_string()))?;
        Ok(Self {
            api_key_path: api_key_path.unwrap_or("opencode.vv_zen").to_string(),
            model: Self::normalize_model(model_id),
            cred_path: cred_path.map(|s| s.to_string()),
            timeout_secs: timeout_secs.unwrap_or(REQUEST_TIMEOUT_SECS),
            variant: variant.map(|s| s.to_string()),
            data_home,
            upload_seq: AtomicUsize::new(0),
        })
    }

    pub fn resolve_api_key(&self) -> Result<String, LlmError> {
        let path_opt = self.cred_path.as_deref().map(Path::new);
        let val = super::gemini::get_toml_json_value(&self.api_key_path, path_opt)
            .map_err(LlmError::new)?;
        resolve_secret(&val).ok_or_else(|| {
            LlmError::new(format!("No Opencode API key at {}", self.api_key_path)).with_status(401)
        })
    }
}

impl LlmBackend for OpencodeBackend {
    fn default_model(&self) -> &str {
        DEFAULT_MODEL
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn provider_tag(&self) -> &str {
        "Opencode"
    }

    fn new_chat(
        &self,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<Box<dyn LlmChat>, LlmError> {
        let api_key = self.resolve_api_key()?;
        Ok(Box::new(OpencodeChat {
            api_key,
            data_home: self.data_home.clone(),
            system: system_prompt.to_string(),
            model: model_id.unwrap_or(&self.model).to_string(),
            timeout_secs: self.timeout_secs,
            variant: self.variant.clone(),
            session_id: None,
            metadata: BTreeMap::new(),
            first: true,
        }))
    }

    fn upload_file(&self, path: &Path) -> Result<LlmPart, LlmError> {
        if !path.is_file() {
            return Err(LlmError::new(format!(
                "Cannot attach missing file: {}",
                path.display()
            )));
        }
        let staged_dir = self.data_home.join("uploads");
        fs::create_dir_all(&staged_dir).map_err(|e| LlmError::new(e.to_string()))?;
        let seq = self.upload_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let base = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file.bin");
        let staged = staged_dir.join(format!("{seq:04}_{base}"));
        fs::copy(path, &staged).map_err(|e| LlmError::new(e.to_string()))?;
        let staged_str = staged.to_string_lossy().into_owned();
        Ok(LlmPart::FileRef {
            uri: staged_str.clone(),
            mime_type: "application/octet-stream".to_string(),
            local_path: Some(staged_str),
        })
    }

    fn generate_content(
        &self,
        contents: &[LlmPart],
        model_id: Option<&str>,
    ) -> Result<(String, BTreeMap<String, Value>), LlmError> {
        let api_key = self.resolve_api_key()?;
        let model = model_id.unwrap_or(&self.model);
        let mut files = Vec::new();
        let mut texts = Vec::new();
        for p in contents {
            match p {
                LlmPart::FileRef {
                    local_path: Some(lp),
                    ..
                } => files.push(lp.clone()),
                LlmPart::FileRef { uri, .. } => files.push(uri.clone()),
                LlmPart::Text(t) => texts.push(t.clone()),
                _ => {}
            }
        }
        run_opencode(
            &api_key,
            &self.data_home,
            model,
            &texts.join("\n\n"),
            &files,
            None,
            self.timeout_secs,
            self.variant.as_deref(),
        )
    }
}
