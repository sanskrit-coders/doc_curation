"""Local staging, Kaggle kernel launcher, Colab packager, and result loader for ``MuseMesh/sansar-ocr-2b``.

Designed for printed Devanāgarī Sanskrit PDFs/pages that need vision-based OCR on a remote GPU
(Kaggle or Google Colab; see the ``ocr`` skill for script routing and caveats — ``sansar-ocr-2b``
drops page numbers/footnotes often, does not cover Latin/IAST or non-Devanāgarī Indic scripts,
and requires splitting multi-column/two-up spreads beforehand).

All heavy PDF/image dependencies (``pymupdf``, ``PIL``, ``numpy``) are imported lazily
inside functions so bare ``doc_curation`` imports remain lightweight in CI.
"""
from __future__ import annotations

import json
import math
import re
import shutil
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

DEFAULT_SANSAR_MODEL = "MuseMesh/sansar-ocr-2b"
DEFAULT_SANSAR_REVISION = "v0.1.0"
DEFAULT_SANSAR_DATASET_ID = "vishvasvasuki/sansar-ocr-2b-batch"
DEFAULT_SANSAR_KERNEL_ID = "vishvasvasuki/sansar-ocr-2b-infer"
SANSAR_PROMPT = (
  "Transcribe all the text printed on this page exactly as printed, in reading order, line by line. "
  "Output only the text."
)
DEFAULT_MAX_PIXELS = 1_800_000
DEFAULT_MAX_NEW_TOKENS = 3072
COLAB_NOTEBOOK_NAME = "sansar_ocr_colab.ipynb"
DEFAULT_COLAB_ZIP_NAME = "sansar_ocr_batch.zip"
COLAB_DRIVE_DIR = "sansar_ocr"
REMOTE_JOBS_DIR = Path(__file__).resolve().parent / "remote_jobs"
DEFAULT_DRIVE_KEY = remote_jobs.DEFAULT_GOOGLE_KEY


