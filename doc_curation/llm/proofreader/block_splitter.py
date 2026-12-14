"""Sense-unit block splitter and ``विश्वास-प्रस्तुतिः`` + ``मूलम्`` builder
implementing the ``/text_to_blocks`` skill.

Deterministic daṇḍa splitting, akṣara/metre checks, structural line splitting,
and Tests 1–5 grouping are ported to Rust (``doc_curation._core``). Optional
local ONNX hyphenator pre-splitting and ``ProofreaderBackend`` LLM refinement
stay as Python glue.
"""
from __future__ import annotations

import json
import regex
from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent

from md_curation.content_processor.details import common as details_common
from doc_curation.sanskrit.hyphenator import hyphene
from doc_curation import _core
from .backend import ProofreaderBackend, proofread_text

_ANNO_RE = regex.compile(r"\+\+\+\((.*?)\)\+\+\+", flags=regex.DOTALL)
_PURE_REF_RE = regex.compile(r"^(?:[\u0905-\u0939]\.\s*)?[\s०-९0-9।॥.\-–—()\[\],]+$")
_GRETIL_PADA_HALF_RE = regex.compile(r"॥\s*॥\s*[०-९0-9,।\.]+(?:अब्|ab)[।॥]?\s*$")
_ENDS_DOUBLE_DANDA_RE = regex.compile(
  r"(?:॥[\s०-९0-9()\[\].।॥\-–—ॐ]*(?:[\u0905-\u0939]\.\s*[०-९0-9]+[\s।॥]*)?"
  r"|[०-९0-9]+॥(?:\s*ॐ\s*॥)?|"
  r"॥\s*॥\s*[०-९0-9,।\.]+(?:च्द्|एफ़|एफ्|एf|cd|ef)[।॥]?)"
  r"(?:\s*\([^()\n]{1,40}\))?\s*$"
)
_NUMBERED_DOUBLE_DANDA_RE = regex.compile(
  r"(?:॥[\s०-९0-9()\[\].।॥\-–—]*(?:[\u0905-\u0939]\.\s*)?[०-९0-9][\s०-९0-9()\[\].।॥\-–—ॐ]*"
  r"|[।॥][\s०-९0-9()\[\].\-–—]*(?:[\u0905-\u0939]\.\s*)?[०-९0-9][\s०-९0-9()\[\].\-–—]*॥(?:\s*ॐ\s*॥)?"
  r"|[०-९0-9]+॥(?:\s*ॐ\s*॥)?"
  r"|॥\s*॥\s*[०-९0-9,।\.]+(?:च्द्|एफ़|एफ्|एf|cd|ef)[।॥]?)"
  r"(?:\s*\([^()\n]{1,40}\))?\s*$"
)
_FRONTMATTER_RE = regex.compile(r"\A(?:\+\+\+.*?\n\+\+\+|---.*?\n---)[ \t]*\n?", flags=regex.DOTALL)


def _akshara_count(text: str) -> int:
  return _core.bs_akshara_count(text)


def _is_speaker_line(seg: str) -> bool:
  return _core.bs_is_speaker_line(seg)


def split_into_danda_segments(text: str) -> list[str]:
  return list(_core.bs_split_into_danda_segments(text))


def _is_prose_formula_seg(seg: str) -> bool:
  return _core.bs_is_prose_formula_seg(seg)


def _is_prose_yajus_pair(seg_a: str, seg_b: str) -> bool:
  return _core.bs_is_prose_yajus_pair(seg_a, seg_b)


def _is_metrical_pair(seg_a: str, seg_b: str) -> bool:
  if _core.bs_is_metrical_pair(seg_a, seg_b):
    return True
  if _is_speaker_line(seg_a) or _is_speaker_line(seg_b) or _is_prose_yajus_pair(seg_a, seg_b):
    return False
  clean_a = regex.sub(r"\[\[[^\]]*\]\]|\[\^[^\]]+\]|\*", "", regex.sub(r"\[\[[^|\]]*\|([^\]]*)\]\]", r"\1", seg_a))
  clean_b = regex.sub(r"\[\[[^\]]*\]\]|\[\^[^\]]+\]|\*", "", regex.sub(r"\[\[[^|\]]*\|([^\]]*)\]\]", r"\1", seg_b))
  va, vb = _akshara_count(clean_a), _akshara_count(clean_b)
  if 10 <= va <= 46 and 10 <= vb <= 46 and abs(va - vb) <= 6 and "," not in clean_a and ";" not in clean_a and "," not in clean_b and ";" not in clean_b:
    try:
      from chandas import svat_identifier, to_pattern_lines
      pl = to_pattern_lines([accent.strip_accents(clean_a), accent.strip_accents(clean_b)])
      res = svat_identifier.IdentifyFromPatternLines(pl)
      if res and res.get("exact"):
        return True
    except Exception:
      pass
  return False


