"""Kaggle GPU benchmark for HuggingFace Vision OCR models on 7 Mahābhāṣya pages.

Evaluates sequentially on 2xT4 (freeing VRAM between models):
  1. PaddlePaddle/PaddleOCR-VL-1.5 (0.9B)
  2. datalab-to/surya-ocr-2 (~0.65B, qwen3_5)
  3. datalab-to/chandra-ocr-2 (~5.3B, qwen3_5)
  4. MuseMesh/sansar-ocr-2b (2.2B, v0.1.0, qwen3_5)
"""
from __future__ import annotations

import gc
import json
import subprocess
import sys
import time
import traceback
from pathlib import Path

subprocess.check_call([
  sys.executable, "-m", "pip", "install", "-q", "-U",
  "transformers>=5.18", "accelerate", "huggingface_hub", "pillow", "numpy", "beautifulsoup4",
])

import numpy as np
import torch
from bs4 import BeautifulSoup
from PIL import Image
from transformers import AutoModelForImageTextToText, AutoProcessor

print("torch:", torch.__version__, "cuda:", torch.cuda.is_available(), "gpus:", torch.cuda.device_count(), flush=True)
for gi in range(torch.cuda.device_count()):
  print(f"  GPU {gi}: {torch.cuda.get_device_name(gi)} cap={torch.cuda.get_device_capability(gi)}", flush=True)

DTYPE = torch.bfloat16 if (torch.cuda.is_available() and torch.cuda.get_device_capability(0)[0] >= 7) else torch.float16
print("Using DTYPE:", DTYPE, flush=True)

IN_DIR = Path("/kaggle/input")
IMGS = sorted(IN_DIR.rglob("*.png"))
print("Found images:", [p.name for p in IMGS], flush=True)
OUT_JSONL = Path("/kaggle/working/hf_ocr_eval.jsonl")


def log_row(fh, rec: dict) -> None:
  fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
  fh.flush()


def cleanup(model=None, processor=None) -> None:
  del model, processor
  gc.collect()
  if torch.cuda.is_available():
    torch.cuda.empty_cache()


def resize_max_pixels(im: Image.Image, max_pixels: int = 1_800_000, mult: int = 32) -> Image.Image:
  w, h = im.size
  if w * h > max_pixels:
    scale = (max_pixels / float(w * h)) ** 0.5
    nw = max(mult, int(round(w * scale / mult)) * mult)
    nh = max(mult, int(round(h * scale / mult)) * mult)
    return im.resize((nw, nh), Image.Resampling.LANCZOS)
  return im


def trim_margins_sansar(im: Image.Image) -> Image.Image:
  arr = np.asarray(im.convert("L"))
  mask = arr < 245
  if not mask.any():
    return im
  ys, xs = np.where(mask)
  pad = 24
  y0 = max(0, int(ys.min()) - pad)
  y1 = min(im.height, int(ys.max()) + pad)
  x0 = max(0, int(xs.min()) - pad)
  x1 = min(im.width, int(xs.max()) + pad)
  return resize_max_pixels(im.crop((x0, y0, x1, y1)), max_pixels=1_800_000, mult=32)


def html_to_plain(html_str: str) -> str:
  soup = BeautifulSoup(html_str, "html.parser")
  blocks = soup.find_all("div")
  if blocks:
    lines = [b.get_text(" ", strip=True) for b in blocks if b.get_text(" ", strip=True)]
    return "\n\n".join(lines)
  return soup.get_text("\n", strip=True)


def run_paddle(fh) -> None:
  model_id = "PaddlePaddle/PaddleOCR-VL-1.5"
  print(f"\n=== [{model_id}] ===", flush=True)
  t_load = time.monotonic()
  model = AutoModelForImageTextToText.from_pretrained(model_id, dtype=DTYPE).to("cuda:0").eval()
  processor = AutoProcessor.from_pretrained(model_id)
  load_s = time.monotonic() - t_load
  print(f"[{model_id}] Loaded in {load_s:.1f}s", flush=True)
  for img_p in IMGS:
    t0 = time.monotonic()
    try:
      im = Image.open(img_p).convert("RGB")
      msgs = [{"role": "user", "content": [{"type": "image", "image": im}, {"type": "text", "text": "OCR:"}]}]
      inputs = processor.apply_chat_template(
        msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt"
      ).to("cuda:0")
      with torch.inference_mode():
        out = model.generate(**inputs, max_new_tokens=3072, do_sample=False)
      txt = processor.decode(out[0][inputs["input_ids"].shape[-1]:], skip_special_tokens=True)
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: {dt:.1f}s, len={len(txt)}", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "ok", "load_s": round(load_s, 1), "elapsed_s": round(dt, 1), "text": txt})
    except Exception as e:
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: ERR {e}", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "error", "elapsed_s": round(dt, 1), "error": traceback.format_exc()})
  cleanup(model, processor)


