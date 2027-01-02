//! Google Search Console (Webmasters) & IndexNow helper for listing and submitting sitemaps.

use crate::hugo_site::expanduser;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;
use url::Url;

pub const DEFAULT_GOOGLE_KEY: &str =
  "~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json";
pub const KASHCIDV_TOKEN_PATH: &str =
  "~/gitland/vvasuki-git/sysconf/kunchikA/google/kashcit/searchconsole_tokens.json";
pub const KASHCIDV_HOSTS: &[&str] = &["hindutva.github.io", "become-hindu.github.io"];
pub const GITLAND_ROOT: &str = "/home/vvasuki/gitland";
pub const EXCLUDED_VISHVASA_REPOS: &[&str] = &[
  "agnirahas.bitbucket.org",
  "rahaShTippanyaH",
  "dyumatsyAH",
  "image-pub",
  "epigraphy",
  "epigraphy_corpora",
  "coins",
];
pub const INDEXNOW_ENDPOINT: &str = "https://api.indexnow.org/indexnow";
pub const INDEXNOW_MAX_URLS: usize = 10_000;
pub const STANDALONE_ORG_SITES: &[&str] = &[
  "sanskrit",
  "hindutva",
  "become-hindu",
  "jyotisham",
  "subhashita",
  "xetram",
  "indic-dict",
];

pub fn default_google_key() -> PathBuf {
  if let Ok(env_val) = std::env::var("SEARCH_CONSOLE_OAUTH_CLIENT") {
    let trimmed = env_val.trim();
    if !trimmed.is_empty() {
      return PathBuf::from(expanduser(trimmed));
    }
  }
  PathBuf::from(expanduser(DEFAULT_GOOGLE_KEY))
}

pub fn default_token_file(google_key: Option<&Path>) -> PathBuf {
  if let Ok(env_val) = std::env::var("SEARCH_CONSOLE_TOKEN_PATH") {
    let trimmed = env_val.trim();
    if !trimmed.is_empty() {
      return PathBuf::from(expanduser(trimmed));
    }
  }
  let key_path = google_key
    .map(Path::to_path_buf)
    .unwrap_or_else(default_google_key);
  key_path
    .parent()
    .unwrap_or_else(|| Path::new("."))
    .join("searchconsole_tokens.json")
}

pub fn account_for_sitemap(sitemap_url: &str) -> &'static str {
  let host = Url::parse(sitemap_url)
    .ok()
    .and_then(|u| u.host_str().map(|s| s.to_lowercase()))
    .unwrap_or_default();
  if KASHCIDV_HOSTS.contains(&host.as_str()) {
    "kashcidv"
  } else {
    "main"
  }
}

pub fn account_credentials_paths(account: &str) -> (PathBuf, PathBuf) {
  if account == "kashcidv" {
    (
      default_google_key(),
      PathBuf::from(expanduser(KASHCIDV_TOKEN_PATH)),
    )
  } else {
    (default_google_key(), default_token_file(None))
  }
}

