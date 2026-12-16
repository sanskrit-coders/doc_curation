//! Port of `doc_curation.mail_stream.mailman`.

use chrono::DateTime;
use curation_utils::file_helper::get_storage_name;
use curation_utils::scraping;
use md_curation::file::{MdFile, Metadata};
use md_curation::library;
use rayon::prelude::*;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::Value;
use std::path::Path;

pub static MONTHS: &[&str] = &[
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];

fn month_url_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"/?(\d{4})-([a-zA-Z]+)/").unwrap())
}

/// Extract `YYYY/MM` from a mailman archive URL like `.../2020-January/`.
pub fn extract_year_month_numeric(url: &str) -> Option<String> {
    let caps = month_url_re().captures(url)?;
    let year = caps.get(1)?.as_str();
    let month_name = caps.get(2)?.as_str();
    let month_num = month_name_to_num(month_name)?;
    Some(format!("{}/{:02}", year, month_num))
}

fn month_name_to_num(name: &str) -> Option<u32> {
    let lower = name.to_lowercase();
    let full = [
        "january", "february", "march", "april", "may", "june",
        "july", "august", "september", "october", "november", "december",
    ];
    if let Some(i) = full.iter().position(|m| *m == lower) {
        return Some((i + 1) as u32);
    }
    let abbr = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    if let Some(i) = abbr.iter().position(|m| *m == lower) {
        return Some((i + 1) as u32);
    }
    if lower.len() >= 3 {
        for (i, m) in full.iter().enumerate() {
            if m.starts_with(&lower) || lower.starts_with(&m[..3]) {
                return Some((i + 1) as u32);
            }
        }
    }
    None
}

