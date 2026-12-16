use fancy_regex::Regex as FRegex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

fn page_marker_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"(\[\[P[^\]]+\]\])").unwrap())
}
fn roman_vals(c: char) -> Option<i64> {
  match c { 'i' => Some(1), 'v' => Some(5), 'x' => Some(10), 'l' => Some(50), 'c' => Some(100), 'd' => Some(500), 'm' => Some(1000), _ => None }
}

pub fn roman_to_int(roman: &str) -> Option<i64> {
  let s = roman.trim().to_lowercase();
  if s.is_empty() { return None; }
  let mut total: i64 = 0;
  let mut prev: i64 = 0;
  for ch in s.chars().rev() {
    let val = roman_vals(ch)?;
    if val < prev { total -= val; } else { total += val; }
    prev = val;
  }
  Some(total)
}

pub fn resolve_pdf_page(page_id: &str, arabic_offset: i64, roman_offset: i64, page_map: Option<&HashMap<String, i64>>) -> Option<i64> {
  if let Some(m) = page_map {
    if let Some(v) = m.get(page_id) { return Some(*v); }
  }
  let core = if let Some(rest) = page_id.strip_prefix('P') { rest } else { page_id };
  if !core.is_empty() && core.chars().all(|c| c.is_ascii_digit()) {
    return Some(core.parse::<i64>().ok()? + arabic_offset);
  }
  if let Some(rnum) = roman_to_int(core) {
    return Some(rnum + roman_offset);
  }
  None
}

