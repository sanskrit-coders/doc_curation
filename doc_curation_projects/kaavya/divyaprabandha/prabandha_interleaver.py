"""Interleave Aṇṇaṅgarācārya (``padavurai`` + ``viLakkavurai``), Uttamūr Vīrarāghavācārya,
and Śrīraṅgadeśika Svāmī Sanskrit prose anuvāda across 4000 Divya Prabandham
``sarva-prastutiH/`` (prabandhams ``01``–``22``, ``24``).
"""

from __future__ import annotations

import argparse
import glob
import os
import re
from typing import Dict, List, Optional, Tuple

from doc_curation.md.content_processor.details.common import parse_details

DP_ROOT = "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kAvyam/drAviDam/4k-divya-prabandha"
SARVA_ROOT = os.path.join(DP_ROOT, "sarva-prastutiH")
ANN_ROOT = os.path.join(DP_ROOT, "aNNangarAchAryaH")
UV_ROOT = os.path.join(DP_ROOT, "uttamUr-vIrarAghavaH")
TVM_SA_ANUVADA = os.path.join(
  SARVA_ROOT,
  "23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892",
  "bhagavad-viShayam",
  "aNNangarAchAryaH",
  "saMskRtAnuvAdaH.md",
)

_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

TITLE_ANN = "अण्णङ्गराचार्यः"
TITLE_ANN_PADAV = "अण्णङ्गराचार्यः - पदवुरै"
TITLE_ANN_VILAK = "अण्णङ्गराचार्यः - विळक्कवुरै"
TITLE_UV = "उत्तमूर् वीरराघवाचार्यः"
TITLE_UV_EN = "उत्तमूर् वीरराघवाचार्यः (En)"
TITLE_AHOBILA_45 = "४५-अहोबिल-यतिः"
TITLE_SARATHI_EN = "सारथिदासः (En)"
TITLE_RANGADESHIKA_SA = "श्रीरङ्गदेशिक-स्वामी (सं)"

# Prabandhams 13..22 in 4k-divya-prabandha/aNNangarAchAryaH/ follow traditional Iyaṟpā numbering
# (3184..3892), which maps to sarva-prastutiH DP_2082..DP_2790 by subtracting 1102.
_IYARPA_PREFIXES = [
  ("mudal_tiruvandAdi", -1102),
  ("iraNDAm_tiruvandAdi", -1102),
  ("mU.RhAm_tiruvandAdi", -1102),
  ("nAmuga_tiruvandAdi", -1102),
  ("tiruviruttam", -1102),
  ("tiruvAsiriyam", -1102),
  ("pEriya_tiruvandAdi", -1102),
  ("tiruvE.LukkU.Rh.Rhirukkai", -1102),
  ("siriya_tirumaDal", -1102),
  ("pEriya_tirumaDal", -1102),
]

_DIRECT_PREFIXES = [
  ("tiruppAvai", 0),
  ("tiruchchandaviruttam", 0),
  ("tirumAlai", 0),
  ("tiruppaLLiyE.Luchchi", 0),
  ("amalaAdibirA", 0),
  ("kaNNinuNsi.RhuttAmbu", 0),
  ("tirukku.RhundANDagam", 0),
  ("tirunEDundANDagam", 0),
  ("rAmAnuja_nU.Rh.RhandAdi", 0),
]


def _deva_int(s: str) -> int:
  return int(s.translate(_DEV_TO_ASCII))


def _strip_frontmatter(text: str) -> Tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      return "+++" + parts[1] + "+++", parts[2]
  return "", text


def _build_details(title: str, body: str) -> str:
  return f"<details><summary>{title}</summary>\n\n{body.strip()}\n</details>"


