//! Browser automation scraping helpers (`doc_curation.scraping.html_scraper.selenium`) via `curation_utils::scraping::BrowserSession`.

use curation_utils::scraping::BrowserSession;
use md_curation::file::{MdFile, Metadata};
use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use url::Url;

pub fn get_soup(browser: &BrowserSession) -> Result<Html, String> {
    let html = browser.page_source().map_err(|e| e.to_string())?;
    Ok(Html::parse_document(&html))
}

pub fn get_text(browser: &BrowserSession, text_css_selector: &str) -> Result<String, String> {
    let html = browser.page_source().map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse(text_css_selector).map_err(|e| format!("{e:?}"))?;
    let parts: Vec<String> = doc
        .select(&sel)
        .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(parts.join("\n\n"))
}

pub fn get_title(browser: &BrowserSession, title_css_selector: Option<&str>) -> String {
    let Some(css) = title_css_selector else {
        return "UNKNOWN_TITLE".to_string();
    };
    let Ok(html) = browser.page_source() else {
        return "UNKNOWN_TITLE".to_string();
    };
    let doc = Html::parse_document(&html);
    let Ok(sel) = Selector::parse(css) else {
        return "UNKNOWN_TITLE".to_string();
    };
    doc.select(&sel)
        .next()
        .map(|el| el.text().collect::<Vec<_>>().join("").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "UNKNOWN_TITLE".to_string())
}

pub fn click_css(browser: &BrowserSession, css: &str, post_wait_secs: f64) -> Result<bool, String> {
    let v = browser
        .execute_script(
            "var el = document.querySelector(arguments[0]); if (!el) return false; el.click(); return true;",
            vec![json!(css)],
        )
        .map_err(|e| e.to_string())?;
    let clicked = v.as_bool().unwrap_or(false);
    if clicked && post_wait_secs > 0.0 {
        std::thread::sleep(std::time::Duration::from_secs_f64(post_wait_secs));
    }
    Ok(clicked)
}

pub fn click_link_by_text(
    browser: &BrowserSession,
    element_text: &str,
    ordinal: isize,
    post_wait_secs: f64,
) -> Result<bool, String> {
    let v = browser
        .execute_script(
            "var txt = arguments[0]; var ord = arguments[1]; \
             var links = Array.from(document.querySelectorAll('a')).filter(a => a.textContent.trim() === txt); \
             if (!links.length) return false; \
             var idx = ord < 0 ? links.length + ord : ord; \
             if (idx < 0 || idx >= links.length) return false; \
             links[idx].click(); return true;",
            vec![json!(element_text), json!(ordinal)],
        )
        .map_err(|e| e.to_string())?;
    let clicked = v.as_bool().unwrap_or(false);
    if clicked && post_wait_secs > 0.0 {
        std::thread::sleep(std::time::Duration::from_secs_f64(post_wait_secs));
    }
    Ok(clicked)
}

pub fn dump_text_from_element(
    browser: &BrowserSession,
    url: &str,
    outfile_path: &Path,
    text_css_selector: &str,
    title_css_selector: Option<&str>,
    heading_class: Option<&str>,
    skip_existing: bool,
) -> Result<(), String> {
    if outfile_path.exists() && skip_existing {
        return Ok(());
    }
    browser.get(url).map_err(|e| e.to_string())?;
    if let Some(p) = outfile_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let doc = get_soup(browser)?;
    let sel = Selector::parse(text_css_selector).map_err(|e| format!("{e:?}"))?;
    let mut out = String::new();
    for el in doc.select(&sel) {
        let t = el.text().collect::<Vec<_>>().join("");
        let is_h = heading_class.is_some_and(|hc| el.value().attr("class") == Some(hc));
        if is_h {
            out.push_str(&format!("\n\n## {t}\n"));
        } else {
            out.push_str(&format!("{}\n", t.replace('\n', "  \n")));
        }
    }
    fs::write(outfile_path, &out).map_err(|e| e.to_string())?;
    if let Some(tcss) = title_css_selector {
        let title = get_title(browser, Some(tcss));
        let mut mf = MdFile::new(outfile_path.to_string_lossy().into_owned(), None);
        mf.set_title(&title, true, false).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn dump_pages(
    browser: &BrowserSession,
    url: &str,
    out_path: &Path,
    next_button_css: &str,
    content_css: &str,
    page_id_css_selector: Option<&str>,
    wait_between_requests: f64,
    skip_existing: bool,
) -> Result<(), String> {
    if out_path.exists() && skip_existing {
        return Ok(());
    }
    browser.get(url).map_err(|e| e.to_string())?;
    if let Some(p) = out_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let mut out = String::new();
    let mut page_number = 1usize;
    let mut prev_page_id = String::from("DUMMY");
    loop {
        let page_id = if let Some(pid_css) = page_id_css_selector {
            let v = browser
                .execute_script(
                    "var el = document.querySelector(arguments[0]); if (!el) return ''; \
                     return el.tagName.toLowerCase() === 'input' ? el.value : el.textContent.trim();",
                    vec![json!(pid_css)],
                )
                .map_err(|e| e.to_string())?;
            let s = v.as_str().unwrap_or("").trim().to_string();
            if s == prev_page_id || s.is_empty() {
                break;
            }
            s
        } else {
            format!("{page_number:03}")
        };
        let text = get_text(browser, content_css)?;
        out.push_str(&format!("[[{page_id}]]\n\n{text}\n\n"));
        let has_next = browser
            .execute_script(
                "var b = document.querySelector(arguments[0]); \
                 if (!b || b.getAttribute('disabled') === 'true' || b.disabled) return false; \
                 b.click(); return true;",
                vec![json!(next_button_css)],
            )
            .map_err(|e| e.to_string())?
            .as_bool()
            .unwrap_or(false);
        if !has_next {
            break;
        }
        if wait_between_requests > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(wait_between_requests));
        }
        page_number += 1;
        prev_page_id = page_id;
    }
    fs::write(out_path, out).map_err(|e| e.to_string())
}

pub fn get_urls(
    browser: &BrowserSession,
    dest_dir: &Path,
    list_url: &str,
    url_css: &str,
    base_url: Option<&str>,
    scroll_pause: f64,
    scroll_btn_css: Option<&str>,
    use_url_cache: bool,
) -> Result<Vec<String>, String> {
    let url_md_path = dest_dir.join("urls.md");
    let mut mf = MdFile::new(url_md_path.to_string_lossy().into_owned(), None);
    let base = Url::parse(base_url.unwrap_or(list_url)).ok();
    if !use_url_cache {
        let html = browser
            .scroll_until_stable(Some(list_url), scroll_pause, "body", scroll_btn_css, 3, 120.0)
            .map_err(|e| e.to_string())?;
        let doc = Html::parse_document(&html);
        let sel = Selector::parse(url_css).map_err(|e| format!("{e:?}"))?;
        let urls: Vec<String> = doc
            .select(&sel)
            .filter_map(|el| el.value().attr("href"))
            .map(|href| {
                base.as_ref()
                    .and_then(|b| b.join(href).ok())
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| href.to_string())
            })
            .filter(|u| !u.is_empty())
            .collect();
        let mut meta = Metadata::new();
        meta.insert("title".to_string(), Value::String("URLs".to_string()));
        mf.dump_to_file(&meta, &urls.join("\n"), false, false)
            .map_err(|e| e.to_string())?;
        Ok(urls)
    } else {
        let (_, body) = mf.read().map_err(|e| e.to_string())?;
        Ok(body
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect())
    }
}
