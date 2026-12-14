//! Batch inventory & splitting orchestration for two-up spread PDFs.
//!
//! Owns directory discovery/exclusion, geometry prefilter, resumable JSONL
//! state bookkeeping, and summary accounting so Python stays a thin PyMuPDF
//! rendering/saving + subprocess-isolation shell.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{DocError, Result};

/// True if a page rectangle is landscape enough to potentially be a two-up spread.
pub fn is_landscape_rect(width: f64, height: f64, min_aspect_ratio: f64) -> bool {
  width > 0.0 && height > 0.0 && width >= height * min_aspect_ratio
}

/// Geometry prefilter: true iff at least one sampled page rect is landscape.
/// Portrait-only books can be skipped without rendering any pages.
pub fn should_scan_rects(rects: &[(f64, f64)], min_aspect_ratio: f64) -> bool {
  rects
    .iter()
    .any(|&(w, h)| is_landscape_rect(w, h, min_aspect_ratio))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InventoryRecord {
  pub path: String,
  pub status: String,
  #[serde(default)]
  pub pages: usize,
  #[serde(default)]
  pub sampled: usize,
  #[serde(default)]
  pub landscape_sampled: usize,
  #[serde(default)]
  pub double_pages: Vec<usize>,
  #[serde(default)]
  pub fraction: f64,
  #[serde(default)]
  pub is_double: bool,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rotation: Option<i32>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub gutter: Option<f64>,
  #[serde(default)]
  pub size_bytes: u64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SplitRecord {
  pub path: String,
  pub status: String,
  #[serde(default)]
  pub pages_before: usize,
  #[serde(default)]
  pub pages_after: usize,
  #[serde(default)]
  pub sampled: usize,
  #[serde(default)]
  pub double_seen: usize,
  #[serde(default)]
  pub size_before: u64,
  #[serde(default)]
  pub size_after: u64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub backup: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
}

struct ExcludeMatcher {
  names: HashSet<String>,
  paths: HashSet<PathBuf>,
}

impl ExcludeMatcher {
  fn new(root: &Path, exclude_dirs: &[String]) -> Self {
    let mut names = HashSet::new();
    let mut paths = HashSet::new();
    for raw in exclude_dirs {
      let trimmed = raw.trim_end_matches('/');
      if trimmed.is_empty() {
        continue;
      }
      let p = Path::new(trimmed);
      if p.is_absolute() {
        paths.insert(p.to_path_buf());
      } else if trimmed.contains('/') {
        paths.insert(root.join(p));
      } else {
        names.insert(trimmed.to_string());
      }
    }
    Self { names, paths }
  }

  fn is_excluded(&self, dir_name: &str, full_path: &Path) -> bool {
    self.names.contains(dir_name) || self.paths.contains(full_path)
  }
}

fn should_skip_pdf_name(file_name: &str, backup_suffix: &str) -> bool {
  let lower = file_name.to_ascii_lowercase();
  if !lower.ends_with(".pdf") {
    return true;
  }
  if lower.contains(".downsize.") || lower.ends_with(".single.tmp.pdf") || lower.contains(".g4.tmp.") {
    return true;
  }
  if !backup_suffix.is_empty() {
    let stem = &file_name[..file_name.len() - 4];
    if stem.ends_with(backup_suffix) {
      return true;
    }
  }
  false
}

/// Walk `root` collecting candidate PDFs sorted lexicographically, skipping
/// backups (`*-double.pdf`), temp files, and `exclude_dirs`.
pub fn collect_candidate_pdfs(
  root: &Path,
  recursive: bool,
  backup_suffix: &str,
  exclude_dirs: &[String],
) -> Result<Vec<String>> {
  let root_abs = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
  let matcher = ExcludeMatcher::new(&root_abs, exclude_dirs);
  let mut out = Vec::new();
  walk_dir(&root_abs, recursive, backup_suffix, &matcher, &mut out)?;
  out.sort();
  Ok(out)
}

fn walk_dir(
  dir: &Path,
  recursive: bool,
  backup_suffix: &str,
  matcher: &ExcludeMatcher,
  out: &mut Vec<String>,
) -> Result<()> {
  let entries = fs::read_dir(dir).map_err(DocError::Io)?;
  let mut subdirs: Vec<PathBuf> = Vec::new();
  for entry in entries {
    let entry = entry.map_err(DocError::Io)?;
    let path = entry.path();
    let ftype = entry.file_type().map_err(DocError::Io)?;
    let name = entry.file_name();
    let name_str = name.to_string_lossy();
    if ftype.is_dir() {
      if recursive && !matcher.is_excluded(&name_str, &path) {
        subdirs.push(path);
      }
    } else if ftype.is_file() && !should_skip_pdf_name(&name_str, backup_suffix) {
      out.push(path.to_string_lossy().into_owned());
    }
  }
  subdirs.sort();
  for sub in subdirs {
    walk_dir(&sub, recursive, backup_suffix, matcher, out)?;
  }
  Ok(())
}

/// Load recorded paths from a JSONL state file (last record per path wins).
/// Records with status `"error"` can optionally be excluded so reruns retry them.
pub fn load_recorded_paths(state_jsonl: &Path, retry_errors: bool) -> Result<HashSet<String>> {
  if !state_jsonl.exists() {
    return Ok(HashSet::new());
  }
  let file = fs::File::open(state_jsonl).map_err(DocError::Io)?;
  let reader = BufReader::new(file);
  let mut last_status: HashMap<String, String> = HashMap::new();
  for line in reader.lines() {
    let line = line.map_err(DocError::Io)?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
      continue;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
      if let Some(path) = val.get("path").and_then(|v| v.as_str()) {
        let status = val
          .get("status")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .to_string();
        last_status.insert(path.to_string(), status);
      }
    }
  }
  Ok(
    last_status
      .into_iter()
      .filter(|(_, status)| !(retry_errors && status == "error"))
      .map(|(path, _)| path)
      .collect(),
  )
}

/// Filter `candidates` against a JSONL state file for resumable execution.
pub fn pending_paths_from_state(
  candidates: &[String],
  state_jsonl: Option<&Path>,
  retry_errors: bool,
) -> Result<Vec<String>> {
  let done = match state_jsonl {
    Some(p) => load_recorded_paths(p, retry_errors)?,
    None => HashSet::new(),
  };
  Ok(
    candidates
      .iter()
      .filter(|p| !done.contains(p.as_str()))
      .cloned()
      .collect(),
  )
}

/// Read an inventory JSONL (last row per path wins) and return paths flagged `is_double`.
pub fn double_paths_from_inventory(inventory_jsonl: &Path) -> Result<Vec<String>> {
  if !inventory_jsonl.exists() {
    return Ok(Vec::new());
  }
  let file = fs::File::open(inventory_jsonl).map_err(DocError::Io)?;
  let reader = BufReader::new(file);
  let mut by_path: HashMap<String, bool> = HashMap::new();
  let mut order: Vec<String> = Vec::new();
  for line in reader.lines() {
    let line = line.map_err(DocError::Io)?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
      continue;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
      if let Some(path) = val.get("path").and_then(|v| v.as_str()) {
        let is_double = val
          .get("is_double")
          .and_then(|v| v.as_bool())
          .unwrap_or(false);
        if !by_path.contains_key(path) {
          order.push(path.to_string());
        }
        by_path.insert(path.to_string(), is_double);
      }
    }
  }
  Ok(
    order
      .into_iter()
      .filter(|p| by_path.get(p).copied().unwrap_or(false))
      .collect(),
  )
}

