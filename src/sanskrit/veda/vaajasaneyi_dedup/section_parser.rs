//! Structured Markdown section parser, hemistich merger, and `सर्वाष् टीकाः` Kāṇva merger
//! ported from `doc_curation_projects/veda/yajuH/vaajasaneyi/dedup/section_parser.py` & `tika_merger.py`.

use std::collections::{BTreeMap, HashMap, HashSet};

use indexmap::IndexMap;
use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{parse_top_level_details, slice_chars};
use md_curation::content_processor::include::seeker;
use regex::Regex;

use crate::sanskrit::veda::block_parser::{format_details_block, render_js_include_stub};
use crate::sanskrit::veda::dedup::commentary_merger::merge_author_bodies;
use crate::sanskrit::veda::norm::normalize_phonetic;

pub const KANVA_TIKA_AUTHOR_MAP: &[(&str, &str)] = &[
    ("सायण-टीका", "सायण-टीका (काण्वी)"),
    ("आनन्दबोध-टीका", "आनन्दबोध-टीका"),
    ("अनन्ताचार्य-टीका", "अनन्ताचार्य-टीका"),
];

pub const EARLY_CLASSICAL_SUMMARIES: &[&str] = &[
    "उवट-टीका",
    "महीधर-टीका",
    "सायण-टीका",
    "सायणटीका",
    "भट्टभास्कर-टीका",
];

pub const KANVA_MANAGED_TIKA_SUMMARIES: &[&str] = &[
    "मूलम् - काण्वम्",
    "पदपाठः - काण्वः",
    "सायण-टीका (काण्वी)",
    "आनन्दबोध-टीका",
    "अनन्ताचार्य-टीका",
];

