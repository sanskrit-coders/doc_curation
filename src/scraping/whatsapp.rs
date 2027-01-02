//! Offline WhatsApp (`msgstore.db` + `wa.db` + `index.tsv` + `chats/*.txt`) auditing and
//! `ME:`-anchored interpersonal salience scanning against `janaH/` dossiers.

use crate::colab_cdp::{
    close_target, ensure_chrome_agent, eval_rect_center, list_targets, open_target,
    texts_match_after_normalize, BrowserDownloadGuard, CdpDownloadedFile, CdpSession,
};
use crate::hugo_site::janah_xetrasha::parse_jana_file;
use chrono::{NaiveDate, TimeZone, Utc};
use libsql::{Builder, Connection, OpenFlags};
use regex::{Regex, RegexBuilder};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use walkdir::WalkDir;

pub const DEFAULT_WHATSAPP_ROOT: &str = "/media/vvasuki/vData/text/whatsapp";
pub const DEFAULT_JANAH_REL: &str = "gitland/vishvAsa/rahaShTippanyaH/content/janaH";
pub const DEFAULT_WA_DOWNLOAD_DIR: &str = "/tmp/opencode/wa_downloads";

#[derive(Debug, Clone, Serialize)]
pub struct JanaPhoneMatch {
    pub rel_path: String,
    pub title: String,
    pub status: String,
    pub compat_current: Option<u8>,
    pub notes_only: bool,
    pub has_wa_coverage: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WaContactInfo {
    pub number: String,
    pub display_name: String,
    pub wa_name: String,
    pub full_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupSummary {
    pub cid: i64,
    pub subject: String,
    pub total_msgs: i64,
    pub me_msgs: i64,
    pub min_date: String,
    pub max_date: String,
    pub chat_file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DmSummary {
    pub cid: i64,
    pub jid: String,
    pub resolved_pn: String,
    pub phone_key: String,
    pub display_name: String,
    pub total_msgs: i64,
    pub me_msgs: i64,
    pub min_date: String,
    pub max_date: String,
    pub blocked: bool,
    pub janah: Option<JanaPhoneMatch>,
    pub chat_file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupPeerSummary {
    pub phone_or_jid: String,
    pub display_name: String,
    pub total_msgs: i64,
    pub top_groups: Vec<(String, i64)>,
    pub janah: Option<JanaPhoneMatch>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditReport {
    pub dump_dir: String,
    pub blocked_jids: Vec<(String, String)>,
    pub active_groups: Vec<GroupSummary>,
    pub top_dms: Vec<DmSummary>,
    pub missing_dm_janah: Vec<DmSummary>,
    pub stale_dm_janah: Vec<DmSummary>,
    pub top_group_peers: Vec<GroupPeerSummary>,
    pub missing_group_peer_janah: Vec<GroupPeerSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnchoredWindow {
    pub start_line: usize,
    pub end_line: usize,
    pub score: i32,
    pub date_hint: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatSalientReport {
    pub cid: i64,
    pub title: String,
    pub is_dm: bool,
    pub total_msgs: i64,
    pub me_msgs: i64,
    pub min_date: String,
    pub max_date: String,
    pub rel_path: String,
    pub janah: Option<JanaPhoneMatch>,
    pub max_score: i32,
    pub windows: Vec<AnchoredWindow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PersonChatHit {
    pub cid: i64,
    pub title: String,
    pub is_dm: bool,
    pub matched_msgs: i64,
    pub rel_path: String,
    pub windows: Vec<AnchoredWindow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PersonReport {
    pub query: String,
    pub dump_dir: String,
    pub matched_jids: Vec<String>,
    pub chats: Vec<PersonChatHit>,
}

pub fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

pub fn default_janah_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(DEFAULT_JANAH_REL)
    } else {
        PathBuf::from(DEFAULT_JANAH_REL)
    }
}

/// Auto-locate the latest dated WhatsApp dump under `/media/vvasuki/vData/text/whatsapp`.
pub fn resolve_dump_dir(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return Ok(p.to_path_buf());
    }
    let root = Path::new(DEFAULT_WHATSAPP_ROOT);
    if !root.is_dir() {
        return Err(format!(
            "Default WhatsApp dump root not found: {} (pass --dump-dir)",
            root.display()
        ));
    }
    let mut dated: Vec<PathBuf> = fs::read_dir(root)
        .map_err(|e| format!("read_dir {}: {e}", root.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.len() == 10 && n.chars().nth(4) == Some('-'))
                    .unwrap_or(false)
                && (p.join("msgstore.db").is_file() || p.join("index.tsv").is_file())
        })
        .collect();
    dated.sort();
    dated.pop().ok_or_else(|| {
        format!(
            "No dated WhatsApp dump directories found under {} (pass --dump-dir)",
            root.display()
        )
    })
}

/// Normalize ASCII and Devanāgarī digits (`०..९` -> `0..9`), returning digit-only string.
pub fn normalize_digits(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_digit() {
            out.push(c);
        } else if ('\u{0966}'..='\u{096F}').contains(&c) {
            let d = (c as u32 - 0x0966) as u8;
            out.push((b'0' + d) as char);
        }
    }
    out
}

/// Last 10 digits when >= 10 digits, else full digits.
pub fn phone_key_from_str(s: &str) -> String {
    let d = normalize_digits(s);
    if d.len() >= 10 {
        d[d.len() - 10..].to_string()
    } else {
        d
    }
}

fn phone_span_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:\+\d{1,3}[\s\-]?)?(?:\(\d{2,4}\)[\s\-]?)?[\d\u{0966}-\u{096F}][\d\u{0966}-\u{096F}\s\-]{6,14}[\d\u{0966}-\u{096F}]")
            .unwrap()
    })
}

pub fn extract_phone_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut seen = HashSet::new();
    for m in phone_span_re().find_iter(text) {
        let d = normalize_digits(m.as_str());
        if (10..=15).contains(&d.len()) {
            let k = d[d.len() - 10..].to_string();
            if seen.insert(k.clone()) {
                keys.push(k);
            }
        }
    }
    keys
}

/// Build phone -> JanaPhoneMatch index across `janaH/`, checking both structured `phone = ...`
/// frontmatter AND Google Contacts Notes / body (marking notes-only numbers with `notes_only = true`
/// so callers never promote them into structured Google Contacts `phoneNumbers`).
pub fn load_janah_phone_index(janah_dir: &Path) -> Result<HashMap<String, JanaPhoneMatch>, String> {
    let mut map: HashMap<String, JanaPhoneMatch> = HashMap::new();
    if !janah_dir.is_dir() {
        return Ok(map);
    }
    let fm_phone_re = Regex::new(r#"(?m)^phone\s*=\s*"([^"]*)""#).unwrap();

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
        let has_wa = entry.sources.iter().any(|s| s.eq_ignore_ascii_case("WhatsApp"))
            || entry.raw_body.contains("WhatsApp")
            || entry.raw_body.contains("dm_")
            || entry.groups.iter().any(|g| {
                matches!(
                    g.as_str(),
                    "VDS" | "van-blog" | "Adhyeta" | "sanskrit-coders" | "SSEC99cs"
                )
            });

        let mut structured_keys: HashSet<String> = HashSet::new();
        if let Some(cap) = fm_phone_re.captures(&entry.raw_fm) {
            for k in extract_phone_keys(&cap[1]) {
                structured_keys.insert(k.clone());
                map.entry(k).or_insert_with(|| JanaPhoneMatch {
                    rel_path: rel.clone(),
                    title: entry.title.clone(),
                    status: entry.status.clone(),
                    compat_current: entry.compat_current,
                    notes_only: false,
                    has_wa_coverage: has_wa,
                });
            }
        }
        for k in extract_phone_keys(&entry.raw_body) {
            if !structured_keys.contains(&k) {
                map.entry(k).or_insert_with(|| JanaPhoneMatch {
                    rel_path: rel.clone(),
                    title: entry.title.clone(),
                    status: entry.status.clone(),
                    compat_current: entry.compat_current,
                    notes_only: true,
                    has_wa_coverage: has_wa,
                });
            }
        }
    }
    Ok(map)
}

fn load_index_tsv(dump_dir: &Path) -> HashMap<i64, (String, String, i64, String, String, String)> {
    let mut out = HashMap::new();
    let idx_path = dump_dir.join("index.tsv");
    let Ok(txt) = fs::read_to_string(&idx_path) else {
        return out;
    };
    for line in txt.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 7 {
            continue;
        }
        if let Ok(cid) = cols[0].trim().parse::<i64>() {
            let cnt = cols[3].trim().parse::<i64>().unwrap_or(0);
            out.insert(
                cid,
                (
                    cols[1].to_string(),
                    cols[2].to_string(),
                    cnt,
                    cols[4].to_string(),
                    cols[5].to_string(),
                    cols[6].to_string(),
                ),
            );
        }
    }
    out
}

pub(crate) struct DbLookup {
    pub(crate) jid_by_id: HashMap<i64, String>,
    pub(crate) lid_to_pn: HashMap<String, String>,
    pub(crate) wa_contacts: HashMap<String, WaContactInfo>,
    pub(crate) blocked: HashSet<String>,
}

pub(crate) fn run_sync<F, T>(fut: F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    rt.block_on(fut)
}

pub(crate) async fn open_ro(path: &Path) -> Result<Connection, String> {
    let db = Builder::new_local(path)
        .flags(OpenFlags::SQLITE_OPEN_READ_ONLY)
        .build()
        .await
        .map_err(|e| format!("open sqlite {}: {e}", path.display()))?;
    db.connect()
        .map_err(|e| format!("connect sqlite {}: {e}", path.display()))
}

pub(crate) async fn load_db_lookup(mcon: &Connection, wa_db: Option<&Connection>) -> Result<DbLookup, String> {
    let mut jid_by_id = HashMap::new();
    {
        let mut rows = mcon
            .query("SELECT _id, COALESCE(raw_string, '') FROM jid", ())
            .await
            .map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            let id: i64 = row.get(0).map_err(|e| e.to_string())?;
            let raw: String = row.get(1).map_err(|e| e.to_string())?;
            jid_by_id.insert(id, raw);
        }
    }
    let mut lid_to_pn = HashMap::new();
    if let Ok(mut rows) = mcon
        .query("SELECT jid_row_id, lid_row_id FROM jid_map", ())
        .await
    {
        while let Ok(Some(row)) = rows.next().await {
            if let (Ok(pn_id), Ok(lid_id)) = (row.get::<i64>(0), row.get::<i64>(1)) {
                if let (Some(pn), Some(lid)) = (jid_by_id.get(&pn_id), jid_by_id.get(&lid_id)) {
                    lid_to_pn.insert(lid.clone(), pn.clone());
                }
            }
        }
    }
    let mut wa_contacts = HashMap::new();
    let mut blocked = HashSet::new();
    if let Some(wcon) = wa_db {
        if let Ok(mut rows) = wcon
            .query(
                "SELECT COALESCE(jid,''), COALESCE(number,''), COALESCE(display_name,''), \
                 COALESCE(wa_name,''), COALESCE(given_name,''), COALESCE(family_name,'') FROM wa_contacts",
                (),
            )
            .await
        {
            while let Ok(Some(row)) = rows.next().await {
                if let (Ok(jid), Ok(num), Ok(dn), Ok(wn), Ok(gn), Ok(fnm)) = (
                    row.get::<String>(0),
                    row.get::<String>(1),
                    row.get::<String>(2),
                    row.get::<String>(3),
                    row.get::<String>(4),
                    row.get::<String>(5),
                ) {
                    let full_name = [gn, fnm]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    wa_contacts.insert(
                        jid,
                        WaContactInfo {
                            number: num,
                            display_name: dn,
                            wa_name: wn,
                            full_name,
                        },
                    );
                }
            }
        }
        if let Ok(mut rows) = wcon
            .query("SELECT COALESCE(jid,'') FROM wa_block_list", ())
            .await
        {
            while let Ok(Some(row)) = rows.next().await {
                if let Ok(j) = row.get::<String>(0) {
                    if !j.is_empty() {
                        blocked.insert(j);
                    }
                }
            }
        }
    }
    Ok(DbLookup {
        jid_by_id,
        lid_to_pn,
        wa_contacts,
        blocked,
    })
}

pub(crate) fn resolve_jid_details(lookup: &DbLookup, raw: &str) -> (String, String, String, bool) {
    let pn = lookup
        .lid_to_pn
        .get(raw)
        .map(|s| s.as_str())
        .unwrap_or(raw)
        .to_string();
    let info = lookup
        .wa_contacts
        .get(&pn)
        .or_else(|| lookup.wa_contacts.get(raw));
    let name = info
        .map(|c| {
            if !c.display_name.is_empty() {
                c.display_name.clone()
            } else if !c.wa_name.is_empty() {
                c.wa_name.clone()
            } else {
                c.full_name.clone()
            }
        })
        .unwrap_or_default();
    let pkey = if let Some(c) = info.filter(|c| !c.number.is_empty()) {
        phone_key_from_str(&c.number)
    } else if pn.contains("@s.whatsapp.net") {
        phone_key_from_str(pn.split('@').next().unwrap_or(""))
    } else {
        String::new()
    };
    let is_blk = lookup.blocked.contains(raw) || lookup.blocked.contains(&pn);
    (pn, pkey, name, is_blk)
}

