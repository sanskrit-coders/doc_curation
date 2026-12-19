//! Port of `doc_curation.hugo_site.audit`.

use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::hugo_site::{md_to_site_path, SITE_BASE, expanduser};
use crate::hugo_site::vv_pdf_library::DEFAULT_GS_DIR;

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
  R.get_or_init(|| Regex::new(r"https?://indike\.org/pramana/([A-Za-z0-9._!*~@\-]+)").unwrap())
}

static STATIC_SITE_ROOTS: &[&str] = &["book-pub"];

fn is_hidden(path: &Path, root: &Path) -> bool {
  let rel = path.strip_prefix(root).unwrap_or(path);
  rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
}

fn re_iy() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"[iy]+").unwrap())
}
fn re_non_alnum() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"[^a-z0-9]+").unwrap())
}
fn re_non_alnum_keep_space() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"[^a-z0-9 ]+").unwrap())
}

static INDIC_SCRIPT_RANGES: &[(&str, u32, u32)] = &[
  ("devanagari", 0x0900, 0x097F),
  ("bengali", 0x0980, 0x09FF),
  ("gurmukhi", 0x0A00, 0x0A7F),
  ("gujarati", 0x0A80, 0x0AFF),
  ("oriya", 0x0B00, 0x0B7F),
  ("tamil", 0x0B80, 0x0BFF),
  ("telugu", 0x0C00, 0x0C7F),
  ("kannada", 0x0C80, 0x0CFF),
  ("malayalam", 0x0D00, 0x0D7F),
  ("grantha", 0x11300, 0x1137F),
];

fn transliterate_indic_to_iast(text: &str) -> String {
  let mut present: Vec<&'static str> = Vec::new();
  for ch in text.chars() {
    let cp = ch as u32;
    if cp < 0x0900 { continue; }
    for &(scheme, lo, hi) in INDIC_SCRIPT_RANGES {
      if cp >= lo && cp <= hi && !present.contains(&scheme) {
        present.push(scheme);
        break;
      }
    }
    if present.len() == INDIC_SCRIPT_RANGES.len() { break; }
  }
  let mut s = text.to_string();
  for scheme in present {
    if let Some(tr) = sanscript::transliterate_named(&s, scheme, "iast") {
      s = tr;
    }
  }
  s
}

fn fold_sanskrit_iast(text: &str, keep_spaces: bool) -> String {
  let s = transliterate_indic_to_iast(text);
  use unicode_normalization::UnicodeNormalization;
  let mut folded = String::with_capacity(s.len());
  for c in s.nfkd() {
    if unicode_normalization::char::canonical_combining_class(c) == 0 {
      for lc in c.to_lowercase() {
        folded.push(lc);
      }
    }
  }
  // Single-pass digraph/vowel folding.
  let bytes = folded.as_bytes();
  let mut out = String::with_capacity(bytes.len());
  let mut i = 0;
  while i < bytes.len() {
    if i + 1 < bytes.len() {
      let pair = &bytes[i..i + 2];
      let repl = match pair {
        b"sh" => Some('s'),
        b"ch" => Some('c'),
        b"kh" => Some('k'),
        b"gh" => Some('g'),
        b"th" => Some('t'),
        b"dh" => Some('d'),
        b"ph" => Some('p'),
        b"bh" => Some('b'),
        b"au" => Some('u'),
        b"ai" => Some('i'),
        b"zh" => Some('l'),
        _ => None,
      };
      if let Some(ch) = repl {
        out.push(ch);
        i += 2;
        continue;
      }
      if pair == b"jn" {
        out.push_str("gn");
        i += 2;
        continue;
      }
    }
    let b = bytes[i];
    if b == b'x' {
      out.push_str("ks");
      i += 1;
    } else if b == b'v' {
      out.push('w');
      i += 1;
    } else if !bytes[i].is_ascii() {
      // Advance over full UTF-8 char; emit separator on whitespace/punctuation when tokenizing.
      let ch = folded[i..].chars().next().unwrap();
      if keep_spaces && !ch.is_alphanumeric() {
        out.push(' ');
      }
      i += ch.len_utf8();
    } else if keep_spaces && !b.is_ascii_alphanumeric() {
      out.push(' ');
      i += 1;
    } else {
      out.push(b as char);
      i += 1;
    }
  }
  let out = re_iy().replace_all(&out, "i");
  if keep_spaces {
    re_non_alnum_keep_space().replace_all(&out, " ").to_string()
  } else {
    re_non_alnum().replace_all(&out, "").to_string()
  }
}

pub fn norm_sanskrit_skeleton(text: &str) -> String {
  fold_sanskrit_iast(text, false)
}

pub fn tokenize_dup_query(query_parts: &[String], min_token_len: usize) -> Vec<String> {
  const MAX_TOKENS: usize = 128;
  let mut tokens: Vec<String> = Vec::new();
  let mut seen: HashSet<String> = HashSet::new();
  for item in query_parts {
    let folded = fold_sanskrit_iast(item, true);
    for sk in folded.split_whitespace() {
      if sk.chars().count() >= min_token_len && seen.insert(sk.to_string()) {
        tokens.push(sk.to_string());
        if tokens.len() >= MAX_TOKENS {
          return tokens;
        }
      }
    }
  }
  tokens
}

#[derive(Debug, Clone)]
pub struct SkippedIntroHit {
  pub source_path: String,
  pub site_path: String,
  pub keyword: String,
  pub sample: String,
}

#[derive(Debug, Clone, Default)]
pub struct AuditReport {
  pub collisions: Vec<(String, String)>,
  pub missing_index: Vec<String>,
  pub bad_frontmatter: Vec<(String, String)>,
  pub unbalanced_details: Vec<(String, i64, i64)>,
  pub duplicate_pramana: HashMap<String, Vec<String>>,
  pub catalog_new: Vec<HashMap<String, String>>,
  pub catalog_moved: HashMap<String, (String, String)>,
  pub catalog_multi_url: Vec<(String, String)>,
  pub catalog_dead_urls: Vec<(String, String)>,
  pub catalog_collisions: HashMap<String, Vec<String>>,
  pub skipped_intros: Vec<SkippedIntroHit>,
}

impl AuditReport {
  pub fn ok(&self) -> bool {
    self.collisions.is_empty() && self.missing_index.is_empty() && self.bad_frontmatter.is_empty()
      && self.unbalanced_details.is_empty() && self.duplicate_pramana.is_empty() && self.catalog_new.is_empty()
      && self.catalog_moved.is_empty() && self.catalog_multi_url.is_empty() && self.catalog_dead_urls.is_empty()
      && self.catalog_collisions.is_empty() && self.skipped_intros.is_empty()
  }
}

