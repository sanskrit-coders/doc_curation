//! Port of pure helpers from `doc_curation.sanskrit.hyphenator.iast`.
//! Sandhi/merger validation remains in the Python shell (depends on guards).

use fancy_regex::Regex as FRegex;
use std::collections::HashMap;

fn protected_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?s)\[\[[^\]]+\]\]|\[\^[^\]\n]+\]|https?://\S+|<[^>]+>").unwrap())
}
fn iast_char_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[āīūṛṝḷḹṅñṭḍṇśṣṃḥĀĪŪṚṜḶḸṄÑṬḌṆŚṢṂḤ]").unwrap())
}
fn edge_punct_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r#"^([*"'‘“(-]*)(.+?)([*"'’”.,;:!?)/-]*)$"#).unwrap())
}

pub fn has_iast_diacritic(text: &str) -> bool {
    iast_char_re().is_match(text).unwrap_or(false)
}

/// Transliterate IAST text to lowercased Devanagari for sandhi checking.
/// Uses sanscript crate for IAST->DEV.
pub fn iast_to_devanagari(text: &str) -> String {
    let cleaned = text.replace("ṁ", "ṃ").replace("Ṁ", "Ṃ").replace("’", "'");
    let lower = cleaned.to_lowercase();
    sanscript::transliterate(&lower, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari)
}

/// Replace protected spans with sentinels. Returns (masked, masks).
/// Note: the Python version also masks <details> blocks via md_curation; this
/// Rust version handles the regex-protected spans. The Python shell handles
/// details-block masking for full fidelity.
pub fn mask_iast_protected_spans_regex(text: &str, sentinel_prefix: &str, sentinel_suffix: &str) -> (String, HashMap<String, String>) {
    let mut masks: HashMap<String, String> = HashMap::new();
    let mut out = String::new();
    let mut last = 0usize;
    for m in protected_re().find_iter(text) {
        if let Ok(mat) = m {
            out.push_str(&text[last..mat.start()]);
            let raw = mat.as_str().to_string();
            let key = format!("{}{:04}{}", sentinel_prefix, masks.len(), sentinel_suffix);
            masks.insert(key.clone(), raw);
            out.push_str(&key);
            last = mat.end();
        }
    }
    out.push_str(&text[last..]);
    (out, masks)
}

pub fn restore_iast_protected_spans(text: &str, masks: &HashMap<String, String>) -> String {
    let mut out = text.to_string();
    for (k, v) in masks {
        out = out.replace(k, v);
    }
    out
}

pub fn split_edge_punctuation(token: &str) -> Option<(String, String, String)> {
    let caps = edge_punct_re().captures(token).ok()??;
    Some((caps.get(1)?.as_str().to_string(), caps.get(2)?.as_str().to_string(), caps.get(3)?.as_str().to_string()))
}