pub fn audit_whatsapp(
    dump_dir: &Path,
    janah_dir: &Path,
    min_dm: i64,
    min_me_group: i64,
    min_group_peer: i64,
    limit: usize,
) -> Result<AuditReport, String> {
    let janah_map = load_janah_phone_index(janah_dir)?;
    let idx_map = load_index_tsv(dump_dir);
    let msg_path = dump_dir.join("msgstore.db");
    if !msg_path.is_file() {
        return Err(format!("msgstore.db not found in {}", dump_dir.display()));
    }
    let wa_path = dump_dir.join("wa.db");
    let dump_dir_str = dump_dir.display().to_string();

    run_sync(async move {
        let mcon = open_ro(&msg_path).await?;
        let wcon = if wa_path.is_file() {
            Some(open_ro(&wa_path).await?)
        } else {
            None
        };
        let lookup = load_db_lookup(&mcon, wcon.as_ref()).await?;

        let mut blocked_jids = Vec::new();
        for b in &lookup.blocked {
            let (pn, _pk, nm, _) = resolve_jid_details(&lookup, b);
            blocked_jids.push((b.clone(), format!("{pn} ({nm})")));
        }
        blocked_jids.sort();

        // Active groups anchored by ME count
        let mut active_groups = Vec::new();
        {
            let mut rows = mcon
                .query(
                    "SELECT c._id, COALESCE(c.subject, ''), COUNT(*),
                            SUM(CASE WHEN m.from_me = 1 THEN 1 ELSE 0 END) as me_cnt,
                            COALESCE(MIN(datetime(m.timestamp/1000, 'unixepoch', '+05:30')), ''),
                            COALESCE(MAX(datetime(m.timestamp/1000, 'unixepoch', '+05:30')), '')
                     FROM message m
                     JOIN chat c ON m.chat_row_id = c._id
                     JOIN jid j ON c.jid_row_id = j._id
                     WHERE j.raw_string LIKE '%@g.us'
                     GROUP BY c._id
                     HAVING me_cnt >= ?1
                     ORDER BY me_cnt DESC",
                    [min_me_group],
                )
                .await
                .map_err(|e| e.to_string())?;
            while let Some(r) = rows.next().await.map_err(|e| e.to_string())? {
                let cid: i64 = r.get(0).map_err(|e| e.to_string())?;
                active_groups.push(GroupSummary {
                    cid,
                    subject: r.get(1).map_err(|e| e.to_string())?,
                    total_msgs: r.get(2).map_err(|e| e.to_string())?,
                    me_msgs: r.get(3).map_err(|e| e.to_string())?,
                    min_date: r
                        .get::<String>(4)
                        .map_err(|e| e.to_string())?
                        .chars()
                        .take(10)
                        .collect(),
                    max_date: r
                        .get::<String>(5)
                        .map_err(|e| e.to_string())?
                        .chars()
                        .take(10)
                        .collect(),
                    chat_file: idx_map.get(&cid).map(|v| v.5.clone()),
                });
            }
        }

        // DMs
        let mut top_dms = Vec::new();
        let mut missing_dm_janah = Vec::new();
        let mut stale_dm_janah = Vec::new();
        {
            let mut rows = mcon
                .query(
                    "SELECT c._id, COALESCE(j.raw_string,''), COUNT(*) as tot,
                            SUM(CASE WHEN m.from_me = 1 THEN 1 ELSE 0 END) as me_cnt,
                            COALESCE(MIN(datetime(m.timestamp/1000, 'unixepoch', '+05:30')), ''),
                            COALESCE(MAX(datetime(m.timestamp/1000, 'unixepoch', '+05:30')), '')
                     FROM message m
                     JOIN chat c ON m.chat_row_id = c._id
                     JOIN jid j ON c.jid_row_id = j._id
                     WHERE j.raw_string NOT LIKE '%@g.us'
                       AND j.raw_string NOT LIKE '%@broadcast'
                       AND j.raw_string NOT LIKE '%@newsletter'
                     GROUP BY c._id
                     HAVING tot >= ?1
                     ORDER BY tot DESC",
                    [min_dm],
                )
                .await
                .map_err(|e| e.to_string())?;
            while let Some(r) = rows.next().await.map_err(|e| e.to_string())? {
                let cid: i64 = r.get(0).map_err(|e| e.to_string())?;
                let raw: String = r.get(1).map_err(|e| e.to_string())?;
                let tot: i64 = r.get(2).map_err(|e| e.to_string())?;
                let me_c: i64 = r.get(3).map_err(|e| e.to_string())?;
                let dmin: String = r.get(4).map_err(|e| e.to_string())?;
                let dmax: String = r.get(5).map_err(|e| e.to_string())?;
                let (pn, pkey, mut name, is_blk) = resolve_jid_details(&lookup, &raw);
                let chat_file = idx_map.get(&cid).map(|v| v.5.clone());
                if name.is_empty() {
                    if let Some((_, t, _, _, _, _)) = idx_map.get(&cid) {
                        name = t.clone();
                    }
                }
                let janah = if !pkey.is_empty() {
                    janah_map.get(&pkey).cloned()
                } else {
                    None
                };
                let dm = DmSummary {
                    cid,
                    jid: raw,
                    resolved_pn: pn,
                    phone_key: pkey,
                    display_name: name,
                    total_msgs: tot,
                    me_msgs: me_c,
                    min_date: dmin.chars().take(10).collect(),
                    max_date: dmax.chars().take(10).collect(),
                    blocked: is_blk,
                    janah: janah.clone(),
                    chat_file,
                };
                if janah.is_none() {
                    missing_dm_janah.push(dm.clone());
                } else if let Some(ref j) = janah {
                    if !j.has_wa_coverage {
                        stale_dm_janah.push(dm.clone());
                    }
                }
                if top_dms.len() < limit {
                    top_dms.push(dm);
                }
            }
        }

        // Top peers across ME-active groups (me_cnt >= 20) in a single grouped pass
        let mut top_group_peers = Vec::new();
        let mut missing_group_peer_janah = Vec::new();
        {
            let mut rows = mcon
                .query(
                    "WITH active_grp AS (
                         SELECT m.chat_row_id AS cid, COALESCE(c.subject, '') AS subj
                         FROM message m
                         JOIN chat c ON m.chat_row_id = c._id
                         JOIN jid j ON c.jid_row_id = j._id
                         WHERE j.raw_string LIKE '%@g.us' AND m.from_me = 1
                         GROUP BY m.chat_row_id
                         HAVING COUNT(*) >= 20
                     )
                     SELECT COALESCE(jm.jid_row_id, m.sender_jid_row_id) AS uid,
                            ag.subj,
                            COUNT(*) AS cnt
                     FROM message m
                     JOIN active_grp ag ON m.chat_row_id = ag.cid
                     LEFT JOIN jid_map jm ON m.sender_jid_row_id = jm.lid_row_id
                     WHERE m.from_me = 0
                       AND m.sender_jid_row_id IS NOT NULL
                     GROUP BY uid, ag.cid",
                    (),
                )
                .await
                .map_err(|e| e.to_string())?;

            let mut by_uid: HashMap<i64, (i64, Vec<(String, i64)>)> = HashMap::new();
            while let Some(r) = rows.next().await.map_err(|e| e.to_string())? {
                let uid: i64 = r.get(0).map_err(|e| e.to_string())?;
                let subj: String = r.get(1).map_err(|e| e.to_string())?;
                let cnt: i64 = r.get(2).map_err(|e| e.to_string())?;
                let entry = by_uid.entry(uid).or_insert_with(|| (0, Vec::new()));
                entry.0 += cnt;
                entry.1.push((subj, cnt));
            }

            let mut peer_uids: Vec<(i64, i64, Vec<(String, i64)>)> = by_uid
                .into_iter()
                .filter(|(_, (tot, _))| *tot >= min_group_peer)
                .map(|(uid, (tot, mut grps))| {
                    grps.sort_by(|a, b| b.1.cmp(&a.1));
                    grps.truncate(6);
                    (uid, tot, grps)
                })
                .collect();
            peer_uids.sort_by(|a, b| b.1.cmp(&a.1));

            for (uid, cnt, top_groups) in peer_uids.into_iter().take(limit * 2) {
                let raw = lookup.jid_by_id.get(&uid).cloned().unwrap_or_default();
                if raw.is_empty() || raw.contains("13135550002") || raw.contains("867051314767696") {
                    continue;
                }
                let (_pn, pkey, name, _) = resolve_jid_details(&lookup, &raw);
                let janah = if !pkey.is_empty() {
                    janah_map.get(&pkey).cloned()
                } else {
                    None
                };
                let peer = GroupPeerSummary {
                    phone_or_jid: if pkey.is_empty() { raw } else { pkey },
                    display_name: name,
                    total_msgs: cnt,
                    top_groups,
                    janah: janah.clone(),
                };
                if janah.is_none() {
                    missing_group_peer_janah.push(peer.clone());
                }
                if top_group_peers.len() < limit {
                    top_group_peers.push(peer);
                }
            }
        }

        Ok(AuditReport {
            dump_dir: dump_dir_str,
            blocked_jids,
            active_groups,
            top_dms,
            missing_dm_janah,
            stale_dm_janah,
            top_group_peers,
            missing_group_peer_janah,
        })
    })
}

fn high_salient_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(\b(sorry|apologiz|apology|forgiv|kshamikkavum|kSham|rude|hurt|upset|offend|offence|disrespect|sadacara|sadAchAra|lack of|personal attack|shut up|stfu|block(ed|ing)?|unfriend|kick(ed)?|remov(e|ed|ing)|ban(ned)?|left the group|quit(ting)?|exiting|trust|betray|backstab|two.?faced|liar|you lied|false accus|slander|defam|threat|harass|arrogant|ego|snob|retarded|retard|idiot|stupid|moron|clown|lunatic|hypocrit|bigot|coward|pest|irritat|creep|thank you so much|grateful|deeply appreciate|saved me|blessing|kindness|disappoint(ed|ing)|fed up|patience|warn(ing)?|police|lawyer|court|nauseat|cheep|cheap|private(ly)?|confidential|off.?record|delete this|remove this|dox|breach of trust|divorce|passed away|hospital|icu|cancer|surgery|funeral)\b|क्षमा|अपमान|निन्दा|द्रोह|कुपित|क्रोध|दुःख|असह्य|धृष्ट|मूर्ख|नीच|धिक्|विश्वासघात|लज्जा|कपट|दुष्ट|द्वेष्ट|विकार)",
        )
        .unwrap()
    })
}

fn direct_addr_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(\byou\b|\byour\b|\bu\b|\bme\b|\bmy\b|\bi am\b|\bi'm\b|\bi feel\b|\bvishv|\bswamy\b|\bmahodaya\b|भवान्|भवतः|भवता|त्वम्|तव|अहम्|मे\b|मम|@)")
            .unwrap()
    })
}

fn politics_noise_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(modi|bjp|congress|scamgress|nehru|gandhi|mughal|aurangzeb|trump|biden|ukraine|russia|pakistan|israel|gaza|hamas|ambedkar|savarkar|jinnah|babri|waqf)\b")
            .unwrap()
    })
}

fn line_date_prefix(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('[')?;
    if rest.len() >= 10 && rest.as_bytes()[4] == b'-' && rest.as_bytes()[7] == b'-' {
        Some(&rest[..10])
    } else {
        None
    }
}

fn is_me_anchor_line(line: &str) -> bool {
    if !line.contains("] ME:") {
        return false;
    }
    let after = line.split("] ME:").nth(1).unwrap_or("").trim();
    if after.is_empty() || after == "[type=7]" || after == "[type=15]" {
        return false;
    }
    true
}

fn score_anchored_window(
    lines: &[String],
    start: usize,
    end: usize,
    exclude_politics: bool,
) -> i32 {
    let joined = lines[start..=end].join("\n");
    let hi = high_salient_re().find_iter(&joined).count() as i32;
    if hi == 0 && !joined.contains("[type=90]") {
        return 0;
    }
    let addr = direct_addr_re().find_iter(&joined).count() as i32;
    if addr == 0 && !joined.contains("[type=90]") {
        return 0;
    }
    let pol = politics_noise_re().find_iter(&joined).count() as i32;
    if exclude_politics && pol > 0 && hi < 2 {
        return 0;
    }
    let has_other_speaker = (start..=end).any(|idx| {
        let l = &lines[idx];
        l.starts_with('[') && !l.contains("] ME:") && !l.contains("[type=7]")
    });
    let mut score = hi * 2 + addr.min(3);
    if has_other_speaker {
        score += 1;
    }
    if joined.contains("[type=90]") {
        score += 2;
    }
    score
}

/// Merge overlapping `[start..=end]` line spans anchored around `ME:` messages (or custom predicate).
pub fn extract_anchored_windows<F>(
    lines: &[String],
    radius: usize,
    after_date: Option<&str>,
    is_anchor: F,
    scorer: impl Fn(&[String], usize, usize) -> i32,
    min_score: i32,
) -> Vec<AnchoredWindow>
where
    F: Fn(&str) -> bool,
{
    let n = lines.len();
    if n == 0 {
        return vec![];
    }
    let mut intervals: Vec<(usize, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if !is_anchor(line) {
            continue;
        }
        if let Some(after) = after_date {
            if let Some(d) = line_date_prefix(line) {
                if d < after {
                    continue;
                }
            }
        }
        let s = i.saturating_sub(radius);
        let e = (i + radius).min(n - 1);
        if let Some(last) = intervals.last_mut() {
            if s <= last.1 + 1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        intervals.push((s, e));
    }

    let mut out = Vec::new();
    for (s, e) in intervals {
        let sc = scorer(lines, s, e);
        if sc >= min_score {
            let date_hint = (s..=e)
                .find_map(|k| line_date_prefix(&lines[k]).map(|x| x.to_string()))
                .unwrap_or_default();
            let clipped = lines[s..=e]
                .iter()
                .map(|l| l.chars().take(320).collect())
                .collect();
            out.push(AnchoredWindow {
                start_line: s + 1,
                end_line: e + 1,
                score: sc,
                date_hint,
                lines: clipped,
            });
        }
    }
    out
}

pub fn scan_salient_anchored(
    dump_dir: &Path,
    janah_dir: Option<&Path>,
    min_me_group: i64,
    min_dm: i64,
    anchor_radius: usize,
    after_date: Option<&str>,
    chat_filter: Option<&str>,
    min_score: i32,
    exclude_politics: bool,
) -> Result<Vec<ChatSalientReport>, String> {
    let idx_map = load_index_tsv(dump_dir);
    if idx_map.is_empty() {
        return Err(format!("index.tsv empty or missing in {}", dump_dir.display()));
    }
    let janah_map = match janah_dir {
        Some(jd) if jd.is_dir() => load_janah_phone_index(jd)?,
        _ => HashMap::new(),
    };

    let mut group_me_counts: HashMap<i64, i64> = HashMap::new();
    let msg_path = dump_dir.join("msgstore.db");
    let wa_path = dump_dir.join("wa.db");
    let lookup_opt: Option<DbLookup> = if msg_path.is_file() {
        let (lk, mc_map) = run_sync(async {
            let mcon = open_ro(&msg_path).await?;
            let wcon = if wa_path.is_file() {
                Some(open_ro(&wa_path).await?)
            } else {
                None
            };
            let lk = load_db_lookup(&mcon, wcon.as_ref()).await?;
            let mut mc_map = HashMap::new();
            if let Ok(mut rows) = mcon
                .query(
                    "SELECT chat_row_id, SUM(CASE WHEN from_me=1 THEN 1 ELSE 0 END) FROM message GROUP BY chat_row_id",
                    (),
                )
                .await
            {
                while let Ok(Some(r)) = rows.next().await {
                    if let (Ok(cid), Ok(mc)) = (r.get::<i64>(0), r.get::<i64>(1)) {
                        mc_map.insert(cid, mc);
                    }
                }
            }
            Ok((lk, mc_map))
        })?;
        group_me_counts = mc_map;
        Some(lk)
    } else {
        None
    };

    let filter_lc = chat_filter.map(|s| s.to_lowercase());
    let mut reports = Vec::new();
    let mut cids: Vec<i64> = idx_map.keys().copied().collect();
    cids.sort_unstable();

    for cid in cids {
        let (jid, title, cnt, dmin, dmax, relp) = &idx_map[&cid];
        if jid.contains("@newsletter") || jid.contains("@broadcast") {
            continue;
        }
        let is_dm = relp.starts_with("chats/dm_");
        if is_dm && *cnt < min_dm {
            continue;
        }
        let me_msgs = group_me_counts.get(&cid).copied().unwrap_or(0);
        if !is_dm && !group_me_counts.is_empty() && me_msgs < min_me_group {
            continue;
        }
        if let Some(ref f) = filter_lc {
            if !title.to_lowercase().contains(f)
                && !relp.to_lowercase().contains(f)
                && !jid.to_lowercase().contains(f)
            {
                continue;
            }
        }
        if let Some(after) = after_date {
            if !dmax.is_empty() && dmax.as_str() < after {
                continue;
            }
        }
        let fp = dump_dir.join(relp);
        let Ok(bytes) = fs::read(&fp) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).replace('\0', "");
        let lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();

        let windows = extract_anchored_windows(
            &lines,
            anchor_radius,
            after_date,
            is_me_anchor_line,
            |ls, s, e| score_anchored_window(ls, s, e, exclude_politics),
            min_score,
        );
        if windows.is_empty() {
            continue;
        }
        let max_score = windows.iter().map(|w| w.score).max().unwrap_or(0);
        let janah = if is_dm {
            let pkey = if let Some(ref lk) = lookup_opt {
                resolve_jid_details(lk, jid).1
            } else {
                phone_key_from_str(jid.split('@').next().unwrap_or(""))
            };
            if pkey.is_empty() {
                None
            } else {
                janah_map.get(&pkey).cloned()
            }
        } else {
            None
        };

        reports.push(ChatSalientReport {
            cid,
            title: title.clone(),
            is_dm,
            total_msgs: *cnt,
            me_msgs,
            min_date: dmin.clone(),
            max_date: dmax.clone(),
            rel_path: relp.clone(),
            janah,
            max_score,
            windows,
        });
    }

    reports.sort_by(|a, b| {
        b.max_score
            .cmp(&a.max_score)
            .then_with(|| b.windows.len().cmp(&a.windows.len()))
            .then_with(|| b.total_msgs.cmp(&a.total_msgs))
    });
    Ok(reports)
}

