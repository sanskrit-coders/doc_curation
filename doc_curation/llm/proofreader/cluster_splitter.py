"""Parallel fine sense-unit re-splitting for multi-layer Markdown `<details>` clusters.

Takes existing coarse ``विश्वास-प्रस्तुतिः`` + ``सर्वाष् टीकाः`` clusters (e.g.
long prose sections or multi-verse blocks with paired translations and
commentaries) and splits ``विश्वास-प्रस्तुतिः``, ``मूलम्``, and every translation
block (``GPT*``, ``Claude``, or custom patterns) in parallel per ``/text_to_blocks``
Tests 1–5 while preserving headings, ``[[P...]]`` markers, and commentaries.
"""

from __future__ import annotations

import re
from pathlib import Path

from doc_curation.llm.proofreader.block_splitter import (
  group_sense_unit_blocks,
  split_into_danda_segments,
)
from doc_curation.llm.proofreader.translation_aligner import (
  align_cores_to_formatted_translation,
)
from doc_curation.md.content_processor.details import common as details_common

DEFAULT_TRANSLATION_TITLE_PATTERN = (
  r"^(?:GPT(?:[- ]\d+(?:\.\d+)?\s+(?:Sol\.?|Th\?))(?:\s*\(हिन्दी\))?|Claude)$"
)
_PAGE_ONLY_RE = re.compile(r"^\[\[P?\d+[a-z]*\]\]$")
_HEADING_RE = re.compile(r"^#{1,6}\s+")
_CLOSE_QUOTE_START_RE = re.compile(
  r"^(?:[\"'”’\-\s\\]*)(?:इति\b|इत्य्|इत्याद|इतीद|इत्येत|[\"'”’]+(?:\s*।)?$)"
)
_OPEN_FRAME_END_RE = re.compile(
  r"(?:—|--|:|यथा|अपि च|किञ्च|देवो\s*ऽपि|तत्र|तथा|उक्तं\s*च|आह|उवाच|अभियुक्तैः|विधीयते|सङ्ग्रहः)\s*[—:\-]*$"
)


def _format_details_block(body: str, summary_title: str, open_attr: bool = False) -> str:
  tag = "<details open>" if open_attr else "<details>"
  return f"{tag}<summary>{summary_title}</summary>\n\n{body.strip()}\n</details>"


def _collapse_inline_page_markers(text: str) -> str:
  """Keep ``[[P...]]`` markers inline so surrounding blank lines never split a sentence or verse."""
  t = re.sub(r"\n{2,}(\[\[P?\d+[a-z]*\]\])\n{2,}", r" \1\n", text)
  t = re.sub(r"([^\s।॥.?!])\s*(\[\[P?\d+[a-z]*\]\])\s*\n{2,}", r"\1 \2 ", t)
  return t


def _dev_len(s: str) -> int:
  return len(re.findall(r"[\u0900-\u097F]", s))


def _is_namaskara(s: str) -> bool:
  return "नमः" in s and _dev_len(s) < 90


def _is_complete_verse(s: str) -> bool:
  return bool(re.search(r"॥\s*(?:[०-९\d]+\s*॥)?\s*$", s.strip()))


