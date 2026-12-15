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
}
