//! Port of pure text, span, parsing, and validation helpers from `doc_curation.llm.translation_matcher`.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

use md_curation::content_processor::{details as md_details, section_helper};

pub const TRANSLATION_SKIPPED_TAG: &str = "<!-- TRANSLATION-SKIPPED -->";

fn pos_tag_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"<!--\s*TRANSLATION-MATCH-POS(?:\s+words=\d+)?\s*-->").unwrap())
}

fn def_block_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r"(?s)\[\^[^\]]+\]:.*?(?=\n\s*\n|\z)").unwrap())
}

pub fn canon_text(s: &str) -> String {
  let mut t = s.replace("\r\n", "\n").replace('\r', "\n");
  t = Regex::new(r"[ \t]+").unwrap().replace_all(&t, " ").to_string();
  t = Regex::new(r"(\S)(--|—|–)").unwrap().replace_all(&t, "$1 $2").to_string();
  t.trim().to_string()
}

pub fn strip_pos_tags(body: &str) -> String {
  pos_tag_re().replace_all(body, "").to_string()
}

fn byte_to_char_map(s: &str) -> Vec<usize> {
  let mut map = vec![0usize; s.len() + 1];
  let mut ci = 0usize;
  for (bi, ch) in s.char_indices() {
    map[bi] = ci;
    for k in bi + 1..bi + ch.len_utf8() {
      map[k] = ci;
    }
    ci += 1;
  }
  map[s.len()] = ci;
  map
}

pub fn def_spans_bytes(body: &str) -> Vec<(usize, usize)> {
  let mut out = Vec::new();
  for m in def_block_re().find_iter(body) {
    if let Ok(mat) = m {
      out.push((mat.start(), mat.end()));
    }
  }
  out
}

pub fn def_spans_chars(body: &str) -> Vec<(usize, usize)> {
  let b2c = byte_to_char_map(body);
  def_spans_bytes(body)
    .into_iter()
    .map(|(s, e)| (b2c[s], b2c[e]))
    .collect()
}

pub fn footnote_defs_from_text(body: &str) -> HashMap<String, String> {
  let mut defs = HashMap::new();
  let mk_re = Regex::new(r"^(\[\^[^\]]+\]):").unwrap();
  for (s, e) in def_spans_bytes(body) {
    let text = canon_text(&body[s..e]);
    if let Some(caps) = mk_re.captures(&text) {
      let mk = caps.get(1).unwrap().as_str().to_string();
      defs.entry(mk).or_insert(text);
    }
  }
  defs
}

pub fn content_spans_bytes(body: &str) -> Vec<(usize, usize)> {
  let excluded = def_spans_bytes(body);
  let ws_re = Regex::new(r"\S+").unwrap();
  ws_re
    .find_iter(body)
    .filter_map(|m| {
      let st = m.start();
      if excluded.iter().any(|&(s, e)| s <= st && st < e) {
        None
      } else {
        Some((st, m.end()))
      }
    })
    .collect()
}

pub fn content_spans_chars(body: &str) -> Vec<(usize, usize)> {
  let b2c = byte_to_char_map(body);
  content_spans_bytes(body)
    .into_iter()
    .map(|(s, e)| (b2c[s], b2c[e]))
    .collect()
}

pub fn content_words(body: &str) -> Vec<String> {
  let t = canon_text(&strip_pos_tags(body));
  content_spans_bytes(&t)
    .into_iter()
    .map(|(s, e)| t[s..e].to_string())
    .collect()
}

