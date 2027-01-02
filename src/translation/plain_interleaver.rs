//! End-to-end Rust pipeline for converting Sanskrit Markdown into sense-unit
//! `विश्वास-प्रस्तुतिः` + `मूलम्` clusters (`text-to-blocks`), cleaning and
//! aligning a plain translation stream via local monotonic bilingual DP
//! (whole-file or chapter-by-chapter), binding footnotes near use, and wrapping
//! post-presentation cluster blocks in `सर्वाष् टीकाः`.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde::Serialize;

use crate::llm::proofreader::block_splitter::{
    group_sense_unit_blocks, split_into_danda_segments,
};
use crate::llm::proofreader::translation_aligner::align_cores_to_formatted_translation;
use crate::llm::translation_matcher::{canon_text, footnote_defs_from_text, split_header_rest};
use crate::sanskrit::hyphenator::hyphene;
use md_curation::charmap::CharMap;
use md_curation::content_processor::commentary::helper::{
    wrap_commentaries_in_details, WrapOptions,
};
use md_curation::content_processor::details::common::{
    check_details_balanced, get_js_include_spans, get_top_level_detail_spans, parse_details,
    slice_chars,
};
use md_curation::content_processor::footnote::helper::define_footnotes_near_use;

#[derive(Debug, Clone)]
pub struct TextToBlocksConfig {
    pub start_marker: Option<String>,
    pub hyphenate_vp: bool,
    pub resolve_vp_flags: bool,
    pub wrap_sarvash_tikah: bool,
}

impl Default for TextToBlocksConfig {
    fn default() -> Self {
        Self {
            start_marker: None,
            hyphenate_vp: true,
            resolve_vp_flags: true,
            wrap_sarvash_tikah: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlainInterleaveConfig {
    pub translation_title: String,
    pub translation_source_summary: Option<String>,
    pub start_marker: Option<String>,
    pub text_to_blocks: bool,
    pub hyphenate_vp: bool,
    pub resolve_vp_flags: bool,
    pub split_chapters: bool,
    pub chapter_regex: String,
    pub wrap_sarvash_tikah: bool,
}

impl Default for PlainInterleaveConfig {
    fn default() -> Self {
        Self {
            translation_title: "Translation".to_string(),
            translation_source_summary: None,
            start_marker: None,
            text_to_blocks: false,
            hyphenate_vp: true,
            resolve_vp_flags: true,
            split_chapters: false,
            chapter_regex: r"(?i)\b(?:SECTION|SCECTION|CHAPTER)[\s.\-_]+(?:[IVXLCDM]+|\d+)\b_*"
                .to_string(),
            wrap_sarvash_tikah: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlainInterleaveReport {
    pub target: String,
    pub translation: String,
    pub files_processed: usize,
    pub mula_blocks: usize,
    pub translation_blocks_inserted: usize,
    pub chapter_chunks_aligned: usize,
    pub footnotes_bound: usize,
    pub details_balanced: bool,
    pub dry_run: bool,
}

fn page_marker_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s*\[\[P\d+[a-zA-Z]?\]\]\s*").unwrap())
}

fn bracket_flag_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^\[\]]*\|([^\|\[\]]*)\]\]").unwrap())
}

fn devanagari_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u0900-\u097F]").unwrap())
}

fn danda_or_q_end_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[।॥?!]$").unwrap())
}

fn multi_ws_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[ \t]{2,}").unwrap())
}

/// Resolve `[[OLD|NEW]]` -> `NEW` and strip `[[P\d+]]` page markers for `विश्वास-प्रस्तुतिः`,
/// preserving intentional double-space line breaks.
pub fn resolve_vp_surface(text: &str) -> String {
    let mut t = page_marker_re().replace_all(text, " ").into_owned();
    // Apply twice in case of 1-level nested brackets after [[P...]] stripping
    for _ in 0..2 {
        t = bracket_flag_re().replace_all(&t, "$1").into_owned();
    }
    let mut out_lines = Vec::new();
    for ln in t.lines() {
        let soft = ln.ends_with("  ");
        let cleaned = multi_ws_re().replace_all(ln.trim(), " ").into_owned();
        if cleaned.is_empty() {
            out_lines.push(String::new());
        } else if soft {
            out_lines.push(format!("{cleaned}  "));
        } else {
            out_lines.push(cleaned);
        }
    }
    out_lines.join("\n").trim().to_string()
}