def _verse_chain_length(segments: list[str], start: int) -> int:
  return _core.bs_verse_chain_length(list(segments), start)


def re_is_metrical(seg_a: str, seg_b: str) -> bool:
  return _core.bs_re_is_metrical(seg_a, seg_b)


def has_genuine_iti(seg: str, *, use_local_hyphenator: bool = True, precomputed_words: list[str] | None = None) -> bool:
  if _core.bs_is_genuine_iti(seg):
    return True
  if not use_local_hyphenator:
    return False
  if precomputed_words is not None:
    return "iti" in precomputed_words
  no_anno = _ANNO_RE.sub(" ", seg)
  bare = accent.strip_accents(no_anno).replace("_", " ")
  try:
    bare = hyphene(bare, clause_newlines=False)
  except Exception:
    return False
  slp = sanscript.transliterate(bare, sanscript.DEVANAGARI, sanscript.SLP1)
  return "iti" in [w.strip("-–'Z") for w in regex.split(r"[\s\-–]+", regex.sub(r"[^a-zA-Z'Z\-–\s]", " ", slp)) if w.strip("-–'Z")]


def _refine_merges_with_llm(
  segments: list[str],
  base_merges: list[bool],
  translation_hint: str,
  backend: ProofreaderBackend,
) -> list[bool]:
  seg_lines = "\n".join(f"[SEG {idx}] {s}" for idx, s in enumerate(segments))
  prompt = (
    "You are splitting Sanskrit segments into minimal self-contained sense-unit blocks.\n"
    "Never retype text. Inspect the numbered Sanskrit segments and translation below, and reply ONLY with JSON:\n"
    '{"merge_after": [<0-based indices i where SEG i and SEG i+1 belong in the SAME sense-unit block>]}\n\n'
    f"SEGMENTS:\n{seg_lines}\n\nTRANSLATION:\n{translation_hint.strip()}"
  )
  try:
    reply, _ = backend.generate_content(prompt)
    cleaned = regex.sub(r"^\s*```(?:json)?\s*|\s*```\s*$", "", reply.strip())
    idxs = {int(x) for x in json.loads(cleaned).get("merge_after", [])}
    return [base_merges[i] or (i in idxs) for i in range(len(base_merges))]
  except Exception:
    return base_merges