/// Load a Google OAuth2 access token from `token_file`, refreshing via `refresh_token` if needed.
pub fn load_access_token(token_file: &Path) -> Result<String, String> {
  if !token_file.exists() {
    return Err(format!(
      "Valid Search Console OAuth credentials not found at {}. Authenticate first.",
      token_file.display()
    ));
  }
  let raw = fs::read_to_string(token_file)
    .map_err(|e| format!("Failed to read {}: {e}", token_file.display()))?;
  let mut data: Value = serde_json::from_str(&raw)
    .map_err(|e| format!("Invalid JSON in {}: {e}", token_file.display()))?;

  // Refresh proactively if expiry is missing/expired and refresh_token is available.
  let refresh_token = data
    .get("refresh_token")
    .and_then(Value::as_str)
    .unwrap_or("")
    .to_string();
  let client_id = data
    .get("client_id")
    .and_then(Value::as_str)
    .unwrap_or("")
    .to_string();
  let client_secret = data
    .get("client_secret")
    .and_then(Value::as_str)
    .unwrap_or("")
    .to_string();
  let token_uri = data
    .get("token_uri")
    .and_then(Value::as_str)
    .unwrap_or("https://oauth2.googleapis.com/token")
    .to_string();

  let needs_refresh = match data.get("expiry").and_then(Value::as_str) {
    Some(exp_str) => match chrono::DateTime::parse_from_rfc3339(exp_str) {
      Ok(dt) => dt.with_timezone(&chrono::Utc) <= chrono::Utc::now() + chrono::Duration::seconds(60),
      Err(_) => true,
    },
    None => true,
  };

  if !needs_refresh {
    if let Some(tok) = data.get("token").and_then(Value::as_str) {
      if !tok.is_empty() {
        return Ok(tok.to_string());
      }
    }
  }

  if !refresh_token.is_empty() && !client_id.is_empty() && !client_secret.is_empty() {
    let resp = ureq::post(&token_uri)
      .send_form(&[
        ("client_id", client_id.as_str()),
        ("client_secret", client_secret.as_str()),
        ("refresh_token", refresh_token.as_str()),
        ("grant_type", "refresh_token"),
      ])
      .map_err(|e| format!("Token refresh failed for {}: {e}", token_file.display()))?;
    let body_str = resp
      .into_string()
      .map_err(|e| format!("Failed reading token refresh body: {e}"))?;
    let tok_json: Value = serde_json::from_str(&body_str)
      .map_err(|e| format!("Invalid token refresh JSON: {e}"))?;
    let access_token = tok_json
      .get("access_token")
      .and_then(Value::as_str)
      .ok_or_else(|| format!("Token refresh response missing access_token: {body_str}"))?
      .to_string();
    let expires_in = tok_json
      .get("expires_in")
      .and_then(Value::as_i64)
      .unwrap_or(3600);
    let new_exp = (chrono::Utc::now() + chrono::Duration::seconds(expires_in)).to_rfc3339();
    if let Some(obj) = data.as_object_mut() {
      obj.insert("token".to_string(), Value::String(access_token.clone()));
      obj.insert("expiry".to_string(), Value::String(new_exp));
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&data) {
      let _ = fs::write(token_file, pretty);
    }
    return Ok(access_token);
  }

  data
    .get("token")
    .and_then(Value::as_str)
    .filter(|s| !s.is_empty())
    .map(str::to_string)
    .ok_or_else(|| format!("No valid token or refresh_token in {}", token_file.display()))
}

fn check_url_ok(url: &str, timeout_secs: u64) -> bool {
  let agent = ureq::AgentBuilder::new()
    .timeout(Duration::from_secs(timeout_secs))
    .build();
  match agent.head(url).call() {
    Ok(r) => (200..300).contains(&r.status()),
    Err(_) => false,
  }
}

pub fn is_hugo_site_dir(path: &Path) -> bool {
  path.join("config.toml").is_file()
    || path.join("hugo.toml").is_file()
    || path.join("hugo-source").join("config.toml").is_file()
    || path.join("hugo-source").join("hugo.toml").is_file()
    || path
      .join("themes")
      .join("sanskrit-documentation-theme-hugo")
      .exists()
    || path.join("sitemap.xml").is_file()
}

pub fn discover_vishvasa_sitemaps(vishvasa_root: &Path, verify_http: bool) -> Vec<String> {
  let excluded: HashSet<String> = EXCLUDED_VISHVASA_REPOS
    .iter()
    .map(|s| s.to_string())
    .collect();
  let mut repo_names: HashSet<String> = fs::read_dir(vishvasa_root)
    .ok()
    .into_iter()
    .flatten()
    .flatten()
    .filter(|e| e.path().is_dir())
    .filter_map(|e| e.file_name().into_string().ok())
    .collect();
  repo_names.insert("book-pub".to_string());
  for ex in &excluded {
    repo_names.remove(ex);
  }

  let mut candidates = Vec::new();
  if repo_names.remove("vishvAsa.github.io") {
    candidates.push("https://vishvasa.github.io/sitemap.xml".to_string());
  }
  let mut rest: Vec<String> = repo_names.into_iter().collect();
  rest.sort_by_key(|a| a.to_lowercase());
  for name in rest {
    candidates.push(format!("https://vishvasa.github.io/{name}/sitemap.xml"));
  }

  if !verify_http {
    return candidates;
  }
  candidates
    .into_iter()
    .filter(|u| check_url_ok(u, 10))
    .collect()
}

