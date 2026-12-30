//! Utilities for filtering `sarva-prastutiH` includes and cleaning Vedic paddhati Markdown files
//! ported from `doc_curation_projects/veda/paddhati_cleaner.py`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use fancy_regex::Regex as FRegex;
use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{self as details_common, slice_chars};
use md_curation::content_processor::include::{seeker, transformer};
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::accent::us_converter::{
    split_frontmatter_verbatim, to_us_accents_markdown, DEFAULT_SKIP_PATTERN, DEFAULT_US_PAUSES,
};

pub const DEFAULT_HUGO_BASE_DIR: &str = "/home/vvasuki/gitland/vishvAsa";
pub const DEFAULT_VP_DETAILS_PATTERN: &str = r"^विश्वास-प्रस्तुतिः.*";
pub const DEFAULT_SARVA_PRASTUTI_URL_SUBSTR: &str = "/sarva-prastutiH/";
pub const DEFAULT_SARVASH_TIKAH_URL_SUBSTR: &str = "/sarvASh_TIkAH/";
pub const DEFAULT_EXCLUDE_TIKAH_URL_SUBSTRINGS: &[&str] = &["sUtra-pAThaH/sarvASh_TIkAH/"];
pub const DEFAULT_EXCLUDE_INCLUDE_FILTER_SUBSTRINGS: &[&str] = &["ArSheya-kANDa-vibhAgaH"];
pub const DEFAULT_EXCLUDE_INCLUDE_FILTER_FILES: &[&str] = &[
    "bhRgu-vallI/01_brahmajijnAsA.md",
    "ApastambaH/gRhyam/sarva-prastutiH/04_vivAhaprakaraNam.md",
];
pub const DEFAULT_EXCLUDED_DETAILS_KEYWORDS: &[&str] = &[
    "मूलम्",
    "पद-पाठः",
    "पदपाठः",
    "तमिऴ्",
    "द्राविड",
    "विश्वास-टिप्पनी",
];

fn mangled_patterns() -> &'static Vec<FRegex> {
    static V: OnceLock<Vec<FRegex>> = OnceLock::new();
    V.get_or_init(|| {
        vec![
            FRegex::new(r"[ऑॅॉ᳴]|ःँ|ँँ").unwrap(),
            FRegex::new(r"ँ[\u{093e}-\u{094d}]").unwrap(),
            FRegex::new(r"[\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}]ँ").unwrap(),
            FRegex::new(r"(?<=[\u{0905}-\u{0939}\u{093e}-\u{094d}])[०४५६७८९]+(?=[\u{0902}\u{0903}\u{0905}-\u{0939}\u{093e}-\u{094d}])").unwrap(),
            FRegex::new(r"(?<=[\u{0905}-\u{0939}])[१२३]+(?=[\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}\u{093e}-\u{094d}])").unwrap(),
            FRegex::new(r"\ufffd|(?<=[\u{0905}-\u{0939}\u{093e}-\u{094d}])\?(?=[\u{0905}-\u{0939}\u{093e}-\u{094d}])").unwrap(),
        ]
    })
}

