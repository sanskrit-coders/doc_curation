//! Port of `doc_curation.sanskrit.fixer`.

use fancy_regex::Regex as FR;
use regex::Regex;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

use md_curation::utils::text_utils as md_text_utils;
use md_curation::content_processor::ocr_helper;

const ACCENTS_PATTERN: &str = r"[\u1CD0-\u1CE8\u1CF9\u1CFA\uA8E0-\uA8F1\u0951-\u0954\u0957]";

static BRACKET_EDIT_RE: OnceLock<FR> = OnceLock::new();
static BRACKET_COMBINED_RE: OnceLock<FR> = OnceLock::new();
static SUGGESTION_RE: OnceLock<FR> = OnceLock::new();
static TOML_FRONTMATTER_RE: OnceLock<FR> = OnceLock::new();

fn bracket_edit_re() -> &'static FR {
  BRACKET_EDIT_RE.get_or_init(|| FR::new(r"\[\[([^|\[\]]*)\|([^\[\]]*)\]\]").unwrap())
}
fn bracket_combined_re() -> &'static FR {
  BRACKET_COMBINED_RE.get_or_init(|| {
    FR::new(r"(?P<edit>\[\[(?P<old>[^|\[\]]*)\|(?P<new>[^\[\]]*)\]\])|(?P<protected>\[\[(?:\s*\?\?\s*|P[^\[\]\n|]*)\]\])").unwrap()
  })
}
fn suggestion_re() -> &'static FR {
  SUGGESTION_RE.get_or_init(|| {
    FR::new(r"\[\[((?:(?!\[\[|\]\]|\n).)+?)\|((?:(?!\[\[|\n).)+?)\]\]").unwrap()
  })
}
fn toml_frontmatter_re() -> &'static FR {
  TOML_FRONTMATTER_RE.get_or_init(|| {
    FR::new(r"(?s)\A\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$)").unwrap()
  })
}

pub fn deduce_root(text: &str) -> String {
  let t = FR::new(r"([^ा]+)(ः|ं|म्)$").unwrap().replace(text, "$1").to_string();
  let t = FR::new(r"(.+)(श्रव|मन)ाः$").unwrap().replace(&t, "${1}${2}स्").to_string();
  let t = FR::new(r"(.+)(त्म|शर्म)ा$").unwrap().replace(&t, "${1}${2}न्").to_string();
  t
}

pub fn fix_bad_anunaasikas(text: &str) -> String {
  let replacements: &[(&str, &str)] = &[
    (r"[ञणम](्[क-घ])", "ङ$1"),
    (r"[ङनणम](्[च-झ])", "ञ$1"),
    (r"[ञङनम](्[ट-ढ])", "ण$1"),
    (r"म्([श])", "ं$1"),
    (r"ं$", "म्"),
    (r"ं(\**\s*[अ-औ।॥])", "म्$1"),
    (r"म्(\**\s+[क-नय-ह])", "ं$1"),
    ("ंल् ", "ल्ँ "),
  ];
  let mut output = String::new();
  // split on headings-like lines as python did
  let splitter = FR::new(r"(?<=\n|^)(#.+)(?=\n|$)").unwrap();
  // fancy-regex doesn't have split; do manual split
  let mut last = 0usize;
  let mut parts: Vec<String> = Vec::new();
  // collect matches
  let mut matches: Vec<(usize, usize)> = Vec::new();
  for m in splitter.find_iter(text) {
    if let Ok(m) = m { matches.push((m.start(), m.end())); }
  }
  if matches.is_empty() {
    parts.push(text.to_string());
  } else {
    for (s, e) in &matches {
      if *s > last { parts.push(text[last..*s].to_string()); }
      parts.push(text[*s..*e].to_string());
      last = *e;
    }
    if last < text.len() { parts.push(text[last..].to_string()); }
  }
  for mut c in parts {
    for (pat, rep) in replacements {
      c = FR::new(pat).unwrap().replace_all(&c, *rep).to_string();
    }
    output.push_str(&c);
  }
  output
}

pub fn fix_avagrahas(text: &str) -> String {
  let mut t = text.to_string();
  let replacements: &[(&str, &str)] = &[(r"(?<=[ोॆ])’(?=\S)", "ऽ")];
  for (pat, rep) in replacements {
    t = FR::new(pat).unwrap().replace_all(&t, *rep).to_string();
  }
  t
}

fn fix_lazy_anusvaara_core(text: &str, script: &str) -> String {
  if text.is_empty() { return String::new(); }
  let mut t = Regex::new("ं+").unwrap().replace_all(text, "ं").into_owned();
  t = t.replace("ंऽ", "ऽं");
  t = FR::new("ं(?= +[।॥])").unwrap().replace_all(&t, "म्").to_string();
  if t.is_empty() { return t; }
  // Preserve whitespace exactly: split on whitespace tokens.
  let parts_re = Regex::new(r"(\s+)").unwrap();
  let mut result = String::new();
  let mut last = 0usize;
  for m in parts_re.find_iter(&t) {
    let tok = &t[last..m.start()];
    if !tok.is_empty() {
      result.push_str(&fix_lazy_anusvaara_token(tok, script));
    }
    result.push_str(m.as_str());
    last = m.end();
  }
  let tok = &t[last..];
  if !tok.is_empty() {
    result.push_str(&fix_lazy_anusvaara_token(tok, script));
  }
  result
}

fn fix_lazy_anusvaara_token(tok: &str, script: &str) -> String {
  if let Some(scheme) = md_curation::transliteration::sanscript_scheme(&script.to_lowercase()) {
    if scheme == sanscript::Scheme::Devanagari {
      sanscript::fix_lazy_anusvaara(tok, false, true, true)
    } else {
      sanscript::fix_lazy_anusvaara_for_scheme(scheme, tok, false, true, true)
    }
  } else {
    // Fallback: try md_curation transliteration-based path
    md_curation::transliteration::fix_lazy_anusvaara_for_script(tok, script, false, true, true).unwrap_or_else(|_| tok.to_string())
  }
}

/// Convert lazy anusvāra to homorganic nasals while preserving padānta/y-r-l.
///
/// When `preserve_brackets=true`, inline proofreading annotations of the form
/// `[[OLD|NEW]]` keep `OLD` verbatim while normalizing `NEW` and all
/// surrounding plain text (and `[[??]]` / `[[Pnnn]]` markers stay intact).
pub fn fix_lazy_anusvaara(text: &str, script: &str, preserve_brackets: bool) -> String {
  if !preserve_brackets || !text.contains("[[") {
    return fix_lazy_anusvaara_core(text, script);
  }
  let mut parts: Vec<String> = Vec::new();
  let mut last = 0usize;
  for m in bracket_combined_re().find_iter(text) {
    let Ok(m) = m else { continue; };
    if m.start() > last {
      parts.push(fix_lazy_anusvaara_core(&text[last..m.start()], script));
    }
    let full = m.as_str();
    // Determine if it's an edit or protected
    if let Ok(Some(caps)) = bracket_combined_re().captures(full) {
      if caps.name("edit").is_some() {
        let old_side = caps.name("old").map(|x| x.as_str()).unwrap_or("");
        let new_side = caps.name("new").map(|x| x.as_str()).unwrap_or("");
        let fixed_new = if new_side.trim() != "??" { fix_lazy_anusvaara_core(new_side, script) } else { new_side.to_string() };
        parts.push(format!("[[{}|{}]]", old_side, fixed_new));
      } else {
        parts.push(full.to_string());
      }
    } else {
      parts.push(full.to_string());
    }
    last = m.end();
  }
  if last < text.len() {
    parts.push(fix_lazy_anusvaara_core(&text[last..], script));
  }
  parts.concat()
}

pub fn fix_bad_visargas(text: &str) -> String {
  let replacements: &[(&str, &str)] = &[
    (r"(?<=[ि-ौ])ः(?=\s+[अ-औगघङजझञदधनडढणबभमयलवह])", "र्"),
    (r"(?<=[ा])ः(?=\s+[अ-औगघङजझञदधनडढणबभमयरलवह])", ""),
    (r"(?<=[क-ह])ः(\s+)अ", "ो${1}ऽ"),
    (r"ः(?=\s+[चछ])", "श्"),
    (r"ः(?=\s+[टठ])", "ष्"),
    (r"ः(?=\s+[तथ])", "स्"),
    (r"(?<=[क-ह])ः(?=\s+[आ-औ])", ""),
    (r"(?<=[क-ह])ः(?=\s*ऽ)", "ो"),
  ];
  let mut c = text.to_string();
  for (pat, rep) in replacements {
    c = FR::new(pat).unwrap().replace_all(&c, *rep).to_string();
  }
  c
}

pub fn fix_bad_vyanjanaantas(text: &str) -> String {
  let replacements: &[(&str, &str)] = &[
    (r"त्(?=\s+[चछ])", "च्"),
    (r"त्(?=\s+[जझ])", "ज्"),
    (r"त्(?=\s+[टठ])", "ट्"),
    (r"त्(?=\s+[डढ])", "ड्"),
    (r"त्(?=\s+[अ-औगघदधबभयरलव])", "द्"),
    (r"त्(?=\s+[मन])", "न्"),
  ];
  let mut c = text.to_string();
  for (pat, rep) in replacements {
    c = FR::new(pat).unwrap().replace_all(&c, *rep).to_string();
  }
  c
}

