#!/usr/bin/env python3
"""Interleave shrIdharaH (clean Unicode Tamil) commentaries into RTS sarva-prastutiH.

Parses each file in ``shrIdharaH/`` into ``(anchor, heading, commentary)`` units
from ``मूलम् – ... / विळक्कम् - ...`` and ``<verse> / पॊरुळ् - ...`` pairs, aligns
monotonically onto ``sarva-prastutiH`` clusters via ``sarva_merger.align_items_dp``,
and inserts ``<details><summary>श्रीधरः (त)</summary>`` blocks idempotently.
"""
from __future__ import annotations

import argparse
from pathlib import Path
import re
import sys
from typing import Dict, List, Optional, Sequence, Tuple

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
SHRIDHARA_DIR = RTS_BASE / "shrIdharaH"
SHRIDHARA_TITLE = "श्रीधरः (त)"

_MULA_HDR_RE = re.compile(r"^\s*मूलम्\s*[-–—:]\s*")
_COMM_HDR_RE = re.compile(r"^\s*(?:विळक्कम्|पॊरुळ्)\s*[-–—:]\s*")
_NOISE_LINE_RE = re.compile(
    r"^(?:श्री[:ः]|श्रीमते रामानुजाय नम[:ः]|श्री रङ्गनायगि.*|श्री पत्मावदि.*|श्री निगमान्द.*|"
    r"स्वामि वेदान्तदेशिगऩ्.*|श्रीमत् रहस्यत्रयसारम्|\(मूलम्,.*|नम्बॆरुमाळ्.*|"
    r"श्री अहोबिल तासऩ्.*|\(Email:.*|[-–—\s]*\d+\s*\.?\s*.*अदिगारम्.*|कुरुबरम्बरासारम्|"
    r"तऩियऩ्गळ्|श्री कुरुबरम्बरासारम्)\s*$"
)


def _fix_weird_parens(text: str) -> str:
    """Repair inverted/mangled parentheses in shrIdharaH source."""
    # **)heading)** or **)heading)** -> **(heading)**
    text = re.sub(r"\*\*\)([^()\n]+?)\)\*\*", r"**(\1)**", text)
    text = re.sub(r"\*\*\)([^()\n]+?)\*\*", r"**(\1)**", text)
    # Inverted )number( or ) -5 - ( -> (number)
    text = re.sub(
        r"\)\s*([-–—\s]*[०-९\d]+(?:\s*[-–—,]\s*[०-९\d]+)*)\s*\(",
        lambda m: f"({re.sub(r'\\s+', ' ', m.group(1).strip())}) ",
        text,
    )
    # Inverted (ref( -> (ref)
    text = re.sub(
        r"(\([०-९\d]+(?:\s*[-–—,]\s*[०-९\d]+)+)\s*\(",
        r"\1)",
        text,
    )
    # Leading/standalone )heading) -> (heading)
    text = re.sub(
        r"(?m)(?:^|(?<=–\s)|(?<=-\s)|(?<=—\s))\)\s*([^()\n]{4,120}?)\)",
        r"(\1)",
        text,
    )
    # (लक्ष्मी तन्द्रम्: १७ – ९५ , ९६ , ९७ :( -> (लक्ष्मी तन्द्रम्: १७ – ९५, ९६, ९७):
    text = re.sub(r"(\([^()\n]{2,80}?):\(", r"\1):", text)
    # Specific unmatched parentheses in shrIdharaH source
    text = text.replace(
        "कुऱिप्पु:::: कुण्डदारोबाक्यानम्", "(कुऱिप्पु: कुण्डदारोबाक्यानम्"
    )
    text = text.replace(
        "कुऱिप्पु:::: मेले उळ्ळ मूलत्तिल् इवऱ्ऱुक्काऩ च्लोकङ्गळैक् कण्डु कॊळ्ग).",
        "(कुऱिप्पु: मेले उळ्ळ मूलत्तिल् इवऱ्ऱुक्काऩ च्लोकङ्गळैक् कण्डु कॊळ्ग).",
    )
    text = text.replace(
        "कुऱिप्पु: इदऱ्काऩ च्लोक वरिगळै मेले उळ्ळ मूलत्तिल् कण्डुगॊळ्वदु):",
        "(कुऱिप्पु: इदऱ्काऩ च्लोक वरिगळै मेले उळ्ळ मूलत्तिल् कण्डुगॊळ्वदु):",
    )
    text = text.replace(
        "मेले मूलत्तिल् “युवात्वादौ” ऎऩ्ऱुळ्ळ च्लोकम्)",
        "(मेले मूलत्तिल् “युवात्वादौ” ऎऩ्ऱुळ्ळ च्लोकम्)",
    )
    text = text.replace("(११, १२, १३) अदिगारम्)", "(११, १२, १३ अदिगारम्)")
    text = text.replace("हार्त्तानुगृहीत: सदादिगया -", "हार्त्तानुगृहीत: सदादिगया) -")
    text = text.replace("कूऱियबडिये इरुत्तल्)”", "कूऱियबडिये इरुत्तल्))”")
    text = text.replace(
        "ताऴ्न्दु निऱ्ऱल् (कैविडामल् इरुत्तल्",
        "ताऴ्न्दु निऱ्ऱल्) कैविडामल् इरुत्तल्",
    )
    text = text.replace(
        "अगक्कण् मूलमे सर्वेच्वरऩैत् तरिचित्तु वन्दार्).",
        "अगक्कण् मूलमे सर्वेच्वरऩैत् तरिचित्तु वन्दार्)).",
    )
    # Clean double spaces around newly closed parens
    text = re.sub(r"\)\s{2,}", ") ", text)
    return text


