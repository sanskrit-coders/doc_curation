//! Pure helpers for Śatapatha Brāhmaṇa batch/certification workflows.
//!
//! This is a partial port of `doc_curation.sanskrit.accent.shatapatha_batch`.
//! Stateful/orchestration seams remain in Python: UnifiedVedicLexicon/solver calls,
//! vidyut.kosha lookups, file-tree traversal/prefill refresh orchestration,
//! markdown section/details parsing/application, and CLI printing.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use crate::sanskrit::accent::reconciler::syllables_with_marks;

pub const SB_CORPUS_TAGS: &[&str] = &["VS-M", "VS-K", "TS", "RV", "AV", "TB", "TK"];
pub const SB_K_CORPUS_TAGS: &[&str] = &["SB-M", "VS-M", "VS-K", "TS", "RV", "AV", "TB", "TK"];

fn re_sb_marks() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{1cd8}\u{1cdf}\u{0957}]").unwrap())
}
fn re_pratika_paren() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\(\s*[\u{0900}-\u{097f}\u{1cd0}-\u{1cff}\u{0951}-\u{0957}\sऽ]{1,14}\)").unwrap())
}
fn re_sug_span() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap())
}
fn re_inline_note() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\[(?:\?+|!+)\]\]").unwrap())
}
fn re_zero_corpus_count() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| fancy_regex::Regex::new(r"\*(?:SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK|TA|EK)\*-0(?:/0)?(?![0-9/])").unwrap())
}
fn re_forbidden_ta() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*TA\*(?:-\d+(?:/\d+)?)?").unwrap())
}
fn re_forbidden_ek() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*EK\*(?:-\d+(?:/\d+)?)?").unwrap())
}
fn re_forbidden_src() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*(?:TA|EK)\*(?:-\d+(?:/\d+)?)?").unwrap())
}
fn re_weak_placeholder() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"अनाम्नातम्|अनुमानम्").unwrap())
}
fn re_bare_tags_only() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\*(?:SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK|TA|EK)\*(?:-\d+(?:/\d+)?)?(?:\s*/\s*\*(?:SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK|TA|EK)\*(?:-\d+(?:/\d+)?)?)*$").unwrap())
}
fn re_inline_form_tag() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| fancy_regex::Regex::new(r"^\*(SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK|TA|EK)\*(?:-\d+(?:/\d+)?)?(\s+(?![०-९\d\s]).+)$").unwrap())
}
fn re_corpus_capture() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*(SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK)\*").unwrap())
}
fn re_multi_space() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r" {2,}").unwrap())
}
fn re_line_break_para() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\n\s*\n+").unwrap())
}
fn re_clause_dash_break1() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"-[ \t]*\n[ \t]*(?:>[ \t]*|\+)?").unwrap())
}
fn re_clause_dash_break2() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:^|\s)-[ \t]+\+").unwrap())
}
fn re_blockquote_prefix() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^[ \t]*>[ \t]*").unwrap())
}
fn re_hiatus_avagraha() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| fancy_regex::Regex::new(r"ऽ(?=[अआइईउऊऋॠऌॡएऐओऔ])").unwrap())
}
fn re_yan_sandhi() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"([यव])्[\s,]+([अआइईउऊऋॠऌॡएऐओऔ])").unwrap())
}
fn re_double_matra() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"([\u{093e}-\u{094c}])([\u{093e}-\u{094c}])").unwrap())
}

fn re_kanda_token() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\d+)(?:_.*)?$").unwrap())
}

pub fn normalize_kanda_token(val: &str) -> String {
    let s = val.trim();
    if let Some(caps) = re_kanda_token().captures(s) {
        let n: u32 = caps.get(1).unwrap().as_str().parse().unwrap_or(0);
        return format!("{:02}", n);
    }
    s.to_string()
}

pub fn kanda_tag_for_rel(rel_posix: &str) -> String {
    let parts: Vec<&str> = rel_posix.split('/').collect();
    if parts.len() >= 2 {
        return normalize_kanda_token(parts[0]);
    }
    "00".to_string()
}

pub fn reason_bucket(reason: &str) -> String {
    reason.split(':').next().unwrap_or(reason).trim().to_string()
}

