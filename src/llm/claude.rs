//! Claude backend (`doc_curation.llm.claude`) via Anthropic Messages REST API.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use curation_utils::creds;
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use super::backend::{LlmBackend, LlmChat, LlmError, LlmPart};
use super::gemini::resolve_secret;

pub const DEFAULT_MODEL: &str = "claude-sonnet-4-5";
pub const DEFAULT_MAX_TOKENS: u64 = 8192;
pub const ANTHROPIC_VERSION: &str = "2023-06-01";

fn part_to_json(part: &LlmPart) -> Value {
    match part {
        LlmPart::Text(t) => json!({"type": "text", "text": t}),
        LlmPart::InlineBase64 { media_type, data } => json!({
            "type": "document",
            "source": {
                "type": "base64",
                "media_type": media_type,
                "data": data,
            }
        }),
        LlmPart::FileRef { uri, .. } => json!({"type": "text", "text": uri}),
    }
}

fn call_messages_api(
    api_key: &str,
    model: &str,
    max_tokens: u64,
    system: Option<&str>,
    messages: &[Value],
) -> Result<(String, BTreeMap<String, Value>), LlmError> {
    let client = Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| LlmError::new(e.to_string()))?;

    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "messages": messages,
    });
    if let Some(sys) = system {
        if !sys.is_empty() {
            body.as_object_mut()
                .unwrap()
                .insert("system".into(), Value::String(sys.to_string()));
        }
    }

    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .map_err(|e| {
            let mut err = LlmError::new(e.to_string());
            if e.is_timeout() {
                err.is_timeout = true;
            }
            err
        })?;

    let status = resp.status().as_u16();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<f64>().ok());
    let txt = resp.text().unwrap_or_default();
    if !(200..300).contains(&status) {
        let mut err = LlmError::new(format!("Anthropic HTTP {status}: {txt}")).with_status(status);
        err.retry_after = retry_after;
        return Err(err);
    }

    let v: Value = serde_json::from_str(&txt).map_err(|e| LlmError::new(e.to_string()))?;
    let mut out_text = String::new();
    if let Some(arr) = v.get("content").and_then(|c| c.as_array()) {
        for blk in arr {
            if blk.get("type").and_then(|t| t.as_str()) == Some("text") {
                if let Some(t) = blk.get("text").and_then(|t| t.as_str()) {
                    out_text.push_str(t);
                }
            }
        }
    }
    let mut meta = BTreeMap::new();
    meta.insert(
        "model".into(),
        v.get("model")
            .cloned()
            .unwrap_or_else(|| Value::String(model.to_string())),
    );
    meta.insert("id".into(), v.get("id").cloned().unwrap_or(Value::Null));
    meta.insert(
        "stop_reason".into(),
        v.get("stop_reason").cloned().unwrap_or(Value::Null),
    );
    if let Some(usage) = v.get("usage") {
        meta.insert("usage".into(), usage.clone());
    }
    Ok((out_text, meta))
}

pub struct ClaudeChat {
    api_key: String,
    system: String,
    model: String,
    max_tokens: u64,
    messages: Vec<Value>,
    metadata: BTreeMap<String, Value>,
}

impl LlmChat for ClaudeChat {
    fn send_text(&mut self, text: &str) -> Result<String, LlmError> {
        self.messages
            .push(json!({"role": "user", "content": text}));
        let (reply, meta) = call_messages_api(
            &self.api_key,
            &self.model,
            self.max_tokens,
            Some(&self.system),
            &self.messages,
        )?;
        self.metadata = meta;
        self.messages
            .push(json!({"role": "assistant", "content": reply}));
        Ok(reply)
    }

    fn send_parts(&mut self, parts: &[LlmPart]) -> Result<String, LlmError> {
        let blocks: Vec<Value> = parts.iter().map(part_to_json).collect();
        self.messages
            .push(json!({"role": "user", "content": blocks}));
        let (reply, meta) = call_messages_api(
            &self.api_key,
            &self.model,
            self.max_tokens,
            Some(&self.system),
            &self.messages,
        )?;
        self.metadata = meta;
        self.messages
            .push(json!({"role": "assistant", "content": reply}));
        Ok(reply)
    }

    fn last_metadata(&self) -> BTreeMap<String, Value> {
        self.metadata.clone()
    }
}

pub struct ClaudeBackend {
    pub api_key_path: String,
    pub model: String,
    pub max_tokens: u64,
    pub cred_path: Option<String>,
}

impl ClaudeBackend {
    pub fn new(
        api_key_path: Option<&str>,
        model_id: Option<&str>,
        max_tokens: Option<u64>,
        cred_path: Option<&str>,
    ) -> Self {
        Self {
            api_key_path: api_key_path.unwrap_or("claude.default").to_string(),
            model: model_id.unwrap_or(DEFAULT_MODEL).to_string(),
            max_tokens: max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
            cred_path: cred_path.map(|s| s.to_string()),
        }
    }

    pub fn resolve_api_key(&self) -> Result<String, LlmError> {
        let path_opt = self.cred_path.as_deref().map(Path::new);
        let val = super::gemini::get_toml_json_value(&self.api_key_path, path_opt)
            .map_err(LlmError::new)?;
        resolve_secret(&val).ok_or_else(|| {
            LlmError::new(format!("No Claude API key at {}", self.api_key_path)).with_status(401)
        })
    }
}

impl LlmBackend for ClaudeBackend {
    fn default_model(&self) -> &str {
        DEFAULT_MODEL
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn provider_tag(&self) -> &str {
        "Claude"
    }

    fn new_chat(
        &self,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<Box<dyn LlmChat>, LlmError> {
        let key = self.resolve_api_key()?;
        Ok(Box::new(ClaudeChat {
            api_key: key,
            system: system_prompt.to_string(),
            model: model_id.unwrap_or(&self.model).to_string(),
            max_tokens: self.max_tokens,
            messages: Vec::new(),
            metadata: BTreeMap::new(),
        }))
    }

    fn upload_file(&self, path: &Path) -> Result<LlmPart, LlmError> {
        let raw = fs::read(path).map_err(|e| LlmError::new(e.to_string()))?;
        Ok(LlmPart::InlineBase64 {
            media_type: "application/pdf".to_string(),
            data: B64.encode(raw),
        })
    }

    fn generate_content(
        &self,
        contents: &[LlmPart],
        model_id: Option<&str>,
    ) -> Result<(String, BTreeMap<String, Value>), LlmError> {
        let key = self.resolve_api_key()?;
        let model = model_id.unwrap_or(&self.model);
        let blocks: Vec<Value> = contents.iter().map(part_to_json).collect();
        call_messages_api(
            &key,
            model,
            self.max_tokens,
            None,
            &[json!({"role": "user", "content": blocks})],
        )
    }
}
