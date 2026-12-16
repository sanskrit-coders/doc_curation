//! Concurrency-safe local TSV catalog store backing `pdf-lib/map.tsv`.

use crate::hugo_site::catalog_tsv::{
  append_rows_pure, clear_pending_pure, delete_rows_pure, get_catalog_source_path,
  parse_tsv_text, prepare_write_tsv, update_map_sources_pure, update_site_paths_pure, TsvRow,
};
use crate::hugo_site::expanduser;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const DEFAULT_PDF_LIB_DIR: &str =
  "~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn default_pdf_lib_dir() -> PathBuf {
  PathBuf::from(expanduser(DEFAULT_PDF_LIB_DIR))
}

pub fn default_tsv_path(fallback: Option<&Path>) -> PathBuf {
  if let Ok(env_val) = std::env::var("PDF_LIB_TSV_PATH") {
    let trimmed = env_val.trim();
    if !trimmed.is_empty() {
      return PathBuf::from(expanduser(trimmed));
    }
  }
  match fallback {
    Some(p) => p.to_path_buf(),
    None => default_pdf_lib_dir().join("map.tsv"),
  }
}

pub struct LockGuard {
  file: File,
}

impl Drop for LockGuard {
  fn drop(&mut self) {
    #[cfg(unix)]
    unsafe {
      libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
    }
  }
}

pub fn exclusive_lock(tsv_path: &Path) -> Result<LockGuard, String> {
  if let Some(parent) = tsv_path.parent() {
    if !parent.as_os_str().is_empty() {
      fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
  }
  let name = tsv_path
    .file_name()
    .and_then(|s| s.to_str())
    .unwrap_or("map.tsv");
  let lock_path = tsv_path.with_file_name(format!("{name}.lock"));
  let file = OpenOptions::new()
    .create(true)
    .read(true)
    .write(true)
    .open(&lock_path)
    .map_err(|e| format!("Failed to open lock file {}: {e}", lock_path.display()))?;
  #[cfg(unix)]
  {
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
    if rc != 0 {
      return Err(format!(
        "Failed to lock {}: {}",
        lock_path.display(),
        std::io::Error::last_os_error()
      ));
    }
  }
  Ok(LockGuard { file })
}

fn read_text_unlocked(tsv_path: &Path) -> Result<String, String> {
  if !tsv_path.exists() {
    return Ok(String::new());
  }
  fs::read_to_string(tsv_path)
    .map_err(|e| format!("Failed to read {}: {e}", tsv_path.display()))
}

fn write_payload_atomic_unlocked(tsv_path: &Path, payload: &str) -> Result<(), String> {
  let parent = tsv_path
    .parent()
    .filter(|p| !p.as_os_str().is_empty())
    .unwrap_or_else(|| Path::new("."));
  fs::create_dir_all(parent)
    .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
  let name = tsv_path
    .file_name()
    .and_then(|s| s.to_str())
    .unwrap_or("map.tsv");
  let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
  let tmp_path = parent.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));

  let write_res = (|| -> Result<(), String> {
    let mut f = OpenOptions::new()
      .create_new(true)
      .write(true)
      .open(&tmp_path)
      .map_err(|e| format!("Failed to create temp file {}: {e}", tmp_path.display()))?;
    f.write_all(payload.as_bytes())
      .map_err(|e| format!("Failed to write {}: {e}", tmp_path.display()))?;
    f.sync_all()
      .map_err(|e| format!("Failed to fsync {}: {e}", tmp_path.display()))?;
    #[cfg(unix)]
    {
      fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o644))
        .map_err(|e| format!("Failed to chmod {}: {e}", tmp_path.display()))?;
    }
    fs::rename(&tmp_path, tsv_path)
      .map_err(|e| format!("Failed to rename {} -> {}: {e}", tmp_path.display(), tsv_path.display()))?;
    Ok(())
  })();

  if write_res.is_err() {
    let _ = fs::remove_file(&tmp_path);
  }
  write_res
}

