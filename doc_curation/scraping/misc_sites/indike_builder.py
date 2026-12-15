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

from doc_curation import _core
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
    return _core.indike_builder_to_deva_num(str(n))


def strip_sup(text: str) -> str:
    return _core.indike_builder_strip_sup(text or "")


def sa_deva(text: str) -> str:
    """Convert Pramāṇa IAST/Devanagari Sanskrit into clean Devanagari."""
    return _core.indike_builder_sa_deva(text or "")


def clean_sa_deva(text: str) -> str:
    """Clean OCR/GRETIL markup (``/ /``, daggers, ``^N`` markers) and convert to Devanagari."""
    return _core.indike_builder_clean_sa_deva(text or "")


def prakrit_deva(text: str) -> str:
    """Convert Prākṛt IAST (preserving ``ï``/``ü`` hiatus vowels as इ/उ) to Devanagari."""
    return _core.indike_builder_prakrit_deva(text or "")


def fmt_verse_deva(text: str) -> str:
    """Convert Sanskrit text to Devanagari, preserving line breaks with two-space MD breaks."""
    return _core.indike_builder_fmt_verse_deva(text or "")


def clean_en(text: str) -> str:
    """Clean Pramāṇa English translation/notes text for Markdown."""
    return _core.indike_builder_clean_en(text or "")


def norm_sa(text: str) -> str:
    """Normalize IAST Sanskrit to a consonant/vowel skeleton for fuzzy matching."""
    return _core.indike_builder_norm_sa(text or "")


_ASCII_FOLD = str.maketrans({
    "ā": "a", "ī": "i", "ū": "u", "ṛ": "r", "ṝ": "r", "ḷ": "l", "ḹ": "l",
    "ē": "e", "ō": "o", "ṭ": "t", "ḍ": "d", "ś": "s", "ṣ": "s",
    "ṃ": "n", "ṅ": "n", "ñ": "n", "ṇ": "n", "m": "n", "ḥ": "h",
})


def norm_sa_ascii(text: str) -> str:
    """Normalize IAST or Devanagari Sanskrit to lowercase ASCII ``[a-z]`` for n-gram matching."""
    return _core.indike_builder_norm_sa_ascii(text or "")


def char_ngrams(text: str, n: int = 4) -> set[str]:
    """Return the set of overlapping ``n``-character shingles of ``text``."""
    return _core.indike_builder_char_ngrams(text, n)


def is_duplicate_payload(
    payload_a: dict[str, Any],
    payload_b: dict[str, Any],
    *,
    sample_n: int = 5,
) -> bool:
    """Return True if two Pramāṇa payloads contain identical opening passages (duplicate-copy bug)."""
    return _core.indike_builder_is_duplicate_payload(payload_a, payload_b, sample_n=sample_n)


def base_loc(loc: str) -> str:
    """Strip trailing paragraph/note/split suffixes (.pN, .nN, -N, _N) from a loc."""
    return _core.indike_builder_base_loc(str(loc))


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
    return _core.indike_builder_is_reliable_exact(list(r_keys), [str(l) for l in c_locs], is_en=is_en)


def align_exact_en(payload: dict[str, Any], r_key_set: set[str]) -> tuple[dict[str, str], int]:
    """Align exact-loc English passages and inline their ``.nN`` notes."""
    return _core.indike_builder_align_exact_en(payload, set(r_key_set))


def align_sa_comm(
    payload: dict[str, Any],
    r_units: Sequence[tuple[str, str]],
    *,
    min_ratio: float = 0.45,
    min_window: int = 120,
    max_window: int = 280,
) -> tuple[dict[str, str], list[str], int, str]:
    """Align a Sanskrit commentary via exact-loc or unbounded-first-anchor monotonic quote match."""
    return _core.indike_builder_align_sa_comm(
        payload,
        [(str(l), str(t)) for l, t in r_units],
        min_ratio=min_ratio,
        min_window=min_window,
        max_window=max_window,
    )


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
    """Align ordered commentary entries to root verses via 4-gram + pratīka + monotonic scoring."""
    aligned, unmatched, matches = _core.indike_builder_align_comm_entries_by_content(
        [(str(l), str(t)) for l, t in r_units],
        [(str(k), str(t)) for k, t in c_entries],
        ngram_n=ngram_n,
        min_score=min_score,
        head_chars=head_chars,
        monotonic_window=monotonic_window,
        monotonic_bonus=monotonic_bonus,
        pratika_long_len=pratika_long_len,
        pratika_long_bonus=pratika_long_bonus,
        pratika_short_len=pratika_short_len,
        pratika_short_bonus=pratika_short_bonus,
        search_window=search_window,
        convert_deva=convert_deva,
    )
    return ContentAlignResult(aligned=aligned, unmatched=unmatched, matches=matches)


def group_comm_passages(
    passages: Sequence[dict[str, Any]],
    *,
    section_depth: int = 1,
) -> tuple[dict[str, list[tuple[str, str]]], dict[str, list[str]]]:
    """Group Pramāṇa commentary passages into ordered per-verse entries and intros by section."""
    return _core.indike_builder_group_comm_passages(list(passages), section_depth=section_depth)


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
    """Verify whether exact-loc commentary attachments actually match root verses by content."""
    return _core.indike_builder_verify_exact_loc_content(
        [(str(l), str(t)) for l, t in r_units],
        {str(k): str(v) for k, v in c_by_loc.items()},
        sample_size=sample_size,
        ngram_n=ngram_n,
        neighbor_radius=neighbor_radius,
        min_score=min_score,
        min_confirm_rate=min_confirm_rate,
    )


def fmt_attribution(payload: dict[str, Any], node: str, label: str) -> str:
    """Format a Pramāṇa attribution details block discoverable by ``indike_library``."""
    return _core.indike_builder_fmt_attribution(payload, node, label)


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
    return Path(_core.indike_builder_write_root_index(str(target_dir), list(attributions), title=title))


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
    return Path(
        _core.indike_builder_write_chunked_comm_dir(
            str(out_dir), node, title, label, payload, chunk_size=chunk_size, is_en=is_en
        )
    )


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
    return _core.indike_builder_render_unit_core(
        vid,
        mula_deva,
        vp_deva,
        [(str(l), str(b)) for l, b in (en_blocks or [])],
        [(str(l), str(t)) for l, t in (sa_comms or [])],
        heading=heading,
    )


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
    return _core.indike_builder_insert_after_frontmatter(text, block)


def is_clean_payload(payload: dict[str, Any], *, sample_n: int = 25) -> bool:
    """Return True if a Pramāṇa payload has non-empty passages free of known OCR watermark junk."""
    return _core.indike_builder_is_clean_payload(payload, sample_n=sample_n)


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
    return _core.indike_builder_clean_native(text or "")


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
    return Path(
        _core.indike_builder_write_native_dir(
            str(out_dir), node, title, label, payload, unicode_script=unicode_script, chunk_size=chunk_size
        )
    )


def audit_markdown_tree(target_dir: Path, *, allow_math_sup: bool = False) -> AuditReport:
    """Audit all Markdown files under ``target_dir`` for details balance and text hygiene."""
    files, blocks, unbal, indent, empty, sup, bad, qrem = _core.indike_builder_audit_markdown_tree(
        str(target_dir), allow_math_sup=allow_math_sup
    )
    return AuditReport(
        files=files, blocks=blocks, unbal=unbal, indent=indent,
        empty=empty, sup=sup, bad=bad, qrem=qrem,
    )
