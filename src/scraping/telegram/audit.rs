//! Single-session Telegram user-DM auditing against `janaH/` dossiers.

use crate::hugo_site::janah_xetrasha::parse_jana_file;
use crate::scraping::whatsapp::{extract_phone_keys, phone_key_from_str};
use curation_utils::social::telegram::{audit_user_dms_sync, resolve_credentials};
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize)]
pub struct JanaTelegramMatch {
    pub rel_path: String,
    pub title: String,
    pub status: String,
    pub compat_current: Option<u8>,
    pub notes_only: bool,
    pub matched_by: String,
    pub has_tg_coverage: bool,
    pub latest_dossier_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TelegramDmSample {
    pub id: i64,
    pub date: String,
    pub outgoing: bool,
    pub text: String,
    pub has_document: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TelegramDmSummary {
    pub id: i64,
    pub title: String,
    pub username: String,
    pub phone: String,
    pub phone_key: String,
    pub total_msgs: u64,
    pub last_message_date: String,
    pub me_sampled: u64,
    pub peer_sampled: u64,
    pub samples: Vec<TelegramDmSample>,
    pub janah: Option<JanaTelegramMatch>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TelegramAuditReport {
    pub min_dm: usize,
    pub sample_limit: usize,
    pub total_dms: usize,
    pub top_dms: Vec<TelegramDmSummary>,
    pub missing_dm_janah: Vec<TelegramDmSummary>,
    pub stale_dm_janah: Vec<TelegramDmSummary>,
    pub newer_dm_janah: Vec<TelegramDmSummary>,
}

#[derive(Debug, Clone)]
struct JanahTelegramEntry {
    rel_path: String,
    title: String,
    status: String,
    compat_current: Option<u8>,
    has_tg_coverage: bool,
    latest_dossier_date: Option<String>,
}

#[derive(Debug, Default)]
pub struct JanahTelegramIndex {
    entries: Vec<JanahTelegramEntry>,
    by_tg_id: HashMap<i64, usize>,
    by_username: HashMap<String, usize>,
    by_phone: HashMap<String, (usize, bool)>,
}

fn tg_id_eq_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bid\s*=\s*(\d{5,15})\b").unwrap())
}

fn tg_id_fm_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?im)^telegram_id\s*=\s*"?(\d{5,15})"?\b"#).unwrap())
}

fn tme_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:t\.me|telegram\.me)/([A-Za-z0-9_]{3,})(?:[/?#\s)\]]|$)").unwrap()
    })
}

fn at_handle_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"@([A-Za-z0-9_]{4,})").unwrap())
}

fn fm_phone_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?m)^phone\s*=\s*"([^"]*)""#).unwrap())
}

fn fm_telegram_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?m)^telegram\s*=\s*"([^"]*)""#).unwrap())
}

fn date_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(20\d{2}-\d{2}-\d{2})\b").unwrap())
}

fn extract_at_handles(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    for m in at_handle_re().captures_iter(text) {
        let Some(full) = m.get(0) else {
            continue;
        };
        if full.start() > 0 {
            let prev = bytes[full.start() - 1];
            if prev.is_ascii_alphanumeric() || matches!(prev, b'.' | b'_' | b'+' | b'-') {
                continue;
            }
        }
        if full.end() < bytes.len() && bytes[full.end()] == b'.' {
            continue;
        }
        out.push(m[1].to_lowercase());
    }
    out
}

fn extract_tme_handles(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for cap in tme_re().captures_iter(text) {
        let handle = cap[1].to_lowercase();
        if matches!(handle.as_str(), "joinchat" | "c" | "s" | "addstickers" | "share") {
            continue;
        }
        out.push(handle);
    }
    out
}

