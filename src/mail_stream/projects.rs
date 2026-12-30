//! Project mail-stream archiving drivers ported from `doc_curation_projects/mail_stream_dumper.py`.

use crate::mail_stream::{google_groups, mailman};
use curation_utils::file_helper::get_storage_name;
use md_curation::file::{MdFile, Metadata};
use regex::Regex;
use serde_json::Value;
use std::path::Path;

pub const MAIL_STREAM_BASE: &str = "/home/vvasuki/gitland/hindu-comm/mail_stream";

pub fn dump_sadaasvaada(
    messages: &[google_groups::GroupMessage],
    subject: &str,
    dest_dir: &Path,
    dry_run: bool,
) -> Result<(), String> {
    if messages.is_empty() {
        return Ok(());
    }
    let clean_subj = Regex::new(r"Sadāsvāda[ -]*")
        .unwrap()
        .replace(subject, "")
        .into_owned();
    let date_prefix = messages[0]
        .date
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "undated".to_string());
    let title = format!("{date_prefix}__{clean_subj}");
    let slug = get_storage_name(&title, None, Some(100), "auto", false)
        .unwrap_or_else(|_| "post".to_string());
    let mut content = String::new();
    for m in messages {
        content = format!("{content}\n\n{}", m.content);
    }
    let fp = dest_dir.join(format!("{slug}.md"));
    let mut mf = MdFile::new(fp.to_string_lossy().into_owned(), None);
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title));
    mf.dump_to_file(&meta, &content, dry_run, false)
        .map_err(|e| e.to_string())
}

pub fn scrape_mailman_groups(
    start_month: Option<&str>,
    jobs: Option<usize>,
    dry_run: bool,
) -> Result<(), String> {
    let targets = [
        (
            "https://list.indology.info/pipermail/indology/",
            "[INDOLOGY] ",
            "indology",
        ),
        (
            "https://dvaita.info/pipermail/dvaita-list_dvaita.info/",
            "[DVAITA] ",
            "dvaita-list",
        ),
        (
            "https://lists.advaita-vedanta.org/archives/advaita-l/",
            "[Advaita-l] ",
            "advaita-l",
        ),
    ];
    for (url, list_id, sub) in targets {
        let dest = Path::new(MAIL_STREAM_BASE).join(sub);
        mailman::scrape_months(url, &dest, list_id, jobs, start_month, None, dry_run)?;
    }
    Ok(())
}

pub fn dump_google_groups(
    headless: bool,
    dry_run: bool,
    max_attempts: usize,
    recovery_delay_secs: u64,
) -> Result<(), String> {
    let targets = [
        ("https://groups.google.com/g/Samvadah", "dokaniya-Samvadah"),
        ("https://groups.google.com/g/tantrollasah", "tantrollasah"),
        (
            "https://groups.google.com/g/sanskrit-programmers",
            "sanskrit-programmers",
        ),
        ("https://groups.google.com/g/shabda-shAstram", "shabda-shAstram"),
        ("https://groups.google.com/g/meta-indology", "meta-indology"),
        ("https://groups.google.com/g/hindu-vidya", "hindu-vidya"),
        ("https://groups.google.com/g/advaitin", "advaitin"),
        ("https://groups.google.com/g/bvparishat", "bvparishat"),
        ("https://groups.google.com/g/samskrita", "samskrita"),
    ];
    for (url, sub) in targets {
        let dest = Path::new(MAIL_STREAM_BASE).join(sub);
        let mut last_err = String::new();
        for attempt in 1..=max_attempts.max(1) {
            match google_groups::scrape_threads_backwards(
                url, &dest, dry_run, headless, None, None,
            ) {
                Ok(_) => {
                    last_err.clear();
                    break;
                }
                Err(e) => {
                    last_err = e;
                    if attempt < max_attempts {
                        std::thread::sleep(std::time::Duration::from_secs(recovery_delay_secs));
                    }
                }
            }
        }
        if !last_err.is_empty() {
            return Err(format!("Failed scraping {url}: {last_err}"));
        }
    }
    Ok(())
}
