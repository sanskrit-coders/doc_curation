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

use md_curation::content_processor::details::common as details_common;
use md_curation::library as md_library;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const RESIDUAL_PROMPT_HEADER: &str = "Split each long Devanagari Sanskrit compound/sandhi token by inserting ONLY spaces (between separable words, e.g. `मन्त्रैः + अनलैः` -> `मन्त्रैर् अनलैः`) and hyphens `-` (inside samasa compounds, e.g. `देव-दत्तः`), keeping every vowel merger intact and preserving exact sandhi skeleton. Return ONLY a JSON object `{raw_token: split_token}`.\n\n";

pub fn collect_long_tokens_in_details_dir(
    dir_path: &Path,
    title_pattern: &str,
    min_slp1_chars: usize,
) -> Result<BTreeMap<String, String>, String> {
    let md_files = md_library::get_md_files_from_path(&dir_path.to_string_lossy(), "**/*.md", None)
        .map_err(|e| e.to_string())?;
    let mut contexts: BTreeMap<String, String> = BTreeMap::new();
    for mut mf in md_files {
        let (_, content) = mf.read().map_err(|e| e.to_string())?;
        let blocks = details_common::parse_details(&content, Some(title_pattern), false, true, false, true)
            .map_err(|e| e.to_string())?;
        for blk in blocks {
            for tok in collect_long_unsplit_devanagari_tokens(&blk.body, min_slp1_chars) {
                contexts.entry(tok).or_insert_with(|| {
                    blk.body.lines().next().unwrap_or("").chars().take(160).collect()
                });
            }
        }
    }
    Ok(contexts)
}

impl WordCount for super::lexicon::MarisaLexicon {
    fn word_count_slp1(&self, slp_w: &str) -> i64 {
        super::lexicon::HyphenLexicon::word_count_slp1(self, slp_w)
    }
}

pub fn apply_hyphenation_map_to_details_text(
    text: &str,
    hyphen_map: &HashMap<String, String>,
    title_pattern: &str,
) -> Result<(String, usize, usize), String> {
    let excl = HashSet::new();
    let (accepted, _) = build_validated_hyphenation_map(hyphen_map, &excl, false, false, Some(super::lexicon::MarisaLexicon::global()));
    if accepted.is_empty() {
        return Ok((text.to_string(), 0, 0));
    }
    let blocks_modified = std::cell::Cell::new(0usize);
    let token_replacements = std::cell::Cell::new(0usize);
    let out = details_common::replace_detail_blocks(
        text,
        &|blk| {
            let (new_body, n) = apply_hyphenation_map(&blk.body, &accepted);
            if n == 0 {
                return blk.raw.clone();
            }
            blocks_modified.set(blocks_modified.get() + 1);
            token_replacements.set(token_replacements.get() + n);
            blk.raw.replacen(&blk.body, &new_body, 1)
        },
        Some(title_pattern),
        false,
        true,
        true,
    )
    .map_err(|e| e.to_string())?;
    Ok((out, blocks_modified.get(), token_replacements.get()))
}

