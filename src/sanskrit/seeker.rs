//! Port of `doc_curation.sanskrit.seeker`.

use fancy_regex::Regex as FR;
use regex::Regex;
use std::sync::OnceLock;

static DEVANAGARI_RE: OnceLock<Regex> = OnceLock::new();
static TAMIL_WORD_RE: OnceLock<Regex> = OnceLock::new();
static TAMIL_DEVANAGARI_WORD_RE: OnceLock<Regex> = OnceLock::new();
static LEADING_BRACKET_REF_RE: OnceLock<FR> = OnceLock::new();
static DOUBLE_DANDA_PAT: OnceLock<Regex> = OnceLock::new();
static SINGLE_DANDA_PAT: OnceLock<FR> = OnceLock::new();
static PUNCT_PAT: OnceLock<Regex> = OnceLock::new();
static CLOSE_EMPHASIS_RE: OnceLock<Regex> = OnceLock::new();
static _HINDI_RE: OnceLock<FR> = OnceLock::new();

fn dev_re() -> &'static Regex {
  DEVANAGARI_RE.get_or_init(|| Regex::new(r"[\u0900-\u097F]").unwrap())
}
fn tamil_word_re() -> &'static Regex {
  TAMIL_WORD_RE.get_or_init(|| Regex::new(r"[\u0B80-\u0BFF]+").unwrap())
}
fn tamil_deva_word_re() -> &'static Regex {
  TAMIL_DEVANAGARI_WORD_RE.get_or_init(|| Regex::new(r"[\u0900-\u097F]*[ऱऩऴ][\u0900-\u097F]*").unwrap())
}
fn leading_bracket_ref_re() -> &'static FR {
  LEADING_BRACKET_REF_RE.get_or_init(|| {
    FR::new(r"^\((?=[^()]*[0-9\u0966-\u096F])[A-Za-z\u0900-\u097F0-9\s\.\-–—।॥,]{1,60}\)[ \t]*").unwrap()
  })
}
fn double_danda_pat() -> &'static Regex {
  DOUBLE_DANDA_PAT.get_or_init(|| Regex::new(r"॥\s*[०-९0-9\s\.\-–—]*॥|॥").unwrap())
}
fn single_danda_pat() -> &'static FR {
  SINGLE_DANDA_PAT.get_or_init(|| FR::new(r"(?<!।)।(?!।)").unwrap())
}
fn punct_pat() -> &'static Regex {
  PUNCT_PAT.get_or_init(|| Regex::new(r"[?!;]").unwrap())
}
fn close_emphasis_re() -> &'static FR {
  static R: OnceLock<FR> = OnceLock::new();
  R.get_or_init(|| {
    FR::new(r#"(?:[ \t]*(?:\*\*|__|[*]|[”’"'](?=\s|$|\*|\[)|\[\[P[^\]\n]+\]\]|\[\^[^\]\n]+\]))+"#).unwrap()
  })
}
fn hindi_re() -> &'static FR {
  _HINDI_RE.get_or_init(|| {
    let hindi_words = "है|हैं|थी|थे|होगा|होगी|में|ने|को|से|द्वारा|लिये|का|के|की|गया|गयी|गये|हुआ|हुई|हुए|रहा|रही|रहे|किया|किये|कहा|कहते|बताया|बताते|नहीं|कैसे|क्या|यह|वह|वे|इस|उस|इन|उन|जिन|जिस|अपनी|अपने|तुम|आप|लोग|वाला|वाली|वाले|और|क्योंकि|लेकिन|जब|तब|यहाँ|वहाँ|होता|होती|होते|करना|करें|करो|लो|भी|ही|जो|कि";
    FR::new(&format!(r"(?<![\u0900-\u097F])(?:{hindi_words})(?![\u0900-\u097F])")).unwrap()
  })
}

