"""Natyasastra + Abhinavabharati sarva-prastutiH transformation pipeline.

Transforms raw GOS Markdown chapters in sarva-prastutiH/ into unified
sarva-prastutiH clusters containing:
  - <details><summary>सर्वा अवतारिकाः</summary> (optional pre-verse intro)
  - <details open><summary>विश्वास-प्रस्तुतिः - ID INCIPIT</summary>
  - <details><summary>सर्वाष् टीकाः</summary> wrapping:
      * <details><summary>Manomohan Ghosh</summary>
      * <details><summary>मूलम्</summary>
      * <details><summary>अभिनवगुप्तः</summary>

Each <details> block owns and defines its footnotes locally via
define_footnotes_near_use(..., preserve_ids=True).
"""

from __future__ import annotations

import argparse
import dataclasses
import re
import regex
import time
from pathlib import Path
from typing import Optional

from indic_transliteration import sanscript

from doc_curation.llm.proofreader import (
    block_splitter,
    interleave_aligner,
    interleave_helper,
    translation_aligner,
)
from doc_curation.md.content_processor.commentary import helper as comm_helper
from doc_curation.md.content_processor.footnote import helper as fn_helper
from doc_curation.sanskrit import hyphenator

SARVA_DIR = Path(
    "/home/vvasuki/gitland/vishvAsa/kAvyam/content/laxaNam/kalAvisheShaH/nATyam/nATya-shAstram/sarva-prastutiH"
)
MG_DIR = Path(
    "/home/vvasuki/gitland/vishvAsa/kAvyam/content/laxaNam/kalAvisheShaH/nATyam/nATya-shAstram/manamohanAnuvAdaH"
)

DEV_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
ASCII_TO_DEV = str.maketrans("0123456789", "०१२३४५६७८९")

# Unwrapped Abh pages confirmed across the corpus
UNWRAPPED_ABH_PAGES: dict[str, set[str]] = {
    "01_nATyotpattiH.md": {"036", "039", "043"},
    "18_dasha-rUpaka-vidhAnam.md": {"451"},
    "31_tAlAdhyAyaH.md": {"181", "185"},
}

# Confusable single-char OCR pairs for monotone-bracketed footnote recovery
OCR_CONFUSABLES: dict[str, set[str]] = {
    "1": {"4", "l", "I", "i", "!"},
    "4": {"1"},
    "2": {"3"},
    "3": {"2", "5", "8"},
    "5": {"3", "S", "s"},
    "6": {"8", "9"},
    "8": {"6", "3"},
    "9": {"6"},
    "*": {"+", "†", "‡"},
    "+": {"*", "†"},
    "†": {"*", "+", "‡"},
    "‡": {"*", "†"},
}

FN_SENTINEL_RE = re.compile(r"\uE000([^\uE001]+)\uE001")
# Match inline footnote refs including ones followed by a prose colon (e.g. "Japa[^62]: and"),
# while skipping line-start Markdown footnote definition headers ("[^62]: ...").
RAW_FN_RE = regex.compile(
    r"\[\^([^\]\n]+)\](?!:(?<=(?:^|\n)\s{0,3}\[\^[^\]\n]+\]:))"
)


def dev_to_int(s: str) -> Optional[int]:
    """Convert Devanagari digits string to int."""
    s = s.strip().translate(DEV_DIGITS)
    return int(s) if s.isdigit() else None


def clean_fn_token(raw_key: str) -> str:
    """Make an ASCII-safe footnote token from raw key like '1', '1a', '*', '†'."""
    sym_map = {"*": "star", "+": "plus", "†": "dag", "‡": "ddag"}
    if raw_key in sym_map:
        return sym_map[raw_key]
    cleaned = re.sub(r"[^A-Za-z0-9_]", "", raw_key)
    return cleaned or "sym"


def mask_footnotes(text: str) -> str:
    """Protect [^id] markers from helpers that strip ^ inside brackets."""
    return RAW_FN_RE.sub(lambda m: f"\uE000{m.group(1)}\uE001", text)


def unmask_footnotes(text: str) -> str:
    """Restore protected [^id] markers."""
    return FN_SENTINEL_RE.sub(lambda m: f"[^{m.group(1)}]", text)


def extract_frontmatter(text: str) -> tuple[str, str]:
    """Split leading TOML +++...+++ frontmatter from body."""
    m = re.match(r"^(\+\+\+[\s\S]*?\+\+\+\s*\n*)", text)
    if m:
        return m.group(1).strip() + "\n\n", text[m.end() :]
    return "", text


# ---------------------------------------------------------------------------
# Stage 1: Raw Precleaning
# ---------------------------------------------------------------------------


def preclean_chapter_raw(text: str, filename: str) -> str:
    """Repair structural HTML/markdown/block defects on raw GOS chapter."""
    text = text.replace("\r\n", "\n").replace("\r", "\n")
    text = text.replace("<i>", "*").replace("</i>", "*")
    text = text.replace("<b>", "**").replace("</b>", "**")
    # Strip stray XML structural wrapper tags from earlier scan conversions
    text = regex.sub(r"</?(?:section|report)\b[^>]*>", "", text)

    # Collapse repeated empty [^..]: lacuna lines into inline ellipsis so verse halves stay joined
    text = regex.sub(
        r"(?:\n+[ \t]*\[\^\.+\]:[ \t]*(?=\n|$))+(?:\n+[ \t]*\[\^\.+\]:[ \t]*)?",
        "\n… ",
        text,
    )
    # Fix remaining non-empty spurious [^...]: lacuna corruption from earlier conversion
    text = regex.sub(r"\[\^(\.+)\]:", r"\1:", text)
    text = regex.sub(r"\[\^\.(\d+)\]:", r"[^\1]:", text)
    if filename in ("22_sAmAnyAbhinayaH.md", "22_vaishikaH.md"):
        text = text.replace("[^59]:", "59:")

    # Convert <!-- APPARATUS / COMMENTARY !--> blocks into explicit details
    text = regex.sub(
        r"<!--\s*APPARATUS\s+page\s+\d+\s*!-->\s*([\s\S]*?)\s*(?=<pb\b|\Z)",
        lambda m: "<details><summary>Notes</summary>\n\n" + m.group(1).strip() + "\n</details>\n",
        text,
    )
    text = regex.sub(
        r"<!--\s*COMMENTARY\s+page\s+\d+\s*!-->\s*([\s\S]*?)\s*(?=<pb\b|\Z)",
        lambda m: "<details><summary>Abh</summary>\n\n" + m.group(1).strip() + "\n</details>\n",
        text,
    )

    if filename == "24_puMstryupachAraH.md":
        text = regex.sub(
            r"<details><summary>Abh</summary>\s*(\[\^1\]:\s*\*\*न\*\*--संयुक्ता[\s\S]*?)</details>",
            r"<details><summary>Notes</summary>\n\n\1\n</details>",
            text,
        )

    # Fix hundred-boundary <pb n="X01"/> trapped inside <details><summary>Notes/Abh</summary>
    # Case A: Abh ends immediately after <pb n="X01"/> (e.g. 33 pb=401) -> move </details> before <pb>
    text = regex.sub(
        r'(<details><summary>Abh</summary>(?:(?!</details>)[\s\S])*?)\s*(<pb n="[^"]+"/>)\s*</details>',
        r'\1\n</details>\n\n\2\n',
        text,
    )
    # Case B: Notes contains <pb n="X01"/> + entire next-page Mūlam before </details>
    text = regex.sub(
        r'(<details><summary>Notes</summary>(?:(?!</details>)[\s\S])*?)\s*(<pb n="[^"]+"/>)([\s\S]*?)</details>',
        r'\1\n</details>\n\n\2\n\n\3',
        text,
    )

    # Pull stray Abhinava colophon lines placed immediately outside </details> of Abh
    text = regex.sub(
        r"(<details><summary>Abh</summary>[\s\S]*?)</details>(\s*\n+\*{0,2}इति\s+(?:श्री)?महामाहेश्वर[\s\S]*?अभिनव[\s\S]*?)(?=\n\n|<pb\b|<details|\Z)",
        lambda m: m.group(1).rstrip() + "\n\n" + m.group(2).strip() + "\n</details>\n",
        text,
    )

    # Fix 29_tatAtodyavidhAnam.md: bhinna-patha-krama Mula wrapped in <summary>Abh</summary> from pb>=126
    if filename == "29_tatAtodyavidhAnam.md":
        m_bp = regex.search(r"एकोनत्रिंशोऽध्यायः\s*।\s*\n+\s*भिन्नपाठक्रमः", text)
        if m_bp:
            head, tail = text[: m_bp.start()], text[m_bp.start() :]
            tail = regex.sub(
                r"<details><summary>Abh</summary>([\s\S]*?)</details>",
                lambda mm: mm.group(1).strip(),
                tail,
            )
            text = head + tail

    # Wrap known unwrapped Abh pages
    unwrapped = UNWRAPPED_ABH_PAGES.get(filename)
    if unwrapped:
        parts = regex.split(r'(<pb n="[^"]+"/>)', text)
        rebuilt: list[str] = [parts[0]]
        for i in range(1, len(parts), 2):
            pb_tag, body = parts[i], parts[i + 1]
            pg_m = re.search(r'"([^"]+)"', pb_tag)
            pg = pg_m.group(1) if pg_m else ""
            if pg in unwrapped and "<summary>Abh</summary>" not in body:
                notes_blocks = regex.findall(r"<details><summary>Notes</summary>[\s\S]*?</details>", body)
                bare = regex.sub(r"<details[^>]*>[\s\S]*?</details>", "", body).strip()
                new_body = "\n\n<details><summary>Abh</summary>\n\n" + bare + "\n</details>\n"
                if notes_blocks:
                    new_body += "\n" + "\n\n".join(notes_blocks) + "\n"
                body = new_body
            rebuilt.extend([pb_tag, body])
        text = "".join(rebuilt)

    return text


# ---------------------------------------------------------------------------
# Stage 2: Per-Page Footnote Parsing & Resolution
# ---------------------------------------------------------------------------


DEF_START_RE = regex.compile(
    r"^(?:\[\^([^\]\n]+?)\]:|(\d+[a-z]?)(?:\.(?=\S|\s)|(?=[A-Z]:|\s+\*\*|\s+[A-Zअ-हN]|\*\*))|([*†‡+])(?=\s|\*\*|[A-Zअ-हN]))"
)


def parse_def_entries(text: str) -> list[tuple[str, str]]:
    """Parse footnote definition lines from a (मू) or (व्या) Notes chunk."""
    if not text.strip():
        return []
    entries: list[tuple[str, str]] = []
    cur_k: Optional[str] = None
    cur_lines: list[str] = []
    for raw_ln in text.splitlines():
        s = raw_ln.strip()
        if not s:
            if cur_lines:
                cur_lines.append("")
            continue
        m = DEF_START_RE.match(s)
        if m:
            k = (m.group(1) or m.group(2) or m.group(3)).strip()
            num_m = re.match(r"^(\d+)", k)
            if num_m and int(num_m.group(1)) > 95 and not m.group(1):
                if cur_k is not None:
                    cur_lines.append(s)
                continue
            if cur_k is not None:
                entries.append((cur_k, "\n".join(cur_lines).strip()))
            cur_k = k
            cur_lines = [s[m.end() :].strip()]
        else:
            if cur_k is not None:
                cur_lines.append(s)
            else:
                entries.append(("*", s))
    if cur_k is not None:
        entries.append((cur_k, "\n".join(cur_lines).strip()))
    return entries


def split_runon_entries(
    entries: list[tuple[str, str]], expected_keys: list[str]
) -> list[tuple[str, str]]:
    """Split run-on notes packed onto a single line like '2. न. ... 3. प.ब. ...', '3aN ...', or '। * के.'."""
    if not entries or not expected_keys:
        return entries
    exp_set = set(expected_keys)
    out: list[tuple[str, str]] = []
    for k, body in entries:
        cur_k = k
        cur_m = re.match(r"^(\d+)", k)
        cur_n = int(cur_m.group(1)) if cur_m else 0
        parts: list[tuple[int, int, str]] = []
        inline_re = regex.compile(
            r"(?:(?<=\s)(\d{1,2}[a-zA-Z]?)(?:\.(?=[अ-हA-Z\*N])|\s+(?=\*\*[क-हA-Z]|\*\*[a-z]|[A-Z]\.|N[\s:\.\-]|भवति|अत्र|आदर्शे|इदं|सार्ध|[क-ह\u0900-\u0963]{2,}\s+(?:[अ-ह]|N|—))|(?=N\s))|(?<=[\u0900-\u097f।॥])(\d{1,2}[a-zA-Z]?)(?=\s+(?:\*\*|[अ-ह])|N\s)|(?<=[।॥])\s*([*†‡])(?=\s+(?:के|म|भ|न|प|च|ज|ड|द|त|अ|N|[A-Z]|\*\*)))"
        )
        for m in inline_re.finditer(body):
            cand = m.group(1) or m.group(2) or m.group(3)
            before = body[: m.start()]
            if before.count("(") > before.count(")"):
                continue
            if m.group(1) or m.group(2):
                cm = re.match(r"^(\d+)", cand)
                cn = int(cm.group(1))
                is_next = (cur_n < cn <= cur_n + 4) or (cn == cur_n and cand != cur_k and re.search(r"[a-zA-Z]$", cand))
                if cand in exp_set and is_next:
                    parts.append((m.start(), m.end(), cand))
                    cur_n = cn
                    cur_k = cand
            elif cand in exp_set:
                parts.append((m.start(), m.end(), cand))
        if not parts:
            out.append((k, body))
        else:
            out.append((k, body[: parts[0][0]].strip()))
            for idx, (_, e, cand) in enumerate(parts):
                nxt_s = parts[idx + 1][0] if idx + 1 < len(parts) else len(body)
                out.append((cand, body[e:nxt_s].strip()))
    return out


