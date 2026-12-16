//! OpenAI-compatible `LlmBackend` for the Sanskrit proofreader / interleaver LLM.

use regex::Regex;
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use super::guards::{enforce_post_guards, mask_protected_blocks, restore_protected_blocks};
use super::interleave_helper::annotate_translation_matcher_prompt;
use super::prompts::build_system_prompt;
use super::translation_aligner::refine_translation_mapping;
use crate::llm::backend::{LlmBackend, LlmChat, LlmError, LlmPart};

pub const DEFAULT_MODEL: &str = "sanskrit-proofreader";

pub fn default_local_adapter_dir() -> String {
    let manifest_cand = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("doc_curation/data/models/qwen3-14b-sanskrit-lora");
    if manifest_cand.is_dir() {
        return manifest_cand.to_string_lossy().into_owned();
    }
    "doc_curation/data/models/qwen3-14b-sanskrit-lora".to_string()
}

fn chunk_header_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?s)^Process text chunk \d+ of \d+ according to the system instructions:\s*\n\n").unwrap()
    })
}

fn think_strip_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)^\s*<think>.*?</think>\s*").unwrap())
}

pub struct ProofreaderBackend {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub temperature: f64,
    pub max_tokens: u64,
    pub timeout_secs: u64,
    pub enable_thinking: bool,
    pub apply_guards: bool,
    pub allow_suggestions: bool,
    pub stateless_chunks: bool,
    pub local_adapter_dir: String,
}

impl ProofreaderBackend {
    pub fn new(
        base_url: Option<&str>,
        model_id: Option<&str>,
        api_key: Option<&str>,
    ) -> Self {
        let base = base_url
            .map(|s| s.to_string())
            .or_else(|| std::env::var("PROOFREADER_API_BASE").ok().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| "http://localhost:8000/v1".to_string());
        let model = model_id
            .map(|s| s.to_string())
            .or_else(|| std::env::var("PROOFREADER_MODEL").ok().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        let key = api_key
            .map(|s| s.to_string())
            .or_else(|| std::env::var("PROOFREADER_API_KEY").ok().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| "EMPTY".to_string());
        let adapter = std::env::var("PROOFREADER_ADAPTER_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_local_adapter_dir);
        Self {
            base_url: base.trim_end_matches('/').to_string(),
            model,
            api_key: key,
            temperature: 0.0,
            max_tokens: 4096,
            timeout_secs: 300,
            enable_thinking: false,
            apply_guards: true,
            allow_suggestions: true,
            stateless_chunks: true,
            local_adapter_dir: adapter,
        }
    }

    pub fn chat_completion(
        &self,
        messages: &[Value],
        model_id: Option<&str>,
    ) -> Result<(String, BTreeMap<String, Value>), LlmError> {
        let url = format!("{}/chat/completions", self.base_url);
        let payload = json!({
            "model": model_id.unwrap_or(&self.model),
            "messages": messages,
            "temperature": self.temperature,
            "max_tokens": self.max_tokens,
            "chat_template_kwargs": {"enable_thinking": self.enable_thinking},
        });
        let client = Client::builder()
            .timeout(Duration::from_secs(self.timeout_secs))
            .build()
            .map_err(|e| LlmError::new(e.to_string()))?;
        let resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&payload)
            .send()
            .map_err(|e| {
                let mut err = LlmError::new(e.to_string());
                if e.is_timeout() {
                    err.is_timeout = true;
                }
                err
            })?;
        let status = resp.status().as_u16();
        let txt = resp.text().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(LlmError::new(format!("Proofreader HTTP {status}: {txt}")).with_status(status));
        }
        let data: Value = serde_json::from_str(&txt).map_err(|e| LlmError::new(e.to_string()))?;
        let content = data
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut meta = BTreeMap::new();
        if let Some(usage) = data.get("usage").and_then(|v| v.as_object()) {
            for (k, v) in usage {
                meta.insert(k.clone(), v.clone());
            }
        }
        Ok((content, meta))
    }
}

pub struct ProofreaderChat<'a> {
    backend: &'a ProofreaderBackend,
    system_prompt: String,
    model_id: String,
    apply_guards: bool,
    allow_suggestions: bool,
    stateless_chunks: bool,
    history: Vec<Value>,
    last_meta: BTreeMap<String, Value>,
}