def _find_adh_sarva_files(adh_num: int) -> List[Path]:
    hits = sorted(SARVA_DIR.glob(f"*/{adh_num:02d}_*"))
    if not hits:
        return []
    target = hits[0]
    if target.is_file():
        return [target]
    return sorted(p for p in target.rglob("*.md") if p.name != "_index.md")


def _find_shridhara_files() -> Dict[int, Path]:
    out: Dict[int, Path] = {}
    for p in sorted(SHRIDHARA_DIR.rglob("*.md")):
        if p.name == "_index.md":
            continue
        m = re.match(r"^(\d{2})_", p.name)
        if m:
            out[int(m.group(1))] = p
    return out


def parse_shridhara_file(md_path: Path) -> List[CommentaryItem]:
    _, body = strip_frontmatter(md_path.read_text(encoding="utf-8"))

    # Clean blank/noise lines while preserving paragraph breaks
    cleaned_lines: List[str] = []
    started = False
    for ln in body.splitlines():
        s = ln.strip()
        if not started:
            if not s or _NOISE_LINE_RE.match(s):
                continue
            # First real verse / mula / heading
            started = True
        if _NOISE_LINE_RE.match(s):
            continue
        cleaned_lines.append(ln.rstrip())
    cleaned = "\n".join(cleaned_lines)

    # Split at start of each मूलम् or विळक्कम्/पॊरुळ् line
    parts = re.split(r"(?m)(?=^\s*(?:मूलम्|विळक्कम्|पॊरुळ्)\s*[-–—:])", cleaned)

    items: List[CommentaryItem] = []
    cur_anchor = ""
    pending_heading = ""

    def _split_trailing_heading(text: str) -> Tuple[str, str]:
        """If commentary ends with a short standalone heading paragraph (<90 chars, no ।॥.), extract it."""
        paras = [p.strip() for p in re.split(r"\n\s*\n", text) if p.strip()]
        if len(paras) >= 2:
            last = paras[-1]
            if (
                len(last) <= 95
                and "\n" not in last
                and not re.search(r"[।॥\.?!,;]$", last)
                and not _COMM_HDR_RE.match(last)
            ):
                return "\n\n".join(paras[:-1]).strip(), last
        return "\n\n".join(paras).strip(), ""

    for part in parts:
        part = part.strip()
        if not part:
            continue
        if _MULA_HDR_RE.match(part):
            # Previous non-mula text might hold heading if any; cur_anchor gets the mula text
            cur_anchor = _MULA_HDR_RE.sub("", part, count=1).strip()
            continue
        if _COMM_HDR_RE.match(part):
            raw_comm = _COMM_HDR_RE.sub("", part, count=1).strip()
            # Collapse internal wrapped lines inside each paragraph cleanly
            paras_norm = []
            for p in re.split(r"\n\s*\n", raw_comm):
                p_clean = " ".join(ln.strip() for ln in p.splitlines() if ln.strip())
                if p_clean:
                    paras_norm.append(p_clean)
            comm_norm = "\n\n".join(paras_norm)
            comm_body, next_hdr = _split_trailing_heading(comm_norm)
            if not comm_body:
                comm_body, next_hdr = comm_norm, ""

            if pending_heading:
                full_text = f"**{pending_heading}**  \n{comm_body}"
            else:
                full_text = comm_body
            full_text = _fix_weird_parens(full_text)
            pending_heading = next_hdr

            anchor_norm = " ".join(cur_anchor.splitlines()).strip()
            slp = norm_dev_to_slp1(anchor_norm[:220] if anchor_norm else comm_body[:160])
            items.append(
                CommentaryItem(
                    author=SHRIDHARA_TITLE,
                    text=full_text.strip(),
                    source=md_path.name,
                    preceding_mula_slp1=slp,
                    preceding_mula_4g=make_4grams(slp),
                    pratika_slp1=slp,
                )
            )
            cur_anchor = ""
        else:
            # Introductory verse / heading before पॊरुळ्
            lines_p = [ln.strip() for ln in part.splitlines() if ln.strip()]
            if len(lines_p) == 1 and len(lines_p[0]) <= 95 and not re.search(r"[।॥\.]$", lines_p[0]):
                pending_heading = lines_p[0]
            else:
                # Verse or verse+heading
                if len(lines_p) >= 2 and len(lines_p[0]) <= 60 and not re.search(r"[।॥\.]$", lines_p[0]):
                    pending_heading = lines_p[0]
                    cur_anchor = "\n".join(lines_p[1:])
                else:
                    cur_anchor = "\n".join(lines_p)

    return items


