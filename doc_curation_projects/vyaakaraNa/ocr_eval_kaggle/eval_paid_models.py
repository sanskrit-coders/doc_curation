#!/usr/bin/env python3
"""Evaluate Antigravity Gemini & Claude Vision models + Drive OCR on 9 benchmark pages (Deva + Mixed + Tamil + Kannada)."""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time
from typing import Dict, List, Tuple

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation_projects.vyaakaraNa.ocr_eval_kaggle.score_eval import GROUND_TRUTH

DATASET_DIR = Path("/tmp/opencode/ocr_eval_dataset")
AGY_BIN = "/opt/ai/antigravity/bin/agy"
DEFAULT_JSONL = Path("/tmp/opencode/ocr_eval_paid_all.jsonl")

PROMPT_TEMPLATE = (
    "Read the scanned page image at {img_path} and transcribe ALL body and footnote text verbatim.\n"
    "Rules:\n"
    "- Preserve the original script(s) verbatim (Devanāgarī, Roman/IAST diacritics, Tamil, Kannada).\n"
    "- Preserve Vedic accent marks (udātta/svarita/anudātta ॒ / ॑) if present.\n"
    "- Output ONLY the transcribed page text (no markdown fences, commentary, or explanations)."
)

# Models & pages to run. For models already evaluated on the 7 Mahābhāṣya pages,
# existing JSONL results are merged and only missing pages (e.g. Kannada) are queried.
MODEL_SUITES: List[Tuple[str, str]] = [
    ("Gemini 4 Neon (low)", "gemini-4-neon-low"),
    ("Gemini 4 Neon (medium)", "gemini-4-neon-medium"),
    ("Gemini 4 Neon (high)", "gemini-4-neon-high"),
    ("Gemini 4 Hydrogen (low)", "gemini-4-hydrogen-low"),
    ("Gemini 4 Hydrogen (medium)", "gemini-4-hydrogen-medium"),
    ("Gemini 4 Hydrogen (high)", "gemini-4-hydrogen-high"),
    ("Gemini 4 Carbon (low)", "gemini-4-carbon-low"),
    ("Gemini 4 Carbon (medium)", "gemini-4-carbon-medium"),
    ("Gemini 3.5 Flash Lite", "gemini-3.5-flash-lite"),
    ("Claude Opus 5.5 (low)", "claude-opus-5-5-low"),
    ("Claude Opus 5.5 (medium)", "claude-opus-5-5-medium"),
    ("Claude Opus 5.5 (high)", "claude-opus-5-5-high"),
    ("Claude Sonnet 5.5 (low)", "claude-sonnet-5-5-low"),
    ("Claude Sonnet 5.5 (medium)", "claude-sonnet-5-5-medium"),
    ("Claude Sonnet 5.5 (high)", "claude-sonnet-5-5-high"),
]


def _run_agy_one(label: str, model_id: str, fname: str, timeout_s: int = 240) -> Dict:
    img_path = DATASET_DIR / fname
    prompt = PROMPT_TEMPLATE.format(img_path=img_path)
    agy_cmd = [
        AGY_BIN,
        "-p", prompt,
        "--dangerously-skip-permissions",
        "--mode", "auto",
        "--model", model_id,
        "--output-format", "json",
    ]
    if shutil.which("systemd-run"):
        cmd = ["systemd-run", "--user", "--scope", "-p", "MemoryMax=4G", "env", "GOMEMLIMIT=3500MiB", *agy_cmd]
    else:
        cmd = agy_cmd

    t0 = time.time()
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout_s)
        dt = round(time.time() - t0, 1)
        if res.returncode != 0:
            return {"model": label, "model_id": model_id, "file": fname, "status": "error", "elapsed_s": dt, "error": (res.stderr or res.stdout)[:240]}
        outer = json.loads(res.stdout)
        txt = str(outer.get("response") or outer.get("result") or outer.get("text") or "").strip()
        return {"model": label, "model_id": model_id, "file": fname, "status": "ok", "elapsed_s": dt, "text": txt}
    except Exception as exc:
        return {"model": label, "model_id": model_id, "file": fname, "status": "error", "elapsed_s": round(time.time() - t0, 1), "error": f"{type(exc).__name__}: {str(exc)[:200]}"}


def seed_existing_7page_results(jsonl_p: Path) -> None:
    """Import already-measured 7-page results into jsonl_p under the matching effort-level labels."""
    if jsonl_p.is_file() and jsonl_p.stat().st_size > 0:
        return
    map_files = [
        (Path("/tmp/opencode/ocr_eval_paid_g4n.jsonl"), "Gemini (4-neon)", "Gemini 4 Neon (low)"),
        (Path("/tmp/opencode/ocr_eval_paid_g4h.jsonl"), "Gemini (4-hydrogen)", "Gemini 4 Hydrogen (low)"),
        (Path("/tmp/opencode/ocr_eval_paid_g35lite.jsonl"), "Gemini (3.5-flash-lite)", "Gemini 3.5 Flash Lite"),
    ]
    rows = []
    for src_p, old_lbl, new_lbl in map_files:
        if not src_p.is_file():
            continue
        for ln in src_p.read_text(encoding="utf-8").splitlines():
            if not ln.strip():
                continue
            r = json.loads(ln)
            if r.get("status") == "ok" and r.get("model") == old_lbl:
                r2 = dict(r)
                r2["model"] = new_lbl
                rows.append(json.dumps(r2, ensure_ascii=False))
    if rows:
        jsonl_p.write_text("\n".join(rows) + "\n", encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--jsonl", default=str(DEFAULT_JSONL))
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--models", default=None, help="Comma-separated substring filter on model_id")
    ap.add_argument("--timeout", type=int, default=240)
    args = ap.parse_args()

    jsonl_p = Path(args.jsonl)
    jsonl_p.parent.mkdir(parents=True, exist_ok=True)
    seed_existing_7page_results(jsonl_p)

    done = set()
    if jsonl_p.is_file():
        for ln in jsonl_p.read_text(encoding="utf-8").splitlines():
            if not ln.strip():
                continue
            r = json.loads(ln)
            if r.get("status") == "ok":
                done.add((r["model"], r["file"]))

    filt = [x.strip() for x in args.models.split(",") if x.strip()] if args.models else None
    jobs = []
    for label, mid in MODEL_SUITES:
        if filt and not any(f in mid for f in filt):
            continue
        for fname in GROUND_TRUTH:
            if (label, fname) not in done:
                jobs.append((label, mid, fname))

    print(f"Pending eval jobs: {len(jobs)} (already done: {len(done)})")
    if not jobs:
        return 0

    wlock = threading.Lock()
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        futs = {pool.submit(_run_agy_one, lbl, mid, fn, args.timeout): (lbl, fn) for lbl, mid, fn in jobs}
        done_n = 0
        for fut in as_completed(futs):
            res = fut.result()
            done_n += 1
            with wlock:
                with jsonl_p.open("a", encoding="utf-8") as fh:
                    fh.write(json.dumps(res, ensure_ascii=False) + "\n")
                st = res["status"]
                print(f"  [{done_n:3d}/{len(jobs)}] {st:5s} {res['model']:28s} {res['file']:20s} ({res['elapsed_s']}s)", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
