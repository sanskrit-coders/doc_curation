"""Remote Kaggle GPU runner for Datalab Qwen3.5 OCR models (``surya-ocr-2`` and ``chandra-ocr-2``).

Reads ``manifest.json`` + ``pages/*.jpg`` from ``/kaggle/input`` (or an explicit path), runs either:
- ``vllm`` (preferred when ``backend`` is ``"auto"`` or ``"vllm"`` — dramatically faster than pure-PyTorch
  ``qwen3_5`` reference linear attention on T4), or
- HuggingFace ``transformers>=5.18`` (automatic fallback on ``backend="auto"`` or explicit ``"hf"``).

Flushes each page immediately to ``<out-dir>/datalab_ocr_results.jsonl`` and ``<out-dir>/pages/<page_id>.txt``,
with ``--resume`` skipping already-completed pages.
"""
from __future__ import annotations

import argparse
import base64
import io
import json
import os
import re
import signal
import subprocess
import sys
import time
import traceback
import urllib.request
from pathlib import Path
from typing import Any

DEFAULT_RESULTS_NAME = "datalab_ocr_results.jsonl"
MANIFEST_SEARCH_ROOTS = ("/kaggle/input", "/content", ".")

SURYA_PROMPT = (
  "OCR this image to HTML. Each block is a div with data-label and data-bbox "
  "(x0 y0 x1 y1, normalized 0-1000)."
)

CHANDRA_ALLOWED_TAGS = [
  "math", "br", "i", "b", "u", "del", "sup", "sub", "table", "tr", "td", "p", "th",
  "div", "pre", "h1", "h2", "h3", "h4", "h5", "ul", "ol", "li", "input", "a", "span",
  "img", "hr", "tbody", "small", "caption", "strong", "thead", "big", "code", "chem",
]
CHANDRA_ALLOWED_ATTRS = [
  "class", "colspan", "rowspan", "display", "checked", "type", "border", "value",
  "style", "href", "alt", "align", "data-bbox", "data-label",
]
CHANDRA_OCR_LAYOUT_PROMPT = f"""OCR this image to HTML, arranged as layout blocks.  Each layout block should be a div with the data-bbox attribute representing the bounding box of the block in x0 y0 x1 y1 format.  Bboxes are normalized 0-1000. The data-label attribute is the label for the block.

Use the following labels:
- Caption
- Footnote
- Equation-Block
- List-Group
- Page-Header
- Page-Footer
- Image
- Section-Header
- Table
- Text
- Complex-Block
- Code-Block
- Form
- Table-Of-Contents
- Figure
- Chemical-Block
- Diagram
- Bibliography
- Blank-Page

Only use these tags {CHANDRA_ALLOWED_TAGS}, and these attributes {CHANDRA_ALLOWED_ATTRS}.

Guidelines:
* Inline math: Surround math with <math>...</math> tags. Math expressions should be rendered in KaTeX-compatible LaTeX. Use display for block math.
* Tables: Use colspan and rowspan attributes to match table structure.
* Formatting: Maintain consistent formatting with the image, including spacing, indentation, subscripts/superscripts, and special characters.
* Images: Include a description of any images in the alt attribute of an <img> tag. Do not fill out the src property. Describe in detail inside the div tag. Also convert charts to high fidelity data, and convert diagrams to mermaid.
* Forms: Mark checkboxes and radio buttons properly.
* Text: join lines together properly into paragraphs using <p>...</p> tags.  Use <br> tags for line breaks within paragraphs, but only when absolutely necessary to maintain meaning.
* Chemistry: Use <chem>...</chem> tags for chemical formulas with reactive SMILES.
* Lists: Preserve indents and proper list markers.
* Use the simplest possible HTML structure that accurately represents the content of the block.
* Make sure the text is accurate and easy for a human to read and interpret.  Reading order should be correct and natural."""


def default_prompt_for_model(model_id: str) -> str:
  if "chandra" in model_id.lower():
    return CHANDRA_OCR_LAYOUT_PROMPT
  return SURYA_PROMPT