def find_inline_refs(
    text: str, valid_keys: set[str]
) -> list[tuple[int, int, str]]:
    """Locate inline footnote tokens in Sanskrit text avoiding false positives."""
    if not text or not valid_keys:
        return []
    refs: list[tuple[int, int, str]] = []
    pat = regex.compile(
        r"(?<![A-Za-z0-9\[\^])([0-9]{1,2}[a-zA-Z]?)(?![A-Za-z0-9\]])|(?<!\\)(?<!\*)\*(?!\*)|([†‡+])"
    )
    for m in pat.finditer(text):
        tok = m.group(1) or m.group(2) or "*"
        if tok not in valid_keys:
            continue
        if (
            tok == "*"
            and (m.start() == 0 or text[m.start() - 1] == "\n")
            and m.end() < len(text)
            and text[m.end()] == " "
        ):
            continue
        # Avoid matching verse numbers between dandas like '।। 1 ।।'
        ctx_before = text[max(0, m.start() - 6) : m.start()]
        ctx_after = text[m.end() : min(len(text), m.end() + 6)]
        if tok.isdigit() and re.search(r"[।॥]\s*$", ctx_before) and re.search(r"^\s*[।॥]", ctx_after):
            continue
        # Avoid matching page/chapter refs inside parens like (ना.शा. 15/227) or (4-6),
        # or editorial insertions inside +++(...)+++ like +++(5)+++
        before_all = text[: m.start()]
        if tok.isdigit() and (
            (before_all.count("(") > before_all.count(")") and any(
                ch in ctx_before + ctx_after for ch in ("-", "/", "–")
            ))
            or re.search(r"\+\+\+\([^)]*$", before_all)
        ):
            continue
        if tok == "+" and ("++" in ctx_before or "++" in ctx_after):
            continue
        # Avoid markdown escaped asterisks \* if followed by closing *
        if tok == "*" and m.start() > 0 and text[m.start() - 1] == "\\":
            continue
        refs.append((m.start(), m.end(), tok))
    return refs


def _match_score_dp(
    refs: list[tuple[int, int, str]], defs: list[tuple[str, str]]
) -> int:
    """Monotonic LCS score between inline refs and def keys."""
    m, n = len(refs), len(defs)
    dp = [[0] * (n + 1) for _ in range(m + 1)]
    for ri in range(m - 1, -1, -1):
        for di in range(n - 1, -1, -1):
            best = max(dp[ri + 1][di], dp[ri][di + 1])
            if refs[ri][2] == defs[di][0]:
                best = max(best, 1 + dp[ri + 1][di + 1])
            dp[ri][di] = best
    return dp[0][0]


def align_refs_to_defs(
    text: str, defs: list[tuple[str, str]]
) -> tuple[dict[int, int], list[tuple[int, int, str]], list[int]]:
    """Align inline refs in text to footnote defs with OCR-slip recovery.

    Returns:
      - ref_to_def: {ref_idx: def_idx}
      - all_refs: [(start, end, tok)] used in alignment
      - unmatched_def_indices: list of def indices with no matched inline ref
    """
    if not defs or not text:
        return {}, [], list(range(len(defs)))
    # Include OCR confusable single-char tokens so DP can inspect them safely
    def_keys = {k for k, _ in defs}
    cand_keys = set(def_keys)
    for k in def_keys:
        if k in OCR_CONFUSABLES:
            cand_keys |= OCR_CONFUSABLES[k]
        elif len(k) == 1 and k.isdigit():
            cand_keys |= OCR_CONFUSABLES.get(k, set())
    all_refs = find_inline_refs(text, cand_keys)
    exact_refs = [(i, r) for i, r in enumerate(all_refs) if r[2] in def_keys]
    m, n = len(exact_refs), len(defs)
    dp = [[0] * (n + 1) for _ in range(m + 1)]
    for ri in range(m - 1, -1, -1):
        for di in range(n - 1, -1, -1):
            best = max(dp[ri + 1][di], dp[ri][di + 1])
            if exact_refs[ri][1][2] == defs[di][0]:
                best = max(best, 1 + dp[ri + 1][di + 1])
            dp[ri][di] = best

    ref_to_def: dict[int, int] = {}
    matched_defs: set[int] = set()
    ri = di = 0
    while ri < m and di < n:
        if exact_refs[ri][1][2] == defs[di][0] and dp[ri][di] == 1 + dp[ri + 1][di + 1]:
            orig_ri = exact_refs[ri][0]
            ref_to_def[orig_ri] = di
            matched_defs.add(di)
            ri += 1
            di += 1
        elif dp[ri + 1][di] >= dp[ri][di + 1]:
            ri += 1
        else:
            di += 1

    # Pass 2: recover OCR-confusable slips strictly inside already-matched monotone gaps
    pairs = sorted((d, r) for r, d in ref_to_def.items())
    # Pad sentinel anchors
    anchors = [(-1, -1)] + pairs + [(n, len(all_refs))]
    extra_matches: dict[int, int] = {}
    for idx in range(len(anchors) - 1):
        d_lo, r_lo = anchors[idx]
        d_hi, r_hi = anchors[idx + 1]
        if d_hi - d_lo <= 1 or r_hi - r_lo <= 1:
            continue
        unm_d = [d for d in range(d_lo + 1, d_hi) if d not in matched_defs]
        unm_r = [r for r in range(r_lo + 1, r_hi) if r not in ref_to_def]
        # Monotone greedy 1-char OCR confusable check inside tight gap
        ri_ptr = 0
        for d in unm_d:
            dk = defs[d][0]
            confs = OCR_CONFUSABLES.get(dk, set())
            if not confs:
                continue
            for j in range(ri_ptr, len(unm_r)):
                r = unm_r[j]
                if all_refs[r][2] in confs:
                    extra_matches[r] = d
                    matched_defs.add(d)
                    ri_ptr = j + 1
                    break

    ref_to_def.update(extra_matches)
    unmatched = [i for i in range(n) if i not in matched_defs]
    return ref_to_def, all_refs, unmatched


def split_notes_lanes(
    notes_text: str, mula_txt: str, abh_txt: str
) -> tuple[list[tuple[str, str]], list[tuple[str, str]]]:
    """Split a page's Notes text into (mula_defs, abh_defs)."""
    text = notes_text.strip()
    if not text:
        return [], []
    has_mula, has_abh = bool(mula_txt.strip()), bool(abh_txt.strip())
    hdr_re = regex.compile(
        r"\(\*{0,2}(मू|व्या)\.?\*{0,2}\)\.?|\*{0,2}\((मू|व्या)\.?\)\*{0,2}\.?"
    )
    matches = list(hdr_re.finditer(text))
    if matches:
        mula_chunks: list[str] = []
        abh_chunks: list[str] = []
        if matches[0].start() > 0 and text[: matches[0].start()].strip():
            mula_chunks.append(text[: matches[0].start()].strip())
        for i, m in enumerate(matches):
            end = matches[i + 1].start() if i + 1 < len(matches) else len(text)
            chunk = text[m.end() : end].strip()
            kind = m.group(1) or m.group(2)
            if kind == "मू":
                mula_chunks.append(chunk)
            else:
                abh_chunks.append(chunk)
        return (
            parse_def_entries("\n\n".join(mula_chunks)),
            parse_def_entries("\n\n".join(abh_chunks)),
        )

    entries = parse_def_entries(text)
    if not entries:
        return [], []
    if not has_abh:
        return entries, []
    if not has_mula:
        return [], entries

    # Detect reset at 1 after previous numeric footnotes
    split_idx: Optional[int] = None
    prev_num: Optional[int] = None
    seen_sym_after_num = False
    for idx, (k, _) in enumerate(entries):
        m = re.match(r"^(\d+)", k)
        if m:
            num = int(m.group(1))
            if prev_num is not None and (
                num < prev_num or (seen_sym_after_num and num == 1)
            ):
                split_idx = idx
                break
            prev_num = num
            seen_sym_after_num = False
        elif prev_num is not None:
            seen_sym_after_num = True

    if split_idx is not None:
        return entries[:split_idx], entries[split_idx:]

    # Single headerless run: pick lane with higher DP ref match score
    all_keys = {k for k, _ in entries} | {str(n) for n in range(1, 35)}
    m_refs = find_inline_refs(mula_txt, all_keys)
    a_refs = find_inline_refs(abh_txt, all_keys)
    m_split = split_runon_entries(entries, [r[2] for r in m_refs])
    a_split = split_runon_entries(entries, [r[2] for r in a_refs])
    m_score = _match_score_dp(m_refs, m_split)
    a_score = _match_score_dp(a_refs, a_split)
    if a_score > m_score:
        return [], entries
    return entries, []


def format_fn_def_body(def_body: str) -> str:
    """Format a footnote definition body safely for Goldmark/Hugo (single-line or 4-space indented paras)."""
    # Join broken Devanagari word-wrap hyphens
    t = re.sub(r"([\u0900-\u0963])-\n([\u0900-\u0963])", r"\1\2", def_body.strip())
    paras = [p.strip() for p in re.split(r"\n{2,}", t) if p.strip()]
    if not paras:
        return ""
    flat_paras = [re.sub(r"[ \t]*\n+[ \t]*", " ", p) for p in paras]
    if len(flat_paras) == 1:
        return flat_paras[0]
    return flat_paras[0] + "\n\n" + "\n\n".join("    " + p for p in flat_paras[1:])


def _apply_footnote_replacements(
    text: str,
    refs: list[tuple[int, int, str]],
    ref_to_def: dict[int, int],
    defs: list[tuple[str, str]],
    page_tag: str,
    lane_prefix: str,
) -> tuple[str, dict[str, str], list[tuple[str, str, str]]]:
    """Replace matched inline refs in text with [^p{pg}_{lane}{idx}] tokens.

    Returns (updated_text, id_to_def_map, unmatched_notes_list).
    """
    pg_id = re.sub(r"[^A-Za-z0-9]", "", page_tag) or "000"
    id_to_def: dict[str, str] = {}
    used_ids: set[str] = set()
    def_to_fn_id: dict[int, str] = {}

    for di, (k, def_body) in enumerate(defs):
        if di not in ref_to_def.values():
            continue
        base = f"p{pg_id}_{lane_prefix}_{clean_fn_token(k)}"
        fn_id = base
        cnt = 2
        while fn_id in used_ids:
            fn_id = f"{base}_{cnt}"
            cnt += 1
        used_ids.add(fn_id)
        def_to_fn_id[di] = fn_id
        id_to_def[fn_id] = format_fn_def_body(def_body)

    # Build text backwards so offsets remain exact
    out_parts: list[str] = []
    pos = 0
    for ri in sorted(ref_to_def.keys()):
        s, e, _ = refs[ri]
        di = ref_to_def[ri]
        fn_id = def_to_fn_id[di]
        out_parts.append(text[pos:s])
        out_parts.append(f"[^{fn_id}]")
        pos = e
    out_parts.append(text[pos:])
    new_text = "".join(out_parts)

    matched_ds = set(ref_to_def.values())
    unmatched_notes = [
        (page_tag, defs[di][0], format_fn_def_body(defs[di][1]))
        for di in range(len(defs))
        if di not in matched_ds and defs[di][1].strip()
    ]
    return new_text, id_to_def, unmatched_notes


@dataclasses.dataclass
class ResolvedChapterData:
    frontmatter: str
    mula_pages: list[tuple[str, str]]  # (pg, text_with_fn)
    abh_pages: list[tuple[str, str]]  # (pg, joined_abh_on_page)
    mula_defs: dict[str, str]
    abh_defs: dict[str, str]
    mula_unmatched: list[tuple[str, str, str]]  # (pg, orig_key, body)
    abh_unmatched: list[tuple[str, str, str]]


def resolve_raw_chapter_footnotes(
    precleaned_text: str,
) -> ResolvedChapterData:
    """Resolve all per-page (मू) and (व्या) footnotes across a chapter."""
    fm, body = extract_frontmatter(precleaned_text)
    chunks = regex.split(r'<pb n="([^"]+)"/>', body)

    pages: list[tuple[str, str]] = []
    if chunks[0].strip():
        pages.append(("000", chunks[0]))
    for i in range(1, len(chunks), 2):
        pages.append((chunks[i], chunks[i + 1]))

    mula_pages: list[tuple[str, str]] = []
    abh_pages: list[tuple[str, str]] = []
    mula_defs_all: dict[str, str] = {}
    abh_defs_all: dict[str, str] = {}
    mula_unmatched_all: list[tuple[str, str, str]] = []
    abh_unmatched_all: list[tuple[str, str, str]] = []

    for pg, pg_body in pages:
        mula_raw = regex.sub(r"<details[^>]*>[\s\S]*?</details>", "", pg_body).strip()
        abhs = [
            x.strip()
            for x in regex.findall(
                r"<details><summary>Abh</summary>([\s\S]*?)</details>", pg_body
            )
            if x.strip()
        ]
        notes = [
            x.strip()
            for x in regex.findall(
                r"<details><summary>Notes</summary>([\s\S]*?)</details>", pg_body
            )
            if x.strip()
        ]
        abh_raw = "\n\n".join(abhs)

        if not notes:
            mula_pages.append((pg, mula_raw))
            if abh_raw:
                abh_pages.append((pg, abh_raw))
            continue

        m_defs, a_defs = split_notes_lanes("\n\n".join(notes), mula_raw, abh_raw)
        all_keys_pool = {str(n) for n in range(1, 45)} | {
            k for k, _ in (m_defs + a_defs)
        }
        m_refs_pre = find_inline_refs(mula_raw, all_keys_pool)
        a_refs_pre = find_inline_refs(abh_raw, all_keys_pool)
        m_defs = split_runon_entries(m_defs, [r[2] for r in m_refs_pre])
        a_defs = split_runon_entries(a_defs, [r[2] for r in a_refs_pre])

        # Resolve Mula lane
        if m_defs and mula_raw:
            r2d_m, refs_m, _ = align_refs_to_defs(mula_raw, m_defs)
            mula_res, id_map_m, unm_m = _apply_footnote_replacements(
                mula_raw, refs_m, r2d_m, m_defs, pg, "m"
            )
            mula_defs_all.update(id_map_m)
            mula_unmatched_all.extend(unm_m)
        else:
            mula_res = mula_raw
            mula_unmatched_all.extend((pg, k, b) for k, b in m_defs if b.strip())

        # Resolve Abh lane
        if a_defs and abh_raw:
            r2d_a, refs_a, _ = align_refs_to_defs(abh_raw, a_defs)
            abh_res, id_map_a, unm_a = _apply_footnote_replacements(
                abh_raw, refs_a, r2d_a, a_defs, pg, "a"
            )
            abh_defs_all.update(id_map_a)
            abh_unmatched_all.extend(unm_a)
        else:
            abh_res = abh_raw
            abh_unmatched_all.extend((pg, k, b) for k, b in a_defs if b.strip())

        mula_pages.append((pg, mula_res))
        if abh_res:
            abh_pages.append((pg, abh_res))

    return ResolvedChapterData(
        frontmatter=fm,
        mula_pages=mula_pages,
        abh_pages=abh_pages,
        mula_defs=mula_defs_all,
        abh_defs=abh_defs_all,
        mula_unmatched=mula_unmatched_all,
        abh_unmatched=abh_unmatched_all,
    )


# ---------------------------------------------------------------------------
# Stage 3: Mulam Segmentation & Exact Mapping (verbatim + hyphene)
# ---------------------------------------------------------------------------


