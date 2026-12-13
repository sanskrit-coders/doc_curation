//! Port of `doc_curation.sanskrit.grammar_lookup`.
//!
//! Fast lookup and citation-verification helpers for Pāṇini grammar and Vedic svara dicts.
//! Reads local `aShTAdhyAyI-com-data` JSON files and StarDict `.babylon` files.

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::{DocError, Result};

pub const DEFAULT_ASHTADHYAYI_DATA_DIR: &str = "~/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data";
pub const DEFAULT_DICTS_DIR: &str = "~/gitland/indic-dict/dicts";
pub const DEFAULT_COMMS: &[&str] = &["kashika", "balamanorama", "padamanjari", "sutrartha_english"];

fn dev_to_ascii_re() -> &'static Regex {
  // not used for translation, but keep placeholder
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"").unwrap())
}

fn non_panini_prefix_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"(?i)(ऋग्|ऋ॰|अथर्व|अ॰|तै॰|तैत्ति|वाज|श॰|शत|मै॰|काठ|तन्त्रा|पञ्चविं|अमर|उणा|प०उ०|फिट्|फि॰|महाभा|काशि|बालम|निघ|निरु|एकाग्नि|मीमां|जैमि|मार्कण्डेय|मालिनी|प्रयोग|ताण्ड्य|RV|AV|TS|TB|TA|TĀ|VS|SB|ŚB|MS|KS|Phiṭ|Uṇādi|PB|Amara|Jaimini|MVT)").unwrap())
}

fn citation_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"(?P<prefix>^|[^०-९0-9.])(?P<num>[१-८1-8]\.[१-४1-4]\.[०-९0-9]{1,3})(?P<suffix>[^०-९0-9.]|$)").unwrap())
}

fn expanduser(p: &str) -> PathBuf {
  if p == "~" {
    if let Ok(home) = std::env::var("HOME") { return PathBuf::from(home); }
  }
  if let Some(rest) = p.strip_prefix("~/") {
    if let Ok(home) = std::env::var("HOME") { return PathBuf::from(home).join(rest); }
  }
  PathBuf::from(p)
}

pub fn default_ashtadhyayi_dir() -> PathBuf {
  let o = std::env::var("ASHTADHYAYI_DATA_DIR").unwrap_or_default();
  let o = o.trim();
  if o.is_empty() { expanduser(DEFAULT_ASHTADHYAYI_DATA_DIR) } else { expanduser(o) }
}

pub fn default_dicts_dir() -> PathBuf {
  let o = std::env::var("INDIC_DICTS_DIR").unwrap_or_default();
  let o = o.trim();
  if o.is_empty() { expanduser(DEFAULT_DICTS_DIR) } else { expanduser(o) }
}

fn dev_to_ascii(s: &str) -> String {
  s.chars().map(|c| match c {
    '०' => '0', '१' => '1', '२' => '2', '३' => '3', '४' => '4',
    '५' => '5', '६' => '6', '७' => '7', '८' => '8', '९' => '9',
    _ => c,
  }).collect()
}

pub fn to_sutra_id(dotted_or_id: &str) -> Result<String> {
  let cleaned = dev_to_ascii(dotted_or_id.trim());
  if cleaned.contains('.') {
    let parts: Vec<&str> = cleaned.split('.').collect();
    if parts.len() != 3 || !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
      return Err(DocError::msg(format!("Invalid dotted sūtra reference: {:?}", dotted_or_id)));
    }
    let a: i64 = parts[0].parse().map_err(|_| DocError::msg(format!("Invalid dotted sūtra reference: {:?}", dotted_or_id)))?;
    let p: i64 = parts[1].parse().map_err(|_| DocError::msg(format!("Invalid dotted sūtra reference: {:?}", dotted_or_id)))?;
    let n: i64 = parts[2].parse().map_err(|_| DocError::msg(format!("Invalid dotted sūtra reference: {:?}", dotted_or_id)))?;
    return Ok(format!("{}{}{:03}", a, p, n));
  }
  Ok(cleaned)
}

