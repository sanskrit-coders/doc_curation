#!/usr/bin/env python3
"""Proofread, clean, and re-align Saragūru Māḍabhūṣaṇa-Kṛṣṇamācārya's Sāracandrikā in RTS sarva-prastutiH.

Fixes four structural defects in the legacy bulk-OCR ingestion:
1. Renames ``माडभूषणं कृष्णमाचार्यः`` -> ``माडभूषण-कृष्णमाचार्यः``.
2. Reads PDF page scans directly via VLM (default ``agy:gemini-4-hydrogen-medium``),
   separating the top-box core mūla text (kept only as a short alignment anchor,
   never repeated inside commentary), stripping running page headers/numbers, and
   separating bottom footnotes.
3. Stitches multi-page continuations cleanly before splitting on pratīka boundaries
   so quotes/sentences are never cut across page or cluster boundaries.
4. Re-aligns monotonically against ``sarva-prastutiH`` ``विश्वास-प्रस्तुतिः`` clusters,
   transliterating Kannada -> Devanāgarī and binding footnotes near use.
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
import regex

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor.commentary.lemma_aligner import strip_frontmatter
from doc_curation.md.content_processor.commentary.sarva_merger import (
    CommentaryItem,
    HostCluster,
    align_items_dp,
    make_4grams,
    norm_dev_to_slp1,
)
from doc_curation.md.content_processor.details.common import (
    parse_details,
    split_details_and_gaps,
)
from doc_curation.md.content_processor.footnote import helper as footnote_helper

RTS_BASE = Path(
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/"
    "venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH"
)
SARVA_DIR = RTS_BASE / "sarva-prastutiH"
SMK_DIR = Path(
    "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/venkaTanAthaH/rts/smk"
)
PDF_V1 = SMK_DIR / "rts-kn_smk_1.pdf"
PDF_V2 = SMK_DIR / "rts-kn_smk_2.pdf"
CACHE_DIR = SMK_DIR / "proofread_cache"

OLD_MB_AUTHOR = "माडभूषणं कृष्णमाचार्यः"
NEW_MB_AUTHOR = "माडभूषण-कृष्णमाचार्यः"
MB_TITLE = f"{NEW_MB_AUTHOR} (क) (यान्त्रिक-पाठः)"
ALL_MB_TITLES = {
    f"{OLD_MB_AUTHOR} (क) (यान्त्रिक-पाठः)",
    f"{NEW_MB_AUTHOR} (क) (यान्त्रिक-पाठः)",
    f"{NEW_MB_AUTHOR} (क)",
}

# Exact 0-based PDF page ranges (vol, start_idx, end_idx) for Sāracandrikā Vols 1-2.
# Vol 1: printed page p -> 0-based PDF index p + 49 (verified for p. 3..561).
SMK_ADHIKARA_RANGES: Dict[int, Tuple[int, int, int]] = {
    0: (1, 52, 79),    # pp. 3..30
    1: (1, 80, 95),    # pp. 31..46
    2: (1, 96, 107),   # pp. 47..58
    3: (1, 108, 126),  # pp. 59..77
    4: (1, 127, 163),  # pp. 78..114
    5: (1, 164, 222),  # pp. 115..173
    6: (1, 223, 270),  # pp. 174..221
    7: (1, 271, 286),  # pp. 222..237
    8: (1, 287, 315),  # pp. 238..266
    9: (1, 316, 336),  # pp. 267..287
    10: (1, 337, 344), # pp. 288..295
    11: (1, 345, 375), # pp. 296..326
    12: (1, 376, 407), # pp. 327..358
    13: (1, 408, 418), # pp. 359..369
    14: (1, 419, 430), # pp. 370..381
    15: (1, 431, 463), # pp. 382..414
    16: (1, 464, 480), # pp. 415..431
    17: (1, 481, 496), # pp. 432..447
    18: (1, 497, 526), # pp. 448..477
    19: (1, 527, 538), # pp. 478..489
    20: (1, 539, 563), # pp. 490..514
    21: (1, 564, 580), # pp. 515..531
    22: (1, 581, 610), # pp. 532..561
    # Vol 2: printed pp. 564..1268
    23: (2, 24, 89),   # pp. 564..629
    24: (2, 90, 169),  # pp. 630..709
    25: (2, 170, 235), # pp. 710..775
    26: (2, 236, 264), # pp. 776..804
    27: (2, 265, 399), # pp. 805..939
    28: (2, 400, 498), # pp. 940..1038
    29: (2, 500, 668), # pp. 1040..1208
    30: (2, 670, 693), # pp. 1210..1233
    31: (2, 694, 707), # pp. 1234..1247
    32: (2, 708, 728), # pp. 1248..1268
}

_PAGE_PROMPT = """Transcribe ONLY the Sāracandrikā Kannada commentary (and any numbered footnotes at the bottom) from this scanned page of Rahasyatrayasāra.

