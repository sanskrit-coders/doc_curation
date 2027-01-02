//! Extractor and interleaver for Tiruvāymoḻi *Bhagavad Viṣayam* commentaries
//! (`9k` Oṉbadināyirappaḍi, `24k` Irubattunālāyirappaḍi, `36k` Īḍu, and `Sīyar Arumpadavurai`).
//!
//! Sources:
//! - PBA 1975 (`aNNangarAchAryaH_1975/{01..10}_bhAgam_{01..10}.md`): single-column OCR holding
//!   9k (`ऒ।-`), 24k (`इ।-`), and 36k (`ईडु।-`) per Praveśam and Pāśuram.
//! - CK 1925 (`che-kRShNamAchAryaH_1925/{01..10}_paththu_{01..10}.md`): multi-box OCR holding
//!   6k, 9k, 12k, 24k, 36k, and page-bottom *Sīyar Arumpadavurai* (`अरुम्बदवुरै`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::{DocError, Result};

/// Normalized Tamil-in-Devanāgarī character stream with exact UTF-8 byte offset map into source.
pub struct NormMap {
  pub norm: String,
  pub byte_offsets: Vec<usize>,
}

fn map_tamil_dev_char(ch: char) -> Option<char> {
  if matches!(
    ch,
    ' ' | '\t' | '\n' | '\r' | '*' | '.' | ',' | '।' | '॥' | '(' | ')' | '[' | ']' | '-' | ':'
      | ';' | '!' | '?' | '\'' | '"' | '`' | '~' | '_' | '+' | '{' | '}' | '\\' | '्' | 'ा'
  ) || ch.is_ascii_digit()
    || ('०'..='९').contains(&ch)
  {
    return None;
  }
  let mapped = match ch {
    'ऩ' | 'ण' | 'ञ' | 'ङ' => 'न',
    'ं' => 'म',
    'ऱ' => 'र',
    'ऴ' | 'ळ' => 'ल',
    'ॆ' => 'े',
    'ऑ' | 'ऒ' => 'ो',
    'आ' => 'अ',
    'ई' | 'ि' | 'ी' | 'य' => 'इ',
    'ऊ' | 'ु' | 'ू' => 'उ',
    'ऐ' | 'ै' => 'े',
    'औ' | 'ौ' => 'ो',
    'ख' | 'ग' | 'घ' | 'ह' => 'क',
    'छ' | 'ज' | 'झ' | 'श' | 'ष' | 'च' => 'स',
    'ठ' | 'ड' | 'ढ' => 'ट',
    'थ' | 'द' | 'ध' => 'त',
    'फ' | 'ब' | 'भ' | 'व' => 'प',
    other => other,
  };
  Some(mapped)
}

pub fn norm_char_map(text: &str) -> NormMap {
  let mut norm = String::with_capacity(text.len() / 2);
  let mut byte_offsets = Vec::with_capacity(text.len() / 2);
  let mut prev: Option<char> = None;
  for (byte_idx, ch) in text.char_indices() {
    if let Some(c) = map_tamil_dev_char(ch) {
      if Some(c) == prev {
        continue;
      }
      norm.push(c);
      byte_offsets.push(byte_idx);
      prev = Some(c);
    }
  }
  NormMap { norm, byte_offsets }
}

pub fn norm_simple(text: &str) -> String {
  let stripped = strip_vp_glosses_and_num(text);
  norm_char_map(&stripped).norm
}

fn char_3grams(s: &str) -> HashSet<(char, char, char)> {
  let chars: Vec<char> = s.chars().collect();
  let mut set = HashSet::new();
  if chars.len() >= 3 {
    for w in chars.windows(3) {
      set.insert((w[0], w[1], w[2]));
    }
  }
  set
}

fn dice_3gram(a: &str, b: &str) -> f64 {
  let sa = char_3grams(a);
  let sb = char_3grams(b);
  if sa.is_empty() || sb.is_empty() {
    return 0.0;
  }
  let inter = sa.intersection(&sb).count() as f64;
  (2.0 * inter) / ((sa.len() + sb.len()) as f64)
}

fn strip_vp_glosses_and_num(text: &str) -> String {
  static GLOSS_RE: OnceLock<Regex> = OnceLock::new();
  static VNUM_RE: OnceLock<Regex> = OnceLock::new();
  let gloss_re = GLOSS_RE.get_or_init(|| Regex::new(r"\+\+\+\([^)]*\)\+\+\+").unwrap());
  let vnum_re = VNUM_RE.get_or_init(|| Regex::new(r"।?\s*[\d०-९]+।[\d०-९]+।[\d०-९]+\s*$").unwrap());
  let s = gloss_re.replace_all(text, "");
  vnum_re.replace_all(s.trim(), "").to_string()
}

pub fn extract_mula_text(md_content: &str) -> String {
  static MULA_RE: OnceLock<Regex> = OnceLock::new();
  static VP_RE: OnceLock<Regex> = OnceLock::new();
  let mula_re = MULA_RE
    .get_or_init(|| Regex::new(r"(?s)<details><summary>मूलम्.*?</summary>(.*?)</details>").unwrap());
  let vp_re = VP_RE.get_or_init(|| {
    Regex::new(r"(?s)<details open><summary>विश्वास-प्रस्तुतिः.*?</summary>(.*?)</details>").unwrap()
  });
  let body = mula_re
    .captures(md_content)
    .or_else(|| vp_re.captures(md_content))
    .and_then(|c| c.get(1))
    .map(|m| m.as_str())
    .unwrap_or("");
  strip_vp_glosses_and_num(body)
}

#[derive(Clone, Debug)]
pub struct VerseTarget {
  pub decad: usize,
  pub pasuram: usize,
  pub file_path: PathBuf,
  pub norm_mula: String,
}

