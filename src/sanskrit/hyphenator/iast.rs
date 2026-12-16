//! Full port of `doc_curation.sanskrit.hyphenator.iast` to Rust.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::llm::proofreader::guards::{
  canonical_sandhi_skeleton, forward_fuse_candidates, rejoin_merger_violations,
};
use md_curation::content_processor::details as md_details;

pub const DEFAULT_HYBRID_ENGLISH_SUFFIXES: &[&str] = &[
  "-worship", "-worshippers", "-cult", "-cults", "-theory", "-legend", "-legends",
  "-doctrine", "-system", "-literature", "-text", "-texts", "-religion", "-tradition",
  "-hymn", "-hymns", "-god", "-gods", "-deity", "-deities", "-concept", "-idea",
  "-period", "-age", "-school", "-schools", "-sect", "-sects", "-element",
  "-ritual", "-sacrifice", "-myth", "-mythology", "-philosophy", "-conception",
  "-view", "-principle", "-process", "-stage", "-aspect", "-factor", "-feature",
  "-image", "-images", "-episode", "-episodes", "-ideology", "-ideologies",
];

fn protected_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| {
    FRegex::new(r"(?s)\[\[[^\]]+\]\]|\[\^[^\]\n]+\]|https?://\S+|<[^>]+>").unwrap()
  })
}

fn iast_char_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r"[āīūṛṝḷḹṅñṭḍṇśṣṃṁḥĀĪŪṚṜḶḸṄÑṬḌṆŚṢṂḤ]").unwrap())
}

fn iast_hyphen_token_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(
      r"[A-Za-zĀāĪīŪūṚṛṜṝḶḷḸḹṂṃṀṁḤḥṄṅÑñṬṭḌḍṆṇŚśṢṣ]+(?:-[A-Za-zĀāĪīŪūṚṛṜṝḶḷḸḹṂṃṀṁḤḥṄṅÑñṬṭḌḍṆṇŚśṢṣ]+)+",
    )
    .unwrap()
  })
}

fn english_deriv_suffix_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(
      r"(?i)(?:ism|ist|ists|ic|ics|ical|ically|ian|ians|ize|izes|ized|ise|ises|ised|ization|isation|ity|ities|ness|hood|ship|less|ful|ly|dom|'s|’s)$",
    )
    .unwrap()
  })
}

fn edge_punct_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r#"^([*"'‘“(-]*)(.+?)([*"'’”.,;:!?)/-]*)$"#).unwrap())
}

pub fn has_iast_diacritic(text: &str) -> bool {
  iast_char_re().is_match(text).unwrap_or(false)
}

pub fn iast_to_devanagari(text: &str) -> String {
  let cleaned = text.replace('ṁ', "ṃ").replace('Ṁ', "Ṃ").replace('’', "'");
  let lower = cleaned.to_lowercase();
  sanscript::transliterate(&lower, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari)
}

pub fn has_iast_merger_violation(unsplit_iast: &str, split_iast: &str) -> bool {
  let old_dev = iast_to_devanagari(unsplit_iast);
  let new_dev = iast_to_devanagari(split_iast);
  rejoin_merger_violations(&old_dev, &new_dev) != new_dev
}

pub fn mask_iast_protected_spans_regex(
  text: &str,
  sentinel_prefix: &str,
  sentinel_suffix: &str,
) -> (String, HashMap<String, String>) {
  let mut masks: HashMap<String, String> = HashMap::new();
  let mut out = String::new();
  let mut last = 0usize;
  for m in protected_re().find_iter(text) {
    if let Ok(mat) = m {
      out.push_str(&text[last..mat.start()]);
      let raw = mat.as_str().to_string();
      let key = format!("{}{:04}{}", sentinel_prefix, masks.len(), sentinel_suffix);
      masks.insert(key.clone(), raw);
      out.push_str(&key);
      last = mat.end();
    }
  }
  out.push_str(&text[last..]);
  (out, masks)
}

