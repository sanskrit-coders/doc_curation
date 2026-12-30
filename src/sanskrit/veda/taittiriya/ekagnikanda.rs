//! Merge external `sarvASh_TIkAH` into `ekAgnikANDam/sarvASh_TIkAH` and prune redundant wrappers
//! ported from `doc_curation_projects/veda/yajuH/taittiriiyam/aapastamba/ekAgnikANDam.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{parse_details, slice_chars};
use md_curation::content_processor::include::{seeker, transformer};
use md_curation::file::MdFile;
use regex::Regex;
use walkdir::WalkDir;

use crate::sanskrit::veda::dedup::static_fixer::parse_frontmatter_title;

pub const DEFAULT_HUGO_BASE_DIR: &str = "/home/vvasuki/gitland/vishvAsa";
pub const EK_REL_BASE: &str = "vedAH_yajuH/static/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam";
pub const HARADATTA_TITLE: &str = "हरदत्तः";
pub const HARADATTA_VINIYOGA_TITLE: &str = "हरदत्तोक्त-विनियोगः";
pub const YANTRIKA_PADAPATHA_PREFIX: &str = "पद-पाठः (यान्त्रिकः";

const TARGET_ANCHOR_PRIORITY: &[&str] = &[
    "भट्टभास्कर-टीका",
    "सायण-भाष्यम्",
    "रङ्गनाथः",
    "Hellwig Grammar",
    "पण्डित क्षेमकरणदास त्रिवेदी - विषयः",
    "अधिमन्त्रम् (VC)",
    "पद-पाठः",
    "पदपाठः",
    "मूलम्",
];

const VINIYOGA_AFTER_PRIORITY: &[&str] = &["सायणोक्त-विनियोगः", "भास्करोक्त-विनियोगः"];

pub fn normalize_vp_url(url: &str) -> String {
    url.replace("/vedAH_RkshAkalam/", "/vedAH_Rk/shAkalam/")
}

pub fn is_external_vp_url(url: &str) -> bool {
    url.contains("/vishvAsa-prastutiH/") && !url.contains("ekAgnikANDam/")
}

pub fn vp_url_to_st_url(vp_url: &str) -> String {
    vp_url.replacen("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/", 1)
}

fn normalize_ws(text: &str) -> String {
    Regex::new(r"\s+").unwrap().replace_all(text, " ").trim().to_string()
}

fn find_top_level_details(content: &str, exclude_js_includes: bool) -> Vec<(usize, usize, String, String)> {
    parse_details(content, None, exclude_js_includes, false, false, true)
        .unwrap_or_default()
        .into_iter()
        .map(|b| (b.start, b.end, b.title, b.body))
        .collect()
}

fn find_insert_pos(top_blocks: &[(usize, usize, String, String)], rules: &[(&str, &[&str])]) -> Option<usize> {
    for &(dir, titles) in rules {
        for &title in titles {
            if dir == "after" {
                let mut mpos = None;
                for &(_, end, ref sum, _) in top_blocks {
                    if sum == title {
                        mpos = Some(end);
                    }
                }
                if mpos.is_some() {
                    return mpos;
                }
            } else if dir == "before" {
                for &(start, _, ref sum, _) in top_blocks {
                    if sum == title {
                        return Some(start);
                    }
                }
            }
        }
    }
    None
}

pub fn merge_details_into_target(
    target_content: &str,
    summary_title: &str,
    body: &str,
    rules: &[(&str, &[&str])],
) -> (String, &'static str) {
    let clean_body = body.trim();
    if clean_body.is_empty() {
        return (target_content.to_string(), "unchanged");
    }
    let top_blocks = find_top_level_details(target_content, false);
    let map = CharMap::new(target_content);
    let total_chars = map.char_len();

    for (start, end, summary, existing_body) in &top_blocks {
        if summary == summary_title {
            let norm_new = normalize_ws(clean_body);
            let norm_existing = normalize_ws(existing_body);
            if norm_existing.contains(&norm_new) {
                return (target_content.to_string(), "unchanged");
            }
            let prefix = slice_chars(target_content, &map, 0, *start);
            let suffix = slice_chars(target_content, &map, *end, total_chars);
            if norm_new.contains(&norm_existing) {
                let nb = format!("<details><summary>{summary_title}</summary>\n\n{clean_body}\n</details>");
                return (format!("{prefix}{nb}{suffix}"), "replaced_existing");
            }
            let mb = format!("{}\n\n_________\n\n{clean_body}", existing_body.trim());
            let nb = format!("<details><summary>{summary_title}</summary>\n\n{mb}\n</details>");
            return (format!("{prefix}{nb}{suffix}"), "appended_to_existing");
        }
    }

    let new_block = format!("<details><summary>{summary_title}</summary>\n\n{clean_body}\n</details>");
    if let Some(insert_pos) = find_insert_pos(&top_blocks, rules) {
        let before = slice_chars(target_content, &map, 0, insert_pos).trim_end().to_string();
        let after = slice_chars(target_content, &map, insert_pos, total_chars)
            .trim_start()
            .to_string();
        let res = if !before.is_empty() && !after.is_empty() {
            format!("{before}\n\n{new_block}\n\n{after}")
        } else if !after.is_empty() {
            format!("{new_block}\n\n{after}")
        } else {
            format!("{before}\n\n{new_block}")
        };
        return (res, "inserted");
    }

    let base = target_content.trim_end();
    let sep = if base.is_empty() { "" } else { "\n\n" };
    (format!("{base}{sep}{new_block}"), "inserted")
}

