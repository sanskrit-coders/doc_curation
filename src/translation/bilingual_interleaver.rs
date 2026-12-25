//! Interleave pre-paired bilingual `(translit, translat)` streams (e.g. extracted
//! from dual-layer PDFs or JSON manifests) into Sanskrit Markdown files as
//! `विश्वास-प्रस्तुतिः` + `सर्वाष् टीकाः` (`<translation_title>` + `मूलम्`) clusters,
//! preserving `js_include` blocks, top-level `<details>`, headings, and near-use footnotes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use fancy_regex::Regex as FRegex;
use indexmap::IndexMap;
use regex::Regex;
use sanscript::{transliterate, Scheme};
use serde::{Deserialize, Serialize};

use crate::llm::proofreader::block_splitter::{
    group_sense_unit_blocks, split_into_danda_segments,
};
use crate::llm::proofreader::translation_aligner::align_cores_to_formatted_translation;
use crate::sanskrit::hyphenator::mixed::hyphenate_sanskrit_span;
use md_curation::content_processor::details::common::{
    get_js_include_spans, get_top_level_detail_spans,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BilingualPair {
    pub translit: String,
    pub translat: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BilingualSection {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub source: String,
    pub pairs: Vec<BilingualPair>,
    #[serde(default)]
    pub page: usize,
}

#[derive(Debug, Clone)]
pub struct InterleaveConfig {
    pub translation_title: String,
    pub hyphenate_vp: bool,
}

impl Default for InterleaveConfig {
    fn default() -> Self {
        Self {
            translation_title: "English".to_string(),
            hyphenate_vp: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InterleaveReport {
    pub files_processed: usize,
    pub text_units_total: usize,
    pub text_units_translated: usize,
    pub js_includes_total: usize,
    pub js_includes_translated: usize,
    pub unbalanced_details_files: Vec<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub enum DocItem {
    Heading(String),
    Hr(String),
    Trailer(String),
    RawDetail(String),
    JsInclude {
        raw: String,
        inner_text: String,
        aligned_en: String,
    },
    TextUnit {
        text: String,
        aligned_en: String,
        group_id: Option<usize>,
    },
}

fn fm_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?sm)\A(?:\+\+\+.*?^\+\+\+|---.*?^---)[ \t]*\n?").unwrap())
}

fn fn_ref_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\^([^\]]+)\]").unwrap())
}

fn fn_def_start_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\[\^([^\]]+)\]:(.*)$").unwrap())
}

fn html_tag_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)<[^>]+>").unwrap())
}

fn anno_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\+\+\+\([^)]*\)\+\+\+").unwrap())
}

fn dual_bracket_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[([^\]|]*)\|([^\]]*)\]\]").unwrap())
}

fn short_bracket_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^\]\n]{1,30}\]\]").unwrap())
}

pub fn split_frontmatter(content: &str) -> (String, String) {
    if let Ok(Some(m)) = fm_re().find(content) {
        if m.start() == 0 {
            return (
                content[..m.end()].to_string(),
                content[m.end()..].to_string(),
            );
        }
    }
    (String::new(), content.to_string())
}