pub fn mask_iast_protected_spans(
  text: &str,
  sentinel_prefix: &str,
  sentinel_suffix: &str,
) -> (String, HashMap<String, String>) {
  let masks: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
  let next_sentinel = |raw: String| -> String {
    let mut m = masks.borrow_mut();
    let key = format!("{}{:04}{}", sentinel_prefix, m.len(), sentinel_suffix);
    m.insert(key.clone(), raw);
    key
  };
  let step1 = md_details::common::replace_detail_blocks(
    text,
    &|blk| next_sentinel(blk.raw.clone()),
    Some(r"(?s)(?:मूलम्|LLM proofreading state).*"),
    false,
    false,
    false,
  )
  .unwrap_or_else(|_| text.to_string());

  let mut out = String::new();
  let mut last = 0usize;
  for m in protected_re().find_iter(&step1) {
    if let Ok(mat) = m {
      out.push_str(&step1[last..mat.start()]);
      out.push_str(&next_sentinel(mat.as_str().to_string()));
      last = mat.end();
    }
  }
  out.push_str(&step1[last..]);
  (out, masks.into_inner())
}

pub fn restore_iast_protected_spans(text: &str, masks: &HashMap<String, String>) -> String {
  let mut out = text.to_string();
  for (k, v) in masks {
    out = out.replace(k, v);
  }
  out
}

pub fn split_edge_punctuation(token: &str) -> Option<(String, String, String)> {
  let caps = edge_punct_re().captures(token).ok()??;
  Some((
    caps.get(1)?.as_str().to_string(),
    caps.get(2)?.as_str().to_string(),
    caps.get(3)?.as_str().to_string(),
  ))
}

pub fn is_valid_iast_hyphen_edit(
  old_span: &str,
  new_span: &str,
  require_iast_diacritic: bool,
) -> bool {
  if old_span == new_span {
    return true;
  }
  let forbidden = ['\n', '[', ']', '`', '*'];
  if new_span.chars().any(|c| forbidden.contains(&c))
    || old_span.chars().any(|c| forbidden.contains(&c))
  {
    return false;
  }
  if require_iast_diacritic && !has_iast_diacritic(old_span) {
    return false;
  }
  let trim_chars: &[char] = &['.', ',', ';', ':', '!', '?', '"', '\'', '(', ')', '—', '–', '-'];
  for word in old_span.split_whitespace() {
    let stem = word.trim_matches(trim_chars);
    if !stem.contains('-') && english_deriv_suffix_re().is_match(stem) {
      return false;
    }
  }

  let strip_sep = Regex::new(r"[\s\-–—]+").unwrap();
  let old_letters = strip_sep.replace_all(old_span, "").to_string();
  let new_letters = strip_sep.replace_all(new_span, "").to_string();
  if old_letters.is_empty() || new_letters.is_empty() {
    return false;
  }
  if old_letters == new_letters {
    return !has_iast_merger_violation(old_span, new_span);
  }
  let o_up = old_letters.chars().next().unwrap().is_uppercase();
  let n_up = new_letters.chars().next().unwrap().is_uppercase();
  if o_up != n_up {
    return false;
  }
  let old_dev = iast_to_devanagari(old_span);
  let new_dev = iast_to_devanagari(new_span);
  if canonical_sandhi_skeleton(&old_dev) != canonical_sandhi_skeleton(&new_dev) {
    return false;
  }
  rejoin_merger_violations(&old_dev, &new_dev) == new_dev
}

fn cap_first(s: &str) -> String {
  let mut chars = s.chars();
  match chars.next() {
    None => String::new(),
    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str().to_lowercase().as_str(),
  }
}

pub fn build_validated_iast_map(
  raw_map: &HashMap<String, String>,
  excluded_tokens: &HashSet<String>,
  expand_case_variants: bool,
  require_iast_diacritic: bool,
) -> HashMap<String, String> {
  let mut validated: HashMap<String, String> = HashMap::new();
  let mut keys: Vec<&String> = raw_map.keys().collect();
  keys.sort();
  for src in keys {
    let dst = &raw_map[src];
    if excluded_tokens.contains(src) || src == dst {
      continue;
    }
    if is_valid_iast_hyphen_edit(src, dst, require_iast_diacritic) {
      validated.entry(src.clone()).or_insert_with(|| dst.clone());
    }
  }
  if !expand_case_variants {
    return validated;
  }
  let mut extra: HashMap<String, String> = HashMap::new();
  for (src, dst) in &validated {
    let variants = [
      (src.to_lowercase(), dst.to_lowercase()),
      (cap_first(src), cap_first(dst)),
    ];
    for (k_var, v_var) in variants {
      if !excluded_tokens.contains(&k_var)
        && !validated.contains_key(&k_var)
        && is_valid_iast_hyphen_edit(&k_var, &v_var, require_iast_diacritic)
      {
        extra.insert(k_var, v_var);
      }
    }
  }
  validated.extend(extra);
  validated
}