/// Extract all DM and shared-group interactions for a person (`query` matched against phone digits,
/// resolved LIDs, contact names, or chat filenames), optionally anchored near `ME:` messages.
pub fn inspect_person(
    dump_dir: &Path,
    query: &str,
    anchor_only: bool,
    anchor_radius: usize,
) -> Result<PersonReport, String> {
    let idx_map = load_index_tsv(dump_dir);
    let q_digits = phone_key_from_str(query);
    let q_lc = query.to_lowercase();

    let mut match_tokens: BTreeSet<String> = BTreeSet::new();
    if !q_lc.is_empty() {
        match_tokens.insert(q_lc.clone());
    }
    if q_digits.len() >= 8 {
        match_tokens.insert(q_digits.clone());
    }
    let mut matched_jids = BTreeSet::new();

    let msg_path = dump_dir.join("msgstore.db");
    let wa_path = dump_dir.join("wa.db");
    if msg_path.is_file() {
        let lookup = run_sync(async {
            let mcon = open_ro(&msg_path).await?;
            let wcon = if wa_path.is_file() {
                Some(open_ro(&wa_path).await?)
            } else {
                None
            };
            load_db_lookup(&mcon, wcon.as_ref()).await
        })?;
        for raw in lookup.jid_by_id.values() {
            let (pn, pk, name, _) = resolve_jid_details(&lookup, raw);
            let hit = (!q_digits.is_empty()
                && q_digits.len() >= 8
                && (pk == q_digits || pn.contains(&q_digits) || raw.contains(&q_digits)))
                || (!q_lc.is_empty() && name.to_lowercase().contains(&q_lc));
            if hit {
                matched_jids.insert(raw.clone());
                if let Some(u) = raw.split('@').next() {
                    if !u.is_empty() {
                        match_tokens.insert(u.to_lowercase());
                    }
                }
                if !name.is_empty() {
                    match_tokens.insert(name.to_lowercase());
                }
            }
        }
    }

    let mut chats = Vec::new();
    let mut cids: Vec<i64> = idx_map.keys().copied().collect();
    cids.sort_unstable();

    for cid in cids {
        let (jid, title, _cnt, _dmin, _dmax, relp) = &idx_map[&cid];
        if jid.contains("@newsletter") || jid.contains("@broadcast") {
            continue;
        }
        let is_dm = relp.starts_with("chats/dm_");
        let fp = dump_dir.join(relp);
        let Ok(bytes) = fs::read(&fp) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).replace('\0', "");
        let lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();

        let header_match = match_tokens
            .iter()
            .any(|t| jid.to_lowercase().contains(t) || title.to_lowercase().contains(t) || relp.to_lowercase().contains(t));

        let person_lines: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let lc = l.to_lowercase();
                if match_tokens.iter().any(|t| lc.contains(t)) {
                    Some(i)
                } else {
                    None
                }
            })
            .collect();

        if !header_match && person_lines.is_empty() {
            continue;
        }

        let windows = if is_dm && header_match {
            if anchor_only {
                extract_anchored_windows(
                    &lines,
                    anchor_radius,
                    None,
                    is_me_anchor_line,
                    |_, _, _| 1,
                    1,
                )
            } else {
                extract_anchored_windows(
                    &lines,
                    anchor_radius,
                    None,
                    |l| !l.contains("[type=7]"),
                    |_, _, _| 1,
                    1,
                )
            }
        } else {
            let mut person_set: HashSet<usize> = person_lines.iter().copied().collect();
            if anchor_only {
                let me_set: HashSet<usize> = lines
                    .iter()
                    .enumerate()
                    .filter_map(|(i, l)| if is_me_anchor_line(l) { Some(i) } else { None })
                    .collect();
                person_set.retain(|&idx| {
                    let lo = idx.saturating_sub(anchor_radius + 1);
                    let hi = idx + anchor_radius + 1;
                    (lo..=hi).any(|m| me_set.contains(&m))
                });
            }
            if person_set.is_empty() {
                continue;
            }
            let mut anchors: Vec<usize> = person_set.into_iter().collect();
            anchors.sort_unstable();
            let mut merged: Vec<(usize, usize)> = Vec::new();
            let n = lines.len();
            for i in anchors {
                let s = i.saturating_sub(anchor_radius);
                let e = (i + anchor_radius).min(n - 1);
                if let Some(last) = merged.last_mut() {
                    if s <= last.1 + 1 {
                        last.1 = last.1.max(e);
                        continue;
                    }
                }
                merged.push((s, e));
            }
            merged
                .into_iter()
                .map(|(s, e)| {
                    let date_hint = (s..=e)
                        .find_map(|k| line_date_prefix(&lines[k]).map(|x| x.to_string()))
                        .unwrap_or_default();
                    AnchoredWindow {
                        start_line: s + 1,
                        end_line: e + 1,
                        score: 1,
                        date_hint,
                        lines: lines[s..=e]
                            .iter()
                            .map(|l| l.chars().take(320).collect())
                            .collect(),
                    }
                })
                .collect()
        };

        if windows.is_empty() && !header_match {
            continue;
        }
        chats.push(PersonChatHit {
            cid,
            title: title.clone(),
            is_dm,
            matched_msgs: if is_dm && header_match {
                lines.len() as i64
            } else {
                person_lines.len() as i64
            },
            rel_path: relp.clone(),
            windows,
        });
    }

    chats.sort_by(|a, b| b.matched_msgs.cmp(&a.matched_msgs));
    Ok(PersonReport {
        query: query.to_string(),
        dump_dir: dump_dir.display().to_string(),
        matched_jids: matched_jids.into_iter().collect(),
        chats,
    })
}

pub fn format_audit_report(r: &AuditReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("Dump: {}\n", r.dump_dir));
    out.push_str(&format!("Blocked JIDs: {}\n", r.blocked_jids.len()));
    for (j, info) in &r.blocked_jids {
        out.push_str(&format!("  BLOCKED: {j} -> {info}\n"));
    }
    out.push_str(&format!(
        "\n=== ACTIVE GROUPS (ME >= threshold): {} ===\n",
        r.active_groups.len()
    ));
    for g in r.active_groups.iter().take(40) {
        out.push_str(&format!(
            "  cid={:5} | me={:5} | tot={:6} | {}..{} | {}\n",
            g.cid, g.me_msgs, g.total_msgs, g.min_date, g.max_date, g.subject
        ));
    }
    out.push_str(&format!(
        "\n=== MISSING janaH/ DOSSIERS FOR DMs: {} ===\n",
        r.missing_dm_janah.len()
    ));
    for d in r.missing_dm_janah.iter().take(40) {
        out.push_str(&format!(
            "  cid={:5} | tot={:5} (me={:4}) | {}..{} | {} | {} | {}\n",
            d.cid,
            d.total_msgs,
            d.me_msgs,
            d.min_date,
            d.max_date,
            d.phone_key,
            d.display_name,
            d.chat_file.as_deref().unwrap_or("-")
        ));
    }
    out.push_str(&format!(
        "\n=== EXISTING janaH/ DMs LACKING WhatsApp COVERAGE: {} ===\n",
        r.stale_dm_janah.len()
    ));
    for d in r.stale_dm_janah.iter().take(40) {
        let j = d.janah.as_ref().unwrap();
        out.push_str(&format!(
            "  cid={:5} | tot={:5} (me={:4}) | {} -> {} (notes_only={})\n",
            d.cid, d.total_msgs, d.me_msgs, d.phone_key, j.rel_path, j.notes_only
        ));
    }
    out.push_str(&format!(
        "\n=== TOP GROUP PEERS MISSING janaH/: {} ===\n",
        r.missing_group_peer_janah.len()
    ));
    for p in r.missing_group_peer_janah.iter().take(40) {
        let grps: Vec<String> = p
            .top_groups
            .iter()
            .map(|(g, n)| format!("{g}({n})"))
            .collect();
        out.push_str(&format!(
            "  cnt={:5} | {:15} | {} | {}\n",
            p.total_msgs,
            p.phone_or_jid,
            p.display_name,
            grps.join(", ")
        ));
    }
    out
}

pub fn format_salient_reports(reports: &[ChatSalientReport], max_chats: usize, max_windows: usize) -> String {
    let mut out = format!("Salient chats (ME-anchored): {}\n", reports.len());
    for r in reports.iter().take(max_chats) {
        let kind = if r.is_dm { "DM" } else { "GRP" };
        let jtag = r
            .janah
            .as_ref()
            .map(|j| format!(" | janaH={} (notes_only={})", j.rel_path, j.notes_only))
            .unwrap_or_default();
        out.push_str(&format!(
            "\n=== [{kind} {}] {} | tot={} me={} | {}..{} | max_score={} | wins={}{} | {} ===\n",
            r.cid,
            r.title,
            r.total_msgs,
            r.me_msgs,
            r.min_date,
            r.max_date,
            r.max_score,
            r.windows.len(),
            jtag,
            r.rel_path
        ));
        let mut sorted = r.windows.clone();
        sorted.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.start_line.cmp(&b.start_line)));
        for w in sorted.iter().take(max_windows) {
            out.push_str(&format!(
                "  --- score={} L{}..L{} ({}) ---\n",
                w.score, w.start_line, w.end_line, w.date_hint
            ));
            for l in &w.lines {
                out.push_str(&format!("  {l}\n"));
            }
        }
    }
    out
}

pub fn format_web_report(r: &WaWebReport) -> String {
        let mut out = format!(
            "WhatsApp Web ({}) | device={} | since={} | indexed chats={} msgs={}\n",
            r.cdp_url, r.device_wid, r.since, r.total_indexed_chats, r.total_indexed_msgs
        );
        out.push_str(&format!("\n=== ACTIVE DMs: {} ===\n", r.active_dms.len()));
        for d in &r.active_dms {
            let jtag = d
                .janah
                .as_ref()
                .map(|j| format!(" -> {} (compat={:?}, notes_only={})", j.rel_path, j.compat_current, j.notes_only))
                .unwrap_or_else(|| " [MISSING janaH/]".to_string());
            out.push_str(&format!(
                "  me={:3} tot={:4} | {} | {:14} | {}{}\n",
                d.me_msgs,
                d.total_msgs,
                d.max_date,
                d.phone_key,
                if d.name.is_empty() { &d.jid } else { &d.name },
                jtag
            ));
        }
        out.push_str(&format!("\n=== ACTIVE GROUPS: {} ===\n", r.active_groups.len()));
        for g in &r.active_groups {
            out.push_str(&format!(
                "  me={:3} tot={:4} | {} | {}\n",
                g.me_msgs,
                g.total_msgs,
                g.max_date,
                if g.name.is_empty() { &g.jid } else { &g.name }
            ));
        }
        if let Some(ref hdr) = r.opened_chat_header {
            out.push_str(&format!("\n=== OPENED CHAT: {hdr} ({} msgs) ===\n", r.opened_messages.len()));
            for m in &r.opened_messages {
                let att = m
                    .attachment_title
                    .as_deref()
                    .filter(|t| !t.is_empty())
                    .map(|t| format!("[attachment: {t}] "))
                    .unwrap_or_default();
                if let Some(ref q) = m.quoted {
                    out.push_str(&format!("  {}{}[replying to: {}] {}\n", m.meta, att, q, m.text.replace('\n', " \\n ")));
                } else {
                    out.push_str(&format!("  {}{}{}\n", m.meta, att, m.text.replace('\n', " \\n ")));
                }
            }
        }
        if !r.downloaded_files.is_empty() {
            out.push_str(&format!(
                "\n=== DOWNLOADED ATTACHMENTS: {} ===\n",
                r.downloaded_files.len()
            ));
            for f in &r.downloaded_files {
                out.push_str(&format!(
                    "  [{}] {} ({} bytes) -> {}\n",
                    f.state, f.suggested_filename, f.total_bytes, f.file_path
                ));
            }
        }
        out
    }

    #[derive(Debug, Clone, Serialize)]
    pub struct WaWebChatRow {
        pub jid: String,
        pub is_group: bool,
        pub name: String,
        pub phone: String,
        pub phone_key: String,
        pub total_msgs: i64,
        pub me_msgs: i64,
        pub max_date: String,
        pub janah: Option<JanaPhoneMatch>,
    }

    #[derive(Debug, Clone, Serialize)]
    pub struct WaWebMessage {
        pub meta: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub quoted: Option<String>,
        pub text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub data_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub attachment_title: Option<String>,
    }

    #[derive(Debug, Clone, Serialize)]
    pub struct WaWebReport {
        pub cdp_url: String,
        pub since: String,
        pub device_wid: String,
        pub total_indexed_chats: usize,
        pub total_indexed_msgs: usize,
        pub active_dms: Vec<WaWebChatRow>,
        pub missing_dm_janah: Vec<WaWebChatRow>,
        pub active_groups: Vec<WaWebChatRow>,
        pub opened_chat_header: Option<String>,
        pub opened_messages: Vec<WaWebMessage>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub downloaded_files: Vec<CdpDownloadedFile>,
    }

    pub fn compile_download_patterns(patterns: &[String]) -> Result<Vec<Regex>, String> {
        patterns
            .iter()
            .filter(|s| !s.trim().is_empty())
            .map(|pat| {
                RegexBuilder::new(pat)
                    .case_insensitive(true)
                    .build()
                    .map_err(|e| format!("Invalid --download-pattern '{pat}': {e}"))
            })
            .collect()
    }

    pub fn resolve_web_since_cutoff(since: Option<&str>) -> Result<(String, i64), String> {
        let date_str = match since {
            Some(s) => s.trim().to_string(),
            None => {
                if let Ok(ddir) = resolve_dump_dir(None) {
                    if let Some(fname) = ddir.file_name().and_then(|x| x.to_str()) {
                        fname.to_string()
                    } else {
                        (Utc::now() - chrono::Duration::days(7))
                            .format("%Y-%m-%d")
                            .to_string()
                    }
                } else {
                    (Utc::now() - chrono::Duration::days(7))
                        .format("%Y-%m-%d")
                        .to_string()
                }
            }
        };
        let nd = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d")
            .map_err(|e| format!("Invalid --since date '{date_str}' (expected YYYY-MM-DD): {e}"))?;
        let dt = nd
            .and_hms_opt(0, 0, 0)
            .ok_or_else(|| format!("Invalid date time for {date_str}"))?;
        // Convert IST midnight to UTC epoch seconds (UTC+05:30 = 19800s)
        let ts = Utc.from_utc_datetime(&dt).timestamp() - 19800;
        Ok((date_str, ts))
    }

