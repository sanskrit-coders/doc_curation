use std::sync::OnceLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

fn re_cached(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
  cell.get_or_init(|| Regex::new(pat).expect("valid regex"))
}

/// Parse a pages spec like "12,15-30" into 1-indexed page numbers.
pub fn parse_pages_arg(spec: Option<&str>) -> Vec<i64> {
  let Some(spec) = spec else { return Vec::new(); };
  let mut out: Vec<i64> = Vec::new();
  for part in spec.split(',') {
    let part = part.trim();
    if part.is_empty() { continue; }
    if let Some((lo_s, hi_s)) = part.split_once('-') {
      let lo_s = lo_s.trim();
      let hi_s = hi_s.trim();
      if let (Ok(lo), Ok(hi)) = (lo_s.parse::<i64>(), hi_s.parse::<i64>()) {
        let mut v = lo;
        while v <= hi { out.push(v); v += 1; }
        continue;
      }
    }
    if let Ok(n) = part.parse::<i64>() { out.push(n); }
  }
  out
}

fn strip_latin_diacritics(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  for ch in s.chars() {
    let cp = ch as u32;
    if (cp > 127 && cp < 0x0370) || (0x1E00..=0x1EFF).contains(&cp) {
      for d in ch.nfd() {
        if !('\u{0300}'..='\u{036F}').contains(&d) {
          out.push(d);
        }
      }
    } else {
      out.push(ch);
    }
  }
  out
}

fn is_mostly_devanagari(s: &str) -> bool {
  let mut dev = 0usize;
  let mut lat = 0usize;
  for c in s.chars() {
    if ('\u{0900}'..='\u{097F}').contains(&c) {
      dev += 1;
    } else if c.is_alphabetic() {
      lat += 1;
    }
  }
  dev >= 2 && dev * 10 >= (dev + lat) * 6
}

fn is_page_structural_line(s: &str) -> bool {
  static ROMAN_RE: OnceLock<Regex> = OnceLock::new();
  static HDR_RE: OnceLock<Regex> = OnceLock::new();
  static CHARU_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static SUTRA_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static PAGE_NUM_RE: OnceLock<Regex> = OnceLock::new();
  static ENDS_RE: OnceLock<Regex> = OnceLock::new();
  let sa = strip_latin_diacritics(s);
  re_cached(&ROMAN_RE, r"^(?:I|II|III|IV|V|VI|VII|VIII|IX|X|XI|XII|XIII|XIV|XV)\.?$").is_match(&sa)
    || re_cached(&PAGE_NUM_RE, r"^[\d०-९]{1,4}$").is_match(s)
    || re_cached(
      &HDR_RE,
      r"(?i)^(?:LECTURES\s+(?:ON|IN|UN)\s+|PASPAS['’`\s]*A?H?N[IT]?KA|PRATYAHARAHN[IT]KA|VRDDH[YV]AHN[IT]KA)",
    )
    .is_match(&sa)
    || re_cached(
      &CHARU_HDR_RE,
      r"^(?:(?:व्यां?|व्यो|व्यकि|व्य|ध्या|न्या)करण[\s\-]*म[हद]{1,2}ाभा(?:ष्य|ग्य)\S*|(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|यतुर्थ|पञ्चम|पंचम|पचम|पश्चिम|षष्ठ|षष्ट|पष्ठ|पष्ट|पठ|सप्तम|संतम|अष्टम|नवम|मवम|नंवम)\s*(?:आ|मा|शा|भा|ला)?(?:ह्न|ह|द)िक[ंे\.\s]*)$",
    )
    .is_match(s)
    || (s.chars().count() < 120
      && re_cached(
        &SUTRA_HDR_RE,
        r"[।|॥\(]\s*[१-८1-8]\s*[।|॥,\.\-]\s*[१-४1-4]\s*[।|॥,\.\-]\s*[०-९\d]{1,3}",
      )
      .is_match(s))
    || (re_cached(&ENDS_RE, r"(?i)(?:ahnik|vrddhy).*ends\.?$").is_match(&sa) && s.chars().count() < 80)
    || (s.chars().count() < 32
      && (s.contains("पस्पशाह्निकम्")
        || s.contains("प्रत्याहाराह्निकम्")
        || s.contains("वृद्धयाह्निकम्")
        || s.contains("वृद्ध्याह्निकम्")
        || s.contains("आह्निक")))
}

