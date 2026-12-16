//! Report Antigravity (`opencode-antigravity-auth`) quota for configured OpenCode accounts.
//!
//! Reads the local OpenCode Antigravity accounts/config and invokes the installed
//! `opencode-antigravity-auth` plugin's quota checker via Node so endpoints,
//! headers, and token refresh stay aligned with the installed plugin.
//! Never prints refresh tokens or other secrets.

use chrono::{DateTime, Local, Utc};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SENSITIVE_KEYS: &[&str] = &[
  "refreshToken",
  "accessToken",
  "idToken",
  "token",
  "secret",
  "password",
];

const NODE_QUOTA_SCRIPT: &str = r#"
import fs from "node:fs";
const modPath = process.argv[1];
const { checkAccountsQuota } = await import(modPath);
const input = JSON.parse(fs.readFileSync(0, "utf8"));
const results = await checkAccountsQuota(input.accounts || [], {}, "google");

// The plugin's checker only exposes one (tightest-window) fraction per group. The
// retrieveUserQuotaSummary endpoint reports the separate 5-hour and weekly windows.
const pluginDir = new URL(".", "file://" + modPath).href;
try {
  const { refreshAccessToken } = await import(new URL("token.js", pluginDir).href);
  const { ensureProjectContext } = await import(new URL("project.js", pluginDir).href);
  const { formatRefreshParts } = await import(new URL("auth.js", pluginDir).href);
  const constants = await import(new URL("../constants.js", pluginDir).href);
  for (const r of results) {
    if (r.status !== "ok") continue;
    try {
      const acct = { ...(input.accounts || [])[r.index], ...(r.updatedAccount || {}) };
      let auth = {
        type: "oauth",
        refresh: formatRefreshParts({
          refreshToken: acct.refreshToken,
          projectId: acct.projectId,
          managedProjectId: acct.managedProjectId,
        }),
      };
      auth = await refreshAccessToken(auth, {}, "google");
      const ctx = await ensureProjectContext(auth);
      const resp = await fetch(
        `${constants.ANTIGRAVITY_ENDPOINT_PROD}/v1internal:retrieveUserQuotaSummary`,
        {
          method: "POST",
          headers: {
            Authorization: `Bearer ${ctx.auth.access}`,
            "Content-Type": "application/json",
            "User-Agent": constants.getAntigravityUserAgent(),
          },
          body: JSON.stringify({ project: ctx.effectiveProjectId }),
        },
      );
      if (!resp.ok) throw new Error(`retrieveUserQuotaSummary ${resp.status}`);
      const body = await resp.json();
      r.quotaSummary = {
        groups: (body.groups || []).map((g) => ({
          displayName: g.displayName,
          description: g.description,
          buckets: (g.buckets || []).map((b) => ({
            bucketId: b.bucketId,
            window: b.window,
            displayName: b.displayName,
            remainingFraction: b.remainingFraction,
            resetTime: b.resetTime,
            description: b.description,
          })),
        })),
      };
    } catch (e) {
      r.quotaSummaryError = e instanceof Error ? e.message : String(e);
    }
  }
} catch (e) {
  for (const r of results) if (r.status === "ok") r.quotaSummaryError = String(e);
}
console.log(JSON.stringify(results));
"#;

pub fn home_dir() -> Result<PathBuf, String> {
  env::var_os("HOME")
    .filter(|v| !v.is_empty())
    .map(PathBuf::from)
    .ok_or_else(|| "HOME environment variable is not set".to_string())
}

pub fn default_accounts_path() -> Result<PathBuf, String> {
  Ok(home_dir()?.join(".config/opencode/antigravity-accounts.json"))
}

pub fn default_config_path() -> Result<PathBuf, String> {
  Ok(home_dir()?.join(".config/opencode/antigravity.json"))
}

pub fn default_plugin_cache_dir() -> Result<PathBuf, String> {
  Ok(home_dir()?.join(".cache/opencode/npm/opencode-antigravity-auth@latest"))
}

/// Locate the newest installed `opencode-antigravity-auth` `quota.js` module under `plugin_cache_dir`.
pub fn find_quota_module(plugin_cache_dir: &Path) -> Result<PathBuf, String> {
  let entries = fs::read_dir(plugin_cache_dir).map_err(|_| {
    "opencode-antigravity-auth quota module not found. \
     Is the opencode-antigravity-auth plugin installed in OpenCode?"
      .to_string()
  })?;

  let mut matches: Vec<PathBuf> = Vec::new();
  for entry in entries.flatten() {
    let candidate = entry
      .path()
      .join("node_modules/opencode-antigravity-auth/dist/src/plugin/quota.js");
    if candidate.is_file() {
      matches.push(candidate);
    }
  }
  matches.sort();
  matches.pop().ok_or_else(|| {
    "opencode-antigravity-auth quota module not found. \
     Is the opencode-antigravity-auth plugin installed in OpenCode?"
      .to_string()
  })
}