def _group_units_with_flags(
  segments: list[str],
  *,
  use_local_hyphenator: bool = True,
  backend: ProofreaderBackend | None = None,
  translation_hint: str = "",
  allow_metrical_merge: bool = True,
) -> list[tuple[str, bool]]:
  if len(segments) <= 1:
    return [(segments[0], False)] if segments else []

  n = len(segments)
  hyphenated_segs: list[str | None] | None = None
  if use_local_hyphenator and not (allow_metrical_merge and backend is None and n == 2 and not regex.search(r"[\u0951-\u0954\u1cd0-\u1cff]", segments[0] + segments[1]) and _NUMBERED_DOUBLE_DANDA_RE.search(segments[1].rstrip()) and _is_metrical_pair(segments[0], segments[1])):
    skip_feat_hyp = [False] * n
    if allow_metrical_merge and backend is None:
      k = 0
      while k < n - 1:
        s0, s1 = segments[k].rstrip(), segments[k + 1].rstrip()
        if (
          not regex.search(r"[\u0951-\u0954\u1cd0-\u1cff]", s0 + s1)
          and not _is_speaker_line(s0)
          and not _is_speaker_line(s1)
          and (s0.endswith("।") or _GRETIL_PADA_HALF_RE.search(s0) or (_ENDS_DOUBLE_DANDA_RE.search(s0) and not _NUMBERED_DOUBLE_DANDA_RE.search(s0)))
          and _NUMBERED_DOUBLE_DANDA_RE.search(s1)
          and _is_metrical_pair(s0, s1)
        ):
          skip_feat_hyp[k] = True
          skip_feat_hyp[k + 1] = True
          k += 2
        else:
          k += 1
    hyphenated_segs = []
    for idx, s in enumerate(segments):
      if skip_feat_hyp[idx] or _is_speaker_line(s):
        hyphenated_segs.append(None)
      else:
        bare = accent.strip_accents(_ANNO_RE.sub(" ", s)).replace("_", " ")
        try:
          hyphenated_segs.append(hyphene(bare, clause_newlines=False))
        except Exception:
          hyphenated_segs.append(None)

  merge_after, verse_merge = _core.bs_group_units_merges(
    list(segments),
    hyphenated_segs=hyphenated_segs,
    allow_metrical_merge=allow_metrical_merge,
  )
  merge_after = list(merge_after)
  verse_merge = list(verse_merge)

  if backend is not None and translation_hint.strip():
    merge_after = _refine_merges_with_llm(segments, merge_after, translation_hint, backend)

  blocks: list[tuple[str, bool]] = []
  buf = [segments[0]]
  is_verse_buf = False
  for idx_m, m_flag in enumerate(merge_after):
    if m_flag:
      buf.append(segments[idx_m + 1])
      if verse_merge[idx_m]:
        is_verse_buf = True
    else:
      blocks.append((("  \n" if is_verse_buf else " ").join(buf), is_verse_buf))
      buf = [segments[idx_m + 1]]
      is_verse_buf = False
  blocks.append((("  \n" if is_verse_buf else " ").join(buf), is_verse_buf))
  return blocks


def group_sense_unit_blocks(
  segments: list[str],
  *,
  use_local_hyphenator: bool = True,
  backend: ProofreaderBackend | None = None,
  translation_hint: str = "",
  allow_metrical_merge: bool = True,
) -> list[str]:
  return [
    txt for txt, _ in _group_units_with_flags(
      segments,
      use_local_hyphenator=use_local_hyphenator,
      backend=backend,
      translation_hint=translation_hint,
      allow_metrical_merge=allow_metrical_merge,
    )
  ]


def _split_structural_lines(chunk: str) -> list[tuple[str, str]]:
  return [tuple(x) for x in _core.bs_split_structural_lines(chunk)]


