//! Port of `doc_curation.sanskrit.accent.shatapatha`.
//! Pure/algorithmic ŚB accent analysis helpers.
//! Complex VP/PP alignment (build/audit/apply updates) remains in the Python shell,
//! which delegates to these Rust helpers where available.

use regex::Regex;
use std::sync::OnceLock;

use crate::sanskrit::accent::reconciler::{
    apply_marks_to_token, extract_vp_pieces, flatten_pp_syllables, format_filled_vp_summary,
    format_padapatha_summary, format_suggested_vp_summary, get_opcodes, has_us_accents,
    map_pp_to_vp_syllables, merged_valid_marks, no_punct_between, parse_padapatha_items,
    pp_member_starts, reconcile_markdown_blocks, skip_elided_avagraha_lead,
    split_vyanjanas_and_svaras, PadapathaItem, VpPiece,
};
use crate::sanskrit::accent::validator::{validate_accented_markdown_auto, AccentValidationIssue};
use md_curation::content_processor::details::common as details_common;
use md_curation::content_processor::section_helper;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

pub const SB_UDATTA_DROP: char = '\u{1CD8}'; // ᳘
pub const SB_END_DROP: char = '\u{1CDF}'; // ᳟
pub const WEBER_SVARITA_ANTE: char = '\u{0957}'; // ॗ

fn yogavaahas() -> &'static std::collections::HashSet<char> {
    static V: OnceLock<std::collections::HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "ंःँᳫ᳭ᳮ\u{A8F3}".chars().collect())
}
fn pauses() -> &'static std::collections::HashSet<char> {
    static V: OnceLock<std::collections::HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "।॥".chars().collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SbSyllable {
    pub key: (String, String), // (normalized_onset, vowel_family)
    pub mark: String,          // "H", "G", or ""
    pub before_pause: bool,
    pub raw: String,
}

fn re_footnote_def() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^\[\^[^\]]+\]:.*$").unwrap())
}
fn re_footnote_ref() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\^[^\]]+\]").unwrap())
}
fn re_shri_pratika() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\(\s*[\u{0900}-\u{097f}\u{1cd0}-\u{1cff}\u{0951}-\u{0957}\sऽ]{1,14}\)\s*").unwrap())
}
fn re_bang_bracket() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[!+\]\]").unwrap())
}
fn re_broken_hyphen_wrap() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?P<p>[\u{0900}-\u{097f}\u{1cd0}-\u{1cff}\u{a8f3}])[-–]\s+").unwrap())
}
fn re_adj_colon() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?P<p>[\u{0900}-\u{097f}\u{1cd0}-\u{1cff}\u{a8f3}]):").unwrap())
}
fn re_hiatus_avagraha() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| fancy_regex::Regex::new(r"ऽ(?=[अआइईउऊऋॠएऐओऔ])").unwrap())
}
fn re_multi_space() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r" {2,}").unwrap())
}
fn re_m_anusvara() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"ᳫ[ंँ]?").unwrap())
}
fn re_double_anusvara() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"ं{2,}").unwrap())
}

pub fn strip_weber_footnotes(text: &str) -> String {
    let s = re_footnote_def().replace_all(text, "");
    let s = re_footnote_ref().replace_all(&s, "");
    s.trim().to_string()
}

pub fn strip_shri_pratika(text: &str) -> String {
    let s = re_footnote_def().replace_all(text, "");
    let s = re_footnote_ref().replace_all(&s, "");
    let s = re_bang_bracket().replace_all(&s, "");
    let s = re_shri_pratika().replace_all(&s, "");
    s.trim().to_string()
}

pub fn normalize_kanva_mula_for_sb(text: &str) -> String {
    let s = text.replace('\u{200c}', "").replace('\u{200d}', "").replace('`', "");
    let s = re_broken_hyphen_wrap().replace_all(&s, "$p");
    let s = re_adj_colon().replace_all(&s, "$pः");
    s.to_string()
}

pub fn normalize_sb_orthography(text: &str) -> String {
    let s = normalize_kanva_mula_for_sb(&strip_shri_pratika(text));
    let s = sanscript::accent::strip_accents(&s);
    let mut s = s.replace('᳟', "").replace('᳭', "").replace('ᳮ', "");
    s = re_m_anusvara().replace_all(&s, "ं").to_string();
    s = re_double_anusvara().replace_all(&s.replace('\u{A8F3}', "ं"), "ं").to_string();
    s = re_hiatus_avagraha().replace_all(&s, "").to_string();
    for (src, dst) in [
        ("स्स्फ", "स्फ"), ("व्व्र", "व्र"), ("व्वै", "वै"), ("व्वा", "वा"), ("व्वे", "वे"), ("व्वो", "वो"),
        ("व्वि", "वि"), ("व्वी", "वी"), ("व्वृ", "वृ"), ("व्वद", "वद"), ("व्वज्र", "वज्र"), ("व्वर्", "वर्"),
        ("र्व्व", "र्व"), ("र्द्ध", "र्ध"), ("र्म्म", "र्म"), ("र्न्न", "र्न"), ("र्य्य", "र्य"), ("र्त्त", "र्त"),
        ("र्द्दी", "र्दी"), ("र्द्द", "र्द"), ("क्लृ", "कॢ"),
    ] { s = s.replace(src, dst); }
    re_multi_space().replace_all(&s, " ").trim().to_string()
}

fn vowel_family_deva(c: char) -> &'static str {
    match c {
        'अ' | 'आ' => "a",
        'इ' | 'ई' => "i",
        'उ' | 'ऊ' => "u",
        'ऋ' | 'ॠ' => "r",
        'ऌ' | 'ॡ' => "l",
        'ए' => "e",
        'ऐ' => "ai",
        'ओ' => "o",
        'औ' => "au",
        _ => "a",
    }
}
fn is_deva_vowel(c: char) -> bool { matches!(c, 'अ'|'आ'|'इ'|'ई'|'उ'|'ऊ'|'ऋ'|'ॠ'|'ऌ'|'ॡ'|'ए'|'ऐ'|'ओ'|'औ') }
fn stop_norm_deva(c: char) -> char {
    match c { 'ख'=>'क','घ'=>'ग','छ'=>'च','झ'=>'ज','ठ'=>'ट','ढ'=>'ड','ण'=>'न','ञ'=>'न','ङ'=>'न','थ'=>'त','ध'=>'द','फ'=>'प','भ'=>'ब','श'=>'स','ष'=>'स','ळ'=>'ड', _=>c }
}