fn re_candrabindu_inline() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"[\u{0900}-\u{097f}\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}]*ँ[\u{0905}-\u{0939}][\u{0900}-\u{097f}\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}]*").unwrap()
    })
}
fn re_dependent_accent() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}\u{1cdc}]").unwrap())
}
fn re_comma_padapatha() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?:^|[\s।॥\(\[])([^\s,।॥\(\[]{1,40}[\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}ॅॉ᳴][^\s,।॥\(\[]{0,25})\s*,\s*([^\s,।॥\(\[]{1,40}(?:[\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}ॅॉ᳴]|[\u{0905}-\u{0939}])[^\s,।॥]{0,25})",
        )
        .unwrap()
    })
}
fn re_valid_anunasika() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"^(?:सिँह.*|हँस.*|वँश.*|अँश.*|अँह.*|पाँस.*|माँस.*|पुँस.*|पुँश.*|पुँस्.*|.*सँ(?:र|श|स|ह|स्थ|स्र|सि|शित|शी|स्प|सृ).*|.*(?:शँस|हिँस|दँश|दृँह|रँह|भँस|मँस|ध्वँस|स्रँस|त्रयस्त्रिँश|एकविँश|द्वाविँश|चतुर्विँश|सप्तविँश|त्रिँश).*|.*(?:हवीँ|ज्योतीँ|तपूँ|यजूँ|छन्दाँ|परूँ|रोचीँ|शोचीँ|आँशु).*|.*(?:यासाँ|ताँ|याँ|काँ|वाँ|इमाँ|देवाँ|लोकाँ|पशूँ|रक्षाँ|वेदाँ|द्वेषाँ|यज्ञाँ|गुणाँ|पाशाँ).*)$",
        )
        .unwrap()
    })
}
fn re_page_marker() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[([0-9०-९]+)\]\]").unwrap())
}
fn re_footnote_id() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\^([^\]]+)\]").unwrap())
}
fn re_bare_heading_or_hr() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(?:#{1,6}\s+.*|[_-]{3,})$").unwrap())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentInvariantReport {
    pub file_path: String,
    pub tag_balance_ok: bool,
    pub missing_page_marks: Vec<String>,
    pub extra_page_marks: Vec<String>,
    pub missing_footnotes: Vec<String>,
    pub extra_footnotes: Vec<String>,
}