def _parse_padavurai_file(fp: str, dp_offset: int = 0) -> Dict[int, str]:
  """Parse a ``*_padavurai`` / ``padav-urai`` file into ``{dp_num: formatted_glosses}``."""
  txt = open(fp, encoding="utf-8").read()
  blocks = parse_details(txt, require_summary=True)
  by_dp: Dict[int, List[str]] = {}
  cur_word: Optional[str] = None
  cur_dp: Optional[int] = None

  for b in blocks:
    t = b.title.strip()
    body = b.body.strip()
    m_m = re.match(r"^मूलम्\s*-\s*(?:[०-९]+।)*([०-९]+)।([०-९]+)$", t)
    m_t = re.match(r"^टीका\s*-\s*(?:[०-९]+।)*([०-९]+)।([०-९]+)$", t)
    if m_m:
      cur_dp = _deva_int(m_m.group(1)) + dp_offset
      cur_word = re.sub(r"\s+", " ", body)
    elif m_t:
      dp = _deva_int(m_t.group(1)) + dp_offset
      gloss = re.sub(r"\s+", " ", body)
      if cur_word and cur_dp == dp and gloss:
        by_dp.setdefault(dp, []).append(f"**{cur_word}** = {gloss}")
      elif gloss:
        by_dp.setdefault(dp, []).append(gloss)
      cur_word = None

  return {dp: "  \n".join(lines) for dp, lines in by_dp.items() if lines}


def _parse_vilakkavurai_file(fp: str, dp_offset: int = 0) -> Dict[int, str]:
  """Parse a ``*_viLakkavurai`` / ``viLakkav-urai`` file into ``{dp_num: commentary}``."""
  txt = open(fp, encoding="utf-8").read()
  blocks = parse_details(txt, require_summary=True)
  out: Dict[int, str] = {}
  for b in blocks:
    t = b.title.strip()
    body = b.body.strip()
    if not body:
      continue
    m = re.match(r"^मूलम्\s*-\s*(?:[०-९]+।)*([०-९]+)$", t)
    if m:
      dp = _deva_int(m.group(1)) + dp_offset
      out[dp] = body
  return out


def load_all_annangaracharya() -> Tuple[Dict[int, str], Dict[int, str]]:
  """Load all available Aṇṇaṅgarācārya padavurai and viLakkavurai keyed by canonical DP number."""
  padav: Dict[int, str] = {}
  vilak: Dict[int, str] = {}

  # 1. Prabandham 01 (Periyāḻvār Tirumoḻi, DP 1..473)
  p01_ann = os.path.join(SARVA_ROOT, "01_tirup-pallaNDu_tiru-moLHi_pEriyaLHvar_1-473", "aNNangarAchAryaH")
  for fp in sorted(glob.glob(os.path.join(p01_ann, "padav-urai", "**", "*.md"), recursive=True)):
    if os.path.basename(fp) != "_index.md":
      padav.update(_parse_padavurai_file(fp, dp_offset=0))
  for fp in sorted(glob.glob(os.path.join(p01_ann, "viLakkav-urai", "**", "*.md"), recursive=True)):
    if os.path.basename(fp) != "_index.md":
      vilak.update(_parse_vilakkavurai_file(fp, dp_offset=0))

  # 2. Prabandham 03 (Nācciyār Tirumoḻi, DP 504..646) & 04 (Perumāḷ Tirumoḻi, DP 647..751)
  for pdir in [
    "03_nAchchiyAr_tiru-moLHi_ANDAL_504-646",
    "04_perumAL_tiru-moLHi_kula-shEkhara_647-751",
  ]:
    ann_d = os.path.join(SARVA_ROOT, pdir, "aNNangarAchAryaH")
    for fp in sorted(glob.glob(os.path.join(ann_d, "padav_urai", "*.md"))):
      padav.update(_parse_padavurai_file(fp, dp_offset=0))
    for fp in sorted(glob.glob(os.path.join(ann_d, "viLakkav_urai", "*.md"))):
      vilak.update(_parse_vilakkavurai_file(fp, dp_offset=0))

  # 3. Prabandhams 02, 05..09, 11..22, 24 from 4k-divya-prabandha/aNNangarAchAryaH/
  for prefix, offset in _DIRECT_PREFIXES + _IYARPA_PREFIXES:
    pf = os.path.join(ANN_ROOT, f"{prefix}_padavurai.md")
    vf = os.path.join(ANN_ROOT, f"{prefix}_viLakkavurai.md")
    if os.path.exists(pf):
      padav.update(_parse_padavurai_file(pf, dp_offset=offset))
    if os.path.exists(vf):
      vilak.update(_parse_vilakkavurai_file(vf, dp_offset=offset))

  return padav, vilak


