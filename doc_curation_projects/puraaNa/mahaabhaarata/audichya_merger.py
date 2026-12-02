"""Rename ``goraxapura-pAThaH`` to ``audIchya-pAThaH``, suffix existing
Gorakhpur blocks with ``(गोरक्षपुर-पाठः)``, and incorporate
``nIla-kaNTha-chatur-dharaH`` (commentary + differing mūla + extra verses/chapters).

Reuses:
- :mod:`doc_curation.md.content_processor.commentary.sarva_merger`
  (cluster parsing, monotonic Viterbi DP, non-destructive insertion)
- :mod:`doc_curation.md.content_processor.details.common`
- :mod:`doc_curation.md.library.arrangement`
- :func:`doc_curation.sanskrit.hyphenator.hyphene` (loaded lazily only for unmatched NK verses)
"""
from __future__ import annotations

import argparse
from concurrent.futures import ProcessPoolExecutor
import dataclasses
import logging
from pathlib import Path
import re
import shutil
from typing import Dict, List, Optional, Sequence, Tuple

from indic_transliteration import sanscript

from doc_curation.md.content_processor.commentary import sarva_merger
from doc_curation.md.content_processor.commentary.lemma_aligner import strip_frontmatter
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.library import arrangement

logger = logging.getLogger(__name__)

VYASA_DIR = Path("/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH")
GP_ROOT = VYASA_DIR / "goraxapura-pAThaH"
NK_ROOT = VYASA_DIR / "nIla-kaNTha-chatur-dharaH"
AUDICHYA_ROOT = VYASA_DIR / "audIchya-pAThaH"

SPECIAL_SUBDIRS = frozenset(
  ("TIkA", "meta", "vishvAsaH", "01_bhUShaNam", "articles", "00", "02_dIdhiti-sheShaH")
)

GP_RENAME_PAIRS: Tuple[Tuple[str, str], ...] = (
  ("मूलम्", "मूलम् (गोरक्षपुर-पाठः)"),
  ("मूलम् (वचनम्)", "मूलम् (वचनम्) (गोरक्षपुर-पाठः)"),
  ("मूलम् (समाप्तिः)", "मूलम् (समाप्तिः) (गोरक्षपुर-पाठः)"),
  ("अनुवाद (हिन्दी)", "अनुवाद (हिन्दी) (गोरक्षपुर-पाठः)"),
  ("अनुवाद (हिन्दी - समाप्ति)", "अनुवाद (हिन्दी - समाप्ति) (गोरक्षपुर-पाठः)"),
  ("सूचना (हिन्दी)", "सूचना (हिन्दी) (गोरक्षपुर-पाठः)"),
)
GP_RENAME_MAP: Dict[str, str] = dict(GP_RENAME_PAIRS)

NK_MULA_TITLE = "मूलम् (नील-कण्ठ-पाठः)"
NK_COMM_TITLE = "नील-कण्ठ–चतुर्-धरः"
NK_EXTRA_VP_TITLE = "विश्वास-प्रस्तुतिः - अधिकः पाठः (नील-कण्ठ-पाठः)"

_DEV_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")
_SPEAKER_PREFIX_RE = re.compile(
  r"^\s*(?:[\u0900-\u097f\-–—]+\s+){0,3}[\u0900-\u097f\-–—]*"
  r"(?:उवाच|[\u0941\u0942\u094b]वाच|ऊचुः|उचुः|[\u0941\u0942\u094b]चुः|ऊचतुः|[\u0941\u0942]चतुः|आह)\s*[।॥\s—–\-]*",
)
_DEV_STRIP_RE = re.compile(
  r"[\u200b\u200c\u200d\ufeffऽ।॥.,;:!?—–\-()\[\]\"'“”‘’*_/\\`+|\s0-9०-९]+"
)


def to_dev_digits(num: int | str, width: int = 0) -> str:
  s = str(num).zfill(width) if width else str(num)
  return s.translate(_DEV_DIGITS)


def rename_gp_summaries_in_markdown(raw_markdown: str) -> str:
  """Hierarchically suffix Gorakhpur summary titles with ``(गोरक्षपुर-पाठः)``.

  Idempotent: already-renamed titles are not matched in ``GP_RENAME_MAP``.
  """
  fm, body = strip_frontmatter(raw_markdown)

  def _walk(text: str) -> str:
    if not any(k in text for k in ("मूलम्", "अनुवाद", "सूचना")):
      return text
    pieces = details_common.split_details_and_gaps(text, skip_js_includes=True)
    out: List[str] = []
    for blk, seg in pieces:
      if blk is None:
        out.append(seg)
        continue
      new_body = _walk(blk.body_raw)
      cur_title = blk.title.strip()
      new_title = GP_RENAME_MAP.get(cur_title, cur_title)
      if new_title != cur_title or new_body != blk.body_raw:
        attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
        out.append(f"<details{attrs_str}><summary>{new_title}</summary>{new_body}</details>")
      else:
        out.append(blk.raw)
    return "".join(out)

  return fm + _walk(body)


def _strip_speaker_line(text: str) -> Tuple[str, str]:
  """Split optional leading speaker clause from ``text`` -> ``(speaker, rest)``."""
  s = (text or "").strip()
  m = _SPEAKER_PREFIX_RE.match(s)
  if m:
    rest = s[m.end():].strip()
    if rest:
      return m.group(0).strip(), rest
  return "", s