def _page_ends_mid_unit(prev_text: str, next_text: str) -> bool:
    """Return True if a GOS page ends mid-word, mid-sentence, or mid-verse."""
    tail = RAW_FN_RE.sub("", prev_text).rstrip()
    tail = re.sub(r"(?:\s*\+\+\+\([^)]*\)\+\+\+)+\s*$", "", tail).rstrip()
    if not tail:
        return False
    # Mid-word hyphen wrap across page boundary (preserve '--' / visarga-colon introducers)
    if (
        len(tail) >= 2
        and tail.endswith("-")
        and not tail.endswith("--")
        and tail[-2] in "अआइईउऊऋॠऌएऐओऔकखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसह\u0900\u0901\u0902\u093e\u093f\u0940\u0941\u0942\u0943\u0944\u0947\u0948\u094b\u094c\u094d"
    ):
        return True
    last_ln = tail.splitlines()[-1].strip()
    if re.match(r"^(?:\*{1,2}.*\*{1,2}|#+|.*ऽ?ध्यायः[*।॥\s]*)$", last_ln):
        return False
    # Complete verse/sentence ending
    if re.search(r"(?:[।॥?\])\*!०-९0-9]|--|:-)\s*$", tail):
        # Single half-verse on a short line when next page completes the numbered verse
        if (
            not re.search(r"[।॥]{2}", last_ln)
            and last_ln.endswith("।")
            and len(last_ln) < 110
            and re.search(r"[।॥]{2}\s*[०-९]+", next_text.split("\n\n", 1)[0])
        ):
            return True
        return False
    return True


def _join_pages_with_breaks(
    pages: list[tuple[str, str]],
) -> tuple[str, list[tuple[str, int, int]]]:
    """Join page texts while tracking exact character spans per page."""
    chunks: list[str] = []
    spans: list[tuple[str, int, int]] = []
    pos = 0
    for idx, (pg, txt) in enumerate(pages):
        clean_t = txt.strip()
        if not clean_t:
            spans.append((pg, pos, pos))
            continue
        if chunks:
            sep = "\n" if _page_ends_mid_unit(chunks[-1], clean_t) else "\n\n"
            chunks.append(sep)
            pos += len(sep)
        start = pos
        chunks.append(clean_t)
        pos += len(clean_t)
        spans.append((pg, start, pos))
    return "".join(chunks), spans


def _strip_fn_with_map(text: str) -> tuple[str, list[int], list[int]]:
    """Strip [^...] tags and normalize ।।->॥, returning clean text + raw start & end offsets per char."""
    out_chars: list[str] = []
    char_to_raw: list[int] = []
    char_to_raw_end: list[int] = []
    i = 0
    n = len(text)
    while i < n:
        if text[i] == "[" and i + 1 < n and text[i + 1] == "^":
            end = text.find("]", i + 2)
            if end != -1 and "\n" not in text[i : end + 1] and not text[end + 1 : end + 2] == ":":
                i = end + 1
                continue
        if text[i : i + 2] == "।।":
            out_chars.append("॥")
            char_to_raw.append(i)
            char_to_raw_end.append(i + 2)
            i += 2
            continue
        out_chars.append(text[i])
        char_to_raw.append(i)
        char_to_raw_end.append(i + 1)
        i += 1
    return "".join(out_chars), char_to_raw, char_to_raw_end


_Q_SENTINEL = "\uE005"


def _mask_editorial_questions(text: str) -> str:
    """Mask editorial doubt '?' markers (/?, (?...), [?...], (॰कालः?)) during daṇḍa splitting."""
    t = text.replace("/?", "/" + _Q_SENTINEL)
    # Mask '?' inside short parenthetical/bracketed editorial notes <= 28 chars
    t = regex.sub(
        r"(\([^\)\n]{0,28})\?([^\(\n]{0,28}\))",
        lambda m: m.group(1) + _Q_SENTINEL + m.group(2),
        t,
    )
    t = regex.sub(
        r"(\[[^\]\n]{0,28})\?([^\[\n]{0,28}\])",
        lambda m: m.group(1) + _Q_SENTINEL + m.group(2),
        t,
    )
    # Handle unclosed '(?' or '[?' and '?' followed immediately by non-whitespace
    t = t.replace("(?", "(" + _Q_SENTINEL).replace("[?", "[" + _Q_SENTINEL)
    t = regex.sub(r"\?(?=[^\s\n।॥\"'\)\]])", _Q_SENTINEL, t)
    return t


def _unmask_editorial_questions(text: str) -> str:
    return text.replace(_Q_SENTINEL, "?")


def _is_colophon_block(text: str) -> bool:
    s = re.sub(r"\s+", " ", text).strip()
    return bool(
        re.search(r"इति\s+(?:श्री)?(?:भारतीये|महामाहेश्वर).*?(?:नाट्य[- ]?शास्त्रे|अध्याय|विवृतौ)|संपूर्णम्", s)
        and not re.search(r"॥\s*[०-९]+\s*(?:॥)?\s*$", s)
    )


def _is_backward_fragment(b: str) -> bool:
    """Return True for stray trailing sigils, +++(...)+++, lacunae, or closing 'इति ] N'."""
    s = re.sub(r"\s+", " ", b).strip()
    if not s or _is_colophon_block(s):
        return False
    # Never swallow a numbered heading/chapter title
    if re.search(r"ऽ?ध्यायः[*।॥\s]*$", s):
        return False
    no_anno = re.sub(r"\+\+\+\([^)]*\)\+\+\+", "", s).strip()
    if not no_anno:
        return True
    # Trailing closing marker like 'इति ।', 'इति ]', 'इति ] १३८', or short parenthetical '(वैशिकः)'
    if re.fullmatch(r"[\]\)]*\s*इति\s*[\]\)]?\s*[।॥]*\s*[०-९0-9a-zA-Z*]*\s*", no_anno):
        return True
    if re.fullmatch(r"\([^\s।॥\-]{2,20}\)", no_anno):
        return True
    # Lacks any >=2-char Devanagari letter/matra sequence (digits/sigils/punctuation/lacuna dots like 2a, 5a १७३, ९०*, ..:)
    if not re.search(r"[\u0904-\u094d\u0958-\u0963]{2,}", no_anno):
        return True
    return False


def _is_forward_fragment(b: str, nxt: str) -> bool:
    """Return True if b is an incomplete introducer/speaker label/unanswered question belonging with nxt."""
    s = re.sub(r"\s+", " ", b).strip()
    if not s or _is_colophon_block(s) or _is_colophon_block(nxt):
        return False
    if re.search(r"॥\s*[०-९]+\s*(?:॥)?\s*$", s):
        return False
    if re.search(r"ऽ?ध्यायः[*।॥\s]*$", s):
        return False

    lines = [ln.strip() for ln in b.splitlines() if ln.strip()]
    last_ln = lines[-1] if lines else s
    # Case 1: Short dash/colon lead-in (yathA--, atra shlokaH-, uchyate--, atha madhyamAnAm :-)
    last_trimmed = re.sub(r"[\)\]]+$", "", last_ln).rstrip()
    if (
        len(s) < 100
        and ".." not in last_trimmed
        and last_trimmed.endswith(("-", "--", ":-"))
        and not last_trimmed.endswith(("।-", "॥-"))
    ):
        return True
    # Already answered multi-line / multi-clause block stops here unless last line opens another quote/clause
    if "उच्यते" in s or s.count("।") >= 2:
        return False
    if "॥" in s or len(s) >= 160:
        return False

    # Case 2: Short bare introducer / speaker attribution / verse-intro formula
    if len(s) < 85:
        if re.fullmatch(r"(?:\(?यथा\)?|तत्र|तद्यथा|अथवा)(?:\s*[।॥:])?", s):
            return True
        if len(s.split()) <= 5 and re.fullmatch(
            r"[\[\(०-९0-9a-zA-Z]*(?:भरत|मुनय|ऋषय|देवा|ब्रह्मा?|सूत|नारद)[\s\u0900-\u097f]*(?:उवाच|ऊचुः|उचुः|आह)\s*[।॥:\-]*",
            s,
        ):
            return True
        if re.match(
            r"^[०-९0-9a-zA-Z]*(?:अत्र|तत्र|भवति\s+चात्र|भवन्ति\s+चात्र|तथा\s+चात्र|अपि\s+चात्र|श्लोका?श्चात्र).*?(?:श्लोक[ःौा]*|आर्य[ाेः]*|गाथ[ाेः]*)\s*(?:भव(?:ति|तः|न्ति))?\s*[।॥:\-]*$",
            s,
        ):
            return True

    # Case 3: Unanswered short prose question (ends in genuine '?', or atraha/ko dRSTAntaH/kasmAt/followed by uchyate)
    if last_ln.endswith("?"):
        return True
    if re.fullmatch(r"(?:कुतः|कस्मात्|कथम्|किम्)\s*[।?]*", s):
        return True
    if len(s) < 120 and s.count("।") <= 1 and re.match(r"^(?:उच्यते-|उच्यते–|उच्यते\s)", nxt.lstrip()):
        return True
    if re.match(
        r"^[०-९0-9a-zA-Z]*(?:अत्राह|तत्राह|को\s+दृष्टान्त|अथ|तत्र)\b",
        s,
    ) and (
        re.search(
            r"(?<![\u0900-\u0963\-])(?:कस्मात्|किम्|किं|कथम्|कथं|कः|का|कुतः|दृष्टान्तः)\s*[।?]?$",
            s,
        )
        or (s.startswith(("अत्राह", "तत्राह", "को दृष्टान्त")) and not re.search(r"(?:उच्यते|स्यात्|भवति|स्मृतम्|ज्ञेयम्)", s))
    ):
        return True
    return False


def _merge_fragment_blocks(blocks: list[str]) -> list[str]:
    """Attach trailing sigil/bracket fragments backward and introducers/questions forward."""
    # Pass 1: attach backward fragments cleanly onto the preceding block
    back_merged: list[str] = []
    for blk in blocks:
        s = blk.strip()
        if not s:
            continue
        if back_merged and _is_backward_fragment(s):
            sep = "" if s.startswith(("+++", "*")) else " "
            back_merged[-1] = back_merged[-1].rstrip() + sep + s
        elif _is_backward_fragment(s) and re.fullmatch(r"(?:\.\.:|…|\*|\+\+\+\(\)\+\+\+)+", s):
            # Drop leading orphan ellipsis/empty annotation before any real block in section
            continue
        else:
            back_merged.append(s)

    # Pass 2: attach forward introducers / speakers / unanswered questions cleanly onto the next block
    out: list[str] = []
    for blk in back_merged:
        if out and _is_forward_fragment(out[-1], blk):
            out[-1] = out[-1].rstrip() + "  \n" + blk.lstrip()
        else:
            out.append(blk)
    return out


def _segment_paragraph_text(
    para: str, use_local_hyphenator: bool = True
) -> list[str]:
    """Segment a clean paragraph into sense units using block_splitter."""
    masked = _mask_editorial_questions(para)
    raw_segs = block_splitter.split_into_danda_segments(masked)
    segs = [_unmask_editorial_questions(s) for s in raw_segs]
    if not segs:
        return []
    # Reattach trailing sigils/+++(...)+++/bracket endings split off from ॥ N before chunking
    clean_segs: list[str] = []
    for s in segs:
        if clean_segs and re.search(r"॥\s*[०-९]+[^\n]*$", clean_segs[-1]):
            m_lead_anno = re.match(r"^((?:\+\+\+\([^)]*\)\+\+\+\s*)+)([\s\S]+)$", s)
            if m_lead_anno:
                clean_segs[-1] = clean_segs[-1].rstrip() + m_lead_anno.group(1).strip()
                s = m_lead_anno.group(2).strip()
        if clean_segs and _is_backward_fragment(s):
            sep = "" if s.startswith(("+++", "*")) else " "
            clean_segs[-1] = clean_segs[-1].rstrip() + sep + s
        else:
            clean_segs.append(s)
    if len(clean_segs) == 1:
        return clean_segs
    # Flush chunks cleanly after numbered verses
    chunks: list[list[str]] = [[]]
    for idx, seg in enumerate(clean_segs):
        chunks[-1].append(seg)
        if re.search(r"॥\s*[०-९]+[^\n]*$", seg) and idx < len(clean_segs) - 1:
            chunks.append([])
    out: list[str] = []
    for ch in chunks:
        if not ch:
            continue
        out.extend(block_splitter.group_sense_unit_blocks(ch, use_local_hyphenator=use_local_hyphenator))
    return _merge_fragment_blocks([b for b in out if b.strip()])


@dataclasses.dataclass
class MulaCluster:
    vp_body: str
    mula_body: str
    page_nums: list[str]
    verse_num: Optional[int]
    is_colophon: bool = False
    is_appendix: bool = False
    section_heading: Optional[str] = None


def _extract_preamble_and_sections(
    full_mula: str, page_spans: list[tuple[str, int, int]]
) -> tuple[str, list[tuple[int, int, bool, Optional[str]]]]:
    """Split optional top title preamble and optional appendix (e.g. भिन्नपाठक्रमः).

    Returns (preamble_text, [(section_start, section_end, is_appendix, heading), ...]).
    """
    lines = full_mula.split("\n")
    # Identify short leading title lines before the first verse/prose paragraph with dandas/verse nums
    pos = 0
    preamble_end = 0
    i = 0
    while i < len(lines) and i < 14:
        ln = lines[i].strip()
        line_len_with_nl = len(lines[i]) + (1 if i < len(lines) - 1 else 0)
        if not ln:
            pos += line_len_with_nl
            preamble_end = pos
            i += 1
            continue
        is_title = (
            len(ln) < 90
            and "[^" not in ln
            and not re.search(r"[।॥]\s*[०-९]+", ln)
            and (
                ln.strip("*।॥ ") in ("श्रीः", "श्रीरस्तु", "भरतमुनिप्रणीतं", "श्रीगणपतये नमः")
                or re.match(r"^\*{0,2}(?:नाट्यशास्त्रम्|नाटयशास्त्रम्|अथ\s+\S+ध्यायः|अनुबन्धः|भिन्नपाठक्रम|.*प्रकरणम्|.*मुनिप्रणीत|श्रीरस्तु|श्रीगणपतये)", ln)
                or re.match(r"^\*{0,2}[०-९\u0900-\u097f\s\-]{2,40}ऽ?ध्यायः\*{0,2}[*+0-9a-zA-Z]*\s*।?\s*\*{0,2}$", ln)
                or (len(ln) <= 45 and re.match(r"^\*{0,2}[\(\)अ-ह\u0900-\u0963\s\-\*।॥]+$", ln) and not re.search(r"[।॥]", ln[:-3]) and ("(" in ln or ln.strip("*।॥ ") == ""))
            )
        )
        if is_title:
            pos += line_len_with_nl
            preamble_end = pos
            i += 1
        else:
            break

    preamble = full_mula[:preamble_end].strip()
    rest_start = preamble_end

    # Detect explicit भिन्नपाठक्रमः / appendix heading (only if appearing AFTER substantial main body!)
    m_bp = regex.search(
        r"(?:^|\n)((?:एकोनत्रिंशोऽध्यायः\s*।\s*\n+)?\*{0,3}(?:भ\s+म\s+मातृका)?[^\n]*भिन्नपाठक्रम[^\n]*(?:\n[^\n]*ध्याय[^\n]*)?)",
        full_mula[rest_start:],
    )
    if not m_bp or m_bp.start() < 500:
        return preamble, [(rest_start, len(full_mula), False, None)]

    split_off = rest_start + m_bp.start()
    app_heading = re.sub(r"\*+", "", m_bp.group(1)).strip()
    app_heading = re.sub(r"(\S+?)(\d+)(?=\s*।?\s*$)", r"\1", app_heading).strip()
    app_heading = re.sub(r"\s*\n+\s*", " — ", app_heading)
    app_body_start = rest_start + m_bp.end()
    sections = []
    if split_off > rest_start:
        sections.append((rest_start, split_off, False, None))
    if app_body_start < len(full_mula):
        sections.append((app_body_start, len(full_mula), True, f"## {app_heading}"))
    return preamble, sections


