//! Manifest scanner and batch ingestion runner for Pramāṇa (`indike.org/pramana`) trees.

use super::indike_builder::{self as ib, AuditReportData};
use super::indike;
use crate::hugo_site::indike_library::discover_indike_mappings;
use fancy_regex::Regex as FRegex;
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

pub const PRAKRIT_LANGS: &[&str] = &["pra", "pka", "pmh", "psu", "apa"];
pub const DEFAULT_INDIC_LANGS: &[&str] = &["sa", "en", "pi", "pra", "pka", "pmh", "psu", "apa", ""];
pub const DEFAULT_SKIP_SUBSTRINGS: &[&str] = &["*", "~en-mt"];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestRecord {
    pub path: String,
    pub lang: String,
    pub passages: usize,
    pub words: usize,
    pub kind: String,
    pub title: String,
    pub done: bool,
}

pub fn title_to_deva(title: &str, lang: &str) -> String {
    let t = title.trim();
    if lang == "en" {
        return t.to_string();
    }
    let clean = Regex::new(r"\s*\([^)]*\)\s*$")
        .unwrap()
        .replace(t, "")
        .trim()
        .to_string();
    if clean.is_empty() {
        return "ग्रन्थः".to_string();
    }
    if clean.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
        return clean;
    }
    sanscript::transliterate_named(&clean.to_lowercase(), "iast", "devanagari").unwrap_or(clean)
}

pub fn safe_slug(name: &str, max_len: usize) -> String {
    let s = Regex::new(r"[^a-zA-Z0-9_-]+")
        .unwrap()
        .replace_all(name, "_")
        .trim_matches('_')
        .to_string();
    let trimmed: String = s.chars().take(max_len).collect();
    if trimmed.is_empty() {
        "work".to_string()
    } else {
        trimmed
    }
}