fn walk_dir_sorted(root: &Path) -> Vec<PathBuf> {
  let mut out = Vec::new();
  let mut stack = vec![root.to_path_buf()];
  while let Some(p) = stack.pop() {
    out.push(p.clone());
    if p.is_dir() {
      let mut kids: Vec<PathBuf> = fs::read_dir(&p).ok().into_iter().flat_map(|rd| rd.flatten()).map(|e| e.path()).collect();
      kids.sort();
      // push in reverse so sorted order pops
      for k in kids.into_iter().rev() { stack.push(k); }
    }
  }
  out
}

pub fn audit_hugo_collisions(roots: &[String]) -> Vec<(String, String)> {
  let mut collisions: Vec<(String, String)> = Vec::new();
  for raw_root in roots {
    let root = PathBuf::from(raw_root);
    if !root.is_dir() { continue; }
    let mut dirs: Vec<PathBuf> = walk_dir_sorted(&root).into_iter().filter(|p| p.is_dir()).collect();
    dirs.sort();
    for d in dirs {
      if is_hidden(&d, &root) { continue; }
      let sibling_md = d.parent().unwrap_or(&root).join(format!("{}.md", d.file_name().unwrap().to_string_lossy()));
      if sibling_md.is_file() {
        collisions.push((d.to_string_lossy().to_string(), sibling_md.to_string_lossy().to_string()));
      }
    }
  }
  collisions
}

pub fn audit_markdown_tree(roots: &[String], check_missing_index: bool, check_frontmatter: bool, check_details_balance: bool) -> AuditReport {
  let mut report = AuditReport::default();
  report.collisions = audit_hugo_collisions(roots);
  for raw_root in roots {
    let root = PathBuf::from(raw_root);
    if !root.is_dir() { continue; }
    if check_missing_index {
      let mut dirs: Vec<PathBuf> = walk_dir_sorted(&root).into_iter().filter(|p| p.is_dir()).collect();
      dirs.sort();
      for d in dirs {
        if is_hidden(&d, &root) { continue; }
        let has_md = walk_dir_sorted(&d).into_iter().any(|f| {
          f.is_file() && f.extension().and_then(|s| s.to_str()) == Some("md")
            && f.file_name().and_then(|s| s.to_str()) != Some("_index.md")
            && !is_hidden(&f, &root)
        });
        if has_md && !d.join("_index.md").is_file() && !d.join("index.md").is_file() {
          report.missing_index.push(d.to_string_lossy().to_string());
        }
      }
    }
    let mut files: Vec<PathBuf> = walk_dir_sorted(&root).into_iter().filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("md")).collect();
    files.sort();
    for f in files {
      if is_hidden(&f, &root) { continue; }
      let txt = fs::read_to_string(&f).unwrap_or_default();
      if check_frontmatter {
        if let Some(m) = toml_fm_re().captures(&txt) {
          let fm = m.get(1).map(|x| x.as_str()).unwrap_or("");
          match fm.parse::<toml::Value>() {
            Ok(v) => {
              let has_title = v.as_table().map(|t| t.contains_key("title")).unwrap_or(false);
              if !has_title { report.bad_frontmatter.push((f.to_string_lossy().to_string(), "missing title".to_string())); }
            }
            Err(e) => { report.bad_frontmatter.push((f.to_string_lossy().to_string(), format!("TOML error: {}", e))); }
          }
        } else if !yaml_fm_re().is_match(&txt) {
          report.bad_frontmatter.push((f.to_string_lossy().to_string(), "missing frontmatter".to_string()));
        }
      }
      if check_details_balance {
        let opens = details_open_re().find_iter(&txt).count() as i64;
        let closes = details_close_re().find_iter(&txt).count() as i64;
        if opens != closes {
          report.unbalanced_details.push((f.to_string_lossy().to_string(), opens, closes));
        }
      }
    }
  }
  report
}

pub fn audit_duplicate_pramana_urls(vishvasa_dir: &str, repos: Option<&[String]>) -> HashMap<String, Vec<String>> {
  let root = PathBuf::from(expanduser(vishvasa_dir));
  let mut seen: HashMap<String, Vec<String>> = HashMap::new();
  let content_dirs: Vec<PathBuf> = if let Some(repos) = repos {
    repos.iter().map(|r| root.join(r).join("content")).collect()
  } else {
    let mut v: Vec<PathBuf> = fs::read_dir(&root).ok().into_iter().flat_map(|rd| rd.flatten())
      .map(|e| e.path().join("content")).filter(|p| p.is_dir()).collect();
    v.sort();
    v
  };
  for cdir in content_dirs {
    if !cdir.is_dir() { continue; }
    let mut idxs: Vec<PathBuf> = walk_dir_sorted(&cdir).into_iter().filter(|p| p.is_file() && p.file_name().and_then(|s| s.to_str()) == Some("_index.md")).collect();
    idxs.sort();
    for idx in idxs {
      if is_hidden(&idx, &cdir) { continue; }
      let txt = fs::read_to_string(&idx).unwrap_or_default();
      if !txt.contains("indike.org/pramana/") { continue; }
      for cap in pramana_url_re().captures_iter(&txt) {
        let mut node = cap.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        node = node.trim_end_matches(&[')', '.', ',', ';', ':', ']'][..]).to_string();
        if node.is_empty() || node.starts_with("api/") { continue; }
        let paths = seen.entry(node).or_insert_with(Vec::new);
        let s = idx.to_string_lossy().to_string();
        if !paths.contains(&s) { paths.push(s); }
      }
    }
  }
  // Exclude parent-child nesting where child _index.md re-cites its ancestor's node
  let mut dups: HashMap<String, Vec<String>> = HashMap::new();
  let mut keys: Vec<String> = seen.keys().cloned().collect();
  keys.sort();
  for node in keys {
    let mut paths = seen.get(&node).cloned().unwrap_or_default();
    paths.sort_by_key(|p| PathBuf::from(p).components().count());
    let mut independent: Vec<String> = Vec::new();
    for p in paths {
      let ppath = PathBuf::from(&p);
      let is_child = independent.iter().any(|anc| {
        let apar = PathBuf::from(anc).parent().map(|x| x.to_path_buf());
        if let Some(ap) = apar { ppath.starts_with(&ap) && ppath != ap } else { false }
      });
      if !is_child { independent.push(p); }
    }
    if independent.len() > 1 { dups.insert(node, independent); }
  }
  dups
}

