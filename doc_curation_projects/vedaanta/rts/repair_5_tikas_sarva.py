#!/usr/bin/env python3
"""Repair residual garbled 5-tIkAH paragraphs directly in RTS sarva-prastutiH."""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
from pathlib import Path
import re
import sys
import threading
from typing import Any, Dict, List, Tuple

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor.commentary.sarva_merger import (
    make_4grams,
    norm_dev_to_slp1,
)
from doc_curation.md.content_processor.details.common import parse_details
from doc_curation_projects.vedaanta.rts.interleave_uttamur import to_manipravala_devanagari
from doc_curation_projects.vedaanta.rts.repair_5_tikas import (
    PDF_DIR,
    _coerce_val,
    garble_severity,
    is_true_garble,
)
from doc_curation_projects.vedaanta.rts.split_5_tikas import (
    ADHIKARA_PAGE_RANGES,
    RTS_BASE,
    SARVA_PRASTUTI_DIR,
    STATE_BASE_DIR,
)

TIKA_SUBSTRINGS = ("सार-दीपिका", "सारास्वादिनी", "सार-प्रकाशिका", "सार-विवरणी")
DEFAULT_JSONL = RTS_BASE / "5-tIkAH/local_raw/gemini_repair_sarva_residuals.jsonl"


def collect_residual_targets(min_severity: int = 1) -> List[Dict[str, Any]]:
    """Collect garbled 5-tIkAH paragraphs in ``sarva-prastutiH/`` grouped by matched PDF page."""
    # Preload 4-gram index for adhikaras that have garbles
    page_4g_by_adh: Dict[int, List[Tuple[int, int, set[str]]]] = {}

    def _get_adh_pages(adh: int) -> List[Tuple[int, int, set[str]]]:
        if adh not in page_4g_by_adh:
            vol, s, e = ADHIKARA_PAGE_RANGES[adh]
            vd = STATE_BASE_DIR / f"word_split_v{vol}"
            lst: List[Tuple[int, int, set[str]]] = []
            for idx in range(s, e + 1):
                fp = vd / f"p{idx:05d}.md"
                if fp.is_file():
                    txt = fp.read_text(encoding="utf-8", errors="ignore")
                    lst.append((vol, idx, make_4grams(norm_dev_to_slp1(txt))))
            page_4g_by_adh[adh] = lst
        return page_4g_by_adh[adh]

    by_page: Dict[Tuple[int, int], Dict[str, Any]] = {}
    for hp in sorted(SARVA_PRASTUTI_DIR.rglob("*.md")):
        txt = hp.read_text(encoding="utf-8")
        if not any(k in txt for k in TIKA_SUBSTRINGS):
            continue
        rel = str(hp.relative_to(SARVA_PRASTUTI_DIR))
        adh = next((int(pt[:2]) for pt in hp.relative_to(SARVA_PRASTUTI_DIR).parts if pt[:2].isdigit()), None)
        if adh is None:
            continue
        tika_blocks = [
            b for b in parse_details(txt, recursive=True, skip_js_includes=True)
            if any(k in b.title for k in TIKA_SUBSTRINGS)
        ]
        for bi, b in enumerate(tika_blocks):
            paras = [x.strip() for x in re.split(r"\n\s*\n", b.body_raw.strip()) if x.strip()]
            bad_paras = []
            for pi, para in enumerate(paras):
                reason = is_true_garble(para)
                if reason:
                    sev = garble_severity(para)
                    if sev >= min_severity:
                        bad_paras.append((pi, para, reason, sev))
            if not bad_paras:
                continue
            fg = make_4grams(norm_dev_to_slp1(b.body))
            best = max(((len(fg & pfg), v, idx) for v, idx, pfg in _get_adh_pages(adh)), default=(0, 0, 0))
            vol, pdf_idx = best[1], best[2]
            if vol <= 0:
                continue
            grp = by_page.setdefault((vol, pdf_idx), {
                "page_id": f"v{vol}_idx{pdf_idx:05d}",
                "vol": vol,
                "pdf_idx": pdf_idx,
                "items": [],
            })
            for pi, para, reason, sev in bad_paras:
                grp["items"].append({
                    "item_key": f"{rel}::b{bi}:p{pi}",
                    "rel_path": rel,
                    "blk_title": b.title.strip(),
                    "blk_idx": bi,
                    "para_idx": pi,
                    "reason": reason,
                    "severity": sev,
                    "text": para,
                })

    targets = list(by_page.values())
    targets.sort(key=lambda r: (r["vol"], r["pdf_idx"]))
    return targets


