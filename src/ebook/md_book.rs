//! Markdown book assembly and script-variant generation (`doc_curation.ebook.md_book`).

use md_curation::content_processor::details::transformer::{
    add_detail_footnotes, dedetailsify, detail_remover, transform_details_with_soup, DetailsCss,
};
use md_curation::content_processor::embed_helper::remove_embeds;
use md_curation::content_processor::footnote::helper::{add_for_links, to_plain_footnotes};
use md_curation::content_processor::transliterate as cp_transliterate;
use md_curation::file::{MdFile, Metadata};
use md_curation::library::combination::make_full_text_md;
use regex::Regex;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn title_from_path(dir_path: &Path) -> Option<String> {
    let s = dir_path.to_string_lossy().into_owned();
    let tome_re = Regex::new(r"^(.+)/([^/]+)/(?:sarva-prastutiH|mUlam)/?$").unwrap();
    if let Some(cap) = tome_re.captures(&s) {
        let ref_dir = PathBuf::from(&cap[1]).join(&cap[2]);
        let mut ref_idx = MdFile::new(ref_dir.join("_index.md").to_string_lossy().into_owned(), None);
        let base_name = dir_path.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if base_name == "sarva-prastutiH" || base_name == "mUlam" {
            return ref_idx.get_title(false, false, None).ok().flatten();
        }
        let mut cur_idx = MdFile::new(dir_path.join("_index.md").to_string_lossy().into_owned(), None);
        return cur_idx
            .get_title(false, false, Some(&ref_dir.to_string_lossy()))
            .ok()
            .flatten();
    }
    let mut cur_idx = MdFile::new(dir_path.join("_index.md").to_string_lossy().into_owned(), None);
    cur_idx.get_title(false, false, None).ok().flatten()
}