fn strip_detail_span(content: &str, start: usize, end: usize) -> String {
    let map = CharMap::new(content);
    let before = slice_chars(content, &map, 0, start).trim_end().to_string();
    let after = slice_chars(content, &map, end, map.char_len())
        .trim_start()
        .to_string();
    if !before.is_empty() && !after.is_empty() {
        format!("{before}\n\n{after}")
    } else if !before.is_empty() {
        before
    } else {
        after
    }
}

pub fn remove_top_level_details(content: &str, summary_title: &str) -> (String, Option<String>) {
    for (start, end, summary, body) in find_top_level_details(content, true) {
        if summary == summary_title {
            return (strip_detail_span(content, start, end), Some(body));
        }
    }
    (content.to_string(), None)
}

pub fn remove_top_level_details_by_prefix(content: &str, summary_prefix: &str) -> (String, Vec<String>) {
    let matches: Vec<(usize, usize, String)> = find_top_level_details(content, true)
        .into_iter()
        .filter(|(_, _, s, _)| s.starts_with(summary_prefix))
        .map(|(s, e, _, b)| (s, e, b))
        .collect();
    if matches.is_empty() {
        return (content.to_string(), Vec::new());
    }
    let mut updated = content.to_string();
    let mut bodies = Vec::with_capacity(matches.len());
    for (s, e, b) in matches.iter().rev() {
        updated = strip_detail_span(&updated, *s, *e);
        bodies.push(b.clone());
    }
    bodies.reverse();
    (updated, bodies)
}

fn build_include_skeleton(target_st_url: &str, target_title: &str) -> String {
    let h1_level = if target_st_url.contains("/atharva/") { 2 } else { 5 };
    format!(
        "<div class=\"js_include\" includetitle=\"false\" newlevelforh1=\"{h1_level}\" unfilled url=\"{target_st_url}\">\n\
         <details open><summary><h{h1_level}>{target_title} ...{{Loading}}...</h{h1_level}></summary>\n\
         __PENDING_PREFILL__\n\
         </details>\n\
         </div>"
    )
}

fn replace_url_in_open_tag(open_tag: &str, new_url: &str) -> String {
    let mut attrs = seeker::parse_open_tag_attrs(open_tag);
    if seeker::get_tag_attr(&attrs, "url").is_none() {
        return open_tag.to_string();
    }
    seeker::set_tag_attr(&mut attrs, "url", Some(new_url));
    seeker::format_open_tag(&attrs)
}

fn rewrite_include_url(content: &str, old_url: &str, new_url: &str) -> (String, bool) {
    let map = CharMap::new(content);
    for blk in seeker::parse_js_includes(content, true, None, None, true, true).unwrap_or_default() {
        if blk.url == old_url {
            let new_open = replace_url_in_open_tag(&blk.open_tag, new_url);
            let pre = slice_chars(content, &map, 0, blk.start);
            let rest = slice_chars(content, &map, blk.open_end, map.char_len());
            return (format!("{pre}{new_open}{rest}"), true);
        }
    }
    (content.to_string(), false)
}

fn static_path_to_url(file_path: &Path, hugo_base_dir: &Path) -> Result<String, String> {
    let rel = file_path.strip_prefix(hugo_base_dir).map_err(|e| e.to_string())?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.len() >= 3 && parts[1] == "static" {
        return Ok(format!("/{}/{}", parts[0], parts[2..].join("/")));
    }
    Err(format!("Not a static Hugo path under {}: {}", hugo_base_dir.display(), file_path.display()))
}

#[derive(Debug, Clone, Default)]
pub struct EkMergeReport {
    pub modified_ek_vp_files: Vec<PathBuf>,
    pub modified_target_files: Vec<PathBuf>,
    pub modified_ek_st_files: Vec<PathBuf>,
    pub modified_urls: Vec<String>,
    pub skipped_no_ek_st: Vec<String>,
    pub target_actions: BTreeMap<String, String>,
    pub errors: Vec<String>,
}

