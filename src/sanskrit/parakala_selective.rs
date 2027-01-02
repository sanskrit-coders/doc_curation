//! Selective Parakāla Maṭha 1941 *Bhagavadviṣayam* (`9k_sa` & `18k`) assembler
//! and bilingual-safe `9k_sa` Sanskrit hyphenator.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::sanskrit::fixer::devanagarify_telugu_markdown_text;
use crate::sanskrit::hyphenator::hyphene;
use crate::Result;

const C02_COUNTS: [usize; 10] = [11, 11, 11, 11, 11, 11, 13, 11, 11, 11];
const STD_COUNTS: [usize; 10] = [11; 10];
const TAMIL_DEVA_CHARS: &[char] = &['ऎ', 'ॆ', 'ऒ', 'ॊ', 'ऱ', 'ऴ', 'ऩ'];

#[derive(Clone, Debug, Default)]
pub struct AssembleParakalaStats {
  pub anchors_9k: usize,
  pub anchors_18k: usize,
  pub pages_9k: usize,
  pub pages_18k: usize,
  pub telugu_left: usize,
  pub tamil_left: usize,
}

pub fn centum_decade_counts(centum: usize) -> &'static [usize; 10] {
  if centum == 2 {
    &C02_COUNTS
  } else {
    &STD_COUNTS
  }
}

pub fn canonical_dp_number(centum: usize, decade: usize, verse: usize) -> Option<usize> {
  if !(1..=10).contains(&centum) || !(1..=10).contains(&decade) || verse == 0 {
    return None;
  }
  let prior_centums: usize = (1..centum)
    .map(|c| centum_decade_counts(c).iter().sum::<usize>())
    .sum();
  let dec_counts = centum_decade_counts(centum);
  if verse > dec_counts[decade - 1] {
    return None;
  }
  let prior_decades: usize = dec_counts[..decade - 1].iter().sum();
  Some(2791 + prior_centums + prior_decades + (verse - 1))
}

fn clean_and_dedupe_pages(lines_in: &[String]) -> String {
  static PAGE_RE: OnceLock<Regex> = OnceLock::new();
  static BLANK_RE: OnceLock<Regex> = OnceLock::new();
  let page_re = PAGE_RE.get_or_init(|| Regex::new(r"^\[\[P\d+\]\]$").unwrap());
  let blank_re = BLANK_RE.get_or_init(|| Regex::new(r"\n{3,}").unwrap());

  let mut res: Vec<String> = Vec::new();
  let mut prev_page: Option<String> = None;

  for ln in lines_in {
    let s = ln.trim();
    if page_re.is_match(s) {
      if prev_page.as_deref() == Some(s) {
        continue;
      }
      prev_page = Some(s.to_string());
      if res.last().map(|x| !x.is_empty()).unwrap_or(false) {
        res.push(String::new());
      }
      res.push(s.to_string());
      res.push(String::new());
    } else {
      res.push(ln.replace("||", "॥").replace('|', "।"));
    }
  }
  let joined = res.join("\n");
  let collapsed = blank_re.replace_all(&joined, "\n\n");
  format!("{}\n", collapsed.trim())
}

pub fn fix_unbalanced_asterisks(md_text: &str) -> String {
  static QUOTE_PAIR_RE: OnceLock<Regex> = OnceLock::new();
  static OPEN_STAR_RE: OnceLock<Regex> = OnceLock::new();
  static CLOSE_STAR_RE: OnceLock<Regex> = OnceLock::new();
  let pair_re = QUOTE_PAIR_RE.get_or_init(|| Regex::new(r"\*\s+([^*\n]+?)\s+\*").unwrap());
  let open_re = OPEN_STAR_RE.get_or_init(|| Regex::new(r"(^|[\s,(])\*\s*").unwrap());
  let close_re = CLOSE_STAR_RE.get_or_init(|| Regex::new(r"\s*\*($|[\s,.;:!?)])").unwrap());

  let mut out_paras = Vec::new();
  for p in md_text.split("\n\n") {
    if p.starts_with("+++") || p.starts_with("> **Source") {
      out_paras.push(p.to_string());
      continue;
    }
    let prot = p.replace("**", "\u{E000}");
    let cleaned = if prot.contains('*') {
      let s1 = pair_re.replace_all(&prot, "“$1”");
      if s1.contains('*') {
        let s2 = open_re.replace_all(&s1, "${1}“");
        let s3 = close_re.replace_all(&s2, "”${1}");
        s3.replace('*', "")
      } else {
        s1.into_owned()
      }
    } else {
      prot
    };
    out_paras.push(cleaned.replace('\u{E000}', "**"));
  }
  out_paras.join("\n\n")
}