def load_all_uttamur() -> Dict[int, str]:
  """Load Uttamūr Vīrarāghavācārya commentaries keyed by canonical DP number."""
  out: Dict[int, str] = {}

  # 1. Prabandham 10 (Periya Tirumoḻi, DP 948..2031 — exact 1,084 sequential blocks)
  p10_uv = os.path.join(SARVA_ROOT, "10_pEriya_tiru-moLHi_tiru-mangaiy-ALHvAr_948-2031", "uttamUr-vIrarAghavaH")
  p10_blocks: List[str] = []
  for fp in sorted(glob.glob(os.path.join(p10_uv, "**", "*.md"), recursive=True)):
    if os.path.basename(fp) == "_index.md":
      continue
    txt = open(fp, encoding="utf-8").read()
    for b in parse_details(txt, require_summary=True):
      body = b.body.strip()
      if body:
        p10_blocks.append(body)
  for idx, body in enumerate(p10_blocks):
    out[948 + idx] = body

  # 2. 4k-divya-prabandha/uttamUr-vIrarAghavaH/
  seq_specs = [
    ("02_tiruppAvai_vyAkyAnam.md", 474),
    ("01_kaNNinuNsi.RhuttAmbu_vyAkyAnam.md", 937),
    ("03_tirukku.RhundANDagam_vyAkyAnam.md", 2032),
    ("04_tirunEDundANDagam_vyAkyAnam.md", 2052),
  ]
  for fn, start_dp in seq_specs:
    fp = os.path.join(UV_ROOT, fn)
    if not os.path.exists(fp):
      continue
    txt = open(fp, encoding="utf-8").read()
    blocks = parse_details(txt, require_summary=True)
    for idx, b in enumerate(blocks):
      body = b.body.strip()
      if body:
        out[start_dp + idx] = body

  return out


def load_rangadeshika_01_09() -> Dict[int, str]:
  """Extract Śrīraṅgadeśika Svāmī's Sanskrit prose anuvāda for Tiruppallāṇḍu (1..12) and Kaṇṇinuṇciṟuttāmpu (937..947)."""
  if not os.path.exists(TVM_SA_ANUVADA):
    return {}
  txt = open(TVM_SA_ANUVADA, encoding="utf-8").read()
  lines = txt.splitlines()
  # Tiruppallāṇḍu spans lines ~43..51; Kaṇṇinuṇciṟuttāmpu spans lines ~54..58
  out: Dict[int, str] = {}

  def _extract_section(sec_text: str, start_dp: int, count: int):
    # Clean page markers `( ३ )`, `तिरुपलाण्डु`, hyphen line-breaks
    sec_text = re.sub(r"(?m)^\(\s*[०-९]+\s*\)\s*$", "", sec_text)
    sec_text = re.sub(r"(?m)^(?:तिरुपलाण्डु|तिरुप्पलाण्डु|कण्णिनशिरुत्तांतुं)\s*[।.]?\s*$", "", sec_text)
    sec_text = re.sub(r"-\s*\n\s*", "", sec_text)
    sec_text = re.sub(r"\s*\n\s*", " ", sec_text)
    ms = list(re.finditer(r"॥\s*(?:\|\|\s*)?([०-९]+)\s*॥", sec_text))
    prev = 0
    for m in ms:
      num = _deva_int(m.group(1))
      if 1 <= num <= count:
        chunk = sec_text[prev:m.end()].strip()
        if chunk:
          out[start_dp + num - 1] = chunk
        prev = m.end()

  tp_start = next((i for i, l in enumerate(lines) if "बहुशरदो बहुशरदो" in l), None)
  kn_start = next((i for i, l in enumerate(lines) if "ग्रन्थिमत्सूक्ष्महस्वरज्ज्वा" in l), None)
  sang_start = next((i for i, l in enumerate(lines) if "सुन्दरजामातृमुनिकृतद्रमि" in l), None)
  if tp_start is not None and kn_start is not None:
    _extract_section("\n".join(lines[tp_start:kn_start - 2]), 1, 12)
  if kn_start is not None and sang_start is not None:
    _extract_section("\n".join(lines[kn_start:sang_start]), 937, 11)
  return out


