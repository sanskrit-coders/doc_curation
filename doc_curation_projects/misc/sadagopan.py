"""Reusable zero-retyping TOC-safe parsing & interleaving helpers for ``sadagopan.org`` ebooks."""

from __future__ import annotations

import re
from typing import Dict, List, Optional, Sequence, Tuple

from doc_curation.md.content_processor.details import common as details_common

DEVA_DIGS = str.maketrans("0123456789", "०१२३४५६७८९")
DEVA_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

_STOP_APPENDIX_RE = re.compile(
  r"Complete list of sundarasimham|Ahobilavalli e-?Books|Sundarasimham e-?Books|"
  r"Srihayagrivan e-?Books|Godha e-?Books|Series\s+e-?Book\s+List|"
  r"Listing of eBooks in the|INDEX OF E-?BOOKS",
  re.I,
)


def assert_balanced(txt: str, path: str = "<memory>") -> None:
  """Assert that ``<details>`` and ``</details>`` tags are balanced."""
  no = len(re.findall(r"<details(?:\s[^>]*)?>", txt))
  nc = len(re.findall(r"</details>", txt))
  if no != nc:
    raise AssertionError(f"Unbalanced <details> in {path}: open={no} close={nc}")


def _looks_like_toc_page(lines: Sequence[str]) -> bool:
  joined = " ".join(lines[:10])
  if re.search(
    r"C\s*O\s*N\s*T\s*E\s*N\s*T\s*S|TABLE OF CONTENTS|TITLE\s+PAGE|Our Sincere Thanks|We Sincerely Thank",
    joined,
    re.I,
  ):
    return True
  short_num_lines = sum(1 for ln in lines if re.fullmatch(r"\d{1,3}", ln.strip()))
  hdr_lines = sum(
    1
    for ln in lines
    if re.match(r"^(?:SlOkam|Slokam|Sloka|Paasuram|PAsuram|SLOKAM|PAASURAM)\s+\d+", ln.strip(), re.I)
  )
  return hdr_lines >= 4 and short_num_lines >= 4


def find_body_start(pages: Sequence[dict]) -> int:
  """Return the 0-based index of the first body page, skipping covers, thanks, and TOC pages."""
  for idx, pg in enumerate(pages):
    if pg.get("page", idx + 1) < 3:
      continue
    if _looks_like_toc_page(pg["lines"]):
      continue
    if pg["lines"] and pg["lines"][0].strip() == "1":
      return idx
  for idx, pg in enumerate(pages):
    if pg.get("page", idx + 1) < 2:
      continue
    joined = " ".join(pg["lines"][:6])
    if re.search(r"Our Sincere Thanks|We Sincerely Thank|C\s*O\s*N\s*T\s*E\s*N\s*T\s*S|TABLE OF CONTENTS", joined, re.I):
      continue
    if sum(len(x) for x in pg["lines"]) > 120:
      return idx
  return min(2, max(0, len(pages) - 1))


def join_dropcaps(lines: Sequence[str]) -> List[str]:
  """Merge single-letter PDF drop-caps and split verse labels (e.g. ``S`` + ``LOKAM`` + ``1``)."""
  out: List[str] = []
  i = 0
  n = len(lines)
  while i < n:
    ln = lines[i].strip()
    if ln == "P" and i + 1 < n and re.fullmatch(r"A{1,2}SURAM(?:\s+\d+.*)?", lines[i + 1].strip(), re.I):
      merged = "P" + lines[i + 1].strip()
      i += 2
      if re.fullmatch(r"PA{1,2}SURAM", merged, re.I) and i < n and re.fullmatch(r"\d+", lines[i].strip()):
        merged = f"{merged} {lines[i].strip()}"
        i += 1
      out.append(merged)
      continue
    if ln == "S" and i + 1 < n and re.fullmatch(r"LOKAMS?|LOKA", lines[i + 1].strip(), re.I):
      merged = "S" + lines[i + 1].strip()
      i += 2
      if i < n and re.fullmatch(r"\d{1,4}", lines[i].strip()):
        merged = f"{merged} {lines[i].strip()}"
        i += 1
      out.append(merged)
      continue
    if (
      re.fullmatch(
        r"P[Aa]{1,2}suram|PAASURAM|PASURAM|SLOKAM|SLOKA|SlOkam|Slokam|CHAPTER|Chapter|SARGA|Sarga|PADDHATI|STABAKAM",
        ln,
        re.I,
      )
      and i + 1 < n
      and re.fullmatch(r"\d{1,4}", lines[i + 1].strip())
    ):
      out.append(f"{ln} {lines[i + 1].strip()}")
      i += 2
      continue
    if ln in ("I", "T", "S", "C", "N", "P", "M", "A", "E", "W", "O") and i + 1 < n and re.match(r"^[A-Z]{4,}", lines[i + 1].strip()):
      out.append(ln + lines[i + 1].strip())
      i += 2
      continue
    out.append(ln)
    i += 1
  return out


def norm_deva(s: str) -> str:
  """Keep core Devanagari vowels/consonants/matras for fuzzy verse matching."""
  return "".join(ch for ch in s if 0x0905 <= ord(ch) <= 0x0939 or 0x093E <= ord(ch) <= 0x094C)


def ngrams(s: str, n: int = 4) -> set:
  if len(s) < n:
    return {s} if s else set()
  return {s[i : i + n] for i in range(len(s) - n + 1)}


