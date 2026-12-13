//! Port of pure/algorithmic parts of `doc_curation.sanskrit.hyphenator.token_map`.
//! LLM/JSON callers and md_curation details-dir orchestration stay in Python shell.

use fancy_regex::Regex as FRegex;
use std::collections::{HashMap, HashSet};

use crate::llm::proofreader::guards::{canonical_sandhi_skeleton, rejoin_merger_violations};
use crate::sanskrit::accent::sandhi_check::devanagari_to_slp1;

fn dev_compound_token_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    // Python: [\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff]+(?:[-–][...]+)*
    R.get_or_init(|| FRegex::new(r"[\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff]+(?:[-–][\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff]+)*").unwrap())
}
fn invalid_halant_hyphen_vowel_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"\S*म्[-–][आअइईउऊएऐओऔ]\S*").unwrap())
}
fn dangling_mark_after_sep_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[\s\-–]\p{M}").unwrap())
}

pub const FORBIDDEN_OUTPUT_CHARS: &[char] = &['\n','\r','<','>','[',']','`'];

const SAFE_BRIDGE_TAILS: &[&str] = &[
  "vat","vAn","vatt","maya","mat","mAn","varR","vajr","vAh","vAs",
  "darp","dIp","darS","dAn","nAy","nAT","mAr","mUr","mUl",
];
const SANDHI_VOWEL_RIGHT_PREFIXES: &[&str] = &[
  "Ahus","AhUya","Ahut","AsIt","AsId","AsIn","eva","evam","iti","api",
  "abrav","uvAc","anAs","akzay","arjun","antik","apaty","Arjav","AjYA",
  "AnIy","Atm","fzay","fzI",
];

fn safe_short_stems() -> HashSet<&'static str> {
    [
        "tva","sma","hA","vA","cA","nara","sura","gaja","ratha","vara",
        "para","sama","jana","vana","mana","dana","pAna","bANa","kAma",
        "nAma","rAma","sAma","yAma","yama","dama","Sama","tama","hima",
        "sImA","mahA","sadA","yadA","tadA","kadA","ekA","umA","ramA",
        "raTA","kila","deva","bahu","mita","hita","jita","gata","hata",
        "nava","Siva","yuga","pada","mada","suta","dAna","pAda","vAda",
    ].into_iter().collect()
}

pub fn collect_long_unsplit_devanagari_tokens(text: &str, min_slp1_chars: usize) -> Vec<String> {
    if text.is_empty() || min_slp1_chars == 0 { return vec![]; }
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for m in dev_compound_token_re().find_iter(text) {
        if let Ok(mat) = m {
            let tok = mat.as_str();
            if tok.contains('-') || tok.contains('–') || seen.contains(tok) { continue; }
            let slp = devanagari_to_slp1(tok);
            if slp.chars().count() >= min_slp1_chars {
                seen.insert(tok.to_string());
                out.push(tok.to_string());
            }
        }
    }
    out
}

/// Lexicon access for bridge-split heuristic.
pub trait WordCount {
    fn word_count_slp1(&self, slp_w: &str) -> i64;
}