def load_ahobila_45_tiruppavai() -> Dict[int, str]:
  """Load 45th Ahobila Maṭham Jeer's Tiruppāvai upanyāsam (DP 474..503)."""
  out: Dict[int, str] = {}
  ah_dir = os.path.join(SARVA_ROOT, "02_tirup-pAvai_ANDAL_474-503", "45-ahobila-yatiH")
  for v in range(1, 31):
    fp = os.path.join(ah_dir, f"{v:02d}_{v}.md")
    if not os.path.exists(fp):
      continue
    txt = open(fp, encoding="utf-8").read()
    blocks = parse_details(txt, require_summary=True)
    if blocks and blocks[0].body.strip():
      out[473 + v] = blocks[0].body.strip()
  return out


def load_uttamur_tiruccandam_en() -> Dict[int, str]:
  """Load English translation of Uttamūr Vīrarāghavācārya's Tiruccantaviruttam commentary (DP 752..871)."""
  fp = os.path.join(UV_ROOT, "anIkaH", "tirucchanda-viruttam-vyakhya-uttamur.md")
  if not os.path.exists(fp):
    return {}
  txt = open(fp, encoding="utf-8").read()
  ms = list(re.finditer(r"(?m)^##+\s+Pāsuram\s+(\d+)\s*$", txt))
  out: Dict[int, str] = {}
  for i, m in enumerate(ms):
    v = int(m.group(1))
    end = ms[i + 1].start() if i + 1 < len(ms) else len(txt)
    chunk = txt[m.end():end]
    tr_m = re.search(r"(?m)^###\s+English Translation of the Pāsuram\s*$", chunk)
    cm_m = re.search(r"(?m)^###\s+English Translation of the Commentary\s*$", chunk)
    parts: List[str] = []
    if tr_m:
      tr_end = cm_m.start() if cm_m else len(chunk)
      tr_body = chunk[tr_m.end():tr_end].strip()
      if tr_body:
        parts.append(f"**Translation:**\n\n{tr_body}")
    if cm_m:
      cm_body = chunk[cm_m.end():].strip()
      if cm_body:
        parts.append(f"**Commentary:**\n\n{cm_body}")
    if parts:
      out[751 + v] = "\n\n".join(parts)
  return out


def load_sarathi_dasa_en() -> Dict[int, str]:
  """Load Sārathi Dāsa's English word-by-word + translation + commentary across 12–19."""
  specs = [
    ("01_tirup-pallaNDu_tiru-moLHi_pEriyaLHvar_1-473/00_tiru-pallANDu", r"thiruppallANdu\s+(\d+)\s*[–-]", 1, 12),
    ("12_tiru-nEDun-dANDakam_tiru-mangaiy-ALHvAr_2052_2081", r"thirunedunthANdakam\s*[–-]\s*(\d+)", 2052, 30),
    ("13_tiruv-antAdi-1_pOygai-ALHvAr_2082_2181", r"mudhal thiruvandhAdhi(?:\s*[–-])?\s*(\d+)", 2082, 100),
    ("14_tiruv-antAdi-2_bhUtatt-ALHvar_2182-2281", r"irandAm thiruvandhAdhi(?:\s*[–-])?\s*(\d+)", 2182, 100),
    ("15_tiruv-antAdi-3_pEy-ALHvAr_2282_2381", r"mUnRAm thiruvandhAdhi(?:\s*[–-])?\s*(\d+)", 2282, 100),
    ("16_nAn-mukhan_tiruv-antAdi_tiru-maLHisai_2382_2477", r"nAnmugan thiruvand[t]?hAdhi(?:\s*[–-])?\s*(\d+)", 2382, 96),
    ("17_tiru-viruttam-namm-ALHvAr_2478-2577", r"thiruviruththam\s*[–-]\s*(?:pAsuram\s+)?(\d+)", 2478, 100),
    ("18_tiruv-Asiriyam_namm-ALHvAr_2578-2584", r"thiruvAsiriyam\s*[–-]\s*(\d+)", 2578, 7),
    ("19_periya_tiruv-antAdi_namm-ALHvAr_2585_2671", r"periya thiruvandhAdhi(?:\s*[–-])?\s*(\d+)", 2585, 87),
  ]
  out: Dict[int, str] = {}
  for rel, pat, start_dp, max_v in specs:
    fp = os.path.join(SARVA_ROOT, rel, "sArathi-dAsaH", "en.md")
    if not os.path.exists(fp):
      continue
    txt = open(fp, encoding="utf-8").read()
    ms = [
      m for m in re.finditer(rf"(?im)^#{{1,4}}\s+{pat}.*$", txt)
      if 1 <= int(m.group(1)) <= max_v
    ]
    seen: set = set()
    ordered_ms = []
    for m in ms:
      v = int(m.group(1))
      if v not in seen:
        seen.add(v)
        ordered_ms.append((v, m))
    for i, (v, m) in enumerate(ordered_ms):
      end = ordered_ms[i + 1][1].start() if i + 1 < len(ordered_ms) else len(txt)
      chunk = txt[m.end():end]
      for stop_pat in [r"(?m)^Source:\s*https://", r"(?m)^##\s+adivaravu", r"(?m)^###\s+Archived"]:
        sm = re.search(stop_pat, chunk)
        if sm:
          chunk = chunk[:sm.start()]
      lines = chunk.splitlines()
      cleaned: List[str] = []
      for ln in lines:
        s = ln.strip()
        if s.startswith("[Full Series]") or s.startswith("[\\<\\<") or s.startswith("[<<"):
          continue
        if s.startswith("SrI: SrImathE"):
          continue
        if s.startswith("[!["):
          continue
        if re.match(r"^#{1,6}\s+", s):
          s = "**" + re.sub(r"^#{1,6}\s+", "", s) + "**"
          ln = s
        cleaned.append(ln)
      body = "\n".join(cleaned).strip()
      if body:
        out[start_dp + v - 1] = body
  return out