/// Locate `verses` monotonically inside `raw` starting at `start_off` via Viterbi DP.
/// Returns `Option<usize>` raw byte offset for each verse.
pub fn locate_verses_dp(
  raw: &str,
  start_off: usize,
  verses: &[VerseTarget],
  prefer_6k_cue: bool,
) -> Vec<Option<usize>> {
  if verses.is_empty() {
    return vec![];
  }
  let nm = norm_char_map(raw);
  let norm_chars: Vec<char> = nm.norm.chars().collect();
  let nc_len = norm_chars.len();

  // Build 6-char gram index over norm_chars
  let mut gram_pos: HashMap<[char; 6], Vec<usize>> = HashMap::new();
  if nc_len >= 6 {
    for k in 0..=nc_len - 6 {
      let key = [
        norm_chars[k],
        norm_chars[k + 1],
        norm_chars[k + 2],
        norm_chars[k + 3],
        norm_chars[k + 4],
        norm_chars[k + 5],
      ];
      gram_pos.entry(key).or_default().push(k);
    }
  }

  let min_norm = nm
    .byte_offsets
    .iter()
    .position(|&b| b >= start_off)
    .unwrap_or(nc_len);

  static COMM_LINE_PREFIX_RE: OnceLock<Regex> = OnceLock::new();
  static SIX_K_CUE_RE: OnceLock<Regex> = OnceLock::new();
  let comm_pref_re = COMM_LINE_PREFIX_RE
    .get_or_init(|| Regex::new(r"^\s*(?:आ|ऒ|ओ|प|इ|ईडु|टु)[।.\-]").unwrap());
  let six_k_re = SIX_K_CUE_RE.get_or_init(|| Regex::new(r"(?:^|\n)\s*आ[।.\-\s]").unwrap());

  let mut all_cands: Vec<Vec<(f64, usize, usize)>> = Vec::with_capacity(verses.len());

  for v in verses {
    let vchars: Vec<char> = v.norm_mula.chars().collect();
    let tlen = vchars.len().min(45);
    let target: String = vchars[..tlen].iter().collect();
    let mut cand_norm_starts: HashSet<usize> = HashSet::new();
    if tlen >= 6 {
      let max_off = tlen.saturating_sub(6).min(30);
      for off in (0..=max_off).step_by(3) {
        let key = [
          vchars[off],
          vchars[off + 1],
          vchars[off + 2],
          vchars[off + 3],
          vchars[off + 4],
          vchars[off + 5],
        ];
        if let Some(positions) = gram_pos.get(&key) {
          for &p in positions {
            let est = p.saturating_sub(off);
            if est >= min_norm {
              cand_norm_starts.insert(est);
            }
          }
        }
      }
    }

    let vnum_re = Regex::new(&format!(r"\(\s*\*?{}\s*\*?\)", v.pasuram)).unwrap();
    let mut scored: Vec<(f64, usize, usize)> = Vec::new();
    for p in cand_norm_starts {
      if p >= nc_len {
        continue;
      }
      let raw_p = nm.byte_offsets[p];
      let line_start = raw[..raw_p].rfind('\n').map(|x| x + 1).unwrap_or(0);
      let pref = &raw[line_start..raw_p];
      if pref.contains('[') && !pref.contains(']') {
        continue;
      }
      if comm_pref_re.is_match(pref) && !pref.contains("पत्तु") {
        continue;
      }
      let cand_end = (p + tlen).min(nc_len);
      let cand: String = norm_chars[p..cand_end].iter().collect();
      let mut sc = dice_3gram(&target, &cand);
      if sc < 0.42 {
        continue;
      }
      let after_end = (raw_p + 650).min(raw.len());
      let after = safe_slice(raw, raw_p, after_end);
      if vnum_re.is_match(after) {
        sc += 0.20;
      }
      if prefer_6k_cue && six_k_re.is_match(after) {
        sc += 0.15;
      }
      // Snap raw_p to line_start if prefix on line is whitespace
      let snapped_raw = if pref.trim().is_empty() {
        line_start
      } else {
        raw_p
      };
      scored.push((sc, p, snapped_raw));
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept: Vec<(f64, usize, usize)> = Vec::new();
    for (sc, p, rp) in scored {
      if kept.iter().all(|(_, kp, _)| p.abs_diff(*kp) > 30) {
        kept.push((sc, p, rp));
      }
      if kept.len() >= 10 {
        break;
      }
    }
    all_cands.push(kept);
  }

  // Viterbi DP allowing skip (with penalty) so an empty/missing stanza never panics
  let n = verses.len();
  const SKIP_PENALTY: f64 = -0.35;
  // States per step i: either candidate j in 0..all_cands[i].len(), or SKIP = None
  let mut dp_cand: Vec<Vec<f64>> = vec![vec![]; n];
  let mut back_cand: Vec<Vec<Option<usize>>> = vec![vec![]; n]; // Some(prev_cand_idx) or None (from skip/start)
  let mut dp_skip: Vec<f64> = vec![f64::NEG_INFINITY; n];
  let back_skip: Vec<Option<usize>> = vec![None; n];

  // Track best monotonic position for skip state using a simple DP over (last_used_i, last_used_j)
  // Since skips are rare (<1%), also track the position of the best path ending at step i
  dp_skip[0] = SKIP_PENALTY;
  dp_cand[0] = all_cands[0].iter().map(|c| c.0).collect();
  back_cand[0] = vec![None; all_cands[0].len()];

  // Track running best state up to i-1 regardless of skip (storing (score, last_norm_pos, prev_cand_if_not_skipped))
  // Better: full DP where each state at step i has a valid monotonic last_norm_pos!
  // Let's keep for each step i a list of states: (score, last_norm_pos, matched_raw: Option<usize>, prev_state_idx: Option<usize>)
  let mut states: Vec<Vec<(f64, usize, Option<usize>, Option<usize>)>> = Vec::with_capacity(n);
  {
    let mut s0 = Vec::new();
    for (sc, p, rp) in &all_cands[0] {
      s0.push((*sc, *p, Some(*rp), None));
    }
    s0.push((SKIP_PENALTY, min_norm, None, None));
    states.push(s0);
  }
  for i in 1..n {
    let prev = &states[i - 1];
    let mut cur: Vec<(f64, usize, Option<usize>, Option<usize>)> = Vec::new();
    for (sc, pj, rpj) in &all_cands[i] {
      let mut best_val = f64::NEG_INFINITY;
      let mut best_k = None;
      for (k, (psc, pk, _, _)) in prev.iter().enumerate() {
        if *pk + 20 < *pj && *psc > best_val - *sc {
          let val = *psc + *sc;
          if val > best_val {
            best_val = val;
            best_k = Some(k);
          }
        }
      }
      if best_k.is_some() {
        cur.push((best_val, *pj, Some(*rpj), best_k));
      }
    }
    // Skip state at step i: take best predecessor from i-1
    let mut best_skip_val = f64::NEG_INFINITY;
    let mut best_skip_pos = min_norm;
    let mut best_skip_k = None;
    for (k, (psc, pk, _, _)) in prev.iter().enumerate() {
      let val = *psc + SKIP_PENALTY;
      if val > best_skip_val {
        best_skip_val = val;
        best_skip_pos = *pk;
        best_skip_k = Some(k);
      }
    }
    cur.push((best_skip_val, best_skip_pos, None, best_skip_k));
    states.push(cur);
  }
  let _ = (dp_cand, back_cand, dp_skip, back_skip);

  let mut out = vec![None; n];
  let mut cur_idx = states[n - 1]
    .iter()
    .enumerate()
    .max_by(|a, b| a.1 .0.partial_cmp(&b.1 .0).unwrap_or(std::cmp::Ordering::Equal))
    .map(|(idx, _)| idx)
    .unwrap_or(0);
  for i in (0..n).rev() {
    let (_, _, raw_opt, prev_opt) = states[i][cur_idx];
    out[i] = raw_opt;
    if let Some(pk) = prev_opt {
      cur_idx = pk;
    }
  }
  out
}

fn safe_slice(s: &str, start: usize, end: usize) -> &str {
  let mut st = start.min(s.len());
  let mut en = end.min(s.len());
  while st < s.len() && !s.is_char_boundary(st) {
    st += 1;
  }
  while en > st && !s.is_char_boundary(en) {
    en -= 1;
  }
  &s[st..en]
}

const ORD_STEM: &str = r"(?:मुदऱ्|मुदल्|इ\s*रण्डाम्|इरण्डाम्|इरण्डाय्|रण्डाम्|मूऩ्ऱाम्|मुऩ्ऱाम्|मुऩ्ऱम्|नालाम्|नाऩ्गाम्|नालाय|कालाम्|अञ्जाम्|ञ्जाम्|आऱाम्|आऱार्|आऱाप्|आरुम्|एऴाम्|एऴाय्|ऎऴाम्|सऴाम्|ऎट्टाम्|ऎट्टाप्|ऒऩ्बदाम्|पत्ताम्|पत्त:म्|नूलाम्|पदिऩोम्|पदिऩोराम्|निगम|नीगम|विगम)";

fn clean_pba75_text(txt: &str) -> String {
  static ACHARYA_RE: OnceLock<Regex> = OnceLock::new();
  static BV_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static RUNNING_PAT_RE: OnceLock<Regex> = OnceLock::new();
  static RUNNING_PAT_TAIL_RE: OnceLock<Regex> = OnceLock::new();
  static HEADLESS_PAT_RE: OnceLock<Regex> = OnceLock::new();
  static DIGITS_RE: OnceLock<Regex> = OnceLock::new();
  static STRAY_MARKER_RE: OnceLock<Regex> = OnceLock::new();
  static ALVAR_JIYAR_RE: OnceLock<Regex> = OnceLock::new();
  static ACHARYA_END_RE: OnceLock<Regex> = OnceLock::new();
  static BLANK_RE: OnceLock<Regex> = OnceLock::new();

  let acharya_re = ACHARYA_RE.get_or_init(|| Regex::new(r"(?i)ach?arya\.org").unwrap());
  let bv_hdr_re = BV_HDR_RE
    .get_or_init(|| Regex::new(r"(?:भगव|पगव|पुगव)\S{0,3}\s*(?:विषय|मीषय|विष)").unwrap());
  let running_pat_re = RUNNING_PAT_RE.get_or_init(|| {
    Regex::new(r#"['"]?(?:मुदल्|इरण्डाम्|मूऩ्ऱाम्|नालाम्|नाऩ्गाम्|ऐन्दाम्|आऱाम्|आऱम्|आऱाम्बत्तु|एऴाम्|एऴाम्बत्तु|ऎट्टाम्|ऒऩ्बदाम्|नऩ्बदाम्|मुऩ्बदाम्|पत्ताम्)\s*\*?(?:पत्तु|बत्तु|पूत्तु)\*?\s*[-—]+[^\n]{4,80}?(?:प्रवेशम्|\d{1,2}|वैगल्|मल्लिगै|उण्णिलाव|कङ्गुलुम्|पामरुमूवुलगु|ऎऩ्ऱैक्कु|अङ्गुमिङ्गुम्|इरुत्तुम्|ऎङ्गाऩल्|पत्ताम्\s*तिरुवाय्मॊऴि|ऐन्दाम्\s*तिरुवाय्मॊऴि)(?:\s|$)"#).unwrap()
  });
  let running_pat_tail_re = RUNNING_PAT_TAIL_RE.get_or_init(|| {
    Regex::new(r"(?:पूत्तु|पत्तु|बत्तु)\s*[-—]\s*\S+\s+(?:तिरुवाय्मॊऴि|दिरुवाय्मॊऴि)[^\n]{5,55}?(?:प्रवेशम्|\d{1,2}|ऎङ्गाऩल्|मल्लिगै)\s*$").unwrap()
  });
  let headless_pat_re = HEADLESS_PAT_RE.get_or_init(|| {
    Regex::new(r"^(?:मुदल्|इरण्डाम्|मूऩ्ऱाम्|नालाम्|ऐन्दाम्|आऱाम्|एऴाम्|ऎट्टाम्|ऒऩ्बदाम्|नऩ्बदाम्|पत्ताम्)\s*(?:पत्तु|बत्तु).*तिरुवाय्मॊऴि").unwrap()
  });
  let digits_re = DIGITS_RE.get_or_init(|| Regex::new(r"^[\d०-९]{1,3}[.,]*$").unwrap());
  let stray_marker_re =
    STRAY_MARKER_RE.get_or_init(|| Regex::new(r"^(?:ऒ|ओ|इ)[।.\-]*$").unwrap());
  let alvar_jiyar_re = ALVAR_JIYAR_RE
    .get_or_init(|| Regex::new(r"^आऴ्वार्\s*(?:ऎम्बॆरुमाऩार्|पॆरुमाऩार्)?\s*जीयर्").unwrap());
  let acharya_end_re = ACHARYA_END_RE.get_or_init(|| {
    Regex::new(r"^(?:वडक्कुत्\s*तिरुवीदिप्पिळ्ळै|नञ्जीयर्|पॆरियवाच्चाऩ्बिळ्ळै)\s*तिरुवडिगळे").unwrap()
  });
  let blank_re = BLANK_RE.get_or_init(|| Regex::new(r"\n{3,}").unwrap());

  let mut cleaned = Vec::new();
  for line in txt.lines() {
    let ls = line.trim();
    if acharya_re.is_match(ls) {
      continue;
    }
    if ls.chars().count() < 55 && bv_hdr_re.is_match(ls) {
      continue;
    }
    if ls == "*-* प्रवेशम्" {
      continue;
    }
    let s1 = running_pat_re.replace_all(ls, " ");
    let s2 = running_pat_tail_re.replace_all(s1.trim(), "");
    let ls_sub = s2.trim();
    if ls_sub.is_empty() {
      continue;
    }
    if headless_pat_re.is_match(ls_sub) && ls_sub.chars().count() < 75 {
      continue;
    }
    if digits_re.is_match(ls_sub) || stray_marker_re.is_match(ls_sub) {
      continue;
    }
    if alvar_jiyar_re.is_match(ls_sub) || acharya_end_re.is_match(ls_sub) {
      continue;
    }
    cleaned.push(ls_sub.to_string());
  }
  let joined = cleaned.join("\n").trim().to_string();
  blank_re.replace_all(&joined, "\n\n").to_string()
}

#[derive(Clone, Debug, Default)]
pub struct UnitCommentaries {
  pub c9k: String,
  pub c24k: String,
  pub c36k: String,
  pub arumpadam: String,
  pub chunk_span: (usize, usize),
  pub span_9k: Option<(usize, usize)>,
  pub span_24k: Option<(usize, usize)>,
  pub span_36k: Option<(usize, usize)>,
}

struct LayerSplit {
  c9k: String,
  c24k: String,
  c36k: String,
  span_9k: Option<(usize, usize)>,
  span_24k: Option<(usize, usize)>,
  span_36k: Option<(usize, usize)>,
}

fn split_pba75_three_layers(chunk: &str, is_pravesam: bool) -> LayerSplit {
  static NINE_K_RE: OnceLock<Regex> = OnceLock::new();
  static TF_K_VERSE_RE: OnceLock<Regex> = OnceLock::new();
  static TF_K_PRAV_RE: OnceLock<Regex> = OnceLock::new();
  static IDU_EXPLICIT_RE: OnceLock<Regex> = OnceLock::new();
  static IDU_ORD_RE: OnceLock<Regex> = OnceLock::new();
  static IDU_MID_RE: OnceLock<Regex> = OnceLock::new();
  static PVP_END_RE: OnceLock<Regex> = OnceLock::new();

  let nine_k_re = NINE_K_RE.get_or_init(|| {
    Regex::new(r"(?m)(?:^\s*|\(\d+\)\s*|\s+)(?:ऒ|ओ)\s*[।.\-—:]+|^\s*(?:०|4\.U|59\.|7\.|१\.)\s*[।.\-—:]+|^\s*(?:नञ्जीयर्\s*अरुळिच्चॆय्द\s*)?(?:ऒऩ्बदि(?:ऩा|ऩु|ना|ऩू)[^\n]{0,20}?(?:यिरप्पडि|प्पडि|सीरप्पर्)[^\n]{0,30}?(?:अवतारिगै|व्याख्यानम्|व्याक्याऩम्)|नञ्जीयर्\s*अरुळिच्चॆय्द\s*ऒऩ्बदि)").unwrap()
  });
  let tf_k_verse_re = TF_K_VERSE_RE.get_or_init(|| {
    Regex::new(&format!(
      r"(?m)^\s*(?:(?:इ|ई)\s*[।.\-—:]+|[\-\.\s]*{ORD_STEM}[^\n]{{0,18}}?(?:बाट्टिल्|पाट्टिल्|त्तिल्|बाट्टु|पाट्टु)[।.\-,\s])|^\s*पॆरियवाच्चाऩ्\s*(?:बि|पि)ळ्ळै\s*अरुळिच्\s*चॆय्द\s*इरुबत्तु"
    ))
    .unwrap()
  });
  let tf_k_prav_re = TF_K_PRAV_RE.get_or_init(|| {
    Regex::new(r"(?m)^\s*(?:इ|ई)?\s*[।.\-—:]+\s*(?:[अआइईउऊएऐऒऎओऔऑक-ह]|\S+दिरुवाय्मॊऴि|\S+म्\s*पत्तु|कीऴ्)|^\s*(?:पॆरियवाच्चाऩ्\s*(?:बि|पि)ळ्ळै\s*अरुळिच्\s*चॆय्द\s*)?इरुबत्तु\s*नालायिरप्पडि(?:यिऩ्\s*अवतारिगै)?").unwrap()
  });
  let idu_exp_re = IDU_EXPLICIT_RE.get_or_init(|| {
    Regex::new(&format!(
      r"(?m)^\s*[\*\.\-]*\s*(?:नम्बिळ्ळै[^\n]*?)?(?:ईडु|टु|सडु|एडु|ऎडु|नडु|रु|ईदु|ईड़ु|ईङु|ईतु|इदु|विडु)\s*(?:[।.\-—,:;\*\d०-९\s]+|\n\s*[।.\-—,:;\*]+|\s+{ORD_STEM})"
    ))
    .unwrap()
  });
  let idu_ord_re = IDU_ORD_RE.get_or_init(|| {
    Regex::new(&format!(
      r"(?m)^\s*[\*\.\-—]+\s*{ORD_STEM}[^\n]{{0,18}}?(?:बाट्टु|पाट्टु|त्तिल्)|^\s*{ORD_STEM}[^\n]{{0,18}}?(?:बाट्टु|पाट्टु)[।.\-,\s]"
    ))
    .unwrap()
  });
  let idu_mid_re = IDU_MID_RE
    .get_or_init(|| Regex::new(&format!(r"(?:ईडु[।.\-,:\s]+{ORD_STEM})")).unwrap());
  let pvp_end_re = PVP_END_RE
    .get_or_init(|| Regex::new(r"पॆरियवाच्चाऩ्बिळ्ळै\s*तिरुवडिगळे\s*सरणम्[^\n]*\n").unwrap());

  let m9 = nine_k_re.find(chunk);
  let raw_s9_start = m9.map(|m| m.start()).unwrap_or(0);
  let s9_end = m9.map(|m| m.end()).unwrap_or(0);
  // If nine_k_re matched `(5) ऒ।--` or `... ऒ।-` mid-line, snap s9_start to `ऒ`/`ओ`
  let s9_start = if let Some(m) = m9 {
    let ms = m.as_str();
    if let Some(paren_end) = ms.find(')') {
      let after_paren = ms[paren_end + 1..].trim_start();
      raw_s9_start + (ms.len() - after_paren.len())
    } else if ms.starts_with(char::is_whitespace) {
      raw_s9_start + (ms.len() - ms.trim_start().len())
    } else {
      raw_s9_start
    }
  } else {
    0
  };
  let search_24_from = if m9.is_some() {
    chunk[s9_end..]
      .find('\n')
      .map(|nl| s9_end + nl + 1)
      .unwrap_or(s9_end)
  } else {
    0
  };

  // Bound 24k search by explicit 36k boundary if present (prevents 24k regex from matching inside 36k)
  let explicit_36_bound = pvp_end_re
    .find(chunk)
    .map(|m| m.end())
    .or_else(|| {
      if is_pravesam {
        static PRAV_IDU_HDR_RE: OnceLock<Regex> = OnceLock::new();
        let r = PRAV_IDU_HDR_RE.get_or_init(|| {
          Regex::new(r"(?m)^\s*(?:नम्बिळ्ळै[^\n]*?)?(?:ईडु|ईदु|ईड़ु|टु)\s*[।.\-—,:]*|^\s*(?:नम्बिळ्ळै\s*तिरुवाय्मलर्न्दरुळि[नऩ]?|वडक्कुत्तिरुवीदिप्पिळ्ळै\s*पट्टोलै\s*कॊण्डरुळि[नऩ]?)\s*(?:ईडु|वडक्कुत्तिरुवीदि)").unwrap()
        });
        r.find(&chunk[search_24_from..]).map(|m| search_24_from + m.start())
      } else {
        idu_exp_re.find(&chunk[search_24_from..]).map(|m| search_24_from + m.start())
      }
    })
    .unwrap_or(chunk.len());

  let m24 = if search_24_from < explicit_36_bound {
    if is_pravesam {
      tf_k_prav_re
        .find(&chunk[search_24_from..explicit_36_bound])
        .map(|m| (search_24_from + m.start(), search_24_from + m.end()))
    } else {
      tf_k_verse_re
        .find(&chunk[search_24_from..explicit_36_bound])
        .map(|m| (search_24_from + m.start(), search_24_from + m.end()))
    }
  } else {
    None
  };
  let s24_start = m24.map(|x| x.0);
  let after_24 = m24.map(|x| x.1).unwrap_or(s9_end);
  let sub_start = chunk[after_24..]
    .find('\n')
    .map(|nl| after_24 + nl)
    .unwrap_or(after_24);

  let s36_start = if let Some(m_pvp) = pvp_end_re.find(chunk) {
    Some(m_pvp.end())
  } else if is_pravesam {
    static PRAV_IDU_RE: OnceLock<Regex> = OnceLock::new();
    static PRAV_IDU2_RE: OnceLock<Regex> = OnceLock::new();
    let r1 = PRAV_IDU_RE.get_or_init(|| {
      Regex::new(r"(?m)^\s*(?:नम्बिळ्ळै[^\n]*?)?(?:ईडु|ईदु|ईड़ु|टु)\s*[।.\-—,:]*|^\s*(?:नम्बिळ्ळै\s*तिरुवाय्मलर्न्दरुळि[नऩ]?|वडक्कुत्तिरुवीदिप्पिळ्ळै\s*पट्टोलै\s*कॊण्डरुळि[नऩ]?)\s*(?:ईडु|वडक्कुत्तिरुवीदि)").unwrap()
    });
    let r2 = PRAV_IDU2_RE
      .get_or_init(|| Regex::new(r"(?m)^.*?(?:ईडु|ईदु)[।.\-—,:]+").unwrap());
    r1.find(&chunk[sub_start..])
      .or_else(|| r2.find(&chunk[sub_start..]))
      .map(|m| sub_start + m.start())
  } else {
    idu_exp_re
      .find(&chunk[sub_start..])
      .or_else(|| idu_ord_re.find(&chunk[sub_start..]))
      .or_else(|| idu_mid_re.find(&chunk[sub_start..]))
      .map(|m| sub_start + m.start())
      .or_else(|| idu_exp_re.find(&chunk[s9_end..]).map(|m| s9_end + m.start()))
  };

  let span_9k = match (m9, s24_start, s36_start) {
    (Some(_), Some(e), _) if e > s9_start => Some((s9_start, e)),
    (Some(_), None, Some(e)) if e > s9_start => Some((s9_start, e)),
    (Some(_), None, None) if chunk.len() > s9_start => Some((s9_start, chunk.len())),
    _ => None,
  };
  let c9k = span_9k
    .map(|(s, e)| clean_pba75_text(chunk[s..e].trim()))
    .unwrap_or_default();

  let span_24k = match (s24_start, s36_start) {
    (Some(s), Some(e)) if e > s => Some((s, e)),
    (Some(s), None) if chunk.len() > s => Some((s, chunk.len())),
    _ => None,
  };
  let c24k = span_24k
    .map(|(s, e)| clean_pba75_text(chunk[s..e].trim()))
    .unwrap_or_default();

  let span_36k = s36_start.filter(|&s| chunk.len() > s).map(|s| (s, chunk.len()));
  let c36k = span_36k
    .map(|(s, e)| clean_pba75_text(chunk[s..e].trim()))
    .unwrap_or_default();

  LayerSplit {
    c9k,
    c24k,
    c36k,
    span_9k,
    span_24k,
    span_36k,
  }
}

fn split_v11_and_next_pravesam(chunk: &str) -> (&str, &str, usize) {
  static ALVAR_JIYAR_RE: OnceLock<Regex> = OnceLock::new();
  static PRAV_TITLE_RE: OnceLock<Regex> = OnceLock::new();
  static RUNNING_CENTUM_RE: OnceLock<Regex> = OnceLock::new();
  let aj_re = ALVAR_JIYAR_RE.get_or_init(|| {
    Regex::new(r"आऴ्वार्\s+(?:ऎम्बॆरुमाऩार्|पॆरुमाऩार्)?\s*जीयर्|आऴ्वार्\s+तिरुवडिगळे\s+सरणम्").unwrap()
  });
  let pt_re = PRAV_TITLE_RE.get_or_init(|| Regex::new(r"(?:प्रवेशम्|पिरवेसम्|प्रवेसम्)").unwrap());
  let rc_re = RUNNING_CENTUM_RE.get_or_init(|| {
    Regex::new(r"(?:मुदल्|इरण्डाम्|मूऩ्ऱाम्|नाऩ्गाम्|नालाम्|ऐन्दाम्|आऱाम्|एऴाम्|ऎट्टाम्|ऒऩ्बदाम्|सऩ्बदाम्|पत्ताम्)\s*\*?(?:पत्तु|बत्तु|पदु)\*?\s*[-—]").unwrap()
  });

  let mut line_starts = Vec::new();
  let mut pos = 0usize;
  for l in chunk.split_inclusive('\n') {
    line_starts.push((pos, l));
    pos += l.len();
  }
  for i in 1..line_starts.len() {
    let (off, l) = line_starts[i];
    if aj_re.is_match(l)
      || (l.contains("आऴ्वार्")
        && i + 1 < line_starts.len()
        && line_starts[i + 1].1.contains("जीयर्"))
    {
      return (&chunk[..off], &chunk[off..], off);
    }
  }
  for &(off, l) in line_starts.iter().skip(1) {
    if pt_re.is_match(l) && !rc_re.is_match(l) && !l.contains("http") && !l.contains("महाप्रवेश") {
      return (&chunk[..off], &chunk[off..], off);
    }
  }
  (chunk, "", chunk.len())
}

/// Extract 9k, 24k, 36k per `(decad, pasuram)` (where `pasuram == 0` is Praveśam) from a PBA 1975 volume.
pub fn extract_pba75_volume(
  centum: usize,
  pba_path: &Path,
  verses: &[VerseTarget],
) -> Result<BTreeMap<(usize, usize), UnitCommentaries>> {
  let raw = fs::read_to_string(pba_path)?;
  static TODO_END_RE: OnceLock<Regex> = OnceLock::new();
  let todo_end = TODO_END_RE.get_or_init(|| Regex::new(r"</details>\s*\n").unwrap());
  let mut start_off = todo_end.find(&raw).map(|m| m.end()).unwrap_or(0);
  if centum == 1 {
    if let Some(m) = Regex::new(r"नञ्जीयर्\s*अरुळिच्चॆय्द\s*ऒऩ्बदिऩायिरप्पडियिऩ्\s*अवतारिगै")
      .unwrap()
      .find(&raw[start_off..])
    {
      start_off += m.start();
    }
  }
  let locs = locate_verses_dp(&raw, start_off, verses, false);
  let mut pravesam_chunks: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
  let mut verse_chunks: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();

  let first_v_pos = locs.iter().flatten().next().copied().unwrap_or(raw.len());
  let p1_start = if centum == 1 {
    start_off
  } else {
    Regex::new(r"प्रवेशम्")
      .unwrap()
      .find(&raw[start_off..first_v_pos])
      .map(|m| start_off + m.start())
      .unwrap_or(start_off)
  };
  pravesam_chunks.insert(1, (p1_start, first_v_pos));

  static END_CENTUM_RE: OnceLock<Regex> = OnceLock::new();
  let end_c_re = END_CENTUM_RE.get_or_init(|| {
    Regex::new(r"(?m)(?:^|\n)\s*(?:वडक्कुत्\s*तिरुवीदिप्पिळ्ळै\s*तिरुवडिगळे|तिरुवाय्मॊऴि\s*नूऱ्ऱन्दादि|मणवाळ\s*मामुऩिगळ्[^\n]*नूऱ्ऱन्दादि|आऴ्वार्\s*ऎम्बॆरुमाऩार्\s*जीयर्)").unwrap()
  });

  // Group verses with their start positions
  let mut valid_locs: Vec<(usize, usize, usize)> = Vec::new();
  for (i, v) in verses.iter().enumerate() {
    if let Some(pos) = locs[i] {
      valid_locs.push((v.decad, v.pasuram, pos));
    }
  }

  for idx in 0..valid_locs.len() {
    let (d, p, pos) = valid_locs[idx];
    let end_pos = if idx + 1 < valid_locs.len() {
      valid_locs[idx + 1].2
    } else {
      raw.len()
    };
    let chunk = &raw[pos..end_pos];
    let is_last_of_decad = idx + 1 == valid_locs.len() || valid_locs[idx + 1].0 != d;
    if is_last_of_decad {
      if d < 10 {
        let (_v_part, _next_p, split_rel) = split_v11_and_next_pravesam(chunk);
        verse_chunks.insert((d, p), (pos, pos + split_rel));
        pravesam_chunks.insert(d + 1, (pos + split_rel, end_pos));
      } else {
        let trimmed_end = if let Some(m_end) = end_c_re.find(chunk) {
          pos + m_end.start()
        } else {
          end_pos
        };
        verse_chunks.insert((d, p), (pos, trimmed_end));
      }
    } else {
      verse_chunks.insert((d, p), (pos, end_pos));
    }
  }

  let shift_span = |base: usize, sp: Option<(usize, usize)>| -> Option<(usize, usize)> {
    sp.map(|(s, e)| (base + s, base + e))
  };

  let mut out: BTreeMap<(usize, usize), UnitCommentaries> = BTreeMap::new();
  for (&d, &(cs, ce)) in &pravesam_chunks {
    let sp = split_pba75_three_layers(&raw[cs..ce], true);
    out.insert(
      (d, 0),
      UnitCommentaries {
        c9k: sp.c9k,
        c24k: sp.c24k,
        c36k: sp.c36k,
        arumpadam: String::new(),
        chunk_span: (cs, ce),
        span_9k: shift_span(cs, sp.span_9k),
        span_24k: shift_span(cs, sp.span_24k),
        span_36k: shift_span(cs, sp.span_36k),
      },
    );
  }
  for (&(d, p), &(cs, ce)) in &verse_chunks {
    let sp = split_pba75_three_layers(&raw[cs..ce], false);
    out.insert(
      (d, p),
      UnitCommentaries {
        c9k: sp.c9k,
        c24k: sp.c24k,
        c36k: sp.c36k,
        arumpadam: String::new(),
        chunk_span: (cs, ce),
        span_9k: shift_span(cs, sp.span_9k),
        span_24k: shift_span(cs, sp.span_24k),
        span_36k: shift_span(cs, sp.span_36k),
      },
    );
  }
  Ok(out)
}

fn clean_ck25_comm_lines(lines: &[&str]) -> String {
  static HDR_RE: OnceLock<Regex> = OnceLock::new();
  static FTR_RE: OnceLock<Regex> = OnceLock::new();
  static VYAK_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static DIGITS_RE: OnceLock<Regex> = OnceLock::new();
  static NOISE_RE: OnceLock<Regex> = OnceLock::new();
  static BLANK_RE: OnceLock<Regex> = OnceLock::new();

  let hdr_re = HDR_RE.get_or_init(|| Regex::new(r"तिरुवाय्?मॊऴि\s*[-—–_]+").unwrap());
  let ftr_re = FTR_RE.get_or_init(|| Regex::new(r"^\s*[^\n]{0,15}[-—]\s*पा[।.\s]").unwrap());
  let vyak_hdr_re = VYAK_HDR_RE.get_or_init(|| Regex::new(r"व्याक्या\s*नङ्गळ्").unwrap());
  let digits_re = DIGITS_RE.get_or_init(|| Regex::new(r"^[\d०-९]{1,3}[.,]*$").unwrap());
  let noise_re = NOISE_RE.get_or_init(|| Regex::new(r"^[\W\dA-Za-zक-ह]{1,3}$").unwrap());
  let blank_re = BLANK_RE.get_or_init(|| Regex::new(r"\n{3,}").unwrap());

  let mut kept = Vec::new();
  for &l in lines {
    let ls = l.trim();
    if ls.is_empty()
      || hdr_re.is_match(ls)
      || ftr_re.is_match(ls)
      || vyak_hdr_re.is_match(ls)
      || digits_re.is_match(ls)
    {
      continue;
    }
    if noise_re.is_match(ls) && ls.chars().count() <= 2 {
      continue;
    }
    kept.push(ls);
  }
  let joined = kept.join("\n").trim().to_string();
  blank_re.replace_all(&joined, "\n\n").to_string()
}

#[derive(Clone, Debug, Default)]
pub struct CkUnit {
  pub text: String,
  pub line_indices: Vec<usize>,
}

pub type ArumpadamUnit = CkUnit;

#[derive(Clone, Debug, Default)]
pub struct CkVolumeExtracted {
  pub arumpadam: BTreeMap<(usize, usize), CkUnit>,
  pub c12k: BTreeMap<(usize, usize), CkUnit>,
  pub c24k: BTreeMap<(usize, usize), CkUnit>,
  pub c9k: BTreeMap<(usize, usize), CkUnit>,
  pub nrr_line_indices: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CkLayer {
  Arumpadam,
  L6k,
  L9k,
  L12k,
  L24k,
  L36k,
  Nrr,
}

fn extract_details_body_by_prefix(doc: &str, summary_prefix: &str) -> String {
  let pat = format!("<details><summary>{summary_prefix}");
  let Some(pos) = doc.find(&pat) else {
    return String::new();
  };
  let Some(end) = find_matching_details_end(doc, pos) else {
    return String::new();
  };
  let slice = &doc[pos..end];
  let Some(sum_end) = slice.find("</summary>") else {
    return String::new();
  };
  let inner = &slice[sum_end + "</summary>".len()..];
  let inner = inner.strip_suffix("</details>").unwrap_or(inner);
  inner.trim().to_string()
}

fn make_5gram_set(text: &str) -> HashSet<String> {
  let n = norm_simple(text);
  let chars: Vec<char> = n.chars().collect();
  let mut g = HashSet::new();
  if chars.len() >= 5 {
    for w in chars.windows(5) {
      g.insert(w.iter().collect());
    }
  }
  g
}

/// Parse all 100 clean 4-line *Tiruvāymoḻi Nūṟṟantādi* verses from
/// `tiruvAy-moLHi-nURRaNDAdi/sarva-prastutiH.md` keyed by `(centum, decad)`.
pub fn extract_clean_nrr_verses(nrr_path: &Path) -> Result<BTreeMap<(usize, usize), String>> {
  let raw = fs::read_to_string(nrr_path)?;
  let sec_re =
    Regex::new(r"(?m)^## तिरुवाय्मॊऴि नूऱ्ऱन्दादि – ऎळिय विळक्कवुरै – पासुरङ्गळ् .+$").unwrap();
  let pas_hdr_re = Regex::new(r"(?m)^[^\n*#!\[]+पासुरम्[।.]").unwrap();

  let mut sec_starts: Vec<(usize, usize)> = Vec::new();
  for m in sec_re.find_iter(&raw) {
    sec_starts.push((m.start(), m.end()));
  }
  let mut out = BTreeMap::new();
  for (c_idx, &(_s_start, s_end)) in sec_starts.iter().enumerate() {
    let centum = c_idx + 1;
    if centum > 10 {
      break;
    }
    let next_bound = if c_idx + 1 < sec_starts.len() {
      sec_starts[c_idx + 1].0
    } else {
      raw[s_end..]
        .find("\n## ")
        .map(|x| s_end + x)
        .unwrap_or(raw.len())
    };
    let sec = &raw[s_end..next_bound];
    let mut hdr_offsets: Vec<usize> = pas_hdr_re.find_iter(sec).map(|m| m.start()).collect();
    for d_idx in 0..hdr_offsets.len().min(10) {
      let est = hdr_offsets[d_idx];
      let eend = if d_idx + 1 < hdr_offsets.len() {
        hdr_offsets[d_idx + 1]
      } else {
        sec.len()
      };
      let ent = &sec[est..eend];
      let mut vlines: Vec<String> = Vec::new();
      let mut in_v = false;
      for l in ent.lines().skip(1) {
        let ls = l.trim();
        if ls.is_empty() {
          continue;
        }
        if !in_v && ls.starts_with('*') {
          in_v = true;
        }
        if in_v {
          let clean = ls.replace('*', "").trim().to_string();
          if !clean.is_empty() {
            vlines.push(clean);
          }
          if ls.ends_with('*') && vlines.len() >= 4 {
            break;
          }
          if vlines.len() == 4 {
            break;
          }
        }
      }
      if !vlines.is_empty() {
        out.insert((centum, d_idx + 1), vlines.join("  \n"));
      }
    }
    let _ = &mut hdr_offsets;
  }
  Ok(out)
}

pub fn find_pba_nrr_span(raw: &str) -> Option<(usize, usize)> {
  static NRR_HDR_RE: OnceLock<Regex> = OnceLock::new();
  let hdr_re = NRR_HDR_RE.get_or_init(|| {
    Regex::new(r"(?m)^(?:मणवाळ\s*मामुऩिग[^\n]*नूऱ्ऱन्दादि|तिरुवाय्मॊऴि\s*नूऱ्ऱन्दादि)").unwrap()
  });
  let m = hdr_re.find(raw)?;
  Some((m.start(), raw.len()))
}

/// Extract *Sīyar Arumpadavurai*, `12k`, fallback `24k`/`9k`, and *Nūṟṟantādi* lines
/// from a CK 1925 volume, using existing `sarva` blocks + `pba_units` to avoid cross-layer bleed.
pub fn extract_ck25_volume(
  centum: usize,
  ck_path: &Path,
  verses: &[VerseTarget],
  known_layers: &BTreeMap<(usize, usize), (String, String, String, String, String)>,
  nrr_verses: &BTreeMap<(usize, usize), String>,
) -> Result<CkVolumeExtracted> {
  let raw_full = fs::read_to_string(ck_path)?;
  let end_bound = match centum {
    3 => Regex::new(r"(?m)^\s*नाऩ्गाम्\s*पत्तु\s*$")
      .unwrap()
      .find(&raw_full)
      .map(|m| m.start()),
    5 => Regex::new(r"(?m)^\s*आऱाम्\s*पत्तु\s*$")
      .unwrap()
      .find(&raw_full)
      .map(|m| m.start()),
    7 => Regex::new(r"(?m)^\s*ऎट्टाम्\s*पत्तु\s*$")
      .unwrap()
      .find(&raw_full)
      .map(|m| m.start()),
    _ => None,
  }
  .unwrap_or(raw_full.len());
  let raw = &raw_full[..end_bound];
  static TODO_END_RE: OnceLock<Regex> = OnceLock::new();
  let todo_end = TODO_END_RE.get_or_init(|| Regex::new(r"</details>\s*\n").unwrap());
  let mut start_off = todo_end.find(raw).map(|m| m.end()).unwrap_or(0);
  if centum == 1 {
    if let Some(m) = Regex::new(r"नञ्जीय[रर्].*अवतारिगै")
      .unwrap()
      .find(&raw[start_off..])
    {
      start_off += m.start();
    }
  }
  let locs = locate_verses_dp(raw, start_off, verses, true);

  // Build sorted list of (byte_pos, decad, pasuram)
  let mut anchors: Vec<(usize, usize, usize)> = Vec::new();
  for (i, v) in verses.iter().enumerate() {
    if let Some(pos) = locs[i] {
      anchors.push((pos, v.decad, v.pasuram));
    }
  }

  // Locate decad transitions for Praveśam (`0`)
  let mut pravesam_starts: BTreeMap<usize, usize> = BTreeMap::new();
  pravesam_starts.insert(1, start_off);
  for w in anchors.windows(2) {
    if w[1].1 != w[0].1 {
      let slice = &raw[w[0].0..w[1].0];
      if let Some(m) = Regex::new(
        r"(?:प्रवेशम्|प्रवेङ्गळ्|प्रवेसङ्गळ्|प्रवेशङ्गळ्|प्रवेम्|प्रवोम्|आऴ्वार्\s*तिरुवडिगळे)",
      )
      .unwrap()
      .find(slice)
      {
        pravesam_starts.insert(w[1].1, w[0].0 + m.start());
      }
    }
  }

  // Precompute 5-gram sets per unit from existing sarva + PBA layers
  // Tuple in known_layers: (6k, 9k, 12k, 24k, 36k+arumpadam)
  let mut grams_9_24_36: BTreeMap<(usize, usize), HashSet<String>> = BTreeMap::new();
  let mut grams_non_12k: BTreeMap<(usize, usize), HashSet<String>> = BTreeMap::new();
  let mut grams_non_24k: BTreeMap<(usize, usize), HashSet<String>> = BTreeMap::new();
  let mut grams_non_9k: BTreeMap<(usize, usize), HashSet<String>> = BTreeMap::new();
  for (&k, (s6, s9, s12, s24, s36_ar)) in known_layers {
    grams_9_24_36.insert(k, make_5gram_set(&format!("{s9}\n{s24}\n{s36_ar}")));
    grams_non_12k.insert(k, make_5gram_set(&format!("{s6}\n{s9}\n{s24}\n{s36_ar}")));
    grams_non_24k.insert(k, make_5gram_set(&format!("{s6}\n{s9}\n{s12}\n{s36_ar}")));
    grams_non_9k.insert(k, make_5gram_set(&format!("{s6}\n{s12}\n{s24}\n{s36_ar}")));
  }

  // Precompute 4-gram sets for Nūṟṟantādi verses of this centum (plus taniyans)
  let mut nrr_grams: HashSet<String> = HashSet::new();
  for d in 1..=10 {
    if let Some(v) = nrr_verses.get(&(centum, d)) {
      let n = norm_simple(v);
      let chars: Vec<char> = n.chars().collect();
      if chars.len() >= 4 {
        for w in chars.windows(4) {
          nrr_grams.insert(w.iter().collect());
        }
      }
    }
  }
  for taniyan in [
    "अल्लुम्बगलुम् अनुबविप्पार् तङ्गळुक्कुच् चॊल्लुम् पॊरुळुम् तॊगुत्तुरैत्ताऩ् नल्ल मणवाळमामुऩिवऩ् माऱऩ् मऱैक्कुत् तणवा नूऱ्ऱन्दादि ताऩ्",
    "मऩ्ऩुबुगऴ्सेर् मणवाळ मामुऩिवऩ् तऩ् अरुळाल् उट्पॊरुळ्गळ् तऩ्ऩुडऩे सॊऩ्ऩ तिरुवाय्मॊऴि नूऱ्ऱन्दादियाम् तेऩै ऒरुवादरुन्दु नॆञ्जे उऱ्ऱु",
  ] {
    let n = norm_simple(taniyan);
    let chars: Vec<char> = n.chars().collect();
    if chars.len() >= 4 {
      for w in chars.windows(4) {
        nrr_grams.insert(w.iter().collect());
      }
    }
  }

  // Regexes for line classification
  static AR_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static AR_PRAV_RE: OnceLock<Regex> = OnceLock::new();
  static AR_PREFIX_RE: OnceLock<Regex> = OnceLock::new();
  static PAGE_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static PAGE_FTR_RE: OnceLock<Regex> = OnceLock::new();
  static SIX_K_START_RE: OnceLock<Regex> = OnceLock::new();
  static NINE_K_START_RE: OnceLock<Regex> = OnceLock::new();
  static TWELVE_K_START_RE: OnceLock<Regex> = OnceLock::new();
  static TWELVE_K_PRAV_RE: OnceLock<Regex> = OnceLock::new();
  static TWELVE_K_PRAV_D1_RE: OnceLock<Regex> = OnceLock::new();
  static TF_K_START_RE: OnceLock<Regex> = OnceLock::new();
  static TF_K_PRAV_D1_RE: OnceLock<Regex> = OnceLock::new();
  static IDU_START_RE: OnceLock<Regex> = OnceLock::new();
  static AR_CUE_RE: OnceLock<Regex> = OnceLock::new();
  static RATNA_END_RE: OnceLock<Regex> = OnceLock::new();
  static NRR_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static ALVAR_END_RE: OnceLock<Regex> = OnceLock::new();

  let ar_hdr_re = AR_HDR_RE.get_or_init(|| {
    Regex::new(&format!(
      r#"^\s*[\*\.\-"'\d\s†प्र।?]*{ORD_STEM}[^\n]{{0,18}}?(?:बाट्टु|पाट्टु)\s*[।.\-—:,]*\s*(?:[-—।:]\s*)?[^\n]{{0,70}}?(?:इत्यादि|इति|इदयादि|इत्या\s*ति|इत्यागि|इत्पादि|इच्चादि|ऎऩ्ऱ|अवतारि|विवरण|सप्तार्त्त|पदङ्गळै|भावम्|हावम्)"#
    ))
    .unwrap()
  });
  let ar_prav_re = AR_PRAV_RE.get_or_init(|| {
    Regex::new(r"^\s*[^\n]{2,45}?[-—।:\s]+(?:प्रवेशम्|प्रवे[सू]|पिरवेसम्|पिरव|प्रवेशे|परवेसम|परवोम|प्रवे[।.])[,।\-\s:;]").unwrap()
  });
  let ar_prefix_re = AR_PREFIX_RE.get_or_init(|| {
    Regex::new(r"^\s*(?:प्र\s*[:.\-—]+|सीयर्\s*अरुम्बद)").unwrap()
  });
  let page_hdr_re = PAGE_HDR_RE.get_or_init(|| Regex::new(r"तिरुवाय्?मॊऴि\s*[-—–_]+").unwrap());
  let page_ftr_re = PAGE_FTR_RE.get_or_init(|| {
    Regex::new(r"^\s*[^\n]{0,20}[-—]\s*पा[।.\s]|व्याक्या\s*नङ्गळ्").unwrap()
  });
  let six_k_re = SIX_K_START_RE
    .get_or_init(|| Regex::new(r"^\s*(?:आ\s*[।.\-—:]+|आऱायिरप्पडि[।.\s]*$)").unwrap());
  let nine_k_re = NINE_K_START_RE.get_or_init(|| {
    Regex::new(r"^\s*(?:(?:ऒ|ओ)\s*[।.\-—:]+|ऒऩ्बदि[ऩन]ायिरप्पडि(?:यिऩ्\s*अवतारिगै|[।.\s]*$))").unwrap()
  });
  let twelve_k_re = TWELVE_K_START_RE
    .get_or_init(|| Regex::new(r"^\s*प\s*[।.\-—:]+(?:\s*[^\n]|$)").unwrap());
  let twelve_k_prav_re = TWELVE_K_PRAV_RE.get_or_init(|| {
    Regex::new(r"^\s*प\s*[।.\-—:]+\s*(?:अनन्तरम्|अन्तरम्|अन्दादिया|इरण्डा|मूऩ्ऱा|नाला|नाऩ्गा|अञ्जा|आऱा|एऴा|ऎट्टा|ऒऩ्बदा|पत्ता|कीऴ्|सर्वस्मात्|[अआइईउऊएऐऒऎओऔऑक-ह])").unwrap()
  });
  let twelve_k_prav_d1_re = TWELVE_K_PRAV_D1_RE.get_or_init(|| {
    Regex::new(r"^\s*(?:अऴगियमणवाळच्चीय[रर्]\s*अरुळिच्चॆय्द\s*)?पऩ्ऩीरायिरप्पडि(?:यिऩ्\s*अवतारिगै|[।.,\s]*$)").unwrap()
  });
  let tf_k_re = TF_K_START_RE.get_or_init(|| {
    Regex::new(&format!(
      r"^\s*(?:(?:इ|ई)\s*[।.\-—:]+|इ\s+{ORD_STEM}[^\n]{{0,18}}?(?:बाट्टिल्|पाट्टिल्|त्तिल्))"
    ))
    .unwrap()
  });
  let tf_k_prav_d1_re = TF_K_PRAV_D1_RE
    .get_or_init(|| Regex::new(r"^\s*इरुबत्ति[ऩन]ालायिरप्पडि(?:यिऩ्\s*अवतारिगै|[।.,\s]*$)").unwrap());
  let idu_re = IDU_START_RE.get_or_init(|| {
    Regex::new(r"^\s*(?:ईडु|ईैडु|ईदु|टु\s*[।.\-—:]+|सडु\s*[।.\-—]+|नडु\s*[।.\-—]+|वडक्कुत्तिरुवीदिप्पिळ्ळै\s*पट्टोलै)").unwrap()
  });
  let ar_cue_re = AR_CUE_RE.get_or_init(|| {
    Regex::new(r"(?:ऎऩ्ऱदुक्कु|भावम्|हावम्|विवरणम्|अवतारिगै|तात्पर्यम्|अनुसन्देयम्|क्रमेण\s*अन्वय|इति\s+\S+|इदि\s+\S+|वाक्यत्वयम्|सादु\s*;)").unwrap()
  });
  let ratna_end_re = RATNA_END_RE.get_or_init(|| {
    Regex::new(r"^\s*(?:त्रविडोबनिषत्|तरविडोबनिषत्|त्रमिडोबनिषत्)").unwrap()
  });
  let nrr_hdr_re = NRR_HDR_RE.get_or_init(|| {
    Regex::new(r"(?:श्रीमन्\s*मणवाळमामुऩिगळ्[^\n]*नूऱ्ऱन्दादि|तिरुवाय्?मॊऴि\s*नूऱ्ऱन्दादि|^नूऱ्ऱन्दादि[।.\-\s:;]*$)").unwrap()
  });
  let alvar_end_re = ALVAR_END_RE
    .get_or_init(|| Regex::new(r"आऴ्?वार्\s*तिरुवडिगळे|मुदऱ्पददु\s*समबूाणम").unwrap());

  let mut lines: Vec<(usize, &str)> = Vec::new();
  let mut off = 0usize;
  for l in raw.split_inclusive('\n') {
    lines.push((off, l.trim_end_matches(&['\r', '\n'][..])));
    off += l.len();
  }

  let check_overlap = |map: &BTreeMap<(usize, usize), HashSet<String>>,
                       line: &str,
                       u1: (usize, usize),
                       u2: Option<(usize, usize)>|
   -> f64 {
    let n = norm_simple(line);
    let chars: Vec<char> = n.chars().collect();
    if chars.len() < 8 {
      return 0.0;
    }
    let mut hits = 0usize;
    let total = chars.len() - 4;
    let g1 = map.get(&u1);
    let g2 = u2.and_then(|k| map.get(&k));
    for w in chars.windows(5) {
      let gram: String = w.iter().collect();
      if g1.map(|s| s.contains(&gram)).unwrap_or(false)
        || g2.map(|s| s.contains(&gram)).unwrap_or(false)
      {
        hits += 1;
      }
    }
    hits as f64 / (total as f64)
  };

  let nrr_4gram_overlap = |line: &str| -> f64 {
    if nrr_grams.is_empty() {
      return 0.0;
    }
    let n = norm_simple(line);
    let chars: Vec<char> = n.chars().collect();
    if chars.len() < 6 {
      return 0.0;
    }
    let total = chars.len() - 3;
    let mut hits = 0usize;
    for w in chars.windows(4) {
      let g: String = w.iter().collect();
      if nrr_grams.contains(&g) {
        hits += 1;
      }
    }
    hits as f64 / (total as f64)
  };

  let mut anchor_idx = 0usize;
  let mut cur_unit: (usize, usize) = (1, 0);
  let mut active_layer: Option<(CkLayer, (usize, usize))> = None;
  let mut paused_layer: Option<(CkLayer, (usize, usize))> = None;

  let mut ar_buckets: BTreeMap<(usize, usize), Vec<(usize, &str)>> = BTreeMap::new();
  let mut l12_buckets: BTreeMap<(usize, usize), Vec<(usize, &str)>> = BTreeMap::new();
  let mut l24_buckets: BTreeMap<(usize, usize), Vec<(usize, &str)>> = BTreeMap::new();
  let mut l9_buckets: BTreeMap<(usize, usize), Vec<(usize, &str)>> = BTreeMap::new();
  let mut nrr_line_indices: Vec<usize> = Vec::new();

  let nrr_taniyan_start = if centum == 1 {
    Regex::new(r"श्रीमन्\s*मणवाळमामुऩिगळ्[^\n]*नूऱ्ऱन्दादि")
      .unwrap()
      .find(raw)
      .map(|m| m.start())
  } else {
    None
  };
  let scan_from = match nrr_taniyan_start {
    Some(ns) => start_off.min(ns),
    None => start_off,
  };

  for (line_idx, &(byte_pos, line)) in lines.iter().enumerate() {
    if byte_pos < scan_from {
      continue;
    }
    while anchor_idx < anchors.len() && byte_pos >= anchors[anchor_idx].0 {
      cur_unit = (anchors[anchor_idx].1, anchors[anchor_idx].2);
      active_layer = None;
      paused_layer = None;
      anchor_idx += 1;
    }
    if let Some((&d, _)) = pravesam_starts
      .iter()
      .find(|(&d, &ppos)| byte_pos >= ppos && cur_unit.0 < d)
    {
      cur_unit = (d, 0);
      active_layer = None;
      paused_layer = None;
    }

    let ls = line.trim();
    if ls.is_empty() {
      continue;
    }

    // Before first verse / inside Nūṟṟantādi taniyan or decad Nūṟṟantādi blocks
    if ratna_end_re.is_match(ls) {
      active_layer = None;
      paused_layer = None;
      continue;
    }
    if alvar_end_re.is_match(ls) {
      if matches!(active_layer, Some((CkLayer::Nrr, _))) {
        active_layer = None;
      }
      paused_layer = None;
      continue;
    }

    // Nūṟṟantādi header or verse line near Nūṟṟantādi?
    if byte_pos > 1500 && (nrr_hdr_re.is_match(ls) || (ls.contains("नूऱ्ऱन्दादि") && ls.chars().count() < 120)) {
      active_layer = Some((CkLayer::Nrr, cur_unit));
      paused_layer = None;
      nrr_line_indices.push(line_idx);
      continue;
    }
    if byte_pos >= scan_from && nrr_4gram_overlap(ls) >= 0.45 && !ls.contains("पऩ्ऩीरायिर") {
      nrr_line_indices.push(line_idx);
      active_layer = Some((CkLayer::Nrr, cur_unit));
      paused_layer = None;
      continue;
    }
    if matches!(active_layer, Some((CkLayer::Nrr, _))) {
      // Check if next section starts
      if ls.starts_with("श्री") && ls.chars().count() <= 10 {
        active_layer = None;
      }
    }
    if byte_pos < start_off {
      continue;
    }

    // Page header/footer pauses current layer
    if page_hdr_re.is_match(ls) || page_ftr_re.is_match(ls) {
      if let Some(al) = active_layer {
        if al.0 != CkLayer::Nrr {
          paused_layer = Some(al);
        }
      }
      active_layer = None;
      continue;
    }

    // Explicit layer transitions (order matters!)
    if ar_prefix_re.is_match(ls)
      || ar_hdr_re.is_match(ls)
      || (cur_unit.1 == 0 && !ls.contains("पत्तु") && ar_prav_re.is_match(ls))
    {
      active_layer = Some((CkLayer::Arumpadam, cur_unit));
      paused_layer = None;
      ar_buckets.entry(cur_unit).or_default().push((line_idx, line));
      continue;
    }
    if six_k_re.is_match(ls) {
      active_layer = Some((CkLayer::L6k, cur_unit));
      paused_layer = None;
      continue;
    }
    if nine_k_re.is_match(ls) {
      active_layer = Some((CkLayer::L9k, cur_unit));
      paused_layer = None;
      l9_buckets.entry(cur_unit).or_default().push((line_idx, line));
      continue;
    }
    if (cur_unit.1 == 0 && (twelve_k_prav_d1_re.is_match(ls) || twelve_k_prav_re.is_match(ls)))
      || (cur_unit.1 >= 1 && twelve_k_re.is_match(ls) && !ls.contains("पत्तु") && !ls.contains("परवे"))
    {
      active_layer = Some((CkLayer::L12k, cur_unit));
      paused_layer = None;
      l12_buckets.entry(cur_unit).or_default().push((line_idx, line));
      continue;
    }
    if (cur_unit.1 == 0 && tf_k_prav_d1_re.is_match(ls)) || tf_k_re.is_match(ls) {
      active_layer = Some((CkLayer::L24k, cur_unit));
      paused_layer = None;
      l24_buckets.entry(cur_unit).or_default().push((line_idx, line));
      continue;
    }
    if idu_re.is_match(ls) {
      active_layer = Some((CkLayer::L36k, cur_unit));
      paused_layer = None;
      continue;
    }

    // Active layer continuation
    if let Some((layer, owner)) = active_layer {
      match layer {
        CkLayer::Arumpadam => {
          let ov = check_overlap(&grams_9_24_36, ls, cur_unit, Some(owner));
          if ov > 0.55 && !ar_cue_re.is_match(ls) {
            active_layer = None;
            continue;
          }
          ar_buckets.entry(owner).or_default().push((line_idx, line));
        }
        CkLayer::L12k => {
          let ov = check_overlap(&grams_non_12k, ls, cur_unit, Some(owner));
          if ov > 0.55 || ar_cue_re.is_match(ls) {
            active_layer = None;
            continue;
          }
          l12_buckets.entry(owner).or_default().push((line_idx, line));
        }
        CkLayer::L24k => {
          let ov = check_overlap(&grams_non_24k, ls, cur_unit, Some(owner));
          if ov > 0.55 || ar_cue_re.is_match(ls) {
            active_layer = None;
            continue;
          }
          l24_buckets.entry(owner).or_default().push((line_idx, line));
        }
        CkLayer::L9k => {
          let ov = check_overlap(&grams_non_9k, ls, cur_unit, Some(owner));
          if ov > 0.55 || ar_cue_re.is_match(ls) {
            active_layer = None;
            continue;
          }
          l9_buckets.entry(owner).or_default().push((line_idx, line));
        }
        CkLayer::L6k | CkLayer::L36k | CkLayer::Nrr => {}
      }
      continue;
    }

    // Resume after page header/footer
    if let Some((layer, owner)) = paused_layer {
      match layer {
        CkLayer::Arumpadam => {
          let ov = check_overlap(&grams_9_24_36, ls, cur_unit, Some(owner));
          if ov < 0.25 && ar_cue_re.is_match(ls) {
            active_layer = Some((CkLayer::Arumpadam, owner));
            paused_layer = None;
            ar_buckets.entry(owner).or_default().push((line_idx, line));
          }
        }
        CkLayer::L12k => {
          // Only resume 12k if it is still within the same owner unit and not overlapping other layers
          if owner == cur_unit && ls.chars().count() >= 10 {
            let ov = check_overlap(&grams_non_12k, ls, cur_unit, Some(owner));
            if ov < 0.35 && !ar_cue_re.is_match(ls) {
              active_layer = Some((CkLayer::L12k, owner));
              paused_layer = None;
              l12_buckets.entry(owner).or_default().push((line_idx, line));
            }
          }
        }
        CkLayer::L24k => {
          if owner == cur_unit && ls.chars().count() >= 10 {
            let ov = check_overlap(&grams_non_24k, ls, cur_unit, Some(owner));
            if ov < 0.35 && !ar_cue_re.is_match(ls) {
              active_layer = Some((CkLayer::L24k, owner));
              paused_layer = None;
              l24_buckets.entry(owner).or_default().push((line_idx, line));
            }
          }
        }
        CkLayer::L9k => {
          if owner == cur_unit && ls.chars().count() >= 10 {
            let ov = check_overlap(&grams_non_9k, ls, cur_unit, Some(owner));
            if ov < 0.35 && !ar_cue_re.is_match(ls) {
              active_layer = Some((CkLayer::L9k, owner));
              paused_layer = None;
              l9_buckets.entry(owner).or_default().push((line_idx, line));
            }
          }
        }
        _ => {}
      }
    }
  }

  let finalize = |buckets: BTreeMap<(usize, usize), Vec<(usize, &str)>>| -> BTreeMap<(usize, usize), CkUnit> {
    let mut out = BTreeMap::new();
    for (k, items) in buckets {
      let just_lines: Vec<&str> = items.iter().map(|(_, s)| *s).collect();
      let cleaned = clean_ck25_comm_lines(&just_lines);
      if !cleaned.is_empty() {
        let line_indices = items.into_iter().map(|(idx, _)| idx).collect();
        out.insert(
          k,
          CkUnit {
            text: cleaned,
            line_indices,
          },
        );
      }
    }
    out
  };

  Ok(CkVolumeExtracted {
    arumpadam: finalize(ar_buckets),
    c12k: finalize(l12_buckets),
    c24k: finalize(l24_buckets),
    c9k: finalize(l9_buckets),
    nrr_line_indices,
  })
}

#[derive(Clone, Debug, Default)]
pub struct CentumStats {
  pub centum: usize,
  pub total_targets: usize,
  pub inserted_9k: usize,
  pub inserted_9k_sa: usize,
  pub inserted_12k: usize,
  pub inserted_18k: usize,
  pub inserted_24k: usize,
  pub inserted_36k: usize,
  pub inserted_arumpadam: usize,
  pub inserted_nrr: usize,
  pub ar_extracted: usize,
  pub c12k_extracted: usize,
}

#[derive(Clone, Debug, Default)]
pub struct InterleaveStats {
  pub files_modified: usize,
  pub inserted_9k: usize,
  pub inserted_9k_sa: usize,
  pub inserted_12k: usize,
  pub inserted_18k: usize,
  pub inserted_24k: usize,
  pub inserted_36k: usize,
  pub inserted_arumpadam: usize,
  pub inserted_nrr: usize,
  pub fallback_9k_from_ck: usize,
  pub fallback_24k_from_ck: usize,
  pub pruned_pba_files: usize,
  pub pruned_pba_bytes: usize,
  pub pruned_ck_files: usize,
  pub pruned_ck_lines: usize,
  pub missing_units: Vec<String>,
  pub per_centum: Vec<CentumStats>,
}

fn check_details_balance(text: &str) -> bool {
  static OPEN_RE: OnceLock<Regex> = OnceLock::new();
  static CLOSE_RE: OnceLock<Regex> = OnceLock::new();
  let open_re = OPEN_RE.get_or_init(|| Regex::new(r"<details(?:\s+open)?>").unwrap());
  let close_re = CLOSE_RE.get_or_init(|| Regex::new(r"</details>").unwrap());
  open_re.find_iter(text).count() == close_re.find_iter(text).count()
}

fn find_matching_details_end(text: &str, open_tag_start: usize) -> Option<usize> {
  static TAG_RE: OnceLock<Regex> = OnceLock::new();
  let tag_re = TAG_RE.get_or_init(|| Regex::new(r"<details(?:\s+open)?>|</details>").unwrap());
  let mut depth = 0usize;
  for m in tag_re.find_iter(&text[open_tag_start..]) {
    if m.as_str().starts_with("<details") {
      depth += 1;
    } else {
      depth = depth.saturating_sub(1);
      if depth == 0 {
        return Some(open_tag_start + m.end());
      }
    }
  }
  None
}

pub fn prune_byte_spans(text: &str, spans: &[(usize, usize)]) -> String {
  if spans.is_empty() {
    return text.to_string();
  }
  let mut sorted: Vec<(usize, usize)> = spans
    .iter()
    .copied()
    .filter(|&(s, e)| s < e && e <= text.len())
    .collect();
  if sorted.is_empty() {
    return text.to_string();
  }
  sorted.sort_by_key(|&(s, e)| (s, e));
  let mut merged: Vec<(usize, usize)> = Vec::with_capacity(sorted.len());
  for (s, e) in sorted {
    if let Some(last) = merged.last_mut() {
      if s <= last.1 {
        last.1 = last.1.max(e);
        continue;
      }
    }
    merged.push((s, e));
  }
  let mut out = String::with_capacity(text.len());
  let mut cur = 0usize;
  for (s, e) in merged {
    let mut sb = s.max(cur).min(text.len());
    while sb > cur && !text.is_char_boundary(sb) {
      sb -= 1;
    }
    let mut eb = e.min(text.len());
    while eb < text.len() && !text.is_char_boundary(eb) {
      eb += 1;
    }
    if sb > cur {
      out.push_str(&text[cur..sb]);
    }
    cur = eb;
  }
  if cur < text.len() {
    out.push_str(&text[cur..]);
  }
  static BLANK_RE: OnceLock<Regex> = OnceLock::new();
  let blank_re = BLANK_RE.get_or_init(|| Regex::new(r"\n{3,}").unwrap());
  blank_re.replace_all(&out, "\n\n").to_string()
}

pub fn prune_line_indices(text: &str, remove_indices: &HashSet<usize>) -> String {
  if remove_indices.is_empty() {
    return text.to_string();
  }
  let mut out = String::with_capacity(text.len());
  for (idx, line) in text.split_inclusive('\n').enumerate() {
    if !remove_indices.contains(&idx) {
      out.push_str(line);
    }
  }
  static BLANK_RE: OnceLock<Regex> = OnceLock::new();
  let blank_re = BLANK_RE.get_or_init(|| Regex::new(r"\n{3,}").unwrap());
  blank_re.replace_all(&out, "\n\n").to_string()
}

pub fn extract_parakala_selective_volume(
  centum: usize,
  dir: &Path,
) -> Result<BTreeMap<(usize, usize), String>> {
  let mut out = BTreeMap::new();
  if !dir.is_dir() {
    return Ok(out);
  }
  let prefix = format!("{centum:02}_paththu_");
  let mut candidates: Vec<PathBuf> = fs::read_dir(dir)?
    .filter_map(|e| e.ok().map(|x| x.path()))
    .filter(|p| {
      p.is_file()
        && p.file_name()
          .and_then(|s| s.to_str())
          .map(|n| n.starts_with(&prefix) && n.ends_with(".md"))
          .unwrap_or(false)
    })
    .collect();
  candidates.sort();
  let Some(vol_path) = candidates.into_iter().next() else {
    return Ok(out);
  };

  let raw = fs::read_to_string(&vol_path)?;
  let body = if let Some(rest) = raw.strip_prefix("+++\n") {
    if let Some(end_idx) = rest.find("\n+++\n") {
      &rest[end_idx + 5..]
    } else {
      raw.as_str()
    }
  } else {
    raw.as_str()
  };

  static ANCHOR_RE: OnceLock<Regex> = OnceLock::new();
  let anchor_re = ANCHOR_RE
    .get_or_init(|| Regex::new(r"^\*\*\d+\s+\((\d+)\.(\d+)\.(\d+)\)\.\*\*").unwrap());

  let mut cur_key: Option<(usize, usize)> = None;
  let mut cur_lines: Vec<&str> = Vec::new();
  let mut in_todo = false;

  let flush = |cur_key: &mut Option<(usize, usize)>,
               cur_lines: &mut Vec<&str>,
               out: &mut BTreeMap<(usize, usize), String>| {
    if let Some(key) = cur_key.take() {
      let text = cur_lines.join("\n").trim().to_string();
      if !text.is_empty() {
        out
          .entry(key)
          .and_modify(|prev: &mut String| {
            if !prev.is_empty() {
              prev.push_str("\n\n");
            }
            prev.push_str(&text);
          })
          .or_insert(text);
      }
    }
    cur_lines.clear();
  };

  for line in body.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with("<details><summary>TODO: Pending</summary>") {
      in_todo = true;
      continue;
    }
    if in_todo {
      if trimmed == "</details>" {
        in_todo = false;
      }
      continue;
    }
    if trimmed.starts_with("> **Source**:") {
      continue;
    }
    if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
      flush(&mut cur_key, &mut cur_lines, &mut out);
      continue;
    }
    if let Some(caps) = anchor_re.captures(trimmed) {
      flush(&mut cur_key, &mut cur_lines, &mut out);
      let c: usize = caps[1].parse().unwrap_or(0);
      let d: usize = caps[2].parse().unwrap_or(0);
      let p: usize = caps[3].parse().unwrap_or(0);
      if c == centum && d > 0 && p > 0 {
        cur_key = Some((d, p));
      }
      continue;
    }
    if cur_key.is_some() {
      cur_lines.push(line);
    }
  }
  flush(&mut cur_key, &mut cur_lines, &mut out);

  Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn interleave_centums(
  sarva_dir: &Path,
  pba75_dir: &Path,
  ck25_dir: &Path,
  nrr_path: Option<&Path>,
  rangaramanuja_dir: Option<&Path>,
  parakala18k_dir: Option<&Path>,
  centums: &[usize],
  want_9k: bool,
  want_9k_sa: bool,
  want_12k: bool,
  want_18k: bool,
  want_24k: bool,
  want_36k: bool,
  want_arumpadam: bool,
  want_nrr: bool,
  prune_sources: bool,
  dry_run: bool,
) -> Result<InterleaveStats> {
  let mut stats = InterleaveStats::default();

  let nrr_verses = if want_nrr {
    if let Some(np) = nrr_path {
      if np.exists() {
        extract_clean_nrr_verses(np)?
      } else {
        BTreeMap::new()
      }
    } else {
      BTreeMap::new()
    }
  } else {
    BTreeMap::new()
  };

  for &c in centums {
    let c_dir = sarva_dir.join(format!("{c:02}"));
    if !c_dir.is_dir() {
      continue;
    }
    let mut verses: Vec<VerseTarget> = Vec::new();
    let mut decad_index_files: BTreeMap<usize, PathBuf> = BTreeMap::new();

    for d in 1..=10 {
      let d_dir = c_dir.join(format!("{d:02}"));
      if !d_dir.is_dir() {
        continue;
      }
      let idx_file = d_dir.join("_index.md");
      if idx_file.exists() {
        decad_index_files.insert(d, idx_file);
      }
      let mut vfiles: Vec<PathBuf> = fs::read_dir(&d_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
          p.extension().and_then(|s| s.to_str()) == Some("md")
            && p.file_name().and_then(|s| s.to_str()) != Some("_index.md")
        })
        .collect();
      vfiles.sort();
      for vf in vfiles {
        let fname = vf.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let pnum: usize = fname
          .get(0..2)
          .and_then(|s| s.parse().ok())
          .ok_or_else(|| DocError::Message(format!("Bad verse filename: {}", vf.display())))?;
        let content = fs::read_to_string(&vf)?;
        let mula = extract_mula_text(&content);
        verses.push(VerseTarget {
          decad: d,
          pasuram: pnum,
          file_path: vf,
          norm_mula: norm_simple(&mula),
        });
      }
    }

    let pba_path = pba75_dir.join(format!("{c:02}_bhAgam_{c:02}.md"));
    let pba_units = if pba_path.exists() {
      extract_pba75_volume(c, &pba_path, &verses)?
    } else {
      BTreeMap::new()
    };

    // Process all 10 decad _index.md + 110/112 pāśuram .md files
    let mut targets: Vec<(usize, usize, PathBuf, bool)> = Vec::new();
    for (&d, idx_path) in &decad_index_files {
      targets.push((d, 0, idx_path.clone(), true));
    }
    for v in &verses {
      targets.push((v.decad, v.pasuram, v.file_path.clone(), false));
    }

    // Build known_layers from sarva files + pba_units for CK25 multi-box overlap disambiguation
    let mut known_layers: BTreeMap<(usize, usize), (String, String, String, String, String)> =
      BTreeMap::new();
    for &(d, p, ref fpath, _) in &targets {
      let content = fs::read_to_string(fpath)?;
      let s6 = extract_details_body_by_prefix(&content, "तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि");
      let mut s9 = extract_details_body_by_prefix(&content, "नञ्जीयर् - ");
      let s12 = extract_details_body_by_prefix(&content, "वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि");
      let mut s24 = extract_details_body_by_prefix(&content, "पॆरियवाच्चाऩ्पिळ्ळै - इरुबत्तुनालायिरप्पडि");
      let mut s36 = extract_details_body_by_prefix(&content, "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम्");
      let sar = extract_details_body_by_prefix(&content, "सीयर् - अरुम्बदवुरै");
      if let Some(pu) = pba_units.get(&(d, p)) {
        if s9.is_empty() && !pu.c9k.is_empty() {
          s9 = pu.c9k.clone();
        }
        if s24.is_empty() && !pu.c24k.is_empty() {
          s24 = pu.c24k.clone();
        }
        if s36.is_empty() && !pu.c36k.is_empty() {
          s36 = pu.c36k.clone();
        }
      }
      known_layers.insert((d, p), (s6, s9, s12, s24, format!("{s36}\n{sar}")));
    }

    let ck_path = ck25_dir.join(format!("{c:02}_paththu_{c:02}.md"));
    let ck_ext = if (want_arumpadam || want_12k || want_9k || want_24k || want_nrr) && ck_path.exists() {
      extract_ck25_volume(c, &ck_path, &verses, &known_layers, &nrr_verses)?
    } else {
      CkVolumeExtracted::default()
    };

    let ranga_9k_sa = if want_9k_sa {
      if let Some(rd) = rangaramanuja_dir {
        extract_parakala_selective_volume(c, rd)?
      } else {
        BTreeMap::new()
      }
    } else {
      BTreeMap::new()
    };

    let para_18k = if want_18k {
      if let Some(pd) = parakala18k_dir {
        extract_parakala_selective_volume(c, pd)?
      } else {
        BTreeMap::new()
      }
    } else {
      BTreeMap::new()
    };

    let mut cstats = CentumStats {
      centum: c,
      total_targets: targets.len(),
      ar_extracted: ck_ext.arumpadam.len(),
      c12k_extracted: ck_ext.c12k.len(),
      ..Default::default()
    };
    let mut pba_prune_spans: Vec<(usize, usize)> = Vec::new();
    let mut ck_prune_lines: HashSet<usize> = HashSet::new();
    let mut decads_with_nrr = 0usize;

    for (d, p, fpath, is_idx) in targets {
      let orig = fs::read_to_string(&fpath)?;
      let mut cur = orig.clone();
      let unit = pba_units.get(&(d, p));

      // 0. Insert Tiruvāymoḻi Nūṟṟantādi into decad _index.md if missing
      let mut now_has_nrr = cur.contains("तिरुवाय्मॊऴि नूऱ्ऱन्दादि");
      if want_nrr && is_idx && !now_has_nrr {
        if let Some(nrr_txt) = nrr_verses.get(&(c, d)) {
          if !nrr_txt.is_empty() {
            let block = format!(
              "<details><summary>मणवाळमामुऩिगळ् - तिरुवाय्मॊऴि नूऱ्ऱन्दादि</summary>\n\n{nrr_txt}\n</details>\n\n"
            );
            if let Some(new_s) = insert_nrr_in_decad_index(&cur, &block) {
              cur = new_s;
              now_has_nrr = true;
              stats.inserted_nrr += 1;
              cstats.inserted_nrr += 1;
            }
          }
        }
      }
      if is_idx && now_has_nrr {
        decads_with_nrr += 1;
      }

      // 1. Insert 9k if missing (PBA 1975 primary, CK 1925 fallback)
      let mut now_has_9k = cur.contains("९०००")
        || cur.contains("ऒम्बदिनायिरप्पडि")
        || cur.contains("ऒऩ्बदिनायिरप्पडि");
      let mut inserted_9k_ck = false;
      if want_9k && !now_has_9k {
        let pba_9k = unit.map(|u| u.c9k.as_str()).unwrap_or("");
        let ck_9k = ck_ext.c9k.get(&(d, p)).map(|u| u.text.as_str()).unwrap_or("");
        let (chosen, from_ck) = if !pba_9k.is_empty() {
          (pba_9k, false)
        } else if !ck_9k.is_empty() {
          (ck_9k, true)
        } else {
          ("", false)
        };
        if !chosen.is_empty() {
          let title = if is_idx {
            "नञ्जीयर् - ऒम्बदिनायिरप्पडि (९०००, प्रवेशम्) (यान्त्रिक-पाठः)"
          } else {
            "नञ्जीयर् - ऒम्बदिनायिरप्पडि (९०००) (यान्त्रिक-पाठः)"
          };
          let block = format!("<details><summary>{title}</summary>\n\n{chosen}\n</details>\n\n");
          if let Some(new_s) = insert_after_6k_or_sangati(&cur, &block, is_idx) {
            cur = new_s;
            now_has_9k = true;
            inserted_9k_ck = from_ck;
            stats.inserted_9k += 1;
            cstats.inserted_9k += 1;
            if from_ck {
              stats.fallback_9k_from_ck += 1;
            }
          }
        } else {
          stats.missing_units.push(format!("{c:02}.{d:02}.{p:02} 9k"));
        }
      }

      // 1a. Insert 9k Sanskrit (Raṅgarāmānuja Muni) if missing
      let now_has_9k_sa = cur.contains("रङ्गरामानुजमुनिः - ऒम्बदिनायिरप्पडि");
      if want_9k_sa && !now_has_9k_sa {
        if let Some(txt) = ranga_9k_sa.get(&(d, p)) {
          if !txt.is_empty() {
            let block = format!(
              "<details><summary>रङ्गरामानुजमुनिः - ऒम्बदिनायिरप्पडि (९०००, संस्कृतम्)</summary>\n\n{txt}\n</details>\n\n"
            );
            if let Some(new_s) = insert_9k_sa(&cur, &block, is_idx) {
              cur = new_s;
              stats.inserted_9k_sa += 1;
              cstats.inserted_9k_sa += 1;
            }
          }
        }
      }

      // 1b. Insert 12k if missing (from CK 1925)
      let mut now_has_12k = cur.contains("<details><summary>वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि");
      if want_12k && !now_has_12k {
        if let Some(u12) = ck_ext.c12k.get(&(d, p)) {
          if !u12.text.is_empty() {
            let title = if is_idx {
              "वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (प्रवेशम्) (यान्त्रिक-पाठः)"
            } else {
              "वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (१२०००) (यान्त्रिक-पाठः)"
            };
            let block = format!("<details><summary>{title}</summary>\n\n{}\n</details>\n\n", u12.text);
            if let Some(new_s) = insert_12k(&cur, &block, is_idx) {
              cur = new_s;
              now_has_12k = true;
              stats.inserted_12k += 1;
              cstats.inserted_12k += 1;
            }
          } else {
            stats.missing_units.push(format!("{c:02}.{d:02}.{p:02} 12k"));
          }
        } else {
          stats.missing_units.push(format!("{c:02}.{d:02}.{p:02} 12k(no_unit)"));
        }
      }

      // 1c. Insert 18k (Periya Parakāla Svāmī Padineṇṇāyirappaḍi) if missing
      let now_has_18k = cur.contains("पॆरियपरकालस्वामी - पदिनेण्णायिरप्पडि");
      if want_18k && !now_has_18k {
        if let Some(txt) = para_18k.get(&(d, p)) {
          if !txt.is_empty() {
            let block = format!(
              "<details><summary>पॆरियपरकालस्वामी - पदिनेण्णायिरप्पडि (१८०००)</summary>\n\n{txt}\n</details>\n\n"
            );
            if let Some(new_s) = insert_18k(&cur, &block, is_idx) {
              cur = new_s;
              stats.inserted_18k += 1;
              cstats.inserted_18k += 1;
            }
          }
        }
      }

      // 2. Insert 24k if missing (PBA 1975 primary, CK 1925 fallback)
      let mut now_has_24k = cur.contains("२४०००") || cur.contains("इरुबत्तुनालायिरप्पडि");
      let mut inserted_24k_ck = false;
      if want_24k && !now_has_24k {
        let pba_24k = unit.map(|u| u.c24k.as_str()).unwrap_or("");
        let ck_24k = ck_ext.c24k.get(&(d, p)).map(|u| u.text.as_str()).unwrap_or("");
        let (chosen, from_ck) = if !pba_24k.is_empty() {
          (pba_24k, false)
        } else if !ck_24k.is_empty() {
          (ck_24k, true)
        } else {
          ("", false)
        };
        if !chosen.is_empty() {
          let title = if is_idx {
            "पॆरियवाच्चाऩ्पिळ्ळै - इरुबत्तुनालायिरप्पडि (२४०००, प्रवेशम्) (यान्त्रिक-पाठः)"
          } else {
            "पॆरियवाच्चाऩ्पिळ्ळै - इरुबत्तुनालायिरप्पडि (२४०००) (यान्त्रिक-पाठः)"
          };
          let block = format!("<details><summary>{title}</summary>\n\n{chosen}\n</details>\n\n");
          if let Some(new_s) = insert_before_36k_or_after_12k(&cur, &block) {
            cur = new_s;
            now_has_24k = true;
            inserted_24k_ck = from_ck;
            stats.inserted_24k += 1;
            cstats.inserted_24k += 1;
            if from_ck {
              stats.fallback_24k_from_ck += 1;
            }
          }
        } else {
          stats.missing_units.push(format!("{c:02}.{d:02}.{p:02} 24k"));
        }
      }

      // 3. Insert 36k Manipravāḷam if missing
      let mut now_has_36k = cur.contains("नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम्");
      if want_36k && !now_has_36k {
        if let Some(u) = unit {
          if !u.c36k.is_empty() {
            let title = if is_idx {
              "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम् (प्रवेशम्) (यान्त्रिक-पाठः)"
            } else {
              "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम् (यान्त्रिक-पाठः)"
            };
            let block = format!("<details><summary>{title}</summary>\n\n{}\n</details>\n", u.c36k);
            if let Some(new_s) = insert_inside_idu_wrapper(&cur, &block, is_idx, true) {
              cur = new_s;
              now_has_36k = true;
              stats.inserted_36k += 1;
              cstats.inserted_36k += 1;
            }
          } else {
            stats.missing_units.push(format!("{c:02}.{d:02}.{p:02} 36k"));
          }
        }
      }

      // 4. Insert Sīyar Arumpadavurai inside Īḍu wrapper (after मूलम् if present)
      let mut now_has_ar = cur.contains("सीयर् - अरुम्बदवुरै");
      if want_arumpadam && !now_has_ar {
        if let Some(ar_unit) = ck_ext.arumpadam.get(&(d, p)) {
          if !ar_unit.text.is_empty() {
            let title = if is_idx {
              "सीयर् - अरुम्बदवुरै (प्रवेशम्) (यान्त्रिक-पाठः)"
            } else {
              "सीयर् - अरुम्बदवुरै (यान्त्रिक-पाठः)"
            };
            let block = format!("<details><summary>{title}</summary>\n\n{}\n</details>\n", ar_unit.text);
            if let Some(new_s) = insert_arumpadam_inside_idu(&cur, &block, is_idx) {
              cur = new_s;
              now_has_ar = true;
              stats.inserted_arumpadam += 1;
              cstats.inserted_arumpadam += 1;
            }
          }
        }
      }

      // Record interleaved spans/lines to prune from source dumps
      if prune_sources {
        if let Some(u) = unit {
          let all_present = (!u.c9k.is_empty() || !u.c24k.is_empty() || !u.c36k.is_empty())
            && (u.c9k.is_empty() || now_has_9k)
            && (u.c24k.is_empty() || now_has_24k)
            && (u.c36k.is_empty() || now_has_36k);
          if all_present && u.chunk_span.1 > u.chunk_span.0 {
            pba_prune_spans.push(u.chunk_span);
          } else {
            if now_has_9k {
              if let Some(sp) = u.span_9k {
                pba_prune_spans.push(sp);
              }
            }
            if now_has_24k {
              if let Some(sp) = u.span_24k {
                pba_prune_spans.push(sp);
              }
            }
            if now_has_36k {
              if let Some(sp) = u.span_36k {
                pba_prune_spans.push(sp);
              }
            }
          }
        }
        if now_has_ar {
          if let Some(ar_unit) = ck_ext.arumpadam.get(&(d, p)) {
            for &li in &ar_unit.line_indices {
              ck_prune_lines.insert(li);
            }
          }
        }
        if now_has_12k && want_12k {
          if let Some(u12) = ck_ext.c12k.get(&(d, p)) {
            for &li in &u12.line_indices {
              ck_prune_lines.insert(li);
            }
          }
        }
        if inserted_9k_ck {
          if let Some(u9) = ck_ext.c9k.get(&(d, p)) {
            for &li in &u9.line_indices {
              ck_prune_lines.insert(li);
            }
          }
        }
        if inserted_24k_ck {
          if let Some(u24) = ck_ext.c24k.get(&(d, p)) {
            for &li in &u24.line_indices {
              ck_prune_lines.insert(li);
            }
          }
        }
      }

      if cur != orig {
        if !check_details_balance(&cur) {
          return Err(DocError::Message(format!(
            "Unbalanced <details> after edit in {}",
            fpath.display()
          )));
        }
        if !dry_run {
          fs::write(&fpath, &cur)?;
        }
        stats.files_modified += 1;
      }
    }

    if prune_sources {
      if want_nrr && decads_with_nrr >= 10 {
        if pba_path.exists() {
          let pba_orig = fs::read_to_string(&pba_path)?;
          if let Some(sp) = find_pba_nrr_span(&pba_orig) {
            pba_prune_spans.push(sp);
          }
        }
        for &li in &ck_ext.nrr_line_indices {
          ck_prune_lines.insert(li);
        }
      }

      if !pba_prune_spans.is_empty() && pba_path.exists() {
        let pba_orig = fs::read_to_string(&pba_path)?;
        let pba_pruned = prune_byte_spans(&pba_orig, &pba_prune_spans);
        if pba_pruned != pba_orig {
          if !check_details_balance(&pba_pruned) {
            return Err(DocError::Message(format!(
              "Unbalanced <details> after pruning {}",
              pba_path.display()
            )));
          }
          stats.pruned_pba_bytes += pba_orig.len().saturating_sub(pba_pruned.len());
          stats.pruned_pba_files += 1;
          if !dry_run {
            fs::write(&pba_path, &pba_pruned)?;
          }
        }
      }
      if !ck_prune_lines.is_empty() && ck_path.exists() {
        let ck_orig = fs::read_to_string(&ck_path)?;
        let ck_pruned = prune_line_indices(&ck_orig, &ck_prune_lines);
        if ck_pruned != ck_orig {
          if !check_details_balance(&ck_pruned) {
            return Err(DocError::Message(format!(
              "Unbalanced <details> after pruning {}",
              ck_path.display()
            )));
          }
          stats.pruned_ck_lines += ck_prune_lines.len();
          stats.pruned_ck_files += 1;
          if !dry_run {
            fs::write(&ck_path, &ck_pruned)?;
          }
        }
      }
    }

    stats.per_centum.push(cstats);

    // Update centum _index.md TODO: Pending block
    let c_idx = c_dir.join("_index.md");
    if c_idx.exists() && !dry_run {
      update_centum_todo_block(&c_idx, c, want_9k, want_12k, want_24k, want_arumpadam, want_nrr)?;
    }
  }

  Ok(stats)
}

fn insert_nrr_in_decad_index(doc: &str, block: &str) -> Option<String> {
  if let Some(pos) = doc.find("<details><summary>वादिकेसरि-जीयर् - द्रमिडोपनिषत्-सङ्गतिः</summary>") {
    if let Some(end) = find_matching_details_end(doc, pos) {
      let mut out = String::with_capacity(doc.len() + block.len() + 2);
      out.push_str(&doc[..end]);
      out.push_str("\n\n");
      out.push_str(block.trim_end());
      out.push('\n');
      out.push_str(&doc[end..]);
      return Some(out);
    }
  }
  for anchor in [
    "<details><summary>तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि",
    "<details><summary>नञ्जीयर् - ",
    "<details><summary>वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि",
    "<details><summary>पॆरियवाच्चाऩ्पिळ्ळै - इरुबत्तुनालायिरप्पडि",
    "<details><summary>नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु",
  ] {
    if let Some(pos) = doc.find(anchor) {
      let mut out = String::with_capacity(doc.len() + block.len() + 2);
      out.push_str(&doc[..pos]);
      out.push_str(block);
      out.push_str(&doc[pos..]);
      return Some(out);
    }
  }
  None
}

fn insert_9k_sa(doc: &str, block: &str, is_idx: bool) -> Option<String> {
  if let Some(pos) = doc.find("<details><summary>नञ्जीयर् - ") {
    if let Some(end) = find_matching_details_end(doc, pos) {
      let mut out = String::with_capacity(doc.len() + block.len() + 2);
      out.push_str(&doc[..end]);
      out.push_str("\n\n");
      out.push_str(block.trim_end());
      out.push('\n');
      out.push_str(&doc[end..]);
      return Some(out);
    }
  }
  insert_after_6k_or_sangati(doc, block, is_idx)
}

fn insert_12k(doc: &str, block: &str, is_idx: bool) -> Option<String> {
  // Prefer right after 9k-Skt or 9k block
  for anchor in [
    "<details><summary>रङ्गरामानुजमुनिः - ऒम्बदिनायिरप्पडि",
    "<details><summary>नञ्जीयर् - ",
  ] {
    if let Some(pos) = doc.find(anchor) {
      if let Some(end) = find_matching_details_end(doc, pos) {
        let mut out = String::with_capacity(doc.len() + block.len() + 2);
        out.push_str(&doc[..end]);
        out.push_str("\n\n");
        out.push_str(block.trim_end());
        out.push('\n');
        out.push_str(&doc[end..]);
        return Some(out);
      }
    }
  }
  insert_after_6k_or_sangati(doc, block, is_idx)
}

fn insert_18k(doc: &str, block: &str, is_idx: bool) -> Option<String> {
  if let Some(pos) = doc.find("<details><summary>वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि") {
    if let Some(end) = find_matching_details_end(doc, pos) {
      let mut out = String::with_capacity(doc.len() + block.len() + 2);
      out.push_str(&doc[..end]);
      out.push_str("\n\n");
      out.push_str(block.trim_end());
      out.push('\n');
      out.push_str(&doc[end..]);
      return Some(out);
    }
  }
  insert_12k(doc, block, is_idx)
}

fn insert_after_6k_or_sangati(doc: &str, block: &str, is_idx: bool) -> Option<String> {
  // Prefer right after 6k block if present
  let six_k_pat = if is_idx {
    "<details><summary>तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (प्रवेशम्)</summary>"
  } else {
    "<details><summary>तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (६०००)</summary>"
  };
  if let Some(pos) = doc.find(six_k_pat) {
    if let Some(end) = find_matching_details_end(doc, pos) {
      let mut out = String::with_capacity(doc.len() + block.len() + 2);
      out.push_str(&doc[..end]);
      out.push_str("\n\n");
      out.push_str(block.trim_end());
      out.push('\n');
      out.push_str(&doc[end..]);
      return Some(out);
    }
  }
  // Fallback in _index.md: right after वादिकेसरि-जीयर् - द्रमिडोपनिषत्-सङ्गतिः, or before ईडु
  if let Some(pos) = doc.find("<details><summary>वादिकेसरि-जीयर् - द्रमिडोपनिषत्-सङ्गतिः</summary>") {
    if let Some(end) = find_matching_details_end(doc, pos) {
      let mut out = String::with_capacity(doc.len() + block.len() + 2);
      out.push_str(&doc[..end]);
      out.push_str("\n\n");
      out.push_str(block.trim_end());
      out.push('\n');
      out.push_str(&doc[end..]);
      return Some(out);
    }
  }
  insert_before_36k_or_after_12k(doc, block)
}

fn insert_before_36k_or_after_12k(doc: &str, block: &str) -> Option<String> {
  if let Some(pos) = doc.find("<details><summary>नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु") {
    let mut out = String::with_capacity(doc.len() + block.len() + 2);
    out.push_str(&doc[..pos]);
    out.push_str(block);
    out.push_str(&doc[pos..]);
    return Some(out);
  }
  for anchor in [
    "<details><summary>पॆरियपरकालस्वामी - पदिनेण्णायिरप्पडि",
    "<details><summary>वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि",
  ] {
    if let Some(pos) = doc.find(anchor) {
      if let Some(end) = find_matching_details_end(doc, pos) {
        let mut out = String::with_capacity(doc.len() + block.len() + 2);
        out.push_str(&doc[..end]);
        out.push_str("\n\n");
        out.push_str(block.trim_end());
        out.push('\n');
        out.push_str(&doc[end..]);
        return Some(out);
      }
    }
  }
  None
}

fn insert_inside_idu_wrapper(
  doc: &str,
  inner_block: &str,
  is_idx: bool,
  create_wrapper_if_missing: bool,
) -> Option<String> {
  let hdr_re = Regex::new(r"<details><summary>नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु \([^)]*\)</summary>\s*\n").unwrap();
  if let Some(m) = hdr_re.find(doc) {
    let mut out = String::with_capacity(doc.len() + inner_block.len() + 4);
    out.push_str(&doc[..m.end()]);
    out.push('\n');
    out.push_str(inner_block);
    out.push_str(&doc[m.end()..]);
    return Some(out);
  }
  if !create_wrapper_if_missing {
    return None;
  }
  let wrapper_title = if is_idx {
    "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००, प्रवेशम्)"
  } else {
    "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००)"
  };
  let wrapped = format!("<details><summary>{wrapper_title}</summary>\n\n{inner_block}</details>\n\n");
  let anchor = if is_idx {
    "<details><summary>Satyamurthi Ayyangar - Intro (en)</summary>"
  } else {
    "<details><summary>कुम्भकोणाण्डवऩ्</summary>"
  };
  if let Some(pos) = doc.find(anchor) {
    let mut out = String::with_capacity(doc.len() + wrapped.len());
    out.push_str(&doc[..pos]);
    out.push_str(&wrapped);
    out.push_str(&doc[pos..]);
    return Some(out);
  }
  None
}

fn insert_arumpadam_inside_idu(doc: &str, ar_block: &str, is_idx: bool) -> Option<String> {
  // Prefer placing right after नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम् block inside Īḍu wrapper
  if let Some(mp_pos) = doc.find("<details><summary>नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम्") {
    if let Some(end) = find_matching_details_end(doc, mp_pos) {
      let mut out = String::with_capacity(doc.len() + ar_block.len() + 4);
      out.push_str(&doc[..end]);
      out.push_str("\n\n");
      out.push_str(ar_block.trim_end());
      out.push('\n');
      out.push_str(&doc[end..]);
      return Some(out);
    }
  }
  // Otherwise insert as first child inside Īḍu wrapper (e.g. 01/01/_index.md, 02/01/_index.md)
  insert_inside_idu_wrapper(doc, ar_block, is_idx, false)
}

fn update_centum_todo_block(
  idx_path: &Path,
  centum: usize,
  want_9k: bool,
  want_12k: bool,
  want_24k: bool,
  want_arumpadam: bool,
  want_nrr: bool,
) -> Result<()> {
  let orig = fs::read_to_string(idx_path)?;
  let mut added = Vec::new();
  if want_9k {
    added.push("`नञ्जीयर् - ऒम्बदिनायिरप्पडि (९०००)` (from `aNNangarAchAryaH_1975` / `che-kRShNamAchAryaH_1925`)");
  }
  if want_12k {
    added.push("`वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (१२०००)` (from `che-kRShNamAchAryaH_1925`)");
  }
  if want_24k {
    added.push("`पॆरियवाच्चाऩ्पिळ्ळै - इरुबत्तुनालायिरप्पडि (२४०००)` (from `aNNangarAchAryaH_1975` / `che-kRShNamAchAryaH_1925`)");
  }
  if want_arumpadam {
    added.push("`सीयर् - अरुम्बदवुरै` (from `che-kRShNamAchAryaH_1925`)");
  }
  if want_nrr {
    added.push("`मणवाळमामुऩिगळ् - तिरुवाय्मॊऴि नूऱ्ऱन्दादि` (from `tiruvAy-moLHi-nURRaNDAdi/sarva-prastutiH.md`)");
  }
  if added.is_empty() {
    return Ok(());
  }
  let todo_block = format!(
    "<details><summary>TODO: Pending</summary>\n\n\
     Paid-LLM proofreading pending (do not treat `(यान्त्रिक-पाठः)` commentary blocks as fully proofread).\n\n\
     - Sources: `bhagavad-viShayam/aNNangarAchAryaH_1975/{centum:02}_bhAgam_{centum:02}.md` (`drive 20261229`) and `bhagavad-viShayam/che-kRShNamAchAryaH_1925/{centum:02}_paththu_{centum:02}.md` (`drive 20261228`).\n\
     - Done: Deterministic extraction and insertion of {}.\n\
     - Pending (paid/human): Paid proofreading of OCR Maṇipravāḷam commentary blocks (`(यान्त्रिक-पाठः)`).\n\n\
     Remove this block only when the pending pass is completed.\n\
     </details>\n",
    added.join(", ")
  );
  static EXISTING_TODO_RE: OnceLock<Regex> = OnceLock::new();
  static FM_RE: OnceLock<Regex> = OnceLock::new();
  let todo_re = EXISTING_TODO_RE
    .get_or_init(|| Regex::new(r"(?s)<details><summary>TODO: Pending</summary>.*?</details>\n?").unwrap());
  let fm_re = FM_RE.get_or_init(|| Regex::new(r"(?s)^\+\+\+\n.*?\n\+\+\+\n").unwrap());

  let updated = if todo_re.is_match(&orig) {
    todo_re.replace(&orig, todo_block.as_str()).to_string()
  } else if let Some(m) = fm_re.find(&orig) {
    format!("{}{}{}", &orig[..m.end()], todo_block, &orig[m.end()..])
  } else {
    orig.clone()
  };
  if updated != orig && check_details_balance(&updated) {
    fs::write(idx_path, updated)?;
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_norm_char_map_tamil_variants() {
    let s1 = "अगल किल्लेऩ्+++(=अशक्तः)+++ इऱैयुम् । ६।१०।१०";
    let s2 = "अहलहिल्लेन् इरेयुम्";
    assert_eq!(norm_simple(s1), norm_simple(s2));
  }

  #[test]
  fn test_split_pba75_three_layers_verse() {
    let chunk = "\
अडिगळ् कैदॊऴुदु अलर्मेलसैयुमऩ्ऩङ्गाळ्*
(9)
ऒ।-ऒऩ्बदाम् पाट्टिल्, नीङ्गळ् तिरुवण्वण्डूरिले...
इ।-ऒऩ्बदाम्बाट्टिल्, सिल अऩ्ऩङ्गळैक्कुऱित्तु...
http://acharya.org
210
भगवत् विषय व्याक्याऩङ्गळ्
ईडु -- ऒऩ्बदाम्बाट्टु। सिलवऩ्ऩङ्गळैक् कुऱित्तु...
[अडिगळ् कैदॊऴुदु]- तिरुवडिगळैक् कैयालेदॊऴुदु।";
    let sp = split_pba75_three_layers(chunk, false);
    assert!(sp.c9k.starts_with("ऒ।-ऒऩ्बदाम्"));
    assert!(!sp.c9k.contains("इ।-"));
    assert!(sp.c24k.starts_with("इ।-ऒऩ्बदाम्बाट्टिल्"));
    assert!(!sp.c24k.contains("acharya.org"));
    assert!(!sp.c24k.contains("ईडु"));
    assert!(sp.c36k.starts_with("ईडु -- ऒऩ्बदाम्बाट्टु"));
  }

  #[test]
  fn test_prune_byte_spans_and_lines() {
    let raw = "header\n\nchunk1 line\nchunk1 end\n\nmiddle keep\n\nchunk2\n\ntail\n";
    let c1 = raw.find("chunk1").unwrap();
    let c1_end = raw.find("middle").unwrap();
    let c2 = raw.find("chunk2").unwrap();
    let c2_end = raw.find("tail").unwrap();
    let pruned = prune_byte_spans(raw, &[(c1, c1_end), (c2, c2_end)]);
    assert_eq!(pruned, "header\n\nmiddle keep\n\ntail\n");

    let lines_raw = "L0\nL1_ar\nL2_ar\nL3_keep\nL4_ar\n";
    let rm: HashSet<usize> = [1, 2, 4].into_iter().collect();
    assert_eq!(prune_line_indices(lines_raw, &rm), "L0\nL3_keep\n");
  }

  #[test]
  fn test_insert_order_and_balance() {
    let orig = "\
+++
title = \"01\"
+++
<details open><summary>विश्वास-प्रस्तुतिः</summary>

verse
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (६०००)</summary>

6k text
</details>

<details><summary>नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००)</summary>

<details><summary>नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम् (यान्त्रिक-पाठः)</summary>

36k text
</details>

</details>
</details>
";
    let b9 = "<details><summary>नञ्जीयर् - ऒम्बदिनायिरप्पडि (९०००) (यान्त्रिक-पाठः)</summary>\n\n9k text\n</details>\n\n";
    let s1 = insert_after_6k_or_sangati(orig, b9, false).unwrap();
    let b24 = "<details><summary>पॆरियवाच्चाऩ्पिळ्ळै - इरुबत्तुनालायिरप्पडि (२४०००) (यान्त्रिक-पाठः)</summary>\n\n24k text\n</details>\n\n";
    let s2 = insert_before_36k_or_after_12k(&s1, b24).unwrap();
    let bar = "<details><summary>सीयर् - अरुम्बदवुरै (यान्त्रिक-पाठः)</summary>\n\nar text\n</details>\n";
    let s3 = insert_arumpadam_inside_idu(&s2, bar, false).unwrap();

    assert!(check_details_balance(&s3));
    let p6 = s3.find("६०००").unwrap();
    let p9 = s3.find("९०००").unwrap();
    let p24 = s3.find("२४०००").unwrap();
    let p36 = s3.find("३६०००").unwrap();
    let p36m = s3.find("मूलम्").unwrap();
    let par = s3.find("अरुम्बदवुरै").unwrap();
    assert!(p6 < p9 && p9 < p24 && p24 < p36 && p36 < p36m && p36m < par);

    let b12 = "<details><summary>वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (१२०००) (यान्त्रिक-पाठः)</summary>\n\n12k text\n</details>\n\n";
    let s4 = insert_12k(&s3, b12, false).unwrap();
    assert!(check_details_balance(&s4));
    let p9_2 = s4.find("९०००").unwrap();
    let p12_2 = s4.find("१२०००").unwrap();
    let p24_2 = s4.find("२४०००").unwrap();
    assert!(p9_2 < p12_2 && p12_2 < p24_2);
  }

  #[test]
  fn test_insert_nrr_and_find_pba_nrr_span() {
    let idx_doc = "\
+++
title = \"01\"
+++
<details><summary>सर्वाष् टीकाः</summary>

<details><summary>वादिकेसरि-जीयर् - द्रमिडोपनिषत्-सङ्गतिः</summary>

sangati
</details>

<details><summary>तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (प्रवेशम्)</summary>

6k
</details>
</details>
";
    let nrr_blk = "<details><summary>मणवाळमामुऩिगळ् - तिरुवाय्मॊऴि नूऱ्ऱन्दादि</summary>\n\nL1  \nL2  \nL3  \nL4\n</details>\n\n";
    let out = insert_nrr_in_decad_index(idx_doc, nrr_blk).unwrap();
    assert!(check_details_balance(&out));
    assert!(out.find("सङ्गतिः").unwrap() < out.find("नूऱ्ऱन्दादि").unwrap());
    assert!(out.find("नूऱ्ऱन्दादि").unwrap() < out.find("आऱायिरप्पडि").unwrap());

    let pba_tail = "header\n\nमणवाळमामुऩिगळ् अरुळिच्चॆय्द तिरुवाय्मॊऴि नूऱ्ऱन्दादि\nverse1\n";
    let sp = find_pba_nrr_span(pba_tail).unwrap();
    assert_eq!(&pba_tail[..sp.0], "header\n\n");
  }

  #[test]
  fn test_extract_parakala_and_insert_9k_sa_18k() {
    let tmp = std::env::temp_dir().join("bv_parakala_unit_test");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let sample = "\
+++
title = \"09\"
+++

> **Source**: dummy

## प. १

**3557 (9.1.1).** कॊण्डपॆण्डिर्

[[P2]]

ऒ.— संस्कृत-व्याख्या ९.१.१.

**3558 (9.1.2).** तुणैयुम्

[[P5]]

ऒ.— संस्कृत-व्याख्या ९.१.२.
";
    fs::write(tmp.join("09_paththu_09_partial.md"), sample).unwrap();
    let parsed = extract_parakala_selective_volume(9, &tmp).unwrap();
    assert_eq!(parsed.len(), 2);
    assert!(parsed[&(1, 1)].contains("संस्कृत-व्याख्या ९.१.१."));
    assert!(!parsed[&(1, 1)].contains("3558"));
    assert!(parsed[&(1, 2)].contains("संस्कृत-व्याख्या ९.१.२."));
    let _ = fs::remove_dir_all(&tmp);

    let orig = "\
+++
title = \"01\"
+++
<details><summary>सर्वाष् टीकाः</summary>

<details><summary>तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (६०००)</summary>

6k
</details>

<details><summary>नञ्जीयर् - ऒम्बदिनायिरप्पडि (९०००) (यान्त्रिक-पाठः)</summary>

9k
</details>

<details><summary>वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (१२०००) (यान्त्रिक-पाठः)</summary>

12k
</details>

<details><summary>पॆरियवाच्चाऩ्पिळ्ळै - इरुबत्तुनालायिरप्पडि (२४०००) (यान्त्रिक-पाठः)</summary>

24k
</details>

</details>
";
    let b9sa = "<details><summary>रङ्गरामानुजमुनिः - ऒम्बदिनायिरप्पडि (९०००, संस्कृतम्)</summary>\n\n9k_sa\n</details>\n\n";
    let s1 = insert_9k_sa(orig, b9sa, false).unwrap();
    let b18 = "<details><summary>पॆरियपरकालस्वामी - पदिनेण्णायिरप्पडि (१८०००)</summary>\n\n18k\n</details>\n\n";
    let s2 = insert_18k(&s1, b18, false).unwrap();
    assert!(check_details_balance(&s2));
    let p9 = s2.find("नञ्जीयर्").unwrap();
    let p9sa = s2.find("रङ्गरामानुजमुनिः").unwrap();
    let p12 = s2.find("१२०००").unwrap();
    let p18 = s2.find("१८०००").unwrap();
    let p24 = s2.find("२४०००").unwrap();
    assert!(p9 < p9sa && p9sa < p12 && p12 < p18 && p18 < p24);
  }
}
