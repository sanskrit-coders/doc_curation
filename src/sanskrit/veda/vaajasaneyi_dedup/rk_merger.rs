//! Rk matching, VS-M static commentary merging, and VS-K `js_include` replacement
//! ported from `doc_curation_projects/veda/yajuH/vaajasaneyi/dedup/rk_merger.py`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::content_processor::details::common::parse_details;
use md_curation::content_processor::section_helper;
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::accent::us_converter::split_frontmatter_verbatim;
use crate::sanskrit::veda::norm::{
    chapter_distance, is_no_patha_bheda, normalize_phonetic, STATIC_URL_RK_TK, STATIC_URL_RK_VP,
    VSM_RK_DIR,
};
use crate::sanskrit::veda::vaajasaneyi_dedup::section_parser::{
    merge_sarva_tikaa_chunks, merge_vsk_hemistich_pair, parse_vsk_section, render_vsk_section,
    render_vsk_stub, split_top_level_chunks_vs, VskEntry, VskSubBlock,
};
use crate::scraping::misc_sites::titus::char_similarity;

#[derive(Debug, Clone)]
pub struct RkEntry {
    pub rel: String,
    pub ch: usize,
    pub k: usize,
    pub vp: String,
    pub pb: String,
    pub sarva_path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct RkMatchStats {
    pub rk_exact_blocks: usize,
    pub rk_variant_blocks: usize,
    pub hemistich_pairs_merged: usize,
}

pub fn load_rk_index(rk_dir: &Path) -> (Vec<RkEntry>, HashMap<String, HashSet<usize>>) {
    let vp_root = rk_dir.join("vishvAsa-prastutiH");
    let mut entries = Vec::new();
    let mut grams: HashMap<String, HashSet<usize>> = HashMap::new();
    let re_k = Regex::new(r"^(\d+)").unwrap();

    let mut files: Vec<PathBuf> = WalkDir::new(&vp_root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_file()
                && e.path().extension().and_then(|s| s.to_str()) == Some("md")
                && e.path().file_name().and_then(|s| s.to_str()) != Some("_index.md")
        })
        .map(|e| e.into_path())
        .collect();
    files.sort();

    for fp in files {
        let Ok(rel_p) = fp.strip_prefix(&vp_root) else { continue };
        let rel = rel_p.to_string_lossy().replace('\\', "/");
        let Ok(raw) = fs::read_to_string(&fp) else { continue };
        let vp_body = if raw.contains("js_include") {
            let blks = parse_details(&raw, None, false, true, false, true).unwrap_or_default();
            blks.into_iter()
                .next()
                .map(|b| b.body)
                .unwrap_or_else(|| split_frontmatter_verbatim(&raw).1.trim().to_string())
        } else {
            split_frontmatter_verbatim(&raw).1.trim().to_string()
        };
        let pb = normalize_phonetic(&vp_body, false, true);
        let ch = rel
            .split('/')
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let fname = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let k = re_k
            .captures(fname)
            .and_then(|c| c[1].parse::<usize>().ok())
            .unwrap_or(0);
        let idx = entries.len();
        entries.push(RkEntry {
            rel: rel.clone(),
            ch,
            k,
            vp: vp_body,
            pb: pb.clone(),
            sarva_path: rk_dir.join("sarvASh_TIkAH").join(&rel),
        });
        let chars: Vec<char> = pb.chars().collect();
        let limit = 1usize.max(chars.len().saturating_sub(4));
        for pos in 0..limit {
            let end = (pos + 5).min(chars.len());
            let g: String = chars[pos..end].iter().collect();
            grams.entry(g).or_default().insert(idx);
        }
    }
    (entries, grams)
}