pub fn ensure_index(target_dir: &Path, title: &str, unicode_script: &str) -> Result<(), String> {
    fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
    let idx = target_dir.join("_index.md");
    if !idx.exists() {
        fs::write(
            idx,
            format!("+++\ntitle = \"{title}\"\nunicode_script = \"{unicode_script}\"\n+++\n"),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn fix_tree_minor_audit(tree_dir: &Path) -> Result<AuditReportData, String> {
    let rep = ib::audit_markdown_tree(tree_dir, false)?;
    if rep.ok() {
        return Ok(rep);
    }
    let r1 = FRegex::new(r"([अ-ह्ा-ौ])ऽ(?=[\s.,।॥)\]]|$)").unwrap();
    let r2 = Regex::new(r"्ऽ([अआइईउऊऋएऐओऔ])").unwrap();
    let r3 = Regex::new(r"ऽ([अआइईउऊऋएऐओऔ])").unwrap();
    for entry in WalkDir::new(tree_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() || entry.path().extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        if let Ok(t) = fs::read_to_string(entry.path()) {
            let mut t2 = t.clone();
            if rep.qrem > 0 {
                t2 = r1.replace_all(&t2, "$1’").into_owned();
                t2 = r2.replace_all(&t2, "् $1").into_owned();
                t2 = r3.replace_all(&t2, "’ $1").into_owned();
            }
            if rep.sup > 0 {
                t2 = ib::strip_sup(&t2);
            }
            if t2 != t {
                let _ = fs::write(entry.path(), t2);
            }
        }
    }
    ib::audit_markdown_tree(tree_dir, false)
}

pub fn scan_pramana_roots(
    roots: &[String],
    existing_nodes: Option<&HashSet<String>>,
    skip_substrings: &[&str],
    skip_langs: &HashSet<String>,
    max_workers: usize,
) -> Vec<ManifestRecord> {
    let discovered: HashSet<String> = match existing_nodes {
        Some(s) => s.clone(),
        None => discover_indike_mappings(None, None)
            .into_keys()
            .map(|k| k.strip_prefix("indike:").unwrap_or(&k).to_string())
            .collect(),
    };
    let mut records = Vec::new();
    let mut visited = HashSet::new();
    let mut frontier: Vec<String> = roots.to_vec();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(max_workers.max(1))
        .build()
        .ok();

    while !frontier.is_empty() {
        let mut batch = Vec::new();
        for p in frontier.drain(..) {
            if visited.insert(p.clone()) {
                batch.push(p);
            }
        }
        if batch.is_empty() {
            break;
        }
        let fetched: Vec<Vec<Value>> = if let Some(ref pl) = pool {
            pl.install(|| {
                batch
                    .par_iter()
                    .filter_map(|p| indike::list_node_children(p).ok())
                    .collect()
            })
        } else {
            batch
                .iter()
                .filter_map(|p| indike::list_node_children(p).ok())
                .collect()
        };
        for kids in fetched {
            for c in kids {
                let cp = c["path"].as_str().unwrap_or("").to_string();
                if cp.is_empty() || skip_substrings.iter().any(|sub| cp.contains(sub)) {
                    continue;
                }
                let lang = c["lang"].as_str().unwrap_or("").to_string();
                if skip_langs.contains(&lang) {
                    continue;
                }
                let td = c["tree"]["text_docs"].as_u64().unwrap_or(0);
                if c["own_text"].as_bool().unwrap_or(false) {
                    records.push(ManifestRecord {
                        done: discovered.contains(&cp),
                        path: cp.clone(),
                        lang,
                        passages: c["passages"].as_u64().unwrap_or(0) as usize,
                        words: c["words"].as_u64().unwrap_or(0) as usize,
                        kind: c["kind"].as_str().unwrap_or("").to_string(),
                        title: c["title"].as_str().unwrap_or("").to_string(),
                    });
                }
                if c["children_count"].as_u64().unwrap_or(0) > 0 && td > 0 {
                    frontier.push(cp);
                }
            }
        }
    }
    records.sort_by(|a, b| a.path.cmp(&b.path));
    records
}

pub fn ingest_prefix_from_manifest(
    manifest: &[ManifestRecord],
    prefix: &str,
    target_dir: &Path,
    section_title: &str,
    chunk_size: usize,
) -> Result<usize, String> {
    ensure_index(target_dir, section_title, "devanagari")?;
    let mut by_work: BTreeMap<String, (Option<&ManifestRecord>, Vec<&ManifestRecord>)> = BTreeMap::new();
    for r in manifest {
        if !r.path.starts_with(prefix)
            || r.done
            || r.passages == 0
            || !DEFAULT_INDIC_LANGS.contains(&r.lang.as_str())
            || DEFAULT_SKIP_SUBSTRINGS.iter().any(|s| r.path.contains(s))
        {
            continue;
        }
        if let Some(pos) = r.path.find(['!', '~']) {
            let base = r.path[..pos].to_string();
            by_work.entry(base).or_default().1.push(r);
        } else {
            by_work.entry(r.path.clone()).or_default().0 = Some(r);
        }
    }

    let mut total_added = 0usize;
    for (wpath, (root_opt, comms)) in by_work {
        let rel = wpath.strip_prefix(prefix).unwrap_or(&wpath);
        let parts: Vec<&str> = rel.split('.').collect();
        let slug_raw = if parts.len() >= 2 {
            format!("{}_{}", parts[parts.len() - 2], parts[parts.len() - 1])
        } else {
            parts.last().copied().unwrap_or("work").to_string()
        };
        let work_dir = target_dir.join(safe_slug(&slug_raw, 90));
        let mut seen_payloads: Vec<Value> = Vec::new();
        if let Some(root_r) = root_opt {
            if !work_dir.join("sarva-prastutiH/_index.md").exists() {
                if let Ok(root_p) = indike::fetch_doc_json(&root_r.path) {
                    if ib::is_clean_payload(&root_p, 25) {
                        seen_payloads.push(root_p.clone());
                        let is_prk = PRAKRIT_LANGS.contains(&root_r.lang.as_str());
                        let wlabel = title_to_deva(&root_r.title, &root_r.lang);
                        let wtitle = format!("+{wlabel}");
                        let _ = ib::build_chunked_work_tree(
                            &work_dir,
                            &wtitle,
                            &root_r.path,
                            &wlabel,
                            &root_p,
                            is_prk,
                            chunk_size,
                            "अध्यायः",
                            24,
                        );
                        if fix_tree_minor_audit(&work_dir.join("sarva-prastutiH")).is_ok_and(|r| r.ok()) {
                            total_added += 1;
                        }
                    }
                }
            }
        } else {
            let _ = ensure_index(&work_dir, &format!("+{}", title_to_deva(&slug_raw.replace('_', " "), "sa")), "devanagari");
        }

        for cr in comms {
            let is_en = cr.lang == "en";
            let suf = if let Some((_, rhs)) = cr.path.split_once('!') {
                rhs.replace('!', "_")
            } else if let Some((_, rhs)) = cr.path.split_once('~') {
                format!("en_{}", rhs.replace("en-", ""))
            } else {
                "comm".to_string()
            };
            let cdir = work_dir.join(safe_slug(&suf, 90));
            if cdir.join("_index.md").exists() {
                continue;
            }
            if let Ok(cp) = indike::fetch_doc_json(&cr.path) {
                if !ib::is_clean_payload(&cp, 25) || seen_payloads.iter().any(|sp| ib::is_duplicate_payload(&cp, sp, 10)) {
                    continue;
                }
                seen_payloads.push(cp.clone());
                let clabel = title_to_deva(&cr.title, &cr.lang);
                let ctitle = format!("+{clabel}");
                let _ = ib::write_chunked_comm_dir(&cdir, &cr.path, &ctitle, &clabel, &cp, chunk_size, is_en);
                if fix_tree_minor_audit(&cdir).is_ok_and(|r| r.ok()) {
                    total_added += 1;
                }
            }
        }
    }
    Ok(total_added)
}