pub fn discover_org_sitemaps(
  org: &str,
  root_dir: Option<&Path>,
  excluded_repos: &[&str],
  verify_http: bool,
) -> Vec<String> {
  let org_lower = org.to_lowercase();
  let default_root = PathBuf::from(GITLAND_ROOT).join(org);
  let root_p = root_dir.unwrap_or(&default_root);

  if org_lower == "vishvasa" {
    return discover_vishvasa_sitemaps(root_p, verify_http);
  }

  let excluded: HashSet<String> = excluded_repos.iter().map(|s| s.to_lowercase()).collect();
  let root_repo_name = format!("{org_lower}.github.io");
  let mut candidates = Vec::new();
  let mut sub_repos = Vec::new();

  if root_p.is_dir() {
    let mut entries: Vec<PathBuf> = fs::read_dir(root_p)
      .ok()
      .into_iter()
      .flatten()
      .flatten()
      .map(|e| e.path())
      .collect();
    entries.sort_by_key(|p| {
      p.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase()
    });
    for entry in entries {
      if !entry.is_dir() {
        continue;
      }
      let Some(name) = entry.file_name().and_then(|s| s.to_str()) else {
        continue;
      };
      if excluded.contains(&name.to_lowercase()) {
        continue;
      }
      if name.to_lowercase() == root_repo_name {
        candidates.insert(0, format!("https://{org_lower}.github.io/sitemap.xml"));
      } else if is_hugo_site_dir(&entry) {
        sub_repos.push(name.to_string());
      }
    }
  }

  for name in sub_repos {
    candidates.push(format!("https://{org_lower}.github.io/{name}/sitemap.xml"));
  }

  if !verify_http {
    return candidates;
  }
  candidates
    .into_iter()
    .filter(|u| check_url_ok(u, 10))
    .collect()
}

pub fn discover_all_sitemaps(gitland_root: &Path, verify_http: bool) -> Vec<String> {
  let mut urls = discover_vishvasa_sitemaps(&gitland_root.join("vishvAsa"), verify_http);
  urls.extend(discover_org_sitemaps(
    "sanskrit-coders",
    Some(&gitland_root.join("sanskrit-coders")),
    &[],
    verify_http,
  ));
  for org in STANDALONE_ORG_SITES {
    urls.extend(discover_org_sitemaps(
      org,
      Some(&gitland_root.join(org)),
      &[],
      verify_http,
    ));
  }
  let mut seen = HashSet::new();
  urls.retain(|u| seen.insert(u.clone()));
  urls
}

pub fn parse_sitemap_urls_with_fetcher<F>(xml_bytes: &[u8], fetcher: &mut F) -> Result<Vec<String>, String>
where
  F: FnMut(&str) -> Result<Vec<u8>, String>,
{
  let xml_str = String::from_utf8_lossy(xml_bytes);
  let loc_re = Regex::new(r"(?s)<loc>\s*([^<\s]+)\s*</loc>").unwrap();
  let locs: Vec<String> = loc_re
    .captures_iter(&xml_str)
    .filter_map(|c| c.get(1).map(|m| m.as_str().trim().to_string()))
    .filter(|s| !s.is_empty())
    .collect();

  if xml_str.contains("<sitemapindex") {
    let mut nested = Vec::new();
    for sub_url in locs {
      let bytes = fetcher(&sub_url)?;
      nested.extend(parse_sitemap_urls_with_fetcher(&bytes, fetcher)?);
    }
    return Ok(nested);
  }
  Ok(locs)
}

pub fn parse_sitemap_urls(xml_bytes: &[u8]) -> Result<Vec<String>, String> {
  let agent = ureq::AgentBuilder::new()
    .timeout(Duration::from_secs(15))
    .build();
  parse_sitemap_urls_with_fetcher(xml_bytes, &mut |url| {
    let resp = agent
      .get(url)
      .call()
      .map_err(|e| format!("Failed fetching nested sitemap {url}: {e}"))?;
    let mut buf = Vec::new();
    use std::io::Read;
    resp
      .into_reader()
      .read_to_end(&mut buf)
      .map_err(|e| format!("Failed reading nested sitemap {url}: {e}"))?;
    Ok(buf)
  })
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IndexNowEntry {
  pub host: String,
  pub count: usize,
  pub total_host_urls: usize,
  #[serde(rename = "keyLocation")]
  pub key_location: String,
  pub status: Value,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
}

pub trait IndexNowTransport {
  fn get(&mut self, url: &str) -> Result<Vec<u8>, String>;
  fn post_json(&mut self, url: &str, body: &str) -> Result<(u16, String), String>;
}

pub struct LiveIndexNowTransport {
  agent: ureq::Agent,
}

impl LiveIndexNowTransport {
  pub fn new() -> Self {
    Self {
      agent: ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .build(),
    }
  }
}

impl IndexNowTransport for LiveIndexNowTransport {
  fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
    let resp = self
      .agent
      .get(url)
      .call()
      .map_err(|e| format!("GET {url} failed: {e}"))?;
    let mut buf = Vec::new();
    use std::io::Read;
    resp
      .into_reader()
      .read_to_end(&mut buf)
      .map_err(|e| format!("Read {url} failed: {e}"))?;
    Ok(buf)
  }

  fn post_json(&mut self, url: &str, body: &str) -> Result<(u16, String), String> {
    match self
      .agent
      .post(url)
      .set("Content-Type", "application/json; charset=utf-8")
      .send_string(body)
    {
      Ok(resp) => {
        let code = resp.status();
        let text = resp.into_string().unwrap_or_default();
        Ok((code, text))
      }
      Err(ureq::Error::Status(code, resp)) => {
        let text = resp.into_string().unwrap_or_default();
        Ok((code, text))
      }
      Err(e) => Err(format!("POST {url} failed: {e}")),
    }
  }
}