pub fn parse_mapping(reply: &str) -> Result<(BTreeMap<i64, i64>, Vec<i64>, i64), String> {
  let text = reply.trim();
  let fence_re = Regex::new(r"(?s)```(?:json)?\s*(\{.*?\})\s*```").unwrap();
  let candidate = fence_re
    .captures(text)
    .and_then(|c| c.get(1))
    .map(|m| m.as_str())
    .unwrap_or(text);
  let data: Value = match serde_json::from_str(candidate) {
    Ok(v) => v,
    Err(_) => {
      let outer_re = Regex::new(r"(?s)\{.*\}").unwrap();
      let Some(m) = outer_re.find(text) else {
        let preview: String = text.chars().take(200).collect();
        return Err(format!("no JSON object found in reply: {:?}", preview));
      };
      serde_json::from_str(m.as_str())
        .map_err(|e| format!("invalid JSON in reply: {}", e))?
    }
  };
  let Some(obj) = data.as_object() else {
    let preview: String = text.chars().take(200).collect();
    return Err(format!("reply lacks 'starts' dict: {:?}", preview));
  };
  let Some(starts_obj) = obj.get("starts").and_then(|v| v.as_object()) else {
    let preview: String = text.chars().take(200).collect();
    return Err(format!("reply lacks 'starts' dict: {:?}", preview));
  };
  let Some(next_en_val) = obj.get("next_en") else {
    let preview: String = text.chars().take(200).collect();
    return Err(format!("reply lacks 'next_en': {:?}", preview));
  };
  if next_en_val.is_null() {
    let preview: String = text.chars().take(200).collect();
    return Err(format!("reply lacks 'next_en': {:?}", preview));
  }
  let next_en = next_en_val
    .as_i64()
    .ok_or_else(|| "next_en must be an integer".to_string())?;

  let mut starts = BTreeMap::new();
  for (k, v) in starts_obj {
    let ki = k
      .parse::<i64>()
      .map_err(|_| "starts keys/values must be integers".to_string())?;
    let vi = v
      .as_i64()
      .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
      .ok_or_else(|| "starts keys/values must be integers".to_string())?;
    starts.insert(ki, vi);
  }

  let mut skip_set = BTreeSet::new();
  if let Some(raw_skip) = obj.get("skip") {
    if !raw_skip.is_null() {
      let Some(arr) = raw_skip.as_array() else {
        let preview: String = text.chars().take(200).collect();
        return Err(format!("'skip' must be a list of core indices: {:?}", preview));
      };
      for v in arr {
        let vi = v
          .as_i64()
          .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
          .ok_or_else(|| "'skip' entries must be integers".to_string())?;
        skip_set.insert(vi);
      }
    }
  }
  Ok((starts, skip_set.into_iter().collect(), next_en))
}

pub fn validate_batch(
  starts: &BTreeMap<i64, i64>,
  skip: &[i64],
  next_en: i64,
  c_start: i64,
  c_end: i64,
  wlen: i64,
  remaining: i64,
) -> Result<(BTreeMap<i64, i64>, Vec<i64>, i64), String> {
  let want: Vec<i64> = (c_start..c_end).collect();
  let got_keys: Vec<i64> = starts.keys().copied().collect();
  if got_keys != want {
    return Err(format!(
      "starts keys {:?} != expected core range {:?}",
      got_keys, want
    ));
  }
  let want_set: BTreeSet<i64> = want.iter().copied().collect();
  let skip_set: BTreeSet<i64> = skip.iter().copied().collect();
  if !skip_set.is_subset(&want_set) {
    return Err(format!(
      "skip {:?} outside batch core range {:?}",
      skip, want
    ));
  }
  let mut prev: Option<i64> = None;
  for &i in &want {
    let v = starts[&i];
    if !(0 <= v && v <= wlen) {
      return Err(format!(
        "core {} start {} outside window [0, {}] (your split holds {} strings)",
        i, v, wlen, wlen
      ));
    }
    if let Some(p) = prev {
      if v < p {
        return Err(format!("starts not non-decreasing at core {}", i));
      }
    }
    prev = Some(v);
  }
  if starts[&want[0]] != 0 {
    return Err(format!(
      "first start {} != window start 0 (words before it would drop silently)",
      starts[&want[0]]
    ));
  }
  for &i in &want {
    let end_i = if i + 1 < c_end { starts[&(i + 1)] } else { next_en };
    let width = end_i - starts[&i];
    if skip_set.contains(&i) {
      if width != 0 {
        return Err(format!(
          "core {} is skipped but takes {} word(s); skipped cores must have empty spans",
          i, width
        ));
      }
    } else if width < 1 {
      return Err(format!(
        "core {} has an empty span but is not in 'skip'; either give it at least one word or name it in 'skip' with genuine cause",
        i
      ));
    }
  }
  let lo = starts[want.last().unwrap()];
  let hi = wlen;
  if !(lo <= next_en && next_en <= hi) {
    return Err(format!("next_en {} outside [{}, {}]", next_en, lo, hi));
  }
  if remaining > 0 && next_en <= 0 && skip_set.len() < want.len() {
    return Err(format!(
      "batch consumed no translation words (stream has {} words left here); attach the window head to the batch instead of stalling",
      remaining
    ));
  }
  Ok((starts.clone(), skip_set.into_iter().collect(), next_en))
}

pub fn plan_window(
  batch_chars: usize,
  rem_core_chars: usize,
  en_lens: &[usize],
  e: usize,
  m: usize,
  window_en_chars: usize,
) -> usize {
  let rem_core = rem_core_chars.max(1);
  let rem_en: usize = en_lens[e..].iter().sum::<usize>().max(1);
  let want = ((batch_chars as u128 * rem_en as u128) / rem_core as u128) as usize + 1500;
  let cap = want.min(window_en_chars);
  let mut e_end = e + 1;
  let mut sum_acc: usize = en_lens.get(e).copied().unwrap_or(0);
  while e_end < m && sum_acc + en_lens[e_end] <= cap {
    sum_acc += en_lens[e_end];
    e_end += 1;
  }
  e_end
}

