use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

fn re_ordinal_space() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\s+").unwrap())
}

/// Fold geometrically overprinted ASCII/spacing diacritics into Unicode IAST.
/// Input: list of (char, (x0,y0,x1,y1)) in visual reading coordinates on a single line.
/// Returns the folded string.
pub fn fold_overprinted_latin_diacritics_chars(
  chars: &[(String, (f64, f64, f64, f64))],
  x_pad_left: f64,
  x_pad_right: f64,
  macron_max_dy: f64,
  underdot_min_dy: f64,
) -> String {
  if chars.is_empty() { return String::new(); }
  let mut ordered: Vec<(String, (f64, f64, f64, f64))> = chars.to_vec();
  ordered.sort_by(|a, b| {
    let ax = (a.1.0 * 100.0).round() as i64;
    let bx = (b.1.0 * 100.0).round() as i64;
    let ap = if a.0 == "-" || a.0 == "." || a.0 == "´" || a.0 == "˙" { 1 } else { 0 };
    let bp = if b.0 == "-" || b.0 == "." || b.0 == "´" || b.0 == "˙" { 1 } else { 0 };
    ax.cmp(&bx).then(ap.cmp(&bp))
  });

  let macron_map = |c: &str| -> Option<&'static str> {
    match c {
      "a" => Some("ā"), "A" => Some("Ā"), "i" => Some("ī"), "I" => Some("Ī"), "ı" => Some("ī"),
      "u" => Some("ū"), "U" => Some("Ū"), "e" => Some("ē"), "E" => Some("Ē"), "o" => Some("ō"), "O" => Some("Ō"),
      "r" => Some("ṝ"), "R" => Some("Ṝ"), "l" => Some("ḹ"), "L" => Some("Ḹ"),
      _ => None,
    }
  };
  let underdot_map = |c: &str| -> Option<&'static str> {
    match c {
      "t" => Some("ṭ"), "T" => Some("Ṭ"), "d" => Some("ḍ"), "D" => Some("Ḍ"),
      "n" => Some("ṇ"), "N" => Some("Ṇ"), "s" => Some("ṣ"), "S" => Some("Ṣ"),
      "r" => Some("ṛ"), "R" => Some("Ṛ"), "l" => Some("ḷ"), "L" => Some("Ḷ"),
      "m" => Some("ṃ"), "M" => Some("Ṃ"), "h" => Some("ḥ"), "H" => Some("Ḥ"),
      _ => None,
    }
  };
  let overdot_map = |c: &str| -> Option<&'static str> {
    match c { "n" => Some("ṅ"), "N" => Some("Ṅ"), "m" => Some("ṁ"), "M" => Some("Ṁ"), _ => None }
  };
  let acute_map = |c: &str| -> Option<&'static str> {
    match c { "s" => Some("ś"), "S" => Some("Ś"), "c" => Some("ć"), "C" => Some("Ć"), "z" => Some("ź"), "Z" => Some("Ź"), _ => None }
  };

  let mut out: Vec<(String, (f64, f64, f64, f64))> = Vec::new();
  for (ch, bbox) in ordered.into_iter() {
    if (ch == "-" || ch == "." || ch == "´" || ch == "˙") && !out.is_empty() {
      let (x0, y0, x1, _y1) = bbox;
      let xm = 0.5 * (x0 + x1);
      let mut matched = false;
      let mut back = out.len() as isize - 1;
      let min_back = (out.len() as isize - 2).max(0);
      while back >= min_back {
        let bi = back as usize;
        let prev_ch = out[bi].0.clone();
        let (px0, py0, px1, _) = out[bi].1;
        if prev_ch == " " { back -= 1; continue; }
        let dy = y0 - py0;
        let x_ov = (px0 - x_pad_left <= xm) && (xm <= px1 + x_pad_right);
        if ch == "-" && x_ov && dy <= macron_max_dy {
          if let Some(rep) = macron_map(&prev_ch) { out[bi].0 = rep.to_string(); matched = true; break; }
        }
        if (ch == "." || ch == "˙") && x_ov && dy >= underdot_min_dy {
          if let Some(rep) = underdot_map(&prev_ch) { out[bi].0 = rep.to_string(); matched = true; break; }
        }
        if ch == "˙" && x_ov && dy < underdot_min_dy {
          if let Some(rep) = overdot_map(&prev_ch) { out[bi].0 = rep.to_string(); matched = true; break; }
        }
        if ch == "´" && (x_ov || (x0 - px1).abs() < 2.0) {
          if let Some(rep) = acute_map(&prev_ch) { out[bi].0 = rep.to_string(); matched = true; break; }
        }
        back -= 1;
      }
      if matched { continue; }
    }
    out.push((ch, bbox));
  }
  out.into_iter().map(|(c, _)| c).collect()
}

pub fn normalize_cup_oup_diacritics(text: &str) -> String {
  if text.is_empty() { return String::new(); }
  // PUA digits/small caps
  let mut s = String::with_capacity(text.len());
  for ch in text.chars() {
    let o = ch as u32;
    if (0xF730..=0xF739).contains(&o) {
      s.push(char::from_u32(('0' as u32) + (o - 0xF730)).unwrap());
    } else if (0xF761..=0xF77A).contains(&o) {
      s.push(char::from_u32(('a' as u32) + (o - 0xF761)).unwrap());
    } else {
      s.push(ch);
    }
  }
  // ı/aeiou + macron (¯ or ˉ) -> precomposed; keep simple NFC-like mapping for common cases
  let macron_re = FRegex::new(r"([ıaeiouAEIOU])[¯ˉ](\s*)(?=[a-zA-Z\u{0100}-\u{024F}\u{1E00}-\u{1EFF}]|$|\W)").unwrap();
  s = macron_re.replace_all(&s, |caps: &fancy_regex::Captures| {
    let base = caps.get(1).unwrap().as_str();
    let base = if base == "ı" { "i" } else { base };
    let mapped = match base {
      "a" => "ā", "A" => "Ā", "i" => "ī", "I" => "Ī", "u" => "ū", "U" => "Ū", "e" => "ē", "E" => "Ē", "o" => "ō", "O" => "Ō",
      _ => base,
    };
    mapped.to_string()
  }).to_string();
  // acute spacing collapse
  let acute_re = FRegex::new(r"([sScCnNzZrRlLaeiouAEIOU])´(?:\s+(?=[a-zA-Z\u{0100}-\u{024F}\u{1E00}-\u{1EFF}]))?").unwrap();
  s = acute_re.replace_all(&s, |caps: &fancy_regex::Captures| {
    let base = caps.get(1).unwrap().as_str();
    let mapped = match base {
      "s" => "ś", "S" => "Ś", "c" => "ć", "C" => "Ć", "z" => "ź", "Z" => "Ź",
      "a" => "á", "A" => "Á", "e" => "é", "E" => "É", "i" => "í", "I" => "Í", "o" => "ó", "O" => "Ó", "u" => "ú", "U" => "Ú",
      "r" => "ŕ", "R" => "Ŕ", "l" => "ĺ", "L" => "Ĺ", "n" => "ń", "N" => "Ń",
      _ => base,
    };
    mapped.to_string()
  }).to_string();
  s
}

pub fn decode_south_asia_roman(text: &str) -> String {
  if text.is_empty() { return String::new(); }
  let mut out = String::with_capacity(text.len());
  for ch in text.chars() {
    let repl = match ch {
      '\u{0001}' => "ḍ",
      '\u{0002}' => "ṅ",
      '~' => "ṇ",
      '¨' => "ū",
      'ª' => "ḥ",
      '¬' => "ḷ",
      '®' => "ṛ",
      '¸' => "Ṛ",
      'Å' => "Ā",
      'å' => "ā",
      'Ç' => "Ś",
      'ç' => "ś",
      '‚' => "ṣ",
      '†' => "ṭ",
      '\u{F0DA}' => "ī",
      '\u{F0FD}' => "Ṭ",
      'μ' => "ṃ",
      _ => { out.push(ch); continue; }
    };
    out.push_str(repl);
  }
  out
}

#[derive(Clone, Debug)]
pub struct SpanData {
  pub font: String,
  pub size: f64,
  pub flags: i64,
  pub text: String,
  pub bbox: (f64, f64, f64, f64),
}
#[derive(Clone, Debug)]
pub struct LineData {
  pub text: String,
  pub bbox: (f64, f64, f64, f64),
  pub spans: Vec<SpanData>,
}

