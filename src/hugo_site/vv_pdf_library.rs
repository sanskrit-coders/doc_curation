//! Scan local `granthasangrahaH` PDFs, match against Archive.org items & `vishvAsa` Markdown,
//! and sync missing rows to `pdf-lib/map.tsv`.

use crate::hugo_site::catalog_tsv::{get_catalog_source_path, TsvRow};
use crate::hugo_site::tsv_store;
use crate::hugo_site::{expanduser, md_to_site_path, SITE_BASE, VISHVASA_DIR};
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

pub const DEFAULT_GS_DIR: &str = "/media/vvasuki/vData/text/granthasangrahaH";
pub const DEFAULT_LLM_LABEL: &str = "LLM-crouton";
pub const UPLOADERS: &[&str] = &["kashcidv@gmail.com", "vishvas.vasuki@gmail.com"];
pub const EXEMPT_PREFIXES: &[&str] = &[
  "bhAShA/",
  "vedAH/shAkalam/rangan/",
  "kalpaH/kANe/",
  "kAvyam/shrIvaiShNavakRtam/drAviDam/divya-kaviH/4000-divya-prabandham/",
];

const SKIP_DIRS: &[&str] = &[
  ".git",
  "node_modules",
  "themes",
  "build_github",
  ".system_generated",
  ".vscode",
  ".idea",
  "meta",
];

const STOP_WORDS: &[&str] = &[
  "the", "a", "an", "of", "in", "is", "to", "and", "or", "for", "that", "this", "with", "are",
  "be", "as", "at", "by", "from", "has", "it", "its", "not", "on", "was", "which", "will", "i",
  "he", "she", "we", "they", "you", "but", "so", "if", "do", "did", "can", "all", "have", "had",
  "been", "his", "her", "their", "our", "than", "then", "when", "what", "who", "how", "one",
  "two", "three", "may", "also", "only", "there", "these", "those", "page", "volume",
  "translation", "commentary", "edition", "brahman", "vishnu", "shiva", "india", "sanskrit",
];

const GENERIC_TERMS: &[&str] = &[
  "kalpah", "vedah", "kavyam", "itihasah", "puranam", "agamah", "bhasha", "mimamsa", "jyotisha",
  "koshah", "stotram", "samhita", "brahmanam", "aranyakam", "upanishat", "sutram", "grhyam",
  "shrautam", "dharmah", "smrtih", "nyayah", "vyakaranam", "darshanam", "mantrah", "tantram",
  "readme", "license", "index", "mulam", "meta", "content", "static", "node", "modules",
  "kannada", "sanskrit", "hindi", "telugu", "tamil", "english", "bengali", "marathi", "text",
  "pdf", "docx", "epub",
];

const CORRESPONDENCES: &[(&str, &[&str])] = &[
  (
    "AgamaH/vaiShNavaH/shrIvaiShNavaH/",
    &["rAmAnujIyam/content/tattvam"],
  ),
  (
    "kalpaH/vaiShNavaH/shrIvaiShNavaH/",
    &["rAmAnujIyam/content/kriyA"],
  ),
  (
    "kAvyam/shrIvaiShNavakRtam/",
    &[
      "rAmAnujIyam/content/kAvyam",
      "purANam_vaiShNavam/content/kAvyam/padyam/shrIvaiShNava-kRtam",
      "rAmAyaNam/content/kAvyam",
      "mahAbhAratam/content/kAvyam",
    ],
  ),
];

fn archive_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(r#"(?i)https?://(?:[a-z0-9_\-\.]+\.)?archive\.org/[^\s\)\]>"'`,]+"#).unwrap()
  })
}

fn pdf_mention_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"(?i)([a-z0-9_\-\.]+\.pdf)").unwrap())
}

fn fm_title_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r#"(?im)^\s*title\s*[:=]\s*["']?([^"'\r\n]+)["']?"#).unwrap())
}

pub fn default_cache_file() -> PathBuf {
  tsv_store::default_pdf_lib_dir().join(".archive_cache.json")
}

pub fn normalize(text: &str) -> String {
  text
    .to_lowercase()
    .chars()
    .filter(|c| c.is_ascii_alphanumeric())
    .collect()
}

