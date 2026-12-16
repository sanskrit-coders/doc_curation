"""Remote VLM batch footnote-audit script (targets Kaggle 2×T4; also finds staged input on Colab).

Inspects staged 400/800 dpi bottom-cropped footnote scan images alongside each
page's ``[^id]:`` drafts from ``audit_manifest.json`` and writes incremental
JSON verdicts (``/kaggle/working/footnote_diffs.jsonl``, or ``--output-dir``)
without modifying prose outside footnotes.

Downloads prebuilt ``llama.cpp`` CUDA 12.8 binaries and runs a multimodal
``Qwen3-VL`` GGUF + ``mmproj`` server across 2×T4 GPUs with continuous
batching (layer split with configurable tensor split so GPU 0 keeps headroom
for vision encoder projections and activations). The tensor split is tuned for
two GPUs, so a single-GPU Colab T4 is not a drop-in substitute for this job.
"""
from __future__ import annotations

import argparse
import base64
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any

LLAMA_TAG = "b12844"
LLAMA_BASE_URL = f"https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_TAG}"
LLAMA_ASSETS = (
  f"llama-{LLAMA_TAG}-bin-ubuntu-cuda-12.8-x64.tar.gz",
  f"cudart-llama-{LLAMA_TAG}-bin-ubuntu-cuda-12.8-x64.tar.gz",
)

_THINK_RE = re.compile(r"<think>.*?</think>", flags=re.S)
_FENCE_RE = re.compile(r"^```(?:json)?\s*|\s*```$", flags=re.I)

SYS_PROMPT = """You audit OCR-transcribed footnotes (`[^id]: ...`) from P. V. Kane's *History of Dharmaśāstra* against scanned page crop images.
Return ONLY a single valid JSON object matching this schema (no markdown fences, no commentary):
{"results": [{"fn_id": str, "status": "ok"|"patch"|"replace"|"print_typo"|"not_on_page"|"unclear", "patches": [{"old": str, "new": str}], "full_text": null|str, "note": str}]}

RULES:
1. Match each `fn_id` to its printed footnote number in Image 1 (and Image 2 if the footnote wraps onto the next page). For `ambiguous_window: true` candidates whose number is NOT printed on the provided image(s), set `"status": "not_on_page"`, `"patches": []`, `"full_text": null`, `"note": ""`.
2. Check EVERY glyph in Devanāgarī, Roman/IAST diacritics (`ā ī ū ṛ ṝ ḷ ṅ ñ ṭ ḍ ṇ ś ṣ ṁ ḥ`), English words, abbreviations (`स्मृतिच.`, `व्य. प्र.`, `q.`), punctuation (`।`, `॥`, `.`), and verse/page references against the scan.
3. Keep JSON ultra-concise:
   - Leave `"note": ""` EXCEPT when `status` is `"unclear"` or `"print_typo"`.
   - NEVER emit identity patches (`"old" == "new"`). If `raw_def` already matches the scan (and has no `[[OLD|NEW]]`), return `"status": "ok"`, `"patches": []`, `"full_text": null`, `"note": ""`.
4. Existing `[[OLD|NEW]]` wrappers inside `raw_def`:
   - NEVER return `"status": "ok"` when `raw_def` still contains `[[OLD|NEW]]`.
   - Check BOTH `OLD` and `NEW` against the scan: emit `"status": "patch"` with `"old": "[[OLD|NEW]]"`, `"new": "NEW"` ONLY if `NEW` matches paper (or fix to what is actually printed on paper); ONLY use `"status": "print_typo"` (preserving `[[PRINTED|INTENDED]]`) when the PRINTED SCAN ITSELF literally prints a typo.
5. Prefer `"status": "patch"` with exact unique substrings (`"old"` verbatim from `raw_def`, `"new"` corrected) for 1-6 localized fixes. Use `"status": "replace"` with `"full_text"` (complete body WITHOUT `[^id]:` prefix) ONLY when the draft ends abridged (`...`) or is heavily corrupted; keep `...` when the scan itself prints `...`.
6. Conservative accuracy rule: assume `raw_def` is mostly right unless an OCR defect (missing text, wrong numeral/letter, garbled word, or clear `[[OLD|NEW]]` fix) is UNMISTAKABLY visible on the scan. Preserve valid Sanskrit sandhi/samāsa and Pāli/Prakrit forms as printed (e.g. `पुप्फं`, `कोशमकोशः`, `वाथ`, `विप्रायत्तावुभौ`, `श्रेणीपूगव्रात`); if a smudged/tiny conjunct could match `raw_def`, keep `raw_def` as `"ok"` rather than guessing a non-word (`आदृष्टत`). Never split intact words, duplicate tokens, or invent words obscured by a BORI stamp or smudge (use `"unclear"`).
7. Never add Sanskrit hyphenation `-`, never summarize, preserve any fenced ASCII box diagrams intact (fixing only misspelled words inside), and never emit anything except the JSON object."""


