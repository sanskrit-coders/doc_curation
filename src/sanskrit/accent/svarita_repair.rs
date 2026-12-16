//! Detect and repair spurious GRETIL / split-pāda initial svarita `᳙` leaks in US-accented Vedic corpora.

use fancy_regex::Regex as FRegex;
use md_curation::content_processor::{details::common as details_common, section_helper};
use regex::Regex;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

use super::us_converter::split_frontmatter_verbatim;

pub const US_UDATTA: char = '\u{1CD3}';
pub const US_SVARITA: char = '\u{1CD9}';

fn re_syl1_svarita() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"^((?:[क-ह]्)*[अ-औक-ह][ा-ौःंँ]*)\u{1cd9}").unwrap())
}
fn re_dev_syl() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?:[क-ह]्)*[अ-औक-ह][ा-ौःंँ]*(?:[क-ह]्(?![अ-औक-ह]))?[\u{0951}\u{0952}\u{1cd3}\u{1cd9}\u{1ce1}]*").unwrap())
}
fn re_abhi_prefix() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"^(?:[क-ह]्)*[अ-औक-ह][ेो][ःंँ]*\u{1cd9}").unwrap())
}

pub fn bare_no_marks(text: &str) -> String {
    Regex::new(r"[\u{0951}-\u{0957}\u{1cd0}-\u{1cf4}\u{1cf7}-\u{1cff}]")
        .unwrap()
        .replace_all(text, "")
        .into_owned()
}

fn re_norm_match_key() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[ंँ](?=[क-ह]|$)").unwrap())
}

pub fn norm_match_key(text: &str) -> String {
    let s = bare_no_marks(text).replace('ऽ', "");
    re_norm_match_key().replace_all(&s, "म्").into_owned()
}

pub fn strip_syl1_svarita(word: &str) -> String {
    re_syl1_svarita().replace(word, "$1").into_owned()
}

pub fn dev_syllables(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for m in re_dev_syl().find_iter(text).flatten() {
        out.push(text[m.start()..m.end()].to_string());
    }
    out
}

pub fn set_udatta_on_syllable(word: &str, target_idx: usize) -> String {
    let clean = strip_syl1_svarita(word);
    let mut idx = 0usize;
    for mat in re_dev_syl().find_iter(&clean).flatten() {
        if idx == target_idx {
            let mut seg = clean[mat.start()..mat.end()].to_string();
            seg = seg.replace(US_SVARITA, "").replace(US_UDATTA, "");
            let re_coda = FRegex::new(r"(?:[क-ह]्(?![अ-औक-ह]))+$").unwrap();
            if let Ok(Some(cm)) = re_coda.captures(&seg) {
                let s = cm.get(0).unwrap().start();
                let head = seg[..s].to_string();
                let tail = seg[s..].to_string();
                seg = format!("{head}{US_UDATTA}{tail}");
            } else {
                seg.push(US_UDATTA);
            }
            return format!("{}{seg}{}", &clean[..mat.start()], &clean[mat.end()..]);
        }
        idx += 1;
    }
    clean
}

pub fn classical_pada_syllables_udatta(pp_word: &str) -> Vec<usize> {
    let syls = dev_syllables(&pp_word.replace('ऽ', ""));
    if syls.is_empty() {
        return vec![];
    }
    let mut udatta_idxs: Vec<usize> = Vec::new();
    for (i, sy) in syls.iter().enumerate() {
        if sy.contains('\u{0951}') {
            if i == 0 {
                if syls.len() == 1 || (syls.len() > 1 && !syls[1].contains('\u{0952}')) {
                    udatta_idxs.push(0);
                }
            } else {
                udatta_idxs.push(i - 1);
            }
        }
    }
    if udatta_idxs.is_empty()
        && syls.len() == 1
        && !syls[0].contains('\u{0952}')
        && !syls[0].contains('\u{1CE1}')
    {
        udatta_idxs.push(0);
    }
    udatta_idxs
}