def build_mula_clusters(
    mula_pages: list[tuple[str, str]],
    mula_defs: dict[str, str],
    mula_unmatched: list[tuple[str, str, str]],
    use_local_hyphenator: bool = True,
) -> tuple[str, list[MulaCluster]]:
    """Segment Mūlam pages into paired विश्वास-प्रस्तुतिः + verbatim मूलम् clusters."""
    full_mula, page_spans = _join_pages_with_breaks(mula_pages)
    preamble, sections = _extract_preamble_and_sections(full_mula, page_spans)

    def _pages_for_span(s_off: int, e_off: int) -> list[str]:
        pgs = [pg for pg, ps, pe in page_spans if pe > ps and pe > s_off and ps < e_off]
        if not pgs:
            # Find nearest non-empty page containing s_off
            for pg, ps, pe in page_spans:
                if pe > ps and s_off <= pe:
                    pgs = [pg]
                    break
        return pgs or [page_spans[0][0] if page_spans else "000"]

    raw_clusters: list[MulaCluster] = []
    for sec_start, sec_end, is_app, sec_head in sections:
        sec_text = full_mula[sec_start:sec_end].strip()
        if not sec_text:
            continue
        sec_base = sec_start + (full_mula[sec_start:sec_end].find(sec_text))
        clean_sec, char_to_raw, char_to_raw_end = _strip_fn_with_map(sec_text)
        # Re-normalize paragraphs: keep explicit \n\n unless splitting half-verse
        raw_paras = re.split(r"\n{2,}", clean_sec)
        merged_paras: list[str] = []
        for p in raw_paras:
            ps = p.strip()
            if not ps:
                continue
            # Merge with previous ONLY if prev is a single 1-line/2-pada half-verse (ends with single ।,
            # short <=110 chars, and current looks like closing half ending in ॥ N)
            if (
                merged_paras
                and len(merged_paras[-1]) < 120
                and merged_paras[-1].count("।") <= 2
                and not re.search(r"॥\s*[०-९]+", merged_paras[-1])
                and merged_paras[-1].rstrip().endswith("।")
                and re.search(r"॥\s*[०-९]+", ps)
                and len(ps) < 160
            ):
                merged_paras[-1] = merged_paras[-1].rstrip() + "  \n" + ps
            else:
                merged_paras.append(ps)

        clean_blocks: list[str] = []
        for p in merged_paras:
            clean_blocks.extend(_segment_paragraph_text(p, use_local_hyphenator=use_local_hyphenator))
        clean_blocks = _merge_fragment_blocks(clean_blocks)

        # Map each clean_block strictly onto clean_sec offsets, then back to sec_text verbatim
        clean_cursor = 0
        prev_raw_end = sec_base
        first_in_sec = True
        for b_idx, blk in enumerate(clean_blocks):
            # Match non-whitespace tokens sequentially from clean_cursor
            tokens = blk.split()
            if not tokens:
                continue
            tok_starts: list[int] = []
            tok_ends: list[int] = []
            cur = clean_cursor
            ok = True
            for tok in tokens:
                found = clean_sec.find(tok, cur)
                if found == -1:
                    found = clean_sec.find(tok.rstrip("।॥"), cur)
                if found == -1:
                    ok = False
                    break
                tok_starts.append(found)
                tok_ends.append(found + len(tok))
                cur = found + len(tok)
            if not ok or not tok_starts:
                # Fallback: recover span between clean_cursor and start of next matching block
                nxt_c_s = len(clean_sec)
                for n_blk in clean_blocks[b_idx + 1 :]:
                    n_toks = n_blk.split()
                    if n_toks:
                        nf = clean_sec.find(n_toks[0], clean_cursor)
                        if nf != -1:
                            nxt_c_s = nf
                            break
                c_s = clean_cursor
                c_e = nxt_c_s
                if c_e <= c_s:
                    continue
            else:
                c_s, c_e = tok_starts[0], tok_ends[-1]
            clean_cursor = c_e

            # Preserve ALL leading [^id] markers (or gap text) between prev_raw_end and c_s!
            r_s = prev_raw_end
            char_s_raw = sec_base + char_to_raw[min(c_s, len(char_to_raw) - 1)]
            while r_s < char_s_raw and full_mula[r_s] in " \t\n\r":
                r_s += 1
            # Include any footnote ref immediately trailing c_e
            r_e_rel = char_to_raw_end[min(c_e - 1, len(char_to_raw_end) - 1)]
            while r_e_rel < len(sec_text):
                m_trail = RAW_FN_RE.match(sec_text, r_e_rel)
                if m_trail:
                    r_e_rel = m_trail.end()
                else:
                    break
            # If this is the very last block in section and only [^...] / whitespace remains at EOF, attach it too!
            if b_idx == len(clean_blocks) - 1 and r_e_rel < len(sec_text):
                tail_s = sec_text[r_e_rel:].strip()
                if tail_s and not re.sub(r"\[\^[^\]]+\]", "", tail_s).strip(" \t\n।॥"):
                    r_e_rel = len(sec_text)
            r_e = sec_base + r_e_rel
            prev_raw_end = r_e
            raw_mula_piece = full_mula[r_s:r_e].strip()
            # Ensure clean two-space line endings on internal line breaks for markdown
            raw_mula_lines = [
                ln.rstrip() + "  " if idx < raw_mula_piece.count("\n") else ln.rstrip()
                for idx, ln in enumerate(raw_mula_piece.splitlines())
            ]
            mula_verbatim = "\n".join(raw_mula_lines).strip()

            # Build hyphenated VP block without footnote refs (healing cross-line/page word wraps)
            vp_src = re.sub(r"([\u0900-\u0963])-\n([\u0900-\u0963])", r"\1\2", blk.strip())
            is_col = bool(
                re.search(r"इति\s+भारतीये\s+नाट्यशास्त्रे|समाप्तोऽध्यायः|संपूर्णम्|समाप्ता?\s*$", vp_src)
                and not re.search(r"॥\s*[०-९]+\s*(?:॥)?\s*$", vp_src)
            )
            # Hyphenate संस्कृत VP cleanly
            vp_hyph = (
                hyphenator.hyphene(vp_src, clause_newlines=True)
                if use_local_hyphenator
                else vp_src
            )
            # Format trailing dandas cleanly
            vp_hyph = "\n".join(
                ln.rstrip() + "  " if idx < vp_hyph.count("\n") else ln.rstrip()
                for idx, ln in enumerate(vp_hyph.splitlines())
            ).strip()

            # Attach footnote definitions to mula_verbatim
            used_fn_ids = RAW_FN_RE.findall(mula_verbatim)
            if used_fn_ids:
                mula_with_defs = fn_helper.define_footnotes_near_use(
                    mula_verbatim + "\n\n" + "\n\n".join(
                        f"[^{fid}]: {mula_defs[fid]}"
                        for fid in dict.fromkeys(used_fn_ids)
                        if fid in mula_defs
                    ),
                    preserve_ids=True,
                )
            else:
                mula_with_defs = mula_verbatim

            vnum_m = re.search(r"॥\s*([०-९]+)\s*(?:॥)?\s*$", vp_src)
            v_num = dev_to_int(vnum_m.group(1)) if vnum_m else None

            raw_clusters.append(
                MulaCluster(
                    vp_body=vp_hyph,
                    mula_body=mula_with_defs,
                    page_nums=_pages_for_span(r_s, r_e),
                    verse_num=v_num,
                    is_colophon=is_col,
                    is_appendix=is_app,
                    section_heading=sec_head if first_in_sec else None,
                )
            )
            first_in_sec = False

    # Distribute truly unanchored (मू) notes onto the matching page's MūlaCluster
    if mula_unmatched:
        pg_to_clusters: dict[str, list[int]] = {}
        for idx, cl in enumerate(raw_clusters):
            for pg in cl.page_nums:
                pg_to_clusters.setdefault(pg, []).append(idx)
        for pg, orig_k, body in mula_unmatched:
            cands = pg_to_clusters.get(pg, [])
            if not cands:
                # Fallback: closest earlier or later cluster
                cands = [len(raw_clusters) - 1] if raw_clusters else []
            if not cands:
                continue
            target_idx = cands[0]
            # Try pratika bold word match against clean core of candidates
            prat = re.findall(r"([क-ह][क-ह\u0900-\u0963]{2,})", body)
            if prat:
                for ci in cands:
                    if any(w in raw_clusters[ci].vp_body.replace("-", "") for w in prat[:3]):
                        target_idx = ci
                        break
            raw_clusters[target_idx].mula_body = (
                raw_clusters[target_idx].mula_body.rstrip()
                + f"\n\n> **पाठान्तरम् (पु. {pg}, {orig_k})**: {body.strip()}"
            )

    return preamble, raw_clusters


# ---------------------------------------------------------------------------
# Stage 4: Abhinavabharati Healing & Alignment
# ---------------------------------------------------------------------------


def _normalize_abh_preserving_fns(text: str) -> str:
    """Join OCR mid-word line-wrap hyphens and normalize Abh prose while preserving [^id] carets."""
    # Heal broken mid-word hyphens across newlines (preserve '--' em-dashes!)
    text = re.sub(r"([\u0900-\u0963])-\n([\u0900-\u0963])", r"\1\2", text)
    masked = mask_footnotes(text)
    normed = interleave_helper.normalize_bhashya_prose(
        masked, resolve_editorial_suggestions=True
    )
    return unmask_footnotes(normed)


def _safe_split_abh_segments(healed_text: str) -> list[str]:
    """Split Abh cleanly without letting an unclosed OCR quote trap >2 paragraphs."""
    raw_paras = [p.strip() for p in re.split(r"\n{2,}", healed_text) if p.strip()]
    if not raw_paras:
        return []
    # Bound quote-balanced groups across at most 2 consecutive paragraphs or 2200 chars
    bounded_chunks: list[str] = []
    cur: list[str] = []
    for p in raw_paras:
        cur.append(p)
        joined = "\n\n".join(cur)
        dq_even = (joined.count('"') % 2 == 0)
        if dq_even or len(cur) >= 2 or len(joined) > 2000:
            bounded_chunks.append(joined)
            cur = []
    if cur:
        bounded_chunks.append("\n\n".join(cur))

    segs: list[str] = []
    for chunk in bounded_chunks:
        sub = interleave_helper.split_quote_safe_segments(chunk)
        for s in sub:
            s_c = s.strip()
            if s_c:
                segs.append(s_c)
    return segs


