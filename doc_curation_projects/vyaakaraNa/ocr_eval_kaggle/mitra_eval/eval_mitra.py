"""Kaggle GPU benchmark for `buddhist-nlp/mitra-sanskrit-ocr` on the 7 Mahābhāṣya pages.

`mitra-sanskrit-ocr` is a full fine-tune of `datalab-to/surya-ocr-2` (0.7B, qwen3_5) with an
unchanged prompt and HTML-with-`data-bbox` output, so this reuses `run_surya2()` from
`../hf_eval/eval_hf_models.py` verbatim, with two differences:

  - `max_new_tokens=4096` (the model card warns that damaged pages can repeat text; surya's
    eval used 3072)
  - a longer per-page timeout budget is not needed — the model is the same size as surya

Records are written to `/kaggle/working/hf_ocr_eval.jsonl` in the same schema as the other
kernels, so `../score_eval.py` scores them without changes.
"""
from __future__ import annotations

import gc
import json
import re
import subprocess
import sys
import time
import traceback
from pathlib import Path

subprocess.check_call([
  sys.executable, "-m", "pip", "install", "-q", "-U",
  "transformers>=5.18", "accelerate", "huggingface_hub", "pillow", "numpy", "beautifulsoup4",
])

import torch
from bs4 import BeautifulSoup
from PIL import Image
from transformers import AutoModelForImageTextToText, AutoProcessor

print("torch:", torch.__version__, "cuda:", torch.cuda.is_available(), "gpus:", torch.cuda.device_count(), flush=True)
for gi in range(torch.cuda.device_count()):
  print(f"  GPU {gi}: {torch.cuda.get_device_name(gi)} cap={torch.cuda.get_device_capability(gi)}", flush=True)

DTYPE = torch.bfloat16 if (torch.cuda.is_available() and torch.cuda.get_device_capability(0)[0] >= 7) else torch.float16
print("Using DTYPE:", DTYPE, flush=True)

MODEL_ID = "buddhist-nlp/mitra-sanskrit-ocr"
MAX_NEW_TOKENS = 3072  # match surya eval; 4096 let p088 degenerate into an entity loop
IN_DIR = Path("/kaggle/input")
IMGS = sorted(IN_DIR.rglob("*.png"))
print("Found images:", [p.name for p in IMGS], flush=True)
OUT_JSONL = Path("/kaggle/working/hf_ocr_eval.jsonl")


def log_row(fh, rec: dict) -> None:
  fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
  fh.flush()


def resize_max_pixels(im: Image.Image, max_pixels: int = 1_800_000, mult: int = 32) -> Image.Image:
  w, h = im.size
  if w * h > max_pixels:
    scale = (max_pixels / float(w * h)) ** 0.5
    nw = max(mult, int(round(w * scale / mult)) * mult)
    nh = max(mult, int(round(h * scale / mult)) * mult)
    return im.resize((nw, nh), Image.Resampling.LANCZOS)
  return im


def html_to_plain(html_str: str) -> str:
  soup = BeautifulSoup(html_str, "html.parser")
  blocks = soup.find_all("div")
  if blocks:
    lines = [b.get_text(" ", strip=True) for b in blocks if b.get_text(" ", strip=True)]
    text = "\n\n".join(lines)
  else:
    text = soup.get_text("\n", strip=True)
  # strip control chars (model occasionally emits \x00/\x01) and collapse entity loops
  text = "".join(ch for ch in text if ord(ch) >= 32 or ch in "\n\r\t")
  text = re.sub(r"(&#x[0-9A-Fa-f]+;?\s*){4,}", " ", text)
  text = re.sub(r"(\S{1,40})(?:\s+\1){8,}", r"\1", text)
  return re.sub(r"\n{3,}", "\n\n", text).strip()


def main() -> None:
  t_load = time.monotonic()
  model = AutoModelForImageTextToText.from_pretrained(MODEL_ID, dtype=DTYPE).to("cuda:0").eval()
  processor = AutoProcessor.from_pretrained(MODEL_ID)
  load_s = time.monotonic() - t_load
  print(f"[{MODEL_ID}] Loaded in {load_s:.1f}s", flush=True)

  prompt = "OCR this image to HTML. Each block is a div with data-label and data-bbox (x0 y0 x1 y1, normalized 0-1000)."
  with OUT_JSONL.open("a", encoding="utf-8") as fh:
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
          out = model.generate(**inputs, max_new_tokens=MAX_NEW_TOKENS, do_sample=False)
        raw = processor.decode(out[0][inputs["input_ids"].shape[-1]:], skip_special_tokens=True)
        txt = html_to_plain(raw)
        dt = time.monotonic() - t0
        print(f"  {img_p.name}: {dt:.1f}s, len={len(txt)} (raw={len(raw)})", flush=True)
        log_row(fh, {"model": MODEL_ID, "file": img_p.name, "status": "ok", "load_s": round(load_s, 1), "elapsed_s": round(dt, 1), "text": txt, "raw": raw})
      except Exception as e:
        dt = time.monotonic() - t0
        print(f"  {img_p.name}: ERR {e}", flush=True)
        log_row(fh, {"model": MODEL_ID, "file": img_p.name, "status": "error", "elapsed_s": round(dt, 1), "error": traceback.format_exc()})
      gc.collect()
      torch.cuda.empty_cache()


if __name__ == "__main__":
  main()
