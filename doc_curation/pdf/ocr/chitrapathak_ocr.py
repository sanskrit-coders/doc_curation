"""Local staging, Kaggle GPU launcher (batch or unattended interactive), and loader for Chitrapathak-2 OCR.

``krutrim-ai-labs/Chitrapathak-2`` (3B, Qwen2.5-VL Indic SFT) is the #1 measured
open-weights multi-script OCR model across our 15-page benchmark (``3.62%`` All15,
``2.34%`` pure Deva, ``2.17%`` inline Deva, ``2.86%`` Tamil, ``2.96%`` Kannada,
``7.94%`` Telugu, ``3.64%`` Kane, zero loops, ~109 s/pg on T4).

Supports both standard Kaggle batch pushes (:func:`push_chitrapathak_kernel`) and
unattended Kaggle interactive T4 sessions (:func:`run_chitrapathak_interactive`,
via :func:`doc_curation.remote_jobs.run_on_kaggle_interactive`, bypassing stuck
Kaggle batch queues). All heavy PDF/image dependencies stay lazily imported.
"""
from __future__ import annotations

import json
import re
import shutil
from pathlib import Path
from typing import Any, Sequence

from .kaggle_common import (
  PdfPageTarget,
  iter_target_images,
  stage_kaggle_kernel,
  upsert_kaggle_dataset,
  write_dataset_metadata,
)
from .remote_jobs.infer_chitrapathak_ocr import (
  DEFAULT_MAX_NEW_TOKENS,
  DEFAULT_MAX_PIXELS,
  DEFAULT_MODEL_ID,
  DEFAULT_PROMPT,
  DEFAULT_RESULTS_NAME,
  clean_ocr_text,
  has_repeat_loop,
)

DEFAULT_CHITRAPATHAK_MODEL = DEFAULT_MODEL_ID
DEFAULT_CHITRAPATHAK_DATASET_ID = "vishvasvasuki/chitrapathak-ocr-batch"
DEFAULT_CHITRAPATHAK_KERNEL_ID = "vishvasvasuki/chitrapathak-ocr-infer"
REMOTE_JOBS_DIR = Path(__file__).resolve().parent / "remote_jobs"