/// Unwrap physical line breaks and de-hyphenate split Latin/Devanagari words from Chitrapathak-2 page OCR.
pub fn unwrap_chitrapathak_page(text: &str) -> String {
  static NEW_PARA_RE: OnceLock<Regex> = OnceLock::new();
  let new_para_re = re_cached(
    &NEW_PARA_RE,
    r"^(?:[\d०-९]+\.\s|\*|†|\+|Note\b|NOTE\b|Cf\.|N\.B\.|\([\d०-९]+\)|#{1,4}\s|\(वा०?\))",
  );

  let mut out: Vec<String> = Vec::new();
  let mut prev_raw_len = 0usize;
  let mut prev_is_dev = false;
  let mut prev_struct = true;

  for raw in text.lines() {
    let s = raw.trim();
    if s.is_empty() {
      continue;
    }
    let cur_len = s.chars().count();
    let cur_dev = is_mostly_devanagari(s);
    let cur_struct = is_page_structural_line(s);

    let mut joined = false;
    if !prev_struct && !cur_struct {
      if let Some(prev) = out.last_mut() {
        let ends_hyph_word = prev.ends_with('-')
          && prev
            .chars()
            .rev()
            .nth(1)
            .map(|c| c.is_alphabetic() || ('\u{0900}'..='\u{097F}').contains(&c))
            .unwrap_or(false);
        let first_ch = s.chars().next().unwrap_or(' ');
        let starts_dev = ('\u{0900}'..='\u{097F}').contains(&first_ch);
        let starts_lower_lat = first_ch.is_alphabetic() && !starts_dev && first_ch.is_lowercase();

        if ends_hyph_word && ((prev_is_dev && starts_dev) || (!prev_is_dev && starts_lower_lat)) {
          let low_prev = prev.to_lowercase();
          if !prev_is_dev && (low_prev.ends_with("non-") || low_prev.ends_with("self-")) {
            prev.push_str(s);
          } else {
            prev.pop();
            prev.push_str(s);
          }
          joined = true;
        } else if prev_is_dev == cur_dev && !new_para_re.is_match(s) {
          let ends_term = prev.ends_with('.')
            || prev.ends_with('!')
            || prev.ends_with('?')
            || prev.ends_with('।')
            || prev.ends_with('॥')
            || prev.ends_with("||")
            || prev.ends_with(':')
            || prev.ends_with('*');
          if !ends_term {
            prev.push(' ');
            prev.push_str(s);
            joined = true;
          } else if !prev_is_dev && prev.ends_with('.') && prev_raw_len >= 46 && cur_len >= 12 {
            prev.push(' ');
            prev.push_str(s);
            joined = true;
          }
        }
      }
    }

    if !joined {
      out.push(s.to_string());
    }
    prev_raw_len = cur_len;
    prev_is_dev = cur_dev;
    prev_struct = cur_struct;
  }
  out.join("\n\n")
}

pub const DEFAULT_CHITRAPATHAK_MODEL: &str = "krutrim-ai-labs/Chitrapathak-2";
pub const DEFAULT_CHITRAPATHAK_DATASET_ID: &str = "vishvasvasuki/chitrapathak-ocr-batch";
pub const DEFAULT_CHITRAPATHAK_KERNEL_ID: &str = "vishvasvasuki/chitrapathak-ocr-infer";
pub const DEFAULT_MAX_PIXELS: usize = 1_500_000;
pub const DEFAULT_MAX_NEW_TOKENS: usize = 3072;
pub const DEFAULT_RESULTS_NAME: &str = "chitrapathak_ocr_results.jsonl";
pub const DEFAULT_PROMPT: &str = "Extract all text from this document page accurately.";
pub const COLAB_NOTEBOOK_NAME: &str = "chitrapathak_ocr_colab.ipynb";
pub const DEFAULT_COLAB_ZIP_NAME: &str = "chitrapathak_ocr_batch.zip";
pub const COLAB_DRIVE_DIR: &str = "chitrapathak_ocr";

pub fn clean_ocr_text(raw: &str) -> String {
  raw
    .replace("<|im_end|>", "")
    .replace("<|endoftext|>", "")
    .trim()
    .to_string()
}

pub fn has_repeat_loop(text: &str) -> bool {
  super::sansar_ocr::detect_repeat_loop(text, 4)
}