Layout of each page:
- Top margin: running page number and header (e.g. "516 ಶ್ರೀಮದ್ರಹಸ್ಯತ್ರಯಸಾರೇ" or "ಗತಿಚಿಂತನಾಧಿಕಾರಃ 517") -> EXCLUDE completely.
- Chapter title / invocation header ("ಶ್ರೀಯೈ ನಮಃ", "21. ಅಥ ಗತಿಚಿಂತನಾಧಿಕಾರಃ", "ಶ್ರೀಮತೇ ನಿಗಮಾಂತ ಮಹಾದೇಶಿಕಾಯ ನಮಃ", "ಗತಿಚಿಂತನಾಧಿಕಾರಕ್ಕೆ 'ಸಾರಚಂದ್ರಿಕಾ' ವ್ಯಾಖ್ಯಾನ") -> EXCLUDE boilerplate lines, keep ONLY actual commentary prose.
- Upper section above the full-width horizontal divider rule: Rahasyatrayasāra core mūla text -> DO NOT copy the full core text into the commentary! Instead, for each new commentary unit starting on this page, put only the opening 5–12 words of the core passage being commented on in `mula_anchor_kannada`.
- Below the horizontal divider rule: Sāracandrikā Kannada commentary in clean, proofread Kannada Unicode (fixing any print smudges/broken glyphs accurately from context; preserving **bold** subheadings and **bold** pratīkas, plus any Sanskrit/Maṇipravāḷa/Tamil quotes embedded inside the commentary itself).
- Below any bottom horizontal rule: numbered footnotes (`1) ...`, `2) ...`). Keep each footnote verbatim in clean Kannada Unicode in `footnotes_kannada` (not mixed into commentary prose).

