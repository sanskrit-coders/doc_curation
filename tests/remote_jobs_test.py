"""Tests for remote-GPU (Kaggle/Colab) batch packaging in ``doc_curation.remote_jobs``."""
import json
import zipfile

import pytest

from doc_curation import remote_jobs
from doc_curation.llm.proofreader.kaggle_jobs import kaggle_runner
from doc_curation.llm.proofreader.kaggle_jobs.kaggle_runner import (
  apply_colab_results,
  prepare_colab_batch,
  stage_batch_dataset,
)
from doc_curation.remote_jobs import (
  ColabBatch,
  batch_slug,
  build_colab_notebook,
  prepare_colab_batch as prepare_generic_colab_batch,
  unpack_results,
  zip_batch,
)


def _code(nb):
  return "".join("".join(c["source"]) for c in nb["cells"] if c["cell_type"] == "code")


def test_batch_slug():
  assert batch_slug("my book / 2") == "my_book_2"
  assert batch_slug("") == "remote_batch"
  assert batch_slug("", fallback="x") == "x"


def test_zip_batch_extra_files_dirs_and_skips(tmp_path):
  st = tmp_path / "stage"
  (st / "pages").mkdir(parents=True)
  (st / "pages" / "p1.jpg").write_bytes(b"x")
  (st / "manifest.json").write_text("{}", encoding="utf-8")
  (st / "old.zip").write_bytes(b"z")
  (st / "old.ipynb").write_text("{}", encoding="utf-8")
  (st / "runner.py").write_text("# stale\n", encoding="utf-8")
  runner = tmp_path / "real_runner.py"
  runner.write_text("# real\n", encoding="utf-8")
  adapter = tmp_path / "adapter"
  adapter.mkdir()
  (adapter / "adapter_config.json").write_text("{}", encoding="utf-8")

  zp = zip_batch(
    st,
    extra_files={"runner.py": runner},
    extra_dirs={"adapter": adapter},
    skip_names=("runner.py",),
  )
  names = set(zipfile.ZipFile(zp).namelist())
  assert {"manifest.json", "pages/p1.jpg", "runner.py", "adapter/adapter_config.json"} <= names
  assert not any(n.endswith((".zip", ".ipynb")) for n in names)
  assert zipfile.ZipFile(zp).read("runner.py") == b"# real\n"

  with pytest.raises(FileNotFoundError):
    zip_batch(st, extra_files={"missing.py": tmp_path / "nope.py"})


def test_build_colab_notebook_placeholders_and_setup_cells(tmp_path):
  setup = "#@title Install something\nprint('setup')\n"
  nb_path = build_colab_notebook(
    tmp_path / "nb.ipynb",
    title="Demo job",
    entrypoint="run_me.py",
    args=["--input-dir", "{BATCH}", "--out-dir", "{OUT}"],
    batch_name="demo batch",
    summary="1 item",
    zip_name="demo.zip",
    out_dir="/content/out",
    results_zip="demo_results.zip",
    setup_cells=(setup,),
    notes=("note one",),
  )
  nb = json.loads(nb_path.read_text(encoding="utf-8"))
  assert nb["nbformat"] == 4 and nb["metadata"]["accelerator"] == "GPU"
  md = "".join(nb["cells"][0]["source"])
  assert "demo batch" in md and "demo.zip" in md and "demo_results.zip" in md and "note one" in md

  code = _code(nb)
  assert "nvidia-smi" in code and "drive.mount" in code
  assert "'--input-dir', '{BATCH}', '--out-dir', '{OUT}'" in code
  assert "run_me.py" in code and "setup" in code
  assert "demo_results.zip" in code
  # setup cell sits between unpack and run, and every non-markdown cell is a Colab form
  kinds = [c["cell_type"] for c in nb["cells"]]
  assert kinds == ["markdown"] + ["code"] * 6
  for cell in nb["cells"][1:]:
    assert cell["source"][0].startswith("#@title")