def split_mula_fine(sa_text: str) -> list[str]:
  """Split a Sanskrit ``मूलम्`` block into fine sense-unit blocks per ``/text_to_blocks`` Tests 1–5."""
  cleaned = _collapse_inline_page_markers(sa_text.strip())
  raw_segs = split_into_danda_segments(cleaned)
  units = group_sense_unit_blocks(raw_segs, use_local_hyphenator=False)
  if len(units) <= 1:
    return [sa_text.strip()]

  merged: list[str] = []
  i = 0
  while i < len(units):
    u = units[i].strip()
    if not u:
      i += 1
      continue

    is_heading_only = "\n" not in u and bool(_HEADING_RE.match(u))
    if (
      is_heading_only
      or _OPEN_FRAME_END_RE.search(u)
      or (_dev_len(u) < 12 and not merged)
    ) and i + 1 < len(units):
      units[i + 1] = f"{u}\n\n{units[i + 1].strip()}"
      i += 1
      continue

    if _PAGE_ONLY_RE.fullmatch(u):
      if merged:
        merged[-1] = f"{merged[-1]} {u}"
      elif i + 1 < len(units):
        units[i + 1] = f"{u}\n\n{units[i + 1].strip()}"
      i += 1
      continue

    if merged and (
      _CLOSE_QUOTE_START_RE.match(u)
      or (_dev_len(u) < 22 and not _is_complete_verse(u) and not _HEADING_RE.match(u))
    ):
      sep = "\n" if (merged[-1].endswith("॥") or u.startswith(("”", '"', "\\-"))) else " "
      merged[-1] = f"{merged[-1]}{sep}{u}"
      i += 1
      continue

    if merged and _is_namaskara(merged[-1]) and _is_namaskara(u):
      merged[-1] = f"{merged[-1]}  \n{u}"
      i += 1
      continue

    if (
      merged
      and merged[-1].splitlines()[-1].lstrip().startswith(">")
      and re.search(r"।\s*$", merged[-1])
      and not _is_complete_verse(merged[-1])
      and u.lstrip().startswith(">")
    ):
      merged[-1] = f"{merged[-1]}\n{u}"
      i += 1
      continue

    merged.append(u)
    i += 1

  balanced: list[str] = []
  for u in merged:
    if balanced:
      prev = balanced[-1]
      unclosed_curly = prev.count("“") > prev.count("”")
      unclosed_straight = (prev.count('"') % 2) == 1
      if (unclosed_curly or unclosed_straight) and len(prev) < 900:
        balanced[-1] = f"{prev}\n\n{u}"
        continue
    balanced.append(u)

  final: list[str] = []
  for u in balanced:
    if len(u) > 450 and u.count("॥") >= 2:
      lines = u.splitlines()
      sub_buf = []
      subs = []
      idx_l = 0
      while idx_l < len(lines):
        ln = lines[idx_l]
        sub_buf.append(ln)
        if re.search(r"॥\s*(?:[०-९\d]+\s*॥)?\s*[\"'”’]*\s*$", ln.strip()) and len("\n".join(sub_buf)) >= 60:
          if idx_l + 1 < len(lines) and re.fullmatch(r"[\"'”’\s]+", lines[idx_l + 1].strip()):
            idx_l += 1
            sub_buf.append(lines[idx_l])
          subs.append("\n".join(sub_buf).strip())
          sub_buf = []
        idx_l += 1
      if sub_buf:
        rem = "\n".join(sub_buf).strip()
        if rem:
          if subs and (_dev_len(rem) < 50 or _CLOSE_QUOTE_START_RE.match(rem)):
            subs[-1] = f"{subs[-1]}\n{rem}"
          else:
            subs.append(rem)
      if len(subs) >= 2:
        for k_s in range(1, len(subs)):
          m_q = re.match(r'^([\"”’])\s+(.+)$', subs[k_s], re.S)
          if m_q and not subs[k_s - 1].endswith(('"', "”", "’")):
            subs[k_s - 1] = subs[k_s - 1] + m_q.group(1)
            subs[k_s] = m_q.group(2).strip()
        final.extend(subs)
        continue
    final.append(u)

  return final


def _split_numbered_commentary(comm_text: str, k: int) -> list[str] | None:
  """Split commentary starting with numbered items ``1.``, ``2.``, ... if count equals ``k``."""
  parts = re.split(r"(?m)^(?=\d+\.\s+)", comm_text.strip())
  numbered = [p.strip() for p in parts if re.match(r"^\d+\.\s+", p.strip())]
  if len(numbered) == k and k >= 2:
    return numbered
  return None