pub fn apply_iast_hyphenation_map(
  text: &str,
  hyphen_map: &HashMap<String, String>,
) -> (String, Vec<(String, String)>) {
  if text.is_empty() || hyphen_map.is_empty() {
    return (text.to_string(), Vec::new());
  }
  let (masked, masks) = mask_iast_protected_spans(text, "\u{e000}P", "\u{e000}");
  let chunk_re = Regex::new(r"\u{e000}P\d{4}\u{e000}|[^\s—\u{e000}]+|\s+|—").unwrap();
  let mut out_chunks: Vec<String> = Vec::new();
  let mut changes: Vec<(String, String)> = Vec::new();

  for m in chunk_re.find_iter(&masked) {
    let chunk = m.as_str();
    if chunk.chars().all(|c| c.is_whitespace()) || chunk == "—" || chunk.starts_with("\u{e000}P") {
      out_chunks.push(chunk.to_string());
      continue;
    }
    let Some((pre, core, suf)) = split_edge_punctuation(chunk) else {
      out_chunks.push(chunk.to_string());
      continue;
    };
    if let Some(repl) = hyphen_map.get(&core) {
      if repl != &core {
        out_chunks.push(format!("{}{}{}", pre, repl, suf));
        changes.push((core, repl.clone()));
        continue;
      }
    }
    if core.contains('-') {
      let mut new_parts = Vec::new();
      let mut changed = false;
      for part in core.split('-') {
        if let Some(repl) = hyphen_map.get(part) {
          if repl != part {
            new_parts.push(repl.clone());
            changes.push((part.to_string(), repl.clone()));
            changed = true;
            continue;
          }
        }
        new_parts.push(part.to_string());
      }
      if changed {
        out_chunks.push(format!("{}{}{}", pre, new_parts.join("-"), suf));
      } else {
        out_chunks.push(chunk.to_string());
      }
    } else {
      out_chunks.push(chunk.to_string());
    }
  }
  (
    restore_iast_protected_spans(&out_chunks.join(""), &masks),
    changes,
  )
}

fn lcs_opcodes(a: &[String], b: &[String]) -> Vec<(&'static str, usize, usize, usize, usize)> {
  // Simple DP LCS opcodes matching SequenceMatcher behavior cleanly on token slices.
  let n = a.len();
  let m = b.len();
  let mut dp = vec![vec![0usize; m + 1]; n + 1];
  for i in (0..n).rev() {
    for j in (0..m).rev() {
      dp[i][j] = if a[i] == b[j] {
        1 + dp[i + 1][j + 1]
      } else {
        dp[i + 1][j].max(dp[i][j + 1])
      };
    }
  }
  let mut matches: Vec<(usize, usize)> = Vec::new();
  let (mut i, mut j) = (0usize, 0usize);
  while i < n && j < m {
    if a[i] == b[j] {
      matches.push((i, j));
      i += 1;
      j += 1;
    } else if dp[i + 1][j] >= dp[i][j + 1] {
      i += 1;
    } else {
      j += 1;
    }
  }
  let mut ops = Vec::new();
  let (mut pi, mut pj) = (0usize, 0usize);
  let mut k = 0usize;
  while k < matches.len() {
    let (mi, mj) = matches[k];
    if pi < mi || pj < mj {
      let tag = if pi < mi && pj < mj {
        "replace"
      } else if pi < mi {
        "delete"
      } else {
        "insert"
      };
      ops.push((tag, pi, mi, pj, mj));
    }
    let eq_i = mi;
    let eq_j = mj;
    let mut len = 1;
    while k + len < matches.len()
      && matches[k + len].0 == eq_i + len
      && matches[k + len].1 == eq_j + len
    {
      len += 1;
    }
    ops.push(("equal", eq_i, eq_i + len, eq_j, eq_j + len));
    pi = eq_i + len;
    pj = eq_j + len;
    k += len;
  }
  if pi < n || pj < m {
    let tag = if pi < n && pj < m {
      "replace"
    } else if pi < n {
      "delete"
    } else {
      "insert"
    };
    ops.push((tag, pi, n, pj, m));
  }
  ops
}