/// Merge standalone `[[P\d+]]` page markers into adjacent text and keep `>` blockquotes
/// attached to their introducing frames across blank lines.
fn join_sanskrit_chunks(raw: &str) -> Vec<(bool, String)> {
    // Returns Vec<(is_raw_passthrough, text)>
    let mut items: Vec<(bool, String)> = Vec::new();
    let mut buf: Vec<String> = Vec::new();
    let lines: Vec<&str> = raw.lines().collect();
    let n = lines.len();
    let mut i = 0usize;

    let flush = |buf: &mut Vec<String>, items: &mut Vec<(bool, String)>| {
        if buf.is_empty() {
            return;
        }
        let joined = buf.join("\n").trim().to_string();
        buf.clear();
        if joined.is_empty() {
            return;
        }
        if !devanagari_re().is_match(&joined) {
            items.push((true, joined));
        } else {
            items.push((false, joined));
        }
    };

    let page_only_re = Regex::new(r"^\[\[P\d+[a-zA-Z]?\]\]$").unwrap();
    let stray_digit_re = Regex::new(r"^(?:[0-9०-९]{1,2}|\([०-९0-9]+\))$").unwrap();

    while i < n {
        let ln = lines[i];
        let s = ln.trim();
        if s.is_empty() {
            if !buf.is_empty() {
                let last_ne = buf
                    .iter()
                    .rev()
                    .map(|x| x.trim())
                    .find(|x| !x.is_empty())
                    .unwrap_or("");
                let last_res = resolve_vp_surface(last_ne);
                let mut j = i + 1;
                while j < n && lines[j].trim().is_empty() {
                    j += 1;
                }
                if j < n {
                    let nxt = lines[j].trim();
                    if nxt.starts_with('>')
                        || page_only_re.is_match(nxt)
                        || last_res.is_empty()
                        || (!danda_or_q_end_re().is_match(&last_res)
                            && !nxt.starts_with('#')
                            && !nxt.starts_with('<')
                            && !nxt.starts_with("---"))
                    {
                        if nxt.starts_with('>') {
                            buf.push(String::new());
                        }
                        i += 1;
                        continue;
                    }
                }
                flush(&mut buf, &mut items);
            }
            i += 1;
            continue;
        }
        if s.starts_with('#') || s == "---" || s == "***" {
            flush(&mut buf, &mut items);
            items.push((true, ln.trim_end().to_string()));
            i += 1;
            continue;
        }
        if stray_digit_re.is_match(s) && buf.is_empty() {
            // Standalone page/ornament digit between paragraphs
            i += 1;
            continue;
        }
        if page_only_re.is_match(s) {
            if let Some(last) = buf.last_mut() {
                *last = format!("{} {}", last.trim_end(), s);
            } else {
                buf.push(s.to_string());
            }
            i += 1;
            continue;
        }
        buf.push(ln.trim_end().to_string());
        i += 1;
    }
    flush(&mut buf, &mut items);
    items
}

fn should_merge_verbless_continuation(prev_raw: &str, next_raw: &str) -> bool {
    let a = resolve_vp_surface(prev_raw);
    let b = resolve_vp_surface(next_raw);
    if a.trim_end().ends_with(":-") {
        return true;
    }
    if b.starts_with('>') && (a.contains("प्रमाणम्") || a.contains("श्रुतिः") || a.contains("वचनात्") || a.contains("तथा हि")) {
        return true;
    }
    if a.starts_with('>') && b.starts_with('>') && !a.ends_with('॥') {
        return true;
    }
    if a.starts_with('>') && b.starts_with("इति") {
        return true;
    }
    let words_b: Vec<&str> = b.split_whitespace().collect();
    if words_b.len() <= 14 {
        let b_clean = b.trim_end_matches(|c: char| "।॥?! ".contains(c)).trim();
        let has_verb = words_b.iter().any(|w| {
            let wc = w.trim_matches(|c: char| "।॥?!,;:\"'“”‘’".contains(c));
            if matches!(wc, "इति" | "चेति" | "वेति" | "नेति" | "सति" | "प्रति")
                || wc.ends_with("चेति")
                || wc.ends_with("वेति")
                || wc.ends_with("सति")
            {
                return false;
            }
            wc.ends_with("ति")
                || wc.ends_with("ते")
                || wc.ends_with("न्ति")
                || wc.ends_with("न्ते")
                || wc.ends_with("स्यात्")
                || wc.ends_with("भवति")
                || wc.ends_with("भवन्ति")
                || wc.ends_with("उच्यते")
                || wc.ends_with("आहुः")
                || wc.ends_with("ब्रुवते")
                || wc.ends_with("विद्यते")
                || wc.ends_with("नश्यति")
                || wc.ends_with("वाच्यम्")
                || wc.ends_with("चेत्")
        });
        if !has_verb {
            if let Ok(re_end) = Regex::new(
                r"(?:भेदात्|भेदाच्\s+च|त्वात्|त्वाच्\s+च|श्रुतेः|श्रुतेश्\s+च|स्मृतेः|स्मृतेश्\s+च|वचनात्|सूत्रात्|हेतोः|अर्थम्|अर्थः|अभावात्|आनन्त्यात्|एकत्वात्|व्यतिरेकात्|सम्भवात्|असम्भवात्|प्रमाणात्|सिद्धान्तात्|सिद्धत्वात्|अविरोधात्|निदर्शनम्|हानेः|प्रसक्तेः|प्रसङ्गात्|योगात्|अयोगात्|अनुभवात्|यावत्|सिद्धेः|पर्यायः|सद्भावात्|चेति|वेति)$",
            ) {
                if re_end.is_match(b_clean) {
                    return true;
                }
            }
            if matches!(
                b_clean,
                "इत्य् अर्थः" | "इति रहस्यम्" | "इति विवेकः" | "इति सिद्धम्" | "न तात्त्विकः" | "न त्व् अन्यथा"
            ) {
                return true;
            }
        }
    }
    false
}

