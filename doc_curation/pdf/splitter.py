"""Split PDFs whose pages contain two photographed book pages into single-page PDFs.

Directory walking, exclusion matching, geometry prefiltering, and resumable
JSONL state/inventory bookkeeping live in Rust (`doc_curation._core`,
`src/pdf/splitter.rs`); PyMuPDF page rendering/cropping and optional process-pool
crash isolation stay in this Python shell.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor, as_completed
import json
import logging
import math
import os
import shutil
import subprocess
import sys

from doc_curation._core import (
  pdf_splitter_append_jsonl_line as _append_jsonl_line_rs,
  pdf_splitter_collect_candidate_pdfs as _collect_candidate_pdfs_rs,
  pdf_splitter_double_paths_from_inventory as _double_paths_from_inventory_rs,
  pdf_splitter_pending_paths as _pending_paths_rs,
  pdf_splitter_should_scan_rects as _should_scan_rects_rs,
  pdf_splitter_summarize_state_jsonl as _summarize_state_jsonl_rs,
)
from doc_curation.pdf import detector

logger = logging.getLogger(__name__)

BACKUP_SUFFIX = "-double"


def _clamp_cropbox_to_mediabox(new_page, crop):
  """Clamp ``crop`` into PyMuPDF's valid ``set_cropbox`` domain."""
  import pymupdf

  mb = new_page.mediabox
  if crop.x0 < mb.x0 or crop.x1 > mb.x1:
    mb = pymupdf.Rect(min(mb.x0, crop.x0), mb.y0, max(mb.x1, crop.x1), mb.y1)
    new_page.set_mediabox(mb)
    mb = new_page.mediabox
  max_y = mb.y1 - mb.y0
  while mb.y1 - max_y < mb.y0:
    max_y = math.nextafter(max_y, -math.inf)
  return pymupdf.Rect(
    max(mb.x0, min(mb.x1, crop.x0)),
    max(0.0, min(max_y, crop.y0)),
    max(mb.x0, min(mb.x1, crop.x1)),
    max(0.0, min(max_y, crop.y1)),
  )


def split_double_page_pdf(pdf_path, backup_suffix=BACKUP_SUFFIX,
                          min_double_fraction=0.5, dpi=detector.RENDER_DPI,
                          overwrite_backup=True):
  """
  Move `pdf_path` to `<name><backup_suffix>.pdf` and write a single-page-per-image
  PDF back to `pdf_path`.

  Pages that are already single-page images (e.g. the cover) are copied unchanged.
  Returns the output path, or None if the PDF does not look like a double-page scan.
  """
  pdf_path = os.path.abspath(os.path.expanduser(pdf_path))
  if not detector.is_double_page_pdf(pdf_path,
                                     min_double_fraction=min_double_fraction,
                                     dpi=dpi):
    logger.info("Not a double-page scan, leaving unchanged: %s", pdf_path)
    return None

  backup_path = f"{os.path.splitext(pdf_path)[0]}{backup_suffix}.pdf"
  if os.path.exists(backup_path) and not overwrite_backup:
    raise FileExistsError(f"Backup already exists: {backup_path}")

  temp_path = f"{pdf_path}.single.tmp.pdf"
  if os.path.exists(temp_path):
    os.remove(temp_path)

  try:
    import pymupdf

    with pymupdf.open(pdf_path) as source, pymupdf.open() as output:
      for page in source:
        image = detector.render_page_gray(page, dpi=dpi)
        layout = detector.detect_double_page_layout(image)
        if not layout.is_double_page:
          output.insert_pdf(source, from_page=page.number, to_page=page.number)
          continue

        for left_half in (True, False):
          output.insert_pdf(source, from_page=page.number, to_page=page.number)
          new_page = output[-1]
          new_page.set_rotation((page.rotation + layout.rotation) % 360)
          rect = new_page.rect
          split_x = rect.x0 + rect.width * layout.gutter
          if left_half:
            crop = pymupdf.Rect(rect.x0, rect.y0, split_x, rect.y1)
          else:
            crop = pymupdf.Rect(split_x, rect.y0, rect.x1, rect.y1)
          crop = crop * new_page.derotation_matrix
          crop = pymupdf.Rect(
            crop.x0 + new_page.cropbox.x0, crop.y0 + new_page.cropbox.y0,
            crop.x1 + new_page.cropbox.x0, crop.y1 + new_page.cropbox.y0,
          )
          new_page.set_cropbox(_clamp_cropbox_to_mediabox(new_page, crop))

      output.set_metadata(source.metadata)
      # garbage=4 deduplicates identical image XObjects duplicated across left/right halves.
      output.save(temp_path, garbage=4, deflate=True)

    shutil.move(pdf_path, backup_path)
    os.replace(temp_path, pdf_path)
  finally:
    if os.path.exists(temp_path):
      os.remove(temp_path)

  logger.info("Split %s into single pages; original saved as %s",
              pdf_path, backup_path)
  return pdf_path