pub fn find_vishvasa_duplicates_batch(queries: &[Vec<String>], vishvasa_dir: &str, min_token_len: usize, limit: usize) -> Vec<Vec<(String, String, String)>> {
  let tokenized: Vec<Vec<String>> = queries.iter().map(|q| tokenize_dup_query(q, min_token_len)).collect();
  if tokenized.iter().all(|t| t.is_empty()) {
    return vec![Vec::new(); queries.len()];
  }
  let root = PathBuf::from(expanduser(vishvasa_dir));
  let skip_dir_names: HashSet<&str> = [".git", "node_modules", "themes", ".hugo_build_lock", "images"].into_iter().collect();
  let mut entries: Vec<(String, String, String)> = Vec::new(); // rel, title, hay
  let mut content_dirs: Vec<PathBuf> = fs::read_dir(&root).ok().into_iter().flat_map(|rd| rd.flatten())
    .map(|e| e.path().join("content")).filter(|p| p.is_dir()).collect();
  content_dirs.sort();
  for cdir in content_dirs {
    let parent_name = cdir.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("").to_string();
    if parent_name.starts_with("vishvAsa.github") { continue; }
    // walk
    let mut stack = vec![cdir.clone()];
    let mut all_files: Vec<PathBuf> = Vec::new();
    while let Some(cur) = stack.pop() {
      let mut kids: Vec<PathBuf> = fs::read_dir(&cur).ok().into_iter().flat_map(|rd| rd.flatten()).map(|e| e.path()).collect();
      kids.sort();
      for k in kids {
        if k.is_dir() {
          let name = k.file_name().and_then(|s| s.to_str()).unwrap_or("");
          if skip_dir_names.contains(name) || name.starts_with('.') || name.starts_with("build_") { continue; }
          stack.push(k);
        } else if k.is_file() && k.extension().and_then(|s| s.to_str()) == Some("md") {
          all_files.push(k);
        }
      }
    }
    all_files.sort();
    for fpath in all_files {
      let rel = match fpath.strip_prefix(&root) { Ok(p) => p.to_string_lossy().to_string(), Err(_) => fpath.to_string_lossy().to_string() };
      let mut title = String::new();
      if let Ok(txt) = fs::read_to_string(&fpath) {
        let head: String = txt.chars().take(600).collect();
        if let Some(cap) = fm_title_line_re().captures(&head) {
          title = cap.get(1).map(|m| m.as_str()).unwrap_or("").trim().to_string();
        }
      }
      let hay = norm_sanskrit_skeleton(&format!("{} {}", rel, title));
      entries.push((rel, title, hay));
    }
  }

  let mut results: Vec<Vec<(String, String, String)>> = Vec::new();
  for tokens in tokenized {
    if tokens.is_empty() { results.push(Vec::new()); continue; }
    let mut hits: Vec<(i64, usize, String, String, String)> = Vec::new();
    for (rel, title, hay) in &entries {
      let mut score: i64 = 0;
      for tok in &tokens { if hay.contains(tok.as_str()) { score += 1; } }
      let ok = score == tokens.len() as i64 || (tokens.len() >= 3 && score >= (tokens.len() as i64 - 1));
      if ok {
        let url = md_to_site_path(rel, SITE_BASE);
        hits.push((-score, rel.len(), rel.clone(), title.clone(), url));
      }
    }
    hits.sort();
    hits.truncate(limit);
    results.push(hits.into_iter().map(|(_,_,rel,title,url)| (rel,title,url)).collect());
  }
  results
}

pub fn find_vishvasa_duplicates(query_parts: &[String], vishvasa_dir: &str, min_token_len: usize, limit: usize) -> Vec<(String, String, String)> {
  let batch = find_vishvasa_duplicates_batch(&[query_parts.to_vec()], vishvasa_dir, min_token_len, limit);
  batch.into_iter().next().unwrap_or_default()
}

fn is_content_stopword(sk: &str) -> bool {
  matches!(
    sk,
    "the" | "and" | "for" | "wit" | "from" | "tat" | "tis" | "wic" | "haw" | "has"
      | "are" | "was" | "were" | "ben" | "into" | "onto" | "upon" | "abut"
      | "page" | "pages" | "wolume" | "editi" | "edition" | "printed" | "sanskrit"
      | "englis" | "indi" | "hindi" | "tamil" | "telugu" | "kannada" | "utor" | "author"
      | "title" | "pres" | "press" | "publisd" | "published" | "librari" | "arciw"
      | "uniwersiti" | "sri" | "ata" | "tatra" | "iata" | "tata" | "ewam" | "bawati"
      | "siat" | "iti" | "nasti" | "asti" | "details" | "sumari" | "tp" | "tps"
      | "wiswasa" | "gitub" | "content" | "indeks" | "surce" | "buk" | "series"
      | "trust" | "public" | "digitized" | "egangotri" | "colection" | "colektion"
  )
}

struct ContentQueryFeatures {
  tokens: Vec<String>,
  bigrams: Vec<String>,
}

fn extract_content_query_features(
  query: &str,
  min_token_len: usize,
  max_query_tokens: usize,
) -> ContentQueryFeatures {
  let folded = fold_sanskrit_iast(query, true);
  let mut seq: Vec<String> = Vec::new();
  for w in folded.split_whitespace() {
    if w.chars().count() >= min_token_len && !is_content_stopword(w) {
      seq.push(w.to_string());
    }
  }
  if seq.is_empty() {
    return ContentQueryFeatures { tokens: Vec::new(), bigrams: Vec::new() };
  }
  // Collect distinctive bigrams from adjacent non-stopword tokens across start/middle/end.
  let mut bigram_seen: HashSet<String> = HashSet::new();
  let mut bigrams: Vec<String> = Vec::new();
  for pair in seq.windows(2) {
    let bg = format!("{}{}", pair[0], pair[1]);
    if bg.len() >= 10 && bigram_seen.insert(bg.clone()) {
      bigrams.push(bg);
      if bigrams.len() >= 24 {
        break;
      }
    }
  }
  // Deduplicate tokens while preferring distinctive (>=7 chars or digits) and sampling across length.
  let mut unique_seen: HashSet<String> = HashSet::new();
  let mut all_unique: Vec<String> = Vec::new();
  for t in &seq {
    if unique_seen.insert(t.clone()) {
      all_unique.push(t.clone());
    }
  }
  if all_unique.len() <= max_query_tokens {
    return ContentQueryFeatures { tokens: all_unique, bigrams };
  }
  // Keep top distinctive tokens (long or numeric), preserving even coverage via stride sampling.
  let mut distinctive: Vec<String> = all_unique
    .iter()
    .filter(|t| t.len() >= 7 || t.chars().any(|c| c.is_ascii_digit()))
    .cloned()
    .collect();
  if distinctive.len() < max_query_tokens {
    for t in &all_unique {
      if t.len() < 7 && !t.chars().any(|c| c.is_ascii_digit()) {
        distinctive.push(t.clone());
        if distinctive.len() >= max_query_tokens * 2 {
          break;
        }
      }
    }
  }
  if distinctive.len() > max_query_tokens {
    let step = distinctive.len() as f64 / max_query_tokens as f64;
    let mut sampled: Vec<String> = Vec::with_capacity(max_query_tokens);
    for i in 0..max_query_tokens {
      let idx = ((i as f64) * step) as usize;
      if let Some(tok) = distinctive.get(idx) {
        sampled.push(tok.clone());
      }
    }
    distinctive = sampled;
  }
  ContentQueryFeatures { tokens: distinctive, bigrams }
}

