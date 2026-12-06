"""Interleave Tiruvāymoḻi commentaries from ``bhagavad-viShayam/`` and ``IDu_en_rangasvAmI/``
into ``23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/sarva-prastutiH/`` (1,102 pāśuram files + 100 decade
``_index.md`` files).

Conventions:
- Every commentary / translation block uses the author name as its prefix.
- Verse translations (``सहस्रगीतिः (सं)`` extracted from ``sa_hi``'s ``मूलम् - N``, ``Hart``,
  ``गरणि-गद्यानुवादः``, and ``राजगोपालः`` when present) are grouped in ``अनुवादाः`` above ``मूलम्``.
- ``गरणि-प्रतिपदार्थः`` and ``गरणि-विस्तारः`` are wrapped in ``गरणिः``.
- ``प्रतिपदार्थः (UV)`` is renamed to ``उत्तमूर् वीरराघवाचार्यः - प्रतिपदार्थः`` and wrapped together
  with ``उत्तमूर् वीरराघवाचार्यः - व्याख्यानम्`` inside ``उत्तमूर् वीरराघवाचार्यः``.
- The Īḍu wrapper (``नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००)``) orders layers strictly as:
  1. ``नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (मणिप्रवाळम्)``
  2. ``नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (संस्कृत-हिन्दी-अनुवादः)``
  3. ``Rangaswami - ईडु (en)``

Run ``--dry-run`` first to inspect exact per-commentary coverage counts before writing.
"""

from __future__ import annotations

import argparse
import os
import re
from typing import Dict, List, Optional, Tuple

from doc_curation.md.content_processor.details.common import parse_details
from doc_curation.md.content_processor.footnote import helper as footnote_helper

TVM_ROOT = (
  "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kAvyam/drAviDam/"
  "4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892"
)
BV_ROOT = os.path.join(TVM_ROOT, "bhagavad-viShayam")
SARVA_ROOT = os.path.join(TVM_ROOT, "sarva-prastutiH")
IDU_EN_ROOT = (
  "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kAvyam/drAviDam/"
  "4k-divya-prabandha/IDu_en_rangasvAmI"
)

_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

# Author-prefixed canonical block titles
TITLE_6K = "तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (६०००)"
TITLE_9K = "नञ्जीयर् - ऒम्बदिनायिरप्पडि (९०००)"
TITLE_12K = "वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (१२०००)"
TITLE_IDU = "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००)"
TITLE_IDU_MP = "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम्"
TITLE_IDU_SAHI = "श्रीरङ्गदेशिक-स्वामी"
TITLE_IDU_EN = "Rangaswami - ईडु (en)"
TITLE_KUMBHA = "कुम्भकोणाण्डवऩ्"
TITLE_UV = "उत्तमूर् वीरराघवाचार्यः"
TITLE_GARANI = "गरणिः"
TITLE_ANUVADA = "अनुवादाः"
TITLE_SAHASRAGITI = "श्रीरङ्गदेशिक-स्वामी - सहस्रगीतिः (सं)"
TITLE_VENKATA_SHESHA = "वेङ्कट-शेषः - प्रतिबिम्ब-लहरी"
TITLE_KALKI_SA = "कल्कि-नरसिंहः - सहस्रगाथा-रत्नावली (सं)"
TITLE_KALKI_SA_RAW = "कल्कि-नरसिंहः - सहस्रगाथा-रत्नावली (सं) (यान्त्रिक-पाठः)"
TITLE_KALKI_KN = "कल्कि-नरसिंहः (क)"
TITLE_KALKI_KN_RAW = "कल्कि-नरसिंहः (क) (यान्त्रिक-पाठः)"

# Decade _index.md titles
TITLE_SANGATI = "वादिकेसरि-जीयर् - द्रमिडोपनिषत्-सङ्गतिः"
TITLE_6K_IN = "तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (प्रवेशम्)"
TITLE_12K_IN = "वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (प्रवेशम्)"
TITLE_IDU_IN = "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००, प्रवेशम्)"
TITLE_IDU_MP_IN = "नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै-मूलम् (प्रवेशम्)"
TITLE_IDU_SAHI_IN = "श्रीरङ्गदेशिक-स्वामी - प्रवेशम्"
TITLE_IDU_EN_IN = "Rangaswami - ईडु (en - प्रवेशम्)"

# Legacy + current managed titles (so re-runs cleanly migrate/replace old titles idempotently)
MANAGED_TITLES = {
  # Current canonical
  TITLE_6K,
  TITLE_9K,
  TITLE_12K,
  TITLE_IDU,
  TITLE_KUMBHA,
  TITLE_UV,
  TITLE_GARANI,
  TITLE_ANUVADA,
  TITLE_SANGATI,
  TITLE_6K_IN,
  TITLE_12K_IN,
  TITLE_IDU_IN,
  # Previous pass titles (migrated cleanly on re-run)
  "आऱायिरप्पडि (तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ्)",
  "ऒम्बदिनायिरप्पडि (नञ्जीयर्)",
  "पऩ्ऩीरायिरप्पडि (वादिकेसरि-जीयर्)",
  "ईडु (३६०००-पडि)",
  "द्रमिडोपनिषत्-सङ्गतिः (वादिकेसरिः)",
  "आऱायिरप्पडि - प्रवेशम्",
  "पऩ्ऩीरायिरप्पडि - प्रवेशम्",
  "ईडु (३६०००-पडि) - प्रवेशम्",
}

# Tamil ordinal -> 1-based pāśuram number (13..10 checked BEFORE 1..9 so पदिमूऩ्ऱाम् -> 13 not 3!)
_ORD_MAP = [
  (re.compile(r"पदिमूऩ्ऱाम्"), 13),
  (re.compile(r"पऩ्ऩिरण्डाम्"), 12),
  (re.compile(r"पदि(?:ऩॊऩ्ऱाम्|ऩ्मुदल्|ऩ्मुदऱ्|\?ॆऩाऩ्ऱाम्|ऩोराम्)"), 11),
  (re.compile(r"पत्ताम्"), 10),
  (re.compile(r"मुदल्|मुदऱ्"), 1),
  (re.compile(r"इरण्डाम्"), 2),
  (re.compile(r"मूऩ्ऱाम्|मूऩ्ऱु"), 3),
  (re.compile(r"नालाम्|नाऩ्गाम्"), 4),
  (re.compile(r"ऐन्दाम्|अञ्जाम्"), 5),
  (re.compile(r"आऱाम्"), 6),
  (re.compile(r"एऴाम्"), 7),
  (re.compile(r"ऎट्टाम्"), 8),
  (re.compile(r"ऒऩ्बदाम्"), 9),
]


def _parse_top_details(content: str):
  return parse_details(content, require_summary=True)


def _strip_frontmatter(text: str) -> Tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      return "+++" + parts[1] + "+++", parts[2]
  return "", text


def _deva_int(s: str) -> int:
  return int(s.translate(_DEV_TO_ASCII))


def _expected_verses(c: int, d: int) -> int:
  return 13 if (c == 2 and d == 7) else 11


def _parse_paattu_heading(line: str) -> Optional[int]:
  m = re.match(
    r"^\s*\*\*\s*([^*]{2,36}?)\s*(?:पाट्टु|बाट्टु|पाशुरम्|तिरुमॊऴि)\s*[:.]?\s*\*\*\s*$",
    line,
  )
  if not m:
    return None
  w = m.group(1)
  for pat, num in _ORD_MAP:
    if pat.search(w):
      return num
  return None


def _bind_local_footnotes(chunk: str, all_fn_defs: Dict[str, str]) -> str:
  """Attach only footnote definitions referenced inside ``chunk`` and place them near use."""
  refs = list(dict.fromkeys(re.findall(r"\[\^([^\]]+)\](?!:)", chunk)))
  if not refs or not all_fn_defs:
    return chunk.strip()
  defs_to_add = []
  for r in refs:
    if r in all_fn_defs and f"[^{r}]:" not in chunk:
      defs_to_add.append(all_fn_defs[r])
  if not defs_to_add:
    return chunk.strip()
  combined = chunk.strip() + "\n\n" + "\n\n".join(defs_to_add)
  try:
    combined = footnote_helper.define_footnotes_near_use(combined, preserve_ids=True)
  except Exception:
    pass
  return combined.strip()