def run_surya2(fh) -> None:
  model_id = "datalab-to/surya-ocr-2"
  print(f"\n=== [{model_id}] ===", flush=True)
  t_load = time.monotonic()
  model = AutoModelForImageTextToText.from_pretrained(model_id, dtype=DTYPE).to("cuda:0").eval()
  processor = AutoProcessor.from_pretrained(model_id)
  load_s = time.monotonic() - t_load
  print(f"[{model_id}] Loaded in {load_s:.1f}s", flush=True)
  prompt = "OCR this image to HTML. Each block is a div with data-label and data-bbox (x0 y0 x1 y1, normalized 0-1000)."
  for img_p in IMGS:
    t0 = time.monotonic()
    try:
      im = resize_max_pixels(Image.open(img_p).convert("RGB"), max_pixels=1_800_000, mult=32)
      msgs = [{"role": "user", "content": [{"type": "image", "image": im}, {"type": "text", "text": prompt}]}]
      try:
        inputs = processor.apply_chat_template(
          msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt", enable_thinking=False
        ).to("cuda:0")
      except TypeError:
        inputs = processor.apply_chat_template(
          msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt"
        ).to("cuda:0")
      with torch.inference_mode():
        out = model.generate(**inputs, max_new_tokens=3072, do_sample=False)
      raw = processor.decode(out[0][inputs["input_ids"].shape[-1]:], skip_special_tokens=True)
      txt = html_to_plain(raw)
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: {dt:.1f}s, len={len(txt)} (raw={len(raw)})", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "ok", "load_s": round(load_s, 1), "elapsed_s": round(dt, 1), "text": txt, "raw": raw})
    except Exception as e:
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: ERR {e}", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "error", "elapsed_s": round(dt, 1), "error": traceback.format_exc()})
  cleanup(model, processor)


def run_chandra2(fh) -> None:
  model_id = "datalab-to/chandra-ocr-2"
  print(f"\n=== [{model_id}] ===", flush=True)
  t_load = time.monotonic()
  model = AutoModelForImageTextToText.from_pretrained(model_id, dtype=DTYPE, device_map="auto").eval()
  processor = AutoProcessor.from_pretrained(model_id)
  load_s = time.monotonic() - t_load
  print(f"[{model_id}] Loaded in {load_s:.1f}s", flush=True)
  prompt = (
    "OCR this image to HTML, arranged as layout blocks. Each layout block should be a div with "
    "the data-bbox attribute representing the bounding box of the block in [x0, y0, x1, y1] format. "
    "Bboxes are normalized 0-1000. The data-label attribute is the label for the block."
  )
  first_dev = next(model.parameters()).device
  for img_p in IMGS:
    t0 = time.monotonic()
    try:
      im = resize_max_pixels(Image.open(img_p).convert("RGB"), max_pixels=1_800_000, mult=32)
      msgs = [{"role": "user", "content": [{"type": "image", "image": im}, {"type": "text", "text": prompt}]}]
      try:
        inputs = processor.apply_chat_template(
          msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt", enable_thinking=False
        ).to(first_dev)
      except TypeError:
        inputs = processor.apply_chat_template(
          msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt"
        ).to(first_dev)
      with torch.inference_mode():
        out = model.generate(**inputs, max_new_tokens=3072, do_sample=False)
      raw = processor.decode(out[0][inputs["input_ids"].shape[-1]:], skip_special_tokens=True)
      txt = html_to_plain(raw)
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: {dt:.1f}s, len={len(txt)} (raw={len(raw)})", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "ok", "load_s": round(load_s, 1), "elapsed_s": round(dt, 1), "text": txt, "raw": raw})
    except Exception as e:
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: ERR {e}", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "error", "elapsed_s": round(dt, 1), "error": traceback.format_exc()})
  cleanup(model, processor)


def run_sansar(fh) -> None:
  model_id = "MuseMesh/sansar-ocr-2b"
  print(f"\n=== [{model_id}] ===", flush=True)
  t_load = time.monotonic()
  model = AutoModelForImageTextToText.from_pretrained(model_id, revision="v0.1.0", dtype=DTYPE).to("cuda:0").eval()
  processor = AutoProcessor.from_pretrained(model_id, revision="v0.1.0")
  load_s = time.monotonic() - t_load
  print(f"[{model_id}] Loaded in {load_s:.1f}s", flush=True)
  prompt = "Transcribe all the text printed on this page exactly as printed, in reading order, line by line. Output only the text."
  for img_p in IMGS:
    t0 = time.monotonic()
    try:
      im = trim_margins_sansar(Image.open(img_p).convert("RGB"))
      msgs = [{"role": "user", "content": [{"type": "image", "image": im}, {"type": "text", "text": prompt}]}]
      try:
        inputs = processor.apply_chat_template(
          msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt", enable_thinking=False
        ).to("cuda:0")
      except TypeError:
        inputs = processor.apply_chat_template(
          msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt"
        ).to("cuda:0")
      with torch.inference_mode():
        out = model.generate(**inputs, max_new_tokens=3072, do_sample=False)
      txt = processor.decode(out[0][inputs["input_ids"].shape[-1]:], skip_special_tokens=True)
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: {dt:.1f}s, len={len(txt)}", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "ok", "load_s": round(load_s, 1), "elapsed_s": round(dt, 1), "text": txt})
    except Exception as e:
      dt = time.monotonic() - t0
      print(f"  {img_p.name}: ERR {e}", flush=True)
      log_row(fh, {"model": model_id, "file": img_p.name, "status": "error", "elapsed_s": round(dt, 1), "error": traceback.format_exc()})
  cleanup(model, processor)


with OUT_JSONL.open("w", encoding="utf-8") as fh:
  for fn in (run_paddle, run_surya2, run_chandra2, run_sansar):
    try:
      fn(fh)
    except Exception:
      print(f"[FATAL in {fn.__name__}]:", traceback.format_exc(), flush=True)
      log_row(fh, {"model": fn.__name__, "status": "fatal", "error": traceback.format_exc()})
      cleanup()

print("ALL DONE!", flush=True)