def interleave_adhikara(adh_num: int, sd_path: Path, dry_run: bool = False) -> Tuple[int, int, float]:
    host_files = _find_adh_sarva_files(adh_num)
    if not host_files:
        return 0, 0, 0.0
    items = parse_shridhara_file(sd_path)
    if not items:
        return 0, 0, 0.0

    # Parse all host files for this adhikara (stripping existing श्रीधरः (त) if re-running)
    file_tokens = []
    clusters: List[HostCluster] = []
    insert_pos: List[Tuple[int, int]] = []  # (file_idx, token_idx_after)

    for fi, hp in enumerate(host_files):
        raw = hp.read_text(encoding="utf-8")
        fm, body = strip_frontmatter(raw)
        pieces = split_details_and_gaps(body, skip_js_includes=False)
        tokens: List[Tuple[str, object]] = []
        cur: Optional[HostCluster] = None
        cur_anchor_tok = -1

        def _flush() -> None:
            nonlocal cur, cur_anchor_tok
            if cur is None:
                return
            cur.idx = len(clusters)
            cur.compute_index()
            clusters.append(cur)
            insert_pos.append((fi, cur_anchor_tok))
            cur = None
            cur_anchor_tok = -1

        for b, seg in pieces:
            if b is None:
                tokens.append(("GAP", seg))
                continue
            t = b.title.strip()
            if cur is not None and t == SHRIDHARA_TITLE:
                if tokens and tokens[-1][0] == "GAP" and not str(tokens[-1][1]).strip():
                    tokens.pop()
                continue
            tok_i = len(tokens)
            tokens.append(("DETAIL", b))
            if t.startswith("विश्वास-प्रस्तुतिः"):
                _flush()
                cur = HostCluster(idx=-1, vp_raw=b.raw, vp_body=b.body_raw.strip())
                cur_anchor_tok = tok_i
            elif cur is not None:
                if t.startswith("मूलम्"):
                    mb = b.body_raw.strip()
                    if mb:
                        cur.mula_body = f"{cur.mula_body}\n\n{mb}".strip() if cur.mula_body else mb
                cur_anchor_tok = tok_i
        _flush()
        file_tokens.append((hp, raw, fm, tokens))

    if not clusters:
        return 0, 0, 0.0

    idxs, scores = align_items_dp(items, clusters)
    by_cluster: Dict[int, List[CommentaryItem]] = {}
    for it, ci in zip(items, idxs):
        by_cluster.setdefault(ci, []).append(it)

    # Group insertions by file_idx -> token_idx
    ins_by_file: Dict[int, Dict[int, str]] = {}
    for ci, c_items in by_cluster.items():
        fi, tok_after = insert_pos[ci]
        merged_body = "\n\n".join(it.text for it in c_items)
        blk = f"\n\n<details><summary>{SHRIDHARA_TITLE}</summary>\n\n{merged_body}\n</details>"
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
    sd_files = _find_shridhara_files()
    tot_fc, tot_bw = 0, 0
    for adh_num, sdp in sorted(sd_files.items()):
        if adhs is not None and adh_num not in adhs:
            continue
        fc, bw, avg_s = interleave_adhikara(adh_num, sdp, dry_run=args.dry_run)
        tot_fc += fc
        tot_bw += bw
        print(f"[adh {adh_num:02d}] {sdp.name}: blocks={bw:3d}, files_changed={fc:2d}, avg_score={avg_s:.2f}")
    print(f"Total shrIdharaH: {tot_bw} blocks across {tot_fc} files (dry_run={args.dry_run})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