def _extract_fn_defs(text: str) -> Tuple[str, Dict[str, str]]:
  """Split out Markdown footnote definitions ``[^id]: ...`` (including indented continuations)."""
  lines = text.splitlines()
  fn_defs: Dict[str, str] = {}
  body_lines: List[str] = []
  i = 0
  while i < len(lines):
    m = re.match(r"^\[\^([^\]]+)\]:(.*)$", lines[i])
    if m:
      fid = m.group(1)
      buf = [lines[i]]
      i += 1
      while i < len(lines) and (
        lines[i].startswith("    ")
        or lines[i].startswith("\t")
        or (
          lines[i].strip() == ""
          and i + 1 < len(lines)
          and (lines[i + 1].startswith("    ") or lines[i + 1].startswith("\t"))
        )
      ):
        buf.append(lines[i])
        i += 1
      fn_defs[fid] = "\n".join(buf).rstrip()
    else:
      body_lines.append(lines[i])
      i += 1
  return "\n".join(body_lines), fn_defs


# ---------------------------------------------------------------------------
# Parsers for each commentary source
# ---------------------------------------------------------------------------

def parse_6k_padi() -> Tuple[Dict[Tuple[int, int, int], str], Dict[Tuple[int, int], str]]:
  """Parse 6,000 Paḍi (``6k_tiruk-kurugaip-pirAn-piLLAn/rA/{01..10}/{01..10}_*.md``)."""
  verses: Dict[Tuple[int, int, int], str] = {}
  intros: Dict[Tuple[int, int], str] = {}
  root = os.path.join(BV_ROOT, "6k_tiruk-kurugaip-pirAn-piLLAn", "rA")
  for c in range(1, 11):
    cdir = os.path.join(root, f"{c:02d}")
    if not os.path.isdir(cdir):
      continue
    files = sorted(f for f in os.listdir(cdir) if f.endswith(".md") and f != "_index.md")
    for d, fn in enumerate(files, 1):
      _, body = _strip_frontmatter(open(os.path.join(cdir, fn), encoding="utf-8").read())
      lines = body.splitlines()
      starts = [i for i, l in enumerate(lines) if re.match(r"^[२३][०-९]{3}\b", l.strip())]
      if not starts:
        continue
      intro_lines = [l for l in lines[:starts[0]] if l.strip() and not l.strip().startswith("तिरुवाय्मॊऴि -")]
      if intro_lines:
        intros[(c, d)] = "\n\n".join(l.strip() for l in intro_lines)
      for idx, s_idx in enumerate(starts):
        e_idx = starts[idx + 1] if idx + 1 < len(starts) else len(lines)
        chunk = lines[s_idx:e_idx]
        comm_start = 0
        for k, cl in enumerate(chunk):
          if re.search(r"[१-९०]+।+[१-९०]+।+[१-९०]+", cl):
            comm_start = k + 1
            break
        comm_text = "\n".join(chunk[comm_start:]).strip()
        if comm_text:
          verses[(c, d, idx + 1)] = comm_text
  return verses, intros


def parse_12k_and_36k_manipravala() -> Tuple[
  Dict[Tuple[int, int, int], str],
  Dict[Tuple[int, int], str],
  Dict[Tuple[int, int, int], str],
  Dict[Tuple[int, int], str],
]:
  """Parse 12,000 Paḍi and 36,000 Paḍi (Īḍu Maṇipravāḷa) from ``sarva-prastutiH/{01..04}/{01..10}.md``."""
  v12: Dict[Tuple[int, int, int], str] = {}
  i12: Dict[Tuple[int, int], str] = {}
  v36: Dict[Tuple[int, int, int], str] = {}
  i36: Dict[Tuple[int, int], str] = {}
  root = os.path.join(
    BV_ROOT,
    "12k_vAdikesari-jIyar__36k_IDu_nam-piLLai_vaDakkut-tiru-vIdi-piLLai",
    "sarva-prastutiH",
  )

  p12_re = re.compile(r"^\s*\*\*\s*(?:प\b|प(?:\s*\*\*)?(?:\s|[–—:.-]|$)|पऩ्ऩीरायिरप्पडि)|^\s*प\s*[–—-]")
  # Exclude Tamil verse word ईडुम् (e.g. 1.6.3 **ईडुम् ऎडुप्पुम्इल् ईसऩ्**)
  p36_re = re.compile(r"^\s*(?:\*\*)?\s*ईडु(?:मुप्पत्ताऱायिरप्पडि|\*\*|\s|[–—।:ः.-]|$)")

  for c in range(1, 5):
    for d in range(1, 11):
      fp = os.path.join(root, f"{c:02d}", f"{d:02d}.md")
      if not os.path.exists(fp):
        continue
      _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
      lines = body.splitlines()
      marks: List[Tuple[int, int]] = []
      for i, l in enumerate(lines):
        vn = _parse_paattu_heading(l)
        if vn is not None:
          marks.append((i, vn))

      def _split_12_36(seg_lines: List[str]) -> Tuple[str, str]:
        idx12 = next((k for k, l in enumerate(seg_lines) if p12_re.match(l)), None)
        idx36 = next((k for k, l in enumerate(seg_lines) if p36_re.match(l)), None)
        t12 = ""
        t36 = ""
        if idx12 is not None and idx36 is not None and idx12 < idx36:
          t12 = "\n".join(seg_lines[idx12:idx36]).strip()
          t36 = "\n".join(seg_lines[idx36:]).strip()
        elif idx36 is not None:
          t36 = "\n".join(seg_lines[idx36:]).strip()
        elif idx12 is not None:
          t12 = "\n".join(seg_lines[idx12:]).strip()
        return t12, t36

      if marks:
        first_idx, first_vn = marks[0]
        pre_lines = lines[:first_idx]
        if first_vn == 2:
          p1_star = next((k for k, l in enumerate(pre_lines) if re.match(r"^\s*\*\*\\\*", l)), None)
          if p1_star is not None:
            t12_in, t36_in = _split_12_36(pre_lines[:p1_star])
            if t12_in: i12[(c, d)] = t12_in
            if t36_in: i36[(c, d)] = t36_in
            t12_1, t36_1 = _split_12_36(pre_lines[p1_star:])
            if t12_1: v12[(c, d, 1)] = t12_1
            if t36_1: v36[(c, d, 1)] = t36_1
          else:
            t12_in, t36_in = _split_12_36(pre_lines)
            if t12_in: i12[(c, d)] = t12_in
            if t36_in: i36[(c, d)] = t36_in
        else:
          t12_in, t36_in = _split_12_36(pre_lines)
          if t12_in: i12[(c, d)] = t12_in
          if t36_in: i36[(c, d)] = t36_in

        for mi, (s_idx, vn) in enumerate(marks):
          e_idx = marks[mi + 1][0] if mi + 1 < len(marks) else len(lines)
          seg = lines[s_idx:e_idx]
          next_vn = marks[mi + 1][1] if mi + 1 < len(marks) else vn + 1
          if next_vn == vn + 2:
            eedu_hits = [k for k, l in enumerate(seg) if p36_re.match(l)]
            if len(eedu_hits) >= 2:
              split_k = next(
                (k for k in range(eedu_hits[0] + 1, eedu_hits[1]) if re.match(r"^\s*\*\*(?:\\\*|प\b)", seg[k])),
                eedu_hits[1],
              )
              t12_a, t36_a = _split_12_36(seg[:split_k])
              t12_b, t36_b = _split_12_36(seg[split_k:])
              if t12_a: v12[(c, d, vn)] = t12_a
              if t36_a: v36[(c, d, vn)] = t36_a
              if t12_b: v12[(c, d, vn + 1)] = t12_b
              if t36_b: v36[(c, d, vn + 1)] = t36_b
              continue
          t12, t36 = _split_12_36(seg)
          if t12: v12[(c, d, vn)] = t12
          if t36: v36[(c, d, vn)] = t36
  return v12, i12, v36, i36