pub fn merge_ek_agnikandam_includes(hugo_base_dir: &str, dry_run: bool) -> Result<EkMergeReport, String> {
    let base = Path::new(hugo_base_dir);
    let ek_dir = base.join(EK_REL_BASE);
    let vp_dir = ek_dir.join("vishvAsa-prastutiH");
    let st_dir = ek_dir.join("sarvASh_TIkAH");

    let mut mod_vp = BTreeSet::new();
    let mut mod_tgt = BTreeSet::new();
    let mut mod_ek_st = BTreeSet::new();
    let mut mod_urls = BTreeSet::new();
    let mut skipped_no_ek_st = Vec::new();
    let mut target_actions = BTreeMap::new();
    let mut errors = Vec::new();

    let mut vp_files: Vec<PathBuf> = WalkDir::new(&vp_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && e.path().extension().and_then(|s| s.to_str()) == Some("md"))
        .map(|e| e.into_path())
        .collect();
    vp_files.sort();

    let specs: &[(&str, &[(&str, &[&str])])] = &[
        (HARADATTA_TITLE, &[("after", TARGET_ANCHOR_PRIORITY)]),
        (
            HARADATTA_VINIYOGA_TITLE,
            &[
                ("after", VINIYOGA_AFTER_PRIORITY),
                ("before", &[HARADATTA_TITLE]),
                ("after", TARGET_ANCHOR_PRIORITY),
            ],
        ),
    ];

    for vp_file in vp_files {
        let rel = vp_file.strip_prefix(&vp_dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        let mut vp_md = MdFile::new(vp_file.to_string_lossy().into_owned(), None);
        let (vp_meta, vp_content) = vp_md.read().map_err(|e| e.to_string())?;
        let urls: Vec<String> = seeker::parse_js_includes(&vp_content, true, None, None, true, true)
            .unwrap_or_default()
            .into_iter()
            .map(|b| b.url)
            .collect();
        let mut fixed = vp_content.clone();
        for u in &urls {
            let nu = normalize_vp_url(u);
            if nu != *u {
                fixed = fixed.replace(u, &nu);
            }
        }
        let vp_changed = fixed != vp_content;
        if vp_changed && !dry_run {
            vp_md
                .replace_content_metadata(Some(&fixed), Some(&vp_meta), false, false)
                .map_err(|e| e.to_string())?;
        }
        let ext_urls: Vec<String> = urls
            .into_iter()
            .map(|u| normalize_vp_url(&u))
            .filter(|u| is_external_vp_url(u))
            .collect();
        if ext_urls.is_empty() {
            continue;
        }
        if vp_changed {
            mod_vp.insert(vp_file.clone());
            mod_urls.insert(static_path_to_url(&vp_file, base)?);
        }
        let ek_st_file = st_dir.join(&rel);
        if !ek_st_file.exists() {
            skipped_no_ek_st.push(rel);
            continue;
        }
        let mut ek_st_md = MdFile::new(ek_st_file.to_string_lossy().into_owned(), None);
        let (ek_meta, ek_st_content) = ek_st_md.read().map_err(|e| e.to_string())?;
        let mut updated_ek_content = ek_st_content.clone();
        let mut extracted: HashMap<&str, Option<String>> = HashMap::new();
        let mut merged_any = false;

        for ext_vp_url in ext_urls {
            let target_st_url = vp_url_to_st_url(&ext_vp_url);
            let Some(target_fp_str) =
                seeker::resolve_include_file_path(&target_st_url, hugo_base_dir, Some(&ek_st_file.to_string_lossy()))
            else {
                errors.push(format!("Missing target sarvASh_TIkAH for {rel}: {target_st_url}"));
                continue;
            };
            merged_any = true;
            let target_fp = PathBuf::from(&target_fp_str);
            let mut target_md = MdFile::new(target_fp_str.clone(), None);
            let (target_meta, target_content) = target_md.read().map_err(|e| e.to_string())?;
            let target_title = target_meta
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    let raw_t = fs::read_to_string(&target_fp).unwrap_or_default();
                    let t = parse_frontmatter_title(&raw_t);
                    if t.is_empty() {
                        target_fp.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string()
                    } else {
                        t
                    }
                });

            for &(title, _) in specs {
                if !extracted.contains_key(title) {
                    let (uc, ext_b) = remove_top_level_details(&updated_ek_content, title);
                    updated_ek_content = uc;
                    extracted.insert(title, ext_b);
                }
            }

            let mut new_target_content = target_content.clone();
            let mut action = "unchanged";
            for &(title, rules) in specs {
                if let Some(Some(body)) = extracted.get(title) {
                    let (nt, act) = merge_details_into_target(&new_target_content, title, body, rules);
                    new_target_content = nt;
                    if action == "unchanged" && act != "unchanged" {
                        action = act;
                    }
                }
            }
            target_actions.insert(rel.clone(), action.to_string());
            if new_target_content != target_content {
                mod_tgt.insert(target_fp);
                mod_urls.insert(target_st_url.clone());
                if !dry_run {
                    target_md
                        .replace_content_metadata(Some(&new_target_content), Some(&target_meta), false, false)
                        .map_err(|e| e.to_string())?;
                }
            }

            let existing_urls: HashSet<String> =
                seeker::parse_js_includes(&updated_ek_content, true, None, None, true, true)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|b| b.url)
                    .collect();
            if existing_urls.contains(&target_st_url) {
                // already linked
            } else if existing_urls.contains(&ext_vp_url) {
                let (rw, _) = rewrite_include_url(&updated_ek_content, &ext_vp_url, &target_st_url);
                updated_ek_content = rw;
            } else {
                let skel = build_include_skeleton(&target_st_url, &target_title);
                updated_ek_content = format!("{}\n\n{skel}", updated_ek_content.trim_end());
            }

            if !dry_run {
                let url_rx = format!("^{}$", regex::escape(&target_st_url));
                let flt = transformer::UrlFilter::Pattern(&url_rx);
                if let Ok((pref, _)) = transformer::surgical_prefill_content(
                    &updated_ek_content,
                    &ek_st_file.to_string_lossy(),
                    Some(&flt),
                    hugo_base_dir,
                    false,
                    false,
                    true,
                ) {
                    updated_ek_content = pref;
                }
            }
        }

        if merged_any {
            let (uc, _) = remove_top_level_details_by_prefix(&updated_ek_content, YANTRIKA_PADAPATHA_PREFIX);
            updated_ek_content = uc;
        }

        if updated_ek_content != ek_st_content {
            mod_ek_st.insert(ek_st_file.clone());
            mod_urls.insert(static_path_to_url(&ek_st_file, base)?);
            if !dry_run {
                ek_st_md
                    .replace_content_metadata(Some(&updated_ek_content), Some(&ek_meta), false, false)
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    Ok(EkMergeReport {
        modified_ek_vp_files: mod_vp.into_iter().collect(),
        modified_target_files: mod_tgt.into_iter().collect(),
        modified_ek_st_files: mod_ek_st.into_iter().collect(),
        modified_urls: mod_urls.into_iter().collect(),
        skipped_no_ek_st,
        target_actions,
        errors,
    })
}

pub fn refresh_host_prefills(
    modified_urls: &[String],
    search_dirs: &[PathBuf],
    hugo_base_dir: &str,
    dry_run: bool,
) -> Result<Vec<PathBuf>, String> {
    if modified_urls.is_empty() {
        return Ok(Vec::new());
    }
    let url_set: HashSet<String> = modified_urls.iter().cloned().collect();
    let needles: Vec<String> = url_set
        .iter()
        .filter_map(|u| u.rsplit('/').next())
        .map(str::to_string)
        .collect();
    let pat = format!(
        "^(?:{})$",
        url_set
            .iter()
            .map(|u| regex::escape(u))
            .collect::<Vec<_>>()
            .join("|")
    );
    let flt = transformer::UrlFilter::Pattern(&pat);
    let mut updated_hosts = Vec::new();

    for dir in search_dirs {
        if !dir.exists() {
            continue;
        }
        let mut files: Vec<PathBuf> = WalkDir::new(dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file() && e.path().extension().and_then(|s| s.to_str()) == Some("md"))
            .map(|e| e.into_path())
            .collect();
        files.sort();
        for md_path in files {
            let Ok(raw) = fs::read_to_string(&md_path) else { continue };
            if !raw.contains("js_include") || !needles.iter().any(|n| raw.contains(n)) {
                continue;
            }
            let mut mf = MdFile::new(md_path.to_string_lossy().into_owned(), None);
            let (meta, content) = mf.read().map_err(|e| e.to_string())?;
            let mut new_content = content.clone();
            for raw_u in &url_set {
                if raw_u.contains("/vedAH_Rk/shAkalam/") {
                    let broken = raw_u.replace("/vedAH_Rk/shAkalam/", "/vedAH_RkshAkalam/");
                    if new_content.contains(&broken) {
                        new_content = new_content.replace(&broken, raw_u);
                    }
                }
            }
            let (pref, n_edits) = transformer::surgical_prefill_content(
                &new_content,
                &md_path.to_string_lossy(),
                Some(&flt),
                hugo_base_dir,
                false,
                false,
                true,
            )
            .map_err(|e| e.to_string())?;
            new_content = pref;
            if new_content != content || n_edits > 0 {
                updated_hosts.push(md_path);
                if !dry_run {
                    mf.replace_content_metadata(Some(&new_content), Some(&meta), false, false)
                        .map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(updated_hosts)
}