def _norm_for_patha_diff(text: str) -> str:
  """Normalize Devanagari verse to strict SLP1 ignoring space/avagraha/punct/anusvāra."""
  cleaned = re.sub(r"\+\+\+\([^)]*\)\+\+\+", "", text or "")
  cleaned = re.sub(r"\[\^[^\]]+\]", "", cleaned)
  cleaned = _DEV_STRIP_RE.sub("", cleaned)
  slp = sanscript.transliterate(cleaned, sanscript.DEVANAGARI, sanscript.SLP1)
  return re.sub(r"[NYRnmM~]", "M", slp)


def is_same_mula_as_gp(
  gp_mula: str,
  nk_mula_concat: str,
  *,
  gp_prev_vachana: str = "",
) -> bool:
  """Return True if Nīlakaṇṭha mūla matches Gorakhpur mūla (omitting punct/nums/anusvāra)."""
  if not gp_mula.strip() or not nk_mula_concat.strip():
    return False
  g_norm = _norm_for_patha_diff(gp_mula)
  if not g_norm:
    return False
  if _norm_for_patha_diff(nk_mula_concat) == g_norm:
    return True
  nk_spk, nk_rest = _strip_speaker_line(nk_mula_concat)
  if nk_spk and gp_prev_vachana.strip():
    if _norm_for_patha_diff(nk_spk) == _norm_for_patha_diff(gp_prev_vachana):
      if _norm_for_patha_diff(nk_rest) == g_norm:
        return True
  return False


@dataclasses.dataclass
class NkUnit:
  idx: int
  mula_raw: str
  comm_raw: str
  verse_nums: List[int]
  leading_speaker: str
  mula_nospeaker: str
  mula_slp1: str
  mula_4g: frozenset[str]


def parse_nk_chapter(nk_text: str) -> List[NkUnit]:
  """Parse a ``nIla-kaNTha-chatur-dharaH`` chapter into ``NkUnit`` items."""
  _, body = strip_frontmatter(nk_text)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)
  raw_pairs: List[Tuple[str, str]] = []
  for blk, _ in pieces:
    if blk is None:
      continue
    title = blk.title.strip()
    if title.startswith("मूलम्"):
      raw_pairs.append((blk.body_raw.strip(), ""))
    elif raw_pairs:
      prev_m, prev_c = raw_pairs[-1]
      b = blk.body_raw.strip()
      if b:
        raw_pairs[-1] = (prev_m, f"{prev_c}\n\n{b}".strip() if prev_c else b)

  units: List[NkUnit] = []
  for idx, (m_raw, c_raw) in enumerate(raw_pairs):
    # Skip unfilled placeholder blocks like "TODO: MISSING"
    if not re.search(r"[\u0900-\u097f]", m_raw):
      continue
    spk, nos = _strip_speaker_line(m_raw)
    slp = sarva_merger.norm_dev_to_slp1(nos or m_raw)
    vns = sarva_merger.extract_trailing_nums(m_raw) or [idx + 1]
    units.append(
      NkUnit(
        idx=idx,
        mula_raw=m_raw,
        comm_raw=c_raw,
        verse_nums=vns,
        leading_speaker=spk,
        mula_nospeaker=nos or m_raw,
        mula_slp1=slp,
        mula_4g=sarva_merger.make_4grams(slp),
      )
    )
  return units


def _cluster_vachanas_and_scoring_text(
  tokens: Sequence[Tuple[str, ...]],
  clusters: Sequence[sarva_merger.HostCluster],
) -> Tuple[Dict[int, str], Dict[int, str]]:
  """Collect immediately preceding ``मूलम् (वचनम्)`` and full scoring text per cluster."""
  vachana_by_cl: Dict[int, str] = {}
  scoring_by_cl: Dict[int, str] = {}
  pending_vachana = ""

  for tok in tokens:
    kind = tok[0]
    if kind == "GAP":
      if str(tok[1]).strip():
        pending_vachana = ""
    elif kind == "OTHER_DETAIL":
      blk = tok[1]
      assert isinstance(blk, details_common.DetailBlock)
      t = blk.title.strip()
      if t in (
        "मूलम् (वचनम्)",
        "मूलम् (वाचनम्)",
        "मूलम् (वचनम्) (गोरक्षपुर-पाठः)",
        "मूलम् (वाचनम्) (गोरक्षपुर-पाठः)",
      ):
        pending_vachana = blk.body_raw.strip()
      elif not t.startswith("विश्वास-प्रस्तुति"):
        pending_vachana = ""
    elif kind == "WRAPPED_CLUSTER":
      cl = tok[1]
      post_pieces = tok[2]
      assert isinstance(cl, sarva_merger.HostCluster)
      vachana_by_cl[cl.idx] = pending_vachana
      pending_vachana = ""
      parts = [cl.mula_body.strip() or cl.vp_body.strip()]
      for pblk, _ in post_pieces:
        if pblk is None:
          continue
        if pblk.title.strip() == "सर्वाष् टीकाः":
          for inner in details_common.parse_details(pblk.body_raw, skip_js_includes=True, recursive=False):
            if inner.title.strip() == "Misc Detail" and inner.body_raw.strip():
              parts.append(inner.body_raw.strip())
        elif pblk.title.strip() == "Misc Detail" and pblk.body_raw.strip():
          parts.append(pblk.body_raw.strip())
      scoring_by_cl[cl.idx] = "\n".join(p for p in parts if p)
  return vachana_by_cl, scoring_by_cl


