use super::item_dumpers::generic_selenium_dumper;
use super::url_helper::{generic_url_maker, get_url_suffix};
use crate::book_data::{get_subunit_data, get_subunit_path_list};
use curation_utils::scraping::BrowserSession;
use std::path::Path;

pub fn dump_text(
    browser: &BrowserSession,
    url_base: &str,
    num_parts: usize,
    dir_path: &Path,
    width: usize,
    transliterate_id: bool,
) -> Result<(), String> {
    for id in 1..=(num_parts as i64) {
        let outfile = dir_path.join(format!("{id:03}.md"));
        let raw_id = format!("{id:03}");
        let title = sanscript::transliterate_named(&raw_id, "slp1", "devanagari").unwrap_or(raw_id);
        let url = format!(
            "https://sa.wikisource.org/wiki/{}",
            get_url_suffix(id, url_base, width, transliterate_id)
        );
        generic_selenium_dumper(browser, &title, &url, &outfile, false, false)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn dump_deep_text(
    browser: &BrowserSession,
    dir_path: &Path,
    unit_info_file: &Path,
    url_text_id: &str,
    url_leaf_width: usize,
    start_path: Option<&str>,
    end_path: Option<&str>,
    wait_secs: f64,
    dry_run: bool,
) -> Result<(), String> {
    let unit_data = get_subunit_data(unit_info_file, &[])
        .map_err(|e| e.to_string())?
        .unwrap_or(serde_json::Value::Null);
    let paths = get_subunit_path_list(unit_info_file, &[]).map_err(|e| e.to_string())?;
    for subunit_path in paths {
        if subunit_path.is_empty() {
            continue;
        }
        let mut parts: Vec<String> = subunit_path[..subunit_path.len() - 1]
            .iter()
            .map(|x| format!("{x:02}"))
            .collect();
        let last = *subunit_path.last().unwrap();
        parts.push(format!("{last:03}.md"));
        let rel = parts.join("/");
        if start_path.is_some_and(|s| rel.as_str() < s) {
            continue;
        }
        if end_path.is_some_and(|e| rel.as_str() > e) {
            break;
        }
        let outfile = dir_path.join(&rel);
        let raw_title = format!("{last:03}");
        let title = sanscript::transliterate_named(&raw_title, "slp1", "devanagari").unwrap_or(raw_title);
        let url = generic_url_maker(&subunit_path, &unit_data, url_text_id, url_leaf_width);
        if !dry_run {
            generic_selenium_dumper(browser, &title, &url, &outfile, false, dry_run)?;
            if wait_secs > 0.0 {
                std::thread::sleep(std::time::Duration::from_secs_f64(wait_secs));
            }
        }
    }
    Ok(())
}
