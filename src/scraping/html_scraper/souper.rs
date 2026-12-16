//! HTML parsing & scraping helpers (`doc_curation.scraping.html_scraper.souper`).

use crate::ebook::pandoc_helper::get_md_with_pandoc;
use md_curation::content_processor::details::model::Detail;
use md_curation::content_processor::footnote::helper::define_footnotes_near_use;
use md_curation::file::{MdFile, Metadata};
use md_curation::library::arrangement;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use url::Url;
use walkdir::WalkDir;

pub fn get_html(url: &str) -> Result<String, String> {
    if let Some(local) = url.strip_prefix("file://") {
        return fs::read_to_string(local).map_err(|e| e.to_string());
    }
    let (body_opt, resp_opt) = curation_utils::scraping::get_html(url, false)
        .map_err(|e| e.to_string())?;
    let raw = body_opt
        .or_else(|| resp_opt.map(|r| r.text))
        .unwrap_or_default();
    let doc = Html::parse_document(&raw);
    let sel = Selector::parse("body").unwrap();
    if let Some(body) = doc.select(&sel).next() {
        Ok(body.inner_html())
    } else {
        Ok(raw)
    }
}

pub fn get_tags_matching_first_css<'a>(doc: &'a Html, selectors: &[&str]) -> Vec<scraper::ElementRef<'a>> {
    for css in selectors {
        if let Ok(sel) = Selector::parse(css) {
            let v: Vec<_> = doc.select(&sel).collect();
            if !v.is_empty() {
                return v;
            }
        }
    }
    Vec::new()
}

pub fn get_tags_matching_css<'a>(doc: &'a Html, selectors: &[&str]) -> Vec<scraper::ElementRef<'a>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for css in selectors {
        if let Ok(sel) = Selector::parse(css) {
            for el in doc.select(&sel) {
                if seen.insert(el.id()) {
                    out.push(el);
                }
            }
        }
    }
    out
}

pub fn get_content_from_element(html: &str, text_css_selector: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse(text_css_selector).ok()?;
    doc.select(&sel).next().map(|el| el.inner_html())
}

pub fn title_from_element(doc: &Html, title_css_selector: Option<&str>, title_prefix: &str) -> String {
    let Some(css) = title_css_selector else {
        return String::new();
    };
    let title = if let Ok(sel) = Selector::parse(css) {
        let parts: Vec<String> = doc
            .select(&sel)
            .map(|el| el.text().collect::<Vec<_>>().join(""))
            .collect();
        if parts.is_empty() {
            "UNKNOWN_TITLE".to_string()
        } else {
            parts.join(" ")
        }
    } else {
        "UNKNOWN_TITLE".to_string()
    };
    format!("{title_prefix} {title}").trim().to_string()
}

pub fn strip_comments_html(html: &str) -> String {
    Regex::new(r"(?s)<!--.*?-->")
        .unwrap()
        .replace_all(html, "")
        .into_owned()
}

pub fn element_remover_html(html: &str, css_selector: &str) -> String {
    let doc = Html::parse_fragment(html);
    let Ok(sel) = Selector::parse(css_selector) else {
        return html.to_string();
    };
    let mut out = html.to_string();
    for el in doc.select(&sel) {
        let raw = el.html();
        out = out.replace(&raw, "");
    }
    out
}

pub fn tag_replacer_html(html: &str, tag_from: &str, tag_to: &str) -> String {
    let open_re = Regex::new(&format!(r"(?i)<\s*{tag_from}(\b[^>]*)>")).unwrap();
    let close_re = Regex::new(&format!(r"(?i)</\s*{tag_from}\s*>")).unwrap();
    let s = open_re.replace_all(html, format!("<{tag_to}$1>").as_str());
    close_re.replace_all(&s, format!("</{tag_to}>").as_str()).into_owned()
}

pub fn anchor_url_from_soup_css(
    doc: &Html,
    css: &str,
    base_url: &str,
    pattern: Option<&str>,
) -> Option<String> {
    let sel = Selector::parse(css).ok()?;
    let pat_re = pattern.and_then(|p| Regex::new(p).ok());
    let base = Url::parse(base_url).ok();
    for a in doc.select(&sel) {
        let txt: String = a.text().collect();
        if let Some(ref re) = pat_re {
            if !re.is_match(&txt) {
                continue;
            }
        }
        if let Some(href) = a.value().attr("href") {
            if let Some(ref b) = base {
                if let Ok(u) = b.join(href) {
                    return Some(u.to_string());
                }
            }
            return Some(href.to_string());
        }
    }
    None
}