def _local_match_score(nk_unit: NkUnit, gp_text: str, gp_vachana: str = "") -> Tuple[float, float]:
  """Return ``(best_window_dice, best_single_line_dice)`` between ``nk_unit`` and ``gp_text``."""
  if not nk_unit.mula_slp1 or not gp_text.strip():
    return 0.0, 0.0
  nk_4g = nk_unit.mula_4g
  gp_full = f"{gp_vachana}\n{gp_text}".strip() if gp_vachana else gp_text
  gp_full_slp = sarva_merger.norm_dev_to_slp1(gp_full)
  best_win = sarva_merger.set_dice(nk_4g, sarva_merger.make_4grams(gp_full_slp))

  gp_lines = [sarva_merger.norm_dev_to_slp1(ln) for ln in gp_text.splitlines() if ln.strip()]
  for i in range(len(gp_lines)):
    for w in (1, 2, 3, 4):
      if i + w <= len(gp_lines):
        g4 = sarva_merger.make_4grams("".join(gp_lines[i : i + w]))
        if g4:
          best_win = max(best_win, sarva_merger.set_dice(nk_4g, g4))

  nk_lines = [sarva_merger.norm_dev_to_slp1(ln) for ln in nk_unit.mula_nospeaker.splitlines() if ln.strip()]
  best_line = 0.0
  for nl in nk_lines:
    if len(nl) < 12:
      continue
    nl4 = sarva_merger.make_4grams(nl)
    for gl in gp_lines:
      if len(gl) < 12:
        continue
      gl4 = sarva_merger.make_4grams(gl)
      best_line = max(best_line, sarva_merger.set_dice(nl4, gl4))
    if gp_full_slp:
      best_line = max(best_line, sarva_merger.set_containment(nl4, sarva_merger.make_4grams(gp_full_slp)))

  return best_win, best_line


def _is_genuine_verse_match(nk_unit: NkUnit, gp_text: str, gp_vachana: str = "") -> bool:
  best_win, best_line = _local_match_score(nk_unit, gp_text, gp_vachana)
  if best_win >= 0.40 or best_line >= 0.68:
    return True
  if len(nk_unit.mula_slp1) < 20 and nk_unit.mula_slp1 and nk_unit.mula_slp1 in sarva_merger.norm_dev_to_slp1(gp_text):
    return True
  return False


def _format_extra_nk_cluster(unit: NkUnit, *, is_extra_in_gp: bool = True) -> str:
  from doc_curation.sanskrit.hyphenator import hyphene

  vp_title = NK_EXTRA_VP_TITLE if is_extra_in_gp else "विश्वास-प्रस्तुतिः"
  vp_body = hyphene(unit.mula_raw, clause_newlines=False)
  vp_lines = [ln.rstrip() + "  " if idx < len(vp_body.splitlines()) - 1 else ln.rstrip()
              for idx, ln in enumerate(vp_body.splitlines())]
  vp_fmt = "\n".join(vp_lines).strip()

  mula_lines = [ln.rstrip() + "  " if idx < len(unit.mula_raw.splitlines()) - 1 else ln.rstrip()
                for idx, ln in enumerate(unit.mula_raw.splitlines())]
  mula_fmt = "\n".join(mula_lines).strip()

  inner_blocks = [sarva_merger.format_detail(NK_MULA_TITLE, mula_fmt)]
  if unit.comm_raw.strip():
    inner_blocks.append(sarva_merger.format_detail(NK_COMM_TITLE, unit.comm_raw.strip()))
  return (
    f"<details open><summary>{vp_title}</summary>\n\n{vp_fmt}\n</details>\n\n"
    f"<details><summary>सर्वाष् टीकाः</summary>\n\n"
    + "\n\n".join(inner_blocks)
    + "\n</details>"
  )


def convert_standalone_nk_chapter(nk_md: str, *, title: str) -> str:
  """Convert a standalone ``nIla-kaNTha-chatur-dharaH`` chapter (absent in GP) to ``sarva-prastutiH``."""
  units = parse_nk_chapter(nk_md)
  clusters_md = [_format_extra_nk_cluster(u, is_extra_in_gp=False) for u in units]
  fm = f'+++\ntitle = "{title}"\nunicode_script = "devanagari"\n+++\n'
  if not clusters_md:
    return fm + "\n"
  return fm + "\n" + "\n\n".join(clusters_md) + "\n"


def _join_nk_mulas(units: Sequence[NkUnit]) -> str:
  lines: List[str] = []
  for u in units:
    for ln in u.mula_raw.splitlines():
      s = ln.rstrip()
      if s:
        lines.append(s)
  return "  \n".join(lines)


def _join_nk_comms(units: Sequence[NkUnit]) -> str:
  return "\n\n".join(u.comm_raw.strip() for u in units if u.comm_raw.strip())


def _repair_swallowed_audio_details(gp_md: str) -> str:
  """Repair unclosed ``श्रावणम् (द्युगङ्गा)`` blocks that swallowed chapter body blocks."""
  if "श्रावणम्" not in gp_md or "<summary>विश्वास-प्रस्तुतिः</summary>" not in gp_md:
    return gp_md
  fm, body = strip_frontmatter(gp_md)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)
  repaired = False
  out: List[str] = []
  for blk, seg in pieces:
    if (
      blk is not None
      and blk.title.strip().startswith("श्रावणम्")
      and "<summary>विश्वास-प्रस्तुतिः</summary>" in blk.body_raw
    ):
      repaired = True
      audio_divs = re.findall(r"<div\b[^>]*class=\"audioEmbed\"[^>]*>.*?</div>", blk.body_raw, flags=re.S)
      cleaned_inner = re.sub(r"<div\b[^>]*class=\"audioEmbed\"[^>]*>.*?</div>", "", blk.body_raw, flags=re.S).strip()
      if audio_divs:
        attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
        out.append(f"<details{attrs_str}><summary>{blk.title}</summary>\n\n" + "\n\n".join(audio_divs) + "\n</details>\n\n")
      out.append(cleaned_inner)
    else:
      out.append(blk.raw if blk is not None else seg)
  if not repaired:
    return gp_md
  return fm + re.sub(r"\n{3,}", "\n\n", "".join(out))