pub fn merge_same_y_lines_data(lines: &[LineData], y_tolerance: f64) -> Vec<LineData> {
  if lines.is_empty() { return Vec::new(); }
  let mut rows: Vec<Vec<LineData>> = Vec::new();
  for ln in lines {
    if ln.text.trim().is_empty() { continue; }
    let y_mid = 0.5 * (ln.bbox.1 + ln.bbox.3);
    let mut placed = false;
    for row in rows.iter_mut() {
      let ref_y = 0.5 * (row[0].bbox.1 + row[0].bbox.3);
      if (y_mid - ref_y).abs() <= y_tolerance {
        row.push(ln.clone());
        placed = true;
        break;
      }
    }
    if !placed { rows.push(vec![ln.clone()]); }
  }
  rows.sort_by(|a, b| {
    let ay = a.iter().map(|x| x.bbox.1).fold(f64::INFINITY, f64::min);
    let by = b.iter().map(|x| x.bbox.1).fold(f64::INFINITY, f64::min);
    ay.partial_cmp(&by).unwrap_or(std::cmp::Ordering::Equal)
  });
  let mut merged: Vec<LineData> = Vec::new();
  for mut row in rows {
    row.sort_by(|a, b| a.bbox.0.partial_cmp(&b.bbox.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut spans: Vec<SpanData> = Vec::new();
    let mut parts: Vec<String> = Vec::new();
    for idx in 0..row.len() {
      if idx > 0 {
        let gap = row[idx].bbox.0 - row[idx - 1].bbox.2;
        let prev_ends_space = parts.last().map(|s| s.ends_with(' ')).unwrap_or(false);
        let cur_starts_space = row[idx].text.starts_with(' ');
        if gap > 1.0 && !prev_ends_space && !cur_starts_space {
          parts.push(" ".to_string());
        }
      }
      parts.push(row[idx].text.clone());
      spans.extend(row[idx].spans.clone());
    }
    let bbox = (
      row.iter().map(|x| x.bbox.0).fold(f64::INFINITY, f64::min),
      row.iter().map(|x| x.bbox.1).fold(f64::INFINITY, f64::min),
      row.iter().map(|x| x.bbox.2).fold(f64::NEG_INFINITY, f64::max),
      row.iter().map(|x| x.bbox.3).fold(f64::NEG_INFINITY, f64::max),
    );
    merged.push(LineData { text: parts.concat(), bbox, spans });
  }
  merged
}

pub fn dedupe_overlapping_spans_data(lines: &[LineData], coord_bucket: f64) -> Vec<LineData> {
  use std::collections::HashSet;
  let mut seen: HashSet<(i64, i64, String)> = HashSet::new();
  let mut out: Vec<LineData> = Vec::new();
  for ln in lines {
    let mut kept: Vec<SpanData> = Vec::new();
    for sp in &ln.spans {
      let stripped = sp.text.trim().to_string();
      if !stripped.is_empty() {
        let key = (((sp.bbox.0 / coord_bucket).round() as i64), ((sp.bbox.1 / coord_bucket).round() as i64), stripped.clone());
        if seen.contains(&key) { continue; }
        seen.insert(key);
      }
      kept.push(sp.clone());
    }
    if kept.is_empty() { continue; }
    let mut parts: Vec<String> = Vec::new();
    for idx in 0..kept.len() {
      if idx > 0 {
        let gap = kept[idx].bbox.0 - kept[idx - 1].bbox.2;
        let prev_ends_space = parts.last().map(|s| s.ends_with(' ')).unwrap_or(false);
        let cur_starts_space = kept[idx].text.starts_with(' ');
        if gap > 2.5 && !prev_ends_space && !cur_starts_space { parts.push(" ".to_string()); }
      }
      parts.push(kept[idx].text.clone());
    }
    let bbox = (
      kept.iter().map(|s| s.bbox.0).fold(f64::INFINITY, f64::min),
      kept.iter().map(|s| s.bbox.1).fold(f64::INFINITY, f64::min),
      kept.iter().map(|s| s.bbox.2).fold(f64::NEG_INFINITY, f64::max),
      kept.iter().map(|s| s.bbox.3).fold(f64::NEG_INFINITY, f64::max),
    );
    out.push(LineData { text: parts.concat(), bbox, spans: kept });
  }
  out
}

pub fn merge_orphan_superscript_lines_data(
  lines: &[LineData],
  max_sup_size: f64,
  min_body_size: f64,
  max_y_gap: f64,
) -> Vec<LineData> {
  let mut out: Vec<LineData> = Vec::new();
  let mut i: usize = 0;
  let n = lines.len();
  while i < n {
    let ln = &lines[i];
    let txt = ln.text.trim().to_string();
    let is_digit = !txt.is_empty() && txt.chars().all(|c| c.is_ascii_digit()) && txt.chars().count() <= 2;
    if i + 1 < n && ln.spans.len() == 1 && ln.spans[0].size <= max_sup_size && is_digit {
      let nxt = &lines[i + 1];
      let y_gap = nxt.bbox.1 - ln.bbox.1;
      let nxt_max_size = nxt.spans.iter().map(|s| s.size).fold(0.0f64, f64::max);
      if y_gap >= 0.0 && y_gap <= max_y_gap && nxt_max_size >= min_body_size {
        let mut merged_spans = nxt.spans.clone();
        merged_spans.push(ln.spans[0].clone());
        merged_spans.sort_by(|a, b| a.bbox.0.partial_cmp(&b.bbox.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut parts: Vec<String> = Vec::new();
        for idx in 0..merged_spans.len() {
          if idx > 0 {
            let gap = merged_spans[idx].bbox.0 - merged_spans[idx - 1].bbox.2;
            let prev_ends_space = parts.last().map(|s| s.ends_with(' ')).unwrap_or(false);
            let cur_starts_space = merged_spans[idx].text.starts_with(' ');
            if gap > 2.5 && !prev_ends_space && !cur_starts_space { parts.push(" ".to_string()); }
          }
          parts.push(merged_spans[idx].text.clone());
        }
        let bbox = (
          merged_spans.iter().map(|s| s.bbox.0).fold(f64::INFINITY, f64::min),
          merged_spans.iter().map(|s| s.bbox.1).fold(f64::INFINITY, f64::min),
          merged_spans.iter().map(|s| s.bbox.2).fold(f64::NEG_INFINITY, f64::max),
          merged_spans.iter().map(|s| s.bbox.3).fold(f64::NEG_INFINITY, f64::max),
        );
        out.push(LineData { text: parts.concat(), bbox, spans: merged_spans });
        i += 2;
        continue;
      }
    }
    out.push(ln.clone());
    i += 1;
  }
  out
}

pub fn unwrap_two_up_lines_data(lines: &[LineData], split_x: f64) -> (Vec<LineData>, Vec<LineData>) {
  let mut left_lines: Vec<LineData> = Vec::new();
  let mut right_lines: Vec<LineData> = Vec::new();
  for ln in lines {
    if ln.spans.is_empty() {
      let mid_x = 0.5 * (ln.bbox.0 + ln.bbox.2);
      if mid_x < split_x {
        left_lines.push(ln.clone());
      } else {
        let b = ln.bbox;
        right_lines.push(LineData { text: ln.text.clone(), bbox: (b.0 - split_x, b.1, b.2 - split_x, b.3), spans: vec![] });
      }
      continue;
    }
    let mut left_spans: Vec<SpanData> = Vec::new();
    let mut right_spans: Vec<SpanData> = Vec::new();
    for sp in &ln.spans {
      let mid_x = 0.5 * (sp.bbox.0 + sp.bbox.2);
      if mid_x < split_x {
        left_spans.push(sp.clone());
      } else {
        let mut shifted = sp.clone();
        shifted.bbox = (sp.bbox.0 - split_x, sp.bbox.1, sp.bbox.2 - split_x, sp.bbox.3);
        right_spans.push(shifted);
      }
    }
    if !left_spans.is_empty() {
      let bbox = (
        left_spans.iter().map(|s| s.bbox.0).fold(f64::INFINITY, f64::min),
        left_spans.iter().map(|s| s.bbox.1).fold(f64::INFINITY, f64::min),
        left_spans.iter().map(|s| s.bbox.2).fold(f64::NEG_INFINITY, f64::max),
        left_spans.iter().map(|s| s.bbox.3).fold(f64::NEG_INFINITY, f64::max),
      );
      left_lines.push(LineData { text: left_spans.iter().map(|s| s.text.clone()).collect(), bbox, spans: left_spans });
    }
    if !right_spans.is_empty() {
      let bbox = (
        right_spans.iter().map(|s| s.bbox.0).fold(f64::INFINITY, f64::min),
        right_spans.iter().map(|s| s.bbox.1).fold(f64::INFINITY, f64::min),
        right_spans.iter().map(|s| s.bbox.2).fold(f64::NEG_INFINITY, f64::max),
        right_spans.iter().map(|s| s.bbox.3).fold(f64::NEG_INFINITY, f64::max),
      );
      right_lines.push(LineData { text: right_spans.iter().map(|s| s.text.clone()).collect(), bbox, spans: right_spans });
    }
  }
  (left_lines, right_lines)
}

fn is_drop_cap_candidate_text(trimmed: &str) -> bool {
  let chars: Vec<char> = trimmed.chars().collect();
  if chars.is_empty() || chars.len() > 2 {
    return false;
  }
  if chars.iter().any(|c| c.is_ascii_digit()) {
    return false;
  }
  let alpha_count = chars.iter().filter(|c| c.is_alphabetic()).count();
  if alpha_count != 1 {
    return false;
  }
  if chars.len() == 2 {
    let first = chars[0];
    let second = chars[1];
    return matches!(first, '“' | '‘' | '"' | '\'') && second.is_alphabetic();
  }
  true
}

fn line_max_size(spans: &[SpanData], bbox: (f64, f64, f64, f64)) -> f64 {
  let sp_max = spans.iter().map(|s| s.size).fold(0.0f64, f64::max);
  if sp_max > 0.0 {
    sp_max
  } else {
    (bbox.3 - bbox.1).abs()
  }
}

/// Stitch split decorative drop-caps (e.g. `"T"` + `"he king"` -> `"The king"`)
/// in top-down `(x0, y0, x1, y1)` bbox-ordered `LineData`.
/// Handles both same-line and multi-line drop-cap baselines by picking the topmost
/// horizontally adjacent paragraph line overlapping the drop-cap vertically.
pub fn stitch_drop_caps_data(
  lines: &[LineData],
  min_size_ratio: f64,
  max_x_gap: f64,
) -> Vec<LineData> {
  if lines.len() < 2 {
    return lines.to_vec();
  }
  let mut out = lines.to_vec();
  let mut drop_flags = vec![false; out.len()];

  for i in 0..out.len() {
    let trimmed = out[i].text.trim().to_string();
    if !is_drop_cap_candidate_text(&trimmed) {
      continue;
    }
    let drop_bbox = out[i].bbox;
    let drop_size = line_max_size(&out[i].spans, drop_bbox);
    if drop_size <= 0.0 {
      continue;
    }
    let y_lo = drop_bbox.1 - 4.0;
    let y_hi = drop_bbox.3.max(drop_bbox.1 + drop_size * 1.4) + 4.0;

    let win_start = i.saturating_sub(4);
    let win_end = (i + 5).min(out.len());
    let mut best_j: Option<(usize, f64)> = None;
    for j in win_start..win_end {
      if j == i || drop_flags[j] {
        continue;
      }
      let cand_trim = out[j].text.trim_start();
      if !cand_trim.chars().next().is_some_and(|c| c.is_alphabetic()) {
        continue;
      }
      let cb = out[j].bbox;
      let c_size = line_max_size(&out[j].spans, cb);
      if c_size > 0.0 && drop_size < c_size * min_size_ratio {
        continue;
      }
      let x_gap = cb.0 - drop_bbox.2;
      if x_gap < -4.0 || x_gap > max_x_gap {
        continue;
      }
      let overlaps_y = cb.3 >= y_lo && cb.1 <= y_hi;
      if !overlaps_y {
        continue;
      }
      if best_j.map_or(true, |(_, by)| cb.1 < by) {
        best_j = Some((j, cb.1));
      }
    }

    if let Some((j, _)) = best_j {
      let lead = out[j].text.trim_start().to_string();
      out[j].text = format!("{trimmed}{lead}");
      let mut merged_spans = out[i].spans.clone();
      merged_spans.extend(out[j].spans.clone());
      out[j].spans = merged_spans;
      out[j].bbox = (
        out[i].bbox.0.min(out[j].bbox.0),
        out[i].bbox.1.min(out[j].bbox.1),
        out[i].bbox.2.max(out[j].bbox.2),
        out[i].bbox.3.max(out[j].bbox.3),
      );
      drop_flags[i] = true;
    }
  }

  out.into_iter()
    .enumerate()
    .filter_map(|(idx, ln)| if drop_flags[idx] { None } else { Some(ln) })
    .collect()
}

/// Apply drop-cap stitching to `ExtractedLine` slices from `PdfFontExtractor`.
pub fn stitch_drop_caps_extracted_lines(
  lines: &[ExtractedLine],
  min_size_ratio: f64,
  max_x_gap: f64,
) -> Vec<ExtractedLine> {
  let ld: Vec<LineData> = lines
    .iter()
    .map(|l| LineData {
      text: l.text.clone(),
      bbox: (l.bbox[0], l.bbox[1], l.bbox[2], l.bbox[3]),
      spans: l
        .spans
        .iter()
        .map(|s| SpanData {
          font: s.font.clone(),
          size: s.size,
          flags: s.flags as i64,
          text: s.text.clone(),
          bbox: (s.bbox[0], s.bbox[1], s.bbox[2], s.bbox[3]),
        })
        .collect(),
    })
    .collect();
  stitch_drop_caps_data(&ld, min_size_ratio, max_x_gap)
    .into_iter()
    .map(|l| ExtractedLine {
      text: l.text,
      bbox: [l.bbox.0, l.bbox.1, l.bbox.2, l.bbox.3],
      spans: l
        .spans
        .into_iter()
        .map(|s| ExtractedSpan {
          font: s.font,
          size: s.size,
          flags: s.flags as i32,
          text: s.text,
          bbox: [s.bbox.0, s.bbox.1, s.bbox.2, s.bbox.3],
        })
        .collect(),
    })
    .collect()
}

/// Parse `pdftotext -bbox-layout` XHTML output into per-page `LineData`.
pub fn parse_pdftotext_bbox_layout(xml: &str) -> Vec<Vec<LineData>> {
  use quick_xml::events::Event;
  use quick_xml::Reader;

  let mut reader = Reader::from_str(xml);
  reader.config_mut().trim_text(false);
  let mut pages: Vec<Vec<LineData>> = Vec::new();
  let mut cur_page: Vec<LineData> = Vec::new();
  let mut in_page = false;
  let mut cur_line_bbox: Option<(f64, f64, f64, f64)> = None;
  let mut cur_spans: Vec<SpanData> = Vec::new();
  let mut cur_word_bbox: Option<(f64, f64, f64, f64)> = None;
  let mut cur_word_text = String::new();
  let mut buf = Vec::new();

  let parse_bbox = |e: &quick_xml::events::BytesStart| -> (f64, f64, f64, f64) {
    let mut x0 = 0.0;
    let mut y0 = 0.0;
    let mut x1 = 0.0;
    let mut y1 = 0.0;
    for a in e.attributes().flatten() {
      let k = a.key.as_ref();
      let f = a.value.as_ref().parse::<f64>().unwrap_or(0.0);
      match k {
        "xMin" => x0 = f,
        "yMin" => y0 = f,
        "xMax" => x1 = f,
        "yMax" => y1 = f,
        _ => {}
      }
    }
    (x0, y0, x1, y1)
  };

  loop {
    match reader.read_event_into(&mut buf) {
      Ok(Event::Start(e)) => match e.name().as_ref() {
        "page" => {
          in_page = true;
          cur_page.clear();
        }
        "line" if in_page => {
          cur_line_bbox = Some(parse_bbox(&e));
          cur_spans.clear();
        }
        "word" if cur_line_bbox.is_some() => {
          cur_word_bbox = Some(parse_bbox(&e));
          cur_word_text.clear();
        }
        _ => {}
      },
      Ok(Event::Text(e)) if cur_word_bbox.is_some() => {
        let decoded = html_escape::decode_html_entities(e.as_ref());
        cur_word_text.push_str(&decoded);
      }
      Ok(Event::End(e)) => match e.name().as_ref() {
        "word" => {
          if let Some(wb) = cur_word_bbox.take() {
            let txt = cur_word_text.trim().to_string();
            if !txt.is_empty() {
              cur_spans.push(SpanData {
                font: String::new(),
                size: (wb.3 - wb.1).abs(),
                flags: 0,
                text: txt,
                bbox: wb,
              });
            }
          }
          cur_word_text.clear();
        }
        "line" => {
          if let Some(lb) = cur_line_bbox.take() {
            if !cur_spans.is_empty() {
              cur_spans.sort_by(|a, b| a.bbox.0.partial_cmp(&b.bbox.0).unwrap_or(std::cmp::Ordering::Equal));
              let txt = cur_spans
                .iter()
                .map(|s| s.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
              cur_page.push(LineData {
                text: txt,
                bbox: lb,
                spans: std::mem::take(&mut cur_spans),
              });
            }
          }
        }
        "page" => {
          if in_page {
            pages.push(std::mem::take(&mut cur_page));
            in_page = false;
          }
        }
        _ => {}
      },
      Ok(Event::Eof) => break,
      Err(_) => break,
      _ => {}
    }
    buf.clear();
  }
  pages
}

/// Extract born-digital PDF text in bbox reading order (with optional drop-cap stitching).
/// Prefers pure-Rust `PdfFontExtractor`, falling back to `pdftotext -bbox-layout` if empty.
pub fn extract_pdf_text_bbox(
  pdf_path: &std::path::Path,
  start_page: usize,
  end_page: Option<usize>,
  drop_caps: bool,
  y_tolerance: f64,
) -> std::result::Result<String, String> {
  let extractor = PdfFontExtractor::new(pdf_path, &[], Some(y_tolerance));
  if let Ok(pages) = extractor.extract_pages(start_page, end_page) {
    let mut parts: Vec<String> = Vec::with_capacity(pages.len());
    for (_, lines) in pages {
      let stitched = if drop_caps {
        stitch_drop_caps_extracted_lines(&lines, 1.35, 22.0)
      } else {
        lines
      };
      let txt = stitched
        .into_iter()
        .map(|l| l.text.trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n");
      if !txt.trim().is_empty() {
        parts.push(txt);
      }
    }
    if !parts.is_empty() {
      return Ok(parts.join("\n\n"));
    }
  }

  let total = crate::pdf::get_pdf_page_count(pdf_path)?;
  let first = start_page.max(1);
  let last = end_page.unwrap_or(total).min(total);
  if first > last {
    return Ok(String::new());
  }
  let out = std::process::Command::new("pdftotext")
    .args(["-bbox-layout", "-f", &first.to_string(), "-l", &last.to_string()])
    .arg(pdf_path)
    .arg("-")
    .output()
    .map_err(|e| format!("pdftotext -bbox-layout failed: {e}"))?;
  if !out.status.success() {
    return Err(format!(
      "pdftotext -bbox-layout exit {:?}: {}",
      out.status.code(),
      String::from_utf8_lossy(&out.stderr)
    ));
  }
  let xml = String::from_utf8_lossy(&out.stdout);
  let pages = parse_pdftotext_bbox_layout(&xml);
  let mut parts: Vec<String> = Vec::new();
  for page_lines in pages {
    let merged = merge_same_y_lines_data(&page_lines, y_tolerance);
    let stitched = if drop_caps {
      stitch_drop_caps_data(&merged, 1.35, 22.0)
    } else {
      merged
    };
    let txt = stitched
      .into_iter()
      .map(|l| l.text.trim_end().to_string())
      .collect::<Vec<_>>()
      .join("\n");
    if !txt.trim().is_empty() {
      parts.push(txt);
    }
  }
  Ok(parts.join("\n\n"))
}

/// Dispatch a span's text directly through `font_converter` (or
/// `decode_south_asia_roman`) for known legacy font families.
pub fn decode_known_font_span(font_name: &str, text: &str, flags: i32) -> Option<String> {
  if text.is_empty() {
    return Some(String::new());
  }
  if font_converter::matches_font_family(font_name, &["southasiaroman"], &[]) {
    return Some(decode_south_asia_roman(text));
  }
  font_converter::decode_known_font_text(font_name, text, flags)
}

fn neo_devanagari_char(code: u32) -> Option<&'static str> {
  Some(match code {
    0x20 => " ", 0x21 => "!", 0x22 => "\"", 0x23 => "#", 0x24 => "$", 0x25 => "%", 0x26 => "&", 0x27 => "'",
    0x28 => "(", 0x29 => ")", 0x2A => "*", 0x2B => "+", 0x2C => ",", 0x2D => "-", 0x2E => ".", 0x2F => "/",
    0x30 => "०", 0x31 => "१", 0x32 => "२", 0x33 => "३", 0x34 => "४", 0x35 => "५", 0x36 => "६", 0x37 => "७", 0x38 => "८", 0x39 => "९",
    0x3A => "ः", 0x3B => ";", 0x3C => "‘", 0x3D => "=", 0x3E => "’", 0x3F => "?", 0x40 => "।",
    0x44 => "ऽ", 0x45 => "अ", 0x46 => "इ", 0x47 => "उ", 0x48 => "ऊ", 0x4A => "ऋ", 0x4B => "ऌ", 0x4C => "ए",
    0x4D => "क्", 0x4E => "क", 0x4F => "क्त", 0x50 => "ख्", 0x51 => "ख", 0x52 => "स्न्",
    0x53 => "ग्", 0x54 => "ग", 0x55 => "घ्", 0x56 => "घ", 0x57 => "ङ",
    0x58 => "च्", 0x59 => "च", 0x5A => "छ", 0x5B => "ज्", 0x5C => "ज", 0x5D => "इ", 0x5E => "झ",
    0x60 => "ञ्", 0x61 => "ञ", 0x62 => "ट", 0x63 => "ट्ट", 0x65 => "ठ", 0x67 => "ड", 0x68 => "ड्ड", 0x69 => "ड्ढ", 0x6A => "ढ",
    0x6C => "ण्", 0x6D => "ण", 0x6E => "त्", 0x6F => "त", 0x70 => "ळ", 0x71 => "क्ष", 0x72 => "ज्ञ", 0x73 => "थ", 0x74 => "द",
    0x75 => "\u{E001}", 0x77 => "ृ", 0x78 => "ॄ", 0x79 => "ी", 0x7A => "े", 0x7B => "ै",
    0x7C => "\u{E002}", 0x7D => "ँ", 0x7E => "्र",
    0x80 => "च्च्", 0x81 => "क्व", 0x82 => "ङ्ग", 0x83 => "ङ्ग्र", 0x84 => "ङ्घ्र", 0x85 => "ङ्क्त",
    0x86 => "ध्", 0x87 => "ध", 0x88 => "ङ्ख्य", 0x8B => "न्", 0x8C => "न", 0x8E => "त्र्य",
    0x91 => "न्न्", 0x92 => "्न", 0x93 => "द्ब्र", 0x94 => "्क", 0x95 => "्ग", 0x96 => "्म",
    0x98 => "ङ्ख", 0x99 => "ङ्घ", 0x9A => "श्ल", 0x9B => "प्", 0x9C => "प", 0x9D => "द्ग्र", 0x9E => "्व", 0x9F => "प्र",
    0xA0 => " ", 0xA2 => "फ", 0xA3 => "ब्", 0xA4 => "ब", 0xA5 => "भ्", 0xA6 => "ज्ज्", 0xA7 => "भ", 0xA8 => "ल्ल",
    0xA9 => "म्", 0xAA => "म", 0xAB => "य्", 0xAC => "ङ्क्ष", 0xAE => "य", 0xAF => "ञ्च्",
    0xB0 => "्य", 0xB1 => "ञ्ज्", 0xB2 => "क्क", 0xB3 => "श्च्", 0xB5 => "द्द्व", 0xB7 => "द्द्र", 0xB8 => "ळ्",
    0xBA => "र", 0xBB => "रु", 0xBD => "्", 0xBE => "श्व्", 0xBF => "रू",
    0xC0 => "्र", 0xC1 => "ल्", 0xC2 => "ल", 0xC3 => "व्", 0xC4 => "व", 0xC5 => "श्", 0xC6 => "श", 0xC7 => "श्", 0xC8 => "श्र",
    0xC9 => "ष्", 0xCA => "ष", 0xCB => "स्", 0xCC => "स", 0xCD => "स्त्र्", 0xCE => "स्न्", 0xCF => "स्र्",
    0xD0 => "दृ", 0xD1 => "ह्", 0xD2 => "ह", 0xD3 => "हृ", 0xD4 => "ह्ण", 0xD5 => "ह्न", 0xD6 => "ह्म",
    0xD8 => "ह्य", 0xD9 => "ह्र", 0xDA => "ह्ल", 0xDB => "ह्व", 0xDC => "त्त्", 0xDE => "त्र", 0xDF => "क्ष्",
    0xE0 => "त्र्", 0xE1 => "थ्", 0xE2 => "्", 0xE3 => "", 0xE4 => "़", 0xE5 => "ँ", 0xE6 => "ं", 0xE7 => "ा",
    0xE8 => "द्ग", 0xE9 => "द्घ", 0xEA => "द्ब", 0xEB => "ीं", 0xEC => "ु", 0xED => "ु", 0xEE => "ू", 0xEF => "ू",
    0xF0 => "त्त", 0xF1 => "द्द", 0xF2 => "द्ध", 0xF4 => "द्भ", 0xF5 => "ें", 0xF6 => "द्म", 0xF8 => "ैं", 0xF9 => "द्य",
    0xFA => "\u{E002}ं", 0xFB => "द्व", 0xFC => "द्र", 0xFE => "",
    _ => return None,
  })
}

pub fn decode_neo_devanagari(text: &str) -> String {
  if text.is_empty() { return String::new(); }
  let has_pua = text.chars().any(|c| (0xF020..=0xF0FF).contains(&(c as u32)));
  let mut s = String::with_capacity(text.len());
  for ch in text.chars() {
    let cp = ch as u32;
    if (0xF020..=0xF0FF).contains(&cp) {
      if let Some(rep) = neo_devanagari_char(cp - 0xF000) { s.push_str(rep); } else { s.push(ch); }
    } else if !has_pua && (0x20..=0xFF).contains(&cp) {
      if let Some(rep) = neo_devanagari_char(cp) { s.push_str(rep); } else { s.push(ch); }
    } else {
      s.push(ch);
    }
  }
  s = Regex::new(r"([\u{0915}-\u{0939}])्ा").unwrap().replace_all(&s, "$1").to_string();
  s = s
    .replace("इ\u{E002}", "ई")
    .replace("अाे", "ओ")
    .replace("अाै", "औ")
    .replace("अाें", "ओं")
    .replace("अाैं", "ौं")
    .replace("अा", "आ")
    .replace("एे", "ऐ")
    .replace("एॅ", "ऍ")
    .replace("ाे", "ो")
    .replace("ाै", "ौ")
    .replace("ाें", "ों")
    .replace("ाैं", "ौं")
    .replace("ेें", "ें")
    .replace("ोें", "ों");
  s = Regex::new(r"़([डढ])").unwrap().replace_all(&s, "$1़").to_string();
  s = s.replace("््", "्");
  s = Regex::new(r"\u{E001}((?:[\u{0915}-\u{0939}]़?्)*[\u{0915}-\u{0939}]़?)").unwrap().replace_all(&s, "${1}ि").to_string();
  s = s.replace('\u{E001}', "ि");
  s = Regex::new(r"((?:[\u{0915}-\u{0939}]़?्)*[\u{0915}-\u{0939}]़?[\u{093e}-\u{094c}\u{0962}\u{0963}]*)\u{E002}").unwrap().replace_all(&s, "र्$1").to_string();
  s = s.replace('\u{E002}', "र्");
  s.replace("।।", "॥")
}

pub fn decode_indology_pua_diacritics(text: &str) -> String {
  if text.is_empty() { return String::new(); }
  let mut s = text
    .replace('\u{e835}', "ṛ")
    .replace('\u{e836}', "ṝ")
    .replace('\u{e807}', "ḷ")
    .replace('\u{e808}', "ḹ")
    .replace('\u{f020}', " ");
  s = Regex::new(r"([mM])\u{f01f}").unwrap().replace_all(&s, |caps: &regex::Captures| {
    format!("{}\u{0323}", &caps[1]).nfc().collect::<String>()
  }).to_string();
  s = Regex::new(r"([rsntdhmlRSNTDHML])[\u{f023}-\u{f02c}]").unwrap().replace_all(&s, |caps: &regex::Captures| {
    format!("{}\u{0323}", &caps[1]).nfc().collect::<String>()
  }).to_string();
  s.nfc().collect()
}

pub fn is_anonymous_ps_font(font_name: &str) -> bool {
  static RE: OnceLock<Regex> = OnceLock::new();
  let re = RE.get_or_init(|| Regex::new(r"^TT[0-9A-Fa-f]{2,12}[tToO]00$").unwrap());
  let base = font_converter::strip_subset_prefix(font_name);
  re.is_match(base)
}

pub fn detect_anonymous_legacy_font(sample_text: &str) -> Option<&'static str> {
  if sample_text.is_empty() { return None; }
  let non_ws: Vec<char> = sample_text.chars().filter(|c| !c.is_whitespace()).collect();
  let n = non_ws.len();
  if n < 6 { return None; }
  if non_ws.iter().any(|&c| ('\u{0900}'..='\u{0D7F}').contains(&c)) {
    return None;
  }
  let ctl_cnt = non_ws.iter().filter(|&&c| (c as u32) < 0x20 || (0x80..=0x9F).contains(&(c as u32))).count();
  if (ctl_cnt as f64) / (n as f64) > 0.03 { return None; }

  let suntommy_high: HashSet<char> = "ÜÝÞßàáâãäåæèêëìíîïðñòóôõö÷øùûüÿ£ª«¬¡‚ƒ„…†‡ˆ‰Š‹Œ˜™š›œŸ".chars().collect();
  let suntommy_disjoint: HashSet<char> = "£ª¬‚ƒˆ‰Š‹˜™œŸèêîïðñòóõù".chars().collect();
  let tscii_high: HashSet<char> = "¡¢£¤¥¦§¨ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþ‚ƒ„…†‡ˆ‰Š‹Œ".chars().collect();
  let tscii_disjoint: HashSet<char> = "¢¦§¨¸º¾ÀÁÂÃÄÅÇÉìý".chars().collect();
  let sanskrit99_markers: HashSet<char> = "ï»›ù&<>àáÉÊÌÍÎÏÑÓÔÖ×ØÙÚÛÜÝÞß".chars().collect();
  let mylai_glyphs: HashSet<char> = "^\\[]{}@`".chars().collect();
  let extra_high: HashSet<char> = "‚ƒ„…†‡ˆ‰Š‹Œ˜™š›œŸ".chars().collect();

  let high_cnt = non_ws.iter().filter(|&&c| (c as u32) >= 0xA0 || extra_high.contains(&c)).count();
  if (high_cnt as f64) / (n as f64) >= 0.35 {
    let st_hits = non_ws.iter().filter(|c| suntommy_high.contains(c)).count();
    let st_dis = non_ws.iter().filter(|c| suntommy_disjoint.contains(c)).count();
    let ts_hits = non_ws.iter().filter(|c| tscii_high.contains(c)).count();
    let ts_dis = non_ws.iter().filter(|c| tscii_disjoint.contains(c)).count();
    if st_dis > ts_dis && st_dis >= 2 && (st_hits as f64) / (n as f64) >= 0.35 {
      return Some("suntommy");
    }
    if ts_dis > st_dis && ts_dis >= 2 && (ts_hits as f64) / (n as f64) >= 0.35 {
      return Some("tscii");
    }
  }

  let en_stop: HashSet<&str> = [
    "the","and","of","to","in","is","for","that","with","this","from","are",
    "which","their","have","been","will","not","all","his","her","our","who",
    "lord","sri","swami","table","contents","introduction","chapter","page",
  ].into_iter().collect();
  let words: Vec<String> = Regex::new(r"[A-Za-z]{2,}").unwrap().find_iter(sample_text).map(|m| m.as_str().to_lowercase()).collect();
  if words.len() >= 4 {
    let en_cnt = words.iter().filter(|w| en_stop.contains(w.as_str())).count();
    if (en_cnt as f64) / (words.len() as f64) >= 0.12 {
      return None;
    }
  }

  let s99_char_hits = non_ws.iter().filter(|c| sanskrit99_markers.contains(c)).count();
  let s99_lex = sample_text.contains("ïI")
    || sample_text.contains("nm>")
    || sample_text.contains("Aae<")
    || Regex::new(r"[a-zA-Z][mtn]!").unwrap().is_match(sample_text)
    || Regex::new(r"[a-zA-Z]R[a-zA-Z>]").unwrap().is_match(sample_text);
  if s99_lex && (s99_char_hits >= 2 || sample_text.contains("ïI") || sample_text.contains("nm>")) {
    return Some("sanskrit99");
  }

  let pulli_hits = FRegex::new(r"[kctpmnrlyvsz]f(?:\b|[^a-z])").unwrap().find_iter(sample_text).filter_map(|r| r.ok()).count();
  let mylai_hits = non_ws.iter().filter(|c| mylai_glyphs.contains(c)).count();
  if (pulli_hits >= 2 && mylai_hits >= 1) || (sample_text.contains("tiR") && (pulli_hits >= 1 || mylai_hits >= 1)) {
    return Some("mylai_sri");
  }
  None
}

pub fn decode_utf16be_hex(hex_str: &str) -> String {
  let clean: String = hex_str.chars().filter(|c| !c.is_whitespace()).collect();
  let padded = if clean.len() % 2 == 1 { format!("0{clean}") } else { clean };
  let bytes: Vec<u8> = (0..padded.len())
    .step_by(2)
    .filter_map(|i| u8::from_str_radix(&padded[i..i + 2], 16).ok())
    .collect();
  let units: Vec<u16> = bytes
    .chunks_exact(2)
    .map(|ch| u16::from_be_bytes([ch[0], ch[1]]))
    .collect();
  String::from_utf16_lossy(&units)
}

pub fn parse_tounicode_cmap(tu_str: &str) -> HashMap<u32, String> {
  let mut mp = HashMap::new();
  let bfchar_re = Regex::new(r"(?s)beginbfchar(.*?)endbfchar").unwrap();
  let pair_re = Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").unwrap();
  for cap in bfchar_re.captures_iter(tu_str) {
    let blk = &cap[1];
    for p in pair_re.captures_iter(blk) {
      if let Ok(src) = u32::from_str_radix(&p[1], 16) {
        let decoded = decode_utf16be_hex(&p[2]);
        if !decoded.is_empty() && decoded != "\u{0000}" {
          mp.insert(src, decoded);
        }
      }
    }
  }
  let bfrange_re = Regex::new(r"(?s)beginbfrange(.*?)endbfrange").unwrap();
  let arr_re = Regex::new(r"(?s)<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*\[(.*?)\]").unwrap();
  let hex_re = Regex::new(r"<([0-9A-Fa-f]+)>").unwrap();
  let scalar_re = Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").unwrap();
  for cap in bfrange_re.captures_iter(tu_str) {
    let blk = &cap[1];
    for ac in arr_re.captures_iter(blk) {
      if let (Ok(lo), Ok(hi)) = (u32::from_str_radix(&ac[1], 16), u32::from_str_radix(&ac[2], 16)) {
        for (idx, hc) in hex_re.captures_iter(&ac[3]).enumerate() {
          let code = lo + idx as u32;
          if code <= hi {
            mp.insert(code, decode_utf16be_hex(&hc[1]));
          }
        }
      }
    }
    let blk_scalar = arr_re.replace_all(blk, "");
    for sc in scalar_re.captures_iter(&blk_scalar) {
      if let (Ok(lo), Ok(hi)) = (u32::from_str_radix(&sc[1], 16), u32::from_str_radix(&sc[2], 16)) {
        let dst_s = &sc[3];
        if dst_s.len() >= 4 {
          let split = dst_s.len() - 4;
          let prefix_str = if split > 0 { decode_utf16be_hex(&dst_s[..split]) } else { String::new() };
          if let Ok(last_u) = u32::from_str_radix(&dst_s[split..], 16) {
            for c in lo..=hi {
              let cp = last_u + (c - lo);
              if let Some(ch) = char::from_u32(cp) {
                mp.insert(c, format!("{prefix_str}{ch}"));
              }
            }
          }
        }
      }
    }
  }
  mp
}

pub fn parse_encoding_differences(enc_obj_str: &str) -> HashMap<u32, String> {
  let mut code_to_diff = HashMap::new();
  let re = Regex::new(r"(?s)/Differences\s*\[(.*?)\]").unwrap();
  let Some(cap) = re.captures(enc_obj_str) else { return code_to_diff; };
  let tok_re = Regex::new(r"\d+|/[A-Za-z0-9_.\-]+").unwrap();
  let mut cur: u32 = 0;
  for m in tok_re.find_iter(&cap[1]) {
    let tok = m.as_str();
    if let Some(name) = tok.strip_prefix('/') {
      code_to_diff.insert(cur, name.to_string());
      cur += 1;
    } else if let Ok(v) = tok.parse::<u32>() {
      cur = v;
    }
  }
  code_to_diff
}

pub fn decode_adobe_uni_glyph_name(dn: &str) -> Option<String> {
  font_converter::decode_adobe_uni_glyph_name(dn)
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PdfFontReport {
  pub pdf_path: String,
  pub page_count: usize,
  pub producer: String,
  pub creator: String,
  pub all_fonts: Vec<String>,
  pub decodable_fonts: Vec<String>,
  pub has_pua_text: bool,
  pub text_chars_sampled: usize,
}

impl PdfFontReport {
  pub fn is_decodable_without_ocr(&self) -> bool {
    !self.decodable_fonts.is_empty() || (self.has_pua_text && self.text_chars_sampled > 50)
  }
}

pub fn is_decodable_font_name(font_name: &str) -> bool {
  let fam = font_converter::normalize_font_family(font_name).to_lowercase();
  let low = font_name.to_lowercase();
  let check = |list: &[&str]| list.iter().any(|t| fam.contains(t) || low.contains(t));
  fam.contains("sanskrit2003")
    || fam.contains("sanskrit 2003")
    || fam.contains("grantamil")
    || low.contains("sanskrit2003")
    || low.contains("grantamil")
    || check(font_converter::SANSKRIT98_FONT_FAMILIES)
    || check(font_converter::SANSKRIT99_FONT_FAMILIES)
    || check(font_converter::TAM_FONT_FAMILIES)
    || check(font_converter::tamil::INAI_FONT_FAMILIES)
    || check(font_converter::MYLAI_SRI_FONT_FAMILIES)
    || check(font_converter::KRUTIDEV_FONT_FAMILIES)
    || check(font_converter::DV_TT_FONT_FAMILIES)
    || check(font_converter::SD_TT_FONT_FAMILIES)
    || check(font_converter::SHREE_DEV7_FONT_FAMILIES)
    || check(font_converter::APS_DV_FONT_FAMILIES)
    || check(font_converter::CHANAKYA_FONT_FAMILIES)
    || check(font_converter::NEONATRAJ_FONT_FAMILIES)
    || check(font_converter::WALKMAN_CHANAKYA_FONT_FAMILIES)
    || check(font_converter::BALARAM_FONT_FAMILIES)
    || check(font_converter::TRANSINDIC_FONT_FAMILIES)
}

fn read_info_str(doc: &lopdf::Document, key: &[u8]) -> String {
  let Ok(info_id) = doc.trailer.get(b"Info").and_then(|o| o.as_reference()) else {
    return String::new();
  };
  let Ok(lopdf::Object::Dictionary(ref d)) = doc.get_object(info_id) else {
    return String::new();
  };
  match d.get(key) {
    Ok(lopdf::Object::String(bytes, _)) => String::from_utf8_lossy(bytes).into_owned(),
    _ => String::new(),
  }
}

pub fn inspect_pdf_fonts(
  pdf_path: &std::path::Path,
  sample_pages: usize,
  sample_page_indices: Option<&[usize]>,
) -> std::result::Result<PdfFontReport, String> {
  let doc = lopdf::Document::load(pdf_path).map_err(|e| e.to_string())?;
  let pages = doc.get_pages();
  let n_pages = pages.len();
  let producer = read_info_str(&doc, b"Producer");
  let creator = read_info_str(&doc, b"Creator");

  let idxs: Vec<usize> = if let Some(explicit) = sample_page_indices {
    explicit.iter().copied().filter(|&i| i < n_pages).collect()
  } else if n_pages <= sample_pages {
    (0..n_pages).collect()
  } else {
    let step = (n_pages / sample_pages.max(1)).max(1);
    let mut set = std::collections::BTreeSet::from([0, 1.min(n_pages - 1), 2.min(n_pages - 1), n_pages - 1]);
    let mut k = 0;
    while k < n_pages {
      set.insert(k);
      k += step;
    }
    set.into_iter().take(sample_pages + 4).collect()
  };

  let mut fonts = std::collections::BTreeSet::new();
  for &pi in &idxs {
    let pno = (pi + 1) as u32;
    if let Some(&pid) = pages.get(&pno) {
      if let Ok(pf) = doc.get_page_fonts(pid) {
        for fdict in pf.values() {
          if let Ok(bf) = fdict.get(b"BaseFont").and_then(|o| o.as_name()) {
            let bstr = String::from_utf8_lossy(bf);
            fonts.insert(font_converter::strip_subset_prefix(&bstr).to_string());
          }
        }
      }
    }
  }

  let mut chars = 0usize;
  let mut has_pua = false;
  if !idxs.is_empty() {
    let first_p = (idxs[0] + 1).to_string();
    let last_p = (idxs[idxs.len() - 1] + 1).to_string();
    if let Ok(out) = std::process::Command::new("pdftotext")
      .args(["-f", &first_p, "-l", &last_p])
      .arg(pdf_path)
      .arg("-")
      .output()
    {
      if out.status.success() {
        let txt = String::from_utf8_lossy(&out.stdout);
        chars = txt.trim().chars().count();
        has_pua = txt.chars().any(|c| ('\u{E000}'..='\u{F8FF}').contains(&c));
      }
    }
  }

  let all_fonts: Vec<String> = fonts.into_iter().collect();
  let decodable_fonts: Vec<String> = all_fonts
    .iter()
    .filter(|f| is_decodable_font_name(f))
    .cloned()
    .collect();

  Ok(PdfFontReport {
    pdf_path: pdf_path.to_string_lossy().into_owned(),
    page_count: n_pages,
    producer,
    creator,
    all_fonts,
    decodable_fonts,
    has_pua_text: has_pua,
    text_chars_sampled: chars,
  })
}

pub fn scan_decodable_pdfs(
  dir_path: &std::path::Path,
  max_file_size_mb: Option<f64>,
  sample_pages: usize,
  skip_suffixes: &[&str],
) -> Vec<PdfFontReport> {
  let max_bytes = max_file_size_mb.map(|mb| (mb * 1024.0 * 1024.0) as u64);
  let mut pdfs: Vec<std::path::PathBuf> = walkdir::WalkDir::new(dir_path)
    .into_iter()
    .filter_map(|e| e.ok())
    .filter(|e| e.file_type().is_file())
    .map(|e| e.into_path())
    .filter(|p| {
      let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
      name.to_lowercase().ends_with(".pdf") && !skip_suffixes.iter().any(|s| name.ends_with(s))
    })
    .collect();
  pdfs.sort();

  let mut results = Vec::new();
  for p in pdfs {
    if let Some(mb) = max_bytes {
      if std::fs::metadata(&p).map(|m| m.len()).unwrap_or(u64::MAX) > mb {
        continue;
      }
    }
    if let Ok(rep) = inspect_pdf_fonts(&p, sample_pages, None) {
      if rep.is_decodable_without_ocr() {
        results.push(rep);
      }
    }
  }
  results
}

fn extract_fontfile2_bytes(doc: &lopdf::Document, fdict: &lopdf::Dictionary) -> Option<Vec<u8>> {
  let mut desc_dict = fdict;
  if let Ok(arr_obj) = fdict.get(b"DescendantFonts") {
    if let Ok(arr) = doc.dereference(arr_obj).and_then(|(_, o)| o.as_array()) {
      if let Some(first_ref) = arr.first().and_then(|o| o.as_reference().ok()) {
        if let Ok(lopdf::Object::Dictionary(ref d)) = doc.get_object(first_ref) {
          desc_dict = d;
        }
      }
    }
  }
  let fd_ref = desc_dict.get(b"FontDescriptor").ok()?.as_reference().ok()?;
  let lopdf::Object::Dictionary(ref fd) = doc.get_object(fd_ref).ok()? else {
    return None;
  };
  let ff2_ref = fd.get(b"FontFile2").ok()?.as_reference().ok()?;
  let lopdf::Object::Stream(ref st) = doc.get_object(ff2_ref).ok()? else {
    return None;
  };
  st.decompressed_content().ok().or_else(|| Some(st.content.clone()))
}

pub fn build_egrantamil_map_from_pdf(pdf_path: &std::path::Path) -> std::result::Result<HashMap<String, String>, String> {
  let doc = lopdf::Document::load(pdf_path).map_err(|e| e.to_string())?;
  let mut eg_map = HashMap::new();
  for &(k, v) in font_converter::EGRANTAMIL_GLYPH_NAME_MAP {
    eg_map.insert(k, v);
  }
  let mut char_map = HashMap::new();
  let mut seen = HashSet::new();
  let re_bfchar = Regex::new(r"(?s)beginbfchar(.*?)endbfchar").unwrap();
  let re_pair = Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").unwrap();

  for &pid in doc.get_pages().values() {
    let Ok(pfonts) = doc.get_page_fonts(pid) else {
      continue;
    };
    for fdict in pfonts.values() {
      let bf = fdict
        .get(b"BaseFont")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
      if !bf.to_lowercase().contains("grantamil") || !seen.insert(bf.clone()) {
        continue;
      }
      let Ok(tu_ref) = fdict.get(b"ToUnicode").and_then(|o| o.as_reference()) else {
        continue;
      };
      let Ok(lopdf::Object::Stream(ref tu_st)) = doc.get_object(tu_ref) else {
        continue;
      };
      let tu_bytes = tu_st.decompressed_content().unwrap_or_else(|_| tu_st.content.clone());
      let Some(ff2_bytes) = extract_fontfile2_bytes(&doc, fdict) else {
        continue;
      };
      let Ok(face) = ttf_parser::Face::parse(&ff2_bytes, 0) else {
        continue;
      };
      let raw = String::from_utf8_lossy(&tu_bytes);
      for blk in re_bfchar.captures_iter(&raw) {
        for cap in re_pair.captures_iter(&blk[1]) {
          let Ok(src) = u32::from_str_radix(&cap[1], 16) else { continue };
          let Ok(dst) = u32::from_str_radix(&cap[2], 16) else { continue };
          let gid = (src as i64 - 0x20 + 2) as u16;
          if gid < face.number_of_glyphs() {
            if let Some(gn) = face.glyph_name(ttf_parser::GlyphId(gid)) {
              if let Some(&val) = eg_map.get(gn) {
                if let Some(ch) = char::from_u32(dst) {
                  char_map.insert(ch.to_string(), val.to_string());
                }
              }
            }
          }
        }
      }
    }
  }
  Ok(char_map)
}

#[derive(Clone, Debug)]
pub struct HiddenGlyphInfo {
  pub base_font: String,
  pub char_code_hex: String,
  pub gid: u16,
  pub glyph_name: String,
}

struct HasOutlineSink(bool);
impl ttf_parser::OutlineBuilder for HasOutlineSink {
  fn move_to(&mut self, _: f32, _: f32) { self.0 = true; }
  fn line_to(&mut self, _: f32, _: f32) { self.0 = true; }
  fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) { self.0 = true; }
  fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) { self.0 = true; }
  fn close(&mut self) {}
}

pub fn detect_hidden_space_glyphs(pdf_path: &std::path::Path) -> std::result::Result<Vec<HiddenGlyphInfo>, String> {
  let doc = lopdf::Document::load(pdf_path).map_err(|e| e.to_string())?;
  let mut findings = Vec::new();
  let mut seen = HashSet::new();
  let re_bfchar = Regex::new(r"(?s)beginbfchar(.*?)endbfchar").unwrap();
  let re_pair = Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").unwrap();

  for &pid in doc.get_pages().values() {
    let Ok(pfonts) = doc.get_page_fonts(pid) else {
      continue;
    };
    for fdict in pfonts.values() {
      let bf = fdict
        .get(b"BaseFont")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
      let Ok(tu_ref) = fdict.get(b"ToUnicode").and_then(|o| o.as_reference()) else {
        continue;
      };
      if !seen.insert((bf.clone(), tu_ref)) {
        continue;
      }
      let Ok(lopdf::Object::Stream(ref tu_st)) = doc.get_object(tu_ref) else {
        continue;
      };
      let tu_bytes = tu_st.decompressed_content().unwrap_or_else(|_| tu_st.content.clone());
      let Some(ff2_bytes) = extract_fontfile2_bytes(&doc, fdict) else {
        continue;
      };
      let Ok(face) = ttf_parser::Face::parse(&ff2_bytes, 0) else {
        continue;
      };
      let raw = String::from_utf8_lossy(&tu_bytes);
      for blk in re_bfchar.captures_iter(&raw) {
        for cap in re_pair.captures_iter(&blk[1]) {
          let Ok(dst) = u32::from_str_radix(&cap[2], 16) else { continue };
          if dst != 0x0020 {
            continue;
          }
          let Ok(src) = u32::from_str_radix(&cap[1], 16) else { continue };
          let gid = (src as i64 - 0x20 + 2) as u16;
          if gid < face.number_of_glyphs() {
            let mut sink = HasOutlineSink(false);
            face.outline_glyph(ttf_parser::GlyphId(gid), &mut sink);
            if sink.0 {
              findings.push(HiddenGlyphInfo {
                base_font: bf.clone(),
                char_code_hex: cap[1].to_string(),
                gid,
                glyph_name: face.glyph_name(ttf_parser::GlyphId(gid)).unwrap_or("").to_string(),
              });
            }
          }
        }
      }
    }
  }
  Ok(findings)
}

#[derive(Clone, Debug)]
pub struct ExtractedSpan {
  pub font: String,
  pub size: f64,
  pub flags: i32,
  pub text: String,
  pub bbox: [f64; 4],
}

impl ExtractedSpan {
  pub fn is_bold(&self) -> bool {
    (self.flags & 16) != 0 || self.font.to_lowercase().contains("bold")
  }
}

#[derive(Clone, Debug)]
pub struct ExtractedLine {
  pub text: String,
  pub bbox: [f64; 4],
  pub spans: Vec<ExtractedSpan>,
}

impl ExtractedLine {
  pub fn max_size(&self) -> f64 {
    self.spans.iter().map(|s| s.size).fold(0.0, f64::max)
  }
  pub fn is_bold(&self) -> bool {
    let mut any = false;
    for s in &self.spans {
      if !s.text.trim().is_empty() {
        any = true;
        if !s.is_bold() {
          return false;
        }
      }
    }
    any
  }
}

#[derive(Clone, Debug)]
pub struct ContentStreamSpan {
  pub y: f64,
  pub x: f64,
  pub size: f64,
  pub script: String,
  pub text: String,
  pub x_end: f64,
  pub is_bold: bool,
  pub is_superscript: bool,
  pub font_name: String,
}

#[derive(Clone, Debug)]
pub struct ContentStreamLine {
  pub y: f64,
  pub spans: Vec<ContentStreamSpan>,
  pub text: String,
}

impl ContentStreamLine {
  pub fn max_size(&self) -> f64 {
    self.spans.iter().map(|s| s.size).fold(0.0, f64::max)
  }
  pub fn is_bold(&self) -> bool {
    let mut any = false;
    for s in &self.spans {
      if !s.text.trim().is_empty() {
        any = true;
        if !s.is_bold {
          return false;
        }
      }
    }
    any
  }
}

pub fn decode_pdf_span_text(font_name: &str, text: &str, flags: i32) -> String {
  if text.is_empty() {
    return String::new();
  }
  if let Some(decoded) = decode_known_font_span(font_name, text, flags) {
    return decoded;
  }
  let low = font_converter::strip_subset_prefix(font_name).to_lowercase();
  if ["neonatraj", "neoyogesh", "neoshridhar", "neonilesh", "neoshivaji", "neosurekh", "neodevanagari"]
    .iter()
    .any(|t| low.contains(t))
  {
    return decode_neo_devanagari(text);
  }
  let has_pua = text.chars().any(|c| ('\u{E000}'..='\u{F8FF}').contains(&c));
  let has_deva = text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c));
  if has_pua || has_deva {
    return font_converter::decode_devanagari_visual(text, None);
  }
  text.to_string()
}

pub fn extract_pdf_text(
  pdf_path: &std::path::Path,
  start_page: usize,
  end_page: Option<usize>,
) -> std::result::Result<String, String> {
  let doc = lopdf::Document::load(pdf_path).map_err(|e| e.to_string())?;
  let pages = doc.get_pages();
  let total = pages.len();
  let first = start_page.max(1);
  let last = end_page.unwrap_or(total).min(total);
  if first > last {
    return Ok(String::new());
  }
  let mut out_pages = Vec::new();
  for pno in first..=last {
    if let Ok(txt) = doc.extract_text(&[pno as u32]) {
      out_pages.push(txt.trim().to_string());
    }
  }
  let joined = out_pages.join("\n\n");
  if !joined.trim().is_empty() {
    return Ok(joined);
  }
  let out = std::process::Command::new("pdftotext")
    .args(["-f", &first.to_string(), "-l", &last.to_string()])
    .arg(pdf_path)
    .arg("-")
    .output()
    .map_err(|e| e.to_string())?;
  if !out.status.success() {
    return Err(format!("pdftotext failed: {}", String::from_utf8_lossy(&out.stderr)));
  }
  Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[derive(Clone, Debug)]
struct FontEntry {
  script: String,
  cmap: HashMap<u32, String>,
  base_font: String,
  widths: HashMap<u32, f64>,
  is_two_byte: bool,
  flags: i32,
  pua_map: HashMap<char, String>,
}

fn adobe_basic_glyph(name: &str) -> Option<&'static str> {
  Some(match name {
    "space" => " ", "period" => ".", "comma" => ",", "colon" => ":", "semicolon" => ";",
    "hyphen" => "-", "endash" => "–", "emdash" => "—", "parenleft" => "(", "parenright" => ")",
    "bracketleft" => "[", "bracketright" => "]", "slash" => "/", "question" => "?",
    "exclam" => "!", "ampersand" => "&", "plus" => "+", "bar" => "|", "underscore" => "_",
    "quotedblleft" => "“", "quotedblright" => "”", "quoteleft" => "‘", "quoteright" => "’",
    "ellipsis" => "…", "bullet" => "•",
    "zero" => "0", "one" => "1", "two" => "2", "three" => "3", "four" => "4",
    "five" => "5", "six" => "6", "seven" => "7", "eight" => "8", "nine" => "9",
    "u0964" => "।", "u0965" => "॥",
    _ => return None,
  })
}

fn decode_cp1252_byte(b: u8) -> String {
  match b {
    0x80 => "€", 0x82 => "‚", 0x83 => "ƒ", 0x84 => "„", 0x85 => "…", 0x86 => "†", 0x87 => "‡",
    0x88 => "ˆ", 0x89 => "‰", 0x8A => "Š", 0x8B => "‹", 0x8C => "Œ", 0x8E => "Ž",
    0x91 => "‘", 0x92 => "’", 0x93 => "“", 0x94 => "”", 0x95 => "•", 0x96 => "–", 0x97 => "—",
    0x98 => "˜", 0x99 => "™", 0x9A => "š", 0x9B => "›", 0x9C => "œ", 0x9E => "ž", 0x9F => "Ÿ",
    _ => return char::from(b).to_string(),
  }
  .to_string()
}

fn glyph_outline_sig(face: &ttf_parser::Face<'_>, gid: ttf_parser::GlyphId) -> Option<String> {
  font_converter::glyph_outline_signature(face, gid)
}

fn build_pua_map_from_ttf(bytes: &[u8]) -> HashMap<char, String> {
  font_converter::build_opentype_devanagari_pua_map(bytes)
}

fn build_ref_deva_sig_map(ref_fonts: &[String], extra_dirs: &[String]) -> HashMap<String, String> {
  let mut sig2u = HashMap::new();
  let extra_refs: Vec<&str> = extra_dirs.iter().map(String::as_str).collect();
  for rf in ref_fonts {
    let fpath = if rf.to_lowercase().ends_with(".ttf") || rf.to_lowercase().ends_with(".otf") {
      Some(std::path::PathBuf::from(rf))
    } else {
      font_converter::find_system_font(rf, &extra_refs).map(std::path::PathBuf::from)
    };
    let Some(p) = fpath else { continue };
    let Ok(bytes) = std::fs::read(&p) else { continue };
    for (sig, u) in font_converter::build_opentype_devanagari_sig_map(&bytes) {
      sig2u.entry(sig).or_insert(u);
    }
  }
  sig2u
}

fn parse_widths_from_dict(doc: &lopdf::Document, fdict: &lopdf::Dictionary) -> HashMap<u32, f64> {
  let mut widths = HashMap::new();
  let fc = fdict
    .get(b"FirstChar")
    .ok()
    .and_then(|o| o.as_i64().ok())
    .unwrap_or(0) as u32;
  if let Ok(w_obj) = fdict.get(b"Widths") {
    if let Ok(arr) = doc.dereference(w_obj).and_then(|(_, o)| o.as_array()) {
      for (i, item) in arr.iter().enumerate() {
        let v = match item {
          lopdf::Object::Integer(x) => *x as f64,
          lopdf::Object::Real(x) => *x,
          _ => continue,
        };
        widths.insert(fc + i as u32, v);
      }
    }
  }
  widths
}

fn parse_encoding_diffs_from_dict(doc: &lopdf::Document, fdict: &lopdf::Dictionary) -> HashMap<u32, String> {
  let mut mp = HashMap::new();
  let Ok(enc_obj) = fdict.get(b"Encoding") else {
    return mp;
  };
  let Ok((_, lopdf::Object::Dictionary(ref ed))) = doc.dereference(enc_obj) else {
    return mp;
  };
  let Ok(diff_obj) = ed.get(b"Differences") else {
    return mp;
  };
  let Ok(arr) = doc.dereference(diff_obj).and_then(|(_, o)| o.as_array()) else {
    return mp;
  };
  let mut cur = 0u32;
  for item in arr {
    match item {
      lopdf::Object::Integer(n) => cur = (*n).max(0) as u32,
      lopdf::Object::Name(n) => {
        mp.insert(cur, String::from_utf8_lossy(n).into_owned());
        cur += 1;
      }
      _ => {}
    }
  }
  mp
}

fn read_tounicode_map(doc: &lopdf::Document, fdict: &lopdf::Dictionary) -> HashMap<u32, String> {
  let Ok(tu_obj) = fdict.get(b"ToUnicode") else {
    return HashMap::new();
  };
  let Ok((_, lopdf::Object::Stream(ref st))) = doc.dereference(tu_obj) else {
    return HashMap::new();
  };
  let bytes = st.decompressed_content().unwrap_or_else(|_| st.content.clone());
  let raw = String::from_utf8_lossy(&bytes);
  parse_tounicode_cmap(&raw)
}

fn read_font_flags(doc: &lopdf::Document, fdict: &lopdf::Dictionary) -> i32 {
  let mut desc = fdict;
  if let Ok(arr_obj) = fdict.get(b"DescendantFonts") {
    if let Ok(arr) = doc.dereference(arr_obj).and_then(|(_, o)| o.as_array()) {
      if let Some(first) = arr.first() {
        if let Ok((_, lopdf::Object::Dictionary(ref d))) = doc.dereference(first) {
          desc = d;
        }
      }
    }
  }
  if let Ok(fd_obj) = desc.get(b"FontDescriptor") {
    if let Ok((_, lopdf::Object::Dictionary(ref fd))) = doc.dereference(fd_obj) {
      if let Ok(fl) = fd.get(b"Flags").and_then(|o| o.as_i64()) {
        return fl as i32;
      }
    }
  }
  0
}

pub struct PdfContentStreamExtractor {
  pub pdf_path: std::path::PathBuf,
  pub devanagari_reference_fonts: Vec<String>,
  pub extra_font_dirs: Vec<String>,
  pub y_tolerance: f64,
  pub dedup_fake_bold: bool,
  deva_sig2u: HashMap<String, String>,
  fonts_by_xref: HashMap<lopdf::ObjectId, FontEntry>,
  scanned: bool,
}

impl PdfContentStreamExtractor {
  pub fn new(
    pdf_path: &std::path::Path,
    devanagari_reference_fonts: &[&str],
    extra_font_dirs: &[&str],
    y_tolerance: f64,
    dedup_fake_bold: bool,
  ) -> Self {
    let refs = if devanagari_reference_fonts.is_empty() {
      vec!["Sanskrit2003".to_string(), "Lohit-Devanagari".to_string()]
    } else {
      devanagari_reference_fonts.iter().map(|s| s.to_string()).collect()
    };
    Self {
      pdf_path: pdf_path.to_path_buf(),
      devanagari_reference_fonts: refs,
      extra_font_dirs: extra_font_dirs.iter().map(|s| s.to_string()).collect(),
      y_tolerance,
      dedup_fake_bold,
      deva_sig2u: HashMap::new(),
      fonts_by_xref: HashMap::new(),
      scanned: false,
    }
  }

  fn ensure_scanned(&mut self, doc: &lopdf::Document) {
    if self.scanned {
      return;
    }
    self.scanned = true;
    self.deva_sig2u = build_ref_deva_sig_map(&self.devanagari_reference_fonts, &self.extra_font_dirs);
    let nirmala_base: HashMap<&str, &str> = font_converter::NIRMALA_TAMIL_GLYPH_MAP.iter().copied().collect();

    for &pid in doc.get_pages().values() {
      let Ok(res_fonts) = doc.get_page_fonts(pid) else { continue };
      for fdict in res_fonts.values() {
        // Compute a stable ObjectId key using BaseFont + ToUnicode ref if indirect, or synthesize from ptr
        let key_id = fdict
          .get(b"ToUnicode")
          .ok()
          .and_then(|o| o.as_reference().ok())
          .or_else(|| fdict.get(b"FontDescriptor").ok().and_then(|o| o.as_reference().ok()))
          .unwrap_or((fdict as *const _ as u32, 0));
        if self.fonts_by_xref.contains_key(&key_id) {
          continue;
        }
        let bf = fdict
          .get(b"BaseFont")
          .ok()
          .and_then(|o| o.as_name().ok())
          .map(|b| String::from_utf8_lossy(b).into_owned())
          .unwrap_or_default();
        let subtype = fdict
          .get(b"Subtype")
          .ok()
          .and_then(|o| o.as_name().ok())
          .map(|b| String::from_utf8_lossy(b).into_owned())
          .unwrap_or_default();
        let enc_name = fdict
          .get(b"Encoding")
          .ok()
          .and_then(|o| o.as_name().ok())
          .map(|b| String::from_utf8_lossy(b).into_owned())
          .unwrap_or_default();
        let is_two_byte = subtype == "Type0" && enc_name.contains("Identity");
        let widths = parse_widths_from_dict(doc, fdict);
        let c2d = parse_encoding_diffs_from_dict(doc, fdict);
        let tu = read_tounicode_map(doc, fdict);
        let flags = read_font_flags(doc, fdict);
        let ff2 = extract_fontfile2_bytes(doc, fdict);
        let pua_map = ff2.as_deref().map(build_pua_map_from_ttf).unwrap_or_default();

        let mut cmap = tu.clone();
        let mut script = "other".to_string();

        if font_converter::matches_font_family(&bf, font_converter::VELTHUIS_DVNG_FONT_FAMILIES, &[]) && !c2d.is_empty() {
          for (c, dn) in &c2d {
            if let Some(d) = font_converter::decode_velthuis_dvng_glyph_name(dn) {
              cmap.insert(*c, d.to_string());
            } else if let Some(b) = adobe_basic_glyph(dn) {
              cmap.insert(*c, b.to_string());
            }
          }
          script = "velthuis_dvng".to_string();
        } else if font_converter::matches_font_family(&bf, font_converter::INDOLOGIST_FONT_FAMILIES, &[]) && !c2d.is_empty() {
          for (c, dn) in &c2d {
            if let Some(d) = font_converter::decode_indologist_glyph_name(dn) {
              cmap.insert(*c, d.to_string());
            } else if let Some(b) = adobe_basic_glyph(dn) {
              cmap.insert(*c, b.to_string());
            } else if dn.len() == 1 && dn.is_ascii() {
              cmap.insert(*c, dn.clone());
            }
          }
        } else {
          if let Some(ref bytes) = ff2 {
            if let Ok(face) = ttf_parser::Face::parse(bytes, 0) {
              let ng = face.number_of_glyphs();
              let upem = face.units_per_em();
              let asc = face.ascender();
              let desc = face.descender();
              let ot_gid_map = font_converter::build_opentype_devanagari_gid_map(bytes, None);
              if ng == 433 && upem == 2048 && desc == -1352 {
                script = "tamil".to_string();
                for (c, dn) in &c2d {
                  let base_dn = font_converter::strip_glyph_variant_suffix(dn);
                  if let Some(b) = adobe_basic_glyph(dn).or_else(|| adobe_basic_glyph(base_dn)) {
                    cmap.insert(*c, b.to_string());
                  } else if let Some(l) = font_converter::decode_latha_glyph_name(dn) {
                    cmap.insert(*c, l);
                  }
                }
              } else if ng == 4658 && upem == 2048 && asc == 2210 {
                script = "tamil".to_string();
                for (c, dn) in &c2d {
                  if !cmap.contains_key(c) {
                    let base_dn = font_converter::strip_glyph_variant_suffix(dn);
                    if let Some(&v) = nirmala_base.get(dn.as_str()).or_else(|| nirmala_base.get(base_dn)) {
                      cmap.insert(*c, v.to_string());
                    } else if let Some(b) = adobe_basic_glyph(dn).or_else(|| adobe_basic_glyph(base_dn)) {
                      cmap.insert(*c, b.to_string());
                    }
                  }
                }
              } else if is_two_byte && !self.deva_sig2u.is_empty() {
                let mut deva_hits = 0usize;
                for gid in 0..ng {
                  if let Some(sig) = glyph_outline_sig(&face, ttf_parser::GlyphId(gid)) {
                    if let Some(u) = self.deva_sig2u.get(&sig) {
                      cmap.entry(gid as u32).or_insert_with(|| u.clone());
                      deva_hits += 1;
                    }
                  }
                }
                if deva_hits >= 5 {
                  script = "deva".to_string();
                }
              }
              for (c, dn) in &c2d {
                if !cmap.contains_key(c) {
                  if let Some(gid) = font_converter::parse_glyph_id_name(dn) {
                    if let Some(u) = ot_gid_map.get(&gid) {
                      cmap.insert(*c, u.clone());
                    } else if let Some(sig) = glyph_outline_sig(&face, ttf_parser::GlyphId(gid)) {
                      if let Some(u) = self.deva_sig2u.get(&sig) {
                        cmap.insert(*c, u.clone());
                      }
                    }
                  }
                }
              }
            }
          }
          for (c, dn) in &c2d {
            if !cmap.contains_key(c) {
              let base_dn = font_converter::strip_glyph_variant_suffix(dn);
              if let Some(b) = adobe_basic_glyph(dn).or_else(|| adobe_basic_glyph(base_dn)) {
                cmap.insert(*c, b.to_string());
              } else if base_dn.len() == 1 && base_dn.is_ascii() {
                cmap.insert(*c, base_dn.to_string());
              } else if let Some(u) = decode_adobe_uni_glyph_name(dn) {
                cmap.insert(*c, u);
              }
            }
          }
        }

        if script == "other" {
          let has_deva = cmap.values().any(|v| v.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)));
          let has_tam = cmap.values().any(|v| v.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)));
          if has_deva && has_tam {
            script = "deva_tamil".to_string();
          } else if has_deva {
            script = "deva".to_string();
          } else if has_tam {
            script = "tamil".to_string();
          }
        }

        self.fonts_by_xref.insert(
          key_id,
          FontEntry {
            script,
            cmap,
            base_font: bf,
            widths,
            is_two_byte,
            flags,
            pua_map,
          },
        );
      }
    }
  }

  fn dedup_overprints(&self, spans: Vec<ContentStreamSpan>) -> Vec<ContentStreamSpan> {
    if !self.dedup_fake_bold || spans.len() < 2 {
      return spans;
    }
    let mut out: Vec<ContentStreamSpan> = Vec::new();
    for mut sp in spans {
      let sp_norm = sp.text.trim().to_string();
      if sp_norm.is_empty() {
        if let Some(last) = out.last() {
          if last.text.trim().is_empty() && (last.y - sp.y).abs() <= 1.8 && (last.x - sp.x).abs() <= 2.0 {
            continue;
          }
        }
        out.push(sp);
        continue;
      }
      let lead_ws = sp.text.len() - sp.text.trim_start_matches(' ').len();
      let mut sp_x_text = sp.x + (lead_ws as f64) * (sp.size * 0.25);
      let mut dup = false;
      let start = out.len().saturating_sub(12);
      for prev in out[start..].iter_mut().rev() {
        let prev_norm = prev.text.trim().to_string();
        if prev_norm.is_empty() || prev.script != sp.script || (prev.y - sp.y).abs() > 1.8 {
          continue;
        }
        let prev_lead = prev.text.len() - prev.text.trim_start_matches(' ').len();
        let prev_x_text = prev.x + (prev_lead as f64) * (prev.size * 0.25);
        let same_start = (sp_x_text - prev_x_text).abs() <= 2.5 || (sp.x - prev.x).abs() <= 2.0;
        let same_end = (sp.x_end - prev.x_end).abs() <= 2.0;
        if prev_norm == sp_norm && (same_start || same_end) {
          prev.is_bold = true;
          if sp.text.ends_with(' ') && !prev.text.ends_with(' ') {
            prev.text.push(' ');
          }
          dup = true;
          break;
        }
        if same_start
          && sp_norm.len() > prev_norm.len()
          && sp_norm.starts_with(&prev_norm)
          && prev.x_end < sp.x_end - 1.0
        {
          prev.is_bold = true;
          let idx_after = sp.text.find(&prev_norm).unwrap_or(0) + prev_norm.len();
          sp.x = prev.x_end;
          sp.text = sp.text[idx_after..].to_string();
          sp.is_bold = true;
          sp_x_text = sp.x;
          if sp.text.trim().is_empty() {
            dup = true;
            break;
          }
        }
      }
      if !dup {
        out.push(sp);
      }
    }
    out
  }

  fn finalize_line_spans(&self, raw_spans: &[ContentStreamSpan]) -> String {
    let mut pieces = Vec::new();
    let mut i = 0usize;
    let n = raw_spans.len();
    while i < n {
      let sp = &raw_spans[i];
      if sp.is_superscript {
        let t = sp.text.trim();
        if !t.is_empty() {
          pieces.push(t.to_string());
        }
        i += 1;
        continue;
      }
      let mut st = sp.script.clone();
      let mut buf = sp.text.clone();
      while i + 1 < n
        && !raw_spans[i + 1].is_superscript
        && (raw_spans[i + 1].script == st
          || (matches!(st.as_str(), "tamil" | "deva_tamil")
            && matches!(raw_spans[i + 1].script.as_str(), "tamil" | "deva_tamil")))
      {
        if raw_spans[i + 1].script == "deva_tamil" {
          st = "deva_tamil".to_string();
        }
        let prev_sp = &raw_spans[i];
        i += 1;
        let nxt_sp = &raw_spans[i];
        if st == "velthuis_dvng"
          && prev_sp.x_end > 0.0
          && nxt_sp.x - prev_sp.x_end >= 2.2
          && !buf.is_empty()
          && !buf.ends_with(' ')
          && !nxt_sp.text.starts_with(' ')
        {
          buf.push(' ');
        }
        buf.push_str(&nxt_sp.text);
      }
      let fin = match st.as_str() {
        "deva" => font_converter::decode_devanagari_visual(&buf, None),
        "velthuis_dvng" => font_converter::finalize_velthuis_dvng_text(&buf),
        "tamil" => font_converter::reorder_tamil_visual(&buf),
        "deva_tamil" => font_converter::reorder_tamil_visual(&font_converter::decode_devanagari_visual(&buf, None)),
        _ => buf,
      };
      pieces.push(fin);
      i += 1;
    }
    pieces.concat()
  }

  pub fn extract_pages(
    &mut self,
    start_page: usize,
    end_page: Option<usize>,
  ) -> Result<Vec<(usize, Vec<ContentStreamLine>)>, String> {
    let doc = lopdf::Document::load(&self.pdf_path).map_err(|e| e.to_string())?;
    self.ensure_scanned(&doc);
    let pages = doc.get_pages();
    let total = pages.len();
    let last = end_page.unwrap_or(total).min(total);
    let num = |o: &lopdf::Object| -> Option<f64> {
      match o {
        lopdf::Object::Integer(i) => Some(*i as f64),
        lopdf::Object::Real(f) => Some(*f),
        _ => None,
      }
    };
    let mut results = Vec::new();
    for pno in start_page.max(1)..=last {
      let Some(&pid) = pages.get(&(pno as u32)) else { continue };
      let mb = crate::pdf::get_page_box(&doc, pid, b"MediaBox").unwrap_or([0.0, 0.0, 595.0, 842.0]);
      let ph = (mb[3] - mb[1]).abs();
      let res_fonts = doc.get_page_fonts(pid).unwrap_or_default();
      let mut font_map_by_name: HashMap<String, FontEntry> = HashMap::new();
      for (rname, fdict) in res_fonts {
        let key_id = fdict
          .get(b"ToUnicode")
          .ok()
          .and_then(|o| o.as_reference().ok())
          .or_else(|| fdict.get(b"FontDescriptor").ok().and_then(|o| o.as_reference().ok()))
          .unwrap_or((fdict as *const _ as u32, 0));
        if let Some(entry) = self.fonts_by_xref.get(&key_id) {
          font_map_by_name.insert(String::from_utf8_lossy(&rname).into_owned(), entry.clone());
        }
      }
      let raw_bytes = doc.get_page_content(pid);
      let Ok(content) = lopdf::content::Content::decode(&raw_bytes) else {
        results.push((pno, Vec::new()));
        continue;
      };

      let mut ctm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
      let mut stack: Vec<([f64; 6], Option<String>, f64, f64)> = Vec::new();
      let mut cur_font: Option<String> = None;
      let mut cur_fs = 12.0f64;
      let mut tl = 0.0f64;
      let mut tm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
      let mut lm_x = 0.0f64;
      let mut lm_y = 0.0f64;
      let mut tm_x = 0.0f64;
      let mut raw_spans: Vec<ContentStreamSpan> = Vec::new();

      for op in &content.operations {
        match op.operator.as_str() {
          "q" => stack.push((ctm, cur_font.clone(), cur_fs, tl)),
          "Q" => {
            if let Some((c, f, fs, l)) = stack.pop() {
              ctm = c;
              cur_font = f;
              cur_fs = fs;
              tl = l;
            }
          }
          "cm" if op.operands.len() >= 6 => {
            if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
              num(&op.operands[0]), num(&op.operands[1]), num(&op.operands[2]),
              num(&op.operands[3]), num(&op.operands[4]), num(&op.operands[5]),
            ) {
              ctm = [
                a * ctm[0] + b * ctm[2], a * ctm[1] + b * ctm[3],
                c * ctm[0] + d * ctm[2], c * ctm[1] + d * ctm[3],
                e * ctm[0] + f * ctm[2] + ctm[4], e * ctm[1] + f * ctm[3] + ctm[5],
              ];
            }
          }
          "BT" => {
            tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
            lm_x = 0.0;
            lm_y = 0.0;
            tm_x = 0.0;
          }
          "Tf" if op.operands.len() >= 2 => {
            if let Ok(n) = op.operands[0].as_name() {
              cur_font = Some(String::from_utf8_lossy(n).into_owned());
            }
            if let Some(fs) = num(&op.operands[1]) {
              cur_fs = fs;
            }
          }
          "TL" if !op.operands.is_empty() => {
            if let Some(v) = num(&op.operands[0]) {
              tl = v;
            }
          }
          "Tm" if op.operands.len() >= 6 => {
            if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
              num(&op.operands[0]), num(&op.operands[1]), num(&op.operands[2]),
              num(&op.operands[3]), num(&op.operands[4]), num(&op.operands[5]),
            ) {
              tm = [a, b, c, d, e, f];
              lm_x = e;
              lm_y = f;
              tm_x = lm_x;
            }
          }
          "Td" | "TD" if op.operands.len() >= 2 => {
            if let (Some(tx), Some(ty)) = (num(&op.operands[0]), num(&op.operands[1])) {
              if op.operator == "TD" {
                tl = -ty;
              }
              lm_x += tx * tm[0] + ty * tm[2];
              lm_y += tx * tm[1] + ty * tm[3];
              tm_x = lm_x;
            }
          }
          "T*" => {
            lm_x += -tl * tm[2];
            lm_y += -tl * tm[3];
            tm_x = lm_x;
          }
          "Tj" | "TJ" | "'" | "\"" => {
            if op.operator == "'" || op.operator == "\"" {
              lm_x += -tl * tm[2];
              lm_y += -tl * tm[3];
              tm_x = lm_x;
            }
            let Some(ref fname) = cur_font else { continue };
            let Some(fe) = font_map_by_name.get(fname) else { continue };
            let tm_scale = (tm[0] * tm[0] + tm[1] * tm[1]).sqrt().max(0.01);
            let ctm_scale = (ctm[0] * ctm[0] + ctm[1] * ctm[1]).sqrt().max(0.01);
            let eff_fs = ((cur_fs * tm_scale * ctm_scale) * 10.0).round() / 10.0;
            let adv_fs = cur_fs * tm_scale;
            let is_bold = (fe.flags & 16) != 0 || fe.base_font.to_lowercase().contains("bold");
            let items: Vec<&lopdf::Object> = if op.operator == "TJ" {
              op.operands.first().and_then(|o| o.as_array().ok()).map(|a| a.iter().collect()).unwrap_or_default()
            } else {
              op.operands.last().into_iter().collect()
            };
            let seg_x = tm_x;
            let mut decoded_buf = String::new();
            for it in items {
              if let lopdf::Object::String(bytes, _) = it {
                if fe.is_two_byte {
                  for chunk in bytes.chunks_exact(2) {
                    let code = u16::from_be_bytes([chunk[0], chunk[1]]) as u32;
                    if let Some(s) = fe.cmap.get(&code) {
                      decoded_buf.push_str(s);
                    } else if let Some(ch) = char::from_u32(code) {
                      decoded_buf.push(ch);
                    }
                    let w = fe.widths.get(&code).copied().unwrap_or(500.0);
                    tm_x += (w / 1000.0) * adv_fs;
                  }
                } else {
                  for &b in bytes {
                    let code = b as u32;
                    if let Some(s) = fe.cmap.get(&code) {
                      decoded_buf.push_str(s);
                    } else {
                      decoded_buf.push_str(&decode_cp1252_byte(b));
                    }
                    let w = fe.widths.get(&code).copied().unwrap_or(500.0);
                    tm_x += (w / 1000.0) * adv_fs;
                  }
                }
              } else if let Some(kern) = num(it) {
                tm_x -= (kern / 1000.0) * adv_fs;
                if kern <= -220.0 && !decoded_buf.ends_with(' ') {
                  decoded_buf.push(' ');
                }
              }
            }
            if !decoded_buf.is_empty() {
              let final_txt = if let Some(known) = decode_known_font_span(&fe.base_font, &decoded_buf, fe.flags) {
                known
              } else if !fe.pua_map.is_empty() {
                font_converter::decode_devanagari_visual(&decoded_buf, Some(&fe.pua_map))
              } else {
                decoded_buf
              };
              let dx0 = seg_x - lm_x;
              let dx1 = tm_x - lm_x;
              let px0 = (lm_x + dx0 * (tm[0] / tm_scale)) * ctm[0] + lm_y * ctm[2] + ctm[4];
              let py0 = ph - ((lm_x + dx0 * (tm[0] / tm_scale)) * ctm[1] + lm_y * ctm[3] + ctm[5]);
              let px1 = (lm_x + dx1 * (tm[0] / tm_scale)) * ctm[0] + lm_y * ctm[2] + ctm[4];
              raw_spans.push(ContentStreamSpan {
                y: (py0 * 100.0).round() / 100.0,
                x: (px0 * 100.0).round() / 100.0,
                size: eff_fs,
                script: fe.script.clone(),
                text: final_txt,
                x_end: (px1 * 100.0).round() / 100.0,
                is_bold,
                is_superscript: false,
                font_name: fe.base_font.clone(),
              });
            }
          }
          _ => {}
        }
      }

      raw_spans.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap().then(a.x.partial_cmp(&b.x).unwrap()));
      let deduped = self.dedup_overprints(raw_spans);
      let mut groups: Vec<Vec<ContentStreamSpan>> = Vec::new();
      for sp in deduped {
        if let Some(last_g) = groups.last_mut() {
          if (sp.y - last_g[0].y).abs() <= self.y_tolerance {
            last_g.push(sp);
            continue;
          }
        }
        groups.push(vec![sp]);
      }
      let mut lines = Vec::new();
      for mut g in groups {
        g.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        let txt = self.finalize_line_spans(&g);
        if !txt.trim().is_empty() {
          lines.push(ContentStreamLine {
            y: g[0].y,
            spans: g,
            text: txt,
          });
        }
      }
      results.push((pno, lines));
    }
    Ok(results)
  }
}