#[allow(clippy::too_many_arguments)]
pub fn stage_chitrapathak_ocr_dataset(
  targets: &[super::kaggle_common::PdfPageTarget],
  staging_dir: &std::path::Path,
  dataset_id: &str,
  model_id: &str,
  prompt: &str,
  dpi: u32,
  split_two_column: bool,
  max_pixels: usize,
  max_new_tokens: usize,
  push: bool,
  wait_ready: bool,
  version_msg: &str,
) -> Result<std::path::PathBuf, String> {
  if staging_dir.exists() {
    std::fs::remove_dir_all(staging_dir).map_err(|e| e.to_string())?;
  }
  std::fs::create_dir_all(staging_dir.join("pages")).map_err(|e| e.to_string())?;

  let mut items = Vec::new();
  let mut save_page = |mut im: image::RgbImage, page_id: &str, doc_id: &str, pno: Option<usize>, side: &str| -> Result<(), String> {
    let (w, h) = (im.width() as usize, im.height() as usize);
    if w * h > max_pixels {
      let sc = (max_pixels as f64 / (w * h) as f64).sqrt();
      let nw = (((w as f64 * sc) / 28.0).round() as u32 * 28).max(28);
      let nh = (((h as f64 * sc) / 28.0).round() as u32 * 28).max(28);
      im = image::imageops::resize(&im, nw, nh, image::imageops::FilterType::Lanczos3);
    }
    let rel = format!("pages/{page_id}.jpg");
    im.save_with_format(staging_dir.join(&rel), image::ImageFormat::Jpeg)
      .map_err(|e| e.to_string())?;
    items.push(serde_json::json!({
      "page_id": page_id,
      "doc_id": doc_id,
      "page": pno,
      "side": side,
      "image_rel": rel,
    }));
    Ok(())
  };

  for (base_id, doc_id, pno, rgb) in super::kaggle_common::render_target_images(targets, dpi)? {
    if split_two_column {
      let (l, r) = super::kaggle_common::split_two_column_rgb(rgb);
      save_page(l, &format!("{base_id}_L"), &doc_id, pno, "left")?;
      save_page(r, &format!("{base_id}_R"), &doc_id, pno, "right")?;
    } else {
      save_page(rgb, &base_id, &doc_id, pno, "full")?;
    }
  }

  let manifest = serde_json::json!({
    "model_id": model_id,
    "prompt": prompt,
    "max_pixels": max_pixels,
    "max_new_tokens": max_new_tokens,
    "items": items,
  });
  std::fs::write(
    staging_dir.join("manifest.json"),
    serde_json::to_string_pretty(&manifest).unwrap(),
  )
  .map_err(|e| e.to_string())?;
  super::kaggle_common::write_dataset_metadata(staging_dir, dataset_id, "CC0-1.0")?;
  if push {
    super::kaggle_common::upsert_kaggle_dataset(staging_dir, dataset_id, version_msg, wait_ready, 180)?;
  }
  Ok(staging_dir.to_path_buf())
}

pub fn push_chitrapathak_kernel(
  kernel_stage_dir: &std::path::Path,
  dataset_id: &str,
  kernel_id: &str,
  machine_shape: &str,
  push: bool,
) -> Result<std::path::PathBuf, String> {
  let dir = super::kaggle_common::kaggle_workers_dir();
  super::kaggle_common::stage_kaggle_kernel(
    kernel_stage_dir,
    &dir.join("infer_chitrapathak_ocr.py"),
    &dir.join("chitrapathak-ocr-kernel-metadata.json"),
    dataset_id,
    kernel_id,
    machine_shape,
    push,
  )
}

pub fn run_chitrapathak_interactive(
  out_dir: &std::path::Path,
  kernel_id: &str,
  machine_shape: &str,
  poll_interval_s: f64,
  max_wait_s: f64,
  auto_cancel: bool,
) -> Result<serde_json::Value, String> {
  let worker = super::kaggle_common::kaggle_workers_dir().join("infer_chitrapathak_ocr.py");
  crate::remote_jobs::run_on_kaggle_interactive(
    kernel_id,
    &worker,
    out_dir,
    &[DEFAULT_RESULTS_NAME.to_string()],
    &std::collections::BTreeMap::new(),
    machine_shape,
    "chitrapathak_ocr.log",
    poll_interval_s,
    max_wait_s,
    auto_cancel,
  )
}

pub fn load_chitrapathak_ocr_results(results_jsonl_path: &std::path::Path) -> Result<Vec<serde_json::Value>, String> {
  let raw = std::fs::read_to_string(results_jsonl_path).map_err(|e| e.to_string())?;
  let mut rows = Vec::new();
  for ln in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
    let mut rec: serde_json::Value = serde_json::from_str(ln).map_err(|e| e.to_string())?;
    if rec["status"].as_str() == Some("ok") {
      let cleaned = clean_ocr_text(
        rec["text"]
          .as_str()
          .or_else(|| rec["raw"].as_str())
          .unwrap_or(""),
      );
      let rep = rec["repeat_loop"].as_bool().unwrap_or(false) || has_repeat_loop(&cleaned);
      rec["clean_text"] = serde_json::Value::String(cleaned);
      rec["repeat_loop"] = serde_json::Value::Bool(rep);
    }
    rows.push(rec);
  }
  Ok(rows)
}