pub fn split_and_clean_slices(centum: usize, raw_slices: &[&str]) -> (String, String) {
  static COMMENT_RE: OnceLock<Regex> = OnceLock::new();
  static CONT_NOTE_RE: OnceLock<Regex> = OnceLock::new();
  static PAGE_RE: OnceLock<Regex> = OnceLock::new();
  let comment_re = COMMENT_RE.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
  let cont_re =
    CONT_NOTE_RE.get_or_init(|| Regex::new(r"(?m)^\*\((?:continued|continues onto)[^\n]*\*$").unwrap());
  let page_re = PAGE_RE.get_or_init(|| Regex::new(r"^\[\[P\d+\]\]$").unwrap());
  let anchor_re =
    Regex::new(&format!(r"(?m)^\*\*(\d+)\s+\({centum}\.(\d+)\.(\d+)\)\.\*\*(.*)$")).unwrap();

  let joined = raw_slices.join("\n\n");
  let no_comments = comment_re.replace_all(&joined, "");
  let no_cont = cont_re.replace_all(&no_comments, "");
  let normalized = anchor_re
    .replace_all(&no_cont, |caps: &regex::Captures| {
      let dec: usize = caps[2].parse().unwrap_or(0);
      let v: usize = caps[3].parse().unwrap_or(0);
      let num = canonical_dp_number(centum, dec, v)
        .unwrap_or_else(|| caps[1].parse().unwrap_or(0));
      let rest = caps[4].trim_end().trim_end_matches('*').trim_end();
      format!("**{num} ({centum}.{dec}.{v}).**{rest}")
    })
    .replace("[...]", "…[[??]]");

  #[derive(Copy, Clone, Eq, PartialEq)]
  enum Layer {
    None,
    Skt9k,
    Comm18k,
  }

  let mut out_9k: Vec<String> = Vec::new();
  let mut out_18k: Vec<String> = Vec::new();
  let mut cur_target = Layer::None;
  let mut cur_page = String::new();

  for ln in normalized.lines() {
    let s = ln.trim();
    if page_re.is_match(s) {
      cur_page = s.to_string();
      match cur_target {
        Layer::Skt9k => out_9k.push(cur_page.clone()),
        Layer::Comm18k => out_18k.push(cur_page.clone()),
        Layer::None => {}
      }
      continue;
    }
    if s.starts_with("### ") || s.starts_with("## ") {
      let h = format!("## {}", s.trim_start_matches('#').trim());
      if h.contains("పెరియపరకాలస్వామి") || h.contains("రఙ్గరామానుజస్వామి") {
        continue;
      }
      if (h.contains("ఇరణ్డామ్") || h.contains("మూన్ఱామ్") || h.contains("నాన్గామ్") || h.contains("ఐన్దామ్"))
        && !h.contains("తిరువాయ్")
      {
        continue;
      }
      out_9k.push(format!("\n{h}"));
      out_18k.push(format!("\n{h}"));
      cur_target = Layer::None;
      continue;
    }
    if anchor_re.is_match(s) {
      out_9k.push(format!("\n{s}"));
      out_18k.push(format!("\n{s}"));
      cur_target = Layer::None;
      continue;
    }
    if s.starts_with("[[9k-Skt]]") {
      cur_target = Layer::Skt9k;
      if !cur_page.is_empty() {
        out_9k.push(cur_page.clone());
      }
      continue;
    }
    if s.starts_with("[[18k]]") {
      cur_target = Layer::Comm18k;
      if !cur_page.is_empty() {
        out_18k.push(cur_page.clone());
      }
      continue;
    }
    if s == "---" {
      continue;
    }
    match cur_target {
      Layer::Skt9k => out_9k.push(ln.to_string()),
      Layer::Comm18k => out_18k.push(ln.to_string()),
      Layer::None => {}
    }
  }

  (clean_and_dedupe_pages(&out_9k), clean_and_dedupe_pages(&out_18k))
}