def stage_chitrapathak_ocr_dataset(
  targets: Sequence[PdfPageTarget | dict[str, Any] | str | Path],
  staging_dir: str | Path,
  dataset_id: str = DEFAULT_CHITRAPATHAK_DATASET_ID,
  *,
  model_id: str = DEFAULT_CHITRAPATHAK_MODEL,
  prompt: str = DEFAULT_PROMPT,
  dpi: int = 220,
  split_two_column: bool = False,
  max_pixels: int = DEFAULT_MAX_PIXELS,
  max_new_tokens: int = DEFAULT_MAX_NEW_TOKENS,
  push: bool = False,
  wait_ready: bool = True,
  version_msg: str = "Stage scan pages for Chitrapathak-2 Vision OCR",
) -> Path:
  """Render targeted PDF pages or images into a Kaggle dataset for ``Chitrapathak-2``."""
  from PIL import Image

  st = Path(staging_dir)
  if st.exists():
    shutil.rmtree(st)
  (st / "pages").mkdir(parents=True)

  items: list[dict[str, Any]] = []

  def _save_page(im_rgb, page_id: str, doc_id: str, page_num: int | None, side: str) -> None:
    w, h = im_rgb.size
    if w * h > max_pixels:
      sc = (max_pixels / float(w * h)) ** 0.5
      nw = max(28, int(round(w * sc / 28)) * 28)
      nh = max(28, int(round(h * sc / 28)) * 28)
      im_rgb = im_rgb.resize((nw, nh), Image.Resampling.LANCZOS)
    rel = Path("pages") / f"{page_id}.jpg"
    dest = st / rel
    dest.parent.mkdir(parents=True, exist_ok=True)
    im_rgb.save(dest, format="JPEG", quality=92)
    items.append({
      "page_id": page_id,
      "doc_id": doc_id,
      "page": page_num,
      "side": side,
      "image_rel": str(rel),
    })

  for base_id, doc_id, page_num, im_rgb in iter_target_images(targets, dpi=dpi):
    if split_two_column:
      from md_curation.content_processor.ocr_helper import split_two_column_image

      left_im, right_im = split_two_column_image(im_rgb)
      _save_page(left_im, f"{base_id}_L", doc_id, page_num, "left")
      _save_page(right_im, f"{base_id}_R", doc_id, page_num, "right")
    else:
      _save_page(im_rgb, base_id, doc_id, page_num, "full")

  manifest = {
    "model_id": model_id,
    "prompt": prompt,
    "max_pixels": max_pixels,
    "max_new_tokens": max_new_tokens,
    "items": items,
  }
  (st / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
  write_dataset_metadata(st, dataset_id)

  if push:
    upsert_kaggle_dataset(st, dataset_id, version_msg, wait_ready=wait_ready)
  return st


def push_chitrapathak_kernel(
  kernel_stage_dir: str | Path,
  *,
  dataset_id: str = DEFAULT_CHITRAPATHAK_DATASET_ID,
  kernel_id: str = DEFAULT_CHITRAPATHAK_KERNEL_ID,
  machine_shape: str = "NvidiaTeslaT4",
  push: bool = True,
) -> Path:
  """Stage ``infer_chitrapathak_ocr.py`` + ``kernel-metadata.json`` and optionally push to Kaggle."""
  return stage_kaggle_kernel(
    kernel_stage_dir,
    code_src=REMOTE_JOBS_DIR / "infer_chitrapathak_ocr.py",
    metadata_template=REMOTE_JOBS_DIR / "chitrapathak-ocr-kernel-metadata.json",
    dataset_id=dataset_id,
    kernel_id=kernel_id,
    machine_shape=machine_shape,
    push=push,
  )


def run_chitrapathak_interactive(
  out_dir: str | Path,
  *,
  kernel_id: str = DEFAULT_CHITRAPATHAK_KERNEL_ID,
  machine_shape: str = "NvidiaTeslaT4",
  poll_interval_s: float = 60.0,
  max_wait_s: float = 10800.0,
  auto_cancel: bool = True,
) -> dict[str, Any]:
  """Run ``infer_chitrapathak_ocr.py`` unattended on a Kaggle interactive T4 session."""
  from doc_curation.remote_jobs import run_on_kaggle_interactive

  return run_on_kaggle_interactive(
    kernel_id,
    REMOTE_JOBS_DIR / "infer_chitrapathak_ocr.py",
    out_dir=out_dir,
    output_files=(DEFAULT_RESULTS_NAME,),
    machine_shape=machine_shape,
    poll_interval_s=poll_interval_s,
    max_wait_s=max_wait_s,
    auto_cancel=auto_cancel,
    progress_cb=lambda st: print(
      f"[chitrapathak {st['elapsed_s']}s] alive={st['alive']} files={list(st['downloaded'])}",
      flush=True,
    ),
  )


def load_chitrapathak_ocr_results(results_jsonl_path: str | Path) -> list[dict[str, Any]]:
  """Load ``chitrapathak_ocr_results.jsonl`` with normalized text and loop detection."""
  rows: list[dict[str, Any]] = []
  for raw in Path(results_jsonl_path).read_text(encoding="utf-8").splitlines():
    if not raw.strip():
      continue
    rec = json.loads(raw)
    if rec.get("status") == "ok":
      cleaned = clean_ocr_text(rec.get("text") or rec.get("raw") or "")
      rec["clean_text"] = cleaned
      rec["repeat_loop"] = bool(rec.get("repeat_loop")) or has_repeat_loop(cleaned)
    rows.append(rec)
  return rows


def unwrap_chitrapathak_page(text: str) -> str:
  """Unwrap physical line breaks and de-hyphenate split Latin/Devanagari words (Rust core)."""
  from doc_curation import _core
  return _core.pdf_ocr_chitrapathak_unwrap_page(text)


def export_results_to_markdown(
  results_jsonl_path: str | Path,
  dest_md: str | Path,
  *,
  title: str | None = None,
  include_page_markers: bool = True,
  flag_repeat_loops: bool = True,
  unwrap_lines: bool = True,
) -> Path:
  """Write Chitrapathak-2 OCR results to Markdown with optional ``[[Pnnn]]`` markers."""
  rows = load_chitrapathak_ocr_results(results_jsonl_path)
  parts: list[str] = []
  if title:
    parts.append(f'+++\ntitle = "{title}"\n+++')
  for r in rows:
    if r.get("status") != "ok":
      continue
    pno = r.get("page")
    if include_page_markers and pno is not None:
      parts.append(f"[[P{int(pno):03d}]]")
    txt = str(r.get("clean_text") or "").strip()
    if unwrap_lines and txt:
      txt = unwrap_chitrapathak_page(txt)
    if flag_repeat_loops and r.get("repeat_loop"):
      txt = f"<!-- REPEAT_LOOP -->\n{txt}"
    if txt:
      parts.append(txt)
  dest = Path(dest_md)
  dest.parent.mkdir(parents=True, exist_ok=True)
  dest.write_text("\n\n".join(parts) + "\n", encoding="utf-8")
  return dest


def _parse_pages_arg(spec: str | None) -> tuple[int, ...]:
  from doc_curation import _core
  return tuple(_core.pdf_ocr_chitrapathak_parse_pages_arg(spec))


def _build_cli():
  import argparse

  ap = argparse.ArgumentParser(description="Stage & run krutrim-ai-labs/Chitrapathak-2 OCR on Kaggle.")
  sub = ap.add_subparsers(dest="cmd", required=True)

  p_st = sub.add_parser("stage", help="Render PDF pages/images and optionally push Kaggle dataset.")
  p_st.add_argument("--doc-id", required=True)
  p_st.add_argument("--source", required=True)
  p_st.add_argument("--pages", default=None, help="1-indexed pages/ranges, e.g. 12,15-30")
  p_st.add_argument("--dpi", type=int, default=220)
  p_st.add_argument("--split-two-column", action="store_true")
  p_st.add_argument("--staging-dir", required=True)
  p_st.add_argument("--dataset-id", default=DEFAULT_CHITRAPATHAK_DATASET_ID)
  p_st.add_argument("--push", action="store_true")

  p_k = sub.add_parser("push-kernel", help="Stage and push the Kaggle GPU kernel (batch).")
  p_k.add_argument("--kernel-dir", required=True)
  p_k.add_argument("--dataset-id", default=DEFAULT_CHITRAPATHAK_DATASET_ID)
  p_k.add_argument("--kernel-id", default=DEFAULT_CHITRAPATHAK_KERNEL_ID)
  p_k.add_argument("--machine-shape", default="NvidiaTeslaT4")
  p_k.add_argument("--dry-run", action="store_true")

  p_run = sub.add_parser("run-interactive", help="Run unattended via Kaggle interactive T4 session.")
  p_run.add_argument("--out-dir", required=True)
  p_run.add_argument("--kernel-id", default=DEFAULT_CHITRAPATHAK_KERNEL_ID)
  p_run.add_argument("--machine-shape", default="NvidiaTeslaT4")
  p_run.add_argument("--poll-interval", type=float, default=60.0)
  p_run.add_argument("--max-wait", type=float, default=10800.0)

  p_ex = sub.add_parser("export", help="Export chitrapathak_ocr_results.jsonl to Markdown.")
  p_ex.add_argument("--jsonl", required=True)
  p_ex.add_argument("--dest", required=True)
  p_ex.add_argument("--title", default=None)
  p_ex.add_argument("--no-unwrap", action="store_true", help="Keep raw physical OCR line breaks.")
  return ap


def main(argv: Sequence[str] | None = None) -> int:
  args = _build_cli().parse_args(argv)
  if args.cmd == "stage":
    tgt = PdfPageTarget(doc_id=args.doc_id, source_path=args.source, pages=_parse_pages_arg(args.pages))
    stage_chitrapathak_ocr_dataset(
      [tgt],
      args.staging_dir,
      dataset_id=args.dataset_id,
      dpi=args.dpi,
      split_two_column=args.split_two_column,
      push=args.push,
    )
    return 0
  if args.cmd == "push-kernel":
    push_chitrapathak_kernel(
      args.kernel_dir,
      dataset_id=args.dataset_id,
      kernel_id=args.kernel_id,
      machine_shape=args.machine_shape,
      push=not args.dry_run,
    )
    return 0
  if args.cmd == "run-interactive":
    res = run_chitrapathak_interactive(
      args.out_dir,
      kernel_id=args.kernel_id,
      machine_shape=args.machine_shape,
      poll_interval_s=args.poll_interval,
      max_wait_s=args.max_wait,
    )
    print(json.dumps(res, indent=2))
    return 0 if res.get("completed") else 1
  if args.cmd == "export":
    export_results_to_markdown(args.jsonl, args.dest, title=args.title, unwrap_lines=not args.no_unwrap)
    return 0
  return 1


if __name__ == "__main__":
  raise SystemExit(main())