pub fn apply_hyphenation_map_to_details_dir(
    dir_path: &Path,
    hyphen_map: &HashMap<String, String>,
    title_pattern: &str,
    validate: bool,
    apply: bool,
) -> Result<BTreeMap<String, usize>, String> {
    let excl = HashSet::new();
    let (accepted, rejected) = if validate {
        build_validated_hyphenation_map(hyphen_map, &excl, false, false, Some(super::lexicon::MarisaLexicon::global()))
    } else {
        (hyphen_map.clone(), Vec::new())
    };
    let md_files = md_library::get_md_files_from_path(&dir_path.to_string_lossy(), "**/*.md", None)
        .map_err(|e| e.to_string())?;
    let mut stats: BTreeMap<String, usize> = BTreeMap::new();
    stats.insert("accepted_keys".into(), accepted.len());
    stats.insert("rejected_keys".into(), rejected.len());
    stats.insert("files_checked".into(), md_files.len());
    stats.insert("files_modified".into(), 0);
    stats.insert("blocks_modified".into(), 0);
    stats.insert("token_replacements".into(), 0);

    if accepted.is_empty() {
        return Ok(stats);
    }
    for mut mf in md_files {
        let (meta, content) = mf.read().map_err(|e| e.to_string())?;
        let (new_c, nb, nt) =
            apply_hyphenation_map_to_details_text(&content, &accepted, title_pattern)?;
        if nt > 0 {
            *stats.get_mut("files_modified").unwrap() += 1;
            *stats.get_mut("blocks_modified").unwrap() += nb;
            *stats.get_mut("token_replacements").unwrap() += nt;
            if apply {
                mf.dump_to_file(&meta, &new_c, false, false)
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(stats)
}

fn has_suspicious_single_char_space_seg(text: &str) -> bool {
    text.split(' ')
        .any(|seg| seg.chars().count() == 1 && !matches!(seg, "स" | "च" | "न"))
}

pub fn partition_tokens_with_hyphene<F>(
    token_contexts: &BTreeMap<String, String>,
    hyphene_fn: Option<&F>,
) -> (HashMap<String, String>, BTreeMap<String, String>)
where
    F: Fn(&str) -> String,
{
    let keys: Vec<String> = token_contexts.keys().cloned().collect();
    if keys.is_empty() {
        return (HashMap::new(), BTreeMap::new());
    }
    let joined = keys.join("\n");
    let out = match hyphene_fn {
        Some(f) => f(&joined),
        None => super::hyphene(&joined, false),
    };
    let recover_re = regex::Regex::new(r"([म्त्न्]्)[-–]([आअइईउऊएऐओऔ])").unwrap();
    let lex = super::lexicon::MarisaLexicon::global();
    let mut accepted = HashMap::new();
    let mut residual = BTreeMap::new();
    for (k, v) in keys.iter().zip(out.lines()) {
        let norm = recover_re.replace_all(v.trim(), "$1 $2").into_owned();
        let vr = validate_devanagari_hyphen_edit(k, &norm, true, Some(lex));
        if vr.reason.is_none()
            && vr.cleaned != *k
            && !has_suspicious_single_char_space_seg(&vr.cleaned)
        {
            accepted.insert(k.clone(), vr.cleaned);
        } else {
            residual.insert(k.clone(), token_contexts[k].clone());
        }
    }
    (accepted, residual)
}

fn parse_json_map(raw: &str) -> Result<HashMap<String, String>, String> {
    let text = raw.trim();
    let fence = regex::Regex::new(r"(?s)```(?:json)?\s*(\{.*?\})\s*```").unwrap();
    let cand = fence
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .unwrap_or(text);
    let v: Value = serde_json::from_str(cand).map_err(|e| e.to_string())?;
    let obj = v.as_object().ok_or_else(|| "Expected JSON object".to_string())?;
    let mut map = HashMap::new();
    for (k, val) in obj {
        if let Some(s) = val.as_str() {
            map.insert(k.clone(), s.to_string());
        }
    }
    Ok(map)
}

#[allow(clippy::too_many_arguments)]
pub fn curate_residual_tokens_with_llm<F>(
    token_contexts: &BTreeMap<String, String>,
    checkpoint_path: Option<&Path>,
    rejected_path: Option<&Path>,
    batch_size: usize,
    repair_batch_size: usize,
    repair_rejected: bool,
    mut llm_json_fn: F,
) -> Result<(BTreeMap<String, String>, BTreeMap<String, Vec<String>>), String>
where
    F: FnMut(&str) -> Result<Option<String>, String>,
{
    let mut curated: BTreeMap<String, String> = checkpoint_path
        .filter(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut rejected: BTreeMap<String, Vec<String>> = rejected_path
        .filter(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut todo: Vec<String> = token_contexts
        .keys()
        .filter(|k| !curated.contains_key(*k) && !rejected.contains_key(*k))
        .cloned()
        .collect();
    todo.sort_by(|a, b| {
        let la = devanagari_to_slp1(a).len();
        let lb = devanagari_to_slp1(b).len();
        lb.cmp(&la).then_with(|| a.cmp(b))
    });

    for chunk in todo.chunks(batch_size.max(1)) {
        let sub: BTreeMap<&str, &str> = chunk
            .iter()
            .map(|k| (k.as_str(), token_contexts[k].as_str()))
            .collect();
        let prompt = format!(
            "{RESIDUAL_PROMPT_HEADER}{}",
            serde_json::to_string(&sub).unwrap()
        );
        let Some(raw) = llm_json_fn(&prompt)? else {
            break;
        };
        let Ok(prop) = parse_json_map(&raw) else {
            continue;
        };
        let excl = HashSet::new();
        let (acc, rej) = build_validated_hyphenation_map(&prop, &excl, true, false, Some(super::lexicon::MarisaLexicon::global()));
        let mut rej_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (rk, bc, _) in rej {
            if let Some(ctx) = token_contexts.get(&rk) {
                rej_map.insert(rk, vec![ctx.clone(), bc]);
            }
        }
        for k in chunk {
            if let Some(v) = acc.get(k) {
                if !has_suspicious_consonant_bridge_split(v, super::lexicon::MarisaLexicon::global()) {
                    curated.insert(k.clone(), v.clone());
                    continue;
                }
            }
            if let Some(rv) = rej_map.get(k) {
                rejected.insert(k.clone(), rv.clone());
            } else if !curated.contains_key(k) {
                curated.insert(k.clone(), k.clone());
            }
        }
        if let Some(p) = checkpoint_path {
            if let Some(par) = p.parent() {
                let _ = fs::create_dir_all(par);
            }
            let _ = fs::write(p, serde_json::to_string_pretty(&curated).unwrap());
        }
        if !rej_map.is_empty() {
            if let Some(p) = rejected_path {
                if let Some(par) = p.parent() {
                    let _ = fs::create_dir_all(par);
                }
                let _ = fs::write(p, serde_json::to_string_pretty(&rejected).unwrap());
            }
        }
    }

    if repair_rejected && !rejected.is_empty() {
        let rep_keys: Vec<String> = rejected.keys().cloned().collect();
        for chunk in rep_keys.chunks(repair_batch_size.max(1)) {
            let sub: BTreeMap<&str, &Vec<String>> =
                chunk.iter().map(|k| (k.as_str(), &rejected[k])).collect();
            let prompt = format!(
                "These Sanskrit token splits failed our sandhi-skeleton or combining-mark checker. \
                Fix each entry `{{raw_token: [verse_line, bad_split]}}` by inserting ONLY spaces/hyphens while preserving \
                EVERY vowel merger and doubled consonant and never starting a part with a vowel mātrā. Return ONLY `{{raw_token: fixed_split}}`.\n\n{}",
                serde_json::to_string(&sub).unwrap()
            );
            let Some(raw) = llm_json_fn(&prompt)? else {
                break;
            };
            let Ok(prop) = parse_json_map(&raw) else {
                continue;
            };
            let excl = HashSet::new();
            let (rep_acc, _) = build_validated_hyphenation_map(&prop, &excl, true, false, Some(super::lexicon::MarisaLexicon::global()));
            for k in chunk {
                let cand = rep_acc.get(k).cloned().unwrap_or_else(|| k.clone());
                let final_v = if !has_suspicious_consonant_bridge_split(&cand, super::lexicon::MarisaLexicon::global()) {
                    cand
                } else {
                    k.clone()
                };
                curated.insert(k.clone(), final_v);
                rejected.remove(k);
            }
            if let Some(p) = checkpoint_path {
                let _ = fs::write(p, serde_json::to_string_pretty(&curated).unwrap());
            }
            if let Some(p) = rejected_path {
                let _ = fs::write(p, serde_json::to_string_pretty(&rejected).unwrap());
            }
        }
    }
    Ok((curated, rejected))
}

pub fn curate_details_dir<F>(
    dir_path: &Path,
    title_pattern: &str,
    min_slp1_chars: usize,
    hyphene_fn: Option<&F>,
    apply: bool,
) -> Result<BTreeMap<String, usize>, String>
where
    F: Fn(&str) -> String,
{
    let token_contexts = collect_long_tokens_in_details_dir(dir_path, title_pattern, min_slp1_chars)?;
    let (vetted, residual) = partition_tokens_with_hyphene(&token_contexts, hyphene_fn);
    let mut stats = apply_hyphenation_map_to_details_dir(dir_path, &vetted, title_pattern, true, apply)?;
    stats.insert("long_tokens_found".into(), token_contexts.len());
    stats.insert("hyphene_vetted".into(), vetted.len());
    stats.insert("residual_after_hyphene".into(), residual.len());
    Ok(stats)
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

    #[test]
    fn test_collect_apply_partition_and_curate_details_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let ch = tmp.path().join("001.md");
        fs::write(
            &ch,
            "+++\ntitle = 'test'\n+++\n\
            <details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n\
            ॐ नमः सर्वविघ्नविनायकेभ्यः।\n</details>\n\n\
            <details><summary>विश्वास-प्रस्तुतिः - अधिकः पाठः (पालिमारु-पाठः)</summary>\n\n\
            रथाश्वेभनरेन्द्राणां\n</details>\n\n\
            <details><summary>मूलम्</summary>\n\n\
            सर्वविघ्नविनायकेभ्यः।\n</details>\n",
        )
        .unwrap();
        let collected = collect_long_tokens_in_details_dir(tmp.path(), r"विश्वास-प्रस्तुतिः", 20).unwrap();
        assert_eq!(collected.keys().cloned().collect::<Vec<_>>(), vec!["सर्वविघ्नविनायकेभ्यः"]);

        let mut hm = HashMap::new();
        hm.insert("सर्वविघ्नविनायकेभ्यः".into(), "सर्व-विघ्न-विनायकेभ्यः".into());
        hm.insert("bad".into(), "mutated".into());
        let stats = apply_hyphenation_map_to_details_dir(tmp.path(), &hm, r"विश्वास-प्रस्तुतिः", true, true).unwrap();
        assert_eq!(stats["accepted_keys"], 1);
        assert_eq!(stats["rejected_keys"], 1);
        assert_eq!(stats["token_replacements"], 1);
        let on_disk = fs::read_to_string(&ch).unwrap();
        assert!(on_disk.contains("सर्व-विघ्न-विनायकेभ्यः।"));
        assert!(on_disk.contains("<details><summary>मूलम्</summary>\n\nसर्वविघ्नविनायकेभ्यः।"));

        // partition_tokens_with_hyphene
        let mut tc = BTreeMap::new();
        tc.insert("दिव्यानामस्त्राणामप्रसन्नताम्".into(), "दिव्यानामस्त्राणामप्रसन्नताम्".into());
        tc.insert("विक्रममेकमाहुस्तदा".into(), "विक्रममेकमाहुस्तदा".into());
        tc.insert("असम्भव्यम्".into(), "असम्भव्यम्".into());
        let fake_h = |t: &str| -> String {
            t.lines()
                .map(|ln| match ln {
                    "दिव्यानामस्त्राणामप्रसन्नताम्" => "दिव्यानाम्-अस्त्राणाम्-अप्रसन्नताम्",
                    "विक्रममेकमाहुस्तदा" => "विक्रमम् एक-माहुस्तदा",
                    other => other,
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let (vetted, residual) = partition_tokens_with_hyphene(&tc, Some(&fake_h));
        assert_eq!(
            vetted.get("दिव्यानामस्त्राणामप्रसन्नताम्").map(String::as_str),
            Some("दिव्यानाम् अस्त्राणाम् अप्रसन्नताम्")
        );
        assert_eq!(residual.len(), 2);

        // curate_residual_tokens_with_llm
        let ckpt = tmp.path().join("ckpt.json");
        let rej = tmp.path().join("rej.json");
        let mut calls = 0usize;
        let mut tc2 = BTreeMap::new();
        tc2.insert("सर्वविघ्नविनायकेभ्यः".into(), "ctx1".into());
        tc2.insert("धर्मार्थावभिसन्त्यज्य".into(), "ctx2".into());
        let (curated, rem_rej) = curate_residual_tokens_with_llm(&tc2, Some(&ckpt), Some(&rej), 10, 10, true, |_| {
            calls += 1;
            if calls == 1 {
                Ok(Some(format!(
                    "```json\n{}\n```",
                    json!({
                        "सर्वविघ्नविनायकेभ्यः": "सर्व-विघ्न-विनायकेभ्यः",
                        "धर्मार्थावभिसन्त्यज्य": "धर्म-ार्थाव् अभिसन्त्यज्य",
                    })
                )))
            } else {
                Ok(Some(json!({"धर्मार्थावभिसन्त्यज्य": "धर्मार्थाव् अभिसन्त्यज्य"}).to_string()))
            }
        })
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(curated["सर्वविघ्नविनायकेभ्यः"], "सर्व-विघ्न-विनायकेभ्यः");
        assert_eq!(curated["धर्मार्थावभिसन्त्यज्य"], "धर्मार्थाव् अभिसन्त्यज्य");
        assert!(rem_rej.is_empty());
    }
}
