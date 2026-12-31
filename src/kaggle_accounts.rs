//! Multi-account Kaggle credential registry, quota checking, and rotation.
//!
//! Reads per-account `KGAT_...` access tokens from:
//! 1. `~/gitland/vvasuki-git/sysconf/kunchikA/tokens.toml` (`[kaggle]` table; `vv_main` -> `default`)
//! 2. `~/.kaggle/tokens/<alias>` (or `<alias>.token`)
//! 3. `~/.kaggle/access_token` (fallback for `default`)
//!
//! Passes the chosen token to `kaggle` CLI / SDK subprocesses via `KAGGLE_API_TOKEN`
//! without overwriting `~/.kaggle/access_token` and never logs or prints secret values.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use crate::hugo_site::expanduser;
use crate::pdf::ocr::kaggle_common::kaggle_bin;
use crate::remote_jobs::find_kaggle_python;

static ACTIVE_KAGGLE_TOKEN: OnceLock<Mutex<Option<String>>> = OnceLock::new();

#[derive(Clone, PartialEq, Eq)]
pub struct KaggleAccountEntry {
    pub alias: String,
    pub token: String,
    pub username: Option<String>,
}

impl fmt::Debug for KaggleAccountEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KaggleAccountEntry")
            .field("alias", &self.alias)
            .field("token", &"<redacted>")
            .field("username", &self.username)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KaggleResourceQuota {
    pub resource: String,
    pub used_h: f64,
    pub remaining_h: f64,
    pub total_h: f64,
    pub refresh_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct KaggleQuota {
    pub gpu: Option<KaggleResourceQuota>,
    pub tpu: Option<KaggleResourceQuota>,
}

impl KaggleQuota {
    pub fn remaining_hours(&self, resource: &str) -> f64 {
        if resource.eq_ignore_ascii_case("TPU") {
            self.tpu.as_ref().map(|q| q.remaining_h).unwrap_or(0.0)
        } else {
            self.gpu.as_ref().map(|q| q.remaining_h).unwrap_or(0.0)
        }
    }
}

#[derive(Clone, Serialize)]
pub struct KaggleAccountStatus {
    pub alias: String,
    pub username: String,
    #[serde(skip_serializing)]
    pub token: String,
    pub quota: KaggleQuota,
}

impl fmt::Debug for KaggleAccountStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KaggleAccountStatus")
            .field("alias", &self.alias)
            .field("username", &self.username)
            .field("token", &"<redacted>")
            .field("quota", &self.quota)
            .finish()
    }
}

pub fn default_tokens_toml_path() -> PathBuf {
    PathBuf::from(expanduser(
        "~/gitland/vvasuki-git/sysconf/kunchikA/tokens.toml",
    ))
}

pub fn default_access_token_path() -> PathBuf {
    PathBuf::from(expanduser("~/.kaggle/access_token"))
}

pub fn default_tokens_dir() -> PathBuf {
    PathBuf::from(expanduser("~/.kaggle/tokens"))
}

pub fn default_usernames_cache_path() -> PathBuf {
    PathBuf::from(expanduser("~/.kaggle/usernames.json"))
}

pub fn normalize_alias(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    match t.as_str() {
        "vv_main" | "main" => "default".to_string(),
        _ => t,
    }
}

pub fn set_active_kaggle_token(token: Option<String>) {
    let lock = ACTIVE_KAGGLE_TOKEN.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = token.filter(|t| !t.trim().is_empty());
    }
}

pub fn active_kaggle_token() -> Option<String> {
    if let Some(lock) = ACTIVE_KAGGLE_TOKEN.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(ref tok) = *guard {
                if !tok.trim().is_empty() {
                    return Some(tok.clone());
                }
            }
        }
    }
    std::env::var("KAGGLE_API_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty())
}

pub fn apply_kaggle_auth(cmd: &mut Command) {
    if let Some(tok) = active_kaggle_token() {
        cmd.env("KAGGLE_API_TOKEN", tok);
    }
}