pub fn make_script_mds(md_path: &Path, scripts: &[&str]) -> Result<(), String> {
    let parent = md_path.parent().unwrap_or_else(|| Path::new("."));
    let fname = md_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid md_path")?;
    for &script in scripts {
        let script_dir = parent.join(script);
        fs::create_dir_all(&script_dir).map_err(|e| e.to_string())?;
        let script_md_path = script_dir.join(fname);
        fs::copy(md_path, &script_md_path).map_err(|e| e.to_string())?;
        let mut mf = MdFile::new(script_md_path.to_string_lossy().into_owned(), None);
        let (meta, c) = mf.read().map_err(|e| e.to_string())?;
        let new_c = cp_transliterate(&c, "devanagari", script).map_err(|e| e.to_string())?;
        mf.dump_to_file(&meta, &new_c, false, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        let rel = entry.path().strip_prefix(src).map_err(|e| e.to_string())?;
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else if entry.file_type().is_file() {
            if let Some(p) = target.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn prep_full_md(
    omit_pattern: Option<&str>,
    md_path: &Path,
    overwrite: &str,
    source_dir: &Path,
    metadata: &Metadata,
    base_url: &str,
    appendix: Option<&Path>,
    detail_to_footnote: bool,
    scripts: &[&str],
) -> Result<MdFile, String> {
    let ow_re = Regex::new(overwrite).map_err(|e| e.to_string())?;
    let ow_md = ow_re.is_match("md");
    let mut full_md_path = source_dir.join("full.md");
    if !full_md_path.exists() || ow_md {
        let created = make_full_text_md(
            &source_dir.to_string_lossy(),
            omit_pattern,
            ow_md,
            false,
        )
        .map_err(|e| e.to_string())?;
        if let Some(p) = created {
            full_md_path = PathBuf::from(p);
        }
    }
    let out_dir = md_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::copy(&full_md_path, md_path).map_err(|e| e.to_string())?;

    let src_images = source_dir.join("images");
    if src_images.is_dir() {
        copy_dir_all(&src_images, &out_dir.join("images"))?;
    }

    let mut md_file = MdFile::new(md_path.to_string_lossy().into_owned(), None);
    if let Some(book_title) = title_from_path(source_dir) {
        md_file
            .set_title(&book_title, true, false)
            .map_err(|e| e.to_string())?;
    }

    let (mut meta, c) = md_file.read().map_err(|e| e.to_string())?;
    let mut content = c;
    if let Some(ap) = appendix {
        if ap.is_file() {
            let mut amf = MdFile::new(ap.to_string_lossy().into_owned(), None);
            if let Ok((ameta, acontent)) = amf.read() {
                let atitle = ameta
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Appendix");
                let mut app_txt = format!("# Appendix - {atitle}\n\n{acontent}");
                let fig_re = Regex::new(r"(?m)(?:^|\n)!\[[^\]]*\]\([^\)]+\) *\n(?:\{[^\}]+\}\n)?").unwrap();
                app_txt = fig_re.replace_all(&app_txt, "").into_owned();
                content = format!("{content}\n\n{app_txt}");
            }
        }
    }
    let rel_re = Regex::new(r"(!?\[[^\]]*\]\()\.\./([^\)\s]+)(\))").unwrap();
    content = rel_re.replace_all(&content, "$1$2$3").into_owned();
    let abs_re = Regex::new(r"(!?\[[^\]]*\]\()/([^\)\s]+)(\))").unwrap();
    content = abs_re
        .replace_all(&content, format!("${{1}}{base_url}/${{2}}${{3}}").as_str())
        .into_owned();

    let open_fix_re = Regex::new(r#"(?i)(<details\b[^>]*?)\sopen(?:=(?:"[^"]*"|'[^']*'|[^\s>]*))?(\s|/?>)"#).unwrap();
    content = open_fix_re
        .replace_all(&content, |caps: &regex::Captures| {
            format!("{} open=\"\"{}", &caps[1], &caps[2])
        })
        .into_owned();
    let title_xf = |x: &str| -> String {
        Regex::new(r"^विश्वास-प्रस्तुतिः")
            .unwrap()
            .replace(x, "वि॰प्र॰")
            .into_owned()
    };
    content = transform_details_with_soup(
        &content,
        None,
        Some(&title_xf),
        Some("विश्वास-प्रस्तुतिः.*"),
        None,
        DetailsCss::All,
    )
    .map_err(|e| e.to_string())?;
    content = remove_embeds(&content);
    let loading_re = Regex::new(r" *\.\.\.\{Loading\}\.\.\.").unwrap();
    content = loading_re.replace_all(&content, "").into_owned();
    if detail_to_footnote {
        content = add_detail_footnotes(&content, true).map_err(|e| e.to_string())?;
    }
    content = to_plain_footnotes(&content);
    for (k, v) in metadata {
        meta.insert(k.clone(), v.clone());
    }
    let _ = Value::Null;
    md_file
        .dump_to_file(&meta, &content, false, false)
        .map_err(|e| e.to_string())?;

    make_script_mds(md_path, scripts)?;
    Ok(md_file)
}

#[allow(clippy::too_many_arguments)]
pub fn make_min_full_md(
    md_path: &Path,
    detail_pattern_to_remove: Option<&str>,
    detail_pattern_to_extract: Option<&str>,
    details_pattern_to_prefix: Option<&str>,
    scripts: &[&str],
    md_filter: Option<&dyn Fn(&str) -> String>,
) -> Result<PathBuf, String> {
    let md_min_str = md_path.to_string_lossy().replace(".md", "_min.md");
    let md_path_min = PathBuf::from(md_min_str);
    fs::copy(md_path, &md_path_min).map_err(|e| e.to_string())?;
    let mut mf = MdFile::new(md_path_min.to_string_lossy().into_owned(), None);
    let (meta, c) = mf.read().map_err(|e| e.to_string())?;
    let mut content = if let Some(flt) = md_filter {
        flt(&c)
    } else {
        c
    };
    if let Some(rm_pat) = detail_pattern_to_remove {
        if !rm_pat.is_empty() {
            content = detail_remover(&content, Some(rm_pat), DetailsCss::All)
                .map_err(|e| e.to_string())?;
        }
    }
    if let Some(ext_pat) = detail_pattern_to_extract {
        if !ext_pat.is_empty() {
            content = dedetailsify(&content, Some(ext_pat), &|_| String::new())
                .map_err(|e| e.to_string())?;
        }
    }
    if let Some(pref_pat) = details_pattern_to_prefix {
        content = dedetailsify(&content, Some(pref_pat), &|t| t.to_string())
            .map_err(|e| e.to_string())?;
    }
    let open_re = Regex::new(r"(?m)<details>").unwrap();
    content = open_re.replace_all(&content, r#"<details open="">"#).into_owned();
    content = content.replace("विस्तारः (द्रष्टुं नोद्यम्)", "विस्तारः");
    content = add_for_links(&content, "लिङ्क्").map_err(|e| e.to_string())?;
    content = to_plain_footnotes(&content);
    mf.dump_to_file(&meta, &content, false, false)
        .map_err(|e| e.to_string())?;
    make_script_mds(&md_path_min, scripts)?;
    Ok(md_path_min)
}

pub fn remove_full_mds(source_dir: &Path) -> Result<usize, String> {
    let mut removed = 0usize;
    for entry in WalkDir::new(source_dir).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() && entry.file_name().to_str() == Some("full.md") {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
            removed += 1;
        }
    }
    Ok(removed)
}
