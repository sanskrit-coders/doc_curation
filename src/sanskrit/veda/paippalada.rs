//! Cross-Veda and intra-Paippalāda deduplication for Atharvaveda Paippalāda Saṁhitā
//! ported from `doc_curation_projects/veda/atharva/paippalaadam/dedup.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use md_curation::content_processor::include::{seeker, transformer};
use regex::Regex;

use crate::sanskrit::accent::us_converter::split_frontmatter_verbatim;
use crate::sanskrit::veda::block_parser::{
    format_details_block, format_vp_summary_with_kind, group_mantra_units,
    render_host_include_pair, render_tokens, replace_group_tokens, tokenize_markdown_body,
    HostToken, MantraGroup,
};
use crate::sanskrit::veda::dedup::cascade::{
    default_caller_roots, detect_heading_level, iter_md_files, iter_two_part_trees,
    run_stage_cascade, split_top_level_chunks_for_cascade, StageCascadeStats, DEFAULT_HUGO_BASE,
};
use crate::sanskrit::veda::dedup::commentary_merger::merge_author_bodies;
use crate::sanskrit::veda::dedup::matcher::classify_unit_kind;
use crate::sanskrit::veda::dedup::static_fixer::{inline_single_caller_veda_static, InlineStaticReport};
use crate::sanskrit::veda::norm::{format_static_title_and_stem, normalize_phonetic};
use crate::sanskrit::veda::targets::{load_corpus_specs, VedaCorpusSpec};

pub const DEFAULT_UPSTREAM_TARGETS: &[&str] = &[
    "RV", "AV", "VS-M", "VS-K", "TS", "TB", "TK", "MS", "KS", "SB-M", "SB-K",
];

fn self_repeat_key(vp_text: &str) -> Option<(String, String)> {
    if ["…", "[[", "**", "+++"].iter().any(|m| vp_text.contains(m)) {
        return None;
    }
    if Regex::new(r"(?:इति|इत्य्)\s+(?:एका|द्वे|तिस्रः|चतस्रः|पञ्च|षट्|सप्त|अष्ट|नव|दश)\s*[।॥\s]*$")
        .unwrap()
        .is_match(vp_text.trim())
    {
        return None;
    }
    let pb = normalize_phonetic(vp_text, false, true);
    if pb.chars().count() < 20 {
        return None;
    }
    if vp_text.contains('\u{1cd3}') || vp_text.contains('\u{1cd9}') {
        Some(("acc".to_string(), normalize_phonetic(vp_text, true, true)))
    } else {
        Some(("bare".to_string(), pb))
    }
}

fn merge_tika_item_lists(item_lists: &[Vec<(String, String)>]) -> Vec<(String, String)> {
    let mut by_title: IndexMap<String, Vec<String>> = IndexMap::new();
    for items in item_lists {
        for (ttl, body) in items {
            let tc = ttl.trim().to_string();
            let bc = body.trim().to_string();
            if tc.is_empty() || bc.is_empty() {
                continue;
            }
            by_title.entry(tc).or_default().push(bc);
        }
    }
    let mut out = Vec::new();
    for (ttl, bodies) in by_title {
        let merged = merge_author_bodies(&bodies, false, true);
        if !merged.is_empty() {
            out.push((ttl, merged));
        }
    }
    out
}

fn collect_all_vishvasa_scan_roots(hugo_base_dir: &Path) -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    if let Ok(rd) = fs::read_dir(hugo_base_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().into_owned();
            if !p.is_dir() || name.starts_with('.') {
                continue;
            }
            for sub in ["content", "static"] {
                let c = p.join(sub);
                if c.is_dir() {
                    roots.insert(fs::canonicalize(&c).unwrap_or(c));
                }
            }
        }
    }
    roots.into_iter().collect()
}

pub fn build_paippalada_caller_roots(
    hugo_base_dir: &Path,
    specs: &BTreeMap<String, VedaCorpusSpec>,
) -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    for p in default_caller_roots(Some(specs))
        .into_iter()
        .chain(collect_all_vishvasa_scan_roots(hugo_base_dir))
    {
        let rp = fs::canonicalize(&p).unwrap_or(p);
        if rp.exists() {
            roots.insert(rp);
        }
    }
    roots.into_iter().collect()
}