fn read_sampled_markdown(path: &Path) -> String {
  use std::io::{Read, Seek, SeekFrom};
  let Ok(mut f) = fs::File::open(path) else {
    return String::new();
  };
  let len = f.metadata().map(|m| m.len()).unwrap_or(0);
  if len <= 48 * 1024 {
    let mut buf = Vec::with_capacity(len as usize);
    let _ = f.read_to_end(&mut buf);
    return String::from_utf8_lossy(&buf).into_owned();
  }
  let mut out = String::new();
  let mut head = vec![0u8; 16 * 1024];
  if let Ok(n) = f.read(&mut head) {
    out.push_str(&String::from_utf8_lossy(&head[..n]));
  }
  out.push('\n');
  let mid_pos = len / 2;
  if f.seek(SeekFrom::Start(mid_pos)).is_ok() {
    let mut mid = vec![0u8; 8 * 1024];
    if let Ok(n) = f.read(&mut mid) {
      out.push_str(&String::from_utf8_lossy(&mid[..n]));
    }
  }
  out.push('\n');
  let tail_pos = len.saturating_sub(8 * 1024);
  if f.seek(SeekFrom::Start(tail_pos)).is_ok() {
    let mut tail = vec![0u8; 8 * 1024];
    if let Ok(n) = f.read(&mut tail) {
      out.push_str(&String::from_utf8_lossy(&tail[..n]));
    }
  }
  out
}

/// Content-aware cross-repo duplicate/conversion finder for `vishvAsa/*/content`.
/// Normalizes Devanagari, Telugu, Kannada, Tamil, Malayalam, Bengali, Gujarati,
/// Oriya, Grantha, IAST, and HK text into phonetic skeletons across path, title,
/// and sampled body (head + middle + tail) of every non-hidden `.md` file.
/// Returns `(rel_path, title, site_url, score, total_query_tokens)` per query.
pub fn find_vishvasa_content_duplicates_batch(
  queries: &[String],
  vishvasa_dir: &str,
  repos: Option<&[String]>,
  min_token_len: usize,
  max_query_tokens: usize,
  limit: usize,
) -> Vec<Vec<(String, String, String, usize, usize)>> {
  let features: Vec<ContentQueryFeatures> = queries
    .iter()
    .map(|q| extract_content_query_features(q, min_token_len, max_query_tokens))
    .collect();
  if features.iter().all(|f| f.tokens.is_empty()) {
    return vec![Vec::new(); queries.len()];
  }

  let root = PathBuf::from(expanduser(vishvasa_dir));
  let skip_dir_names: HashSet<&str> =
    [".git", "node_modules", "themes", ".hugo_build_lock", "images"].into_iter().collect();

  let content_dirs: Vec<PathBuf> = if let Some(rs) = repos {
    rs.iter().map(|r| root.join(r).join("content")).filter(|p| p.is_dir()).collect()
  } else {
    let mut v: Vec<PathBuf> = fs::read_dir(&root)
      .ok()
      .into_iter()
      .flat_map(|rd| rd.flatten())
      .map(|e| e.path().join("content"))
      .filter(|p| p.is_dir())
      .collect();
    v.sort();
    v
  };

  let mut results: Vec<Vec<(usize, usize, usize, String, String, String)>> =
    vec![Vec::new(); queries.len()];

  for cdir in content_dirs {
    let parent_name = cdir
      .parent()
      .and_then(|p| p.file_name())
      .and_then(|s| s.to_str())
      .unwrap_or("");
    if parent_name.starts_with("vishvAsa.github") {
      continue;
    }
    let mut stack = vec![cdir];
    let mut all_files: Vec<PathBuf> = Vec::new();
    while let Some(cur) = stack.pop() {
      let mut kids: Vec<PathBuf> =
        fs::read_dir(&cur).ok().into_iter().flat_map(|rd| rd.flatten()).map(|e| e.path()).collect();
      kids.sort();
      for k in kids {
        if k.is_dir() {
          let name = k.file_name().and_then(|s| s.to_str()).unwrap_or("");
          if skip_dir_names.contains(name) || name.starts_with('.') || name.starts_with("build_") {
            continue;
          }
          stack.push(k);
        } else if k.is_file() && k.extension().and_then(|s| s.to_str()) == Some("md") {
          all_files.push(k);
        }
      }
    }
    all_files.sort();
    for fpath in all_files {
      let rel = match fpath.strip_prefix(&root) {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(_) => fpath.to_string_lossy().to_string(),
      };
      let body = read_sampled_markdown(&fpath);
      let head: String = body.chars().take(600).collect();
      let title = fm_title_line_re()
        .captures(&head)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_default();
      let folded = fold_sanskrit_iast(&format!("{} {} {}", rel, title, body), true);
      let mut file_tokens: HashSet<&str> = HashSet::new();
      let mut compact = String::with_capacity(folded.len());
      for tok in folded.split_whitespace() {
        file_tokens.insert(tok);
        compact.push_str(tok);
      }

      for (qi, feat) in features.iter().enumerate() {
        if feat.tokens.is_empty() {
          continue;
        }
        let tok_hits = feat.tokens.iter().filter(|t| file_tokens.contains(t.as_str())).count();
        let min_req = if feat.tokens.len() <= 4 {
          feat.tokens.len().min(2)
        } else {
          (feat.tokens.len() / 4).max(3).min(6)
        };
        if tok_hits < min_req {
          continue;
        }
        let bigram_hits = feat.bigrams.iter().filter(|bg| compact.contains(bg.as_str())).count();
        let score = tok_hits + 2 * bigram_hits;
        let url = md_to_site_path(&rel, SITE_BASE);
        results[qi].push((score, tok_hits, rel.len(), rel.clone(), title.clone(), url));
      }
    }
  }

  results
    .into_iter()
    .enumerate()
    .map(|(qi, mut hits)| {
      hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)));
      hits.truncate(limit);
      let total = features[qi].tokens.len();
      hits.into_iter().map(|(sc, _, _, rel, title, url)| (rel, title, url, sc, total)).collect()
    })
    .collect()
}