/// Return whether text is Devanagari with few Hindi or Tamil markers.
///
/// Distinct Hindi vocabulary matches, Tamil-script tokens, and Devanagari
/// tokens with Tamil-specific letters are counted once each. Text without
/// Devanagari is not Sanskrit in Nagari.
pub fn is_sanskrit_nagari(text: &str, non_skt_threshold: i32) -> bool {
  if non_skt_threshold < 0 {
    panic!("non_skt_threshold must be non-negative");
  }
  if text.is_empty() || !dev_re().is_match(text) {
    return false;
  }
  let mut hindi_strings: std::collections::HashSet<String> = std::collections::HashSet::new();
  for m in hindi_re().find_iter(text) {
    if let Ok(m) = m {
      hindi_strings.insert(m.as_str().to_string());
    }
  }
  let mut tamil_strings: std::collections::HashSet<String> = std::collections::HashSet::new();
  for m in tamil_word_re().find_iter(text) {
    tamil_strings.insert(m.as_str().to_string());
  }
  let mut tamil_transliterations: std::collections::HashSet<String> = std::collections::HashSet::new();
  for m in tamil_deva_word_re().find_iter(text) {
    tamil_transliterations.insert(m.as_str().to_string());
  }
  let non_skt_markers = (hindi_strings.len() + tamil_strings.len() + tamil_transliterations.len()) as i32;
  non_skt_markers <= non_skt_threshold
}

/// Approximate svara/syllable count (svara-count clue for verse detection).
pub fn approx_syllables(line: &str) -> usize {
  // No chandas in Rust; use the fallback (same as Python fallback).
  let t = Regex::new(r"[^ऀ-ॣ]").unwrap().replace_all(line, "").to_string();
  let t = Regex::new(r"[।॥]").unwrap().replace_all(&t, "").to_string();
  if t.is_empty() {
    return 0;
  }
  let indep = Regex::new(r"[अ-औ]").unwrap().find_iter(&t).count();
  let signs = Regex::new(r"[ा-ौ]").unwrap().find_iter(&t).count();
  // inher = consonants not followed by virama or vowel sign
  let inher = FR::new(r"[क-ह](?![्ा-ौ])").unwrap().find_iter(&t).filter(|m| m.is_ok()).count();
  indep + signs + inher
}

/// True if a paragraph is an unquoted verse (do not split internally).
pub fn is_verse_block(para: &str) -> bool {
  let lines: Vec<String> = para.trim().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
  if lines.len() < 2 || lines.len() > 4 {
    return false;
  }
  let last = &lines[lines.len() - 1];
  if !Regex::new(r"॥\s*[०-९0-9\s\.\-–—]*॥?\s*$").unwrap().is_match(last) {
    return false;
  }
  if Regex::new(r#"[‘’“\"']"#).unwrap().is_match(para) {
    return false;
  }
  if para.contains('(') || para.contains(')') || para.contains('[') {
    return false;
  }
  for l in &lines {
    if Regex::new(r"[?!;:—–]").unwrap().is_match(l) {
      return false;
    }
    if !Regex::new(r"[।॥]\s*[०-९0-9\s\.\-–—]*[।॥]?\s*$").unwrap().is_match(l) {
      return false;
    }
  }
  let counts: Vec<usize> = lines.iter().map(|l| approx_syllables(l)).collect();
  if counts.iter().any(|&c| c < 8) {
    return false;
  }
  let maxc = *counts.iter().max().unwrap() as f64;
  let minc = (*counts.iter().min().unwrap()).max(1) as f64;
  if maxc / minc > 1.6 {
    return false;
  }
  true
}

fn add_balanced_paren_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
  let bytes = text.as_bytes();
  let mut i = 0usize;
  while i < bytes.len() {
    if bytes[i] == b'(' {
      let start = i;
      let mut depth: i32 = 0;
      let mut j = i;
      while j < bytes.len() {
        if bytes[j] == b'(' { depth += 1; }
        else if bytes[j] == b')' {
          depth -= 1;
          if depth == 0 { j += 1; break; }
        }
        // advance by utf8 char
        let ch = text[j..].chars().next().unwrap();
        j += ch.len_utf8();
      }
      if depth == 0 {
        spans.push((start, j));
        i = j;
        continue;
      } else {
        // unbalanced: fall back to simple [^()]* span
        // find next ')'
        if let Some(rel) = text[start+1..].find(')') {
          let end = start + 1 + rel + 1;
          spans.push((start, end));
          i = end;
          continue;
        }
      }
    }
    let ch = text[i..].chars().next().unwrap();
    i += ch.len_utf8();
  }
}