fn score_rk_candidate<'a>(
    cand_pb: &str,
    first_clause_pb: &str,
    span_len: usize,
    vsk_ch: usize,
    vsk_k: usize,
    rk_entries: &'a [RkEntry],
    grams: &HashMap<String, HashSet<usize>>,
) -> Option<&'a RkEntry> {
    let cand_chars: Vec<char> = cand_pb.chars().collect();
    if cand_chars.len() < 16 {
        return None;
    }
    let mut cands: HashMap<usize, usize> = HashMap::new();
    let limit = 1usize.max(cand_chars.len().saturating_sub(4));
    for pos in 0..limit {
        let end = (pos + 5).min(cand_chars.len());
        let g: String = cand_chars[pos..end].iter().collect();
        if let Some(set) = grams.get(&g) {
            for &ri in set {
                *cands.entry(ri).or_default() += 1;
            }
        }
    }
    if cands.is_empty() {
        return None;
    }
    let mut by_cnt: Vec<(usize, usize)> = cands.into_iter().collect();
    by_cnt.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    by_cnt.truncate(24);

    let first_len = first_clause_pb.chars().count();
    let mut best: Option<(i64, isize, isize, usize)> = None;
    for (ri, _) in by_cnt {
        let ent = &rk_entries[ri];
        let rb = &ent.pb;
        let rb_len = rb.chars().count();
        if rb_len.abs_diff(cand_chars.len()) > 18usize.max((0.28 * cand_chars.len() as f64) as usize) {
            continue;
        }
        let ratio = if cand_pb == rb {
            1.0
        } else {
            char_similarity(cand_pb, rb)
        };
        if ratio < 0.82 {
            continue;
        }
        if span_len == 2 {
            let rb_pref: String = rb.chars().take(first_len + 8).collect();
            if char_similarity(first_clause_pb, &rb_pref) < 0.55 {
                continue;
            }
        }
        let bucket = if (ratio - 1.0).abs() < 1e-12 {
            1000.0
        } else {
            (ratio * 100.0).round()
        };
        let score = ((bucket + ratio) * 10000.0) as i64;
        let key = (
            score,
            -(chapter_distance(vsk_ch, ent.ch) as isize),
            -(vsk_k.abs_diff(ent.k) as isize),
            ri,
        );
        if best.is_none_or(|b| key > b) {
            best = Some(key);
        }
    }
    best.map(|k| &rk_entries[k.3])
}

