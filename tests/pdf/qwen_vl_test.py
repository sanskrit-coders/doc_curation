"""Tests for Kaggle Qwen3-VL scan OCR & verification helpers."""
import json

import pytest

from doc_curation.pdf.ocr.qwen_vl import (
  QwenVlTask,
  load_qwen_vl_results,
  push_qwen_vl_kernel,
  stage_qwen_vl_dataset,
)


def test_push_qwen_vl_kernel_and_load_results(tmp_path):
  kdir = push_qwen_vl_kernel(
    tmp_path / "qk",
    dataset_id="vishvasvasuki/custom-qwen-batch",
    kernel_id="vishvasvasuki/custom-qwen-infer",
    machine_shape="NvidiaTeslaT4",
    push=False,
  )
  assert (kdir / "infer_qwen_vl.py").is_file()
  meta = json.loads((kdir / "kernel-metadata.json").read_text(encoding="utf-8"))
  assert meta["id"] == "vishvasvasuki/custom-qwen-infer"
  assert meta["dataset_sources"] == ["vishvasvasuki/custom-qwen-batch"]
  assert meta["code_file"] == "infer_qwen_vl.py"

  jsonl = tmp_path / "qwen_vl_results.jsonl"
  jsonl.write_text(json.dumps({"task_id": "t1", "status": "ok", "raw_text": "ॐ"}) + "\n", encoding="utf-8")
  assert load_qwen_vl_results(jsonl) == [{"task_id": "t1", "status": "ok", "raw_text": "ॐ"}]


def test_stage_qwen_vl_dataset_with_horizontal_halves(tmp_path):
  pil_img = pytest.importorskip("PIL.Image")

  img_fp = tmp_path / "pothi.png"
  pil_img.new("RGB", (1200, 600), (240, 240, 240)).save(img_fp)

  st = stage_qwen_vl_dataset(
    [QwenVlTask(task_id="bks_p841", source_path=img_fp, prompt="Verify markers.", json_mode=True, include_horizontal_halves=True)],
    tmp_path / "stage",
    push=False,
  )
  manifest = json.loads((st / "manifest.json").read_text(encoding="utf-8"))
  assert len(manifest["tasks"]) == 1
  rels = manifest["tasks"][0]["image_rels"]
  assert len(rels) == 3
  assert rels[0].endswith("_full.jpg") and rels[1].endswith("_top.jpg") and rels[2].endswith("_bot.jpg")
  assert all((st / rel).is_file() for rel in rels)


def test_qwen_vl_colab_packaging(tmp_path):
  import zipfile

  from doc_curation.pdf.ocr.qwen_vl import (
    COLAB_NOTEBOOK_NAME,
    prepare_colab_batch,
    zip_staged_dataset,
  )

  st = tmp_path / "stage"
  (st / "images").mkdir(parents=True)
  (st / "images" / "bks_p1_full.jpg").write_bytes(b"x")
  (st / "manifest.json").write_text(
    json.dumps({"tasks": [{"task_id": "bks_p1", "image_rels": ["images/bks_p1_full.jpg"]}]}),
    encoding="utf-8",
  )
  (st / "dataset-metadata.json").write_text("{}", encoding="utf-8")

  zp = zip_staged_dataset(st)
  names = set(zipfile.ZipFile(zp).namelist())
  assert {"manifest.json", "images/bks_p1_full.jpg", "infer_qwen_vl.py"} <= names

  batch = prepare_colab_batch(st, batch_name="bks p1")
  assert batch.zip_path.is_file() and batch.notebook_path.name == COLAB_NOTEBOOK_NAME
  nb = json.loads(batch.notebook_path.read_text(encoding="utf-8"))
  code = "".join("".join(c["source"]) for c in nb["cells"] if c["cell_type"] == "code")
  assert "infer_qwen_vl.py" in code and "--resume" in code
  assert "MyDrive/qwen_vl/bks_p1" in code

  with pytest.raises(FileNotFoundError):
    prepare_colab_batch(tmp_path / "missing")


def test_infer_qwen_vl_out_dir_and_resume(tmp_path, monkeypatch):
  from doc_curation.pdf.ocr.remote_jobs import infer_qwen_vl

  args = infer_qwen_vl.parse_args([str(tmp_path), "--out-dir", str(tmp_path / "out"), "--resume"])
  assert args.manifest == str(tmp_path) and args.resume is True

  monkeypatch.delenv("QWEN_VL_OUTPUT_DIR", raising=False)
  assert infer_qwen_vl.resolve_out_dir(str(tmp_path / "x")) == tmp_path / "x"
  monkeypatch.setenv("QWEN_VL_OUTPUT_DIR", str(tmp_path / "env"))
  assert infer_qwen_vl.resolve_out_dir() == tmp_path / "env"

  jsonl = tmp_path / "qwen_vl_results.jsonl"
  jsonl.write_text(
    "\n".join([
      json.dumps({"task_id": "t1", "status": "ok"}),
      json.dumps({"task_id": "t2", "status": "error"}),
      '{"task_id": "t3", "status": "o',
    ]),
    encoding="utf-8",
  )
  assert infer_qwen_vl.load_done_task_ids(jsonl) == {"t1"}
