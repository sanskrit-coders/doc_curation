#!/usr/bin/env python3
"""Targeted Gemini Vision re-OCR for corrupted blocks in RTS 5-tIkAH.

Identifies pages in ``5-tIkAH/`` whose commentary or mUlam paragraphs contain
residual OCR corruption (stray ASCII/Latin tokens, garbled symbols such as
``♚``/``ß``/``Ü``, ``??``, leaked script anchors, or digits glued to letters),
sends ONLY those affected paragraphs alongside the rendered PDF scan (and raw
``word_split_v*`` Tamil+Devanāgarī OCR context) for indexed JSON repair, converts
Tamil spans back to Devanāgarī Maṇipravāḷa, and patches the 5-tIkAH files
in-place.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
from pathlib import Path
import threading
import time
from typing import Any, Dict, List, Mapping, Optional, Sequence, Tuple

import regex

from doc_curation_projects.vedaanta.rts.split_5_tikas import (
    ADHIKARA_PAGE_RANGES,
    RTS_BASE,
    STATE_BASE_DIR,
    TIKAS,
    TIKA_BASE_DIR,
    infer_structure_from_sarva_prastuti,
)

PDF_DIR = Path(
    "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/venkaTanAthaH/rts/5-comm"
)
DEFAULT_JSONL = TIKA_BASE_DIR / "local_raw" / "gemini_repair_5tikas.jsonl"

_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")
_ASCII_TO_DEV = str.maketrans("0123456789", "०१२३४५६७८९")
_PAGE_MARKER_RE = regex.compile(r"(?m)^(\[\[P[^\]]+\]\])\s*$")
_ANCHOR_ARTIFACT_RE = regex.compile(
    r"(?:कखगघङच|कखगघच|कसटण|गङचञटण|गसञटण|कङस|கஙசஞடண|கசடண)"
)


def is_true_garble(text: str) -> str | None:
    """Return a short reason tag if ``text`` shows OCR corruption, else ``None``."""
    s = regex.sub(r"\[\[[^\]]+\]\]|\[\^[^\]]+\]|\+\+\+\([^)]*\)\+\+\+", "", text)
    if not regex.search(r"[\u0904-\u0939]", s):
        return None
    if regex.search(r"[A-Za-z$@#~`_♚ÜßŻ£¿■◆€]", s):
        return "ascii_or_symbol"
    if "??" in s or "[?" in s:
        return "qq"
    if _ANCHOR_ARTIFACT_RE.search(s):
        return "anchor"
    if regex.search(
        r"[\u0904-\u0939][\u0966-\u096F\d]|[\u0966-\u096F\d][\u0904-\u0939]", s
    ):
        return "digit_stuck"
    return None


def garble_severity(text: str) -> int:
    """Score how severely corrupted ``text`` is for prioritizing limited runs."""
    s = regex.sub(r"\[\[[^\]]+\]\]|\[\^[^\]]+\]", "", text)
    score = 0
    score += 5 * len(regex.findall(r"[♚ÜßŻ£¿■◆€$@#~`_]", s))
    score += 3 * len(regex.findall(r"[A-Za-z]", s))
    score += 10 * len(regex.findall(r"\?\?|\[?\?", s))
    score += 4 * len(
        regex.findall(
            r"[\u0904-\u0939][\u0966-\u096F\d]|[\u0966-\u096F\d][\u0904-\u0939]", s
        )
    )
    if _ANCHOR_ARTIFACT_RE.search(s):
        score += 8
    return score


def build_page_index_map() -> Dict[Tuple[int, str], int]:
    """Map ``(vol, ascii_pid) -> 0-based pdf_idx`` from ``word_split_v{1,2,3}``."""
    mapping: Dict[Tuple[int, str], int] = {}
    for vol in (1, 2, 3):
        vdir = STATE_BASE_DIR / f"word_split_v{vol}"
        if not vdir.is_dir():
            continue
        for p in sorted(vdir.glob("p*.md")):
            idx = int(p.stem[1:])
            head = p.read_text(encoding="utf-8")[:120]
            m = regex.match(r"^\[\[P([^\]]+)\]\]", head)
            if m:
                mapping[(vol, m.group(1).translate(_DEV_TO_ASCII))] = idx
    return mapping


def _split_page_blocks(slice_txt: str) -> List[Tuple[str, int, str, str]]:
    """Split a page slice into repairable paragraphs.

    Returns ``[(role, para_idx, outer_prefix, inner_text), ...]`` where
    ``role`` is ``"mUlam"`` or ``"comm"``.
    """
    blocks: List[Tuple[str, int, str, str]] = []
    # Split top-level chunks preserving <details open><summary>मूलम्</summary>...</details>
    m_mula = regex.search(
        r"(<details open><summary>मूलम्</summary>\s*\n)(.*?)(\n</details>)",
        slice_txt,
        flags=regex.S,
    )
    if m_mula:
        before = slice_txt[: m_mula.start()].strip()
        mula_inner = m_mula.group(2).strip()
        after = slice_txt[m_mula.end() :].strip()
        if before:
            for pi, para in enumerate(before.split("\n\n")):
                blocks.append(("pre", pi, "", para.strip()))
        for pi, para in enumerate(mula_inner.split("\n\n")):
            blocks.append(("mUlam", pi, "", para.strip()))
        if after:
            for pi, para in enumerate(after.split("\n\n")):
                blocks.append(("comm", pi, "", para.strip()))
    else:
        for pi, para in enumerate(slice_txt.strip().split("\n\n")):
            if para.strip():
                blocks.append(("comm", pi, "", para.strip()))
    return blocks


def collect_targets(
    adhikaras: Optional[Sequence[int]] = None,
    min_severity: int = 1,
) -> List[Dict[str, Any]]:
    """Collect per-page repair targets across all 5 ṭīkā files."""
    _, adhikara_info = infer_structure_from_sarva_prastuti()
    pid_map = build_page_index_map()
    wanted_adhs = set(adhikaras) if adhikaras is not None else set(adhikara_info.keys())

    # Group garbled blocks by (adh_num, vol, pid_dev, pid_ascii, pdf_idx)
    pages: Dict[Tuple[int, str], Dict[str, Any]] = {}

    for adh_num in sorted(wanted_adhs):
        vibhaga_folder, adh_stem, _ = adhikara_info[adh_num]
        vol, start_idx, end_idx = ADHIKARA_PAGE_RANGES[adh_num]

        for tika_key, tika_folder, _ in TIKAS:
            md_path = TIKA_BASE_DIR / tika_folder / vibhaga_folder / f"{adh_stem}.md"
            if not md_path.is_file():
                continue
            txt = md_path.read_text(encoding="utf-8")
            parts = _PAGE_MARKER_RE.split(txt)
            for i in range(1, len(parts), 2):
                pid_dev = parts[i][3:-2]  # inside [[P...]]
                pid_ascii = pid_dev.translate(_DEV_TO_ASCII)
                slice_txt = parts[i + 1]
                pdf_idx = pid_map.get((vol, pid_ascii))
                if pdf_idx is None:
                    if pid_ascii.isdigit():
                        pdf_idx = int(pid_ascii) + 15
                    else:
                        continue

                blocks = _split_page_blocks(slice_txt)
                for role, pi, _, inner in blocks:
                    reason = is_true_garble(inner)
                    if not reason:
                        continue
                    sev = garble_severity(inner)
                    key = (adh_num, pid_ascii)
                    entry = pages.setdefault(
                        key,
                        {
                            "page_id": f"v{vol}_adh{adh_num:02d}_P{pid_ascii}",
                            "adh_num": adh_num,
                            "vol": vol,
                            "pid_dev": pid_dev,
                            "pid_ascii": pid_ascii,
                            "pdf_idx": pdf_idx,
                            "severity": 0,
                            "items": [],
                            "seen_mula": set(),
                        },
                    )
                    # De-duplicate identical mUlam garbles across the 5 TIkA files
                    if role == "mUlam":
                        sig = (pi, inner)
                        if sig in entry["seen_mula"]:
                            continue
                        entry["seen_mula"].add(sig)
                    item_key = f"{tika_key}:{role}:{pi}"
                    entry["items"].append(
                        {
                            "item_key": item_key,
                            "tika_key": tika_key,
                            "role": role,
                            "para_idx": pi,
                            "reason": reason,
                            "severity": sev,
                            "text": inner,
                        }
                    )
                    entry["severity"] += sev

    out = []
    for entry in pages.values():
        entry.pop("seen_mula", None)
        if entry["severity"] >= min_severity and entry["items"]:
            out.append(entry)
    out.sort(key=lambda r: (-r["severity"], r["adh_num"], r["pdf_idx"]))
    return out


def _coerce_val(val: Any, key: str) -> str:
    """Unwrap accidental single-item dict/list or stringified dict from JSON mode."""
    if isinstance(val, str) and val.startswith("{") and key in val:
        try:
            import ast
            parsed = ast.literal_eval(val)
            if isinstance(parsed, dict):
                val = parsed
        except Exception:
            pass
    while isinstance(val, (dict, list)):
        if isinstance(val, dict):
            norm = {str(k).strip("[]"): v for k, v in val.items()}
            if key in norm:
                val = norm[key]
            elif len(norm) == 1:
                val = next(iter(norm.values()))
            else:
                raise ValueError(f"Unexpected dict for {key}: {list(norm.keys())}")
        elif isinstance(val, list):
            if len(val) == 1:
                val = val[0]
            else:
                raise ValueError(f"Unexpected list for {key}: len={len(val)}")
    return str(val)


def build_prompt(target: Dict[str, Any]) -> str:
    vol = target["vol"]
    pdf_idx = target["pdf_idx"]
    raw_ocr_path = STATE_BASE_DIR / f"word_split_v{vol}" / f"p{pdf_idx:05d}.md"
    raw_ctx = ""
    if raw_ocr_path.is_file():
        raw_ctx = (
            "\n\nRaw mixed Tamil+Devanāgarī OCR for this page (use only as reading aid alongside the scan image):\n"
            + raw_ocr_path.read_text(encoding="utf-8")[:4500]
        )

    items_str = "\n\n".join(
        f"[{it['item_key']}] {it['text']}" for it in target["items"]
    )
    return (
        f"You are repairing OCR-corrupted Maṇipravāḷa (mixed Sanskrit Devanāgarī + Tamil) "
        f"paragraphs from Volume {vol}, printed page {target['pid_ascii']} against the attached scan image.\n"
        "For EACH listed bracketed key, inspect the scan image and produce its clean corrected text:\n"
        "- Write Sanskrit words (including tatsama stems like अर्थपञ्चक, सर्व, चरि inside Maṇipravāḷa compounds) in Devanāgarī script and pure Tamil words/suffixes in Tamil script (do NOT transliterate Tamil into Devanāgarī).\n"
        "- Fix all mangled ASCII/symbols (`♚`, `ß`, `Ü`, `60T`, `IT GOT`, `GOLD`, `¿TICO`, etc.), dropped or glued digits, and misread characters.\n"
        "- Strip any leaked 6-consonant script anchors (`கஙசஞடண`, `கசடண`, `कखगघङच`, `कसटण`) or stray `#Txx` tags.\n"
        "- Keep commentary markers like `(सा.दी:)`, `(सा.स्वा:)`, `(सा.प्र.)`, `(सा.वि.)`, `(सा.सं.)` intact if present in that block.\n"
        "- Return ONLY a JSON object mapping each exact key string (e.g. "
        f"\"{target['items'][0]['item_key']}\") to its corrected paragraph string."
        f"{raw_ctx}\n\nParagraphs to repair:\n{items_str}"
    )


def load_done_jsonl(jsonl_path: Path) -> Dict[str, Dict[str, Any]]:
    done: Dict[str, Dict[str, Any]] = {}
    if not jsonl_path.is_file():
        return done
    for ln in jsonl_path.read_text(encoding="utf-8").splitlines():
        if not ln.strip():
            continue
        try:
            rec = json.loads(ln)
        except json.JSONDecodeError:
            continue
        if rec.get("status") == "ok" and rec.get("page_id"):
            done[str(rec["page_id"])] = rec
    return done


def run_repair(
    targets: List[Dict[str, Any]],
    out_jsonl: Path,
    *,
    model_id: str = "gemini-4-neon-low",
    backend: str = "agy",
    api_key_path: str = "gemini_friends",
    dpi: int = 190,
    max_workers: int = 2,
    limit: int = 0,
    force_page_ids: Optional[Sequence[str]] = None,
) -> Dict[str, Dict[str, Any]]:
    import pymupdf
    from PIL import Image
    from doc_curation.pdf.ocr.gemini_repair import agy_generate_fn

    out_jsonl.parent.mkdir(parents=True, exist_ok=True)
    done = load_done_jsonl(out_jsonl)
    forced = set(force_page_ids or ())
    pending = [t for t in targets if (t["page_id"] not in done or t["page_id"] in forced)]
    if limit > 0:
        pending = pending[:limit]
    if not pending:
        print("Nothing pending to repair.")
        return done

    print(f"Running repair ({backend}/{model_id}) on {len(pending)} pages (already done: {len(done)})...")
    pdf_locks = {v: threading.Lock() for v in (1, 2, 3)}
    pdfs = {
        v: pymupdf.open(str(PDF_DIR / f"ra-tra-sA_5-commentaries_{v}.pdf"))
        for v in (1, 2, 3)
    }

    def _render(vol: int, pdf_idx: int) -> Image.Image:
        with pdf_locks[vol]:
            pix = pdfs[vol][pdf_idx].get_pixmap(dpi=dpi, colorspace=pymupdf.csRGB)
            return Image.frombytes("RGB", (pix.width, pix.height), pix.samples)

    def _parse_json_repairs(raw_text: str, expected_keys: List[str]) -> Dict[str, str]:
        data = json.loads(raw_text or "{}")
        if isinstance(data, list) and len(data) == 1 and isinstance(data[0], dict):
            data = data[0]
        if isinstance(data, list) and len(data) == len(expected_keys):
            repairs = {k: _coerce_val(v, k) for k, v in zip(expected_keys, data)}
        elif isinstance(data, dict):
            norm_data = {str(k).strip("[]"): v for k, v in data.items()}
            repairs = {k: _coerce_val(norm_data[k], k) for k in expected_keys if k in norm_data}
        else:
            raise ValueError(f"Expected dict JSON, got {type(data).__name__}")
        if not repairs:
            raise ValueError(f"No matching keys in JSON: {list(data.keys()) if isinstance(data, dict) else data}")
        return repairs

    def _run_one(target: Dict[str, Any]) -> Dict[str, Any]:
        im = _render(target["vol"], target["pdf_idx"])
        prompt = build_prompt(target)
        expected_keys = [it["item_key"] for it in target["items"]]

        if backend == "agy":
            try:
                raw_txt = agy_generate_fn("agy", None, im, prompt, model_id)
                repairs = _parse_json_repairs(raw_txt, expected_keys)
                return {
                    "page_id": target["page_id"],
                    "adh_num": target["adh_num"],
                    "vol": target["vol"],
                    "pid_dev": target["pid_dev"],
                    "pid_ascii": target["pid_ascii"],
                    "pdf_idx": target["pdf_idx"],
                    "status": "ok",
                    "model": model_id,
                    "key": f"agy:{model_id}",
                    "repairs": repairs,
                }
            except Exception as exc:
                return {
                    "page_id": target["page_id"],
                    "status": "error",
                    "error": f"{type(exc).__name__}: {str(exc)[:220]}",
                }

        from google.genai import types
        from doc_curation.llm.gemini import rotator
        from doc_curation.llm.gemini.keys import get_client

        def _call(api_key_path=api_key_path, cred_path=None):
            client = get_client(api_key_path, cred_path=cred_path)
            cfg_kw: Dict[str, Any] = {
                "response_mime_type": "application/json",
                "temperature": 0.0,
            }
            if "gemini-3" in model_id and "lite" not in model_id:
                cfg_kw["thinking_config"] = types.ThinkingConfig(thinking_budget=0)
            resp = client.models.generate_content(
                model=model_id,
                contents=[im, prompt],
                config=types.GenerateContentConfig(**cfg_kw),
            )
            return _parse_json_repairs(resp.text or "{}", expected_keys), api_key_path

        try:
            repairs, used_key = rotator._call_with_keys(
                _call, api_key_path=api_key_path, max_transient_retries=4
            )
            return {
                "page_id": target["page_id"],
                "adh_num": target["adh_num"],
                "vol": target["vol"],
                "pid_dev": target["pid_dev"],
                "pid_ascii": target["pid_ascii"],
                "pdf_idx": target["pdf_idx"],
                "status": "ok",
                "model": model_id,
                "key": used_key,
                "repairs": repairs,
            }
        except Exception as exc:
            return {
                "page_id": target["page_id"],
                "status": "error",
                "error": f"{type(exc).__name__}: {str(exc)[:220]}",
            }

    lock = threading.Lock()
    ok_n = 0
    err_n = 0
    consec_err = 0
    try:
        with out_jsonl.open("a", encoding="utf-8") as fh, ThreadPoolExecutor(
            max_workers=max(1, max_workers)
        ) as pool:
            futs = [pool.submit(_run_one, t) for t in pending]
            for fut in as_completed(futs):
                rec = fut.result()
                with lock:
                    fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
                    fh.flush()
                if rec.get("status") == "ok":
                    done[rec["page_id"]] = rec
                    ok_n += 1
                    consec_err = 0
                    print(f"  [ok {ok_n}/{len(pending)}] {rec['page_id']} via {rec['key']}", flush=True)
                else:
                    err_n += 1
                    consec_err += 1
                    print(f"  [ERR {err_n}] {rec['page_id']}: {rec.get('error')}", flush=True)
                    if consec_err >= 3:
                        print("Aborting batch after 3 consecutive errors.", flush=True)
                        for f in futs:
                            f.cancel()
                        break
    finally:
        for doc in pdfs.values():
            doc.close()
    print(f"Finished batch: ok={ok_n}, err={err_n}, total_done={len(done)}")
    return done


def to_manipravala_devanagari(text: str) -> str:
    """Convert Tamil spans to Devanāgarī Maṇipravāḷa and normalize punctuation."""
    from indic_transliteration import aksharamukha_helper

    cleaned = _ANCHOR_ARTIFACT_RE.sub("", text).strip()
    if regex.search(r"\p{Tamil}", cleaned):
        cleaned = regex.sub(
            r"[\p{Tamil}]+",
            lambda m: aksharamukha_helper.transliterate_tamil(
                m.group(0), dest_script="DEVANAGARI"
            ),
            cleaned,
        )
        cleaned = aksharamukha_helper.manipravaalify(cleaned)
    cleaned = regex.sub(r"(?<=[क-हअ-औा-ौ]):(?![-\s]*[—=]|-)", "ः", cleaned)
    cleaned = cleaned.replace("|", "।")
    return cleaned


def apply_repairs(
    jsonl_path: Path,
    *,
    adhikaras: Optional[Sequence[int]] = None,
    dry_run: bool = False,
) -> Tuple[int, int]:
    """Apply completed JSONL repairs back into ``5-tIkAH/`` Markdown files."""
    _, adhikara_info = infer_structure_from_sarva_prastuti()
    done = load_done_jsonl(jsonl_path)
    if not done:
        print("No completed repairs in", jsonl_path)
        return 0, 0

    wanted_adhs = set(adhikaras) if adhikaras is not None else set(adhikara_info.keys())
    by_adh_pid: Dict[Tuple[int, str], Dict[str, str]] = {}
    for rec in done.values():
        adh = int(rec["adh_num"])
        if adh in wanted_adhs:
            by_adh_pid[(adh, str(rec["pid_dev"]))] = {
                k: to_manipravala_devanagari(_coerce_val(v, k)) for k, v in rec["repairs"].items()
            }

    files_changed = 0
    blocks_replaced = 0

    for adh_num in sorted(wanted_adhs):
        vibhaga_folder, adh_stem, _ = adhikara_info[adh_num]
        for tika_key, tika_folder, _ in TIKAS:
            md_path = TIKA_BASE_DIR / tika_folder / vibhaga_folder / f"{adh_stem}.md"
            if not md_path.is_file():
                continue
            orig = md_path.read_text(encoding="utf-8")
            parts = _PAGE_MARKER_RE.split(orig)
            changed = False

            for i in range(1, len(parts), 2):
                pid_dev = parts[i][3:-2]
                repairs = by_adh_pid.get((adh_num, pid_dev))
                if not repairs:
                    continue
                slice_txt = parts[i + 1]

                # Also mirror mUlam repairs stored under any tika_key for this page
                mula_repairs = {
                    int(k.split(":")[2]): v
                    for k, v in repairs.items()
                    if k.split(":")[1] == "mUlam"
                }
                comm_repairs = {
                    int(k.split(":")[2]): v
                    for k, v in repairs.items()
                    if k.startswith(f"{tika_key}:comm:")
                }
                pre_repairs = {
                    int(k.split(":")[2]): v
                    for k, v in repairs.items()
                    if k.startswith(f"{tika_key}:pre:")
                }

                m_mula = regex.search(
                    r"(<details open><summary>मूलम्</summary>\s*\n)(.*?)(\n</details>)",
                    slice_txt,
                    flags=regex.S,
                )
                if m_mula:
                    before = slice_txt[: m_mula.start()].strip()
                    mula_inner = m_mula.group(2).strip()
                    after = slice_txt[m_mula.end() :].strip()

                    if before and pre_repairs:
                        b_paras = before.split("\n\n")
                        for idx, val in pre_repairs.items():
                            if 0 <= idx < len(b_paras):
                                b_paras[idx] = val
                                blocks_replaced += 1
                                changed = True
                        before = "\n\n".join(b_paras)

                    if mula_repairs:
                        m_paras = mula_inner.split("\n\n")
                        for idx, val in mula_repairs.items():
                            if 0 <= idx < len(m_paras):
                                m_paras[idx] = val
                                blocks_replaced += 1
                                changed = True
                        mula_inner = "\n\n".join(m_paras)

                    if after and comm_repairs:
                        a_paras = after.split("\n\n")
                        for idx, val in comm_repairs.items():
                            if 0 <= idx < len(a_paras):
                                a_paras[idx] = val
                                blocks_replaced += 1
                                changed = True
                        after = "\n\n".join(a_paras)

                    rebuilt = []
                    if before:
                        rebuilt.append(before)
                    rebuilt.append(f"{m_mula.group(1)}{mula_inner}{m_mula.group(3)}")
                    if after:
                        rebuilt.append(after)
                    parts[i + 1] = "\n\n" + "\n\n".join(rebuilt) + "\n\n"
                elif comm_repairs:
                    c_paras = slice_txt.strip().split("\n\n")
                    for idx, val in comm_repairs.items():
                        if 0 <= idx < len(c_paras):
                            c_paras[idx] = val
                            blocks_replaced += 1
                            changed = True
                    parts[i + 1] = "\n\n" + "\n\n".join(c_paras) + "\n\n"

            if changed:
                new_txt = "".join(parts)
                new_txt = regex.sub(r"\n{3,}", "\n\n", new_txt).strip() + "\n"
                if new_txt != orig:
                    files_changed += 1
                    if not dry_run:
                        md_path.write_text(new_txt, encoding="utf-8")

    print(f"Applied repairs: files_changed={files_changed}, blocks_replaced={blocks_replaced}")
    return files_changed, blocks_replaced


def main() -> int:
    ap = argparse.ArgumentParser(description="Targeted Gemini Vision re-OCR for 5-tIkAH.")
    ap.add_argument("--adhikaras", default=None, help="Comma-separated adhikara numbers, e.g. 30,31,32")
    ap.add_argument("--page-ids", default=None, help="Comma-separated page_id values to force-repair (e.g. v3_adh32_P702)")
    ap.add_argument("--min-severity", type=int, default=1)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--backend", choices=("agy", "api"), default="agy")
    ap.add_argument("--model", default=None)
    ap.add_argument("--api-key-path", default="gemini_friends")
    ap.add_argument("--workers", type=int, default=2)
    ap.add_argument("--jsonl", default=str(DEFAULT_JSONL))
    ap.add_argument("--stats", action="store_true", help="Only list target counts and exit")
    ap.add_argument("--apply", action="store_true", help="Apply completed JSONL repairs to 5-tIkAH")
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    adhs = (
        [int(x.strip()) for x in args.adhikaras.split(",") if x.strip()]
        if args.adhikaras
        else None
    )
    force_pids = (
        [x.strip() for x in args.page_ids.split(",") if x.strip()]
        if args.page_ids
        else None
    )
    jsonl_p = Path(args.jsonl)

    if args.apply:
        apply_repairs(jsonl_p, adhikaras=adhs, dry_run=args.dry_run)
        return 0

    targets = collect_targets(adhikaras=adhs, min_severity=args.min_severity)
    if force_pids:
        # Ensure forced pages are included even if previous pass lowered their heuristic severity
        existing_pids = {t["page_id"] for t in targets}
        if not existing_pids >= set(force_pids):
            # Also collect directly from jsonl metadata if clean-flagged earlier
            prev_done = load_done_jsonl(jsonl_p)
            for pid in force_pids:
                if pid not in existing_pids and pid in prev_done:
                    # Re-scan all paragraphs on that (adh, pid_dev)
                    rec = prev_done[pid]
                    adh_n = int(rec["adh_num"])
                    _, adh_info = infer_structure_from_sarva_prastuti()
                    vib, stem, _ = adh_info[adh_n]
                    items = []
                    for tk, tf, _ in TIKAS:
                        mdp = TIKA_BASE_DIR / tf / vib / f"{stem}.md"
                        if not mdp.is_file():
                            continue
                        parts = _PAGE_MARKER_RE.split(mdp.read_text(encoding="utf-8"))
                        for idx_p in range(1, len(parts), 2):
                            if parts[idx_p][3:-2] == rec["pid_dev"]:
                                for role, pi, _, inner in _split_page_blocks(parts[idx_p + 1]):
                                    if f"{tk}:{role}:{pi}" in rec.get("repairs", {}) or is_true_garble(inner):
                                        items.append({
                                            "item_key": f"{tk}:{role}:{pi}",
                                            "tika_key": tk,
                                            "role": role,
                                            "para_idx": pi,
                                            "reason": "forced",
                                            "severity": 50,
                                            "text": inner,
                                        })
                    if items:
                        targets.append({
                            "page_id": pid,
                            "adh_num": adh_n,
                            "vol": rec["vol"],
                            "pid_dev": rec["pid_dev"],
                            "pid_ascii": rec["pid_ascii"],
                            "pdf_idx": rec["pdf_idx"],
                            "severity": 50,
                            "items": items,
                        })
        targets = [t for t in targets if t["page_id"] in set(force_pids)]
    print(f"Collected {len(targets)} target pages (min_severity={args.min_severity}).")
    for t in targets[:10]:
        print(f"  {t['page_id']} (pdf_idx={t['pdf_idx']}, sev={t['severity']}, items={len(t['items'])})")
    if args.stats:
        return 0

    model_id = args.model or ("gemini-4-neon-low" if args.backend == "agy" else "gemini-4-neon")
    run_repair(
        targets,
        jsonl_p,
        model_id=model_id,
        backend=args.backend,
        api_key_path=args.api_key_path,
        max_workers=args.workers,
        limit=args.limit,
        force_page_ids=force_pids,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
