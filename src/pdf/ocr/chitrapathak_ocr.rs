/// Parse a pages spec like "12,15-30" into 1-indexed page numbers.
pub fn parse_pages_arg(spec: Option<&str>) -> Vec<i64> {
  let Some(spec) = spec else { return Vec::new(); };
  let mut out: Vec<i64> = Vec::new();
  for part in spec.split(',') {
    let part = part.trim();
    if part.is_empty() { continue; }
    if let Some((lo_s, hi_s)) = part.split_once('-') {
      let lo_s = lo_s.trim();
      let hi_s = hi_s.trim();
      if let (Ok(lo), Ok(hi)) = (lo_s.parse::<i64>(), hi_s.parse::<i64>()) {
        let mut v = lo;
        while v <= hi { out.push(v); v += 1; }
        continue;
      }
    }
    if let Ok(n) = part.parse::<i64>() { out.push(n); }
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn test_parse_pages_arg() {
    assert_eq!(parse_pages_arg(Some("12,15-17,30")), vec![12,15,16,17,30]);
    assert_eq!(parse_pages_arg(None), Vec::<i64>::new());
  }
}