pub fn rewrite_kaggle_owner(slug_or_id: &str, owner: &str) -> String {
    let owner = owner.trim();
    let trimmed = slug_or_id.trim();
    if let Some((_, slug)) = trimmed.split_once('/') {
        format!("{owner}/{slug}")
    } else {
        format!("{owner}/{trimmed}")
    }
}

fn read_usernames_cache(cache_path: &Path) -> BTreeMap<String, String> {
    let Ok(raw) = fs::read_to_string(cache_path) else {
        return BTreeMap::new();
    };
    let Ok(val) = serde_json::from_str::<BTreeMap<String, String>>(&raw) else {
        return BTreeMap::new();
    };
    val.into_iter()
        .map(|(k, v)| (normalize_alias(&k), v))
        .collect()
}

fn write_usernames_cache(cache_path: &Path, cache: &BTreeMap<String, String>) -> Result<(), String> {
    if let Some(par) = cache_path.parent() {
        fs::create_dir_all(par).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(cache).map_err(|e| e.to_string())?;
    fs::write(cache_path, format!("{body}\n")).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(cache_path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn alias_sort_key(alias: &str, preferred_order: &[String]) -> (usize, String) {
    let pos = preferred_order
        .iter()
        .position(|a| a == alias)
        .unwrap_or_else(|| {
            if alias == "default" {
                0
            } else {
                preferred_order.len() + 1
            }
        });
    (pos, alias.to_string())
}

pub fn load_kaggle_accounts_from_sources(
    tokens_toml: Option<&Path>,
    tokens_dir: Option<&Path>,
    access_token_file: Option<&Path>,
    usernames_cache: Option<&Path>,
) -> Result<Vec<KaggleAccountEntry>, String> {
    let mut tokens: BTreeMap<String, String> = BTreeMap::new();
    let mut usernames: BTreeMap<String, String> = usernames_cache
        .map(read_usernames_cache)
        .unwrap_or_default();

    if let Some(toml_path) = tokens_toml {
        if toml_path.is_file() {
            let raw = fs::read_to_string(toml_path)
                .map_err(|e| format!("Failed to read {}: {e}", toml_path.display()))?;
            let val: toml::Value = raw
                .parse()
                .map_err(|e| format!("Failed to parse {}: {e}", toml_path.display()))?;
            if let Some(tbl) = val.get("kaggle").and_then(|v| v.as_table()) {
                for (k, v) in tbl {
                    if let Some(s) = v.as_str() {
                        let tok = s.trim();
                        if !tok.is_empty() {
                            tokens.entry(normalize_alias(k)).or_insert_with(|| tok.to_string());
                        }
                    }
                }
            }
            if let Some(tbl) = val.get("kaggle_usernames").and_then(|v| v.as_table()) {
                for (k, v) in tbl {
                    if let Some(s) = v.as_str() {
                        let uname = s.trim();
                        if !uname.is_empty() {
                            usernames.insert(normalize_alias(k), uname.to_string());
                        }
                    }
                }
            }
        }
    }

    if let Some(dir) = tokens_dir {
        if dir.is_dir() {
            if let Ok(rd) = fs::read_dir(dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if !p.is_file() {
                        continue;
                    }
                    let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if let Ok(raw) = fs::read_to_string(&p) {
                        let tok = raw.trim();
                        if !tok.is_empty() {
                            tokens
                                .entry(normalize_alias(stem))
                                .or_insert_with(|| tok.to_string());
                        }
                    }
                }
            }
        }
    }

    if let Some(acc_path) = access_token_file {
        if acc_path.is_file() {
            if let Ok(raw) = fs::read_to_string(acc_path) {
                let tok = raw.trim();
                if !tok.is_empty() {
                    tokens
                        .entry("default".to_string())
                        .or_insert_with(|| tok.to_string());
                }
            }
        }
    }

    let mut out: Vec<KaggleAccountEntry> = tokens
        .into_iter()
        .map(|(alias, token)| {
            let username = usernames.get(&alias).cloned();
            KaggleAccountEntry {
                alias,
                token,
                username,
            }
        })
        .collect();
    let preferred_order: Vec<String> = crate::colab_cdp::list_chrome_agent_accounts()
        .map(|accts| {
            accts
                .into_iter()
                .map(|a| normalize_alias(&a.alias))
                .collect()
        })
        .unwrap_or_else(|_| vec!["default".to_string()]);
    out.sort_by(|a, b| {
        alias_sort_key(&a.alias, &preferred_order).cmp(&alias_sort_key(&b.alias, &preferred_order))
    });
    Ok(out)
}

pub fn load_kaggle_accounts() -> Result<Vec<KaggleAccountEntry>, String> {
    let toml_p = default_tokens_toml_path();
    let dir_p = default_tokens_dir();
    let acc_p = default_access_token_path();
    let cache_p = default_usernames_cache_path();
    load_kaggle_accounts_from_sources(
        Some(&toml_p),
        Some(&dir_p),
        Some(&acc_p),
        Some(&cache_p),
    )
}

pub fn parse_account_spec(
    accounts: &[KaggleAccountEntry],
    spec: &str,
) -> Result<Vec<KaggleAccountEntry>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
        if accounts.is_empty() {
            return Err("No Kaggle accounts configured".to_string());
        }
        return Ok(accounts.to_vec());
    }
    let mut selected = Vec::new();
    for raw_tok in trimmed.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let norm = normalize_alias(raw_tok);
        let found = accounts
            .iter()
            .find(|a| a.alias == norm)
            .ok_or_else(|| {
                let avail: Vec<&str> = accounts.iter().map(|a| a.alias.as_str()).collect();
                format!(
                    "Unknown Kaggle account alias '{raw_tok}' (configured: {})",
                    avail.join(", ")
                )
            })?;
        if !selected.iter().any(|a: &KaggleAccountEntry| a.alias == found.alias) {
            selected.push(found.clone());
        }
    }
    if selected.is_empty() {
        return Err("No Kaggle accounts selected".to_string());
    }
    Ok(selected)
}