def align_abh_to_clusters(
    abh_pages: list[tuple[str, str]],
    clusters: list[MulaCluster],
    abh_defs: dict[str, str],
    abh_unmatched: list[tuple[str, str, str]],
) -> tuple[Optional[str], list[Optional[str]]]:
    """Heal Abh across pages and align segments onto non-appendix MulaClusters.

    Returns (avatarika_body_or_None, list_per_cluster_abh_body_or_None).
    """
    n_c = len(clusters)
    per_cluster_abh: list[Optional[str]] = [None] * n_c
    if not abh_pages or not clusters:
        return None, per_cluster_abh

    main_indices = [i for i, c in enumerate(clusters) if not c.is_appendix]
    if not main_indices:
        return None, per_cluster_abh
    main_cores = [
        re.sub(r"\[\^[^\]]+\]", "", clusters[i].vp_body.replace("-", ""))
        for i in main_indices
    ]

    # Identify pages that contain Mūlam clusters so pure-Abh <pb> markers can be kept cleanly in Abh
    mula_pb_set = {pg for cl in clusters for pg in cl.page_nums if pg != "000"}

    # Normalize each Abh page slightly & track pure-Abh <pb n="..."/> tags per segment
    # First heal broken words across page joins using unique page markers
    pg_marker_re = re.compile(r"\uE010PB:([^\uE011]+)\uE011")
    joined_pieces: list[str] = []
    abh_spans: list[tuple[str, int, int]] = []
    pos = 0
    for idx, (pg, txt) in enumerate(abh_pages):
        clean_t = txt.strip()
        if not clean_t:
            abh_spans.append((pg, pos, pos))
            continue
        if joined_pieces:
            # Join cleanly if prev ends in Devanagari single hyphen without em-dash
            prev_last = joined_pieces[-1]
            if prev_last.endswith("-") and not prev_last.endswith("--") and re.match(r"^[\u0900-\u0963]", clean_t):
                joined_pieces[-1] = prev_last[:-1]
                sep = f"\uE010PB:{pg}\uE011"
            else:
                sep = f"\n\n\uE010PB:{pg}\uE011\n\n"
            joined_pieces.append(sep)
            pos += len(sep)
        elif pg != "000":
            prefix = f"\uE010PB:{pg}\uE011\n\n"
            joined_pieces.append(prefix)
            pos += len(prefix)
        start = pos
        joined_pieces.append(clean_t)
        pos += len(clean_t)
        abh_spans.append((pg, start, pos))

    raw_abh_marked = "".join(joined_pieces)
    healed = _normalize_abh_preserving_fns(raw_abh_marked)
    segs_raw = _safe_split_abh_segments(healed)
    if not segs_raw:
        return None, per_cluster_abh

    # Separate pure-Abh <pb> tags cleanly per segment & determine owning GOS page
    segs: list[str] = []
    seg_pages: list[str] = []
    cur_pg = abh_pages[0][0]
    for s in segs_raw:
        found_pbs = pg_marker_re.findall(s)
        # Emit <pb n="pg"/> inline ONLY for pure-Abh pages (not present in Mūlam clusters!)
        def _repl_pb(mm):
            pg_val = mm.group(1)
            if pg_val != "000" and pg_val not in mula_pb_set:
                return f'<pb n="{pg_val}"/>\n\n'
            return ""
        s_clean = pg_marker_re.sub(_repl_pb, s).strip()
        s_clean = re.sub(r"\n{3,}", "\n\n", s_clean)
        if not s_clean:
            if found_pbs:
                cur_pg = found_pbs[-1]
            continue
        if found_pbs:
            cur_pg = found_pbs[-1]
        segs.append(s_clean)
        seg_pages.append(cur_pg)

    if not segs:
        return None, per_cluster_abh

    core0_words = set(re.findall(r"[\u0900-\u097f]{3,}", main_cores[0]))
    core0_words -= {"अथ", "तथा", "चैव", "इति", "तत्र", "नाम", "एव", "समासेन", "प्रवक्ष्यामि", "प्रोक्तम्"}

    clean_segs_for_align = [
        re.sub(r'<pb n="[^"]+"/>', "", re.sub(r"\[\^[^\]]+\]", "", s)).strip()
        for s in segs
    ]

    # Separate leading Mangala / pre-verse-1 avatārikā segments cleanly BEFORE running commentary DP!
    # Look in first <=14 segments for where commentary on verse 1 (or core0 words / '**' after Mangala) begins
    av_cut = 0
    for si in range(min(14, len(clean_segs_for_align))):
        sc = clean_segs_for_align[si]
        has_c0 = any(w in sc for w in core0_words)
        is_chapter_intro = bool(
            re.search(r"(?:अभिनवभारती|विवृतिः|भरतमुनि|माहेश्वराभिनव|संक्षिप्तवृत्ति)", sc)
            or re.search(r"^\*{0,2}[१-६]+\s*॥", sc)
            or re.search(r"॥\s*[१-६]\s*॥\s*$", sc)
        )
        if has_c0 and not is_chapter_intro:
            break
        # Stop at first bold pratīka of >=4 Sanskrit chars if it matches core0
        bolds = re.findall(r"\*\*([^*]+)\*\*", sc)
        if bolds and any(any(w in b or b[:4] in main_cores[0] for w in core0_words) for b in bolds if len(b) >= 4):
            break
        if si == 0 or is_chapter_intro or not bolds:
            av_cut = si + 1
        else:
            break

    # Safety: never classify more than first page's intro as avatārikā, or whole file!
    if av_cut >= len(segs) or (av_cut > 0 and len("".join(segs[:av_cut])) > 4500):
        av_cut = 0

    avatarika_segs = segs[:av_cut]
    tika_segs = segs[av_cut:]
    clean_tika_segs = clean_segs_for_align[av_cut:]

    # Align remaining tika_segs cleanly with confident '॥ N ॥' anchors across large chapters
    n_s = len(tika_segs)
    n_m = len(main_cores)
    core_segs: dict[int, list[str]] = {}
    if n_s > 0:
        if n_m * n_s <= 45_000:
            res = interleave_aligner.align_commentary_segments(
                main_cores, clean_tika_segs, is_sarvash_tikah=True
            )
            assignments = res["assignments"]
        else:
            verse_to_core: dict[int, int] = {}
            for ci in range(n_m):
                vn = clusters[main_indices[ci]].verse_num
                if vn is not None and vn not in verse_to_core:
                    verse_to_core[vn] = ci
            anchors: list[tuple[int, int]] = [(0, 0)]
            last_c = 0
            last_s = 0
            for si, sg in enumerate(clean_tika_segs):
                if si - last_s < 4:
                    continue
                vm = re.search(
                    r"॥\s*([०-९]{1,3})\s*(?:[-—–]\s*[०-९]{1,3}\s*)?॥\s*$",
                    sg.strip(),
                )
                if vm:
                    vn = dev_to_int(vm.group(1))
                    if vn and vn in verse_to_core:
                        ci = verse_to_core[vn]
                        if ci > last_c + 2:
                            anchors.append((si, ci))
                            last_s = si
                            last_c = ci
            anchors.append((n_s, n_m))
            assignments = []
            chunk_anchors: list[tuple[int, int]] = [anchors[0]]
            for s_pos, c_pos in anchors[1:-1]:
                if c_pos - chunk_anchors[-1][1] >= 30:
                    chunk_anchors.append((s_pos, c_pos))
            chunk_anchors.append(anchors[-1])

            for ai in range(len(chunk_anchors) - 1):
                s0, c0 = chunk_anchors[ai]
                s1, c1 = chunk_anchors[ai + 1]
                pad_hi = min(n_m, c1 + 8) if ai < len(chunk_anchors) - 2 else n_m
                sub_cores = main_cores[c0:pad_hi]
                sub_segs = clean_tika_segs[s0:s1]
                if not sub_cores or not sub_segs:
                    continue
                sub_res = interleave_aligner.align_commentary_segments(
                    sub_cores, sub_segs, is_sarvash_tikah=True
                )
                for item in sub_res["assignments"]:
                    assignments.append(
                        {
                            "seg": s0 + item["seg"],
                            "core": c0 + item["core"],
                            "role": item.get("role", "tika"),
                        }
                    )

        for item in assignments:
            si = item["seg"]
            ci = min(max(0, item["core"]), n_m - 1)
            role = item.get("role", "tika")
            if ci == 0 and role == "avatarika" and not core_segs:
                avatarika_segs.append(tika_segs[si])
            else:
                core_segs.setdefault(ci, []).append(tika_segs[si])

    # Attach unmatched Abh notes proportionally / by pratika across assigned segments
    if abh_unmatched and core_segs:
        pg_idx_map = {pg: idx for idx, (pg, _, _) in enumerate(abh_spans)}
        total_abh_pgs = max(1, len(abh_spans))
        sorted_c = sorted(core_segs.keys())
        for pg, orig_k, body in abh_unmatched:
            p_pos = pg_idx_map.get(pg, total_abh_pgs - 1)
            target_c = sorted_c[
                min(len(sorted_c) - 1, int(p_pos / total_abh_pgs * len(sorted_c)))
            ]
            prat = re.findall(r"([क-ह][क-ह\u0900-\u0963]{2,})", body)
            if prat:
                for ci in sorted_c:
                    if abs(ci - target_c) <= 8:
                        joined_ci = " ".join(core_segs[ci])
                        if any(w in joined_ci for w in prat[:2]):
                            target_c = ci
                            break
            core_segs[target_c].append(
                f"> **पाठान्तरम् (व्या, पु. {pg}, {orig_k})**: {body.strip()}"
            )

    def _bind_abh_block(seg_list: list[str]) -> Optional[str]:
        raw = "\n\n".join(s.strip() for s in seg_list if s.strip()).strip()
        if not raw:
            return None
        used = RAW_FN_RE.findall(raw)
        if used:
            defs_str = "\n\n".join(
                f"[^{fid}]: {abh_defs[fid]}"
                for fid in dict.fromkeys(used)
                if fid in abh_defs
            )
            if defs_str:
                raw = fn_helper.define_footnotes_near_use(
                    raw + "\n\n" + defs_str, preserve_ids=True
                )
        return raw

    av_body = _bind_abh_block(avatarika_segs) if avatarika_segs else None
    for mi, orig_idx in enumerate(main_indices):
        if mi in core_segs:
            per_cluster_abh[orig_idx] = _bind_abh_block(core_segs[mi])

    return av_body, per_cluster_abh


# ---------------------------------------------------------------------------
# Stage 5: Manomohan Ghosh Parsing, Mapping & Alignment
# ---------------------------------------------------------------------------


@dataclasses.dataclass
class MGItem:
    v_start: Optional[int]
    v_end: Optional[int]
    text: str
    fn_defs: dict[str, str]


def parse_mg_file(mg_num: str, mg_dir: Path = MG_DIR) -> list[MGItem]:
    """Parse one manamohanAnuvAdaH/<NN>.md file into clean sequential MGItems with bound footnotes."""
    p = mg_dir / f"{mg_num}.md"
    if not p.exists():
        return []
    raw = p.read_text().replace("\r\n", "\n")
    _, body = extract_frontmatter(raw)

    # First pass: split paragraphs/lines separating inline blocks from footnote defs
    lines = body.splitlines()
    blocks: list[tuple[str, list[str]]] = []  # ('body'|'def', lines)
    cur_kind: Optional[str] = None
    cur_lines: list[str] = []

    def _flush():
        nonlocal cur_kind, cur_lines
        if cur_kind and any(x.strip() for x in cur_lines):
            blocks.append((cur_kind, cur_lines))
        cur_kind = None
        cur_lines = []

    def_hdr_re = re.compile(r"^\[\^([^\]]+)\]:\s*(.*)$")
    for ln in lines:
        s = ln.strip()
        m_def = def_hdr_re.match(ln)
        if m_def:
            _flush()
            cur_kind = "def"
            cur_lines = [ln]
            continue
        if cur_kind == "def":
            if s == "" or ln.startswith("    ") or ln.startswith("\t") or s.startswith(">"):
                cur_lines.append(ln)
                continue
            # Also treat orphaned lower-case / citation continuations right before EOF
            if not re.match(r"^(?:#|\d+(?:\\)?\.|\d+[-–]\d+(?:\\)?\.|\*Tr\*)", s) and s[0].islower():
                cur_lines.append(ln)
                continue
            _flush()

        if s == "":
            if cur_lines:
                _flush()
            continue
        if cur_kind != "body":
            _flush()
            cur_kind = "body"
        cur_lines.append(ln)
    _flush()

    # Build footnote lookup scoped monotonically so duplicate keys (like 19.md fn 8)
    # bind to the nearest preceding block that referenced them, with global fallback.
    norm_key = lambda k: k[2:] if k.startswith("mg") else k
    body_blocks: list[tuple[str, list[str]]] = []  # (text, ref_keys_in_order)
    all_defs_by_norm: dict[str, list[tuple[int, str]]] = {}
    def_positions: list[tuple[int, str, str]] = []  # (body_idx_after, norm_k, def_body)

    for kind, b_lines in blocks:
        txt = "\n".join(b_lines).strip()
        if kind == "body":
            # Skip standalone markdown section headings as standalone MGItems,
            # though keep prose / verse items!
            if txt.startswith("#"):
                continue
            refs_here = [norm_key(r) for r in RAW_FN_RE.findall(txt)]
            body_blocks.append((txt, refs_here))
        else:
            m = def_hdr_re.match(b_lines[0])
            raw_k = m.group(1)
            nk = norm_key(raw_k)
            rest = [m.group(2)] + [x.rstrip() for x in b_lines[1:]]
            def_body = "\n".join(rest).strip()
            b_idx = len(body_blocks) - 1
            def_positions.append((b_idx, nk, def_body))
            all_defs_by_norm.setdefault(nk, []).append((b_idx, def_body))

    # Special fix for 28.md tail continuation placed after ## *The Ṣāḍjī*
    # Assign each def cleanly to matching body_block
    block_defs: list[dict[str, str]] = [{} for _ in body_blocks]
    used_def_indices: set[int] = set()
    # Map norm_k at body_idx -> nearest def_pos at >= body_idx or global fallback
    for bi, (btxt, brefs) in enumerate(body_blocks):
        seen: set[str] = set()
        for nk in brefs:
            if nk in seen:
                continue
            seen.add(nk)
            cands = all_defs_by_norm.get(nk, [])
            if not cands:
                continue
            # Prefer nearest def after or on this block that isn't consumed
            best_pos, best_body = min(
                cands,
                key=lambda item: (0 if item[0] >= bi else 1, abs(item[0] - bi)),
            )
            block_defs[bi][nk] = best_body

    # Group non-numbered continuation paragraphs (e.g. *Tr*. / Ex. / prose continuations)
    # onto the preceding numbered item
    items: list[MGItem] = []
    num_re = re.compile(r"^(\d+)(?:[-–](\d+))?\\?\.\s*(.*)$", re.S)
    seq_id = 0
    for bi, (btxt, _) in enumerate(body_blocks):
        m = num_re.match(btxt)
        v_s = int(m.group(1)) if m else None
        v_e = int(m.group(2)) if (m and m.group(2)) else v_s

        # Canonicalize all [^mgN] / [^N] inside btxt to globally unique [^mg{ch}_{seq}_{nk}]
        def _canon_block(txt: str, fdefs: dict[str, str]) -> tuple[str, dict[str, str]]:
            nonlocal seq_id
            local_map: dict[str, str] = {}
            out_defs: dict[str, str] = {}

            def _sub(mm):
                nonlocal seq_id
                nk = norm_key(mm.group(1))
                if nk not in local_map:
                    if nk in fdefs:
                        seq_id += 1
                        new_id = f"mg{mg_num}_{nk}_{seq_id}"
                        local_map[nk] = new_id
                        out_defs[new_id] = fdefs[nk]
                    else:
                        return ""  # strip dangling unmatched ref if def absent
                return f"[^{local_map[nk]}]"

            new_t = RAW_FN_RE.sub(_sub, txt)
            return new_t, out_defs

        clean_t, clean_d = _canon_block(btxt, block_defs[bi])
        if m is not None or not items:
            items.append(MGItem(v_start=v_s, v_end=v_e, text=clean_t, fn_defs=clean_d))
        else:
            # Attach continuation paragraph (*Tr*, Ex, following prose) to previous MGItem
            items[-1].text = items[-1].text.rstrip() + "\n\n" + clean_t
            items[-1].fn_defs.update(clean_d)
    return items


