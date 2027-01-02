//! Fast `page_index.tsv` generator for static Markdown/Git archive repos (e.g. `hindu-comm/*`).
//!
//! Produces `<repo>/page_index.tsv` with `rel_path\ttitle` rows sorted by `rel_path`
//! without reading entire file bodies into memory.

use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &[
  ".git",
  ".github",
  ".idea",
  ".vscode",
  "node_modules",
  "build_github",
  "public",
  "target",
  "__pycache__",
];

const SKIP_FILES: &[&str] = &[
  "page_index.tsv",
  ".groups_scrape_state.json",
  ".DS_Store",
];

#[derive(Debug, Clone, Serialize)]
pub struct PageIndexStats {
  pub repo_dir: String,
  pub index_path: String,
  pub entry_count: usize,
  pub bytes_written: u64,
}

fn clean_title_text(raw: &str) -> String {
  raw
    .replace(['\t', '\r', '\n'], " ")
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

fn title_from_filename(rel_path: &str) -> String {
  let fname = Path::new(rel_path)
    .file_name()
    .and_then(|s| s.to_str())
    .unwrap_or(rel_path);
  let stem = fname
    .strip_suffix(".md")
    .or_else(|| fname.strip_suffix(".html"))
    .or_else(|| fname.strip_suffix(".txt"))
    .unwrap_or(fname);
  clean_title_text(&stem.replace('_', " "))
}

fn unquote_frontmatter_value(val: &str) -> String {
  let t = val.trim();
  if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
    let inner = &t[1..t.len() - 1];
    if t.starts_with('"') {
      return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    return inner.replace("''", "'");
  }
  t.to_string()
}

/// Read only the frontmatter / leading heading of a Markdown file to extract `title`.
pub fn extract_md_title(path: &Path, rel_path: &str) -> String {
  let Ok(file) = File::open(path) else {
    return title_from_filename(rel_path);
  };
  let mut reader = BufReader::new(file);
  let mut line = String::new();
  if reader.read_line(&mut line).ok().unwrap_or(0) == 0 {
    return title_from_filename(rel_path);
  }
  let first = line.trim();
  if first == "+++" || first == "---" {
    let delim = first.to_string();
    let mut lines_read = 0usize;
    while lines_read < 80 {
      line.clear();
      let n = reader.read_line(&mut line).ok().unwrap_or(0);
      if n == 0 {
        break;
      }
      lines_read += 1;
      let trimmed = line.trim();
      if trimmed == delim {
        break;
      }
      if let Some(rest) = trimmed.strip_prefix("title") {
        let rest_t = rest.trim_start();
        if let Some(val) = rest_t.strip_prefix('=').or_else(|| rest_t.strip_prefix(':')) {
          let title = clean_title_text(&unquote_frontmatter_value(val));
          if !title.is_empty() {
            return title;
          }
        }
      }
    }
  } else if let Some(h) = first.strip_prefix("# ") {
    let title = clean_title_text(h);
    if !title.is_empty() {
      return title;
    }
  }

  title_from_filename(rel_path)
}

fn is_indexable_file(rel_path: &str) -> bool {
  let fname = Path::new(rel_path)
    .file_name()
    .and_then(|s| s.to_str())
    .unwrap_or("");
  if fname.is_empty() || fname.starts_with('.') || SKIP_FILES.contains(&fname) {
    return false;
  }
  let low = fname.to_lowercase();
  low.ends_with(".md")
    || low.ends_with(".html")
    || low.ends_with(".txt")
    || low.ends_with(".pdf")
    || low.ends_with(".mp3")
    || low.ends_with(".m4a")
    || low.ends_with(".mp4")
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
  let entries = fs::read_dir(dir)
    .map_err(|e| format!("Failed reading {}: {e}", dir.display()))?;
  for entry in entries.flatten() {
    let p = entry.path();
    let name = entry.file_name().to_string_lossy().into_owned();
    if p.is_dir() {
      if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
        continue;
      }
      collect_files(root, &p, out)?;
    } else if p.is_file() {
      let rel = p
        .strip_prefix(root)
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .replace('\\', "/");
      if is_indexable_file(&rel) {
        out.push((rel, p));
      }
    }
  }
  Ok(())
}

pub fn generate_page_index(repo_dir: &Path, dry_run: bool) -> Result<PageIndexStats, String> {
  if !repo_dir.is_dir() {
    return Err(format!("Not a directory: {}", repo_dir.display()));
  }
  let mut files = Vec::new();
  collect_files(repo_dir, repo_dir, &mut files)?;
  files.sort_by(|a, b| a.0.cmp(&b.0));

  let mut rows: Vec<(String, String)> = Vec::with_capacity(files.len());
  let mut seen = BTreeSet::new();
  for (rel, full) in files {
    if !seen.insert(rel.clone()) {
      continue;
    }
    let title = if rel.to_lowercase().ends_with(".md") {
      extract_md_title(&full, &rel)
    } else {
      title_from_filename(&rel)
    };
    rows.push((rel, title));
  }

  let index_path = repo_dir.join("page_index.tsv");
  let mut bytes_written = 0u64;
  if !dry_run {
    let f = File::create(&index_path)
      .map_err(|e| format!("Failed writing {}: {e}", index_path.display()))?;
    let mut w = BufWriter::new(f);
    writeln!(w, "rel_path\ttitle").map_err(|e| e.to_string())?;
    for (rel, title) in &rows {
      writeln!(w, "{rel}\t{title}").map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())?;
    bytes_written = fs::metadata(&index_path).map(|m| m.len()).unwrap_or(0);
  }

  Ok(PageIndexStats {
    repo_dir: repo_dir.display().to_string(),
    index_path: index_path.display().to_string(),
    entry_count: rows.len(),
    bytes_written,
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_generate_page_index_extracts_toml_yaml_and_sorts() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_page_idx_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("2010/02")).unwrap();
    fs::create_dir_all(tmp.join(".git")).unwrap();
    fs::write(tmp.join(".git/config"), "ignored").unwrap();
    fs::write(tmp.join(".groups_scrape_state.json"), "{}").unwrap();
    fs::write(
      tmp.join("2010/02/001_subrahmanyam_korada.md"),
      "+++\ntitle = \"001 subrahmanyam korada\"\n+++\nBody\n",
    )
    .unwrap();
    fs::write(
      tmp.join("2010/02/002_yaml.md"),
      "---\ntitle: 'YAML\tTitle'\n---\nBody\n",
    )
    .unwrap();
    fs::write(tmp.join("2010/02/003_plain_stem.md"), "No frontmatter\n").unwrap();

    let stats = generate_page_index(&tmp, false).unwrap();
    assert_eq!(stats.entry_count, 3);
    let tsv = fs::read_to_string(tmp.join("page_index.tsv")).unwrap();
    assert_eq!(
      tsv,
      "rel_path\ttitle\n\
       2010/02/001_subrahmanyam_korada.md\t001 subrahmanyam korada\n\
       2010/02/002_yaml.md\tYAML Title\n\
       2010/02/003_plain_stem.md\t003 plain stem\n"
    );
    let _ = fs::remove_dir_all(&tmp);
  }
}