def parse_idu_sa_hi() -> Tuple[
  Dict[Tuple[int, int, int], str],
  Dict[Tuple[int, int], str],
  Dict[Tuple[int, int, int], str],
]:
  """Parse Īḍu Sanskrit+Hindi translation from ``sa_hi/{01..10}/{01..10}.md``.

  Returns ``(idu_sahi_verses, idu_sahi_intros, sahasragiti_sa_verses)`` where each verse's
  ``<details><summary>मूलम् - N</summary>`` (the Sanskrit metrical translation *Sahasragīti*)
  is cleanly separated into ``sahasragiti_sa_verses`` for placement inside ``अनुवादाः``.
  """
  verses: Dict[Tuple[int, int, int], str] = {}
  intros: Dict[Tuple[int, int], str] = {}
  sahasragiti: Dict[Tuple[int, int, int], str] = {}
  root = os.path.join(
    BV_ROOT,
    "12k_vAdikesari-jIyar__36k_IDu_nam-piLLai_vaDakkut-tiru-vIdi-piLLai",
    "sa_hi",
  )
  for c in range(1, 11):
    for d in range(1, 11):
      fp = os.path.join(root, f"{c:02d}", f"{d:02d}.md")
      if not os.path.exists(fp):
        continue
      _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
      matches = list(re.finditer(r"(?m)^##\s+([०-९0-9]+)\b.*$", body))
      if not matches:
        continue
      pre = body[:matches[0].start()].strip()
      if pre:
        pre = pre.replace("<details open><summary>", "<details><summary>")
        intros[(c, d)] = pre
      for i, m in enumerate(matches):
        vnum = _deva_int(m.group(1))
        end = matches[i + 1].start() if i + 1 < len(matches) else len(body)
        chunk = body[m.end():end].strip()
        if not chunk:
          continue
        chunk = chunk.replace("<details open><summary>", "<details><summary>")
        # Repair unclosed <details> before a sibling <details> (e.g. 02/02 v5)
        if chunk.count("<details") > chunk.count("</details>"):
          fixed_lines: List[str] = []
          depth = 0
          for ln in chunk.splitlines():
            if "<details" in ln:
              if depth > 0:
                fixed_lines.append("</details>")
                fixed_lines.append("")
                depth -= 1
              depth += ln.count("<details")
            if "</details>" in ln:
              depth = max(0, depth - ln.count("</details>"))
            fixed_lines.append(ln)
          while depth > 0:
            fixed_lines.append("</details>")
            depth -= 1
          chunk = "\n".join(fixed_lines)

        # Separate `<details><summary>मूलम् - N</summary>` (Sahasragīti Sanskrit verse translation)
        sub_blocks = _parse_top_details(chunk)
        if sub_blocks:
          kept_parts: List[str] = []
          for sb in sub_blocks:
            t = sb.title.strip()
            if re.match(r"^मूलम्(?:\s*[-–]|$)", t):
              if sb.body.strip():
                sahasragiti[(c, d, vnum)] = sb.body.strip()
            else:
              kept_parts.append(chunk[sb.start:sb.end].strip())
          rem = "\n\n".join(kept_parts).strip()
          if rem:
            verses[(c, d, vnum)] = rem
        else:
          verses[(c, d, vnum)] = chunk
  return verses, intros, sahasragiti


def parse_idu_en_rangaswami() -> Tuple[Dict[Tuple[int, int, int], str], Dict[Tuple[int, int], str]]:
  """Parse Prof. J. Rangaswami's English Īḍu translation (Centum 1, Decades 1.1..1.10)."""
  verses: Dict[Tuple[int, int, int], str] = {}
  intros: Dict[Tuple[int, int], str] = {}
  files = [
    (1, 1, os.path.join(IDU_EN_ROOT, "vol1", "v1_02_tvm_1-1.md")),
    (1, 2, os.path.join(IDU_EN_ROOT, "vol1", "v1_03_tvm_1-2.md")),
    (1, 3, os.path.join(IDU_EN_ROOT, "vol1", "v1_04_tvm_1-3.md")),
    (1, 4, os.path.join(IDU_EN_ROOT, "vol1", "v1_05_tvm_1-4.md")),
    (1, 5, os.path.join(IDU_EN_ROOT, "vol1", "v1_06_tvm_1-5.md")),
    (1, 6, os.path.join(IDU_EN_ROOT, "vol2", "v2_01_tvm_1-6.md")),
    (1, 7, os.path.join(IDU_EN_ROOT, "vol2", "v2_02_tvm_1-7.md")),
    (1, 8, os.path.join(IDU_EN_ROOT, "vol2", "v2_03_tvm_1-8.md")),
    (1, 9, os.path.join(IDU_EN_ROOT, "vol2", "v2_04_tvm_1-9.md")),
    (1, 10, os.path.join(IDU_EN_ROOT, "vol2", "v2_05_tvm_1-10.md")),
  ]
  for c, d, fp in files:
    if not os.path.exists(fp):
      continue
    _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
    body_no_defs, fn_defs = _extract_fn_defs(body)
    app_m = re.search(r"(?m)^##\s+APPENDIX\s+1:", body_no_defs)
    if app_m:
      body_no_defs = body_no_defs[:app_m.start()]
    body_no_defs = re.sub(r"(?m)^\*\*References\*\*\s*$", "", body_no_defs)

    pat = re.compile(rf"(?m)^###\s+{c}\.{d}:(\d+)\.?\s+.*$")
    ms = list(pat.finditer(body_no_defs))
    if not ms:
      continue
    intro_raw = body_no_defs[:ms[0].start()].strip()
    if intro_raw:
      intro_raw = re.sub(r"(?m)^#{1,6}\s+(.+)$", r"**\1**", intro_raw)
      intros[(c, d)] = _bind_local_footnotes(intro_raw, fn_defs)
    for i, m in enumerate(ms):
      vnum = int(m.group(1))
      end = ms[i + 1].start() if i + 1 < len(ms) else len(body_no_defs)
      chunk = body_no_defs[m.start():end].strip()
      chunk = re.sub(r"(?m)^#{1,6}\s+(.+)$", r"**\1**", chunk)
      verses[(c, d, vnum)] = _bind_local_footnotes(chunk, fn_defs)
  return verses, intros


def parse_details_per_decade_dir(subdir: str) -> Dict[Tuple[int, int, int], str]:
  """Parse 100-file commentary directories with 1 `<details>` block per pāśuram (uttamUr, kumbhakoNANDavan)."""
  verses: Dict[Tuple[int, int, int], str] = {}
  root = os.path.join(BV_ROOT, subdir)
  for c in range(1, 11):
    cdir = os.path.join(root, f"{c:02d}")
    if not os.path.isdir(cdir):
      continue
    files = sorted(f for f in os.listdir(cdir) if f.endswith(".md") and f != "_index.md")
    for d, fn in enumerate(files, 1):
      _, body = _strip_frontmatter(open(os.path.join(cdir, fn), encoding="utf-8").read())
      blocks = _parse_top_details(body)
      exp = _expected_verses(c, d)
      if len(blocks) == exp:
        for vi, blk in enumerate(blocks, 1):
          inner = blk.body.strip()
          if inner:
            verses[(c, d, vi)] = inner
  return verses


