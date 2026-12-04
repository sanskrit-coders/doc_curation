"""Interleave Tiruvāymoḻi commentaries from ``bhagavad-viShayam/`` and ``IDu_en_rangasvAmI/``
into ``23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/sarva-prastutiH/`` (1,102 pāśuram files + 100 decade
``_index.md`` files).

Sequence inside the dedicated Īḍu wrapper (``ईडु (३६०००-पडि)``):
1. ``ईडु (मणिप्रवाळम्)``
2. ``ईडु (संस्कृत-हिन्दी-अनुवादः)``
3. ``ईडु (Rangaswami en)``

Run ``--dry-run`` first to inspect exact per-commentary coverage counts before writing.
"""

from __future__ import annotations

import argparse
import glob
import os
import re
from collections import defaultdict
from typing import Dict, List, Optional, Tuple

from doc_curation.md.content_processor.details.common import parse_details


def _parse_top_details(content: str):
  return parse_details(content, require_summary=True)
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

# Managed summary titles (replaced idempotently on re-runs)
MANAGED_TITLES = {
  "आऱायिरप्पडि (तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ्)",
  "ऒम्बदिनायिरप्पडि (नञ्जीयर्)",
  "पऩ्ऩीरायिरप्पडि (वादिकेसरि-जीयर्)",
  "ईडु (३६०००-पडि)",
  "कुम्भकोणाण्डवऩ्",
  "उत्तमूर् वीरराघवाचार्यः",
  "द्रमिडोपनिषत्-सङ्गतिः (वादिकेसरिः)",
  "आऱायिरप्पडि - प्रवेशम्",
  "पऩ्ऩीरायिरप्पडि - प्रवेशम्",
  "ईडु (३६०००-पडि) - प्रवेशम्",
}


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
      while i < len(lines) and (lines[i].startswith("    ") or lines[i].startswith("\t") or (lines[i].strip() == "" and i + 1 < len(lines) and (lines[i + 1].startswith("    ") or lines[i + 1].startswith("\t")))):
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
      # Each pāśuram starts at a 4-digit Devanagari number (2082..3183) and its verse ends at C।D।V
      starts = [i for i, l in enumerate(lines) if re.match(r"^[२३][०-९]{3}\b", l.strip())]
      if not starts:
        continue
      intro_lines = [l for l in lines[:starts[0]] if l.strip() and not l.strip().startswith("तिरुवाय्मॊऴि -")]
      if intro_lines:
        intros[(c, d)] = "\n\n".join(l.strip() for l in intro_lines)
      for idx, s_idx in enumerate(starts):
        e_idx = starts[idx + 1] if idx + 1 < len(starts) else len(lines)
        chunk = lines[s_idx:e_idx]
        # Skip the quoted Tamil pāśuram lines (up through the C।D।V line) to extract pure 6k commentary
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

  # Map Tamil ordinal words to exact 1-based pāśuram number (1..13)
  _ORD_MAP = [
    (re.compile(r"मुदल्|मुदऱ्"), 1),
    (re.compile(r"इरण्डाम्"), 2),
    (re.compile(r"मूऩ्ऱाम्|मूऩ्ऱु"), 3),
    (re.compile(r"नालाम्|नाऩ्गाम्"), 4),
    (re.compile(r"ऐन्दाम्|अञ्जाम्"), 5),
    (re.compile(r"आऱाम्"), 6),
    (re.compile(r"एऴाम्"), 7),
    (re.compile(r"ऎट्टाम्"), 8),
    (re.compile(r"ऒऩ्बदाम्"), 9),
    (re.compile(r"पदिऩॊऩ्ऱाम्|पदिऩ्मुदल्|पदिऩ्मुदऱ्"), 11),
    (re.compile(r"पऩ्ऩिरण्डाम्"), 12),
    (re.compile(r"पदिमूऩ्ऱाम्"), 13),
    (re.compile(r"पत्ताम्"), 10),
  ]

  def _parse_paattu_heading(line: str) -> Optional[int]:
    m = re.match(r"^\s*\*\*\s*([^*]{2,32}?)\s*(?:पाट्टु|पाशुरम्|तिरुमॊऴि)\s*[:.]?\s*\*\*\s*$", line)
    if not m:
      return None
    w = m.group(1)
    for pat, num in _ORD_MAP:
      if pat.search(w):
        return num
    return None

  p12_re = re.compile(r"^\s*\*\*\s*(?:प\b|प(?:\s*\*\*)?(?:\s|[–—:.-]|$)|पऩ्ऩीरायिरप्पडि)|^\s*प\s*[–—-]")
  p36_re = re.compile(r"^\s*(?:\*\*)?\s*ईडु")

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
        # Handle missing मुदल् पाट्टु heading (e.g. 03/02 starts directly at इरण्डाम् पाट्टु)
        first_idx, first_vn = marks[0]
        pre_lines = lines[:first_idx]
        # If first_vn == 2, pre_lines may contain intro + pasuram 1 (separated by bold verse line `**\*...`)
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
          # Check if a missing intermediate pāśuram (vn+1) is embedded inside seg via `**\*` verse start
          next_vn = marks[mi + 1][1] if mi + 1 < len(marks) else vn + 1
          if next_vn == vn + 2:
            # Find second `**\*` or second `**ईडु` inside seg
            eedu_hits = [k for k, l in enumerate(seg) if p36_re.match(l)]
            if len(eedu_hits) >= 2:
              # Find bold verse start between eedu_hits[0] and eedu_hits[1]
              split_k = next((k for k in range(eedu_hits[0] + 1, eedu_hits[1]) if re.match(r"^\s*\*\*(?:\\\*|प\b)", seg[k])), eedu_hits[1])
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