#[derive(Debug, Clone, Serialize)]
pub struct TsvReadResult {
  pub ok: bool,
  pub header: Vec<String>,
  pub rows: Vec<TsvRow>,
  pub path: String,
}

pub fn read_tsv(tsv_path: Option<&Path>) -> Result<TsvReadResult, String> {
  let path = default_tsv_path(tsv_path);
  let text = read_text_unlocked(&path)?;
  let (header, indexed) = parse_tsv_text(&text);
  let rows = indexed
    .into_iter()
    .map(|(row_num, mut rec)| {
      rec.insert("__row".to_string(), row_num.to_string());
      rec
    })
    .collect();
  Ok(TsvReadResult {
    ok: true,
    header,
    rows,
    path: path.display().to_string(),
  })
}

pub fn write_tsv(
  rows: &[TsvRow],
  tsv_path: Option<&Path>,
  normalize_source_paths: bool,
) -> Result<usize, String> {
  let path = default_tsv_path(tsv_path);
  let (payload, count) = prepare_write_tsv(rows, normalize_source_paths);
  let _guard = exclusive_lock(&path)?;
  write_payload_atomic_unlocked(&path, &payload)?;
  Ok(count)
}

#[derive(Debug, Clone, Serialize)]
pub struct AppendResult {
  pub ok: bool,
  pub action: String,
  pub added: usize,
  pub skipped: usize,
  #[serde(rename = "sheetRows")]
  pub sheet_rows: usize,
  pub dry_run: bool,
  pub path: String,
}

