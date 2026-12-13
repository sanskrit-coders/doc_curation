"""SVG generation helpers.

Core formatting/geometry logic is implemented in the Rust extension
(`doc_curation._core`); this module keeps the original print-based API.
"""
import math

from doc_curation.image import coordinate_geometry  # noqa: F401 (kept for import compatibility)
from doc_curation._core import (  # noqa: F401
  image_svg_get_quadratic_beizier_petal as get_quadratic_beizier_petal,
  image_svg_mandala_petals as _mandala_petals,
  image_svg_mark_equispaced_points_on_circumference as _mark_equispaced_points_on_circumference,
)


def mark_equispaced_points_on_circumference(num_points, radius=1, start_angle=0, center=(500, 500)):
  for line in _mark_equispaced_points_on_circumference(int(num_points), float(radius), float(start_angle), (float(center[0]), float(center[1]))):
    print(line)


def mandala_petals(inner_radius, outer_radius, num_petals, start_angle=0, center=(500, 500), end_thickness_factor=0.25):
  for line in _mandala_petals(float(inner_radius), float(outer_radius), int(num_petals), float(start_angle), (float(center[0]), float(center[1])), float(end_thickness_factor)):
    print(line)


if __name__ == '__main__':
  pass
  # mark_equispaced_points_on_circumference(num_points=16, start_angle=math.pi/2, radius=121.24)
  # mandala_petals(num_petals=8, start_angle=math.pi/2, inner_radius=121.24, outer_radius=191, end_thickness_factor=0.75)
  mandala_petals(num_petals=8, start_angle=math.pi / 2, inner_radius=226, outer_radius=295, end_thickness_factor=0.5)
  mandala_petals(num_petals=16, start_angle=math.pi / 2, inner_radius=295, outer_radius=365, end_thickness_factor=0.5)
