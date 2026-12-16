"""Remote GPU multimodal runner for ``unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF`` via ``llama.cpp``.

Reads ``manifest.json`` from ``/kaggle/input``, ``/content``, ``/content/drive/MyDrive`` or an
explicit path, launches ``llama-server`` with CUDA 12.8 across the available T4 GPUs (falling back
to 8B Q4_K_M on a single GPU such as a free Colab T4), executes each scan OCR / verification task
sequentially (supporting multiple full/crop views per task and optional JSON mode), and flushes
outputs to ``<out-dir>/qwen_vl_results.jsonl`` (``--out-dir``, else ``/kaggle/working`` or cwd).

``--resume`` skips tasks already finished in the JSONL, so a dropped Colab session continues where
it stopped.
"""
from __future__ import annotations

import base64
import io
import json
import os
import re
import subprocess
import tarfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

LLAMA_TAG = "b12844"
_THINK_RE = re.compile(r"<think>.*?</think>", flags=re.S)
_FENCE_RE = re.compile(r"^```(?:json)?\s*|\s*```$", flags=re.I)


def locate_manifest(explicit: str | None = None) -> Path:
  if explicit:
    p = Path(explicit)
    return p / "manifest.json" if p.is_dir() else p
  for root in ("/kaggle/input", "/content/drive/MyDrive", "/content", "."):
    if not os.path.isdir(root):
      continue
    for dp, dns, fns in os.walk(root):
      dns[:] = [d for d in dns if not d.startswith(".") and d not in {"proc", "sys", "node_modules"}]
      if "manifest.json" in fns:
        return Path(dp) / "manifest.json"
  raise FileNotFoundError(
    "Could not locate manifest.json under /kaggle/input, /content or /content/drive/MyDrive; "
    "pass it explicitly."
  )


def resolve_out_dir(explicit: str | None = None) -> Path:
  """Pick the output dir: explicit → ``QWEN_VL_OUTPUT_DIR`` → ``/kaggle/working`` → cwd."""
  if explicit:
    return Path(explicit).expanduser()
  env = os.environ.get("QWEN_VL_OUTPUT_DIR")
  if env:
    return Path(env).expanduser()
  if Path("/kaggle/working").is_dir():
    return Path("/kaggle/working")
  return Path(".")


def load_done_task_ids(jsonl_path: Path) -> set[str]:
  """Task ids already finished OK in an earlier (possibly truncated) run."""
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
    if rec.get("status") == "ok" and rec.get("task_id"):
      done.add(str(rec["task_id"]))
  return done


def parse_args(argv: list[str] | None = None):
  import argparse

  ap = argparse.ArgumentParser(description="Run Qwen3-VL over a staged scan batch via llama.cpp.")
  ap.add_argument("manifest", nargs="?", help="staged manifest.json (or its directory)")
  ap.add_argument("--out-dir", default=None, help="results dir; default /kaggle/working or cwd")
  ap.add_argument("--resume", action="store_true", help="skip tasks already OK in the results JSONL")
  return ap.parse_args(argv)


def download_file(url: str, dest: Path) -> None:
  print(f"[dl] {url} -> {dest}", flush=True)
  req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
  with urllib.request.urlopen(req, timeout=240) as resp, dest.open("wb") as out:
    while True:
      chunk = resp.read(1024 * 1024)
      if not chunk:
        break
      out.write(chunk)


