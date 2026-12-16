//! Multi-script PDF & booklet maker from EPUBs (`doc_curation.ebook.pdf_book.pdf_maker`).

use crate::ebook::{calibre_helper, epub, pdf_book::booklet_maker};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

fn manifest_released_paths(start_dir: &Path) -> HashSet<PathBuf> {
    let mut cur = fs::canonicalize(start_dir).unwrap_or_else(|_| start_dir.to_path_buf());
    loop {
        let mp = cur.join("books_manifest.json");
        if mp.is_file() {
            if let Ok(raw) = fs::read_to_string(&mp) {
                if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
                    return map
                        .keys()
                        .map(|rel| fs::canonicalize(cur.join(rel)).unwrap_or_else(|_| cur.join(rel)))
                        .collect();
                }
            }
            return HashSet::new();
        }
        let Some(parent) = cur.parent() else {
            return HashSet::new();
        };
        cur = parent.to_path_buf();
    }
}

#[derive(Clone, Debug)]
pub struct BookletSpec {
    pub page_size: String,
    pub sig_pages: Option<Vec<usize>>,
    pub split_locus: Option<Vec<String>>,
    pub dup: bool,
}

impl BookletSpec {
    pub fn parse(spec: &str) -> Self {
        let dup = spec.contains("dup");
        if let Some((ps, sig_spec)) = spec.split_once('_') {
            let sig_spec = sig_spec.trim();
            let mut sig_pages = None;
            let mut split_locus = None;
            let parsed: Result<Vec<usize>, _> = sig_spec
                .split(':')
                .filter(|x| !x.trim().is_empty())
                .map(|x| x.trim().parse::<usize>())
                .collect();
            match parsed {
                Ok(v) if !v.is_empty() => sig_pages = Some(v),
                _ => split_locus = Some(vec![sig_spec.to_string()]),
            }
            Self {
                page_size: ps.trim().to_string(),
                sig_pages,
                split_locus,
                dup,
            }
        } else {
            Self {
                page_size: spec.to_string(),
                sig_pages: None,
                split_locus: None,
                dup,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn make_script_pdfs(
    epub_path: &Path,
    scripts: &[Option<&str>],
    booklets: &[BookletSpec],
    metadata: &HashMap<String, String>,
    overwrite: &str,
    chapter_page_breaks: bool,
) -> Result<(), String> {
    let ow_re = Regex::new(overwrite).map_err(|e| e.to_string())?;
    let overwrite_pdf = ow_re.is_match("pdf");
    let epub_dir = epub_path.parent().unwrap_or_else(|| Path::new("."));
    let epub_name = epub_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid epub_path")?;
    let released = if overwrite_pdf {
        HashSet::new()
    } else {
        manifest_released_paths(epub_dir)
    };
    let suf_re = Regex::new(r"(_min.*)?\.epub$").unwrap();

    for &script in scripts {
        let script_dir = match script {
            None => epub_dir.to_path_buf(),
            Some(s) => epub_dir.join(s),
        };
        fs::create_dir_all(&script_dir).map_err(|e| e.to_string())?;
        let script_epub = script_dir.join(epub_name);
        let s_str = script_epub.to_string_lossy();
        let epub_min = PathBuf::from(s_str.replace(".epub", "_min.epub"));
        let epub_min_notoc = PathBuf::from(s_str.replace(".epub", "_min_notoc.epub"));
        let epub_min_2cols = PathBuf::from(s_str.replace(".epub", "_min_notoc_2cols.epub"));

        let online_pdf = PathBuf::from(
            suf_re
                .replace(&epub_min.to_string_lossy(), "_a4_online.pdf")
                .into_owned(),
        );
        let online_abs = fs::canonicalize(&online_pdf).unwrap_or_else(|_| online_pdf.clone());
        if overwrite_pdf || (!online_pdf.exists() && !released.contains(&online_abs)) {
            let _ = calibre_helper::to_pdf(
                &epub_min,
                None,
                "a4",
                None,
                false,
                overwrite_pdf,
                chapter_page_breaks,
            )?;
        }

        if epub_min_2cols.exists() && (!chapter_page_breaks || !calibre_helper::has_2170285_fix()) {
            let max_ch = if chapter_page_breaks { 6 } else { 1000 };
            let _ = epub::merge_chapter_files(&epub_min_2cols.to_string_lossy(), 1, max_ch)?;
        }

        let a4_pdf = PathBuf::from(
            suf_re
                .replace(&epub_min_2cols.to_string_lossy(), "_a4.pdf")
                .into_owned(),
        );
        let a4_abs = fs::canonicalize(&a4_pdf).unwrap_or_else(|_| a4_pdf.clone());
        if overwrite_pdf || (!a4_pdf.exists() && !released.contains(&a4_abs)) {
            calibre_helper::to_pdf(
                &epub_min_2cols,
                None,
                "a4",
                None,
                true,
                overwrite_pdf,
                chapter_page_breaks,
            )?;
        }

        let a5_pdf = PathBuf::from(
            suf_re
                .replace(&epub_min_notoc.to_string_lossy(), "_a5.pdf")
                .into_owned(),
        );
        let a5_abs = fs::canonicalize(&a5_pdf).unwrap_or_else(|_| a5_pdf.clone());
        if overwrite_pdf || (!a5_pdf.exists() && !released.contains(&a5_abs)) {
            calibre_helper::to_pdf(
                &epub_min_notoc,
                None,
                "a5",
                None,
                true,
                overwrite_pdf,
                chapter_page_breaks,
            )?;
        }

        for b in booklets {
            if b.page_size.contains("a4") {
                let pat = a4_pdf.to_string_lossy().replace(".pdf", "_*booklet.pdf");
                let has_existing = glob::glob(&pat).map(|g| g.count() > 0).unwrap_or(false);
                if overwrite_pdf || (!has_existing && a4_pdf.exists()) {
                    booklet_maker::to_booklet(
                        &a4_pdf,
                        None,
                        b.sig_pages.as_deref(),
                        Some("Part "),
                        Some(metadata),
                        10.0,
                        b.split_locus.as_deref(),
                    )?;
                }
            } else if b.page_size.contains("a5") && b.dup {
                let dup_path = PathBuf::from(a5_pdf.to_string_lossy().replace(".pdf", "_dup_booklet.pdf"));
                if overwrite_pdf || (!dup_path.exists() && a5_pdf.exists()) {
                    booklet_maker::duplicated_booklet(&a5_pdf, None)?;
                }
            }
        }
    }
    Ok(())
}

pub fn from_epub(
    epub_path: &Path,
    scripts: &[&str],
    booklets: &[BookletSpec],
    metadata: &HashMap<String, String>,
    overwrite: &str,
    chapter_page_breaks: bool,
) -> Result<(), String> {
    let mut all_scripts: Vec<Option<&str>> = vec![None];
    all_scripts.extend(scripts.iter().copied().map(Some));
    make_script_pdfs(
        epub_path,
        &all_scripts,
        booklets,
        metadata,
        overwrite,
        chapter_page_breaks,
    )
}