/// Choose the best sidebar search hit index for `--chat`, handling phone-number
/// queries whose sidebar rows display the contact's saved name (or spaced
/// `"+91 88258 79495"`), while filtering out `"is also in this group"` shared-group
/// rows when targeting a DM.
fn pick_sidebar_hit_index(
    hits: &[Value],
    search_term: &str,
    q_raw: &str,
    matched_name: Option<&str>,
    matched_is_group: Option<bool>,
) -> Option<usize> {
    let st_lc = search_term.to_lowercase();
    let q_lc = q_raw.to_lowercase();
    let q_digits = phone_key_from_str(q_raw);
    let mname_lc = matched_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let want_dm = matched_is_group == Some(false) || (matched_is_group.is_none() && q_digits.len() >= 8);

    let row_txt = |h: &Value| -> String {
        h.get("txt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let is_shared_group_subrow = |tl: &str| -> bool { tl.contains("is also in this group") };

    // 1. Direct text / contact-name / digit match (skipping shared-group subrows for DMs)
    if let Some(idx) = hits.iter().position(|h| {
        let t = row_txt(h);
        if t.is_empty() {
            return false;
        }
        let tl = t.to_lowercase();
        if want_dm && is_shared_group_subrow(&tl) {
            return false;
        }
        tl.contains(&st_lc)
            || tl.contains(&q_lc)
            || mname_lc.as_ref().is_some_and(|mn| tl.contains(mn))
            || (q_digits.len() >= 8 && phone_key_from_str(&tl).contains(&q_digits))
    }) {
        return Some(idx);
    }

    // 2. When searching by phone digits (e.g. unsaved contact whose sidebar shows
    // only pushname, or a saved contact whose name was not in IndexedDB), pick the
    // sole non-shared-group row returned by WhatsApp Web.
    if q_digits.len() >= 8 {
        let dm_cands: Vec<usize> = hits
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                let t = row_txt(h);
                !t.is_empty() && !is_shared_group_subrow(&t.to_lowercase())
            })
            .map(|(i, _)| i)
            .collect();
        if dm_cands.len() == 1 {
            return Some(dm_cands[0]);
        }
    }

    None
}

    pub fn audit_whatsapp_web(
        cdp_url: &str,
        janah_dir: &Path,
        since: Option<&str>,
        min_dm: i64,
        min_me_group: i64,
        limit: usize,
        chat_query: Option<&str>,
        scrolls: usize,
        download_patterns: &[String],
        download_dir: Option<&Path>,
    ) -> Result<WaWebReport, String> {
        let download_regexes = compile_download_patterns(download_patterns)?;
        if !download_regexes.is_empty()
            && chat_query.map(str::trim).filter(|s| !s.is_empty()).is_none()
        {
            return Err("--download-pattern requires --chat".to_string());
        }
        let (since_str, cutoff_ts) = resolve_web_since_cutoff(since)?;
        let janah_map = load_janah_phone_index(janah_dir)?;
        ensure_chrome_agent(cdp_url)?;

        let mut dl_guard = if !download_regexes.is_empty() {
            let dl_dir = download_dir
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(DEFAULT_WA_DOWNLOAD_DIR));
            Some(BrowserDownloadGuard::attach(cdp_url, &dl_dir)?)
        } else {
            None
        };

        let targets = list_targets(cdp_url)?;
        let mut cdp = if let Some(existing) = targets
            .into_iter()
            .find(|t| t.target_type == "page" && t.url.contains("web.whatsapp.com"))
        {
            match CdpSession::connect(&existing.web_socket_debugger_url).and_then(|mut s| {
                s.call_with_timeout("Runtime.enable", json!({}), 10)?;
                Ok(s)
            }) {
                Ok(s) => s,
                Err(_) => {
                    let _ = close_target(cdp_url, &existing.id);
                    std::thread::sleep(Duration::from_millis(500));
                    let fresh = open_target(cdp_url, "https://web.whatsapp.com/")?;
                    let mut s = CdpSession::connect(&fresh.web_socket_debugger_url)?;
                    s.call_with_timeout("Runtime.enable", json!({}), 20)?;
                    s
                }
            }
        } else {
            let fresh = open_target(cdp_url, "https://web.whatsapp.com/")?;
            let mut s = CdpSession::connect(&fresh.web_socket_debugger_url)?;
            s.call_with_timeout("Runtime.enable", json!({}), 20)?;
            s
        };
        let _ = cdp.call("Page.bringToFront", json!({}));
        std::thread::sleep(Duration::from_millis(300));

        // Wait up to 30s for #pane-side or QR screen
        let mut ready = false;
        for _ in 0..15 {
            let st = cdp.eval_js(
                r#"JSON.stringify({
                    has_pane: !!document.querySelector('#pane-side'),
                    has_qr: /Scan to log in/i.test(document.body ? document.body.innerText : '')
                })"#,
                false,
            )?;
            let parsed: Value = serde_json::from_str(st.as_str().unwrap_or("{}")).unwrap_or_default();
            if parsed.get("has_qr").and_then(|v| v.as_bool()) == Some(true) {
                return Err("WhatsApp Web in chrome-agent is not linked (showing QR screen). Run `~/.local/bin/chrome-agent --headed https://web.whatsapp.com/`, scan QR, then switch back to `--headless`.".to_string());
            }
            if parsed.get("has_pane").and_then(|v| v.as_bool()) == Some(true) {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        if !ready {
            return Err("Timed out waiting for WhatsApp Web #pane-side in chrome-agent".to_string());
        }

        let scan_js = format!(
            r#"(async () => {{
              const wid = localStorage.getItem("last-wid-md") || "";
              const cutoff = {cutoff_ts};
              return await new Promise((resolve, reject) => {{
                const req = indexedDB.open("model-storage");
                req.onerror = () => reject(String(req.error));
                req.onsuccess = () => {{
                  const db = req.result;
                  const tx = db.transaction(["chat", "contact", "message"], "readonly");
                  const contacts = new Map();
                  const putContact = (k, c) => {{
                    if (!k) return;
                    const prev = contacts.get(k);
                    if (!prev || (!prev.name && c.name)) contacts.set(k, c);
                  }};
                  const chatsById = new Map();
                  let chats = [];
                  let msgs = [];
                  tx.objectStore("contact").getAll().onsuccess = e => {{
                    for (const c of (e.target.result || [])) {{
                      putContact(c.id, c);
                      if (typeof c.id === "string" && c.id.endsWith("@s.whatsapp.net")) {{
                        putContact(c.id.replace("@s.whatsapp.net", "@c.us"), c);
                      }}
                      if (c.phoneNumber) putContact(c.phoneNumber, c);
                    }}
                  }};
                  tx.objectStore("chat").getAll().onsuccess = e => {{
                    chats = e.target.result || [];
                    for (const x of chats) {{
                      if (x.id) chatsById.set(x.id, x);
                      if (x.historyChatId && !chatsById.has(x.historyChatId)) chatsById.set(x.historyChatId, x);
                    }}
                  }};
                  tx.objectStore("message").getAll().onsuccess = e => {{ msgs = e.target.result || []; }};
                  tx.oncomplete = () => {{
                    const perChat = new Map();
                    for (const m of msgs) {{
                      if (!m.t || m.t < cutoff) continue;
                      const idStr = String(m.id || "");
                      const isMe = idStr.startsWith("true_");
                      const peer = isMe
                        ? (m.to && m.to._serialized ? m.to._serialized : String(m.to || ""))
                        : String(m.from || "");
                      if (!peer || peer === "status@broadcast" || peer.endsWith("@newsletter")) continue;
                      const cur = perChat.get(peer) || {{total: 0, me: 0, maxT: m.t}};
                      cur.total += 1;
                      if (isMe) cur.me += 1;
                      if (m.t > cur.maxT) cur.maxT = m.t;
                      perChat.set(peer, cur);
                    }}
                    const rows = [];
                    for (const [jid, st] of perChat.entries()) {{
                      const ch = chatsById.get(jid) || {{}};
                      const ct = contacts.get(jid) || {{}};
                      rows.push({{
                        jid,
                        is_group: jid.endsWith("@g.us"),
                        name: ch.name || ct.name || ct.pushname || "",
                        phone: ct.phoneNumber || "",
                        total_msgs: st.total,
                        me_msgs: st.me,
                        max_date: new Date((st.maxT + 19800) * 1000).toISOString().slice(0, 16).replace("T", " ")
                      }});
                    }}
                    rows.sort((a, b) => (b.me_msgs - a.me_msgs) || (b.total_msgs - a.total_msgs));
                    resolve(JSON.stringify({{
                      device_wid: wid.replace(/^"|"$/g, ""),
                      total_indexed_chats: chats.length,
                      total_indexed_msgs: msgs.length,
                      rows
                    }}));
                  }};
                }};
              }});
            }})()"#
        );
        let raw_val = cdp.eval_js_with_timeout(&scan_js, true, 45)?;
        let parsed: Value = serde_json::from_str(raw_val.as_str().unwrap_or("{}"))
            .map_err(|e| format!("Failed parsing WhatsApp Web IndexedDB JSON: {e}"))?;

        let device_wid = parsed
            .get("device_wid")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let total_indexed_chats = parsed
            .get("total_indexed_chats")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        let total_indexed_msgs = parsed
            .get("total_indexed_msgs")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;

        let mut active_dms = Vec::new();
        let mut missing_dm_janah = Vec::new();
        let mut active_groups = Vec::new();

        if let Some(arr) = parsed.get("rows").and_then(|v| v.as_array()) {
            for item in arr {
                let jid = item.get("jid").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let is_group = item.get("is_group").and_then(|v| v.as_bool()).unwrap_or(false);
                let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let mut phone = item.get("phone").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if phone.is_empty() && jid.ends_with("@c.us") {
                    phone = jid.clone();
                }
                let total_msgs = item.get("total_msgs").and_then(|v| v.as_i64()).unwrap_or(0);
                let me_msgs = item.get("me_msgs").and_then(|v| v.as_i64()).unwrap_or(0);
                let max_date = item.get("max_date").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let phone_key = if is_group {
                    String::new()
                } else {
                    phone_key_from_str(phone.split('@').next().unwrap_or(&phone))
                };
                let janah = if !is_group && !phone_key.is_empty() {
                    janah_map.get(&phone_key).cloned()
                } else {
                    None
                };
                let row = WaWebChatRow {
                    jid,
                    is_group,
                    name,
                    phone,
                    phone_key,
                    total_msgs,
                    me_msgs,
                    max_date,
                    janah: janah.clone(),
                };
                if is_group {
                    if me_msgs >= min_me_group && active_groups.len() < limit {
                        active_groups.push(row);
                    }
                } else if total_msgs >= min_dm {
                    if janah.is_none() {
                        missing_dm_janah.push(row.clone());
                    }
                    if active_dms.len() < limit {
                        active_dms.push(row);
                    }
                }
            }
        }

        let mut opened_chat_header = None;
        let mut opened_messages: Vec<WaWebMessage> = Vec::new();
        if let Some(q_raw) = chat_query.map(str::trim).filter(|s| !s.is_empty()) {
            let q_lc = q_raw.to_lowercase();
            let q_digits = phone_key_from_str(q_raw);
            let matched_row = active_dms
                .iter()
                .chain(active_groups.iter())
                .find(|r| {
                    r.jid.to_lowercase().contains(&q_lc)
                        || r.name.to_lowercase().contains(&q_lc)
                        || (!q_digits.is_empty()
                            && q_digits.len() >= 8
                            && (r.phone_key == q_digits || r.phone.contains(&q_digits)))
                });
            let matched_name = matched_row.and_then(|r| {
                let n = r.name.trim();
                if n.is_empty() { None } else { Some(n.to_string()) }
            });
            let matched_is_group = matched_row.map(|r| r.is_group);
            let search_term = matched_row
                .map(|r| {
                    if !r.is_group
                        && r.phone_key.len() >= 8
                        && (q_digits.len() >= 8 || q_raw.contains('@'))
                    {
                        // Phone queries avoid namesake collisions in the sidebar search.
                        r.phone_key.clone()
                    } else if !q_raw.contains('@') && q_digits.len() < 8 {
                        q_raw.to_string()
                    } else if !r.name.is_empty() {
                        r.name
                            .split_whitespace()
                            .find(|w| w.is_ascii() && w.len() >= 3)
                            .unwrap_or_else(|| r.name.split_whitespace().next().unwrap_or(q_raw))
                            .to_string()
                    } else if !r.phone_key.is_empty() {
                        r.phone_key.clone()
                    } else {
                        q_raw.to_string()
                    }
                })
                .unwrap_or_else(|| q_raw.to_string());

            // Ensure the Chats navigation tab is active (e.g. if Status/Calls/Channels drawer is covering #pane-side).
            if let Ok(cval) = cdp.eval_js(
                r#"(() => {
                  const btn = document.querySelector('header button[aria-label="Chats"], nav button[aria-label="Chats"], button[aria-label="Chats"]');
                  if (!btn) return "";
                  if (btn.getAttribute('aria-pressed') === 'true') return "";
                  const rc = btn.getBoundingClientRect();
                  if (rc.width === 0 || rc.height === 0) return "";
                  return JSON.stringify({x: rc.left + rc.width/2, y: rc.top + rc.height/2});
                })()"#,
                false,
            ) {
                if let Ok(pt) = serde_json::from_str::<Value>(cval.as_str().unwrap_or("{}")) {
                    if let (Some(cx), Some(cy)) = (pt.get("x").and_then(|v| v.as_f64()), pt.get("y").and_then(|v| v.as_f64())) {
                        cdp.click_xy(cx, cy)?;
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
            }

            let clear_wa_search = |cdp: &mut CdpSession| -> Result<(), String> {
                if let Ok(bval) = cdp.eval_js(
                    r#"(() => {
                      const btns = Array.from(document.querySelectorAll('#side button'));
                      const b = btns.find(x => /cancel|clear|back|end/i.test(x.getAttribute('aria-label') || ''));
                      if (!b) return "";
                      const rc = b.getBoundingClientRect();
                      return JSON.stringify({x: rc.left + rc.width/2, y: rc.top + rc.height/2});
                    })()"#,
                    false,
                ) {
                    if let Ok(btn) = serde_json::from_str::<Value>(bval.as_str().unwrap_or("{}")) {
                        if let (Some(bx), Some(by)) = (btn.get("x").and_then(|v| v.as_f64()), btn.get("y").and_then(|v| v.as_f64())) {
                            for ev in ["mousePressed", "mouseReleased"] {
                                let _ = cdp.call("Input.dispatchMouseEvent", json!({"type": ev, "x": bx, "y": by, "button": "left", "clickCount": 1}));
                            }
                            std::thread::sleep(Duration::from_millis(600));
                        }
                    }
                }
                let _ = cdp.eval_js(
                    r#"(() => { const i = document.querySelector('#side input[role="textbox"], #side [contenteditable="true"], #side input'); if (i) { i.focus(); if (i.select) i.select(); document.execCommand('selectAll', false, null); } })()"#,
                    false,
                );
                let _ = cdp.call("Input.dispatchKeyEvent", json!({"type": "keyDown", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8}));
                let _ = cdp.call("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8}));
                std::thread::sleep(Duration::from_millis(300));
                Ok(())
            };

            clear_wa_search(&mut cdp)?;

            // Focus sidebar search box
            let sb_val = cdp.eval_js(
                r#"(() => {
                  const b = document.querySelector('#side input[role="textbox"], #side [contenteditable="true"], #side input');
                  if (!b) return "";
                  const rc = b.getBoundingClientRect();
                  return JSON.stringify({x: rc.left + rc.width/2, y: rc.top + rc.height/2});
                })()"#,
                false,
            )?;
            let sb: Value = serde_json::from_str(sb_val.as_str().unwrap_or("{}")).unwrap_or_default();
            let (Some(sx), Some(sy)) = (sb.get("x").and_then(|v| v.as_f64()), sb.get("y").and_then(|v| v.as_f64())) else {
                return Err("Could not locate WhatsApp Web sidebar search box".to_string());
            };
            for (ev, cnt) in [("mousePressed", 1), ("mouseReleased", 1)] {
                cdp.call("Input.dispatchMouseEvent", json!({"type": ev, "x": sx, "y": sy, "button": "left", "clickCount": cnt}))?;
            }
            std::thread::sleep(Duration::from_millis(250));
            cdp.call("Input.insertText", json!({"text": search_term}))?;
            std::thread::sleep(Duration::from_secs(2));

            let rows_val = cdp.eval_js(
                r#"(() => {
                  const rows = Array.from(document.querySelectorAll('#pane-side [role="row"]')).map(el => {
                    const rc = el.getBoundingClientRect();
                    return {
                      y: rc.top,
                      h: rc.height,
                      x: rc.left + rc.width/2,
                      cy: rc.top + rc.height/2,
                      txt: (el.innerText || "").trim(),
                      hasCell: !!el.querySelector('[role="gridcell"]')
                    };
                  }).filter(r => r.h >= 52 && r.hasCell && !/^(Chats|Contacts|Groups in common|Messages)$/i.test(r.txt))
                    .sort((a, b) => a.y - b.y);
                  return JSON.stringify(rows.slice(0, 10));
                })()"#,
                false,
            )?;
            let hits: Vec<Value> = serde_json::from_str(rows_val.as_str().unwrap_or("[]")).unwrap_or_default();
            let picked = pick_sidebar_hit_index(
                &hits,
                &search_term,
                q_raw,
                matched_name.as_deref(),
                matched_is_group,
            )
            .and_then(|i| hits.get(i));
            if let Some(first) = picked {
                let rx = first.get("x").and_then(|v| v.as_f64()).unwrap_or(200.0);
                let ry = first.get("cy").and_then(|v| v.as_f64()).unwrap_or(240.0);
                for ev in ["mousePressed", "mouseReleased"] {
                    cdp.call("Input.dispatchMouseEvent", json!({"type": ev, "x": rx, "y": ry, "button": "left", "clickCount": 1}))?;
                }
                std::thread::sleep(Duration::from_millis(2500));
                // Ensure chat starts at the latest messages before scrolling upward.
                for _ in 0..3 {
                    let _ = cdp.eval_js(
                        r#"(() => {
                          const main = document.querySelector('#main');
                          if (!main) return 0;
                          const downBtn = main.querySelector('[aria-label*="Scroll to bottom" i], [data-icon="down"]');
                          if (downBtn) downBtn.click();
                          const s = Array.from(main.querySelectorAll('div'))
                            .filter(d => d.scrollHeight > d.clientHeight + 50 && ['auto', 'scroll'].includes(getComputedStyle(d).overflowY))
                            .sort((a, b) => b.scrollHeight - a.scrollHeight)[0];
                          if (s) s.scrollTop = s.scrollHeight;
                          return 1;
                        })()"#,
                        false,
                    );
                    std::thread::sleep(Duration::from_millis(450));
                }
                let mut msg_idx_by_key: HashMap<String, usize> = HashMap::new();
                let mut clicked_downloads: HashSet<String> = HashSet::new();
                let mut zero_top_streak: usize = 0;
                for step in 0..=scrolls {
                    let _ = cdp.eval_js(
                        r#"(() => {
                          const main = document.querySelector('#main');
                          if (!main) return 0;
                          const btns = Array.from(main.querySelectorAll('[role="button"], span'))
                            .filter(e => (e.innerText || '').trim() === 'Read more');
                          btns.forEach(e => e.click());
                          return btns.length;
                        })()"#,
                        false,
                    );
                    std::thread::sleep(Duration::from_millis(350));
                    let chat_val = cdp.eval_js(
                        r#"(() => {
                          const main = document.querySelector('#main');
                          if (!main) return "{}";
                          const hdr = main.querySelector('header') ? main.querySelector('header').innerText.replace(/\n+/g, ' | ') : '';
                          const msgs = Array.from(main.querySelectorAll('[data-id]'))
                            .map(el => {
                              const did = el.getAttribute('data-id') || '';
                              const preEl = el.querySelector('[data-pre-plain-text]');
                              let meta = '';
                              let quoted = '';
                              let text = '';
                              if (preEl) {
                                meta = preEl.getAttribute('data-pre-plain-text') || '';
                                const qEl = preEl.querySelector('[aria-label="Quoted message"], [data-testid="quoted-message"], .quoted-mention');
                                if (qEl) {
                                  let qBlock = qEl;
                                  while (qBlock && qBlock.parentElement && qBlock.parentElement !== preEl) {
                                    qBlock = qBlock.parentElement;
                                  }
                                  if (qBlock && qBlock.parentElement === preEl && preEl.children.length > 1) {
                                    quoted = (qBlock.innerText || '').trim().replace(/\n+/g, ' | ');
                                    text = Array.from(preEl.children)
                                      .filter(c => c !== qBlock)
                                      .map(c => (c.innerText || '').trim())
                                      .filter(Boolean)
                                      .join('\n');
                                  }
                                }
                                if (!text) {
                                  text = (preEl.innerText || '').trim();
                                }
                              }
                              const cardText = (el.innerText || '').trim();
                              const dlBtn = el.querySelector('button[title^="Download "], [role="button"][title^="Download "], [title^="Download "], [data-icon*="download" i]');
                              const dlTitle = dlBtn ? (dlBtn.getAttribute('title') || dlBtn.getAttribute('aria-label') || 'Download') : '';
                              if (!text || (dlBtn && !quoted && cardText.length > text.length)) {
                                text = cardText;
                              }
                              return { did, meta, quoted, text, dlTitle, hasDlBtn: !!dlBtn };
                            })
                            .filter(m => m.did.length > 0 && (m.text.length > 0 || m.dlTitle.length > 0));
                          const scrollers = Array.from(main.querySelectorAll('div'))
                            .filter(d => d.scrollHeight > d.clientHeight + 50 && ['auto', 'scroll'].includes(getComputedStyle(d).overflowY))
                            .sort((a, b) => b.scrollHeight - a.scrollHeight);
                          const st = scrollers[0] ? scrollers[0].scrollTop : -1;
                          return JSON.stringify({header: hdr, msgs, st});
                        })()"#,
                        false,
                    )?;
                    let chat_obj: Value = serde_json::from_str(chat_val.as_str().unwrap_or("{}")).unwrap_or_default();
                    if opened_chat_header.is_none() {
                        opened_chat_header = chat_obj.get("header").and_then(|v| v.as_str()).map(|s| s.to_string());
                    }
                    if let Some(marr) = chat_obj.get("msgs").and_then(|v| v.as_array()) {
                        for m in marr {
                            let did = m.get("did").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let meta = m.get("meta").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let quoted = m.get("quoted").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
                            let text = m.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let dl_title = m.get("dlTitle").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
                            let has_dl_btn = m.get("hasDlBtn").and_then(|v| v.as_bool()).unwrap_or(false);

                            let key = if !did.is_empty() {
                                did.clone()
                            } else {
                                format!("{meta}{}", text.chars().take(100).collect::<String>())
                            };
                            if let Some(&idx) = msg_idx_by_key.get(&key) {
                                if text.len() > opened_messages[idx].text.len() {
                                    opened_messages[idx].text = text.clone();
                                }
                                if opened_messages[idx].attachment_title.is_none() && dl_title.is_some() {
                                    opened_messages[idx].attachment_title = dl_title.clone();
                                }
                            } else {
                                msg_idx_by_key.insert(key.clone(), opened_messages.len());
                                opened_messages.push(WaWebMessage {
                                    meta,
                                    quoted,
                                    text: text.clone(),
                                    data_id: if did.is_empty() { None } else { Some(did.clone()) },
                                    attachment_title: dl_title.clone(),
                                });
                            }

                            if has_dl_btn && !download_regexes.is_empty() {
                                let title_str = dl_title.as_deref().unwrap_or("");
                                let matched = download_regexes
                                    .iter()
                                    .any(|re| re.is_match(title_str) || re.is_match(&text));
                                let dl_key = if !did.is_empty() {
                                    did.clone()
                                } else {
                                    format!("{title_str}:{text}")
                                };
                                if matched && !clicked_downloads.contains(&dl_key) {
                                    let did_json = serde_json::to_string(&did).unwrap_or_else(|_| "\"\"".to_string());
                                    let coord_js = format!(
                                        r#"((targetDid) => {{
                                          const main = document.querySelector('#main');
                                          if (!main) return "";
                                          const el = Array.from(main.querySelectorAll('[data-id]')).find(e => (e.getAttribute('data-id') || '') === targetDid);
                                          if (!el) return "";
                                          const dlBtn = el.querySelector('button[title^="Download "], [role="button"][title^="Download "], [title^="Download "], [data-icon*="download" i]');
                                          if (!dlBtn) return "";
                                          dlBtn.scrollIntoView({{block: 'center'}});
                                          const rc = dlBtn.getBoundingClientRect();
                                          return JSON.stringify({{x: rc.left + rc.width/2, y: rc.top + rc.height/2}});
                                        }})({did_json})"#
                                    );
                                    if let Ok(cval) = cdp.eval_js(&coord_js, false) {
                                        if let Ok(cobj) = serde_json::from_str::<Value>(cval.as_str().unwrap_or("{}")) {
                                            if let (Some(dx), Some(dy)) = (cobj.get("x").and_then(|v| v.as_f64()), cobj.get("y").and_then(|v| v.as_f64())) {
                                                std::thread::sleep(Duration::from_millis(120));
                                                cdp.click_xy(dx, dy)?;
                                                clicked_downloads.insert(dl_key);
                                                if let Some(ref mut guard) = dl_guard {
                                                    guard.drain_events(Duration::from_secs(4))?;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    let st = chat_obj.get("st").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if st <= 0.0 && step > 0 {
                        zero_top_streak += 1;
                    } else {
                        zero_top_streak = 0;
                    }
                    if step == scrolls || zero_top_streak >= 3 {
                        break;
                    }
                    // Scroll up AFTER clicking any matched attachments in the current viewport
                    // so WhatsApp Web's virtualized list does not unmount them first.
                    let _ = cdp.eval_js(
                        r#"(() => {
                          const main = document.querySelector('#main');
                          if (!main) return -1;
                          const s = Array.from(main.querySelectorAll('div'))
                            .filter(d => d.scrollHeight > d.clientHeight + 50 && ['auto', 'scroll'].includes(getComputedStyle(d).overflowY))
                            .sort((a, b) => b.scrollHeight - a.scrollHeight)[0];
                          if (!s) return -1;
                          const delta = Math.max(500, Math.floor(s.clientHeight * 0.85));
                          s.scrollTop = Math.max(0, s.scrollTop - delta);
                          return s.scrollTop;
                        })()"#,
                        false,
                    );
                    if st <= 0.0 {
                        std::thread::sleep(Duration::from_millis(1500));
                    } else {
                        std::thread::sleep(Duration::from_millis(800));
                    }
                }
                if let Some(ref mut guard) = dl_guard {
                    let wait_begin = std::time::Instant::now();
                    while guard.active_count() == 0
                        && guard.completed().len() < clicked_downloads.len()
                        && wait_begin.elapsed() < Duration::from_secs(8)
                    {
                        guard.drain_events(Duration::from_millis(500))?;
                    }
                    if guard.active_count() > 0 {
                        guard.wait_for_active(Duration::from_secs(60))?;
                    } else {
                        guard.drain_events(Duration::from_millis(800))?;
                    }
                }
                if opened_chat_header.is_none() && opened_messages.is_empty() {
                    let _ = clear_wa_search(&mut cdp);
                    return Err(format!("Clicked WhatsApp chat '{q_raw}' but #main panel did not open"));
                }
            } else {
                let _ = clear_wa_search(&mut cdp);
                return Err(format!("Could not find WhatsApp chat matching '{q_raw}' (search='{search_term}') in sidebar results"));
            }
            let _ = clear_wa_search(&mut cdp);
            let _ = cdp.call("Input.dispatchKeyEvent", json!({"type": "keyDown", "key": "Escape"}));
            let _ = cdp.call("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": "Escape"}));
        }

        let downloaded_files = dl_guard
            .map(|g| g.completed().to_vec())
            .unwrap_or_default();

        Ok(WaWebReport {
            cdp_url: cdp_url.to_string(),
            since: since_str,
            device_wid,
            total_indexed_chats,
            total_indexed_msgs,
            active_dms,
            missing_dm_janah,
            active_groups,
            opened_chat_header,
            opened_messages,
            downloaded_files,
        })
}

