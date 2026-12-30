//! Parameterized multi-stage cross-Veda deduplication cascade (`VS -> RV/AV -> TS -> TB -> TK -> MS -> KS`)
//! ported from `doc_curation_projects/veda/dedup/cascade.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{parse_top_level_details, slice_chars};
use md_curation::content_processor::include::{seeker, transformer};
use md_curation::content_processor::section_helper;
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::accent::us_converter::{
    split_frontmatter_verbatim, to_us_accents_markdown, DEFAULT_US_PAUSES,
};
use crate::sanskrit::veda::block_parser::{
    format_details_block, format_vp_summary_with_kind, group_mantra_units,
    render_host_include_pair, render_js_include_stub, render_tokens, replace_group_tokens,
    tokenize_markdown_body, HostToken, HostTokenKind, MantraGroup,
};
use crate::sanskrit::veda::dedup::commentary_merger::{merge_tika_additions, similar_text};
use crate::sanskrit::veda::dedup::matcher::{
    classify_match, classify_unit_kind, looks_prose_brahmana, InvertedVedaIndex, TargetEntry,
};
use crate::sanskrit::veda::norm::{format_static_title_and_stem, is_no_patha_bheda, normalize_phonetic};
use crate::sanskrit::veda::targets::{load_corpus_specs, VedaCorpusSpec};
use crate::sanskrit::veda::vaajasaneyi_dedup::section_parser::{merge_vsk_hemistich_pair, VskSubBlock};

pub const DEFAULT_HUGO_BASE: &str = "/home/vvasuki/gitland/vishvAsa";

pub fn iter_md_files(dir_opt: Option<&Path>) -> Vec<PathBuf> {
    let Some(dir) = dir_opt else {
        return Vec::new();
    };
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut out: Vec<PathBuf> = WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let fn_s = e.path().file_name().and_then(|s| s.to_str()).unwrap_or("");
            e.file_type().is_file()
                && fn_s.ends_with(".md")
                && !matches!(fn_s, "_index.md" | "file_list.md")
        })
        .map(|e| e.into_path())
        .collect();
    out.sort();
    out
}

pub fn split_top_level_chunks_for_cascade(body: &str) -> Vec<(bool, String, String)> {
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

pub fn detect_heading_level(text: &str, spec: &VedaCorpusSpec) -> usize {
    if let Some(cap) = Regex::new(r#"(?i)newlevelforh1=["'](\d+)["']"#).unwrap().captures(text) {
        if let Ok(n) = cap[1].parse::<usize>() {
            return n;
        }
    }
    if spec.heading_level > 0 {
        return spec.heading_level;
    }
    if !section_helper::find_headings(text, 3, 3, false, false, true, false, true)
        .unwrap_or_default()
        .is_empty()
    {
        return 4;
    }
    if matches!(spec.name.as_str(), "VS-M" | "VS-K" | "SB-M" | "SB-K") {
        3
    } else {
        4
    }
}

fn spec_by_url<'a>(
    url: &str,
    all_specs: &'a BTreeMap<String, VedaCorpusSpec>,
) -> Option<&'a VedaCorpusSpec> {
    for sp in all_specs.values() {
        for pref in [
            &sp.vp_url_prefix,
            &sp.sarva_url_prefix,
            &sp.yajuh_vp_url,
            &sp.yajuh_sarva_url,
            &sp.yajuh_sarva_prastuti_url,
            &sp.brahmana_vp_url,
            &sp.brahmana_sarva_url,
            &sp.brahmana_sarva_prastuti_url,
        ] {
            if !pref.is_empty() && url.starts_with(&format!("{pref}/")) {
                return Some(sp);
            }
        }
    }
    None
}

pub fn iter_two_part_trees(
    sp: &VedaCorpusSpec,
) -> Vec<(&'static str, Option<&Path>, Option<&Path>, &str, &str)> {
    vec![
        ("rk_2part", sp.vp_dir.as_deref(), sp.sarva_dir.as_deref(), &sp.vp_url_prefix, &sp.sarva_url_prefix),
        ("yajuh_2part", sp.yajuh_vp_dir.as_deref(), sp.yajuh_sarva_dir.as_deref(), &sp.yajuh_vp_url, &sp.yajuh_sarva_url),
        ("brahmana_2part", sp.brahmana_vp_dir.as_deref(), sp.brahmana_sarva_dir.as_deref(), &sp.brahmana_vp_url, &sp.brahmana_sarva_url),
    ]
}

struct CombinedTreeSpec<'a> {
    comb_kind: &'static str,
    comb_dir: Option<&'a Path>,
    comb_url: &'a str,
    vp_dir: Option<&'a Path>,
    vp_url: &'a str,
    sarva_dir: Option<&'a Path>,
    sarva_url: &'a str,
}

fn iter_combined_trees(sp: &VedaCorpusSpec) -> Vec<CombinedTreeSpec<'_>> {
    vec![
        CombinedTreeSpec {
            comb_kind: "yajuh_combined",
            comb_dir: sp.yajuh_sarva_prastuti_dir.as_deref(),
            comb_url: &sp.yajuh_sarva_prastuti_url,
            vp_dir: sp.yajuh_vp_dir.as_deref(),
            vp_url: &sp.yajuh_vp_url,
            sarva_dir: sp.yajuh_sarva_dir.as_deref(),
            sarva_url: &sp.yajuh_sarva_url,
        },
        CombinedTreeSpec {
            comb_kind: "brahmana_combined",
            comb_dir: sp.brahmana_sarva_prastuti_dir.as_deref(),
            comb_url: &sp.brahmana_sarva_prastuti_url,
            vp_dir: sp.brahmana_vp_dir.as_deref(),
            vp_url: &sp.brahmana_vp_url,
            sarva_dir: sp.brahmana_sarva_dir.as_deref(),
            sarva_url: &sp.brahmana_sarva_url,
        },
    ]
}

fn has_any_static_dir(sp: &VedaCorpusSpec) -> bool {
    sp.sarva_dir.is_some()
        || sp.yajuh_sarva_dir.is_some()
        || sp.yajuh_sarva_prastuti_dir.is_some()
        || sp.brahmana_sarva_dir.is_some()
        || sp.brahmana_sarva_prastuti_dir.is_some()
}

fn has_only_core_mula_pp(tika_items: &[(String, String)]) -> bool {
    tika_items.iter().all(|(t, _)| {
        let s = t.trim();
        s.starts_with("मूलम्") || s.starts_with("पदपाठः") || s.starts_with("पद-पाठः")
    })
}

fn has_classical_vedic_accent(s: &str) -> bool {
    const ACCENTS: &[char] = &['\u{0952}', '\u{0951}', '\u{1cd6}', '\u{1cda}', '\u{1cdb}', '\u{1ce1}'];
    s.chars().any(|c| ACCENTS.contains(&c))
}