pub fn is_exempt(rel_path: &str, exempt_prefixes: &[&str]) -> bool {
  exempt_prefixes.iter().any(|p| rel_path.starts_with(p))
}

pub fn read_first_chunk(path: &Path, chars: usize, skip: usize) -> String {
  let Ok(txt) = fs::read_to_string(path) else {
    return String::new();
  };
  txt.chars().skip(skip).take(chars).collect()
}

pub fn get_rare_words(text: &str, min_len: usize, max_words: usize) -> Vec<String> {
  let stop: HashSet<&str> = STOP_WORDS.iter().copied().collect();
  let mut set: BTreeSet<String> = BTreeSet::new();
  let mut cur = String::new();
  for ch in text.chars() {
    if ch.is_ascii_alphabetic() {
      cur.push(ch.to_ascii_lowercase());
    } else if !cur.is_empty() {
      if cur.len() >= min_len && !stop.contains(cur.as_str()) {
        set.insert(std::mem::take(&mut cur));
      } else {
        cur.clear();
      }
    }
  }
  if cur.len() >= min_len && !stop.contains(cur.as_str()) {
    set.insert(cur);
  }
  let mut words: Vec<String> = set.into_iter().collect();
  words.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
  words.truncate(max_words);
  words
}

#[derive(Debug, Clone)]
pub struct LocalPdf {
  pub rel: String,
  pub full: PathBuf,
  pub filename: String,
  pub stem: String,
  pub norm_stem: String,
  pub norm_title: String,
  pub size: u64,
}

#[derive(Debug, Clone, Default)]
pub struct MatchInfo {
  pub archive_urls: Vec<String>,
  pub md_paths: Vec<String>,
  pub match_sources: Vec<String>,
}

fn walk_pdfs(dir: &Path, root: &Path, skip_dirs: &HashSet<&str>, out: &mut Vec<PathBuf>) {
  let Ok(rd) = fs::read_dir(dir) else {
    return;
  };
  let mut dirs = Vec::new();
  let mut files = Vec::new();
  for entry in rd.flatten() {
    let p = entry.path();
    let name = entry.file_name();
    let ns = name.to_string_lossy();
    if p.is_dir() {
      if !ns.starts_with('.') && !skip_dirs.contains(ns.as_ref()) {
        dirs.push(p);
      }
    } else if p.is_file() && ns.to_lowercase().ends_with(".pdf") {
      files.push(p);
    }
  }
  dirs.sort();
  files.sort();
  out.extend(files);
  for d in dirs {
    walk_pdfs(&d, root, skip_dirs, out);
  }
}

pub fn scan_local_pdfs(
  gs_dir: &Path,
  exempt_prefixes: &[&str],
) -> (Vec<LocalPdf>, HashMap<u64, Vec<String>>) {
  let skip: HashSet<&str> = SKIP_DIRS.iter().copied().collect();
  let mut files = Vec::new();
  walk_pdfs(gs_dir, gs_dir, &skip, &mut files);

  let mut pdfs = Vec::new();
  let mut size_to_paths: HashMap<u64, Vec<String>> = HashMap::new();
  for full in files {
    let Ok(rel_p) = full.strip_prefix(gs_dir) else {
      continue;
    };
    let rel = rel_p.to_string_lossy().replace('\\', "/");
    if is_exempt(&rel, exempt_prefixes) {
      continue;
    }
    let size = fs::metadata(&full).map(|m| m.len()).unwrap_or(0);
    let filename = full
      .file_name()
      .and_then(|s| s.to_str())
      .unwrap_or("")
      .to_string();
    let stem = filename
      .get(..filename.len().saturating_sub(4))
      .unwrap_or("")
      .to_string();
    let title = stem
      .split_once('_')
      .map(|(_, t)| t.to_string())
      .unwrap_or_else(|| stem.clone());
    pdfs.push(LocalPdf {
      rel: rel.clone(),
      full,
      filename,
      norm_stem: normalize(&stem),
      norm_title: normalize(&title),
      stem,
      size,
    });
    size_to_paths.entry(size).or_default().push(rel);
  }
  (pdfs, size_to_paths)
}

