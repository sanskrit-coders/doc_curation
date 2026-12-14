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