#[derive(Debug, Clone, Default)]
pub struct AvpSelfRepeatStats {
    pub self_repeat_clusters: usize,
    pub self_repeat_callers: usize,
    pub linked_to_existing_static: usize,
    pub promoted_new_static: usize,
}

pub fn dedup_avp_self_repeats(
    avp_spec: &VedaCorpusSpec,
    caller_roots: &[PathBuf],
    hugo_base_dir: &Path,
    dry_run: bool,
) -> Result<AvpSelfRepeatStats, String> {
    let mut stats = AvpSelfRepeatStats::default();
    let Some(content_dir) = avp_spec.content_dir.as_deref() else {
        return Ok(stats);
    };
    if !content_dir.is_dir() {
        return Ok(stats);
    }

    let mut existing_static: HashMap<(String, String), (String, PathBuf, String, String)> = HashMap::new();
    let mut used_rels = HashSet::new();
    for (tree_kind, vp_dir_opt, sarva_dir_opt, vp_pref, sarva_pref) in iter_two_part_trees(avp_spec) {
        let (Some(vp_dir), Some(sarva_dir)) = (vp_dir_opt, sarva_dir_opt) else {
            continue;
        };
        let unit_kind = if tree_kind == "rk_2part" { "rk" } else { "yajuh" };
        for vp_fp in iter_md_files(Some(vp_dir)) {
            let rel = vp_fp.strip_prefix(vp_dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
            used_rels.insert(rel.clone());
            let sv_fp = sarva_dir.join(&rel);
            let vp_raw = split_frontmatter_verbatim(&fs::read_to_string(&vp_fp).map_err(|e| e.to_string())?)
                .1
                .trim()
                .to_string();
            if vp_raw.contains("js_include") {
                continue;
            }
            if let Some(k) = self_repeat_key(&vp_raw) {
                existing_static.entry(k).or_insert((
                    unit_kind.to_string(),
                    sv_fp,
                    format!("{vp_pref}/{rel}"),
                    format!("{sarva_pref}/{rel}"),
                ));
            }
        }
    }

    struct ParsedHost {
        fm: String,
        tokens: Vec<HostToken>,
        groups: Vec<MantraGroup>,
        h_lvl: usize,
        rel_parent: String,
    }
    let mut parsed_files: BTreeMap<PathBuf, ParsedHost> = BTreeMap::new();
    let mut occs_by_key: HashMap<(String, String), Vec<(PathBuf, usize)>> = HashMap::new();
    for c_fp in iter_md_files(Some(content_dir)) {
        let raw = fs::read_to_string(&c_fp).map_err(|e| e.to_string())?;
        let (fm, body) = split_frontmatter_verbatim(&raw);
        let tokens = tokenize_markdown_body(&body);
        let groups = group_mantra_units(&tokens);
        let h_lvl = detect_heading_level(&raw, avp_spec);
        let rel_parent = c_fp
            .strip_prefix(content_dir)
            .map_err(|e| e.to_string())?
            .with_extension("")
            .to_string_lossy()
            .replace('\\', "/");
        for (gi, grp) in groups.iter().enumerate() {
            if grp.is_vp_include || !grp.sarva_include_url.is_empty() || grp.vp_text.trim().is_empty() {
                continue;
            }
            if let Some(k) = self_repeat_key(&grp.vp_text) {
                occs_by_key.entry(k).or_default().push((c_fp.clone(), gi));
            }
        }
        parsed_files.insert(
            c_fp,
            ParsedHost {
                fm,
                tokens,
                groups,
                h_lvl,
                rel_parent,
            },
        );
    }

    let mut ordered_clusters: Vec<((String, String), Vec<(PathBuf, usize)>)> = occs_by_key
        .into_iter()
        .filter(|(k, occs)| existing_static.contains_key(k) || occs.len() >= 2)
        .collect();
    ordered_clusters.sort_by(|a, b| a.1[0].cmp(&b.1[0]));

    let mut host_replacements: BTreeMap<PathBuf, Vec<(usize, String, String, String)>> = BTreeMap::new();
    let mut changed_paths = Vec::new();
    let trees = iter_two_part_trees(avp_spec);

    for (key, occs) in ordered_clusters {
        let all_tika_lists: Vec<Vec<(String, String)>> = occs
            .iter()
            .map(|(fp, gi)| parsed_files[fp].groups[*gi].inline_tika_items.clone())
            .collect();
        let merged_tikas = merge_tika_item_lists(&all_tika_lists);

        let (unit_kind, vp_url, sarva_url) = if let Some((uk, sv_fp, vpu, svu)) = existing_static.get(&key) {
            if sv_fp.is_file() && !merged_tikas.is_empty() {
                let old_sv = fs::read_to_string(sv_fp).map_err(|e| e.to_string())?;
                let (sv_fm, sv_body) = split_frontmatter_verbatim(&old_sv);
                let existing_items: Vec<(String, String)> = split_top_level_chunks_for_cascade(&sv_body)
                    .into_iter()
                    .filter(|(d, _, _)| *d)
                    .map(|(_, t, b)| (t, b))
                    .collect();
                let combined_items = merge_tika_item_lists(&[existing_items, merged_tikas]);
                let new_sv_body = combined_items
                    .iter()
                    .map(|(t, b)| format_details_block(t, b, false))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                let fm_pref = if sv_fm.is_empty() {
                    String::new()
                } else {
                    format!("{}\n\n", sv_fm.trim_end())
                };
                let new_sv = format!("{fm_pref}{new_sv_body}\n");
                if new_sv != old_sv && !dry_run {
                    if !seeker::has_balanced_tags(&new_sv, false, false) {
                        return Err(format!("Unbalanced tags in existing AV-P sarva {}", sv_fp.display()));
                    }
                    fs::write(sv_fp, new_sv).map_err(|e| e.to_string())?;
                    changed_paths.push(sv_fp.to_string_lossy().into_owned());
                }
            }
            stats.linked_to_existing_static += 1;
            (uk.clone(), vpu.clone(), svu.clone())
        } else {
            let (fp0, gi0) = &occs[0];
            let host0 = &parsed_files[fp0];
            let grp0 = &host0.groups[*gi0];
            let unit_kind = if classify_unit_kind(&grp0.vp_text, &grp0.vp_summary, false) == "rk" {
                "rk"
            } else {
                "yajuh"
            };
            let tree_key = if unit_kind == "rk" { "rk_2part" } else { "yajuh_2part" };
            let (_, vp_dir_opt, sv_dir_opt, vp_pref, sv_pref) = trees
                .iter()
                .find(|t| t.0 == tree_key)
                .or_else(|| trees.first())
                .copied()
                .unwrap();
            let vp_dir_t = vp_dir_opt.ok_or("Missing AV-P vp_dir")?;
            let sv_dir_t = sv_dir_opt.ok_or("Missing AV-P sarva_dir")?;

            let num_str = format!("{:02}", gi0 + 1);
            let (title_txt, stem) = format_static_title_and_stem(&grp0.vp_text, &num_str, 3, 36, 40);
            let mut cand_rel = format!("{}/{num_str}_{stem}.md", host0.rel_parent);
            let mut suffix_n = 2usize;
            while used_rels.contains(&cand_rel) {
                cand_rel = format!("{}/{num_str}_{stem}_{suffix_n}.md", host0.rel_parent);
                suffix_n += 1;
            }
            used_rels.insert(cand_rel.clone());

            let vp_dest = vp_dir_t.join(&cand_rel);
            let sv_dest = sv_dir_t.join(&cand_rel);
            let vpu = format!("{vp_pref}/{cand_rel}");
            let svu = format!("{sv_pref}/{cand_rel}");
            let fm_hdr = format!("+++\ntitle = \"{title_txt}\"\nunicode_script = \"devanagari\"\n+++\n\n");
            let sarva_blocks_md = merged_tikas
                .iter()
                .map(|(t, b)| format_details_block(t, b, false))
                .collect::<Vec<_>>()
                .join("\n\n");
            if !dry_run {
                if let Some(p) = vp_dest.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                if let Some(p) = sv_dest.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::write(&vp_dest, format!("{fm_hdr}{}\n", grp0.vp_text.trim())).map_err(|e| e.to_string())?;
                let sv_tail = if sarva_blocks_md.is_empty() {
                    String::new()
                } else {
                    format!("{sarva_blocks_md}\n")
                };
                fs::write(&sv_dest, format!("{fm_hdr}{sv_tail}")).map_err(|e| e.to_string())?;
                changed_paths.push(vp_dest.to_string_lossy().into_owned());
                changed_paths.push(sv_dest.to_string_lossy().into_owned());
            }
            stats.promoted_new_static += 1;
            (unit_kind.to_string(), vpu, svu)
        };

        stats.self_repeat_clusters += 1;
        stats.self_repeat_callers += occs.len();
        for (fp, gi) in occs {
            host_replacements
                .entry(fp)
                .or_default()
                .push((gi, unit_kind.clone(), vp_url.clone(), sarva_url.clone()));
        }
    }

    for (c_fp, reps) in host_replacements {
        let host = parsed_files.get_mut(&c_fp).unwrap();
        for (gi, unit_kind, vp_url, sarva_url) in reps {
            let grp = &host.groups[gi];
            let (new_vp, new_tk) = render_host_include_pair(
                true,
                "",
                &format_vp_summary_with_kind("विश्वास-प्रस्तुतिः", &unit_kind),
                &vp_url,
                &sarva_url,
                "",
                host.h_lvl,
            );
            replace_group_tokens(&mut host.tokens, grp, new_vp.as_deref(), new_tk.as_deref(), true, false);
        }
        let rendered = render_tokens(&host.fm, &host.tokens);
        if !seeker::has_balanced_tags(&rendered, false, false) {
            return Err(format!("Unbalanced tags after AV-P self-repeat rewrite in {}", c_fp.display()));
        }
        if !dry_run {
            fs::write(&c_fp, rendered).map_err(|e| e.to_string())?;
        }
        changed_paths.push(c_fp.to_string_lossy().into_owned());
    }

    let hugo_base_str = hugo_base_dir.to_string_lossy().into_owned();
    if !changed_paths.is_empty() && !dry_run {
        let uniq: BTreeSet<String> = changed_paths.into_iter().collect();
        for p_str in &uniq {
            let fp = Path::new(p_str);
            if !fp.is_file() {
                continue;
            }
            let txt = fs::read_to_string(fp).unwrap_or_default();
            if !txt.contains("js_include") {
                continue;
            }
            if let Ok((new_txt, n)) =
                transformer::surgical_prefill_content(&txt, p_str, None, &hugo_base_str, false, false, true)
            {
                if n > 0 && new_txt != txt && seeker::has_balanced_tags(&new_txt, false, false) {
                    let _ = fs::write(fp, new_txt);
                }
            }
        }
        let root_strs: Vec<String> = caller_roots.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let ch_vec: Vec<String> = uniq.into_iter().collect();
        let _ = transformer::surgical_prefill_transitive(
            &root_strs,
            &ch_vec,
            &hugo_base_str,
            &[],
            false,
            true,
            true,
            6,
            false,
        );
    }

    Ok(stats)
}

pub struct PaippaladaDedupReport {
    pub cross_veda: StageCascadeStats,
    pub self_repeat: AvpSelfRepeatStats,
    pub single_caller_cleanup: Option<InlineStaticReport>,
}

pub fn run_paippalada_dedup(
    hugo_base_dir: Option<&Path>,
    dry_run: bool,
    run_single_caller_cleanup: bool,
) -> Result<PaippaladaDedupReport, String> {
    let base = hugo_base_dir.unwrap_or_else(|| Path::new(DEFAULT_HUGO_BASE));
    let base_str = base.to_string_lossy().into_owned();
    let specs = load_corpus_specs(None)?;
    let roots = build_paippalada_caller_roots(base, &specs);
    let cross_veda = run_stage_cascade(
        "AV-P",
        DEFAULT_UPSTREAM_TARGETS,
        &roots,
        &base_str,
        true,
        false,
        dry_run,
    )?;
    let self_repeat = dedup_avp_self_repeats(&specs["AV-P"], &roots, base, dry_run)?;
    let single_caller_cleanup = if run_single_caller_cleanup {
        let avp_static = base.join("vedAH/static");
        if avp_static.is_dir() {
            Some(inline_single_caller_veda_static(
                &[avp_static],
                Some(base),
                false,
                true,
                &base_str,
                dry_run,
            )?)
        } else {
            None
        }
    } else {
        None
    };
    Ok(PaippaladaDedupReport {
        cross_veda,
        self_repeat,
        single_caller_cleanup,
    })
}