def merge_nk_into_gp_chapter(gp_md: str, nk_md: str) -> Tuple[str, Dict[str, int]]:
  """Incorporate a matching ``nIla-kaNTha-chatur-dharaH`` chapter into ``gp_md``.

  Returns ``(merged_markdown, stats)`` with counts of matched clusters,
  differing/omitted NK mūlas, commentaries added, and unmatched extra NK verses.
  """
  gp_md = _repair_swallowed_audio_details(gp_md)
  fm, tokens, clusters = sarva_merger.parse_wrapped_host_clusters(
    gp_md,
    mula_titles=("मूलम्", "मूलम् (गोरक्षपुर-पाठः)", "मूलम् (गोरक्षपुरम्)"),
  )
  nk_units = parse_nk_chapter(nk_md)
  if not clusters or not nk_units:
    renamed = rename_gp_summaries_in_markdown(gp_md)
    return renamed, {"clusters": len(clusters), "nk_units": len(nk_units), "matched_nk": 0, "mula_diff": 0, "mula_same": 0, "comm_added": 0, "extra_nk": len(nk_units)}

  vachana_by_cl, scoring_by_cl = _cluster_vachanas_and_scoring_text(tokens, clusters)
  c_items = [
    sarva_merger.CommentaryItem(
      author="nk",
      text=u.comm_raw or u.mula_raw,
      preceding_mula_raw=u.mula_raw,
      preceding_mula_slp1=u.mula_slp1,
      preceding_mula_4g=u.mula_4g,
      preceding_mula_nums=u.verse_nums,
    )
    for u in nk_units
  ]
  assign, _ = sarva_merger.align_items_dp(c_items, clusters)

  # Identify genuine anchors vs extra unmatched NK verses
  is_matched = [False] * len(nk_units)
  for i, cj in enumerate(assign):
    if _is_genuine_verse_match(nk_units[i], scoring_by_cl.get(cj, clusters[cj].mula_body), vachana_by_cl.get(cj, "")):
      is_matched[i] = True

  # Rescue any unmatched item whose genuine target lies monotonically between adjacent anchors
  matched_indices = [i for i, ok in enumerate(is_matched) if ok]
  for i in range(len(nk_units)):
    if is_matched[i]:
      continue
    left_cl = max((assign[m] for m in matched_indices if m < i), default=0)
    right_cl = min((assign[m] for m in matched_indices if m > i), default=len(clusters) - 1)
    if left_cl > right_cl:
      continue
    best_c, best_w, best_l = -1, 0.0, 0.0
    for c_cand in range(left_cl, right_cl + 1):
      w, l = _local_match_score(nk_units[i], scoring_by_cl.get(c_cand, clusters[c_cand].mula_body), vachana_by_cl.get(c_cand, ""))
      if max(w, l * 0.7) > max(best_w, best_l * 0.7):
        best_c, best_w, best_l = c_cand, w, l
    if best_c != -1 and (best_w >= 0.40 or best_l >= 0.68):
      assign[i] = best_c
      is_matched[i] = True

  matched_by_cl: Dict[int, List[NkUnit]] = {}
  extra_after_cl: Dict[int, List[NkUnit]] = {}  # key -1 means before cluster 0
  last_anchor_cl = -1
  matched_cnt = 0
  extra_cnt = 0
  for i, u in enumerate(nk_units):
    if is_matched[i]:
      cl_idx = assign[i]
      matched_by_cl.setdefault(cl_idx, []).append(u)
      last_anchor_cl = max(last_anchor_cl, cl_idx)
      matched_cnt += 1
    else:
      extra_after_cl.setdefault(last_anchor_cl, []).append(u)
      extra_cnt += 1

  insertions_by_cl: Dict[int, List[Tuple[str, str]]] = {}
  mula_diff_cnt = 0
  mula_same_cnt = 0
  comm_added_cnt = 0
  for cl in clusters:
    m_units = matched_by_cl.get(cl.idx, [])
    if not m_units:
      continue
    add_blocks: List[Tuple[str, str]] = []
    nk_mula_joined = _join_nk_mulas(m_units)
    if is_same_mula_as_gp(
      cl.mula_body or cl.vp_body,
      nk_mula_joined,
      gp_prev_vachana=vachana_by_cl.get(cl.idx, ""),
    ):
      mula_same_cnt += 1
    else:
      mula_diff_cnt += 1
      add_blocks.append((NK_MULA_TITLE, nk_mula_joined))

    nk_comm_joined = _join_nk_comms(m_units)
    if nk_comm_joined:
      comm_added_cnt += 1
      add_blocks.append((NK_COMM_TITLE, nk_comm_joined))

    if add_blocks:
      insertions_by_cl[cl.idx] = add_blocks

  # If there are trailing extra NK verses after the last GP cluster, lift colophon blocks out of
  # the last cluster so chapter closing colophons remain at the very bottom.
  closing_colophon_blocks: List[Tuple[str, str]] = []
  last_cl_idx = len(clusters) - 1
  if last_cl_idx in extra_after_cl:
    tokens, closing_colophon_blocks = _detach_trailing_colophon(tokens, last_cl_idx)

  # Insert commentaries non-destructively, then inject any unmatched extra NK runs cleanly
  if extra_after_cl:
    augmented_tokens = _inject_extra_runs_into_tokens(tokens, extra_after_cl)
  else:
    augmented_tokens = list(tokens)

  merged = sarva_merger.insert_commentaries_into_wrapped_host(
    fm,
    augmented_tokens,
    insertions_by_cl,
    rename_mula_to=None,
    chapter_closing_blocks=closing_colophon_blocks,
  )
  final_md = rename_gp_summaries_in_markdown(merged)
  stats = {
    "clusters": len(clusters),
    "nk_units": len(nk_units),
    "matched_nk": matched_cnt,
    "mula_diff": mula_diff_cnt,
    "mula_same": mula_same_cnt,
    "comm_added": comm_added_cnt,
    "extra_nk": extra_cnt,
  }
  return final_md, stats


