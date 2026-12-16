//! Port of pure zip/XML/text logic from `doc_curation.ebook.epub`.
//! Pandoc/Calibre subprocess edges stay in the Python shell.

use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn body_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| Regex::new(r"(?is)<body[^>]*>(.*)</body>").unwrap())
}
fn details_open_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  // Match <details ... open ...> where open is boolean (followed by whitespace or > / />).
  RE.get_or_init(|| Regex::new(r#"(?i)(<details\b[^>]*?)\sopen(\s|/?>)"#).unwrap())
}
fn details_open_exact_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| Regex::new(r"(?i)<details\s+open\s*>").unwrap())
}

fn normalize_path(base_dir: &str, href: &str) -> String {
  let joined = if base_dir.is_empty() { href.to_string() } else { format!("{}/{}", base_dir, href) };
  let mut parts: Vec<&str> = Vec::new();
  for part in joined.split('/') {
    if part == "." || part.is_empty() { continue; }
    if part == ".." { parts.pop(); } else { parts.push(part); }
  }
  parts.join("/")
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
  let pat = format!(r#"{}="([^"]*)""#, regex::escape(attr));
  if let Ok(re) = Regex::new(&pat) {
    if let Some(caps) = re.captures(tag) { return caps.get(1).map(|m| m.as_str().to_string()); }
  }
  let pat = format!(r#"{}='([^']*)'"#, regex::escape(attr));
  if let Ok(re) = Regex::new(&pat) {
    if let Some(caps) = re.captures(tag) { return caps.get(1).map(|m| m.as_str().to_string()); }
  }
  None
}

fn body_inner(text: &str) -> Result<String, String> {
  let caps = body_re().captures(text).ok_or_else(|| "No <body> in epub chapter".to_string())?;
  Ok(caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default())
}

fn read_zip_all(epub_path: &Path) -> Result<(Option<Vec<u8>>, Vec<(String, Vec<u8>)>), String> {
  let f = fs::File::open(epub_path).map_err(|e| e.to_string())?;
  let mut zip = ZipArchive::new(f).map_err(|e| e.to_string())?;
  let mut mimetype = None;
  let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
  for i in 0..zip.len() {
    let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
    let name = file.name().to_string();
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if name == "mimetype" { mimetype = Some(buf.clone()); }
    entries.push((name, buf));
  }
  Ok((mimetype, entries))
}

fn write_zip_all(epub_path: &Path, mimetype: Option<&[u8]>, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
  let tmp_path = epub_path.with_extension("epub.tmp");
  {
    let f = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
    let mut zout = ZipWriter::new(f);
    if let Some(mt) = mimetype {
      let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
      zout.start_file("mimetype", opts).map_err(|e| e.to_string())?;
      zout.write_all(mt).map_err(|e| e.to_string())?;
    }
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, blob) in entries {
      if name == "mimetype" { continue; }
      zout.start_file(name, opts).map_err(|e| e.to_string())?;
      zout.write_all(blob).map_err(|e| e.to_string())?;
    }
    zout.finish().map_err(|e| e.to_string())?;
  }
  fs::rename(&tmp_path, epub_path).map_err(|e| e.to_string())?;
  Ok(())
}

fn get_opf_path(container_xml: &str) -> Result<String, String> {
  let re = Regex::new(r#"(?s)<rootfile\b[^>]*\bfull-path="([^"]+)""#).map_err(|e| e.to_string())?;
  if let Some(caps) = re.captures(container_xml) { return Ok(caps.get(1).unwrap().as_str().to_string()); }
  let re = Regex::new(r#"(?s)<rootfile\b[^>]*\bfull-path='([^']+)'"#).map_err(|e| e.to_string())?;
  if let Some(caps) = re.captures(container_xml) { return Ok(caps.get(1).unwrap().as_str().to_string()); }
  Err("Could not find OPF rootfile in container.xml".to_string())
}

#[derive(Clone, Debug)]
struct ManifestItem { id: String, href: String, media_type: String, properties: String }

fn parse_manifest_items(opf: &str) -> Vec<ManifestItem> {
  let re = Regex::new(r"(?s)<item\b[^>]*/?>").unwrap();
  let mut out = Vec::new();
  for m in re.find_iter(opf) {
    let raw = m.as_str();
    out.push(ManifestItem {
      id: extract_attr(raw, "id").unwrap_or_default(),
      href: extract_attr(raw, "href").unwrap_or_default(),
      media_type: extract_attr(raw, "media-type").unwrap_or_default(),
      properties: extract_attr(raw, "properties").unwrap_or_default(),
    });
  }
  out
}

#[derive(Clone, Debug)]
struct SpineItemRef { idref: String, linear: String }

fn parse_spine_itemrefs(opf: &str) -> Vec<SpineItemRef> {
  let re = Regex::new(r"(?s)<itemref\b[^>]*/?>").unwrap();
  let mut out = Vec::new();
  for m in re.find_iter(opf) {
    let raw = m.as_str();
    out.push(SpineItemRef {
      idref: extract_attr(raw, "idref").unwrap_or_default(),
      linear: extract_attr(raw, "linear").unwrap_or_else(|| "yes".to_string()),
    });
  }
  out
}

fn remove_xml_elements_by_id_attr(xml: &str, tag: &str, attr: &str, ids: &std::collections::HashSet<String>) -> String {
  if ids.is_empty() { return xml.to_string(); }
  let re = Regex::new(&format!(r#"(?s)<{tag}\b[^>]*\b{attr}="([^"]*)"[^>]*/?>"#)).unwrap();
  let mut out = String::with_capacity(xml.len());
  let mut last = 0usize;
  for m in re.find_iter(xml) {
    let raw = &xml[m.start()..m.end()];
    let id = extract_attr(raw, attr).unwrap_or_default();
    if ids.contains(&id) {
      out.push_str(&xml[last..m.start()]);
      let mut endm = m.end();
      if xml[endm..].starts_with("\r\n") { endm += 2; } else if xml[endm..].starts_with('\n') { endm += 1; }
      last = endm;
    }
  }
  out.push_str(&xml[last..]);
  out
}

fn remove_guide_refs_by_basenames(xml: &str, removed_bases: &std::collections::HashSet<String>) -> String {
  if removed_bases.is_empty() { return xml.to_string(); }
  let re = Regex::new(r#"(?s)<reference\b[^>]*/?>"#).unwrap();
  let mut out = String::with_capacity(xml.len());
  let mut last = 0usize;
  for m in re.find_iter(xml) {
    let raw = &xml[m.start()..m.end()];
    let href = extract_attr(raw, "href").unwrap_or_default();
    let base = href.split('#').next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
    if removed_bases.contains(&base) {
      out.push_str(&xml[last..m.start()]);
      let mut endm = m.end();
      if xml[endm..].starts_with("\r\n") { endm += 2; } else if xml[endm..].starts_with('\n') { endm += 1; }
      last = endm;
    }
  }
  out.push_str(&xml[last..]);
  out
}

/// Join linear spine XHTML chapters into fewer, larger flows.
///
/// Mirrors `doc_curation.ebook.epub.merge_chapter_files`.
pub fn merge_chapter_files(epub_path: &str, keep_first_n: usize, max_files_per_chapter: usize) -> Result<(usize, usize), String> {
  let path = Path::new(epub_path);
  let (mimetype, entries) = read_zip_all(path)?;
  let mut blobs: HashMap<String, Vec<u8>> = entries.into_iter().collect();

  let container = String::from_utf8(blobs.get("META-INF/container.xml").cloned().ok_or("Missing META-INF/container.xml")?).map_err(|e| e.to_string())?;
  let opf_path = get_opf_path(&container)?;
  let opf_dir = Path::new(&opf_path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default().replace('\\', "/");
  let opf_text = String::from_utf8(blobs.get(&opf_path).cloned().ok_or("Missing OPF")?).map_err(|e| e.to_string())?;

  let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
  for item in parse_manifest_items(&opf_text) { manifest.insert(item.id.clone(), item); }
  let spine_refs = parse_spine_itemrefs(&opf_text);

  let mut files: Vec<(String, String)> = Vec::new();
  for sr in &spine_refs {
    if sr.linear == "no" { continue; }
    let Some(item) = manifest.get(&sr.idref) else { continue; };
    if item.properties.split_whitespace().any(|p| p == "nav") { continue; }
    if item.media_type == "application/xhtml+xml" || item.media_type == "text/html" {
      files.push((sr.idref.clone(), normalize_path(&opf_dir, &item.href)));
    }
  }

  let targets: Vec<(String, String)> = if keep_first_n >= files.len() { vec![] } else { files[keep_first_n..].to_vec() };
  if targets.len() < 2 { return Ok((targets.len(), 0)); }

  let mut runs: Vec<Vec<(String, String)>> = Vec::new();
  let mut i = 0usize;
  while i < targets.len() {
    let end = std::cmp::min(i + max_files_per_chapter, targets.len());
    runs.push(targets[i..end].to_vec());
    i = end;
  }

  let mut removed_names: std::collections::HashSet<String> = std::collections::HashSet::new();
  let mut removed_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
  let mut redirect: HashMap<String, String> = HashMap::new();

  for run in &runs {
    if run.is_empty() { continue; }
    let run_first = run[0].1.clone();
    let run_base = Path::new(&run_first).file_name().and_then(|s| s.to_str()).unwrap_or(&run_first).to_string();
    let mut combined = String::new();
    for (id, name) in run.iter().skip(1) {
      let blob = blobs.get(name).ok_or_else(|| format!("Missing chapter {name} in epub"))?;
      let text = String::from_utf8(blob.clone()).map_err(|e| e.to_string())?;
      let inner = body_inner(&text)?;
      combined.push('\n');
      combined.push_str(&inner);
      removed_names.insert(name.clone());
      removed_ids.insert(id.clone());
      let base = Path::new(name).file_name().and_then(|s| s.to_str()).unwrap_or(name).to_string();
      redirect.insert(base, run_base.clone());
    }
    if !combined.is_empty() {
      let blob = blobs.get(&run_first).ok_or_else(|| format!("Missing chapter {run_first} in epub"))?.clone();
      let run_text = String::from_utf8(blob).map_err(|e| e.to_string())?;
      let re = Regex::new(r"(?i)</body>").map_err(|e| e.to_string())?;
      let mut replaced = false;
      let new_text = re.replace(&run_text, |_caps: &regex::Captures| {
        if replaced { "</body>".to_string() } else { replaced = true; format!("{}\n</body>", combined) }
      }).to_string();
      blobs.insert(run_first.clone(), new_text.into_bytes());
    }
  }

  let names: Vec<String> = blobs.keys().cloned().collect();
  for name in names {
    if !(name.ends_with(".xhtml") || name.ends_with(".html") || name.ends_with(".ncx")) { continue; }
    let Some(blob) = blobs.get(&name).cloned() else { continue; };
    let Ok(text) = String::from_utf8(blob.clone()) else { continue; };
    let mut new_text = text.clone();
    for (removed_base, survivor_base) in &redirect {
      new_text = new_text.replace(&format!("{removed_base}#"), &format!("{survivor_base}#"));
      new_text = new_text.replace(&format!("\"{removed_base}\""), &format!("\"{survivor_base}\""));
      new_text = new_text.replace(&format!("'{removed_base}'"), &format!("'{survivor_base}'"));
    }
    if new_text != text { blobs.insert(name, new_text.into_bytes()); }
  }

  let mut new_opf = opf_text.clone();
  new_opf = remove_xml_elements_by_id_attr(&new_opf, "item", "id", &removed_ids);
  new_opf = remove_xml_elements_by_id_attr(&new_opf, "itemref", "idref", &removed_ids);
  let removed_bases: std::collections::HashSet<String> = removed_names.iter().map(|n| Path::new(n).file_name().and_then(|s| s.to_str()).unwrap_or(n).to_string()).collect();
  new_opf = remove_guide_refs_by_basenames(&new_opf, &removed_bases);
  let new_opf_bytes = if opf_text.trim_start().starts_with("<?xml") {
    let re = Regex::new(r"(?s)^\s*<\?xml[^?]*\?>\s*").map_err(|e| e.to_string())?;
    let body = re.replace(&new_opf, "").to_string();
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n{}", body).into_bytes()
  } else {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n{}", new_opf).into_bytes()
  };
  blobs.insert(opf_path.clone(), new_opf_bytes);
  for name in &removed_names { blobs.remove(name); }

  let mut out_entries: Vec<(String, Vec<u8>)> = blobs.into_iter().collect();
  out_entries.sort_by(|a, b| a.0.cmp(&b.0));
  write_zip_all(path, mimetype.as_deref(), &out_entries)?;
  Ok((targets.len(), removed_names.len()))
}

/// Post-process an EPUB to normalize `<details ... open>` to `<details ... open="open">`.
pub fn fix_details_in_epub(epub_path: &str) -> Result<bool, String> {
  let path = Path::new(epub_path);
  if !path.is_file() { return Ok(false); }
  let (mimetype, entries) = read_zip_all(path)?;
  let mut blobs: HashMap<String, Vec<u8>> = entries.into_iter().collect();
  let names: Vec<String> = blobs.keys().cloned().collect();
  for name in names {
    let lname = name.to_lowercase();
    if !(lname.ends_with(".xhtml") || lname.ends_with(".html") || lname.ends_with(".htm")) { continue; }
    let Some(blob) = blobs.get(&name).cloned() else { continue; };
    let Ok(text) = String::from_utf8(blob.clone()) else { continue; };
    let mut fixed = details_open_re().replace_all(&text, |caps: &regex::Captures| {
      format!("{} open=\"open\"{}", &caps[1], &caps[2])
    }).to_string();
    fixed = details_open_exact_re().replace_all(&fixed, r#"<details open="open">"#).to_string();
    if fixed != text { blobs.insert(name, fixed.into_bytes()); }
  }
  let mut out_entries: Vec<(String, Vec<u8>)> = blobs.into_iter().collect();
  out_entries.sort_by(|a, b| a.0.cmp(&b.0));
  write_zip_all(path, mimetype.as_deref(), &out_entries)?;
  Ok(true)
}

pub fn make_script_epubs(
  epub_path: &Path,
  md_path: &Path,
  metadata: &md_curation::file::Metadata,
  pandoc_extra_args: &[String],
  scripts: &[&str],
) -> Result<(), String> {
  crate::ebook::pandoc_helper::pandoc_from_md_file(
    md_path,
    epub_path,
    "epub",
    Some(metadata),
    Some(pandoc_extra_args),
  )?;
  let _ = fix_details_in_epub(&epub_path.to_string_lossy())?;

  let mut cur_md = md_path.to_path_buf();
  let mut cur_epub = epub_path.to_path_buf();
  for &script in scripts {
    let epub_dir = cur_epub.parent().unwrap_or_else(|| Path::new(".")).join(script);
    fs::create_dir_all(&epub_dir).map_err(|e| e.to_string())?;
    let md_name = cur_md.file_name().and_then(|s| s.to_str()).unwrap_or("book.md");
    let epub_name = cur_epub.file_name().and_then(|s| s.to_str()).unwrap_or("book.epub");
    cur_md = epub_dir.join(md_name);
    cur_epub = epub_dir.join(epub_name);
    crate::ebook::pandoc_helper::pandoc_from_md_file(
      &cur_md,
      &cur_epub,
      "epub",
      Some(metadata),
      Some(pandoc_extra_args),
    )?;
    let _ = fix_details_in_epub(&cur_epub.to_string_lossy())?;
  }
  Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn epub_from_md_file(
  md_path: &Path,
  epub_path: &Path,
  css_path: Option<&Path>,
  metadata: &md_curation::file::Metadata,
  file_split_level: usize,
  toc_depth: usize,
  scripts: &[&str],
  overwrite: &str,
  chapter_page_breaks: bool,
) -> Result<std::path::PathBuf, String> {
  let md_dir = md_path.parent().unwrap_or_else(|| Path::new("."));
  let make_args = |split_lvl: usize, td: usize, css: Option<&Path>| -> Vec<String> {
    let mut args = vec![
      "--toc".to_string(),
      format!("--toc-depth={td}"),
      format!("--split-level={split_lvl}"),
    ];
    if let Some(cp) = css {
      args.push(format!("--css={}", cp.display()));
    }
    args.push("--resource-path".to_string());
    args.push(md_dir.to_string_lossy().into_owned());
    args
  };

  let epub_str = epub_path.to_string_lossy();
  let md_min = std::path::PathBuf::from(epub_str.replace(".epub", "_min.md"));
  let ow_re = regex::Regex::new(overwrite).map_err(|e| e.to_string())?;
  let mut eff_ow = overwrite.to_string();

  if !epub_path.exists() || ow_re.is_match("epub") {
    let args = make_args(file_split_level, toc_depth, css_path);
    make_script_epubs(epub_path, md_path, metadata, &args, scripts)?;
    let epub_min = std::path::PathBuf::from(epub_str.replace(".epub", "_min.epub"));
    let args_min = make_args(1, 6, css_path);
    make_script_epubs(&epub_min, &md_min, metadata, &args_min, scripts)?;
    if !chapter_page_breaks {
      let mut all_s: Vec<Option<&str>> = vec![None];
      all_s.extend(scripts.iter().copied().map(Some));
      for s in all_s {
        let target = match s {
          None => epub_min.clone(),
          Some(sc) => epub_min
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(sc)
            .join(epub_min.file_name().unwrap()),
        };
        if target.exists() {
          let _ = merge_chapter_files(&target.to_string_lossy(), 1, 1000)?;
        }
      }
    }
    eff_ow = ".*".to_string();
  }

  let eff_re = regex::Regex::new(&eff_ow).map_err(|e| e.to_string())?;
  if eff_re.is_match("pdf") || eff_re.is_match("missing") {
    let mut args_nt = make_args(1, 6, css_path);
    args_nt.retain(|a| a != "--toc");
    let epub_nt = std::path::PathBuf::from(epub_str.replace(".epub", "_min_notoc.epub"));
    make_script_epubs(&epub_nt, &md_min, metadata, &args_nt, scripts)?;
    if !chapter_page_breaks {
      let mut all_s: Vec<Option<&str>> = vec![None];
      all_s.extend(scripts.iter().copied().map(Some));
      for s in all_s {
        let target = match s {
          None => epub_nt.clone(),
          Some(sc) => epub_nt
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(sc)
            .join(epub_nt.file_name().unwrap()),
        };
        if target.exists() {
          let _ = merge_chapter_files(&target.to_string_lossy(), 1, 1000)?;
        }
      }
    }
    if let Some(cp) = css_path {
      let css_2col = std::path::PathBuf::from(cp.to_string_lossy().replace(".css", "_2col.css"));
      let args_2col = make_args(1, 6, Some(&css_2col));
      let epub_2col = std::path::PathBuf::from(epub_str.replace(".epub", "_min_notoc_2cols.epub"));
      make_script_epubs(&epub_2col, &md_min, metadata, &args_2col, scripts)?;
      if !(chapter_page_breaks && crate::ebook::calibre_helper::has_2170285_fix()) {
        let max_ch = if chapter_page_breaks { 6 } else { 1000 };
        for &sc in scripts {
          let target = epub_2col
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(sc)
            .join(epub_2col.file_name().unwrap());
          if target.exists() {
            let _ = merge_chapter_files(&target.to_string_lossy(), 1, max_ch)?;
          }
        }
      }
    }
  }
  Ok(epub_path.to_path_buf())
}

pub fn epub_for_kobo(epub_path: &Path) -> Result<std::path::PathBuf, String> {
  let dir = epub_path.parent().unwrap_or_else(|| Path::new("."));
  let out = std::process::Command::new("/home/vvasuki/go/bin/kepubify")
    .arg(epub_path)
    .arg("-o")
    .arg(dir)
    .output()
    .map_err(|e| e.to_string())?;
  if !out.status.success() {
    return Err(format!("kepubify failed: {}", String::from_utf8_lossy(&out.stderr)));
  }
  Ok(std::path::PathBuf::from(epub_path.to_string_lossy().replace(".epub", ".kepub.epub")))
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::io::{Read, Write};
  use std::time::{SystemTime, UNIX_EPOCH};

  fn make_temp_dir(name: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("doc_curation_epub_test_{}_{}_{}", name, std::process::id(), nanos));
    fs::create_dir_all(&p).unwrap();
    p
  }

  fn make_test_epub(path: &Path) {
    let f = fs::File::create(path).unwrap();
    let mut zout = ZipWriter::new(f);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let defl = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zout.start_file("mimetype", stored).unwrap();
    zout.write_all(b"application/epub+zip").unwrap();
    zout.start_file("META-INF/container.xml", defl).unwrap();
    zout.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
    let opf = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
<manifest>
<item id="title" href="title.xhtml" media-type="application/xhtml+xml"/>
<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
<item id="ch2" href="ch2.xhtml" media-type="application/xhtml+xml"/>
</manifest>
<spine><itemref idref="title"/><itemref idref="ch1"/><itemref idref="ch2"/></spine>
</package>"#;
    zout.start_file("EPUB/content.opf", defl).unwrap();
    zout.write_all(opf.as_bytes()).unwrap();
    zout.start_file("EPUB/title.xhtml", defl).unwrap();
    zout.write_all(b"<html><body><h1>Title</h1></body></html>").unwrap();
    zout.start_file("EPUB/ch1.xhtml", defl).unwrap();
    zout.write_all(b"<html><body><h1>Ch1</h1><p>Alpha</p></body></html>").unwrap();
    zout.start_file("EPUB/ch2.xhtml", defl).unwrap();
    zout.write_all(b"<html><body><h1>Ch2</h1><p>Beta</p></body></html>").unwrap();
    zout.finish().unwrap();
  }

  #[test]
  fn test_merge_chapter_files() {
    let dir = make_temp_dir("merge");
    let epub = dir.join("sample.epub");
    make_test_epub(&epub);
    let (joined, removed) = merge_chapter_files(epub.to_str().unwrap(), 1, 10).unwrap();
    assert_eq!(joined, 2);
    assert_eq!(removed, 1);
    let f = fs::File::open(&epub).unwrap();
    let mut zip = ZipArchive::new(f).unwrap();
    let mut ch1 = String::new();
    zip.by_name("EPUB/ch1.xhtml").unwrap().read_to_string(&mut ch1).unwrap();
    assert_eq!(ch1.matches("Alpha").count(), 1);
    assert_eq!(ch1.matches("Beta").count(), 1);
    assert!(zip.by_name("EPUB/ch2.xhtml").is_err());
    let _ = fs::remove_dir_all(dir);
  }

  #[test]
  fn test_fix_details_in_epub() {
    let dir = make_temp_dir("details");
    let epub = dir.join("d.epub");
    let f = fs::File::create(&epub).unwrap();
    let mut zout = ZipWriter::new(f);
    let defl = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zout.start_file("a.xhtml", defl).unwrap();
    zout.write_all(b"<html><body><details open><p>x</p></details></body></html>").unwrap();
    zout.finish().unwrap();
    fix_details_in_epub(epub.to_str().unwrap()).unwrap();
    let f = fs::File::open(&epub).unwrap();
    let mut zip = ZipArchive::new(f).unwrap();
    let mut s = String::new();
    zip.by_name("a.xhtml").unwrap().read_to_string(&mut s).unwrap();
    assert!(s.contains("open=\"open\""));
    let _ = fs::remove_dir_all(dir);
  }
}
