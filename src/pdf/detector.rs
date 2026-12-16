//! Detect two-page spreads (two photographed book pages per sheet).
//!
//! Port of the layout logic formerly in `doc_curation.pdf.detector`:
//! column-mean gutter search plus high-pass ink content scores per half.
//! PDF rendering and splitting (pymupdf) stay in the Python shell;
//! this module operates on grayscale pixel buffers.

pub const MIN_ASPECT_RATIO: f64 = 1.05;
pub const MIN_HALF_CONTENT: f64 = 0.05;

const GUTTER_RANGE: (f64, f64) = (0.45, 0.55);
const GUTTER_DARKNESS_RATIO: f64 = 0.9;
const GUTTER_CONTENT_RATIO: f64 = 0.6;
const GUTTER_BAND: f64 = 0.02;
const CONTENT_PIXEL_RATIO: f64 = 0.15;
const BLUR_SIGMA: f64 = 3.0;
/// 21 taps, mirroring cv2.GaussianBlur with ksize=(0, 0), sigmaX=3.
const BLUR_RADIUS: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageLayout {
  pub is_double_page: bool,
  pub rotation: i32,
  pub gutter: f64,
}

impl Default for PageLayout {
  fn default() -> Self {
    PageLayout {
      is_double_page: false,
      rotation: 0,
      gutter: 0.5,
    }
  }
}

fn reflect101(idx: i32, n: i32) -> usize {
  if n <= 1 {
    return 0;
  }
  let period = 2 * n - 2;
  let mut i = idx.rem_euclid(period);
  if i >= n {
    i = period - i;
  }
  i as usize
}

fn gaussian_kernel() -> Vec<f32> {
  let sigma2 = 2.0 * BLUR_SIGMA * BLUR_SIGMA;
  let mut kernel: Vec<f32> = (-BLUR_RADIUS..=BLUR_RADIUS)
    .map(|x| ((x as f64) * (x as f64) / -sigma2).exp() as f32)
    .collect();
  let sum: f32 = kernel.iter().sum();
  for v in kernel.iter_mut() {
    *v /= sum;
  }
  kernel
}

/// Separable Gaussian blur (sigma=3), BORDER_REFLECT_101, f32 output.
fn gaussian_blur(pixels: &[u8], height: usize, width: usize) -> Vec<f32> {
  let kernel = gaussian_kernel();
  let r = BLUR_RADIUS;
  let mut tmp = vec![0f32; height * width];
  let mut out = vec![0f32; height * width];
  let (hi, wi) = (height as i32, width as i32);
  for y in 0..height {
    for x in 0..width {
      let mut acc = 0f32;
      for (k_idx, &kw) in kernel.iter().enumerate() {
        let dx = k_idx as i32 - r;
        let sx = reflect101(x as i32 + dx, wi);
        acc += kw * pixels[y * width + sx] as f32;
      }
      tmp[y * width + x] = acc;
    }
  }
  for y in 0..height {
    for x in 0..width {
      let mut acc = 0f32;
      for (k_idx, &kw) in kernel.iter().enumerate() {
        let dy = k_idx as i32 - r;
        let sy = reflect101(y as i32 + dy, hi);
        acc += kw * tmp[sy * width + x];
      }
      out[y * width + x] = acc;
    }
  }
  out
}

fn percentile99(values: &[f32]) -> f32 {
  if values.is_empty() {
    return 0.0;
  }
  let mut sorted: Vec<f32> = values.to_vec();
  sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
  // numpy percentile default: linear interpolation at rank 0.99*(n-1)
  let rank = 0.99 * (sorted.len() - 1) as f64;
  let lo = rank.floor() as usize;
  let hi = rank.ceil() as usize;
  if lo == hi {
    sorted[lo]
  } else {
    let frac = (rank - lo as f64) as f32;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
  }
}