pub fn to_dotted_sutra(sutra_row: &Value) -> String {
  let a = sutra_row.get("a").and_then(|v| v.as_i64()).unwrap_or(0);
  let p = sutra_row.get("p").and_then(|v| v.as_i64()).unwrap_or(0);
  let n = sutra_row.get("n").and_then(|v| v.as_i64()).unwrap_or(0);
  format!("{}.{}.{}", a, p, n)
}

type SutraMap = HashMap<String, Value>;
type CommMap = HashMap<String, String>;

fn sutra_cache() -> &'static Mutex<HashMap<String, SutraMap>> {
  static C: OnceLock<Mutex<HashMap<String, SutraMap>>> = OnceLock::new();
  C.get_or_init(|| Mutex::new(HashMap::new()))
}
fn comm_cache() -> &'static Mutex<HashMap<String, CommMap>> {
  static C: OnceLock<Mutex<HashMap<String, CommMap>>> = OnceLock::new();
  C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn data_dir_key(data_dir: Option<&Path>) -> String {
  data_dir.map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| default_ashtadhyayi_dir().to_string_lossy().to_string())
}

pub fn load_sutras(data_dir: Option<&Path>) -> Result<SutraMap> {
  let base = data_dir.map(PathBuf::from).unwrap_or_else(default_ashtadhyayi_dir);
  let key = base.to_string_lossy().to_string();
  if let Some(m) = sutra_cache().lock().unwrap().get(&key) {
    return Ok(m.clone());
  }
  let path = base.join("sutraani").join("data.txt");
  let text = fs::read_to_string(&path).map_err(|e| DocError::msg(format!("{}: {}", path.display(), e)))?;
  let raw: Value = serde_json::from_str(&text).map_err(|e| DocError::msg(format!("{}: {}", path.display(), e)))?;
  let mut out: SutraMap = HashMap::new();
  if let Some(arr) = raw.get("data").and_then(|v| v.as_array()) {
    for row in arr {
      if let Some(i) = row.get("i") {
        let id = match i {
          Value::String(s) => s.clone(),
          Value::Number(n) => n.to_string(),
          _ => continue,
        };
        out.insert(id, row.clone());
      }
    }
  }
  sutra_cache().lock().unwrap().insert(key, out.clone());
  Ok(out)
}

