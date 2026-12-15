"""OCR-safe selective PDF downsizing and duplicate/obsolete scan cleanup.

Heavy imaging/PDF dependencies (``pymupdf``, ``PIL``, ``numpy``) are imported
lazily inside functions so package imports stay lightweight in bare CI.
"""

from __future__ import annotations

import argparse
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor, as_completed
import hashlib
import io
import json
import logging
import os
from pathlib import Path
from typing import Any, Mapping, Sequence

logger = logging.getLogger(__name__)


def compute_sha256(path: str | os.PathLike[str], *, chunk_size: int = 1024 * 1024) -> str:
  """Stream-compute SHA-256 hex digest of a file."""
  h = hashlib.sha256()
  with open(path, "rb") as f:
    while chunk := f.read(chunk_size):
      h.update(chunk)
  return h.hexdigest()


def is_monochrome_image(
  im: Any,
  *,
  max_channel_diff_std: float = 20.0,
  max_spread_p95: float = 90.0,
) -> bool:
  """Return True if an image is effectively monochrome/sepia (no real color content)."""
  mode = getattr(im, "mode", "")
  if mode in ("1", "L"):
    return True
  import numpy as np

  rgb = im.convert("RGB") if mode != "RGB" else im
  thumb = rgb.resize((min(256, max(1, rgb.width)), min(256, max(1, rgb.height))))
  arr = np.asarray(thumb, dtype=np.float32)
  rg_std = float(np.std(arr[:, :, 0] - arr[:, :, 1]))
  bg_std = float(np.std(arr[:, :, 2] - arr[:, :, 1]))
  spread_p95 = float(np.percentile(arr.max(axis=2) - arr.min(axis=2), 95))
  from doc_curation import _core
  return _core.pdf_compressor_is_likely_monochrome_from_stats(
    max(rg_std, bg_std),
    spread_p95,
    max_channel_diff_std,
    max_spread_p95,
  )


