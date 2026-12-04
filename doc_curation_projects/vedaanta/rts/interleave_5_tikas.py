#!/usr/bin/env python3
"""Interleave 5-tIkAH commentaries into RTS sarva-prastutiH host files.

Aligns each commentary stream (dIpikA, AsvAdinI, prakAshikA, vivaraNI,
sangrahaH) from ``5-tIkAH/<tika>/<vibhaga>/<adh>.md`` onto the fine-grained
``मूलम्`` / ``विश्वास-प्रस्तुतिः`` clusters across ``sarva-prastutiH/`` using
``doc_curation.md.content_processor.commentary.sarva_merger``'s monotonic
Viterbi DP (zero retyping, zero LLM cost).
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
from pathlib import Path
import re
from typing import Dict, List, Optional, Sequence, Tuple

import regex

from doc_curation.md.content_processor.commentary.lemma_aligner import strip_frontmatter
from doc_curation.md.content_processor.commentary.sarva_merger import (
    CommentaryItem,
    HostCluster,
    align_items_dp,
    make_4grams,
    norm_dev_to_slp1,
    set_containment,
)
from doc_curation.md.content_processor.details.common import (
    DetailBlock,
    count_details_tags,
    split_details_and_gaps,
)
from doc_curation_projects.vedaanta.rts.split_5_tikas import (
    SARVA_PRASTUTI_DIR,
    TIKAS,
    TIKA_BASE_DIR,
    infer_structure_from_sarva_prastuti,
)

TIKA_SUMMARY_TITLES: Dict[str, str] = {
    "dIpikA": "१७५५ श्रीनिवासः - सार-दीपिका (यान्त्रिक-पाठः)",
    "AsvAdinI": "१७५० गोपाल-देशिकः - सारास्वादिनी (यान्त्रिक-पाठः)",
    "prakAshikA": "१९०७ भारद्वाज-श्रीनिवासः - सार-प्रकाशिका (यान्त्रिक-पाठः)",
    "vivaraNI": "श्रीशैल-श्रीनिवासः - सार-विवरणी (यान्त्रिक-पाठः)",
    "sangrahaH": "परकाल-यतिः - सार-प्रकाशिका-सङ्ग्रहः (यान्त्रिक-पाठः)",
}

LEGACY_TIKA_TITLE_MAP: Dict[str, str] = {
    "सार-दीपिका": "१७५५ श्रीनिवासः - सार-दीपिका (यान्त्रिक-पाठः)",
    "श्रीनिवासः - सार-दीपिका": "१७५५ श्रीनिवासः - सार-दीपिका (यान्त्रिक-पाठः)",
    "१७५५ श्रीनिवासः - सार-दीपिका": "१७५५ श्रीनिवासः - सार-दीपिका (यान्त्रिक-पाठः)",
    "सारास्वादिनी": "१७५० गोपाल-देशिकः - सारास्वादिनी (यान्त्रिक-पाठः)",
    "गोपाल-देशिकः - सारास्वादिनी": "१७५० गोपाल-देशिकः - सारास्वादिनी (यान्त्रिक-पाठः)",
    "१७५० गोपाल-देशिकः - सारास्वादिनी": "१७५० गोपाल-देशिकः - सारास्वादिनी (यान्त्रिक-पाठः)",
    "सार-प्रकाशिका": "१९०७ भारद्वाज-श्रीनिवासः - सार-प्रकाशिका (यान्त्रिक-पाठः)",
    "भारद्वाज-श्रीनिवासः - सार-प्रकाशिका": "१९०७ भारद्वाज-श्रीनिवासः - सार-प्रकाशिका (यान्त्रिक-पाठः)",
    "१९०७ भारद्वाज-श्रीनिवासः - सार-प्रकाशिका": "१९०७ भारद्वाज-श्रीनिवासः - सार-प्रकाशिका (यान्त्रिक-पाठः)",
    "सार-विवरणी": "श्रीशैल-श्रीनिवासः - सार-विवरणी (यान्त्रिक-पाठः)",
    "श्रीशैल-श्रीनिवासः - सार-विवरणी": "श्रीशैल-श्रीनिवासः - सार-विवरणी (यान्त्रिक-पाठः)",
    "सार-प्रकाशिका-सङ्ग्रहः": "परकाल-यतिः - सार-प्रकाशिका-सङ्ग्रहः (यान्त्रिक-पाठः)",
    "परकाल-यतिः - सार-प्रकाशिका-सङ्ग्रहः": "परकाल-यतिः - सार-प्रकाशिका-सङ्ग्रहः (यान्त्रिक-पाठः)",
    "सा - सं": "परकाल-यतिः - सार-प्रकाशिका-सङ्ग्रहः (यान्त्रिक-पाठः)",
}

TIKA_ALIAS_SET = set(TIKA_SUMMARY_TITLES.values()) | set(LEGACY_TIKA_TITLE_MAP.keys())

_COMM_PREFIX_RE = regex.compile(
    r"^\s*(?:[१२३४५६1-6]\.\s*)?(?:\(?\s*(?:सां?|स|ना|पा|स्वा)[\s\.\:\,\;\-\u0903।]*(?:दी|दि|धी|स्वा|स्व|सा|वा|प्र|प|का|वि|बि|सं|स)[\s\.\:\,\;\-\u0903।]*\)?\s*)"
)
_PAGE_MARKER_RE = regex.compile(r"(?m)^\[\[P[^\]]+\]\]\s*$")
_VERSE_NUM_RE = re.compile(r"[।॥]\s*([०-९\d]{1,3})\s*[।॥]")


@dataclass
class HostFileData:
    path: Path
    frontmatter: str
    tokens: List[Tuple[str, object]]  # ("GAP", str) | ("DETAIL", DetailBlock) | ("CLUSTER_END", int)
    clusters: List[HostCluster]
    cluster_insert_after: List[int]  # token index after which 5-tIkAH blocks go
    removed_blocks: int = 0


def _collect_adhikara_host_files(vibhaga_folder: str, adh_stem: str) -> List[Path]:
    """Return ordered list of host .md files in ``sarva-prastutiH`` for an adhikAra."""
    base = SARVA_PRASTUTI_DIR / vibhaga_folder
    single = base / f"{adh_stem}.md"
    if single.is_file():
        return [single]
    sub_dir = base / adh_stem
    if not sub_dir.is_dir():
        return []
    files: List[Path] = []
    for p in sorted(sub_dir.rglob("*.md")):
        if p.name == "_index.md":
            continue
        files.append(p)
    return files


PRESERVE_MANUAL_FILES = {
    "24_IshvaraH.md",
    "11_parikaravibhAgAdhikAraH.md",
    "17_sarva-pApebhyaH.md",
}


def _parse_sarva_host_file(md_path: Path, cluster_offset: int, *, replace_auto: bool = False) -> HostFileData:
    raw = md_path.read_text(encoding="utf-8")
    fm, body = strip_frontmatter(raw)
    pieces = split_details_and_gaps(body, skip_js_includes=False)

    tokens: List[Tuple[str, object]] = []
    clusters: List[HostCluster] = []
    insert_after: List[int] = []

    cur: Optional[HostCluster] = None
    cur_anchor_tok_idx: int = -1
    cur_existing_tikas: set[str] = set()
    skip_replace = md_path.name in PRESERVE_MANUAL_FILES
    removed_blocks = 0

    def _flush() -> None:
        nonlocal cur, cur_anchor_tok_idx, cur_existing_tikas
        if cur is None:
            return
        cur.idx = cluster_offset + len(clusters)
        cur.compute_index()
        cur.existing_commentaries = {t: t for t in cur_existing_tikas}
        clusters.append(cur)
        insert_after.append(cur_anchor_tok_idx)
        cur = None
        cur_anchor_tok_idx = -1
        cur_existing_tikas = set()

    for block, seg_text in pieces:
        if block is None:
            tokens.append(("GAP", seg_text))
            continue

        title = block.title.strip()
        if cur is not None and title in TIKA_ALIAS_SET and replace_auto and not skip_replace:
            # Drop previously auto-interleaved 5-tIkAH block (plus preceding whitespace gap) to refresh cleanly
            removed_blocks += 1
            if tokens and tokens[-1][0] == "GAP" and not str(tokens[-1][1]).strip():
                tokens.pop()
            continue

        tok_idx = len(tokens)
        tokens.append(("DETAIL", block))

        if title.startswith("विश्वास-प्रस्तुतिः"):
            _flush()
            cur = HostCluster(idx=-1, vp_raw=block.raw, vp_body=block.body_raw.strip())
            cur_anchor_tok_idx = tok_idx
        elif cur is not None:
            if title.startswith("मूलम्"):
                b = block.body_raw.strip()
                if b:
                    cur.mula_body = f"{cur.mula_body}\n\n{b}".strip() if cur.mula_body else b
                cur_anchor_tok_idx = tok_idx
            elif title.startswith("४२तमाहोबिल"):
                cur_anchor_tok_idx = tok_idx
            elif title in TIKA_ALIAS_SET:
                norm_t = LEGACY_TIKA_TITLE_MAP.get(title, title)
                cur_existing_tikas.add(norm_t)
                cur_anchor_tok_idx = tok_idx

    _flush()
    return HostFileData(
        path=md_path,
        frontmatter=fm,
        tokens=tokens,
        clusters=clusters,
        cluster_insert_after=insert_after,
        removed_blocks=removed_blocks,
    )


def _quote_safe_sentences(text: str) -> List[str]:
    """Split Maṇipravāḷa commentary text into sentences without cutting quotes/parens."""
    lines = text.splitlines()
    out: List[str] = []
    buf: List[str] = []
    paren_d = 0
    quote_open = False

    def _flush() -> None:
        s = "\n".join(buf).strip()
        if s:
            out.append(s)
        buf.clear()

    # Walk character-wise inside lines for accurate punctuation breaks
    joined = "\n".join(ln.rstrip() for ln in lines)
    cur_chars: List[str] = []
    i = 0
    n = len(joined)
    while i < n:
        ch = joined[i]
        cur_chars.append(ch)
        if ch in "([{":
            paren_d += 1
        elif ch in ")]}" and paren_d > 0:
            paren_d -= 1
        elif ch in "“‘":
            quote_open = True
        elif ch in "”’":
            quote_open = False
        elif ch in "\"'":
            quote_open = not quote_open

        if paren_d == 0 and not quote_open and ch in "।॥.?!":
            # Consume trailing dandas/digits/quotes/closing parens belonging to sentence end
            while i + 1 < n and joined[i + 1] in "।॥.?!\"”’०१२३४५६७८९0123456789)":
                i += 1
                cur_chars.append(joined[i])
            nxt = joined[i + 1] if i + 1 < n else ""
            if nxt in ("", " ", "\n", "\t"):
                seg = "".join(cur_chars).strip()
                if seg:
                    out.append(seg)
                cur_chars.clear()
        elif ch == "\n" and i + 1 < n and joined[i + 1] == "\n" and paren_d == 0 and not quote_open:
            seg = "".join(cur_chars).strip()
            if seg:
                out.append(seg)
            cur_chars.clear()
        i += 1

    tail = "".join(cur_chars).strip()
    if tail:
        out.append(tail)
    return out


def _extract_tika_items(tika_md_path: Path, tika_key: str) -> List[CommentaryItem]:
    """Extract ordered CommentaryItems from one ``5-tIkAH`` adhikAra file."""
    if not tika_md_path.is_file():
        return []
    raw = tika_md_path.read_text(encoding="utf-8")
    _, body = strip_frontmatter(raw)
    pages = _PAGE_MARKER_RE.split(body)

    # First collect (comm_text_block, preceding_mula) per page
    raw_units: List[Tuple[str, str]] = []
    last_mula = ""
    for chunk in pages:
        chunk = chunk.strip()
        if not chunk:
            continue
        m_mula = regex.search(
            r"<details open><summary>मूलम्</summary>\s*\n(.*?)\n</details>",
            chunk,
            flags=regex.S,
        )
        if m_mula:
            mula_txt = m_mula.group(1).strip()
            # Clean "मूः" prefix from 5-tIkAH mUlam blocks
            mula_txt = regex.sub(r"^\s*मू[ः:\-\s]*", "", mula_txt).strip()
            last_mula = mula_txt
            after = chunk[m_mula.end() :].strip()
            before = chunk[: m_mula.start()].strip()
            if before:
                raw_units.append((before, last_mula))
            if after:
                raw_units.append((after, last_mula))
        else:
            raw_units.append((chunk, last_mula))

    if not raw_units:
        return []

    # Merge page-boundary sentences cleanly, then build CommentaryItems per sentence/pratīka unit
    items: List[CommentaryItem] = []
    for unit_txt, prec_mula in raw_units:
        # Strip page-initial commentary prefix marker if repeated every page? Keep first or keep clean
        sents = _quote_safe_sentences(unit_txt)
        for s in sents:
            s_clean = s.strip()
            if not s_clean:
                continue
            # If this sentence continues an incomplete word/phrase from previous unit (no leading marker and prev ended with hyphen/mid-sentence)
            if items and not _COMM_PREFIX_RE.match(s_clean) and not re.search(r"[।॥\.?!\"”’\)]$", items[-1].text.strip()):
                items[-1].text = f"{items[-1].text} {s_clean}"
                continue

            body_for_pratika = _COMM_PREFIX_RE.sub("", s_clean).strip()
            pratika_slp1 = norm_dev_to_slp1(body_for_pratika[:120])
            prec_slp1 = norm_dev_to_slp1(prec_mula)
            nums = [
                int(m.translate(str.maketrans("०१२३४५६७८९", "0123456789")))
                for m in _VERSE_NUM_RE.findall(s_clean)
            ]
            items.append(
                CommentaryItem(
                    author=TIKA_SUMMARY_TITLES[tika_key],
                    text=s_clean,
                    source=tika_md_path.name,
                    preceding_mula_slp1=prec_slp1,
                    preceding_mula_4g=make_4grams(prec_slp1),
                    preceding_mula_nums=nums,
                    pratika_slp1=pratika_slp1,
                    trailing_nums=nums,
                )
            )
    return items


def _align_tika_to_clusters(
    items: Sequence[CommentaryItem], clusters: Sequence[HostCluster]
) -> List[int]:
    """Global monotonic Viterbi DP using fast precomputed Maṇipravāḷa-aware scoring."""
    M = len(items)
    N = len(clusters)
    if M == 0 or N == 0:
        return []

    # Precompute item & cluster features once (avoids O(M*N) make_4grams rebuilds)
    item_4gs = [make_4grams(norm_dev_to_slp1(it.text[:350])) for it in items]
    item_p_heads = [(it.pratika_slp1[:12], make_4grams(it.pratika_slp1[:18])) for it in items]
    cl_ls_4gs = [
        [(ls, make_4grams(ls[:24])) for ls in cl.line_starts_slp1] for cl in clusters
    ]

    S = []
    for i in range(M):
        it = items[i]
        it_4g = item_4gs[i]
        p = it.pratika_slp1
        p_head, p_4g = item_p_heads[i]
        nums = it.trailing_nums or it.preceding_mula_nums
        target = min(it.trailing_nums) if it.trailing_nums else (max(it.preceding_mula_nums) if it.preceding_mula_nums else -1)

        row = []
        for j in range(N):
            cl = clusters[j]
            sc = 0.0
            if p and len(p) >= 4 and cl.mula_slp1:
                best_start = 0.0
                for ls, ls_4g in cl_ls_4gs[j]:
                    if p_head[:6] in ls[:18]:
                        best_start = 1.0
                        break
                    if p_4g and ls_4g:
                        cand_s = set_containment(p_4g, ls_4g)
                        if cand_s > best_start:
                            best_start = cand_s
                if best_start >= 0.65:
                    sc += 4.5 * best_start
                elif p_head[:7] in cl.mula_slp1:
                    sc += 2.2
                elif p_4g and cl.mula_4g:
                    c2 = set_containment(p_4g, cl.mula_4g)
                    if c2 >= 0.6:
                        sc += 2.0 * c2
            if nums and cl.verse_nums:
                if target in cl.verse_nums:
                    sc += 2.5
                elif set(nums) & set(cl.verse_nums):
                    sc += 1.6
                else:
                    dist = min(abs(target - vn) for vn in cl.verse_nums)
                    sc += 0.7 if dist == 1 else (0.2 if dist == 2 else -0.08 * min(dist, 25))
            if it.preceding_mula_4g and cl.mula_4g:
                sc += 1.2 * set_containment(cl.mula_4g, it.preceding_mula_4g)
            if it_4g and cl.mula_4g:
                sc += 6.0 * set_containment(cl.mula_4g, it_4g)
            row.append(sc)
        S.append(row)
    neg_inf = -1e18
    dp = [[neg_inf] * N for _ in range(M)]
    parent = [[-1] * N for _ in range(M)]
    for j in range(N):
        dp[0][j] = S[0][j] - 0.001 * j
    for i in range(1, M):
        best_lt_val = neg_inf
        best_lt_j = -1
        for j in range(N):
            best_val = dp[i - 1][j] - 0.02  # mild preference to stay on same cluster if same verse
            best_pj = j
            if best_lt_j != -1:
                cand = best_lt_val - 0.002 * (j - 1)
                if cand > best_val:
                    best_val = cand
                    best_pj = best_lt_j
            dp[i][j] = S[i][j] + best_val
            parent[i][j] = best_pj
            adj = dp[i - 1][j] + 0.002 * j
            if adj > best_lt_val:
                best_lt_val = adj
                best_lt_j = j
    cur_j = max(range(N), key=lambda j: dp[M - 1][j])
    assignment = [0] * M
    for i in range(M - 1, -1, -1):
        assignment[i] = cur_j
        cur_j = parent[i][cur_j]
    return assignment


def interleave_adhikara(adh_num: int, *, dry_run: bool = False, replace_auto: bool = False) -> Dict[str, int]:
    """Interleave all 5 commentaries for one adhikAra into ``sarva-prastutiH``."""
    _, adhikara_info = infer_structure_from_sarva_prastuti()
    vibhaga_folder, adh_stem, _ = adhikara_info[adh_num]
    host_paths = _collect_adhikara_host_files(vibhaga_folder, adh_stem)
    if not host_paths:
        print(f"[adh {adh_num:02d}] No host files in sarva-prastutiH")
        return {"files": 0, "blocks": 0}

    host_files: List[HostFileData] = []
    all_clusters: List[HostCluster] = []
    for hp in host_paths:
        hf = _parse_sarva_host_file(hp, len(all_clusters), replace_auto=replace_auto)
        host_files.append(hf)
        all_clusters.extend(hf.clusters)

    if not all_clusters:
        print(f"[adh {adh_num:02d}] 0 clusters found across {len(host_paths)} files")
        return {"files": 0, "blocks": 0}

    # Map global cluster_idx -> {tika_title: joined_text}
    per_cluster_blocks: Dict[int, List[Tuple[str, str]]] = {c.idx: [] for c in all_clusters}
    total_items = 0

    for tika_key, tika_folder, _ in TIKAS:
        tika_title = TIKA_SUMMARY_TITLES[tika_key]
        tika_md = TIKA_BASE_DIR / tika_folder / vibhaga_folder / f"{adh_stem}.md"
        items = _extract_tika_items(tika_md, tika_key)
        if not items:
            continue
        total_items += len(items)
        assign = _align_tika_to_clusters(items, all_clusters)

        by_cl: Dict[int, List[str]] = {}
        for item, cj in zip(items, assign):
            by_cl.setdefault(cj, []).append(item.text)
        for cj, texts in sorted(by_cl.items()):
            if tika_title in all_clusters[cj].existing_commentaries:
                continue  # idempotent: skip if already manually curated
            joined = "  \n".join(t.strip() for t in texts if t.strip())
            if joined:
                per_cluster_blocks[cj].append((tika_title, joined))

    files_changed = 0
    blocks_added = 0
    for hf in host_files:
        # Map token index -> list of rendered <details> blocks to insert after that token
        inserts: Dict[int, List[str]] = {}
        for cl, tok_idx in zip(hf.clusters, hf.cluster_insert_after):
            pairs = per_cluster_blocks.get(cl.idx, [])
            if not pairs or tok_idx < 0:
                continue
            rendered = []
            for title, body_txt in pairs:
                rendered.append(f"<details><summary>{title}</summary>\n\n{body_txt}\n</details>")
                blocks_added += 1
            inserts.setdefault(tok_idx, []).extend(rendered)

        if not inserts:
            continue

        out_parts: List[str] = []
        for ti, (kind, payload) in enumerate(hf.tokens):
            if kind == "GAP":
                out_parts.append(str(payload))
            elif kind == "DETAIL":
                out_parts.append(payload.raw)  # type: ignore[attr-defined]
            if ti in inserts:
                out_parts.append("\n\n" + "\n\n".join(inserts[ti]))

        orig_md = hf.path.read_text(encoding="utf-8")
        new_md = hf.frontmatter + "".join(out_parts)
        orig_o, orig_c = count_details_tags(orig_md)
        new_o, new_c = count_details_tags(new_md)
        added_here = sum(len(v) for v in inserts.values())
        expected_delta = added_here - hf.removed_blocks
        assert (new_o - orig_o) == expected_delta and (new_c - orig_c) == expected_delta, (
            f"<details> tag delta mismatch in {hf.path}: ({orig_o},{orig_c}) -> ({new_o},{new_c}), expected {expected_delta:+d}"
        )
        if new_md != orig_md:
            files_changed += 1
            if not dry_run:
                hf.path.write_text(new_md, encoding="utf-8")

    print(
        f"[adh {adh_num:02d}] {adh_stem}: {len(all_clusters)} clusters, "
        f"{total_items} commentary items -> {blocks_added} blocks across {files_changed}/{len(host_files)} files",
        flush=True,
    )
    return {"files": files_changed, "blocks": blocks_added}


def main() -> int:
    ap = argparse.ArgumentParser(description="Interleave 5-tIkAH commentaries into sarva-prastutiH.")
    ap.add_argument("--adhikaras", default=None, help="Comma-separated adhikara numbers, e.g. 30,31,32")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--replace", action="store_true", help="Replace previously auto-interleaved 5-tIkAH blocks")
    args = ap.parse_args()

    _, adhikara_info = infer_structure_from_sarva_prastuti()
    adhs = (
        [int(x.strip()) for x in args.adhikaras.split(",") if x.strip()]
        if args.adhikaras
        else sorted(adhikara_info.keys())
    )
    tot_f = 0
    tot_b = 0
    for a in adhs:
        res = interleave_adhikara(a, dry_run=args.dry_run, replace_auto=args.replace)
        tot_f += res["files"]
        tot_b += res["blocks"]
    print(f"Total: {tot_b} blocks across {tot_f} files (dry_run={args.dry_run})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
