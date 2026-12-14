"""Tests for ``doc_curation.pdf.ocr.chitrapathak_ocr`` staging, loading, export, and interactive run."""
import json
from pathlib import Path

import pytest

from doc_curation.pdf.ocr import chitrapathak_ocr
from doc_curation.pdf.ocr.remote_jobs.infer_chitrapathak_ocr import (
  DEFAULT_RESULTS_NAME,
  clean_ocr_text,
  find_manifest,
  has_repeat_loop,
)


def test_clean_and_repeat_loop_helpers():
  assert clean_ocr_text("hello\x00world\r\n\r\n\r\nnext") == "helloworld\n\nnext"
  assert not has_repeat_loop("निष्कारणो धर्मः षडङ्गो वेदोऽध्येयो ज्ञेयश्चेति ।")
  assert has_repeat_loop("అల్లెంగిల్ " * 10)
  unwrapped = chitrapathak_ocr.unwrap_chitrapathak_page(
    "The sutra-like sen-\ntence is non-\neternal.\nसंज्ञा-\nसंप्रत्ययार्थः\nI\nअथ शब्दानुशासनम्"
  )
  assert "sentence is non-eternal." in unwrapped
  assert "संज्ञासंप्रत्ययार्थः" in unwrapped
  assert "\n\nI\n\nअथ शब्दानुशासनम्" in unwrapped


def test_stage_and_push_kernel_dry_run(tmp_path):
  PIL = pytest.importorskip("PIL.Image")
  img_p = tmp_path / "sample.png"
  PIL.new("RGB", (600, 800), color="white").save(img_p)

  st = chitrapathak_ocr.stage_chitrapathak_ocr_dataset(
    [img_p],
    tmp_path / "stage",
    dataset_id="vishvasvasuki/test-chitra",
    max_pixels=200_000,
    push=False,
  )
  mf = find_manifest(st)
  data = json.loads(mf.read_text(encoding="utf-8"))
  assert data["model_id"] == chitrapathak_ocr.DEFAULT_CHITRAPATHAK_MODEL
  assert len(data["items"]) == 1
  staged_img = st / data["items"][0]["image_rel"]
  assert staged_img.is_file()
  with PIL.open(staged_img) as resized:
    assert resized.width * resized.height <= 220_000

  kdir = chitrapathak_ocr.push_chitrapathak_kernel(
    tmp_path / "kernel",
    dataset_id="vishvasvasuki/test-chitra",
    kernel_id="vishvasvasuki/test-chitra-infer",
    push=False,
  )
  meta = json.loads((kdir / "kernel-metadata.json").read_text(encoding="utf-8"))
  assert meta["id"] == "vishvasvasuki/test-chitra-infer"
  assert meta["dataset_sources"] == ["vishvasvasuki/test-chitra"]
  assert (kdir / "infer_chitrapathak_ocr.py").is_file()


def test_load_export_and_interactive_wrapper(tmp_path, monkeypatch):
  jsonl = tmp_path / DEFAULT_RESULTS_NAME
  rows = [
    {"page_id": "d_p001", "page": 1, "status": "ok", "text": "అథచాస్యాదర్శాన్\x00"},
    {"page_id": "d_p002", "page": 2, "status": "ok", "text": "repeated_chunk_xyz " * 6},
    {"page_id": "d_p003", "page": 3, "status": "error", "error": "oom"},
  ]
  jsonl.write_text("\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n", encoding="utf-8")

  loaded = chitrapathak_ocr.load_chitrapathak_ocr_results(jsonl)
  assert loaded[0]["clean_text"] == "అథచాస్యాదర్శాన్"
  assert loaded[0]["repeat_loop"] is False
  assert loaded[1]["repeat_loop"] is True

  md = chitrapathak_ocr.export_results_to_markdown(jsonl, tmp_path / "out.md", title="Test")
  txt = md.read_text(encoding="utf-8")
  assert 'title = "Test"' in txt
  assert "[[P001]]" in txt and "అథచాస్యాదర్శాన్" in txt
  assert "<!-- REPEAT_LOOP -->" in txt
  assert "[[P003]]" not in txt

  seen = {}
  import doc_curation.remote_jobs as rj

  def _fake_run(slug, script_path, **kw):
    seen["slug"] = slug
    seen["script"] = Path(script_path).name
    seen["output_files"] = kw["output_files"]
    return {"completed": True, "session_id": 7, "downloaded": {}}

  monkeypatch.setattr(rj, "run_on_kaggle_interactive", _fake_run)
  rc = chitrapathak_ocr.main(["run-interactive", "--out-dir", str(tmp_path / "iout"), "--kernel-id", "vishvasvasuki/c"])
  assert rc == 0
  assert seen == {
    "slug": "vishvasvasuki/c",
    "script": "infer_chitrapathak_ocr.py",
    "output_files": (DEFAULT_RESULTS_NAME,),
  }
