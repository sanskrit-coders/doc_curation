//! Rust core for building, upgrading, and verifying the Mahābhāṣya `sarva-prastutiH` tree.
//!
//! Covers:
//! - Sanskrit mūla cleaning & formatting (`clean_devanagari_encoding`, `clean_commentary_chunk`,
//!   `clean_bhashya_mula`, `format_bhashya_vp` with cached hyphenation maps).
//! - OCR cleaning & monotonic DP sūtra/section alignment for P. S. Subrahmanya Sastri
//!   (Vols. I–VI, Āhnikas 1–28) and Charudev Shastri (Āhnikas 1–9).
//! - Upgrading `subrahmaNya-shAstrI/1.md` from `Chitrapathak-2` JSONL results cleanly while
//!   preserving frontmatter, preface, and backmatter.
//! - Dynamic anchor-based slicing of Vol. 1 (Paspaśāhnika, Pratyāhārāhnika, Vṛddhyāhnika)
//!   so both Drive-OCR and freshly re-OCR'd `Chitrapathak-2` `1.md` align cleanly without
//!   brittle hardcoded line numbers.
//! - Full 87-file tree generation (`01_paspashAhnikam/`, `02_pratyAhArAhnikam/`, `1/`–`8/`,
//!   root `_index.md`) and structural/lint verification via `md_curation`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use md_curation::content_processor::details::common as md_details;
use regex::Regex;
use sanscript::{transliterate, Scheme};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::pdf::ocr::chitrapathak_ocr::unwrap_chitrapathak_page;
use crate::{DocError, Result};

pub const CHARUDEV_SUMMARY_TITLE: &str = "चारुदेव-शास्त्री (हिन्दी)";
pub const GEMINI_SUMMARY_TITLE: &str = "Gemini 3.8 Flash";

const ADHYAYA_TITLES: [&str; 9] = [
  "",
  "+१ प्रथमोऽध्यायः",
  "+२ द्वितीयोऽध्यायः",
  "+३ तृतीयोऽध्यायः",
  "+४ चतुर्थोऽध्यायः",
  "+५ पञ्चमोऽध्यायः",
  "+६ षष्ठोऽध्यायः",
  "+७ सप्तमोऽध्यायः",
  "+८ अष्टमोऽध्यायः",
];

const PADA_ORD: [&str; 5] = [
  "",
  "प्रथमः पादः",
  "द्वितीयः पादः",
  "तृतीयः पादः",
  "चतुर्थः पादः",
];

fn ahnika_ord_dev(ahn: u32) -> &'static str {
  match ahn {
    3 => "तृतीयमाह्निकम् (वृद्ध्याह्निकम्)",
    4 => "चतुर्थमाह्निकम्",
    5 => "पञ्चममाह्निकम्",
    6 => "षष्ठमाह्निकम्",
    7 => "सप्तममाह्निकम्",
    8 => "अष्टममाह्निकम्",
    9 => "नवममाह्निकम्",
    10 => "दशममाह्निकम्",
    11 => "एकादशमाह्निकम्",
    12 => "द्वादशमाह्निकम्",
    13 => "त्रयोदशमाह्निकम्",
    14 => "चतुर्दशमाह्निकम्",
    15 => "पञ्चदशमाह्निकम्",
    16 => "षोडशमाह्निकम्",
    17 => "सप्तदशमाह्निकम्",
    18 => "अष्टादशमाह्निकम्",
    19 => "ऊनविंशमाह्निकम्",
    20 => "विंशमाह्निकम्",
    21 => "एकविंशमाह्निकम्",
    22 => "द्वाविंशमाह्निकम्",
    23 => "त्रयोविंशमाह्निकम्",
    24 => "चतुर्विंशमाह्निकम्",
    25 => "पञ्चविंशमाह्निकम्",
    26 => "षड्विंशमाह्निकम्",
    27 => "सप्तविंशमाह्निकम्",
    28 => "अष्टाविंशमाह्निकम्",
    _ => "आह्निकम्",
  }
}

/// (ahnika_num, adhyaya, pada, start_sutra, end_sutra, subrahmanya_vol, start_line_1b, end_line_1b)
/// For vol 1 (ahnika 3), start/end lines are resolved dynamically when possible.
const AHNIKA_SPECS: [(u32, u32, u32, u32, u32, usize, usize, usize); 26] = [
  (3, 1, 1, 1, 3, 1, 3777, 4745),
  (4, 1, 1, 4, 10, 2, 217, 1484),
  (5, 1, 1, 11, 26, 2, 1484, 3028),
  (6, 1, 1, 27, 44, 2, 3029, 4829),
  (7, 1, 1, 45, 55, 3, 288, 1811),
  (8, 1, 1, 56, 59, 3, 1812, 3636),
  (9, 1, 1, 60, 75, 3, 3637, 5862),
  (10, 1, 2, 1, 44, 4, 308, 1919),
  (11, 1, 2, 45, 63, 4, 1920, 2859),
  (12, 1, 2, 64, 73, 4, 2862, 4077),
  (13, 1, 3, 1, 11, 4, 4079, 5311),
  (14, 1, 3, 12, 93, 4, 5313, 6592),
  (15, 1, 4, 1, 2, 5, 353, 1228),
  (16, 1, 4, 3, 22, 5, 1229, 1876),
  (17, 1, 4, 23, 55, 5, 1878, 2848),
  (18, 1, 4, 56, 110, 5, 2849, 4038),
  (19, 2, 1, 1, 1, 5, 4041, 5043),
  (20, 2, 1, 2, 50, 5, 5045, 5913),
  (21, 2, 1, 51, 72, 5, 5915, 6687),
  (22, 2, 2, 1, 23, 5, 6689, 7408),
  (23, 2, 2, 24, 38, 6, 259, 1368),
  (24, 2, 3, 1, 17, 6, 1372, 2079),
  (25, 2, 3, 18, 45, 6, 2081, 2524),
  (26, 2, 3, 46, 73, 6, 2526, 3104),
  (27, 2, 4, 1, 61, 6, 3106, 4015),
  (28, 2, 4, 62, 85, 6, 4017, 4714),
];

#[derive(Debug, Clone, Deserialize)]
pub struct BuildConfig {
  pub sarva_dir: String,
  pub backup_dir: String,
  pub subrahmanya_dir: String,
  pub charudev_path: String,
  pub ashtadhyayi_data_dir: String,
  pub indike_sa_json: String,
  pub indike_en_json: String,
  pub gemini_attribution_block: String,
  pub hyphen_map_json: Option<String>,
  /// "all" | "index" | "paspasa" | "pratyahara" | "sutras" | "verify"
  pub part: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildReport {
  pub ok: bool,
  pub subrahmanya_matched: usize,
  pub subrahmanya_expected: usize,
  pub charudev_matched: usize,
  pub charudev_expected: usize,
  pub total_sutras: usize,
  pub total_clusters: usize,
  pub stats: BTreeMap<String, usize>,
  pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpgradeReport {
  pub pages_loaded: usize,
  pub min_pdf_page: i32,
  pub max_pdf_page: i32,
  pub orig_body_lines: usize,
  pub new_body_lines: usize,
  pub repeat_loop_pages: Vec<i32>,
  pub out_md: String,
}

#[derive(Debug, Clone)]
struct SutraEntry {
  id: String,
  a: u32,
  p: u32,
  n: u32,
  text: String,
}

#[derive(Debug, Clone)]
struct AhnikaChunk {
  adhikarana_id: u32,
  bhashya: String,
  pradeep: String,
  uddyot: String,
}

#[derive(Debug, Clone)]
struct IndikeEntry {
  loc: String,
  sa_text: String,
  en_text: String,
}

fn re_cached(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
  cell.get_or_init(|| Regex::new(pat).expect("valid regex"))
}

pub fn to_dev_digits(s: &str) -> String {
  s.chars()
    .map(|c| match c {
      '0' => '०',
      '1' => '१',
      '2' => '२',
      '3' => '३',
      '4' => '४',
      '5' => '५',
      '6' => '६',
      '7' => '७',
      '8' => '८',
      '9' => '९',
      other => other,
    })
    .collect()
}

pub fn dev_digits_to_ascii(s: &str) -> String {
  s.chars()
    .map(|c| match c {
      '०' => '0',
      '१' => '1',
      '२' => '2',
      '३' => '3',
      '४' => '4',
      '५' => '5',
      '६' => '6',
      '७' => '7',
      '८' => '8',
      '९' => '9',
      other => other,
    })
    .collect()
}

fn byte_idx(s: &str, char_pos: usize) -> usize {
  s.char_indices().nth(char_pos).map(|(b, _)| b).unwrap_or(s.len())
}

fn natural_loc_key(loc: &str) -> Vec<(u8, u64, String)> {
  static RE: OnceLock<Regex> = OnceLock::new();
  let re = re_cached(&RE, r"\d+|\D+");
  re.find_iter(loc)
    .map(|m| {
      let s = m.as_str();
      if let Ok(n) = s.parse::<u64>() {
        (0, n, String::new())
      } else {
        (1, 0, s.to_string())
      }
    })
    .collect()
}

pub fn clean_devanagari_encoding(text: &str) -> String {
  if text.is_empty() {
    return String::new();
  }
  let s = text.replace("ञ्ञ", "ञ");
  static REF_RE: OnceLock<Regex> = OnceLock::new();
  let s = re_cached(&REF_RE, r"\[\[\s*(\d+\.\d+\.\d+)\s*\]\]")
    .replace_all(&s, |caps: &regex::Captures| {
      format!("({})", to_dev_digits(&caps[1]))
    })
    .into_owned();
  static CHEV_RE: OnceLock<Regex> = OnceLock::new();
  let s = re_cached(&CHEV_RE, r"<<([^<>]+)>>")
    .replace_all(&s, "‘$1’")
    .into_owned();
  static TAG_XY_RE: OnceLock<Regex> = OnceLock::new();
  let s = re_cached(&TAG_XY_RE, r"(?s)<[xy]>\s*(.*?)\s*</[xy]>")
    .replace_all(&s, "**$1**")
    .into_owned();
  static TAG_V_RE: OnceLock<Regex> = OnceLock::new();
  let s = re_cached(&TAG_V_RE, r"(?s)<v>\s*(.*?)\s*</v>")
    .replace_all(&s, "**$1**")
    .into_owned();
  s.replace("\\r\\n", "\n").trim().to_string()
}

pub fn clean_commentary_chunk(text: &str) -> String {
  if text.trim().is_empty() {
    return String::new();
  }
  let mut s = text.trim().replace("ञ्ञ", "ञ");
  static TAG_XY_RE: OnceLock<Regex> = OnceLock::new();
  s = re_cached(&TAG_XY_RE, r"(?s)<[xy]>\s*(.*?)\s*</[xy]>")
    .replace_all(&s, |caps: &regex::Captures| format!("**{}**", caps[1].trim()))
    .into_owned();
  static TAG_V_RE: OnceLock<Regex> = OnceLock::new();
  s = re_cached(&TAG_V_RE, r"(?s)<v>\s*(.*?)\s*</v>")
    .replace_all(&s, |caps: &regex::Captures| format!("**{}**", caps[1].trim()))
    .into_owned();
  static REF_RE: OnceLock<Regex> = OnceLock::new();
  s = re_cached(&REF_RE, r"\[\[\s*(\d+\.\d+\.\d+)\s*\]\]")
    .replace_all(&s, |caps: &regex::Captures| format!("({})", to_dev_digits(&caps[1])))
    .into_owned();
  static CHEV_RE: OnceLock<Regex> = OnceLock::new();
  s = re_cached(&CHEV_RE, r"<<([^<>]+)>>")
    .replace_all(&s, "‘$1’")
    .into_owned();
  static WS_RE: OnceLock<Regex> = OnceLock::new();
  let ws = re_cached(&WS_RE, r"[ \t]+");
  let lines: Vec<String> = s
    .lines()
    .map(|ln| ws.replace_all(ln, " ").trim().to_string())
    .filter(|ln| !ln.is_empty())
    .collect();
  lines.join("\n\n")
}

pub fn clean_bhashya_mula(text: &str) -> String {
  let s = clean_devanagari_encoding(text);
  static WS_RE: OnceLock<Regex> = OnceLock::new();
  re_cached(&WS_RE, r"[ \t]+").replace_all(&s, " ").trim().to_string()
}

fn apply_token_map(text: &str, hyphen_map: &HashMap<String, String>) -> String {
  if hyphen_map.is_empty() {
    return text.to_string();
  }
  static GLOSS_RE: OnceLock<Regex> = OnceLock::new();
  static DEV_TOK_RE: OnceLock<Regex> = OnceLock::new();
  let mut masks: Vec<(String, String)> = Vec::new();
  let masked = re_cached(&GLOSS_RE, r"(?s)\+\+\+\(.*?\)\+\+\+")
    .replace_all(text, |caps: &regex::Captures| {
      let k = format!("§§M{}§§", masks.len());
      masks.push((k.clone(), caps[0].to_string()));
      k
    })
    .into_owned();
  let mut out = re_cached(&DEV_TOK_RE, r"[\u{0900}-\u{0963}\u{0966}-\u{097F}]{10,}")
    .replace_all(&masked, |caps: &regex::Captures| {
      hyphen_map.get(&caps[0]).cloned().unwrap_or_else(|| caps[0].to_string())
    })
    .into_owned();
  for (k, v) in masks {
    out = out.replace(&k, &v);
  }
  out
}

pub fn format_bhashya_vp(text: &str, hyphen_map: &HashMap<String, String>) -> String {
  let mut s = clean_bhashya_mula(text);
  if s.is_empty() {
    return s;
  }
  if !hyphen_map.is_empty() {
    s = apply_token_map(&s, hyphen_map);
  }
  static LABEL_BREAK_RE: OnceLock<Regex> = OnceLock::new();
  s = re_cached(&LABEL_BREAK_RE, r"\s+(\([^()]{3,45}(?:अधिकरणम्|भाष्यम्|वार्तिकम्|सूत्रम्)[^()]*\))")
    .replace_all(&s, "\n\n$1")
    .into_owned();
  static DANDA_BREAK_RE: OnceLock<Regex> = OnceLock::new();
  let danda_re = re_cached(&DANDA_BREAK_RE, r"(॥)\s+([\u{0900}-\u{097F}\(‘\x22'-])");
  let mut paras = Vec::new();
  for para in s.split("\n\n") {
    let p = para.trim();
    if p.is_empty() {
      continue;
    }
    if p.chars().count() > 450 {
      paras.push(danda_re.replace_all(p, "$1  \n$2").into_owned());
    } else {
      paras.push(p.to_string());
    }
  }
  paras.join("\n\n")
}

pub fn norm_dev_only(s: &str) -> String {
  s.replace("ञ्ञ", "ञ")
    .chars()
    .filter(|&c| ('\u{0900}'..='\u{0963}').contains(&c) || ('\u{0966}'..='\u{097F}').contains(&c))
    .collect()
}

pub fn norm_iast_to_dev_letters(s: &str) -> String {
  let cleaned: String = s
    .chars()
    .map(|c| {
      if c.is_alphabetic() || c.is_whitespace() {
        c
      } else {
        ' '
      }
    })
    .collect::<String>()
    .to_lowercase();
  let dev = transliterate(&cleaned, Scheme::Iast, Scheme::Devanagari);
  norm_dev_only(&dev)
}

fn short_opening_words(dev_text: &str, max_words: usize, max_chars: usize) -> String {
  static GLOSS_RE: OnceLock<Regex> = OnceLock::new();
  static LEAD_RE: OnceLock<Regex> = OnceLock::new();
  static PAREN_RE: OnceLock<Regex> = OnceLock::new();
  let s = re_cached(&GLOSS_RE, r"(?s)\+\+\+\(.*?\)\+\+\+").replace_all(dev_text, " ");
  let s = re_cached(&LEAD_RE, r"^[#>*\-\s]+").replace(&s, "");
  let s = re_cached(&PAREN_RE, r"\([^()]*\)").replace_all(&s, " ");
  let s = s
    .replace("**", "")
    .replace('*', "")
    .replace(['‘', '’', '\'', '"'], "");
  let mut out = Vec::new();
  let mut total = 0usize;
  for raw_w in s.split_whitespace() {
    let w = raw_w.trim_matches(|c: char| "।॥,.;:?—–-".contains(c));
    if w.is_empty() || !w.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
      continue;
    }
    let wlen = w.chars().count();
    if total + wlen + usize::from(!out.is_empty()) > max_chars && !out.is_empty() {
      break;
    }
    total += wlen + usize::from(!out.is_empty());
    out.push(w.to_string());
    if out.len() >= max_words {
      break;
    }
  }
  out.join(" ")
}

fn render_details(summary: &str, body: &str, open_tag: bool) -> String {
  let tag = if open_tag { "<details open>" } else { "<details>" };
  format!("{tag}<summary>{summary}</summary>\n\n{}\n</details>", body.trim())
}

#[allow(clippy::too_many_arguments)]
fn render_cluster(
  cluster_id: &str,
  vp_body: &str,
  mula_body: &str,
  subrahmanya_body: Option<&str>,
  charudev_body: Option<&str>,
  gemini_body: Option<&str>,
  kaiyata_body: Option<&str>,
  nagesha_body: Option<&str>,
  avatarika_subrahmanya: Option<&str>,
) -> String {
  let mut parts = Vec::new();
  if let Some(av) = avatarika_subrahmanya {
    if !av.trim().is_empty() {
      let av_inner = render_details("Subrahmanya Sastri - अवतारिका", av, false);
      parts.push(render_details("सर्वा अवतारिकाः", &av_inner, false));
    }
  }
  let opening = short_opening_words(vp_body, 3, 28);
  let vp_title = if opening.is_empty() {
    format!("विश्वास-प्रस्तुतिः - {cluster_id}")
  } else {
    format!("विश्वास-प्रस्तुतिः - {cluster_id} {opening}")
  };
  parts.push(render_details(&vp_title, vp_body, true));

  let mut inner = Vec::new();
  if let Some(t) = subrahmanya_body.filter(|s| !s.trim().is_empty()) {
    inner.push(render_details("Subrahmanya Sastri", t, false));
  }
  if let Some(t) = charudev_body.filter(|s| !s.trim().is_empty()) {
    inner.push(render_details(CHARUDEV_SUMMARY_TITLE, t, false));
  }
  if let Some(t) = gemini_body.filter(|s| !s.trim().is_empty()) {
    inner.push(render_details(GEMINI_SUMMARY_TITLE, t, false));
  }
  if !mula_body.trim().is_empty() {
    inner.push(render_details("मूलम्", mula_body, false));
  }
  if let Some(t) = kaiyata_body.filter(|s| !s.trim().is_empty()) {
    inner.push(render_details("कैयटः (प्रदीपः)", t, false));
  }
  if let Some(t) = nagesha_body.filter(|s| !s.trim().is_empty()) {
    inner.push(render_details("नागेशः (उद्योतः)", t, false));
  }
  if !inner.is_empty() {
    parts.push(render_details("सर्वाष् टीकाः", &inner.join("\n\n"), false));
  }
  parts.join("\n\n")
}

// ---------------------------------------------------------------------------
// Subrahmanya Sastri OCR cleaner & sūtra slicer
// ---------------------------------------------------------------------------

fn strip_latin_diacritics(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  for ch in s.chars() {
    if (ch as u32) > 127 && (ch as u32) < 0x0370 {
      for d in ch.nfd() {
        if !('\u{0300}'..='\u{036F}').contains(&d) {
          out.push(d);
        }
      }
    } else if (ch as u32) >= 0x1E00 && (ch as u32) <= 0x1EFF {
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

pub fn clean_subrahmanya_lines(lines: &[String]) -> String {
  static ROMAN_RE: OnceLock<Regex> = OnceLock::new();
  static HDR_RE: OnceLock<Regex> = OnceLock::new();
  static LEAD_HDR_RE: OnceLock<Regex> = OnceLock::new();
  static DEV_RUN_RE: OnceLock<Regex> = OnceLock::new();
  static HDR_KW_RE: OnceLock<Regex> = OnceLock::new();
  static ENDS_RE: OnceLock<Regex> = OnceLock::new();
  static ADHY_ENDS_RE: OnceLock<Regex> = OnceLock::new();
  static WS_RE: OnceLock<Regex> = OnceLock::new();
  static NO_JOIN_RE: OnceLock<Regex> = OnceLock::new();

  let roman_re = re_cached(&ROMAN_RE, r"^(I|II|III|IV|V|VI|VII|VIII|IX|X|XI|XII|XIII|XIV|XV)\.?$");
  let hdr_re = re_cached(
    &HDR_RE,
    r"(?i)^(?:\d{0,4}\s*[\.\-]?\s*(?:ILALL\s+)?LECTURES\s+(?:ON|IN|UN)\s+.*|\d{0,4}\s*[\.\-]?\s*PASPAS['’`\s]*A?H?N[IT]?KA.*|\d{0,4}\s*[\.\-]?\s*PRATYAHARAHN[IT]KA.*|\d{0,4}\s*[\.\-]?\s*VRDDH[YV]AHN[IT]KA.*|\d{0,4}\s*[\.\-]?\s*(?:FIRST|SECOND|THIRD|FOURTH|FIFTH|SIXTH|SEVENTH|SEVENTI|EIGHTH|NINTH|TENTH|ELEVENTH|TWELFTH|THIRTEENTH|FOURTEENTH|FIFTEENTH|SIXTEENTH|SEVENTEENTH|EIGHTEENTH|NINETEENTH|TWENTIETH|TWENTY[- ]?(?:FIRST|SECOND|THIRD|FOURTH|FIFTH|SIXTH|SEVENTH|EIGHTH)|AIINIKA|AHNIKA\s+TWENTY)\b.*|\[\[\s*P?\d+\s*\]\]|\d{1,4}\s*|[.,;:!|`~*•·\-–—={}\[\]()'\x22\\/#?]+|[A-Za-z]\s*)$",
  );
  let lead_hdr_re = re_cached(
    &LEAD_HDR_RE,
    r"(?i)^(?:\d{0,4}\s*[\.\-]?\s*LECTURES\s+(?:ON|IN|UN)\s+PAT[A-Z\s']+MAH[A-Z\s']+\s+|\d{0,4}\s*[\.\-]?\s*(?:FOURTH|FIFTH|SIXTH|SEVENTH|SEVENTI|EIGHTH|NINTH|TENTH|ELEVENTH|TWELFTH|THIRTEENTH|FOURTEENTH|FIFTEENTH|SIXTEENTH|SEVENTEENTH|EIGHTEENTH|NINETEENTH|TWENTIETH|TWENTY[- ]?(?:FIRST|SECOND|THIRD|FOURTH|FIFTH|SIXTH|SEVENTH|EIGHTH))\s+AHNIKA[^\u{0900}-\u{097F}]{0,80}?\d{1,3}\s+)",
  );
  let dev_run_re = re_cached(&DEV_RUN_RE, r"[\u{0900}-\u{097F}]{4,}");
  let hdr_kw_re = re_cached(&HDR_KW_RE, r"(?i)PRATYAHAR|VRDDHY|AHNIKA|PASPAS");
  let ends_re = re_cached(&ENDS_RE, r"(?i)(?:ahnik|abnika|आह्निक).*\bends\b|VOLUME\s+[IVX]+\s+ENDS");
  let adhy_ends_re = re_cached(&ADHY_ENDS_RE, r"(?i)^\((?:First|Second)\s+Adhyaya.*(?:ahnika|pada).*ends?\.?\)$");
  let ws_re = re_cached(&WS_RE, r"[ \t]+");
  let no_join_re = re_cached(&NO_JOIN_RE, r"^(?:\*\*|NOTE|Note|NorE|\d+\.|[\u{0900}-\u{097F}])");

  let mut cleaned: Vec<String> = Vec::new();
  for raw in lines {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
      continue;
    }
    s = s.replace("<details", "&lt;details").replace("</details", "&lt;/details");
    if roman_re.is_match(&s) {
      cleaned.push(format!("**{}.**", s.trim_end_matches('.')));
      continue;
    }
    let mut s_ascii = strip_latin_diacritics(&s);
    if lead_hdr_re.is_match(&s_ascii) {
      if let Some(dev_pos) = s.char_indices().find(|&(_, c)| ('\u{0900}'..='\u{097F}').contains(&c)).map(|(i, _)| i) {
        if dev_pos >= 15 {
          s = s[dev_pos..].trim().to_string();
          s_ascii = strip_latin_diacritics(&s);
        }
      }
    }
    if hdr_re.is_match(&s_ascii) {
      if !(dev_run_re.is_match(&s) && s.chars().count() > 45 && !hdr_kw_re.is_match(&s_ascii)) {
        continue;
      }
    }
    if ends_re.is_match(&s_ascii) && s.chars().count() < 95 {
      continue;
    }
    if adhy_ends_re.is_match(&s_ascii) {
      continue;
    }
    let has_dev = s.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c));
    let has_two_ascii_letters = s
      .as_bytes()
      .windows(2)
      .any(|w| w[0].is_ascii_alphabetic() && w[1].is_ascii_alphabetic());
    if s.chars().count() <= 4 && !has_dev && !has_two_ascii_letters {
      continue;
    }
    s = ws_re.replace_all(&s, " ").trim().to_string();
    if s.is_empty() {
      continue;
    }
    let should_join = if let Some(prev) = cleaned.last() {
      let prev_end_ok = !prev.ends_with('.')
        && !prev.ends_with('!')
        && !prev.ends_with('?')
        && !prev.ends_with('।')
        && !prev.ends_with('॥')
        && !prev.ends_with(':')
        && !prev.ends_with("**");
      let starts_lower = s.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false);
      prev_end_ok && starts_lower && !no_join_re.is_match(&s)
    } else {
      false
    };
    if should_join {
      if let Some(last) = cleaned.last_mut() {
        if last.ends_with('-') && last.chars().rev().nth(1).map(|c| c.is_alphabetic()).unwrap_or(false) {
          let low_last = last.to_lowercase();
          if !low_last.ends_with("non-") && !low_last.ends_with("self-") {
            last.pop();
          }
          last.push_str(&s);
        } else {
          last.push(' ');
          last.push_str(&s);
        }
      }
    } else {
      cleaned.push(s);
    }
  }
  cleaned.join("\n\n").trim().to_string()
}

