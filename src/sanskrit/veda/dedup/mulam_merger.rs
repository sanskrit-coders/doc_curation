//! Consolidate standalone `mUlam/` static trees into `sarvASh_TIkAH/` for RV and AV
//! ported from `doc_curation_projects/veda/dedup/mulam_merger.py`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{parse_top_level_details, slice_chars};
use md_curation::content_processor::include::{seeker, transformer};
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::accent::us_converter::split_frontmatter_verbatim;
use crate::sanskrit::veda::block_parser::format_details_block;
use crate::sanskrit::veda::norm::normalize_phonetic;

#[derive(Debug, Clone)]
pub struct CorpusMulamSpec {
    pub name: &'static str,
    pub shakha_label: &'static str,
    pub mula_dir: &'static str,
    pub sarva_dir: &'static str,
    pub mula_url_prefix: &'static str,
    pub vp_url_prefix: &'static str,
    pub sarva_url_prefix: &'static str,
    pub pada_summary: &'static str,
}

pub const RV_MULAM_SPEC: CorpusMulamSpec = CorpusMulamSpec {
    name: "RV",
    shakha_label: "शाकलम्",
    mula_dir: "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/mUlam",
    sarva_dir: "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH",
    mula_url_prefix: "/vedAH_Rk/shAkalam/saMhitA/mUlam/",
    vp_url_prefix: "/vedAH_Rk/shAkalam/saMhitA/vishvAsa-prastutiH/",
    sarva_url_prefix: "/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/",
    pada_summary: "पद-पाठः",
};

pub const AV_MULAM_SPEC: CorpusMulamSpec = CorpusMulamSpec {
    name: "AV",
    shakha_label: "शौनकम्",
    mula_dir: "/home/vvasuki/gitland/vishvAsa/vedAH/static/atharva/shaunakam/rUDha-saMhitA/mUlam",
    sarva_dir: "/home/vvasuki/gitland/vishvAsa/vedAH/static/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH",
    mula_url_prefix: "/vedAH/atharva/shaunakam/rUDha-saMhitA/mUlam/",
    vp_url_prefix: "/vedAH/atharva/shaunakam/rUDha-saMhitA/vishvAsa-prastutiH/",
    sarva_url_prefix: "/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/",
    pada_summary: "पदपाठः",
};

pub const AVP_MULAM_SPEC: CorpusMulamSpec = CorpusMulamSpec {
    name: "AV-P",
    shakha_label: "पैप्पलादम्",
    mula_dir: "/home/vvasuki/gitland/vishvAsa/vedAH/static/atharva/paippalAdam/saMhitA/mUlam",
    sarva_dir: "/home/vvasuki/gitland/vishvAsa/vedAH/static/atharva/paippalAdam/saMhitA/sarvASh_TIkAH",
    mula_url_prefix: "/vedAH/atharva/paippalAdam/saMhitA/mUlam/",
    vp_url_prefix: "/vedAH/atharva/paippalAdam/saMhitA/vishvAsa-prastutiH/",
    sarva_url_prefix: "/vedAH/atharva/paippalAdam/saMhitA/sarvASh_TIkAH/",
    pada_summary: "पद-पाठः (यान्त्रिकः)",
};

pub const DEFAULT_CALLER_ROOTS: &[&str] = &[
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH/static",
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static",
    "/home/vvasuki/gitland/vishvAsa/devaH/content",
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_sAma/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_sAma/static",
];

pub fn extract_mula_blocks(mula_text: &str, shakha_label: &str) -> Vec<(String, String)> {
    let (_, body) = split_frontmatter_verbatim(mula_text);
    let top_details = parse_top_level_details(&body, false).unwrap_or_default();
    let map = CharMap::new(&body);
    let mut bare_parts = Vec::new();
    let mut cursor = 0usize;
    let mut main_blocks = Vec::new();
    let mut vh_blocks = Vec::new();
    let mut variant_blocks = Vec::new();

    for (s_pos, e_pos, ttl, inner) in top_details {
        if s_pos > cursor {
            let frag = slice_chars(&body, &map, cursor, s_pos).trim().to_string();
            if !frag.is_empty() {
                bare_parts.push(frag);
            }
        }
        cursor = e_pos;
        let title = ttl.trim();
        let inner_clean = inner.trim().to_string();
        if inner_clean.is_empty() {
            continue;
        }
        if title == "मूलम् (VS)" {
            main_blocks.push((format!("मूलम् - {shakha_label}"), inner_clean));
        } else if title == "मूलम् (VH)" {
            vh_blocks.push((format!("मूलम् - {shakha_label} (VH)"), inner_clean));
        } else {
            variant_blocks.push((title.to_string(), inner_clean));
        }
    }
    if cursor < map.char_len() {
        let tail = slice_chars(&body, &map, cursor, map.char_len()).trim().to_string();
        if !tail.is_empty() {
            bare_parts.push(tail);
        }
    }
    if !bare_parts.is_empty() {
        main_blocks.insert(0, (format!("मूलम् - {shakha_label}"), bare_parts.join("\n\n")));
    }
    main_blocks.extend(vh_blocks);
    main_blocks.extend(variant_blocks);
    main_blocks
}

