"""Unit tests for detexted chunked parallel Google Drive OCR in ``doc_curation.pdf.drive_ocr``."""

import sys
import types
from pathlib import Path

import pytest

from doc_curation.pdf import drive_ocr


class _FakePixmap:
  def __init__(self, page_num: int):
    self.page_num = page_num

  def tobytes(self, fmt: str = "jpeg", jpg_quality: int = 85) -> bytes:
    return f"JPEG:{self.page_num}:{fmt}:{jpg_quality}".encode("ascii")


class _FakePage:
  def __init__(self, page_num: int):
    self.page_num = page_num

  def get_pixmap(self, dpi: int = 200):
    return _FakePixmap(self.page_num)


class _FakeDoc:
  def __init__(self, pages=None):
    self.pages = list(pages or [])
    self.closed = False

  def __len__(self):
    return len(self.pages)

  def __getitem__(self, idx: int):
    return self.pages[idx]

  def convert_to_pdf(self) -> bytes:
    return b"%PDF-FAKE-IMG"

  def insert_pdf(self, other):
    self.pages.extend(other.pages)

  def save(self, out_path: str):
    payload = b"\n".join(getattr(p, "data", b"PAGE") for p in self.pages)
    Path(out_path).write_bytes(b"%PDF-CHUNK\n" + payload)

  def close(self):
    self.closed = True


def _install_fake_pymupdf_and_drive(monkeypatch, total_pages: int, ocr_handler):
  def _open(*args):
    if not args:
      return _FakeDoc()
    if len(args) == 1:
      return _FakeDoc([_FakePage(i + 1) for i in range(total_pages)])
    kind, data = args
    doc = _FakeDoc()
    doc.pages = [types.SimpleNamespace(data=data if isinstance(data, bytes) else b"PAGE")]
    return doc

  fake_pymupdf = types.SimpleNamespace(open=_open)
  monkeypatch.setitem(sys.modules, "pymupdf", fake_pymupdf)

  class _FakeDriveClient:
    def ocr_file(self, local_file_path: str):
      text = ocr_handler(local_file_path)
      Path(local_file_path + ".txt").write_text(text, encoding="utf-8")

  fake_drive_mod = types.SimpleNamespace(get_cached_client=lambda google_key: _FakeDriveClient())
  fake_google_pkg = types.SimpleNamespace(drive=fake_drive_mod)
  fake_curation = types.SimpleNamespace(google=fake_google_pkg)
  monkeypatch.setitem(sys.modules, "curation_utils.google", fake_google_pkg)
  monkeypatch.setitem(sys.modules, "curation_utils.google.drive", fake_drive_mod)
  return fake_curation


def test_ocr_pdf_detexted_parallel_chunk_planning_and_concat(tmp_path, monkeypatch):
  pdf_path = tmp_path / "book.pdf"
  pdf_path.write_bytes(b"%PDF-1.4\n")
  cache_dir = tmp_path / "cache"

  seen_chunks = []

  def _ocr(local_pdf_path: str) -> str:
    stem = Path(local_pdf_path).stem
    seen_chunks.append(stem)
    return f"**Chunk** \\| {stem}\n\n[image1]: <data:image/png;base64,AAA>\n"

  _install_fake_pymupdf_and_drive(monkeypatch, total_pages=5, ocr_handler=_ocr)

  res = drive_ocr.ocr_pdf_detexted_parallel(
    pdf_path,
    cache_dir,
    google_key="fake-key.json",
    chunk_pages=2,
    max_workers=1,
    clean_markdown=True,
    skip_existing=True,
  )

  assert seen_chunks == ["seg_0001_0002", "seg_0003_0004", "seg_0005_0005"]
  assert res["total_pages"] == 5
  assert [c["status"] for c in res["chunks"]] == ["ok", "ok", "ok"]

  out_txt = Path(res["output_path"])
  assert out_txt == cache_dir / "book.txt"
  content = out_txt.read_text(encoding="utf-8")
  assert "<!-- SEG 0001-0002 -->" in content
  assert "<!-- SEG 0003-0004 -->" in content
  assert "<!-- SEG 0005-0005 -->" in content
  # clean_drive_ocr_markdown stripped **, \-, data:image
  assert "**" not in content
  assert "data:image" not in content
  assert "Chunk | seg_0001_0002" in content
  # Temporary chunk PDFs are cleaned up
  assert not (cache_dir / "book" / "seg_0001_0002.pdf").exists()


