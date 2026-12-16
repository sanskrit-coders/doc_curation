//! Batch runner for backfilling Vedic corpus counts into `पद-पाठः (यान्त्रिकः)` blocks.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use super::provenance::{backfill_corpora_in_padapatha_markdown, VedicCorpusCounter, CORPUS_TAGS};
use super::validator::validate_padapatha_block_auto;

const PROVENANCE_ERROR_KINDS: &[&str] = &[
    "uncounted_corpus_tag",
    "zero_corpus_count",
    "forbidden_corpus_tag",
    "zero_abbrev_sign",
];

#[derive(Clone, Debug, Default)]
pub struct BackfillStats {
    pub scanned: i64,
    pub modified: i64,
    pub lines_changed: i64,
    pub self_cite_hits: i64,
    pub bad_tag_hits: i64,
    pub unbalanced_hits: i64,
    pub provenance_error_hits: i64,
    pub modified_files: Vec<String>,
    pub refreshed_containers: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn is_balanced_details(text: &str) -> bool {
    let open = Regex::new(r"<details\b").unwrap().find_iter(text).count() as i64;
    let close = Regex::new(r"</details>").unwrap().find_iter(text).count() as i64;
    open == close
}

pub fn count_details_tags(text: &str) -> (i64, i64) {
    let open = Regex::new(r"<details\b").unwrap().find_iter(text).count() as i64;
    let close = Regex::new(r"</details>").unwrap().find_iter(text).count() as i64;
    (open, close)
}

pub fn backfill_markdown(
    text: &str,
    counter: &VedicCorpusCounter,
    corpora: &[String],
    skip_js_includes: bool,
    populate_bare_padas: bool,
) -> String {
    let corpora_vec = corpora.to_vec();
    backfill_corpora_in_padapatha_markdown(
        text,
        counter,
        &corpora_vec,
        skip_js_includes,
        populate_bare_padas,
    )
}

pub fn known_corpus_tag(tag: &str) -> bool {
    CORPUS_TAGS.iter().any(|t| *t == tag)
}

pub fn iter_markdown_files(root_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();
    for root in root_dirs {
        let abs = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        if abs.is_file() && abs.extension().and_then(|s| s.to_str()) == Some("md") {
            if seen.insert(abs.clone()) {
                files.push(abs);
            }
            continue;
        }
        if abs.is_dir() {
            let mut found: Vec<PathBuf> = WalkDir::new(&abs)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .map(|e| e.into_path())
                .filter(|p| {
                    p.extension().and_then(|s| s.to_str()) == Some("md")
                        && !matches!(
                            p.file_name().and_then(|s| s.to_str()),
                            Some("_index.md" | "file_list.md")
                        )
                })
                .collect();
            found.sort();
            for fp in found {
                if seen.insert(fp.clone()) {
                    files.push(fp);
                }
            }
        }
    }
    files
}

#[allow(clippy::too_many_arguments)]
pub fn backfill_corpora_in_directories(
    root_dirs: &[PathBuf],
    corpora: &[String],
    counter: Option<&VedicCorpusCounter>,
    forbid_self_corpus: Option<&str>,
    skip_js_includes: bool,
    populate_bare_padas: bool,
    prefill_roots: &[String],
    hugo_base_dir: &str,
    validate_modified: bool,
    dry_run: bool,
) -> Result<BackfillStats, String> {
    if corpora.is_empty() {
        return Err("corpora must be non-empty".to_string());
    }
    let unknown: Vec<&String> = corpora.iter().filter(|c| !known_corpus_tag(c)).collect();
    if !unknown.is_empty() {
        return Err(format!("Unknown corpus tag(s): {unknown:?}"));
    }
    if let Some(fs_corp) = forbid_self_corpus {
        if corpora.iter().any(|c| c == fs_corp) {
            return Err(format!("Cannot backfill forbidden self-corpus {fs_corp:?}"));
        }
    }

    let owned_vc;
    let vc = match counter {
        Some(c) => c,
        None => {
            owned_vc = VedicCorpusCounter::load_or_build(None, None, None, false);
            &owned_vc
        }
    };

    let corpora_pat = corpora
        .iter()
        .map(|c| regex::escape(c))
        .collect::<Vec<_>>()
        .join("|");
    let bare_target_re = FRegex::new(&format!(r"\*(?:{corpora_pat})\*(?!-\d)")).unwrap();
    let zero_target_re = FRegex::new(&format!(r"\*(?:{corpora_pat})\*-0(?!/\d)")).unwrap();
    let target_tag_tokens: Vec<String> = corpora.iter().map(|c| format!("*{c}*")).collect();

    let mut stats = BackfillStats::default();
    let corpora_vec = corpora.to_vec();

    for fp in iter_markdown_files(root_dirs) {
        let Ok(txt) = fs::read_to_string(&fp) else {
            continue;
        };
        if !txt.contains("पद-पाठः (यान्त्रिकः") {
            continue;
        }
        stats.scanned += 1;
        let updated = backfill_corpora_in_padapatha_markdown(
            &txt,
            vc,
            &corpora_vec,
            skip_js_includes,
            populate_bare_padas,
        );
        if updated == txt {
            continue;
        }

        if !md_curation::content_processor::details::common::has_balanced_details(&updated, false)
            || md_curation::content_processor::details::common::count_details_tags(&updated, false)
                != md_curation::content_processor::details::common::count_details_tags(&txt, false)
        {
            stats.unbalanced_hits += 1;
            stats.warnings.push(format!("UNBALANCED {}", fp.display()));
            continue;
        }

        let old_lines: Vec<&str> = txt.lines().collect();
        let new_lines: Vec<&str> = updated.lines().collect();
        let changed_pairs: Vec<(&str, &str)> = old_lines
            .into_iter()
            .zip(new_lines)
            .filter(|(a, b)| a != b)
            .collect();
        let mut file_self_hit = false;
        let self_tok = forbid_self_corpus.map(|c| format!("*{c}*"));
        for &(old_l, new_l) in &changed_pairs {
            if let Some(ref st) = self_tok {
                if new_l.contains(st) && !old_l.contains(st) {
                    stats.self_cite_hits += 1;
                    file_self_hit = true;
                    stats
                        .warnings
                        .push(format!("SELF({}) {}: {new_l}", forbid_self_corpus.unwrap(), fp.display()));
                }
            }
            if (bare_target_re.is_match(new_l).unwrap_or(false)
                && !bare_target_re.is_match(old_l).unwrap_or(false))
                || (zero_target_re.is_match(new_l).unwrap_or(false)
                    && !zero_target_re.is_match(old_l).unwrap_or(false))
            {
                stats.bad_tag_hits += 1;
                stats
                    .warnings
                    .push(format!("BADTAG {}: {new_l}", fp.display()));
            }
        }
        if file_self_hit {
            continue;
        }

        if validate_modified {
            if let Ok(blks) = md_curation::content_processor::details::common::parse_details(
                &updated,
                None,
                false,
                skip_js_includes,
                false,
                true,
            ) {
                for blk in blks {
                    if blk.title.starts_with("पद-पाठः (यान्त्रिकः") {
                        for err in validate_padapatha_block_auto(&blk.title, &blk.body_raw) {
                            if PROVENANCE_ERROR_KINDS.contains(&err.kind.as_str())
                                && target_tag_tokens.iter().any(|tok| err.line.contains(tok))
                            {
                                stats.provenance_error_hits += 1;
                                if stats.warnings.len() < 50 {
                                    stats.warnings.push(format!(
                                        "PROV {}: {} | {}",
                                        fp.display(),
                                        err.kind,
                                        err.line
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }

        stats.lines_changed += changed_pairs.len() as i64;
        stats.modified += 1;
        let fp_str = fp.to_string_lossy().into_owned();
        stats.modified_files.push(fp_str);
        if !dry_run {
            fs::write(&fp, updated).map_err(|e| e.to_string())?;
        }
    }

    if !prefill_roots.is_empty() && !stats.modified_files.is_empty() && !dry_run {
        if let Ok(refreshed) = md_curation::content_processor::include::transformer::surgical_prefill_transitive(
            prefill_roots,
            &stats.modified_files,
            hugo_base_dir,
            &[],
            false,
            true,
            true,
            10,
            false,
        ) {
            let mut list: Vec<String> = refreshed.into_iter().collect();
            list.sort();
            stats.refreshed_containers = list;
        }
    }

    Ok(stats)
}

pub fn backfill_single_file(
    file_path: &Path,
    corpora: &[String],
    forbid_self_corpus: Option<&str>,
    dry_run: bool,
) -> Result<BackfillStats, String> {
    backfill_corpora_in_directories(
        &[file_path.to_path_buf()],
        corpora,
        None,
        forbid_self_corpus,
        true,
        false,
        &[],
        "/home/vvasuki/gitland/vishvAsa",
        true,
        dry_run,
    )
}