fn add_balanced_double_bracket_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
  let bytes = text.as_bytes();
  let mut i = 0usize;
  let mut depth = 0usize;
  let mut start = 0usize;
  while i + 1 < bytes.len() {
    if bytes[i] == b'[' && bytes[i + 1] == b'[' {
      if depth == 0 { start = i; }
      depth += 1;
      i += 2;
      continue;
    }
    if bytes[i] == b']' && bytes[i + 1] == b']' && depth > 0 {
      depth -= 1;
      i += 2;
      if depth == 0 {
        spans.push((start, i));
      }
      continue;
    }
    i += 1;
  }
}

fn add_regex_spans(text: &str, pat: &str, spans: &mut Vec<(usize, usize)>) {
  if let Ok(re) = Regex::new(pat) {
    for m in re.find_iter(text) {
      if m.end() > m.start() { spans.push((m.start(), m.end())); }
    }
  }
}

fn protected(pos: usize, merged: &[(usize, usize)]) -> bool {
  for (s, e) in merged {
    if *s <= pos && pos < *e { return true; }
    if pos < *s { return false; }
  }
  false
}

/// Split Sanskrit prose (e.g. bhāṣya) into sentences.
///
/// - Splits on ``।``, ``॥`` (with optional verse numbers like ``॥ १३ ॥``),
///   ``?``, ``!`` and ``;`` occurring *outside* protected spans.
/// - Does NOT split inside round/square brackets ``(...)``/``[...]``
///   (reference numbers like ``(तै. उ. २। ५। १)`` contain ``।``),
///   nor inside short quotations ``‘...’``/``'...'``/``“...”``/``"..."``.
/// - Does NOT split unquoted verse blocks (e.g. Gītā śloka on two
///   lines ending in ``॥``): detected via ``॥``, svara-count equality.
/// - Closing markdown emphasis markers (``**`` / ``__``) sitting right
///   after a terminator stay glued to the sentence they close.
/// - A short bracketed citation opening a sentence (e.g. ``(छां.३.१२.१)``)
///   is appended to the previous sentence.
/// - Returns list of stripped non-empty sentences, preserving original
///   characters. Trailing fragment without terminator is returned as-is.
pub fn split_to_sentences(text: &str, respect_verse_blocks: bool) -> Vec<String> {
  if text.is_empty() { return vec![]; }
  let text = text.replace("\r\n", "\n").trim().to_string();
  if text.is_empty() { return vec![]; }

  // Respect paragraph breaks
  let para_re = Regex::new(r"\n\s*\n").unwrap();
  let paragraphs: Vec<&str> = para_re.split(&text).filter(|p| !p.trim().is_empty()).collect();
  if paragraphs.len() > 1 {
    let mut out = Vec::new();
    for p in paragraphs {
      out.extend(split_to_sentences(p, respect_verse_blocks));
    }
    return out;
  }

  if respect_verse_blocks && is_verse_block(&text) {
    return vec![text.trim().to_string()];
  }

  let mut spans: Vec<(usize, usize)> = Vec::new();
  add_balanced_paren_spans(&text, &mut spans);
  add_balanced_double_bracket_spans(&text, &mut spans);
  add_regex_spans(&text, r"(?s)\[\[.*?\]\]", &mut spans);
  add_regex_spans(&text, r"\[[^\[\]]*\]", &mut spans);
  add_regex_spans(&text, "‘[^’]*’", &mut spans);
  add_regex_spans(&text, "“[^”]*”", &mut spans);
  add_regex_spans(&text, r#"'[^'\n]*'"#, &mut spans);
  add_regex_spans(&text, r#""[^"\n]*""#, &mut spans);

  spans.sort();
  let mut merged: Vec<(usize, usize)> = Vec::new();
  for (s, e) in spans {
    if let Some(last) = merged.last_mut() {
      if s <= last.1 { last.1 = last.1.max(e); continue; }
    }
    merged.push((s, e));
  }

  let mut bounds: Vec<(char, usize, usize)> = Vec::new();
  for m in double_danda_pat().find_iter(&text) {
    if !protected(m.start(), &merged) {
      bounds.push(('d', m.start(), m.end()));
    }
  }
  // single danda via fancy-regex
  for m in single_danda_pat().find_iter(&text) {
    if let Ok(m) = m {
      if !protected(m.start(), &merged) {
        let mut skip = false;
        for (_, ds, de) in &bounds {
          if *ds <= m.start() && m.start() < *de { skip = true; break; }
        }
        if !skip { bounds.push(('s', m.start(), m.end())); }
      }
    }
  }
  for m in punct_pat().find_iter(&text) {
    if !protected(m.start(), &merged) {
      bounds.push(('p', m.start(), m.end()));
    }
  }
  bounds.sort_by_key(|x| x.1);

  let mut sentences: Vec<String> = Vec::new();
  let mut start: usize = 0;
  for (_, _bs, be) in bounds {
    let mut end = be;
    if let Ok(Some(m)) = close_emphasis_re().find(&text[end..]) {
      if m.start() == 0 {
        let candidate_end = end + m.end();
        // Only consume trailing [[P...]] / [^...] / quotes if followed by whitespace, *, end-of-line, or end-of-text (not inline prose like `। [[P19]] किञ्च`).
        let tail_after = &text[candidate_end..];
        let matched = &text[end..candidate_end];
        if !matched.contains("[[") && !matched.contains("[^") {
          end = candidate_end;
        } else if tail_after.is_empty() || tail_after.starts_with('\n') || tail_after.trim_start().is_empty() {
          end = candidate_end;
        } else if let Some(m2) = Regex::new(r"^[ \t]*(?:\*\*|__|\*)+").unwrap().find(&text[end..]) {
          end = end + m2.end();
        }
      }
    }
    let sent = text[start..end].trim().to_string();
    if !sent.is_empty() { sentences.push(sent); }
    start = end;
  }
  let tail = text[start..].trim().to_string();
  if !tail.is_empty() { sentences.push(tail); }

  // Glue leading bracketed citation to previous sentence.
  let mut out: Vec<String> = Vec::new();
  for s in sentences.into_iter().filter(|x| !x.is_empty()) {
    let mut cur = s;
    loop {
      if out.is_empty() { break; }
      if let Ok(Some(m)) = leading_bracket_ref_re().find(&cur) {
        let prefix = cur[..m.end()].trim().to_string();
        let rest = cur[m.end()..].trim().to_string();
        if let Some(last) = out.last_mut() {
          last.push(' ');
          last.push_str(&prefix);
        }
        cur = rest;
        if cur.is_empty() { break; }
        continue;
      }
      break;
    }
    if !cur.is_empty() { out.push(cur); }
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn is_sanskrit_nagari_requires_devanagari() {
    assert!(!is_sanskrit_nagari("Tamil text only", 10));
  }

  #[test]
  fn is_sanskrit_nagari_counts_unique_hindi_markers() {
    let text = "धर्म है है और है";
    assert!(is_sanskrit_nagari(text, 2));
    assert!(!is_sanskrit_nagari(text, 1));
  }

  #[test]
  fn is_sanskrit_nagari_counts_unique_tamil_tokens() {
    let text = "धर्म தமிழ் தமிழ் வணக்கம் வணக்கம்";
    assert!(is_sanskrit_nagari(text, 2));
    assert!(!is_sanskrit_nagari(text, 1));
  }

  #[test]
  fn is_sanskrit_nagari_counts_unique_tamil_transliterations() {
    let text = "धर्म अऱु अऩ अऴ अऩ्ऱ अऱु";
    assert!(is_sanskrit_nagari(text, 4));
    assert!(!is_sanskrit_nagari(text, 3));
  }

  #[test]
  fn split_to_sentences_preserves_wiki_brackets_and_trailers() {
    let s1 = "कथम् [[त [तन्निवर्तनाभावः]|तन्-निवर्तनाभावः । यद् उक्तम्]] सर्वम् ।";
    assert_eq!(split_to_sentences(s1, false), vec![s1]);
    let s2 = "**इति दुरूहशिक्षायां प्रथमाधिकार-भङ्गः ॥ १ ॥ [[P19]]** [^2_2]";
    assert_eq!(split_to_sentences(s2, false), vec![s2]);
    let s3 = "*इति दुरूह-शिक्षणीय-मीमांसागतोपायत्वाभाव-फलक-विशेषत्व-प्रतिक्षेपकाधिकार-भङ्गो दशमः ॥ १० ॥*";
    assert_eq!(split_to_sentences(s3, false), vec![s3]);
  }
}
