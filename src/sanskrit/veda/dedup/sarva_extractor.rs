//! Extract orphaned inline `<details><summary>सर्वाष् टीकाः</summary>` blocks into missing static `sarvASh_TIkAH/` files
//! ported from `doc_curation_projects/veda/dedup/sarva_extractor.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{parse_top_level_details, slice_chars};
use md_curation::content_processor::include::{seeker, transformer};
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::accent::us_converter::split_frontmatter_verbatim;
use crate::sanskrit::veda::block_parser::{
    group_mantra_units, render_js_include_stub, tokenize_markdown_body, HostToken, HostTokenKind,
};
use crate::sanskrit::veda::dedup::static_fixer::parse_frontmatter_title;

pub const DEFAULT_HUGO_BASE: &str = "/home/vvasuki/gitland/vishvAsa";

struct StagedSarva {
    fm: String,
    blocks: Vec<(String, String, String)>,
}

fn heading_level_from_vp_tag(vp_raw: &str, default_lvl: usize) -> usize {
    Regex::new(r#"(?i)\bnewlevelforh1=["'](\d+)["']"#)
        .unwrap()
        .captures(vp_raw)
        .and_then(|c| c[1].parse::<usize>().ok())
        .unwrap_or(default_lvl)
}

fn format_toml_frontmatter(title: &str) -> String {
    let esc = title.replace('\\', "\\\\").replace('"', "\\\"");
    format!("+++\ntitle = \"{esc}\"\n\n+++\n")
}

pub fn default_scan_roots(hugo_base_dir: &str) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let Ok(rd) = fs::read_dir(hugo_base_dir) else {
        return roots;
    };
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if name.starts_with("vedAH") && ent.path().is_dir() {
            for sub in ["content", "static"] {
                let p = ent.path().join(sub);
                if p.is_dir() {
                    roots.push(p);
                }
            }
        }
    }
    roots.sort();
    roots
}

pub fn discover_candidate_host_files(
    search_roots: &[PathBuf],
    exclude_path_substrings: &[&str],
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for root in search_roots {
        if !root.is_dir() {
            continue;
        }
        for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
            if !ent.file_type().is_file() {
                continue;
            }
            let fp = ent.path();
            let fp_s = fp.to_string_lossy();
            let fname = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !fname.ends_with(".md")
                || fname == "file_list.md"
                || fp_s.contains("/sarvASh_TIkAH/")
                || exclude_path_substrings.iter().any(|ex| fp_s.contains(ex))
            {
                continue;
            }
            if let Ok(txt) = fs::read_to_string(fp) {
                if txt.contains("vishvAsa-prastutiH")
                    && txt.contains("सर्वाष् टीकाः")
                    && seen.insert(fp.to_path_buf())
                {
                    candidates.push(fp.to_path_buf());
                }
            }
        }
    }
    candidates.sort();
    candidates
}

fn extract_validated_inner_blocks(
    tokens: &[HostToken],
    inline_indices: &[usize],
    host_fp: &Path,
    vp_url: &str,
) -> Result<Vec<(String, String, String)>, String> {
    let mut extracted = Vec::new();
    for &idx in inline_indices {
        let inl_body = tokens[idx].body.trim();
        if inl_body.is_empty() {
            continue;
        }
        let map = CharMap::new(inl_body);
        let spans = parse_top_level_details(inl_body, false).map_err(|e| e.to_string())?;
        let mut cur = 0usize;
        for (a, b, inner_title, inner_body) in spans {
            if !slice_chars(inl_body, &map, cur, a).trim().is_empty() {
                return Err(format!(
                    "Unexpected non-details content before '{}' in {} ({})",
                    inner_title,
                    host_fp.display(),
                    vp_url
                ));
            }
            if inner_title.contains("विनियोग") || inner_title.contains("अवतारिका") {
                return Err(format!(
                    "Refusing to extract host-specific '{}' in {} ({})",
                    inner_title,
                    host_fp.display(),
                    vp_url
                ));
            }
            extracted.push((
                inner_title.trim().to_string(),
                inner_body.trim().to_string(),
                slice_chars(inl_body, &map, a, b).trim().to_string(),
            ));
            cur = b;
        }
        if !slice_chars(inl_body, &map, cur, map.char_len()).trim().is_empty() {
            return Err(format!(
                "Unexpected trailing non-details content in {} ({})",
                host_fp.display(),
                vp_url
            ));
        }
    }
    Ok(extracted)
}

