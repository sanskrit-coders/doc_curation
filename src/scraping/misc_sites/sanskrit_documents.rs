use curation_utils::file_helper::clean_file_path;
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::markdownify_plain_text;
use scraper::{Html, Selector};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn get_text(src_file: &Path) -> Result<String, String> {
    let contents = fs::read_to_string(src_file).map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&contents);
    let sel = Selector::parse("pre#content").unwrap();
    let texts: Vec<String> = doc
        .select(&sel)
        .map(|el| el.text().collect::<Vec<_>>().join(""))
        .collect();
    if texts.is_empty() {
        return Ok(String::new());
    }
    Ok(markdownify_plain_text(&texts.join("\n\n")))
}

pub fn get_metadata(src_file: &Path) -> HashMap<String, String> {
    let Ok(contents) = fs::read_to_string(src_file) else {
        return HashMap::new();
    };
    let doc = Html::parse_document(&contents);
    let sel = Selector::parse("pre.inf").unwrap();
    let Some(el) = doc.select(&sel).next() else {
        return HashMap::new();
    };
    let info_text = el.text().collect::<Vec<_>>().join("").replace("% ", "");
    let mut meta = HashMap::new();
    for line in info_text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            meta.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    meta
}

pub fn dump_markdown(src_file: &Path, dest_file: &Path) -> Result<(), String> {
    let raw_meta = get_metadata(src_file);
    let text = get_text(src_file)?;
    let itx = raw_meta.get("itxtitle").map(String::as_str).unwrap_or("");
    let title = sanscript::transliterate_named(itx, "optitrans", "devanagari")
        .unwrap_or_else(|| itx.to_string());
    let mut meta = Metadata::new();
    for (k, v) in raw_meta {
        meta.insert(k, Value::String(v));
    }
    meta.insert("title".to_string(), Value::String(title));
    let mut mf = MdFile::new(dest_file.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
    mf.dump_to_file(&meta, &text, false, false)
        .map_err(|e| e.to_string())
}

pub fn markdownify_all(src_dir: &Path, dest_dir: &Path, overwrite: bool) -> Result<(), String> {
    let pat = format!("{}/**/doc_*/*.html", src_dir.display());
    let mut paths: Vec<PathBuf> = glob::glob(&pat)
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    paths.sort();
    let src_s = src_dir.to_string_lossy();
    let dst_s = dest_dir.to_string_lossy();
    for src_p in paths {
        let meta = get_metadata(&src_p);
        if meta.is_empty() {
            continue;
        }
        let Some(itx) = meta.get("itxtitle") else { continue };
        let fname = format!("{}.md", itx.trim());
        let parent_str = src_p
            .parent()
            .unwrap_or(src_dir)
            .to_string_lossy()
            .replace(src_s.as_ref(), dst_s.as_ref());
        let joined = PathBuf::from(parent_str)
            .join(fname)
            .to_string_lossy()
            .replace("sanskritdocuments.org/", "");
        let dest_p = PathBuf::from(clean_file_path(&joined));
        if !dest_p.exists() || overwrite {
            dump_markdown(&src_p, &dest_p)?;
        }
    }
    Ok(())
}
