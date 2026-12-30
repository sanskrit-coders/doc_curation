//! Helpers for resolving Vedic mantras in sūtra/paddhati Markdown to canonical `js_include` blocks
//! ported from `doc_curation_projects/veda/suutra_includer.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use curation_utils::file_helper::get_storage_name;
use fancy_regex::Regex as FRegex;
use md_curation::content_processor::commentary::helper as commentary_helper;
use md_curation::content_processor::details::common as details_common;
use md_curation::content_processor::include::{seeker, transformer};
use md_curation::content_processor::section_helper;
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::accent::samhita_splitter::strip_vedic_accents;
use crate::sanskrit::accent::sandhi_check::devanagari_to_slp1;
use crate::sanskrit::accent::us_converter::split_frontmatter_verbatim;
use crate::sanskrit::veda::norm::to_dev_digits;

fn re_forbidden_seg() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:^|/)(?:mUlam|private|bhaTTa-bhAskara-bhAShyam|paippalAdam|vedAH_sAma)(?:/|$)")
            .unwrap()
    })
}
fn re_kathaka_seg() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:^|/)kAThakam(?:/|$)").unwrap())
}
fn re_taitt_kathaka_seg() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:^|/)taittirIyam/sArasvata-vibhAgaH/kAThakam(?:/|$)").unwrap())
}
fn re_apastamba_mantradi() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:^|/)taittirIyam/sUtram/ApastambaH/gRhyam/paddhatiH/mantrAdi(?:/|$)").unwrap()
    })
}
fn re_paddhati_seg() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:^|/)paddhatiH(?:/|$)").unwrap())
}
fn re_sutram_seg() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:^|/)sUtram(?:/|$)").unwrap())
}
fn re_numbered_vp_title() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^(विश्वास-प्रस्तुतिः(?:\s*-\s*(?:यजुः|ऋक्|ब्राह्मणम्))?\s*-\s*)([०-९0-9]+(?:\.[०-९0-9]+)?)(?:\s|$)")
            .unwrap()
    })
}
fn re_volatile_vp_suffix() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:\s*\((?:यन्त्र-स्वरः|[०-९0-9]+/[०-९0-9]+\s+व्यत्यस्त-स्वराः)\))+\s*$")
            .unwrap()
    })
}
fn re_js_meta() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"([.^$*+?{}\[\]\\|()])").unwrap())
}
fn re_js_bad_escape() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\\[- ,:;!@/#~]").unwrap())
}
fn re_non_ascii_wb() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[^\x00-\x7f]\\b|\\b[^\x00-\x7f]").unwrap())
}
fn re_escaped_volatile() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:\\ )?\\\([^)]*(?:व्यत्यस्त|यन्त्र)[^)]*\\\)").unwrap())
}

pub fn is_forbidden_canonical_target(file_path: &Path) -> bool {
    let norm = file_path.to_string_lossy().replace('\\', "/");
    let norm = norm.trim();
    if norm.is_empty() {
        return true;
    }
    if re_forbidden_seg().is_match(norm) {
        return true;
    }
    if re_paddhati_seg().is_match(norm) && !re_apastamba_mantradi().is_match(norm) {
        return true;
    }
    if (re_kathaka_seg().is_match(norm) && !re_taitt_kathaka_seg().is_match(norm))
        || norm.contains("kaTha-kapiShTalAH")
    {
        return true;
    }
    false
}

pub fn is_taittiriya_or_shakala_target(file_path: &Path) -> bool {
    if is_forbidden_canonical_target(file_path) {
        return false;
    }
    let norm = file_path.to_string_lossy().replace('\\', "/");
    let norm = norm.trim();
    if re_sutram_seg().is_match(norm) && !norm.contains("taittirIyam/sUtram/") {
        return false;
    }
    norm.contains("taittirIyam/")
        || norm.contains("vedAH_Rk/static/shAkalam/")
        || norm.contains("vedAH_Rk/content/shAkalam/khilam/")
}