pub fn append_rows(
  rows: &[TsvRow],
  tsv_path: Option<&Path>,
  pending: &str,
  dry_run: bool,
) -> Result<AppendResult, String> {
  let path = default_tsv_path(tsv_path);
  let _guard = exclusive_lock(&path)?;
  let text = read_text_unlocked(&path)?;
  let (payload, added, skipped, total_rows) = append_rows_pure(&text, rows, pending);
  if !dry_run {
    if let Some(p) = payload {
      write_payload_atomic_unlocked(&path, &p)?;
    }
  }
  Ok(AppendResult {
    ok: true,
    action: "appendRowsTsv".to_string(),
    added,
    skipped,
    sheet_rows: total_rows + 1,
    dry_run,
    path: path.display().to_string(),
  })
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateSitePathsResult {
  pub ok: bool,
  pub updated: usize,
  pub missing: Vec<String>,
  pub dry_run: bool,
  pub path: String,
}

pub fn update_site_paths(
  updates: &HashMap<String, String>,
  tsv_path: Option<&Path>,
  dry_run: bool,
) -> Result<UpdateSitePathsResult, String> {
  let path = default_tsv_path(tsv_path);
  if updates.is_empty() {
    return Ok(UpdateSitePathsResult {
      ok: true,
      updated: 0,
      missing: Vec::new(),
      dry_run,
      path: path.display().to_string(),
    });
  }
  let _guard = exclusive_lock(&path)?;
  let text = read_text_unlocked(&path)?;
  let (payload, updated, missing) = update_site_paths_pure(&text, updates);
  if !dry_run {
    if let Some(p) = payload {
      write_payload_atomic_unlocked(&path, &p)?;
    }
  }
  Ok(UpdateSitePathsResult {
    ok: true,
    updated,
    missing,
    dry_run,
    path: path.display().to_string(),
  })
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateMapSourcesResult {
  pub ok: bool,
  pub updated: usize,
  pub dry_run: bool,
  pub path: String,
}

pub fn update_map_sources(
  replacements: &HashMap<String, String>,
  tsv_path: Option<&Path>,
  dry_run: bool,
) -> Result<UpdateMapSourcesResult, String> {
  let path = default_tsv_path(tsv_path);
  if replacements.is_empty() {
    return Ok(UpdateMapSourcesResult {
      ok: true,
      updated: 0,
      dry_run,
      path: path.display().to_string(),
    });
  }
  let _guard = exclusive_lock(&path)?;
  let text = read_text_unlocked(&path)?;
  let (payload, updated) = update_map_sources_pure(&text, replacements);
  if !dry_run {
    if let Some(p) = payload {
      write_payload_atomic_unlocked(&path, &p)?;
    }
  }
  Ok(UpdateMapSourcesResult {
    ok: true,
    updated,
    dry_run,
    path: path.display().to_string(),
  })
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteRowsResult {
  pub ok: bool,
  pub deleted: usize,
  pub dry_run: bool,
  pub path: String,
}

pub fn delete_rows_by_source_path(
  source_paths: &[String],
  tsv_path: Option<&Path>,
  dry_run: bool,
) -> Result<DeleteRowsResult, String> {
  let path = default_tsv_path(tsv_path);
  if source_paths.is_empty() {
    return Ok(DeleteRowsResult {
      ok: true,
      deleted: 0,
      dry_run,
      path: path.display().to_string(),
    });
  }
  let _guard = exclusive_lock(&path)?;
  let text = read_text_unlocked(&path)?;
  let (payload, deleted) = delete_rows_pure(&text, source_paths);
  if !dry_run {
    if let Some(p) = payload {
      write_payload_atomic_unlocked(&path, &p)?;
    }
  }
  Ok(DeleteRowsResult {
    ok: true,
    deleted,
    dry_run,
    path: path.display().to_string(),
  })
}

#[derive(Debug, Clone, Serialize)]
pub struct ClearPendingResult {
  pub ok: bool,
  pub cleared: usize,
  pub dry_run: bool,
  pub path: String,
}

pub fn clear_pending(tsv_path: Option<&Path>, dry_run: bool) -> Result<ClearPendingResult, String> {
  let path = default_tsv_path(tsv_path);
  let _guard = exclusive_lock(&path)?;
  let text = read_text_unlocked(&path)?;
  let (payload, cleared) = clear_pending_pure(&text);
  if !dry_run {
    if let Some(p) = payload {
      write_payload_atomic_unlocked(&path, &p)?;
    }
  }
  Ok(ClearPendingResult {
    ok: true,
    cleared,
    dry_run,
    path: path.display().to_string(),
  })
}

fn merge_url_cells(a: &str, b: &str) -> String {
  let mut seen: HashSet<String> = HashSet::new();
  let mut out: Vec<String> = Vec::new();
  for cell in [a, b] {
    for tok in cell.split_whitespace() {
      if seen.insert(tok.to_string()) {
        out.push(tok.to_string());
      }
    }
  }
  out.join(" ")
}

#[derive(Debug, Clone, Serialize)]
pub struct MigratePairsResult {
  pub ok: bool,
  pub migrated: usize,
  pub merged: usize,
  pub dry_run: bool,
  pub path: String,
}

/// Migrate or merge pairs `(double_path, counterpart_path)` inside `map.tsv` under an exclusive lock.
pub fn migrate_double_pairs(
  pairs: &[(String, String)],
  tsv_path: Option<&Path>,
  dry_run: bool,
) -> Result<MigratePairsResult, String> {
  let path = default_tsv_path(tsv_path);
  if pairs.is_empty() {
    return Ok(MigratePairsResult {
      ok: true,
      migrated: 0,
      merged: 0,
      dry_run,
      path: path.display().to_string(),
    });
  }
  let _guard = exclusive_lock(&path)?;
  let text = read_text_unlocked(&path)?;
  let (_, parsed) = parse_tsv_text(&text);
  let mut rows: Vec<TsvRow> = parsed.into_iter().map(|(_, r)| r).collect();

  let mut idx_by_sp: HashMap<String, usize> = HashMap::new();
  for (idx, r) in rows.iter().enumerate() {
    if let Some(sp) = r.get("source_path") {
      idx_by_sp.insert(sp.clone(), idx);
    }
  }

  let mut to_remove: HashSet<String> = HashSet::new();
  let mut migrated = 0usize;
  let mut merged = 0usize;

  for (dbl_raw, cnt_raw) in pairs {
    let sp_dbl = get_catalog_source_path(dbl_raw);
    let sp_cnt = get_catalog_source_path(cnt_raw);
    let Some(&dbl_idx) = idx_by_sp.get(&sp_dbl) else {
      continue;
    };
    if let Some(&cnt_idx) = idx_by_sp.get(&sp_cnt) {
      let dbl_au = rows[dbl_idx].get("archive_urls").cloned().unwrap_or_default();
      let dbl_sp = rows[dbl_idx].get("site_path").cloned().unwrap_or_default();
      let dbl_ms = rows[dbl_idx].get("map_source").cloned().unwrap_or_default();
      let cnt_au = rows[cnt_idx].get("archive_urls").cloned().unwrap_or_default();
      let cnt_sp = rows[cnt_idx].get("site_path").cloned().unwrap_or_default();
      let cnt_ms = rows[cnt_idx].get("map_source").cloned().unwrap_or_default();

      rows[cnt_idx].insert("archive_urls".to_string(), merge_url_cells(&cnt_au, &dbl_au));
      rows[cnt_idx].insert("site_path".to_string(), merge_url_cells(&cnt_sp, &dbl_sp));
      if cnt_ms.is_empty() && !dbl_ms.is_empty() {
        rows[cnt_idx].insert("map_source".to_string(), dbl_ms);
      }
      to_remove.insert(sp_dbl);
      merged += 1;
    } else {
      rows[dbl_idx].insert("source_path".to_string(), sp_cnt.clone());
      idx_by_sp.remove(&sp_dbl);
      idx_by_sp.insert(sp_cnt, dbl_idx);
      migrated += 1;
    }
  }

  if !dry_run && (migrated > 0 || merged > 0) {
    let kept: Vec<TsvRow> = rows
      .into_iter()
      .filter(|r| {
        let sp = r.get("source_path").map(String::as_str).unwrap_or("");
        !to_remove.contains(sp)
      })
      .collect();
    let (payload, _) = prepare_write_tsv(&kept, false);
    write_payload_atomic_unlocked(&path, &payload)?;
  }

  Ok(MigratePairsResult {
    ok: true,
    migrated,
    merged,
    dry_run,
    path: path.display().to_string(),
  })
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckSheetReport {
  pub path: String,
  pub header: Vec<String>,
  pub total_rows: usize,
  pub pending_counts: BTreeMap<String, usize>,
  pub matched_count: usize,
  pub rows: Vec<TsvRow>,
}

pub fn check_sheet(
  tsv_path: Option<&Path>,
  query_regex: Option<&str>,
  tail: usize,
) -> Result<CheckSheetReport, String> {
  let sheet = read_tsv(tsv_path)?;
  let mut pending_counts: BTreeMap<String, usize> = BTreeMap::new();
  for r in &sheet.rows {
    let p = r.get("Pending").cloned().unwrap_or_default();
    *pending_counts.entry(p).or_insert(0) += 1;
  }
  let (matched_count, selected): (usize, Vec<TsvRow>) = if let Some(q) = query_regex {
    let re = Regex::new(q).map_err(|e| format!("Invalid regex '{q}': {e}"))?;
    let matched: Vec<TsvRow> = sheet
      .rows
      .iter()
      .filter(|r| {
        let joined = [
          r.get("source_path").map(String::as_str).unwrap_or(""),
          r.get("archive_urls").map(String::as_str).unwrap_or(""),
          r.get("site_path").map(String::as_str).unwrap_or(""),
          r.get("map_source").map(String::as_str).unwrap_or(""),
        ]
        .join(" ");
        re.is_match(&joined)
      })
      .cloned()
      .collect();
    let count = matched.len();
    (count, matched.into_iter().take(20).collect())
  } else if tail > 0 && sheet.rows.len() > tail {
    let start = sheet.rows.len() - tail;
    (sheet.rows.len(), sheet.rows[start..].to_vec())
  } else {
    (sheet.rows.len(), sheet.rows.clone())
  };

  Ok(CheckSheetReport {
    path: sheet.path,
    header: sheet.header,
    total_rows: sheet.rows.len(),
    pending_counts,
    matched_count,
    rows: selected,
  })
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::hugo_site::catalog_tsv::clean_cell;

  #[test]
  fn tsv_store_roundtrip_append_update_delete_clear() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_tsv_store_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let tsv = tmp.join("map.tsv");

    let mut r1 = HashMap::new();
    r1.insert("source_path".to_string(), "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/book.pdf".to_string());
    r1.insert("archive_urls".to_string(), "https://archive.org/details/b1".to_string());
    r1.insert("site_path".to_string(), "https://vishvasa.github.io/old/".to_string());
    r1.insert("map_source".to_string(), "LLM-test".to_string());

    let app = append_rows(&[r1.clone()], Some(&tsv), "add", false).unwrap();
    assert_eq!(app.added, 1);
    assert_eq!(app.skipped, 0);

    let app_dup = append_rows(&[r1], Some(&tsv), "add", false).unwrap();
    assert_eq!(app_dup.added, 0);
    assert_eq!(app_dup.skipped, 1);

    let mut upd = HashMap::new();
    upd.insert(
      "vv-pdfs:AgamaH/book.pdf".to_string(),
      "https://vishvasa.github.io/new/".to_string(),
    );
    let u_res = update_site_paths(&upd, Some(&tsv), false).unwrap();
    assert_eq!(u_res.updated, 1);
    assert!(u_res.missing.is_empty());

    let rep = check_sheet(Some(&tsv), Some("AgamaH"), 5).unwrap();
    assert_eq!(rep.total_rows, 1);
    assert_eq!(rep.matched_count, 1);
    assert_eq!(
      rep.rows[0].get("site_path").map(String::as_str),
      Some("https://vishvasa.github.io/new/")
    );

    let clr = clear_pending(Some(&tsv), false).unwrap();
    assert_eq!(clr.cleared, 1);

    let del = delete_rows_by_source_path(&["vv-pdfs:AgamaH/book.pdf".to_string()], Some(&tsv), false).unwrap();
    assert_eq!(del.deleted, 1);
    assert_eq!(read_tsv(Some(&tsv)).unwrap().rows.len(), 0);

    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn migrate_double_pairs_migrates_and_merges() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_migrate_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let tsv = tmp.join("map.tsv");
    fs::write(
      &tsv,
      "source_path\tarchive_urls\tsite_path\tmap_source\tPending\n\
       vv-pdfs:kAvyam/book-double.pdf\thttps://archive.org/details/x\t\tLLM-test\t\n\
       vv-pdfs:kAvyam/merged-double.pdf\thttps://archive.org/details/m1\t\tLLM-a\t\n\
       vv-pdfs:kAvyam/merged.pdf\thttps://archive.org/details/m2\thttps://vishvasa.github.io/m/\t\t\n",
    )
    .unwrap();

    let res = migrate_double_pairs(
      &[
        ("kAvyam/book-double.pdf".to_string(), "kAvyam/book.pdf".to_string()),
        ("kAvyam/merged-double.pdf".to_string(), "kAvyam/merged.pdf".to_string()),
      ],
      Some(&tsv),
      false,
    )
    .unwrap();
    assert_eq!(res.migrated, 1);
    assert_eq!(res.merged, 1);
    let data = read_tsv(Some(&tsv)).unwrap();
    assert_eq!(data.rows.len(), 2);
    let merged_row = data
      .rows
      .iter()
      .find(|r| r.get("source_path").map(String::as_str) == Some("vv-pdfs:kAvyam/merged.pdf"))
      .unwrap();
    assert!(merged_row
      .get("archive_urls")
      .unwrap()
      .contains("https://archive.org/details/m1"));
    assert_eq!(
      merged_row.get("map_source").map(String::as_str),
      Some("LLM-a")
    );

    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn clean_cell_matches_catalog_tsv() {
    assert_eq!(clean_cell("a\tb\nc", false), "a b c");
    assert_eq!(clean_cell("a\nb", true), "a b");
  }
}