pub fn match_end_anchor(words: &[String], end_after: &str) -> Result<usize, String> {
  let anchor = end_after.trim();
  if anchor.is_empty() {
    return Err("end_after anchor is empty".to_string());
  }
  let text = words.join(" ");
  let re = FRegex::new(anchor)
    .map_err(|e| format!("end_after pattern {:?} is not a valid regex: {}", end_after, e))?;
  let mut mat = re.find(&text).ok().flatten();
  if mat.is_none() {
    let re_ci = FRegex::new(&format!("(?i){}", anchor))
      .map_err(|e| format!("end_after pattern {:?} is not a valid regex: {}", end_after, e))?;
    mat = re_ci.find(&text).ok().flatten();
  }
  let Some(m) = mat else {
    return Err(format!(
      "end_after pattern {:?} matches nowhere (stream has {} words)",
      end_after,
      words.len()
    ));
  };
  let h = m.end();
  let cut = match Regex::new(r"\s").unwrap().find(&text[h..]) {
    Some(g) => h + g.start(),
    None => text.len(),
  };
  let prefix = &text[..cut];
  if prefix.trim().is_empty() {
    Ok(0)
  } else {
    Ok(prefix.split(' ').count())
  }
}

pub fn parse_continue_marker(
  text: &str,
) -> Option<(usize, usize, usize, usize, Option<usize>, Vec<String>)> {
  let re = Regex::new(
    r"<!--\s*TRANSLATION-MATCH-CONTINUE\s+done_core=(\d+)\s+total_core=(\d+)\s+next_en=(\d+)\s+total_en=(\d+)(?:\s+total_paras=(\d+))?(?:\s+files=([^>]*?))?\s*-->",
  )
  .unwrap();
  let caps = re.captures(text)?;
  let done_core = caps.get(1)?.as_str().parse().ok()?;
  let total_core = caps.get(2)?.as_str().parse().ok()?;
  let next_en = caps.get(3)?.as_str().parse().ok()?;
  let total_en = caps.get(4)?.as_str().parse().ok()?;
  let total_paras = caps.get(5).and_then(|g| g.as_str().parse().ok());
  let files: Vec<String> = caps
    .get(6)
    .map(|g| {
      g.as_str()
        .split(',')
        .filter(|f| !f.is_empty())
        .map(|s| s.to_string())
        .collect()
    })
    .unwrap_or_default();
  Some((done_core, next_en, total_core, total_en, total_paras, files))
}

pub fn split_header_rest(text: &str) -> (String, String) {
  let mut last_start: Option<usize> = None;
  for (idx, _) in text.match_indices("वैयासिकन्यायमाला") {
    last_start = Some(idx);
  }
  if let Some(ls) = last_start {
    let cut = match text[ls..].find('\n') {
      Some(off) => ls + off + 1,
      None => text.len(),
    };
    return (text[..cut].to_string(), text[cut..].to_string());
  }
  let fm_re = Regex::new(r"(?s)^\+\+\+.*?\+\+\+\n?").unwrap();
  if let Some(m) = fm_re.find(text) {
    return (text[..m.end()].to_string(), text[m.end()..].to_string());
  }
  (String::new(), text.to_string())
}

pub fn has_bare_devanagari(rest: &str) -> bool {
  let bare = md_details::common::remove_details(rest, None, false, false, false).unwrap_or_else(|_| rest.to_string());
  let bare = section_helper::strip_headings(&bare, 1, 6, None, true, true, true, false, false).unwrap_or(bare);
  let bare = Regex::new(r"(?m)^\s*--.*$").unwrap().replace_all(&bare, "");
  let bare = Regex::new(r"\[\[[^\]]*\]\]").unwrap().replace_all(&bare, "");
  Regex::new(r"[\u0900-\u097F]{2,}").unwrap().is_match(&bare)
}

pub fn count_translation_blocks(
  text: &str,
  translation_title: &str,
  notes_title: &str,
) -> (usize, usize) {
  let blocks = md_details::common::parse_details(text, None, false, false, false, true)
    .unwrap_or_default();
  let notes = blocks.iter().filter(|b| b.title == notes_title).count();
  let empty = blocks
    .iter()
    .filter(|b| b.title == translation_title && b.body.is_empty())
    .count();
  (notes, empty)
}