def locate_input_dir(explicit: str | None = None) -> Path:
  if explicit:
    return Path(explicit)
  for root in ("/kaggle/input", "/content/drive/MyDrive", "/content", "."):
    if not os.path.isdir(root):
      continue
    for dp, _, fns in os.walk(root):
      if "audit_manifest.json" in fns:
        return Path(dp)
  raise FileNotFoundError(
    "Could not locate audit_manifest.json under /kaggle/input, /content or /content/drive/MyDrive; "
    "pass --input-dir explicitly."
  )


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
  assets = (
    f"llama-{tag}-bin-ubuntu-cuda-12.8-x64.tar.gz",
    f"cudart-llama-{tag}-bin-ubuntu-cuda-12.8-x64.tar.gz",
  )
  for asset in assets:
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
  print(f"[hf] Ready: {p} ({p.stat().st_size / 1e9:.2f} GB) in {time.monotonic() - t0:.1f}s", flush=True)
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


def encode_image_data_url(img_path: Path, max_dim: int = 2600) -> str:
  from PIL import Image

  with Image.open(img_path) as im:
    rgb = im.convert("RGB")
    w, h = rgb.size
    if max(w, h) > max_dim:
      scale = max_dim / float(max(w, h))
      rgb = rgb.resize((max(1, int(w * scale)), max(1, int(h * scale))), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    rgb.save(buf, format="JPEG", quality=88)
    b64 = base64.b64encode(buf.getvalue()).decode("ascii")
  return f"data:image/jpeg;base64,{b64}"


def build_user_content(
  task: dict[str, Any],
  in_dir: Path,
  max_image_dim: int,
  next_max_dim: int | None = None,
) -> list[dict[str, Any]]:
  parts: list[dict[str, Any]] = []
  img1 = in_dir / (task.get("image_800") or task["image_400"])
  parts.append({"type": "image_url", "image_url": {"url": encode_image_data_url(img1, max_dim=max_image_dim)}})
  next_rel = task.get("next_image_800") or task.get("next_image_400")
  if next_rel and (in_dir / next_rel).is_file():
    dim2 = min(max_image_dim, next_max_dim or 1400)
    parts.append(
      {
        "type": "image_url",
        "image_url": {"url": encode_image_data_url(in_dir / next_rel, max_dim=dim2)},
      }
    )
  payload = {
    "md_rel": task["md_rel"],
    "page": task["page"],
    "has_next_page_image": bool(next_rel),
    "footnotes": task["footnotes"],
  }
  parts.append({"type": "text", "text": json.dumps(payload, ensure_ascii=False)})
  return parts


def parse_vlm_json(raw: str) -> dict[str, Any]:
  txt = _THINK_RE.sub("", raw or "").strip()
  txt = _FENCE_RE.sub("", txt).strip()
  try:
    return json.loads(txt)
  except json.JSONDecodeError:
    s, e = txt.find("{"), txt.rfind("}")
    if s != -1 and e > s:
      return json.loads(txt[s : e + 1])
    raise


def query_llama_task(
  task: dict[str, Any],
  *,
  in_dir: Path,
  port: int,
  max_tokens: int,
  max_image_dim: int,
  next_max_image_dim: int = 1400,
) -> tuple[dict[str, Any] | None, str | None]:
  url = f"http://127.0.0.1:{port}/v1/chat/completions"
  dim_schedule = [
    (max_image_dim, min(max_image_dim, next_max_image_dim)),
    (min(max_image_dim, 1500), min(max_image_dim, 1100)),
  ]
  last_err = "invalid_json"
  for attempt, (d1, d2) in enumerate(dim_schedule):
    u_content = build_user_content(task, in_dir, max_image_dim=d1, next_max_dim=d2)
    body = json.dumps(
      {
        "model": "local",
        "messages": [
          {"role": "system", "content": SYS_PROMPT},
          {"role": "user", "content": u_content},
        ],
        "temperature": 0.0,
        "max_tokens": max_tokens,
        "response_format": {"type": "json_object"},
      },
      ensure_ascii=False,
    ).encode("utf-8")
    req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json"}, method="POST")
    try:
      with urllib.request.urlopen(req, timeout=480) as resp:
        data = json.loads(resp.read().decode("utf-8"))
      raw = data["choices"][0]["message"]["content"] or ""
      parsed = parse_vlm_json(raw)
      if isinstance(parsed.get("results"), list):
        cleaned = []
        for it in parsed["results"]:
          if not isinstance(it, dict):
            continue
          patches = [p for p in (it.get("patches") or []) if isinstance(p, dict) and p.get("old") != p.get("new")] if isinstance(it.get("patches"), list) else []
          it_c = dict(it)
          it_c["patches"] = patches
          if it_c.get("status") == "patch" and not patches:
            it_c["status"] = "ok"
          cleaned.append(it_c)
        return {
          "task_id": task["task_id"],
          "md_rel": task["md_rel"],
          "page": task["page"],
          "results": cleaned,
        }, None
      last_err = f"missing_results_list: {raw[:200]}"
    except urllib.error.HTTPError as he:
      err_txt = he.read().decode("utf-8", errors="replace")
      last_err = f"HTTP {he.code}: {err_txt[:300]}"
    except Exception as exc:  # noqa: BLE001
      last_err = str(exc)
    if attempt == len(dim_schedule) - 1:
      return None, last_err
  return None, last_err


def main(argv: list[str] | None = None) -> int:
  ap = argparse.ArgumentParser()
  ap.add_argument("--input-dir", default=None)
  ap.add_argument(
    "--output-dir", default="/kaggle/working" if Path("/kaggle/working").is_dir() else ".",
    help="results dir; defaults to /kaggle/working on Kaggle, cwd on Colab",
  )
  args = ap.parse_args(argv)

  subprocess.run(["nvidia-smi"], check=False)
  in_dir = locate_input_dir(args.input_dir)
  out_dir = Path(args.output_dir)
  out_dir.mkdir(parents=True, exist_ok=True)

  cfg_fp = in_dir / "job_config.json"
  cfg = json.loads(cfg_fp.read_text(encoding="utf-8")) if cfg_fp.is_file() else {}
  tasks: list[dict[str, Any]] = json.loads((in_dir / "audit_manifest.json").read_text(encoding="utf-8"))
  offset = int(cfg.get("task_offset", 0))
  max_tasks = int(cfg.get("max_tasks", 0))
  if offset:
    tasks = tasks[offset:]
  if max_tasks > 0:
    tasks = tasks[:max_tasks]

  out_jsonl = out_dir / "footnote_diffs.jsonl"
  done_ids: set[str] = set()
  if out_jsonl.is_file():
    for ln in out_jsonl.read_text(encoding="utf-8").splitlines():
      if ln.strip():
        try:
          done_ids.add(json.loads(ln)["task_id"])
        except Exception:
          pass
  pending = [t for t in tasks if t["task_id"] not in done_ids]
  print(f"[start] total={len(tasks)}, resuming={len(done_ids)}, pending={len(pending)}", flush=True)
  if not pending:
    return 0

  work_dir = Path("/tmp/kane_vlm_work")
  work_dir.mkdir(parents=True, exist_ok=True)
  srv_bin, ld_path = setup_llama_server(work_dir, tag=str(cfg.get("llama_tag") or LLAMA_TAG))
  gguf_path = download_hf_file(
    str(cfg.get("gguf_repo") or "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF"),
    str(cfg.get("gguf_file") or "Qwen3-VL-30B-A3B-Instruct-Q4_K_M.gguf"),
    work_dir / "models",
  )
  mmproj_path = download_hf_file(
    str(cfg.get("mmproj_repo") or "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF"),
    str(cfg.get("mmproj_file") or "mmproj-F16.gguf"),
    work_dir / "models",
  )

  n_parallel = int(cfg.get("n_parallel", 2))
  ctx_per_slot = int(cfg.get("ctx_per_slot", 12288))
  max_tokens = int(cfg.get("max_tokens", 3072))
  max_image_dim = int(cfg.get("max_image_dim", 2200))
  next_max_image_dim = int(cfg.get("next_max_image_dim", 1400))
  tensor_split = str(cfg.get("tensor_split") or "42,58").strip()
  port = 8081

  env = dict(os.environ)
  env["LD_LIBRARY_PATH"] = ld_path
  srv_log = work_dir / "llama_server.log"
  cmd = [
    str(srv_bin),
    "-m",
    str(gguf_path),
    "--mmproj",
    str(mmproj_path),
    "-ngl",
    "99",
    "-sm",
    "layer",
    "-c",
    str(ctx_per_slot * n_parallel),
    "-np",
    str(n_parallel),
    "-fa",
    "auto",
    "-ctk",
    "q8_0",
    "-ctv",
    "q8_0",
    "--host",
    "127.0.0.1",
    "--port",
    str(port),
  ]
  if tensor_split:
    cmd.extend(["-ts", tensor_split])
  print(f"[server] {' '.join(cmd)}", flush=True)
  log_fh = srv_log.open("w", encoding="utf-8")
  proc = subprocess.Popen(cmd, stdout=log_fh, stderr=subprocess.STDOUT, env=env)
  try:
    wait_for_server(proc, srv_log, port)
    err_path = out_dir / "errors.jsonl"
    ok_n, err_n = 0, 0
    t0 = time.monotonic()
    with ThreadPoolExecutor(max_workers=n_parallel) as pool, out_jsonl.open("a", encoding="utf-8") as fh_ok, err_path.open("a", encoding="utf-8") as fh_err:
      futs = {
        pool.submit(
          query_llama_task,
          t,
          in_dir=in_dir,
          port=port,
          max_tokens=max_tokens,
          max_image_dim=max_image_dim,
          next_max_image_dim=next_max_image_dim,
        ): t
        for t in pending
      }
      for fut in as_completed(futs):
        t = futs[fut]
        res, err = fut.result()
        if res is not None:
          fh_ok.write(json.dumps(res, ensure_ascii=False) + "\n")
          fh_ok.flush()
          ok_n += 1
        else:
          fh_err.write(json.dumps({"task_id": t["task_id"], "error": err}, ensure_ascii=False) + "\n")
          fh_err.flush()
          err_n += 1
        done = ok_n + err_n
        if done % 5 == 0 or done == len(pending):
          el = time.monotonic() - t0
          print(f"[progress] {done}/{len(pending)} ok={ok_n} err={err_n} ({el:.1f}s, {done / max(el / 60, 1e-3):.1f} pages/min)", flush=True)
    summary = {"total": len(tasks), "ok": ok_n, "err": err_n, "elapsed_s": round(time.monotonic() - t0, 1)}
    (out_dir / "run_summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print("[DONE]", json.dumps(summary), flush=True)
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