/// High-pass ink mask: |img - blur| normalized by its 99th percentile.
/// Returns None for a flat image (zero high-pass scale).
fn content_ink(pixels: &[u8], height: usize, width: usize) -> Option<Vec<bool>> {
  let blurred = gaussian_blur(pixels, height, width);
  let mut high_pass: Vec<f32> = pixels
    .iter()
    .zip(blurred.iter())
    .map(|(&p, &b)| (p as f32 - b).abs())
    .collect();
  let scale = percentile99(&high_pass);
  // Sub-gray-level high-pass energy is blur rounding noise, not content.
  // (The Python original normalized by any nonzero scale, which flagged
  // blank pages as spreads; the absolute floor avoids that degeneracy.)
  if scale <= 0.5 {
    return None;
  }
  for v in high_pass.iter_mut() {
    *v /= scale;
  }
  Some(
    high_pass
      .iter()
      .map(|&v| v > CONTENT_PIXEL_RATIO as f32)
      .collect(),
  )
}

fn rotate(
  pixels: &[u8],
  height: usize,
  width: usize,
  rotation: i32,
) -> (Vec<u8>, usize, usize) {
  match rotation {
    90 => {
      // clockwise: (r, c) -> (c, height-1-r); new dims: width rows x height cols
      let (nh, nw) = (width, height);
      let mut out = vec![0u8; pixels.len()];
      for r in 0..height {
        for c in 0..width {
          out[c * nw + (height - 1 - r)] = pixels[r * width + c];
        }
      }
      (out, nh, nw)
    }
    270 => {
      // clockwise 270 (= counter-clockwise 90): (r, c) -> (width-1-c, r)
      let (nh, nw) = (width, height);
      let mut out = vec![0u8; pixels.len()];
      for r in 0..height {
        for c in 0..width {
          out[(width - 1 - c) * nw + r] = pixels[r * width + c];
        }
      }
      (out, nh, nw)
    }
    180 => {
      let mut out = vec![0u8; pixels.len()];
      for r in 0..height {
        for c in 0..width {
          out[(height - 1 - r) * width + (width - 1 - c)] = pixels[r * width + c];
        }
      }
      (out, height, width)
    }
    _ => (pixels.to_vec(), height, width),
  }
}

/// Zero-padded moving average (np.convolve(..., 'same') equivalent).
fn smoothed_columns(values: &[f32]) -> Vec<f32> {
  let width = values.len();
  let window = (width / 100).max(3);
  let offset = (window - 1) / 2;
  let mut out = vec![0f32; width];
  for i in 0..width {
    let start = i as i32 - offset as i32;
    let mut acc = 0f32;
    for k in 0..window {
      let idx = start + k as i32;
      if idx >= 0 && (idx as usize) < width {
        acc += values[idx as usize];
      }
    }
    out[i] = acc / window as f32;
  }
  out
}

/// Darkness-based gutter: (position, found). `found` means a column in the
/// central band is significantly darker than the flanking reference columns
/// (a shadowed spine seam).
fn gutter_darkness(pixels: &[u8], height: usize, width: usize) -> (f64, bool) {
  if width == 0 || height == 0 || pixels.len() < height * width {
    return (0.5, false);
  }
  if (width as f64) < height as f64 * MIN_ASPECT_RATIO {
    return (0.5, false);
  }
  let mut columns = vec![0f32; width];
  for y in 0..height {
    let row = &pixels[y * width..(y + 1) * width];
    for (x, &v) in row.iter().enumerate() {
      columns[x] += v as f32;
    }
  }
  let inv_h = 1.0 / height as f32;
  for v in columns.iter_mut() {
    *v *= inv_h;
  }
  let smoothed = smoothed_columns(&columns);

  let low = (width as f64 * GUTTER_RANGE.0) as usize;
  let high = ((width as f64 * GUTTER_RANGE.1) as usize).min(width);
  if low >= high {
    return (0.5, false);
  }
  let mut candidate = low;
  for i in (low + 1)..high {
    if smoothed[i] < smoothed[candidate] {
      candidate = i;
    }
  }

  let mut reference_values: Vec<f32> = Vec::new();
  let r1 = (width as f64 * 0.35) as usize..(width as f64 * 0.44).min(width as f64) as usize;
  let r2 = (width as f64 * 0.56) as usize..(width as f64 * 0.65).min(width as f64) as usize;
  reference_values.extend_from_slice(&smoothed[r1]);
  reference_values.extend_from_slice(&smoothed[r2]);
  let reference = median(&mut reference_values);
  if reference > 0.0 && smoothed[candidate] < reference * GUTTER_DARKNESS_RATIO as f32 {
    (candidate as f64 / width as f64, true)
  } else {
    (0.5, false)
  }
}