/// Append a single JSON line atomically (creating parent directories if needed).
pub fn append_jsonl_line(path: &Path, json_line: &str) -> Result<()> {
  if let Some(parent) = path.parent() {
    if !parent.as_os_str().is_empty() {
      fs::create_dir_all(parent).map_err(DocError::Io)?;
    }
  }
  let mut file = OpenOptions::new()
    .create(true)
    .append(true)
    .open(path)
    .map_err(DocError::Io)?;
  writeln!(file, "{}", json_line.trim_end_matches('\n')).map_err(DocError::Io)?;
  file.flush().map_err(DocError::Io)?;
  Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct StateSummary {
  pub unique_paths: usize,
  pub by_status: HashMap<String, usize>,
  pub doubles_count: usize,
  pub pages_before: usize,
  pub pages_after: usize,
  pub size_before: u64,
  pub size_after: u64,
}

/// Summarize an inventory or split JSONL state file (last row per path wins).
pub fn summarize_state_jsonl(state_jsonl: &Path) -> Result<StateSummary> {
  if !state_jsonl.exists() {
    return Ok(StateSummary::default());
  }
  let file = fs::File::open(state_jsonl).map_err(DocError::Io)?;
  let reader = BufReader::new(file);
  let mut latest: HashMap<String, serde_json::Value> = HashMap::new();
  for line in reader.lines() {
    let line = line.map_err(DocError::Io)?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
      continue;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
      if let Some(path) = val.get("path").and_then(|v| v.as_str()) {
        latest.insert(path.to_string(), val);
      }
    }
  }
  let mut summary = StateSummary {
    unique_paths: latest.len(),
    ..Default::default()
  };
  for val in latest.values() {
    let status = val
      .get("status")
      .and_then(|v| v.as_str())
      .unwrap_or("unknown")
      .to_string();
    *summary.by_status.entry(status.clone()).or_insert(0) += 1;
    if val.get("is_double").and_then(|v| v.as_bool()).unwrap_or(false) {
      summary.doubles_count += 1;
    }
    if status == "split" {
      summary.pages_before += val.get("pages_before").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
      summary.pages_after += val.get("pages_after").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
      summary.size_before += val.get("size_before").and_then(|v| v.as_u64()).unwrap_or(0);
      summary.size_after += val.get("size_after").and_then(|v| v.as_u64()).unwrap_or(0);
    }
  }
  Ok(summary)
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::sync::atomic::{AtomicU64, Ordering};

  static COUNTER: AtomicU64 = AtomicU64::new(0);

  struct TestDir(PathBuf);
  impl TestDir {
    fn new(tag: &str) -> Self {
      let n = COUNTER.fetch_add(1, Ordering::Relaxed);
      let p = std::env::temp_dir().join(format!(
        "doc_curation_splitter_{tag}_{}_{n}",
        std::process::id()
      ));
      let _ = fs::remove_dir_all(&p);
      fs::create_dir_all(&p).unwrap();
      Self(p)
    }
    fn path(&self) -> &Path {
      &self.0
    }
  }
  impl Drop for TestDir {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  #[test]
  fn geometry_prefilter_checks_landscape_rects() {
    assert!(!should_scan_rects(&[(612.0, 792.0), (595.0, 842.0)], 1.05));
    assert!(should_scan_rects(&[(612.0, 792.0), (842.0, 595.0)], 1.05));
    assert!(!should_scan_rects(&[], 1.05));
  }

  #[test]
  fn collect_candidates_excludes_backups_tmps_and_dirs() {
    let td = TestDir::new("collect");
    let root = td.path();
    fs::create_dir_all(root.join("AgamaH")).unwrap();
    fs::create_dir_all(root.join("misc-science/chem")).unwrap();
    fs::write(root.join("AgamaH/book.pdf"), b"").unwrap();
    fs::write(root.join("AgamaH/book-double.pdf"), b"").unwrap();
    fs::write(root.join("AgamaH/book.pdf.single.tmp.pdf"), b"").unwrap();
    fs::write(root.join("AgamaH/.book.pdf.downsize.123.tmp.pdf"), b"").unwrap();
    fs::write(root.join("AgamaH/note.txt"), b"").unwrap();
    fs::write(root.join("misc-science/chem/skip.pdf"), b"").unwrap();

    let found = collect_candidate_pdfs(root, true, "-double", &["misc-science".into()]).unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].ends_with("AgamaH/book.pdf"));
  }

  #[test]
  fn resumable_state_and_inventory_roundtrip() {
    let td = TestDir::new("state");
    let inv = td.path().join("inv.jsonl");
    append_jsonl_line(
      &inv,
      r#"{"path":"/a.pdf","status":"candidate","is_double":true,"pages":10}"#,
    )
    .unwrap();
    append_jsonl_line(
      &inv,
      r#"{"path":"/b.pdf","status":"error","error":"boom"}"#,
    )
    .unwrap();
    append_jsonl_line(
      &inv,
      r#"{"path":"/c.pdf","status":"portrait_only","is_double":false}"#,
    )
    .unwrap();
    // Retry updates /b.pdf to a non-double candidate; last row wins.
    append_jsonl_line(
      &inv,
      r#"{"path":"/b.pdf","status":"candidate","is_double":false}"#,
    )
    .unwrap();

    let doubles = double_paths_from_inventory(&inv).unwrap();
    assert_eq!(doubles, vec!["/a.pdf"]);

    let all = vec!["/a.pdf".into(), "/b.pdf".into(), "/c.pdf".into(), "/d.pdf".into()];
    let todo = pending_paths_from_state(&all, Some(&inv), true).unwrap();
    assert_eq!(todo, vec!["/d.pdf"]);

    let summary = summarize_state_jsonl(&inv).unwrap();
    assert_eq!(summary.unique_paths, 3);
    assert_eq!(summary.doubles_count, 1);
    assert_eq!(summary.by_status.get("error"), None);
  }
}