/// Return the US mark (`"U"`/`"S"`/`""`) of the first Devanagari syllable in `vp_text`.
pub fn first_us_mark(vp_text: &str) -> Option<String> {
    let mut cleaned = re_inline_note().replace_all(vp_text, " ").to_string();
    cleaned = re_pratika_paren().replace_all(&cleaned, " ").to_string();
    cleaned = re_sug_span().replace_all(&cleaned, "$2").to_string();
    let (_syls, marks) = syllables_with_marks(&cleaned);
    marks.first().cloned()
}

fn v_matra_for_vowel(v: char) -> &'static str {
    match v {
        'अ' => "", 'आ' => "ा", 'इ' => "ि", 'ई' => "ी", 'उ' => "ु", 'ऊ' => "ू",
        'ऋ' => "ृ", 'ॠ' => "ॄ", 'ऌ' => "ॢ", 'ए' => "े", 'ऐ' => "ै", 'ओ' => "ो", 'औ' => "ौ",
        _ => "",
    }
}

/// Produce an unaccented, annotation-free Devanagari VP string preserving ``ऽ`` and ``-`` for audit/sandhi.
pub fn vp_body_to_clean_for_audit(vp_body: &str) -> String {
    let mut s = re_inline_note().replace_all(vp_body, " ").to_string();
    s = re_pratika_paren().replace_all(&s, " ").to_string();
    s = re_sug_span().replace_all(&s, "$1").to_string();
    s = sanscript::accent::strip_accents(&s);
    s = s.replace('᳟', "").replace('᳭', "").replace('ᳮ', "").replace('\u{A8F3}', "ं");
    s = re_line_break_para().replace_all(&s, " । ").to_string();
    s = re_clause_dash_break1().replace_all(&s, " । ").to_string();
    s = re_clause_dash_break2().replace_all(&s, " । ").to_string();
    s = re_blockquote_prefix().replace_all(&s, "").to_string();
    s = Regex::new(r#"["'“”‘’\*\+]+"#).unwrap().replace_all(&s, "").to_string();
    s = re_hiatus_avagraha().replace_all(&s, "").to_string();
    s = re_yan_sandhi().replace_all(&s, |caps: &regex::Captures| {
        let yv = caps.get(1).unwrap().as_str();
        let vow = caps.get(2).unwrap().as_str().chars().next().unwrap();
        format!("{}{}", yv, v_matra_for_vowel(vow))
    }).to_string();
    s = re_double_matra().replace_all(&s, "$2").to_string();
    s = s.replace("छ्रिर", "छिर");
    s = re_multi_space().replace_all(&s, " ").to_string();
    s.trim().to_string()
}

fn is_solid_provenance_like_python(just: &str) -> bool {
    // Mirror reconciler.is_solid_provenance behavior conservatively.
    // Solid if it contains a citation marker (*...* or पा॰/पा\u0966/8.x style refs) or non-empty substantive text
    // and not just weak placeholders.
    let t = just.trim();
    if t.is_empty() { return false; }
    if re_weak_placeholder().is_match(t) && !Regex::new(r"पा[॰\u{0966}]|\*\w+\*").unwrap().is_match(t) {
        return false;
    }
    // has some known provenance marker or rule marker or source marker
    Regex::new(r"\*[A-Za-z-]+\*|पा[॰\u{0966}]|\d+\.\d+|पाठः|स्वरः|उपसर्ग|तिङन्त").unwrap().is_match(t)
}

/// Pure rewrite: enrich corpus citations in `just` using already-computed `counts`.
/// `counts` should contain only allowed corpora for this mode.
pub fn enrich_provenance_with_counts(just: &str, counts: &HashMap<String, i64>, corpus_tags: &[String]) -> (String, Vec<String>) {
    let mut just = just.replace("पा\u{0966}", "पा॰");
    let allowed_set: HashSet<String> = corpus_tags.iter().cloned().collect();
    let mut counts: BTreeMap<String, i64> = counts.iter().filter(|(k, _)| allowed_set.contains(*k)).map(|(k,v)| (k.clone(), *v)).collect();
    // preserve deterministic order by count desc then name? Python used dict order of lookup_corpus_counts result;
    // but in Python they built `remaining` from counts dict (insertion order of counts as passed around) and iterated it.
    // We'll preserve insertion-like by sorting by a stable key: we don't know original order here.
    // Use count desc then corpus name for stability; Python test only checks presence.
    let mut unverified: Vec<String> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut dropped_bare: Vec<String> = Vec::new();
    let mut new_clauses: Vec<Vec<String>> = Vec::new();

    for clause in just.split(';') {
        let mut kept: Vec<String> = Vec::new();
        for seg in clause.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
            if re_bare_tags_only().is_match(seg) {
                let non_forbidden: Vec<String> = re_corpus_capture().captures_iter(seg).map(|c| c[1].to_string()).collect();
                if !non_forbidden.is_empty() {
                    dropped_bare.push(non_forbidden.iter().map(|c| format!("*{}*", c)).collect::<Vec<_>>().join(", "));
                }
                continue;
            }
            let mut seg2 = seg.to_string();
            if re_forbidden_src().is_match(&seg2) {
                let cleaned = Regex::new(r"\s*/\s*\*(?:TA|EK)\*(?:-\d+)?|\*(?:TA|EK)\*(?:-\d+)?\s*/\s*").unwrap().replace_all(&seg2, "").trim().to_string();
                if cleaned.is_empty() || re_forbidden_src().is_match(&cleaned) {
                    continue;
                }
                seg2 = cleaned;
            }
            if let Ok(Some(caps)) = re_inline_form_tag().captures(&seg2) {
                let first_tok = seg2.split_whitespace().next().unwrap_or("");
                if !first_tok.contains('/') {
                    let mut cname = caps.get(1).unwrap().as_str().to_string();
                    if cname == "TA" || cname == "EK" {
                        continue;
                    }
                    if cname == "VS" && counts.contains_key("VS-M") {
                        cname = "VS-M".to_string();
                    }
                    if let Some(n) = counts.get(&cname) {
                        used.insert(cname.clone());
                        let tail = caps.get(2).unwrap().as_str();
                        seg2 = format!("*{}*-{}{}", cname, n, tail);
                    } else {
                        unverified.push(cname);
                    }
                }
            }
            kept.push(seg2);
        }
        new_clauses.push(kept);
    }

    for seg in &dropped_bare {
        for caps in re_corpus_capture().captures_iter(seg) {
            let c = caps.get(1).unwrap().as_str().to_string();
            if !counts.contains_key(&c) && !(c == "VS" && counts.contains_key("VS-M")) {
                unverified.push(c);
            }
        }
    }

    // remaining counts in a stable order: prefer the canonical corpus_tags order.
    let mut remaining: Vec<(String,i64)> = Vec::new();
    for tag in corpus_tags {
        if used.contains(tag) { continue; }
        if let Some(n) = counts.get(tag) {
            remaining.push((tag.clone(), *n));
        }
    }
    // include any other allowed counts not in corpus_tags list
    for (k, v) in &counts {
        if used.contains(k) { continue; }
        if corpus_tags.iter().any(|t| t == k) { continue; }
        remaining.push((k.clone(), *v));
    }
    let counts_clause = remaining.iter().map(|(c,n)| format!("*{}*-{}", c, n)).collect::<Vec<_>>().join(", ");
    if !counts_clause.is_empty() {
        if new_clauses.is_empty() { new_clauses.push(Vec::new()); }
        new_clauses[0].push(counts_clause);
    } else if !dropped_bare.is_empty() {
        for seg in &dropped_bare {
            for caps in re_corpus_capture().captures_iter(seg) {
                unverified.push(caps.get(1).unwrap().as_str().to_string());
            }
        }
        let rest = new_clauses.iter().filter(|k| !k.is_empty()).map(|k| k.join(", ")).collect::<Vec<_>>().join("; ");
        if !is_solid_provenance_like_python(&rest) {
            if new_clauses.is_empty() { new_clauses.push(Vec::new()); }
            new_clauses[0].push(dropped_bare.join(", "));
        }
    }

    let new_just = new_clauses.iter().filter(|k| !k.is_empty()).map(|k| k.join(", ")).collect::<Vec<_>>().join("; ");
    let mut uniq: BTreeSet<String> = BTreeSet::new();
    for u in unverified { uniq.insert(u); }
    (new_just, uniq.into_iter().collect())
}

