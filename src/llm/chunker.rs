//! Port of pure text-splitting and checkpoint-marker helpers from `doc_curation.llm.{detail_chunker,text_chunker}`.

use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const TAG_PATTERN: &str = r"[^\s>]+?";

fn continue_marker_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(&format!(
      r"<!--\s*{}-TEXT-CONTINUE(?:\s+done=(\d+)\s+total=(\d+))?\s*-->",
      TAG_PATTERN
    ))
    .unwrap()
  })
}

fn detail_split_marker_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(&format!(r"<!--\s*{}-DETAIL-SPLIT\s+(\d+)\s*-->", TAG_PATTERN)).unwrap()
  })
}

fn boundary_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"[।॥]+|[.!?…]+|\n+|\s+").unwrap())
}

fn blank_line_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"\n\s*\n+").unwrap())
}

pub fn provider_tag(provider_name: &str, model: &str) -> String {
  let clean_re = Regex::new(r"[^A-Za-z0-9_.+-]").unwrap();
  let p = clean_re.replace_all(provider_name, "").to_string();
  let m_last = model.rsplit('/').next().unwrap_or("");
  let m = clean_re.replace_all(m_last, "").to_string();
  if !m.is_empty() {
    format!("{}/{}", p, m)
  } else if !p.is_empty() {
    p
  } else {
    "Llm".to_string()
  }
}

pub fn split_resume_body(body: &str) -> Option<(String, String, usize, Option<usize>)> {
  let caps = continue_marker_re().captures(body)?;
  let m = caps.get(0)?;
  let done = caps
    .get(1)
    .and_then(|g| g.as_str().parse::<usize>().ok())
    .unwrap_or(0);
  let total = caps.get(2).and_then(|g| g.as_str().parse::<usize>().ok());
  Some((
    body[..m.start()].trim().to_string(),
    body[m.end()..].trim().to_string(),
    done,
    total,
  ))
}

pub fn split_oversized_para(para: &str, max_chunk_chars: usize) -> Vec<String> {
  let chars: Vec<char> = para.chars().collect();
  let n = chars.len();
  let min_cut = (max_chunk_chars as f64 * 0.3).floor() as usize;
  let min_cut = min_cut.max(1);
  let mut char_to_byte: Vec<usize> = Vec::with_capacity(n + 1);
  for (bi, _) in para.char_indices() {
    char_to_byte.push(bi);
  }
  char_to_byte.push(para.len());

  let mut chunks = Vec::new();
  let mut start = 0usize;
  while start < n {
    if n - start <= max_chunk_chars {
      let tail = para[char_to_byte[start]..].trim();
      if !tail.is_empty() {
        chunks.push(tail.to_string());
      }
      break;
    }
    let end_char = start + max_chunk_chars;
    let window = &para[char_to_byte[start]..char_to_byte[end_char]];
    let mut cut_char: Option<usize> = None;
    for mat in boundary_re().find_iter(window) {
      let end_c = window[..mat.end()].chars().count();
      if end_c >= min_cut {
        cut_char = Some(end_c);
      }
    }
    let cut = cut_char.unwrap_or(max_chunk_chars);
    let piece = para[char_to_byte[start]..char_to_byte[start + cut]].trim();
    if !piece.is_empty() {
      chunks.push(piece.to_string());
    }
    start += cut.max(1);
  }
  chunks
}

