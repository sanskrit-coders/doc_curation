use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::sanskrit::fixer::fix_lazy_anusvaara;
use crate::scraping::html_scraper::souper;
use curation_utils::file_helper::get_storage_name;
use fancy_regex::Regex as FRegex;
use md_curation::content_processor::details::model::Detail;
use md_curation::content_processor::transliterate;
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::{arrangement, metadata_helper};
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::path::Path;

pub fn dump_kirtana(url: &str, dest_path: &Path, overwrite: bool) -> Result<(), String> {
    let eff_url = if url.starts_with('/') {
        let id = Path::new(url)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        format!("https://www.andhrabharati.com/kIrtanalu/annamayya/kirtana.php?id={id}&dispScript=uc:de")
    } else {
        url.to_string()
    };
    let html = souper::get_html(&eff_url)?;
    let doc = Html::parse_document(&html);
    let get_txt = |css: &str| -> String {
        let Ok(sel) = Selector::parse(css) else { return String::new() };
        let Some(node) = doc.select(&sel).next() else { return String::new() };
        let raw = node.text().collect::<Vec<_>>().join("  \n").trim().to_string();
        let tr = transliterate(&raw, "telugu", "devanagari").unwrap_or(raw);
        fix_lazy_anusvaara(&tr, "devanagari", true).replace(':', " -")
    };
    let meta = get_txt("div.vol_reku");
    let composer = get_txt("div.vaggeyakara");
    let raaga = Regex::new(r"रागमु ?- ?")
        .unwrap()
        .replace(&get_txt("div.raga"), "")
        .trim()
        .to_string();
    let title_raw = get_txt("title");
    let title_parts: Vec<&str> = title_raw.split(" - ").collect();
    if title_parts.len() < 2 {
        return Err("Rate limited".to_string());
    }
    let title = title_parts.get(2).copied().unwrap_or(title_parts[1]).trim().to_string();
    let text = get_txt("div.content table");
    let meta_detail = Detail::new(
        Some("अधिगीतम्".to_string()),
        format!("{composer}  \n{raaga}  \n{meta}"),
    )
    .to_md_html(None)
    .map_err(|e| e.to_string())?;
    let content_detail = Detail::new(Some("मूलम्".to_string()), text.replace('\n', "  \n"))
        .to_md_html(Some("open"))
        .map_err(|e| e.to_string())?;
    let content = format!("{meta_detail}\n\n{content_detail}");

    let comp_s = get_storage_name(&composer, Some("devanagari"), None, "", false)
        .map_err(|e| e.to_string())?;
    let raaga_s = get_storage_name(&raaga, Some("devanagari"), None, "", false)
        .map_err(|e| e.to_string())?;
    let title_s = get_storage_name(&title, Some("devanagari"), None, "", false)
        .map_err(|e| e.to_string())?;
    let md_path = dest_path.join(comp_s).join(raaga_s).join(format!("{title_s}.md"));
    if md_path.exists() && !overwrite {
        return Ok(());
    }
    let mut md_meta = Metadata::new();
    md_meta.insert("title".to_string(), Value::String(title));
    md_meta.insert("composer".to_string(), Value::String(composer));
    md_meta.insert("raaga".to_string(), Value::String(raaga));
    md_meta.insert("upstream_url".to_string(), Value::String(eff_url));
    let mut mf = MdFile::new(md_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&md_meta, &content, false, false)
        .map_err(|e| e.to_string())?;
    let _ = arrangement::fix_index_files(
        &dest_path.to_string_lossy(),
        FrontmatterType::Toml,
        None,
        false,
        false,
    );
    Ok(())
}

pub fn get_article(url: &str) -> Result<(String, String, Html), String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let tsel = Selector::parse("font[size='7']").unwrap();
    let title = doc
        .select(&tsel)
        .next()
        .map(|e| e.text().collect::<Vec<_>>().join(""))
        .unwrap_or_default();
    let csel = Selector::parse("div.wmsect table td").unwrap();
    let c_html = doc
        .select(&csel)
        .last()
        .map(|e| e.html())
        .unwrap_or_default();
    let mut content = get_md_with_pandoc(&c_html, Some("html"), None)?;
    content = content.replace("\\|\\|", "॥").replace("\\|", "।");
    content = FRegex::new(r"\n(>[^\n]+)>(?=\n)")
        .unwrap()
        .replace_all(&content, "\n$1  ")
        .replace(" > ", " ");
    content = Regex::new(r"\[\\\[(\d+)\\\]\]\([^\)]+?\)")
        .unwrap()
        .replace_all(&content, "[^$1]")
        .into_owned();
    content = Regex::new(r"(\n\[\^\d+\])")
        .unwrap()
        .replace_all(&content, "$1:")
        .into_owned();
    content = format!("[[{title}\tSource: [AB]({url})]]\n\n{content}");
    Ok((content, title, doc))
}

pub fn dump_article(url: &str, outfile_path: &Path, title_prefix: &str, dry_run: bool) -> Result<Html, String> {
    let (content, title, doc) = get_article(url)?;
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(format!("{title_prefix} {title}")));
    let mut mf = MdFile::new(outfile_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())?;
    let _ = metadata_helper::set_filename_from_title(&mut mf, Some("telugu"), false, 80, dry_run, true, "", false);
    Ok(doc)
}