pub fn load_cache(cache_file: &Path) -> HashMap<String, Value> {
  if !cache_file.exists() {
    return HashMap::new();
  }
  fs::read_to_string(cache_file)
    .ok()
    .and_then(|s| serde_json::from_str(&s).ok())
    .unwrap_or_default()
}

pub fn save_cache(cache: &HashMap<String, Value>, cache_file: &Path) {
  if let Some(parent) = cache_file.parent() {
    let _ = fs::create_dir_all(parent);
  }
  if let Ok(s) = serde_json::to_string(cache) {
    let _ = fs::write(cache_file, s);
  }
}

pub fn fetch_archive_items(
  cache: &mut HashMap<String, Value>,
  uploaders: &[&str],
  cache_file: &Path,
) -> Vec<Value> {
  let agent = ureq::AgentBuilder::new()
    .timeout(Duration::from_secs(30))
    .build();
  let mut items: Vec<Value> = Vec::new();
  let mut seen_ids: HashSet<String> = HashSet::new();

  for uploader in uploaders {
    let enc_up: String = url::form_urlencoded::byte_serialize(uploader.as_bytes()).collect();
    let url = format!(
      "https://archive.org/advancedsearch.php?q=uploader%3A%22{enc_up}%22&fl[]=identifier,title,mediatype,publicdate&rows=2000&output=json"
    );
    if let Ok(resp) = agent
      .get(&url)
      .set("User-Agent", "Mozilla/5.0 granthasangrahaH-map-builder")
      .call()
    {
      if let Ok(text) = resp.into_string() {
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
          if let Some(docs) = val
            .get("response")
            .and_then(|r| r.get("docs"))
            .and_then(Value::as_array)
          {
            for d in docs {
              if let Some(id) = d.get("identifier").and_then(Value::as_str) {
                if seen_ids.insert(id.to_string()) {
                  items.push(d.clone());
                }
              }
            }
          }
        }
      }
    }
  }

  let to_fetch: Vec<String> = items
    .iter()
    .filter_map(|it| it.get("identifier").and_then(Value::as_str).map(str::to_string))
    .filter(|id| !cache.contains_key(id))
    .collect();

  if !to_fetch.is_empty() {
    let queue = Mutex::new(to_fetch.into_iter());
    let fetched = Mutex::new(Vec::<(String, Value)>::new());
    let workers = 12usize;
    thread::scope(|s| {
      for _ in 0..workers {
        s.spawn(|| loop {
          let next_id = { queue.lock().unwrap().next() };
          let Some(ident) = next_id else {
            break;
          };
          let url = format!("https://archive.org/metadata/{ident}");
          let local_agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(25))
            .build();
          for attempt in 0..4 {
            match local_agent
              .get(&url)
              .set("User-Agent", "Mozilla/5.0 granthasangrahaH-map-builder")
              .call()
            {
              Ok(r) if r.status() == 200 => {
                if let Ok(txt) = r.into_string() {
                  if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    fetched.lock().unwrap().push((ident, v));
                    break;
                  }
                }
              }
              _ => {
                if attempt < 3 {
                  thread::sleep(Duration::from_secs(1 + attempt as u64));
                }
              }
            }
          }
        });
      }
    });
    for (k, v) in fetched.into_inner().unwrap() {
      cache.insert(k, v);
    }
    save_cache(cache, cache_file);
  }

  items
}

