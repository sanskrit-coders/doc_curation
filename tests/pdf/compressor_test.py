import io
import json
from pathlib import Path

import pytest

from doc_curation.pdf import compressor


def test_is_monochrome_vs_color():
  Image = pytest.importorskip("PIL.Image")
  pytest.importorskip("numpy")

  # Yellowed/sepia book page (uniform warm tint, black ink) -> monochrome
  sepia = Image.new("RGB", (200, 200), (242, 232, 205))
  for x in range(40, 160):
    sepia.putpixel((x, 100), (30, 28, 25))
  assert compressor.is_monochrome_image(sepia) is True

  # Color illustration -> NOT monochrome
  color = Image.new("RGB", (200, 200), (255, 255, 255))
  for x in range(20, 180):
    for y in range(20, 100):
      color.putpixel((x, y), (220, 30, 30))
  assert compressor.is_monochrome_image(color) is False


def test_downsize_pdf_shrinks_high_dpi_png_and_preserves_text(tmp_path):
  pymupdf = pytest.importorskip("pymupdf")
  Image = pytest.importorskip("PIL.Image")
  pytest.importorskip("numpy")

  # Create a high-res (600 DPI on 4x5 in page = 2400x3000) RGB PNG-embedded PDF with text layer
  img = Image.new("RGB", (2400, 3000), (245, 240, 228))
  for y in range(200, 2800, 3):
    for x in range(200, 2200, 5):
      img.putpixel((x, y), (25, 25, 25))
  png_buf = io.BytesIO()
  img.save(png_buf, format="PNG")

  pdf_path = tmp_path / "bloated.pdf"
  doc = pymupdf.open()
  page = doc.new_page(width=288, height=360)  # 4x5 inches
  page.insert_image(page.rect, stream=png_buf.getvalue())
  page.insert_text((36, 36), "श्रीमद्भगवद्गीता sample text layer")
  doc.save(str(pdf_path))
  doc.close()

  orig_size = pdf_path.stat().st_size
  res = compressor.downsize_pdf(
    pdf_path,
    target_dpi=300,
    jpeg_quality=80,
    min_savings_bytes=10 * 1024,
    min_savings_ratio=0.10,
  )
  assert res["status"] == "downsized"
  assert res["new_bytes"] < orig_size * 0.6
  assert res["recompressed_images"] == 1

  with pymupdf.open(str(pdf_path)) as out_doc:
    assert len(out_doc) == 1
    assert "sample text layer" in out_doc[0].get_text("text")
    info = out_doc[0].get_image_info(xrefs=True)[0]
    assert info["width"] == 1200
    assert info["height"] == 1500
    assert out_doc.xref_stream_raw(info["xref"])[:2] == b"\xff\xd8"
    assert out_doc[0].get_pixmap(dpi=72).width > 0


def test_repair_mislabeled_dct_streams(tmp_path):
  import zlib
  pymupdf = pytest.importorskip("pymupdf")
  Image = pytest.importorskip("PIL.Image")

  img = Image.new("RGB", (120, 160), (200, 190, 180))
  buf = io.BytesIO()
  img.save(buf, format="JPEG", quality=80)
  jpeg_bytes = buf.getvalue()

  pdf_path = tmp_path / "broken_dct.pdf"
  d = pymupdf.open()
  p = d.new_page()
  p.insert_image(p.rect, stream=jpeg_bytes)
  xref = p.get_images(full=True)[0][0]
  # Simulate compress=True bug: zlib-wrap JPEG bytes under /DCTDecode
  d.update_stream(xref, zlib.compress(jpeg_bytes), compress=False)
  d.xref_set_key(xref, "Filter", "/DCTDecode")
  d.save(str(pdf_path))
  d.close()

  assert compressor.repair_mislabeled_dct_streams(pdf_path, dry_run=True) == 1
  assert compressor.repair_mislabeled_dct_streams(pdf_path) == 1
  assert compressor.repair_mislabeled_dct_streams(pdf_path) == 0
  with pymupdf.open(str(pdf_path)) as out_doc:
    xref_out = out_doc[0].get_images(full=True)[0][0]
    assert out_doc.xref_stream_raw(xref_out)[:2] == b"\xff\xd8"
    assert out_doc[0].get_pixmap(dpi=72).width > 0