def locate_manifest(explicit: str | None = None) -> Path:
  if explicit:
    p = Path(explicit).expanduser()
    if p.is_dir():
      p = p / "manifest.json"
    if not p.is_file():
      raise FileNotFoundError(f"No manifest.json at {p}")
    return p
  for root in MANIFEST_SEARCH_ROOTS:
    if not os.path.isdir(root):
      continue
    for dp, dns, fns in os.walk(root):
      dns[:] = [d for d in dns if not d.startswith(".") and d not in {"proc", "sys", "node_modules"}]
      if "manifest.json" in fns:
        return Path(dp) / "manifest.json"
  raise FileNotFoundError(f"Could not locate manifest.json under {MANIFEST_SEARCH_ROOTS}")


def resolve_output_dir(explicit: str | None = None) -> Path:
  if explicit:
    return Path(explicit).expanduser()
  env = os.environ.get("DATALAB_OCR_OUTPUT_DIR")
  if env:
    return Path(env).expanduser()
  if Path("/kaggle/working").is_dir():
    return Path("/kaggle/working")
  return Path(".")


def load_done_page_ids(jsonl_path: Path) -> set[str]:
  done: set[str] = set()
  if not jsonl_path.is_file():
    return done
  for raw in jsonl_path.read_text(encoding="utf-8").splitlines():
    if not raw.strip():
      continue
    try:
      rec = json.loads(raw)
    except json.JSONDecodeError:
      continue
    if rec.get("status") == "ok" and rec.get("page_id"):
      done.add(str(rec["page_id"]))
  return done


def _parse_surya_special_tokens(raw_html: str) -> tuple[list[dict[str, Any]], bool] | None:
  """Parse surya-ocr-2.5 ``<|Label|><|x0|><|y0|><|x1|><|y1|><p>...</p>`` tokens."""
  from bs4 import BeautifulSoup

  tok_re = re.compile(r"<\|([^|>]+)\|><\|(\d+)\|><\|(\d+)\|><\|(\d+)\|><\|(\d+)\|>")
  matches = list(tok_re.finditer(raw_html or ""))
  if not matches:
    return None

  spans: list[tuple[str, int, int, int, int, str]] = []
  seen: set[str] = set()
  max_y0 = -1
  repeats = 0
  wrapped = False

  for idx, m in enumerate(matches):
    label = m.group(1).strip()
    x0, y0, x1, y1 = int(m.group(2)), int(m.group(3)), int(m.group(4)), int(m.group(5))
    start = m.end()
    end = matches[idx + 1].start() if idx + 1 < len(matches) else len(raw_html)
    body = raw_html[start:end]
    text = BeautifulSoup(body, "html.parser").get_text(" ", strip=True)
    text = re.sub(r"\s+", " ", text).strip()
    if not text:
      continue
    if max_y0 > 650 and y0 < 250 and len(spans) >= 3:
      wrapped = True
      break
    if y0 > max_y0:
      max_y0 = y0
    if len(text) >= 15 and text in seen:
      repeats += 1
      if repeats >= 3:
        wrapped = True
        break
      continue
    if len(text) >= 15:
      seen.add(text)
    spans.append((label, x0, y0, x1, y1, text))

  spans.sort(key=lambda s: (s[2], s[1]))
  rows: list[list[tuple[str, int, int, int, int, str]]] = []
  for sp in spans:
    if rows and abs(sp[2] - rows[-1][0][2]) <= 20:
      rows[-1].append(sp)
    else:
      rows.append([sp])

  blocks: list[dict[str, Any]] = []
  last_line = ""
  for row in rows:
    row.sort(key=lambda s: s[1])
    joined = " ".join(s[5] for s in row).strip()
    if not joined or joined == last_line:
      continue
    last_line = joined
    all_hf = all(("header" in s[0].lower() or "footer" in s[0].lower()) for s in row)
    if all_hf:
      lbl = row[0][0]
    else:
      lbl = next((s[0] for s in row if "header" not in s[0].lower() and "footer" not in s[0].lower()), "Text")
    blocks.append({
      "label": lbl,
      "bbox": [min(s[1] for s in row), min(s[2] for s in row), max(s[3] for s in row), max(s[4] for s in row)],
      "text": joined,
    })
  return blocks, wrapped


