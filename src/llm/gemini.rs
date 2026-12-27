//! Port of `doc_curation.llm.gemini` (REST backend, key usability/caps, usage ledger, and rotator).

use chrono::{DateTime, Datelike, Duration as ChronoDuration, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};
use curation_utils::creds;
use rand::seq::SliceRandom;
use rand::Rng;
use regex::Regex;
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use super::backend::{LlmBackend, LlmChat, LlmError, LlmPart};
use super::keys::{
    effective_cap, extract_limit_from_error, extract_model_from_error,
    extract_retry_delay_from_text, mark_key_status, record_toml_limit, status_kind,
};

pub const DEFAULT_MODEL: &str = "gemini-4-hydrogen";
pub const REQUEST_TIMEOUT_SECS: u64 = 600;
pub const QUOTA_DEFAULT_COOLDOWN: i64 = 300;
pub const MAX_QUOTA_WAIT: f64 = 600.0;
pub const NIGHT_DEFAULT_HOURS: &str = "22:00-06:00";
pub const DAY_DEFAULT_HOURS: &str = "06:00-22:00";

static USAGE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
fn usage_lock() -> &'static Mutex<()> {
    USAGE_LOCK.get_or_init(|| Mutex::new(()))
}

fn ist_offset() -> FixedOffset {
    FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap()
}

/// US Pacific DST offset (PST -08:00, PDT -07:00 from 2nd Sunday Mar 02:00 to 1st Sunday Nov 02:00).
fn pacific_offset_at(utc: DateTime<Utc>) -> FixedOffset {
    let pst = FixedOffset::west_opt(8 * 3600).unwrap();
    let pdt = FixedOffset::west_opt(7 * 3600).unwrap();
    let local_pst = utc.with_timezone(&pst);
    let y = local_pst.year();
    // 2nd Sunday of March
    let mar1 = NaiveDate::from_ymd_opt(y, 3, 1).unwrap();
    let mar_sun_offset = (7 - mar1.weekday().num_days_from_sunday()) % 7;
    let dst_start_date = mar1 + ChronoDuration::days((mar_sun_offset + 7) as i64);
    let dst_start_utc = pst
        .from_local_datetime(&dst_start_date.and_hms_opt(2, 0, 0).unwrap())
        .unwrap()
        .with_timezone(&Utc);
    // 1st Sunday of November
    let nov1 = NaiveDate::from_ymd_opt(y, 11, 1).unwrap();
    let nov_sun_offset = (7 - nov1.weekday().num_days_from_sunday()) % 7;
    let dst_end_date = nov1 + ChronoDuration::days(nov_sun_offset as i64);
    let dst_end_utc = pdt
        .from_local_datetime(&dst_end_date.and_hms_opt(2, 0, 0).unwrap())
        .unwrap()
        .with_timezone(&Utc);
    if utc >= dst_start_utc && utc < dst_end_utc {
        pdt
    } else {
        pst
    }
}

pub fn ist_now_iso() -> String {
    Utc::now()
        .with_timezone(&ist_offset())
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

pub fn utc_now_iso() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn parse_iso_z(text: &str) -> Option<DateTime<Utc>> {
    let s = text.trim();
    if s.is_empty() {
        return None;
    }
    if s.ends_with('Z') {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return Some(dt.with_timezone(&Utc));
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return ist_offset()
            .from_local_datetime(&ndt)
            .single()
            .map(|dt| dt.with_timezone(&Utc));
    }
    None
}

pub fn default_tokens_path() -> PathBuf {
    PathBuf::from(crate::hugo_site::expanduser(curation_utils::creds::DEFAULT_TOKENS_PATH))
}

pub(crate) fn get_toml_json_value(key: &str, path: Option<&Path>) -> Result<Value, String> {
    let default_p = default_tokens_path();
    let p = path.unwrap_or(&default_p);
    let tv = creds::get_toml_value(key, p, None)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Key {key} not found in {}", p.display()))?;
    Ok(toml_to_json(&tv))
}

pub fn resolve_secret(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Object(map) => map.get("key").and_then(|v| v.as_str()).map(|s| s.to_string()),
        _ => None,
    }
}

fn toml_to_json(v: &toml::Value) -> Value {
    match v {
        toml::Value::String(s) => Value::String(s.clone()),
        toml::Value::Integer(i) => Value::Number((*i).into()),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        toml::Value::Boolean(b) => Value::Bool(*b),
        toml::Value::Datetime(dt) => Value::String(dt.to_string()),
        toml::Value::Array(arr) => Value::Array(arr.iter().map(toml_to_json).collect()),
        toml::Value::Table(tbl) => {
            let mut m = serde_json::Map::new();
            for (k, val) in tbl {
                m.insert(k.clone(), toml_to_json(val));
            }
            Value::Object(m)
        }
    }
}

pub fn default_usage_path() -> PathBuf {
    if let Ok(p) = std::env::var("GEMINI_USAGE_FILE") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    PathBuf::from(crate::hugo_site::expanduser(
        "~/.cache/doc_curation/gemini_usage.json",
    ))
}

fn parse_hhmm(text: &str) -> Option<(u32, u32)> {
    let re = Regex::new(r"^\s*(\d{1,2}):(\d{2})\s*$").unwrap();
    let caps = re.captures(text)?;
    let hh: u32 = caps[1].parse().ok()?;
    let mm: u32 = caps[2].parse().ok()?;
    if hh <= 23 && mm <= 59 {
        Some((hh, mm))
    } else {
        None
    }
}

