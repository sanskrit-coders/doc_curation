"""Local staging, Kaggle GPU launcher, and result loader for Datalab OCR models.

Supports the two top-ranked open-weights vision OCR models from the Mahābhāṣya benchmark:
- ``surya`` (``datalab-to/surya-ocr-2``, ~0.65B, `1×T4`): #1 general multi-script Indic + English VLM
  (`3.44%` overall CER, `2.61%` pure Devanāgarī, `4.80%` inline Devanāgarī, `8.57%` Tamil, zero loops).
- ``chandra`` (``datalab-to/chandra-ocr-2``, ~5.3B, `2×T4`): #1 when Roman IAST diacritics + Devanāgarī
  + complex layout all matter (`2.32%` pure Devanāgarī, `4.07%` mixed, `85%` IAST recall).

Runs unattended on Kaggle GPUs (trying ``vllm`` first for fast ``qwen3_5`` throughput and falling back
to HuggingFace ``transformers>=5.18`` with automatic first-pass bbox/block-repeat deduplication).
All heavy PDF/image dependencies (``pymupdf``, ``PIL``, ``bs4``) are imported lazily inside functions.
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
from .remote_jobs.infer_datalab_ocr import (
  DEFAULT_RESULTS_NAME,
  blocks_to_text,
  default_prompt_for_model,
  parse_datalab_html,
)

MODEL_PRESETS: dict[str, str] = {
  "surya": "datalab-to/surya-ocr-2",
  "surya-ocr-2": "datalab-to/surya-ocr-2",
  "chandra": "datalab-to/chandra-ocr-2",
  "chandra-ocr-2": "datalab-to/chandra-ocr-2",
}

DEFAULT_DATALAB_MODEL = "datalab-to/surya-ocr-2"
DEFAULT_DATALAB_DATASET_ID = "vishvasvasuki/datalab-ocr-batch"
DEFAULT_DATALAB_KERNEL_ID = "vishvasvasuki/datalab-ocr-infer"
DEFAULT_MAX_PIXELS = 1_800_000
DEFAULT_MAX_NEW_TOKENS = 3072
REMOTE_JOBS_DIR = Path(__file__).resolve().parent / "remote_jobs"


def resolve_model_id(model: str) -> str:
  key = (model or "surya").strip().lower()
  return MODEL_PRESETS.get(key, model)


def stage_datalab_ocr_dataset(
  targets: Sequence[PdfPageTarget | dict[str, Any] | str | Path],
  staging_dir: str | Path,
  dataset_id: str = DEFAULT_DATALAB_DATASET_ID,
  *,
  model: str = "surya",
  backend: str = "auto",
  dpi: int = 250,
  split_two_column: bool = False,
  max_pixels: int = DEFAULT_MAX_PIXELS,
  max_new_tokens: int = DEFAULT_MAX_NEW_TOKENS,
  max_model_len: int = 8192,
  push: bool = False,
  wait_ready: bool = True,
  version_msg: str = "Stage scan pages for Datalab Vision OCR",
) -> Path:
  """Render targeted PDF pages or images into a Kaggle dataset for ``surya-ocr-2`` / ``chandra-ocr-2``."""
  from PIL import Image

  model_id = resolve_model_id(model)
  st = Path(staging_dir)
  if st.exists():
    shutil.rmtree(st)
  (st / "pages").mkdir(parents=True)

  items: list[dict[str, Any]] = []

  def _save_page(im_rgb, page_id: str, doc_id: str, page_num: int | None, side: str) -> None:
    w, h = im_rgb.size
    if w * h > max_pixels:
      sc = (max_pixels / float(w * h)) ** 0.5
      nw = max(32, int(round(w * sc / 32)) * 32)
      nh = max(32, int(round(h * sc / 32)) * 32)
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
      from doc_curation.md.content_processor.ocr_helper import split_two_column_image

      left_im, right_im = split_two_column_image(im_rgb)
      _save_page(left_im, f"{base_id}_L", doc_id, page_num, "left")
      _save_page(right_im, f"{base_id}_R", doc_id, page_num, "right")
    else:
      _save_page(im_rgb, base_id, doc_id, page_num, "full")

  manifest = {
    "model_id": model_id,
    "backend": backend,
    "max_pixels": max_pixels,
    "max_new_tokens": max_new_tokens,
    "max_model_len": max_model_len,
    "prompt": default_prompt_for_model(model_id),
    "items": items,
  }
  (st / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
  write_dataset_metadata(st, dataset_id)

  if push:
    upsert_kaggle_dataset(st, dataset_id, version_msg, wait_ready=wait_ready)
  return st


def push_datalab_kernel(
  kernel_stage_dir: str | Path,
  *,
  dataset_id: str = DEFAULT_DATALAB_DATASET_ID,
  kernel_id: str = DEFAULT_DATALAB_KERNEL_ID,
  machine_shape: str = "NvidiaTeslaT4",
  push: bool = True,
) -> Path:
  """Stage ``infer_datalab_ocr.py`` + ``kernel-metadata.json`` and optionally push to Kaggle."""
  return stage_kaggle_kernel(
    kernel_stage_dir,
    code_src=REMOTE_JOBS_DIR / "infer_datalab_ocr.py",
    metadata_template=REMOTE_JOBS_DIR / "datalab-ocr-kernel-metadata.json",
    dataset_id=dataset_id,
    kernel_id=kernel_id,
    machine_shape=machine_shape,
    push=push,
  )


def load_datalab_ocr_results(
  results_jsonl_path: str | Path,
  *,
  skip_headers_footers: bool = True,
) -> list[dict[str, Any]]:
  """Load ``datalab_ocr_results.jsonl`` with optional header/footer stripping & loop reparsing."""
  rows: list[dict[str, Any]] = []
  for raw in Path(results_jsonl_path).read_text(encoding="utf-8").splitlines():
    if not raw.strip():
      continue
    rec = json.loads(raw)
    if rec.get("status") == "ok":
      blocks = rec.get("blocks")
      if not blocks and rec.get("raw_html"):
        blocks, wrapped = parse_datalab_html(rec["raw_html"])
        rec["blocks"] = blocks
        rec["wrapped_loop"] = wrapped
      if blocks:
        rec["clean_text"] = blocks_to_text(blocks, skip_headers_footers=skip_headers_footers)
      else:
        rec["clean_text"] = str(rec.get("text") or "").strip()
    rows.append(rec)
  return rows


def export_results_to_markdown(
  results_jsonl_path: str | Path,
  dest_md: str | Path,
  *,
  title: str | None = None,
  skip_headers_footers: bool = True,
  include_page_markers: bool = True,
) -> Path:
  """Write OCR results to a clean Markdown file with optional ``[[Pnnn]]`` markers."""
  rows = load_datalab_ocr_results(results_jsonl_path, skip_headers_footers=skip_headers_footers)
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
    if txt:
      parts.append(txt)
  dest = Path(dest_md)
  dest.parent.mkdir(parents=True, exist_ok=True)
  dest.write_text("\n\n".join(parts) + "\n", encoding="utf-8")
  return dest


def _parse_pages_arg(spec: str | None) -> tuple[int, ...]:
  if not spec:
    return ()
  out: list[int] = []
  for part in spec.split(","):
    part = part.strip()
    if not part:
      continue
    m = re.match(r"^(\d+)\s*-\s*(\d+)$", part)
    if m:
      lo, hi = int(m.group(1)), int(m.group(2))
      out.extend(range(lo, hi + 1))
    else:
      out.append(int(part))
  return tuple(out)


def _build_cli():
  import argparse

  ap = argparse.ArgumentParser(description="Stage & run Datalab surya-ocr-2 / chandra-ocr-2 on Kaggle.")
  sub = ap.add_subparsers(dest="cmd", required=True)

  p_st = sub.add_parser("stage", help="Render PDF pages/images and optionally push Kaggle dataset.")
  p_st.add_argument("--doc-id", required=True)
  p_st.add_argument("--source", required=True)
  p_st.add_argument("--pages", default=None, help="1-indexed pages/ranges, e.g. 12,15-30")
  p_st.add_argument("--model", default="surya", help="surya | chandra | HF model id")
  p_st.add_argument("--backend", default="auto", choices=["auto", "vllm", "hf"])
  p_st.add_argument("--dpi", type=int, default=250)
  p_st.add_argument("--split-two-column", action="store_true")
  p_st.add_argument("--staging-dir", required=True)
  p_st.add_argument("--dataset-id", default=DEFAULT_DATALAB_DATASET_ID)
  p_st.add_argument("--push", action="store_true")

  p_k = sub.add_parser("push-kernel", help="Stage and push the Kaggle GPU kernel.")
  p_k.add_argument("--kernel-dir", required=True)
  p_k.add_argument("--dataset-id", default=DEFAULT_DATALAB_DATASET_ID)
  p_k.add_argument("--kernel-id", default=DEFAULT_DATALAB_KERNEL_ID)
  p_k.add_argument("--machine-shape", default="NvidiaTeslaT4")
  p_k.add_argument("--dry-run", action="store_true")

  p_ex = sub.add_parser("export", help="Export datalab_ocr_results.jsonl to clean Markdown.")
  p_ex.add_argument("--jsonl", required=True)
  p_ex.add_argument("--dest", required=True)
  p_ex.add_argument("--title", default=None)
  p_ex.add_argument("--keep-headers", action="store_true")
  return ap


def main(argv: Sequence[str] | None = None) -> int:
  args = _build_cli().parse_args(argv)
  if args.cmd == "stage":
    tgt = PdfPageTarget(doc_id=args.doc_id, source_path=args.source, pages=_parse_pages_arg(args.pages))
    stage_datalab_ocr_dataset(
      [tgt],
      args.staging_dir,
      dataset_id=args.dataset_id,
      model=args.model,
      backend=args.backend,
      dpi=args.dpi,
      split_two_column=args.split_two_column,
      push=args.push,
    )
    return 0
  if args.cmd == "push-kernel":
    push_datalab_kernel(
      args.kernel_dir,
      dataset_id=args.dataset_id,
      kernel_id=args.kernel_id,
      machine_shape=args.machine_shape,
      push=not args.dry_run,
    )
    return 0
  if args.cmd == "export":
    export_results_to_markdown(
      args.jsonl,
      args.dest,
      title=args.title,
      skip_headers_footers=not args.keep_headers,
    )
    return 0
  return 1


if __name__ == "__main__":
  raise SystemExit(main())