/// Convert raw/unwrapped Sanskrit Markdown into sense-unit
/// `<details open><summary>विश्वास-प्रस्तुतिः</summary>` + `<details><summary>मूलम्</summary>`
/// clusters while preserving frontmatter, existing `<details>`, `js_include`, and headings.
pub fn text_to_vipra_mula_blocks_md(
    content: &str,
    cfg: &TextToBlocksConfig,
) -> Result<String, String> {
    let (head, rest) = if let Some(marker) = cfg.start_marker.as_deref() {
        if let Some(pos) = content.find(marker) {
            let cut = content[pos..]
                .find('\n')
                .map(|off| pos + off + 1)
                .unwrap_or(content.len());
            (content[..cut].to_string(), content[cut..].to_string())
        } else {
            return Err(format!("start_marker {marker:?} not found"));
        }
    } else {
        split_header_rest(content)
    };

    // Preserve top-level <details> and js_include spans verbatim
    let mut protected_spans = get_top_level_detail_spans(&rest, true);
    for (s, e) in get_js_include_spans(&rest) {
        if !protected_spans.iter().any(|&(ps, pe)| ps <= s && e <= pe) {
            protected_spans.push((s, e));
        }
    }
    protected_spans.sort_by_key(|x| x.0);

    let cmap = CharMap::new(&rest);
    let mut segments: Vec<(bool, String)> = Vec::new();
    let mut pos_c = 0usize;
    for (s, e) in protected_spans {
        if s > pos_c {
            segments.push((false, slice_chars(&rest, &cmap, pos_c, s)));
        }
        segments.push((true, slice_chars(&rest, &cmap, s, e)));
        pos_c = e;
    }
    if pos_c < cmap.char_len() {
        segments.push((false, slice_chars(&rest, &cmap, pos_c, cmap.char_len())));
    }

    let mut raw_blocks_info: Vec<(bool, String, String)> = Vec::new(); // (is_raw, vp_raw, mula_raw)
    let mut vp_inputs: Vec<String> = Vec::new();
    let mut vp_slot_indices: Vec<usize> = Vec::new();

    for (is_prot, seg) in segments {
        if is_prot {
            raw_blocks_info.push((true, String::new(), seg));
            continue;
        }
        for (is_raw, chunk) in join_sanskrit_chunks(&seg) {
            if is_raw {
                raw_blocks_info.push((true, String::new(), chunk));
                continue;
            }
            let danda_segs = split_into_danda_segments(&chunk);
            let grouped = group_sense_unit_blocks(&danda_segs);
            // Second pass: merge verbless Sanskrit prose continuations
            let mut merged: Vec<String> = Vec::new();
            for blk in grouped {
                if let Some(last) = merged.last_mut() {
                    if should_merge_verbless_continuation(last, &blk) {
                        *last = format!("{} {}", last.trim_end(), blk.trim_start());
                        continue;
                    }
                }
                merged.push(blk);
            }
            for mula_txt in merged {
                let vp_raw = if cfg.resolve_vp_flags {
                    resolve_vp_surface(&mula_txt)
                } else {
                    mula_txt.clone()
                };
                if vp_raw.is_empty() {
                    raw_blocks_info.push((true, String::new(), mula_txt));
                    continue;
                }
                vp_slot_indices.push(raw_blocks_info.len());
                vp_inputs.push(vp_raw.clone());
                raw_blocks_info.push((false, vp_raw, mula_txt));
            }
        }
    }

    if cfg.hyphenate_vp && !vp_inputs.is_empty() {
        let sep = "\n\n<<<__VP_SEP__>>>\n\n";
        let batch_in = vp_inputs.join(sep);
        let batch_out = hyphene(&batch_in, false);
        let parts: Vec<&str> = batch_out.split("<<<__VP_SEP__>>>").collect();
        if parts.len() == vp_inputs.len() {
            for (slot_idx, hyp_s) in vp_slot_indices.into_iter().zip(parts.into_iter()) {
                raw_blocks_info[slot_idx].1 = hyp_s.trim().to_string();
            }
        } else {
            for slot_idx in vp_slot_indices {
                raw_blocks_info[slot_idx].1 = hyphene(&raw_blocks_info[slot_idx].1, false);
            }
        }
    }

    let mut out_parts: Vec<String> = Vec::new();
    for (is_raw, vp_txt, mula_txt) in raw_blocks_info {
        if is_raw {
            if !mula_txt.trim().is_empty() {
                out_parts.push(mula_txt.trim().to_string());
            }
        } else {
            out_parts.push(format!(
                "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{}\n</details>\n\n<details><summary>मूलम्</summary>\n\n{}\n</details>",
                vp_txt.trim(),
                mula_txt.trim()
            ));
        }
    }

    let mut combined = format!("{}{}\n", head, out_parts.join("\n\n"));
    if cfg.wrap_sarvash_tikah {
        let mut opts = WrapOptions::default();
        opts.exclude_open_patterns = vec![r"^विश्वास-टिप्पनी".to_string()];
        combined = wrap_commentaries_in_details(&combined, &opts).map_err(|e| e.to_string())?;
    }
    Ok(combined)
}