#[derive(Debug, Clone, Serialize)]
pub struct WaStatusPostReport {
    pub cdp_url: String,
    pub dry_run: bool,
    pub posted: bool,
    /// e.g. "Today at 19:44" once WhatsApp clears the "Sending..." state; "" in dry-run.
    pub status_time_label: String,
    pub text_chars: usize,
}

fn validate_wa_status_text(text: &str) -> Result<String, String> {
    let t = text
        .trim_end_matches(|c| c == '\n' || c == '\r')
        .to_string();
    if t.trim().is_empty() {
        return Err("Status text is empty".to_string());
    }
    Ok(t)
}

fn wa_first_line_needle(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    first.chars().take(16).collect()
}

/// Connect to the existing WhatsApp Web tab (or open a fresh one), reviving a
/// hung renderer tab via `Page.reload` sent *without* a prior `Page.enable`
/// (on a blocked main thread `Page.enable`/`Runtime.evaluate` queue behind it,
/// while `Page.reload` is still acked by the browser process).
fn connect_whatsapp_web_tab(cdp_url: &str) -> Result<CdpSession, String> {
    let targets = list_targets(cdp_url)?;
    let existing = targets
        .into_iter()
        .find(|t| t.target_type == "page" && t.url.contains("web.whatsapp.com"));
    if let Some(existing) = existing {
        if let Ok(mut s) = CdpSession::connect(&existing.web_socket_debugger_url) {
            if s.eval_js_with_timeout("document.readyState", false, 10)
                .is_ok()
            {
                return Ok(s);
            }
            let _ = s.call_with_timeout("Page.reload", json!({}), 10);
            drop(s);
            std::thread::sleep(Duration::from_secs(8));
            if let Ok(mut s2) = CdpSession::connect(&existing.web_socket_debugger_url) {
                if s2.eval_js_with_timeout("document.readyState", false, 15)
                    .is_ok()
                {
                    return Ok(s2);
                }
            }
            let _ = close_target(cdp_url, &existing.id);
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    let fresh = open_target(cdp_url, "https://web.whatsapp.com/")?;
    CdpSession::connect(&fresh.web_socket_debugger_url)
}

fn wait_whatsapp_web_ready(cdp: &mut CdpSession) -> Result<(), String> {
    for _ in 0..15 {
        if let Ok(st) = cdp.eval_js(
            r#"JSON.stringify({
                has_pane: !!document.querySelector('#pane-side'),
                has_qr: /Scan to log in/i.test(document.body ? document.body.innerText : '')
            })"#,
            false,
        ) {
            let parsed: Value =
                serde_json::from_str(st.as_str().unwrap_or("{}")).unwrap_or_default();
            if parsed.get("has_qr").and_then(|v| v.as_bool()) == Some(true) {
                return Err("WhatsApp Web in chrome-agent is not linked (showing QR screen). Run `~/.local/bin/chrome-agent --headed https://web.whatsapp.com/`, scan QR, then switch back to `--headless`.".to_string());
            }
            if parsed.get("has_pane").and_then(|v| v.as_bool()) == Some(true) {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err("Timed out waiting for WhatsApp Web #pane-side in chrome-agent".to_string())
}

const WA_STATUS_NAV_RECT_JS: &str = r#"(() => {
  const b = document.querySelector('button[aria-label="Status"]');
  if (!b) return "";
  const r = b.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return "";
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

/// The ⊕ "Add status" button in the Status panel header. (Clicking the
/// "My status" row itself does not reliably open the chooser once a status
/// is active, so the ⊕ button is the entry point.)
const WA_ADD_STATUS_RECT_JS: &str = r#"(() => {
  const b = document.querySelector('button[aria-label="Add status"]');
  if (!b) return "";
  const r = b.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return "";
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

/// Chooser menuitem shown after clicking "My status" ("Photos & videos" / "Text").
const WA_STATUS_TEXT_OPTION_RECT_JS: &str = r#"(() => {
  const items = Array.from(document.querySelectorAll('button[aria-label="Text"], [role="menuitem"][aria-label="Text"], button, [role="menuitem"]'))
    .filter(e => (e.getAttribute('aria-label') || '') === 'Text' || (e.innerText || '').trim() === 'Text');
  const el = items.find(e => e.getBoundingClientRect().width > 0) || items[0];
  if (!el) return "";
  el.scrollIntoView({block: 'center'});
  const r = el.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return "";
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

const WA_STATUS_EDITOR_RECT_JS: &str = r#"(() => {
  const e = document.querySelector('[data-testid="rich-text-input-body"][contenteditable="true"], [data-testid="rich-text-input-body"]');
  if (!e) return "";
  e.scrollIntoView({block: 'center'});
  e.focus();
  const r = e.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return "";
  return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
})()"#;

const WA_STATUS_EDITOR_VALUE_JS: &str = r#"(() => {
  const e = document.querySelector('[data-testid="rich-text-input-body"]');
  return e ? (e.innerText || '') : '';
})()"#;

const WA_STATUS_EDITOR_SELECT_ALL_JS: &str = r#"(() => {
  const e = document.querySelector('[data-testid="rich-text-input-body"]');
  if (!e) return false;
  e.focus();
  document.execCommand('selectAll', false, null);
  return true;
})()"#;

const WA_STATUS_SEND_CANDS_JS: &str = r#"JSON.stringify(Array.from(document.querySelectorAll('button, [role="button"]')).filter(b => {
  const r = b.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && !b.disabled && b.getAttribute('aria-disabled') !== 'true'
    && ((b.getAttribute('aria-label') || '') === 'Send' || (b.innerText || '').trim() === 'Send');
}).map(b => { const r = b.getBoundingClientRect(); return {x: r.left + r.width / 2, y: r.top + r.height / 2}; }))"#;

/// Open Status -> Add status (⊕) -> Text and return the editor center point.
/// Idempotent: an already-open (e.g. leftover empty) editor is reused as-is.
fn open_wa_text_status_editor(cdp: &mut CdpSession) -> Result<(f64, f64), String> {
    if let Some(rect) = eval_rect_center(cdp, WA_STATUS_EDITOR_RECT_JS)? {
        return Ok(rect);
    }
    let nav = eval_rect_center(cdp, WA_STATUS_NAV_RECT_JS)?.ok_or_else(|| {
        "WhatsApp Status nav button (aria-label=Status) not found".to_string()
    })?;
    cdp.click_xy(nav.0, nav.1)?;
    std::thread::sleep(Duration::from_secs(3));
    // Clicking ⊕ toggles the chooser menu, so only click it when the "Text"
    // option is not already showing; then poll (menu render is async).
    let mut text_opt = eval_rect_center(cdp, WA_STATUS_TEXT_OPTION_RECT_JS)?;
    if text_opt.is_none() {
        let add_btn = eval_rect_center(cdp, WA_ADD_STATUS_RECT_JS)?.ok_or_else(|| {
            "WhatsApp 'Add status' (⊕) button not found in Status panel".to_string()
        })?;
        cdp.click_xy(add_btn.0, add_btn.1)?;
        for _ in 0..6 {
            std::thread::sleep(Duration::from_secs(2));
            text_opt = eval_rect_center(cdp, WA_STATUS_TEXT_OPTION_RECT_JS)?;
            if text_opt.is_some() {
                break;
            }
        }
    }
    let text_opt = text_opt.ok_or_else(|| {
        "WhatsApp status chooser 'Text' option not found after clicking Add status".to_string()
    })?;
    cdp.click_xy(text_opt.0, text_opt.1)?;
    std::thread::sleep(Duration::from_secs(3));
    eval_rect_center(cdp, WA_STATUS_EDITOR_RECT_JS)?.ok_or_else(|| {
        "WhatsApp text-status editor (rich-text-input-body) not found".to_string()
    })
}