pub fn normalize_corpus_vp_us_accents(spec: &VedaCorpusSpec, dry_run: bool) -> Result<usize, String> {
    let mut changed = 0usize;
    let vp_roots: HashSet<&Path> = [
        spec.vp_dir.as_deref(),
        spec.yajuh_vp_dir.as_deref(),
        spec.brahmana_vp_dir.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let dirs = [
        spec.content_dir.as_deref(),
        spec.vp_dir.as_deref(),
        spec.yajuh_vp_dir.as_deref(),
        spec.yajuh_sarva_prastuti_dir.as_deref(),
        spec.brahmana_vp_dir.as_deref(),
        spec.brahmana_sarva_prastuti_dir.as_deref(),
    ];
    for root_opt in dirs {
        let Some(root) = root_opt else { continue };
        let is_pure_vp = vp_roots.contains(root);
        for fp in iter_md_files(Some(root)) {
            let raw = fs::read_to_string(&fp).map_err(|e| e.to_string())?;
            if !has_classical_vedic_accent(&raw) {
                continue;
            }
            let new_raw = if is_pure_vp {
                to_us_accents_markdown(&raw, DEFAULT_US_PAUSES, true, "")
            } else {
                let (fm, body) = split_frontmatter_verbatim(&raw);
                let mut tokens = tokenize_markdown_body(&body);
                let mut edited = false;
                for tok in &mut tokens {
                    if tok.kind == HostTokenKind::Details
                        && tok.title.starts_with("विश्वास-प्रस्तुतिः")
                        && has_classical_vedic_accent(&tok.body)
                    {
                        let conv = to_us_accents_markdown(&tok.body, DEFAULT_US_PAUSES, true, "")
                            .trim()
                            .to_string();
                        if conv != tok.body.trim() {
                            tok.body = conv;
                            tok.raw = format_details_block(&tok.title, &tok.body, tok.is_open);
                            edited = true;
                        }
                    }
                }
                if edited {
                    render_tokens(&fm, &tokens)
                } else {
                    raw.clone()
                }
            };
            if new_raw != raw {
                if !seeker::has_balanced_tags(&new_raw, false, false) {
                    return Err(format!("Unbalanced tags after US normalization in {}", fp.display()));
                }
                if !dry_run {
                    fs::write(&fp, new_raw).map_err(|e| e.to_string())?;
                }
                changed += 1;
            }
        }
    }
    Ok(changed)
}

fn is_short_pratika_fragment(text: &str) -> bool {
    let b = text.trim();
    let stripped = Regex::new(r"[।॥०-९0-9\s\.\u{2026}]").unwrap().replace_all(b, "");
    stripped.chars().count() < 22 || b.trim_end().ends_with("..") || b.trim_end().ends_with('…')
}

fn is_standalone_unwrap_title(title: &str) -> bool {
    let t = title.trim();
    t.starts_with("विस्वरपाठः") || t.starts_with("मूलम् (संशयास्पद")
}

fn filter_partial_inline_tika_items(
    items: &[(String, String)],
    target_sarva_text: &str,
    target_vp_text: &str,
) -> (Vec<(String, String)>, Vec<(String, String)>) {
    let mut target_by_title: HashMap<String, Vec<String>> = HashMap::new();
    let (_, tgt_body) = split_frontmatter_verbatim(target_sarva_text);
    for (is_det, ttl, inner) in split_top_level_chunks_for_cascade(&tgt_body) {
        if is_det {
            target_by_title.entry(ttl).or_default().push(inner);
        }
    }

    let raw_mula = items
        .iter()
        .find(|(t, _)| t.trim() == "मूलम्")
        .map(|(_, b)| b.trim().to_string())
        .unwrap_or_default();
    let valid_inline_mula = if !raw_mula.is_empty() && !is_short_pratika_fragment(&raw_mula) {
        raw_mula
    } else {
        String::new()
    };

    let re_ws = Regex::new(r"\s+").unwrap();
    let re_fn_ref = Regex::new(r"\[\d+\]").unwrap();
    let re_sayana_anuv = Regex::new(r"^अथ\s+\S+(?:\s+\S+)?\s*ऽनुवाकः\s*।?$").unwrap();
    let has_auth_en = ["Keith", "Griffith", "Whitney", "Eggeling", "Wilson"]
        .iter()
        .any(|k| target_by_title.contains_key(*k));

    let mut kept = Vec::new();
    let mut unwraps = Vec::new();
    for (title, body) in items {
        let t = title.trim();
        let b = body.trim();
        if b.is_empty() || matches!(t, "मूलम् (संयुक्तम्)" | "परिचयः") || t.starts_with("विस्तारः") {
            continue;
        }
        if is_standalone_unwrap_title(t) {
            unwraps.push((t.to_string(), b.to_string()));
            continue;
        }
        let collapsed = re_ws.replace_all(b, " ").trim().to_string();
        let ends_cut = b.trim_end().ends_with(['.', '…', ',', ';', '-', '—']) && b.trim_end().ends_with("..")
            || b.trim_end().ends_with(['…', ',', ';', '-', '—']);
        if t == "Keith" {
            if ends_cut || (has_auth_en && collapsed.chars().count() < 35) {
                continue;
            }
            if target_by_title
                .get("Keith")
                .is_some_and(|v| v.iter().any(|ex| similar_text(b, ex, 0.80)))
            {
                continue;
            }
        }
        if t == "Gemini 3.8 Flash" {
            let ends_term = b.trim_end().ends_with(['.', '!', '?', '।', '॥']);
            let incomplete = ends_cut || (collapsed.chars().count() < 35 && !ends_term);
            if incomplete && (has_auth_en || ends_cut) {
                continue;
            }
            if target_by_title
                .get("Gemini 3.8 Flash")
                .is_some_and(|v| v.iter().any(|ex| similar_text(b, ex, 0.80)))
            {
                continue;
            }
        }
        if matches!(t, "मूलम्" | "पदपाठः" | "पद-पाठः" | "पद-पाठः (यान्त्रिकः)")
            || t.starts_with("पदपाठः - ")
            || t.starts_with("पद-पाठः - ")
        {
            if is_short_pratika_fragment(b) {
                continue;
            }
            let check_text = if !valid_inline_mula.is_empty() && t != "मूलम्" {
                &valid_inline_mula
            } else {
                b
            };
            let check_clean = re_fn_ref.replace_all(check_text, "");
            if (t == "मूलम्" || !valid_inline_mula.is_empty()) && !target_vp_text.is_empty() {
                let (ok, _, _) = classify_match(
                    &check_clean,
                    &normalize_phonetic(&check_clean, false, true),
                    target_vp_text,
                    &normalize_phonetic(target_vp_text, false, true),
                    true,
                    12,
                    12,
                    0.70,
                    false,
                );
                if !ok {
                    continue;
                }
            }
        }
        if t == "सायण-टीका" && re_sayana_anuv.is_match(&collapsed) {
            continue;
        }
        kept.push((t.to_string(), b.to_string()));
    }
    (kept, unwraps)
}

pub fn sweep_partial_inline_tikas(
    spec: &VedaCorpusSpec,
    all_specs: &BTreeMap<String, VedaCorpusSpec>,
    hugo_base_dir: &str,
    dry_run: bool,
    allow_same_corpus: bool,
    prefill_inserted: bool,
) -> Result<(usize, Vec<String>, BTreeSet<PathBuf>), String> {
    let mut swept = 0usize;
    let mut files_touched = Vec::new();
    let mut sarva_touched = BTreeSet::new();
    let re_strip_tags = Regex::new(r"</?(?:div|details|summary)[^>]*>").unwrap();
    let re_fn_ref = Regex::new(r"\[\d+\]").unwrap();

    let mut work_files = iter_md_files(spec.content_dir.as_deref());
    work_files.extend(iter_md_files(spec.yajuh_sarva_prastuti_dir.as_deref()));
    work_files.extend(iter_md_files(spec.brahmana_sarva_prastuti_dir.as_deref()));

    for fp in work_files {
        let raw = fs::read_to_string(&fp).map_err(|e| e.to_string())?;
        if !raw.contains("सर्वाष् टीकाः") || !raw.contains("js_include") {
            continue;
        }
        let (fm, body) = split_frontmatter_verbatim(&raw);
        let mut tokens = tokenize_markdown_body(&body);
        let groups = group_mantra_units(&tokens);
        let h_lvl = detect_heading_level(&raw, spec);
        let mut edited = false;
        let mut inserted_urls: HashSet<String> = HashSet::new();
        let fp_str = fp.to_string_lossy().into_owned();

        for grp in groups {
            if grp.inline_tika_idx.is_none() || grp.inline_tika_items.is_empty() {
                continue;
            }
            let target_url = if !grp.sarva_include_url.is_empty() {
                grp.sarva_include_url.clone()
            } else if grp.is_vp_include {
                grp.vp_include_url.replacen("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/", 1)
            } else {
                String::new()
            };
            if target_url.is_empty() {
                continue;
            }
            let Some(target_spec) = spec_by_url(&target_url, all_specs) else {
                continue;
            };
            if !allow_same_corpus && target_spec.name == spec.name {
                continue;
            }
            let Some(sarva_fp_str) = seeker::resolve_include_file_path(&target_url, hugo_base_dir, Some(&fp_str)) else {
                continue;
            };
            let sarva_fp = PathBuf::from(&sarva_fp_str);
            if !sarva_fp.is_file() {
                continue;
            }

            let vp_url = target_url.replacen("/sarvASh_TIkAH/", "/vishvAsa-prastutiH/", 1);
            let vp_fp_str = seeker::resolve_include_file_path(&vp_url, hugo_base_dir, Some(&fp_str));
            let inline_mula = grp
                .inline_tika_items
                .iter()
                .find(|(t, _)| t.trim() == "मूलम्")
                .map(|(_, b)| b.clone())
                .unwrap_or_default();
            let full_inline_mula = if !inline_mula.is_empty() && !is_short_pratika_fragment(&inline_mula) {
                inline_mula
            } else {
                String::new()
            };
            let cmp_text = if !grp.vp_text.is_empty() {
                &grp.vp_text
            } else {
                &full_inline_mula
            };
            let mut target_vp = String::new();
            let mut exact_reading = grp.is_vp_include;

            if let Some(ref vp_s) = vp_fp_str {
                let vp_p = Path::new(vp_s);
                if vp_p.is_file() {
                    let vp_raw = fs::read_to_string(vp_p).map_err(|e| e.to_string())?;
                    target_vp = re_strip_tags
                        .replace_all(&split_frontmatter_verbatim(&vp_raw).1, "")
                        .trim()
                        .to_string();
                    if !cmp_text.is_empty() && !target_vp.is_empty() {
                        if grp.is_vp_include && !full_inline_mula.is_empty() {
                            let mula_clean = re_fn_ref.replace_all(&full_inline_mula, "");
                            let (ok_align, _, _) = classify_match(
                                &mula_clean,
                                &normalize_phonetic(&mula_clean, false, true),
                                &target_vp,
                                &normalize_phonetic(&target_vp, false, true),
                                true,
                                12,
                                12,
                                0.70,
                                false,
                            );
                            if !ok_align {
                                continue;
                            }
                        }
                        exact_reading = if !grp.vp_text.is_empty() {
                            is_no_patha_bheda(cmp_text, &target_vp)
                        } else {
                            true
                        };
                    }
                }
            }

            let old_sarva = fs::read_to_string(&sarva_fp).map_err(|e| e.to_string())?;
            let (kept_items, standalone_unwraps) =
                filter_partial_inline_tika_items(&grp.inline_tika_items, &old_sarva, &target_vp);

            if !standalone_unwraps.is_empty() && kept_items.is_empty() && grp.sarva_include_idx.is_none() {
                let unwrap_md = standalone_unwraps
                    .iter()
                    .map(|(t, b)| format_details_block(t, b, false))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                replace_group_tokens(&mut tokens, &grp, None, Some(&unwrap_md), true, false);
                swept += 1;
                edited = true;
                continue;
            }

            if !kept_items.is_empty() {
                let new_sarva = merge_tika_additions(
                    &old_sarva,
                    target_spec,
                    &[(spec, exact_reading, &kept_items, &fp_str)],
                    hugo_base_dir,
                    &sarva_fp_str,
                );
                if new_sarva != old_sarva {
                    if !seeker::has_balanced_tags(&new_sarva, false, false) {
                        return Err(format!("Tag imbalance in {}", sarva_fp.display()));
                    }
                    if !dry_run {
                        fs::write(&sarva_fp, new_sarva).map_err(|e| e.to_string())?;
                    }
                    sarva_touched.insert(sarva_fp.clone());
                }
            }

            let mut new_stub: Option<String> = if grp.sarva_include_idx.is_none() {
                let (_, stub_opt) = render_host_include_pair(
                    exact_reading,
                    "",
                    "",
                    &vp_url,
                    &target_url,
                    "",
                    h_lvl,
                );
                inserted_urls.insert(target_url.clone());
                stub_opt
            } else {
                None
            };
            if !standalone_unwraps.is_empty() {
                let unwrap_md = standalone_unwraps
                    .iter()
                    .map(|(t, b)| format_details_block(t, b, false))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                new_stub = Some(match new_stub {
                    Some(s) => format!("{s}\n\n{unwrap_md}"),
                    None => unwrap_md,
                });
            }
            replace_group_tokens(&mut tokens, &grp, None, new_stub.as_deref(), true, false);
            swept += 1;
            edited = true;
        }

        if edited {
            let mut new_raw = render_tokens(&fm, &tokens);
            if !seeker::has_balanced_tags(&new_raw, false, false) {
                return Err(format!("Tag imbalance after sweep in {}", fp.display()));
            }
            if !dry_run && prefill_inserted && !inserted_urls.is_empty() {
                let pat = format!(
                    "^(?:{})$",
                    inserted_urls
                        .iter()
                        .map(|u| regex::escape(u))
                        .collect::<Vec<_>>()
                        .join("|")
                );
                let flt = transformer::UrlFilter::Pattern(&pat);
                if let Ok((pref, n_pref)) = transformer::surgical_prefill_content(
                    &new_raw,
                    &fp_str,
                    Some(&flt),
                    hugo_base_dir,
                    false,
                    false,
                    true,
                ) {
                    if n_pref > 0 && seeker::has_balanced_tags(&pref, false, false) {
                        new_raw = pref;
                    }
                }
            }
            if !dry_run {
                fs::write(&fp, new_raw).map_err(|e| e.to_string())?;
            }
            files_touched.push(fp_str);
        }
    }
    Ok((swept, files_touched, sarva_touched))
}

fn resolve_own_sarva_for_url(sp: &VedaCorpusSpec, sarva_url: &str) -> Option<(PathBuf, &'static str, String)> {
    if sarva_url.is_empty() {
        return None;
    }
    let candidates = [
        ("rk", sp.sarva_dir.as_deref(), &sp.sarva_url_prefix),
        ("brahmana", sp.brahmana_sarva_dir.as_deref(), &sp.brahmana_sarva_url),
        ("yajuh", sp.yajuh_sarva_dir.as_deref(), &sp.yajuh_sarva_url),
    ];
    for (ukind, sdir_opt, pref) in candidates {
        let Some(sdir) = sdir_opt else { continue };
        if pref.is_empty() {
            continue;
        }
        let pref_slash = format!("{}/", pref.trim_end_matches('/'));
        if let Some(rel) = sarva_url.strip_prefix(&pref_slash) {
            let sfp = sdir.join(rel);
            if sfp.is_file() {
                return Some((sfp, ukind, rel.to_string()));
            }
        }
    }
    None
}

fn resolve_two_part_dirs(
    sp: &VedaCorpusSpec,
    unit_kind: &str,
) -> Option<(PathBuf, PathBuf, String, String, &'static str)> {
    if unit_kind == "rk" {
        if let (Some(vp), Some(sv)) = (&sp.vp_dir, &sp.sarva_dir) {
            return Some((
                vp.clone(),
                sv.clone(),
                sp.vp_url_prefix.clone(),
                sp.sarva_url_prefix.clone(),
                "rk_2part",
            ));
        }
    }
    if unit_kind == "brahmana" {
        if let Some(sv) = &sp.brahmana_sarva_dir {
            let vp = sp
                .brahmana_vp_dir
                .clone()
                .unwrap_or_else(|| sv.parent().unwrap().join("vishvAsa-prastutiH"));
            let vp_u = if !sp.brahmana_vp_url.is_empty() {
                sp.brahmana_vp_url.clone()
            } else {
                let base = sp.brahmana_sarva_url.rsplit_once('/').map(|x| x.0).unwrap_or("");
                format!("{base}/vishvAsa-prastutiH")
            };
            return Some((vp, sv.clone(), vp_u, sp.brahmana_sarva_url.clone(), "brahmana_2part"));
        }
    }
    let sarva_dir = sp.yajuh_sarva_dir.as_ref().or(sp.sarva_dir.as_ref());
    let sarva_pref = if sp.yajuh_sarva_dir.is_some() {
        &sp.yajuh_sarva_url
    } else {
        &sp.sarva_url_prefix
    };
    let Some(sv) = sarva_dir else {
        let sv_b = sp.brahmana_sarva_dir.as_ref()?;
        let vp_b = sp
            .brahmana_vp_dir
            .clone()
            .unwrap_or_else(|| sv_b.parent().unwrap().join("vishvAsa-prastutiH"));
        let vp_u = if !sp.brahmana_vp_url.is_empty() {
            sp.brahmana_vp_url.clone()
        } else {
            let base = sp.brahmana_sarva_url.rsplit_once('/').map(|x| x.0).unwrap_or("");
            format!("{base}/vishvAsa-prastutiH")
        };
        return Some((vp_b, sv_b.clone(), vp_u, sp.brahmana_sarva_url.clone(), "brahmana_2part"));
    };
    if sp.sarva_dir.as_ref() == Some(sv) {
        let vp = sp.vp_dir.as_ref()?;
        return Some((
            vp.clone(),
            sv.clone(),
            sp.vp_url_prefix.clone(),
            sarva_pref.clone(),
            "rk_2part",
        ));
    }
    let vp = sp
        .yajuh_vp_dir
        .clone()
        .unwrap_or_else(|| sv.parent().unwrap().join("vishvAsa-prastutiH"));
    let vp_u = if !sp.yajuh_vp_url.is_empty() {
        sp.yajuh_vp_url.clone()
    } else {
        let base = sarva_pref.rsplit_once('/').map(|x| x.0).unwrap_or("");
        format!("{base}/vishvAsa-prastutiH")
    };
    Some((vp, sv.clone(), vp_u, sarva_pref.clone(), "yajuh_2part"))
}

fn infer_unit_kind_for_match(
    ent: &TargetEntry,
    vp_text: &str,
    vp_summary: &str,
    default_brahmana: bool,
) -> &'static str {
    match ent.kind.as_str() {
        "rk_2part" => "rk",
        "brahmana_2part" | "brahmana_combined" => "brahmana",
        "yajuh_2part" | "yajuh_combined" => "yajuh",
        _ => classify_unit_kind(vp_text, vp_summary, default_brahmana),
    }
}