def resplit_clusters_content(
  content: str,
  min_block_chars: int = 500,
  translation_title_pattern: str = DEFAULT_TRANSLATION_TITLE_PATTERN,
  numbered_commentary_split: bool = True,
) -> tuple[str, dict[str, int]]:
  """Re-split coarse ``विश्वास-प्रस्तुतिः`` + ``सर्वाष् टीकाः`` clusters in Markdown text.

  Returns ``(updated_content, stats)`` where ``stats`` has keys
  ``orig_clusters``, ``new_clusters``, and ``split_clusters``.
  """
  tr_re = re.compile(translation_title_pattern)
  top_blocks = details_common.parse_details(content, recursive=False)
  edits = []
  orig_clusters = 0
  new_clusters = 0
  split_clusters = 0

  i = 0
  while i < len(top_blocks):
    b = top_blocks[i]
    vp_blk = None
    sv_blk = None
    if (
      b.title == "विश्वास-प्रस्तुतिः"
      and i + 1 < len(top_blocks)
      and top_blocks[i + 1].title == "सर्वाष् टीकाः"
    ):
      between = content[b.end : top_blocks[i + 1].start]
      if not between.strip():
        vp_blk = b
        sv_blk = top_blocks[i + 1]
        i += 2
      else:
        i += 1
        continue
    elif b.title == "सर्वाष् टीकाः":
      sv_blk = b
      i += 1
    else:
      i += 1
      continue

    orig_clusters += 1
    inner = details_common.parse_details(sv_blk.body, recursive=False)
    mula_blk = next((x for x in inner if x.title == "मूलम्"), None)
    if mula_blk is None:
      new_clusters += 1
      continue

    mu_body = mula_blk.body.strip()
    multi_verse = len(re.findall(r"॥\s*[०-९\d]+\s*॥", mu_body)) >= 2
    if len(mu_body) < min_block_chars and not multi_verse:
      new_clusters += 1
      continue

    sub_mulas = split_mula_fine(mu_body)
    if len(sub_mulas) <= 1:
      new_clusters += 1
      continue

    if vp_blk is not None:
      vp_body = vp_blk.body.strip()
      if vp_body == mu_body:
        sub_vps = sub_mulas
      else:
        cand_vps = split_mula_fine(vp_body)
        if len(cand_vps) == len(sub_mulas):
          sub_vps = cand_vps
        else:
          sk_vp = re.sub(r"[\s*\-_`]+", "", vp_body)
          sk_mu = re.sub(r"[\s*\-_`]+", "", mu_body)
          if sk_vp != sk_mu:
            new_clusters += 1
            continue
          sub_vps = sub_mulas
    else:
      sub_vps = None

    k = len(sub_mulas)
    per_sub_inner: list[list[tuple[str, str]]] = [[] for _ in range(k)]
    for x in inner:
      if x.title == "मूलम्":
        for j in range(k):
          per_sub_inner[j].append(("मूलम्", sub_mulas[j]))
      elif tr_re.match(x.title):
        pieces = align_cores_to_formatted_translation(sub_mulas, x.body.strip())
        for j in range(k):
          if pieces[j].strip():
            per_sub_inner[j].append((x.title, pieces[j].strip()))
      else:
        num_split = _split_numbered_commentary(x.body, k) if numbered_commentary_split else None
        if num_split:
          for j in range(k):
            per_sub_inner[j].append((x.title, num_split[j]))
        else:
          num_m1 = _split_numbered_commentary(x.body, k - 1) if numbered_commentary_split else None
          if num_m1 and k >= 3:
            for j in range(k - 1):
              per_sub_inner[j + 1].append((x.title, num_m1[j]))
          else:
            per_sub_inner[-1].append((x.title, x.body.strip()))

    emitted = []
    for j in range(k):
      parts_j = []
      vp_j = sub_vps[j] if sub_vps is not None else None
      mu_j = sub_mulas[j]
      m_hd = re.match(r"^(#{2,6}\s+[^\n]+)\n+(.+)$", mu_j, re.S)
      if m_hd and (vp_j is None or vp_j.startswith(m_hd.group(1))):
        parts_j.append(m_hd.group(1).strip())
        mu_j = m_hd.group(2).strip()
        if vp_j is not None:
          vp_j = re.sub(r"^" + re.escape(m_hd.group(1)) + r"\n+", "", vp_j, count=1).strip()
      if vp_j is not None:
        parts_j.append(_format_details_block(vp_j, "विश्वास-प्रस्तुतिः", open_attr=True))
      inner_md = "\n\n".join(
        _format_details_block(mu_j if title_t == "मूलम्" else body_t, title_t)
        for title_t, body_t in per_sub_inner[j]
      )
      parts_j.append(_format_details_block(inner_md, "सर्वाष् टीकाः"))
      emitted.append("\n\n".join(parts_j))

    span_start = vp_blk.start if vp_blk is not None else sv_blk.start
    span_end = sv_blk.end
    edits.append((span_start, span_end, "\n\n".join(emitted)))
    new_clusters += k
    split_clusters += 1

  stats = {
    "orig_clusters": orig_clusters,
    "new_clusters": new_clusters,
    "split_clusters": split_clusters,
  }
  if not edits:
    return content, stats

  updated = content
  for s, e, repl in sorted(edits, key=lambda x: x[0], reverse=True):
    updated = f"{updated[:s]}{repl}{updated[e:]}"
  updated = details_common.normalize_details_spacing(updated)
  if updated.count("<details") != updated.count("</details>"):
    raise ValueError("Unbalanced <details> tags after cluster re-split")
  return updated, stats


def resplit_file_finely(
  file_path: Path | str,
  min_block_chars: int = 500,
  translation_title_pattern: str = DEFAULT_TRANSLATION_TITLE_PATTERN,
  dry_run: bool = False,
) -> dict[str, int]:
  """Re-split coarse clusters in ``file_path`` in place (unless ``dry_run=True``)."""
  p = Path(file_path)
  updated, stats = resplit_clusters_content(
    p.read_text(encoding="utf-8"),
    min_block_chars=min_block_chars,
    translation_title_pattern=translation_title_pattern,
  )
  if not dry_run and stats["split_clusters"] > 0:
    p.write_text(updated, encoding="utf-8")
  return stats