/// Clean an OCR'd plain English/vernacular translation file:
/// strip frontmatter, extract `FOOTNOTES` if present, strip running headers & page numbers,
/// rejoin line-wrap hyphens, and return `(cleaned_text, footnotes_map)`.
pub fn clean_plain_translation_ocr(raw: &str) -> (String, HashMap<String, String>) {
    let (_, body) = split_header_rest(raw);
    let fn_split_re = Regex::new(r"(?m)\nFOOTNOTES\s*\n").unwrap();
    let (main_raw, fn_raw) = if let Some(m) = fn_split_re.find(&body) {
        (&body[..m.start()], &body[m.end()..])
    } else {
        (body.as_str(), "")
    };

    let mut fns = footnote_defs_from_text(&body);
    if !fn_raw.trim().is_empty() && fns.is_empty() {
        let fn_start_re = Regex::new(r"^(\d{1,2})\.?\s+(.+)$").unwrap();
        let mut cur_n: Option<usize> = None;
        let mut cur_buf: Vec<String> = Vec::new();
        for ln in fn_raw.lines() {
            let s = ln.trim();
            if s.is_empty() || s.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let s = s.replace("\\-", "-").replace("\\.", ".").replace("\\#", "#");
            if let Some(cap) = fn_start_re.captures(&s) {
                let num: usize = cap[1].parse().unwrap_or(0);
                if num > 0 && (cur_n.is_none() || num == cur_n.unwrap() + 1) {
                    if let Some(pn) = cur_n {
                        fns.insert(
                            format!("[^{pn}]"),
                            format!("[^{pn}]: {}", cur_buf.join(" ").replace("- ", "-")),
                        );
                    }
                    cur_n = Some(num);
                    cur_buf = vec![cap[2].trim().to_string()];
                    continue;
                }
            }
            cur_buf.push(s);
        }
        if let Some(pn) = cur_n {
            fns.insert(
                format!("[^{pn}]"),
                format!("[^{pn}]: {}", cur_buf.join(" ").replace("- ", "-")),
            );
        }
    }

    let parens_num_re = Regex::new(r"^\([०-९0-9]+\)$").unwrap();
    let trailing_parens_num_re = Regex::new(r"\s*\([०-९0-9]+\)\s*$").unwrap();
    let deva_header_re = Regex::new(r"^[\|॥\s]*[\u0900-\u097F\s.\\\-]+परिच्छेदः[\|॥\s]*$").unwrap();
    let inline_deva_header_re =
        Regex::new(r"\s*वेदान्तस[\u0900-\u097F\s.\\\-]+परिच्छेदः\s*").unwrap();

    let mut clean_lines: Vec<String> = Vec::new();
    for ln in main_raw.lines() {
        let mut s = ln.trim().to_string();
        if s.is_empty() {
            continue;
        }
        if matches!(s.as_str(), "AN" | "1" | "\\-" | "\\" | "\\\\\\" | "J" | "\\#")
            || parens_num_re.is_match(&s)
            || deva_header_re.is_match(&s)
        {
            continue;
        }
        s = trailing_parens_num_re.replace(&s, "").into_owned();
        s = inline_deva_header_re.replace_all(&s, " ").into_owned();
        s = s
            .replace("\\-", "-")
            .replace("\\.", ".")
            .replace("\\#", "#")
            .replace("\\_", "");
        let st = s.trim().to_string();
        if !st.is_empty() {
            clean_lines.push(st);
        }
    }

    let mut joined = String::new();
    for s in clean_lines {
        if joined.is_empty() {
            joined = s;
        } else if joined.ends_with('-') && !joined.ends_with("--") && !joined.ends_with(" -") {
            joined.push_str(&s);
        } else {
            joined.push(' ');
            joined.push_str(&s);
        }
    }
    let cleaned = canon_text(&joined);
    (cleaned, fns)
}

/// Split translation text into sections via `chapter_regex` (if `split_chapters=true`).
pub fn split_translation_sections(text: &str, chapter_regex: &str) -> Result<Vec<String>, String> {
    let re = FRegex::new(chapter_regex).map_err(|e| format!("Invalid chapter_regex: {e}"))?;
    let mut sections = Vec::new();
    let mut prev = 0usize;
    for m in re.find_iter(text).flatten() {
        let slice = text[prev..m.start()].trim();
        if !slice.is_empty() || !sections.is_empty() {
            sections.push(slice.to_string());
        }
        prev = m.end();
    }
    sections.push(text[prev..].trim().to_string());
    Ok(sections)
}