def parse_datalab_html(raw_html: str) -> tuple[list[dict[str, Any]], bool]:
  """Parse Datalab ``<div data-bbox=...>`` HTML or ``surya-ocr-2.5`` special tokens into blocks."""
  sp = _parse_surya_special_tokens(raw_html)
  if sp is not None:
    return sp

  from bs4 import BeautifulSoup

  soup = BeautifulSoup(raw_html or "", "html.parser")
  divs = soup.find_all("div", attrs={"data-bbox": True})
  if not divs:
    txt = soup.get_text("\n", strip=True)
    return ([{"label": "Text", "bbox": [], "text": txt}] if txt else []), False

  blocks: list[dict[str, Any]] = []
  seen_prefixes: set[str] = set()
  max_y0 = -1
  wrapped = False

  for div in divs:
    # Skip wrapper divs that contain child data-bbox divs
    if div.find("div", attrs={"data-bbox": True}):
      continue
    bbox_str = str(div.get("data-bbox") or "")
    nums = [int(x) for x in re.findall(r"\d+", bbox_str)]
    y0 = nums[1] if len(nums) >= 2 else 0
    label = str(div.get("data-label") or "Text").strip()
    text = div.get_text(" ", strip=True)
    if not text:
      continue
    # Guard against top-of-page repeat-loop wrap-around (seen on chandra-ocr-2 in greedy HF)
    prefix = text[:45]
    if (max_y0 > 650 and y0 < 250) or (len(blocks) >= 3 and len(prefix) >= 20 and prefix in seen_prefixes):
      wrapped = True
      break
    if y0 > max_y0:
      max_y0 = y0
    if len(prefix) >= 20:
      seen_prefixes.add(prefix)
    blocks.append({"label": label, "bbox": nums[:4], "text": text})
  return blocks, wrapped


def blocks_to_text(blocks: list[dict[str, Any]], *, skip_headers_footers: bool = False) -> str:
  skip = {"Page-Header", "Page-Footer", "PageHeader", "PageFooter"} if skip_headers_footers else set()
  return "\n\n".join(b["text"] for b in blocks if b.get("text") and b.get("label") not in skip).strip()