fn parse_hours_spec(spec: &str) -> Option<((u32, u32), (u32, u32))> {
    let (a, b) = spec.split_once('-')?;
    Some((parse_hhmm(a)?, parse_hhmm(b)?))
}

fn usable_hours_window(entry: &Value) -> Option<((u32, u32), (u32, u32))> {
    let obj = entry.as_object()?;
    let spec = obj
        .get("usable_hours")
        .and_then(|v| v.as_str())
        .or_else(|| {
            if obj.get("night_only").and_then(|v| v.as_bool()).unwrap_or(false) {
                Some(NIGHT_DEFAULT_HOURS)
            } else {
                None
            }
        })?;
    parse_hours_spec(spec)
}

fn in_hhmm_window(local_now: NaiveDateTime, window: ((u32, u32), (u32, u32))) -> (bool, NaiveDateTime) {
    let ((sh, sm), (eh, em)) = window;
    let cur_mins = local_now.hour() * 60 + local_now.minute();
    let start_mins = sh * 60 + sm;
    let end_mins = eh * 60 + em;
    let in_win = if start_mins <= end_mins {
        cur_mins >= start_mins && cur_mins < end_mins
    } else {
        cur_mins >= start_mins || cur_mins < end_mins
    };
    let mut next_local = local_now
        .date()
        .and_time(NaiveTime::from_hms_opt(sh, sm, 0).unwrap());
    if cur_mins >= start_mins {
        next_local += ChronoDuration::days(1);
    }
    (in_win, next_local)
}

pub fn last_pacific_midnight_utc(now: DateTime<Utc>) -> DateTime<Utc> {
    let off = pacific_offset_at(now);
    let pt_now = now.with_timezone(&off);
    let pt_mid = pt_now.date_naive().and_hms_opt(0, 0, 0).unwrap();
    off.from_local_datetime(&pt_mid)
        .earliest()
        .unwrap()
        .with_timezone(&Utc)
}