pub fn match_by_size(
  items: &[Value],
  cache: &HashMap<String, Value>,
  size_to_paths: &HashMap<u64, Vec<String>>,
) -> HashMap<String, MatchInfo> {
  let mut result: HashMap<String, MatchInfo> = HashMap::new();
  for item_doc in items {
    let Some(ident) = item_doc.get("identifier").and_then(Value::as_str) else {
      continue;
    };
    let Some(meta) = cache.get(ident) else {
      continue;
    };
    let Some(files) = meta.get("files").and_then(Value::as_array) else {
      continue;
    };
    let item_url = format!("https://archive.org/details/{ident}");

    for f in files {
      let fname = f.get("name").and_then(Value::as_str).unwrap_or("");
      let source = f.get("source").and_then(Value::as_str).unwrap_or("original");
      if source != "original" || !fname.to_lowercase().ends_with(".pdf") {
        continue;
      }
      let size_val = f.get("size").and_then(|v| {
        v.as_u64()
          .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
      });
      let Some(sz) = size_val else {
        continue;
      };
      let Some(candidates) = size_to_paths.get(&sz) else {
        continue;
      };
      if candidates.is_empty() {
        continue;
      }
      let local_rel = if candidates.len() == 1 {
        candidates[0].clone()
      } else {
        let base = Path::new(fname)
          .file_name()
          .and_then(|s| s.to_str())
          .unwrap_or("")
          .to_lowercase();
        candidates
          .iter()
          .find(|c| {
            Path::new(c.as_str())
              .file_name()
              .and_then(|s| s.to_str())
              .map(|n| n.to_lowercase() == base)
              .unwrap_or(false)
          })
          .cloned()
          .unwrap_or_else(|| candidates[0].clone())
      };
      let entry = result.entry(local_rel).or_default();
      if !entry.archive_urls.contains(&item_url) {
        entry.archive_urls.push(item_url.clone());
        entry.match_sources.push(format!("size:{fname}"));
      }
    }
  }
  result
}

fn walk_mds(dir: &Path, skip_dirs: &HashSet<&str>, out: &mut Vec<PathBuf>) {
  let Ok(rd) = fs::read_dir(dir) else {
    return;
  };
  let mut dirs = Vec::new();
  let mut files = Vec::new();
  for entry in rd.flatten() {
    let p = entry.path();
    let ns = entry.file_name().to_string_lossy().to_string();
    if p.is_dir() {
      if !ns.starts_with('.') && !skip_dirs.contains(ns.as_str()) {
        dirs.push(p);
      }
    } else if p.is_file() && ns.ends_with(".md") {
      files.push(p);
    }
  }
  dirs.sort();
  files.sort();
  out.extend(files);
  for d in dirs {
    walk_mds(&d, skip_dirs, out);
  }
}

fn read_top_lines(path: &Path, max_lines: usize) -> String {
  let Ok(f) = File::open(path) else {
    return String::new();
  };
  let reader = BufReader::new(f);
  let mut out = String::new();
  for (i, line) in reader.lines().enumerate() {
    if i >= max_lines {
      break;
    }
    if let Ok(l) = line {
      out.push_str(&l);
      out.push('\n');
    }
  }
  out
}

