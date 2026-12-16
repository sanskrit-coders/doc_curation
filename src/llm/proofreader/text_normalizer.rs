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

#[derive(Debug, Clone, serde::Deserialize)]
pub struct SyntheticCfg {
  pub iast_compounds: Vec<(String, String)>,
  pub iast_typos: Vec<(String, String)>,
  pub devanagari_ocr_confusions: Vec<(String, String)>,
  pub illegible_markers: Vec<String>,
}

pub fn synthetic_cfg() -> &'static SyntheticCfg {
  static CFG: OnceLock<SyntheticCfg> = OnceLock::new();
  CFG.get_or_init(|| {
    let raw = std::fs::read_to_string(
      std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("doc_curation/llm/proofreader/data/synthetic_cases.toml"),
    )
    .expect("missing synthetic_cases.toml");
    toml::from_str(&raw).expect("invalid synthetic_cases.toml")
  })
}

pub fn msg_record(system: &str, user: &str, assistant: &str, task_type: &str) -> serde_json::Value {
  serde_json::json!({
    "task_type": task_type,
    "messages": [
      {"role": "system", "content": system},
      {"role": "user", "content": user},
      {"role": "assistant", "content": assistant},
    ]
  })
}

pub fn collapse_prose_soft_breaks<R: rand::Rng + ?Sized>(
  text: &str,
  fuse_newline_sandhi_prob: f64,
  rng: Option<&mut R>,
) -> String {
  let mut rng = rng;
  let bq_re = Regex::new(r"^>\s*").unwrap();
  let para_re = Regex::new(r"\n\s*\n").unwrap();
  let mut out_paras = Vec::new();
  for p in para_re.split(text) {
    if p.trim().is_empty() {
      continue;
    }
    if p.trim_start().starts_with('>') && fuse_newline_sandhi_prob <= 0.0 {
      out_paras.push(p.trim().to_string());
      continue;
    }
    let lines: Vec<String> = p
      .lines()
      .map(|l| bq_re.replace(l, "").trim().to_string())
      .filter(|l| !l.is_empty())
      .collect();
    if lines.len() <= 1 {
      out_paras.push(p.trim().to_string());
      continue;
    }
    let mut acc = lines[0].clone();
    for nxt in &lines[1..] {
      let roll = rng
        .as_deref_mut()
        .map(|r| r.random::<f64>())
        .unwrap_or(1.0);
      if roll < fuse_newline_sandhi_prob
        && !acc.ends_with(['।', '॥', ',', ';', '-', '–'])
      {
        let (l_pref, l_last) = match acc.rsplit_once(' ') {
          Some((p, w)) => (Some(p.to_string()), w),
          None => (None, acc.as_str()),
        };
        let (r_first, r_suf) = match nxt.split_once(' ') {
          Some((w, s)) => (w, Some(s.to_string())),
          None => (nxt.as_str(), None),
        };
        if let Some(fused) = fuse_across_newline_seam(l_last, r_first) {
          let mut next_acc = String::new();
          if let Some(lp) = l_pref {
            next_acc.push_str(&lp);
            next_acc.push(' ');
          }
          next_acc.push_str(&fused);
          if let Some(rs) = r_suf {
            next_acc.push(' ');
            next_acc.push_str(&rs);
          }
          acc = next_acc;
          continue;
        }
      }
      acc.push(' ');
      acc.push_str(nxt);
    }
    out_paras.push(acc.trim().to_string());
  }
  out_paras.join("\n\n")
}

pub fn unsplit_sanskrit_to_raw<R: rand::Rng + ?Sized>(
  curated_text: &str,
  rng: &mut R,
  revert_suggestions_to_old: bool,
  collapse_clause_newlines: bool,
  hard_wrap_prob: f64,
) -> String {
  let mut t = if revert_suggestions_to_old {
    sug_span_re().replace_all(curated_text, "$1").into_owned()
  } else {
    curated_text.to_string()
  };
  if collapse_clause_newlines {
    t = collapse_prose_soft_breaks(&t, 0.75, Some(rng));
  }
  let v_re = FRegex::new(
    r"([\u{0915}-\u{0939}])\u{094d}(?:[-–—]+|[ \t]+)(?=[\u{0905}-\u{0914}])([\u{0905}-\u{0914}])",
  )
  .unwrap();
  loop {
    let nxt = v_re
      .replace_all(&t, |caps: &fancy_regex::Captures| {
        let c1 = caps.get(1).unwrap().as_str();
        let v2 = caps.get(2).unwrap().as_str().chars().next().unwrap();
        let rep = indep_to_matra(v2).unwrap_or_else(|| caps.get(2).unwrap().as_str());
        format!("{c1}{rep}")
      })
      .into_owned();
    if nxt == t {
      break;
    }
    t = nxt;
  }
  t = Regex::new(r"([ेो])\s+ऽ").unwrap().replace_all(&t, "$1ऽ").into_owned();
  t = FRegex::new(r"([सशषरदजचटडलबग]\u{094d})[ \t]+(?=[\u{0915}-\u{0939}])")
    .unwrap()
    .replace_all(&t, "$1")
    .into_owned();
  t = FRegex::new(
    r"(?<=[\u{0900}-\u{097f}A-Za-z\u{0100}-\u{017f}\u{1e00}-\u{1eff}])[-–](?=[\u{0900}-\u{097f}A-Za-z\u{0100}-\u{017f}\u{1e00}-\u{1eff}])",
  )
  .unwrap()
  .replace_all(&t, "")
  .into_owned();
  if rng.random::<f64>() < 0.35 {
    t = FRegex::new(r"म्(?=\s+[\u{0915}-\u{0939}])")
      .unwrap()
      .replace_all(&t, "ं")
      .into_owned();
  }
  if rng.random::<f64>() < hard_wrap_prob && !t.contains("\n\n") && t.chars().count() > 110 {
    let limit = rng.random_range(58..=78);
    let mut lines: Vec<String> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let mut cur_len = 0usize;
    for w in t.split(' ') {
      let wl = w.chars().count();
      if !cur.is_empty() && cur_len + 1 + wl > limit {
        lines.push(cur.join(" "));
        cur = vec![w];
        cur_len = wl;
      } else {
        cur.push(w);
        cur_len += wl + 1;
      }
    }
    if !cur.is_empty() {
      lines.push(cur.join(" "));
    }
    t = lines.join("\n");
  }
  t.trim().to_string()
}