_CLOSING_COLO_TITLES = frozenset(("मूलम् (समाप्तिः)", "अनुवाद (हिन्दी - समाप्ति)"))


def _detach_trailing_colophon(
  tokens: Sequence[Tuple[str, ...]],
  last_cl_idx: int,
) -> Tuple[List[Tuple[str, ...]], List[Tuple[str, str]]]:
  """Lift closing colophon ``<details>`` out of ``last_cl_idx`` when trailing NK verses follow."""
  out_tokens: List[Tuple[str, ...]] = []
  closing: List[Tuple[str, str]] = []
  for tok in tokens:
    if tok[0] == "WRAPPED_CLUSTER" and tok[1].idx == last_cl_idx:
      cl, post_pieces = tok[1], tok[2]
      new_post: List[Tuple[Optional[details_common.DetailBlock], str]] = []
      for pblk, pseg in post_pieces:
        if pblk is None:
          new_post.append((None, pseg))
          continue
        pt = pblk.title.strip()
        if pt in _CLOSING_COLO_TITLES:
          closing.append((pt, pblk.body_raw.strip()))
          continue
        if pt == "सर्वाष् टीकाः":
          kept_inner: List[str] = []
          for iblk, iseg in details_common.split_details_and_gaps(pblk.body_raw, skip_js_includes=True):
            if iblk is not None and iblk.title.strip() in _CLOSING_COLO_TITLES:
              closing.append((iblk.title.strip(), iblk.body_raw.strip()))
            else:
              kept_inner.append(iblk.raw if iblk is not None else iseg)
          new_body = re.sub(r"\n{3,}", "\n\n", "".join(kept_inner)).strip()
          if new_body:
            attrs_str = f" {pblk.attrs.strip()}" if pblk.attrs.strip() else ""
            raw_new = f"<details{attrs_str}><summary>{pblk.title}</summary>\n\n{new_body}\n</details>"
            re_parsed = details_common.parse_details(raw_new, skip_js_includes=True, recursive=False)
            new_post.append((re_parsed[0], raw_new))
        else:
          new_post.append((pblk, pseg))
      out_tokens.append(("WRAPPED_CLUSTER", cl, new_post))
    else:
      out_tokens.append(tok)
  return out_tokens, closing


def _inject_extra_runs_into_tokens(
  tokens: Sequence[Tuple[str, ...]],
  extra_after_cl: Dict[int, List[NkUnit]],
) -> List[Tuple[str, ...]]:
  """Inject unmatched extra NK blocks at exact monotonic positions between clusters."""
  out: List[Tuple[str, ...]] = []
  first_cl_tok = next((idx for idx, tok in enumerate(tokens) if tok[0] == "WRAPPED_CLUSTER"), len(tokens))

  # Before cluster 0 (after top header wrapper / audio, right before first cluster or its vachana)
  insert_before_idx = first_cl_tok
  if first_cl_tok > 0:
    k = first_cl_tok - 1
    while k >= 0:
      if tokens[k][0] == "GAP" and not str(tokens[k][1]).strip():
        k -= 1
      elif tokens[k][0] == "OTHER_DETAIL" and tokens[k][1].title.strip() in ("मूलम् (वचनम्)", "मूलम् (वाचनम्)"):
        insert_before_idx = k
        break
      else:
        break

  for idx, tok in enumerate(tokens):
    if idx == insert_before_idx and -1 in extra_after_cl:
      for u in extra_after_cl[-1]:
        raw_blk = _format_extra_nk_cluster(u, is_extra_in_gp=True)
        out.append(("GAP", raw_blk + "\n\n"))
    out.append(tok)
    if tok[0] == "WRAPPED_CLUSTER":
      cl = tok[1]
      assert isinstance(cl, sarva_merger.HostCluster)
      if cl.idx in extra_after_cl:
        for u in extra_after_cl[cl.idx]:
          raw_blk = _format_extra_nk_cluster(u, is_extra_in_gp=True)
          out.append(("GAP", "\n\n" + raw_blk))
  return out


# ---------------------------------------------------------------------------
# Parva / Chapter Correspondence Plan
# ---------------------------------------------------------------------------


def _chapter_5grams(path: Path) -> frozenset[str]:
  txt = path.read_text(encoding="utf-8", errors="ignore")
  _, body = strip_frontmatter(txt)
  mulas = re.findall(r"<summary>मूलम्(?:[^<]*)</summary>\s*(.*?)\s*</details>", body, flags=re.S)
  dev = "".join(re.findall(r"[\u0900-\u097f]+", "\n".join(mulas) if mulas else body))
  if len(dev) < 5:
    return frozenset({dev}) if dev else frozenset()
  return frozenset(dev[i : i + 5] for i in range(len(dev) - 4))


def _is_special_path(p: Path, root: Path) -> bool:
  rel_parts = p.relative_to(root).parts
  return any(part in SPECIAL_SUBDIRS for part in rel_parts)


