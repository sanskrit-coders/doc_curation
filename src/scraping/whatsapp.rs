//! Offline WhatsApp (`msgstore.db` + `wa.db` + `index.tsv` + `chats/*.txt`) auditing and
//! `ME:`-anchored interpersonal salience scanning against `janaH/` dossiers.

use crate::hugo_site::janah_xetrasha::parse_jana_file;
use libsql::{Builder, Connection, OpenFlags};
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

pub const DEFAULT_WHATSAPP_ROOT: &str = "/media/vvasuki/vData/text/whatsapp";
pub const DEFAULT_JANAH_REL: &str = "gitland/vishvAsa/rahaShTippanyaH/content/janaH";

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

fn extract_phone_keys(text: &str) -> Vec<String> {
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

struct DbLookup {
    jid_by_id: HashMap<i64, String>,
    lid_to_pn: HashMap<String, String>,
    wa_contacts: HashMap<String, WaContactInfo>,
    blocked: HashSet<String>,
}

fn run_sync<F, T>(fut: F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio runtime: {e}"))?;
    rt.block_on(fut)
}

async fn open_ro(path: &Path) -> Result<Connection, String> {
    let db = Builder::new_local(path)
        .flags(OpenFlags::SQLITE_OPEN_READ_ONLY)
        .build()
        .await
        .map_err(|e| format!("open sqlite {}: {e}", path.display()))?;
    db.connect()
        .map_err(|e| format!("connect sqlite {}: {e}", path.display()))
}

async fn load_db_lookup(mcon: &Connection, wa_db: Option<&Connection>) -> Result<DbLookup, String> {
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

fn resolve_jid_details(lookup: &DbLookup, raw: &str) -> (String, String, String, bool) {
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

        // Top peers across ME-active groups (me_cnt >= 20)
        let mut top_group_peers = Vec::new();
        let mut missing_group_peer_janah = Vec::new();
        {
            let mut rows = mcon
                .query(
                    "SELECT COALESCE(jm.jid_row_id, m.sender_jid_row_id) as uid, COUNT(*) as cnt
                     FROM message m
                     JOIN chat c ON m.chat_row_id = c._id
                     JOIN jid cj ON c.jid_row_id = cj._id
                     LEFT JOIN jid_map jm ON m.sender_jid_row_id = jm.lid_row_id
                     WHERE cj.raw_string LIKE '%@g.us'
                       AND m.from_me = 0
                       AND m.sender_jid_row_id IS NOT NULL
                       AND c._id IN (
                           SELECT m2.chat_row_id FROM message m2
                           JOIN chat c2 ON m2.chat_row_id = c2._id
                           JOIN jid cj2 ON c2.jid_row_id = cj2._id
                           WHERE cj2.raw_string LIKE '%@g.us'
                           GROUP BY m2.chat_row_id
                           HAVING SUM(CASE WHEN m2.from_me=1 THEN 1 ELSE 0 END) >= 20
                       )
                     GROUP BY uid
                     HAVING cnt >= ?1
                     ORDER BY cnt DESC",
                    [min_group_peer],
                )
                .await
                .map_err(|e| e.to_string())?;
            let mut peer_uids = Vec::new();
            while let Some(r) = rows.next().await.map_err(|e| e.to_string())? {
                peer_uids.push((
                    r.get::<i64>(0).map_err(|e| e.to_string())?,
                    r.get::<i64>(1).map_err(|e| e.to_string())?,
                ));
            }

            let peer_stmt = mcon
                .prepare(
                    "SELECT COALESCE(c.subject, ''), COUNT(*) as n
                     FROM message m
                     JOIN chat c ON m.chat_row_id = c._id
                     LEFT JOIN jid_map jm ON m.sender_jid_row_id = jm.lid_row_id
                     WHERE COALESCE(jm.jid_row_id, m.sender_jid_row_id) = ?1
                       AND c._id IN (
                           SELECT m2.chat_row_id FROM message m2
                           WHERE m2.from_me=1 GROUP BY m2.chat_row_id HAVING COUNT(*) >= 20
                       )
                     GROUP BY c._id ORDER BY n DESC LIMIT 6",
                )
                .await
                .map_err(|e| e.to_string())?;

            for (uid, cnt) in peer_uids.into_iter().take(limit * 2) {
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
                let mut top_groups = Vec::new();
                if let Ok(mut grps) = peer_stmt.query([uid]).await {
                    while let Ok(Some(g)) = grps.next().await {
                        if let (Ok(subj), Ok(n)) = (g.get::<String>(0), g.get::<i64>(1)) {
                            top_groups.push((subj, n));
                        }
                    }
                }
                let _ = peer_stmt.reset();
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
}