pub fn split_text_into_chunks(text: &str, max_chunk_chars: usize) -> Vec<String> {
  let text = text.trim();
  if text.is_empty() {
    return Vec::new();
  }
  let paras: Vec<&str> = blank_line_re()
    .split(text)
    .filter(|p| !p.trim().is_empty())
    .collect();
  let mut chunks: Vec<String> = Vec::new();
  let mut current: Vec<String> = Vec::new();
  let mut current_len = 0usize;
  for p_raw in paras {
    let para = p_raw.trim();
    if para.is_empty() {
      continue;
    }
    let para_len = para.chars().count();
    if para_len > max_chunk_chars {
      if !current.is_empty() {
        chunks.push(current.join("\n\n"));
        current.clear();
        current_len = 0;
      }
      chunks.extend(split_oversized_para(para, max_chunk_chars));
    } else if !current.is_empty() && current_len + 2 + para_len > max_chunk_chars {
      chunks.push(current.join("\n\n"));
      current = vec![para.to_string()];
      current_len = para_len;
    } else {
      current_len += if current_len > 0 { 2 } else { 0 } + para_len;
      current.push(para.to_string());
    }
  }
  if !current.is_empty() {
    chunks.push(current.join("\n\n"));
  }
  chunks
    .into_iter()
    .map(|c| c.trim().to_string())
    .filter(|c| !c.is_empty())
    .collect()
}

pub fn parse_batches_ledger(entries: &[String]) -> Option<Vec<(usize, usize)>> {
  if entries.is_empty() {
    return None;
  }
  let re = Regex::new(r"^(\d+)-(\d+)$").unwrap();
  let mut ranges: Vec<(usize, usize)> = Vec::new();
  for entry in entries {
    let s = entry.trim();
    let caps = re.captures(s)?;
    let start: usize = caps.get(1)?.as_str().parse().ok()?;
    let end: usize = caps.get(2)?.as_str().parse().ok()?;
    if start < 1 || end < start {
      return None;
    }
    if ranges.is_empty() && start != 1 {
      return None;
    }
    if let Some(&(_, prev_end)) = ranges.last() {
      if start != prev_end + 1 {
        return None;
      }
    }
    ranges.push((start, end));
  }
  Some(ranges)
}

pub fn split_detail_batch(
  processed_batch: &str,
  expected: &[usize],
) -> Result<Vec<(usize, String)>, String> {
  let re = detail_split_marker_re();
  let mut markers: Vec<(usize, usize, usize)> = Vec::new(); // (start, end, num)
  for caps in re.captures_iter(processed_batch) {
    let m = caps.get(0).unwrap();
    let num: usize = caps
      .get(1)
      .unwrap()
      .as_str()
      .parse()
      .map_err(|e| format!("Invalid marker index: {}", e))?;
    markers.push((m.start(), m.end(), num));
  }
  let leading_empty = if let Some(&(first_s, _, _)) = markers.first() {
    processed_batch[..first_s].trim().is_empty()
  } else {
    processed_batch.trim().is_empty()
  };
  let mut expected_sorted = expected.to_vec();
  expected_sorted.sort_unstable();
  if leading_empty && markers.len() == expected.len() {
    let mut outputs: BTreeMap<usize, String> = BTreeMap::new();
    for (idx, &(_, end_pos, num)) in markers.iter().enumerate() {
      let text_end = if idx + 1 < markers.len() {
        markers[idx + 1].0
      } else {
        processed_batch.len()
      };
      outputs.insert(num, processed_batch[end_pos..text_end].trim().to_string());
    }
    let found_keys: Vec<usize> = outputs.keys().copied().collect();
    if found_keys == expected_sorted {
      return Ok(outputs.into_iter().collect());
    }
  }
  let found_markers: Vec<usize> = markers.iter().map(|m| m.2).collect();
  Err(format!(
    "Marker mismatch (expected details {:?}, found markers {:?}, output chars {})",
    expected,
    found_markers,
    processed_batch.chars().count()
  ))
}

pub fn scrub_response(val: &serde_json::Value) -> Option<serde_json::Value> {
  match val {
    serde_json::Value::Null => None,
    serde_json::Value::Object(map) => {
      let mut out = serde_json::Map::new();
      for (k, v) in map {
        if k == "text" || k == "thought_signature" {
          continue;
        }
        if let Some(sv) = scrub_response(v) {
          out.insert(k.clone(), sv);
        }
      }
      if out.is_empty() { None } else { Some(serde_json::Value::Object(out)) }
    }
    serde_json::Value::Array(arr) => {
      let items: Vec<serde_json::Value> = arr.iter().filter_map(scrub_response).collect();
      if items.is_empty() { None } else { Some(serde_json::Value::Array(items)) }
    }
    other => Some(other.clone()),
  }
}