pub fn submit_indexnow_with_transport(
  sitemap_urls: &[String],
  key: &str,
  key_location: Option<&str>,
  dry_run: bool,
  batch_size: usize,
  retry_wait_seconds: f64,
  transport: &mut dyn IndexNowTransport,
) -> Result<Vec<IndexNowEntry>, String> {
  let mut by_host: BTreeMap<String, Vec<String>> = BTreeMap::new();
  for sm_url in sitemap_urls {
    let bytes = transport.get(sm_url)?;
    let urls = parse_sitemap_urls_with_fetcher(&bytes, &mut |sub| transport.get(sub))?;
    let host = Url::parse(sm_url)
      .ok()
      .and_then(|u| u.host_str().map(str::to_string))
      .unwrap_or_default();
    by_host.entry(host).or_default().extend(urls);
  }

  let mut results = Vec::new();
  let effective_batch = batch_size.max(1);
  for (host, raw_urls) in by_host {
    let mut seen = HashSet::new();
    let deduped: Vec<String> = raw_urls
      .into_iter()
      .filter(|u| seen.insert(u.clone()))
      .collect();
    let total_host_urls = deduped.len();
    let kloc = key_location
      .map(str::to_string)
      .unwrap_or_else(|| format!("https://{host}/{key}.txt"));

    for batch in deduped.chunks(effective_batch) {
      if dry_run {
        results.push(IndexNowEntry {
          host: host.clone(),
          count: batch.len(),
          total_host_urls,
          key_location: kloc.clone(),
          status: Value::String("dry_run".to_string()),
          error: None,
        });
        continue;
      }
      let payload = json!({
        "host": host,
        "key": key,
        "keyLocation": kloc,
        "urlList": batch,
      });
      let body = serde_json::to_string(&payload)
        .map_err(|e| format!("Failed serializing IndexNow payload: {e}"))?;
      for attempt in 0..2 {
        let (code, err_txt) = transport.post_json(INDEXNOW_ENDPOINT, &body)?;
        if (200..300).contains(&code) {
          results.push(IndexNowEntry {
            host: host.clone(),
            count: batch.len(),
            total_host_urls,
            key_location: kloc.clone(),
            status: json!(code),
            error: None,
          });
          break;
        }
        if attempt == 0
          && code == 403
          && err_txt.contains("SiteVerificationNotCompleted")
          && retry_wait_seconds > 0.0
        {
          thread::sleep(Duration::from_secs_f64(retry_wait_seconds));
          continue;
        }
        let trunc: String = err_txt.chars().take(300).collect();
        results.push(IndexNowEntry {
          host: host.clone(),
          count: batch.len(),
          total_host_urls,
          key_location: kloc.clone(),
          status: json!(code),
          error: Some(trunc),
        });
        break;
      }
    }
  }
  Ok(results)
}

pub fn submit_indexnow(
  sitemap_urls: &[String],
  key: &str,
  key_location: Option<&str>,
  dry_run: bool,
  batch_size: usize,
  retry_wait_seconds: f64,
) -> Result<Vec<IndexNowEntry>, String> {
  let mut t = LiveIndexNowTransport::new();
  submit_indexnow_with_transport(
    sitemap_urls,
    key,
    key_location,
    dry_run,
    batch_size,
    retry_wait_seconds,
    &mut t,
  )
}

#[derive(Debug, Clone)]
pub struct SiteEntry {
  pub site_url: String,
  pub permission_level: String,
}

pub trait SearchConsoleClient {
  fn list_sites(&mut self) -> Result<Vec<SiteEntry>, String>;
  fn add_site(&mut self, site_url: &str) -> Result<(), String>;
  fn list_sitemaps(&mut self, site_url: &str) -> Result<Vec<String>, String>;
  fn submit_sitemap(&mut self, site_url: &str, feedpath: &str) -> Result<(), String>;
}

pub trait SiteVerificationClient {
  fn insert_web_resource(&mut self, method: &str, site_url: &str) -> Result<(), String>;
}

