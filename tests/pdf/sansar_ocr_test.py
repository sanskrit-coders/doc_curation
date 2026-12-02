"""Tests for remote (Kaggle/Colab) Sansar OCR 2B staging, kernel/notebook preparation, and results."""
import json
import zipfile

import pytest

from doc_curation.pdf.ocr.sansar_ocr import (
  COLAB_NOTEBOOK_NAME,
  DEFAULT_MAX_PIXELS,
  build_colab_notebook,
  detect_repeat_loop,
  load_colab_results_zip,
  load_sansar_ocr_results,
  prepare_colab_batch,
  push_sansar_kernel,
  stage_sansar_ocr_dataset,
  zip_staged_dataset,
)
from doc_curation.pdf.ocr.remote_jobs import infer_sansar_ocr


def test_detect_repeat_loop_and_load_results(tmp_path):
  clean_text = "\n".join(f"पंक्तिः {i} धर्मस्य तत्त्वं निगूढम्।" for i in range(6))
  assert detect_repeat_loop(clean_text) is False

  loop_text = "आदिः वाक्यम्।\n" + ("तदेतत् सततं पठ्यमानं वाक्यम्।\n" * 4)
  assert detect_repeat_loop(loop_text) is True

  jsonl = tmp_path / "sansar_ocr_results.jsonl"
  jsonl.write_text(
    "\n".join([
      json.dumps({"page_id": "p1", "status": "ok", "text": clean_text}, ensure_ascii=False),
      json.dumps({"page_id": "p2", "status": "ok", "text": loop_text}, ensure_ascii=False),
    ]),
    encoding="utf-8",
  )
  rows = load_sansar_ocr_results(jsonl)
  assert [r["has_repeat_loop"] for r in rows] == [False, True]


def test_push_sansar_kernel_dry_run(tmp_path):
  kdir = push_sansar_kernel(
    tmp_path / "k",
    dataset_id="vishvasvasuki/custom-sansar-batch",
    kernel_id="vishvasvasuki/custom-sansar-infer",
    machine_shape="NvidiaTeslaP100",
    push=False,
  )
  assert (kdir / "infer_sansar_ocr.py").is_file()
  meta = json.loads((kdir / "kernel-metadata.json").read_text(encoding="utf-8"))
  assert meta["id"] == "vishvasvasuki/custom-sansar-infer"
  assert meta["dataset_sources"] == ["vishvasvasuki/custom-sansar-batch"]
  assert meta["machine_shape"] == "NvidiaTeslaP100"
  assert meta["enable_gpu"] is True
  assert meta["enable_internet"] is True


def test_stage_sansar_ocr_dataset_images_and_two_column(tmp_path):
  pil_img = pytest.importorskip("PIL.Image")
  pytest.importorskip("numpy")

  src_img = tmp_path / "spread.png"
  # 2600x1600 > 1.8 MP with dark central vertical gutter at x=1300
  im = pil_img.new("RGB", (2600, 1600), (255, 255, 255))
  px = im.load()
  for y in range(100, 1500):
    for x in range(200, 1100):
      if y % 60 < 20:
        px[x, y] = (20, 20, 20)
    for x in range(1500, 2400):
      if y % 60 < 20:
        px[x, y] = (20, 20, 20)
  im.save(src_img)

  st_full = stage_sansar_ocr_dataset(
    [src_img],
    tmp_path / "stage_full",
    dataset_id="vishvasvasuki/test-ds",
    split_two_column=False,
    push=False,
  )
  manifest = json.loads((st_full / "manifest.json").read_text(encoding="utf-8"))
  assert len(manifest["items"]) == 1
  out_im = pil_img.open(st_full / manifest["items"][0]["image_rel"])
  assert out_im.width * out_im.height <= DEFAULT_MAX_PIXELS
  assert out_im.width % 32 == 0 and out_im.height % 32 == 0

  st_split = stage_sansar_ocr_dataset(
    [{"doc_id": "sample", "source_path": src_img}],
    tmp_path / "stage_split",
    dataset_id="vishvasvasuki/test-ds",
    split_two_column=True,
    push=False,
  )
  manifest_split = json.loads((st_split / "manifest.json").read_text(encoding="utf-8"))
  assert [it["side"] for it in manifest_split["items"]] == ["left", "right"]


def _fake_stage(tmp_path, pages=("doc_p0001", "doc_p0002")):
  st = tmp_path / "stage"
  (st / "pages").mkdir(parents=True)
  items = []
  for pid in pages:
    (st / "pages" / f"{pid}.jpg").write_bytes(b"\xff\xd8\xff\xd9")
    items.append({"page_id": pid, "doc_id": "doc", "page": int(pid[-4:]), "side": "full", "image_rel": f"pages/{pid}.jpg"})
  (st / "manifest.json").write_text(
    json.dumps({"model_id": "MuseMesh/sansar-ocr-2b", "revision": "v0.1.0", "items": items}),
    encoding="utf-8",
  )
  (st / "dataset-metadata.json").write_text(json.dumps({"id": "vishvasvasuki/test-ds"}), encoding="utf-8")
  return st, items