pub struct PdfFontExtractor {
  pub pdf_path: std::path::PathBuf,
  pub extra_font_dirs: Vec<String>,
  pub merge_same_y_tolerance: Option<f64>,
}

impl PdfFontExtractor {
  pub fn new(
    pdf_path: &std::path::Path,
    extra_font_dirs: &[&str],
    merge_same_y_tolerance: Option<f64>,
  ) -> Self {
    Self {
      pdf_path: pdf_path.to_path_buf(),
      extra_font_dirs: extra_font_dirs.iter().map(|s| s.to_string()).collect(),
      merge_same_y_tolerance,
    }
  }

  pub fn extract_pages(
    &self,
    start_page: usize,
    end_page: Option<usize>,
  ) -> Result<Vec<(usize, Vec<ExtractedLine>)>, String> {
    let dirs: Vec<&str> = self.extra_font_dirs.iter().map(|s| s.as_str()).collect();
    let mut cs = PdfContentStreamExtractor::new(
      &self.pdf_path,
      &[],
      &dirs,
      self.merge_same_y_tolerance.unwrap_or(4.0),
      true,
    );
    let cs_pages = cs.extract_pages(start_page, end_page)?;
    let mut out = Vec::with_capacity(cs_pages.len());
    for (pno, lines) in cs_pages {
      let mut elines = Vec::with_capacity(lines.len());
      for ln in lines {
        let mut x0 = f64::INFINITY;
        let mut x1 = f64::NEG_INFINITY;
        let mut max_sz = 0.0f64;
        let mut spans = Vec::with_capacity(ln.spans.len());
        for sp in ln.spans {
          x0 = x0.min(sp.x);
          x1 = x1.max(sp.x_end);
          max_sz = max_sz.max(sp.size);
          spans.push(ExtractedSpan {
            font: sp.font_name,
            size: sp.size,
            flags: if sp.is_bold { 16 } else { 0 },
            text: sp.text,
            bbox: [sp.x, sp.y - sp.size, sp.x_end, sp.y],
          });
        }
        elines.push(ExtractedLine {
          text: ln.text,
          bbox: [x0, ln.y - max_sz, x1, ln.y],
          spans,
        });
      }
      out.push((pno, elines));
    }
    Ok(out)
  }