pub struct LiveGoogleClient {
  token: String,
  agent: ureq::Agent,
}

impl LiveGoogleClient {
  pub fn new(token: String) -> Self {
    Self {
      token,
      agent: ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .build(),
    }
  }

  fn encode_seg(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
  }
}

impl SearchConsoleClient for LiveGoogleClient {
  fn list_sites(&mut self) -> Result<Vec<SiteEntry>, String> {
    let resp = self
      .agent
      .get("https://www.googleapis.com/webmasters/v3/sites")
      .set("Authorization", &format!("Bearer {}", self.token))
      .call()
      .map_err(|e| format!("GSC sites.list failed: {e}"))?;
    let val: Value = serde_json::from_str(&resp.into_string().map_err(|e| e.to_string())?)
      .map_err(|e| format!("Invalid GSC sites JSON: {e}"))?;
    let entries = val
      .get("siteEntry")
      .and_then(Value::as_array)
      .cloned()
      .unwrap_or_default();
    Ok(
      entries
        .into_iter()
        .filter_map(|e| {
          let site_url = e.get("siteUrl")?.as_str()?.to_string();
          let permission_level = e
            .get("permissionLevel")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
          Some(SiteEntry {
            site_url,
            permission_level,
          })
        })
        .collect(),
    )
  }

  fn add_site(&mut self, site_url: &str) -> Result<(), String> {
    let enc = Self::encode_seg(site_url);
    let url = format!("https://www.googleapis.com/webmasters/v3/sites/{enc}");
    self
      .agent
      .put(&url)
      .set("Authorization", &format!("Bearer {}", self.token))
      .set("Content-Length", "0")
      .send_bytes(&[])
      .map_err(|e| format!("GSC sites.add({site_url}) failed: {e}"))?;
    Ok(())
  }

  fn list_sitemaps(&mut self, site_url: &str) -> Result<Vec<String>, String> {
    let enc = Self::encode_seg(site_url);
    let url = format!("https://www.googleapis.com/webmasters/v3/sites/{enc}/sitemaps");
    let resp = self
      .agent
      .get(&url)
      .set("Authorization", &format!("Bearer {}", self.token))
      .call()
      .map_err(|e| format!("GSC sitemaps.list({site_url}) failed: {e}"))?;
    let val: Value = serde_json::from_str(&resp.into_string().map_err(|e| e.to_string())?)
      .map_err(|e| format!("Invalid GSC sitemaps JSON: {e}"))?;
    let items = val
      .get("sitemap")
      .and_then(Value::as_array)
      .cloned()
      .unwrap_or_default();
    Ok(
      items
        .into_iter()
        .filter_map(|s| s.get("path").and_then(Value::as_str).map(str::to_string))
        .collect(),
    )
  }

  fn submit_sitemap(&mut self, site_url: &str, feedpath: &str) -> Result<(), String> {
    let enc_site = Self::encode_seg(site_url);
    let enc_feed = Self::encode_seg(feedpath);
    let url =
      format!("https://www.googleapis.com/webmasters/v3/sites/{enc_site}/sitemaps/{enc_feed}");
    self
      .agent
      .put(&url)
      .set("Authorization", &format!("Bearer {}", self.token))
      .set("Content-Length", "0")
      .send_bytes(&[])
      .map_err(|e| format!("GSC sitemaps.submit({site_url}, {feedpath}) failed: {e}"))?;
    Ok(())
  }
}