def test_clean_obsolete_double_pdfs_and_find_dups(tmp_path):
  pymupdf = pytest.importorskip("pymupdf")

  gs_root = tmp_path / "granthasangrahaH"
  topic = gs_root / "kAvyam"
  topic.mkdir(parents=True)

  def _make_pdf(path: Path, pages: int, text: str) -> None:
    d = pymupdf.open()
    for i in range(pages):
      p = d.new_page()
      p.insert_text((72, 72), f"{text} p{i}")
    d.save(str(path))
    d.close()

  # Valid pair: 2-page double -> 4-page single
  dbl = topic / "book-double.pdf"
  sgl = topic / "book.pdf"
  _make_pdf(dbl, 2, "double")
  _make_pdf(sgl, 4, "single")

  # Unsafe pair: orphan double without counterpart
  orphan = topic / "orphan-double.pdf"
  _make_pdf(orphan, 2, "orphan")

  # Catalog map.tsv referencing book-double.pdf
  tsv_path = tmp_path / "map.tsv"
  tsv_path.write_text(
    "source_path\tarchive_urls\tsite_path\tmap_source\tPending\n"
    "vv-pdfs:kAvyam/book-double.pdf\thttps://archive.org/details/x\t\tLLM-test\t\n",
    encoding="utf-8",
  )
  hash_json = tmp_path / "deleted_hashes.json"
  expected_hash = compressor.compute_sha256(dbl)

  res = compressor.clean_obsolete_double_pdfs(
    gs_root, tsv_path=tsv_path, hash_archive_json=hash_json, dry_run=False
  )
  assert res["safe_removed"] == 1
  assert res["skipped"] == 1
  assert res["tsv_migrated"] == 1
  assert not dbl.exists()
  assert sgl.exists()
  assert orphan.exists()
  assert "vv-pdfs:kAvyam/book.pdf" in tsv_path.read_text(encoding="utf-8")
  assert "vv-pdfs:kAvyam/book-double.pdf" not in tsv_path.read_text(encoding="utf-8")
  assert json.loads(hash_json.read_text(encoding="utf-8"))[expected_hash] == str(sgl)

  # Exact duplicate check
  dup_copy = topic / "book_copy.pdf"
  dup_copy.write_bytes(sgl.read_bytes())
  dups = compressor.find_exact_duplicate_pdfs(gs_root, min_size_bytes=1)
  assert len(dups) == 1
  assert set(dups[0]["paths"]) == {str(sgl), str(dup_copy)}


def test_downsize_directory_exclude_dirs(tmp_path):
  pymupdf = pytest.importorskip("pymupdf")

  def _make_pdf(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    d = pymupdf.open()
    d.new_page().insert_text((72, 72), "hello")
    d.save(str(path))
    d.close()

  keep = tmp_path / "kAvyam" / "keep.pdf"
  skip_top = tmp_path / "misc-science" / "skip.pdf"
  skip_nested = tmp_path / "kAvyam" / "misc-science" / "nested.pdf"
  chem = tmp_path / "misc-science" / "chemistry" / "chem.pdf"
  for p in (keep, skip_top, skip_nested, chem):
    _make_pdf(p)

  # Directory-name exclusion applies at any depth
  res = compressor.downsize_directory(
    tmp_path, min_size_mb=0, workers=1, dry_run=True, exclude_dirs=["misc-science"]
  )
  paths = {r["path"] for r in res["results"]}
  assert paths == {str(keep)}
  assert res["excluded_dirs"] == ["misc-science"]

  # Path exclusion (relative to root) skips only that subtree
  res = compressor.downsize_directory(
    tmp_path,
    min_size_mb=0,
    workers=1,
    dry_run=True,
    exclude_dirs=["misc-science/chemistry"],
  )
  paths = {r["path"] for r in res["results"]}
  assert paths == {str(keep), str(skip_top), str(skip_nested)}

  # Absolute-path exclusion skips only that exact subtree
  res = compressor.downsize_directory(
    tmp_path,
    min_size_mb=0,
    workers=1,
    dry_run=True,
    exclude_dirs=[str(tmp_path / "misc-science")],
  )
  paths = {r["path"] for r in res["results"]}
  assert paths == {str(keep), str(skip_nested)}