  pub fn extract_text(
    &self,
    start_page: usize,
    end_page: Option<usize>,
    page_separator: &str,
  ) -> Result<String, String> {
    let pages = self.extract_pages(start_page, end_page)?;
    let parts: Vec<String> = pages
      .into_iter()
      .map(|(_, lines)| {
        lines
          .into_iter()
          .map(|l| l.text.trim_end().to_string())
          .collect::<Vec<_>>()
          .join("\n")
      })
      .collect();
    Ok(parts.join(page_separator))
  }
}

/// Options for pure-Rust RTF extraction, matching `xpdf-rtf` (`pdftortf`).
#[derive(Clone, Debug)]
pub struct PdfRtfOptions {
  pub start_page: usize,
  pub end_page: Option<usize>,
  /// Strip 6-letter PDF subset prefixes (`ABCDEF+Font` -> `Font`), like `pdftortf -tfn`.
  pub trim_font_name: bool,
  /// Emit raw char codes / glyph IDs instead of Unicode (for OpenType GID fonts).
  pub text_as_glyph_ids: bool,
  /// Font-name prefixes that always emit glyph IDs even when `text_as_glyph_ids` is false (`-cfg gidFonts.cfg`).
  pub gid_fonts: Vec<String>,
  /// Offset added to 8-bit char codes when `text_as_glyph_ids` is active (`0x4000`).
  pub tj_char_offset: u32,
  /// Page-break separator between PDF pages (`\\page` by default).
  pub page_breaks: bool,
}

