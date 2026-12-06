#!/usr/bin/env python3
"""Targeted Gemini 4 Neon repair for garbled mADa-bhUSha (Sāracandrikā) paragraphs in RTS sarva-prastutiH.

Splits each ``माडभूषणं कृष्णमाचार्यः (क) (यान्त्रिक-पाठः)`` block into paragraphs,
maps ALL paragraphs monotonically onto ``rts-kn_smk_1.pdf`` (adh 00..22) or
``rts-kn_smk_2.pdf`` (adh 23..32), sends ONLY garbled paragraphs (with 3-page PDF window)
to Gemini 4 Neon asking for clean Kannada Unicode, transliterates deterministically
Kannada -> Devanāgarī via ``sanscript``, and patches ``sarva-prastutiH/`` in-place.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
from pathlib import Path
import re
import sys
import threading
from typing import Any, Dict, List, Optional, Tuple

from indic_transliteration import sanscript

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor.commentary.sarva_merger import (
    make_4grams,
    norm_dev_to_slp1,
)
from doc_curation.md.content_processor.details.common import parse_details
from doc_curation_projects.vedaanta.rts.repair_5_tikas import (
    _coerce_val,
    garble_severity,
    is_true_garble,
)

RTS_BASE = Path(
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/"
    "venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH"
)
SARVA_DIR = RTS_BASE / "sarva-prastutiH"
SMK_DIR = Path(
    "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/venkaTanAthaH/rts/smk"
)
PDF_V1 = SMK_DIR / "rts-kn_smk_1.pdf"
TXT_V1 = SMK_DIR / "rts-kn_smk_1.pdf.txt"
PDF_V2 = SMK_DIR / "rts-kn_smk_2.pdf"
DEFAULT_JSONL = Path("/tmp/opencode/rts_mada_bhusha_repair.jsonl")
MB_TITLE = "माडभूषणं कृष्णमाचार्यः (क) (यान्त्रिक-पाठः)"


def _find_adh_sarva_files(adh_num: int) -> List[Path]:
    hits = sorted(SARVA_DIR.glob(f"*/{adh_num:02d}_*"))
    if not hits:
        return []
    target = hits[0]
    if target.is_file():
        return [target]
    return sorted(p for p in target.rglob("*.md") if p.name != "_index.md")


def _kn_to_slp1(kn_text: str) -> str:
    dev = sanscript.transliterate(kn_text, sanscript.KANNADA, sanscript.DEVANAGARI)
    return norm_dev_to_slp1(dev)


def _kn_to_dev(kn_text: str) -> str:
    dev = sanscript.transliterate(kn_text, sanscript.KANNADA, sanscript.DEVANAGARI)
    return dev.replace("\u200c", "").replace("\u200d", "").strip()


def build_page_4grams_v1() -> List[Tuple[int, set[str]]]:
    t1 = TXT_V1.read_text(encoding="utf-8", errors="ignore")
    m_start = re.search(r"ವೇದಾಪಹಾರ", t1)
    s_off = m_start.start() if m_start else 0
    m_end = re.search(r"ಅರ್ಥಾನುಶಾಸನ\s*ಭಾಗವು\s*ಸಂಪೂರ್ಣ", t1)
    e_off = m_end.end() if m_end else len(t1)
    body = t1[s_off:e_off]

    anchors: List[Tuple[int, int]] = [(0, 1)]
    last_p = 1
    for m in re.finditer(r"(?m)^(\d{1,3})\s*$", body):
        pnum = int(m.group(1))
        if last_p < pnum <= 561 and pnum - last_p <= 12:
            est_p = 1 + 560 * m.start() / max(len(body), 1)
            if abs(pnum - est_p) <= 35:
                anchors.append((m.start(), pnum))
                last_p = pnum
    anchors.append((len(body), 561))

    out: List[Tuple[int, set[str]]] = []
    ai = 0
    for pnum in range(1, 562):
        while ai + 1 < len(anchors) and anchors[ai + 1][1] < pnum:
            ai += 1
        off0, p0 = anchors[ai]
        off1, p1 = anchors[min(ai + 1, len(anchors) - 1)]
        c_mid = int(off0 + ((pnum - p0) / (p1 - p0)) * (off1 - off0)) if p1 > p0 else off0
        lo = max(0, c_mid - 2200)
        hi = min(len(body), c_mid + 3600)
        out.append((pnum + 49, make_4grams(_kn_to_slp1(body[lo:hi]))))
    return out


def build_page_4grams_v2() -> List[Tuple[int, set[str]]]:
    import pymupdf

    d2 = pymupdf.open(str(PDF_V2))
    out: List[Tuple[int, set[str]]] = []
    try:
        for i in range(len(d2)):
            txt = d2[i].get_text() or ""
            if txt.strip():
                out.append((i, make_4grams(_kn_to_slp1(txt))))
    finally:
        d2.close()
    return out


def collect_targets(min_severity: int = 20) -> List[Dict[str, Any]]:
    pg_v1 = build_page_4grams_v1()
    pg_v2 = build_page_4grams_v2()

    targets: List[Dict[str, Any]] = []
    for vol, adh_range, pg_list in (
        (1, range(0, 23), pg_v1),
        (2, range(23, 33), pg_v2),
    ):
        paras_meta: List[Dict[str, Any]] = []
        for adh_num in adh_range:
            for hp in _find_adh_sarva_files(adh_num):
                rel = str(hp.relative_to(SARVA_DIR))
                raw = hp.read_text(encoding="utf-8")
                mb_blocks = [
                    b for b in parse_details(raw, recursive=True, skip_js_includes=True)
                    if b.title.strip() == MB_TITLE
                ]
                for bi, b in enumerate(mb_blocks):
                    for pi, para in enumerate(re.split(r"\n\s*\n", b.body_raw.strip())):
                        para = para.strip()
                        if not para:
                            continue
                        reason = is_true_garble(para)
                        sev = garble_severity(para) if reason else 0
                        paras_meta.append({
                            "para_id": f"{rel}::mb{bi}:p{pi}",
                            "rel_path": rel,
                            "mb_idx": bi,
                            "para_idx": pi,
                            "adh_num": adh_num,
                            "vol": vol,
                            "text": para,
                            "fg": make_4grams(norm_dev_to_slp1(para)),
                            "reason": reason,
                            "severity": sev,
                        })

        if not paras_meta or not pg_list:
            continue

        n_pg = len(pg_list)
        min_pos = 0
        for idx, pm in enumerate(paras_meta):
            exp_pos = int(idx / max(len(paras_meta) - 1, 1) * (n_pg - 1))
            lo = max(0, min(min_pos - 2, exp_pos - 25))
            hi = min(n_pg, max(min_pos + 55, exp_pos + 40))
            best_pos = max(min_pos, exp_pos)
            best_score = -1
            fg = pm["fg"]
            for pos in range(lo, hi):
                sc = len(fg & pg_list[pos][1])
                if sc > best_score:
                    best_score = sc
                    best_pos = pos
            min_pos = best_pos
            pdf_idx = pg_list[best_pos][0]
            if pm["reason"] and pm["severity"] >= min_severity:
                targets.append({
                    "para_id": pm["para_id"],
                    "rel_path": pm["rel_path"],
                    "mb_idx": pm["mb_idx"],
                    "para_idx": pm["para_idx"],
                    "adh_num": pm["adh_num"],
                    "vol": vol,
                    "pdf_idx": pdf_idx,
                    "match_score": best_score,
                    "reason": pm["reason"],
                    "severity": pm["severity"],
                    "text": pm["text"],
                })

    targets.sort(key=lambda r: (-r["severity"], r["vol"], r["pdf_idx"]))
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
        if row.get("status") == "ok" and "para_id" in row:
            done[row["para_id"]] = row
    return done


def repair_paragraphs(
    targets: List[Dict[str, Any]],
    jsonl_p: Path,
    *,
    model_id: str = "gemini-4-hydrogen-medium",
    max_workers: int = 3,
    limit: int = 0,
    dpi: int = 160,
) -> None:
    import pymupdf
    from PIL import Image
    from doc_curation.pdf.ocr.gemini_repair import agy_generate_fn

    done = _load_done(jsonl_p)
    pending = [t for t in targets if t["para_id"] not in done]
    if limit > 0:
        pending = pending[:limit]
    if not pending:
        print("Nothing pending to repair.")
        return

    jsonl_p.parent.mkdir(parents=True, exist_ok=True)
    pdfs = {1: pymupdf.open(str(PDF_V1)), 2: pymupdf.open(str(PDF_V2))}
    locks = {1: threading.Lock(), 2: threading.Lock()}
    wlock = threading.Lock()
    ok_n, err_n, consec = 0, 0, 0

    print(f"Repairing {len(pending)} mADa-bhUSha paragraphs via agy:{model_id} (already done: {len(done)})...")

    def _run_one(t: Dict[str, Any]) -> Dict[str, Any]:
        vol, pdf_idx = t["vol"], t["pdf_idx"]
        doc = pdfs[vol]
        pages_to_send = [i for i in (pdf_idx - 1, pdf_idx, pdf_idx + 1) if 0 <= i < len(doc)]
        ims = []
        with locks[vol]:
            for pi in pages_to_send:
                pix = doc[pi].get_pixmap(dpi=dpi, colorspace=pymupdf.csRGB)
                ims.append(Image.frombytes("RGB", (pix.width, pix.height), pix.samples))
        w = max(im.width for im in ims)
        h = sum(im.height for im in ims)
        canvas = Image.new("RGB", (w, h), (255, 255, 255))
        y = 0
        for im in ims:
            canvas.paste(im, (0, y))
            y += im.height

        prompt = (
            "Proofread and transcribe ONLY the single paragraph corresponding to the garbled Devanāgarī-transliterated Kannada text below "
            "from the attached 3-page scan window of Saragūru Māḍabhūṣaṇaṃ Kṛṣṇamācārya's Sāracandrikā commentary on Rahasyatrayasāra.\n"
            "Rules:\n"
            "- Output clean **Kannada Unicode** (ಕನ್ನಡ ಲಿಪಿ) of ONLY this exact paragraph (preserving any Sanskrit/Maṇipravāḷa quotes in Kannada script as printed in the scan).\n"
            "- Do NOT include running page headers (like 'ಶ್ರೀಮದ್ರಹಸ್ಯತ್ರಯಸಾರೇ', page numbers, or chapter titles at the top margin) or surrounding unrelated paragraphs.\n"
            "- Return ONLY a single JSON object: `{\"kannada\": \"...\"}`.\n\n"
            f"GARBLED PARAGRAPH TO REPAIR:\n{t['text']}"
        )
        try:
            raw_txt = agy_generate_fn("agy", None, canvas, prompt, model_id)
            data = json.loads(raw_txt or "{}")
            kn = str(_coerce_val(data.get("kannada", ""), "kannada")).strip()
            indic_len = len(re.findall(r"[\u0900-\u097F]", t["text"]))
            if not kn:
                if indic_len < 25 and isinstance(data, dict) and "kannada" in data:
                    return {"para_id": t["para_id"], "status": "ok", "kannada": "", "devanagari": ""}
                raise ValueError(f"Empty kannada field: {list(data.keys())}")
            dev = _kn_to_dev(kn)
            if indic_len > 120 and len(dev) < 0.45 * indic_len:
                raise ValueError(f"Truncated repair: {len(dev)} < 0.45*{indic_len}")
            return {"para_id": t["para_id"], "status": "ok", "kannada": kn, "devanagari": dev}
        except Exception as exc:
            return {"para_id": t["para_id"], "status": "error", "error": f"{type(exc).__name__}: {str(exc)[:220]}"}

    try:
        with ThreadPoolExecutor(max_workers=max_workers) as pool:
            futs = {pool.submit(_run_one, t): t for t in pending}
            for fut in as_completed(futs):
                res = fut.result()
                with wlock:
                    with jsonl_p.open("a", encoding="utf-8") as fh:
                        fh.write(json.dumps(res, ensure_ascii=False) + "\n")
                    if res["status"] == "ok":
                        ok_n += 1
                        consec = 0
                        print(f"  [ok {ok_n}/{len(pending)}] {res['para_id']}", flush=True)
                    else:
                        err_n += 1
                        consec += 1
                        print(f"  [ERR {err_n}] {res['para_id']}: {res['error']}", flush=True)
                        if consec >= 8:
                            for f2 in futs:
                                f2.cancel()
                            raise RuntimeError("Aborting after 8 consecutive errors.")
    finally:
        for d in pdfs.values():
            d.close()
    print(f"Finished: ok={ok_n}, err={err_n}, total_done={len(done)+ok_n}")


def apply_repairs(jsonl_p: Path, dry_run: bool = False) -> Tuple[int, int]:
    done = _load_done(jsonl_p)
    if not done:
        print("No completed repairs in", jsonl_p)
        return 0, 0

    by_file: Dict[str, Dict[Tuple[int, int], str]] = {}
    for pid, row in done.items():
        m = re.match(r"^(.*)::mb(\d+):p(\d+)$", pid)
        if not m:
            continue
        rel, bi, pi = m.group(1), int(m.group(2)), int(m.group(3))
        by_file.setdefault(rel, {})[(bi, pi)] = row["devanagari"]

    fc, pc = 0, 0
    for rel, rep_map in sorted(by_file.items()):
        hp = SARVA_DIR / rel
        if not hp.is_file():
            continue
        raw = hp.read_text(encoding="utf-8")
        blocks = [
            b for b in parse_details(raw, recursive=True, skip_js_includes=True)
            if b.title.strip() == MB_TITLE
        ]
        repls: List[Tuple[int, int, str]] = []
        for bi, b in enumerate(blocks):
            paras = [x.strip() for x in re.split(r"\n\s*\n", b.body_raw.strip()) if x.strip()]
            changed_blk = False
            for pi in range(len(paras)):
                if (bi, pi) in rep_map:
                    paras[pi] = rep_map[(bi, pi)].strip()
                    changed_blk = True
                    pc += 1
            if changed_blk:
                new_body = "\n\n".join(x for x in paras if x)
                repls.append((b.start, b.end, f"<details><summary>{MB_TITLE}</summary>\n\n{new_body}\n</details>"))
        if not repls:
            continue
        out_parts: List[str] = []
        pos = 0
        for s, e, nb in repls:
            out_parts.append(raw[pos:s])
            out_parts.append(nb)
            pos = e
        out_parts.append(raw[pos:])
        new_raw = "".join(out_parts)
        if new_raw != raw:
            fc += 1
            if not dry_run:
                hp.write_text(new_raw, encoding="utf-8")
    print(f"Applied {pc} mADa-bhUSha paragraph repairs across {fc} files (dry_run={dry_run}).")
    return fc, pc


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--stats", action="store_true")
    ap.add_argument("--repair", action="store_true")
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--min-severity", type=int, default=20)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--workers", type=int, default=3)
    ap.add_argument("--model", default="gemini-4-hydrogen-medium")
    ap.add_argument("--jsonl", default=str(DEFAULT_JSONL))
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    jsonl_p = Path(args.jsonl)
    if args.apply:
        apply_repairs(jsonl_p, dry_run=args.dry_run)
        return 0

    targets = collect_targets(min_severity=args.min_severity)
    print(f"Collected {len(targets)} garbled mADa-bhUSha paragraphs (min_severity={args.min_severity}).")
    for t in targets[:8]:
        print(f"  {t['para_id']} (vol={t['vol']}, pdf_idx={t['pdf_idx']}, match={t['match_score']}, sev={t['severity']}, len={len(t['text'])})")
    if args.stats:
        return 0
    if args.repair:
        repair_paragraphs(targets, jsonl_p, model_id=args.model, max_workers=args.workers, limit=args.limit)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