pub fn next_pacific_midnight_utc(now: DateTime<Utc>) -> DateTime<Utc> {
    let off = pacific_offset_at(now);
    let pt_now = now.with_timezone(&off);
    let pt_next = (pt_now.date_naive() + ChronoDuration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap();
    off.from_local_datetime(&pt_next)
        .earliest()
        .unwrap()
        .with_timezone(&Utc)
}

pub fn load_usage(usage_path: Option<&Path>) -> serde_json::Map<String, Value> {
    let fp = usage_path
        .map(PathBuf::from)
        .unwrap_or_else(default_usage_path);
    let Ok(raw) = fs::read_to_string(fp) else {
        return Default::default();
    };
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn save_usage(data: &serde_json::Map<String, Value>, usage_path: Option<&Path>) -> Result<(), String> {
    let fp = usage_path
        .map(PathBuf::from)
        .unwrap_or_else(default_usage_path);
    if let Some(p) = fp.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let tmp = fp.with_extension(format!("tmp.{}", std::process::id()));
    let txt = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    fs::write(&tmp, txt).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &fp).map_err(|e| e.to_string())
}

fn key_tier(entry: &Value) -> String {
    if let Some(obj) = entry.as_object() {
        if let Some(t) = obj.get("tier").and_then(|v| v.as_str()) {
            if !t.trim().is_empty() {
                return t.trim().to_lowercase();
            }
        }
        if obj.get("high_capacity").and_then(|v| v.as_bool()).unwrap_or(false) {
            return "pro".to_string();
        }
    }
    "free".to_string()
}

pub fn load_limits_table(keys_file: Option<&Path>) -> serde_json::Map<String, Value> {
    let default_fp = default_tokens_path();
    let fp = keys_file.unwrap_or(&default_fp);
    if !fp.is_file() {
        return Default::default();
    }
    let Ok(val) = get_toml_json_value("limits.gemini", Some(fp)) else {
        return Default::default();
    };
    val.as_object().cloned().unwrap_or_default()
}

fn resolve_tier_limit(
    entry: &Value,
    limit_name: &str,
    tier_limits: Option<&serde_json::Map<String, Value>>,
    model_id: Option<&str>,
) -> Option<i64> {
    let entry_field = match limit_name {
        "rpd" => "rpd_limit",
        "window_5h" => "window_5h_limit",
        "weekly" => "weekly_limit",
        _ => return None,
    };
    if let Some(v) = entry.get(entry_field).and_then(|x| x.as_i64()) {
        return Some(v);
    }
    let tier_tbl = tier_limits?.get(&key_tier(entry))?.as_object()?;
    if let Some(mid) = model_id {
        let norm = mid.strip_prefix("models/").unwrap_or(mid);
        let mut cands = vec![norm];
        if let Some(stripped) = norm.strip_suffix("-preview") {
            cands.push(stripped);
        }
        for c in cands {
            if let Some(v) = tier_tbl.get(c).and_then(|s| s.get(limit_name)).and_then(|x| x.as_i64()) {
                return Some(v);
            }
        }
    }
    tier_tbl.get(limit_name).and_then(|x| x.as_i64())
}

fn event_ts(ev: &Value) -> Option<&str> {
    match ev {
        Value::Object(m) => m.get("ts").and_then(|v| v.as_str()),
        Value::String(s) => Some(s.as_str()),
        _ => None,
    }
}

fn prune_events(events: &[Value], utc_now: DateTime<Utc>) -> Vec<Value> {
    let cutoff = utc_now - ChronoDuration::days(7);
    let mut kept = Vec::new();
    for ev in events {
        if let Some(ts) = event_ts(ev) {
            if let Some(dt) = parse_iso_z(ts) {
                if dt >= cutoff {
                    let stamp = dt
                        .with_timezone(&ist_offset())
                        .format("%Y-%m-%dT%H:%M:%S%:z")
                        .to_string();
                    if let Some(model) = ev.get("model").and_then(|v| v.as_str()) {
                        kept.push(json!({"ts": stamp, "model": model}));
                    } else {
                        kept.push(Value::String(stamp));
                    }
                }
            }
        }
    }
    kept
}

pub fn record_key_usage(
    key_id: &str,
    now_utc: Option<DateTime<Utc>>,
    model_id: Option<&str>,
    usage_path: Option<&Path>,
) -> Result<(), String> {
    let utc_now = now_utc.unwrap_or_else(Utc::now);
    let stamp = utc_now
        .with_timezone(&ist_offset())
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string();
    let ev = match model_id {
        Some(m) if !m.is_empty() => json!({"ts": stamp, "model": m.strip_prefix("models/").unwrap_or(m)}),
        _ => Value::String(stamp),
    };
    let _g = usage_lock().lock().unwrap();
    let mut data = load_usage(usage_path);
    let rec = data
        .entry(key_id.to_string())
        .or_insert_with(|| Value::Object(Default::default()));
    let obj = rec.as_object_mut().unwrap();
    let prev = obj
        .get("events")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut events = prune_events(&prev, utc_now);
    events.push(ev);
    obj.insert("events".into(), Value::Array(events));
    save_usage(&data, usage_path)
}

pub fn record_observed_limit(
    key_id: &str,
    err_text: &str,
    now_utc: Option<DateTime<Utc>>,
    usage_path: Option<&Path>,
    keys_file: Option<&Path>,
    entry: Option<&Value>,
    model_id: Option<&str>,
) {
    let utc_now = now_utc.unwrap_or_else(Utc::now);
    let err_limit = extract_limit_from_error(err_text);
    let err_model = extract_model_from_error(err_text, model_id);

    let limit_kind = if Regex::new(r"(?i)per[-_ ]?day|\brpd\b").unwrap().is_match(err_text) {
        "rpd"
    } else if Regex::new(r"(?i)weekly|7[-_ ]?day").unwrap().is_match(err_text) {
        "weekly"
    } else if Regex::new(r"(?i)5[-_ ]?h").unwrap().is_match(err_text) {
        "window_5h"
    } else {
        return;
    };

    let _g = usage_lock().lock().unwrap();
    let mut data = load_usage(usage_path);
    let rec = data
        .entry(key_id.to_string())
        .or_insert_with(|| Value::Object(Default::default()));
    let obj = rec.as_object_mut().unwrap();
    let prev = obj
        .get("events")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let events = prune_events(&prev, utc_now);
    let parsed_dts: Vec<DateTime<Utc>> = events
        .iter()
        .filter_map(|ev| event_ts(ev).and_then(parse_iso_z))
        .collect();
    obj.insert("events".into(), Value::Array(events));

    let val: Option<i64> = if let Some(el) = err_limit {
        Some(el)
    } else {
        match limit_kind {
            "rpd" => {
                let pt_mid = last_pacific_midnight_utc(utc_now);
                Some(parsed_dts.iter().filter(|&&dt| dt >= pt_mid).count() as i64)
            }
            "weekly" => Some(parsed_dts.len() as i64),
            _ => {
                let cut = utc_now - ChronoDuration::hours(5);
                Some(parsed_dts.iter().filter(|&&dt| dt >= cut).count() as i64)
            }
        }
    };

    if let Some(v) = val {
        if v > 0 || err_limit == Some(0) {
            let obs_key = match limit_kind {
                "rpd" => "observed_rpd_limit",
                "weekly" => "observed_weekly_limit",
                _ => "observed_5h_limit",
            };
            obj.insert(obs_key.into(), json!(v));
            let _ = save_usage(&data, usage_path);
            if let Some(kf) = keys_file {
                let tier = entry.map(key_tier).unwrap_or_else(|| "free".to_string());
                let _ = record_toml_limit(kf, &tier, limit_kind, v, err_model.as_deref());
            }
            return;
        }
    }
    let _ = save_usage(&data, usage_path);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usability {
    pub usable: bool,
    pub reason: Option<String>,
    pub retry_at_utc: Option<DateTime<Utc>>,
}

pub fn check_capacity_cap(
    key_id: &str,
    entry: &Value,
    now_utc: DateTime<Utc>,
    local_now: NaiveDateTime,
    usage_data: &serde_json::Map<String, Value>,
    tier_limits: &serde_json::Map<String, Value>,
    model_id: Option<&str>,
) -> (bool, Option<DateTime<Utc>>, Option<String>) {
    let Some(obj) = entry.as_object() else {
        return (false, None, None);
    };
    if key_id.is_empty() {
        return (false, None, None);
    }
    let has_cap_cfg = [
        "weekly_max_pct",
        "day_5h_max_pct",
        "night_5h_max_pct",
        "window_5h_max_pct",
        "rpd_max_pct",
    ]
    .iter()
    .any(|k| obj.contains_key(*k));
    let rpd_tier_val = resolve_tier_limit(entry, "rpd", Some(tier_limits), model_id);
    if !has_cap_cfg && rpd_tier_val != Some(0) {
        return (false, None, None);
    }

    let rec = usage_data.get(key_id).and_then(|v| v.as_object());
    let mut parsed_dts: Vec<DateTime<Utc>> = rec
        .and_then(|r| r.get("events"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|ev| event_ts(ev).and_then(parse_iso_z))
                .collect()
        })
        .unwrap_or_default();
    parsed_dts.sort();

    if let Some(wpct) = obj.get("weekly_max_pct").and_then(|v| v.as_f64()) {
        let w_lim = resolve_tier_limit(entry, "weekly", Some(tier_limits), model_id)
            .or_else(|| rec.and_then(|r| r.get("observed_weekly_limit")).and_then(|v| v.as_i64()));
        if let Some(cap) = effective_cap(w_lim, Some(wpct)) {
            let cut_7d = now_utc - ChronoDuration::days(7);
            let in_7d: Vec<DateTime<Utc>> = parsed_dts.iter().copied().filter(|&d| d >= cut_7d).collect();
            if (in_7d.len() as i64) >= cap {
                let retry_at = in_7d
                    .first()
                    .map(|&d| d + ChronoDuration::days(7))
                    .unwrap_or_else(|| now_utc + ChronoDuration::days(1));
                return (true, Some(retry_at), Some(format!("weekly cap {}/{cap}", in_7d.len())));
            }
        }
    }

    let day_win = obj
        .get("day_hours")
        .and_then(|v| v.as_str())
        .and_then(parse_hours_spec)
        .unwrap_or(((6, 0), (22, 0)));
    let (in_day, _) = in_hhmm_window(local_now, day_win);
    let pct_5h = if in_day {
        obj.get("day_5h_max_pct").and_then(|v| v.as_f64())
    } else {
        obj.get("night_5h_max_pct").and_then(|v| v.as_f64())
    }
    .or_else(|| obj.get("window_5h_max_pct").and_then(|v| v.as_f64()));

    if let Some(p5) = pct_5h {
        let lim_5h = resolve_tier_limit(entry, "window_5h", Some(tier_limits), model_id)
            .or_else(|| rec.and_then(|r| r.get("observed_5h_limit")).and_then(|v| v.as_i64()));
        if let Some(cap) = effective_cap(lim_5h, Some(p5)) {
            let cut_5h = now_utc - ChronoDuration::hours(5);
            let in_5h: Vec<DateTime<Utc>> = parsed_dts.iter().copied().filter(|&d| d >= cut_5h).collect();
            if (in_5h.len() as i64) >= cap {
                let retry_at = in_5h
                    .first()
                    .map(|&d| d + ChronoDuration::hours(5))
                    .unwrap_or_else(|| now_utc + ChronoDuration::hours(1));
                return (true, Some(retry_at), Some(format!("5h cap {}/{cap}", in_5h.len())));
            }
        }
    }

    if obj.contains_key("rpd_max_pct") || rpd_tier_val == Some(0) {
        let rpd_lim = rpd_tier_val
            .or_else(|| rec.and_then(|r| r.get("observed_rpd_limit")).and_then(|v| v.as_i64()));
        let pct = obj.get("rpd_max_pct").and_then(|v| v.as_f64()).unwrap_or(100.0);
        if let Some(cap) = effective_cap(rpd_lim, Some(pct)) {
            let pt_mid = last_pacific_midnight_utc(now_utc);
            let in_day_pt = parsed_dts.iter().filter(|&&d| d >= pt_mid).count() as i64;
            if in_day_pt >= cap {
                return (
                    true,
                    Some(next_pacific_midnight_utc(now_utc)),
                    Some(format!("RPD cap {in_day_pt}/{cap}")),
                );
            }
        }
    }

    (false, None, None)
}

pub fn key_usability(
    name: &str,
    entry: &Value,
    now_utc: DateTime<Utc>,
    local_now: NaiveDateTime,
    full_key_id: Option<&str>,
    usage_data: &serde_json::Map<String, Value>,
    tier_limits: &serde_json::Map<String, Value>,
    model_id: Option<&str>,
) -> Usability {
    if !entry.is_object() {
        return Usability {
            usable: true,
            reason: None,
            retry_at_utc: None,
        };
    }
    let st_str = entry.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let kind = status_kind(st_str);
    if kind == Some("dead") {
        return Usability {
            usable: false,
            reason: Some("dead".into()),
            retry_at_utc: None,
        };
    }

    if let Some(win) = usable_hours_window(entry) {
        let (in_win, next_local) = in_hhmm_window(local_now, win);
        if !in_win {
            let next_utc = chrono::Local
                .from_local_datetime(&next_local)
                .earliest()
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or(now_utc + ChronoDuration::hours(1));
            return Usability {
                usable: false,
                reason: Some("outside-hours".into()),
                retry_at_utc: Some(next_utc),
            };
        }
    }

    if kind.is_some() {
        let re = Regex::new(r"(?i)^\s*QUOTA EXCEEDED\s*-\s*(\S+)\s*$").unwrap();
        if let Some(caps) = re.captures(st_str) {
            if let Some(stamped) = parse_iso_z(&caps[1]) {
                let retry_after = entry
                    .get("retry_after")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(QUOTA_DEFAULT_COOLDOWN)
                    .max(0);
                let retry_at = stamped + ChronoDuration::seconds(retry_after);
                if now_utc < retry_at {
                    return Usability {
                        usable: false,
                        reason: Some("quota-cooling".into()),
                        retry_at_utc: Some(retry_at),
                    };
                }
            }
        }
    }

    let (capped, cap_retry, _) = check_capacity_cap(
        full_key_id.unwrap_or(name),
        entry,
        now_utc,
        local_now,
        usage_data,
        tier_limits,
        model_id,
    );
    if capped {
        return Usability {
            usable: false,
            reason: Some("capacity-cap".into()),
            retry_at_utc: cap_retry,
        };
    }

    Usability {
        usable: true,
        reason: None,
        retry_at_utc: None,
    }
}

pub fn get_retry_delay(err: &LlmError, default_delay: f64) -> f64 {
    if let Some(d) = extract_retry_delay_from_text(&err.message) {
        return d;
    }
    if let Some(ra) = err.retry_after {
        return ra;
    }
    default_delay
}

pub fn quota_cooldown_seconds(err: &LlmError) -> i64 {
    let delay = extract_retry_delay_from_text(&err.message).or(err.retry_after);
    if Regex::new(r"(?i)per[-_ ]?day|\brpd\b").unwrap().is_match(&err.message) {
        if let Some(d) = delay {
            if d > 0.0 && d <= 86400.0 {
                return (d as i64).max(1);
            }
        }
        return 86400;
    }
    delay.map(|d| (d as i64).max(1)).unwrap_or(QUOTA_DEFAULT_COOLDOWN)
}

pub fn call_with_keys<T, F>(
    api_key_path: &str,
    cred_path: Option<&Path>,
    usage_path: Option<&Path>,
    model_id: Option<&str>,
    max_attempts: Option<usize>,
    max_transient_retries: usize,
    mut func: F,
) -> Result<T, LlmError>
where
    F: FnMut(&str, Option<&Path>) -> Result<T, LlmError>,
{
    let default_kf = default_tokens_path();
    let keys_file = cred_path.unwrap_or(&default_kf);
    let raw_toml = get_toml_json_value(api_key_path, cred_path).map_err(LlmError::new)?;
    let table = raw_toml
        .as_object()
        .cloned()
        .filter(|m| !m.is_empty())
        .ok_or_else(|| LlmError::new(format!("No API keys found in {api_key_path}")))?;

    let now_utc = Utc::now();
    let local_now = chrono::Local::now().naive_local();
    let usage_data = load_usage(usage_path);
    let tier_limits = load_limits_table(Some(keys_file));

    let mut usable: Vec<String> = Vec::new();
    let mut flagged: HashSet<String> = HashSet::new();
    let mut cooling: Vec<(String, DateTime<Utc>)> = Vec::new();
    let mut outside_hours = Vec::new();
    let mut capacity_capped = Vec::new();

    for (name, entry) in &table {
        let full_id = format!("{api_key_path}.{name}");
        let st = entry.get("status").and_then(|v| v.as_str()).unwrap_or("");
        if status_kind(st).is_some() {
            flagged.insert(name.clone());
        }
        let u = key_usability(
            name,
            entry,
            now_utc,
            local_now,
            Some(&full_id),
            &usage_data,
            &tier_limits,
            model_id,
        );
        if u.usable {
            usable.push(name.clone());
        } else {
            match u.reason.as_deref() {
                Some("dead") => {}
                Some("outside-hours") => {
                    outside_hours.push((name.clone(), u.retry_at_utc));
                }
                Some("capacity-cap") => {
                    capacity_capped.push((name.clone(), u.retry_at_utc));
                }
                _ => {
                    if let Some(ra) = u.retry_at_utc {
                        cooling.push((name.clone(), ra));
                    }
                }
            }
        }
    }

    if usable.is_empty() && !cooling.is_empty() && cooling.len() == table.len() {
        return Err(LlmError::new(format!(
            "All Gemini API keys quota-exhausted under {api_key_path}"
        ))
        .with_status(429));
    }

    if usable.is_empty()
        && !cooling.is_empty()
        && outside_hours.is_empty()
        && capacity_capped.is_empty()
    {
        if let Some((soonest_name, soonest_at)) = cooling.iter().min_by_key(|x| x.1).cloned() {
            let wait = (soonest_at - Utc::now()).num_seconds() as f64;
            if wait <= MAX_QUOTA_WAIT {
                std::thread::sleep(Duration::from_secs_f64(wait.max(0.0)));
                let now2 = Utc::now() + ChronoDuration::seconds(5);
                usable = cooling
                    .iter()
                    .filter(|(_, ra)| now2 >= *ra)
                    .map(|(n, _)| n.clone())
                    .collect();
                if usable.is_empty() {
                    usable.push(soonest_name);
                }
            }
        }
    }

    if usable.is_empty() {
        let mut err = LlmError::new(format!("No usable Gemini API keys under {api_key_path}"));
        if !capacity_capped.is_empty() && outside_hours.is_empty() {
            err = err.with_status(429);
        }
        return Err(err);
    }

    let mut rng = rand::rng();
    let mut high_cap: Vec<String> = usable
        .iter()
        .filter(|n| table.get(*n).and_then(|e| e.get("high_capacity")).and_then(|v| v.as_bool()).unwrap_or(false))
        .cloned()
        .collect();
    let (ordered_keys, mut idx) = if !high_cap.is_empty() {
        let mut regular: Vec<String> = usable
            .into_iter()
            .filter(|n| !high_cap.contains(n))
            .collect();
        high_cap.shuffle(&mut rng);
        regular.shuffle(&mut rng);
        high_cap.extend(regular);
        (high_cap, 0usize)
    } else {
        let start = rng.random_range(0..usable.len());
        (usable, start)
    };

    let attempts = max_attempts.unwrap_or(ordered_keys.len());
    let mut banned = HashSet::new();
    let mut quota_banned = HashSet::new();

    for attempt in 0..attempts {
        while banned.contains(&ordered_keys[idx % ordered_keys.len()]) {
            idx += 1;
            if banned.len() >= ordered_keys.len() {
                return Err(LlmError::new("All API keys banned for rest of run").with_status(429));
            }
        }
        let key_name = ordered_keys[idx % ordered_keys.len()].clone();
        let full_key = format!("{api_key_path}.{key_name}");

        for t_attempt in 0..=max_transient_retries {
            match func(&full_key, cred_path) {
                Ok(res) => {
                    let _ = record_key_usage(&full_key, None, model_id, usage_path);
                    if flagged.contains(&key_name) {
                        let _ = mark_key_status(keys_file, api_key_path, &key_name, None, None, &ist_now_iso());
                    }
                    return Ok(res);
                }
                Err(e) => {
                    if e.is_dead_credential() {
                        banned.insert(key_name.clone());
                        let _ = mark_key_status(keys_file, api_key_path, &key_name, Some("DEAD"), None, &ist_now_iso());
                        if banned.len() >= ordered_keys.len() {
                            return Err(LlmError::new(format!("All API keys dead/banned: {}", e.message)));
                        }
                        break;
                    }
                    if e.rotate_without_persist {
                        banned.insert(key_name.clone());
                        if banned.len() >= ordered_keys.len() {
                            return Err(e);
                        }
                        break;
                    }
                    if !e.is_retryable() {
                        return Err(e);
                    }
                    if e.should_rotate_key() {
                        banned.insert(key_name.clone());
                        quota_banned.insert(key_name.clone());
                        record_observed_limit(
                            &full_key,
                            &e.message,
                            None,
                            usage_path,
                            Some(keys_file),
                            table.get(&key_name),
                            model_id,
                        );
                        let _ = mark_key_status(
                            keys_file,
                            api_key_path,
                            &key_name,
                            Some("QUOTA EXCEEDED"),
                            Some(quota_cooldown_seconds(&e)),
                            &ist_now_iso(),
                        );
                        if banned.len() >= ordered_keys.len() {
                            return Err(LlmError::new(format!("All API keys quota-exhausted: {}", e.message)).with_status(429));
                        }
                        let base_d = (1u64 << attempt.min(3)).min(5) as f64;
                        let delay = get_retry_delay(&e, base_d).min(5.0);
                        std::thread::sleep(Duration::from_secs_f64(delay.max(0.0)));
                        break;
                    }
                    if t_attempt >= max_transient_retries {
                        let base_d = ((1u64 << attempt.min(8)).min(300)) as f64;
                        let delay = get_retry_delay(&e, base_d);
                        std::thread::sleep(Duration::from_secs_f64(delay.max(0.0)));
                        break;
                    }
                    let base_d = (5u64 * (1u64 << t_attempt.min(6))).min(300) as f64;
                    let delay = get_retry_delay(&e, base_d) + rng.random_range(0.0..1.0);
                    std::thread::sleep(Duration::from_secs_f64(delay.max(0.0)));
                }
            }
        }
        idx += 1;
    }
    let _ = quota_banned;
    Err(LlmError::new(format!("Failed after {attempts} attempts")).with_status(429))
}

pub(crate) fn part_to_gemini_json(part: &LlmPart) -> Value {
    match part {
        LlmPart::Text(t) => json!({"text": t}),
        LlmPart::FileRef { uri, mime_type, .. } => json!({
            "file_data": {
                "mime_type": mime_type,
                "file_uri": uri,
            }
        }),
        LlmPart::InlineBase64 { media_type, data } => json!({
            "inline_data": {
                "mime_type": media_type,
                "data": data,
            }
        }),
    }
}

pub(crate) fn call_gemini_generate_with_config(
    api_key: &str,
    model: &str,
    system_instruction: Option<&str>,
    contents: &[Value],
    generation_config: Option<&Value>,
) -> Result<(String, BTreeMap<String, Value>), LlmError> {
    let model_name = model.strip_prefix("models/").unwrap_or(model);
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model_name}:generateContent?key={api_key}"
    );
    let mut body = json!({ "contents": contents });
    if let Some(sys) = system_instruction {
        if !sys.is_empty() {
            body.as_object_mut().unwrap().insert(
                "system_instruction".into(),
                json!({"parts": [{"text": sys}]}),
            );
        }
    }
    if let Some(cfg) = generation_config {
        body.as_object_mut()
            .unwrap()
            .insert("generationConfig".into(), cfg.clone());
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .build()
        .map_err(|e| LlmError::new(e.to_string()))?;
    let resp = client.post(&url).json(&body).send().map_err(|e| {
        let mut err = LlmError::new(e.to_string());
        if e.is_timeout() {
            err.is_timeout = true;
        }
        err
    })?;
    let status = resp.status().as_u16();
    let txt = resp.text().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(LlmError::new(format!("Gemini HTTP {status}: {txt}")).with_status(status));
    }
    let v: Value = serde_json::from_str(&txt).map_err(|e| LlmError::new(e.to_string()))?;
    let mut out = String::new();
    if let Some(parts) = v
        .pointer("/candidates/0/content/parts")
        .and_then(|x| x.as_array())
    {
        for p in parts {
            if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                out.push_str(t);
            }
        }
    }
    let mut meta = BTreeMap::new();
    if let Some(obj) = v.as_object() {
        for (k, val) in obj {
            meta.insert(k.clone(), val.clone());
        }
    }
    Ok((out, meta))
}

