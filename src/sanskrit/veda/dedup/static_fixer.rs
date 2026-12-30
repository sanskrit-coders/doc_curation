//! Fix Latin-titled or accent-split static mantra filenames and inline single-caller Vedic static files
//! ported from `doc_curation_projects/veda/dedup/static_fixer.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{parse_top_level_details, slice_chars};
use md_curation::content_processor::include::{seeker, transformer};
use md_curation::content_processor::section_helper;
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::accent::reconciler::{format_suggested_vp_summary, parse_padapatha_header};
use crate::sanskrit::accent::us_converter::split_frontmatter_verbatim;
use crate::sanskrit::veda::block_parser::{format_details_block, format_vp_summary_with_kind};
use crate::sanskrit::veda::dedup::commentary_merger::qualify_cross_corpus_sarva_tika;

fn re_veda_unit_subtree() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:^|/)(Rk|yajuH|brAhmaNam)/(vishvAsa-prastutiH|sarvASh_TIkAH|sarva-prastutiH)/")
            .unwrap()
    })
}
fn re_md_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\]\(([^)\s]+)\)").unwrap())
}
fn re_title_line() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^title\s*[:=]\s*(.+?)\s*$").unwrap())
}
fn re_sug_in_text() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^|\]]+\|[^\]]+\]\]").unwrap())
}

pub fn parse_frontmatter_title(fm: &str) -> String {
    let stripped = fm.trim();
    if stripped.starts_with("+++") && stripped.ends_with("+++") && stripped.len() >= 6 {
        let inner = stripped[3..stripped.len() - 3].trim();
        if let Ok(val) = toml::from_str::<toml::Value>(inner) {
            if let Some(t) = val.get("title").and_then(|v| v.as_str()) {
                return t.trim().to_string();
            }
        }
    }
    if let Some(cap) = re_title_line().captures(fm) {
        let mut raw_val = cap[1].trim().to_string();
        if raw_val.len() >= 2
            && ((raw_val.starts_with('"') && raw_val.ends_with('"'))
                || (raw_val.starts_with('\'') && raw_val.ends_with('\'')))
        {
            raw_val = raw_val[1..raw_val.len() - 1].to_string();
        }
        return raw_val.trim().to_string();
    }
    String::new()
}

fn unit_dir_to_kind(dir_name: &str) -> Option<&'static str> {
    match dir_name {
        "Rk" => Some("rk"),
        "yajuH" => Some("yajuh"),
        "brAhmaNam" => Some("brahmana"),
        _ => None,
    }
}

fn collect_vishvasa_scan_roots(all_vishvasa_root: &Path, static_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    if all_vishvasa_root.is_dir() {
        if let Ok(rd) = fs::read_dir(all_vishvasa_root) {
            for ent in rd.flatten() {
                let p = ent.path();
                let name = ent.file_name().to_string_lossy().into_owned();
                if !p.is_dir() || name.starts_with('.') {
                    continue;
                }
                for sub in ["content", "static"] {
                    let cand = p.join(sub);
                    if cand.is_dir() {
                        roots.insert(fs::canonicalize(&cand).unwrap_or(cand));
                    }
                }
            }
        }
    }
    for sr in static_roots {
        if sr.exists() {
            roots.insert(fs::canonicalize(sr).unwrap_or_else(|_| sr.clone()));
        }
        if let Some(parent) = sr.parent() {
            let cand_c = parent.join("content");
            if cand_c.is_dir() {
                roots.insert(fs::canonicalize(&cand_c).unwrap_or(cand_c));
            }
        }
    }
    roots.into_iter().collect()
}

fn resolve_ref_target(
    raw_url: &str,
    caller_fp: &Path,
    hugo_base_dir: &str,
    url_to_target: Option<&HashMap<String, PathBuf>>,
) -> Option<PathBuf> {
    let clean_u = raw_url
        .split('#')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .trim();
    if clean_u.is_empty()
        || clean_u.starts_with("http://")
        || clean_u.starts_with("https://")
        || clean_u.starts_with("mailto:")
    {
        return None;
    }
    if let (Some(map), true) = (url_to_target, clean_u.starts_with('/')) {
        if let Some(d) = map.get(clean_u) {
            return Some(d.clone());
        }
        let parts: Vec<&str> = clean_u.split('/').filter(|s| !s.is_empty()).collect();
        let norm_u = format!("/{}", parts.join("/"));
        return map.get(&norm_u).cloned();
    }
    let caller_str = caller_fp.to_string_lossy();
    if let Some(res) = seeker::resolve_include_file_path(clean_u, hugo_base_dir, Some(&caller_str)) {
        let p = PathBuf::from(res);
        if p.is_file() {
            return Some(fs::canonicalize(&p).unwrap_or(p));
        }
    }
    if !clean_u.starts_with('/') {
        if let Some(parent) = caller_fp.parent() {
            let rel_p = parent.join(clean_u);
            if rel_p.is_file() {
                return Some(fs::canonicalize(&rel_p).unwrap_or(rel_p));
            }
        }
    }
    None
}

