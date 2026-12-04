"""Reusable Pramāṇa (indike.org) → vishvAsa Markdown builder and auditor.

Provides shared, battle-tested primitives for constructing structured
``sarva-prastutiH/`` trees from Pramāṇa JSON payloads:
  - Sanskrit Devanagari transliteration with avagraha-quote & GRETIL danda cleanup
  - Single-process and bounded-worker contextual hyphenation (``hyphene``)
  - Hybrid exact-loc, monotonic quote, and 4-gram + pratīka content commentary alignment
  - Payload duplicate-copy & exact-loc shift diagnostics
  - Canonical ``विश्वास-प्रस्तुतिः`` / EN / ``सर्वाष् टीकाः`` Markdown rendering
  - Attribution ``_index.md`` writer compatible with ``indike_library`` catalog sync
  - Tree-wide structural & text quality auditor (``audit_markdown_tree``)
"""
from __future__ import annotations

import json
import os
import re
try:
    import tomllib
except ImportError:  # pragma: no cover - Python <3.11 fallback
    tomllib = None
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field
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
    # Fix mixed ASCII-apostrophe opening/closing quotes paired with curly single quotes
    d = re.sub(r"(?:(?<=^)|(?<=[\s(\[—–,-]))ऽ(?=[^\n’]{1,300}’)", "‘", d, flags=re.M)
    d = re.sub(r"(?<=‘)([^’\n]{1,300})ऽ", r"\1’", d)
    d = re.sub(r"(?:(?<=^)|(?<=[\s(\[—–,-]))ऽ(?=[अआइईउऊऋएऐओऔ])", "‘", d, flags=re.M)
    # Fix stray avagraha after halanta before vowel (e.g. Pāli n'atthi / c'etaṃ) or at word end
    d = re.sub(r"्ऽ([अआइईउऊऋएऐओऔ])", r"् \1", d)
    d = re.sub(r"([अ-ह्ा-ौ])ऽ(?=[\s.,।॥)\]]|$)", r"\1’", d)
    d = re.sub(r"ऽ([अआइईउऊऋएऐओऔ])", r"’ \1", d)
    # Fix GRETIL elided-a apostrophe before hyphen (e.g. यो ’-पूर्व -> यो ऽ-पूर्व)
    d = re.sub(r"’-", "ऽ-", d)
    # Convert GRETIL ASCII dandas immediately following Devanagari / closing quote
    d = re.sub(r" \.\. ([०-९]+) \.\.", r" ॥ \1 ॥", d)
    d = re.sub(r"(?<=[\u0900-\u097F’])\s*\.\.(?=\s|$|’)", " ॥", d, flags=re.M)
    d = re.sub(r"(?<=[\u0900-\u097F’])\s+\.(?=\s|$|’)", " ।", d, flags=re.M)
    d = re.sub(r"(?<=[\u0900-\u097F])\.(?=\s|$)", "।", d, flags=re.M)
    # Convert GRETIL single-slash dandas immediately following Devanagari
    d = re.sub(r"(?<=[\u0900-\u097F])/([ \t]*)$", r" ।\1", d, flags=re.M)
    d = re.sub(r"(?<=[\u0900-\u097F])/\s+(?=[\u0900-\u097F])", " । ", d)
    return d


def clean_sa_deva(text: str) -> str:
    """Clean OCR/GRETIL markup (``/ /``, daggers, ``^N`` markers) and convert to Devanagari."""
    s = (text or "").strip()
    s = s.replace("/ /", " // ").replace("†", "").replace("‡", "").replace("§", "")
    s = re.sub(r"\^\d+", "", s)
    return sa_deva(s)


def prakrit_deva(text: str) -> str:
    """Convert Prākṛt IAST (preserving ``ï``/``ü`` hiatus vowels as इ/उ) to Devanagari."""
    s = (text or "").strip()
    s = s.replace("ï", " \ue001 ").replace("ü", " \ue002 ").replace("ë", "e").replace("ö", "o")
    d = fmt_verse_deva(s)
    d = re.sub(r"\s*\ue001\s*", "इ", d)
    d = re.sub(r"\s*\ue002\s*", "उ", d)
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