impl DocumentInvariantReport {
    pub fn ok(&self) -> bool {
        self.tag_balance_ok
            && self.missing_page_marks.is_empty()
            && self.extra_page_marks.is_empty()
            && self.missing_footnotes.is_empty()
            && self.extra_footnotes.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludeFilterReport {
    pub files_scanned: usize,
    pub files_modified: Vec<String>,
    pub includes_updated: usize,
    pub hosts_refreshed: Vec<String>,
    pub invariant_failures: Vec<DocumentInvariantReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccentScanFinding {
    pub file_path: String,
    pub line_no: usize,
    pub kind: String,
    pub snippet: String,
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileAccentSummary {
    pub file_path: String,
    pub mangled_count: usize,
    pub suspect_candrabindu_count: usize,
    pub dependent_count: usize,
    pub comma_padapatha_count: usize,
    pub findings: Vec<AccentScanFinding>,
}

impl FileAccentSummary {
    pub fn total_count(&self) -> usize {
        self.mangled_count
            + self.suspect_candrabindu_count
            + self.dependent_count
            + self.comma_padapatha_count
    }
}

fn merge_spans(spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let mut s: Vec<(usize, usize)> = spans.into_iter().filter(|(a, b)| b > a).collect();
    if s.is_empty() {
        return s;
    }
    s.sort();
    let mut merged = vec![s[0]];
    for (a, b) in s.into_iter().skip(1) {
        let last = merged.last_mut().unwrap();
        if a <= last.1 {
            last.1 = last.1.max(b);
        } else {
            merged.push((a, b));
        }
    }
    merged
}

fn strip_js_includes_preserving_newlines(text: &str) -> String {
    let blocks = seeker::parse_js_includes(text, false, None, None, false, true).unwrap_or_default();
    if blocks.is_empty() {
        return text.to_string();
    }
    let map = CharMap::new(text);
    let mut out = String::with_capacity(text.len());
    let mut cur = 0usize;
    for blk in &blocks {
        if blk.start > cur {
            out.push_str(&slice_chars(text, &map, cur, blk.start));
        }
        let seg = slice_chars(text, &map, blk.start, blk.end);
        let nl = seg.matches('\n').count();
        for _ in 0..nl {
            out.push('\n');
        }
        cur = blk.end;
    }
    let total = map.char_len();
    if cur < total {
        out.push_str(&slice_chars(text, &map, cur, total));
    }
    out
}

pub fn extract_page_markers(text: &str, outside_js_includes: bool) -> BTreeMap<String, usize> {
    let target = if outside_js_includes {
        strip_js_includes_preserving_newlines(text)
    } else {
        text.to_string()
    };
    let mut counts = BTreeMap::new();
    for cap in re_page_marker().captures_iter(&target) {
        *counts.entry(cap[1].to_string()).or_insert(0) += 1;
    }
    counts
}

pub fn extract_footnote_ids(text: &str, outside_js_includes: bool) -> BTreeSet<String> {
    let target = if outside_js_includes {
        strip_js_includes_preserving_newlines(text)
    } else {
        text.to_string()
    };
    re_footnote_id()
        .captures_iter(&target)
        .map(|c| c[1].to_string())
        .collect()
}

pub fn verify_document_invariants(
    original: &str,
    updated: &str,
    file_path: &str,
    check_pages: bool,
    check_footnotes: bool,
) -> DocumentInvariantReport {
    let orig_bal = seeker::check_tag_balance(original, file_path, true);
    let upd_bal = seeker::check_tag_balance(updated, file_path, true);
    let tag_balance_ok = match (&orig_bal, &upd_bal) {
        (_, None) => true,
        (Some(o), Some(u)) => o == u,
        (None, Some(_)) => false,
    };
    let (mut missing_pages, mut extra_pages) = (Vec::new(), Vec::new());
    if check_pages {
        let op = extract_page_markers(original, true);
        let up = extract_page_markers(updated, true);
        for (k, &oc) in &op {
            let uc = up.get(k).copied().unwrap_or(0);
            if oc > uc {
                for _ in 0..(oc - uc) {
                    missing_pages.push(k.clone());
                }
            }
        }
        for (k, &uc) in &up {
            let oc = op.get(k).copied().unwrap_or(0);
            if uc > oc {
                for _ in 0..(uc - oc) {
                    extra_pages.push(k.clone());
                }
            }
        }
    }
    let (mut missing_fn, mut extra_fn) = (Vec::new(), Vec::new());
    if check_footnotes {
        let ofn = extract_footnote_ids(original, true);
        let ufn = extract_footnote_ids(updated, true);
        missing_fn = ofn.difference(&ufn).cloned().collect();
        extra_fn = ufn.difference(&ofn).cloned().collect();
    }
    DocumentInvariantReport {
        file_path: file_path.to_string(),
        tag_balance_ok,
        missing_page_marks: missing_pages,
        extra_page_marks: extra_pages,
        missing_footnotes: missing_fn,
        extra_footnotes: extra_fn,
    }
}

pub fn is_unfiltered_sarva_prastuti_include(blk: &seeker::JsIncludeBlock, url_substring: &str) -> bool {
    if blk.url.is_empty() || !blk.url.contains(url_substring) {
        return false;
    }
    let attrs = blk.attrs_dict();
    !attrs
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("detailspattern") || k.eq_ignore_ascii_case("title"))
}

pub fn is_narrowable_vp_include(
    blk: &seeker::JsIncludeBlock,
    current_file_path: Option<&Path>,
    url_substring: &str,
    hugo_base_dir: &str,
    details_pattern: &str,
    include_dual_details: bool,
) -> bool {
    if is_unfiltered_sarva_prastuti_include(blk, url_substring) {
        return true;
    }
    if !include_dual_details || current_file_path.is_none() || blk.url.is_empty() {
        return false;
    }
    let attrs = blk.attrs_dict();
    if attrs
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("detailspattern") || k.eq_ignore_ascii_case("title"))
    {
        return false;
    }
    let cur_str = current_file_path.unwrap().to_string_lossy();
    let Some(tgt) = seeker::resolve_include_file_path(&blk.url, hugo_base_dir, Some(&cur_str)) else {
        return false;
    };
    if !Path::new(&tgt).is_file() {
        return false;
    }
    let Ok(raw) = fs::read_to_string(&tgt) else {
        return false;
    };
    let (_, body) = split_frontmatter_verbatim(&raw);
    let filtered = transformer::filter_details_by_pattern(&body, Some(details_pattern), Some(".*"), "")
        .unwrap_or_default();
    if filtered.trim().is_empty() {
        return false;
    }
    let mut chars: Vec<char> = body.chars().collect();
    let mut dets = details_common::parse_details(&body, None, false, false, false, false)
        .unwrap_or_default();
    dets.sort_by(|a, b| b.start.cmp(&a.start));
    for d in dets {
        chars.splice(d.start..d.end, std::iter::empty::<char>());
    }
    let rem: String = chars.into_iter().collect();
    rem.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .all(|l| re_bare_heading_or_hr().is_match(l))
}

fn filter_narrowable_includes(
    text: &str,
    details_pattern: &str,
    url_substring: &str,
    current_file_path: Option<&Path>,
    hugo_base_dir: &str,
    include_dual_details: bool,
) -> (String, HashSet<String>, usize) {
    let blocks = seeker::parse_js_includes(text, false, None, None, false, true).unwrap_or_default();
    let targets: Vec<seeker::JsIncludeBlock> = blocks
        .into_iter()
        .filter(|b| {
            is_narrowable_vp_include(
                b,
                current_file_path,
                url_substring,
                hugo_base_dir,
                details_pattern,
                include_dual_details,
            )
        })
        .collect();
    if targets.is_empty() {
        return (text.to_string(), HashSet::new(), 0);
    }
    let cnt = targets.len();
    let selected_urls: HashSet<String> = targets
        .iter()
        .filter(|b| !b.url.is_empty())
        .map(|b| b.url.clone())
        .collect();
    let mut chars: Vec<char> = text.chars().collect();
    let mut sorted = targets;
    sorted.sort_by(|a, b| b.start.cmp(&a.start));
    for blk in sorted {
        let attrs = seeker::parse_open_tag_attrs(&blk.open_tag);
        let new_attrs = seeker::set_tag_attr(&attrs, "detailsPattern", Some(details_pattern));
        let new_open = seeker::format_open_tag(&new_attrs);
        chars.splice(blk.start..blk.open_end, new_open.chars());
    }
    (chars.into_iter().collect(), selected_urls, cnt)
}

pub fn filter_sarva_prastuti_includes_in_text(
    text: &str,
    details_pattern: &str,
    url_substring: &str,
    current_file_path: Option<&Path>,
    hugo_base_dir: &str,
    include_dual_details: bool,
) -> (String, usize) {
    let (u, _, c) = filter_narrowable_includes(
        text,
        details_pattern,
        url_substring,
        current_file_path,
        hugo_base_dir,
        include_dual_details,
    );
    (u, c)
}

pub fn strip_tiikaa_includes_in_text(
    text: &str,
    url_substring: &str,
    exclude_url_substrings: &[&str],
    recursive: bool,
) -> (String, usize) {
    let blocks = seeker::parse_js_includes(text, recursive, None, None, false, true).unwrap_or_default();
    let mut targets: Vec<seeker::JsIncludeBlock> = blocks
        .into_iter()
        .filter(|b| {
            !b.url.is_empty()
                && b.url.contains(url_substring)
                && !exclude_url_substrings.iter().any(|ex| b.url.contains(ex))
        })
        .collect();
    if targets.is_empty() {
        return (text.to_string(), 0);
    }
    targets.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut outer = Vec::new();
    let mut last_end = 0usize;
    for blk in targets {
        if blk.start < last_end {
            continue;
        }
        last_end = blk.end;
        outer.push(blk);
    }
    let cnt = outer.len();
    let map = CharMap::new(text);
    let mut out = text.to_string();
    for blk in outer.into_iter().rev() {
        let bs = map.byte_index(blk.start);
        let be = map.byte_index(blk.end);
        let line_start = out[..bs].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let (cut_s, cut_e) = if out[line_start..bs].trim().is_empty() {
            let ce = if out[be..].starts_with("\r\n") {
                be + 2
            } else if out[be..].starts_with('\n') || out[be..].starts_with('\r') {
                be + 1
            } else {
                be
            };
            (line_start, ce)
        } else {
            (bs, be)
        };
        let mut before = out[..cut_s].to_string();
        let mut after = out[cut_e..].to_string();
        while before.ends_with("\n\n") && after.starts_with('\n') {
            after.remove(0);
        }
        while before.ends_with('\n') && after.starts_with("\n\n") {
            after.remove(0);
        }
        before.push_str(&after);
        out = before;
    }
    (out, cnt)
}

pub fn get_excluded_spans(
    body_text: &str,
    excluded_details_keywords: &[&str],
    exclude_js_includes: bool,
) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    if exclude_js_includes {
        for inc in seeker::parse_js_includes(body_text, false, None, None, false, true).unwrap_or_default() {
            spans.push((inc.start, inc.end));
        }
    }
    if !excluded_details_keywords.is_empty() {
        for blk in details_common::parse_details(body_text, None, true, false, true, true).unwrap_or_default() {
            if excluded_details_keywords.iter().any(|kw| blk.title.contains(kw)) {
                spans.push((blk.start, blk.end));
            }
        }
    }
    merge_spans(spans)
}

fn blank_preserving_newlines(seg: &str) -> String {
    seg.chars()
        .map(|c| if c == '\r' || c == '\n' { c } else { ' ' })
        .collect()
}

pub fn mask_excluded_regions(
    text: &str,
    excluded_details_keywords: &[&str],
    exclude_js_includes: bool,
    mask_frontmatter: bool,
) -> String {
    let (fm, body) = split_frontmatter_verbatim(text);
    let fm_out = if mask_frontmatter {
        blank_preserving_newlines(&fm)
    } else {
        fm
    };
    let spans = get_excluded_spans(&body, excluded_details_keywords, exclude_js_includes);
    if spans.is_empty() {
        return format!("{fm_out}{body}");
    }
    let map = CharMap::new(&body);
    let mut out = String::with_capacity(text.len());
    out.push_str(&fm_out);
    let mut cur = 0usize;
    for (s, e) in spans {
        if s > cur {
            out.push_str(&slice_chars(&body, &map, cur, s));
        }
        out.push_str(&blank_preserving_newlines(&slice_chars(&body, &map, s, e)));
        cur = e;
    }
    let total = map.char_len();
    if cur < total {
        out.push_str(&slice_chars(&body, &map, cur, total));
    }
    out
}

pub fn transform_unmasked_markdown<F: FnMut(&str) -> String>(
    text: &str,
    mut transform_fn: F,
    excluded_details_keywords: &[&str],
    exclude_js_includes: bool,
) -> String {
    let (fm, body) = split_frontmatter_verbatim(text);
    let spans = get_excluded_spans(&body, excluded_details_keywords, exclude_js_includes);
    if spans.is_empty() {
        return format!("{fm}{}", transform_fn(&body));
    }
    let map = CharMap::new(&body);
    let mut out = String::with_capacity(text.len());
    out.push_str(&fm);
    let mut cur = 0usize;
    for (s, e) in spans {
        if s > cur {
            out.push_str(&transform_fn(&slice_chars(&body, &map, cur, s)));
        }
        out.push_str(&slice_chars(&body, &map, s, e));
        cur = e;
    }
    let total = map.char_len();
    if cur < total {
        out.push_str(&transform_fn(&slice_chars(&body, &map, cur, total)));
    }
    out
}

pub fn is_likely_valid_anunasika(word: &str) -> bool {
    let stripped = Regex::new(r"[\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}\u{093d}]+")
        .unwrap()
        .replace_all(word, "");
    let stripped = Regex::new(r"[\u{0951}\u{0952}\u{1cdc}\u{1cd3}\u{1cd9}\u{094d}\u{093d}]+$")
        .unwrap()
        .replace_all(&stripped, "");
    !stripped.is_empty() && stripped.contains('ँ') && re_valid_anunasika().is_match(&stripped)
}

pub fn scan_accent_and_sandhi_issues(
    text: &str,
    file_path: &str,
    excluded_details_keywords: &[&str],
    max_findings_per_kind: Option<usize>,
) -> FileAccentSummary {
    let masked = mask_excluded_regions(text, excluded_details_keywords, true, true);
    let mut sum = FileAccentSummary {
        file_path: file_path.to_string(),
        mangled_count: 0,
        suspect_candrabindu_count: 0,
        dependent_count: 0,
        comma_padapatha_count: 0,
        findings: Vec::new(),
    };
    let ws_re = Regex::new(r"\s+").unwrap();
    for (idx, line) in masked.lines().enumerate() {
        let line_no = idx + 1;
        if line.trim().is_empty() || line.trim_start().starts_with("<!--") {
            continue;
        }
        for pat in mangled_patterns() {
            if let Ok(Some(m)) = pat.find(line) {
                sum.mangled_count += 1;
                if max_findings_per_kind.map(|k| sum.mangled_count <= k).unwrap_or(true) {
                    sum.findings.push(AccentScanFinding {
                        file_path: file_path.to_string(),
                        line_no,
                        kind: "mangled".to_string(),
                        snippet: ws_re.replace_all(m.as_str(), " ").trim().to_string(),
                        line: line.trim().to_string(),
                    });
                }
                break;
            }
        }
        for m in re_candrabindu_inline().find_iter(line) {
            let tok = m.as_str();
            if !is_likely_valid_anunasika(tok) {
                sum.suspect_candrabindu_count += 1;
                if max_findings_per_kind
                    .map(|k| sum.suspect_candrabindu_count <= k)
                    .unwrap_or(true)
                {
                    sum.findings.push(AccentScanFinding {
                        file_path: file_path.to_string(),
                        line_no,
                        kind: "suspect_candrabindu".to_string(),
                        snippet: ws_re.replace_all(tok, " ").trim().to_string(),
                        line: line.trim().to_string(),
                    });
                }
                break;
            }
        }
        if let Some(m) = re_dependent_accent().find(line) {
            sum.dependent_count += 1;
            if max_findings_per_kind.map(|k| sum.dependent_count <= k).unwrap_or(true) {
                sum.findings.push(AccentScanFinding {
                    file_path: file_path.to_string(),
                    line_no,
                    kind: "dependent".to_string(),
                    snippet: m.as_str().to_string(),
                    line: line.trim().to_string(),
                });
            }
        }
        if let Some(m) = re_comma_padapatha().find(line) {
            sum.comma_padapatha_count += 1;
            if max_findings_per_kind
                .map(|k| sum.comma_padapatha_count <= k)
                .unwrap_or(true)
            {
                sum.findings.push(AccentScanFinding {
                    file_path: file_path.to_string(),
                    line_no,
                    kind: "comma_padapatha".to_string(),
                    snippet: ws_re.replace_all(m.as_str(), " ").trim().to_string(),
                    line: line.trim().to_string(),
                });
            }
        }
    }
    sum
}

pub fn convert_unmasked_to_us_accents(
    text: &str,
    pauses: &str,
    preserve_existing_us: bool,
    skip_pattern: &str,
    excluded_details_keywords: &[&str],
) -> String {
    transform_unmasked_markdown(
        text,
        |chunk| {
            let need_prefix = chunk.starts_with("+++") || chunk.starts_with("---");
            let work = if need_prefix {
                format!("\n{chunk}")
            } else {
                chunk.to_string()
            };
            let converted = to_us_accents_markdown(&work, pauses, preserve_existing_us, skip_pattern);
            if need_prefix {
                converted.strip_prefix('\n').unwrap_or(&converted).to_string()
            } else {
                converted
            }
        },
        excluded_details_keywords,
        true,
    )
}

pub fn filter_sarva_prastuti_tree(
    roots: &[PathBuf],
    hugo_base_dir: &str,
    details_pattern: &str,
    url_substring: &str,
    exclude_path_substrings: &[&str],
    exclude_file_suffixes: &[&str],
    prefill: bool,
    refresh_host_dirs: &[PathBuf],
    dry_run: bool,
) -> Result<IncludeFilterReport, String> {
    let mut md_files = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        for ent in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_str().unwrap_or("");
                name != ".git" && !exclude_path_substrings.iter().any(|ex| name.contains(ex))
            })
            .filter_map(|e| e.ok())
        {
            if !ent.file_type().is_file() {
                continue;
            }
            let p = ent.path();
            let s = p.to_string_lossy();
            if !s.ends_with(".md")
                || exclude_path_substrings.iter().any(|ex| s.contains(ex))
                || exclude_file_suffixes.iter().any(|sfx| s.ends_with(sfx))
            {
                continue;
            }
            let rp = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            if seen.insert(rp) {
                md_files.push(p.to_path_buf());
            }
        }
    }
    md_files.sort();
    let mut modified_files = Vec::new();
    let mut total_includes = 0usize;
    let mut invariant_failures = Vec::new();

    for path in &md_files {
        let orig = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let (mut updated, selected_urls, cnt) = filter_narrowable_includes(
            &orig,
            details_pattern,
            url_substring,
            Some(path),
            hugo_base_dir,
            false,
        );
        if cnt == 0 {
            continue;
        }
        if prefill && !selected_urls.is_empty() {
            let pat = format!(
                "^(?:{})$",
                selected_urls
                    .iter()
                    .map(|u| regex::escape(u))
                    .collect::<Vec<_>>()
                    .join("|")
            );
            let flt = transformer::UrlFilter::Pattern(&pat);
            let (pref, _) = transformer::surgical_prefill_content(
                &updated,
                &path.to_string_lossy(),
                Some(&flt),
                hugo_base_dir,
                true,
                false,
                true,
            )
            .map_err(|e| e.to_string())?;
            updated = pref;
        }
        let inv = verify_document_invariants(&orig, &updated, &path.to_string_lossy(), true, true);
        if !inv.ok() {
            invariant_failures.push(inv);
            continue;
        }
        modified_files.push(path.to_string_lossy().into_owned());
        total_includes += cnt;
        if !dry_run {
            fs::write(path, updated).map_err(|e| e.to_string())?;
        }
    }

    let mut hosts_refreshed = Vec::new();
    if !modified_files.is_empty() && !refresh_host_dirs.is_empty() && !dry_run {
        let r_strs: Vec<String> = refresh_host_dirs
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let touched = transformer::surgical_prefill_transitive(
            &r_strs,
            &modified_files,
            hugo_base_dir,
            exclude_path_substrings,
            true,
            false,
            true,
            6,
            false,
        )
        .map_err(|e| e.to_string())?;
        hosts_refreshed = touched.into_iter().collect();
        hosts_refreshed.sort();
    }

    Ok(IncludeFilterReport {
        files_scanned: md_files.len(),
        files_modified: modified_files,
        includes_updated: total_includes,
        hosts_refreshed,
        invariant_failures,
    })
}

pub fn convert_file_unmasked_to_us(text: &str) -> String {
    convert_unmasked_to_us_accents(
        text,
        DEFAULT_US_PAUSES,
        true,
        DEFAULT_SKIP_PATTERN,
        DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_tiikaa_and_mask_details() {
        let md = "+++\ntitle=\"t\"\n+++\nअ॒ग्निः\n\n<details><summary>मूलम्</summary>\n\nअ॒ग्निः\n</details>\n\n\
                  <div class=\"js_include collapsed\" url=\"/vedAH/x/sarvASh_TIkAH/01.md\"><div>x</div></div>\n";
        let (stripped, n) = strip_tiikaa_includes_in_text(
            md,
            DEFAULT_SARVASH_TIKAH_URL_SUBSTR,
            DEFAULT_EXCLUDE_TIKAH_URL_SUBSTRINGS,
            true,
        );
        assert_eq!(n, 1);
        assert!(verify_document_invariants(md, &stripped, "t.md", true, true).ok());

        let sum = scan_accent_and_sandhi_issues(&stripped, "t.md", DEFAULT_EXCLUDED_DETAILS_KEYWORDS, None);
        assert_eq!(sum.dependent_count, 1);
    }
}