pub fn mula_entries_with_spans(
  text: &str,
  valid_titles: &[String],
) -> Vec<(usize, usize, String, String, bool)> {
  let all_blocks = md_details::common::parse_details(text, None, false, false, false, true)
    .unwrap_or_default();
  let cmap = md_curation::charmap::CharMap::new(text);
  let mut out = Vec::new();
  for (i, blk) in all_blocks.iter().enumerate() {
    if blk.title != "मूलम्" {
      continue;
    }
    let prev = if i > 0 { Some(&all_blocks[i - 1]) } else { None };
    let prev_end_c = prev.map(|p| p.end).unwrap_or(0);
    let pre = md_details::common::slice_chars(text, &cmap, prev_end_c, blk.start);
    let skipped_here = pre.contains(TRANSLATION_SKIPPED_TAG);
    let pre_wo = pre.replace(TRANSLATION_SKIPPED_TAG, "");
    let mut mapped = false;
    if pre_wo.chars().all(|c| c.is_whitespace()) {
      if let Some(p) = prev {
        mapped = valid_titles.iter().any(|t| t == &p.title);
      }
      mapped = mapped || skipped_here;
    }
    out.push((
      blk.start,
      blk.end,
      blk.raw.clone(),
      blk.body.clone(),
      mapped,
    ));
  }
  out
}

pub fn todo_tokens(cur_todo: &str) -> Vec<(String, String)> {
  let raw_segs = md_details::common::split_details_and_gaps(cur_todo, false, false)
    .unwrap_or_default();
  let sep_re = Regex::new(r"(\n\s*\n)").unwrap();
  let mut out = Vec::new();
  for (blk_opt, seg) in raw_segs {
    if seg.is_empty() {
      continue;
    }
    if blk_opt.is_some() {
      out.push(("details".to_string(), seg));
      continue;
    }
    let mut last = 0usize;
    for m in sep_re.find_iter(&seg) {
      if m.start() > last {
        let tok = &seg[last..m.start()];
        let kind = if tok.trim().is_empty() { "sep" } else { "bare" };
        out.push((kind.to_string(), tok.to_string()));
      }
      out.push(("sep".to_string(), m.as_str().to_string()));
      last = m.end();
    }
    if last < seg.len() {
      let tok = &seg[last..];
      let kind = if tok.trim().is_empty() { "sep" } else { "bare" };
      out.push((kind.to_string(), tok.to_string()));
    }
  }
  out
}

pub fn pos_tag(n: usize) -> String {
  format!("<!-- TRANSLATION-MATCH-POS words={n} -->")
}

pub fn continue_marker(
  done_core: usize,
  total_core: usize,
  next_en: usize,
  total_en: usize,
  total_paras: Option<usize>,
  files: &[String],
) -> String {
  let tp = total_paras
    .map(|v| v.to_string())
    .unwrap_or_else(|| "None".to_string());
  format!(
    "<!-- TRANSLATION-MATCH-CONTINUE done_core={done_core} total_core={total_core} next_en={next_en} total_en={total_en} total_paras={tp} files={} -->",
    files.join(",")
  )
}

pub fn peek_batch(texts: &[String], lens: &[usize], start: usize, total: usize, budget: usize) -> Option<(usize, Vec<String>)> {
  if start >= total {
    return None;
  }
  let mut u_end = start + 1;
  let mut acc = lens.get(start).copied().unwrap_or(0);
  while u_end < total && acc + lens.get(u_end).copied().unwrap_or(0) <= budget {
    acc += lens.get(u_end).copied().unwrap_or(0);
    u_end += 1;
  }
  Some((start, texts[start..u_end].to_vec()))
}

pub fn bare_paras(rest: &str) -> (Vec<String>, Vec<(usize, String)>) {
  let raw_segs = md_details::common::split_details_and_gaps(rest, false, false).unwrap_or_default();
  let mut segments = Vec::with_capacity(raw_segs.len());
  let mut paras = Vec::new();
  let sep_re = Regex::new(r"\n\s*\n").unwrap();
  for (si, (blk_opt, seg)) in raw_segs.into_iter().enumerate() {
    if blk_opt.is_none() {
      for para in sep_re.split(&seg) {
        let p = para.trim();
        if !p.is_empty() {
          paras.push((si, p.to_string()));
        }
      }
    }
    segments.push(seg);
  }
  (segments, paras)
}

pub fn has_unmapped_mula(text: &str, valid_titles: &[String]) -> bool {
  mula_entries_with_spans(text, valid_titles)
    .into_iter()
    .any(|(_, _, _, _, mapped)| !mapped)
}

