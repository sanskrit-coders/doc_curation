use fancy_regex::Regex as FRegex;
use std::sync::OnceLock;

fn re_speaker() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"(?:उवाच|ोवाच|ुवाच|ऊचुः|ऊचतुः)\s*[-–—:।]*$").unwrap())
}
fn re_colophon() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"^(?:इति[\s\-।]|समाप्तो|द्वितीयपाद|\[\[द्वितीयपाद|सर्वं\s*श्रीकृष्णार्पणमस्तु)|नाम\s*.*ध्यायः[\]\s।॥]*$").unwrap())
}
fn re_trailing_half_verse() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"([।॥]+)\s*([0-9०-९]+)\s*(?:[।.]\s*[5५]|1/2|½)\s*[।॥!]*\s*$").unwrap())
}
fn re_trailing_verse_num() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"([।॥]+)\s*!?\s*([0-9०-९]+)\s*[।॥!]*\s*$").unwrap())
}
fn re_trailing_bare_num() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"(?<=\S)\s+([0-9०-९]{1,3})\s*$").unwrap())
}
fn re_multi_space() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"[ \t]+").unwrap())
}
fn re_fn_def_line() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"^\[\^(\d+)\]:").unwrap())
}
fn re_fn_call_inline() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\[\^(\d+)\](?!:)").unwrap())
}
fn re_ordinal_newline() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"(\d+)\n\n(st|nd|rd|th)\n\n").unwrap())
}
fn re_ordinal_punct() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"(\d+)\n\n(st|nd|rd|th)([,.;:)])").unwrap())
}
fn re_nl3() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\n{3,}").unwrap())
}

const VISARGA_COMPOUND_PREFIXES: &[&str] = &[
  "दुः", "निः", "बहिः", "अन्तः", "पुनः", "चतुः", "स्वः", "प्रातः",
  "मनः", "तपः", "यशः", "शिरः", "उरः", "नभः", "तेजः", "रजः", "तमः",
  "अधः", "पुरः", "आविः", "प्रादुः", "हविः", "ज्योतिः", "आयुः", "चक्षुः",
  "वपुः", "धनुः", "सद्यः", "श्रेयः", "नमः", "वयः", "सरः", "पयः", "छन्दः",
];
const TITLE_NUM_GUARD_KEYWORDS: &[&str] = &["अध्याय", "कथन", "आराधन", "निरूपण", "गमन", "पाद"];

fn is_deva_letter(c: char) -> bool {
  ('\u{0904}'..='\u{0939}').contains(&c) || c == 'ॐ'
}

pub fn escape_markdown_asterisks(line: &str) -> String {
  if !line.contains('*') { return line.to_string(); }
  line.replace('*', r"\*")
}

pub fn fix_missing_visarga_space(line: &str) -> String {
  let chars: Vec<char> = line.chars().collect();
  let mut out = String::with_capacity(line.len() + 8);
  for (i, &ch) in chars.iter().enumerate() {
    out.push(ch);
    if ch == 'ः' && i + 1 < chars.len() && is_deva_letter(chars[i + 1]) {
      let before: String = chars[..=i].iter().collect();
      if let Some(open_pos) = before.rfind("[[") {
        if before.rfind("]]").map_or(true, |close_pos| open_pos > close_pos) {
          continue;
        }
      }
      if VISARGA_COMPOUND_PREFIXES.iter().any(|p| before.ends_with(p)) {
        continue;
      }
      out.push(' ');
    }
  }
  out
}

fn to_devanagari_digits(s: &str) -> String {
  s.chars().map(|c| match c {
    '0' => '०', '1' => '१', '2' => '२', '3' => '३', '4' => '४',
    '5' => '५', '6' => '६', '7' => '७', '8' => '८', '9' => '९',
    _ => c,
  }).collect()
}

pub fn is_speaker_line(line: &str) -> bool {
  let s = line.trim();
  let char_len = s.chars().count();
  if char_len >= 48 { return false; }
  // "।" not in s[:-1]
  let chars: Vec<char> = s.chars().collect();
  if chars.len() > 1 {
    let init: String = chars[..chars.len()-1].iter().collect();
    if init.contains('।') { return false; }
  }
  re_speaker().is_match(s).unwrap_or(false)
}

pub fn is_colophon_line(line: &str) -> bool {
  re_colophon().is_match(line.trim()).unwrap_or(false)
}