fn escape_js_regex_literal(text: &str) -> String {
    re_js_meta().replace_all(text, r"\$1").into_owned()
}

fn strip_volatile_vp_suffix(title: &str) -> String {
    re_volatile_vp_suffix().replace(title, "").trim().to_string()
}

/// Build an unambiguous JS/Rust-compatible `detailsPattern` matching `titles`.
pub fn make_details_pattern(titles: &[String], all_summary_titles: &[String]) -> Result<String, String> {
    let mut unique_titles: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for t in titles {
        if seen.insert(t.clone()) {
            unique_titles.push(t.clone());
        }
    }
    if unique_titles.is_empty() {
        return Err("titles must be non-empty".to_string());
    }
    let target_set: HashSet<&str> = unique_titles.iter().map(String::as_str).collect();
    let matches_exactly = |pat: &str| -> bool {
        let Ok(compiled) = FRegex::new(&format!("(?s){pat}")) else {
            return false;
        };
        let hits: Vec<&str> = all_summary_titles
            .iter()
            .filter(|t| compiled.is_match(t).unwrap_or(false))
            .map(String::as_str)
            .collect();
        if hits.len() != unique_titles.len() {
            return false;
        }
        let hit_set: HashSet<&str> = hits.into_iter().collect();
        hit_set == target_set
    };

    let mut prefixes_nums: Vec<(String, String)> = Vec::new();
    let mut all_numbered = true;
    for title in &unique_titles {
        if let Some(cap) = re_numbered_vp_title().captures(title) {
            prefixes_nums.push((cap[1].to_string(), cap[2].to_string()));
        } else {
            all_numbered = false;
            break;
        }
    }
    if all_numbered && !prefixes_nums.is_empty() {
        let prefixes: HashSet<&str> = prefixes_nums.iter().map(|(p, _)| p.as_str()).collect();
        let nums: Vec<&str> = prefixes_nums.iter().map(|(_, n)| n.as_str()).collect();
        let num_set: HashSet<&str> = nums.iter().copied().collect();
        if prefixes.len() == 1 && num_set.len() == nums.len() {
            let prefix = escape_js_regex_literal(prefixes_nums[0].0.as_str());
            let alt = if nums.len() == 1 {
                escape_js_regex_literal(nums[0])
            } else {
                format!(
                    "(?:{})",
                    nums.iter()
                        .map(|n| escape_js_regex_literal(n))
                        .collect::<Vec<_>>()
                        .join("|")
                )
            };
            let pat = format!(r"^{prefix}{alt}(?:\s|$).*");
            if matches_exactly(&pat) {
                return Ok(pat);
            }
        }
    }

    if unique_titles.len() == 1 {
        let title = &unique_titles[0];
        let base = strip_volatile_vp_suffix(title);
        if !base.is_empty() {
            let esc_base = escape_js_regex_literal(&base);
            for cand in [format!(r"^{esc_base}(?:\s|$).*"), format!(r"^{esc_base}.*")] {
                if matches_exactly(&cand) {
                    return Ok(cand);
                }
            }
        }
        let escaped = escape_js_regex_literal(title);
        if matches_exactly(&escaped) {
            return Ok(escaped);
        }
        return Ok(format!("^{escaped}$"));
    }

    let mut inner_parts: Vec<String> = Vec::new();
    for title in &unique_titles {
        let single = make_details_pattern(std::slice::from_ref(title), all_summary_titles)?;
        if single.starts_with('^') && single.ends_with('$') {
            inner_parts.push(single[1..single.len() - 1].to_string());
        } else if let Some(rest) = single.strip_prefix('^') {
            inner_parts.push(rest.to_string());
        } else {
            inner_parts.push(format!(".*{single}.*"));
        }
    }
    let combined = format!("^(?:{})$", inner_parts.join("|"));
    if matches_exactly(&combined) {
        return Ok(combined);
    }
    Ok(format!(
        "^(?:{})$",
        unique_titles
            .iter()
            .map(|t| escape_js_regex_literal(t))
            .collect::<Vec<_>>()
            .join("|")
    ))
}