impl SiteVerificationClient for LiveGoogleClient {
  fn insert_web_resource(&mut self, method: &str, site_url: &str) -> Result<(), String> {
    let url = format!(
      "https://www.googleapis.com/siteVerification/v1/webResource?verificationMethod={}",
      Self::encode_seg(method)
    );
    let body = json!({ "site": { "type": "SITE", "identifier": site_url } });
    self
      .agent
      .post(&url)
      .set("Authorization", &format!("Bearer {}", self.token))
      .set("Content-Type", "application/json")
      .send_string(&body.to_string())
      .map_err(|e| format!("siteVerification.insert({site_url}) failed: {e}"))?;
    Ok(())
  }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EnsureSitemapsReport {
  pub submitted: Vec<String>,
  pub already_present: Vec<String>,
  pub unregistered: Vec<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub unverified: Vec<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub verified: Vec<String>,
  #[serde(skip_serializing_if = "BTreeMap::is_empty")]
  pub verify_errors: BTreeMap<String, String>,
}

pub fn ensure_sitemaps(
  sitemaps: &[String],
  sc: &mut dyn SearchConsoleClient,
  verif: Option<&mut dyn SiteVerificationClient>,
  verify: bool,
  dry_run: bool,
) -> Result<EnsureSitemapsReport, String> {
  let mut site_entries: HashMap<String, SiteEntry> = sc
    .list_sites()?
    .into_iter()
    .map(|e| (e.site_url.clone(), e))
    .collect();

  let mut existing_by_prop: HashMap<String, HashMap<String, String>> = HashMap::new();
  let mut inaccessible_props: HashSet<String> = HashSet::new();

  let props: Vec<String> = site_entries.keys().cloned().collect();
  for prop in props {
    let perm = site_entries
      .get(&prop)
      .map(|e| e.permission_level.to_lowercase())
      .unwrap_or_default();
    if perm.contains("unverified") {
      inaccessible_props.insert(prop);
      continue;
    }
    match sc.list_sitemaps(&prop) {
      Ok(paths) => {
        let map = paths
          .into_iter()
          .map(|p| (p.to_lowercase(), p))
          .collect::<HashMap<_, _>>();
        existing_by_prop.insert(prop, map);
      }
      Err(err) => {
        let low = err.to_lowercase();
        if low.contains("403") || low.contains("forbidden") {
          inaccessible_props.insert(prop);
        } else {
          return Err(err);
        }
      }
    }
  }

  let mut report = EnsureSitemapsReport::default();
  let mut verif_opt = verif;

  for sm_url in sitemaps {
    let parsed = Url::parse(sm_url).map_err(|e| format!("Invalid URL {sm_url}: {e}"))?;
    let host = parsed.host_str().unwrap_or("");
    let prefix_prop = sm_url
      .rsplit_once("sitemap.xml")
      .map(|(pre, _)| pre.to_string())
      .unwrap_or_else(|| sm_url.clone());
    let root_prop = format!("{}://{host}/", parsed.scheme());
    let domain_prop = format!("sc-domain:{host}");

    let mut target_prop = None;
    for cand in [&prefix_prop, &root_prop, &domain_prop] {
      if site_entries.contains_key(cand.as_str()) {
        target_prop = Some(cand.clone());
        break;
      }
    }

    let need_verify = target_prop
      .as_ref()
      .map(|p| inaccessible_props.contains(p))
      .unwrap_or(true);
    if need_verify && verify && !dry_run {
      if let Some(ref mut vclient) = verif_opt {
        match vclient.insert_web_resource("FILE", &root_prop) {
          Ok(()) => {
            sc.add_site(&root_prop)?;
            site_entries.insert(
              root_prop.clone(),
              SiteEntry {
                site_url: root_prop.clone(),
                permission_level: "siteOwner".to_string(),
              },
            );
            inaccessible_props.remove(&root_prop);
            target_prop = Some(root_prop.clone());
            if !report.verified.contains(&root_prop) {
              report.verified.push(root_prop.clone());
            }
            existing_by_prop.entry(root_prop.clone()).or_default();
          }
          Err(err) => {
            report
              .verify_errors
              .insert(root_prop.clone(), err.chars().take(300).collect());
          }
        }
      }
    }

    let Some(tprop) = target_prop else {
      report.unregistered.push(sm_url.clone());
      continue;
    };
    if inaccessible_props.contains(&tprop) {
      report.unverified.push(sm_url.clone());
      continue;
    }

    let known = existing_by_prop.get(&tprop);
    if known
      .map(|m| m.contains_key(&sm_url.to_lowercase()))
      .unwrap_or(false)
    {
      report.already_present.push(sm_url.clone());
      continue;
    }

    if !dry_run {
      if let Err(err) = sc.submit_sitemap(&tprop, sm_url) {
        let low = err.to_lowercase();
        if low.contains("403") || low.contains("forbidden") {
          report.unverified.push(sm_url.clone());
          continue;
        }
        return Err(err);
      }
    }
    report.submitted.push(sm_url.clone());
  }

  Ok(report)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_discover_vishvasa_sitemaps_without_network() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_sc_v_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    for name in [
      "vishvAsa.github.io",
      "vedAH_yajuH",
      "dyumatsyAH",
      "image-pub",
      "agnirahas.bitbucket.org",
      "rahaShTippanyaH",
      "epigraphy",
      "epigraphy_corpora",
      "coins",
      "epigraphy_karNATa",
    ] {
      fs::create_dir_all(tmp.join(name)).unwrap();
    }
    let urls = discover_vishvasa_sitemaps(&tmp, false);
    assert_eq!(
      urls,
      vec![
        "https://vishvasa.github.io/sitemap.xml",
        "https://vishvasa.github.io/book-pub/sitemap.xml",
        "https://vishvasa.github.io/epigraphy_karNATa/sitemap.xml",
        "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml",
      ]
    );
    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_discover_org_sitemaps_sanskrit_coders() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_sc_org_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("sanskrit-coders.github.io")).unwrap();
    fs::create_dir_all(tmp.join("llm-eval")).unwrap();
    fs::write(tmp.join("llm-eval/config.toml"), "").unwrap();
    fs::create_dir_all(tmp.join("doc_curation")).unwrap();