pub fn split_leading_mapped(text: &str, valid_titles: &[String]) -> (String, String) {
  let entries = mula_entries_with_spans(text, valid_titles);
  let mut run = 0usize;
  while run < entries.len() && entries[run].4 {
    run += 1;
  }
  if run == 0 {
    return (String::new(), text.to_string());
  }
  let mula_blocks = md_details::common::parse_details(text, Some("मूलम्"), false, false, false, false)
    .unwrap_or_default();
  if run <= mula_blocks.len() {
    let cmap = md_curation::charmap::CharMap::new(text);
    let cut_char = mula_blocks[run - 1].end;
    let cut_byte = cmap.byte_index(cut_char);
    return (text[..cut_byte].to_string(), text[cut_byte..].to_string());
  }
  (text.to_string(), String::new())
}

#[allow(clippy::too_many_arguments)]
pub fn appendix_text(
  total_core: usize,
  total_paras: Option<usize>,
  used_files: &[String],
  done_text: &str,
  tagged: &[String],
  scope: Option<&str>,
  unmatched: usize,
  translation_title: &str,
  notes_title: &str,
) -> String {
  let (notes, empty) = count_translation_blocks(done_text, translation_title, notes_title);
  let skipped = done_text.matches(TRANSLATION_SKIPPED_TAG).count();
  let paras = total_paras
    .map(|v| v.to_string())
    .unwrap_or_else(|| "?".to_string());
  let mut text = format!(
    "<details><summary>Appendix</summary>\n\n- {total_core} sentences from {paras} paragraphs interleaved with translations from [{}].\n- {notes} Translation - Notes blocks; {skipped} skipped (no counterpart found).\n",
    used_files.join(", ")
  );
  if let Some(sc) = scope {
    if !sc.is_empty() {
      text.push_str(&format!("- Scope: {sc}.\n"));
    }
  }
  if unmatched > 0 {
    text.push_str(&format!(
      "- {unmatched} trailing translation words unmatched (beyond file scope, per the model — not an error).\n"
    ));
  }
  if empty > 0 {
    text.push_str(&format!(
      "- WARNING: {empty} empty Translation blocks (unexpected; skips should leave no block behind).\n"
    ));
  }
  if !tagged.is_empty() {
    text.push_str(&format!("position tags advanced in: {}.\n", tagged.join(", ")));
  }
  text.push_str("</details>\n");
  text
}

fn translation_matcher_prompt_template() -> String {
  let raw = include_str!("../../doc_curation/llm/translation_matcher_prompt.md");
  let re = Regex::new(r"(?s)\A\s*<!--.*?-->\s*").unwrap();
  re.replace(raw, "").trim_end_matches('\n').to_string()
}

pub fn prompt_for_batch(
  core_batch: &[String],
  c_start: usize,
  en_window: &[String],
  e_start: usize,
  total_core: usize,
  total_en: usize,
  prev_text: Option<&str>,
  upcoming: Option<&(usize, Vec<String>)>,
) -> String {
  let core_lines: String = core_batch
    .iter()
    .enumerate()
    .map(|(i, s)| format!("core[{}]: {s}", c_start + i))
    .collect::<Vec<_>>()
    .join("\n");
  let en_text = en_window.join(" ");
  let upcoming_block = if let Some((u_start, u_texts)) = upcoming {
    if !u_texts.is_empty() {
      let upcoming_lines: String = u_texts
        .iter()
        .enumerate()
        .map(|(i, s)| format!("core[{}]: {s}", u_start + i))
        .collect::<Vec<_>>()
        .join("\n");
      format!(
        "\nUPCOMING CORES (context only — place NOTHING here, just do not swallow their content into this batch's spans):\n{upcoming_lines}\n"
      )
    } else {
      String::new()
    }
  } else {
    String::new()
  };
  let anchor = if let Some(pt) = prev_text {
    if !pt.is_empty() {
      format!(
        "\nThe translation continues from these trailing words (already consumed — do NOT take them again): {pt}\nYour first span must continue AFTER them.\n"
      )
    } else {
      String::new()
    }
  } else {
    String::new()
  };
  let c_end = c_start + core_batch.len();
  let pace = ((c_end * total_en) as f64 / total_core.max(1) as f64).round() as usize;
  let pacing = format!(
    "\nPACING: after this batch {c_end} of {total_core} cores will be placed; you should then have consumed roughly {pace} of {total_en} translation words. If your next_en falls far short of that, you are starving later cores — widen spans and skip less. (A tight verse cluster may locally consume less; do not overcorrect for one.)\n"
  );
  let tmpl = translation_matcher_prompt_template();
  tmpl
    .replace("$total_core_m1", &(total_core.saturating_sub(1)).to_string())
    .replace("$total_core", &total_core.to_string())
    .replace("$total_en_m1", &(total_en.saturating_sub(1)).to_string())
    .replace("$total_en", &total_en.to_string())
    .replace("$c_start", &c_start.to_string())
    .replace("$c_last", &(c_end.saturating_sub(1)).to_string())
    .replace("$e_start", &e_start.to_string())
    .replace("$e_window_count", &en_window.len().to_string())
    .replace("$anchor", &anchor)
    .replace("$pacing", &pacing)
    .replace("$core_lines", &core_lines)
    .replace("$en_words", &en_text)
    .replace("$upcoming", &upcoming_block)
    .replace("$$", "$")
}