def _encode_jpeg_data_url(img_path: Path, max_pixels: int = 1_800_000) -> str:
  from PIL import Image

  with Image.open(img_path) as im:
    rgb = im.convert("RGB")
    w, h = rgb.size
    if w * h > max_pixels:
      sc = (max_pixels / float(w * h)) ** 0.5
      nw = max(32, int(round(w * sc / 32)) * 32)
      nh = max(32, int(round(h * sc / 32)) * 32)
      rgb = rgb.resize((nw, nh), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    rgb.save(buf, format="JPEG", quality=92)
    return "data:image/jpeg;base64," + base64.b64encode(buf.getvalue()).decode("ascii")


def _kill_proc_group(proc: subprocess.Popen[Any]) -> None:
  """Terminate and reap a child process along with any worker descendants."""
  try:
    pgid = os.getpgid(proc.pid)
    os.killpg(pgid, signal.SIGTERM)
  except Exception:
    try:
      proc.terminate()
    except Exception:
      pass
  try:
    proc.wait(timeout=10)
  except Exception:
    try:
      os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
    except Exception:
      try:
        proc.kill()
      except Exception:
        pass
    try:
      proc.wait(timeout=5)
    except Exception:
      pass


def _try_start_vllm_server(
  model_id: str,
  gpu_count: int,
  max_model_len: int,
  port: int,
  log_path: Path,
  *,
  allow_install: bool = True,
) -> subprocess.Popen[Any] | None:
  """Install/launch ``vllm serve`` for fast Qwen3.5 OCR inference; return None on failure."""
  try:
    import vllm  # noqa: F401
  except Exception:
    if not allow_install:
      print("[vllm] Not pre-installed for small batch; using HF transformers directly", flush=True)
      return None
    print("[vllm] Installing vllm + bs4...", flush=True)
    res = subprocess.run(
      [sys.executable, "-m", "pip", "install", "-q", "vllm", "beautifulsoup4"],
      check=False,
    )
    if res.returncode != 0:
      print("[vllm] pip install vllm failed; will fall back to HF transformers", flush=True)
      return None

  tp = 2 if (gpu_count >= 2 and "chandra" in model_id.lower()) else 1
  cmd = [
    sys.executable, "-m", "vllm.entrypoints.openai.api_server",
    "--model", model_id,
    "--dtype", "half",
    "--max-model-len", str(max_model_len),
    "--gpu-memory-utilization", "0.88",
    "--tensor-parallel-size", str(tp),
    "--host", "127.0.0.1",
    "--port", str(port),
    "--limit-mm-per-prompt", '{"image": 1}',
    "--trust-remote-code",
  ]
  print(f"[vllm] Launching: {' '.join(cmd)}", flush=True)
  log_fh = log_path.open("w", encoding="utf-8")
  proc = subprocess.Popen(cmd, stdout=log_fh, stderr=subprocess.STDOUT, start_new_session=True)
  t0 = time.monotonic()
  while time.monotonic() - t0 < 360:
    if proc.poll() is not None:
      tail = log_path.read_text(encoding="utf-8", errors="replace")[-2500:]
      print(f"[vllm] Server exited early ({proc.returncode}):\n{tail}", flush=True)
      log_fh.close()
      return None
    try:
      with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=3) as resp:
        if resp.status == 200:
          print(f"[vllm] Healthy in {time.monotonic() - t0:.1f}s (tp={tp})", flush=True)
          return proc
    except Exception:
      pass
    time.sleep(3.0)
  _kill_proc_group(proc)
  log_fh.close()
  tail = log_path.read_text(encoding="utf-8", errors="replace")[-2500:]
  print(f"[vllm] Server startup timed out; killed process group. Log tail:\n{tail}", flush=True)
  return None


def _run_with_vllm(
  proc: subprocess.Popen[Any],
  port: int,
  items: list[dict[str, Any]],
  in_dir: Path,
  model_id: str,
  prompt: str,
  max_new_tokens: int,
  max_pixels: int,
  out_jsonl: Path,
  pages_dir: Path,
  append: bool,
) -> None:
  try:
    with out_jsonl.open("a" if append else "w", encoding="utf-8") as fh:
      for idx, item in enumerate(items, 1):
        pid = str(item["page_id"])
        img_path = in_dir / item["image_rel"]
        t0 = time.monotonic()
        try:
          payload = {
            "model": model_id,
            "messages": [{
              "role": "user",
              "content": [
                {"type": "image_url", "image_url": {"url": _encode_jpeg_data_url(img_path, max_pixels=max_pixels)}},
                {"type": "text", "text": prompt},
              ],
            }],
            "temperature": 0.0,
            "max_tokens": max_new_tokens,
            "chat_template_kwargs": {"enable_thinking": False},
          }
          req = urllib.request.Request(
            f"http://127.0.0.1:{port}/v1/chat/completions",
            data=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
            headers={"Content-Type": "application/json"},
          )
          with urllib.request.urlopen(req, timeout=300) as resp:
            data = json.loads(resp.read().decode("utf-8"))
          raw_html = str(data["choices"][0]["message"]["content"] or "")
          blocks, wrapped = parse_datalab_html(raw_html)
          txt = blocks_to_text(blocks, skip_headers_footers=False)
          dt = time.monotonic() - t0
          (pages_dir / f"{pid}.txt").write_text(txt, encoding="utf-8")
          rec = {
            "page_id": pid,
            "doc_id": item.get("doc_id"),
            "page": item.get("page"),
            "side": item.get("side", "full"),
            "model_id": model_id,
            "backend": "vllm",
            "status": "ok",
            "elapsed_s": round(dt, 2),
            "wrapped_loop": wrapped,
            "text": txt,
            "blocks": blocks,
            "raw_html": raw_html,
          }
          fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
          fh.flush()
          print(f"[{idx}/{len(items)}] {pid}: ok in {dt:.1f}s (len={len(txt)}, wrapped={wrapped})", flush=True)
        except Exception as exc:
          dt = time.monotonic() - t0
          print(f"[{idx}/{len(items)}] {pid}: ERR {exc}", flush=True)
          fh.write(json.dumps({
            "page_id": pid, "doc_id": item.get("doc_id"), "page": item.get("page"),
            "model_id": model_id, "backend": "vllm", "status": "error",
            "elapsed_s": round(dt, 2), "error": traceback.format_exc(),
          }, ensure_ascii=False) + "\n")
          fh.flush()
  finally:
    _kill_proc_group(proc)


