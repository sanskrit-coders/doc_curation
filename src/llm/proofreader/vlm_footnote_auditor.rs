//! Local helper for Kane-style 400/800 dpi footnote cropping, Kaggle VLM staging,
//! and deterministic application of scan-verified footnote diffs.

use image::GrayImage;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_VLM_DATASET_ID: &str = "vishvasvasuki/kane-vlm-footnote-audit-batch";
pub const DEFAULT_VLM_KERNEL_ID: &str = "vishvasvasuki/kane-vlm-footnote-audit";
pub const DEFAULT_GGUF_REPO: &str = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF";
pub const DEFAULT_GGUF_FILE: &str = "Qwen3-VL-30B-A3B-Instruct-Q4_K_M.gguf";
pub const DEFAULT_MMPROJ_REPO: &str = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF";
pub const DEFAULT_MMPROJ_FILE: &str = "mmproj-F16.gguf";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditTarget {
    pub vol: String,
    pub rel_path: String,
    pub min_page: usize,
    pub max_page: usize,
    pub extra_pages: Vec<usize>,
}

pub fn default_kane_remaining_targets() -> Vec<AuditTarget> {
    let t = |vol: &str, rel: &str, min_p: usize, max_p: usize, extra: Vec<usize>| AuditTarget {
        vol: vol.to_string(),
        rel_path: rel.to_string(),
        min_page: min_p,
        max_page: max_p,
        extra_pages: extra,
    };
    vec![
        t("v4", "2_antyeShTi_Ashaucha_shuddhi/08_shuddhi.md", 267, 333, vec![]),
        t("v4", "3_shrAddha/09_Introduction.md", 449, 515, vec![433, 440]),
        t("v3", "1_rAjadharma/05_rAShTra.md", 132, 177, vec![]),
        t("v3", "1_rAjadharma/06_Durga.md", 178, 183, vec![]),
        t("v3", "1_rAjadharma/07_kosha.md", 184, 199, vec![]),
        t("v3", "1_rAjadharma/08_Bala.md", 200, 215, vec![]),
        t("v3", "1_rAjadharma/09_Mitra.md", 216, 234, vec![]),
        t("v3", "1_rAjadharma/10_Purpose_of_the_Study_of_rAjadharma.md", 235, 241, vec![]),
        t("v3", "2_vyavahAra/11_Introduction.md", 242, 316, vec![]),
        t("v3", "2_vyavahAra/12_Bhukti.md", 317, 329, vec![]),
        t("v3", "2_vyavahAra/13_Witnesses.md", 330, 360, vec![]),
        t("v3", "2_vyavahAra/14_Ordeals.md", 361, 378, vec![]),
        t("v3", "2_vyavahAra/15_Decision.md", 379, 410, vec![]),
        t("v3", "2_vyavahAra/16_Contracts.md", 452, 461, vec![]),
        t("v3", "2_vyavahAra/18_sambhUya-samutthAna.md", 466, 470, vec![]),
        t("v3", "2_vyavahAra/27_dAyabhAga.md", 660, 661, vec![]),
        t("v3", "2_vyavahAra/29_Order_of_Succession_After_the_Son.md", 700, 769, vec![]),
        t("v3", "3_sadAchAra/34_Kalivarjya.md", 909, 968, vec![]),
    ]
}