/// Interleave a plain translation stream into a Sanskrit Markdown file.
/// Runs `text-to-blocks` first if requested (or if no `<summary>मूलम्</summary>` exists),
/// aligns monotonically via `align_cores_to_formatted_translation` (chapter-by-chapter when
/// `--split-chapters` is enabled and chapter counts match), binds footnotes near use, and
/// optionally wraps clusters in `<details><summary>सर्वाष् टीकाः</summary>`.
pub fn interleave_plain_translation(
    target_md: &str,
    translation_raw: &str,
    cfg: &PlainInterleaveConfig,
) -> Result<(String, PlainInterleaveReport), String> {
    interleave_plain_translation_impl(target_md, translation_raw, cfg, true)
}

fn interleave_plain_translation_impl(
    target_md: &str,
    translation_raw: &str,
    cfg: &PlainInterleaveConfig,
    run_postprocess: bool,
) -> Result<(String, PlainInterleaveReport), String> {
    let mut host_md = target_md.to_string();
    let has_mula = host_md.contains("<summary>मूलम्</summary>");
    if cfg.text_to_blocks || !has_mula {
        let tcfg = TextToBlocksConfig {
            start_marker: cfg.start_marker.clone(),
            hyphenate_vp: cfg.hyphenate_vp,
            resolve_vp_flags: cfg.resolve_vp_flags,
            wrap_sarvash_tikah: false, // wrap after inserting translation!
        };
        host_md = text_to_vipra_mula_blocks_md(&host_md, &tcfg)?;
    }

    let (en_clean, fn_defs) = clean_plain_translation_ocr(translation_raw);
    let fn_ref_re = Regex::new(r"\[\^([^\]]+)\]").unwrap();

    // Locate all <details><summary>मूलम्</summary> blocks in host_md (top-level or nested inside सर्वाष् टीकाः)
    let all_details = parse_details(&host_md, Some(r"^मूलम्$"), true, true, false, false)
        .map_err(|e| e.to_string())?;
    let mula_blocks: Vec<_> = all_details
        .into_iter()
        .filter(|b| b.title.trim() == "मूलम्")
        .collect();
    if mula_blocks.is_empty() {
        return Err("No <summary>मूलम्</summary> blocks found in target Markdown".to_string());
    }

    let cmap = CharMap::new(&host_md);
    let mula_cores: Vec<String> = mula_blocks
        .iter()
        .map(|b| resolve_vp_surface(&b.body_raw))
        .collect();

    // Decide whole-stream vs chapter-by-chapter alignment
    let mut aligned_spans: Vec<String> = vec![String::new(); mula_blocks.len()];
    let mut chapter_chunks_aligned = 1usize;

    if cfg.split_chapters {
        let en_secs = split_translation_sections(&en_clean, &cfg.chapter_regex)?;
        // Group mula_blocks by preceding `## ` heading boundaries
        let heading_re = Regex::new(r"(?m)^##\s+").unwrap();
        let h_starts: Vec<usize> = heading_re
            .find_iter(&host_md)
            .map(|m| host_md[..m.start()].chars().count())
            .collect();
        // Keep headings that have at least one mula block following before the next heading
        let mut chapter_groups: Vec<Vec<usize>> = Vec::new();
        let mut cur_group: Vec<usize> = Vec::new();
        let mut h_idx = 0usize;
        for (bi, blk) in mula_blocks.iter().enumerate() {
            let mut crossed = false;
            while h_idx < h_starts.len() && h_starts[h_idx] < blk.start {
                if !cur_group.is_empty() {
                    crossed = true;
                }
                h_idx += 1;
            }
            if crossed {
                chapter_groups.push(std::mem::take(&mut cur_group));
            }
            cur_group.push(bi);
        }
        if !cur_group.is_empty() {
            chapter_groups.push(cur_group);
        }

        if chapter_groups.len() == en_secs.len() && en_secs.len() > 1 {
            chapter_chunks_aligned = en_secs.len();
            for (grp, en_sec) in chapter_groups.iter().zip(en_secs.iter()) {
                let grp_cores: Vec<String> =
                    grp.iter().map(|&idx| mula_cores[idx].clone()).collect();
                let res = align_cores_to_formatted_translation(&grp_cores, en_sec);
                for (&orig_idx, en_txt) in grp.iter().zip(res.into_iter()) {
                    aligned_spans[orig_idx] = en_txt;
                }
            }
        } else {
            aligned_spans = align_cores_to_formatted_translation(&mula_cores, &en_clean);
        }
    } else {
        aligned_spans = align_cores_to_formatted_translation(&mula_cores, &en_clean);
    }

    // Splice <details><summary>{translation_title}</summary> directly above each <details><summary>मूलम्</summary>
    let mut out_parts: Vec<String> = Vec::new();
    let mut cursor_c = 0usize;
    let mut inserted = 0usize;
    let mut bound_fns = 0usize;

    for (blk, en_txt) in mula_blocks.iter().zip(aligned_spans.into_iter()) {
        out_parts.push(slice_chars(&host_md, &cmap, cursor_c, blk.start));
        if !en_txt.trim().is_empty() {
            inserted += 1;
            let mut body_en = en_txt.trim().to_string();
            let mut seen = BTreeSet::new();
            let mut defs_here = Vec::new();
            for m in fn_ref_re.find_iter(&body_en) {
                let mk = m.as_str().to_string();
                if seen.insert(mk.clone()) {
                    if let Some(def) = fn_defs.get(&mk) {
                        defs_here.push(def.clone());
                        bound_fns += 1;
                    }
                }
            }
            if !defs_here.is_empty() {
                body_en.push_str("\n\n");
                body_en.push_str(&defs_here.join("\n\n"));
            }
            out_parts.push(format!(
                "<details><summary>{}</summary>\n\n{}\n</details>\n\n",
                cfg.translation_title, body_en
            ));
        }
        out_parts.push(slice_chars(&host_md, &cmap, blk.start, blk.end));
        cursor_c = blk.end;
    }
    out_parts.push(slice_chars(&host_md, &cmap, cursor_c, cmap.char_len()));

    let mut result = out_parts.concat();
    let mut balanced = true;
    if run_postprocess {
        result = define_footnotes_near_use(&result, true).unwrap_or(result);

        if cfg.wrap_sarvash_tikah {
            let mut opts = WrapOptions::default();
            opts.exclude_open_patterns = vec![r"^विश्वास-टिप्पनी".to_string()];
            result = wrap_commentaries_in_details(&result, &opts).map_err(|e| e.to_string())?;
        }

        balanced = check_details_balanced(&result, "interleave_plain_translation", true);
    }
    let report = PlainInterleaveReport {
        target: String::new(),
        translation: String::new(),
        files_processed: 1,
        mula_blocks: mula_blocks.len(),
        translation_blocks_inserted: inserted,
        chapter_chunks_aligned,
        footnotes_bound: bound_fns,
        details_balanced: balanced,
        dry_run: false,
    };
    Ok((result, report))
}