def trim_page_margins(im, pad: int = 24, thr_delta: int = 60):
  """Crop near-white outer margins while keeping dark scanner borders intact."""
  import numpy as np

  g = im.convert("L")
  small = g.resize((max(1, g.width // 4), max(1, g.height // 4)))
  a = np.asarray(small).astype(int)
  paper = np.percentile(a, 90)
  ink = a < paper - thr_delta
  rows = np.where(ink.mean(1) > 0.003)[0]
  cols = np.where(ink.mean(0) > 0.003)[0]
  if len(rows) < 2 or len(cols) < 2:
    return im
  y0, y1, x0, x1 = int(rows[0] * 4), int((rows[-1] + 1) * 4), int(cols[0] * 4), int((cols[-1] + 1) * 4)
  if (x1 - x0) * (y1 - y0) < 0.15 * im.width * im.height:
    return im
  return im.crop((max(0, x0 - pad), max(0, y0 - pad), min(im.width, x1 + pad), min(im.height, y1 + pad)))


def fit_page_pixels(im, max_pixels: int = DEFAULT_MAX_PIXELS, min_side: int = 64, mult: int = 32):
  """Resize keeping aspect ratio so ``w * h <= max_pixels`` and both sides divide by ``mult``."""
  from PIL import Image

  w, h = im.size
  s = min(1.0, math.sqrt(max_pixels / float(w * h)))
  nw = max(min_side, int(w * s) // mult * mult)
  nh = max(min_side, int(h * s) // mult * mult)
  if (nw, nh) != (w, h):
    resample = Image.Resampling.LANCZOS if s < 1 else Image.Resampling.BICUBIC
    im = im.resize((nw, nh), resample)
  return im


def prepare_sansar_page(image_or_path, max_pixels: int = DEFAULT_MAX_PIXELS):
  """Trim outer margins and fit an image/path to ``MuseMesh/sansar-ocr-2b`` bounds."""
  from PIL import Image

  opened = not isinstance(image_or_path, Image.Image)
  im = Image.open(image_or_path) if opened else image_or_path
  try:
    rgb = im.convert("RGB")
  finally:
    if opened:
      im.close()
  return fit_page_pixels(trim_page_margins(rgb), max_pixels=max_pixels)


def stage_sansar_ocr_dataset(
  targets: Sequence[PdfPageTarget | dict[str, Any] | str | Path],
  staging_dir: str | Path,
  dataset_id: str = DEFAULT_SANSAR_DATASET_ID,
  *,
  dpi: int = 250,
  pretrim: bool = True,
  split_two_column: bool = False,
  model_id: str = DEFAULT_SANSAR_MODEL,
  revision: str = DEFAULT_SANSAR_REVISION,
  max_new_tokens: int = DEFAULT_MAX_NEW_TOKENS,
  dtype: str = "auto",
  push: bool = False,
  version_msg: str = "Stage Devanagari scan pages for Sansar OCR 2B",
) -> Path:
  """Render targeted PDF pages or prepare images into a remote batch staging directory."""
  st = Path(staging_dir)
  if st.exists():
    shutil.rmtree(st)
  (st / "pages").mkdir(parents=True)

  items: list[dict[str, Any]] = []

  def _save_prepared(img_obj, page_id: str, doc_id: str, page_num: int | None, side: str) -> None:
    prepared = prepare_sansar_page(img_obj) if pretrim else img_obj.convert("RGB")
    rel = Path("pages") / f"{page_id}.jpg"
    dest = st / rel
    dest.parent.mkdir(parents=True, exist_ok=True)
    prepared.save(dest, format="JPEG", quality=92)
    items.append({
      "page_id": page_id,
      "doc_id": doc_id,
      "page": page_num,
      "side": side,
      "image_rel": str(rel),
    })

  for base_id, doc_id, page_num, im_rgb in iter_target_images(targets, dpi=dpi):
    if split_two_column:
      from doc_curation.md.content_processor.ocr_helper import split_two_column_image

      left_im, right_im = split_two_column_image(im_rgb)
      _save_prepared(left_im, f"{base_id}_L", doc_id, page_num, "left")
      _save_prepared(right_im, f"{base_id}_R", doc_id, page_num, "right")
    else:
      _save_prepared(im_rgb, base_id, doc_id, page_num, "full")

  manifest = {
    "model_id": model_id,
    "revision": revision,
    "max_new_tokens": max_new_tokens,
    "dtype": dtype,
    "prompt": SANSAR_PROMPT,
    "items": items,
  }
  (st / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
  write_dataset_metadata(st, dataset_id)

  if push:
    upsert_kaggle_dataset(st, dataset_id, version_msg)
  return st


def push_sansar_kernel(
  kernel_stage_dir: str | Path,
  *,
  dataset_id: str = DEFAULT_SANSAR_DATASET_ID,
  kernel_id: str = DEFAULT_SANSAR_KERNEL_ID,
  machine_shape: str = "NvidiaTeslaT4",
  push: bool = True,
) -> Path:
  """Stage ``infer_sansar_ocr.py`` + ``kernel-metadata.json`` and optionally push to Kaggle."""
  return stage_kaggle_kernel(
    kernel_stage_dir,
    code_src=REMOTE_JOBS_DIR / "infer_sansar_ocr.py",
    metadata_template=REMOTE_JOBS_DIR / "kernel-metadata.json",
    dataset_id=dataset_id,
    kernel_id=kernel_id,
    machine_shape=machine_shape,
    push=push,
  )


def zip_staged_dataset(staging_dir: str | Path, zip_path: str | Path | None = None) -> Path:
  """Archive a staged batch (excluding existing ``.zip``/``.ipynb``) plus ``infer_sansar_ocr.py``."""
  st = Path(staging_dir)
  return remote_jobs.zip_batch(
    st,
    Path(zip_path) if zip_path else st / DEFAULT_COLAB_ZIP_NAME,
    zip_name=DEFAULT_COLAB_ZIP_NAME,
    extra_files={"infer_sansar_ocr.py": REMOTE_JOBS_DIR / "infer_sansar_ocr.py"},
    skip_names=("infer_sansar_ocr.py",),
  )


def build_colab_notebook(
  dest_path: str | Path,
  *,
  batch_name: str = "sansar-ocr-batch",
  zip_name: str = DEFAULT_COLAB_ZIP_NAME,
  n_pages: int = 0,
  model_id: str = DEFAULT_SANSAR_MODEL,
  revision: str = DEFAULT_SANSAR_REVISION,
) -> Path:
  """Generate an interactive GPU Colab notebook for running ``infer_sansar_ocr.py``."""
  slug = remote_jobs.batch_slug(batch_name)
  return remote_jobs.build_colab_notebook(
    dest_path,
    title=f"Sansar OCR 2B — `{batch_name}`",
    entrypoint="infer_sansar_ocr.py",
    args=["--input-dir", "{BATCH}", "--out-dir", "{OUT}", "--resume"],
    batch_name=batch_name,
    summary=f"`{n_pages}` page(s) · model `{model_id}@{revision}` · archive `{zip_name}`",
    zip_name=zip_name,
    # Write results straight to Drive so a dropped session keeps finished pages.
    out_dir=f"/content/drive/MyDrive/{COLAB_DRIVE_DIR}/{slug}",
    results_zip=f"{slug}_results.zip",
    drive_dir=f"MyDrive/{COLAB_DRIVE_DIR}",
  )


def prepare_colab_batch(
  staging_dir: str | Path,
  *,
  batch_name: str | None = None,
  drive_upload: bool = False,
  drive_key: str | None = None,
) -> ColabBatch:
  """Package a staged batch into ``sansar_ocr_batch.zip`` + ``sansar_ocr_colab.ipynb``."""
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
    n_pages=len(manifest.get("items", [])),
    model_id=manifest.get("model_id", DEFAULT_SANSAR_MODEL),
    revision=manifest.get("revision", DEFAULT_SANSAR_REVISION),
  )
  drive_ids = remote_jobs.upload_to_drive([zp, nb], google_key=drive_key) if drive_upload else ()
  return ColabBatch(staging_dir=st, zip_path=zp, notebook_path=nb, drive_file_ids=drive_ids)


def load_colab_results_zip(zip_path: str | Path, *, dest_dir: str | Path | None = None) -> list[dict[str, Any]]:
  """Unpack a Colab ``sansar_ocr_results.zip`` archive and load annotated JSONL results."""
  out_dir = remote_jobs.unpack_results(zip_path, dest_dir)
  return load_sansar_ocr_results(out_dir / "sansar_ocr_results.jsonl")


def detect_repeat_loop(text: str, *, min_repeats: int = 4) -> bool:
  """Detect degenerate repeated-line hallucinations common on faint scans at token cap."""
  lines = [ln.strip() for ln in (text or "").splitlines() if len(ln.strip()) >= 12]
  if len(lines) < min_repeats:
    return False
  run = 1
  for idx in range(1, len(lines)):
    if lines[idx] == lines[idx - 1]:
      run += 1
      if run >= min_repeats:
        return True
    else:
      run = 1
  counts: dict[str, int] = {}
  for ln in lines[-min_repeats * 2 :]:
    counts[ln] = counts.get(ln, 0) + 1
    if counts[ln] >= min_repeats:
      return True
  return False


def load_sansar_ocr_results(results_jsonl_path: str | Path) -> list[dict[str, Any]]:
  """Load Kaggle/Colab JSONL transcription rows and annotate repeat-loop warnings."""
  rows: list[dict[str, Any]] = []
  for raw in Path(results_jsonl_path).read_text(encoding="utf-8").splitlines():
    if not raw.strip():
      continue
    rec = json.loads(raw)
    rec["has_repeat_loop"] = detect_repeat_loop(str(rec.get("text") or ""))
    rows.append(rec)
  return rows


def main() -> None:
  import argparse

  ap = argparse.ArgumentParser(description="Stage and launch Kaggle or Colab Sansar OCR 2B batch jobs.")
  sub = ap.add_subparsers(dest="cmd", required=True)

  sp_stage = sub.add_parser("stage")
  sp_stage.add_argument("--doc-id", required=True)
  sp_stage.add_argument("--source", required=True, help="PDF or image path")
  sp_stage.add_argument("--pages", default="", help="Comma-separated 1-indexed PDF page numbers")
  sp_stage.add_argument("--staging-dir", required=True)
  sp_stage.add_argument("--dataset-id", default=DEFAULT_SANSAR_DATASET_ID)
  sp_stage.add_argument("--dpi", type=int, default=250)
  sp_stage.add_argument("--split-two-column", action="store_true")
  sp_stage.add_argument("--push", action="store_true")
  sp_stage.add_argument("--colab", action="store_true")
  sp_stage.add_argument("--drive-upload", action="store_true")
  sp_stage.add_argument("--drive-key", default=None)

  sp_push = sub.add_parser("push-kernel")
  sp_push.add_argument("--kernel-dir", required=True)
  sp_push.add_argument("--dataset-id", default=DEFAULT_SANSAR_DATASET_ID)
  sp_push.add_argument("--kernel-id", default=DEFAULT_SANSAR_KERNEL_ID)
  sp_push.add_argument("--machine-shape", default="NvidiaTeslaT4")
  sp_push.add_argument("--dry-run", action="store_true")

  sp_colab = sub.add_parser("package-colab")
  sp_colab.add_argument("--staging-dir", required=True)
  sp_colab.add_argument("--batch-name", default=None)
  sp_colab.add_argument("--drive-upload", action="store_true")
  sp_colab.add_argument("--drive-key", default=None)

  args = ap.parse_args()
  if args.cmd == "stage":
    page_tuple = tuple(int(p.strip()) for p in re.split(r"[,\s]+", args.pages.strip()) if p.strip())
    out = stage_sansar_ocr_dataset(
      [PdfPageTarget(doc_id=args.doc_id, source_path=args.source, pages=page_tuple)],
      args.staging_dir,
      dataset_id=args.dataset_id,
      dpi=args.dpi,
      split_two_column=args.split_two_column,
      push=args.push,
    )
    print(f"Staged Sansar OCR dataset at {out}")
    if args.colab:
      cb = prepare_colab_batch(out, batch_name=args.doc_id, drive_upload=args.drive_upload, drive_key=args.drive_key)
      print(f"Packaged Colab batch zip={cb.zip_path} nb={cb.notebook_path}")
  elif args.cmd == "push-kernel":
    kd = push_sansar_kernel(
      args.kernel_dir,
      dataset_id=args.dataset_id,
      kernel_id=args.kernel_id,
      machine_shape=args.machine_shape,
      push=not args.dry_run,
    )
    print(f"{'Staged' if args.dry_run else 'Pushed'} Sansar OCR kernel from {kd}")
  elif args.cmd == "package-colab":
    cb = prepare_colab_batch(
      args.staging_dir,
      batch_name=args.batch_name,
      drive_upload=args.drive_upload,
      drive_key=args.drive_key,
    )
    print(f"Packaged Colab batch zip={cb.zip_path} nb={cb.notebook_path}")


if __name__ == "__main__":
  main()
