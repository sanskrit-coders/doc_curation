use crate::scraping::html_scraper::souper;
use md_curation::content_processor::details::common::remove_details;
use md_curation::content_processor::details::model::Detail;
use md_curation::file::{MdFile, Metadata};
use md_curation::library::metadata_helper;
use md_curation::utils::text_utils::{edit_distance_match, svara_post_yogavaaha};
use regex::Regex;
use scraper::{Html, Selector};
use std::path::Path;
use url::Url;

pub fn fix_text(text: &str, muula_text: bool) -> String {
    let mut s = text.to_string();
    if muula_text {
        s = s
            .replace(':', "ः")
            .replace('\u{F11E}', "᳡")
            .replace('\u{F185}', "३॒॑")
            .replace('\u{F184}', "१॒॑");
        s = Regex::new(r"। *").unwrap().replace_all(&s, "।  \n").into_owned();
    }
    s = Regex::new(r"([३१]?)\u{F1A2}\u{F030}([३१]?)")
        .unwrap()
        .replace_all(&s, "$1$2॒॑")
        .into_owned();
    svara_post_yogavaaha(&s)
}

pub fn check_mantra_match(
    doc: &Html,
    dest_path: &Path,
    strip_svaras: bool,
) -> Result<(bool, String, f64), String> {
    let sel = Selector::parse(".mantra-bhag h3.vs-mantra").unwrap();
    let mut mantra_svara = doc
        .select(&sel)
        .next()
        .map(|e| e.text().collect::<Vec<_>>().join("").trim().to_string())
        .unwrap_or_default();
    let dest_str = dest_path.to_string_lossy();
    if dest_str.contains("atharva") {
        mantra_svara = fix_text(&mantra_svara, true);
    }
    let mula_path = Path::new(&dest_str.replace("sarvASh_TIkAH", "mUlam")).to_path_buf();
    let mut mf = MdFile::new(mula_path.to_string_lossy().into_owned(), None);
    if !mula_path.exists() {
        mf.dump_to_file(&Metadata::new(), &mantra_svara, false, false)
            .map_err(|e| e.to_string())?;
        let _ = metadata_helper::set_title_from_filename(&mut mf, None, true, false, None);
        let _ = metadata_helper::add_init_words_to_title(&mut mf, 2, None, "devanagari", false, false);
        return Ok((false, mantra_svara, 0.0));
    }
    let (_, content) = mf.read().map_err(|e| e.to_string())?;
    let clean = remove_details(&content, None, false, false, false).map_err(|e| e.to_string())?;
    let (has_match, dist) = edit_distance_match(&clean, &mantra_svara, 0.3, strip_svaras);
    Ok((has_match, mantra_svara, dist))
}

pub fn update_muula(dest_path: &Path, mantra_svara: &str, insertion_mode: &str) -> Result<(), String> {
    let mula_path = dest_path.to_string_lossy().replace("sarvASh_TIkAH", "mUlam");
    let mut mf = MdFile::new(mula_path, None);
    let (_, mut content) = mf.read().map_err(|e| e.to_string())?;
    let detail = Detail::new(Some("मूलम् (VS)".to_string()), mantra_svara.to_string());
    if insertion_mode == "add_detail" && !content.contains("मूलम् (VS)") {
        content = format!("{content}\n\n{}", detail.to_md_html(None).map_err(|e| e.to_string())?);
    } else if insertion_mode == "all_detail" {
        let old = Detail::new(Some("मूलम् (VC)".to_string()), content);
        content = format!(
            "{}\n\n{}",
            old.to_md_html(None).map_err(|e| e.to_string())?,
            detail.to_md_html(None).map_err(|e| e.to_string())?
        );
    } else if insertion_mode == "replace" {
        content = detail.to_md_html(None).map_err(|e| e.to_string())?;
    }
    mf.replace_content_metadata(Some(&content), None, false, false)
        .map_err(|e| e.to_string())
}

pub fn comments_from_div(div: scraper::ElementRef<'_>, commentaries_needed: &[&str]) -> Vec<Detail> {
    let mut out = Vec::new();
    let hsel = Selector::parse(".card-header h3").unwrap();
    let Some(tdiv) = div.select(&hsel).next() else {
        return out;
    };
    let mut title = Regex::new(r"\s+")
        .unwrap()
        .replace_all(tdiv.text().collect::<Vec<_>>().join("").trim(), " ")
        .into_owned();
    if !commentaries_needed.iter().any(|k| title.contains(k)) {
        return out;
    }
    if title.contains("Tulsi Ram") {
        title = "Tulsi Ram (AS, En)".to_string();
    }
    let bsel = Selector::parse("div.bhashya-p").unwrap();
    let Some(bdiv) = div.select(&bsel).next() else {
        return out;
    };
    for css in [".alert p.mb-0", r#"div[style*="font-size: 1.1rem;"]"#] {
        if let Ok(sel) = Selector::parse(css) {
            if let Some(tag) = bdiv.select(&sel).next() {
                let txt = tag.text().collect::<Vec<_>>().join("");
                out.push(Detail::new(Some(format!("{title} - विषयः")), txt));
            }
        }
    }
    out
}

pub fn dump_mantra_details(
    dest_path: &Path,
    url: &str,
    muula_insertion_mode: &str,
) -> Result<Option<String>, String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let bsel = Selector::parse("a.rounded-sm.border-dark").unwrap();
    let btns: Vec<_> = doc.select(&bsel).collect();
    if btns.len() < 2 {
        return Ok(None);
    }
    let base = Url::parse("https://vedicscriptures.in/atharvaveda/").unwrap();
    let next_url = btns
        .last()
        .and_then(|b| b.value().attr("href"))
        .and_then(|h| base.join(h).ok())
        .map(|u| u.to_string());
    if dest_path.to_string_lossy().contains("SKIP") {
        return Ok(next_url);
    }
    let (has_match, mantra_svara, dist) = check_mantra_match(&doc, dest_path, false)?;
    if !has_match {
        return Ok(next_url);
    }
    if dist != 0.0 || muula_insertion_mode == "replace" {
        update_muula(dest_path, &mantra_svara, muula_insertion_mode)?;
    }
    Ok(next_url)
}