def parse_vadikesari_sangati() -> Dict[Tuple[int, int], str]:
  """Parse Vādikesari Dramiḍopaniṣat-saṅgatiḥ (1 verse per decade for ``_index.md`` — 100/100)."""
  out: Dict[Tuple[int, int], str] = {}
  root = os.path.join(BV_ROOT, "vAdi-kesari-dramiDopaniShat-sangatiH")
  for c in range(1, 11):
    fp = os.path.join(root, f"{c:02d}.md")
    if not os.path.exists(fp):
      continue
    _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
    blocks = _parse_top_details(body)
    for bi, blk in enumerate(blocks):
      if "विश्वास-प्रस्तुतिः" not in blk.title:
        continue
      txt = blk.body.strip()
      ms = list(re.finditer(r"॥\s*([०-९]+)[–-]([०-९]+)(?:\s*॥)?", txt))
      if len(ms) == 1:
        cc, dd = _deva_int(ms[0].group(1)), _deva_int(ms[0].group(2))
        out[(cc, dd)] = txt
      elif len(ms) >= 2:
        # Handle merged block (e.g. 05.md has 5-8 tail + 5-9 together; 5-8's first 3 lines sit just before blk.start)
        prev_end = blocks[bi - 1].end if bi > 0 else 0
        leading_bare = body[prev_end:blk.start].strip()
        pos = 0
        for mi, m in enumerate(ms):
          cc, dd = _deva_int(m.group(1)), _deva_int(m.group(2))
          piece = txt[pos:m.end()].strip()
          if mi == 0 and leading_bare:
            piece = leading_bare + "\n" + piece
          out[(cc, dd)] = piece
          pos = m.end()
      else:
        # Handle 01.md v5 whose VP ends with `॥ ५` instead of `॥ १–५ ॥`
        m_single = re.search(r"॥\s*([०-९]+)\s*$", txt)
        if m_single:
          dd = _deva_int(m_single.group(1))
          if 1 <= dd <= 10 and (c, dd) not in out:
            out[(c, dd)] = txt + " ॥"
  return out


def parse_9k_padi() -> Dict[Tuple[int, int, int], str]:
  """Parse 9,000 Paḍi (``9k_nan-jIyar_nam-piLLai/{01..04}.md`` — 442/442)."""
  verses: Dict[Tuple[int, int, int], str] = {}
  root = os.path.join(BV_ROOT, "9k_nan-jIyar_nam-piLLai")
  for c in range(1, 5):
    fp = os.path.join(root, f"{c:02d}.md")
    if not os.path.exists(fp):
      continue
    _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
    lines = body.splitlines()
    raw_marks: List[Tuple[int, int]] = []
    for k, l in enumerate(lines):
      st = l.strip()
      m_h = re.match(r"^###\s+([०-९]+)\b", st)
      if m_h:
        vn = _deva_int(m_h.group(1))
        if vn >= 2:
          raw_marks.append((k, vn))
      else:
        vn = _parse_paattu_heading(st)
        if vn is not None and vn >= 2:
          raw_marks.append((k, vn))

    dec_groups: List[List[Tuple[int, int]]] = []
    for k, vn in raw_marks:
      if not dec_groups or vn <= dec_groups[-1][-1][1]:
        dec_groups.append([(k, vn)])
      else:
        dec_groups[-1].append((k, vn))
    if len(dec_groups) != 10:
      continue

    for d_i, grp in enumerate(dec_groups):
      d = d_i + 1
      first_k = grp[0][0]
      prev_end = dec_groups[d_i - 1][-1][0] if d_i > 0 else 0
      v1_k = prev_end + 1
      for k in range(first_k - 1, prev_end, -1):
        if re.match(r"^(?:###\s+०१\b|\*\*मुदल्\s*(?:पाट्टु|बाट्टु)|\*\*अव--)", lines[k].strip()):
          v1_k = k
          if "मुदल्" in lines[k]:
            break
      next_v1_k = len(lines)
      if d_i + 1 < 10:
        nf = dec_groups[d_i + 1][0][0]
        last_k = grp[-1][0]
        next_v1_k = nf
        for k in range(nf - 1, last_k, -1):
          if re.match(r"^(?:###\s+०१\b|\*\*मुदल्\s*(?:पाट्टु|बाट्टु)|\*\*अव--)", lines[k].strip()):
            next_v1_k = k
            if "मुदल्" in lines[k]:
              break
      full_marks = [(v1_k, 1)] + grp
      for mi, (mk, vn) in enumerate(full_marks):
        me = full_marks[mi + 1][0] if mi + 1 < len(full_marks) else next_v1_k
        start_line = mk + 1 if lines[mk].strip().startswith("###") else mk
        txt = "\n".join(lines[start_line:me]).strip()
        if txt:
          verses[(c, d, vn)] = txt
  return verses


def _build_details(title: str, body: str) -> str:
  return f"<details><summary>{title}</summary>\n\n{body.strip()}\n</details>"


def _build_idu_wrapper(
  title: str,
  mp_text: Optional[str],
  sahi_text: Optional[str],
  en_text: Optional[str],
  *,
  is_intro: bool = False,
) -> Optional[str]:
  """Build the Īḍu wrapper in the exact sequence: Maṇipravāḷa, sa+hi, en (author-prefixed)."""
  sub_blocks: List[str] = []
  if mp_text:
    sub_blocks.append(_build_details(TITLE_IDU_MP_IN if is_intro else TITLE_IDU_MP, mp_text))
  if sahi_text:
    sub_blocks.append(_build_details(TITLE_IDU_SAHI_IN if is_intro else TITLE_IDU_SAHI, sahi_text))
  if en_text:
    sub_blocks.append(_build_details(TITLE_IDU_EN_IN if is_intro else TITLE_IDU_EN, en_text))
  if not sub_blocks:
    return None
  return _build_details(title, "\n\n".join(sub_blocks))


def _update_decade_index(md_text: str, new_blocks: List[Tuple[str, str]]) -> str:
  """Idempotently update decade ``_index.md`` ``सर्वाष् टीकाः`` preserving unmanaged blocks verbatim."""
  if not new_blocks:
    return md_text
  fm, body = _strip_frontmatter(md_text)
  top_blocks = _parse_top_details(body)
  sarva_blk = next((b for b in top_blocks if b.title.strip() == "सर्वाष् टीकाः"), None)

  new_map = dict(new_blocks)
  if sarva_blk is None:
    inner = "\n\n".join(blk_md for _, blk_md in new_blocks)
    wrapper = _build_details("सर्वाष् टीकाः", inner)
    pre = body.strip()
    return (fm + "\n\n" if fm else "") + (pre + "\n\n" if pre else "") + wrapper + "\n"

  inner_blocks = _parse_top_details(sarva_blk.body)
  kept_chunks: List[str] = []
  for ib in inner_blocks:
    t = ib.title.strip()
    if t in MANAGED_TITLES or t in new_map:
      continue
    kept_chunks.append(sarva_blk.body[ib.start:ib.end].strip())
  for _, blk_md in new_blocks:
    kept_chunks.append(blk_md.strip())

  new_sarva = _build_details("सर्वाष् टीकाः", "\n\n".join(kept_chunks))
  new_body = body[:sarva_blk.start] + new_sarva + body[sarva_blk.end:]
  return (fm + "\n\n" if fm else "") + new_body.lstrip("\n")