pub fn reconcile_iast_hyphenation(
  orig_text: &str,
  cand_text: &str,
) -> (String, Vec<(String, String)>) {
  let (orig_masked, orig_masks) = mask_iast_protected_spans(orig_text, "§§P", "§§");
  let sent_re = Regex::new(r"§§P\d{4}§§").unwrap();
  let cand_sents: HashSet<&str> = sent_re.find_iter(cand_text).map(|m| m.as_str()).collect();
  if orig_masks.keys().any(|k| !cand_sents.contains(k.as_str())) {
    return (orig_text.to_string(), Vec::new());
  }
  let tok_re = Regex::new(r"\S+|\s+").unwrap();
  let o_toks: Vec<String> = tok_re.find_iter(&orig_masked).map(|m| m.as_str().to_string()).collect();
  let c_toks: Vec<String> = tok_re.find_iter(cand_text).map(|m| m.as_str().to_string()).collect();
  let mut out_toks: Vec<String> = Vec::new();
  let mut changes: Vec<(String, String)> = Vec::new();

  for (tag, i1, i2, j1, j2) in lcs_opcodes(&o_toks, &c_toks) {
    if tag == "equal" {
      out_toks.extend(o_toks[i1..i2].iter().cloned());
      continue;
    }
    let o_span = o_toks[i1..i2].concat();
    let c_span = c_toks[j1..j2].concat();
    if tag == "replace" {
      if let (Some(s_o), Some(s_c)) = (split_edge_punctuation(&o_span), split_edge_punctuation(&c_span)) {
        if s_o.0 == s_c.0 && s_o.2 == s_c.2 && is_valid_iast_hyphen_edit(&s_o.1, &s_c.1, true) {
          out_toks.push(c_span);
          if s_o.1 != s_c.1 {
            changes.push((s_o.1, s_c.1));
          }
          continue;
        }
      }
    }
    out_toks.extend(o_toks[i1..i2].iter().cloned());
  }
  (
    restore_iast_protected_spans(&out_toks.concat(), &orig_masks),
    changes,
  )
}

fn token_has_merger_violation(token: &str, raw_dev_compact: Option<&str>) -> Option<String> {
  let new_dev = iast_to_devanagari(token);
  let parts: Vec<&str> = new_dev.split('-').collect();
  let indep_vowels = "अआइईउऊऋॠएऐओऔ";
  for idx in 0..parts.len().saturating_sub(1) {
    let left = parts[idx];
    let right = parts[idx + 1];
    if left.is_empty() || right.is_empty() {
      continue;
    }
    if !indep_vowels.contains(right.chars().next().unwrap()) {
      continue;
    }
    let pair = format!("{}-{}", left, right);
    if let Some(rdc) = raw_dev_compact {
      if rdc.contains(&pair) {
        continue;
      }
      let rejoined = rejoin_merger_violations(rdc, &pair);
      if rejoined != pair {
        return Some(rejoined);
      }
      continue;
    }
    let hiatus_skel = canonical_sandhi_skeleton(&format!("{} {}", left, right));
    let fused_only: Vec<String> = forward_fuse_candidates(left, right)
      .into_iter()
      .filter(|c| c != &hiatus_skel)
      .collect();
    if fused_only.is_empty() {
      continue;
    }
    let joined = fused_only.join(" ");
    let rejoined = rejoin_merger_violations(&joined, &pair);
    if rejoined != pair {
      return Some(rejoined);
    }
  }
  None
}

pub fn find_iast_merger_violations(
  text: &str,
  raw_text: Option<&str>,
  require_iast_or_italic: bool,
  excluded_hybrid_suffixes: &[String],
) -> Vec<(String, String)> {
  let (masked, _) = mask_iast_protected_spans(text, "§§P", "§§");
  let raw_dev_compact = raw_text.map(|rt| {
    let (rm, _) = mask_iast_protected_spans(rt, "§§P", "§§");
    Regex::new(r"\s+")
      .unwrap()
      .replace_all(&iast_to_devanagari(&rm), "")
      .to_string()
  });
  let italic_re = Regex::new(r"\*[^*\n]+\*").unwrap();
  let italic_spans: Vec<(usize, usize)> = italic_re
    .find_iter(&masked)
    .map(|m| (m.start(), m.end()))
    .collect();

  let mut violations = Vec::new();
  for m in iast_hyphen_token_re().find_iter(&masked) {
    let token = m.as_str();
    let low = token.to_lowercase();
    if excluded_hybrid_suffixes.iter().any(|s| low.ends_with(s.as_str())) {
      continue;
    }
    if require_iast_or_italic && !has_iast_diacritic(token) {
      if !italic_spans
        .iter()
        .any(|&(s, e)| s <= m.start() && m.end() <= e)
      {
        continue;
      }
    }
    if let Some(rejoined) = token_has_merger_violation(token, raw_dev_compact.as_deref()) {
      violations.push((token.to_string(), rejoined));
    }
  }
  violations
}
