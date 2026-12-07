"""Remote Kaggle GPU runner for ``krutrim-ai-labs/Chitrapathak-2`` (3B, Qwen2.5-VL Indic OCR).

Reads ``manifest.json`` + ``pages/*.jpg`` from ``/kaggle/input`` (or ``--input-dir``),
runs ``krutrim-ai-labs/Chitrapathak-2`` in FP16 with ``device_map="auto"`` on T4,
flushes each page immediately to ``<out-dir>/chitrapathak_ocr_results.jsonl`` and
``<out-dir>/pages/<page_id>.txt``, and skips already-completed ``page_id``s on resume.

Only stdlib is imported at module level so helper functions (``clean_ocr_text``,
``has_repeat_loop``) can be imported locally without ``torch`` or ``transformers``.
"""
from __future__ import annotations

import argparse
import gc
import json
import re
import subprocess
import sys
import time
import traceback
from pathlib import Path
from typing import Any

DEFAULT_MODEL_ID = "krutrim-ai-labs/Chitrapathak-2"
DEFAULT_PROMPT = "Perform OCR on this image and transcribe all visible text exactly as it appears."
DEFAULT_RESULTS_NAME = "chitrapathak_ocr_results.jsonl"
DEFAULT_MAX_PIXELS = 1_600_000
DEFAULT_MAX_NEW_TOKENS = 3072


def clean_ocr_text(text: str) -> str:
  """Strip stray control characters and collapse excessive blank lines."""
  cleaned = "".join(ch for ch in str(text or "") if ord(ch) >= 32 or ch in "\n\r\t")
  cleaned = re.sub(r"\r\n?", "\n", cleaned)
  cleaned = re.sub(r"\n{3,}", "\n\n", cleaned)
  return cleaned.strip()


def has_repeat_loop(text: str) -> bool:
  """Flag catastrophic token-repetition loops (long output or 5+ repeated spans)."""
  if len(text) > 12_000:
    return True
  return bool(re.search(r"(\S.{9,59}?)\1{4,}", text))


def find_manifest(input_dir: str | Path | None = None) -> Path:
  root = Path(input_dir) if input_dir else Path("/kaggle/input")
  direct = root / "manifest.json"
  if direct.is_file():
    return direct
  matches = sorted(root.rglob("manifest.json"))
  if not matches:
    raise FileNotFoundError(f"No manifest.json found under {root}")
  return matches[0]


def _ensure_deps() -> None:
  try:
    import transformers  # noqa: F401
    import accelerate  # noqa: F401
  except ImportError:
    subprocess.check_call([
      sys.executable, "-m", "pip", "install", "-q", "-U",
      "transformers>=4.56", "accelerate", "huggingface_hub", "pillow",
    ])


def _resize_max_pixels(im, max_pixels: int = DEFAULT_MAX_PIXELS, mult: int = 28):
  from PIL import Image

  w, h = im.size
  if w * h > max_pixels:
    scale = (max_pixels / float(w * h)) ** 0.5
    nw = max(mult, int(round(w * scale / mult)) * mult)
    nh = max(mult, int(round(h * scale / mult)) * mult)
    return im.resize((nw, nh), Image.Resampling.LANCZOS)
  return im