def jaccard(a: set, b: set) -> float:
  if not a or not b:
    return 0.0
  return len(a & b) / len(a | b)


def split_frontmatter(txt: str) -> Tuple[str, str]:
  m = re.match(r"^(\+\+\+\n.*?\n\+\+\+\n|---\n.*?\n---\n)", txt, re.S)
  return (m.group(1), txt[m.end() :]) if m else ("", txt)


def build_host_vp_index(md_path: str) -> Tuple[Dict[int, set], Dict[int, int]]:
  """Index 1-based ``विश्वास-प्रस्तुतिः`` blocks in ``md_path``.

  Returns ``(vp_ngrams, sloka_num_to_vp_idx)`` so callers can align commentaries
  by exact Devanagari text similarity or explicit ``॥ N ॥`` verse numbers without
  falling prey to title/taniyan VP offsets.
  """
  txt = open(md_path, encoding="utf-8").read()
  _, body = split_frontmatter(txt)
  blocks = details_common.parse_top_level_details(body)
  vp_ngrams: Dict[int, set] = {}
  sloka_to_vp: Dict[int, int] = {}
  vp_idx = 0
  for _, _, title, bd in blocks:
    if title.startswith("विश्वास-प्रस्तुतिः"):
      vp_idx += 1
      vp_ngrams[vp_idx] = ngrams(norm_deva(bd))
      for m in re.finditer(r"॥\s*([०-९0-9]+)\s*॥", bd):
        sn = int(m.group(1).translate(DEVA_TO_ASCII))
        sloka_to_vp[sn] = vp_idx
  return vp_ngrams, sloka_to_vp


def interleave_into_wrapped_host(
  md_path: str,
  item_map: Dict[int, str],
  summary_label: str,
  intro_md: str = "",
  nig_md: str = "",
  base_offset: int = 0,
  prefer_mula_only: bool = False,
) -> Tuple[int, bool]:
  """Insert ``<details><summary>{summary_label}</summary>`` into host ``विश्वास-प्रस्तुतिः`` clusters.

  Appends inside an existing ``सर्वाष् टीकाः`` wrapper or wraps the new commentary + existing
  ``मूलम्`` block inside a fresh ``सर्वाष् टीकाः`` container. Idempotent per ``summary_label``
  and enforces balanced ``<details>`` tags before writing.
  """
  orig = open(md_path, encoding="utf-8").read()
  fm, body = split_frontmatter(orig)
  blocks = details_common.parse_top_level_details(body)

  clusters = []
  if prefer_mula_only:
    for st, en, ti, _ in blocks:
      if ti.startswith("मूलम्") or ti == "सर्वाष् टीकाः":
        clusters.append((st, en, ti, body[st:en]))
  else:
    i = 0
    while i < len(blocks):
      st, en, ti, _ = blocks[i]
      if ti.startswith("विश्वास-प्रस्तुतिः"):
        if i + 1 < len(blocks) and not blocks[i + 1][2].startswith("विश्वास-प्रस्तुतिः"):
          pst, pen, pti, _ = blocks[i + 1]
          clusters.append((pst, pen, pti, body[pst:pen]))
          i += 2
        else:
          clusters.append((st, en, "VP_ONLY", body[st:en]))
          i += 1
      else:
        i += 1

  new_body = body
  inserted = 0
  edits = []
  for k, comm in item_map.items():
    idx = k - 1 - base_offset
    if not (0 <= idx < len(clusters)):
      continue
    comm = comm.strip()
    if not comm:
      continue
    st, en, ti, raw = clusters[idx]
    if f"<summary>{summary_label}</summary>" in raw:
      continue
    if ti == "सर्वाष् टीकाः":
      cpos = raw.rfind("</details>")
      repl = (
        raw[:cpos].rstrip()
        + f"\n\n<details><summary>{summary_label}</summary>\n\n{comm}\n</details>\n</details>"
      )
    elif ti == "VP_ONLY":
      repl = (
        raw
        + f"\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n<details><summary>{summary_label}</summary>\n\n{comm}\n</details>\n</details>"
      )
    else:
      repl = (
        "<details><summary>सर्वाष् टीकाः</summary>\n\n"
        f"<details><summary>{summary_label}</summary>\n\n{comm}\n</details>\n\n"
        f"{raw}\n</details>"
      )
    edits.append((st, en, repl))
    inserted += 1

  for st, en, repl in sorted(edits, key=lambda x: -x[0]):
    new_body = new_body[:st] + repl + new_body[en:]

  intro_lbl = f"{summary_label} - अवतारिका"
  if intro_md.strip() and f"<summary>{intro_lbl}</summary>" not in new_body:
    new_body = (
      f"\n<details><summary>{intro_lbl}</summary>\n\n{intro_md.strip()}\n</details>\n\n"
      + new_body.lstrip("\n")
    )

  nig_lbl = f"{summary_label} - निगमनम्"
  if nig_md.strip() and f"<summary>{nig_lbl}</summary>" not in new_body:
    new_body = new_body.rstrip() + f"\n\n<details><summary>{nig_lbl}</summary>\n\n{nig_md.strip()}\n</details>\n"

  updated = fm + new_body
  changed = updated != orig
  if changed:
    assert_balanced(updated, md_path)
    open(md_path, "w", encoding="utf-8").write(updated)
  return inserted, changed