fn parse_hours_str(raw: &str) -> f64 {
    raw.trim()
        .trim_end_matches('h')
        .trim_end_matches('H')
        .trim()
        .parse::<f64>()
        .unwrap_or(0.0)
}

pub fn parse_kaggle_quota_json(raw: &str) -> Result<KaggleQuota, String> {
    let start = raw
        .find('[')
        .ok_or_else(|| format!("Unexpected kaggle quota output (missing JSON array): {raw}"))?;
    let end = raw
        .rfind(']')
        .ok_or_else(|| format!("Unexpected kaggle quota output (unclosed JSON array): {raw}"))?;
    let arr: Vec<Value> =
        serde_json::from_str(&raw[start..=end]).map_err(|e| format!("Invalid quota JSON: {e}"))?;
    let mut out = KaggleQuota::default();
    for item in arr {
        let res = item
            .get("resource")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if res.is_empty() {
            continue;
        }
        let rq = KaggleResourceQuota {
            resource: res.clone(),
            used_h: item
                .get("used")
                .and_then(|v| v.as_str())
                .map(parse_hours_str)
                .unwrap_or(0.0),
            remaining_h: item
                .get("remaining")
                .and_then(|v| v.as_str())
                .map(parse_hours_str)
                .unwrap_or(0.0),
            total_h: item
                .get("total")
                .and_then(|v| v.as_str())
                .map(parse_hours_str)
                .unwrap_or(0.0),
            refresh_at: item
                .get("refreshAt")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        };
        if res.eq_ignore_ascii_case("GPU") {
            out.gpu = Some(rq);
        } else if res.eq_ignore_ascii_case("TPU") {
            out.tpu = Some(rq);
        }
    }
    Ok(out)
}