pub fn finalize_parakala_markdown(frontmatter_and_source: &str, telugu_body: &str) -> String {
  let raw = format!("{frontmatter_and_source}{telugu_body}");
  let (deva, _) = devanagarify_telugu_markdown_text(&raw);
  fix_unbalanced_asterisks(&deva)
}

pub fn assemble_parakala_selective_centum(
  centum: usize,
  slice_paths: &[PathBuf],
  out_9k_path: &Path,
  out_18k_path: &Path,
  title: &str,
  source_note: &str,
  dry_run: bool,
) -> Result<AssembleParakalaStats> {
  let mut raw_strings = Vec::with_capacity(slice_paths.len());
  for p in slice_paths {
    raw_strings.push(fs::read_to_string(p)?);
  }
  let slice_refs: Vec<&str> = raw_strings.iter().map(|s| s.as_str()).collect();
  let (body_9k, body_18k) = split_and_clean_slices(centum, &slice_refs);

  let fm_9k = format!(
    "+++\ntitle = \"{title}\"\nauthor = \"नम्माळ्वार्; व्याख्या: रङ्गरामानुजमुनिः\"\nunicode_script = \"telugu\"\ntext_extraction_tools = [\"gemini-4-neon-low 20270102\"]\nproofreader = [\"Gemini 4 Neon\"]\n+++\n\n> **Source**: {source_note}\n\n"
  );
  let fm_18k = format!(
    "+++\ntitle = \"{title}\"\nauthor = \"नम्माळ्वार्; व्याख्या: पेरिय परकालस्वामी\"\nunicode_script = \"telugu\"\ntext_extraction_tools = [\"gemini-4-neon-low 20270102\"]\nproofreader = [\"Gemini 4 Neon\"]\n+++\n\n> **Source**: {source_note}\n\n"
  );

  let final_9k = finalize_parakala_markdown(&fm_9k, &body_9k);
  let final_18k = finalize_parakala_markdown(&fm_18k, &body_18k);

  if !dry_run {
    if let Some(p) = out_9k_path.parent() {
      fs::create_dir_all(p)?;
    }
    if let Some(p) = out_18k_path.parent() {
      fs::create_dir_all(p)?;
    }
    fs::write(out_9k_path, &final_9k)?;
    fs::write(out_18k_path, &final_18k)?;
  }

  let anchor_re = Regex::new(&format!(r"(?m)^\*\*\d+\s+\({centum}\.\d+\.\d+\)\.\*\*")).unwrap();
  let page_re = Regex::new(r"(?m)^\[\[P\d+\]\]$").unwrap();
  let count_range = |s: &str, lo: u32, hi: u32| -> usize {
    s.chars().filter(|&c| (lo..=hi).contains(&(c as u32))).count()
  };

  Ok(AssembleParakalaStats {
    anchors_9k: anchor_re.find_iter(&final_9k).count(),
    anchors_18k: anchor_re.find_iter(&final_18k).count(),
    pages_9k: page_re.find_iter(&final_9k).count(),
    pages_18k: page_re.find_iter(&final_18k).count(),
    telugu_left: count_range(&final_9k, 0x0C00, 0x0C7F) + count_range(&final_18k, 0x0C00, 0x0C7F),
    tamil_left: count_range(&final_9k, 0x0B80, 0x0BFF) + count_range(&final_18k, 0x0B80, 0x0BFF),
  })
}

pub fn is_tamil_deva_phrase(seg: &str) -> bool {
  if seg.chars().any(|c| TAMIL_DEVA_CHARS.contains(&c)) {
    return true;
  }
  let words: Vec<&str> = seg.split_whitespace().collect();
  if words.is_empty() {
    return false;
  }
  let tamil_endings = [
    "ळ्", "ळु", "दु", "तु", "न्", "र्", "य्", "वै", "लै", "रै", "दै", "टै", "क्कु", "आल्",
    "इल्",
  ];
  let tamil_starts = ["तिरु", "पॆरि", "अरुळि", "कॊण्ड", "मुऴु"];
  words.iter().any(|w| {
    tamil_endings.iter().any(|suf| w.ends_with(suf))
      || tamil_starts.iter().any(|pre| w.starts_with(pre))
  })
}