def _run_with_hf(
  items: list[dict[str, Any]],
  in_dir: Path,
  model_id: str,
  prompt: str,
  max_new_tokens: int,
  max_pixels: int,
  out_jsonl: Path,
  pages_dir: Path,
  append: bool,
) -> None:
  subprocess.check_call([
    sys.executable, "-m", "pip", "install", "-q", "-U",
    "transformers>=5.18", "accelerate", "huggingface_hub", "pillow", "beautifulsoup4",
  ])
  import torch
  from PIL import Image
  from transformers import AutoModelForImageTextToText, AutoProcessor

  dtype = torch.bfloat16 if (torch.cuda.is_available() and torch.cuda.get_device_capability(0)[0] >= 7) else torch.float16
  use_auto = "chandra" in model_id.lower() and torch.cuda.device_count() >= 2
  t_load = time.monotonic()
  kw: dict[str, Any] = {"dtype": dtype}
  if use_auto:
    kw["device_map"] = "auto"
  model = AutoModelForImageTextToText.from_pretrained(model_id, **kw)
  if not use_auto:
    model = model.to("cuda:0")
  model = model.eval()
  processor = AutoProcessor.from_pretrained(model_id)
  first_dev = next(model.parameters()).device
  print(f"[hf] Loaded {model_id} ({dtype}) on {first_dev} in {time.monotonic() - t_load:.1f}s", flush=True)

  with out_jsonl.open("a" if append else "w", encoding="utf-8") as fh:
    for idx, item in enumerate(items, 1):
      pid = str(item["page_id"])
      img_path = in_dir / item["image_rel"]
      t0 = time.monotonic()
      try:
        with Image.open(img_path) as im:
          rgb = im.convert("RGB")
          w, h = rgb.size
          if w * h > max_pixels:
            sc = (max_pixels / float(w * h)) ** 0.5
            rgb = rgb.resize((max(32, int(round(w * sc / 32)) * 32), max(32, int(round(h * sc / 32)) * 32)), Image.Resampling.LANCZOS)
        msgs = [{"role": "user", "content": [{"type": "image", "image": rgb}, {"type": "text", "text": prompt}]}]
        try:
          inputs = processor.apply_chat_template(
            msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt", enable_thinking=False
          ).to(first_dev)
        except TypeError:
          inputs = processor.apply_chat_template(
            msgs, add_generation_prompt=True, tokenize=True, return_dict=True, return_tensors="pt"
          ).to(first_dev)
        with torch.inference_mode():
          out = model.generate(**inputs, max_new_tokens=max_new_tokens, do_sample=False)
        raw_html = processor.decode(out[0][inputs["input_ids"].shape[-1]:], skip_special_tokens=True)
        blocks, wrapped = parse_datalab_html(raw_html)
        txt = blocks_to_text(blocks, skip_headers_footers=False)
        dt = time.monotonic() - t0
        (pages_dir / f"{pid}.txt").write_text(txt, encoding="utf-8")
        rec = {
          "page_id": pid,
          "doc_id": item.get("doc_id"),
          "page": item.get("page"),
          "side": item.get("side", "full"),
          "model_id": model_id,
          "backend": "hf",
          "status": "ok",
          "elapsed_s": round(dt, 2),
          "wrapped_loop": wrapped,
          "text": txt,
          "blocks": blocks,
          "raw_html": raw_html,
        }
        fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
        fh.flush()
        print(f"[{idx}/{len(items)}] {pid}: ok in {dt:.1f}s (len={len(txt)}, wrapped={wrapped})", flush=True)
      except Exception as exc:
        dt = time.monotonic() - t0
        print(f"[{idx}/{len(items)}] {pid}: ERR {exc}", flush=True)
        fh.write(json.dumps({
          "page_id": pid, "doc_id": item.get("doc_id"), "page": item.get("page"),
          "model_id": model_id, "backend": "hf", "status": "error",
          "elapsed_s": round(dt, 2), "error": traceback.format_exc(),
        }, ensure_ascii=False) + "\n")
        fh.flush()