pub fn gather_urls(doc: &Html, css: &str, base_url: Option<&str>) -> Vec<String> {
    let Ok(sel) = Selector::parse(css) else {
        return Vec::new();
    };
    let base = base_url.and_then(|b| Url::parse(b).ok());
    doc.select(&sel)
        .filter_map(|a| a.value().attr("href"))
        .map(|href| {
            base.as_ref()
                .and_then(|b| b.join(href).ok())
                .map(|u| u.to_string())
                .unwrap_or_else(|| href.to_string())
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn dump_text_from_element(
    url: &str,
    outfile_path: &Path,
    text_css_selector: &str,
    title_maker: &dyn Fn(&Html, &str) -> String,
    title_prefix: &str,
    html_fixer: Option<&dyn Fn(&str) -> String>,
    footnote_definer: Option<&dyn Fn(&Html) -> String>,
    md_fixer: Option<&dyn Fn(&str) -> Option<String>>,
    overwrite: bool,
    dry_run: bool,
) -> Result<Html, String> {
    let raw_html = get_html(url)?;
    let unaltered = Html::parse_document(&raw_html);
    if outfile_path.exists() && !overwrite {
        return Ok(unaltered);
    }
    let fixed_html = if let Some(hf) = html_fixer {
        hf(&raw_html)
    } else {
        raw_html.clone()
    };
    let doc = Html::parse_document(&fixed_html);
    let mut meta: Metadata = Metadata::new();
    meta.insert("title".to_string(), Value::String(title_maker(&doc, title_prefix)));
    let body_html = get_content_from_element(&fixed_html, text_css_selector)
        .unwrap_or_else(|| fixed_html.clone());
    let mut content = get_md_with_pandoc(&body_html, Some("html"), None)?;
    if let Some(mf) = md_fixer {
        let Some(fixed_md) = mf(&content) else {
            return Ok(unaltered);
        };
        content = fixed_md;
    }
    if let Some(fd) = footnote_definer {
        let fn_md = fd(&unaltered);
        if !fn_md.trim().is_empty() {
            content = format!("{content}\n\n{fn_md}");
            content = define_footnotes_near_use(&content, false).map_err(|e| e.to_string())?;
        }
    }
    let mut md_file = MdFile::new(outfile_path.to_string_lossy().into_owned(), None);
    md_file
        .dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())?;
    Ok(unaltered)
}

pub fn detail_dumper(
    url: &str,
    outfile_path: &Path,
    title_prefix: &str,
    detail_maker: &dyn Fn(&Html) -> Vec<Detail>,
    dry_run: bool,
) -> Result<Html, String> {
    let raw = get_html(url)?;
    let doc = Html::parse_document(&raw);
    let details = detail_maker(&doc);
    let content = details
        .into_iter()
        .filter_map(|d| d.to_md_html(None).ok())
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title_prefix.to_string()));
    let mut mf = MdFile::new(outfile_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())?;
    Ok(doc)
}

#[allow(clippy::too_many_arguments)]
pub fn dump_series(
    start_url: &str,
    out_path: &Path,
    dumper: &dyn Fn(&str, &Path, &str, bool) -> Result<Html, String>,
    next_url_getter: &dyn Fn(&Html, &str) -> Option<String>,
    end_url: Option<&str>,
    start_index: usize,
    dry_run: bool,
) -> Result<(), String> {
    let mut next_url = Some(start_url.to_string());
    let mut index = start_index;
    while let Some(url) = next_url {
        let prefix = format!("{index:02}");
        let outfile = out_path.join(format!("{prefix}.md"));
        let doc = dumper(&url, &outfile, &prefix, dry_run)?;
        if end_url == Some(url.as_str()) {
            break;
        }
        next_url = next_url_getter(&doc, &url);
        index += 1;
    }
    let _ = arrangement::fix_index_files(
        &out_path.to_string_lossy(),
        md_curation::file::FrontmatterType::Toml,
        None,
        false,
        dry_run,
    );
    Ok(())
}

pub fn markdownify_local_htmls(
    src_dir: &Path,
    dest_dir: &Path,
    dumper: &dyn Fn(&str, &Path, &str, bool) -> Result<Html, String>,
    dry_run: bool,
) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = WalkDir::new(src_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
        })
        .collect();
    paths.sort();
    for (idx, p) in paths.iter().enumerate() {
        let rel = p.strip_prefix(src_dir).map_err(|e| e.to_string())?;
        let mut dest = dest_dir.join(rel);
        dest.set_extension("md");
        let clean = curation_utils::file_helper::clean_file_path(&dest.to_string_lossy());
        let prefix = format!("{idx:02}");
        let url = format!("file://{}", p.display());
        let _ = dumper(&url, Path::new(&clean), &prefix, dry_run)?;
    }
    Ok(())
}

pub fn get_indexed_urls(
    start_url: &str,
    next_url_getter: &dyn Fn(&Html, &str) -> Option<String>,
    url_gatherer: &dyn Fn(&Html, &str) -> Vec<String>,
    url_file_path: Option<&Path>,
    overwrite: bool,
) -> Result<Vec<String>, String> {
    if let Some(p) = url_file_path {
        if p.exists() && !overwrite {
            let raw = fs::read_to_string(p).map_err(|e| e.to_string())?;
            return Ok(raw.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect());
        }
    }
    let mut urls = Vec::new();
    let mut cur = Some(start_url.to_string());
    while let Some(u) = cur {
        let html = get_html(&u)?;
        let doc = Html::parse_document(&html);
        urls.extend(url_gatherer(&doc, &u));
        cur = next_url_getter(&doc, &u);
    }
    if let Some(p) = url_file_path {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(p, urls.join("\n")).map_err(|e| e.to_string())?;
    }
    Ok(urls)
}
