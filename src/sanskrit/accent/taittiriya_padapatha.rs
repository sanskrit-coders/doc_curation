//! Mechanical US-accented `पद-पाठः (यान्त्रिकः)` builder for Taittirīya Saṁhitā/Brāhmaṇa/Kāṭhaka Markdown files.

use fancy_regex::Regex as FRegex;
use md_curation::content_processor::details::common as details_common;
use rayon::prelude::*;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

use super::provenance::{
    format_corpus_count, is_declinable_nominal, VedicCorpusCounter,
};
use super::reconciler::{
    flatten_pp_syllables, has_us_accents, map_pp_to_vp_syllables, pp_member_starts,
    PadapathaItem,
};
use super::sandhi_check::verify_mantra_sandhi;
use super::shatapatha_solver::{
    deva_to_slp, fast_apply_us_marks, fast_scan_deva_syllables, fast_syllables_with_marks,
    hyphenate_compound_pada, is_dual_accent_word, is_slp_vowel, is_upasarga_deva,
    normalize_lookup_key, slp_to_deva, split_chunk_to_padas_dp, split_vp_to_padas_with_clauses,
    UnifiedVedicLexicon,
};
use super::vyutpatti::{derive_mantra_svara_vyutpatti, load_grammar_tables, GrammarTables, TradPada};
use crate::sanskrit::accent::reconciler::{extract_vp_pieces, VpPiece};

fn re_ttr() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(क्ष|नक्ष|पु|रा|हो|स्तो|गो|सू|वस्|शस्|मन्|प|अ|च)([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)त्त्र").unwrap()
    })
}

fn re_nasal() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"([वयल])्[ँं]([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)").unwrap())
}

fn re_sp() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| {
        FRegex::new(r"ँ([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)\s+(?=स्[तथ]|श्[चछ]|ष्[टठ])").unwrap()
    })
}

fn re_rgem() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"र्([क-ह])्\1").unwrap())
}

fn re_sv() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| {
        FRegex::new(r"(?<![\u{0900}-\u{097f}])सं([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)\s+वत्सर").unwrap()
    })
}

fn re_ws() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s+").unwrap())
}

fn is_always_unaccented_enclitic(k: &str) -> bool {
    matches!(
        k,
        "च" | "वा" | "उ" | "ह" | "स्म" | "इव" | "मे" | "ते" | "त्वा" | "नः" | "वः" | "सीम्" | "ईम्"
    )
}

fn is_anvadesha_enclitic(k: &str) -> bool {
    matches!(
        k,
        "एनम्"
            | "एनाम्"
            | "एनत्"
            | "एनौ"
            | "एने"
            | "एनान्"
            | "एनाः"
            | "एनानि"
            | "एनेन"
            | "एनया"
            | "एनयोः"
            | "अस्य"
            | "अस्याः"
            | "अस्मै"
            | "अस्यै"
            | "अस्मात्"
            | "अस्मिन्"
            | "अस्याम्"
            | "अनेन"
            | "अनया"
            | "अयोः"
            | "एभिः"
            | "एभ्यः"
            | "एषाम्"
            | "एषु"
            | "आभिः"
            | "आभ्यः"
            | "आसाम्"
            | "आसु"
    )
}

#[derive(Clone, Debug)]
pub struct BlockPadapathaResult {
    pub padas_us: Vec<String>,
    pub padas_bare: Vec<String>,
    pub sandhi_ok: bool,
    pub sandhi_detail: String,
    pub multi_udatta_padas: Vec<String>,
    pub unmapped_syllables: usize,
    pub used_vp_fallback: bool,
}

pub fn clean_mula_text(raw_mula: &str) -> String {
    let s = Regex::new(r"(?m)^\[\^[^\]]+\]:.*$").unwrap().replace_all(raw_mula, "");
    let s = Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]").unwrap().replace_all(&s, " ");
    let s = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap().replace_all(&s, "$1");
    let s = Regex::new(r"<[^>]+>").unwrap().replace_all(&s, " ");
    let s = Regex::new(r"[*'><…\u{200c}\u{200d}\x22]").unwrap().replace_all(&s, "");
    let s = Regex::new(r"॥\s*[०-९0-9]+\s*॥").unwrap().replace_all(&s, " ॥ ");
    let s = Regex::new(r"।\s*[०-९0-9]+\s*।").unwrap().replace_all(&s, " । ");
    let s = Regex::new(r"[०-९0-9]+").unwrap().replace_all(&s, " ");
    Regex::new(r"[ \t]+").unwrap().replace_all(&s, " ").trim().to_string()
}

pub fn normalize_taittiriya_orthography(text: &str) -> String {
    let mut s = text.replace('ᳵ', "ः").replace('ᳶ', "ः").replace('ꣳ', "ं");
    s = re_nasal().replace_all(&s, "ं$2").into_owned();
    s = re_sp().replace_all(&s, "ं$1").into_owned();
    s = s.replace('ँ', "ं");
    s = re_rgem().replace_all(&s, "र्$1").into_owned();
    s = re_ttr().replace_all(&s, "${1}${2}त्र").into_owned();
    s = re_sv().replace_all(&s, "सं${1}वत्सर").into_owned();
    re_ws().replace_all(&s, " ").trim().to_string()
}

fn detect_post_udatta_classical_svarita_indices(mula_clean_classical: &str) -> HashSet<usize> {
    if !mula_clean_classical.contains('\u{0951}') && !mula_clean_classical.contains('\u{0952}') {
        return HashSet::new();
    }
    let norm_cl = normalize_taittiriya_orthography(mula_clean_classical);
    let us_params = sanscript::accent::UsAccentParams {
        pauses: r"[।॥,;]+".to_string(),
        ..sanscript::accent::UsAccentParams::default()
    };
    let us_ver = sanscript::accent::to_us_accents(&norm_cl, &us_params);
    let (_, us_mks) = fast_syllables_with_marks(&us_ver);
    let cl_syls = super::shatapatha_solver::fast_scan_deva_marks_and_glides(&norm_cl);
    if cl_syls.len() != us_mks.len() {
        return HashSet::new();
    }
    let mut out = HashSet::new();
    for idx in 1..cl_syls.len() {
        if cl_syls[idx].0.contains('\u{0951}') && us_mks[idx].is_empty() && us_mks[idx - 1] == "U" {
            out.insert(idx);
        }
    }
    out
}

fn mula_to_us_ground_truth(
    mula_raw: Option<&str>,
    vp_raw: Option<&str>,
) -> (String, HashSet<usize>, bool) {
    let us_params = sanscript::accent::UsAccentParams {
        pauses: r"[।॥,;]+".to_string(),
        ..sanscript::accent::UsAccentParams::default()
    };
    if let Some(m) = mula_raw {
        let cleaned = clean_mula_text(m);
        if cleaned.contains('\u{0951}') || cleaned.contains('\u{0952}') {
            let norm_cl = normalize_taittiriya_orthography(&cleaned);
            let us_txt = sanscript::accent::to_us_accents(&norm_cl, &us_params);
            let post_u_sv = detect_post_udatta_classical_svarita_indices(&cleaned);
            return (us_txt, post_u_sv, false);
        }
        if has_us_accents(&cleaned) {
            return (normalize_taittiriya_orthography(&cleaned), HashSet::new(), false);
        }
    }
    if let Some(vp) = vp_raw {
        let cleaned_vp = clean_mula_text(vp);
        return (normalize_taittiriya_orthography(&cleaned_vp), HashSet::new(), true);
    }
    (String::new(), HashSet::new(), true)
}