pub fn split_subrahmanya_overview(cleaned_text: &str) -> (String, String) {
  static START_RE: OnceLock<Regex> = OnceLock::new();
  static KW_RE: OnceLock<Regex> = OnceLock::new();
  static CONT_RE: OnceLock<Regex> = OnceLock::new();
  let paras: Vec<&str> = cleaned_text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect();
  if paras.len() < 2 {
    return (String::new(), cleaned_text.to_string());
  }
  let start_re = re_cached(
    &START_RE,
    r"(?i)^(?:Here |There are |Two |Three |Four |Five |Six |Seven |Eight |Nine |Ten |Eleven |Twelve |This [aā]hnika|In this |Only one |It is discussed|is discussed here|First |Firstly )",
  );
  let kw_re = re_cached(&KW_RE, r"(?i)\b(?:topics?|dealt with|discussed here|this s[uū]tra|this [aā]hnika)\b");
  let cont_re = re_cached(&CONT_RE, r"^\(\d+\)");
  // Allow an optional short sūtra heading line right before the overview paragraph (e.g. "हयवरट्")
  let ov_start = if start_re.is_match(paras[0]) && kw_re.is_match(paras[0]) {
    Some(0)
  } else if paras.len() >= 3 && paras[0].chars().count() < 35 && start_re.is_match(paras[1]) && kw_re.is_match(paras[1]) {
    Some(1)
  } else {
    None
  };
  if let Some(st) = ov_start {
    let mut ov = vec![paras[st]];
    let mut idx = st + 1;
    while idx < paras.len() - 1 && cont_re.is_match(paras[idx]) {
      ov.push(paras[idx]);
      idx += 1;
    }
    return (ov.join("\n\n"), paras[idx..].join("\n\n"));
  }
  (String::new(), cleaned_text.to_string())
}

// ---------------------------------------------------------------------------
// Fuzzy SequenceMatcher ratio (LCS-based, matching Python difflib spirit)
// ---------------------------------------------------------------------------

fn seq_ratio(a: &str, b: &str) -> f64 {
  let ac: Vec<char> = a.chars().collect();
  let bc: Vec<char> = b.chars().collect();
  if ac.is_empty() && bc.is_empty() {
    return 1.0;
  }
  if ac.is_empty() || bc.is_empty() {
    return 0.0;
  }
  let m = ac.len();
  let n = bc.len();
  let mut prev = vec![0usize; n + 1];
  let mut cur = vec![0usize; n + 1];
  for i in 1..=m {
    cur[0] = 0;
    for j in 1..=n {
      cur[j] = if ac[i - 1] == bc[j - 1] {
        prev[j - 1] + 1
      } else {
        prev[j].max(cur[j - 1])
      };
    }
    std::mem::swap(&mut prev, &mut cur);
  }
  (2.0 * prev[n] as f64) / ((m + n) as f64)
}

fn char_ngrams(s: &str, n: usize) -> HashSet<String> {
  let chars: Vec<char> = s.chars().collect();
  let mut set = HashSet::new();
  if chars.is_empty() {
    return set;
  }
  if chars.len() < n {
    set.insert(s.to_string());
    return set;
  }
  for w in chars.windows(n) {
    set.insert(w.iter().collect());
  }
  set
}

fn opening_similarity(target_dev: &str, cand_dev: &str) -> f64 {
  if target_dev.is_empty() || cand_dev.is_empty() {
    return 0.0;
  }
  let t: String = target_dev.chars().take(80).collect();
  let c: String = cand_dev.chars().take(100).collect();
  let g1 = char_ngrams(&t, 4);
  let g2 = char_ngrams(&c, 4);
  if g1.is_empty() || g2.is_empty() {
    return 0.0;
  }
  let inter = g1.intersection(&g2).count();
  inter as f64 / (g1.len().min(g2.len()).max(1) as f64)
}

// ---------------------------------------------------------------------------
// Dynamic Vol. 1 anchor finder (works on both Drive-OCR & Chitrapathak 1.md!)
// ---------------------------------------------------------------------------

struct Vol1Bounds {
  paspasa_start: usize,
  paspasa_first_sec: usize,
  pratyahara_start: usize,
  pratyahara_first_sec: usize,
  vrddhi_start: usize,
  vrddhi_end: usize,
}

fn locate_vol1_bounds(lines: &[String]) -> Vol1Bounds {
  let n = lines.len();
  let mut paspasa_start = 1258.min(n.saturating_sub(1));
  for (i, l) in lines.iter().enumerate() {
    let s = l.trim();
    if i > 100 && s.contains("पस्पशाह्निकम्") && s.chars().count() < 40 {
      paspasa_start = i;
      break;
    }
  }
  let mut paspasa_first_sec = (paspasa_start + 12).min(n.saturating_sub(1));
  for i in (paspasa_start + 1)..(paspasa_start + 60).min(n) {
    if lines[i].contains("अथ शब्दानुशासनम्") {
      paspasa_first_sec = if i > 0 && lines[i - 1].trim() == "I" { i - 1 } else { i };
      break;
    }
  }
  let mut pratyahara_start = 2311.min(n.saturating_sub(1));
  for i in (paspasa_first_sec + 50)..n {
    let s = lines[i].trim();
    if (s.contains("प्रत्याहाराह्निकम्") || s.contains("PRATYĀHĀRĀHNIKA"))
      && !s.contains("ends")
      && !s.contains("ENDS")
      && s.chars().count() < 50
    {
      pratyahara_start = i;
      break;
    }
  }
  let mut pratyahara_first_sec = (pratyahara_start + 4).min(n.saturating_sub(1));
  for i in (pratyahara_start + 1)..(pratyahara_start + 50).min(n) {
    if lines[i].contains("अकारस्य विवृतोपदेश") {
      pratyahara_first_sec = if i > 0 && lines[i - 1].trim() == "I" { i - 1 } else { i };
      break;
    }
  }
  let mut vrddhi_start = 3776.min(n.saturating_sub(1));
  for i in (pratyahara_first_sec + 50)..n {
    let s = lines[i].trim();
    if (s.contains("वृद्ध्याह्निकम्") || s.contains("वृद्धयाह्निकम्") || s == "वृद्धिरादैच्") && s.chars().count() < 45 {
      vrddhi_start = i;
      break;
    }
  }
  let mut vrddhi_end = 4745.min(n);
  for i in (vrddhi_start + 50)..n {
    let low = strip_latin_diacritics(lines[i].trim()).to_lowercase();
    if low.contains("vrddhyahnika ends") || low.contains("vrddhyahnika end") {
      vrddhi_end = i + 1;
      break;
    }
  }
  Vol1Bounds {
    paspasa_start,
    paspasa_first_sec,
    pratyahara_start,
    pratyahara_first_sec,
    vrddhi_start,
    vrddhi_end,
  }
}

fn find_monotonic_anchors(lines: &[String], lo: usize, hi: usize, patterns: &[&[&str]]) -> Vec<usize> {
  let mut out = Vec::with_capacity(patterns.len());
  let mut cur = lo;
  let end = hi.min(lines.len());
  for pats in patterns {
    let mut found = None;
    // Try patterns in priority order so specific phrases beat generic fallbacks.
    'outer: for pat in *pats {
      for i in cur..end {
        if lines[i].contains(pat) {
          let anchor = if i > cur
            && ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX"].contains(&lines[i - 1].trim())
          {
            i - 1
          } else {
            i
          };
          found = Some(anchor);
          cur = i + 1;
          break 'outer;
        }
      }
    }
    out.push(found.unwrap_or(cur));
  }
  out
}

// ---------------------------------------------------------------------------
// Subrahmanya Sastri sūtra extraction (Adhyāyas 1 & 2, monotonic DP)
// ---------------------------------------------------------------------------