fn read_tsv_rows(tsv_path: &Path) -> Vec<HashMap<String, String>> {
  let txt = fs::read_to_string(tsv_path).unwrap_or_default();
  let mut lines = txt.lines();
  let header_line = match lines.next() { Some(l) => l, None => return Vec::new() };
  let headers: Vec<String> = header_line.split('\t').map(|s| s.to_string()).collect();
  let mut rows = Vec::new();
  for line in lines {
    if line.trim().is_empty() { continue; }
    let cols: Vec<&str> = line.split('\t').collect();
    let mut m: HashMap<String, String> = HashMap::new();
    for (i, h) in headers.iter().enumerate() {
      m.insert(h.clone(), cols.get(i).unwrap_or(&"").to_string());
    }
    rows.push(m);
  }
  rows
}

fn indike_catalog_key(node: &str) -> String { format!("indike:{}", node) }

pub fn discover_indike_mappings_with_rollups(vishvasa_dir: &str, rollups: &[(&str, &str)]) -> HashMap<String, (String, String)> {
  let root = PathBuf::from(expanduser(vishvasa_dir));
  let mut mappings: HashMap<String, (String, String)> = HashMap::new();
  let rollup_prefixes: Vec<String> = rollups.iter().map(|(n, _)| format!("{}.", n)).collect();

  let mut content_dirs: Vec<PathBuf> = fs::read_dir(&root).ok().into_iter().flat_map(|rd| rd.flatten())
    .map(|e| e.path().join("content")).filter(|p| p.is_dir()).collect();
  content_dirs.sort();
  for repo_content in content_dirs {
    let mut idxs: Vec<PathBuf> = walk_dir_sorted(&repo_content).into_iter()
      .filter(|p| p.is_file() && p.file_name().and_then(|s| s.to_str()) == Some("_index.md")).collect();
    idxs.sort();
    for idx_path in idxs {
      let txt = fs::read_to_string(&idx_path).unwrap_or_default();
      if !txt.contains("indike.org/pramana/") { continue; }
      let rel = match idx_path.strip_prefix(&root) { Ok(p) => p.to_string_lossy().to_string(), Err(_) => continue };
      let site_url = md_to_site_path(&rel, SITE_BASE);
      for cap in pramana_url_re().captures_iter(&txt) {
        let mut node = cap.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        node = node.trim_end_matches(&[')', '.', ',', ';', ':', ']'][..]).to_string();
        if node.is_empty() || node.starts_with("api/") { continue; }
        if rollup_prefixes.iter().any(|p| node.starts_with(p.as_str())) { continue; }
        let url = format!("https://indike.org/pramana/{}", node);
        let key = indike_catalog_key(&node);
        let replace = match mappings.get(&key) {
          None => true,
          Some((_, existing_site)) => site_url.len() < existing_site.len(),
        };
        if replace { mappings.insert(key, (url, site_url.clone())); }
      }
    }
  }
  for &(node, rel) in rollups {
    let p = root.join(rel);
    if p.exists() {
      let url = format!("https://indike.org/pramana/{}", node);
      let key = indike_catalog_key(node);
      mappings.insert(key, (url, md_to_site_path(rel, SITE_BASE)));
    }
  }
  mappings
}

pub fn discover_indike_mappings(vishvasa_dir: &str) -> HashMap<String, (String, String)> {
  let rollups: Vec<(&str, &str)> = vec![
    ("in.veda.samhita.krsnayajur*kathaka", "vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH/_index.md"),
    ("in.veda.samhita.krsnayajur*maitrayani", "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md"),
    ("in.veda.samhita.krsnayajur*maitrayani*unaccented", "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md"),
  ];
  discover_indike_mappings_with_rollups(vishvasa_dir, &rollups)
}

pub fn audit_catalog_sync(vishvasa_dir: &str, tsv_path: Option<&str>) -> (Vec<HashMap<String, String>>, HashMap<String, (String, String)>) {
  let mappings = discover_indike_mappings(vishvasa_dir);
  let resolved = crate::hugo_site::tsv_store::default_tsv_path(tsv_path.map(Path::new));
  let rows = read_tsv_rows(&resolved);
  let existing: HashSet<String> = rows.iter().filter_map(|r| r.get("source_path").cloned()).collect();
  let mut new_rows: Vec<HashMap<String, String>> = Vec::new();
  let mut keys: Vec<String> = mappings.keys().cloned().collect();
  keys.sort();
  for key in keys {
    if !existing.contains(&key) {
      let (archive_url, site_path) = mappings.get(&key).cloned().unwrap();
      let mut m = HashMap::new();
      m.insert("source_path".to_string(), key);
      m.insert("archive_urls".to_string(), archive_url);
      m.insert("site_path".to_string(), site_path);
      m.insert("map_source".to_string(), "LLM-gemini-4-neon".to_string());
      new_rows.push(m);
    }
  }
  let mut moved: HashMap<String, (String, String)> = HashMap::new();
  for r in &rows {
    let sp = r.get("source_path").cloned().unwrap_or_default();
    if let Some((_, new_url)) = mappings.get(&sp) {
      let old_url = r.get("site_path").cloned().unwrap_or_default();
      if &old_url != new_url {
        moved.insert(sp, (old_url, new_url.clone()));
      }
    }
  }
  (new_rows, moved)
}