def run_batch(
  manifest_path: str | Path,
  out_dir: str | Path,
  *,
  results_name: str = DEFAULT_RESULTS_NAME,
) -> Path:
  _ensure_deps()
  import torch
  from PIL import Image
  from transformers import AutoModelForImageTextToText, AutoProcessor

  mf_path = Path(manifest_path)
  base_dir = mf_path.parent
  manifest: dict[str, Any] = json.loads(mf_path.read_text(encoding="utf-8"))
  model_id = str(manifest.get("model_id") or DEFAULT_MODEL_ID)
  prompt = str(manifest.get("prompt") or DEFAULT_PROMPT)
  max_pixels = int(manifest.get("max_pixels") or DEFAULT_MAX_PIXELS)
  max_new_tokens = int(manifest.get("max_new_tokens") or DEFAULT_MAX_NEW_TOKENS)
  items = list(manifest.get("items") or [])

  out_p = Path(out_dir)
  (out_p / "pages").mkdir(parents=True, exist_ok=True)
  results_p = out_p / results_name

  done_ids: set[str] = set()
  if results_p.is_file():
    for ln in results_p.read_text(encoding="utf-8").splitlines():
      if not ln.strip():
        continue
      try:
        rec = json.loads(ln)
        if rec.get("status") == "ok" and rec.get("page_id"):
          done_ids.add(str(rec["page_id"]))
      except Exception:
        pass

  print(f"[chitrapathak] model={model_id} items={len(items)} resume_done={len(done_ids)}", flush=True)
  t_load = time.monotonic()
  model = AutoModelForImageTextToText.from_pretrained(
    model_id, torch_dtype=torch.float16, device_map="auto",
  ).eval()
  processor = AutoProcessor.from_pretrained(model_id)
  load_s = round(time.monotonic() - t_load, 1)
  print(f"[chitrapathak] loaded in {load_s}s", flush=True)

  with results_p.open("a", encoding="utf-8") as fh:
    for idx, item in enumerate(items, 1):
      page_id = str(item["page_id"])
      if page_id in done_ids:
        continue
      img_path = base_dir / item["image_rel"]
      t0 = time.monotonic()
      try:
        with Image.open(img_path) as im_raw:
          im = _resize_max_pixels(im_raw.convert("RGB"), max_pixels=max_pixels, mult=28)
        msgs = [
          {"role": "system", "content": "You are a helpful assistant."},
          {"role": "user", "content": [{"type": "image", "image": im}, {"type": "text", "text": prompt}]},
        ]
        text_in = processor.apply_chat_template(msgs, tokenize=False, add_generation_prompt=True)
        inputs = processor(text=[text_in], images=[im], padding=True, return_tensors="pt").to(model.device)
        with torch.inference_mode():
          out = model.generate(**inputs, max_new_tokens=max_new_tokens, do_sample=False)
        raw = processor.batch_decode(
          [o[len(inp):] for inp, o in zip(inputs.input_ids, out)],
          skip_special_tokens=True,
        )[0]
        txt = clean_ocr_text(raw)
        loop = has_repeat_loop(txt)
        dt = round(time.monotonic() - t0, 1)
        (out_p / "pages" / f"{page_id}.txt").write_text(txt + "\n", encoding="utf-8")
        rec = {
          "page_id": page_id,
          "doc_id": item.get("doc_id"),
          "page": item.get("page"),
          "side": item.get("side", "full"),
          "model": model_id,
          "status": "ok",
          "load_s": load_s,
          "elapsed_s": dt,
          "repeat_loop": loop,
          "text": txt,
          "raw": raw,
        }
        print(f"  [{idx}/{len(items)}] {page_id}: {dt}s len={len(txt)} loop={loop}", flush=True)
      except Exception as exc:
        dt = round(time.monotonic() - t0, 1)
        rec = {
          "page_id": page_id,
          "doc_id": item.get("doc_id"),
          "page": item.get("page"),
          "side": item.get("side", "full"),
          "model": model_id,
          "status": "error",
          "elapsed_s": dt,
          "error": traceback.format_exc(),
        }
        print(f"  [{idx}/{len(items)}] {page_id}: ERR {exc}", flush=True)
      fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
      fh.flush()
      gc.collect()
      torch.cuda.empty_cache()

  return results_p


def main(argv: list[str] | None = None) -> int:
  ap = argparse.ArgumentParser(description="Run krutrim-ai-labs/Chitrapathak-2 OCR on a staged batch.")
  ap.add_argument("--input-dir", default=None, help="Dir containing manifest.json (defaults to /kaggle/input).")
  ap.add_argument("--out-dir", default="/kaggle/working", help="Output directory for JSONL and per-page .txt.")
  args = ap.parse_args(argv)
  mf = find_manifest(args.input_dir)
  run_batch(mf, args.out_dir)
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