fn call_gemini_generate(
    api_key: &str,
    model: &str,
    system_instruction: Option<&str>,
    contents: &[Value],
) -> Result<(String, BTreeMap<String, Value>), LlmError> {
    call_gemini_generate_with_config(api_key, model, system_instruction, contents, None)
}

pub struct GeminiChat {
    api_key: String,
    system: String,
    model: String,
    history: Vec<Value>,
    metadata: BTreeMap<String, Value>,
}

impl LlmChat for GeminiChat {
    fn send_text(&mut self, text: &str) -> Result<String, LlmError> {
        self.send_parts(&[LlmPart::Text(text.to_string())])
    }

    fn send_parts(&mut self, parts: &[LlmPart]) -> Result<String, LlmError> {
        let json_parts: Vec<Value> = parts.iter().map(part_to_gemini_json).collect();
        self.history
            .push(json!({"role": "user", "parts": json_parts}));
        let (reply, meta) =
            call_gemini_generate(&self.api_key, &self.model, Some(&self.system), &self.history)?;
        self.metadata = meta;
        self.history
            .push(json!({"role": "model", "parts": [{"text": reply}]}));
        Ok(reply)
    }

    fn last_metadata(&self) -> BTreeMap<String, Value> {
        self.metadata.clone()
    }
}