_ASCII_FOLD = str.maketrans({
    "ā": "a", "ī": "i", "ū": "u", "ṛ": "r", "ṝ": "r", "ḷ": "l", "ḹ": "l",
    "ē": "e", "ō": "o", "ṭ": "t", "ḍ": "d", "ś": "s", "ṣ": "s",
    "ṃ": "n", "ṅ": "n", "ñ": "n", "ṇ": "n", "m": "n", "ḥ": "h",
})


def norm_sa_ascii(text: str) -> str:
    """Normalize IAST or Devanagari Sanskrit to lowercase ASCII ``[a-z]`` for n-gram matching.

    Strips inline ``+++(...)+++`` glosses and Vedic accent marks, transliterates
    Devanagari to IAST when present, folds vowel length / retroflex / sibilant /
    nasal distinctions, and removes punctuation and whitespace.
    """
    s = re.sub(r"\+\+\+.*?\+\+\+", "", text or "", flags=re.S)
    if re.search(r"[\u0900-\u097F]", s):
        from indic_transliteration import sanscript
        s = re.sub(r"[\u0951-\u0954\u1cd0-\u1cff]", "", s)
        s = sanscript.transliterate(s, sanscript.DEVANAGARI, sanscript.IAST)
    s = s.lower().translate(_ASCII_FOLD)
    return re.sub(r"[^a-z]", "", s)


def char_ngrams(text: str, n: int = 4) -> set[str]:
    """Return the set of overlapping ``n``-character shingles of ``text``."""
    if len(text) < n:
        return set()
    return {text[i:i + n] for i in range(len(text) - n + 1)}


def is_duplicate_payload(
    payload_a: dict[str, Any],
    payload_b: dict[str, Any],
    *,
    sample_n: int = 5,
) -> bool:
    """Return True if two Pramāṇa payloads contain identical opening passages (duplicate-copy bug)."""
    def _sample(p: dict[str, Any]) -> list[str]:
        out: list[str] = []
        for item in p.get("passages", []):
            nt = norm_sa_ascii(item.get("text") or "")
            if nt:
                out.append(nt[:120])
                if len(out) >= sample_n:
                    break
        return out

    sa, sb = _sample(payload_a), _sample(payload_b)
    if not sa or not sb:
        return False
    k = min(len(sa), len(sb))
    return sa[:k] == sb[:k]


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


@dataclass
class ContentAlignResult:
    """Result of 4-gram + pratīka + monotonic content-based commentary alignment."""
    aligned: dict[str, list[str]] = field(default_factory=dict)
    unmatched: list[tuple[str, str]] = field(default_factory=list)
    matches: list[tuple[str, str, float]] = field(default_factory=list)

    @property
    def matched_entries(self) -> int:
        return len(self.matches)

    @property
    def total_entries(self) -> int:
        return len(self.matches) + len(self.unmatched)

    @property
    def matched_roots(self) -> int:
        return len(self.aligned)


def _score_root_comm(
    rnt: str,
    rg: set[str],
    nct: str,
    cg: set[str],
    head: str,
    *,
    pratika_long_len: int = 8,
    pratika_long_bonus: float = 0.35,
    pratika_short_len: int = 6,
    pratika_short_bonus: float = 0.20,
) -> float:
    if not rg or not cg:
        return 0.0
    if len(rnt) < 12:
        if rnt not in nct:
            return 0.0
        sc = 0.50
    else:
        sc = len(rg & cg) / len(rg)
    if len(rnt) >= pratika_long_len and rnt[:pratika_long_len] in head:
        sc += pratika_long_bonus
    elif len(rnt) >= pratika_short_len and rnt[:pratika_short_len] in head:
        sc += pratika_short_bonus
    return sc