/// Best-effort close of an (empty) text-status editor via its ✕ button at
/// the top-left. Escape does not reliably close the editor in WhatsApp Web.
fn close_wa_status_editor(cdp: &mut CdpSession) {
    let rect_js = r#"(() => {
      const btns = Array.from(document.querySelectorAll('button'));
      const b = btns.find(x => {
        const r = x.getBoundingClientRect();
        const label = (((x.getAttribute('aria-label') || '') + ' ' + (x.title || '') + ' ' + (x.innerText || '')).trim());
        return r.width > 0 && r.left < 120 && r.top < 120 && (/close/i.test(label) || label === '×' || label === '✕');
      });
      if (!b) return "";
      const r = b.getBoundingClientRect();
      return JSON.stringify({x: r.left + r.width / 2, y: r.top + r.height / 2});
    })()"#;
    if let Ok(Some((x, y))) = eval_rect_center(cdp, rect_js) {
        let _ = cdp.click_xy(x, y);
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Post `text` as a WhatsApp text Status via WhatsApp Web in chrome-agent.
/// Reuses the already-linked tab (left open afterwards, like `audit_whatsapp_web`);
/// revives a hung renderer tab via `Page.reload` when needed. Verifies the
/// inserted text round-trips and that exactly one Send button is present
/// before sending, then polls until "Sending..." clears. With `dry_run` it
/// only verifies the tab/session and that the Status text editor opens
/// (nothing is typed or sent).
pub fn post_whatsapp_status(
    cdp_url: &str,
    text: &str,
    dry_run: bool,
) -> Result<WaStatusPostReport, String> {
    let text = validate_wa_status_text(text)?;
    let text_chars = text.chars().count();
    let needle = wa_first_line_needle(&text);
    ensure_chrome_agent(cdp_url)?;
    let mut cdp = connect_whatsapp_web_tab(cdp_url)?;
    wait_whatsapp_web_ready(&mut cdp)?;

    let editor = open_wa_text_status_editor(&mut cdp)?;
    if dry_run {
        close_wa_status_editor(&mut cdp);
        return Ok(WaStatusPostReport {
            cdp_url: cdp_url.to_string(),
            dry_run: true,
            posted: false,
            status_time_label: String::new(),
            text_chars,
        });
    }

    cdp.click_xy(editor.0, editor.1)?;
    cdp.insert_text(&text)?;
    std::thread::sleep(Duration::from_millis(1500));
    let readback = |cdp: &mut CdpSession| -> Result<String, String> {
        let v = cdp.eval_js(WA_STATUS_EDITOR_VALUE_JS, false)?;
        Ok(v.as_str().unwrap_or("").to_string())
    };
    let mut val = readback(&mut cdp)?;
    if !texts_match_after_normalize(&val, &text) {
        let _ = cdp.eval_js(WA_STATUS_EDITOR_SELECT_ALL_JS, false);
        cdp.insert_text(&text)?;
        std::thread::sleep(Duration::from_millis(1500));
        val = readback(&mut cdp)?;
    }
    if !texts_match_after_normalize(&val, &text) {
        return Err(format!(
            "WhatsApp Status text mismatch after insert (got {} chars, want {text_chars}); not sending",
            val.chars().count()
        ));
    }

    let sends_val = cdp.eval_js(WA_STATUS_SEND_CANDS_JS, false)?;
    let sends: Vec<Value> =
        serde_json::from_str(sends_val.as_str().unwrap_or("[]")).unwrap_or_default();
    if sends.len() != 1 {
        return Err(format!(
            "Expected exactly 1 visible enabled WhatsApp Send button, found {}; not sending",
            sends.len()
        ));
    }
    let sx = sends[0].get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let sy = sends[0].get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
    cdp.click_xy(sx, sy)?;
    std::thread::sleep(Duration::from_secs(5));

    // Poll until "Sending..." clears and My status shows the posted text + time.
    let needle_js = serde_json::to_string(&needle).unwrap_or_else(|_| "\"\"".to_string());
    let verify_js = format!(
        r#"(() => {{
          const t = document.body ? document.body.innerText : '';
          const idx = t.indexOf('My status');
          const seg = idx >= 0 ? t.slice(Math.max(0, idx - 200), idx + 220) : '';
          const m = seg.match(/My status\s*\n([^\n]*)/);
          const needle = {needle_js};
          return JSON.stringify({{
            label: m ? m[1].trim() : '',
            sending: t.includes('Sending'),
            contains: needle === '' || t.includes(needle)
          }});
        }})()"#
    );
    let mut last_label = String::new();
    let mut contains_text = false;
    for _ in 0..15 {
        if let Ok(v) = cdp.eval_js(&verify_js, false) {
            let obj: Value =
                serde_json::from_str(v.as_str().unwrap_or("{}")).unwrap_or_default();
            last_label = obj
                .get("label")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            contains_text = obj
                .get("contains")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let sending = obj.get("sending").and_then(|x| x.as_bool()).unwrap_or(false);
            if contains_text && !sending {
                return Ok(WaStatusPostReport {
                    cdp_url: cdp_url.to_string(),
                    dry_run: false,
                    posted: true,
                    status_time_label: last_label,
                    text_chars,
                });
            }
        }
        std::thread::sleep(Duration::from_secs(10));
    }
    if contains_text {
        Err(format!(
            "WhatsApp Status was submitted but still shows 'Sending...' after ~150s (last label: '{last_label}'); check WhatsApp Web manually before reposting"
        ))
    } else {
        Err("WhatsApp Status editor closed but the posted text was not found in the Status panel; check WhatsApp Web manually before reposting".to_string())
    }
}

pub fn format_wa_status_post_report(r: &WaStatusPostReport) -> String {
    let mut out = format!(
        "WhatsApp Status via {} | dry_run={} posted={} chars={}",
        r.cdp_url, r.dry_run, r.posted, r.text_chars
    );
    if r.posted && !r.status_time_label.is_empty() {
        out.push_str(&format!(" | status_time={}", r.status_time_label));
    }
    out.push('\n');
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct WaSendReport {
    pub cdp_url: String,
    pub chat_query: String,
    pub chat_header: String,
    pub dry_run: bool,
    pub sent_text: bool,
    pub text_chars: usize,
    pub text_preview: String,
    pub sent_attachments: Vec<String>,
}

/// Normalize line endings and convert leading `- ` / `* ` Markdown list
/// prefixes into `• ` so WhatsApp Web's Lexical editor does not turn the
/// first item into a `<ul>` and double subsequent bullets as `• - ...`.
pub fn prepare_wa_dm_text(text: &str) -> String {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    for line in norm.split('\n') {
        let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
        let (indent, rest) = line.split_at(indent_len);
        if let Some(after) = rest.strip_prefix("- ").or_else(|| rest.strip_prefix("* ")) {
            out.push(format!("{indent}• {after}"));
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

pub fn build_wa_send_text(
    body: Option<&str>,
    body_file: Option<&Path>,
    llm_name: Option<&str>,
    prompt: Option<&str>,
    has_attachments: bool,
) -> Result<Option<String>, String> {
    if body.is_some() && body_file.is_some() {
        return Err("Pass either --body or --body-file, not both".to_string());
    }
    let llm_opt = llm_name.map(str::trim).filter(|s| !s.is_empty());
    let prompt_opt = prompt.map(str::trim).filter(|s| !s.is_empty());
    if llm_opt.is_some() != prompt_opt.is_some() {
        return Err("Provide both --llm-name and --prompt, or omit both".to_string());
    }

    let raw = if let Some(b) = body {
        Some(b.to_string())
    } else if let Some(p) = body_file {
        Some(
            fs::read_to_string(p)
                .map_err(|e| format!("Failed reading --body-file {}: {e}", p.display()))?,
        )
    } else {
        None
    };

    let trimmed = raw
        .map(|s| {
            s.trim_end_matches(|c| c == '\n' || c == '\r')
                .to_string()
        })
        .filter(|s| !s.trim().is_empty());

    match trimmed {
        Some(msg) => {
            let with_attr = if let (Some(llm), Some(pr)) = (llm_opt, prompt_opt) {
                format!("Sent by {llm} on behest of vishvAsa's prompt - {{{pr}}}\n\n{msg}")
            } else {
                msg
            };
            Ok(Some(prepare_wa_dm_text(&with_attr)))
        }
        None => {
            if has_attachments {
                Ok(None)
            } else {
                Err("Nothing to send: provide --body, --body-file, or --attach".to_string())
            }
        }
    }
}

fn validate_wa_attachments(attachments: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut resolved = Vec::with_capacity(attachments.len());
    for p in attachments {
        if !p.is_file() {
            return Err(format!("Attachment is not an existing file: {}", p.display()));
        }
        let abs = fs::canonicalize(p)
            .map_err(|e| format!("Failed resolving attachment {}: {e}", p.display()))?;
        resolved.push(abs);
    }
    Ok(resolved)
}

fn header_matches_chat_query(
    header: &str,
    q_raw: &str,
    matched_name: Option<&str>,
    matched_pushname: Option<&str>,
) -> bool {
    let hl = header.trim().to_lowercase();
    if hl.is_empty() {
        return false;
    }
    let ql = q_raw.trim().to_lowercase();
    if !ql.is_empty() && hl.contains(&ql) {
        return true;
    }
    let q_digits = phone_key_from_str(q_raw);
    if q_digits.len() >= 8 && phone_key_from_str(&hl).contains(&q_digits) {
        return true;
    }
    if let Some(mn) = matched_name.map(str::trim).filter(|s| !s.is_empty()) {
        if hl.contains(&mn.to_lowercase()) {
            return true;
        }
    }
    if let Some(mp) = matched_pushname.map(str::trim).filter(|s| !s.is_empty()) {
        if hl.contains(&mp.to_lowercase()) {
            return true;
        }
    }
    // Unsaved phone contact whose WhatsApp header displays a pushname not cached in IndexedDB.
    q_digits.len() >= 8 && matched_name.is_none() && matched_pushname.is_none()
}

fn clear_wa_sidebar_search(cdp: &mut CdpSession) -> Result<(), String> {
    if let Ok(bval) = cdp.eval_js(
        r#"(() => {
          const btns = Array.from(document.querySelectorAll('#side button'));
          const b = btns.find(x => /cancel|clear|back|end/i.test(x.getAttribute('aria-label') || ''));
          if (!b) return "";
          const rc = b.getBoundingClientRect();
          if (rc.width === 0 || rc.height === 0) return "";
          return JSON.stringify({x: rc.left + rc.width/2, y: rc.top + rc.height/2});
        })()"#,
        false,
    ) {
        if let Ok(btn) = serde_json::from_str::<Value>(bval.as_str().unwrap_or("{}")) {
            if let (Some(bx), Some(by)) = (
                btn.get("x").and_then(|v| v.as_f64()),
                btn.get("y").and_then(|v| v.as_f64()),
            ) {
                cdp.click_xy(bx, by)?;
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
    let _ = cdp.eval_js(
        r#"(() => { const i = document.querySelector('#side input[role="textbox"], #side [contenteditable="true"], #side input'); if (i) { i.focus(); if (i.select) i.select(); document.execCommand('selectAll', false, null); } })()"#,
        false,
    );
    let _ = cdp.call(
        "Input.dispatchKeyEvent",
        json!({"type": "keyDown", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8}),
    );
    let _ = cdp.call(
        "Input.dispatchKeyEvent",
        json!({"type": "keyUp", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8}),
    );
    std::thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn close_wa_attachment_preview_if_open(cdp: &mut CdpSession) {
    let has_prev = cdp
        .eval_js(
            r#"Array.from(document.querySelectorAll('[aria-label="Remove attachment"]')).some(b => b.getBoundingClientRect().width > 0)"#,
            false,
        )
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !has_prev {
        return;
    }
    if let Ok(Some((cx, cy))) = eval_rect_center(
        cdp,
        r#"(() => {
          const b = Array.from(document.querySelectorAll('button[aria-label="Close"], [role="button"][aria-label="Close"]'))
            .find(x => {
              const r = x.getBoundingClientRect();
              return r.width > 0 && r.left >= 450 && r.top < 200;
            });
          if (!b) return "";
          const r = b.getBoundingClientRect();
          return JSON.stringify({x: r.left + r.width/2, y: r.top + r.height/2});
        })()"#,
    ) {
        let _ = cdp.click_xy(cx, cy);
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn open_whatsapp_web_chat_for_send(cdp: &mut CdpSession, chat_query: &str) -> Result<String, String> {
    let q_raw = chat_query.trim();
    if q_raw.is_empty() {
        return Err("--chat is empty".to_string());
    }
    let q_lc = q_raw.to_lowercase();
    let q_digits = phone_key_from_str(q_raw);

    let idb_val = cdp.eval_js_with_timeout(
        r#"(async () => {
          return await new Promise((resolve, reject) => {
            const req = indexedDB.open("model-storage");
            req.onerror = () => reject(String(req.error));
            req.onsuccess = () => {
              const db = req.result;
              const tx = db.transaction(["chat", "contact"], "readonly");
              const contacts = new Map();
              const putContact = (k, c) => {
                if (!k) return;
                const prev = contacts.get(k);
                if (!prev || (!prev.name && c.name)) contacts.set(k, c);
              };
              let chats = [];
              tx.objectStore("contact").getAll().onsuccess = e => {
                for (const c of (e.target.result || [])) {
                  putContact(c.id, c);
                  if (typeof c.id === "string" && c.id.endsWith("@s.whatsapp.net")) {
                    putContact(c.id.replace("@s.whatsapp.net", "@c.us"), c);
                  }
                  if (c.phoneNumber) putContact(c.phoneNumber, c);
                }
              };
              tx.objectStore("chat").getAll().onsuccess = e => { chats = e.target.result || []; };
              tx.oncomplete = () => {
                const rows = chats.map(ch => {
                  const jid = String(ch.id || "");
                  const ct = contacts.get(jid) || contacts.get(ch.historyChatId || "") || {};
                  return {
                    jid,
                    is_group: jid.endsWith("@g.us"),
                    name: ch.name || ct.name || "",
                    pushname: ct.pushname || "",
                    phone: ct.phoneNumber || (jid.endsWith("@c.us") ? jid : ""),
                  };
                });
                resolve(JSON.stringify(rows));
              };
            };
          });
        })()"#,
        true,
        30,
    )?;

    let chats: Vec<Value> = serde_json::from_str(idb_val.as_str().unwrap_or("[]")).unwrap_or_default();
    let matched = chats.iter().find(|r| {
        let jid = r.get("jid").and_then(|v| v.as_str()).unwrap_or("");
        let name = r.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let pushname = r.get("pushname").and_then(|v| v.as_str()).unwrap_or("");
        let phone = r.get("phone").and_then(|v| v.as_str()).unwrap_or("");
        let pk = phone_key_from_str(phone.split('@').next().unwrap_or(phone));
        jid.to_lowercase().contains(&q_lc)
            || name.to_lowercase().contains(&q_lc)
            || pushname.to_lowercase().contains(&q_lc)
            || (q_digits.len() >= 8 && (pk == q_digits || phone.contains(&q_digits)))
    });

    let matched_name = matched
        .and_then(|r| r.get("name").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let matched_pushname = matched
        .and_then(|r| r.get("pushname").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let matched_is_group = matched.and_then(|r| r.get("is_group").and_then(|v| v.as_bool()));
    let matched_phone_key = matched
        .and_then(|r| r.get("phone").and_then(|v| v.as_str()))
        .map(|p| phone_key_from_str(p.split('@').next().unwrap_or(p)))
        .unwrap_or_default();

    let search_term = if matched_is_group == Some(false)
        && matched_phone_key.len() >= 8
        && (q_digits.len() >= 8 || q_raw.contains('@'))
    {
        matched_phone_key
    } else if !q_raw.contains('@') && q_digits.len() < 8 {
        q_raw.to_string()
    } else if let Some(ref mn) = matched_name {
        mn.split_whitespace()
            .find(|w| w.is_ascii() && w.len() >= 3)
            .unwrap_or_else(|| mn.split_whitespace().next().unwrap_or(q_raw))
            .to_string()
    } else if !matched_phone_key.is_empty() {
        matched_phone_key
    } else {
        q_raw.to_string()
    };

    if let Some((cx, cy)) = eval_rect_center(
        cdp,
        r#"(() => {
          const btn = document.querySelector('header button[aria-label="Chats"], nav button[aria-label="Chats"], button[aria-label="Chats"]');
          if (!btn || btn.getAttribute('aria-pressed') === 'true') return "";
          const rc = btn.getBoundingClientRect();
          if (rc.width === 0 || rc.height === 0) return "";
          return JSON.stringify({x: rc.left + rc.width/2, y: rc.top + rc.height/2});
        })()"#,
    )? {
        cdp.click_xy(cx, cy)?;
        std::thread::sleep(Duration::from_millis(500));
    }

    clear_wa_sidebar_search(cdp)?;

    let (sx, sy) = eval_rect_center(
        cdp,
        r#"(() => {
          const b = document.querySelector('#side input[role="textbox"], #side [contenteditable="true"], #side input');
          if (!b) return "";
          const rc = b.getBoundingClientRect();
          if (rc.width === 0 || rc.height === 0) return "";
          return JSON.stringify({x: rc.left + rc.width/2, y: rc.top + rc.height/2});
        })()"#,
    )?
    .ok_or_else(|| "Could not locate WhatsApp Web sidebar search box".to_string())?;

    cdp.click_xy(sx, sy)?;
    std::thread::sleep(Duration::from_millis(250));
    cdp.insert_text(&search_term)?;
    std::thread::sleep(Duration::from_secs(2));

    let rows_val = cdp.eval_js(
        r#"(() => {
          const rows = Array.from(document.querySelectorAll('#pane-side [role="row"]')).map(el => {
            const rc = el.getBoundingClientRect();
            return {
              y: rc.top,
              h: rc.height,
              x: rc.left + rc.width/2,
              cy: rc.top + rc.height/2,
              txt: (el.innerText || "").trim(),
              hasCell: !!el.querySelector('[role="gridcell"]')
            };
          }).filter(r => r.h >= 52 && r.hasCell && !/^(Chats|Contacts|Groups in common|Messages)$/i.test(r.txt))
            .sort((a, b) => a.y - b.y);
          return JSON.stringify(rows.slice(0, 10));
        })()"#,
        false,
    )?;
    let hits: Vec<Value> = serde_json::from_str(rows_val.as_str().unwrap_or("[]")).unwrap_or_default();
    let picked = pick_sidebar_hit_index(
        &hits,
        &search_term,
        q_raw,
        matched_name.as_deref(),
        matched_is_group,
    )
    .and_then(|i| hits.get(i))
    .ok_or_else(|| {
        let _ = clear_wa_sidebar_search(cdp);
        format!("Could not find WhatsApp chat matching '{q_raw}' (search='{search_term}') in sidebar results")
    })?;

    let rx = picked.get("x").and_then(|v| v.as_f64()).unwrap_or(200.0);
    let ry = picked.get("cy").and_then(|v| v.as_f64()).unwrap_or(240.0);
    cdp.click_xy(rx, ry)?;
    std::thread::sleep(Duration::from_millis(1500));

    let _ = clear_wa_sidebar_search(cdp);

    let mut header_line = String::new();
    for _ in 0..10 {
        let h = cdp
            .eval_js(
                r#"document.querySelector('#main header')?.innerText || ''"#,
                false,
            )?
            .as_str()
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if !h.is_empty() {
            header_line = h;
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if header_line.is_empty() {
        return Err(format!("Clicked WhatsApp chat '{q_raw}' but #main header did not open"));
    }
    if !header_matches_chat_query(
        &header_line,
        q_raw,
        matched_name.as_deref(),
        matched_pushname.as_deref(),
    ) {
        return Err(format!(
            "Opened WhatsApp chat header '{header_line}' does not match requested target '{q_raw}'; aborting send"
        ));
    }
    close_wa_attachment_preview_if_open(cdp);
    Ok(header_line)
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_wa_mention_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || ('\u{0900}'..='\u{097F}').contains(&c)
}

fn split_whatsapp_mention_segments(line: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut plain = String::new();
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let (_, ch) = chars[i];
        let prev_ok = i == 0 || !chars[i - 1].1.is_alphanumeric();
        if ch == '@' && prev_ok && i + 1 < chars.len() && is_wa_mention_char(chars[i + 1].1) {
            if !plain.is_empty() {
                out.push((std::mem::take(&mut plain), false));
            }
            let start = chars[i].0;
            let mut j = i + 1;
            while j < chars.len() && is_wa_mention_char(chars[j].1) {
                j += 1;
            }
            let end = if j < chars.len() { chars[j].0 } else { line.len() };
            out.push((line[start..end].to_string(), true));
            i = j;
        } else {
            plain.push(ch);
            i += 1;
        }
    }
    if !plain.is_empty() {
        out.push((plain, false));
    }
    out
}

fn paste_whatsapp_plain_text(cdp: &mut CdpSession, s: &str) -> Result<(), String> {
    let s_js = serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string());
    let js = format!(
        r#"(() => {{
          const el = document.querySelector('#main footer [contenteditable="true"][data-tab="10"], #main footer [contenteditable="true"]');
          if (!el) return 'NO_EL';
          el.focus();
          const dt = new DataTransfer();
          dt.setData('text/plain', {s_js});
          const ev = new ClipboardEvent('paste', {{ clipboardData: dt, bubbles: true, cancelable: true }});
          el.dispatchEvent(ev);
          return 'OK';
        }})()"#
    );
    let res = cdp.eval_js(&js, false)?;
    if res.as_str() != Some("OK") {
        return Err(format!("WhatsApp plain-text paste failed: {res:?}"));
    }
    Ok(())
}

