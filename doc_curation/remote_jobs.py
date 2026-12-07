"""Packaging and unattended execution for batch jobs on a remote GPU — Kaggle or Colab.

Kaggle batch runs are driven by ``kaggle datasets/kernels push``, and when Kaggle's
batch queue is stalled this module also drives **Kaggle interactive sessions**
unattended via ``create_kernel_session`` + the Jupyter REST/WebSocket API:

- :func:`start_kaggle_session` / :func:`cancel_kaggle_session` — start & tear down a
  Kaggle interactive GPU session without leaving idle GPU quota burning.
- :func:`jupyter_upload_file` / :func:`jupyter_download_file` / :func:`jupyter_exec` —
  transfer files and run code on the live session's Jupyter server.
- :func:`run_on_kaggle_interactive` — end-to-end unattended runner (upload script,
  launch detached process, keepalive + incremental snapshot polling, guaranteed cancel).

Colab needs a self-contained batch zip plus a generated notebook that mounts Drive,
unpacks, runs the job's entrypoint, and hands results back:

- :func:`zip_batch` — zip a staging dir plus extra files/dirs (e.g. the runner script).
- :func:`build_colab_notebook` — write the ``.ipynb`` (GPU check → Drive → unpack →
  optional setup cells → run → collect results).
- :func:`upload_to_drive` — put the zip/notebook in the configured Drive folder.
- :func:`prepare_colab_batch` — the three steps above in one call.

Used by :mod:`doc_curation.pdf.ocr.sansar_ocr`, :mod:`doc_curation.pdf.ocr.datalab_ocr`,
and :mod:`doc_curation.llm.proofreader.kaggle_jobs.kaggle_runner`.

Only the stdlib is imported at module level; ``requests``, ``websocket``, ``kaggle``,
and ``curation_utils.google.drive`` are imported lazily so bare ``doc_curation``
imports stay lightweight in CI.
"""
from __future__ import annotations

import argparse
import base64
import json
import os
import re
import shutil
import subprocess
import sys
import time
import uuid
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Mapping, Sequence

DEFAULT_COLAB_DRIVE_DIR = "MyDrive/remote_jobs"
DEFAULT_GOOGLE_KEY = (
  os.environ.get("REMOTE_JOBS_DRIVE_KEY")
  or os.environ.get("SANSAR_DRIVE_KEY")
  or os.path.expanduser("~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json")
)


@dataclass(frozen=True)
class ColabBatch:
  """Artifacts needed to run a staged batch on a Google Colab GPU runtime."""

  staging_dir: Path
  zip_path: Path
  notebook_path: Path
  drive_file_ids: tuple[str, ...] = ()


def batch_slug(name: str, fallback: str = "remote_batch") -> str:
  """Filesystem/Colab-safe slug for a batch name (``"my book"`` → ``"my_book"``)."""
  slug = re.sub(r"[^0-9A-Za-z_-]+", "_", name or "").strip("_")
  return slug or fallback


