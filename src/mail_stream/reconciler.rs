//! Port of `doc_curation.mail_stream.reconciler`.
//!
//! Pure parsing/reconciliation logic. Gmail message payload building and
//! network calls remain in the Python shell (which imports curation_utils.google.gmail).

use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn frontmatter_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)^\+\+\+\s*\n.*?\n\+\+\+\s*\n").unwrap())
}
fn source_line_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^\[\[.*?\[Source\]\(https?://.*?\)\]\]\s*$").unwrap())
}
fn date_dir_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\d{4})/(\d{2})/(\d{2})/").unwrap())
}
fn image_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)!\[[^\]]*\]\([^)]+\)|image\.png|<img\b").unwrap())
}
fn ws_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\s\W_]+").unwrap())
}
fn non_alnum_slug_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"[^A-Za-z0-9_-]+").unwrap())
}

/// Remove Hugo TOML frontmatter and `[[... [Source](...)]]` banners before text matching.
pub fn strip_archive_boilerplate(md_text: &str) -> String {
    let cleaned = frontmatter_re().replace(md_text, "");
    let cleaned = source_line_re().replace_all(&cleaned, "");
    cleaned.trim().to_string()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScannedMessage {
    pub file: String,
    pub snippet: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScannedThread {
    pub rel: String,
    pub date: String,
    pub n_local_msgs: usize,
    pub has_image: bool,
    pub messages: Vec<ScannedMessage>,
}

/// Scan a `YYYY/MM/DD/<slug>` mail-stream archive directory into structured thread metadata.
pub fn scan_archive_threads(archive_root: &Path, author_substring: Option<&str>) -> Vec<ScannedThread> {
    let mut threads: Vec<ScannedThread> = Vec::new();
    let mut dir_entries: Vec<PathBuf> = Vec::new();
    collect_dirs(archive_root, &mut dir_entries);
    dir_entries.sort();
    for dirpath in dir_entries {
        let mut md_files: Vec<String> = Vec::new();
        if let Ok(rd) = fs::read_dir(&dirpath) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.ends_with(".md") && name != "_index.md" {
                    md_files.push(name);
                }
            }
        }
        md_files.sort();
        if md_files.is_empty() { continue; }
        let rel = match dirpath.strip_prefix(archive_root) {
            Ok(p) => p.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };
        let caps = match date_dir_re().captures(&rel) {
            Some(c) => c,
            None => continue,
        };
        let date_str = format!("{}-{}-{}", &caps[1], &caps[2], &caps[3]);
        let mut messages: Vec<ScannedMessage> = Vec::new();
        let mut has_author = author_substring.is_none();
        let mut has_image = false;
        let author_lc = author_substring.map(|s| s.to_lowercase());
        for fname in &md_files {
            let fpath = dirpath.join(fname);
            let raw = fs::read_to_string(&fpath).unwrap_or_default();
            let cleaned = strip_archive_boilerplate(&raw);
            if let Some(ref needle) = author_lc {
                let head: String = raw.chars().take(500).collect();
                if fname.to_lowercase().contains(needle) || head.to_lowercase().contains(needle) {
                    has_author = true;
                }
            }
            if image_re().is_match(&cleaned) {
                has_image = true;
            }
            let snippet: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
            let snippet: String = snippet.chars().take(240).collect();
            messages.push(ScannedMessage { file: fname.clone(), snippet });
        }
        if !has_author { continue; }
        threads.push(ScannedThread {
            rel,
            date: date_str,
            n_local_msgs: md_files.len(),
            has_image,
            messages,
        });
    }
    threads.sort_by(|a, b| a.rel.cmp(&b.rel));
    threads
}

fn collect_dirs(root: &Path, out: &mut Vec<PathBuf>) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(p) = stack.pop() {
        let rd = match fs::read_dir(&p) { Ok(r) => r, Err(_) => continue };
        let mut had_child = false;
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                had_child = true;
                stack.push(path);
            }
        }
        // include this dir as a candidate (leaf or not); scan_archive_threads filters by md files.
        if p != root {
            out.push(p);
        } else if !had_child {
            out.push(p);
        }
    }
    // also include root itself if it directly contains md files? Python's os.walk includes root.
    // Our walk misses root when it has children but also md files; include root.
    if !out.iter().any(|p| p == root) {
        out.push(root.to_path_buf());
    }
}