fn send_whatsapp_dm_text(cdp: &mut CdpSession, text: &str) -> Result<(), String> {
    let (bx, by) = eval_rect_center(
        cdp,
        r#"(() => {
          const el = document.querySelector('#main footer [contenteditable="true"][data-tab="10"], #main footer [contenteditable="true"]');
          if (!el) return "";
          const r = el.getBoundingClientRect();
          if (r.width === 0 || r.height === 0) return "";
          return JSON.stringify({x: r.left + r.width/2, y: r.top + r.height/2});
        })()"#,
    )?
    .ok_or_else(|| "WhatsApp chat compose box (#main footer [contenteditable='true']) not found".to_string())?;

    cdp.click_xy(bx, by)?;
    std::thread::sleep(Duration::from_millis(200));

    for _ in 0..6 {
        let _ = cdp.eval_js(
            r#"(() => {
              const el = document.querySelector('#main footer [contenteditable="true"][data-tab="10"], #main footer [contenteditable="true"]');
              if (el) { el.focus(); document.execCommand('selectAll', false, null); }
            })()"#,
            false,
        );
        let _ = cdp.call(
            "Input.dispatchKeyEvent",
            json!({"type": "keyDown", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8}),
        );
        let _ = cdp.call(
            "Input.dispatchKeyEvent",
            json!({"type": "keyUp", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8}),
        );
        std::thread::sleep(Duration::from_millis(120));
        let cur = cdp
            .eval_js(
                r#"document.querySelector('#main footer [contenteditable="true"][data-tab="10"], #main footer [contenteditable="true"]')?.innerText || ''"#,
                false,
            )?
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        if cur.is_empty() {
            break;
        }
    }
    let leftover = cdp
        .eval_js(
            r#"document.querySelector('#main footer [contenteditable="true"][data-tab="10"], #main footer [contenteditable="true"]')?.innerText || ''"#,
            false,
        )?
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    if !leftover.is_empty() {
        return Err(format!(
            "Failed to clear existing WhatsApp compose box text before typing ({} chars left)",
            leftover.chars().count()
        ));
    }

    let lines: Vec<&str> = text.split('\n').collect();
    let has_mentions = lines
        .iter()
        .any(|line| split_whatsapp_mention_segments(line).iter().any(|(_, m)| *m));
    let expected_text = if !has_mentions {
        // Paste multiline text via ClipboardEvent so Lexical preserves numbered/bulleted lines
        // without triggering Markdown list auto-formatting (<ol>/<ul>) on Shift+Enter.
        paste_whatsapp_plain_text(cdp, text)?;
        text.to_string()
    } else {
        let mut expected_lines: Vec<String> = Vec::with_capacity(lines.len());
        for (idx, line) in lines.iter().enumerate() {
            let mut expected_line = String::new();
            if !line.is_empty() {
                for (seg, is_mention) in split_whatsapp_mention_segments(line) {
                    if !is_mention {
                        paste_whatsapp_plain_text(cdp, &seg)?;
                        expected_line.push_str(&seg);
                        continue;
                    }
                    let prev_chips = cdp
                        .eval_js(
                            r#"document.querySelectorAll('#main footer [contenteditable="true"] [data-app-text-template]').length"#,
                            false,
                        )?
                        .as_u64()
                        .unwrap_or(0);
                    cdp.insert_text(&seg)?;
                    let mut popup_ready = false;
                    for _ in 0..5 {
                        std::thread::sleep(Duration::from_millis(200));
                        let vis = cdp
                            .eval_js(
                                r#"(() => {
                                  const el = document.querySelector('[data-testid="contact-mention-list-item"]');
                                  if (!el) return false;
                                  const r = el.getBoundingClientRect();
                                  return r.width > 0 && r.height > 0;
                                })()"#,
                                false,
                            )?
                            .as_bool()
                            .unwrap_or(false);
                        if vis {
                            popup_ready = true;
                            break;
                        }
                    }
                    if popup_ready {
                        cdp.call(
                            "Input.dispatchKeyEvent",
                            json!({"type": "keyDown", "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9}),
                        )?;
                        cdp.call(
                            "Input.dispatchKeyEvent",
                            json!({"type": "keyUp", "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9}),
                        )?;
                        std::thread::sleep(Duration::from_millis(250));
                        let chip_info = cdp.eval_js(
                            r#"(() => {
                              const els = Array.from(document.querySelectorAll('#main footer [contenteditable="true"] [data-app-text-template]'));
                              return JSON.stringify({count: els.length, last: els.length ? (els[els.length - 1].innerText || '') : ''});
                            })()"#,
                            false,
                        )?;
                        let info: Value = serde_json::from_str(chip_info.as_str().unwrap_or("{}")).unwrap_or_default();
                        let new_count = info.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
                        let last_chip = info.get("last").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if new_count > prev_chips && !last_chip.is_empty() {
                            expected_line.push_str(last_chip);
                            expected_line.push(' ');
                        } else {
                            expected_line.push_str(&seg);
                        }
                    } else {
                        expected_line.push_str(&seg);
                    }
                }
            }
            expected_lines.push(expected_line);
            if idx + 1 < lines.len() {
                cdp.call(
                    "Input.dispatchKeyEvent",
                    json!({"type": "keyDown", "modifiers": 8, "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13}),
                )?;
                cdp.call(
                    "Input.dispatchKeyEvent",
                    json!({"type": "keyUp", "modifiers": 8, "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13}),
                )?;
            }
        }
        expected_lines.join("\n")
    };
    std::thread::sleep(Duration::from_millis(500));

    let readback = cdp
        .eval_js(
            r#"document.querySelector('#main footer [contenteditable="true"][data-tab="10"], #main footer [contenteditable="true"]')?.innerText || ''"#,
            false,
        )?
        .as_str()
        .unwrap_or("")
        .to_string();
    if collapse_ws(&readback) != collapse_ws(&expected_text) {
        return Err(format!(
            "WhatsApp DM compose text mismatch after insert (got {} chars, want {}); not sending",
            readback.chars().count(),
            expected_text.chars().count()
        ));
    }

    let sends_val = cdp.eval_js(
        r#"JSON.stringify(Array.from(document.querySelectorAll('#main footer button, #main footer [role="button"]')).filter(b => {
          const r = b.getBoundingClientRect();
          return r.width > 0 && r.height > 0 && !b.disabled && b.getAttribute('aria-disabled') !== 'true'
            && (b.getAttribute('aria-label') || '') === 'Send';
        }).map(b => { const r = b.getBoundingClientRect(); return {x: r.left + r.width/2, y: r.top + r.height/2}; }))"#,
        false,
    )?;
    let sends: Vec<Value> = serde_json::from_str(sends_val.as_str().unwrap_or("[]")).unwrap_or_default();
    if sends.len() != 1 {
        return Err(format!(
            "Expected exactly 1 visible enabled Send button in #main footer, found {}; not sending",
            sends.len()
        ));
    }
    let sx = sends[0].get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let sy = sends[0].get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
    cdp.click_xy(sx, sy)?;

    let needle = wa_first_line_needle(text);
    let needle_js = serde_json::to_string(&needle).unwrap_or_else(|_| "\"\"".to_string());
    let verify_js = format!(
        r#"(() => {{
          const needle = {needle_js};
          const out = Array.from(document.querySelectorAll('#main [data-id]')).slice(-4);
          const hit = out.find(el => needle === '' || (el.innerText || '').includes(needle));
          if (!hit) return JSON.stringify({{found: false, pending: false}});
          const svgs = Array.from(hit.querySelectorAll('svg title')).map(s => (s.textContent || '').trim());
          const pending = svgs.some(t => /time|clock|pending/i.test(t));
          return JSON.stringify({{found: true, pending}});
        }})()"#
    );
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(750));
        if let Ok(v) = cdp.eval_js(&verify_js, false) {
            let obj: Value = serde_json::from_str(v.as_str().unwrap_or("{}")).unwrap_or_default();
            if obj.get("found").and_then(|x| x.as_bool()) == Some(true)
                && obj.get("pending").and_then(|x| x.as_bool()) == Some(false)
            {
                return Ok(());
            }
        }
    }
    Err("WhatsApp DM Send was clicked but message delivery could not be verified in #main; check WhatsApp Web before resending".to_string())
}

