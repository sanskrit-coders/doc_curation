//! 3-state Viterbi ŚB accent decoder, segmentation ambiguity gate, & kaṇḍikā solver.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use super::{
    always_anudatta_enclitics, clean_shri_geminates, clean_visvara_for_sandhi, deva_to_slp,
    detect_clause_contexts, fast_apply_us_marks, fast_apply_vp_marks, fast_extract_sb_syllables,
    fast_scan_deva_marks_and_glides, fast_syllable_count, format_corpus_prov,
    generate_pada_candidates, hyphenate_compound_pada, inv_vowel_sandhi, is_slp_vowel,
    is_upasarga_deva, never_single_pada_slp, normalize_lookup_key, parse_sb_markdown_clusters,
    slp_to_deva, split_vp_with_diagnostics, strip_leading_upasargas_tinanta, build_clean_vp_base, ClauseContext,
    KandikaCluster, PadaCandidate, SolveResult, UnifiedVedicLexicon, US_SVARITA, US_UDATTA,
};
use crate::sanskrit::accent::reconciler::{
    extract_vp_pieces, flatten_pp_syllables, has_us_accents, map_pp_to_vp_syllables,
    merged_valid_marks, no_punct_between, pp_member_starts, reconcile_markdown_blocks,
    skip_elided_avagraha_lead, PadapathaItem, VpPiece,
};
use crate::sanskrit::accent::sandhi_check::verify_mantra_sandhi;
use crate::sanskrit::accent::shatapatha::{
    align_key_sequences, audit_padapatha_against_sb, build_sb_vp_from_padapatha,
    format_padapatha_block, normalize_sb_orthography, strip_shri_pratika, strip_weber_footnotes,
    SbAuditReport,
};
use crate::sanskrit::accent::validator::validate_accented_markdown_auto;

pub fn sb_step_cost(
    cur_u: &str,
    nxt_u: Option<&str>,
    act_w: Option<&str>,
    act_s: Option<&str>,
    is_last: bool,
) -> (f64, bool) {
    let (ew, es) = if nxt_u == Some("S") {
        ("G", "H")
    } else if cur_u == "U" && (nxt_u == Some("") || nxt_u.is_none()) {
        ("H", "H")
    } else {
        ("", "")
    };
    let (w_ok, s_ok) = if is_last && nxt_u.is_none() {
        let wo = act_w.map(|a| {
            a == ew
                || (cur_u == "U" && matches!(a, "H" | ""))
                || (cur_u.is_empty() && matches!(a, "" | "G" | "H"))
                || (cur_u == "S" && matches!(a, "" | "G"))
        });
        let so = act_s.map(|a| {
            a == es
                || (cur_u == "U" && matches!(a, "H" | ""))
                || (cur_u.is_empty() && matches!(a, "" | "H"))
                || (cur_u == "S" && matches!(a, "" | "H"))
        });
        (wo, so)
    } else {
        (act_w.map(|a| a == ew), act_s.map(|a| a == es))
    };

    match (w_ok, s_ok) {
        (None, None) => (0.0, false),
        (Some(true), Some(true) | None) | (None, Some(true)) => (0.0, false),
        (Some(true), Some(false)) => (0.35, false),
        (Some(false), Some(true)) => (0.40, false),
        _ => (12.0, true),
    }
}

pub fn transition_syntax_cost(prev_c: &PadaCandidate, cur_c: &PadaCandidate) -> f64 {
    if prev_c.role == "gati_sub" {
        return if matches!(cur_c.role.as_str(), "gati_sub" | "tinanta_sub") {
            0.0
        } else {
            1000.0
        };
    }
    if prev_c.role == "gati_chain" {
        return if matches!(cur_c.role.as_str(), "gati_main" | "gati_chain") {
            0.0
        } else {
            1000.0
        };
    }
    if prev_c.role == "gati_main" && matches!(cur_c.role.as_str(), "gati_main" | "gati_chain") {
        return 80.0;
    }
    if prev_c.role == "gati_main" && cur_c.role == "tinanta_sub" {
        return 80.0;
    }
    if prev_c.role == "gati_main" && cur_c.role == "tinanta_main" {
        return -0.2;
    }
    0.0
}

#[derive(Clone)]
enum VpSylInfo {
    Unmapped,
    Single {
        owner: usize,
        pada: usize,
        syl: usize,
        skip_av: bool,
    },
    Merge {
        owner: usize,
        p1: usize,
        s1: usize,
        p2: usize,
        s2: usize,
        pp_s1: usize,
        pp_s2: usize,
        pc: VpPiece,
        vsi: usize,
        next_starts_av: bool,
    },
}

impl VpSylInfo {
    fn owner(&self) -> Option<usize> {
        match self {
            VpSylInfo::Unmapped => None,
            VpSylInfo::Single { owner, .. } | VpSylInfo::Merge { owner, .. } => Some(*owner),
        }
    }
}

pub struct ViterbiDiag {
    pub ctxs: Vec<ClauseContext>,
    pub vp_pieces: Vec<VpPiece>,
    pub base_us: Vec<String>,
    pub both_disagree_count: usize,
    pub unaligned_count: usize,
    pub disagree_indices: Vec<usize>,
    pub act_w: Vec<Option<String>>,
    pub act_s: Vec<Option<String>>,
    pub vp_meta: Vec<(usize, usize)>,
    vp_syl_info: Vec<VpSylInfo>,
}