/// Horizontal position of the gutter as a fraction of page width.
/// Falls back to the centre when no dark central seam is found.
pub fn find_page_gutter(pixels: &[u8], height: usize, width: usize) -> f64 {
  gutter_darkness(pixels, height, width).0
}

/// Ink-valley gutter: position in the central band minimizing smoothed
/// column ink. Works for shadowed seams and bright inter-page gaps alike.
fn ink_valley_gutter(ink: &[bool], height: usize, width: usize) -> f64 {
  let mut columns = vec![0f32; width];
  for y in 0..height {
    let row = &ink[y * width..(y + 1) * width];
    for (x, &v) in row.iter().enumerate() {
      if v {
        columns[x] += 1.0;
      }
    }
  }
  let inv_h = 1.0 / height as f32;
  for v in columns.iter_mut() {
    *v *= inv_h;
  }
  let smoothed = smoothed_columns(&columns);
  let low = (width as f64 * GUTTER_RANGE.0) as usize;
  let high = ((width as f64 * GUTTER_RANGE.1) as usize).min(width);
  if low >= high {
    return 0.5;
  }
  let mut candidate = low;
  for i in (low + 1)..high {
    if smoothed[i] < smoothed[candidate] {
      candidate = i;
    }
  }
  candidate as f64 / width as f64
}

fn median(values: &mut [f32]) -> f32 {
  if values.is_empty() {
    return 0.0;
  }
  values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
  let mid = values.len() / 2;
  if values.len() % 2 == 1 {
    values[mid]
  } else {
    (values[mid - 1] + values[mid]) / 2.0
  }
}

fn half_content_scores(ink: &[bool], height: usize, width: usize, gutter: f64) -> (f64, f64) {
  let margin = ((width as f64 * 0.02) as usize).max(1);
  let split = (width as f64 * gutter) as usize;
  let left_end = split.saturating_sub(margin).max(1).min(width);
  let right_start = (split + margin).min(width);
  let mut left_sum = 0usize;
  let mut left_n = 0usize;
  let mut right_sum = 0usize;
  let mut right_n = 0usize;
  for y in 0..height {
    let row = &ink[y * width..(y + 1) * width];
    for &v in &row[..left_end] {
      left_n += 1;
      if v {
        left_sum += 1;
      }
    }
    for &v in &row[right_start..] {
      right_n += 1;
      if v {
        right_sum += 1;
      }
    }
  }
  let left = if left_n > 0 {
    left_sum as f64 / left_n as f64
  } else {
    0.0
  };
  let right = if right_n > 0 {
    right_sum as f64 / right_n as f64
  } else {
    0.0
  };
  (left, right)
}

fn gutter_content_score(ink: &[bool], height: usize, width: usize, gutter: f64) -> f64 {
  let margin = ((width as f64 * GUTTER_BAND) as usize).max(1);
  let split = (width as f64 * gutter) as usize;
  let start = split.saturating_sub(margin);
  let end = (split + margin).min(width);
  if start >= end {
    return 0.0;
  }
  let mut sum = 0usize;
  let mut n = 0usize;
  for y in 0..height {
    let row = &ink[y * width..(y + 1) * width];
    for &v in &row[start..end] {
      n += 1;
      if v {
        sum += 1;
      }
    }
  }
  if n == 0 {
    0.0
  } else {
    sum as f64 / n as f64
  }
}

