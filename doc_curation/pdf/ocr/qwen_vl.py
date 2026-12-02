"""Local staging, Kaggle kernel launcher, Colab packager, and result loader for ``Qwen3-VL`` scan OCR & QA.

Runs ``unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF`` via ``llama.cpp`` CUDA across Kaggle GPUs
(e.g. ``NvidiaTeslaT4``) — or a free Colab ``T4`` (the runner auto-switches to
``Qwen3-VL-8B-Instruct-Q4_K_M`` on one GPU) — on full pages or overlapping strip crops, suited
for mixed-script OCR (IAST + English + Devanāgarī), footnotes, and targeted ``[[?]]``
verification.

Kaggle: ``stage_qwen_vl_dataset(..., push=True)`` + ``push_qwen_vl_kernel(...)``.
Colab: ``prepare_colab_batch(staging_dir)`` zips the batch, writes a ready-to-run notebook, and
optionally uploads both to Drive (shared plumbing in :mod:`doc_curation.remote_jobs`).
"""
from __future__ import annotations

import json
import re
import shutil
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Sequence

from doc_curation import remote_jobs
from doc_curation.remote_jobs import ColabBatch

from .kaggle_common import (
  PdfPageTarget,
  iter_target_images,
  stage_kaggle_kernel,
  upsert_kaggle_dataset,
  write_dataset_metadata,
)

DEFAULT_QWEN_VL_DATASET_ID = "vishvasvasuki/qwen-vl-ocr-batch"
DEFAULT_QWEN_VL_KERNEL_ID = "vishvasvasuki/qwen-vl-ocr-infer"
DEFAULT_QWEN_GGUF_REPO = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF"
DEFAULT_QWEN_GGUF_FILE = "Qwen3-VL-30B-A3B-Instruct-Q4_K_M.gguf"
DEFAULT_QWEN_MMPROJ_REPO = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF"
DEFAULT_QWEN_MMPROJ_FILE = "mmproj-F16.gguf"
COLAB_NOTEBOOK_NAME = "qwen_vl_colab.ipynb"
DEFAULT_COLAB_ZIP_NAME = "qwen_vl_batch.zip"
COLAB_DRIVE_DIR = "qwen_vl"
REMOTE_JOBS_DIR = Path(__file__).resolve().parent / "remote_jobs"

DEFAULT_OCR_PROMPT = (
  "Transcribe all printed text (including headers, folio marks, superscripts, and footnotes) "
  "accurately in reading order, preserving exact script and punctuation."
)


@dataclass(frozen=True)
class QwenVlTask:
  """One targeted Kaggle Qwen3-VL OCR or visual verification task."""

  task_id: str
  source_path: str | Path
  pages: tuple[int, ...] = ()
  prompt: str = DEFAULT_OCR_PROMPT
  system_prompt: str = ""
  json_mode: bool = False
  include_horizontal_halves: bool = False  # Adds overlapping top/bottom crops for wide pothi scans.


