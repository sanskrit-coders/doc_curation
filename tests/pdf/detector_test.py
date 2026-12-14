import io

import pytest

from doc_curation.pdf import detector


def _add_text_dashes(img, width, height, x0, x1, seed):
  import numpy as np

  rng = np.random.default_rng(seed)
  for y in range(80, height - 80, 28):
    x = x0 + 60
    while x < x1 - 40:
      length = int(rng.integers(15, 60))
      img[y : y + 7, x : x + length] = 30
      x += length + int(rng.integers(8, 20))


def _two_up_image():
  import numpy as np

  width, height = 1200, 850
  img = np.full((height, width), 235, np.uint8)
  img[:, width // 2 - 6 : width // 2 + 6] = 60
  _add_text_dashes(img, width, height, 0, width // 2, 7)
  _add_text_dashes(img, width, height, width // 2, width, 8)
  return img


def _single_portrait_image():
  import numpy as np

  width, height = 850, 1200
  img = np.full((height, width), 235, np.uint8)
  _add_text_dashes(img, width, height, 0, width, 3)
  return img


def test_detect_two_up_spread():
  pytest.importorskip("numpy")
  spread = _two_up_image()
  layout = detector.detect_double_page_layout(spread)
  assert layout.is_double_page
  assert layout.rotation == 0
  assert abs(layout.gutter - 0.5) < 0.02
  assert detector.is_double_page_image(spread)
  assert abs(detector.find_page_gutter(spread) - 0.5) < 0.02


def test_detect_single_portrait_not_double():
  pytest.importorskip("numpy")
  single = _single_portrait_image()
  assert not detector.detect_double_page_layout(single).is_double_page
  assert not detector.is_double_page_image(single)


def test_blank_landscape_not_double():
  # The Rust port floors the high-pass scale at sub-gray-level energy;
  # the old Python code normalized by any nonzero scale and flagged
  # blank pages as spreads.
  np = pytest.importorskip("numpy")
  blank = np.full((850, 1200), 240, np.uint8)
  assert not detector.is_double_page_image(blank)


def test_detect_bright_gap_spread():
  np = pytest.importorskip("numpy")
  width, height = 1200, 850
  img = np.full((height, width), 235, np.uint8)
  _add_text_dashes(img, width, height, 0, width // 2 - 50, 7)
  _add_text_dashes(img, width, height, width // 2 + 50, width, 8)
  layout = detector.detect_double_page_layout(img)
  assert layout.is_double_page
  assert layout.rotation == 0
  assert abs(layout.gutter - 0.5) < 0.06


def test_landscape_single_page_spanning_middle_not_double():
  np = pytest.importorskip("numpy")
  width, height = 1200, 850
  img = np.full((height, width), 235, np.uint8)
  _add_text_dashes(img, width, height, 0, width, 11)
  assert not detector.is_double_page_image(img)


def test_split_double_page_pdf_end_to_end(tmp_path):
  pymupdf = pytest.importorskip("pymupdf")
  pytest.importorskip("numpy")
  Image = pytest.importorskip("PIL.Image")
  from doc_curation.pdf import splitter

  spread = _two_up_image()
  buf = io.BytesIO()
  Image.fromarray(spread).save(buf, format="PNG")

  pdf_path = tmp_path / "spread_book.pdf"
  doc = pymupdf.open()
  for _ in range(2):
    page = doc.new_page(width=1200, height=850)
    page.insert_image(page.rect, stream=buf.getvalue())
  doc.save(str(pdf_path))
  doc.close()

  out = splitter.split_double_page_pdf(str(pdf_path))
  assert out is not None
  backup = tmp_path / "spread_book-double.pdf"
  assert backup.exists()
  with pymupdf.open(str(pdf_path)) as split_doc:
    assert len(split_doc) == 4
  with pymupdf.open(str(backup)) as backup_doc:
    assert len(backup_doc) == 2