pub struct GeminiBackend {
    pub api_key_path: String,
    pub model: String,
    pub cred_path: Option<String>,
}

impl GeminiBackend {
    pub fn new(api_key_path: Option<&str>, model_id: Option<&str>, cred_path: Option<&str>) -> Self {
        Self {
            api_key_path: api_key_path.unwrap_or("gemini.vv").to_string(),
            model: model_id.unwrap_or(DEFAULT_MODEL).to_string(),
            cred_path: cred_path.map(|s| s.to_string()),
        }
    }

    pub fn resolve_api_key(&self) -> Result<String, LlmError> {
        let path_opt = self.cred_path.as_deref().map(Path::new);
        let val = get_toml_json_value(&self.api_key_path, path_opt).map_err(LlmError::new)?;
        resolve_secret(&val).ok_or_else(|| {
            LlmError::new(format!("No Gemini API key at {}", self.api_key_path)).with_status(401)
        })
    }
}

impl LlmBackend for GeminiBackend {
    fn default_model(&self) -> &str {
        DEFAULT_MODEL
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn provider_tag(&self) -> &str {
        "Gemini"
    }

    fn new_chat(
        &self,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<Box<dyn LlmChat>, LlmError> {
        let api_key = self.resolve_api_key()?;
        Ok(Box::new(GeminiChat {
            api_key,
            system: system_prompt.to_string(),
            model: model_id.unwrap_or(&self.model).to_string(),
            history: Vec::new(),
            metadata: BTreeMap::new(),
        }))
    }

    fn upload_file(&self, path: &Path) -> Result<LlmPart, LlmError> {
        let api_key = self.resolve_api_key()?;
        let bytes = fs::read(path).map_err(|e| LlmError::new(e.to_string()))?;
        let mime_type = match path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .as_deref()
        {
            Some("pdf") => "application/pdf",
            Some("png") => "image/png",
            Some("jpg") | Some("jpeg") => "image/jpeg",
            Some("txt") | Some("md") => "text/plain",
            _ => "application/octet-stream",
        };
        let display_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("upload");
        let client = Client::builder()
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .build()
            .map_err(|e| LlmError::new(e.to_string()))?;

        // Resumable upload protocol (start + upload)
        let start_resp = client
            .post(format!(
                "https://generativelanguage.googleapis.com/upload/v1beta/files?key={api_key}"
            ))
            .header("X-Goog-Upload-Protocol", "resumable")
            .header("X-Goog-Upload-Command", "start")
            .header("X-Goog-Upload-Header-Content-Length", bytes.len().to_string())
            .header("X-Goog-Upload-Header-Content-Type", mime_type)
            .json(&json!({"file": {"display_name": display_name}}))
            .send()
            .map_err(|e| LlmError::new(e.to_string()))?;
        let upload_url = start_resp
            .headers()
            .get("x-goog-upload-url")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| LlmError::new("Missing x-goog-upload-url from Gemini Files API"))?
            .to_string();

        let fin_resp = client
            .post(&upload_url)
            .header("X-Goog-Upload-Offset", "0")
            .header("X-Goog-Upload-Command", "upload, finalize")
            .body(bytes)
            .send()
            .map_err(|e| LlmError::new(e.to_string()))?;
        let status = fin_resp.status().as_u16();
        let txt = fin_resp.text().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(LlmError::new(format!("Gemini file upload HTTP {status}: {txt}")).with_status(status));
        }
        let v: Value = serde_json::from_str(&txt).map_err(|e| LlmError::new(e.to_string()))?;
        let uri = v
            .pointer("/file/uri")
            .and_then(|x| x.as_str())
            .ok_or_else(|| LlmError::new("Missing file.uri in Gemini upload response"))?
            .to_string();
        Ok(LlmPart::FileRef {
            uri,
            mime_type: mime_type.to_string(),
            local_path: Some(path.to_string_lossy().into_owned()),
        })
    }

