//! Port of `doc_curation.ebook`.

pub mod calibre_helper;
pub mod docx_to_md;
pub mod epub;
pub mod md_book;
pub mod pandoc_helper;
pub mod pdf_book;
pub mod projects;

use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn get_book_path(source_dir: &Path, out_path: &Path) -> PathBuf {
    let mut cur_src = source_dir.to_path_buf();
    let mut book_name = cur_src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    if matches!(book_name.as_str(), "sarva-prastutiH" | "sa-sUtra-prastutiH" | "mUlam") {
        if let Some(p) = cur_src.parent() {
            cur_src = p.to_path_buf();
            book_name = cur_src
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
        }
    }
    let out_str = out_path.to_string_lossy();
    let last_seg = book_name.split('_').next_back().unwrap_or(&book_name);
    let mut book_dir = out_path.to_path_buf();
    if !out_str.contains(&book_name) || !out_str.contains(last_seg) {
        book_dir = out_path.join(&book_name);
    }
    let dir_base = book_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&book_name)
        .to_string();
    book_dir.join(dir_base)
}

pub fn make_out_path(author: Option<&str>, dir_path: &Path, base_out: Option<&Path>) -> PathBuf {
    let mut out = base_out
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/"));
    if let Some(a) = author {
        out = out.join(a);
    }
    let re = Regex::new(r"^(.+)/([^/]+)/(?:sarva-prastutiH|mUlam)/?$").unwrap();
    let s = dir_path.to_string_lossy();
    if let Some(cap) = re.captures(&s) {
        out = out.join(&cap[2]);
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn make_all(
    source_dir: &Path,
    out_path: &Path,
    omit_pattern: Option<&str>,
    css_path: Option<&Path>,
    metadata: Option<&md_curation::file::Metadata>,
    file_split_level: usize,
    toc_depth: usize,
    overwrite: &str,
    appendix: Option<&Path>,
    detail_pattern_to_extract: Option<&str>,
    detail_pattern_to_remove: Option<&str>,
    details_pattern_to_prefix: Option<&str>,
    scripts: &[&str],
    booklets: &[pdf_book::pdf_maker::BookletSpec],
    cleanup: bool,
    md_filter: Option<&dyn Fn(&str) -> String>,
    chapter_page_breaks: bool,
) -> Result<(), String> {
    let base_book = get_book_path(source_dir, out_path);
    let epub_path = PathBuf::from(format!("{}.epub", base_book.display()));
    let md_path = PathBuf::from(format!("{}.md", base_book.display()));
    let md_path_min = PathBuf::from(format!("{}_min.md", base_book.display()));

    let ow_re = Regex::new(overwrite).map_err(|e| e.to_string())?;
    let mut eff_ow = overwrite.to_string();
    let meta_in = metadata.cloned().unwrap_or_default();

    let mut md_file = if !md_path.exists() || ow_re.is_match("md") {
        let mf = md_book::prep_full_md(
            omit_pattern,
            &md_path,
            overwrite,
            source_dir,
            &meta_in,
            "https://vishvAsa.github.io",
            appendix,
            false,
            &["iso"],
        )?;
        if cleanup {
            let _ = md_book::remove_full_mds(source_dir)?;
        }
        md_book::make_min_full_md(
            &md_path,
            detail_pattern_to_remove,
            detail_pattern_to_extract,
            details_pattern_to_prefix,
            &["iso"],
            md_filter,
        )?;
        eff_ow = ".*".to_string();
        mf
    } else {
        let mf = md_curation::file::MdFile::new(md_path.to_string_lossy().into_owned(), None);
        if !md_path_min.exists() || ow_re.is_match("min_md") {
            md_book::make_min_full_md(
                &md_path,
                detail_pattern_to_remove,
                detail_pattern_to_extract,
                details_pattern_to_prefix,
                &["iso"],
                md_filter,
            )?;
        }
        mf
    };
    let (meta_loaded, _) = md_file.read().map_err(|e| e.to_string())?;

    let eff_re = Regex::new(&eff_ow).map_err(|e| e.to_string())?;
    if !epub_path.exists() || eff_re.is_match("epub") {
        epub::epub_from_md_file(
            &md_path,
            &epub_path,
            css_path,
            &meta_loaded,
            file_split_level,
            toc_depth,
            scripts,
            &eff_ow,
            chapter_page_breaks,
        )?;
        eff_ow = ".*".to_string();
    }

    let pdf_re = Regex::new(&eff_ow).map_err(|e| e.to_string())?;
    if pdf_re.is_match("pdf") || pdf_re.is_match("missing") {
        let mut str_meta = HashMap::new();
        for (k, v) in &meta_loaded {
            if let Some(s) = v.as_str() {
                str_meta.insert(k.clone(), s.to_string());
            }
        }
        pdf_book::pdf_maker::from_epub(
            &epub_path,
            scripts,
            booklets,
            &str_meta,
            &eff_ow,
            chapter_page_breaks,
        )?;
    }
    Ok(())
}
