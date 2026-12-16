//! Batch inventory & splitting orchestration for two-up spread PDFs.
//!
//! Owns directory discovery/exclusion, geometry prefilter, resumable JSONL
//! state bookkeeping, and summary accounting so Python stays a thin PyMuPDF
//! rendering/saving + subprocess-isolation shell.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use lopdf::dictionary;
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

pub const BACKUP_SUFFIX: &str = "-double";

fn clone_page_into_doc(
  src: &lopdf::Document,
  src_page_id: lopdf::ObjectId,
  dst: &mut lopdf::Document,
  obj_map: &mut HashMap<lopdf::ObjectId, lopdf::ObjectId>,
) -> std::result::Result<lopdf::ObjectId, String> {
  fn copy_obj(
    src: &lopdf::Document,
    dst: &mut lopdf::Document,
    obj: &lopdf::Object,
    map: &mut HashMap<lopdf::ObjectId, lopdf::ObjectId>,
    skip_parent: bool,
  ) -> std::result::Result<lopdf::Object, String> {
    match obj {
      lopdf::Object::Reference(id) => {
        if let Some(&new_id) = map.get(id) {
          return Ok(lopdf::Object::Reference(new_id));
        }
        let orig = src.get_object(*id).map_err(|e| e.to_string())?.clone();
        let placeholder_id = dst.new_object_id();
        map.insert(*id, placeholder_id);
        let cloned = copy_obj(src, dst, &orig, map, false)?;
        dst.objects.insert(placeholder_id, cloned);
        Ok(lopdf::Object::Reference(placeholder_id))
      }
      lopdf::Object::Array(arr) => {
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
          out.push(copy_obj(src, dst, item, map, false)?);
        }
        Ok(lopdf::Object::Array(out))
      }
      lopdf::Object::Dictionary(dict) => {
        let mut out = lopdf::Dictionary::new();
        for (k, v) in dict.iter() {
          if skip_parent && k == b"Parent" {
            continue;
          }
          out.set(k.clone(), copy_obj(src, dst, v, map, false)?);
        }
        Ok(lopdf::Object::Dictionary(out))
      }
      lopdf::Object::Stream(st) => {
        let mut out_dict = lopdf::Dictionary::new();
        for (k, v) in st.dict.iter() {
          out_dict.set(k.clone(), copy_obj(src, dst, v, map, false)?);
        }
        Ok(lopdf::Object::Stream(lopdf::Stream::new(out_dict, st.content.clone())))
      }
      other => Ok(other.clone()),
    }
  }

  let orig_page = src.get_object(src_page_id).map_err(|e| e.to_string())?.clone();
  let new_obj = copy_obj(src, dst, &orig_page, obj_map, true)?;
  Ok(dst.add_object(new_obj))
}

fn get_inherited_page_box(doc: &lopdf::Document, page_id: lopdf::ObjectId, key: &[u8]) -> Option<[f64; 4]> {
  crate::pdf::get_page_box(doc, page_id, key)
}

fn page_rotation(doc: &lopdf::Document, page_id: lopdf::ObjectId) -> i32 {
  if let Ok(lopdf::Object::Dictionary(ref d)) = doc.get_object(page_id) {
    if let Ok(r) = d.get(b"Rotate").and_then(|o| o.as_i64()) {
      return (r as i32).rem_euclid(360);
    }
  }
  0
}