fn normalize_existing_summary(summary: &str, is_rv: bool) -> String {
    if !is_rv {
        return summary.to_string();
    }
    if matches!(
        summary,
        "मूलम्" | "तैत्तिरीयम् मूलम्" | "मूलम् तैत्तिरीयम्" | "तैत्तिरीयं मूलम्" | "तैत्तिरीयम् - मूलम्"
    ) {
        return "मूलम् - तैत्तिरीयम्".to_string();
    }
    if matches!(summary, "पद-पाठः-तैत्तिरीयः" | "पद-पाठः- तैत्तिरीयः") {
        return "पदपाठः - तैत्तिरीयः".to_string();
    }
    summary.to_string()
}

pub fn merge_mula_into_sarva_text(
    sarva_text: &str,
    mula_blocks: &[(String, String)],
    spec: &CorpusMulamSpec,
) -> String {
    let (fm, body) = split_frontmatter_verbatim(sarva_text);
    let incs = seeker::parse_js_includes(&body, false, None, None, false, true).unwrap_or_default();
    let map = CharMap::new(&body);
    let mut chunks: Vec<(bool, String, String)> = Vec::new();
    let mut cur = 0usize;
    for blk in incs {
        if blk.start > cur {
            let seg = slice_chars(&body, &map, cur, blk.start);
            for (_, _, t, i) in parse_top_level_details(&seg, false).unwrap_or_default() {
                chunks.push((true, t.trim().to_string(), i.trim().to_string()));
            }
        }
        chunks.push((false, String::new(), blk.raw));
        cur = blk.end;
    }
    if cur < map.char_len() {
        let seg = slice_chars(&body, &map, cur, map.char_len());
        for (_, _, t, i) in parse_top_level_details(&seg, false).unwrap_or_default() {
            chunks.push((true, t.trim().to_string(), i.trim().to_string()));
        }
    }

    let main_prefix = format!("मूलम् - {}", spec.shakha_label);
    let main_paren = format!("{main_prefix} (");
    let is_rv = spec.name == "RV";
    let primary: Vec<(String, String)> = mula_blocks
        .iter()
        .filter(|(t, _)| t == &main_prefix || t.starts_with(&main_paren))
        .cloned()
        .collect();
    let extras: Vec<(String, String)> = mula_blocks
        .iter()
        .filter(|(t, _)| t != &main_prefix && !t.starts_with(&main_paren))
        .cloned()
        .collect();

    let mut cleaned_chunks: Vec<(bool, String, String)> = Vec::new();
    let mut existing_extra_norms: HashMap<String, HashSet<String>> = HashMap::new();
    for (is_det, ttl, inner) in chunks {
        if is_det {
            let norm_ttl = normalize_existing_summary(&ttl, is_rv);
            if norm_ttl == main_prefix || norm_ttl.starts_with(&main_paren) {
                continue;
            }
            let nk = normalize_phonetic(&inner, true, true);
            let nkey = if nk.is_empty() { inner.clone() } else { nk };
            existing_extra_norms
                .entry(norm_ttl.clone())
                .or_default()
                .insert(nkey);
            let blk = format_details_block(&norm_ttl, &inner, false);
            cleaned_chunks.push((true, norm_ttl, blk));
        } else {
            cleaned_chunks.push((false, String::new(), inner.trim().to_string()));
        }
    }

    let mut extra_to_add = Vec::new();
    for (ttl, bdy) in extras {
        let nk = normalize_phonetic(&bdy, true, true);
        let nkey = if nk.is_empty() { bdy.clone() } else { nk };
        let set = existing_extra_norms.entry(ttl.clone()).or_default();
        if set.insert(nkey) {
            let blk = format_details_block(&ttl, &bdy, false);
            extra_to_add.push((true, ttl, blk));
        }
    }

    let rendered_primary: Vec<(bool, String, String)> = primary
        .into_iter()
        .map(|(t, b)| {
            let blk = format_details_block(&t, &b, false);
            (true, t, blk)
        })
        .collect();

    let mut insert_idx: Option<usize> = cleaned_chunks
        .iter()
        .position(|(d, t, _)| *d && t == spec.pada_summary);
    if insert_idx.is_none() {
        for anchor in [
            "Vedaweb annotation",
            "Thomson & Solcum",
            "Griffith",
            "Whitney",
            "अधिमन्त्रम् - sa",
        ] {
            if let Some(pos) = cleaned_chunks.iter().position(|(d, t, _)| *d && t == anchor) {
                insert_idx = Some(pos + 1);
                break;
            }
        }
    }
    let idx = insert_idx.unwrap_or(0);
    let mut ordered = Vec::with_capacity(cleaned_chunks.len() + rendered_primary.len() + extra_to_add.len());
    ordered.extend_from_slice(&cleaned_chunks[..idx]);
    let after_primary = idx + rendered_primary.len();
    ordered.extend(rendered_primary);
    ordered.extend_from_slice(&cleaned_chunks[idx..]);
    if !extra_to_add.is_empty() {
        let mut after_pada = after_primary;
        if after_pada < ordered.len() && ordered[after_pada].0 && ordered[after_pada].1 == spec.pada_summary {
            after_pada += 1;
        }
        let tail = ordered.split_off(after_pada);
        ordered.extend(extra_to_add);
        ordered.extend(tail);
    }

    let new_body = ordered
        .into_iter()
        .map(|(_, _, blk)| blk)
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_string();
    if fm.is_empty() {
        format!("{new_body}\n")
    } else {
        format!("{}\n\n{new_body}\n", fm.trim_end())
    }
}