def test_zip_staged_dataset_includes_runner_and_pages(tmp_path):
  st, _ = _fake_stage(tmp_path)
  zp = zip_staged_dataset(st)
  assert zp.is_file()
  names = set(zipfile.ZipFile(zp).namelist())
  assert {"manifest.json", "dataset-metadata.json", "pages/doc_p0001.jpg", "infer_sansar_ocr.py"} <= names

  # A second call must not swallow an existing notebook/zip into the archive.
  (st / COLAB_NOTEBOOK_NAME).write_text("{}", encoding="utf-8")
  names = set(zipfile.ZipFile(zip_staged_dataset(st)).namelist())
  assert not any(n.endswith(".ipynb") or n.endswith(".zip") for n in names)


def test_build_colab_notebook_is_valid_ipynb(tmp_path):
  nb_path = build_colab_notebook(
    tmp_path / COLAB_NOTEBOOK_NAME, batch_name="my book", zip_name="batch.zip", n_pages=2
  )
  nb = json.loads(nb_path.read_text(encoding="utf-8"))
  assert nb["nbformat"] == 4
  assert nb["metadata"]["accelerator"] == "GPU"
  assert nb["cells"][0]["cell_type"] == "markdown"
  markdown = "".join(nb["cells"][0]["source"])
  assert "my book" in markdown and "batch.zip" in markdown and "2" in markdown

  code = "".join("".join(c["source"]) for c in nb["cells"] if c["cell_type"] == "code")
  assert "nvidia-smi" in code and "cuda.is_available" in code
  assert "drive.mount" in code
  assert "--resume" in code
  assert "files.download" in code
  # Colab forms only render for a leading #@title.
  for cell in nb["cells"][1:]:
    assert cell["source"][0].startswith("#@title")


def test_prepare_colab_batch_artifacts(tmp_path):
  st, _ = _fake_stage(tmp_path)
  batch = prepare_colab_batch(st, batch_name="my-book")
  assert batch.staging_dir == st
  assert batch.zip_path.is_file() and batch.zip_path.name == "sansar_ocr_batch.zip"
  assert batch.notebook_path.is_file()
  assert batch.drive_file_ids == ()
  nb_text = batch.notebook_path.read_text(encoding="utf-8")
  assert "my-book" in nb_text and batch.zip_path.name in nb_text

  with pytest.raises(FileNotFoundError):
    prepare_colab_batch(tmp_path / "nope")


def test_load_colab_results_zip_roundtrip(tmp_path):
  work = tmp_path / "out"
  (work / "pages").mkdir(parents=True)
  (work / "pages" / "p1.txt").write_text("पाठः\n", encoding="utf-8")
  loop = "तदेतत् सततं पठ्यमानं वाक्यम्।\n" * 4
  (work / "sansar_ocr_results.jsonl").write_text(
    "\n".join([
      json.dumps({"page_id": "p1", "status": "ok", "text": "पाठः"}, ensure_ascii=False),
      json.dumps({"page_id": "p2", "status": "error", "text": loop}, ensure_ascii=False),
    ]),
    encoding="utf-8",
  )
  zp = infer_sansar_ocr.zip_outputs(work)
  rows = load_colab_results_zip(zp, dest_dir=tmp_path / "unpacked")
  assert [r["page_id"] for r in rows] == ["p1", "p2"]
  assert [r["has_repeat_loop"] for r in rows] == [False, True]


def test_infer_sansar_ocr_locate_manifest_and_output_dir(tmp_path, monkeypatch):
  st, _ = _fake_stage(tmp_path)
  assert infer_sansar_ocr.locate_manifest(str(st)) == st / "manifest.json"
  with pytest.raises(FileNotFoundError):
    infer_sansar_ocr.locate_manifest(str(tmp_path / "missing"))

  monkeypatch.delenv("SANSAR_OUTPUT_DIR", raising=False)
  assert infer_sansar_ocr.resolve_output_dir(str(tmp_path / "out")) == tmp_path / "out"
  monkeypatch.setenv("SANSAR_OUTPUT_DIR", str(tmp_path / "envout"))
  assert infer_sansar_ocr.resolve_output_dir() == tmp_path / "envout"


def test_infer_sansar_ocr_resume_skips_done_pages(tmp_path):
  jsonl = tmp_path / "sansar_ocr_results.jsonl"
  jsonl.write_text(
    "\n".join([
      json.dumps({"page_id": "p1", "status": "ok"}),
      json.dumps({"page_id": "p2", "status": "error"}),
      '{"page_id": "p3", "status": "o',  # truncated by a killed session
    ]),
    encoding="utf-8",
  )
  assert infer_sansar_ocr.load_done_page_ids(jsonl) == {"p1"}


def test_prepare_colab_batch_drive_upload_mocked(tmp_path, monkeypatch):
  import sys
  import types

  import curation_utils.google as google_pkg

  st, _ = _fake_stage(tmp_path)
  uploads = []

  class _FakeClient:
    def upload(self, local_file_path, mime):
      uploads.append((local_file_path, mime))
      return {"id": f"id_{len(uploads)}"}

  fake_drive = types.SimpleNamespace(get_cached_client=lambda google_key: _FakeClient())
  monkeypatch.setitem(sys.modules, "curation_utils.google.drive", fake_drive)
  monkeypatch.setattr(google_pkg, "drive", fake_drive, raising=False)
  batch = prepare_colab_batch(st, batch_name="b", drive_upload=True, drive_key="/tmp/fake_key.json")
  assert batch.drive_file_ids == ("id_1", "id_2")
  assert [u[1] for u in uploads] == ["application/zip", "application/json"]
