//! Multi-task SFT dataset builder (`doc_curation.llm.proofreader.dataset`).

use rand::seq::{IndexedRandom, SliceRandom};
use rand::{Rng, SeedableRng};
use rand::rngs::StdRng;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use walkdir::WalkDir;

use super::accent_helper::{format_padapatha_user_prompt_auto, retrieve_accent_candidates};
use super::guards::wrap_silent_mutations;
use super::interleave_helper::{
    annotate_translation_matcher_prompt, format_interleave_prompt, split_quote_safe_segments,
};
use super::prompts::{
    build_system_prompt, interleaver_system_prompt, padapatha_accent_system_prompt,
};
use super::text_normalizer::{
    clean_prastuti_target, collapse_prose_soft_breaks, extract_detail_title_body_pairs,
    has_meaningful_prose_clause_breaks, inject_realistic_ocr_typo, is_verse_block, msg_record,
    skeleton_old_side, synthetic_cfg, unsplit_sanskrit_to_raw,
};
use crate::llm::translation_matcher::{canon_text, prompt_for_batch};
use crate::sanskrit::hyphenator::lexicon::data_dir;

fn manipravala_re() -> Regex {
    Regex::new(r"[\u{090e}\u{0912}\u{0929}\u{0931}\u{0934}]").unwrap()
}

fn any_accent_re() -> Regex {
    Regex::new(r"[\u{0951}-\u{0954}\u{1cd0}-\u{1cff}]").unwrap()
}