fn re_footnote_def() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"^\[\^[^\]\n]+\]:").unwrap()) }
fn re_deva() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"\p{Devanagari}").unwrap()) }
fn re_strip_markers() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"\[\[[^\]]+\]\]|\[\^[^\]]+\]|\+\+\+\([^)]*\)\+\+\+").unwrap()) }
fn re_digits() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"\b\d+(?:[-.]\d+)*(?:म्|ल्|क्कुम्|क्कु|वदु)?\b").unwrap()) }
fn re_roman_ord() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?:^|[\s(])(?:i{1,3}|iv|v|vi{0,3})[.)]").unwrap()) }
fn re_ace() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"\bACE\b").unwrap()) }
fn re_latin_junk() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"[A-Za-z$@#~`_]").unwrap()) }
fn re_deva_digit_mix() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"\p{Devanagari}\d|\d\p{Devanagari}").unwrap()) }
fn re_bad_char() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r#"[^\s\p{Devanagari}\p{Kannada}\p{Latin}\d।॥,.;:!?"'""'‘’“”\-–—()\[\]{}/*+&%=]"#).unwrap()) }
fn re_bad_colon() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?:^|[\s,])[:](?!-)|\[:").unwrap()) }

pub fn is_garbled_devanagari_paragraph(para: &str) -> bool {
  let stripped = para.trim();
  if re_footnote_def().is_match(stripped).unwrap_or(false) { return false; }
  let mut lines_out: Vec<String> = Vec::new();
  for ln in stripped.split('\n') {
    let mut s = ln.trim_start().to_string();
    // remove leading heading markers then leading blockquote/number markers
    while s.starts_with('#') { s.remove(0); }
    s = s.trim_start().to_string();
    // ^\s*(?:\d+[.)]\s*)?>\s*
    let re_prefix = FRegex::new(r"^(?:\d+[.)]\s*)?>\s*").unwrap();
    s = re_prefix.replace(&s, "").to_string();
    lines_out.push(s);
  }
  let s = lines_out.join("\n");
  let s = re_strip_markers().replace_all(&s, "").to_string();
  if !re_deva().is_match(&s).unwrap_or(false) { return false; }
  let mut s2 = re_digits().replace_all(&s, "").to_string();
  s2 = re_roman_ord().replace_all(&s2, " ").to_string();
  s2 = re_ace().replace_all(&s2, "").to_string();
  s2 = s2.replace("\\-", "-").replace("\\[", "[").replace("\\]", "]");
  re_latin_junk().is_match(&s2).unwrap_or(false)
    || re_deva_digit_mix().is_match(&s2).unwrap_or(false)
    || re_bad_char().is_match(&s2).unwrap_or(false)
    || re_bad_colon().is_match(&s2).unwrap_or(false)
}

pub fn extract_page_slices(md_text: &str, page_marker_position: &str) -> Result<Vec<(String, String)>, String> {
  if page_marker_position != "end" && page_marker_position != "start" {
    return Err(format!("page_marker_position must be 'end' or 'start', got {:?}", page_marker_position));
  }
  let mut parts: Vec<String> = Vec::new();
  let mut last = 0usize;
  let re = page_marker_re();
  for m in re.find_iter(md_text) {
    let m = m.map_err(|e| e.to_string())?;
    parts.push(md_text[last..m.start()].to_string());
    parts.push(md_text[m.start()..m.end()].to_string());
    last = m.end();
  }
  parts.push(md_text[last..].to_string());
  let mut slices: Vec<(String, String)> = Vec::new();
  let mut i: usize = 1;
  while i < parts.len() {
    let marker = &parts[i];
    let pid = marker[2..marker.len()-2].to_string();
    let slice_txt = if page_marker_position == "end" { parts[i-1].clone() } else { parts.get(i+1).cloned().unwrap_or_default() };
    slices.push((pid, slice_txt));
    i += 2;
  }
  Ok(slices)
}

pub fn find_garbled_page_targets(
  md_text: &str,
  arabic_offset: i64,
  roman_offset: i64,
  page_map: Option<&HashMap<String, i64>>,
  skip_page_ids: &HashSet<String>,
  page_marker_position: &str,
) -> Result<Vec<(String, i64, Vec<String>, Vec<usize>)>, String> {
  let slices = extract_page_slices(md_text, page_marker_position)?;
  let mut out = Vec::new();
  for (pid, slice_txt) in slices {
    if skip_page_ids.contains(&pid) { continue; }
    let paras: Vec<String> = slice_txt.split("\n\n").map(|s| s.to_string()).collect();
    let bad_idxs: Vec<usize> = paras.iter().enumerate().filter(|(_, p)| is_garbled_devanagari_paragraph(p)).map(|(i, _)| i).collect();
    if bad_idxs.is_empty() { continue; }
    let pdf_no = match resolve_pdf_page(&pid, arabic_offset, roman_offset, page_map) {
      Some(n) if n >= 1 => n,
      _ => continue,
    };
    out.push((pid, pdf_no, paras, bad_idxs));
  }
  Ok(out)
}

pub fn build_repair_prompt(page_id: &str, paragraphs: &[String], garbled_indices: &[usize], extra_rules: &str) -> String {
  let numbered: Vec<String> = garbled_indices.iter().map(|&idx| format!("[{}] {}", idx, paragraphs.get(idx).cloned().unwrap_or_default())).collect();
  let numbered = numbered.join("\n\n");
  let extra = if extra_rules.trim().is_empty() { String::new() } else { format!("\n{}", extra_rules.trim()) };
  let sample_idx = garbled_indices.first().copied().unwrap_or(0);
  let page_disp = page_id.strip_prefix('P').unwrap_or(page_id);
  format!(
    "You are repairing OCR-corrupted paragraphs from printed page {} by comparing them against the attached scan image.\nFor EACH listed index, compare against the scan image and produce the corrected text:\n- Restore every mangled/missing word, quote, or phrase in clean script.\n- Fix garbled ASCII/digits/symbols, misread glyphs, and duplicated or dropped words against the image.\n- Preserve existing editorial/footnote markers (`[[...]]`, `[^...]`, `+++(...)+++`) if valid; remove stray OCR noise.\n- Return a JSON object mapping each string index key (e.g. \"{}\") to its corrected paragraph string.{}\n\nParagraphs to repair:\n{}",
    page_disp, sample_idx, extra, numbered
  )
}

fn transliterate_remaining_tamil_runs(text: &str) -> String {
  if !text.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)) {
    return text.to_string();
  }
  let mut out = String::with_capacity(text.len());
  let mut run = String::new();
  for ch in text.chars() {
    if ('\u{0B80}'..='\u{0BFF}').contains(&ch) {
      run.push(ch);
    } else {
      if !run.is_empty() {
        let tr = sanscript::tamil::transliterate_tamil(&run, "devanagari")
          .unwrap_or_else(|_| run.clone());
        out.push_str(&tr);
        run.clear();
      }
      out.push(ch);
    }
  }
  if !run.is_empty() {
    let tr = sanscript::tamil::transliterate_tamil(&run, "devanagari")
      .unwrap_or(run);
    out.push_str(&tr);
  }
  sanscript::tamil::manipravaalify(&out)
}