#[derive(Debug, Clone, Default)]
pub struct ExtractSarvaReport {
    pub created_sarva: Vec<PathBuf>,
    pub updated_hosts: Vec<PathBuf>,
    pub transitive_prefills: Vec<PathBuf>,
    pub skipped: Vec<String>,
}

pub fn extract_missing_sarva_tikas(
    host_files: Option<&[PathBuf]>,
    hugo_base_dir: &str,
    dry_run: bool,
    prefill: bool,
    transitive_roots: Option<&[PathBuf]>,
    exclude_path_substrings: &[&str],
) -> Result<ExtractSarvaReport, String> {
    let default_roots = default_scan_roots(hugo_base_dir);
    let target_hosts: Vec<PathBuf> = match host_files {
        Some(h) => {
            let mut s = BTreeSet::new();
            for p in h {
                s.insert(p.clone());
            }
            s.into_iter().collect()
        }
        None => discover_candidate_host_files(&default_roots, exclude_path_substrings),
    };

    let mut pending_sarva: BTreeMap<PathBuf, StagedSarva> = BTreeMap::new();
    let mut created_order: Vec<PathBuf> = Vec::new();
    let mut staged_hosts: Vec<(PathBuf, String, HashSet<String>, usize)> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();

    for host_fp in target_hosts {
        let host_str = host_fp.to_string_lossy().into_owned();
        if exclude_path_substrings.iter().any(|ex| host_str.contains(ex)) {
            continue;
        }
        let raw = fs::read_to_string(&host_fp).map_err(|e| e.to_string())?;
        let (fm, body) = split_frontmatter_verbatim(&raw);
        let mut tokens = tokenize_markdown_body(&body);
        let groups = group_mantra_units(&tokens);
        let mut new_sarva_urls: HashSet<String> = HashSet::new();
        let mut stubs_inserted = 0usize;

        for grp in groups {
            if !grp.is_vp_include || grp.inline_tika_indices.is_empty() || grp.sarva_include_idx.is_some() {
                continue;
            }
            let vp_url = &grp.vp_include_url;
            if exclude_path_substrings.iter().any(|ex| vp_url.contains(ex)) {
                continue;
            }
            let Some(vp_fp_str) = seeker::resolve_include_file_path(vp_url, hugo_base_dir, Some(&host_str)) else {
                skipped.push(format!("{host_str}: unresolved VP {vp_url}"));
                continue;
            };
            let vp_fp = PathBuf::from(&vp_fp_str);
            if !vp_fp.is_file() || !vp_fp_str.contains("/vishvAsa-prastutiH/") {
                skipped.push(format!("{host_str}: invalid VP {vp_fp_str}"));
                continue;
            }
            let blocks = extract_validated_inner_blocks(&tokens, &grp.inline_tika_indices, &host_fp, vp_url)?;
            if blocks.is_empty() {
                skipped.push(format!("{host_str}: empty inline sarva body for {vp_url}"));
                continue;
            }
            let sarva_fp = PathBuf::from(vp_fp_str.replacen("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/", 1));
            if let Some(staged) = pending_sarva.get_mut(&sarva_fp) {
                let mut existing: HashMap<String, String> = staged
                    .blocks
                    .iter()
                    .map(|(t, b, _)| (t.clone(), b.clone()))
                    .collect();
                let mut conflict = false;
                let mut adds = Vec::new();
                for (t, b, raw_blk) in blocks {
                    if let Some(prev) = existing.get(&t) {
                        if prev != &b {
                            skipped.push(format!("{host_str}: conflicting duplicate title '{t}'"));
                            conflict = true;
                            break;
                        }
                    } else {
                        existing.insert(t.clone(), b.clone());
                        adds.push((t, b, raw_blk));
                    }
                }
                if conflict {
                    continue;
                }
                staged.blocks.extend(adds);
            } else {
                if sarva_fp.exists() {
                    skipped.push(format!("{host_str}: sarva already exists at {}", sarva_fp.display()));
                    continue;
                }
                let (vp_fm, _) = split_frontmatter_verbatim(&fs::read_to_string(&vp_fp).map_err(|e| e.to_string())?);
                let vp_title = parse_frontmatter_title(&vp_fm);
                if vp_title.is_empty() {
                    return Err(format!("Missing title in {}", vp_fp.display()));
                }
                pending_sarva.insert(
                    sarva_fp.clone(),
                    StagedSarva {
                        fm: format_toml_frontmatter(&vp_title),
                        blocks,
                    },
                );
                created_order.push(sarva_fp);
            }

            let sarva_url = vp_url.replacen("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/", 1);
            let h_lvl = grp
                .vp_token_idx
                .map(|vi| heading_level_from_vp_tag(&tokens[vi].raw, 4))
                .unwrap_or(4);
            let sarva_stub = render_js_include_stub(&sarva_url, Some("सर्वाष् टीकाः"), true, None, h_lvl);
            let first_idx = grp.inline_tika_indices[0];
            tokens[first_idx] = HostToken {
                kind: HostTokenKind::Include,
                raw: sarva_stub,
                title: String::new(),
                body: String::new(),
                url: sarva_url.clone(),
                is_open: false,
            };
            for &extra_idx in &grp.inline_tika_indices[1..] {
                tokens[extra_idx].kind = HostTokenKind::Text;
                tokens[extra_idx].raw.clear();
                if extra_idx + 1 < tokens.len()
                    && tokens[extra_idx + 1].kind == HostTokenKind::Text
                    && tokens[extra_idx + 1].raw.trim().is_empty()
                {
                    tokens[extra_idx + 1].raw.clear();
                }
            }
            new_sarva_urls.insert(sarva_url);
            stubs_inserted += 1;
        }

        if stubs_inserted > 0 {
            let new_host_text = format!("{fm}{}", tokens.iter().map(|t| t.raw.as_str()).collect::<String>());
            if !seeker::has_balanced_tags(&new_host_text, false, false) {
                return Err(format!("Unbalanced HTML tags after editing {}", host_fp.display()));
            }
            staged_hosts.push((host_fp, new_host_text, new_sarva_urls, stubs_inserted));
        }
    }

    let updated_hosts: Vec<PathBuf> = staged_hosts.iter().map(|(h, _, _, _)| h.clone()).collect();
    let mut transitive_prefills = Vec::new();
    if !dry_run {
        for sarva_fp in &created_order {
            let staged = &pending_sarva[sarva_fp];
            let body = staged
                .blocks
                .iter()
                .map(|(_, _, r)| r.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            let text = format!("{}\n{body}\n", staged.fm);
            if !seeker::has_balanced_tags(&text, false, false) {
                return Err(format!("Unbalanced HTML tags in generated {}", sarva_fp.display()));
            }
            if let Some(p) = sarva_fp.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::write(sarva_fp, text).map_err(|e| e.to_string())?;
        }
        for (host_fp, mut new_host_text, new_sarva_urls, stubs_inserted) in staged_hosts {
            if prefill && !new_sarva_urls.is_empty() {
                let pat = format!(
                    "^(?:{})$",
                    new_sarva_urls
                        .iter()
                        .map(|u| regex::escape(u))
                        .collect::<Vec<_>>()
                        .join("|")
                );
                let flt = transformer::UrlFilter::Pattern(&pat);
                let (pref, cnt) = transformer::surgical_prefill_content(
                    &new_host_text,
                    &host_fp.to_string_lossy(),
                    Some(&flt),
                    hugo_base_dir,
                    false,
                    false,
                    true,
                )
                .map_err(|e| e.to_string())?;
                if cnt < stubs_inserted {
                    return Err(format!(
                        "Expected at least {stubs_inserted} prefill updates in {}, got {cnt}",
                        host_fp.display()
                    ));
                }
                new_host_text = pref;
            }
            fs::write(&host_fp, new_host_text).map_err(|e| e.to_string())?;
        }
        if let Some(roots) = transitive_roots {
            if !updated_hosts.is_empty() {
                let r_strs: Vec<String> = roots.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                let u_strs: Vec<String> = updated_hosts.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                let touched = transformer::surgical_prefill_transitive(
                    &r_strs,
                    &u_strs,
                    hugo_base_dir,
                    exclude_path_substrings,
                    false,
                    true,
                    true,
                    6,
                    false,
                )
                .map_err(|e| e.to_string())?;
                transitive_prefills = touched.into_iter().map(PathBuf::from).collect();
                transitive_prefills.sort();
            }
        }
    }

    Ok(ExtractSarvaReport {
        created_sarva: created_order,
        updated_hosts,
        transitive_prefills,
        skipped,
    })
}