def _interleave_into_sarva_file(
  md_text: str,
  ann_padav: Dict[int, str],
  ann_vilak: Dict[int, str],
  uv_map: Dict[int, str],
  uv_en_map: Dict[int, str],
  ah_map: Dict[int, str],
  sd_en_map: Dict[int, str],
  rd_sa: Dict[int, str],
) -> Tuple[str, int]:
  """Update every ``सर्वाष् टीकाः`` block in ``md_text`` matched to its preceding ``विश्वास-प्रस्तुतिः - DP_N``."""
  top_blocks = parse_details(md_text, require_summary=True)
  if not top_blocks:
    return md_text, 0

  edits: List[Tuple[int, int, str]] = []
  hits = 0

  for i, blk in enumerate(top_blocks):
    if blk.title.strip() != "सर्वाष् टीकाः" or i == 0:
      continue
    prev = top_blocks[i - 1]
    m_dp = re.search(r"DP_([०-९]+)", prev.title)
    if not m_dp:
      continue
    dp = _deva_int(m_dp.group(1))

    has_ann = dp in ann_padav or dp in ann_vilak
    has_uv = dp in uv_map
    has_uv_en = dp in uv_en_map
    has_ah = dp in ah_map
    has_sd = dp in sd_en_map
    has_rd = dp in rd_sa
    if not (has_ann or has_uv or has_uv_en or has_ah or has_sd or has_rd):
      continue

    inner_blocks = parse_details(blk.body, require_summary=True)
    if not inner_blocks:
      continue

    kept: List[str] = []
    inserted_rd = False
    for ib in inner_blocks:
      t = ib.title.strip()
      if t in (TITLE_ANN, TITLE_UV, TITLE_UV_EN, TITLE_AHOBILA_45, TITLE_SARATHI_EN):
        continue
      if t == "अनुवादाः" and has_rd:
        subs = parse_details(ib.body, require_summary=True)
        sub_kept = [
          ib.body[sb.start:sb.end].strip()
          for sb in subs
          if sb.title.strip() != TITLE_RANGADESHIKA_SA
        ]
        sub_kept.insert(0, _build_details(TITLE_RANGADESHIKA_SA, rd_sa[dp]))
        kept.append(_build_details("अनुवादाः", "\n\n".join(sub_kept)))
        inserted_rd = True
        continue
      kept.append(blk.body[ib.start:ib.end].strip())

    if has_rd and not inserted_rd:
      # Insert right before मूलम् if no अनुवादाः wrapper existed
      mula_idx = next(
        (idx for idx, chunk in enumerate(kept) if re.match(r"<details><summary>मूलम्", chunk)),
        0,
      )
      kept.insert(mula_idx, _build_details(TITLE_RANGADESHIKA_SA, rd_sa[dp]))

    if has_ann:
      ann_subs: List[str] = []
      if dp in ann_padav:
        ann_subs.append(_build_details(TITLE_ANN_PADAV, ann_padav[dp]))
      if dp in ann_vilak:
        ann_subs.append(_build_details(TITLE_ANN_VILAK, ann_vilak[dp]))
      kept.append(_build_details(TITLE_ANN, "\n\n".join(ann_subs)))

    if has_uv:
      kept.append(_build_details(TITLE_UV, uv_map[dp]))
    if has_uv_en:
      kept.append(_build_details(TITLE_UV_EN, uv_en_map[dp]))
    if has_ah:
      kept.append(_build_details(TITLE_AHOBILA_45, ah_map[dp]))
    if has_sd:
      kept.append(_build_details(TITLE_SARATHI_EN, sd_en_map[dp]))

    new_sarva = _build_details("सर्वाष् टीकाः", "\n\n".join(kept))
    edits.append((blk.start, blk.end, new_sarva))
    hits += 1

  if not edits:
    return md_text, 0

  out_parts: List[str] = []
  cursor = 0
  for s, e, rep in edits:
    out_parts.append(md_text[cursor:s])
    out_parts.append(rep)
    cursor = e
  out_parts.append(md_text[cursor:])
  return "".join(out_parts), hits