pub fn load_accounts(path: &Path) -> Result<Vec<Value>, String> {
  let raw = fs::read_to_string(path)
    .map_err(|e| format!("Failed to read accounts file {}: {e}", path.display()))?;
  let data: Value = serde_json::from_str(&raw)
    .map_err(|e| format!("Malformed JSON in accounts file {}: {e}", path.display()))?;
  match data.get("accounts") {
    None => Ok(Vec::new()),
    Some(Value::Array(arr)) => Ok(arr.clone()),
    Some(_) => Err(format!("Malformed accounts file: {}", path.display())),
  }
}

pub fn filter_accounts(accounts: Vec<Value>, query: &str) -> Vec<Value> {
  let needle = query.to_lowercase();
  accounts
    .into_iter()
    .filter(|acc| {
      acc
        .get("email")
        .and_then(Value::as_str)
        .map(|email| email.to_lowercase().contains(&needle))
        .unwrap_or(false)
    })
    .collect()
}

pub fn load_soft_threshold_percent(config_path: &Path) -> Option<i64> {
  if !config_path.exists() {
    return None;
  }
  let raw = fs::read_to_string(config_path).ok()?;
  let data: Value = serde_json::from_str(&raw).ok()?;
  let val = data.get("soft_quota_threshold_percent")?;
  val.as_i64().or_else(|| val.as_f64().map(|f| f as i64))
}

pub fn redact(value: Value) -> Value {
  match value {
    Value::Object(map) => {
      let mut out = Map::with_capacity(map.len());
      for (k, v) in map {
        if SENSITIVE_KEYS.contains(&k.as_str()) {
          out.insert(k, Value::String("<redacted>".to_string()));
        } else {
          out.insert(k, redact(v));
        }
      }
      Value::Object(out)
    }
    Value::Array(arr) => Value::Array(arr.into_iter().map(redact).collect()),
    other => other,
  }
}

pub fn node_check_quota(accounts: &[Value], quota_module: &Path) -> Result<Vec<Value>, String> {
  let mut child = Command::new("node")
    .arg("--input-type=module")
    .arg("-e")
    .arg(NODE_QUOTA_SCRIPT)
    .arg(quota_module)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|e| format!("Failed to spawn node: {e}"))?;

  let payload = serde_json::json!({ "accounts": accounts }).to_string();
  if let Some(mut stdin) = child.stdin.take() {
    stdin
      .write_all(payload.as_bytes())
      .map_err(|e| format!("Failed to write accounts to node stdin: {e}"))?;
  }

  let output = child
    .wait_with_output()
    .map_err(|e| format!("Failed waiting for node quota check: {e}"))?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if !stderr.trim().is_empty() {
      stderr.trim()
    } else {
      stdout.trim()
    };
    return Err(format!("Quota check failed: {detail}"));
  }

  let stdout = String::from_utf8_lossy(&output.stdout);
  let parsed: Value = serde_json::from_str(&stdout).map_err(|e| {
    let preview: String = stdout.chars().take(500).collect();
    format!("Quota check returned non-JSON ({e}): {preview}")
  })?;
  match parsed {
    Value::Array(arr) => Ok(arr),
    _ => Err("Quota check returned unexpected non-array JSON".to_string()),
  }
}

pub fn fetch_quota(
  accounts_path: &Path,
  quota_module: Option<&Path>,
  account_filter: Option<&str>,
) -> Result<Vec<Value>, String> {
  let mut accounts = load_accounts(accounts_path)?;
  if let Some(q) = account_filter {
    accounts = filter_accounts(accounts, q);
  }
  if accounts.is_empty() {
    return Ok(Vec::new());
  }
  let resolved_module = match quota_module {
    Some(p) => p.to_path_buf(),
    None => find_quota_module(&default_plugin_cache_dir()?)?,
  };
  let raw_results = node_check_quota(&accounts, &resolved_module)?;
  Ok(raw_results.into_iter().map(redact).collect())
}