pub fn is_svarita_position_genuine(w: &str, sv_start_byte: usize, sv_end_byte: usize) -> bool {
    if !w.is_char_boundary(sv_start_byte) || !w.is_char_boundary(sv_end_byte) {
        return false;
    }
    let pre: String = w[..sv_start_byte]
        .chars()
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let after: String = w[sv_end_byte..].chars().take(3).collect();
    let re1 = Regex::new(r"्[यव][ा-ौःंँ]*$").unwrap();
    let re2 = Regex::new(r"[ेोईी][ःंँ]*$").unwrap();
    re1.is_match(&pre)
        || re2.is_match(&pre)
        || pre.chars().any(|c| "१३᳡".contains(c))
        || after.contains('ऽ')
}

fn extract_details_body(text: &str, summary_prefix: &str) -> String {
    if let Ok(blks) = details_common::parse_details(text, None, false, false, false, true) {
        for blk in blks {
            if blk.title.starts_with(summary_prefix) {
                return blk.body;
            }
        }
    }
    String::new()
}

fn split_padapatha_words(pp_text: &str) -> Vec<String> {
    if pp_text.is_empty() {
        return Vec::new();
    }
    let sep_re = Regex::new(r"[।॥\s]+").unwrap();
    let num_re = Regex::new(r"^[०-९0-9.]+$").unwrap();
    sep_re
        .split(pp_text.trim())
        .filter_map(|tok| {
            let clean_b = bare_no_marks(tok);
            let clean_b = clean_b.trim_matches('ऽ');
            if clean_b.is_empty() || clean_b == "इति" || num_re.is_match(clean_b) {
                None
            } else {
                Some(tok.to_string())
            }
        })
        .collect()
}

