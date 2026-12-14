"""Reconcile US-accented ``विश्वास-प्रस्तुतिः`` inline ``[[OLD|NEW]]`` suggestions against ``पद-पाठः (यान्त्रिकः)``.

Pure logic is ported to Rust (``doc_curation._core``). This shell delegates core
functions to Rust while keeping Markdown/block orchestration glue.
"""

from __future__ import annotations

import dataclasses
import os
import re
from typing import AbstractSet, Callable, Sequence

from md_curation.content_processor.details import common as details_common
from md_curation.content_processor.include import seeker as include_seeker

from doc_curation import _core as _accent_core

US_UDATTA = "\u1cd3"  # ᳓
US_SVARITA = "\u1cd9"  # ᳙

DEVANAGARI_VOWELS = frozenset("अआइईउऊऋॠऌॡएऐओऔ")
_VOWEL_FAMILY = {
  "अ": "a", "आ": "a", "इ": "i", "ई": "i", "उ": "u", "ऊ": "u",
  "ऋ": "r", "ॠ": "r", "ऌ": "l", "ॡ": "l", "ए": "e", "ऐ": "ai", "ओ": "o", "औ": "au",
}
_STOP_NORM = {
  "ख": "क", "घ": "ग", "छ": "च", "झ": "ज", "ठ": "ट", "ढ": "ड",
  "ण": "न", "ञ": "न", "ङ": "न", "थ": "त", "ध": "द", "फ": "प", "भ": "ब", "श": "स", "ष": "स", "ळ": "ड",
}
_PIECE_PAT = re.compile(
  r"\[\[([^|\]]+)\|([^\]]+)\]\]|[\u0900-\u0963\u0969\u0971-\u097f\u1cd0-\u1cff\u0951\u0952\-ऽ]+"
)



