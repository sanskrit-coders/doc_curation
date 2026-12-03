"""Kaggle 2xT4 benchmark for Qwen3-VL (30B-A3B Q4_K_M on 2xT4 and 8B Q4_K_M on 1xT4) via llama.cpp."""
from __future__ import annotations

import base64
import io
import json
import os
import re
import subprocess
import tarfile
import time
import traceback
import urllib.request
from pathlib import Path

from PIL import Image

LLAMA_TAG = "b12844"
_THINK_RE = re.compile(r"<think>.*?</think>", flags=re.S)

OCR_PROMPT = (
  "Transcribe all text printed on this page accurately in reading order, preserving every script "
  "(English, Roman IAST diacritics like ā ī ū ṛ ṅ ñ ṭ ḍ ṇ ś ṣ ḥ ṃ, Devanagari Sanskrit/Hindi, "
  "Vedic accent marks if printed, Tamil script if present), punctuation, and footnotes at the bottom. "
  "Do not translate, summarize, or omit anything. Output only the transcribed text."
)

IN_DIR = Path("/kaggle/input")
IMGS = sorted(IN_DIR.rglob("*.png"))
OUT_JSONL = Path("/kaggle/working/qwen3vl_ocr_eval.jsonl")


def download_file(url: str, dest: Path) -> None:
  print(f"[dl] {url} -> {dest}", flush=True)
  req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
  with urllib.request.urlopen(req, timeout=240) as resp, dest.open("wb") as out:
    while True:
      chunk = resp.read(1024 * 1024)
      if not chunk:
        break
      out.write(chunk)


def setup_llama_server(work_dir: Path) -> tuple[Path, str]:
  bin_dir = work_dir / "llama_bin"
  bin_dir.mkdir(parents=True, exist_ok=True)
  base_url = f"https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_TAG}"
  for asset in (
    f"llama-{LLAMA_TAG}-bin-ubuntu-cuda-12.8-x64.tar.gz",
    f"cudart-llama-{LLAMA_TAG}-bin-ubuntu-cuda-12.8-x64.tar.gz",
  ):
    tgz = work_dir / asset
    if not tgz.is_file():
      download_file(f"{base_url}/{asset}", tgz)
    with tarfile.open(tgz, "r:gz") as tf:
      tf.extractall(bin_dir)
  srv = None
  lib_dirs: set[str] = set()
  for p in bin_dir.rglob("*"):
    if p.name == "llama-server" and p.is_file():
      srv = p
      lib_dirs.add(str(p.parent))
    elif ".so" in p.name and p.is_file():
      lib_dirs.add(str(p.parent))
  assert srv is not None
  srv.chmod(0o755)
  ld_path = ":".join(sorted(lib_dirs))
  if os.environ.get("LD_LIBRARY_PATH"):
    ld_path = f"{ld_path}:{os.environ['LD_LIBRARY_PATH']}"
  return srv, ld_path


def download_hf(repo: str, fname: str, cache_dir: Path) -> Path:
  from huggingface_hub import hf_hub_download
  t0 = time.monotonic()
  p = Path(hf_hub_download(repo_id=repo, filename=fname, local_dir=str(cache_dir)))
  print(f"[hf] {repo}/{fname} ({p.stat().st_size/1e9:.2f} GB) in {time.monotonic()-t0:.1f}s", flush=True)
  return p


def encode_data_url(img_path: Path, max_dim: int = 2000) -> str:
  with Image.open(img_path) as im:
    rgb = im.convert("RGB")
    w, h = rgb.size
    if max(w, h) > max_dim:
      sc = max_dim / float(max(w, h))
      rgb = rgb.resize((max(1, int(w * sc)), max(1, int(h * sc))), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    rgb.save(buf, format="JPEG", quality=92)
    return "data:image/jpeg;base64," + base64.b64encode(buf.getvalue()).decode("ascii")


def wait_server(proc, log_p: Path, port: int, timeout_s: int = 300) -> None:
  t0 = time.monotonic()
  while time.monotonic() - t0 < timeout_s:
    if proc.poll() is not None:
      raise RuntimeError(f"llama-server died ({proc.returncode}):\n{log_p.read_text()[-2000:]}")
    try:
      with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=3) as r:
        if r.status == 200:
          print(f"[server] healthy in {time.monotonic()-t0:.1f}s", flush=True)
          return
    except Exception:
      pass
    time.sleep(2.0)
  raise TimeoutError("llama-server timeout")