fn send_whatsapp_dm_attachment(cdp: &mut CdpSession, abs_path: &Path) -> Result<String, String> {
    let fname = abs_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("Invalid attachment filename: {}", abs_path.display()))?
        .to_string();
    let abs_str = abs_path
        .to_str()
        .ok_or_else(|| format!("Non-UTF-8 attachment path: {}", abs_path.display()))?
        .to_string();

    close_wa_attachment_preview_if_open(cdp);
    cdp.call("Page.enable", json!({}))?;
    cdp.call("DOM.enable", json!({}))?;
    cdp.call("Page.setInterceptFileChooserDialog", json!({"enabled": true}))?;

    let res = (|| -> Result<(), String> {
        let (ax, ay) = eval_rect_center(
            cdp,
            r#"(() => {
              const b = document.querySelector('#main footer button[aria-label="Attach"], #main footer [role="button"][aria-label="Attach"]');
              if (!b) return "";
              const r = b.getBoundingClientRect();
              if (r.width === 0 || r.height === 0) return "";
              return JSON.stringify({x: r.left + r.width/2, y: r.top + r.height/2});
            })()"#,
        )?
        .ok_or_else(|| "WhatsApp Attach button not found in #main footer".to_string())?;
        cdp.click_xy(ax, ay)?;
        std::thread::sleep(Duration::from_millis(650));

        let (dx, dy) = eval_rect_center(
            cdp,
            r#"(() => {
              const items = Array.from(document.querySelectorAll('[role="menuitem"], li'));
              const d = items.find(x => (x.innerText || '').trim() === 'Document');
              if (!d) return "";
              const r = d.getBoundingClientRect();
              if (r.width === 0 || r.height === 0) return "";
              return JSON.stringify({x: r.left + r.width/2, y: r.top + r.height/2});
            })()"#,
        )?
        .ok_or_else(|| "WhatsApp Attach -> Document menu item not found".to_string())?;
        cdp.click_xy(dx, dy)?;

        // Drain events briefly so Chrome intercepts the file chooser and mounts <input type="file" accept="*">.
        for _ in 0..20 {
            if let Ok(Some(ev)) = cdp.next_event(Duration::from_millis(250)) {
                if ev.get("method").and_then(|v| v.as_str()) == Some("Page.fileChooserOpened") {
                    break;
                }
            }
        }

        let doc = cdp.call("DOM.getDocument", json!({"depth": -1}))?;
        let root_id = doc
            .pointer("/root/nodeId")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| "DOM.getDocument missing root nodeId".to_string())?;
        let q = cdp.call(
            "DOM.querySelector",
            json!({"nodeId": root_id, "selector": "input[type=\"file\"][accept=\"*\"]"}),
        )?;
        let node_id = q
            .get("nodeId")
            .and_then(|v| v.as_i64())
            .filter(|&id| id > 0)
            .ok_or_else(|| "WhatsApp Document input[type='file'][accept='*'] not found".to_string())?;

        cdp.call(
            "DOM.setFileInputFiles",
            json!({"files": [abs_str], "nodeId": node_id}),
        )?;

        let fname_js = serde_json::to_string(&fname).unwrap_or_else(|_| "\"\"".to_string());
        let preview_js = format!(
            r#"(() => {{
              const fname = {fname_js};
              const rems = Array.from(document.querySelectorAll('[aria-label="Remove attachment"]'))
                .filter(b => b.getBoundingClientRect().width > 0).length;
              const sends = Array.from(document.querySelectorAll('button, [role="button"]')).filter(b => {{
                const r = b.getBoundingClientRect();
                const svgTitle = b.querySelector('svg title')?.textContent || '';
                const aria = b.getAttribute('aria-label') || '';
                return r.width > 0 && r.height > 0 && r.left >= 450 && (svgTitle === 'ic-send-filled' || /^Send/.test(aria));
              }}).map(b => {{
                const r = b.getBoundingClientRect();
                return {{aria: b.getAttribute('aria-label') || '', x: r.left + r.width/2, y: r.top + r.height/2}};
              }});
              const hasFn = (document.body.innerText || '').includes(fname);
              return JSON.stringify({{rems, sends, hasFn}});
            }})()"#
        );

        let mut send_pt: Option<(f64, f64)> = None;
        for _ in 0..16 {
            std::thread::sleep(Duration::from_millis(500));
            if let Ok(pv) = cdp.eval_js(&preview_js, false) {
                let obj: Value = serde_json::from_str(pv.as_str().unwrap_or("{}")).unwrap_or_default();
                let rems = obj.get("rems").and_then(|v| v.as_u64()).unwrap_or(0);
                let has_fn = obj.get("hasFn").and_then(|v| v.as_bool()).unwrap_or(false);
                let sends = obj
                    .get("sends")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                if has_fn && rems == 1 && sends.len() == 1 {
                    let sx = sends[0].get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let sy = sends[0].get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    send_pt = Some((sx, sy));
                    break;
                }
            }
        }
        let (sx, sy) = send_pt.ok_or_else(|| {
            format!("WhatsApp attachment preview for '{fname}' did not stabilize with 1 attachment; not sending")
        })?;
        cdp.click_xy(sx, sy)?;

        let verify_js = format!(
            r#"(() => {{
              const fname = {fname_js};
              const rems = Array.from(document.querySelectorAll('[aria-label="Remove attachment"]'))
                .filter(b => b.getBoundingClientRect().width > 0).length;
              const out = Array.from(document.querySelectorAll('#main [data-id]')).slice(-4);
              const hit = out.find(el => (el.innerText || '').includes(fname));
              if (!hit) return JSON.stringify({{rems, found: false, pending: false}});
              const svgs = Array.from(hit.querySelectorAll('svg title')).map(s => (s.textContent || '').trim());
              const pending = svgs.some(t => /time|clock|pending/i.test(t));
              return JSON.stringify({{rems, found: true, pending}});
            }})()"#
        );
        for _ in 0..25 {
            std::thread::sleep(Duration::from_millis(800));
            if let Ok(vv) = cdp.eval_js(&verify_js, false) {
                let obj: Value = serde_json::from_str(vv.as_str().unwrap_or("{}")).unwrap_or_default();
                if obj.get("rems").and_then(|x| x.as_u64()).unwrap_or(1) == 0
                    && obj.get("found").and_then(|x| x.as_bool()) == Some(true)
                    && obj.get("pending").and_then(|x| x.as_bool()) == Some(false)
                {
                    return Ok(());
                }
            }
        }
        Err(format!(
            "Clicked Send for attachment '{fname}' but could not verify delivery in #main; check WhatsApp Web manually"
        ))
    })();

    let _ = cdp.call("Page.setInterceptFileChooserDialog", json!({"enabled": false}));
    res?;
    Ok(fname)
}

/// Send a WhatsApp DM text message and/or document attachments to `chat_query`
/// via the already-linked `web.whatsapp.com` tab in `chrome-agent`.
pub fn send_whatsapp_web(
    cdp_url: &str,
    chat_query: &str,
    body: Option<&str>,
    body_file: Option<&Path>,
    attachments: &[PathBuf],
    llm_name: Option<&str>,
    prompt: Option<&str>,
    dry_run: bool,
) -> Result<WaSendReport, String> {
    let abs_attachments = validate_wa_attachments(attachments)?;
    let msg_opt = build_wa_send_text(
        body,
        body_file,
        llm_name,
        prompt,
        !abs_attachments.is_empty(),
    )?;

    ensure_chrome_agent(cdp_url)?;
    let mut cdp = connect_whatsapp_web_tab(cdp_url)?;
    wait_whatsapp_web_ready(&mut cdp)?;
    let chat_header = open_whatsapp_web_chat_for_send(&mut cdp, chat_query)?;

    let text_chars = msg_opt.as_ref().map(|s| s.chars().count()).unwrap_or(0);
    let text_preview = msg_opt.clone().unwrap_or_default();

    if dry_run {
        let dry_files: Vec<String> = abs_attachments
            .iter()
            .map(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        return Ok(WaSendReport {
            cdp_url: cdp_url.to_string(),
            chat_query: chat_query.to_string(),
            chat_header,
            dry_run: true,
            sent_text: false,
            text_chars,
            text_preview,
            sent_attachments: dry_files,
        });
    }

    // Send attachments before the cover message so a failing upload never leaves
    // a message in the chat claiming files are attached.
    let mut sent_attachments = Vec::with_capacity(abs_attachments.len());
    for att in &abs_attachments {
        let fname = send_whatsapp_dm_attachment(&mut cdp, att)?;
        sent_attachments.push(fname);
    }

    let mut sent_text = false;
    if let Some(ref msg) = msg_opt {
        send_whatsapp_dm_text(&mut cdp, msg)?;
        sent_text = true;
    }

    Ok(WaSendReport {
        cdp_url: cdp_url.to_string(),
        chat_query: chat_query.to_string(),
        chat_header,
        dry_run: false,
        sent_text,
        text_chars,
        text_preview,
        sent_attachments,
    })
}

pub fn format_wa_send_report(r: &WaSendReport) -> String {
    let mut out = format!(
        "WhatsApp DM via {} | target=\"{}\" (query=\"{}\") | dry_run={} sent_text={} text_chars={} attachments={}\n",
        r.cdp_url,
        r.chat_header,
        r.chat_query,
        r.dry_run,
        r.sent_text,
        r.text_chars,
        if r.sent_attachments.is_empty() {
            "none".to_string()
        } else {
            r.sent_attachments.join(", ")
        }
    );
    if r.dry_run && !r.text_preview.is_empty() {
        out.push_str("--- MESSAGE PREVIEW ---\n");
        out.push_str(&r.text_preview);
        out.push_str("\n--- END PREVIEW ---\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_normalize_digits_and_notes_only_matching() {
        assert_eq!(normalize_digits("+91 ९८१८१-४७९०३"), "919818147903");
        assert_eq!(phone_key_from_str("+91 98458 30632"), "9845830632");

        let td = TempDir::new().unwrap();
        let jd = td.path();
        fs::write(
            jd.join("structured.md"),
            "+++\ntitle = \"A\"\nstatus = \"active-ally\"\nphone = \"+91 90211 09990\"\n+++\n\nBody\n",
        )
        .unwrap();
        fs::write(
            jd.join("notes_only.md"),
            "+++\ntitle = \"B\"\nstatus = \"estranged\"\n+++\n\n### Google Contacts Notes\n+91 9845830632\n",
        )
        .unwrap();
        fs::write(
            jd.join("deva_notes.md"),
            "+++\ntitle = \"C\"\n+++\n\n### Google Contacts Notes\n९८१८१४७९०३\nAuld - 6502009870 ((650) 273-0901??)\n",
        )
        .unwrap();

        let idx = load_janah_phone_index(jd).unwrap();
        assert_eq!(idx["9021109990"].notes_only, false);
        assert_eq!(idx["9845830632"].notes_only, true);
        assert_eq!(idx["9818147903"].notes_only, true);
        assert_eq!(idx["6502009870"].notes_only, true);
        assert_eq!(idx["6502730901"].notes_only, true);
    }

    #[test]
    fn test_me_anchored_window_merge_and_scoring() {
        let lines: Vec<String> = vec![
            "[2026-01-01 10:00] Someone: random news forward about elections".into(),
            "[2026-01-01 10:01] Someone: Modi speech link".into(),
            "[2026-01-01 10:02] ME: [type=7]".into(), // reaction only -> ignored as anchor
            "[2026-09-15 18:30] Peer: Can you please remove this. I did not expect you would put our private conversation online".into(),
            "[2026-09-15 18:31] ME: ok - changing name suffice?".into(),
            "[2026-09-15 18:32] Peer: No. Please take the entire thing down.".into(),
        ];
        let wins = extract_anchored_windows(
            &lines,
            2,
            None,
            is_me_anchor_line,
            |ls, s, e| score_anchored_window(ls, s, e, true),
            2,
        );
        assert_eq!(wins.len(), 1);
        assert_eq!(wins[0].start_line, 3);
        assert_eq!(wins[0].end_line, 6);
        assert!(wins[0].score >= 4);
    }

    #[test]
    fn test_resolve_web_since_cutoff() {
        let (s, ts) = resolve_web_since_cutoff(Some("2026-12-21")).unwrap();
        assert_eq!(s, "2026-12-21");
        // 2026-12-21 00:00:00 IST = 2026-12-20 18:30:00 UTC
        assert_eq!(ts, 1797791400);
        assert!(resolve_web_since_cutoff(Some("bad-date")).is_err());
    }

    #[test]
    fn test_compile_download_patterns_and_format_web_report() {
        let res = compile_download_patterns(&["\\.docx?".into(), "ahobilam".into()]).unwrap();
        assert_eq!(res.len(), 2);
        assert!(res[0].is_match("Download \"Ahobilam.doc\""));
        assert!(res[1].is_match("Ahobilam and Ahobilam Mutt.doc"));
        assert!(compile_download_patterns(&["[unclosed".into()]).is_err());

        let rep = WaWebReport {
            cdp_url: "http://127.0.0.1:9222".into(),
            since: "2026-12-28".into(),
            device_wid: "919999999999".into(),
            total_indexed_chats: 10,
            total_indexed_msgs: 100,
            active_dms: vec![],
            missing_dm_janah: vec![],
            active_groups: vec![],
            opened_chat_header: Some("van-blog".into()),
            opened_messages: vec![WaWebMessage {
                meta: String::new(),
                quoted: None,
                text: "Ahobilam.doc\n120 KB".into(),
                data_id: Some("false_123_abc".into()),
                attachment_title: Some("Download \"Ahobilam.doc\"".into()),
            }],
            downloaded_files: vec![CdpDownloadedFile {
                guid: "g1".into(),
                suggested_filename: "Ahobilam.doc".into(),
                file_path: "/tmp/opencode/wa_downloads/Ahobilam.doc".into(),
                total_bytes: 12345,
                state: "completed".into(),
            }],
        };
        let txt = format_web_report(&rep);
        assert!(txt.contains("[attachment: Download \"Ahobilam.doc\"]"));
        assert!(txt.contains("=== DOWNLOADED ATTACHMENTS: 1 ==="));
        assert!(txt.contains("Ahobilam.doc (12345 bytes)"));
    }

    #[test]
    fn test_validate_wa_status_text_and_needle() {
        assert_eq!(validate_wa_status_text("hello\n\n").unwrap(), "hello");
        assert!(validate_wa_status_text("").is_err());
        assert!(validate_wa_status_text(" \n").is_err());
        let n = wa_first_line_needle("ना᳓म नामैव᳓ ना᳓म मे । [50]\nsecond");
        assert_eq!(n.chars().count(), 16);
        assert!(n.starts_with("ना"));
    }

    #[test]
    fn test_pick_sidebar_hit_index() {
        // 1. Phone query where sidebar row displays contact name + shared groups
        let hits = vec![
            json!({"txt": "Animation\nManjunath मञ्जुनाथः Cleverkare is also in this group"}),
            json!({"txt": "Manjunath मञ्जुनाथः Cleverkare\nWednesday"}),
        ];
        assert_eq!(
            pick_sidebar_hit_index(
                &hits,
                "9148111199",
                "9148111199",
                Some("Manjunath मञ्जुनाथः Cleverkare"),
                Some(false)
            ),
            Some(1)
        );

        // 2. Spaced phone string when unsaved contact displays "+91 88258 79495"
        let hits2 = vec![json!({"txt": "+91 88258 79495\nYesterday\nhi"})];
        assert_eq!(
            pick_sidebar_hit_index(&hits2, "8825879495", "8825879495", None, Some(false)),
            Some(0)
        );

        // 3. Unique non-group hit by phone query even if row shows pushname only
        let hits3 = vec![
            json!({"txt": "SomeGroup\nMadhu is also in this group"}),
            json!({"txt": "madhusuudano rasaayanajJNaH मधुसूदनः\nYesterday"}),
        ];
        assert_eq!(
            pick_sidebar_hit_index(&hits3, "8825879495", "918825879495@c.us", None, Some(false)),
            Some(1)
        );
    }

    #[test]
    fn test_prepare_wa_dm_text_bullets() {
        let src = "Intro:\r\n- Link 1: https://a.b/x-y\r\n  * Sub item\r\nPlain - dash\r\n";
        let out = prepare_wa_dm_text(src);
        assert_eq!(
            out,
            "Intro:\n• Link 1: https://a.b/x-y\n  • Sub item\nPlain - dash\n"
        );
    }

    #[test]
    fn test_build_wa_send_text_and_validation() {
        assert!(build_wa_send_text(None, None, None, None, false).is_err());
        assert!(build_wa_send_text(None, None, None, None, true)
            .unwrap()
            .is_none());
        let td = TempDir::new().unwrap();
        let bf = td.path().join("msg.txt");
        fs::write(&bf, "- Hello\nWorld\n").unwrap();
        assert!(build_wa_send_text(Some("hi"), Some(&bf), None, None, false).is_err());
        assert!(build_wa_send_text(Some("hi"), None, Some("Gemini 4"), None, false).is_err());

        let plain = build_wa_send_text(None, Some(&bf), None, None, false)
            .unwrap()
            .unwrap();
        assert_eq!(plain, "• Hello\nWorld");

        let attr = build_wa_send_text(
            Some("Hi there"),
            None,
            Some("Gemini 4 Hydrogen"),
            Some("test prompt"),
            false,
        )
        .unwrap()
        .unwrap();
        assert!(attr.starts_with(
            "Sent by Gemini 4 Hydrogen on behest of vishvAsa's prompt - {test prompt}\n\nHi there"
        ));
    }

    #[test]
    fn test_header_matches_chat_query_and_format_send_report() {
        assert!(header_matches_chat_query(
            "Aprameya pratoSha-shiShyaH adhivaktA N Katti",
            "Aprameya",
            Some("Aprameya pratoSha-shiShyaH adhivaktA N Katti"),
            None
        ));
        assert!(header_matches_chat_query(
            "Aprameya pratoSha-shiShyaH adhivaktA N Katti",
            "+91 78993 01767",
            Some("Aprameya pratoSha-shiShyaH adhivaktA N Katti"),
            None
        ));
        assert!(!header_matches_chat_query(
            "Vivek Surya S",
            "Aprameya",
            Some("Aprameya N Katti"),
            None
        ));

        let rep = WaSendReport {
            cdp_url: "http://127.0.0.1:9222".into(),
            chat_query: "Aprameya".into(),
            chat_header: "Aprameya N Katti".into(),
            dry_run: true,
            sent_text: false,
            text_chars: 5,
            text_preview: "Hello".into(),
            sent_attachments: vec!["doc.pdf".into()],
        };
        let txt = format_wa_send_report(&rep);
        assert!(txt.contains("target=\"Aprameya N Katti\""));
        assert!(txt.contains("attachments=doc.pdf"));
        assert!(txt.contains("--- MESSAGE PREVIEW ---\nHello"));
    }

    #[test]
    fn test_split_whatsapp_mention_segments() {
        assert_eq!(
            split_whatsapp_mention_segments("@Sundar"),
            vec![("@Sundar".to_string(), true)]
        );
        assert_eq!(
            split_whatsapp_mention_segments("Hi @Sundar, please check foo@bar.com"),
            vec![
                ("Hi ".to_string(), false),
                ("@Sundar".to_string(), true),
                (", please check foo@bar.com".to_string(), false),
            ]
        );
    }
}