/// Detect whether a grayscale page image is a two-page spread, trying upright
/// and sideways orientations. The returned rotation is the clockwise rotation
/// needed to make the spread upright before splitting.
///
/// Acceptance needs content on both halves plus seam evidence at the split
/// point: either a low-ink valley in the central band (bright gap or shadow
/// seam — preferred gutter), or, upright only, a darkness-detected seam
/// (tight-margin spreads whose text reaches the spine). Sideways spreads
/// additionally need the low-ink valley, or a dark seam with low band ink.
pub fn detect_double_page_layout(
  pixels: &[u8],
  height: usize,
  width: usize,
  min_half_content: f64,
  min_aspect_ratio: f64,
) -> PageLayout {
  if width == 0 || height == 0 || pixels.len() < height * width {
    return PageLayout::default();
  }
  for rotation in [0i32, 90, 270] {
    let (rotated, rh, rw) = rotate(pixels, height, width, rotation);
    if (rw as f64) < rh as f64 * min_aspect_ratio {
      continue;
    }
    let ink = match content_ink(&rotated, rh, rw) {
      Some(ink) => ink,
      None => continue,
    };
    // Preferred: ink-valley gutter with a low-ink centre band.
    let valley = ink_valley_gutter(&ink, rh, rw);
    let (vl, vr) = half_content_scores(&ink, rh, rw, valley);
    if vl.min(vr) >= min_half_content {
      let band = gutter_content_score(&ink, rh, rw, valley);
      if band <= GUTTER_CONTENT_RATIO * vl.min(vr) {
        return PageLayout {
          is_double_page: true,
          rotation,
          gutter: valley,
        };
      }
    }
    // Fallback: darkness-detected seam (upright tight-margin spreads;
    // sideways spreads also need a low-ink band at that seam).
    let (dark_gutter, dark_found) = gutter_darkness(&rotated, rh, rw);
    if dark_found {
      let (dl, dr) = half_content_scores(&ink, rh, rw, dark_gutter);
      if dl.min(dr) >= min_half_content {
        let accept = rotation == 0
          || gutter_content_score(&ink, rh, rw, dark_gutter)
            <= GUTTER_CONTENT_RATIO * dl.min(dr);
        if accept {
          return PageLayout {
            is_double_page: true,
            rotation,
            gutter: dark_gutter,
          };
        }
      }
    }
  }
  PageLayout::default()
}

pub fn is_double_page_image(
  pixels: &[u8],
  height: usize,
  width: usize,
  min_half_content: f64,
  min_aspect_ratio: f64,
) -> bool {
  detect_double_page_layout(pixels, height, width, min_half_content, min_aspect_ratio)
    .is_double_page
}

pub const RENDER_DPI: u32 = 150;
pub const MAX_RENDER_DIM_PX: u32 = 2200;

pub fn sample_page_indices(total_pages: usize, sample_size: Option<usize>) -> Vec<usize> {
  let Some(ss) = sample_size else {
    return (0..total_pages).collect();
  };
  if ss >= total_pages || total_pages == 0 {
    return (0..total_pages).collect();
  }
  if ss <= 1 {
    return vec![0];
  }
  let mut out = Vec::with_capacity(ss);
  for i in 0..ss {
    let idx = ((i as f64) * ((total_pages - 1) as f64) / ((ss - 1) as f64)).floor() as usize;
    if out.last().copied() != Some(idx) {
      out.push(idx);
    }
  }
  out
}

pub fn get_double_page_pages(
  pdf_path: &std::path::Path,
  sample_size: Option<usize>,
  dpi: u32,
  min_half_content: f64,
  min_aspect_ratio: f64,
) -> std::result::Result<Vec<usize>, String> {
  let total = crate::pdf::get_pdf_page_count(pdf_path)?;
  let indices = sample_page_indices(total, sample_size);
  let mut pages = Vec::new();
  for idx in indices {
    let gray = crate::pdf::render_pdf_page_gray(pdf_path, idx + 1, dpi, Some(MAX_RENDER_DIM_PX))?;
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    if is_double_page_image(gray.as_raw(), h, w, min_half_content, min_aspect_ratio) {
      pages.push(idx + 1);
    }
  }
  Ok(pages)
}