fn dump_md_file_atomic(
  file_path: &std::path::Path,
  frontmatter_type: Option<md_curation::file::FrontmatterType>,
  metadata: &md_curation::file::Metadata,
  content: &str,
) -> Result<(), String> {
  let tmp = std::path::PathBuf::from(format!("{}.tmp", file_path.display()));
  let mut tmp_mf = md_curation::file::MdFile::new(tmp.to_string_lossy().into_owned(), frontmatter_type);
  tmp_mf
    .dump_to_file(metadata, content, false, true)
    .map_err(|e| e.to_string())?;
  std::fs::rename(&tmp, file_path).map_err(|e| e.to_string())
}

pub fn process_text_chunks(
  file_in: &std::path::Path,
  prompt: &str,
  max_chunk_chars: usize,
  model_id: Option<&str>,
  dry_run: bool,
  backend: &dyn super::backend::LlmBackend,
) -> Result<String, super::backend::LlmError> {
  let mut mf = md_curation::file::MdFile::new(file_in.to_string_lossy().into_owned(), None);
  let (metadata, content) = mf.read().map_err(|e| super::backend::LlmError::new(e.to_string()))?;

  let (done_prefix, done_count, chunks, total_chunks) = match split_resume_body(&content) {
    None => {
      let ch = split_text_into_chunks(&content, max_chunk_chars);
      let n = ch.len();
      (String::new(), 0usize, ch, n)
    }
    Some((dp, todo, dc, marked_tot)) => {
      let ch = split_text_into_chunks(&todo, max_chunk_chars);
      if ch.is_empty() {
        if !dry_run {
          dump_md_file_atomic(file_in, mf.frontmatter_type, &metadata, &dp)?;
        }
        return Ok(dp);
      }
      let tot = marked_tot.unwrap_or(dc + ch.len()).max(dc + ch.len());
      (dp, dc, ch, tot)
    }
  };
  if chunks.is_empty() {
    return Ok(String::new());
  }

  let mut chat = backend.new_chat(prompt, model_id)?;
  let tag = provider_tag(backend.provider_tag(), model_id.unwrap_or(backend.model()));
  let fence_re = Regex::new(r"```.*").unwrap();
  let mut processed_new: Vec<String> = Vec::new();

  let build_done = |processed: &[String]| -> String {
    if let Ok((_, disk_c)) = md_curation::file::MdFile::new(file_in.to_string_lossy().into_owned(), None).read() {
      if let Some((disk_done, _, _, _)) = split_resume_body(&disk_c) {
        if disk_done.is_empty() {
          return processed.last().cloned().unwrap_or_default();
        }
        return format!("{disk_done}\n\n{}", processed.last().cloned().unwrap_or_default());
      }
    }
    let mut parts = Vec::new();
    if !done_prefix.is_empty() {
      parts.push(done_prefix.clone());
    }
    parts.extend(processed.iter().cloned());
    parts.join("\n\n")
  };

  for (idx, chunk_text) in chunks.iter().enumerate() {
    let chunk_prompt = format!(
      "Process text chunk {} of {total_chunks} according to the system instructions:\n\n{chunk_text}",
      done_count + idx + 1
    );
    let mut text = String::new();
    let mut empty_delay = 5u64;
    for empty_attempt in 0..3 {
      let raw = chat.send_text(&chunk_prompt)?;
      text = fence_re.replace_all(&raw, "").into_owned();
      if !text.trim().is_empty() {
        break;
      }
      if empty_attempt < 2 {
        std::thread::sleep(std::time::Duration::from_secs(empty_delay));
        empty_delay = (empty_delay * 2).min(60);
      }
    }
    if text.trim().is_empty() {
      return Err(super::backend::LlmError::new(format!(
        "Empty response for chunk {}/{total_chunks}",
        done_count + idx + 1
      )));
    }
    processed_new.push(text);
    if idx + 1 < chunks.len() && !dry_run {
      let marker = format!("<!-- {tag}-TEXT-CONTINUE done={} total={total_chunks} -->", done_count + idx + 1);
      let combined = format!(
        "{}\n\n{marker}\n\n{}",
        build_done(&processed_new),
        chunks[idx + 1..].join("\n\n")
      );
      dump_md_file_atomic(file_in, mf.frontmatter_type, &metadata, &combined)?;
    }
  }

  let combined_text = if !dry_run {
    let out = build_done(&processed_new);
    dump_md_file_atomic(file_in, mf.frontmatter_type, &metadata, &out)?;
    out
  } else {
    let mut parts = Vec::new();
    if !done_prefix.is_empty() {
      parts.push(done_prefix);
    }
    parts.extend(processed_new);
    parts.join("\n\n")
  };
  Ok(combined_text)
}

