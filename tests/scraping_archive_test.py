"""Unit tests for doc_curation.scraping.misc_sites.archive (no network/browser)."""

import pytest

from doc_curation.scraping.misc_sites import archive


def test_identifier_from_url():
  assert archive.identifier_from_url(
      "https://archive.org/details/cartoonguidetoch00gonirich/page/12/mode/2up") == \
      "cartoonguidetoch00gonirich"
  assert archive.identifier_from_url("cartoonguidetoch00gonirich") == "cartoonguidetoch00gonirich"
  assert archive.identifier_from_url("https://archive.org/details/foo_bar/") == "foo_bar"


def test_leaf_count():
  assert archive.leaf_count({"metadata": {"imagecount": "264"}}) == 264
  assert archive.leaf_count({"metadata": {}}) is None
  assert archive.leaf_count({}) is None


def test_normalize_expires():
  assert archive._normalize_expires(1_800_000_000) == 1_800_000_000  # unix seconds
  # Chrome microseconds-since-1601 (what a MozillaCookieJar round-trip yields)
  chrome_us = (1_800_000_000 + 11_644_473_600) * 10**6
  assert archive._normalize_expires(chrome_us) == 1_800_000_000
  assert archive._normalize_expires(0) is None
  assert archive._normalize_expires(-1) is None
  assert archive._normalize_expires(None) is None
  assert archive._normalize_expires("junk") is None


def test_cookies_from_netscape_file(tmp_path):
  f = tmp_path / "cookies.txt"
  f.write_text(
      "# Netscape HTTP Cookie File\n"
      ".archive.org\tTRUE\t/\tTRUE\t1800000000\tlogged-in-user\talice\n"
      "#HttpOnly_.archive.org\tTRUE\t/\tFALSE\t0\tia-csrf\ttok\n"
      "malformed line\n",
      encoding="utf-8")
  cookies = archive.cookies_from_netscape_file(str(f))
  assert cookies[0] == {"name": "logged-in-user", "value": "alice",
                        "domain": ".archive.org", "path": "/",
                        "expires": 1_800_000_000, "secure": True}
  assert cookies[1]["name"] == "ia-csrf" and "expires" not in cookies[1]


def test_is_jpeg_file_and_leaf_path(tmp_path):
  p = archive.leaf_path(tmp_path, 7)
  assert p.name == "0007.jpg"
  assert not archive.is_jpeg_file(p)  # missing
  p.write_bytes(b"\xff\xd8rest")
  assert archive.is_jpeg_file(p)
  p.write_bytes(b"not a jpeg")
  assert not archive.is_jpeg_file(p)


def test_make_pdf_requires_images(tmp_path):
  img2pdf = pytest.importorskip("img2pdf")
  with pytest.raises(RuntimeError, match="No page JPEGs"):
    archive.make_pdf(str(tmp_path), str(tmp_path / "x.pdf"))


def test_make_pdf_gap_detection(tmp_path):
  pytest.importorskip("img2pdf")
  from PIL import Image
  for leaf in (0, 2):  # leaf 1 missing
    Image.new("RGB", (8, 8), "white").save(tmp_path / f"{leaf:04d}.jpg")
  with pytest.raises(RuntimeError, match="Missing leaves"):
    archive.make_pdf(str(tmp_path), str(tmp_path / "x.pdf"))