def inspect_pdf_spread(pdf_path, sample_size=20, min_double_fraction=0.5,
                       dpi=detector.RENDER_DPI,
                       min_half_content=detector.MIN_HALF_CONTENT,
                       min_aspect_ratio=detector.MIN_ASPECT_RATIO):
  """Inspect a single PDF with geometry prefilter + Rust layout detector."""
  import pymupdf

  try:
    with pymupdf.open(pdf_path) as doc:
      total = len(doc)
      if total == 0:
        return {"path": pdf_path, "status": "empty", "pages": 0, "is_double": False}
      indices = detector._sample_page_indices(total, sample_size)
      rects = [(float(doc[i].rect.width), float(doc[i].rect.height)) for i in indices]
      if not _should_scan_rects_rs(rects, float(min_aspect_ratio)):
        return {"path": pdf_path, "status": "portrait_only", "pages": total, "is_double": False}
      double_pages = []
      first_rot = None
      first_gutter = None
      for i in indices:
        image = detector.render_page_gray(doc[i], dpi=dpi)
        layout = detector.detect_double_page_layout(
          image, min_half_content=min_half_content, min_aspect_ratio=min_aspect_ratio
        )
        if layout.is_double_page:
          double_pages.append(i + 1)
          if first_rot is None:
            first_rot = layout.rotation
            first_gutter = round(layout.gutter, 4)
      fraction = len(double_pages) / len(indices) if indices else 0.0
      return {
        "path": pdf_path,
        "status": "candidate",
        "pages": total,
        "sampled": len(indices),
        "landscape_sampled": sum(1 for w, h in rects if w >= h * min_aspect_ratio),
        "double_pages": double_pages,
        "fraction": round(fraction, 3),
        "is_double": fraction >= min_double_fraction,
        "rotation": first_rot,
        "gutter": first_gutter,
        "size_bytes": os.path.getsize(pdf_path),
      }
  except Exception as exc:  # noqa: BLE001
    return {"path": pdf_path, "status": "error", "error": f"{type(exc).__name__}: {exc}", "is_double": False}


def _inventory_worker(kwargs):
  return inspect_pdf_spread(**kwargs)


def _isolated_inventory_one(path, sample_size, min_double_fraction, dpi, min_aspect_ratio):
  code = (
    "import json, sys; from doc_curation.pdf.splitter import inspect_pdf_spread; "
    "print(json.dumps(inspect_pdf_spread(sys.argv[1], sample_size=int(sys.argv[2]), "
    "min_double_fraction=float(sys.argv[3]), dpi=int(sys.argv[4]), "
    "min_aspect_ratio=float(sys.argv[5])), ensure_ascii=False))"
  )
  try:
    cp = subprocess.run(
      [sys.executable, "-c", code, path, str(sample_size), str(min_double_fraction), str(dpi), str(min_aspect_ratio)],
      capture_output=True, text=True, timeout=180,
    )
    if cp.returncode == 0:
      return json.loads(cp.stdout.strip().splitlines()[-1])
    return {"path": path, "status": "error", "error": f"child exit {cp.returncode}: {cp.stderr[-200:]}", "is_double": False}
  except subprocess.TimeoutExpired:
    return {"path": path, "status": "error", "error": "child timeout 180s", "is_double": False}


