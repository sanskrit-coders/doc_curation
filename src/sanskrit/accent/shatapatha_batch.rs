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

pub const SB_PROVENANCE_MAJOR_CORPORA: &[&str] =
    &["TS", "RV", "TB", "TK", "AV", "VS-M", "VS-K"];
pub const SB_M_WITH_K_PROVENANCE_MAJOR_CORPORA: &[&str] =
    &["TS", "RV", "TB", "TK", "AV", "VS-M", "VS-K", "SB-K"];
pub const SB_K_PROVENANCE_MAJOR_CORPORA: &[&str] =
    &["SB-M", "TS", "RV", "TB", "TK", "AV", "VS-M", "VS-K"];

pub fn enrich_items_with_corpus_counts(
    lex: &super::shatapatha_solver::UnifiedVedicLexicon,
    items: &[crate::sanskrit::accent::reconciler::PadapathaItem],
    corpus_tags: &[String],
) -> (Vec<crate::sanskrit::accent::reconciler::PadapathaItem>, BTreeMap<usize, Vec<String>>) {
    let mut out = Vec::with_capacity(items.len());
    let mut warn = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        let query = if it.r#ref != "?" { &it.r#ref } else { &it.ar };
        let counts_list = super::shatapatha_solver::lookup_corpus_counts(lex, query);
        let counts: HashMap<String, i64> = counts_list.into_iter().collect();
        let (new_prov, unv) = enrich_provenance_with_counts(&it.prov, &counts, corpus_tags);
        if !unv.is_empty() {
            warn.insert(i, unv);
        }
        let solid = super::reconciler::is_solid_provenance(&new_prov) && it.r#ref != "?";
        out.push(crate::sanskrit::accent::reconciler::PadapathaItem {
            ar: it.ar.clone(),
            r#ref: it.r#ref.clone(),
            prov: new_prov,
            vyat: it.vyat,
            solid,
        });
    }
    (out, warn)
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct AdjudicationRecordResult {
    pub kandika_id: String,
    pub rel_path: String,
    pub heading: String,
    pub sub_idx: usize,
    pub status: String,
    pub applied: bool,
    pub preserved_vp: bool,
    pub errors: Vec<String>,
    pub disagree_syllables: Vec<serde_json::Value>,
    pub disagree_details: Vec<serde_json::Value>,
    pub validation_issues: Vec<String>,
    pub reconcile_logs: Vec<String>,
    pub unverified_corpus_tags: Vec<String>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct AdjudicationBatchReport {
    pub adj_jsonl_path: String,
    pub dry_run: bool,
    pub total_records: usize,
    pub accepted: usize,
    pub rejected: usize,
    pub files_written: Vec<String>,
    pub records: Vec<AdjudicationRecordResult>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SbKandikaAuditFailure {
    pub kandika_id: String,
    pub rel_path: String,
    pub heading: String,
    pub sub_idx: usize,
    pub kind: String,
    pub detail: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct SbCorpusAuditReport {
    pub sb_root: String,
    pub files_scanned: usize,
    pub total_kandikas: usize,
    pub converted_kandikas: usize,
    pub unconverted_kandikas: usize,
    pub preserved_pratika_sb_marks: Vec<String>,
    pub failures: Vec<SbKandikaAuditFailure>,
    pub per_kanda: BTreeMap<String, BTreeMap<String, usize>>,
    pub preserved_us_notes: Vec<String>,
}

impl SbCorpusAuditReport {
    pub fn passed(&self) -> bool {
        self.unconverted_kandikas == 0 && self.failures.is_empty()
    }
}

pub fn run_solver_corpus_pass(
    sb_root: &std::path::Path,
    out_dir: &std::path::Path,
    kandas: Option<&[String]>,
    apply_auto_clean: bool,
    max_workers: usize,
    export_all_to_adjudication: bool,
    include_sb_m: bool,
    witness_mode: &str,
) -> Result<serde_json::Value, String> {
    use rayon::prelude::*;
    use std::io::Write;

    let t0 = std::time::Instant::now();
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let sb_root_str = sb_root.to_string_lossy().into_owned();
    let files = discover_sb_content_files(&sb_root_str, kandas);
    let base_lex = super::shatapatha_solver::UnifiedVedicLexicon::load_or_build(include_sb_m, false);

    let solved_files: Vec<(
        String,
        Vec<super::shatapatha_solver::KandikaCluster>,
        Vec<super::shatapatha_solver::SolveResult>,
    )> = if max_workers <= 1 || files.len() <= 1 {
        let mut lex = base_lex;
        files
            .iter()
            .filter_map(|fp| {
                super::shatapatha_solver::solve_sb_file(
                    std::path::Path::new(fp),
                    &mut lex,
                    Some(sb_root),
                    witness_mode,
                )
                .ok()
                .map(|(cls, res)| (fp.clone(), cls, res))
            })
            .collect()
    } else {
        files
            .par_iter()
            .map_init(
                || base_lex.clone(),
                |lex, fp| {
                    super::shatapatha_solver::solve_sb_file(
                        std::path::Path::new(fp),
                        lex,
                        Some(sb_root),
                        witness_mode,
                    )
                    .ok()
                    .map(|(cls, res)| (fp.clone(), cls, res))
                },
            )
            .flatten()
            .collect()
    };

    let mut by_kanda: BTreeMap<
        String,
        Vec<(
            String,
            Vec<super::shatapatha_solver::KandikaCluster>,
            Vec<super::shatapatha_solver::SolveResult>,
        )>,
    > = BTreeMap::new();
    for (md_s, cls, res) in solved_files {
        let rel = std::path::Path::new(&md_s)
            .strip_prefix(sb_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| md_s.clone());
        by_kanda.entry(kanda_tag_for_rel(&rel)).or_default().push((md_s, cls, res));
    }

    let mut total_kandikas = 0usize;
    let mut total_auto = 0usize;
    let mut total_adj = 0usize;
    let mut total_skipped = 0usize;
    let mut total_preserved = 0usize;
    let mut preserved_ids = Vec::new();
    let mut total_reasons: BTreeMap<String, usize> = BTreeMap::new();
    let mut files_applied = Vec::new();
    let mut apply_errors = Vec::new();
    let mut per_kanda_summary = serde_json::Map::new();

    for (ktag, k_entries) in &by_kanda {
        let mut k_total = 0usize;
        let mut k_auto = 0usize;
        let mut k_adj = 0usize;
        let mut k_skip = 0usize;
        let mut k_pres = 0usize;
        let mut k_reasons: BTreeMap<String, usize> = BTreeMap::new();
        let auto_jsonl = out_dir.join(format!("kanda_{ktag}_auto_clean.jsonl"));
        let adj_jsonl = out_dir.join(format!("kanda_{ktag}_adjudication.jsonl"));

        {
            let mut f_auto = std::io::BufWriter::new(
                std::fs::File::create(&auto_jsonl).map_err(|e| e.to_string())?,
            );
            for (md_s, clusters, results) in k_entries {
                let rel_posix = std::path::Path::new(md_s)
                    .strip_prefix(sb_root)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let mut kandika_map = BTreeMap::new();
                for (cl, res) in clusters.iter().zip(results.iter()) {
                    k_total += 1;
                    if res.preserve_vp {
                        k_pres += 1;
                        let suffix = if cl.sub_idx > 0 {
                            format!("#{}", cl.sub_idx)
                        } else {
                            String::new()
                        };
                        preserved_ids.push(format!("{rel_posix}::{}{suffix}", cl.heading));
                    }
                    if res.status == "AUTO_CLEAN" {
                        k_auto += 1;
                        let items_json: Vec<serde_json::Value> = res
                            .items
                            .iter()
                            .map(|it| {
                                serde_json::json!({
                                    "pada": it.r#ref,
                                    "just": it.prov,
                                    "vyat_from": if it.vyat { Some(it.ar.clone()) } else { None },
                                })
                            })
                            .collect();
                        let vp_c = if res.preserve_vp {
                            serde_json::Value::Null
                        } else {
                            serde_json::json!(res.vp_clean)
                        };
                        let rec = serde_json::json!({
                            "id": res.kandika_id,
                            "rel_path": rel_posix,
                            "heading": cl.heading,
                            "sub_idx": cl.sub_idx,
                            "preserve_vp": res.preserve_vp,
                            "vp_clean": vp_c,
                            "vp_summary": res.vp_summary,
                            "vp_accented": res.vp_accented,
                            "items": items_json,
                            "sandhi_ok": [res.sandhi_ok.0, res.sandhi_ok.1, res.sandhi_ok.2],
                        });
                        writeln!(f_auto, "{}", rec).map_err(|e| e.to_string())?;
                        kandika_map.insert(
                            super::shatapatha::KandikaKey::Indexed(cl.heading.clone(), cl.sub_idx),
                            (if res.preserve_vp { None } else { Some(res.vp_clean.clone()) }, res.items.clone()),
                        );
                    } else if res.status == "NEEDS_ADJUDICATION" {
                        k_adj += 1;
                        for r in &res.reasons {
                            let b = reason_bucket(r);
                            *k_reasons.entry(b.clone()).or_insert(0) += 1;
                            *total_reasons.entry(b).or_insert(0) += 1;
                        }
                    } else {
                        k_skip += 1;
                    }
                }
                if apply_auto_clean && !kandika_map.is_empty() {
                    match super::shatapatha::apply_sb_kandika_updates(
                        std::path::Path::new(md_s),
                        &kandika_map,
                        true,
                        false,
                        true,
                    ) {
                        Ok(_) => files_applied.push(rel_posix),
                        Err(e) => apply_errors.push(serde_json::json!({"rel_path": rel_posix, "error": e})),
                    }
                }
            }
        }

        let _ = super::shatapatha_solver::export_adjudication_jsonl(
            k_entries,
            &adj_jsonl,
            export_all_to_adjudication,
            Some(sb_root),
        )?;

        total_kandikas += k_total;
        total_auto += k_auto;
        total_adj += k_adj;
        total_skipped += k_skip;
        total_preserved += k_pres;
        per_kanda_summary.insert(
            ktag.clone(),
            serde_json::json!({
                "files": k_entries.len(),
                "total": k_total,
                "auto_clean": k_auto,
                "needs_adjudication": k_adj,
                "skipped": k_skip,
                "preserved_existing_us": k_pres,
                "auto_clean_pct": if k_total > 0 { ((10000.0 * k_auto as f64 / k_total as f64).round() / 100.0) } else { 0.0 },
                "reason_counts": k_reasons,
                "auto_clean_jsonl": auto_jsonl.to_string_lossy(),
                "adjudication_jsonl": adj_jsonl.to_string_lossy(),
            }),
        );
    }

    let elapsed = (t0.elapsed().as_secs_f64() * 1000.0).round() / 1000.0;
    let summary = serde_json::json!({
        "sb_root": sb_root_str,
        "out_dir": out_dir.to_string_lossy(),
        "files": files.len(),
        "total_kandikas": total_kandikas,
        "auto_clean": total_auto,
        "needs_adjudication": total_adj,
        "skipped": total_skipped,
        "preserved_existing_us": total_preserved,
        "preserved_existing_us_ids": preserved_ids,
        "auto_clean_pct": if total_kandikas > 0 { ((10000.0 * total_auto as f64 / total_kandikas as f64).round() / 100.0) } else { 0.0 },
        "elapsed_sec": elapsed,
        "ms_per_kandika": if total_kandikas > 0 { ((1000.0 * elapsed / total_kandikas as f64) * 100.0).round() / 100.0 } else { 0.0 },
        "apply_auto_clean": apply_auto_clean,
        "files_applied": files_applied,
        "apply_errors": apply_errors,
        "reason_counts": total_reasons,
        "per_kanda": per_kanda_summary,
    });
    std::fs::write(
        out_dir.join("corpus_summary.json"),
        format!("{}\n", serde_json::to_string_pretty(&summary).unwrap()),
    )
    .map_err(|e| e.to_string())?;
    Ok(summary)
}

#[derive(Clone, Debug)]
struct FileClusterSlot {
    heading: String,
    sub_idx: usize,
    vp_summary: String,
    vp_body: String,
    is_already_us: bool,
    weber: String,
    shri: String,
    has_pp: bool,
    pp_body: String,
    pp_raw: String,
    mula_header: String,
    included_full: bool,
}

fn parse_file_slots(md_text: &str) -> Vec<FileClusterSlot> {
    let mut slots = Vec::new();
    let secs = md_curation::content_processor::section_helper::split_raw_sections(
        md_text, 2, None, None, true, false, false, true, false,
    )
    .unwrap_or_default();
    for sec in secs {
        let norm_hdr = sec.normalized_title();
        if sec.level == 0 || norm_hdr.is_empty() {
            continue;
        }
        for cl in super::shatapatha::extract_vp_clusters_for_update(&sec.raw) {
            let vp_sum = cl
                .vp_match
                .as_ref()
                .map(|m| m.title.clone())
                .unwrap_or_else(|| "विश्वास-प्रस्तुतिः".to_string());
            let vp_body = cl
                .vp_match
                .as_ref()
                .map(|m| m.body.clone())
                .unwrap_or_default();
            let pp_body = cl
                .existing_pp_match
                .as_ref()
                .map(|m| m.body.clone())
                .unwrap_or_default();
            let pp_raw = cl
                .existing_pp_match
                .as_ref()
                .map(|m| m.raw.clone())
                .unwrap_or_default();
            let is_us = cl.vp_match.is_some() && super::reconciler::has_us_accents(&vp_body);
            slots.push(FileClusterSlot {
                heading: norm_hdr.clone(),
                sub_idx: cl.subidx,
                vp_summary: vp_sum,
                vp_body,
                is_already_us: is_us,
                weber: cl.weber_text,
                shri: cl.shri_text,
                has_pp: cl.existing_pp_match.is_some(),
                pp_body,
                pp_raw,
                mula_header: cl.mula_header,
                included_full: false,
            });
        }
    }
    slots
}

fn build_cluster_validation_snippet(
    slot: &FileClusterSlot,
    vp_summary: &str,
    vp_body: &str,
    pp_block: &str,
) -> String {
    let mut parts = vec![
        format!("## {}\n", slot.heading),
        format!("<details open><summary>{vp_summary}</summary>\n\n{vp_body}\n</details>"),
    ];
    if !slot.shri.is_empty() {
        parts.push(format!(
            "<details><summary>{}</summary>\n\n{}\n</details>",
            slot.mula_header, slot.shri
        ));
    }
    if !slot.weber.is_empty() {
        parts.push(format!(
            "<details><summary>मूलम् - Weber</summary>\n\n{}\n</details>",
            slot.weber
        ));
    }
    parts.push(pp_block.to_string());
    format!("{}\n", parts.join("\n\n"))
}

pub fn verify_and_apply_adjudications(
    sb_root: &std::path::Path,
    adj_jsonl_path: &std::path::Path,
    dry_run: bool,
    enrich_counts: bool,
    include_sb_m: bool,
    corpus_tags: &[String],
) -> Result<AdjudicationBatchReport, String> {
    let raw = std::fs::read_to_string(adj_jsonl_path).map_err(|e| e.to_string())?;
    let raw_lines: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut results_by_order: Vec<Option<AdjudicationRecordResult>> = vec![None; raw_lines.len()];
    let mut by_file: BTreeMap<String, (std::path::PathBuf, Vec<(usize, serde_json::Value)>)> =
        BTreeMap::new();
    let mut seen_keys = HashSet::new();
    let root_res = std::fs::canonicalize(sb_root).unwrap_or_else(|_| sb_root.to_path_buf());
    let mut lex_opt: Option<super::shatapatha_solver::UnifiedVedicLexicon> = None;

    for (row_i, ln) in raw_lines.iter().enumerate() {
        let rec: serde_json::Value = match serde_json::from_str(ln) {
            Ok(v) => v,
            Err(e) => {
                results_by_order[row_i] = Some(AdjudicationRecordResult {
                    kandika_id: format!("line:{}", row_i + 1),
                    rel_path: String::new(),
                    heading: String::new(),
                    sub_idx: 0,
                    status: "REJECTED".to_string(),
                    applied: false,
                    preserved_vp: false,
                    errors: vec![format!("invalid JSON on line {}: {e}", row_i + 1)],
                    disagree_syllables: Vec::new(),
                    disagree_details: Vec::new(),
                    validation_issues: Vec::new(),
                    reconcile_logs: Vec::new(),
                    unverified_corpus_tags: Vec::new(),
                });
                continue;
            }
        };
        let raw_path = rec["rel_path"].as_str().or_else(|| rec["file"].as_str());
        let heading = Regex::new(r"\s+")
            .unwrap()
            .replace_all(rec["heading"].as_str().unwrap_or("").trim(), " ")
            .into_owned();
        let sub_idx = rec["sub_idx"].as_u64().unwrap_or(0) as usize;
        let path_resolved = raw_path.and_then(|rp| {
            let p = std::path::Path::new(rp);
            let cand = if p.is_absolute() {
                std::fs::canonicalize(p).ok()?
            } else {
                std::fs::canonicalize(root_res.join(p)).ok()?
            };
            let rel = cand.strip_prefix(&root_res).ok()?.to_string_lossy().replace('\\', "/");
            if cand.is_file() { Some((rel, cand)) } else { None }
        });
        let Some((rel_posix, abs_path)) = path_resolved else {
            results_by_order[row_i] = Some(AdjudicationRecordResult {
                kandika_id: format!("?::{heading}"),
                rel_path: raw_path.unwrap_or("").to_string(),
                heading,
                sub_idx,
                status: "REJECTED".to_string(),
                applied: false,
                preserved_vp: false,
                errors: vec!["invalid or missing rel_path".to_string()],
                disagree_syllables: Vec::new(),
                disagree_details: Vec::new(),
                validation_issues: Vec::new(),
                reconcile_logs: Vec::new(),
                unverified_corpus_tags: Vec::new(),
            });
            continue;
        };
        let kid = if sub_idx > 0 {
            format!("{rel_posix}::{heading}#{sub_idx}")
        } else {
            format!("{rel_posix}::{heading}")
        };
        if heading.is_empty() || !seen_keys.insert((rel_posix.clone(), heading.clone(), sub_idx)) {
            results_by_order[row_i] = Some(AdjudicationRecordResult {
                kandika_id: kid.clone(),
                rel_path: rel_posix,
                heading,
                sub_idx,
                status: "REJECTED".to_string(),
                applied: false,
                preserved_vp: false,
                errors: vec![format!("missing heading or duplicate_kandika_in_batch: {kid}")],
                disagree_syllables: Vec::new(),
                disagree_details: Vec::new(),
                validation_issues: Vec::new(),
                reconcile_logs: Vec::new(),
                unverified_corpus_tags: Vec::new(),
            });
            continue;
        }
        by_file
            .entry(rel_posix)
            .or_insert_with(|| (abs_path, Vec::new()))
            .1
            .push((row_i, rec));
    }

    let mut files_written = Vec::new();
    for (rel_posix, (abs_path, row_recs)) in by_file {
        let md_text = std::fs::read_to_string(&abs_path).map_err(|e| e.to_string())?;
        let slots = parse_file_slots(&md_text);
        let mut slot_lookup = HashMap::new();
        let mut lead_counts: HashMap<String, usize> = HashMap::new();
        for (i, sl) in slots.iter().enumerate() {
            slot_lookup.insert((sl.heading.clone(), sl.sub_idx), i);
            if sl.sub_idx == 0 {
                let lead = sl.heading.split_whitespace().next().unwrap_or("").to_string();
                *lead_counts.entry(lead).or_insert(0) += 1;
            }
        }
        let mut lead_lookup = HashMap::new();
        for (i, sl) in slots.iter().enumerate() {
            let lead = sl.heading.split_whitespace().next().unwrap_or("").to_string();
            if lead != sl.heading && lead_counts.get(&lead).copied().unwrap_or(0) == 1 {
                lead_lookup.insert((lead, sl.sub_idx), i);
            }
        }
        let mut slot_first_marks: Vec<Option<String>> = slots
            .iter()
            .map(|sl| if sl.is_already_us { first_us_mark(&sl.vp_body) } else { None })
            .collect();

        let mut kandika_map = BTreeMap::new();
        let mut parsed_entries = Vec::new();
        for (row_i, rec) in row_recs {
            let heading = Regex::new(r"\s+")
                .unwrap()
                .replace_all(rec["heading"].as_str().unwrap_or("").trim(), " ")
                .into_owned();
            let sub_idx = rec["sub_idx"].as_u64().unwrap_or(0) as usize;
            let kid = if sub_idx > 0 {
                format!("{rel_posix}::{heading}#{sub_idx}")
            } else {
                format!("{rel_posix}::{heading}")
            };
            let Some(&slot_idx) = slot_lookup
                .get(&(heading.clone(), sub_idx))
                .or_else(|| lead_lookup.get(&(heading.clone(), sub_idx)))
            else {
                results_by_order[row_i] = Some(AdjudicationRecordResult {
                    kandika_id: kid,
                    rel_path: rel_posix.clone(),
                    heading: heading.clone(),
                    sub_idx,
                    status: "REJECTED".to_string(),
                    applied: false,
                    preserved_vp: false,
                    errors: vec![format!("cluster ({heading:?}, {sub_idx}) not found in {rel_posix}")],
                    disagree_syllables: Vec::new(),
                    disagree_details: Vec::new(),
                    validation_issues: Vec::new(),
                    reconcile_logs: Vec::new(),
                    unverified_corpus_tags: Vec::new(),
                });
                continue;
            };
            let slot = &slots[slot_idx];
            let mut items = Vec::new();
            let mut item_errs = Vec::new();
            if let Some(arr) = rec["items"].as_array() {
                for (ii, entry) in arr.iter().enumerate() {
                    if let Some(line) = entry.as_str() {
                        let parsed = super::reconciler::parse_padapatha_items(&line.replace("पा\u{0966}", "पा॰"));
                        if parsed.is_empty() {
                            item_errs.push(format!("item[{ii}]: unparseable bullet"));
                            continue;
                        }
                        let it = parsed.into_iter().next().unwrap();
                        if it.prov.is_empty() {
                            item_errs.push(format!("item[{ii}]: missing provenance"));
                        }
                        if it.vyat && !it.solid {
                            item_errs.push(format!("item[{ii}]: vyatyasta item lacks solid provenance"));
                        }
                        if it.r#ref.contains('ऽ') || has_sb_marks(&it.r#ref) {
                            item_errs.push(format!("item[{ii}]: illegal_pada_chars"));
                        }
                        if has_weak_placeholder_provenance(&it.prov) {
                            item_errs.push(format!("item[{ii}]: weak_placeholder_provenance"));
                        }
                        items.push(it);
                    } else if let Some(obj) = entry.as_object() {
                        let pada = obj.get("pada").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        let just = obj.get("just").and_then(|v| v.as_str()).unwrap_or("").trim().replace("पा\u{0966}", "पा॰");
                        let vyat_from = obj.get("vyat_from").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        if pada.is_empty() {
                            item_errs.push(format!("item[{ii}]: empty pada"));
                            continue;
                        }
                        if just.is_empty() {
                            item_errs.push(format!("item[{ii}]: empty just"));
                        }
                        if pada.contains('ऽ') || has_sb_marks(&pada) {
                            item_errs.push(format!("item[{ii}]: illegal_pada_chars"));
                        }
                        if has_weak_placeholder_provenance(&just) {
                            item_errs.push(format!("item[{ii}]: weak_placeholder_provenance"));
                        }
                        let vyat = !vyat_from.is_empty();
                        let ar = if vyat { vyat_from } else { pada.clone() };
                        let solid = super::reconciler::is_solid_provenance(&just) && pada != "?";
                        if vyat && !solid {
                            item_errs.push(format!("item[{ii}]: vyatyasta lacks solid provenance"));
                        }
                        items.push(crate::sanskrit::accent::reconciler::PadapathaItem {
                            ar,
                            r#ref: pada,
                            prov: just,
                            vyat,
                            solid,
                        });
                    }
                }
            } else {
                item_errs.push("items must be a non-empty list".to_string());
            }

            let mut unverified = Vec::new();
            if enrich_counts && !items.is_empty() && item_errs.is_empty() {
                let lex = lex_opt.get_or_insert_with(|| {
                    super::shatapatha_solver::UnifiedVedicLexicon::load_or_build(include_sb_m, false)
                });
                let (enriched, warn) = enrich_items_with_corpus_counts(lex, &items, corpus_tags);
                items = enriched;
                for ws in warn.into_values() {
                    for t in ws {
                        if !unverified.contains(&t) {
                            unverified.push(t);
                        }
                    }
                }
                unverified.sort();
            }

            let vp_clean = rec["vp_clean"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let preserve_vp = slot.is_already_us && vp_clean.is_none();
            if !preserve_vp && vp_clean.is_none() {
                item_errs.push("vp_clean is required for non-US kaṇḍikā".to_string());
            } else if vp_clean.as_deref().is_some_and(has_sb_marks) {
                item_errs.push("vp_clean contains leftover ŚB accent marks".to_string());
            }
            let vp_eval = vp_clean
                .clone()
                .unwrap_or_else(|| vp_body_to_clean_for_audit(&slot.vp_body));
            let mula_has_acc = slot.weber.contains('\u{1cd8}')
                || slot.shri.contains('\u{1cd8}')
                || slot.weber.contains('\u{0951}')
                || slot.shri.contains('\u{0951}')
                || slot.weber.contains('\u{0957}');
            let (mut vp_sum, vp_acc, unmapped) = if item_errs.is_empty() && !items.is_empty() && !vp_eval.is_empty() && !preserve_vp {
                let (vs, va, unm) = super::shatapatha::build_sb_vp_from_padapatha(
                    &vp_eval,
                    &items,
                    &slot.weber,
                    &slot.shri,
                    &slot.vp_summary,
                );
                if let Some(fm) = first_us_mark(&va) {
                    slot_first_marks[slot_idx] = Some(fm);
                }
                (vs, va, unm)
            } else {
                (slot.vp_summary.clone(), slot.vp_body.clone(), Vec::new())
            };
            if !mula_has_acc {
                vp_sum = super::reconciler::format_filled_vp_summary(
                    &slot.vp_summary,
                    0,
                    items.len() as i32,
                    false,
                );
            }
            parsed_entries.push((
                row_i, kid, slot_idx, items, item_errs, vp_clean, vp_eval, preserve_vp, mula_has_acc,
                vp_sum, vp_acc, unmapped, unverified,
            ));
        }

        let mut accepted_entries = Vec::new();
        for (
            row_i, kid, slot_idx, items, mut errors, vp_clean, vp_eval, preserve_vp, mula_has_acc,
            vp_sum, vp_acc, unmapped, unverified,
        ) in parsed_entries
        {
            let slot = &slots[slot_idx];
            let mut disagree_syls_out = Vec::new();
            let mut val_strs = Vec::new();
            let mut rec_logs_out = Vec::new();

            if errors.is_empty() {
                if !unmapped.is_empty() {
                    errors.push(format!("unmapped_vp_syllables: {}", unmapped.len()));
                }
                if !preserve_vp && has_sb_marks(&vp_acc) {
                    errors.push("leftover_sb_marks_in_vp".to_string());
                }
                if items.iter().any(|it| has_forbidden_ta(&it.prov)) {
                    errors.push("forbidden_ta_source".to_string());
                }
                if items.iter().any(|it| has_forbidden_ek(&it.prov)) {
                    errors.push("forbidden_ek_source".to_string());
                }
                let padas_ref: Vec<String> = items.iter().map(|it| it.r#ref.clone()).collect();
                let (ok_vp, fail_i, win_vp, _) =
                    super::sandhi_check::verify_mantra_sandhi(&padas_ref, &vp_eval, None, true);
                if !ok_vp {
                    let ok_fb = preserve_vp
                        && vp_clean.is_none()
                        && ((!slot.weber.is_empty()
                            && super::sandhi_check::verify_mantra_sandhi(&padas_ref, &slot.weber, None, true).0)
                            || (!slot.shri.is_empty()
                                && super::sandhi_check::verify_mantra_sandhi(&padas_ref, &slot.shri, None, true).0));
                    if !ok_fb {
                        errors.push(format!("sandhi_vp_fail: idx={fail_i} win={win_vp}"));
                    }
                }
                if mula_has_acc {
                    let nxt_first = slot_first_marks.get(slot_idx + 1).and_then(|o| o.as_deref());
                    let rep = super::shatapatha::audit_padapatha_against_sb(
                        &vp_eval,
                        &items,
                        &slot.weber,
                        &slot.shri,
                        nxt_first,
                    );
                    if !rep.unmapped_vp_syllables.is_empty() {
                        errors.push(format!("audit_unmapped: {}", rep.unmapped_vp_syllables.len()));
                    }
                    if !rep.unflagged_vyatyasta_padas.is_empty() {
                        errors.push(format!("unflagged_vyatyasta_padas: {:?}", rep.unflagged_vyatyasta_padas));
                    }
                    if !rep.possibly_spurious_vyatyasta_padas.is_empty() {
                        errors.push(format!("spurious_vyatyasta_padas: {:?}", rep.possibly_spurious_vyatyasta_padas));
                    }
                    for s in &rep.syllables {
                        if matches!(s.status.as_str(), "both_disagree" | "unaligned") {
                            disagree_syls_out.push(serde_json::json!({
                                "syl_idx": s.vp_syl_idx,
                                "token": s.token,
                                "us": s.us_mark,
                                "exp_w": s.exp_weber,
                                "exp_s": s.exp_shri,
                                "act_w": s.act_weber,
                                "act_s": s.act_shri,
                            }));
                        }
                    }
                }

                let pp_block = super::shatapatha::format_padapatha_block(&items);
                let snip_sum = if preserve_vp { &slot.vp_summary } else { &vp_sum };
                let snip_body = if preserve_vp { &slot.vp_body } else { &vp_acc };
                let snippet = build_cluster_validation_snippet(slot, snip_sum, snip_body, &pp_block);
                let v_issues = super::validator::validate_accented_markdown_auto(&snippet);
                if !v_issues.is_empty() {
                    val_strs = v_issues
                        .iter()
                        .map(|iss| format!("{}: {} ({})", iss.kind, iss.message, iss.line))
                        .collect();
                    errors.push(format!("validation_issues: {}", v_issues.len()));
                }
                if !preserve_vp {
                    let empty_set = HashSet::new();
                    let (rec_out, rec_logs) = super::reconciler::reconcile_markdown_blocks(
                        &snippet, &empty_set, true, None, true, true, false, false, 1,
                    );
                    if !rec_logs.is_empty() || rec_out != snippet {
                        rec_logs_out = if rec_logs.is_empty() {
                            vec!["reconciler modified snippet without logs".to_string()]
                        } else {
                            rec_logs
                        };
                        errors.push(format!("reconcile_diffs: {}", rec_logs_out.len()));
                    }
                }
            }

            if !errors.is_empty() {
                results_by_order[row_i] = Some(AdjudicationRecordResult {
                    kandika_id: kid,
                    rel_path: rel_posix.clone(),
                    heading: slot.heading.clone(),
                    sub_idx: slot.sub_idx,
                    status: "REJECTED".to_string(),
                    applied: false,
                    preserved_vp: preserve_vp,
                    errors,
                    disagree_syllables: disagree_syls_out,
                    disagree_details: Vec::new(),
                    validation_issues: val_strs,
                    reconcile_logs: rec_logs_out,
                    unverified_corpus_tags: Vec::new(),
                });
            } else {
                kandika_map.insert(
                    super::shatapatha::KandikaKey::Indexed(slot.heading.clone(), slot.sub_idx),
                    (if preserve_vp { None } else { vp_clean }, items),
                );
                accepted_entries.push((row_i, kid, slot_idx, preserve_vp, unverified));
            }
        }

        if kandika_map.is_empty() {
            continue;
        }
        match super::shatapatha::apply_sb_kandika_updates(
            &abs_path,
            &kandika_map,
            false,
            dry_run,
            true,
        ) {
            Ok(upd_rep) => {
                if upd_rep.wrote {
                    files_written.push(rel_posix.clone());
                }
                for (row_i, kid, slot_idx, preserve_vp, unverified) in accepted_entries {
                    let slot = &slots[slot_idx];
                    results_by_order[row_i] = Some(AdjudicationRecordResult {
                        kandika_id: kid,
                        rel_path: rel_posix.clone(),
                        heading: slot.heading.clone(),
                        sub_idx: slot.sub_idx,
                        status: "ACCEPTED".to_string(),
                        applied: upd_rep.wrote,
                        preserved_vp: preserve_vp,
                        errors: Vec::new(),
                        disagree_syllables: Vec::new(),
                        disagree_details: Vec::new(),
                        validation_issues: Vec::new(),
                        reconcile_logs: Vec::new(),
                        unverified_corpus_tags: unverified,
                    });
                }
            }
            Err(e) => {
                for (row_i, kid, slot_idx, preserve_vp, _) in accepted_entries {
                    let slot = &slots[slot_idx];
                    results_by_order[row_i] = Some(AdjudicationRecordResult {
                        kandika_id: kid,
                        rel_path: rel_posix.clone(),
                        heading: slot.heading.clone(),
                        sub_idx: slot.sub_idx,
                        status: "REJECTED".to_string(),
                        applied: false,
                        preserved_vp: preserve_vp,
                        errors: vec![format!("file_apply_failed: {e}")],
                        disagree_syllables: Vec::new(),
                        disagree_details: Vec::new(),
                        validation_issues: Vec::new(),
                        reconcile_logs: Vec::new(),
                        unverified_corpus_tags: Vec::new(),
                    });
                }
            }
        }
    }

    let records: Vec<AdjudicationRecordResult> = results_by_order.into_iter().flatten().collect();
    let accepted = records.iter().filter(|r| r.status == "ACCEPTED").count();
    let rejected = records.iter().filter(|r| r.status == "REJECTED").count();
    Ok(AdjudicationBatchReport {
        adj_jsonl_path: adj_jsonl_path.to_string_lossy().into_owned(),
        dry_run,
        total_records: records.len(),
        accepted,
        rejected,
        files_written,
        records,
    })
}

pub fn annotate_sb_padapatha_counts(
    sb_root: &std::path::Path,
    kandas: Option<&[String]>,
    dry_run: bool,
    major_corpora: &[String],
    skip_tags: &HashSet<String>,
) -> Result<serde_json::Value, String> {
    let files = discover_sb_content_files(&sb_root.to_string_lossy(), kandas);
    let vc = super::provenance::VedicCorpusCounter::load_or_build(None, None, None, false);
    let mut files_changed = 0usize;
    let mut total_unresolved = 0usize;
    let mut changed_paths = Vec::new();
    let mc_vec = major_corpora.to_vec();
    for fp in &files {
        let p = std::path::Path::new(fp);
        let txt = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
        let (new_txt, unres) = super::provenance::annotate_padapatha_markdown_counts(
            &txt,
            &vc,
            true,
            true,
            true,
            None,
            true,
            &mc_vec,
            skip_tags,
        );
        total_unresolved += unres.len();
        if new_txt != txt {
            files_changed += 1;
            let rel = p
                .strip_prefix(sb_root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| fp.clone());
            changed_paths.push(rel);
            if !dry_run {
                std::fs::write(p, new_txt).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(serde_json::json!({
        "files_scanned": files.len(),
        "files_changed": files_changed,
        "dry_run": dry_run,
        "unresolved_count": total_unresolved,
        "changed_paths": changed_paths,
    }))
}

pub fn audit_full_sb_corpus(
    sb_root: &std::path::Path,
    kandas: Option<&[String]>,
    preserved_kandika_ids: Option<&HashSet<String>>,
    hugo_base_dir: Option<&str>,
) -> Result<SbCorpusAuditReport, String> {
    let hdir = hugo_base_dir.unwrap_or("/home/vvasuki/gitland/vishvAsa");
    let sb_root_str = sb_root.to_string_lossy().into_owned();
    let is_sbk_root = sb_root_str.contains("kANvam");
    let target_files = discover_sb_content_files(&sb_root_str, kandas);
    let empty_set = HashSet::new();
    let preserved_ids = preserved_kandika_ids.unwrap_or(&empty_set);

    let mut total_k = 0usize;
    let mut conv_k = 0usize;
    let mut unconv_k = 0usize;
    let mut pratika_notes = Vec::new();
    let mut preserved_notes = Vec::new();
    let mut failures = Vec::new();
    let mut per_kanda: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let vyat_sum_re = Regex::new(r"\((\d+)/(\d+)\s*व्यत्यस्त-स्वराः\)").unwrap();

    for md_path_s in &target_files {
        let md_path = std::path::Path::new(md_path_s);
        let rel_posix = md_path
            .strip_prefix(sb_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| {
                md_path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let ktag = kanda_tag_for_rel(&rel_posix);
        let ks = per_kanda.entry(ktag).or_insert_with(|| {
            [
                ("files", 0),
                ("total", 0),
                ("converted", 0),
                ("unconverted", 0),
                ("failures", 0),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
        });
        *ks.get_mut("files").unwrap() += 1;

        let txt = std::fs::read_to_string(md_path).map_err(|e| e.to_string())?;
        let file_fail_start = failures.len();
        for iss in super::validator::validate_accented_markdown_auto(&txt) {
            failures.push(SbKandikaAuditFailure {
                kandika_id: rel_posix.clone(),
                rel_path: rel_posix.clone(),
                heading: String::new(),
                sub_idx: 0,
                kind: format!("validate:{}", iss.kind),
                detail: if iss.line.is_empty() {
                    iss.message
                } else {
                    format!("{} | {}", iss.message, iss.line)
                },
            });
        }

        let slots = parse_file_slots(&txt);
        let first_marks: Vec<Option<String>> = slots
            .iter()
            .map(|sl| {
                if sl.is_already_us && !sl.vp_body.is_empty() {
                    first_us_mark(&sl.vp_body)
                } else {
                    None
                }
            })
            .collect();

        for (idx, sl) in slots.iter().enumerate() {
            total_k += 1;
            *ks.get_mut("total").unwrap() += 1;
            let kid = if sl.sub_idx > 0 {
                format!("{rel_posix}::{}#{}", sl.heading, sl.sub_idx)
            } else {
                format!("{rel_posix}::{}", sl.heading)
            };
            let is_preserved = preserved_ids.contains(&kid);
            if !sl.is_already_us {
                unconv_k += 1;
                *ks.get_mut("unconverted").unwrap() += 1;
                continue;
            }
            conv_k += 1;
            *ks.get_mut("converted").unwrap() += 1;
            if sl.included_full {
                continue;
            }
            if has_sb_marks(&sl.vp_body) {
                let wo = re_pratika_paren().replace_all(&sl.vp_body, "");
                if has_sb_marks(&wo) {
                    failures.push(SbKandikaAuditFailure {
                        kandika_id: kid.clone(),
                        rel_path: rel_posix.clone(),
                        heading: sl.heading.clone(),
                        sub_idx: sl.sub_idx,
                        kind: "leftover_sb_marks".to_string(),
                        detail: "US-accented विश्वास-प्रस्तुतिः still contains ŚB accent marks".to_string(),
                    });
                } else {
                    let ps: Vec<String> = re_pratika_paren()
                        .find_iter(&sl.vp_body)
                        .map(|m| m.as_str().to_string())
                        .filter(|s| has_sb_marks(s))
                        .collect();
                    pratika_notes.push(format!("{kid}: {ps:?}"));
                }
            }
            if !sl.has_pp {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "missing_padapatha".to_string(),
                    detail: "US-accented kaṇḍikā missing पद-पाठः".to_string(),
                });
                continue;
            }
            if sl.vp_body.contains("पा\u{0966}") || sl.pp_body.contains("पा\u{0966}") {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "zero_abbrev_sign".to_string(),
                    detail: "Found digit-zero पा\\u0966".to_string(),
                });
            }
            if has_zero_corpus_count(&sl.pp_body) {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "zero_corpus_count".to_string(),
                    detail: "Found *CORPUS*-0".to_string(),
                });
            }
            if has_forbidden_ta(&sl.pp_body) {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "forbidden_ta_source".to_string(),
                    detail: "Found *TA*".to_string(),
                });
            }
            if has_forbidden_ek(&sl.pp_body) {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "forbidden_ek_source".to_string(),
                    detail: "Found *EK*".to_string(),
                });
            }
            if has_weak_placeholder_provenance(&sl.pp_body) {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "weak_placeholder_provenance".to_string(),
                    detail: "Found अनाम्नातम्/अनुमानम्".to_string(),
                });
            }

            let items = super::reconciler::parse_padapatha_items(&sl.pp_body);
            if items.is_empty() {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "empty_padapatha".to_string(),
                    detail: "0 parsed items".to_string(),
                });
                continue;
            }
            let pp_raw_or = if !sl.pp_raw.is_empty() {
                sl.pp_raw.clone()
            } else {
                super::shatapatha::format_padapatha_block(&items)
            };
            let snippet = build_cluster_validation_snippet(sl, &sl.vp_summary, &sl.vp_body, &pp_raw_or);
            let (rec_out, rec_logs) = super::reconciler::reconcile_markdown_blocks(
                &snippet, &empty_set, true, None, true, true, false, false, 1,
            );
            if !rec_logs.is_empty() || rec_out != snippet {
                if is_preserved {
                    preserved_notes.push(format!("{kid}: reconcile_diff"));
                } else {
                    for lg in rec_logs {
                        failures.push(SbKandikaAuditFailure {
                            kandika_id: kid.clone(),
                            rel_path: rel_posix.clone(),
                            heading: sl.heading.clone(),
                            sub_idx: sl.sub_idx,
                            kind: "reconcile_diff".to_string(),
                            detail: lg,
                        });
                    }
                }
            }
            let vp_for_audit = vp_body_to_clean_for_audit(&sl.vp_body);
            let padas_ref: Vec<String> = items.iter().map(|it| it.r#ref.clone()).collect();
            let (ok_vp, fail_i, win_vp, _) =
                super::sandhi_check::verify_mantra_sandhi(&padas_ref, &vp_for_audit, None, true);
            if !ok_vp && !is_preserved {
                failures.push(SbKandikaAuditFailure {
                    kandika_id: kid.clone(),
                    rel_path: rel_posix.clone(),
                    heading: sl.heading.clone(),
                    sub_idx: sl.sub_idx,
                    kind: "sandhi_vp_fail".to_string(),
                    detail: format!("idx={fail_i} win={win_vp}"),
                });
            }
            let n_vyat_pp = items.iter().filter(|it| it.vyat).count();
            if let Some(caps) = vyat_sum_re.captures(&sl.vp_summary) {
                let n1: usize = caps[1].parse().unwrap_or(999);
                let n2: usize = caps[2].parse().unwrap_or(999);
                if n_vyat_pp == 0 || n1 != n_vyat_pp || n2 != items.len() {
                    failures.push(SbKandikaAuditFailure {
                        kandika_id: kid.clone(),
                        rel_path: rel_posix.clone(),
                        heading: sl.heading.clone(),
                        sub_idx: sl.sub_idx,
                        kind: "vp_summary_vyatyasta_mismatch".to_string(),
                        detail: format!("{} != {n_vyat_pp}/{}", sl.vp_summary, items.len()),
                    });
                }
            }
            let mula_has_acc = sl.weber.contains('\u{1cd8}')
                || sl.shri.contains('\u{1cd8}')
                || sl.weber.contains('\u{0951}')
                || sl.shri.contains('\u{0951}')
                || sl.weber.contains('\u{0957}');
            if mula_has_acc || !sl.vp_summary.contains("यन्त्र-स्वरः") {
                let nxt_first = first_marks.get(idx + 1).and_then(|o| o.as_deref());
                let rep = super::shatapatha::audit_padapatha_against_sb(
                    &vp_for_audit,
                    &items,
                    &sl.weber,
                    &sl.shri,
                    nxt_first,
                );
                if !rep.unmapped_vp_syllables.is_empty() {
                    failures.push(SbKandikaAuditFailure {
                        kandika_id: kid.clone(),
                        rel_path: rel_posix.clone(),
                        heading: sl.heading.clone(),
                        sub_idx: sl.sub_idx,
                        kind: "audit_unmapped".to_string(),
                        detail: format!("{:?}", rep.unmapped_vp_syllables),
                    });
                }
                if !rep.unflagged_vyatyasta_padas.is_empty() {
                    failures.push(SbKandikaAuditFailure {
                        kandika_id: kid.clone(),
                        rel_path: rel_posix.clone(),
                        heading: sl.heading.clone(),
                        sub_idx: sl.sub_idx,
                        kind: "audit_unflagged_vyatyasta".to_string(),
                        detail: format!("{:?}", rep.unflagged_vyatyasta_padas),
                    });
                }
                if !rep.possibly_spurious_vyatyasta_padas.is_empty() {
                    failures.push(SbKandikaAuditFailure {
                        kandika_id: kid.clone(),
                        rel_path: rel_posix.clone(),
                        heading: sl.heading.clone(),
                        sub_idx: sl.sub_idx,
                        kind: "audit_spurious_vyatyasta".to_string(),
                        detail: format!("{:?}", rep.possibly_spurious_vyatyasta_padas),
                    });
                }
            }
        }
        let _ = (is_sbk_root, hdir);
        *ks.get_mut("failures").unwrap() += failures.len() - file_fail_start;
    }

    Ok(SbCorpusAuditReport {
        sb_root: sb_root_str,
        files_scanned: target_files.len(),
        total_kandikas: total_k,
        converted_kandikas: conv_k,
        unconverted_kandikas: unconv_k,
        preserved_pratika_sb_marks: pratika_notes,
        failures,
        per_kanda,
        preserved_us_notes: preserved_notes,
    })
}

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

    #[test]
    fn test_sb_batch_discover_verify_and_audit_synthetic_corpus() {
        let tmp = tempfile::tempdir().unwrap();
        let sb_root = tmp.path().join("sb");
        std::fs::create_dir_all(sb_root.join("01/01")).unwrap();
        std::fs::create_dir_all(sb_root.join("12/01")).unwrap();
        std::fs::write(sb_root.join("01/_index.md"), "+++\ntitle='01'\n+++\n").unwrap();
        std::fs::write(sb_root.join("01/01/file_list.md"), "list\n").unwrap();
        std::fs::write(
            sb_root.join("01/01/1.md"),
            concat!(
                "+++\ntitle = \"१\"\n+++\n\n",
                "## ०१\n\n",
                "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n",
                "यज्ञ᳘मे᳘वैतत्॥\n</details>\n\n",
                "<details><summary>मूलम् - श्रीधरादि</summary>\n\n",
                "यज्ञ᳘मे᳘वैतत्॥\n</details>\n\n",
                "<details><summary>मूलम् - Weber</summary>\n\n",
                "यज्ञ᳘मेॗवैतत्॥\n</details>\n",
            ),
        )
        .unwrap();
        std::fs::write(
            sb_root.join("12/01/1.md"),
            concat!(
                "+++\ntitle = \"१\"\n+++\n\n",
                "## ०१\n\n",
                "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n",
                "त᳘दपः᳘॥\n</details>\n\n",
                "<details><summary>मूलम् - श्रीधरादि</summary>\n\n",
                "त᳘दपः᳘॥\n</details>\n",
            ),
        )
        .unwrap();

        let all = discover_sb_content_files(&sb_root.to_string_lossy(), None);
        assert_eq!(all.len(), 2);
        let k12 = discover_sb_content_files(&sb_root.to_string_lossy(), Some(&["12".to_string()]));
        assert_eq!(k12.len(), 1);

        let adj = tmp.path().join("adj.jsonl");
        let rec1 = serde_json::json!({
            "rel_path": "01/01/1.md",
            "heading": "०१",
            "sub_idx": 0,
            "vp_clean": "यज्ञम् एवैतत् ॥",
            "items": [
                {"pada": "यज्ञ᳓म्", "just": "*RV*, *TS*"},
                {"pada": "एव᳓", "just": "*RV*, *TS*"},
                {"pada": "एत᳓त्", "just": "*RV*, *TS*"},
            ]
        });
        let rec2 = serde_json::json!({
            "rel_path": "12/01/1.md",
            "heading": "०१",
            "sub_idx": 0,
            "vp_clean": "तद् अपः ॥",
            "items": [
                {"pada": "त᳓त्", "just": "*RV*, *TS*, पा\u{0966} ६.१.१५८"},
                {"pada": "अपः᳓", "just": "*RV*, *TS*"},
            ]
        });
        std::fs::write(&adj, format!("{rec1}\n{rec2}\n")).unwrap();

        let rep = verify_and_apply_adjudications(&sb_root, &adj, false, false, false, &[]).unwrap();
        assert_eq!(rep.accepted, 2);
        assert_eq!(rep.rejected, 0);
        let txt12 = std::fs::read_to_string(sb_root.join("12/01/1.md")).unwrap();
        assert!(txt12.contains("पा॰ ६.१.१५८"));
        assert!(!txt12.contains("पा\u{0966}"));

        let audit = audit_full_sb_corpus(&sb_root, None, None, None).unwrap();
        assert!(audit.passed(), "failures: {:?}", audit.failures);
        assert_eq!(audit.converted_kandikas, 2);
    }
}