Return ONLY a single JSON object (no markdown fences):
{
  "page_num": "516",
  "segments": [
    {
      "continues_from_prev": true,
      "mula_anchor_kannada": "",
      "heading": "",
      "commentary_kannada": "...",
      "footnotes_kannada": ""
    }
  ]
}"""


def _natural_rel_key(p: Path) -> Tuple[Tuple[int, str], ...]:
    return tuple(
        (int(m.group(1)), part) if (m := re.match(r"^(\d+)", part)) else (999999, part)
        for part in p.relative_to(SARVA_DIR).parts
    )


def find_adh_sarva_files(adh_num: int) -> List[Path]:
    hits = sorted(SARVA_DIR.glob(f"*/{adh_num:02d}_*"))
    if not hits:
        return []
    target = hits[0]
    if target.is_file():
        return [target]
    return sorted((p for p in target.rglob("*.md") if p.name != "_index.md"), key=_natural_rel_key)


def rename_author_in_sarva(dry_run: bool = False) -> Tuple[int, int]:
    """Rename ``माडभूषणं कृष्णमाचार्यः`` -> ``माडभूषण-कृष्णमाचार्यः`` across ``sarva-prastutiH/``."""
    files_changed = 0
    replacements = 0
    for fp in sorted(SARVA_DIR.rglob("*.md")):
        txt = fp.read_text(encoding="utf-8")
        if OLD_MB_AUTHOR not in txt:
            continue
        cnt = txt.count(OLD_MB_AUTHOR)
        new_txt = txt.replace(OLD_MB_AUTHOR, NEW_MB_AUTHOR)
        if new_txt != txt:
            files_changed += 1
            replacements += cnt
            if not dry_run:
                fp.write_text(new_txt, encoding="utf-8")
    return files_changed, replacements


def _cache_path(vol: int) -> Path:
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    return CACHE_DIR / f"v{vol}_pages.jsonl"


def load_page_cache(vol: int) -> Dict[int, Dict[str, Any]]:
    cp = _cache_path(vol)
    done: Dict[int, Dict[str, Any]] = {}
    if not cp.is_file():
        return done
    for ln in cp.read_text(encoding="utf-8").splitlines():
        if not ln.strip():
            continue
        try:
            row = json.loads(ln)
        except Exception:
            continue
        if row.get("status") == "ok" and "pdf_idx" in row:
            done[int(row["pdf_idx"])] = row
    return done


def _parse_json_response(raw: str) -> Dict[str, Any]:
    s = (raw or "").strip()
    m = re.search(r"```(?:json)?\s*\n(.*?)\n```", s, flags=re.S)
    if m:
        s = m.group(1).strip()
    data = json.loads(s)
    if isinstance(data, list) and len(data) == 1 and isinstance(data[0], dict):
        data = data[0]
    if not isinstance(data, dict) or not isinstance(data.get("segments"), list):
        raise ValueError(f"Unexpected JSON response shape: {type(data).__name__}")
    return data


def proofread_pages(
    vol: int,
    pdf_indices: List[int],
    *,
    model_id: str = "gemini-4-hydrogen-medium",
    max_workers: int = 2,
    dpi: int = 180,
) -> Dict[int, Dict[str, Any]]:
    import pymupdf
    from PIL import Image
    from doc_curation.pdf.ocr.gemini_repair import agy_generate_fn

    done = load_page_cache(vol)
    pending = [i for i in pdf_indices if i not in done]
    if not pending:
        return done

    pdf_path = PDF_V1 if vol == 1 else PDF_V2
    doc = pymupdf.open(str(pdf_path))
    pdf_lock = threading.Lock()
    write_lock = threading.Lock()
    cp = _cache_path(vol)

    print(
        f"Proofreading v{vol} pages ({len(pending)} pending, {len(done)} cached) via agy:{model_id}...",
        flush=True,
    )

    def _run_one(idx: int) -> Dict[str, Any]:
        with pdf_lock:
            pix = doc[idx].get_pixmap(dpi=dpi, colorspace=pymupdf.csRGB)
            im = Image.frombytes("RGB", (pix.width, pix.height), pix.samples)
        try:
            raw = agy_generate_fn("agy", None, im, _PAGE_PROMPT, model_id)
            parsed = _parse_json_response(raw)
            return {
                "vol": vol,
                "pdf_idx": idx,
                "status": "ok",
                "model": model_id,
                "page_num": str(parsed.get("page_num", "")).strip(),
                "segments": parsed["segments"],
            }
        except Exception as exc:
            return {
                "vol": vol,
                "pdf_idx": idx,
                "status": "error",
                "error": f"{type(exc).__name__}: {str(exc)[:220]}",
            }

    ok_n, err_n, consec = 0, 0, 0
    failed_idxs: List[int] = []
    try:
        with ThreadPoolExecutor(max_workers=max(1, max_workers)) as pool:
            futs = {pool.submit(_run_one, idx): idx for idx in pending}
            for fut in as_completed(futs):
                row = fut.result()
                with write_lock:
                    with cp.open("a", encoding="utf-8") as fh:
                        fh.write(json.dumps(row, ensure_ascii=False) + "\n")
                    if row["status"] == "ok":
                        done[int(row["pdf_idx"])] = row
                        ok_n += 1
                        consec = 0
                        print(
                            f"  [ok {ok_n}/{len(pending)}] v{vol} idx={row['pdf_idx']} (p.{row.get('page_num', '?')}, segs={len(row['segments'])})",
                            flush=True,
                        )
                    else:
                        err_n += 1
                        consec += 1
                        failed_idxs.append(int(row["pdf_idx"]))
                        print(f"  [ERR {err_n}] v{vol} idx={row['pdf_idx']}: {row['error']}", flush=True)
                        if consec >= 5:
                            for f2 in futs:
                                f2.cancel()
                            raise RuntimeError("Aborting after 5 consecutive VLM errors.")
        # Retry single transient failures sequentially once
        for ridx in failed_idxs:
            if ridx in done:
                continue
            print(f"  [retry] v{vol} idx={ridx}...", flush=True)
            row = _run_one(ridx)
            with cp.open("a", encoding="utf-8") as fh:
                fh.write(json.dumps(row, ensure_ascii=False) + "\n")
            if row["status"] == "ok":
                done[int(row["pdf_idx"])] = row
                ok_n += 1
                err_n = max(0, err_n - 1)
                print(
                    f"  [retry ok] v{vol} idx={ridx} (p.{row.get('page_num', '?')}, segs={len(row['segments'])})",
                    flush=True,
                )
            else:
                print(f"  [retry ERR] v{vol} idx={ridx}: {row['error']}", flush=True)
    finally:
        doc.close()

    print(f"Finished v{vol}: ok={ok_n}, err={err_n}, total_cached={len(done)}", flush=True)
    return done


def _kn_to_dev(kn_text: str) -> str:
    if not kn_text.strip():
        return ""
    dev = sanscript.transliterate(kn_text, sanscript.KANNADA, sanscript.DEVANAGARI)
    dev = dev.replace("\u200c", "").replace("\u200d", "")
    # Clean spacing & stray pipe artifacts
    dev = re.sub(r"\s*\|\|\s*", "॥ ", dev)
    dev = re.sub(r"\s*\|\s*", "। ", dev)
    # Normalize Kannada-style Sanskrit s-avagraha (e.g. तेsर्चिषम् -> तेऽर्चिषम्)
    dev = regex.sub(r"(\p{Devanagari})s(\p{Devanagari})", r"\1ऽ\2", dev)
    dev = re.sub(r"[ \t]{2,}", " ", dev)
    return dev.strip()


_BOILERPLATE_RE = re.compile(
    r"^(?:श्रीयै\s+नमः|"
    r"श्रीमते\s+(?:रामानुजाय|निगमान्त\s*महादेशिकाय|लक्ष्मी\s*हयग्रीवाय|हयग्रीवाय|शठकोपाय)\s+नमः|"
    r"अस्मद्\s*गुरु\s*परम्परायै\s+नमः|"
    r"(?:\d{1,3}\.\s*(?:अथ\s+)?)?[^\n]{3,60}(?:अधिकारक्के|सारक्के)\s+[“\"]?सारचन्द्रिका[”\"]?\s+व्याख्यान.*|"
    r"इति\s+श्रीमद्रहस्यत्रयसारद\s+.*[“\"]?सारचन्द्रिका[”\"]?\s+व्याख्यानवु\s+समाप्त.*)$"
)


def _strip_boilerplate_lines(dev_text: str) -> str:
    kept = []
    for ln in dev_text.splitlines():
        s = ln.strip()
        if not s:
            if kept and kept[-1] != "":
                kept.append("")
            continue
        if _BOILERPLATE_RE.match(s):
            continue
        kept.append(s)
    return "\n".join(kept).strip()


def _parse_page_footnotes(fn_dev: str, page_tag: str) -> List[Tuple[str, str, str]]:
    """Parse ``1) ... 2) ...`` footnotes into ``[(orig_num, fn_id, body), ...]``."""
    if not fn_dev.strip():
        return []
    # Split both at line start `N)` and inline `  N) ` (non-capturing so no stray digit chunks!)
    parts = re.split(r"(?=^\s*[०-९0-9]+\)\s*)|(?<=[^\n])\s+(?=[०-९0-9]+\)\s+)", fn_dev.strip(), flags=re.M)
    out: List[Tuple[str, str, str]] = []
    seen_ids: set[str] = set()
    for ch in parts:
        ch = ch.strip()
        if not ch:
            continue
        m = re.match(r"^([०-९0-9]+)\)\s*(.*)$", ch, flags=re.S)
        if m:
            num = m.group(1).translate(str.maketrans("०१२३४५६७८९", "0123456789"))
            body = m.group(2).strip()
            # Skip stray bare numbers / punctuation
            if not body or re.fullmatch(r"[०-९0-9.\s,;:।॥\-–]+", body):
                continue
            fid = f"mk_{page_tag}_{num}"
            if fid in seen_ids:
                # Merge duplicate page/num cleanly if split across chunks
                for idx_e, (on, efid, eb) in enumerate(out):
                    if efid == fid:
                        if body not in eb:
                            out[idx_e] = (on, efid, (eb + " " + body).strip())
                        break
            else:
                seen_ids.add(fid)
                out.append((num, fid, body))
        elif out:
            n0, fid0, b0 = out[-1]
            out[-1] = (n0, fid0, (b0 + "\n" + ch).strip())
        else:
            if not re.fullmatch(r"[०-९0-9.\s,;:।॥\-–]+", ch):
                fid = f"mk_{page_tag}_1"
                seen_ids.add(fid)
                out.append(("1", fid, ch))
    return out


def _join_continuation(prev_text: str, next_text: str) -> str:
    p = prev_text.rstrip()
    n = next_text.lstrip()
    if not p:
        return n
    if not n:
        return p
    # If previous ended mid-word with hyphen or mid-sentence without terminal punct, join cleanly
    if p.endswith("-"):
        return p[:-1] + n
    if p.endswith((".", "।", "॥", "?", "!", ":")):
        return f"{p}\n\n{n}"
    # Join mid-sentence line break across pages with a single space
    return f"{p} {n}"


def _format_prose_breaks(dev_text: str) -> str:
    """Apply clean Markdown soft-breaks (`  \\n`) inside paragraphs without breaking headings/quotes."""
    paras = re.split(r"\n\s*\n", dev_text.strip())
    out_paras: List[str] = []
    for p in paras:
        p = p.strip()
        if not p:
            continue
        # Leave standalone footnote defs, blockquotes, or short pure bold headings intact
        if p.startswith(("[^", ">")) and "\n" not in p:
            out_paras.append(p)
            continue
        if p.startswith("**") and p.endswith("**") and "\n" not in p and len(p) < 120:
            out_paras.append(p)
            continue
        if "\n" in p:
            lns = [ln.strip() for ln in p.splitlines() if ln.strip()]
            # Preserve poetry / quoted verse lines with two trailing spaces
            out_paras.append("  \n".join(lns))
            continue
        # Break after sentence-ending । / ॥ / ? / ! when followed by another sentence in the same paragraph
        p_br = regex.sub(r"([।॥?!])\s+(?=[^\n”\"'\[\(])", r"\1  \n", p)
        # Also break at clear Kannada sentence periods (. followed by space + Indic letter or bold pratika)
        p_br = regex.sub(r"(?<=[\p{Devanagari}]{3})\.\s+(?=[\p{Devanagari}\*\“\"\(])", ".  \n", p_br)
        out_paras.append(p_br)
    return "\n\n".join(out_paras)


def build_adhikara_units(
    vol: int,
    pdf_indices: List[int],
    page_cache: Dict[int, Dict[str, Any]],
) -> List[Dict[str, Any]]:
    """Stitch proofread page segments into contiguous semantic units with near-use footnotes."""
    units: List[Dict[str, Any]] = []

    for idx in pdf_indices:
        row = page_cache[idx]
        pno = str(row.get("page_num") or idx).strip()
        pno_ascii = re.sub(r"[^0-9A-Za-z]+", "", pno) or str(idx)
        segs = row.get("segments") or []

        # Collect page-level footnotes
        page_fns: List[Tuple[str, str, str]] = []
        for s in segs:
            fn_dev = _kn_to_dev(str(s.get("footnotes_kannada") or ""))
            page_fns.extend(_parse_page_footnotes(fn_dev, pno_ascii))

        page_unit_idxs: List[int] = []
        for si, s in enumerate(segs):
            cont = bool(s.get("continues_from_prev", False))
            anc = _kn_to_dev(str(s.get("mula_anchor_kannada") or ""))
            hdr = _kn_to_dev(str(s.get("heading") or ""))
            body = _strip_boilerplate_lines(_kn_to_dev(str(s.get("commentary_kannada") or "")))
            if not body and not hdr:
                continue

            if cont and units and not hdr and not anc:
                units[-1]["body"] = _join_continuation(units[-1]["body"], body)
                if units[-1] and len(units) - 1 not in page_unit_idxs:
                    page_unit_idxs.append(len(units) - 1)
            else:
                units.append({
                    "anchor": anc,
                    "heading": hdr,
                    "body": body,
                    "footnotes": [],
                    "page_start": pno_ascii,
                })
                page_unit_idxs.append(len(units) - 1)

        # Store unit-level fallback footnotes separately so they attach AFTER all page continuations are stitched!
        if page_fns and page_unit_idxs:
            for orig_num, fn_id, fn_body in page_fns:
                if any(fid == fn_id for ui in page_unit_idxs for fid, _ in units[ui]["footnotes"]):
                    continue
                placed = False
                pat = re.compile(rf"(?:(?<=^)|(?<=[\s\(\"“\'\.,।॥])){re.escape(orig_num)}\)(?!\[\^)")
                for ui in page_unit_idxs:
                    if pat.search(units[ui]["body"]):
                        units[ui]["body"] = pat.sub(f"{orig_num})[^{fn_id}]", units[ui]["body"], count=1)
                        units[ui]["footnotes"].append((fn_id, fn_body))
                        placed = True
                        break
                if not placed:
                    ui = page_unit_idxs[-1]
                    units[ui].setdefault("unplaced_footnotes", []).append((fn_id, fn_body))

    # Attach any unplaced page footnotes at a clean sentence/paragraph boundary AFTER page continuations!
    for u in units:
        for fn_id, fn_body in u.get("unplaced_footnotes", []):
            # Prefer attaching at the end of the body (never mid-word across page breaks)
            u["body"] = u["body"].rstrip() + f"[^{fn_id}]"
            u["footnotes"].append((fn_id, fn_body))
        parts = []
        if u["heading"]:
            parts.append(f"**{u['heading'].strip('*').strip()}**")
        if u["body"]:
            parts.append(_format_prose_breaks(u["body"]))
        if u["footnotes"]:
            parts.extend(f"[^{fid}]: {fbody}" for fid, fbody in u["footnotes"])
        raw_text = "\n\n".join(parts)
        u["text"] = footnote_helper.define_footnotes_near_use(raw_text, preserve_ids=True).strip()
    return units


def _norm_rts_slp1(dev_text: str) -> str:
    """Normalize Maṇipravāḷa/Sanskrit/Kannada Devanāgarī into comparable SLP1."""
    s = regex.sub(r"\+\+\+\([^)]*\)\+\+\+", " ", dev_text)
    s = regex.sub(r"\[\^[^\]]+\]", " ", s)
    s = s.replace("ऩ", "न").replace("ऴ", "ळ").replace("ऱ", "र").replace("ऎ", "ए").replace("ऒ", "ओ")
    return norm_dev_to_slp1(s)


def _score_anchor_to_cluster(anc_slp: str, anc_4g: set[str], cl_slp: str, cl_4g: set[str]) -> float:
    if not anc_4g or not cl_4g:
        return 0.0
    ov = len(anc_4g & cl_4g)
    containment = ov / max(len(anc_4g), 1)
    dice = (2.0 * ov) / max(len(anc_4g) + len(cl_4g), 1)
    score = 3.0 * containment + 1.5 * dice
    if len(anc_slp) >= 12 and anc_slp[:14] in cl_slp:
        score += 2.0
    elif len(anc_slp) >= 8 and anc_slp[:9] in cl_slp:
        score += 1.0
    return score


def _align_anchors_monotonic_dp(
    anchors: List[Tuple[str, set[str]]],
    cluster_norms: List[Tuple[str, set[str]]],
    *,
    same_cluster_penalty: float = 0.05,
    skip_cluster_penalty: float = 0.001,
) -> Tuple[List[int], List[float]]:
    M, N = len(anchors), len(cluster_norms)
    if M == 0 or N == 0:
        return [], []
    S = [
        [_score_anchor_to_cluster(anchors[i][0], anchors[i][1], cluster_norms[j][0], cluster_norms[j][1]) for j in range(N)]
        for i in range(M)
    ]
    neg_inf = -1e18
    dp = [[neg_inf] * N for _ in range(M)]
    parent = [[-1] * N for _ in range(M)]
    for j in range(N):
        dp[0][j] = S[0][j] - 0.001 * j
    for i in range(1, M):
        best_lt_val = neg_inf
        best_lt_j = -1
        for j in range(N):
            best_val = dp[i - 1][j] - same_cluster_penalty
            best_pj = j
            if best_lt_j != -1:
                cand = best_lt_val - skip_cluster_penalty * (j - 1)
                if cand > best_val:
                    best_val = cand
                    best_pj = best_lt_j
            dp[i][j] = S[i][j] + best_val
            parent[i][j] = best_pj
            adj = dp[i - 1][j] + skip_cluster_penalty * j
            if adj > best_lt_val:
                best_lt_val = adj
                best_lt_j = j
    best_end_j = max(range(N), key=lambda j: dp[M - 1][j])
    assign = [0] * M
    cur_j = best_end_j
    for i in range(M - 1, -1, -1):
        assign[i] = cur_j
        cur_j = parent[i][cur_j]
    return assign, [S[i][assign[i]] for i in range(M)]


def _split_unit_by_pratika_window(
    unit_text: str,
    c_start: int,
    c_end: int,
    cluster_norms: List[Tuple[str, set[str]]],
) -> List[Tuple[int, str]]:
    """Split a long commentary unit across ``[c_start .. c_end]`` at clean sentence/paragraph bold-pratīka starts."""
    if c_end <= c_start or len(unit_text) < 400:
        return [(c_start, unit_text)]

    # Extract footnote definitions from unit_text so we re-bind each fn def to the sub-chunk referencing it
    fn_defs: Dict[str, str] = {}
    body_lines: List[str] = []
    cur_fn_id: Optional[str] = None
    cur_fn_lines: List[str] = []
    for ln in unit_text.splitlines():
        m_fn = re.match(r"^\[\^([^\]]+)\]:\s*(.*)$", ln)
        if m_fn:
            if cur_fn_id is not None:
                fn_defs[cur_fn_id] = "\n".join(cur_fn_lines).strip()
            cur_fn_id = m_fn.group(1)
            cur_fn_lines = [m_fn.group(2)]
        elif cur_fn_id is not None:
            if ln.strip() == "" or ln.startswith(("  ", "\t")) or not re.match(r"^(?:\*\*|[^\[\s])", ln):
                cur_fn_lines.append(ln)
            else:
                fn_defs[cur_fn_id] = "\n".join(cur_fn_lines).strip()
                cur_fn_id = None
                cur_fn_lines = []
                body_lines.append(ln)
        else:
            body_lines.append(ln)
    if cur_fn_id is not None:
        fn_defs[cur_fn_id] = "\n".join(cur_fn_lines).strip()

    clean_body = re.sub(r"\n{3,}", "\n\n", "\n".join(body_lines)).strip()
    paras = [p.strip() for p in re.split(r"\n\s*\n", clean_body) if p.strip()]
    # Also split long paragraphs into sentences (`  \n`) while keeping lines inside a paragraph grouped cleanly
    chunks: List[Tuple[str, bool]] = []  # (text, is_para_start)
    for p in paras:
        lns = [ln.strip() for ln in p.splitlines() if ln.strip()]
        # Never split inside a blockquote or verse block
        if p.startswith(">") or (len(lns) >= 2 and all(not ln.endswith((".", "।", "॥")) for ln in lns[:-1])):
            chunks.append((p, True))
        else:
            for li, ln in enumerate(lns):
                chunks.append((ln, li == 0))

    cur_c = c_start
    assigned: List[Tuple[int, str, bool]] = []
    for txt_seg, is_pstart in chunks:
        # Check if this segment introduces a new bold pratīka matching a later cluster
        bold_cands = re.findall(r"\*\*([^*]{4,90})\*\*", txt_seg[:260])
        # Skip pure section headings (bold line with no trailing explanation on the line)
        is_pure_hdr = is_pstart and txt_seg.startswith("**") and txt_seg.endswith("**") and len(txt_seg) < 120
        if bold_cands and not is_pure_hdr and cur_c < c_end:
            best_j = cur_c
            for cand_txt in bold_cands:
                pr_slp = _norm_rts_slp1(cand_txt)
                pr_4g = make_4grams(pr_slp)
                if len(pr_slp) < 6:
                    continue
                cur_sc = _score_anchor_to_cluster(pr_slp, pr_4g, cluster_norms[cur_c][0], cluster_norms[cur_c][1])
                best_sc = cur_sc
                for j in range(cur_c + 1, min(c_end + 1, cur_c + 16)):
                    sc = _score_anchor_to_cluster(pr_slp, pr_4g, cluster_norms[j][0], cluster_norms[j][1])
                    if sc > best_sc + 0.5 and sc >= 1.8:
                        best_sc = sc
                        best_j = j
                if best_j > cur_c:
                    cur_c = best_j
                    break
        assigned.append((cur_c, txt_seg, is_pstart))

    # Reassemble contiguous segments per cluster and re-attach referenced footnotes near use
    grouped: List[Tuple[int, List[Tuple[str, bool]]]] = []
    for ci, seg, is_p in assigned:
        if not grouped or grouped[-1][0] != ci:
            grouped.append((ci, [(seg, is_p)]))
        else:
            grouped[-1][1].append((seg, is_p))

    out: List[Tuple[int, str]] = []
    for ci, segs in grouped:
        rebuilt_paras: List[str] = []
        for seg, is_p in segs:
            if not rebuilt_paras or is_p:
                rebuilt_paras.append(seg)
            else:
                rebuilt_paras[-1] = rebuilt_paras[-1] + "  \n" + seg
        txt = "\n\n".join(rebuilt_paras)
        # Attach only fn_defs referenced in this sub-chunk
        refs = re.findall(r"\[\^([^\]]+)\](?!:)", txt)
        if refs:
            defs = [f"[^{r}]: {fn_defs[r]}" for r in dict.fromkeys(refs) if r in fn_defs]
            if defs:
                txt = txt + "\n\n" + "\n\n".join(defs)
                txt = footnote_helper.define_footnotes_near_use(txt, preserve_ids=True).strip()
        out.append((ci, txt.strip()))
    return out


def split_unit_on_numbered_pratika(units: List[Dict[str, Any]]) -> List[Dict[str, Any]]:
    """Compatibility helper; fine splitting is now done by ``_split_unit_by_pratika_window``."""
    return units


def _rebuild_sarvash_tikah_without_mb(tikah_raw: str) -> Tuple[str, str, int]:
    """Strip any existing ``माडभूषण*`` inner blocks and return ``(cleaned_tikah_raw, search_mula_text, insert_after_char_idx)``.

    ``insert_after_char_idx`` is relative to the returned ``cleaned_tikah_raw`` body, pointing
    directly after the last ``विजय-राघवः*`` block (or before ``श्रीधरः``/``उत्तमूर्``/``</details>``).
    """
    m_open = re.match(r"^(<details[^>]*><summary>[^<]+</summary>)(.*)(</details>)$", tikah_raw.strip(), flags=re.S)
    if not m_open:
        return tikah_raw, "", len(tikah_raw)
    op, inner, cl = m_open.group(1), m_open.group(2), m_open.group(3)
    pieces = split_details_and_gaps(inner, skip_js_includes=False)
    kept_pieces: List[Tuple[Optional[Any], str]] = []
    for b, seg in pieces:
        if b is not None and (b.title.strip() in ALL_MB_TITLES or b.title.strip().startswith("माडभूषण")):
            if kept_pieces and kept_pieces[-1][0] is None and not kept_pieces[-1][1].strip():
                kept_pieces.pop()
            continue
        kept_pieces.append((b, seg))

    mula_parts: List[str] = []
    out_parts: List[str] = []
    vr_end_pos = -1
    fallback_end_pos = 0
    for b, seg in kept_pieces:
        if b is None:
            out_parts.append(str(seg))
            continue
        t = b.title.strip()
        out_parts.append(b.raw)
        cur_pos = sum(len(x) for x in out_parts)
        if t.startswith("मूलम्"):
            mb = b.body_raw.strip()
            if mb:
                mula_parts.append(mb)
        elif t.startswith("विजय-राघवः"):
            vr_end_pos = cur_pos
            vb = b.body_raw.strip()
            if vb:
                mula_parts.append(vb[:350])
        if not t.startswith(("श्रीधरः", "उत्तमूर्")):
            fallback_end_pos = cur_pos

    cleaned_inner = "".join(out_parts)
    ins_offset = len(op) + (vr_end_pos if vr_end_pos >= 0 else fallback_end_pos)
    cleaned_raw = f"{op}{cleaned_inner}{cl}"
    return cleaned_raw, "\n\n".join(mula_parts).strip(), ins_offset


def reinterleave_adhikara(adh_num: int, *, dry_run: bool = False) -> Tuple[int, int, float]:
    vol, s_idx, e_idx = SMK_ADHIKARA_RANGES[adh_num]
    pdf_indices = list(range(s_idx, e_idx + 1))
    page_cache = load_page_cache(vol)
    missing = [i for i in pdf_indices if i not in page_cache]
    if missing:
        raise RuntimeError(f"Adhikara {adh_num} missing cached VLM pages: {missing}")

    units = build_adhikara_units(vol, pdf_indices, page_cache)
    host_files = find_adh_sarva_files(adh_num)
    if not host_files or not units:
        return 0, 0, 0.0

    file_tokens = []
    clusters: List[HostCluster] = []
    cluster_norms: List[Tuple[str, set[str]]] = []
    # For each cluster: (file_idx, token_idx_of_sarvash_tikah_or_vp, inner_ins_offset_or_None)
    insert_pos: List[Tuple[int, int, Optional[int]]] = []

    for fi, hp in enumerate(host_files):
        raw = hp.read_text(encoding="utf-8")
        fm, body = strip_frontmatter(raw)
        pieces = split_details_and_gaps(body, skip_js_includes=False)
        tokens: List[Tuple[str, object]] = []
        cur: Optional[HostCluster] = None
        cur_mula_only: List[str] = []
        cur_tikah_tok = -1
        cur_tikah_ins = -1
        cur_fallback_tok = -1

        def _flush() -> None:
            nonlocal cur, cur_mula_only, cur_tikah_tok, cur_tikah_ins, cur_fallback_tok
            if cur is None:
                return
            m_txt = f"{cur.vp_body}\n" + "\n".join(cur_mula_only)
            is_title_only = (
                not cur_mula_only
                and bool(re.search(r"॥\s*श्रीः\s*॥", cur.vp_body))
                and len(cur.vp_body) < 220
            )
            if not is_title_only:
                cur.idx = len(clusters)
                cur.mula_body = "\n".join(cur_mula_only).strip()
                cur.compute_index()
                clusters.append(cur)
                c_slp = _norm_rts_slp1(m_txt)
                cluster_norms.append((c_slp, make_4grams(c_slp)))
                if cur_tikah_tok >= 0:
                    insert_pos.append((fi, cur_tikah_tok, cur_tikah_ins))
                else:
                    insert_pos.append((fi, cur_fallback_tok, None))
            cur = None
            cur_mula_only = []
            cur_tikah_tok = -1
            cur_tikah_ins = -1
            cur_fallback_tok = -1

        for b, seg in pieces:
            if b is None:
                tokens.append(("GAP", seg))
                continue
            t = b.title.strip()
            if t in ALL_MB_TITLES or t.startswith("माडभूषण"):
                if tokens and tokens[-1][0] == "GAP" and not str(tokens[-1][1]).strip():
                    tokens.pop()
                continue
            if t == "सर्वाष् टीकाः":
                cleaned_raw, inner_mula, ins_off = _rebuild_sarvash_tikah_without_mb(b.raw)
                tok_i = len(tokens)
                tokens.append(("RAW_STR", cleaned_raw))
                if cur is not None:
                    # Collect ONLY inner मूलम् blocks for alignment (skip विजय-राघवः Kannada prose)
                    for ib in parse_details(cleaned_raw, recursive=True, skip_js_includes=False):
                        if ib.title.strip().startswith("मूलम्") and ib.body_raw.strip():
                            cur_mula_only.append(ib.body_raw.strip())
                    if cur_tikah_tok < 0 or inner_mula:
                        cur_tikah_tok = tok_i
                        cur_tikah_ins = ins_off
                continue

            tok_i = len(tokens)
            tokens.append(("DETAIL", b))
            if t.startswith("विश्वास-प्रस्तुतिः"):
                _flush()
                cur = HostCluster(idx=-1, vp_raw=b.raw, vp_body=b.body_raw.strip())
                cur_fallback_tok = tok_i
            elif cur is not None:
                if t.startswith("मूलम्"):
                    mb = b.body_raw.strip()
                    if mb:
                        cur_mula_only.append(mb)
                elif t.startswith("विजय-राघवः"):
                    cur_fallback_tok = tok_i
                elif not t.startswith(("श्रीधरः", "उत्तमूर्")):
                    cur_fallback_tok = tok_i
        _flush()
        file_tokens.append((hp, raw, fm, tokens))

    if not clusters:
        return 0, 0, 0.0

    anchors: List[Tuple[str, set[str]]] = []
    for u in units:
        anc_raw = u["anchor"].strip() or u["text"][:160].strip()
        if len(anc_raw) < 20:
            anc_raw = f"{anc_raw} {u['text'][:140]}".strip()
        slp = _norm_rts_slp1(anc_raw)
        anchors.append((slp, make_4grams(slp)))

    idxs, scores = _align_anchors_monotonic_dp(anchors, cluster_norms)
    by_cluster: Dict[int, List[str]] = {}
    for ui, (u, ci) in enumerate(zip(units, idxs)):
        next_ci = (idxs[ui + 1] - 1) if ui + 1 < len(idxs) else (len(clusters) - 1)
        c_end = max(ci, next_ci)
        sub_pieces = _split_unit_by_pratika_window(u["text"], ci, c_end, cluster_norms)
        for sub_ci, sub_txt in sub_pieces:
            by_cluster.setdefault(sub_ci, []).append(sub_txt)

    # Group insertions by (file_idx, token_idx) -> (inner_ins_offset_or_None, block_text)
    ins_by_file: Dict[int, Dict[int, Tuple[Optional[int], str]]] = {}
    for ci, c_texts in sorted(by_cluster.items()):
        fi, tok_idx, inner_off = insert_pos[ci]
        merged_body = "\n\n".join(c_texts)
        blk = f"\n\n<details><summary>{MB_TITLE}</summary>\n\n{merged_body}\n</details>"
        ins_by_file.setdefault(fi, {})[tok_idx] = (inner_off, blk)

    files_changed = 0
    blocks_written = 0
    for fi, (hp, orig_raw, fm, tokens) in enumerate(file_tokens):
        ins_map = ins_by_file.get(fi, {})
        out_chunks: List[str] = []
        for ti, (kind, val) in enumerate(tokens):
            if kind == "GAP":
                out_chunks.append(str(val))
                continue
            raw_tok = str(val) if kind == "RAW_STR" else val.raw  # type: ignore[attr-defined]
            if ti in ins_map:
                inner_off, blk = ins_map[ti]
                if inner_off is not None:
                    raw_tok = raw_tok[:inner_off] + blk + raw_tok[inner_off:]
                    out_chunks.append(raw_tok)
                else:
                    out_chunks.append(raw_tok)
                    out_chunks.append(blk)
                blocks_written += 1
            else:
                out_chunks.append(raw_tok)
        new_body = re.sub(r"\n{3,}", "\n\n", "".join(out_chunks)).strip() + "\n"
        new_txt = f"{fm}\n{new_body}" if fm else new_body
        assert new_txt.count("<details") == new_txt.count("</details>"), hp
        if new_txt != orig_raw:
            files_changed += 1
            if not dry_run:
                hp.write_text(new_txt, encoding="utf-8")

    avg_s = sum(scores) / max(len(scores), 1)
    return files_changed, blocks_written, avg_s


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--rename-only", action="store_true")
    ap.add_argument("--adhikaras", default=None, help="Comma-separated adhikara numbers (e.g. 21 or 20,21,22)")
    ap.add_argument("--model", default="gemini-4-hydrogen-medium")
    ap.add_argument("--workers", type=int, default=2)
    ap.add_argument("--dpi", type=int, default=180)
    ap.add_argument("--skip-vlm", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    fc, rep = rename_author_in_sarva(dry_run=args.dry_run)
    print(f"Renamed {OLD_MB_AUTHOR} -> {NEW_MB_AUTHOR}: {rep} occurrences across {fc} files (dry_run={args.dry_run})")
    if args.rename_only or not args.adhikaras:
        return 0

    adhs = [int(x.strip()) for x in args.adhikaras.split(",") if x.strip()]
    for adh_num in adhs:
        if adh_num not in SMK_ADHIKARA_RANGES:
            print(f"[skip] adh {adh_num}: page range not mapped yet")
            continue
        vol, s_idx, e_idx = SMK_ADHIKARA_RANGES[adh_num]
        if not args.skip_vlm:
            proofread_pages(vol, list(range(s_idx, e_idx + 1)), model_id=args.model, max_workers=args.workers, dpi=args.dpi)
        fc2, bw2, avg_s = reinterleave_adhikara(adh_num, dry_run=args.dry_run)
        print(f"[adh {adh_num:02d}] re-interleaved: blocks={bw2}, files_changed={fc2}, avg_score={avg_s:.2f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