pub fn process_file(
  file_in: &std::path::Path,
  prompt: &str,
  dest_path: &std::path::Path,
  model_id: Option<&str>,
  backend: &dyn super::backend::LlmBackend,
) -> Result<String, super::backend::LlmError> {
  let uploaded = backend.upload_file(file_in)?;
  let (text, raw_meta) = backend.generate_content(
    &[uploaded, super::backend::LlmPart::Text(prompt.to_string())],
    model_id,
  )?;
  let scrubbed = scrub_response(&serde_json::Value::Object(raw_meta.into_iter().collect()))
    .unwrap_or(serde_json::json!({}));
  let meta_json = serde_json::to_string_pretty(&scrubbed).unwrap_or_else(|_| "{}".into());
  let mut md_meta = md_curation::file::Metadata::new();
  md_meta.insert(
    "title".into(),
    serde_json::Value::String(
      file_in
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .to_string(),
    ),
  );
  super::dump_to_md(dest_path, prompt, &meta_json, &text, Some(md_meta))
    .map_err(super::backend::LlmError::new)?;
  Ok(text)
}

pub fn process_pdf_chunks(
  file_in: &std::path::Path,
  prompt: &str,
  dest_path: &std::path::Path,
  pages_per_chunk: usize,
  model_id: Option<&str>,
  overwrite: bool,
  backend: &dyn super::backend::LlmBackend,
) -> Result<(), super::backend::LlmError> {
  let doc = lopdf::Document::load(file_in)
    .map_err(|e| super::backend::LlmError::new(format!("Failed loading PDF {}: {e}", file_in.display())))?;
  let pages = doc.get_pages();
  let total_pages = pages.len();
  let mut all_text_parts: Vec<String> = Vec::new();
  let mut full_meta: Vec<serde_json::Value> = Vec::new();

  let mut metadata = md_curation::file::Metadata::new();
  metadata.insert("title".into(), serde_json::Value::String("UNK".into()));
  metadata.insert("continue_page".into(), serde_json::Value::from(1));
  if !overwrite && dest_path.exists() {
    let mut mf = md_curation::file::MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    if let Ok((m, c)) = mf.read() {
      metadata = m;
      all_text_parts.push(c);
    }
  }
  let start_page = metadata
    .get("continue_page")
    .and_then(|v| v.as_u64())
    .unwrap_or(1)
    .max(1) as usize;
  let mut chat = backend.new_chat(prompt, model_id)?;
  let combined_prompt = format!("PROMPT 0:  \n{prompt}\n");
  let fence_re = Regex::new(r"```.*").unwrap();
  let step = pages_per_chunk.max(1);

  for i in ((start_page - 1)..total_pages).step_by(step) {
    let end_page = (i + step).min(total_pages);
    let tmp = tempfile::NamedTempFile::new().map_err(|e| super::backend::LlmError::new(e.to_string()))?;
    let tmp_pdf = tmp.path().with_extension("pdf");
    let mut chunk_doc = doc.clone();
    let del_pages: Vec<u32> = (1..=total_pages as u32)
      .filter(|&p| (p as usize) < i + 1 || (p as usize) > end_page)
      .collect();
    chunk_doc.delete_pages(&del_pages);
    chunk_doc.prune_objects();
    chunk_doc
      .save(&tmp_pdf)
      .map_err(|e| super::backend::LlmError::new(e.to_string()))?;

    let uploaded = backend.upload_file(&tmp_pdf)?;
    let _ = std::fs::remove_file(&tmp_pdf);
    let chunk_prompt = format!(
      "Convert pages {} to {end_page} into Markdown according to the system instructions.",
      i + 1
    );
    let text = chat.send_parts(&[uploaded, super::backend::LlmPart::Text(chunk_prompt)])?;
    let last_m = serde_json::Value::Object(chat.last_metadata().into_iter().collect());
    if let Some(sc) = scrub_response(&last_m) {
      full_meta.push(serde_json::json!({ format!("pages_{}_to_{end_page}", i + 1): sc }));
    }
    if !text.is_empty() {
      all_text_parts.push(fence_re.replace_all(&text, "").into_owned());
      metadata.insert("continue_page".into(), serde_json::Value::from(end_page + 1));
    }
  }
  metadata.remove("continue_page");
  let meta_str = serde_json::to_string_pretty(&full_meta).unwrap_or_else(|_| "[]".into());
  let body = all_text_parts.join("\n\n");
  super::dump_to_md(dest_path, &combined_prompt, &meta_str, &body, Some(metadata))
    .map_err(super::backend::LlmError::new)
}