def _update_pasuram_file(
  md_text: str,
  *,
  sahasragiti_text: Optional[str],
  v6_text: Optional[str],
  v9_text: Optional[str],
  v12_text: Optional[str],
  idu_blk: Optional[str],
  kumbha_text: Optional[str],
  uv_vyakhya_text: Optional[str],
) -> str:
  """Idempotently restructure & interleave a pāśuram file's ``सर्वाष् टीकाः`` block.

  Order inside ``सर्वाष् टीकाः``:
  1. ``अनुवादाः`` (``सहस्रगीतिः (सं)``, ``Hart``, ``गरणि-गद्यानुवादः``, ``राजगोपालः``)
  2. ``मूलम् - DP_...`` (Tamil original)
  3. ``गरणिः`` (``गरणि-प्रतिपदार्थः``, ``गरणि-विस्तारः``)
  4. Any other preserved host blocks (e.g. ``वेङ्कट-शेषः``, ``कल्कि-नरसिंहः``, ``वेङ्कटनाथः``, ``विस्तारः``)
  5. ``तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (६०००)``
  6. ``नञ्जीयर् - ऒम्बदिनायिरप्पडि (९०००)``
  7. ``वादिकेसरि-जीयर् - पऩ्ऩीरायिरप्पडि (१२०००)``
  8. ``नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००)`` (mp -> sa_hi -> Rangaswami en)
  9. ``कुम्भकोणाण्डवऩ्``
  10. ``उत्तमूर् वीरराघवाचार्यः`` (``उत्तमूर् वीरराघवाचार्यः - प्रतिपदार्थः`` + ``उत्तमूर् वीरराघवाचार्यः - व्याख्यानम्``)
  """
  fm, body = _strip_frontmatter(md_text)
  top_blocks = _parse_top_details(body)
  sarva_blks = [b for b in top_blocks if b.title.strip() == "सर्वाष् टीकाः"]
  if not sarva_blks:
    return md_text
  sarva_blk = sarva_blks[0]

  inner_blocks = []
  for sb_top in sarva_blks:
    inner_blocks.extend((ib, sb_top.body) for ib in _parse_top_details(sb_top.body))

  # Collect existing host blocks (unwrapping previous अनुवादाः / गरणिः / उत्तमूर् wrappers for idempotence)
  mula_blocks: List[str] = []
  hart_blocks: List[str] = []
  garani_gadya_blocks: List[str] = []
  rajagopala_blocks: List[str] = []
  garani_other_blocks: List[str] = []
  uv_pratipadartha_blocks: List[str] = []
  other_preserved: List[str] = []

  def _classify_leaf(title: str, raw_blk: str, leaf_body: str):
    if title.startswith("मूलम्"):
      mula_blocks.append(raw_blk)
    elif title.startswith("Hart"):
      hart_blocks.append(raw_blk)
    elif title.startswith("गरणि-गद्यानुवादः"):
      garani_gadya_blocks.append(raw_blk)
    elif title.startswith("राजगोपालः"):
      rajagopala_blocks.append(raw_blk)
    elif title.startswith("गरणि-"):
      garani_other_blocks.append(raw_blk)
    elif title.startswith("प्रतिपदार्थः (UV)"):
      # Author-prefix UV pratipadārtha
      suffix = title[len("प्रतिपदार्थः (UV)"):].strip()
      new_title = f"{TITLE_UV} - प्रतिपदार्थः" + (f" {suffix}" if suffix else "")
      uv_pratipadartha_blocks.append(_build_details(new_title, leaf_body))
    elif title.startswith(f"{TITLE_UV} - प्रतिपदार्थः"):
      uv_pratipadartha_blocks.append(raw_blk)
    elif title in (TITLE_SAHASRAGITI, f"{TITLE_UV} - व्याख्यानम्") or title in MANAGED_TITLES:
      # Regenerated from source below
      pass
    else:
      other_preserved.append(raw_blk)

  for ib, src_body in inner_blocks:
    t = ib.title.strip()
    raw = src_body[ib.start:ib.end].strip()
    if t == TITLE_ANUVADA:
      for sb in _parse_top_details(ib.body):
        _classify_leaf(sb.title.strip(), ib.body[sb.start:sb.end].strip(), sb.body)
    elif t == TITLE_GARANI:
      for sb in _parse_top_details(ib.body):
        _classify_leaf(sb.title.strip(), ib.body[sb.start:sb.end].strip(), sb.body)
    elif t == TITLE_UV:
      subs = _parse_top_details(ib.body)
      if subs:
        for sb in subs:
          _classify_leaf(sb.title.strip(), ib.body[sb.start:sb.end].strip(), sb.body)
      # else: plain previous UV vyākhyānam block -> regenerated below
    elif t in MANAGED_TITLES:
      continue
    else:
      _classify_leaf(t, raw, ib.body)

  ordered_chunks: List[str] = []

  # 1. अनुवादाः (above मूलम्)
  anuvada_subs: List[str] = []
  if sahasragiti_text:
    anuvada_subs.append(_build_details(TITLE_SAHASRAGITI, sahasragiti_text))
  anuvada_subs.extend(hart_blocks)
  anuvada_subs.extend(garani_gadya_blocks)
  anuvada_subs.extend(rajagopala_blocks)
  if anuvada_subs:
    ordered_chunks.append(_build_details(TITLE_ANUVADA, "\n\n".join(anuvada_subs)))

  # 2. मूलम् (Tamil original)
  ordered_chunks.extend(mula_blocks)

  # 3. Other preserved host blocks (वेङ्कट-शेषः, कल्कि-नरसिंहः, वेङ्कटनाथः, विस्तारः)
  ordered_chunks.extend(other_preserved)

  # 4. गरणिः wrapper (गरणि-प्रतिपदार्थः + गरणि-विस्तारः)
  if garani_other_blocks:
    ordered_chunks.append(_build_details(TITLE_GARANI, "\n\n".join(garani_other_blocks)))

  # 5..9 Traditional Bhagavad-viṣayam commentaries (author-prefixed)
  if v6_text:
    ordered_chunks.append(_build_details(TITLE_6K, v6_text))
  if v9_text:
    ordered_chunks.append(_build_details(TITLE_9K, v9_text))
  if v12_text:
    ordered_chunks.append(_build_details(TITLE_12K, v12_text))
  if idu_blk:
    ordered_chunks.append(idu_blk)
  if kumbha_text:
    ordered_chunks.append(_build_details(TITLE_KUMBHA, kumbha_text))

  # 10. उत्तमूर् वीरराघवाचार्यः wrapper (प्रतिपदार्थः + व्याख्यानम्)
  uv_subs: List[str] = list(uv_pratipadartha_blocks)
  if uv_vyakhya_text:
    uv_subs.append(_build_details(f"{TITLE_UV} - व्याख्यानम्", uv_vyakhya_text))
  if uv_subs:
    ordered_chunks.append(_build_details(TITLE_UV, "\n\n".join(uv_subs)))

  new_sarva = _build_details("सर्वाष् टीकाः", "\n\n".join(ordered_chunks))
  # Replace first सर्वाष् टीकाः and remove any extra merged sibling सर्वाष् टीकाः blocks
  parts: List[str] = []
  cursor = 0
  for idx_s, sb_top in enumerate(sarva_blks):
    parts.append(body[cursor:sb_top.start])
    if idx_s == 0:
      parts.append(new_sarva)
    cursor = sb_top.end
  parts.append(body[cursor:])
  new_body = re.sub(r"\n{3,}", "\n\n", "".join(parts)).strip() + "\n"
  return (fm + "\n\n" if fm else "") + new_body.lstrip("\n")