fn atomic_write(path: &std::path::Path, text: &str) -> Result<(), String> {
  let tmp = std::path::PathBuf::from(format!("{}.tmp", path.display()));
  std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
  std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn map_batch<F>(
  batch_texts: &[String],
  c_start: usize,
  en_window: &[String],
  e_offset: usize,
  total_core: usize,
  total_en: usize,
  generate_fn: &mut F,
  max_retries: usize,
  prev_text: Option<&str>,
  upcoming: Option<&(usize, Vec<String>)>,
) -> Result<(BTreeMap<i64, i64>, Vec<i64>, usize), String>
where
  F: FnMut(&str) -> Result<String, String>,
{
  let wlen = en_window.len();
  let c_end = c_start + batch_texts.len();
  let prompt = prompt_for_batch(
    batch_texts,
    c_start,
    en_window,
    e_offset,
    total_core,
    total_en,
    prev_text,
    upcoming,
  );
  let mut last_err = String::new();
  for attempt in 0..=max_retries {
    let p = if attempt == 0 {
      prompt.clone()
    } else {
      format!("{prompt}\n\nPrevious reply failed validation: {last_err}\nFix and return valid JSON only.")
    };
    let reply = generate_fn(&p)?;
    match parse_mapping(&reply).and_then(|(s, sk, ne)| {
      validate_batch(&s, &sk, ne, c_start as i64, c_end as i64, wlen as i64, (total_en - e_offset) as i64)
    }) {
      Ok((starts, skip, next_en)) => {
        let shifted: BTreeMap<i64, i64> = starts
          .into_iter()
          .map(|(k, v)| (k, v + e_offset as i64))
          .collect();
        return Ok((shifted, skip, e_offset + next_en as usize));
      }
      Err(e) => last_err = e,
    }
  }
  Err(format!("map_batch failed after {max_retries} retries: {last_err}"))
}

pub fn seq_match_texts_to_translation<F>(
  texts: &[String],
  translation_text: &str,
  mut generate_fn: F,
  batch_core_chars: usize,
  window_en_chars: usize,
  max_retries: usize,
) -> Result<Vec<String>, String>
where
  F: FnMut(&str) -> Result<String, String>,
{
  let n = texts.len();
  if n == 0 {
    return Ok(Vec::new());
  }
  let en = content_words(translation_text);
  let m = en.len();
  let en_lens: Vec<usize> = en.iter().map(|w| w.len() + 1).collect();
  let mut out = vec![String::new(); n];
  let mut c_start = 0usize;
  let mut e = 0usize;
  while c_start < n {
    if e >= m {
      break;
    }
    let mut n_sent = 1usize;
    let mut acc: usize = texts[c_start].chars().count();
    while c_start + n_sent < n && acc + texts[c_start + n_sent].chars().count() <= batch_core_chars {
      acc += texts[c_start + n_sent].chars().count();
      n_sent += 1;
    }
    let g1 = c_start + n_sent;
    let rem_core: usize = texts[c_start..].iter().map(|t| t.chars().count()).sum();
    let batch_chars: usize = texts[c_start..g1].iter().map(|t| t.chars().count()).sum();
    let e_end = if g1 == n {
      m
    } else {
      plan_window(batch_chars, rem_core, &en_lens, e, m, window_en_chars)
    };
    let prev = if e > 0 {
      Some(en[e.saturating_sub(25)..e].join(" "))
    } else {
      None
    };
    let todo_lens: Vec<usize> = texts.iter().map(|t| t.chars().count()).collect();
    let peek = peek_batch(texts, &todo_lens, g1, n, batch_core_chars);
    let (norm, skipped, next_en_new) = map_batch(
      &texts[c_start..g1],
      c_start,
      &en[e..e_end],
      e,
      n,
      m,
      &mut generate_fn,
      max_retries,
      prev.as_deref(),
      peek.as_ref(),
    )?;
    let skip_set: BTreeSet<i64> = skipped.into_iter().collect();
    for k in 0..n_sent {
      let gi = (c_start + k) as i64;
      if skip_set.contains(&gi) {
        continue;
      }
      let s = norm[&gi] as usize;
      let e_next = if k + 1 < n_sent {
        norm[&(gi + 1)] as usize
      } else {
        next_en_new
      };
      out[c_start + k] = en[s..e_next].join(" ");
    }
    c_start = g1;
    e = next_en_new;
  }
  Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn insert_translation_details<F>(
  md_path: &std::path::Path,
  translation_path: &std::path::Path,
  start_file: Option<&str>,
  end_file: Option<&str>,
  end_after: Option<&str>,
  mut generate_fn: F,
  batch_core_chars: usize,
  window_en_chars: usize,
  max_retries: usize,
  dry_run: bool,
  translation_title: &str,
  notes_title: &str,
) -> Result<Value, String>
where
  F: FnMut(&str) -> Result<String, String>,
{
  let mut t_files: Vec<std::path::PathBuf> = if translation_path.is_file() {
    vec![translation_path.to_path_buf()]
  } else {
    let mut fs_list = curation_utils::file_helper::glob_paths(translation_path, "**/*.md")
      .map_err(|e| e.to_string())?;
    fs_list.retain(|p| p.file_name().and_then(|s| s.to_str()) != Some("_index.md"));
    fs_list.sort();
    fs_list
  };
  if let Some(sf) = start_file {
    if let Some(pos) = t_files
      .iter()
      .position(|p| p.file_name().and_then(|s| s.to_str()) == Some(sf))
    {
      t_files = t_files.split_off(pos);
    }
  }
  if let Some(ef) = end_file {
    if let Some(pos) = t_files
      .iter()
      .position(|p| p.file_name().and_then(|s| s.to_str()) == Some(ef))
    {
      t_files.truncate(pos + 1);
    }
  }

  let valid_titles = vec![
    translation_title.to_string(),
    notes_title.to_string(),
    "Translation".to_string(),
    "Translation - Notes".to_string(),
  ];

  let cur_raw = std::fs::read_to_string(md_path).map_err(|e| e.to_string())?;
  let (header, rest) = split_header_rest(&cur_raw);
  let total_core = mula_entries_with_spans(&rest, &valid_titles).len();
  let used_files: Vec<String> = t_files
    .iter()
    .map(|p| p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string())
    .collect();

  let mut words_all: Vec<String> = Vec::new();
  let mut fdefs: HashMap<String, String> = HashMap::new();
  for tf in &t_files {
    let raw = std::fs::read_to_string(tf).map_err(|e| e.to_string())?;
    let (_, body) = split_header_rest(&raw);
    words_all.extend(content_words(&body));
    fdefs.extend(footnote_defs_from_text(&body));
  }
  let full_m = words_all.len();
  if let Some(anchor) = end_after {
    let cut = match_end_anchor(&words_all, anchor)?;
    words_all.truncate(cut);
  }
  let en = words_all;
  let m = en.len();
  let en_lens: Vec<usize> = en.iter().map(|w| w.len() + 1).collect();

  let entries = mula_entries_with_spans(&rest, &valid_titles);
  let mut done_core = 0usize;
  let mut e = 0usize;
  let todo_texts: Vec<String> = entries
    .iter()
    .filter(|(_, _, _, _, mapped)| !mapped)
    .map(|(_, _, _, s, _)| s.clone())
    .collect();
  done_core = total_core.saturating_sub(todo_texts.len());

  let mut rendered_translations: Vec<(String, bool)> = Vec::new();
  let mut idx = 0usize;
  while idx < todo_texts.len() {
    let mut n_sent = 1usize;
    let mut acc: usize = todo_texts[idx].chars().count();
    while idx + n_sent < todo_texts.len()
      && acc + todo_texts[idx + n_sent].chars().count() <= batch_core_chars
    {
      acc += todo_texts[idx + n_sent].chars().count();
      n_sent += 1;
    }
    let g0 = done_core + idx;
    let g1 = g0 + n_sent;
    if e >= m {
      for _ in 0..n_sent {
        rendered_translations.push((String::new(), true));
      }
      idx += n_sent;
      continue;
    }
    let rem_core: usize = todo_texts[idx..].iter().map(|t| t.chars().count()).sum();
    let batch_chars: usize = todo_texts[idx..idx + n_sent].iter().map(|t| t.chars().count()).sum();
    let e_end = if g1 == total_core {
      m
    } else {
      plan_window(batch_chars, rem_core, &en_lens, e, m, window_en_chars)
    };
    let prev = if e > 0 {
      Some(en[e.saturating_sub(25)..e].join(" "))
    } else {
      None
    };
    let todo_lens: Vec<usize> = todo_texts.iter().map(|t| t.chars().count()).collect();
    let peek = peek_batch(&todo_texts, &todo_lens, idx + n_sent, todo_texts.len(), batch_core_chars)
      .map(|(s, v)| (done_core + s, v));
    let (norm, skipped, next_en_new) = map_batch(
      &todo_texts[idx..idx + n_sent],
      g0,
      &en[e..e_end],
      e,
      total_core,
      m,
      &mut generate_fn,
      max_retries,
      prev.as_deref(),
      peek.as_ref(),
    )?;
    let skip_set: BTreeSet<i64> = skipped.into_iter().collect();
    for k in 0..n_sent {
      let gi = (g0 + k) as i64;
      if skip_set.contains(&gi) {
        rendered_translations.push((String::new(), true));
      } else {
        let s = norm[&gi] as usize;
        let e_next = if k + 1 < n_sent {
          norm[&(gi + 1)] as usize
        } else {
          next_en_new
        };
        rendered_translations.push((en[s..e_next].join(" "), false));
      }
    }
    e = next_en_new;
    idx += n_sent;
  }

  let cmap = md_curation::charmap::CharMap::new(&rest);
  let mut out_parts = Vec::new();
  let mut cursor_c = 0usize;
  let mut rt_idx = 0usize;
  let fn_pat = Regex::new(r"\[\^[^\]]+\]").unwrap();

  for (b_start, b_end, tag, _, mapped) in entries {
    out_parts.push(md_details::common::slice_chars(&rest, &cmap, cursor_c, b_start));
    if mapped {
      out_parts.push(tag);
    } else {
      let (tr, was_skipped) = &rendered_translations[rt_idx];
      rt_idx += 1;
      if *was_skipped {
        out_parts.push(format!("{TRANSLATION_SKIPPED_TAG}\n\n{tag}"));
      } else {
        let mut seen = BTreeSet::new();
        let mut notes_lines = Vec::new();
        for mat in fn_pat.find_iter(tr) {
          let mk = mat.as_str().to_string();
          if seen.insert(mk.clone()) {
            if let Some(def) = fdefs.get(&mk) {
              notes_lines.push(def.clone());
            }
          }
        }
        let d_tr = md_details::model::Detail::new(Some(translation_title.to_string()), tr.clone())
          .to_md_html(Some(""))
          .map_err(|err| err.to_string())?;
        if notes_lines.is_empty() {
          out_parts.push(format!("{d_tr}\n\n{tag}"));
        } else {
          let d_notes = md_details::model::Detail::new(Some(notes_title.to_string()), notes_lines.join("\n"))
            .to_md_html(Some(""))
            .map_err(|err| err.to_string())?;
          out_parts.push(format!("{d_tr}\n\n{d_notes}\n\n{tag}"));
        }
      }
    }
    cursor_c = b_end;
  }
  out_parts.push(md_details::common::slice_chars(&rest, &cmap, cursor_c, cmap.char_len()));
  let final_body = out_parts.concat();
  let scope = end_after.map(|a| format!("translation stream scoped by end_after {a:?} to words [0,{m}) of {full_m}"));
  let app = appendix_text(
    total_core,
    None,
    &used_files,
    &final_body,
    &[],
    scope.as_deref(),
    m.saturating_sub(e),
    translation_title,
    notes_title,
  );
  if !dry_run {
    atomic_write(md_path, &format!("{header}{final_body}\n\n{app}\n"))?;
  }
  let (final_notes, final_empty) = count_translation_blocks(&final_body, translation_title, notes_title);
  let final_skipped = final_body.matches(TRANSLATION_SKIPPED_TAG).count();
  Ok(serde_json::json!({
    "status": "done",
    "sentences": total_core,
    "notes": final_notes,
    "empty": final_empty,
    "skipped": final_skipped,
    "files": used_files,
  }))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_canon_and_parse_mapping() {
    assert_eq!(canon_text("karman.--But,\r\n  x"), "karman. --But,\n x");
    let (s, sk, ne) = parse_mapping("```json\n{\"starts\": {\"0\": 0, \"1\": 3}, \"next_en\": 6}\n```").unwrap();
    assert_eq!(s[&0], 0);
    assert_eq!(s[&1], 3);
    assert!(sk.is_empty());
    assert_eq!(ne, 6);
    assert!(validate_batch(&s, &sk, ne, 0, 2, 6, 6).is_ok());
  }
}