fn extract_subrahmanya_sutras(
  sub_dir: &Path,
  sdata: &[SutraEntry],
  bhashya: &HashMap<String, String>,
) -> Result<(HashMap<String, (String, String)>, Vec<Vec<String>>, usize, usize)> {
  let mut vols: Vec<Vec<String>> = vec![Vec::new(); 7];
  for v in 1..=6 {
    let txt = fs::read_to_string(sub_dir.join(format!("{v}.md")))?;
    vols[v] = txt.lines().map(|s| s.to_string()).collect();
  }
  let v1_bounds = locate_vol1_bounds(&vols[1]);

  let mut bh_by_ap: HashMap<(u32, u32), Vec<(u32, String)>> = HashMap::new();
  for d in sdata {
    if (d.a == 1 || d.a == 2) && bhashya.get(&d.id).map(|v| !v.trim().is_empty()).unwrap_or(false) {
      bh_by_ap.entry((d.a, d.p)).or_default().push((d.n, d.text.clone()));
    }
  }

  static FN_SKIP_RE: OnceLock<Regex> = OnceLock::new();
  static LEC_RE: OnceLock<Regex> = OnceLock::new();
  static RUN_CAP_RE: OnceLock<Regex> = OnceLock::new();
  static NUM_CITE_RE: OnceLock<Regex> = OnceLock::new();
  static ENG_SENT_RE: OnceLock<Regex> = OnceLock::new();
  static ENG_STOP_RE: OnceLock<Regex> = OnceLock::new();

  let fn_skip_re = re_cached(&FN_SKIP_RE, r"^\d+\.\s*(?:Under|Cf|This|In |The |See |By )");
  let lec_re = re_cached(&LEC_RE, r"(?i)LECTURES ON|LECTURES IN");
  let run_cap_re = re_cached(
    &RUN_CAP_RE,
    r"(?:FOURTH|FIFTH|SIXTH|SEVENTH|EIGHTH|NINTH|TENTH|ELEVENTH|TWELFTH|THIRTEENTH|FOURTEENTH|FIFTEENTH|SIXTEENTH|SEVENTEENTH|EIGHTEENTH|NINETEENTH|TWENTIETH|TWENTY|ĀHNIKA|AHNIKA|VRDDHY|AIINIKA).*[A-Z]{4}",
  );
  let num_cite_re = re_cached(&NUM_CITE_RE, r"\(\s*([12I])\s*[-,\.]\s*([1-48])\s*[-,\.]\s*(\d{1,3})\s*\)");
  let eng_sent_re = re_cached(
    &ENG_SENT_RE,
    r"^(?:The |In |By |If |This |That |Note|NOTE|NorE|Since |For |Here |There |When |Where |What |Why |How |Or |But |And )",
  );
  let eng_stop_re = re_cached(&ENG_STOP_RE, r"(?i)\b(?:is|are|was|the|from|under|by)\b");

  let mut sutra_map: HashMap<String, (String, String)> = HashMap::new();
  let mut total_expected = 0usize;
  let mut total_matched = 0usize;

  for &(ahn, a, p, n1, n2, vol, l1_default, l2_default) in &AHNIKA_SPECS {
    let (start_0, end_0) = if ahn == 3 {
      (v1_bounds.vrddhi_start, v1_bounds.vrddhi_end)
    } else {
      (l1_default.saturating_sub(1), l2_default.min(vols[vol].len()))
    };
    let lines = &vols[vol][start_0..end_0];
    let expected: Vec<(u32, String)> = bh_by_ap
      .get(&(a, p))
      .into_iter()
      .flatten()
      .filter(|(n, _)| *n >= n1 && *n <= n2)
      .cloned()
      .collect();
    total_expected += expected.len();

    struct Cand {
      idx: usize,
      s: String,
      dev: String,
      cite: Option<(u32, u32, u32)>,
    }
    let mut cands: Vec<Cand> = Vec::new();
    for (idx, raw) in lines.iter().enumerate() {
      let s = raw.trim();
      if s.is_empty() || s.chars().count() > 165 {
        continue;
      }
      if fn_skip_re.is_match(s) || lec_re.is_match(s) {
        continue;
      }
      let cite = num_cite_re.captures(s).map(|caps| {
        let ca = if &caps[1] == "I" { 1 } else { caps[1].parse::<u32>().unwrap_or(0) };
        let cp_raw = caps[2].parse::<u32>().unwrap_or(0);
        let cp = if cp_raw == 8 && p == 3 { 3 } else { cp_raw };
        let cn = caps[3].parse::<u32>().unwrap_or(0);
        (ca, cp, cn)
      });
      if run_cap_re.is_match(s) && cite.is_none() {
        continue;
      }
      if eng_sent_re.is_match(s) && !s.starts_with("##") {
        continue;
      }
      let dev = norm_dev_only(s);
      if cite.is_some() || s.starts_with("##") || (dev.chars().count() >= 3 && s.chars().count() < 90) {
        cands.push(Cand { idx, s: s.to_string(), dev, cite });
      }
    }

    let m = expected.len();
    let c = cands.len();
    let mut score = vec![vec![-1e9_f64; c]; m];
    for (i, (n, stext)) in expected.iter().enumerate() {
      let nd = norm_dev_only(stext);
      let nd_len = nd.chars().count();
      for (j, cand) in cands.iter().enumerate() {
        let mut sc = 0.0_f64;
        let mut exact_num = false;
        let mut near_num = false;
        let mut other_pada_num = false;
        if let Some((ca, cp, cn)) = cand.cite {
          if ca == a && cp == p && cn == *n {
            sc += 1.4;
            exact_num = true;
          } else if ca == a && cp == p && cn.abs_diff(*n) <= 6 {
            sc += 0.35;
            near_num = true;
          } else if ca == a && cn == *n {
            sc += 0.75;
            near_num = true;
          } else if ca == a && cn.abs_diff(*n) <= 6 {
            sc += 0.2;
            other_pada_num = true;
          } else {
            other_pada_num = true;
          }
        }
        let mut dev_ratio = 0.0_f64;
        if !cand.dev.is_empty() && !nd.is_empty() {
          let dev_pref: String = cand.dev.chars().take(nd_len + 8).collect();
          dev_ratio = seq_ratio(&nd, &dev_pref);
          if cand.dev.contains(&nd) || (cand.dev.chars().count() >= 5 && nd.contains(&cand.dev)) {
            dev_ratio = dev_ratio.max(0.96);
          }
          sc += dev_ratio * 1.3;
        }
        if cand.s.starts_with("##") {
          sc += 0.35;
        }
        if other_pada_num && dev_ratio < 0.78 {
          continue;
        }
        let slen = cand.s.chars().count();
        if exact_num && slen < 95 {
          score[i][j] = sc.max(1.35);
        } else if dev_ratio >= 0.72 && (cand.cite.is_some() || cand.s.starts_with("##") || slen < 65) {
          score[i][j] = sc;
        } else if near_num && slen < 55 && !eng_stop_re.is_match(&cand.s) {
          score[i][j] = sc.max(0.95);
        }
      }
    }

    let matched_pairs = solve_monotonic_match_dp(&score);
    total_matched += matched_pairs.len();
    for k in 0..matched_pairs.len() {
      let (ei, cj) = matched_pairs[k];
      let start_idx = cands[cj].idx;
      let end_idx = if k + 1 < matched_pairs.len() {
        cands[matched_pairs[k + 1].1].idx
      } else {
        lines.len()
      };
      if start_idx + 1 < end_idx {
        let cleaned = clean_subrahmanya_lines(&lines[start_idx + 1..end_idx]);
        if !cleaned.is_empty() {
          let (ov, body) = split_subrahmanya_overview(&cleaned);
          sutra_map.insert(format!("{a}.{p}.{}", expected[ei].0), (ov, body));
        }
      }
    }
  }

  Ok((sutra_map, vols, total_matched, total_expected))
}

fn solve_monotonic_match_dp(score: &[Vec<f64>]) -> Vec<(usize, usize)> {
  let m = score.len();
  let c = score.first().map(|r| r.len()).unwrap_or(0);
  let mut dp = vec![vec![0.0_f64; c + 1]; m + 1];
  // 0 = skip_s, 1 = skip_c, 2 = match
  let mut act = vec![vec![0u8; c + 1]; m + 1];
  for i in 1..=m {
    for j in 0..=c {
      let mut bv = dp[i - 1][j];
      let mut ba = 0u8;
      if j > 0 && dp[i][j - 1] > bv {
        bv = dp[i][j - 1];
        ba = 1;
      }
      if j > 0 && score[i - 1][j - 1] > 0.0 {
        let v = dp[i - 1][j - 1] + score[i - 1][j - 1];
        if v > bv {
          bv = v;
          ba = 2;
        }
      }
      dp[i][j] = bv;
      act[i][j] = ba;
    }
  }
  let mut out = Vec::new();
  let (mut ci, mut cj) = (m, c);
  while ci > 0 && cj > 0 {
    match act[ci][cj] {
      2 => {
        out.push((ci - 1, cj - 1));
        ci -= 1;
        cj -= 1;
      }
      1 => cj -= 1,
      _ => ci -= 1,
    }
  }
  out.reverse();
  out
}

// ---------------------------------------------------------------------------
// Charudev Shastri (Hindi, Āhnikas 1–9) cleaner & slicer
// ---------------------------------------------------------------------------

fn drop_vertical_gutter_runs(lines: &[String]) -> Vec<String> {
  static FN_START_RE: OnceLock<Regex> = OnceLock::new();
  let fn_re = re_cached(&FN_START_RE, r"^[१-९1-9]\.\s+");
  let n = lines.len();
  let mut keep = vec![true; n];
  let mut i = 0;
  while i < n {
    let s = lines[i].trim();
    let slen = s.chars().count();
    let ends_danda = s.ends_with('।') || s.ends_with('॥') || s.ends_with('?');
    if slen > 0 && slen <= 13 && !ends_danda {
      let mut j = i;
      while j < n {
        let sj = lines[j].trim();
        let sjlen = sj.chars().count();
        if sj.is_empty() || (sjlen <= 13 && !fn_re.is_match(sj)) {
          j += 1;
        } else {
          break;
        }
      }
      let nonempty: Vec<usize> = (i..j)
        .filter_map(|k| {
          let t = lines[k].trim();
          if t.is_empty() { None } else { Some(t.chars().count()) }
        })
        .collect();
      if nonempty.len() >= 5 {
        let avg = nonempty.iter().sum::<usize>() as f64 / nonempty.len() as f64;
        if avg <= 9.0 {
          for k in i..j {
            keep[k] = false;
          }
        }
      }
      i = j.max(i + 1);
    } else {
      i += 1;
    }
  }
  (0..n).filter(|&k| keep[k]).map(|k| lines[k].clone()).collect()
}

pub fn clean_charudev_lines(lines: &[String]) -> String {
  static HDR_RE: OnceLock<Regex> = OnceLock::new();
  static TRAIL_RE: OnceLock<Regex> = OnceLock::new();
  static COLO_RE: OnceLock<Regex> = OnceLock::new();
  static WS_RE: OnceLock<Regex> = OnceLock::new();

  let hdr_re = re_cached(
    &HDR_RE,
    r"^(?:\[\[\s*P?\d+\s*\]\]|[०-९\d]{1,4}\s*|['’`\s]*(?:(?:व्यां?|व्यो|व्यकि|व्य|ध्या|न्या)करण[\s\-]*म[हद]{1,2}ाभा(?:ष्य|ग्य)\S*|व्याकरण\s*महाभाष्य\S*)\s*|['’`\s]*(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|यतुर्थ|पञ्चम|पंचम|पचम|पश्चिम|षष्ठ|षष्ट|पष्ठ|पष्ट|पठ|सप्तम|संतम|अष्टम|नवम|मवम|नंवम)\s*(?:आ|मा|शा|भा|ला)?(?:ह्न|ह|द)िक[ंे\.\s]*|RVIE\s*अष्टम\s*आह्निक\s*|[.,;:!|`~*•·\-–—={}\[\]()'\x22\\/#?।॥]+)$",
  );
  let trail_re = re_cached(
    &TRAIL_RE,
    r"\s*(?:RVIE)?(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|यतुर्थ|पञ्चम|पंचम|पचम|पश्चिम|षष्ठ|षष्ट|पष्ठ|पष्ट|पठ|सप्तम|संतम|अष्टम|नवम|मवम|नंवम)\s*(?:आ|मा|शा|ला)?(?:ह्न|ह|द)िक[ंे\.\s]*$",
  );
  let colo_re = re_cached(&COLO_RE, r"(?:यहां|यहाँ).*(?:आह्निक).*(?:समाप्त हुआ)|आह्निक का अनुवाद समाप्त");
  let ws_re = re_cached(&WS_RE, r"[ \t]+");

  let filtered = drop_vertical_gutter_runs(lines);
  let mut cleaned = Vec::new();
  for raw in filtered {
    let mut s = raw
      .trim()
      .replace("<details", "&lt;details")
      .replace("</details", "&lt;/details")
      .replace("ञ्ञ", "ञ");
    if s.is_empty() || hdr_re.is_match(&s) {
      continue;
    }
    s = trail_re.replace(&s, "").trim().to_string();
    if s.is_empty() || hdr_re.is_match(&s) {
      continue;
    }
    if colo_re.is_match(&s) && s.chars().count() < 85 {
      continue;
    }
    s = ws_re.replace_all(&s, " ").trim().to_string();
    if s.chars().count() <= 2 && s.chars().filter(|c| ('\u{0900}'..='\u{097F}').contains(c)).count() < 2 {
      continue;
    }
    cleaned.push(s);
  }
  cleaned.join("\n\n").trim().to_string()
}

/// Dynamic anchor bounds for Charudev Shastri (Āhnikas 1–9), supporting both Drive-OCR & Chitrapathak-2.
struct CharudevBounds {
  paspasa_start: usize,
  paspasa_end: usize,
  sara2_range: (usize, usize),
  pratyahara_start: usize,
  pratyahara_end: usize,
  /// For ahnikas 3..=9: (ahn, n1, n2, sara_lo, sara_hi, body_lo, body_hi)
  ahnika_3_9: Vec<(u32, u32, u32, usize, usize, usize, usize)>,
}

fn find_charudev_line(lines: &[String], lo: usize, hi: usize, pats: &[&str]) -> Option<usize> {
  let end = hi.min(lines.len());
  for pat in pats {
    for i in lo..end {
      if lines[i].contains(pat) {
        return Some(i);
      }
    }
  }
  None
}

fn locate_charudev_bounds(lines: &[String]) -> CharudevBounds {
  let n = lines.len();
  let paspasa_start = find_charudev_line(lines, 0, n, &["अथ शब्दानुशासनम्", "अथेत्ययं शब्दोऽधिकारार्थः"])
    .unwrap_or(83.min(n.saturating_sub(1)));

  let sara2_lo = find_charudev_line(
    lines,
    paspasa_start + 20,
    n,
    &["द्वितीय आह्निक का संक्षिप्त सार", "द्वितीय आह्निक में प्रतिपादित", "अथ द्वितीयाह्निकम्"],
  )
  .unwrap_or(1107.min(n.saturating_sub(1)));
  let pratyahara_start = find_charudev_line(
    lines,
    sara2_lo,
    n,
    &["अथ द्वितीयाह्निकम्", "अकारस्य विवृतोपदेश आकार"],
  )
  .unwrap_or(1148.min(n.saturating_sub(1)));
  let paspasa_end = find_charudev_line(lines, paspasa_start + 20, sara2_lo, &["पस्पशा नामक प्रथम आह्निक समाप्त"])
    .map(|i| i + 1)
    .unwrap_or(sara2_lo);

  let ahn_specs: [(u32, u32, u32, &[&str], &[&str]); 7] = [
    (
      3, 1, 3,
      &["तृतीय आह्निक का संक्षिप्त सार", "तृतीय आह्निक में प्रतिपादित", "तृतीय आह्निक के प्रतिपाद्य"],
      &["कुत्वं कस्मान्न भवति", "वृद्धिरादैच् ॥ (१।१।१)", "वृद्धिरादैच्"],
    ),
    (
      4, 4, 10,
      &["चतुर्थ आह्निक में प्रतिपादित", "चतुर्थ आह्निक का संक्षिप्त सार", "चतुर्थ आह्निक के प्रतिपाद्य"],
      &["धातुग्रहणं किमर्थम्", "न धातुलोप आर्धधातुके"],
    ),
    (
      5, 11, 26,
      &["पञ्चम आह्निक के प्रतिपाद्य", "पञ्चम आह्निक में प्रतिपादित", "पञ्चम आह्निक का संक्षिप्त सार", "पंचम आह्निक"],
      &["किमर्थमीदादीनां", "किमर्थम् ईदादीनां", "ईदूदेद् द्विवचनं प्रगृह्यम्"],
    ),
    (
      6, 27, 44,
      &["षष्ठ आह्निक में प्रतिपाद्य", "षष्ठ आह्निक में प्रतिपादित", "षष्ठ आह्निक का संक्षिप्त सार", "षष्ठ आह्निक के प्रतिपाद्य"],
      &["सर्वादीनीति कोऽयं समासः", "सर्वादीनीति को ऽयं समासः", "सर्वादीनि सर्वनामानि"],
    ),
    (
      7, 45, 55,
      &["सप्तम आह्निक में प्रतिपादित", "सप्तम आह्निक का संक्षिप्त सार", "सप्तम आह्निक के प्रतिपाद्य"],
      &["किमियं वाक्यस्य सम्प्रसारणसंज्ञा", "किमियं वाक्यस्य संप्रसारणसंज्ञा", "इग्यणः सम्प्रसारणम्"],
    ),
    (
      8, 56, 59,
      &["अष्टम आह्निक में प्रतिपादित", "अष्टम आह्निक का संक्षिप्त सार", "अष्टम आह्निक के प्रतिपाद्य"],
      &["वत्करणं किमर्थम्", "स्थानिवदादेशो ऽनल्विधौ", "स्थानिवदादेशोऽनल्विधौ"],
    ),
    (
      9, 60, 75,
      &["नवम आह्निक में प्रतिपादित", "नवम आह्निक का संक्षिप्त सार", "नवम आह्निक के प्रतिपाद्य"],
      &["अर्थस्य संज्ञा कर्तव्या", "अदर्शनं लोपः"],
    ),
  ];

  // Locate each ahnika's sara start and body start monotonically
  let mut cursor = pratyahara_start + 50;
  let mut raw_anchors: Vec<(u32, u32, u32, usize, usize)> = Vec::with_capacity(7);
  for &(ahn, n1, n2, sara_pats, body_pats) in &ahn_specs {
    let s_lo = find_charudev_line(lines, cursor, n, sara_pats);
    let b_search_lo = s_lo.map(|x| x + 2).unwrap_or(cursor);
    let b_hit = find_charudev_line(lines, b_search_lo, n, body_pats).unwrap_or(b_search_lo);
    // Back up 1-3 lines to include the sūtra heading line right before the first bhāṣya question
    let mut b_lo = b_hit;
    for back in 1..=3 {
      if b_hit >= back && b_hit - back >= b_search_lo {
        let prev = lines[b_hit - back].trim();
        if !prev.is_empty() && prev.chars().count() < 80 && (prev.contains('१') || prev.contains('1') || prev.contains("॥")) {
          b_lo = b_hit - back;
        }
      }
    }
    let sara_start = s_lo.unwrap_or(b_lo);
    raw_anchors.push((ahn, n1, n2, sara_start, b_lo));
    cursor = (b_hit + 20).min(n);
  }

  let pratyahara_end = raw_anchors.first().map(|a| a.3).unwrap_or(n);
  let mut ahnika_3_9 = Vec::with_capacity(7);
  for idx in 0..raw_anchors.len() {
    let (ahn, n1, n2, s_lo, b_lo) = raw_anchors[idx];
    let body_hi = if idx + 1 < raw_anchors.len() {
      raw_anchors[idx + 1].3
    } else {
      n
    };
    ahnika_3_9.push((ahn, n1, n2, s_lo, b_lo, b_lo, body_hi));
  }

  CharudevBounds {
    paspasa_start,
    paspasa_end,
    sara2_range: (sara2_lo, pratyahara_start),
    pratyahara_start,
    pratyahara_end,
    ahnika_3_9,
  }
}