pub fn scan_vishvasa(
  pdfs: &[LocalPdf],
  mut existing_map: HashMap<String, MatchInfo>,
  vishvasa_dir: &Path,
) -> HashMap<String, MatchInfo> {
  if !vishvasa_dir.is_dir() {
    return existing_map;
  }
  let generic: HashSet<&str> = GENERIC_TERMS.iter().copied().collect();
  let mut by_norm_stem: HashMap<String, Vec<String>> = HashMap::new();
  let mut by_norm_title: HashMap<String, Vec<String>> = HashMap::new();
  let mut by_filename: HashMap<String, Vec<String>> = HashMap::new();

  for p in pdfs {
    if p.norm_stem.len() >= 4 && !generic.contains(p.norm_stem.as_str()) {
      by_norm_stem
        .entry(p.norm_stem.clone())
        .or_default()
        .push(p.rel.clone());
    }
    if p.norm_title.len() >= 5
      && p.norm_title != p.norm_stem
      && !generic.contains(p.norm_title.as_str())
    {
      by_norm_title
        .entry(p.norm_title.clone())
        .or_default()
        .push(p.rel.clone());
    }
    by_filename
      .entry(p.filename.to_lowercase())
      .or_default()
      .push(p.rel.clone());
  }

  let skip: HashSet<&str> = SKIP_DIRS.iter().copied().collect();
  let mut mds = Vec::new();
  walk_mds(vishvasa_dir, &skip, &mut mds);
  let page_re = Regex::new(r"/page/.*").unwrap();

  for fpath in mds {
    let Ok(rel_p) = fpath.strip_prefix(vishvasa_dir) else {
      continue;
    };
    let rel_md = rel_p.to_string_lossy().replace('\\', "/");
    let fname = fpath
      .file_name()
      .and_then(|s| s.to_str())
      .unwrap_or("");
    let top = read_top_lines(&fpath, 40);

    let mut arch_urls: Vec<String> = Vec::new();
    for m in archive_re().find_iter(&top) {
      let s = m.as_str().to_string();
      if !arch_urls.contains(&s) {
        arch_urls.push(s);
      }
    }
    let mut pdf_mentions: Vec<String> = Vec::new();
    for c in pdf_mention_re().captures_iter(&top) {
      if let Some(m) = c.get(1) {
        let s = m.as_str().to_string();
        if !pdf_mentions.contains(&s) {
          pdf_mentions.push(s);
        }
      }
    }
    let title = fm_title_re()
      .captures(&top)
      .and_then(|c| c.get(1))
      .map(|m| m.as_str().trim().trim_start_matches('+').trim().to_string())
      .unwrap_or_default();

    let mut matched_pdfs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for pm in &pdf_mentions {
      let base = Path::new(pm)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
      if let Some(rels) = by_filename.get(&base) {
        for rel in rels {
          matched_pdfs
            .entry(rel.clone())
            .or_default()
            .push(format!("pdf_mention:{pm}"));
        }
      }
    }

    let stem = fname.strip_suffix(".md").unwrap_or(fname);
    let ns = normalize(stem);
    if ns.len() >= 4 && !generic.contains(ns.as_str()) {
      if let Some(rels) = by_norm_stem.get(&ns) {
        for rel in rels {
          matched_pdfs
            .entry(rel.clone())
            .or_default()
            .push(format!("stem:{stem}"));
        }
      }
    }

    if !title.is_empty() {
      for scheme in ["devanagari", "kannada", "telugu"] {
        if let Some(opti) = sanscript::transliterate_named(&title, scheme, "optitrans") {
          let nt = normalize(&opti);
          if nt.len() >= 6 && !generic.contains(nt.as_str()) {
            let mut combined = Vec::new();
            if let Some(v) = by_norm_stem.get(&nt) {
              combined.extend(v.iter().cloned());
            }
            if let Some(v) = by_norm_title.get(&nt) {
              combined.extend(v.iter().cloned());
            }
            for rel in combined {
              matched_pdfs
                .entry(rel)
                .or_default()
                .push(format!("title:{title}"));
            }
            break;
          }
        }
      }
    }

    if matched_pdfs.is_empty() {
      continue;
    }

    for (rel, reasons) in matched_pdfs {
      let reason_str = reasons.join(" ");
      let ok = reason_str.contains("pdf_mention")
        || reason_str.contains("stem:")
        || (reason_str.contains("title:") && !arch_urls.is_empty());
      if !ok {
        continue;
      }
      let entry = existing_map.entry(rel).or_default();
      if !entry.md_paths.contains(&rel_md) {
        entry.md_paths.push(rel_md.clone());
        entry.match_sources.push(format!("md:{}", reasons[0]));
      }
      for au in &arch_urls {
        let clean = page_re.replace(au, "").to_string();
        if !entry.archive_urls.contains(&clean) {
          entry.archive_urls.push(clean);
        }
      }
    }
  }

  existing_map
}