def run(*, dry_run: bool = False):
  v6, i6 = parse_6k_padi()
  v9 = parse_9k_padi()
  v12, i12, v36, i36 = parse_12k_and_36k_manipravala()
  v_sahi, i_sahi, v_sahasragiti = parse_idu_sa_hi()
  v_en, i_en = parse_idu_en_rangaswami()
  v_kumbha = parse_details_per_decade_dir("kumbhakoNANDavan")
  v_uv = parse_details_per_decade_dir("uttamUr-vIrarAghavaH")
  vk_sangati = parse_vadikesari_sangati()

  print("=== PARSER COVERAGE REPORT ===")
  print(f"  6k Paḍi (Piḷḷāṉ):          verses={len(v6):>4}/1102, decade_intros={len(i6):>3}/100")
  print(f"  9k Paḍi (Nañjīyar, C1-4):  verses={len(v9):>4}/442")
  print(f"  12k Paḍi (Vādikesari C1-4):verses={len(v12):>4}/442, decade_intros={len(i12):>3}/40")
  print(f"  36k Īḍu Maṇipravāḷa (C1-4):verses={len(v36):>4}/442, decade_intros={len(i36):>3}/40")
  print(f"  36k Īḍu sa+hi (C1-10):     verses={len(v_sahi):>4}/1102, decade_intros={len(i_sahi):>3}/100")
  print(f"  Sahasragīti (sa, ex-sa_hi):verses={len(v_sahasragiti):>4}/1102")
  print(f"  36k Īḍu en (Rangaswami C1):verses={len(v_en):>4}/110, decade_intros={len(i_en):>3}/10")
  print(f"  Kumbhakōṇam Āṇḍavan:       verses={len(v_kumbha):>4}/1102")
  print(f"  Uttamūr Vīrarāghavācārya:  verses={len(v_uv):>4}/1102")
  print(f"  Vādikesari Saṅgati:        decades={len(vk_sangati):>3}/100")

  if dry_run:
    return

  updated_verses = 0
  updated_decades = 0
  tag_errors = 0

  for c in range(1, 11):
    for d in range(1, 11):
      dec_dir = os.path.join(SARVA_ROOT, f"{c:02d}", f"{d:02d}")
      if not os.path.isdir(dec_dir):
        continue

      # 1. Update decade _index.md
      idx_path = os.path.join(dec_dir, "_index.md")
      if os.path.exists(idx_path):
        dec_blocks: List[Tuple[str, str]] = []
        if (c, d) in vk_sangati:
          dec_blocks.append((TITLE_SANGATI, _build_details(TITLE_SANGATI, vk_sangati[(c, d)])))
        if (c, d) in i6:
          dec_blocks.append((TITLE_6K_IN, _build_details(TITLE_6K_IN, i6[(c, d)])))
        if (c, d) in i12:
          dec_blocks.append((TITLE_12K_IN, _build_details(TITLE_12K_IN, i12[(c, d)])))
        idu_in = _build_idu_wrapper(
          TITLE_IDU_IN,
          i36.get((c, d)),
          i_sahi.get((c, d)),
          i_en.get((c, d)),
          is_intro=True,
        )
        if idu_in:
          dec_blocks.append((TITLE_IDU_IN, idu_in))
        if dec_blocks:
          orig = open(idx_path, encoding="utf-8").read()
          new_md = _update_decade_index(orig, dec_blocks)
          if new_md.count("<details") != new_md.count("</details>"):
            tag_errors += 1
            print("TAG MISMATCH in", idx_path)
          elif new_md != orig:
            open(idx_path, "w", encoding="utf-8").write(new_md)
            updated_decades += 1

      # 2. Update each pāśuram file
      pfiles = sorted(f for f in os.listdir(dec_dir) if re.match(r"^\d{2}_.*\.md$", f))
      for fn in pfiles:
        v = int(fn[:2])
        fpath = os.path.join(dec_dir, fn)
        key = (c, d, v)
        idu_blk = _build_idu_wrapper(
          TITLE_IDU,
          v36.get(key),
          v_sahi.get(key),
          v_en.get(key),
          is_intro=False,
        )
        orig = open(fpath, encoding="utf-8").read()
        new_md = _update_pasuram_file(
          orig,
          sahasragiti_text=v_sahasragiti.get(key),
          v6_text=v6.get(key),
          v9_text=v9.get(key),
          v12_text=v12.get(key),
          idu_blk=idu_blk,
          kumbha_text=v_kumbha.get(key),
          uv_vyakhya_text=v_uv.get(key),
        )
        if new_md.count("<details") != new_md.count("</details>"):
          tag_errors += 1
          print("TAG MISMATCH in", fpath)
        elif new_md != orig:
          open(fpath, "w", encoding="utf-8").write(new_md)
          updated_verses += 1

  print(f"=== INTERLEAVING COMPLETE: updated_decades={updated_decades}, updated_verses={updated_verses}, tag_errors={tag_errors} ===")