fn extract_charudev_data(
  charu_path: &Path,
  sdata: &[SutraEntry],
  bhashya: &HashMap<String, String>,
) -> Result<(Vec<String>, HashMap<u32, String>, HashMap<String, String>, usize, usize)> {
  let raw_lines: Vec<String> = fs::read_to_string(charu_path)?.lines().map(|s| s.to_string()).collect();
  let cb = locate_charudev_bounds(&raw_lines);
  let mut ahnika_saras: HashMap<u32, String> = HashMap::new();
  if cb.sara2_range.0 < cb.sara2_range.1 {
    let s2 = clean_charudev_lines(&raw_lines[cb.sara2_range.0..cb.sara2_range.1]);
    if !s2.is_empty() {
      ahnika_saras.insert(2, s2);
    }
  }

  let s11: Vec<(u32, String)> = sdata
    .iter()
    .filter(|d| d.a == 1 && d.p == 1 && bhashya.get(&d.id).map(|v| !v.trim().is_empty()).unwrap_or(false))
    .map(|d| (d.n, d.text.clone()))
    .collect();

  static CITE_RE: OnceLock<Regex> = OnceLock::new();
  let cite_re = re_cached(&CITE_RE, r"[।|॥\(]\s*1\s*[।|॥,\.\-]\s*1\s*[।|॥,\.\-]\s*(\d{1,2})\s*[।|॥\)]");

  let mut sutra_map: HashMap<String, String> = HashMap::new();
  let mut total_expected = 0usize;
  let mut total_matched = 0usize;

  for &(ahn, n1, n2, s1, s2, l1, l2) in &cb.ahnika_3_9 {
    let mut sara_raw: Vec<String> = if s1 < s2 { raw_lines[s1..s2.min(raw_lines.len())].to_vec() } else { Vec::new() };
    let navam_marker = "नवम आह्निक में प्रतिपादित विषय का संक्षिप्त सार";
    if ahn == 9 {
      if let Some(first) = sara_raw.first_mut() {
        if let Some(pos) = first.find(navam_marker) {
          *first = first[pos..].to_string();
        }
      }
    }
    let sara = clean_charudev_lines(&sara_raw);
    if !sara.is_empty() {
      ahnika_saras.insert(ahn, sara);
    }

    let expected: Vec<(u32, String)> = s11.iter().filter(|(n, _)| *n >= n1 && *n <= n2).cloned().collect();
    total_expected += expected.len();
    let mut sub_lines: Vec<String> = if l1 < l2 { raw_lines[l1..l2.min(raw_lines.len())].to_vec() } else { Vec::new() };
    if ahn == 8 {
      if let Some(last) = sub_lines.last_mut() {
        if let Some(pos) = last.find(navam_marker) {
          *last = last[..pos].trim().to_string();
        }
      }
    }

    struct CCand {
      idx: usize,
      s: String,
      dev: String,
      cn: Option<u32>,
    }
    let mut cands = Vec::new();
    for (idx, raw) in sub_lines.iter().enumerate() {
      let s = raw.trim();
      if s.is_empty() || s.chars().count() > 135 {
        continue;
      }
      let s_num = dev_digits_to_ascii(s);
      let cn = cite_re.captures(&s_num).and_then(|c| c[1].parse::<u32>().ok());
      let dev = norm_dev_only(s);
      if cn.is_some() || (dev.chars().count() >= 3 && s.chars().count() < 60) {
        cands.push(CCand { idx, s: s.to_string(), dev, cn });
      }
    }

    let m = expected.len();
    let c = cands.len();
    let mut score = vec![vec![-1e9_f64; c]; m];
    for (i, (n, stext)) in expected.iter().enumerate() {
      let nd = norm_dev_only(stext);
      let nd_len = nd.chars().count();
      for (j, cand) in cands.iter().enumerate() {
        let mut sc = 0.0_f64;
        let mut exact_num = false;
        let mut near_num = false;
        if let Some(cn) = cand.cn {
          if cn == *n {
            sc += 1.6;
            exact_num = true;
          } else if *n == 17 && cn == 18 {
            sc += 1.5;
            exact_num = true;
          } else if cn.abs_diff(*n) <= 2 {
            sc += 0.35;
            near_num = true;
          }
        }
        let mut r = 0.0_f64;
        if !cand.dev.is_empty() && !nd.is_empty() {
          let pref: String = cand.dev.chars().take(nd_len + 8).collect();
          r = seq_ratio(&nd, &pref);
          if cand.dev.contains(&nd) || (cand.dev.chars().count() >= 5 && nd.contains(&cand.dev)) {
            r = r.max(0.96);
          }
        }
        sc += r * 1.3;
        if exact_num || (r >= 0.78 && cand.s.chars().count() < 65) || (near_num && r >= 0.55) {
          score[i][j] = sc;
        }
      }
    }

    let matched_pairs = solve_monotonic_match_dp(&score);
    total_matched += matched_pairs.len();
    for k in 0..matched_pairs.len() {
      let (ei, cj) = matched_pairs[k];
      let start_idx = cands[cj].idx;
      let end_idx = if k + 1 < matched_pairs.len() {
        cands[matched_pairs[k + 1].1].idx
      } else {
        sub_lines.len()
      };
      if start_idx + 1 < end_idx {
        let cleaned = clean_charudev_lines(&sub_lines[start_idx + 1..end_idx]);
        if !cleaned.is_empty() {
          sutra_map.insert(format!("1.1.{}", expected[ei].0), cleaned);
        }
      }
    }
  }

  Ok((raw_lines, ahnika_saras, sutra_map, total_matched, total_expected))
}

// ---------------------------------------------------------------------------
// Alignment engines (pure Rust DP)
// ---------------------------------------------------------------------------

pub fn split_sanskrit_sentences(text: &str) -> Vec<String> {
  if text.trim().is_empty() {
    return Vec::new();
  }
  static PAREN_RE: OnceLock<Regex> = OnceLock::new();
  let mut masks: Vec<(String, String)> = Vec::new();
  let masked = re_cached(&PAREN_RE, r"\([^()]*\)")
    .replace_all(text.trim(), |caps: &regex::Captures| {
      let k = format!("§§P{}§§", masks.len());
      masks.push((k.clone(), caps[0].to_string()));
      k
    })
    .into_owned();
  // Split after । ॥ ? followed by whitespace
  let mut parts: Vec<String> = Vec::new();
  let mut cur = String::new();
  let chars: Vec<char> = masked.chars().collect();
  let mut i = 0;
  while i < chars.len() {
    let ch = chars[i];
    cur.push(ch);
    if matches!(ch, '।' | '॥' | '?') && i + 1 < chars.len() && chars[i + 1].is_whitespace() {
      parts.push(cur.trim().to_string());
      cur.clear();
      while i + 1 < chars.len() && chars[i + 1].is_whitespace() {
        i += 1;
      }
    }
    i += 1;
  }
  if !cur.trim().is_empty() {
    parts.push(cur.trim().to_string());
  }
  for p in &mut parts {
    for (k, v) in &masks {
      if p.contains(k) {
        *p = p.replace(k, v);
      }
    }
  }
  parts.into_iter().filter(|s| !s.is_empty()).collect()
}

pub fn split_bhashya_to_indike_sections(bhashya_text: &str, indike_sa_sections: &[String]) -> Vec<String> {
  let k = indike_sa_sections.len();
  if k <= 1 {
    return vec![bhashya_text.trim().to_string()];
  }
  let sents = split_sanskrit_sentences(bhashya_text);
  let n = sents.len();
  if n <= k {
    return (0..k)
      .map(|i| {
        let lo = (i * n) / k;
        let hi = ((i + 1) * n) / k;
        if hi > lo { sents[lo..hi].join(" ") } else { String::new() }
      })
      .collect();
  }

  let sent_norms: Vec<String> = sents.iter().map(|s| norm_dev_only(s)).collect();
  let win_norms: Vec<String> = (0..n)
    .map(|i| sent_norms[i..(i + 4).min(n)].concat().chars().take(120).collect())
    .collect();
  let sec_norms: Vec<String> = indike_sa_sections
    .iter()
    .map(|s| norm_iast_to_dev_letters(s).chars().take(100).collect())
    .collect();
  let sec_lens: Vec<usize> = indike_sa_sections
    .iter()
    .map(|s| norm_iast_to_dev_letters(s).chars().count().max(1))
    .collect();
  let total_sec: usize = sec_lens.iter().sum::<usize>().max(1);
  let mut cum_ratios = Vec::with_capacity(k);
  let mut acc = 0usize;
  for &ln in &sec_lens {
    cum_ratios.push(acc as f64 / total_sec as f64);
    acc += ln;
  }

  let mut sent_cum = vec![0usize; n + 1];
  for (i, sn) in sent_norms.iter().enumerate() {
    sent_cum[i + 1] = sent_cum[i] + sn.chars().count().max(1);
  }
  let total_sent = sent_cum[n].max(1) as f64;

  let mut prev_dp: HashMap<usize, f64> = HashMap::new();
  prev_dp.insert(0, 0.0);
  let mut back: Vec<HashMap<usize, usize>> = vec![HashMap::new(); k];

  for i in 1..k {
    let mut cur_dp: HashMap<usize, f64> = HashMap::new();
    let j_min = i;
    let j_max = n - (k - i);
    for j in j_min..=j_max {
      let sim = opening_similarity(&sec_norms[i], &win_norms[j]);
      let pos_r = sent_cum[j] as f64 / total_sent;
      let bscore = sim - (pos_r - cum_ratios[i]).abs() * 0.35;
      let mut best_v = -1e9_f64;
      let mut best_p = 0usize;
      for (&pj, &pv) in &prev_dp {
        if pj < j {
          let val = pv + bscore;
          if val > best_v {
            best_v = val;
            best_p = pj;
          }
        }
      }
      cur_dp.insert(j, best_v);
      back[i].insert(j, best_p);
    }
    prev_dp = cur_dp;
  }

  let best_last = prev_dp
    .iter()
    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
    .map(|(&j, _)| j)
    .unwrap_or(n - 1);
  let mut bounds = vec![0usize; k];
  bounds[k - 1] = best_last;
  for i in (2..k).rev() {
    bounds[i - 1] = *back[i].get(&bounds[i]).unwrap_or(&0);
  }
  bounds[0] = 0;

  let mut chunks: Vec<String> = (0..k)
    .map(|i| {
      let lo = bounds[i];
      let hi = if i + 1 < k { bounds[i + 1] } else { n };
      sents[lo..hi].join(" ").trim().to_string()
    })
    .collect();

  static TRAIL_LABEL_RE: OnceLock<Regex> = OnceLock::new();
  let trail_re = re_cached(&TRAIL_LABEL_RE, r"(\s*(?:\([^()]{3,65}(?:अधिकरणम्|भाष्यम्|वार्तिकम्|सूत्रम्)[^()]*\)\s*)+)$");
  for i in 0..(k - 1) {
    if let Some(m) = trail_re.find(&chunks[i]) {
      let prefix = chunks[i][..m.start()].trim().to_string();
      if !prefix.is_empty() {
        let label = m.as_str().trim().to_string();
        chunks[i] = prefix;
        chunks[i + 1] = format!("{label} {}", chunks[i + 1]);
      }
    }
  }
  chunks
}

pub fn split_subrahmanya_to_sections(sub_body: &str, dev_sections: &[String]) -> Vec<String> {
  let k = dev_sections.len();
  if k == 0 {
    return Vec::new();
  }
  if sub_body.trim().is_empty() || k == 1 {
    let mut out = vec![String::new(); k];
    out[0] = sub_body.trim().to_string();
    return out;
  }
  let paras: Vec<&str> = sub_body.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect();
  let n = paras.len();
  if n <= k {
    let mut out = vec![String::new(); k];
    for (i, p) in paras.iter().enumerate() {
      out[i.min(k - 1)] = (*p).to_string();
    }
    return out;
  }

  let sec_norms: Vec<String> = dev_sections.iter().map(|s| norm_dev_only(s)).collect();
  let sec_grams: Vec<HashSet<String>> = sec_norms.iter().map(|sn| char_ngrams(sn, 5)).collect();
  let sec_lens: Vec<usize> = sec_norms.iter().map(|sn| sn.chars().count().max(1)).collect();
  let tot_sec = sec_lens.iter().sum::<usize>().max(1) as f64;
  let mut sec_mids = Vec::with_capacity(k);
  let mut acc = 0usize;
  for &ln in &sec_lens {
    sec_mids.push((acc as f64 + 0.5 * ln as f64) / tot_sec);
    acc += ln;
  }

  let mut para_aff = Vec::with_capacity(n);
  let mut para_cum = vec![0usize; n + 1];
  for (i, p) in paras.iter().enumerate() {
    para_cum[i + 1] = para_cum[i] + p.chars().count().max(1);
    let dn = norm_dev_only(p);
    if dn.chars().count() >= 8 {
      let pg = char_ngrams(&dn, 5);
      let plen = pg.len().max(1) as f64;
      para_aff.push(sec_grams.iter().map(|sg| pg.intersection(sg).count() as f64 / plen).collect());
    } else {
      para_aff.push(vec![0.0_f64; k]);
    }
  }
  let tot_para = para_cum[n].max(1) as f64;

  let mut dp = vec![vec![-1e9_f64; k]; n];
  let mut back = vec![vec![0usize; k]; n];
  dp[0][0] = para_aff[0][0];
  for i in 1..n {
    let pos_r = para_cum[i] as f64 / tot_para;
    for s in 0..k {
      let emit = para_aff[i][s] - 0.08 * (pos_r - sec_mids[s]).abs();
      let mut best_v = dp[i - 1][s] + emit;
      let mut best_prev = s;
      if s > 0 && dp[i - 1][s - 1] + emit > best_v {
        best_v = dp[i - 1][s - 1] + emit;
        best_prev = s - 1;
      }
      if s >= 2 {
        for ps in 0..(s - 1) {
          let v = dp[i - 1][ps] + emit - 0.15 * ((s - ps - 1) as f64);
          if v > best_v {
            best_v = v;
            best_prev = ps;
          }
        }
      }
      dp[i][s] = best_v;
      back[i][s] = best_prev;
    }
  }

  let end_s = (0..k)
    .max_by(|&a, &b| dp[n - 1][a].partial_cmp(&dp[n - 1][b]).unwrap_or(std::cmp::Ordering::Equal))
    .unwrap_or(0);
  let mut assign = vec![0usize; n];
  assign[n - 1] = end_s;
  for i in (1..n).rev() {
    assign[i - 1] = back[i][assign[i]];
  }
  let mut grouped: Vec<Vec<&str>> = vec![Vec::new(); k];
  for (i, &s) in assign.iter().enumerate() {
    grouped[s].push(paras[i]);
  }
  grouped.into_iter().map(|g| g.join("\n\n").trim().to_string()).collect()
}

fn align_chunks_assignment(chunks: &[AhnikaChunk], cluster_texts: &[String]) -> Vec<usize> {
  let k = cluster_texts.len();
  let n = chunks.len();
  if n == 0 || k <= 1 {
    return vec![0; n];
  }
  let cl_grams: Vec<HashSet<String>> = cluster_texts.iter().map(|t| char_ngrams(&norm_dev_only(t), 5)).collect();
  let aff: Vec<Vec<f64>> = chunks
    .iter()
    .map(|c| {
      let bg = char_ngrams(&norm_dev_only(&c.bhashya), 5);
      if bg.is_empty() {
        vec![0.0; k]
      } else {
        let bl = bg.len() as f64;
        cl_grams.iter().map(|cg| bg.intersection(cg).count() as f64 / bl).collect()
      }
    })
    .collect();
  let mut dp = vec![vec![-1e9_f64; k]; n];
  let mut back = vec![vec![0usize; k]; n];
  dp[0][0] = aff[0][0];
  for i in 1..n {
    for s in 0..k {
      let emit = aff[i][s];
      let mut best_v = dp[i - 1][s] + emit;
      let mut best_prev = s;
      if s > 0 && dp[i - 1][s - 1] + emit > best_v {
        best_v = dp[i - 1][s - 1] + emit;
        best_prev = s - 1;
      }
      if s >= 2 {
        for ps in 0..(s - 1) {
          let v = dp[i - 1][ps] + emit - 0.1 * ((s - ps - 1) as f64);
          if v > best_v {
            best_v = v;
            best_prev = ps;
          }
        }
      }
      dp[i][s] = best_v;
      back[i][s] = best_prev;
    }
  }
  let end_s = (0..k)
    .max_by(|&a, &b| dp[n - 1][a].partial_cmp(&dp[n - 1][b]).unwrap_or(std::cmp::Ordering::Equal))
    .unwrap_or(0);
  let mut assign = vec![0usize; n];
  assign[n - 1] = end_s;
  for i in (1..n).rev() {
    assign[i - 1] = back[i][assign[i]];
  }
  assign
}

fn align_chunks_kn_and_mula(chunks: &[AhnikaChunk], cluster_texts: &[String]) -> (Vec<(String, String)>, Vec<String>) {
  let k = cluster_texts.len();
  if k == 0 {
    return (Vec::new(), Vec::new());
  }
  if chunks.is_empty() {
    return (vec![(String::new(), String::new()); k], vec![String::new(); k]);
  }
  let assign = align_chunks_assignment(chunks, cluster_texts);
  let mut kn = Vec::with_capacity(k);
  let mut mula = Vec::with_capacity(k);
  for s in 0..k {
    let mut pr = Vec::new();
    let mut ud = Vec::new();
    let mut bh = Vec::new();
    for (i, &a) in assign.iter().enumerate() {
      if a == s {
        let p = clean_commentary_chunk(&chunks[i].pradeep);
        let u = clean_commentary_chunk(&chunks[i].uddyot);
        let b = clean_bhashya_mula(&chunks[i].bhashya);
        if !p.is_empty() { pr.push(p); }
        if !u.is_empty() { ud.push(u); }
        if !b.is_empty() { bh.push(b); }
      }
    }
    kn.push((pr.join("\n\n"), ud.join("\n\n")));
    mula.push(bh.join("\n\n"));
  }
  (kn, mula)
}