impl<'a> LlmChat for ProofreaderChat<'a> {
    fn send_text(&mut self, text: &str) -> Result<String, LlmError> {
        let raw_body = match chunk_header_re().find(text) {
            Some(m) => &text[m.end()..],
            None => text,
        };
        let (user_msg, masks) = if self.apply_guards {
            mask_protected_blocks(raw_body, true, true)
        } else {
            (text.to_string(), Vec::new())
        };
        let mut messages = vec![json!({"role": "system", "content": self.system_prompt})];
        if !self.stateless_chunks {
            messages.extend(self.history.iter().cloned());
        }
        messages.push(json!({"role": "user", "content": user_msg}));

        let (reply, meta) = self
            .backend
            .chat_completion(&messages, Some(&self.model_id))?;
        self.last_meta = meta;

        let final_text = if self.apply_guards {
            let guarded = enforce_post_guards(&user_msg, &reply, self.allow_suggestions);
            restore_protected_blocks(&guarded, &masks)
        } else {
            reply.clone()
        };
        if !self.stateless_chunks {
            self.history.push(json!({"role": "user", "content": user_msg}));
            self.history.push(json!({"role": "assistant", "content": reply}));
        }
        Ok(final_text)
    }

    fn send_parts(&mut self, parts: &[LlmPart]) -> Result<String, LlmError> {
        let joined: Vec<String> = parts
            .iter()
            .filter_map(|p| match p {
                LlmPart::Text(t) => Some(t.clone()),
                LlmPart::FileRef { uri, .. } => Some(uri.clone()),
                _ => None,
            })
            .collect();
        self.send_text(&joined.join("\n\n"))
    }

    fn last_metadata(&self) -> BTreeMap<String, Value> {
        self.last_meta.clone()
    }
}

impl LlmBackend for ProofreaderBackend {
    fn default_model(&self) -> &str {
        DEFAULT_MODEL
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn provider_tag(&self) -> &str {
        "Proofreader"
    }

    fn new_chat(
        &self,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<Box<dyn LlmChat>, LlmError> {
        // ProofreaderChat borrows &ProofreaderBackend; callers needing owned LlmChat can call new_owned_chat.
        let _ = (system_prompt, model_id);
        Err(LlmError::new("Use ProofreaderBackend::start_chat for borrowed chat"))
    }

    fn upload_file(&self, path: &Path) -> Result<LlmPart, LlmError> {
        let txt = fs::read_to_string(path).map_err(|e| LlmError::new(e.to_string()))?;
        Ok(LlmPart::Text(txt))
    }

    fn generate_content(
        &self,
        contents: &[LlmPart],
        model_id: Option<&str>,
    ) -> Result<(String, BTreeMap<String, Value>), LlmError> {
        let raw_prompt = contents
            .iter()
            .filter_map(|p| match p {
                LlmPart::Text(t) => Some(t.as_str()),
                LlmPart::FileRef { uri, .. } => Some(uri.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let is_tm = raw_prompt.contains("TRANSLATION WORDS") && raw_prompt.contains("CORE TEXTS:");
        let prompt_text = if is_tm {
            annotate_translation_matcher_prompt(&raw_prompt)
        } else {
            raw_prompt
        };
        let messages = vec![json!({"role": "user", "content": prompt_text})];
        let (raw_txt, meta) = self.chat_completion(&messages, model_id)?;
        let mut text = think_strip_re().replace(&raw_txt, "").into_owned();
        if is_tm && self.apply_guards {
            text = refine_translation_mapping(&text, &prompt_text);
        }
        Ok((text, meta))
    }
}

impl ProofreaderBackend {
    pub fn start_chat(&self, system_prompt: &str, model_id: Option<&str>) -> ProofreaderChat<'_> {
        let is_non_pr = system_prompt.contains("ONLY valid JSON")
            || system_prompt.contains("ONLY this JSON")
            || system_prompt.contains("पद-पाठः");
        ProofreaderChat {
            backend: self,
            system_prompt: system_prompt.to_string(),
            model_id: model_id.unwrap_or(&self.model).to_string(),
            apply_guards: self.apply_guards && !is_non_pr,
            allow_suggestions: self.allow_suggestions,
            stateless_chunks: self.stateless_chunks,
            history: Vec::new(),
            last_meta: BTreeMap::new(),
        }
    }
}

pub fn proofread_text(
    text: &str,
    backend: Option<&ProofreaderBackend>,
    clause_newlines: bool,
    suggest_corrections: bool,
    markdown_cleanup: bool,
    extra_instructions: &str,
) -> Result<String, LlmError> {
    let owned_b;
    let b = match backend {
        Some(existing) => existing,
        None => {
            owned_b = {
                let mut nb = ProofreaderBackend::new(None, None, None);
                nb.allow_suggestions = suggest_corrections;
                nb
            };
            &owned_b
        }
    };
    let prompt = build_system_prompt(
        clause_newlines,
        suggest_corrections,
        markdown_cleanup,
        extra_instructions,
        0,
    );
    let mut chat = b.start_chat(&prompt, None);
    chat.send_text(text)
}