def _load_done(jsonl_p: Path) -> Dict[str, Dict[str, Any]]:
    done: Dict[str, Dict[str, Any]] = {}
    if not jsonl_p.is_file():
        return done
    for ln in jsonl_p.read_text(encoding="utf-8").splitlines():
        if not ln.strip():
            continue
        try:
            row = json.loads(ln)
        except Exception:
            continue
        if row.get("status") == "ok" and "page_id" in row:
            done[row["page_id"]] = row
    return done


def repair_pages(
    targets: List[Dict[str, Any]],
    jsonl_p: Path,
    *,
    model_id: str = "gemini-4-hydrogen-medium",
    max_workers: int = 4,
    dpi: int = 190,
) -> None:
    import pymupdf
    from PIL import Image
    from doc_curation.pdf.ocr.gemini_repair import agy_generate_fn

    done = _load_done(jsonl_p)
    pending = [t for t in targets if t["page_id"] not in done]
    if not pending:
        print("Nothing pending to repair.")
        return

    jsonl_p.parent.mkdir(parents=True, exist_ok=True)
    pdfs = {v: pymupdf.open(str(PDF_DIR / f"ra-tra-sA_5-commentaries_{v}.pdf")) for v in (1, 2, 3)}
    locks = {v: threading.Lock() for v in (1, 2, 3)}
    wlock = threading.Lock()
    ok_n, err_n, consec = 0, 0, 0

    print(f"Repairing {len(pending)} 5-tIkAH residual pages via agy:{model_id} (done: {len(done)})...", flush=True)

    def _run_one(t: Dict[str, Any]) -> Dict[str, Any]:
        vol, pdf_idx = t["vol"], t["pdf_idx"]
        with locks[vol]:
            pix = pdfs[vol][pdf_idx].get_pixmap(dpi=dpi, colorspace=pymupdf.csRGB)
            im = Image.frombytes("RGB", (pix.width, pix.height), pix.samples)
        expected = [it["item_key"] for it in t["items"]]
        # Use simple short keys in the prompt so Gemini never alters/embellishes long path keys
        short_to_full = {f"item_{ii}": it["item_key"] for ii, it in enumerate(t["items"])}
        items_str = "\n\n".join(
            f"[item_{ii}] ({it['blk_title']}):\n{it['text']}" for ii, it in enumerate(t["items"])
        )
        prompt = (
            "Proofread and repair ONLY the listed OCR-corrupted Maṇipravāḷa (mixed Sanskrit + Tamil) "
            "commentary paragraphs from this scanned page of Śrīmad-Rahasyatrayasāra Vyākhyāna-pañcaka.\n"
            "Rules:\n"
            "- Write Sanskrit words in Devanāgarī and Tamil words in Tamil script (or clean Devanāgarī Maṇipravāḷa).\n"
            "- Fix all mangled ASCII/digits/symbols (`LDITorrib`, `60TCMIT`, `ferfa`, `fasta:`, `@`, `Q`, `a[41`, etc.) against the scan.\n"
            "- Preserve commentary tags like `(सा.दी.)`, `(सा.स्वा.)`, `(सा.प्र.)`, `(सा.वि.)`, `(सा.सं.)` if present.\n"
            f"- Return ONLY a single JSON object mapping each exact key (`{', '.join(short_to_full.keys())}`) to its repaired text.\n\n"
            + items_str
        )
        try:
            raw_txt = agy_generate_fn("agy", None, im, prompt, model_id)
            m = re.search(r"```(?:json)?\s*\n(.*?)\n```", raw_txt or "", flags=re.S)
            if m:
                raw_txt = m.group(1).strip()
            data = json.loads(raw_txt or "{}")
            if isinstance(data, list) and len(data) == len(expected):
                repairs = {k: str(_coerce_val(v, k)).strip() for k, v in zip(expected, data)}
            elif isinstance(data, dict):
                norm_d = {}
                for raw_k, v in data.items():
                    sk = str(raw_k).strip()
                    sk_core = sk.split("]", 1)[0].strip("[] ")
                    full_k = short_to_full.get(sk_core) or short_to_full.get(sk) or sk_core
                    norm_d[full_k] = v
                repairs = {k: str(_coerce_val(norm_d[k], k)).strip() for k in expected if k in norm_d}
            else:
                raise ValueError(f"Unexpected JSON type: {type(data).__name__}")
            if not repairs:
                raise ValueError(f"No matching keys in JSON: {list(data.keys()) if isinstance(data, dict) else data}")
            out_dev: Dict[str, str] = {}
            for k, val in repairs.items():
                orig_s = next(it["text"] for it in t["items"] if it["item_key"] == k)
                dev = to_manipravala_devanagari(val).strip()
                if len(orig_s) > 100 and len(dev) < 0.45 * len(orig_s):
                    raise ValueError(f"Truncated repair for {k}: {len(dev)} < 0.45*{len(orig_s)}")
                out_dev[k] = dev
            return {"page_id": t["page_id"], "vol": vol, "pdf_idx": pdf_idx, "status": "ok", "repairs": out_dev}
        except Exception as exc:
            return {"page_id": t["page_id"], "status": "error", "error": f"{type(exc).__name__}: {str(exc)[:220]}"}

    try:
        with ThreadPoolExecutor(max_workers=max_workers) as pool:
            futs = {pool.submit(_run_one, t): t for t in pending}
            for fut in as_completed(futs):
                row = fut.result()
                with wlock:
                    with jsonl_p.open("a", encoding="utf-8") as fh:
                        fh.write(json.dumps(row, ensure_ascii=False) + "\n")
                    if row["status"] == "ok":
                        ok_n += 1
                        consec = 0
                        print(f"  [ok {ok_n}/{len(pending)}] {row['page_id']} ({len(row['repairs'])} items)", flush=True)
                    else:
                        err_n += 1
                        consec += 1
                        print(f"  [ERR {err_n}] {row['page_id']}: {row['error']}", flush=True)
                        if consec >= 5:
                            for f2 in futs:
                                f2.cancel()
                            raise RuntimeError("Aborting after 5 consecutive errors.")
    finally:
        for d in pdfs.values():
            d.close()