fn split_english_by_sanskrit_sections(en_text: &str, sa_sections: &[String]) -> Vec<String> {
  let k = sa_sections.len();
  if k == 0 {
    return Vec::new();
  }
  if en_text.trim().is_empty() || k == 1 {
    let mut out = vec![String::new(); k];
    out[0] = en_text.trim().to_string();
    return out;
  }
  let mut lines: Vec<String> = en_text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
  if lines.len() < k {
    static SENT_RE: OnceLock<Regex> = OnceLock::new();
    let mut tmp = Vec::new();
    let mut last = 0usize;
    for m in re_cached(&SENT_RE, r"[.!?]\s+").find_iter(en_text.trim()) {
      let cut = m.start() + 1;
      tmp.push(en_text.trim()[last..cut].trim().to_string());
      last = m.end();
    }
    if last < en_text.trim().len() {
      tmp.push(en_text.trim()[last..].trim().to_string());
    }
    lines = tmp.into_iter().filter(|s| !s.is_empty()).collect();
  }
  let n = lines.len();
  if n <= k {
    let mut out = vec![String::new(); k];
    for (i, l) in lines.into_iter().enumerate() {
      out[i.min(k - 1)] = l;
    }
    return out;
  }

  let sa_lens: Vec<usize> = sa_sections.iter().map(|s| norm_dev_only(s).chars().count().max(1)).collect();
  let tot_sa = sa_lens.iter().sum::<usize>().max(1) as f64;
  let mut sa_mids = Vec::with_capacity(k);
  let mut acc = 0usize;
  for &ln in &sa_lens {
    sa_mids.push((acc as f64 + 0.5 * ln as f64) / tot_sa);
    acc += ln;
  }

  static GLOSS_RE: OnceLock<Regex> = OnceLock::new();
  let gloss_re = re_cached(&GLOSS_RE, r"(?s)\+\+\+\(.*?\)\+\+\+");
  let sa_stems: Vec<HashSet<String>> = sa_sections
    .iter()
    .map(|s| {
      let clean = gloss_re.replace_all(s, " ");
      let iast = transliterate(&clean, Scheme::Devanagari, Scheme::Iast).to_lowercase();
      iast
        .split_whitespace()
        .filter_map(|w| {
          let a: String = w.chars().filter(|c| c.is_ascii_lowercase()).collect();
          if a.len() >= 4 { Some(a[..a.len().min(5)].to_string()) } else { None }
        })
        .collect()
    })
    .collect();

  let mut line_cum = vec![0usize; n + 1];
  for (i, ln) in lines.iter().enumerate() {
    line_cum[i + 1] = line_cum[i] + ln.chars().count().max(1);
  }
  let tot_en = line_cum[n].max(1) as f64;

  let mut dp = vec![vec![-1e9_f64; k]; n];
  let mut back = vec![vec![0usize; k]; n];
  dp[0][0] = 0.0;
  for i in 1..n {
    let pos_r = line_cum[i] as f64 / tot_en;
    let en_stems: HashSet<String> = lines[i]
      .to_lowercase()
      .split_whitespace()
      .filter_map(|w| {
        let a: String = w.chars().filter(|c| c.is_ascii_lowercase()).collect();
        if a.len() >= 4 { Some(a[..a.len().min(5)].to_string()) } else { None }
      })
      .collect();
    for s in 0..k {
      let ov = if en_stems.is_empty() {
        0.0
      } else {
        en_stems.intersection(&sa_stems[s]).count() as f64 / en_stems.len() as f64
      };
      let emit = ov * 0.6 - (pos_r - sa_mids[s]).abs() * 0.5;
      let mut best_v = dp[i - 1][s] + emit;
      let mut best_prev = s;
      if s > 0 && dp[i - 1][s - 1] + emit > best_v {
        best_v = dp[i - 1][s - 1] + emit;
        best_prev = s - 1;
      }
      dp[i][s] = best_v;
      back[i][s] = best_prev;
    }
  }

  let end_s = (0..k)
    .max_by(|&a, &b| dp[n - 1][a].partial_cmp(&dp[n - 1][b]).unwrap_or(std::cmp::Ordering::Equal))
    .unwrap_or(0);
  let mut assign = vec![0usize; n];
  assign[n - 1] = end_s;
  for i in (1..n).rev() {
    assign[i - 1] = back[i][assign[i]];
  }
  let mut grouped: Vec<Vec<String>> = vec![Vec::new(); k];
  for (i, &s) in assign.iter().enumerate() {
    grouped[s].push(lines[i].clone());
  }
  grouped.into_iter().map(|g| g.join("\n\n").trim().to_string()).collect()
}

// ---------------------------------------------------------------------------
// Loaders (ashtadhyayi.com JSON + Pramāṇa JSON)
// ---------------------------------------------------------------------------

fn load_sutra_data(data_dir: &Path) -> Result<(Vec<SutraEntry>, HashMap<String, String>)> {
  let sdata_v: Value = serde_json::from_str(&fs::read_to_string(data_dir.join("sutraani/data.txt"))?)?;
  let mut sdata = Vec::new();
  if let Some(arr) = sdata_v.get("data").and_then(|v| v.as_array()) {
    for d in arr {
      let id = d.get("i").and_then(|v| v.as_str()).unwrap_or("").to_string();
      let a = d.get("a").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(0);
      let p = d.get("p").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(0);
      let n = d.get("n").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(0);
      let text = d.get("s").and_then(|v| v.as_str()).unwrap_or("").to_string();
      sdata.push(SutraEntry { id, a, p, n, text });
    }
  }
  let bhashya: HashMap<String, String> =
    serde_json::from_str(&fs::read_to_string(data_dir.join("sutraani/bhashya.txt"))?)?;
  Ok((sdata, bhashya))
}

fn load_ahnika_chunks(path: &Path) -> Result<Vec<AhnikaChunk>> {
  let v: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
  let mut out = Vec::new();
  if let Some(arr) = v.get("data").and_then(|x| x.as_array()) {
    for it in arr {
      let aid = it.get("adhikarana_id").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
      let bhashya = it.get("bhashya").and_then(|x| x.as_str()).unwrap_or("").to_string();
      let pradeep = it.get("pradeep").and_then(|x| x.as_str()).unwrap_or("").to_string();
      let uddyot = it.get("uddyot").and_then(|x| x.as_str()).unwrap_or("").to_string();
      out.push(AhnikaChunk { adhikarana_id: aid, bhashya, pradeep, uddyot });
    }
  }
  Ok(out)
}

fn load_indike_pair(
  sa_json_path: &Path,
  en_json_path: &Path,
) -> Result<(HashMap<String, String>, HashMap<String, String>, HashMap<String, Vec<IndikeEntry>>)> {
  let sa_v: Value = serde_json::from_str(&fs::read_to_string(sa_json_path)?)?;
  let en_v: Value = serde_json::from_str(&fs::read_to_string(en_json_path)?)?;

  let mut sa_by_loc = HashMap::new();
  if let Some(arr) = sa_v.get("passages").and_then(|x| x.as_array()) {
    for p in arr {
      if let (Some(loc), Some(txt)) = (p.get("loc").and_then(|x| x.as_str()), p.get("text").and_then(|x| x.as_str())) {
        if !txt.trim().is_empty() {
          sa_by_loc.insert(loc.to_string(), txt.trim().to_string());
        }
      }
    }
  }
  let mut en_by_loc = HashMap::new();
  if let Some(arr) = en_v.get("passages").and_then(|x| x.as_array()) {
    for p in arr {
      if let (Some(loc), Some(txt)) = (p.get("loc").and_then(|x| x.as_str()), p.get("text").and_then(|x| x.as_str())) {
        if !txt.trim().is_empty() {
          en_by_loc.insert(loc.to_string(), txt.trim().to_string());
        }
      }
    }
  }

  let mut sa_keys: Vec<String> = sa_by_loc.keys().cloned().collect();
  sa_keys.sort_by_key(|k| natural_loc_key(k));
  let mut en_keys: Vec<String> = en_by_loc.keys().cloned().collect();
  en_keys.sort_by_key(|k| natural_loc_key(k));

  let mut sa_by_sutra: HashMap<String, Vec<String>> = HashMap::new();
  let mut en_by_sutra: HashMap<String, Vec<String>> = HashMap::new();
  for loc in &sa_keys {
    let parts: Vec<&str> = loc.split('.').collect();
    if parts.len() >= 3 && parts[0].chars().all(|c| c.is_ascii_digit()) && parts[0] != "0" {
      sa_by_sutra.entry(format!("{}.{}.{}", parts[0], parts[1], parts[2])).or_default().push(loc.clone());
    }
  }
  for loc in &en_keys {
    let parts: Vec<&str> = loc.split('.').collect();
    if parts.len() >= 3 && parts[0].chars().all(|c| c.is_ascii_digit()) && parts[0] != "0" {
      en_by_sutra.entry(format!("{}.{}.{}", parts[0], parts[1], parts[2])).or_default().push(loc.clone());
    }
  }

  let mut all_skeys: HashSet<String> = sa_by_sutra.keys().cloned().collect();
  all_skeys.extend(en_by_sutra.keys().cloned());
  let mut sorted_skeys: Vec<String> = all_skeys.into_iter().collect();
  sorted_skeys.sort_by_key(|k| natural_loc_key(k));

  let mut paired: HashMap<String, Vec<IndikeEntry>> = HashMap::new();
  for sk in sorted_skeys {
    let sa_locs = sa_by_sutra.get(&sk).cloned().unwrap_or_default();
    let en_locs = en_by_sutra.get(&sk).cloned().unwrap_or_default();
    if en_locs.is_empty() {
      continue;
    }
    let mut merged_en: Vec<(String, String)> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    for loc in &en_locs {
      if used.contains(loc) {
        continue;
      }
      let parent = loc.rsplit_once('.').map(|(p, _)| p.to_string()).unwrap_or_default();
      if !sa_by_loc.contains_key(loc) && sa_by_loc.contains_key(&parent) && !en_by_loc.contains_key(&parent) {
        let pref = format!("{parent}.");
        let sibs: Vec<&String> = en_locs.iter().filter(|l| l.starts_with(&pref)).collect();
        let joined = sibs.iter().filter_map(|l| en_by_loc.get(*l).cloned()).collect::<Vec<_>>().join("\n\n");
        for l in sibs { used.insert(l.clone()); }
        merged_en.push((parent, joined));
      } else {
        used.insert(loc.clone());
        merged_en.push((loc.clone(), en_by_loc.get(loc).cloned().unwrap_or_default()));
      }
    }
    let entries: Vec<IndikeEntry> = merged_en
      .into_iter()
      .map(|(loc, en_text)| {
        let sa_text = if let Some(t) = sa_by_loc.get(&loc) {
          t.clone()
        } else {
          let pref = format!("{loc}.");
          sa_locs
            .iter()
            .filter(|l| l.starts_with(&pref))
            .filter_map(|l| sa_by_loc.get(l).cloned())
            .collect::<Vec<_>>()
            .join("\n\n")
        };
        IndikeEntry { loc, sa_text, en_text }
      })
      .collect();

    let parts: Vec<&str> = sk.split('.').collect();
    if parts.len() == 3 && parts[2].contains('-') {
      if let Some((lo_s, _)) = parts[2].split_once('-') {
        let first_key = format!("{}.{}.{}", parts[0], parts[1], lo_s);
        paired.entry(first_key).or_insert_with(|| entries.clone());
      }
    }
    paired.insert(sk, entries);
  }
  Ok((sa_by_loc, en_by_loc, paired))
}

// ---------------------------------------------------------------------------
// Builders (Root Index, Paspaśā, Pratyāhāra, Adhyāyas 1–8)
// ---------------------------------------------------------------------------

fn strip_vipra_to_mula(vp: &str) -> String {
  static GLOSS_RE: OnceLock<Regex> = OnceLock::new();
  static BOLD_RE: OnceLock<Regex> = OnceLock::new();
  static BULLET_RE: OnceLock<Regex> = OnceLock::new();
  static QUOTE_RE: OnceLock<Regex> = OnceLock::new();
  static WS_RE: OnceLock<Regex> = OnceLock::new();
  let s = re_cached(&GLOSS_RE, r"(?s)\+\+\+\(.*?\)\+\+\+").replace_all(vp, "");
  let s = re_cached(&BOLD_RE, r"\*\*([^*]+)\*\*").replace_all(&s, "$1");
  let s = re_cached(&BULLET_RE, r"(?m)^\s*[-*]\s+").replace_all(&s, "");
  let s = re_cached(&QUOTE_RE, r"(?m)^\s*>\s?").replace_all(&s, "");
  re_cached(&WS_RE, r"[ \t]+").replace_all(&s, " ").trim().to_string()
}

fn build_root_index(sarva_dir: &Path, gemini_attr_raw: &str) -> Result<()> {
  let gemini_attr = gemini_attr_raw.replace(
    "\n</details>",
    " Covers Paspaśāhnika, Pratyāhārāhnika, and Adhyāyas 1–3 & 5–8 (Adhyāya 4 is currently absent on Pramāṇa).\n</details>",
  );
  let mula_attr = render_details(
    "मूलम् (अष्टाध्यायी-जालस्थानम्) - विस्तारः (द्रष्टुं नोद्यम्)",
    "Vyākaraṇa-Mahābhāṣya Sanskrit text across all 8 Adhyāyas (1,702 commented sūtras), plus Kaiyaṭa's *Pradīpa* and Nāgeśa's *Uddyota* for Āhnikas 1–2, sourced from [ashtadhyayi.com](https://ashtadhyayi.com/) open data (`aShTAdhyAyI-com-data`).",
    false,
  );
  let sub_attr = render_details(
    "Subrahmanya Sastri - विस्तारः (द्रष्टुं नोद्यम्)",
    "P. S. Subrahmanya Sastri, *Lectures on Patañjali's Mahābhāṣya*, Vols. I–VI (Āhnikas 1–28, covering Paspaśāhnika, Pratyāhārāhnika, and Adhyāyas 1–2), Annamalai University / Tiruchirapalli / Thiruvaiyaru, 1944–1962 (from the sister folder `../subrahmaNya-shAstrI/`).",
    false,
  );
  let charu_attr = render_details(
    &format!("{CHARUDEV_SUMMARY_TITLE} - विस्तारः (द्रष्टुं नोद्यम्)"),
    "चारुदेव शास्त्री, *व्याकरण-महाभाष्य (प्रथम नवाह्निक): हिन्दी अनुवाद तथा विवरण*, मोतीलाल बनारसीदास, दिल्ली, १९६८ / १९८८ (covering Āhnikas 1–9: Paspaśāhnika, Pratyāhārāhnika, and Adhyāya 1 Pāda 1; from `../Ahnika_1-9_Charudev Shastri.pdf.txt`).",
    false,
  );
  let md = format!(
    "+++\ntitle = \"+सर्व-प्रस्तुतिः\"\nunicode_script = \"devanagari\"\n+++\n\n{}\n",
    [mula_attr, sub_attr, charu_attr, gemini_attr].join("\n\n")
  );
  fs::write(sarva_dir.join("_index.md"), md)?;
  Ok(())
}

