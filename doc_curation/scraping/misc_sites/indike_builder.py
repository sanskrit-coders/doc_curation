"""Reusable Pramāṇa (indike.org) → vishvAsa Markdown builder and auditor.

Provides shared, battle-tested primitives for constructing structured
``sarva-prastutiH/`` trees from Pramāṇa JSON payloads:
  - Sanskrit Devanagari transliteration with avagraha-quote & GRETIL danda cleanup
  - Single-process and bounded-worker contextual hyphenation (``hyphene``)
  - Hybrid exact-loc + unbounded-first-anchor monotonic commentary alignment
  - Canonical ``विश्वास-प्रस्तुतिः`` / EN / ``सर्वाष् टीकाः`` Markdown rendering
  - Attribution ``_index.md`` writer compatible with ``indike_library`` catalog sync
  - Tree-wide structural & text quality auditor (``audit_markdown_tree``)
"""
from __future__ import annotations

import os
import re
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Sequence

from doc_curation.scraping.misc_sites import indike

DEVA_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")

ORD_MASC = {
    1: "प्रथमः", 2: "द्वितीयः", 3: "तृतीयः", 4: "चतुर्थः", 5: "पञ्चमः",
    6: "षष्ठः", 7: "सप्तमः", 8: "अष्टमः", 9: "नवमः", 10: "दशमः",
    11: "एकादशः", 12: "द्वादशः", 13: "त्रयोदशः", 14: "चतुर्दशः", 15: "पञ्चदशः",
}
ORD_FEM = {
    1: "प्रथमा", 2: "द्वितीया", 3: "तृतीया", 4: "चतुर्थी",
    5: "पञ्चमी", 6: "षष्ठी", 7: "सप्तमी", 8: "अष्टमी",
}
ORD_NEUT = {
    1: "प्रथमम्", 2: "द्वितीयम्", 3: "तृतीयम्", 4: "चतुर्थम्",
    5: "पञ्चमम्", 6: "षष्ठम्", 7: "सप्तमम्", 8: "अष्टमम्",
    9: "नवमम्", 10: "दशमम्", 11: "एकादशम्", 12: "द्वादशम्",
    13: "त्रयोदशम्", 14: "चतुर्दशम्", 15: "पञ्चदशम्",
}


def to_deva_num(n: int | str) -> str:
    return str(n).translate(DEVA_DIGITS)


def strip_sup(text: str) -> str:
    return re.sub(r"[¹²³⁴⁵⁶⁷⁸⁹⁰]+", "", text or "")


def sa_deva(text: str) -> str:
    """Convert Pramāṇa IAST/Devanagari Sanskrit into clean Devanagari."""
    s = strip_sup(text)
    d = indike.transliterate_indike_sa_to_devanagari(s)
    # Fix mixed ASCII-apostrophe opening quote closed by curly right single quote
    d = re.sub(r"(?:(?<=^)|(?<=[\s(\[—–,-]))ऽ(?=[^\n’]{1,300}’)", "‘", d, flags=re.M)
    d = re.sub(r"(?:(?<=^)|(?<=[\s(\[—–,-]))ऽ(?=[अआइईउऊऋएऐओऔ])", "‘", d, flags=re.M)
    # Fix GRETIL elided-a apostrophe before hyphen (e.g. यो ’-पूर्व -> यो ऽ-पूर्व)
    d = re.sub(r"’-", "ऽ-", d)
    # Convert GRETIL ASCII dandas immediately following Devanagari / closing quote
    d = re.sub(r" \.\. ([०-९]+) \.\.", r" ॥ \1 ॥", d)
    d = re.sub(r"(?<=[\u0900-\u097F’])\s*\.\.(?=\s|$|’)", " ॥", d, flags=re.M)
    d = re.sub(r"(?<=[\u0900-\u097F’])\s+\.(?=\s|$|’)", " ।", d, flags=re.M)
    d = re.sub(r"(?<=[\u0900-\u097F])\.(?=\s|$)", "।", d, flags=re.M)
    return d


def fmt_verse_deva(text: str) -> str:
    """Convert Sanskrit text to Devanagari, preserving line breaks with two-space MD breaks."""
    d = sa_deva(text)
    lines = [ln.strip() for ln in d.splitlines() if ln.strip()]
    return "  \n".join(lines) if len(lines) > 1 else d.strip()