pub fn extract_sb_syllables(text: &str, source: &str) -> Vec<SbSyllable> {
    let clean = if source == "weber" { strip_weber_footnotes(text) } else { normalize_kanva_mula_for_sb(&strip_shri_pratika(text)) };
    let lets = split_vyanjanas_and_svaras(&clean);
    let mut syls: Vec<SbSyllable> = Vec::new();
    let mut onset = String::new();
    let mut i: usize = 0;
    let n = lets.len();
    let yv = yogavaahas();
    let ps = pauses();
    while i < n {
        let lt = &lets[i];
        if lt.is_empty() { i += 1; continue; }
        let Some(first) = lt.chars().next() else { i += 1; continue; };
        if is_deva_vowel(first) {
            let mut raw_parts: Vec<String> = vec![lt.clone()];
            let mut has_g = lt.contains(WEBER_SVARITA_ANTE);
            let mut has_h = lt.contains(SB_UDATTA_DROP) || lt.contains(SB_END_DROP);
            let mut j = i + 1;
            while j < n {
                let lj = &lets[j];
                let Some(fj) = lj.chars().next() else { break; };
                if yv.contains(&fj) || fj == SB_UDATTA_DROP || fj == SB_END_DROP || fj == WEBER_SVARITA_ANTE {
                    raw_parts.push(lj.clone());
                    if lj.contains(WEBER_SVARITA_ANTE) { has_g = true; }
                    if lj.contains(SB_UDATTA_DROP) || lj.contains(SB_END_DROP) { has_h = true; }
                    j += 1;
                } else { break; }
            }
            let mut k = j;
            let mut before_pause = false;
            while k < n {
                let lk = &lets[k];
                let Some(fk) = lk.chars().next() else { k += 1; continue; };
                if is_deva_vowel(fk) { break; }
                if lk.chars().any(|c| ps.contains(&c)) { before_pause = true; break; }
                k += 1;
            }
            let v0 = sanscript::accent::strip_accents(lt).chars().next().unwrap_or('अ');
            let vf = vowel_family_deva(v0).to_string();
            let mut c_norm: String = onset.chars().map(stop_norm_deva).collect();
            let mut collapsed = String::new();
            for ch in c_norm.chars() {
                if collapsed.chars().last() == Some(ch) { continue; }
                collapsed.push(ch);
            }
            c_norm = collapsed;
            let raw_joined = raw_parts.concat();
            if raw_joined.contains(&format!("{}{}", SB_END_DROP, SB_END_DROP)) { has_g = true; }
            let mk = if source == "weber" {
                if has_g { "G".to_string() } else if has_h { "H".to_string() } else { String::new() }
            } else if has_h || has_g { "H".to_string() } else { String::new() };
            syls.push(SbSyllable { key: (c_norm, vf), mark: mk, before_pause, raw: raw_joined });
            onset.clear();
            i = j;
        } else {
            let cons: String = lt.chars().filter(|c| ('\u{0915}'..='\u{0939}').contains(c)).collect();
            if !cons.is_empty() { onset.push_str(&cons); }
            i += 1;
        }
    }
    syls
}

/// Deterministically project US syllable marks (``U``/``S``/``""``) to ŚB marks.
pub fn us_marks_to_sb_marks(us_marks: &[String], style: &str, next_first_mark: Option<&str>) -> Vec<String> {
    let n = us_marks.len();
    let mut out: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let cur = us_marks[i].as_str();
        let nxt: Option<&str> = if i + 1 < n { Some(us_marks[i + 1].as_str()) } else { next_first_mark };
        let mk = if nxt == Some("S") {
            if style == "weber" { "G" } else { "H" }
        } else if cur == "U" && (nxt == Some("") || nxt.is_none()) {
            "H"
        } else {
            ""
        };
        out.push(mk.to_string());
    }
    out
}

