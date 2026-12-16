//! Port of pure parts of `doc_curation.llm.proofreader.accent_helper`.
//! Dict parsing/indexing/lookup ported. Samasa decomposition is delegated
//! to Python glue (which can use Rust samasa + Python lexicon) to preserve
//! hyphenator-backed behavior.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::HashMap;
use std::sync::{OnceLock, Mutex};

use sanscript::accent as sa;

fn re_f(p: &str) -> FRegex { FRegex::new(p).unwrap() }

pub const DEFAULT_DICT_ROOT: &str = "/home/vvasuki/gitland/indic-dict/dicts";

pub const PADASVARA_REL_PATHS: &[(&str, &str)] = &[
    ("RV", "stardict-sanskrit-kAvya/rv-padasvara-dev/rv-padasvara-dev.babylon"),
    ("TS", "stardict-sanskrit-kAvya/kyv-ts-padasvara/kyv-ts-padasvara.babylon"),
    ("AV", "stardict-sanskrit-kAvya/av-padasvara/av-padasvara.babylon"),
    ("MW", "stardict-sanskrit/sa-head/en-entries/mw-cologne/mw-cologne.babylon"),
];

static DICT_CACHE: OnceLock<Mutex<HashMap<String, HashMap<String, Vec<String>>>>> = OnceLock::new();
fn cache() -> &'static Mutex<HashMap<String, HashMap<String, Vec<String>>>> {
    DICT_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn padasvara_data_available(dict_root: &str) -> bool {
    PADASVARA_REL_PATHS.iter().all(|(_, rel)| std::path::Path::new(dict_root).join(rel).is_file())
}

fn load_babylon_index(path: &str) -> HashMap<String, Vec<String>> {
    {
        let c = cache().lock().unwrap();
        if let Some(v) = c.get(path) { return v.clone(); }
    }
    let mut idx: HashMap<String, Vec<String>> = HashMap::new();
    let Ok(raw) = std::fs::read_to_string(path) else {
        cache().lock().unwrap().insert(path.to_string(), idx.clone());
        return idx;
    };
    let is_padasvara = std::path::Path::new(path).file_name().and_then(|s| s.to_str()).unwrap_or("").contains("padasvara");
    for entry in raw.split("\n\n") {
        if entry.starts_with('#') { continue; }
        let mut parts = entry.splitn(2, '\n');
        let head = parts.next().unwrap_or("");
        let body = parts.next().unwrap_or("");
        if head.is_empty() || body.is_empty() || head.starts_with('#') { continue; }
        if path.contains("mw-cologne") && !body.contains('॑') && !body.contains('\u{1cd3}') { continue; }
        let snippet = if is_padasvara {
            let first = body.split("<br>").next().unwrap_or("");
            re_f(r"<[^>]+>").replace_all(first, "").trim().chars().take(110).collect::<String>()
        } else {
            let no_tags = re_f(r"<[^>]+>").replace_all(body, " ").to_string();
            let collapsed = re_f(r"\s+").replace_all(&no_tags, " ").trim().to_string();
            collapsed.chars().take(110).collect::<String>()
        };
        let lead_tok = snippet.split_whitespace().next().unwrap_or("").to_string();
        for h in head.split('|') {
            let h_clean = sa::strip_accents(h.trim_end_matches('+').trim());
            if h_clean.is_empty() { continue; }
            let existing = idx.entry(h_clean).or_insert_with(Vec::new);
            if existing.iter().any(|s| s == &snippet) { continue; }
            let has_same_lead = !lead_tok.is_empty() && existing.iter().any(|ex| ex.split_whitespace().next().unwrap_or("") == lead_tok);
            if !has_same_lead || existing.len() < 6 {
                existing.push(snippet.clone());
            }
        }
    }
    cache().lock().unwrap().insert(path.to_string(), idx.clone());
    idx
}

pub fn lookup_query(q: &str, dict_root: &str) -> Option<String> {
    let mut tag_snippets: Vec<String> = Vec::new();
    for (label, rel) in PADASVARA_REL_PATHS {
        let dpath = std::path::Path::new(dict_root).join(rel).to_string_lossy().to_string();
        let idx = load_babylon_index(&dpath);
        if let Some(found) = idx.get(q) {
            let limit = 4usize;
            let joined = found.iter().take(limit).cloned().collect::<Vec<_>>().join(" ; ");
            tag_snippets.push(format!("*{}*: {}", label, joined));
        }
    }
    if tag_snippets.is_empty() { None } else { Some(format!("- {}: {}", q, tag_snippets.join(" | "))) }
}