pub type InlineHostSlot = (String, PathBuf, usize);

pub fn build_target_index(
    target_names: &[&str],
    all_specs: &BTreeMap<String, VedaCorpusSpec>,
    include_inline_content: bool,
) -> (InvertedVedaIndex, HashMap<String, InlineHostSlot>) {
    let mut entries = Vec::new();
    let mut inline_hosts: HashMap<String, InlineHostSlot> = HashMap::new();
    let re_strip = Regex::new(r"</?(?:div|details|summary)[^>]*>").unwrap();

    for &name in target_names {
        let Some(sp) = all_specs.get(name) else { continue };
        for (kind, vp_root_opt, sarva_root_opt, vp_pref, sarva_pref) in iter_two_part_trees(sp) {
            let (Some(vp_root), Some(sarva_root)) = (vp_root_opt, sarva_root_opt) else {
                continue;
            };
            for vp_fp in iter_md_files(Some(vp_root)) {
                let Ok(rel_p) = vp_fp.strip_prefix(vp_root) else { continue };
                let rel = rel_p.to_string_lossy().replace('\\', "/");
                let sarva_fp = sarva_root.join(&rel);
                if !sarva_fp.is_file() {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&vp_fp) else { continue };
                let (_, body) = split_frontmatter_verbatim(&raw);
                if body.contains("js_include") {
                    continue;
                }
                let vp_clean = re_strip.replace_all(&body, "").trim().to_string();
                let pb = normalize_phonetic(&vp_clean, false, true);
                if pb.chars().count() < 16 {
                    continue;
                }
                entries.push(TargetEntry {
                    corpus: name.to_string(),
                    kind: kind.to_string(),
                    rel: rel.clone(),
                    vp: vp_clean,
                    pb,
                    vp_path: vp_fp.to_string_lossy().into_owned(),
                    sarva_path: sarva_fp.to_string_lossy().into_owned(),
                    vp_url: format!("{vp_pref}/{rel}"),
                    sarva_url: format!("{sarva_pref}/{rel}"),
                    combined_url: String::new(),
                    av_inline: false,
                    is_yantra_svara: false,
                    host_path: String::new(),
                    slot_key: String::new(),
                });
            }
        }

        for comb in iter_combined_trees(sp) {
            let Some(comb_dir) = comb.comb_dir else { continue };
            for y_fp in iter_md_files(Some(comb_dir)) {
                let Ok(raw) = fs::read_to_string(&y_fp) else { continue };
                let (_, body) = split_frontmatter_verbatim(&raw);
                let chunks = split_top_level_chunks_for_cascade(&body);
                let vps: Vec<(String, String)> = chunks
                    .iter()
                    .filter(|(d, t, _)| *d && t.starts_with("विश्वास-प्रस्तुतिः"))
                    .map(|(_, t, b)| (t.clone(), b.clone()))
                    .collect();
                let has_av = chunks.iter().any(|(d, t, _)| *d && t.contains("अवतारिका"));
                if vps.len() != 1 || has_av || body.contains("____") || vps[0].0.contains("यन्त्र-स्वरः") {
                    continue;
                }
                let vp_clean = vps[0].1.trim().to_string();
                let pb = normalize_phonetic(&vp_clean, false, true);
                if pb.chars().count() < 20 {
                    continue;
                }
                let Ok(rel_p) = y_fp.strip_prefix(comb_dir) else { continue };
                let rel = rel_p.to_string_lossy().replace('\\', "/");
                entries.push(TargetEntry {
                    corpus: name.to_string(),
                    kind: comb.comb_kind.to_string(),
                    rel: rel.clone(),
                    vp: vp_clean,
                    pb,
                    vp_path: y_fp.to_string_lossy().into_owned(),
                    sarva_path: y_fp.to_string_lossy().into_owned(),
                    vp_url: String::new(),
                    sarva_url: String::new(),
                    combined_url: format!("{}/{rel}", comb.comb_url),
                    av_inline: false,
                    is_yantra_svara: false,
                    host_path: String::new(),
                    slot_key: String::new(),
                });
            }
        }

        if include_inline_content && has_any_static_dir(sp) {
            if let Some(c_dir) = sp.content_dir.as_deref() {
                let brahmana_capable =
                    sp.brahmana_sarva_prastuti_dir.is_some() || sp.brahmana_sarva_dir.is_some();
                for c_fp in iter_md_files(Some(c_dir)) {
                    let Ok(raw) = fs::read_to_string(&c_fp) else { continue };
                    let (_, body) = split_frontmatter_verbatim(&raw);
                    let tokens = tokenize_markdown_body(&body);
                    let Ok(rel_c) = c_fp.strip_prefix(c_dir) else { continue };
                    let rel_c_s = rel_c.to_string_lossy().replace('\\', "/");
                    for (g_idx, grp) in group_mantra_units(&tokens).into_iter().enumerate() {
                        if grp.is_vp_include
                            || grp.vp_text.trim().is_empty()
                            || grp.vp_summary.contains("यन्त्र-स्वरः")
                        {
                            continue;
                        }
                        let own_sarva = if !grp.sarva_include_url.is_empty() {
                            let res = resolve_own_sarva_for_url(sp, &grp.sarva_include_url);
                            if res.is_none() {
                                continue;
                            }
                            res
                        } else {
                            None
                        };
                        let pb = normalize_phonetic(&grp.vp_text, false, true);
                        let pb_len = pb.chars().count();
                        if brahmana_capable {
                            if pb_len < 22 {
                                continue;
                            }
                        } else if pb_len < 24 || looks_prose_brahmana(&grp.vp_text, pb_len, &grp.vp_summary) {
                            continue;
                        }
                        let rel = own_sarva
                            .as_ref()
                            .map(|x| x.2.clone())
                            .unwrap_or_else(|| rel_c_s.clone());
                        let skey = format!("{name}:{rel_c_s}:{g_idx}");
                        inline_hosts.insert(skey.clone(), (name.to_string(), c_fp.clone(), g_idx));
                        entries.push(TargetEntry {
                            corpus: name.to_string(),
                            kind: if own_sarva.is_some() {
                                "inline_vp_shared_sarva".to_string()
                            } else {
                                "inline".to_string()
                            },
                            rel,
                            vp: grp.vp_text,
                            pb,
                            vp_path: if own_sarva.is_some() {
                                String::new()
                            } else {
                                c_fp.to_string_lossy().into_owned()
                            },
                            sarva_path: own_sarva
                                .as_ref()
                                .map(|x| x.0.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            vp_url: String::new(),
                            sarva_url: if own_sarva.is_some() {
                                grp.sarva_include_url
                            } else {
                                String::new()
                            },
                            combined_url: String::new(),
                            av_inline: false,
                            is_yantra_svara: false,
                            host_path: c_fp.to_string_lossy().into_owned(),
                            slot_key: skey,
                        });
                    }
                }
            }
        }
    }
    (InvertedVedaIndex::new(entries, target_names), inline_hosts)
}

pub struct UrlCallerIndex {
    pub by_url: HashMap<String, BTreeSet<PathBuf>>,
}

impl UrlCallerIndex {
    pub fn build(caller_roots: &[PathBuf]) -> Self {
        let mut by_url: HashMap<String, BTreeSet<PathBuf>> = HashMap::new();
        for root in caller_roots {
            if !root.exists() {
                continue;
            }
            for ent in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
                let fp = ent.path();
                if !ent.file_type().is_file() || fp.extension().and_then(|s| s.to_str()) != Some("md") {
                    continue;
                }
                let Ok(txt) = fs::read_to_string(fp) else { continue };
                if !txt.contains("js_include") {
                    continue;
                }
                for blk in seeker::parse_js_includes(&txt, true, None, None, true, true).unwrap_or_default() {
                    if blk.url.starts_with('/') {
                        by_url.entry(blk.url).or_default().insert(fp.to_path_buf());
                    }
                }
            }
        }
        Self { by_url }
    }

    pub fn files_for(&self, url: &str) -> Vec<PathBuf> {
        self.by_url
            .get(url)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn has_other_refs(&self, url: &str, exclude_prefix: Option<&Path>) -> bool {
        let Some(set) = self.by_url.get(url) else {
            return false;
        };
        set.iter()
            .any(|fp| exclude_prefix.is_none_or(|ep| !fp.starts_with(ep)))
    }
}

fn rewrite_url_across_callers(
    old_url: &str,
    new_url: Option<&str>,
    replacement_html: Option<&str>,
    url_index: &mut UrlCallerIndex,
    dry_run: bool,
) -> Result<Vec<String>, String> {
    let mut touched = Vec::new();
    let url_rx = format!("^{}$", regex::escape(old_url));
    let candidates = url_index.files_for(old_url);
    for fp in candidates {
        if !fp.is_file() {
            continue;
        }
        let txt = fs::read_to_string(&fp).map_err(|e| e.to_string())?;
        if !txt.contains(old_url) {
            continue;
        }
        let mut new_txt = txt.clone();
        let mut added_urls = Vec::new();
        if let Some(rep_html) = replacement_html {
            let mut spans: Vec<(usize, usize)> =
                seeker::parse_js_includes(&txt, true, Some(&url_rx), None, false, true)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|b| (b.start, b.end))
                    .collect();
            spans.sort_by(|a, b| b.0.cmp(&a.0));
            let mut chars: Vec<char> = txt.chars().collect();
            for (a, e) in spans {
                chars.splice(a..e, rep_html.chars());
            }
            new_txt = chars.into_iter().collect();
            added_urls = seeker::parse_js_includes(rep_html, true, None, None, true, true)
                .unwrap_or_default()
                .into_iter()
                .map(|b| b.url)
                .collect();
        } else if let Some(nu) = new_url {
            new_txt = transformer::replace_js_includes(
                &txt,
                &|blk| {
                    let mut attrs = seeker::parse_open_tag_attrs(&blk.open_tag);
                    seeker::set_tag_attr(&mut attrs, "url", Some(nu));
                    let map = CharMap::new(&txt);
                    let body_raw = slice_chars(&txt, &map, blk.body_start(), blk.body_end());
                    Some(format!("{}{}</div>", seeker::format_open_tag(&attrs), body_raw))
                },
                true,
                Some(&url_rx),
                None,
                false,
                false,
                false,
            )
            .map_err(|e| e.to_string())?;
            added_urls.push(nu.to_string());
        }
        if new_txt != txt {
            if !seeker::has_balanced_tags(&new_txt, false, false) {
                return Err(format!("Unbalanced tags after rewriting {old_url} in {}", fp.display()));
            }
            if !dry_run {
                fs::write(&fp, new_txt).map_err(|e| e.to_string())?;
                if let Some(s) = url_index.by_url.get_mut(old_url) {
                    s.remove(&fp);
                }
                for au in added_urls {
                    url_index.by_url.entry(au).or_default().insert(fp.clone());
                }
            }
            touched.push(fp.to_string_lossy().into_owned());
        }
    }
    Ok(touched)
}