def apply_repairs(jsonl_p: Path, dry_run: bool = False) -> Tuple[int, int]:
    done = _load_done(jsonl_p)
    by_file: Dict[str, Dict[Tuple[int, int], str]] = {}
    for row in done.values():
        for k, val in (row.get("repairs") or {}).items():
            m = re.match(r"^(.*)::b(\d+):p(\d+)$", k)
            if not m:
                continue
            by_file.setdefault(m.group(1), {})[(int(m.group(2)), int(m.group(3)))] = val

    fc = pc = 0
    for rel, rep_map in sorted(by_file.items()):
        hp = SARVA_PRASTUTI_DIR / rel
        if not hp.is_file():
            continue
        raw = hp.read_text(encoding="utf-8")
        tika_blocks = [
            b for b in parse_details(raw, recursive=True, skip_js_includes=True)
            if any(k in b.title for k in TIKA_SUBSTRINGS)
        ]
        repls: List[Tuple[int, int, str]] = []
        for bi, b in enumerate(tika_blocks):
            paras = [x.strip() for x in re.split(r"\n\s*\n", b.body_raw.strip()) if x.strip()]
            changed = False
            for pi in range(len(paras)):
                if (bi, pi) in rep_map and rep_map[(bi, pi)]:
                    paras[pi] = rep_map[(bi, pi)]
                    changed = True
                    pc += 1
            if changed:
                new_body = "\n\n".join(paras)
                repls.append((b.start, b.end, f"<details><summary>{b.title.strip()}</summary>\n\n{new_body}\n</details>"))
        if not repls:
            continue
        out, pos = [], 0
        for s, e, nb in sorted(repls):
            out.append(raw[pos:s])
            out.append(nb)
            pos = e
        out.append(raw[pos:])
        new_raw = "".join(out)
        assert new_raw.count("<details") == new_raw.count("</details>"), hp
        if new_raw != raw:
            fc += 1
            if not dry_run:
                hp.write_text(new_raw, encoding="utf-8")
    print(f"Applied {pc} 5-tIkAH residual repairs across {fc} files (dry_run={dry_run}).")
    return fc, pc


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--stats", action="store_true")
    ap.add_argument("--repair", action="store_true")
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--min-severity", type=int, default=1)
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--model", default="gemini-4-hydrogen-medium")
    ap.add_argument("--jsonl", default=str(DEFAULT_JSONL))
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    jsonl_p = Path(args.jsonl)
    if args.stats:
        targets = collect_residual_targets(min_severity=args.min_severity)
        tot_it = sum(len(t["items"]) for t in targets)
        print(f"5-tIkAH residuals: {len(targets)} pages, {tot_it} paragraphs")
        return 0
    if args.repair:
        targets = collect_residual_targets(min_severity=args.min_severity)
        repair_pages(targets, jsonl_p, model_id=args.model, max_workers=args.workers)
    if args.apply:
        apply_repairs(jsonl_p, dry_run=args.dry_run)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