def text_to_vipra_mula_blocks(
  content: str,
  *,
  use_local_hyphenator: bool = True,
  backend: ProofreaderBackend | None = None,
  clause_newlines: bool = True,
  convert_vedic_to_us: bool = True,
) -> str:
  """Convert bare Sanskrit Markdown paragraphs into sense-unit ``विश्वास-प्रस्तुतिः`` +
  ``मूलम्`` blocks per ``/text_to_blocks``."""
  fm_match = _FRONTMATTER_RE.match(content)
  prefix = fm_match.group(0) if fm_match else ""
  body_content = content[len(prefix):] if fm_match else content

  def _is_verse_like_block(unit_text: str) -> bool:
    s = unit_text.strip()
    lines = [ln.strip() for ln in s.splitlines() if ln.strip()]
    if _NUMBERED_DOUBLE_DANDA_RE.search(s) and len(lines) <= 6 and all(len(ln) <= 120 for ln in lines):
      if s.count("।") <= 3 and "," not in s and ";" not in s:
        return True
    unit_segs = split_into_danda_segments(s)
    if len(unit_segs) >= 2 and any(seg.strip().endswith("।") for seg in unit_segs[:-1]) and _ENDS_DOUBLE_DANDA_RE.search(unit_segs[-1].strip()):
      return _is_metrical_pair(unit_segs[0], unit_segs[1]) if len(unit_segs) == 2 else _verse_chain_length(unit_segs, 0) == len(unit_segs)
    return False

  def _append_orphan_ref_to_last_block(out_parts: list[str], ref_txt: str) -> bool:
    for idx in range(len(out_parts) - 1, -1, -1):
      if out_parts[idx].lstrip().startswith("#"):
        return False
      if "मूलम्" in out_parts[idx]:
        updated_para = details_common.replace_detail_blocks(
          out_parts[idx],
          lambda b: f"{b.raw[: b.close_start - b.start].rstrip()} {ref_txt}\n</details>",
          title_pattern="मूलम्",
          skip_js_includes=False,
          recursive=True,
          require_summary=True,
        )
        if updated_para != out_parts[idx]:
          out_parts[idx] = updated_para
          return True
    return False

  top_spans = details_common.split_details_and_gaps(body_content, skip_js_includes=False)
  out_paras: list[str] = []
  for span_idx, (blk, seg) in enumerate(top_spans):
    if blk is not None:
      out_paras.append(blk.raw)
      continue
    has_next_detail = span_idx + 1 < len(top_spans) and top_spans[span_idx + 1][0] is not None
    chunks = regex.split(r"(\n\s*\n+)", seg)
    last_nonempty_chunk_idx = max((idx for idx, ch in enumerate(chunks) if ch.strip()), default=-1)
    for ch_idx, chunk in enumerate(chunks):
      cs = chunk.strip()
      if not cs or chunk.lstrip().startswith("<details") or regex.match(r"^(?:\+\+\+|---)(?:\s*$|\n)", cs) or regex.match(r"^\[\^[^\]\n]+\]:", cs):
        out_paras.append(chunk)
        continue
      if chunk.lstrip().startswith("#") and "\n" not in cs:
        out_paras.append(chunk)
        continue
      if _PURE_REF_RE.fullmatch(cs) and _append_orphan_ref_to_last_block(out_paras, cs):
        if out_paras and not out_paras[-1].strip():
          out_paras.pop()
        continue
      if not regex.search(r"[\u0905-\u0939]", chunk):
        out_paras.append(chunk)
        continue
      if has_next_detail and ch_idx == last_nonempty_chunk_idx and _is_speaker_line(cs):
        out_paras.append(chunk)
        continue
      rendered_parts: list[str] = []
      for kind, body in _split_structural_lines(chunk):
        if kind in ("heading", "colophon"):
          rendered_parts.append(body)
          continue
        if not body.strip():
          continue
        segs = split_into_danda_segments(body.strip())
        units = _group_units_with_flags(segs, use_local_hyphenator=use_local_hyphenator, backend=backend)
        for unit, verse_flag in units:
          if not regex.search(r"[\u0905-\u0939]", unit):
            if unit.strip():
              rendered_parts.append(unit.strip())
            continue
          mula_txt = regex.sub(r"[ \t]{2,}(?!\n)", " ", _ANNO_RE.sub("", unit)).strip()
          vp_txt = unit.strip()
          is_verse = verse_flag or _is_verse_like_block(unit)
          if convert_vedic_to_us and regex.search(r"[\u0951\u0952]", vp_txt):
            vp_txt = accent.to_US_accents(vp_txt, pauses=r"[।॥,;]+")
          if backend is not None:
            vp_txt = proofread_text(vp_txt, backend=backend, clause_newlines=(clause_newlines and not is_verse), suggest_corrections=False)
          elif use_local_hyphenator:
            vp_txt = hyphene(vp_txt, clause_newlines=(clause_newlines and not is_verse))
          if mula_txt.strip():
            rendered_parts.append(
              f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp_txt}\n</details>\n\n"
              f"<details><summary>मूलम्</summary>\n\n{mula_txt}\n</details>"
            )
          else:
            rendered_parts.append(
              f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp_txt}\n</details>"
            )
      out_paras.append("\n\n".join(rendered_parts))
  rendered = prefix + "".join(out_paras)
  return regex.sub(r"(?m)^[ \t]+(?=</?(?:details|summary)\b)", "", rendered)


def wrap_bare_verse_gaps_to_clusters(
  content: str,
  *,
  wrap_sarvash_tikah: bool = True,
  open_closed_vp: bool = True,
  strip_pages_from_vp: bool = True,
  extra_headings: list[str] | None = None,
  speaker_re: str | None = None,
  colophon_re: str | None = None,
  mangala_re: str | None = None,
) -> tuple[str, dict]:
  """Wrap bare Sanskrit verse stanzas outside ``<details>`` into ``विश्वास-प्रस्तुतिः`` + ``मूलम्`` clusters (Rust-backed)."""
  return _core.bs_wrap_bare_verse_gaps_to_clusters(
    content,
    wrap_sarvash_tikah=wrap_sarvash_tikah,
    open_closed_vp=open_closed_vp,
    strip_pages_from_vp=strip_pages_from_vp,
    extra_headings=extra_headings,
    speaker_re=speaker_re,
    colophon_re=colophon_re,
    mangala_re=mangala_re,
  )