pub fn fix_accent_typos(text: &str) -> String {
  let ap = ACCENTS_PATTERN;
  let replacements: Vec<(String, String)> = vec![
    (r"(॒){2,}".to_string(), "॒".to_string()),
    (r"(॑){2,}".to_string(), "॑".to_string()),
    (format!(r"({ap})(ः)"), "$2$1".to_string()),
    (format!(r"({ap})(ँ)+\1?"), "$2$1".to_string()),
    (format!(r"(?<![यलव]्)(ँ{ap}?)([यलव]्)"), "$2$1".to_string()),
    (format!(r"({ap})([यलव]्ँ)"), "$2$1".to_string()),
    (r"([यलव]्ँ)(वै|वा अ|य॒?ज्ञ|वाव |लो॒?क)".to_string(), "$1 $2".to_string()),
    ("".to_string(), "३॒॑".to_string()),
    ("".to_string(), "१॒॑".to_string()),
    ("".to_string(), "ᳶ".to_string()),
    (r"[]".to_string(), "ँ".to_string()),
    ("".to_string(), "॑".to_string()),
  ];
  let mut c = text.to_string();
  for (pat, rep) in replacements {
    if let Ok(re) = FR::new(&pat) {
      c = re.replace_all(&c, rep.as_str()).to_string();
    } else {
      // plain string replacement
      c = c.replace(&pat, &rep);
    }
  }
  c
}

pub fn undo_taittirIya_forms(text: &str) -> String {
  let sp_quot = r#"[\s"',;*]*"#;
  let ap = ACCENTS_PATTERN;
  let replacements: Vec<(String, String)> = vec![
    (r"[᳚᳛]".to_string(), "॑".to_string()),
    (r"२?[ꣲ-ꣷ]".to_string(), "ँ".to_string()),
    ("ग्ं".to_string(), "ँ".to_string()),
    (format!(r"({ap})(ग्)?ग्\1"), "ँ$1".to_string()),
    (format!(r"ख्({sp_quot}[सष])"), "क्$1".to_string()),
    (format!(r"थ्({sp_quot}[सष])"), "त्$1".to_string()),
    (format!(r"फ्({sp_quot}[सष])"), "प्$1".to_string()),
    (format!(r"({ap})र्\1"), "${1}र्".to_string()),
    (format!(r"(न्)?न्({ap})"), "${2}न्".to_string()),
    (format!(r"न्न्({ap}?){sp_quot}।"), "${1}न् ।".to_string()),
    (format!(r"({ap})(\S्)\1"), "$1$2".to_string()),
  ];
  let mut c = text.to_string();
  for (pat, rep) in replacements {
    if let Ok(re) = FR::new(&pat) {
      c = re.replace_all(&c, rep.as_str()).to_string();
    }
  }
  c
}

const MADHYANDINA_ACCENTS: &str = r"[\u0951-\u0954\u0957\u1cd0-\u1ce8\u1cdf\u1cf4\u1cf8\u1cf9\ua8e0-\ua8f1]";
const MADHYANDINA_VOWELS: &str = "अआइईउऊऋॠऌॡएऐओऔ";

/// Normalize Vājasaneyi Mādhyandina orthographic and Vedic-accent quirks.
pub fn normalize_mAdhyandina(
  text: &str,
  normalize_pre_vowel_avagrahas: bool,
  normalize_double_nasal: bool,
) -> String {
  if text.is_empty() { return text.to_string(); }
  let mut masks: Vec<(String, String)> = Vec::new();
  let mut s = text.to_string();

  // mask annotations/tags
  let ann_re = FR::new(r"\+\+\+.*?\+\+\+|\[\[[^\]]+\]\]|\[\^[^\]\n]+\]|https?://\S+").unwrap();
  loop {
    let mut found: Option<(usize, usize, String)> = None;
    for m in ann_re.find_iter(&s) {
      if let Ok(m) = m { found = Some((m.start(), m.end(), m.as_str().to_string())); break; }
    }
    if let Some((start, end, val)) = found {
      let k = format!("§§ANN{}§§", masks.len());
      masks.push((k.clone(), val));
      s = format!("{}{}{}", &s[..start], k, &s[end..]);
    } else { break; }
  }
  let tag_re = Regex::new(r"<[^>]+>").unwrap();
  loop {
    let mut found: Option<(usize, usize, String)> = None;
    for m in tag_re.find_iter(&s) {
      found = Some((m.start(), m.end(), m.as_str().to_string()));
      break;
    }
    if let Some((start, end, val)) = found {
      let k = format!("§§TAG{}§§", masks.len());
      masks.push((k.clone(), val));
      s = format!("{}{}{}", &s[..start], k, &s[end..]);
    } else { break; }
  }

  let acc = MADHYANDINA_ACCENTS;
  s = FR::new(&format!(r"([क-ह]्)({acc}+)([क-ह][ािीुूृॄॢॣेैोौ]?)")).unwrap().replace_all(&s, "$1$3$2").to_string();
  s = FR::new(&format!(r"([क-ह]्)({acc}+)(?![क-हअ-औा-ौ])")).unwrap().replace_all(&s, "$2$1").to_string();
  s = FR::new(&format!(r"({acc}+)([ःंँꣳᳫ᳭ᳮ]+)")).unwrap().replace_all(&s, "$2$1").to_string();
  if normalize_double_nasal {
    s = s.replace("ंँ", "ँ");
    s = FR::new(&format!(r"(?<![ेैोौ])ं({acc}*)म्")).unwrap().replace_all(&s, "${1}म्").to_string();
  }
  s = FR::new(&format!(r"({acc}+)([ःंँꣳᳫ᳭ᳮ]+)")).unwrap().replace_all(&s, "$2$1").to_string();
  for mark in ["॒", "॑", "᳓", "᳙"] {
    s = FR::new(&format!(r"{mark}{{2,}}")).unwrap().replace_all(&s, mark).to_string();
  }

  let vowels = MADHYANDINA_VOWELS;
  if normalize_pre_vowel_avagrahas {
    s = FR::new(&format!(r"(^|\s)ऽ[ \t]*(?={acc}*[{vowels}])")).unwrap().replace_all(&s, "$1").to_string();
    s = FR::new(&format!(r"([।॥,;])ऽ[ \t]*(?={acc}*[{vowels}])")).unwrap().replace_all(&s, "$1 ").to_string();
    s = FR::new(&format!(r"ऽ[ \t]*(?={acc}*[{vowels}])")).unwrap().replace_all(&s, " ").to_string();
  }

  // Replace bad pausa/prevocalic anusvāras with म् while preserving trailing accents.
  // Manual scan to avoid fancy-regex replacement quirks.
  let chars: Vec<char> = s.chars().collect();
  let mut out = String::with_capacity(s.len());
  let mut i = 0usize;
  let is_accent = |c: char| matches!(c as u32, 0x0951..=0x0954 | 0x0957 | 0x1cd0..=0x1ce8 | 0x1cdf | 0x1cf4 | 0x1cf8 | 0x1cf9 | 0xa8e0..=0xa8f1);
  let is_vowel_char = |c: char| "अआइईउऊऋॠऌॡएऐओऔ".contains(c);
  let is_pausa_ctx = |c: char| matches!(c, '।' | '॥' | ',' | ';' | '.' | ')' | ']');
  while i < chars.len() {
    if chars[i] == 'ं' {
      // check negative lookbehind: previous char not in ेैोौ
      let prev_bad = if i > 0 { matches!(chars[i-1], 'े'|'ै'|'ो'|'ौ') } else { false };
      if !prev_bad {
        // collect following accents
        let mut j = i + 1;
        let mut accs = String::new();
        while j < chars.len() && is_accent(chars[j]) { accs.push(chars[j]); j += 1; }
        // determine if context after accents triggers replacement
        let mut should = false;
        // case: anusvara + accents + म् -> accents + म्
        if j + 1 < chars.len() && chars[j] == 'म' && chars[j+1] == '्' {
          // replace ं(acc*)म् with (acc*)म्
          out.push_str(&accs);
          out.push('म');
          out.push('्');
          i = j + 2;
          continue;
        }
        if j >= chars.len() { should = true; }
        else {
          let cj = chars[j];
          if is_vowel_char(cj) { should = true; }
          else if is_pausa_ctx(cj) { should = true; }
          else if cj.is_whitespace() {
            // look ahead past whitespace
            let mut k = j;
            while k < chars.len() && chars[k].is_whitespace() { k += 1; }
            if k >= chars.len() { should = true; }
            else {
              let ck = chars[k];
              if is_pausa_ctx(ck) || is_vowel_char(ck) { should = true; }
              // check for §§TAG pattern
              else if ck == '§' && s[char_idx_to_byte(&chars, k)..].starts_with("§§TAG") { should = true; }
            }
          } else if cj == '§' && s[char_idx_to_byte(&chars, j)..].starts_with("§§TAG") {
            should = true;
          }
        }
        if should {
          out.push_str(&accs);
          out.push('म');
          out.push('्');
          i = j;
          continue;
        }
      }
    }
    out.push(chars[i]);
    i += 1;
  }
  s = out;

  for (k, v) in masks { s = s.replace(&k, &v); }
  s
}