def setup_llama_server(work_dir: Path, tag: str = LLAMA_TAG) -> tuple[Path, str]:
  bin_dir = work_dir / "llama_bin"
  bin_dir.mkdir(parents=True, exist_ok=True)
  base_url = f"https://github.com/ggml-org/llama.cpp/releases/download/{tag}"
  for asset in (
    f"llama-{tag}-bin-ubuntu-cuda-12.8-x64.tar.gz",
    f"cudart-llama-{tag}-bin-ubuntu-cuda-12.8-x64.tar.gz",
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
  if srv is None:
    raise FileNotFoundError(f"llama-server not found under {bin_dir}")
  srv.chmod(0o755)
  ld_path = ":".join(sorted(lib_dirs))
  if os.environ.get("LD_LIBRARY_PATH"):
    ld_path = f"{ld_path}:{os.environ['LD_LIBRARY_PATH']}"
  return srv, ld_path


def download_hf_file(repo_id: str, filename: str, cache_dir: Path) -> Path:
  from huggingface_hub import hf_hub_download

  t0 = time.monotonic()
  print(f"[hf] Downloading {repo_id}/{filename}...", flush=True)
  p = Path(hf_hub_download(repo_id=repo_id, filename=filename, local_dir=str(cache_dir)))
  print(f"[hf] Ready {p} ({p.stat().st_size / 1e9:.2f} GB) in {time.monotonic() - t0:.1f}s", flush=True)
  return p


def wait_for_server(proc: subprocess.Popen[Any], log_path: Path, port: int, timeout_s: int = 300) -> None:
  t0 = time.monotonic()
  url = f"http://127.0.0.1:{port}/health"
  while time.monotonic() - t0 < timeout_s:
    if proc.poll() is not None:
      tail = log_path.read_text(encoding="utf-8", errors="replace")[-3000:] if log_path.is_file() else ""
      raise RuntimeError(f"llama-server exited early ({proc.returncode}):\n{tail}")
    try:
      with urllib.request.urlopen(url, timeout=3) as resp:
        if resp.status == 200:
          print(f"[server] Healthy in {time.monotonic() - t0:.1f}s", flush=True)
          return
    except Exception:
      pass
    time.sleep(2.0)
  tail = log_path.read_text(encoding="utf-8", errors="replace")[-3000:] if log_path.is_file() else ""
  raise TimeoutError(f"llama-server timed out after {timeout_s}s:\n{tail}")


def encode_image_data_url(img_path: Path, max_dim: int = 2400) -> str:
  from PIL import Image

  with Image.open(img_path) as im:
    rgb = im.convert("RGB")
    w, h = rgb.size
    if max(w, h) > max_dim:
      scale = max_dim / float(max(w, h))
      rgb = rgb.resize((max(1, int(w * scale)), max(1, int(h * scale))), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    rgb.save(buf, format="JPEG", quality=90)
    b64 = base64.b64encode(buf.getvalue()).decode("ascii")
  return f"data:image/jpeg;base64,{b64}"


def parse_json_maybe(raw: str) -> Any | None:
  txt = _FENCE_RE.sub("", _THINK_RE.sub("", raw or "").strip()).strip()
  try:
    return json.loads(txt)
  except Exception:
    s, e = txt.find("{"), txt.rfind("}")
    if s != -1 and e > s:
      try:
        return json.loads(txt[s : e + 1])
      except Exception:
        pass
  return None


def detect_gpu_count() -> int:
  res = subprocess.run(["nvidia-smi", "-L"], capture_output=True, text=True, check=False)
  if res.returncode != 0:
    return 0
  return sum(1 for ln in res.stdout.splitlines() if ln.strip().startswith("GPU "))


def main(argv: list[str] | None = None) -> int:
  args = parse_args(argv)
  subprocess.run(["nvidia-smi"], check=False)
  gpu_count = detect_gpu_count()
  print(f"[gpu] detected_gpus={gpu_count}", flush=True)
  manifest_path = locate_manifest(args.manifest)
  in_dir = manifest_path.parent
  manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

  default_repo = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF" if gpu_count >= 2 else "unsloth/Qwen3-VL-8B-Instruct-GGUF"
  default_file = "Qwen3-VL-30B-A3B-Instruct-Q4_K_M.gguf" if gpu_count >= 2 else "Qwen3-VL-8B-Instruct-Q4_K_M.gguf"
  gguf_repo = str(manifest.get("gguf_repo") or default_repo)
  gguf_file = str(manifest.get("gguf_file") or default_file)
  mmproj_repo = str(manifest.get("mmproj_repo") or gguf_repo)
  mmproj_file = str(manifest.get("mmproj_file") or "mmproj-F16.gguf")
  if gpu_count < 2 and "30B" in gguf_file:
    print(f"[gpu] Single GPU ({gpu_count}); switching from {gguf_file} to 8B Q4_K_M to fit 16 GB VRAM", flush=True)
    gguf_repo = "unsloth/Qwen3-VL-8B-Instruct-GGUF"
    gguf_file = "Qwen3-VL-8B-Instruct-Q4_K_M.gguf"
    mmproj_repo = gguf_repo
    mmproj_file = "mmproj-F16.gguf"

  work_dir = Path("/tmp/qwen_vl_work")
  work_dir.mkdir(parents=True, exist_ok=True)
  srv_bin, ld_path = setup_llama_server(work_dir, tag=str(manifest.get("llama_tag") or LLAMA_TAG))
  gguf_path = download_hf_file(gguf_repo, gguf_file, work_dir / "models")
  mmproj_path = download_hf_file(mmproj_repo, mmproj_file, work_dir / "models")

  max_image_dim = int(manifest.get("max_image_dim", 2400))
  max_tokens = int(manifest.get("max_tokens", 3072))
  tensor_split = str(manifest.get("tensor_split") or "42,58").strip() if gpu_count >= 2 else ""
  port = 8081

  env = dict(os.environ)
  env["LD_LIBRARY_PATH"] = ld_path
  srv_log = work_dir / "llama_server.log"
  cmd = [
    str(srv_bin), "-m", str(gguf_path), "--mmproj", str(mmproj_path),
    "-ngl", "99", "-sm", "layer", "-c", "16384", "-np", "1",
    "-fa", "auto", "-ctk", "q8_0", "-ctv", "q8_0",
    "--host", "127.0.0.1", "--port", str(port),
  ]
  if tensor_split:
    cmd.extend(["-ts", tensor_split])

  out_dir = resolve_out_dir(args.out_dir)
  out_dir.mkdir(parents=True, exist_ok=True)
  out_jsonl = out_dir / "qwen_vl_results.jsonl"

  log_fh = srv_log.open("w", encoding="utf-8")
  proc = subprocess.Popen(cmd, stdout=log_fh, stderr=subprocess.STDOUT, env=env)
  try:
    wait_for_server(proc, srv_log, port)
    done = load_done_task_ids(out_jsonl) if args.resume else set()
    if done:
      print(f"[resume] Skipping {len(done)} finished task(s) in {out_jsonl}", flush=True)
    tasks = [t for t in manifest.get("tasks", []) if t.get("task_id") not in done]
    append = bool(args.resume and out_jsonl.is_file() and out_jsonl.stat().st_size)
    with out_jsonl.open("a" if append else "w", encoding="utf-8") as fh:
      for idx, t in enumerate(tasks, 1):
        t0 = time.monotonic()
        tid = t["task_id"]
        parts: list[dict[str, Any]] = [
          {"type": "image_url", "image_url": {"url": encode_image_data_url(in_dir / rel, max_dim=max_image_dim)}}
          for rel in t.get("image_rels", [])
        ]
        parts.append({"type": "text", "text": t["prompt"]})
        msgs: list[dict[str, Any]] = []
        if t.get("system_prompt"):
          msgs.append({"role": "system", "content": t["system_prompt"]})
        msgs.append({"role": "user", "content": parts})

        payload: dict[str, Any] = {"model": "local", "messages": msgs, "temperature": 0.0, "max_tokens": max_tokens}
        if t.get("json_mode"):
          payload["response_format"] = {"type": "json_object"}
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        req = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions", data=body, headers={"Content-Type": "application/json"}, method="POST")
        try:
          with urllib.request.urlopen(req, timeout=480) as resp:
            data = json.loads(resp.read().decode("utf-8"))
          raw = data["choices"][0]["message"]["content"] or ""
          clean = _THINK_RE.sub("", raw).strip()
          row = {
            "task_id": tid,
            "status": "ok",
            "elapsed_s": round(time.monotonic() - t0, 2),
            "raw_text": clean,
            "parsed_json": parse_json_maybe(clean) if t.get("json_mode") else None,
          }
          print(f"[{idx}/{len(tasks)}] {tid}: ok in {row['elapsed_s']}s", flush=True)
        except Exception as exc:  # noqa: BLE001
          row = {"task_id": tid, "status": "error", "elapsed_s": round(time.monotonic() - t0, 2), "error": str(exc), "raw_text": ""}
          print(f"[{idx}/{len(tasks)}] {tid}: ERROR {exc}", flush=True)
        fh.write(json.dumps(row, ensure_ascii=False) + "\n")
        fh.flush()
    return 0
  finally:
    proc.terminate()
    try:
      proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
      proc.kill()
    log_fh.close()


if __name__ == "__main__":
  raise SystemExit(main())