fn resolve_site_url_path(url: &str, vishvasa_dir: &Path) -> Option<PathBuf> {
  let u = url.trim();
  if !u.starts_with(SITE_BASE) { return None; }
  let rel = u[SITE_BASE.len()..].trim_matches('/').to_string();
  let rel = percent_decode(&rel);
  if rel.is_empty() { return None; }
  let parts: Vec<&str> = rel.split('/').collect();
  let repo = parts[0];
  if STATIC_SITE_ROOTS.contains(&repo) { return None; }
  let base = vishvasa_dir.join(repo).join("content");
  if !base.is_dir() { return None; }
  let sub = if parts.len() > 1 { parts[1..].join("/") } else { String::new() };
  if sub.is_empty() { return Some(base); }
  let d = base.join(&sub);
  if d.exists() { return Some(d); }
  let md = base.join(format!("{}.md", sub));
  if md.exists() { return Some(md); }
  None
}

fn site_url_exists_on_disk(url: &str, vishvasa_dir: &Path) -> bool {
  let u = url.trim();
  if !u.starts_with(SITE_BASE) { return true; }
  let rel = percent_decode(u[SITE_BASE.len()..].trim_matches('/'));
  if rel.is_empty() { return true; }
  let repo = rel.split('/').next().unwrap_or("");
  if STATIC_SITE_ROOTS.contains(&repo) { return true; }
  resolve_site_url_path(u, vishvasa_dir).is_some()
}

fn percent_decode(s: &str) -> String {
  // minimal percent decode for paths
  let bytes = s.as_bytes();
  let mut out: Vec<u8> = Vec::new();
  let mut i = 0;
  while i < bytes.len() {
    if bytes[i] == b'%' && i + 2 < bytes.len() {
      let h = std::str::from_utf8(&bytes[i+1..i+3]).unwrap_or("");
      if let Ok(v) = u8::from_str_radix(h, 16) { out.push(v); i += 3; continue; }
    }
    out.push(bytes[i]); i += 1;
  }
  String::from_utf8_lossy(&out).to_string()
}

pub fn audit_catalog_site_paths(vishvasa_dir: &str, tsv_path: Option<&str>, source_prefix: Option<&str>, collision_threshold: usize) -> (Vec<(String,String)>, Vec<(String,String)>, HashMap<String, Vec<String>>) {
  let root = PathBuf::from(expanduser(vishvasa_dir));
  let resolved = crate::hugo_site::tsv_store::default_tsv_path(tsv_path.map(Path::new));
  let rows = read_tsv_rows(&resolved);
  let mut multi_url: Vec<(String,String)> = Vec::new();
  let mut dead_urls: Vec<(String,String)> = Vec::new();
  let mut by_site_vv: HashMap<String, Vec<String>> = HashMap::new();
  for r in &rows {
    let sp = r.get("source_path").cloned().unwrap_or_default().trim().to_string();
    let url = r.get("site_path").cloned().unwrap_or_default().trim().to_string();
    if sp.is_empty() || url.is_empty() { continue; }
    if let Some(pref) = source_prefix { if !sp.starts_with(pref) { continue; } }
    if url.chars().any(|c| c.is_whitespace()) {
      multi_url.push((sp.clone(), url.clone()));
      continue;
    }
    if !site_url_exists_on_disk(&url, &root) {
      dead_urls.push((sp.clone(), url.clone()));
    }
    if sp.starts_with("vv-pdfs:") {
      by_site_vv.entry(url.clone()).or_insert_with(Vec::new).push(sp.clone());
    }
  }
  let mut collisions: HashMap<String, Vec<String>> = HashMap::new();
  if collision_threshold > 1 {
    let mut keys: Vec<String> = by_site_vv.keys().cloned().collect();
    keys.sort();
    for url in keys {
      let sps = by_site_vv.get(&url).cloned().unwrap_or_default();
      if sps.len() < collision_threshold { continue; }
      let mut parent_dirs: HashSet<String> = HashSet::new();
      for sp in &sps {
        let parent = if let Some(pos) = sp.rfind('/') { sp[..pos].to_string() } else { String::new() };
        parent_dirs.insert(parent);
      }
      if parent_dirs.len() >= 2 {
        let mut ss = sps.clone();
        ss.sort();
        collisions.insert(url, ss);
      }
    }
  }
  (multi_url, dead_urls, collisions)
}

fn intro_kw_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(r"(?i)(भूमिका|उपोद्घात|प्राक्कथन|आमुख|प्रस्तावना|introduction|preface|foreword)").unwrap()
  })
}