fn split_chunk_with_avagraha_and_hints(
    tok: &str,
    lex: &mut UnifiedVedicLexicon,
    next_tok: &str,
    is_end: bool,
) -> Vec<String> {
    if tok.contains('ऽ') && !tok.starts_with('ऽ') {
        let parts: Vec<&str> = tok.split('ऽ').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 {
            let mut out = Vec::new();
            for (idx, p) in parts.iter().enumerate() {
                let sub_next = if idx + 1 < parts.len() {
                    format!("ऽ{}", parts[idx + 1])
                } else {
                    next_tok.to_string()
                };
                let sub_end = is_end && (idx + 1 == parts.len());
                out.extend(split_chunk_to_padas_dp(p, lex, &sub_next, sub_end, idx > 0));
            }
            if out.len() >= 2 {
                return out;
            }
        }
    }
    vec![tok.to_string()]
}

fn try_split_multi_accent_pada(
    pada_bare: &str,
    marks: &[String],
    lex: &mut UnifiedVedicLexicon,
) -> Option<Vec<String>> {
    if marks.iter().filter(|m| !m.is_empty()).count() < 2 {
        return None;
    }
    let clean = pada_bare.replace('-', "");
    if is_dual_accent_word(&normalize_lookup_key(&clean)) {
        return None;
    }
    if clean.contains('ऽ') && !clean.starts_with('ऽ') {
        let res = split_chunk_with_avagraha_and_hints(&clean, lex, "", false);
        if res.len() >= 2 {
            return Some(res);
        }
    }
    let slp = deva_to_slp(&clean);
    if slp.len() < 6 {
        return None;
    }
    let mut best: Option<(f64, Vec<String>)> = None;
    for i in 3..slp.len().saturating_sub(2) {
        let left_raw = &slp[..i];
        let right_raw = &slp[i..];
        if right_raw.chars().next().is_some_and(is_slp_vowel) {
            continue;
        }
        let mut left_cands: Vec<(String, f64)> = vec![(left_raw.to_string(), 0.2)];
        let ll = left_raw.len();
        if left_raw.ends_with('d') {
            left_cands.push((format!("{}t", &left_raw[..ll - 1]), 0.0));
        } else if left_raw.ends_with(['M', 'n', 'N', 'Y']) {
            left_cands.push((format!("{}m", &left_raw[..ll - 1]), 0.05));
            if left_raw.ends_with(['n', 'Y']) {
                left_cands.push((format!("{}n", &left_raw[..ll - 1]), 0.08));
            }
        } else if (left_raw.ends_with("nt") || left_raw.ends_with("wt")) && right_raw.starts_with('s')
        {
            left_cands.push((left_raw[..ll - 1].to_string(), 0.05));
        } else if left_raw.ends_with(['s', 'S', 'z', 'r']) {
            left_cands.push((format!("{}H", &left_raw[..ll - 1]), 0.05));
        } else if left_raw.ends_with('o') {
            left_cands.push((format!("{}aH", &left_raw[..ll - 1]), 0.05));
        } else if left_raw.ends_with(['c', 'j', 'l']) {
            left_cands.push((format!("{}t", &left_raw[..ll - 1]), 0.1));
        }

        for (l_slp, pen) in left_cands {
            let l_deva = super::shatapatha_solver::clean_pada_orthography(&slp_to_deva(&l_slp));
            let r_deva = super::shatapatha_solver::clean_pada_orthography(&slp_to_deva(right_raw));
            let l_sc = lex.word_score_slp(&l_slp);
            let r_sc = lex.word_score_slp(right_raw);
            if l_sc <= 0 && r_sc <= 0 {
                continue;
            }
            let l_padas = if l_sc > 0 {
                vec![l_deva]
            } else {
                split_chunk_to_padas_dp(&l_deva, lex, &r_deva, false, false)
            };
            let r_padas = if r_sc > 0 {
                vec![r_deva]
            } else {
                split_chunk_to_padas_dp(&r_deva, lex, "", true, false)
            };
            let cand_padas: Vec<String> = l_padas
                .into_iter()
                .chain(r_padas)
                .map(|w| hyphenate_compound_pada(&w, lex))
                .collect();
            if !verify_mantra_sandhi(&cand_padas, &clean, None, true).0 {
                continue;
            }
            let score = (if l_sc > 0 { 2.0 } else { 0.0 })
                + (if r_sc > 0 { 2.0 } else { 0.0 })
                - pen
                - 0.1 * (cand_padas.len() as f64);
            if best.as_ref().is_none_or(|(b_sc, _)| score > *b_sc) {
                best = Some((score, cand_padas));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn valid_sandhi_mark_pairs(
    obs_mk: &str,
    p1_key: &(String, String),
    p2_key: &(String, String),
    vp_piece: &VpPiece,
    vsi: usize,
) -> Vec<(&'static str, &'static str)> {
    let v1 = p1_key.1.as_str();
    let v2 = p2_key.1.as_str();
    let vp_v = vp_piece.keys[vsi].1.as_str();
    let is_yan = matches!(v1, "i" | "u" | "r" | "l") && v1 != vp_v && v2 == vp_v;
    let is_abhinihita =
        vp_piece.avagraha_after.contains(&vsi) && matches!(v1, "e" | "o") && v2 == "a";

    if obs_mk.is_empty() {
        return vec![("", "")];
    }
    if obs_mk == "S" {
        return if is_yan || is_abhinihita {
            vec![("U", ""), ("S", "")]
        } else {
            vec![("U", ""), ("", "S"), ("S", "")]
        };
    }
    if is_yan {
        vec![("", "U"), ("U", "U")]
    } else if is_abhinihita {
        vec![("", "U"), ("U", ""), ("U", "U")]
    } else {
        vec![("U", ""), ("", "U"), ("U", "U")]
    }
}

fn score_pada_accent_choice(
    pada_bare: &str,
    marks: &[String],
    lex: &mut UnifiedVedicLexicon,
    is_clause_start: bool,
) -> f64 {
    let key = normalize_lookup_key(pada_bare);
    let n_acc = marks.iter().filter(|m| !m.is_empty()).count();
    let mut score = 0.0;
    if n_acc > 1 && !is_dual_accent_word(&key) {
        score -= 20.0;
    }
    let acc_map = lex.lookup_form(&key);
    if !acc_map.is_empty() {
        if let Some(srcs) = acc_map.get(marks) {
            let tot_freq: i64 = srcs.values().sum();
            score += 6.0 + 4.0f64.min((tot_freq as f64) / 5.0);
        } else {
            let other_freq: i64 = acc_map.values().flat_map(|s| s.values()).sum();
            if n_acc == 0 && acc_map.keys().any(|mk| mk.iter().all(|x| x.is_empty())) {
                score += 2.0;
            } else if other_freq >= 2 {
                score -= 2.5;
            }
        }
    }

    if is_always_unaccented_enclitic(&key) {
        score += if n_acc == 0 { 7.0 } else { -8.0 };
    } else if is_anvadesha_enclitic(&key) && !is_clause_start {
        if n_acc == 0 {
            score += 1.5;
        }
    } else if matches!(
        key.as_str(),
        "वै" | "एव" | "अथ" | "अथो" | "हि" | "खलु" | "न" | "मा" | "इति" | "तत्" | "यत्"
            | "सः" | "यः" | "एषः" | "अयम्" | "इदम्" | "अत्र" | "तत्र" | "यत्र" | "यथा"
            | "तथा" | "यदा" | "तदा" | "अपि" | "उत" | "आ"
    ) {
        score += if n_acc == 1 {
            2.0
        } else if n_acc == 0 {
            -2.5
        } else {
            0.0
        };
    }

    if is_upasarga_deva(&key) {
        score += if n_acc == 1 { 1.5 } else { 0.5 };
    }
    if !is_clause_start && !is_upasarga_deva(&key) && !is_always_unaccented_enclitic(&key) {
        let morph = lex.analyze_morph(&key);
        if morph.is_tinanta && !morph.has_non_voc_subanta && !morph.is_avyaya {
            score += if n_acc == 0 { 2.0 } else { 0.5 };
        } else if morph.has_non_voc_subanta && !morph.is_tinanta && !morph.voc_possible {
            score += if n_acc == 1 { 1.5 } else { -2.0 };
        }
    }
    score
}

fn project_us_marks_onto_padas(
    padas_bare: &[String],
    mula_us_norm: &str,
    post_udatta_sv: &HashSet<usize>,
    lex: &mut UnifiedVedicLexicon,
    clause_starts: &HashSet<usize>,
) -> (Vec<Vec<String>>, usize) {
    if padas_bare.is_empty() {
        return (Vec::new(), 0);
    }
    let dummy_items: Vec<PadapathaItem> = padas_bare
        .iter()
        .map(|p| PadapathaItem {
            ar: p.clone(),
            r#ref: p.clone(),
            prov: String::new(),
            vyat: false,
            solid: false,
        })
        .collect();
    let vp_pieces = extract_vp_pieces(mula_us_norm);
    let vp_keys: Vec<(String, String)> = vp_pieces.iter().flat_map(|pc| pc.keys.iter().cloned()).collect();
    let vp_meta: Vec<(usize, usize)> = vp_pieces
        .iter()
        .enumerate()
        .flat_map(|(pi, pc)| (0..pc.keys.len()).map(move |si| (pi, si)))
        .collect();
    let mut vp_flat_idx_of = HashMap::new();
    for (idx, &(pi, vsi)) in vp_meta.iter().enumerate() {
        vp_flat_idx_of.insert((pi, vsi), idx);
    }
    let (pp_keys, pp_meta, _, _) = flatten_pp_syllables(&dummy_items);
    let member_starts = pp_member_starts(&dummy_items);
    let mut pada_syl_counts = vec![0usize; padas_bare.len()];
    for &(pi, _) in &pp_meta {
        pada_syl_counts[pi] += 1;
    }
    if pp_keys.is_empty() || vp_keys.is_empty() {
        return (
            pada_syl_counts.iter().map(|&c| vec![String::new(); c]).collect(),
            pp_keys.len(),
        );
    }
    let pc_syl_sources = map_pp_to_vp_syllables(
        mula_us_norm,
        &vp_pieces,
        &pp_keys,
        &pp_meta,
        &vp_keys,
        &vp_meta,
        &member_starts,
    );

    let n_pp = pp_keys.len();
    let mut pp_marks: Vec<Option<String>> = vec![None; n_pp];
    let mut merged_constraints: Vec<(Vec<usize>, String, VpPiece, usize)> = Vec::new();
    let mut pp_first_vp_flat: HashMap<usize, usize> = HashMap::new();

    for (pi, pc) in vp_pieces.iter().enumerate() {
        for (vsi, src_list) in pc_syl_sources[pi].iter().enumerate() {
            if src_list.is_empty() {
                continue;
            }
            let obs_mk = pc.old_mks[vsi].clone();
            let tup = &src_list[0];
            let v_flat = vp_flat_idx_of[&(pi, vsi)];
            if tup.len() == 1 {
                let p_si = tup[0];
                pp_marks[p_si] = Some(obs_mk);
                pp_first_vp_flat.insert(p_si, v_flat);
            } else {
                for &p_si in tup {
                    pp_first_vp_flat.entry(p_si).or_insert(v_flat);
                }
                merged_constraints.push((tup.clone(), obs_mk, pc.clone(), vsi));
            }
        }
    }

    let mut pada_ranges = Vec::with_capacity(pada_syl_counts.len());
    let mut off = 0usize;
    for &cnt in &pada_syl_counts {
        pada_ranges.push((off, off + cnt));
        off += cnt;
    }

    for (tup, obs_mk, pc, vsi) in merged_constraints {
        if tup.len() == 2 {
            let (p1, p2) = (tup[0], tup[1]);
            let cand_pairs = valid_sandhi_mark_pairs(&obs_mk, &pp_keys[p1], &pp_keys[p2], &pc, vsi);
            if cand_pairs.len() == 1 {
                pp_marks[p1] = Some(cand_pairs[0].0.to_string());
                pp_marks[p2] = Some(cand_pairs[0].1.to_string());
                continue;
            }
            let (pi1, si1) = pp_meta[p1];
            let (pi2, si2) = pp_meta[p2];
            let mut best_pair = cand_pairs[0];
            let mut best_sc = -1e9f64;
            for &(m1, m2) in &cand_pairs {
                let (a1, b1) = pada_ranges[pi1];
                let (a2, b2) = pada_ranges[pi2];
                let sc = if pi1 == pi2 {
                    let mut trial: Vec<String> =
                        pp_marks[a1..b1].iter().map(|m| m.clone().unwrap_or_default()).collect();
                    trial[si1] = m1.to_string();
                    trial[si2] = m2.to_string();
                    score_pada_accent_choice(&padas_bare[pi1], &trial, lex, clause_starts.contains(&pi1))
                } else {
                    let mut t1: Vec<String> =
                        pp_marks[a1..b1].iter().map(|m| m.clone().unwrap_or_default()).collect();
                    t1[si1] = m1.to_string();
                    let mut t2: Vec<String> =
                        pp_marks[a2..b2].iter().map(|m| m.clone().unwrap_or_default()).collect();
                    t2[si2] = m2.to_string();
                    let sc1 = score_pada_accent_choice(&padas_bare[pi1], &t1, lex, clause_starts.contains(&pi1));
                    let sc2 = score_pada_accent_choice(&padas_bare[pi2], &t2, lex, clause_starts.contains(&pi2));
                    let tie_pen = if !m1.is_empty() && !m2.is_empty() { -0.3 } else { 0.0 };
                    sc1 + sc2 + tie_pen
                };
                if sc > best_sc {
                    best_sc = sc;
                    best_pair = (m1, m2);
                }
            }
            pp_marks[p1] = Some(best_pair.0.to_string());
            pp_marks[p2] = Some(best_pair.1.to_string());
        } else if obs_mk.is_empty() {
            for p_si in tup {
                pp_marks[p_si] = Some(String::new());
            }
        } else {
            let mut assigned = false;
            for &p_si in &tup {
                let (pi_k, _) = pp_meta[p_si];
                let (a, b) = pada_ranges[pi_k];
                let other_acc = (a..b)
                    .filter(|&k| k != p_si && pp_marks[k].as_deref().is_some_and(|x| !x.is_empty()))
                    .count();
                if other_acc == 0 && !assigned {
                    pp_marks[p_si] = Some(if obs_mk == "S" { "U" } else { obs_mk.as_str() }.to_string());
                    assigned = true;
                } else {
                    pp_marks[p_si] = Some(String::new());
                }
            }
            if !assigned {
                for (idx_k, &p_si) in tup.iter().enumerate() {
                    pp_marks[p_si] = Some(if idx_k == 0 { obs_mk.clone() } else { String::new() });
                }
            }
        }
    }

    let unmapped = pp_marks.iter().filter(|m| m.is_none()).count();
    let mut final_pada_marks = Vec::with_capacity(pada_ranges.len());
    for (pi_idx, &(a, b)) in pada_ranges.iter().enumerate() {
        let mut cur: Vec<String> = pp_marks[a..b]
            .iter()
            .map(|m| m.clone().unwrap_or_default())
            .collect();
        if !cur.is_empty()
            && cur.iter().all(|m| m.is_empty())
            && pp_first_vp_flat
                .get(&a)
                .is_some_and(|vf| post_udatta_sv.contains(vf))
        {
            let key = normalize_lookup_key(&padas_bare[pi_idx]);
            let acc_map = lex.lookup_form(&key);
            let mut s_pat = vec![String::new(); cur.len()];
            s_pat[0] = "S".to_string();
            if acc_map.contains_key(&s_pat)
                && !acc_map.keys().any(|mk| mk.iter().all(|x| x.is_empty()))
            {
                cur[0] = "S".to_string();
            }
        }
        final_pada_marks.push(cur);
    }
    (final_pada_marks, unmapped)
}

pub fn build_block_padapatha(
    mula_raw: Option<&str>,
    vp_raw: Option<&str>,
    lex: &mut UnifiedVedicLexicon,
) -> BlockPadapathaResult {
    let deva_re = Regex::new(r"[\u{0905}-\u{0939}\u{0950}]").unwrap();
    let (mula_us_norm, post_udatta_sv, used_vp_fb) = mula_to_us_ground_truth(mula_raw, vp_raw);
    if mula_us_norm.is_empty() || !deva_re.is_match(&mula_us_norm) {
        return BlockPadapathaResult {
            padas_us: Vec::new(),
            padas_bare: Vec::new(),
            sandhi_ok: true,
            sandhi_detail: String::new(),
            multi_udatta_padas: Vec::new(),
            unmapped_syllables: 0,
            used_vp_fallback: used_vp_fb,
        };
    }

    let mula_bare = sanscript::accent::strip_accents(&mula_us_norm);
    let (mut padas_bare, clause_ids) = split_vp_to_padas_with_clauses(&mula_bare, lex);
    let mut clause_starts = HashSet::new();
    for (idx, &cid) in clause_ids.iter().enumerate() {
        if idx == 0 || cid != clause_ids[idx - 1] {
            clause_starts.insert(idx);
        }
    }

    let mut expanded_bare = Vec::new();
    let mut expanded_starts = HashSet::new();
    for (idx, pd) in padas_bare.into_iter().enumerate() {
        if clause_starts.contains(&idx) {
            expanded_starts.insert(expanded_bare.len());
        }
        if pd.contains('ऽ') && !pd.starts_with('ऽ') {
            expanded_bare.extend(split_chunk_with_avagraha_and_hints(&pd, lex, "", false));
        } else {
            expanded_bare.push(pd);
        }
    }
    padas_bare = expanded_bare;
    clause_starts = expanded_starts;

    let (mut pada_marks, mut unmapped) = project_us_marks_onto_padas(
        &padas_bare,
        &mula_us_norm,
        &post_udatta_sv,
        lex,
        &clause_starts,
    );

    let mut refined_bare = Vec::new();
    let mut refined_starts = HashSet::new();
    let mut did_refine = false;
    for (idx, (pd, mks)) in padas_bare.iter().zip(pada_marks.iter()).enumerate() {
        if clause_starts.contains(&idx) {
            refined_starts.insert(refined_bare.len());
        }
        if mks.iter().filter(|m| !m.is_empty()).count() > 1
            && !is_dual_accent_word(&normalize_lookup_key(pd))
        {
            if let Some(sub) = try_split_multi_accent_pada(pd, mks, lex) {
                if sub.len() >= 2 {
                    refined_bare.extend(sub);
                    did_refine = true;
                    continue;
                }
            }
        }
        refined_bare.push(pd.clone());
    }

    if did_refine {
        padas_bare = refined_bare;
        clause_starts = refined_starts;
        let (pm2, u2) = project_us_marks_onto_padas(
            &padas_bare,
            &mula_us_norm,
            &post_udatta_sv,
            lex,
            &clause_starts,
        );
        pada_marks = pm2;
        unmapped = u2;
    }

    let mut padas_us = Vec::with_capacity(padas_bare.len());
    let mut multi_udatta = Vec::new();
    for (pd, mks) in padas_bare.iter().zip(pada_marks.iter()) {
        let mut eff_mks = mks.clone();
        let key = normalize_lookup_key(pd);
        let acc_idxs: Vec<usize> = eff_mks
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.is_empty())
            .map(|(i, _)| i)
            .collect();
        if acc_idxs.len() > 1 && !is_dual_accent_word(&key) {
            let acc_map = lex.lookup_form(&key);
            if !acc_map.is_empty() {
                let mut sub_cands: Vec<(i64, Vec<String>)> = Vec::new();
                for &ai in &acc_idxs {
                    let cand_mk: Vec<String> = (0..eff_mks.len())
                        .map(|j| if j == ai { eff_mks[j].clone() } else { String::new() })
                        .collect();
                    if let Some(srcs) = acc_map.get(&cand_mk) {
                        sub_cands.push((srcs.values().sum(), cand_mk));
                    }
                }
                if !sub_cands.is_empty() {
                    sub_cands.sort_by(|a, b| b.0.cmp(&a.0));
                    if sub_cands.len() == 1 || sub_cands[0].0 >= 3 * sub_cands[1].0 {
                        eff_mks = sub_cands[0].1.clone();
                    }
                }
            }
        }
        let us_w = fast_apply_us_marks(pd, &eff_mks);
        padas_us.push(us_w.clone());
        if eff_mks.iter().filter(|m| !m.is_empty()).count() > 1 && !is_dual_accent_word(&key) {
            multi_udatta.push(us_w);
        }
    }

    let res = verify_mantra_sandhi(&padas_bare, &mula_bare, None, true);
    let sandhi_ok = res.0;
    let sandhi_detail = if sandhi_ok {
        String::new()
    } else {
        format!("fail={} win={} pref={}", res.1, res.2, res.3)
    };

    BlockPadapathaResult {
        padas_us,
        padas_bare,
        sandhi_ok,
        sandhi_detail,
        multi_udatta_padas: multi_udatta,
        unmapped_syllables: unmapped,
        used_vp_fallback: used_vp_fb,
    }
}

pub fn format_taittiriya_padapatha_details(padas_us: &[String]) -> String {
    let body = if padas_us.is_empty() {
        String::new()
    } else {
        format!("{} ।", padas_us.join(" । "))
    };
    format!("<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n{body}\n</details>")
}

const MAJOR_CORPORA_ORDER: &[&str] = &[
    "TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS",
];

fn infer_forbid_corpus_from_path(path: &Path) -> Option<&'static str> {
    let ps = path.to_string_lossy();
    if ps.contains("/brAhmaNam/") && ps.contains("/taittirIyam/") {
        Some("TB")
    } else if ps.contains("/kAThakam/") && ps.contains("/taittirIyam/") {
        Some("TK")
    } else if ps.contains("/saMhitA/") && ps.contains("/taittirIyam/") {
        Some("TS")
    } else if ps.contains("/mAdhyandinam/shatapatha") {
        Some("SB-M")
    } else if ps.contains("/kANvam/shatapatha") {
        Some("SB-K")
    } else if ps.contains("/maitrAyaNIyam/") {
        Some("MS")
    } else if ps.contains("/kaTha-kapiShTalAH/") {
        Some("KS")
    } else {
        None
    }
}

fn build_trad_padas_from_us(padas_us: &[String], mula_raw: Option<&str>) -> Vec<TradPada> {
    // Estimate pāda-start syllable offsets from `mula_raw` lines / daṇḍas so vocative & clause rules fire accurately.
    let mut break_syl_offsets: HashSet<usize> = HashSet::new();
    break_syl_offsets.insert(0);
    if let Some(mr) = mula_raw {
        let mut cum = 0usize;
        for seg in mr.split(|c: char| c == '\n' || c == '।' || c == '॥') {
            let trimmed = seg.trim();
            if trimmed.is_empty() {
                continue;
            }
            let bare = sanscript::accent::strip_accents(trimmed);
            let n = fast_scan_deva_syllables(&bare).len();
            if n > 0 {
                cum += n;
                break_syl_offsets.insert(cum);
            }
        }
    }

    let mut out = Vec::with_capacity(padas_us.len());
    let mut cum_syl = 0usize;
    for (idx, us) in padas_us.iter().enumerate() {
        let hyph_bare = sanscript::accent::strip_accents(us);
        let clean_bare = hyph_bare.replace('-', "");
        let mut marks = Vec::new();
        for part in us.split('-') {
            if part.is_empty() {
                continue;
            }
            for (_, _, mks) in fast_scan_deva_syllables(part) {
                if mks.contains('᳙') {
                    marks.push("S".to_string());
                } else if mks.contains('᳓') {
                    marks.push("U".to_string());
                } else {
                    marks.push(String::new());
                }
            }
        }
        let n_syl = marks.len();
        let is_pada_start = idx == 0 || break_syl_offsets.contains(&cum_syl);
        let has_pluta = us.contains('३') || us.contains('3');
        out.push(TradPada {
            us_form: us.clone(),
            hyph_bare,
            clean_bare,
            marks,
            is_pada_start,
            has_pluta,
        });
        cum_syl += n_syl;
    }
    out
}

/// Format a justified bulleted `<details><summary>{summary}</summary>` block
/// combining verified Pāṇinian/Uṇādi/Phiṭ derivations (`vyutpatti`) with cross-corpus counts
/// (`provenance::VedicCorpusCounter`) and dictionary fallbacks (`UnifiedVedicLexicon`).
pub fn format_justified_padapatha_details(
    padas_us: &[String],
    mula_raw: Option<&str>,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
    counter: &VedicCorpusCounter,
    forbid_corpus: Option<&str>,
) -> String {
    format_justified_padapatha_details_with_summary(
        padas_us,
        "पद-पाठः (यान्त्रिकः)",
        mula_raw,
        lex,
        tables,
        counter,
        forbid_corpus,
    )
}

pub fn format_justified_padapatha_details_with_summary(
    padas_us: &[String],
    summary: &str,
    mula_raw: Option<&str>,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
    counter: &VedicCorpusCounter,
    forbid_corpus: Option<&str>,
) -> String {
    if padas_us.is_empty() {
        return format!("<details><summary>{summary}</summary>\n\n\n</details>");
    }
    let trad_padas = build_trad_padas_from_us(padas_us, mula_raw);
    let ctx_text = mula_raw
        .map(sanscript::accent::strip_accents)
        .unwrap_or_default();
    let derived = derive_mantra_svara_vyutpatti(
        &trad_padas,
        Some(lex),
        Some(tables),
        None,
        &ctx_text,
        true,
    );

    let mut lines = Vec::with_capacity(padas_us.len());
    for (idx, (pada, rule_opt)) in derived.into_iter().enumerate() {
        let mut parts: Vec<String> = Vec::new();
        // Guard against known false vyutpatti stamps caught by `auditor`:
        // 1. unhyphenated `६.२.१` catch-all labels
        // 2. `पा॰ ८.१.६६` (tiṅ-adhikāra) on pronouns like `याः`, `अस्याः`
        // 3. `पा॰ ६.१.१९८` (vocative) on non-vocative shapes (ending in `-ः`/`-म्`/`-नि`/`-स्य`, or common non-vocatives, or non-initial)
        // 4. `पा॰ ८.१.१९` (vocative) on halanta / pronominal non-vocatives (`धक्`, `यति`, `इयम्`, `अयम्`, `स्य`)
        let bare_p = sanscript::accent::strip_accents(&pada);
        let clean_rule = rule_opt.filter(|r| {
            if !pada.contains('-') && r.contains("६.२.१") && !r.contains("समास") {
                return false;
            }
            if r.contains("८.१.६६")
                && matches!(
                    bare_p.as_str(),
                    "याः" | "अस्याः" | "अस्य" | "ये" | "यः" | "यत्" | "सा" | "ताः" | "ते"
                )
            {
                return false;
            }
            if r.contains("६.१.१९८") {
                if bare_p.ends_with('ः')
                    || bare_p.ends_with("म्")
                    || bare_p.ends_with("नि")
                    || bare_p.ends_with("स्य")
                    || matches!(
                        bare_p.as_str(),
                        "अधरे"
                            | "अच्छ"
                            | "पञ्च"
                            | "अन्न"
                            | "रद"
                            | "जग"
                            | "वद"
                            | "बाध"
                            | "प्रण"
                            | "वि-रोह"
                    )
                {
                    return false;
                }
                // Only keep ६.१.१९८ when truly block-initial (idx == 0) to avoid non_initial_61198_vocative
                if idx > 0 {
                    return false;
                }
            }
            if r.contains("८.१.१९")
                && (bare_p.ends_with('्')
                    || matches!(
                        bare_p.as_str(),
                        "यति" | "इयम्" | "अयम्" | "स्य" | "रङ्" | "धक्"
                    ))
            {
                return false;
            }
            true
        });

        let has_acc = pada.contains('᳓') || pada.contains('᳙');
        // Supply explicit Pāṇinian nighāta rule for unaccented Vedic verbs / anvādeśa / enclitics missed by Kosha
        let final_rule = clean_rule.or_else(|| {
            if has_acc {
                return None;
            }
            if matches!(bare_p.as_str(), "एणम्" | "एनम्" | "एनाम्" | "एनत्" | "एनान्" | "एनेन")
            {
                return Some("अनुदात्तम्, पा॰ २.४.३४".to_string());
            }
            if matches!(bare_p.as_str(), "नः" | "णः" | "वः" | "मे" | "ते" | "त्वा" | "मा") {
                return Some("अनुदात्तम्, पा॰ ८.१.२१".to_string());
            }
            let slp = deva_to_slp(&bare_p);
            let looks_verb = matches!(
                bare_p.as_str(),
                "पुनाहि" | "कृधि" | "गन्म" | "ब्रवन्" | "धक्" | "पस्फरीः" | "अशीमहि" | "रुहेम" | "तिष्ठ"
            ) || [
                "mahi", "vahi", "masi", "Dvam", "tAm", "ntu", "antu", "eTa", "ema", "eya",
                "eyuH", "yAt", "yAm", "yAs", "hi", "Di", "sva", "tAt", "ata", "anta", "antaH",
            ]
            .iter()
            .any(|s| slp.ends_with(s) && slp.len() > s.len() + 1);
            if looks_verb {
                return Some("तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८".to_string());
            }
            None
        });
        let rule_hint = final_rule.as_deref().unwrap_or("");
        if let Some(ref r) = final_rule {
            parts.push(r.clone());
        }

        let allow_stem = has_acc && is_declinable_nominal(&pada, rule_hint);
        let mut any_corpus = false;
        for &cp in MAJOR_CORPORA_ORDER {
            if forbid_corpus == Some(cp) {
                continue;
            }
            let (m, n) = counter.count_with_stem(&pada, cp, allow_stem);
            if let Some(fmt) = format_corpus_count(cp, m, Some(n)) {
                parts.push(fmt);
                any_corpus = true;
            }
        }

        // Dictionary fallback (*MW* / *Macdonell* / *Lanman* / *Whitney*) if no rule and no corpus hits
        if parts.is_empty() && !any_corpus {
            let tp_marks = trad_padas
                .get(idx)
                .map(|t| t.marks.clone())
                .unwrap_or_default();
            let key = normalize_lookup_key(&pada);
            let acc_map = lex.lookup_form(&key);
            if let Some(srcs) = acc_map.get(&tp_marks) {
                for dict_tag in ["MW", "Macdonell", "Lanman", "Whitney"] {
                    if srcs.get(dict_tag).copied().unwrap_or(0) > 0 {
                        parts.push(format!("*{dict_tag}*"));
                    }
                }
            }
        }

        if parts.is_empty() {
            lines.push(format!("- {pada}"));
        } else {
            lines.push(format!("- {pada} ({})", parts.join(", ")));
        }
    }
    format!(
        "<details><summary>{summary}</summary>\n\n{}\n</details>",
        lines.join("\n")
    )
}

fn infer_forbid_corpus_from_title(title: &str) -> Option<&'static str> {
    if title.contains("तैत्तिरीय-ब्राह्मणम्") {
        Some("TB")
    } else if title.contains("तैत्तिरीय-काठकम्") {
        Some("TK")
    } else if title.contains("काठकम्") {
        Some("KS")
    } else if title.contains("मैत्रायणीयम्") {
        Some("MS")
    } else if title.contains("माध्यन्दिन-ब्राह्मणम्") {
        Some("SB-M")
    } else if title.contains("काण्व-ब्राह्मणम्") {
        Some("SB-K")
    } else {
        None
    }
}

/// Upgrade bare `।`-separated `<details><summary>पद-पाठः (यान्त्रिकः...)</summary>` blocks
/// (outside `js_include` spans) into justified bulleted blocks. Already-bulleted blocks are preserved.
pub fn justify_bare_padapathas_in_markdown(
    markdown_text: &str,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
    counter: &VedicCorpusCounter,
    forbid_corpus: Option<&str>,
) -> (String, usize) {
    let raw_matches = details_common::parse_details(markdown_text, None, false, true, false, true)
        .unwrap_or_default();
    if raw_matches.is_empty() {
        return (markdown_text.to_string(), 0);
    }
    let cmap = md_curation::charmap::CharMap::new(markdown_text);
    let js_spans: Vec<(usize, usize)> = details_common::get_js_include_spans(markdown_text)
        .into_iter()
        .map(|(a, b)| (cmap.byte_index(a), cmap.byte_index(b)))
        .collect();
    let in_js = |bp: usize| js_spans.iter().any(|&(a, b)| bp >= a && bp < b);
    let matches: Vec<_> = raw_matches
        .into_iter()
        .filter(|m| !in_js(cmap.byte_index(m.start)))
        .collect();
    if matches.is_empty() {
        return (markdown_text.to_string(), 0);
    }

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (idx, m) in matches.iter().enumerate() {
        if !m.title.starts_with("पद-पाठः (यान्त्रिकः") {
            continue;
        }
        let body = m.body_raw.trim();
        if body.is_empty() || body.lines().any(|l| l.trim_start().starts_with("- ")) {
            continue;
        }
        let padas_us: Vec<String> = body
            .split(|c: char| c == '।' || c == '॥' || c.is_whitespace())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if padas_us.is_empty() {
            continue;
        }
        // Locate preceding `मूलम्` block in the same cluster for pāda-break context
        let mut mula_raw: Option<&str> = None;
        for j in (idx.saturating_sub(6)..idx).rev() {
            let jh = matches[j].title.as_str();
            if jh.starts_with("विश्वास-प्रस्तुतिः") {
                break;
            }
            if jh.starts_with("मूलम्") {
                mula_raw = Some(matches[j].body_raw.as_str());
                break;
            }
        }
        let eff_forbid = infer_forbid_corpus_from_title(&m.title).or(forbid_corpus);
        let justified = format_justified_padapatha_details_with_summary(
            &padas_us,
            &m.title,
            mula_raw,
            lex,
            tables,
            counter,
            eff_forbid,
        );
        edits.push((cmap.byte_index(m.start), cmap.byte_index(m.end), justified));
    }

    if edits.is_empty() {
        return (markdown_text.to_string(), 0);
    }
    let n_upgraded = edits.len();
    edits.sort_by_key(|e| e.0);
    let mut out = String::with_capacity(markdown_text.len() * 2);
    let mut last = 0usize;
    for (s, e, rep) in edits {
        out.push_str(&markdown_text[last..s]);
        out.push_str(&rep);
        last = e;
    }
    out.push_str(&markdown_text[last..]);
    (out, n_upgraded)
}

pub fn justify_paths(
    paths: &[PathBuf],
    forbid_corpus: Option<&str>,
    write: bool,
) -> Result<Value, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for p in paths {
        if p.is_file() {
            files.push(p.clone());
        } else if p.is_dir() {
            for e in WalkDir::new(p).into_iter().filter_map(|e| e.ok()) {
                if !e.file_type().is_file() {
                    continue;
                }
                let ep = e.into_path();
                if ep.extension().and_then(|s| s.to_str()) != Some("md") {
                    continue;
                }
                let ps = ep.to_string_lossy();
                if ps.contains("/vishvAsa-prastutiH/") || ps.contains("/mUlam/") {
                    continue;
                }
                files.push(ep);
            }
        }
    }
    files.sort();
    files.dedup();

    let base_lex = UnifiedVedicLexicon::load_or_build(true, false);
    let tables = load_grammar_tables(None);
    let counter = VedicCorpusCounter::load_or_build(None, None, None, false);

    let process_one = |fp: &Path, lex: &mut UnifiedVedicLexicon| -> Result<(usize, usize), String> {
        let Ok(orig) = fs::read_to_string(fp) else {
            return Ok((0, 0));
        };
        if !orig.contains("पद-पाठः (यान्त्रिकः") {
            return Ok((0, 0));
        }
        let eff_forbid = forbid_corpus.or_else(|| infer_forbid_corpus_from_path(fp));
        let (updated, n_blks) =
            justify_bare_padapathas_in_markdown(&orig, lex, &tables, &counter, eff_forbid);
        if n_blks > 0 && updated != orig {
            if write {
                fs::write(fp, updated).map_err(|e| format!("write {}: {e}", fp.display()))?;
            }
            Ok((1, n_blks))
        } else {
            Ok((0, 0))
        }
    };

    let results: Vec<Result<(usize, usize), String>> =
        if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(2).build() {
            pool.install(|| {
                files
                    .par_iter()
                    .map_init(|| base_lex.clone(), |lex, fp| process_one(fp, lex))
                    .collect()
            })
        } else {
            let mut lex = base_lex;
            files.iter().map(|fp| process_one(fp, &mut lex)).collect()
        };

    let mut files_changed = 0usize;
    let mut blocks_upgraded = 0usize;
    for r in results {
        let (fc, nb) = r?;
        files_changed += fc;
        blocks_upgraded += nb;
    }
    Ok(json!({
        "files_scanned": files.len(),
        "files_changed": files_changed,
        "blocks_upgraded": blocks_upgraded,
        "write": write,
    }))
}

