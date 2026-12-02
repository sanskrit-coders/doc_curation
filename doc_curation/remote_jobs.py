"""Packaging for batch jobs that run on a remote GPU — Kaggle kernel or Google Colab.

Kaggle is driven by ``kaggle datasets/kernels push`` and each job keeps its own
``kernel-metadata.json``; Colab needs a self-contained batch zip plus a generated
notebook that mounts Drive, unpacks, runs the job's entrypoint, and hands the
results back. This module builds those Colab artifacts:

- :func:`zip_batch` — zip a staging dir plus extra files/dirs (e.g. the runner script).
- :func:`build_colab_notebook` — write the ``.ipynb`` (GPU check → Drive → unpack →
  optional setup cells → run → collect results).
- :func:`upload_to_drive` — put the zip/notebook in the configured Drive folder.
- :func:`prepare_colab_batch` — the three steps above in one call.

Used by :mod:`doc_curation.pdf.ocr.sansar_ocr` and
:mod:`doc_curation.llm.proofreader.kaggle_jobs.kaggle_runner`.

Only the stdlib is imported at module level; ``curation_utils.google.drive`` is
imported lazily so bare ``doc_curation`` imports stay lightweight in CI.
"""
from __future__ import annotations

import json
import os
import re
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Mapping, Sequence

DEFAULT_COLAB_DRIVE_DIR = "MyDrive/remote_jobs"
DEFAULT_GOOGLE_KEY = (
  os.environ.get("REMOTE_JOBS_DRIVE_KEY")
  or os.environ.get("SANSAR_DRIVE_KEY")
  or os.path.expanduser("~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json")
)


@dataclass(frozen=True)
class ColabBatch:
  """Artifacts needed to run a staged batch on a Google Colab GPU runtime."""

  staging_dir: Path
  zip_path: Path
  notebook_path: Path
  drive_file_ids: tuple[str, ...] = ()


def batch_slug(name: str, fallback: str = "remote_batch") -> str:
  """Filesystem/Colab-safe slug for a batch name (``"my book"`` → ``"my_book"``)."""
  slug = re.sub(r"[^0-9A-Za-z_-]+", "_", name or "").strip("_")
  return slug or fallback