def parse_idu_sa_hi() -> Tuple[Dict[Tuple[int, int, int], str], Dict[Tuple[int, int], str]]:
  """Parse Īḍu Sanskrit+Hindi translation from ``sa_hi/{01..10}/{01..10}.md``."""
  verses: Dict[Tuple[int, int, int], str] = {}
  intros: Dict[Tuple[int, int], str] = {}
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
      # Split on `## ०१` .. `## १३`
      matches = list(re.finditer(r"(?m)^##\s+([०-९0-9]+)\b.*$", body))
      if not matches:
        continue
      pre = body[:matches[0].start()].strip()
      if pre:
        intros[(c, d)] = pre
      for i, m in enumerate(matches):
        vnum = _deva_int(m.group(1))
        end = matches[i + 1].start() if i + 1 < len(matches) else len(body)
        chunk = body[m.end():end].strip()
        if chunk:
          # Nested details inside सर्वाष् टीकाः / ईडु should not be open by default
          chunk = chunk.replace("<details open><summary>", "<details><summary>")
          # Guard against unclosed <details> before a sibling <details> in source sa_hi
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
          verses[(c, d, vnum)] = chunk
  return verses, intros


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
    # Trim appendices in v2_05 after Tenth Decade ends (## APPENDIX 1:)
    app_m = re.search(r"(?m)^##\s+APPENDIX\s+1:", body_no_defs)
    if app_m:
      body_no_defs = body_no_defs[:app_m.start()]
    # Remove trailing **References** heading if empty after stripping footnote defs
    body_no_defs = re.sub(r"(?m)^\*\*References\*\*\s*$", "", body_no_defs)

    # Locate verse headings `### 1.D:V.` (V = 1..11)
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
      # End before next verse heading OR closing decade summary (#### 1.D.3. / 1.D.4.)
      end = ms[i + 1].start() if i + 1 < len(ms) else len(body_no_defs)
      if i == len(ms) - 1:
        # Keep decade closing notes (1.D.3..1.D.7) cleanly or attach to verse 11
        pass
      chunk = body_no_defs[m.start():end].strip()
      # Demote markdown headings inside <details> to bold so headings never pollute page TOC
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
  """Parse Vādikesari Dramiḍopaniṣat-saṅgatiḥ (1 verse per decade for ``_index.md``)."""
  out: Dict[Tuple[int, int], str] = {}
  root = os.path.join(BV_ROOT, "vAdi-kesari-dramiDopaniShat-sangatiH")
  for c in range(1, 11):
    fp = os.path.join(root, f"{c:02d}.md")
    if not os.path.exists(fp):
      continue
    _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
    blocks = _parse_top_details(body)
    for blk in blocks:
      if "विश्वास-प्रस्तुतिः" in blk.title:
        m = re.search(r"॥\s*([०-९]+)[–-]([०-९]+)", blk.body)
        if m:
          cc, dd = _deva_int(m.group(1)), _deva_int(m.group(2))
          out[(cc, dd)] = blk.body.strip()
  return out