    fn generate_content(
        &self,
        contents: &[LlmPart],
        model_id: Option<&str>,
    ) -> Result<(String, BTreeMap<String, Value>), LlmError> {
        let api_key = self.resolve_api_key()?;
        let model = model_id.unwrap_or(&self.model);
        let json_parts: Vec<Value> = contents.iter().map(part_to_gemini_json).collect();
        call_gemini_generate(&api_key, model, None, &[json!({"role": "user", "parts": json_parts})])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quota_ban_rotates_and_all_exhausted() {
        let tmp = tempfile::tempdir().unwrap();
        let kf = tmp.path().join("keys.toml");
        fs::write(&kf, "[gemini_friends]\nk1 = \"secret1\"\nk2 = \"secret2\"\n").unwrap();
        let uf = tmp.path().join("usage.json");

        let mut calls = Vec::new();
        let res = call_with_keys(
            "gemini_friends",
            Some(&kf),
            Some(&uf),
            None,
            None,
            0,
            |key, _| {
                calls.push(key.to_string());
                if key.ends_with(".k1") {
                    Err(LlmError::new("429 RESOURCE_EXHAUSTED: GeneraterequestsPerDay, 'retryDelay': '20920s'").with_status(429))
                } else {
                    Ok("ok")
                }
            },
        )
        .unwrap();
        assert_eq!(res, "ok");
        assert!(calls.len() <= 2);

        let kf1 = tmp.path().join("keys1.toml");
        fs::write(&kf1, "[gemini_friends]\nk1 = \"secret1\"\n").unwrap();
        let err = call_with_keys::<(), _>(
            "gemini_friends",
            Some(&kf1),
            Some(&uf),
            None,
            None,
            0,
            |_, _| Err(LlmError::new("429 RESOURCE_EXHAUSTED: quota exceeded, 'retryDelay': '20920s'").with_status(429)),
        )
        .unwrap_err();
        assert_eq!(err.status_code, Some(429));
    }

    #[test]
    fn test_usable_hours_and_capacity_caps() {
        let pro_entry = json!({"key": "s_pro", "high_capacity": true, "usable_hours": "22:00-06:00"});
        let day_local = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap().and_hms_opt(14, 0, 0).unwrap();
        let night_local = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap().and_hms_opt(23, 30, 0).unwrap();
        let early_local = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_hms_opt(2, 15, 0).unwrap();
        let empty = serde_json::Map::new();
        let now_utc = Utc::now();

        let u_day = key_usability("night_pro", &pro_entry, now_utc, day_local, None, &empty, &empty, None);
        assert!(!u_day.usable);
        assert_eq!(u_day.reason.as_deref(), Some("outside-hours"));

        let u_night = key_usability("night_pro", &pro_entry, now_utc, night_local, None, &empty, &empty, None);
        assert!(u_night.usable);

        let u_early = key_usability("night_pro", &pro_entry, now_utc, early_local, None, &empty, &empty, None);
        assert!(u_early.usable);
    }

    #[test]
    fn test_capacity_caps_and_observed_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let uf = tmp.path().join("usage.json");
        let kf = tmp.path().join("tokens.toml");
        fs::write(
            &kf,
            "[gemini]\n\
            vv = {key = \"s_vv\", tier = \"free\", rpd_max_pct = 90}\n\
            pro_k = {key = \"s_pro\", tier = \"pro\", high_capacity = true, day_5h_max_pct = 80, weekly_max_pct = 80}\n\n\
            [limits.gemini.free]\n\
            rpd = 20\n\
            \"gemini-3-flash\" = {rpd = 20}\n\
            \"gemini-3.1-pro-preview\" = {rpd = 0}\n\n\
            [limits.gemini.pro]\n\
            window_5h = 10\n\
            weekly = 25\n",
        )
        .unwrap();

        let pt_now = Utc.with_ymd_and_hms(2026, 12, 3, 18, 0, 0).unwrap();
        for m in 0..18 {
            record_key_usage(
                "gemini.vv",
                Some(pt_now - ChronoDuration::minutes(m + 1)),
                Some("gemini-3-flash-preview"),
                Some(&uf),
            )
            .unwrap();
        }
        let tier_limits = load_limits_table(Some(&kf));
        let usage_data = load_usage(Some(&uf));
        let vv_entry = json!({"key": "s_vv", "tier": "free", "rpd_max_pct": 90});
        let u1 = key_usability(
            "vv",
            &vv_entry,
            pt_now,
            pt_now.naive_local(),
            Some("gemini.vv"),
            &usage_data,
            &tier_limits,
            Some("gemini-3-flash-preview"),
        );
        assert!(!u1.usable);
        assert_eq!(u1.reason.as_deref(), Some("capacity-cap"));

        let pro_entry = json!({"key": "s_pro", "tier": "pro", "high_capacity": true, "day_5h_max_pct": 80, "weekly_max_pct": 80});
        let err = LlmError::new("429 RESOURCE_EXHAUSTED: GenerateRequestsPerDay, 'quotaValue': '20', 'model': 'gemini-3-flash', 'retryDelay': '58629s'");
        assert_eq!(quota_cooldown_seconds(&err), 58629);
        record_observed_limit(
            "gemini.pro_k",
            &err.message,
            Some(pt_now),
            Some(&uf),
            Some(&kf),
            Some(&pro_entry),
            None,
        );
        let parsed: toml::Table = fs::read_to_string(&kf).unwrap().parse().unwrap();
        assert_eq!(
            parsed["limits"]["gemini"]["pro"]["gemini-3-flash"]["rpd"].as_integer(),
            Some(20)
        );
    }
}
