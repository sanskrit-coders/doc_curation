//! Hindi-vs-Sanskrit paragraph classifier for mixed-language texts.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;

const HINDI_WORDS: &str = "है|हैं|थी|थे|होगा|होगी|में|ने|को|से|द्वारा|लिये|का|के|की|गया|गयी|गये|हुआ|हुई|हुए|रहा|रही|रहे|किया|किये|कहा|कहते|बताया|बताते|नहीं|कैसे|क्या|यह|वह|वे|इस|उस|इन|उन|जिन|जिस|अपनी|अपने|तुम|आप|लोग|वाला|वाली|वाले|और|क्योंकि|लेकिन|जब|तब|यहाँ|वहाँ|होता|होती|होते|करना|करें|करो|लो|भी|ही|जो|कि";

const SANSKRIT_WORDS: &str = "इति|इत्य|इत्याह|चेत्|ननु|अत्र|तत्र|यत्र|तदा|यथा|कथम्|किम्|किमर्थम्|कुतः|तर्हि|यद्वा|अथवा|एवम्|एव|तद्|तत्|एतद्|एतत्|इदम्|अस्य|तस्य|एतस्य|भवति|भवेत्|उच्यते|आह|प्राह|उवाच|अवोचत्|अर्थः|इत्यर्थः|अतः|खलु|हि|तु|अपि|अस्ति|नास्ति|सकल|मध्ये";

const STRONG_HINDI: &[&str] = &["है", "हैं", "में", "नहीं", "क्या"];

fn hindi_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(&format!(r"(?<![\u{{0900}}-\u{{097F}}])(?:{HINDI_WORDS})(?![\u{{0900}}-\u{{097F}}])")).unwrap())
}

fn sanskrit_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(&format!(r"(?<![\u{{0900}}-\u{{097F}}])(?:{SANSKRIT_WORDS})(?![\u{{0900}}-\u{{097F}}])")).unwrap())
}

fn sanskrit_glued_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r"ित्य(?=[\u{0900}-\u{097F}])").unwrap())
}

fn sanskrit_halant_m_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r"म्(?![\u{0900}-\u{097F}])").unwrap())
}

fn sanskrit_visarga_end_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r"ः(?![\u{0900}-\u{097F}])").unwrap())
}

fn sanskrit_genpl_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r"ानां(?![\u{0900}-\u{097F}])|ानाम्(?![\u{0900}-\u{097F}])").unwrap())
}

fn hyphen_nl_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"-\s*\n\s*").unwrap())
}

fn count_sanskrit_hits(text: &str) -> usize {
  2 * text.matches('ऽ').count()
    + sanskrit_re().find_iter(text).count()
    + sanskrit_glued_re().find_iter(text).count()
    + sanskrit_halant_m_re().find_iter(text).count()
    + sanskrit_visarga_end_re().find_iter(text).count()
    + sanskrit_genpl_re().find_iter(text).count()
}

pub fn score_paragraph(text: &str) -> (usize, usize) {
  let h = hindi_re().find_iter(text).count();
  let s = count_sanskrit_hits(text);
  (h, s)
}

pub fn classify_paragraph(text: &str) -> &'static str {
  let joined = hyphen_nl_re().replace_all(text, "");
  let mut h_first: Option<&str> = None;
  let mut h = 0usize;
  for mat in hindi_re().find_iter(&joined) {
    if let Ok(m) = mat {
      if h == 0 {
        h_first = Some(m.as_str());
      }
      h += 1;
    }
  }
  let s = count_sanskrit_hits(&joined);
  if h >= 2 && (s == 0 || (h as f64) / (s as f64) >= 1.5) {
    return "hindi";
  }
  if s >= 1 && (h == 0 || (s as f64) / (h as f64) >= 1.5) {
    return "sanskrit";
  }
  if h == 1 && s == 0 {
    if let Some(first) = h_first {
      if STRONG_HINDI.contains(&first) {
        return "hindi";
      }
    }
  }
  "unknown"
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_classify_paragraph() {
    assert_eq!(classify_paragraph("यह एक अच्छी पुस्तक है ।"), "hindi");
    assert_eq!(classify_paragraph("गोविन्दः अमृतम् इत्युक्तम्।"), "sanskrit");
    assert_eq!(classify_paragraph("अथ त-\nथा हि"), "sanskrit");
    assert_eq!(classify_paragraph("को"), "unknown");
    assert_eq!(classify_paragraph("है"), "hindi");
    let (h, s) = score_paragraph("अस्य अर्थः स्पष्टः है");
    assert_eq!(h, 1);
    assert!(s >= 3);
  }
}
