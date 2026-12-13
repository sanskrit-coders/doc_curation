use fancy_regex::Regex as FRegex;
use std::sync::OnceLock;

fn id_file_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"/file/d/([A-Za-z0-9_-]+)").unwrap())
}
fn id_query_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"[?&]id=([A-Za-z0-9_-]+)").unwrap())
}
fn bare_id_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"^[A-Za-z0-9_-]{10,}$").unwrap())
}

/// Return the Drive file id from a share URL or a bare id.
pub fn extract_file_id(share_url_or_id: &str) -> Result<String, String> {
  let text = share_url_or_id.trim();
  for re in [id_file_re(), id_query_re()] {
    if let Ok(Some(caps)) = re.captures(text) {
      if let Some(m) = caps.get(1) { return Ok(m.as_str().to_string()); }
    }
  }
  if bare_id_re().is_match(text).unwrap_or(false) {
    return Ok(text.to_string());
  }
  Err(format!("Could not find a Drive file id in: {:?}", text))
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn test_extract_file_id() {
    assert_eq!(extract_file_id("https://drive.google.com/file/d/ABC123def_-xyz/view?usp=sharing").unwrap(), "ABC123def_-xyz");
    assert_eq!(extract_file_id("https://drive.google.com/open?id=ABC123def_-xyz").unwrap(), "ABC123def_-xyz");
    assert_eq!(extract_file_id("ABC123def_-xyz").unwrap(), "ABC123def_-xyz");
    assert!(extract_file_id("nope").is_err());
  }
}
