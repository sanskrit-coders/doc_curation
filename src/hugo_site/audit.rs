//! Port of `doc_curation.hugo_site.audit`.

use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::hugo_site::{md_to_site_path, SITE_BASE, VISHVASA_DIR, expanduser};

fn toml_fm_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"(?s)^\+\+\+\r?\n(.*?)\r?\n\+\+\+").unwrap())
}
fn yaml_fm_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"(?s)^---\r?\n(.*?)\r?\n---").unwrap())
}
fn fm_title_line_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r#"(?im)^\s*title\s*[:=]\s*["']?([^"'\r\n]+)"#).unwrap())
}
fn details_open_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"<details\b").unwrap())
}
fn details_close_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"</details>").unwrap())
}
fn pramana_url_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  // Match indike.org/pramana/<node>
  R.get_or_init(|| Regex::new(r"https?://indike\.org/pramana/([A-Za-z0-9._\-]+)").unwrap())
}

static STATIC_SITE_ROOTS: &[&str] = &["book-pub"];

fn is_hidden(path: &Path, root: &Path) -> bool {
  let rel = path.strip_prefix(root).unwrap_or(path);
  rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
}

pub fn norm_sanskrit_skeleton(text: &str) -> String {
  let mut s = text.to_string();
  let has_deva = s.chars().any(|ch| ('\u{0900}'..='\u{097F}').contains(&ch));
  if has_deva {
    // sanscript 0.2: try transliterate with Scheme enums
    s = sanscript::transliterate(&s, sanscript::Scheme::Devanagari, sanscript::Scheme::Iast);
  }
  use unicode_normalization::UnicodeNormalization;
  let nfkd: String = s.nfkd().collect();
  let mut out: String = nfkd.chars().filter(|c| unicode_normalization::char::canonical_combining_class(*c) == 0).collect();
  out = out.to_lowercase();
  for (src, dst) in [
    ("sh","s"),("ch","c"),("kh","k"),("gh","g"),("th","t"),("dh","d"),("ph","p"),("bh","b"),
    ("jn","gn"),("zh","l"),("au","u"),("ai","i"),("x","ks"),("v","w"),
  ] { out = out.replace(src, dst); }
  let re_iy = Regex::new(r"[iy]+").unwrap();
  out = re_iy.replace_all(&out, "i").to_string();
  let re_non = Regex::new(r"[^a-z0-9]+").unwrap();
  re_non.replace_all(&out, "").to_string()
}

pub fn tokenize_dup_query(query_parts: &[String], min_token_len: usize) -> Vec<String> {
  let mut tokens: Vec<String> = Vec::new();
  for item in query_parts {
    for part in item.split(|c: char| [' ','/','_','.',',',';',':','-','(',')','[',']'].contains(&c)) {
      let sk = norm_sanskrit_skeleton(part);
      if sk.chars().count() >= min_token_len && !tokens.contains(&sk) {
        tokens.push(sk);
      }
    }
  }
  tokens
}