pub fn ocr_match(
  pdfs: &[LocalPdf],
  mut existing_map: HashMap<String, MatchInfo>,
  vishvasa_dir: &Path,
) -> HashMap<String, MatchInfo> {
  let no_md: Vec<(String, PathBuf)> = pdfs
    .iter()
    .filter(|p| {
      existing_map
        .get(&p.rel)
        .map(|m| m.md_paths.is_empty())
        .unwrap_or(true)
    })
    .filter_map(|p| {
      let txt_p = PathBuf::from(format!("{}.txt", p.full.display()));
      if txt_p.exists() {
        Some((p.rel.clone(), txt_p))
      } else {
        None
      }
    })
    .collect();
  if no_md.is_empty() {
    return existing_map;
  }

  let skip: HashSet<&str> = SKIP_DIRS.iter().copied().collect();
  let mut mds = Vec::new();
  walk_mds(vishvasa_dir, &skip, &mut mds);

  let mut inverted: HashMap<String, Vec<usize>> = HashMap::new();
  let mut md_registry: Vec<(String, Vec<String>)> = Vec::new();

  for fpath in mds {
    let Ok(rel_p) = fpath.strip_prefix(vishvasa_dir) else {
      continue;
    };
    let rel_md = rel_p.to_string_lossy().replace('\\', "/");
    let top = read_top_lines(&fpath, 20);
    let arch_urls: Vec<String> = archive_re()
      .find_iter(&top)
      .map(|m| m.as_str().to_string())
      .collect();
    if arch_urls.is_empty() {
      continue;
    }
    let text = read_first_chunk(&fpath, 1500, 100);
    if text.chars().count() < 100 {
      continue;
    }
    let words = get_rare_words(&text, 5, 50);
    let idx = md_registry.len();
    md_registry.push((rel_md, arch_urls));
    for w in words {
      inverted.entry(w).or_default().push(idx);
    }
  }

  let page_re = Regex::new(r"/page/.*").unwrap();
  for (rel, txt_path) in no_md {
    let text = read_first_chunk(&txt_path, 1500, 150);
    if text.chars().count() < 100 {
      continue;
    }
    let words = get_rare_words(&text, 5, 50);
    if words.len() < 5 {
      continue;
    }
    let mut votes: HashMap<usize, f64> = HashMap::new();
    for w in &words {
      if let Some(list) = inverted.get(w) {
        let rarity = 1.0 / (list.len().max(1) as f64);
        for &idx in list {
          *votes.entry(idx).or_insert(0.0) += rarity;
        }
      }
    }
    let Some((&best_idx, &best_score)) = votes
      .iter()
      .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
    else {
      continue;
    };
    if best_score < 1.5 {
      continue;
    }
    let (rel_md, arch_urls) = &md_registry[best_idx];
    let entry = existing_map.entry(rel).or_default();
    if !entry.md_paths.contains(rel_md) {
      entry.md_paths.push(rel_md.clone());
      entry
        .match_sources
        .push(format!("ocr:{best_score:.2}"));
    }
    for au in arch_urls {
      let clean = page_re.replace(au, "").to_string();
      if !entry.archive_urls.contains(&clean) {
        entry.archive_urls.push(clean);
      }
    }
  }
  existing_map
}