def transform_padapatha_bodies(
  markdown_text: str,
  body_fn: Callable[[str], tuple[str, int]],
  *,
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """Apply ``body_fn(pp_core) -> (new_core, count)`` inside every ``पद-पाठः (यान्त्रिकः...)`` block."""
  total = 0

  def _tx(core: str) -> str:
    nonlocal total
    res, cnt = body_fn(core)
    total += cnt
    return res

  out = details_common.transform_top_level_details(
    markdown_text,
    body_transformer=_tx,
    title_pattern=r"पद-पाठः \(यान्त्रिकः.*",
    skip_js_includes=skip_js_includes,
    recursive=True,
  )
  return out, total


PP_HEADER_RE = re.compile(
  r"^पद-पाठः \(यान्त्रिकः(?:\s*-\s*(?!\s*\d+/\d+\s*व्यत्यस्त-स्वराः)[^)]+?)?(?:\s*-\s*(\d+)/(\d+)\s*व्यत्यस्त-स्वराः)?\)$"
)


_VP_VYAT_SUMMARY_RE = re.compile(r"\((\d+)/(\d+)\s*व्यत्यस्त-स्वराः\)")
_SUG_SPAN_RE = re.compile(r"\[\[([^|\]]+)\|([^\]]+)\]\]")


@dataclasses.dataclass(frozen=True)
class PadapathaItem:
  """One bullet entry from a ``पद-पाठः (यान्त्रिकः)`` block."""

  ar: str
  ref: str
  prov: str
  vyat: bool
  solid: bool


INHERITED_PADAPATHA_NOTE_RE = re.compile(
  r"^\(Non-differing pada-s from the almost identical ([^)]+)\)\s*$",
  re.MULTILINE,
)


def _no_punct_between(vp_work: str, pc_a: dict, pc_b: dict) -> bool:
  """Return True when only spaces/newlines/editorial notes (not clause punctuation) separate two tokens."""
  gap = vp_work[pc_a["end"]:pc_b["start"]]
  gap_clean = re.sub(r"\+\+\+.*?\+\+\+", "", gap, flags=re.S)
  return not re.search(r"[,;।॥?!\|०-९\d]", gap_clean)


def _extract_vp_pieces(vp_work: str) -> list[dict]:
  pieces = _accent_core.rec_extract_vp_pieces(vp_work)
  for pc in pieces:
    pc["keys"] = [tuple(k) for k in pc["keys"]]
  return pieces


def _flatten_pp_syllables(items: Sequence[PadapathaItem]) -> tuple[list, list, list, list]:
  ks, meta, refs, ars = _accent_core.rec_flatten_pp_syllables(list(items))
  return [tuple(x) for x in ks], [tuple(x) for x in meta], list(refs), list(ars)


def _pp_member_starts(items: Sequence[PadapathaItem]) -> set[int]:
  return set(_accent_core.rec_pp_member_starts(list(items)))


def _map_pp_to_vp_syllables(
  vp_work: str,
  vp_pieces: Sequence[dict],
  pp_keys: list,
  pp_meta: list,
  vp_keys: list,
  vp_meta: list,
  member_starts: AbstractSet[int] = frozenset(),
) -> list[list[tuple[int, ...]]]:
  raw = _accent_core.rec_map_pp_to_vp_syllables(vp_work, list(pp_keys), list(pp_meta), list(member_starts))
  return [[[tuple(s) for s in srcs] for srcs in pc_s] for pc_s in raw]


def _merged_valid_marks(
  pp_refs: list[str],
  pp_keys: list[tuple[str, str]],
  pc: dict,
  vsi: int,
  s1: int,
  s2: int,
  next_starts_av: bool,
  *,
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
  is_pAdAdi_s2: bool = True,
  extra_prev: Sequence[int] = (),
) -> tuple[set[str], str]:
  valid_list, pref = _accent_core.rec_merged_valid_marks(
    list(pp_refs),
    list(pp_keys),
    pc,
    vsi,
    s1,
    s2,
    next_starts_av,
    allow_8_2_6_ekadesha_svarita,
    prefer_8_2_6_svarita,
    is_pAdAdi_s2,
    list(extra_prev),
  )
  return set(valid_list), pref


def _skip_elided_avagraha_lead(pc: dict, it: PadapathaItem, si: int, vsi: int = 0) -> bool:
  old = pc["old"]
  if not (vsi == 0 and old.startswith("ऽ") and si == 0):
    return False
  if len(old) > 1 and old[1] in DEVANAGARI_VOWELS:
    return False
  return True


def reconcile_vp_suggestions(
  vp_body: str,
  items: Sequence[PadapathaItem],
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
) -> tuple[str, list[str]]:
  """Align ``विश्वास-प्रस्तुतिः`` against ``पद-पाठः (यान्त्रिकः)`` and add, unwrap, or update ``[[OLD|NEW]]`` spans."""
  return _accent_core.rec_reconcile_vp_suggestions(
    vp_body,
    list(items),
    list(extra_invalid_olds),
    allow_8_2_6_ekadesha_svarita,
    prefer_8_2_6_svarita,
  )


def fill_vp_accents_from_padapatha(
  vp_body: str,
  items: Sequence[PadapathaItem],
  *,
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
) -> tuple[str, list[tuple[str, int]]]:
  """Directly populate US accents (``᳓``/``᳙``) onto an unaccented ``विश्वास-प्रस्तुतिः`` body from ``items``."""
  return _accent_core.rec_fill_vp_accents_from_padapatha(
    vp_body,
    list(items),
    allow_8_2_6_ekadesha_svarita,
    prefer_8_2_6_svarita,
  )




def _is_direct_fill_vp_block(ps_stripped: str, vp_body: str, *, is_sb_cluster: bool) -> bool:
  """Return True when ``विश्वास-प्रस्तुतिः`` uses direct US accent fill rather than ``[[OLD|NEW]]`` suggestions."""
  if "[[" in vp_body:
    return False
  if "स्वराः व्यत्यस्ताः" in ps_stripped or "यन्त्र-स्वरः" in ps_stripped:
    return True
  return (not is_sb_cluster) and bool(_VP_VYAT_SUMMARY_RE.search(ps_stripped))


def _reconcile_markdown_blocks_once(
  markdown_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  skip_js_includes: bool = True,
  allow_8_2_6_ekadesha_svarita: bool | None = None,
  refill_direct_vp: bool = True,
  refresh_pp_summaries: bool = True,
  sync_vp_summaries: bool = False,
) -> tuple[str, list[str]]:
  """Execute one pass of :func:`reconcile_markdown_blocks`."""
  dmatches = details_common.parse_details(markdown_text, skip_js_includes=skip_js_includes, leaves_only=True)
  replacements: list[tuple[int, int, str]] = []
  all_logs: list[str] = []

  has_kanva_sb_doc = (
    "\u1cd8" in markdown_text
    or "<summary>C R Swaminathan</summary>" in markdown_text
    or "<summary>मूलम् - काण्व-ब्राह्मणम्</summary>" in markdown_text
  )
  _SB_MULA_TITLES = frozenset({
    "मूलम् - Weber",
    "मूलम् - श्रीधरादि",
    "मूलम् - माध्यन्दिन-ब्राह्मणम्",
    "मूलम् - काण्व-ब्राह्मणम्",
    "मूलम् - माध्यन्दिनम्",
    "मूलम् - काण्वम्",
  })
  for i, m in enumerate(dmatches):
    pp_hdr = m.title
    if not pp_hdr.startswith("पद-पाठः (यान्त्रिकः"):
      continue
    pp_shAkha, _, _ = parse_padapatha_header(pp_hdr)
    items = parse_padapatha_items(m.body)
    n_vyat = sum(1 for it in items if it.vyat)
    p_total = len(items)
    if refresh_pp_summaries and p_total > 0:
      expected_pp_hdr = format_padapatha_summary(n_vyat, p_total, shAkha_label=pp_shAkha)
      if expected_pp_hdr != pp_hdr:
        pp_open = " open" if "open" in m.attrs.lower().split() else ""
        replacements.append((m.start, m.end, f"<details{pp_open}><summary>{expected_pp_hdr}</summary>{m.body_raw}</details>"))
        all_logs.append(f"PP_HDR: {pp_hdr} -> {expected_pp_hdr}")

    # When a shared static file contains both an unqualified padapāṭha (for the primary VP)
    # and qualified padapāṭhas from secondary śākhās, skip VP reconciliation for the secondary ones.
    if pp_shAkha is not None:
      has_primary_pp = False
      for k in range(max(0, i - 6), min(len(dmatches), i + 6)):
        if k == i:
          continue
        kh = dmatches[k].title
        if kh.startswith("पद-पाठः (यान्त्रिकः") and parse_padapatha_header(kh)[0] is None:
          has_primary_pp = True
          break
      if has_primary_pp:
        continue

    is_sb_cluster = False
    for j in range(i - 1, max(-1, i - 12), -1):
      ps = dmatches[j].title_raw
      if ps.startswith("पद-पाठः (यान्त्रिकः"):
        if parse_padapatha_header(ps)[0] is not None:
          continue
        break
      if "\n##" in markdown_text[dmatches[j].end : m.start]:
        break
      if ps.strip() in _SB_MULA_TITLES or (
        ps == "मूलम्" and ("\u1cd8" in dmatches[j].body_raw or has_kanva_sb_doc)
      ):
        is_sb_cluster = True
      if ps.startswith("विश्वास-प्रस्तुतिः"):
        vp_m = dmatches[j]
        ps_stripped = vp_m.title
        vp_body = vp_m.body_raw
        allow_826 = is_sb_cluster if allow_8_2_6_ekadesha_svarita is None else allow_8_2_6_ekadesha_svarita
        if "स्वराः पूर्याः" in ps_stripped:
          break
        open_attr = " open" if "open" in vp_m.attrs.lower().split() else ""
        is_direct_vp = _is_direct_fill_vp_block(ps_stripped, vp_body, is_sb_cluster=is_sb_cluster)
        if not is_direct_vp and has_us_accents(vp_body):
          new_vp, vlogs = reconcile_vp_suggestions(
            vp_body,
            items,
            extra_invalid_olds=extra_invalid_olds,
            allow_8_2_6_ekadesha_svarita=allow_826,
          )
          new_ps = ps_stripped
          has_vyat_suffix = bool(_VP_VYAT_SUMMARY_RE.search(ps_stripped)) or "स्वराः व्यत्यस्ताः" in ps_stripped
          if (
            sync_vp_summaries
            and p_total > 0
            and "यन्त्र-स्वरः" not in ps_stripped
            and (is_sb_cluster or has_vyat_suffix or "[[" in new_vp)
          ):
            new_ps = format_suggested_vp_summary(ps_stripped, n_vyat, p_total)
          if new_vp != vp_body or new_ps != ps_stripped:
            hdr_out = new_ps if new_ps != ps_stripped else ps
            replacements.append((vp_m.start, vp_m.end, f"<details{open_attr}><summary>{hdr_out}</summary>{new_vp}</details>"))
            all_logs.extend(vlogs)
            if new_ps != ps_stripped:
              all_logs.append(f"VP_HDR: {ps_stripped} -> {new_ps}")
        elif refill_direct_vp and is_direct_vp:
          new_vp, unmapped = fill_vp_accents_from_padapatha(
            vp_body,
            items,
            allow_8_2_6_ekadesha_svarita=allow_826,
          )
          new_ps = format_filled_vp_summary(
            ps_stripped,
            n_vyat,
            p_total,
            mula_has_accents=("यन्त्र-स्वरः" not in ps_stripped),
          )
          if not unmapped and (new_vp != vp_body or new_ps != ps_stripped):
            replacements.append((vp_m.start, vp_m.end, f"<details{open_attr}><summary>{new_ps}</summary>{new_vp}</details>"))
            all_logs.append(f"REFILLED_VP: {ps_stripped} -> {new_ps}")
        break

  if not replacements:
    return markdown_text, []

  out = markdown_text
  for s, e, rep in sorted(replacements, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, all_logs


def reconcile_markdown_blocks(
  markdown_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  skip_js_includes: bool = True,
  allow_8_2_6_ekadesha_svarita: bool | None = None,
  refill_direct_vp: bool = True,
  refresh_pp_summaries: bool = True,
  sync_vp_summaries: bool = False,
  fixed_point: bool = False,
  max_passes: int = 5,
) -> tuple[str, list[str]]:
  """Reconcile paired ``विश्वास-प्रस्तुतिः`` and ``पद-पाठः (यान्त्रिकः)`` details blocks inside Markdown text.

  When ``sync_vp_summaries=True``, suggestion-mode ``विश्वास-प्रस्तुतिः`` headers in ŚB clusters,
  clusters with inline ``[[OLD|NEW]]`` spans, or headers already bearing a *vyatyasta* count suffix
  are also kept in sync via :func:`format_suggested_vp_summary`.
  When ``fixed_point=True``, iterates up to ``max_passes`` passes until a pass leaves the text unchanged.
  """
  if max_passes < 1:
    raise ValueError(f"max_passes must be >= 1, got {max_passes}")
  passes = max_passes if fixed_point else 1
  cur = markdown_text
  combined_logs: list[str] = []
  for _ in range(passes):
    nxt, logs = _reconcile_markdown_blocks_once(
      cur,
      extra_invalid_olds=extra_invalid_olds,
      skip_js_includes=skip_js_includes,
      allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
      refill_direct_vp=refill_direct_vp,
      refresh_pp_summaries=refresh_pp_summaries,
      sync_vp_summaries=sync_vp_summaries,
    )
    combined_logs.extend(logs)
    if nxt == cur:
      break
    cur = nxt
  return cur, combined_logs


def reconcile_and_sync_markdown_blocks(
  markdown_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  skip_js_includes: bool = True,
  allow_8_2_6_ekadesha_svarita: bool | None = None,
  refill_direct_vp: bool = True,
  max_passes: int = 5,
) -> tuple[str, list[str]]:
  """Run :func:`reconcile_markdown_blocks` to fixed point with ``पद-पाठः`` and ``विश्वास-प्रस्तुतिः`` summary sync."""
  return reconcile_markdown_blocks(
    markdown_text,
    extra_invalid_olds=extra_invalid_olds,
    skip_js_includes=skip_js_includes,
    allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
    refill_direct_vp=refill_direct_vp,
    refresh_pp_summaries=True,
    sync_vp_summaries=True,
    fixed_point=True,
    max_passes=max_passes,
  )


def sync_padapatha_summary_counts(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
) -> tuple[str, list[str]]:
  """Recompute ``N/M व्यत्यस्त-स्वराः`` headers on ``पद-पाठः (यान्त्रिकः...)`` blocks without editing bodies."""
  dmatches = details_common.parse_details(markdown_text, skip_js_includes=skip_js_includes, leaves_only=True)
  replacements: list[tuple[int, int, str]] = []
  logs: list[str] = []
  for m in dmatches:
    pp_hdr = m.title
    if not pp_hdr.startswith("पद-पाठः (यान्त्रिकः"):
      continue
    pp_shAkha, _, _ = parse_padapatha_header(pp_hdr)
    items = parse_padapatha_items(m.body)
    if not items:
      continue
    n_vyat = sum(1 for it in items if it.vyat)
    expected = format_padapatha_summary(n_vyat, len(items), shAkha_label=pp_shAkha)
    if expected != pp_hdr:
      open_attr = " open" if "open" in m.attrs.lower().split() else ""
      replacements.append((m.start, m.end, f"<details{open_attr}><summary>{expected}</summary>{m.body_raw}</details>"))
      logs.append(f"PP_HDR: {pp_hdr} -> {expected}")
  if not replacements:
    return markdown_text, []
  out = markdown_text
  for s, e, rep in sorted(replacements, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, logs


def sync_vp_summary_counts(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
  prefer_inline_suggestions: bool = False,
) -> tuple[str, list[str]]:
  """Recompute ``(N/M व्यत्यस्त-स्वराः)`` headers on ``विश्वास-प्रस्तुतिः`` blocks without editing bodies.

  - Counts inline ``[[OLD|NEW]]`` spans (excluding ``[[!!]]``) in each ``विश्वास-प्रस्तुतिः`` body, and pairs with
    the following non-included canonical ``पद-पाठः (यान्त्रिकः...)`` block's bullet count as denominator ``M``.
  - If no paired canonical ``पद-पाठः`` is present in the cluster outside ``js_include`` spans (``pp_total is None``),
    leaves the ``विश्वास-प्रस्तुतिः`` header untouched so clusters whose ``पद-पाठः`` lives inside a ``js_include`` are
    not miscounted.
  - By default (``prefer_inline_suggestions=False``), sets numerator ``N = pp_vyat`` (matching
    :func:`reconcile_markdown_blocks` and *padapāṭha* validation), handling sandhi-merged ``[[OLD|NEW]]`` spans and
    direct-fill / accepted clusters uniformly. When ``prefer_inline_suggestions=True``, falls back to ``n_sug`` if
    ``pp_vyat == 0`` and strips ``(N/M)`` when ``n_sug == 0`` on ŚB clusters.
  - Leaves ``यन्त्र-स्वरः``, ``स्वराः पूर्याः``, and plain headers with 0 suggestions untouched.
  """
  dmatches = details_common.parse_details(markdown_text, skip_js_includes=skip_js_includes, leaves_only=True)
  has_kanva_sb_doc = (
    "\u1cd8" in markdown_text
    or "<summary>C R Swaminathan</summary>" in markdown_text
    or "<summary>मूलम् - काण्व-ब्राह्मणम्</summary>" in markdown_text
  )
  sb_mula_titles = frozenset({
    "मूलम् - Weber",
    "मूलम् - श्रीधरादि",
    "मूलम् - माध्यन्दिन-ब्राह्मणम्",
    "मूलम् - काण्व-ब्राह्मणम्",
    "मूलम् - माध्यन्दिनम्",
    "मूलम् - काण्वम्",
  })
  replacements: list[tuple[int, int, str]] = []
  logs: list[str] = []

  for i, m in enumerate(dmatches):
    hdr = m.title
    if not hdr.startswith("विश्वास-प्रस्तुतिः"):
      continue
    if "यन्त्र-स्वरः" in hdr or "स्वराः पूर्याः" in hdr:
      continue
    body = m.body_raw
    n_sug = len(_SUG_SPAN_RE.findall(body))
    dm = _VP_VYAT_SUMMARY_RE.search(hdr)
    if dm is None and n_sug == 0:
      continue

    # Look ahead in the same cluster for a paired primary padapāṭha block & SB-cluster marker.
    pp_total: int | None = None
    pp_vyat = 0
    is_sb_cluster = False
    fallback_pp: tuple[int, int] | None = None
    for j in range(i + 1, min(len(dmatches), i + 12)):
      nh = dmatches[j].title
      if nh.startswith("विश्वास-प्रस्तुतिः") or "\n##" in markdown_text[m.end : dmatches[j].start]:
        break
      if nh in sb_mula_titles or (nh == "मूलम्" and ("\u1cd8" in dmatches[j].body_raw or has_kanva_sb_doc)):
        is_sb_cluster = True
      if nh.startswith("पद-पाठः (यान्त्रिकः"):
        shAkha, _, _ = parse_padapatha_header(nh)
        items = parse_padapatha_items(dmatches[j].body)
        if items:
          nv = sum(1 for it in items if it.vyat)
          if shAkha is None:
            pp_total, pp_vyat = len(items), nv
            break
          if fallback_pp is None:
            fallback_pp = (len(items), nv)
    if pp_total is None and fallback_pp is not None:
      pp_total, pp_vyat = fallback_pp

    if pp_total is None or pp_total <= 0:
      continue
    denom = pp_total

    if prefer_inline_suggestions and n_sug > 0:
      new_n = pp_vyat if pp_vyat > 0 else n_sug
    elif prefer_inline_suggestions and (is_sb_cluster or pp_vyat == 0):
      new_n = 0
    else:
      new_n = pp_vyat

    expected = format_suggested_vp_summary(hdr, new_n, denom)
    if expected != hdr:
      open_attr = " open" if "open" in m.attrs.lower().split() else ""
      replacements.append((m.start, m.end, f"<details{open_attr}><summary>{expected}</summary>{body}</details>"))
      logs.append(f"VP_HDR: {hdr} -> {expected}")

  if not replacements:
    return markdown_text, []
  out = markdown_text
  for s, e, rep in sorted(replacements, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, logs


def sync_padapatha_and_vp_summary_counts(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
  prefer_inline_suggestions: bool = False,
) -> tuple[str, list[str]]:
  """Sync both ``पद-पाठः (यान्त्रिकः...)`` and ``विश्वास-प्रस्तुतिः`` summary counts without editing bodies."""
  out1, logs1 = sync_padapatha_summary_counts(markdown_text, skip_js_includes=skip_js_includes)
  out2, logs2 = sync_vp_summary_counts(
    out1,
    skip_js_includes=skip_js_includes,
    prefer_inline_suggestions=prefer_inline_suggestions,
  )
  return out2, logs1 + logs2


DUAL_ACCENT_COMPOUND_HYPHEN_MAP: tuple[tuple[str, str], ...] = (
  ("बृ᳓हस्प᳓ति", "बृ᳓हस्-प᳓ति"),
  ("बृ᳓हस्प᳓ती", "बृ᳓हस्-प᳓ती"),
  ("बृ᳓हस्प᳓तय", "बृ᳓हस्-प᳓तय"),
  ("बृ᳓हस्प᳓ते", "बृ᳓हस्-प᳓ते"),
  ("व᳓नस्प᳓ति", "व᳓नस्-प᳓ति"),
  ("व᳓नस्प᳓तय", "व᳓नस्-प᳓तय"),
  ("व᳓नस्प᳓ती", "व᳓नस्-प᳓ती"),
  ("व᳓नस्प᳓ते", "व᳓नस्-प᳓ते"),
  ("द्या᳓वापृथिवी᳓", "द्या᳓वा-पृथिवी᳓"),
  ("द्या᳓वापृथिव्योः᳓", "द्या᳓वा-पृथिव्योः᳓"),
  ("द्या᳓वाक्षा᳓मा", "द्या᳓वा-क्षा᳓मा"),
  ("मित्रा᳓व᳓रुण", "मित्रा᳓-व᳓रुण"),
  ("न᳓राशं᳓स", "न᳓रा-शं᳓स"),
  ("माता᳓पित᳓र", "माता᳓-पित᳓र"),
  ("अग्नी᳓षो᳓म", "अग्नी᳓-षो᳓म"),
  ("ब्र᳓ह्मणस्प᳓ति", "ब्र᳓ह्मणस्-प᳓ति"),
  ("इ᳓न्द्रावि᳓ष्ण", "इ᳓न्द्रा-वि᳓ष्ण"),
  ("इ᳓न्द्रावा᳓यु", "इ᳓न्द्रा-वा᳓यु"),
  ("इ᳓न्द्राव᳓रुण", "इ᳓न्द्रा-व᳓रुण"),
  ("इ᳓न्द्रासो᳓म", "इ᳓न्द्रा-सो᳓म"),
  ("इ᳓न्द्रापू᳓ष", "इ᳓न्द्रा-पू᳓ष"),
  ("इ᳓न्द्राबृ᳓हस्प᳓ति", "इ᳓न्द्रा-बृ᳓हस्-प᳓ति"),
  ("उषा᳓सान᳓क्त", "उषा᳓सा-न᳓क्त"),
  ("राय᳓स्पो᳓ष", "राय᳓स्-पो᳓ष"),
  ("शु᳓नासी᳓र", "शु᳓ना-सी᳓र"),
)


def _hyphenate_dual_accent_body(
  body: str,
  mapping: Sequence[tuple[str, str]] = DUAL_ACCENT_COMPOUND_HYPHEN_MAP,
) -> tuple[str, int]:
  out_lines: list[str] = []
  changed = 0
  for ln in body.splitlines():
    if ln.startswith("- "):
      p_idx = ln.find("(")
      head, tail = (ln[:p_idx], ln[p_idx:]) if p_idx != -1 else (ln, "")
      new_head = head
      for old_s, new_s in mapping:
        if old_s in new_head:
          new_head = new_head.replace(old_s, new_s)
      if new_head != head:
        changed += 1
        ln = new_head + tail
    out_lines.append(ln)
  return "\n".join(out_lines), changed


def hyphenate_dual_accent_bullets(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
  mapping: Sequence[tuple[str, str]] = DUAL_ACCENT_COMPOUND_HYPHEN_MAP,
) -> tuple[str, int]:
  """Insert compound hyphens inside known dual-accent devatā-dvandva / vanaspati-class padapāṭha bullets.

  Leaves provenance parentheticals and (by default) ``<div class="js_include">...</div>`` spans untouched.
  """
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, 0
  return transform_padapatha_bodies(
    markdown_text,
    lambda body: _hyphenate_dual_accent_body(body, mapping=mapping),
    skip_js_includes=skip_js_includes,
  )


_NON_MULA_STAGE_RE = re.compile(
  r"\((?:उत्तरस्याम्|दक्षिणस्याम्|मध्ये|दश देवसेनाभ्यः)[^)]*\)|(?<!\[)\[[^\[\]]+\](?!\])"
)


def _split_toml_frontmatter(text: str) -> tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      lead_nl = "\n" * (len(parts[2]) - len(parts[2].lstrip("\n")))
      return "+++" + parts[1] + "+++" + lead_nl, parts[2].lstrip("\n")
  return "", text


def _mask_non_mula_spans(
  vp_body: str,
  mula_body: str = "",
  *,
  mask_stage_brackets: bool = True,
) -> tuple[str, list[tuple[str, str]]]:
  """Mask ``<div class="js_include">...</div>`` and non-``मूलम्`` stage-direction/anuṣaṅga brackets."""
  masks: list[tuple[str, str]] = []
  out = vp_body
  for s, e in reversed(find_js_include_spans(out)):
    tok = f"\x01JSMASK{len(masks)}\x02"
    masks.append((tok, out[s:e]))
    out = out[:s] + tok + out[e:]

  if mask_stage_brackets:
    mula_bare = bare_devanagari(mula_body) if mula_body else ""

    def _repl(m: re.Match) -> str:
      frag = m.group(0)
      frag_bare = bare_devanagari(frag)
      if frag_bare and mula_bare and frag_bare in mula_bare:
        return frag
      tok = f"\x01STMASK{len(masks)}\x02"
      masks.append((tok, frag))
      return tok

    out = _NON_MULA_STAGE_RE.sub(_repl, out)
  return out, masks


def _unmask_spans(text: str, masks: Sequence[tuple[str, str]]) -> str:
  out = text
  for tok, orig in reversed(masks):
    out = out.replace(tok, orig)
  return out


def _slice_items_for_partial_vp(items: Sequence[PadapathaItem], vp_masked: str) -> Sequence[PadapathaItem]:
  """Slice ``items`` to the prefix matching ``vp_masked`` when ``VP`` is an abbreviated pratīka (e.g. ``…``)."""
  vp_clean = re.sub(r"\+\+\+.*?\+\+\+", "", vp_masked, flags=re.S)
  vp_clean = re.sub(r"\[\[([^|\]]+)\|([^\]]+)\]\]", r"\1", vp_clean)
  vp_n = len(syllables_with_marks(vp_clean)[0])
  if vp_n == 0:
    return []
  pp_total = sum(len(syllables_with_marks(it.ref if it.ref != "?" else it.ar)[0]) for it in items)
  if pp_total - vp_n <= 3:
    return items
  cum = 0
  best_k = len(items)
  best_diff = abs(pp_total - vp_n)
  for k, it in enumerate(items, 1):
    cum += len(syllables_with_marks(it.ref if it.ref != "?" else it.ar)[0])
    diff = abs(cum - vp_n)
    if diff < best_diff:
      best_diff = diff
      best_k = k
  return items[:best_k]


def reconcile_vprastuti_and_tiikaa_texts(
  vprastuti_text: str,
  tiikaa_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  mask_stage_brackets: bool = True,
) -> tuple[str, list[str]]:
  """Reconcile a split ``vishvAsa-prastutiH`` file against its companion ``sarvASh_TIkAH`` (ṭīkā) file.

  In split Hugo corpus layouts:
  - ``vprastuti_text`` (``vishvAsa-prastutiH/<mantra>.md``) holds the reader-facing US-accented presentation text
    (optionally followed or wrapped by ``<div class="js_include">`` blocks, stage directions, or ``…`` pratīka abbreviations).
  - ``tiikaa_text`` (``sarvASh_TIkAH/<mantra>.md``, i.e. the ``टीका`` + ``मूलम्`` + ``पद-पाठः`` companion file)
    holds ``<details><summary>मूलम्</summary>``, ``<details><summary>पद-पाठः (यान्त्रिकः...)</summary>``, and commentaries.

  Only outer blocks outside ``<div class="js_include">...</div>`` are read from ``tiikaa_text`` and modified in ``vprastuti_text``.
  Stage-direction parentheses and single-bracketed anuṣaṅga supplements absent from ``मूलम्`` are masked during alignment,
  and abbreviated ``vprastuti_text`` prefixes are aligned against the matching prefix of ``पद-पाठः`` items.
  """
  tk_blocks = details_common.parse_details(tiikaa_text, skip_js_includes=True, leaves_only=True)
  m_pp = next((b for b in tk_blocks if b.title.startswith("पद-पाठः (यान्त्रिकः")), None)
  if m_pp is None:
    return vprastuti_text, []
  m_mula = next((b for b in tk_blocks if b.title.startswith("मूलम्")), None)
  mula_body = m_mula.body_raw if m_mula is not None else ""

  vp_hdr, vp_body = _split_toml_frontmatter(vprastuti_text)
  vp_masked, masks = _mask_non_mula_spans(vp_body, mula_body, mask_stage_brackets=mask_stage_brackets)
  if not has_us_accents(vp_masked):
    return vprastuti_text, []

  items = parse_padapatha_items(m_pp.body)
  sub_items = _slice_items_for_partial_vp(items, vp_masked)
  if not sub_items:
    return vprastuti_text, []

  new_masked, logs = reconcile_vp_suggestions(vp_masked, sub_items, extra_invalid_olds=extra_invalid_olds)
  new_vp_body = _unmask_spans(new_masked, masks)
  if new_vp_body == vp_body:
    return vprastuti_text, []
  return vp_hdr + new_vp_body, logs


def transform_outside_includes(text: str, fn: Callable[[str], str]) -> str:
  """Apply ``fn`` strictly to segments outside ``<div class="js_include">...</div>`` spans."""
  spans = sorted(find_js_include_spans(text))
  if not spans:
    return fn(text)
  out: list[str] = []
  last = 0
  for a, b in spans:
    if a > last:
      out.append(fn(text[last:a]))
    out.append(text[a:b])
    last = max(last, b)
  if last < len(text):
    out.append(fn(text[last:]))
  return "".join(out)


_YANTRA_PURE_VOC_SG_SET: frozenset[str] = frozenset({
  "अग्ने", "इन्द्र", "वरुण", "देव", "राजन्", "जातवेदः", "बृहस्पते", "प्रजापते",
  "पृथिवि", "सवितः", "वायो", "विष्णो", "सोम", "मघवन्", "शक्र", "रुद्र",
  "ब्रह्मन्", "भगवन्", "अश्विन्", "पूषन्", "वाचस्पते", "वनस्पते", "गृहपते", "विश्वकर्मन्",
  "देवि", "राज्ञि", "सरस्वति", "ओषधे", "अदिते", "इन्द्राणि", "वरुणानि", "अर्यमन्",
  "पते", "नृपते", "गोपते", "विश्पते", "भूतपते", "पशुपते", "क्षेत्रपते",
  "सखे", "ऋषे", "अद्रिवः", "हरिवः", "शचीवः", "वज्रिन्", "विभावसो",
})

_YANTRA_UPASARGA_SET: frozenset[str] = frozenset({
  "प्र", "परा", "अप", "सम्", "अनु", "अव", "निस्", "निर्", "निः", "दुस्", "दुर्", "दुः",
  "वि", "आ", "नि", "अधि", "अपि", "अति", "सु", "उत्", "उद्", "अभि", "प्रति", "परि", "उप",
})

_YANTRA_VOC_SANDHI_RULES: tuple[tuple[str, str, frozenset[str]], ...] = (
  (r"^अ[᳓᳙]ग्न$", "अग्ने", frozenset()),
  (r"^ओ[᳓᳙]षध$", "ओषधे", frozenset()),
  (r"^म[᳓᳙]घवन्न्$", "मघवन्", frozenset()),
  (r"^रा[᳓᳙]जन्न्$", "राजन्", frozenset()),
  (r"^राज[᳓᳙]न्न्$", "राजन्", frozenset()),
  (r"^स[᳓᳙]वित(?:र्|स्|ः)$", "सवितः", frozenset()),
  (r"^सवित[᳓᳙](?:र्|स्|ः)$", "सवितः", frozenset()),
  (r"^जा[᳓᳙]तवेद(?:ो|स्|ः|र्|)$", "जातवेदः", frozenset()),
  (r"^बृ[᳓᳙]हस्पत$", "बृहस्पते", frozenset()),
  (r"^प्र[᳓᳙]जापत$", "प्रजापते", frozenset()),
  (r"^प्रजा[᳓᳙]पत$", "प्रजापते", frozenset()),
  (r"^व[᳓᳙]नस्पत$", "वनस्पते", frozenset()),
  (r"^वा[᳓᳙]चस्पत$", "वाचस्पते", frozenset()),
  (r"^पृ[᳓᳙]थिव्य्$", "पृथिवि", frozenset({"पृथिवी", "पृथिवीः"})),
  (r"^दे[᳓᳙]व्य्$", "देवि", frozenset({"देवी", "देवीः"})),
  (r"^स[᳓᳙]रस्वत्य्$", "सरस्वति", frozenset({"सरस्वती", "सरस्वतीः"})),
  (r"^अ[᳓᳙]दित$", "अदिते", frozenset()),
)

def _yantra_gati_vp_regex(gati_bare: str) -> str:
  """Accented-only ``गति`` surface regex (never matches unaccented *yaṇ*-sandhi ``व्य्``/``न्य्``)."""
  mapping = {
    "सम्": r"(?:स[᳓᳙]म्|सं[᳓᳙]|स[᳓᳙]ञ्|स[᳓᳙]न्)",
    "निः": r"(?:नि[᳓᳙]ः|नि[᳓᳙]र्|नि[᳓᳙]ष्|नि[᳓᳙]स्|निः[᳓᳙])",
    "उत्": r"(?:उ[᳓᳙]त्|उ[᳓᳙]द्|उ[᳓᳙]ज्|उ[᳓᳙]च्)",
    "अभि": r"(?:अभि[᳓᳙]|अ᳓भि|अ᳓भ्य्)",
    "प्रति": r"प्र[᳓᳙]ति",
    "परि": r"(?:प[᳓᳙]रि|प᳓र्य्)",
    "अनु": r"(?:अ[᳓᳙]नु|अ᳓न्व्)",
    "अति": r"(?:अ[᳓᳙]ति|अ᳓त्य्)",
    "अधि": r"(?:अ[᳓᳙]धि|अ᳓ध्य्)",
    "अप": r"अ[᳓᳙]प",
    "अपि": r"(?:अ[᳓᳙]पि|अ᳓प्य्)",
    "अव": r"अ[᳓᳙]व",
    "उप": r"उ[᳓᳙]प",
    "प्र": r"प्र[᳓᳙]",
    "परा": r"परा[᳓᳙]",
    "वि": r"वि[᳓᳙]",
    "नि": r"नि[᳓᳙]",
    "आ": r"आ[᳓᳙]",
  }
  return mapping.get(gati_bare, re.escape(gati_bare))


def _yantra_verb_vp_regex(verb_bare: str) -> str:
  """Surface regex matching ``verb_bare`` with optional US marks and common final sandhi."""
  stem = verb_bare
  tail_pat = ""
  for suf, pat in (
    ("ताम्", r"(?:ताम्|तां)"),
    ("न्ति", r"(?:न्ति|न्त्य्|न्त)"),
    ("न्ते", r"(?:न्ते|न्त)"),
    ("न्तु", r"(?:न्तु|न्त्व्)"),
    ("स्व", r"(?:स्व|स्वा)"),
    ("म्", r"(?:म्|ं|न्|ञ्|ङ्|ँ)"),
    ("तु", r"(?:तु|त्व्)"),
    ("ति", r"(?:ति|त्य्)"),
    ("ते", r"(?:ते|त)"),
    ("हे", r"(?:हे|ह)"),
    ("वे", r"(?:वे|व)"),
    ("सि", r"(?:सि|स्य्)"),
    ("हि", r"(?:हि|ह्य्)"),
    ("धि", r"(?:धि|ध्य्)"),
  ):
    if stem.endswith(suf):
      stem = stem[: -len(suf)]
      tail_pat = pat
      break
  chars_pat = "".join(re.escape(ch) + r"[᳓᳙]?" for ch in stem)
  return (chars_pat + tail_pat + r"[᳓᳙]?") if tail_pat else chars_pat


def sync_yantra_vp_block(
  vp_body: str,
  pp_body: str,
  *,
  include_standalone_verbs: bool = True,
  pure_voc_set: AbstractSet[str] | None = None,
) -> tuple[str, dict[str, int]]:
  """Sync a de-novo ``विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)`` block against its paired ``पद-पाठः``.

  Updates:
  1. Main-clause ``गति`` + unaccented ``पा॰ ८.१.२८`` verb (strips udātta ``᳓`` on verb only; preserves ``पा॰ ८.२.४`` ``᳙``).
  2. Subordinate ``पा॰ ८.१.७१`` unaccented ``गति`` immediately before an accented verb.
  3. Non-pāda-initial ``पा॰ ८.१.१९`` unaccented vocatives (exact and unambiguous sandhi forms).
  4. Optional standalone non-pāda-initial ``पा॰ ८.१.२८`` unaccented verbs (skips word 0 of each pāda; preserves ``᳙``).
  """
  voc_set = _YANTRA_PURE_VOC_SG_SET if pure_voc_set is None else pure_voc_set
  items = parse_padapatha_items(pp_body)
  stats: dict[str, int] = {
    "vp_gati_verb_sync": 0,
    "vp_sub_gati_sync": 0,
    "vp_voc_exact_sync": 0,
    "vp_voc_sandhi_sync": 0,
    "vp_standalone_verb_sync": 0,
  }
  if not items:
    return vp_body, stats

  unacc_vocs: set[str] = set()
  unacc_verbs_8128: set[str] = set()
  accented_padas: set[str] = set()
  noninit_accented_padas: set[str] = set()
  accented_sandhi_stems: set[str] = set()
  main_gati_verbs: list[tuple[str, str]] = []
  sub_gati_verbs: list[tuple[str, str]] = []

  for i, it in enumerate(items):
    ref = it.ref.strip("* ")
    prov = it.prov or ""
    bare = bare_devanagari(ref).replace("-", "")
    has_acc = US_UDATTA in ref or US_SVARITA in ref
    if has_acc:
      accented_padas.add(bare)
      if bare.endswith("ः"):
        # Visarga drops before vowels / voiced consonants (e.g. जीवः᳓ एषः -> जीव᳓ एषः).
        accented_sandhi_stems.add(bare[:-1])
      if i > 0 and "पादादि" not in prov and "वाक्यादि" not in prov:
        noninit_accented_padas.add(bare)
    if not has_acc and "८.१.१९" in prov and bare in voc_set:
      unacc_vocs.add(bare)
    if not has_acc and "८.१.२८" in prov and "-" not in ref and bare:
      unacc_verbs_8128.add(bare)
    if i + 1 < len(items):
      nxt = items[i + 1]
      nxt_ref = nxt.ref.strip("* ")
      nxt_prov = nxt.prov or ""
      nxt_bare = bare_devanagari(nxt_ref).replace("-", "")
      nxt_acc = US_UDATTA in nxt_ref or US_SVARITA in nxt_ref
      if bare in _YANTRA_UPASARGA_SET and has_acc and not nxt_acc and "८.१.२८" in nxt_prov:
        main_gati_verbs.append((bare, nxt_bare))
      elif bare in _YANTRA_UPASARGA_SET and not has_acc and "८.१.७१" in prov and nxt_acc:
        sub_gati_verbs.append((bare, nxt_bare))

  new_body = vp_body

  # 1. Main-clause accented gati + unaccented verb (udātta-only strip; word boundary required)
  for gati_b, verb_b in main_gati_verbs:
    pat = re.compile(
      rf"(?:^|(?<=[\s।॥]))({_yantra_gati_vp_regex(gati_b)}\s*)({_yantra_verb_vp_regex(verb_b)})(?=\s|[।॥,]|$)"
    )

    def _deacc_verb(m: re.Match) -> str:
      g_part, v_part = m.group(1), m.group(2)
      if US_UDATTA not in v_part:
        return m.group(0)
      stats["vp_gati_verb_sync"] += 1
      return g_part + v_part.replace(US_UDATTA, "")

    new_body = pat.sub(_deacc_verb, new_body)

  # 2. Subordinate unaccented gati (८.१.७१) + accented verb (only when verb is accented)
  for gati_b, verb_b in sub_gati_verbs:
    pat = re.compile(
      rf"(?:^|(?<=[\s।॥]))({_yantra_gati_vp_regex(gati_b)})(\s*{_yantra_verb_vp_regex(verb_b)})(?=\s|[।॥,]|$)"
    )

    def _deacc_gati(m: re.Match) -> str:
      g_part, v_part = m.group(1), m.group(2)
      if (US_UDATTA not in g_part and US_SVARITA not in g_part) or (US_UDATTA not in v_part and US_SVARITA not in v_part):
        return m.group(0)
      stats["vp_sub_gati_sync"] += 1
      return g_part.replace(US_UDATTA, "").replace(US_SVARITA, "") + v_part

    new_body = pat.sub(_deacc_gati, new_body)

  # 3 & 4. Non-initial vocatives + optional standalone non-initial पा॰ ८.१.२८ verbs
  safe_standalone_verbs = (
    {v for v in unacc_verbs_8128 if v not in noninit_accented_padas and v not in accented_sandhi_stems}
    if include_standalone_verbs
    else set()
  )
  verb_sandhi_patterns: list[re.Pattern[str]] = [
    re.compile(rf"^{_yantra_verb_vp_regex(vb)}$") for vb in sorted(safe_standalone_verbs)
  ]
  if not unacc_vocs and not safe_standalone_verbs:
    return new_body, stats

  out_lines: list[str] = []
  for ln in new_body.splitlines(keepends=True):
    if US_UDATTA not in ln and US_SVARITA not in ln:
      out_lines.append(ln)
      continue
    segs = re.split(r"([।॥]+)", ln)
    new_segs: list[str] = []
    for seg in segs:
      if not seg or re.fullmatch(r"[।॥]+", seg):
        new_segs.append(seg)
        continue
      parts = re.split(r"(\s+)", seg)
      word_idx = 0
      for pi, part in enumerate(parts):
        if not part or part.isspace():
          continue
        is_first = word_idx == 0
        word_idx += 1
        if is_first or (US_UDATTA not in part and US_SVARITA not in part) or "+++" in part:
          continue
        m_p = re.match(r"^([^\s।॥,.;!?]+)([।॥,.;!?]*)$", part)
        if not m_p:
          continue
        tok, punct = m_p.group(1), m_p.group(2)
        bare = re.sub(r"[᳓᳙\-]", "", tok)
        if bare in unacc_vocs:
          parts[pi] = tok.replace(US_UDATTA, "").replace(US_SVARITA, "") + punct
          stats["vp_voc_exact_sync"] += 1
          continue
        matched_sandhi = False
        for rx, canon, blockers in _YANTRA_VOC_SANDHI_RULES:
          if canon in unacc_vocs and not (blockers & accented_padas) and re.match(rx, tok):
            parts[pi] = tok.replace(US_UDATTA, "").replace(US_SVARITA, "") + punct
            stats["vp_voc_sandhi_sync"] += 1
            matched_sandhi = True
            break
        if matched_sandhi:
          continue
        if "जातवेदः" in unacc_vocs and tok.startswith("जा᳓तवेदो᳓"):
          parts[pi] = "जातवेदो᳓" + tok[len("जा᳓तवेदो᳓") :] + punct
          stats["vp_voc_sandhi_sync"] += 1
          continue
        if (
          "इन्द्र" in unacc_vocs
          and "इन्द्रः" not in accented_padas
          and "इन्द्रा" not in accented_padas
          and re.match(r"^इ᳓न्द्र(?:ा|ो|े|ै|ौ|र्)", tok)
          and tok not in ("इ᳓न्द्रेण", "इ᳓न्द्रस्य", "इ᳓न्द्राय", "इ᳓न्द्रात्", "इ᳓न्द्रम्", "इ᳓न्द्राग्नि", "इ᳓न्द्राग्नी")
        ):
          parts[pi] = "इन्द्र" + tok[len("इ᳓न्द्र") :] + punct
          stats["vp_voc_sandhi_sync"] += 1
          continue
        if safe_standalone_verbs and US_UDATTA in tok:
          if bare in safe_standalone_verbs or any(vp_rx.match(tok) for vp_rx in verb_sandhi_patterns):
            parts[pi] = tok.replace(US_UDATTA, "") + punct
            stats["vp_standalone_verb_sync"] += 1
      new_segs.append("".join(parts))
    out_lines.append("".join(new_segs))
  return "".join(out_lines), stats


def _resolve_include_url_local(url: str, hugo_base_dir: str) -> str | None:
  clean = url.strip().split("#", 1)[0].split("?", 1)[0]
  if not clean.startswith("/"):
    return None
  parts = clean.lstrip("/").split("/", 1)
  if len(parts) != 2:
    return None
  repo, rel = parts
  for sub in ("static", "content"):
    cand = os.path.join(hugo_base_dir, repo, sub, rel)
    if os.path.isfile(cand):
      return cand
    if os.path.isfile(cand + ".md"):
      return cand + ".md"
  return None


def sync_yantra_vp_markdown(
  markdown_text: str,
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  static_text_cache: dict[str, str] | None = None,
  include_standalone_verbs: bool = True,
  prefer_summary_substring: str = "पैप्पलादम्",
) -> tuple[str, dict[str, int]]:
  """Sync all ``विश्वास-प्रस्तुतिः ... (यन्त्र-स्वरः)`` blocks in ``markdown_text`` outside ``js_include`` spans.

  Pairs each VP block with either its inline ``पद-पाठः (यान्त्रिकः...)`` block or the resolved
  ``<div class="js_include" url="...">`` companion file (preferring ``prefer_summary_substring``).
  """
  totals: dict[str, int] = {
    "vp_gati_verb_sync": 0,
    "vp_sub_gati_sync": 0,
    "vp_voc_exact_sync": 0,
    "vp_voc_sandhi_sync": 0,
    "vp_standalone_verb_sync": 0,
  }
  if "यन्त्र-स्वरः" not in markdown_text:
    return markdown_text, totals
  cache = {} if static_text_cache is None else static_text_cache
  inc_spans = sorted(find_js_include_spans(markdown_text))

  def _in_inc(pos: int) -> bool:
    for a, b in inc_spans:
      if a <= pos < b:
        return True
      if a > pos:
        break
    return False

  all_leaves = details_common.parse_details(markdown_text, skip_js_includes=True, leaves_only=True)
  vp_matches = [b for b in all_leaves if "विश्वास-प्रस्तुतिः" in b.title and "यन्त्र-स्वरः" in b.title]
  if not vp_matches:
    return markdown_text, totals

  inline_pps = [b for b in all_leaves if b.title.startswith("पद-पाठः (यान्त्रिकः")]
  replacements: list[tuple[int, int, str]] = []
  for vi, vm in enumerate(vp_matches):
    w_start = vm.end
    w_end = vp_matches[vi + 1].start if vi + 1 < len(vp_matches) else len(markdown_text)
    pp_body: str | None = None
    for pm in inline_pps:
      if w_start <= pm.start < w_end:
        pp_body = pm.body_raw
        break
    if pp_body is None:
      for inc_blk in include_seeker.parse_js_includes(markdown_text[w_start:w_end], recursive=True, require_url=True):
        resolved = _resolve_include_url_local(inc_blk.url, hugo_base_dir)
        if resolved and os.path.isfile(resolved):
          stxt = cache.get(resolved)
          if stxt is None:
            with open(resolved, encoding="utf-8") as fh:
              stxt = fh.read()
            cache[resolved] = stxt
          cand: str | None = None
          for spm in details_common.parse_details(stxt, skip_js_includes=False, leaves_only=True):
            ss = spm.title
            if ss.startswith("पद-पाठः (यान्त्रिकः"):
              if prefer_summary_substring and prefer_summary_substring in ss:
                cand = spm.body_raw
                break
              if cand is None:
                cand = spm.body_raw
          if cand is not None:
            pp_body = cand
            break
    if pp_body is None:
      continue
    old_vp = vm.body_raw
    new_vp, st = sync_yantra_vp_block(old_vp, pp_body, include_standalone_verbs=include_standalone_verbs)
    for k, v in st.items():
      totals[k] += v
    if new_vp != old_vp:
      replacements.append((vm.body_start, vm.close_start, new_vp))

  if not replacements:
    return markdown_text, totals
  out: list[str] = []
  pos = 0
  for a, b, rep in replacements:
    out.append(markdown_text[pos:a])
    out.append(rep)
    pos = b
  out.append(markdown_text[pos:])
  return "".join(out), totals


# --- Rust core delegation (overrides pure functions when extension is available) ---


# --- Direct Rust core delegation ---
def clean_vs_summary(title: str) -> str:
    return _accent_core.rec_clean_vs_summary(title)

def has_us_accents(text: str) -> bool:
    return _accent_core.rec_has_us_accents(text)

def sanitize_us_accents(text: str) -> str:
    return _accent_core.rec_sanitize_us_accents(text)

def bare_devanagari(text: str) -> str:
    return _accent_core.rec_bare_devanagari(text)

def syllables_with_marks(text: str):
    ks, mks = _accent_core.rec_syllables_with_marks(text)
    return [tuple(x) for x in ks], list(mks)

def apply_marks_to_token(tok: str, new_marks):
    return _accent_core.rec_apply_marks_to_token(tok, list(new_marks))

def is_solid_provenance(prov: str) -> bool:
    return _accent_core.rec_is_solid_provenance(prov)

def get_inherited_padapatha_source(pp_body: str):
    return _accent_core.rec_get_inherited_padapatha_source(pp_body)

def split_padapatha_line_comment(line: str):
    return _accent_core.rec_split_padapatha_line_comment(line)

def parse_padapatha_header(header: str):
    return _accent_core.rec_parse_padapatha_header(header)

def _coerce_item(it):
    if isinstance(it, PadapathaItem):
        return it
    return PadapathaItem(ar=it.ar, ref=it.ref, prov=it.prov, vyat=it.vyat, solid=it.solid)

def parse_padapatha_items(pp_body: str):
    return [_coerce_item(x) for x in _accent_core.rec_parse_padapatha_items(pp_body)]

def format_padapatha_summary(n_vyat: int, p_total: int, *, shAkha_label: str | None = None) -> str:
    return _accent_core.rec_format_padapatha_summary(n_vyat, p_total, shAkha_label)

def format_filled_vp_summary(orig_summary: str, n_vyat: int, p_total: int, *, mula_has_accents: bool = True) -> str:
    return _accent_core.rec_format_filled_vp_summary(orig_summary, n_vyat, p_total, mula_has_accents)

def format_suggested_vp_summary(orig_summary: str, n_vyat: int, p_total: int) -> str:
    return _accent_core.rec_format_suggested_vp_summary(orig_summary, n_vyat, p_total)

def unwrap_stale_suggestions(vp_body: str, items, *, extra_invalid_olds=frozenset()):
    return _accent_core.rec_unwrap_stale_suggestions(vp_body, list(items), list(extra_invalid_olds))

def normalize_vp_bolding_splits(vp_text: str):
    return _accent_core.rec_normalize_vp_bolding_splits(vp_text)

def find_js_include_spans(markdown_text: str):
    return _accent_core.rec_find_js_include_spans(markdown_text)