pub fn format_reset_time(value: Option<&str>) -> String {
  let Some(raw) = value.filter(|s| !s.is_empty()) else {
    return "unknown".to_string();
  };
  let Ok(dt) = DateTime::parse_from_rfc3339(raw) else {
    return raw.to_string();
  };
  let utc: DateTime<Utc> = dt.with_timezone(&Utc);
  let local: DateTime<Local> = dt.with_timezone(&Local);
  format!(
    "{} ({})",
    local.format("%a %b %d %I:%M %p %:z"),
    utc.format("%Y-%m-%dT%H:%M:%SZ")
  )
}

fn window_label(window: &str) -> &str {
  match window {
    "5h" => "5-hour",
    "weekly" => "weekly",
    other => other,
  }
}

/// Append per-group 5-hour and weekly windows (from `retrieveUserQuotaSummary`).
fn format_quota_summary(
  result: &Value,
  soft_threshold_percent: Option<i64>,
  lines: &mut Vec<String>,
) {
  if let Some(err) = result
    .get("quotaSummaryError")
    .and_then(Value::as_str)
    .filter(|s| !s.is_empty())
  {
    lines.push(format!("  5-hour/weekly windows unavailable: {err}"));
    return;
  }
  let Some(groups) = result
    .get("quotaSummary")
    .and_then(|s| s.get("groups"))
    .and_then(Value::as_array)
  else {
    return;
  };
  if groups.is_empty() {
    return;
  }
  lines.push("  5-hour and weekly windows:".to_string());
  for group in groups {
    let name = group
      .get("displayName")
      .and_then(Value::as_str)
      .unwrap_or("unknown group");
    lines.push(format!("    - {name}:"));
    let Some(buckets) = group.get("buckets").and_then(Value::as_array) else {
      continue;
    };
    let mut ordered: Vec<&Value> = buckets.iter().collect();
    ordered.sort_by_key(|b| match b.get("window").and_then(Value::as_str) {
      Some("5h") => 0,
      Some("weekly") => 1,
      _ => 2,
    });
    for bucket in ordered {
      let window = bucket
        .get("window")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
      let reset = format_reset_time(bucket.get("resetTime").and_then(Value::as_str));
      let remaining_pct = bucket
        .get("remainingFraction")
        .and_then(Value::as_f64)
        .map(|f| f * 100.0);
      let label = window_label(window);
      match remaining_pct {
        Some(rem) => {
          let used = 100.0 - rem;
          let flag = match soft_threshold_percent {
            Some(th) if used >= th as f64 => "  [AT/OVER SOFT THRESHOLD]",
            Some(th) if used >= (th as f64 - 2.0) => "  [near soft threshold]",
            _ => "",
          };
          lines.push(format!(
            "        {label}: {rem:.2}% remaining ({used:.2}% used); resets {reset}{flag}"
          ));
        }
        None => lines.push(format!(
          "        {label}: remaining unknown; resets {reset}"
        )),
      }
    }
  }
}

