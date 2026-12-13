use fancy_regex::Regex as FRegex;
use std::sync::OnceLock;

fn data_image_def_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"(?m)^\[image\d+\]:\s*<data:image/[^>]+>\s*$").unwrap())
}
fn data_image_ref_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"!\[[^\]]*\]\[image\d+\]").unwrap())
}
fn data_image_inline_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"!\[[^\]]*\]\(data:image/[^)]+\)").unwrap())
}
fn drive_md_escape_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r#"\\([\-.\[\]\(\)\*_\|`#&+!<>])"#).unwrap())
}
fn stray_html_tag_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"</?(?!details|summary\b)[A-Za-z][^>\n]{0,40}>").unwrap())
}
fn nl3_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\n{3,}").unwrap())
}

/// Pure text-cleaning core for Google Drive ``text/markdown`` OCR export.
/// Strips data-image defs/refs/inline, bold/italic jitter, escaped punctuation,
/// stray non-details HTML tags, watermark substrings, normalizes newlines/spaces.
/// Tamil/Telugu transliteration is intentionally left to the Python shell (network/aksharamukha).
pub fn clean_drive_ocr_markdown_pure(
  text: &str,
  watermark_substrings: &[String],
  strip_bold_italic: bool,
) -> String {
  if text.is_empty() {
    return String::new();
  }
  let mut out = data_image_def_re().replace_all(text, "").to_string();
  out = data_image_ref_re().replace_all(&out, "").to_string();
  out = data_image_inline_re().replace_all(&out, "").to_string();
  if strip_bold_italic {
    out = out.replace("**", "").replace("__", "");
  }
  out = drive_md_escape_re().replace_all(&out, "$1").to_string();
  out = stray_html_tag_re().replace_all(&out, "").to_string();
  for wm in watermark_substrings {
    if wm.is_empty() { continue; }
    // Case-insensitive literal replacement, mirroring Python re.escape + re.I.
    let pat = format!("(?i){}", fancy_regex::escape(wm));
    if let Ok(re) = FRegex::new(&pat) {
      out = re.replace_all(&out, "").to_string();
    }
  }
  out = out.replace("\r\n", "\n").replace('\r', "\n").replace('\x0c', "\n\n");
  let lines: Vec<String> = out.split('\n').map(|ln| ln.trim_end().to_string()).collect();
  out = lines.join("\n");
  out = nl3_re().replace_all(&out, "\n\n").to_string();
  out.trim().to_string()
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn test_clean_drive_ocr_markdown_pure() {
    let raw = "**In Tamil** heritage**, the** Madras\\-600\\.\n\n![][image1]\nwww.sadagopan.org\n<span>Keep</span> text with \\| danda and **bold**.\n\n[image1]: <data:image/png;base64,AAAA>\n";
    let cleaned = clean_drive_ocr_markdown_pure(raw, &["www.sadagopan.org".to_string()], true);
    assert!(!cleaned.contains("data:image"));
    assert!(!cleaned.contains("sadagopan.org"));
    assert!(!cleaned.contains("**"));
    assert!(cleaned.contains("Madras-600."));
    assert!(cleaned.contains("Keep text with | danda and bold."));
  }
}