fn char_prefix(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn find_matching_pp_slice(w_bare: &str, pp_words: &[String], start_search: usize) -> (usize, Vec<String>) {
    if pp_words.is_empty() || w_bare.is_empty() {
        return (start_search, Vec::new());
    }
    let w_n = norm_match_key(w_bare);
    let matches_fn = |pw: &str, min_len: usize| -> bool {
        let pw_n = norm_match_key(pw);
        if pw_n.is_empty() {
            return false;
        }
        if w_n == "उ" && pw_n == "ऊम्" {
            return true;
        }
        if pw_n == "न" && ["नै", "ना", "ने", "नो"].iter().any(|p| w_n.starts_with(p)) {
            return true;
        }
        if matches!(pw_n.as_str(), "तैः" | "शम्") {
            let pw_stem: String = pw_n.chars().take(pw_n.chars().count().saturating_sub(1)).collect();
            if w_n.starts_with(&pw_stem) {
                return true;
            }
        }
        let pref_len = min_len.min(pw_n.chars().count()).min(w_n.chars().count());
        pref_len >= 2
            && (w_n.starts_with(&char_prefix(&pw_n, pref_len))
                || pw_n.starts_with(&char_prefix(&w_n, pref_len)))
    };

    let end_win = pp_words.len().min(start_search + 10);
    for idx in start_search..end_win {
        if matches_fn(&pp_words[idx], 3) {
            return (idx + 1, pp_words[idx..pp_words.len().min(idx + 2)].to_vec());
        }
    }
    for idx in start_search..end_win {
        if matches_fn(&pp_words[idx], 2) {
            return (idx + 1, pp_words[idx..pp_words.len().min(idx + 2)].to_vec());
        }
    }
    for (idx, pw) in pp_words.iter().enumerate() {
        if matches_fn(pw, 4) {
            return (idx + 1, pp_words[idx..pp_words.len().min(idx + 2)].to_vec());
        }
    }
    for (idx, pw) in pp_words.iter().enumerate() {
        if matches_fn(pw, 2) {
            return (idx + 1, pp_words[idx..pp_words.len().min(idx + 2)].to_vec());
        }
    }
    (start_search, Vec::new())
}

fn word_has_genuine_kampa_or_abhinihita(
    w: &str,
    next_w: &str,
    mula_text: &str,
    pp_slice: &[String],
    prev_w: &str,
) -> bool {
    if !prev_w.is_empty() && Regex::new(r"[यव]्$").unwrap().is_match(&bare_no_marks(prev_w)) {
        return true;
    }
    if re_abhi_prefix().is_match(w).unwrap_or(false)
        && (char_prefix(w, 10).contains('ऽ') || next_w.starts_with('ऽ'))
    {
        return true;
    }
    let w_b = bare_no_marks(w);
    let stem = char_prefix(&w_b, 4);
    if !stem.is_empty() {
        if !mula_text.is_empty() {
            let s3 = regex::escape(&char_prefix(&stem, 3));
            if Regex::new(&format!(r"{s3}[^\s।॥]*[\u{{1ce1}}१३]"))
                .unwrap()
                .is_match(mula_text)
            {
                return true;
            }
        }
        if let Some(p0) = pp_slice.first() {
            if p0.starts_with(&char_prefix(&stem, 2)) && p0.contains('\u{1ce1}') {
                return true;
            }
        }
    }
    if Regex::new(r"^[क-ह]+्[यव]").unwrap().is_match(w) {
        if w_b.starts_with("स्विष्ट") || w_b.starts_with("व्युष्ट्यै") {
            return true;
        }
        if let Some(p0) = pp_slice.first() {
            let p0_syls = dev_syllables(&p0.replace('ऽ', ""));
            let p0_b = bare_no_marks(p0).replace('ऽ', "");
            if let Some(s0) = p0_syls.first() {
                if !s0.contains('\u{0952}')
                    && (matches!(
                        p0_b.as_str(),
                        "वि" | "नि" | "नु" | "सु" | "स्वः" | "क्व" | "व्युष्ट्यै" | "स्विष्टः" | "स्विष्ट"
                    ) || p0.contains('\u{0951}')
                        || p0.contains('\u{1ce1}'))
                {
                    return true;
                }
            }
            if pp_slice.len() >= 2
                && p0.contains('ऽ')
                && p0_b.starts_with("द्वि")
                && p0.contains('\u{0951}')
            {
                return true;
            }
        } else if Regex::new(r"^(?:व्य|व्या|व्यु|व्यो|व्यृ|न्य|न्या|न्यू|न्वे|स्वर्|स्वि)")
            .unwrap()
            .is_match(&w_b)
        {
            return true;
        }
    }
    Regex::new(r"[यव]्-").unwrap().is_match(w)
}

fn fix_single_accent_clause_init_token(
    w: &str,
    next_w: &str,
    mula_text: &str,
    pp_slice: &[String],
    prev_w: &str,
) -> String {
    if word_has_genuine_kampa_or_abhinihita(w, next_w, mula_text, pp_slice, prev_w) {
        return w.to_string();
    }
    let w_b = bare_no_marks(w);
    if matches!(
        w_b.as_str(),
        "ज्याके" | "अग्ने" | "इन्द्र" | "सीदता" | "द्यौः" | "द्यौर्"
    ) || w_b.starts_with("द्यौर्")
    {
        return set_udatta_on_syllable(w, 0);
    }
    let Some(p0) = pp_slice.first() else {
        return w.to_string();
    };
    if p0.contains('\u{0951}') || p0.contains('\u{1ce1}') {
        let p0_syls = dev_syllables(&p0.replace('ऽ', ""));
        let yv_re = Regex::new(r"्[यव]").unwrap();
        if let Some(s0) = p0_syls.first() {
            if (s0.contains('\u{0951}') || s0.contains('\u{1ce1}'))
                && yv_re.is_match(&bare_no_marks(s0))
                && !w_b.starts_with("ज्या")
            {
                return w.to_string();
            }
        }
        if ["कन्या", "पथ्या", "तन्व", "अस्व", "आस्ये"]
            .iter()
            .any(|p| w_b.starts_with(p))
            && p0_syls.len() >= 2
        {
            let last_s = p0_syls.last().unwrap();
            if last_s.contains('\u{0951}') && yv_re.is_match(&bare_no_marks(last_s)) {
                return w.to_string();
            }
        }
    }
    if w_b.starts_with("तैरेनं") {
        return strip_syl1_svarita(w);
    }
    let ud_idxs = classical_pada_syllables_udatta(p0);
    if let Some(&target_idx) = ud_idxs.first() {
        if target_idx == 0 {
            return set_udatta_on_syllable(w, 0);
        }
        if target_idx < dev_syllables(w).len() {
            return set_udatta_on_syllable(w, target_idx);
        }
    }
    if p0.contains('\u{0952}') || matches!(norm_match_key(p0).as_str(), "उ" | "ऊम्" | "गमेम") {
        return strip_syl1_svarita(w);
    }
    w.to_string()
}

pub fn repair_gretil_svarita_leaks_in_vp(
    vp_body: &str,
    mula_text: &str,
    pp_text: &str,
    fix_midline_double: bool,
) -> (String, usize) {
    let pp_words = split_padapatha_words(pp_text);
    let mut pp_ptr = 0usize;
    let mut fixes = 0usize;

    let part_sep = Regex::new(r"[।॥\n]+").unwrap();
    let ws_sep = Regex::new(r"\s+").unwrap();

    let mut out = String::with_capacity(vp_body.len());
    let mut last_p = 0usize;

    let process_part = |part: &str, pp_ptr: &mut usize, fixes: &mut usize| -> String {
        if part.trim().is_empty() {
            return part.to_string();
        }
        let mut tok_parts: Vec<String> = Vec::new();
        let mut last_t = 0usize;
        for m in ws_sep.find_iter(part) {
            if m.start() > last_t {
                tok_parts.push(part[last_t..m.start()].to_string());
            }
            tok_parts.push(m.as_str().to_string());
            last_t = m.end();
        }
        if last_t < part.len() {
            tok_parts.push(part[last_t..].to_string());
        }

        let mut prev_word = String::new();
        for ti in 0..tok_parts.len() {
            let tok = tok_parts[ti].clone();
            if tok.is_empty() || tok.chars().all(char::is_whitespace) || tok.starts_with('<') {
                continue;
            }
            let nxt_tok = tok_parts[ti + 1..]
                .iter()
                .find(|t| !t.is_empty() && !t.chars().all(char::is_whitespace) && !t.starts_with('<'))
                .cloned()
                .unwrap_or_default();
            let is_clause_start = prev_word.is_empty();
            let prior_w = std::mem::replace(&mut prev_word, tok.clone());

            if !tok.contains(US_SVARITA) {
                if !pp_words.is_empty() {
                    let (np, _) = find_matching_pp_slice(&bare_no_marks(&tok), &pp_words, *pp_ptr);
                    *pp_ptr = np;
                }
                continue;
            }

            let lead_b = if tok.starts_with("**") { "**" } else { "" };
            let trail_b = if tok.ends_with("**") && tok.len() > 4 { "**" } else { "" };
            let w = &tok[lead_b.len()..tok.len() - trail_b.len()];
            let w_b = bare_no_marks(w);
            let pp_slice = if !pp_words.is_empty() {
                let (np, sl) = find_matching_pp_slice(&w_b, &pp_words, pp_ptr.saturating_sub(1));
                *pp_ptr = np;
                sl
            } else {
                Vec::new()
            };

            let mut new_w = w.to_string();
            let n_acc = w.matches(US_SVARITA).count() + w.matches(US_UDATTA).count();
            if is_clause_start && re_syl1_svarita().is_match(w).unwrap_or(false) {
                if n_acc >= 2 {
                    if !word_has_genuine_kampa_or_abhinihita(w, &nxt_tok, mula_text, &pp_slice, &prior_w) {
                        if !pp_slice.is_empty()
                            && w_b.starts_with("स्वा")
                            && w_b.contains("सस्थे")
                            && dev_syllables(w).len() >= 3
                        {
                            let syls = dev_syllables(w);
                            let mut rebuilt = vec![
                                format!("{}{US_UDATTA}", syls[0].replace(US_SVARITA, "")),
                                syls[1].clone(),
                                syls[2].replace(US_UDATTA, ""),
                            ];
                            rebuilt.extend_from_slice(&syls[3..]);
                            new_w = rebuilt.concat();
                        } else if !pp_slice.is_empty()
                            && w_b.starts_with("द्यावापृथिवी")
                            && pp_slice[0].contains('\u{0951}')
                        {
                            new_w = set_udatta_on_syllable(w, 0);
                        } else {
                            new_w = strip_syl1_svarita(w);
                        }
                    }
                } else if n_acc == 1 {
                    new_w = fix_single_accent_clause_init_token(
                        w, &nxt_tok, mula_text, &pp_slice, &prior_w,
                    );
                }
            } else if fix_midline_double && n_acc >= 2 && w.contains(US_UDATTA) {
                if !word_has_genuine_kampa_or_abhinihita(w, &nxt_tok, mula_text, &pp_slice, &prior_w) {
                    let sv_re = Regex::new(r"\u{1cd9}").unwrap();
                    let has_unexplained = sv_re
                        .find_iter(w)
                        .any(|m| !is_svarita_position_genuine(w, m.start(), m.end()));
                    if has_unexplained {
                        let mut cand = String::with_capacity(w.len());
                        let mut cur = 0usize;
                        for m in sv_re.find_iter(w) {
                            cand.push_str(&w[cur..m.start()]);
                            if is_svarita_position_genuine(w, m.start(), m.end()) {
                                cand.push(US_SVARITA);
                            }
                            cur = m.end();
                        }
                        cand.push_str(&w[cur..]);
                        if cand != w {
                            new_w = cand;
                        }
                    }
                }
            } else if !word_has_genuine_kampa_or_abhinihita(w, &nxt_tok, mula_text, &pp_slice, &prior_w)
                && re_syl1_svarita().is_match(w).unwrap_or(false)
                && matches!(w_b.as_str(), "च" | "गमेम")
                && (pp_slice.is_empty()
                    || (norm_match_key(&pp_slice[0]) == norm_match_key(&w_b)
                        && (pp_slice[0].contains('\u{0952}')
                            || norm_match_key(&pp_slice[0]) == "गमेम")
                        && !pp_slice[0].contains('\u{0951}')
                        && !pp_slice[0].contains('\u{1ce1}')))
            {
                new_w = strip_syl1_svarita(w);
            }

            if new_w != w {
                tok_parts[ti] = format!("{lead_b}{new_w}{trail_b}");
                *fixes += 1;
            }
        }
        tok_parts.concat()
    };

    for m in part_sep.find_iter(vp_body) {
        let seg = &vp_body[last_p..m.start()];
        out.push_str(&process_part(seg, &mut pp_ptr, &mut fixes));
        out.push_str(m.as_str());
        last_p = m.end();
    }
    if last_p < vp_body.len() {
        out.push_str(&process_part(&vp_body[last_p..], &mut pp_ptr, &mut fixes));
    }
    (out, fixes)
}

pub fn repair_svarita_leaks_in_markdown(
    md_text: &str,
    tk_text: &str,
    is_sarva_prastuti: bool,
) -> (String, usize) {
    let (fm, body) = split_frontmatter_verbatim(md_text);
    if !body.contains(US_SVARITA) {
        return (md_text.to_string(), 0);
    }
    let mut total_fixes = 0usize;
    if is_sarva_prastuti {
        let blocks = details_common::parse_details(
            &body,
            Some(r"विश्वास-प्रस्तुतिः.*"),
            false,
            true,
            false,
            false,
        )
        .unwrap_or_default();
        let cmap = md_curation::charmap::CharMap::new(&body);
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        for (b_idx, blk) in blocks.iter().enumerate() {
            if !blk.body_raw.contains(US_SVARITA) {
                continue;
            }
            let nxt_vp_c = blocks
                .get(b_idx + 1)
                .map(|b| b.start)
                .unwrap_or_else(|| body.chars().count());
            let blk_end_b = cmap.byte_index(blk.end);
            let nxt_vp_b = cmap.byte_index(nxt_vp_c);
            let sub = &body[blk_end_b..nxt_vp_b];
            let h2s = section_helper::find_headings(sub, 2, 2, false, false, false, false, false)
                .unwrap_or_default();
            let tail_end_b = if let Some(h) = h2s.first() {
                (blk_end_b + h.start).min(blk_end_b + 40000)
            } else {
                nxt_vp_b.min(blk_end_b + 40000)
            };
            let tail_ctx = &body[blk_end_b..tail_end_b.min(body.len())];
            let mut mu_txt = extract_details_body(tail_ctx, "मूलम् - काण्वम्");
            if mu_txt.is_empty() {
                mu_txt = extract_details_body(tail_ctx, "मूलम् - माध्यन्दिनम्");
            }
            if mu_txt.is_empty() {
                mu_txt = extract_details_body(tail_ctx, "मूलम्");
            }
            let mut pp_txt = extract_details_body(tail_ctx, "पदपाठः - काण्वः");
            if pp_txt.is_empty() {
                pp_txt = extract_details_body(tail_ctx, "पदपाठः");
            }
            let (fixed_vp, n_fx) =
                repair_gretil_svarita_leaks_in_vp(&blk.body_raw, &mu_txt, &pp_txt, true);
            total_fixes += n_fx;
            if fixed_vp != blk.body_raw {
                edits.push((
                    cmap.byte_index(blk.body_start),
                    cmap.byte_index(blk.close_start),
                    fixed_vp,
                ));
            }
        }
        if edits.is_empty() {
            return (md_text.to_string(), total_fixes);
        }
        edits.sort_by(|a, b| b.0.cmp(&a.0));
        let mut out_body = body;
        for (s, e, rep) in edits {
            out_body = format!("{}{rep}{}", &out_body[..s], &out_body[e..]);
        }
        return (format!("{fm}{out_body}"), total_fixes);
    }

    let mut mu_txt = extract_details_body(tk_text, "मूलम् - शौनकम्");
    if mu_txt.is_empty() {
        mu_txt = extract_details_body(tk_text, "मूलम्");
    }
    let pp_txt = extract_details_body(tk_text, "पदपाठः");
    let total_fixes = std::cell::Cell::new(0usize);
    let repaired_body = details_common::transform_outside_spans(
        &body,
        &|chunk: &str| {
            if !chunk.contains(US_SVARITA) {
                return chunk.to_string();
            }
            let (fixed_c, n_fx) = repair_gretil_svarita_leaks_in_vp(chunk, &mu_txt, &pp_txt, true);
            total_fixes.set(total_fixes.get() + n_fx);
            fixed_c
        },
        false,
        true,
    );
    (format!("{fm}{repaired_body}"), total_fixes.get())
}

pub fn repair_tree_svarita_leaks(
    root_dirs: &[PathBuf],
    refresh_host_dirs: &[String],
    hugo_base_dir: &str,
    file_filter: Option<&[String]>,
    dry_run: bool,
) -> Result<Value, String> {
    let mut changed_files: Vec<String> = Vec::new();
    let mut total_token_fixes = 0usize;
    let mut sample_changes: Vec<(String, String, String)> = Vec::new();

    for r_path in root_dirs {
        if !r_path.exists() {
            continue;
        }
        let is_sarva = r_path.to_string_lossy().contains("sarva-prastutiH");
        let mut candidates: Vec<PathBuf> = if let Some(ff) = file_filter {
            ff.iter().map(|f| r_path.join(f)).collect()
        } else {
            let mut v: Vec<PathBuf> = WalkDir::new(r_path)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .map(|e| e.into_path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
                .collect();
            v.sort();
            v
        };
        for fp in candidates.drain(..) {
            if !fp.is_file() || fp.file_name().and_then(|s| s.to_str()) == Some("_index.md") {
                continue;
            }
            let Ok(orig) = fs::read_to_string(&fp) else {
                continue;
            };
            if !orig.contains(US_SVARITA) {
                continue;
            }
            let fp_str = fp.to_string_lossy().into_owned();
            let tk_text = if !is_sarva && fp_str.contains("/vishvAsa-prastutiH/") {
                let tk_fp = PathBuf::from(fp_str.replace("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/"));
                if tk_fp.is_file() {
                    fs::read_to_string(tk_fp).unwrap_or_default()
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            let (new_txt, n_fx) = repair_svarita_leaks_in_markdown(&orig, &tk_text, is_sarva);
            if n_fx > 0 && new_txt != orig {
                changed_files.push(fp_str.clone());
                total_token_fixes += n_fx;
                for (old_l, new_l) in orig.lines().zip(new_txt.lines()) {
                    if old_l != new_l {
                        sample_changes.push((
                            fp_str.clone(),
                            old_l.trim().to_string(),
                            new_l.trim().to_string(),
                        ));
                    }
                }
                if !dry_run {
                    fs::write(&fp, new_txt).map_err(|e| e.to_string())?;
                }
            }
        }
    }

    let mut updated_hosts: Vec<String> = Vec::new();
    if !dry_run && !changed_files.is_empty() && !refresh_host_dirs.is_empty() {
        if let Ok(res) = md_curation::content_processor::include::transformer::surgical_prefill_transitive(
            refresh_host_dirs,
            &changed_files,
            hugo_base_dir,
            &[],
            false,
            false,
            true,
            10,
            false,
        ) {
            updated_hosts = res.into_iter().collect();
            updated_hosts.sort();
        }
    }

    Ok(json!({
        "changed_files": changed_files,
        "token_fixes": total_token_fixes,
        "line_diffs": sample_changes,
        "updated_hosts": updated_hosts,
    }))
}
