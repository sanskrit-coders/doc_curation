//! Shared LLM backend protocol (`doc_curation.llm.backend`).

use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone)]
pub enum LlmPart {
    Text(String),
    FileRef {
        uri: String,
        mime_type: String,
        local_path: Option<String>,
    },
    InlineBase64 {
        media_type: String,
        data: String,
    },
}

impl From<&str> for LlmPart {
    fn from(s: &str) -> Self {
        LlmPart::Text(s.to_string())
    }
}

impl From<String> for LlmPart {
    fn from(s: String) -> Self {
        LlmPart::Text(s)
    }
}

#[derive(Debug, Clone)]
pub struct LlmError {
    pub message: String,
    pub status_code: Option<u16>,
    pub status: Option<String>,
    pub retry_after: Option<f64>,
    pub rotate_without_persist: bool,
    pub is_timeout: bool,
}

impl LlmError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status_code: None,
            status: None,
            retry_after: None,
            rotate_without_persist: false,
            is_timeout: false,
        }
    }

    pub fn with_status(mut self, code: u16) -> Self {
        self.status_code = Some(code);
        self
    }

    pub fn is_dead_credential(&self) -> bool {
        if matches!(self.status_code, Some(401 | 403)) {
            return true;
        }
        if let Some(ref st) = self.status {
            let up = st.to_uppercase();
            if up == "UNAUTHENTICATED" || up == "PERMISSION_DENIED" {
                return true;
            }
        }
        let lower = self.message.to_lowercase();
        lower.contains("api key not valid")
            || lower.contains("api_key_invalid")
            || lower.contains("invalid_api_key")
            || lower.contains("invalid api key")
            || lower.contains("invalid credential")
            || lower.contains("authentication_error")
            || lower.contains("account_state_invalid")
            || lower.contains("deleted or disabled")
    }

    pub fn is_retryable(&self) -> bool {
        if self.is_timeout {
            return true;
        }
        if matches!(self.status_code, Some(429 | 500 | 502 | 503 | 504 | 529)) {
            return true;
        }
        if let Some(ref st) = self.status {
            let up = st.to_uppercase();
            if matches!(
                up.as_str(),
                "RESOURCE_EXHAUSTED" | "INTERNAL" | "UNAVAILABLE" | "DEADLINE_EXCEEDED"
            ) {
                return true;
            }
        }
        let lower = self.message.to_lowercase();
        lower.contains("resource_exhausted")
            || self.message.contains("429")
            || self.message.contains("500")
            || self.message.contains("502")
            || self.message.contains("503")
            || self.message.contains("504")
            || self.message.contains("529")
            || lower.contains("quota")
            || lower.contains("rate limit")
            || lower.contains("rate_limit")
            || lower.contains("retrydelay")
            || lower.contains("internal")
            || lower.contains("unavailable")
            || lower.contains("deadline")
            || lower.contains("overloaded")
            || lower.contains("try again")
            || lower.contains("timeout")
            || lower.contains("timed out")
            || lower.contains("connection")
            || lower.contains("reset")
            || lower.contains("temporarily")
    }

    pub fn should_rotate_key(&self) -> bool {
        if self.status_code == Some(429) {
            return true;
        }
        if matches!(self.status_code, Some(500 | 502 | 503 | 504 | 529)) {
            return false;
        }
        if let Some(ref st) = self.status {
            let up = st.to_uppercase();
            if up == "RESOURCE_EXHAUSTED" {
                return true;
            }
            if matches!(up.as_str(), "INTERNAL" | "UNAVAILABLE" | "DEADLINE_EXCEEDED") {
                return false;
            }
        }
        let lower = self.message.to_lowercase();
        lower.contains("resource_exhausted")
            || lower.contains("quota")
            || lower.contains("rate limit")
            || lower.contains("rate_limit")
            || lower.contains("retrydelay")
            || lower.contains("please retry in")
            || self.message.contains("429")
    }
}

impl fmt::Display for LlmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for LlmError {}

impl From<String> for LlmError {
    fn from(s: String) -> Self {
        Self::new(s)
    }
}

pub trait LlmChat {
    fn send_text(&mut self, text: &str) -> Result<String, LlmError>;
    fn send_parts(&mut self, parts: &[LlmPart]) -> Result<String, LlmError>;
    fn last_metadata(&self) -> BTreeMap<String, Value>;
}

pub trait LlmBackend {
    fn default_model(&self) -> &str;
    fn model(&self) -> &str;
    fn provider_tag(&self) -> &str;
    fn new_chat(
        &self,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<Box<dyn LlmChat>, LlmError>;
    fn upload_file(&self, path: &std::path::Path) -> Result<LlmPart, LlmError>;
    fn generate_content(
        &self,
        contents: &[LlmPart],
        model_id: Option<&str>,
    ) -> Result<(String, BTreeMap<String, Value>), LlmError>;
}
