//! End-to-end orchestrator, include prefill refresher, and structural validator for VS-M / VS-K dedup
//! ported from `doc_curation_projects/veda/yajuH/vaajasaneyi/dedup/pipeline.py`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::content_processor::details::common::parse_details;
use md_curation::content_processor::include::{seeker, transformer};
use walkdir::WalkDir;

use crate::sanskrit::veda::norm::{VSK_SARVA_DIR, VSM_RK_DIR, VSM_SARVA_DIR, VSM_YAJUH_DIR};
use crate::sanskrit::veda::vaajasaneyi_dedup::rk_merger::{
    load_rk_index, match_and_rewrite_vsk_sections, merge_kanva_into_rk_tiikaa,
};
use crate::sanskrit::veda::vaajasaneyi_dedup::yajuh_merger::extract_and_link_shared_yajuh;

pub const DEFAULT_INCLUDE_REPOS: &[&str] = &[
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content",
    "/home/vvasuki/gitland/vishvAsa/devaH/content",
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content",
    "/home/vvasuki/gitland/vishvAsa/vedAH_sAma/content",
];

#[derive(Debug, Clone, Default)]
pub struct VskVsmDedupReport {
    pub rk_exact_blocks: usize,
    pub rk_variant_blocks: usize,
    pub hemistich_pairs_merged: usize,
    pub rk_sarva_files_updated: usize,
    pub yajuh_shared_files: usize,
    pub vsk_yajuh_blocks_linked: usize,
    pub vsk_yajuh_span2_merged: usize,
    pub prefilled_files: usize,
    pub prefilled_divs: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ValidationReport {
    pub checked_files: usize,
    pub checked_includes: usize,
    pub issues: Vec<String>,
}

pub fn refresh_all_prefills(
    roots: &[PathBuf],
    rk_dir: &Path,
    hugo_base_dir: &str,
) -> Result<(usize, usize), String> {
    let mut files_updated = 0usize;
    let mut divs_updated = 0usize;
    let url_rx = r"vAjasaneyam/mAdhyandinam/saMhitA/(?:Rk|yajuH)/";
    let flt = transformer::UrlFilter::Pattern(url_rx);

    for ent in WalkDir::new(rk_dir).into_iter().filter_map(|e| e.ok()) {
        let fp = ent.path();
        if !ent.file_type().is_file()
            || fp.extension().and_then(|s| s.to_str()) != Some("md")
            || fp.file_name().and_then(|s| s.to_str()) == Some("_index.md")
        {
            continue;
        }
        let Ok(txt) = fs::read_to_string(fp) else { continue };
        if !txt.contains("js_include") {
            continue;
        }
        let (new_txt, n) = transformer::surgical_prefill_content(
            &txt,
            &fp.to_string_lossy(),
            None,
            hugo_base_dir,
            false,
            false,
            true,
        )
        .map_err(|e| e.to_string())?;
        if n > 0 {
            fs::write(fp, new_txt).map_err(|e| e.to_string())?;
            files_updated += 1;
            divs_updated += n;
        }
    }

    for root in roots {
        if !root.exists() {
            continue;
        }
        for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
            let fp = ent.path();
            if !ent.file_type().is_file() || fp.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }
            let Ok(txt) = fs::read_to_string(fp) else { continue };
            if !txt.contains("vAjasaneyam/mAdhyandinam/saMhitA/") {
                continue;
            }
            let (new_txt, n) = transformer::surgical_prefill_content(
                &txt,
                &fp.to_string_lossy(),
                Some(&flt),
                hugo_base_dir,
                false,
                false,
                true,
            )
            .map_err(|e| e.to_string())?;
            if n > 0 {
                fs::write(fp, new_txt).map_err(|e| e.to_string())?;
                files_updated += 1;
                divs_updated += n;
            }
        }
    }
    Ok((files_updated, divs_updated))
}