def stage_qwen_vl_dataset(
  tasks: Sequence[QwenVlTask | dict[str, Any]],
  staging_dir: str | Path,
  dataset_id: str = DEFAULT_QWEN_VL_DATASET_ID,
  *,
  dpi: int = 300,
  gguf_repo: str = DEFAULT_QWEN_GGUF_REPO,
  gguf_file: str = DEFAULT_QWEN_GGUF_FILE,
  mmproj_repo: str = DEFAULT_QWEN_MMPROJ_REPO,
  mmproj_file: str = DEFAULT_QWEN_MMPROJ_FILE,
  max_image_dim: int = 2400,
  max_tokens: int = 3072,
  tensor_split: str = "42,58",
  push: bool = False,
  version_msg: str = "Stage scan images for Kaggle Qwen3-VL OCR/QA",
) -> Path:
  """Render targeted PDF pages (with optional horizontal band crops) into a Kaggle dataset."""
  st = Path(staging_dir)
  if st.exists():
    shutil.rmtree(st)
  (st / "images").mkdir(parents=True)

  staged_tasks: list[dict[str, Any]] = []
  for raw_t in tasks:
    t = raw_t if isinstance(raw_t, QwenVlTask) else QwenVlTask(**raw_t)
    img_rels: list[str] = []
    for base_id, _, pno, im_rgb in iter_target_images(
      [PdfPageTarget(doc_id=t.task_id, source_path=t.source_path, pages=tuple(t.pages))],
      dpi=dpi,
    ):
      full_rel = f"images/{base_id}_full.jpg"
      im_rgb.save(st / full_rel, format="JPEG", quality=92)
      img_rels.append(full_rel)
      if t.include_horizontal_halves:
        w, h = im_rgb.size
        for tag, (y0, y1) in (("top", (0, int(h * 0.58))), ("bot", (int(h * 0.42), h))):
          crop_rel = f"images/{base_id}_{tag}.jpg"
          im_rgb.crop((0, y0, w, y1)).save(st / crop_rel, format="JPEG", quality=92)
          img_rels.append(crop_rel)
    staged_tasks.append({
      "task_id": t.task_id,
      "pages": list(t.pages),
      "image_rels": img_rels,
      "prompt": t.prompt,
      "system_prompt": t.system_prompt,
      "json_mode": t.json_mode,
    })

  manifest = {
    "gguf_repo": gguf_repo,
    "gguf_file": gguf_file,
    "mmproj_repo": mmproj_repo,
    "mmproj_file": mmproj_file,
    "max_image_dim": max_image_dim,
    "max_tokens": max_tokens,
    "tensor_split": tensor_split,
    "tasks": staged_tasks,
  }
  (st / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
  write_dataset_metadata(st, dataset_id)
  if push:
    upsert_kaggle_dataset(st, dataset_id, version_msg)
  return st


def push_qwen_vl_kernel(
  kernel_stage_dir: str | Path,
  *,
  dataset_id: str = DEFAULT_QWEN_VL_DATASET_ID,
  kernel_id: str = DEFAULT_QWEN_VL_KERNEL_ID,
  machine_shape: str = "NvidiaTeslaT4",
  push: bool = True,
) -> Path:
  """Stage ``infer_qwen_vl.py`` + ``kernel-metadata.json`` and optionally push to Kaggle."""
  return stage_kaggle_kernel(
    kernel_stage_dir,
    code_src=REMOTE_JOBS_DIR / "infer_qwen_vl.py",
    metadata_template=REMOTE_JOBS_DIR / "qwen-vl-kernel-metadata.json",
    dataset_id=dataset_id,
    kernel_id=kernel_id,
    machine_shape=machine_shape,
    push=push,
  )


def zip_staged_dataset(staging_dir: str | Path, zip_path: str | Path | None = None) -> Path:
  """Archive a staged batch (excluding existing ``.zip``/``.ipynb``) plus ``infer_qwen_vl.py``."""
  st = Path(staging_dir)
  return remote_jobs.zip_batch(
    st,
    Path(zip_path) if zip_path else st / DEFAULT_COLAB_ZIP_NAME,
    zip_name=DEFAULT_COLAB_ZIP_NAME,
    extra_files={"infer_qwen_vl.py": REMOTE_JOBS_DIR / "infer_qwen_vl.py"},
    skip_names=("infer_qwen_vl.py",),
  )


def build_colab_notebook(
  dest_path: str | Path,
  *,
  batch_name: str = "qwen-vl-batch",
  zip_name: str = DEFAULT_COLAB_ZIP_NAME,
  n_tasks: int = 0,
) -> Path:
  """Generate an interactive GPU Colab notebook for running ``infer_qwen_vl.py``."""
  slug = remote_jobs.batch_slug(batch_name)
  return remote_jobs.build_colab_notebook(
    dest_path,
    title=f"Qwen3-VL OCR/QA — `{batch_name}`",
    entrypoint="infer_qwen_vl.py",
    args=["--out-dir", "{OUT}", "--resume"],
    batch_name=batch_name,
    summary=(
      f"`{n_tasks}` task(s) · `Qwen3-VL-30B-A3B-Q4_K_M` on 2×T4, auto-switching to "
      f"`Qwen3-VL-8B-Q4_K_M` on a single Colab T4 · archive `{zip_name}`"
    ),
    zip_name=zip_name,
    # Results go straight to Drive so a dropped session keeps finished tasks.
    out_dir=f"/content/drive/MyDrive/{COLAB_DRIVE_DIR}/{slug}",
    results_zip=f"{slug}_results.zip",
    drive_dir=f"MyDrive/{COLAB_DRIVE_DIR}",
    notes=(
      "The first run downloads the GGUF weights + prebuilt `llama.cpp` binaries (several minutes) into `/tmp`, which is wiped between sessions.",
      "llama.cpp is built/downloaded per session, so prefer one larger batch per session over many small ones.",
    ),
  )


def prepare_colab_batch(
  staging_dir: str | Path,
  *,
  batch_name: str | None = None,
  drive_upload: bool = False,
  drive_key: str | None = None,
) -> ColabBatch:
  """Package a staged batch into ``qwen_vl_batch.zip`` + ``qwen_vl_colab.ipynb``."""
  st = Path(staging_dir)
  if not st.is_dir():
    raise FileNotFoundError(st)
  manifest_fp = st / "manifest.json"
  manifest = json.loads(manifest_fp.read_text(encoding="utf-8")) if manifest_fp.is_file() else {}
  zp = zip_staged_dataset(st)
  nb = build_colab_notebook(
    st / COLAB_NOTEBOOK_NAME,
    batch_name=batch_name or st.name,
    zip_name=zp.name,
    n_tasks=len(manifest.get("tasks", [])),
  )
  drive_ids = remote_jobs.upload_to_drive([zp, nb], google_key=drive_key) if drive_upload else ()
  return ColabBatch(staging_dir=st, zip_path=zp, notebook_path=nb, drive_file_ids=drive_ids)


def load_colab_results_zip(zip_path: str | Path, *, dest_dir: str | Path | None = None) -> list[dict[str, Any]]:
  """Unpack a Colab ``<batch>_results.zip`` archive and load the JSONL rows."""
  out_dir = remote_jobs.unpack_results(zip_path, dest_dir)
  return load_qwen_vl_results(out_dir / "qwen_vl_results.jsonl")


def load_qwen_vl_results(results_jsonl_path: str | Path) -> list[dict[str, Any]]:
  """Load incremental JSONL rows emitted by ``infer_qwen_vl.py``."""
  return [
    json.loads(ln)
    for ln in Path(results_jsonl_path).read_text(encoding="utf-8").splitlines()
    if ln.strip()
  ]


def main() -> None:
  import argparse

  ap = argparse.ArgumentParser(description="Stage and launch Kaggle or Colab Qwen3-VL OCR/QA jobs.")
  sub = ap.add_subparsers(dest="cmd", required=True)

  sp_stage = sub.add_parser("stage")
  sp_stage.add_argument("--task-id", required=True)
  sp_stage.add_argument("--source", required=True)
  sp_stage.add_argument("--pages", default="")
  sp_stage.add_argument("--prompt", default=DEFAULT_OCR_PROMPT)
  sp_stage.add_argument("--halves", action="store_true")
  sp_stage.add_argument("--json-mode", action="store_true")
  sp_stage.add_argument("--dpi", type=int, default=300)
  sp_stage.add_argument("--staging-dir", required=True)
  sp_stage.add_argument("--dataset-id", default=DEFAULT_QWEN_VL_DATASET_ID)
  sp_stage.add_argument("--push", action="store_true")
  sp_stage.add_argument("--colab", action="store_true", help="also zip the batch and write the Colab notebook")
  sp_stage.add_argument("--drive-upload", action="store_true")
  sp_stage.add_argument("--drive-key", default=None)

  sp_colab = sub.add_parser("package-colab")
  sp_colab.add_argument("--staging-dir", required=True)
  sp_colab.add_argument("--batch-name", default=None)
  sp_colab.add_argument("--drive-upload", action="store_true")
  sp_colab.add_argument("--drive-key", default=None)

  sp_push = sub.add_parser("push-kernel")
  sp_push.add_argument("--kernel-dir", required=True)
  sp_push.add_argument("--dataset-id", default=DEFAULT_QWEN_VL_DATASET_ID)
  sp_push.add_argument("--kernel-id", default=DEFAULT_QWEN_VL_KERNEL_ID)
  sp_push.add_argument("--machine-shape", default="NvidiaTeslaT4")
  sp_push.add_argument("--dry-run", action="store_true")

  args = ap.parse_args()
  if args.cmd == "stage":
    page_tuple = tuple(int(p.strip()) for p in re.split(r"[,\s]+", args.pages.strip()) if p.strip())
    out = stage_qwen_vl_dataset(
      [QwenVlTask(
        task_id=args.task_id,
        source_path=args.source,
        pages=page_tuple,
        prompt=args.prompt,
        json_mode=args.json_mode,
        include_horizontal_halves=args.halves,
      )],
      args.staging_dir,
      dataset_id=args.dataset_id,
      dpi=args.dpi,
      push=args.push,
    )
    print(f"Staged Qwen3-VL dataset at {out}")
    if args.colab:
      cb = prepare_colab_batch(out, batch_name=args.task_id, drive_upload=args.drive_upload, drive_key=args.drive_key)
      print(f"Packaged Colab batch zip={cb.zip_path} nb={cb.notebook_path}")
  elif args.cmd == "package-colab":
    cb = prepare_colab_batch(
      args.staging_dir,
      batch_name=args.batch_name,
      drive_upload=args.drive_upload,
      drive_key=args.drive_key,
    )
    print(f"Packaged Colab batch zip={cb.zip_path} nb={cb.notebook_path}")
  elif args.cmd == "push-kernel":
    kd = push_qwen_vl_kernel(
      args.kernel_dir,
      dataset_id=args.dataset_id,
      kernel_id=args.kernel_id,
      machine_shape=args.machine_shape,
      push=not args.dry_run,
    )
    print(f"{'Staged' if args.dry_run else 'Pushed'} Qwen3-VL kernel from {kd}")


if __name__ == "__main__":
  main()
