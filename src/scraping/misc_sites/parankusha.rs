use crate::scraping::html_scraper::selenium;
use curation_utils::file_helper::clean_file_path;
use curation_utils::scraping::BrowserSession;
use md_curation::content_processor::details::model::Detail;
use md_curation::content_processor::transliterate;
use md_curation::file::{MdFile, Metadata};
use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub fn get_logged_in_browser(user: &str, pass: &str, headless: bool) -> Result<BrowserSession, String> {
    let browser = BrowserSession::new_firefox(headless).map_err(|e| e.to_string())?;
    browser
        .get("http://parankusan.cloudapp.net/Integrated/Texts.aspx")
        .map_err(|e| e.to_string())?;
    let _ = browser.execute_script(
        "document.getElementById('txtUserName').value = arguments[0]; document.getElementById('btnNext').click();",
        vec![json!(user)],
    );
    std::thread::sleep(std::time::Duration::from_secs(3));
    let _ = browser.execute_script(
        "document.getElementById('txtPassword').value = arguments[0]; document.getElementById('btnLogin').click();",
        vec![json!(pass)],
    );
    browser
        .get("http://parankusan.cloudapp.net/Integrated/Texts.aspx")
        .map_err(|e| e.to_string())?;
    Ok(browser)
}

pub fn deduce_text_name(browser: &BrowserSession, ordinal: Option<usize>) -> Result<String, String> {
    let html = browser.page_source().map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse("td>a.tv_0.tv_3").unwrap();
    let name = doc
        .select(&sel)
        .last()
        .map(|e| e.text().collect::<Vec<_>>().join("").trim().to_string())
        .ok_or("Missing td>a.tv_0.tv_3")?;
    Ok(match ordinal {
        None => name,
        Some(n) => format!("{n:02} {name}"),
    })
}

pub fn get_output_path(text_name: &str, outdir: &Path, source_script: Option<&str>) -> PathBuf {
    let tr = match source_script {
        None => text_name.to_string(),
        Some(s) => transliterate(text_name, s, "optitrans").unwrap_or_else(|_| text_name.to_string()),
    };
    outdir.join(format!("{}.md", clean_file_path(&tr)))
}

pub fn browse_get_text(
    browser: &BrowserSession,
    comment_mode: Option<&str>,
    source_script: Option<&str>,
) -> Result<String, String> {
    let html = browser.page_source().map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let row_sel = Selector::parse("#gvResults tr[valign='top']").unwrap();
    let td_sel = Selector::parse("td").unwrap();
    let span_sel = Selector::parse("span").unwrap();
    let mut text = String::new();

    for row in doc.select(&row_sel) {
        let tds: Vec<_> = row.select(&td_sel).collect();
        for (i, td) in tds.iter().enumerate() {
            let spans: Vec<_> = td.select(&span_sel).collect();
            if spans.is_empty() {
                continue;
            }
            let main_text = spans
                .into_iter()
                .map(|sp| {
                    sp.text()
                        .collect::<Vec<_>>()
                        .join("")
                        .trim()
                        .replace("\\n", "\n")
                        .replace('\n', "  \n")
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            let comment_id = if i > 0 {
                let t: String = tds[i - 1].text().collect();
                format!(" - {}", t.trim())
            } else {
                String::new()
            };
            let comment_tds = &tds[i + 1..];
            let eff_mode = if comment_tds.is_empty() { None } else { comment_mode };
            match eff_mode {
                Some("last") => {
                    let det = Detail::new(Some(format!("मूलम्{comment_id}")), main_text);
                    text.push_str(&format!("\n\n{}\n\n", det.to_md_html(Some("open")).unwrap_or_default()));
                    for ctd in comment_tds {
                        let ct = ctd.text().collect::<Vec<_>>().join("").trim().to_string();
                        if !ct.is_empty() {
                            let cdet = Detail::new(Some(format!("टीका{comment_id}")), ct);
                            text.push_str(&format!("\n\n{}\n\n", cdet.to_md_html(None).unwrap_or_default()));
                        }
                    }
                }
                Some("first") => {
                    for ctd in comment_tds {
                        let ct = ctd.text().collect::<Vec<_>>().join("").trim().to_string();
                        if !ct.is_empty() {
                            let mdet = Detail::new(Some(format!("मूलम्{comment_id}")), ct);
                            text.push_str(&format!("\n\n{}\n\n", mdet.to_md_html(Some("open")).unwrap_or_default()));
                        }
                    }
                    let cdet = Detail::new(Some(format!("टीका{comment_id}")), main_text);
                    text.push_str(&format!("\n\n{}\n\n", cdet.to_md_html(None).unwrap_or_default()));
                }
                _ => {
                    let det = Detail::new(Some(format!("मूलम्{comment_id}")), main_text);
                    text.push_str(&format!("\n\n{}\n\n", det.to_md_html(Some("open")).unwrap_or_default()));
                }
            }
        }
    }
    if let Some(s) = source_script {
        if s != "devanagari" {
            text = transliterate(&text, s, "devanagari").unwrap_or(text);
        }
    }
    Ok(text)
}

pub fn dump_to_file(
    browser: &BrowserSession,
    out_file_path: &Path,
    comment_mode: Option<&str>,
    text_name: Option<&str>,
    source_script: Option<&str>,
    overwrite: bool,
) -> Result<(), String> {
    if out_file_path.exists() && !overwrite {
        return Ok(());
    }
    let _ = selenium::get_soup(browser);
    let text = browse_get_text(browser, comment_mode, source_script)?;
    let title = match (text_name, source_script) {
        (None, Some(s)) => {
            let stem = out_file_path.file_stem().and_then(|x| x.to_str()).unwrap_or("");
            let _ = s;
            sanscript::transliterate_named(stem, "optitrans", "devanagari").unwrap_or_else(|| stem.to_string())
        }
        (Some(t), Some(s)) if s != "devanagari" => transliterate(t, s, "devanagari").unwrap_or_else(|_| t.to_string()),
        (Some(t), _) => t.to_string(),
        (None, None) => String::new(),
    };
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title));
    let mut mf = MdFile::new(out_file_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &text, false, false)
        .map_err(|e| e.to_string())
}