def run(*, dry_run: bool = False):
  ann_padav, ann_vilak = load_all_annangaracharya()
  uv_map = load_all_uttamur()
  uv_en_map = load_uttamur_tiruccandam_en()
  ah_map = load_ahobila_45_tiruppavai()
  sd_en_map = load_sarathi_dasa_en()
  rd_sa = load_rangadeshika_01_09()

  print("=== PRABANDHA INTERLEAVER PARSER REPORT ===")
  print(f"  Aṇṇaṅgarācārya padavurai:   {len(ann_padav)} verses")
  print(f"  Aṇṇaṅgarācārya viLakkavurai:{len(ann_vilak)} verses")
  print(f"  Uttamūr Vīrarāghavācārya:   {len(uv_map)} verses")
  print(f"  Uttamūr Tiruccandam (En):   {len(uv_en_map)} verses")
  print(f"  45-Ahobila Yati (02):       {len(ah_map)} verses")
  print(f"  Sārathi Dāsa (En, 12–19):   {len(sd_en_map)} verses")
  print(f"  Śrīraṅgadeśika (01 & 09):   {len(rd_sa)} verses")

  # Walk all prabandhams 01..22, 24 in sarva-prastutiH
  updated_files = 0
  updated_clusters = 0
  tag_errors = 0

  for d in sorted(os.listdir(SARVA_ROOT)):
    if d.startswith("23_") or not os.path.isdir(os.path.join(SARVA_ROOT, d)):
      continue
    pdir = os.path.join(SARVA_ROOT, d)
    for dp, _, fns in sorted(os.walk(pdir)):
      if any(x in dp for x in ["aNNangarAchAryaH", "sArathi-dAsaH", "uttamUr-vIrarAghavaH", "45-ahobila-yatiH", "TIkA", "meta"]):
        continue
      for fn in sorted(fns):
        if not fn.endswith(".md"):
          continue
        fp = os.path.join(dp, fn)
        orig = open(fp, encoding="utf-8").read()
        if "<summary>सर्वाष् टीकाः</summary>" not in orig:
          continue
        new_md, hits = _interleave_into_sarva_file(
          orig, ann_padav, ann_vilak, uv_map, uv_en_map, ah_map, sd_en_map, rd_sa
        )
        if new_md.count("<details") != new_md.count("</details>"):
          tag_errors += 1
          print("TAG ERR:", fp)
        elif new_md != orig:
          updated_files += 1
          updated_clusters += hits
          if not dry_run:
            open(fp, "w", encoding="utf-8").write(new_md)

  mode = "DRY-RUN" if dry_run else "COMPLETE"
  print(f"=== PRABANDHA INTERLEAVER {mode}: files={updated_files}, clusters={updated_clusters}, tag_errors={tag_errors} ===")


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--dry-run", action="store_true")
  args = ap.parse_args()
  run(dry_run=args.dry_run)


if __name__ == "__main__":
  main()