/// Extract footnote definitions (outside `js_include` blocks), including 4-space indented continuations.
pub fn extract_footnotes(body: &str) -> (String, IndexMap<String, String>) {
    let js_spans = get_js_include_spans(body);
    let mut in_js: Vec<(usize, usize)> = Vec::new();
    let char_to_byte: Vec<usize> = body
        .char_indices()
        .map(|(b, _)| b)
        .chain(std::iter::once(body.len()))
        .collect();
    for (cs, ce) in js_spans {
        in_js.push((char_to_byte[cs], char_to_byte[ce]));
    }
    let is_in_js = |byte_pos: usize| -> bool {
        in_js.iter().any(|&(s, e)| byte_pos >= s && byte_pos < e)
    };

    let mut footnotes: IndexMap<String, String> = IndexMap::new();
    let mut out_lines: Vec<String> = Vec::new();

    let lines: Vec<&str> = body.split('\n').collect();
    let mut line_starts: Vec<usize> = Vec::with_capacity(lines.len());
    let mut acc = 0usize;
    for ln in &lines {
        line_starts.push(acc);
        acc += ln.len() + 1;
    }

    let mut i = 0usize;
    while i < lines.len() {
        let ln = lines[i];
        let bpos = line_starts[i];
        if !is_in_js(bpos) {
            if let Some(caps) = fn_def_start_re().captures(ln.trim_end()) {
                let id = caps[1].to_string();
                let mut def_lines = vec![ln.trim_end().to_string()];
                let mut j = i + 1;
                while j < lines.len() && !is_in_js(line_starts[j]) {
                    let nxt = lines[j];
                    if nxt.starts_with("    ") || nxt.starts_with('\t') {
                        def_lines.push(nxt.trim_end().to_string());
                        j += 1;
                    } else if nxt.trim().is_empty() {
                        let mut k = j + 1;
                        while k < lines.len() && lines[k].trim().is_empty() {
                            k += 1;
                        }
                        if k < lines.len()
                            && !is_in_js(line_starts[k])
                            && (lines[k].starts_with("    ") || lines[k].starts_with('\t'))
                        {
                            while j < k {
                                def_lines.push(String::new());
                                j += 1;
                            }
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                while def_lines.last().map(|s| s.trim().is_empty()).unwrap_or(false) {
                    def_lines.pop();
                }
                footnotes.insert(id, def_lines.join("\n"));
                if !out_lines.last().map(|s| s.trim().is_empty()).unwrap_or(true) {
                    out_lines.push(String::new());
                }
                i = j;
                continue;
            }
        }
        out_lines.push(ln.to_string());
        i += 1;
    }

    (out_lines.join("\n"), footnotes)
}

fn strip_html_for_align(raw: &str) -> String {
    let no_sum = Regex::new(r"(?s)<summary>.*?</summary>")
        .unwrap()
        .replace_all(raw, " ");
    let no_tags = html_tag_re().replace_all(&no_sum, " ");
    no_tags.into_owned()
}

/// Normalize Devanagari or IAST Sanskrit into folded lowercase SLP1 letters for stream alignment.
pub fn norm_sanskrit_stream(input: &str) -> String {
    let mut s = strip_html_for_align(input);
    s = anno_re().replace_all(&s, " ").into_owned();
    s = fn_ref_re().replace_all(&s, " ").into_owned();
    s = dual_bracket_re().replace_all(&s, "$1").into_owned();
    s = short_bracket_re().replace_all(&s, " ").into_owned();
    s = s
        .chars()
        .filter(|&c| {
            !(('\u{0951}'..='\u{0954}').contains(&c)
                || ('\u{1cd0}'..='\u{1cff}').contains(&c)
                || ('\u{a8e0}'..='\u{a8ff}').contains(&c))
        })
        .collect();
    for leak in [
        "sarvāṣ ṭīkāḥ",
        "viśvāsa-prastutiḥ",
        "mūlam",
        "[[vedamantrādiḥ]]",
        "[[vedamantrāntaḥ]]",
    ] {
        s = s.replace(leak, " ");
    }

    let slp_from_deva = transliterate(&s, Scheme::Devanagari, Scheme::Slp1);
    let slp = transliterate(&slp_from_deva, Scheme::Iast, Scheme::Slp1);

    let mut out = String::with_capacity(slp.len());
    for ch in slp.chars() {
        let folded = match ch {
            'M' | 'N' | 'Y' | 'R' | 'n' | 'm' | '~' => 'n',
            'S' | 'z' | 's' => 's',
            'L' | 'l' => 'l',
            'q' | 'd' => 'd',
            'Q' | 'D' => 'D',
            'w' | 't' => 't',
            'W' | 'T' => 'T',
            c if c.is_ascii_alphabetic() => c.to_ascii_lowercase(),
            _ => continue,
        };
        out.push(folded);
    }
    out
}

fn is_heading_line(s: &str) -> bool {
    s.trim().starts_with('#')
}

fn is_hr_line(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && ((t.chars().all(|c| c == '-') && t.len() >= 3)
            || (t.chars().all(|c| c == '_') && t.len() >= 3)
            || (t.chars().all(|c| c == '*') && t.len() >= 3))
}

fn is_bare_iti(s: &str) -> bool {
    let clean: String = s
        .chars()
        .filter(|&c| {
            !c.is_whitespace()
                && c != '।'
                && c != '॥'
                && c != '>'
                && c != '\u{200c}'
                && c != '\u{200d}'
        })
        .collect();
    matches!(
        clean.as_str(),
        "इति" | "इति।" | "इति॥" | "इत्य्" | "इत्यादि"
    ) || (clean.starts_with("इति") && clean.chars().count() <= 8)
}

fn is_short_leadin(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && t.chars().count() <= 110
        && !t.contains('\n')
        && (t.ends_with('-') || t.ends_with('–') || t.ends_with('—') || t.ends_with(':'))
}

fn is_paren_citation(s: &str) -> bool {
    let t = s.trim().trim_start_matches('>').trim();
    t.starts_with('(') && t.ends_with(')') && t.chars().count() <= 90 && !t.contains('\n')
}

fn deva_char_count(s: &str) -> usize {
    s.chars()
        .filter(|&c| {
            ('\u{0904}'..='\u{0939}').contains(&c)
                || c == '\u{093d}'
                || ('\u{0958}'..='\u{0963}').contains(&c)
        })
        .count()
}

fn is_empty_or_zw_only(s: &str) -> bool {
    s.chars()
        .all(|c| c.is_whitespace() || c == '>' || c == '\u{200c}' || c == '\u{200d}')
}

/// Repair splits where `split_into_danda_segments` broke across `( ... )`, e.g. `जुहुयात् ॥ (` + `बो. गृ. सू. ४.५ )`.
pub fn repair_danda_segments(segs: Vec<String>) -> Vec<String> {
    let mut fixed: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < segs.len() {
        let mut cur = segs[i].clone();
        if cur.trim_end().ends_with('(') && i + 1 < segs.len() {
            let trimmed = cur.trim_end();
            let before_paren = trimmed[..trimmed.len() - 1].trim_end();
            if before_paren.ends_with('॥') || before_paren.ends_with('।') {
                fixed.push(before_paren.to_string());
                let mut rest_cur = format!("({}", segs[i + 1].trim_start());
                i += 1;
                while rest_cur.matches('(').count() > rest_cur.matches(')').count()
                    && i + 1 < segs.len()
                {
                    i += 1;
                    rest_cur.push(' ');
                    rest_cur.push_str(segs[i].trim());
                }
                fixed.push(rest_cur);
                i += 1;
                continue;
            }
        }
        while cur.matches('(').count() > cur.matches(')').count() && i + 1 < segs.len() {
            i += 1;
            cur.push(' ');
            cur.push_str(segs[i].trim());
        }
        fixed.push(cur);
        i += 1;
    }
    fixed
}

fn safe_split_and_group(text: &str) -> Vec<String> {
    let segs = repair_danda_segments(split_into_danda_segments(text));
    let grouped = group_sense_unit_blocks(&segs);
    let mut out: Vec<String> = Vec::new();
    let mut pending_prefix: Option<String> = None;
    for g in grouped {
        let gt = g.trim().to_string();
        if is_empty_or_zw_only(&gt) {
            continue;
        }
        if is_paren_citation(&gt) {
            pending_prefix = Some(match pending_prefix {
                Some(p) => format!("{p} {gt}"),
                None => gt,
            });
            continue;
        }
        let combined = match pending_prefix.take() {
            Some(p) => format!("{p}\n{gt}"),
            None => gt,
        };
        if is_bare_iti(&combined) && !out.is_empty() {
            let prev = out.last_mut().unwrap();
            prev.push_str("\n\n");
            prev.push_str(&combined);
            continue;
        }
        if deva_char_count(&combined) <= 20
            && !combined.contains('॥')
            && !out.is_empty()
            && !out.last().unwrap().contains('॥')
            && out.last().unwrap().chars().count() < 400
        {
            let prev = out.last_mut().unwrap();
            prev.push(' ');
            prev.push_str(&combined);
            continue;
        }
        out.push(combined);
    }
    if let Some(p) = pending_prefix {
        if let Some(prev) = out.last_mut() {
            prev.push_str("\n\n");
            prev.push_str(&p);
        } else {
            out.push(p);
        }
    }
    out
}

fn segment_text_chunk(chunk: &str) -> Vec<String> {
    let mut raw_paras: Vec<(bool, String)> = Vec::new();
    let para_sep = Regex::new(r"\n\s*\n").unwrap();
    for part in para_sep.split(chunk) {
        let trimmed = part.trim();
        if is_empty_or_zw_only(trimmed) {
            continue;
        }
        let has_quote = trimmed.lines().any(|l| l.trim_start().starts_with('>'));
        raw_paras.push((has_quote, trimmed.to_string()));
    }

    let mut merged_paras: Vec<(bool, String)> = Vec::new();
    let mut idx = 0usize;
    while idx < raw_paras.len() {
        let (is_q, ref txt) = raw_paras[idx];
        if !is_q
            && (is_short_leadin(txt) || is_paren_citation(txt))
            && idx + 1 < raw_paras.len()
            && raw_paras[idx + 1].0
        {
            let combined = format!("{}\n\n{}", txt, raw_paras[idx + 1].1);
            merged_paras.push((true, combined));
            idx += 2;
            continue;
        }
        merged_paras.push((is_q, txt.clone()));
        idx += 1;
    }

    let mut units: Vec<String> = Vec::new();
    for (is_q, ptxt) in merged_paras {
        if is_q {
            let mut lead_lines = Vec::new();
            let mut q_lines = Vec::new();
            let mut in_q = false;
            for ln in ptxt.lines() {
                if is_empty_or_zw_only(ln) && q_lines.is_empty() && lead_lines.is_empty() {
                    continue;
                }
                let s = ln.trim_start();
                if !in_q && !s.starts_with('>') {
                    if !is_empty_or_zw_only(s) {
                        lead_lines.push(ln.trim_end().to_string());
                    }
                } else {
                    in_q = true;
                    let stripped = if let Some(rest) = s.strip_prefix('>') {
                        rest.strip_prefix(' ').unwrap_or(rest).to_string()
                    } else {
                        ln.trim_end().to_string()
                    };
                    if !is_empty_or_zw_only(&stripped) {
                        q_lines.push(stripped);
                    }
                }
            }
            let q_body = q_lines.join("\n").trim().to_string();
            if q_body.is_empty() {
                if !lead_lines.is_empty() {
                    units.push(lead_lines.join("\n"));
                }
                continue;
            }
            let grouped = safe_split_and_group(&q_body);
            for (gi, g) in grouped.into_iter().enumerate() {
                let formatted_q: String = g
                    .lines()
                    .enumerate()
                    .map(|(li, l)| {
                        if li == 0 {
                            format!("> {l}")
                        } else {
                            l.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if gi == 0 && !lead_lines.is_empty() {
                    units.push(format!("{}\n\n{formatted_q}", lead_lines.join("\n")));
                } else {
                    units.push(formatted_q);
                }
            }
        } else {
            for g in safe_split_and_group(&ptxt) {
                units.push(g);
            }
        }
    }

    let mut final_units: Vec<String> = Vec::new();
    let mut pending_cit: Option<String> = None;
    for u in units {
        if is_paren_citation(&u) {
            pending_cit = Some(match pending_cit {
                Some(p) => format!("{p} {u}"),
                None => u,
            });
            continue;
        }
        let u2 = match pending_cit.take() {
            Some(p) => format!("{p}\n\n{u}"),
            None => u,
        };
        if is_bare_iti(&u2) && !final_units.is_empty() {
            let prev = final_units.last_mut().unwrap();
            prev.push_str("\n\n");
            prev.push_str(&u2);
        } else {
            final_units.push(u2);
        }
    }
    if let Some(p) = pending_cit {
        if let Some(prev) = final_units.last_mut() {
            prev.push_str("\n\n");
            prev.push_str(&p);
        } else {
            final_units.push(p);
        }
    }
    final_units
}

/// Parse a Markdown body (with footnotes already extracted) into atomic `DocItem`s.
pub fn parse_doc_items(body: &str) -> Vec<DocItem> {
    let js_spans = get_js_include_spans(body);
    let detail_spans = get_top_level_detail_spans(body, true);
    let char_to_byte: Vec<usize> = body
        .char_indices()
        .map(|(b, _)| b)
        .chain(std::iter::once(body.len()))
        .collect();

    let mut special: Vec<(usize, usize, u8)> = Vec::new();
    for (s, e) in js_spans {
        special.push((s, e, 1));
    }
    for (s, e) in detail_spans {
        special.push((s, e, 2));
    }
    special.sort_by_key(|x| x.0);

    let mut raw_parts: Vec<(u8, String)> = Vec::new();
    let mut cur_c = 0usize;
    for (cs, ce, kind) in special {
        if cs < cur_c {
            continue;
        }
        if cs > cur_c {
            raw_parts.push((0, body[char_to_byte[cur_c]..char_to_byte[cs]].to_string()));
        }
        raw_parts.push((kind, body[char_to_byte[cs]..char_to_byte[ce]].to_string()));
        cur_c = ce;
    }
    if cur_c < char_to_byte.len() - 1 {
        raw_parts.push((0, body[char_to_byte[cur_c]..].to_string()));
    }

    let mut items: Vec<DocItem> = Vec::new();
    for (kind, part) in raw_parts {
        if kind == 1 {
            let inner = strip_html_for_align(&part);
            items.push(DocItem::JsInclude {
                raw: part.trim().to_string(),
                inner_text: inner,
                aligned_en: String::new(),
            });
            continue;
        }
        if kind == 2 {
            items.push(DocItem::RawDetail(part.trim().to_string()));
            continue;
        }
        let mut buf: Vec<String> = Vec::new();
        let flush_buf = |buf: &mut Vec<String>, items: &mut Vec<DocItem>| {
            let txt = buf.join("\n");
            buf.clear();
            if is_empty_or_zw_only(&txt) {
                return;
            }
            for u in segment_text_chunk(&txt) {
                if is_empty_or_zw_only(&u) {
                    continue;
                }
                if deva_char_count(&u) == 0 && !u.contains("[[") && !u.contains("[^") {
                    items.push(DocItem::Trailer(u));
                } else {
                    items.push(DocItem::TextUnit {
                        text: u,
                        aligned_en: String::new(),
                        group_id: None,
                    });
                }
            }
        };
        for ln in part.lines() {
            if is_heading_line(ln) {
                flush_buf(&mut buf, &mut items);
                items.push(DocItem::Heading(ln.trim_end().to_string()));
            } else if is_hr_line(ln) {
                flush_buf(&mut buf, &mut items);
                items.push(DocItem::Hr(ln.trim().to_string()));
            } else {
                buf.push(ln.to_string());
            }
        }
        flush_buf(&mut buf, &mut items);
    }

    let mut cleaned: Vec<DocItem> = Vec::new();
    for it in items {
        if let DocItem::TextUnit { ref text, .. } = it {
            if is_bare_iti(text) {
                match cleaned.last_mut() {
                    Some(DocItem::TextUnit { text: prev_t, .. }) => {
                        prev_t.push_str("\n\n");
                        prev_t.push_str(text);
                        continue;
                    }
                    Some(DocItem::JsInclude { .. }) | Some(DocItem::Trailer(_)) => {
                        cleaned.push(DocItem::Trailer(text.clone()));
                        continue;
                    }
                    _ => {}
                }
            }
        }
        cleaned.push(it);
    }
    cleaned
}

fn is_trivial_pair(p: &BilingualPair) -> bool {
    let t1 = norm_sanskrit_stream(&p.translit);
    let t2_clean: String = p
        .translat
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    if t1.is_empty() || t2_clean.is_empty() {
        return true;
    }
    if matches!(
        t2_clean.as_str(),
        "iti" | "vedamantranta" | "vedamantrAdi" | "vedamantradih"
    ) {
        return true;
    }
    t1 == "iti" && t2_clean == "iti"
}

fn shared_4gram_count(a: &str, b: &str) -> usize {
    if a.len() < 4 || b.len() < 4 {
        return if !a.is_empty() && (b.contains(a) || a.contains(b)) {
            1
        } else {
            0
        };
    }
    let ab = a.as_bytes();
    let mut aset: HashSet<&[u8]> = HashSet::new();
    for i in 0..=ab.len() - 4 {
        aset.insert(&ab[i..i + 4]);
    }
    let bb = b.as_bytes();
    let mut hits = 0usize;
    for i in 0..=bb.len() - 4 {
        if aset.contains(&bb[i..i + 4]) {
            hits += 1;
        }
    }
    hits
}

/// Align `DocItem`s against an ordered slice of `BilingualPair`s using SLP1 monotone LIS anchors.
pub fn align_items_to_bilingual_pairs(items: &mut [DocItem], pairs: &[BilingualPair]) {
    let active_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| match it {
            DocItem::TextUnit { text, .. } if !is_bare_iti(text) && deva_char_count(text) >= 1 => {
                Some(i)
            }
            DocItem::JsInclude { .. } => Some(i),
            _ => None,
        })
        .collect();
    if active_indices.is_empty() || pairs.is_empty() {
        return;
    }

    let mut s_u = String::new();
    let mut u_norms: Vec<String> = Vec::with_capacity(active_indices.len());
    let mut u_intervals: Vec<(usize, usize)> = Vec::with_capacity(active_indices.len());
    for &idx in &active_indices {
        let start = s_u.len();
        let raw_skt = match &items[idx] {
            DocItem::TextUnit { text, .. } => text.as_str(),
            DocItem::JsInclude { inner_text, .. } => inner_text.as_str(),
            _ => "",
        };
        let n = norm_sanskrit_stream(raw_skt);
        s_u.push_str(&n);
        let end = s_u.len();
        u_norms.push(n);
        u_intervals.push((start, end));
    }

    let valid_pairs: Vec<&BilingualPair> = pairs.iter().filter(|p| !is_trivial_pair(p)).collect();
    if valid_pairs.is_empty() || s_u.is_empty() {
        return;
    }

    let mut s_p = String::new();
    let mut p_norms: Vec<String> = Vec::with_capacity(valid_pairs.len());
    let mut p_intervals: Vec<(usize, usize)> = Vec::with_capacity(valid_pairs.len());
    for p in &valid_pairs {
        let start = s_p.len();
        let n = norm_sanskrit_stream(&p.translit);
        s_p.push_str(&n);
        let end = s_p.len();
        p_norms.push(n);
        p_intervals.push((start, end));
    }
    if s_p.is_empty() {
        return;
    }

    let k = if s_u.len() > 80 { 6 } else { 4 };
    let su_bytes = s_u.as_bytes();
    let sp_bytes = s_p.as_bytes();
    let mut gram_pos: HashMap<&[u8], Vec<usize>> = HashMap::new();
    if su_bytes.len() >= k {
        for i in 0..=su_bytes.len() - k {
            gram_pos.entry(&su_bytes[i..i + k]).or_default().push(i);
        }
    }

    let mut anchors: Vec<(usize, usize)> = Vec::new();
    if sp_bytes.len() >= k {
        for j in 0..=sp_bytes.len() - k {
            if let Some(hits) = gram_pos.get(&sp_bytes[j..j + k]) {
                if hits.len() <= 5 {
                    for &u_pos in hits {
                        anchors.push((j, u_pos));
                    }
                }
            }
        }
    }

    anchors.sort_unstable();
    let mut lis_anchors: Vec<(usize, usize)> = Vec::new();
    if !anchors.is_empty() {
        let mut tails_val: Vec<usize> = Vec::new();
        let mut tails_idx: Vec<usize> = Vec::new();
        let mut prev_idx: Vec<Option<usize>> = vec![None; anchors.len()];
        for (i, &(pp, up)) in anchors.iter().enumerate() {
            let pos = tails_val.partition_point(|&v| v < up);
            if pos > 0 {
                let cand_prev = tails_idx[pos - 1];
                if anchors[cand_prev].0 == pp {
                    continue;
                }
                prev_idx[i] = Some(cand_prev);
            }
            if pos == tails_val.len() {
                tails_val.push(up);
                tails_idx.push(i);
            } else {
                tails_val[pos] = up;
                tails_idx[pos] = i;
            }
        }
        let mut cur = tails_idx.last().copied();
        while let Some(ci) = cur {
            lis_anchors.push(anchors[ci]);
            cur = prev_idx[ci];
        }
        lis_anchors.reverse();
    }

    let mut chain: Vec<(usize, usize)> = Vec::new();
    if lis_anchors.is_empty() {
        chain.push((0, 0));
        chain.push((s_p.len(), s_u.len()));
    } else {
        let (fp, fu) = lis_anchors[0];
        let start_u = fu.saturating_sub(fp);
        let start_p = fp.saturating_sub(fu);
        chain.push((start_p, start_u));
        for (pp, up) in lis_anchors {
            if pp > chain.last().unwrap().0 && up > chain.last().unwrap().1 {
                chain.push((pp, up));
            }
        }
        let (lp, lu) = *chain.last().unwrap();
        let rem_p = s_p.len() - lp;
        let rem_u = s_u.len() - lu;
        let adv = rem_p.min(rem_u);
        if adv > 0 {
            chain.push((lp + adv, lu + adv));
        }
    }

    let map_p_to_u = |p_pos: usize| -> Option<usize> {
        if chain.is_empty() {
            return None;
        }
        let (fp, fu) = chain[0];
        if p_pos < fp {
            if fu <= 30 {
                return Some(0);
            }
            return None;
        }
        let (lp, lu) = *chain.last().unwrap();
        if p_pos > lp {
            if s_u.len().saturating_sub(lu) <= 30 {
                return Some(s_u.len());
            }
            return None;
        }
        let idx = chain.partition_point(|&(pp, _)| pp <= p_pos);
        if idx == 0 {
            return Some(fu);
        }
        if idx >= chain.len() {
            return Some(lu);
        }
        let (p0, u0) = chain[idx - 1];
        let (p1, u1) = chain[idx];
        if p1 == p0 {
            return Some(u0);
        }
        Some(u0 + ((p_pos - p0) as u128 * (u1 - u0) as u128 / (p1 - p0) as u128) as usize)
    };

    let mut pair_to_items: Vec<Vec<usize>> = vec![Vec::new(); valid_pairs.len()];
    let mut item_to_pairs: Vec<Vec<usize>> = vec![Vec::new(); active_indices.len()];

    for (pm, &(ps, pe)) in p_intervals.iter().enumerate() {
        if pe <= ps {
            continue;
        }
        let Some(us) = map_p_to_u(ps).or_else(|| map_p_to_u((ps + pe) / 2)) else {
            continue;
        };
        let ue = map_p_to_u(pe).unwrap_or(us + (pe - ps)).max(us + 1);
        let mut best_a = None;
        let mut best_ov = 0usize;
        for (a, &(aus, aue)) in u_intervals.iter().enumerate() {
            if aue <= aus {
                continue;
            }
            let ov = ue.min(aue).saturating_sub(us.max(aus));
            if ov == 0 {
                continue;
            }
            let alen = aue - aus;
            let has_lex_hit = if u_norms[a].len() >= 10 && p_norms[pm].len() >= 10 {
                shared_4gram_count(&u_norms[a], &p_norms[pm]) >= 1
            } else {
                true
            };
            if has_lex_hit && (ov * 100 >= alen * 35 || ov * 100 >= (ue - us) * 50) {
                pair_to_items[pm].push(a);
                item_to_pairs[a].push(pm);
            }
            if has_lex_hit && ov > best_ov {
                best_ov = ov;
                best_a = Some(a);
            }
        }
        if pair_to_items[pm].is_empty() {
            if let Some(a) = best_a {
                pair_to_items[pm].push(a);
                item_to_pairs[a].push(pm);
            }
        }
    }

    let mut item_texts: Vec<Vec<String>> = vec![Vec::new(); active_indices.len()];
    let mut item_groups: Vec<Option<usize>> = vec![None; active_indices.len()];
    let mut handled_pairs: HashSet<usize> = HashSet::new();
    let mut next_group_id = 1usize;

    for (pm, assigned_items) in pair_to_items.iter().enumerate() {
        if assigned_items.len() > 1
            && assigned_items.iter().all(|&a| item_to_pairs[a].len() == 1)
        {
            let cores: Vec<String> = assigned_items
                .iter()
                .map(|&a| match &items[active_indices[a]] {
                    DocItem::TextUnit { text, .. } => text.clone(),
                    DocItem::JsInclude { inner_text, .. } => inner_text.clone(),
                    _ => String::new(),
                })
                .collect();
            let splits = align_cores_to_formatted_translation(&cores, &valid_pairs[pm].translat);
            if splits.iter().any(|s| s.trim().is_empty()) {
                let gid = next_group_id;
                next_group_id += 1;
                for &a in assigned_items {
                    item_groups[a] = Some(gid);
                }
            }
            for (&a, sp) in assigned_items.iter().zip(splits.into_iter()) {
                if !sp.trim().is_empty() {
                    item_texts[a].push(sp);
                }
            }
            handled_pairs.insert(pm);
        }
    }

    for (pm, assigned_items) in pair_to_items.iter().enumerate() {
        if handled_pairs.contains(&pm) || assigned_items.is_empty() {
            continue;
        }
        if assigned_items.len() == 1 {
            item_texts[assigned_items[0]].push(valid_pairs[pm].translat.clone());
        } else {
            let cores: Vec<String> = assigned_items
                .iter()
                .map(|&a| match &items[active_indices[a]] {
                    DocItem::TextUnit { text, .. } => text.clone(),
                    DocItem::JsInclude { inner_text, .. } => inner_text.clone(),
                    _ => String::new(),
                })
                .collect();
            let splits = align_cores_to_formatted_translation(&cores, &valid_pairs[pm].translat);
            for (&a, sp) in assigned_items.iter().zip(splits.into_iter()) {
                if !sp.trim().is_empty() {
                    item_texts[a].push(sp);
                }
            }
        }
    }

    for (a, &idx) in active_indices.iter().enumerate() {
        let joined = item_texts[a].join("\n\n").trim().to_string();
        match &mut items[idx] {
            DocItem::TextUnit {
                aligned_en,
                group_id,
                ..
            } => {
                *aligned_en = joined;
                *group_id = item_groups[a];
            }
            DocItem::JsInclude { aligned_en, .. } => *aligned_en = joined,
            _ => {}
        }
    }
}

fn hyphenate_preserving_line_breaks(text: &str) -> String {
    text.lines()
        .map(|ln| {
            let had_double_sp = ln.ends_with("  ");
            let trimmed_end = ln.trim_end();
            if trimmed_end.trim().is_empty() {
                return String::new();
            }
            let (prefix, core) = if let Some(rest) = trimmed_end.strip_prefix("> ") {
                ("> ", rest)
            } else if trimmed_end == ">" {
                (">", "")
            } else {
                ("", trimmed_end)
            };
            let hyph = if core.is_empty() {
                String::new()
            } else {
                hyphenate_sanskrit_span(core, None)
            };
            let mut out = format!("{prefix}{hyph}");
            if had_double_sp {
                out.push_str("  ");
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn clean_en_for_detail(s: &str) -> String {
    let h_re = Regex::new(r"^#{1,6}\s+(.*)$").unwrap();
    s.trim()
        .lines()
        .map(|ln| {
            let t = ln.trim();
            if let Some(caps) = h_re.captures(t) {
                format!("**{}**", caps[1].trim())
            } else {
                ln.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Render aligned `DocItem`s into `विश्वास-प्रस्तुतिः` + `सर्वाष् टीकाः` clusters.
pub fn render_interleaved_markdown(
    frontmatter: &str,
    items: &[DocItem],
    footnotes: &IndexMap<String, String>,
    cfg: &InterleaveConfig,
) -> String {
    let mut out = String::new();
    out.push_str(frontmatter);
    if !frontmatter.is_empty() && !frontmatter.ends_with('\n') {
        out.push('\n');
    }

    let mut emitted_fns: HashSet<String> = HashSet::new();

    let mut merged_items: Vec<DocItem> = Vec::new();
    for it in items {
        if let DocItem::TextUnit {
            text,
            aligned_en,
            group_id,
        } = it
        {
            if let Some(gid) = group_id {
                if let Some(DocItem::TextUnit {
                    text: prev_t,
                    aligned_en: prev_en,
                    group_id: Some(prev_gid),
                }) = merged_items.last_mut()
                {
                    if prev_gid == gid {
                        prev_t.push_str("\n\n");
                        prev_t.push_str(text);
                        if !aligned_en.is_empty() {
                            if !prev_en.is_empty() {
                                prev_en.push(' ');
                            }
                            prev_en.push_str(aligned_en);
                        }
                        continue;
                    }
                }
            }
            if aligned_en.is_empty() {
                if let Some(DocItem::TextUnit {
                    text: prev_t,
                    aligned_en: prev_en,
                    ..
                }) = merged_items.last_mut()
                {
                    if !prev_en.is_empty() && prev_t.len() < 300 && text.len() < 200 {
                        prev_t.push_str("\n\n");
                        prev_t.push_str(text);
                        continue;
                    }
                }
            }
        }
        merged_items.push(it.clone());
    }

    for (idx, it) in merged_items.iter().enumerate() {
        if idx > 0 {
            out.push_str("\n\n");
        }
        match it {
            DocItem::Heading(h) => out.push_str(h),
            DocItem::Hr(hr) => out.push_str(hr),
            DocItem::Trailer(t) => out.push_str(t),
            DocItem::RawDetail(raw) => out.push_str(raw),
            DocItem::JsInclude {
                raw, aligned_en, ..
            } => {
                out.push_str(raw);
                if !aligned_en.trim().is_empty() {
                    out.push_str("\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n<details><summary>");
                    out.push_str(&cfg.translation_title);
                    out.push_str("</summary>\n\n");
                    out.push_str(&clean_en_for_detail(aligned_en));
                    out.push_str("\n</details>\n</details>");
                }
            }
            DocItem::TextUnit {
                text, aligned_en, ..
            } => {
                let mut vp = if cfg.hyphenate_vp {
                    hyphenate_preserving_line_breaks(text)
                } else {
                    text.to_string()
                };
                let mut fn_defs_here = Vec::new();
                for cap in fn_ref_re().captures_iter(text) {
                    let fid = cap[1].to_string();
                    if !emitted_fns.contains(&fid) {
                        if let Some(fdef) = footnotes.get(&fid) {
                            fn_defs_here.push(fdef.clone());
                            emitted_fns.insert(fid);
                        }
                    }
                }
                if !fn_defs_here.is_empty() {
                    vp.push_str("\n\n");
                    vp.push_str(&fn_defs_here.join("\n\n"));
                }

                out.push_str("<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n");
                out.push_str(vp.trim());
                out.push_str("\n</details>\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n");
                if !aligned_en.trim().is_empty() {
                    out.push_str("<details><summary>");
                    out.push_str(&cfg.translation_title);
                    out.push_str("</summary>\n\n");
                    out.push_str(&clean_en_for_detail(aligned_en));
                    out.push_str("\n</details>\n\n");
                }
                out.push_str("<details><summary>मूलम्</summary>\n\n");
                out.push_str(text.trim());
                out.push_str("\n</details>\n</details>");
            }
        }
    }

    let leftover: Vec<String> = footnotes
        .iter()
        .filter(|(k, _)| !emitted_fns.contains(*k))
        .map(|(_, v)| v.clone())
        .collect();
    if !leftover.is_empty() {
        out.push_str("\n\n<details><summary>विश्वास-टिप्पनी</summary>\n\n");
        out.push_str(&leftover.join("\n\n"));
        out.push_str("\n</details>");
    }

    out.push('\n');
    out
}

/// Interleave a single Markdown file against a slice of `BilingualPair`s.
pub fn interleave_bilingual_markdown(
    content: &str,
    pairs: &[BilingualPair],
    cfg: &InterleaveConfig,
) -> String {
    let (fm, rest) = split_frontmatter(content);
    let (body_no_fn, fns) = extract_footnotes(&rest);
    let mut items = parse_doc_items(&body_no_fn);
    align_items_to_bilingual_pairs(&mut items, pairs);
    render_interleaved_markdown(&fm, &items, &fns, cfg)
}

fn collect_ordered_md_files(target_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = walkdir::WalkDir::new(target_dir)
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let is_md = p.extension().and_then(|s| s.to_str()) == Some("md");
            let in_zero = p
                .components()
                .any(|c| c.as_os_str().to_str() == Some("0"));
            is_md && fname != "_index.md" && !in_zero
        })
        .collect();
    files.sort();
    Ok(files)
}

/// Interleave a JSON array of `BilingualSection`s into a directory of Markdown files.
/// Sections whose `source` contains `idx <N>` (and are unique) map directly to 1-based file `<N>`,
/// while unindexed runs (e.g. `OCR pp. ...` + `(tail)`) align as a contiguous stream across the gap.
pub fn interleave_bilingual_json_into_dir(
    json_path: &Path,
    target_dir: &Path,
    cfg: &InterleaveConfig,
    dry_run: bool,
) -> Result<InterleaveReport, String> {
    let raw_json = fs::read_to_string(json_path).map_err(|e| e.to_string())?;
    let sections: Vec<BilingualSection> =
        serde_json::from_str(&raw_json).map_err(|e| e.to_string())?;
    let files = collect_ordered_md_files(target_dir)?;
    if files.is_empty() {
        return Err(format!("No markdown files found under {}", target_dir.display()));
    }

    let idx_re = Regex::new(r"idx\s+(\d+)").unwrap();
    let mut by_idx: BTreeMap<usize, Vec<BilingualPair>> = BTreeMap::new();
    let mut stream_pairs: Vec<BilingualPair> = Vec::new();
    let mut has_indexed = false;

    for sec in &sections {
        if let Some(cap) = idx_re.captures(&sec.source) {
            if !sec.source.contains("(tail)") {
                let idx: usize = cap[1].parse::<usize>().unwrap_or(0);
                if idx >= 1 && idx <= files.len() {
                    by_idx.insert(idx, sec.pairs.clone());
                    has_indexed = true;
                    continue;
                }
            }
        }
        stream_pairs.extend(sec.pairs.clone());
    }

    let mut parsed_files: Vec<(PathBuf, String, IndexMap<String, String>, Vec<DocItem>)> =
        Vec::with_capacity(files.len());
    for p in &files {
        let content = fs::read_to_string(p).map_err(|e| e.to_string())?;
        let (fm, rest) = split_frontmatter(&content);
        let (body_no_fn, fns) = extract_footnotes(&rest);
        let items = parse_doc_items(&body_no_fn);
        parsed_files.push((p.clone(), fm, fns, items));
    }

    if has_indexed {
        let mut unindexed_idxs: Vec<usize> = Vec::new();
        for idx in 1..=files.len() {
            if let Some(pairs) = by_idx.get(&idx) {
                align_items_to_bilingual_pairs(&mut parsed_files[idx - 1].3, pairs);
            } else {
                unindexed_idxs.push(idx);
            }
        }
        if !unindexed_idxs.is_empty() && !stream_pairs.is_empty() {
            let mut combined: Vec<DocItem> = Vec::new();
            let mut slice_lens: Vec<usize> = Vec::new();
            for &idx in &unindexed_idxs {
                let len = parsed_files[idx - 1].3.len();
                slice_lens.push(len);
                combined.extend(parsed_files[idx - 1].3.clone());
            }
            align_items_to_bilingual_pairs(&mut combined, &stream_pairs);
            let mut offset = 0usize;
            for (k, &idx) in unindexed_idxs.iter().enumerate() {
                let len = slice_lens[k];
                parsed_files[idx - 1].3 = combined[offset..offset + len].to_vec();
                offset += len;
            }
        }
    } else {
        let mut combined: Vec<DocItem> = Vec::new();
        let mut slice_lens: Vec<usize> = Vec::new();
        for (_, _, _, items) in &parsed_files {
            slice_lens.push(items.len());
            combined.extend(items.clone());
        }
        align_items_to_bilingual_pairs(&mut combined, &stream_pairs);
        let mut offset = 0usize;
        for (k, (_, _, _, items)) in parsed_files.iter_mut().enumerate() {
            let len = slice_lens[k];
            *items = combined[offset..offset + len].to_vec();
            offset += len;
        }
    }

    let mut text_units_total = 0usize;
    let mut text_units_translated = 0usize;
    let mut js_includes_total = 0usize;
    let mut js_includes_translated = 0usize;
    let mut unbalanced = Vec::new();

    for (path, fm, fns, items) in &parsed_files {
        let rendered = render_interleaved_markdown(fm, items, fns, cfg);
        if rendered.matches("<details").count() != rendered.matches("</details>").count() {
            unbalanced.push(path.display().to_string());
        }
        for it in items {
            match it {
                DocItem::TextUnit { aligned_en, .. } => {
                    text_units_total += 1;
                    if !aligned_en.trim().is_empty() {
                        text_units_translated += 1;
                    }
                }
                DocItem::JsInclude { aligned_en, .. } => {
                    js_includes_total += 1;
                    if !aligned_en.trim().is_empty() {
                        js_includes_translated += 1;
                    }
                }
                _ => {}
            }
        }
        if !dry_run {
            fs::write(path, &rendered).map_err(|e| e.to_string())?;
        }
    }

    Ok(InterleaveReport {
        files_processed: files.len(),
        text_units_total,
        text_units_translated,
        js_includes_total,
        js_includes_translated,
        unbalanced_details_files: unbalanced,
        dry_run,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repair_danda_segments_parenthesized_citation() {
        let segs = vec![
            "अथ प्रायश्चित्ताहुतीः प्रधानादौ जुहुयात् ॥ (".to_string(),
            "बो. गृ. सू. ४.५ )".to_string(),
            "प्रवृत्ते कर्मणि जुहुयात् ॥".to_string(),
        ];
        let rep = repair_danda_segments(segs);
        assert_eq!(rep.len(), 3);
        assert_eq!(rep[0], "अथ प्रायश्चित्ताहुतीः प्रधानादौ जुहुयात् ॥");
        assert_eq!(rep[1], "(बो. गृ. सू. ४.५ )");
    }

    #[test]
    fn test_boundary_safe_anchor_does_not_shift_missing_head() {
        let md = "+++\ntitle = \"test\"\n+++\nअथ सन्ध्योपासनविधिः\n\nबोधायनधर्मसूत्रे-\n\n> अथातः सन्ध्योपासनविधिं व्याख्यास्यामः ।\n";
        let pairs = vec![BilingualPair {
            translit: "bodhāyanadharmasūtre— athātaḥ sandhyopāsanavidhiṃ vyākhyāsyāmaḥ |".to_string(),
            translat: "In the Bodhāyanadharmasūtra: Now we shall explain sandhyopāsana.".to_string(),
        }];
        let cfg = InterleaveConfig {
            translation_title: "English".to_string(),
            hyphenate_vp: false,
        };
        let out = interleave_bilingual_markdown(md, &pairs, &cfg);
        // The first block (अथ सन्ध्योपासनविधिः) must NOT steal the translation of बोधायनधर्मसूत्रे-
        let first_sarva = out.split("<details><summary>सर्वाष् टीकाः</summary>").nth(1).unwrap();
        let first_block = first_sarva.split("</details>\n</details>").next().unwrap();
        assert!(!first_block.contains("Bodhāyanadharmasūtra"), "first block stole second translation: {out}");
        assert!(out.contains("In the Bodhāyanadharmasūtra"), "second block missing translation: {out}");
    }

    #[test]
    fn test_preserves_js_include_raw_detail_footnotes_and_sanitizes_headings() {
        let md = "+++\ntitle = \"test\"\n+++\nअथ प्रयोगः[^१] ।\n\n[^१]:\n    प्रयोगटिप्पणी ।\n\n<div class=\"js_include\" url=\"/foo.md\">\n<details open><summary><h5>mantra</h5></summary>\nअग्निमीळे पुरोहितम्\n</details>\n</div>\n\n<details><summary>विस्तारः</summary>\n\n> श्लोकः ॥\n</details>\n";
        let pairs = vec![
            BilingualPair {
                translit: "atha prayogaḥ |".to_string(),
                translat: "###### Heading\nNow the procedure.".to_string(),
            },
            BilingualPair {
                translit: "agnimīḷe purohitam".to_string(),
                translat: "I praise Agni, the domestic priest.".to_string(),
            },
        ];
        let cfg = InterleaveConfig {
            translation_title: "English (test)".to_string(),
            hyphenate_vp: false,
        };
        let out = interleave_bilingual_markdown(md, &pairs, &cfg);
        assert_eq!(out.matches("<details").count(), out.matches("</details>").count());
        assert_eq!(out.matches("<div").count(), out.matches("</div>").count());
        assert!(out.contains("**Heading**"));
        assert!(!out.contains("###### Heading"));
        assert!(out.contains("[^१]:\n    प्रयोगटिप्पणी ।"));
        assert!(out.contains("<details><summary>विस्तारः</summary>"));
        assert!(out.contains("I praise Agni, the domestic priest."));
    }
}