def parse_9k_padi() -> Dict[Tuple[int, int, int], str]:
  """Parse 9,000 Paḍi (``9k_nan-jIyar_nam-piLLai/{01..04}.md``)."""
  verses: Dict[Tuple[int, int, int], str] = {}
  root = os.path.join(BV_ROOT, "9k_nan-jIyar_nam-piLLai")
  # Decade headings in 9k use bold ordinal + तिरुवाय्मॊऴि or अवतारिका before ### ०२
  for c in range(1, 5):
    fp = os.path.join(root, f"{c:02d}.md")
    if not os.path.exists(fp):
      continue
    _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
    lines = body.splitlines()
    # Collect all verse markers sequentially and increment decade whenever verse number resets (vn <= prev_vn)
    raw_marks: List[Tuple[int, int]] = []
    for k, l in enumerate(lines):
      st = l.strip()
      m_h = re.match(r"^###\s+([०-९]+)\b", st)
      if m_h:
        raw_marks.append((k, _deva_int(m_h.group(1))))
      elif re.match(r"^\*\*इरण्डाम्\s*पाट्टु", st):
        raw_marks.append((k, 2))
      elif re.match(r"^\*\*मूऩ्ऱाम्\s*पाट्टु", st):
        raw_marks.append((k, 3))

    # Group raw_marks into decades (when vn <= prev_vn)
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
      # Find start of verse 1 between prev_end and first_k
      v1_k = prev_end + 1
      for k in range(first_k - 1, prev_end, -1):
        if re.match(r"^(?:###\s+०१\b|\*\*मुदल्\s*पाट्टु|\*\*अव--)", lines[k].strip()):
          v1_k = k
          if "मुदल्" in lines[k]:
            break
      next_v1_k = len(lines)
      if d_i + 1 < 10:
        nf = dec_groups[d_i + 1][0][0]
        last_k = grp[-1][0]
        next_v1_k = nf
        for k in range(nf - 1, last_k, -1):
          if re.match(r"^(?:###\s+०१\b|\*\*मुदल्\s*पाट्टु|\*\*अव--)", lines[k].strip()):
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
  """Build the Īḍu wrapper in the exact sequence: Maṇipravāḷa, sa+hi, en."""
  sub_blocks: List[str] = []
  sfx = " - प्रवेशम्" if is_intro else ""
  if mp_text:
    sub_blocks.append(_build_details(f"ईडु (मणिप्रवाळम्){sfx}", mp_text))
  if sahi_text:
    sub_blocks.append(_build_details(f"ईडु (संस्कृत-हिन्दी-अनुवादः){sfx}", sahi_text))
  if en_text:
    sub_blocks.append(_build_details(f"ईडु (Rangaswami en){sfx}", en_text))
  if not sub_blocks:
    return None
  return _build_details(title, "\n\n".join(sub_blocks))


def _update_sarvash_tikah(md_text: str, new_blocks: List[Tuple[str, str]]) -> str:
  """Idempotently insert/update ``new_blocks`` (``(title, rendered_details)``) inside ``सर्वाष् टीकाः``."""
  if not new_blocks:
    return md_text
  fm, body = _strip_frontmatter(md_text)
  top_blocks = _parse_top_details(body)
  sarva_blk = next((b for b in top_blocks if b.title.strip() == "सर्वाष् टीकाः"), None)

  new_map = dict(new_blocks)
  if sarva_blk is None:
    # Wrap new blocks inside a new सर्वाष् टीकाः at the end
    inner = "\n\n".join(blk_md for _, blk_md in new_blocks)
    wrapper = _build_details("सर्वाष् टीकाः", inner)
    pre = body.strip()
    out = (fm + "\n\n" if fm else "") + (pre + "\n\n" if pre else "") + wrapper + "\n"
    return out

  # Parse inner top-level details of सर्वाष् टीकाः, preserving all unmanaged blocks verbatim
  inner_blocks = _parse_top_details(sarva_blk.body)
  kept_chunks: List[str] = []
  last_pos = 0
  # Keep any non-managed blocks in order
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