fn build_paspasa(
  cfg: &BuildConfig,
  en_by_loc: &HashMap<String, String>,
  vol1: &[String],
  charu_lines: &[String],
) -> Result<()> {
  let src_dir = Path::new(&cfg.backup_dir).join("01_paspashAhnikam");
  let dst_dir = Path::new(&cfg.sarva_dir).join("01_paspashAhnikam");
  fs::create_dir_all(&dst_dir)?;

  let all_chunks = load_ahnika_chunks(&Path::new(&cfg.ashtadhyayi_data_dir).join("mahabhashyam/1.txt"))?;
  let mut chunks_by_adh: HashMap<u32, Vec<AhnikaChunk>> = HashMap::new();
  for ch in all_chunks {
    chunks_by_adh.entry(ch.adhikarana_id).or_default().push(ch);
  }

  let v1b = locate_vol1_bounds(vol1);
  let paspasa_intro = clean_subrahmanya_lines(&vol1[(v1b.paspasa_start + 1).min(v1b.paspasa_first_sec)..v1b.paspasa_first_sec]);
  let idx_md = format!(
    "+++\ntitle = \"+०१ पस्पशाह्निकम्\"\nunicode_script = \"devanagari\"\n+++\n\n{}\n",
    render_details("सर्वा अवतारिकाः", &render_details("Subrahmanya Sastri - अवतारिका", &paspasa_intro, false), false)
  );
  fs::write(dst_dir.join("_index.md"), idx_md)?;

  // Dynamic monotonic anchors for all 12 adhikaraṇas inside vol1[paspasa_first_sec..pratyahara_start]
  let sub_anchors = find_monotonic_anchors(
    vol1,
    v1b.paspasa_first_sec,
    v1b.pratyahara_start,
    &[
      &["अथ शब्दानुशासनम्"],
      &["Unless one is informed", "कानि पुनः शब्दानुशासनस्य"],
      &["शब्दानुशासनमिदानीं कर्तव्यम्", "शब्दानुशासनम् इदानीं"],
      &["Having thus decided that Grammar", "किं पुनराकृतिः पदार्थः"],
      &["किं पुनर्नित्यः शब्दः"],
      &["Having now decided", "कथं पुनरिदं भगवतः", "सिद्धे शब्दार्थसम्बन्धे"],
      &["अथ कं पुनः पदार्थ", "Having thus discussed the meaning"],
      &["यदि तर्हि लोक एषु प्रमाणम्"],
      &["अस्त्यप्रयुक्तः", "अस्त्यप्रयुक्त"],
      &["किं पुनः शब्दस्य ज्ञाने धर्मः", "ज्ञाने धर्म इति चेत्"],
      &["अथ व्याकरणमित्यस्य", "Now begins the"],
      &["When sounds are known", "अथ किमर्थो वर्णानामुपदेशः", "वृत्तिसमवायार्थ"],
    ],
  );

  // Dynamic monotonic anchors for all 12 Paspaśā adhikaraṇas in Charudev Shastri
  let cb = locate_charudev_bounds(charu_lines);
  let charu_anchors = find_monotonic_anchors(
    charu_lines,
    cb.paspasa_start,
    cb.paspasa_end,
    &[
      &["अथ शब्दानुशासनम्", "अथेत्ययं शब्दोऽधिकारार्थः"],
      &["कानि पुनः शब्दानुशासनस्य"],
      &["उक्तः शब्दः", "शब्दानुशासनमिदानीं कर्तव्यम्"],
      &["किं पुनराकृतिः पदार्थ"],
      &["किं पुनर्नित्यः शब्द"],
      &["कथं पुनरिदं भगवतः", "कैथं पुनरिदं भगवतः", "सिद्धे शब्दार्थसम्बन्धे"],
      &["अथवा द्रव्य एव पदार्थे", "अथ कं पुनः पदार्थ"],
      &["यदि तर्हि लोक एषु प्रमाणम्", "प्रियतद्धिता दाक्षिणात्याः"],
      &["अस्त्यप्रयुक्तः", "सन्ति वै शब्दा अप्रयुक्ताः"],
      &["किं पुनः शब्दस्य ज्ञाने धर्म", "ज्ञाने धर्म इति चेत्तथा"],
      &["अथ व्याकरणमित्यस्य शब्दस्य", "अथ व्याकरणमित्यस्य"],
      &["वृत्तिसमवायार्थ उपदेश", "वृत्तिसमवायार्थो वर्णानामुपदेशः"],
    ],
  );
  // Pre-split Charudev shared page cleanly between adh 5 and adh 6
  let charu_5_6_raw = if charu_anchors[4] < charu_anchors[6] {
    clean_charudev_lines(&charu_lines[charu_anchors[4]..charu_anchors[6]])
  } else {
    String::new()
  };
  let mut p5_list = Vec::new();
  let mut p6_list = Vec::new();
  for para in charu_5_6_raw.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
    if para.contains("नित्यः शब्द") || para.contains("क्या शब्द नित्य") || para.contains("संग्रह ग्रन्थ") || para.contains("है वा अनित्य") {
      p5_list.push(para);
    } else {
      p6_list.push(para);
    }
  }
  let charu_5_text = p5_list.join("\n\n");
  let charu_6_text = p6_list.join("\n\n");

  let specs: [(u32, &str, &[&str]); 12] = [
    (1, "01_shabda-svarUpa-nirNyaH.md", &["0.p1.pas_1", "0.p1.pas_2"]),
    (
      2,
      "02_shabda-shAstra-prayojanam.md",
      &[
        "0.p1.pas_3", "0.p1.pas_4.1", "0.p1.pas_4.2", "0.p1.pas_4.3", "0.p1.pas_4.4",
        "0.p1.pas_4.5", "0.p1.pas_4.6", "0.p1.pas_4.7", "0.p1.pas_4.8", "0.p1.pas_4.9",
        "0.p1.pas_4.10", "0.p1.pas_4.11", "0.p1.pas_4.12", "0.p1.pas_4.13", "0.p1.pas_5",
      ],
    ),
    (3, "03_nirmANa-rItiH.md", &["0.p1.pas_6", "0.p1.pas_7"]),
    (4, "04_jAti-vyakti-padArtha-nirNayaH.md", &["0.p1.pas_8"]),
    (5, "05_shabdanityatA.md", &["0.p1.pas_9"]),
    (6, "06_dharmajanakatA.md", &["0.p1.pas_10.1"]),
    (7, "07_nityatA-paxa-nirNayaH.md", &["0.p1.pas_10.2"]),
    (8, "08_dharma-niyamaH.md", &["0.p1.pas_11"]),
    (9, "09_shabda-viSayaH.md", &["0.p1.pas_12"]),
    (10, "10_shabdajJNAna-dharmajanakatA.md", &["0.p1.pas_13"]),
    (11, "11_vyAkaraNam.md", &["0.p1.pas_14"]),
    (12, "12_varNopadeshaH.md", &["0.p1.pas_15"]),
  ];

  static FM_RE: OnceLock<Regex> = OnceLock::new();
  static GAUNA_RE: OnceLock<Regex> = OnceLock::new();
  static HD_RE: OnceLock<Regex> = OnceLock::new();
  let fm_re = re_cached(&FM_RE, r"(?s)^\+\+\+\n.*?\n\+\+\+\n*");
  let gauna_re = re_cached(&GAUNA_RE, r"(?m)^- \*\*");
  let hd_re = re_cached(&HD_RE, r"(?m)^#{2,4}\s+.+$");

  for (idx_s, &(adh_num, fname, en_locs)) in specs.iter().enumerate() {
    let raw_file = fs::read_to_string(src_dir.join(fname))?;
    let (mut fm, mut body) = if let Some(m) = fm_re.find(&raw_file) {
      (m.as_str().trim().to_string(), raw_file[m.end()..].to_string())
    } else {
      (format!("+++\ntitle = \"{fname}\"\nunicode_script = \"devanagari\"\n+++"), raw_file)
    };
    if !fm.contains("unicode_script") {
      fm = fm.replacen("\n+++", "\nunicode_script = \"devanagari\"\n+++", 1);
    }

    // Preserve any <details open><summary>विश्वास-टिप्पनी</summary> blocks outside clusters
    let mut tippanis = Vec::new();
    let dblocks = md_details::parse_details(&body, None, false, false, false, false).unwrap_or_default();
    for b in dblocks.iter().rev() {
      if b.title.contains("विश्वास-टिप्पनी") {
        let bs = byte_idx(&body, b.start);
        let be = byte_idx(&body, b.end);
        tippanis.insert(0, body[bs..be].trim().to_string());
        body = format!("{}{}", &body[..bs], &body[be..]);
      }
    }
    body = body.trim().to_string();

    if adh_num == 2 {
      if !body.contains("ऊहः") {
        let uha = "- **ऊहः** खल्व् अपि । न सर्वैर् लिङ्गैर् न च सर्वाभिर् विभक्तिभिर् वेदे मन्त्रा निगदिताः । ते चावश्यं यज्ञ-गतेन यथा-यथं विपरिणमयितव्याः । तान् नावैयाकरणः शक्नोति यथा-यथं विपरिणमयितुम् । तस्माद् अध्येयं व्याकरणम् ॥  \n";
        body = body.replacen("- **आगमः**", &format!("{uha}- **आगमः**"), 1);
      }
      body = body.replace("\\r\\n", "  \n");
    } else if adh_num == 6 {
      if let Some(pos) = body.find("अथ कं पुनः पदार्थं मत्वा") {
        body = body[..pos].trim().to_string();
      }
    }

    let sub_lo = sub_anchors[idx_s];
    let sub_hi = if idx_s + 1 < sub_anchors.len() { sub_anchors[idx_s + 1] } else { v1b.pratyahara_start };
    let sub_text = if sub_lo < sub_hi { clean_subrahmanya_lines(&vol1[sub_lo..sub_hi]) } else { String::new() };
    let charu_lo = charu_anchors[idx_s];
    let charu_hi = if idx_s + 1 < charu_anchors.len() { charu_anchors[idx_s + 1] } else { cb.paspasa_end };
    let charu_text = match adh_num {
      5 => charu_5_text.clone(),
      6 => charu_6_text.clone(),
      _ => if charu_lo < charu_hi { clean_charudev_lines(&charu_lines[charu_lo..charu_hi]) } else { String::new() },
    };

    let mut units: Vec<(Option<String>, String, String, String)> = Vec::new();
    if adh_num == 1 {
      let cut = body.find("अथ गौरित्यत्र").unwrap_or(body.len());
      units.push((None, "0.1".into(), body[..cut].trim().into(), en_by_loc.get("0.p1.pas_1").cloned().unwrap_or_default()));
      units.push((None, "0.2".into(), body[cut..].trim().into(), en_by_loc.get("0.p1.pas_2").cloned().unwrap_or_default()));
    } else if adh_num == 2 {
      let cut_g = body.find("+++(एतदेवानुवदति").unwrap_or(body.len());
      let cut_k = body.find("## प्रयोजनवचनं कुतः?").unwrap_or(body.len());
      let vp_mukhya = body[..cut_g].trim().to_string();
      let vp_gauna = body[cut_g..cut_k].trim();
      let vp_kuta_full = body[cut_k..].trim();
      let mut kl = vp_kuta_full.lines();
      let kuta_h = kl.next().unwrap_or("## प्रयोजनवचनं कुतः?").trim().to_string();
      let vp_kuta = kl.collect::<Vec<_>>().join("\n").trim().to_string();

      units.push((Some("## मुख्य-प्रयोजनानि".into()), "0.3".into(), vp_mukhya, en_by_loc.get("0.p1.pas_3").cloned().unwrap_or_default()));

      let starts: Vec<usize> = gauna_re.find_iter(vp_gauna).map(|m| m.start()).collect();
      let intro = vp_gauna[..starts.first().copied().unwrap_or(0)].trim();
      for (gi, &st) in starts.iter().enumerate() {
        let en = if gi + 1 < starts.len() { starts[gi + 1] } else { vp_gauna.len() };
        let mut item = vp_gauna[st..en].trim().to_string();
        if gi == 0 && !intro.is_empty() {
          item = format!("{intro}\n\n{item}");
        }
        let h = if gi == 0 { Some("## गौण-प्रयोजनानि".into()) } else { None };
        let loc_k = format!("0.p1.pas_4.{}", gi + 1);
        units.push((h, format!("0.4.{}", gi + 1), item, en_by_loc.get(&loc_k).cloned().unwrap_or_default()));
      }
      units.push((Some(kuta_h), "0.5".into(), vp_kuta, en_by_loc.get("0.p1.pas_5").cloned().unwrap_or_default()));
    } else if adh_num == 3 {
      let cut = body.find("अथैतस्मिञ् शब्दोपदेशे").unwrap_or(body.len());
      units.push((None, "0.6".into(), body[..cut].trim().into(), en_by_loc.get("0.p1.pas_6").cloned().unwrap_or_default()));
      units.push((None, "0.7".into(), body[cut..].trim().into(), en_by_loc.get("0.p1.pas_7").cloned().unwrap_or_default()));
    } else {
      let en_full = en_locs.iter().filter_map(|l| en_by_loc.get(*l).cloned()).collect::<Vec<_>>().join("\n\n");
      let mut sec_list: Vec<(Option<String>, String)> = Vec::new();
      let mut last = 0usize;
      let mut cur_h: Option<String> = None;
      for m in hd_re.find_iter(&body) {
        let before = body[last..m.start()].trim();
        if !before.is_empty() {
          sec_list.push((cur_h.take(), before.to_string()));
        }
        cur_h = Some(m.as_str().trim().to_string());
        last = m.end();
      }
      let tail = body[last..].trim();
      if !tail.is_empty() {
        sec_list.push((cur_h.take(), tail.to_string()));
      }
      let base_id = en_locs[0].replace("0.p1.pas_", "0.");
      if sec_list.len() <= 1 {
        let (h, txt) = sec_list.into_iter().next().unwrap_or((None, body.clone()));
        units.push((h, base_id, txt, en_full));
      } else {
        let sa_texts: Vec<String> = sec_list.iter().map(|(_, t)| t.clone()).collect();
        let en_slices = split_english_by_sanskrit_sections(&en_full, &sa_texts);
        for (si, ((h, txt), en_sl)) in sec_list.into_iter().zip(en_slices).enumerate() {
          units.push((h, format!("{base_id}.{}", si + 1), txt, en_sl));
        }
      }
    }

    let vp_texts: Vec<String> = units.iter().map(|u| u.2.clone()).collect();
    let sub_slices = split_subrahmanya_to_sections(&sub_text, &vp_texts);
    let charu_slices = split_subrahmanya_to_sections(&charu_text, &vp_texts);
    let adh_chunks = chunks_by_adh.get(&adh_num).cloned().unwrap_or_default();
    let (kn_slices, mula_aligned) = align_chunks_kn_and_mula(&adh_chunks, &vp_texts);

    let mut out_parts = vec![fm];
    for (ui, (heading, cid, vp_txt, en_txt)) in units.iter().enumerate() {
      if let Some(h) = heading {
        out_parts.push(h.clone());
      }
      let mula_txt = if !mula_aligned[ui].is_empty() {
        mula_aligned[ui].clone()
      } else {
        strip_vipra_to_mula(vp_txt)
      };
      out_parts.push(render_cluster(
        cid,
        vp_txt,
        &mula_txt,
        Some(&sub_slices[ui]),
        Some(&charu_slices[ui]),
        Some(en_txt),
        Some(&kn_slices[ui].0),
        Some(&kn_slices[ui].1),
        None,
      ));
    }
    out_parts.extend(tippanis);
    fs::write(dst_dir.join(fname), format!("{}\n", out_parts.join("\n\n")))?;
  }
  Ok(())
}

fn clean_pratyahara_raw(text: &str) -> String {
  static TAG_RE: OnceLock<Regex> = OnceLock::new();
  let s = text.replace("अःथ्द्य;उण्", "अइउण्").replace("ञ्ञ", "ञ");
  let s = re_cached(&TAG_RE, r"(?m)^(?:-0-1-\d+-\s*)?(?:\(\d+-\d+(?:-\d+)?\)\s*)").replace_all(&s, "");
  let mut joined: Vec<String> = Vec::new();
  for raw in s.lines() {
    let ln = raw.trim();
    if ln.is_empty() {
      continue;
    }
    let join_prev = joined.last().map(|p| {
      let end_ok = !p.ends_with('।') && !p.ends_with('॥') && !p.ends_with('?') && !p.ends_with('-') && !p.ends_with(':') && !p.ends_with('"');
      let starts_dev = ln.chars().next().map(|c| ('\u{0900}'..='\u{097F}').contains(&c)).unwrap_or(false);
      end_ok && starts_dev
    }).unwrap_or(false);
    if join_prev {
      if let Some(last) = joined.last_mut() {
        last.push(' ');
        last.push_str(ln);
      }
    } else {
      joined.push(ln.to_string());
    }
  }
  joined.join("\n\n")
}