def inventory_double_page_pdfs(dir_path, *, sample_size=20, min_double_fraction=0.5,
                               dpi=detector.RENDER_DPI, min_aspect_ratio=detector.MIN_ASPECT_RATIO,
                               recursive=True, backup_suffix=BACKUP_SUFFIX,
                               exclude_dirs=(), workers=2, chunk_size=200,
                               state_jsonl=None, retry_errors=False):
  """Inventory a directory tree for two-up spread PDFs, resumable via JSONL.

  Uses Rust directory discovery, geometry prefilter, and JSONL state
  bookkeeping; falls back to isolated child subprocesses if a pool worker
  crashes on a malformed PDF (e.g. SIGBUS inside MuPDF).
  """
  dir_abs = os.path.abspath(os.path.expanduser(str(dir_path)))
  candidates = _collect_candidate_pdfs_rs(dir_abs, bool(recursive), backup_suffix or "", list(exclude_dirs))
  todo = _pending_paths_rs(candidates, str(state_jsonl) if state_jsonl else None, bool(retry_errors))
  state_str = os.path.expanduser(str(state_jsonl)) if state_jsonl else None

  recorded = []
  def _record(rec):
    recorded.append(rec)
    if state_str:
      _append_jsonl_line_rs(state_str, json.dumps(rec, ensure_ascii=False))

  seen_now = set()
  for start in range(0, len(todo), max(1, int(chunk_size))):
    chunk = todo[start : start + max(1, int(chunk_size))]
    if workers <= 1 or len(chunk) <= 1:
      for p in chunk:
        rec = inspect_pdf_spread(p, sample_size=sample_size, min_double_fraction=min_double_fraction, dpi=dpi, min_aspect_ratio=min_aspect_ratio)
        seen_now.add(p)
        _record(rec)
      continue
    try:
      with ProcessPoolExecutor(max_workers=workers) as pool:
        futs = {
          pool.submit(_inventory_worker, {
            "pdf_path": p, "sample_size": sample_size,
            "min_double_fraction": min_double_fraction, "dpi": dpi,
            "min_aspect_ratio": min_aspect_ratio,
          }): p
          for p in chunk
        }
        for fut in as_completed(futs):
          rec = fut.result()
          seen_now.add(rec["path"])
          _record(rec)
    except Exception:  # noqa: BLE001 - BrokenProcessPool: isolate per-file subprocesses
      for p in chunk:
        if p in seen_now:
          continue
        rec = _isolated_inventory_one(p, sample_size, min_double_fraction, dpi, min_aspect_ratio)
        seen_now.add(p)
        _record(rec)

  if state_str:
    return _summarize_state_jsonl_rs(state_str)
  return {
    "scanned": len(recorded),
    "doubles_count": sum(1 for r in recorded if r.get("is_double")),
    "results": recorded,
  }


def _split_one_with_record(pdf_path, backup_suffix=BACKUP_SUFFIX,
                           min_double_fraction=0.5, dpi=detector.RENDER_DPI,
                           overwrite_backup=False):
  import pymupdf

  size_before = os.path.getsize(pdf_path)
  with pymupdf.open(pdf_path) as d:
    pages_before = len(d)
  backup_path = f"{os.path.splitext(pdf_path)[0]}{backup_suffix}.pdf"
  try:
    out = split_double_page_pdf(
      pdf_path, backup_suffix=backup_suffix,
      min_double_fraction=min_double_fraction, dpi=dpi,
      overwrite_backup=overwrite_backup,
    )
  except FileExistsError:
    return {"path": pdf_path, "status": "skipped_backup_exists", "pages_before": pages_before, "size_before": size_before, "backup": backup_path}
  except Exception as exc:  # noqa: BLE001
    return {"path": pdf_path, "status": "error", "pages_before": pages_before, "size_before": size_before, "error": f"{type(exc).__name__}: {exc}"}
  if out is None:
    return {"path": pdf_path, "status": "skipped_not_double", "pages_before": pages_before, "size_before": size_before}
  with pymupdf.open(pdf_path) as d:
    pages_after = len(d)
  return {
    "path": pdf_path, "status": "split",
    "pages_before": pages_before, "pages_after": pages_after,
    "size_before": size_before, "size_after": os.path.getsize(pdf_path),
    "backup": backup_path,
  }


def _split_worker(kwargs):
  return _split_one_with_record(**kwargs)