def align_comm_entries_by_content(
    r_units: Sequence[tuple[str, str]],
    c_entries: Sequence[tuple[str, str]],
    *,
    ngram_n: int = 4,
    min_score: float = 0.30,
    head_chars: int = 180,
    monotonic_window: int = 12,
    monotonic_bonus: float = 0.03,
    pratika_long_len: int = 8,
    pratika_long_bonus: float = 0.35,
    pratika_short_len: int = 6,
    pratika_short_bonus: float = 0.20,
    search_window: int | None = None,
    convert_deva: bool = False,
) -> ContentAlignResult:
    """Align ordered commentary entries to root verses via 4-gram + pratīka + monotonic scoring.

    Handles shifted edition verse numbers, omitted/extra verses, and mixed IAST/Devanagari
    inputs (e.g. Pramāṇa IAST commentaries against GRETIL roots or local Devanagari files).
    """
    res = ContentAlignResult()
    if not r_units or not c_entries:
        res.unmatched = list(c_entries)
        return res

    r_index = []
    for rloc, rt in r_units:
        rnt = norm_sa_ascii(rt)
        r_index.append((rloc, rnt, char_ngrams(rnt, ngram_n)))

    aligned_map: dict[str, list[str]] = defaultdict(list)
    prev_i = -1
    n_roots = len(r_index)

    for ckey, ctext in c_entries:
        nct = norm_sa_ascii(ctext)
        cg = char_ngrams(nct, ngram_n)
        if not cg:
            res.unmatched.append((ckey, ctext))
            continue
        head = nct[:head_chars]

        if search_window is not None and prev_i >= 0:
            lo = max(0, prev_i - 2)
            hi = min(n_roots, prev_i + search_window + 1)
            indices = range(lo, hi)
        else:
            indices = range(n_roots)

        best_sc = 0.0
        best_i = -1
        for i in indices:
            _, rnt, rg = r_index[i]
            if not rg:
                continue
            sc = _score_root_comm(
                rnt, rg, nct, cg, head,
                pratika_long_len=pratika_long_len,
                pratika_long_bonus=pratika_long_bonus,
                pratika_short_len=pratika_short_len,
                pratika_short_bonus=pratika_short_bonus,
            )
            if prev_i < i <= prev_i + monotonic_window:
                sc += monotonic_bonus
            if sc > best_sc:
                best_sc = sc
                best_i = i

        if best_sc >= min_score and best_i >= 0:
            target_loc = r_index[best_i][0]
            aligned_map[target_loc].append(sa_deva(ctext) if convert_deva else ctext)
            prev_i = best_i
            res.matches.append((ckey, target_loc, round(best_sc, 4)))
        else:
            res.unmatched.append((ckey, ctext))

    res.aligned = dict(aligned_map)
    return res


def group_comm_passages(
    passages: Sequence[dict[str, Any]],
    *,
    section_depth: int = 1,
) -> tuple[dict[str, list[tuple[str, str]]], dict[str, list[str]]]:
    """Group Pramāṇa commentary passages into ordered per-verse entries and intros by section.

    For ``section_depth=1`` (default, e.g. ``1.2_1``, ``1.2.p1`` -> section ``"1"``, entry ``"1.2"``):
    merges passages sharing the same ``(section, base_verse)`` key in document order.
    For ``section_depth=0`` (flat single-section work, e.g. ``1_1``, ``1.p1`` -> section ``""``, entry ``"1"``):
    groups all passages under section ``""``.
    """
    grouped_order: dict[str, list[str]] = defaultdict(list)
    grouped_texts: dict[tuple[str, str], list[str]] = defaultdict(list)
    intros: dict[str, list[str]] = defaultdict(list)

    for p in passages:
        txt = (p.get("text") or "").strip()
        loc = str(p.get("loc") or "").strip()
        if not txt or not loc:
            continue
        if section_depth == 0:
            sec = ""
            rest = loc
        else:
            parts = loc.split(".")
            if len(parts) <= section_depth:
                sec = parts[0] if parts[0].isdigit() else ""
                intros[sec].append(txt)
                continue
            sec = ".".join(parts[:section_depth])
            rest = ".".join(parts[section_depth:])

        b_rest = base_loc(rest)
        head_tok = b_rest.split(".")[0]
        if not head_tok or not head_tok.isdigit() or int(head_tok) == 0:
            intros[sec].append(txt)
            continue
        entry_key = f"{sec}.{head_tok}" if sec else head_tok
        k = (sec, entry_key)
        if k not in grouped_texts:
            grouped_order[sec].append(entry_key)
        grouped_texts[k].append(txt)

    entries_by_sec: dict[str, list[tuple[str, str]]] = {}
    for sec, keys in grouped_order.items():
        entries_by_sec[sec] = [(ek, "\n\n".join(grouped_texts[(sec, ek)])) for ek in keys]
    return entries_by_sec, dict(intros)