pub fn correspondence_match(
  pdfs: &[LocalPdf],
  mut result_map: HashMap<String, MatchInfo>,
  vishvasa_dir: &Path,
) -> HashMap<String, MatchInfo> {
  let word4_re = Regex::new(r"[a-zA-Z]{4,}").unwrap();
  let word5_re = Regex::new(r"[a-zA-Z]{5,}").unwrap();
  let page_re = Regex::new(r"/page/.*").unwrap();
  let skip: HashSet<&str> = SKIP_DIRS.iter().copied().collect();
  let mut stop: HashSet<&str> = STOP_WORDS.iter().copied().collect();
  stop.extend(["sri", "shri", "swami", "vol", "content", "tattvam", "kriya", "kavyam"]);
  let mut generic: HashSet<&str> = GENERIC_TERMS.iter().copied().collect();
  generic.insert("sarvaprast");

  for &(gs_prefix, vis_subdirs) in CORRESPONDENCES {
    let candidates: Vec<&LocalPdf> = pdfs
      .iter()
      .filter(|p| {
        p.rel.starts_with(gs_prefix)
          && result_map
            .get(&p.rel)
            .map(|m| m.md_paths.is_empty())
            .unwrap_or(true)
      })
      .collect();
    if candidates.is_empty() {
      continue;
    }

    let mut inv: HashMap<String, Vec<usize>> = HashMap::new();
    let mut reg: Vec<(String, Vec<String>)> = Vec::new();
    for sub in vis_subdirs {
      let subpath = vishvasa_dir.join(sub);
      if !subpath.is_dir() {
        continue;
      }
      let mut mds = Vec::new();
      walk_mds(&subpath, &skip, &mut mds);
      for fpath in mds {
        let Ok(rel_p) = fpath.strip_prefix(vishvasa_dir) else {
          continue;
        };
        let rel_md = rel_p.to_string_lossy().replace('\\', "/");
        let top = read_top_lines(&fpath, 40);
        let arch_urls: Vec<String> = archive_re()
          .find_iter(&top)
          .map(|m| m.as_str().to_string())
          .collect();
        let stem = fpath
          .file_stem()
          .and_then(|s| s.to_str())
          .unwrap_or("");
        let mut words: HashSet<String> = word4_re
          .find_iter(&stem.to_lowercase())
          .map(|m| m.as_str().to_string())
          .collect();
        if let Some(parent) = Path::new(&rel_md).parent() {
          for c in parent.components() {
            let cs = c.as_os_str().to_string_lossy().to_lowercase();
            for m in word4_re.find_iter(&cs) {
              words.insert(m.as_str().to_string());
            }
          }
        }
        words.retain(|w| !stop.contains(w.as_str()) && !generic.contains(w.as_str()));
        let idx = reg.len();
        reg.push((rel_md, arch_urls));
        for w in words {
          inv.entry(w).or_default().push(idx);
        }
      }
    }

    for pinfo in candidates {
      let rel_parts: Vec<&str> = pinfo.rel.split('/').collect();
      let mut q_words: HashSet<String> = word4_re
        .find_iter(&pinfo.stem.to_lowercase())
        .map(|m| m.as_str().to_string())
        .collect();
      for part in &rel_parts[..rel_parts.len().saturating_sub(1)] {
        for m in word4_re.find_iter(&part.to_lowercase()) {
          q_words.insert(m.as_str().to_string());
        }
      }
      let txt_path = PathBuf::from(format!("{}.txt", pinfo.full.display()));
      if txt_path.exists() {
        let chunk = read_first_chunk(&txt_path, 1350, 150);
        for m in word5_re.find_iter(&chunk.to_lowercase()).take(30) {
          q_words.insert(m.as_str().to_string());
        }
      }
      if q_words.len() < 2 {
        continue;
      }
      let mut votes: HashMap<usize, f64> = HashMap::new();
      for w in &q_words {
        if let Some(list) = inv.get(w) {
          let rarity = 1.0 / (list.len().max(1) as f64);
          for &idx in list {
            *votes.entry(idx).or_insert(0.0) += rarity;
          }
        }
      }
      let Some((&best_idx, &best_score)) = votes
        .iter()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
      else {
        continue;
      };
      if best_score < 0.8 {
        continue;
      }
      let (rel_md, arch_urls) = &reg[best_idx];
      let entry = result_map.entry(pinfo.rel.clone()).or_default();
      if !entry.md_paths.contains(rel_md) {
        entry.md_paths.push(rel_md.clone());
        entry
          .match_sources
          .push(format!("correspondence:{best_score:.2}"));
      }
      for au in arch_urls {
        let clean = page_re.replace(au, "").to_string();
        if !entry.archive_urls.contains(&clean) {
          entry.archive_urls.push(clean);
        }
      }
    }
  }

  result_map
}

pub fn find_new_pdf_mappings(
  tsv_path: Option<&Path>,
  gs_dir: Option<&Path>,
  vishvasa_dir: Option<&Path>,
  llm_label: &str,
  cache_file: Option<&Path>,
) -> Result<Vec<TsvRow>, String> {
  let sheet = tsv_store::read_tsv(tsv_path)?;
  let known_source_paths: HashSet<String> = sheet
    .rows
    .iter()
    .filter_map(|r| r.get("source_path").cloned())
    .collect();

  let gs = gs_dir
    .map(Path::to_path_buf)
    .unwrap_or_else(|| PathBuf::from(DEFAULT_GS_DIR));
  let vis = vishvasa_dir
    .map(Path::to_path_buf)
    .unwrap_or_else(|| PathBuf::from(expanduser(VISHVASA_DIR)));
  let cf = cache_file
    .map(Path::to_path_buf)
    .unwrap_or_else(default_cache_file);

  let (mut pdfs, size_to_paths) = scan_local_pdfs(&gs, EXEMPT_PREFIXES);
  let mut cache = load_cache(&cf);
  let items = fetch_archive_items(&mut cache, UPLOADERS, &cf);
  let mut result_map = match_by_size(&items, &cache, &size_to_paths);
  result_map = scan_vishvasa(&pdfs, result_map, &vis);
  result_map = ocr_match(&pdfs, result_map, &vis);
  result_map = correspondence_match(&pdfs, result_map, &vis);

  pdfs.sort_by(|a, b| a.rel.cmp(&b.rel));
  let mut new_rows = Vec::new();
  for p in pdfs {
    let catalog_path = get_catalog_source_path(&p.rel);
    if known_source_paths.contains(&p.rel) || known_source_paths.contains(&catalog_path) {
      continue;
    }
    let info = result_map.get(&p.rel).cloned().unwrap_or_default();
    let mut arch_seen = HashSet::new();
    let arch: Vec<String> = info
      .archive_urls
      .into_iter()
      .filter(|u| arch_seen.insert(u.clone()))
      .collect();
    let mut md_seen = HashSet::new();
    let site_paths: Vec<String> = info
      .md_paths
      .into_iter()
      .filter(|m| md_seen.insert(m.clone()))
      .map(|m| md_to_site_path(&m, SITE_BASE))
      .collect();
    let mut src_seen = HashSet::new();
    let sources: Vec<String> = info
      .match_sources
      .into_iter()
      .filter(|s| src_seen.insert(s.clone()))
      .collect();
    let map_source = if sources.is_empty() {
      llm_label.to_string()
    } else {
      sources.join(";")
    };

    let mut row = HashMap::new();
    row.insert("source_path".to_string(), catalog_path);
    row.insert("archive_urls".to_string(), arch.join("\n"));
    row.insert("site_path".to_string(), site_paths.join("\n"));
    row.insert("map_source".to_string(), map_source);
    new_rows.push(row);
  }
  Ok(new_rows)
}