pub fn load_janah_telegram_index(janah_dir: &Path) -> Result<JanahTelegramIndex, String> {
    let mut idx = JanahTelegramIndex::default();
    if !janah_dir.is_dir() {
        return Ok(idx);
    }

    for dent in WalkDir::new(janah_dir).into_iter().filter_map(|r| r.ok()) {
        if !dent.file_type().is_file() {
            continue;
        }
        let p = dent.path();
        if p.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        if p.file_name().and_then(|s| s.to_str()) == Some("_index.md") {
            continue;
        }
        let rel = p
            .strip_prefix(janah_dir)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if rel.starts_with("xetrashaH/") {
            continue;
        }
        let entry = parse_jana_file(janah_dir, p)?;
        let has_tg = entry.sources.iter().any(|s| s.eq_ignore_ascii_case("Telegram"))
            || entry.raw_body.contains("Telegram")
            || entry.raw_body.contains("[TG ")
            || entry.raw_body.contains("t.me/");

        let latest_dossier_date = date_re()
            .captures_iter(&entry.raw_body)
            .map(|c| c[1].to_string())
            .max();

        let entry_idx = idx.entries.len();
        idx.entries.push(JanahTelegramEntry {
            rel_path: rel,
            title: entry.title.clone(),
            status: entry.status.clone(),
            compat_current: entry.compat_current,
            has_tg_coverage: has_tg,
            latest_dossier_date,
        });

        for cap in tg_id_fm_re()
            .captures_iter(&entry.raw_fm)
            .chain(tg_id_eq_re().captures_iter(&entry.raw_fm))
            .chain(tg_id_eq_re().captures_iter(&entry.raw_body))
        {
            if let Ok(id) = cap[1].parse::<i64>() {
                idx.by_tg_id.entry(id).or_insert(entry_idx);
            }
        }
        if entry.rel_no_md.starts_with("tg-") {
            if let Some((_, tail)) = entry.rel_no_md.rsplit_once('-') {
                if (6..=15).contains(&tail.len()) && tail.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(id) = tail.parse::<i64>() {
                        idx.by_tg_id.entry(id).or_insert(entry_idx);
                    }
                }
            }
        }

        if let Some(cap) = fm_telegram_re().captures(&entry.raw_fm) {
            for h in extract_at_handles(&cap[1])
                .into_iter()
                .chain(extract_tme_handles(&cap[1]))
            {
                idx.by_username.entry(h).or_insert(entry_idx);
            }
        }
        for addr in &entry.addresses {
            for h in extract_at_handles(addr)
                .into_iter()
                .chain(extract_tme_handles(addr))
            {
                idx.by_username.entry(h).or_insert(entry_idx);
            }
        }
        for h in extract_at_handles(&entry.raw_body)
            .into_iter()
            .chain(extract_tme_handles(&entry.raw_body))
        {
            idx.by_username.entry(h).or_insert(entry_idx);
        }

        let mut structured_keys: HashSet<String> = HashSet::new();
        if let Some(cap) = fm_phone_re().captures(&entry.raw_fm) {
            for k in extract_phone_keys(&cap[1]) {
                structured_keys.insert(k.clone());
                idx.by_phone.entry(k).or_insert((entry_idx, false));
            }
        }
        for k in extract_phone_keys(&entry.raw_body) {
            if !structured_keys.contains(&k) {
                idx.by_phone.entry(k).or_insert((entry_idx, true));
            }
        }
    }

    Ok(idx)
}

impl JanahTelegramIndex {
    fn match_peer(&self, id: i64, username: &str, phone_key: &str) -> Option<JanaTelegramMatch> {
        let (entry_idx, matched_by, notes_only) = if let Some(&i) = self.by_tg_id.get(&id) {
            (i, "tg_id", false)
        } else {
            let uname = username.trim().trim_start_matches('@').to_lowercase();
            if !uname.is_empty() {
                if let Some(&i) = self.by_username.get(&uname) {
                    (i, "username", false)
                } else if !phone_key.is_empty() {
                    if let Some(&(i, no)) = self.by_phone.get(phone_key) {
                        (i, "phone", no)
                    } else {
                        return None;
                    }
                } else {
                    return None;
                }
            } else if !phone_key.is_empty() {
                if let Some(&(i, no)) = self.by_phone.get(phone_key) {
                    (i, "phone", no)
                } else {
                    return None;
                }
            } else {
                return None;
            }
        };

        let e = &self.entries[entry_idx];
        Some(JanaTelegramMatch {
            rel_path: e.rel_path.clone(),
            title: e.title.clone(),
            status: e.status.clone(),
            compat_current: e.compat_current,
            notes_only,
            matched_by: matched_by.to_string(),
            has_tg_coverage: e.has_tg_coverage,
            latest_dossier_date: e.latest_dossier_date.clone(),
        })
    }
}