def _sample_text_chars(doc: Any, *, max_pages: int = 12) -> int:
  n = len(doc)
  if n == 0:
    return 0
  step = max(1, n // max_pages)
  total = 0
  for idx in range(0, n, step):
    total += len(doc[idx].get_text("text").strip())
  return total


def downsize_pdf(
  pdf_path: str | os.PathLike[str],
  *,
  target_dpi: int = 300,
  jpeg_quality: int = 82,
  convert_monochrome_to_gray: bool = True,
  min_image_dim: int = 400,
  skip_efficient_jpeg_bytes: int = 550 * 1024,
  min_savings_ratio: float = 0.10,
  min_savings_bytes: int = 256 * 1024,
  dry_run: bool = False,
) -> dict[str, Any]:
  """Selectively downsize bloated scan PDFs while preserving >=300 DPI & text layers.

  - Runs lossless ``garbage=4, deflate=True`` on all PDFs.
  - Skips 1-bit line-art images, small icons (< ``min_image_dim``), and images with ``/SMask``.
  - Re-encodes lossless RGB/PNG camera photos & downsamples > ``target_dpi * 1.1`` scans to
    ``target_dpi`` (Lanczos). Converts monochrome/sepia RGB scans to ``DeviceGray`` while
    preserving genuine color illustrations in ``DeviceRGB``.
  - Skips already-compact JPEGs (<= ``target_dpi * 1.1`` and < ``skip_efficient_jpeg_bytes``).
  - Verifies output page count and text layer before atomically replacing ``pdf_path``.
  """
  import pymupdf
  from PIL import Image

  src = Path(pdf_path)
  orig_size = src.stat().st_size
  tmp_path = src.with_name(f".{src.name}.downsize.{os.getpid()}.tmp.pdf")
  if tmp_path.exists():
    tmp_path.unlink()

  recompressed_images = 0
  skipped_images = 0
  kept_color_images = 0

  doc = pymupdf.open(str(src))
  try:
    orig_pages = len(doc)
    orig_text_chars = _sample_text_chars(doc)

    # Track maximum effective DPI per image xref across pages so an image used at
    # different sizes is never under-sampled relative to its largest display size.
    xref_max_dpi: dict[int, float] = {}
    for page in doc:
      for info in page.get_image_info(xrefs=True):
        xref = int(info.get("xref") or 0)
        if not xref:
          continue
        bbox = info.get("bbox")
        w, h = int(info.get("width") or 0), int(info.get("height") or 0)
        if not (bbox and w and h):
          continue
        bw = abs(bbox[2] - bbox[0]) / 72.0
        bh = abs(bbox[3] - bbox[1]) / 72.0
        if bw > 0.05 and bh > 0.05:
          dpi = max(w / bw, h / bh)
          if dpi > xref_max_dpi.get(xref, 0.0):
            xref_max_dpi[xref] = dpi

    for xref, cur_dpi in xref_max_dpi.items():
      try:
        smask_type, smask_val = doc.xref_get_key(xref, "SMask")
        if smask_type != "null" and smask_val != "null":
          skipped_images += 1
          continue
        base = doc.extract_image(xref)
      except Exception:
        skipped_images += 1
        continue

      if not base or not base.get("image"):
        skipped_images += 1
        continue
      bpc = int(base.get("bpc") or 8)
      w = int(base.get("width") or 0)
      h = int(base.get("height") or 0)
      ext = str(base.get("ext") or "").lower()
      raw_bytes = len(base["image"])

      # Preserve crisp 1-bit scans (CCITT/JBIG2/1-bit PNG) and tiny graphics untouched
      if bpc == 1 or (w < min_image_dim and h < min_image_dim):
        skipped_images += 1
        continue

      needs_downsample = cur_dpi > target_dpi * 1.1
      is_jpeg = ext in ("jpeg", "jpg")

      try:
        im = Image.open(io.BytesIO(base["image"]))
        im.load()
      except Exception:
        skipped_images += 1
        continue

      # Already 1-bit / palette B&W image stored in multi-bit container? Keep 1-bit untouched.
      if im.mode == "1":
        skipped_images += 1
        continue

      mono = is_monochrome_image(im) if convert_monochrome_to_gray else (im.mode == "L")
      target_mode = "L" if (convert_monochrome_to_gray and mono) else "RGB"
      if target_mode == "RGB" and im.mode not in ("L", "1"):
        kept_color_images += 1

      # Skip already-efficient JPEGs at <= 330 DPI unless converting huge RGB mono scan or oversized JPEG
      if (
        is_jpeg
        and not needs_downsample
        and (im.mode == target_mode or raw_bytes < skip_efficient_jpeg_bytes)
        and raw_bytes < skip_efficient_jpeg_bytes
      ):
        skipped_images += 1
        continue

      if im.mode != target_mode:
        im = im.convert(target_mode)
      if needs_downsample:
        scale = target_dpi / cur_dpi
        new_w = max(1, int(round(im.width * scale)))
        new_h = max(1, int(round(im.height * scale)))
        im = im.resize((new_w, new_h), Image.Resampling.LANCZOS)

      buf = io.BytesIO()
      im.save(buf, format="JPEG", quality=jpeg_quality, optimize=True)
      new_jpeg = buf.getvalue()

      # Never replace an image stream if our re-encoded JPEG isn't actually smaller!
      if len(new_jpeg) >= raw_bytes * 0.92 and is_jpeg and not needs_downsample:
        skipped_images += 1
        continue

      doc.update_stream(xref, new_jpeg, compress=False)
      doc.xref_set_key(xref, "Filter", "/DCTDecode")
      doc.xref_set_key(xref, "ColorSpace", "/DeviceGray" if target_mode == "L" else "/DeviceRGB")
      doc.xref_set_key(xref, "Width", str(im.width))
      doc.xref_set_key(xref, "Height", str(im.height))
      doc.xref_set_key(xref, "BitsPerComponent", "8")
      doc.xref_set_key(xref, "DecodeParms", "null")
      doc.xref_set_key(xref, "Decode", "null")
      recompressed_images += 1

    if dry_run:
      out_bytes = len(doc.tobytes(garbage=4, deflate=True))
    else:
      doc.save(str(tmp_path), garbage=4, deflate=True)
      out_bytes = tmp_path.stat().st_size
  finally:
    doc.close()

  saved_bytes = orig_size - out_bytes
  saved_ratio = (saved_bytes / orig_size) if orig_size > 0 else 0.0
  worth_keeping = saved_bytes >= min_savings_bytes and saved_ratio >= min_savings_ratio

  status = "skipped_insignificant_savings"
  if dry_run:
    status = "would_downsize" if worth_keeping else "would_skip"
  elif worth_keeping:
    # Verify integrity on disk before replacing
    verify_doc = pymupdf.open(str(tmp_path))
    try:
      out_pages = len(verify_doc)
      out_text_chars = _sample_text_chars(verify_doc)
    finally:
      verify_doc.close()
    if out_pages != orig_pages:
      tmp_path.unlink(missing_ok=True)
      raise RuntimeError(
        f"Page count mismatch downsizing {src}: orig={orig_pages}, new={out_pages}"
      )
    if orig_text_chars > 100 and out_text_chars < int(orig_text_chars * 0.9):
      tmp_path.unlink(missing_ok=True)
      raise RuntimeError(
        f"Text layer degraded downsizing {src}: orig={orig_text_chars}, new={out_text_chars}"
      )
    st = src.stat()
    os.replace(tmp_path, src)
    try:
      os.utime(src, (st.st_atime, st.st_mtime))
    except OSError:
      pass
    status = "downsized"
  else:
    if tmp_path.exists():
      tmp_path.unlink()

  return {
    "path": str(src),
    "status": status,
    "orig_bytes": orig_size,
    "new_bytes": out_bytes if worth_keeping else orig_size,
    "saved_bytes": saved_bytes if worth_keeping else 0,
    "saved_ratio": round(saved_ratio if worth_keeping else 0.0, 4),
    "recompressed_images": recompressed_images,
    "skipped_images": skipped_images,
    "kept_color_images": kept_color_images,
  }


def repair_mislabeled_dct_streams(pdf_path: str | os.PathLike[str], *, dry_run: bool = False) -> int:
  """Unwrap zlib-compressed JPEG streams whose /Filter was set to /DCTDecode."""
  import zlib
  import pymupdf

  src = Path(os.path.expanduser(str(pdf_path)))
  tmp_path = src.with_suffix(".repair_tmp.pdf")
  doc = pymupdf.open(str(src))
  fixed = 0
  seen_xrefs: set[int] = set()
  try:
    for page in doc:
      for im in page.get_images(full=True):
        xref = im[0]
        if xref in seen_xrefs:
          continue
        seen_xrefs.add(xref)
        flt = str(doc.xref_get_key(xref, "Filter"))
        if "DCTDecode" not in flt:
          continue
        raw = doc.xref_stream_raw(xref)
        if raw[:1] == b"\x78":
          dec = zlib.decompress(raw)
          if dec[:2] == b"\xff\xd8":
            if not dry_run:
              doc.update_stream(xref, dec, compress=False)
              doc.xref_set_key(xref, "Filter", "/DCTDecode")
            fixed += 1
    if fixed and not dry_run:
      st = src.stat()
      doc.save(str(tmp_path), garbage=4, deflate=True)
      doc.close()
      with pymupdf.open(str(tmp_path)) as check:
        for pg in check:
          pg.get_pixmap(dpi=72)
      os.replace(tmp_path, src)
      try:
        os.utime(src, (st.st_atime, st.st_mtime))
      except OSError:
        pass
      return fixed
  finally:
    try:
      doc.close()
    except Exception:
      pass
    if tmp_path.exists():
      tmp_path.unlink()
  return fixed


def _downsize_worker(kwargs: dict[str, Any]) -> dict[str, Any]:
  try:
    return downsize_pdf(**kwargs)
  except Exception as exc:
    return {
      "path": str(kwargs["pdf_path"]),
      "status": "error",
      "error": str(exc),
      "orig_bytes": Path(kwargs["pdf_path"]).stat().st_size if Path(kwargs["pdf_path"]).exists() else 0,
      "new_bytes": Path(kwargs["pdf_path"]).stat().st_size if Path(kwargs["pdf_path"]).exists() else 0,
      "saved_bytes": 0,
    }


def downsize_directory(
  dir_path: str | os.PathLike[str],
  *,
  min_size_mb: float = 15.0,
  target_dpi: int = 300,
  jpeg_quality: int = 82,
  convert_monochrome_to_gray: bool = True,
  min_savings_ratio: float = 0.10,
  min_savings_bytes: int = 512 * 1024,
  workers: int = 4,
  limit: int = 0,
  state_jsonl: str | os.PathLike[str] | None = None,
  dry_run: bool = False,
  exclude_dirs: Sequence[str | os.PathLike[str]] = (),
) -> dict[str, Any]:
  """Batch-downsize large PDFs under ``dir_path`` (largest first, resumable via ``state_jsonl``).

  ``exclude_dirs`` entries are directory names (matched at any depth, e.g.
  ``"misc-science"``) or paths relative to ``dir_path`` / absolute; matching
  subtrees are not descended into.
  """
  root = Path(os.path.expanduser(str(dir_path)))
  min_bytes = int(min_size_mb * 1024 * 1024)

  exclude_names: set[str] = set()
  exclude_paths: set[Path] = set()
  for entry in exclude_dirs:
    entry_str = os.path.expanduser(str(entry)).rstrip("/")
    if not entry_str:
      continue
    entry_path = Path(entry_str)
    if entry_path.is_absolute():
      exclude_paths.add(entry_path.absolute())
    elif "/" in entry_str:
      exclude_paths.add((root / entry_path).absolute())
    else:
      exclude_names.add(entry_str)

  done_keys: set[tuple[str, int]] = set()
  state_path = Path(os.path.expanduser(str(state_jsonl))) if state_jsonl else None
  if state_path and state_path.exists():
    for line in state_path.read_text(encoding="utf-8").splitlines():
      if not line.strip():
        continue
      try:
        rec = json.loads(line)
        if rec.get("status") != "error":
          done_keys.add((str(rec["path"]), int(rec["new_bytes"])))
      except Exception:
        pass

  candidates: list[tuple[int, Path]] = []
  for dp, dirnames, fns in os.walk(root):
    dp_path = Path(dp)
    dirnames[:] = [
      d
      for d in dirnames
      if d not in exclude_names and (dp_path / d).absolute() not in exclude_paths
    ]
    for fn in fns:
      if not fn.lower().endswith(".pdf") or ".downsize." in fn:
        continue
      p = Path(dp) / fn
      try:
        sz = p.stat().st_size
      except OSError:
        continue
      if sz < min_bytes:
        continue
      if (str(p), sz) in done_keys:
        continue
      candidates.append((sz, p))

  candidates.sort(key=lambda x: x[0], reverse=True)
  if limit > 0:
    candidates = candidates[:limit]

  results: list[dict[str, Any]] = []
  tasks = [
    {
      "pdf_path": str(p),
      "target_dpi": target_dpi,
      "jpeg_quality": jpeg_quality,
      "convert_monochrome_to_gray": convert_monochrome_to_gray,
      "min_savings_ratio": min_savings_ratio,
      "min_savings_bytes": min_savings_bytes,
      "dry_run": dry_run,
    }
    for _, p in candidates
  ]

  if state_path and not dry_run:
    state_path.parent.mkdir(parents=True, exist_ok=True)

  def _record(res: dict[str, Any]) -> None:
    results.append(res)
    if state_path and not dry_run:
      with open(state_path, "a", encoding="utf-8") as sf:
        sf.write(json.dumps(res, ensure_ascii=False) + "\n")

  if workers <= 1 or len(tasks) <= 1:
    for t in tasks:
      _record(_downsize_worker(t))
  else:
    with ProcessPoolExecutor(max_workers=workers) as pool:
      futs = [pool.submit(_downsize_worker, t) for t in tasks]
      for fut in as_completed(futs):
        _record(fut.result())

  total_orig = sum(int(r.get("orig_bytes") or 0) for r in results)
  total_saved = sum(int(r.get("saved_bytes") or 0) for r in results)
  downsized_count = sum(1 for r in results if r.get("status") in ("downsized", "would_downsize"))
  error_count = sum(1 for r in results if r.get("status") == "error")
  return {
    "scanned": len(results),
    "downsized": downsized_count,
    "errors": error_count,
    "orig_bytes": total_orig,
    "saved_bytes": total_saved,
    "excluded_dirs": [str(e) for e in exclude_dirs],
    "results": results,
  }


def find_obsolete_double_pdfs(root_dir: str | os.PathLike[str]) -> list[dict[str, Any]]:
  """Find ``*-double.pdf`` / ``*_double.pdf`` backups whose split counterpart is valid."""
  import pymupdf

  root = Path(os.path.expanduser(str(root_dir)))
  items: list[dict[str, Any]] = []
  for dp, _, fns in os.walk(root):
    for fn in sorted(fns):
      low = fn.lower()
      if low.endswith("-double.pdf"):
        c_name = fn[:-len("-double.pdf")] + ".pdf"
      elif low.endswith("_double.pdf"):
        c_name = fn[:-len("_double.pdf")] + ".pdf"
      else:
        continue
      dbl = Path(dp) / fn
      cnt = Path(dp) / c_name
      if not cnt.exists():
        items.append({"double_path": str(dbl), "counterpart_path": str(cnt), "safe": False, "reason": "missing_counterpart", "size_bytes": dbl.stat().st_size})
        continue
      try:
        with pymupdf.open(str(dbl)) as d1, pymupdf.open(str(cnt)) as d2:
          n1, n2 = len(d1), len(d2)
        safe = n2 >= n1 and n2 > 0
        items.append({
          "double_path": str(dbl),
          "counterpart_path": str(cnt),
          "safe": safe,
          "reason": "ok" if safe else f"counterpart_pages_{n2}_lt_{n1}",
          "size_bytes": dbl.stat().st_size,
          "double_pages": n1,
          "counterpart_pages": n2,
        })
      except Exception as exc:
        items.append({"double_path": str(dbl), "counterpart_path": str(cnt), "safe": False, "reason": f"open_error:{exc}", "size_bytes": dbl.stat().st_size})
  return items


def _merge_url_cells(*cells: str) -> str:
  seen: list[str] = []
  for cell in cells:
    for tok in (cell or "").split():
      if tok not in seen:
        seen.append(tok)
  return " ".join(seen)


def clean_obsolete_double_pdfs(
  root_dir: str | os.PathLike[str],
  *,
  tsv_path: str | os.PathLike[str] | None = None,
  hash_archive_json: str | os.PathLike[str] | None = None,
  dry_run: bool = True,
) -> dict[str, Any]:
  """Remove verified obsolete ``*-double.pdf`` backups and keep ``map.tsv`` consistent."""
  from doc_curation.hugo_site.catalog import get_catalog_source_path, tsv_store

  items = find_obsolete_double_pdfs(root_dir)
  safe_items = [x for x in items if x["safe"]]

  deleted_hashes: dict[str, str] = {}
  if not dry_run and hash_archive_json:
    hpath = Path(os.path.expanduser(str(hash_archive_json)))
    if hpath.exists():
      deleted_hashes = json.loads(hpath.read_text(encoding="utf-8"))

  tsv_migrated = 0
  tsv_merged = 0
  if tsv_path is not None:
    tpath = Path(os.path.expanduser(str(tsv_path)))
    data = tsv_store.read_tsv(tpath)
    rows = data["rows"]
    by_sp = {str(r["source_path"]): r for r in rows}
    to_remove: set[str] = set()
    for item in safe_items:
      sp_dbl = get_catalog_source_path(item["double_path"])
      sp_cnt = get_catalog_source_path(item["counterpart_path"])
      r_dbl = by_sp.get(sp_dbl)
      if not r_dbl:
        continue
      r_cnt = by_sp.get(sp_cnt)
      if r_cnt is None:
        r_dbl["source_path"] = sp_cnt
        by_sp[sp_cnt] = r_dbl
        tsv_migrated += 1
      else:
        r_cnt["archive_urls"] = _merge_url_cells(r_cnt.get("archive_urls", ""), r_dbl.get("archive_urls", ""))
        r_cnt["site_path"] = _merge_url_cells(r_cnt.get("site_path", ""), r_dbl.get("site_path", ""))
        if not r_cnt.get("map_source") and r_dbl.get("map_source"):
          r_cnt["map_source"] = r_dbl["map_source"]
        to_remove.add(sp_dbl)
        tsv_merged += 1
    if not dry_run and (tsv_migrated or tsv_merged):
      kept_rows = [r for r in rows if str(r["source_path"]) not in to_remove]
      tsv_store.write_tsv(kept_rows, tsv_path=tpath)

  removed_count = 0
  removed_bytes = 0
  for item in safe_items:
    p = Path(item["double_path"])
    if not dry_run:
      if hash_archive_json:
        deleted_hashes[compute_sha256(p)] = item["counterpart_path"]
      p.unlink()
    removed_count += 1
    removed_bytes += int(item["size_bytes"])

  if not dry_run and hash_archive_json:
    hpath = Path(os.path.expanduser(str(hash_archive_json)))
    hpath.parent.mkdir(parents=True, exist_ok=True)
    hpath.write_text(json.dumps(deleted_hashes, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

  return {
    "total_double": len(items),
    "safe_removed": removed_count,
    "skipped": len(items) - len(safe_items),
    "removed_bytes": removed_bytes,
    "tsv_migrated": tsv_migrated,
    "tsv_merged": tsv_merged,
    "dry_run": dry_run,
  }


def find_exact_duplicate_pdfs(
  root_dir: str | os.PathLike[str],
  *,
  min_size_bytes: int = 100 * 1024,
) -> list[dict[str, Any]]:
  """Group byte-identical PDFs under ``root_dir`` using size prefiltering + SHA-256."""
  root = Path(os.path.expanduser(str(root_dir)))
  by_size: dict[int, list[Path]] = defaultdict(list)
  for dp, _, fns in os.walk(root):
    for fn in fns:
      if not fn.lower().endswith(".pdf"):
        continue
      p = Path(dp) / fn
      try:
        sz = p.stat().st_size
      except OSError:
        continue
      if sz >= min_size_bytes:
        by_size[sz].append(p)

  groups: list[dict[str, Any]] = []
  for sz, paths in by_size.items():
    if len(paths) < 2:
      continue
    by_hash: dict[str, list[str]] = defaultdict(list)
    for p in sorted(paths):
      by_hash[compute_sha256(p)].append(str(p))
    for digest, gpaths in by_hash.items():
      if len(gpaths) > 1:
        groups.append({
          "sha256": digest,
          "size_bytes": sz,
          "wasted_bytes": sz * (len(gpaths) - 1),
          "paths": gpaths,
        })
  groups.sort(key=lambda g: g["wasted_bytes"], reverse=True)
  return groups


def _build_parser() -> argparse.ArgumentParser:
  parser = argparse.ArgumentParser(description="OCR-safe PDF downsizing and duplicate-scan cleanup")
  sub = parser.add_subparsers(dest="command", required=True)

  ds_p = sub.add_parser("downsize", help="Selectively downsize a PDF file or directory")
  ds_p.add_argument("target", help="PDF file or directory path")
  ds_p.add_argument("--min-size-mb", type=float, default=15.0)
  ds_p.add_argument("--target-dpi", type=int, default=300)
  ds_p.add_argument("--quality", type=int, default=82)
  ds_p.add_argument("--keep-color", action="store_true", help="Do not convert monochrome RGB scans to gray")
  ds_p.add_argument("--workers", type=int, default=4)
  ds_p.add_argument("--limit", type=int, default=0)
  ds_p.add_argument("--state-jsonl", default=None)
  ds_p.add_argument("--dry-run", action="store_true")
  ds_p.add_argument(
    "--exclude-dir",
    action="append",
    default=[],
    help="Directory name (any depth) or path under target to skip; repeatable",
  )

  cd_p = sub.add_parser("clean-doubles", help="Remove verified obsolete *-double.pdf backups")
  cd_p.add_argument("root", help="granthasangrahaH root directory")
  cd_p.add_argument("--tsv-path", default=None, help="Optional map.tsv path to migrate/merge")
  cd_p.add_argument("--hash-archive", default=None, help="Optional JSON file to record deleted SHA-256s")
  cd_p.add_argument("--dry-run", action="store_true")

  fd_p = sub.add_parser("find-dups", help="Find exact SHA-256 duplicate PDFs")
  fd_p.add_argument("root", help="Root directory to scan")
  fd_p.add_argument("--min-size-kb", type=int, default=100)
  return parser


def main(argv: Sequence[str] | None = None) -> int:
  parser = _build_parser()
  args = parser.parse_args(argv)

  if args.command == "downsize":
    t = Path(os.path.expanduser(args.target))
    if t.is_file():
      res = downsize_pdf(
        t,
        target_dpi=args.target_dpi,
        jpeg_quality=args.quality,
        convert_monochrome_to_gray=not args.keep_color,
        dry_run=args.dry_run,
      )
    else:
      res = downsize_directory(
        t,
        min_size_mb=args.min_size_mb,
        target_dpi=args.target_dpi,
        jpeg_quality=args.quality,
        convert_monochrome_to_gray=not args.keep_color,
        workers=args.workers,
        limit=args.limit,
        state_jsonl=args.state_jsonl,
        dry_run=args.dry_run,
        exclude_dirs=args.exclude_dir,
      )
    print(json.dumps({k: v for k, v in res.items() if k != "results"}, indent=2))
    return 0

  if args.command == "clean-doubles":
    res = clean_obsolete_double_pdfs(
      args.root,
      tsv_path=args.tsv_path,
      hash_archive_json=args.hash_archive,
      dry_run=args.dry_run,
    )
    print(json.dumps(res, indent=2))
    return 0

  if args.command == "find-dups":
    groups = find_exact_duplicate_pdfs(args.root, min_size_bytes=args.min_size_kb * 1024)
    wasted = sum(g["wasted_bytes"] for g in groups)
    print(f"Found {len(groups)} duplicate groups ({wasted / (1024**3):.2f} GiB wasted):")
    for g in groups[:50]:
      print(f"  {g['size_bytes'] / (1024**2):7.1f} MiB x{len(g['paths'])}: {g['paths']}")
    return 0

  return 1


if __name__ == "__main__":
  raise SystemExit(main())