pub fn match_and_rewrite_vsk_sections(
    vsk_dir: &Path,
    rk_entries: &[RkEntry],
    grams: &HashMap<String, HashSet<usize>>,
    dry_run: bool,
) -> Result<(BTreeMap<String, Vec<VskEntry>>, RkMatchStats), String> {
    let mut merged_by_rk: BTreeMap<String, Vec<VskEntry>> = BTreeMap::new();
    let mut stats = RkMatchStats::default();

    for ch in 1..=40 {
        let fp = vsk_dir.join(format!("{ch:02}.md"));
        let txt = fs::read_to_string(&fp).map_err(|e| e.to_string())?;
        let (preamble, secs) = section_helper::split_preamble_and_raw_sections(
            &txt, 2, None, None, false, false, false, false,
        )
        .map_err(|e| e.to_string())?;
        let mut out_secs = Vec::new();

        for (k_i, sec_obj) in secs.iter().enumerate() {
            let k_idx = k_i + 1;
            let (heading, mut subs) = parse_vsk_section(&sec_obj.raw, ch, k_idx);
            let sub_pbs: Vec<String> = subs
                .iter()
                .map(|s| {
                    if s.is_js_include {
                        String::new()
                    } else {
                        normalize_phonetic(&s.vp, false, true)
                    }
                })
                .collect();

            let mut matched_spans: HashMap<usize, (usize, &RkEntry)> = HashMap::new();
            let mut used: HashSet<usize> = HashSet::new();
            for span_len in [2usize, 1usize] {
                if subs.len() < span_len {
                    continue;
                }
                for j in 0..=(subs.len() - span_len) {
                    if (0..span_len).any(|x| {
                        used.contains(&(j + x)) || subs[j + x].is_js_include || sub_pbs[j + x].is_empty()
                    }) {
                        continue;
                    }
                    let cand_pb: String = (0..span_len).map(|x| sub_pbs[j + x].as_str()).collect();
                    if let Some(hit) = score_rk_candidate(&cand_pb, &sub_pbs[j], span_len, ch, k_idx, rk_entries, grams) {
                        matched_spans.insert(j, (span_len, hit));
                        for x in 0..span_len {
                            used.insert(j + x);
                        }
                    }
                }
            }

            let mut new_subs = Vec::new();
            let mut j = 0usize;
            while j < subs.len() {
                if let Some(&(span_len, hit)) = matched_spans.get(&j) {
                    let stanza = if span_len == 2 {
                        let nxt = subs.get(j + 2).cloned();
                        let (st, nxt_upd) = merge_vsk_hemistich_pair(&subs[j], &subs[j + 1], nxt.as_ref());
                        if let Some(nu) = nxt_upd {
                            if j + 2 < subs.len() {
                                subs[j + 2] = nu;
                            }
                        }
                        stats.hemistich_pairs_merged += 1;
                        st
                    } else {
                        subs[j].clone()
                    };

                    let rel = hit.rel.clone();
                    let exact = is_no_patha_bheda(&stanza.vp, &hit.vp);
                    merged_by_rk.entry(rel.clone()).or_default().push(VskEntry {
                        kandika_ref: format!("{ch}.{k_idx}"),
                        is_exact_reading: exact,
                        vp: stanza.vp.clone(),
                        tika_blocks: stanza.tika_blocks.clone(),
                    });
                    let vp_url = format!("{STATIC_URL_RK_VP}/{rel}");
                    let tk_url = format!("{STATIC_URL_RK_TK}/{rel}");
                    let tk_stub = render_vsk_stub(&tk_url, Some("सर्वाष् टीकाः"), true, None);
                    if exact {
                        let vp_stub = render_vsk_stub(&vp_url, Some("विश्वास-प्रस्तुतिः"), false, None);
                        new_subs.push(VskSubBlock {
                            av_blocks: stanza.av_blocks,
                            vp: String::new(),
                            tika_blocks: Vec::new(),
                            is_js_include: true,
                            raw_html: format!("{vp_stub}\n{tk_stub}"),
                            kandika_ref: stanza.kandika_ref,
                        });
                        stats.rk_exact_blocks += 1;
                    } else {
                        new_subs.push(VskSubBlock {
                            av_blocks: stanza.av_blocks,
                            vp: stanza.vp,
                            tika_blocks: Vec::new(),
                            is_js_include: true,
                            raw_html: tk_stub,
                            kandika_ref: stanza.kandika_ref,
                        });
                        stats.rk_variant_blocks += 1;
                    }
                    j += span_len;
                } else {
                    new_subs.push(subs[j].clone());
                    j += 1;
                }
            }
            out_secs.push(render_vsk_section(&heading, &new_subs));
        }

        if !dry_run {
            let content = format!("{preamble}{}\n", out_secs.join("\n").trim_end());
            fs::write(&fp, content).map_err(|e| e.to_string())?;
        }
    }
    Ok((merged_by_rk, stats))
}

pub fn merge_kanva_into_rk_tiikaa(
    rk_sarva_path: &Path,
    vsk_entries: &[VskEntry],
    dry_run: bool,
) -> Result<bool, String> {
    let raw = fs::read_to_string(rk_sarva_path).map_err(|e| e.to_string())?;
    let (fm, body) = split_frontmatter_verbatim(&raw);
    let chunks = split_top_level_chunks_vs(&body);
    let out_blocks = merge_sarva_tikaa_chunks(&chunks, vsk_entries);
    let fm_part = if fm.is_empty() {
        String::new()
    } else {
        format!("{}\n", fm.trim_end())
    };
    let new_raw = format!("{fm_part}{}\n", out_blocks.join("\n").trim_end());
    if new_raw == raw {
        return Ok(false);
    }
    if !dry_run {
        fs::write(rk_sarva_path, new_raw).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

pub fn default_vsm_rk_dir() -> PathBuf {
    PathBuf::from(VSM_RK_DIR)
}
