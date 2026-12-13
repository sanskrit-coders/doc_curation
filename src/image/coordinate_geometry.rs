//! Port of `doc_curation.image.coordinate_geometry`.
//! Pure 2D geometry helpers.

use std::f64::consts::PI;

/// Return `num_points` equispaced points on a circumference.
pub fn equispaced_points_on_circumference(
  num_points: usize,
  radius: f64,
  start_angle: f64,
  center: (f64, f64),
) -> Vec<(f64, f64)> {
  if num_points == 0 {
    return vec![];
  }
  let angle_diff = 2.0 * PI / (num_points as f64);
  let mut points = Vec::with_capacity(num_points);
  for i in 0..num_points {
    let angle = start_angle + (i as f64) * angle_diff;
    let x = center.0 + radius * angle.cos();
    let y = center.1 + radius * angle.sin();
    points.push((x, y));
  }
  points
}

/// Point farther from `p1` than `p2` by factor `t` (linear extrapolation).
pub fn point_further_than(p1: (f64, f64), p2: (f64, f64), t: f64) -> (f64, f64) {
  let x = p1.0 + t * (p2.0 - p1.0);
  let y = p1.1 + t * (p2.1 - p1.1);
  (x, y)
}

fn dist(p1: (f64, f64), p2: (f64, f64)) -> f64 {
  ((p2.0 - p1.0).powi(2) + (p2.1 - p1.1).powi(2)).sqrt()
}

/// Used by svg_helper petal generation.
pub fn petal_distance_factor(p1: (f64, f64), p2: (f64, f64), center: (f64, f64), end_thickness_factor: f64) -> f64 {
  let d_p2 = dist(p2, center);
  let d_p1 = dist(p1, center);
  let base = dist(p1, center);
  if base == 0.0 {
    return 1.0;
  }
  (d_p2 - d_p1).abs() / base * end_thickness_factor + 1.0
}

#[cfg(test)]
mod tests {
  use super::*;

  fn approx(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

  #[test]
  fn test_equispaced_points() {
    let pts = equispaced_points_on_circumference(4, 1.0, 0.0, (0.0, 0.0));
    assert_eq!(pts.len(), 4);
    assert!(approx(pts[0].0, 1.0) && approx(pts[0].1, 0.0));
    assert!(approx(pts[1].0, 0.0) && approx(pts[1].1, 1.0));
    assert!(approx(pts[2].0, -1.0) && approx(pts[2].1, 0.0));
    assert!(approx(pts[3].0, 0.0) && approx(pts[3].1, -1.0));
  }

  #[test]
  fn test_point_further_than() {
    let p = point_further_than((0.0, 0.0), (1.0, 2.0), 3.0);
    assert!(approx(p.0, 3.0) && approx(p.1, 6.0));
  }
}