pub fn split_double_page_pdf(
  pdf_path: &Path,
  backup_suffix: &str,
  min_double_fraction: f64,
  dpi: u32,
  overwrite_backup: bool,
) -> std::result::Result<Option<PathBuf>, String> {
  let abs = fs::canonicalize(pdf_path).unwrap_or_else(|_| pdf_path.to_path_buf());
  if !crate::pdf::detector::is_double_page_pdf(
    &abs,
    Some(20),
    min_double_fraction,
    dpi,
    crate::pdf::detector::MIN_HALF_CONTENT,
    crate::pdf::detector::MIN_ASPECT_RATIO,
  )? {
    return Ok(None);
  }
  let stem = abs.file_stem().and_then(|s| s.to_str()).unwrap_or("pdf");
  let parent = abs.parent().unwrap_or_else(|| Path::new("."));
  let backup_path = parent.join(format!("{stem}{backup_suffix}.pdf"));
  if backup_path.exists() && !overwrite_backup {
    return Err(format!("Backup already exists: {}", backup_path.display()));
  }
  let temp_path = PathBuf::from(format!("{}.single.tmp.pdf", abs.display()));
  let _ = fs::remove_file(&temp_path);

  let src = lopdf::Document::load(&abs).map_err(|e| e.to_string())?;
  let mut dst = lopdf::Document::with_version("1.5");
  let pages_id = dst.new_object_id();
  let mut new_page_ids: Vec<lopdf::Object> = Vec::new();
  let mut obj_map: HashMap<lopdf::ObjectId, lopdf::ObjectId> = HashMap::new();

  let src_pages = src.get_pages();
  let total = src_pages.len();
  for pno in 1..=total {
    let &src_pid = src_pages.get(&(pno as u32)).ok_or("missing page id")?;
    let gray = crate::pdf::render_pdf_page_gray(&abs, pno, dpi, Some(crate::pdf::detector::MAX_RENDER_DIM_PX))?;
    let layout = crate::pdf::detector::detect_double_page_layout(
      gray.as_raw(),
      gray.height() as usize,
      gray.width() as usize,
      crate::pdf::detector::MIN_HALF_CONTENT,
      crate::pdf::detector::MIN_ASPECT_RATIO,
    );
    if !layout.is_double_page {
      let npid = clone_page_into_doc(&src, src_pid, &mut dst, &mut obj_map)?;
      if let Ok(lopdf::Object::Dictionary(ref mut d)) = dst.get_object_mut(npid) {
        d.set("Parent", pages_id);
      }
      new_page_ids.push(lopdf::Object::Reference(npid));
      continue;
    }

    let orig_rot = page_rotation(&src, src_pid);
    let new_rot = (orig_rot + layout.rotation).rem_euclid(360);
    let mb = get_inherited_page_box(&src, src_pid, b"MediaBox").unwrap_or([0.0, 0.0, 595.0, 842.0]);
    let cb = get_inherited_page_box(&src, src_pid, b"CropBox").unwrap_or(mb);
    let (bx0, by0, bx1, by1) = (cb[0].min(cb[2]), cb[1].min(cb[3]), cb[0].max(cb[2]), cb[1].max(cb[3]));
    let bw = bx1 - bx0;
    let bh = by1 - by0;

    for left_half in [true, false] {
      let npid = clone_page_into_doc(&src, src_pid, &mut dst, &mut obj_map)?;
      // Visual left/right split mapped back to unrotated PDF user-space according to new_rot
      let g = layout.gutter;
      let crop_arr = match new_rot {
        90 => {
          let sy = by1 - bh * g;
          if left_half { [bx0, sy, bx1, by1] } else { [bx0, by0, bx1, sy] }
        }
        180 => {
          let sx = bx1 - bw * g;
          if left_half { [sx, by0, bx1, by1] } else { [bx0, by0, sx, by1] }
        }
        270 => {
          let sy = by0 + bh * g;
          if left_half { [bx0, by0, bx1, sy] } else { [bx0, sy, bx1, by1] }
        }
        _ => {
          let sx = bx0 + bw * g;
          if left_half { [bx0, by0, sx, by1] } else { [sx, by0, bx1, by1] }
        }
      };
      let clamped = [
        crop_arr[0].max(mb[0].min(mb[2])),
        crop_arr[1].max(mb[1].min(mb[3])),
        crop_arr[2].min(mb[0].max(mb[2])),
        crop_arr[3].min(mb[1].max(mb[3])),
      ];
      if let Ok(lopdf::Object::Dictionary(ref mut d)) = dst.get_object_mut(npid) {
        d.set("Parent", pages_id);
        d.set("Rotate", lopdf::Object::Integer(new_rot as i64));
        d.set(
          "CropBox",
          lopdf::Object::Array(clamped.iter().map(|&v| lopdf::Object::Real(v)).collect()),
        );
      }
      new_page_ids.push(lopdf::Object::Reference(npid));
    }
  }

  let pages_dict = dictionary! {
    "Type" => "Pages",
    "Count" => new_page_ids.len() as i64,
    "Kids" => new_page_ids,
  };
  dst.objects.insert(pages_id, lopdf::Object::Dictionary(pages_dict));
  let catalog_id = dst.add_object(dictionary! {
    "Type" => "Catalog",
    "Pages" => pages_id,
  });
  dst.trailer.set("Root", catalog_id);
  dst.compress();
  dst.save(&temp_path).map_err(|e| e.to_string())?;
  fs::rename(&abs, &backup_path).map_err(|e| e.to_string())?;
  fs::rename(&temp_path, &abs).map_err(|e| e.to_string())?;
  Ok(Some(abs))
}