def run(*, dry_run: bool = False):
  v6, i6 = parse_6k_padi()
  v9 = parse_9k_padi()
  v12, i12, v36, i36 = parse_12k_and_36k_manipravala()
  v_sahi, i_sahi = parse_idu_sa_hi()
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
          dec_blocks.append(("द्रमिडोपनिषत्-सङ्गतिः (वादिकेसरिः)", _build_details("द्रमिडोपनिषत्-सङ्गतिः (वादिकेसरिः)", vk_sangati[(c, d)])))
        if (c, d) in i6:
          dec_blocks.append(("आऱायिरप्पडि - प्रवेशम्", _build_details("आऱायिरप्पडि - प्रवेशम्", i6[(c, d)])))
        if (c, d) in i12:
          dec_blocks.append(("पऩ्ऩीरायिरप्पडि - प्रवेशम्", _build_details("पऩ्ऩीरायिरप्पडि - प्रवेशम्", i12[(c, d)])))
        idu_in = _build_idu_wrapper(
          "ईडु (३६०००-पडि) - प्रवेशम्",
          i36.get((c, d)),
          i_sahi.get((c, d)),
          i_en.get((c, d)),
          is_intro=True,
        )
        if idu_in:
          dec_blocks.append(("ईडु (३६०००-पडि) - प्रवेशम्", idu_in))
        if dec_blocks:
          orig = open(idx_path, encoding="utf-8").read()
          new_md = _update_sarvash_tikah(orig, dec_blocks)
          if new_md.count("<details") != new_md.count("</details>"):
            tag_errors += 1
            print("TAG MISMATCH in", idx_path)
          elif new_md != orig:
            open(idx_path, "w", encoding="utf-8").write(new_md)
            updated_decades += 1

      # 2. Update each pāśuram file 01_*.md .. 11_*.md (13 for 02/07)
      pfiles = sorted(f for f in os.listdir(dec_dir) if re.match(r"^\d{2}_.*\.md$", f))
      for fn in pfiles:
        v = int(fn[:2])
        fpath = os.path.join(dec_dir, fn)
        key = (c, d, v)
        blocks: List[Tuple[str, str]] = []
        if key in v6:
          blocks.append(("आऱायिरप्पडि (तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ्)", _build_details("आऱायिरप्पडि (तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ्)", v6[key])))
        if key in v9:
          blocks.append(("ऒम्बदिनायिरप्पडि (नञ्जीयर्)", _build_details("ऒम्बदिनायिरप्पडि (नञ्जीयर्)", v9[key])))
        if key in v12:
          blocks.append(("पऩ्ऩीरायिरप्पडि (वादिकेसरि-जीयर्)", _build_details("पऩ्ऩीरायिरप्पडि (वादिकेसरि-जीयर्)", v12[key])))
        idu_blk = _build_idu_wrapper(
          "ईडु (३६०००-पडि)",
          v36.get(key),
          v_sahi.get(key),
          v_en.get(key),
          is_intro=False,
        )
        if idu_blk:
          blocks.append(("ईडु (३६०००-पडि)", idu_blk))
        if key in v_kumbha:
          blocks.append(("कुम्भकोणाण्डवऩ्", _build_details("कुम्भकोणाण्डवऩ्", v_kumbha[key])))
        if key in v_uv:
          blocks.append(("उत्तमूर् वीरराघवाचार्यः", _build_details("उत्तमूर् वीरराघवाचार्यः", v_uv[key])))

        if not blocks:
          continue
        orig = open(fpath, encoding="utf-8").read()
        new_md = _update_sarvash_tikah(orig, blocks)
        if new_md.count("<details") != new_md.count("</details>"):
          tag_errors += 1
          print("TAG MISMATCH in", fpath)
        elif new_md != orig:
          open(fpath, "w", encoding="utf-8").write(new_md)
          updated_verses += 1

  print(f"=== INTERLEAVING COMPLETE: updated_decades={updated_decades}, updated_verses={updated_verses}, tag_errors={tag_errors} ===")


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--dry-run", action="store_true")
  args = ap.parse_args()
  run(dry_run=args.dry_run)


if __name__ == "__main__":
  main()
