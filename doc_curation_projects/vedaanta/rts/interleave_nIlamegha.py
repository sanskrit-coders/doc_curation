#!/usr/bin/env python3
"""Interleave missing nIlameghAnuvAdaH (00..05) & fill untranslated blocks in RTS sarva-prastutiH.

Uses the cleaned nIlameghAnuvAdaH source text (00..05) alongside Gemini 4 Neon (agy)
to align exact Sanskrit clauses to each missing विश्वास-प्रस्तुतिः cluster (repairing
minor OCR artifacts in nIlameghAnuvAdaH), translates any remaining untranslated
Maṇipravāḷa clusters across 00..32 into Sanskrit, and inserts them immediately after
विश्वास-प्रस्तुतिः with summary ``नीलमेघः (सं) (यान्त्रिक-पाठः)``.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
from pathlib import Path
import re
import sys
import threading
from typing import Any, Dict, List, Optional, Sequence, Tuple

import regex

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor.commentary.lemma_aligner import strip_frontmatter
from doc_curation.md.content_processor.details.common import split_details_and_gaps

RTS_BASE = Path(
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/"
    "venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH"
)
SARVA_DIR = RTS_BASE / "sarva-prastutiH"
NL_DIR = RTS_BASE / "nIlameghAnuvAdaH"
DEFAULT_JSONL = Path("/tmp/opencode/rts_nilamegha_fill.jsonl")
NL_AUTO_TITLE = "नीलमेघः (सं) (यान्त्रिक-पाठः)"

_TAMIL_RE = regex.compile(
    r"[ऩऴऱऎऒ]|(?:इल्लै|आगवुम्|ऎऩ्|उळ्ळ|कूड|सॆय्|पण्ण|बोदु|मुडिय|वेण्डु|पोले|माट्ट|कण्ड|सॊल्|आऩ|इरुक्कु|गिऱ|गिऩ्ऱ)"
)


def is_manipravala_or_tamil(text: str) -> bool:
    s = regex.sub(r"\+\+\+\([^)]*\)\+\+\+", "", text)
    return bool(_TAMIL_RE.search(s))


def clean_nl_source(raw: str, is_adh0: bool = False) -> str:
    _, body = strip_frontmatter(raw)
    lines: List[str] = []
    for ln in body.splitlines():
        s = ln.strip()
        if not s:
            lines.append("")
            continue
        if re.match(r"^(?:\[\[P?\d+\]\]|\d{1,3}|[०-९]{1,3})$", s):
            continue
        if re.match(
            r"^(?:श्रीः|अथ श्रीरहस्यत्रयसारः|श्रीमद्रहस्यत्रयसारे|प्रथम उपोद्घाताधिकारः|"
            r"उपोद्घाताधिकारः|सारनिष्कर्षाधिकार|प्रधान\s*प्रतितन्त्राधिकार|"
            r"अर्थपञ्चकाधिकार|तत्त्वत्रयाधिकार|श्रीमते निगमान्त|श्रीमते रामानुजाय|"
            r"श्रीमते हयवदन|इति श्रीकवितार्किक|---)",
            s,
        ):
            continue
        if is_adh0 and (s.startswith("[^") or s.startswith(">") or re.search(r"[ऩऴऱऎऒ]", s)):
            continue
        s = re.sub(r"\[\[P?\d+\]\]\s*", "", s)
        lines.append(s)
    txt = "\n".join(lines)
    txt = re.sub(r"-\s*\n\s*", "", txt)
    txt = re.sub(r"\n{3,}", "\n\n", txt)
    return txt.strip()


def _load_file_clusters(md_path: Path) -> List[Dict[str, Any]]:
    raw = md_path.read_text(encoding="utf-8")
    _, body = strip_frontmatter(raw)
    pieces = split_details_and_gaps(body, skip_js_includes=False)
    clusters: List[Dict[str, Any]] = []
    cur: Optional[Dict[str, Any]] = None
    for b, _ in pieces:
        if b is None:
            continue
        t = b.title.strip()
        if t.startswith("विश्वास-प्रस्तुतिः"):
            if cur is not None:
                clusters.append(cur)
            cur = {
                "idx": len(clusters),
                "vp": b.body_raw.strip(),
                "mula": "",
                "en": "",
                "has_nl": False,
            }
        elif cur is not None:
            if t.startswith("मूलम्"):
                mb = b.body_raw.strip()
                if mb:
                    cur["mula"] = f"{cur['mula']}\n\n{mb}".strip() if cur["mula"] else mb
            elif t == "English":
                eb = b.body_raw.strip()
                if eb and not cur["en"]:
                    cur["en"] = eb
            elif t.startswith("नीलमेघः"):
                cur["has_nl"] = True
    if cur is not None:
        clusters.append(cur)
    return clusters


def collect_missing_tasks() -> List[Dict[str, Any]]:
    """Collect per-file tasks for 00..05 and remaining Maṇipravāḷa gaps in 06..32."""
    nl_sources: Dict[int, Path] = {
        0: NL_DIR / "alt/00/00_guruparamparAsAraH.md",
        1: NL_DIR / "1_arthAnushAsana-vibhAgaH/01_upodghAtAdhikAraH.md",
        2: NL_DIR / "1_arthAnushAsana-vibhAgaH/02_sAraniShkarShAdhikAraH.md",
        3: NL_DIR / "1_arthAnushAsana-vibhAgaH/03_pradhAnapratitantrAdhikAraH.md",
        4: NL_DIR / "1_arthAnushAsana-vibhAgaH/04_arthapanchakAdhikAraH.md",
        5: NL_DIR / "1_arthAnushAsana-vibhAgaH/05_tattvatrayAdhikAraH.md",
    }

    tasks: List[Dict[str, Any]] = []
    for p in sorted(SARVA_DIR.rglob("*.md")):
        if p.name == "_index.md":
            continue
        rel = p.relative_to(SARVA_DIR)
        # infer adhikara number
        m_adh = re.search(r"/(\d{2})_|\b(\d{2})_", "/" + str(rel))
        adh_num = int(m_adh.group(1) or m_adh.group(2)) if m_adh else -1
        clusters = _load_file_clusters(p)
        missing = []
        for c in clusters:
            if c["has_nl"]:
                continue
            vp = c["vp"]
            # Always skip trivial colophons/invocations
            if vp.startswith("इति ") or vp.startswith("॥ इति") or vp.startswith("॥ श्रीः") or vp.startswith("श्रीमते "):
                continue
            if adh_num in nl_sources:
                # In 00..05, process all non-colophon clusters (or Maṇipravāḷa/verse clusters)
                if re.fullmatch(r"\d+\s+[^\n]{1,40}", vp) and not is_manipravala_or_tamil(vp):
                    continue
                missing.append(c)
            else:
                # In 06..32, process Maṇipravāḷa/Tamil clusters missing नीलमेघः (सं)
                if is_manipravala_or_tamil(vp):
                    missing.append(c)
        if not missing:
            continue

        nl_text = ""
        if adh_num in nl_sources:
            nl_text = clean_nl_source(nl_sources[adh_num].read_text(encoding="utf-8"), is_adh0=(adh_num == 0))

        # Chunk missing clusters into <= 25 per LLM call so prompts stay compact
        for start in range(0, len(missing), 25):
            chunk = missing[start : start + 25]
            tasks.append({
                "task_id": f"{rel}::{start}",
                "rel_path": str(rel),
                "adh_num": adh_num,
                "nl_source_text": nl_text,
                "clusters": chunk,
            })
    return tasks


def build_prompt(task: Dict[str, Any]) -> str:
    nl_src = task["nl_source_text"]
    cl_lines = []
    for c in task["clusters"]:
        en_part = f"\n  English hint: {c['en'][:400]}" if c["en"] else ""
        cl_lines.append(f"[{c['idx']}]\n  विश्वास-प्रस्तुतिः: {c['vp']}{en_part}")

    src_section = (
        f"\nNĪLAMEGHĀCHĀRYA SANSKRIT TRANSLATION SOURCE (for adhikāra {task['adh_num']:02d}):\n"
        f"---\n{nl_src}\n---\n"
        if nl_src
        else "\n(No Nīlameghāchārya source excerpt available for this block — translate faithfully from विश्वास-प्रस्तुतिः into clear classical Sanskrit prose/verse matching Nīlameghāchārya's style.)\n"
    )

    return (
        "You are aligning and filling in Nīlameghāchārya's Sanskrit translation (`नीलमेघः (सं)`) "
        "for Vedānta Deśika's Maṇipravāḷa Śrīmad-Rahasyatrayasāra.\n"
        "For each numbered cluster `[idx]` below:\n"
        "1. If the NĪLAMEGHĀCHĀRYA source contains the corresponding Sanskrit translation (even as part of a longer paragraph), "
        "extract ONLY the exact sentence/clause(s) corresponding to that `[idx]` cluster, repairing any obvious OCR glitches "
        "(e.g. `fazara` -> `पेरिय-तिरुमोऴि`, `कौपीत कित्राह्मणा` -> `कौषीतकि-ब्राह्मणा`, stray page numbers/symbols) while preserving Nīlameghāchārya's wording.\n"
        "2. If Nīlameghāchārya skipped/omitted that cluster AND `विश्वास-प्रस्तुतिः` contains Maṇipravāḷa/Tamil text (not already pure Sanskrit), "
        "produce a faithful, accurate Sanskrit translation in the same concise classical Sanskrit style (keeping `+++(...)+++` glosses or inline citations clean).\n"
        "3. ONLY if `विश्वास-प्रस्तुतिः` is ALREADY pure Sanskrit (e.g., a standalone Sanskrit pramāṇa śloka or bare Sanskrit heading) AND Nīlameghāchārya has no separate translation for it, return `\"\"` (empty string).\n"
        "Output ONLY a single JSON object mapping string index keys (e.g. `\"0\"`, `\"1\"`) to the Sanskrit string (Devanāgarī only, clean dandas `।`/`॥`, no markdown fences).\n"
        f"{src_section}\n"
        "TARGET CLUSTERS:\n" + "\n\n".join(cl_lines)
    )


def load_done(jsonl_path: Path) -> Dict[str, Dict[str, Any]]:
    done: Dict[str, Dict[str, Any]] = {}
    if not jsonl_path.is_file():
        return done
    for line in jsonl_path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            row = json.loads(line)
        except Exception:
            continue
        if row.get("status") == "ok" and "task_id" in row:
            done[row["task_id"]] = row
    return done


def run_tasks(
    tasks: List[Dict[str, Any]],
    jsonl_path: Path,
    *,
    model_id: str = "gemini-4-neon-low",
    max_workers: int = 2,
    limit: int = 0,
) -> None:
    from doc_curation.pdf.ocr.gemini_repair import agy_generate_fn

    jsonl_path.parent.mkdir(parents=True, exist_ok=True)
    done = load_done(jsonl_path)
    pending = [t for t in tasks if t["task_id"] not in done]
    if limit > 0:
        pending = pending[:limit]
    if not pending:
        print("Nothing pending.")
        return

    print(f"Running Gemini 4 Neon ({model_id}) on {len(pending)} tasks (already done: {len(done)})...")
    lock = threading.Lock()
    ok_n, err_n, consec_err = 0, 0, 0

    def _run_one(task: Dict[str, Any]) -> Dict[str, Any]:
        prompt = build_prompt(task)
        try:
            import subprocess
            cmd = [
                "systemd-run", "--user", "--scope", "-p", "MemoryMax=4G",
                "env", "GOMEMLIMIT=3500MiB",
                "/opt/ai/antigravity/bin/agy",
                "-p", prompt,
                "--dangerously-skip-permissions",
                "--mode", "auto",
                "--model", model_id,
                "--output-format", "json",
            ]
            proc = subprocess.run(cmd, capture_output=True, text=True, timeout=240, check=False)
            if proc.returncode != 0:
                raise RuntimeError(f"agy exit {proc.returncode}: {proc.stderr[:200]}")
            outer = json.loads(proc.stdout)
            raw_text = str(outer.get("response") or outer.get("result") or outer.get("text") or "").strip()
            m = re.search(r"```(?:json)?\s*\n(.*?)\n```", raw_text, flags=re.S)
            if m:
                raw_text = m.group(1).strip()
            elif "{" in raw_text and "}" in raw_text:
                raw_text = raw_text[raw_text.find("{") : raw_text.rfind("}") + 1]
            data = json.loads(raw_text)
            norm = {str(k): str(v).strip() for k, v in data.items()}
            return {
                "task_id": task["task_id"],
                "rel_path": task["rel_path"],
                "status": "ok",
                "repairs": norm,
            }
        except Exception as exc:
            return {
                "task_id": task["task_id"],
                "rel_path": task["rel_path"],
                "status": "error",
                "error": f"{type(exc).__name__}: {str(exc)[:220]}",
            }

    with ThreadPoolExecutor(max_workers=max_workers) as pool:
        futs = {pool.submit(_run_one, t): t for t in pending}
        for fut in as_completed(futs):
            res = fut.result()
            with lock:
                with jsonl_path.open("a", encoding="utf-8") as fh:
                    fh.write(json.dumps(res, ensure_ascii=False) + "\n")
                if res["status"] == "ok":
                    ok_n += 1
                    consec_err = 0
                    print(f"  [ok {ok_n}/{len(pending)}] {res['task_id']} ({len(res['repairs'])} keys)", flush=True)
                else:
                    err_n += 1
                    consec_err += 1
                    print(f"  [ERR {err_n}] {res['task_id']}: {res['error']}", flush=True)
                    if consec_err >= 3:
                        for f2 in futs:
                            f2.cancel()
                        raise RuntimeError("Aborting after 3 consecutive errors.")
    print(f"Finished: ok={ok_n}, err={err_n}, total_done={len(done)+ok_n}")


def apply_results(jsonl_path: Path, dry_run: bool = False) -> Tuple[int, int]:
    done = load_done(jsonl_path)
    by_rel: Dict[str, Dict[int, str]] = {}
    for row in done.values():
        rel = row["rel_path"]
        slot = by_rel.setdefault(rel, {})
        for k, v in row["repairs"].items():
            if v and v.strip():
                slot[int(k)] = v.strip()

    files_changed = 0
    blocks_inserted = 0

    for rel, mapping in sorted(by_rel.items()):
        md_path = SARVA_DIR / rel
        if not md_path.is_file():
            continue
        raw = md_path.read_text(encoding="utf-8")
        fm, body = strip_frontmatter(raw)
        pieces = split_details_and_gaps(body, skip_js_includes=False)

        existing_nl: set[int] = set()
        ci = -1
        for b, _ in pieces:
            if b is None:
                continue
            t = b.title.strip()
            if t.startswith("विश्वास-प्रस्तुतिः"):
                ci += 1
            elif ci >= 0 and t.startswith("नीलमेघः"):
                existing_nl.add(ci)

        new_chunks: List[str] = []
        ci = -1
        file_ins = 0
        for b, seg in pieces:
            if b is None:
                new_chunks.append(seg)
                continue
            new_chunks.append(b.raw)
            t = b.title.strip()
            if t.startswith("विश्वास-प्रस्तुतिः"):
                ci += 1
                if ci not in existing_nl and ci in mapping:
                    nl_body = mapping[ci]
                    nl_block = f"\n\n<details><summary>{NL_AUTO_TITLE}</summary>\n\n{nl_body}\n</details>"
                    new_chunks.append(nl_block)
                    file_ins += 1
                    blocks_inserted += 1

        if file_ins:
            new_body = re.sub(r"\n{3,}", "\n\n", "".join(new_chunks)).strip() + "\n"
            new_txt = f"{fm}\n{new_body}" if fm else new_body
            if new_txt != raw:
                files_changed += 1
                if not dry_run:
                    md_path.write_text(new_txt, encoding="utf-8")
                print(f"  {rel}: +{file_ins} blocks")

    print(f"Applied नीलमेघः (सं) (यान्त्रिक-पाठः): files_changed={files_changed}, blocks_inserted={blocks_inserted} (dry_run={dry_run})")
    return files_changed, blocks_inserted


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--stats", action="store_true")
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--workers", type=int, default=2)
    ap.add_argument("--model", default="gemini-4-neon-low")
    ap.add_argument("--jsonl", default=str(DEFAULT_JSONL))
    args = ap.parse_args()

    jsonl_p = Path(args.jsonl)
    if args.apply:
        apply_results(jsonl_p, dry_run=args.dry_run)
        return 0

    tasks = collect_missing_tasks()
    tot_cl = sum(len(t["clusters"]) for t in tasks)
    print(f"Collected {len(tasks)} tasks ({tot_cl} missing clusters across 00..32).")
    for t in tasks[:10]:
        print(f"  {t['task_id']} (clusters={len(t['clusters'])}, nl_len={len(t['nl_source_text'])})")
    if args.stats:
        return 0

    run_tasks(tasks, jsonl_p, model_id=args.model, max_workers=args.workers, limit=args.limit)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