def align_comm_payload_by_content(
    payload: dict[str, Any],
    r_units_by_section: dict[str, Sequence[tuple[str, str]]],
    *,
    section_depth: int = 1,
    convert_deva: bool = True,
    **align_kwargs: Any,
) -> tuple[dict[str, str], dict[str, list[str]], dict[str, ContentAlignResult]]:
    """Group and content-align a Pramāṇa commentary payload section-by-section.

    Returns ``(aligned_deva_by_root_loc, intros_by_section, per_section_results)``.
    """
    entries_by_sec, intros_raw = group_comm_passages(
        payload.get("passages", []), section_depth=section_depth,
    )
    aligned_out: dict[str, str] = {}
    intros_out: dict[str, list[str]] = {}
    results_by_sec: dict[str, ContentAlignResult] = {}

    for sec, r_units in r_units_by_section.items():
        sec_entries = entries_by_sec.get(sec, [])
        res = align_comm_entries_by_content(
            r_units, sec_entries, convert_deva=False, **align_kwargs,
        )
        results_by_sec[sec] = res
        for rloc, chunks in res.aligned.items():
            joined = "\n\n".join(chunks)
            aligned_out[rloc] = sa_deva(joined) if convert_deva else joined
        sec_intro = list(intros_raw.get(sec, [])) + [txt for _, txt in res.unmatched]
        if sec_intro:
            intros_out[sec] = [sa_deva(t) if convert_deva else t for t in sec_intro]

    for sec, raw_list in intros_raw.items():
        if sec not in r_units_by_section and raw_list:
            intros_out[sec] = [sa_deva(t) if convert_deva else t for t in raw_list]

    return aligned_out, intros_out, results_by_sec