pub fn export_results_to_markdown(
  results_jsonl_path: &std::path::Path,
  dest_md: &std::path::Path,
  title: Option<&str>,
  include_page_markers: bool,
  flag_repeat_loops: bool,
  unwrap_lines: bool,
) -> Result<std::path::PathBuf, String> {
  let rows = load_chitrapathak_ocr_results(results_jsonl_path)?;
  let mut parts = Vec::new();
  if let Some(t) = title {
    parts.push(format!("+++\ntitle = \"{t}\"\n+++"));
  }
  for r in rows {
    if r["status"].as_str() != Some("ok") {
      continue;
    }
    if include_page_markers {
      if let Some(pno) = r["page"].as_u64() {
        parts.push(format!("[[P{pno:03}]]"));
      }
    }
    let mut txt = r["clean_text"].as_str().unwrap_or("").trim().to_string();
    if unwrap_lines && !txt.is_empty() {
      txt = unwrap_chitrapathak_page(&txt);
    }
    if flag_repeat_loops && r["repeat_loop"].as_bool().unwrap_or(false) {
      txt = format!("<!-- REPEAT_LOOP -->\n{txt}");
    }
    if !txt.is_empty() {
      parts.push(txt);
    }
  }
  if let Some(parent) = dest_md.parent() {
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
  }
  std::fs::write(dest_md, format!("{}\n", parts.join("\n\n"))).map_err(|e| e.to_string())?;
  Ok(dest_md.to_path_buf())
}

pub fn zip_staged_dataset(
  staging_dir: &std::path::Path,
  zip_path: Option<&std::path::Path>,
) -> Result<std::path::PathBuf, String> {
  let mut extra = std::collections::BTreeMap::new();
  extra.insert(
    "infer_chitrapathak_ocr.py".to_string(),
    super::kaggle_common::kaggle_workers_dir().join("infer_chitrapathak_ocr.py"),
  );
  crate::remote_jobs::zip_batch(
    staging_dir,
    zip_path,
    DEFAULT_COLAB_ZIP_NAME,
    &extra,
    &std::collections::BTreeMap::new(),
    &[".zip", ".ipynb"],
    &["infer_chitrapathak_ocr.py"],
  )
}

pub fn build_colab_notebook(
  dest_path: &std::path::Path,
  batch_name: &str,
  zip_name: &str,
  n_pages: usize,
  model_id: &str,
) -> Result<std::path::PathBuf, String> {
  let slug = crate::remote_jobs::batch_slug(batch_name, "chitrapathak_ocr_batch");
  let args = vec![
    "--input-dir".into(),
    "{BATCH}".into(),
    "--out-dir".into(),
    "{OUT}".into(),
  ];
  let summary = format!("`{n_pages}` page(s) · model `{model_id}` · archive `{zip_name}`");
  let out_dir = format!("/content/drive/MyDrive/{COLAB_DRIVE_DIR}/{slug}");
  let results_zip = format!("{slug}_results.zip");
  let drive_dir = format!("MyDrive/{COLAB_DRIVE_DIR}");
  let notes = vec![
    "Each page is flushed immediately to Drive (`chitrapathak_ocr_results.jsonl`) and resumed automatically on restart.".into(),
    "3B FP16 weights (~6 GB VRAM) fit comfortably on a single free Colab T4.".into(),
  ];
  crate::remote_jobs::build_colab_notebook(
    dest_path,
    &format!("Chitrapathak-2 OCR — `{batch_name}`"),
    "infer_chitrapathak_ocr.py",
    &args,
    Some(batch_name),
    &summary,
    zip_name,
    &out_dir,
    Some(&results_zip),
    &[],
    &notes,
    &drive_dir,
  )
}