def split_all_double_page_pdfs(dir_path, backup_suffix=BACKUP_SUFFIX,
                               recursive=True, min_double_fraction=0.5,
                               dpi=detector.RENDER_DPI,
                               overwrite_backup=False,
                               *,
                               exclude_dirs=(),
                               workers=1,
                               state_jsonl=None,
                               inventory_jsonl=None,
                               retry_errors=True):
  """Detect and split all double-page PDFs under ``dir_path``.

  Files named with ``backup_suffix``, ``*.single.tmp.pdf``, and
  ``exclude_dirs`` are skipped via Rust directory discovery. When
  ``inventory_jsonl`` is provided, only paths flagged ``is_double`` in it
  are queued; when ``state_jsonl`` is provided, splitting is resumable.
  Returns the paths of PDFs split in this call (preserving the original
  return contract).
  """
  dir_abs = os.path.abspath(os.path.expanduser(str(dir_path)))
  if inventory_jsonl:
    candidates = _double_paths_from_inventory_rs(os.path.expanduser(str(inventory_jsonl)))
  else:
    candidates = _collect_candidate_pdfs_rs(dir_abs, bool(recursive), backup_suffix or "", list(exclude_dirs))
  todo = _pending_paths_rs(candidates, str(state_jsonl) if state_jsonl else None, bool(retry_errors))
  state_str = os.path.expanduser(str(state_jsonl)) if state_jsonl else None

  split_paths = []
  def _handle(rec):
    if state_str:
      _append_jsonl_line_rs(state_str, json.dumps(rec, ensure_ascii=False))
    if rec.get("status") == "split":
      split_paths.append(rec["path"])

  if workers <= 1 or len(todo) <= 1:
    for p in todo:
      _handle(_split_one_with_record(p, backup_suffix=backup_suffix, min_double_fraction=min_double_fraction, dpi=dpi, overwrite_backup=overwrite_backup))
  else:
    with ProcessPoolExecutor(max_workers=workers) as pool:
      futs = {
        pool.submit(_split_worker, {
          "pdf_path": p, "backup_suffix": backup_suffix,
          "min_double_fraction": min_double_fraction, "dpi": dpi,
          "overwrite_backup": overwrite_backup,
        }): p
        for p in todo
      }
      for fut in as_completed(futs):
        _handle(fut.result())

  logger.info("Split %d double-page PDFs under %s", len(split_paths), dir_abs)
  return split_paths


def _build_parser():
  parser = argparse.ArgumentParser(description="Inventory and split two-up spread PDFs")
  sub = parser.add_subparsers(dest="command", required=True)

  inv_p = sub.add_parser("inventory", help="Scan a library tree for 2-up spread PDFs (read-only)")
  inv_p.add_argument("target", help="Root directory to scan")
  inv_p.add_argument("--state-jsonl", required=True, help="Resumable inventory JSONL path")
  inv_p.add_argument("--workers", type=int, default=2)
  inv_p.add_argument("--dpi", type=int, default=detector.RENDER_DPI)
  inv_p.add_argument("--sample-size", type=int, default=20)
  inv_p.add_argument("--min-double-fraction", type=float, default=0.5)
  inv_p.add_argument("--exclude-dir", action="append", default=[])
  inv_p.add_argument("--retry-errors", action="store_true")

  sp_p = sub.add_parser("split", help="Split 2-up spread PDFs into 1-up PDFs")
  sp_p.add_argument("target", help="PDF file or directory path")
  sp_p.add_argument("--backup-suffix", default=BACKUP_SUFFIX)
  sp_p.add_argument("--dpi", type=int, default=detector.RENDER_DPI)
  sp_p.add_argument("--min-double-fraction", type=float, default=0.5)
  sp_p.add_argument("--workers", type=int, default=1)
  sp_p.add_argument("--state-jsonl", default=None)
  sp_p.add_argument("--inventory-jsonl", default=None)
  sp_p.add_argument("--exclude-dir", action="append", default=[])
  sp_p.add_argument("--overwrite-backup", action="store_true")
  return parser


def main(argv=None):
  parser = _build_parser()
  args = parser.parse_args(argv)
  if args.command == "inventory":
    summary = inventory_double_page_pdfs(
      args.target,
      sample_size=args.sample_size,
      min_double_fraction=args.min_double_fraction,
      dpi=args.dpi,
      exclude_dirs=args.exclude_dir,
      workers=args.workers,
      state_jsonl=args.state_jsonl,
      retry_errors=args.retry_errors,
    )
    print(json.dumps(summary, indent=2))
    return 0

  target = os.path.abspath(os.path.expanduser(args.target))
  if os.path.isfile(target):
    out = split_double_page_pdf(
      target,
      backup_suffix=args.backup_suffix,
      min_double_fraction=args.min_double_fraction,
      dpi=args.dpi,
      overwrite_backup=args.overwrite_backup,
    )
    print(json.dumps({"split": [out] if out else []}, indent=2))
  else:
    split_paths = split_all_double_page_pdfs(
      target,
      backup_suffix=args.backup_suffix,
      min_double_fraction=args.min_double_fraction,
      dpi=args.dpi,
      overwrite_backup=args.overwrite_backup,
      exclude_dirs=args.exclude_dir,
      workers=args.workers,
      state_jsonl=args.state_jsonl,
      inventory_jsonl=args.inventory_jsonl,
    )
    print(json.dumps({"split_count": len(split_paths)}, indent=2))
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