def verify_exact_loc_content(
    r_units: Sequence[tuple[str, str]],
    c_by_loc: dict[str, str],
    *,
    sample_size: int = 30,
    ngram_n: int = 4,
    neighbor_radius: int = 3,
    min_score: float = 0.25,
    min_confirm_rate: float = 0.50,
) -> tuple[bool, float]:
    """Verify whether exact-loc commentary attachments actually match root verses by content.

    Detects shifted edition numbering where loc strings overlap (e.g. ``1.1..1.100``)
    but commentary ``1.k`` actually explains root ``1.(k±1)``.
    """
    shared_idxs = [i for i, (loc, _) in enumerate(r_units) if loc in c_by_loc]
    if not shared_idxs:
        return False, 0.0
    step = max(1, len(shared_idxs) // max(1, sample_size))
    sampled = shared_idxs[::step][:sample_size]

    r_norm = []
    for _, rt in r_units:
        rnt = norm_sa_ascii(rt)
        r_norm.append((rnt, char_ngrams(rnt, ngram_n)))

    confirmed = 0
    checked = 0
    for idx in sampled:
        loc, _ = r_units[idx]
        nct = norm_sa_ascii(c_by_loc[loc])
        cg = char_ngrams(nct, ngram_n)
        if not cg or not r_norm[idx][1]:
            continue
        checked += 1
        head = nct[:180]
        own_sc = _score_root_comm(r_norm[idx][0], r_norm[idx][1], nct, cg, head)
        best_nb = own_sc
        lo = max(0, idx - neighbor_radius)
        hi = min(len(r_units), idx + neighbor_radius + 1)
        for j in range(lo, hi):
            if j == idx or not r_norm[j][1]:
                continue
            sc = _score_root_comm(r_norm[j][0], r_norm[j][1], nct, cg, head)
            if sc > best_nb:
                best_nb = sc
        if own_sc >= min_score and own_sc >= best_nb - 1e-6:
            confirmed += 1

    if checked == 0:
        return False, 0.0
    rate = confirmed / checked
    return rate >= min_confirm_rate, round(rate, 4)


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


def toml_str(value: str) -> str:
    """Serialize ``value`` as a valid double-quoted TOML basic string."""
    return json.dumps(str(value), ensure_ascii=False)


def write_root_index(
    target_dir: Path,
    attributions: Sequence[tuple[str, str, dict[str, Any]]],
    *,
    title: str = "+सर्व-प्रस्तुतिः",
) -> Path:
    """Write ``_index.md`` with Pramāṇa source attributions for all ingested nodes."""
    target_dir.mkdir(parents=True, exist_ok=True)
    parts = [f'+++\ntitle = {toml_str(title)}\nunicode_script = "devanagari"\n+++\n']
    for node, label, payload in attributions:
        parts.append(fmt_attribution(payload, node, label))
    idx = target_dir / "_index.md"
    idx.write_text("\n\n".join(parts) + "\n", encoding="utf-8")
    return idx


def _clean_loc_label(loc: str) -> str:
    """Format a loc ID for Devanagari chunk titles (stripping leading ASCII 'p')."""
    s = re.sub(r"(?:^|\.)p(?=\d)", lambda m: "." if m.group(0).startswith(".") else "", str(loc))
    return to_deva_num(s)


def write_chunked_comm_dir(
    out_dir: Path,
    node: str,
    title: str,
    label: str,
    payload: dict[str, Any],
    *,
    chunk_size: int = 200,
    is_en: bool = False,
) -> Path:
    """Write a continuous Pramāṇa commentary/translation into chunked Markdown files + ``_index.md``."""
    write_root_index(out_dir, [(node, label, payload)], title=title)
    fmt_fn = clean_en if is_en else clean_sa_deva
    ps = []
    for p in payload.get("passages", []):
        raw = (p.get("text") or "").strip()
        if not raw:
            continue
        cleaned = fmt_fn(raw).strip()
        if cleaned:
            ps.append((str(p.get("loc") or ""), cleaned))
    for idx, i in enumerate(range(0, len(ps), chunk_size), 1):
        sub = ps[i:i + chunk_size]
        lo_l, hi_l = _clean_loc_label(sub[0][0]), _clean_loc_label(sub[-1][0])
        ftitle = f"{to_deva_num(f'{idx:02d}')} भागः {to_deva_num(idx)} ({lo_l}–{hi_l})"
        body = "\n\n".join(t for _, t in sub)
        (out_dir / f"{idx:02d}.md").write_text(
            f'+++\ntitle = {toml_str(ftitle)}\nunicode_script = "devanagari"\n+++\n\n'
            f"<details open><summary>{label}</summary>\n\n{body}\n</details>\n",
            encoding="utf-8",
        )
    return out_dir


def build_chunked_work_tree(
    work_dir: Path,
    work_title: str,
    root_node: str,
    root_label: str,
    root_payload: dict[str, Any],
    *,
    is_prakrit: bool = False,
    do_hyph: bool = False,
    chunk_size: int = 250,
    chapter_word: str = "अध्यायः",
    max_auto_chapters: int = 24,
    extra_comms: Sequence[tuple[str, str, str, str, dict[str, Any], bool]] | None = None,
    comm_chunk_size: int = 250,
) -> dict[str, AuditReport]:
    """Build ``work_dir/sarva-prastutiH/`` + optional sibling commentary/EN dirs and audit all.

    Each ``extra_comms`` tuple is ``(dir_name, node, dir_title, summary_label, payload, is_en)``.
    Automatically splits ``sarva-prastutiH/`` by numeric top-level chapter prefix when the root
    has ``2..max_auto_chapters`` chapters covering >=85% of passages; otherwise chunks by
    ``chunk_size`` passages with Devanagari range titles.
    """
    def _fmt(txt: str) -> str:
        if is_prakrit:
            return prakrit_deva(txt)
        d = clean_sa_deva(txt)
        lines = [ln.strip() for ln in d.splitlines() if ln.strip()]
        return "  \n".join(lines) if len(lines) > 1 else d.strip()

    units = []
    for p in root_payload.get("passages", []):
        raw = (p.get("text") or "").strip()
        if not raw:
            continue
        cleaned = _fmt(raw).strip()
        if cleaned:
            units.append((str(p.get("loc") or ""), cleaned))
    work_dir.mkdir(parents=True, exist_ok=True)
    if not (work_dir / "_index.md").exists():
        (work_dir / "_index.md").write_text(
            f'+++\ntitle = {toml_str(work_title)}\nunicode_script = "devanagari"\n+++\n',
            encoding="utf-8",
        )

    sp_dir = work_dir / "sarva-prastutiH"
    write_root_index(sp_dir, [(root_node, root_label, root_payload)])
    vp_list = parallel_hyph([m for _, m in units], workers=3) if do_hyph else [m for _, m in units]

    by_ch: dict[int, list[tuple[str, str, str]]] = defaultdict(list)
    for (loc, mula), vp in zip(units, vp_list):
        c0 = loc.split(".")[0]
        if "." in loc and c0.isdigit() and int(c0) > 0:
            by_ch[int(c0)].append((loc, mula, vp))

    if 2 <= len(by_ch) <= max_auto_chapters and sum(len(v) for v in by_ch.values()) >= len(units) * 0.85:
        for ch in sorted(by_ch):
            title = f"{to_deva_num(f'{ch:02d}')} {chapter_word} {to_deva_num(ch)}"
            parts = [f'+++\ntitle = {toml_str(title)}\nunicode_script = "devanagari"\n+++\n']
            for loc, mula, vp in by_ch[ch]:
                parts.append(render_unit(loc, mula, vp_deva=vp, do_hyph=False, heading=to_deva_num(loc)))
            (sp_dir / f"{ch:02d}.md").write_text("\n\n".join(parts) + "\n", encoding="utf-8")
    else:
        for idx, i in enumerate(range(0, len(units), chunk_size), 1):
            sub_u = units[i:i + chunk_size]
            sub_v = vp_list[i:i + chunk_size]
            lo_l, hi_l = _clean_loc_label(sub_u[0][0]), _clean_loc_label(sub_u[-1][0])
            ftitle = f"{to_deva_num(f'{idx:02d}')} भागः {to_deva_num(idx)} ({lo_l}–{hi_l})"
            parts = [f'+++\ntitle = {toml_str(ftitle)}\nunicode_script = "devanagari"\n+++\n']
            for (loc, mula), vp in zip(sub_u, sub_v):
                parts.append(render_unit(loc, mula, vp_deva=vp, do_hyph=False, heading=to_deva_num(loc)))
            (sp_dir / f"{idx:02d}.md").write_text("\n\n".join(parts) + "\n", encoding="utf-8")

    reports: dict[str, AuditReport] = {"sarva-prastutiH": audit_markdown_tree(sp_dir)}
    for dname, cnode, ctitle, clabel, cpayload, is_en in (extra_comms or []):
        cdir = work_dir / dname
        write_chunked_comm_dir(cdir, cnode, ctitle, clabel, cpayload, chunk_size=comm_chunk_size, is_en=is_en)
        reports[dname] = audit_markdown_tree(cdir)
    return reports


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


_OCR_JUNK_RE = re.compile(
    r"jainelibrary\.org|egangotri|digitized by google|archive\.org/details|www\.sanskritweb",
    re.I,
)


def is_clean_payload(payload: dict[str, Any], *, sample_n: int = 25) -> bool:
    """Return True if a Pramāṇa payload has non-empty passages free of known OCR watermark junk."""
    ps = [
        p.get("text") or ""
        for p in payload.get("passages", [])
        if (p.get("text") or "").strip()
    ]
    if not ps:
        return False
    return not bool(_OCR_JUNK_RE.search("\n".join(ps[:sample_n])))


LANG_SCRIPT_MAP: dict[str, str] = {
    "kn": "kannada",
    "ta": "tamil",
    "te": "telugu",
    "ml": "malayalam",
    "bn": "bengali",
    "as": "bengali",
    "gu": "gujarati",
    "or": "oriya",
    "pa": "gurmukhi",
    "si": "sinhala",
    "hi": "devanagari",
    "mr": "devanagari",
    "mai": "devanagari",
    "raj": "devanagari",
    "ks": "devanagari",
    "en": "latin",
}


def clean_native(text: str) -> str:
    """Clean native-script vernacular or Latin-script Pramāṇa passage text for Markdown."""
    s = strip_sup((text or "").strip())
    s = s.replace(r"\[", "[").replace(r"\]", "]").replace(r"\*", "*")
    s = re.sub(r"footnote\{([^}]+)\}", r" (\1)", s)
    s = re.sub(r"footnote\{", " (", s)
    lines = [ln.strip() for ln in s.splitlines() if ln.strip()]
    return "  \n".join(lines) if len(lines) > 1 else s


def write_native_dir(
    out_dir: Path,
    node: str,
    title: str,
    label: str,
    payload: dict[str, Any],
    *,
    unicode_script: str = "devanagari",
    chunk_size: int = 350,
) -> Path:
    """Write a native-script Indic (Tamil/Kannada/Telugu/etc.) or Latin-script Pramāṇa work."""
    write_root_index(out_dir, [(node, label, payload)], title=title)
    ps: list[tuple[str, str]] = []
    for p in payload.get("passages", []):
        raw = (p.get("text") or "").strip()
        if not raw:
            continue
        cleaned = clean_native(raw).strip()
        if cleaned:
            ps.append((str(p.get("loc") or ""), cleaned))
    for idx, i in enumerate(range(0, len(ps), chunk_size), 1):
        sub = ps[i:i + chunk_size]
        lo_l, hi_l = sub[0][0], sub[-1][0]
        ftitle = f"{idx:02d} Part {idx} ({lo_l}–{hi_l})"
        body = "\n\n".join(t for _, t in sub)
        (out_dir / f"{idx:02d}.md").write_text(
            f'+++\ntitle = {toml_str(ftitle)}\nunicode_script = {toml_str(unicode_script)}\n+++\n\n'
            f"<details open><summary>{label}</summary>\n\n{body}\n</details>\n",
            encoding="utf-8",
        )
    return out_dir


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
        # Flag invalid/broken TOML frontmatter or known bad scrape/OCR leftovers
        fm = re.match(r"^\+\+\+\n(.*?)\n\+\+\+", t, flags=re.S)
        bad_fm = False
        if fm:
            if "<details" in fm.group(1):
                bad_fm = True
            elif tomllib is not None:
                try:
                    tomllib.loads(fm.group(1))
                except tomllib.TOMLDecodeError:
                    bad_fm = True
        if bad_fm or re.search(
            r"<script|javascript:|footnote\{|Upload an image|जैनेलिब्रर्य्|प्लचेहोल्द्|प्रिवते उसे",
            t,
        ):
            rep.bad += 1
    return rep