pub fn format_padapatha_block(items: &[PadapathaItem]) -> String {
    let n_vyat = items.iter().filter(|it| it.vyat).count() as i32;
    let hdr = format_padapatha_summary(n_vyat, items.len() as i32, None);
    let mut lines: Vec<String> = Vec::new();
    for it in items {
        if it.vyat {
            lines.push(format!("- {} → **{}** ({})", it.ar, it.r#ref, it.prov));
        } else {
            lines.push(format!("- {} ({})", it.r#ref, it.prov));
        }
    }
    format!("<details><summary>{}</summary>\n\n{}\n</details>", hdr, lines.join("\n"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SbSylAudit {
    pub vp_syl_idx: usize,
    pub token: String,
    pub us_mark: String,
    pub exp_weber: String,
    pub exp_shri: String,
    pub act_weber: Option<String>,
    pub act_shri: Option<String>,
    pub weber_ok: Option<bool>,
    pub shri_ok: Option<bool>,
    pub pada_indices: Vec<usize>,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct SbAuditReport {
    pub syllables: Vec<SbSylAudit>,
    pub disagree_pada_indices: Vec<usize>,
    pub weber_only_pada_indices: Vec<usize>,
    pub shri_only_pada_indices: Vec<usize>,
    pub unmapped_vp_syllables: Vec<(String, usize)>,
    pub unflagged_vyatyasta_padas: Vec<usize>,
    pub possibly_spurious_vyatyasta_padas: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct SbFileUpdateReport {
    pub md_path: String,
    pub updated_keys: Vec<String>,
    pub preserved_us_keys: Vec<String>,
    pub validation_issues: Vec<AccentValidationIssue>,
    pub reconcile_logs: Vec<String>,
    pub preserved_reconcile_logs: Vec<String>,
    pub wrote: bool,
}

pub fn align_key_sequences(
    src_keys: &[(String, String)],
    dst_keys: &[(String, String)],
) -> HashMap<usize, usize> {
    let mut mapping = HashMap::new();
    for op in get_opcodes(src_keys, dst_keys) {
        if op.tag == "equal" {
            for o in 0..(op.i2 - op.i1) {
                mapping.insert(op.i1 + o, op.j1 + o);
            }
        } else if op.tag == "replace" && (op.i2 - op.i1) == (op.j2 - op.j1) {
            let span = op.i2 - op.i1;
            for o in 0..span {
                if src_keys[op.i1 + o].1 == dst_keys[op.j1 + o].1 || span <= 2 {
                    mapping.insert(op.i1 + o, op.j1 + o);
                }
            }
        }
    }
    mapping
}

struct VpMarksComputed {
    vp_pieces: Vec<VpPiece>,
    ref_marks: Vec<String>,
    ar_marks: Vec<String>,
    pada_map: Vec<Vec<usize>>,
    unmapped: Vec<(String, usize)>,
}

fn compute_vp_syllable_marks(
    vp_clean: &str,
    items: &[PadapathaItem],
    weber_syls: &[SbSyllable],
    shri_syls: &[SbSyllable],
) -> VpMarksComputed {
    let vp_pieces = extract_vp_pieces(vp_clean);
    let (pp_keys, pp_meta, pp_refs, pp_ars) = flatten_pp_syllables(items);
    let vp_keys: Vec<(String, String)> = vp_pieces
        .iter()
        .flat_map(|pc| pc.keys.iter().cloned())
        .collect();
    let vp_meta: Vec<(usize, usize)> = vp_pieces
        .iter()
        .enumerate()
        .flat_map(|(pi, pc)| (0..pc.keys.len()).map(move |si| (pi, si)))
        .collect();
    let member_starts = pp_member_starts(items);
    let pc_syl_sources = map_pp_to_vp_syllables(
        vp_clean,
        &vp_pieces,
        &pp_keys,
        &pp_meta,
        &vp_keys,
        &vp_meta,
        &member_starts,
    );

    let w_keys: Vec<(String, String)> = weber_syls.iter().map(|s| s.key.clone()).collect();
    let s_keys: Vec<(String, String)> = shri_syls.iter().map(|s| s.key.clone()).collect();
    let vp_to_weber = if !weber_syls.is_empty() {
        align_key_sequences(&vp_keys, &w_keys)
    } else {
        HashMap::new()
    };
    let vp_to_shri = if !shri_syls.is_empty() {
        align_key_sequences(&vp_keys, &s_keys)
    } else {
        HashMap::new()
    };

    let mut ref_marks = Vec::new();
    let mut ar_marks = Vec::new();
    let mut pada_map = Vec::new();
    let mut unmapped = Vec::new();

    let eff_ars: Vec<String> = (0..pp_refs.len())
        .map(|k| {
            if items[pp_meta[k].0].vyat {
                pp_ars[k].clone()
            } else {
                pp_refs[k].clone()
            }
        })
        .collect();

    let mut flat_idx = 0usize;
    for (pi, pc) in vp_pieces.iter().enumerate() {
        let next_starts_av = pi + 1 < vp_pieces.len()
            && vp_pieces[pi + 1].old.starts_with('ऽ')
            && no_punct_between(vp_clean, pc.end, vp_pieces[pi + 1].start);
        for (vsi, srcs) in pc_syl_sources[pi].iter().enumerate() {
            if srcs.is_empty() {
                unmapped.push((pc.old.clone(), vsi));
                ref_marks.push(String::new());
                ar_marks.push(String::new());
                pada_map.push(Vec::new());
                flat_idx += 1;
                continue;
            }
            let src = &srcs[0];
            if src.len() == 1 {
                let pp_si = src[0];
                let (ii, si) = pp_meta[pp_si];
                if skip_elided_avagraha_lead(pc, &items[ii], si, vsi) {
                    ref_marks.push(String::new());
                    ar_marks.push(String::new());
                    pada_map.push(vec![ii]);
                } else {
                    ref_marks.push(pp_refs[pp_si].clone());
                    ar_marks.push(if items[ii].vyat {
                        pp_ars[pp_si].clone()
                    } else {
                        pp_refs[pp_si].clone()
                    });
                    pada_map.push(vec![ii]);
                }
            } else {
                let s1 = src[src.len() - 2];
                let s2 = src[src.len() - 1];
                let extra_prev = &src[..src.len() - 2];
                let (i1, _) = pp_meta[s1];
                let (i2, si2) = pp_meta[s2];
                let mut prev_has_svarita_cue = false;
                if flat_idx > 0 {
                    if let Some(&pw) = vp_to_weber.get(&(flat_idx - 1)) {
                        let wm = weber_syls[pw].mark.as_str();
                        if wm == "G"
                            || (wm == "H"
                                && !weber_syls[pw].before_pause
                                && matches!(ref_marks[flat_idx - 1].as_str(), "" | "S"))
                        {
                            prev_has_svarita_cue = true;
                        }
                    } else if let Some(&ps) = vp_to_shri.get(&(flat_idx - 1)) {
                        if shri_syls[ps].mark == "H"
                            && matches!(ref_marks[flat_idx - 1].as_str(), "" | "S")
                        {
                            prev_has_svarita_cue = true;
                        }
                    }
                }
                let (_, r_mk) = merged_valid_marks(
                    &pp_refs,
                    &pp_keys,
                    pc,
                    vsi,
                    s1,
                    s2,
                    next_starts_av,
                    true,
                    prev_has_svarita_cue,
                    si2 == 0,
                    extra_prev,
                );
                let (_, a_mk) = merged_valid_marks(
                    &eff_ars,
                    &pp_keys,
                    pc,
                    vsi,
                    s1,
                    s2,
                    next_starts_av,
                    true,
                    prev_has_svarita_cue,
                    si2 == 0,
                    extra_prev,
                );
                ref_marks.push(r_mk);
                ar_marks.push(a_mk);
                if i1 != i2 {
                    pada_map.push(vec![i1, i2]);
                } else {
                    pada_map.push(vec![i1]);
                }
            }
            flat_idx += 1;
        }
    }

    VpMarksComputed {
        vp_pieces,
        ref_marks,
        ar_marks,
        pada_map,
        unmapped,
    }
}

pub fn build_sb_vp_from_padapatha(
    vp_clean_hyphenated: &str,
    items: &[PadapathaItem],
    weber_text: &str,
    shri_text: &str,
    orig_summary: &str,
) -> (String, String, Vec<(String, usize)>) {
    let weber_syls = if !weber_text.is_empty() {
        extract_sb_syllables(weber_text, "weber")
    } else {
        Vec::new()
    };
    let shri_syls = if !shri_text.is_empty() {
        extract_sb_syllables(shri_text, "shri")
    } else {
        Vec::new()
    };
    let comp = compute_vp_syllable_marks(vp_clean_hyphenated, items, &weber_syls, &shri_syls);

    let mut piece_offsets = Vec::with_capacity(comp.vp_pieces.len());
    let mut cur = 0usize;
    for pc in &comp.vp_pieces {
        piece_offsets.push(cur);
        cur += pc.keys.len();
    }

    let mut out = vp_clean_hyphenated.to_string();
    for pi in (0..comp.vp_pieces.len()).rev() {
        let pc = &comp.vp_pieces[pi];
        if pc.is_sug {
            continue;
        }
        let off = piece_offsets[pi];
        let n_syl = pc.keys.len();
        let r_slice = &comp.ref_marks[off..off + n_syl];
        let a_slice = &comp.ar_marks[off..off + n_syl];
        let has_solid_vyat = (0..n_syl).any(|si| {
            comp.pada_map[off + si]
                .iter()
                .any(|&ii| items[ii].vyat && items[ii].solid)
        });
        let new_tok = apply_marks_to_token(&pc.old, r_slice).unwrap_or_else(|_| pc.old.clone());
        let rep = if has_solid_vyat && a_slice != r_slice {
            let old_tok = apply_marks_to_token(&pc.old, a_slice).unwrap_or_else(|_| pc.old.clone());
            format!("[[{old_tok}|{new_tok}]]")
        } else {
            new_tok
        };
        if rep != pc.old {
            out.replace_range(pc.start..pc.end, &rep);
        }
    }

    let n_vyat = items.iter().filter(|it| it.vyat).count() as i32;
    let new_summary = format_suggested_vp_summary(orig_summary, n_vyat, items.len() as i32);
    (new_summary, out, comp.unmapped)
}

pub fn audit_padapatha_against_sb(
    vp_clean_hyphenated: &str,
    items: &[PadapathaItem],
    weber_text: &str,
    shri_text: &str,
    next_first_mark: Option<&str>,
) -> SbAuditReport {
    let weber_syls = if !weber_text.is_empty() {
        extract_sb_syllables(weber_text, "weber")
    } else {
        Vec::new()
    };
    let shri_syls = if !shri_text.is_empty() {
        extract_sb_syllables(shri_text, "shri")
    } else {
        Vec::new()
    };
    let comp = compute_vp_syllable_marks(vp_clean_hyphenated, items, &weber_syls, &shri_syls);

    let vp_keys: Vec<(String, String)> = comp
        .vp_pieces
        .iter()
        .flat_map(|pc| pc.keys.iter().cloned())
        .collect();
    let vp_tokens: Vec<String> = comp
        .vp_pieces
        .iter()
        .flat_map(|pc| std::iter::repeat(pc.old.clone()).take(pc.keys.len()))
        .collect();

    let exp_weber = us_marks_to_sb_marks(&comp.ref_marks, "weber", next_first_mark);
    let exp_shri = us_marks_to_sb_marks(&comp.ref_marks, "shri", next_first_mark);

    let w_keys: Vec<(String, String)> = weber_syls.iter().map(|s| s.key.clone()).collect();
    let s_keys: Vec<(String, String)> = shri_syls.iter().map(|s| s.key.clone()).collect();
    let vp_to_weber = if !weber_syls.is_empty() {
        align_key_sequences(&vp_keys, &w_keys)
    } else {
        HashMap::new()
    };
    let vp_to_shri = if !shri_syls.is_empty() {
        align_key_sequences(&vp_keys, &s_keys)
    } else {
        HashMap::new()
    };

    let mut audits = Vec::new();
    let mut disagree_padas = BTreeSet::new();
    let mut disagree_syl_targets: Vec<Vec<usize>> = Vec::new();
    let mut weber_only_padas = BTreeSet::new();
    let mut shri_only_padas = BTreeSet::new();
    let n = comp.ref_marks.len();

    for idx in 0..n {
        let ew = &exp_weber[idx];
        let es = &exp_shri[idx];
        let wi = vp_to_weber.get(&idx).copied();
        let si = vp_to_shri.get(&idx).copied();
        let aw = wi.map(|w| weber_syls[w].mark.clone());
        let as_ = si.map(|s| shri_syls[s].mark.clone());

        let wi_next = if idx + 1 < n { vp_to_weber.get(&(idx + 1)).copied() } else { None };
        let si_next = if idx + 1 < n { vp_to_shri.get(&(idx + 1)).copied() } else { None };
        let cross_word_uu = idx + 1 < n
            && comp.ref_marks[idx] == "U"
            && comp.ref_marks[idx + 1] == "U"
            && comp.pada_map[idx] != comp.pada_map[idx + 1];
        let w_pause_u = wi.is_some_and(|w_i| {
            comp.ref_marks[idx] == "U"
                && (weber_syls[w_i].before_pause
                    || (cross_word_uu
                        && wi_next.is_some_and(|wn| exp_weber[idx + 1] == "H" && weber_syls[wn].mark == "H")))
        });
        let s_pause_u = si.is_some_and(|s_i| {
            comp.ref_marks[idx] == "U"
                && (shri_syls[s_i].before_pause
                    || (cross_word_uu
                        && si_next.is_some_and(|sn| exp_shri[idx + 1] == "H" && shri_syls[sn].mark == "H")))
        });

        let (w_ok, s_ok) = if idx == n - 1 && next_first_mark.is_none() {
            let wo = aw.as_deref().map(|a| {
                a == ew
                    || (comp.ref_marks[idx] == "U" && matches!(a, "H" | "" | "G"))
                    || (matches!(comp.ref_marks[idx].as_str(), "" | "S") && matches!(a, "" | "G"))
            });
            let so = as_.as_deref().map(|a| {
                a == es
                    || (comp.ref_marks[idx] == "U" && matches!(a, "H" | ""))
                    || (matches!(comp.ref_marks[idx].as_str(), "" | "S") && matches!(a, "" | "H"))
            });
            (wo, so)
        } else if idx == n - 1 && next_first_mark == Some("S") {
            let wo = aw.as_deref().map(|a| {
                matches!(a, "G" | "") || (comp.ref_marks[idx] == "U" && a == "H")
            });
            let so = as_.as_deref().map(|a| {
                a == es
                    || (matches!(comp.ref_marks[idx].as_str(), "" | "S") && a.is_empty())
                    || (s_pause_u && a == "H")
            });
            (wo, so)
        } else {
            let pre_su_kampa = idx + 2 < n
                && comp.ref_marks[idx + 1] == "S"
                && comp.pada_map[idx + 1].len() >= 2
                && comp.ref_marks[idx + 2] == "U";
            let at_su_kampa = comp.ref_marks[idx] == "S"
                && comp.pada_map[idx].len() >= 2
                && idx + 1 < n
                && comp.ref_marks[idx + 1] == "U";
            let wo = aw.as_deref().map(|a| {
                a == ew
                    || (w_pause_u && a == "H")
                    || (pre_su_kampa && matches!(a, "G" | ""))
                    || (at_su_kampa && matches!(a, "" | "H"))
            });
            let so = as_.as_deref().map(|a| {
                a == es
                    || (s_pause_u && a == "H")
                    || (pre_su_kampa && matches!(a, "H" | ""))
                    || (at_su_kampa && matches!(a, "" | "H"))
            });
            (wo, so)
        };

        let status = match (w_ok, s_ok) {
            (None, None) => "unaligned",
            (Some(true), Some(true)) => "both_ok",
            (Some(true), None) | (Some(true), Some(false)) => "weber_ok",
            (None | Some(false), Some(true)) => "shri_ok",
            _ => "both_disagree",
        };

        let p_idxs = &comp.pada_map[idx];
        if status == "both_disagree" {
            let mut target_padas = p_idxs.clone();
            if idx + 1 < n && !comp.pada_map[idx + 1].is_empty() {
                if ew == "G" || aw.as_deref() == Some("G") {
                    target_padas = comp.pada_map[idx + 1].clone();
                } else if comp.ar_marks[idx] == comp.ref_marks[idx]
                    && comp.ar_marks[idx + 1] != comp.ref_marks[idx + 1]
                {
                    let alt_ew = us_marks_to_sb_marks(
                        &[comp.ref_marks[idx].clone()],
                        "weber",
                        Some(&comp.ar_marks[idx + 1]),
                    );
                    let alt_es = us_marks_to_sb_marks(
                        &[comp.ref_marks[idx].clone()],
                        "shri",
                        Some(&comp.ar_marks[idx + 1]),
                    );
                    if aw.as_deref() == Some(alt_ew[0].as_str())
                        || as_.as_deref() == Some(alt_es[0].as_str())
                    {
                        target_padas = comp.pada_map[idx + 1].clone();
                    }
                }
            }
            for &p in &target_padas {
                disagree_padas.insert(p);
            }
            disagree_syl_targets.push(target_padas);
        } else if status == "weber_ok" && s_ok == Some(false) {
            for &p in p_idxs {
                weber_only_padas.insert(p);
            }
        } else if status == "shri_ok" && w_ok == Some(false) {
            for &p in p_idxs {
                shri_only_padas.insert(p);
            }
        }

        audits.push(SbSylAudit {
            vp_syl_idx: idx,
            token: vp_tokens[idx].clone(),
            us_mark: comp.ref_marks[idx].clone(),
            exp_weber: ew.clone(),
            exp_shri: es.clone(),
            act_weber: aw,
            act_shri: as_,
            weber_ok: w_ok,
            shri_ok: s_ok,
            pada_indices: p_idxs.clone(),
            status: status.to_string(),
        });
    }

    let flagged_vyat: BTreeSet<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.vyat)
        .map(|(i, _)| i)
        .collect();
    let mut unflagged_set = BTreeSet::new();
    for tp in &disagree_syl_targets {
        if !tp.iter().any(|p| flagged_vyat.contains(p)) {
            for &p in tp {
                unflagged_set.insert(p);
            }
        }
    }
    let spurious: Vec<usize> = flagged_vyat.difference(&disagree_padas).copied().collect();

    SbAuditReport {
        syllables: audits,
        disagree_pada_indices: disagree_padas.into_iter().collect(),
        weber_only_pada_indices: weber_only_padas.into_iter().collect(),
        shri_only_pada_indices: shri_only_padas.into_iter().collect(),
        unmapped_vp_syllables: comp.unmapped,
        unflagged_vyatyasta_padas: unflagged_set.into_iter().collect(),
        possibly_spurious_vyatyasta_padas: spurious,
    }
}

pub(crate) struct VpClusterInternal {
    pub subidx: usize,
    pub vp_match: Option<details_common::DetailBlock>,
    pub weber_text: String,
    pub shri_text: String,
    pub insert_pos: usize,
    pub existing_pp_match: Option<details_common::DetailBlock>,
    pub mula_match: Option<details_common::DetailBlock>,
    pub mula_header: String,
}

fn sb_translation_summaries() -> &'static [&'static str] {
    &[
        "Eggeling",
        "C R Swaminathan",
        "Gemini 3.8 Flash",
        "Keith",
        "Griffith",
        "Wilson",
        "Whitney",
        "En - सिद्धार्थः",
    ]
}

pub(crate) fn extract_vp_clusters_for_update(part: &str) -> Vec<VpClusterInternal> {
    let dmatches = details_common::parse_details(part, None, false, true, false, true).unwrap_or_default();
    let mut clusters = Vec::new();
    let mut subidx = 0usize;
    let trans = sb_translation_summaries();

    for (i, m) in dmatches.iter().enumerate() {
        if !m.title.starts_with("विश्वास-प्रस्तुतिः") {
            continue;
        }
        let mut weber_text = String::new();
        let mut shri_text = String::new();
        let mut mula_hdr = "मूलम् - श्रीधरादि".to_string();
        let mut insert_pos = m.end;
        let mut k = i + 1;
        while k < dmatches.len()
            && (dmatches[k].title.starts_with("विश्वास-टिप्पनी")
                || trans.contains(&dmatches[k].title.as_str()))
        {
            insert_pos = dmatches[k].end;
            k += 1;
        }
        while k < dmatches.len() {
            let sum_k = dmatches[k].title.as_str();
            if sum_k.starts_with("मूलम्") && !sum_k.contains("Makoto") {
                if sum_k.contains("Weber") && weber_text.is_empty() {
                    weber_text = dmatches[k].body.clone();
                } else if (sum_k.contains("श्रीधरादि")
                    || matches!(
                        sum_k,
                        "मूलम्"
                            | "मूलम् - काण्वम्"
                            | "मूलम् - काण्व-ब्राह्मणम्"
                            | "मूलम् - माध्यन्दिनम्"
                            | "मूलम् - माध्यन्दिन-ब्राह्मणम्"
                    ))
                    && shri_text.is_empty()
                {
                    shri_text = dmatches[k].body.clone();
                    mula_hdr = sum_k.to_string();
                }
                insert_pos = dmatches[k].end;
                k += 1;
            } else {
                break;
            }
        }
        let existing_pp = if k < dmatches.len() && dmatches[k].title.starts_with("पद-पाठः (यान्त्रिकः") {
            Some(dmatches[k].clone())
        } else {
            None
        };
        clusters.push(VpClusterInternal {
            subidx,
            vp_match: Some(m.clone()),
            weber_text,
            shri_text,
            insert_pos,
            existing_pp_match: existing_pp,
            mula_match: None,
            mula_header: mula_hdr,
        });
        subidx += 1;
    }

    if clusters.is_empty() {
        for (i, m) in dmatches.iter().enumerate() {
            if matches!(
                m.title.as_str(),
                "मूलम्" | "मूलम् - काण्वम्" | "मूलम् - काण्व-ब्राह्मणम्"
            ) {
                let existing_pp = if i + 1 < dmatches.len()
                    && dmatches[i + 1].title.starts_with("पद-पाठः (यान्त्रिकः")
                {
                    Some(dmatches[i + 1].clone())
                } else {
                    None
                };
                clusters.push(VpClusterInternal {
                    subidx: 0,
                    vp_match: None,
                    weber_text: String::new(),
                    shri_text: m.body.clone(),
                    insert_pos: m.end,
                    existing_pp_match: existing_pp,
                    mula_match: Some(m.clone()),
                    mula_header: m.title.clone(),
                });
                break;
            }
        }
    }
    clusters
}

fn extract_non_managed_blocks(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for m in details_common::parse_details(text, None, false, false, false, true).unwrap_or_default() {
        let hdr = m.title.as_str();
        if hdr.starts_with("विश्वास-प्रस्तुतिः")
            || hdr.starts_with("पद-पाठः (यान्त्रिकः")
            || hdr.starts_with("सर्वाष् टीकाः")
            || hdr.starts_with("सर्वा अवतारिकाः")
        {
            continue;
        }
        let raw = if hdr == "मूलम्" && m.attrs.to_lowercase().split_whitespace().any(|t| t == "open") {
            format!("<details><summary>{}</summary>{}</details>", m.title_raw, m.body_raw)
        } else {
            m.raw
        };
        out.push((hdr.to_string(), raw));
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KandikaKey {
    Heading(String),
    Indexed(String, usize),
}

pub fn apply_sb_kandika_updates(
    md_path: &Path,
    kandika_map: &BTreeMap<KandikaKey, (Option<String>, Vec<PadapathaItem>)>,
    preserve_existing_us: bool,
    dry_run: bool,
    strict: bool,
) -> Result<SbFileUpdateReport, String> {
    let orig_txt = std::fs::read_to_string(md_path).map_err(|e| e.to_string())?;
    if kandika_map.is_empty() {
        return Ok(SbFileUpdateReport {
            md_path: md_path.to_string_lossy().into_owned(),
            updated_keys: Vec::new(),
            preserved_us_keys: Vec::new(),
            validation_issues: Vec::new(),
            reconcile_logs: Vec::new(),
            preserved_reconcile_logs: Vec::new(),
            wrote: false,
        });
    }
    let parts = section_helper::split_raw_sections(
        &orig_txt, 2, None, None, true, false, false, true, false,
    )
    .map_err(|e| e.to_string())?;
    let mut lead_counts: HashMap<String, usize> = HashMap::new();
    for sec in &parts {
        let nt = sec.normalized_title();
        if sec.level > 0 && !nt.is_empty() {
            let lead = nt.split_whitespace().next().unwrap_or("").to_string();
            *lead_counts.entry(lead).or_insert(0) += 1;
        }
    }

    let mut matched_map_keys = BTreeSet::new();
    let mut updated_keys = Vec::new();
    let mut preserved_us_keys = Vec::new();
    let mut preserved_vp_literals = Vec::new();
    let mut out_parts = Vec::new();
    let mut check_parts = Vec::new();

    for sec in &parts {
        let part = &sec.raw;
        let norm_hdr = sec.normalized_title();
        if sec.level == 0 || norm_hdr.is_empty() {
            out_parts.push(part.clone());
            check_parts.push(part.clone());
            continue;
        }
        let lead = norm_hdr.split_whitespace().next().unwrap_or("").to_string();
        let lead_unique = lead != norm_hdr && lead_counts.get(&lead).copied().unwrap_or(0) == 1;
        let clusters = extract_vp_clusters_for_update(part);
        if clusters.len() > 1
            && (kandika_map.contains_key(&KandikaKey::Heading(norm_hdr.clone()))
                || (lead_unique && kandika_map.contains_key(&KandikaKey::Heading(lead.clone()))))
        {
            return Err(format!("Ambiguous section key in {}: multi-VP section", md_path.display()));
        }

        let cmap = md_curation::charmap::CharMap::new(part);
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        let mut check_edits: Vec<(usize, usize, String)> = Vec::new();

        for cl in &clusters {
            let candidates = [
                Some(KandikaKey::Indexed(norm_hdr.clone(), cl.subidx)),
                if lead_unique { Some(KandikaKey::Indexed(lead.clone(), cl.subidx)) } else { None },
                if clusters.len() == 1 { Some(KandikaKey::Heading(norm_hdr.clone())) } else { None },
                if clusters.len() == 1 && lead_unique { Some(KandikaKey::Heading(lead.clone())) } else { None },
            ];
            let map_key = candidates
                .into_iter()
                .flatten()
                .find(|k| kandika_map.contains_key(k));

            let Some(mk) = map_key else {
                if cl.existing_pp_match.is_some() {
                    if let Some(ref vp_m) = cl.vp_match {
                        if has_us_accents(&vp_m.body_raw) {
                            let open_attr = if vp_m.attrs.to_lowercase().split_whitespace().any(|t| t == "open") {
                                " open"
                            } else {
                                ""
                            };
                            check_edits.push((
                                cmap.byte_index(vp_m.start),
                                cmap.byte_index(vp_m.end),
                                format!("<details{open_attr}><summary>विश्वास-प्रस्तुतिः (स्वराः पूर्याः)</summary>{}</details>", vp_m.body_raw),
                            ));
                        }
                    }
                }
                continue;
            };

            matched_map_keys.insert(mk.clone());
            let key_label = if clusters.len() > 1 {
                format!("{norm_hdr}[{}]", cl.subidx)
            } else {
                norm_hdr.clone()
            };
            let (ref vp_clean_opt, ref items) = kandika_map[&mk];
            if items.is_empty() {
                return Err(format!("Empty padapāṭha specification for {key_label:?} in {}", md_path.display()));
            }
            let pp_block = format_padapatha_block(items);
            let existing_vp_has_us = cl.vp_match.as_ref().is_some_and(|v| has_us_accents(&v.body_raw));

            if let Some(ref vp_m) = cl.vp_match {
                if (preserve_existing_us || vp_clean_opt.is_none()) && existing_vp_has_us {
                    preserved_us_keys.push(key_label.clone());
                    preserved_vp_literals.push(vp_m.raw.clone());
                    let open_attr = if vp_m.attrs.to_lowercase().split_whitespace().any(|t| t == "open") {
                        " open"
                    } else {
                        ""
                    };
                    check_edits.push((
                        cmap.byte_index(vp_m.start),
                        cmap.byte_index(vp_m.end),
                        format!("<details{open_attr}><summary>विश्वास-प्रस्तुतिः (स्वराः पूर्याः)</summary>{}</details>", vp_m.body_raw),
                    ));
                } else {
                    let vp_clean = vp_clean_opt.as_deref().ok_or_else(|| {
                        format!("vp_clean_hyphenated is required for {key_label:?} in {}", md_path.display())
                    })?;
                    let (mut vp_sum, vp_acc, unmapped) = build_sb_vp_from_padapatha(
                        vp_clean,
                        items,
                        &cl.weber_text,
                        &cl.shri_text,
                        &vp_m.title,
                    );
                    if !unmapped.is_empty() {
                        return Err(format!("Unmapped syllables in {key_label:?}: {unmapped:?}"));
                    }
                    let mula_has_accents = cl.weber_text.contains('\u{1cd8}')
                        || cl.shri_text.contains('\u{1cd8}')
                        || cl.weber_text.contains('\u{0951}')
                        || cl.shri_text.contains('\u{0951}')
                        || cl.weber_text.contains('\u{0957}');
                    if !mula_has_accents {
                        vp_sum = format_filled_vp_summary(&vp_m.title, 0, items.len() as i32, false);
                    }
                    let open_attr = if vp_m.attrs.to_lowercase().split_whitespace().any(|t| t == "open") {
                        " open"
                    } else {
                        ""
                    };
                    let new_vp = format!("<details{open_attr}><summary>{vp_sum}</summary>\n\n{vp_acc}\n</details>");
                    edits.push((cmap.byte_index(vp_m.start), cmap.byte_index(vp_m.end), new_vp.clone()));
                    check_edits.push((cmap.byte_index(vp_m.start), cmap.byte_index(vp_m.end), new_vp));
                }
            } else {
                let vp_clean = vp_clean_opt.as_deref().ok_or_else(|| {
                    format!("vp_clean_hyphenated is required for {key_label:?} in {}", md_path.display())
                })?;
                let (mut vp_sum, vp_acc, unmapped) = build_sb_vp_from_padapatha(
                    vp_clean,
                    items,
                    &cl.weber_text,
                    &cl.shri_text,
                    "विश्वास-प्रस्तुतिः",
                );
                if !unmapped.is_empty() {
                    return Err(format!("Unmapped syllables in {key_label:?}: {unmapped:?}"));
                }
                let mula_has_accents = cl.weber_text.contains('\u{1cd8}')
                    || cl.shri_text.contains('\u{1cd8}')
                    || cl.weber_text.contains('\u{0951}')
                    || cl.shri_text.contains('\u{0951}')
                    || cl.weber_text.contains('\u{0957}');
                if !mula_has_accents {
                    vp_sum = format_filled_vp_summary("विश्वास-प्रस्तुतिः", 0, items.len() as i32, false);
                }
                let mula_m = cl.mula_match.as_ref().unwrap();
                let rep_span = format!(
                    "<details open><summary>{vp_sum}</summary>\n\n{vp_acc}\n</details>\n\n<details><summary>{}</summary>{}</details>",
                    mula_m.title, mula_m.body_raw
                );
                edits.push((cmap.byte_index(mula_m.start), cmap.byte_index(mula_m.end), rep_span.clone()));
                check_edits.push((cmap.byte_index(mula_m.start), cmap.byte_index(mula_m.end), rep_span));
            }

            if let Some(ref epp) = cl.existing_pp_match {
                let b_s = cmap.byte_index(epp.start);
                let b_e = cmap.byte_index(epp.end);
                edits.push((b_s, b_e, pp_block.clone()));
                check_edits.push((b_s, b_e, pp_block));
            } else {
                let b_ins = cmap.byte_index(cl.insert_pos);
                let ins = format!("\n\n{pp_block}");
                edits.push((b_ins, b_ins, ins.clone()));
                check_edits.push((b_ins, b_ins, ins));
            }
            updated_keys.push(key_label);
        }

        let apply_edits = |base: &str, mut es: Vec<(usize, usize, String)>| -> String {
            if es.is_empty() {
                return base.to_string();
            }
            es.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
            let mut out = base.to_string();
            for (s, e, rep) in es {
                out.replace_range(s..e, &rep);
            }
            out
        };
        out_parts.push(apply_edits(part, edits));
        check_parts.push(apply_edits(part, check_edits));
    }

    if matched_map_keys.len() < kandika_map.len() {
        return Err(format!("Unmatched kandika_map keys in {}", md_path.display()));
    }

    let new_txt = out_parts.concat();
    let check_txt = check_parts.concat();
    if extract_non_managed_blocks(&orig_txt) != extract_non_managed_blocks(&new_txt) {
        return Err(format!("Non-managed details blocks were modified while updating {}", md_path.display()));
    }
    for lit in &preserved_vp_literals {
        if !new_txt.contains(lit) {
            return Err(format!("Preserved US-accented VP block was modified in {}", md_path.display()));
        }
    }

    let issues = validate_accented_markdown_auto(&new_txt);
    let empty_set = HashSet::new();
    let (rec_txt, mut rec_logs) = reconcile_markdown_blocks(&check_txt, &empty_set, true, None, true, true, false, false, 1);
    if rec_txt != check_txt && rec_logs.is_empty() {
        rec_logs.push("reconciler modified text without log entries".to_string());
    }
    let mut preserved_rec_logs = Vec::new();
    if !preserved_us_keys.is_empty() {
        let (_, full_logs) = reconcile_markdown_blocks(&new_txt, &empty_set, true, None, true, true, false, false, 1);
        for lg in full_logs {
            if !rec_logs.contains(&lg) {
                preserved_rec_logs.push(lg);
            }
        }
    }

    if strict && (!issues.is_empty() || !rec_logs.is_empty()) {
        return Err(format!(
            "Refusing to write {}: {} validation issue(s), {} reconciler diff(s)",
            md_path.display(),
            issues.len(),
            rec_logs.len()
        ));
    }

    let mut wrote = false;
    if !dry_run {
        std::fs::write(md_path, &new_txt).map_err(|e| e.to_string())?;
        wrote = true;
    }

    Ok(SbFileUpdateReport {
        md_path: md_path.to_string_lossy().into_owned(),
        updated_keys,
        preserved_us_keys,
        validation_issues: issues,
        reconcile_logs: rec_logs,
        preserved_reconcile_logs: preserved_rec_logs,
        wrote,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_us_marks_to_sb_marks_all_nine_transitions() {
        let us: Vec<String> = ["U","U","","","S","S","U","S","","U"].iter().map(|s| s.to_string()).collect();
        let weber = us_marks_to_sb_marks(&us, "weber", None);
        let shri = us_marks_to_sb_marks(&us, "shri", None);
        assert_eq!(weber, vec!["","H","","G","G","","G","","","H"]);
        assert_eq!(shri,  vec!["","H","","H","H","","H","","","H"]);
    }

    #[test]
    fn test_extract_sb_syllables_basic() {
        let weber = "अ᳘थ स᳘ᳫं᳘स्थिते वि᳘सृजते॥ [^wbr_1]\n\n[^wbr_1]: note";
        let shri = "(त्य᳘) अ᳘थ स᳘ᳫं᳘स्थिते व्वि᳘सृजते॥";
        let ws = extract_sb_syllables(weber, "weber");
        let ss = extract_sb_syllables(shri, "shri");
        let wm: Vec<String> = ws.iter().map(|s| s.mark.clone()).collect();
        let sm: Vec<String> = ss.iter().map(|s| s.mark.clone()).collect();
        assert_eq!(wm, vec!["H","","H","","","H","","",""]);
        assert_eq!(sm, vec!["H","","H","","","H","","",""]);
    }

    #[test]
    fn test_normalize_sb_orthography() {
        let raw = "(न्न᳘) अ᳘न्तरेणाहवनी᳘यञ्च व्व्रत᳘म् ऽउ᳘पस्पृशति सो ऽग्नि᳘म् स᳘ᳫँ᳭स्थिते";
        let clean = normalize_sb_orthography(raw);
        assert_eq!(clean, "अन्तरेणाहवनीयञ्च व्रतम् उपस्पृशति सो ऽग्निम् संस्थिते");
    }

    #[test]
    fn test_strip_footnotes_and_pratika() {
        let weber = "त᳘द्वै॥ [^1]\n\n[^1]: note";
        assert_eq!(strip_weber_footnotes(weber), "त᳘द्वै॥");
        let shri = "(न्न᳘) त᳘द्वै";
        assert_eq!(strip_shri_pratika(shri), "त᳘द्वै");
    }
}