fn ensure_soft_breaks(para: &str) -> String {
    let lines: Vec<&str> = para.lines().collect();
    let n = lines.len();
    lines
        .into_iter()
        .enumerate()
        .map(|(i, l)| {
            let trimmed = l.trim_end();
            if i + 1 < n && !l.trim().is_empty() {
                format!("{trimmed}  ")
            } else {
                trimmed.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[allow(clippy::too_many_arguments)]
fn process_vp_mula_pair<R: Rng + ?Sized>(
    body: &str,
    mula_body: &str,
    rng: &mut R,
    vp_out: &mut Vec<Value>,
    sug_out: &mut Vec<Value>,
    clause_on_out: &mut Vec<Value>,
    clause_off_out: &mut Vec<Value>,
    idem_out: &mut Vec<Value>,
    limits: (usize, usize, usize, usize),
) {
    let (max_vp, max_sug, max_cl_on, max_cl_off) = limits;
    let mp_re = manipravala_re();
    let acc_re = any_accent_re();
    if mp_re.is_match(mula_body) || mp_re.is_match(body) {
        return;
    }
    let mut target = clean_prastuti_target(body);
    if target.is_empty() || target.chars().count() > 2200 {
        return;
    }
    if !mula_body.contains("**") && target.contains("**") {
        target = target.replace("**", "");
    }

    let mula_acc = acc_re.is_match(mula_body);
    let tgt_acc = acc_re.is_match(&target);
    if tgt_acc && !mula_acc {
        return;
    }
    let mula_in = if mula_acc && target.contains('\u{1cd3}') && (mula_body.contains('\u{0951}') || mula_body.contains('\u{0952}')) {
        let us_params = sanscript::accent::UsAccentParams {
            pauses: r"[।॥,;]+".to_string(),
            ..sanscript::accent::UsAccentParams::default()
        };
        sanscript::accent::to_us_accents(mula_body, &us_params)
    } else if !tgt_acc && mula_acc {
        sanscript::accent::strip_accents(mula_body)
    } else {
        mula_body.to_string()
    };

    let skel_m = skeleton_old_side(&mula_in.replace('*', ""));
    let skel_t = skeleton_old_side(&target.replace('*', ""));
    let len_m = skel_m.chars().count();
    let len_t = skel_t.chars().count();
    if skel_m.is_empty() || len_m.abs_diff(len_t) > 4.max((0.06 * len_m as f64) as usize) {
        return;
    }

    let target_wrapped = if skel_m == skel_t {
        target
    } else {
        wrap_silent_mutations(&mula_in, &target, true)
    };
    let variant = rng.random_range(0..=5);
    if has_meaningful_prose_clause_breaks(&target_wrapped) {
        let soft_tgt = ensure_soft_breaks(&target_wrapped);
        if clause_on_out.len() < max_cl_on * 2 {
            clause_on_out.push(msg_record(
                &build_system_prompt(true, true, false, "", variant),
                &mula_in,
                &soft_tgt,
                "clause_newlines_on",
            ));
        }
        if !soft_tgt.contains("[[") && sug_out.len() < max_sug * 2 && rng.random::<f64>() < 0.65 {
            if let Some((raw_in, sug_tgt)) = inject_realistic_ocr_typo(&soft_tgt, rng, 2) {
                sug_out.push(msg_record(
                    &build_system_prompt(true, true, false, "", variant + 2),
                    &raw_in,
                    &sug_tgt,
                    "proofread_suggestions",
                ));
            }
        }
        if clause_off_out.len() < max_cl_off * 2 && rng.random::<f64>() < 0.35 {
            let inline_only = collapse_prose_soft_breaks(&soft_tgt, 1.0, Some(rng));
            clause_off_out.push(msg_record(
                &build_system_prompt(false, true, false, "", variant + 1),
                &mula_in,
                &inline_only,
                "clause_newlines_off",
            ));
        }
        return;
    }

    let is_v = is_verse_block(&target_wrapped);
    let norm_tgt = if is_v {
        ensure_soft_breaks(&target_wrapped)
    } else {
        collapse_prose_soft_breaks::<StdRng>(&target_wrapped, 0.0, None)
    };
    let is_short_single_clause =
        !is_v && norm_tgt.chars().count() <= 80 && norm_tgt.matches('।').count() <= 1;
    if is_v || is_short_single_clause {
        let has_sug = norm_tgt.contains("[[");
        let sug_flag = has_sug || rng.random::<f64>() < 0.8;
        let sys_p = build_system_prompt(true, sug_flag, false, "", variant);
        vp_out.push(msg_record(&sys_p, &mula_in, &norm_tgt, "proofread_vp"));
        if !has_sug && sug_out.len() < max_sug * 2 && rng.random::<f64>() < 0.35 {
            if let Some((raw_in, sug_tgt)) = inject_realistic_ocr_typo(&norm_tgt, rng, 2) {
                sug_out.push(msg_record(
                    &build_system_prompt(true, true, false, "", variant + 2),
                    &raw_in,
                    &sug_tgt,
                    "proofread_suggestions",
                ));
            }
        }
        if !has_sug && rng.random::<f64>() < 0.15 && idem_out.len() < 30.max(max_vp / 6) {
            idem_out.push(msg_record(&sys_p, &norm_tgt, &norm_tgt, "idempotence"));
        }
    } else if clause_off_out.len() < max_cl_off * 2 {
        clause_off_out.push(msg_record(
            &build_system_prompt(false, true, false, "", variant),
            &mula_in,
            &norm_tgt,
            "clause_newlines_off",
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn process_commentary_block<R: Rng + ?Sized>(
    body: &str,
    rng: &mut R,
    sug_out: &mut Vec<Value>,
    clause_on_out: &mut Vec<Value>,
    clause_off_out: &mut Vec<Value>,
    max_sug: usize,
    max_cl_on: usize,
    max_cl_off: usize,
) {
    if manipravala_re().is_match(body) {
        return;
    }
    let cleaned = clean_prastuti_target(body);
    let cl_len = cleaned.chars().count();
    if !(40..=2200).contains(&cl_len) {
        return;
    }
    let sug_re = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap();
    let cleaned = sug_re
        .replace_all(&cleaned, |caps: &regex::Captures| {
            if caps[1].trim() == caps[2].trim() {
                caps[2].to_string()
            } else {
                caps[0].to_string()
            }
        })
        .into_owned();
    let para_re = Regex::new(r"\n\s*\n").unwrap();
    for para in para_re.split(&cleaned) {
        let p = para.trim();
        let plen = p.chars().count();
        if !(40..=1500).contains(&plen) {
            continue;
        }
        let has_cl = has_meaningful_prose_clause_breaks(p);
        let soft_para = if has_cl {
            ensure_soft_breaks(p)
        } else {
            p.to_string()
        };
        if soft_para.contains("[[") && sug_out.len() < max_sug * 2 {
            let raw_in = unsplit_sanskrit_to_raw(&soft_para, rng, true, true, 0.25);
            let variant = rng.random_range(0..=5);
            sug_out.push(msg_record(
                &build_system_prompt(has_cl, true, false, "", variant),
                &raw_in,
                &soft_para,
                "proofread_suggestions",
            ));
        } else if has_cl {
            let v = rng.random_range(0..=5);
            let raw_in = unsplit_sanskrit_to_raw(&soft_para, rng, true, true, 0.30);
            if clause_on_out.len() < max_cl_on * 2 {
                clause_on_out.push(msg_record(
                    &build_system_prompt(true, true, false, "", v),
                    &raw_in,
                    &soft_para,
                    "clause_newlines_on",
                ));
            }
            if sug_out.len() < max_sug * 2 && rng.random::<f64>() < 0.70 {
                if let Some((inj_in, inj_out)) = inject_realistic_ocr_typo(&soft_para, rng, 2) {
                    sug_out.push(msg_record(
                        &build_system_prompt(true, true, false, "", v + 2),
                        &inj_in,
                        &inj_out,
                        "proofread_suggestions",
                    ));
                }
            }
            if clause_off_out.len() < max_cl_off * 2 && rng.random::<f64>() < 0.25 {
                let inline_tgt = collapse_prose_soft_breaks(&soft_para, 1.0, Some(rng));
                clause_off_out.push(msg_record(
                    &build_system_prompt(false, true, false, "", v + 1),
                    &raw_in,
                    &inline_tgt,
                    "clause_newlines_off",
                ));
            }
        }
    }
}

pub fn extract_proofreading_examples<R: Rng + ?Sized>(
    files: &[String],
    rng: &mut R,
    max_vp_pairs: usize,
    max_sug_blocks: usize,
    max_clause_on: usize,
    max_clause_off: usize,
) -> Vec<Value> {
    let (mut vp_ex, mut sug_ex, mut cl_on_ex, mut cl_off_ex, mut idem_ex) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut shuffled = files.to_vec();
    shuffled.shuffle(rng);
    for fp in shuffled {
        let Ok(raw) = fs::read_to_string(&fp) else {
            continue;
        };
        let blocks = extract_detail_title_body_pairs(&raw);
        for (i, (lbl, body)) in blocks.iter().enumerate() {
            let ls = lbl.trim();
            if ls.starts_with("विश्वास-प्रस्तुतिः") {
                let mula = (i + 1..blocks.len().min(i + 5))
                    .find(|&j| blocks[j].0.trim() == "मूलम्")
                    .map(|j| blocks[j].1.trim().to_string());
                if let Some(m) = mula {
                    if m.chars().count() >= 25 {
                        process_vp_mula_pair(
                            body,
                            &m,
                            rng,
                            &mut vp_ex,
                            &mut sug_ex,
                            &mut cl_on_ex,
                            &mut cl_off_ex,
                            &mut idem_ex,
                            (max_vp_pairs, max_sug_blocks, max_clause_on, max_clause_off),
                        );
                    }
                }
            }
            if ["श्रुत-प्रकाशिका", "विश्वास-टिप्पनी", "नीलमेघः (सं)"]
                .iter()
                .any(|k| ls.starts_with(k))
            {
                process_commentary_block(
                    body,
                    rng,
                    &mut sug_ex,
                    &mut cl_on_ex,
                    &mut cl_off_ex,
                    max_sug_blocks,
                    max_clause_on,
                    max_clause_off,
                );
            }
        }
    }
    vp_ex.shuffle(rng);
    sug_ex.shuffle(rng);
    cl_on_ex.shuffle(rng);
    cl_off_ex.shuffle(rng);

    let mut out = Vec::new();
    out.extend(vp_ex.into_iter().take(max_vp_pairs));
    out.extend(sug_ex.into_iter().take(max_sug_blocks));
    out.extend(cl_on_ex.into_iter().take(max_clause_on));
    out.extend(cl_off_ex.into_iter().take(max_clause_off));
    out.extend(idem_ex);
    out
}

fn to_dev_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x0966 + (c as u32 - '0' as u32)).unwrap(),
            _ => c,
        })
        .collect()
}

pub fn extract_structural_and_mixed_examples<R: Rng + ?Sized>(
    files: &[String],
    rng: &mut R,
    limit: usize,
) -> Vec<Value> {
    let mp_re = manipravala_re();
    let ws_re = Regex::new(r"\s+").unwrap();
    let mut en_paras: Vec<String> = Vec::new();
    let mut sa_paras: Vec<(String, String)> = Vec::new();

    for fp in files {
        let Ok(raw) = fs::read_to_string(fp) else {
            continue;
        };
        for (lbl, body) in extract_detail_title_body_pairs(&raw) {
            let ls = lbl.trim();
            let bs = body.trim();
            let blen = bs.chars().count();
            if matches!(ls, "Thibaut" | "P.R.Ramachander") && (80..=600).contains(&blen) {
                en_paras.push(ws_re.replace_all(bs, " ").into_owned());
            } else if ls.starts_with("विश्वास-प्रस्तुतिः")
                && (30..=220).contains(&blen)
                && !mp_re.is_match(bs)
            {
                let tgt = clean_prastuti_target(bs).replace("**", "");
                if !tgt.is_empty() && !tgt.contains("[[") && !tgt.contains("\n\n") {
                    let raw_sa = unsplit_sanskrit_to_raw(&tgt, rng, true, true, 0.0);
                    sa_paras.push((raw_sa, ensure_soft_breaks(&tgt)));
                }
            }
        }
        if en_paras.len() >= limit && sa_paras.len() >= limit * 2 {
            break;
        }
    }

    en_paras.shuffle(rng);
    sa_paras.shuffle(rng);
    let cfg = synthetic_cfg();
    let mut examples = Vec::new();

    for (idx, en_p) in en_paras.iter().take(limit / 3).enumerate() {
        let (raw_c, hyp_c) = cfg.iast_compounds.choose(rng).unwrap();
        let (inp, out) = if rng.random::<f64>() < 0.6 {
            let (bad_t, good_t) = cfg.iast_typos.choose(rng).unwrap();
            (
                format!("{en_p} This doctrine of {raw_c} and {bad_t} is central here."),
                format!("{en_p} This doctrine of {hyp_c} and [[{bad_t}|{good_t}]] is central here."),
            )
        } else {
            (
                format!("{en_p} Compare the expression {raw_c} in the commentary."),
                format!("{en_p} Compare the expression {hyp_c} in the commentary."),
            )
        };
        examples.push(msg_record(
            &build_system_prompt(true, true, false, "", idx),
            &inp,
            &out,
            "embedded_iast",
        ));
    }

    let n_sa = sa_paras.len().saturating_sub(1).min(limit / 2);
    for idx in 0..n_sa {
        let (ref raw1, ref tgt1) = sa_paras[idx];
        let (ref raw2, ref tgt2) = sa_paras[idx + 1];
        let sys_p = build_system_prompt(true, true, true, "", idx);
        match idx % 5 {
            0 => {
                let pno = rng.random_range(12..=240);
                let pdev = to_dev_digits(&pno.to_string());
                examples.push(msg_record(
                    &sys_p,
                    &format!("{raw1}\n{pdev}\n{raw2}"),
                    &format!("{tgt1} [[P{pno}]]  \n{tgt2}"),
                    "page_marker",
                ));
            }
            1 => {
                let garb = cfg.illegible_markers.choose(rng).unwrap();
                examples.push(msg_record(
                    &sys_p,
                    &format!("{raw1} {garb} {raw2}"),
                    &format!("{tgt1} [[??]]  \n{tgt2}"),
                    "illegible_marker",
                ));
            }
            2 => {
                let inp = format!("<!-- Proofreader-DETAIL-SPLIT 0001 -->\n{raw1}\n\n<<MULAM_0000>>\n\n<!-- Proofreader-DETAIL-SPLIT 0002 -->\n{raw2}");
                let out = format!("<!-- Proofreader-DETAIL-SPLIT 0001 -->\n{tgt1}\n\n<<MULAM_0000>>\n\n<!-- Proofreader-DETAIL-SPLIT 0002 -->\n{tgt2}");
                examples.push(msg_record(&sys_p, &inp, &out, "marker_preservation"));
            }
            3 => {
                let pno = rng.random_range(10..=95);
                examples.push(msg_record(
                    &sys_p,
                    &format!("[[P{pno}]] {raw1}*\n\n* {raw2}"),
                    &format!("[[P{pno}]] {tgt1}[^{pno}_1]\n\n[^{pno}_1]: {tgt2}"),
                    "footnote_format",
                ));
            }
            _ => {
                if raw1.ends_with('।') && tgt1.ends_with('।') && !raw1.contains('॥') {
                    let stem1 = raw1.strip_suffix('।').unwrap_or(raw1).trim_end();
                    examples.push(msg_record(
                        &sys_p,
                        &format!("{stem1} {raw2}"),
                        &format!("{tgt1}  \n{tgt2}"),
                        "missing_danda_sentence_break",
                    ));
                }
            }
        }
    }
    examples.truncate(limit);
    examples
}

pub fn extract_translation_matcher_examples<R: Rng + ?Sized>(
    files: &[String],
    rng: &mut R,
    limit: usize,
) -> Vec<Value> {
    let fn_re = Regex::new(r"\n\[[A-Za-z0-9_]+\]:.*").unwrap();
    let num_re = Regex::new(r"^\d+\\\.\s*").unwrap();
    let ws_re = Regex::new(r"\s+").unwrap();
    let mut examples: Vec<Value> = Vec::new();

    for fp in files {
        let Ok(raw) = fs::read_to_string(fp) else {
            continue;
        };
        let blocks = extract_detail_title_body_pairs(&raw);
        let mut clusters: Vec<(String, String)> = Vec::new();
        let mut last_trans = String::new();
        for (lbl, body) in blocks {
            let ls = lbl.trim();
            if matches!(ls, "Thibaut" | "Keith" | "त्रिभुवनः" | "P.R.Ramachander") {
                let b_no_fn = fn_re.replace_all(body.trim(), "");
                let b_clean = num_re.replace(&b_no_fn, "");
                last_trans = canon_text(&b_clean);
            } else if ls == "मूलम्" {
                let core = ws_re.replace_all(body.trim(), " ").trim().to_string();
                if !core.is_empty() {
                    clusters.push((core, last_trans));
                }
                last_trans = String::new();
            }
        }
        if clusters.len() < 5 {
            continue;
        }
        for start in (0..clusters.len().saturating_sub(4)).step_by(5) {
            let max_sz = 7.min(clusters.len() - start);
            let batch_sz = if max_sz <= 4 { max_sz } else { rng.random_range(4..=max_sz) };
            let batch = &clusters[start..start + batch_sz];
            let up_end = (start + batch_sz + 2).min(clusters.len());
            let upcoming = &clusters[start + batch_sz..up_end];
            if batch.iter().filter(|(_, en)| !en.is_empty()).count() < 3 {
                continue;
            }
            let mut en_pieces: Vec<String> = Vec::new();
            let mut starts_map: BTreeMap<String, usize> = BTreeMap::new();
            let mut skips: Vec<usize> = Vec::new();
            let mut word_cursor = 0usize;
            for (offset, (_, en_txt)) in batch.iter().enumerate() {
                let g_idx = start + offset;
                starts_map.insert(g_idx.to_string(), word_cursor);
                let w_cnt = if en_txt.is_empty() {
                    0
                } else {
                    en_txt.split_whitespace().count()
                };
                if w_cnt == 0 {
                    skips.push(g_idx);
                } else {
                    en_pieces.push(en_txt.clone());
                    word_cursor += w_cnt;
                }
            }
            let next_en = word_cursor;
            if !upcoming.is_empty() && rng.random::<f64>() < 0.65 {
                for (_, up_en) in upcoming {
                    if !up_en.is_empty() {
                        en_pieces.push(up_en.clone());
                    }
                }
            }
            let en_words_list: Vec<String> = en_pieces
                .join(" ")
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            if !(10..=320).contains(&en_words_list.len()) {
                continue;
            }
            let up_tuple = if !upcoming.is_empty() {
                Some((
                    start + batch_sz,
                    upcoming.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>(),
                ))
            } else {
                None
            };
            let batch_cores: Vec<String> = batch.iter().map(|(c, _)| c.clone()).collect();
            let total_en_est = en_words_list
                .len()
                .max(en_words_list.len() * clusters.len() / batch_sz.max(1));
            let raw_prompt = prompt_for_batch(
                &batch_cores,
                start,
                &en_words_list,
                0,
                clusters.len(),
                total_en_est,
                None,
                up_tuple.as_ref(),
            );
            let u_prompt = annotate_translation_matcher_prompt(&raw_prompt);
            let gold = json!({
                "starts": starts_map,
                "skip": skips,
                "next_en": next_en,
            })
            .to_string();
            examples.push(json!({
                "task_type": "translation_matcher",
                "messages": [
                    {"role": "user", "content": u_prompt},
                    {"role": "assistant", "content": gold},
                ]
            }));
            if examples.len() >= limit * 2 {
                break;
            }
        }
        if examples.len() >= limit * 2 {
            break;
        }
    }
    examples.shuffle(rng);
    examples.truncate(limit);
    examples
}

struct RoleCluster {
    mula: String,
    items: Vec<(String, String)>,
}

fn parse_role_clusters(blocks: &[(String, String)]) -> Vec<RoleCluster> {
    let mut clusters: Vec<RoleCluster> = Vec::new();
    let mut pending_top: Vec<(String, String)> = Vec::new();
    let mut cur: Option<RoleCluster> = None;
    for (lbl, body) in blocks {
        let ls = lbl.trim();
        let bs = body.trim();
        if bs.is_empty() {
            continue;
        }
        if ls.ends_with("विनियोगः") {
            if let Some(c) = cur.take() {
                clusters.push(c);
            }
            pending_top.push(("viniyoga".to_string(), bs.to_string()));
        } else if ls.ends_with("अवतारिका") {
            if let Some(c) = cur.take() {
                clusters.push(c);
            }
            pending_top.push(("avatarika".to_string(), bs.to_string()));
        } else if ls.ends_with("- Note") {
            if let Some(c) = cur.as_mut() {
                c.items.push(("note".to_string(), bs.to_string()));
            } else {
                pending_top.push(("note".to_string(), bs.to_string()));
            }
        } else if ls == "मूलम्" {
            if let Some(c) = cur.take() {
                clusters.push(c);
            }
            cur = Some(RoleCluster {
                mula: bs.to_string(),
                items: std::mem::take(&mut pending_top),
            });
        } else if ls == "विनियोगसङ्ग्रहः" {
            if let Some(c) = cur.as_mut() {
                c.items.push(("viniyoga_sangraha".to_string(), bs.to_string()));
            }
        } else if cur.is_some() && ["टीका", "श्रुत-प्रकाशिका", "भाष्यम्"].iter().any(|k| ls.contains(k)) {
            let sents = split_quote_safe_segments(bs);
            if let Some(c) = cur.as_mut() {
                if (1..=8).contains(&sents.len()) {
                    for s in sents {
                        c.items.push(("tika".to_string(), s));
                    }
                } else if sents.len() > 8 {
                    for chunk in sents.chunks(2) {
                        c.items.push(("tika".to_string(), chunk.join(" ")));
                    }
                }
            }
            if let Some(c) = cur.take() {
                clusters.push(c);
            }
        }
    }
    if let Some(c) = cur {
        clusters.push(c);
    }
    clusters
        .into_iter()
        .filter(|c| !c.items.is_empty() && c.mula.chars().count() <= 600)
        .collect()
}

pub fn extract_commentary_interleaver_examples<R: Rng + ?Sized>(
    sources: &[String],
    rng: &mut R,
    limit: usize,
) -> Vec<Value> {
    let mut shuffled = sources.to_vec();
    shuffled.shuffle(rng);
    let mut out: Vec<Value> = Vec::new();
    for fp in shuffled {
        if out.len() >= limit * 2 {
            break;
        }
        let Ok(raw) = fs::read_to_string(&fp) else {
            continue;
        };
        let usable = parse_role_clusters(&extract_detail_title_body_pairs(&raw));
        if usable.len() < 2 {
            continue;
        }
        for st in (0..usable.len() - 1).step_by(3) {
            let max_w = 4.min(usable.len() - st);
            let win_len = if max_w <= 2 { max_w } else { rng.random_range(2..=max_w) };
            let win_end = st + win_len;
            let window = &usable[st..win_end];
            let up_end = (win_end + 2).min(usable.len());
            let upcoming: Vec<String> = usable[win_end..up_end]
                .iter()
                .map(|u| u.mula.clone())
                .collect();
            let tail: Vec<&(String, String)> = if !upcoming.is_empty() && rng.random::<f64>() < 0.45 {
                usable[win_end].items.iter().take(2).collect()
            } else {
                Vec::new()
            };
            let mut segs: Vec<String> = Vec::new();
            let mut assignments: Vec<Value> = Vec::new();
            for (c_idx, w) in window.iter().enumerate() {
                for (role, seg_txt) in &w.items {
                    if seg_txt.chars().count() <= 700 {
                        assignments.push(json!({
                            "seg": segs.len(),
                            "core": c_idx,
                            "role": role,
                        }));
                        segs.push(seg_txt.clone());
                    }
                }
            }
            let unmatched_from = segs.len();
            for (_, t) in tail {
                if t.chars().count() <= 700 {
                    segs.push(t.clone());
                }
            }
            if assignments.len() >= 2 && segs.len() <= 16 {
                let cores: Vec<String> = window.iter().map(|w| w.mula.clone()).collect();
                let author_label = if fp.contains("vedAH") {
                    "भट्टभास्कर-टीका"
                } else {
                    "श्रुत-प्रकाशिका"
                };
                let u_p = format_interleave_prompt(
                    &cores,
                    &segs,
                    Some(&upcoming),
                    author_label,
                    fp.contains("sarvASh_TIkAH"),
                    true,
                );
                let ans = json!({
                    "assignments": assignments,
                    "unmatched_from": unmatched_from,
                })
                .to_string();
                out.push(msg_record(
                    interleaver_system_prompt(),
                    &u_p,
                    &ans,
                    "commentary_interleaver",
                ));
            }
        }
    }
    out.shuffle(rng);
    out.truncate(limit);
    out
}

pub fn extract_padapatha_examples<R: Rng + ?Sized>(
    vedic_files: &[String],
    rng: &mut R,
    limit: usize,
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for fp in vedic_files {
        if out.len() >= limit * 2 {
            break;
        }
        let Ok(txt) = fs::read_to_string(fp) else {
            continue;
        };
        if !txt.contains("पद-पाठः (यान्त्रिकः") {
            continue;
        }
        let blocks = extract_detail_title_body_pairs(&txt);
        for (i, (lbl, body)) in blocks.iter().enumerate() {
            let ls = lbl.trim();
            if !ls.starts_with("पद-पाठः (यान्त्रिकः") {
                continue;
            }
            let mula = (i.saturating_sub(4)..i)
                .rev()
                .find(|&j| blocks[j].0.trim() == "मूलम्")
                .map(|j| blocks[j].1.trim().to_string())
                .unwrap_or_default();
            let trans = (i.saturating_sub(4)..i)
                .find(|&j| matches!(blocks[j].0.trim(), "त्रिभुवनः" | "Keith"))
                .map(|j| blocks[j].1.trim().to_string())
                .unwrap_or_default();
            let comm = (i + 1..blocks.len().min(i + 3))
                .find(|&j| blocks[j].0.contains("टीका") || blocks[j].0.contains("भाष्य"))
                .map(|j| blocks[j].1.trim().to_string())
                .unwrap_or_default();
            if !mula.is_empty() && mula.chars().count() <= 600 && body.trim().chars().count() <= 1800 {
                let hits = retrieve_accent_candidates(&mula, None);
                let u_p = format_padapatha_user_prompt_auto(&mula, &comm, &trans, &hits);
                let ans = format!("<details><summary>{ls}</summary>\n\n{}\n</details>", body.trim());
                out.push(msg_record(
                    padapatha_accent_system_prompt(),
                    &u_p,
                    &ans,
                    "padapatha_accent",
                ));
            }
        }
    }
    out.shuffle(rng);
    out.truncate(limit);
    out
}

pub fn collect_ra_files() -> (Vec<String>, Vec<String>) {
    let toml_path = data_dir().join("rAmAnujIya-sources.toml");
    let Ok(raw) = fs::read_to_string(&toml_path) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(cfg) = raw.parse::<toml::Table>() else {
        return (Vec::new(), Vec::new());
    };
    let mut train_files = Vec::new();
    let mut eval_files = Vec::new();
    if let Some(arr) = cfg.get("source").and_then(|v| v.as_array()) {
        for src in arr {
            let Some(root) = src.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            let until = src.get("until").and_then(|v| v.as_str());
            let rp = Path::new(root);
            if rp.is_file() && rp.file_name().and_then(|s| s.to_str()) != Some("_index.md") {
                train_files.push(root.to_string());
            } else if rp.is_dir() {
                let mut found: Vec<String> = WalkDir::new(rp)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .map(|e| e.path().to_string_lossy().into_owned())
                    .filter(|s| s.ends_with(".md") && !s.ends_with("_index.md"))
                    .collect();
                found.sort();
                for full in found {
                    let rel = Path::new(&full)
                        .strip_prefix(rp)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_default();
                    if let Some(u) = until {
                        if rel.as_str() >= u {
                            eval_files.push(full);
                            continue;
                        }
                    }
                    train_files.push(full);
                }
            }
        }
    }
    (train_files, eval_files)
}

pub fn collect_vedic_files(vedic_root: &Path) -> (Vec<String>, Vec<String>) {
    let mut vedic_all: Vec<String> = Vec::new();
    if vedic_root.is_dir() {
        let mut found: Vec<String> = WalkDir::new(vedic_root)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.path().to_string_lossy().into_owned())
            .filter(|s| s.ends_with(".md") && !s.ends_with("_index.md"))
            .collect();
        found.sort();
        for fp in found {
            let Ok(mut f) = File::open(&fp) else {
                continue;
            };
            let mut buf = vec![0u8; 12000];
            let Ok(n) = f.read(&mut buf) else {
                continue;
            };
            let head = String::from_utf8_lossy(&buf[..n]);
            if head.contains("पद-पाठः (यान्त्रिकः")
                || head.contains("विनियोगः</summary>")
                || head.contains("अवतारिका</summary>")
            {
                vedic_all.push(fp);
            }
        }
    }
    let split_pt = 1.max((vedic_all.len() as f64 * 0.85) as usize).min(vedic_all.len());
    let eval = vedic_all.split_off(split_pt);
    (vedic_all, eval)
}

pub fn build_sft_datasets(
    out_dir: &Path,
    seed: u64,
    vedic_root: Option<&Path>,
) -> Result<BTreeMap<String, usize>, String> {
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut rng = StdRng::seed_from_u64(seed);
    let (ra_train, ra_eval) = collect_ra_files();
    let v_root = vedic_root.unwrap_or_else(|| Path::new("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content"));
    let (vedic_train, vedic_eval) = collect_vedic_files(v_root);

    let mut tm_train_src = ra_train.clone();
    tm_train_src.extend(vedic_train.iter().take(60).cloned());
    let mut ci_train_src = vedic_train.clone();
    ci_train_src.extend(ra_train.iter().cloned());

    let mut train_recs = extract_proofreading_examples(&ra_train, &mut rng, 320, 850, 950, 200);
    train_recs.extend(extract_structural_and_mixed_examples(&ra_train, &mut rng, 200));
    train_recs.extend(extract_translation_matcher_examples(&tm_train_src, &mut rng, 300));
    train_recs.extend(extract_commentary_interleaver_examples(&ci_train_src, &mut rng, 220));
    train_recs.extend(extract_padapatha_examples(&vedic_train, &mut rng, 160));
    train_recs.shuffle(&mut rng);

    let mut tm_eval_src = ra_eval.clone();
    tm_eval_src.extend(vedic_eval.iter().take(20).cloned());
    let mut ci_eval_src = vedic_eval.clone();
    ci_eval_src.extend(ra_eval.iter().cloned());

    let mut eval_recs = extract_proofreading_examples(&ra_eval, &mut rng, 40, 40, 40, 20);
    eval_recs.extend(extract_structural_and_mixed_examples(&ra_eval, &mut rng, 25));
    eval_recs.extend(extract_translation_matcher_examples(&tm_eval_src, &mut rng, 30));
    eval_recs.extend(extract_commentary_interleaver_examples(&ci_eval_src, &mut rng, 25));
    eval_recs.extend(extract_padapatha_examples(&vedic_eval, &mut rng, 25));

    for (name, recs) in [("train.jsonl", &train_recs), ("eval.jsonl", &eval_recs)] {
        let f = File::create(out_dir.join(name)).map_err(|e| e.to_string())?;
        let mut w = BufWriter::new(f);
        for r in recs {
            writeln!(w, "{}", r).map_err(|e| e.to_string())?;
        }
    }

    let mut summary: BTreeMap<String, usize> = BTreeMap::new();
    summary.insert("train_total".into(), train_recs.len());
    summary.insert("eval_total".into(), eval_recs.len());
    for (prefix, recs) in [("train", &train_recs), ("eval", &eval_recs)] {
        for r in recs {
            let tt = r["task_type"].as_str().unwrap_or("unknown");
            *summary.entry(format!("{prefix}_{tt}")).or_insert(0) += 1;
        }
    }
    fs::write(
        out_dir.join("manifest.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    Ok(summary)
}