def interleave_venkata_shesha(*, dry_run: bool = False):
  """Interleave Veṅkaṭa-śeṣa's Sanskrit metrical translations (``venkaTa-sheShaH/{01..10}/``)
  into Tiruvāymoḻi ``sarva-prastutiH/`` inside ``अनुवादाः`` as ``वेङ्कट-शेषः (सं)`` (and
  decade-intro verses into ``_index.md`` when missing), matching each Tamil pāśuram block
  against host ``मूलम्`` via Tamil->Devanāgarī 3-gram similarity so partial decades align 100%.
  """
  from aksharamukha import transliterate as aksh_tr

  vs_root = os.path.join(BV_ROOT, "venkaTa-sheShaH")
  if not os.path.isdir(vs_root):
    print("venkaTa-sheShaH dir not found")
    return

  def _is_tamil_line(l: str) -> bool:
    st = l.strip()
    if not st or st.startswith("[[") or st.startswith("॥"):
      return False
    if any(k in st for k in ("திருவாய்மொழி", "பாவகை", "காட்டப்படும்", "காட்டப்படு", "பத்து--", "பத்து -", "பத்து-", "प्रतिबिम्ब-लहरी")):
      return False
    ta = sum(1 for ch in st if 0x0B80 <= ord(ch) <= 0x0BFF)
    de = sum(1 for ch in st if 0x0900 <= ord(ch) <= 0x097F)
    return ta >= 2 and ta > de * 2

  def _norm_ta_deva(s: str) -> str:
    if any(0x0B80 <= ord(ch) <= 0x0BFF for ch in s):
      s = aksh_tr.process("Tamil", "Devanagari", s).replace("\u200c", "").replace("\u200d", "")
    # Fold voiced/voiceless & Tamil orthography variants for robust 3-gram matching
    s = re.sub(r"[^\u0905-\u0939\u093e-\u094d]", "", s)
    return s

  def _sim(a: str, b: str) -> float:
    if len(a) < 4 or len(b) < 4:
      return 0.0
    sa = {a[i:i + 3] for i in range(len(a) - 2)}
    sb = {b[i:i + 3] for i in range(len(b) - 2)}
    return len(sa & sb) / max(1, min(len(sa), len(sb)))

  total_matched = 0
  total_blocks = 0
  updated_files = 0
  updated_intros = 0
  low_sim_list = []

  for c in range(1, 11):
    cdir = os.path.join(vs_root, f"{c:02d}")
    if not os.path.isdir(cdir):
      continue
    fs = sorted(f for f in os.listdir(cdir) if f.endswith(".md") and f != "_index.md")
    for d, fn in enumerate(fs, 1):
      raw = open(os.path.join(cdir, fn), encoding="utf-8").read()
      _, body = _strip_frontmatter(raw)
      lines = body.splitlines()
      # Trim trailing next-decade banner
      cut = len(lines)
      for i in range(20, len(lines)):
        if any(k in lines[i] for k in ("திருவாய்மொழி", "பாவகை", "प्रतिबिम्ब-लहरी", "காட்டப்படும்")):
          cut = i
          while cut > 20 and (lines[cut - 1].strip() == "" or (len(lines[cut - 1].strip()) < 25 and any(0x0B80 <= ord(ch) <= 0x0BFF for ch in lines[cut - 1]))):
            cut -= 1
          break
      lines = lines[:cut]

      # Extract Tamil runs (bridging blank / [[P...]] lines)
      runs: List[Tuple[int, int]] = []
      i = 0
      while i < len(lines):
        if _is_tamil_line(lines[i]):
          s = i
          i += 1
          while i < len(lines):
            if _is_tamil_line(lines[i]):
              i += 1
            elif (lines[i].strip() == "" or re.fullmatch(r"\[\[P?\d+\]\]", lines[i].strip())) and i + 1 < len(lines) and _is_tamil_line(lines[i + 1]):
              i += 1
            else:
              break
          runs.append((s, i))
        else:
          i += 1

      dec_dir = os.path.join(SARVA_ROOT, f"{c:02d}", f"{d:02d}")
      if not os.path.isdir(dec_dir) or not runs:
        continue

      # Decade intro (before first Tamil run) -> insert into _index.md if no वेङ्कट-शेषः exists yet
      intro_txt = "\n".join(lines[:runs[0][0]]).strip()
      if any(0x0900 <= ord(ch) <= 0x097F for ch in intro_txt) and not dry_run:
        idx_p = os.path.join(dec_dir, "_index.md")
        if os.path.exists(idx_p):
          orig_i = open(idx_p, encoding="utf-8").read()
          if "<summary>वेङ्कट-शेषः" not in orig_i:
            fm_i, bd_i = _strip_frontmatter(orig_i)
            top_i = _parse_top_details(bd_i)
            st_i = next((b for b in top_i if b.title.strip() == "सर्वाष् टीकाः"), None)
            if st_i:
              inner_i = _parse_top_details(st_i.body)
              kept_i = [st_i.body[ib.start:ib.end].strip() for ib in inner_i]
              kept_i.insert(0, _build_details("वेङ्कट-शेषः", intro_txt))
              new_st_i = _build_details("सर्वाष् टीकाः", "\n\n".join(kept_i))
              new_i = (fm_i + "\n\n" if fm_i else "") + (bd_i[:st_i.start] + new_st_i + bd_i[st_i.end:]).lstrip("\n")
              assert new_i.count("<details") == new_i.count("</details>")
              open(idx_p, "w", encoding="utf-8").write(new_i)
              updated_intros += 1

      # Load host pāśurams for this decade
      pfiles = sorted(f for f in os.listdir(dec_dir) if re.match(r"^\d{2}_.*\.md$", f))
      host_mulas: List[Tuple[int, str, str]] = []  # (vnum, fpath, norm_mula)
      for pf in pfiles:
        fp_h = os.path.join(dec_dir, pf)
        ht = open(fp_h, encoding="utf-8").read()
        m_mu = re.search(r"<details><summary>मूलम्[^<]*</summary>(.*?)</details>", ht, re.S)
        host_mulas.append((int(pf[:2]), fp_h, _norm_ta_deva(m_mu.group(1) if m_mu else ht[:400])))

      # Build (tamil_norm, deva_text) for each run
      src_items: List[Tuple[str, str]] = []
      for ri, (s, e) in enumerate(runs):
        next_s = runs[ri + 1][0] if ri + 1 < len(runs) else len(lines)
        deva_seg = "\n".join(lines[e:next_s]).strip()
        # Strip inline [[P...]] markers cleanly
        deva_seg = re.sub(r"(?m)^\[\[P?\d+\]\]\s*$", "", deva_seg).strip()
        if any(0x0900 <= ord(ch) <= 0x097F for ch in deva_seg):
          src_items.append((_norm_ta_deva("\n".join(lines[s:e])), deva_seg))

      total_blocks += len(src_items)
      if not src_items:
        continue

      # If exact 1:1 count match with host_mulas, still verify/align monotonically
      if len(src_items) == len(host_mulas):
        mapping = [(idx, _sim(src_items[idx][0], host_mulas[idx][2])) for idx in range(len(src_items))]
      else:
        # Monotonic greedy/DP best match against host_mulas
        mapping = []
        lo = 0
        for si, (sn, _) in enumerate(src_items):
          best_j = lo
          best_sc = -1.0
          for j in range(lo, len(host_mulas)):
            sc = _sim(sn, host_mulas[j][2])
            if sc > best_sc:
              best_sc = sc
              best_j = j
          mapping.append((best_j, best_sc))
          lo = min(len(host_mulas) - 1, best_j + 1)

      for si, (hj, sc) in enumerate(mapping):
        total_matched += 1
        if sc < 0.25:
          low_sim_list.append((f"{c:02d}/{d:02d} v{host_mulas[hj][0]:02d}", round(sc, 2)))
        if dry_run:
          continue
        _, fp_h, _ = host_mulas[hj]
        orig = open(fp_h, encoding="utf-8").read()
        # Keep 01/01/01 hand-edited वेङ्कट-शेषः - ०१ intact if already present
        if "<summary>वेङ्कट-शेषः - " in orig:
          continue
        fm_h, bd_h = _strip_frontmatter(orig)
        top_h = _parse_top_details(bd_h)
        st_h = next((b for b in top_h if b.title.strip() == "सर्वाष् टीकाः"), None)
        if not st_h:
          continue
        inner_h = _parse_top_details(st_h.body)
        new_inner: List[str] = []
        inserted = False
        vs_blk = _build_details(TITLE_VENKATA_SHESHA, src_items[si][1])
        for ib in inner_h:
          t_ib = ib.title.strip()
          if t_ib == TITLE_ANUVADA:
            a_subs = [
              ib.body[sb.start:sb.end].strip()
              for sb in _parse_top_details(ib.body)
              if sb.title.strip() != TITLE_VENKATA_SHESHA
            ]
            # Place वेङ्कट-शेषः (सं) right after श्रीरङ्गदेशिक-स्वामी - सहस्रगीतिः (सं) (or first)
            ins_pos = 1 if a_subs and "सहस्रगीतिः" in a_subs[0] else 0
            a_subs.insert(ins_pos, vs_blk)
            new_inner.append(_build_details(TITLE_ANUVADA, "\n\n".join(a_subs)))
            inserted = True
          else:
            new_inner.append(st_h.body[ib.start:ib.end].strip())
        if not inserted:
          new_inner.insert(0, _build_details(TITLE_ANUVADA, vs_blk))
        new_st = _build_details("सर्वाष् टीकाः", "\n\n".join(new_inner))
        new_h = (fm_h + "\n\n" if fm_h else "") + (bd_h[:st_h.start] + new_st + bd_h[st_h.end:]).lstrip("\n")
        assert new_h.count("<details") == new_h.count("</details>"), fp_h
        if new_h != orig:
          open(fp_h, "w", encoding="utf-8").write(new_h)
          updated_files += 1

  print(f"=== VENKATA-SHESHA INTERLEAVE: matched={total_matched}/{total_blocks}, updated_verses={updated_files}, updated_intros={updated_intros}, low_sim={len(low_sim_list)} {low_sim_list[:6]} ===")