pub fn sync_new_pdfs_to_sheet(
  tsv_path: Option<&Path>,
  dry_run: bool,
  llm_label: &str,
  gs_dir: Option<&Path>,
  vishvasa_dir: Option<&Path>,
) -> Result<(Vec<TsvRow>, Option<tsv_store::AppendResult>), String> {
  let rows = find_new_pdf_mappings(tsv_path, gs_dir, vishvasa_dir, llm_label, None)?;
  if rows.is_empty() || dry_run {
    return Ok((rows, None));
  }
  let res = tsv_store::append_rows(&rows, tsv_path, "add", false)?;
  Ok((rows, Some(res)))
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  #[test]
  fn test_normalize_exempt_and_scan_match() {
    assert_eq!(normalize("Atri-SaMhitA_1"), "atrisamhita1");
    assert!(is_exempt("bhAShA/test.pdf", EXEMPT_PREFIXES));
    assert!(!is_exempt("AgamaH/test.pdf", EXEMPT_PREFIXES));

    let tmp = std::env::temp_dir().join(format!("doc_curation_vvpdf_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let gs = tmp.join("gs/AgamaH");
    fs::create_dir_all(&gs).unwrap();
    let pdf_path = gs.join("atri_samhita.pdf");
    fs::write(&pdf_path, b"PDFBYTES123").unwrap();

    let (pdfs, size_map) = scan_local_pdfs(&tmp.join("gs"), EXEMPT_PREFIXES);
    assert_eq!(pdfs.len(), 1);
    assert_eq!(pdfs[0].rel, "AgamaH/atri_samhita.pdf");

    let items = vec![json!({ "identifier": "atri-item" })];
    let mut cache = HashMap::new();
    cache.insert(
      "atri-item".to_string(),
      json!({ "files": [{ "name": "atri_samhita.pdf", "source": "original", "size": "11" }] }),
    );
    let matched = match_by_size(&items, &cache, &size_map);
    assert_eq!(
      matched["AgamaH/atri_samhita.pdf"].archive_urls,
      vec!["https://archive.org/details/atri-item"]
    );

    let vis = tmp.join("vishvAsa/AgamaH/content");
    fs::create_dir_all(&vis).unwrap();
    fs::write(
      vis.join("atri_samhita.md"),
      "+++\ntitle = \"Atri\"\n+++\nhttps://archive.org/details/atri-item/page/n2\n",
    )
    .unwrap();
    let scanned = scan_vishvasa(&pdfs, matched, &tmp.join("vishvAsa"));
    assert_eq!(
      scanned["AgamaH/atri_samhita.pdf"].md_paths,
      vec!["AgamaH/content/atri_samhita.md"]
    );

    let _ = fs::remove_dir_all(&tmp);
  }
}