pub fn discover_sb_content_files(sb_root: &str, kandas: Option<&[String]>) -> Vec<String> {
    let root = std::path::Path::new(sb_root);
    let k_filter: Option<HashSet<String>> = kandas.map(|ks| ks.iter().map(|k| normalize_kanda_token(k)).collect());
    let mut out: Vec<String> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue; };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() { stack.push(p); }
            else if p.extension().and_then(|x| x.to_str()) == Some("md") { files.push(p); }
        }
    }
    files.sort_by(|a,b| a.strip_prefix(root).unwrap_or(a).as_os_str().cmp(b.strip_prefix(root).unwrap_or(b).as_os_str()));
    for p in files {
        let name = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if name == "_index.md" || name == "file_list.md" { continue; }
        let rel = match p.strip_prefix(root) { Ok(r) => r.to_string_lossy().replace('\\', "/"), Err(_) => continue };
        let ktag = kanda_tag_for_rel(&rel);
        if let Some(ref kf) = k_filter {
            if !kf.contains(&ktag) { continue; }
        }
        out.push(p.to_string_lossy().to_string());
    }
    out
}

pub fn has_sb_marks(s: &str) -> bool { re_sb_marks().is_match(s) }
pub fn has_forbidden_ta(s: &str) -> bool { re_forbidden_ta().is_match(s) }
pub fn has_forbidden_ek(s: &str) -> bool { re_forbidden_ek().is_match(s) }
pub fn has_weak_placeholder_provenance(s: &str) -> bool { re_weak_placeholder().is_match(s) }
pub fn has_zero_corpus_count(s: &str) -> bool { re_zero_corpus_count().is_match(s).unwrap_or(false) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kanda_helpers() {
        assert_eq!(normalize_kanda_token("1"), "01");
        assert_eq!(normalize_kanda_token("01_foo"), "01");
        assert_eq!(normalize_kanda_token("17_bRhadAraNyakam"), "17");
        assert_eq!(kanda_tag_for_rel("01/01/1.md"), "01");
        assert_eq!(kanda_tag_for_rel("17_bRhadAraNyakam/01/1.md"), "17");
    }

    #[test]
    fn test_reason_bucket() {
        assert_eq!(reason_bucket("sandhi_vp_fail: idx=1"), "sandhi_vp_fail");
        assert_eq!(reason_bucket("plain"), "plain");
    }

    #[test]
    fn test_first_us_mark() {
        assert_eq!(first_us_mark("त᳓द् वा᳓ अपः᳓"), Some("U".to_string()));
        assert_eq!(first_us_mark("(र्मे᳘) त᳓द्"), Some("U".to_string()));
        assert_eq!(first_us_mark(""), None);
    }

    #[test]
    fn test_vp_body_to_clean_for_audit_basic() {
        let s = vp_body_to_clean_for_audit("यज्ञ᳓म् एवै᳙त᳓त् ॥");
        assert!(!s.contains('᳓'));
        assert!(!s.contains('᳙'));
        assert!(s.contains("यज्ञम्"));
        assert!(s.contains("एवैतत्"));
    }

    #[test]
    fn test_enrich_provenance_with_counts_basic() {
        let mut counts = HashMap::new();
        counts.insert("TS".to_string(), 12);
        counts.insert("RV".to_string(), 2);
        counts.insert("TB".to_string(), 2);
        let corpus_tags: Vec<String> = SB_CORPUS_TAGS.iter().map(|s| s.to_string()).collect();
        let (new, unv) = enrich_provenance_with_counts("*RV*, *TS*; श्रीधरादि-पाठः", &counts, &corpus_tags);
        assert!(new.contains("*TS*-12"));
        assert!(new.contains("*RV*-2"));
        assert!(new.contains("*TB*-2"));
        assert!(new.ends_with("; श्रीधरादि-पाठः") || new.contains("श्रीधरादि-पाठः"));
        assert!(unv.is_empty());
    }

    #[test]
    fn test_enrich_drops_ta_inline() {
        let mut counts = HashMap::new();
        counts.insert("TS".to_string(), 1);
        let corpus_tags: Vec<String> = SB_CORPUS_TAGS.iter().map(|s| s.to_string()).collect();
        let (new, _unv) = enrich_provenance_with_counts("*TA* अनस्तमिते, पा॰ ६.२.२", &counts, &corpus_tags);
        assert!(!new.contains("*TA*"));
        assert!(new.contains("पा॰ ६.२.२"));
    }

    #[test]
    fn test_enrich_unverified_kept_when_only_support() {
        let counts = HashMap::new();
        let corpus_tags: Vec<String> = SB_CORPUS_TAGS.iter().map(|s| s.to_string()).collect();
        let (new, unv) = enrich_provenance_with_counts("*TS*", &counts, &corpus_tags);
        assert_eq!(new, "*TS*");
        assert_eq!(unv, vec!["TS".to_string()]);
    }
}