fn build_pratyahara(
  cfg: &BuildConfig,
  sa_by_loc: &HashMap<String, String>,
  en_by_loc: &HashMap<String, String>,
  vol1: &[String],
  charu_lines: &[String],
  charu_saras: &HashMap<u32, String>,
  hyphen_map: &HashMap<String, String>,
) -> Result<()> {
  let src_raw = fs::read_to_string(Path::new(&cfg.backup_dir).join("02_pratyAhArAhnikam/_index.md"))?;
  let dst_dir = Path::new(&cfg.sarva_dir).join("02_pratyAhArAhnikam");
  fs::create_dir_all(&dst_dir)?;

  let d2 = load_ahnika_chunks(&Path::new(&cfg.ashtadhyayi_data_dir).join("mahabhashyam/2.txt"))?;
  let chunks_2_adh1: Vec<AhnikaChunk> = d2.iter().take(47).filter(|c| c.adhikarana_id == 1 && !c.bhashya.trim().is_empty()).cloned().collect();
  let chunks_2_adh2: Vec<AhnikaChunk> = d2.iter().take(47).filter(|c| c.adhikarana_id == 2 && !c.bhashya.trim().is_empty()).cloned().collect();

  let v1b = locate_vol1_bounds(vol1);
  let prat_intro = clean_subrahmanya_lines(&vol1[(v1b.pratyahara_start + 1).min(v1b.pratyahara_first_sec)..v1b.pratyahara_first_sec]);
  let mut av_blocks = vec![render_details("Subrahmanya Sastri - अवतारिका", &prat_intro, false)];
  if let Some(cs) = charu_saras.get(&2) {
    av_blocks.push(render_details("चारुदेव-शास्त्री - अवतारिका", cs, false));
  }
  let idx_md = format!(
    "+++\ntitle = \"+०२ प्रत्याहाराह्निकम्\"\nunicode_script = \"devanagari\"\n+++\n\n{}\n",
    render_details("सर्वा अवतारिकाः", &av_blocks.join("\n\n"), false)
  );
  fs::write(dst_dir.join("_index.md"), idx_md)?;

  let raw_lines: Vec<&str> = src_raw.lines().collect();
  let slice_raw = |l1: usize, l2: usize| -> String {
    let blk: Vec<&str> = raw_lines[l1.saturating_sub(1)..(l2.saturating_sub(1)).min(raw_lines.len())]
      .iter()
      .copied()
      .filter(|ln| !ln.trim().starts_with("##"))
      .collect();
    clean_pratyahara_raw(&blk.join("\n"))
  };

  // Dynamic monotonic anchors for the 6 Śivasūtra sections in Vol 1 Āhnika 2
  let sub_anchors = find_monotonic_anchors(
    vol1,
    v1b.pratyahara_first_sec,
    v1b.vrddhi_start,
    &[
      &["अकारस्य विवृतोपदेश"],
      &["अथ लृकारोपदेशः", "लृकारोपदेशः किमर्थः", "ऋलृक्", "ऋलक्"],
      &["इदं विचार्यते इमानि सन्ध्यक्षराणि", "सन्ध्यक्षराणि तपराणि", "एओङ्"],
      &["Six topics are dealt with here", "हयवरट्", "हयवरद्", "सर्वे वर्णाः सकृदुपदिष्टाः"],
      &["अयं णकारो द्विरनुबध्यते", "लण्"],
      &["किमर्थमिमौ मुखनासिकावचनावुभौ", "किमर्थमिमौ मुखनासिकावचनावुभावनुबध्येते", "ञमङणनम्"],
    ],
  );

  let eo_raw = slice_raw(172, 274);
  let sa_eo1 = sa_by_loc.get("0.s3-4.1").cloned().unwrap_or_default();
  let sa_eo2 = (1..=5).filter_map(|i| sa_by_loc.get(&format!("0.s3-4.2.{i}")).cloned()).collect::<Vec<_>>().join("\n\n");
  let eo_parts = split_bhashya_to_indike_sections(&eo_raw, &[sa_eo1, sa_eo2]);

  let hy_raw = slice_raw(275, 438);
  let hy_sa_secs = vec![
    sa_by_loc.get("0.s5.1").cloned().unwrap_or_default(),
    sa_by_loc.get("0.s5.2").cloned().unwrap_or_default(),
    sa_by_loc.get("0.s5.3").cloned().unwrap_or_default(),
    (1..=4).filter_map(|i| sa_by_loc.get(&format!("0.s5.4.{i}")).cloned()).collect::<Vec<_>>().join("\n\n"),
    sa_by_loc.get("0.s5.5").cloned().unwrap_or_default(),
    sa_by_loc.get("0.s5.6").cloned().unwrap_or_default(),
  ];
  let hy_parts = split_bhashya_to_indike_sections(&hy_raw, &hy_sa_secs);
  let hy_headings = [
    "## हकारस्य द्विरुपदेशाधिकरणम्",
    "## रेफस्य परोपदेशविचारः",
    "## अयोगवाहोपदेशाधिकरणम्",
    "## वर्णानाम् अर्थवत्त्वविचारः",
    "## प्रत्याहारेऽनुबन्धानां ग्रहणाभावः",
    "## अन्तःस्थानाम् अण्सूपदेशः",
  ];

  // Dynamic monotonic anchors for the 6 Śivasūtra sections in Charudev Āhnika 2
  let cb = locate_charudev_bounds(charu_lines);
  let charu_anchors = find_monotonic_anchors(
    charu_lines,
    cb.pratyahara_start,
    cb.pratyahara_end,
    &[
      &["अथ द्वितीयाह्निकम्", "अकारस्य विवृतोपदेश"],
      &["ऋलृक्", "अथ लृकारोपदेशः", "लृकारोपदेशः किमर्थः"],
      &["इदं विचार्यते", "इमानि सन्ध्यक्षराणि", "एओङ्"],
      &["हयवरट्", "सर्वे वर्णाः सकृदुपदिष्टाः"],
      &["लण्", "अयं णकारो द्विरनुबध्यते"],
      &["किमर्थमिमौ मुखनासिकावचना", "ञमङणनम्", "अमणनम्"],
    ],
  );

  struct PratFile {
    file: &'static str,
    title: &'static str,
    sections: Vec<(String, String, String, String, Vec<AhnikaChunk>)>,
  }

  let files = vec![
    PratFile {
      file: "01_a-i-uN.md",
      title: "०१ अइउण्",
      sections: vec![
        ("## विवृतोपदेशप्रतिज्ञानिरूपणम्".into(), "0.s1.1".into(), slice_raw(12, 66), en_by_loc.get("0.p1.ss_1.1").cloned().unwrap_or_default(), chunks_2_adh1),
        ("## वर्णसमाम्नाये जातिपक्षाधिकरणम्".into(), "0.s1.2".into(), slice_raw(67, 120), en_by_loc.get("0.p1.ss_1.2").cloned().unwrap_or_default(), chunks_2_adh2),
      ],
    },
    PratFile {
      file: "02_R-lRk.md",
      title: "०२ ऋलृक्",
      sections: vec![("## लृकारोपदेशप्रयोजननिरूपणम्".into(), "0.s2".into(), slice_raw(121, 171), en_by_loc.get("0.p1.ss_2").cloned().unwrap_or_default(), vec![])],
    },
    PratFile {
      file: "03_e-oN_ai-auch.md",
      title: "०३ एओङ्, ऐऔच्",
      sections: vec![
        ("## सन्ध्यक्षरेष्व् अतपर-पाठ-निर्णयः".into(), "0.s3-4.1".into(), eo_parts[0].clone(), en_by_loc.get("0.p1.ss_3-4.1").cloned().unwrap_or_default(), vec![]),
        ("## वर्णैकदेशविचारः".into(), "0.s3-4.2".into(), eo_parts[1].clone(), en_by_loc.get("0.p1.ss_3-4.2").cloned().unwrap_or_default(), vec![]),
      ],
    },
    PratFile {
      file: "04_ha-ya-va-raT.md",
      title: "०४ हयवरट्",
      sections: (0..6)
        .map(|i| {
          (
            hy_headings[i].to_string(),
            format!("0.s5.{}", i + 1),
            hy_parts[i].clone(),
            en_by_loc.get(&format!("0.p1.ss_5.{}", i + 1)).cloned().unwrap_or_default(),
            vec![],
          )
        })
        .collect(),
    },
    PratFile {
      file: "05_laN.md",
      title: "०५ लण्",
      sections: vec![("## व्याख्यानत इति परिभाषाधिकरणम्".into(), "0.s6".into(), slice_raw(439, 496), en_by_loc.get("0.p1.ss_6").cloned().unwrap_or_default(), vec![])],
    },
    PratFile {
      file: "06_JNa-ma-Na-Na-nam_jha-bhaJN.md",
      title: "०६ ञमङणनम्, झभञ्",
      sections: vec![
        ("## ञमङणनम् - झभञ्".into(), "0.s7-8.1".into(), slice_raw(496, 515), en_by_loc.get("0.p1.ss_7-8.1").cloned().unwrap_or_default(), vec![]),
        ("## अक्षरशब्दनिर्वचनम्".into(), "0.s7-8.2".into(), slice_raw(516, 524), en_by_loc.get("0.p1.ss_7-8.2").cloned().unwrap_or_default(), vec![]),
        ("## अक्षर-समाम्नायोपदेश-प्रयोजनम्".into(), "0.s7-8.3".into(), slice_raw(525, raw_lines.len() + 1), en_by_loc.get("0.p1.ss_7-8.3").cloned().unwrap_or_default(), vec![]),
      ],
    },
  ];

  for (fi, spec) in files.iter().enumerate() {
    let sub_lo = sub_anchors[fi];
    let sub_hi = if fi + 1 < sub_anchors.len() { sub_anchors[fi + 1] } else { v1b.vrddhi_start };
    let sub_text = if sub_lo < sub_hi { clean_subrahmanya_lines(&vol1[sub_lo..sub_hi]) } else { String::new() };
    let (sub_ov, sub_rest) = split_subrahmanya_overview(&sub_text);
    let cl1 = charu_anchors[fi];
    let cl2 = if fi + 1 < charu_anchors.len() { charu_anchors[fi + 1] } else { cb.pratyahara_end };
    let charu_text = if cl1 < cl2 { clean_charudev_lines(&charu_lines[cl1..cl2]) } else { String::new() };

    let mula_texts: Vec<String> = spec.sections.iter().map(|s| s.2.clone()).collect();
    let sub_slices = split_subrahmanya_to_sections(&sub_rest, &mula_texts);
    let charu_slices = split_subrahmanya_to_sections(&charu_text, &mula_texts);

    let mut out_parts = vec![format!("+++\ntitle = \"{}\"\nunicode_script = \"devanagari\"\n+++", spec.title)];
    for (i, (heading, cid, mula_txt, en_txt, kn_chunks)) in spec.sections.iter().enumerate() {
      out_parts.push(heading.clone());
      let vp_txt = format_bhashya_vp(mula_txt, hyphen_map);
      let (pr, ud) = if !kn_chunks.is_empty() {
        let (kn, _) = align_chunks_kn_and_mula(kn_chunks, std::slice::from_ref(mula_txt));
        kn[0].clone()
      } else {
        (String::new(), String::new())
      };
      out_parts.push(render_cluster(
        cid,
        &vp_txt,
        mula_txt,
        Some(&sub_slices[i]),
        Some(&charu_slices[i]),
        Some(en_txt),
        Some(&pr),
        Some(&ud),
        if i == 0 { Some(sub_ov.as_str()) } else { None },
      ));
    }
    fs::write(dst_dir.join(spec.file), format!("{}\n", out_parts.join("\n\n")))?;
  }
  Ok(())
}

fn render_sutra_section(
  sid: &str,
  sutra_text: &str,
  bhashya_raw: &str,
  paired_indike: &HashMap<String, Vec<IndikeEntry>>,
  sub_map: &HashMap<String, (String, String)>,
  charu_map: &HashMap<String, String>,
  hyphen_map: &HashMap<String, String>,
) -> (String, usize) {
  let mula_full = clean_bhashya_mula(bhashya_raw);
  let heading = format!("## {} {}", to_dev_digits(sid), sutra_text);
  let ind_entries = paired_indike.get(sid);
  let (sub_ov, sub_body) = sub_map.get(sid).cloned().unwrap_or_default();
  let charu_body = charu_map.get(sid).cloned().unwrap_or_default();

  if let Some(entries) = ind_entries {
    if entries.len() > 1 && entries.iter().all(|e| !e.sa_text.is_empty()) {
      let sa_secs: Vec<String> = entries.iter().map(|e| e.sa_text.clone()).collect();
      let mula_slices = split_bhashya_to_indike_sections(&mula_full, &sa_secs);
      let sub_slices = split_subrahmanya_to_sections(&sub_body, &mula_slices);
      let charu_slices = split_subrahmanya_to_sections(&charu_body, &mula_slices);
      let mut clusters = Vec::new();
      for (idx, ((e, m_sl), (s_sl, c_sl))) in entries
        .iter()
        .zip(mula_slices.iter())
        .zip(sub_slices.iter().zip(charu_slices.iter()))
        .enumerate()
      {
        if m_sl.trim().is_empty() {
          continue;
        }
        let vp_sl = format_bhashya_vp(m_sl, hyphen_map);
        clusters.push(render_cluster(
          &e.loc,
          &vp_sl,
          m_sl,
          Some(s_sl),
          Some(c_sl),
          Some(&e.en_text),
          None,
          None,
          if idx == 0 { Some(sub_ov.as_str()) } else { None },
        ));
      }
      let cnt = clusters.len();
      return (format!("{heading}\n\n{}", clusters.join("\n\n")), cnt);
    }
  }

  let en_full = ind_entries
    .map(|es| es.iter().filter(|e| !e.en_text.is_empty()).map(|e| e.en_text.as_str()).collect::<Vec<_>>().join("\n\n"))
    .unwrap_or_default();

  if ind_entries.is_none() && mula_full.chars().count() > 4000 {
    static ADH_RE: OnceLock<Regex> = OnceLock::new();
    let adh_re = re_cached(&ADH_RE, r"\([^()]{3,45}अधिकरणम्\)");
    let starts: Vec<usize> = adh_re.find_iter(&mula_full).map(|m| m.start()).collect();
    if starts.len() > 1 {
      let mut parts = Vec::new();
      if starts[0] > 0 {
        parts.push(mula_full[..starts[0]].trim().to_string());
      }
      for i in 0..starts.len() {
        let lo = starts[i];
        let hi = if i + 1 < starts.len() { starts[i + 1] } else { mula_full.len() };
        let piece = mula_full[lo..hi].trim().to_string();
        if !piece.is_empty() {
          parts.push(piece);
        }
      }
      if parts.len() > 1 && parts[0].chars().count() < 120 {
        let first = parts.remove(0);
        parts[0] = format!("{first} {}", parts[0]);
      }
      if parts.len() > 1 {
        let mut clusters = Vec::new();
        for (idx, m_sl) in parts.iter().enumerate() {
          let vp_sl = format_bhashya_vp(m_sl, hyphen_map);
          clusters.push(render_cluster(
            &format!("{sid}.{}", idx + 1),
            &vp_sl,
            m_sl,
            if idx == 0 { Some(sub_body.as_str()) } else { None },
            if idx == 0 { Some(charu_body.as_str()) } else { None },
            None,
            None,
            None,
            if idx == 0 { Some(sub_ov.as_str()) } else { None },
          ));
        }
        let cnt = clusters.len();
        return (format!("{heading}\n\n{}", clusters.join("\n\n")), cnt);
      }
    }
  }

  let vp_full = format_bhashya_vp(&mula_full, hyphen_map);
  let cl = render_cluster(
    sid,
    &vp_full,
    &mula_full,
    Some(&sub_body),
    Some(&charu_body),
    Some(&en_full),
    None,
    None,
    Some(&sub_ov),
  );
  (format!("{heading}\n\n{cl}"), 1)
}

fn build_sutras(
  sarva_dir: &Path,
  sdata: &[SutraEntry],
  bhashya: &HashMap<String, String>,
  paired_indike: &HashMap<String, Vec<IndikeEntry>>,
  sub_map: &HashMap<String, (String, String)>,
  charu_map: &HashMap<String, String>,
  charu_saras: &HashMap<u32, String>,
  hyphen_map: &HashMap<String, String>,
) -> Result<(usize, usize)> {
  let mut by_ap: HashMap<(u32, u32), Vec<(u32, String, String)>> = HashMap::new();
  for d in sdata {
    if let Some(bh) = bhashya.get(&d.id) {
      if !bh.trim().is_empty() {
        by_ap.entry((d.a, d.p)).or_default().push((d.n, d.text.clone(), bh.clone()));
      }
    }
  }

  let mut total_sutras = 0usize;
  let mut total_clusters = 0usize;

  for a in 1..=2u32 {
    let a_dir = sarva_dir.join(a.to_string());
    fs::create_dir_all(&a_dir)?;
    fs::write(
      a_dir.join("_index.md"),
      format!("+++\ntitle = \"{}\"\nunicode_script = \"devanagari\"\n+++\n", ADHYAYA_TITLES[a as usize]),
    )?;
    for p in 1..=4u32 {
      let p_dir = a_dir.join(format!("{p:02}"));
      fs::create_dir_all(&p_dir)?;
      fs::write(
        p_dir.join("_index.md"),
        format!(
          "+++\ntitle = \"+{}.{} {}\"\nunicode_script = \"devanagari\"\n+++\n",
          to_dev_digits(&a.to_string()),
          to_dev_digits(&p.to_string()),
          PADA_ORD[p as usize]
        ),
      )?;
      let ap_sutras = by_ap.get(&(a, p)).cloned().unwrap_or_default();
      for &(ahn, sa, sp, n1, n2, _, _, _) in &AHNIKA_SPECS {
        if sa != a || sp != p {
          continue;
        }
        let items: Vec<&(u32, String, String)> = ap_sutras.iter().filter(|(n, _, _)| *n >= n1 && *n <= n2).collect();
        let fname = if n1 != n2 {
          format!("{ahn:02}_{a}.{p}.{n1}-{a}.{p}.{n2}.md")
        } else {
          format!("{ahn:02}_{a}.{p}.{n1}.md")
        };
        let rng_dev = if n1 != n2 {
          format!("{}.{}.{}–{}", to_dev_digits(&a.to_string()), to_dev_digits(&p.to_string()), to_dev_digits(&n1.to_string()), to_dev_digits(&n2.to_string()))
        } else {
          format!("{}.{}.{}", to_dev_digits(&a.to_string()), to_dev_digits(&p.to_string()), to_dev_digits(&n1.to_string()))
        };
        let title = format!("{} {} ({rng_dev})", to_dev_digits(&format!("{ahn:02}")), ahnika_ord_dev(ahn));
        let mut parts = vec![format!("+++\ntitle = \"{title}\"\nunicode_script = \"devanagari\"\n+++")];
        if let Some(sara) = charu_saras.get(&ahn) {
          parts.push(render_details("सर्वा अवतारिकाः", &render_details("चारुदेव-शास्त्री - अवतारिका", sara, false), false));
        }
        for (n, stext, bh_txt) in items {
          let sid = format!("{a}.{p}.{n}");
          let (md_sec, cl_cnt) = render_sutra_section(&sid, stext, bh_txt, paired_indike, sub_map, charu_map, hyphen_map);
          parts.push(md_sec);
          total_clusters += cl_cnt;
          total_sutras += 1;
        }
        fs::write(p_dir.join(fname), format!("{}\n", parts.join("\n\n")))?;
      }
    }
  }

  for a in 3..=8u32 {
    let a_dir = sarva_dir.join(a.to_string());
    fs::create_dir_all(&a_dir)?;
    fs::write(
      a_dir.join("_index.md"),
      format!("+++\ntitle = \"{}\"\nunicode_script = \"devanagari\"\n+++\n", ADHYAYA_TITLES[a as usize]),
    )?;
    for p in 1..=4u32 {
      let items = by_ap.get(&(a, p)).cloned().unwrap_or_default();
      let title = format!(
        "{} {} ({}.{})",
        to_dev_digits(&format!("{p:02}")),
        PADA_ORD[p as usize],
        to_dev_digits(&a.to_string()),
        to_dev_digits(&p.to_string())
      );
      let mut parts = vec![format!("+++\ntitle = \"{title}\"\nunicode_script = \"devanagari\"\n+++")];
      for (n, stext, bh_txt) in &items {
        let sid = format!("{a}.{p}.{n}");
        let (md_sec, cl_cnt) = render_sutra_section(&sid, stext, bh_txt, paired_indike, sub_map, charu_map, hyphen_map);
        parts.push(md_sec);
        total_clusters += cl_cnt;
        total_sutras += 1;
      }
      fs::write(a_dir.join(format!("{p:02}.md")), format!("{}\n", parts.join("\n\n")))?;
    }
  }
  Ok((total_sutras, total_clusters))
}

// ---------------------------------------------------------------------------
// Chitrapathak-2 upgraders (Subrahmanya Vol. 1 + Charudev Āhnikas 1–9)
// ---------------------------------------------------------------------------

