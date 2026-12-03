"""Shared Kaggle staging, dataset upload, kernel push, and PDF image helpers for ``doc_curation.pdf.ocr``.

Heavy PDF/image dependencies (``pymupdf``, ``PIL``) stay lazy-imported inside functions so
package imports remain lightweight in bare CI environments.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Sequence

KAGGLE_BIN = (
  os.environ.get("KAGGLE_BIN")
  or shutil.which("kaggle")
  or os.path.expanduser("~/.local/bin/kaggle")
)


@dataclass(frozen=True)
class PdfPageTarget:
  """Target PDF (or image) page range to stage for Kaggle vision OCR."""

  doc_id: str
  source_path: str | Path
  pages: tuple[int, ...] = ()  # 1-indexed PDF page numbers; ignored for plain images.


def coerce_page_target(item: PdfPageTarget | dict[str, Any] | str | Path) -> PdfPageTarget:
  if isinstance(item, PdfPageTarget):
    return item
  if isinstance(item, dict):
    return PdfPageTarget(
      doc_id=str(item["doc_id"]),
      source_path=item["source_path"],
      pages=tuple(int(p) for p in item.get("pages", ())),
    )
  p = Path(item)
  return PdfPageTarget(doc_id=p.stem, source_path=p, pages=())


def wait_for_dataset_ready(
  dataset_id: str, *, timeout_s: int = 180, poll_s: float = 5.0
) -> bool:
  """Poll ``kaggle datasets status`` until ``ready`` (prevents wedging queued kernels)."""
  deadline = time.monotonic() + timeout_s
  while time.monotonic() < deadline:
    chk = subprocess.run([KAGGLE_BIN, "datasets", "status", dataset_id], capture_output=True, text=True)
    if chk.returncode == 0 and "ready" in chk.stdout.lower():
      return True
    time.sleep(poll_s)
  return False


def upsert_kaggle_dataset(
  staging_dir: str | Path,
  dataset_id: str,
  version_msg: str,
  *,
  wait_ready: bool = True,
  wait_timeout_s: int = 180,
) -> None:
  """Create a new private Kaggle dataset or push a new version if it already exists."""
  st = Path(staging_dir)
  chk = subprocess.run([KAGGLE_BIN, "datasets", "status", dataset_id], capture_output=True, text=True)
  if chk.returncode == 0 and "ready" in chk.stdout.lower():
    subprocess.check_call([
      KAGGLE_BIN, "datasets", "version", "-p", str(st), "-m", version_msg, "--dir-mode", "zip",
    ])
  else:
    subprocess.check_call([
      KAGGLE_BIN, "datasets", "create", "-p", str(st), "--dir-mode", "zip",
    ])
  if wait_ready:
    wait_for_dataset_ready(dataset_id, timeout_s=wait_timeout_s)


def write_dataset_metadata(staging_dir: Path, dataset_id: str, *, license_name: str = "CC0-1.0") -> None:
  (staging_dir / "dataset-metadata.json").write_text(
    json.dumps({
      "title": dataset_id.split("/")[-1],
      "id": dataset_id,
      "licenses": [{"name": license_name}],
    }, indent=2),
    encoding="utf-8",
  )


def iter_target_images(targets: Sequence[PdfPageTarget | dict[str, Any] | str | Path], *, dpi: int = 250):
  """Yield ``(base_id, doc_id, page_num_or_none, pil_rgb_image)`` for targeted PDF pages or images."""
  from PIL import Image

  for raw_t in targets:
    tgt = coerce_page_target(raw_t)
    src = Path(tgt.source_path)
    if not src.is_file():
      raise FileNotFoundError(src)

    if src.suffix.lower() == ".pdf":
      import pymupdf

      with pymupdf.open(str(src)) as doc:
        page_nums = tgt.pages or tuple(range(1, len(doc) + 1))
        for pno in page_nums:
          if not (1 <= pno <= len(doc)):
            raise IndexError(f"Page {pno} out of range for {src} ({len(doc)} pages)")
          pix = doc[pno - 1].get_pixmap(dpi=dpi, colorspace=pymupdf.csRGB)
          im_rgb = Image.frombytes("RGB", (pix.width, pix.height), pix.samples)
          yield f"{tgt.doc_id}_p{pno:04d}", tgt.doc_id, pno, im_rgb
    else:
      with Image.open(src) as im:
        yield f"{tgt.doc_id}_{src.stem}", tgt.doc_id, None, im.convert("RGB")


def stage_kaggle_kernel(
  kernel_stage_dir: str | Path,
  *,
  code_src: Path,
  metadata_template: Path,
  dataset_id: str,
  kernel_id: str,
  machine_shape: str = "NvidiaTeslaT4",
  push: bool = True,
) -> Path:
  """Copy kernel code + parameterized ``kernel-metadata.json`` and optionally push via Kaggle CLI."""
  kd = Path(kernel_stage_dir)
  kd.mkdir(parents=True, exist_ok=True)
  shutil.copy2(code_src, kd / code_src.name)

  meta = json.loads(metadata_template.read_text(encoding="utf-8"))
  meta["id"] = kernel_id
  meta["title"] = kernel_id.split("/")[-1]
  meta["code_file"] = code_src.name
  meta["dataset_sources"] = [dataset_id]
  meta["machine_shape"] = machine_shape
  (kd / "kernel-metadata.json").write_text(json.dumps(meta, indent=2), encoding="utf-8")

  if push:
    subprocess.check_call([KAGGLE_BIN, "kernels", "push", "-p", str(kd)])
  return kd