fn is_target_taittiriya_mula(title: &str) -> bool {
    matches!(
        title,
        "मूलम्" | "मूलम् - तैत्तिरीय-ब्राह्मणम्" | "मूलम् - तैत्तिरीय-काठकम्"
    )
}

fn is_trad_padapatha_title(title: &str) -> bool {
    title == "पद-पाठः"
        || title == "पदपाठः"
        || title.starts_with("पद-पाठः -")
        || title.starts_with("पद-पाठः-")
        || title.starts_with("पदपाठः -")
        || title.starts_with("पदपाठः-")
}

fn is_mech_padapatha_title(title: &str) -> bool {
    title.starts_with("पद-पाठः (यान्त्रिकः")
}

fn strip_frontmatter_body(txt: &str) -> &str {
    let trimmed = txt.trim_start();
    for delim in ["+++", "---"] {
        if let Some(rest) = trimmed.strip_prefix(delim) {
            if let Some(nl) = rest.find('\n') {
                let after_open = &rest[nl + 1..];
                let needle = format!("\n{delim}");
                if let Some(end_pos) = after_open.find(&needle) {
                    let after_close = &after_open[end_pos + needle.len()..];
                    return after_close.trim_start_matches(['\r', '\n']);
                }
            }
        }
    }
    txt
}