def main(argv: list[str] | None = None) -> int:
  ap = argparse.ArgumentParser(description="Run Datalab surya-ocr-2 / chandra-ocr-2 on a staged batch.")
  ap.add_argument("manifest", nargs="?", default=None)
  ap.add_argument("--out-dir", default=None)
  ap.add_argument("--resume", action="store_true")
  args = ap.parse_args(argv)

  subprocess.run(["nvidia-smi"], check=False)
  manifest_path = locate_manifest(args.manifest)
  in_dir = manifest_path.parent
  manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

  model_id = str(manifest.get("model_id") or "datalab-to/surya-ocr-2")
  prompt = str(manifest.get("prompt") or default_prompt_for_model(model_id))
  backend = str(manifest.get("backend") or "auto").lower()
  max_new_tokens = int(manifest.get("max_new_tokens") or 3072)
  max_pixels = int(manifest.get("max_pixels") or 1_800_000)
  max_model_len = int(manifest.get("max_model_len") or 8192)

  out_dir = resolve_output_dir(args.out_dir)
  pages_dir = out_dir / "pages"
  pages_dir.mkdir(parents=True, exist_ok=True)
  out_jsonl = out_dir / DEFAULT_RESULTS_NAME

  done = load_done_page_ids(out_jsonl) if args.resume else set()
  items = [it for it in manifest.get("items", []) if str(it.get("page_id")) not in done]
  append = bool(args.resume and out_jsonl.is_file() and out_jsonl.stat().st_size > 0)
  print(f"[batch] model={model_id} backend={backend} pending={len(items)}/{len(manifest.get('items', []))}", flush=True)
  if not items:
    print("[batch] Nothing left to do.", flush=True)
    return 0

  res = subprocess.run(["nvidia-smi", "-L"], capture_output=True, text=True, check=False)
  gpu_count = sum(1 for ln in res.stdout.splitlines() if ln.strip().startswith("GPU "))

  proc = None
  if backend == "vllm" or (backend == "auto" and len(items) >= 4):
    proc = _try_start_vllm_server(
      model_id, gpu_count, max_model_len, 8085, Path("/tmp/vllm_datalab.log"), allow_install=(backend == "vllm" or len(items) >= 4)
    )
    if proc is None and backend == "vllm":
      raise RuntimeError("Requested backend='vllm' failed to start.")

  if proc is not None:
    _run_with_vllm(proc, 8085, items, in_dir, model_id, prompt, max_new_tokens, max_pixels, out_jsonl, pages_dir, append)
  else:
    _run_with_hf(items, in_dir, model_id, prompt, max_new_tokens, max_pixels, out_jsonl, pages_dir, append)

  print(f"[done] Wrote {out_jsonl}", flush=True)
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