fn split_combined_yajuh_target(
    ent: &mut TargetEntry,
    sp: &VedaCorpusSpec,
    url_index: &mut UrlCallerIndex,
    dry_run: bool,
    downstream_shares_vp: bool,
) -> Result<Vec<String>, String> {
    let is_br = ent.kind == "brahmana_combined";
    let eff_kind = if is_br { "brahmana" } else { "yajuh" };
    let (comb_dir, comb_url, vp_cfg_dir, vp_cfg_url, sarva_cfg_dir, sarva_cfg_url) = if is_br {
        (
            sp.brahmana_sarva_prastuti_dir.as_ref().unwrap(),
            &sp.brahmana_sarva_prastuti_url,
            sp.brahmana_vp_dir.as_ref(),
            &sp.brahmana_vp_url,
            sp.brahmana_sarva_dir.as_ref().unwrap(),
            &sp.brahmana_sarva_url,
        )
    } else {
        (
            sp.yajuh_sarva_prastuti_dir.as_ref().unwrap(),
            &sp.yajuh_sarva_prastuti_url,
            sp.yajuh_vp_dir.as_ref(),
            &sp.yajuh_vp_url,
            sp.yajuh_sarva_dir.as_ref().unwrap(),
            &sp.yajuh_sarva_url,
        )
    };
    let src_fp = PathBuf::from(&ent.vp_path);
    let rel = &ent.rel;
    let vp_out_dir = vp_cfg_dir
        .cloned()
        .unwrap_or_else(|| comb_dir.parent().unwrap().join("vishvAsa-prastutiH"));
    let vp_out_url = if !vp_cfg_url.is_empty() {
        vp_cfg_url.clone()
    } else {
        format!(
            "{}/vishvAsa-prastutiH",
            comb_url.rsplit_once('/').map(|x| x.0).unwrap_or("")
        )
    };
    let vp_dest = vp_out_dir.join(rel);
    let sarva_dest = sarva_cfg_dir.join(rel);
    let vp_url = format!("{vp_out_url}/{rel}");
    let sarva_url = format!("{sarva_cfg_url}/{rel}");

    let existing_callers = url_index.files_for(&ent.combined_url);
    let keep_2part_vp = existing_callers.len() + usize::from(downstream_shares_vp) >= 2;
    let mut touched = Vec::new();

    if src_fp.is_file() {
        let raw = fs::read_to_string(&src_fp).map_err(|e| e.to_string())?;
        let (fm, body) = split_frontmatter_verbatim(&raw);
        let chunks = split_top_level_chunks_for_cascade(&body);
        let mut vp_summary = "विश्वास-प्रस्तुतिः".to_string();
        let mut vp_body = String::new();
        let mut tika_inner = String::new();
        for (d, t, b) in chunks {
            if d && t.starts_with("विश्वास-प्रस्तुतिः") {
                vp_summary = t;
                vp_body = b;
            } else if d && t == "सर्वाष् टीकाः" {
                tika_inner = b;
            }
        }
        let fm_pref = if fm.is_empty() {
            String::new()
        } else {
            format!("{}\n\n", fm.trim_end())
        };
        if !dry_run {
            if let Some(p) = sarva_dest.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::write(&sarva_dest, format!("{fm_pref}{tika_inner}\n")).map_err(|e| e.to_string())?;
            if keep_2part_vp {
                if let Some(p) = vp_dest.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::write(&vp_dest, format!("{fm_pref}{vp_body}\n")).map_err(|e| e.to_string())?;
            }
        }
        let h_lvl = detect_heading_level("", sp);
        let (vp_stub, tk_stub) = if keep_2part_vp {
            render_host_include_pair(true, "", "", &vp_url, &sarva_url, "", h_lvl)
        } else {
            render_host_include_pair(
                false,
                &vp_body,
                &format_vp_summary_with_kind(&vp_summary, eff_kind),
                "",
                &sarva_url,
                "",
                h_lvl,
            )
        };
        let rep_html = format!("{}\n{}", vp_stub.unwrap_or_default(), tk_stub.unwrap_or_default());
        touched = rewrite_url_across_callers(&ent.combined_url, None, Some(&rep_html), url_index, dry_run)?;
        if !dry_run && !url_index.has_other_refs(&ent.combined_url, None) {
            let _ = fs::remove_file(&src_fp);
        }
    }

    ent.kind = if keep_2part_vp {
        if is_br { "brahmana_2part" } else { "yajuh_2part" }
    } else {
        "inline_vp_shared_sarva"
    }
    .to_string();
    ent.vp_path = if keep_2part_vp {
        vp_dest.to_string_lossy().into_owned()
    } else {
        String::new()
    };
    ent.sarva_path = sarva_dest.to_string_lossy().into_owned();
    ent.vp_url = if keep_2part_vp { vp_url } else { String::new() };
    ent.sarva_url = sarva_url;
    ent.combined_url.clear();
    if !keep_2part_vp && !existing_callers.is_empty() {
        ent.host_path = existing_callers[0].to_string_lossy().into_owned();
    }
    Ok(touched)
}

#[allow(clippy::too_many_arguments)]
fn promote_inline_target(
    ent: &mut TargetEntry,
    is_exact: bool,
    all_specs: &BTreeMap<String, VedaCorpusSpec>,
    inline_hosts: &HashMap<String, InlineHostSlot>,
    url_index: &mut UrlCallerIndex,
    is_rk_like: bool,
    dry_run: bool,
    prefer_2part: bool,
    unit_kind: Option<&str>,
    share_vp: bool,
) -> Result<Vec<String>, String> {
    let (sp_name, host_fp, g_idx) = &inline_hosts[&ent.slot_key];
    let sp = &all_specs[sp_name];
    let raw = fs::read_to_string(host_fp).map_err(|e| e.to_string())?;
    let (fm, body) = split_frontmatter_verbatim(&raw);
    let mut tokens = tokenize_markdown_body(&body);
    let grps = group_mantra_units(&tokens);
    let grp = grps
        .get(*g_idx)
        .filter(|g| !g.is_vp_include && normalize_phonetic(&g.vp_text, false, true) == ent.pb)
        .or_else(|| {
            grps.iter()
                .find(|g| !g.is_vp_include && normalize_phonetic(&g.vp_text, false, true) == ent.pb)
        })
        .ok_or_else(|| format!("Lost inline group in {}", host_fp.display()))?
        .clone();

    let c_dir = sp.content_dir.as_ref().unwrap();
    let rel_parent = host_fp
        .strip_prefix(c_dir)
        .map_err(|e| e.to_string())?
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/");
    let num_str = format!("{:02}", g_idx + 1);
    let (title_txt, mut stem) = format_static_title_and_stem(&grp.vp_text, &num_str, 3, 36, 40);
    if stem == "mantraH" && !ent.rel.is_empty() {
        stem = ent.rel.replace('/', "_").replace(".md", "");
    }
    let rel = format!("{rel_parent}/{num_str}_{stem}.md");
    let title_line = format!("+++\ntitle = \"{title_txt}\"\nunicode_script = \"devanagari\"\n+++\n\n");
    let h_lvl = detect_heading_level(&raw, sp);
    let sarva_blocks_md = grp
        .inline_tika_items
        .iter()
        .map(|(t, b)| format_details_block(t, b, false))
        .collect::<Vec<_>>()
        .join("\n\n");
    let extract_vp = is_exact && share_vp && !grp.vp_text.contains("[[");
    let eff_kind = unit_kind.unwrap_or(if is_rk_like { "rk" } else { "yajuh" });
    let use_rk = eff_kind == "rk" && sp.vp_dir.is_some() && sp.sarva_dir.is_some();
    let use_br = !use_rk
        && eff_kind == "brahmana"
        && (sp.brahmana_sarva_prastuti_dir.is_some() || sp.brahmana_sarva_dir.is_some());
    let (comb_dir_opt, comb_url_pref) = if use_br {
        (sp.brahmana_sarva_prastuti_dir.as_ref(), &sp.brahmana_sarva_prastuti_url)
    } else {
        (sp.yajuh_sarva_prastuti_dir.as_ref(), &sp.yajuh_sarva_prastuti_url)
    };

    if !use_rk && extract_vp && comb_dir_opt.is_some() && !prefer_2part {
        let dest = comb_dir_opt.unwrap().join(&rel);
        if !dry_run {
            if let Some(p) = dest.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let vp_hdr = if grp.vp_summary.trim().is_empty() {
                "विश्वास-प्रस्तुतिः"
            } else {
                grp.vp_summary.trim()
            };
            let combined_md = format!(
                "{}\n\n{}",
                format_details_block(vp_hdr, &grp.vp_text, true),
                format_details_block("सर्वाष् टीकाः", &sarva_blocks_md, false)
            );
            fs::write(&dest, format!("{title_line}{combined_md}\n")).map_err(|e| e.to_string())?;
        }
        let comb_url = format!("{comb_url_pref}/{rel}");
        let (new_vp, new_tk) = render_host_include_pair(true, "", "", "", "", &comb_url, h_lvl);
        replace_group_tokens(&mut tokens, &grp, new_vp.as_deref(), new_tk.as_deref(), true, false);
        let rendered = render_tokens(&fm, &tokens);
        if !seeker::has_balanced_tags(&rendered, false, false) {
            return Err(format!("Unbalanced tags after promotion in {}", host_fp.display()));
        }
        if !dry_run {
            fs::write(host_fp, rendered).map_err(|e| e.to_string())?;
            url_index.by_url.entry(comb_url.clone()).or_default().insert(host_fp.clone());
        }
        ent.kind = if use_br { "brahmana_combined" } else { "yajuh_combined" }.to_string();
        ent.vp_path = dest.to_string_lossy().into_owned();
        ent.sarva_path = ent.vp_path.clone();
        ent.combined_url = comb_url;
        return Ok(vec![host_fp.to_string_lossy().into_owned()]);
    }

    let (vp_dir, sarva_dir, vp_pref, sarva_pref, out_kind) =
        resolve_two_part_dirs(sp, eff_kind).ok_or("Missing two-part dirs")?;
    let vp_dest = vp_dir.join(&rel);
    let sarva_dest = sarva_dir.join(&rel);
    let vp_url = format!("{vp_pref}/{rel}");
    let sarva_url = format!("{sarva_pref}/{rel}");

    if !dry_run {
        if let Some(p) = sarva_dest.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(&sarva_dest, format!("{title_line}{sarva_blocks_md}\n")).map_err(|e| e.to_string())?;
        if extract_vp {
            if let Some(p) = vp_dest.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::write(&vp_dest, format!("{title_line}{}\n", grp.vp_text.trim())).map_err(|e| e.to_string())?;
        }
    }

    let (new_vp, new_tk) = if !extract_vp {
        let sum = format_vp_summary_with_kind(
            if grp.vp_summary.is_empty() { "विश्वास-प्रस्तुतिः" } else { &grp.vp_summary },
            eff_kind,
        );
        render_host_include_pair(false, &grp.vp_text, &sum, "", &sarva_url, "", h_lvl)
    } else {
        render_host_include_pair(true, "", "", &vp_url, &sarva_url, "", h_lvl)
    };
    replace_group_tokens(&mut tokens, &grp, new_vp.as_deref(), new_tk.as_deref(), true, false);
    let rendered = render_tokens(&fm, &tokens);
    if !seeker::has_balanced_tags(&rendered, false, false) {
        return Err(format!("Unbalanced tags after promotion in {}", host_fp.display()));
    }
    if !dry_run {
        fs::write(host_fp, rendered).map_err(|e| e.to_string())?;
        if extract_vp {
            url_index.by_url.entry(vp_url.clone()).or_default().insert(host_fp.clone());
        }
        url_index.by_url.entry(sarva_url.clone()).or_default().insert(host_fp.clone());
    }
    ent.kind = if extract_vp { out_kind } else { "inline_vp_shared_sarva" }.to_string();
    ent.vp_path = if extract_vp {
        vp_dest.to_string_lossy().into_owned()
    } else {
        String::new()
    };
    ent.sarva_path = sarva_dest.to_string_lossy().into_owned();
    ent.vp_url = if extract_vp { vp_url } else { String::new() };
    ent.sarva_url = sarva_url;
    Ok(vec![host_fp.to_string_lossy().into_owned()])
}

