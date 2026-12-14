"""Detect PDFs whose pages contain two photographed book pages (two-up scans).

Core layout logic (gutter search + ink content scores) lives in Rust
(`doc_curation._core`, `src/pdf/detector.rs`); this module is the Python
shell: pymupdf rendering/sampling plus the public API.
"""
import logging
from dataclasses import dataclass

from doc_curation._core import (
  pdf_detector_detect_double_page_layout as _detect_double_page_layout_rs,
  pdf_detector_find_page_gutter as _find_page_gutter_rs,
  pdf_detector_is_double_page_image as _is_double_page_image_rs,
)

logger = logging.getLogger(__name__)

RENDER_DPI = 150
MAX_RENDER_DIM_PX = 2200
MIN_ASPECT_RATIO = 1.05
MIN_HALF_CONTENT = 0.05
GUTTER_RANGE = (0.45, 0.55)
GUTTER_DARKNESS_RATIO = 0.9
GUTTER_CONTENT_RATIO = 0.6
GUTTER_BAND = 0.02
CONTENT_PIXEL_RATIO = 0.15


def _as_gray(image):
  if image.ndim == 3:
    import cv2

    return cv2.cvtColor(image, cv2.COLOR_BGR2GRAY)
  return image


def _gray_buffer(image):
  """Return (bytes, height, width) for a uint8 grayscale image array."""
  import numpy as np

  gray = _as_gray(image)
  if gray.dtype != np.uint8:
    gray = np.clip(gray, 0, 255).astype(np.uint8)
  gray = np.ascontiguousarray(gray)
  height, width = gray.shape
  return gray.tobytes(), int(height), int(width)


def render_page_gray(page, dpi=RENDER_DPI, max_dim_px=MAX_RENDER_DIM_PX):
  import numpy as np
  import pymupdf

  rect = page.rect
  max_pt = max(rect.width, rect.height)
  scale = dpi / 72.0
  if max_dim_px and max_pt > 0 and max_pt * scale > max_dim_px:
    scale = max_dim_px / max_pt
  pix = page.get_pixmap(matrix=pymupdf.Matrix(scale, scale), colorspace=pymupdf.csGRAY)
  return np.frombuffer(pix.samples, dtype=np.uint8).reshape(pix.height, pix.width)


def find_page_gutter(image):
  """
  Return the horizontal position of the gutter as a fraction of the page width.
  Falls back to the centre when no dark central seam is found.
  """
  data, height, width = _gray_buffer(image)
  return float(_find_page_gutter_rs(data, height, width))


@dataclass(frozen=True)
class PageLayout:
  is_double_page: bool
  rotation: int = 0
  gutter: float = 0.5


def detect_double_page_layout(image, min_half_content=MIN_HALF_CONTENT,
                              min_aspect_ratio=MIN_ASPECT_RATIO):
  """
  Detect whether `image` is a two-page spread, trying upright and sideways
  orientations. The returned rotation is the clockwise rotation needed to make
  the spread upright before splitting.
  """
  data, height, width = _gray_buffer(image)
  is_two_up, rotation, gutter = _detect_double_page_layout_rs(
    data, height, width, float(min_half_content), float(min_aspect_ratio)
  )
  return PageLayout(bool(is_two_up), int(rotation), float(gutter))


def is_double_page_image(image, min_half_content=MIN_HALF_CONTENT,
                         min_aspect_ratio=MIN_ASPECT_RATIO):
  """
  Return True if `image` looks like two book pages photographed side by side.
  """
  data, height, width = _gray_buffer(image)
  return bool(
    _is_double_page_image_rs(
      data, height, width, float(min_half_content), float(min_aspect_ratio)
    )
  )


def _sample_page_indices(total_pages, sample_size):
  if sample_size is None or sample_size >= total_pages:
    return list(range(total_pages))
  import numpy as np

  return sorted(set(np.linspace(0, total_pages - 1, sample_size, dtype=int).tolist()))


def get_double_page_pages(pdf_path, sample_size=None, dpi=RENDER_DPI,
                          min_half_content=MIN_HALF_CONTENT,
                          min_aspect_ratio=MIN_ASPECT_RATIO):
  """
  Return the 1-based numbers of pages that look like two-page spreads.
  """
  import pymupdf

  with pymupdf.open(pdf_path) as doc:
    indices = _sample_page_indices(len(doc), sample_size)
    pages = []
    for index in indices:
      image = render_page_gray(doc[index], dpi=dpi)
      if is_double_page_image(image, min_half_content=min_half_content,
                              min_aspect_ratio=min_aspect_ratio):
        pages.append(index + 1)
  return pages


def is_double_page_pdf(pdf_path, sample_size=20, min_double_fraction=0.5,
                       dpi=RENDER_DPI, min_half_content=MIN_HALF_CONTENT,
                       min_aspect_ratio=MIN_ASPECT_RATIO):
  """
  Return True if a sufficient fraction of sampled pages are two-page spreads.
  """
  import pymupdf

  with pymupdf.open(pdf_path) as doc:
    if len(doc) == 0:
      return False
    indices = _sample_page_indices(len(doc), sample_size)
    double_pages = 0
    for index in indices:
      image = render_page_gray(doc[index], dpi=dpi)
      if is_double_page_image(image, min_half_content=min_half_content,
                              min_aspect_ratio=min_aspect_ratio):
        double_pages += 1

  fraction = double_pages / len(indices)
  logger.info("Double-page fraction for %s: %.2f (%d/%d)",
               pdf_path, fraction, double_pages, len(indices))
  return fraction >= min_double_fraction
