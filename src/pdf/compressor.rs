/// Pure helpers for PDF compression decisions.
/// (SHA-256 streaming is kept in Python to avoid adding a hash dep; this module is a placeholder for future pure ports.)
pub fn is_likely_monochrome_from_stats(max_channel_diff_std: f64, spread_p95: f64, max_channel_diff_std_limit: f64, max_spread_p95_limit: f64) -> bool {
  max_channel_diff_std <= max_channel_diff_std_limit && spread_p95 <= max_spread_p95_limit
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn test_is_likely_monochrome_from_stats() {
    assert!(is_likely_monochrome_from_stats(1.0, 2.0, 20.0, 90.0));
    assert!(!is_likely_monochrome_from_stats(30.0, 2.0, 20.0, 90.0));
  }
}