pub fn inspect_pdf_spread(
  pdf_path: &Path,
  sample_size: usize,
  min_double_fraction: f64,
  dpi: u32,
  min_half_content: f64,
  min_aspect_ratio: f64,
) -> InventoryRecord {
  let p_str = pdf_path.to_string_lossy().into_owned();
  let rects = match crate::pdf::get_pdf_page_rects(pdf_path) {
    Ok(r) => r,
    Err(e) => {
      return InventoryRecord {
        path: p_str,
        status: "error".into(),
        pages: 0,
        sampled: 0,
        landscape_sampled: 0,
        double_pages: Vec::new(),
        fraction: 0.0,
        is_double: false,
        rotation: None,
        gutter: None,
        size_bytes: 0,
        error: Some(e),
      };
    }
  };
  let total = rects.len();
  if total == 0 {
    return InventoryRecord {
      path: p_str,
      status: "empty".into(),
      pages: 0,
      sampled: 0,
      landscape_sampled: 0,
      double_pages: Vec::new(),
      fraction: 0.0,
      is_double: false,
      rotation: None,
      gutter: None,
      size_bytes: 0,
      error: None,
    };
  }
  let indices = crate::pdf::detector::sample_page_indices(total, Some(sample_size));
  let sampled_rects: Vec<(f64, f64)> = indices.iter().map(|&i| rects[i]).collect();
  if !should_scan_rects(&sampled_rects, min_aspect_ratio) {
    return InventoryRecord {
      path: p_str,
      status: "portrait_only".into(),
      pages: total,
      sampled: indices.len(),
      landscape_sampled: 0,
      double_pages: Vec::new(),
      fraction: 0.0,
      is_double: false,
      rotation: None,
      gutter: None,
      size_bytes: fs::metadata(pdf_path).map(|m| m.len()).unwrap_or(0),
      error: None,
    };
  }
  let mut double_pages = Vec::new();
  let mut first_rot = None;
  let mut first_gutter = None;
  for &i in &indices {
    let gray = match crate::pdf::render_pdf_page_gray(pdf_path, i + 1, dpi, Some(crate::pdf::detector::MAX_RENDER_DIM_PX)) {
      Ok(g) => g,
      Err(e) => {
        return InventoryRecord {
          path: p_str,
          status: "error".into(),
          pages: total,
          sampled: 0,
          landscape_sampled: 0,
          double_pages: Vec::new(),
          fraction: 0.0,
          is_double: false,
          rotation: None,
          gutter: None,
          size_bytes: 0,
          error: Some(e),
        };
      }
    };
    let layout = crate::pdf::detector::detect_double_page_layout(
      gray.as_raw(),
      gray.height() as usize,
      gray.width() as usize,
      min_half_content,
      min_aspect_ratio,
    );
    if layout.is_double_page {
      double_pages.push(i + 1);
      if first_rot.is_none() {
        first_rot = Some(layout.rotation);
        first_gutter = Some((layout.gutter * 10000.0).round() / 10000.0);
      }
    }
  }
  let fraction = double_pages.len() as f64 / indices.len().max(1) as f64;
  InventoryRecord {
    path: p_str,
    status: "candidate".into(),
    pages: total,
    sampled: indices.len(),
    landscape_sampled: sampled_rects.iter().filter(|&&(w, h)| is_landscape_rect(w, h, min_aspect_ratio)).count(),
    double_pages,
    fraction: (fraction * 1000.0).round() / 1000.0,
    is_double: fraction >= min_double_fraction,
    rotation: first_rot,
    gutter: first_gutter,
    size_bytes: fs::metadata(pdf_path).map(|m| m.len()).unwrap_or(0),
    error: None,
  }
}