pub fn apply_gemini_repairs_to_markdown(
  md_text: &str,
  repairs_by_pid: &HashMap<String, HashMap<String, String>>,
  page_marker_position: &str,
  normalize_devanagari_colon_visarga: bool,
  transliterate_remaining_tamil: bool,
) -> Result<(String, usize), String> {
  if page_marker_position != "end" && page_marker_position != "start" {
    return Err(format!("page_marker_position must be 'end' or 'start', got {:?}", page_marker_position));
  }
  let mut parts: Vec<String> = Vec::new();
  let mut last = 0usize;
  let re = page_marker_re();
  for m in re.find_iter(md_text) {
    let m = m.map_err(|e| e.to_string())?;
    parts.push(md_text[last..m.start()].to_string());
    parts.push(md_text[m.start()..m.end()].to_string());
    last = m.end();
  }
  parts.push(md_text[last..].to_string());
  let mut merged_pages: usize = 0;
  let mut i: usize = 1;
  while i < parts.len() {
    let marker = parts[i].clone();
    let pid = marker[2..marker.len()-2].to_string();
    if let Some(repairs) = repairs_by_pid.get(&pid) {
      if !repairs.is_empty() {
        let slice_idx: isize = if page_marker_position == "end" { i as isize - 1 } else { i as isize + 1 };
        if slice_idx >= 0 && (slice_idx as usize) < parts.len() {
          let slice_idx = slice_idx as usize;
          let mut paras: Vec<String> = parts[slice_idx].split("\n\n").map(|s| s.to_string()).collect();
          let mut changed = false;
          let mut keys: Vec<(&String, &String)> = repairs.iter().collect();
          keys.sort_by(|a, b| a.0.cmp(b.0));
          for (k_str, new_para) in keys {
            if let Ok(p_idx) = k_str.parse::<usize>() {
              if p_idx < paras.len() {
                let mut cleaned = new_para.trim().to_string();
                if transliterate_remaining_tamil {
                  cleaned = transliterate_remaining_tamil_runs(&cleaned);
                }
                if normalize_devanagari_colon_visarga {
                  // (?<=[क-हअ-औा-ौ]):(?![-\s]*[—=]|-)
                  let colon_re = FRegex::new(r"(?<=[क-हअ-औा-ौ]):(?![-\s]*[—=]|-)").unwrap();
                  cleaned = colon_re.replace_all(&cleaned, "ः").to_string();
                }
                cleaned = cleaned.replace('|', "।");
                paras[p_idx] = cleaned;
                changed = true;
              }
            }
          }
          if changed {
            let mut joined = paras.join("\n\n");
            if page_marker_position == "end" && parts[slice_idx].ends_with(' ') {
              joined = joined.trim_end().to_string() + " ";
            } else if page_marker_position == "end" && parts[slice_idx].ends_with("\n\n") {
              joined = joined.trim_end().to_string() + "\n\n";
            }
            if page_marker_position == "start" && parts[slice_idx].starts_with("\n\n") {
              joined = "\n\n".to_string() + joined.trim_start_matches('\n');
            }
            parts[slice_idx] = joined;
            merged_pages += 1;
          }
        }
      }
    }
    i += 2;
  }
  let mut out = parts.concat();
  let re_space = FRegex::new(r"(\S)(\[\[P[0-9ivxlcdm]+\]\])").unwrap();
  out = re_space.replace_all(&out, "$1 $2").to_string();
  let re_nl3 = FRegex::new(r"\n{3,}").unwrap();
  out = re_nl3.replace_all(&out, "\n\n").to_string();
  out = out.trim().to_string() + "\n";
  Ok((out, merged_pages))
}

