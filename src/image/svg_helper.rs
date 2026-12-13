//! Port of `doc_curation.image.svg_helper`.
//! Pure SVG string generation helpers (no file I/O).

use super::coordinate_geometry;

pub fn mark_equispaced_points_on_circumference(
  num_points: usize,
  radius: f64,
  start_angle: f64,
  center: (f64, f64),
) -> Vec<String> {
  let points = coordinate_geometry::equispaced_points_on_circumference(num_points, radius, start_angle, center);
  points
    .into_iter()
    .map(|point| format!("<circle cx=\"{}\" cy=\"{}\" r=\"3\" fill=\"red\" />", point.0, point.1))
    .collect()
}

pub fn get_quadratic_beizier_petal(
  p1: (f64, f64),
  p2: (f64, f64),
  center: (f64, f64),
  end_thickness_factor: f64,
) -> String {
  let factor = coordinate_geometry::petal_distance_factor(p1, p2, center, end_thickness_factor);
  let p = coordinate_geometry::point_further_than(center, p1, factor);
  format!(
    "<path d=\"M {},{} Q {},{} {},{}\" fill=\"none\" stroke=\"blue\" stroke-width=\"2\" />",
    p1.0, p1.1, p.0, p.1, p2.0, p2.1
  )
}

pub fn mandala_petals(
  inner_radius: f64,
  outer_radius: f64,
  num_petals: usize,
  start_angle: f64,
  center: (f64, f64),
  end_thickness_factor: f64,
) -> Vec<String> {
  let inner_points = coordinate_geometry::equispaced_points_on_circumference(num_petals * 2, inner_radius, start_angle, center);
  let outer_points = coordinate_geometry::equispaced_points_on_circumference(num_petals, outer_radius, start_angle, center);
  let mut out = Vec::new();
  for index in 0..num_petals {
    let p_mid = outer_points[index];
    let p_next = inner_points[index * 2 + 1];
    let prev_idx = if index * 2 == 0 { inner_points.len() - 1 } else { index * 2 - 1 };
    let p_prev = inner_points[prev_idx % inner_points.len()];
    out.push(get_quadratic_beizier_petal(p_prev, p_mid, center, end_thickness_factor));
    out.push(get_quadratic_beizier_petal(p_next, p_mid, center, end_thickness_factor));
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_mark_points_count() {
    let lines = mark_equispaced_points_on_circumference(4, 10.0, 0.0, (0.0, 0.0));
    assert_eq!(lines.len(), 4);
    assert!(lines[0].contains("<circle"));
  }

  #[test]
  fn test_mandala_petals_count() {
    let lines = mandala_petals(10.0, 20.0, 8, 0.0, (0.0, 0.0), 0.5);
    assert_eq!(lines.len(), 16);
  }
}