def collect_regular_gp_files(gp_sarva_dir: Path) -> Tuple[List[Path], Dict[str, List[Path]]]:
  """Collect all regular non-index + special verse-bearing ``_index.md`` files in GP."""
  all_gp_files: List[Path] = []
  by_parva: Dict[str, List[Path]] = {}
  for p in sorted(gp_sarva_dir.rglob("*.md")):
    if _is_special_path(p, gp_sarva_dir):
      continue
    rel = p.relative_to(gp_sarva_dir)
    if not rel.parts:
      continue
    pv = rel.parts[0][:2]
    if p.name == "_index.md":
      # Only 13/.../145/_index.md and 13/.../149_viShNu-sahasra-nAma-stotram/_index.md contain chapter verses
      txt = p.read_text(encoding="utf-8", errors="ignore")
      if "<summary>मूलम्</summary>" in txt or "<summary>मूलम् (गोरक्षपुर-पाठः)</summary>" in txt:
        all_gp_files.append(p)
        by_parva.setdefault(pv, []).append(p)
      continue
    all_gp_files.append(p)
    # 13/.../145/001..017 subchapters should be renamed cleanly, not matched against NK chapters
    if not p.parent.name.isdigit():
      by_parva.setdefault(pv, []).append(p)
  return all_gp_files, by_parva


def _gp_ch_sort_key(p: Path) -> Tuple[int, str]:
  m = re.match(r"^(\d+)", p.name)
  if m:
    return int(m.group(1)), str(p)
  m_dir = re.match(r"^(\d+)", p.parent.name)
  if p.name == "_index.md" and m_dir:
    return int(m_dir.group(1)), str(p)
  return 999999, str(p)


@dataclasses.dataclass
class MergeTaskItem:
  gp_rel_path: Optional[str]  # None if standalone NK chapter
  nk_rel_path: Optional[str]  # None if GP-only chapter
  dest_rel_path: str  # relative to audIchya-pAThaH/sarva-prastutiH/
  standalone_title: str = ""
  dir_titles: Dict[str, str] = dataclasses.field(default_factory=dict)


def build_merge_plan(
  gp_sarva_dir: Path = GP_ROOT / "sarva-prastutiH",
  nk_dir: Path = NK_ROOT,
) -> List[MergeTaskItem]:
  """Build full per-file alignment plan across Parvas 01–18."""
  all_gp_files, gp_by_parva = collect_regular_gp_files(gp_sarva_dir)
  nk_by_parva: Dict[str, List[Path]] = {}
  for pv_dir in sorted(nk_dir.iterdir()):
    if not pv_dir.is_dir():
      continue
    pv = pv_dir.name[:2]
    chs = sorted([p for p in pv_dir.rglob("*.md") if p.name != "_index.md"], key=_gp_ch_sort_key)
    if chs:
      nk_by_parva[pv] = chs

  matched_gp_to_nk: Dict[Path, Path] = {}
  standalone_nk: List[Tuple[Path, str, str, Dict[str, str]]] = []

  for pv, nk_chs in sorted(nk_by_parva.items()):
    gp_chs = sorted(gp_by_parva.get(pv, []), key=_gp_ch_sort_key)
    # Exclude non-NK appendix dirs from NK matching
    gp_match_pool = [
      p for p in gp_chs
      if "03_vaiShNavadharmaparva" not in p.parts
      and p.name not in ("005_001.md", "005_002.md")
    ]
    if not gp_match_pool:
      continue

    # Match monotonically forward across sorted chapters; check narrow window first for O(N) speed
    gp_ng_cache: Dict[int, frozenset[str]] = {}

    def _get_gp_5g(idx: int) -> frozenset[str]:
      if idx not in gp_ng_cache:
        gp_ng_cache[idx] = _chapter_5grams(gp_match_pool[idx])
      return gp_ng_cache[idx]

    min_gp_idx = 0
    for np_f in nk_chs:
      n5 = _chapter_5grams(np_f)
      if min_gp_idx >= len(gp_match_pool):
        best_idx, best_sc = -1, 0.0
      else:
        best_idx, best_sc = min_gp_idx, len(n5 & _get_gp_5g(min_gp_idx)) / max(1, len(n5))
        if best_sc < 0.70:
          # Scan forward within +/- 5 then all remaining monotonic candidates
          for cand in range(min_gp_idx, len(gp_match_pool)):
            sc = len(n5 & _get_gp_5g(cand)) / max(1, len(n5))
            if sc > best_sc:
              best_idx, best_sc = cand, sc
            if best_sc >= 0.85:
              break

      if best_idx != -1 and best_sc >= 0.42:
        matched_gp_to_nk[gp_match_pool[best_idx]] = np_f
        min_gp_idx = best_idx + 1
      else:
        rel_nk = np_f.relative_to(nk_dir)
        # Standalone NK chapter (specifically 01/104 and 18/02_bhAratasAvitrI/{006,007})
        if pv == "01" and np_f.name == "104.md":
          dest_rel = "01_Adiparva/07_sambhavaparva/07_niyogaH/103b_nIlakaNTha-pAThaH.md"
          standalone_nk.append((np_f, dest_rel, "१०३अ (नील-कण्ठ-पाठः)", {}))
        elif pv == "18" and "02_bhAratasAvitrI" in np_f.parts:
          dest_rel = f"18_svargArohaNaparva/02_bhAratasAvitrI/{np_f.name}"
          st_title = to_dev_digits(int(np_f.stem), 3)
          standalone_nk.append(
            (np_f, dest_rel, st_title, {"18_svargArohaNaparva/02_bhAratasAvitrI": "+०२ भारतसावित्री"})
          )
        else:
          dest_rel = f"{gp_match_pool[0].relative_to(gp_sarva_dir).parts[0]}/nIlakaNTha/{rel_nk.name}"
          standalone_nk.append((np_f, dest_rel, to_dev_digits(np_f.stem), {}))

  plan: List[MergeTaskItem] = []
  for gp_f in all_gp_files:
    rel_gp = str(gp_f.relative_to(gp_sarva_dir))
    nk_f = matched_gp_to_nk.get(gp_f)
    plan.append(
      MergeTaskItem(
        gp_rel_path=rel_gp,
        nk_rel_path=str(nk_f.relative_to(nk_dir)) if nk_f else None,
        dest_rel_path=rel_gp,
      )
    )
  for np_f, dest_rel, st_title, d_titles in standalone_nk:
    plan.append(
      MergeTaskItem(
        gp_rel_path=None,
        nk_rel_path=str(np_f.relative_to(nk_dir)),
        dest_rel_path=dest_rel,
        standalone_title=st_title,
        dir_titles=d_titles,
      )
    )
  return plan


