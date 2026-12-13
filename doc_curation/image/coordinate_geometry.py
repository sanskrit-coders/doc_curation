"""Pure 2D geometry helpers.

Core logic is implemented in the Rust extension (`doc_curation._core`); this
module is a thin Python shell preserving the public API.
"""
from doc_curation._core import (  # noqa: F401
  image_coordinate_geometry_equispaced_points_on_circumference as _equispaced_points_on_circumference,
  image_coordinate_geometry_point_further_than as _point_further_than,
)


def equispaced_points_on_circumference(num_points, radius=1, start_angle=0, center=(0, 0)):
  return _equispaced_points_on_circumference(int(num_points), float(radius), float(start_angle), (float(center[0]), float(center[1])))


def point_further_than(p1, p2, t):
  return _point_further_than((float(p1[0]), float(p1[1])), (float(p2[0]), float(p2[1])), float(t))
