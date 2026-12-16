//! Low-level helpers to call the legacy `pdf-lib` Apps Script / Google Sheets APIs,
//! delegating local `map.tsv` operations to `tsv_store`.

use crate::hugo_site::catalog_tsv::{get_catalog_source_path, TsvRow};
use crate::hugo_site::expanduser;
use crate::hugo_site::search_console::load_access_token;
use crate::hugo_site::tsv_store::{self, default_pdf_lib_dir};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const FALLBACK_SCRIPT_URL: &str =
  "https://script.google.com/macros/s/AKfycbxN0DMuFrQRspr1fLMkAiN9-dgllGUQBRaRIaWvAgJcBb6iEVJQt1kRvOo10OBAbWdK/exec";
pub const DEFAULT_GOOGLE_KEY: &str =
  "~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json";
pub const MAP_TAB_NAME: &str = "map";
pub const FALLBACK_SPREADSHEET_ID: &str = "1YTU1e2CIeUXqsu06z_pfugpt3lkMeXeZLbLauOtksCQ";

pub fn default_script_url(browse_html: Option<&Path>) -> String {
  if let Ok(env_val) = std::env::var("PDF_LIB_SCRIPT_URL") {
    let t = env_val.trim();
    if !t.is_empty() {
      return t.to_string();
    }
  }
  let bh = browse_html
    .map(Path::to_path_buf)
    .unwrap_or_else(|| default_pdf_lib_dir().join("browse.html"));
  if let Ok(text) = fs::read_to_string(&bh) {
    let re = Regex::new(r"https://script\.google\.com/macros/s/[A-Za-z0-9_-]+/exec").unwrap();
    if let Some(m) = re.find(&text) {
      return m.as_str().to_string();
    }
  }
  FALLBACK_SCRIPT_URL.to_string()
}

pub fn default_spreadsheet_id() -> String {
  if let Ok(env_val) = std::env::var("PDF_LIB_SPREADSHEET_ID") {
    let t = env_val.trim();
    if !t.is_empty() {
      return t.to_string();
    }
  }
  FALLBACK_SPREADSHEET_ID.to_string()
}

pub fn parse_appscript_text(txt: &str) -> Result<Value, String> {
  let trimmed = txt.trim();
  let no_guard = trimmed
    .strip_prefix("/*O_o*/")
    .map(|s| s.trim_start_matches('\n'))
    .unwrap_or(trimmed);
  let jsonp_re = Regex::new(r"(?s)^[a-zA-Z_$][\w$]*\s*\((.*)\)\s*;?$").unwrap();
  let json_str = jsonp_re
    .captures(no_guard)
    .and_then(|c| c.get(1).map(|m| m.as_str()))
    .unwrap_or(no_guard);
  serde_json::from_str(json_str).map_err(|e| format!("Invalid Apps Script JSON: {e}"))
}

pub fn get_sheet(url: Option<&str>, tsv_path: Option<&Path>, timeout_secs: u64) -> Result<Value, String> {
  let Some(u) = url else {
    let res = tsv_store::read_tsv(tsv_path)?;
    return serde_json::to_value(res).map_err(|e| e.to_string());
  };
  let agent = ureq::AgentBuilder::new()
    .timeout(Duration::from_secs(timeout_secs))
    .build();
  let resp = agent
    .get(u)
    .set("User-Agent", "Mozilla/5.0 pdf-lib-client")
    .call()
    .map_err(|e| format!("Apps Script GET {u} failed: {e}"))?;
  let body = resp.into_string().map_err(|e| e.to_string())?;
  parse_appscript_text(&body)
}

pub fn post_appscript(url: Option<&str>, payload: &Value, timeout_secs: u64) -> Result<Value, String> {
  let target = url
    .map(str::to_string)
    .unwrap_or_else(|| default_script_url(None));
  let agent = ureq::AgentBuilder::new()
    .timeout(Duration::from_secs(timeout_secs))
    .build();
  let resp = agent
    .post(&target)
    .set("Content-Type", "text/plain;charset=UTF-8")
    .send_string(&payload.to_string())
    .map_err(|e| format!("Apps Script POST {target} failed: {e}"))?;
  let body = resp.into_string().map_err(|e| e.to_string())?;
  parse_appscript_text(&body)
}