pub const DEFAULT_REPAIR_MODEL: &str = "gemini-4-neon";
pub const DEFAULT_AGY_MODEL: &str = "gemini-4-neon-low";
pub const AGY_BIN: &str = "/opt/ai/antigravity/bin/agy";

#[derive(Clone, Debug)]
pub struct RepairPageTarget {
  pub page_id: String,
  pub pdf_page: usize,
  pub paragraphs: Vec<String>,
  pub garbled_indices: Vec<usize>,
}

pub fn load_repair_jsonl(jsonl_path: &std::path::Path) -> HashMap<String, serde_json::Value> {
  let mut done = HashMap::new();
  let Ok(raw) = std::fs::read_to_string(jsonl_path) else {
    return done;
  };
  for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
    if let Ok(rec) = serde_json::from_str::<serde_json::Value>(line) {
      if rec["status"].as_str() == Some("ok") {
        if let Some(pid) = rec["pid"].as_str() {
          done.insert(pid.to_string(), rec);
        }
      }
    }
  }
  done
}

fn coerce_repair_str(val: &serde_json::Value, idx: usize) -> Result<String, String> {
  let mut cur = val;
  loop {
    if let Some(obj) = cur.as_object() {
      let key = idx.to_string();
      if let Some(v) = obj.get(&key) {
        cur = v;
      } else if obj.len() == 1 {
        cur = obj.values().next().unwrap();
      } else {
        return Err(format!("Unexpected nested dict for index {idx}"));
      }
    } else if let Some(arr) = cur.as_array() {
      if arr.len() == 1 {
        cur = &arr[0];
      } else {
        return Err(format!("Unexpected nested list for index {idx}: len={}", arr.len()));
      }
    } else {
      return Ok(match cur {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
      });
    }
  }
}

pub fn agy_generate_image_json(
  im: &image::RgbImage,
  prompt: &str,
  model_id: &str,
) -> Result<String, String> {
  let tmp_root = std::path::Path::new("/tmp/opencode/agy_repair");
  std::fs::create_dir_all(tmp_root).map_err(|e| e.to_string())?;
  let tf = tempfile::Builder::new()
    .suffix(".png")
    .tempfile_in(tmp_root)
    .map_err(|e| e.to_string())?;
  im.save_with_format(tf.path(), image::ImageFormat::Png)
    .map_err(|e| e.to_string())?;
  let full_prompt = format!(
    "Read the image at {} and follow these instructions carefully.\nOutput ONLY the raw JSON object (no markdown fences or commentary).\n\n{prompt}",
    tf.path().display()
  );
  let mut cmd = if std::process::Command::new("which")
    .arg("systemd-run")
    .output()
    .is_ok_and(|o| o.status.success())
  {
    let mut c = std::process::Command::new("systemd-run");
    c.args([
      "--user",
      "--scope",
      "-p",
      "MemoryMax=4G",
      "env",
      "GOMEMLIMIT=3500MiB",
      AGY_BIN,
    ]);
    c
  } else {
    let mut c = std::process::Command::new(AGY_BIN);
    c.env("GOMEMLIMIT", "3500MiB");
    c
  };
  let out = cmd
    .args([
      "-p",
      &full_prompt,
      "--dangerously-skip-permissions",
      "--mode",
      "auto",
      "--model",
      model_id,
      "--output-format",
      "json",
    ])
    .output()
    .map_err(|e| e.to_string())?;
  if !out.status.success() {
    return Err(format!(
      "agy exited with {:?}: {}",
      out.status.code(),
      String::from_utf8_lossy(&out.stderr)
    ));
  }
  let outer: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
  let mut txt = outer["response"]
    .as_str()
    .or_else(|| outer["result"].as_str())
    .or_else(|| outer["text"].as_str())
    .unwrap_or("")
    .trim()
    .to_string();
  let fence = regex::Regex::new(r"(?s)```(?:json)?\s*\n(.*?)\n```").unwrap();
  if let Some(cap) = fence.captures(&txt) {
    txt = cap[1].trim().to_string();
  }
  if txt.is_empty() {
    Ok("{}".to_string())
  } else {
    Ok(txt)
  }
}