def get_mg_items_for_chapter(
    filename: str, mg_dir: Path = MG_DIR
) -> tuple[list[MGItem], str]:
    """Return ordered MGItems for a sarva-prastutiH filename using the exact chapter map.

    Returns (items, mode) where mode in {'normal', 'ch16_0', 'unmapped'}.
    """
    m = re.match(r"^(\d+)(?:_(\d+))?_", filename)
    if not m:
        return [], "unmapped"
    ch = int(m.group(1))
    sub = int(m.group(2)) if m.group(2) else 0

    if 1 <= ch <= 8:
        return parse_mg_file(f"{ch:02d}", mg_dir=mg_dir), "normal"
    if ch == 9:
        it9 = parse_mg_file("09", mg_dir=mg_dir)
        it10 = parse_mg_file("10", mg_dir=mg_dir)
        off = max((it.v_end or 0) for it in it9) if it9 else 210
        for it in it10:
            if it.v_start is not None:
                it.v_start += off
            if it.v_end is not None:
                it.v_end += off
        return it9 + it10, "normal"
    if 10 <= ch <= 15:
        return parse_mg_file(f"{ch + 1:02d}", mg_dir=mg_dir), "normal"
    if ch == 16:
        it17 = parse_mg_file("17", mg_dir=mg_dir)
        if sub == 1:
            return [it for it in it17 if (it.v_start or 0) <= 42], "normal"
        # 16_0: vv 1..42 are Anustubh lakshanas (re-order/cognate match against 16_0 Upajati),
        # while >=43 map 1:1 to 16_0 vv >=40!
        return it17, "ch16_0"
    if ch == 17:
        it18 = parse_mg_file("18", mg_dir=mg_dir)
        it19 = parse_mg_file("19", mg_dir=mg_dir)
        off = max((it.v_end or 0) for it in it18) if it18 else 61
        for it in it19:
            if it.v_start is not None:
                it.v_start += off
            if it.v_end is not None:
                it.v_end += off
        return it18 + it19, "normal"
    if 18 <= ch <= 23:
        return parse_mg_file(f"{ch + 2:02d}", mg_dir=mg_dir), "normal"
    if ch == 24:
        return parse_mg_file("34", mg_dir=mg_dir), "normal"
    if ch == 25:
        return parse_mg_file("26", mg_dir=mg_dir), "normal"
    if ch == 26:
        it35 = parse_mg_file("35", mg_dir=mg_dir)
        slice_26 = [it for it in it35 if it.v_start is not None and 22 <= it.v_start <= 56]
        for it in slice_26:
            it.v_start = it.v_start - 21
            it.v_end = (it.v_end - 21) if it.v_end else it.v_start
        return slice_26, "normal"
    if 27 <= ch <= 31:
        return parse_mg_file(f"{ch:02d}", mg_dir=mg_dir), "normal"
    if ch == 32:
        it32 = parse_mg_file("32", mg_dir=mg_dir)
        return [it for it in it32 if (it.v_start or 0) <= 493], "normal"
    if ch == 33:
        it32 = parse_mg_file("32", mg_dir=mg_dir)
        slice_33 = [it for it in it32 if it.v_start is not None and it.v_start >= 494]
        for it in slice_33:
            it.v_start -= 493
            it.v_end = (it.v_end - 493) if it.v_end else it.v_start
        return slice_33, "normal"
    if ch == 34:
        return parse_mg_file("33", mg_dir=mg_dir), "normal"
    if ch == 35:
        it35 = parse_mg_file("35", mg_dir=mg_dir)
        part_a = [it for it in it35 if (it.v_start or 0) <= 21]
        part_b = [it for it in it35 if (it.v_start or 0) >= 57]
        for it in part_b:
            it.v_start -= 35
            it.v_end = (it.v_end - 35) if it.v_end else it.v_start
        return part_a + part_b, "normal"
    if ch == 36:
        it36 = parse_mg_file("36", mg_dir=mg_dir)
        return [it for it in it36 if (it.v_start or 0) <= 51], "normal"
    if ch == 37:
        it36 = parse_mg_file("36", mg_dir=mg_dir)
        slice_37 = [it for it in it36 if (it.v_start or 0) >= 52]
        for it in slice_37:
            it.v_start -= 51
            it.v_end = (it.v_end - 51) if it.v_end else it.v_start
        return slice_37, "normal"
    return [], "unmapped"


ENG_STOP_4 = {
    "that", "this", "with", "from", "will", "have", "they", "which", "when", "been",
    "then", "also", "were", "said", "does", "what", "into", "some", "their", "upon",
    "more", "than", "should", "shall", "would", "there", "these", "those", "such",
    "only", "about", "after", "before", "being", "called", "known", "between",
}


def _san_eng_similarity(san_text: str, eng_text: str) -> float:
    """Quick transliterated technical-term overlap score between Sanskrit & English."""
    san_clean = re.sub(r"\[\^[^\]]+\]", "", san_text.replace("-", ""))
    iast = sanscript.transliterate(san_clean, sanscript.DEVANAGARI, sanscript.IAST).lower()
    fold = str.maketrans("āīūṛṝḷḹēōṃḥṅñṭḍṇśṣ", "aiurrlleomhnntdnss")
    iast_f = iast.translate(fold)
    eng_f = eng_text.lower().translate(fold)
    sw = {w[:4] for w in re.findall(r"[a-z]{4,}", iast_f)}
    ew = {w[:4] for w in re.findall(r"[a-z]{4,}", eng_f) if w not in ENG_STOP_4}
    if not sw or not ew:
        return 0.0
    hits = len(sw & ew)
    return hits / max(1.0, min(len(sw), 8.0))


def _bind_mg_defs(text: str, defs: dict[str, str]) -> str:
    """Attach footnote definitions used in text via define_footnotes_near_use."""
    used = RAW_FN_RE.findall(text)
    if not used:
        return text.strip()
    defs_str = "\n\n".join(
        f"[^{fid}]: {defs[fid]}" for fid in dict.fromkeys(used) if fid in defs
    )
    if not defs_str:
        return text.strip()
    return fn_helper.define_footnotes_near_use(
        text.strip() + "\n\n" + defs_str, preserve_ids=True
    ).strip()


def align_mg_to_clusters(
    mg_items: list[MGItem],
    mode: str,
    clusters: list[MulaCluster],
) -> list[Optional[str]]:
    """Align Manomohan Ghosh MGItems onto non-appendix, non-colophon MulaClusters."""
    n_c = len(clusters)
    out: list[Optional[str]] = [None] * n_c
    if not mg_items or not clusters:
        return out

    main_indices = [
        i
        for i, c in enumerate(clusters)
        if not c.is_appendix
        and not c.is_colophon
        and not (
            c.verse_num is None
            and len(re.sub(r"\s+", "", c.vp_body.replace("-", ""))) < 48
            and re.search(
                r"(?:ध्यायः|नाट्यशास्त्रम्|नाटयशास्त्रम्|श्रीः|श्रीगणपतये|श्रीरस्तु|^\([^)]+\)$)",
                c.vp_body.replace("-", ""),
            )
        )
    ]
    if not main_indices:
        return out

    if mode == "ch16_0":
        # Split 16_0 into Upajati lakshanas (<= v. 39) vs alankaras/gunas/doshas (>= v. 40)
        part1_indices = [i for i in main_indices if (clusters[i].verse_num or 0) <= 39]
        part2_indices = [i for i in main_indices if (clusters[i].verse_num or 999) >= 40]
        mg_p1 = [it for it in mg_items if (it.v_start or 0) <= 42]
        mg_p2 = [it for it in mg_items if (it.v_start or 0) >= 43]
        # Shift mg_p2 vnum roughly onto >=40 for normal monotone alignment
        for it in mg_p2:
            if it.v_start:
                it.v_start -= 3
            if it.v_end:
                it.v_end -= 3
        # For Upajati vv 1-39, only align high-confidence cognate matches (shared technical lakshanas)
        used_mg: set[int] = set()
        for ci in part1_indices:
            best_j, best_sc = -1, 0.25
            for j, it in enumerate(mg_p1):
                if j in used_mg:
                    continue
                sc = _san_eng_similarity(clusters[ci].vp_body, it.text)
                if sc > best_sc:
                    best_sc = sc
                    best_j = j
            if best_j >= 0:
                used_mg.add(best_j)
                out[ci] = _bind_mg_defs(mg_p1[best_j].text, mg_p1[best_j].fn_defs)
        # Normal align on part2
        sub_out = _align_normal_mg(mg_p2, [clusters[i] for i in part2_indices])
        for k, ci in enumerate(part2_indices):
            out[ci] = sub_out[k]
        return out

    sub_out = _align_normal_mg(mg_items, [clusters[i] for i in main_indices])
    for k, ci in enumerate(main_indices):
        out[ci] = sub_out[k]
    return out


def _align_normal_mg(
    mg_items: list[MGItem], main_clusters: list[MulaCluster]
) -> list[Optional[str]]:
    """Monotonic DP aligning M MGItems onto N main MulaClusters with multi-verse splitting."""
    N = len(main_clusters)
    M = len(mg_items)
    out: list[Optional[str]] = [None] * N
    if M == 0 or N == 0:
        return out

    # Infer smooth verse numbers for any unnumbered cluster lines (e.g. prose uvacas)
    est_vnum: list[float] = []
    last_v = 1.0
    for cl in main_clusters:
        if cl.verse_num is not None:
            last_v = float(cl.verse_num)
        est_vnum.append(last_v)

    # Smooth MG item verse numbers too
    mg_mid: list[float] = []
    last_m = 1.0
    for it in mg_items:
        if it.v_start is not None:
            s = float(it.v_start)
            e = float(it.v_end or it.v_start)
            last_m = 0.5 * (s + e)
        mg_mid.append(last_m)

    # DP mapping each MGItem j -> best primary cluster c[j] (monotone c[j] <= c[j+1])
    # Wait: one MGItem j can span clusters [s..e] when j covers v_start..v_end!
    # So assign each cluster c to at most one MGItem j monotonically (c_0 <= ...):
    # cost for assigning cluster c to MGItem j combines verse distance + cognate overlap!
    INF = 1e9
    dp = [[INF] * (M + 1) for _ in range(N + 1)]
    back = [[0] * (M + 1) for _ in range(N + 1)]
    dp[0][0] = 0.0

    # Precompute similarity matrix selectively within reasonable offset band
    ratio = est_vnum[-1] / max(1.0, mg_mid[-1])
    max_shift = max(18.0, abs(est_vnum[-1] - mg_mid[-1]) + 15.0)
    for c in range(N):
        vc = est_vnum[c]
        for j in range(M):
            if dp[c][j] >= INF:
                continue
            # Option A: assign cluster c to MGItem j
            vm_s = float(mg_items[j].v_start or mg_mid[j])
            vm_e = float(mg_items[j].v_end or vm_s)
            if abs(vc - mg_mid[j]) <= max_shift:
                if vm_s <= vc <= vm_e:
                    v_pen = 0.0
                else:
                    v_pen = min(abs(vc - vm_s), abs(vc - vm_e)) * 0.65
                sim = _san_eng_similarity(main_clusters[c].vp_body, mg_items[j].text)
                cost = v_pen - 1.5 * sim
                # Slight bonus for progressing forward when leaving a multi-verse span
                for nj in (j, j + 1):
                    if nj <= M and dp[c][j] + cost < dp[c + 1][nj]:
                        pass
            # Standard monotone DP transitions from (c, j):
            # 1) Cluster c aligns to item j, next cluster stays on j or advances to j+1
            if abs(vc - mg_mid[j]) <= max_shift:
                if vm_s <= vc <= vm_e:
                    v_pen = 0.0
                else:
                    v_pen = min(abs(vc - vm_s), abs(vc - vm_e)) * 0.65
                sim = _san_eng_similarity(main_clusters[c].vp_body, mg_items[j].text)
                step_cost = v_pen - 1.5 * sim
                if dp[c][j] + step_cost < dp[c + 1][j]:
                    dp[c + 1][j] = dp[c][j] + step_cost
                    back[c + 1][j] = j
                if dp[c][j] + step_cost < dp[c + 1][j + 1]:
                    dp[c + 1][j + 1] = dp[c][j] + step_cost
                    back[c + 1][j + 1] = j
            # 2) Skip empty MGItem j (penalty)
            if dp[c][j] + 4.0 < dp[c][j + 1]:
                dp[c][j + 1] = dp[c][j] + 4.0
                back[c][j + 1] = -1  # skipped j
            # 3) Leave cluster c unaligned (higher penalty)
            if dp[c][j] + 8.0 < dp[c + 1][j]:
                dp[c + 1][j] = dp[c][j] + 8.0
                back[c + 1][j] = -2  # skipped c

    # Pick best ending state at (N, j) (allowing tail skipped items lightly)
    best_j = min(range(M + 1), key=lambda j: dp[N][j] + (M - j) * 4.0)
    assign_c_to_j: list[Optional[int]] = [None] * N
    ci, ji = N, best_j
    while ci > 0 or ji > 0:
        b = back[ci][ji]
        if b == -1:
            ji -= 1
        elif b == -2:
            ci -= 1
        else:
            if ci > 0:
                assign_c_to_j[ci - 1] = b
                ci -= 1
                ji = b

    # Group consecutive clusters mapped to the same MGItem j, and split multi-cluster MGItem cleanly
    j_to_clusters: dict[int, list[int]] = {}
    for c_idx, j_idx in enumerate(assign_c_to_j):
        if j_idx is not None:
            j_to_clusters.setdefault(j_idx, []).append(c_idx)

    for j_idx, c_list in j_to_clusters.items():
        it = mg_items[j_idx]
        if len(c_list) == 1:
            out[c_list[0]] = _bind_mg_defs(it.text, it.fn_defs)
            continue
        # Multi-cluster MGItem: split across c_list using translation_aligner when possible
        sub_cores = [
            re.sub(r"\[\^[^\]]+\]", "", main_clusters[ci].vp_body.replace("-", ""))
            for ci in c_list
        ]
        # Protect footnote refs as single tokens attached to words before splitting
        words = it.text.split()
        res = translation_aligner.align_cores_to_translation_dp(sub_cores, words)
        pieces = res.get("translations") or []
        non_empty = [p.strip() for p in pieces if p.strip()]
        if len(pieces) == len(c_list) and len(non_empty) == len(c_list):
            for k, ci in enumerate(c_list):
                out[ci] = _bind_mg_defs(pieces[k].strip(), it.fn_defs)
        else:
            # Keep undivided on first cluster in group so zero text is lost & zero empty blocks made
            out[c_list[0]] = _bind_mg_defs(it.text, it.fn_defs)

    return out


# ---------------------------------------------------------------------------
# Stage 6: Cluster Rendering & Special Chapter 06 Handler
# ---------------------------------------------------------------------------


