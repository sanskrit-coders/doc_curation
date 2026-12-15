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
