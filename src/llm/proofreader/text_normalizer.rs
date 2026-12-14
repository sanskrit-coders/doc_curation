//! Port of pure text-cleanup and sandhi helpers from `doc_curation.llm.proofreader.dataset.text_normalizer`.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;

use super::guards::canonical_sandhi_skeleton;
use md_curation::content_processor::details as md_details;

fn anno_plus_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"(?s)\+\+\+\(.*?\)\+\+\+").unwrap())
}

fn sug_span_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap())
}

fn indep_to_matra(c: char) -> Option<&'static str> {
  match c {
    'अ' => Some(""),
    'आ' => Some("ा"),
    'इ' => Some("ि"),
    'ई' => Some("ी"),
    'उ' => Some("ु"),
    'ऊ' => Some("ू"),
    'ऋ' => Some("ृ"),
    'ॠ' => Some("ॄ"),
    'ए' => Some("े"),
    'ऐ' => Some("ै"),
    'ओ' => Some("ो"),
    'औ' => Some("ौ"),
    _ => None,
  }
}

fn a_vowel_merger(c: char) -> Option<&'static str> {
  match c {
    'अ' | 'आ' => Some("ा"),
    'इ' | 'ई' => Some("े"),
    'उ' | 'ऊ' => Some("ो"),
    'ऋ' => Some("र्"),
    'ए' | 'ऐ' => Some("ै"),
    'ओ' | 'औ' => Some("ौ"),
    _ => None,
  }
}

pub fn extract_detail_title_body_pairs(text: &str) -> Vec<(String, String)> {
  md_details::common::parse_details(text, None, false, true, false, false)
    .unwrap_or_default()
    .into_iter()
    .map(|b| (b.title, b.body_raw))
    .collect()
}

pub fn clean_prastuti_target(text: &str) -> String {
  let t = anno_plus_re().replace_all(text, "").to_string();
  let plus_re = Regex::new(r"([\u0915-\u0939])([\u093e-\u094c])?[-–—]+\s*\+([\u0905-\u0914])").unwrap();
  let t = plus_re
    .replace_all(&t, |caps: &regex::Captures| {
      let c1 = caps.get(1).unwrap().as_str();
      let m2 = caps.get(2).map(|m| m.as_str()).unwrap_or("");
      let v3 = caps.get(3).unwrap().as_str().chars().next().unwrap();
      if (m2.is_empty() || m2 == "ा") && a_vowel_merger(v3).is_some() {
        format!("{}{}", c1, a_vowel_merger(v3).unwrap())
      } else {
        format!("{}{}{}", c1, m2, v3)
      }
    })
    .to_string();
  let t = FRegex::new(r"(?<=\S)[-–—]+\s+[-–—]+(?=\S)")
    .unwrap()
    .replace_all(&t, "–")
    .to_string();
  let t = FRegex::new(r"(?<=\S)--(?=\S)")
    .unwrap()
    .replace_all(&t, "–")
    .to_string();
  let multi_sp = Regex::new(r"[ \t]{2,}").unwrap();
  let mut lines = Vec::new();
  for line in t.split('\n') {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let soft = line.ends_with("  ");
    let cleaned = multi_sp.replace_all(line.trim(), " ").to_string();
    if cleaned.is_empty() {
      lines.push(String::new());
    } else if soft {
      lines.push(format!("{}  ", cleaned));
    } else {
      lines.push(cleaned);
    }
  }
  let joined = lines.join("\n").trim().to_string();
  Regex::new(r"\n{3,}").unwrap().replace_all(&joined, "\n\n").to_string()
}

pub fn fuse_across_newline_seam(left_word: &str, right_word: &str) -> Option<String> {
  if left_word.is_empty() || right_word.is_empty() {
    return None;
  }
  let r0 = right_word.chars().next()?;
  let last = left_word.chars().last()?;
  let right_tail: String = right_word.chars().skip(1).collect();

  if last == 'ः' {
    let base: String = left_word.chars().take(left_word.chars().count() - 1).collect();
    if matches!(r0, 'त' | 'थ' | 'स') {
      return Some(format!("{}स्{}", base, right_word));
    }
    if matches!(r0, 'च' | 'छ' | 'श') {
      return Some(format!("{}श्{}", base, right_word));
    }
    if matches!(r0, 'ट' | 'ठ' | 'ष') {
      return Some(format!("{}ष्{}", base, right_word));
    }
    if let Some(b_last) = base.chars().last() {
      if ('\u{0915}'..='\u{0939}').contains(&b_last) && r0 == 'अ' {
        return Some(format!("{}ोऽ{}", base, right_tail));
      }
      if !('\u{0915}'..='\u{0939}').contains(&b_last)
        && "अआइईउऊएऐओऔगघजझदधबभमयरलव".contains(r0)
      {
        if let Some(mat) = indep_to_matra(r0) {
          return Some(format!("{}र{}{}", base, mat, right_tail));
        }
        return Some(format!("{}र्{}", base, right_word));
      }
    }
  }

  if let Some(mat) = indep_to_matra(r0) {
    let left_len = left_word.chars().count();
    let stem: String = if last == 'ा' {
      left_word.chars().take(left_len - 1).collect()
    } else {
      left_word.to_string()
    };
    if ('\u{0915}'..='\u{0939}').contains(&last) || last == 'ा' {
      if let Some(rep) = a_vowel_merger(r0) {
        return Some(format!("{}{}{}", stem, rep, right_tail));
      }
    }
    if matches!(last, 'ि' | 'ी') && matches!(r0, 'इ' | 'ई') {
      return Some(format!("{}ी{}", stem_drop1(left_word), right_tail));
    }
    if matches!(last, 'ु' | 'ू') && matches!(r0, 'उ' | 'ऊ') {
      return Some(format!("{}ू{}", stem_drop1(left_word), right_tail));
    }
    if matches!(last, 'ि' | 'ी') {
      return Some(format!("{}्य{}{}", stem_drop1(left_word), mat, right_tail));
    }
    if matches!(last, 'ु' | 'ू') {
      return Some(format!("{}्व{}{}", stem_drop1(left_word), mat, right_tail));
    }
  }
  None
}

fn stem_drop1(w: &str) -> String {
  let cnt = w.chars().count();
  w.chars().take(cnt.saturating_sub(1)).collect()
}

pub fn is_verse_block(text: &str) -> bool {
  let lines: Vec<&str> = text
    .trim()
    .lines()
    .map(str::trim)
    .filter(|l| !l.is_empty())
    .collect();
  (2..=6).contains(&lines.len())
    && lines.last().unwrap().contains('॥')
    && lines[..lines.len() - 1].iter().any(|l| l.ends_with('।'))
}

pub fn has_meaningful_prose_clause_breaks(text: &str) -> bool {
  if is_verse_block(text) {
    return false;
  }
  let lines: Vec<&str> = text
    .trim()
    .lines()
    .map(str::trim)
    .filter(|l| !l.is_empty() && !l.starts_with('>'))
    .collect();
  lines.len() >= 2
    && lines[..lines.len() - 1]
      .iter()
      .any(|l| !l.ends_with(['।', '॥', ':', '-']))
}

pub fn skeleton_old_side(text: &str) -> String {
  let old_only = sug_span_re().replace_all(text, "$1").to_string();
  let old_only = Regex::new(r"\[\[(?:P\d+[a-zA-Z]?|\?\?)\]\]")
    .unwrap()
    .replace_all(&old_only, "")
    .to_string();
  canonical_sandhi_skeleton(&old_only)
}