#[derive(Debug, Clone)]
pub struct VskEntry {
    pub kandika_ref: String,
    pub is_exact_reading: bool,
    pub vp: String,
    pub tika_blocks: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct VskSubBlock {
    pub av_blocks: Vec<(String, String)>,
    pub vp: String,
    pub tika_blocks: Vec<(String, String)>,
    pub is_js_include: bool,
    pub raw_html: String,
    pub kandika_ref: String,
}

pub fn split_top_level_chunks_vs(body: &str) -> Vec<(bool, String, String)> {
    // Returns Vec<(is_details, title_or_url, inner_or_raw)>
    let mut chunks = Vec::new();
    let incs = seeker::parse_js_includes(body, false, None, None, false, true).unwrap_or_default();
    let map = CharMap::new(body);
    let mut cursor = 0usize;
    for blk in incs {
        if blk.start > cursor {
            let seg = slice_chars(body, &map, cursor, blk.start);
            for (_, _, ttl, inner) in parse_top_level_details(&seg, false).unwrap_or_default() {
                chunks.push((true, ttl.trim().to_string(), inner.trim().to_string()));
            }
        }
        chunks.push((false, blk.url, blk.raw));
        cursor = blk.end;
    }
    if cursor < map.char_len() {
        let seg = slice_chars(body, &map, cursor, map.char_len());
        for (_, _, ttl, inner) in parse_top_level_details(&seg, false).unwrap_or_default() {
            chunks.push((true, ttl.trim().to_string(), inner.trim().to_string()));
        }
    }
    chunks
}

fn parse_details_children(inner: &str) -> Vec<(String, String)> {
    parse_top_level_details(inner, false)
        .unwrap_or_default()
        .into_iter()
        .map(|(_, _, ttl, body)| (ttl.trim().to_string(), body.trim().to_string()))
        .collect()
}

pub fn parse_vsk_section(section_text: &str, ch: usize, k_idx: usize) -> (String, Vec<VskSubBlock>) {
    let mut lines = section_text.lines();
    let heading = lines.next().unwrap_or("").trim().to_string();
    let rest: String = lines.collect::<Vec<_>>().join("\n");
    let chunks = split_top_level_chunks_vs(&rest);
    let mut subs = Vec::new();
    let mut pending_av: Vec<(String, String)> = Vec::new();
    let mut i = 0usize;
    let kref = format!("{ch}.{k_idx}");

    while i < chunks.len() {
        let (is_det, ref t_or_u, ref body_or_raw) = chunks[i];
        if is_det {
            if t_or_u.contains("अवतारिका") {
                pending_av.extend(parse_details_children(body_or_raw));
                i += 1;
                continue;
            }
            if t_or_u == "विश्वास-प्रस्तुतिः" {
                let mut tika_kids = Vec::new();
                if i + 1 < chunks.len() && chunks[i + 1].0 && chunks[i + 1].1 == "सर्वाष् टीकाः" {
                    tika_kids = parse_details_children(&chunks[i + 1].2);
                    i += 2;
                } else if i + 1 < chunks.len() && !chunks[i + 1].0 {
                    let raw_inc = chunks[i + 1].2.clone();
                    subs.push(VskSubBlock {
                        av_blocks: std::mem::take(&mut pending_av),
                        vp: body_or_raw.clone(),
                        tika_blocks: Vec::new(),
                        is_js_include: true,
                        raw_html: raw_inc,
                        kandika_ref: kref.clone(),
                    });
                    i += 2;
                    continue;
                } else {
                    i += 1;
                }
                subs.push(VskSubBlock {
                    av_blocks: std::mem::take(&mut pending_av),
                    vp: body_or_raw.clone(),
                    tika_blocks: tika_kids,
                    is_js_include: false,
                    raw_html: String::new(),
                    kandika_ref: kref.clone(),
                });
                continue;
            }
            let tk = if t_or_u == "सर्वाष् टीकाः" {
                parse_details_children(body_or_raw)
            } else {
                vec![(t_or_u.clone(), body_or_raw.clone())]
            };
            subs.push(VskSubBlock {
                av_blocks: std::mem::take(&mut pending_av),
                vp: String::new(),
                tika_blocks: tk,
                is_js_include: false,
                raw_html: String::new(),
                kandika_ref: kref.clone(),
            });
            i += 1;
        } else {
            let mut combined = body_or_raw.clone();
            if body_or_raw.contains("Rk/vishvAsa-prastutiH/")
                && i + 1 < chunks.len()
                && !chunks[i + 1].0
                && chunks[i + 1].1.contains("Rk/sarvASh_TIkAH/")
            {
                combined.push('\n');
                combined.push_str(&chunks[i + 1].2);
                i += 2;
            } else {
                i += 1;
            }
            subs.push(VskSubBlock {
                av_blocks: std::mem::take(&mut pending_av),
                vp: String::new(),
                tika_blocks: Vec::new(),
                is_js_include: true,
                raw_html: combined,
                kandika_ref: kref.clone(),
            });
        }
    }
    (heading, subs)
}

fn merge_av_blocks(existing: &[(String, String)], extra: &[(String, String)]) -> Vec<(String, String)> {
    let mut by_title: IndexMap<String, Vec<String>> = IndexMap::new();
    for (ttl, body) in existing.iter().chain(extra.iter()) {
        by_title.entry(ttl.clone()).or_default().push(body.clone());
    }
    by_title
        .into_iter()
        .map(|(ttl, bodies)| (ttl, merge_author_bodies(&bodies, false, false)))
        .collect()
}

pub fn merge_vsk_hemistich_pair(
    b1: &VskSubBlock,
    b2: &VskSubBlock,
    next_sub: Option<&VskSubBlock>,
) -> (VskSubBlock, Option<VskSubBlock>) {
    let k1: HashMap<&str, &str> = b1.tika_blocks.iter().map(|(t, b)| (t.as_str(), b.as_str())).collect();
    let k2: HashMap<&str, &str> = b2.tika_blocks.iter().map(|(t, b)| (t.as_str(), b.as_str())).collect();
    let mut h1_av = b1.av_blocks.clone();
    let mut moved_mid = String::new();
    let mut moved_tail = String::new();
    let mut next_out = next_sub.cloned();

    for (ttl, body) in &b2.av_blocks {
        if body.contains("कुविद्") {
            if let Some(ref mut nxt) = next_out {
                nxt.av_blocks = merge_av_blocks(&nxt.av_blocks, &[(ttl.clone(), body.clone())]);
                continue;
            }
        }
        if ttl == "आनन्दबोधः - अवतारिका" && body.contains("मण्डलं प्रत्याह") {
            moved_mid = body.clone();
        } else if ttl == "आनन्दबोधः - अवतारिका" && body.trim_start().starts_with("इत उत्तरं") {
            moved_tail = body.clone();
        } else {
            h1_av = merge_av_blocks(&h1_av, &[(ttl.clone(), body.clone())]);
        }
    }

    let vp_merged = format!("{}  \n{}", b1.vp.trim(), b2.vp.trim());
    let mut seen_t = HashSet::new();
    let mut all_titles = Vec::new();
    for (t, _) in b1.tika_blocks.iter().chain(b2.tika_blocks.iter()) {
        if seen_t.insert(t.clone()) {
            all_titles.push(t.clone());
        }
    }
    let re_p_end = Regex::new(r"[।\s]*[०-९]+\s*।?\s*$").unwrap();
    let mut tika_out = Vec::new();
    for ttl in all_titles {
        let v1 = k1.get(ttl.as_str()).map(|s| s.trim()).unwrap_or("");
        let v2 = k2.get(ttl.as_str()).map(|s| s.trim()).unwrap_or("");
        let merged_val = if ttl == "Griffith" {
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
        } else if ttl == "आनन्दबोध-टीका" {
            let parts: Vec<String> = [v1, moved_mid.as_str(), v2, moved_tail.as_str()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect();
            merge_author_bodies(&parts, true, false)
        } else {
            let parts: Vec<String> = [v1, v2]
                .into_iter()
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect();
            merge_author_bodies(&parts, true, false)
        };
        if !merged_val.is_empty() {
            tika_out.push((ttl, merged_val));
        }
    }
    if !tika_out.iter().any(|(t, _)| t == "आनन्दबोध-टीका")
        && (!moved_mid.is_empty() || !moved_tail.is_empty())
    {
        let joined = [moved_mid.as_str(), moved_tail.as_str()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join("  \n");
        tika_out.push(("आनन्दबोध-टीका".to_string(), joined));
    }
    (
        VskSubBlock {
            av_blocks: h1_av,
            vp: vp_merged,
            tika_blocks: tika_out,
            is_js_include: false,
            raw_html: String::new(),
            kandika_ref: b1.kandika_ref.clone(),
        },
        next_out,
    )
}

pub fn render_vsk_section(heading: &str, subs: &[VskSubBlock]) -> String {
    let mut out = vec![heading.to_string()];
    for sub in subs {
        let av_kids: Vec<String> = sub
            .av_blocks
            .iter()
            .filter(|(_, b)| !b.trim().is_empty())
            .map(|(t, b)| format_details_block(t, b, false))
            .collect();
        if !av_kids.is_empty() {
            out.push(format!(
                "<details><summary>सर्वा अवतारिकाः</summary>\n{}\n</details>",
                av_kids.join("\n")
            ));
        }
        if sub.is_js_include {
            if !sub.vp.trim().is_empty() {
                out.push(format!("{}\n", format_details_block("विश्वास-प्रस्तुतिः", &sub.vp, true)));
            }
            out.push(sub.raw_html.trim().to_string());
        } else {
            let mut parts = Vec::new();
            if !sub.vp.trim().is_empty() {
                parts.push(format!("{}\n", format_details_block("विश्वास-प्रस्तुतिः", &sub.vp, true)));
            }
            let tk_kids: Vec<String> = sub
                .tika_blocks
                .iter()
                .filter(|(_, b)| !b.trim().is_empty())
                .map(|(t, b)| format_details_block(t, b, false))
                .collect();
            if !tk_kids.is_empty() {
                parts.push(format!(
                    "<details><summary>सर्वाष् टीकाः</summary>\n{}\n</details>",
                    tk_kids.join("\n")
                ));
            }
            if !parts.is_empty() {
                out.push(parts.join("\n"));
            }
        }
    }
    format!("{}\n", out.join("\n").trim_end())
}

pub fn collect_kanva_tika_additions(
    vsk_entries: &[VskEntry],
) -> (bool, String, String, BTreeMap<String, String>) {
    let has_variant = vsk_entries.iter().any(|e| !e.is_exact_reading);
    let mut seen_mulas = Vec::new();
    let mut seen_m_keys = HashSet::new();
    let mut padas = Vec::new();
    let mut seen_p_keys = HashSet::new();
    let mut by_author: HashMap<&str, Vec<String>> = HashMap::new();

    for e in vsk_entries {
        let kd: HashMap<&str, &str> = e.tika_blocks.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        if let Some(m) = kd.get("मूलम्").map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let mk = normalize_phonetic(m, true, true);
            if seen_m_keys.insert(mk) {
                seen_mulas.push(m.to_string());
            }
        }
        if let Some(p) = kd.get("पदपाठः").map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let pk = normalize_phonetic(p, true, true);
            if seen_p_keys.insert(pk) {
                padas.push(p.to_string());
            }
        }
        for &(src_lbl, dst_lbl) in KANVA_TIKA_AUTHOR_MAP {
            if let Some(val) = kd.get(src_lbl).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                by_author.entry(dst_lbl).or_default().push(val.to_string());
            }
        }
    }
    let mut auth_merged = BTreeMap::new();
    for &(_, dst_lbl) in KANVA_TIKA_AUTHOR_MAP {
        if let Some(bodies) = by_author.get(dst_lbl) {
            let merged = merge_author_bodies(bodies, true, false);
            if !merged.is_empty() {
                auth_merged.insert(dst_lbl.to_string(), merged);
            }
        }
    }
    (has_variant, seen_mulas.join("\n\n"), padas.join("\n\n"), auth_merged)
}