fn promote_inline_vp_to_2part(
    ent: &mut TargetEntry,
    all_specs: &BTreeMap<String, VedaCorpusSpec>,
    inline_hosts: &HashMap<String, InlineHostSlot>,
    url_index: &mut UrlCallerIndex,
    dry_run: bool,
    unit_kind: &str,
) -> Result<Vec<String>, String> {
    let Some((sp_name, host_fp, g_idx)) = inline_hosts.get(&ent.slot_key) else {
        return Ok(Vec::new());
    };
    let sp = &all_specs[sp_name];
    let raw = fs::read_to_string(host_fp).map_err(|e| e.to_string())?;
    let (fm, body) = split_frontmatter_verbatim(&raw);
    let mut tokens = tokenize_markdown_body(&body);
    let grps = group_mantra_units(&tokens);
    let Some(grp) = grps
        .get(*g_idx)
        .filter(|g| !g.is_vp_include && normalize_phonetic(&g.vp_text, false, true) == ent.pb)
        .or_else(|| {
            grps.iter()
                .find(|g| !g.is_vp_include && normalize_phonetic(&g.vp_text, false, true) == ent.pb)
        })
        .cloned()
    else {
        return Ok(Vec::new());
    };
    if grp.vp_text.contains("[[") {
        return Ok(Vec::new());
    }
    let own = resolve_own_sarva_for_url(sp, &ent.sarva_url);
    let eff_kind = own.as_ref().map(|x| x.1).unwrap_or(unit_kind);
    let Some((vp_dir, sarva_dir, vp_pref, _, out_kind)) = resolve_two_part_dirs(sp, eff_kind) else {
        return Ok(Vec::new());
    };
    let sarva_fp = PathBuf::from(&ent.sarva_path);
    let rel = own
        .map(|x| x.2)
        .unwrap_or_else(|| {
            sarva_fp
                .strip_prefix(&sarva_dir)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default()
        });
    let vp_dest = vp_dir.join(&rel);
    let vp_url = format!("{vp_pref}/{rel}");
    let (title_txt, _) = format_static_title_and_stem(&grp.vp_text, &format!("{:02}", g_idx + 1), 3, 36, 40);
    let sarva_title = fs::read_to_string(&sarva_fp)
        .ok()
        .and_then(|s| {
            Regex::new(r#"(?m)^title\s*=\s*"([^"]*)""#)
                .unwrap()
                .captures(&s)
                .map(|c| c[1].to_string())
        })
        .unwrap_or_default();
    let final_title = if sarva_title.is_empty() { title_txt } else { sarva_title };
    let title_line = format!("+++\ntitle = \"{final_title}\"\nunicode_script = \"devanagari\"\n+++\n\n");
    if !dry_run {
        if let Some(p) = vp_dest.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(&vp_dest, format!("{title_line}{}\n", grp.vp_text.trim())).map_err(|e| e.to_string())?;
    }
    let h_lvl = detect_heading_level(&raw, sp);
    let vp_stub = render_js_include_stub(&vp_url, Some("विश्वास-प्रस्तुतिः"), false, None, h_lvl);
    replace_group_tokens(&mut tokens, &grp, Some(&vp_stub), None, false, false);
    let rendered = render_tokens(&fm, &tokens);
    if !seeker::has_balanced_tags(&rendered, false, false) {
        return Err(format!("Unbalanced tags after 2-part VP promotion in {}", host_fp.display()));
    }
    if !dry_run {
        fs::write(host_fp, rendered).map_err(|e| e.to_string())?;
        url_index.by_url.entry(vp_url.clone()).or_default().insert(host_fp.clone());
    }
    ent.kind = out_kind.to_string();
    ent.vp_path = vp_dest.to_string_lossy().into_owned();
    ent.vp_url = vp_url;
    Ok(vec![host_fp.to_string_lossy().into_owned()])
}

#[derive(Debug, Clone, Default)]
pub struct StageCascadeStats {
    pub stage: String,
    pub us_fixed: usize,
    pub partial_swept: usize,
    pub static_exact: usize,
    pub static_variant: usize,
    pub static_deleted: usize,
    pub content_exact: usize,
    pub content_variant: usize,
    pub promoted_targets: usize,
}

fn clear_group_tokens(tokens: &mut [HostToken], grp: &MantraGroup) {
    let mut idxs: Vec<usize> = grp.vp_token_idx.into_iter().collect();
    idxs.extend(grp.tika_token_indices.iter().copied());
    for i in idxs {
        tokens[i] = HostToken {
            kind: HostTokenKind::Text,
            raw: String::new(),
            title: String::new(),
            body: String::new(),
            url: String::new(),
            is_open: false,
        };
        if i + 1 < tokens.len()
            && tokens[i + 1].kind == HostTokenKind::Text
            && tokens[i + 1].raw.trim().is_empty()
        {
            tokens[i + 1].raw.clear();
        }
    }
}

fn group_gap_clean(tokens: &[HostToken], g0: &MantraGroup, g1: &MantraGroup) -> bool {
    let end0 = g0
        .vp_token_idx
        .into_iter()
        .chain(g0.tika_token_indices.iter().copied())
        .max()
        .map(|i| i + 1)
        .unwrap_or(0);
    let start1 = g1.vp_token_idx.unwrap_or(tokens.len());
    for tok in &tokens[end0.min(start1)..start1] {
        if tok.kind != HostTokenKind::Text
            || tok.raw.contains("____")
            || !section_helper::find_headings(&tok.raw, 2, 6, false, false, true, false, true)
                .unwrap_or_default()
                .is_empty()
        {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub fn run_stage_cascade(
    src_name: &str,
    target_names: &[&str],
    caller_roots: &[PathBuf],
    hugo_base_dir: &str,
    include_inline_targets: bool,
    allow_self_static: bool,
    dry_run: bool,
) -> Result<StageCascadeStats, String> {
    let all_specs = load_corpus_specs(None)?;
    let src_spec = all_specs
        .get(src_name)
        .ok_or_else(|| format!("Unknown source corpus: {src_name}"))?;
    let us_fixed = normalize_corpus_vp_us_accents(src_spec, dry_run)?;
    let (partial_swept, files_touched, sarva_touched) =
        sweep_partial_inline_tikas(src_spec, &all_specs, hugo_base_dir, dry_run, true, true)?;

    let (mut index, inline_hosts) =
        build_target_index(target_names, &all_specs, include_inline_targets);
    let mut url_index = UrlCallerIndex::build(caller_roots);
    let mut changed_paths: Vec<String> = files_touched;
    changed_paths.extend(sarva_touched.into_iter().map(|p| p.to_string_lossy().into_owned()));

    let mut stats = StageCascadeStats {
        stage: format!("{src_name} -> {}", target_names.join("/")),
        us_fixed,
        partial_swept,
        ..Default::default()
    };

    let by_vp_url: HashMap<String, usize> = index
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.vp_url.is_empty())
        .map(|(i, e)| (e.vp_url.clone(), i))
        .collect();
    let re_strip_tags = Regex::new(r"</?(?:div|details|summary)[^>]*>").unwrap();
    let re_wrap_url = Regex::new(r#"url=["']([^"']+)["']"#).unwrap();
    let re_ws = Regex::new(r"\s+").unwrap();

    if !(allow_self_static && target_names.contains(&src_name)) {
        for (tree_kind, vp_dir_opt, sarva_dir_opt, vp_pref, sarva_pref) in iter_two_part_trees(src_spec) {
            let (Some(vp_dir), Some(sarva_dir)) = (vp_dir_opt, sarva_dir_opt) else {
                continue;
            };
            for vp_fp in iter_md_files(Some(vp_dir)) {
                let rel = vp_fp.strip_prefix(vp_dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                let sarva_fp = sarva_dir.join(&rel);
                if !sarva_fp.is_file() {
                    continue;
                }
                let vp_raw = split_frontmatter_verbatim(&fs::read_to_string(&vp_fp).map_err(|e| e.to_string())?).1;
                let mut is_vp_wrapper = false;
                let mut is_rk_like = tree_kind == "rk_2part";
                let (ent_idx, is_exact_init) = if vp_raw.contains("js_include") {
                    let Some(wrap_idx) = re_wrap_url.captures(&vp_raw).and_then(|c| by_vp_url.get(&c[1]).copied()) else {
                        continue;
                    };
                    is_vp_wrapper = true;
                    let src_sarva_chk = fs::read_to_string(&sarva_fp).map_err(|e| e.to_string())?;
                    let pat = format!(
                        r"(?s)<details><summary>मूलम्(?:\s*-\s*{})?</summary>\s*(.*?)\s*</details>",
                        regex::escape(&src_spec.shakha_label)
                    );
                    let exact = if let Some(cap) = Regex::new(&pat).unwrap().captures(&src_sarva_chk) {
                        let m_us = sanscript::accent::to_us_accents(&cap[1], &sanscript::accent::UsAccentParams::default());
                        normalize_phonetic(&m_us, true, true) == normalize_phonetic(&index.entries[wrap_idx].vp, true, true)
                    } else {
                        true
                    };
                    (wrap_idx, exact)
                } else {
                    let vp_text = re_strip_tags.replace_all(&vp_raw, "").trim().to_string();
                    is_rk_like = if src_name != "EK" {
                        tree_kind == "rk_2part"
                    } else {
                        vp_text.trim().contains('\n')
                    };
                    let Some((ei, _, ex)) = index.find_best(
                        &vp_text,
                        if is_rk_like { "ऋक्" } else { "" },
                        src_name,
                        &rel,
                        true,
                        "",
                        matches!(src_name, "SB-M" | "SB-K"),
                        allow_self_static,
                    ) else {
                        continue;
                    };
                    (ei, ex)
                };

                let src_vp_url = format!("{vp_pref}/{rel}");
                let src_sarva_url = format!("{sarva_pref}/{rel}");
                let vp_set: HashSet<PathBuf> = url_index.files_for(&src_vp_url).into_iter().collect();
                let sv_set: HashSet<PathBuf> = url_index.files_for(&src_sarva_url).into_iter().collect();
                let has_vp_only_callers = !vp_set.difference(&sv_set).next().is_none();

                let mut ent_snapshot = index.entries[ent_idx].clone();
                if ent_snapshot.kind == "inline" {
                    let tgt_br = all_specs[&ent_snapshot.corpus].brahmana_sarva_prastuti_dir.is_some()
                        || all_specs[&ent_snapshot.corpus].brahmana_sarva_dir.is_some();
                    let ukind = classify_unit_kind(&ent_snapshot.vp, if is_rk_like { "ऋक्" } else { "" }, tgt_br);
                    let prom = promote_inline_target(
                        &mut ent_snapshot,
                        is_exact_init,
                        &all_specs,
                        &inline_hosts,
                        &mut url_index,
                        ukind == "rk",
                        dry_run,
                        has_vp_only_callers,
                        Some(ukind),
                        is_exact_init,
                    )?;
                    changed_paths.extend(prom);
                    stats.promoted_targets += 1;
                } else if ent_snapshot.kind == "inline_vp_shared_sarva"
                    && is_exact_init
                    && inline_hosts.contains_key(&ent_snapshot.slot_key)
                {
                    let tgt_br = all_specs[&ent_snapshot.corpus].brahmana_sarva_prastuti_dir.is_some()
                        || all_specs[&ent_snapshot.corpus].brahmana_sarva_dir.is_some();
                    let ukind = classify_unit_kind(&ent_snapshot.vp, if is_rk_like { "ऋक्" } else { "" }, tgt_br);
                    let prom = promote_inline_vp_to_2part(
                        &mut ent_snapshot,
                        &all_specs,
                        &inline_hosts,
                        &mut url_index,
                        dry_run,
                        ukind,
                    )?;
                    if !prom.is_empty() {
                        changed_paths.extend(prom);
                        stats.promoted_targets += 1;
                    }
                } else if matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined")
                    && (!is_exact_init || has_vp_only_callers)
                {
                    let tgt_sp = all_specs[&ent_snapshot.corpus].clone();
                    let split_ch = split_combined_yajuh_target(
                        &mut ent_snapshot,
                        &tgt_sp,
                        &mut url_index,
                        dry_run,
                        is_exact_init,
                    )?;
                    changed_paths.extend(split_ch);
                }
                index.entries[ent_idx] = ent_snapshot.clone();

                let src_sarva_raw = fs::read_to_string(&sarva_fp).map_err(|e| e.to_string())?;
                let tika_items: Vec<(String, String)> =
                    split_top_level_chunks_for_cascade(&split_frontmatter_verbatim(&src_sarva_raw).1)
                        .into_iter()
                        .filter(|(d, _, _)| *d)
                        .map(|(_, t, b)| (t, b))
                        .collect();
                if !ent_snapshot.sarva_url.is_empty()
                    && src_sarva_raw.contains(&ent_snapshot.sarva_url)
                    && tika_items.is_empty()
                {
                    continue;
                }
                let target_sarva_fp = PathBuf::from(&ent_snapshot.sarva_path);
                let sarva_fp_str = sarva_fp.to_string_lossy().into_owned();
                if matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined") && is_exact_init {
                    let comb_raw = fs::read_to_string(&target_sarva_fp).map_err(|e| e.to_string())?;
                    let (c_fm, c_body) = split_frontmatter_verbatim(&comb_raw);
                    let mut c_toks = tokenize_markdown_body(&c_body);
                    for c_tok in &mut c_toks {
                        if c_tok.kind == HostTokenKind::Details && c_tok.title == "सर्वाष् टीकाः" {
                            let merged = merge_tika_additions(
                                &c_tok.body,
                                &all_specs[&ent_snapshot.corpus],
                                &[(src_spec, true, &tika_items, &sarva_fp_str)],
                                hugo_base_dir,
                                "",
                            );
                            c_tok.body = merged.trim().to_string();
                            c_tok.raw = format_details_block("सर्वाष् टीकाः", &c_tok.body, false);
                        }
                    }
                    if !dry_run {
                        fs::write(&target_sarva_fp, render_tokens(&c_fm, &c_toks)).map_err(|e| e.to_string())?;
                    }
                    changed_paths.push(target_sarva_fp.to_string_lossy().into_owned());
                    let h_lvl = detect_heading_level("", src_spec);
                    let rep = format!(
                        "<div class=\"js_include\" includetitle=\"false\" newlevelforh1=\"{h_lvl}\" unfilled url=\"{}\"></div>",
                        ent_snapshot.combined_url
                    );
                    changed_paths.extend(rewrite_url_across_callers(&src_vp_url, None, Some(&rep), &mut url_index, dry_run)?);
                    changed_paths.extend(rewrite_url_across_callers(&src_sarva_url, None, Some(""), &mut url_index, dry_run)?);
                } else if target_sarva_fp.is_file() {
                    let old_t = fs::read_to_string(&target_sarva_fp).map_err(|e| e.to_string())?;
                    let tsp_str = target_sarva_fp.to_string_lossy().into_owned();
                    let new_t = merge_tika_additions(
                        &old_t,
                        &all_specs[&ent_snapshot.corpus],
                        &[(src_spec, is_exact_init, &tika_items, &sarva_fp_str)],
                        hugo_base_dir,
                        &tsp_str,
                    );
                    if new_t != old_t {
                        if !seeker::has_balanced_tags(&new_t, false, false) {
                            return Err(format!("Unbalanced tags in {}", target_sarva_fp.display()));
                        }
                        if !dry_run {
                            fs::write(&target_sarva_fp, new_t).map_err(|e| e.to_string())?;
                        }
                        changed_paths.push(tsp_str);
                    }
                    changed_paths.extend(rewrite_url_across_callers(&src_sarva_url, Some(&ent_snapshot.sarva_url), None, &mut url_index, dry_run)?);
                    if (is_exact_init || is_vp_wrapper) && !ent_snapshot.vp_url.is_empty() {
                        changed_paths.extend(rewrite_url_across_callers(&src_vp_url, Some(&ent_snapshot.vp_url), None, &mut url_index, dry_run)?);
                    }
                }
                let eff_exact = (is_exact_init || is_vp_wrapper)
                    && (matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined")
                        || !ent_snapshot.vp_url.is_empty());
                if eff_exact {
                    stats.static_exact += 1;
                    if !dry_run {
                        if !url_index.has_other_refs(&src_sarva_url, None) && sarva_fp.is_file() {
                            let _ = fs::remove_file(&sarva_fp);
                            stats.static_deleted += 1;
                        }
                        if !url_index.has_other_refs(&src_vp_url, None) && vp_fp.is_file() {
                            let _ = fs::remove_file(&vp_fp);
                            stats.static_deleted += 1;
                        }
                    }
                } else {
                    stats.static_variant += 1;
                    if !dry_run && !url_index.has_other_refs(&src_sarva_url, None) && sarva_fp.is_file() {
                        let _ = fs::remove_file(&sarva_fp);
                        stats.static_deleted += 1;
                    }
                }
            }
        }

        // Combined yajuH / brAhmaNam tree migration.
        for comb in iter_combined_trees(src_spec) {
            let Some(comb_dir) = comb.comb_dir else { continue };
            for y_fp in iter_md_files(Some(comb_dir)) {
                let raw = fs::read_to_string(&y_fp).map_err(|e| e.to_string())?;
                let (fm, body) = split_frontmatter_verbatim(&raw);
                let chunks = split_top_level_chunks_for_cascade(&body);
                let vp_pairs: Vec<(String, String)> = chunks
                    .iter()
                    .filter(|(d, t, _)| *d && t.starts_with("विश्वास-प्रस्तुतिः"))
                    .map(|(_, t, b)| (t.clone(), b.clone()))
                    .collect();
                let mut tk_items: Vec<(String, String)> = Vec::new();
                for (d, t, b) in &chunks {
                    if *d && t == "सर्वाष् टीकाः" {
                        for (_, _, kt, kb) in parse_top_level_details(b, false).unwrap_or_default() {
                            tk_items.push((kt.trim().to_string(), kb.trim().to_string()));
                        }
                    }
                }
                let has_av = chunks.iter().any(|(d, t, _)| *d && t.contains("अवतारिका"));
                if vp_pairs.len() != 1 || has_av || body.contains("____") {
                    continue;
                }
                let rel = y_fp.strip_prefix(comb_dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                let Some((ent_idx, _, is_exact)) = index.find_best(
                    &vp_pairs[0].1,
                    "",
                    src_name,
                    &rel,
                    true,
                    "",
                    matches!(src_name, "SB-M" | "SB-K"),
                    false,
                ) else {
                    continue;
                };
                let shares_vp = is_exact && !vp_pairs[0].1.contains("[[");
                let mut ent_snapshot = index.entries[ent_idx].clone();
                if ent_snapshot.kind == "inline" {
                    let tgt_br = all_specs[&ent_snapshot.corpus].brahmana_sarva_prastuti_dir.is_some()
                        || all_specs[&ent_snapshot.corpus].brahmana_sarva_dir.is_some();
                    let ukind = classify_unit_kind(&ent_snapshot.vp, "", tgt_br);
                    changed_paths.extend(promote_inline_target(
                        &mut ent_snapshot,
                        is_exact,
                        &all_specs,
                        &inline_hosts,
                        &mut url_index,
                        ukind == "rk",
                        dry_run,
                        false,
                        Some(ukind),
                        shares_vp,
                    )?);
                    stats.promoted_targets += 1;
                } else if ent_snapshot.kind == "inline_vp_shared_sarva"
                    && shares_vp
                    && inline_hosts.contains_key(&ent_snapshot.slot_key)
                {
                    let tgt_br = all_specs[&ent_snapshot.corpus].brahmana_sarva_prastuti_dir.is_some()
                        || all_specs[&ent_snapshot.corpus].brahmana_sarva_dir.is_some();
                    let ukind = classify_unit_kind(&ent_snapshot.vp, "", tgt_br);
                    let prom = promote_inline_vp_to_2part(
                        &mut ent_snapshot,
                        &all_specs,
                        &inline_hosts,
                        &mut url_index,
                        dry_run,
                        ukind,
                    )?;
                    if !prom.is_empty() {
                        changed_paths.extend(prom);
                        stats.promoted_targets += 1;
                    }
                } else if matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined") && !shares_vp {
                    let tgt_sp = all_specs[&ent_snapshot.corpus].clone();
                    changed_paths.extend(split_combined_yajuh_target(
                        &mut ent_snapshot,
                        &tgt_sp,
                        &mut url_index,
                        dry_run,
                        false,
                    )?);
                }
                index.entries[ent_idx] = ent_snapshot.clone();

                let old_url = format!("{}/{rel}", comb.comb_url);
                let h_lvl = detect_heading_level("", src_spec);
                let target_fp = PathBuf::from(&ent_snapshot.sarva_path);
                let y_fp_str = y_fp.to_string_lossy().into_owned();
                if target_fp.is_file()
                    && matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined")
                    && shares_vp
                {
                    let comb_raw = fs::read_to_string(&target_fp).map_err(|e| e.to_string())?;
                    let (c_fm, c_body) = split_frontmatter_verbatim(&comb_raw);
                    let mut c_toks = tokenize_markdown_body(&c_body);
                    for c_tok in &mut c_toks {
                        if c_tok.kind == HostTokenKind::Details && c_tok.title == "सर्वाष् टीकाः" {
                            c_tok.body = merge_tika_additions(
                                &c_tok.body,
                                &all_specs[&ent_snapshot.corpus],
                                &[(src_spec, true, &tk_items, &y_fp_str)],
                                hugo_base_dir,
                                "",
                            )
                            .trim()
                            .to_string();
                            c_tok.raw = format_details_block("सर्वाष् टीकाः", &c_tok.body, false);
                        }
                    }
                    if !dry_run {
                        fs::write(&target_fp, render_tokens(&c_fm, &c_toks)).map_err(|e| e.to_string())?;
                    }
                    changed_paths.push(target_fp.to_string_lossy().into_owned());
                    let rep = format!(
                        "<div class=\"js_include\" includetitle=\"false\" newlevelforh1=\"{h_lvl}\" unfilled url=\"{}\"></div>",
                        ent_snapshot.combined_url
                    );
                    changed_paths.extend(rewrite_url_across_callers(&old_url, None, Some(&rep), &mut url_index, dry_run)?);
                    stats.static_exact += 1;
                } else if matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined") && shares_vp {
                    stats.static_exact += 1;
                } else {
                    if target_fp.is_file() {
                        let old_t = fs::read_to_string(&target_fp).map_err(|e| e.to_string())?;
                        let tfp_str = target_fp.to_string_lossy().into_owned();
                        let new_t = merge_tika_additions(
                            &old_t,
                            &all_specs[&ent_snapshot.corpus],
                            &[(src_spec, is_exact, &tk_items, &y_fp_str)],
                            hugo_base_dir,
                            &tfp_str,
                        );
                        if new_t != old_t {
                            if !seeker::has_balanced_tags(&new_t, false, false) {
                                return Err(format!("Unbalanced tags in {}", target_fp.display()));
                            }
                            if !dry_run {
                                fs::write(&target_fp, new_t).map_err(|e| e.to_string())?;
                            }
                            changed_paths.push(tfp_str);
                        }
                    }
                    let eff_exact = is_exact && !ent_snapshot.vp_url.is_empty() && !vp_pairs[0].1.contains("[[");
                    let (vp_stub, tk_stub) = if eff_exact {
                        stats.static_exact += 1;
                        render_host_include_pair(true, "", "", &ent_snapshot.vp_url, &ent_snapshot.sarva_url, "", h_lvl)
                    } else {
                        stats.static_variant += 1;
                        let callers = url_index.files_for(&old_url);
                        if callers.len() >= 2 && !vp_pairs[0].1.contains("[[") {
                            let vp_out_dir = comb
                                .vp_dir
                                .map(Path::to_path_buf)
                                .unwrap_or_else(|| comb_dir.parent().unwrap().join("vishvAsa-prastutiH"));
                            let vp_out_url = if !comb.vp_url.is_empty() {
                                comb.vp_url.to_string()
                            } else {
                                format!(
                                    "{}/vishvAsa-prastutiH",
                                    comb.comb_url.rsplit_once('/').map(|x| x.0).unwrap_or("")
                                )
                            };
                            let vp_dest = vp_out_dir.join(&rel);
                            if !dry_run {
                                if let Some(p) = vp_dest.parent() {
                                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                                }
                                let fm_pref = if fm.is_empty() { String::new() } else { format!("{}\n\n", fm.trim_end()) };
                                fs::write(&vp_dest, format!("{fm_pref}{}\n", vp_pairs[0].1)).map_err(|e| e.to_string())?;
                            }
                            render_host_include_pair(true, "", "", &format!("{vp_out_url}/{rel}"), &ent_snapshot.sarva_url, "", h_lvl)
                        } else {
                            let uk = if comb.comb_kind == "brahmana_combined" { "brahmana" } else { "yajuh" };
                            render_host_include_pair(
                                false,
                                &vp_pairs[0].1,
                                &format_vp_summary_with_kind(&vp_pairs[0].0, uk),
                                "",
                                &ent_snapshot.sarva_url,
                                "",
                                h_lvl,
                            )
                        }
                    };
                    let rep = format!("{}\n{}", vp_stub.unwrap_or_default(), tk_stub.unwrap_or_default());
                    changed_paths.extend(rewrite_url_across_callers(&old_url, None, Some(&rep), &mut url_index, dry_run)?);
                }
                if !dry_run && !url_index.has_other_refs(&old_url, None) && y_fp.is_file() {
                    let _ = fs::remove_file(&y_fp);
                    stats.static_deleted += 1;
                }
            }
        }
    }

    // 2. Match remaining unlinked src content blocks.
    let mut host_work_items: Vec<(PathBuf, PathBuf)> = Vec::new();
    if let Some(c_dir) = src_spec.content_dir.as_deref() {
        for p in iter_md_files(Some(c_dir)) {
            host_work_items.push((p, c_dir.to_path_buf()));
        }
    }
    for comb in iter_combined_trees(src_spec) {
        let Some(comb_dir) = comb.comb_dir else { continue };
        for p in iter_md_files(Some(comb_dir)) {
            let Ok(raw_chk) = fs::read_to_string(&p) else { continue };
            if raw_chk.contains("____")
                || raw_chk.contains("अवतारिका")
                || raw_chk.matches("विश्वास-प्रस्तुतिः").count() != 1
            {
                host_work_items.push((p, comb_dir.to_path_buf()));
            }
        }
    }

    for (c_fp, base_root) in host_work_items {
        let raw = fs::read_to_string(&c_fp).map_err(|e| e.to_string())?;
        let (fm, body) = split_frontmatter_verbatim(&raw);
        let mut tokens = tokenize_markdown_body(&body);
        let groups = group_mantra_units(&tokens);
        let h_lvl = detect_heading_level(&raw, src_spec);
        let c_rel = c_fp.strip_prefix(&base_root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        let c_fp_str = c_fp.to_string_lossy().into_owned();
        let mut edited = false;
        let mut gi = 0usize;

        while gi < groups.len() {
            let grp = &groups[gi];
            if grp.is_vp_include || !grp.sarva_include_url.is_empty() || grp.vp_text.trim().is_empty() {
                gi += 1;
                continue;
            }
            let mut merged_pair = false;
            let mut use_vp = grp.vp_text.clone();
            let mut use_sum = grp.vp_summary.clone();
            let mut use_tikas = grp.inline_tika_items.clone();
            let mut hit = index.find_best(
                &use_vp,
                &use_sum,
                src_name,
                &c_rel,
                true,
                &c_fp_str,
                matches!(src_name, "SB-M" | "SB-K"),
                allow_self_static,
            );

            if src_name == "VS-K" && gi + 1 < groups.len() {
                let g1 = &groups[gi + 1];
                if !g1.is_vp_include
                    && g1.sarva_include_url.is_empty()
                    && !g1.vp_text.trim().is_empty()
                    && g1.av_token_idx.is_none()
                    && group_gap_clean(&tokens, grp, g1)
                {
                    let comb_vp = format!("{}  \n{}", grp.vp_text.trim(), g1.vp_text.trim());
                    if let Some(pair_hit) = index.find_best(&comb_vp, "VS-K", "VS-K", "", true, &c_fp_str, false, false) {
                        let comb_len = normalize_phonetic(&comb_vp, false, true).chars().count();
                        let g0_len = normalize_phonetic(&grp.vp_text, false, true).chars().count();
                        let tgt_len = index.entries[pair_hit.0].pb.chars().count();
                        if hit.is_none() || comb_len.abs_diff(tgt_len) + 10 < g0_len.abs_diff(tgt_len) {
                            let (b_merged, _) = merge_vsk_hemistich_pair(
                                &VskSubBlock {
                                    vp: grp.vp_text.clone(),
                                    tika_blocks: grp.inline_tika_items.clone(),
                                    ..Default::default()
                                },
                                &VskSubBlock {
                                    vp: g1.vp_text.clone(),
                                    tika_blocks: g1.inline_tika_items.clone(),
                                    ..Default::default()
                                },
                                None,
                            );
                            use_vp = b_merged.vp;
                            use_sum = "विश्वास-प्रस्तुतिः".to_string();
                            use_tikas = b_merged.tika_blocks;
                            hit = Some(pair_hit);
                            merged_pair = true;
                        }
                    }
                }
            }

            let Some((ent_idx, _, mut is_exact)) = hit else {
                gi += 1;
                continue;
            };
            let mut ent_snapshot = index.entries[ent_idx].clone();
            if (matches!(src_name, "SB-M" | "SB-K") || matches!(ent_snapshot.corpus.as_str(), "SB-M" | "SB-K"))
                && (use_vp.contains("[[") || ent_snapshot.vp.contains("[["))
            {
                is_exact = re_ws.replace_all(use_vp.trim(), " ") == re_ws.replace_all(ent_snapshot.vp.trim(), " ");
            }
            if allow_self_static && ent_snapshot.corpus == src_name {
                let default_br = src_spec.brahmana_sarva_prastuti_dir.is_some() || src_spec.brahmana_sarva_dir.is_some();
                let uk_self = classify_unit_kind(&use_vp, &use_sum, default_br);
                if !is_exact || (!matches!(uk_self, "rk" | "yajuh") && !has_only_core_mula_pp(&use_tikas)) {
                    gi += 1;
                    continue;
                }
            }

            let downstream_shares_vp = is_exact && !use_vp.contains("[[");
            if ent_snapshot.kind == "inline" {
                let tgt_sp = &all_specs[&ent_snapshot.corpus];
                let tgt_br = tgt_sp.brahmana_sarva_prastuti_dir.is_some() || tgt_sp.brahmana_sarva_dir.is_some();
                let ukind = if tgt_br {
                    classify_unit_kind(&ent_snapshot.vp, if use_sum.contains("ऋक्") { "ऋक्" } else { "" }, tgt_br)
                } else if use_sum.contains("ऋक्") || use_vp.trim().contains('\n') || ent_snapshot.vp.trim().contains('\n') {
                    "rk"
                } else {
                    "yajuh"
                };
                changed_paths.extend(promote_inline_target(
                    &mut ent_snapshot,
                    is_exact,
                    &all_specs,
                    &inline_hosts,
                    &mut url_index,
                    ukind == "rk",
                    dry_run,
                    false,
                    Some(ukind),
                    downstream_shares_vp,
                )?);
                stats.promoted_targets += 1;
            } else if ent_snapshot.kind == "inline_vp_shared_sarva"
                && downstream_shares_vp
                && inline_hosts.contains_key(&ent_snapshot.slot_key)
            {
                let tgt_sp = &all_specs[&ent_snapshot.corpus];
                let tgt_br = tgt_sp.brahmana_sarva_prastuti_dir.is_some() || tgt_sp.brahmana_sarva_dir.is_some();
                let ukind = if tgt_br {
                    classify_unit_kind(&ent_snapshot.vp, if use_sum.contains("ऋक्") { "ऋक्" } else { "" }, tgt_br)
                } else if use_sum.contains("ऋक्") || use_vp.trim().contains('\n') || ent_snapshot.vp.trim().contains('\n') {
                    "rk"
                } else {
                    "yajuh"
                };
                let prom = promote_inline_vp_to_2part(
                    &mut ent_snapshot,
                    &all_specs,
                    &inline_hosts,
                    &mut url_index,
                    dry_run,
                    ukind,
                )?;
                if !prom.is_empty() {
                    changed_paths.extend(prom);
                    stats.promoted_targets += 1;
                }
            } else if matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined") && !downstream_shares_vp {
                let old_comb_url = ent_snapshot.combined_url.clone();
                let tgt_sp = all_specs[&ent_snapshot.corpus].clone();
                changed_paths.extend(split_combined_yajuh_target(
                    &mut ent_snapshot,
                    &tgt_sp,
                    &mut url_index,
                    dry_run,
                    false,
                )?);
                if !old_comb_url.is_empty() && !ent_snapshot.vp_url.is_empty() {
                    let (rv, rs) = render_host_include_pair(true, "", "", &ent_snapshot.vp_url, &ent_snapshot.sarva_url, "", h_lvl);
                    let rep = format!("{}\n{}", rv.unwrap_or_default(), rs.unwrap_or_default());
                    for p_tok in &mut tokens {
                        if p_tok.kind == HostTokenKind::Include && p_tok.raw.contains(&old_comb_url) {
                            p_tok.raw = rep.clone();
                            p_tok.url = ent_snapshot.vp_url.clone();
                        }
                    }
                }
            }
            index.entries[ent_idx] = ent_snapshot.clone();

            let target_fp = PathBuf::from(&ent_snapshot.sarva_path);
            if matches!(ent_snapshot.kind.as_str(), "yajuh_combined" | "brahmana_combined") && is_exact {
                if target_fp.is_file() {
                    let comb_raw = fs::read_to_string(&target_fp).map_err(|e| e.to_string())?;
                    let (c_fm, c_body) = split_frontmatter_verbatim(&comb_raw);
                    let mut c_toks = tokenize_markdown_body(&c_body);
                    for c_tok in &mut c_toks {
                        if c_tok.kind == HostTokenKind::Details && c_tok.title == "सर्वाष् टीकाः" {
                            c_tok.body = merge_tika_additions(
                                &c_tok.body,
                                &all_specs[&ent_snapshot.corpus],
                                &[(src_spec, true, &use_tikas, &c_fp_str)],
                                hugo_base_dir,
                                "",
                            )
                            .trim()
                            .to_string();
                            c_tok.raw = format_details_block("सर्वाष् टीकाः", &c_tok.body, false);
                        }
                    }
                    if !dry_run {
                        fs::write(&target_fp, render_tokens(&c_fm, &c_toks)).map_err(|e| e.to_string())?;
                    }
                    changed_paths.push(target_fp.to_string_lossy().into_owned());
                }
                let (new_vp, new_tk) = render_host_include_pair(true, "", "", "", "", &ent_snapshot.combined_url, h_lvl);
                replace_group_tokens(&mut tokens, grp, new_vp.as_deref(), new_tk.as_deref(), true, true);
                if !dry_run && !ent_snapshot.combined_url.is_empty() {
                    url_index.by_url.entry(ent_snapshot.combined_url.clone()).or_default().insert(c_fp.clone());
                }
                if merged_pair {
                    clear_group_tokens(&mut tokens, &groups[gi + 1]);
                }
                stats.content_exact += 1;
                edited = true;
                gi += if merged_pair { 2 } else { 1 };
                continue;
            }

            if target_fp.is_file() {
                let old_t = fs::read_to_string(&target_fp).map_err(|e| e.to_string())?;
                let tfp_str = target_fp.to_string_lossy().into_owned();
                let new_t = merge_tika_additions(
                    &old_t,
                    &all_specs[&ent_snapshot.corpus],
                    &[(src_spec, is_exact, &use_tikas, &c_fp_str)],
                    hugo_base_dir,
                    &tfp_str,
                );
                if new_t != old_t {
                    if !seeker::has_balanced_tags(&new_t, false, false) {
                        return Err(format!("Unbalanced tags in {}", target_fp.display()));
                    }
                    if !dry_run {
                        fs::write(&target_fp, new_t).map_err(|e| e.to_string())?;
                    }
                    changed_paths.push(tfp_str);
                }
            }

            let eff_exact = is_exact && !ent_snapshot.vp_url.is_empty() && !use_vp.contains("[[");
            let uk_caller = infer_unit_kind_for_match(
                &ent_snapshot,
                &use_vp,
                &use_sum,
                src_spec.brahmana_sarva_prastuti_dir.is_some() || src_spec.brahmana_sarva_dir.is_some(),
            );
            let vp_sum = format_vp_summary_with_kind(
                if use_sum.is_empty() { "विश्वास-प्रस्तुतिः" } else { &use_sum },
                uk_caller,
            );
            let (new_vp, new_tk) = render_host_include_pair(
                eff_exact,
                &use_vp,
                &vp_sum,
                &ent_snapshot.vp_url,
                &ent_snapshot.sarva_url,
                "",
                h_lvl,
            );
            replace_group_tokens(&mut tokens, grp, new_vp.as_deref(), new_tk.as_deref(), true, false);
            if !dry_run {
                if !ent_snapshot.sarva_url.is_empty() {
                    url_index.by_url.entry(ent_snapshot.sarva_url.clone()).or_default().insert(c_fp.clone());
                }
                if eff_exact && !ent_snapshot.vp_url.is_empty() {
                    url_index.by_url.entry(ent_snapshot.vp_url.clone()).or_default().insert(c_fp.clone());
                }
            }
            if merged_pair {
                clear_group_tokens(&mut tokens, &groups[gi + 1]);
            }
            if eff_exact {
                stats.content_exact += 1;
            } else {
                stats.content_variant += 1;
            }
            edited = true;
            gi += if merged_pair { 2 } else { 1 };
        }

        if edited {
            let new_raw = render_tokens(&fm, &tokens);
            if !seeker::has_balanced_tags(&new_raw, false, false) {
                return Err(format!("Tag imbalance in {}", c_fp.display()));
            }
            if !dry_run {
                fs::write(&c_fp, new_raw).map_err(|e| e.to_string())?;
            }
            changed_paths.push(c_fp_str);
        }
    }

    if !changed_paths.is_empty() && !dry_run {
        let uniq: BTreeSet<String> = changed_paths.iter().cloned().collect();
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
                transformer::surgical_prefill_content(&txt, p_str, None, hugo_base_dir, true, false, true)
            {
                if n > 0 && new_txt != txt && seeker::has_balanced_tags(&new_txt, false, false) {
                    let _ = fs::write(fp, new_txt);
                }
            }
        }
        let skip_dirs: Vec<PathBuf> = all_specs
            .values()
            .flat_map(|sp| {
                [
                    &sp.vp_dir,
                    &sp.sarva_dir,
                    &sp.yajuh_vp_dir,
                    &sp.yajuh_sarva_dir,
                    &sp.brahmana_vp_dir,
                    &sp.brahmana_sarva_dir,
                ]
                .into_iter()
                .flatten()
                .cloned()
            })
            .collect();
        for p_str in &uniq {
            let fp = Path::new(p_str);
            if !fp.is_file() || skip_dirs.iter().any(|sd| fp.starts_with(sd)) {
                continue;
            }
            let txt = fs::read_to_string(fp).unwrap_or_default();
            if !txt.contains("js_include") {
                continue;
            }
            if let Ok((new_txt, n)) =
                transformer::surgical_prefill_content(&txt, p_str, None, hugo_base_dir, false, false, true)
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
            hugo_base_dir,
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

pub fn default_caller_roots(specs: Option<&BTreeMap<String, VedaCorpusSpec>>) -> Vec<PathBuf> {
    let owned;
    let loaded = match specs {
        Some(s) => s,
        None => {
            owned = load_corpus_specs(None).unwrap_or_default();
            &owned
        }
    };
    let mut roots = BTreeSet::new();
    for sp in loaded.values() {
        for d in [
            sp.content_dir.as_deref(),
            sp.vp_dir.as_deref(),
            sp.yajuh_vp_dir.as_deref(),
            sp.brahmana_vp_dir.as_deref(),
            sp.yajuh_sarva_prastuti_dir.as_deref(),
            sp.brahmana_sarva_prastuti_dir.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            for anc in d.ancestors() {
                if let Some(name) = anc.file_name().and_then(|s| s.to_str()) {
                    if matches!(name, "content" | "static") {
                        if anc.exists() {
                            roots.insert(anc.to_path_buf());
                        }
                        let sibling = anc.parent().unwrap().join(if name == "content" {
                            "static"
                        } else {
                            "content"
                        });
                        if sibling.exists() {
                            roots.insert(sibling);
                        }
                        break;
                    }
                }
            }
        }
    }
    roots.into_iter().collect()
}

pub fn run_sb_dedup_cascade(
    caller_roots: Option<&[PathBuf]>,
    upstreams: &[&str],
    hugo_base_dir: &str,
    dry_run: bool,
    run_self_static_pass: bool,
) -> Result<Vec<StageCascadeStats>, String> {
    let roots: Vec<PathBuf> = match caller_roots {
        Some(r) => r.to_vec(),
        None => default_caller_roots(None),
    };
    let s1 = run_stage_cascade("SB-M", upstreams, &roots, hugo_base_dir, true, false, dry_run)?;
    let mut s2_up: Vec<&str> = upstreams.to_vec();
    s2_up.push("SB-M");
    let s2 = run_stage_cascade("SB-K", &s2_up, &roots, hugo_base_dir, true, false, dry_run)?;
    let mut stages = vec![s1, s2];
    if run_self_static_pass {
        let s3 = run_stage_cascade("SB-M", &["SB-M"], &roots, hugo_base_dir, false, true, dry_run)?;
        stages.push(s3);
    }
    Ok(stages)
}
