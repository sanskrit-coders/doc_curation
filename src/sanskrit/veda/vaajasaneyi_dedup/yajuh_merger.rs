//! Extract shared non-Ṛk Yajuḥ blocks into `static/.../yajuH/sarva-prastutiH/` and link VS-M and VS-K
//! ported from `doc_curation_projects/veda/yajuH/vaajasaneyi/dedup/yajuh_merger.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

use md_curation::content_processor::section_helper;
use regex::Regex;

use crate::sanskrit::accent::us_converter::{to_us_accents_markdown, DEFAULT_US_PAUSES};
use crate::sanskrit::veda::dedup::commentary_merger::merge_author_bodies;
use crate::sanskrit::veda::norm::{
    chapter_distance, format_static_title_and_stem, normalize_phonetic, short_opening_words,
    to_dev_digits, STATIC_URL_YAJUH,
};
use crate::sanskrit::veda::vaajasaneyi_dedup::section_parser::{
    merge_sarva_tikaa_chunks, parse_vsk_section, render_vsk_section, render_vsk_stub, VskEntry,
    VskSubBlock,
};

#[derive(Debug, Clone, Default)]
pub struct YajuhMatchStats {
    pub yajuh_shared_files: usize,
    pub vsk_yajuh_blocks_linked: usize,
    pub vsk_yajuh_span2_merged: usize,
}

#[derive(Debug, Clone)]
struct VsmSlot {
    slot_id: usize,
    ch: usize,
    k: usize,
    sub_idx: usize,
    trailing_idx: Option<usize>,
    vp: String,
    pb: String,
    pa: String,
}

fn make_yajuh_rel_path(vsm_ch: usize, vsm_k: usize, vp: &str, used_rels: &mut HashSet<String>) -> String {
    let (_, stem) = format_static_title_and_stem(vp, "", 3, 36, 45);
    let mut cand = format!("{vsm_ch:02}/{vsm_k:02}_{stem}.md");
    let mut suffix = 2usize;
    while used_rels.contains(&cand) {
        cand = format!("{vsm_ch:02}/{vsm_k:02}_{stem}_{suffix}.md");
        suffix += 1;
    }
    used_rels.insert(cand.clone());
    cand
}