pub fn fetch_kaggle_quota(token: Option<&str>) -> Result<KaggleQuota, String> {
    let kb = kaggle_bin();
    let mut cmd = Command::new(&kb);
    cmd.args(["quota", "--format", "json"]);
    if let Some(tok) = token {
        cmd.env("KAGGLE_API_TOKEN", tok);
    } else {
        apply_kaggle_auth(&mut cmd);
    }
    let out = cmd.output().map_err(|e| format!("Failed to invoke {kb}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let std = String::from_utf8_lossy(&out.stdout);
        return Err(format!(
            "kaggle quota failed ({}): {}",
            out.status,
            if err.trim().is_empty() { std.trim() } else { err.trim() }
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    parse_kaggle_quota_json(&stdout)
}

pub fn introspect_kaggle_username(token: &str) -> Result<String, String> {
    let py = find_kaggle_python();
    let code = "import kaggle; a = kaggle.api; a.authenticate(); print(a.config_values.get('username', ''))";
    let out = Command::new(&py)
        .args(["-c", code])
        .env("KAGGLE_API_TOKEN", token)
        .output()
        .map_err(|e| format!("Failed to invoke {py}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let std = String::from_utf8_lossy(&out.stdout);
        return Err(format!(
            "Kaggle token introspection failed ({}): {}",
            out.status,
            if err.trim().is_empty() { std.trim() } else { err.trim() }
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let username = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("Warning:"))
        .unwrap_or("")
        .to_string();
    if username.is_empty() {
        return Err("Kaggle token introspection returned empty username".to_string());
    }
    Ok(username)
}

pub fn ensure_kaggle_username(
    acct: &mut KaggleAccountEntry,
    cache_path: Option<&Path>,
) -> Result<String, String> {
    if let Some(ref u) = acct.username {
        if !u.trim().is_empty() {
            return Ok(u.clone());
        }
    }
    let uname = introspect_kaggle_username(&acct.token)?;
    acct.username = Some(uname.clone());
    if let Some(cp) = cache_path {
        let mut cache = read_usernames_cache(cp);
        cache.insert(acct.alias.clone(), uname.clone());
        let _ = write_usernames_cache(cp, &cache);
    }
    Ok(uname)
}

pub fn list_kaggle_account_quotas(account_spec: &str) -> Result<Vec<KaggleAccountStatus>, String> {
    let all = load_kaggle_accounts()?;
    let selected = parse_account_spec(&all, account_spec)?;
    let cache_p = default_usernames_cache_path();
    let mut out = Vec::with_capacity(selected.len());
    for mut acct in selected {
        let username = ensure_kaggle_username(&mut acct, Some(&cache_p))?;
        let quota = fetch_kaggle_quota(Some(&acct.token))?;
        out.push(KaggleAccountStatus {
            alias: acct.alias,
            username,
            token: acct.token,
            quota,
        });
    }
    Ok(out)
}

pub fn select_kaggle_account(
    account_spec: &str,
    min_hours: f64,
    resource: &str,
) -> Result<KaggleAccountStatus, String> {
    let all = load_kaggle_accounts()?;
    let selected = parse_account_spec(&all, account_spec)?;
    let cache_p = default_usernames_cache_path();
    let mut summaries = Vec::new();
    for mut acct in selected {
        let uname = match ensure_kaggle_username(&mut acct, Some(&cache_p)) {
            Ok(u) => u,
            Err(e) => {
                eprintln!("[kaggle-accounts] {} auth failed: {e}", acct.alias);
                summaries.push(format!("{}: auth failed ({e})", acct.alias));
                continue;
            }
        };
        let quota = match fetch_kaggle_quota(Some(&acct.token)) {
            Ok(q) => q,
            Err(e) => {
                eprintln!("[kaggle-accounts] {} ({uname}) quota failed: {e}", acct.alias);
                summaries.push(format!("{} ({uname}): quota error ({e})", acct.alias));
                continue;
            }
        };
        let rem = quota.remaining_hours(resource);
        let refresh = if resource.eq_ignore_ascii_case("TPU") {
            quota.tpu.as_ref().map(|q| q.refresh_at.as_str()).unwrap_or("")
        } else {
            quota.gpu.as_ref().map(|q| q.refresh_at.as_str()).unwrap_or("")
        };
        eprintln!(
            "[kaggle-accounts] {} ({uname}): {resource} remaining={rem:.2}h (need >= {min_hours:.2}h, refreshAt={refresh})",
            acct.alias
        );
        if rem >= min_hours {
            return Ok(KaggleAccountStatus {
                alias: acct.alias,
                username: uname,
                token: acct.token,
                quota,
            });
        }
        summaries.push(format!("{} ({uname}): {rem:.2}h left, refreshAt={refresh}", acct.alias));
    }
    Err(format!(
        "No Kaggle account in '{account_spec}' has >= {min_hours:.2}h {resource} remaining ({})",
        summaries.join(" | ")
    ))
}

pub fn activate_kaggle_account_for_run(
    account_spec: &str,
    min_gpu_hours: f64,
) -> Result<KaggleAccountStatus, String> {
    let chosen = select_kaggle_account(account_spec, min_gpu_hours, "GPU")?;
    set_active_kaggle_token(Some(chosen.token.clone()));
    eprintln!(
        "[kaggle-accounts] Selected {} ({}) -> {:.2}h GPU remaining",
        chosen.alias,
        chosen.username,
        chosen.quota.remaining_hours("GPU")
    );
    Ok(chosen)
}

pub fn upsert_toml_kaggle_token(
    toml_path: &Path,
    alias: &str,
    token: &str,
) -> Result<(), String> {
    let norm_alias = normalize_alias(alias);
    let toml_key = if norm_alias == "default" {
        "vv_main".to_string()
    } else {
        norm_alias
    };
    let esc_tok = token.trim().replace('\\', "\\\\").replace('"', "\\\"");
    let new_line = format!("{toml_key} = \"{esc_tok}\"");

    let raw = if toml_path.is_file() {
        fs::read_to_string(toml_path)
            .map_err(|e| format!("Failed to read {}: {e}", toml_path.display()))?
    } else {
        String::new()
    };

    let mut lines: Vec<String> = raw.lines().map(|l| l.to_string()).collect();
    let mut in_kaggle = false;
    let mut kaggle_header_idx: Option<usize> = None;
    let mut kaggle_end_idx: Option<usize> = None;
    let mut replaced = false;

    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_kaggle {
                kaggle_end_idx = Some(idx);
                break;
            }
            if trimmed == "[kaggle]" {
                in_kaggle = true;
                kaggle_header_idx = Some(idx);
            }
            continue;
        }
        if in_kaggle {
            if let Some((lhs, _)) = trimmed.split_once('=') {
                if lhs.trim() == toml_key {
                    *line = new_line.clone();
                    replaced = true;
                    break;
                }
            }
        }
    }

    if !replaced {
        if let Some(hdr) = kaggle_header_idx {
            let mut insert_at = kaggle_end_idx.unwrap_or(lines.len());
            while insert_at > hdr + 1 && lines[insert_at - 1].trim().is_empty() {
                insert_at -= 1;
            }
            lines.insert(insert_at, new_line);
        } else {
            if !lines.is_empty() && !lines.last().unwrap().trim().is_empty() {
                lines.push(String::new());
            }
            lines.push("[kaggle]".to_string());
            lines.push(new_line);
        }
    }

    let rendered = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    // Sanity-check that the resulting TOML parses cleanly before overwriting.
    let _: toml::Value = rendered
        .parse()
        .map_err(|e| format!("Refusing to write invalid TOML to {}: {e}", toml_path.display()))?;

    if let Some(par) = toml_path.parent() {
        fs::create_dir_all(par).map_err(|e| e.to_string())?;
    }
    fs::write(toml_path, rendered).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(toml_path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn register_kaggle_token(alias: &str, raw_token: &str) -> Result<KaggleAccountStatus, String> {
    let tok = raw_token.trim();
    if tok.is_empty() {
        return Err("Empty Kaggle token".to_string());
    }
    let norm_alias = normalize_alias(alias);
    let username = introspect_kaggle_username(tok)?;
    let quota = fetch_kaggle_quota(Some(tok))?;

    let toml_p = default_tokens_toml_path();
    if toml_p.parent().is_some_and(|p| p.is_dir()) {
        upsert_toml_kaggle_token(&toml_p, &norm_alias, tok)?;
    } else {
        let dir = default_tokens_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tok_fp = dir.join(format!("{norm_alias}.token"));
        fs::write(&tok_fp, format!("{tok}\n")).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tok_fp, fs::Permissions::from_mode(0o600));
        }
    }
    let cache_p = default_usernames_cache_path();
    let mut cache = read_usernames_cache(&cache_p);
    cache.insert(norm_alias.clone(), username.clone());
    write_usernames_cache(&cache_p, &cache)?;

    Ok(KaggleAccountStatus {
        alias: norm_alias,
        username,
        token: tok.to_string(),
        quota,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_parse_and_rewrite() {
        let td = tempfile::tempdir().unwrap();
        let toml_p = td.path().join("tokens.toml");
        fs::write(
            &toml_p,
            "[kaggle]\nvv_main = \"KGAT_aaa\"\nalt1 = \"KGAT_bbb\"\nalt3 = \"KGAT_ccc\"\n",
        )
        .unwrap();
        let cache_p = td.path().join("usernames.json");
        fs::write(
            &cache_p,
            "{\"default\": \"vishvasvasuki\", \"alt1\": \"alt1user\"}\n",
        )
        .unwrap();
        let dir_p = td.path().join("tokens");
        fs::create_dir_all(&dir_p).unwrap();
        fs::write(dir_p.join("alt2.token"), "KGAT_ddd\n").unwrap();

        let accts = load_kaggle_accounts_from_sources(
            Some(&toml_p),
            Some(&dir_p),
            None,
            Some(&cache_p),
        )
        .unwrap();
        let aliases: Vec<&str> = accts.iter().map(|a| a.alias.as_str()).collect();
        assert_eq!(aliases, vec!["default", "alt1", "alt2", "alt3"]);
        assert_eq!(accts[0].username.as_deref(), Some("vishvasvasuki"));
        assert_eq!(accts[1].username.as_deref(), Some("alt1user"));
        assert!(!format!("{:?}", accts[0]).contains("KGAT_"));

        let picked = parse_account_spec(&accts, "vv_main,alt2").unwrap();
        assert_eq!(
            picked.iter().map(|a| a.alias.as_str()).collect::<Vec<_>>(),
            vec!["default", "alt2"]
        );

        assert_eq!(
            rewrite_kaggle_owner("vishvasvasuki/qwen-vl-ocr-batch", "alt1user"),
            "alt1user/qwen-vl-ocr-batch"
        );
        assert_eq!(
            rewrite_kaggle_owner("qwen-vl-ocr-batch", "alt1user"),
            "alt1user/qwen-vl-ocr-batch"
        );
    }

    #[test]
    fn test_parse_quota_and_upsert_toml() {
        let sample = r#"Warning: outdated
[
  {"resource": "GPU", "used": "29.87h", "remaining": "0.13h", "total": "30.00h", "refreshAt": "2027-01-02T00:00:00"},
  {"resource": "TPU", "used": "0.00h", "remaining": "20.00h", "total": "20.00h", "refreshAt": "2027-01-02T00:00:00"}
]
"#;
        let q = parse_kaggle_quota_json(sample).unwrap();
        assert!((q.remaining_hours("GPU") - 0.13).abs() < 1e-6);
        assert!((q.remaining_hours("TPU") - 20.0).abs() < 1e-6);

        let td = tempfile::tempdir().unwrap();
        let toml_p = td.path().join("tokens.toml");
        fs::write(
            &toml_p,
            "# keep comment\n[github]\ntoken = \"ghp_keep\"\n\n[kaggle]\nvv_main = \"KGAT_1\"\n\n[other]\nx = 1\n",
        )
        .unwrap();
        upsert_toml_kaggle_token(&toml_p, "alt1", "KGAT_2").unwrap();
        let raw = fs::read_to_string(&toml_p).unwrap();
        assert!(raw.contains("# keep comment"));
        assert!(raw.contains("ghp_keep"));
        assert!(raw.contains("alt1 = \"KGAT_2\""));
        assert!(raw.contains("[other]"));
    }
}