fn collect_sorted_md_files(dir: &Path, include_txt: bool) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in WalkDir::new(dir).follow_links(false) {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let rel = path.strip_prefix(dir).unwrap_or(path);
        if rel.components().any(|c| {
            let s = c.as_os_str().to_string_lossy();
            s == "meta" || s == "private"
        }) {
            continue;
        }
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if fname == "_index.md" {
            continue;
        }
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext == "md" || (include_txt && ext == "txt") {
            files.push(path.to_path_buf());
        }
    }
    files.sort();
    Ok(files)
}

fn extract_translation_from_summary(raw: &str, summary_title: &str) -> Result<String, String> {
    let blocks = parse_details(raw, None, true, true, false, false).map_err(|e| e.to_string())?;
    let wanted = summary_title.trim();
    let parts: Vec<String> = blocks
        .into_iter()
        .filter(|b| b.title.trim() == wanted)
        .map(|b| b.body_raw.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(parts.join("\n\n"))
}

fn read_translation_input(
    translation_path: &Path,
    source_summary: Option<&str>,
) -> Result<String, String> {
    if translation_path.is_dir() {
        let files = collect_sorted_md_files(translation_path, true)?;
        if files.is_empty() {
            return Err(format!(
                "No translation files found under directory {}",
                translation_path.display()
            ));
        }
        let mut chunks = Vec::new();
        for f in files {
            let raw = fs::read_to_string(&f).map_err(|e| e.to_string())?;
            if let Some(title) = source_summary {
                let extracted = extract_translation_from_summary(&raw, title)?;
                if !extracted.is_empty() {
                    chunks.push(extracted);
                }
            } else {
                let (_, body) = split_header_rest(&raw);
                let bt = body.trim();
                if !bt.is_empty() {
                    chunks.push(bt.to_string());
                }
            }
        }
        if chunks.is_empty() {
            return Err(format!(
                "No translation content extracted from {}",
                translation_path.display()
            ));
        }
        Ok(chunks.join("\n\n"))
    } else {
        let raw = fs::read_to_string(translation_path).map_err(|e| e.to_string())?;
        if let Some(title) = source_summary {
            let extracted = extract_translation_from_summary(&raw, title)?;
            if extracted.is_empty() {
                return Err(format!(
                    "No <summary>{title}</summary> blocks found in {}",
                    translation_path.display()
                ));
            }
            Ok(extracted)
        } else {
            Ok(raw)
        }
    }
}

pub fn interleave_plain_translation_paths(
    target_path: &Path,
    translation_path: &Path,
    out_path: Option<&Path>,
    cfg: &PlainInterleaveConfig,
    dry_run: bool,
) -> Result<PlainInterleaveReport, String> {
    let tr_raw = read_translation_input(
        translation_path,
        cfg.translation_source_summary.as_deref(),
    )?;

    if !target_path.is_dir() {
        let target_raw = fs::read_to_string(target_path).map_err(|e| e.to_string())?;
        let (rendered, mut rep) = interleave_plain_translation(&target_raw, &tr_raw, cfg)?;
        rep.target = target_path.display().to_string();
        rep.translation = translation_path.display().to_string();
        rep.dry_run = dry_run;
        if !dry_run {
            let dest = out_path.unwrap_or(target_path);
            fs::write(dest, rendered).map_err(|e| e.to_string())?;
        }
        return Ok(rep);
    }

    let files = collect_sorted_md_files(target_path, false)?;
    if files.is_empty() {
        return Err(format!(
            "No target .md files found under directory {}",
            target_path.display()
        ));
    }

    // Prepare each file independently (preserving header & running per-file text-to-blocks if needed),
    // then join with ASCII HTML comment boundary markers that text_to_blocks and DP treat as inert passthroughs.
    let mut headers: Vec<String> = Vec::with_capacity(files.len());
    let mut joined_parts: Vec<String> = Vec::with_capacity(files.len());
    for (idx, f) in files.iter().enumerate() {
        let raw = fs::read_to_string(f).map_err(|e| e.to_string())?;
        let (head, body) = if let Some(marker) = cfg.start_marker.as_deref() {
            if let Some(pos) = raw.find(marker) {
                let cut = raw[pos..]
                    .find('\n')
                    .map(|off| pos + off + 1)
                    .unwrap_or(raw.len());
                (raw[..cut].to_string(), raw[cut..].to_string())
            } else {
                split_header_rest(&raw)
            }
        } else {
            split_header_rest(&raw)
        };
        let has_mula = body.contains("<summary>मूलम्</summary>");
        let prepped = if cfg.text_to_blocks || !has_mula {
            let tcfg = TextToBlocksConfig {
                start_marker: None,
                hyphenate_vp: cfg.hyphenate_vp,
                resolve_vp_flags: cfg.resolve_vp_flags,
                wrap_sarvash_tikah: false,
            };
            text_to_vipra_mula_blocks_md(&body, &tcfg)?
        } else {
            body
        };
        headers.push(head);
        joined_parts.push(format!(
            "<!-- __DOC_CURATION_FILE_{idx}__ -->\n\n{}",
            prepped.trim()
        ));
    }

    let joined_md = joined_parts.join("\n\n");
    let mut inner_cfg = cfg.clone();
    inner_cfg.text_to_blocks = false;
    inner_cfg.start_marker = None;
    inner_cfg.wrap_sarvash_tikah = false;
    let (aligned_joined, mut rep) =
        interleave_plain_translation_impl(&joined_md, &tr_raw, &inner_cfg, false)?;

    // Split back on boundary markers and run footnote binding + wrapping + balance check per file.
    let mut split_bodies: Vec<String> = Vec::with_capacity(files.len());
    let mut remainder = aligned_joined.as_str();
    for idx in 0..files.len() {
        let marker = format!("<!-- __DOC_CURATION_FILE_{idx}__ -->");
        let after_marker = remainder
            .split_once(&marker)
            .map(|(_, rest)| rest)
            .ok_or_else(|| format!("Lost internal file marker {marker}"))?;
        if idx + 1 < files.len() {
            let next_marker = format!("<!-- __DOC_CURATION_FILE_{}__ -->", idx + 1);
            let (chunk, rest) = after_marker
                .split_once(&next_marker)
                .ok_or_else(|| format!("Lost internal file marker {next_marker}"))?;
            split_bodies.push(chunk.trim().to_string());
            remainder = &after_marker[chunk.len()..];
            let _ = rest;
        } else {
            split_bodies.push(after_marker.trim().to_string());
        }
    }

    let mut all_balanced = true;
    for ((f, head), body_part) in files.iter().zip(headers.into_iter()).zip(split_bodies.into_iter()) {
        let mut rendered = format!("{}{}\n", head, body_part);
        rendered = define_footnotes_near_use(&rendered, true).unwrap_or(rendered);
        if cfg.wrap_sarvash_tikah {
            let mut opts = WrapOptions::default();
            opts.exclude_open_patterns = vec![r"^विश्वास-टिप्पनी".to_string()];
            rendered = wrap_commentaries_in_details(&rendered, &opts).map_err(|e| e.to_string())?;
        }
        let f_bal = check_details_balanced(&rendered, &f.display().to_string(), true);
        all_balanced &= f_bal;
        if !dry_run {
            let dest = if let Some(out_dir) = out_path {
                let rel = f.strip_prefix(target_path).unwrap_or(f);
                let d = out_dir.join(rel);
                if let Some(p) = d.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                d
            } else {
                f.clone()
            };
            fs::write(&dest, rendered).map_err(|e| e.to_string())?;
        }
    }

    rep.target = target_path.display().to_string();
    rep.translation = translation_path.display().to_string();
    rep.files_processed = files.len();
    rep.details_balanced = all_balanced;
    rep.dry_run = dry_run;
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_text_to_blocks_and_plain_interleave_roundtrip() {
        let sa = "\
+++
title = \"परीक्षा\"
+++

## प्रथमः परिच्छेदः

दृक् दृश्यं चेति द्वौ [[पदार्थो|पदार्थौ]] । [[P1]]
स्व-प्रकाशत्वे सति सर्व-अवभासकत्वं दृशो लक्षणम् ।

## द्वितीयः परिच्छेदः

ज्ञानं द्विविधम् । नित्य-ज्ञानं वृत्ति-ज्ञानं चेति ।
";
        let en = "\
+++
title = \"Test En\"
+++

There are two substances: the Seeing (Drik) and the Seen (Drisya). The characteristic of the seeing is self-luminosity and illuminating all else.

SECTION-II
Knowledge is of two kinds, eternal knowledge and functional knowledge.
";
        let cfg = PlainInterleaveConfig {
            translation_title: "Test Translator (यान्त्रिक-पाठः)".to_string(),
            text_to_blocks: true,
            hyphenate_vp: false,
            resolve_vp_flags: true,
            split_chapters: true,
            wrap_sarvash_tikah: true,
            ..Default::default()
        };
        let (out, rep) = interleave_plain_translation(sa, en, &cfg).unwrap();
        assert!(rep.details_balanced);
        assert_eq!(rep.mula_blocks, 3);
        assert_eq!(rep.translation_blocks_inserted, 3);
        assert_eq!(rep.chapter_chunks_aligned, 2);
        assert!(out.contains("<details open><summary>विश्वास-प्रस्तुतिः</summary>"));
        assert!(out.contains("पदार्थौ ।"));
        assert!(!out.contains("[[पदार्थो|पदार्थौ]]\n</details>"));
        assert!(out.contains("<details><summary>सर्वाष् टीकाः</summary>"));
        assert!(out.contains("<details><summary>Test Translator (यान्त्रिक-पाठः)</summary>"));
        assert!(out.contains("[[पदार्थो|पदार्थौ]]"));
        assert!(out.contains("[[P1]]"));
    }

    #[test]
    fn test_clean_plain_translation_ocr_footnotes() {
        let raw = "\
+++
title = \"EN\"
+++

The elements are classified into pentads.\n(२)\nSuper-\nimposition is two-fold.

FOOTNOTES
1. Each element is divided into five parts.
";
        let (clean, fns) = clean_plain_translation_ocr(raw);
        assert!(clean.contains("Super-imposition is two-fold."));
        assert!(!clean.contains("(२)"));
        assert_eq!(fns.get("[^1]").map(|s| s.as_str()), Some("[^1]: Each element is divided into five parts."));
    }

    #[test]
    fn test_interleave_plain_translation_dir_and_summary_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let tgt_dir = tmp.path().join("target");
        let out_dir = tmp.path().join("out");
        fs::create_dir_all(&tgt_dir).unwrap();
        fs::write(
            tgt_dir.join("_index.md"),
            "+++\ntitle = \"+Index\"\n+++\n",
        )
        .unwrap();
        fs::write(
            tgt_dir.join("01.md"),
            "+++\ntitle = \"01\"\n+++\n\nदृक् दृश्यं चेति द्वौ पदार्थौ ।\n",
        )
        .unwrap();
        fs::write(
            tgt_dir.join("02.md"),
            "+++\ntitle = \"02\"\n+++\n\nज्ञानं द्विविधम् । नित्य-ज्ञानं वृत्ति-ज्ञानं चेति ।\n",
        )
        .unwrap();

        let tr_path = tmp.path().join("src.md");
        fs::write(
            &tr_path,
            "\
<details><summary>सर्वाष् टीकाः</summary>

<details><summary>GPT Src</summary>

There are two substances: the Seeing and the Seen.
</details>

<details><summary>मूलम्</summary>

दृक् दृश्यं चेति द्वौ पदार्थौ ।
</details>

</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>GPT Src</summary>

Knowledge is of two kinds, eternal knowledge and functional knowledge.
</details>

<details><summary>मूलम्</summary>

ज्ञानं द्विविधम् । नित्य-ज्ञानं वृत्ति-ज्ञानं चेति ।
</details>

</details>
",
        )
        .unwrap();

        let cfg = PlainInterleaveConfig {
            translation_title: "GPT Out".to_string(),
            translation_source_summary: Some("GPT Src".to_string()),
            text_to_blocks: true,
            hyphenate_vp: false,
            resolve_vp_flags: true,
            wrap_sarvash_tikah: true,
            ..Default::default()
        };
        let rep = interleave_plain_translation_paths(&tgt_dir, &tr_path, Some(&out_dir), &cfg, false)
            .unwrap();
        assert_eq!(rep.files_processed, 2);
        assert_eq!(rep.mula_blocks, 2);
        assert_eq!(rep.translation_blocks_inserted, 2);
        assert!(rep.details_balanced);

        let f1 = fs::read_to_string(out_dir.join("01.md")).unwrap();
        let f2 = fs::read_to_string(out_dir.join("02.md")).unwrap();
        assert!(f1.starts_with("+++\ntitle = \"01\"\n+++"));
        assert!(f1.contains("<details><summary>GPT Out</summary>"));
        assert!(f1.contains("Seeing and the Seen"));
        assert!(!f1.contains("__DOC_CURATION_FILE_"));
        assert!(f2.starts_with("+++\ntitle = \"02\"\n+++"));
        assert!(f2.contains("Knowledge is of two kinds"));
    }
}