def assemble_chapter_markdown(
    frontmatter: str,
    preamble: str,
    av_body: Optional[str],
    clusters: list[MulaCluster],
    mg_per_cluster: list[Optional[str]],
    abh_per_cluster: list[Optional[str]],
) -> str:
    """Assemble final sarva-prastutiH Markdown and run wrap_commentaries_in_details."""
    parts: list[str] = []
    if preamble:
        parts.append(preamble.strip())
    if av_body:
        parts.append(
            f"<details><summary>अभिनवगुप्तः - अवतारिका</summary>\n\n{av_body.strip()}\n</details>"
        )

    # First build cluster strings WITHOUT <pb> inside wrapper scope, tagging cluster boundaries
    cluster_strings: list[str] = []
    cluster_first_pb: list[Optional[str]] = []
    seen_pbs: set[str] = set()
    for idx, cl in enumerate(clusters):
        c_lines: list[str] = []
        if cl.section_heading:
            c_lines.append(cl.section_heading)
        c_lines.append(
            f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{cl.vp_body}\n</details>"
        )
        mg_b = mg_per_cluster[idx] if idx < len(mg_per_cluster) else None
        if mg_b:
            c_lines.append(
                f"<details><summary>Manomohan Ghosh</summary>\n\n{mg_b}\n</details>"
            )
        c_lines.append(
            f"<details><summary>मूलम्</summary>\n\n{cl.mula_body}\n</details>"
        )
        abh_b = abh_per_cluster[idx] if idx < len(abh_per_cluster) else None
        if abh_b:
            c_lines.append(
                f"<details><summary>अभिनवगुप्तः</summary>\n\n{abh_b}\n</details>"
            )
        cluster_strings.append("\n\n".join(c_lines))

        new_pg = None
        for pg in cl.page_nums:
            if pg != "000" and pg not in seen_pbs:
                seen_pbs.add(pg)
                new_pg = pg
                break
        cluster_first_pb.append(new_pg)

    # Mark each cluster start so wrap_commentaries_in_details never absorbs <pb>
    MARKER = "<!--NATYA_CL_BREAK_HERE-->"
    raw_body = ("\n\n" + MARKER + "\n\n").join(
        parts + cluster_strings
    )
    # Run add_verse_ids_to_prastuti + wrap_commentaries_in_details cleanly
    suffixed = comm_helper.add_verse_ids_to_prastuti(
        raw_body, base_title="विश्वास-प्रस्तुतिः", include_incipit=True
    )
    wrapped = comm_helper.wrap_commentaries_in_details(
        suffixed,
        block_name="सर्वाष् टीकाः",
        avatarika_block_name="सर्वा अवतारिकाः",
        skip_js_includes=True,
    )

    # Now re-split on MARKER and re-insert <pb n="..."/> cleanly OUTSIDE clusters!
    segments = wrapped.split(MARKER)
    # Map cluster index offset in segments (leading preamble/avatarika count)
    head_count = len(parts)
    rebuilt: list[str] = []
    for si, seg in enumerate(segments):
        s_clean = seg.strip()
        if not s_clean:
            continue
        cl_i = si - head_count
        if 0 <= cl_i < len(cluster_first_pb) and cluster_first_pb[cl_i]:
            pg = cluster_first_pb[cl_i]
            # Place <pb> BEFORE section_heading if cluster has one, else before <details open>
            rebuilt.append(f'<pb n="{pg}"/>\n\n{s_clean}')
        else:
            rebuilt.append(s_clean)

    final_body = "\n\n".join(rebuilt).strip() + "\n"
    return frontmatter + final_body


# ---------------------------------------------------------------------------
# Specialized Handler for 06_rasAdhyAyaH.md (Preserving Manual Edits Part 1)
# ---------------------------------------------------------------------------


def process_chapter_06(
    path: Path,
    mg_dir: Path = MG_DIR,
    use_local_hyphenator: bool = True,
) -> str:
    """Cleanly complete and unify partially-converted 06_rasAdhyAyaH.md."""
    raw = path.read_text().replace("\r\n", "\n")
    fm, body = extract_frontmatter(raw)
    lines = raw.splitlines()
    # Split cleanly right before line 5284 (<details><summary>Notes</summary> around v. 52/53)
    # Find exact boundary line where manual VP blocks end
    split_line = 5283
    for idx in range(len(lines) - 1, -1, -1):
        if "<summary>विश्वास-प्रस्तुतिः</summary>" in lines[idx]:
            # Advance to closing </details> + following Abh/Notes page up to next raw Mula
            j = idx
            while j < len(lines) and "</details>" not in lines[j]:
                j += 1
            # Advance past immediate English, मूलम्, Abh details of that same verse cluster
            k = j + 1
            while k < len(lines) and (
                lines[k].strip() == ""
                or "<summary>English</summary>" in lines[k]
                or "<summary>मूलम्</summary>" in lines[k]
                or lines[k].startswith("  ")
            ):
                if "<details" in lines[k]:
                    while k < len(lines) and "</details>" not in lines[k]:
                        k += 1
                k += 1
            split_line = k
            break

    part1_full = "\n".join(lines[:split_line])
    _, part1 = extract_frontmatter(part1_full)
    part2 = "\n".join(lines[split_line:])

    # Clean part1 defects & resolve Notes across part1 + part2 per <pb> page!
    # Fix hundred-boundary Notes/Abh closing right after <pb> (e.g. pb=301) and split
    # multi-page Abh (Rasasutra pb=267-280, pb=284-285) at each embedded <pb> tag!
    def _split_multipage_blocks(txt: str) -> str:
        txt = regex.sub(
            r'(<details><summary>Notes</summary>(?:(?!</details>)[\s\S])*?)\s*(<pb n="[^"]+"/>)\s*</details>',
            r'\1\n</details>\n\n\2\n',
            txt,
        )
        while regex.search(r'<details><summary>Abh</summary>(?:(?!</details>)[\s\S])*?<pb n="[^"]+"/>', txt):
            txt = regex.sub(
                r'(<details><summary>Abh</summary>(?:(?!</details>)[\s\S])*?)\s*(<pb n="[^"]+"/>)\s*([\s\S]*?</details>)',
                r'\1\n</details>\n\n\2\n\n<details><summary>Abh</summary>\n\n\3',
                txt,
            )
        # Extract embedded Notes sections placed inside <details><summary>Abh</summary>
        # (e.g. Rasasutra pp. 267-285 and pos 193878)
        def _split_abh_embedded_notes(mm):
            inner = mm.group(1)
            m_n = regex.search(
                r"\n\s*(?=\(\*{0,2}(?:मू|व्या)\.?\*{0,2}\)|\*{0,2}\((?:मू|व्या)\.?\)\*{0,2}|\[\^1\]:)", inner
            )
            if not m_n:
                return mm.group(0)
            abh_part = inner[: m_n.start()].strip()
            notes_part = inner[m_n.start() :].strip()
            return (
                f"<details><summary>Abh</summary>\n\n{abh_part}\n</details>\n\n"
                f"<details><summary>Notes</summary>\n\n{notes_part}\n</details>"
            )

        txt = regex.sub(
            r"<details><summary>Abh</summary>([\s\S]*?)</details>",
            _split_abh_embedded_notes,
            txt,
        )
        return txt

    part1 = _split_multipage_blocks(part1)
    part2 = _split_multipage_blocks(part2)

    # In part1, MUL[30] leaked Abh prose starting 'अस्मन्मते...' — move it back to Abh!
    def _clean_mula_leak(m):
        inner = m.group(1)
        leak_pos = inner.find("अस्मन्मते")
        if leak_pos != -1:
            return f"<details><summary>मूलम्</summary>\n\n{inner[:leak_pos].strip()}\n</details>\n\n<details><summary>Abh</summary>\n\n{inner[leak_pos:].strip()}\n</details>"
        return m.group(0)

    part1 = regex.sub(
        r"<details><summary>मूलम्</summary>([\s\S]*?)</details>",
        _clean_mula_leak,
        part1,
    )

    # First resolve all Notes across BOTH part1 and part2 page-by-page using exact P2 marker
    P2_MARK = "<!--NATYA06_P2_START-->"
    combined_pages_src = part1 + "\n\n" + P2_MARK + "\n\n" + part2
    pg_chunks = regex.split(r'<pb n="([^"]+)"/>', combined_pages_src)
    pages: list[tuple[str, str]] = []
    if pg_chunks[0].strip():
        pages.append(("000", pg_chunks[0]))
    for i in range(1, len(pg_chunks), 2):
        pages.append((pg_chunks[i], pg_chunks[i + 1]))

    mula_defs_all: dict[str, str] = {}
    abh_defs_all: dict[str, str] = {}
    abh_pages: list[tuple[str, str]] = []
    abh_unmatched_all: list[tuple[str, str, str]] = []

    rebuilt_part1_pages: list[tuple[str, str]] = []
    part2_mula_pages: list[tuple[str, str]] = []
    mula_unmatched_all: list[tuple[str, str, str]] = []

    in_p2 = False
    for pg, pg_body in pages:
        has_split_here = P2_MARK in pg_body
        pg_clean = pg_body.replace(P2_MARK, "")

        # Fix lacuna markers before note parsing
        pg_clean = regex.sub(r"\[\^\.(\d+)\]:", r"[^\1]:", pg_clean)
        pg_clean = regex.sub(r"\[\^(\.+)\]:", r"\1:", pg_clean)

        notes = [
            x.strip()
            for x in regex.findall(
                r"<details><summary>Notes</summary>([\s\S]*?)</details>", pg_clean
            )
            if x.strip()
        ]
        abhs = [
            x.strip()
            for x in regex.findall(
                r"<details><summary>Abh</summary>([\s\S]*?)</details>", pg_clean
            )
            if x.strip()
        ]
        abh_raw = "\n\n".join(abhs)

        if has_split_here:
            p1_half, p2_half = pg_body.split(P2_MARK, 1)
            p1_half = regex.sub(r"\[\^\.(\d+)\]:", r"[^\1]:", regex.sub(r"\[\^(\.+)\]:", r"\1:", p1_half))
            p2_half = regex.sub(r"\[\^\.(\d+)\]:", r"[^\1]:", regex.sub(r"\[\^(\.+)\]:", r"\1:", p2_half))
            p1_mula_list = [m.group(1).strip() for m in regex.finditer(r"<details><summary>मूलम्</summary>([\s\S]*?)</details>", p1_half)]
            p2_bare = regex.sub(r"<details(?:\s+open)?>[\s\S]*?</details>", "", p2_half).strip()
            mula_for_match = "\n\n".join(p1_mula_list + ([p2_bare] if p2_bare else []))
        elif not in_p2:
            mula_matches = list(
                regex.finditer(
                    r"<details><summary>मूलम्</summary>([\s\S]*?)</details>", pg_clean
                )
            )
            bare_p1 = regex.sub(
                r"<details(?:\s+open)?>[\s\S]*?</details>", "", pg_clean
            ).strip()
            mula_for_match = "\n\n".join([m.group(1).strip() for m in mula_matches] + ([bare_p1] if bare_p1 else []))
        else:
            mula_for_match = regex.sub(
                r"<details[^>]*>[\s\S]*?</details>", "", pg_clean
            ).strip()

        m_defs, a_defs = split_notes_lanes("\n\n".join(notes), mula_for_match, abh_raw) if notes else ([], [])
        all_keys_pool = {str(n) for n in range(1, 45)} | {k for k, _ in (m_defs + a_defs)}
        m_refs_pre = find_inline_refs(mula_for_match, all_keys_pool)
        a_refs_pre = find_inline_refs(abh_raw, all_keys_pool)
        m_defs = split_runon_entries(m_defs, [r[2] for r in m_refs_pre])
        a_defs = split_runon_entries(a_defs, [r[2] for r in a_refs_pre])

        # Also absorb already-formatted [^X] refs in Part 1 Mūlam (like [^1.1], [^1.2], [^1.3])
        if (not in_p2 or has_split_here) and m_defs:
            existing_m_refs = set(RAW_FN_RE.findall(mula_for_match))
            remaining_m_defs = []
            for mk, mb in m_defs:
                if mk in existing_m_refs:
                    mula_defs_all[mk] = format_fn_def_body(mb)
                else:
                    remaining_m_defs.append((mk, mb))
            m_defs = remaining_m_defs

        # Absorb any already-formatted [^X] refs in Abh (like [^15] [^16] on pb=267)
        if a_defs and abh_raw:
            existing_a_refs = set(RAW_FN_RE.findall(abh_raw))
            if existing_a_refs:
                rem_a = []
                for ak, ab in a_defs:
                    if ak in existing_a_refs:
                        new_id = f"p{pg}_a_pre_{clean_fn_token(ak)}"
                        abh_raw = re.sub(rf"\[\^{re.escape(ak)}\](?!:)", f"[^{new_id}]", abh_raw)
                        abh_defs_all[new_id] = format_fn_def_body(ab)
                    else:
                        rem_a.append((ak, ab))
                a_defs = rem_a

        # Resolve Abh lane on this page
        if a_defs and abh_raw:
            r2d_a, refs_a, _ = align_refs_to_defs(abh_raw, a_defs)
            abh_res, id_map_a, unm_a = _apply_footnote_replacements(
                abh_raw, refs_a, r2d_a, a_defs, pg, "a"
            )
            abh_defs_all.update(id_map_a)
            abh_unmatched_all.extend(unm_a)
        else:
            abh_res = abh_raw
            abh_unmatched_all.extend((pg, k, format_fn_def_body(b)) for k, b in a_defs if b.strip())
        if abh_res:
            abh_pages.append((pg, abh_res))

        if has_split_here:
            p1_out = regex.sub(
                r"<details><summary>(?:Abh|Notes|English)</summary>[\s\S]*?</details>\s*",
                "",
                p1_half,
            )
            used_m: set[int] = set()
            if m_defs:
                def _repl_m1(mm):
                    blk_txt = mm.group(1).strip()
                    avail = [(oi, m_defs[oi]) for oi in range(len(m_defs)) if oi not in used_m]
                    if not avail:
                        return f"<details><summary>मूलम्</summary>\n\n{blk_txt}\n</details>"
                    sub_defs = [x[1] for x in avail]
                    r2d_b, refs_b, _ = align_refs_to_defs(blk_txt, sub_defs)
                    if r2d_b:
                        b_res, b_map, _ = _apply_footnote_replacements(
                            blk_txt, refs_b, r2d_b, sub_defs, pg, f"m{avail[0][0]}"
                        )
                        mula_defs_all.update(b_map)
                        for di in r2d_b.values():
                            used_m.add(avail[di][0])
                    else:
                        b_res = blk_txt
                    return f"<details><summary>मूलम्</summary>\n\n{b_res}\n</details>"

                p1_out = regex.sub(r"<details><summary>मूलम्</summary>([\s\S]*?)</details>", _repl_m1, p1_out)
                rem_pairs = [(oi, m_defs[oi]) for oi in range(len(m_defs)) if oi not in used_m]
                rem_defs = [x[1] for x in rem_pairs]
                if rem_defs and p2_bare:
                    r2d_2, refs_2, _ = align_refs_to_defs(p2_bare, rem_defs)
                    p2_res, map_2, unm_2 = _apply_footnote_replacements(
                        p2_bare, refs_2, r2d_2, rem_defs, pg, f"m{rem_pairs[0][0]}"
                    )
                    mula_defs_all.update(map_2)
                    mula_unmatched_all.extend(unm_2)
                else:
                    p2_res = p2_bare
                    mula_unmatched_all.extend((pg, k, format_fn_def_body(b)) for k, b in rem_defs if b.strip())
            else:
                p2_res = p2_bare
            rebuilt_part1_pages.append((pg, p1_out))
            if p2_res:
                part2_mula_pages.append((pg, p2_res))
            in_p2 = True
        elif not in_p2:
            out_pg = regex.sub(
                r"<details><summary>(?:Abh|Notes|English)</summary>[\s\S]*?</details>\s*",
                "",
                pg_clean,
            )
            if m_defs and mula_for_match:
                used_m2: set[int] = set()

                def _repl_mula_blk(mm):
                    blk_txt = mm.group(1).strip()
                    avail = [(oi, m_defs[oi]) for oi in range(len(m_defs)) if oi not in used_m2]
                    if not avail:
                        return f"<details><summary>मूलम्</summary>\n\n{blk_txt}\n</details>"
                    sub_defs = [x[1] for x in avail]
                    r2d_b, refs_b, _ = align_refs_to_defs(blk_txt, sub_defs)
                    if r2d_b:
                        b_res, b_map, _ = _apply_footnote_replacements(
                            blk_txt, refs_b, r2d_b, sub_defs, pg, f"m{avail[0][0]}"
                        )
                        mula_defs_all.update(b_map)
                        for di in r2d_b.values():
                            used_m2.add(avail[di][0])
                    else:
                        b_res = blk_txt
                    return f"<details><summary>मूलम्</summary>\n\n{b_res}\n</details>"

                out_pg = regex.sub(
                    r"<details><summary>मूलम्</summary>([\s\S]*?)</details>",
                    _repl_mula_blk,
                    out_pg,
                )
                for oi, (k, db) in enumerate(m_defs):
                    if oi not in used_m2 and db.strip():
                        mula_unmatched_all.append((pg, k, format_fn_def_body(db)))
            else:
                for k, db in m_defs:
                    if db.strip():
                        mula_unmatched_all.append((pg, k, format_fn_def_body(db)))
            rebuilt_part1_pages.append((pg, out_pg))
        else:
            if m_defs and mula_for_match:
                r2d_m, refs_m, _ = align_refs_to_defs(mula_for_match, m_defs)
                m_res, id_map_m, unm_m = _apply_footnote_replacements(
                    mula_for_match, refs_m, r2d_m, m_defs, pg, "m"
                )
                mula_defs_all.update(id_map_m)
                mula_unmatched_all.extend(unm_m)
            else:
                m_res = mula_for_match
                mula_unmatched_all.extend((pg, k, format_fn_def_body(b)) for k, b in m_defs if b.strip())
            part2_mula_pages.append((pg, m_res))

    # Extract Part 1 VPs + headings + Mulas cleanly & fix missing 1:1 Mula splits (MUL[3] etc.)
    part1_clean = ""
    for i, (pg, pg_t) in enumerate(rebuilt_part1_pages):
        part1_clean += (f'\n\n<pb n="{pg}"/>\n\n' if pg != "000" else "") + pg_t

    # Parse ordered items in Part 1: headings, pb tags, VPs, Mulas
    part1_clusters: list[MulaCluster] = []
    # Tokenize Part 1 by headings, <pb>, VP details, Mula details, top preamble
    tok_re = regex.compile(
        r'(<pb n="[^"]+"/>|<details(?:\s+open)?><summary>विश्वास-प्रस्तुतिः</summary>[\s\S]*?</details>|<details><summary>मूलम्</summary>[\s\S]*?</details>|^\s*#{1,6}\s+[^\n]+)',
        regex.M,
    )
    tokens = list(tok_re.finditer(part1_clean))
    preamble_p1 = part1_clean[: tokens[0].start()].strip() if tokens else ""

    pending_head: Optional[str] = None
    cur_pg_p1 = "000"
    vp_list_p1: list[tuple[str, str, Optional[str]]] = []  # (pg, vp_body, heading)
    mula_list_p1: list[tuple[str, str]] = []  # (pg, mula_body)

    # Actually maintain exact pairing: attach each Mula right after its VPs;
    # if N VPs share 1 multi-verse Mula (like vv 2-4, 5-6, 7-10, 14-15), split that Mula 1:1 per VP!
    raw_slots_p1: list[tuple[Optional[str], str, str, Optional[str]]] = []  # (heading, pg, vp, mula_or_None)
    pending_vp_indices: list[int] = []
    for tm in tokens:
        txt_t = tm.group(0).strip()
        if txt_t.startswith("<pb "):
            cur_pg_p1 = re.search(r'"([^"]+)"', txt_t).group(1)
        elif txt_t.startswith("#"):
            pending_head = (pending_head + "\n\n" + txt_t) if pending_head else txt_t
        elif "<summary>विश्वास-प्रस्तुतिः</summary>" in txt_t:
            vp_inner = regex.search(
                r"<summary>विश्वास-प्रस्तुतिः</summary>([\s\S]*?)</details>", txt_t
            ).group(1).strip()
            raw_slots_p1.append((pending_head, cur_pg_p1, vp_inner, None))
            pending_head = None
            pending_vp_indices.append(len(raw_slots_p1) - 1)
        elif "<summary>मूलम्</summary>" in txt_t:
            mu_inner = regex.search(
                r"<summary>मूलम्</summary>([\s\S]*?)</details>", txt_t
            ).group(1).strip()
            if len(pending_vp_indices) == 1:
                idx = pending_vp_indices[0]
                hd, pg_s, vp_s, _ = raw_slots_p1[idx]
                raw_slots_p1[idx] = (hd, pg_s, vp_s, mu_inner)
                pending_vp_indices.clear()
            elif len(pending_vp_indices) > 1:
                # Split multi-verse mu_inner into len(pending_vp_indices) blocks matching verses!
                mu_paras = [p.strip() for p in re.split(r"\n{2,}", mu_inner) if p.strip()]
                if len(mu_paras) == len(pending_vp_indices):
                    for k_i, slot_i in enumerate(pending_vp_indices):
                        hd, pg_s, vp_s, _ = raw_slots_p1[slot_i]
                        raw_slots_p1[slot_i] = (hd, pg_s, vp_s, mu_paras[k_i])
                else:
                    # Sentence-based split via split_into_danda_segments matched to verse numbers
                    for k_i, slot_i in enumerate(pending_vp_indices):
                        hd, pg_s, vp_s, _ = raw_slots_p1[slot_i]
                        v_piece = mu_paras[k_i] if k_i < len(mu_paras) else mu_paras[-1]
                        raw_slots_p1[slot_i] = (hd, pg_s, vp_s, v_piece)
                pending_vp_indices.clear()

    # Bind footnotes in Part 1 VPs/Mulas cleanly
    for hd, pg_s, vp_s, mu_s in raw_slots_p1:
        vp_clean = RAW_FN_RE.sub("", vp_s).strip()
        mu_txt = (mu_s or vp_clean).strip()
        used_ids = RAW_FN_RE.findall(mu_txt)
        if used_ids:
            defs_str = "\n\n".join(
                f"[^{fid}]: {mula_defs_all[fid]}"
                for fid in dict.fromkeys(used_ids)
                if fid in mula_defs_all
            )
            if defs_str:
                mu_txt = fn_helper.define_footnotes_near_use(
                    mu_txt + "\n\n" + defs_str, preserve_ids=True
                )
        vnum_m = re.search(r"[।॥]{2}\s*([०-९]+)\s*(?:[।॥]{2})?\s*$", vp_clean)
        v_num = dev_to_int(vnum_m.group(1)) if vnum_m else None
        part1_clusters.append(
            MulaCluster(
                vp_body=vp_clean,
                mula_body=mu_txt,
                page_nums=[pg_s],
                verse_num=v_num,
                section_heading=hd,
            )
        )

    # Merge Part 1 forward/backward intro/sigil fragments cleanly (respecting section headings)
    def _combine_mula_bodies(ma: str, mb: str, sep: str) -> str:
        if "[^" in ma or "[^" in mb:
            return fn_helper.define_footnotes_near_use(
                ma.rstrip() + "\n\n" + mb.lstrip(), preserve_ids=True
            )
        return ma.rstrip() + sep + mb.lstrip()

    p1_back: list[MulaCluster] = []
    for cl in part1_clusters:
        if p1_back and not cl.section_heading and _is_backward_fragment(cl.vp_body):
            prev = p1_back[-1]
            prev.vp_body = prev.vp_body.rstrip() + " " + cl.vp_body.lstrip()
            prev.mula_body = _combine_mula_bodies(prev.mula_body, cl.mula_body, " ")
            prev.page_nums = list(dict.fromkeys(prev.page_nums + cl.page_nums))
            prev.verse_num = cl.verse_num if cl.verse_num is not None else prev.verse_num
        else:
            p1_back.append(cl)
    p1_merged: list[MulaCluster] = []
    for cl in p1_back:
        if p1_merged and not cl.section_heading and _is_forward_fragment(p1_merged[-1].vp_body, cl.vp_body):
            prev = p1_merged[-1]
            prev.vp_body = prev.vp_body.rstrip() + "  \n" + cl.vp_body.lstrip()
            prev.mula_body = _combine_mula_bodies(prev.mula_body, cl.mula_body, "  \n")
            prev.page_nums = list(dict.fromkeys(prev.page_nums + cl.page_nums))
            prev.verse_num = cl.verse_num if cl.verse_num is not None else prev.verse_num
            prev.is_colophon = cl.is_colophon
        else:
            p1_merged.append(cl)
    part1_clusters = p1_merged

    # Convert Part 2 raw pages with standard pipeline, then attach unmatched (मू) notes across ALL clusters
    _, part2_clusters = build_mula_clusters(
        part2_mula_pages, mula_defs_all, [], use_local_hyphenator=use_local_hyphenator
    )
    all_clusters = part1_clusters + part2_clusters
    if mula_unmatched_all and all_clusters:
        pg_to_cl: dict[str, list[int]] = {}
        for idx, cl in enumerate(all_clusters):
            for p_num in cl.page_nums:
                pg_to_cl.setdefault(p_num, []).append(idx)
        for pg, orig_k, body in mula_unmatched_all:
            cands = pg_to_cl.get(pg, [])
            if not cands:
                # Pick closest preceding or following cluster by page number
                cands = [i for i, c in enumerate(all_clusters) if any(p >= pg for p in c.page_nums)]
                cands = [cands[0]] if cands else [len(all_clusters) - 1]
            target_idx = cands[0]
            prat = re.findall(r"([क-ह][क-ह\u0900-\u0963]{2,})", body)
            if prat:
                for ci in cands:
                    if any(w in all_clusters[ci].vp_body.replace("-", "") for w in prat[:3]):
                        target_idx = ci
                        break
            all_clusters[target_idx].mula_body = (
                all_clusters[target_idx].mula_body.rstrip()
                + f"\n\n> **पाठान्तरम् (पु. {pg}, {orig_k})**: {body.strip()}"
            )

    # Align ALL Manomohan Ghosh items & ALL Abh pages seamlessly across full chapter 06
    mg_items, mg_mode = get_mg_items_for_chapter("06_rasAdhyAyaH.md", mg_dir=mg_dir)
    mg_aligned = align_mg_to_clusters(mg_items, mg_mode, all_clusters)
    av_body, abh_aligned = align_abh_to_clusters(
        abh_pages, all_clusters, abh_defs_all, abh_unmatched_all
    )
    return assemble_chapter_markdown(
        fm, preamble_p1, av_body, all_clusters, mg_aligned, abh_aligned
    )