pub fn is_double_page_pdf(
  pdf_path: &std::path::Path,
  sample_size: Option<usize>,
  min_double_fraction: f64,
  dpi: u32,
  min_half_content: f64,
  min_aspect_ratio: f64,
) -> std::result::Result<bool, String> {
  let total = crate::pdf::get_pdf_page_count(pdf_path)?;
  if total == 0 {
    return Ok(false);
  }
  let indices = sample_page_indices(total, sample_size);
  let mut double_pages = 0usize;
  for &idx in &indices {
    let gray = crate::pdf::render_pdf_page_gray(pdf_path, idx + 1, dpi, Some(MAX_RENDER_DIM_PX))?;
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    if is_double_page_image(gray.as_raw(), h, w, min_half_content, min_aspect_ratio) {
      double_pages += 1;
    }
  }
  let fraction = double_pages as f64 / indices.len().max(1) as f64;
  Ok(fraction >= min_double_fraction)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn blank(height: usize, width: usize, value: u8) -> Vec<u8> {
    vec![value; height * width]
  }

  fn add_text_dashes(img: &mut [u8], height: usize, width: usize, x0: usize, x1: usize) {
    // Deterministic pseudo-text: short dark bars every 28px row.
    let mut state: u32 = 12345;
    let mut next = move || {
      state = state.wrapping_mul(1103515245).wrapping_add(12345);
      ((state >> 16) & 0x7fff) as usize
    };
    let mut y = 80usize;
    while y + 7 < height.saturating_sub(80) {
      let mut x = x0 + 60;
      while x + 40 < x1 {
        let len = 15 + next() % 45;
        let end = (x + len).min(x1);
        for yy in y..y + 7 {
          for xx in x..end {
            img[yy * width + xx] = 30;
          }
        }
        x += len + 8 + next() % 12;
      }
      y += 28;
    }
  }

  fn two_up_image() -> (Vec<u8>, usize, usize) {
    let (h, w) = (850usize, 1200usize);
    let mut img = blank(h, w, 235);
    for row in img.chunks_mut(w) {
      for v in &mut row[w / 2 - 6..w / 2 + 6] {
        *v = 60;
      }
    }
    add_text_dashes(&mut img, h, w, 0, w / 2);
    add_text_dashes(&mut img, h, w, w / 2, w);
    (img, h, w)
  }

  #[test]
  fn detects_two_up_spread() {
    let (img, h, w) = two_up_image();
    let layout = detect_double_page_layout(&img, h, w, MIN_HALF_CONTENT, MIN_ASPECT_RATIO);
    assert!(layout.is_double_page, "{layout:?}");
    assert_eq!(layout.rotation, 0);
    assert!((layout.gutter - 0.5).abs() < 0.02, "{layout:?}");
  }

  #[test]
  fn rejects_single_portrait_page() {
    let (h, w) = (1200usize, 850usize);
    let mut img = blank(h, w, 235);
    add_text_dashes(&mut img, h, w, 0, w);
    assert!(!is_double_page_image(
      &img,
      h,
      w,
      MIN_HALF_CONTENT,
      MIN_ASPECT_RATIO
    ));
  }

  #[test]
  fn rejects_blank_landscape() {
    let img = blank(850, 1200, 240);
    assert!(!is_double_page_image(
      &img,
      850,
      1200,
      MIN_HALF_CONTENT,
      MIN_ASPECT_RATIO
    ));
  }

  #[test]
  fn gutter_finds_dark_centre_seam() {
    let (img, h, w) = two_up_image();
    let gutter = find_page_gutter(&img, h, w);
    assert!((gutter - 0.5).abs() < 0.02, "{gutter}");
  }

  #[test]
  fn rotation_roundtrip_dimensions() {
    let img = blank(4, 6, 200);
    let (_, h90, w90) = rotate(&img, 4, 6, 90);
    assert_eq!((h90, w90), (6, 4));
    let (_, h270, w270) = rotate(&img, 4, 6, 270);
    assert_eq!((h270, w270), (6, 4));
  }

  #[test]
  fn detects_bright_gap_spread() {
    // Two pages with a wide blank gap at the spine (no dark seam).
    let (h, w) = (850usize, 1200usize);
    let mut img = blank(h, w, 235);
    add_text_dashes(&mut img, h, w, 0, w / 2 - 50);
    add_text_dashes(&mut img, h, w, w / 2 + 50, w);
    let layout = detect_double_page_layout(&img, h, w, MIN_HALF_CONTENT, MIN_ASPECT_RATIO);
    assert!(layout.is_double_page, "{layout:?}");
    assert_eq!(layout.rotation, 0);
    assert!((layout.gutter - 0.5).abs() < 0.06, "{layout:?}");
  }

  #[test]
  fn rejects_landscape_single_page_spanning_middle() {
    // One landscape page with text lines running across the centre.
    let (h, w) = (850usize, 1200usize);
    let mut img = blank(h, w, 235);
    add_text_dashes(&mut img, h, w, 0, w);
    assert!(!is_double_page_image(
      &img,
      h,
      w,
      MIN_HALF_CONTENT,
      MIN_ASPECT_RATIO
    ));
  }
}