impl Default for PdfRtfOptions {
  fn default() -> Self {
    Self {
      start_page: 1,
      end_page: None,
      trim_font_name: true,
      text_as_glyph_ids: false,
      gid_fonts: Vec::new(),
      tj_char_offset: font_converter::TJ_STRING_CHAR_VAL_OFFSET,
      page_breaks: true,
    }
  }
}

fn push_rtf_unicode_text(out: &mut String, text: &str) {
  for ch in text.chars() {
    let cp = ch as u32;
    if cp <= 0xFFFF {
      out.push_str(&format!("\\u{cp}?"));
    } else {
      let mut units = [0u16; 2];
      for u in ch.encode_utf16(&mut units) {
        let signed = *u as i16;
        out.push_str(&format!("\\u{signed}?"));
      }
    }
  }
}

fn format_font_rtf_lines(
  lines: &[ExtractedLine],
  opts: &PdfRtfOptions,
  font_ids: &mut std::collections::BTreeMap<String, usize>,
  next_id: &mut usize,
  prev_fid: &mut usize,
  prev_fs: &mut usize,
) -> String {
  let mut body = String::new();
  for line in lines {
    for sp in &line.spans {
      let raw_name = if opts.trim_font_name {
        font_converter::strip_subset_prefix(&sp.font).to_string()
      } else {
        sp.font.clone()
      };
      let fname = if raw_name.is_empty() {
        "Unknown".to_string()
      } else {
        raw_name
      };
      let fid = *font_ids.entry(fname.clone()).or_insert_with(|| {
        let id = *next_id;
        *next_id += 1;
        id
      });
      let fs = ((sp.size * 2.0).round() as usize).max(2);
      let is_bold = sp.is_bold() || (36..=40).contains(&fs);
      let is_italic = fname.to_lowercase().contains("italic");
      if fid != *prev_fid {
        let b_tag = if is_bold { "\\b1" } else { "\\b0" };
        let i_tag = if is_italic { "\\i1" } else { "\\i0" };
        body.push_str(&format!("\\f{fid}{b_tag}{i_tag}\\fs{fs} "));
        *prev_fid = fid;
        *prev_fs = fs;
      } else if fs != *prev_fs {
        let b_extra = if is_bold { "\\b1" } else { "" };
        body.push_str(&format!("\\fs{fs}{b_extra} "));
        *prev_fs = fs;
      }
      push_rtf_unicode_text(&mut body, &sp.text);
    }
    body.push_str("\n\\par ");
  }
  body
}

