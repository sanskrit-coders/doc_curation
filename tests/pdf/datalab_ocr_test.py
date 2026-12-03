"""Tests for Datalab (surya-ocr-2 / chandra-ocr-2) Kaggle staging, HTML parsing, and export."""
import json

import pytest

from doc_curation.pdf.ocr.datalab_ocr import (
  DEFAULT_MAX_PIXELS,
  export_results_to_markdown,
  load_datalab_ocr_results,
  push_datalab_kernel,
  resolve_model_id,
  stage_datalab_ocr_dataset,
)
from doc_curation.pdf.ocr.remote_jobs.infer_datalab_ocr import (
  blocks_to_text,
  parse_datalab_html,
)


def test_resolve_model_id():
  assert resolve_model_id("surya") == "datalab-to/surya-ocr-2"
  assert resolve_model_id("chandra") == "datalab-to/chandra-ocr-2"
  assert resolve_model_id("custom/repo") == "custom/repo"


def test_parse_datalab_html_dedups_wrap_around_and_filters_headers():
  pytest.importorskip("bs4")
  raw = (
    '<div data-bbox="200 40 700 80" data-label="Page-Header"><p>PASPASĀHNIKA</p></div>'
    '<div data-bbox="100 120 880 300" data-label="Text"><p>First paragraph of Mahābhāṣya commentary.</p></div>'
    '<div data-bbox="100 350 880 600" data-label="Text"><p>अथ शब्दानुशासनम् । अथेत्ययं शब्दोऽधिकारार्थः ।</p></div>'
    '<div data-bbox="100 720 880 860" data-label="Footnote"><p>1. Cf. Kaiyaṭa Pradīpa.</p></div>'
    '<div data-bbox="450 900 520 940" data-label="Page-Footer"><p>9</p></div>'
    # Simulated wrap-around loop back to top of page (y0=120 after y0=900)
    '<div data-bbox="100 120 880 300" data-label="Text"><p>First paragraph of Mahābhāṣya commentary.</p></div>'
  )
  blocks, wrapped = parse_datalab_html(raw)
  assert wrapped is True
  assert len(blocks) == 5
  full_txt = blocks_to_text(blocks, skip_headers_footers=False)
  assert "PASPASĀHNIKA" in full_txt
  assert full_txt.count("First paragraph") == 1
  clean_txt = blocks_to_text(blocks, skip_headers_footers=True)
  assert "PASPASĀHNIKA" not in clean_txt
  assert "Cf. Kaiyaṭa Pradīpa" in clean_txt
  assert "\n9" not in clean_txt


def test_push_datalab_kernel_dry_run(tmp_path):
  kdir = push_datalab_kernel(
    tmp_path / "k",
    dataset_id="vishvasvasuki/test-datalab-batch",
    kernel_id="vishvasvasuki/test-datalab-infer",
    push=False,
  )
  assert (kdir / "infer_datalab_ocr.py").is_file()
  meta = json.loads((kdir / "kernel-metadata.json").read_text(encoding="utf-8"))
  assert meta["id"] == "vishvasvasuki/test-datalab-infer"
  assert meta["dataset_sources"] == ["vishvasvasuki/test-datalab-batch"]
  assert meta["enable_gpu"] is True


def test_stage_and_export_datalab_ocr(tmp_path):
  pil_img = pytest.importorskip("PIL.Image")
  pytest.importorskip("bs4")

  src_img = tmp_path / "sample.png"
  pil_img.new("RGB", (2400, 1800), (255, 255, 255)).save(src_img)

  st = stage_datalab_ocr_dataset(
    [src_img],
    tmp_path / "stage",
    dataset_id="vishvasvasuki/test-datalab",
    model="chandra",
    backend="vllm",
    push=False,
  )
  manifest = json.loads((st / "manifest.json").read_text(encoding="utf-8"))
  assert manifest["model_id"] == "datalab-to/chandra-ocr-2"
  assert manifest["backend"] == "vllm"
  assert "OCR this image to HTML, arranged as layout blocks" in manifest["prompt"]
  out_im = pil_img.open(st / manifest["items"][0]["image_rel"])
  assert out_im.width * out_im.height <= DEFAULT_MAX_PIXELS

  jsonl = tmp_path / "datalab_ocr_results.jsonl"
  jsonl.write_text(
    json.dumps({
      "page_id": "doc_p0001",
      "doc_id": "doc",
      "page": 1,
      "status": "ok",
      "raw_html": (
        '<div data-bbox="200 20 600 50" data-label="Page-Header">व्याकरणमहाभाष्य</div>'
        '<div data-bbox="50 100 900 400" data-label="Text">अथ शब्दानुशासनम् ।</div>'
      ),
    }, ensure_ascii=False) + "\n",
    encoding="utf-8",
  )
  rows = load_datalab_ocr_results(jsonl, skip_headers_footers=True)
  assert rows[0]["clean_text"] == "अथ शब्दानुशासनम् ।"

  md_path = export_results_to_markdown(jsonl, tmp_path / "out.md", title="Test Book")
  md = md_path.read_text(encoding="utf-8")
  assert 'title = "Test Book"' in md
  assert "[[P001]]" in md
  assert "अथ शब्दानुशासनम् ।" in md
  assert "व्याकरणमहाभाष्य" not in md
