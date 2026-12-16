use crate::sanskrit::fixer::fix_lazy_anusvaara;
use curation_utils::file_helper::clean_file_path;
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub fn get_filename(source_html: &Path) -> Result<String, String> {
    let contents = String::from_utf8_lossy(&fs::read(source_html).map_err(|e| e.to_string())?).into_owned();
    let doc = Html::parse_document(&contents);
    let sel = Selector::parse("title").unwrap();
    let title = doc
        .select(&sel)
        .next()
        .map(|e| e.text().collect::<Vec<_>>().join(""))
        .unwrap_or_default();
    if title.trim().is_empty() {
        return Ok(source_html
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("out.md")
            .replace("htm", "md"));
    }
    let opt = sanscript::transliterate_named(&title, "iast", "optitrans").unwrap_or(title);
    Ok(clean_file_path(&format!("{}.md", opt.trim())))
}

pub fn dump_devanaagarii(source_html: &Path, dest_file: &Path, overwrite: bool) -> Result<(), String> {
    if dest_file.exists() && !overwrite {
        return Ok(());
    }
    let contents = String::from_utf8_lossy(&fs::read(source_html).map_err(|e| e.to_string())?).into_owned();
    let doc = Html::parse_document(&contents);
    let sel = Selector::parse("title").unwrap();
    let title = doc
        .select(&sel)
        .next()
        .map(|e| e.text().collect::<Vec<_>>().join("").trim().to_string())
        .unwrap_or_default();
    let full_txt: String = doc.root_element().text().collect();
    let lines: Vec<&str> = full_txt.split('\n').collect();
    let marker = "http://gretil.sub.uni-goettingen.de/gretil.htm";
    let split_idx = lines.iter().position(|l| l.trim() == marker).unwrap_or(lines.len());
    let intro = format!("\n\n## Intro\n{}", lines[..split_idx].join("  \n"));
    let iast_tail = if split_idx + 1 < lines.len() {
        lines[split_idx + 1..].join("  \n")
    } else {
        String::new()
    };
    let mut text = Regex::new(r"(  \n){3,}")
        .unwrap()
        .replace_all(&iast_tail, "\n\n")
        .into_owned();
    if source_html.to_string_lossy().contains("4_drav") {
        let mut opts = sanscript::tamil::TamilTransliterateOptions::default();
        opts.source_script = "iso".to_string();
        opts.dest_script = "tamil".to_string();
        text = sanscript::tamil::transliterate_tamil_with_options(&text, &opts).unwrap_or(text);
    } else {
        text = sanscript::transliterate_named(&text, "iast", "devanagari").unwrap_or(text);
        text = fix_lazy_anusvaara(&text, "devanagari", true);
    }
    let full = format!("{intro}\n\n## पाठः\n{text}");
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title));
    let mut mf = MdFile::new(dest_file.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
    mf.dump_to_file(&meta, &full, false, false)
        .map_err(|e| e.to_string())
}
