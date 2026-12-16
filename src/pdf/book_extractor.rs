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

#[derive(Clone, Debug)]
pub struct BodyLine {
  pub pdf_page: usize,
  pub printed_page: usize,
  pub line: crate::pdf::font_decoder::ExtractedLine,
}

#[derive(Clone, Debug)]
pub struct ChapterSpec {
  pub rel_path: String,
  pub title: String,
  pub start_pdf_page: usize,
  pub start_substr: String,
}

pub fn split_lines_into_chapters(
  body_lines: &[BodyLine],
  chapters: &[ChapterSpec],
) -> Result<Vec<(ChapterSpec, Vec<BodyLine>)>, String> {
  if chapters.is_empty() {
    return Ok(Vec::new());
  }
  let mut starts = Vec::with_capacity(chapters.len());
  let mut cursor = 0usize;
  for spec in chapters {
    let mut found = None;
    for (i, bl) in body_lines.iter().enumerate().skip(cursor) {
      if bl.pdf_page == spec.start_pdf_page && bl.line.text.trim().contains(&spec.start_substr) {
        found = Some(i);
        break;
      }
      if bl.pdf_page > spec.start_pdf_page {
        break;
      }
    }
    let idx = found.ok_or_else(|| {
      format!(
        "Chapter start not found for {} on PDF p.{}: {:?}",
        spec.rel_path, spec.start_pdf_page, spec.start_substr
      )
    })?;
    starts.push(idx);
    cursor = idx + 1;
  }
  let mut result = Vec::with_capacity(chapters.len());
  for (idx, spec) in chapters.iter().enumerate() {
    let s_i = starts[idx];
    let e_i = if idx + 1 < starts.len() { starts[idx + 1] } else { body_lines.len() };
    result.push((spec.clone(), body_lines[s_i..e_i].to_vec()));
  }
  Ok(result)
}

pub fn format_sanskrit_chapter_markdown(title: &str, items: &[BodyLine]) -> String {
  if items.is_empty() {
    return format!("+++\ntitle = \"{title}\"\n+++\n");
  }
  let mut out = vec![
    "+++".to_string(),
    format!("title = \"{title}\""),
    "+++".to_string(),
    String::new(),
    format!("[[P{}]]", items[0].printed_page),
    String::new(),
    format!("## {title}"),
    String::new(),
  ];
  let mut cur_printed = items[0].printed_page;
  let mut in_stanza = false;
  for item in items {
    if item.printed_page != cur_printed {
      if in_stanza {
        out.push(String::new());
        in_stanza = false;
      }
      out.push(format!("[[P{}]]", item.printed_page));
      out.push(String::new());
      cur_printed = item.printed_page;
    }
    let (s, numbered) = normalize_devanagari_verse_line(&item.line.text, true, true, true, true);
    if s.is_empty() {
      continue;
    }
    if is_speaker_line(&s) {
      if in_stanza {
        out.push(String::new());
        in_stanza = false;
      }
      out.push(format!("**{s}**"));
      out.push(String::new());
      continue;
    }
    if is_colophon_line(&s) {
      if in_stanza {
        out.push(String::new());
        in_stanza = false;
      }
      out.push(format!("{s}  "));
      continue;
    }
    if item.line.is_bold() && s.chars().count() >= 20 {
      out.push(format!("**{s}**  "));
    } else {
      out.push(format!("{s}  "));
    }
    in_stanza = true;
    if numbered {
      out.push(String::new());
      in_stanza = false;
    }
  }
  let text = out.join("\n");
  format!("{}\n", re_nl3().replace_all(&text, "\n\n").trim_end())
}

pub fn fix_devanagari_kerning_splits(text: &str) -> String {
  FRegex::new(r"(?<!किमू)रू\s+प")
    .unwrap()
    .replace_all(text, "रूप")
    .into_owned()
}

pub fn detect_font_size_footnote_start(
  lines: &[crate::pdf::font_decoder::ExtractedLine],
  min_y: f64,
  max_x: f64,
  max_num_size: f64,
  max_body_size: f64,
  ignore_font_substrings: &[&str],
) -> Option<usize> {
  for (idx, ln) in lines.iter().enumerate() {
    if ln.bbox[1] < min_y || ln.bbox[0] >= max_x {
      continue;
    }
    let Some(first_sp) = ln.spans.iter().find(|s| !s.text.trim().is_empty()) else {
      continue;
    };
    let ft = first_sp.text.trim();
    if first_sp.size <= max_num_size
      && (1..=3).contains(&ft.len())
      && ft.chars().all(|c| c.is_ascii_digit())
    {
      let other_sizes: Vec<f64> = ln
        .spans
        .iter()
        .skip(1)
        .filter(|s| {
          !s.text.trim().is_empty()
            && !ignore_font_substrings
              .iter()
              .any(|tok| s.font.to_lowercase().contains(tok))
        })
        .map(|s| s.size)
        .collect();
      if other_sizes.is_empty() || other_sizes.into_iter().fold(f64::INFINITY, f64::min) <= max_body_size {
        return Some(idx);
      }
    }
  }
  None
}