def zip_batch(
  staging_dir: str | Path,
  zip_path: str | Path | None = None,
  *,
  zip_name: str = "batch.zip",
  extra_files: Mapping[str, str | Path] | None = None,
  extra_dirs: Mapping[str, str | Path] | None = None,
  skip_suffixes: Sequence[str] = (".zip", ".ipynb"),
  skip_names: Sequence[str] = (),
) -> Path:
  """Zip a staging dir, adding runner scripts (``extra_files``) or whole trees (``extra_dirs``).

  Keys are archive-relative paths, so ``{"infer_x.py": "/repo/.../infer_x.py"}``
  lands the script at the zip root. Previously generated zips/notebooks inside the
  staging dir are skipped so repeated calls stay stable.
  """
  st = Path(staging_dir)
  if not st.is_dir():
    raise FileNotFoundError(f"No staging dir at {st}")
  zp = Path(zip_path) if zip_path else st / zip_name
  skip = {s.lower() for s in skip_suffixes}
  skip_name_set = set(skip_names)
  with zipfile.ZipFile(zp, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for p in sorted(st.rglob("*")):
      if not p.is_file() or p.suffix.lower() in skip or p.name in skip_name_set or p.resolve() == zp.resolve():
        continue
      zf.write(p, p.relative_to(st))
    for rel, src in (extra_files or {}).items():
      src_p = Path(src)
      if not src_p.is_file():
        raise FileNotFoundError(src_p)
      zf.write(src_p, str(rel))
    for rel, src in (extra_dirs or {}).items():
      src_d = Path(src)
      if not src_d.is_dir():
        raise FileNotFoundError(src_d)
      for p in sorted(src_d.rglob("*")):
        if p.is_file() and p.suffix.lower() not in skip:
          zf.write(p, str(Path(rel) / p.relative_to(src_d)))
  return zp


_HEADER = """# __TITLE__

__SUMMARY__

1. **Runtime → Change runtime type → T4 GPU.** A free `T4` is enough; CPU is unusably slow and TPU will not work.
2. Make `__ZIP__` available — drag it into the **Files** pane on the left, or keep it in Drive as `MyDrive/__ZIP__` and let cell 3 find it.
3. **Runtime → Run all.** Work is flushed as it is produced, so after a disconnect run all again to continue.
4. The last cell copies `__RESULTS__` to `__DRIVE_PATH__` (when Drive is mounted) and downloads it.
__NOTES__
To rebuild the batch or fetch the runner script again, use the local ``doc_curation`` CLI documented in the job's README.
"""

_GPU_CHECK = '''#@title 1. Check the runtime is a GPU
!nvidia-smi
import torch

assert torch.cuda.is_available(), (
    "No GPU: Runtime > Change runtime type > T4 GPU, then Runtime > Run all again."
)
print("GPU ready:", torch.cuda.get_device_name(0))
'''

_MOUNT_DRIVE = '''#@title 2. Mount Drive (only needed when the batch zip lives on Drive)
from pathlib import Path

if not Path("/content/drive/MyDrive").is_dir():
    try:
        from google.colab import drive

        drive.mount("/content/drive")
    except Exception as e:  # not on Colab, or Drive auth declined — fall back to the Files pane
        print("Drive not mounted:", e)
print("Drive available:", Path("/content/drive/MyDrive").is_dir())
'''

_UNPACK = '''#@title 3. Locate and unpack the batch
import shutil
import zipfile
from pathlib import Path

ZIP_NAME = "__ZIP__"
BATCH = Path("/content/__SLUG__")
DRIVE = Path("/content/drive/MyDrive")

src = next((p for p in (Path("/content") / ZIP_NAME, DRIVE / ZIP_NAME) if p.is_file()), None)
if src is None and DRIVE.is_dir():
    src = next(iter(sorted(DRIVE.rglob(ZIP_NAME))[:1]), None)
assert src is not None, f"Upload {ZIP_NAME} to /content (left Files pane) and rerun this cell."

if BATCH.exists():
    shutil.rmtree(BATCH)
with zipfile.ZipFile(src) as zf:
    zf.extractall(BATCH)
print("Batch:", src, "->", BATCH)
'''

_RUN = '''#@title __TITLE_N__ Run __ENTRYPOINT__
import subprocess
import sys
from pathlib import Path

OUT = Path("__OUT_DIR__")
OUT.mkdir(parents=True, exist_ok=True)
ARGS = [a.format(BATCH=str(BATCH), OUT=str(OUT)) for a in __ARGS__]
cmd = [sys.executable, str(BATCH / "__ENTRYPOINT__"), *ARGS]
print(" ".join(cmd), flush=True)
proc = subprocess.run(cmd)
assert proc.returncode == 0, f"Remote job failed with exit code {proc.returncode}"
'''

_COLLECT = '''#@title __TITLE_N__ Hand the results back
import shutil
import zipfile
from pathlib import Path

OUT = Path("__OUT_DIR__")
assert OUT.is_dir(), "No results yet — run the previous cell first."
archive = Path("/content/__RESULTS__")
with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for p in sorted(OUT.rglob("*")):
        if p.is_file() and p.suffix != ".zip":
            zf.write(p, p.relative_to(OUT))
print("Results:", archive, f"({archive.stat().st_size / 1e6:.1f} MB)")

dest_dir = Path("/content/drive/MyDrive/__DRIVE_SUBDIR__")
if Path("/content/drive/MyDrive").is_dir():
    dest_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy(archive, dest_dir / archive.name)
    print("Copied to", dest_dir / archive.name)
else:
    print("Drive not mounted; download the zip below.")

try:
    from google.colab import files

    files.download(str(archive))
except Exception as e:
    print(f"Download the file manually: {archive} ({e})")
'''


def _cell(source: str, kind: str = "code") -> dict[str, Any]:
  cell: dict[str, Any] = {
    "cell_type": kind,
    "metadata": {},
    "source": source.splitlines(keepends=True) or [""],
  }
  if kind == "code":
    cell["execution_count"] = None
    cell["outputs"] = []
  return cell


def build_colab_notebook(
  notebook_path: str | Path,
  *,
  title: str,
  entrypoint: str,
  args: Sequence[str] = (),
  batch_name: str | None = None,
  summary: str = "",
  zip_name: str = "batch.zip",
  out_dir: str = "/content/out",
  results_zip: str | None = None,
  setup_cells: Sequence[str] = (),
  notes: Sequence[str] = (),
  drive_dir: str = DEFAULT_COLAB_DRIVE_DIR,
) -> Path:
  """Write a self-contained Colab notebook that runs ``entrypoint`` from ``zip_name``.

  ``args`` may use the ``{BATCH}`` (unpacked batch dir) and ``{OUT}`` (output dir)
  placeholders. ``setup_cells`` are inserted between unpacking and the run (e.g.
  ``pip install`` or adapter download) and must start with a ``#@title`` line.
  """
  slug = batch_slug(batch_name or title)
  results = results_zip or f"{slug}_results.zip"
  drive_sub = drive_dir.split("MyDrive/", 1)[-1].rstrip("/")
  drive_path = f"MyDrive/{drive_sub}" if drive_sub else "MyDrive"

  note_lines = "".join(f"- {n}\n" for n in notes)
  summary_line = summary
  if batch_name and batch_name not in title:
    summary_line = f"{summary} · batch `{batch_name}`" if summary else f"batch `{batch_name}`"
  fill = {
    "__TITLE__": title,
    "__SUMMARY__": summary_line,
    "__ZIP__": zip_name,
    "__SLUG__": slug,
    "__RESULTS__": results,
    "__DRIVE_PATH__": drive_path,
    "__DRIVE_SUBDIR__": drive_sub,
    "__OUT_DIR__": out_dir,
    "__ENTRYPOINT__": entrypoint,
    "__ARGS__": repr([str(a) for a in args]),
    "__NOTES__": f"\n{note_lines}" if note_lines else "",
  }

  def _sub(text: str, extra: Mapping[str, str] | None = None) -> str:
    for key, val in {**fill, **(extra or {})}.items():
      text = text.replace(key, val)
    return text

  setup = [_cell(c) for c in setup_cells]
  run_n = 3 + len(setup) + 1
  collect_n = run_n + 1
  cells = [
    _cell(_sub(_HEADER), "markdown"),
    _cell(_GPU_CHECK),
    _cell(_MOUNT_DRIVE),
    _cell(_sub(_UNPACK)),
    *setup,
    _cell(_sub(_RUN, {"__TITLE_N__": f"{run_n}."})),
    _cell(_sub(_COLLECT, {"__TITLE_N__": f"{collect_n}."})),
  ]

  notebook = {
    "cells": cells,
    "metadata": {
      "accelerator": "GPU",
      "colab": {"provenance": [], "gpuType": "T4", "toc_visible": True},
      "kernelspec": {"display_name": "Python 3", "name": "python3"},
      "language_info": {"name": "python"},
    },
    "nbformat": 4,
    "nbformat_minor": 5,
  }
  nb_path = Path(notebook_path)
  nb_path.parent.mkdir(parents=True, exist_ok=True)
  nb_path.write_text(json.dumps(notebook, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
  return nb_path


def _mime_for(path: Path) -> str:
  # Drive/Colab accept a notebook as plain JSON; octet-stream is the last resort.
  return {".zip": "application/zip", ".ipynb": "application/json"}.get(path.suffix.lower(), "application/octet-stream")


def upload_to_drive(paths: Sequence[str | Path], google_key: str | None = None) -> tuple[str, ...]:
  """Upload artifacts to the configured Drive folder; returns the new file ids.

  Use an OAuth key (as Drive OCR does) — files owned by a service account are
  invisible to your Colab session.
  """
  from curation_utils.google import drive  # extras: googleapiclient

  client = drive.get_cached_client(google_key=google_key or DEFAULT_GOOGLE_KEY)
  ids: list[str] = []
  for path in paths:
    p = Path(path)
    mime = _mime_for(p)
    try:
      res = client.upload(str(p), mime=mime)
    except Exception as e:
      if mime == "application/octet-stream":
        raise
      print(f"[drive] {mime} rejected ({e}); retrying {p.name} as octet-stream", file=sys.stderr)
      res = client.upload(str(p), mime="application/octet-stream")
    ids.append(str(res.get("id", "")))
  return tuple(ids)


def prepare_colab_batch(
  staging_dir: str | Path,
  *,
  entrypoint: str,
  args: Sequence[str] = (),
  title: str,
  batch_name: str | None = None,
  summary: str = "",
  zip_name: str = "batch.zip",
  notebook_name: str = "colab_job.ipynb",
  out_dir: str = "/content/out",
  results_zip: str | None = None,
  setup_cells: Sequence[str] = (),
  notes: Sequence[str] = (),
  extra_files: Mapping[str, str | Path] | None = None,
  extra_dirs: Mapping[str, str | Path] | None = None,
  skip_names: Sequence[str] = (),
  notebook_path: str | Path | None = None,
  drive_dir: str = DEFAULT_COLAB_DRIVE_DIR,
  drive_upload: bool = False,
  google_key: str | None = None,
) -> ColabBatch:
  """Zip a staged batch, write its Colab notebook, and optionally upload both to Drive."""
  st = Path(staging_dir)
  if not st.is_dir():
    raise FileNotFoundError(f"No staging dir at {st}")
  zip_path = zip_batch(
    st, st / zip_name, extra_files=extra_files, extra_dirs=extra_dirs, skip_names=skip_names,
  )
  nb_path = build_colab_notebook(
    Path(notebook_path) if notebook_path else st / notebook_name,
    title=title,
    entrypoint=entrypoint,
    args=args,
    batch_name=batch_name,
    summary=summary,
    zip_name=zip_path.name,
    out_dir=out_dir,
    results_zip=results_zip,
    setup_cells=setup_cells,
    notes=notes,
    drive_dir=drive_dir,
  )
  file_ids = upload_to_drive([zip_path, nb_path], google_key=google_key) if drive_upload else ()
  return ColabBatch(staging_dir=st, zip_path=zip_path, notebook_path=nb_path, drive_file_ids=file_ids)


def unpack_results(zip_path: str | Path, dest_dir: str | Path | None = None) -> Path:
  """Extract a results zip (from Drive/download) and return the directory holding it."""
  zp = Path(zip_path)
  dest = Path(dest_dir) if dest_dir else zp.with_suffix("")
  dest.mkdir(parents=True, exist_ok=True)
  with zipfile.ZipFile(zp) as zf:
    zf.extractall(dest)
  return dest