/// Extract a PDF into `pdftortf`-compatible RTF (`{\rtf1...{\fonttbl...}...\fN...\u...?...\par }`).
/// Notice raw-byte fonts stay un-converted in the RTF so multi-font RTF processors (such as
/// `font_converter::decode_rtf` or BhashaTrans) can convert per font run.
pub fn extract_pdf_rtf(pdf_path: &std::path::Path, opts: &PdfRtfOptions) -> Result<String, String> {
  let doc = lopdf::Document::load(pdf_path).map_err(|e| e.to_string())?;
  let pages = doc.get_pages();
  let total = pages.len();
  let start = opts.start_page.max(1);
  let last = opts.end_page.unwrap_or(total).min(total);
  let num = |o: &lopdf::Object| -> Option<f64> {
    match o {
      lopdf::Object::Integer(i) => Some(*i as f64),
      lopdf::Object::Real(f) => Some(*f),
      _ => None,
    }
  };
  let gid_prefixes: Vec<String> = opts.gid_fonts.iter().map(|s| s.to_lowercase()).collect();

  // Build per-font raw decoders (without running legacy font_converter string conversion,
  // preserving font-encoded codepoints per run in the RTF just like pdftortf).
  let mut font_map_all: HashMap<lopdf::ObjectId, (String, HashMap<u32, String>, HashMap<u32, f64>, bool, i32)> = HashMap::new();
  for &pid in pages.values() {
    let Ok(res_fonts) = doc.get_page_fonts(pid) else { continue };
    for fdict in res_fonts.values() {
      let key_id = fdict
        .get(b"ToUnicode")
        .ok()
        .and_then(|o| o.as_reference().ok())
        .or_else(|| fdict.get(b"FontDescriptor").ok().and_then(|o| o.as_reference().ok()))
        .unwrap_or((fdict as *const _ as u32, 0));
      if font_map_all.contains_key(&key_id) {
        continue;
      }
      let bf = fdict
        .get(b"BaseFont")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
      let subtype = fdict
        .get(b"Subtype")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
      let enc_name = fdict
        .get(b"Encoding")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
      let is_two_byte = subtype == "Type0" && enc_name.contains("Identity");
      let widths = parse_widths_from_dict(&doc, fdict);
      let c2d = parse_encoding_diffs_from_dict(&doc, fdict);
      let mut cmap = read_tounicode_map(&doc, fdict);
      let flags = read_font_flags(&doc, fdict);
      for (c, dn) in &c2d {
        if !cmap.contains_key(c) {
          let base_dn = font_converter::strip_glyph_variant_suffix(dn);
          if let Some(b) = adobe_basic_glyph(dn).or_else(|| adobe_basic_glyph(base_dn)) {
            cmap.insert(*c, b.to_string());
          } else if base_dn.len() == 1 && base_dn.is_ascii() {
            cmap.insert(*c, base_dn.to_string());
          } else if let Some(u) = decode_adobe_uni_glyph_name(dn) {
            cmap.insert(*c, u);
          }
        }
      }
      font_map_all.insert(key_id, (bf, cmap, widths, is_two_byte, flags));
    }
  }

  let mut font_ids: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
  let mut next_id = 1usize;
  let mut prev_fid = usize::MAX;
  let mut prev_fs = 0usize;
  let mut body = String::new();

  for pno in start..=last {
    let Some(&pid) = pages.get(&(pno as u32)) else { continue };
    let mb = crate::pdf::get_page_box(&doc, pid, b"MediaBox").unwrap_or([0.0, 0.0, 595.0, 842.0]);
    let ph = (mb[3] - mb[1]).abs();
    let res_fonts = doc.get_page_fonts(pid).unwrap_or_default();
    let mut page_fonts: HashMap<String, (String, HashMap<u32, String>, HashMap<u32, f64>, bool, i32)> = HashMap::new();
    for (rname, fdict) in res_fonts {
      let key_id = fdict
        .get(b"ToUnicode")
        .ok()
        .and_then(|o| o.as_reference().ok())
        .or_else(|| fdict.get(b"FontDescriptor").ok().and_then(|o| o.as_reference().ok()))
        .unwrap_or((fdict as *const _ as u32, 0));
      if let Some(entry) = font_map_all.get(&key_id) {
        page_fonts.insert(String::from_utf8_lossy(&rname).into_owned(), entry.clone());
      }
    }
    let raw_bytes = doc.get_page_content(pid);
    let Ok(content) = lopdf::content::Content::decode(&raw_bytes) else { continue };

    let mut ctm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut stack: Vec<([f64; 6], Option<String>, f64, f64)> = Vec::new();
    let mut cur_font: Option<String> = None;
    let mut cur_fs = 12.0f64;
    let mut tl = 0.0f64;
    let mut tm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut lm_x = 0.0f64;
    let mut lm_y = 0.0f64;
    let mut tm_x = 0.0f64;
    let mut spans: Vec<ExtractedSpan> = Vec::new();

    for op in &content.operations {
      match op.operator.as_str() {
        "q" => stack.push((ctm, cur_font.clone(), cur_fs, tl)),
        "Q" => {
          if let Some((c, f, fs, l)) = stack.pop() {
            ctm = c;
            cur_font = f;
            cur_fs = fs;
            tl = l;
          }
        }
        "cm" if op.operands.len() >= 6 => {
          if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
            num(&op.operands[0]), num(&op.operands[1]), num(&op.operands[2]),
            num(&op.operands[3]), num(&op.operands[4]), num(&op.operands[5]),
          ) {
            ctm = [
              a * ctm[0] + b * ctm[2], a * ctm[1] + b * ctm[3],
              c * ctm[0] + d * ctm[2], c * ctm[1] + d * ctm[3],
              e * ctm[0] + f * ctm[2] + ctm[4], e * ctm[1] + f * ctm[3] + ctm[5],
            ];
          }
        }
        "BT" => {
          tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
          lm_x = 0.0;
          lm_y = 0.0;
          tm_x = 0.0;
        }
        "Tf" if op.operands.len() >= 2 => {
          if let Ok(fn_b) = op.operands[0].as_name() {
            cur_font = Some(String::from_utf8_lossy(fn_b).into_owned());
          }
          if let Some(s) = num(&op.operands[1]) {
            cur_fs = s;
          }
        }
        "TL" if !op.operands.is_empty() => {
          if let Some(l) = num(&op.operands[0]) {
            tl = l;
          }
        }
        "Tm" if op.operands.len() >= 6 => {
          if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
            num(&op.operands[0]), num(&op.operands[1]), num(&op.operands[2]),
            num(&op.operands[3]), num(&op.operands[4]), num(&op.operands[5]),
          ) {
            tm = [a, b, c, d, e, f];
            lm_x = e;
            lm_y = f;
            tm_x = e;
          }
        }
        "Td" | "TD" if op.operands.len() >= 2 => {
          if let (Some(tx), Some(ty)) = (num(&op.operands[0]), num(&op.operands[1])) {
            if op.operator == "TD" {
              tl = -ty;
            }
            lm_x += tx * tm[0] + ty * tm[2];
            lm_y += tx * tm[1] + ty * tm[3];
            tm_x = lm_x;
          }
        }
        "T*" => {
          lm_x += -tl * tm[2];
          lm_y += -tl * tm[3];
          tm_x = lm_x;
        }
        "Tj" | "TJ" | "'" | "\"" => {
          if op.operator == "'" || op.operator == "\"" {
            lm_x += -tl * tm[2];
            lm_y += -tl * tm[3];
            tm_x = lm_x;
          }
          let Some(ref fname) = cur_font else { continue };
          let Some((base_font, cmap, widths, is_two_byte, flags)) = page_fonts.get(fname) else { continue };
          let stripped_low = font_converter::strip_subset_prefix(base_font).to_lowercase();
          let use_gids = opts.text_as_glyph_ids
            || gid_prefixes.iter().any(|p| stripped_low.starts_with(p));
          let tm_scale = (tm[0] * tm[0] + tm[1] * tm[1]).sqrt().max(0.01);
          let ctm_scale = (ctm[0] * ctm[0] + ctm[1] * ctm[1]).sqrt().max(0.01);
          let eff_fs = ((cur_fs * tm_scale * ctm_scale) * 10.0).round() / 10.0;
          let adv_fs = cur_fs * tm_scale;
          let items: Vec<&lopdf::Object> = if op.operator == "TJ" {
            op.operands.first().and_then(|o| o.as_array().ok()).map(|a| a.iter().collect()).unwrap_or_default()
          } else {
            op.operands.last().into_iter().collect()
          };
          let seg_x = tm_x;
          let mut buf = String::new();
          for it in items {
            if let lopdf::Object::String(bytes, _) = it {
              if *is_two_byte {
                for chunk in bytes.chunks_exact(2) {
                  let code = u16::from_be_bytes([chunk[0], chunk[1]]) as u32;
                  if use_gids {
                    if let Some(ch) = char::from_u32(code) {
                      buf.push(ch);
                    }
                  } else if let Some(s) = cmap.get(&code) {
                    buf.push_str(s);
                  } else if let Some(ch) = char::from_u32(code) {
                    buf.push(ch);
                  }
                  let w = widths.get(&code).copied().unwrap_or(500.0);
                  tm_x += (w / 1000.0) * adv_fs;
                }
              } else {
                for &b in bytes {
                  let code = b as u32;
                  if use_gids {
                    if let Some(ch) = char::from_u32(code + opts.tj_char_offset) {
                      buf.push(ch);
                    }
                  } else if let Some(s) = cmap.get(&code) {
                    buf.push_str(s);
                  } else {
                    buf.push_str(&decode_cp1252_byte(b));
                  }
                  let w = widths.get(&code).copied().unwrap_or(500.0);
                  tm_x += (w / 1000.0) * adv_fs;
                }
              }
            } else if let Some(kern) = num(it) {
              tm_x -= (kern / 1000.0) * adv_fs;
              if kern <= -220.0 && !buf.ends_with(' ') {
                buf.push(' ');
              }
            }
          }
          if !buf.is_empty() {
            let dx0 = seg_x - lm_x;
            let dx1 = tm_x - lm_x;
            let px0 = (lm_x + dx0 * (tm[0] / tm_scale)) * ctm[0] + lm_y * ctm[2] + ctm[4];
            let py0 = ph - ((lm_x + dx0 * (tm[0] / tm_scale)) * ctm[1] + lm_y * ctm[3] + ctm[5]);
            let px1 = (lm_x + dx1 * (tm[0] / tm_scale)) * ctm[0] + lm_y * ctm[2] + ctm[4];
            spans.push(ExtractedSpan {
              font: base_font.clone(),
              size: eff_fs,
              flags: *flags,
              text: buf,
              bbox: [px0, py0 - eff_fs, px1, py0],
            });
          }
        }
        _ => {}
      }
    }

    let mut groups: Vec<Vec<ExtractedSpan>> = Vec::new();
    for sp in spans {
      if let Some(last_g) = groups.last_mut() {
        let same_line = (sp.bbox[3] - last_g[0].bbox[3]).abs() <= 2.0;
        let backward_x = sp.bbox[0] < last_g.last().unwrap().bbox[0] - 1.0 * sp.size;
        if same_line && !backward_x {
          last_g.push(sp);
          continue;
        }
      }
      groups.push(vec![sp]);
    }
    let lines: Vec<ExtractedLine> = groups
      .into_iter()
      .map(|g| {
        let text = g.iter().map(|s| s.text.as_str()).collect::<String>();
        let x0 = g.iter().map(|s| s.bbox[0]).fold(f64::INFINITY, f64::min);
        let y0 = g.iter().map(|s| s.bbox[1]).fold(f64::INFINITY, f64::min);
        let x1 = g.iter().map(|s| s.bbox[2]).fold(f64::NEG_INFINITY, f64::max);
        let y1 = g.iter().map(|s| s.bbox[3]).fold(f64::NEG_INFINITY, f64::max);
        ExtractedLine { text, bbox: [x0, y0, x1, y1], spans: g }
      })
      .collect();
    body.push_str(&format_font_rtf_lines(&lines, opts, &mut font_ids, &mut next_id, &mut prev_fid, &mut prev_fs));
    if opts.page_breaks && pno < last {
      body.push_str("\\page ");
    }
  }

  let mut fonttbl = String::from("{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{\\fonttbl\n");
  let mut by_id: Vec<(usize, String)> = font_ids.into_iter().map(|(name, id)| (id, name)).collect();
  by_id.sort_by_key(|(id, _)| *id);
  for (id, name) in by_id {
    fonttbl.push_str(&format!("{{\\f{id}\\fmodern\\fcharset1 {name};}}\n"));
  }
  fonttbl.push_str("}\n\\par \\fs24\\uc1");
  fonttbl.push_str(&body);
  fonttbl.push('}');
  Ok(fonttbl)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn decode_known_font_span_dispatches_to_font_converter() {
    assert_eq!(
      decode_known_font_span("ABCDEF+KrutiDev010", "Jherh", 0).as_deref(),
      Some("श्रीमती")
    );
    assert_eq!(
      decode_known_font_span("BCLJQS+SaiIndira,Bold", "ÓýÛ¨Ã", 0).as_deref(),
      Some("முன்னுரை")
    );
    assert_eq!(
      decode_known_font_span("Priyaanka", "l'", 0).as_deref(),
      Some("శ్రీః")
    );
    assert_eq!(
      decode_known_font_span("NeoNatrajMedium", "TÀ‹sçzœÌæTÀÒmªîÁ®uªuo", 0).as_deref(),
      Some("ग्रन्थोपसंग्रहणमूल्यमिति")
    );
    assert!(is_decodable_font_name("NeoNatrajMedium"));
    assert!(is_decodable_font_name("BRH Devanagari"));
    assert_eq!(decode_known_font_span("TimesNewRoman", "hello", 0), None);
  }

  #[test]
  fn differences_suffix_and_gid_name_helpers() {
    assert_eq!(font_converter::parse_glyph_id_name("/G46._"), Some(46));
    assert_eq!(font_converter::parse_glyph_id_name("/g3"), Some(3));
    assert_eq!(decode_adobe_uni_glyph_name("uni0938.ss01").as_deref(), Some("स"));
    assert_eq!(decode_adobe_uni_glyph_name("u0965").as_deref(), Some("॥"));
    assert!(parse_tounicode_cmap("beginbfchar\n<01> <0000>\n<02> <0938>\nendbfchar").get(&1).is_none());
  }

  #[test]
  fn rtf_roundtrip_with_font_converter() {
    let lines = vec![ExtractedLine {
      text: "Jherh".to_string(),
      bbox: [0.0, 0.0, 10.0, 12.0],
      spans: vec![ExtractedSpan {
        font: "ABCDEF+KrutiDev010".to_string(),
        size: 12.0,
        flags: 0,
        text: "Jherh".to_string(),
        bbox: [0.0, 0.0, 10.0, 12.0],
      }],
    }];
    let opts = PdfRtfOptions::default();
    let mut font_ids = std::collections::BTreeMap::new();
    let mut next_id = 1usize;
    let mut prev_fid = usize::MAX;
    let mut prev_fs = 0usize;
    let body = format_font_rtf_lines(&lines, &opts, &mut font_ids, &mut next_id, &mut prev_fid, &mut prev_fs);
    let rtf = format!(
      "{{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{{\\fonttbl\n{{\\f1\\fmodern\\fcharset1 {};}}\n}}\n\\par \\fs24\\uc1{body}}}",
      font_ids.keys().next().unwrap()
    );
    let decoded = font_converter::decode_rtf(&rtf, &font_converter::RtfDecodeOptions::default());
    assert_eq!(decoded.trim(), "श्रीमती");
  }

  #[test]
  fn stitch_drop_caps_same_and_second_line_baselines() {
    let mk_line = |text: &str, x0: f64, y0: f64, x1: f64, y1: f64, size: f64| LineData {
      text: text.to_string(),
      bbox: (x0, y0, x1, y1),
      spans: vec![SpanData {
        font: "Times".to_string(),
        size,
        flags: 0,
        text: text.to_string(),
        bbox: (x0, y0, x1, y1),
      }],
    };
    // Case 1: drop-cap placed on 2nd-line baseline (below line 1 in y-order)
    let lines = vec![
      mk_line("he king spoke thus to Bhishma", 72.0, 100.0, 260.0, 112.0, 11.0),
      mk_line("T", 50.0, 100.0, 68.0, 126.0, 24.0),
      mk_line("and the elders listened silently.", 72.0, 115.0, 260.0, 127.0, 11.0),
      mk_line("I", 50.0, 200.0, 56.0, 212.0, 11.0), // normal-sized Roman numeral, should NOT stitch
      mk_line("Chapter One", 50.0, 220.0, 120.0, 232.0, 12.0),
    ];
    let stitched = stitch_drop_caps_data(&lines, 1.35, 22.0);
    assert_eq!(stitched.len(), 4);
    assert_eq!(stitched[0].text, "The king spoke thus to Bhishma");
    assert_eq!(stitched[1].text, "and the elders listened silently.");
    assert_eq!(stitched[2].text, "I");
    assert_eq!(stitched[3].text, "Chapter One");
  }

  #[test]
  fn parse_pdftotext_bbox_layout_and_stitch() {
    let xml = r#"<pdf><page width="595" height="842"><flow><block>
      <line xMin="50" yMin="100" xMax="66" yMax="124"><word xMin="50" yMin="100" xMax="66" yMax="124">I</word></line>
      <line xMin="70" yMin="100" xMax="200" yMax="111"><word xMin="70" yMin="100" xMax="78" yMax="111">n</word><word xMin="82" yMin="100" xMax="120" yMax="111">ancient</word><word xMin="124" yMin="100" xMax="160" yMax="111">times</word></line>
    </block></flow></page></pdf>"#;
    let pages = parse_pdftotext_bbox_layout(xml);
    assert_eq!(pages.len(), 1);
    let stitched = stitch_drop_caps_data(&pages[0], 1.35, 22.0);
    assert_eq!(stitched.len(), 1);
    assert_eq!(stitched[0].text, "In ancient times");
  }
}
