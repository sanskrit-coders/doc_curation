use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::sanskrit::fixer::{fix_anunaasikaadi, fix_bad_visargas, fix_bad_vyanjanaantas};
use curation_utils::file_helper::get_storage_name;
use curation_utils::scraping::BrowserSession;
use md_curation::content_processor::{section_helper, space_helper};
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::arrangement;
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub const SCROLL_PAUSE: f64 = 6.0;

pub fn fix_text(text: &str) -> String {
    let mut s = Regex::new(r"</?div[^>]*>")
        .unwrap()
        .replace_all(text, "")
        .into_owned();
    s = Regex::new(r"\n\[Load More.+\n")
        .unwrap()
        .replace_all(&s, "")
        .into_owned();
    s = s.replace("\\|", "।");
    s = Regex::new(r"।।+").unwrap().replace_all(&s, "॥").into_owned();
    s = s
        .replace('ळ', "ल")
        .replace(':', "ः")
        .replace('s', "ऽ")
        .replace('ॆ', "े")
        .replace('ॊ', "ो")
        .replace("व्द्य", "द्व्य");
    s = fix_anunaasikaadi(&s, 2);
    s = fix_bad_visargas(&s);
    s = fix_bad_vyanjanaantas(&s);
    s = section_helper::bold_to_headings(&s, 2, true).unwrap_or(s);
    s = space_helper::fix_markup(&s);
    Regex::new(r"\n{3,}").unwrap().replace_all(&s, "\n\n").into_owned()
}

pub fn get_text(url: &str, browser: &BrowserSession) -> Result<(String, String), String> {
    let html = browser
        .scroll_until_stable(Some(url), SCROLL_PAUSE, "body", None, 3, 120.0)
        .map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let tsel = Selector::parse("li.mm-active>a.active").unwrap();
    let title = doc
        .select(&tsel)
        .next()
        .map(|e| fix_text(e.text().collect::<Vec<_>>().join("").trim()))
        .ok_or_else(|| format!("Can't grok title for {url}"))?;
    let csel = Selector::parse("div.main-content").unwrap();
    let c_html = doc
        .select(&csel)
        .next()
        .map(|e| e.html())
        .unwrap_or_default();
    let md = get_md_with_pandoc(&c_html, Some("html"), None)?;
    Ok((title, fix_text(md.trim())))
}

pub fn dump_text(
    url: &str,
    dest_path: &Path,
    browser: &BrowserSession,
    index_str: &str,
    overwrite: bool,
    dry_run: bool,
) -> Result<(), String> {
    if dest_path.exists() && !overwrite {
        return Ok(());
    }
    let (title, content) = get_text(url, browser)?;
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(format!("{index_str} {title}")));
    meta.insert("upstream_url".to_string(), Value::String(url.to_string()));
    let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())
}

pub fn process_ul_tree(ul_el: ElementRef<'_>, prefix: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let a_sel = Selector::parse("a").unwrap();
    let mut idx = 0usize;
    for child in ul_el.children() {
        let Some(li) = ElementRef::wrap(child) else { continue };
        if li.value().name() != "li" {
            continue;
        }
        let txt: String = li.text().collect();
        if txt.trim().eq_ignore_ascii_case("temp") {
            continue;
        }
        idx += 1;
        if let Some(a) = li.select(&a_sel).next() {
            let title: String = a.text().collect();
            let sub = get_storage_name(&format!("{idx:02}_{}", title.trim()), None, Some(40), "", false)
                .unwrap_or_else(|_| format!("{idx:02}"));
            let item_path = if prefix.is_empty() {
                sub
            } else {
                format!("{prefix}/{sub}")
            };
            if let Some(href) = a.value().attr("href") {
                if href.starts_with("http") {
                    map.insert(format!("{item_path}.md"), href.to_string());
                }
            }
            for sub_n in li.children() {
                if let Node::Element(e) = sub_n.value() {
                    if e.name() == "ul" {
                        if let Some(sub_ul) = ElementRef::wrap(sub_n) {
                            map.extend(process_ul_tree(sub_ul, &item_path));
                        }
                    }
                }
            }
        }
    }
    map
}

pub fn dump_series(
    url: &str,
    dest_path: &Path,
    start_file: Option<&str>,
    overwrite: bool,
) -> Result<(), String> {
    let browser = BrowserSession::new_chrome(false).map_err(|e| e.to_string())?;
    let html = browser
        .scroll_until_stable(Some(url), 2.0, "body", None, 3, 120.0)
        .map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse("ul.sub-menu.mm-show").unwrap();
    let ul = doc.select(&sel).next().ok_or("Missing ul.sub-menu.mm-show")?;
    let raw_map = process_ul_tree(ul, "");
    let strip_re = Regex::new(r"^[^/]+?/").unwrap();
    let mut file_map: BTreeMap<String, String> = raw_map
        .into_iter()
        .map(|(k, v)| (strip_re.replace(&k, "").into_owned(), v))
        .collect();
    if let Some(sf) = start_file {
        let dest_prefix = format!("{}/", dest_path.to_string_lossy().trim_end_matches('/'));
        let key = sf.strip_prefix(&dest_prefix).unwrap_or(sf);
        file_map = file_map.into_iter().filter(|(k, _)| k.as_str() >= key).collect();
    }
    for (rel, item_url) in file_map {
        let out_p = dest_path.join(&rel);
        let idx_raw = out_p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .split('_')
            .next()
            .unwrap_or("");
        let idx_str = sanscript::transliterate_named(idx_raw, "iast", "devanagari")
            .unwrap_or_else(|| idx_raw.to_string());
        dump_text(&item_url, &out_p, &browser, &idx_str, overwrite, false)?;
    }
    let _ = arrangement::fix_index_files(
        &dest_path.to_string_lossy(),
        FrontmatterType::Toml,
        None,
        false,
        false,
    );
    Ok(())
}