fn extract_forwarding_include_url(file_text: &str) -> Option<String> {
    let (_, body) = split_frontmatter_verbatim(file_text);
    let stripped = body.trim();
    if stripped.is_empty() || !stripped.contains("js_include") {
        return None;
    }
    let blocks = seeker::parse_js_includes(stripped, true, None, None, false, true).ok()?;
    let char_len = stripped.chars().count();
    if blocks.len() == 1 && blocks[0].start == 0 && blocks[0].end == char_len && !blocks[0].url.is_empty() {
        Some(blocks[0].url.clone())
    } else {
        None
    }
}

fn find_companion_vyat_counts(
    caller_text: &str,
    after_pos: usize,
    caller_fp: &Path,
    vp_static_fp: &Path,
    hugo_base_dir: &str,
) -> Option<(i32, i32)> {
    let map = CharMap::new(caller_text);
    let tail = slice_chars(caller_text, &map, after_pos, map.char_len());
    let mut bound = tail.chars().count();
    if let Ok(hs) = section_helper::find_headings(&tail, 2, 6, false, true, true, false, true) {
        if let Some(h) = hs.first() {
            bound = bound.min(h.start);
        }
    }
    if let Ok(vps) = seeker::parse_js_includes(&tail, false, Some(r"/vishvAsa-prastutiH/"), None, false, true) {
        if let Some(v) = vps.first() {
            bound = bound.min(v.start);
        }
    }
    if let Ok(dets) = md_curation::content_processor::details::common::parse_details(
        &tail,
        Some(r"विश्वास-प्रस्तुतिः.*"),
        false,
        false,
        false,
        true,
    ) {
        if let Some(d) = dets.first() {
            bound = bound.min(d.start);
        }
    }
    let tmap = CharMap::new(&tail);
    let cluster_tail = slice_chars(&tail, &tmap, 0, bound);

    let mut candidate_texts = Vec::new();
    for (_, _, ttl, body) in parse_top_level_details(&cluster_tail, false).unwrap_or_default() {
        if ttl.trim() == "सर्वाष् टीकाः" {
            candidate_texts.push(body);
        }
    }
    if let Ok(incs) = seeker::parse_js_includes(&cluster_tail, true, Some(r"/sarvASh_TIkAH/"), None, true, true) {
        for blk in incs {
            if let Some(sp) = resolve_ref_target(&blk.url, caller_fp, hugo_base_dir, None) {
                if let Ok(txt) = fs::read_to_string(&sp) {
                    candidate_texts.push(txt);
                }
            }
        }
    }
    let sib_s = vp_static_fp
        .to_string_lossy()
        .replacen("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/", 1);
    let sib_p = PathBuf::from(sib_s);
    if sib_p != vp_static_fp && sib_p.is_file() {
        if let Ok(txt) = fs::read_to_string(&sib_p) {
            candidate_texts.push(txt);
        }
    }

    for cand in candidate_texts {
        let mut best: Option<(i32, i32)> = None;
        for (_, _, ttl, _) in parse_top_level_details(&cand, false).unwrap_or_default() {
            let s = ttl.trim();
            if !s.starts_with("पद-पाठः (यान्त्रिकः") {
                continue;
            }
            let (qual, n_v, p_opt) = parse_padapatha_header(s);
            if let (true, Some(pt)) = (n_v > 0, p_opt) {
                if qual.is_none() {
                    return Some((n_v, pt));
                }
                if best.is_none() {
                    best = Some((n_v, pt));
                }
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

fn normalize_inlined_sarva_tika(rep_html: &str) -> String {
    let rep = rep_html.replace("\r\n", "\n").trim().to_string();
    let dets = parse_top_level_details(&rep, false).unwrap_or_default();
    if dets.len() != 1 || dets[0].2.trim() != "सर्वाष् टीकाः" {
        return rep;
    }
    let mut inner = dets[0].3.trim().to_string();
    let inner_dets = parse_top_level_details(&inner, false).unwrap_or_default();
    if inner_dets.is_empty() {
        if !inner.is_empty() {
            inner = format_details_block("मूलम्", &inner, false);
        }
    } else if inner_dets[0].0 > 0 {
        let map = CharMap::new(&inner);
        let lead = slice_chars(&inner, &map, 0, inner_dets[0].0).trim().to_string();
        if !lead.is_empty() {
            let rest = slice_chars(&inner, &map, inner_dets[0].0, map.char_len())
                .trim_start()
                .to_string();
            inner = format!("{}\n\n{rest}", format_details_block("मूलम्", &lead, false));
        }
    }
    let sep = if inner.starts_with("<details") { "\n" } else { "\n\n" };
    format!("<details><summary>सर्वाष् टीकाः</summary>{sep}{inner}\n</details>")
}

fn normalize_inlined_sarva_prastuti(rep_html: &str, unit_kind: &str) -> String {
    let rep = rep_html.replace("\r\n", "\n").trim().to_string();
    let map = CharMap::new(&rep);
    let mut out = String::new();
    let mut cursor = 0usize;
    for (s_pos, e_pos, ttl, body) in parse_top_level_details(&rep, false).unwrap_or_default() {
        if s_pos > cursor {
            out.push_str(&slice_chars(&rep, &map, cursor, s_pos));
        }
        let ttl_s = ttl.trim();
        if ttl_s.starts_with("विश्वास-प्रस्तुतिः") {
            let new_sum = format_vp_summary_with_kind(ttl_s, unit_kind);
            out.push_str(&format_details_block(&new_sum, &body, true));
        } else if ttl_s == "सर्वाष् टीकाः" {
            out.push_str(&normalize_inlined_sarva_tika(&slice_chars(&rep, &map, s_pos, e_pos)));
        } else {
            out.push_str(&slice_chars(&rep, &map, s_pos, e_pos));
        }
        cursor = e_pos;
    }
    if cursor < map.char_len() {
        out.push_str(&slice_chars(&rep, &map, cursor, map.char_len()));
    }
    out.trim().to_string()
}

fn unlink_and_prune_empty_dirs(fp: &Path, stop_root: &Path) {
    if fp.is_file() {
        let _ = fs::remove_file(fp);
    }
    let stop_res = fs::canonicalize(stop_root).unwrap_or_else(|_| stop_root.to_path_buf());
    let mut cur = fp.parent().map(Path::to_path_buf);
    while let Some(c) = cur {
        let c_res = fs::canonicalize(&c).unwrap_or_else(|_| c.clone());
        if c_res == stop_res || !c_res.starts_with(&stop_res) {
            break;
        }
        let name = c.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if matches!(
            name,
            "vishvAsa-prastutiH" | "sarvASh_TIkAH" | "sarva-prastutiH" | "Rk" | "yajuH" | "brAhmaNam"
        ) {
            break;
        }
        if fs::remove_dir(&c).is_err() {
            break;
        }
        cur = c.parent().map(Path::to_path_buf);
    }
}

fn render_single_inlined_div(
    static_fp: &Path,
    caller_fp: &Path,
    caller_text: &str,
    blk: &seeker::JsIncludeBlock,
    subtree: &str,
    unit_kind: &str,
    hugo_base_dir: &str,
) -> Result<String, String> {
    let map = CharMap::new(caller_text);
    let snippet = slice_chars(caller_text, &map, blk.start, blk.end);
    let caller_str = caller_fp.to_string_lossy();

    if subtree == "vishvAsa-prastutiH" {
        let attrs = seeker::parse_open_tag_attrs(&blk.open_tag);
        let mut old_sum = seeker::get_tag_attr(&attrs, "title")
            .unwrap_or_default()
            .trim()
            .to_string();
        let body_str = slice_chars(caller_text, &map, blk.body_start(), blk.body_end());
        let prefill_dets = parse_top_level_details(body_str.trim(), false).unwrap_or_default();
        if let Some((_, _, pt, _)) = prefill_dets.first() {
            if pt.trim().starts_with("विश्वास-प्रस्तुतिः") {
                let pref_sum = Regex::new(r"\s*(?:\.\.\.|…)\{Loading\}(?:\.\.\.|…)\s*$")
                    .unwrap()
                    .replace(pt.trim(), "")
                    .trim()
                    .to_string();
                if pref_sum.contains('(') && !old_sum.contains('(') {
                    old_sum = pref_sum;
                }
            }
        }
        let mut base_vp_sum = if old_sum.starts_with("विश्वास-प्रस्तुतिः") {
            old_sum
        } else {
            "विश्वास-प्रस्तुतिः".to_string()
        };
        let (deinc, _) = transformer::deinclude_content(
            &snippet,
            &caller_str,
            None,
            true,
            &transformer::DeincludeTitle::Fixed("__VP_PLACEHOLDER__"),
            false,
            hugo_base_dir,
            false,
        )
        .map_err(|e| e.to_string())?;
        let deinc = deinc.replace("\r\n", "\n").trim().to_string();
        if re_sug_in_text().is_match(&deinc)
            && !Regex::new(r"\(\d+/\d+\s*व्यत्यस्त-स्वराः\)")
                .unwrap()
                .is_match(&base_vp_sum)
        {
            if let Some((nv, pt)) =
                find_companion_vyat_counts(caller_text, blk.end, caller_fp, static_fp, hugo_base_dir)
            {
                base_vp_sum = format_suggested_vp_summary(&base_vp_sum, nv, pt);
            }
        }
        let final_sum = format_vp_summary_with_kind(&base_vp_sum, unit_kind);
        return Ok(deinc.replacen(
            "<summary>__VP_PLACEHOLDER__</summary>",
            &format!("<summary>{final_sum}</summary>"),
            1,
        ));
    }

    if subtree == "sarvASh_TIkAH" {
        let (deinc, _) = transformer::deinclude_content(
            &snippet,
            &caller_str,
            None,
            true,
            &transformer::DeincludeTitle::Fixed("सर्वाष् टीकाः"),
            true,
            hugo_base_dir,
            false,
        )
        .map_err(|e| e.to_string())?;
        let mut normalized = normalize_inlined_sarva_tika(&deinc);
        if !blk.url.is_empty() {
            normalized = qualify_cross_corpus_sarva_tika(&normalized, &blk.url, caller_fp);
        }
        return Ok(normalized);
    }

    let (deinc, _) = transformer::deinclude_content(
        &snippet,
        &caller_str,
        None,
        true,
        &transformer::DeincludeTitle::Fixed(""),
        true,
        hugo_base_dir,
        false,
    )
    .map_err(|e| e.to_string())?;
    Ok(normalize_inlined_sarva_prastuti(&deinc, unit_kind))
}

#[derive(Debug, Clone, Default)]
pub struct InlineStaticReport {
    pub scanned_targets: usize,
    pub forwarded: usize,
    pub inlined: usize,
    pub pruned_zero_caller: usize,
    pub updated_callers: Vec<String>,
    pub deleted_files: Vec<String>,
}

pub fn inline_single_caller_veda_static(
    static_roots: &[PathBuf],
    all_vishvasa_root: Option<&Path>,
    include_sutra: bool,
    prune_zero_caller: bool,
    hugo_base_dir: &str,
    dry_run: bool,
) -> Result<InlineStaticReport, String> {
    let hugo_base = fs::canonicalize(hugo_base_dir).unwrap_or_else(|_| PathBuf::from(hugo_base_dir));
    let scan_base = all_vishvasa_root
        .map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()))
        .unwrap_or_else(|| hugo_base.clone());
    let hugo_base_str = hugo_base.to_string_lossy().into_owned();

    let mut targets: BTreeMap<PathBuf, (PathBuf, String, String, String)> = BTreeMap::new();
    let mut url_to_target: HashMap<String, PathBuf> = HashMap::new();

    for sr in static_roots {
        if !sr.exists() {
            continue;
        }
        let sr_res = fs::canonicalize(sr).unwrap_or_else(|_| sr.clone());
        let rname = sr_res
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        for ent in WalkDir::new(&sr_res).into_iter().filter_map(|e| e.ok()) {
            let fp = ent.path();
            let fname = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !ent.file_type().is_file()
                || !fname.ends_with(".md")
                || matches!(fname, "_index.md" | "file_list.md")
            {
                continue;
            }
            let rel = fp
                .strip_prefix(&sr_res)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let rel_slash = format!("/{rel}");
            if !include_sutra && (rel_slash.contains("/sUtram/") || rel.starts_with("sUtram/")) {
                continue;
            }
            let Some(cap) = re_veda_unit_subtree().captures(&rel_slash) else {
                continue;
            };
            let Some(unit_kind) = unit_dir_to_kind(&cap[1]) else {
                continue;
            };
            let subtree = cap[2].to_string();
            let fp_res = fs::canonicalize(fp).unwrap_or_else(|_| fp.to_path_buf());
            url_to_target.insert(format!("/{rname}/{rel}"), fp_res.clone());
            targets.insert(fp_res, (sr_res.clone(), rel, unit_kind.to_string(), subtree));
        }
    }

    let scan_roots = collect_vishvasa_scan_roots(&scan_base, static_roots);
    let target_set: HashSet<PathBuf> = targets.keys().cloned().collect();
    let mut include_refs: HashMap<PathBuf, Vec<(PathBuf, String, String)>> = HashMap::new();
    let mut link_refs: HashMap<PathBuf, HashSet<PathBuf>> = HashMap::new();

    for root in &scan_roots {
        if !root.is_dir() {
            continue;
        }
        for ent in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| e.file_name().to_str() != Some(".git"))
            .filter_map(|e| e.ok())
        {
            if !ent.file_type().is_file()
                || ent.path().extension().and_then(|s| s.to_str()) != Some("md")
            {
                continue;
            }
            let fp = ent.path();
            let Ok(txt) = fs::read_to_string(fp) else {
                continue;
            };
            let fp_res = fs::canonicalize(fp).unwrap_or_else(|_| fp.to_path_buf());
            if txt.contains("js_include") {
                for blk in seeker::parse_js_includes(&txt, true, None, None, true, true).unwrap_or_default() {
                    if let Some(tgt) = resolve_ref_target(&blk.url, fp, &hugo_base_str, Some(&url_to_target)) {
                        if target_set.contains(&tgt) {
                            include_refs
                                .entry(tgt)
                                .or_default()
                                .push((fp_res.clone(), blk.url, blk.open_tag));
                        }
                    }
                }
            }
            if txt.contains("](") {
                for cap in re_md_link().captures_iter(&txt) {
                    if let Some(tgt) = resolve_ref_target(&cap[1], fp, &hugo_base_str, Some(&url_to_target)) {
                        if target_set.contains(&tgt) {
                            link_refs.entry(tgt).or_default().insert(fp_res.clone());
                        }
                    }
                }
            }
        }
    }

    let mut report = InlineStaticReport {
        scanned_targets: targets.len(),
        ..Default::default()
    };
    let mut updated_callers_set: BTreeSet<String> = BTreeSet::new();

    // Phase 1: unwrap forwarding single-caller wrappers.
    let initial_keys: Vec<PathBuf> = targets.keys().cloned().collect();
    for fp in initial_keys {
        if !targets.contains_key(&fp) || link_refs.get(&fp).map(|s| !s.is_empty()).unwrap_or(false) {
            continue;
        }
        let Some(refs) = include_refs.get(&fp) else {
            continue;
        };
        if refs.len() != 1 || targets[&fp].3 != "vishvAsa-prastutiH" {
            continue;
        }
        let Ok(raw_fp) = fs::read_to_string(&fp) else {
            continue;
        };
        let Some(fwd_url) = extract_forwarding_include_url(&raw_fp) else {
            continue;
        };
        let (caller_fp, raw_url, _) = refs[0].clone();
        let caller_text = fs::read_to_string(&caller_fp).map_err(|e| e.to_string())?;
        let url_rx = Regex::new(&format!(r#"url=(["']){}\1"#, regex::escape(&raw_url))).unwrap();
        let mut new_text = url_rx
            .replace(&caller_text, format!("url=\"{fwd_url}\""))
            .into_owned();
        if new_text == caller_text || !seeker::has_balanced_tags(&new_text, false, false) {
            continue;
        }
        if !dry_run {
            if let Ok((pref, n)) = transformer::surgical_prefill_content(
                &new_text,
                &caller_fp.to_string_lossy(),
                None,
                &hugo_base_str,
                true,
                false,
                true,
            ) {
                if n > 0 && seeker::has_balanced_tags(&pref, false, false) {
                    new_text = pref;
                }
            }
            fs::write(&caller_fp, new_text).map_err(|e| e.to_string())?;
            unlink_and_prune_empty_dirs(&fp, &targets[&fp].0);
        }
        if let Some(fwd_tgt) = resolve_ref_target(&fwd_url, &caller_fp, &hugo_base_str, Some(&url_to_target)) {
            let e = include_refs.entry(fwd_tgt).or_default();
            e.retain(|r| r.0 != fp);
            e.push((caller_fp.clone(), fwd_url, String::new()));
        }
        include_refs.remove(&fp);
        targets.remove(&fp);
        report.forwarded += 1;
        updated_callers_set.insert(caller_fp.to_string_lossy().into_owned());
        report.deleted_files.push(fp.to_string_lossy().into_owned());
    }

    // Phase 2 & 3: batch-inline 1-caller targets per caller and prune 0-caller static files.
    let mut changed_pass = true;
    while changed_pass {
        changed_pass = false;
        let mut batch_by_caller: BTreeMap<PathBuf, HashMap<String, (PathBuf, String, String)>> =
            BTreeMap::new();
        let keys: Vec<PathBuf> = targets.keys().cloned().collect();
        for fp in keys {
            if link_refs.get(&fp).map(|s| !s.is_empty()).unwrap_or(false) {
                continue;
            }
            let refs_len = include_refs.get(&fp).map(|v| v.len()).unwrap_or(0);
            let (stop_root, _, unit_kind, subtree) = targets[&fp].clone();
            if refs_len == 0 {
                if prune_zero_caller {
                    if let Ok(raw) = fs::read_to_string(&fp) {
                        for blk in seeker::parse_js_includes(&raw, true, None, None, true, true).unwrap_or_default() {
                            if let Some(ntgt) =
                                resolve_ref_target(&blk.url, &fp, &hugo_base_str, Some(&url_to_target))
                            {
                                if let Some(v) = include_refs.get_mut(&ntgt) {
                                    v.retain(|r| r.0 != fp);
                                }
                            }
                        }
                    }
                    if !dry_run && fp.is_file() {
                        unlink_and_prune_empty_dirs(&fp, &stop_root);
                    }
                    targets.remove(&fp);
                    report.pruned_zero_caller += 1;
                    report.deleted_files.push(fp.to_string_lossy().into_owned());
                    changed_pass = true;
                }
                continue;
            }
            if refs_len == 1 {
                let (caller_fp, raw_url, _) = include_refs[&fp][0].clone();
                batch_by_caller
                    .entry(caller_fp)
                    .or_default()
                    .insert(raw_url, (fp, subtree, unit_kind));
            }
        }

        for (caller_fp, url_map) in batch_by_caller {
            if !caller_fp.is_file() {
                continue;
            }
            let caller_text = fs::read_to_string(&caller_fp).map_err(|e| e.to_string())?;
            let mut seen_urls: HashMap<String, Vec<seeker::JsIncludeBlock>> = HashMap::new();
            for blk in seeker::parse_js_includes(&caller_text, true, None, None, true, true).unwrap_or_default() {
                if url_map.contains_key(&blk.url) {
                    seen_urls.entry(blk.url.clone()).or_default().push(blk);
                }
            }
            let mut edits: Vec<(usize, usize, String, PathBuf)> = Vec::new();
            for (raw_url, d_list) in seen_urls {
                if d_list.len() != 1 {
                    continue;
                }
                let (fp, subtree, unit_kind) = &url_map[&raw_url];
                let rep = render_single_inlined_div(
                    fp,
                    &caller_fp,
                    &caller_text,
                    &d_list[0],
                    subtree,
                    unit_kind,
                    &hugo_base_str,
                )?;
                edits.push((d_list[0].start, d_list[0].end, rep, fp.clone()));
            }
            if edits.is_empty() {
                continue;
            }
            edits.sort_by(|a, b| b.0.cmp(&a.0));
            let mut new_chars: Vec<char> = caller_text.chars().collect();
            for (s_open, e_close, rep, _) in &edits {
                let prefix_nl = *s_open > 0 && new_chars[*s_open - 1] != '\n';
                let suffix_nl = *e_close < new_chars.len() && new_chars[*e_close] != '\n';
                let mut adj = rep.clone();
                if prefix_nl {
                    adj.insert(0, '\n');
                }
                if suffix_nl {
                    adj.push('\n');
                }
                new_chars.splice(*s_open..*e_close, adj.chars());
            }
            let new_parts: String = new_chars.into_iter().collect();
            if !seeker::has_balanced_tags(&new_parts, false, false) {
                return Err(format!("Unbalanced tags after batch inlining into {}", caller_fp.display()));
            }
            if !dry_run {
                fs::write(&caller_fp, new_parts).map_err(|e| e.to_string())?;
            }
            for (_, _, _, fp) in edits {
                if let Ok(raw) = fs::read_to_string(&fp) {
                    for blk in seeker::parse_js_includes(&raw, true, None, None, true, true).unwrap_or_default() {
                        if let Some(ntgt) =
                            resolve_ref_target(&blk.url, &fp, &hugo_base_str, Some(&url_to_target))
                        {
                            if let Some(v) = include_refs.get_mut(&ntgt) {
                                for r in v.iter_mut() {
                                    if r.0 == fp {
                                        *r = (caller_fp.clone(), blk.url.clone(), blk.open_tag.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                let stop_root = targets.get(&fp).map(|x| x.0.clone());
                if !dry_run && fp.is_file() {
                    if let Some(sr) = stop_root {
                        unlink_and_prune_empty_dirs(&fp, &sr);
                    }
                }
                include_refs.remove(&fp);
                targets.remove(&fp);
                report.inlined += 1;
                updated_callers_set.insert(caller_fp.to_string_lossy().into_owned());
                report.deleted_files.push(fp.to_string_lossy().into_owned());
                changed_pass = true;
            }
        }
    }

    if !dry_run && !updated_callers_set.is_empty() {
        let caller_list: Vec<String> = updated_callers_set.iter().cloned().collect();
        let root_strs: Vec<String> = scan_roots.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let _ = transformer::surgical_prefill_transitive(
            &root_strs,
            &caller_list,
            &hugo_base_str,
            &[],
            false,
            true,
            true,
            6,
            false,
        )
        .map_err(|e| e.to_string())?;
    }

    report.updated_callers = updated_callers_set.into_iter().collect();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn inlines_single_caller_and_prunes_zero_caller_static() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("vedAH_yajuH");
        let st_vp = repo.join("static/taittirIyam/brAhmaNam/vishvAsa-prastutiH/01");
        let st_tk = repo.join("static/taittirIyam/brAhmaNam/sarvASh_TIkAH/01");
        let content = repo.join("content/taittirIyam/brAhmaNam/sarva-prastutiH");
        fs::create_dir_all(&st_vp).unwrap();
        fs::create_dir_all(&st_tk).unwrap();
        fs::create_dir_all(&content).unwrap();

        let vp_one = st_vp.join("01_one.md");
        let vp_zero = st_vp.join("02_zero.md");
        fs::write(&vp_one, "+++\ntitle=\"01\"\n+++\nअ᳓ग्निम्\n").unwrap();
        fs::write(&vp_zero, "+++\ntitle=\"02\"\n+++\nसो᳓मम्\n").unwrap();
        fs::write(st_tk.join("01_one.md"), "+++\ntitle=\"01\"\n+++\n<details><summary>मूलम्</summary>\n\nअग्निम्\n</details>\n").unwrap();

        let host = content.join("01.md");
        fs::write(
            &host,
            "+++\ntitle=\"01\"\n+++\n\n<div class=\"js_include\" title=\"विश्वास-प्रस्तुतिः\" newlevelforh1=\"4\" unfilled url=\"/vedAH_yajuH/taittirIyam/brAhmaNam/vishvAsa-prastutiH/01/01_one.md\">\n</div>\n",
        )
        .unwrap();

        let rep = inline_single_caller_veda_static(
            &[repo.join("static")],
            Some(dir.path()),
            false,
            true,
            &dir.path().to_string_lossy(),
            false,
        )
        .unwrap();
        assert_eq!(rep.inlined, 1);
        assert_eq!(rep.pruned_zero_caller, 2);
        assert!(!vp_one.exists());
        assert!(!vp_zero.exists());
        let host_txt = fs::read_to_string(&host).unwrap();
        assert!(host_txt.contains("<summary>विश्वास-प्रस्तुतिः - ब्राह्मणम्</summary>"));
    }
}