fn ensure_yajuh_index_files(yajuh_dir: &Path, chapters: &BTreeSet<usize>) -> Result<(), String> {
    if let Some(p) = yajuh_dir.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
        let idx = p.join("_index.md");
        if !idx.exists() {
            fs::write(idx, "+++\ntitle = \"यजुः\"\nunicode_script = \"devanagari\"\n+++\n")
                .map_err(|e| e.to_string())?;
        }
    }
    fs::create_dir_all(yajuh_dir).map_err(|e| e.to_string())?;
    let idx = yajuh_dir.join("_index.md");
    if !idx.exists() {
        fs::write(idx, "+++\ntitle = \"+सर्व-प्रस्तुतिः\"\nunicode_script = \"devanagari\"\n+++\n")
            .map_err(|e| e.to_string())?;
    }
    for &ch in chapters {
        let ch_dir = yajuh_dir.join(format!("{ch:02}"));
        fs::create_dir_all(&ch_dir).map_err(|e| e.to_string())?;
        let ch_idx = ch_dir.join("_index.md");
        if !ch_idx.exists() {
            let dev_ch = to_dev_digits(&format!("{ch:02}"));
            fs::write(
                ch_idx,
                format!("+++\ntitle = \"{dev_ch}\"\nunicode_script = \"devanagari\"\n+++\n"),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn merge_two_tika_lists(t1: &[(String, String)], t2: &[(String, String)]) -> Vec<(String, String)> {
    let d1: HashMap<&str, &str> = t1.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let d2: HashMap<&str, &str> = t2.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut seen = HashSet::new();
    let mut titles = Vec::new();
    for (t, _) in t1.iter().chain(t2.iter()) {
        if seen.insert(t.clone()) {
            titles.push(t.clone());
        }
    }
    let re_p_end = Regex::new(r"[।\s]*[०-९]+\s*।?\s*$").unwrap();
    let mut out = Vec::new();
    for ttl in titles {
        let v1 = d1.get(ttl.as_str()).map(|s| s.trim()).unwrap_or("");
        let v2 = d2.get(ttl.as_str()).map(|s| s.trim()).unwrap_or("");
        let val = if ttl == "Griffith" {
            [v1, v2].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
        } else if ttl == "मूलम्" {
            if !v1.is_empty() && !v2.is_empty() {
                format!("{v1}  \n{v2}")
            } else {
                format!("{v1}{v2}")
            }
        } else if ttl == "पदपाठः" {
            let p1 = re_p_end.replace(v1, "").trim().to_string();
            if !p1.is_empty() && !v2.is_empty() {
                format!("{p1} {v2}")
            } else {
                format!("{v1}{v2}")
            }
        } else {
            let parts: Vec<String> = [v1, v2]
                .into_iter()
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect();
            merge_author_bodies(&parts, true, false)
        };
        if !val.is_empty() {
            out.push((ttl, val));
        }
    }
    out
}

pub fn extract_and_link_shared_yajuh(
    vsm_dir: &Path,
    vsk_dir: &Path,
    yajuh_dir: &Path,
    rk_norm_set: &HashSet<String>,
    dry_run: bool,
) -> Result<YajuhMatchStats, String> {
    let mut vsm_parsed: BTreeMap<usize, (String, Vec<(String, Vec<VskSubBlock>)>)> = BTreeMap::new();
    let mut vsm_slots: Vec<VsmSlot> = Vec::new();
    for ch in 1..=40 {
        let raw = fs::read_to_string(vsm_dir.join(format!("{ch:02}.md"))).map_err(|e| e.to_string())?;
        let (preamble, secs) = section_helper::split_preamble_and_raw_sections(
            &raw, 2, None, None, false, false, false, false,
        )
        .map_err(|e| e.to_string())?;
        let mut sec_list = Vec::new();
        for (k_i, sec_obj) in secs.iter().enumerate() {
            let k_idx = k_i + 1;
            let (_, subs) = parse_vsk_section(&sec_obj.raw, ch, k_idx);
            let vp_indices: Vec<usize> = subs
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.is_js_include && !s.vp.trim().is_empty())
                .map(|(i, _)| i)
                .collect();
            let trailing_idx = if vp_indices.len() == 1
                && subs.len() == vp_indices[0] + 2
                && !subs.last().unwrap().is_js_include
                && subs.last().unwrap().vp.trim().is_empty()
                && subs.last().unwrap().av_blocks.is_empty()
            {
                Some(vp_indices[0] + 1)
            } else {
                None
            };
            for &idx in &vp_indices {
                let s = &subs[idx];
                let pb = normalize_phonetic(&s.vp, false, true);
                if pb.chars().count() < 8 {
                    continue;
                }
                vsm_slots.push(VsmSlot {
                    slot_id: vsm_slots.len(),
                    ch,
                    k: k_idx,
                    sub_idx: idx,
                    trailing_idx,
                    vp: s.vp.clone(),
                    pb,
                    pa: normalize_phonetic(&s.vp, true, true),
                });
            }
            sec_list.push((sec_obj.raw.clone(), subs));
        }
        vsm_parsed.insert(ch, (preamble, sec_list));
    }

    let mut by_pa: HashMap<String, Vec<usize>> = HashMap::new();
    for sl in &vsm_slots {
        if !rk_norm_set.contains(&sl.pb) {
            by_pa.entry(sl.pa.clone()).or_default().push(sl.slot_id);
        }
    }

    let mut vsk_matches_by_slot: BTreeMap<usize, Vec<VskEntry>> = BTreeMap::new();
    let mut vsk_parsed_by_ch: BTreeMap<usize, (String, Vec<(String, Vec<VskSubBlock>, HashMap<usize, (usize, usize)>)>)> =
        BTreeMap::new();
    let mut matched_vsk_blocks = 0usize;
    let mut merged_vsk_span2 = 0usize;

    for ch in 1..=40 {
        let raw = fs::read_to_string(vsk_dir.join(format!("{ch:02}.md"))).map_err(|e| e.to_string())?;
        let (preamble, secs) = section_helper::split_preamble_and_raw_sections(
            &raw, 2, None, None, false, false, false, false,
        )
        .map_err(|e| e.to_string())?;
        let mut sec_records = Vec::new();
        for (k_i, sec_obj) in secs.iter().enumerate() {
            let k_idx = k_i + 1;
            let (_, subs) = parse_vsk_section(&sec_obj.raw, ch, k_idx);
            let mut repl: HashMap<usize, (usize, usize)> = HashMap::new();
            let mut used: HashSet<usize> = HashSet::new();
            for sp in [2usize, 1usize] {
                if subs.len() < sp {
                    continue;
                }
                for j in 0..=(subs.len() - sp) {
                    if (0..sp).any(|x| {
                        used.contains(&(j + x))
                            || subs[j + x].is_js_include
                            || subs[j + x].vp.trim().is_empty()
                    }) {
                        continue;
                    }
                    if sp == 2 && !subs[j + 1].av_blocks.is_empty() {
                        continue;
                    }
                    let comb_vp = (0..sp)
                        .map(|x| subs[j + x].vp.trim())
                        .collect::<Vec<_>>()
                        .join("  \n");
                    let pb = normalize_phonetic(&comb_vp, false, true);
                    if pb.chars().count() < 8 || rk_norm_set.contains(&pb) {
                        continue;
                    }
                    let pa = normalize_phonetic(&comb_vp, true, true);
                    let Some(cands) = by_pa.get(&pa) else {
                        continue;
                    };
                    let &sid = cands
                        .iter()
                        .min_by_key(|&&sl_id| {
                            let sl = &vsm_slots[sl_id];
                            (chapter_distance(ch, sl.ch), k_idx.abs_diff(sl.k))
                        })
                        .unwrap();
                    repl.insert(j, (sp, sid));
                    for x in 0..sp {
                        used.insert(j + x);
                    }
                    let tika_kids = if sp == 1 {
                        subs[j].tika_blocks.clone()
                    } else {
                        merge_two_tika_lists(&subs[j].tika_blocks, &subs[j + 1].tika_blocks)
                    };
                    vsk_matches_by_slot.entry(sid).or_default().push(VskEntry {
                        kandika_ref: format!("{ch}.{k_idx}"),
                        is_exact_reading: true,
                        vp: comb_vp,
                        tika_blocks: tika_kids,
                    });
                    matched_vsk_blocks += 1;
                    if sp == 2 {
                        merged_vsk_span2 += 1;
                    }
                }
            }
            sec_records.push((sec_obj.raw.clone(), subs, repl));
        }
        vsk_parsed_by_ch.insert(ch, (preamble, sec_records));
    }

    let mut used_rels = HashSet::new();
    let mut slot_rel: BTreeMap<usize, String> = BTreeMap::new();
    let mut touched_chapters = BTreeSet::new();
    for &sid in vsk_matches_by_slot.keys() {
        let sl = &vsm_slots[sid];
        slot_rel.insert(sid, make_yajuh_rel_path(sl.ch, sl.k, &sl.vp, &mut used_rels));
        touched_chapters.insert(sl.ch);
    }

    if !dry_run && !slot_rel.is_empty() {
        ensure_yajuh_index_files(yajuh_dir, &touched_chapters)?;
        for (&sid, rel) in &slot_rel {
            let sl = &vsm_slots[sid];
            let (_, ref sec_list) = vsm_parsed[&sl.ch];
            let (_, ref subs) = sec_list[sl.k - 1];
            let sub = &subs[sl.sub_idx];
            let mut vsm_tika = sub.tika_blocks.clone();
            if let Some(ti) = sl.trailing_idx {
                vsm_tika.extend(subs[ti].tika_blocks.clone());
            }
            let chunks: Vec<(bool, String, String)> =
                vsm_tika.into_iter().map(|(t, b)| (true, t, b)).collect();
            let merged_tika_blocks = merge_sarva_tikaa_chunks(&chunks, &vsk_matches_by_slot[&sid]);
            let vp_us = to_us_accents_markdown(&sl.vp, DEFAULT_US_PAUSES, true, "").trim().to_string();
            let dev_k = to_dev_digits(&format!("{:02}", sl.k));
            let title_w = short_opening_words(&vp_us, 3, 36);
            let content = format!(
                "+++\ntitle = \"{dev_k} {title_w}\"\nunicode_script = \"devanagari\"\n+++\n\
                 <details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp_us}\n</details>\n\n\
                 <details><summary>सर्वाष् टीकाः</summary>\n{}\n</details>\n",
                merged_tika_blocks.join("\n")
            );
            let tp = yajuh_dir.join(rel);
            if let Some(p) = tp.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::write(tp, content).map_err(|e| e.to_string())?;
        }

        let mut slots_by_vsm_sec: HashMap<(usize, usize), Vec<&VsmSlot>> = HashMap::new();
        for &sid in slot_rel.keys() {
            let sl = &vsm_slots[sid];
            slots_by_vsm_sec.entry((sl.ch, sl.k)).or_default().push(sl);
        }
        for ch in 1..=40 {
            let (ref preamble, ref sec_list) = vsm_parsed[&ch];
            let mut out_secs = Vec::new();
            let mut ch_changed = false;
            for (k_i, (orig_sec, subs)) in sec_list.iter().enumerate() {
                let k_idx = k_i + 1;
                let Some(sec_hits) = slots_by_vsm_sec.get(&(ch, k_idx)) else {
                    out_secs.push(format!("{}\n", orig_sec.trim_end()));
                    continue;
                };
                ch_changed = true;
                let by_sub_idx: HashMap<usize, usize> =
                    sec_hits.iter().map(|sl| (sl.sub_idx, sl.slot_id)).collect();
                let skip_trailing: HashSet<usize> =
                    sec_hits.iter().filter_map(|sl| sl.trailing_idx).collect();
                let mut new_subs = Vec::new();
                for (idx, sub) in subs.iter().enumerate() {
                    if skip_trailing.contains(&idx) {
                        continue;
                    }
                    if let Some(&sid) = by_sub_idx.get(&idx) {
                        let stub = render_vsk_stub(
                            &format!("{STATIC_URL_YAJUH}/{}", slot_rel[&sid]),
                            None,
                            false,
                            Some("false"),
                        );
                        new_subs.push(VskSubBlock {
                            av_blocks: sub.av_blocks.clone(),
                            vp: String::new(),
                            tika_blocks: Vec::new(),
                            is_js_include: true,
                            raw_html: stub,
                            kandika_ref: String::new(),
                        });
                    } else {
                        new_subs.push(sub.clone());
                    }
                }
                let hdr = orig_sec.lines().next().unwrap_or("").trim();
                out_secs.push(render_vsk_section(hdr, &new_subs));
            }
            if ch_changed {
                fs::write(
                    vsm_dir.join(format!("{ch:02}.md")),
                    format!("{preamble}{}\n", out_secs.join("\n").trim_end()),
                )
                .map_err(|e| e.to_string())?;
            }
        }

        for ch in 1..=40 {
            let (ref preamble, ref sec_records) = vsk_parsed_by_ch[&ch];
            let mut out_secs = Vec::new();
            let mut ch_changed = false;
            for (orig_sec, subs, repl) in sec_records {
                if repl.is_empty() {
                    out_secs.push(format!("{}\n", orig_sec.trim_end()));
                    continue;
                }
                ch_changed = true;
                let mut new_subs = Vec::new();
                let mut j = 0usize;
                while j < subs.len() {
                    if let Some(&(sp, sid)) = repl.get(&j) {
                        let stub = render_vsk_stub(
                            &format!("{STATIC_URL_YAJUH}/{}", slot_rel[&sid]),
                            None,
                            false,
                            Some("false"),
                        );
                        new_subs.push(VskSubBlock {
                            av_blocks: subs[j].av_blocks.clone(),
                            vp: String::new(),
                            tika_blocks: Vec::new(),
                            is_js_include: true,
                            raw_html: stub,
                            kandika_ref: String::new(),
                        });
                        j += sp;
                    } else {
                        new_subs.push(subs[j].clone());
                        j += 1;
                    }
                }
                let hdr = orig_sec.lines().next().unwrap_or("").trim();
                out_secs.push(render_vsk_section(hdr, &new_subs));
            }
            if ch_changed {
                fs::write(
                    vsk_dir.join(format!("{ch:02}.md")),
                    format!("{preamble}{}\n", out_secs.join("\n").trim_end()),
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }

    Ok(YajuhMatchStats {
        yajuh_shared_files: slot_rel.len(),
        vsk_yajuh_blocks_linked: matched_vsk_blocks,
        vsk_yajuh_span2_merged: merged_vsk_span2,
    })
}