fn str_field(map: &Map<String, Value>, key: &str) -> String {
    map.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn date_prefix(ts: &str) -> &str {
    if ts.len() >= 10 && ts.as_bytes()[4] == b'-' && ts.as_bytes()[7] == b'-' {
        &ts[..10]
    } else {
        ""
    }
}

/// Pure offline matcher/reporter over raw `audit_user_dms_sync` records and `janaH/` directory.
pub fn audit_telegram_dms_from_raw(
    raw_dms: &[Map<String, Value>],
    janah_dir: &Path,
    min_dm: usize,
    sample_limit: usize,
    limit: usize,
) -> Result<TelegramAuditReport, String> {
    let idx = load_janah_telegram_index(janah_dir)?;

    let mut all_dms: Vec<TelegramDmSummary> = Vec::new();
    for rec in raw_dms {
        let id = rec.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        if id == 777000 {
            continue;
        }
        let total_msgs = rec.get("total_msgs").and_then(|v| v.as_u64()).unwrap_or(0);
        if (total_msgs as usize) < min_dm {
            continue;
        }
        let title = str_field(rec, "title");
        let username = str_field(rec, "username");
        let phone = str_field(rec, "phone");
        let phone_key = if phone.is_empty() {
            String::new()
        } else {
            phone_key_from_str(&phone)
        };
        let last_message_date = str_field(rec, "last_message_date");
        let me_sampled = rec.get("me_sampled").and_then(|v| v.as_u64()).unwrap_or(0);
        let peer_sampled = rec.get("peer_sampled").and_then(|v| v.as_u64()).unwrap_or(0);

        let samples: Vec<TelegramDmSample> = rec
            .get("messages")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.as_object())
                    .map(|m| TelegramDmSample {
                        id: m.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                        date: str_field(m, "date"),
                        outgoing: m.get("outgoing").and_then(|v| v.as_bool()).unwrap_or(false),
                        text: str_field(m, "text"),
                        has_document: m
                            .get("has_document")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default();

        let janah = idx.match_peer(id, &username, &phone_key);
        all_dms.push(TelegramDmSummary {
            id,
            title,
            username,
            phone,
            phone_key,
            total_msgs,
            last_message_date,
            me_sampled,
            peer_sampled,
            samples,
            janah,
        });
    }

    all_dms.sort_by(|a, b| b.total_msgs.cmp(&a.total_msgs));

    let total_dms = all_dms.len();
    let mut missing_dm_janah = Vec::new();
    let mut stale_dm_janah = Vec::new();
    let mut newer_dm_janah = Vec::new();

    for dm in &all_dms {
        match &dm.janah {
            None => missing_dm_janah.push(dm.clone()),
            Some(j) if !j.has_tg_coverage => stale_dm_janah.push(dm.clone()),
            Some(j) => {
                let last_d = date_prefix(&dm.last_message_date);
                if !last_d.is_empty()
                    && j.latest_dossier_date
                        .as_deref()
                        .map(|d| last_d > d)
                        .unwrap_or(true)
                {
                    newer_dm_janah.push(dm.clone());
                }
            }
        }
    }

    let cap = if limit == 0 { total_dms } else { limit };
    let top_dms = all_dms.into_iter().take(cap).collect();

    Ok(TelegramAuditReport {
        min_dm,
        sample_limit,
        total_dms,
        top_dms,
        missing_dm_janah,
        stale_dm_janah,
        newer_dm_janah,
    })
}

/// Connect once via `curation_utils::social::telegram::audit_user_dms_sync` and audit against `janaH/`.
pub fn audit_telegram_dms(
    janah_dir: &Path,
    min_dm: usize,
    sample_limit: usize,
    max_dialogs: usize,
    only_named: bool,
    limit: usize,
    session_file: Option<&str>,
    tokens_toml: Option<&str>,
) -> Result<TelegramAuditReport, String> {
    let creds = resolve_credentials(None, None, None, session_file, None, tokens_toml)
        .map_err(|e| e.to_string())?;
    let raw_dms = audit_user_dms_sync(&creds, min_dm, sample_limit, max_dialogs, only_named)
        .map_err(|e| e.to_string())?;
    audit_telegram_dms_from_raw(&raw_dms, janah_dir, min_dm, sample_limit, limit)
}

pub fn format_audit_report(r: &TelegramAuditReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Telegram DMs (min_dm={}, sample_limit={}): {}\n",
        r.min_dm, r.sample_limit, r.total_dms
    ));
    out.push_str(&format!(
        "\n=== MISSING janaH/ DOSSIERS FOR TELEGRAM DMs: {} ===\n",
        r.missing_dm_janah.len()
    ));
    for d in r.missing_dm_janah.iter().take(40) {
        let handle = if d.username.is_empty() {
            "-".to_string()
        } else {
            format!("@{}", d.username)
        };
        let last_d = date_prefix(&d.last_message_date);
        out.push_str(&format!(
            "  id={:11} | tot={:5} (sample me={:2} p={:2}) | {:10} | {:20} | {}\n",
            d.id,
            d.total_msgs,
            d.me_sampled,
            d.peer_sampled,
            if last_d.is_empty() { "-" } else { last_d },
            handle,
            d.title,
        ));
    }
    out.push_str(&format!(
        "\n=== EXISTING janaH/ DMs LACKING TELEGRAM COVERAGE: {} ===\n",
        r.stale_dm_janah.len()
    ));
    for d in r.stale_dm_janah.iter().take(40) {
        let j = d.janah.as_ref().unwrap();
        let last_d = date_prefix(&d.last_message_date);
        out.push_str(&format!(
            "  id={:11} | tot={:5} | {:10} | {} -> {} (by={}, notes_only={})\n",
            d.id,
            d.total_msgs,
            if last_d.is_empty() { "-" } else { last_d },
            d.title,
            j.rel_path,
            j.matched_by,
            j.notes_only,
        ));
    }
    out.push_str(&format!(
        "\n=== EXISTING janaH/ TELEGRAM DMs WITH NEWER ACTIVITY: {} ===\n",
        r.newer_dm_janah.len()
    ));
    for d in r.newer_dm_janah.iter().take(40) {
        let j = d.janah.as_ref().unwrap();
        let last_d = date_prefix(&d.last_message_date);
        out.push_str(&format!(
            "  id={:11} | tot={:5} | last={} > dossier={} | {}\n",
            d.id,
            d.total_msgs,
            if last_d.is_empty() { "-" } else { last_d },
            j.latest_dossier_date.as_deref().unwrap_or("-"),
            j.rel_path,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use tempfile::TempDir;

    fn mk_raw_dm(
        id: i64,
        title: &str,
        username: &str,
        phone: &str,
        total_msgs: u64,
        last_date: &str,
    ) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("id".into(), json!(id));
        m.insert("title".into(), json!(title));
        m.insert("username".into(), json!(username));
        m.insert("phone".into(), json!(phone));
        m.insert("total_msgs".into(), json!(total_msgs));
        m.insert("last_message_date".into(), json!(last_date));
        m.insert("me_sampled".into(), json!(2));
        m.insert("peer_sampled".into(), json!(2));
        m.insert("messages".into(), json!([]));
        m
    }

    #[test]
    fn test_telegram_audit_matching_coverage_and_newer_detection() {
        let td = TempDir::new().unwrap();
        let jd = td.path();

        // 1. Covered by id= and newer check: covered through 2026-12-25, DM is 2026-12-20 -> clean
        fs::write(
            jd.join("covered.md"),
            "+++\ntitle = \"Covered\"\ntelegram = \"@cov_user (id=111111)\"\nsources = [\"Telegram\"]\n+++\n\n- **Through 2026-12-25** (Telegram `@cov_user (id=111111)`, `10` msgs)\n",
        )
        .unwrap();

        // 2. Covered by t.me/username in body, but DM has newer activity (2026-12-28 > 2025-05-01)
        fs::write(
            jd.join("newer.md"),
            "+++\ntitle = \"Newer\"\nemail = \"foo@gmail.com\"\n+++\n\nMet on Telegram at https://t.me/NewerHandle on 2025-05-01.\n",
        )
        .unwrap();

        // 3. Stale: matched by phone (notes-only), has WhatsApp only (no Telegram coverage)
        fs::write(
            jd.join("stale_phone.md"),
            "+++\ntitle = \"StalePhone\"\nsources = [\"WhatsApp\"]\n+++\n\n### Google Contacts Notes\n+91 98458 30632\n",
        )
        .unwrap();

        let raw = vec![
            mk_raw_dm(777000, "Telegram", "", "", 52, "2026-12-07T10:00:00Z"),
            mk_raw_dm(111111, "Covered", "cov_user", "", 10, "2026-12-20T10:00:00Z"),
            mk_raw_dm(222222, "Newer", "newerhandle", "", 8, "2026-12-28T10:00:00Z"),
            mk_raw_dm(333333, "Stale", "", "919845830632", 6, "2026-12-01T10:00:00Z"),
            mk_raw_dm(444444, "Missing", "missing_u", "", 5, "2026-11-15T10:00:00Z"),
            mk_raw_dm(555555, "BelowMin", "", "", 2, "2026-12-29T10:00:00Z"),
        ];

        let rep = audit_telegram_dms_from_raw(&raw, jd, 4, 10, 100).unwrap();
        assert_eq!(rep.total_dms, 4);
        assert_eq!(rep.missing_dm_janah.len(), 1);
        assert_eq!(rep.missing_dm_janah[0].id, 444444);

        assert_eq!(rep.stale_dm_janah.len(), 1);
        assert_eq!(rep.stale_dm_janah[0].id, 333333);
        let j_stale = rep.stale_dm_janah[0].janah.as_ref().unwrap();
        assert_eq!(j_stale.matched_by, "phone");
        assert!(j_stale.notes_only);
        assert!(!j_stale.has_tg_coverage);

        assert_eq!(rep.newer_dm_janah.len(), 1);
        assert_eq!(rep.newer_dm_janah[0].id, 222222);
        assert_eq!(
            rep.newer_dm_janah[0].janah.as_ref().unwrap().matched_by,
            "username"
        );

        let rendered = format_audit_report(&rep);
        assert!(rendered.contains("MISSING janaH/ DOSSIERS FOR TELEGRAM DMs: 1"));
        assert!(rendered.contains("EXISTING janaH/ DMs LACKING TELEGRAM COVERAGE: 1"));
        assert!(rendered.contains("EXISTING janaH/ TELEGRAM DMs WITH NEWER ACTIVITY: 1"));
        assert!(!rendered.contains("gmail"));
    }
}