pub fn has_suspicious_consonant_bridge_split(split_token: &str, lex: &dyn WordCount) -> bool {
    if split_token.is_empty() || (!split_token.contains('-') && !split_token.contains('–')) {
        return false;
    }
    let safe_short = safe_short_stems();
    for seg in split_token.split(' ') {
        let parts: Vec<&str> = seg.split(|c| c == '-' || c == '–').collect();
        if parts.len() <= 1 { continue; }
        for i in 0..(parts.len()-1) {
            let ls = devanagari_to_slp1(parts[i]);
            let rs = devanagari_to_slp1(parts[i+1]);
            if ls.is_empty() || rs.is_empty() { continue; }
            let rs_chars: Vec<char> = rs.chars().collect();
            let ls_chars: Vec<char> = ls.chars().collect();
            if rs_chars.len() >= 4 {
                let r0 = rs_chars[0];
                let r1 = rs_chars[1];
                let l_last = *ls_chars.last().unwrap_or(&'x');
                let vowels = "aAiIuUfFeEoO";
                if "mnydv".contains(r0) && vowels.contains(r1) && vowels.contains(l_last)
                    && lex.word_count_slp1(&rs) == 0
                    && !SAFE_BRIDGE_TAILS.iter().any(|t| rs.starts_with(t))
                {
                    let rs_rest: String = rs_chars[1..].iter().collect();
                    if lex.word_count_slp1(&rs_rest) >= 2 || SANDHI_VOWEL_RIGHT_PREFIXES.iter().any(|p| rs_rest.starts_with(p)) {
                        return true;
                    }
                }
            }
            // clipped short a/Ā stem
            let part = parts[i];
            if !part.starts_with('्') && lex.word_count_slp1(&ls) == 0 {
                if ls.ends_with('a') || ls.ends_with('A') {
                    let lcount = ls_chars.len();
                    if (2..=6).contains(&lcount) && !safe_short.contains(ls.as_str()) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[derive(Clone, Debug)]
pub struct ValidationResult {
    pub cleaned: String,
    pub reason: Option<String>,
}

pub fn validate_devanagari_hyphen_edit(raw_token: &str, candidate: &str, reject_consonant_bridge: bool, lex: Option<&dyn WordCount>) -> ValidationResult {
    if candidate.trim().is_empty() {
        return ValidationResult { cleaned: candidate.to_string(), reason: Some("empty_or_non_str".into()) };
    }
    // normalize whitespace
    let ws = FRegex::new(r"\s+").unwrap();
    let mut cleaned = ws.replace_all(candidate.trim(), " ").to_string();
    if cleaned.chars().any(|c| FORBIDDEN_OUTPUT_CHARS.contains(&c)) {
        return ValidationResult { cleaned, reason: Some("unsafe_chars".into()) };
    }
    if invalid_halant_hyphen_vowel_re().is_match(&cleaned).unwrap_or(false) {
        return ValidationResult { cleaned, reason: Some("halant_hyphen_vowel".into()) };
    }
    cleaned = rejoin_merger_violations(raw_token, &cleaned);
    if dangling_mark_after_sep_re().is_match(&cleaned).unwrap_or(false) {
        return ValidationResult { cleaned, reason: Some("dangling_mark".into()) };
    }
    if canonical_sandhi_skeleton(raw_token) != canonical_sandhi_skeleton(&cleaned) {
        return ValidationResult { cleaned, reason: Some("skeleton_mismatch".into()) };
    }
    for space_seg in cleaned.split(' ') {
        let hyphen_parts: Vec<&str> = space_seg.split(|c| c == '-' || c == '–').collect();
        if hyphen_parts.iter().any(|p| p.is_empty() || *p == "्") {
            return ValidationResult { cleaned, reason: Some("dangling_part".into()) };
        }
    }
    if reject_consonant_bridge {
        if let Some(lex) = lex {
            if has_suspicious_consonant_bridge_split(&cleaned, lex) {
                return ValidationResult { cleaned, reason: Some("consonant_bridge".into()) };
            }
        }
    }
    ValidationResult { cleaned, reason: None }
}

pub fn is_valid_devanagari_hyphen_edit(raw_token: &str, candidate: &str, reject_consonant_bridge: bool, lex: Option<&dyn WordCount>) -> bool {
    validate_devanagari_hyphen_edit(raw_token, candidate, reject_consonant_bridge, lex).reason.is_none()
}

pub fn build_validated_hyphenation_map(
    raw_map: &HashMap<String, String>,
    excluded_tokens: &HashSet<String>,
    keep_unchanged: bool,
    reject_consonant_bridge: bool,
    lex: Option<&dyn WordCount>,
) -> (HashMap<String, String>, Vec<(String, String, String)>) {
    let mut accepted: HashMap<String, String> = HashMap::new();
    let mut rejected: Vec<(String,String,String)> = Vec::new();
    for (raw_tok, cand) in raw_map {
        if excluded_tokens.contains(raw_tok) { continue; }
        let vr = validate_devanagari_hyphen_edit(raw_tok, cand, reject_consonant_bridge, lex);
        if let Some(reason) = vr.reason {
            rejected.push((raw_tok.clone(), cand.clone(), reason));
            continue;
        }
        if vr.cleaned != *raw_tok || keep_unchanged {
            accepted.insert(raw_tok.clone(), vr.cleaned);
        }
    }
    (accepted, rejected)
}

pub fn apply_hyphenation_map(text: &str, token_map: &HashMap<String, String>) -> (String, usize) {
    if text.is_empty() { return (text.to_string(), 0); }
    // Build effective map
    let mut effective: HashMap<String, String> = HashMap::new();
    for (k,v) in token_map {
        if !k.is_empty() && v != k { effective.insert(k.clone(), v.clone()); }
    }
    if effective.is_empty() { return (text.to_string(), 0); }

    // Fast path: all keys are single dev compound tokens
    let all_compound = effective.keys().all(|k| {
        let mut it = dev_compound_token_re().find_iter(k);
        match (it.next(), it.next()) {
            (Some(Ok(m)), None) => m.as_str() == k,
            _ => false,
        }
    });

    if all_compound {
        let mut n: usize = 0;
        let mut out = String::new();
        let mut last = 0usize;
        for m in dev_compound_token_re().find_iter(text) {
            if let Ok(mat) = m {
                out.push_str(&text[last..mat.start()]);
                let tok = mat.as_str();
                if let Some(rep) = effective.get(tok) {
                    out.push_str(rep);
                    n += 1;
                } else {
                    out.push_str(tok);
                }
                last = mat.end();
            }
        }
        out.push_str(&text[last..]);
        return (out, n);
    }

    // Fallback: longest keys first, boundary-aware
    let mut keys: Vec<String> = effective.keys().cloned().collect();
    keys.sort_by(|a,b| b.chars().count().cmp(&a.chars().count()).then(a.cmp(b)));
    let mut out = text.to_string();
    let mut n: usize = 0;
    for k in keys {
        if let Some(v) = effective.get(&k) {
            // simple replace with boundary checks is hard with unicode; do naive scan
            let mut res = String::new();
            let mut i = 0usize;
            let chars: Vec<char> = out.chars().collect();
            let kchars: Vec<char> = k.chars().collect();
            while i < chars.len() {
                if i + kchars.len() <= chars.len() && chars[i..i+kchars.len()] == kchars[..] {
                    let before_ok = if i == 0 { true } else {
                        let bc = chars[i-1];
                        !is_dev_letter(bc) && bc != '-' && bc != '–'
                    };
                    let after_idx = i + kchars.len();
                    let after_ok = if after_idx >= chars.len() { true } else {
                        let ac = chars[after_idx];
                        if is_dev_letter(ac) { false }
                        else if (ac == '-' || ac == '–') && after_idx + 1 < chars.len() && is_dev_letter(chars[after_idx+1]) { false }
                        else { true }
                    };
                    if before_ok && after_ok {
                        res.push_str(v);
                        n += 1;
                        i += kchars.len();
                        continue;
                    }
                }
                res.push(chars[i]);
                i += 1;
            }
            out = res;
        }
    }
    (out, n)
}

fn is_dev_letter(c: char) -> bool {
    ('\u{0900}'..='\u{0963}').contains(&c) || ('\u{0971}'..='\u{097F}').contains(&c) || ('\u{1CD0}'..='\u{1CFF}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct NullLex;
    impl WordCount for NullLex { fn word_count_slp1(&self, _slp_w: &str) -> i64 { 0 } }

    #[test]
    fn test_collect_long_unsplit() {
        let got = collect_long_unsplit_devanagari_tokens("एवमृग्भिश्चान्यैरस्तुवत्। नमः", 20);
        assert!(got.contains(&"एवमृग्भिश्चान्यैरस्तुवत्".to_string()));
    }

    #[test]
    fn test_validate_basic() {
        let vr = validate_devanagari_hyphen_edit("तत्", "तत्-", false, None);
        assert_eq!(vr.reason.as_deref(), Some("dangling_part"));
        let vr2 = validate_devanagari_hyphen_edit("एवमस्तु", "एवम्-अस्तु", false, None);
        assert_eq!(vr2.reason.as_deref(), Some("halant_hyphen_vowel"));
    }

    #[test]
    fn test_apply_map() {
        let mut m = HashMap::new();
        m.insert("भर-तर्ष-भ".to_string(), "भरतर्षभ".to_string());
        let (out, n) = apply_hyphenation_map("यद् वृत्तं भर-तर्ष-भ।।", &m);
        assert_eq!(n, 1);
        assert!(out.contains("भरतर्षभ"));
    }
}