def clean_en(text: str) -> str:
    """Clean Pramāṇa English translation/notes text for Markdown."""
    s = strip_sup((text or "").strip())
    s = s.replace(r"\[", "[").replace(r"\]", "]").replace(r"\*", "*")
    s = re.sub(r"footnote\{([^}]+)\}", r" (\1)", s)
    s = re.sub(r"footnote\{", " (", s)
    s = re.sub(r"[ \t]{2,}", " ", s)
    return s


def norm_sa(text: str) -> str:
    """Normalize IAST Sanskrit to a consonant/vowel skeleton for fuzzy matching."""
    s = re.sub(r"[ṃṅñṇnm]", "n", (text or "").lower())
    return re.sub(r"[^a-zāīūṛṝḷḹēōḥśṣṭḍ]", "", s)


def base_loc(loc: str) -> str:
    """Strip trailing paragraph/note/split suffixes (.pN, .nN, -N, _N) from a loc."""
    s = re.sub(r"\.[pn]\d+.*$", "", str(loc))
    s = re.sub(r"[-_]\d+$", "", s)
    return s


def hyph_sa(deva: str) -> str:
    """Contextually hyphenate Devanagari Sanskrit for ``विश्वास-प्रस्तुतिः``."""
    if not deva or not deva.strip():
        return deva
    os.environ.setdefault("OMP_NUM_THREADS", "1")
    os.environ.setdefault("ORT_NUM_THREADS", "1")
    from doc_curation.sanskrit import hyphenator

    out_paras = []
    for para in re.split(r"\n\s*\n", deva.strip()):
        out_lines = []
        for ln in para.splitlines():
            trailing_br = ln.endswith("  ")
            s = ln.strip()
            if not s:
                continue
            try:
                h = hyphenator.hyphene(s, clause_newlines=False).strip() or s
            except Exception:
                h = s
            out_lines.append(h + ("  " if trailing_br else ""))
        if out_lines:
            out_paras.append("\n".join(out_lines))
    return "\n\n".join(out_paras)


def _hyph_worker(batch: list[str]) -> list[str]:
    os.environ["OMP_NUM_THREADS"] = "1"
    os.environ["ORT_NUM_THREADS"] = "1"
    return [hyph_sa(s) for s in batch]