pub fn parse_endnotes_lines(
  lines: &[crate::pdf::font_decoder::ContentStreamLine],
  max_num_x: f64,
  max_sup_size: f64,
  max_note_num: usize,
) -> std::collections::BTreeMap<usize, String> {
  let num_re = regex::Regex::new(r"^(\d{1,3})\s+(.+)$").unwrap();
  let mut merged: Vec<(Option<usize>, String)> = Vec::new();
  let mut i = 0usize;
  while i < lines.len() {
    let ln = &lines[i];
    let t = ln.text.trim();
    if t.is_empty() {
      i += 1;
      continue;
    }
    let x0 = ln.spans.first().map(|s| s.x).unwrap_or(0.0);
    if ln.max_size() <= max_sup_size
      && (1..=3).contains(&t.len())
      && t.chars().all(|c| c.is_ascii_digit())
      && x0 < max_num_x
      && i + 1 < lines.len()
      && (ln.y - lines[i + 1].y).abs() <= 12.0
    {
      merged.push((t.parse::<usize>().ok(), lines[i + 1].text.trim().to_string()));
      i += 2;
      continue;
    }
    if let Some(c) = num_re.captures(t) {
      if x0 < max_num_x {
        if let Ok(n) = c[1].parse::<usize>() {
          if n <= max_note_num {
            merged.push((Some(n), c[2].trim().to_string()));
            i += 1;
            continue;
          }
        }
      }
    }
    merged.push((None, t.to_string()));
    i += 1;
  }

  let mut defs: std::collections::BTreeMap<usize, String> = std::collections::BTreeMap::new();
  let mut cur_num: Option<usize> = None;
  for (num_opt, txt) in merged {
    if txt.is_empty() {
      continue;
    }
    if let Some(num) = num_opt {
      if cur_num.is_none_or(|c| c < num && num <= c + 5) {
        cur_num = Some(num);
        defs.insert(num, txt);
        continue;
      }
    }
    if let Some(cn) = cur_num {
      if let Some(prev) = defs.get_mut(&cn) {
        if prev.ends_with('-') && !prev.ends_with(" -") && txt.chars().next().is_some_and(|c| c.is_lowercase()) {
          prev.pop();
          prev.push_str(&txt);
        } else {
          prev.push(' ');
          prev.push_str(&txt);
        }
      }
    }
  }
  defs
}

pub fn detect_vector_outlined_text_pages(
  pdf_path: &std::path::Path,
  min_curve_items: usize,
  start_page: usize,
  end_page: Option<usize>,
) -> std::result::Result<std::collections::BTreeMap<usize, usize>, String> {
  let doc = lopdf::Document::load(pdf_path).map_err(|e| e.to_string())?;
  let pages = doc.get_pages();
  let total = pages.len();
  let last = end_page.unwrap_or(total).min(total);
  let mut flagged = std::collections::BTreeMap::new();
  for pno in start_page.max(1)..=last {
    let Some(&pid) = pages.get(&(pno as u32)) else {
      continue;
    };
    let raw_bytes = doc.get_page_content(pid);
    let Ok(content) = lopdf::content::Content::decode(&raw_bytes) else {
      continue;
    };
    let curves = content
      .operations
      .iter()
      .filter(|op| matches!(op.operator.as_str(), "c" | "v" | "y"))
      .count();
    if curves >= min_curve_items {
      flagged.insert(pno, curves);
    }
  }
  Ok(flagged)
}