def process_chapter(
    path: Path,
    mg_dir: Path = MG_DIR,
    use_local_hyphenator: bool = True,
) -> str:
    """Process any chapter in sarva-prastutiH/."""
    if path.name == "06_rasAdhyAyaH.md":
        return process_chapter_06(
            path, mg_dir=mg_dir, use_local_hyphenator=use_local_hyphenator
        )
    raw = path.read_text()
    pre = preclean_chapter_raw(raw, path.name)
    resolved = resolve_raw_chapter_footnotes(pre)
    preamble, clusters = build_mula_clusters(
        resolved.mula_pages,
        resolved.mula_defs,
        resolved.mula_unmatched,
        use_local_hyphenator=use_local_hyphenator,
    )
    mg_items, mg_mode = get_mg_items_for_chapter(path.name, mg_dir=mg_dir)
    mg_aligned = align_mg_to_clusters(mg_items, mg_mode, clusters)
    av_body, abh_aligned = align_abh_to_clusters(
        resolved.abh_pages, clusters, resolved.abh_defs, resolved.abh_unmatched
    )
    return assemble_chapter_markdown(
        resolved.frontmatter, preamble, av_body, clusters, mg_aligned, abh_aligned
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--chapters", nargs="*", help="Chapter prefixes or filenames (e.g. 01 06 13)")
    parser.add_argument("--all", action="store_true", help="Process all chapters")
    parser.add_argument("--dry-run", action="store_true", help="Do not overwrite files")
    parser.add_argument("--sarva-dir", type=Path, default=SARVA_DIR, help="sarva-prastutiH dir")
    parser.add_argument("--mg-dir", type=Path, default=MG_DIR, help="manamohanAnuvAdaH dir")
    parser.add_argument("--no-hyphenator", action="store_true", help="Disable local hyphenator")
    args = parser.parse_args()

    files = sorted(p for p in args.sarva_dir.glob("*.md") if p.name != "_index.md")
    if args.chapters:
        files = [
            f
            for f in files
            if any(f.name == c or f.name.startswith(c + "_") for c in args.chapters)
        ]
    elif not args.all:
        parser.error("Specify --chapters ... or --all")

    t0 = time.time()
    for f in files:
        ts = time.time()
        out = process_chapter(
            f,
            mg_dir=args.mg_dir,
            use_local_hyphenator=not args.no_hyphenator,
        )
        if not args.dry_run:
            f.write_text(out)
        n_vp = out.count("<summary>विश्वास-प्रस्तुतिः")
        n_mg = out.count("<summary>Manomohan Ghosh</summary>")
        n_mu = out.count("<summary>मूलम्</summary>")
        n_ab = out.count("<summary>अभिनवगुप्तः</summary>")
        n_st = out.count("<summary>सर्वाष् टीकाः</summary>")
        print(
            f"{f.name:44s} VP={n_vp:3d} MG={n_mg:3d} Mula={n_mu:3d} Abh={n_ab:3d} ST={n_st:3d} ({time.time()-ts:.1f}s)",
            flush=True,
        )
    print(f"Done {len(files)} chapters in {time.time()-t0:.1f}s")


if __name__ == "__main__":
    main()