pub fn load_commentary(comm: &str, data_dir: Option<&Path>) -> Result<CommMap> {
  let base = data_dir.map(PathBuf::from).unwrap_or_else(default_ashtadhyayi_dir);
  let key = format!("{}::{}", base.to_string_lossy(), comm);
  if let Some(m) = comm_cache().lock().unwrap().get(&key) {
    return Ok(m.clone());
  }
  let path = base.join("sutraani").join(format!("{}.txt", comm));
  if !path.exists() {
    return Ok(HashMap::new());
  }
  let text = fs::read_to_string(&path).map_err(|e| DocError::msg(format!("{}: {}", path.display(), e)))?;
  let raw: Value = serde_json::from_str(&text).map_err(|e| DocError::msg(format!("{}: {}", path.display(), e)))?;
  let mut out: CommMap = HashMap::new();
  if let Some(obj) = raw.as_object() {
    for (k, v) in obj {
      if let Some(s) = v.as_str() { out.insert(k.clone(), s.to_string()); }
      else { out.insert(k.clone(), v.to_string()); }
    }
  }
  comm_cache().lock().unwrap().insert(key, out.clone());
  Ok(out)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SutraInfo {
  pub id: String,
  pub dotted: String,
  pub sutra: String,
  pub anuvrtti: String,
  pub commentaries: HashMap<String, String>,
}

pub fn lookup_sutra(sutra_ref: &str, comms: &[&str], data_dir: Option<&Path>) -> Result<Option<SutraInfo>> {
  let smap = load_sutras(data_dir)?;
  let sid = to_sutra_id(sutra_ref)?;
  let Some(row) = smap.get(&sid) else { return Ok(None); };
  let mut commentaries: HashMap<String, String> = HashMap::new();
  for comm in comms {
    let cmap = load_commentary(comm, data_dir)?;
    if let Some(txt) = cmap.get(&sid) {
      if !txt.is_empty() { commentaries.insert((*comm).to_string(), txt.clone()); }
    }
  }
  Ok(Some(SutraInfo {
    id: sid,
    dotted: to_dotted_sutra(row),
    sutra: row.get("s").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    anuvrtti: row.get("ss").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    commentaries,
  }))
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SutraHit {
  pub id: String,
  pub dotted: String,
  pub sutra: String,
  pub anuvrtti: String,
}

pub fn search_sutras(term: &str, data_dir: Option<&Path>, max_results: usize) -> Result<Vec<SutraHit>> {
  let smap = load_sutras(data_dir)?;
  // Preserve insertion order not guaranteed by HashMap; Python iterates dict values in insertion order of JSON load (py3.7+ preserves).
  // We loaded into HashMap losing order. For determinism, collect and sort by numeric id.
  let mut rows: Vec<&Value> = smap.values().collect();
  rows.sort_by_key(|r| r.get("i").and_then(|v| v.as_str()).unwrap_or("").to_string());
  let mut hits = Vec::new();
  for row in rows {
    let s = row.get("s").and_then(|v| v.as_str()).unwrap_or("");
    let ss = row.get("ss").and_then(|v| v.as_str()).unwrap_or("");
    if s.contains(term) || ss.contains(term) {
      hits.push(SutraHit {
        id: row.get("i").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        dotted: to_dotted_sutra(row),
        sutra: s.to_string(),
        anuvrtti: ss.to_string(),
      });
      if hits.len() >= max_results { break; }
    }
  }
  Ok(hits)
}

fn norm_devanagari(text: &str) -> String {
  let stripped: String = text.chars().filter(|c| !matches!(*c, '॒'|'॑'|'᳓'|'᳙'|'᳘'|'᳜'|'ः'|'ँ'|'ं'|'\u{200c}'|'\u{200d}')).collect();
  stripped.chars().filter(|&c| ('\u{0900}'..='\u{097F}').contains(&c)).collect()
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CitationFinding {
  pub kind: String,
  pub dotted: String,
  pub actual: Option<String>,
  pub context: String,
}

pub fn verify_sutra_citations(text: &str, data_dir: Option<&Path>) -> Result<Vec<CitationFinding>> {
  let smap = load_sutras(data_dir)?;
  let mut by_dotted: HashMap<String, String> = HashMap::new();
  for row in smap.values() {
    by_dotted.insert(to_dotted_sutra(row), row.get("s").and_then(|v| v.as_str()).unwrap_or("").to_string());
  }
  let mut findings: Vec<CitationFinding> = Vec::new();
  let text_s = text;
  // Use a simpler manual scan to mimic Python lookbehind/lookahead behavior.
  let _chars: Vec<(usize, char)> = text_s.char_indices().collect();
  // Find matches of pattern (?<![०-९0-9.])([१-८1-8]\.[१-४1-4]\.[०-९0-9]{1,3})(?![०-९0-9.])
  let re = Regex::new(r"[१-८1-8]\.[१-४1-4]\.[०-९0-9]{1,3}").unwrap();
  for m in re.find_iter(text_s) {
    let start = m.start();
    let end = m.end();
    // check boundaries
    let prev_ok = if start == 0 { true } else {
      let prev = text_s[..start].chars().last().unwrap();
      !("०१२३४५६७८९0123456789.".contains(prev))
    };
    let next_ok = if end >= text_s.len() { true } else {
      let next = text_s[end..].chars().next().unwrap();
      !("०१२३४५६७८९0123456789.".contains(next))
    };
    if !prev_ok || !next_ok { continue; }
    let num_raw = m.as_str();
    // Python windows are in CHAR indices: pre = text[max(0,start-45):start], post = text[end:end+55].
    let all_chars: Vec<char> = text_s.chars().collect();
    let char_start = text_s[..start].chars().count();
    let char_end = text_s[..end].chars().count();
    let pre_window: String = all_chars[char_start.saturating_sub(45)..char_start].iter().collect();
    let pre_line_owned = pre_window.rsplit('\n').next().unwrap_or(&pre_window).to_string();
    let post_hi = (char_end + 55).min(all_chars.len());
    let post_window: String = all_chars[char_end..post_hi].iter().collect();
    let post_line_owned = post_window.split('\n').next().unwrap_or(&post_window).to_string();
    let pre_line = &pre_line_owned;
    let post_line = &post_line_owned;
    let tail30: String = pre_line.chars().rev().take(30).collect::<String>().chars().rev().collect();
    if non_panini_prefix_re().is_match(&tail30) { continue; }
    let dotted = dev_to_ascii(num_raw);
    let parts: Vec<i64> = dotted.split('.').filter_map(|x| x.parse().ok()).collect();
    if parts.len() != 3 { continue; }
    let dotted_norm = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
    let actual = by_dotted.get(&dotted_norm).cloned();
    let pre25: String = pre_line.chars().rev().take(25).collect::<String>().chars().rev().collect();
    let post35: String = post_line.chars().take(35).collect();
    let ctx = format!("{}{}{}", pre25, num_raw, post35).trim().to_string();
    if actual.is_none() {
      findings.push(CitationFinding { kind: "invalid_id".to_string(), dotted: dotted_norm, actual: None, context: ctx });
      continue;
    }
    let actual_s = actual.clone().unwrap();
    let anorm = norm_devanagari(&actual_s);
    let pre35: String = pre_line.chars().rev().take(35).collect::<String>().chars().rev().collect();
    let post45: String = post_line.chars().take(45).collect();
    let ctx_norm = norm_devanagari(&format!("{}{}", pre35, post45));
    if anorm.chars().count() >= 4 {
      let prefix4: String = anorm.chars().take(4).collect();
      if !ctx_norm.contains(&prefix4) {
        let post25: String = post_line.chars().take(25).collect();
        let q_after = Regex::new(r#"[`«"'‘“][ऀ-ॿ]{3,}"#).unwrap().is_match(&post25);
        let pre25b: String = pre_line.chars().rev().take(25).collect::<String>().chars().rev().collect();
        let q_before = Regex::new(r#"[ऀ-ॿ]{3,}[`»"'’”]\s*[\(\[]?\s*$"#).unwrap().is_match(&pre25b);
        if q_after || q_before {
          findings.push(CitationFinding { kind: "text_mismatch".to_string(), dotted: dotted_norm, actual: Some(actual_s), context: ctx });
        }
      }
    }
  }
  Ok(findings)
}

pub fn lookup_babylon(word: &str, babylon_paths: &[PathBuf], max_per_dict: usize, max_chars: usize) -> HashMap<String, Vec<String>> {
  let mut results: HashMap<String, Vec<String>> = HashMap::new();
  for bpath in babylon_paths {
    if !bpath.exists() { continue; }
    let name = bpath.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let text = match fs::read_to_string(bpath) {
      Ok(t) => t,
      Err(_) => continue,
    };
    let mut hits: Vec<String> = Vec::new();
    for entry in text.split("\n\n") {
      let mut parts = entry.splitn(2, '\n');
      let head = parts.next().unwrap_or("");
      let body = parts.next().unwrap_or("");
      if head.split('|').any(|h| h == word) {
        let mut s = body.trim().replace('\n', " ");
        if s.chars().count() > max_chars {
          s = s.chars().take(max_chars).collect();
        }
        hits.push(s);
        if hits.len() >= max_per_dict { break; }
      }
    }
    if !hits.is_empty() { results.insert(name, hits); }
  }
  results
}

pub fn lookup_svara(word: &str, dicts_dir: Option<&Path>, max_per_dict: usize) -> HashMap<String, Vec<String>> {
  let base = dicts_dir.map(PathBuf::from).unwrap_or_else(default_dicts_dir);
  let pattern = base.join("stardict-sanskrit-kAvya").join("*svara*").join("*.babylon");
  let mut paths: Vec<PathBuf> = glob_simple(&pattern);
  paths.sort();
  lookup_babylon(word, &paths, max_per_dict, 260)
}

fn glob_simple(pattern: &Path) -> Vec<PathBuf> {
  // Minimal glob for patterns like .../*svara*/*.babylon
  let s = pattern.to_string_lossy().to_string();
  // split on '*' segments
  // We'll implement a simple walker for the specific pattern used here.
  // Pattern: <base>/stardict-sanskrit-kAvya/*svara*/*.babylon
  // Find the first '*' component.
  let parts: Vec<&str> = s.split('/').collect();
  // find index of first part containing '*'
  let mut prefix = PathBuf::from("/");
  if !s.starts_with('/') {
    prefix = PathBuf::new();
  }
  let mut i = 0usize;
  while i < parts.len() && !parts[i].contains('*') {
    if i == 0 && parts[i].is_empty() {
      // root
    } else if i == 0 && !s.starts_with('/') {
      prefix = PathBuf::from(parts[i]);
    } else {
      prefix = prefix.join(parts[i]);
    }
    i += 1;
  }
  if i >= parts.len() { return if prefix.exists() { vec![prefix] } else { vec![] }; }
  let mut current: Vec<PathBuf> = vec![prefix];
  while i < parts.len() {
    let pat = parts[i];
    let mut next: Vec<PathBuf> = Vec::new();
    let re_pat = format!("^{}$", regex::escape(pat).replace(r"\*", ".*"));
    let re = Regex::new(&re_pat).unwrap_or_else(|_| Regex::new("^.*$").unwrap());
    for dir in &current {
      if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
          let name = e.file_name().to_string_lossy().to_string();
          if re.is_match(&name) {
            next.push(e.path());
          }
        }
      }
    }
    current = next;
    i += 1;
  }
  current.into_iter().filter(|p| p.is_file()).collect()
}

pub fn lookup_mw(word: &str, dicts_dir: Option<&Path>, max_entries: usize) -> Vec<String> {
  let base = dicts_dir.map(PathBuf::from).unwrap_or_else(default_dicts_dir);
  let mw_path = base.join("stardict-sanskrit").join("sa-head").join("en-entries").join("mw-cologne").join("mw-cologne.babylon");
  let res = lookup_babylon(word, &[mw_path], max_entries, 400);
  res.get("mw-cologne").cloned().unwrap_or_default()
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct VerifyResult {
  pub kind: String,
  pub dotted: String,
  pub actual: Option<String>,
  pub context: String,
}

/// CLI entry point. Returns exit code.
pub fn main(argv: &[String]) -> i32 {
  // Minimal arg parsing to match Python CLI.
  let mut args = argv.to_vec();
  // skip program name if present
  let mut data_dir: Option<PathBuf> = None;
  let mut dicts_dir: Option<PathBuf> = None;
  let mut i = 0usize;
  // parse global options
  while i < args.len() {
    if args[i] == "--data-dir" && i + 1 < args.len() {
      data_dir = Some(expanduser(&args[i+1]));
      args.drain(i..=i+1);
      continue;
    }
    if args[i] == "--dicts-dir" && i + 1 < args.len() {
      dicts_dir = Some(expanduser(&args[i+1]));
      args.drain(i..=i+1);
      continue;
    }
    i += 1;
  }
  if args.is_empty() { eprintln!("Usage: grammar_lookup <cmd> ..."); return 1; }
  let cmd = args[0].as_str();
  let rest = &args[1..];
  match cmd {
    "sutra" => {
      let mut comms: Vec<String> = DEFAULT_COMMS.iter().map(|s| s.to_string()).collect();
      let mut limit: usize = 800;
      let mut ids: Vec<String> = Vec::new();
      let mut j = 0usize;
      while j < rest.len() {
        if rest[j] == "--comms" && j + 1 < rest.len() {
          comms = rest[j+1].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
          j += 2; continue;
        }
        if rest[j] == "--limit" && j + 1 < rest.len() {
          limit = rest[j+1].parse().unwrap_or(800);
          j += 2; continue;
        }
        ids.push(rest[j].clone());
        j += 1;
      }
      let comm_refs: Vec<&str> = comms.iter().map(|s| s.as_str()).collect();
      for q in ids {
        match lookup_sutra(&q, &comm_refs, data_dir.as_deref()) {
          Ok(Some(info)) => {
            println!("=== {} ({}): {} ===", info.dotted, info.id, info.sutra);
            if !info.anuvrtti.is_empty() { println!("ANUVRTTI: {}", info.anuvrtti); }
            for comm in &comms {
              if let Some(txt) = info.commentaries.get(comm) {
                let snippet: String = txt.chars().take(limit).collect();
                println!("[{}]: {}", comm, snippet);
              }
            }
            println!();
          }
          Ok(None) => { println!("NOT FOUND: {}", q); }
          Err(e) => { eprintln!("Error: {}", e); return 1; }
        }
      }
      0
    }
    "search" => {
      if rest.is_empty() { eprintln!("search requires term"); return 1; }
      let term = &rest[0];
      let mut max_results: usize = 30;
      let mut j = 1usize;
      while j < rest.len() {
        if rest[j] == "--max" && j + 1 < rest.len() { max_results = rest[j+1].parse().unwrap_or(30); j += 2; continue; }
        j += 1;
      }
      match search_sutras(term, data_dir.as_deref(), max_results) {
        Ok(hits) => { for h in hits { println!("{} ({}): {}", h.dotted, h.id, h.sutra); } 0 }
        Err(e) => { eprintln!("Error: {}", e); 1 }
      }
    }
    "svara" => {
      if rest.is_empty() { eprintln!("svara requires word"); return 1; }
      let word = &rest[0];
      let res = lookup_svara(word, dicts_dir.as_deref(), 4);
      let mut keys: Vec<_> = res.keys().cloned().collect();
      keys.sort();
      for name in keys {
        println!("[{}]", name);
        for entry in &res[&name] { println!("   {}", entry); }
      }
      0
    }
    "mw" => {
      if rest.is_empty() { eprintln!("mw requires word"); return 1; }
      let hits = lookup_mw(&rest[0], dicts_dir.as_deref(), 6);
      for entry in hits { println!("MW: {}", entry); }
      0
    }
    "verify" => {
      let mut rc = 0i32;
      for fpath in rest {
        let text = match fs::read_to_string(fpath) { Ok(t) => t, Err(e) => { eprintln!("{}: {}", fpath, e); rc = 1; continue; } };
        match verify_sutra_citations(&text, data_dir.as_deref()) {
          Ok(findings) => {
            for item in findings {
              rc = 1;
              println!("[{}] {} | {} (actual={}) | {}", item.kind, fpath, item.dotted, item.actual.as_deref().unwrap_or("None"), item.context);
            }
          }
          Err(e) => { eprintln!("{}: {}", fpath, e); rc = 1; }
        }
      }
      if rc == 0 { println!("All Pāṇini sūtra citations verified."); }
      rc
    }
    _ => { eprintln!("Unknown command: {}", cmd); 1 }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::fs;
  use std::path::Path;

  fn sample_data(tmp: &Path) -> (PathBuf, PathBuf) {
    let sutraani = tmp.join("ashtadhyayi").join("sutraani");
    fs::create_dir_all(&sutraani).unwrap();
    let data = serde_json::json!({"name":"sutraani","data":[
      {"i":"61223","a":6,"p":1,"n":223,"s":"समासस्य","ss":"अन्तः उदात्तः"},
      {"i":"62049","a":6,"p":2,"n":49,"s":"गतिरनन्तरः","ss":"क्ते कर्मणि पूर्वपदं प्रकृतिस्वरम्"},
      {"i":"81028","a":8,"p":1,"n":28,"s":"तिङ्ङतिङः","ss":"अनुदात्तं सर्वमपादादौ"}
    ]});
    fs::write(sutraani.join("data.txt"), serde_json::to_string(&data).unwrap()).unwrap();
    fs::write(sutraani.join("kashika.txt"), serde_json::to_string(&serde_json::json!({"62049":"थाथादिस्वरापवादो योगः। समुब्जितः।"})).unwrap()).unwrap();
    let dicts = tmp.join("dicts");
    let svara_dir = dicts.join("stardict-sanskrit-kAvya").join("rv-padasvara-dev");
    fs::create_dir_all(&svara_dir).unwrap();
    fs::write(svara_dir.join("rv-padasvara-dev.babylon"), "विष्णवे|viShNave\nवि᳓ष्णवे (13) 1.154.3\n\nअप्सु|apsu\nअप्-सु᳓ (51) 6.1.171\n").unwrap();
    let mw_dir = dicts.join("stardict-sanskrit").join("sa-head").join("en-entries").join("mw-cologne");
    fs::create_dir_all(&mw_dir).unwrap();
    fs::write(mw_dir.join("mw-cologne.babylon"), "वार्त|vArta\nunsubstantial, worthless (असार)\n").unwrap();
    (tmp.join("ashtadhyayi"), dicts)
  }

  #[test]
  fn test_to_sutra_id() {
    assert_eq!(to_sutra_id("6.1.223").unwrap(), "61223");
    assert_eq!(to_sutra_id("६.२.४९").unwrap(), "62049");
    assert_eq!(to_sutra_id("81028").unwrap(), "81028");
    assert!(to_sutra_id("6.1").is_err());
  }

  #[test]
  fn test_lookup_and_search() {
    let tmp = std::env::temp_dir().join(format!("gltest_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let (data_dir, _dicts) = sample_data(&tmp);
    let info = lookup_sutra("६.२.४९", &["kashika"], Some(&data_dir)).unwrap().unwrap();
    assert_eq!(info.dotted, "6.2.49");
    assert_eq!(info.sutra, "गतिरनन्तरः");
    assert!(info.commentaries.get("kashika").unwrap().contains("थाथादिस्वरापवाद"));
    let hits = search_sutras("कर्मणि", Some(&data_dir), 30).unwrap();
    assert_eq!(hits[0].dotted, "6.2.49");
    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_verify() {
    let tmp = std::env::temp_dir().join(format!("gltest2_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let (data_dir, _) = sample_data(&tmp);
    let ok_text = "पा॰ ६.१.२२३ `समासस्य` इत्यनेन अन्तोदात्तः। तथा ऋग्वेदे 1.154.3 एवं तै॰ सं॰ २.३.१३ मध्ये दृष्टम्।";
    assert!(verify_sutra_citations(ok_text, Some(&data_dir)).unwrap().is_empty());
    let bad_text = "पा॰ ६.२.४९ `समासस्य` इति तथा पा॰ ९.९.९९९ नास्ति, पा॰ ६.१.९९९ अशुद्धम्।";
    let findings = verify_sutra_citations(bad_text, Some(&data_dir)).unwrap();
    let kinds: Vec<(String,String)> = findings.iter().map(|f| (f.kind.clone(), f.dotted.clone())).collect();
    assert!(kinds.contains(&("text_mismatch".to_string(),"6.2.49".to_string())));
    assert!(kinds.contains(&("invalid_id".to_string(),"6.1.999".to_string())));
    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_svara_and_mw() {
    let tmp = std::env::temp_dir().join(format!("gltest3_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let (_data_dir, dicts_dir) = sample_data(&tmp);
    let svara = lookup_svara("विष्णवे", Some(&dicts_dir), 4);
    assert!(svara.contains_key("rv-padasvara-dev"));
    assert!(svara["rv-padasvara-dev"][0].contains("वि᳓ष्णवे"));
    let mw = lookup_mw("वार्त", Some(&dicts_dir), 6);
    assert_eq!(mw.len(), 1);
    assert!(mw[0].contains("unsubstantial"));
    let _ = fs::remove_dir_all(&tmp);
  }
}