pub fn inventory_double_page_pdfs(
  dir_path: &Path,
  sample_size: usize,
  min_double_fraction: f64,
  dpi: u32,
  min_aspect_ratio: f64,
  recursive: bool,
  backup_suffix: &str,
  exclude_dirs: &[String],
  state_jsonl: Option<&Path>,
  retry_errors: bool,
) -> Result<serde_json::Value> {
  let candidates = collect_candidate_pdfs(dir_path, recursive, backup_suffix, exclude_dirs)?;
  let todo = pending_paths_from_state(&candidates, state_jsonl, retry_errors)?;
  let mut recorded = Vec::new();
  for p in todo {
    let rec = inspect_pdf_spread(
      Path::new(&p),
      sample_size,
      min_double_fraction,
      dpi,
      crate::pdf::detector::MIN_HALF_CONTENT,
      min_aspect_ratio,
    );
    if let Some(sp) = state_jsonl {
      let line = serde_json::to_string(&rec).map_err(|e| DocError::msg(e.to_string()))?;
      append_jsonl_line(sp, &line)?;
    }
    recorded.push(rec);
  }
  if let Some(sp) = state_jsonl {
    let sum = summarize_state_jsonl(sp)?;
    return serde_json::to_value(sum).map_err(|e| DocError::msg(e.to_string()));
  }
  let doubles_count = recorded.iter().filter(|r| r.is_double).count();
  Ok(serde_json::json!({
    "scanned": recorded.len(),
    "doubles_count": doubles_count,
    "results": recorded,
  }))
}

pub fn split_all_double_page_pdfs(
  dir_path: &Path,
  backup_suffix: &str,
  recursive: bool,
  min_double_fraction: f64,
  dpi: u32,
  overwrite_backup: bool,
  exclude_dirs: &[String],
  state_jsonl: Option<&Path>,
  inventory_jsonl: Option<&Path>,
  retry_errors: bool,
) -> Result<Vec<String>> {
  let candidates = match inventory_jsonl {
    Some(inv) => double_paths_from_inventory(inv)?,
    None => collect_candidate_pdfs(dir_path, recursive, backup_suffix, exclude_dirs)?,
  };
  let todo = pending_paths_from_state(&candidates, state_jsonl, retry_errors)?;
  let mut split_paths = Vec::new();
  for p_str in todo {
    let p = Path::new(&p_str);
    let size_before = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let pages_before = crate::pdf::get_pdf_page_count(p).unwrap_or(0);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("pdf");
    let backup = p.parent().unwrap_or_else(|| Path::new(".")).join(format!("{stem}{backup_suffix}.pdf"));
    let rec = match split_double_page_pdf(p, backup_suffix, min_double_fraction, dpi, overwrite_backup) {
      Ok(Some(_)) => {
        let pages_after = crate::pdf::get_pdf_page_count(p).unwrap_or(0);
        let size_after = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        split_paths.push(p_str.clone());
        SplitRecord {
          path: p_str,
          status: "split".into(),
          pages_before,
          pages_after,
          sampled: 0,
          double_seen: 0,
          size_before,
          size_after,
          backup: Some(backup.to_string_lossy().into_owned()),
          error: None,
        }
      }
      Ok(None) => SplitRecord {
        path: p_str,
        status: "skipped_not_double".into(),
        pages_before,
        pages_after: pages_before,
        sampled: 0,
        double_seen: 0,
        size_before,
        size_after: size_before,
        backup: None,
        error: None,
      },
      Err(e) if e.starts_with("Backup already exists") => SplitRecord {
        path: p_str,
        status: "skipped_backup_exists".into(),
        pages_before,
        pages_after: pages_before,
        sampled: 0,
        double_seen: 0,
        size_before,
        size_after: size_before,
        backup: Some(backup.to_string_lossy().into_owned()),
        error: None,
      },
      Err(e) => SplitRecord {
        path: p_str,
        status: "error".into(),
        pages_before,
        pages_after: pages_before,
        sampled: 0,
        double_seen: 0,
        size_before,
        size_after: size_before,
        backup: None,
        error: Some(e),
      },
    };
    if let Some(sp) = state_jsonl {
      let line = serde_json::to_string(&rec).map_err(|e| DocError::msg(e.to_string()))?;
      append_jsonl_line(sp, &line)?;
    }
  }
  Ok(split_paths)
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