pub fn format_report(
  results: &[Value],
  soft_threshold_percent: Option<i64>,
  now: Option<DateTime<Local>>,
) -> String {
  let mut lines: Vec<String> = Vec::new();
  let now = now.unwrap_or_else(Local::now);
  lines.push(format!(
    "Antigravity quota (checked {})",
    now.format("%Y-%m-%d %H:%M:%S %:z")
  ));
  if let Some(threshold) = soft_threshold_percent {
    lines.push(format!("Soft quota threshold: {threshold}% used"));
  }
  if results.is_empty() {
    lines.push("No accounts found.".to_string());
    return lines.join("\n");
  }

  for result in results {
    let email = result
      .get("email")
      .and_then(Value::as_str)
      .filter(|s| !s.is_empty())
      .map(ToOwned::to_owned)
      .unwrap_or_else(|| {
        let idx = result
          .get("index")
          .and_then(Value::as_i64)
          .map(|n| n.to_string())
          .unwrap_or_else(|| "?".to_string());
        format!("Account {idx}")
      });
    let status = result
      .get("status")
      .and_then(Value::as_str)
      .unwrap_or("unknown");
    let disabled = result
      .get("disabled")
      .and_then(Value::as_bool)
      .unwrap_or(false);
    let suffix = if disabled { " [disabled]" } else { "" };

    lines.push(String::new());
    lines.push(format!("Account: {email}{suffix} ({status})"));

    if let Some(err) = result
      .get("error")
      .and_then(Value::as_str)
      .filter(|s| !s.is_empty())
    {
      lines.push(format!("  Error: {err}"));
      continue;
    }

    let groups_map: BTreeMap<&str, &Value> = result
      .get("quota")
      .and_then(|q| q.get("groups"))
      .and_then(Value::as_object)
      .map(|obj| obj.iter().map(|(k, v)| (k.as_str(), v)).collect())
      .unwrap_or_default();

    if groups_map.is_empty() {
      lines.push("  No Antigravity quota groups reported.".to_string());
    } else {
      lines.push("  Antigravity quota groups:".to_string());
      for (group_name, group) in groups_map {
        let remaining_pct = group
          .get("remainingFraction")
          .and_then(Value::as_f64)
          .map(|f| f * 100.0);
        let used_pct = remaining_pct.map(|r| 100.0 - r);
        let reset = format_reset_time(group.get("resetTime").and_then(Value::as_str));
        let model_note = group
          .get("modelCount")
          .and_then(Value::as_i64)
          .map(|c| format!(", {c} models"))
          .unwrap_or_default();
        let flag = match (used_pct, soft_threshold_percent) {
          (Some(used), Some(th)) if used >= th as f64 => "  [AT/OVER SOFT THRESHOLD]",
          (Some(used), Some(th)) if used >= (th as f64 - 2.0) => "  [near soft threshold]",
          _ => "",
        };
        match (remaining_pct, used_pct) {
          (Some(rem), Some(used)) => lines.push(format!(
            "    - {group_name}: {rem:.2}% remaining ({used:.2}% used); resets {reset}{model_note}{flag}"
          )),
          _ => lines.push(format!(
            "    - {group_name}: remaining unknown; resets {reset}{model_note}{flag}"
          )),
        }
      }
    }

    format_quota_summary(result, soft_threshold_percent, &mut lines);

    if let Some(gemini_cli) = result.get("geminiCliQuota").and_then(Value::as_object) {
      if let Some(err) = gemini_cli
        .get("error")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
      {
        lines.push(format!("  Gemini CLI (separate pool): {err}"));
      }
      if let Some(models) = gemini_cli.get("models").and_then(Value::as_array) {
        if !models.is_empty() {
          lines.push("  Gemini CLI (separate pool):".to_string());
        }
        for model in models {
          let model_id = model
            .get("modelId")
            .and_then(Value::as_str)
            .unwrap_or("unknown-model");
          let remaining_pct = model
            .get("remainingFraction")
            .and_then(Value::as_f64)
            .map(|f| f * 100.0);
          let used_pct = remaining_pct.map(|r| 100.0 - r);
          let reset = format_reset_time(model.get("resetTime").and_then(Value::as_str));
          match (remaining_pct, used_pct) {
            (Some(rem), Some(used)) => lines.push(format!(
              "    - {model_id}: {rem:.2}% remaining ({used:.2}% used); resets {reset}"
            )),
            _ => lines.push(format!(
              "    - {model_id}: remaining unknown; resets {reset}"
            )),
          }
        }
      }
    }
  }

  lines.join("\n")
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;
  use std::time::{SystemTime, UNIX_EPOCH};

  fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .unwrap()
      .as_nanos();
    let dir = env::temp_dir().join(format!("doc_curation_agq_{label}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
  }

  #[test]
  fn test_redact_nested_secrets() {
    let input = json!({
      "email": "user@example.com",
      "refreshToken": "rt-secret",
      "nested": {
        "accessToken": "at-secret",
        "idToken": "id-secret",
        "token": "t-secret",
        "secret": "s-secret",
        "password": "p-secret",
        "safe": 42
      },
      "list": [{"refreshToken": "rt2", "keep": "yes"}]
    });
    let redacted = redact(input);
    assert_eq!(redacted["email"], "user@example.com");
    assert_eq!(redacted["refreshToken"], "<redacted>");
    assert_eq!(redacted["nested"]["accessToken"], "<redacted>");
    assert_eq!(redacted["nested"]["idToken"], "<redacted>");
    assert_eq!(redacted["nested"]["token"], "<redacted>");
    assert_eq!(redacted["nested"]["secret"], "<redacted>");
    assert_eq!(redacted["nested"]["password"], "<redacted>");
    assert_eq!(redacted["nested"]["safe"], 42);
    assert_eq!(redacted["list"][0]["refreshToken"], "<redacted>");
    assert_eq!(redacted["list"][0]["keep"], "yes");
  }

  #[test]
  fn test_load_accounts_and_filter() {
    let dir = temp_dir("accounts");
    let path = dir.join("accounts.json");
    fs::write(
      &path,
      r#"{"accounts": [{"email": "Alice@Example.com"}, {"email": "bob@test.org"}]}"#,
    )
    .unwrap();
    let accs = load_accounts(&path).unwrap();
    assert_eq!(accs.len(), 2);
    let filtered = filter_accounts(accs, "alice");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0]["email"], "Alice@Example.com");
    fs::remove_dir_all(&dir).unwrap();
  }

  #[test]
  fn test_load_soft_threshold_percent() {
    let dir = temp_dir("config");
    let missing = dir.join("missing.json");
    assert_eq!(load_soft_threshold_percent(&missing), None);

    let cfg = dir.join("antigravity.json");
    fs::write(&cfg, r#"{"soft_quota_threshold_percent": 95}"#).unwrap();
    assert_eq!(load_soft_threshold_percent(&cfg), Some(95));
    fs::remove_dir_all(&dir).unwrap();
  }

  #[test]
  fn test_find_quota_module_picks_latest_sorted() {
    let dir = temp_dir("plugin");
    let rel = "node_modules/opencode-antigravity-auth/dist/src/plugin/quota.js";
    let old = dir.join("1000").join(rel);
    let newer = dir.join("2000").join(rel);
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::create_dir_all(newer.parent().unwrap()).unwrap();
    fs::write(&old, "// old").unwrap();
    fs::write(&newer, "// new").unwrap();

    let found = find_quota_module(&dir).unwrap();
    assert_eq!(found, newer);
    fs::remove_dir_all(&dir).unwrap();
  }

  #[test]
  fn test_format_reset_time_edge_cases() {
    assert_eq!(format_reset_time(None), "unknown");
    assert_eq!(format_reset_time(Some("")), "unknown");
    assert_eq!(format_reset_time(Some("not-a-date")), "not-a-date");
    let formatted = format_reset_time(Some("2026-12-15T12:14:38Z"));
    assert!(formatted.contains("(2026-12-15T12:14:38Z)"));
  }

  #[test]
  fn test_format_report_groups_thresholds_and_gemini_cli() {
    let results = vec![
      json!({
        "index": 0,
        "email": "user@example.com",
        "status": "ok",
        "disabled": false,
        "quota": {
          "groups": {
            "claude": {
              "remainingFraction": 0.0,
              "resetTime": "2026-12-15T12:14:38Z",
              "modelCount": 6
            },
            "gemini-pro": {
              "remainingFraction": 0.015,
              "resetTime": "2026-12-15T10:41:03Z",
              "modelCount": 15
            }
          }
        },
        "geminiCliQuota": {
          "error": "No Gemini CLI quota available",
          "models": []
        },
        "quotaSummary": {
          "groups": [{
            "displayName": "Gemini Models",
            "buckets": [
              {"window": "weekly", "remainingFraction": 0.5, "resetTime": "2026-12-20T04:30:29Z"},
              {"window": "5h", "remainingFraction": 0.0, "resetTime": "2026-12-15T10:41:03Z"}
            ]
          }]
        }
      }),
      json!({
        "index": 1,
        "email": "disabled@example.com",
        "status": "disabled",
        "disabled": true,
        "error": "Account disabled"
      }),
    ];

    let report = format_report(&results, Some(100), None);
    assert!(report.contains("Soft quota threshold: 100% used"));
    assert!(report.contains("Account: user@example.com (ok)"));
    assert!(report.contains("Antigravity quota groups:"));
    assert!(report.contains("claude: 0.00% remaining (100.00% used)"));
    assert!(report.contains("[AT/OVER SOFT THRESHOLD]"));
    assert!(report.contains("gemini-pro: 1.50% remaining (98.50% used)"));
    assert!(report.contains("[near soft threshold]"));
    assert!(report.contains("5-hour and weekly windows:"));
    assert!(report.contains("- Gemini Models:"));
    assert!(report.contains("weekly: 50.00% remaining (50.00% used)"));
    assert!(report.contains("5-hour: 0.00% remaining (100.00% used)"));
    assert!(report.find("5-hour: 0.00%").unwrap() < report.find("weekly: 50.00%").unwrap());
    assert!(report.contains("Gemini CLI (separate pool): No Gemini CLI quota available"));
    assert!(report.contains("Account: disabled@example.com [disabled] (disabled)"));
    assert!(report.contains("Error: Account disabled"));
  }
}