/// Locate the horizontal footnote separator rule in a bottom page crop.
pub fn detect_footnote_rule_y(img: &GrayImage) -> (Option<usize>, f64) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if h < 80 || w < 80 {
        return (None, 0.0);
    }
    let mut all_px: Vec<u8> = img.as_raw().clone();
    all_px.sort_unstable();
    let bg = all_px[all_px.len() / 2] as f64;

    let x0 = (w as f64 * 0.18) as usize;
    let x1 = (w as f64 * 0.78) as usize;
    let bw = x1.saturating_sub(x0);
    if bw == 0 {
        return (None, 0.0);
    }

    let mut row_dark_frac = vec![0.0f64; h];
    let mut p60 = vec![255.0f64; h];
    let mut vmin_row = vec![255u8; bw];

    for y in 0..h {
        let mut dark = 0usize;
        for x in x0..x1 {
            if (img.get_pixel(x as u32, y as u32).0[0] as f64) < (bg - 25.0) {
                dark += 1;
            }
        }
        row_dark_frac[y] = dark as f64 / bw as f64;

        let y_lo = y.saturating_sub(10);
        let y_hi = (y + 10).min(h - 1);
        for (xi, x) in (x0..x1).enumerate() {
            let mut m = 255u8;
            for yy in y_lo..=y_hi {
                let p = img.get_pixel(x as u32, yy as u32).0[0];
                if p < m {
                    m = p;
                }
            }
            vmin_row[xi] = m;
        }
        let mut sorted = vmin_row.clone();
        sorted.sort_unstable();
        let idx = ((sorted.len() - 1) as f64 * 0.60).round() as usize;
        p60[y] = sorted[idx] as f64;
    }

    let mut best_y: Option<usize> = None;
    let mut best_score = 0.0f64;
    let y_max = (h as f64 * 0.92) as usize;
    for y in 40..y_max {
        let drop = bg - p60[y];
        if drop > 12.0 {
            let a_lo = y.saturating_sub(40);
            let a_hi = y.saturating_sub(14);
            let above = if a_hi > a_lo {
                row_dark_frac[a_lo..a_hi].iter().sum::<f64>() / (a_hi - a_lo) as f64
            } else {
                0.0
            };
            let b_lo = (y + 14).min(h);
            let b_hi = (y + 40).min(h);
            let below = if b_hi > b_lo {
                row_dark_frac[b_lo..b_hi].iter().sum::<f64>() / (b_hi - b_lo) as f64
            } else {
                0.0
            };
            if above < 0.08 && below < 0.08 {
                let score = drop - 100.0 * (above + below);
                if score > best_score {
                    best_score = score;
                    best_y = Some(y);
                }
            }
        }
    }
    (best_y, (best_score * 100.0).round() / 100.0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootnoteDef {
    pub fn_id: String,
    pub style: String,
    pub body: String,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootnoteRef {
    pub fn_id: String,
    pub p_at_ref: Option<usize>,
    pub p_para_start: Option<usize>,
    pub is_clustered: bool,
}

pub fn parse_markdown_footnotes(text: &str) -> (HashMap<String, FootnoteDef>, Vec<FootnoteRef>) {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let fn_def_re = Regex::new(r"^\[\^([^\]\n]+)\]:(.*)$").unwrap();
    let mut defs: HashMap<String, FootnoteDef> = HashMap::new();
    let mut def_line_mask = vec![false; lines.len()];

    let mut i = 0usize;
    while i < lines.len() {
        let raw_line = lines[i].trim_end_matches(&['\r', '\n'][..]);
        let Some(caps) = fn_def_re.captures(raw_line) else {
            i += 1;
            continue;
        };
        let fn_id = caps[1].to_string();
        let first_tail = caps[2].to_string();
        def_line_mask[i] = true;
        if !first_tail.trim().is_empty() {
            let mut body_parts = vec![first_tail.trim_start().to_string()];
            let mut j = i + 1;
            while j < lines.len() && lines[j].starts_with("    ") {
                def_line_mask[j] = true;
                body_parts.push(lines[j].trim_end_matches(&['\r', '\n'][..])[4..].to_string());
                j += 1;
            }
            defs.insert(
                fn_id.clone(),
                FootnoteDef {
                    fn_id,
                    style: "inline".into(),
                    body: body_parts.join("\n"),
                    start_line: i,
                    end_line: j,
                },
            );
            i = j;
        } else {
            let mut j = i + 1;
            let mut indented_lines = Vec::new();
            while j < lines.len() {
                let cur = lines[j].trim_end_matches(&['\r', '\n'][..]);
                if let Some(rest) = cur.strip_prefix("    ") {
                    def_line_mask[j] = true;
                    indented_lines.push(rest.to_string());
                    j += 1;
                } else if cur.trim().is_empty() {
                    let mut k = j + 1;
                    while k < lines.len() && lines[k].trim().is_empty() {
                        k += 1;
                    }
                    if k < lines.len() && lines[k].starts_with("    ") {
                        for b in j..k {
                            def_line_mask[b] = true;
                            indented_lines.push(String::new());
                        }
                        j = k;
                        continue;
                    }
                    break;
                } else {
                    break;
                }
            }
            defs.insert(
                fn_id.clone(),
                FootnoteDef {
                    fn_id,
                    style: "indented".into(),
                    body: indented_lines.join("\n"),
                    start_line: i,
                    end_line: j,
                },
            );
            i = j;
        }
    }

    let mut refs = Vec::new();
    let mut cur_page: Option<usize> = None;
    let mut para_buf = String::new();
    let tok_re = Regex::new(r"\[\[P(\d+)\]\]|\[\^([^\]\n]+)\]").unwrap();
    let cluster_re = Regex::new(r"(\[\^[^\]]+\]){2,}").unwrap();

    let mut flush_para = |buf: &mut String, cur_p: &mut Option<usize>| {
        if buf.is_empty() {
            return;
        }
        let p_start = *cur_p;
        let mut scan_p = *cur_p;
        let mut para_refs: Vec<(String, Option<usize>)> = Vec::new();
        for caps in tok_re.captures_iter(buf) {
            let full_end = caps.get(0).unwrap().end();
            if let Some(pm) = caps.get(1) {
                scan_p = pm.as_str().parse().ok();
            } else if let Some(fm) = caps.get(2) {
                if !buf[full_end..].starts_with(':') {
                    para_refs.push((fm.as_str().to_string(), scan_p));
                }
            }
        }
        *cur_p = scan_p;
        let is_clustered = para_refs.len() > 1
            && p_start.is_some()
            && scan_p.is_some()
            && scan_p.unwrap() > p_start.unwrap()
            && cluster_re.is_match(buf);
        for (fid, p_ref) in para_refs {
            refs.push(FootnoteRef {
                fn_id: fid,
                p_at_ref: p_ref,
                p_para_start: p_start,
                is_clustered,
            });
        }
        buf.clear();
    };

    for (idx, ln) in lines.iter().enumerate() {
        if def_line_mask[idx] || ln.trim().is_empty() {
            flush_para(&mut para_buf, &mut cur_page);
        } else {
            para_buf.push_str(ln);
        }
    }
    flush_para(&mut para_buf, &mut cur_page);
    (defs, refs)
}

fn page_candidates_for_ref(
    r: &FootnoteRef,
    min_page: usize,
    max_page: usize,
    extra_pages: &HashSet<usize>,
) -> (Vec<usize>, bool) {
    let pref_re = Regex::new(r"^(\d+)_").unwrap();
    if let Some(c) = pref_re.captures(&r.fn_id) {
        if let Ok(p) = c[1].parse::<usize>() {
            if (min_page..=max_page).contains(&p) || extra_pages.contains(&p) {
                return (vec![p], false);
            }
            return (Vec::new(), false);
        }
    }
    let Some(p_ref) = r.p_at_ref else {
        return (Vec::new(), false);
    };
    if r.is_clustered {
        if let Some(p_start) = r.p_para_start {
            if p_start < p_ref {
                let cands: Vec<usize> = (p_start..=p_ref)
                    .filter(|p| (min_page..=max_page).contains(p) || extra_pages.contains(p))
                    .collect();
                let ambig = cands.len() > 1;
                return (cands, ambig);
            }
        }
    }
    if (min_page..=max_page).contains(&p_ref) || extra_pages.contains(&p_ref) {
        (vec![p_ref], false)
    } else {
        (Vec::new(), false)
    }
}

pub fn build_audit_manifest(
    history_dir: &Path,
    targets: &[AuditTarget],
    crop_map_by_vol: &BTreeMap<String, BTreeMap<usize, (String, String)>>,
    staging_dir: &Path,
) -> Result<Vec<Value>, String> {
    let wrap_re = fancy_regex::Regex::new(r"\[\[(?!P\d+\]\])([^|\[\]\n]+)\|([^\[\]\n]+)\]\]").unwrap();
    let mut tasks = Vec::new();
    for tgt in targets {
        let md_path = history_dir.join(&tgt.vol).join(&tgt.rel_path);
        let text = fs::read_to_string(&md_path).map_err(|e| e.to_string())?;
        let (defs, refs) = parse_markdown_footnotes(&text);
        let extra_set: HashSet<usize> = tgt.extra_pages.iter().copied().collect();

        let mut seen_fids = HashSet::new();
        let mut page_bucket: BTreeMap<usize, Vec<Value>> = BTreeMap::new();
        for r in &refs {
            if seen_fids.contains(&r.fn_id) || !defs.contains_key(&r.fn_id) {
                continue;
            }
            let (cands, ambig) =
                page_candidates_for_ref(r, tgt.min_page, tgt.max_page, &extra_set);
            if cands.is_empty() {
                continue;
            }
            seen_fids.insert(r.fn_id.clone());
            let d = &defs[&r.fn_id];
            for cp in cands {
                page_bucket.entry(cp).or_default().push(json!({
                    "fn_id": r.fn_id,
                    "raw_def": d.body,
                    "ambiguous_window": ambig,
                    "has_wrapper": wrap_re.is_match(&d.body).unwrap_or(false),
                }));
            }
        }
        if let Some(vol_crops) = crop_map_by_vol.get(&tgt.vol) {
            for (page, fns) in page_bucket {
                let Some((c400, c800)) = vol_crops.get(&page) else {
                    continue;
                };
                let nxt = vol_crops.get(&(page + 1));
                let rel_of = |p: &str| {
                    Path::new(p)
                        .strip_prefix(staging_dir)
                        .map(|x| x.to_string_lossy().into_owned())
                        .unwrap_or_else(|_| p.to_string())
                };
                tasks.push(json!({
                    "task_id": format!("{}/{}#P{page}", tgt.vol, tgt.rel_path),
                    "vol": tgt.vol,
                    "md_rel": format!("{}/{}", tgt.vol, tgt.rel_path),
                    "page": page,
                    "image_800": rel_of(c800),
                    "image_400": rel_of(c400),
                    "next_image_800": nxt.map(|x| rel_of(&x.1)),
                    "next_image_400": nxt.map(|x| rel_of(&x.0)),
                    "footnotes": fns,
                }));
            }
        }
    }
    Ok(tasks)
}

fn format_fn_block(fn_id: &str, style: &str, body: &str) -> Vec<String> {
    let clean_body = body.trim_matches('\n');
    if style == "inline" && !clean_body.contains('\n') {
        return vec![format!("[^{fn_id}]: {clean_body}\n")];
    }
    let mut lines = vec![format!("[^{fn_id}]:\n")];
    for ln in clean_body.lines() {
        if ln.trim().is_empty() {
            lines.push("\n".into());
        } else {
            lines.push(format!("    {ln}\n"));
        }
    }
    lines
}

fn safe_replace_allowed(old_body: &str, new_body: &str) -> (bool, &'static str) {
    if new_body.trim().is_empty() {
        return (false, "empty_replacement");
    }
    if new_body.contains("[[P") || new_body.contains("<details") || new_body.contains("\n[^") {
        return (false, "forbidden_structural_marker");
    }
    let old_tr = old_body.trim_end();
    if !old_tr.ends_with("...")
        && !old_tr.ends_with('…')
        && !old_body.contains("[[")
        && new_body.chars().count() < 20.max((old_body.chars().count() as f64 * 0.70) as usize)
    {
        return (false, "suspicious_truncation");
    }
    (true, "")
}

pub fn apply_vlm_footnote_diffs(
    history_dir: &Path,
    diffs_jsonl_path: &Path,
    dry_run: bool,
    unwrap_clean_wrappers: bool,
) -> Result<Value, String> {
    let wrap_re = fancy_regex::Regex::new(r"\[\[(?!P\d+\]\])([^|\[\]\n]+)\|([^\[\]\n]+)\]\]").unwrap();
    let raw = fs::read_to_string(diffs_jsonl_path).map_err(|e| e.to_string())?;
    let mut by_fn: BTreeMap<(String, String), Vec<Value>> = BTreeMap::new();
    for ln in raw.lines().filter(|l| !l.trim().is_empty()) {
        let rec: Value = serde_json::from_str(ln).map_err(|e| e.to_string())?;
        let md_rel = rec["md_rel"].as_str().unwrap_or("").to_string();
        let page = rec["page"].clone();
        if let Some(arr) = rec.get("results").and_then(|v| v.as_array()) {
            for item in arr {
                let fid = item.get("fn_id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if fid.is_empty() {
                    continue;
                }
                let st = item.get("status").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
                if st == "not_on_page" {
                    continue;
                }
                let mut entry = item.clone();
                if let Some(m) = entry.as_object_mut() {
                    m.insert("page".into(), page.clone());
                }
                by_fn.entry((md_rel.clone(), fid)).or_default().push(entry);
            }
        }
    }

    let mut by_file: BTreeMap<String, BTreeMap<String, Vec<Value>>> = BTreeMap::new();
    for ((md_rel, fid), items) in by_fn {
        by_file.entry(md_rel).or_default().insert(fid, items);
    }

    let mut files_updated = Vec::new();
    let mut applied_count = 0usize;
    let mut failed_patches = Vec::new();
    let mut conflicts = Vec::new();
    let mut unclear_or_notes = Vec::new();
    let mut changes = Vec::new();

    for (md_rel, fn_verdicts) in by_file {
        let md_path = history_dir.join(&md_rel);
        let orig_text = fs::read_to_string(&md_path).map_err(|e| e.to_string())?;
        let (defs, _) = parse_markdown_footnotes(&orig_text);
        let lines: Vec<&str> = orig_text.split_inclusive('\n').collect();

        let mut ordered: Vec<(String, Vec<Value>)> = fn_verdicts.into_iter().collect();
        ordered.sort_by_key(|(fid, _)| defs.get(fid).map(|d| d.start_line).unwrap_or(0));

        let mut replacements: Vec<(usize, usize, Vec<String>)> = Vec::new();
        for (fid, items) in ordered {
            let Some(d) = defs.get(&fid) else {
                continue;
            };
            let old_body = d.body.clone();
            let actionable: Vec<&Value> = items
                .iter()
                .filter(|it| {
                    matches!(
                        it.get("status").and_then(|v| v.as_str()).unwrap_or(""),
                        "patch" | "replace" | "print_typo" | "unclear"
                    )
                })
                .collect();
            let chosen = *actionable.first().unwrap_or(&&items[0]);
            if actionable.len() > 1 {
                let sigs: BTreeSet<String> = actionable
                    .iter()
                    .map(|a| format!("{}|{}", a.get("patches").unwrap_or(&Value::Null), a.get("full_text").unwrap_or(&Value::Null)))
                    .collect();
                if sigs.len() > 1 {
                    conflicts.push(json!({"md_rel": md_rel, "fn_id": fid}));
                }
            }
            let status = chosen.get("status").and_then(|v| v.as_str()).unwrap_or("ok");
            let note = chosen.get("note").and_then(|v| v.as_str()).unwrap_or("").trim();
            if !note.is_empty() || matches!(status, "unclear" | "print_typo") {
                unclear_or_notes.push(json!({
                    "md_rel": md_rel, "fn_id": fid, "page": chosen.get("page"), "status": status, "note": note
                }));
            }

            let mut new_body = old_body.clone();
            if status == "replace" {
                if let Some(ft) = chosen.get("full_text").and_then(|v| v.as_str()) {
                    let cand = ft.trim();
                    let (ok, reason) = safe_replace_allowed(&old_body, cand);
                    if ok {
                        new_body = cand.to_string();
                    } else {
                        failed_patches.push(json!({"md_rel": md_rel, "fn_id": fid, "reason": reason}));
                    }
                }
            } else if matches!(status, "patch" | "print_typo") {
                if let Some(arr) = chosen.get("patches").and_then(|v| v.as_array()) {
                    for p in arr {
                        let o_sub = p.get("old").and_then(|v| v.as_str()).unwrap_or("");
                        let n_sub = p.get("new").and_then(|v| v.as_str()).unwrap_or("");
                        if o_sub.is_empty() || o_sub == n_sub {
                            continue;
                        }
                        let cnt = new_body.matches(o_sub).count();
                        if cnt == 1 {
                            new_body = new_body.replacen(o_sub, n_sub, 1);
                        } else if cnt == 0 {
                            failed_patches.push(json!({"md_rel": md_rel, "fn_id": fid, "reason": "old_not_found", "old": o_sub}));
                        } else {
                            failed_patches.push(json!({"md_rel": md_rel, "fn_id": fid, "reason": format!("ambiguous_{cnt}x"), "old": o_sub}));
                        }
                    }
                }
            }

            if unwrap_clean_wrappers
                && !matches!(status, "unclear" | "print_typo")
                && !note.to_lowercase().contains("print typo")
            {
                new_body = wrap_re.replace_all(&new_body, "$2").into_owned();
            }

            if new_body != old_body {
                replacements.push((d.start_line, d.end_line, format_fn_block(&fid, &d.style, &new_body)));
                applied_count += 1;
                changes.push(json!({
                    "md_rel": md_rel, "fn_id": fid, "page": chosen.get("page"), "old": old_body, "new": new_body
                }));
            }
        }

        if !replacements.is_empty() {
            replacements.sort_by_key(|r| r.0);
            let mut rebuilt = Vec::new();
            let mut cursor = 0usize;
            for (s_ln, e_ln, new_lines) in replacements {
                for &ln in &lines[cursor..s_ln] {
                    rebuilt.push(ln.to_string());
                }
                rebuilt.extend(new_lines);
                cursor = e_ln;
            }
            for &ln in &lines[cursor..] {
                rebuilt.push(ln.to_string());
            }
            if !dry_run {
                fs::write(&md_path, rebuilt.concat()).map_err(|e| e.to_string())?;
            }
            files_updated.push(md_path.to_string_lossy().into_owned());
        }
    }

    Ok(json!({
        "files_updated": files_updated,
        "applied_count": applied_count,
        "failed_patches": failed_patches,
        "conflicts": conflicts,
        "unclear_or_notes": unclear_or_notes,
        "changes": changes,
    }))
}

pub fn parse_vlm_json(raw: &str) -> Value {
    let text = raw.trim();
    let fence = Regex::new(r"(?s)```(?:json)?\s*(\{.*?\})\s*```").unwrap();
    let cand = fence
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .unwrap_or(text);
    if let Ok(v) = serde_json::from_str::<Value>(cand) {
        return v;
    }
    if let (Some(s), Some(e)) = (cand.find('{'), cand.rfind('}')) {
        if let Ok(v) = serde_json::from_str::<Value>(&cand[s..=e]) {
            return v;
        }
    }
    json!({"results": []})
}

pub fn stage_and_push_vlm_kernel(kernel_stage_dir: &Path, push: bool) -> Result<PathBuf, String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let meta_src = manifest.join("doc_curation/llm/proofreader/kaggle_jobs/vlm-footnote-kernel-metadata.json");
    let worker_src = [
        manifest.join("data/kaggle_workers/infer_vlm_footnotes.py"),
        manifest.join("doc_curation/llm/proofreader/kaggle_jobs/infer_vlm_footnotes.py"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .ok_or_else(|| "Missing infer_vlm_footnotes.py".to_string())?;
    fs::create_dir_all(kernel_stage_dir).map_err(|e| e.to_string())?;
    fs::copy(meta_src, kernel_stage_dir.join("kernel-metadata.json")).map_err(|e| e.to_string())?;
    fs::copy(worker_src, kernel_stage_dir.join("infer_vlm_footnotes.py")).map_err(|e| e.to_string())?;
    if push {
        let kbin = std::env::var("KAGGLE_BIN")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::hugo_site::expanduser("~/.local/bin/kaggle"));
        let st = Command::new(kbin)
            .args(["kernels", "push", "-p"])
            .arg(kernel_stage_dir)
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err(format!("kaggle kernels push failed: {st}"));
        }
    }
    Ok(kernel_stage_dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn test_detect_footnote_rule_y_tilted_and_faint() {
        let mut img = GrayImage::from_pixel(400, 300, Luma([210u8]));
        for x in 60u32..320 {
            let y = 180 + ((x - 60) * 6 / 260);
            img.put_pixel(x, y, Luma([165u8]));
            img.put_pixel(x, y + 1, Luma([165u8]));
        }
        let (ry, score) = detect_footnote_rule_y(&img);
        let y_val = ry.expect("rule should be detected");
        assert!((170..=196).contains(&y_val), "y_val={y_val}");
        assert!(score > 12.0, "score={score}");
    }

    #[test]
    fn test_parse_and_apply_preserves_prose_and_styles() {
        let tmp = tempfile::tempdir().unwrap();
        let hist = tmp.path().join("history");
        let md_dir = hist.join("v3/1_rAjadharma");
        fs::create_dir_all(&md_dir).unwrap();
        let md_fp = md_dir.join("sample.md");
        let orig = "+++\ntitle = \"Sample\"\n+++\n\n\
[[P132]] Prose [[wrd|word]] untouched.[^175]\n\n\
[^175]:\n    आ ब्रह्मन् राष्ट्राद्भवन्ति [[तषमपि|तेषाम् अपि]]।\n\n\
[[P133]] More prose.[^176]\n\n\
[^176]: [[bad|good]] print typo here.\n";
        fs::write(&md_fp, orig).unwrap();

        let (defs, refs) = parse_markdown_footnotes(orig);
        assert_eq!(defs["175"].style, "indented");
        assert_eq!(defs["176"].style, "inline");
        let ref_pairs: Vec<(&str, Option<usize>)> =
            refs.iter().map(|r| (r.fn_id.as_str(), r.p_at_ref)).collect();
        assert_eq!(ref_pairs, vec![("175", Some(132)), ("176", Some(133))]);

        let st = tmp.path().join("stage");
        fs::create_dir_all(st.join("crops_800dpi/v3")).unwrap();
        fs::create_dir_all(st.join("crops_400dpi/v3")).unwrap();
        let mut v3_map = BTreeMap::new();
        for p in [132usize, 133] {
            let p4 = st.join(format!("crops_400dpi/v3/P{p:03}_pdf{:04}.jpg", p + 49));
            let p8 = st.join(format!("crops_800dpi/v3/P{p:03}_pdf{:04}.jpg", p + 49));
            fs::write(&p4, b"jpg4").unwrap();
            fs::write(&p8, b"jpg8").unwrap();
            v3_map.insert(p, (p4.to_string_lossy().into_owned(), p8.to_string_lossy().into_owned()));
        }
        let mut by_vol = BTreeMap::new();
        by_vol.insert("v3".to_string(), v3_map);
        let tasks = build_audit_manifest(
            &hist,
            &[AuditTarget {
                vol: "v3".into(),
                rel_path: "1_rAjadharma/sample.md".into(),
                min_page: 132,
                max_page: 133,
                extra_pages: vec![],
            }],
            &by_vol,
            &st,
        )
        .unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0]["footnotes"][0]["fn_id"], "175");

        let diffs = tmp.path().join("footnote_diffs.jsonl");
        let lines = vec![
            json!({
                "task_id": "v3/1_rAjadharma/sample.md#P132",
                "md_rel": "v3/1_rAjadharma/sample.md",
                "page": 132,
                "results": [{
                    "fn_id": "175",
                    "status": "patch",
                    "patches": [
                        {"old": "राष्ट्राद्भवन्ति", "new": "राष्ट्राद्भवति"},
                        {"old": "[[तषमपि|तेषाम् अपि]]", "new": "तेषाम् अपि"}
                    ],
                    "full_text": Value::Null,
                    "note": ""
                }]
            }).to_string(),
            json!({
                "task_id": "v3/1_rAjadharma/sample.md#P133",
                "md_rel": "v3/1_rAjadharma/sample.md",
                "page": 133,
                "results": [{
                    "fn_id": "176",
                    "status": "print_typo",
                    "patches": [],
                    "full_text": Value::Null,
                    "note": "genuine print typo in scan"
                }]
            }).to_string(),
        ];
        fs::write(&diffs, lines.join("\n")).unwrap();
        let rep = apply_vlm_footnote_diffs(&hist, &diffs, false, true).unwrap();
        assert_eq!(rep["applied_count"], 1);
        let updated = fs::read_to_string(&md_fp).unwrap();
        assert!(updated.contains("[[wrd|word]]"));
        assert!(updated.contains("राष्ट्राद्भवति तेषाम् अपि"));
        assert!(updated.contains("[^176]: [[bad|good]] print typo here."));
    }
}