pub fn hyphenate_parakala_9k_skt_text(text: &str) -> String {
  static FM_RE: OnceLock<Regex> = OnceLock::new();
  static ANCHOR_RE: OnceLock<Regex> = OnceLock::new();
  static PAGE_RE: OnceLock<Regex> = OnceLock::new();
  static BRACKET_RE: OnceLock<Regex> = OnceLock::new();
  static TAG_RE: OnceLock<Regex> = OnceLock::new();
  static PAREN_RE: OnceLock<Regex> = OnceLock::new();
  static GLOSS_RE: OnceLock<Regex> = OnceLock::new();
  static TAMIL_WORD_RE: OnceLock<Regex> = OnceLock::new();
  static ASCII_RE: OnceLock<Regex> = OnceLock::new();

  let fm_re = FM_RE.get_or_init(|| Regex::new(r"(?s)^(\+\+\+\n.*?\n\+\+\+\n+)").unwrap());
  let anchor_re = ANCHOR_RE.get_or_init(|| Regex::new(r"^\*\*\d+\s+\(\d+\.\d+\.\d+\)\.\*\*").unwrap());
  let page_re = PAGE_RE.get_or_init(|| Regex::new(r"^\[\[P\d+\]\]$").unwrap());
  let bracket_re = BRACKET_RE.get_or_init(|| Regex::new(r"\[\[[^\]]+\]\]").unwrap());
  let tag_re = TAG_RE.get_or_init(|| Regex::new(r"^\(?(?:ऒ|ओ)\)?(?:\.—|[\.—\-]+)").unwrap());
  let paren_re = PAREN_RE.get_or_init(|| Regex::new(r"\([^()]+\)").unwrap());
  let gloss_re = GLOSS_RE.get_or_init(|| {
    Regex::new(r"(?m)(^|[,.;:\n(“])([^,.;:\n()“”—–\-]+?)(\s+[—–\-]\s+)").unwrap()
  });
  let tamil_word_re = TAMIL_WORD_RE.get_or_init(|| {
    Regex::new(r"[^\s()\[\]“”।॥,.—–\-]*[ऎॆऒॊऱऴऩ][^\s()\[\]“”।॥,.—–\-]*").unwrap()
  });
  let ascii_re = ASCII_RE.get_or_init(|| Regex::new(r"\b[A-Za-z][A-Za-z0-9._:/\-]*\b").unwrap());

  let (fm, body) = if let Some(m) = fm_re.find(text) {
    (&text[..m.end()], &text[m.end()..])
  } else {
    ("", text)
  };

  let mut tokens_map: Vec<(String, String)> = Vec::new();
  let mut skip_paras: HashMap<usize, String> = HashMap::new();
  let mut add_mask = |val: &str| -> String {
    let key = format!("ZMASKZ{:05}Z", tokens_map.len());
    tokens_map.push((key.clone(), val.to_string()));
    key
  };

  let mut masked_paras = Vec::new();
  for (idx, p) in body.split("\n\n").enumerate() {
    let s = p.trim();
    if s.starts_with("> **Source**:")
      || s.starts_with("## ")
      || s.starts_with("### ")
      || anchor_re.is_match(s)
      || page_re.is_match(s)
      || s.contains("अरुळिच्चॆय्त")
      || s.contains("अवतारिकै")
    {
      skip_paras.insert(idx, p.to_string());
      masked_paras.push(format!("ZSKIPPARAZ{idx:05}Z"));
      continue;
    }

    let p1 = bracket_re
      .replace_all(p, |caps: &regex::Captures| add_mask(&caps[0]))
      .into_owned();
    let p2 = tag_re
      .replace_all(&p1, |caps: &regex::Captures| add_mask(&caps[0]))
      .into_owned();
    let p3 = paren_re
      .replace_all(&p2, |caps: &regex::Captures| {
        if is_tamil_deva_phrase(&caps[0]) {
          add_mask(&caps[0])
        } else {
          caps[0].to_string()
        }
      })
      .into_owned();
    let p4 = gloss_re
      .replace_all(&p3, |caps: &regex::Captures| {
        if is_tamil_deva_phrase(&caps[2]) {
          format!("{}{}{}", &caps[1], add_mask(&caps[2]), &caps[3])
        } else {
          caps[0].to_string()
        }
      })
      .into_owned();
    let p5 = tamil_word_re
      .replace_all(&p4, |caps: &regex::Captures| add_mask(&caps[0]))
      .into_owned();
    let p6 = ascii_re
      .replace_all(&p5, |caps: &regex::Captures| add_mask(&caps[0]))
      .into_owned();
    masked_paras.push(p6);
  }

  let mut out = hyphene(&masked_paras.join("\n\n"), true);
  for (idx, orig_p) in skip_paras {
    let key = format!("ZSKIPPARAZ{idx:05}Z");
    out = out.replace(&key, &orig_p);
  }
  for (key, val) in tokens_map.into_iter().rev() {
    out = out.replace(&key, &val);
  }
  format!("{fm}{out}")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_canonical_dp_number_centum2_and_centum3() {
    assert_eq!(canonical_dp_number(1, 1, 1), Some(2791));
    assert_eq!(canonical_dp_number(2, 1, 1), Some(2901));
    assert_eq!(canonical_dp_number(2, 7, 13), Some(2979));
    assert_eq!(canonical_dp_number(2, 8, 1), Some(2980));
    assert_eq!(canonical_dp_number(2, 10, 11), Some(3012));
    assert_eq!(canonical_dp_number(3, 1, 1), Some(3013));
    assert_eq!(canonical_dp_number(5, 10, 11), Some(3342));
  }

  #[test]
  fn test_assemble_parakala_selective_centum_split_and_devanagarify() {
    let tmp = std::env::temp_dir().join("bv_parakala_assemble_unit");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let s1 = tmp.join("slice1.md");
    let out_9k = tmp.join("out_9k.md");
    let out_18k = tmp.join("out_18k.md");
    fs::write(
      &s1,
      "\
[[P224]]

### ఇరణ్డామ్పత్తు - ముదల్ తిరువాయ్మొఴి

**2785 (2.1.1).** వాయున్దిరైయుకళుమ్

[[9k-Skt]]

ఒ.— *నిద్రావిచ్ఛేదకత్వా* ద్ భగవద్విరహదశాయాః. ౧.

[[18k]]

ప.— ఇప్పడి ముదఱ్పత్తిల్.

[[P225]]

*(continued: 18k)*

ఇదిల్ ముదఱ్పాట్టిల్. ౧.
",
    )
    .unwrap();
    let st = assemble_parakala_selective_centum(
      2,
      &[s1],
      &out_9k,
      &out_18k,
      "०२ द्वितीयपत्तु",
      "`dummy`",
      false,
    )
    .unwrap();
    assert_eq!(st.anchors_9k, 1);
    assert_eq!(st.anchors_18k, 1);
    assert_eq!(st.telugu_left, 0);
    assert_eq!(st.tamil_left, 0);
    let r9 = fs::read_to_string(&out_9k).unwrap();
    let r18 = fs::read_to_string(&out_18k).unwrap();
    assert!(r9.contains("**2901 (2.1.1).**"));
    assert!(r9.contains("“निद्राविच्छेदकत्वा” द्"));
    assert!(!r9.contains("इप्पडि मुदऱ्पत्तिल्"));
    assert!(r18.contains("इप्पडि मुदऱ्पत्तिल्"));
    assert!(!r18.contains("continued: 18k"));
    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_hyphenate_parakala_9k_skt_preserves_tamil_pratikas_and_markers() {
    let sample = "\
+++
title = \"09\"
+++

> **Source**: dummy

**3557 (9.1.1).** कॊण्डपॆण्डिर्

[[P3]]

ऒ.— (कॊण्डपॆण्डिरिति) कादल् मऱ्ऱु यादुम् इल्लै - अतिरिक्तोऽनुरागः, ऎण् तिशैयुम् - अष्टदिग्वर्तिपदार्थान्। १।
";
    let out = hyphenate_parakala_9k_skt_text(sample);
    assert!(!out.contains("ZMASKZ"));
    assert!(!out.contains("ZSKIPPARAZ"));
    assert!(out.contains("**3557 (9.1.1).** कॊण्डपॆण्डिर्"));
    assert!(out.contains("(कॊण्डपॆण्डिरिति)"));
    assert!(out.contains("कादल् मऱ्ऱु यादुम् इल्लै -"));
    assert!(out.contains("ऎण् तिशैयुम् -"));
    assert!(out.contains("[[P3]]"));
  }
}