pub fn normalize_devanagari_verse_line(
  text: &str,
  normalize_eyelash_ra: bool,
  escape_asterisks: bool,
  add_visarga_spaces: bool,
  normalize_verse_numbers: bool,
) -> (String, bool) {
  let mut s = re_multi_space().replace_all(text.trim(), " ").to_string();
  if s.is_empty() || s == "]" {
    return (String::new(), false);
  }
  // fullmatch r"\*{5,}"
  if !s.is_empty() && s.chars().all(|c| c == '*') && s.chars().count() >= 5 {
    return (String::new(), false);
  }
  if normalize_eyelash_ra && s.contains('\u{0931}') {
    s = s.replace('\u{0931}', "र");
  }
  if escape_asterisks {
    s = escape_markdown_asterisks(&s);
  }
  if add_visarga_spaces {
    s = fix_missing_visarga_space(&s);
  }
  if normalize_verse_numbers {
    if let Ok(Some(caps)) = re_trailing_half_verse().captures(&s) {
      let m = caps.get(0).unwrap();
      let num = caps.get(2).map(|x| x.as_str()).unwrap_or("");
      let num_deva = to_devanagari_digits(num);
      let prefix = s[..m.start()].trim_end().to_string();
      return (format!("{} ॥ {}½ ॥", prefix, num_deva), true);
    }
    if let Ok(Some(caps)) = re_trailing_verse_num().captures(&s) {
      let m = caps.get(0).unwrap();
      let num = caps.get(2).map(|x| x.as_str()).unwrap_or("");
      let num_deva = to_devanagari_digits(num);
      let prefix = s[..m.start()].trim_end().to_string();
      return (format!("{} ॥ {} ॥", prefix, num_deva), true);
    }
    if let Ok(Some(caps)) = re_trailing_bare_num().captures(&s) {
      if !TITLE_NUM_GUARD_KEYWORDS.iter().any(|k| s.contains(k)) {
        let m = caps.get(0).unwrap();
        let num = caps.get(1).map(|x| x.as_str()).unwrap_or("");
        let num_deva = to_devanagari_digits(num);
        let prefix = s[..m.start()].trim_end().trim_end_matches(['।', '॥']).trim_end().to_string();
        return (format!("{} ॥ {} ॥", prefix, num_deva), true);
      }
    }
  }
  (s, false)
}

pub fn join_split_ordinal_suffixes(text: &str) -> String {
  let out = re_ordinal_newline().replace_all(text, "$1$2 ").to_string();
  re_ordinal_punct().replace_all(&out, "$1$2$3").to_string()
}

pub fn relocate_early_footnote_defs(md_text: &str) -> (String, usize) {
  // Split frontmatter
  let (fm, body) = if md_text.starts_with("+++\n") {
    if let Some(idx) = md_text[4..].find("\n+++\n") {
      let end = 4 + idx + 5; // include "\n+++\n"
      (&md_text[..end], &md_text[end..])
    } else { ("", md_text) }
  } else { ("", md_text) };

  // split by \n\n+
  let split_re = FRegex::new(r"\n\n+").unwrap();
  let mut blocks: Vec<String> = Vec::new();
  let mut last = 0usize;
  for m in split_re.find_iter(body) {
    if let Ok(mat) = m {
      let part = body[last..mat.start()].trim();
      if !part.is_empty() { blocks.push(part.to_string()); }
      last = mat.end();
    }
  }
  let tail = body[last..].trim();
  if !tail.is_empty() { blocks.push(tail.to_string()); }

  use std::collections::HashMap;
  let mut call_block_idx: HashMap<String, usize> = HashMap::new();
  for (idx, blk) in blocks.iter().enumerate() {
    if re_fn_def_line().is_match(blk).unwrap_or(false) { continue; }
    // find all fn call ids
    let mut pos = 0usize;
    while let Ok(Some(m)) = re_fn_call_inline().captures_from_pos(blk, pos) {
      let whole = m.get(0).unwrap();
      let id = m.get(1).unwrap().as_str().to_string();
      call_block_idx.entry(id).or_insert(idx);
      pos = whole.end();
      if pos == whole.start() { pos += 1; }
    }
  }

  let mut early_defs: HashMap<usize, Vec<String>> = HashMap::new();
  let mut kept: Vec<(usize, String)> = Vec::new();
  let mut moved: usize = 0;
  for (idx, blk) in blocks.iter().enumerate() {
    if let Ok(Some(caps)) = re_fn_def_line().captures(blk) {
      let fid = caps.get(1).unwrap().as_str().to_string();
      if let Some(&c_idx) = call_block_idx.get(&fid) {
        if idx < c_idx {
          early_defs.entry(c_idx).or_default().push(blk.clone());
          moved += 1;
          continue;
        }
      }
    }
    kept.push((idx, blk.clone()));
  }

  if moved == 0 {
    return (md_text.to_string(), 0);
  }

  let mut out_blocks: Vec<String> = Vec::new();
  for (orig_idx, blk) in kept {
    out_blocks.push(blk);
    if let Some(defs) = early_defs.remove(&orig_idx) {
      out_blocks.extend(defs);
    }
  }
  (format!("{}{}\n", fm, out_blocks.join("\n\n")), moved)
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn test_fix_missing_visarga_space() {
    assert_eq!(fix_missing_visarga_space("रामःगच्छति"), "रामः गच्छति");
    assert_eq!(fix_missing_visarga_space("दुःखम्"), "दुःखम्");
  }
  #[test]
  fn test_normalize_devanagari_verse_line() {
    let (s, numbered) = normalize_devanagari_verse_line("धर्मः अस्ति ॥ 1 ॥", true, true, true, true);
    assert!(numbered);
    assert!(s.contains("॥ १ ॥"));
  }
  #[test]
  fn test_join_split_ordinal_suffixes() {
    assert_eq!(join_split_ordinal_suffixes("19\n\nth\n\ncentury"), "19th century");
  }
  #[test]
  fn test_relocate_early_footnote_defs() {
    let md = "+++\ntitle = \"T\"\n+++\n\nPara[^1] here.\n\n[^1]: note\n\nNext.";
    let (out, moved) = relocate_early_footnote_defs(md);
    assert_eq!(moved, 0);
    assert!(out.contains("[^1]: note"));
  }
}