def _process_worker(task: Tuple[str, Optional[str], str, str]) -> Tuple[str, Dict[str, int], bool]:
  gp_path_s, nk_path_s, dest_path_s, standalone_title = task
  dest_p = Path(dest_path_s)
  if nk_path_s and not gp_path_s:
    nk_txt = Path(nk_path_s).read_text(encoding="utf-8")
    out_txt = convert_standalone_nk_chapter(nk_txt, title=standalone_title)
    dest_p.parent.mkdir(parents=True, exist_ok=True)
    dest_p.write_text(out_txt, encoding="utf-8")
    ok = details_common.has_balanced_details(out_txt)
    return dest_path_s, {"standalone": 1}, ok

  gp_txt = Path(gp_path_s).read_text(encoding="utf-8")
  if nk_path_s:
    nk_txt = Path(nk_path_s).read_text(encoding="utf-8")
    out_txt, stats = merge_nk_into_gp_chapter(gp_txt, nk_txt)
  else:
    out_txt = rename_gp_summaries_in_markdown(gp_txt)
    stats = {"gp_only_renamed": 1}

  dest_p.write_text(out_txt, encoding="utf-8")
  ok = details_common.has_balanced_details(out_txt)
  return dest_path_s, stats, ok


def run_pipeline(
  *,
  gp_root: Path = GP_ROOT,
  nk_root: Path = NK_ROOT,
  audichya_root: Path = AUDICHYA_ROOT,
  max_workers: int = 6,
  dry_run: bool = False,
  cleanup_nk: bool = False,
  limit: Optional[int] = None,
) -> Dict[str, int]:
  """Rename ``gp_root`` -> ``audichya_root``, suffix ``(गोरक्षपुर-पाठः)``, merge NK."""
  gp_sarva_before = gp_root / "sarva-prastutiH"
  src_sarva = gp_sarva_before if gp_sarva_before.is_dir() else audichya_root / "sarva-prastutiH"
  plan = build_merge_plan(gp_sarva_dir=src_sarva, nk_dir=nk_root)
  if limit is not None:
    plan = plan[:limit]

  if dry_run:
    n_matched = sum(1 for x in plan if x.gp_rel_path and x.nk_rel_path)
    n_gp_only = sum(1 for x in plan if x.gp_rel_path and not x.nk_rel_path)
    n_nk_only = sum(1 for x in plan if x.nk_rel_path and not x.gp_rel_path)
    return {"planned": len(plan), "matched": n_matched, "gp_only": n_gp_only, "nk_only": n_nk_only}

  # 1. Rename goraxapura-pAThaH -> audIchya-pAThaH if still at old location
  if gp_root.is_dir() and gp_root != audichya_root:
    if audichya_root.exists():
      raise FileExistsError(f"Destination {audichya_root} already exists!")
    shutil.move(str(gp_root), str(audichya_root))

  audichya_idx = audichya_root / "_index.md"
  audichya_idx.write_text('+++\ntitle = "+औदीच्य-पाठः"\nunicode_script = "devanagari"\n+++\n', encoding="utf-8")

  target_sarva = audichya_root / "sarva-prastutiH"
  for item in plan:
    for rel_dir, d_title in item.dir_titles.items():
      idx_p = target_sarva / rel_dir / "_index.md"
      idx_p.parent.mkdir(parents=True, exist_ok=True)
      if not idx_p.exists():
        idx_p.write_text(f'+++\ntitle = "{d_title}"\nunicode_script = "devanagari"\n+++\n', encoding="utf-8")

  tasks = [
    (
      str(target_sarva / item.gp_rel_path) if item.gp_rel_path else "",
      str(nk_root / item.nk_rel_path) if item.nk_rel_path else None,
      str(target_sarva / item.dest_rel_path),
      item.standalone_title,
    )
    for item in plan
  ]

  totals: Dict[str, int] = {
    "processed": 0,
    "unbalanced": 0,
    "clusters": 0,
    "nk_units": 0,
    "matched_nk": 0,
    "mula_diff": 0,
    "mula_same": 0,
    "comm_added": 0,
    "extra_nk": 0,
    "standalone": 0,
    "gp_only_renamed": 0,
  }
  with ProcessPoolExecutor(max_workers=max_workers) as ex:
    for dest_s, st, ok in ex.map(_process_worker, tasks, chunksize=16):
      totals["processed"] += 1
      if not ok:
        totals["unbalanced"] += 1
        logger.error("Unbalanced <details> in %s", dest_s)
      for k, v in st.items():
        totals[k] = totals.get(k, 0) + v

  arrangement.fix_index_files(dir_path=str(target_sarva), transliteration_target=sanscript.DEVANAGARI, dry_run=False)

  if cleanup_nk and totals["unbalanced"] == 0 and nk_root.is_dir():
    shutil.rmtree(nk_root)

  return totals


