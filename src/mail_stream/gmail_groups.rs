//! Gmail-API incremental Google Groups archiver core.
//!
//! Writes per-message Markdown files under `<dest_dir>/<YYYY>/<MM>/<DD>/<subject>__<tid[:2]>/`
//! matching `google_groups.py` + `reconciler.rs` conventions:
//! - Hugo TOML frontmatter (`+++ ... +++`) with `title` + `message_id` / `gmail_id` / `gmail_thread_id`
//! - Banner `[[<author>\t<YYYY-MM-DD, HH:MM:SS> [Source](https://mail.google.com/mail/u/0/#inbox/<gmail_id>)]]`
//!
//! Dedupe:
//! - Scans existing `*.md` under `dest_dir` for RFC `message_id`, `gmail_id`, and the
//!   `(subject_slug, sender_email_or_name, date_yyyy_mm_dd)` fallback (so Gmail copies of
//!   already-scraped `groups.google.com` threads are not re-written as duplicates).
//!
//! Fetching via `curation_utils.google.gmail` and HTML->Markdown conversion via
//! `pandoc_helper` remain thin Python glue.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use chrono::{DateTime, NaiveDateTime, Utc};
use md_curation::file::{FrontmatterType, MdFile};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::error::Result as DocResult;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GmailArchiveMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "threadId")]
    pub thread_id: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub body_md: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ArchiveIndex {
    pub rfc_message_ids: HashSet<String>,
    pub gmail_ids: HashSet<String>,
    /// Fallback dedupe counts for legacy `groups.google.com`-scraped files (which have no
    /// `message_id`/`gmail_id` in frontmatter): `date:subject_slug:author -> count`.
    /// Each matched Gmail message decrements the count by 1 so same-day multiple replies
    /// in one thread are still archived when new.
    pub legacy_banner_counts: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct WriteThreadReport {
    pub written: usize,
    pub skipped: usize,
    pub paths: Vec<String>,
}

fn clean_id(s: &str) -> String {
    s.trim().to_string()
}

fn normalize_key_text(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn banner_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\[\[([^\t\]]+)\t(\d{4}-\d{2}-\d{2}),\s+\d{2}:\d{2}:\d{2}\s+\[Source\]\(([^)]+)\)\]\]").unwrap())
}