pub fn run_full_vsk_vsm_dedup(
    vsm_sarva_dir: Option<&Path>,
    vsk_sarva_dir: Option<&Path>,
    vsm_rk_dir: Option<&Path>,
    vsm_yajuh_dir: Option<&Path>,
    include_repos: Option<&[PathBuf]>,
    dry_run: bool,
) -> Result<VskVsmDedupReport, String> {
    let vsm_sarva = vsm_sarva_dir.unwrap_or_else(|| Path::new(VSM_SARVA_DIR));
    let vsk_sarva = vsk_sarva_dir.unwrap_or_else(|| Path::new(VSK_SARVA_DIR));
    let vsm_rk = vsm_rk_dir.unwrap_or_else(|| Path::new(VSM_RK_DIR));
    let vsm_yajuh = vsm_yajuh_dir.unwrap_or_else(|| Path::new(VSM_YAJUH_DIR));
    let repos: Vec<PathBuf> = match include_repos {
        Some(r) => r.to_vec(),
        None => DEFAULT_INCLUDE_REPOS.iter().map(PathBuf::from).collect(),
    };

    let (rk_entries, grams) = load_rk_index(vsm_rk);
    let rk_norm_set: HashSet<String> = rk_entries.iter().map(|e| e.pb.clone()).collect();

    let (merged_by_rk, rk_stats) =
        match_and_rewrite_vsk_sections(vsk_sarva, &rk_entries, &grams, dry_run)?;
    let mut rk_sarva_updated = 0usize;
    for (rel, entries) in &merged_by_rk {
        let sarva_p = vsm_rk.join("sarvASh_TIkAH").join(rel);
        if sarva_p.is_file() && merge_kanva_into_rk_tiikaa(&sarva_p, entries, dry_run)? {
            rk_sarva_updated += 1;
        }
    }

    let yajuh_stats =
        extract_and_link_shared_yajuh(vsm_sarva, vsk_sarva, vsm_yajuh, &rk_norm_set, dry_run)?;
    let (prefilled_files, prefilled_divs) = if dry_run {
        (0, 0)
    } else {
        refresh_all_prefills(&repos, vsm_rk, "/home/vvasuki/gitland/vishvAsa")?
    };

    Ok(VskVsmDedupReport {
        rk_exact_blocks: rk_stats.rk_exact_blocks,
        rk_variant_blocks: rk_stats.rk_variant_blocks,
        hemistich_pairs_merged: rk_stats.hemistich_pairs_merged,
        rk_sarva_files_updated: rk_sarva_updated,
        yajuh_shared_files: yajuh_stats.yajuh_shared_files,
        vsk_yajuh_blocks_linked: yajuh_stats.vsk_yajuh_blocks_linked,
        vsk_yajuh_span2_merged: yajuh_stats.vsk_yajuh_span2_merged,
        prefilled_files,
        prefilled_divs,
    })
}

pub fn validate_dedup_integrity(
    vsm_sarva_dir: Option<&Path>,
    vsk_sarva_dir: Option<&Path>,
    vsm_rk_dir: Option<&Path>,
    vsm_yajuh_dir: Option<&Path>,
    hugo_base_dir: &str,
) -> ValidationReport {
    let vsm_sarva = vsm_sarva_dir.unwrap_or_else(|| Path::new(VSM_SARVA_DIR));
    let vsk_sarva = vsk_sarva_dir.unwrap_or_else(|| Path::new(VSK_SARVA_DIR));
    let vsm_rk = vsm_rk_dir.unwrap_or_else(|| Path::new(VSM_RK_DIR));
    let vsm_yajuh = vsm_yajuh_dir.unwrap_or_else(|| Path::new(VSM_YAJUH_DIR));

    let mut scan_dirs = vec![vsm_sarva, vsk_sarva, vsm_rk];
    if vsm_yajuh.exists() {
        scan_dirs.push(vsm_yajuh);
    }

    let mut rep = ValidationReport::default();
    let rk_vp_root = vsm_rk.join("vishvAsa-prastutiH");

    for root in scan_dirs {
        for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
            let fp = ent.path();
            if !ent.file_type().is_file() || fp.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }
            rep.checked_files += 1;
            let Ok(txt) = fs::read_to_string(fp) else { continue };
            if !seeker::has_balanced_tags(&txt, false, false) {
                rep.issues.push(format!("{}: unbalanced <details> or <div>", fp.display()));
            }
            for inc in seeker::parse_js_includes(&txt, false, None, None, false, true).unwrap_or_default() {
                rep.checked_includes += 1;
                if inc.url.is_empty() {
                    rep.issues.push(format!("{}: js_include missing url", fp.display()));
                    continue;
                }
                let tgt = seeker::resolve_include_file_path(
                    &inc.url,
                    hugo_base_dir,
                    Some(&fp.to_string_lossy()),
                );
                if tgt.as_deref().is_none_or(|t| !Path::new(t).is_file()) {
                    rep.issues.push(format!("{}: broken include target {}", fp.display(), inc.url));
                }
            }
            let fname = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if fname != "_index.md" && fp.starts_with(&rk_vp_root) && (txt.contains('\u{0951}') || txt.contains('\u{0952}')) {
                rep.issues.push(format!("{}: dependent accents remain in Rk vishvAsa-prastutiH", fp.display()));
            }
            if fname != "_index.md" && fp.starts_with(vsm_yajuh) {
                let vp_open = parse_details(&txt, Some("विश्वास-प्रस्तुतिः.*"), false, false, false, true)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|b| b.attrs.to_lowercase().split_whitespace().any(|w| w == "open"));
                match vp_open {
                    None => rep.issues.push(format!("{}: missing or non-US विश्वास-प्रस्तुतिः in yajuH", fp.display())),
                    Some(b) if b.body_raw.contains('\u{0951}') || b.body_raw.contains('\u{0952}') => {
                        rep.issues.push(format!("{}: non-US विश्वास-प्रस्तुतिः in yajuH", fp.display()));
                    }
                    _ => {}
                }
            }
        }
    }
    rep
}
