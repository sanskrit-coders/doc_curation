//! Port of pure logic from `doc_curation.ebook.pdf_book.removewatermark`.
//! The pdftk subprocess CLI orchestration stays in the Python shell.

use regex::bytes::Regex as BRegex;
use std::sync::OnceLock;

fn objstart_re() -> &'static BRegex {
  static RE: OnceLock<BRegex> = OnceLock::new();
  RE.get_or_init(|| BRegex::new(r"^\d+ \d+ obj\s*$").unwrap())
}

pub fn get_outfilename(infilename: &str) -> String {
  if infilename.ends_with(".pdf") {
    format!("{}.scrubbed.pdf", &infilename[..infilename.len() - 4])
  } else {
    format!("{}.scrubbed", infilename)
  }
}

/// Remove innermost PDF objects containing `needle`.
///
/// Mirrors the Python `remove_watermark_objects` logic.
pub fn remove_watermark_objects_bytes(input: &[u8], needle: &[u8]) -> Result<Vec<u8>, String> {
  let mut out: Vec<u8> = Vec::with_capacity(input.len());
  let mut buffer: Option<Vec<Vec<u8>>> = None;
  let mut foundneedle = false;
  // Iterate over lines preserving line endings as much as possible.
  let mut start = 0usize;
  let mut lines: Vec<Vec<u8>> = Vec::new();
  let mut i = 0usize;
  while i < input.len() {
    if input[i] == b'\n' {
      lines.push(input[start..=i].to_vec());
      start = i + 1;
    }
    i += 1;
  }
  if start < input.len() {
    lines.push(input[start..].to_vec());
  }

  let write_buffer = |out: &mut Vec<u8>, buf: &Vec<Vec<u8>>| {
    for line in buf {
      out.extend_from_slice(line);
    }
  };

  for line in lines {
    // Strip trailing \r?\n for matching, like Python's line patterns do.
    let mut trimmed = line.clone();
    while trimmed.last() == Some(&b'\n') || trimmed.last() == Some(&b'\r') {
      trimmed.pop();
    }
    if objstart_re().is_match(&trimmed) {
      if let Some(ref buf) = buffer {
        write_buffer(&mut out, buf);
      }
      buffer = Some(vec![line.clone()]);
      foundneedle = false;
    } else if trimmed == b"endobj" {
      if !foundneedle {
        let mut buf = buffer.unwrap_or_else(Vec::new);
        buf.push(line.clone());
        write_buffer(&mut out, &buf);
      }
      buffer = None;
      foundneedle = false;
    } else if contains_bytes(&line, needle) {
      let buf_len = buffer.as_ref().map(|b| b.len()).unwrap_or(0);
      if buf_len <= 5 {
        return Err("Needle found and we are not in an object".to_string());
      }
      foundneedle = true;
    } else if let Some(ref mut buf) = buffer {
      buf.push(line.clone());
    } else {
      out.extend_from_slice(&line);
    }
  }
  // Flush dangling buffer (shouldn't happen in well-formed PDF, but be safe).
  if let Some(ref buf) = buffer {
    write_buffer(&mut out, buf);
  }
  Ok(out)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
  if needle.is_empty() { return true; }
  haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_get_outfilename() {
    assert_eq!(get_outfilename("a.pdf"), "a.scrubbed.pdf");
    assert_eq!(get_outfilename("a.bin"), "a.bin.scrubbed");
  }

  #[test]
  fn test_remove_watermark_objects_bytes() {
    // Need >5 buffer lines before needle, matching Python's guard.
    let input = b"header\n1 0 obj\n<< /A 1 >>\n/Line2\n/Line3\n/Line4\n/Line5\n/Needle here\nendobj\nfooter\n";
    let out = remove_watermark_objects_bytes(input, b"Needle").unwrap();
    let s = String::from_utf8_lossy(&out);
    assert!(s.contains("header"));
    assert!(s.contains("footer"));
    assert!(!s.contains("Needle"));
    assert!(!s.contains("1 0 obj"));
  }

  #[test]
  fn test_keep_non_matching_object() {
    let input = b"1 0 obj\n<< /A 1 >>\nendobj\n";
    let out = remove_watermark_objects_bytes(input, b"Needle").unwrap();
    assert_eq!(out, input.to_vec());
  }
}