fn toml_field_re(key: &str) -> Regex {
    Regex::new(&format!(r#"(?m)^{}\s*=\s*"([^"]*)""#, regex::escape(key))).unwrap()
}

/// Parse `"Vishvas Vasuki <v@example.com>"` -> `("Vishvas Vasuki", "v@example.com")`.
pub fn parse_from_header(from: &str) -> (String, String) {
    let trimmed = from.trim();
    if let (Some(lt), Some(gt)) = (trimmed.rfind('<'), trimmed.rfind('>')) {
        if lt < gt {
            let email = trimmed[lt + 1..gt].trim().to_string();
            let name = trimmed[..lt].trim().trim_matches('"').trim().to_string();
            let display = if name.is_empty() { email.clone() } else { name };
            return (display, email);
        }
    }
    (trimmed.to_string(), trimmed.to_string())
}

/// Format an RFC-2822 Date header into `(YYYY-MM-DD, HH:MM:SS, YYYY, MM, DD)` in UTC.
/// Falls back to `None` when unparseable.
pub fn parse_rfc2822_date(raw: &str) -> Option<(String, String, String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let no_paren = Regex::new(r"\s*\([^)]*\)\s*$").unwrap().replace(trimmed, "");
    let cleaned = no_paren.trim();
    for candidate in [
        cleaned,
        // Strip optional "Day," prefix so malformed client weekdays don't drop valid dates.
        cleaned.split_once(',').map(|(_, r)| r.trim()).unwrap_or(""),
    ] {
        if candidate.is_empty() {
            continue;
        }
        if let Ok(dt) = DateTime::parse_from_rfc2822(candidate) {
            let utc = dt.with_timezone(&Utc);
            return Some((
                utc.format("%Y-%m-%d, %H:%M:%S").to_string(),
                utc.format("%Y").to_string(),
                utc.format("%m").to_string(),
                utc.format("%d").to_string(),
            ));
        }
        for fmt in [
            "%d %b %Y %H:%M:%S %z",
            "%d %B %Y %H:%M:%S %z",
            "%d %b %Y %H:%M %z",
        ] {
            if let Ok(dt) = DateTime::parse_from_str(candidate, fmt) {
                let utc = dt.with_timezone(&Utc);
                return Some((
                    utc.format("%Y-%m-%d, %H:%M:%S").to_string(),
                    utc.format("%Y").to_string(),
                    utc.format("%m").to_string(),
                    utc.format("%d").to_string(),
                ));
            }
        }
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(cleaned, "%Y-%m-%d %H:%M:%S") {
        return Some((
            ndt.format("%Y-%m-%d, %H:%M:%S").to_string(),
            ndt.format("%Y").to_string(),
            ndt.format("%m").to_string(),
            ndt.format("%d").to_string(),
        ));
    }
    None
}

/// Scan `dest_dir` for already-archived RFC `message_id`, `gmail_id`, and
/// `author + date` banner keys (covering prior Selenium scrapes).
pub fn scan_archive_index(dest_dir: &Path) -> ArchiveIndex {
    let mut idx = ArchiveIndex::default();
    if !dest_dir.is_dir() {
        return idx;
    }
    let msg_id_re = toml_field_re("message_id");
    let gmail_id_re = toml_field_re("gmail_id");
    let mut stack = vec![dest_dir.to_path_buf()];
    while let Some(p) = stack.pop() {
        let rd = match fs::read_dir(&p) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                if path.file_name().and_then(|n| n.to_str()) == Some(".git") {
                    continue;
                }
                stack.push(path);
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".md") {
                continue;
            }
            let content = match fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let mut has_api_id = false;
            if let Some(c) = msg_id_re.captures(&content) {
                let id = clean_id(&c[1]);
                if !id.is_empty() {
                    idx.rfc_message_ids.insert(id);
                    has_api_id = true;
                }
            }
            if let Some(c) = gmail_id_re.captures(&content) {
                let id = clean_id(&c[1]);
                if !id.is_empty() {
                    idx.gmail_ids.insert(id);
                    has_api_id = true;
                }
            }
            if !has_api_id {
                for line in content.lines().take(20) {
                    if let Some(c) = banner_re().captures(line) {
                        let author = normalize_key_text(&c[1]);
                        let date_ymd = &c[2];
                        let dir_slug = path
                            .parent()
                            .and_then(|d| d.file_name())
                            .and_then(|n| n.to_str())
                            .map(|s| s.rsplit_once("__").map(|(p, _)| p).unwrap_or(s))
                            .map(normalize_key_text)
                            .unwrap_or_default();
                        if !author.is_empty() && !dir_slug.is_empty() {
                            *idx.legacy_banner_counts
                                .entry(format!("{date_ymd}:{dir_slug}:{author}"))
                                .or_insert(0) += 1;
                        }
                        break;
                    }
                }
            }
        }
    }
    idx
}

/// Strip leading `[list-tag]` and `Re:` / `Fwd:` prefixes for directory naming,
/// keeping original subject in frontmatter/match keys if desired.
pub fn clean_subject_for_dir(subject: &str) -> String {
    let re = Regex::new(r"(?i)^(?:\s*(?:re|fwd?)\s*:\s*)+").unwrap();
    let s = re.replace(subject.trim(), "");
    let s = s.trim();
    if s.is_empty() {
        "untitled".to_string()
    } else {
        s.to_string()
    }
}

/// Neutralize literal `[[` / `]]` sequences inside a body so `reconciler`'s banner/note
/// assumptions are clean, without touching Markdown links.
fn format_banner(author: &str, date_str: &str, gmail_id: &str) -> String {
    let clean_author = author.replace(['\t', '\n', '\r', '[', ']'], " ");
    let source_url = format!("https://mail.google.com/mail/u/0/#inbox/{gmail_id}");
    format!("[[{clean_author}\t{date_str} [Source]({source_url})]]")
}

/// Write unarchived messages from one Gmail thread to `<dest_dir>/<date>/<thread_subdir>/<msg_file>.md`.
/// `thread_subdir` and `file_stems` are passed from Python so `curation_utils.file_helper.get_storage_name`
/// guarantees identical Sanskrit transliteration to the Selenium scraper.
pub fn write_gmail_thread(
    dest_dir: &Path,
    messages: &[GmailArchiveMessage],
    thread_subdir: &str,
    message_file_stems: &[String],
    index: &mut ArchiveIndex,
    dry_run: bool,
) -> DocResult<WriteThreadReport> {
    let mut report = WriteThreadReport::default();
    if messages.is_empty() {
        return Ok(report);
    }
    if messages.len() != message_file_stems.len() {
        return Err(crate::error::DocError::Message(format!(
            "messages ({}) and message_file_stems ({}) length mismatch",
            messages.len(),
            message_file_stems.len()
        )));
    }

    let first_dated = messages.iter().find_map(|m| parse_rfc2822_date(&m.date));
    let thread_dir = match first_dated {
        Some((_, y, m, d)) => dest_dir.join(y).join(m).join(d).join(thread_subdir),
        None => dest_dir.join("undated").join(thread_subdir),
    };

    // Determine starting index if some messages in this directory already exist on disk.
    let existing_md_count = if thread_dir.is_dir() {
        fs::read_dir(&thread_dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("md"))
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    let mut next_idx = existing_md_count;
    for (msg, stem) in messages.iter().zip(message_file_stems.iter()) {
        let rfc_id = clean_id(&msg.message_id);
        let gid = clean_id(&msg.id);
        if (!rfc_id.is_empty() && index.rfc_message_ids.contains(&rfc_id))
            || (!gid.is_empty() && index.gmail_ids.contains(&gid))
        {
            report.skipped += 1;
            continue;
        }
        let (author_display, _) = parse_from_header(&msg.from);
        let parsed_date = parse_rfc2822_date(&msg.date);
        let subj_slug_prefix = normalize_key_text(
            thread_subdir.rsplit_once("__").map(|(p, _)| p).unwrap_or(thread_subdir),
        );
        if let Some((ref dt_str, _, _, _)) = parsed_date {
            let ymd = &dt_str[..10];
            let norm_author = normalize_key_text(&author_display);
            if !norm_author.is_empty() && !subj_slug_prefix.is_empty() {
                let key = format!("{ymd}:{subj_slug_prefix}:{norm_author}");
                if let Some(cnt) = index.legacy_banner_counts.get_mut(&key) {
                    if *cnt > 0 {
                        *cnt -= 1;
                        report.skipped += 1;
                        continue;
                    }
                }
            }
        }

        let date_str = parsed_date
            .as_ref()
            .map(|(s, _, _, _)| s.as_str())
            .unwrap_or("UNKNOWN_DATE");
        let title = format!("{next_idx:03} {author_display}");
        let file_name = if existing_md_count > 0 {
            format!("{next_idx:03}_{}.md", stem.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_'))
        } else {
            format!("{stem}.md")
        };
        let out_path = thread_dir.join(&file_name);
        let banner = format_banner(&author_display, date_str, &gid);
        let content = format!("{banner}\n\n{}", msg.body_md.trim_start());

        let mut metadata: JsonMap<String, JsonValue> = JsonMap::new();
        metadata.insert("title".to_string(), JsonValue::String(title));
        if !rfc_id.is_empty() {
            metadata.insert("message_id".to_string(), JsonValue::String(rfc_id.clone()));
        }
        if !gid.is_empty() {
            metadata.insert("gmail_id".to_string(), JsonValue::String(gid.clone()));
        }
        if !msg.thread_id.trim().is_empty() {
            metadata.insert(
                "gmail_thread_id".to_string(),
                JsonValue::String(msg.thread_id.trim().to_string()),
            );
        }

        let mut md = MdFile::new(out_path.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
        md.dump_to_file(&metadata, &content, dry_run, true)?;

        if !rfc_id.is_empty() {
            index.rfc_message_ids.insert(rfc_id);
        }
        if !gid.is_empty() {
            index.gmail_ids.insert(gid);
        }
        report.written += 1;
        report.paths.push(out_path.to_string_lossy().to_string());
        next_idx += 1;
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail_stream::reconciler;

    #[test]
    fn test_parse_from_and_date() {
        let (name, email) = parse_from_header("\"Vishvas Vasuki\" <vishvas.vasuki@gmail.com>");
        assert_eq!(name, "Vishvas Vasuki");
        assert_eq!(email, "vishvas.vasuki@gmail.com");

        let parsed = parse_rfc2822_date("Mon, 06 Jul 2015 08:44:02 +0000").unwrap();
        assert_eq!(parsed.0, "2015-07-06, 08:44:02");
        assert_eq!((parsed.1.as_str(), parsed.2.as_str(), parsed.3.as_str()), ("2015", "07", "06"));
        // Trailing timezone comment + missing weekday still parse
        assert_eq!(
            parse_rfc2822_date("15 Dec 2026 04:00:00 +0000 (UTC)").unwrap().0,
            "2026-12-15, 04:00:00"
        );
    }

    #[test]
    fn test_write_dedupe_and_reconciler_compat() {
        let tmp = std::env::temp_dir().join(format!("dc_gmail_groups_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut idx = scan_archive_index(&tmp);
        let msgs = vec![
            GmailArchiveMessage {
                id: "gid1".into(),
                thread_id: "t1".into(),
                from: "Acharya <a@example.org>".into(),
                subject: "Subhashitam".into(),
                date: "Tue, 15 Dec 2026 04:00:00 +0000".into(),
                message_id: "<m1@example.org>".into(),
                body_md: "नमस्ते विश्वम्".into(),
            },
        ];
        let rep1 = write_gmail_thread(
            &tmp,
            &msgs,
            "Subhashitam__t1",
            &["000_Acharya".to_string()],
            &mut idx,
            false,
        )
        .unwrap();
        assert_eq!(rep1.written, 1);
        let written_text = fs::read_to_string(&rep1.paths[0]).unwrap();
        assert!(written_text.contains("message_id = \"<m1@example.org>\""));
        assert!(written_text.contains("[Source](https://mail.google.com/mail/u/0/#inbox/gid1)"));

        // Reconciler strips frontmatter + banner cleanly.
        let stripped = reconciler::strip_archive_boilerplate(&written_text);
        assert_eq!(stripped, "नमस्ते विश्वम्");

        // Re-scanning + re-writing skips already-archived message_id.
        let mut idx2 = scan_archive_index(&tmp);
        assert!(idx2.rfc_message_ids.contains("<m1@example.org>"));
        let rep2 = write_gmail_thread(
            &tmp,
            &msgs,
            "Subhashitam__t1",
            &["000_Acharya".to_string()],
            &mut idx2,
            false,
        )
        .unwrap();
        assert_eq!(rep2.written, 0);
        assert_eq!(rep2.skipped, 1);

        // Legacy Selenium-scraped file (no message_id / gmail_id, groups.google.com Source)
        // in a matching subject__tid dir also dedupes via banner_keys.
        let legacy_dir = tmp.join("2026/12/15/OtherThread__xy");
        fs::create_dir_all(&legacy_dir).unwrap();
        fs::write(
            legacy_dir.join("000_Acharya.md"),
            "+++\ntitle = \"000 Acharya\"\n+++\n[[Acharya\t2026-12-15, 04:00:00 [Source](https://groups.google.com/g/x/c/xy)]]\n\nOld\n",
        )
        .unwrap();
        let mut idx3 = scan_archive_index(&tmp);
        let legacy_dup = vec![GmailArchiveMessage {
            id: "gid_new".into(),
            thread_id: "t_new".into(),
            from: "Acharya <a@example.org>".into(),
            subject: "OtherThread".into(),
            date: "Mon, 15 Dec 2026 04:00:00 +0000".into(),
            message_id: "<brand_new@example.org>".into(),
            body_md: "Old".into(),
        }];
        let rep3 = write_gmail_thread(
            &tmp,
            &legacy_dup,
            "OtherThread__t_",
            &["000_Acharya".to_string()],
            &mut idx3,
            false,
        )
        .unwrap();
        assert_eq!(rep3.written, 0);
        assert_eq!(rep3.skipped, 1);

        let _ = fs::remove_dir_all(&tmp);
    }
}