pub fn merge_sarva_tikaa_chunks(
    chunks: &[(bool, String, String)],
    vsk_entries: &[VskEntry],
) -> Vec<String> {
    let (has_variant, mula_k, pada_k, auth_map) = collect_kanva_tika_additions(vsk_entries);
    let mut base_chunks: Vec<(bool, String, String)> = Vec::new();
    for (is_det, t_or_u, body_or_raw) in chunks {
        if *is_det {
            if KANVA_MANAGED_TIKA_SUMMARIES.contains(&t_or_u.as_str()) {
                continue;
            }
            let ttl = if has_variant && t_or_u == "मूलम्" {
                "मूलम् - माध्यन्दिनम्".to_string()
            } else {
                t_or_u.clone()
            };
            base_chunks.push((true, ttl, body_or_raw.clone()));
        } else {
            base_chunks.push((false, String::new(), body_or_raw.clone()));
        }
    }

    let has_nested_inc = base_chunks.iter().any(|(d, _, _)| !*d);
    let mut out_blocks = Vec::new();
    let mut inserted_mula_k = false;
    let mut inserted_pada_k = false;
    let mut inserted_tikas = false;

    let append_tikas = |out: &mut Vec<String>, done: &mut bool| {
        if *done {
            return;
        }
        for &(_, dst_lbl) in KANVA_TIKA_AUTHOR_MAP {
            if let Some(val) = auth_map.get(dst_lbl) {
                out.push(format_details_block(dst_lbl, val, false));
            }
        }
        *done = true;
    };

    let last_classical_i = base_chunks
        .iter()
        .rposition(|(d, ttl, _)| *d && EARLY_CLASSICAL_SUMMARIES.contains(&ttl.as_str()));

    for (idx, (is_det, ttl, inner)) in base_chunks.iter().enumerate() {
        if !*is_det {
            if has_variant && !mula_k.is_empty() && !inserted_mula_k {
                out_blocks.push(format_details_block("मूलम् - काण्वम्", &mula_k, false));
                inserted_mula_k = true;
            }
            if !pada_k.is_empty() && !inserted_pada_k {
                out_blocks.push(format_details_block("पदपाठः - काण्वः", &pada_k, false));
                inserted_pada_k = true;
            }
            out_blocks.push(inner.trim().to_string());
            continue;
        }
        out_blocks.push(format_details_block(ttl, inner, false));
        if has_variant
            && !mula_k.is_empty()
            && !inserted_mula_k
            && matches!(ttl.as_str(), "मूलम् - माध्यन्दिनम्" | "मूलम् - तैत्तिरीयम्" | "मूलम्")
        {
            let nxt_mula = base_chunks.get(idx + 1).is_some_and(|x| x.1.starts_with("मूलम्"));
            if !nxt_mula {
                out_blocks.push(format_details_block("मूलम् - काण्वम्", &mula_k, false));
                inserted_mula_k = true;
            }
        }
        if !pada_k.is_empty()
            && !inserted_pada_k
            && (ttl.contains("पदपाठः") || ttl.contains("पद-पाठः"))
        {
            let nxt_pada = base_chunks
                .get(idx + 1)
                .is_some_and(|x| x.1.contains("पदपाठः") || x.1.contains("पद-पाठः"));
            if !nxt_pada {
                out_blocks.push(format_details_block("पदपाठः - काण्वः", &pada_k, false));
                inserted_pada_k = true;
            }
        }
        if !has_nested_inc && last_classical_i == Some(idx) {
            append_tikas(&mut out_blocks, &mut inserted_tikas);
        }
    }

    if has_variant && !mula_k.is_empty() && !inserted_mula_k {
        out_blocks.insert(0, format_details_block("मूलम् - काण्वम्", &mula_k, false));
    }
    if !pada_k.is_empty() && !inserted_pada_k {
        let pos_p = usize::from(out_blocks.first().is_some_and(|b| b.contains("मूलम्")));
        out_blocks.insert(pos_p, format_details_block("पदपाठः - काण्वः", &pada_k, false));
    }
    let re_ws = Regex::new(r"\s+").unwrap();
    let only_triv = has_nested_inc
        && auth_map.values().all(|v| {
            re_ws.replace_all(v, "").chars().count() < 90 && v.contains("व्याख्यात")
        });
    if !inserted_tikas && !only_triv {
        append_tikas(&mut out_blocks, &mut inserted_tikas);
    }
    out_blocks
}

pub fn render_vsk_stub(url: &str, title: Option<&str>, collapsed: bool, includetitle: Option<&str>) -> String {
    render_js_include_stub(url, title, collapsed, includetitle, 3)
}