fn char_idx_to_byte(chars: &[char], char_idx: usize) -> usize {
  chars[..char_idx].iter().map(|c| c.len_utf8()).sum()
}

pub fn fix_yaNs(text: &str) -> String {
  let replacements: &[(&str, &str)] = &[
    (r"[ुू](?=\s+[अ-ईऋ-औ])", "्व्"),
    (r"[िी](?=\s+[अआउ-औ])", "्य्"),
    (r"[ृॄ](?=\s+[अ-ऊऌ-औ])", "्र्"),
    (r"[ॢॣ](?=\s+[अ-ॠए-औ])", "्ल्"),
  ];
  let mut c = text.to_string();
  for (pat, rep) in replacements {
    c = FR::new(pat).unwrap().replace_all(&c, *rep).to_string();
  }
  c
}

pub fn fix_anunaasikaadi(text: &str, level: i32) -> String {
  let mut t = ocr_helper::misc_manipravaala_typos(text);
  t = fix_bad_anunaasikas(&t);
  t = fix_lazy_anusvaara(&t, "devanagari", false);
  if level > 0 {
    t = fix_yaNs(&t);
    t = fix_bad_vyanjanaantas(&t);
  }
  t
}

pub fn numerify_shloka_numbering(text: &str, encoding: &str) -> String {
  // encoding is a string of chars like "कखगघङचछजझञ"
  let enc: Vec<char> = encoding.chars().collect();
  let pat = format!(r"॥ *(\d+)[ (]*([{}])[ )]*॥", encoding);
  let re = Regex::new(&pat).unwrap();
  re.replace_all(text, |caps: &regex::Captures| {
    let num = caps.get(1).unwrap().as_str();
    let letter = caps.get(2).unwrap().as_str().chars().next().unwrap();
    let idx = enc.iter().position(|&c| c == letter).map(|i| i + 1).unwrap_or(0);
    format!("॥{}.{}॥", num, idx)
  }).to_string()
}

pub fn undo_gretil_analysis(text: &str) -> String {
  let t = text.replace("ंल्", "ल्ँ");
  FR::new(r"म्[\. ]+(?=[अ-औ])").unwrap().replace_all(&t, "म् ").to_string()
}

pub fn seperate_uvaacha(text: &str) -> String {
  Regex::new(r"वाच॥\s*").unwrap().replace_all(text, "वाच॥\n\n").to_string()
}

pub fn fix_repha_duplication(text: &str) -> String {
  let mut t = text.to_string();
  for (from, to) in [
    ("र्क्ख", "र्ख"), ("र्ग्घ", "र्घ"), ("र्च्छ", "र्छ"), ("र्ज्झ", "र्झ"),
    ("र्त्थ", "र्थ"), ("र्द्ध", "र्ध"), ("र्ड्ढ", "र्ढ"), ("र्प्फ", "र्फ"),
    ("र्ब्भ्", "र्भ्"), ("र्व्व", "र्व"), ("र्य्य", "र्य"),
  ] {
    t = t.replace(from, to);
  }
  t = FR::new(r"र्([ङञणनमयवशषसहलकगचजतदपब])्\1").unwrap().replace_all(&t, "र्$1").to_string();
  t
}

fn decode_sacred_italicized(text: &str) -> String {
  // Port of sacred_texts_scheme.decode_italicized_text (order matters).
  let replacements: &[(&str, &str)] = &[
    ("kh", "ch"), ("ri", "r̥"), ("n", "ṇ"), ("t", "ṭ"), ("d", "ḍ"), ("m", "ṁ"), ("h", "ḥ"), ("k", "c"), ("g", "j"), ("s", "ś"),
  ];
  let mut t = text.to_string();
  for (x, y) in replacements {
    t = t.replace(x, y);
    let cap_x = capitalize_first(x);
    let cap_y = capitalize_first(y);
    if cap_x != *x {
      t = t.replace(&cap_x, &cap_y);
    }
  }
  t
}

fn decode_sacred_nonitalicized(text: &str) -> String {
  let replacements: &[(&str, &str)] = &[
    ("â", "ā"), ("î", "ī"), ("û", "ū"), ("", "\\`"), ("", " - "), (" ", " "),
  ];
  let mut t = text.to_string();
  for (x, y) in replacements {
    t = t.replace(x, y);
    let cap_x = capitalize_first(x);
    let cap_y = capitalize_first(y);
    if cap_x != *x {
      t = t.replace(&cap_x, &cap_y);
    }
  }
  t
}

fn capitalize_first(s: &str) -> String {
  let mut chars = s.chars();
  match chars.next() {
    None => String::new(),
    Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
  }
}

pub fn fix_sacred_texts_transliteration(text: &str) -> String {
  let re = Regex::new(r"_(..?)_").unwrap();
  let mut t = re.replace_all(text, |caps: &regex::Captures| {
    decode_sacred_italicized(caps.get(1).unwrap().as_str())
  }).to_string();
  t = decode_sacred_nonitalicized(&t);
  t
}

pub fn fix_intra_word_bolds(content: &str) -> String {
  // Python: regex.sub(r"([ऀ-ॣ\u1cd0-\u1cff]*)(\*+)([ऀ-ॣ\u1cd0-\u1cff]+)\2([ऀ-ॣ\u1cd0-\u1cff]+)", r"\2\1\3\4\2", content)
  // has backref \2 in pattern -> fancy-regex
  FR::new(r"([ऀ-ॣ\u1cd0-\u1cff]*)(\*+)([ऀ-ॣ\u1cd0-\u1cff]+)\2([ऀ-ॣ\u1cd0-\u1cff]+)")
    .unwrap()
    .replace_all(content, "$2$1$3$4$2")
    .to_string()
}

fn is_punct_or_symbol_like(c: char) -> bool {
  if c.is_whitespace() { return true; }
  let ccc = unicode_normalization::char::canonical_combining_class(c);
  if ccc > 0 { return false; }
  // keep alphanumeric (letters/numbers across scripts)
  if c.is_alphanumeric() { return false; }
  // everything else (punctuation, symbols, separators) -> treat as removable
  true
}

fn remove_spaces_and_punctuation(text: &str) -> String {
  text.chars().filter(|&c| !is_punct_or_symbol_like(c)).collect()
}

fn fold_diacritics(text: &str) -> String {
  let mut folded: Vec<char> = Vec::new();
  for c in text.nfd() {
    let ccc = unicode_normalization::char::canonical_combining_class(c);
    if ccc > 0 {
      if let Some(&prev) = folded.last() {
        if prev.is_ascii_alphabetic() {
          continue;
        }
      }
    }
    folded.push(c);
  }
  folded.into_iter().collect()
}

pub fn is_minor_roman_change(old: &str, new: &str) -> bool {
  let normalize = |text: &str| -> String {
    let t = fold_diacritics(text);
    remove_spaces_and_punctuation(&t)
  };
  normalize(old) == normalize(new)
}

pub fn is_minor_dev_change(old: &str, new: &str) -> bool {
  let normalize = |text: &str| -> String {
    let mut t = md_curation::transliteration::transliterate(text, "devanagari", "iso").unwrap_or_else(|_| text.to_string());
    t = t.replace("m̐", "ṁ");
    // Word-final visarga, s and r are equivalent
    t = FR::new(r"[ḥsrḤSR](?![A-Za-z\u00C0-\u024F\u0300-\u036F])").unwrap().replace_all(&t, "s").to_string();
    remove_spaces_and_punctuation(&t)
  };
  normalize(old) == normalize(new)
}

pub fn accept_minor_changes(text: &str) -> String {
  let text = text.to_string();
  let re = suggestion_re();
  // We need to replace with a function; fancy_regex supports replace_all with closure-like via Replacer? 
  // fancy_regex::Replacer is implemented for FnMut(&Captures) -> ...
  let result = re.replace_all(&text, |caps: &fancy_regex::Captures| {
    let old = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let new_s = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    let is_minor = if Regex::new(r"[\u0900-\u097F]").unwrap().is_match(&(old.to_string() + new_s)) {
      is_minor_dev_change(old, new_s)
    } else {
      is_minor_roman_change(old, new_s)
    };
    if is_minor { new_s.to_string() } else { caps.get(0).unwrap().as_str().to_string() }
  });
  result.to_string()
}

pub fn resolve_suggestions(text: &str, strip_page_markers: bool) -> String {
  if text.is_empty() { return String::new(); }
  let mut s = FR::new(r"\[\[[^|\n\]]+\|\[\[\?\?\]\]\]\]").unwrap().replace_all(text, "[[??]]").to_string();
  s = FR::new(r"(?m)^\s*\[\[\?\?\]\]\s*\n?").unwrap().replace_all(&s, "").to_string();
  if strip_page_markers {
    s = FR::new(r"(?m)^[ \t]*\[\[P[^|\n\]]*\]\][ \t]*").unwrap().replace_all(&s, "").to_string();
    s = FR::new(r"[ \t]*\[\[P[^|\n\]]*\]\]").unwrap().replace_all(&s, "").to_string();
  }
  s = FR::new(r"\[\[[^\n|]+\|\s*\]\][ \t]*").unwrap().replace_all(&s, "").to_string();
  let re = suggestion_re();
  let s2 = re.replace_all(&s, |caps: &fancy_regex::Captures| {
    let old = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let mut rep = caps.get(2).map(|m| m.as_str()).unwrap_or("").trim().to_string();
    if rep.contains(" / ") {
      rep = rep.splitn(2, " / ").next().unwrap_or("").trim().to_string();
    }
    if rep.is_empty() || rep == "??" { old.to_string() } else { rep }
  }).to_string();
  s2
}