#[allow(clippy::too_many_arguments)]
fn eval_vp_syl_mark(
    v: usize,
    cur_i: usize,
    prev_c: Option<&PadaCandidate>,
    cur_c: &PadaCandidate,
    prev_vp_u: &str,
    vp_syl_info: &[VpSylInfo],
    act_w: &[Option<String>],
    act_s: &[Option<String>],
    pp_keys: &[(String, String)],
) -> String {
    match &vp_syl_info[v] {
        VpSylInfo::Unmapped => String::new(),
        VpSylInfo::Single {
            pada,
            syl,
            skip_av,
            ..
        } => {
            if *skip_av || *pada != cur_i {
                String::new()
            } else {
                cur_c.marks.get(*syl).cloned().unwrap_or_default()
            }
        }
        VpSylInfo::Merge {
            p1,
            s1,
            p2,
            s2,
            pp_s1,
            pp_s2,
            pc,
            vsi,
            next_starts_av,
            ..
        } => {
            let r1 = if *p1 == cur_i {
                cur_c.marks.get(*s1).cloned().unwrap_or_default()
            } else {
                prev_c
                    .and_then(|pc_cand| pc_cand.marks.get(*s1).cloned())
                    .unwrap_or_default()
            };
            let r2 = if *p2 == cur_i {
                cur_c.marks.get(*s2).cloned().unwrap_or_default()
            } else {
                prev_c
                    .and_then(|pc_cand| pc_cand.marks.get(*s2).cloned())
                    .unwrap_or_default()
            };
            let mut prev_cue = false;
            if v > 0 {
                if act_w[v - 1].as_deref() == Some("G") {
                    prev_cue = true;
                } else if act_s[v - 1].as_deref() == Some("H")
                    && (prev_vp_u.is_empty() || prev_vp_u == "S")
                {
                    prev_cue = true;
                }
            }
            let mut local_refs = vec![String::new(); pp_keys.len()];
            local_refs[*pp_s1] = r1;
            local_refs[*pp_s2] = r2;
            let (_, pref) = merged_valid_marks(
                &local_refs,
                pp_keys,
                pc,
                *vsi,
                *pp_s1,
                *pp_s2,
                *next_starts_av,
                true,
                prev_cue,
                *s2 == 0,
                &[],
            );
            pref
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_v_seq(
    v: usize,
    seq: &[PadaCandidate],
    prev_u: &str,
    vp_syl_info: &[VpSylInfo],
    act_w: &[Option<String>],
    act_s: &[Option<String>],
    pp_keys: &[(String, String)],
) -> String {
    match &vp_syl_info[v] {
        VpSylInfo::Unmapped => String::new(),
        VpSylInfo::Single {
            pada,
            syl,
            skip_av,
            ..
        } => {
            if *skip_av {
                String::new()
            } else {
                seq[*pada].marks.get(*syl).cloned().unwrap_or_default()
            }
        }
        VpSylInfo::Merge {
            p1,
            s1,
            p2,
            s2,
            pp_s1,
            pp_s2,
            pc,
            vsi,
            next_starts_av,
            ..
        } => {
            let r1 = seq[*p1].marks.get(*s1).cloned().unwrap_or_default();
            let r2 = seq[*p2].marks.get(*s2).cloned().unwrap_or_default();
            let mut prev_cue = false;
            if v > 0 {
                if act_w[v - 1].as_deref() == Some("G") {
                    prev_cue = true;
                } else if act_s[v - 1].as_deref() == Some("H")
                    && (prev_u.is_empty() || prev_u == "S")
                {
                    prev_cue = true;
                }
            }
            let mut local_refs = vec![String::new(); pp_keys.len()];
            local_refs[*pp_s1] = r1;
            local_refs[*pp_s2] = r2;
            let (_, pref) = merged_valid_marks(
                &local_refs,
                pp_keys,
                pc,
                *vsi,
                *pp_s1,
                *pp_s2,
                *next_starts_av,
                true,
                prev_cue,
                *s2 == 0,
                &[],
            );
            pref
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn find_masked_ambiguous_padas(
    chosen: &[PadaCandidate],
    all_cands: &[Vec<PadaCandidate>],
    vp_syl_info: &[VpSylInfo],
    act_w: &[Option<String>],
    act_s: &[Option<String>],
    pp_keys: &[(String, String)],
    next_first_mark: Option<&str>,
) -> (Vec<Value>, Vec<String>, usize, Vec<usize>) {
    let p_len = chosen.len();
    let n_vp = vp_syl_info.len();
    if p_len == 0 || n_vp == 0 {
        return (Vec::new(), Vec::new(), 0, Vec::new());
    }
    let mut base_us = vec![String::new(); n_vp];
    for v in 0..n_vp {
        let prev = if v > 0 { base_us[v - 1].as_str() } else { "" };
        base_us[v] = eval_v_seq(v, chosen, prev, vp_syl_info, act_w, act_s, pp_keys);
    }
    let mut base_sc = vec![0.0; n_vp];
    let mut base_bd = vec![0usize; n_vp];
    let mut disagree_indices = Vec::new();
    for v in 0..n_vp {
        let nxt = if v + 1 < n_vp {
            Some(base_us[v + 1].as_str())
        } else {
            next_first_mark
        };
        let (sc, bd) = sb_step_cost(
            &base_us[v],
            nxt,
            act_w[v].as_deref(),
            act_s[v].as_deref(),
            v + 1 == n_vp,
        );
        base_sc[v] = sc;
        base_bd[v] = usize::from(bd);
        if bd {
            disagree_indices.push(v);
        }
    }
    let total_base_sb: f64 = base_sc.iter().sum();
    let total_base_bd: usize = base_bd.iter().sum();

    let mut pada_vp_range: Vec<Option<(usize, usize)>> = vec![None; p_len];
    for (v, info) in vp_syl_info.iter().enumerate() {
        let touched: Vec<usize> = match info {
            VpSylInfo::Unmapped => Vec::new(),
            VpSylInfo::Single { pada, .. } => vec![*pada],
            VpSylInfo::Merge { p1, p2, .. } => vec![*p1, *p2],
        };
        for pi in touched {
            if pi < p_len {
                pada_vp_range[pi] = Some(match pada_vp_range[pi] {
                    None => (v, v),
                    Some((lo, hi)) => (lo.min(v), hi.max(v)),
                });
            }
        }
    }

    let mut ambig = Vec::new();
    let mut trial = chosen.to_vec();
    for i in 0..p_len {
        let Some((v_lo, v_hi)) = pada_vp_range[i] else {
            continue;
        };
        let u_hi = (n_vp - 1).min(v_hi + 1);
        let s_lo = v_lo.saturating_sub(1);
        let s_hi = u_hi;

        let best_c = chosen[i].clone();
        let mut alt_seen = HashSet::new();
        alt_seen.insert(best_c.marks.clone());
        let mut alts = Vec::new();

        for cand in &all_cands[i] {
            if alt_seen.contains(&cand.marks) {
                continue;
            }
            if i > 0 && transition_syntax_cost(&chosen[i - 1], cand) >= 50.0 {
                continue;
            }
            if i + 1 < p_len && transition_syntax_cost(cand, &chosen[i + 1]) >= 50.0 {
                continue;
            }
            if cand.role == "enclitic" && cand.prior_cost >= 10.0 {
                continue;
            }
            if matches!(cand.role.as_str(), "voc_init" | "voc_noninit") && cand.prior_cost >= 1.0 {
                continue;
            }
            if cand.role == "guess" {
                continue;
            }
            trial[i] = cand.clone();
            let mut local_u: HashMap<usize, String> = HashMap::new();
            for v in v_lo..=u_hi {
                let pu = if v > 0 {
                    local_u
                        .get(&(v - 1))
                        .map(String::as_str)
                        .unwrap_or_else(|| base_us[v - 1].as_str())
                } else {
                    ""
                };
                let val = eval_v_seq(v, &trial, pu, vp_syl_info, act_w, act_s, pp_keys);
                local_u.insert(v, val);
            }
            let mut delta_sb = 0.0;
            let mut delta_bd = 0isize;
            for v in s_lo..=s_hi {
                let cu = local_u.get(&v).unwrap_or(&base_us[v]);
                let nu = if v + 1 < n_vp {
                    Some(local_u.get(&(v + 1)).unwrap_or(&base_us[v + 1]).as_str())
                } else {
                    next_first_mark
                };
                let (sc, bd) = sb_step_cost(
                    cu,
                    nu,
                    act_w[v].as_deref(),
                    act_s[v].as_deref(),
                    v + 1 == n_vp,
                );
                delta_sb += sc - base_sc[v];
                delta_bd += isize::from(bd) - (base_bd[v] as isize);
            }
            let trial_bd = (total_base_bd as isize) + delta_bd;
            let trial_sb = total_base_sb + delta_sb;
            if trial_bd == 0 && trial_sb <= total_base_sb + 0.05 {
                if cand.role == "compound" && best_c.role == "nominal" && best_c.prior_cost <= 0.15 {
                    continue;
                }
                if best_c.role == "tinanta_main"
                    && cand.role == "tinanta_sub"
                    && (cand.prior_cost - best_c.prior_cost) >= 1.2
                {
                    continue;
                }
                alt_seen.insert(cand.marks.clone());
                alts.push(json!({
                    "ref": cand.r#ref,
                    "role": cand.role,
                    "prov": cand.prov,
                    "sb_cost": (trial_sb * 100.0).round() / 100.0,
                }));
            }
        }
        trial[i] = best_c.clone();
        if !alts.is_empty() {
            ambig.push(json!({
                "pada_idx": i,
                "chosen": best_c.r#ref,
                "chosen_role": best_c.role,
                "chosen_prov": best_c.prov,
                "alternatives": alts,
            }));
        }
    }
    (ambig, base_us, total_base_bd, disagree_indices)
}

#[allow(clippy::too_many_arguments)]
pub fn decode_sb_accents_viterbi_full(
    vp_clean: &str,
    padas_bare: &[String],
    weber_text: &str,
    shri_text: &str,
    lex: &mut UnifiedVedicLexicon,
    next_first_mark: Option<&str>,
    clause_ids: Option<&[usize]>,
    minor_breaks: &HashSet<usize>,
    witness_mode: &str,
) -> (Vec<PadapathaItem>, Vec<Value>, Vec<(String, usize)>, Option<ViterbiDiag>) {
    if padas_bare.is_empty() {
        return (Vec::new(), Vec::new(), Vec::new(), None);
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
    let vp_pieces = extract_vp_pieces(vp_clean);
    let (pp_keys, pp_meta, _, _) = flatten_pp_syllables(&dummy_items);
    let pp_starts = pp_member_starts(&dummy_items);
    let mut pp_pada_syl_counts = vec![0usize; padas_bare.len()];
    for &(pi, _) in &pp_meta {
        pp_pada_syl_counts[pi] += 1;
    }
    let vp_keys: Vec<(String, String)> = vp_pieces.iter().flat_map(|pc| pc.keys.iter().cloned()).collect();
    let vp_meta: Vec<(usize, usize)> = vp_pieces
        .iter()
        .enumerate()
        .flat_map(|(pi, pc)| (0..pc.keys.len()).map(move |si| (pi, si)))
        .collect();
    let pc_syl_sources = map_pp_to_vp_syllables(
        vp_clean,
        &vp_pieces,
        &pp_keys,
        &pp_meta,
        &vp_keys,
        &vp_meta,
        &pp_starts,
    );

    let weber_syls = if !weber_text.is_empty() {
        fast_extract_sb_syllables(weber_text, "weber")
    } else {
        Vec::new()
    };
    let shri_syls = if !shri_text.is_empty() {
        fast_extract_sb_syllables(shri_text, "shri")
    } else {
        Vec::new()
    };
    let w_keys: Vec<(String, String)> = weber_syls.iter().map(|s| s.key.clone()).collect();
    let s_keys: Vec<(String, String)> = shri_syls.iter().map(|s| s.key.clone()).collect();
    let vp_to_w = if !weber_syls.is_empty() {
        align_key_sequences(&vp_keys, &w_keys)
    } else {
        HashMap::new()
    };
    let vp_to_s = if !shri_syls.is_empty() {
        align_key_sequences(&vp_keys, &s_keys)
    } else {
        HashMap::new()
    };

    let n_vp = vp_keys.len();
    let act_w: Vec<Option<String>> = (0..n_vp)
        .map(|v| vp_to_w.get(&v).map(|&wi| weber_syls[wi].mark.clone()))
        .collect();
    let act_s: Vec<Option<String>> = (0..n_vp)
        .map(|v| vp_to_s.get(&v).map(|&si| shri_syls[si].mark.clone()))
        .collect();

    let mut vp_syl_info: Vec<VpSylInfo> = Vec::with_capacity(n_vp);
    let mut unmapped: Vec<(String, usize)> = Vec::new();
    for (pi, pc) in vp_pieces.iter().enumerate() {
        let next_starts_av = pi + 1 < vp_pieces.len()
            && vp_pieces[pi + 1].old.starts_with('ऽ')
            && no_punct_between(vp_clean, pc.end, vp_pieces[pi + 1].start);
        for (vsi, srcs) in pc_syl_sources[pi].iter().enumerate() {
            if srcs.is_empty() {
                unmapped.push((pc.old.clone(), vsi));
                vp_syl_info.push(VpSylInfo::Unmapped);
            } else {
                let src = &srcs[0];
                if src.len() == 1 {
                    let pp_si = src[0];
                    let (ii, si) = pp_meta[pp_si];
                    let skip_av = skip_elided_avagraha_lead(pc, &dummy_items[ii], si, vsi);
                    vp_syl_info.push(VpSylInfo::Single {
                        owner: ii,
                        pada: ii,
                        syl: si,
                        skip_av,
                    });
                } else {
                    let s1 = src[src.len() - 2];
                    let s2 = src[src.len() - 1];
                    let (i1, si1) = pp_meta[s1];
                    let (i2, si2) = pp_meta[s2];
                    vp_syl_info.push(VpSylInfo::Merge {
                        owner: i1.max(i2),
                        p1: i1,
                        s1: si1,
                        p2: i2,
                        s2: si2,
                        pp_s1: s1,
                        pp_s2: s2,
                        pc: pc.clone(),
                        vsi,
                        next_starts_av,
                    });
                }
            }
        }
    }

    let p_len = padas_bare.len();
    let mut owned_by_pada: Vec<Vec<usize>> = vec![Vec::new(); p_len];
    for (v, info) in vp_syl_info.iter().enumerate() {
        if let Some(ow) = info.owner() {
            if ow < p_len {
                owned_by_pada[ow].push(v);
            }
        }
    }

    let ctxs = detect_clause_contexts(padas_bare, vp_clean, lex, clause_ids, minor_breaks);
    let mut all_cands: Vec<Vec<PadaCandidate>> = Vec::with_capacity(p_len);

    for i in 0..p_len {
        let nxt_p = padas_bare.get(i + 1).map(String::as_str).unwrap_or("");
        let exp_syl = if pp_pada_syl_counts[i] > 0 {
            Some(pp_pada_syl_counts[i])
        } else {
            None
        };
        let mut c_list = generate_pada_candidates(&padas_bare[i], &ctxs[i], nxt_p, lex, exp_syl);
        if c_list.is_empty() {
            let zm = vec![String::new(); pp_pada_syl_counts[i].max(1)];
            c_list.push(PadaCandidate {
                r#ref: padas_bare[i].clone(),
                marks: zm,
                prov: "अनाम्नातम् (अनुमानम्)".to_string(),
                role: "guess".to_string(),
                solid: false,
                prior_cost: 5.0,
                is_vyat: false,
                ar: String::new(),
            });
        }
        let n_syl_i = pp_pada_syl_counts[i];
        let bare_i = normalize_lookup_key(&padas_bare[i]);
        if n_syl_i > 0
            && !is_upasarga_deva(&bare_i)
            && !always_anudatta_enclitics().contains(bare_i.as_str())
        {
            let mut existing_mks: HashSet<Vec<String>> =
                c_list.iter().map(|c| c.marks.clone()).collect();
            let form_hits_i = lex.lookup_form(&bare_i);
            for &v in &owned_by_pada[i] {
                let si_v = match &vp_syl_info[v] {
                    VpSylInfo::Single {
                        pada,
                        syl,
                        skip_av,
                        ..
                    } if *pada == i && !*skip_av => *syl,
                    VpSylInfo::Merge { p2, s2, .. } if *p2 == i => *s2,
                    _ => continue,
                };
                if si_v >= n_syl_i {
                    continue;
                }
                let aw_v = act_w[v].as_deref();
                let as_v = act_s[v].as_deref();
                if aw_v == Some("H") && as_v == Some("H") {
                    let w_mks: Vec<String> = (0..n_syl_i)
                        .map(|j| if j == si_v { "U".to_string() } else { String::new() })
                        .collect();
                    if existing_mks.insert(w_mks.clone()) {
                        let ref_w = fast_apply_us_marks(&padas_bare[i], &w_mks);
                        let corp_w = form_hits_i
                            .get(&w_mks)
                            .map(format_corpus_prov)
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "Weber-पाठः, श्रीधरादि-पाठः".to_string());
                        c_list.push(PadaCandidate {
                            r#ref: ref_w,
                            marks: w_mks,
                            prov: corp_w,
                            role: "witness_ws".to_string(),
                            solid: true,
                            prior_cost: 1.6,
                            is_vyat: false,
                            ar: String::new(),
                        });
                    }
                } else if (aw_v == Some("H") && as_v.is_none())
                    || (as_v == Some("H") && aw_v.is_none())
                {
                    let w_mks: Vec<String> = (0..n_syl_i)
                        .map(|j| if j == si_v { "U".to_string() } else { String::new() })
                        .collect();
                    if existing_mks.insert(w_mks.clone()) {
                        let ref_w = fast_apply_us_marks(&padas_bare[i], &w_mks);
                        let fallback_p = if aw_v == Some("H") {
                            "Weber-पाठः"
                        } else if witness_mode == "single" {
                            "काण्व-मूल-पाठः"
                        } else {
                            "श्रीधरादि-पाठः"
                        };
                        let corp_w = form_hits_i
                            .get(&w_mks)
                            .map(format_corpus_prov)
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| fallback_p.to_string());
                        c_list.push(PadaCandidate {
                            r#ref: ref_w,
                            marks: w_mks,
                            prov: corp_w,
                            role: "witness_single".to_string(),
                            solid: true,
                            prior_cost: 2.0,
                            is_vyat: false,
                            ar: String::new(),
                        });
                    }
                }
                if v > 0
                    && act_w[v - 1].as_deref() == Some("G")
                    && (bare_i.contains("्य")
                        || bare_i.contains("्व")
                        || bare_i.contains("िय")
                        || bare_i.contains("ुव"))
                {
                    let s_mks: Vec<String> = (0..n_syl_i)
                        .map(|j| if j == si_v { "S".to_string() } else { String::new() })
                        .collect();
                    if existing_mks.insert(s_mks.clone()) {
                        let ref_s = fast_apply_us_marks(&padas_bare[i], &s_mks);
                        let fallback_p = if act_s[v - 1].as_deref() == Some("H") {
                            "Weber-पाठः, श्रीधरादि-पाठः"
                        } else {
                            "Weber-पाठः"
                        };
                        let corp_s = form_hits_i
                            .get(&s_mks)
                            .map(format_corpus_prov)
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| fallback_p.to_string());
                        c_list.push(PadaCandidate {
                            r#ref: ref_s,
                            marks: s_mks,
                            prov: corp_s,
                            role: "witness_ws".to_string(),
                            solid: true,
                            prior_cost: 1.6,
                            is_vyat: false,
                            ar: String::new(),
                        });
                    }
                }
            }
        }
        all_cands.push(c_list);
    }

    type DpState = (usize, String);
    let mut dp: Vec<HashMap<DpState, (f64, f64, Option<DpState>)>> = vec![HashMap::new(); p_len];
    for cur_i in 0..p_len {
        let v_list = &owned_by_pada[cur_i];
        let cands_i = &all_cands[cur_i];
        if cur_i == 0 {
            for (k, c) in cands_i.iter().enumerate() {
                let init_pen = if c.role == "enclitic" { 1000.0 } else { 0.0 };
                let mut sb_c = 0.0;
                let mut last_u = String::new();
                let mut last_v: isize = -1;
                for &v in v_list {
                    let u_v = eval_vp_syl_mark(
                        v, cur_i, None, c, &last_u, &vp_syl_info, &act_w, &act_s, &pp_keys,
                    );
                    if last_v >= 0 {
                        let lv = last_v as usize;
                        sb_c += sb_step_cost(
                            &last_u,
                            Some(&u_v),
                            act_w[lv].as_deref(),
                            act_s[lv].as_deref(),
                            false,
                        )
                        .0;
                    }
                    last_u = u_v;
                    last_v = v as isize;
                }
                let tot = c.prior_cost + init_pen + sb_c;
                let st = (k, last_u);
                if dp[0].get(&st).is_none_or(|(ot, _, _)| tot < *ot) {
                    dp[0].insert(st, (tot, sb_c, None));
                }
            }
        } else {
            let mut prev_v_last: isize = -1;
            for back in (0..cur_i).rev() {
                if let Some(&lv) = owned_by_pada[back].last() {
                    prev_v_last = lv as isize;
                    break;
                }
            }
            let cands_prev = &all_cands[cur_i - 1];
            let prev_entries: Vec<(DpState, (f64, f64))> = dp[cur_i - 1]
                .iter()
                .map(|(st, (pt, ps, _))| (st.clone(), (*pt, *ps)))
                .collect();
            for ((pk, prev_u), (p_tot, p_sb)) in prev_entries {
                let pcand = &cands_prev[pk];
                for (k, c) in cands_i.iter().enumerate() {
                    let syn_c = transition_syntax_cost(pcand, c);
                    if syn_c >= 900.0 {
                        continue;
                    }
                    let mut sb_c = 0.0;
                    let mut last_u = prev_u.clone();
                    let mut last_v = prev_v_last;
                    for &v in v_list {
                        let u_v = eval_vp_syl_mark(
                            v,
                            cur_i,
                            Some(pcand),
                            c,
                            &last_u,
                            &vp_syl_info,
                            &act_w,
                            &act_s,
                            &pp_keys,
                        );
                        if last_v >= 0 {
                            let lv = last_v as usize;
                            sb_c += sb_step_cost(
                                &last_u,
                                Some(&u_v),
                                act_w[lv].as_deref(),
                                act_s[lv].as_deref(),
                                false,
                            )
                            .0;
                        }
                        last_u = u_v;
                        last_v = v as isize;
                    }
                    let tot = p_tot + c.prior_cost + syn_c + sb_c;
                    let st = (k, last_u);
                    if dp[cur_i].get(&st).is_none_or(|(ot, _, _)| tot < *ot) {
                        dp[cur_i].insert(st, (tot, p_sb + sb_c, Some((pk, prev_u.clone()))));
                    }
                }
            }
        }
    }

    let mut best_end_st: Option<DpState> = None;
    let mut best_end_tot = f64::INFINITY;
    for (st, (tot, _, _)) in &dp[p_len - 1] {
        if matches!(
            all_cands[p_len - 1][st.0].role.as_str(),
            "gati_sub" | "gati_chain"
        ) {
            continue;
        }
        let end_sb = if n_vp > 0 {
            sb_step_cost(
                &st.1,
                next_first_mark,
                act_w[n_vp - 1].as_deref(),
                act_s[n_vp - 1].as_deref(),
                true,
            )
            .0
        } else {
            0.0
        };
        if tot + end_sb < best_end_tot {
            best_end_tot = tot + end_sb;
            best_end_st = Some(st.clone());
        }
    }

    let chosen: Vec<PadaCandidate> = if let Some(mut st) = best_end_st {
        let mut chosen_idxs = vec![0usize; p_len];
        for i in (0..p_len).rev() {
            chosen_idxs[i] = st.0;
            if let Some(nxt_st) = dp[i][&st].2.clone() {
                st = nxt_st;
            } else {
                break;
            }
        }
        (0..p_len).map(|i| all_cands[i][chosen_idxs[i]].clone()).collect()
    } else {
        all_cands.iter().map(|cs| cs[0].clone()).collect()
    };

    let (ambiguous_padas, base_us, both_disagree_count, disagree_indices) =
        find_masked_ambiguous_padas(
            &chosen,
            &all_cands,
            &vp_syl_info,
            &act_w,
            &act_s,
            &pp_keys,
            next_first_mark,
        );
    let items: Vec<PadapathaItem> = chosen
        .into_iter()
        .map(|c| PadapathaItem {
            ar: c.r#ref.clone(),
            r#ref: c.r#ref,
            prov: c.prov,
            vyat: false,
            solid: c.solid,
        })
        .collect();
    let unaligned_count = act_w
        .iter()
        .zip(act_s.iter())
        .filter(|(aw, as_)| aw.is_none() && as_.is_none())
        .count();
    let diag = ViterbiDiag {
        ctxs,
        vp_pieces,
        base_us,
        both_disagree_count,
        unaligned_count,
        disagree_indices,
        act_w,
        act_s,
        vp_meta,
        vp_syl_info,
    };
    (items, ambiguous_padas, unmapped, Some(diag))
}

pub fn decode_sb_accents_viterbi(
    vp_clean: &str,
    padas_bare: &[String],
    weber_text: &str,
    shri_text: &str,
    lex: &mut UnifiedVedicLexicon,
    next_first_mark: Option<&str>,
    clause_ids: Option<&[usize]>,
) -> (Vec<PadapathaItem>, Vec<Value>, Vec<(String, usize)>) {
    let minor = HashSet::new();
    let (items, ambig, unmapped, _) = decode_sb_accents_viterbi_full(
        vp_clean,
        padas_bare,
        weber_text,
        shri_text,
        lex,
        next_first_mark,
        clause_ids,
        &minor,
        "dual",
    );
    (items, ambig, unmapped)
}

fn fwd_vowel_sandhi(x: char, y: char) -> Option<char> {
    for sv in ['A', 'I', 'U', 'F', 'e', 'o', 'E', 'O'] {
        if let Some(pairs) = inv_vowel_sandhi(sv) {
            for &(px, py) in pairs {
                if px.len() == 1 && py.len() == 1 && px.starts_with(x) && py.starts_with(y) {
                    return Some(sv);
                }
            }
        }
    }
    None
}

fn vowel_len_norm(slp: &str) -> String {
    slp.chars()
        .map(|c| match c {
            'A' => 'a',
            'I' => 'i',
            'U' => 'u',
            'F' => 'f',
            _ => c,
        })
        .collect()
}

fn post_process_split_word(w_slp: &str, lex: &mut UnifiedVedicLexicon) -> Vec<String> {
    if let Some(split_tin) = strip_leading_upasargas_tinanta(w_slp, lex) {
        split_tin
    } else {
        vec![hyphenate_compound_pada(&slp_to_deva(w_slp), lex)]
    }
}

fn alternative_segmentations(
    padas: &[String],
    lex: &mut UnifiedVedicLexicon,
    min_score: i64,
) -> Vec<(usize, usize, Vec<String>, String)> {
    let known = |w: &str, lex: &mut UnifiedVedicLexicon| -> bool {
        !w.is_empty() && (w.len() > 1 || w == "A" || w == "u") && lex.word_score_slp(w) >= min_score
    };
    let known_joined = |w: &str, lex: &mut UnifiedVedicLexicon| -> bool {
        known(w, lex) || lex.form_accents.contains_key(&slp_to_deva(w))
    };

    let mut out = Vec::new();
    let slps: Vec<String> = padas
        .iter()
        .map(|p| deva_to_slp(&normalize_lookup_key(p).replace('-', "")))
        .collect();
    for i in 0..padas.len().saturating_sub(1) {
        let a = &slps[i];
        let b = &slps[i + 1];
        if a.is_empty() || b.is_empty() {
            continue;
        }
        let mut alts: Vec<Vec<String>> = Vec::new();
        let a_last = a.chars().last().unwrap();
        let b_first = b.chars().next().unwrap();
        if "AEOeoIU".contains(a_last) && !is_slp_vowel(b_first) {
            if let Some(pairs) = inv_vowel_sandhi(a_last) {
                for &(x, y) in pairs {
                    if matches!(x, "aH" | "AH") {
                        continue;
                    }
                    let a2 = format!("{}{x}", &a[..a.len() - 1]);
                    let b2 = format!("{y}{b}");
                    if known(&a2, lex) && known(&b2, lex) {
                        alts.push(vec![a2, b2]);
                    }
                }
            }
        } else if is_slp_vowel(a_last) && is_slp_vowel(b_first) {
            if let Some(sv) = fwd_vowel_sandhi(a_last, b_first) {
                let a2 = format!("{}{sv}", &a[..a.len() - 1]);
                let b2 = b[1..].to_string();
                if !b2.is_empty()
                    && !is_slp_vowel(b2.chars().next().unwrap())
                    && known(&a2, lex)
                    && known(&b2, lex)
                {
                    alts.push(vec![a2, b2]);
                }
                if let Some(pairs) = inv_vowel_sandhi(sv) {
                    for &(x, y) in pairs {
                        if matches!(x, "aH" | "AH")
                            || (x.len() == 1 && y.len() == 1 && x.starts_with(a_last) && y.starts_with(b_first))
                        {
                            continue;
                        }
                        let a2 = format!("{}{x}", &a[..a.len() - 1]);
                        let b2 = format!("{y}{}", &b[1..]);
                        if known(&a2, lex) && known(&b2, lex) {
                            alts.push(vec![a2, b2]);
                        }
                    }
                }
                let joined = format!("{}{sv}{}", &a[..a.len() - 1], &b[1..]);
                if known_joined(&joined, lex) {
                    alts.push(vec![joined]);
                }
            }
        }
        if !is_slp_vowel(b_first) && !a.ends_with('H') {
            let joined = format!("{a}{b}");
            if known_joined(&joined, lex) {
                alts.push(vec![joined]);
            }
        }
        for alt in alts {
            if alt.len() == 2 && &alt[1] == b && vowel_len_norm(&alt[0]) == vowel_len_norm(a) {
                continue;
            }
            if alt.len() == 2 && &alt[0] == a && &alt[1] == b {
                continue;
            }
            let mut repl = Vec::new();
            for w in &alt {
                repl.extend(post_process_split_word(w, lex));
            }
            let cur_bare: Vec<String> = padas[i..i + 2].iter().map(|p| normalize_lookup_key(p)).collect();
            let rep_bare: Vec<String> = repl.iter().map(|p| normalize_lookup_key(p)).collect();
            if rep_bare == cur_bare {
                continue;
            }
            out.push((
                i,
                2,
                repl.clone(),
                format!("{}|{}", padas[i..i + 2].join("+"), repl.join("+")),
            ));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn find_segmentation_ambiguities(
    vp_clean: &str,
    padas: &[String],
    clause_ids: &[usize],
    minor_breaks: &HashSet<usize>,
    weber: &str,
    shri: &str,
    lex: &mut UnifiedVedicLexicon,
    next_first_mark: Option<&str>,
    max_alts: usize,
) -> Vec<String> {
    let mut found = Vec::new();
    for (i, n_rep, repl, label) in alternative_segmentations(padas, lex, 20)
        .into_iter()
        .take(max_alts)
    {
        let mut alt_padas = padas[..i].to_vec();
        alt_padas.extend(repl.iter().cloned());
        alt_padas.extend(padas[i + n_rep..].iter().cloned());
        if !verify_mantra_sandhi(&alt_padas, vp_clean, None, true).0 {
            continue;
        }
        let shift = repl.len() as isize - n_rep as isize;
        let mut alt_cids = clause_ids[..i].to_vec();
        alt_cids.extend(std::iter::repeat(clause_ids[i]).take(repl.len()));
        alt_cids.extend(clause_ids[i + n_rep..].iter().copied());
        let alt_mb: HashSet<usize> = minor_breaks
            .iter()
            .map(|&m| if m <= i { m } else { (m as isize + shift).max(0) as usize })
            .collect();
        let (_, _, unm, vd_opt) = decode_sb_accents_viterbi_full(
            vp_clean,
            &alt_padas,
            weber,
            shri,
            lex,
            next_first_mark,
            Some(&alt_cids),
            &alt_mb,
            "dual",
        );
        if let Some(vd) = vd_opt {
            if unm.is_empty() && vd.both_disagree_count == 0 && vd.unaligned_count == 0 {
                found.push(label);
            }
        }
    }
    found
}

fn summarize_lexicon_hits(
    padas_bare: &[String],
    lex: &mut UnifiedVedicLexicon,
    limit: usize,
) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut hits = Vec::new();
    for p in padas_bare {
        let key = normalize_lookup_key(p);
        if !seen.insert(key.clone()) || key.chars().count() < 2 {
            continue;
        }
        let mut parts = Vec::new();
        let f_hits = lex.lookup_form(&key);
        if !f_hits.is_empty() {
            let mut top: Vec<_> = f_hits.into_iter().collect();
            top.sort_by(|a, b| {
                b.1.values()
                    .sum::<i64>()
                    .cmp(&a.1.values().sum::<i64>())
            });
            for (mks, srcs) in top.into_iter().take(3) {
                let acc = fast_apply_us_marks(&key, &mks);
                parts.push(format!("{acc} ({})", format_corpus_prov(&srcs)));
            }
        } else {
            for (mks, prov, _) in lex.project_stem_accents(&key).into_iter().take(2) {
                let acc = fast_apply_us_marks(&key, &mks);
                parts.push(format!("{acc} ({prov})"));
            }
        }
        if !parts.is_empty() {
            hits.push(format!("{key}: {}", parts.join(" | ")));
            if hits.len() >= limit {
                break;
            }
        }
    }
    hits
}

pub fn solve_kandika(
    cluster: &KandikaCluster,
    lex: &mut UnifiedVedicLexicon,
    kandika_id: &str,
    next_first_mark: Option<&str>,
    fast_pass1: bool,
    witness_mode: &str,
) -> SolveResult {
    let kid = if kandika_id.is_empty() {
        cluster.key()
    } else {
        kandika_id.to_string()
    };
    if cluster.weber.is_empty() && cluster.shri.is_empty() {
        return SolveResult {
            kandika_id: kid,
            heading: cluster.heading.clone(),
            sub_idx: cluster.sub_idx,
            status: "SKIPPED".to_string(),
            vp_clean: cluster.vp_body.clone(),
            vp_summary: cluster.vp_summary.clone(),
            vp_accented: cluster.vp_body.clone(),
            items: Vec::new(),
            padapatha_block: String::new(),
            preserve_vp: true,
            reasons: vec!["no_weber_or_shri".to_string()],
            audit: None,
            ambiguous_padas: Vec::new(),
            validation_issues: Vec::new(),
            reconciler_logs: Vec::new(),
            sandhi_ok: (false, false, false),
            unmapped: Vec::new(),
            lexicon_hits: Vec::new(),
            disagree_details: Vec::new(),
        };
    }

    let (vp_clean, preserve_vp) = if cluster.is_already_us {
        let s1 = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]")
            .unwrap()
            .replace_all(&cluster.vp_body, "$2");
        let s2 = Regex::new(r"(?s)\+\+\+.*?\+\+\+")
            .unwrap()
            .replace_all(&s1, " ");
        (sanscript::accent::strip_accents(&s2).trim().to_string(), true)
    } else {
        (
            build_clean_vp_base(&cluster.weber, &cluster.shri, &cluster.visvara).0,
            false,
        )
    };

    let (padas_bare, clause_ids, minor_breaks, morph_ambigs) =
        split_vp_with_diagnostics(&vp_clean, lex);
    if padas_bare.is_empty() {
        return SolveResult {
            kandika_id: kid,
            heading: cluster.heading.clone(),
            sub_idx: cluster.sub_idx,
            status: "NEEDS_ADJUDICATION".to_string(),
            vp_clean,
            vp_summary: cluster.vp_summary.clone(),
            vp_accented: String::new(),
            items: Vec::new(),
            padapatha_block: String::new(),
            preserve_vp,
            reasons: vec!["empty_padas".to_string()],
            audit: None,
            ambiguous_padas: Vec::new(),
            validation_issues: Vec::new(),
            reconciler_logs: Vec::new(),
            sandhi_ok: (false, false, false),
            unmapped: Vec::new(),
            lexicon_hits: Vec::new(),
            disagree_details: Vec::new(),
        };
    }

    let (items, ambiguous_padas, viterbi_unmapped, vdiag_opt) = decode_sb_accents_viterbi_full(
        &vp_clean,
        &padas_bare,
        &cluster.weber,
        &cluster.shri,
        lex,
        next_first_mark,
        Some(&clause_ids),
        &minor_breaks,
        witness_mode,
    );
    let vdiag = vdiag_opt.unwrap();
    let pp_block = format_padapatha_block(&items);
    let padas_ref: Vec<String> = items.iter().map(|it| it.r#ref.clone()).collect();
    let (ok_vp, fail_vp, win_vp, _) = verify_mantra_sandhi(&padas_ref, &vp_clean, None, true);
    let w_ref_clean = if !cluster.weber.is_empty() {
        normalize_sb_orthography(&strip_weber_footnotes(&cluster.weber))
    } else {
        String::new()
    };
    let s_ref_clean = if !cluster.shri.is_empty() {
        clean_shri_geminates(&normalize_sb_orthography(&strip_shri_pratika(&cluster.shri)))
    } else {
        String::new()
    };
    let (ok_w, fail_w, _, _) = if !w_ref_clean.is_empty() {
        verify_mantra_sandhi(&padas_ref, &w_ref_clean, None, true)
    } else {
        (false, 0, String::new(), String::new())
    };
    let (ok_s, fail_s, _, _) = if !s_ref_clean.is_empty() {
        verify_mantra_sandhi(&padas_ref, &s_ref_clean, None, true)
    } else {
        (false, 0, String::new(), String::new())
    };

    let mut ok_2of3 = if witness_mode == "single" && cluster.weber.is_empty() && !cluster.shri.is_empty() {
        ok_s
    } else {
        let mut ok = ok_w && ok_s;
        if !ok && (ok_w || ok_s) && !cluster.visvara.is_empty() {
            let v_ref = clean_visvara_for_sandhi(
                &cluster.visvara,
                if !w_ref_clean.is_empty() { &w_ref_clean } else { &s_ref_clean },
            );
            if !v_ref.is_empty() {
                ok = verify_mantra_sandhi(&padas_ref, &v_ref, None, true).0 && (ok_w || ok_s);
            }
        }
        ok
    };
    let _ = &mut ok_2of3;

    let mut reasons = Vec::new();
    if !ok_vp {
        reasons.push(format!("sandhi_vp_fail@{fail_vp}:{win_vp}"));
    }
    if !ok_2of3 {
        reasons.push(format!("sandhi_mula_fail(W={fail_w},S={fail_s})"));
    }
    reasons.extend(morph_ambigs.into_iter().take(4));
    if !viterbi_unmapped.is_empty() {
        reasons.push(format!("unmapped:{}", viterbi_unmapped.len()));
    }
    if vdiag.both_disagree_count > 0 {
        reasons.push(format!("disagree_syls:{}", vdiag.both_disagree_count));
    }
    if vdiag.unaligned_count > 0 {
        reasons.push(format!("unaligned_syls:{}", vdiag.unaligned_count));
    }
    let weak_padas: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| !it.solid || it.prov.contains("अनाम्नातम्"))
        .map(|(i, _)| i)
        .take(6)
        .collect();
    if !weak_padas.is_empty() {
        reasons.push(format!("weak_prov:{weak_padas:?}"));
    }
    if !ambiguous_padas.is_empty() {
        let idxs: Vec<u64> = ambiguous_padas
            .iter()
            .filter_map(|a| a["pada_idx"].as_u64())
            .take(6)
            .collect();
        reasons.push(format!("ambiguous_padas:{idxs:?}"));
    }
    if witness_mode != "single" && (cluster.weber.is_empty() || cluster.shri.is_empty()) {
        reasons.push("missing_one_sb_source".to_string());
    } else if witness_mode == "single"
        && cluster.weber.is_empty()
        && !cluster.shri.is_empty()
        && !cluster.shri.contains('\u{1cd8}')
        && !cluster.shri.contains('\u{0951}')
    {
        reasons.push("unaccented_single_witness".to_string());
    }

    let cc_re = Regex::new(r"\*(SB-M|SB-K|VS-M|VS-K|VS|TS|RV|AV|TB|TK)\*-(\d+)").unwrap();
    let non_pausal_re = Regex::new(r"[सशषर]्$").unwrap();
    for (i, it) in items.iter().enumerate() {
        let bare_it = normalize_lookup_key(&it.r#ref);
        if it.r#ref.contains('-')
            && ["८.१.२८", "८.१.६६", "८.१.३०", "८.१.३४", "८.१.७१"]
                .iter()
                .any(|t| it.prov.contains(t))
        {
            reasons.push(format!("compound_upasarga_tinanta@{i}:{}", it.r#ref));
        }
        if [
            "वषट्कुर्य", "वषट्करो", "वषट्कुर्व", "तिरस्करो", "पुरस्करो", "प्रादुर्भव",
            "अस्तमे", "अन्वाह", "प्राह", "उपाह", "समीधे",
        ]
        .iter()
        .any(|p| bare_it.starts_with(p))
        {
            reasons.push(format!("compound_upasarga_tinanta@{i}:{}", it.r#ref));
        }
        if it.prov.contains("८.१.१९") {
            reasons.push(format!("vocative_noninit_review@{i}:{}", it.r#ref));
        }
        if matches!(
            bare_it.as_str(),
            "धाय" | "हृत्य" | "कृत्य" | "गत्य" | "एत्य" | "दाय" | "स्थाय" | "नीय" | "भूय" | "श्रुत्य"
        ) {
            reasons.push(format!("dangling_lyap_tail@{i}:{}", it.r#ref));
        }
        if never_single_pada_slp().contains(deva_to_slp(&bare_it).as_str()) {
            reasons.push(format!("fused_sandhi_pada@{i}:{}", it.r#ref));
        }
        let cc_keys: HashSet<String> = cc_re
            .captures_iter(&it.prov)
            .map(|c| c[1].to_string())
            .collect();
        if cc_keys.is_empty() {
            if !is_upasarga_deva(&bare_it)
                && !always_anudatta_enclitics().contains(bare_it.as_str())
            {
                reasons.push(format!("no_corpus_count@{i}:{}", it.r#ref));
            }
        } else if cc_keys
            .iter()
            .all(|k| matches!(k.as_str(), "VS-M" | "VS-K" | "VS"))
            && !it.prov.contains("पा॰")
        {
            reasons.push(format!("thin_vs_attestation@{i}:{}", it.r#ref));
        }
        if non_pausal_re.is_match(&bare_it.replace('-', "")) {
            reasons.push(format!("non_pausal_final@{i}:{}", it.r#ref));
        }
        if bare_it.contains('-') {
            let hp: Vec<&str> = bare_it.split('-').collect();
            if hp.len() == 2 && hp[0] == hp[1] {
                reasons.push(format!("amredita@{i}:{}", it.r#ref));
            }
        }
        if vdiag.ctxs[i].in_subordinate && !has_us_accents(&it.r#ref) && it.prov.contains("८.१.२८") {
            reasons.push(format!("subordinate_verb_anudatta@{i}:{}", it.r#ref));
        }
        if !vdiag.ctxs[i].in_subordinate
            && !vdiag.ctxs[i].is_clause_start
            && ["८.१.६६", "८.१.३०", "८.१.३४"]
                .iter()
                .any(|t| it.prov.contains(t))
        {
            reasons.push(format!("main_clause_verb_accented@{i}:{}", it.r#ref));
        }
    }

    let mut audit: Option<SbAuditReport> = None;
    let mut v_issues: Vec<String> = Vec::new();
    let mut rec_logs: Vec<String> = Vec::new();

    if reasons.is_empty() && !fast_pass1 {
        let seg_amb = find_segmentation_ambiguities(
            &vp_clean,
            &padas_bare,
            &clause_ids,
            &minor_breaks,
            &cluster.weber,
            &cluster.shri,
            lex,
            next_first_mark,
            12,
        );
        if !seg_amb.is_empty() {
            reasons.push(format!("split_ambiguous:{:?}", &seg_amb[..seg_amb.len().min(3)]));
        }
    }

    let (vp_sum, vp_acc, unmapped) = if reasons.is_empty() && !fast_pass1 {
        let (vs, va, unm) = if preserve_vp {
            (cluster.vp_summary.clone(), cluster.vp_body.clone(), viterbi_unmapped.clone())
        } else {
            build_sb_vp_from_padapatha(
                &vp_clean,
                &items,
                &cluster.weber,
                &cluster.shri,
                &cluster.vp_summary,
            )
        };
        let aud = audit_padapatha_against_sb(
            &vp_clean,
            &items,
            &cluster.weber,
            &cluster.shri,
            next_first_mark,
        );
        if !unm.is_empty() {
            reasons.push(format!("unmapped:{}", unm.len()));
        }
        let d_syls = aud.syllables.iter().filter(|s| s.status == "both_disagree").count();
        if d_syls > 0 {
            reasons.push(format!("disagree_syls:{d_syls}"));
        }
        let overruled: BTreeSet<usize> = aud
            .syllables
            .iter()
            .filter(|s| {
                s.status == "weber_ok"
                    && s.act_shri.as_deref() == Some("H")
                    && s.exp_shri.is_empty()
                    && s.act_weber.as_deref() == Some("")
            })
            .flat_map(|s| s.pada_indices.iter().copied())
            .collect();
        if !overruled.is_empty() {
            let ov: Vec<usize> = overruled.into_iter().take(6).collect();
            reasons.push(format!("shri_mark_overruled:{ov:?}"));
        }
        let u_syls = aud.syllables.iter().filter(|s| s.status == "unaligned").count();
        if u_syls > 0 {
            reasons.push(format!("unaligned_syls:{u_syls}"));
        }
        if !aud.unflagged_vyatyasta_padas.is_empty() {
            reasons.push(format!("unflagged_vyat:{:?}", aud.unflagged_vyatyasta_padas));
        }
        if !aud.possibly_spurious_vyatyasta_padas.is_empty() {
            reasons.push(format!("spurious_vyat:{:?}", aud.possibly_spurious_vyatyasta_padas));
        }
        if reasons.is_empty() {
            let mut assembled = format!(
                "## {}\n\n<details open><summary>{vs}</summary>\n\n{va}\n</details>\n\n",
                cluster.heading
            );
            if !cluster.shri.is_empty() {
                assembled.push_str(&format!(
                    "<details><summary>{}</summary>\n\n{}\n</details>\n\n",
                    cluster.mula_header, cluster.shri
                ));
            }
            if !cluster.weber.is_empty() {
                assembled.push_str(&format!(
                    "<details><summary>मूलम् - Weber</summary>\n\n{}\n</details>\n\n",
                    cluster.weber
                ));
            }
            assembled.push_str(&format!("{pp_block}\n"));
            v_issues = validate_accented_markdown_auto(&assembled)
                .into_iter()
                .map(|vi| format!("{}: {} ({})", vi.kind, vi.message, vi.line))
                .collect();
            let empty_set = HashSet::new();
            rec_logs = reconcile_markdown_blocks(&assembled, &empty_set, true, None, true, true, false, false, 1).1;
            if !v_issues.is_empty() {
                reasons.push(format!("val_issues:{}", v_issues.len()));
            }
            if !rec_logs.is_empty() {
                reasons.push(format!("rec_logs:{}", rec_logs.len()));
            }
        }
        audit = Some(aud);
        (vs, va, unm)
    } else if preserve_vp {
        (cluster.vp_summary.clone(), cluster.vp_body.clone(), viterbi_unmapped)
    } else {
        let mut vs = if cluster.vp_summary.is_empty() {
            "विश्वास-प्रस्तुतिः".to_string()
        } else {
            cluster.vp_summary.clone()
        };
        if !vs.contains("स्वराङ्कित") {
            vs = "विश्वास-प्रस्तुतिः (स्वराङ्किता)".to_string();
        }
        let va = fast_apply_vp_marks(&vp_clean, &vdiag.vp_pieces, &vdiag.base_us);
        (vs, va, viterbi_unmapped)
    };

    let status = if reasons.is_empty() {
        "AUTO_CLEAN".to_string()
    } else {
        "NEEDS_ADJUDICATION".to_string()
    };
    let lex_hits = summarize_lexicon_hits(&padas_bare, lex, 35);
    let mut fast_disagree = Vec::new();
    if status == "NEEDS_ADJUDICATION" && audit.is_none() {
        for &v in &vdiag.disagree_indices {
            let (pi_t, _) = vdiag.vp_meta[v];
            let tok_s = &vdiag.vp_pieces[pi_t].old;
            let p_idxs: Vec<usize> = match &vdiag.vp_syl_info[v] {
                VpSylInfo::Single { pada, .. } => vec![*pada],
                VpSylInfo::Merge { p1, p2, .. } => vec![*p1, *p2],
                VpSylInfo::Unmapped => Vec::new(),
            };
            let nxt_u = vdiag.base_us.get(v + 1).map(String::as_str).or(next_first_mark);
            let exp_w = if nxt_u == Some("S") {
                "G"
            } else if vdiag.base_us[v] == "U" && nxt_u != Some("U") {
                "H"
            } else {
                ""
            };
            let exp_s = if nxt_u == Some("S") || (vdiag.base_us[v] == "U" && nxt_u != Some("U")) {
                "H"
            } else {
                ""
            };
            fast_disagree.push(json!({
                "syl_idx": v,
                "token": tok_s,
                "us": vdiag.base_us[v],
                "exp_w": exp_w,
                "exp_s": exp_s,
                "act_w": vdiag.act_w[v],
                "act_s": vdiag.act_s[v],
                "padas": p_idxs.into_iter().filter_map(|pi| items.get(pi).map(|it| it.r#ref.clone())).collect::<Vec<_>>(),
            }));
        }
    }

    SolveResult {
        kandika_id: kid,
        heading: cluster.heading.clone(),
        sub_idx: cluster.sub_idx,
        status,
        vp_clean,
        vp_summary: vp_sum,
        vp_accented: vp_acc,
        items,
        padapatha_block: pp_block,
        preserve_vp,
        reasons,
        audit,
        ambiguous_padas,
        validation_issues: v_issues,
        reconciler_logs: rec_logs,
        sandhi_ok: (ok_vp, ok_w, ok_s),
        unmapped,
        lexicon_hits: lex_hits,
        disagree_details: fast_disagree,
    }
}

pub fn solve_sb_file(
    md_path: &Path,
    lex: &mut UnifiedVedicLexicon,
    rel_root: Option<&Path>,
    witness_mode: &str,
) -> Result<(Vec<KandikaCluster>, Vec<SolveResult>), String> {
    let txt = std::fs::read_to_string(md_path).map_err(|e| e.to_string())?;
    let clusters = parse_sb_markdown_clusters(&txt, None);
    let rel = rel_root
        .and_then(|r| md_path.strip_prefix(r).ok())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| {
            md_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    let n_cl = clusters.len();
    let prelim: Vec<SolveResult> = clusters
        .iter()
        .enumerate()
        .map(|(idx, cl)| {
            solve_kandika(
                cl,
                lex,
                &format!("{rel}::{}", cl.key()),
                None,
                idx + 1 < n_cl,
                witness_mode,
            )
        })
        .collect();
    let first_marks: Vec<Option<String>> = prelim
        .iter()
        .map(|r| {
            if r.vp_accented.is_empty() {
                None
            } else {
                let prefix: String = r.vp_accented.chars().take(32).collect();
                let scanned = fast_scan_deva_marks_and_glides(&prefix);
                scanned.first().map(|(s0, _)| {
                    if s0.contains(US_SVARITA) {
                        "S".to_string()
                    } else if s0.contains(US_UDATTA) {
                        "U".to_string()
                    } else {
                        String::new()
                    }
                })
            }
        })
        .collect();

    let mut results = Vec::with_capacity(n_cl);
    for (idx, (cl, r)) in clusters.iter().zip(prelim).enumerate() {
        let nxt_m = first_marks.get(idx + 1).and_then(|o| o.as_deref());
        let need_recheck = r.status != "SKIPPED"
            && ((r.status == "AUTO_CLEAN" && idx + 1 < n_cl)
                || (nxt_m.is_some()
                    && r.reasons.len() == 1
                    && r.reasons[0] == "disagree_syls:1"
                    && r.disagree_details.first().and_then(|d| d["syl_idx"].as_u64())
                        == Some((fast_syllable_count(&r.vp_clean).saturating_sub(1)) as u64)));
        let final_r = if need_recheck {
            solve_kandika(
                cl,
                lex,
                &format!("{rel}::{}", cl.key()),
                nxt_m,
                false,
                witness_mode,
            )
        } else {
            r
        };
        results.push(final_r);
    }
    Ok((clusters, results))
}

pub fn export_adjudication_jsonl(
    file_results: &[(String, Vec<KandikaCluster>, Vec<SolveResult>)],
    out_jsonl_path: &Path,
    include_auto_clean: bool,
    rel_root: Option<&Path>,
) -> Result<usize, String> {
    if let Some(par) = out_jsonl_path.parent() {
        std::fs::create_dir_all(par).map_err(|e| e.to_string())?;
    }
    let mut w = BufWriter::new(File::create(out_jsonl_path).map_err(|e| e.to_string())?);
    let mut written = 0usize;
    for (md_path, clusters, results) in file_results {
        let rel_path = rel_root
            .and_then(|r| Path::new(md_path).strip_prefix(r).ok())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| md_path.clone());
        for (cl, res) in clusters.iter().zip(results.iter()) {
            if res.status != "NEEDS_ADJUDICATION"
                && !(include_auto_clean && res.status == "AUTO_CLEAN")
            {
                continue;
            }
            let disagree_details: Vec<Value> = if let Some(ref aud) = res.audit {
                aud.syllables
                    .iter()
                    .filter(|s| matches!(s.status.as_str(), "both_disagree" | "unaligned"))
                    .map(|s| {
                        let padas: Vec<String> = s
                            .pada_indices
                            .iter()
                            .filter_map(|&pi| res.items.get(pi).map(|it| it.r#ref.clone()))
                            .collect();
                        json!({
                            "syl_idx": s.vp_syl_idx,
                            "token": s.token,
                            "us": s.us_mark,
                            "exp_w": s.exp_weber,
                            "exp_s": s.exp_shri,
                            "act_w": s.act_weber,
                            "act_s": s.act_shri,
                            "padas": padas,
                        })
                    })
                    .collect()
            } else {
                res.disagree_details.clone()
            };
            let draft_pp: Vec<String> = res
                .items
                .iter()
                .map(|it| format!("- {} ({})", it.r#ref, it.prov))
                .collect();
            let rec = json!({
                "id": res.kandika_id,
                "file": md_path,
                "rel_path": rel_path,
                "status": res.status,
                "heading": cl.heading,
                "sub_idx": cl.sub_idx,
                "preserve_vp": res.preserve_vp,
                "reasons": res.reasons,
                "weber": cl.weber,
                "shri": cl.shri,
                "visvara": cl.visvara,
                "sayana_excerpt": cl.sayana.chars().take(1200).collect::<String>(),
                "harisvami_excerpt": cl.harisvami.chars().take(800).collect::<String>(),
                "eggeling_excerpt": cl.eggeling.chars().take(1000).collect::<String>(),
                "swaminathan_excerpt": cl.swaminathan.chars().take(1000).collect::<String>(),
                "draft_vp": res.vp_accented,
                "draft_vp_clean": res.vp_clean,
                "draft_padapatha": draft_pp,
                "disagree_syllables": disagree_details,
                "ambiguous_padas": res.ambiguous_padas,
                "validation_issues": res.validation_issues,
                "reconciler_logs": res.reconciler_logs,
                "sandhi_ok": [res.sandhi_ok.0, res.sandhi_ok.1, res.sandhi_ok.2],
                "unmapped": res.unmapped,
                "lexicon_hits": res.lexicon_hits,
            });
            writeln!(w, "{}", rec).map_err(|e| e.to_string())?;
            written += 1;
        }
    }
    Ok(written)
}