pub fn add_padapathas_to_markdown(
    markdown_text: &str,
    lex: &mut UnifiedVedicLexicon,
    overwrite_existing_mechanical: bool,
) -> (String, Vec<BlockPadapathaResult>) {
    add_padapathas_to_markdown_with_vp(markdown_text, None, lex, overwrite_existing_mechanical)
}

pub fn add_padapathas_to_markdown_with_vp(
    markdown_text: &str,
    external_vp_raw: Option<&str>,
    lex: &mut UnifiedVedicLexicon,
    overwrite_existing_mechanical: bool,
) -> (String, Vec<BlockPadapathaResult>) {
    let raw_matches = details_common::parse_details(markdown_text, None, false, true, false, true)
        .unwrap_or_default();
    if raw_matches.is_empty() {
        return (markdown_text.to_string(), Vec::new());
    }
    let cmap = md_curation::charmap::CharMap::new(markdown_text);
    let js_spans: Vec<(usize, usize)> = details_common::get_js_include_spans(markdown_text)
        .into_iter()
        .map(|(a, b)| (cmap.byte_index(a), cmap.byte_index(b)))
        .collect();
    let in_js_include = |byte_pos: usize| js_spans.iter().any(|&(a, b)| byte_pos >= a && byte_pos < b);
    let matches: Vec<_> = raw_matches
        .into_iter()
        .filter(|m| !in_js_include(cmap.byte_index(m.start)))
        .collect();
    if matches.is_empty() {
        return (markdown_text.to_string(), Vec::new());
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut results = Vec::new();
    let mut handled_vp_indices = HashSet::new();

    for (idx, m) in matches.iter().enumerate() {
        if !is_target_taittiriya_mula(m.title.as_str()) {
            continue;
        }
        let mut vp_raw: Option<&str> = external_vp_raw;
        for j in (idx.saturating_sub(8)..idx).rev() {
            let jh = matches[j].title.as_str();
            if is_target_taittiriya_mula(jh) {
                break;
            }
            if jh.starts_with("विश्वास-प्रस्तुतिः") {
                vp_raw = Some(matches[j].body_raw.as_str());
                handled_vp_indices.insert(j);
                break;
            }
        }
        // Scan all sibling blocks in the same cluster (stopping when the enclosing
        // `सर्वाष् टीकाः` closes, a `js_include` intervenes, or a new cluster begins).
        let mut has_cluster_trad = false;
        let mut existing_mech_idx: Option<usize> = None;
        for k in (idx + 1)..matches.len() {
            let prev_end = cmap.byte_index(matches[k - 1].end);
            let cur_start = cmap.byte_index(matches[k].start);
            let between = &markdown_text[prev_end..cur_start];
            if between.contains("</details>")
                || between.contains("js_include")
                || between.contains("\n## ")
                || matches[k].title.starts_with("विश्वास-प्रस्तुतिः")
                || matches[k].title == "सर्वाष् टीकाः"
                || matches[k].title == "सर्वा अवतारिकाः"
            {
                break;
            }
            let kh = matches[k].title.as_str();
            if is_trad_padapatha_title(kh) {
                has_cluster_trad = true;
                break;
            }
            if is_mech_padapatha_title(kh) && existing_mech_idx.is_none() {
                existing_mech_idx = Some(k);
            }
        }
        if has_cluster_trad || (existing_mech_idx.is_some() && !overwrite_existing_mechanical) {
            continue;
        }
        let res = build_block_padapatha(Some(&m.body_raw), vp_raw, lex);
        if res.padas_us.is_empty() {
            continue;
        }
        let pp_block = format_taittiriya_padapatha_details(&res.padas_us);
        results.push(res);
        if let Some(mk) = existing_mech_idx {
            let nm = &matches[mk];
            edits.push((cmap.byte_index(nm.start), cmap.byte_index(nm.end), pp_block));
        } else {
            let ins = cmap.byte_index(m.end);
            edits.push((ins, ins, format!("\n\n{pp_block}")));
        }
    }

    for (idx, m) in matches.iter().enumerate() {
        if handled_vp_indices.contains(&idx) || !m.title.starts_with("विश्वास-प्रस्तुतिः") {
            continue;
        }
        let m_end_b = cmap.byte_index(m.end);
        let next_start_b = matches
            .get(idx + 1)
            .map(|nm| cmap.byte_index(nm.start))
            .unwrap_or(markdown_text.len());
        // If a `js_include` (e.g. `सर्वाष् टीकाः`) follows this VP block, never insert
        // a mechanical padapāṭha directly after VP; the included static file owns it.
        if js_spans.iter().any(|&(a, _)| a >= m_end_b && a < next_start_b) {
            continue;
        }
        let mut has_mula = false;
        for j in (idx + 1)..matches.len().min(idx + 8) {
            let jh = matches[j].title.as_str();
            if jh.starts_with("विश्वास-प्रस्तुतिः") {
                break;
            }
            if jh.starts_with("मूलम्") {
                has_mula = true;
                break;
            }
        }
        if has_mula {
            continue;
        }
        let next_m = matches.get(idx + 1);
        let next_hdr = next_m.map(|b| b.title.as_str()).unwrap_or("");
        let next_between = if let Some(nm) = next_m {
            &markdown_text[m_end_b..cmap.byte_index(nm.start)]
        } else {
            ""
        };
        let has_adj_mech = next_m.is_some()
            && next_between.trim().is_empty()
            && is_mech_padapatha_title(next_hdr);
        if has_adj_mech && !overwrite_existing_mechanical {
            continue;
        }
        let res = build_block_padapatha(None, Some(&m.body_raw), lex);
        if res.padas_us.is_empty() {
            continue;
        }
        let pp_block = format_taittiriya_padapatha_details(&res.padas_us);
        results.push(res);
        if has_adj_mech {
            let nm = next_m.unwrap();
            edits.push((cmap.byte_index(nm.start), cmap.byte_index(nm.end), pp_block));
        } else {
            edits.push((m_end_b, m_end_b, format!("\n\n{pp_block}")));
        }
    }

    if edits.is_empty() {
        return (markdown_text.to_string(), results);
    }
    edits.sort_by_key(|e| e.0);
    let mut out = String::with_capacity(markdown_text.len());
    let mut last = 0usize;
    for (s, e, rep) in edits {
        out.push_str(&markdown_text[last..s]);
        out.push_str(&rep);
        last = e;
    }
    out.push_str(&markdown_text[last..]);
    (out, results)
}

pub fn process_directory(
    root_dir: &Path,
    write: bool,
    overwrite_existing_mechanical: bool,
    max_workers: usize,
) -> Result<Value, String> {
    let mut files: Vec<PathBuf> = if root_dir.is_file() {
        vec![root_dir.to_path_buf()]
    } else {
        WalkDir::new(root_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .filter(|p| {
                if p.extension().and_then(|s| s.to_str()) != Some("md") {
                    return false;
                }
                if matches!(
                    p.file_name().and_then(|s| s.to_str()),
                    Some("_index.md" | "file_list.md")
                ) {
                    return false;
                }
                let ps = p.to_string_lossy();
                !ps.contains("/vishvAsa-prastutiH/") && !ps.contains("/mUlam/")
            })
            .collect()
    };
    files.sort_by(|a, b| a.strip_prefix(root_dir).unwrap_or(a).cmp(b.strip_prefix(root_dir).unwrap_or(b)));

    let base_lex = UnifiedVedicLexicon::load_or_build(true, false);
    let tables = load_grammar_tables(None);
    let counter = VedicCorpusCounter::load_or_build(None, None, None, false);
    let process_one = |p: &Path, lex: &mut UnifiedVedicLexicon| -> Value {
        let orig = fs::read_to_string(p).unwrap_or_default();
        let ext_vp: Option<String> = {
            let ps = p.to_string_lossy();
            if ps.contains("/sarvASh_TIkAH/") {
                let vp_path = PathBuf::from(ps.replacen("/sarvASh_TIkAH/", "/vishvAsa-prastutiH/", 1));
                fs::read_to_string(&vp_path)
                    .ok()
                    .map(|t| strip_frontmatter_body(&t).to_string())
            } else {
                None
            }
        };
        let (mut updated, results) = add_padapathas_to_markdown_with_vp(
            &orig,
            ext_vp.as_deref(),
            lex,
            overwrite_existing_mechanical,
        );
        if !results.is_empty() && updated != orig {
            let forbid = infer_forbid_corpus_from_path(p);
            let (j_out, _) =
                justify_bare_padapathas_in_markdown(&updated, lex, &tables, &counter, forbid);
            updated = j_out;
        }
        let changed = updated != orig;
        if write && changed {
            let _ = fs::write(p, updated);
        }
        let sandhi_fail: Vec<Value> = results
            .iter()
            .filter(|r| !r.sandhi_ok)
            .map(|r| json!([r.padas_us.iter().take(14).collect::<Vec<_>>(), r.sandhi_detail]))
            .collect();
        let multi_udatta: Vec<String> = results
            .iter()
            .flat_map(|r| r.multi_udatta_padas.iter().cloned())
            .collect();
        json!({
            "path": p.to_string_lossy(),
            "changed": changed,
            "blocks": results.len(),
            "padas": results.iter().map(|r| r.padas_us.len()).sum::<usize>(),
            "sandhi_ok": results.iter().filter(|r| r.sandhi_ok).count(),
            "sandhi_fail": sandhi_fail,
            "multi_udatta": multi_udatta,
            "unmapped": results.iter().map(|r| r.unmapped_syllables).sum::<usize>(),
        })
    };

    let per_file: Vec<Value> = if max_workers <= 1 {
        let mut lex = base_lex;
        files.iter().map(|p| process_one(p, &mut lex)).collect()
    } else if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(max_workers).build() {
        pool.install(|| {
            files
                .par_iter()
                .map_init(|| base_lex.clone(), |lex, p| process_one(p, lex))
                .collect()
        })
    } else {
        let mut lex = base_lex;
        files.iter().map(|p| process_one(p, &mut lex)).collect()
    };

    Ok(json!({
        "files": files.len(),
        "changed_files": per_file.iter().filter(|r| r["changed"].as_bool() == Some(true)).count(),
        "blocks": per_file.iter().map(|r| r["blocks"].as_u64().unwrap_or(0)).sum::<u64>(),
        "padas": per_file.iter().map(|r| r["padas"].as_u64().unwrap_or(0)).sum::<u64>(),
        "sandhi_ok": per_file.iter().map(|r| r["sandhi_ok"].as_u64().unwrap_or(0)).sum::<u64>(),
        "sandhi_fail_count": per_file.iter().map(|r| r["sandhi_fail"].as_array().map(|a| a.len()).unwrap_or(0)).sum::<usize>(),
        "multi_udatta_count": per_file.iter().map(|r| r["multi_udatta"].as_array().map(|a| a.len()).unwrap_or(0)).sum::<usize>(),
        "unmapped_syllables": per_file.iter().map(|r| r["unmapped"].as_u64().unwrap_or(0)).sum::<u64>(),
        "per_file": per_file,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_taittiriya_orthography() {
        assert_eq!(normalize_taittiriya_orthography("आतपँ॒ स्तप॑न्"), "आतपं॒स्तप॑न्");
        assert_eq!(normalize_taittiriya_orthography("सं वत्सरः"), "संवत्सरः");
        assert_eq!(normalize_taittiriya_orthography("क्ष॒त्त्रम् र्त्तम्"), "क्ष॒त्रम् र्तम्");
    }

    #[test]
    fn test_add_padapathas_skips_js_include_and_handles_tb_mula() {
        let mut lex = UnifiedVedicLexicon::default();
        // 1. Inside js_include must NEVER be edited; VP followed by js_include must NOT get a stray padapatha.
        let host_md = "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nइ᳓न्द्रः ।\n</details>\n\n<div class=\"js_include\" title=\"सर्वाष् टीकाः\" url=\"/foo/bar.md\">\n<details open><summary><h4>सर्वाष् टीकाः …{Loading}…</h4></summary>\n<details><summary>मूलम् - तैत्तिरीय-ब्राह्मणम्</summary>\n\nअ॒भिति॑ष्ठ पृतन्य॒तः ।\n</details>\n</details>\n</div>\n";
        let (out_host, res_host) = add_padapathas_to_markdown(host_md, &mut lex, false);
        assert_eq!(out_host, host_md);
        assert!(res_host.is_empty());

        // 2. Native `मूलम् - तैत्तिरीय-ब्राह्मणम्` without padapatha gets one directly below it.
        let static_md = "+++\ntitle = \"test\"\n+++\n\n<details><summary>मूलम् - तैत्तिरीय-ब्राह्मणम्</summary>\n\nअध॑रे सन्तु॒ शत्र॑वः ।\n</details>\n\n<details><summary>सायण-टीका</summary>\n\nव्याख्या ।\n</details>\n";
        let (out_static, res_static) = add_padapathas_to_markdown(static_md, &mut lex, false);
        assert_eq!(res_static.len(), 1);
        assert!(out_static.contains("<details><summary>पद-पाठः (यान्त्रिकः)</summary>"));
        assert!(
            out_static.find("पद-पाठः (यान्त्रिकः)").unwrap()
                < out_static.find("सायण-टीका").unwrap()
        );
        // Idempotent second pass:
        let (out_static2, res_static2) = add_padapathas_to_markdown(&out_static, &mut lex, false);
        assert_eq!(out_static2, out_static);
        assert!(res_static2.is_empty());

        // 3. Cluster that already has a canonical `पदपाठः` after a sibling `मूलम्` is skipped.
        let shared_md = "<details><summary>मूलम् - तैत्तिरीय-ब्राह्मणम्</summary>\n\nअध॑रे सन्तु॒ शत्र॑वः ।\n</details>\n\n<details><summary>मूलम् - शौनकम्</summary>\n\nअध॑रे ।\n</details>\n\n<details><summary>पदपाठः</summary>\n\nअध॑रे ।\n</details>\n";
        let (out_shared, res_shared) = add_padapathas_to_markdown(shared_md, &mut lex, false);
        assert_eq!(out_shared, shared_md);
        assert!(res_shared.is_empty());
    }

    #[test]
    fn test_justify_bare_padapatha_emits_bullets_with_rules() {
        let mut lex = UnifiedVedicLexicon::default();
        let tables = load_grammar_tables(None);
        let counter = VedicCorpusCounter::new();
        let md = "<details><summary>मूलम् - तैत्तिरीय-ब्राह्मणम्</summary>\n\nअ॒भिति॑ष्ठ पृतन्य॒तः ।\nअध॑रे सन्तु॒ शत्र॑वः ।\nइन्द्र॑ इव वृत्र॒हा ति॑ष्ठ ।\nअ॒पः क्षेत्रा॑णि स॒ञ्जय॑न् ।\n</details>\n\n<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\nअभि᳓ । तिष्ठ । पृतन्यतः᳓ । अ᳓धरे । सन्तु । श᳓त्रवः । इ᳓न्द्रः । इव । वृत्र-हा᳓ । तिष्ठ । अपः᳓ । क्षे᳓त्राणि । सं-ज᳓यन् ।\n</details>\n";
        let (out, n) =
            justify_bare_padapathas_in_markdown(md, &mut lex, &tables, &counter, Some("TB"));
        assert_eq!(n, 1);
        assert!(out.contains("- तिष्ठ (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)"));
        assert!(out.contains("- सन्तु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)"));
        assert!(out.contains("- इव (अनुदात्तम्, पा॰ ८.१.१८)"));
        // Idempotent second pass:
        let (out2, n2) =
            justify_bare_padapathas_in_markdown(&out, &mut lex, &tables, &counter, Some("TB"));
        assert_eq!(n2, 0);
        assert_eq!(out2, out);
    }
}