fn script_for_range(cp: u32) -> Option<&'static str> {
  match cp {
    0x0980..=0x09FF => Some("bengali"),
    0x0A00..=0x0A7F => Some("gurmukhi"),
    0x0A80..=0x0AFF => Some("gujarati"),
    0x0B00..=0x0B7F => Some("oriya"),
    0x0B80..=0x0BFF => Some("tamil"),
    0x0C00..=0x0C7F => Some("telugu"),
    0x0C80..=0x0CFF => Some("kannada"),
    0x0D00..=0x0D7F => Some("malayalam"),
    _ => None,
  }
}
fn is_non_deva_virama(ch: char) -> bool {
  matches!(ch, '\u{09cd}' | '\u{0a4d}' | '\u{0acd}' | '\u{0b4d}' | '\u{0bcd}' | '\u{0c4d}' | '\u{0ccd}' | '\u{0d4d}')
}
fn is_deva(c: char) -> bool { ('\u{0900}'..='\u{097f}').contains(&c) }

pub fn fix_stray_indic_scripts(text: &str) -> String {
  if text.is_empty() || !text.chars().any(is_deva) { return text.to_string(); }
  let chars: Vec<char> = text.chars().collect();
  let mut out = String::new();
  let mut i = 0usize;
  while i < chars.len() {
    let cp = chars[i] as u32;
    if let Some(sc) = script_for_range(cp) {
      let lo = (cp / 0x80) * 0x80; // block start
      let hi = lo + 0x7F;
      let mut j = i;
      while j < chars.len() {
        let c = chars[j] as u32;
        if c >= lo && c <= hi { j += 1; } else { break; }
      }
      let chunk: String = chars[i..j].iter().collect();
      let first_is_mark = unicode_normalization::char::canonical_combining_class(chars[i]) > 0
        || matches!(chars[i] as u32, 0x0981..=0x0983 | 0x09BC..=0x09CD | 0x09E2..=0x09E3 | 0x0A01..=0x0A03 | 0x0A3C..=0x0A51 | 0x0A70..=0x0A71 | 0x0A75 | 0x0A81..=0x0A83 | 0x0ABC..=0x0ACD | 0x0AE2..=0x0AE3 | 0x0B01..=0x0B03 | 0x0B3C..=0x0B57 | 0x0B62..=0x0B63 | 0x0B82 | 0x0BBE..=0x0BCD | 0x0BD7 | 0x0BE2..=0x0BE3 | 0x0C00..=0x0C04 | 0x0C3C..=0x0C56 | 0x0C62..=0x0C63 | 0x0C81..=0x0C83 | 0x0CBC..=0x0CCD | 0x0CD5..=0x0CD6 | 0x0CE2..=0x0CE3 | 0x0D00..=0x0D03 | 0x0D3B..=0x0D4D | 0x0D62..=0x0D63);
      let res = if first_is_mark {
        let pref = md_curation::transliteration::transliterate("k", "hk", sc).unwrap_or_else(|_| "k".to_string());
        let mut r = md_curation::transliteration::transliterate(&(pref.clone() + chunk.as_str()), sc, "devanagari").unwrap_or_else(|_| chunk.clone());
        // remove first char (the 'k' consonant's base) - in devanagari 'k' becomes 'क्' + vowel? actually "k" -> "क" maybe
        // Python: res = sanscript.transliterate(pref + chunk, sc, sanscript.DEVANAGARI)[1:]
        // so drop first char of result
        let mut chars_r: Vec<char> = r.chars().collect();
        if !chars_r.is_empty() { chars_r.remove(0); }
        r = chars_r.into_iter().collect();
        if r.starts_with('्') && !is_non_deva_virama(chars[i]) {
          r = r.chars().skip(1).collect();
        }
        r
      } else {
        md_curation::transliteration::transliterate(&chunk, sc, "devanagari").unwrap_or_else(|_| chunk.clone())
      };
      let res = FR::new(r"्{2,}").unwrap().replace_all(&res, "्").to_string();
      out.push_str(&res);
      i = j;
    } else {
      out.push(chars[i]);
      i += 1;
    }
  }
  out
}

static GRANTHA_REPHA_SPACE_RE: OnceLock<FR> = OnceLock::new();
static GRANTHA_CLUSTER_SPACE_RE: OnceLock<FR> = OnceLock::new();
static SOUTH_INDIAN_PROTECT_RE: OnceLock<FR> = OnceLock::new();

fn grantha_repha_space_re() -> &'static FR {
  GRANTHA_REPHA_SPACE_RE.get_or_init(|| FR::new(r"(?<=[\u0905-\u094c\u0902\u093d]) र्(?=[\u0915-\u0939])").unwrap())
}
fn grantha_cluster_space_re() -> &'static FR {
  GRANTHA_CLUSTER_SPACE_RE.get_or_init(|| FR::new(r"(?<=[\u0905-\u094c\u0902\u093d]) (च्(?=च|छ)|ज्(?=ज)|ट्(?=ट)|ड्(?=ड)|त्(?=त|थ|क|प|त्व|स्म|स्व|स(?!रु))|द्(?=द|ध|ब|भ|ग|घ|म)|न्(?=न|म|त|द|ल)|प्(?=प)|ब्(?=ब)|म्(?=म|प|ब)|ल्(?=ल)|क्(?=क)|ग्(?=ग)|श्(?=च(?![ो]|्यो))|स्(?=स)|ङ्(?=क|ग|म)|ञ्(?=च|ज)|ण्(?=ट|ड|म))").unwrap())
}
fn south_indian_protect_re() -> &'static FR {
  SOUTH_INDIAN_PROTECT_RE.get_or_init(|| FR::new(r"(?s)\+\+\+.*?\+\+\+|\[\[[^|\n\]]+\||\[\[P[^\]]+\]\]|\[\^[^\]\n]+\]|https?://\S+|<[^>]+>").unwrap())
}

fn mask_south_indian(text: &str) -> (String, Vec<(String, String)>) {
  let mut masks: Vec<(String, String)> = Vec::new();
  let mut s = text.to_string();
  loop {
    let mut found: Option<(usize, usize, String)> = None;
    for m in south_indian_protect_re().find_iter(&s) {
      if let Ok(m) = m { found = Some((m.start(), m.end(), m.as_str().to_string())); break; }
    }
    if let Some((start, end, val)) = found {
      let k = format!("§§SI{}§§", masks.len());
      masks.push((k.clone(), val));
      s = format!("{}{}{}", &s[..start], k, &s[end..]);
    } else { break; }
  }
  (s, masks)
}
fn unmask(mut s: String, masks: Vec<(String, String)>) -> String {
  for (k, v) in masks { s = s.replace(&k, &v); }
  s
}

pub fn fix_grantha_spaces(text: &str) -> String {
  if text.is_empty() { return text.to_string(); }
  let (mut s, masks) = mask_south_indian(text);
  s = grantha_repha_space_re().replace_all(&s, "र् ").to_string();
  s = grantha_cluster_space_re().replace_all(&s, "$1 ").to_string();
  unmask(s, masks)
}

pub fn normalize_south_indian_devanagari(
  text: &str,
  normalize_lla: bool,
  fix_grantha_coda_spaces: bool,
  normalize_repha_duplication_flag: bool,
) -> String {
  if text.is_empty() { return text.to_string(); }
  let (mut s, masks) = mask_south_indian(text);
  if normalize_lla { s = s.replace('ळ', "ल"); }
  if normalize_repha_duplication_flag { s = fix_repha_duplication(&s); }
  if fix_grantha_coda_spaces {
    s = grantha_repha_space_re().replace_all(&s, "र् ").to_string();
    s = grantha_cluster_space_re().replace_all(&s, "$1 ").to_string();
  }
  unmask(s, masks)
}

pub fn fix_devanagari_ocr_artifacts(text: &str) -> String {
  if text.is_empty() { return text.to_string(); }
  let mut s = FR::new(r"([\u0905-\u0914\u093e-\u094c])\u093c").unwrap().replace_all(text, "$1").to_string();
  // reorder misplaced i+virama inside conjuncts: (cons)ि्(cons) -> (cons)्(cons)ि
  loop {
    let nxt = FR::new(r"([\u0915-\u0939])\u093f\u094d([\u0915-\u0939])").unwrap().replace_all(&s, "${1}्${2}ि").to_string();
    if nxt == s { break; }
    s = nxt;
  }
  s = FR::new(r"ङ(?=[कखगघ])").unwrap().replace_all(&s, "ङ्").to_string();
  s
}

pub fn fix_misused_devanagari_symbols(text: &str, fix_ocr: bool) -> String {
  if text.is_empty() { return String::new(); }
  let fm = toml_frontmatter_re().find(text).ok().flatten().map(|m| m.as_str().to_string()).unwrap_or_default();
  let mut s = text[fm.len()..].to_string();
  if s.is_empty() { return text.to_string(); }
  s = s.replace('\u{2080}', "\u{0970}");
  s = FR::new(r"(?<=[\u0905-\u0963\u0971-\u097F])\u0966").unwrap().replace_all(&s, "\u{0970}").to_string();
  s = FR::new(r"(?<=[\u0905-\u0963\u0971-\u097F])0(?!\d)").unwrap().replace_all(&s, "\u{0970}").to_string();
  s = FR::new(r"(?<!।)।।(?!।)").unwrap().replace_all(&s, "॥").to_string();
  s = s.replace("\u{0901}\u{093c}", "ॐ");
  if fix_ocr { s = fix_devanagari_ocr_artifacts(&s); }
  format!("{}{}", fm, s)
}