def prune_redundant_nk_mula_in_text(raw_markdown: str) -> Tuple[str, int]:
  """Drop ``मूलम् (नील-कण्ठ-पाठः)`` where it matches paired GP mūla under current normalization."""
  if f"<summary>{NK_MULA_TITLE}</summary>" not in raw_markdown:
    return raw_markdown, 0
  if "<summary>मूलम् (गोरक्षपुर-पाठः)</summary>" not in raw_markdown:
    return raw_markdown, 0

  fm, body = strip_frontmatter(raw_markdown)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)
  out: List[str] = []
  pending_vachana = ""
  cur_vachana = ""
  cur_vp = ""
  in_gp_cluster = False
  removed = 0

  for blk, seg in pieces:
    if blk is None:
      out.append(seg)
      if seg.strip():
        pending_vachana = ""
      continue
    title = blk.title.strip()
    if title in (
      "मूलम् (वचनम्)",
      "मूलम् (वाचनम्)",
      "मूलम् (वचनम्) (गोरक्षपुर-पाठः)",
      "मूलम् (वाचनम्) (गोरक्षपुर-पाठः)",
    ):
      pending_vachana = blk.body_raw.strip()
      in_gp_cluster = False
      out.append(blk.raw)
    elif title == "विश्वास-प्रस्तुतिः":
      cur_vachana = pending_vachana
      pending_vachana = ""
      cur_vp = blk.body_raw.strip()
      in_gp_cluster = True
      out.append(blk.raw)
    elif title == NK_EXTRA_VP_TITLE:
      pending_vachana = ""
      in_gp_cluster = False
      out.append(blk.raw)
    elif title == "सर्वाष् टीकाः" and in_gp_cluster:
      inner_pieces = details_common.split_details_and_gaps(blk.body_raw, skip_js_includes=True)
      gp_mula = ""
      nk_mula = ""
      for ib, _ in inner_pieces:
        if ib is None:
          continue
        it = ib.title.strip()
        if it in ("मूलम् (गोरक्षपुर-पाठः)", "मूलम्"):
          gp_mula = ib.body_raw.strip()
        elif it == NK_MULA_TITLE:
          nk_mula = ib.body_raw.strip()
      base_mula = gp_mula or cur_vp
      if gp_mula and nk_mula and is_same_mula_as_gp(base_mula, nk_mula, gp_prev_vachana=cur_vachana):
        kept_inner: List[str] = []
        for ib, iseg in inner_pieces:
          if ib is not None and ib.title.strip() == NK_MULA_TITLE:
            removed += 1
            continue
          kept_inner.append(ib.raw if ib is not None else iseg)
        new_inner = re.sub(r"\n{3,}", "\n\n", "".join(kept_inner)).strip()
        if new_inner:
          attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
          out.append(f"<details{attrs_str}><summary>{blk.title}</summary>\n\n{new_inner}\n</details>")
        # if empty wrapper somehow remained, drop it
      else:
        out.append(blk.raw)
    else:
      out.append(blk.raw)

  if removed == 0:
    return raw_markdown, 0
  cleaned_body = re.sub(r"\n{3,}", "\n\n", "".join(out))
  return fm + cleaned_body, removed


def _prune_worker(path_s: str) -> Tuple[str, int, bool]:
  p = Path(path_s)
  txt = p.read_text(encoding="utf-8")
  new_txt, removed = prune_redundant_nk_mula_in_text(txt)
  if removed:
    p.write_text(new_txt, encoding="utf-8")
  return path_s, removed, details_common.has_balanced_details(new_txt)


def prune_redundant_nk_mula(
  sarva_dir: Path = AUDICHYA_ROOT / "sarva-prastutiH",
  *,
  max_workers: int = 6,
) -> Dict[str, int]:
  """Remove redundant ``मूलम् (नील-कण्ठ-पाठः)`` blocks in-place across ``sarva_dir``."""
  targets = [
    str(p)
    for p in sorted(sarva_dir.rglob("*.md"))
    if not _is_special_path(p, sarva_dir)
    and f"<summary>{NK_MULA_TITLE}</summary>" in p.read_text(encoding="utf-8", errors="ignore")
  ]
  totals = {"scanned": len(targets), "modified_files": 0, "removed_blocks": 0, "unbalanced": 0}
  with ProcessPoolExecutor(max_workers=max_workers) as ex:
    for path_s, rem, ok in ex.map(_prune_worker, targets, chunksize=32):
      if rem:
        totals["modified_files"] += 1
        totals["removed_blocks"] += rem
      if not ok:
        totals["unbalanced"] += 1
        logger.error("Unbalanced <details> after prune in %s", path_s)
  return totals


def main():
  parser = argparse.ArgumentParser(description="Merge nIla-kaNTha-chatur-dharaH into audIchya-pAThaH")
  parser.add_argument("--plan-only", action="store_true")
  parser.add_argument("--prune-redundant-mula", action="store_true")
  parser.add_argument("--workers", type=int, default=6)
  parser.add_argument("--limit", type=int, default=None)
  parser.add_argument("--cleanup-nk", action="store_true")
  args = parser.parse_args()

  logging.basicConfig(level=logging.INFO, format="%(levelname)s:%(message)s")
  if args.prune_redundant_mula:
    res = prune_redundant_nk_mula(max_workers=args.workers)
    print("Result:", res)
    return
  res = run_pipeline(max_workers=args.workers, dry_run=args.plan_only, cleanup_nk=args.cleanup_nk, limit=args.limit)
  print("Result:", res)


if __name__ == "__main__":
  main()