#[derive(Debug, Clone, PartialEq)]
pub struct CoverageReport {
    pub coverage: f64,
    pub matched_words: usize,
    pub total_words: usize,
    pub missing_words: Vec<String>,
    pub used_abbrev_mode: bool,
}

pub fn to_slp1_words(text: &str, use_new_reading: bool) -> Vec<String> {
    let re_sug = Regex::new(r"\[\[([^\]|]*)\|([^\]]*)\]\]").unwrap();
    let cleaned = re_sug.replace_all(text, |c: &regex::Captures| {
        if use_new_reading { c[2].to_string() } else { c[1].to_string() }
    });
    let cleaned = Regex::new(r"(?s)\+\+\+.*?\+\+\+").unwrap().replace_all(&cleaned, " ");
    let cleaned = Regex::new(r"\(\s*(?:सू|ऋ|य|तै|आ|बौ|वैख)[^)]*\)").unwrap().replace_all(&cleaned, " ");
    let cleaned = Regex::new(r"<[^>]+>").unwrap().replace_all(&cleaned, " ");
    let cleaned = strip_vedic_accents(&cleaned);
    let cleaned = cleaned.replace('ᳵ', "ः").replace('ᳶ', "ः");
    let cleaned = Regex::new(r"[\u{1CD0}-\u{1CF4}\u{1CF7}-\u{1CFF}\u{0951}-\u{0954}\u{A8E0}-\u{A8FF}\u{093C}]+")
        .unwrap()
        .replace_all(&cleaned, "");
    let cleaned = Regex::new(r"\([^)]*\)").unwrap().replace_all(&cleaned, " ");
    let slp = devanagari_to_slp1(&cleaned).replace('M', "m");
    Regex::new(r"[^a-zA-Z'~]+")
        .unwrap()
        .split(&slp)
        .map(|t| t.trim_matches('\''))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn audit_slp1_mantra_coverage(
    raw_mantra: &str,
    included_text: &str,
    min_word_len: usize,
    ignore_pranava: bool,
) -> CoverageReport {
    let re_abbr = Regex::new(r"[॰\+]+|\.{2,}").unwrap();
    let abbreviated = re_abbr.is_match(raw_mantra);
    let mut query_items: Vec<(String, bool)> = Vec::new();
    if abbreviated {
        let parts: Vec<&str> = re_abbr
            .split(raw_mantra)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        for (pi, part) in parts.iter().enumerate() {
            let ws: Vec<String> = to_slp1_words(part, true)
                .into_iter()
                .filter(|w| w.len() >= min_word_len)
                .collect();
            for (wi, w) in ws.iter().enumerate() {
                query_items.push((w.clone(), wi + 1 == ws.len() && pi + 1 < parts.len()));
            }
        }
    } else {
        for w in to_slp1_words(raw_mantra, true) {
            if w.len() >= min_word_len {
                query_items.push((w, false));
            }
        }
    }
    if ignore_pranava {
        query_items.retain(|(w, _)| w != "om" && w != "oM");
    }
    if query_items.is_empty() {
        return CoverageReport {
            coverage: 1.0,
            matched_words: 0,
            total_words: 0,
            missing_words: Vec::new(),
            used_abbrev_mode: abbreviated,
        };
    }

    let tgt_words = to_slp1_words(included_text, true);
    let tgt_set: HashSet<&str> = tgt_words.iter().map(String::as_str).collect();
    let fold_sandhi = |s: &str| -> String {
        let s = s.replace('\'', "").replace('~', "M").replace('M', "m");
        let s = Regex::new(r"H([sSz])").unwrap().replace_all(&s, "$1$1").into_owned();
        FRegex::new(r"[mnNR](?=[kgcjtdpb])")
            .unwrap()
            .replace_all(&s, "m")
            .into_owned()
    };
    let tgt_joined = fold_sandhi(&tgt_words.join(""));

    let mut missing = Vec::new();
    let mut matched = 0usize;
    for (w, is_abbr_boundary) in query_items {
        let w_fold = fold_sandhi(&w);
        if ignore_pranava && w_fold == "svAhA" {
            continue;
        }
        let stem = if w_fold.len() > 3 && matches!(w_fold.chars().last(), Some('H' | 'm' | 'n')) {
            w_fold[..w_fold.len() - 1].to_string()
        } else {
            w_fold.clone()
        };
        let trunc = if is_abbr_boundary && w_fold.len() >= 4 {
            w_fold[..w_fold.len() - 1].to_string()
        } else {
            String::new()
        };
        if tgt_set.contains(w.as_str())
            || tgt_joined.contains(&w_fold)
            || (stem.len() >= 3 && tgt_joined.contains(&stem))
            || (trunc.len() >= 3 && tgt_joined.contains(&trunc))
        {
            matched += 1;
        } else {
            missing.push(w);
        }
    }
    let denom = matched + missing.len();
    CoverageReport {
        coverage: if denom > 0 {
            matched as f64 / denom as f64
        } else {
            1.0
        },
        matched_words: matched,
        total_words: denom,
        missing_words: missing,
        used_abbrev_mode: abbreviated,
    }
}

fn infer_include_level(text: &str, pos: usize, default_lvl: &str) -> String {
    let hs = section_helper::find_headings(&text[..pos], 2, 2, false, true, true, false, true)
        .unwrap_or_default();
    let sec_start = hs.last().map(|h| h.start).unwrap_or(0);
    if let Ok(sec_incs) = seeker::parse_js_includes(&text[sec_start..pos], true, None, None, false, true) {
        if let Some(lvl) = sec_incs
            .iter()
            .rev()
            .filter_map(|b| b.h1_level.as_deref())
            .find(|l| l.chars().all(|c| c.is_ascii_digit()))
        {
            return lvl.to_string();
        }
    }
    if let Ok(all_incs) = seeker::parse_js_includes(text, true, None, None, false, true) {
        if let Some(lvl) = all_incs
            .iter()
            .rev()
            .filter_map(|b| b.h1_level.as_deref())
            .find(|l| l.chars().all(|c| c.is_ascii_digit()))
        {
            return lvl.to_string();
        }
    }
    default_lvl.to_string()
}

pub fn is_fragile_details_pattern(pattern: Option<&str>) -> bool {
    let Some(p) = pattern else { return false };
    if p.is_empty() {
        return false;
    }
    re_js_bad_escape().is_match(p)
        || re_non_ascii_wb().is_match(p)
        || p.contains("व्यत्यस्त")
        || p.contains("यन्त्र")
}

fn match_titles_for_fragile_pattern(pattern: &str, titles: &[String]) -> Vec<String> {
    if let Ok(re) = FRegex::new(&format!("(?s){pattern}")) {
        let hits: Vec<String> = titles
            .iter()
            .filter(|t| re.is_match(t).unwrap_or(false))
            .cloned()
            .collect();
        if !hits.is_empty() {
            return hits;
        }
    }
    let stripped = re_escaped_volatile().replace_all(pattern, "").into_owned();
    let stripped = strip_volatile_vp_suffix(&stripped);
    let stripped = re_js_bad_escape()
        .replace_all(&stripped, |c: &regex::Captures| c[0][1..].to_string())
        .trim()
        .to_string();
    if stripped.is_empty() {
        return Vec::new();
    }
    if let Ok(re2) = FRegex::new(&format!("(?s){stripped}")) {
        let hits: Vec<String> = titles
            .iter()
            .filter(|t| re2.is_match(t).unwrap_or(false))
            .cloned()
            .collect();
        if !hits.is_empty() {
            return hits;
        }
    }
    let esc = escape_js_regex_literal(&stripped);
    if let Ok(re3) = Regex::new(&esc) {
        return titles.iter().filter(|t| re3.is_match(t)).cloned().collect();
    }
    Vec::new()
}

pub fn upgrade_fragile_details_patterns_in_text(
    text: &str,
    file_path: &Path,
    hugo_base_dir: &str,
    prefill: bool,
    target_cache: &mut HashMap<String, (Vec<String>, Vec<String>)>,
) -> Result<(String, Vec<BTreeMap<String, String>>), String> {
    let fp_str = file_path.to_string_lossy().into_owned();
    let blocks = seeker::parse_js_includes(text, false, None, None, false, true)
        .map_err(|e| e.to_string())?;
    let mut edits: Vec<(seeker::JsIncludeBlock, String, String)> = Vec::new();

    for blk in blocks {
        let attrs_list = seeker::parse_open_tag_attrs(&blk.open_tag);
        let old_dp = seeker::get_tag_attr(&attrs_list, "detailspattern");
        if !is_fragile_details_pattern(old_dp.as_deref()) || blk.url.is_empty() {
            continue;
        }
        let old_dp = old_dp.unwrap();
        let Some(tgt_str) = seeker::resolve_include_file_path(&blk.url, hugo_base_dir, Some(&fp_str))
        else {
            continue;
        };
        let tgt_p = Path::new(&tgt_str);
        if !tgt_p.is_file() {
            continue;
        }
        let (top_titles, rec_titles) = if let Some(cached) = target_cache.get(&tgt_str) {
            cached.clone()
        } else {
            let raw = fs::read_to_string(tgt_p).map_err(|e| e.to_string())?;
            let (_, body) = split_frontmatter_verbatim(&raw);
            let top: Vec<String> = details_common::parse_details(&body, None, false, false, false, false)
                .unwrap_or_default()
                .into_iter()
                .map(|b| b.title)
                .collect();
            let rec: Vec<String> = details_common::parse_details(&body, None, true, false, false, false)
                .unwrap_or_default()
                .into_iter()
                .map(|b| b.title)
                .collect();
            target_cache.insert(tgt_str.clone(), (top.clone(), rec.clone()));
            (top, rec)
        };
        let mut pool = if top_titles.is_empty() {
            &rec_titles
        } else {
            &top_titles
        };
        let mut matched = match_titles_for_fragile_pattern(&old_dp, pool);
        if matched.is_empty() && !top_titles.is_empty() {
            matched = match_titles_for_fragile_pattern(&old_dp, &rec_titles);
            if !matched.is_empty() {
                pool = &rec_titles;
            }
        }
        if matched.is_empty() {
            continue;
        }
        let new_dp = make_details_pattern(&matched, pool)?;
        if new_dp != old_dp {
            edits.push((blk, old_dp, new_dp));
        }
    }

    if edits.is_empty() {
        return Ok((text.to_string(), Vec::new()));
    }

    let mut chars: Vec<char> = text.chars().collect();
    let mut updated_urls: HashSet<String> = HashSet::new();
    let mut changes = Vec::new();
    edits.sort_by(|a, b| b.0.start.cmp(&a.0.start));
    for (blk, old_dp, new_dp) in edits {
        let attrs = seeker::parse_open_tag_attrs(&blk.open_tag);
        let new_attrs = seeker::set_tag_attr(&attrs, "detailsPattern", Some(&new_dp));
        let new_open = seeker::format_open_tag(&new_attrs);
        chars.splice(blk.start..blk.open_end, new_open.chars());
        if !blk.url.is_empty() {
            updated_urls.insert(blk.url.clone());
        }
        let mut rec = BTreeMap::new();
        rec.insert("url".to_string(), blk.url);
        rec.insert("old".to_string(), old_dp);
        rec.insert("new".to_string(), new_dp);
        changes.push(rec);
    }
    let mut updated: String = chars.into_iter().collect();
    if prefill && !updated_urls.is_empty() {
        let pat = format!(
            "^(?:{})$",
            updated_urls
                .iter()
                .map(|u| regex::escape(u))
                .collect::<Vec<_>>()
                .join("|")
        );
        let flt = transformer::UrlFilter::Pattern(&pat);
        let (pref, _) = transformer::surgical_prefill_content(
            &updated,
            &fp_str,
            Some(&flt),
            hugo_base_dir,
            true,
            false,
            true,
        )
        .map_err(|e| e.to_string())?;
        updated = pref;
    }
    if let Some(issue) = seeker::check_tag_balance(&updated, &fp_str, true) {
        return Err(format!("Tag balance error upgrading detailsPattern in {}: {:?}", file_path.display(), issue));
    }
    Ok((updated, changes))
}

pub fn upgrade_fragile_details_patterns(
    roots: &[PathBuf],
    hugo_base_dir: &str,
    prefill: bool,
    dry_run: bool,
) -> Result<(Vec<String>, usize), String> {
    let mut cache = HashMap::new();
    let mut files_modified = Vec::new();
    let mut total_changes = 0usize;
    let mut md_paths = BTreeSet::new();
    for root in roots {
        if root.is_file() {
            md_paths.insert(root.clone());
        } else if root.is_dir() {
            for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
                if ent.file_type().is_file()
                    && ent.path().extension().and_then(|s| s.to_str()) == Some("md")
                {
                    md_paths.insert(ent.into_path());
                }
            }
        }
    }
    for md in md_paths {
        let orig = fs::read_to_string(&md).map_err(|e| e.to_string())?;
        if !orig.contains("detailsPattern=") {
            continue;
        }
        let (updated, changes) =
            upgrade_fragile_details_patterns_in_text(&orig, &md, hugo_base_dir, prefill, &mut cache)?;
        if !changes.is_empty() && updated != orig {
            files_modified.push(md.to_string_lossy().into_owned());
            total_changes += changes.len();
            if !dry_run {
                fs::write(&md, updated).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok((files_modified, total_changes))
}

pub fn extract_rk_vps_to_static(
    canon_file_path: &Path,
    rk_inline_indices: &[usize],
    hugo_base_dir: &str,
    dry_run: bool,
) -> Result<usize, String> {
    let orig_text = fs::read_to_string(canon_file_path).map_err(|e| e.to_string())?;
    let canon_str = canon_file_path.to_string_lossy();
    if !canon_str.contains("/sArasvata-vibhAgaH/") || !canon_str.contains("/sarva-prastutiH/") {
        return Err(format!("Unsupported canonical path layout: {canon_str}"));
    }
    let repo_root = Path::new(hugo_base_dir).join("vedAH_yajuH");
    let rel = canon_str.split("/sArasvata-vibhAgaH/").nth(1).unwrap();
    let (part0, rest) = rel.split_once("/sarva-prastutiH/").unwrap();
    let stem = rest.strip_suffix(".md").unwrap_or(rest);

    let static_vp_dir =
        repo_root.join(format!("static/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/vishvAsa-prastutiH/{stem}"));
    let static_st_dir =
        repo_root.join(format!("static/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/sarvASh_TIkAH/{stem}"));
    let vp_url_dir = format!("/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/vishvAsa-prastutiH/{stem}");
    let st_url_dir = format!("/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/sarvASh_TIkAH/{stem}");
    let own_st_prefix = format!("{st_url_dir}/");

    let items = commentary_helper::iter_prastuti_sequence(
        &orig_text,
        "विश्वास-प्रस्तुतिः",
        &["/vishvAsa-prastutiH/", "/yajuH/sarva-prastutiH/", "/brAhmaNam/sarva-prastutiH/"],
    )
    .map_err(|e| e.to_string())?;
    let inline_items: Vec<_> = items.into_iter().filter(|it| it.kind == "INLINE_VP").collect();
    let target_set: BTreeSet<usize> = rk_inline_indices.iter().copied().collect();

    struct PendingWrite {
        vp_path: PathBuf,
        vp_body: String,
        st_path: Option<PathBuf>,
        st_body: Option<String>,
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut writes: Vec<PendingWrite> = Vec::new();
    let mut seen_fnames = HashSet::new();
    let chars: Vec<char> = orig_text.chars().collect();

    for orig_idx in &target_set {
        let item = inline_items
            .get(*orig_idx)
            .ok_or_else(|| format!("inline_idx {orig_idx} out of range"))?;
        if !item.title.contains("ऋक्") {
            return Err(format!("Expected 'ऋक्' in summary, got {:?}", item.title));
        }
        let tot_ord = item.top_idx + 1;
        let incipit = commentary_helper::extract_prastuti_incipit(&item.body, 3, 22, true)
            .map_err(|e| e.to_string())?;
        let slug_src = incipit.replace('ᳶ', "ः").replace('ᳵ', "ः");
        let slug = get_storage_name(&slug_src, Some("devanagari"), None, "auto", false)
            .map_err(|e| e.to_string())?;
        if slug.len() < 2 {
            return Err(format!("Failed slug for {incipit:?}"));
        }

        let mut j = item.end;
        while j < chars.len() && matches!(chars[j], ' ' | '\t' | '\r' | '\n') {
            j += 1;
        }
        let tail: String = chars[j..].iter().collect();
        let mut st_url: Option<String> = None;
        let mut st_body = String::new();
        let mut st_end = item.end;
        let mut st_lvl: Option<String> = None;
        let mut is_inline_st = false;

        if tail.starts_with("<details") {
            let blks = details_common::parse_details(&tail, None, false, false, false, true)
                .map_err(|e| e.to_string())?;
            if let Some(b) = blks.first() {
                if b.start == 0 && b.title.contains("सर्वाष् टीकाः") {
                    is_inline_st = true;
                    st_end = j + b.end;
                    st_body = b.body.clone();
                }
            }
        } else if tail.starts_with("<div") {
            let incs = seeker::parse_js_includes(&tail, false, None, None, false, true)
                .map_err(|e| e.to_string())?;
            if let Some(b) = incs.first() {
                if b.start == 0 && b.open_tag.contains("सर्वाष् टीकाः") {
                    st_url = if b.url.is_empty() { None } else { Some(b.url.clone()) };
                    st_lvl = b.h1_level.clone().filter(|l| l.chars().all(|c| c.is_ascii_digit()));
                }
            }
        }
        if !is_inline_st && st_url.is_none() {
            return Err(format!("Missing paired सर्वाष् टीकाः after Rk VP idx {orig_idx}"));
        }

        let fname = if let Some(ref u) = st_url {
            if let Some(rest) = u.strip_prefix(&own_st_prefix) {
                rest.to_string()
            } else {
                format!("{tot_ord:02}_{slug}.md")
            }
        } else {
            format!("{tot_ord:02}_{slug}.md")
        };
        if fname.contains('/') || !seen_fnames.insert(fname.clone()) {
            return Err(format!("Invalid/duplicate static filename {fname:?}"));
        }
        let dev_num = to_dev_digits(&format!("{tot_ord:02}"));
        let fm_title = format!("{dev_num} {}", incipit.trim());
        let byte_start: usize = chars[..item.start].iter().map(|c| c.len_utf8()).sum();
        let lvl = st_lvl.unwrap_or_else(|| infer_include_level(&orig_text, byte_start, "4"));

        let vp_target_path = static_vp_dir.join(&fname);
        let vp_url = format!("{vp_url_dir}/{fname}");
        if vp_target_path.exists() {
            return Err(format!("VP static file already exists: {}", vp_target_path.display()));
        }
        let vp_file_content =
            format!("+++\ntitle = \"{fm_title}\"\nunicode_script = \"devanagari\"\n+++\n\n{}\n", item.body);

        let (rep_end, replacement, st_path, st_file_content) = if is_inline_st {
            let sp = static_st_dir.join(&fname);
            if sp.exists() {
                return Err(format!("ST static file already exists: {}", sp.display()));
            }
            let out_st_url = format!("{st_url_dir}/{fname}");
            let sc = format!("+++\ntitle = \"{fm_title}\"\nunicode_script = \"devanagari\"\n+++\n\n{st_body}\n");
            let rep = format!(
                "<div class=\"js_include\" newlevelforh1=\"{lvl}\" title=\"विश्वास-प्रस्तुतिः\" unfilled url=\"{vp_url}\">\n</div>\n\n\
                 <div class=\"js_include collapsed\" newlevelforh1=\"{lvl}\" title=\"सर्वाष् टीकाः\" unfilled url=\"{out_st_url}\">\n</div>"
            );
            (st_end, rep, Some(sp), Some(sc))
        } else {
            let rep = format!(
                "<div class=\"js_include\" newlevelforh1=\"{lvl}\" title=\"विश्वास-प्रस्तुतिः\" unfilled url=\"{vp_url}\">\n</div>"
            );
            (item.end, rep, None, None)
        };
        edits.push((item.start, rep_end, replacement));
        writes.push(PendingWrite {
            vp_path: vp_target_path,
            vp_body: vp_file_content,
            st_path,
            st_body: st_file_content,
        });
    }

    let mut new_chars = chars;
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    for (s, e, rep) in &edits {
        new_chars.splice(*s..*e, rep.chars());
    }
    let new_text: String = new_chars.into_iter().collect();
    if let Some(issue) = seeker::check_tag_balance(&new_text, &canon_str, true) {
        return Err(format!("Tag balance error after Stage 1A extraction: {issue:?}"));
    }
    if !dry_run {
        for w in writes {
            if let Some(p) = w.vp_path.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::write(&w.vp_path, w.vp_body).map_err(|e| e.to_string())?;
            if let (Some(sp), Some(sb)) = (w.st_path, w.st_body) {
                if let Some(p) = sp.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::write(&sp, sb).map_err(|e| e.to_string())?;
            }
        }
        fs::write(canon_file_path, new_text).map_err(|e| e.to_string())?;
    }
    Ok(edits.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_target_guards_and_details_pattern() {
        assert!(is_forbidden_canonical_target(Path::new("/a/mUlam/x.md")));
        assert!(is_forbidden_canonical_target(Path::new("/a/kAThakam/x.md")));
        assert!(!is_forbidden_canonical_target(Path::new(
            "/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/kAThakam/x.md"
        )));
        assert!(is_taittiriya_or_shakala_target(Path::new(
            "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/01/001.md"
        )));

        let all = vec![
            "विश्वास-प्रस्तुतिः - ७० तद् अप्य् (13/23 व्यत्यस्त-स्वराः)".to_string(),
            "विश्वास-प्रस्तुतिः - ७१ अन्यत् (यन्त्र-स्वरः)".to_string(),
        ];
        let pat = make_details_pattern(&[all[0].clone()], &all).unwrap();
        assert!(!pat.contains("व्यत्यस्त"));
        assert!(!pat.contains("\\ "));
        assert!(pat.contains("७०"));
    }

    #[test]
    fn slp1_coverage_handles_abbrev_and_sandhi() {
        let rep = audit_slp1_mantra_coverage(
            "अग्निमीळे पुरो॰ रत्नधातमम्",
            "अग्निमीळे पुरोहितं यज्ञस्य देवमृत्विजम् होतारं रत्नधातमम्",
            2,
            true,
        );
        assert_eq!(rep.coverage, 1.0);
        assert!(rep.used_abbrev_mode);
    }
}