fn normalize_for_match(text: &str) -> String {
    ws_re().replace_all(&text.to_lowercase(), "").to_string()
}

fn parse_iso_date(s: &str) -> Option<(i32, i32, i32)> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 { return None; }
    Some((parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?))
}

fn days_from_civil(y: i32, m: i32, d: i32) -> i64 {
    // Howard Hinnant civil_from_days inverse
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = m as i64;
    let doy = (153 * (if mp > 2 { mp - 3 } else { mp + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as u64;
    era * 146097 + doe as i64 - 719468
}

fn date_diff_days(a: &str, b: &str) -> Option<i64> {
    let (ay, am, ad) = parse_iso_date(a)?;
    let (by, bm, bd) = parse_iso_date(b)?;
    Some((days_from_civil(ay, am, ad) - days_from_civil(by, bm, bd)).abs())
}

/// Parse RFC-2822-like date string to YYYY-MM-DD best-effort.
/// This is a small pure parser for the common format used in tests; falls back to None.
pub fn parse_email_date_to_iso(date_raw: &str) -> Option<String> {
    // Example: "Mon, 01 Jan 2022 10:00:00 +0530" or "Tue, 20 Feb 2024 10:00:00 +0530"
    let s = date_raw.trim();
    if s.is_empty() { return None; }
    // Try to find "dd Mon yyyy"
    let re = Regex::new(r"(?i)\b(\d{1,2})\s+([A-Za-z]{3})\s+(\d{4})\b").ok()?;
    let caps = re.captures(s)?;
    let day: i32 = caps.get(1)?.as_str().parse().ok()?;
    let mon_str = caps.get(2)?.as_str().to_lowercase();
    let year: i32 = caps.get(3)?.as_str().parse().ok()?;
    let month = match mon_str.as_str() {
        "jan" => 1, "feb" => 2, "mar" => 3, "apr" => 4, "may" => 5, "jun" => 6,
        "jul" => 7, "aug" => 8, "sep" => 9, "oct" => 10, "nov" => 11, "dec" => 12,
        _ => return None,
    };
    Some(format!("{:04}-{:02}-{:02}", year, month, day))
}

/// Match one archived thread against Gmail thread summaries using snippet overlap & date.
pub fn match_gmail_thread(local_thread: &ScannedThread, gmail_threads: &[Value], max_date_diff_days: i64) -> Option<Value> {
    if local_thread.messages.is_empty() { return None; }
    let local_snips: Vec<String> = local_thread.messages.iter()
        .map(|m| normalize_for_match(&m.snippet))
        .filter(|s| s.chars().count() >= 12)
        .collect();
    if local_snips.is_empty() { return None; }
    let local_date = if local_thread.date.is_empty() { None } else { Some(local_thread.date.clone()) };

    let mut best_score: usize = 0;
    let mut best_thread: Option<Value> = None;
    for gthread in gmail_threads {
        let gsnip = normalize_for_match(gthread.get("snippet").and_then(|v| v.as_str()).unwrap_or(""));
        if gsnip.chars().count() < 12 { continue; }
        let mut score: usize = 0;
        for ls in &local_snips {
            let probe: String = gsnip.chars().take(40).collect();
            let ls40: String = ls.chars().take(40).collect();
            if ls.contains(&probe) || gsnip.contains(&ls40) {
                score = score.max(probe.chars().count().min(ls.chars().count()));
            }
        }
        if score == 0 { continue; }
        // Optional date proximity guard when Gmail thread includes message dates
        if let Some(ref ld) = local_date {
            if let Some(gmsgs) = gthread.get("messages").and_then(|v| v.as_array()) {
                if let Some(first) = gmsgs.first() {
                    let first_date_raw = first.get("date").and_then(|v| v.as_str()).unwrap_or("");
                    if !first_date_raw.is_empty() {
                        if let Some(gdate_iso) = parse_email_date_to_iso(first_date_raw) {
                            if let Some(diff) = date_diff_days(&gdate_iso, ld) {
                                if diff > max_date_diff_days { continue; }
                            }
                        }
                    }
                }
            }
        }
        if score > best_score {
            best_score = score;
            best_thread = Some(gthread.clone());
        }
    }
    best_thread
}

pub fn make_draft_slug(rel: &str) -> String {
    let parts: Vec<&str> = rel.split('/').collect();
    let date_part = if parts.len() >= 3 { format!("{}{}{}", parts[0], parts[1], parts[2]) } else { "00000000".to_string() };
    let tail = parts.last().copied().unwrap_or("thread");
    let tail = non_alnum_slug_re().replace_all(tail, "_").to_string();
    let tail = tail.trim_matches('_').chars().take(48).collect::<String>();
    format!("{}_{}", date_part, tail)
}

/// Save a JSON manifest to disk (pretty-printed, UTF-8). Returns the path written.
pub fn save_manifest(manifest: &Value, path: &Path) -> std::io::Result<PathBuf> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let s = serde_json::to_string_pretty(manifest).unwrap_or_else(|_| "{}".to_string());
    fs::write(path, s)?;
    Ok(path.to_path_buf())
}

/// Render all drafts (including already-sent ones) as Markdown in `<details open>` blocks.
pub fn render_drafts_markdown(
    manifest: &Value,
    sent_log: Option<&BTreeMap<String, Value>>,
    archive_root: Option<&str>,
    title: &str,
) -> String {
    let empty_sent: BTreeMap<String, Value> = BTreeMap::new();
    let sent = sent_log.unwrap_or(&empty_sent);
    let root = archive_root.map(|s| s.to_string());
    let drafts = manifest.get("drafts").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let opt_dups = manifest.get("optional_duplicates").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let skips = manifest.get("skips").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let already = manifest.get("already_answered").and_then(|v| v.as_array()).cloned().unwrap_or_default();

    let sent_count = drafts.iter().filter(|d| d.get("id").and_then(|v| v.as_str()).map(|id| sent.contains_key(id)).unwrap_or(false)).count();
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("# {}", title));
    lines.push(String::new());
    lines.push(format!(
        "- **Total drafts:** {} (**{} sent**, **{} remaining**) | **Optional duplicates:** {} | **Skipped:** {}",
        drafts.len(), sent_count, drafts.len().saturating_sub(sent_count), opt_dups.len(), skips.len()
    ));
    lines.push("- **Email format for sends:** Gmail HTML (`font-size: large`) rendered from Markdown + plain-text fallback.".to_string());
    lines.push(String::new());

    let append_draft_block = |d: &Value, lines: &mut Vec<String>| {
        let did = d.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let is_sent = sent.contains_key(did);
        let badge = if is_sent { "SENT" } else { "READY" };
        let subj = d.get("subject").and_then(|v| v.as_str()).unwrap_or("");
        let rel = d.get("rel").and_then(|v| v.as_str()).unwrap_or("");
        let body_path_str = d.get("body_file").and_then(|v| v.as_str()).unwrap_or("");
        let body_path = PathBuf::from(body_path_str);
        let body_text = if !body_path_str.is_empty() && body_path.exists() {
            fs::read_to_string(&body_path).unwrap_or_default().trim().to_string()
        } else {
            d.get("attributed_body").and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
        };
        let other_groups: Vec<String> = d.get("other_groups").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let cc_note = if !other_groups.is_empty() { format!(" | **Cross-posted groups:** `{}`", other_groups.join(", ")) } else { String::new() };
        let mut sent_note = String::new();
        if is_sent {
            if let Some(sinfo) = sent.get(did) {
                sent_note = format!(" | **Sent:** `{}` (Gmail `id={}`)",
                    sinfo.get("sent_at").and_then(|v| v.as_str()).unwrap_or(""),
                    sinfo.get("gmail_id").and_then(|v| v.as_str()).unwrap_or(""));
            }
        }
        let local_link = match &root {
            Some(r) => format!("[{}](file://{}/{})", rel, r, rel),
            None => format!("`{}`", rel),
        };
        let draft_link = if !body_path_str.is_empty() {
            let name = body_path.file_name().and_then(|n| n.to_str()).unwrap_or(body_path_str);
            format!(" | **Draft file:** [{}](file://{})", name, body_path_str)
        } else { String::new() };

        lines.push(format!("### <a id=\"{}\"></a>{} `[{}]` — {}", did.to_lowercase(), did, badge, subj));
        lines.push(String::new());
        lines.push(format!(
            "- **Thread:** {}{}\n- **To:** `{}`{} | **Gmail `threadId`:** `{}` | **In-Reply-To:** `{}`{}",
            local_link, draft_link,
            d.get("to").and_then(|v| v.as_str()).unwrap_or(""),
            cc_note,
            d.get("threadId").and_then(|v| v.as_str()).unwrap_or(""),
            d.get("in_reply_to").and_then(|v| v.as_str()).unwrap_or(""),
            sent_note
        ));
        if let Some(note) = d.get("duplicate_note").and_then(|v| v.as_str()) {
            if !note.is_empty() {
                lines.push(format!("- **Duplicate note:** {}", note));
            }
        }
        lines.push(String::new());
        lines.push(format!("<details open><summary><b>{} [{}] — {}</b></summary>", did, badge, subj));
        lines.push(String::new());
        lines.push(body_text);
        lines.push(String::new());
        lines.push("</details>".to_string());
        lines.push(String::new());
    };

    lines.push("## Draft Replies".to_string());
    lines.push(String::new());
    for d in &drafts { append_draft_block(d, &mut lines); }

    if !opt_dups.is_empty() {
        lines.push("---".to_string());
        lines.push(String::new());
        lines.push("## Optional Duplicate Drafts (Not Queued by Default)".to_string());
        lines.push(String::new());
        for d in &opt_dups { append_draft_block(d, &mut lines); }
    }

    if !skips.is_empty() {
        lines.push("---".to_string());
        lines.push(String::new());
        lines.push(format!("## Skipped Threads ({})", skips.len()));
        lines.push(String::new());
        lines.push("| # | Thread | Subject | Reason |".to_string());
        lines.push("|---|---|---|---|".to_string());
        for (idx, s) in skips.iter().enumerate() {
            let rel = s.get("rel").and_then(|v| v.as_str()).unwrap_or("");
            let tlink = match &root {
                Some(r) => format!("[{}](file://{}/{})", rel, r, rel),
                None => format!("`{}`", rel),
            };
            let subj_esc = s.get("subject").and_then(|v| v.as_str()).unwrap_or("").replace('|', "\\|");
            let rsn = s.get("reason").or_else(|| s.get("skip_reason")).and_then(|v| v.as_str()).unwrap_or("");
            let rsn_esc = rsn.replace('|', "\\|").replace('\n', " ");
            lines.push(format!("| S{:02} | {} | {} | {} |", idx + 1, tlink, subj_esc, rsn_esc));
        }
        lines.push(String::new());
    }

    if !already.is_empty() {
        lines.push(format!("## Already Resolved Threads ({})", already.len()));
        lines.push(String::new());
        lines.push("| Thread | Subject | Note |".to_string());
        lines.push("|---|---|---|".to_string());
        for a in &already {
            let rel = a.get("rel").and_then(|v| v.as_str()).unwrap_or("");
            let tlink = match &root {
                Some(r) => format!("[{}](file://{}/{})", rel, r, rel),
                None => format!("`{}`", rel),
            };
            let subj_esc = a.get("subject").and_then(|v| v.as_str()).unwrap_or("").replace('|', "\\|");
            let rsn = a.get("reason").or_else(|| a.get("skip_reason")).and_then(|v| v.as_str()).unwrap_or("");
            let rsn_esc = rsn.replace('|', "\\|").replace('\n', " ");
            lines.push(format!("| {} | {} | {} |", tlink, subj_esc, rsn_esc));
        }
        lines.push(String::new());
    }

    lines.join("\n")
}

/// Validate and write attributed reply drafts and return a `send_manifest.json` Value.
#[allow(clippy::too_many_arguments)]
pub fn build_reply_manifest(
    researched_items: &[Value],
    gmail_threads_by_rel: &BTreeMap<String, Value>,
    drafts_dir: &Path,
    llm_name: &str,
    prompt: &str,
    default_to: &str,
    preferred_recipient: Option<&str>,
    include_review_header: bool,
    optional_duplicate_notes: Option<&BTreeMap<String, String>>,
    excluded_groups: &[&str],
) -> Result<Value, String> {
    use curation_utils::google::gmail;
    use serde_json::json;

    fs::create_dir_all(drafts_dir).map_err(|e| e.to_string())?;
    let empty_dups = BTreeMap::new();
    let dup_notes = optional_duplicate_notes.unwrap_or(&empty_dups);
    let preferred = preferred_recipient
        .map(|s| s.to_string())
        .unwrap_or_else(|| default_to.split('@').next().unwrap_or(default_to).to_string());

    let mut sorted_items = researched_items.to_vec();
    sorted_items.sort_by_key(|x| {
        x.get("rel")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    });

    let mut drafts: Vec<Value> = Vec::new();
    let mut optional_dups: Vec<Value> = Vec::new();
    let mut already_answered: Vec<Value> = Vec::new();
    let mut skips: Vec<Value> = Vec::new();
    let mut draft_num = 0usize;
    let excl_owned: Vec<String> = excluded_groups
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();

    for item in sorted_items {
        let rel = item
            .get("rel")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing rel in researched_item".to_string())?
            .to_string();
        let verdict = item
            .get("verdict")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_uppercase();
        let subj_raw = item
            .get("subject")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let skip_reason = item
            .get("skip_reason")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        if verdict == "ALREADY_ANSWERED" {
            already_answered.push(json!({
                "rel": rel,
                "subject": subj_raw,
                "reason": skip_reason,
            }));
            continue;
        }
        if verdict != "ANSWER" {
            skips.push(json!({
                "rel": rel,
                "subject": subj_raw,
                "reason": skip_reason,
            }));
            continue;
        }

        let ginfo = gmail_threads_by_rel
            .get(&rel)
            .ok_or_else(|| format!("Missing Gmail thread metadata for ANSWER item: {rel}"))?;
        let raw_msgs = ginfo
            .get("messages")
            .and_then(|v| v.as_array())
            .filter(|a| !a.is_empty())
            .ok_or_else(|| format!("Missing Gmail thread metadata for ANSWER item: {rel}"))?;

        let msgs: Vec<BTreeMap<String, String>> = raw_msgs
            .iter()
            .map(|m| {
                let mut map = BTreeMap::new();
                if let Some(obj) = m.as_object() {
                    for (k, v) in obj {
                        let s = v
                            .as_str()
                            .map(|x| x.to_string())
                            .unwrap_or_else(|| v.to_string());
                        map.insert(k.clone(), s);
                    }
                }
                map
            })
            .collect();

        let (parent_msg, had_later_offlist) =
            gmail::pick_reply_parent(&msgs, Some(&preferred)).map_err(|e| e.to_string())?;
        let all_groups_raw = gmail::extract_group_addresses(&msgs, "googlegroups.com", &[]);
        let stripped_excluded = all_groups_raw.iter().any(|g| {
            let gl = g.to_lowercase();
            excl_owned.iter().any(|ex| gl.contains(&ex.to_lowercase()))
        });
        let pref_lc = preferred.to_lowercase();
        let other_groups: Vec<String> =
            gmail::extract_group_addresses(&msgs, "googlegroups.com", &excl_owned)
                .into_iter()
                .filter(|g| !g.to_lowercase().contains(&pref_lc))
                .collect();

        let raw_body = item
            .get("draft_body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if raw_body.is_empty() {
            return Err(format!("Empty draft_body for ANSWER item: {rel}"));
        }
        let confidence = item.get("confidence").and_then(|v| v.as_str()).unwrap_or("");
        let open_q = item.get("open_question").and_then(|v| v.as_str()).unwrap_or("");
        let body = if include_review_header {
            gmail::prepend_review_header(&raw_body, confidence, open_q, true)
        } else {
            raw_body
        };
        let attributed_body =
            gmail::prepend_agent_attribution(&body, llm_name, prompt).map_err(|e| e.to_string())?;

        let subject_src = parent_msg
            .get("subject")
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .unwrap_or(&subj_raw);
        let subject = gmail::normalize_reply_subject(subject_src);

        let mut reply_to = BTreeMap::new();
        let thread_id = ginfo
            .get("threadId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        reply_to.insert("threadId".to_string(), thread_id.clone());
        reply_to.insert(
            "message_id".to_string(),
            parent_msg.get("message_id").cloned().unwrap_or_default(),
        );
        reply_to.insert(
            "references".to_string(),
            parent_msg.get("references").cloned().unwrap_or_default(),
        );
        reply_to.insert(
            "subject".to_string(),
            parent_msg.get("subject").cloned().unwrap_or_default(),
        );

        let payload = gmail::build_message_payload(
            default_to,
            Some(&subject),
            &attributed_body,
            None,
            None,
            Some(&reply_to),
            None,
            true,
            "large",
        )
        .map_err(|e| e.to_string())?;

        let is_dup = dup_notes.contains_key(&rel);
        let draft_id = if is_dup {
            format!("DUP{:02}", optional_dups.len() + 1)
        } else {
            draft_num += 1;
            format!("D{draft_num:02}")
        };
        let draft_file = drafts_dir.join(format!("{draft_id}_{}.md", make_draft_slug(&rel)));
        fs::write(&draft_file, format!("{attributed_body}\n")).map_err(|e| e.to_string())?;

        let rec = json!({
            "id": draft_id,
            "rel": rel,
            "threadId": thread_id,
            "n_gmail_msgs": msgs.len(),
            "to": default_to,
            "other_groups": other_groups,
            "stripped_excluded_groups": stripped_excluded,
            "had_later_offlist_msg": had_later_offlist,
            "subject": subject,
            "in_reply_to": parent_msg.get("message_id").cloned().unwrap_or_default(),
            "references": payload.references.unwrap_or_default(),
            "confidence": confidence,
            "open_question": open_q,
            "body_file": draft_file.to_string_lossy().into_owned(),
            "raw_bytes": payload.raw.len(),
            "duplicate_note": dup_notes.get(&rel),
        });
        if is_dup {
            optional_dups.push(rec);
        } else {
            drafts.push(rec);
        }
    }

    Ok(json!({
        "llm_name": llm_name,
        "prompt": prompt,
        "default_to": default_to,
        "counts": {
            "researched": drafts.len() + optional_dups.len() + already_answered.len() + skips.len(),
            "drafts_ready": drafts.len(),
            "optional_duplicates": optional_dups.len(),
            "already_answered": already_answered.len(),
            "skipped": skips.len(),
        },
        "drafts": drafts,
        "optional_duplicates": optional_dups,
        "already_answered": already_answered,
        "skips": skips,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_strip_archive_boilerplate_removes_frontmatter_and_source() {
        let raw = "+++\ntitle = \"000 Vishvas\"\n+++\n[[विश्वासः\t2024-02-20 [Source](https://groups.google.com/g/shabda-shAstram/c/abc)]]\n\nकम् इति शब्दस्य कस् स्वरः?\n";
        let cleaned = strip_archive_boilerplate(raw);
        assert!(!cleaned.contains("groups.google.com"));
        assert!(!cleaned.contains("title ="));
        assert_eq!(cleaned, "कम् इति शब्दस्य कस् स्वरः?");
    }

    #[test]
    fn test_scan_archive_threads_and_match_gmail() {
        let tmp = tempfile::tempdir().unwrap();
        let tdir = tmp.path().join("2024/02/20/kam_svaraH__ab");
        fs::create_dir_all(&tdir).unwrap();
        fs::write(tdir.join("_index.md"), "+++\ntitle = \"kam\"\n+++\n").unwrap();
        fs::write(
            tdir.join("000_vishvas.md"),
            "+++\ntitle = \"000 Vishvas\"\n+++\n[[Vishvas [Source](https://groups.google.com/g/shabda-shAstram/c/x)]]\nकम् इति शब्दस्य कस् स्वरः वेदेषु दृश्यते?\n",
        )
        .unwrap();
        let other = tmp.path().join("2024/02/21/other_author__cd");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("000_alice.md"), "Some other thread with image.png").unwrap();

        let scanned = scan_archive_threads(tmp.path(), Some("vishvas"));
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].rel, "2024/02/20/kam_svaraH__ab");
        assert!(!scanned[0].has_image);

        let gmail_threads = vec![
            json!({
                "id": "thr-bad-date",
                "snippet": "कम् इति शब्दस्य कस् स्वरः वेदेषु दृश्यते?",
                "messages": [{"date": "Mon, 01 Jan 2022 10:00:00 +0530"}],
            }),
            json!({
                "id": "thr-good",
                "snippet": "कम् इति शब्दस्य कस् स्वरः वेदेषु दृश्यते?",
                "messages": [{"date": "Tue, 20 Feb 2024 10:00:00 +0530"}],
            }),
        ];
        let matched = match_gmail_thread(&scanned[0], &gmail_threads, 14).unwrap();
        assert_eq!(matched["id"], "thr-good");
    }

    #[test]
    fn test_build_reply_manifest_validates_headers_and_prepends_review_line() {
        let tmp = tempfile::tempdir().unwrap();
        let researched = vec![
            json!({
                "rel": "2024/02/20/kam_svaraH__ab",
                "subject": "कम् - स्वरः",
                "verdict": "ANSWER",
                "confidence": "HIGH",
                "open_question": "Why does कम् have two accents in RV?",
                "draft_body": "अत्र द्वौ भिन्नौ शब्दौ स्तः।",
            }),
            json!({
                "rel": "2024/02/21/scan_needed__cd",
                "subject": "भ्रष्ट-श्लोकः",
                "verdict": "SKIP",
                "skip_reason": "Missing scan image.",
            }),
        ];
        let mut gmail_by_rel = BTreeMap::new();
        gmail_by_rel.insert(
            "2024/02/20/kam_svaraH__ab".to_string(),
            json!({
                "threadId": "thr-good",
                "messages": [
                    {
                        "message_id": "<list-msg@mail>",
                        "references": "",
                        "subject": "कम् - स्वरः",
                        "to": "shabda-shAstram@googlegroups.com, bvparishat@googlegroups.com",
                        "cc": "hindu-vidya@googlegroups.com",
                        "list_id": "<shabda-shastram.googlegroups.com>",
                    },
                    {
                        "message_id": "<private-followup@mail>",
                        "references": "<list-msg@mail>",
                        "subject": "Re: कम् - स्वरः",
                        "to": "private@example.com",
                        "cc": "",
                        "list_id": "",
                    },
                ],
            }),
        );

        let manifest = build_reply_manifest(
            &researched,
            &gmail_by_rel,
            &tmp.path().join("drafts"),
            "Gemini 4 Neon",
            "answer unanswered questions",
            "shabda-shAstram@googlegroups.com",
            None,
            true,
            None,
            &["bvparishat"],
        )
        .unwrap();

        assert_eq!(manifest["counts"]["drafts_ready"], 1);
        assert_eq!(manifest["counts"]["skipped"], 1);
        let d = &manifest["drafts"][0];
        assert_eq!(d["id"], "D01");
        assert_eq!(d["in_reply_to"], "<list-msg@mail>");
        assert_eq!(d["had_later_offlist_msg"], true);
        assert_eq!(d["stripped_excluded_groups"], true);
        assert_eq!(d["other_groups"], json!(["hindu-vidya@googlegroups.com"]));

        let draft_txt = fs::read_to_string(d["body_file"].as_str().unwrap()).unwrap();
        assert!(draft_txt.starts_with(
            "Sent by Gemini 4 Neon on behest of vishvAsa's prompt - {answer unanswered questions}\n\n\
            **Confidence:** HIGH | **Open question:** Why does कम् have two accents in RV?\n\n\
            अत्र द्वौ भिन्नौ शब्दौ स्तः।"
        ));
    }
}