fn corrupt_single_word<R: rand::Rng + ?Sized>(unsplit_core: &str, rng: &mut R) -> Option<String> {
  use rand::seq::SliceRandom;
  let repha_re = Regex::new(r"र्([\u{0915}-\u{0939}])([\u{093e}-\u{094c}])").unwrap();
  if let Some(m) = repha_re.find(unsplit_core) {
    if rng.random::<f64>() < 0.30 {
      let caps = repha_re.captures(unsplit_core).unwrap();
      let mut out = String::new();
      out.push_str(&unsplit_core[..m.start()]);
      out.push_str(&caps[1]);
      out.push_str("र्");
      out.push_str(&caps[2]);
      out.push_str(&unsplit_core[m.end()..]);
      return Some(out);
    }
  }
  let mut rules = synthetic_cfg().devanagari_ocr_confusions.clone();
  rules.shuffle(rng);
  for (src_sub, dst_sub) in rules {
    let min_off = if src_sub.chars().count() >= 2 {
      0
    } else {
      unsplit_core.chars().next().map(|c| c.len_utf8()).unwrap_or(0)
    };
    if min_off > unsplit_core.len() {
      continue;
    }
    if let Some(rel) = unsplit_core[min_off..].find(&src_sub) {
      let pos = min_off + rel;
      let cand = format!(
        "{}{}{}",
        &unsplit_core[..pos],
        dst_sub,
        &unsplit_core[pos + src_sub.len()..]
      );
      if cand != unsplit_core && canonical_sandhi_skeleton(&cand) != canonical_sandhi_skeleton(unsplit_core) {
        return Some(cand);
      }
    }
  }
  None
}

pub fn inject_realistic_ocr_typo<R: rand::Rng + ?Sized>(
  curated_para: &str,
  rng: &mut R,
  max_typos: usize,
) -> Option<(String, String)> {
  use rand::seq::SliceRandom;
  if curated_para.contains("[[") || curated_para.contains('<') {
    return None;
  }
  let ws_re = Regex::new(r"\s+").unwrap();
  let mut pieces: Vec<String> = Vec::new();
  let mut last = 0usize;
  for m in ws_re.find_iter(curated_para) {
    pieces.push(curated_para[last..m.start()].to_string());
    pieces.push(m.as_str().to_string());
    last = m.end();
  }
  pieces.push(curated_para[last..].to_string());

  let word_re = Regex::new(r"^[\u{0900}-\u{0963}\u{0971}-\u{097f}\-–]+[।॥,;]*$").unwrap();
  let mut cand_indices: Vec<usize> = (0..pieces.len())
    .step_by(2)
    .filter(|&i| {
      pieces[i].chars().count() >= 6 && !pieces[i].starts_with('>') && word_re.is_match(&pieces[i])
    })
    .collect();
  if cand_indices.is_empty() {
    return None;
  }
  cand_indices.shuffle(rng);
  let want_two = cand_indices.len() >= 5 && rng.random::<f64>() < 0.45;
  let n_want = cand_indices.len().min(if want_two { 2 } else { 1 }).min(max_typos);
  let mut chosen: Vec<usize> = cand_indices.into_iter().take(n_want).collect();
  chosen.sort_unstable();

  let mut pieces_sug = pieces.clone();
  let mut pieces_raw = pieces;
  let mut sentinels: Vec<(String, String)> = Vec::new();
  let punc_re = Regex::new(r"^(.*?)([।॥,;]*)$").unwrap();

  for idx in chosen {
    let Some(caps) = punc_re.captures(&pieces_sug[idx]) else {
      continue;
    };
    let core_hyp = caps[1].to_string();
    let trail_punc = caps[2].to_string();
    let unsplit_core = unsplit_sanskrit_to_raw(&core_hyp, rng, true, true, 0.0);
    if unsplit_core.chars().count() < 5 {
      continue;
    }
    let Some(corrupted) = corrupt_single_word(&unsplit_core, rng) else {
      continue;
    };
    let tag = format!("§§TYPO{}§§", sentinels.len());
    sentinels.push((tag.clone(), corrupted.clone()));
    pieces_sug[idx] = format!("[[{corrupted}|{core_hyp}]]{trail_punc}");
    pieces_raw[idx] = format!("{tag}{trail_punc}");
  }

  if sentinels.is_empty() {
    return None;
  }
  let mut raw_in = unsplit_sanskrit_to_raw(&pieces_raw.concat(), rng, true, true, 0.25);
  for (tag, corrupted) in sentinels {
    raw_in = raw_in.replace(&tag, &corrupted);
  }
  Some((raw_in, pieces_sug.concat()))
}
