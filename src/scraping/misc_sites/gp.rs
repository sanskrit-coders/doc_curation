use curation_utils::scraping::BrowserSession;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::json;
use std::fs;
use std::path::Path;

pub fn get_book_browser(url: &str) -> Result<BrowserSession, String> {
    let browser = BrowserSession::new_chrome(false).map_err(|e| e.to_string())?;
    browser.get(url).map_err(|e| e.to_string())?;
    std::thread::sleep(std::time::Duration::from_secs(6));
    let _ = browser.execute_script(
        "var links = Array.from(document.querySelectorAll('a')).filter(a => a.textContent.trim() === 'पुस्तक पढ़ें'); \
         if (links.length) links[0].click();",
        vec![],
    );
    loop {
        let has_prev = browser
            .execute_script(
                "var p = document.querySelector('#prev'); \
                 if (!p || (p.getAttribute('style') || '').includes('hidden')) return false; \
                 p.click(); return true;",
                vec![],
            )
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !has_prev {
            break;
        }
    }
    Ok(browser)
}

pub fn get_page_content(browser: &BrowserSession) -> Result<String, String> {
    loop {
        let v = browser
            .execute_script(
                "var f = document.querySelector('iframe'); return f ? (f.getAttribute('srcdoc') || '') : '';",
                vec![],
            )
            .map_err(|e| e.to_string())?;
        let srcdoc = v.as_str().unwrap_or("");
        if srcdoc.is_empty() {
            continue;
        }
        let doc = Html::parse_document(srcdoc);
        let sel = Selector::parse("body>div").unwrap();
        if let Some(el) = doc.select(&sel).next() {
            return Ok(el.inner_html().replace('ॺ', "्य"));
        }
    }
}

pub fn dump_book(url: &str, dest_html_path: &Path, final_url_check: Option<&dyn Fn(&str) -> bool>) -> Result<(), String> {
    let dest = if dest_html_path.to_string_lossy().ends_with(".html") {
        dest_html_path.to_path_buf()
    } else {
        let base = url.rsplit('/').next().unwrap_or("book");
        let clean = Regex::new(r"-%28.+").unwrap().replace(base, "");
        dest_html_path.join(format!("{clean}.html"))
    };
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let browser = get_book_browser(url)?;
    let mut out = String::new();
    let mut prev_part = String::new();
    loop {
        let part = get_page_content(&browser)?;
        let cur_url = browser
            .execute_script("return window.location.href;", vec![])
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        if let Some(chk) = final_url_check {
            if chk(&cur_url) {
                break;
            }
        }
        if part != prev_part {
            out.push_str(&part);
            out.push('\n');
        }
        prev_part = part;
        let has_next = browser
            .execute_script(
                "var n = document.querySelector('#next'); \
                 if (!n || (n.getAttribute('style') || '').includes('hidden')) return false; \
                 n.click(); return true;",
                vec![json!("")],
            )
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !has_next {
            break;
        }
    }
    fs::write(&dest, out).map_err(|e| e.to_string())
}