def test_ocr_pdf_detexted_parallel_cache_reuse_and_parallel_executor(tmp_path, monkeypatch):
  pdf_path = tmp_path / "vol1.pdf"
  pdf_path.write_bytes(b"%PDF-1.4\n")
  cache_dir = tmp_path / "cache"
  chunk_dir = cache_dir / "vol1"
  chunk_dir.mkdir(parents=True)
  (chunk_dir / "seg_0001_0002.txt").write_text("Cached first chunk", encoding="utf-8")

  called = []

  def _ocr(local_pdf_path: str) -> str:
    stem = Path(local_pdf_path).stem
    called.append(stem)
    return f"Fresh {stem}"

  _install_fake_pymupdf_and_drive(monkeypatch, total_pages=4, ocr_handler=_ocr)

  # Stub ProcessPoolExecutor so max_workers > 1 exercises the pool branch in-process with mocks
  class _SyncFuture:
    def __init__(self, val):
      self._val = val

    def result(self):
      return self._val

  class _SyncExecutor:
    def __init__(self, max_workers=4):
      self.max_workers = max_workers

    def __enter__(self):
      return self

    def __exit__(self, exc_type, exc, tb):
      return False

    def submit(self, fn, *args, **kwargs):
      return _SyncFuture(fn(*args, **kwargs))

  monkeypatch.setattr(drive_ocr, "ProcessPoolExecutor", _SyncExecutor)
  monkeypatch.setattr(drive_ocr, "as_completed", lambda futs: futs)

  res = drive_ocr.ocr_pdf_detexted_parallel(
    pdf_path,
    cache_dir,
    google_key="fake-key.json",
    chunk_pages=2,
    max_workers=2,
    skip_existing=True,
  )
  assert called == ["seg_0003_0004"]
  assert [c["status"] for c in res["chunks"]] == ["cached", "ok"]
  final_txt = Path(res["output_path"]).read_text(encoding="utf-8")
  assert "Cached first chunk" in final_txt
  assert "Fresh seg_0003_0004" in final_txt

  # skip_existing=False forces re-OCR of cached chunk
  called.clear()
  res2 = drive_ocr.ocr_pdf_detexted_parallel(
    pdf_path,
    cache_dir,
    google_key="fake-key.json",
    chunk_pages=2,
    max_workers=1,
    skip_existing=False,
  )
  assert called == ["seg_0001_0002", "seg_0003_0004"]
  assert [c["status"] for c in res2["chunks"]] == ["ok", "ok"]


def test_ocr_detexted_chunk_retries_and_failure_preserves_cache(tmp_path, monkeypatch):
  pdf_path = tmp_path / "retry.pdf"
  pdf_path.write_bytes(b"%PDF-1.4\n")
  cache_dir = tmp_path / "cache"
  attempts = {"count": 0}

  def _flaky_ocr(local_pdf_path: str) -> str:
    attempts["count"] += 1
    if attempts["count"] < 2:
      raise RuntimeError("transient 500")
    return "Recovered OCR text"

  _install_fake_pymupdf_and_drive(monkeypatch, total_pages=2, ocr_handler=_flaky_ocr)

  st = drive_ocr._ocr_detexted_chunk(
    str(pdf_path),
    1,
    2,
    str(cache_dir / "retry"),
    "fake-key.json",
    max_retries=3,
    retry_delay=0.0,
  )
  assert st[2] == "ok"
  assert attempts["count"] == 2
  assert (cache_dir / "retry" / "seg_0001_0002.txt").read_text(encoding="utf-8") == "Recovered OCR text"

  with pytest.raises(ValueError):
    drive_ocr.ocr_pdf_detexted_parallel(pdf_path, cache_dir, chunk_pages=0)