def test_generic_prepare_colab_batch_and_unpack_results(tmp_path):
  st = tmp_path / "stage"
  st.mkdir()
  (st / "data.txt").write_text("hi", encoding="utf-8")
  batch = prepare_generic_colab_batch(
    st,
    entrypoint="job.py",
    title="Job",
    batch_name="job one",
    extra_files={"job.py": __file__},
  )
  assert isinstance(batch, ColabBatch)
  assert batch.zip_path.is_file() and batch.notebook_path.is_file()
  assert batch.drive_file_ids == ()
  assert "job.py" in zipfile.ZipFile(batch.zip_path).namelist()

  results = tmp_path / "results.zip"
  with zipfile.ZipFile(results, "w") as zf:
    zf.writestr("out/one.md", "x")
  out_dir = unpack_results(results, tmp_path / "unpacked")
  assert (out_dir / "out" / "one.md").read_text(encoding="utf-8") == "x"


def _stage_md(tmp_path):
  src = tmp_path / "src"
  src.mkdir()
  (src / "chapter.md").write_text("धर्मो रक्षति रक्षितः।\n", encoding="utf-8")
  return src


def test_proofreader_colab_batch_downloads_adapter(tmp_path):
  st = stage_batch_dataset(str(_stage_md(tmp_path)), str(tmp_path / "stage"), "vishvasvasuki/test-ds")
  batch = prepare_colab_batch(st, batch_name="my book")
  names = set(zipfile.ZipFile(batch.zip_path).namelist())
  assert {"job_config.json", "chapter.md", "infer_batch.py"} <= names
  assert not any(n.startswith("adapter/") for n in names)

  nb = json.loads(batch.notebook_path.read_text(encoding="utf-8"))
  code = _code(nb)
  assert "snapshot_download" in code and kaggle_runner.DEFAULT_ADAPTER_DATASET in code
  assert "--engine" in code and "peft" in code
  assert "infer_batch.py" in code
  assert batch.zip_path.name == kaggle_runner.COLAB_BATCH_ZIP


def test_proofreader_colab_batch_bundles_adapter(tmp_path):
  st = stage_batch_dataset(str(_stage_md(tmp_path)), str(tmp_path / "stage"), "vishvasvasuki/test-ds")
  adapter = tmp_path / "adapter"
  adapter.mkdir()
  (adapter / "adapter_config.json").write_text("{}", encoding="utf-8")
  (adapter / "adapter_model.safetensors").write_bytes(b"w")

  batch = prepare_colab_batch(st, adapter_dir=adapter)
  names = set(zipfile.ZipFile(batch.zip_path).namelist())
  assert {"adapter/adapter_config.json", "adapter/adapter_model.safetensors"} <= names
  assert "snapshot_download" not in _code(json.loads(batch.notebook_path.read_text(encoding="utf-8")))

  with pytest.raises(FileNotFoundError):
    prepare_colab_batch(str(tmp_path / "nope"))
  (st / "job_config.json").unlink()
  with pytest.raises(FileNotFoundError):
    prepare_colab_batch(st)


def test_apply_colab_results_roundtrip(tmp_path):
  src = _stage_md(tmp_path)
  results = tmp_path / "results.zip"
  with zipfile.ZipFile(results, "w") as zf:
    zf.writestr("chapter.md", "धर्मो रक्षति रक्षितः।\n")
  updated = apply_colab_results(results, str(src))
  assert updated == [str(src / "chapter.md")]
  assert "धर्मो रक्षति रक्षितः।" in (src / "chapter.md").read_text(encoding="utf-8")


def test_drive_upload_mime_and_ids(tmp_path, monkeypatch):
  import sys
  import types

  import curation_utils.google as google_pkg

  st = tmp_path / "stage"
  st.mkdir()
  (st / "a.txt").write_text("x", encoding="utf-8")
  uploads = []

  class _FakeClient:
    def upload(self, local_file_path, mime):
      uploads.append((local_file_path, mime))
      return {"id": f"id_{len(uploads)}"}

  fake_drive = types.SimpleNamespace(get_cached_client=lambda google_key: _FakeClient())
  monkeypatch.setitem(sys.modules, "curation_utils.google.drive", fake_drive)
  monkeypatch.setattr(google_pkg, "drive", fake_drive, raising=False)
  batch = prepare_generic_colab_batch(
    st, entrypoint="job.py", title="Job", extra_files={"job.py": __file__},
    drive_upload=True, google_key="/tmp/fake.json",
  )
  assert batch.drive_file_ids == ("id_1", "id_2")
  assert [mime for _, mime in uploads] == ["application/zip", "application/json"]