pub fn rewrite_mula_callers_in_text(text: &str, spec: &CorpusMulamSpec) -> (String, usize) {
    if !text.contains(spec.mula_url_prefix) {
        return (text.to_string(), 0);
    }
    let divs = transformer::find_js_include_divs(text, false).unwrap_or_default();
    let map = CharMap::new(text);
    let re_url = Regex::new(r#"url=(["'])([^"']+)\1"#).unwrap();
    let re_nl = Regex::new(r#"(?i)newlevelforh1=(["'])([^"']+)\1"#).unwrap();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let chars: Vec<char> = text.chars().collect();

    for d in divs {
        let block = slice_chars(text, &map, d.start, d.end);
        let Some(cap) = re_url.captures(&block) else {
            continue;
        };
        let url = &cap[2];
        let Some(rel) = url.strip_prefix(spec.mula_url_prefix) else {
            continue;
        };
        let sarva_url = format!("{}{rel}", spec.sarva_url_prefix);
        let vp_url = format!("{}{rel}", spec.vp_url_prefix);

        if text.contains(&sarva_url) {
            let mut e_del = d.end;
            while e_del < chars.len() && matches!(chars[e_del], ' ' | '\t') {
                e_del += 1;
            }
            if e_del < chars.len() && chars[e_del] == '\n' {
                e_del += 1;
            }
            edits.push((d.start, e_del, String::new()));
            continue;
        }
        let open_end = block.find('>').unwrap_or(block.len());
        let open_tag = &block[..open_end + 1];
        let low = open_tag.to_lowercase();
        if low.contains("includetitle=\"false\"") || low.contains("includetitle='false'") {
            let m2 = cap.get(2).unwrap();
            let new_block = format!("{}{vp_url}{}", &block[..m2.start()], &block[m2.end()..]);
            edits.push((d.start, d.end, new_block));
        } else {
            let nl_attr = re_nl
                .captures(open_tag)
                .map(|c| format!(" newLevelForH1=\"{}\"", &c[2]))
                .unwrap_or_default();
            edits.push((
                d.start,
                d.end,
                format!("<div class=\"js_include collapsed\" title=\"सर्वाष् टीकाः\" url=\"{sarva_url}\"{nl_attr}> </div>"),
            ));
        }
    }
    if edits.is_empty() {
        return (text.to_string(), 0);
    }
    let cnt = edits.len();
    let mut out_chars = chars;
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    for (s, e, rep) in edits {
        out_chars.splice(s..e, rep.chars());
    }
    let out: String = out_chars.into_iter().collect();
    let out = Regex::new(r"\n{3,}").unwrap().replace_all(&out, "\n\n").into_owned();
    (out, cnt)
}

pub fn consolidate_corpus_mula(
    spec: &CorpusMulamSpec,
    caller_roots: &[PathBuf],
    hugo_base_dir: &str,
    dry_run: bool,
    delete_mula_dir: bool,
) -> Result<(usize, usize, usize), String> {
    let mula_dir = Path::new(spec.mula_dir);
    let sarva_dir = Path::new(spec.sarva_dir);
    let mut sarva_updated = 0usize;
    if mula_dir.is_dir() {
        for ent in WalkDir::new(mula_dir).into_iter().filter_map(|e| e.ok()) {
            let fp = ent.path();
            let fn_s = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !ent.file_type().is_file() || !fn_s.ends_with(".md") || matches!(fn_s, "_index.md" | "file_list.md") {
                continue;
            }
            let rel = fp.strip_prefix(mula_dir).map_err(|e| e.to_string())?;
            let sarva_fp = sarva_dir.join(rel);
            if !sarva_fp.is_file() {
                return Err(format!("Missing matching sarvASh_TIkAH file: {}", sarva_fp.display()));
            }
            let mula_blocks = extract_mula_blocks(&fs::read_to_string(fp).map_err(|e| e.to_string())?, spec.shakha_label);
            let old_s = fs::read_to_string(&sarva_fp).map_err(|e| e.to_string())?;
            let new_s = merge_mula_into_sarva_text(&old_s, &mula_blocks, spec);
            if !seeker::has_balanced_tags(&new_s, false, false) {
                return Err(format!("Tag imbalance after merging {}", sarva_fp.display()));
            }
            if new_s != old_s {
                if !dry_run {
                    fs::write(&sarva_fp, new_s).map_err(|e| e.to_string())?;
                }
                sarva_updated += 1;
            }
        }
    }

    let mut callers_rewritten = 0usize;
    let mut changed_paths: Vec<String> = Vec::new();
    let url_pat = format!(
        "(?:{}|{})",
        regex::escape(spec.sarva_url_prefix),
        regex::escape(spec.vp_url_prefix)
    );
    let flt = transformer::UrlFilter::Pattern(&url_pat);

    for root in caller_roots {
        if !root.exists() {
            continue;
        }
        let mut md_files: BTreeSet<PathBuf> = BTreeSet::new();
        for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
            if ent.file_type().is_file()
                && ent.path().extension().and_then(|s| s.to_str()) == Some("md")
                && !ent.path().starts_with(mula_dir)
            {
                md_files.insert(ent.into_path());
            }
        }
        for fp in md_files {
            let mut txt = fs::read_to_string(&fp).unwrap_or_default();
            let mut touched = false;
            if txt.contains(spec.mula_url_prefix) {
                let (rw, n_rw) = rewrite_mula_callers_in_text(&txt, spec);
                if n_rw > 0 {
                    txt = rw;
                    callers_rewritten += 1;
                    touched = true;
                }
            }
            if txt.contains(spec.sarva_url_prefix) || (touched && txt.contains(spec.vp_url_prefix)) {
                let (pref, n_pf) = transformer::surgical_prefill_content(
                    &txt,
                    &fp.to_string_lossy(),
                    Some(&flt),
                    hugo_base_dir,
                    true,
                    false,
                    true,
                )
                .map_err(|e| e.to_string())?;
                if n_pf > 0 {
                    txt = pref;
                    touched = true;
                }
            }
            if touched {
                if !seeker::has_balanced_tags(&txt, false, false) {
                    return Err(format!("Tag imbalance in caller {}", fp.display()));
                }
                changed_paths.push(fp.to_string_lossy().into_owned());
                if !dry_run {
                    fs::write(&fp, txt).map_err(|e| e.to_string())?;
                }
            }
        }
    }

    let mut trans_cnt = 0usize;
    if !changed_paths.is_empty() && !dry_run {
        let r_strs: Vec<String> = caller_roots.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let touched = transformer::surgical_prefill_transitive(
            &r_strs,
            &changed_paths,
            hugo_base_dir,
            &[],
            false,
            true,
            true,
            6,
            false,
        )
        .map_err(|e| e.to_string())?;
        trans_cnt = touched.len();
    }

    if delete_mula_dir && !dry_run && mula_dir.is_dir() {
        let _ = fs::remove_dir_all(mula_dir);
    }
    Ok((sarva_updated, callers_rewritten, trans_cnt))
}