pub fn fix_tamil_ocr_midword_spaces(text: &str) -> String {
  if text.is_empty() || !text.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)) { return text.to_string(); }
  let tamil_prev = r"[\u0B82\u0B83\u0B85-\u0BB9\u0BBE-\u0BCD\u0BD7]";
  let mut s = FR::new(&format!(r"(?<={tamil_prev})[ \t]+(?=[\u0BA3\u0BA9\u0BB1\u0BB3\u0BB4])")).unwrap().replace_all(text, "").to_string();
  s = FR::new(&format!(r"(?<={tamil_prev})[ \t]+(?=\u0B9F[\u0BBE-\u0BCD\u0BD7])")).unwrap().replace_all(&s, "").to_string();
  s = FR::new(r"(?<=\u0B95\u0BCD\u0BB7\u0BBF)[ \t]+(?=([\u0B95-\u0BB9])\u0BCD\1)").unwrap().replace_all(&s, "").to_string();
  s
}

pub fn rejoin_devanagari_linewrap_hyphens(text: &str) -> String {
  if text.is_empty() { return String::new(); }
  FR::new(r"(?<=[\u0901-\u0963\u0971-\u097F])-\s+(?=[\u0905-\u0963\u0971-\u097F])").unwrap().replace_all(text, "").to_string()
}

pub fn fix_kannada_ocr_devanagari(text: &str, rejoin_linewrap_hyphens_flag: bool) -> String {
  if text.is_empty() { return String::new(); }
  let fm = toml_frontmatter_re().find(text).ok().flatten().map(|m| m.as_str().to_string()).unwrap_or_default();
  let mut s = text[fm.len()..].to_string();
  if s.is_empty() { return text.to_string(); }
  s = FR::new(r"(?<=[\u0905-\u0963])॰(?=[\u0905-\u0963])").unwrap().replace_all(&s, "ं").to_string();
  s = FR::new(r"(?<=[\u0905-\u0963]{2})॰(?![\u0905-\u0963.,])").unwrap().replace_all(&s, "ं").to_string();
  s = FR::new(r"(?<=[\u0905-\u0963])8(?!\s*नॆय|[\d०-९.])").unwrap().replace_all(&s, "ः").to_string();
  s = FR::new(r#"(?<!श्लोक)(?<!अध्याय)(?<!पुट)(?<!पृष्ठ)(?<=[\u0905-\u0963])['"‘’ \t]+8(?=\s*[-–—.,;:!?।\u0900-\u097f”"]|$)(?!\s*नॆय)"#).unwrap().replace_all(&s, "ः").to_string();
  s = FR::new(r"(?<= )[\u0cd5\u0cd6]+ ").unwrap().replace_all(&s, "").to_string();
  s = FR::new(r"[\u0cd5\u0cd6]+").unwrap().replace_all(&s, "").to_string();
  if rejoin_linewrap_hyphens_flag { s = rejoin_devanagari_linewrap_hyphens(&s); }
  format!("{}{}", fm, s)
}

fn kn_avagraha_tight_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"([\u{0C85}-\u{0CF2}])[sS]([\u{0C85}-\u{0CF2}])").unwrap())
}

fn kn_avagraha_space_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"([\u{0C85}-\u{0CF2}])[sS](\s+[\u{0C85}-\u{0CF2}])").unwrap())
}

fn stray_kn_len_mark_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"[\u{0CD5}\u{0CD6}]+").unwrap())
}

fn is_kannada_char(c: char) -> bool {
  ('\u{0C80}'..='\u{0CFF}').contains(&c)
}

fn is_telugu_char(c: char) -> bool {
  ('\u{0C00}'..='\u{0C7F}').contains(&c)
}

fn te_avagraha_tight_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"([\u{0C05}-\u{0C4D}])[sS]([\u{0C05}-\u{0C4D}])").unwrap())
}

fn te_avagraha_space_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"([\u{0C05}-\u{0C4D}])[sS](\s+[\u{0C05}-\u{0C4D}])").unwrap())
}

fn stray_te_len_mark_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"[\u{0C55}\u{0C56}]+").unwrap())
}

/// Transliterate Telugu text (including Telugu-script Maṇipravāḷam and Sanskrit)
/// to Devanāgarī, normalizing decomposed `ై` / mixed `ॆౖ` length marks, Telugu
/// `ౘ`/`ౙ`, and Telugu-OCR ASCII `'s'`/`'S'` avagrahas.
pub fn telugu_to_devanagari_text(s: &str) -> String {
  if s.is_empty() {
    return String::new();
  }
  let mut fixed = te_avagraha_tight_re().replace_all(s, "$1\u{0C3D}$2").into_owned();
  fixed = te_avagraha_tight_re().replace_all(&fixed, "$1\u{0C3D}$2").into_owned();
  fixed = te_avagraha_space_re().replace_all(&fixed, "$1\u{0C3D}$2").into_owned();
  fixed = fixed.replace("\u{0C46}\u{0C56}", "\u{0C48}");
  fixed = fixed.replace("\u{0946}\u{0C56}", "\u{0948}");
  fixed = fixed.replace('\u{0C58}', "च़").replace('\u{0C59}', "ज़");
  let deva = sanscript::transliterate_named(&fixed, "telugu", "devanagari").unwrap_or(fixed);
  stray_te_len_mark_re().replace_all(&deva, "").into_owned()
}

/// Transliterate a Telugu Markdown document (or embedded Telugu runs inside another
/// Markdown document) to Devanāgarī. Updates `unicode_script = "telugu"` to
/// `"devanagari"`, and adds `unicode_script = "devanagari"` only when missing and
/// Telugu is the dominant script (preserving `"latin"` / `"kannada"` / `"tamil"`).
pub fn devanagarify_telugu_markdown_text(raw: &str) -> (String, bool) {
  if !raw.chars().any(is_telugu_char) {
    return (raw.to_string(), false);
  }
  if let Some(rest) = raw.strip_prefix("+++\n") {
    if let Some(end_idx) = rest.find("\n+++\n") {
      let fm_body = &rest[..end_idx];
      let body = &rest[end_idx + 5..];
      let mut new_fm_lines: Vec<String> = Vec::new();
      let mut saw_unicode_script = false;
      for line in fm_body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("unicode_script") && trimmed.contains('=') {
          saw_unicode_script = true;
          let lower = trimmed.to_ascii_lowercase();
          if lower.contains("\"telugu\"") || lower.contains("'telugu'") {
            new_fm_lines.push("unicode_script = \"devanagari\"".to_string());
          } else {
            new_fm_lines.push(line.to_string());
          }
        } else if line.chars().any(is_telugu_char) {
          new_fm_lines.push(telugu_to_devanagari_text(line));
        } else {
          new_fm_lines.push(line.to_string());
        }
      }
      if !saw_unicode_script {
        let te_cnt = body.chars().filter(|&c| is_telugu_char(c)).count();
        let non_te_alpha = body.chars().filter(|c| c.is_ascii_alphabetic()).count();
        if te_cnt >= 50 && te_cnt > non_te_alpha {
          new_fm_lines.push("unicode_script = \"devanagari\"".to_string());
        }
      }
      let new_body = if body.chars().any(is_telugu_char) {
        telugu_to_devanagari_text(body)
      } else {
        body.to_string()
      };
      let out = format!("+++\n{}\n+++\n{}", new_fm_lines.join("\n"), new_body);
      let changed = out != raw;
      return (out, changed);
    }
  }
  let out = telugu_to_devanagari_text(raw);
  let changed = out != raw;
  (out, changed)
}

