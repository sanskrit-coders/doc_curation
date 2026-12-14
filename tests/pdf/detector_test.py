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


def test_split_double_page_pdf_offset_mediabox_and_rotated(tmp_path):
  """Regression: pre-cropped PDFs with non-zero mediabox.y0 or rotation=270
  must not raise `ValueError: CropBox not in MediaBox`."""
  pymupdf = pytest.importorskip("pymupdf")
  pytest.importorskip("numpy")
  Image = pytest.importorskip("PIL.Image")
  from doc_curation.pdf import splitter

  spread = _two_up_image()
  buf = io.BytesIO()
  Image.fromarray(spread).save(buf, format="PNG")

  # Case 1: non-zero mediabox origin + offset cropbox
  pdf_offset = tmp_path / "offset_mb.pdf"
  doc = pymupdf.open()
  for _ in range(2):
    page = doc.new_page(width=1224, height=790.55)
    page.insert_image(pymupdf.Rect(177.1, 0.0, 1224.0, 699.0), stream=buf.getvalue())
    page.set_mediabox(pymupdf.Rect(177.1, 90.87, 1224.0, 790.55))
    mb = page.mediabox
    page.set_cropbox(pymupdf.Rect(mb.x0, 0.0, mb.x1, 699.0))
  doc.save(str(pdf_offset))
  doc.close()
  assert splitter.split_double_page_pdf(str(pdf_offset)) is not None
  with pymupdf.open(str(pdf_offset)) as out:
    assert len(out) == 4

  # Case 2: pre-rotated (rot=270) + offset cropbox
  rot_buf = io.BytesIO()
  Image.fromarray(spread).rotate(-90, expand=True).save(rot_buf, format="PNG")
  pdf_rot = tmp_path / "rot270.pdf"
  doc = pymupdf.open()
  for _ in range(2):
    page = doc.new_page(width=850, height=1200)
    page.insert_image(page.rect, stream=rot_buf.getvalue())
    page.set_rotation(270)
    page.set_cropbox(pymupdf.Rect(33.84, 0.0, 850.0, 1190.0))
  doc.save(str(pdf_rot))
  doc.close()
  assert splitter.split_double_page_pdf(str(pdf_rot)) is not None
  with pymupdf.open(str(pdf_rot)) as out:
    assert len(out) == 4


def test_render_page_gray_caps_giant_page_dimensions(tmp_path):
  """Giant-MediaBox scans (e.g. 15000pt ~ 200in) must cap pixel size."""
  pymupdf = pytest.importorskip("pymupdf")
  doc = pymupdf.open()
  doc.new_page(width=15436, height=14515)
  gray = detector.render_page_gray(doc[0])
  doc.close()
  assert max(gray.shape) <= detector.MAX_RENDER_DIM_PX + 80


def test_inventory_and_batch_split_resumable_and_g4_dedup(tmp_path):
  pymupdf = pytest.importorskip("pymupdf")
  pytest.importorskip("numpy")
  Image = pytest.importorskip("PIL.Image")
  from doc_curation.pdf import splitter

  spread = _two_up_image()
  buf = io.BytesIO()
  Image.fromarray(spread).save(buf, format="PNG")
  single = _single_portrait_image()
  sbuf = io.BytesIO()
  Image.fromarray(single).save(sbuf, format="PNG")

  lib = tmp_path / "lib"
  (lib / "a").mkdir(parents=True)
  (lib / "skip_me").mkdir(parents=True)

  def _write(path, w, h, stream, pages=2):
    d = pymupdf.open()
    for _ in range(pages):
      pg = d.new_page(width=w, height=h)
      pg.insert_image(pg.rect, stream=stream)
    d.save(str(path))
    d.close()

  dbl = lib / "a" / "two_up.pdf"
  sgl = lib / "a" / "portrait.pdf"
  ex = lib / "skip_me" / "excluded_two_up.pdf"
  _write(dbl, 1200, 850, buf.getvalue(), pages=3)
  _write(sgl, 850, 1200, sbuf.getvalue(), pages=2)
  _write(ex, 1200, 850, buf.getvalue(), pages=2)
  orig_dbl_size = dbl.stat().st_size

  inv_jsonl = tmp_path / "inv.jsonl"
  summary = splitter.inventory_double_page_pdfs(
    lib, exclude_dirs=["skip_me"], workers=1, state_jsonl=inv_jsonl
  )
  assert summary["unique_paths"] == 2
  assert summary["doubles_count"] == 1
  assert summary["by_status"] == {"candidate": 1, "portrait_only": 1}

  split_jsonl = tmp_path / "split.jsonl"
  split_paths = splitter.split_all_double_page_pdfs(
    lib,
    inventory_jsonl=inv_jsonl,
    state_jsonl=split_jsonl,
    workers=1,
  )
  assert split_paths == [str(dbl)]
  with pymupdf.open(str(dbl)) as out:
    assert len(out) == 6
  # garbage=4 must deduplicate shared page images rather than doubling file size
  assert dbl.stat().st_size < orig_dbl_size * 1.25
  assert not (lib / "skip_me" / "excluded_two_up-double.pdf").exists()

  # Second call resumes cleanly with 0 work
  split_paths_2 = splitter.split_all_double_page_pdfs(
    lib,
    inventory_jsonl=inv_jsonl,
    state_jsonl=split_jsonl,
    workers=1,
  )
  assert split_paths_2 == []
