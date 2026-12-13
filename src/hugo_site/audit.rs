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
  R.get_or_init(|| Regex::new(r"https?://indike\.org/pramana/([A-Za-z0-9._!*~@\-]+)").unwrap())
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
}

impl AuditReport {
  pub fn ok(&self) -> bool {
    self.collisions.is_empty() && self.missing_index.is_empty() && self.bad_frontmatter.is_empty()
      && self.unbalanced_details.is_empty() && self.duplicate_pramana.is_empty() && self.catalog_new.is_empty()
      && self.catalog_moved.is_empty() && self.catalog_multi_url.is_empty() && self.catalog_dead_urls.is_empty()
      && self.catalog_collisions.is_empty()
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

pub fn discover_indike_mappings(vishvasa_dir: &str) -> HashMap<String, (String, String)> {
  let root = PathBuf::from(expanduser(vishvasa_dir));
  let mut mappings: HashMap<String, (String, String)> = HashMap::new();
  let rollups: Vec<(&str, &str)> = vec![
    ("in.veda.samhita.krsnayajur*kathaka", "vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH/_index.md"),
    ("in.veda.samhita.krsnayajur*maitrayani", "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md"),
    ("in.veda.samhita.krsnayajur*maitrayani*unaccented", "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md"),
  ];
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
  for (node, rel) in rollups {
    let p = root.join(rel);
    if p.exists() {
      let url = format!("https://indike.org/pramana/{}", node);
      let key = indike_catalog_key(node);
      mappings.insert(key, (url, md_to_site_path(rel, SITE_BASE)));
    }
  }
  mappings
}

pub fn audit_catalog_sync(vishvasa_dir: &str, tsv_path: Option<&str>) -> (Vec<HashMap<String, String>>, HashMap<String, (String, String)>) {
  let mappings = discover_indike_mappings(vishvasa_dir);
  let rows = match tsv_path {
    Some(p) => read_tsv_rows(Path::new(p)),
    None => Vec::new(),
  };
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

fn site_url_exists_on_disk(url: &str, vishvasa_dir: &Path) -> bool {
  let u = url.trim();
  if !u.starts_with(SITE_BASE) { return true; }
  let rel = u[SITE_BASE.len()..].trim_matches('/').to_string();
  // url decode minimal
  let rel = percent_decode(&rel);
  if rel.is_empty() { return true; }
  let parts: Vec<&str> = rel.split('/').collect();
  let repo = parts[0];
  if STATIC_SITE_ROOTS.contains(&repo) { return true; }
  let base = vishvasa_dir.join(repo).join("content");
  if !base.is_dir() { return false; }
  let sub = if parts.len() > 1 { parts[1..].join("/") } else { String::new() };
  if sub.is_empty() { return true; }
  base.join(&sub).exists() || base.join(format!("{}.md", sub)).exists()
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
  let rows = match tsv_path { Some(p) => read_tsv_rows(Path::new(p)), None => Vec::new() };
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