fn gemini_generate_image_json(
  api_key_path: &str,
  cred_path: Option<&std::path::Path>,
  im: &image::RgbImage,
  prompt: &str,
  model_id: &str,
) -> Result<String, crate::llm::backend::LlmError> {
  use base64::Engine;
  use crate::llm::backend::{LlmBackend, LlmPart};
  let mut png_bytes = Vec::new();
  let mut cur = std::io::Cursor::new(&mut png_bytes);
  im.write_to(&mut cur, image::ImageFormat::Png)
    .map_err(|e| crate::llm::backend::LlmError::new(e.to_string()))?;
  let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
  let backend = crate::llm::gemini::GeminiBackend::new(
    Some(api_key_path),
    Some(model_id),
    cred_path.and_then(|p| p.to_str()),
  );
  let mut chat = backend.new_chat("", Some(model_id))?;
  chat.send_parts(&[
    LlmPart::InlineBase64 {
      media_type: "image/png".to_string(),
      data: b64,
    },
    LlmPart::Text(format!("{prompt}\nReturn ONLY raw JSON.")),
  ])
}

#[allow(clippy::too_many_arguments)]
pub fn repair_pages_with_gemini(
  pdf_path: &std::path::Path,
  targets: &[RepairPageTarget],
  out_jsonl: &std::path::Path,
  model_id: &str,
  api_key_path: &str,
  cred_path: Option<&std::path::Path>,
  dpi: u32,
  max_workers: usize,
  max_transient_retries: usize,
  extra_rules: &str,
  limit: usize,
  backend: &str,
) -> Result<HashMap<String, serde_json::Value>, String> {
  use rayon::prelude::*;
  use std::io::Write;
  if let Some(parent) = out_jsonl.parent() {
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
  }
  let mut done = load_repair_jsonl(out_jsonl);
  let mut pending: Vec<&RepairPageTarget> =
    targets.iter().filter(|t| !done.contains_key(&t.page_id)).collect();
  if limit > 0 {
    pending.truncate(limit);
  }
  if pending.is_empty() {
    return Ok(done);
  }
  let eff_model = if backend == "agy" && model_id == DEFAULT_REPAIR_MODEL {
    DEFAULT_AGY_MODEL
  } else {
    model_id
  };
  let lock = std::sync::Mutex::new(());
  let run_one = |t: &RepairPageTarget| -> serde_json::Value {
    let res = (|| -> Result<(HashMap<String, String>, String), String> {
      let im = crate::pdf::render_pdf_page_rgb(pdf_path, t.pdf_page, dpi, None)?;
      let prompt = build_repair_prompt(&t.page_id, &t.paragraphs, &t.garbled_indices, extra_rules);
      let (raw, used_key) = if backend == "agy" {
        (agy_generate_image_json(&im, &prompt, eff_model)?, "agy".to_string())
      } else {
        crate::llm::gemini::call_with_keys(
          api_key_path,
          cred_path,
          None,
          Some(eff_model),
          None,
          max_transient_retries,
          |k, c| {
            let txt = gemini_generate_image_json(k, c, &im, &prompt, eff_model)?;
            Ok((txt, k.to_string()))
          },
        )
        .map_err(|e| e.to_string())?
      };
      let cleaned_raw = {
        let trimmed = raw.trim();
        let fence = regex::Regex::new(r"(?s)```(?:json)?\s*\n(.*?)\n```").unwrap();
        fence
          .captures(trimmed)
          .map(|c| c[1].trim().to_string())
          .unwrap_or_else(|| trimmed.to_string())
      };
      let mut data: serde_json::Value =
        serde_json::from_str(&cleaned_raw).map_err(|e| e.to_string())?;
      if let Some(arr) = data.as_array() {
        if arr.len() == 1 && arr[0].is_object() {
          data = arr[0].clone();
        }
      }
      let mut repairs = HashMap::new();
      if let Some(arr) = data.as_array() {
        if arr.len() == t.garbled_indices.len() {
          for (&idx, val) in t.garbled_indices.iter().zip(arr.iter()) {
            repairs.insert(idx.to_string(), coerce_repair_str(val, idx)?);
          }
          return Ok((repairs, used_key));
        }
      }
      if let Some(obj) = data.as_object() {
        for &idx in &t.garbled_indices {
          let k = idx.to_string();
          let v = obj
            .get(&k)
            .ok_or_else(|| format!("Missing index {k} in Gemini repair JSON"))?;
          repairs.insert(k, coerce_repair_str(v, idx)?);
        }
        return Ok((repairs, used_key));
      }
      Err("Unexpected JSON repair shape".to_string())
    })();

    let rec = match res {
      Ok((repairs, key)) => serde_json::json!({
        "pid": t.page_id,
        "pdf_no": t.pdf_page,
        "status": "ok",
        "model": eff_model,
        "key": key,
        "repairs": repairs,
      }),
      Err(e) => serde_json::json!({
        "pid": t.page_id,
        "pdf_no": t.pdf_page,
        "status": "error",
        "error": e.chars().take(200).collect::<String>(),
      }),
    };
    let _g = lock.lock().unwrap();
    if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(out_jsonl) {
      let _ = writeln!(fh, "{}", serde_json::to_string(&rec).unwrap_or_default());
    }
    rec
  };

  let recs: Vec<serde_json::Value> = if max_workers <= 1 || pending.len() <= 1 {
    pending.iter().map(|t| run_one(t)).collect()
  } else {
    let pool = rayon::ThreadPoolBuilder::new()
      .num_threads(max_workers.min(pending.len()))
      .build()
      .map_err(|e| e.to_string())?;
    pool.install(|| pending.par_iter().map(|t| run_one(t)).collect())
  };
  for rec in recs {
    if rec["status"].as_str() == Some("ok") {
      if let Some(pid) = rec["pid"].as_str() {
        done.insert(pid.to_string(), rec);
      }
    }
  }
  Ok(done)
}