def interleave_kalki_narasimha(*, dry_run: bool = False):
  """Sync proofread decades from ``bhagavad-viShayam/kalki-narasimhAchArya/`` into
  Tiruvāymoḻi ``sarva-prastutiH/`` (upgrading ``(यान्त्रिक-पाठः)`` blocks to clean
  ``कल्कि-नरसिंहः - सहस्रगाथा-रत्नावली (सं)`` + ``कल्कि-नरसिंहः (क)``) and fill any
  missing pāśurams across all 100 decades."""
  kn_root = os.path.join(BV_ROOT, "kalki-narasimhAchArya")
  if not os.path.isdir(kn_root):
    print("kalki-narasimhAchArya dir not found")
    return

  dev_map = str.maketrans("०१२३४५६७८९", "0123456789")
  verse_re = re.compile(
    r"(?m)^(?:\[\[P?\d+\]\]\s*)?(?:#+\s*)?(?:\*{1,2})?(?:\[\[[^|\]]+\|)?[\(\[\{]?\s*([०-९0-9]{1,2})\s*[\)\]\}\.](?:\]\])?(?:\*{1,2})?(?:\s|$)"
  )
  sagara_re = re.compile(
    r"(?m)^[^\n]*(?:\[\[[^|\]]+\|)?\s*(?:\*{0,2})\(?[\s\*]*(?:स[\s\-\.]*गा[\s\-\.]*र|सहस्र[\s\-]*गाथा|सगार)[^\n]*$"
  )
  tat_re = re.compile(
    r"(?m)^(?:\[\[P?\d+\]\]\s*)?(?:\*{0,2})(?:\[\[[^|\]]+\|)?\s*ता[॥।!\.](?:\]\])?(?:\*{0,2})\s*"
  )
  pra_re = re.compile(
    r"(?m)^(?:\[\[P?\d+\]\]\s*)?(?:-\s*)?(?:\*{0,2})(?:\[\[[^|\]]+\|)?\s*(?:प्रति|प्र[॥।!\.]|प्र\s|॥\|प्र)(?:\]\])?(?:\*{0,2})"
  )
  tail_cut_re = re.compile(
    r"(?m)^[^\n]*(?:द्र[\s\-]*उ[\s\-]*(?:स|ता)|ई प्रथमशतकदल्लि|ई द्वितीयशतकदल्लि|ई तृतीयशतकदल्लि)"
  )

  def _parse_file(fp: str, exp: int) -> Tuple[bool, Dict[int, Tuple[str, str]]]:
    raw = open(fp, encoding="utf-8").read()
    fm, body = _strip_frontmatter(raw)
    is_proofed = "proofreader" in fm
    ms = list(verse_re.finditer(body))
    picked: Dict[int, int] = {}
    last_pos = -1
    for vn in range(1, exp + 1):
      cands = [m for m in ms if int(m.group(1).translate(dev_map)) == vn and m.start() > last_pos]
      if cands:
        m = cands[0]
        if vn == 1 and len(cands) > 1:
          for cm in cands:
            seg = body[cm.start():cm.start() + 700]
            if pra_re.search(seg) or sagara_re.search(seg):
              m = cm
              break
        picked[vn] = m.start()
        last_pos = m.start()
    out: Dict[int, Tuple[str, str]] = {}
    keys = sorted(picked.keys())
    for i, vn in enumerate(keys):
      s = picked[vn]
      e = picked[keys[i + 1]] if i + 1 < len(keys) else len(body)
      chunk = body[s:e].strip()
      if vn == exp:
        mc = tail_cut_re.search(chunk)
        if mc:
          chunk = chunk[:mc.start()].strip()
      m_sg = sagara_re.search(chunk)
      m_pr = pra_re.search(chunk)
      if m_sg:
        pre = chunk[:m_sg.start()].strip()
        post = chunk[m_sg.end():].strip()
        m_ta = tat_re.search(post)
        if m_ta:
          sa = post[:m_ta.start()].strip()
          ta = post[m_ta.start():].strip()
        else:
          sa = post
          ta = ""
        kn_pre = pre[m_pr.start():].strip() if m_pr and m_pr.start() < m_sg.start() else pre
        kn_txt = (kn_pre + ("\n\n" + ta if ta else "")).strip()
        out[vn] = (sa, kn_txt)
      else:
        # Fallback when (स-गा-र) banner was omitted between प्र॥ and ता॥
        m_ta = tat_re.search(chunk)
        pre_ta = chunk[:m_ta.start()].strip() if m_ta else chunk
        ta = chunk[m_ta.start():].strip() if m_ta else ""
        kn_body = pre_ta[m_pr.start():].strip() if m_pr and m_pr.start() < len(pre_ta) else pre_ta
        paras = [p.strip() for p in re.split(r"\n\s*\n", kn_body) if p.strip()]
        if len(paras) >= 2 and not re.search(r"[ॆॊ]", paras[-1]):
          sa = paras[-1]
          kn_pre = "\n\n".join(paras[:-1]).strip()
          kn_txt = (kn_pre + ("\n\n" + ta if ta else "")).strip()
          out[vn] = (sa, kn_txt)
        else:
          kn_txt = (kn_body + ("\n\n" + ta if ta else "")).strip()
          out[vn] = ("", kn_txt)
    return is_proofed, out

  upgraded = 0
  filled = 0
  for c in range(1, 11):
    for d in range(1, 11):
      fp_src = os.path.join(kn_root, f"{c:02d}", f"{d:02d}.md")
      dec_dir = os.path.join(SARVA_ROOT, f"{c:02d}", f"{d:02d}")
      if not os.path.exists(fp_src) or not os.path.isdir(dec_dir):
        continue
      exp = 13 if (c == 2 and d == 7) else 11
      is_proofed, parsed = _parse_file(fp_src, exp)
      pfiles = sorted(f for f in os.listdir(dec_dir) if re.match(r"^\d{2}_.*\.md$", f))
      for pf in pfiles:
        vn = int(pf[:2])
        if vn not in parsed:
          continue
        sa_txt, kn_txt = parsed[vn]
        fp_h = os.path.join(dec_dir, pf)
        orig = open(fp_h, encoding="utf-8").read()
        has_kalki = "<summary>कल्कि-नरसिंहः" in orig
        # Only touch files if source decade is proofread OR target is missing kalki altogether
        if not is_proofed and has_kalki:
          continue
        sa_title = TITLE_KALKI_SA if is_proofed else TITLE_KALKI_SA_RAW
        kn_title = TITLE_KALKI_KN if is_proofed else TITLE_KALKI_KN_RAW
        fm_h, bd_h = _strip_frontmatter(orig)
        top_h = _parse_top_details(bd_h)
        st_h = next((b for b in top_h if b.title.strip() == "सर्वाष् टीकाः"), None)
        if not st_h:
          continue
        inner_h = _parse_top_details(st_h.body)
        new_inner: List[str] = []
        kn_placed = False
        for ib in inner_h:
          t_ib = ib.title.strip()
          if t_ib == TITLE_ANUVADA:
            a_subs = []
            sa_placed = False
            for sb in _parse_top_details(ib.body):
              tsb = sb.title.strip()
              if tsb in (TITLE_KALKI_SA, TITLE_KALKI_SA_RAW):
                if sa_txt:
                  a_subs.append(_build_details(sa_title, sa_txt))
                  sa_placed = True
                elif not is_proofed:
                  a_subs.append(ib.body[sb.start:sb.end].strip())
                  sa_placed = True
              else:
                a_subs.append(ib.body[sb.start:sb.end].strip())
            if sa_txt and not sa_placed:
              # Insert right before Satyamurthi Ayyangar (or at end of अनुवादाः)
              ins_at = next((idx for idx, b in enumerate(a_subs) if "Satyamurthi Ayyangar" in b), len(a_subs))
              a_subs.insert(ins_at, _build_details(sa_title, sa_txt))
            new_inner.append(_build_details(TITLE_ANUVADA, "\n\n".join(a_subs)))
          elif t_ib in (TITLE_KALKI_KN, TITLE_KALKI_KN_RAW):
            if kn_txt:
              new_inner.append(_build_details(kn_title, kn_txt))
              kn_placed = True
          else:
            new_inner.append(st_h.body[ib.start:ib.end].strip())
        if kn_txt and not kn_placed:
          ins_k = next((idx for idx, b in enumerate(new_inner) if "Satyamurthi Ayyangar - Notes" in b), len(new_inner))
          new_inner.insert(ins_k, _build_details(kn_title, kn_txt))
        new_st = _build_details("सर्वाष् टीकाः", "\n\n".join(new_inner))
        new_h = (fm_h + "\n\n" if fm_h else "") + (bd_h[:st_h.start] + new_st + bd_h[st_h.end:]).lstrip("\n")
        assert new_h.count("<details") == new_h.count("</details>"), fp_h
        if new_h != orig:
          if not dry_run:
            open(fp_h, "w", encoding="utf-8").write(new_h)
          if has_kalki:
            upgraded += 1
          else:
            filled += 1

  print(f"=== KALKI-NARASIMHA INTERLEAVE: upgraded_proofread={upgraded}, filled_missing={filled} ===")


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--dry-run", action="store_true")
  ap.add_argument("--venkata-shesha-only", action="store_true")
  ap.add_argument("--kalki-only", action="store_true")
  args = ap.parse_args()
  if args.venkata_shesha_only:
    interleave_venkata_shesha(dry_run=args.dry_run)
  elif args.kalki_only:
    interleave_kalki_narasimha(dry_run=args.dry_run)
  else:
    run(dry_run=args.dry_run)
    interleave_venkata_shesha(dry_run=args.dry_run)
    interleave_kalki_narasimha(dry_run=args.dry_run)


if __name__ == "__main__":
  main()