def parallel_hyph(deva_list: Sequence[str], workers: int = 3) -> list[str]:
    """Hyphenate a large sequence of Devanagari strings across bounded worker processes."""
    items = list(deva_list)
    if not items:
        return []
    if workers <= 1 or len(items) < 80:
        return [hyph_sa(s) for s in items]
    chunk_sz = max(1, (len(items) + workers * 8 - 1) // (workers * 8))
    batches = [items[i:i + chunk_sz] for i in range(0, len(items), chunk_sz)]
    results: list[str] = []
    with ProcessPoolExecutor(max_workers=workers) as ex:
        for res in ex.map(_hyph_worker, batches):
            results.extend(res)
    return results


def is_reliable_exact(r_keys: Sequence[str], c_locs: Sequence[str], *, is_en: bool = False) -> bool:
    """Return True if commentary locs match root keys directly without flat-integer collision."""
    if not r_keys or not c_locs:
        return False
    # Guard against flat 1..N sequential paragraph numbering colliding with 1..M mantras
    if all(re.match(r"^\d+$", l) for l in c_locs[:20]):
        nums = [int(l) for l in c_locs if l.isdigit()]
        if nums and max(nums) > len(r_keys) + 5:
            return False
    c_bases = {base_loc(l) for l in c_locs if not l.endswith(".p0")}
    hits = len(set(r_keys) & c_bases)
    thresh = 0.45 if is_en else 0.40
    return hits >= max(3, int(len(r_keys) * thresh))


def align_exact_en(payload: dict[str, Any], r_key_set: set[str]) -> tuple[dict[str, str], int]:
    """Align exact-loc English passages and inline their ``.nN`` notes."""
    main_by_k: dict[str, list[str]] = defaultdict(list)
    notes_by_k: dict[str, list[tuple[str, str]]] = defaultdict(list)
    for p in payload.get("passages", []):
        loc = str(p.get("loc") or "")
        txt = clean_en(p.get("text") or "")
        if not txt:
            continue
        b = base_loc(loc)
        if b not in r_key_set:
            continue
        if ".n" in loc:
            n_num = loc.rsplit(".n", 1)[1]
            notes_by_k[b].append((n_num, txt))
        else:
            main_by_k[b].append(txt)
    out: dict[str, str] = {}
    for k, main_paras in main_by_k.items():
        body = "\n\n".join(main_paras)
        if notes_by_k[k]:
            notes_md = "\n".join(f"- *Note {n}*: {nt}" for n, nt in notes_by_k[k])
            body += f"\n\n**Notes:**\n{notes_md}"
        out[k] = body
    return out, len(out)


def align_sa_comm(
    payload: dict[str, Any],
    r_units: Sequence[tuple[str, str]],
    *,
    min_ratio: float = 0.45,
    min_window: int = 120,
    max_window: int = 280,
) -> tuple[dict[str, str], list[str], int, str]:
    """Align a Sanskrit commentary via exact-loc or unbounded-first-anchor monotonic quote match."""
    c_paras = [
        (str(p["loc"]), (p.get("text") or "").strip())
        for p in payload.get("passages", [])
        if (p.get("text") or "").strip()
    ]
    if not c_paras or not r_units:
        return {}, [], 0, "empty"
    r_keys = [loc for loc, _ in r_units]
    r_key_set = set(r_keys)
    c_locs = [l for l, _ in c_paras]

    # Mode 1: Exact loc match
    if is_reliable_exact(r_keys, c_locs, is_en=False):
        by_k: dict[str, list[str]] = defaultdict(list)
        intro: list[str] = []
        seen_any = False
        for loc, txt in c_paras:
            b = base_loc(loc)
            if b in r_key_set:
                by_k[b].append(txt)
                seen_any = True
            elif not seen_any and (".p" in loc or loc.startswith(("p", "0"))):
                intro.append(txt)
        out = {k: "\n\n".join(sa_deva(t) for t in v) for k, v in by_k.items()}
        return out, [sa_deva(t) for t in intro], len(out), "exact"

    # Mode 2: Unbounded-first-anchor monotonic quote/pratīka match
    c_norm = [norm_sa(t) for _, t in c_paras]
    anchors: list[tuple[str, int]] = []
    last_i = 0
    window = max(min_window, min(max_window, (len(c_paras) // max(1, len(r_units))) * 6 + 60))
    for loc, txt in r_units:
        ns = norm_sa(txt)
        if len(ns) < 10:
            continue
        keys = [ns[k:k + 12] for k in range(0, min(len(ns) - 12, 90), 8) if len(ns[k:k + 12]) == 12]
        if not keys:
            keys = [ns[:min(10, len(ns))]]
        lim = len(c_paras) if not anchors else min(len(c_paras), last_i + window)
        found = -1
        for i in range(last_i, lim):
            if any(k in c_norm[i] for k in keys[:5]):
                found = i
                break
        if found >= 0:
            anchors.append((loc, found))
            last_i = found

    min_req = max(4, int(len(r_units) * min_ratio))
    if len(anchors) < min_req:
        return {}, [], len(anchors), "low"

    intro_raw = [t for _, t in c_paras[:anchors[0][1]]] if 0 < anchors[0][1] < 40 else []
    by_k_out: dict[str, str] = {}
    for a_i, (loc, s_st) in enumerate(anchors):
        if a_i > 0 and anchors[a_i - 1][1] == s_st:
            continue
        s_en = len(c_paras)
        for _, nxt_s in anchors[a_i + 1:]:
            if nxt_s > s_st:
                s_en = nxt_s
                break
        if a_i == len(anchors) - 1 and s_en - s_st > window * 2:
            s_en = s_st + window
        chunk = [c_paras[i][1] for i in range(s_st, s_en)]
        if chunk:
            by_k_out[loc] = "\n\n".join(sa_deva(t) for t in chunk)
    return by_k_out, [sa_deva(t) for t in intro_raw], len(by_k_out), "mono"


def fmt_attribution(payload: dict[str, Any], node: str, label: str) -> str:
    """Format a Pramāṇa attribution details block discoverable by ``indike_library``."""
    attr = indike.extract_source_attribution(payload)
    bits = []
    if attr.get("edition"):
        bits.append(attr["edition"])
    url = f"https://indike.org/pramana/{node}"
    src_line = f"[Pramāṇa (`{node}`)]({url})"
    if attr.get("source"):
        src_line += f", {attr['source']}"
    if attr.get("license"):
        src_line += f", {attr['license']}"
    bits.append(f"({src_line})")
    body = " ".join(bits) + "."
    return f"<details><summary>{label} - विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n{body}\n</details>"


def write_root_index(
    target_dir: Path,
    attributions: Sequence[tuple[str, str, dict[str, Any]]],
    *,
    title: str = "+सर्व-प्रस्तुतिः",
) -> Path:
    """Write ``_index.md`` with Pramāṇa source attributions for all ingested nodes."""
    target_dir.mkdir(parents=True, exist_ok=True)
    parts = [f'+++\ntitle = "{title}"\nunicode_script = "devanagari"\n+++\n']
    for node, label, payload in attributions:
        parts.append(fmt_attribution(payload, node, label))
    idx = target_dir / "_index.md"
    idx.write_text("\n\n".join(parts) + "\n", encoding="utf-8")
    return idx


def render_unit(
    vid: str,
    mula_deva: str,
    *,
    vp_deva: str | None = None,
    en_blocks: Sequence[tuple[str, str]] | None = None,
    sa_comms: Sequence[tuple[str, str]] | None = None,
    heading: str | None = None,
    do_hyph: bool = True,
) -> str:
    """Render one canonical sense-unit block (विश्वास-प्रस्तुतिः + EN + मूलम्/सर्वाष् टीकाः)."""
    if vp_deva is None:
        vp_deva = hyph_sa(mula_deva) if do_hyph else mula_deva
    out: list[str] = []
    if heading:
        out.append(f"## {heading}")
    summary_vp = f"विश्वास-प्रस्तुतिः - {vid}" if vid else "विश्वास-प्रस्तुतिः"
    out.append(f"<details open><summary>{summary_vp}</summary>\n\n{vp_deva}\n</details>")
    for label, body in (en_blocks or []):
        if body and body.strip():
            out.append(f"<details><summary>{label}</summary>\n\n{body.strip()}\n</details>")
    valid_comms = [(lbl, txt.strip()) for lbl, txt in (sa_comms or []) if txt and txt.strip()]
    if valid_comms:
        inner = [f"<details><summary>मूलम्</summary>\n\n{mula_deva}\n</details>"]
        for lbl, txt in valid_comms:
            inner.append(f"<details><summary>{lbl}</summary>\n\n{txt}\n</details>")
        out.append("<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(inner) + "\n</details>")
    else:
        out.append(f"<details><summary>मूलम्</summary>\n\n{mula_deva}\n</details>")
    return "\n\n".join(out)


@dataclass
class AuditReport:
    files: int = 0
    blocks: int = 0
    unbal: int = 0
    indent: int = 0
    empty: int = 0
    sup: int = 0
    bad: int = 0
    qrem: int = 0

    @property
    def ok(self) -> bool:
        return (self.unbal + self.indent + self.empty + self.sup + self.bad + self.qrem) == 0

    def summary_line(self, name: str) -> str:
        return (
            f"{name:32s} files={self.files:3d} blocks={self.blocks:5d} "
            f"unbal={self.unbal} indent={self.indent} empty={self.empty} "
            f"sup={self.sup} bad={self.bad} qrem={self.qrem}"
        )


def insert_after_frontmatter(text: str, block: str) -> str:
    """Insert ``block`` immediately after the closing TOML (+++) or YAML (---) frontmatter fence."""
    m = re.match(r"^(\+\+\+\n.*?\n\+\+\+|---\n.*?\n---)[ \t]*\n?", text, flags=re.S)
    if m:
        return m.group(1) + "\n\n" + block.strip() + "\n\n" + text[m.end():].lstrip("\n")
    return block.strip() + "\n\n" + text


def audit_markdown_tree(target_dir: Path, *, allow_math_sup: bool = False) -> AuditReport:
    """Audit all Markdown files under ``target_dir`` for details balance and text hygiene."""
    rep = AuditReport()
    for f in sorted(target_dir.rglob("*.md")):
        rep.files += 1
        t = f.read_text(encoding="utf-8")
        opens = len(re.findall(r"<details\b", t))
        closes = len(re.findall(r"</details>", t))
        rep.blocks += opens
        if opens != closes:
            rep.unbal += 1
        if re.search(r"^[ \t]+</?details", t, re.M):
            rep.indent += 1
        if re.search(r"<details[^>]*><summary>[^<]*</summary>\s*</details>", t):
            rep.empty += 1
        if not allow_math_sup and re.search(r"[¹²³⁴⁵⁶⁷⁸⁹⁰]", t):
            rep.sup += 1
        if re.search(r"ऽ[अआइईउऊऋएऐओऔ]|[अ-ह्ा-ौ]ऽ(?:[\s.,।॥)\]]|$)", t):
            rep.qrem += 1
        # Flag broken TOML frontmatter containing <details> or known bad scrape leftovers
        fm = re.match(r"^\+\+\+\n(.*?)\n\+\+\+", t, flags=re.S)
        if (fm and "<details" in fm.group(1)) or re.search(r"<script|javascript:|footnote\{|Upload an image", t):
            rep.bad += 1
    return rep