pub fn post_append_rows(
  url: Option<&str>,
  rows: &[TsvRow],
  tsv_path: Option<&Path>,
  timeout_secs: u64,
) -> Result<Value, String> {
  let Some(u) = url else {
    let res = tsv_store::append_rows(rows, tsv_path, "add", false)?;
    return serde_json::to_value(res).map_err(|e| e.to_string());
  };
  let normed: Vec<TsvRow> = rows
    .iter()
    .map(|r| {
      let mut m = r.clone();
      let sp = m.get("source_path").map(String::as_str).unwrap_or("");
      m.insert("source_path".to_string(), get_catalog_source_path(sp));
      m
    })
    .collect();
  post_appscript(
    Some(u),
    &json!({ "action": "appendRows", "rows": normed }),
    timeout_secs,
  )
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DeleteRange {
  #[serde(rename = "sheetId")]
  pub sheet_id: i64,
  pub dimension: String,
  #[serde(rename = "startIndex")]
  pub start_index: i64,
  #[serde(rename = "endIndex")]
  pub end_index: i64,
}

pub fn rows_to_delete_requests(sheet_id: i64, rows: &[i64]) -> Vec<Value> {
  let sorted: Vec<i64> = rows.iter().copied().collect::<BTreeSet<_>>().into_iter().collect();
  let mut runs: Vec<(i64, i64)> = Vec::new();
  for r in sorted {
    if let Some(last) = runs.last_mut() {
      if r == last.1 {
        last.1 = r + 1;
        continue;
      }
    }
    runs.push((r, r + 1));
  }
  runs.reverse();
  runs
    .into_iter()
    .map(|(start, end)| {
      json!({
        "deleteDimension": {
          "range": {
            "sheetId": sheet_id,
            "dimension": "ROWS",
            "startIndex": start - 1,
            "endIndex": end - 1,
          }
        }
      })
    })
    .collect()
}

pub fn delete_sheet_rows(
  row_numbers: &[i64],
  spreadsheet_id: Option<&str>,
  tab: &str,
  google_key: Option<&Path>,
  dry_run: bool,
) -> Result<Value, String> {
  let rows: Vec<i64> = row_numbers
    .iter()
    .copied()
    .collect::<BTreeSet<_>>()
    .into_iter()
    .collect();
  if rows.iter().any(|&r| r < 2) {
    return Err("refusing to delete the header row (row 1)".to_string());
  }
  if dry_run {
    return Ok(json!({ "ok": true, "dry_run": true, "rows": rows }));
  }
  if rows.is_empty() {
    return Ok(json!({ "ok": true, "deleted": 0 }));
  }
  let sid = spreadsheet_id
    .map(str::to_string)
    .unwrap_or_else(default_spreadsheet_id);
  let key = google_key
    .map(Path::to_path_buf)
    .unwrap_or_else(|| PathBuf::from(expanduser(DEFAULT_GOOGLE_KEY)));
  let tok_file = key.parent().unwrap_or_else(|| Path::new(".")).join("tokens.json");
  let token = load_access_token(&tok_file)?;

  let agent = ureq::AgentBuilder::new()
    .timeout(Duration::from_secs(30))
    .build();
  let meta_url = format!(
    "https://sheets.googleapis.com/v4/spreadsheets/{sid}?fields=sheets.properties"
  );
  let meta_resp = agent
    .get(&meta_url)
    .set("Authorization", &format!("Bearer {token}"))
    .call()
    .map_err(|e| format!("Sheets get metadata failed: {e}"))?;
  let meta: Value = serde_json::from_str(&meta_resp.into_string().map_err(|e| e.to_string())?)
    .map_err(|e| e.to_string())?;
  let sheet_id = meta
    .get("sheets")
    .and_then(Value::as_array)
    .and_then(|arr| {
      arr.iter().find_map(|s| {
        let p = s.get("properties")?;
        if p.get("title")?.as_str()? == tab {
          p.get("sheetId")?.as_i64()
        } else {
          None
        }
      })
    })
    .ok_or_else(|| format!("tab \"{tab}\" not found in spreadsheet {sid}"))?;

  let reqs = rows_to_delete_requests(sheet_id, &rows);
  let batch_url = format!("https://sheets.googleapis.com/v4/spreadsheets/{sid}:batchUpdate");
  let resp = agent
    .post(&batch_url)
    .set("Authorization", &format!("Bearer {token}"))
    .set("Content-Type", "application/json")
    .send_string(&json!({ "requests": reqs }).to_string())
    .map_err(|e| format!("Sheets batchUpdate delete failed: {e}"))?;
  let rval: Value = serde_json::from_str(&resp.into_string().map_err(|e| e.to_string())?)
    .map_err(|e| e.to_string())?;
  let replies = rval
    .get("replies")
    .and_then(Value::as_array)
    .map(|a| a.len())
    .unwrap_or(0);
  Ok(json!({ "ok": true, "deleted": rows.len(), "replies": replies }))
}

pub fn update_site_paths_on_sheet(
  updates: &HashMap<String, String>,
  sheet: &Value,
  tab: &str,
  site_path_col: &str,
) -> Result<(Vec<Value>, Vec<String>), String> {
  let norm_updates: BTreeMap<String, String> = updates
    .iter()
    .map(|(k, v)| (get_catalog_source_path(k), v.clone()))
    .collect();
  let mut rows_by_path: HashMap<String, Vec<&Value>> = HashMap::new();
  if let Some(arr) = sheet.get("rows").and_then(Value::as_array) {
    for r in arr {
      if let Some(sp) = r.get("source_path").and_then(Value::as_str) {
        if !sp.is_empty() {
          rows_by_path.entry(sp.to_string()).or_default().push(r);
        }
      }
    }
  }
  let mut data = Vec::new();
  let mut missing = Vec::new();
  for (sp, new_url) in norm_updates {
    let Some(matched) = rows_by_path.get(&sp) else {
      missing.push(sp);
      continue;
    };
    for r in matched {
      let row_num = r
        .get("__row")
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .unwrap_or(0);
      if row_num < 2 {
        return Err("refusing to update header row (row 1)".to_string());
      }
      let cur = r.get("site_path").and_then(Value::as_str).unwrap_or("");
      if cur != new_url {
        data.push(json!({
          "range": format!("{tab}!{site_path_col}{row_num}"),
          "values": [[new_url]],
        }));
      }
    }
  }
  Ok((data, missing))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_rows_to_delete_requests_merges_and_runs_bottom_up() {
    let reqs = rows_to_delete_requests(123, &[2, 3, 4, 10, 4102, 4104, 4103]);
    let ranges: Vec<(i64, i64)> = reqs
      .iter()
      .map(|r| {
        let rng = &r["deleteDimension"]["range"];
        assert_eq!(rng["sheetId"], 123);
        assert_eq!(rng["dimension"], "ROWS");
        (rng["startIndex"].as_i64().unwrap(), rng["endIndex"].as_i64().unwrap())
      })
      .collect();
    assert_eq!(ranges, vec![(4101, 4104), (9, 10), (1, 4)]);
    assert!(rows_to_delete_requests(123, &[]).is_empty());
  }

  #[test]
  fn test_delete_sheet_rows_refuses_header_and_supports_dry_run() {
    assert!(delete_sheet_rows(&[1, 5], None, MAP_TAB_NAME, None, true).is_err());
    let res = delete_sheet_rows(&[5, 5, 6], None, MAP_TAB_NAME, None, true).unwrap();
    assert_eq!(res, json!({ "ok": true, "dry_run": true, "rows": [5, 6] }));
  }

  #[test]
  fn test_update_site_paths_header_guard() {
    let fake_sheet = json!({
      "ok": true,
      "rows": [
        {"source_path": "indike:a.b", "site_path": "https://vishvasa.github.io/old/", "__row": 10},
        {"source_path": "indike:c.d", "site_path": "https://vishvasa.github.io/same/", "__row": 11},
      ]
    });
    let mut upd = HashMap::new();
    upd.insert(
      "https://indike.org/pramana/a.b".to_string(),
      "https://vishvasa.github.io/new/".to_string(),
    );
    upd.insert(
      "indike:c.d".to_string(),
      "https://vishvasa.github.io/same/".to_string(),
    );
    upd.insert(
      "indike:missing.node".to_string(),
      "https://vishvasa.github.io/x/".to_string(),
    );
    let (data, missing) = update_site_paths_on_sheet(&upd, &fake_sheet, "map", "C").unwrap();
    assert_eq!(missing, vec!["indike:missing.node"]);
    assert_eq!(
      data,
      vec![json!({"range": "map!C10", "values": [["https://vishvasa.github.io/new/"]]})]
    );

    let bad_sheet = json!({"ok": true, "rows": [{"source_path": "indike:hdr", "site_path": "old", "__row": 1}]});
    let mut bad_upd = HashMap::new();
    bad_upd.insert("indike:hdr".to_string(), "https://vishvasa.github.io/x/".to_string());
    assert!(update_site_paths_on_sheet(&bad_upd, &bad_sheet, "map", "C").is_err());
  }

  #[test]
  fn test_parse_appscript_jsonp_and_xssi() {
    let v = parse_appscript_text("/*O_o*/\ncb({\"ok\": true});").unwrap();
    assert_eq!(v["ok"], true);
  }
}