#[allow(clippy::too_many_arguments)]
pub fn process_details(
  file_in: &std::path::Path,
  prompt: &str,
  detail_pattern: Option<&str>,
  max_chunk_chars: usize,
  model_id: Option<&str>,
  dry_run: bool,
  fallback_per_detail: bool,
  per_detail: bool,
  backend: &dyn super::backend::LlmBackend,
) -> Result<String, super::backend::LlmError> {
  use md_curation::content_processor::details::{common as details_common, transformer as details_tx};
  let mut mf = md_curation::file::MdFile::new(file_in.to_string_lossy().into_owned(), None);
  let (mut metadata, mut content) = mf.read().map_err(|e| super::backend::LlmError::new(e.to_string()))?;
  let batch_line_re = Regex::new(r"(?m)^@@[^\s>]+?-BATCH\s+\d+/\d+\s+details\s+\d+-\d+\s+(?:PENDING|IN PROGRESS|DONE)@@\s*$").unwrap();
  content = Regex::new(r"\n{3,}").unwrap().replace_all(&batch_line_re.replace_all(&content, ""), "\n\n").into_owned();

  let blocks = details_common::parse_details(&content, detail_pattern, false, false, false, true)
    .map_err(|e| super::backend::LlmError::new(e.to_string()))?;
  let matched: Vec<details_common::DetailBlock> = blocks.into_iter().filter(|b| !b.body.trim().is_empty()).collect();
  if matched.is_empty() {
    return Ok(content);
  }
  let total = matched.len();
  let tag = provider_tag(backend.provider_tag(), model_id.unwrap_or(backend.model()));
  let fence_re = Regex::new(r"```.*").unwrap();

  let mut batches: Vec<Vec<(usize, &details_common::DetailBlock)>> = Vec::new();
  if per_detail {
    for (i, b) in matched.iter().enumerate() {
      batches.push(vec![(i + 1, b)]);
    }
  } else {
    let mut cur = Vec::new();
    let mut cur_len = 0usize;
    for (i, b) in matched.iter().enumerate() {
      let blen = b.body.chars().count() + 60;
      if !cur.is_empty() && cur_len + blen > max_chunk_chars {
        batches.push(cur);
        cur = Vec::new();
        cur_len = 0;
      }
      cur.push((i + 1, b));
      cur_len += blen;
    }
    if !cur.is_empty() {
      batches.push(cur);
    }
  }

  let mut replacements: BTreeMap<usize, String> = BTreeMap::new();
  for batch in &batches {
    if per_detail || batch.len() == 1 {
      for &(idx, blk) in batch {
        let mut chat = backend.new_chat(prompt, model_id)?;
        let msg = format!("Process text chunk 1 of 1 according to the system instructions:\n\n{}", blk.body.trim());
        let reply = fence_re.replace_all(&chat.send_text(&msg)?, "").trim().to_string();
        replacements.insert(idx, reply);
      }
    } else {
      let expected: Vec<usize> = batch.iter().map(|(i, _)| *i).collect();
      let mut msg_parts = vec![format!(
        "Process each of the {} sections below according to the system instructions. \
        Preserve EVERY `<!-- {tag}-DETAIL-SPLIT NNNN -->` marker line verbatim before its corresponding output.\n",
        batch.len()
      )];
      for &(idx, blk) in batch {
        msg_parts.push(format!("<!-- {tag}-DETAIL-SPLIT {idx:04} -->\n{}", blk.body.trim()));
      }
      let mut chat = backend.new_chat(prompt, model_id)?;
      let raw = fence_re.replace_all(&chat.send_text(&msg_parts.join("\n\n"))?, "").into_owned();
      match split_detail_batch(&raw, &expected) {
        Ok(pairs) => {
          for (idx, body) in pairs {
            replacements.insert(idx, body);
          }
        }
        Err(e) if fallback_per_detail => {
          let _ = e;
          for &(idx, blk) in batch {
            let mut chat2 = backend.new_chat(prompt, model_id)?;
            let msg = format!("Process text chunk 1 of 1 according to the system instructions:\n\n{}", blk.body.trim());
            let reply = fence_re.replace_all(&chat2.send_text(&msg)?, "").trim().to_string();
            replacements.insert(idx, reply);
          }
        }
        Err(e) => return Err(super::backend::LlmError::new(e)),
      }
    }
  }

  let idx_counter = std::cell::Cell::new(0usize);
  let new_content = details_common::replace_detail_blocks(
    &content,
    &|blk: &details_common::DetailBlock| {
      if blk.body.trim().is_empty() {
        return blk.raw.clone();
      }
      let next_idx = idx_counter.get() + 1;
      idx_counter.set(next_idx);
      if let Some(new_body) = replacements.get(&next_idx) {
        let mut d = details_tx::detail_from_block(blk).unwrap_or_else(|| {
          md_curation::content_processor::details::model::Detail::new(Some(blk.title.clone()), new_body.clone())
        });
        d.content = new_body.clone();
        return d.to_md_html(Some(&blk.attrs)).unwrap_or_else(|_| blk.raw.clone());
      }
      blk.raw.clone()
    },
    detail_pattern,
    false,
    false,
    true,
  )
  .map_err(|e| super::backend::LlmError::new(e.to_string()))?;

  for k in [
    "llm_details_pattern", "llm_details_total", "llm_batches_done", "llm_details_done",
    "gemini_details_pattern", "gemini_details_total", "gemini_batches_done", "gemini_details_done",
  ] {
    metadata.remove(k);
  }
  let _ = total;
  if !dry_run {
    dump_md_file_atomic(file_in, mf.frontmatter_type, &metadata, &new_content)?;
  }
  Ok(new_content)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_split_text_and_detail_batch() {
    let chunks = split_text_into_chunks("one\n\ntwo\n\nthree", 8);
    assert_eq!(chunks, vec!["one\n\ntwo", "three"]);
    let batch = "<!-- Llm-DETAIL-SPLIT 0001 -->\nalpha\n<!-- Llm-DETAIL-SPLIT 0002 -->\nbeta";
    let res = split_detail_batch(batch, &[1, 2]).unwrap();
    assert_eq!(res, vec![(1, "alpha".to_string()), (2, "beta".to_string())]);
  }
}