pub fn prepare_colab_batch(
  staging_dir: &std::path::Path,
  batch_name: Option<&str>,
  drive_upload: bool,
  drive_key: Option<&str>,
) -> Result<crate::remote_jobs::ColabBatch, String> {
  if !staging_dir.is_dir() {
    return Err(format!("Missing staging dir {}", staging_dir.display()));
  }
  let manifest_fp = staging_dir.join("manifest.json");
  let manifest = if manifest_fp.is_file() {
    std::fs::read_to_string(&manifest_fp)
      .ok()
      .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
      .unwrap_or_else(|| serde_json::json!({}))
  } else {
    serde_json::json!({})
  };
    let n_pages = manifest["items"].as_array().map(|a| a.len()).unwrap_or(0);
    let model_id = manifest["model_id"].as_str().unwrap_or(DEFAULT_CHITRAPATHAK_MODEL);
    let bname = batch_name
        .map(str::to_string)
        .unwrap_or_else(|| {
            staging_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("chitrapathak-ocr-batch")
                .to_string()
        });
    let zip_name = match batch_name {
        Some(bn) => format!("{}_batch.zip", crate::remote_jobs::batch_slug(bn, "chitrapathak_ocr")),
        None => DEFAULT_COLAB_ZIP_NAME.to_string(),
    };
    let zp = zip_staged_dataset(staging_dir, Some(&staging_dir.join(&zip_name)))?;
    let nb = build_colab_notebook(
        &staging_dir.join(COLAB_NOTEBOOK_NAME),
        &bname,
        zp.file_name().and_then(|s| s.to_str()).unwrap_or(DEFAULT_COLAB_ZIP_NAME),
        n_pages,
        model_id,
    )?;
  let drive_file_ids = if drive_upload {
    let key = drive_key
      .map(str::to_string)
      .unwrap_or_else(crate::remote_jobs::default_google_key);
    crate::remote_jobs::upload_to_drive(&[zp.clone(), nb.clone()], Some(std::path::Path::new(&key)))?
  } else {
    Vec::new()
  };
  Ok(crate::remote_jobs::ColabBatch {
    staging_dir: staging_dir.to_path_buf(),
    zip_path: zp,
    notebook_path: nb,
    drive_file_ids,
  })
}

pub fn load_colab_results_zip(
  zip_path: &std::path::Path,
  dest_dir: Option<&std::path::Path>,
) -> Result<Vec<serde_json::Value>, String> {
  let out_dir = crate::remote_jobs::unpack_results(zip_path, dest_dir)?;
  load_chitrapathak_ocr_results(&out_dir.join(DEFAULT_RESULTS_NAME))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_parse_pages_arg() {
    assert_eq!(parse_pages_arg(Some("12,15-17,30")), vec![12, 15, 16, 17, 30]);
    assert_eq!(parse_pages_arg(None), Vec::<i64>::new());
  }

  #[test]
  fn test_unwrap_chitrapathak_page_dehyphenates_latin_and_devanagari() {
    let page = "LECTURES ON PATANJALI'S MAHABHASYA\n\
The expression is a sutra-like sen-\n\
tence of the Mahābhāṣyakāra and it is non-\n\
eternal in nature.\n\
संज्ञा-\n\
संप्रत्ययार्थः\n\
I\n\
अथ शब्दानुशासनम्\n\
6";
    let out = unwrap_chitrapathak_page(page);
    assert!(out.contains("sentence of the Mahābhāṣyakāra and it is non-eternal"));
    assert!(out.contains("संज्ञासंप्रत्ययार्थः"));
    assert!(out.contains("\n\nI\n\nअथ शब्दानुशासनम्"));
  }

  #[test]
  fn test_chitrapathak_stage_and_colab() {
    let tmp = tempfile::tempdir().unwrap();
    let img_fp = tmp.path().join("page.png");
    image::RgbImage::from_pixel(1200, 1600, image::Rgb([245, 245, 245]))
      .save(&img_fp)
      .unwrap();
    let st = stage_chitrapathak_ocr_dataset(
      &[super::super::kaggle_common::PdfPageTarget {
        doc_id: "sample".into(),
        source_path: img_fp,
        pages: vec![],
      }],
      &tmp.path().join("stage"),
      DEFAULT_CHITRAPATHAK_DATASET_ID,
      DEFAULT_CHITRAPATHAK_MODEL,
      DEFAULT_PROMPT,
      220,
      false,
      DEFAULT_MAX_PIXELS,
      DEFAULT_MAX_NEW_TOKENS,
      false,
      false,
      "msg",
    )
    .unwrap();
    let batch = prepare_colab_batch(&st, Some("chitra p1"), false, None).unwrap();
    assert!(batch.zip_path.is_file());
    assert_eq!(batch.notebook_path.file_name().unwrap(), COLAB_NOTEBOOK_NAME);
  }
}
