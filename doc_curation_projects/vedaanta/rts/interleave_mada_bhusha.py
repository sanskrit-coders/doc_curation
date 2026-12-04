#!/usr/bin/env python3
"""Interleave kn/mADa-bhUSha-kRShNamAchAryaH_kn (Kannada-in-Devanagari) below vijaya-rAghava in RTS sarva-prastutiH."""
from __future__ import annotations

import argparse
from pathlib import Path
import re
import sys
from typing import Dict, List, Optional, Tuple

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
from doc_curation.md.content_processor.details.common import split_details_and_gaps

RTS_BASE = Path(
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/"
    "venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH"
)
SARVA_DIR = RTS_BASE / "sarva-prastutiH"
MB_DIR = RTS_BASE / "kn/mADa-bhUSha-kRShNamAchAryaH_kn"
MB_TITLE = "माडभूषणं कृष्णमाचार्यः (क) (यान्त्रिक-पाठः)"

_NOISE_RE = re.compile(
    r"^(?:[\d०-९\s.,:;!\?\-_`'\"।॥*+=/\\<>|]{1,12}|"
    r"(?:[\d०-९]{1,4}\s+)?श्री[मनतद]{1,4}रह[स्स]्य\s*त्रय\s*सा[रक]े.*|"
    r"[\d०-९]{1,4}\s+[^\n]{3,45}धिकार[:ः]?|"
    r"[^\n]{3,45}धिकार[:ः]?\s+[\d०-९]{1,4}|"
    r"श्रीमते\s+(?:रामानुजाय|निगमान्त|हयग्रीवाय|लक्ष्मीनृसिंह|शठगोपाय).*|"
    r"स्थिरीकरण भागवु समाप्त.*|पदवाक्य योजना भाग.*|"
    r"[A-Za-z\s.,:;!?\-_'\"`]{1,15})$"
)

# Heuristics to recognize Kannada commentary lines vs Maṇipravāḷa/Sanskrit anchor lines
_KANNADA_HINT_RE = regex.compile(
    r"(?:दल्लि|दल्ली|गळु|गळ्|गळि|गळन्नु|गळाद|वाद|वादुदु|आद|आगि|आगुत्त|इरुत्त|हेळ|तिळि|माड|"
    r"ऎन्दु|ऎम्ब|ऎन्दरॆ|अन्दरॆ|हागॆ|इल्लि|बन्दु|होग|बेकु|बारदु|कूडदु|उण्टु|इल्लवु|सुत्तदॆ|सुत्तारॆ)"
)
_MANIPRAVALA_HINT_RE = regex.compile(
    r"[ऩऴऱ]|(?:ऎऩ्|आवदु|इल्लै|आगैयाल्|बडिये|किऱ|गिऱ|गिऩ्ऱ|कॊण्डु|मट्टु|इप्पडि|अप्पडि|ऎङ्ङऩे)"
)


def _find_adh_sarva_files(adh_num: int) -> List[Path]:
    hits = sorted(SARVA_DIR.glob(f"*/{adh_num:02d}_*"))
    if not hits:
        return []
    target = hits[0]
    if target.is_file():
        return [target]
    return sorted(p for p in target.rglob("*.md") if p.name != "_index.md")


def _find_mb_files() -> Dict[int, Path]:
    out: Dict[int, Path] = {}
    for p in sorted(MB_DIR.rglob("*.md")):
        if p.name == "_index.md" or "/alt/" in str(p) or "/00/" in str(p):
            continue
        m = re.match(r"^(\d{2})(?:_|\.)", p.name)
        if m:
            out[int(m.group(1))] = p
    return out


def parse_mb_file(md_path: Path) -> List[CommentaryItem]:
    """Group cleaned mADa-bhUSha lines into cohesive (anchor + Kannada commentary) units."""
    _, body = strip_frontmatter(md_path.read_text(encoding="utf-8"))
    clean_lines: List[str] = []
    for raw_ln in body.splitlines():
        s = raw_ln.strip().replace("\u200c", "").replace("\u200d", "")
        if not s:
            continue
        # Strip leading/trailing inline page numbers
        s = re.sub(r"^(?:[\d०-९]{1,4}\s+)?श्रीमद्रहस्य\s*त्रयसारे\s*(?:[\d०-९]{1,4})?", "", s).strip()
        s = re.sub(r"^[\d०-९]{3,4}\s+", "", s).strip()
        if not s or _NOISE_RE.match(s):
            continue
        # Skip single-token short OCR garbage (<4 Devanagari chars)
        if len(regex.findall(r"\p{Devanagari}", s)) < 4:
            continue
        clean_lines.append(s)

    if not clean_lines:
        return []

    # Group consecutive lines into semantic units:
    # A new unit starts when we encounter a Maṇipravāḷa mūlam quote or Sanskrit śloka
    # AFTER we have already accumulated Kannada commentary in the current unit.
    units: List[Tuple[str, List[str]]] = []  # (anchor_text, all_lines)
    cur_anchors: List[str] = []
    cur_lines: List[str] = []
    seen_kannada = False

    def _flush() -> None:
        nonlocal cur_anchors, cur_lines, seen_kannada
        if cur_lines:
            anc = " ".join(cur_anchors) if cur_anchors else cur_lines[0]
            units.append((anc, list(cur_lines)))
        cur_anchors = []
        cur_lines = []
        seen_kannada = False

    for s in clean_lines:
        is_kn = bool(_KANNADA_HINT_RE.search(s))
        is_mp = bool(_MANIPRAVALA_HINT_RE.search(s)) and not is_kn
        is_verse = bool(re.search(r"॥\s*[\d०-९]*\s*॥?$", s)) and not is_kn and len(s) < 260

        if seen_kannada and (is_mp or is_verse) and sum(len(x) for x in cur_lines) >= 120:
            _flush()

        cur_lines.append(s)
        if is_mp or is_verse or not is_kn:
            cur_anchors.append(s)
        if is_kn:
            seen_kannada = True

        # Cap huge units so DP granularity tracks clusters well
        if seen_kannada and sum(len(x) for x in cur_lines) > 1800 and s.endswith((".", "।", "॥")):
            _flush()

    _flush()

    items: List[CommentaryItem] = []
    for anc, lns in units:
        txt = "\n\n".join(lns)
        # Use anchor + opening text for SLP1 4-gram matching
        match_str = f"{anc[:250]} {lns[0][:150]}"
        slp = norm_dev_to_slp1(match_str)
        items.append(
            CommentaryItem(
                author=MB_TITLE,
                text=txt,
                source=md_path.name,
                preceding_mula_slp1=slp,
                preceding_mula_4g=make_4grams(slp),
                pratika_slp1=slp,
            )
        )
    return items


