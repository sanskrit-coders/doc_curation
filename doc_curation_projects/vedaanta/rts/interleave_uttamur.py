#!/usr/bin/env python3
"""Clean/repair tadevaOCR output of Uttamūr Vīrarāghava's Sāravistara and interleave into sarva-prastutiH.

Workflow:
  1. Reads ``tadevaOCR`` per-page Markdown files (``v1/md/pNNNNN.md``, ``v2/md/pNNNNN.md``)
     produced from ``ra-tra-sA_vIra_01.pdf`` and ``ra-tra-sA_vIra_02.pdf``.
  2. Converts Tamil script spans to Devanāgarī Maṇipravāḷa via ``to_manipravala_devanagari``.
  3. Identifies pages whose ``mUlam`` or ``सारविस्तरम्`` text still has OCR garbles
     (``#T\\d+``, stray ASCII/symbols, ``??``, digit-stuck tokens) and repairs ONLY those
     affected paragraphs from the PDF scan via Gemini 4 Neon (``agy:gemini-4-neon-low``).
  4. Slices Vol. 1 + Vol. 2 pages into adhikāras ``00..32``, aligns ``सारविस्तरम्``
     commentaries monotonically onto ``sarva-prastutiH`` clusters (using each page's
     above-rule ``mUlam`` + opening pratīkas), and inserts
     ``<details><summary>उत्तमूर्-वीरराघवः (यान्त्रिक-पाठः)</summary>`` blocks idempotently
     (preserving any pre-existing human-curated ``उत्तमूर्-वीरराघवः`` blocks).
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
from doc_curation.md.content_processor.commentary.sarva_merger import (
    CommentaryItem,
    HostCluster,
    align_items_dp,
    insert_commentaries_into_wrapped_host,
    make_4grams,
    norm_dev_to_slp1,
    parse_wrapped_host_clusters,
)
from doc_curation.md.content_processor.details.common import parse_details, split_details_and_gaps
from doc_curation_projects.vedaanta.rts.repair_5_tikas import (
    _ANCHOR_ARTIFACT_RE,
    _coerce_val,
    garble_severity,
    is_true_garble,
)
from doc_curation_projects.vedaanta.rts.interleave_5_tikas import _quote_safe_sentences

RTS_BASE = Path(
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/"
    "venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH"
)
SARVA_DIR = RTS_BASE / "sarva-prastutiH"
UV_OLD_DIR = RTS_BASE / "uttamUr-vIrarAghavaH"
PDF_DIR = Path(
    "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/venkaTanAthaH/rts/vIra-rAghavaH"
)
TADEVA_BASE = Path("/tmp/opencode/tadeva_vira")
DEFAULT_JSONL = Path("/tmp/opencode/rts_uttamur_repair.jsonl")
DEFAULT_TARGETS_CACHE = Path("/tmp/opencode/rts_uttamur_targets.json")
UV_TITLE = "उत्तमूर्-वीरराघवः (यान्त्रिक-पाठः)"

_HEADER_RE = re.compile(
    r"^(?:\[\[P\d+\]\]|[\d०-९]{1,4}\s*['\"`।]*\s*(?:सार|सा\.वि\.|श्री|G).*|"
    r"(?:श्री|ஸ்ரீ)मत्.*|.*(?:बिस्तार|विस्तार|विार).*[\d०-९]{0,4})$"
)


_MANUAL_MP_RULES: Optional[List[Tuple[Any, str]]] = None


def _get_manual_mp_rules() -> List[Tuple[Any, str]]:
    global _MANUAL_MP_RULES
    if _MANUAL_MP_RULES is None:
        import csv
        from indic_transliteration.sanscript import schemes

        tsv_p = Path(schemes.__file__).parent / "data/ta_sa/manual.tsv"
        rules: List[Tuple[Any, str]] = []
        with tsv_p.open("r", encoding="utf-8") as fh:
            reader = csv.DictReader(fh, delimiter="\t")
            for row in reader:
                sa = (row.get("sa") or "").strip()
                ta_csv = (row.get("ta_csv") or "").strip()
                if not sa or not ta_csv:
                    continue
                for ta_w in ta_csv.split(","):
                    tw = ta_w.strip()
                    if tw:
                        rules.append((regex.compile(tw), sa))
        _MANUAL_MP_RULES = rules
    return _MANUAL_MP_RULES


def to_manipravala_devanagari(text: str) -> str:
    """Fast cached Tamil->Devanāgarī Maṇipravāḷa converter."""
    from indic_transliteration import aksharamukha_helper

    cleaned = _ANCHOR_ARTIFACT_RE.sub("", text).strip()
    if regex.search(r"\p{Tamil}", cleaned):
        cleaned = regex.sub(
            r"[\p{Tamil}]+(?:\s+[\p{Tamil}]+)*",
            lambda m: aksharamukha_helper.transliterate_tamil(
                m.group(0), dest_script="DEVANAGARI"
            ),
            cleaned,
        )
        for pat, repl in _get_manual_mp_rules():
            cleaned = pat.sub(repl, cleaned)
    cleaned = regex.sub(r"(?<=[क-हअ-औा-ौ]):(?![-\s]*[—=]|-)", "ः", cleaned)
    cleaned = cleaned.replace("|", "।")
    return cleaned


def _strip_running_header(raw_page: str) -> Tuple[str, str, str]:
    """Return ``(pid_marker, mula_above_rule, comm_below_rule)`` in Devanāgarī Maṇipravāḷa."""
    lines = raw_page.splitlines()
    pid = ""
    body_lines: List[str] = []
    for i, ln in enumerate(lines):
        s = ln.strip()
        if i == 0 and s.startswith("[[P"):
            pid = s
            continue
        if i <= 2 and (
            re.match(r"^[\d०-९]{1,4}\b", s)
            or "विस्तार" in s
            or "बिस्तार" in s
            or "ரஹஸ்ய" in s
            or "மந்ரஹ" in s
            or "மத்ரஹ" in s
            or "सारवि" in s
            or "सारविस" in s
            or "Geig" in s
        ):
            continue
        body_lines.append(ln)

    txt = "\n".join(body_lines).strip()
    if "\n---\n" in txt:
        top, bot = txt.split("\n---\n", 1)
    elif txt.startswith("---\n"):
        top, bot = "", txt[4:]
    else:
        top, bot = "", txt

    top_dev = to_manipravala_devanagari(re.sub(r"-\s*\n\s*", "", top).strip()) if top.strip() else ""
    bot_dev = to_manipravala_devanagari(re.sub(r"-\s*\n\s*", "", bot).strip()) if bot.strip() else ""
    return pid, top_dev, bot_dev


def _has_uttamur_garble(text: str) -> str | None:
    if re.search(r"#T\d+", text):
        return "missing_tag"
    return is_true_garble(text)


def collect_garbled_pages(min_severity: int = 1) -> List[Dict[str, Any]]:
    targets: List[Dict[str, Any]] = []
    for vol, pdf_name in ((1, "ra-tra-sA_vIra_01.pdf"), (2, "ra-tra-sA_vIra_02.pdf")):
        md_dir = TADEVA_BASE / f"v{vol}" / "md"
        if not md_dir.is_dir():
            continue
        for p in sorted(md_dir.glob("p*.md")):
            pdf_idx = int(p.stem[1:])
            pid, top_dev, bot_dev = _strip_running_header(p.read_text(encoding="utf-8"))
            items = []
            sev = 0
            for role, chunk in (("mUlam", top_dev), ("comm", bot_dev)):
                if not chunk:
                    continue
                for pi, para in enumerate(re.split(r"\n\s*\n", chunk)):
                    para = para.strip()
                    if not para:
                        continue
                    reason = _has_uttamur_garble(para)
                    if reason:
                        ps = garble_severity(para) + (15 if reason == "missing_tag" else 0)
                        sev += ps
                        items.append({
                            "item_key": f"{role}:{pi}",
                            "role": role,
                            "para_idx": pi,
                            "reason": reason,
                            "severity": ps,
                            "text": para,
                        })
            if items and sev >= min_severity:
                targets.append({
                    "page_id": f"v{vol}_p{pdf_idx:05d}",
                    "vol": vol,
                    "pdf_name": pdf_name,
                    "pdf_idx": pdf_idx,
                    "pid_marker": pid,
                    "severity": sev,
                    "items": items,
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
        if row.get("status") == "ok" and "page_id" in row:
            done[row["page_id"]] = row
    return done


def repair_pages(
    targets: List[Dict[str, Any]],
    jsonl_p: Path,
    *,
    model_id: str = "gemini-4-neon-low",
    max_workers: int = 2,
    limit: int = 0,
    dpi: int = 180,
) -> None:
    import pymupdf
    from PIL import Image
    from doc_curation.pdf.ocr.gemini_repair import agy_generate_fn

    done = _load_done(jsonl_p)
    pending = [t for t in targets if t["page_id"] not in done]
    if limit > 0:
        pending = pending[:limit]
    if not pending:
        print("Nothing pending to repair.")
        return

    jsonl_p.parent.mkdir(parents=True, exist_ok=True)
    pdfs = {
        1: pymupdf.open(str(PDF_DIR / "ra-tra-sA_vIra_01.pdf")),
        2: pymupdf.open(str(PDF_DIR / "ra-tra-sA_vIra_02.pdf")),
    }
    locks = {1: threading.Lock(), 2: threading.Lock()}
    wlock = threading.Lock()
    ok_n, err_n, consec = 0, 0, 0

    print(f"Repairing {len(pending)} uttamUr pages via agy:{model_id} (already done: {len(done)})...")

    def _run_one(t: Dict[str, Any]) -> Dict[str, Any]:
        vol, pdf_idx = t["vol"], t["pdf_idx"]
        with locks[vol]:
            pix = pdfs[vol][pdf_idx].get_pixmap(dpi=dpi, colorspace=pymupdf.csRGB)
            im = Image.frombytes("RGB", (pix.width, pix.height), pix.samples)
        item_lines = []
        expected = []
        for it in t["items"]:
            expected.append(it["item_key"])
            item_lines.append(f"[{it['item_key']}] ({it['role']}, reason={it['reason']}):\n{it['text']}")
        prompt = (
            "Proofread and repair ONLY the listed OCR-corrupted Maṇipravāḷa (Sanskrit + Tamil) blocks from the attached scan "
            "of Uttamūr Vīrarāghavācārya's Sāravistara on Śrīmad-Rahasyatrayasāra.\n"
            "Rules:\n"
            "- Output Tamil text in Tamil script OR Devanāgarī Maṇipravāḷa cleanly (Devanāgarī preferred for Sanskrit bold words, Tamil script or Devanāgarī for Tamil prose; no stray ASCII, #Txx, or broken symbols).\n"
            "- Above the horizontal divider line on the page is `mUlam`; below it is `comm` (Sāravistara).\n"
            "- Return ONLY a single JSON object mapping each exact key (e.g. `\"comm:0\"`) to its repaired text.\n\n"
            + "\n\n".join(item_lines)
        )
        try:
            raw_txt = agy_generate_fn("agy", None, im, prompt, model_id)
            data = json.loads(raw_txt or "{}")
            norm = {str(k).strip("[]"): str(_coerce_val(v, str(k))).strip() for k, v in data.items() if str(k).strip("[]") in expected}
            if not norm:
                raise ValueError(f"Empty/mismatched keys: {list(data.keys())}")
            orig_map = {it["item_key"]: it["text"] for it in t["items"]}
            for k_norm, v_norm in norm.items():
                orig_s = orig_map.get(k_norm, "")
                if len(orig_s) > 150 and len(v_norm) < 0.55 * len(orig_s):
                    raise ValueError(f"Truncated repair for {k_norm}: {len(v_norm)} < 0.55*{len(orig_s)}")
            return {"page_id": t["page_id"], "vol": vol, "pdf_idx": pdf_idx, "status": "ok", "repairs": norm}
        except Exception as exc:
            return {"page_id": t["page_id"], "status": "error", "error": f"{type(exc).__name__}: {str(exc)[:220]}"}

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
                        print(f"  [ok {ok_n}/{len(pending)}] {res['page_id']}", flush=True)
                    else:
                        err_n += 1
                        consec += 1
                        print(f"  [ERR {err_n}] {res['page_id']}: {res['error']}", flush=True)
                        if consec >= 3:
                            for f2 in futs:
                                f2.cancel()
                            raise RuntimeError("Aborting after 3 consecutive errors.")
    finally:
        for d in pdfs.values():
            d.close()
    print(f"Finished: ok={ok_n}, err={err_n}, total_done={len(done)+ok_n}")


def build_clean_pages(jsonl_p: Path) -> List[Dict[str, Any]]:
    """Return ordered list of cleaned Vol. 1 + Vol. 2 pages in Devanāgarī Maṇipravāḷa."""
    done = _load_done(jsonl_p)
    pages: List[Dict[str, Any]] = []
    for vol in (1, 2):
        md_dir = TADEVA_BASE / f"v{vol}" / "md"
        if not md_dir.is_dir():
            continue
        for p in sorted(md_dir.glob("p*.md")):
            pdf_idx = int(p.stem[1:])
            pid_key = f"v{vol}_p{pdf_idx:05d}"
            pid_marker, top_dev, bot_dev = _strip_running_header(p.read_text(encoding="utf-8"))
            repairs = done.get(pid_key, {}).get("repairs", {})

            def _patch(role: str, chunk: str) -> str:
                if not chunk:
                    return ""
                paras = re.split(r"\n\s*\n", chunk)
                out_p = []
                for pi, para in enumerate(paras):
                    k = f"{role}:{pi}"
                    val = repairs.get(k, para)
                    out_p.append(to_manipravala_devanagari(val).strip())
                return "\n\n".join(x for x in out_p if x)

            pages.append({
                "page_id": pid_key,
                "vol": vol,
                "pdf_idx": pdf_idx,
                "pid_marker": pid_marker,
                "mula": _patch("mUlam", top_dev),
                "comm": _patch("comm", bot_dev),
            })
    return pages


def _find_adh_sarva_files(adh_num: int) -> List[Path]:
    hits = sorted(SARVA_DIR.glob(f"*/{adh_num:02d}_*"))
    if not hits:
        return []
    target = hits[0]
    if target.is_file():
        return [target]
    return sorted(p for p in target.rglob("*.md") if p.name != "_index.md")


def _infer_adh_page_ranges_from_old_uv() -> Dict[int, Tuple[int, int]]:
    """Use printed page ranges in old uttamUr-vIrarAghavaH/*.md to bracket adhikāras 00..32."""
    # Printed pages: Vol 1 p.1 = pdf_idx 10, Vol 2 p.625 = pdf_idx 4
    ranges: Dict[int, Tuple[int, int]] = {}
    for p in sorted(UV_OLD_DIR.rglob("*.md")):
        if p.name == "_index.md":
            continue
        m = re.match(r"^(\d{2})_", p.name)
        if not m:
            continue
        adh = int(m.group(1))
        txt = p.read_text(encoding="utf-8")
        pnums = [
            int(x.translate(str.maketrans("०१२३४५६७८९", "0123456789")))
            for x in re.findall(r"(?m)^\s*([०-९\d]{1,4})\s*$", txt)
        ]
        # Filter outliers
        valid = [n for n in pnums if 1 <= n <= 1220]
        if valid:
            # Median-guarded min/max
            valid.sort()
            lo = valid[0]
            hi = valid[-1]
            ranges[adh] = (lo, hi)
    return ranges


def interleave_all(jsonl_p: Path, adhikaras: Optional[Sequence[int]] = None, dry_run: bool = False) -> Tuple[int, int]:
    pages = build_clean_pages(jsonl_p)
    if not pages:
        print("No tadevaOCR pages found under", TADEVA_BASE)
        return 0, 0

    # Map each page to an estimated printed page number:
    # v1: pdf_idx 10 -> printed p 1  (printed_p = pdf_idx - 9)
    # v2: pdf_idx 4 -> printed p 625 (printed_p = pdf_idx + 621)
    def _printed_p(pg: Dict[str, Any]) -> int:
        return (pg["pdf_idx"] - 9) if pg["vol"] == 1 else (pg["pdf_idx"] + 621)

    # Monotonic adhikara partition using old printed ranges + fallback interpolation
    # Better: assign each adhikara [0..32] its exact contiguous slice of pages by matching
    # adhikara boundary markers (`सिद्धोपायशोधनाधिकारः`, `अधिकारः ... <N>`, etc.) or old min/max
    # Wait: let's match old UV printed page bounds (smoothed monotonically):
    raw_bounds = _infer_adh_page_ranges_from_old_uv()
    # Hard monotonic boundaries from printed volume structure (00..22 in v1, 23..32 in v2)
    # Build items per adhikara using monotonic global DP across all pages per volume?
    # Actually: per-volume DP OR smoothed adhikara start printed pages!
    adh_starts: Dict[int, int] = {}
    prev_s = 1
    for a in range(33):
        lo = raw_bounds.get(a, (prev_s, prev_s))[0]
        if lo < prev_s:
            lo = prev_s
        adh_starts[a] = lo
        prev_s = lo + 1

    # Actually let's check both Vol 1 (00..22) and Vol 2 (23..32) by aligning ALL Vol 1 pages
    # against ALL Vol 1 clusters (00..22) and ALL Vol 2 pages against ALL Vol 2 clusters (23..32)!
    # That handles any boundary page shared between two adhikāras automatically!
    vol_specs = [
        (1, list(range(0, 23)), [pg for pg in pages if pg["vol"] == 1]),
        (2, list(range(23, 33)), [pg for pg in pages if pg["vol"] == 2]),
    ]
    wanted = set(adhikaras) if adhikaras is not None else set(range(33))

    tot_fc, tot_bw = 0, 0
    for vol, adh_list, v_pages in vol_specs:
        if not v_pages or not (set(adh_list) & wanted):
            continue
        # Build items across all v_pages (per sentence/paragraph in comm, anchored by page mula)
        items: List[CommentaryItem] = []
        for pg in v_pages:
            comm = pg["comm"].strip()
            if not comm:
                continue
            mula = pg["mula"].strip()
            mula_slp = norm_dev_to_slp1(mula)
            mula_4g = make_4grams(mula_slp)
            # Split comm by paragraphs/sentences while keeping multi-sentence blocks reasonably grouped
            sents = _quote_safe_sentences(comm)
            for s in sents:
                s = s.strip()
                if not s:
                    continue
                if items and len(s) < 60 and not re.search(r"[।॥\.?!]$", items[-1].text):
                    items[-1].text = f"{items[-1].text} {s}"
                    continue
                p_slp = norm_dev_to_slp1(s[:140])
                items.append(
                    CommentaryItem(
                        author=UV_TITLE,
                        text=s,
                        source=pg["page_id"],
                        preceding_mula_slp1=mula_slp,
                        preceding_mula_4g=mula_4g,
                        pratika_slp1=p_slp,
                    )
                )

        # Load all wrapped host clusters for adh_list
        file_records = []  # (adh_num, hp, orig_raw, fm, tokens, local_clusters)
        clusters: List[HostCluster] = []
        cluster_owner: List[Tuple[int, int, bool]] = []  # (file_idx, local_cluster_idx, has_manual_uv)

        for adh_num in adh_list:
            for hp in _find_adh_sarva_files(adh_num):
                fi = len(file_records)
                orig_raw = hp.read_text(encoding="utf-8")
                fm, tokens, f_clusters = parse_wrapped_host_clusters(
                    orig_raw,
                    mula_titles=("मूलम्", "मूलम् (सं॰प॰)", "मूलम् (त॰प॰)"),
                )
                for lci, tok in enumerate(tokens):
                    pass
                # Map each WRAPPED_CLUSTER token to its HostCluster and check manual uttamUr
                wc_idx = 0
                for tok in tokens:
                    if tok[0] != "WRAPPED_CLUSTER":
                        continue
                    cl: HostCluster = tok[1]  # type: ignore[assignment]
                    post_pieces = tok[2]
                    has_manual = False
                    for pblk, _ in post_pieces:  # type: ignore[attr-defined]
                        if pblk is None:
                            continue
                        pt = pblk.title.strip()
                        if pt in ("उत्तमूर्-वीरराघवः", "उत्तमूर्-वीर-राघव-सङ्ग्रहः"):
                            has_manual = True
                        elif pt == "सर्वाष् टीकाः":
                            for inner in parse_details(pblk.body_raw, recursive=False, skip_js_includes=True):
                                if inner.title.strip() in ("उत्तमूर्-वीरराघवः", "उत्तमूर्-वीर-राघव-सङ्ग्रहः"):
                                    has_manual = True
                    cl.idx = len(clusters)
                    cl.compute_index()
                    clusters.append(cl)
                    cluster_owner.append((fi, wc_idx, has_manual))
                    wc_idx += 1
                file_records.append((adh_num, hp, orig_raw, fm, tokens, f_clusters))

        if not clusters or not items:
            continue

        idxs, scores = align_items_dp(items, clusters)
        by_cluster: Dict[int, List[CommentaryItem]] = {}
        for it, ci in zip(items, idxs):
            by_cluster.setdefault(ci, []).append(it)

        ins_by_file: Dict[int, Dict[int, List[Tuple[str, str]]]] = {}
        for ci, c_items in by_cluster.items():
            fi, local_ci, has_manual = cluster_owner[ci]
            if has_manual:
                continue
            adh_num = file_records[fi][0]
            if adh_num not in wanted:
                continue
            merged_body = "  \n".join(it.text for it in c_items)
            ins_by_file.setdefault(fi, {})[local_ci] = [(UV_TITLE, merged_body)]

        for fi, (adh_num, hp, orig_raw, fm, tokens, f_clusters) in enumerate(file_records):
            if adh_num not in wanted:
                continue
            f_ins = ins_by_file.get(fi, {})
            # Reset local cluster indices on f_clusters before insert_commentaries_into_wrapped_host
            for lci, cl in enumerate(f_clusters):
                cl.idx = lci
            rep_map = {lci: {UV_TITLE} for lci in range(len(f_clusters))}
            new_txt = insert_commentaries_into_wrapped_host(
                fm,
                tokens,
                f_ins,
                rename_mula_to=None,
                replace_titles_by_cluster=rep_map,
            )
            if new_txt != orig_raw:
                tot_fc += 1
                tot_bw += sum(len(v) for v in f_ins.values())
                if not dry_run:
                    hp.write_text(new_txt, encoding="utf-8")

        avg_s = sum(scores) / max(len(scores), 1)
        print(f"[vol {vol}] items={len(items)}, clusters={len(clusters)}, avg_score={avg_s:.2f}")

    print(f"Total uttamUr: {tot_bw} blocks across {tot_fc} files (dry_run={dry_run})")
    return tot_fc, tot_bw


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--stats", action="store_true")
    ap.add_argument("--repair", action="store_true")
    ap.add_argument("--interleave", action="store_true")
    ap.add_argument("--min-severity", type=int, default=1)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--workers", type=int, default=2)
    ap.add_argument("--model", default="gemini-4-neon-low")
    ap.add_argument("--adhikaras", default=None)
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--jsonl", default=str(DEFAULT_JSONL))
    ap.add_argument("--refresh-cache", action="store_true")
    args = ap.parse_args()

    jsonl_p = Path(args.jsonl)
    if args.interleave:
        adhs = [int(x.strip()) for x in args.adhikaras.split(",") if x.strip()] if args.adhikaras else None
        interleave_all(jsonl_p, adhikaras=adhs, dry_run=args.dry_run)
        return 0

    if DEFAULT_TARGETS_CACHE.is_file() and not args.refresh_cache:
        targets = json.loads(DEFAULT_TARGETS_CACHE.read_text(encoding="utf-8"))
    else:
        targets = collect_garbled_pages(min_severity=1)
        DEFAULT_TARGETS_CACHE.parent.mkdir(parents=True, exist_ok=True)
        DEFAULT_TARGETS_CACHE.write_text(json.dumps(targets, ensure_ascii=False), encoding="utf-8")
    filtered = [t for t in targets if t["severity"] >= args.min_severity]
    print(f"Collected {len(filtered)} garbled tadevaOCR uttamUr pages (min_severity={args.min_severity}).")
    for t in filtered[:10]:
        print(f"  {t['page_id']} (sev={t['severity']}, items={len(t['items'])})")
    if args.stats:
        return 0
    if args.repair:
        repair_pages(filtered, jsonl_p, model_id=args.model, max_workers=args.workers, limit=args.limit)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