def run_model(fh, srv_bin: Path, ld_path: str, work_dir: Path, label: str, repo: str, gguf: str, mmproj: str, tensor_split: str, port: int) -> None:
  print(f"\n=== [{label}] ===", flush=True)
  t_load = time.monotonic()
  m_path = download_hf(repo, gguf, work_dir / "models")
  mm_path = download_hf(repo, mmproj, work_dir / "models")
  env = dict(os.environ)
  env["LD_LIBRARY_PATH"] = ld_path
  if not tensor_split:
    env["CUDA_VISIBLE_DEVICES"] = "0"
  cmd = [
    str(srv_bin), "-m", str(m_path), "--mmproj", str(mm_path),
    "-ngl", "99", "-sm", "layer", "-c", "8192", "-np", "1",
    "-fa", "auto", "-ctk", "q8_0", "-ctv", "q8_0",
    "--host", "127.0.0.1", "--port", str(port),
  ]
  if tensor_split:
    cmd.extend(["-ts", tensor_split])
  log_p = work_dir / f"srv_{port}.log"
  log_fh = log_p.open("w", encoding="utf-8")
  proc = subprocess.Popen(cmd, stdout=log_fh, stderr=subprocess.STDOUT, env=env)
  try:
    wait_server(proc, log_p, port)
    load_s = time.monotonic() - t_load
    for img_p in IMGS:
      t0 = time.monotonic()
      try:
        payload = {
          "model": "local",
          "messages": [{
            "role": "user",
            "content": [
              {"type": "image_url", "image_url": {"url": encode_data_url(img_p)}},
              {"type": "text", "text": OCR_PROMPT},
            ],
          }],
          "temperature": 0.0,
          "max_tokens": 3072,
        }
        req = urllib.request.Request(
          f"http://127.0.0.1:{port}/v1/chat/completions",
          data=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
          headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=300) as resp:
          data = json.loads(resp.read().decode("utf-8"))
        txt = _THINK_RE.sub("", data["choices"][0]["message"]["content"]).strip()
        dt = time.monotonic() - t0
        print(f"  {img_p.name}: {dt:.1f}s, len={len(txt)}", flush=True)
        fh.write(json.dumps({"model": label, "file": img_p.name, "status": "ok", "load_s": round(load_s, 1), "elapsed_s": round(dt, 1), "text": txt}, ensure_ascii=False) + "\n")
        fh.flush()
      except Exception as e:
        dt = time.monotonic() - t0
        print(f"  {img_p.name}: ERR {e}", flush=True)
        fh.write(json.dumps({"model": label, "file": img_p.name, "status": "error", "elapsed_s": round(dt, 1), "error": traceback.format_exc()}, ensure_ascii=False) + "\n")
        fh.flush()
  finally:
    proc.terminate()
    try:
      proc.wait(timeout=15)
    except Exception:
      proc.kill()
    log_fh.close()
    # Remove large GGUF after run so disk stays free for second model
    for p in (m_path, mm_path):
      try:
        p.unlink()
      except Exception:
        pass


subprocess.run(["nvidia-smi"], check=False)
work_dir = Path("/tmp/qwen3vl_eval_work")
work_dir.mkdir(parents=True, exist_ok=True)
srv_bin, ld_path = setup_llama_server(work_dir)

with OUT_JSONL.open("w", encoding="utf-8") as fh:
  for label, repo, gguf, mmproj, ts, port in [
    ("unsloth/Qwen3-VL-8B-Instruct-GGUF (Q4_K_M, P100)", "unsloth/Qwen3-VL-8B-Instruct-GGUF", "Qwen3-VL-8B-Instruct-Q4_K_M.gguf", "mmproj-F16.gguf", "", 8081),
    ("unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF (UD-Q2_K_XL, P100)", "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF", "Qwen3-VL-30B-A3B-Instruct-UD-Q2_K_XL.gguf", "mmproj-F16.gguf", "", 8082),
  ]:
    try:
      run_model(fh, srv_bin, ld_path, work_dir, label, repo, gguf, mmproj, ts, port)
    except Exception:
      print(f"[FATAL {label}]:", traceback.format_exc(), flush=True)
      fh.write(json.dumps({"model": label, "status": "fatal", "error": traceback.format_exc()}, ensure_ascii=False) + "\n")
      fh.flush()

print("ALL DONE!", flush=True)