pub fn audit_skipped_intros(vishvasa_dir: &str, gs_dir: &str, tsv_path: Option<&str>) -> Vec<SkippedIntroHit> {
  let vroot = PathBuf::from(expanduser(vishvasa_dir));
  let groot = PathBuf::from(expanduser(if gs_dir.is_empty() { DEFAULT_GS_DIR } else { gs_dir }));
  let resolved = crate::hugo_site::tsv_store::default_tsv_path(tsv_path.map(Path::new));
  let rows = read_tsv_rows(&resolved);
  let mut hits: Vec<SkippedIntroHit> = Vec::new();
  let mut seen: HashSet<(String, String)> = HashSet::new();

  for r in &rows {
    let sp = r.get("source_path").cloned().unwrap_or_default().trim().to_string();
    let url = r.get("site_path").cloned().unwrap_or_default().trim().to_string();
    if !sp.starts_with("vv-pdfs:") || url.is_empty() || url.chars().any(|c| c.is_whitespace()) {
      continue;
    }
    if !seen.insert((sp.clone(), url.clone())) {
      continue;
    }
    let rel = &sp["vv-pdfs:".len()..];
    let txt_path = groot.join(format!("{rel}.txt"));
    let Ok(meta) = fs::metadata(&txt_path) else { continue };
    if meta.len() < 15_000 {
      continue;
    }
    let Some(target) = resolve_site_url_path(&url, &vroot) else { continue };
    let Ok(txt_raw) = fs::read_to_string(&txt_path) else { continue };

    let txt_clean = txt_raw.replace('*', "");
    let head_end = {
      let mut idx = (txt_clean.len() / 4).min(45_000);
      while idx > 0 && !txt_clean.is_char_boundary(idx) { idx -= 1; }
      idx
    };
    let head = &txt_clean[..head_end];
    let scan_end = {
      let mut idx = head.len().min(25_000);
      while idx > 0 && !head.is_char_boundary(idx) { idx -= 1; }
      idx
    };
    let Some(m) = intro_kw_re().find(&head[..scan_end]) else { continue };
    let kw = m.as_str().to_string();
    let after_end = {
      let mut idx = (m.start() + 8_000).min(head.len());
      while idx > m.start() && !head.is_char_boundary(idx) { idx -= 1; }
      idx
    };
    let after = &head[m.start()..after_end];
    let lines: Vec<String> = after
      .lines()
      .skip(1)
      .map(|ln| ln.split_whitespace().collect::<Vec<_>>().join(" "))
      .filter(|ln| {
        let lc = ln.to_lowercase();
        ln.chars().count() >= 50 && !lc.contains("digitized") && !lc.contains("collection")
      })
      .take(4)
      .collect();
    if lines.len() < 3 {
      continue;
    }

    let search_root = if target.is_file() {
      let p = target.parent().unwrap_or(&target);
      if p.file_name().and_then(|n| n.to_str()) == Some("content") { target.clone() } else { p.to_path_buf() }
    } else {
      target.clone()
    };
    let md_files: Vec<PathBuf> = if search_root.is_file() {
      vec![search_root]
    } else {
      walk_dir_sorted(&search_root)
        .into_iter()
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") && !is_hidden(p, &search_root))
        .collect()
    };
    let mut md_buf = String::new();
    for f in &md_files {
      if let Ok(s) = fs::read_to_string(f) {
        md_buf.push_str(&s.replace('*', ""));
        md_buf.push('\n');
      }
    }
    let md_folded = fold_sanskrit_iast(&md_buf, true);
    let md_tokens: HashSet<&str> = md_folded.split_whitespace().collect();

    let mut matched = 0usize;
    for ln in &lines {
      let folded = fold_sanskrit_iast(ln, true);
      let words: Vec<&str> = folded
        .split_whitespace()
        .filter(|w| w.chars().count() >= 4)
        .take(8)
        .collect();
      if words.len() < 3 {
        continue;
      }
      let hit_cnt = words.iter().filter(|w| md_tokens.contains(*w)).count();
      if hit_cnt >= ((words.len() * 6 + 9) / 10).max(3) {
        matched += 1;
      }
    }
    if matched <= 1 {
      let sample: String = lines[0].chars().take(100).collect();
      hits.push(SkippedIntroHit {
        source_path: sp,
        site_path: url,
        keyword: kw,
        sample,
      });
    }
  }
  hits
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::time::Instant;

  #[test]
  fn norm_skeleton_is_multi_script() {
    let deva = norm_sanskrit_skeleton("स्तोत्ररत्नावली श्रीनिवास");
    let telu = norm_sanskrit_skeleton("స్తోత్రరత్నావళి శ్రీనివాస");
    let kann = norm_sanskrit_skeleton("ಸ್ತೋತ್ರರತ್ನಾವಳಿ ಶ್ರೀನಿವಾಸ");
    let taml = norm_sanskrit_skeleton("ஸ்தோத்ரரத்னாவளி ஸ்ரீநிவாஸ");
    let iast = norm_sanskrit_skeleton("stotraratnāvalī śrīnivāsa");
    assert_eq!(deva, iast);
    assert_eq!(telu, iast);
    assert_eq!(kann, iast);
    assert_eq!(taml, iast);
  }

  #[test]
  fn find_content_duplicates_matches_cross_script_body_and_is_fast() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_audit_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let md_dir = tmp.join("AgamaH_vaiShNavaH").join("content").join("vaikhAnasaH");
    fs::create_dir_all(&md_dir).unwrap();
    fs::write(
      md_dir.join("stotra-ratnAvalI.md"),
      "+++\ntitle = \"स्तोत्ररत्नावळिः\"\n+++\n\nश्री विखनस स्तोत्ररत्नावळिः दीवि श्रीनिवास दीक्षितुलु सॆल् 9949477633 ज्ञानानन्दमयं देवं निर्मल स्पटिकाकृतिम्।\n",
    )
    .unwrap();
    fs::write(
      md_dir.join("unrelated.md"),
      "+++\ntitle = \"अन्यत्\"\n+++\n\nअत्र केवलं सामान्यं विवरणम् अस्ति।\n",
    )
    .unwrap();

    // Telugu query snippet (matching Devanagari-transliterated .md body + phone number)
    let tel_query = "శ్రీ విఖనస స్తోత్రరత్నావళిః దీవి శ్రీనివాస దీక్షితులు సెల్ 9949477633 జ్ఞానానందమయం".to_string();
    // Huge 10k-char query performance guard
    let big_query = format!("{} {}", tel_query, "अन्यत् सामान्यं वाक्यम् ".repeat(500));

    let t0 = Instant::now();
    let res = find_vishvasa_content_duplicates_batch(
      &[tel_query, big_query],
      tmp.to_str().unwrap(),
      None,
      5,
      48,
      10,
    );
    assert!(t0.elapsed().as_secs_f64() < 5.0);
    assert!(!res[0].is_empty());
    assert!(res[0][0].0.ends_with("stotra-ratnAvalI.md"), "got: {:?}", res[0]);
    assert!(res[0][0].2.ends_with("/AgamaH_vaiShNavaH/vaikhAnasaH/stotra-ratnAvalI/"));

    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_audit_hugo_collisions_and_markdown_tree_full() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_audit_tree_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let good = tmp.join("sec");
    fs::create_dir_all(&good).unwrap();
    fs::write(tmp.join("_index.md"), "+++\ntitle = \"+Root\"\n+++\n").unwrap();
    fs::write(good.join("_index.md"), "+++\ntitle = \"+Sec\"\n+++\n").unwrap();
    fs::write(
      good.join("01.md"),
      "+++\ntitle = \"01\"\n+++\n\n<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nनमः\n</details>\n",
    )
    .unwrap();
    let rep_ok = audit_markdown_tree(&[tmp.to_string_lossy().to_string()], true, true, true);
    assert!(rep_ok.collisions.is_empty() && rep_ok.missing_index.is_empty() && rep_ok.bad_frontmatter.is_empty() && rep_ok.unbalanced_details.is_empty());

    let sub = good.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("a.md"), "+++\ntitle = \"A\"\n+++\n\n<details><summary>X</summary>\n").unwrap();
    fs::write(good.join("sub.md"), "+++\ntitle = \"Sub\"\n+++\n").unwrap();

    let rep = audit_markdown_tree(&[tmp.to_string_lossy().to_string()], true, true, true);
    assert_eq!(
      rep.collisions,
      vec![(sub.to_string_lossy().to_string(), good.join("sub.md").to_string_lossy().to_string())]
    );
    assert!(rep.missing_index.contains(&sub.to_string_lossy().to_string()));
    assert!(rep.unbalanced_details.iter().any(|(f, _, _)| f == &sub.join("a.md").to_string_lossy().to_string()));

    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_audit_duplicate_pramana_and_catalog_sync_and_site_paths() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_audit_cat_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let r1 = tmp.join("vedAH/content/a/_index.md");
    let r2 = tmp.join("vedAH_yajuH/content/b/_index.md");
    let child = tmp.join("vedAH_yajuH/content/b/sub/_index.md");
    for p in [&r1, &r2, &child] {
      fs::create_dir_all(p.parent().unwrap()).unwrap();
      fs::write(p, "https://indike.org/pramana/in.vedanga.kalpa.test\n").unwrap();
    }
    let dups = audit_duplicate_pramana_urls(tmp.to_str().unwrap(), None);
    assert_eq!(dups.keys().cloned().collect::<Vec<_>>(), vec!["in.vedanga.kalpa.test"]);
    assert_eq!(
      dups["in.vedanga.kalpa.test"],
      vec![r1.to_string_lossy().to_string(), r2.to_string_lossy().to_string()]
    );

    let tsv = tmp.join("map.tsv");
    fs::write(
      &tsv,
      "source_path\tarchive_urls\tsite_path\tmap_source\tPending\n\
       indike:in.vedanga.kalpa.test\thttps://indike.org/pramana/in.vedanga.kalpa.test\thttps://vishvasa.github.io/vedAH/old/\tLLM-gemini-4-neon\t\n",
    )
    .unwrap();
    let (_new_rows, moved) = audit_catalog_sync(tmp.to_str().unwrap(), Some(tsv.to_str().unwrap()));
    assert!(moved.contains_key("indike:in.vedanga.kalpa.test"));

    fs::create_dir_all(tmp.join("vedAH/content/good")).unwrap();
    fs::write(tmp.join("vedAH/content/good/_index.md"), "+++\ntitle = \"G\"\n+++\n").unwrap();
    fs::write(tmp.join("vedAH/content/single.md"), "+++\ntitle = \"S\"\n+++\n").unwrap();
    fs::write(
      &tsv,
      "source_path\tarchive_urls\tsite_path\tmap_source\tPending\n\
       vv-pdfs:series/book/1.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n\
       vv-pdfs:series/book/2.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n\
       vv-pdfs:series/book/3.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n\
       vv-pdfs:series/book/4.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n\
       vv-pdfs:dirA/a.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n\
       vv-pdfs:dirB/b.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n\
       vv-pdfs:dirC/c.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n\
       vv-pdfs:dirD/d.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n\
       vv-pdfs:multi.pdf\t\thttps://vishvasa.github.io/vedAH/good/ https://vishvasa.github.io/vedAH/single/\tLLM-claude\t\n\
       vv-pdfs:dead.pdf\t\thttps://vishvasa.github.io/vedAH/missing/\tLLM-claude\t\n\
       vv-pdfs:static.pdf\t\thttps://vishvasa.github.io/book-pub/foo/\tLLM-claude\t\n",
    )
    .unwrap();
    let (multi, dead, collisions) =
      audit_catalog_site_paths(tmp.to_str().unwrap(), Some(tsv.to_str().unwrap()), None, 4);
    assert_eq!(multi.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(), vec!["vv-pdfs:multi.pdf"]);
    assert_eq!(dead.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(), vec!["vv-pdfs:dead.pdf"]);
    assert_eq!(collisions.keys().cloned().collect::<Vec<_>>(), vec!["https://vishvasa.github.io/vedAH/good/"]);
    assert_eq!(collisions["https://vishvasa.github.io/vedAH/good/"].len(), 4);

    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_audit_skipped_intros() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_audit_intros_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let vdir = tmp.join("vishvAsa");
    let gsdir = tmp.join("gs");
    let ok_dir = vdir.join("rAmAnujIyam/content/work_ok");
    let bad_dir = vdir.join("rAmAnujIyam/content/work_bad");
    fs::create_dir_all(&ok_dir).unwrap();
    fs::create_dir_all(&bad_dir).unwrap();
    fs::create_dir_all(&gsdir).unwrap();

    let intro_body = "\
      भूमिका\n\
      महद् इदं प्रमोदस्थानम् यद् अत्र श्रीमद्-वेदान्तदेशिक-सप्तमशताब्दी महोत्सवसमित्या रहस्यरक्षा प्रकाश्यते।\n\
      पूर्वं बहुवारम् आन्ध्रग्रन्थदेवनागराक्षरैर् मुद्रितोऽप्ययम् अधुना सुदुर्लभ इति कृत्वा परिष्कृत्य समर्प्यते।\n\
      अत्र चतुःश्लोकी स्तोत्ररत्नं च भगवद्यामुनमुनिभिर् अनुगृहीते गद्यत्रयं तु भगवद्रामाजुजमुनिभिरिति ज्ञेयम्।\n";
    let padding = "\nअथ मूलग्रन्थस्य विवरणम् अत्र विस्तरेण लिख्यते सर्वजनहिताय सन्दर्भानुसारम्।\n".repeat(120);

    fs::write(gsdir.join("ok.pdf.txt"), format!("{intro_body}{padding}")).unwrap();
    fs::write(gsdir.join("bad.pdf.txt"), format!("{intro_body}{padding}")).unwrap();

    fs::write(ok_dir.join("00_bhUmikA.md"), format!("+++\ntitle = \"00\"\n+++\n\n{intro_body}")).unwrap();
    fs::write(bad_dir.join("01_mUlam.md"), "+++\ntitle = \"01\"\n+++\n\nकान्तस्ते पुरुषोत्तमः फणिपतिः शय्यासनं वाहनम्।\n").unwrap();

    let tsv = tmp.join("map.tsv");
    fs::write(
      &tsv,
      "source_path\tarchive_urls\tsite_path\tmap_source\tPending\n\
       vv-pdfs:ok.pdf\t\thttps://vishvasa.github.io/rAmAnujIyam/work_ok/\tLLM-claude\t\n\
       vv-pdfs:bad.pdf\t\thttps://vishvasa.github.io/rAmAnujIyam/work_bad/\tLLM-claude\t\n",
    )
    .unwrap();

    let hits = audit_skipped_intros(vdir.to_str().unwrap(), gsdir.to_str().unwrap(), Some(tsv.to_str().unwrap()));
    assert_eq!(hits.len(), 1, "expected only bad.pdf, got {:?}", hits);
    assert_eq!(hits[0].source_path, "vv-pdfs:bad.pdf");
    assert_eq!(hits[0].keyword, "भूमिका");

    let _ = fs::remove_dir_all(&tmp);
  }
}