def interleave_adhikara(adh_num: int, mb_path: Path, dry_run: bool = False) -> Tuple[int, int, float]:
    host_files = _find_adh_sarva_files(adh_num)
    if not host_files:
        return 0, 0, 0.0
    items = parse_mb_file(mb_path)
    if not items:
        return 0, 0, 0.0

    file_tokens = []
    clusters: List[HostCluster] = []
    insert_pos: List[Tuple[int, int]] = []  # (file_idx, token_idx_after)

    for fi, hp in enumerate(host_files):
        raw = hp.read_text(encoding="utf-8")
        fm, body = strip_frontmatter(raw)
        pieces = split_details_and_gaps(body, skip_js_includes=False)
        tokens: List[Tuple[str, object]] = []
        cur: Optional[HostCluster] = None
        cur_vr_tok = -1
        cur_fallback_tok = -1

        def _flush() -> None:
            nonlocal cur, cur_vr_tok, cur_fallback_tok
            if cur is None:
                return
            cur.idx = len(clusters)
            cur.compute_index()
            clusters.append(cur)
            # Place directly below विजय-राघवः (क) (and its तात्पर्यम्), else before श्रीधरः / end
            tok_target = cur_vr_tok if cur_vr_tok >= 0 else cur_fallback_tok
            insert_pos.append((fi, tok_target))
            cur = None
            cur_vr_tok = -1
            cur_fallback_tok = -1

        for b, seg in pieces:
            if b is None:
                tokens.append(("GAP", seg))
                continue
            t = b.title.strip()
            if cur is not None and t == MB_TITLE:
                if tokens and tokens[-1][0] == "GAP" and not str(tokens[-1][1]).strip():
                    tokens.pop()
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
                        cur.mula_body = f"{cur.mula_body}\n\n{mb}".strip() if cur.mula_body else mb
                elif t.startswith("विजय-राघवः"):
                    cur_vr_tok = tok_i
                    vb = b.body_raw.strip()
                    if vb:
                        cur.mula_body = f"{cur.mula_body}\n{vb[:350]}".strip()
                if not t.startswith("श्रीधरः") and not t.startswith("उत्तमूर्"):
                    cur_fallback_tok = tok_i
        _flush()
        file_tokens.append((hp, raw, fm, tokens))

    if not clusters:
        return 0, 0, 0.0

    idxs, scores = align_items_dp(items, clusters)
    by_cluster: Dict[int, List[CommentaryItem]] = {}
    for it, ci in zip(items, idxs):
        by_cluster.setdefault(ci, []).append(it)

    ins_by_file: Dict[int, Dict[int, str]] = {}
    for ci, c_items in by_cluster.items():
        fi, tok_after = insert_pos[ci]
        merged_body = "\n\n".join(it.text for it in c_items)
        blk = f"\n\n<details><summary>{MB_TITLE}</summary>\n\n{merged_body}\n</details>"
        ins_by_file.setdefault(fi, {})[tok_after] = blk

    files_changed = 0
    blocks_written = 0
    for fi, (hp, orig_raw, fm, tokens) in enumerate(file_tokens):
        ins_map = ins_by_file.get(fi, {})
        out_chunks: List[str] = []
        for ti, (kind, val) in enumerate(tokens):
            if kind == "GAP":
                out_chunks.append(str(val))
            else:
                out_chunks.append(val.raw)  # type: ignore[attr-defined]
            if ti in ins_map:
                out_chunks.append(ins_map[ti])
                blocks_written += 1
        new_body = re.sub(r"\n{3,}", "\n\n", "".join(out_chunks)).strip() + "\n"
        new_txt = f"{fm}\n{new_body}" if fm else new_body
        if new_txt != orig_raw:
            files_changed += 1
            if not dry_run:
                hp.write_text(new_txt, encoding="utf-8")

    avg_s = sum(scores) / max(len(scores), 1)
    return files_changed, blocks_written, avg_s


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--adhikaras", default=None)
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    adhs = (
        {int(x.strip()) for x in args.adhikaras.split(",") if x.strip()}
        if args.adhikaras
        else None
    )
    mb_files = _find_mb_files()
    tot_fc, tot_bw = 0, 0
    for adh_num, mbp in sorted(mb_files.items()):
        if adhs is not None and adh_num not in adhs:
            continue
        fc, bw, avg_s = interleave_adhikara(adh_num, mbp, dry_run=args.dry_run)
        tot_fc += fc
        tot_bw += bw
        print(f"[adh {adh_num:02d}] {mbp.name}: blocks={bw:3d}, files_changed={fc:2d}, avg_score={avg_s:.2f}")
    print(f"Total mADa-bhUSha: {tot_bw} blocks across {tot_fc} files (dry_run={args.dry_run})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