pub fn devanagarify_telugu_paths(
  paths: &[std::path::PathBuf],
  dry_run: bool,
) -> Result<(usize, usize), String> {
  use rayon::prelude::*;
  let mut files = Vec::new();
  for p in paths {
    if p.is_file() {
      files.push(p.clone());
    } else if p.is_dir() {
      for ent in walkdir::WalkDir::new(p)
        .into_iter()
        .filter_entry(|e| {
          !matches!(
            e.file_name().to_str(),
            Some(".git" | "public" | "themes" | "resources" | "node_modules")
          )
        })
        .filter_map(|e| e.ok())
      {
        if ent.file_type().is_file()
          && ent.path().extension().and_then(|s| s.to_str()) == Some("md")
        {
          files.push(ent.path().to_path_buf());
        }
      }
    } else {
      return Err(format!("Path not found: {}", p.display()));
    }
  }
  files.sort();
  let pool = rayon::ThreadPoolBuilder::new()
    .num_threads(2)
    .build()
    .map_err(|e| e.to_string())?;
  let flags: Vec<Result<bool, String>> = pool.install(|| {
    files
      .par_iter()
      .map(|path| {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (out, changed) = devanagarify_telugu_markdown_text(&raw);
        if changed && !dry_run {
          std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(changed)
      })
      .collect()
  });
  let mut changed_count = 0usize;
  for r in flags {
    if r? {
      changed_count += 1;
    }
  }
  Ok((files.len(), changed_count))
}

/// Transliterate Kannada text to Devanāgarī, restoring Kannada-OCR ASCII `'s'`/`'S'`
/// avagrahas (`ಕೋsಪಿ` -> `कोऽपि`), fixing stray non-Devanāgarī Indic OCR runs, and
/// stripping unattached Kannada length marks (`\u{0CD5}`/`\u{0CD6}`).
pub fn kannada_to_devanagari_text(s: &str) -> String {
  if s.is_empty() {
    return String::new();
  }
  let mut fixed = kn_avagraha_tight_re().replace_all(s, "$1\u{0CBD}$2").into_owned();
  fixed = kn_avagraha_tight_re().replace_all(&fixed, "$1\u{0CBD}$2").into_owned();
  fixed = kn_avagraha_space_re().replace_all(&fixed, "$1\u{0CBD}$2").into_owned();
  let mut deva = sanscript::transliterate_named(&fixed, "kannada", "devanagari").unwrap_or(fixed);
  deva = fix_stray_indic_scripts(&deva);
  stray_kn_len_mark_re().replace_all(&deva, "").into_owned()
}

/// Transliterate a Kannada Markdown document (TOML frontmatter + body) to Devanāgarī.
/// Skips files that contain legacy Latin-1 font mojibake with zero Kannada/Devanāgarī
/// characters (returning `(raw.to_string(), false)`).
pub fn devanagarify_kannada_markdown_text(raw: &str) -> (String, bool) {
  let latin1_count = raw.chars().filter(|c| ('\u{00C0}'..='\u{00FF}').contains(c)).count();
  let has_kn = raw.chars().any(is_kannada_char);
  let has_dev = raw.chars().any(is_deva);
  if !has_kn && !has_dev && latin1_count > 500 {
    return (raw.to_string(), false);
  }
  if let Some(rest) = raw.strip_prefix("+++\n") {
    if let Some(end_idx) = rest.find("\n+++\n") {
      let fm_body = &rest[..end_idx];
      let body = &rest[end_idx + 5..];
      let mut new_fm_lines: Vec<String> = Vec::new();
      let mut saw_unicode_script = false;
      for line in fm_body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("unicode_script") && trimmed.contains('=') {
          new_fm_lines.push("unicode_script = \"devanagari\"".to_string());
          saw_unicode_script = true;
        } else if line.chars().any(is_kannada_char) {
          new_fm_lines.push(kannada_to_devanagari_text(line));
        } else {
          new_fm_lines.push(line.to_string());
        }
      }
      if !saw_unicode_script {
        new_fm_lines.push("unicode_script = \"devanagari\"".to_string());
      }
      let new_body = if body.chars().any(is_kannada_char) || body.chars().any(is_deva) {
        kannada_to_devanagari_text(body)
      } else {
        body.to_string()
      };
      let out = format!("+++\n{}\n+++\n{}", new_fm_lines.join("\n"), new_body);
      let changed = out != raw;
      return (out, changed);
    }
  }
  let out = kannada_to_devanagari_text(raw);
  let changed = out != raw;
  (out, changed)
}

