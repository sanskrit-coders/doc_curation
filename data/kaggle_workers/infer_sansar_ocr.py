"""Remote GPU batch script for ``MuseMesh/sansar-ocr-2b`` — Kaggle **or** Google Colab.

Reads ``manifest.json`` + ``pages/*.jpg`` from a staged batch (``/kaggle/input`` on
Kaggle, ``/content[/drive/MyDrive]`` on Colab, or an explicit path), ensures compatible
``transformers>=5.18`` + ``accelerate`` are installed, runs ``MuseMesh/sansar-ocr-2b``
page-by-page (greedy decoding, thinking off), and flushes results immediately to
``<out-dir>/sansar_ocr_results.jsonl`` and ``<out-dir>/pages/<page_id>.txt``.

``--resume`` skips pages already transcribed in ``sansar_ocr_results.jsonl``, so a
dropped Colab session can be continued without redoing paid-for GPU time.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
import subprocess
import sys
import time
import traceback
import zipfile
from pathlib import Path

DEFAULT_PROMPT = (
  "Transcribe all the text printed on this page exactly as printed, in reading order, line by line. "
  "Output only the text."
)
DEFAULT_RESULTS_NAME = "sansar_ocr_results.jsonl"
# Kaggle mounts datasets at /kaggle/input; Colab has /content and optional Drive.
MANIFEST_SEARCH_ROOTS = ("/kaggle/input", "/content/drive/MyDrive", "/content", ".")


def locate_manifest(explicit: str | None = None) -> Path:
  """Find the staged ``manifest.json`` from an explicit path or the usual remote roots."""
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
  raise FileNotFoundError(
    f"Could not locate manifest.json under any of {MANIFEST_SEARCH_ROOTS}; pass it explicitly."
  )


def resolve_output_dir(explicit: str | None = None) -> Path:
  """Pick the output dir: explicit → ``SANSAR_OUTPUT_DIR`` → ``/kaggle/working`` → cwd."""
  if explicit:
    return Path(explicit).expanduser()
  env = os.environ.get("SANSAR_OUTPUT_DIR")
  if env:
    return Path(env).expanduser()
  if Path("/kaggle/working").is_dir():
    return Path("/kaggle/working")
  return Path(".")


def load_done_page_ids(jsonl_path: Path) -> set[str]:
  """Page ids already transcribed OK in an earlier (possibly truncated) run."""
  done: set[str] = set()
  if not jsonl_path.is_file():
    return done
  for raw in jsonl_path.read_text(encoding="utf-8").splitlines():
    if not raw.strip():
      continue
    try:
      rec = json.loads(raw)
    except json.JSONDecodeError:
      continue  # a session killed mid-write leaves a partial last line
    if rec.get("status") == "ok" and rec.get("page_id"):
      done.add(str(rec["page_id"]))
  return done


def zip_outputs(out_dir: Path, zip_path: Path | None = None) -> Path:
  """Bundle the JSONL + per-page text files so a Colab session can hand them back."""
  zp = Path(zip_path) if zip_path else out_dir / "sansar_ocr_results.zip"
  with zipfile.ZipFile(zp, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for name in (DEFAULT_RESULTS_NAME,):
      p = out_dir / name
      if p.is_file():
        zf.write(p, name)
    for p in sorted((out_dir / "pages").glob("*.txt")):
      zf.write(p, Path("pages") / p.name)
  return zp


def ensure_deps() -> None:
  try:
    import transformers  # noqa: F401
    from packaging.version import Version

    ver = Version(transformers.__version__.split("+", 1)[0])
    if ver >= Version("5.18"):
      print(f"[env] Using transformers=={transformers.__version__}", flush=True)
      return
    print(f"[env] Upgrading transformers ({transformers.__version__} < 5.18)...", flush=True)
  except Exception:
    print("[env] Installing transformers>=5.18...", flush=True)

  subprocess.check_call([
    sys.executable, "-m", "pip", "install", "-q", "--upgrade",
    "transformers>=5.18", "accelerate", "huggingface_hub", "pillow", "numpy",
  ])
  import transformers
  print(f"[env] Ready transformers=={transformers.__version__}", flush=True)


def resolve_dtype(requested: str, torch_mod):
  req = (requested or "auto").strip().lower()
  if not torch_mod.cuda.is_available():
    return torch_mod.float32
  if req in ("float16", "fp16"):
    return torch_mod.float16
  if req in ("bfloat16", "bf16"):
    return torch_mod.bfloat16
  # Match MuseMesh/sansar-ocr-2b upstream ocr_page.py (bfloat16 on CUDA)
  # since Qwen3.5 Gated-DeltaNet prefers bf16 exponent range; falls back on failure.
  return torch_mod.bfloat16


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
  ap = argparse.ArgumentParser(description="Run MuseMesh/sansar-ocr-2b over a staged page batch.")
  ap.add_argument("manifest", nargs="?", help="staged manifest.json (or its directory)")
  ap.add_argument("--out-dir", default=None, help="results dir; default /kaggle/working or cwd")
  ap.add_argument("--resume", action="store_true", help="skip pages already OK in the results JSONL")
  ap.add_argument("--zip-output", dest="zip_output", action="store_true", default=True)
  ap.add_argument("--no-zip-output", dest="zip_output", action="store_false")
  return ap.parse_args(argv)


def main(argv: list[str] | None = None) -> None:
  args = parse_args(argv)
  manifest_path = locate_manifest(args.manifest)
  in_dir = manifest_path.parent
  manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

  ensure_deps()
  import torch
  from huggingface_hub import hf_hub_download

  if torch.cuda.is_available():
    print(
      f"[gpu] device={torch.cuda.get_device_name(0)} cap={torch.cuda.get_device_capability(0)} "
      f"vram_gb={torch.cuda.get_device_properties(0).total_memory / 1e9:.1f}",
      flush=True,
    )
  else:
    print("[gpu] WARNING: CUDA unavailable, running on CPU (select a GPU runtime!)", flush=True)

  model_id = manifest.get("model_id", "MuseMesh/sansar-ocr-2b")
  revision = manifest.get("revision", "v0.1.0")
  max_new_tokens = int(manifest.get("max_new_tokens", 3072))
  prompt_text = manifest.get("prompt") or DEFAULT_PROMPT

  ocr_page_py = hf_hub_download(model_id, "ocr_page.py", revision=revision)
  spec = importlib.util.spec_from_file_location("ocr_page", ocr_page_py)
  assert spec and spec.loader
  ocr_mod = importlib.util.module_from_spec(spec)
  spec.loader.exec_module(ocr_mod)

  from transformers import AutoModelForImageTextToText, AutoProcessor

  dtype = resolve_dtype(manifest.get("dtype", "auto"), torch)
  device = "cuda" if torch.cuda.is_available() else "cpu"
  t0 = time.monotonic()
  print(f"[load] Loading {model_id}@{revision} dtype={dtype} device={device}...", flush=True)
  proc = AutoProcessor.from_pretrained(model_id, revision=revision)
  proc.tokenizer.padding_side = "left"
  try:
    net = AutoModelForImageTextToText.from_pretrained(model_id, revision=revision, dtype=dtype).to(device).eval()
  except Exception as e:
    if dtype != torch.float16 and device == "cuda":
      print(f"[load] {dtype} failed ({e}); retrying torch.float16...", flush=True)
      dtype = torch.float16
      net = AutoModelForImageTextToText.from_pretrained(model_id, revision=revision, dtype=dtype).to(device).eval()
    else:
      raise
  print(f"[load] Loaded in {time.monotonic() - t0:.1f}s (dtype={dtype})", flush=True)

  work_dir = resolve_output_dir(args.out_dir)
  out_pages = work_dir / "pages"
  out_pages.mkdir(parents=True, exist_ok=True)
  jsonl_path = work_dir / DEFAULT_RESULTS_NAME

  done = load_done_page_ids(jsonl_path) if args.resume else set()
  if done:
    print(f"[resume] Skipping {len(done)} page(s) already transcribed in {jsonl_path}", flush=True)

  msgs = [{"role": "user", "content": [{"type": "image"}, {"type": "text", "text": prompt_text}]}]
  chat_prompt = proc.apply_chat_template(msgs, tokenize=False, add_generation_prompt=True, enable_thinking=False)

  items = [it for it in manifest.get("items", []) if it["page_id"] not in done]
  n_ok = n_err = 0
  append = bool(args.resume and jsonl_path.is_file() and jsonl_path.stat().st_size)
  mode = "a" if append else "w"
  with jsonl_path.open(mode, encoding="utf-8") as jf:
    for idx, item in enumerate(items, 1):
      pid = item["page_id"]
      img_path = in_dir / item["image_rel"]
      t_p = time.monotonic()
      try:
        im = ocr_mod.prepare_page(str(img_path))
        x = proc(text=[chat_prompt], images=[im], return_tensors="pt", padding=True).to(net.device)
        with torch.no_grad():
          g = net.generate(**x, max_new_tokens=max_new_tokens, do_sample=False)
        gen_ids = g[0, x["input_ids"].shape[1] :]
        text = proc.tokenizer.decode(gen_ids, skip_special_tokens=True).strip()
        (out_pages / f"{pid}.txt").write_text(text + "\n", encoding="utf-8")
        row = {
          **item,
          "status": "ok",
          "dtype": str(dtype),
          "elapsed_s": round(time.monotonic() - t_p, 2),
          "output_tokens": int(len(gen_ids)),
          "text": text,
        }
        n_ok += 1
        print(f"[{idx}/{len(items)}] {pid}: ok ({row['output_tokens']} toks in {row['elapsed_s']}s)", flush=True)
      except Exception as e:
        row = {
          **item,
          "status": "error",
          "elapsed_s": round(time.monotonic() - t_p, 2),
          "error": f"{type(e).__name__}: {e}",
          "traceback": traceback.format_exc()[-1000:],
          "text": "",
        }
        n_err += 1
        print(f"[{idx}/{len(items)}] {pid}: ERROR {row['error']}", flush=True)
      jf.write(json.dumps(row, ensure_ascii=False) + "\n")
      jf.flush()

  print(f"[done] {n_ok} ok, {n_err} error, {len(done)} skipped → {jsonl_path}", flush=True)
  if args.zip_output:
    print(f"[done] results zip → {zip_outputs(work_dir)}", flush=True)


if __name__ == "__main__":
  main()
