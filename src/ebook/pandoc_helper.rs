//! Pandoc helpers (`doc_curation.ebook.pandoc_helper`) — Rust implementation invoking `pandoc` CLI.

use fancy_regex::Regex as FRegex;
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

fn multi_newline_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\n\n+").unwrap())
}
fn soft_wrap_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"([^\s|])\n([^\-\s|>])").unwrap())
}
fn inline_comment_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\+\+\+(\(.+?\))\+\+\+").unwrap())
}

/// Clean pandoc markdown output (post-processing done after pandoc conversion).
pub fn clean_pandoc_md(content: &str) -> String {
  let mut c = content.to_string();
  c = multi_newline_re().replace_all(&c, "\n\n").into_owned();
  c = soft_wrap_re().replace_all(&c, "$1 $2").into_owned();
  c
}

/// Convert `+++((...))+++` markers to inline comment spans (EPUB path).
pub fn inline_comments_to_span(content: &str) -> String {
  inline_comment_re()
    .replace_all(content, r#"<span class="inline_comment">$1</span>"#)
    .into_owned()
}

fn find_bin(name: &str) -> Option<PathBuf> {
  if name == "pandoc" && Path::new("/usr/bin/pandoc").is_file() {
    if let Ok(path_var) = std::env::var("PATH") {
      for dir in std::env::split_paths(&path_var) {
        let p = dir.join(name);
        if p.is_file() {
          return Some(p);
        }
      }
    }
    return Some(PathBuf::from("/usr/bin/pandoc"));
  }
  let path_var = std::env::var_os("PATH")?;
  for dir in std::env::split_paths(&path_var) {
    let p = dir.join(name);
    if p.is_file() {
      return Some(p);
    }
  }
  None
}

fn run_pandoc_text(
  source: &str,
  from_fmt: &str,
  to_fmt: &str,
  extra_args: &[String],
  output_file: Option<&Path>,
) -> Result<String, String> {
  let pandoc = find_bin("pandoc").ok_or_else(|| "pandoc not found in PATH".to_string())?;
  let mut cmd = Command::new(pandoc);
  cmd.arg("--from").arg(from_fmt).arg("--to").arg(to_fmt);
  for a in extra_args {
    cmd.arg(a);
  }
  if let Some(out) = output_file {
    cmd.arg("-o").arg(out);
  }
  cmd.stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

  let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn pandoc: {e}"))?;
  if let Some(mut stdin) = child.stdin.take() {
    stdin
      .write_all(source.as_bytes())
      .map_err(|e| format!("Failed writing to pandoc stdin: {e}"))?;
  }
  let out = child.wait_with_output().map_err(|e| e.to_string())?;
  if !out.status.success() {
    let stderr = String::from_utf8_lossy(&out.stderr);
    return Err(format!("pandoc failed ({}): {stderr}", out.status));
  }
  Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn get_md_with_pandoc(
  content_in: &str,
  source_format: Option<&str>,
  pandoc_extra_args: Option<&[String]>,
) -> Result<String, String> {
  let fmt = source_format.unwrap_or("html-native_divs-native_spans");
  let default_args = vec!["--markdown-headings=atx".to_string()];
  let args = pandoc_extra_args.unwrap_or(&default_args);
  let raw = run_pandoc_text(content_in, fmt, "gfm-raw_html", args, None)?;
  Ok(clean_pandoc_md(&raw))
}

pub fn pandoc_dump_md(
  md_file: &mut MdFile,
  content: &str,
  source_format: &str,
  dry_run: bool,
  metadata: &Metadata,
  pandoc_extra_args: Option<&[String]>,
) -> Result<(), String> {
  let md = get_md_with_pandoc(content, Some(source_format), pandoc_extra_args)?;
  md_file
    .dump_to_file(metadata, &md, dry_run, false)
    .map_err(|e| e.to_string())
}

pub fn import_with_pandoc(
  md_file: &mut MdFile,
  source_file: &Path,
  source_format: &str,
  dry_run: bool,
  metadata: &Metadata,
  pandoc_extra_args: Option<&[String]>,
) -> Result<(), String> {
  let mut src_path = source_file.to_path_buf();
  let mut fmt = source_format.to_string();
  if fmt == "rtf" {
    let s = src_path.to_string_lossy().replace(".rtf", ".html");
    let html_path = PathBuf::from(&s);
    let _ = Command::new("Ted")
      .arg("--saveTo")
      .arg(&src_path)
      .arg(&html_path)
      .status();
    if !html_path.is_file() {
      return Ok(());
    }
    src_path = html_path;
    fmt = "html".to_string();
  }
  let raw = fs::read_to_string(&src_path).map_err(|e| e.to_string())?;
  pandoc_dump_md(md_file, &raw, &fmt, dry_run, metadata, pandoc_extra_args)
}

pub fn pandoc_from_md_file(
  md_path: &Path,
  dest_path: &Path,
  dest_format: &str,
  metadata: Option<&Metadata>,
  pandoc_extra_args: Option<&[String]>,
) -> Result<(), String> {
  let mut extra = pandoc_extra_args.map(|s| s.to_vec()).unwrap_or_default();
  let mut mf = MdFile::new(md_path.to_string_lossy().into_owned(), None);
  let (mut meta_in, mut content_in) = mf.read().map_err(|e| e.to_string())?;
  if let Some(m) = metadata {
    for (k, v) in m {
      meta_in.insert(k.clone(), v.clone());
    }
  }
  let _ = FrontmatterType::Yaml;
  let yaml_str = serde_yaml::to_string(&meta_in).map_err(|e| e.to_string())?;
  content_in = format!("---\n{yaml_str}---\n# ॐ\n\n{content_in}");
  if dest_format == "epub" {
    content_in = inline_comments_to_span(&content_in);
  }
  if let Some(parent) = dest_path.parent() {
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
  }
  if dest_format == "pdf" {
    extra.extend([
      "--pdf-engine=xelatex".to_string(),
      "-V".to_string(),
      "mainfont=Noto Sans".to_string(),
      "-V".to_string(),
      "devanagarifont=Noto Sans Devanagari".to_string(),
    ]);
  }
  run_pandoc_text(
    &content_in,
    "gfm+raw_html-smart+footnotes",
    dest_format,
    &extra,
    Some(dest_path),
  )?;
  Ok(())
}

fn pick_font(candidates: &[&str]) -> String {
  if find_bin("fc-list").is_none() {
    return candidates[0].to_string();
  }
  if let Ok(out) = Command::new("fc-list").arg(":family").output() {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let families: Vec<&str> = stdout.lines().map(|l| l.trim()).collect();
    for cand in candidates {
      if families.iter().any(|f| f.eq_ignore_ascii_case(cand)) {
        return (*cand).to_string();
      }
    }
  }
  candidates[0].to_string()
}

pub fn to_pdf(epub_path: &Path, paper_size: &str) -> Result<PathBuf, String> {
  let epub_str = epub_path.to_string_lossy();
  let re = regex::Regex::new(r"(_min.*)?\.epub$").unwrap();
  let dest_str = re.replace(&epub_str, format!("_{paper_size}.pdf").as_str()).into_owned();
  let dest_path = PathBuf::from(dest_str);

  let pandoc = find_bin("pandoc").ok_or_else(|| "pandoc not found in PATH".to_string())?;
  let pdf_engine = if find_bin("lualatex").is_some() {
    "lualatex"
  } else if find_bin("xelatex").is_some() {
    "xelatex"
  } else {
    return Err("Neither lualatex nor xelatex found in PATH".to_string());
  };

  let paper_token = if paper_size.ends_with("paper") {
    paper_size.to_string()
  } else {
    format!("{paper_size}paper")
  };
  let geometry = format!("{paper_token},left=0.5in,right=0.5in,top=0.33in,bottom=0.33in");

  let mainfont = pick_font(&["Siddhanta", "Adishila San", "Sanskrit 2003", "Chandas"]);
  let devanagarifont = pick_font(&[
    "Noto Serif Devanagari",
    "Noto Sans Devanagari",
    "Siddhanta",
    "Chandas",
    "Murty Sanskrit",
    "Sanskrit 2003",
  ]);
  let sansfont = pick_font(&["Noto Sans", "DejaVu Sans", "FreeSans"]);
  let monofont = pick_font(&["Noto Sans Mono", "DejaVu Sans Mono", "Nimbus Mono PS"]);

  let run_engine = |engine: &str, mf: &str, devf: &str, sf: &str, mono: &str| -> Result<(), String> {
    let out = Command::new(&pandoc)
      .arg(epub_path)
      .arg("-o")
      .arg(&dest_path)
      .args(["--pdf-engine", engine])
      .args(["-V", &format!("geometry={geometry}")])
      .args(["-V", &format!("mainfont={mf}")])
      .args(["-V", &format!("devanagarifont={devf}")])
      .args(["-V", &format!("sansfont={sf}")])
      .args(["-V", &format!("monofont={mono}")])
      .args(["-V", "Script=Devanagari,Language=DFLT,Renderer=Harfbuzz"])
      .args(["-V", "devanagarifontoptions=Script=Devanagari,Language=DFLT,Renderer=Harfbuzz"])
      .arg("--toc")
      .args(["-V", "colorlinks=true"])
      .args(["-V", "date="])
      .output()
      .map_err(|e| e.to_string())?;
    if out.status.success() {
      Ok(())
    } else {
      Err(format!(
        "pandoc/{engine} failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
      ))
    }
  };

  if let Err(first_err) = run_engine(pdf_engine, &mainfont, &devanagarifont, &sansfont, &monofont) {
    if find_bin("xelatex").is_none() {
      return Err(first_err);
    }
    run_engine(
      "xelatex",
      "Noto Serif",
      "Noto Serif Devanagari",
      "Noto Sans",
      "Noto Sans Mono",
    )?;
  }
  Ok(dest_path)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_clean_pandoc_md_collapses_newlines() {
    assert_eq!(clean_pandoc_md("a\n\n\n\nb"), "a\n\nb");
  }

  #[test]
  fn test_clean_pandoc_md_joins_soft_wraps() {
    assert_eq!(clean_pandoc_md("hello\nworld"), "hello world");
    assert_eq!(clean_pandoc_md("a|\n|b"), "a|\n|b");
  }

  #[test]
  fn test_inline_comments_to_span() {
    let out = inline_comments_to_span("x +++((hi))+++ y");
    assert_eq!(out, "x <span class=\"inline_comment\">((hi))</span> y");
  }

  #[test]
  fn test_get_md_with_pandoc_html() {
    if find_bin("pandoc").is_none() {
      return;
    }
    let out = get_md_with_pandoc("<p>Hello <b>world</b></p>", None, None).unwrap();
    assert!(out.contains("Hello **world**"));
  }
}