    let urls = discover_org_sitemaps("sanskrit-coders", Some(&tmp), &[], false);
    assert_eq!(
      urls,
      vec![
        "https://sanskrit-coders.github.io/sitemap.xml",
        "https://sanskrit-coders.github.io/llm-eval/sitemap.xml",
      ]
    );
    let _ = fs::remove_dir_all(&tmp);
  }

  struct FakeSc {
    sites: Vec<SiteEntry>,
    sitemaps: HashMap<String, Vec<String>>,
    fail_list_403: bool,
    added_sites: Vec<String>,
    submitted_calls: Vec<(String, String)>,
  }

  impl SearchConsoleClient for FakeSc {
    fn list_sites(&mut self) -> Result<Vec<SiteEntry>, String> {
      Ok(self.sites.clone())
    }
    fn add_site(&mut self, site_url: &str) -> Result<(), String> {
      self.added_sites.push(site_url.to_string());
      Ok(())
    }
    fn list_sitemaps(&mut self, site_url: &str) -> Result<Vec<String>, String> {
      if self.fail_list_403 {
        return Err("403 Forbidden".to_string());
      }
      Ok(self.sitemaps.get(site_url).cloned().unwrap_or_default())
    }
    fn submit_sitemap(&mut self, site_url: &str, feedpath: &str) -> Result<(), String> {
      self
        .submitted_calls
        .push((site_url.to_string(), feedpath.to_string()));
      Ok(())
    }
  }

  struct FakeVerif {
    verified: Vec<(String, String)>,
  }

  impl SiteVerificationClient for FakeVerif {
    fn insert_web_resource(&mut self, method: &str, site_url: &str) -> Result<(), String> {
      self
        .verified
        .push((method.to_string(), site_url.to_string()));
      Ok(())
    }
  }

  #[test]
  fn test_ensure_sitemaps_submits_only_missing() {
    let sitemaps = vec![
      "https://vishvasa.github.io/sitemap.xml".to_string(),
      "https://vishvasa.github.io/book-pub/sitemap.xml".to_string(),
      "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml".to_string(),
    ];
    let mut sm_map = HashMap::new();
    sm_map.insert(
      "https://vishvasa.github.io/".to_string(),
      vec!["https://vishvasa.github.io/sitemap.xml".to_string()],
    );
    let mut sc = FakeSc {
      sites: vec![SiteEntry {
        site_url: "https://vishvasa.github.io/".to_string(),
        permission_level: "siteOwner".to_string(),
      }],
      sitemaps: sm_map,
      fail_list_403: false,
      added_sites: Vec::new(),
      submitted_calls: Vec::new(),
    };

    let rep = ensure_sitemaps(&sitemaps, &mut sc, None, false, false).unwrap();
    assert_eq!(
      rep.already_present,
      vec!["https://vishvasa.github.io/sitemap.xml"]
    );
    assert_eq!(
      rep.submitted,
      vec![
        "https://vishvasa.github.io/book-pub/sitemap.xml",
        "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml",
      ]
    );
    assert!(rep.unregistered.is_empty());
    assert_eq!(
      sc.submitted_calls,
      vec![
        (
          "https://vishvasa.github.io/".to_string(),
          "https://vishvasa.github.io/book-pub/sitemap.xml".to_string()
        ),
        (
          "https://vishvasa.github.io/".to_string(),
          "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml".to_string()
        ),
      ]
    );
  }

  #[test]
  fn test_ensure_sitemaps_handles_unverified_403() {
    let mut sc = FakeSc {
      sites: vec![SiteEntry {
        site_url: "https://sanskrit-coders.github.io/".to_string(),
        permission_level: "siteUnverifiedUser".to_string(),
      }],
      sitemaps: HashMap::new(),
      fail_list_403: true,
      added_sites: Vec::new(),
      submitted_calls: Vec::new(),
    };
    let sitemaps = vec![
      "https://sanskrit-coders.github.io/sitemap.xml".to_string(),
      "https://sanskrit-coders.github.io/llm-eval/sitemap.xml".to_string(),
    ];
    let rep = ensure_sitemaps(&sitemaps, &mut sc, None, false, false).unwrap();
    assert!(rep.submitted.is_empty());
    assert_eq!(rep.unverified, sitemaps);
  }

  struct FakeIndexNow {
    xml: Vec<u8>,
    posts: Vec<(String, String)>,
  }

  impl IndexNowTransport for FakeIndexNow {
    fn get(&mut self, _url: &str) -> Result<Vec<u8>, String> {
      Ok(self.xml.clone())
    }
    fn post_json(&mut self, url: &str, body: &str) -> Result<(u16, String), String> {
      self.posts.push((url.to_string(), body.to_string()));
      Ok((202, String::new()))
    }
  }

  #[test]
  fn test_parse_sitemap_and_indexnow_chunking() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://sanskrit-coders.github.io/llm-eval/</loc></url>
  <url><loc>https://sanskrit-coders.github.io/llm-eval/ocr/comparison/</loc></url>