pub fn devanagarify_kannada_paths(
  paths: &[std::path::PathBuf],
  dry_run: bool,
) -> Result<(usize, usize, usize), String> {
  use rayon::prelude::*;
  use std::sync::atomic::{AtomicUsize, Ordering};
  let mut files = Vec::new();
  for p in paths {
    if p.is_file() {
      files.push(p.clone());
    } else if p.is_dir() {
      for ent in walkdir::WalkDir::new(p)
        .into_iter()
        .filter_entry(|e| e.file_name().to_str() != Some(".git"))
        .filter_map(|e| e.ok())
      {
        if ent.file_type().is_file()
          && ent.path().extension().and_then(|s| s.to_str()) == Some("md")
        {
          files.push(ent.path().to_path_buf());
        }
      }
    } else {
      return Err(format!("Path not found: {}", p.display()));
    }
  }
  files.sort();
  let pool = rayon::ThreadPoolBuilder::new()
    .num_threads(2)
    .build()
    .map_err(|e| e.to_string())?;
  let skipped = AtomicUsize::new(0);
  let flags: Vec<Result<bool, String>> = pool.install(|| {
    files
      .par_iter()
      .map(|path| {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (out, changed) = devanagarify_kannada_markdown_text(&raw);
        if !changed
          && !raw.chars().any(is_kannada_char)
          && !raw.chars().any(is_deva)
          && raw.chars().filter(|c| ('\u{00C0}'..='\u{00FF}').contains(c)).count() > 500
        {
          skipped.fetch_add(1, Ordering::Relaxed);
          return Ok(false);
        }
        if changed && !dry_run {
          std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(changed)
      })
      .collect()
  });
  let mut changed_count = 0usize;
  for r in flags {
    if r? {
      changed_count += 1;
    }
  }
  Ok((files.len(), changed_count, skipped.load(Ordering::Relaxed)))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_is_minor_roman_change_diacritics() {
    assert!(is_minor_roman_change("rāma", "rama"));
    assert!(is_minor_roman_change("śivaṃ", "sivam"));
    assert!(is_minor_roman_change("kṛṣṇa", "krsna"));
    assert!(is_minor_roman_change("ṛtam", "r̥tam"));
    assert!(is_minor_roman_change("tapaḥ", "tapah"));
    assert!(!is_minor_roman_change("rāma", "nāma"));
  }

  #[test]
  fn test_is_minor_roman_change_spaces_and_punctuation() {
    assert!(is_minor_roman_change("sva-dharma", "svadharma"));
    assert!(is_minor_roman_change("tapaḥ + sva", "tapaḥ sva"));
    assert!(is_minor_roman_change("devāḥ, lokāḥ", "devah lokah"));
    assert!(!is_minor_roman_change("agnim īḷe", "agni īḷe"));
  }

  #[test]
  fn test_is_minor_roman_change_leaves_other_scripts() {
    assert!(!is_minor_roman_change("अग्निमीळे", "अग्निमीले"));
  }

  #[test]
  fn test_is_minor_dev_change_anunaasika_and_visarga() {
    assert!(is_minor_dev_change("अँगुलिः", "अंगुलिः"));
    assert!(is_minor_dev_change("देवाः", "देवास्"));
    assert!(is_minor_dev_change("अग्निः", "अग्निर्"));
    assert!(!is_minor_dev_change("रसः", "हसः"));
    assert!(!is_minor_dev_change("रामः", "नामः"));
  }

  #[test]
  fn test_is_minor_dev_change_spaces_and_punctuation() {
    assert!(is_minor_dev_change("संस्कृतम् ।", "संस्कृतम्।"));
    assert!(is_minor_dev_change("रामः गच्छति", "रामस्  गच्छति"));
    assert!(!is_minor_dev_change("रामः", "राम"));
  }

  #[test]
  fn test_accept_minor_changes() {
    let text = "देवाः [[रामः|रामस्]] गच्छति [[मातुलंगकैः|मातुलुङ्गकैः]] । [[tejaḥ sva|tejaḥ  sva]] [[prarabvaṁ|prārabdhaṁ]]";
    assert_eq!(accept_minor_changes(text), "देवाः रामस् गच्छति [[मातुलंगकैः|मातुलुङ्गकैः]] । tejaḥ  sva [[prarabvaṁ|prārabdhaṁ]]");
  }

  #[test]
  fn test_accept_minor_changes_leaves_page_numbers() {
    assert_eq!(accept_minor_changes("रामः [[P64]]"), "रामः [[P64]]");
  }

  #[test]
  fn test_accept_minor_changes_does_not_swallow_page_markers() {
    let text = "[[P12]] tejaḥ sva [[P13]] and more text | with a pipe]] tail";
    assert_eq!(accept_minor_changes(text), text);
    let text = "[[P12]] [[tejaḥ sva|tejaḥsva]] | prose ]";
    assert_eq!(accept_minor_changes(text), "[[P12]] tejaḥsva | prose ]");
  }

  #[test]
  fn test_accept_minor_changes_handles_footnote_refs() {
    let text = "[[names160s|names[^151]]] and [[विद्यास्|विद्यास्]]";
    assert_eq!(accept_minor_changes(text), "[[names160s|names[^151]]] and विद्यास्");
    let text = "[[twelve ;146|twelve;[^146]]]";
    assert_eq!(accept_minor_changes(text), "twelve;[^146]");
  }

  #[test]
  fn test_normalize_mAdhyandina() {
    assert_eq!(normalize_mAdhyandina("प्र᳓त्युष्टाऽअ᳓रातयः", true, true), "प्र᳓त्युष्टा अ᳓रातयः");
    assert_eq!(normalize_mAdhyandina("बह्वी᳓ः बु॒ध्न्य᳙ः देवा॒व्य᳖ँ", true, true), "बह्वीः᳓ बु॒ध्न्यः᳙ देवा॒व्यँ᳖");
    assert_eq!(normalize_mAdhyandina("आ᳓प्यायध्वमघ्न्याऽइ᳓न्द्राय भागं᳓", true, true), "आ᳓प्यायध्वमघ्न्या इ᳓न्द्राय भाग᳓म्");
    assert_eq!(normalize_mAdhyandina("आ। प्या॒य॒ध्व॒म्। अ॒घ्न्याः॒। इन्द्रा॑य। भा॒गं।", true, true), "आ। प्या॒य॒ध्व॒म्। अ॒घ्न्याः॒। इन्द्रा॑य। भा॒गम्।");
    assert_eq!(normalize_mAdhyandina("आप्या॑यध्वमघ्न्या॒ऽइन्द्रा॑य भा॒गं", false, true), "आप्या॑यध्वमघ्न्या॒ऽइन्द्रा॑य भा॒गम्");
    assert_eq!(normalize_mAdhyandina("जुषाणो᳓ऽ अग्नि᳓र् त᳓दग्नेऽसि", true, true), "जुषाणो᳓ अग्नि᳓र् त᳓दग्नेऽसि");
    assert_eq!(normalize_mAdhyandina("स᳓कामाँ२ ॥ऽअ᳓ध्वनस्कुरु", true, true), "स᳓कामाँ२ ॥ अ᳓ध्वनस्कुरु");
    assert_eq!(normalize_mAdhyandina("त्॒वा। द्वि॒ऽपदीम्॑। संँ᳓रा", true, true), "त्वा॒। द्वि॒ऽपदी॑म्। सँ᳓रा");
    assert_eq!(normalize_mAdhyandina("ता᳓न् उ᳓ज्जेषंम्", true, true), "ता᳓न् उ᳓ज्जेषम्");
    assert_eq!(normalize_mAdhyandina("स॒रम्+++(=सरणं)+++ में॒। पूर्वें॑।", true, true), "स॒रम्+++(=सरणं)+++ में॒। पूर्वें॑।");
    assert_eq!(normalize_mAdhyandina("स्वयं-भूः", true, true), "स्वयं-भूः");
  }

  #[test]
  fn test_fix_stray_indic_scripts() {
    assert_eq!(fix_stray_indic_scripts(&format!("अप्र{}श्याग्नीन्", "వి")), "अप्रविश्याग्नीन्");
    assert_eq!(fix_stray_indic_scripts("तథोद्यन्तमादित्यम्"), "तथोद्यन्तमादित्यम्");
    assert_eq!(fix_stray_indic_scripts("అగ్నిమీళే పురోహితమ్"), "అగ్నిమీళే పురోహితమ్");
  }

  #[test]
  fn test_resolve_suggestions() {
    let raw = "[[P12]] अत्र [[अग्नये|अग्नये / अग्नौ]] देवम् [[old|]] [[bad|[[??]]]] कथ्यते।";
    assert_eq!(resolve_suggestions(raw, true), "अत्र अग्नये देवम् [[??]] कथ्यते।");
    assert_eq!(resolve_suggestions("अत्र [[P12]] देवम् ।", true), "अत्र देवम् ।");
    assert_eq!(resolve_suggestions("[[P45]]\nपाठः [[k|ख]]।", false), "[[P45]]\nपाठः ख।");
  }

  #[test]
  fn test_fix_grantha_spaces() {
    assert_eq!(fix_grantha_spaces("अभिरता श्चातुर्वर्ण्य"), "अभिरताश् चातुर्वर्ण्य");
    assert_eq!(fix_grantha_spaces("लालिताङ्घ्रि र्मम योनिभूतः"), "लालिताङ्घ्रिर् मम योनिभूतः");
    assert_eq!(fix_grantha_spaces("सेवका स्सेवया मम"), "सेवकास् सेवया मम");
    assert_eq!(fix_grantha_spaces("गतिर्नासी न्न ज्ञानं"), "गतिर्नासीन् न ज्ञानं");
    assert_eq!(fix_grantha_spaces("कुतोयस्मा त्सर्व"), "कुतोयस्मात् सर्व");
    assert_eq!(fix_grantha_spaces("नमःकुर्या न्मन्त्रो"), "नमःकुर्यान् मन्त्रो");
    assert_eq!(fix_grantha_spaces("अपि द्वेधा च त्सरुः श्चोतति"), "अपि द्वेधा च त्सरुः श्चोतति");
    assert_eq!(fix_grantha_spaces("[[अभिरता श्च|अभिरता श्च]]"), "[[अभिरता श्च|अभिरताश् च]]");
  }

  #[test]
  fn test_normalize_south_indian_devanagari() {
    let raw = "श्रिया च नीळया सेवका स्सेवया निरय-वर्द्धनः [[कळेभरम्|कळेबरम्]] [[P12]]";
    let expected = "श्रिया च नीलया सेवकास् सेवया निरय-वर्धनः [[कळेभरम्|कलेबरम्]] [[P12]]";
    assert_eq!(normalize_south_indian_devanagari(raw, true, true, true), expected);
    assert_eq!(normalize_south_indian_devanagari("अग्निमीळे र्मम", false, true, true), "अग्निमीळेर् मम");
  }

  #[test]
  fn test_fix_devanagari_ocr_artifacts_positive() {
    assert_eq!(fix_devanagari_ocr_artifacts("रज्जि्वति"), "रज्ज्विति");
    assert_eq!(fix_devanagari_ocr_artifacts("तत्ति्रविधं"), "तत्त्रिविधं");
    assert_eq!(fix_devanagari_ocr_artifacts("त्कि्रया"), "त्क्रिया");
    assert_eq!(fix_devanagari_ocr_artifacts("त\u{093f}\u{094d}क\u{094d}रया"), "त्क्रिया");
    assert_eq!(fix_devanagari_ocr_artifacts("शङकते आशङक्य सङघः अङगम्"), "शङ्कते आशङ्क्य सङ्घः अङ्गम्");
    assert_eq!(fix_devanagari_ocr_artifacts("कि़ञ्चेति जन्माभावे़ऽपि अ़त्र"), "किञ्चेति जन्माभावेऽपि अत्र");
    assert_eq!(fix_devanagari_ocr_artifacts(""), "");
  }

  #[test]
  fn test_fix_devanagari_ocr_artifacts_negative() {
    let nukta_words = "क़लम ख़बर ग़ज़ल ज़मीन ड़ाल ढ़ंग फ़ायदा क़ख़ग़ज़ड़ढ़फ़";
    assert_eq!(fix_devanagari_ocr_artifacts(nukta_words), nukta_words);
    let decomposed_nukta = "क\u{093c} ख\u{093c} ग\u{093c} ज\u{093c} ड\u{093c} ढ\u{093c} फ\u{093c}";
    assert_eq!(fix_devanagari_ocr_artifacts(decomposed_nukta), decomposed_nukta);
    let valid_ng = "वाङ्मय सङ्ख्या शङ्का अङ्गुलिः पराङ्मुखः";
    assert_eq!(fix_devanagari_ocr_artifacts(valid_ng), valid_ng);
  }

  #[test]
  fn test_fix_misused_devanagari_symbols_positive() {
    assert_eq!(fix_misused_devanagari_symbols("पु₀ तै₀ अ० च0", false), "पु॰ तै॰ अ॰ च॰");
    assert_eq!(fix_misused_devanagari_symbols("रामाय नमः ।। १ ।।", false), "रामाय नमः ॥ १ ॥");
    assert_eq!(fix_misused_devanagari_symbols("ँ़ तत् सत्", false), "ॐ तत् सत्");
    let raw = "कि़ञ्चेति पु० ।।";
    assert_eq!(fix_misused_devanagari_symbols(raw, false), "कि़ञ्चेति पु॰ ॥");
    assert_eq!(fix_misused_devanagari_symbols(raw, true), "किञ्चेति पु॰ ॥");
  }

  #[test]
  fn test_fix_misused_devanagari_symbols_negative() {
    assert_eq!(fix_misused_devanagari_symbols("10 20 १० २० श्लो१० अ01 अ0२ 0", false), "10 20 १० २० श्लो१० अ01 अ0२ 0");
    assert_eq!(fix_misused_devanagari_symbols("एतत् । तत् ।।। इति ।।।।।।।।", false), "एतत् । तत् ।।। इति ।।।।।।।।");
    let doc = "+++\ntitle = \"पु० 0 ।। ँ़\"\nweight = 10\n+++\nप० नमः ।। ँ़\n";
    let expected = "+++\ntitle = \"पु० 0 ।। ँ़\"\nweight = 10\n+++\nप॰ नमः ॥ ॐ\n";
    assert_eq!(fix_misused_devanagari_symbols(doc, false), expected);
    assert_eq!(fix_misused_devanagari_symbols("", false), "");
  }

  #[test]
  fn test_fix_tamil_ocr_midword_spaces_positive() {
    assert_eq!(fix_tamil_ocr_midword_spaces("பெ ற ஆ ள புக ழ் அவ ன் க ண் ம ணி"), "பெற ஆள புகழ் அவன் கண் மணி");
    assert_eq!(fix_tamil_ocr_midword_spaces("ப ள் ள  ம்"), "பள்ள  ம்");
    assert_eq!(fix_tamil_ocr_midword_spaces("வீட் டில் நாட் டு ஆண் டாள் கொட் டை பட் ட்"), "வீட்டில் நாட்டு ஆண்டாள் கொட்டை பட்ட்");
    assert_eq!(fix_tamil_ocr_midword_spaces("ரக்ஷி க்க ரக்ஷி த்து ரக்ஷி ப்பார் பக்ஷி க்கள்"), "ரக்ஷிக்க ரக்ஷித்து ரக்ஷிப்பார் பக்ஷிக்கள்");
  }

  #[test]
  fn test_fix_tamil_ocr_midword_spaces_negative() {
    let valid = "தமிழ் மொழி அவன் வந்தான் நல்ல பையன் பக்ஷி பறந்தது பக்ஷி கூட்டம்";
    assert_eq!(fix_tamil_ocr_midword_spaces(valid), valid);
    assert_eq!(fix_tamil_ocr_midword_spaces("பெரிய டமருகம்"), "பெரிய டமருகம்");
    assert_eq!(fix_tamil_ocr_midword_spaces("அவன்\nள 1 ள foo ண"), "அவன்\nள 1 ள foo ண");
    assert_eq!(fix_tamil_ocr_midword_spaces(""), "");
  }

  #[test]
  fn test_fix_kannada_ocr_devanagari_positive_and_negative() {
    assert_eq!(fix_kannada_ocr_devanagari("स॰सारः फल॰। (छा॰, ३.१४.१) अ॰", false), "संसारः फलं। (छा॰, ३.१४.१) अ॰");
    assert_eq!(fix_kannada_ocr_devanagari("कि॰ कथ॰।", false), "किं कथं।");
    assert_eq!(fix_kannada_ocr_devanagari("राम8 गच्छति। कृष्ण 8 उवाच। राम'8", false), "रामः गच्छति। कृष्णः उवाच। रामः");
    let preserved = "(8) 18 8नॆय तथा श्लोक 8 अध्याय 8. पुट 8";
    assert_eq!(fix_kannada_ocr_devanagari(preserved, false), preserved);
    assert_eq!(fix_kannada_ocr_devanagari("गीता\n8. अत्र उच्यते", false), "गीता\n8. अत्र उच्यते");
    assert_eq!(fix_kannada_ocr_devanagari("गीता\u{0cd5} भाष्यम् \u{0cd5} अपि\u{0cd6}", false), "गीता भाष्यम् अपि");
    let doc = "+++\ntitle = \"स॰सारः राम8\"\n+++\nस॰सारः राम8।\n";
    assert_eq!(fix_kannada_ocr_devanagari(doc, false), "+++\ntitle = \"स॰सारः राम8\"\n+++\nसंसारः रामः।\n");
    assert_eq!(fix_kannada_ocr_devanagari("", false), "");
  }

  #[test]
  fn test_rejoin_devanagari_linewrap_hyphens() {
    assert_eq!(rejoin_devanagari_linewrap_hyphens("शारीरक-\nभाष्यम् अस्ति- अत्र"), "शारीरकभाष्यम् अस्तिअत्र");
    assert_eq!(fix_kannada_ocr_devanagari("स॰सा-\nर8", true), "संसारः");
    let kept = "भगवद्-गीता तथा कर्म - ज्ञान १-\n२";
    assert_eq!(rejoin_devanagari_linewrap_hyphens(kept), kept);
  }

  #[test]
  fn test_fix_lazy_anusvaara_preserve_brackets() {
    let src = "संसारः [[संग्रह|संग्रहः]] तथा [[अंते|अंते]] एवं [[तत्र|??]] [[P12]] अंकः।";
    let default_out = fix_lazy_anusvaara(src, "devanagari", false);
    assert!(default_out.contains("[[सङ्ग्रह|सङ्ग्रहः]]"));
    assert!(default_out.contains("[[अन्ते|अन्ते]]"));

    let safe_out = fix_lazy_anusvaara(src, "devanagari", true);
    assert_eq!(safe_out, "संसारः [[संग्रह|सङ्ग्रहः]] तथा [[अंते|अन्ते]] एवं [[तत्र|??]] [[P12]] अङ्कः।");
  }

  #[test]
  fn test_fix_lazy_anusvaara_preserve_brackets_whitespace() {
    assert_eq!(fix_lazy_anusvaara("a [[x|y]] [[p|q]] b", "devanagari", true), "a [[x|y]] [[p|q]] b");
    assert_eq!(fix_lazy_anusvaara("[[a|b]] [[c|d]]", "devanagari", true), "[[a|b]] [[c|d]]");
    assert_eq!(fix_lazy_anusvaara("a  [[x|y]]  b", "devanagari", true), "a  [[x|y]]  b");
    assert_eq!(fix_lazy_anusvaara("[[a|b]]  [[c|d]]", "devanagari", true), "[[a|b]]  [[c|d]]");
    assert_eq!(fix_lazy_anusvaara("x [[a|b]]  [[c|d]] y", "devanagari", true), "x [[a|b]]  [[c|d]] y");
    assert_eq!(fix_lazy_anusvaara("foo [[??]] bar", "devanagari", true), "foo [[??]] bar");
    assert_eq!(fix_lazy_anusvaara("foo  [[??]]  bar", "devanagari", true), "foo  [[??]]  bar");
    assert_eq!(fix_lazy_anusvaara("foo [[P12]] bar", "devanagari", true), "foo [[P12]] bar");
    assert_eq!(fix_lazy_anusvaara("foo  [[P12]]  bar", "devanagari", true), "foo  [[P12]]  bar");
    assert_eq!(fix_lazy_anusvaara("a [[old  with|संस्कृतं]] b", "devanagari", true), "a [[old  with|संस्कृतं]] b");
    assert_eq!(fix_lazy_anusvaara("X [[संग्रह|संग्रहः]] Y", "devanagari", true), "X [[संग्रह|सङ्ग्रहः]] Y");
    assert_eq!(fix_lazy_anusvaara("संग्रहः [[??]] अंते", "devanagari", true), "सङ्ग्रहः [[??]] अन्ते");
    assert_eq!(fix_lazy_anusvaara("संग्रहः [[P12]] अंते", "devanagari", true), "सङ्ग्रहः [[P12]] अन्ते");
    assert_eq!(fix_lazy_anusvaara("संग्रहः  अंते", "devanagari", true), "सङ्ग्रहः  अन्ते");
    assert_eq!(fix_lazy_anusvaara("संग्रहः  अंते", "devanagari", false), "सङ्ग्रहः  अन्ते");
  }

  #[test]
  fn test_devanagarify_kannada_markdown_text_positive_and_legacy_skip() {
    assert_eq!(kannada_to_devanagari_text("ಕೋsಪಿ ಹೃದಯೇSಪಿ ಪ್ರಣತೋS ಹಮ್"), "कोऽपि हृदयेऽपि प्रणतोऽ हम्");
    assert_eq!(kannada_to_devanagari_text("ನಿರ್ಮಲ ఎందు ಕನ್ನಡ அறி ம் ೕ೧."), "निर्मल ऎंदु कन्नड अऱि म् १.");

    let doc = "+++\ntitle = \"ಅಧ್ಯಾತ್ಮವಿದ್ಯೆ\"\nunicode_script = \"kannada\"\n+++\nಕನ್ನಡ\n";
    let (out, changed) = devanagarify_kannada_markdown_text(doc);
    assert!(changed);
    assert_eq!(out, "+++\ntitle = \"अध्यात्मविद्यॆ\"\nunicode_script = \"devanagari\"\n+++\nकन्नड\n");

    let opti = "+++\ntitle = \"brahma sUtra bhAShya — 1 2.1 (Part 1)\"\n+++\nಬ್ರಹ್ಮಸೂತ್ರಭಾಷ್ಯ\n";
    let (out2, changed2) = devanagarify_kannada_markdown_text(opti);
    assert!(changed2);
    assert_eq!(
      out2,
      "+++\ntitle = \"brahma sUtra bhAShya — 1 2.1 (Part 1)\"\nunicode_script = \"devanagari\"\n+++\nब्रह्मसूत्रभाष्य\n"
    );

    let legacy = format!("+++\ntitle = \"legacy\"\n+++\n{}\n", "CzsÁåvÀä".repeat(150));
    let (out3, changed3) = devanagarify_kannada_markdown_text(&legacy);
    assert!(!changed3);
    assert_eq!(out3, legacy);
  }

  #[test]
  fn test_devanagarify_telugu_markdown_text() {
    assert_eq!(
      telugu_to_devanagari_text("కోsపి యెన్నెన్నిల్ మై మॆౖ ౧౮౬ ॥ తిరుమోౙइ"),
      "कोऽपि यॆन्नॆन्निल् मै मै १८६ ॥ तिरुमोज़इ"
    );
    let doc = "+++\ntitle = \"తత్త్వత్రయమ్\"\nunicode_script = \"telugu\"\n+++\nశ్రీమతే రామానుజాయ नमः\n";
    let (out, changed) = devanagarify_telugu_markdown_text(doc);
    assert!(changed);
    assert_eq!(out, "+++\ntitle = \"तत्त्वत्रयम्\"\nunicode_script = \"devanagari\"\n+++\nश्रीमते रामानुजाय नमः\n");

    let en_doc = "+++\ntitle = \"English Work\"\nunicode_script = \"latin\"\n+++\nQuote: శ్రీః\n";
    let (out2, changed2) = devanagarify_telugu_markdown_text(en_doc);
    assert!(changed2);
    assert_eq!(out2, "+++\ntitle = \"English Work\"\nunicode_script = \"latin\"\n+++\nQuote: श्रीः\n");
  }
}