pub fn upgrade_subrahmanya_vol1_from_chitrapathak(
  orig_md_path: &Path,
  jsonl_path: &Path,
  out_md_path: &Path,
  printed_offset: i32,
) -> Result<UpgradeReport> {
  let orig = fs::read_to_string(orig_md_path)?;
  let orig_lines: Vec<String> = orig.lines().map(|s| s.to_string()).collect();
  let bounds = locate_vol1_bounds(&orig_lines);

  let mut page_rows: Vec<(i32, String, bool)> = Vec::new();
  for raw in fs::read_to_string(jsonl_path)?.lines() {
    if raw.trim().is_empty() {
      continue;
    }
    let v: Value = serde_json::from_str(raw)?;
    if v.get("status").and_then(|x| x.as_str()) != Some("ok") {
      continue;
    }
    let pno = v.get("page").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
    let txt = v.get("text").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let loop_flag = v.get("repeat_loop").and_then(|x| x.as_bool()).unwrap_or(false);
    if !txt.is_empty() {
      page_rows.push((pno, txt, loop_flag));
    }
  }
  if page_rows.is_empty() {
    return Err(DocError::msg(format!("No status=ok rows in {}", jsonl_path.display())));
  }
  page_rows.sort_by_key(|r| r.0);
  // Deduplicate by page number (keep last ok row per page)
  let mut by_page: BTreeMap<i32, (String, bool)> = BTreeMap::new();
  for (pno, txt, lf) in page_rows {
    by_page.insert(pno, (txt, lf));
  }
  let min_pdf = *by_page.keys().next().unwrap_or(&0);
  let max_pdf = *by_page.keys().next_back().unwrap_or(&0);
  let mut repeat_loop_pages = Vec::new();
  let mut new_body_parts = Vec::new();
  for (&pdf_p, (txt, lf)) in &by_page {
    if *lf {
      repeat_loop_pages.push(pdf_p);
    }
    let printed = pdf_p - printed_offset;
    let unwrapped = unwrap_chitrapathak_page(txt);
    new_body_parts.push(format!("[[{printed}]]\n\n{unwrapped}"));
  }
  let new_body = new_body_parts.join("\n\n");
  let new_body_lines = new_body.lines().count();

  let prefix = orig_lines[..bounds.paspasa_start].join("\n");
  let suffix = orig_lines[bounds.vrddhi_end..].join("\n");
  let merged = format!("{prefix}\n\n{new_body}\n\n{suffix}\n");
  fs::write(out_md_path, merged)?;

  Ok(UpgradeReport {
    pages_loaded: by_page.len(),
    min_pdf_page: min_pdf,
    max_pdf_page: max_pdf,
    orig_body_lines: bounds.vrddhi_end.saturating_sub(bounds.paspasa_start),
    new_body_lines,
    repeat_loop_pages,
    out_md: out_md_path.display().to_string(),
  })
}

pub fn upgrade_charudev_from_chitrapathak(
  orig_path: &Path,
  jsonl_paths: &[PathBuf],
  out_path: &Path,
) -> Result<UpgradeReport> {
  let orig = fs::read_to_string(orig_path)?;
  let orig_lines: Vec<String> = orig.lines().map(|s| s.to_string()).collect();
  let cb = locate_charudev_bounds(&orig_lines);

  let mut by_page: BTreeMap<i32, (String, bool)> = BTreeMap::new();
  for jp in jsonl_paths {
    for raw in fs::read_to_string(jp)?.lines() {
      if raw.trim().is_empty() {
        continue;
      }
      let v: Value = serde_json::from_str(raw)?;
      if v.get("status").and_then(|x| x.as_str()) != Some("ok") {
        continue;
      }
      let pno = v.get("page").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
      let txt = v.get("text").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
      let loop_flag = v.get("repeat_loop").and_then(|x| x.as_bool()).unwrap_or(false);
      if !txt.is_empty() {
        by_page.insert(pno, (txt, loop_flag));
      }
    }
  }
  if by_page.is_empty() {
    return Err(DocError::msg("No status=ok rows in Charudev JSONL inputs"));
  }
  let min_pdf = *by_page.keys().next().unwrap_or(&0);
  let max_pdf = *by_page.keys().next_back().unwrap_or(&0);
  let mut repeat_loop_pages = Vec::new();
  let mut new_body_parts = Vec::new();
  for (&pdf_p, (txt, lf)) in &by_page {
    if *lf {
      repeat_loop_pages.push(pdf_p);
    }
    let unwrapped = unwrap_chitrapathak_page(txt);
    new_body_parts.push(format!("[[P{pdf_p:03}]]\n\n{unwrapped}"));
  }
  let new_body = new_body_parts.join("\n\n");
  let new_body_lines = new_body.lines().count();

  let prefix = orig_lines[..cb.paspasa_start].join("\n");
  let merged = if prefix.trim().is_empty() {
    format!("{new_body}\n")
  } else {
    format!("{prefix}\n\n{new_body}\n")
  };
  fs::write(out_path, merged)?;

  Ok(UpgradeReport {
    pages_loaded: by_page.len(),
    min_pdf_page: min_pdf,
    max_pdf_page: max_pdf,
    orig_body_lines: orig_lines.len().saturating_sub(cb.paspasa_start),
    new_body_lines,
    repeat_loop_pages,
    out_md: out_path.display().to_string(),
  })
}

// ---------------------------------------------------------------------------
// Tree Verification (pure Rust)
// ---------------------------------------------------------------------------

fn collect_md_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
  if !dir.is_dir() {
    return Ok(());
  }
  let mut entries: Vec<PathBuf> = fs::read_dir(dir)?.filter_map(|e| e.ok().map(|x| x.path())).collect();
  entries.sort();
  for p in entries {
    if p.is_dir() {
      collect_md_files(&p, out)?;
    } else if p.extension().and_then(|e| e.to_str()) == Some("md") {
      out.push(p);
    }
  }
  Ok(())
}

pub fn verify_sarva_prastuti(sarva_dir: &Path) -> Result<(bool, BTreeMap<String, usize>, Vec<String>)> {
  let mut files = Vec::new();
  collect_md_files(sarva_dir, &mut files)?;

  static OPEN_RE: OnceLock<Regex> = OnceLock::new();
  static CLOSE_RE: OnceLock<Regex> = OnceLock::new();
  static FM_RE: OnceLock<Regex> = OnceLock::new();
  static LATIN_RE: OnceLock<Regex> = OnceLock::new();
  let open_re = re_cached(&OPEN_RE, r"<details\b");
  let close_re = re_cached(&CLOSE_RE, r"</details>");
  let fm_re = re_cached(&FM_RE, r"(?s)^\+\+\+\n.*?\n\+\+\+\n*");
  let latin_re = re_cached(&LATIN_RE, r"[A-Za-z]{4,}");

  let forbidden: [(&str, Regex); 7] = [
    ("literal_rn", Regex::new(r"\\r\\n").unwrap()),
    ("doubled_nya_bug", Regex::new(r"ञ्ञ्ञ|पतञ्ञ्ज|व्यञ्ञ्ज|सञ्ञ्ज्ञ|पञ्ञ्च").unwrap()),
    ("raw_xml_tag", Regex::new(r"</?[xyv]>").unwrap()),
    ("raw_sutra_ref", Regex::new(r"\[\[\d+\.\d+\.\d+\]\]").unwrap()),
    ("raw_chevrons", Regex::new(r"<<[^<>]+>>").unwrap()),
    ("none_sentinel", Regex::new(r"(?m)^None$").unwrap()),
    ("running_header", Regex::new(r"LECTURES\s+(?:ON|IN|UN)|PASPAS['’`\s]*[AĀÁ]HNIKA").unwrap()),
  ];

  let mut stats: BTreeMap<String, usize> = BTreeMap::new();
  let mut errors: Vec<String> = Vec::new();

  for p in files {
    let rel = p.strip_prefix(sarva_dir).unwrap_or(&p).display().to_string();
    let txt = fs::read_to_string(&p)?;
    *stats.entry("files".into()).or_insert(0) += 1;

    let opens = open_re.find_iter(&txt).count();
    let closes = close_re.find_iter(&txt).count();
    if opens != closes {
      errors.push(format!("{rel}: unbalanced details ({opens} opens vs {closes} closes)"));
    }
    for (name, re) in &forbidden {
      if re.is_match(&txt) {
        errors.push(format!("{rel}: matched forbidden pattern {name}"));
      }
    }
    if p.file_name().and_then(|n| n.to_str()) == Some("_index.md") {
      continue;
    }

    let top = md_details::parse_details(&txt, None, false, false, false, false).unwrap_or_default();
    let mut vp_cnt = 0usize;
    let mut st_cnt = 0usize;
    for b in &top {
      let bs = byte_idx(&txt, b.start);
      let be = byte_idx(&txt, b.end);
      let raw = &txt[bs..be];
      if b.title.starts_with("विश्वास-प्रस्तुतिः") {
        vp_cnt += 1;
        if !raw.starts_with("<details open>") {
          errors.push(format!("{rel}: VP block not open: {}", b.title));
        }
      } else if b.title == "सर्वाष् टीकाः" {
        st_cnt += 1;
        let inner = md_details::parse_details(&b.body, None, false, false, false, false).unwrap_or_default();
        let m_idx = inner.iter().position(|x| x.title == "मूलम्");
        for (ii, ib) in inner.iter().enumerate() {
          if let Some(mi) = m_idx {
            if matches!(ib.title.as_str(), "Subrahmanya Sastri" | CHARUDEV_SUMMARY_TITLE | GEMINI_SUMMARY_TITLE) && ii > mi {
              errors.push(format!("{rel}: translation {} placed after मूलम्", ib.title));
            }
            if matches!(ib.title.as_str(), "कैयटः (प्रदीपः)" | "नागेशः (उद्योतः)") && ii < mi {
              errors.push(format!("{rel}: commentary {} placed before मूलम्", ib.title));
            }
          }
          if ib.body.trim().is_empty() {
            errors.push(format!("{rel}: empty inner block {}", ib.title));
          }
          *stats.entry(format!("layer:{}", ib.title)).or_insert(0) += 1;
        }
      } else if b.title == "सर्वा अवतारिकाः" {
        *stats.entry("layer:सर्वा अवतारिकाः".into()).or_insert(0) += 1;
      } else if b.title.starts_with("विश्वास-टिप्पनी") {
        *stats.entry("layer:विश्वास-टिप्पनी".into()).or_insert(0) += 1;
      } else {
        errors.push(format!("{rel}: unexpected top-level details block: {}", b.title));
      }
    }
    if vp_cnt == 0 {
      errors.push(format!("{rel}: zero विश्वास-प्रस्तुतिः blocks"));
    }
    if vp_cnt != st_cnt {
      errors.push(format!("{rel}: VP count ({vp_cnt}) != सर्वाष् टीकाः count ({st_cnt})"));
    }
    *stats.entry("clusters".into()).or_insert(0) += vp_cnt;

    let mut stripped = txt.clone();
    for b in top.iter().rev() {
      let bs = byte_idx(&stripped, b.start);
      let be = byte_idx(&stripped, b.end);
      stripped = format!("{}{}", &stripped[..bs], &stripped[be..]);
    }
    stripped = fm_re.replace(&stripped, "").into_owned();
    for ln in stripped.lines() {
      let s = ln.trim();
      if s.is_empty() || s.starts_with('#') || s.starts_with('>') {
        continue;
      }
      if latin_re.is_match(s) {
        errors.push(format!("{rel}: bare non-Sanskrit line outside <details>: {}", &s[..s.len().min(80)]));
      }
    }
  }
  Ok((errors.is_empty(), stats, errors))
}

pub fn build_sarva_prastuti(cfg: &BuildConfig) -> Result<BuildReport> {
  let sarva_dir = Path::new(&cfg.sarva_dir);
  if cfg.part == "verify" {
    let (ok, stats, errors) = verify_sarva_prastuti(sarva_dir)?;
    return Ok(BuildReport {
      ok,
      subrahmanya_matched: 0,
      subrahmanya_expected: 0,
      charudev_matched: 0,
      charudev_expected: 0,
      total_sutras: 0,
      total_clusters: *stats.get("clusters").unwrap_or(&0),
      stats,
      errors,
    });
  }

  let (sdata, bhashya) = load_sutra_data(Path::new(&cfg.ashtadhyayi_data_dir))?;
  let (sa_by_loc, en_by_loc, paired_indike) =
    load_indike_pair(Path::new(&cfg.indike_sa_json), Path::new(&cfg.indike_en_json))?;
  let (sub_map, vols, sub_m, sub_e) =
    extract_subrahmanya_sutras(Path::new(&cfg.subrahmanya_dir), &sdata, &bhashya)?;
  let (charu_lines, charu_saras, charu_map, ch_m, ch_e) =
    extract_charudev_data(Path::new(&cfg.charudev_path), &sdata, &bhashya)?;

  let hyphen_map: HashMap<String, String> = if let Some(hp) = &cfg.hyphen_map_json {
    let p = Path::new(hp);
    if p.is_file() {
      serde_json::from_str(&fs::read_to_string(p)?)?
    } else {
      HashMap::new()
    }
  } else {
    HashMap::new()
  };

  if cfg.part == "all" || cfg.part == "index" {
    build_root_index(sarva_dir, &cfg.gemini_attribution_block)?;
  }
  if cfg.part == "all" || cfg.part == "paspasa" {
    build_paspasa(cfg, &en_by_loc, &vols[1], &charu_lines)?;
  }
  if cfg.part == "all" || cfg.part == "pratyahara" {
    build_pratyahara(cfg, &sa_by_loc, &en_by_loc, &vols[1], &charu_lines, &charu_saras, &hyphen_map)?;
  }
  let (mut total_sutras, mut total_clusters) = (0usize, 0usize);
  if cfg.part == "all" || cfg.part == "sutras" {
    let (ts, tc) = build_sutras(sarva_dir, &sdata, &bhashya, &paired_indike, &sub_map, &charu_map, &charu_saras, &hyphen_map)?;
    total_sutras = ts;
    total_clusters = tc;
  }

  let (ok, stats, errors) = verify_sarva_prastuti(sarva_dir)?;
  if total_clusters == 0 {
    total_clusters = *stats.get("clusters").unwrap_or(&0);
  }
  Ok(BuildReport {
    ok,
    subrahmanya_matched: sub_m,
    subrahmanya_expected: sub_e,
    charudev_matched: ch_m,
    charudev_expected: ch_e,
    total_sutras,
    total_clusters,
    stats,
    errors,
  })
}

pub fn ensure_hyphen_map(
  cache_path: &Path,
  ashtadhyayi_data_dir: &Path,
  backup_dir: &Path,
  min_len: usize,
) -> Result<PathBuf> {
  if cache_path.is_file() {
    return Ok(cache_path.to_path_buf());
  }
  let bhashya_raw = fs::read_to_string(ashtadhyayi_data_dir.join("sutraani").join("bhashya.txt"))?;
  let bhashya: HashMap<String, Value> = serde_json::from_str(&bhashya_raw)?;
  let mut raw_texts: Vec<String> = bhashya
    .values()
    .filter_map(|v| v.as_str())
    .map(clean_bhashya_mula)
    .filter(|s| !s.trim().is_empty())
    .collect();
  let prat_path = backup_dir.join("02_pratyAhArAhnikam").join("_index.md");
  if prat_path.is_file() {
    raw_texts.push(fs::read_to_string(&prat_path)?);
  }
  let dev_tok_re = Regex::new(&format!(r"[\u{{0900}}-\u{{0963}}\u{{0966}}-\u{{097F}}]{{{},}}", min_len))
    .map_err(|e| DocError::msg(e.to_string()))?;
  let mut uniq: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
  for t in &raw_texts {
    for m in dev_tok_re.find_iter(t) {
      uniq.insert(m.as_str().to_string());
    }
  }
  let mut hmap: BTreeMap<String, String> = BTreeMap::new();
  for w in uniq {
    let split = crate::sanskrit::hyphenator::hyphenate_word(&w);
    if !split.is_empty() && split != w {
      hmap.insert(w, split);
    }
  }
  if let Some(parent) = cache_path.parent() {
    fs::create_dir_all(parent)?;
  }
  fs::write(cache_path, serde_json::to_string_pretty(&hmap)?)?;
  Ok(cache_path.to_path_buf())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_clean_devanagari_encoding_preserves_genuine_double_nya() {
    assert_eq!(clean_devanagari_encoding("पतञ्ञ्जलिः व्यञ्ञ्जनम् [[1.1.1]] <<वृद्धिरादैच्>>"), "पतञ्जलिः व्यञ्जनम् (१.१.१) ‘वृद्धिरादैच्’");
    assert_eq!(clean_devanagari_encoding("गम्भीराञ्ञ्ञ्ञ्यः"), "गम्भीराञ्ञ्यः");
  }

  #[test]
  fn test_split_sanskrit_sentences_respects_parens() {
    let txt = "एकं वाक्यम् ॥ (1381 आक्षेप-वार्तिकम् ॥ 3 ॥) द्वितीयं वाक्यम् ।";
    let sents = split_sanskrit_sentences(txt);
    assert_eq!(sents.len(), 2);
    assert_eq!(sents[0], "एकं वाक्यम् ॥");
    assert!(sents[1].starts_with("(1381 आक्षेप-वार्तिकम् ॥ 3 ॥)"));
  }

  #[test]
  fn test_clean_subrahmanya_running_headers_and_overview() {
    let lines: Vec<String> = vec![
      "LECTURES ON PATAÑJALI'S MAHĀBHĀṢYA".into(),
      "PASPAS'AHNIKA".into(),
      "Six topics are dealt with here. They are (1) foo (2) bar.".into(),
      "(3) baz and (4) qux.".into(),
      "I".into(),
      "अथ शब्दानुशासनम् ।".into(),
    ];
    let cleaned = clean_subrahmanya_lines(&lines);
    assert!(!cleaned.contains("LECTURES ON"));
    assert!(!cleaned.contains("PASPAS"));
    let (ov, body) = split_subrahmanya_overview(&cleaned);
    assert!(ov.contains("Six topics") && ov.contains("(3) baz"));
    assert!(body.contains("**I.**") && body.contains("अथ शब्दानुशासनम्"));
  }

  #[test]
  fn test_drop_vertical_gutter_runs_and_clean_charudev() {
    let lines: Vec<String> = vec![
      "अब शब्दानुशासन का प्रारम्भ होता है ।".into(),
      "क".into(), "ख".into(), "ग".into(), "घ".into(), "ङ".into(), "च".into(),
      "प्रथम आह्निक".into(),
      "४२".into(),
      "दूसरा वाक्य ।नवम आह्निक".into(),
    ];
    let cleaned = clean_charudev_lines(&lines);
    assert!(cleaned.contains("अब शब्दानुशासन"));
    assert!(cleaned.contains("दूसरा वाक्य ।"));
    assert!(!cleaned.contains("प्रथम आह्निक"));
    assert!(!cleaned.contains("नवम आह्निक"));
    assert!(!cleaned.contains("\nक\n"));
  }
}