pub fn stem_fallbacks(clean_tok: &str) -> Vec<String> {
    let suffixes = ["ेभ्यः","ाभ्याम्","ाणाम्","ानाम्","स्य","ाय","ात्","ेन","ेषु","भिः","म्","ान्","ाः","ः","त्","न्","ं"];
    let mut stems: Vec<String> = Vec::new();
    for suf in suffixes {
        if clean_tok.ends_with(suf) && clean_tok.chars().count() - suf.chars().count() >= 2 {
            let base: String = clean_tok.chars().take(clean_tok.chars().count() - suf.chars().count()).collect();
            if suf.starts_with('ा') || suf.starts_with('े') {
                for cand in [base.clone(), format!("{}न्", base), format!("{}स्", base), format!("{}आ", base)] {
                    if !stems.contains(&cand) { stems.push(cand); }
                }
            } else {
                if !stems.contains(&base) { stems.push(base); }
            }
        }
    }
    stems
}

/// Pure lookup over precomputed member candidates (decomposition done by caller).
pub fn retrieve_accent_candidates_from_members(mula_text: &str, dict_root: &str, member_candidates_by_token: &HashMap<String, Vec<String>>) -> Vec<String> {
    let bare = sa::strip_accents(mula_text);
    let mut tokens: Vec<String> = Vec::new();
    for m in re_f(r"[\u0900-\u0963\u0971-\u097f\-ऽ]+").find_iter(&bare) {
        if let Ok(m) = m { let t=m.as_str().to_string(); if t.chars().count()>=2 { tokens.push(t); } }
    }
    let mut seen_queries: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut hits: Vec<String> = Vec::new();

    for tok in tokens {
        let clean_tok = tok.replace('-', "").replace("ऽ", "");
        let mut whole_cands: Vec<String> = vec![clean_tok.clone()];
        for s in stem_fallbacks(&clean_tok) { if !whole_cands.contains(&s) { whole_cands.push(s); } }
        let member_cands = member_candidates_by_token.get(&tok).cloned().unwrap_or_default();
        let mut all_cands = whole_cands;
        for mc in member_cands {
            if !all_cands.contains(&mc) { all_cands.push(mc.clone()); }
            for s in stem_fallbacks(&mc) { if !all_cands.contains(&s) { all_cands.push(s); } }
        }
        for q in all_cands {
            if q.chars().count() < 2 || seen_queries.contains(&q) { continue; }
            seen_queries.insert(q.clone());
            if let Some(hit) = lookup_query(&q, dict_root) {
                hits.push(hit);
                if hits.len() >= 40 { return hits; }
            }
        }
    }
    hits
}

pub fn format_padapatha_user_prompt(mula_text: &str, us_proj: &str, commentary_text: &str, translation_text: &str, lexicon_hits: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("मूलम्:\n{}", mula_text.trim()));
    parts.push(format!("US-ACCENT PROJECTION OF मूलम्:\n{}", us_proj));
    if !translation_text.trim().is_empty() { parts.push(format!("TRANSLATION:\n{}", translation_text.trim())); }
    if !commentary_text.trim().is_empty() {
        let ct: String = commentary_text.trim().chars().take(2000).collect();
        parts.push(format!("COMMENTARY:\n{}", ct));
    }
    if !lexicon_hits.is_empty() {
        let mut s = String::from("RETRIEVED LEXICON CANDIDATES:\n");
        for (i, h) in lexicon_hits.iter().take(40).enumerate() { if i>0 { s.push('\n'); } s.push_str(h); }
        parts.push(s);
    }
    parts.join("\n\n")
}

pub fn retrieve_accent_candidates(mula_text: &str, dict_root: Option<&str>) -> Vec<String> {
    let root = dict_root.unwrap_or(DEFAULT_DICT_ROOT);
    let bare = sa::strip_accents(mula_text);
    let lex = crate::sanskrit::hyphenator::lexicon::MarisaLexicon::global();
    let mut member_candidates_by_token: HashMap<String, Vec<String>> = HashMap::new();
    for m in re_f(r"[\u0900-\u0963\u0971-\u097f\-ऽ]+").find_iter(&bare).flatten() {
        let tok = m.as_str();
        if tok.chars().count() >= 2 {
            let mcs = crate::sanskrit::accent::samasa::decompose_samasa_for_padasvara(tok, lex);
            member_candidates_by_token.insert(tok.to_string(), mcs);
        }
    }
    retrieve_accent_candidates_from_members(mula_text, root, &member_candidates_by_token)
}

pub fn format_padapatha_user_prompt_auto(
    mula_text: &str,
    commentary_text: &str,
    translation_text: &str,
    lexicon_hits: &[String],
) -> String {
    let us_params = sanscript::accent::UsAccentParams {
        pauses: r"[।॥,;]+".to_string(),
        ..sanscript::accent::UsAccentParams::default()
    };
    let us_proj = sanscript::accent::to_us_accents(mula_text.trim(), &us_params);
    format_padapatha_user_prompt(mula_text, &us_proj, commentary_text, translation_text, lexicon_hits)
}

pub fn clear_dict_cache() {
    cache().lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_stem_fallbacks() {
        let s = stem_fallbacks("देवेभ्यः");
        assert!(!s.is_empty());
    }
}