def zip_batch(
  staging_dir: str | Path,
  zip_path: str | Path | None = None,
  *,
  zip_name: str = "batch.zip",
  extra_files: Mapping[str, str | Path] | None = None,
  extra_dirs: Mapping[str, str | Path] | None = None,
  skip_suffixes: Sequence[str] = (".zip", ".ipynb"),
  skip_names: Sequence[str] = (),
) -> Path:
  """Zip a staging dir, adding runner scripts (``extra_files``) or whole trees (``extra_dirs``).

  Keys are archive-relative paths, so ``{"infer_x.py": "/repo/.../infer_x.py"}``
  lands the script at the zip root. Previously generated zips/notebooks inside the
  staging dir are skipped so repeated calls stay stable.
  """
  st = Path(staging_dir)
  if not st.is_dir():
    raise FileNotFoundError(f"No staging dir at {st}")
  zp = Path(zip_path) if zip_path else st / zip_name
  skip = {s.lower() for s in skip_suffixes}
  skip_name_set = set(skip_names)
  with zipfile.ZipFile(zp, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for p in sorted(st.rglob("*")):
      if not p.is_file() or p.suffix.lower() in skip or p.name in skip_name_set or p.resolve() == zp.resolve():
        continue
      zf.write(p, p.relative_to(st))
    for rel, src in (extra_files or {}).items():
      src_p = Path(src)
      if not src_p.is_file():
        raise FileNotFoundError(src_p)
      zf.write(src_p, str(rel))
    for rel, src in (extra_dirs or {}).items():
      src_d = Path(src)
      if not src_d.is_dir():
        raise FileNotFoundError(src_d)
      for p in sorted(src_d.rglob("*")):
        if p.is_file() and p.suffix.lower() not in skip:
          zf.write(p, str(Path(rel) / p.relative_to(src_d)))
  return zp


_HEADER = """# __TITLE__

__SUMMARY__

1. **Runtime → Change runtime type → T4 GPU.** A free `T4` is enough; CPU is unusably slow and TPU will not work.
2. Make `__ZIP__` available — drag it into the **Files** pane on the left, or keep it in Drive as `MyDrive/__ZIP__` and let cell 3 find it.
3. **Runtime → Run all.** Work is flushed as it is produced, so after a disconnect run all again to continue.
4. The last cell copies `__RESULTS__` to `__DRIVE_PATH__` (when Drive is mounted) and downloads it.
__NOTES__
To rebuild the batch or fetch the runner script again, use the local ``doc_curation`` CLI documented in the job's README.
"""

_GPU_CHECK = '''#@title 1. Check the runtime is a GPU
!nvidia-smi
import torch

assert torch.cuda.is_available(), (
    "No GPU: Runtime > Change runtime type > T4 GPU, then Runtime > Run all again."
)
print("GPU ready:", torch.cuda.get_device_name(0))
'''

_MOUNT_DRIVE = '''#@title 2. Mount Drive (only needed when the batch zip lives on Drive)
from pathlib import Path

if not Path("/content/drive/MyDrive").is_dir():
    try:
        from google.colab import drive

        drive.mount("/content/drive")
    except Exception as e:  # not on Colab, or Drive auth declined — fall back to the Files pane
        print("Drive not mounted:", e)
print("Drive available:", Path("/content/drive/MyDrive").is_dir())
'''

_UNPACK = '''#@title 3. Locate and unpack the batch
import shutil
import zipfile
from pathlib import Path

ZIP_NAME = "__ZIP__"
BATCH = Path("/content/__SLUG__")
DRIVE = Path("/content/drive/MyDrive")

src = next((p for p in (Path("/content") / ZIP_NAME, DRIVE / ZIP_NAME) if p.is_file()), None)
if src is None and DRIVE.is_dir():
    src = next(iter(sorted(DRIVE.rglob(ZIP_NAME))[:1]), None)
assert src is not None, f"Upload {ZIP_NAME} to /content (left Files pane) and rerun this cell."

if BATCH.exists():
    shutil.rmtree(BATCH)
with zipfile.ZipFile(src) as zf:
    zf.extractall(BATCH)
print("Batch:", src, "->", BATCH)
'''

_RUN = '''#@title __TITLE_N__ Run __ENTRYPOINT__
import subprocess
import sys
from pathlib import Path

OUT = Path("__OUT_DIR__")
OUT.mkdir(parents=True, exist_ok=True)
ARGS = [a.format(BATCH=str(BATCH), OUT=str(OUT)) for a in __ARGS__]
cmd = [sys.executable, str(BATCH / "__ENTRYPOINT__"), *ARGS]
print(" ".join(cmd), flush=True)
proc = subprocess.run(cmd)
assert proc.returncode == 0, f"Remote job failed with exit code {proc.returncode}"
'''

_COLLECT = '''#@title __TITLE_N__ Hand the results back
import shutil
import zipfile
from pathlib import Path

OUT = Path("__OUT_DIR__")
assert OUT.is_dir(), "No results yet — run the previous cell first."
archive = Path("/content/__RESULTS__")
with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for p in sorted(OUT.rglob("*")):
        if p.is_file() and p.suffix != ".zip":
            zf.write(p, p.relative_to(OUT))
print("Results:", archive, f"({archive.stat().st_size / 1e6:.1f} MB)")

dest_dir = Path("/content/drive/MyDrive/__DRIVE_SUBDIR__")
if Path("/content/drive/MyDrive").is_dir():
    dest_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy(archive, dest_dir / archive.name)
    print("Copied to", dest_dir / archive.name)
else:
    print("Drive not mounted; download the zip below.")

try:
    from google.colab import files

    files.download(str(archive))
except Exception as e:
    print(f"Download the file manually: {archive} ({e})")
'''


def _cell(source: str, kind: str = "code") -> dict[str, Any]:
  cell: dict[str, Any] = {
    "cell_type": kind,
    "metadata": {},
    "source": source.splitlines(keepends=True) or [""],
  }
  if kind == "code":
    cell["execution_count"] = None
    cell["outputs"] = []
  return cell


def build_colab_notebook(
  notebook_path: str | Path,
  *,
  title: str,
  entrypoint: str,
  args: Sequence[str] = (),
  batch_name: str | None = None,
  summary: str = "",
  zip_name: str = "batch.zip",
  out_dir: str = "/content/out",
  results_zip: str | None = None,
  setup_cells: Sequence[str] = (),
  notes: Sequence[str] = (),
  drive_dir: str = DEFAULT_COLAB_DRIVE_DIR,
) -> Path:
  """Write a self-contained Colab notebook that runs ``entrypoint`` from ``zip_name``.

  ``args`` may use the ``{BATCH}`` (unpacked batch dir) and ``{OUT}`` (output dir)
  placeholders. ``setup_cells`` are inserted between unpacking and the run (e.g.
  ``pip install`` or adapter download) and must start with a ``#@title`` line.
  """
  slug = batch_slug(batch_name or title)
  results = results_zip or f"{slug}_results.zip"
  drive_sub = drive_dir.split("MyDrive/", 1)[-1].rstrip("/")
  drive_path = f"MyDrive/{drive_sub}" if drive_sub else "MyDrive"

  note_lines = "".join(f"- {n}\n" for n in notes)
  summary_line = summary
  if batch_name and batch_name not in title:
    summary_line = f"{summary} · batch `{batch_name}`" if summary else f"batch `{batch_name}`"
  fill = {
    "__TITLE__": title,
    "__SUMMARY__": summary_line,
    "__ZIP__": zip_name,
    "__SLUG__": slug,
    "__RESULTS__": results,
    "__DRIVE_PATH__": drive_path,
    "__DRIVE_SUBDIR__": drive_sub,
    "__OUT_DIR__": out_dir,
    "__ENTRYPOINT__": entrypoint,
    "__ARGS__": repr([str(a) for a in args]),
    "__NOTES__": f"\n{note_lines}" if note_lines else "",
  }

  def _sub(text: str, extra: Mapping[str, str] | None = None) -> str:
    for key, val in {**fill, **(extra or {})}.items():
      text = text.replace(key, val)
    return text

  setup = [_cell(c) for c in setup_cells]
  run_n = 3 + len(setup) + 1
  collect_n = run_n + 1
  cells = [
    _cell(_sub(_HEADER), "markdown"),
    _cell(_GPU_CHECK),
    _cell(_MOUNT_DRIVE),
    _cell(_sub(_UNPACK)),
    *setup,
    _cell(_sub(_RUN, {"__TITLE_N__": f"{run_n}."})),
    _cell(_sub(_COLLECT, {"__TITLE_N__": f"{collect_n}."})),
  ]

  notebook = {
    "cells": cells,
    "metadata": {
      "accelerator": "GPU",
      "colab": {"provenance": [], "gpuType": "T4", "toc_visible": True},
      "kernelspec": {"display_name": "Python 3", "name": "python3"},
      "language_info": {"name": "python"},
    },
    "nbformat": 4,
    "nbformat_minor": 5,
  }
  nb_path = Path(notebook_path)
  nb_path.parent.mkdir(parents=True, exist_ok=True)
  nb_path.write_text(json.dumps(notebook, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
  return nb_path


def _mime_for(path: Path) -> str:
  # Drive/Colab accept a notebook as plain JSON; octet-stream is the last resort.
  return {".zip": "application/zip", ".ipynb": "application/json"}.get(path.suffix.lower(), "application/octet-stream")


def upload_to_drive(paths: Sequence[str | Path], google_key: str | None = None) -> tuple[str, ...]:
  """Upload artifacts to the configured Drive folder; returns the new file ids.

  Use an OAuth key (as Drive OCR does) — files owned by a service account are
  invisible to your Colab session.
  """
  from curation_utils.google import drive  # extras: googleapiclient

  client = drive.get_cached_client(google_key=google_key or DEFAULT_GOOGLE_KEY)
  ids: list[str] = []
  for path in paths:
    p = Path(path)
    mime = _mime_for(p)
    try:
      res = client.upload(str(p), mime=mime)
    except Exception as e:
      if mime == "application/octet-stream":
        raise
      print(f"[drive] {mime} rejected ({e}); retrying {p.name} as octet-stream", file=sys.stderr)
      res = client.upload(str(p), mime="application/octet-stream")
    ids.append(str(res.get("id", "")))
  return tuple(ids)


def prepare_colab_batch(
  staging_dir: str | Path,
  *,
  entrypoint: str,
  args: Sequence[str] = (),
  title: str,
  batch_name: str | None = None,
  summary: str = "",
  zip_name: str = "batch.zip",
  notebook_name: str = "colab_job.ipynb",
  out_dir: str = "/content/out",
  results_zip: str | None = None,
  setup_cells: Sequence[str] = (),
  notes: Sequence[str] = (),
  extra_files: Mapping[str, str | Path] | None = None,
  extra_dirs: Mapping[str, str | Path] | None = None,
  skip_names: Sequence[str] = (),
  notebook_path: str | Path | None = None,
  drive_dir: str = DEFAULT_COLAB_DRIVE_DIR,
  drive_upload: bool = False,
  google_key: str | None = None,
) -> ColabBatch:
  """Zip a staged batch, write its Colab notebook, and optionally upload both to Drive."""
  st = Path(staging_dir)
  if not st.is_dir():
    raise FileNotFoundError(f"No staging dir at {st}")
  zip_path = zip_batch(
    st, st / zip_name, extra_files=extra_files, extra_dirs=extra_dirs, skip_names=skip_names,
  )
  nb_path = build_colab_notebook(
    Path(notebook_path) if notebook_path else st / notebook_name,
    title=title,
    entrypoint=entrypoint,
    args=args,
    batch_name=batch_name,
    summary=summary,
    zip_name=zip_path.name,
    out_dir=out_dir,
    results_zip=results_zip,
    setup_cells=setup_cells,
    notes=notes,
    drive_dir=drive_dir,
  )
  file_ids = upload_to_drive([zip_path, nb_path], google_key=google_key) if drive_upload else ()
  return ColabBatch(staging_dir=st, zip_path=zip_path, notebook_path=nb_path, drive_file_ids=file_ids)


def unpack_results(zip_path: str | Path, dest_dir: str | Path | None = None) -> Path:
  """Extract a results zip (from Drive/download) and return the directory holding it."""
  zp = Path(zip_path)
  dest = Path(dest_dir) if dest_dir else zp.with_suffix("")
  dest.mkdir(parents=True, exist_ok=True)
  with zipfile.ZipFile(zp) as zf:
    zf.extractall(dest)
  return dest


# ---------------------------------------------------------------------------
# Unattended Kaggle Interactive Session runner (bypasses stuck batch queues)
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class KaggleInteractiveSession:
  """Connection handle for a live Kaggle interactive Jupyter session."""

  slug: str
  session_id: int
  jupyter_url: str
  kernel_id: str


def _find_kaggle_python() -> str:
  """Return a Python interpreter that can ``import kaggle`` & ``kagglesdk``."""
  try:
    import importlib.util

    if importlib.util.find_spec("kaggle") and importlib.util.find_spec("kagglesdk"):
      return sys.executable
  except Exception:
    pass
  kaggle_bin = shutil.which("kaggle") or os.path.expanduser("~/.local/bin/kaggle")
  if kaggle_bin and os.path.isfile(kaggle_bin):
    try:
      first_line = Path(kaggle_bin).read_text(encoding="utf-8", errors="ignore").splitlines()[0]
      if first_line.startswith("#!"):
        cand = first_line[2:].strip().split()[0]
        if cand and os.path.isfile(cand):
          return cand
    except Exception:
      pass
  return sys.executable


def _run_kaggle_sdk_json(code: str, *, timeout_s: int = 180) -> dict[str, Any]:
  """Execute a small ``kagglesdk`` snippet using the interpreter that has ``kaggle`` installed."""
  py = _find_kaggle_python()
  proc = subprocess.run([py, "-c", code], capture_output=True, text=True, timeout=timeout_s)
  if proc.returncode != 0:
    raise RuntimeError(f"kaggle sdk call failed (rc={proc.returncode}): {(proc.stderr or proc.stdout).strip()[:400]}")
  for line in reversed(proc.stdout.splitlines()):
    line = line.strip()
    if line.startswith("{") and line.endswith("}"):
      return json.loads(line)
  raise RuntimeError(f"kaggle sdk call returned no JSON payload: {proc.stdout[-300:]}")


def start_kaggle_session(
  slug: str,
  *,
  machine_shape: str = "NvidiaTeslaT4",
  kernel_type: str = "script",
  language: str = "python",
  enable_internet: bool = True,
  wait_timeout_s: int = 180,
) -> KaggleInteractiveSession:
  """Start a Kaggle interactive session and wait until its Jupyter proxy is ready."""
  import requests  # lazy optional dep

  code = f"""
import json, time, kaggle
from kagglesdk.kernels.types.kernels_api_service import ApiCreateKernelSessionRequest
from kagglesdk.common.types.operations_service import GetOperationRequest

a = kaggle.api
a.authenticate()
with a.build_kaggle_client() as c:
  req = ApiCreateKernelSessionRequest()
  req.slug = {slug!r}
  req.language = {language!r}
  req.kernel_type = {kernel_type!r}
  req.machine_shape = {machine_shape!r}
  req.enable_internet = {bool(enable_internet)!r}
  op = c.kernels.kernels_api_client.create_kernel_session(req)
  meta = op.metadata or {{}}
  sid = int(meta.get("kernelSessionId") or str(op.name).rsplit("/", 1)[-1])
  deadline = time.monotonic() + {int(wait_timeout_s)}
  while not op.done and time.monotonic() < deadline:
    time.sleep(4)
    g = GetOperationRequest()
    g.name = op.name
    op = c.common.operations_client.get_operation(g)
  if not op.done:
    raise RuntimeError(f"Timed out waiting for Kaggle session {{sid}}")
  if op.error:
    raise RuntimeError(f"Kaggle session {{sid}} error: {{op.error}}")
  resp = op.response or {{}}
  print(json.dumps({{"session_id": sid, "jupyter_url": resp.get("jupyterUrl", "")}}))
"""
  info = _run_kaggle_sdk_json(code, timeout_s=wait_timeout_s + 60)
  jurl = str(info.get("jupyter_url") or "").rstrip("/")
  sid = int(info["session_id"])
  if not jurl:
    raise RuntimeError(f"Kaggle session {sid} returned empty jupyterUrl")

  ks = requests.get(f"{jurl}/api/kernels", timeout=20).json()
  if ks:
    kid = str(ks[0]["id"])
  else:
    kid = str(requests.post(f"{jurl}/api/kernels", json={"name": "python3"}, timeout=20).json()["id"])
  return KaggleInteractiveSession(slug=slug, session_id=sid, jupyter_url=jurl, kernel_id=kid)


def cancel_kaggle_session(session_id: int) -> dict[str, Any]:
  """Cancel a Kaggle interactive session immediately to stop GPU quota usage."""
  code = f"""
import json, kaggle
from kagglesdk.kernels.types.kernels_api_service import ApiCancelKernelSessionRequest
a = kaggle.api
a.authenticate()
with a.build_kaggle_client() as c:
  req = ApiCancelKernelSessionRequest()
  req.kernel_session_id = {int(session_id)}
  c.kernels.kernels_api_client.cancel_kernel_session(req)
  print(json.dumps({{"cancelled": True, "session_id": {int(session_id)}}}))
"""
  return _run_kaggle_sdk_json(code, timeout_s=60)


def jupyter_upload_file(
  session: KaggleInteractiveSession,
  local_path: str | Path,
  remote_path: str | None = None,
) -> str:
  """Upload a local text or binary file into ``/kaggle/working/<remote_path>``."""
  import requests

  lp = Path(local_path)
  if not lp.is_file():
    raise FileNotFoundError(lp)
  rpath = (remote_path or lp.name).lstrip("/")
  raw = lp.read_bytes()
  try:
    payload = {"type": "file", "format": "text", "content": raw.decode("utf-8")}
  except UnicodeDecodeError:
    payload = {"type": "file", "format": "base64", "content": base64.b64encode(raw).decode("ascii")}
  resp = requests.put(f"{session.jupyter_url}/api/contents/{rpath}", json=payload, timeout=60)
  if resp.status_code not in (200, 201):
    raise RuntimeError(f"Jupyter upload {rpath} failed ({resp.status_code}): {resp.text[:240]}")
  return rpath


def jupyter_download_file(
  session: KaggleInteractiveSession,
  remote_path: str,
  local_path: str | Path,
) -> Path | None:
  """Download ``/kaggle/working/<remote_path>`` if present; returns ``None`` on 404."""
  import requests

  rpath = remote_path.lstrip("/")
  resp = requests.get(f"{session.jupyter_url}/api/contents/{rpath}", timeout=60)
  if resp.status_code == 404:
    return None
  if resp.status_code != 200:
    raise RuntimeError(f"Jupyter download {rpath} failed ({resp.status_code}): {resp.text[:240]}")
  data = resp.json()
  content = data.get("content")
  fmt = data.get("format", "text")
  lp = Path(local_path)
  lp.parent.mkdir(parents=True, exist_ok=True)
  if fmt == "base64":
    lp.write_bytes(base64.b64decode(content or ""))
  else:
    lp.write_text(str(content or ""), encoding="utf-8")
  return lp


def jupyter_exec(
  session: KaggleInteractiveSession,
  code: str,
  *,
  timeout_s: int = 120,
) -> str:
  """Execute ``code`` on the live Jupyter kernel over WebSocket and return captured stream output."""
  import websocket  # websocket-client

  ws_url = session.jupyter_url.replace("https://", "wss://").replace("http://", "ws://")
  ws_url = f"{ws_url}/api/kernels/{session.kernel_id}/channels"
  ws = websocket.create_connection(ws_url, timeout=timeout_s)
  msg_id = str(uuid.uuid4())
  try:
    ws.send(json.dumps({
      "header": {
        "msg_id": msg_id,
        "username": "doc_curation",
        "session": str(uuid.uuid4()),
        "msg_type": "execute_request",
        "version": "5.3",
      },
      "parent_header": {},
      "metadata": {},
      "content": {
        "code": code,
        "silent": False,
        "store_history": False,
        "user_expressions": {},
        "allow_stdin": False,
      },
    }))
    chunks: list[str] = []
    while True:
      msg = json.loads(ws.recv())
      if msg.get("parent_header", {}).get("msg_id") != msg_id:
        continue
      mtype = msg.get("msg_type")
      if mtype == "stream":
        chunks.append(str(msg.get("content", {}).get("text", "")))
      elif mtype == "error":
        c = msg.get("content", {})
        raise RuntimeError(f"Jupyter execution error: {c.get('ename')}: {c.get('evalue')}")
      elif mtype == "status" and msg.get("content", {}).get("execution_state") == "idle":
        break
    return "".join(chunks)
  finally:
    ws.close()


def run_on_kaggle_interactive(
  slug: str,
  script_path: str | Path,
  *,
  out_dir: str | Path,
  output_files: Sequence[str] = (),
  extra_uploads: Mapping[str, str | Path] | None = None,
  machine_shape: str = "NvidiaTeslaT4",
  log_name: str = "run.log",
  poll_interval_s: float = 60.0,
  max_wait_s: float = 10800.0,
  auto_cancel: bool = True,
  progress_cb: Callable[[dict[str, Any]], None] | None = None,
) -> dict[str, Any]:
  """Run a Python script end-to-end on a Kaggle interactive GPU session (unattended).

  Uploads ``script_path`` + ``extra_uploads``, launches it detached so websocket blips
  cannot abort it, polls PID liveness (acting as session keepalive) while incrementally
  downloading ``log_name`` and ``output_files`` into ``out_dir``, and cancels the
  session in ``finally`` so GPU quota is never leaked.
  """
  out_p = Path(out_dir)
  out_p.mkdir(parents=True, exist_ok=True)
  session = start_kaggle_session(slug, machine_shape=machine_shape)
  downloaded: dict[str, str] = {}
  pid: int | None = None
  completed = False
  try:
    remote_script = jupyter_upload_file(session, script_path)
    for rel, src in (extra_uploads or {}).items():
      jupyter_upload_file(session, src, remote_path=rel)

    done_marker = f"/kaggle/working/.{Path(remote_script).stem}.done"
    launch_code = (
      "import os, subprocess\n"
      f"if os.path.exists({done_marker!r}): os.remove({done_marker!r})\n"
      f"cmd = ['bash', '-lc', 'python3 -u /kaggle/working/{remote_script} > /kaggle/working/{log_name} 2>&1; "
      f"rc=$?; echo $rc > {done_marker}']\n"
      "p = subprocess.Popen(cmd, start_new_session=True)\n"
      "print(f'PID={p.pid}')\n"
    )
    launch_out = jupyter_exec(session, launch_code)
    m = re.search(r"PID=(\d+)", launch_out)
    if not m:
      raise RuntimeError(f"Failed to parse launched PID from: {launch_out!r}")
    pid = int(m.group(1))

    t0 = time.monotonic()
    consec_err = 0
    while (time.monotonic() - t0) < max_wait_s:
      try:
        probe_code = (
          "import os\n"
          f"if os.path.exists({done_marker!r}):\n"
          "  print('DONE')\n"
          f"elif not os.path.exists('/proc/{pid}/stat'):\n"
          "  print('DONE')\n"
          "else:\n"
          f"  st = open('/proc/{pid}/stat').read().split(') ')[-1].split()[0]\n"
          "  print('DONE' if st == 'Z' else 'ALIVE')\n"
        )
        st = jupyter_exec(session, probe_code, timeout_s=30)
        alive = "ALIVE" in st and "DONE" not in st
        consec_err = 0
      except Exception:
        consec_err += 1
        if consec_err >= 5:
          break
        alive = True

      for rfile in (log_name, *output_files):
        try:
          lp = jupyter_download_file(session, rfile, out_p / Path(rfile).name)
          if lp is not None:
            downloaded[rfile] = str(lp)
        except Exception:
          pass

      if progress_cb is not None:
        progress_cb({"elapsed_s": round(time.monotonic() - t0, 1), "alive": alive, "downloaded": dict(downloaded)})
      if not alive:
        completed = True
        break
      time.sleep(poll_interval_s)

    for rfile in (log_name, *output_files):
      try:
        lp = jupyter_download_file(session, rfile, out_p / Path(rfile).name)
        if lp is not None:
          downloaded[rfile] = str(lp)
      except Exception:
        pass
  finally:
    if auto_cancel:
      try:
        cancel_kaggle_session(session.session_id)
      except Exception:
        pass

  return {
    "slug": slug,
    "session_id": session.session_id,
    "pid": pid,
    "completed": completed,
    "downloaded": downloaded,
  }


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(description="Remote GPU job utilities (Kaggle interactive sessions).")
  sub = parser.add_subparsers(dest="cmd", required=True)

  p_run = sub.add_parser("kaggle-run", help="Run a Python script unattended on a Kaggle interactive GPU session.")
  p_run.add_argument("--slug", required=True, help="Existing Kaggle kernel slug (owner/kernel-name).")
  p_run.add_argument("--script", required=True, help="Local Python script to upload and run.")
  p_run.add_argument("--out-dir", required=True, help="Local directory for downloaded logs and outputs.")
  p_run.add_argument("--output-file", action="append", default=[], help="Remote filename(s) under /kaggle/working to download.")
  p_run.add_argument("--machine-shape", default="NvidiaTeslaT4", help="NvidiaTeslaT4 | NvidiaTeslaP100 | Tpu1VmV38")
  p_run.add_argument("--poll-interval", type=float, default=60.0)
  p_run.add_argument("--max-wait", type=float, default=10800.0)
  p_run.add_argument("--no-cancel", action="store_true", help="Leave the Kaggle session running on exit.")

  p_can = sub.add_parser("kaggle-cancel", help="Cancel a Kaggle interactive session by session_id.")
  p_can.add_argument("--session-id", type=int, required=True)

  args = parser.parse_args(argv)
  if args.cmd == "kaggle-cancel":
    print(json.dumps(cancel_kaggle_session(args.session_id), indent=2))
    return 0

  res = run_on_kaggle_interactive(
    args.slug,
    args.script,
    out_dir=args.out_dir,
    output_files=args.output_file,
    machine_shape=args.machine_shape,
    poll_interval_s=args.poll_interval,
    max_wait_s=args.max_wait,
    auto_cancel=not args.no_cancel,
    progress_cb=lambda st: print(f"[{st['elapsed_s']}s] alive={st['alive']} files={list(st['downloaded'])}", flush=True),
  )
  print(json.dumps(res, indent=2))
  return 0 if res["completed"] else 1


if __name__ == "__main__":
  raise SystemExit(main())