/// Detect horizontal footnote separator rule y-coordinate on a 1-based PDF page (top-down visual coords).
pub fn detect_footnote_separator_y(
  pdf_path: &std::path::Path,
  page_1based: usize,
  left_margin: f64,
  min_width: f64,
  max_height: f64,
  x_tolerance: f64,
  min_y: f64,
  bottom_margin: f64,
) -> std::result::Result<Option<f64>, String> {
  let doc = lopdf::Document::load(pdf_path).map_err(|e| e.to_string())?;
  let pages = doc.get_pages();
  let Some(&pid) = pages.get(&(page_1based as u32)) else {
    return Ok(None);
  };
  let ph = crate::pdf::get_page_box(&doc, pid, b"MediaBox")
    .map(|mb| (mb[3] - mb[1]).abs())
    .unwrap_or(842.0);
  let max_y = ph - bottom_margin;
  let raw_bytes = doc.get_page_content(pid);
  let Ok(content) = lopdf::content::Content::decode(&raw_bytes) else {
    return Ok(None);
  };
  let num = |o: &lopdf::Object| -> Option<f64> {
    match o {
      lopdf::Object::Integer(i) => Some(*i as f64),
      lopdf::Object::Real(f) => Some(*f),
      _ => None,
    }
  };
  let mut ctm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
  let mut stack: Vec<[f64; 6]> = Vec::new();
  let mut cur_pt: Option<(f64, f64)> = None;
  let mut ys: Vec<f64> = Vec::new();
  let xf = |ctm: &[f64; 6], x: f64, y: f64| -> (f64, f64) {
    (
      x * ctm[0] + y * ctm[2] + ctm[4],
      ph - (x * ctm[1] + y * ctm[3] + ctm[5]),
    )
  };
  for op in &content.operations {
    match op.operator.as_str() {
      "q" => stack.push(ctm),
      "Q" => {
        if let Some(prev) = stack.pop() {
          ctm = prev;
        }
      }
      "cm" if op.operands.len() >= 6 => {
        if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
          num(&op.operands[0]),
          num(&op.operands[1]),
          num(&op.operands[2]),
          num(&op.operands[3]),
          num(&op.operands[4]),
          num(&op.operands[5]),
        ) {
          ctm = [
            a * ctm[0] + b * ctm[2],
            a * ctm[1] + b * ctm[3],
            c * ctm[0] + d * ctm[2],
            c * ctm[1] + d * ctm[3],
            e * ctm[0] + f * ctm[2] + ctm[4],
            e * ctm[1] + f * ctm[3] + ctm[5],
          ];
        }
      }
      "re" if op.operands.len() >= 4 => {
        if let (Some(rx), Some(ry), Some(rw), Some(rh)) = (
          num(&op.operands[0]),
          num(&op.operands[1]),
          num(&op.operands[2]),
          num(&op.operands[3]),
        ) {
          let (vx0, vy0) = xf(&ctm, rx, ry);
          let (vx1, vy1) = xf(&ctm, rx + rw, ry + rh);
          let x0 = vx0.min(vx1);
          let y0 = vy0.min(vy1);
          let w = (vx1 - vx0).abs();
          let h = (vy1 - vy0).abs();
          if w >= min_width && h < max_height && x0 <= left_margin + x_tolerance && y0 > min_y && y0 < max_y {
            ys.push(y0);
          }
        }
      }
      "m" if op.operands.len() >= 2 => {
        if let (Some(x), Some(y)) = (num(&op.operands[0]), num(&op.operands[1])) {
          cur_pt = Some(xf(&ctm, x, y));
        }
      }
      "l" if op.operands.len() >= 2 => {
        if let (Some(x), Some(y)) = (num(&op.operands[0]), num(&op.operands[1])) {
          let p2 = xf(&ctm, x, y);
          if let Some(p1) = cur_pt {
            let x0 = p1.0.min(p2.0);
            let y0 = p1.1.min(p2.1);
            let w = (p2.0 - p1.0).abs();
            let h = (p2.1 - p1.1).abs();
            if w >= min_width && h < max_height && x0 <= left_margin + x_tolerance && y0 > min_y && y0 < max_y {
              ys.push(y0);
            }
          }
          cur_pt = Some(p2);
        }
      }
      _ => {}
    }
  }
  ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
  Ok(ys.pop())
}

pub fn extract_body_lines(
  pdf_path: &std::path::Path,
  start_page: usize,
  end_page: Option<usize>,
  body_y_min: f64,
  body_y_max: f64,
  extra_font_dirs: &[&str],
) -> Result<Vec<BodyLine>, String> {
  let ext = crate::pdf::font_decoder::PdfFontExtractor::new(pdf_path, extra_font_dirs, Some(4.0));
  let pages = ext.extract_pages(start_page, end_page)?;
  let num_re = regex::Regex::new(r"^[0-9०-९]+$").unwrap();
  let mut body = Vec::new();
  for (pno, lines) in pages {
    let mut printed = None;
    for ln in &lines {
      let y0 = ln.bbox[1];
      let t = ln.text.trim();
      if (y0 >= body_y_max || y0 < body_y_min) && num_re.is_match(t) {
        let ascii: String = t
          .chars()
          .map(|c| match c {
            '०'..='९' => char::from(b'0' + (c as u32 - '०' as u32) as u8),
            _ => c,
          })
          .collect();
        if let Ok(n) = ascii.parse::<usize>() {
          printed = Some(n);
          break;
        }
      }
    }
    let printed_page = printed.unwrap_or(pno);
    for ln in lines {
      if ln.bbox[1] >= body_y_min && ln.bbox[1] < body_y_max && !ln.text.trim().is_empty() {
        body.push(BodyLine {
          pdf_page: pno,
          printed_page,
          line: ln,
        });
      }
    }
  }
  Ok(body)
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