fn dedent(text: &str) -> String {
    let min_indent = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    if min_indent == 0 {
        return text.to_string();
    }
    text.lines()
        .map(|l| {
            if l.len() >= min_indent {
                &l[min_indent..]
            } else {
                l.trim_start_matches([' ', '\t'])
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn scrape_message(
    url: &str,
    message_index: usize,
    dest_dir: &Path,
    list_id: &str,
    dry_run: bool,
) -> Result<(), String> {
    let resp = scraping::get_url_backoffed(url, "GET", 30.0, false).map_err(|e| e.to_string())?;
    if !(200..300).contains(&resp.status_code) {
        return Err(format!("HTTP {} for {url}", resp.status_code));
    }
    let doc = Html::parse_document(&resp.text);
    let h1_sel = Selector::parse("h1").unwrap();
    let b_sel = Selector::parse("b").unwrap();
    let i_sel = Selector::parse("i").unwrap();
    let pre_sel = Selector::parse("pre").unwrap();

    let raw_subj: String = doc
        .select(&h1_sel)
        .next()
        .map(|el| el.text().collect())
        .unwrap_or_default();
    let subj_re = Regex::new(&format!(r"^{}\s*", regex::escape(list_id))).unwrap();
    let subject = subj_re.replace(&raw_subj, "").into_owned();

    let author: String = doc
        .select(&b_sel)
        .next()
        .map(|el| el.text().collect())
        .unwrap_or_default();
    let date_string: String = doc
        .select(&i_sel)
        .next()
        .map(|el| el.text().collect())
        .unwrap_or_default();
    let date_cleaned = DateTime::parse_from_rfc2822(date_string.trim())
        .map(|dt| dt.date_naive().format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| {
            crate::blog::util::parse_date_flexible(&date_string)
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| date_string.trim().to_string())
        });

    let post_content = if let Some(pre) = doc.select(&pre_sel).next() {
        let raw_txt: String = pre.text().collect();
        dedent(&raw_txt.replace("<i>", "").replace("</i>", ""))
    } else {
        "ERROR: NO CONTENT FOUND!!".to_string()
    };
    let post_md = format!("[Archive link]({url})\n\n{post_content}");

    let subj_slug = get_storage_name(&subject, None, Some(100), "auto", false)
        .unwrap_or_else(|_| "subject".to_string());
    let subject_dir = dest_dir.join(subj_slug);
    let idx_path = subject_dir.join("_index.md");
    if !idx_path.exists() {
        let mut mf_idx = MdFile::new(idx_path.to_string_lossy().into_owned(), None);
        let mut idx_meta = Metadata::new();
        idx_meta.insert(
            "title".into(),
            Value::String(subject.chars().take(30).collect()),
        );
        mf_idx
            .dump_to_file(&idx_meta, "", dry_run, false)
            .map_err(|e| e.to_string())?;
    }

    let auth_slug = get_storage_name(&author, None, Some(100), "auto", false)
        .unwrap_or_else(|_| "author".to_string());
    let file_name = format!("{message_index:02}__{auth_slug}.md");
    let title = format!("{message_index:02} {author}");
    let dest_path = subject_dir.join(file_name);
    let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    let mut meta = Metadata::new();
    meta.insert("title".into(), Value::String(title));
    meta.insert("date".into(), Value::String(date_cleaned));
    meta.insert("upstream_url".into(), Value::String(url.to_string()));
    mf.dump_to_file(&meta, &post_md, dry_run, false)
        .map_err(|e| e.to_string())
}

pub fn scrape_messages_for_month(
    url: &str,
    dest_dir_base: &Path,
    list_id: &str,
    dry_run: bool,
) -> Result<(), String> {
    let resp = scraping::get_url_backoffed(url, "GET", 30.0, false).map_err(|e| e.to_string())?;
    if !(200..300).contains(&resp.status_code) {
        return Err(format!("HTTP {} for {url}", resp.status_code));
    }
    let doc = Html::parse_document(&resp.text);
    let h1_sel = Selector::parse("h1").unwrap();
    let h1_text: String = doc
        .select(&h1_sel)
        .next()
        .map(|el| el.text().collect())
        .ok_or_else(|| format!("Missing h1 in {url}"))?;
    let mut parts = h1_text.split_whitespace();
    let month_str = parts.next().ok_or_else(|| "Missing month in h1".to_string())?;
    let year = parts.next().ok_or_else(|| "Missing year in h1".to_string())?;
    let month_index = MONTHS
        .iter()
        .position(|&m| m == month_str)
        .ok_or_else(|| format!("Unknown month {month_str}"))?
        + 1;

    let dest_dir = dest_dir_base.join(year).join(format!("{month_index:02}"));
    let filter = |p: &Path| p.file_name().and_then(|s| s.to_str()) != Some("_index.md");
    let dir_files = if dest_dir.is_dir() {
        library::get_md_files_from_path(&dest_dir.to_string_lossy(), "**/*.md", Some(&filter))
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let tag_sel = Selector::parse("ul:nth-of-type(2) a[href]").unwrap();
    let hrefs: Vec<String> = doc
        .select(&tag_sel)
        .filter_map(|el| el.value().attr("href").map(|s| s.to_string()))
        .collect();
    if hrefs.len() == dir_files.len() {
        return Ok(());
    }

    let base_url = url::Url::parse(url).ok();
    for (idx, href) in hrefs.iter().enumerate() {
        let post_url = base_url
            .as_ref()
            .and_then(|b| b.join(href).ok())
            .map(|u| u.to_string())
            .unwrap_or_else(|| href.clone());
        let _ = scrape_message(&post_url, idx, &dest_dir, list_id, dry_run);
    }
    Ok(())
}

pub fn scrape_months(
    url: &str,
    dest_dir_base: &Path,
    list_id: &str,
    jobs: Option<usize>,
    start_month: Option<&str>,
    end_month: Option<&str>,
    dry_run: bool,
) -> Result<(), String> {
    let resp = scraping::get_url_backoffed(url, "GET", 30.0, false).map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&resp.text);
    let a_sel = Selector::parse("a[href]").unwrap();
    let base_url = url::Url::parse(url).ok();

    let mut month_urls = Vec::new();
    for a in doc.select(&a_sel) {
        let txt: String = a.text().collect();
        if !txt.contains("Thread") {
            continue;
        }
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        if let Some(sm) = start_month {
            let ym = extract_year_month_numeric(href).unwrap_or_default();
            if ym.as_str() < sm {
                continue;
            }
        }
        if let Some(em) = end_month {
            let ym = extract_year_month_numeric(href).unwrap_or_default();
            if ym.as_str() > em {
                continue;
            }
        }
        let full = base_url
            .as_ref()
            .and_then(|b| b.join(href).ok())
            .map(|u| u.to_string())
            .unwrap_or_else(|| href.to_string());
        month_urls.push(full);
    }

    if jobs == Some(1) {
        for mu in &month_urls {
            let _ = scrape_messages_for_month(mu, dest_dir_base, list_id, dry_run);
        }
    } else {
        month_urls.par_iter().for_each(|mu| {
            let _ = scrape_messages_for_month(mu, dest_dir_base, list_id, dry_run);
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_extract_year_month_numeric() {
        assert_eq!(
            extract_year_month_numeric("https://list.org/pipermail/list/2020-January/").as_deref(),
            Some("2020/01")
        );
        assert_eq!(
            extract_year_month_numeric("/2019-Sep/thread.html").as_deref(),
            Some("2019/09")
        );
        assert_eq!(extract_year_month_numeric("nope"), None);
    }
}