#[allow(clippy::too_many_arguments)]
pub fn repair_markdown_file(
  md_path: &std::path::Path,
  pdf_path: &std::path::Path,
  out_jsonl: &std::path::Path,
  arabic_offset: i64,
  roman_offset: i64,
  page_map: Option<&HashMap<String, i64>>,
  skip_page_ids: &HashSet<String>,
  page_marker_position: &str,
  model_id: &str,
  api_key_path: &str,
  cred_path: Option<&std::path::Path>,
  dpi: u32,
  max_workers: usize,
  extra_rules: &str,
  limit: usize,
  backend: &str,
  transliterate_remaining_tamil: bool,
  dry_run: bool,
) -> Result<serde_json::Value, String> {
  use md_curation::content_processor::details::model::Detail;
  use md_curation::content_processor::ocr_helper;
  use md_curation::file::MdFile;

  let mut md = MdFile::new(md_path.to_string_lossy().into_owned(), None);
  let (metadata, full_content) = md.read().map_err(|e| e.to_string())?;
  let (body, state_text) = ocr_helper::strip_llm_proofreading_state(&full_content);
  let raw_targets = find_garbled_page_targets(
    &body,
    arabic_offset,
    roman_offset,
    page_map,
    skip_page_ids,
    page_marker_position,
  )?;
  let targets: Vec<RepairPageTarget> = raw_targets
    .into_iter()
    .map(|(page_id, pdf_page, paragraphs, garbled_indices)| RepairPageTarget {
      page_id,
      pdf_page: pdf_page as usize,
      paragraphs,
      garbled_indices,
    })
    .collect();
  let done = repair_pages_with_gemini(
    pdf_path,
    &targets,
    out_jsonl,
    model_id,
    api_key_path,
    cred_path,
    dpi,
    max_workers,
    4,
    extra_rules,
    limit,
    backend,
  )?;
  let mut repairs_map: HashMap<String, HashMap<String, String>> = HashMap::new();
  for (pid, rec) in &done {
    if let Some(obj) = rec.get("repairs").and_then(|v| v.as_object()) {
      let inner: HashMap<String, String> = obj
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
        .collect();
      if !inner.is_empty() {
        repairs_map.insert(pid.clone(), inner);
      }
    }
  }
  let (new_body, merged_pages) = apply_gemini_repairs_to_markdown(
    &body,
    &repairs_map,
    page_marker_position,
    true,
    transliterate_remaining_tamil,
  )?;
  let new_content = if let Some(st) = state_text {
    let det = Detail::new(
      Some(ocr_helper::LLM_PROOFREADING_STATE_SUMMARY.to_string()),
      st.trim().to_string(),
    );
    let html = det
      .to_md_html(None)
      .map_err(|e| e.to_string())?
      .trim()
      .to_string();
    format!("{html}\n\n{new_body}")
  } else {
    new_body
  };
  if !dry_run && merged_pages > 0 {
    md.dump_to_file(&metadata, &new_content, false, true)
      .map_err(|e| e.to_string())?;
  }
  Ok(serde_json::json!({
    "targets": targets.len(),
    "repaired_ok": done.len(),
    "merged_pages": merged_pages,
  }))
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn test_roman_to_int() {
    assert_eq!(roman_to_int("xxiv"), Some(24));
    assert_eq!(roman_to_int("iv"), Some(4));
  }
  #[test]
  fn test_resolve_pdf_page() {
    assert_eq!(resolve_pdf_page("P142", 28, 0, None), Some(170));
    assert_eq!(resolve_pdf_page("Pxxv", 0, 2, None), Some(27));
  }
  #[test]
  fn test_is_garbled() {
    assert!(is_garbled_devanagari_paragraph("सामान्यकारणमे - HIHUमे ऎऩ्ऱदुम् तवऱु."));
    assert!(!is_garbled_devanagari_paragraph("(ल.उ.दी) यच् च [[वाधाच्च|बाधाच्च]] [^150_1] +++(टिप्पणी)+++ पट्टम् 22म् ."));
  }
  #[test]
  fn test_extract_page_slices() {
    let md = "a\n\n[[P1]]\n\nb[[P2]]\n";
    let slices = extract_page_slices(md, "end").unwrap();
    assert_eq!(slices[0].0, "P1");
  }
  #[test]
  fn test_apply_repairs_tamil() {
    let md = "foo\n\n[[P1]]\n";
    let mut inner = HashMap::new();
    inner.insert("0".to_string(), "मुதல் முதல்".to_string());
    let mut inner2 = HashMap::new();
    inner2.insert("0".to_string(), "முதல்".to_string());
    let mut outer = HashMap::new();
    outer.insert("P1".to_string(), inner2);
    let (out, cnt) = apply_gemini_repairs_to_markdown(md, &outer, "end", true, true).unwrap();
    assert_eq!(cnt, 1);
    assert!(out.contains("मुदल्"), "got: {}", out);
  }
}
