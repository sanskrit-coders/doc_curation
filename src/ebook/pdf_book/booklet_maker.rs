//! Port of pure math from `doc_curation.ebook.pdf_book.booklet_maker`.
//! PyPDF/reportlab page manipulation stays in the Python shell.

/// Compute transform matrix `[scale, 0, 0, scale, tx, ty]` to place a source box
/// into a target slot with optional gutter, preserving aspect ratio.
pub fn get_page_transform_values(
  ll_x: f64,
  ll_y: f64,
  ur_x: f64,
  ur_y: f64,
  target_w: f64,
  target_h: f64,
  offset_x: f64,
  is_right_page: bool,
  gutter: f64,
) -> [f64; 6] {
  let w = ur_x - ll_x;
  let h = ur_y - ll_y;
  let slot_w = target_w - gutter;
  let slot_h = target_h;
  let slot_x = if is_right_page { offset_x + gutter } else { offset_x };
  // Guard against degenerate pages.
  let scale = if w == 0.0 || h == 0.0 { 1.0 } else { (slot_w / w).min(slot_h / h) };
  let scaled_w = w * scale;
  let scaled_h = h * scale;
  let tx = slot_x + (slot_w - scaled_w) / 2.0 - (ll_x * scale);
  let ty = (slot_h - scaled_h) / 2.0 - (ll_y * scale);
  [scale, 0.0, 0.0, scale, tx, ty]
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_identity_like() {
    let m = get_page_transform_values(0.0, 0.0, 100.0, 200.0, 100.0, 200.0, 0.0, false, 0.0);
    assert!((m[0] - 1.0).abs() < 1e-9);
    assert!((m[4]).abs() < 1e-9);
    assert!((m[5]).abs() < 1e-9);
  }

  #[test]
  fn test_gutter_right_page() {
    let m = get_page_transform_values(0.0, 0.0, 100.0, 100.0, 100.0, 100.0, 100.0, true, 10.0);
    // slot_w = 90, scale = 0.9, scaled_w=90, slot_x=110, tx = 110 + (0)/2 - 0 = 110
    assert!((m[0] - 0.9).abs() < 1e-9);
    assert!((m[4] - 110.0).abs() < 1e-9);
  }
}