</urlset>"#;
    assert_eq!(
      parse_sitemap_urls(xml).unwrap(),
      vec![
        "https://sanskrit-coders.github.io/llm-eval/",
        "https://sanskrit-coders.github.io/llm-eval/ocr/comparison/",
      ]
    );

    let mut t = FakeIndexNow {
      xml: xml.to_vec(),
      posts: Vec::new(),
    };
    let out = submit_indexnow_with_transport(
      &["https://sanskrit-coders.github.io/llm-eval/sitemap.xml".to_string()],
      "deadbeef1234",
      None,
      false,
      10000,
      0.0,
      &mut t,
    )
    .unwrap();
    assert_eq!(
      out,
      vec![IndexNowEntry {
        host: "sanskrit-coders.github.io".to_string(),
        count: 2,
        total_host_urls: 2,
        key_location: "https://sanskrit-coders.github.io/deadbeef1234.txt".to_string(),
        status: json!(202),
        error: None,
      }]
    );
    assert_eq!(t.posts[0].0, INDEXNOW_ENDPOINT);
    assert!(t.posts[0].1.contains("\"deadbeef1234\""));

    let xml3 = br#"<urlset>
  <url><loc>https://sanskrit-coders.github.io/a</loc></url>
  <url><loc>https://sanskrit-coders.github.io/b</loc></url>
  <url><loc>https://sanskrit-coders.github.io/c</loc></url>
</urlset>"#;
    let mut t3 = FakeIndexNow {
      xml: xml3.to_vec(),
      posts: Vec::new(),
    };
    let out3 = submit_indexnow_with_transport(
      &["https://sanskrit-coders.github.io/sitemap.xml".to_string()],
      "k1",
      None,
      false,
      2,
      0.0,
      &mut t3,
    )
    .unwrap();
    assert_eq!(
      out3.iter().map(|e| e.count).collect::<Vec<_>>(),
      vec![2, 1]
    );
    assert_eq!(t3.posts.len(), 2);
  }

  #[test]
  fn test_account_routing_and_verify_flow() {
    assert_eq!(
      account_for_sitemap("https://hindutva.github.io/sitemap.xml"),
      "kashcidv"
    );
    assert_eq!(
      account_for_sitemap("https://become-hindu.github.io/sitemap.xml"),
      "kashcidv"
    );
    assert_eq!(
      account_for_sitemap("https://sanskrit-coders.github.io/llm-eval/sitemap.xml"),
      "main"
    );

    let mut sc = FakeSc {
      sites: Vec::new(),
      sitemaps: HashMap::new(),
      fail_list_403: false,
      added_sites: Vec::new(),
      submitted_calls: Vec::new(),
    };
    let mut verif = FakeVerif {
      verified: Vec::new(),
    };
    let rep = ensure_sitemaps(
      &[
        "https://sanskrit-coders.github.io/sitemap.xml".to_string(),
        "https://sanskrit-coders.github.io/llm-eval/sitemap.xml".to_string(),
      ],
      &mut sc,
      Some(&mut verif),
      true,
      false,
    )
    .unwrap();
    assert_eq!(
      verif.verified,
      vec![(
        "FILE".to_string(),
        "https://sanskrit-coders.github.io/".to_string()
      )]
    );
    assert_eq!(
      sc.added_sites,
      vec!["https://sanskrit-coders.github.io/".to_string()]
    );
    assert_eq!(
      rep.verified,
      vec!["https://sanskrit-coders.github.io/".to_string()]
    );
    assert_eq!(rep.submitted.len(), 2);
  }
}
