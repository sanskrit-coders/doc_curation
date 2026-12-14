use fancy_regex::Regex as FRegex;
use std::sync::OnceLock;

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

/// Dispatch a span's text directly through `font_converter` (or
/// `decode_south_asia_roman`) for known legacy font families that do not
/// require per-PDF page state (`shree_dev7`, `neo_devanagari`,
/// `egrantamil`, anonymous PS fonts, and PUA-map fallback remain in the
/// caller).
pub fn decode_known_font_span(font_name: &str, text: &str, flags: i32) -> Option<String> {
  if text.is_empty() {
    return Some(String::new());
  }
  use font_converter as fc;
  let fam_low = font_name.to_lowercase();

  if fc::matches_font_family(font_name, fc::KRUTIDEV_FONT_FAMILIES, &[]) {
    return Some(fc::kru2uni(text));
  }
  if fc::matches_font_family(font_name, fc::DV_TT_FONT_FAMILIES, &["advtt"]) {
    return Some(fc::decode_dv_tt(text, fam_low.contains("vedic")));
  }
  if fc::matches_font_family(font_name, fc::SD_TT_FONT_FAMILIES, &[]) {
    let st = text.trim();
    let st_len = st.chars().count();
    let all_sd = st.chars().all(|ch| {
      let cs = ch.to_string();
      fc::SD_TT_CHAR_MAP.iter().any(|&(k, _)| k == cs)
    });
    let is_short_supplement = st_len <= 2 && (fam_low.contains("normal") || all_sd);
    return Some(fc::decode_sd_tt(text, !is_short_supplement));
  }
  if fc::matches_font_family(font_name, fc::SANSKRIT98_FONT_FAMILIES, &[]) {
    return Some(fc::decode_sanskrit99(text, true, true));
  }
  if fc::matches_font_family(font_name, fc::SANSKRIT99_FONT_FAMILIES, &[]) {
    return Some(fc::decode_sanskrit99(text, false, true));
  }
  if fc::matches_font_family(font_name, fc::APS_DV_FONT_FAMILIES, &[]) {
    return Some(fc::decode_aps_dv(text, false));
  }
  if fc::matches_font_family(font_name, fc::WALKMAN_CHANAKYA_FONT_FAMILIES, &[]) {
    return Some(fc::decode_walkman_chanakya(text, false));
  }
  if fc::matches_font_family(font_name, fc::ANU_TELUGU_FONT_FAMILIES, &[]) {
    return Some(fc::decode_anu_telugu(text));
  }
  if fc::matches_font_family(
    font_name,
    fc::CHANAKYA_FONT_FAMILIES,
    &["walkman", "bbtuni", "dv-", "dv1-", "neonatraj"],
  ) {
    return Some(fc::decode_chanakya(text, false));
  }
  if fc::matches_font_family(font_name, fc::BALARAM_FONT_FAMILIES, &[]) {
    return Some(fc::decode_balaram_iast(text));
  }
  if fc::matches_font_family(font_name, &["southasiaroman"], &[]) {
    return Some(decode_south_asia_roman(text));
  }
  if fc::matches_font_family(font_name, fc::SHUSHA_FONT_FAMILIES, &[]) {
    return Some(fc::decode_shusha(text, false));
  }
  if fc::matches_font_family(font_name, fc::ADHAWIN_FONT_FAMILIES, &[]) {
    return Some(fc::decode_adhawin_tamil(text));
  }
  if fc::matches_font_family(font_name, fc::TM_TT_FONT_FAMILIES, &[]) {
    return Some(fc::decode_tm_tt_tamil(text));
  }
  if fc::matches_font_family(font_name, fc::BAMINI_FONT_FAMILIES, &[]) {
    return Some(fc::decode_bamini_tamil(text, fam_low.contains("divya")));
  }
  if fc::matches_font_family(font_name, fc::VANAVIL_FONT_FAMILIES, &[]) {
    return Some(fc::decode_vanavil_tamil(text));
  }
  if fc::matches_font_family(font_name, fc::SUNTOMMY_FONT_FAMILIES, &[]) {
    return Some(fc::decode_suntommy_tamil(text));
  }
  if fc::matches_font_family(font_name, fc::MYLAI_SRI_FONT_FAMILIES, &[]) {
    return Some(fc::decode_mylai_sri_tamil(text));
  }
  if fc::matches_font_family(font_name, fc::INAI_FONT_FAMILIES, &[]) {
    return Some(fc::decode_inai_tamil(text, (flags & 4) != 0, true));
  }
  if fc::matches_font_family(font_name, fc::TAM_FONT_FAMILIES, &[]) {
    return Some(fc::decode_tam_tamil(text));
  }

  let low_font = fc::strip_subset_prefix(font_name).to_lowercase().replace(' ', "");
  if low_font.contains("arialunicode") {
    let has_deva_gid = text.chars().any(|c| {
      let cs = c.to_string();
      fc::ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP.iter().any(|&(k, _)| k == cs)
    });
    if has_deva_gid {
      return Some(fc::decode_arial_unicode_devanagari(text));
    }
    let has_tamil = text.chars().any(|c| {
      ('\u{0b80}'..='\u{0bff}').contains(&c) || {
        let cs = c.to_string();
        fc::ARIAL_UNICODE_TAMIL_GLYPH_MAP.iter().any(|&(k, _)| k == cs)
      }
    });
    if has_tamil {
      return Some(fc::decode_arial_unicode_tamil(text));
    }
  }
  if low_font.contains("latha") {
    let has_tamil = text.chars().any(|c| {
      ('\u{0b80}'..='\u{0bff}').contains(&c) || {
        let cs = c.to_string();
        fc::LATHA_PDF_LIGATURE_MAP.iter().any(|&(k, _)| k == cs)
      }
    });
    if has_tamil {
      return Some(fc::decode_latha_pdf_tamil(text));
    }
  }
  None
}

#[cfg(test)]
mod tests {
  use super::decode_known_font_span;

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
    assert_eq!(decode_known_font_span("TimesNewRoman", "hello", 0), None);
  }
}
