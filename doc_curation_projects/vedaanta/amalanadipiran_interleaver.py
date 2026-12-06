"""Interleave Suganya Anandakichenin's *For My Blemishless Lord* (De Gruyter, 2023)
— English verse translations + Periyavāccāṉ Piḷḷai, Aḻagiya Maṇavāḷa Perumāḷ Nāyaṉār,
and Vedānta Deśika (*Munivāhanabhoga*) commentaries — into
``08_amalan_Adi-pirAn_tirup-pAN-ALHvAr_927-936/_index.md`` and ``taniyan.md``.

Conventions (per ``commentary_translation`` skill):
- Author name as prefix in every block title.
- ``अनुवादाः`` above ``मूलम्`` (``Anandakichenin (en)``, ``Hart``, ``गरणि-गद्यानुवादः``).
- ``गरणिः`` wrapper for ``गरणि-प्रतिपदार्थः`` + ``गरणि-विस्तारः`` (deduplicating prior sibling ``सर्वाष् टीकाः``).
- ``उत्तमूर् वीरराघवाचार्यः`` wrapper for ``उत्तमूर् वीरराघवाचार्यः - अर्थः`` + ``उत्तमूर् वीरराघवाचार्यः - प्रतिपदार्थः``.
- All footnotes bound near use inside the exact owning ``<details>`` block (100% ref/def parity).
"""

from __future__ import annotations

import argparse
import os
import re
from typing import Dict, List, Optional, Tuple

from doc_curation.md.content_processor.details.common import parse_details
from doc_curation.md.content_processor.footnote import helper as footnote_helper

AMALAN_ROOT = (
  "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kAvyam/drAviDam/"
  "4k-divya-prabandha/sarva-prastutiH/08_amalan_Adi-pirAn_tirup-pAN-ALHvAr_927-936"
)
ANANDA_DIR = os.path.join(AMALAN_ROOT, "anandakichenin_en")

TITLE_ANUVADA = "अनुवादाः"
TITLE_ANANDA_TR = "Anandakichenin (en)"
TITLE_GARANI = "गरणिः"
TITLE_UV = "उत्तमूर् वीरराघवाचार्यः"
TITLE_PVP = "पॆरियवाच्चाऩ् पिळ्ळै (tr. Anandakichenin en)"
TITLE_AMPN = "अऴगिय मणवाळप्पॆरुमाळ् नायऩार् (tr. Anandakichenin en)"
TITLE_VD = "वेदान्तदेशिकः - मुनिवाहनभोगः (tr. Anandakichenin en)"

TITLE_PVP_IN = f"{TITLE_PVP} - प्रवेशम्"
TITLE_AMPN_IN = f"{TITLE_AMPN} - प्रवेशम्"
TITLE_VD_IN = f"{TITLE_VD} - प्रवेशम्"

MANAGED_TITLES = {
  TITLE_ANUVADA,
  TITLE_ANANDA_TR,
  TITLE_GARANI,
  TITLE_UV,
  TITLE_PVP,
  TITLE_AMPN,
  TITLE_VD,
  TITLE_PVP_IN,
  TITLE_AMPN_IN,
  TITLE_VD_IN,
}


def _strip_fm(text: str) -> Tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      return "+++" + parts[1] + "+++", parts[2]
  return "", text


def _extract_fn_defs(text: str) -> Tuple[str, Dict[str, str]]:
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


def _bind_local_fns(chunk: str, all_fn_defs: Dict[str, str]) -> str:
  # Strip stray [[P...]] markers and standalone DOI/page artifacts cleanly for embedded details
  chunk = re.sub(r"(?m)^\[\[P\d+\]\]\s*$", "", chunk)
  chunk = re.sub(r"[ \t]*\[\[P\d+\]\][ \t]*", " ", chunk)
  chunk = re.sub(r"\n{3,}", "\n\n", chunk).strip()
  refs = list(dict.fromkeys(re.findall(r"\[\^([^\]]+)\](?!:)", chunk)))
  if not refs:
    return chunk
  defs_to_add = [all_fn_defs[r] for r in refs if r in all_fn_defs and f"[^{r}]:" not in chunk]
  if not defs_to_add:
    return chunk
  combined = chunk + "\n\n" + "\n\n".join(defs_to_add)
  try:
    combined = footnote_helper.define_footnotes_near_use(combined, preserve_ids=True)
  except Exception:
    pass
  return combined.strip()


def _build_details(title: str, body: str) -> str:
  return f"<details><summary>{title}</summary>\n\n{body.strip()}\n</details>"


def parse_anandakichenin_edition() -> Tuple[
  Dict[int, str],  # taniyans {1: ..., 2: ...}
  Dict[str, str],  # pravesams {"pvp": ..., "ampn": ..., "vd": ...}
  Dict[int, Dict[str, str]],  # pasurams {1..10: {"tr": ..., "pvp": ..., "ampn": ..., "vd": ...}}
  str,  # appendices_tail (## Appendix 1..EOF with its own footnotes bound)
]:
  """Parse ``anandakichenin_en/01..04`` into structured blocks + Appendices tail."""
  raw_parts = []
  all_defs: Dict[str, str] = {}
  for fn in ("01_edition_tr_pt1.md", "02_edition_tr_pt2.md", "03_edition_tr_pt3.md", "04_edition_tr_pt4_app.md"):
    fp = os.path.join(ANANDA_DIR, fn)
    _, b = _strip_fm(open(fp, encoding="utf-8").read())
    b_no_defs, defs = _extract_fn_defs(b)
    all_defs.update(defs)
    raw_parts.append(b_no_defs.strip())
  full = "\n\n".join(raw_parts)

  # Split off Appendices (`## Appendix 1.`)
  m_app = re.search(r"(?m)^##\s+Appendix\s+1\.", full)
  assert m_app, "Could not locate ## Appendix 1. in anandakichenin_en"
  ed_body = full[:m_app.start()].strip()
  app_body = full[m_app.start():].strip()
  # Bind footnotes belonging to Appendices cleanly (keeping [[P...]] markers intact for standalone file!)
  app_refs = list(dict.fromkeys(re.findall(r"\[\^([^\]]+)\](?!:)", app_body)))
  app_defs = [all_defs[r] for r in app_refs if r in all_defs]
  if app_defs:
    app_combined = app_body + "\n\n" + "\n\n".join(app_defs)
    try:
      app_combined = footnote_helper.define_footnotes_near_use(app_combined, preserve_ids=True)
    except Exception:
      pass
  else:
    app_combined = app_body

  # Locate exact section boundaries inside ed_body
  m_t1 = re.search(r"(?m)^####\s+—Graciously composed by Periya Nampi", ed_body)
  m_t2 = re.search(r"(?m)^####\s+—Graciously composed by Tirumalai Nampi", ed_body)
  m_pvp_in = re.search(r"(?m)^###\s+—praveśam—Entry \(Piḷḷai\)", ed_body)
  m_ampn_in = re.search(r"(?m)^###\s+praveśam—Entry \(Nāyaṉār\)", ed_body)
  m_vd_in = re.search(r"(?m)^###\s+3\.\s+—praveśam—Entry \(Deśikaṉ\)", ed_body)
  assert all([m_t1, m_t2, m_pvp_in, m_ampn_in, m_vd_in])

  # Locate pāśuram headings `### 1. amalaṉ` and `## 2. uvanta` .. `## 10. koṇṭal vaṇṇaṉai`
  p_matches = list(re.finditer(r"(?m)^##+\s+(\d{1,2})\.\s+(?!—praveśam)([^\n]+)$", ed_body))
  # Keep only 1..10 in ascending order after m_vd_in
  p_heads: List[Tuple[int, re.Match]] = []
  expected = 1
  for m in p_matches:
    if m.start() > m_vd_in.start() and int(m.group(1)) == expected:
      p_heads.append((expected, m))
      expected += 1
  assert len(p_heads) == 10, f"Expected 10 pasurams, got {[x[0] for x in p_heads]}"

  taniyans = {
    1: _bind_local_fns(ed_body[m_t1.end():m_t2.start()], all_defs),
    2: _bind_local_fns(ed_body[m_t2.end():m_pvp_in.start()], all_defs),
  }
  pravesams = {
    "pvp": _bind_local_fns(ed_body[m_pvp_in.end():m_ampn_in.start()], all_defs),
    "ampn": _bind_local_fns(ed_body[m_ampn_in.end():m_vd_in.start()], all_defs),
    "vd": _bind_local_fns(ed_body[m_vd_in.end():p_heads[0][1].start()], all_defs),
  }

  pasurams: Dict[int, Dict[str, str]] = {}
  for idx, (vnum, hm) in enumerate(p_heads):
    end_pos = p_heads[idx + 1][1].start() if idx + 1 < len(p_heads) else len(ed_body)
    seg = ed_body[hm.end():end_pos].strip()

    # Split into [verse translation, PVP, AMPN, VD] at first **PVP_vnum.0**, **AMPN_vnum.0**, **VD_vnum.0**
    m_pvp = re.search(rf"\*\*PVP_{vnum}\.0\b", seg)
    m_ampn = re.search(rf"\*\*AMPN_{vnum}\.0\b", seg)
    m_vd = re.search(rf"\*\*VD_{vnum}\.0\b", seg)
    # Fallback to any **PVP_vnum. / **AMPN_vnum. / **VD_vnum.
    if not m_pvp:
      m_pvp = re.search(rf"\*\*PVP_{vnum}\.", seg)
    if not m_ampn:
      m_ampn = re.search(rf"\*\*AMPN_{vnum}\.", seg)
    if not m_vd:
      m_vd = re.search(rf"\*\*VD_{vnum}\.", seg)
    assert m_pvp and m_ampn and m_vd and m_pvp.start() < m_ampn.start() < m_vd.start(), (
      f"Missing/out-of-order commentary tags in pasuram {vnum}: {m_pvp}, {m_ampn}, {m_vd}"
    )
    pasurams[vnum] = {
      "tr": _bind_local_fns(seg[:m_pvp.start()], all_defs),
      "pvp": _bind_local_fns(seg[m_pvp.start():m_ampn.start()], all_defs),
      "ampn": _bind_local_fns(seg[m_ampn.start():m_vd.start()], all_defs),
      "vd": _bind_local_fns(seg[m_vd.start():], all_defs),
    }

  return taniyans, pravesams, pasurams, app_combined


def _restructure_sarvash_tikah(
  sarva_blks,
  *,
  ananda_tr: Optional[str] = None,
  pvp_txt: Optional[str] = None,
  ampn_txt: Optional[str] = None,
  vd_txt: Optional[str] = None,
  extra_blocks: Optional[List[Tuple[str, str]]] = None,
) -> str:
  """Merge sibling ``सर्वाष् टीकाः`` blocks, deduplicate Garani blocks, author-prefix UV, and interleave Anandakichenin."""
  mula_blocks: List[str] = []
  hart_blocks: List[str] = []
  garani_gadya_blocks: List[str] = []
  garani_other_blocks: List[str] = []
  uv_blocks: List[str] = []
  other_blocks: List[str] = []
  seen_raw: set = set()

  def _add_unique(lst: List[str], blk: str):
    key = re.sub(r"\s+", " ", blk).strip()
    if key not in seen_raw:
      seen_raw.add(key)
      lst.append(blk)

  def _classify(title: str, raw: str, body: str):
    if title.startswith("मूलम्"):
      _add_unique(mula_blocks, raw)
    elif title.startswith("Hart"):
      _add_unique(hart_blocks, raw)
    elif title.startswith("गरणि-गद्यानुवादः"):
      _add_unique(garani_gadya_blocks, raw)
    elif title.startswith("गरणि-"):
      _add_unique(garani_other_blocks, raw)
    elif title.startswith("प्रतिपदार्थः (UV)"):
      sfx = title[len("प्रतिपदार्थः (UV)"):].strip()
      nt = f"{TITLE_UV} - प्रतिपदार्थः" + (f" {sfx}" if sfx else "")
      _add_unique(uv_blocks, _build_details(nt, body))
    elif title.startswith("अर्थः (UV)"):
      sfx = title[len("अर्थः (UV)"):].strip()
      nt = f"{TITLE_UV} - अर्थः" + (f" {sfx}" if sfx else "")
      _add_unique(uv_blocks, _build_details(nt, body))
    elif title.startswith(f"{TITLE_UV} - "):
      _add_unique(uv_blocks, raw)
    elif title in MANAGED_TITLES:
      pass
    else:
      _add_unique(other_blocks, raw)

  for sb_top in sarva_blks:
    for ib in parse_details(sb_top.body, require_summary=True):
      t = ib.title.strip()
      raw = sb_top.body[ib.start:ib.end].strip()
      if t in (TITLE_ANUVADA, TITLE_GARANI, TITLE_UV):
        for sb in parse_details(ib.body, require_summary=True):
          _classify(sb.title.strip(), ib.body[sb.start:sb.end].strip(), sb.body)
      elif t in MANAGED_TITLES:
        continue
      else:
        _classify(t, raw, ib.body)

  ordered: List[str] = []
  anuvada_subs: List[str] = []
  if ananda_tr:
    anuvada_subs.append(_build_details(TITLE_ANANDA_TR, ananda_tr))
  anuvada_subs.extend(hart_blocks)
  anuvada_subs.extend(garani_gadya_blocks)
  if anuvada_subs:
    ordered.append(_build_details(TITLE_ANUVADA, "\n\n".join(anuvada_subs)))

  ordered.extend(mula_blocks)
  if garani_other_blocks:
    ordered.append(_build_details(TITLE_GARANI, "\n\n".join(garani_other_blocks)))
  if uv_blocks:
    ordered.append(_build_details(TITLE_UV, "\n\n".join(uv_blocks)))
  ordered.extend(other_blocks)
  if pvp_txt:
    ordered.append(_build_details(TITLE_PVP, pvp_txt))
  if ampn_txt:
    ordered.append(_build_details(TITLE_AMPN, ampn_txt))
  if vd_txt:
    ordered.append(_build_details(TITLE_VD, vd_txt))
  if extra_blocks:
    for et, eb in extra_blocks:
      ordered.append(_build_details(et, eb))

  return _build_details("सर्वाष् टीकाः", "\n\n".join(ordered))


def run(*, dry_run: bool = False):
  taniyans, pravesams, pasurams, app_combined = parse_anandakichenin_edition()
  print("=== AMALAṉĀDIPIRĀṉ INTERLEAVER PARSE REPORT ===")
  print(f"  Taniyans:  {len(taniyans)}/2 ({ {k: len(v) for k, v in taniyans.items()} })")
  print(f"  Pravesams: {len(pravesams)}/3 ({ {k: len(v) for k, v in pravesams.items()} })")
  print(f"  Pasurams:  {len(pasurams)}/10 (PVP/AMPN/VD all present)")
  print(f"  Appendices+Bib+Index: {len(app_combined):,} chars")
  if dry_run:
    return

  # 1. Update _index.md (top-level praveśams + 10 pāśurams)
  idx_path = os.path.join(AMALAN_ROOT, "_index.md")
  fm, body = _strip_fm(open(idx_path, encoding="utf-8").read())
  h_heads = list(re.finditer(r"(?m)^##\s+([^\n]+)$", body))
  assert len(h_heads) == 10, f"Expected 10 pasuram headings in _index.md, got {len(h_heads)}"

  # Top preamble before `## ०१` -> wrap in सर्वा अवतारिकाः (preserving शठकोपः (En) - अवतारिका)
  pre = body[:h_heads[0].start()].strip()
  pre_blks = parse_details(pre, require_summary=True)
  av_kept: List[str] = []
  for pb in pre_blks:
    t = pb.title.strip()
    if t == "सर्वा अवतारिकाः":
      for sb in parse_details(pb.body, require_summary=True):
        if sb.title.strip() not in MANAGED_TITLES:
          av_kept.append(pb.body[sb.start:sb.end].strip())
    elif t not in MANAGED_TITLES:
      av_kept.append(pre[pb.start:pb.end].strip())
  av_kept.append(_build_details(TITLE_PVP_IN, pravesams["pvp"]))
  av_kept.append(_build_details(TITLE_AMPN_IN, pravesams["ampn"]))
  av_kept.append(_build_details(TITLE_VD_IN, pravesams["vd"]))
  out_parts = [_build_details("सर्वा अवतारिकाः", "\n\n".join(av_kept))]

  for idx, hm in enumerate(h_heads):
    vnum = idx + 1
    end_h = h_heads[idx + 1].start() if idx + 1 < len(h_heads) else len(body)
    seg = body[hm.end():end_h]
    s_blks = parse_details(seg, require_summary=True)
    vp_blk = next(b for b in s_blks if "विश्वास-प्रस्तुतिः" in b.title)
    st_blks = [b for b in s_blks if b.title.strip() == "सर्वाष् टीकाः"]
    new_st = _restructure_sarvash_tikah(
      st_blks,
      ananda_tr=pasurams[vnum]["tr"],
      pvp_txt=pasurams[vnum]["pvp"],
      ampn_txt=pasurams[vnum]["ampn"],
      vd_txt=pasurams[vnum]["vd"],
    )
    out_parts.append(hm.group(0).strip() + "\n\n" + seg[vp_blk.start:vp_blk.end].strip() + "\n\n" + new_st)

  new_idx = (fm + "\n\n" if fm else "") + "\n\n".join(out_parts) + "\n"
  assert new_idx.count("<details") == new_idx.count("</details>"), "Tag mismatch in _index.md"
  open(idx_path, "w", encoding="utf-8").write(new_idx)
  print(f"  -> Wrote _index.md ({len(new_idx):,} chars)")

  # 2. Update taniyan.md (2 taṉiyaṉs)
  tan_path = os.path.join(AMALAN_ROOT, "taniyan.md")
  fm_t, body_t = _strip_fm(open(tan_path, encoding="utf-8").read())
  th_heads = list(re.finditer(r"(?m)^##\s+([^\n]+)$", body_t))
  assert len(th_heads) == 2
  tan_parts = [body_t[:th_heads[0].start()].strip()]
  for idx, hm in enumerate(th_heads):
    vnum = idx + 1
    end_h = th_heads[idx + 1].start() if idx + 1 < len(th_heads) else len(body_t)
    seg = body_t[hm.end():end_h]
    s_blks = parse_details(seg, require_summary=True)
    vp_blk = next(b for b in s_blks if "विश्वास-प्रस्तुतिः" in b.title)
    st_blks = [b for b in s_blks if b.title.strip() == "सर्वाष् टीकाः"]
    new_st = _restructure_sarvash_tikah(
      st_blks,
      ananda_tr=taniyans[vnum],
    )
    tan_parts.append(hm.group(0).strip() + "\n\n" + seg[vp_blk.start:vp_blk.end].strip() + "\n\n" + new_st)

  new_tan = (fm_t + "\n\n" if fm_t else "") + "\n\n".join(p for p in tan_parts if p) + "\n"
  assert new_tan.count("<details") == new_tan.count("</details>"), "Tag mismatch in taniyan.md"
  open(tan_path, "w", encoding="utf-8").write(new_tan)
  print(f"  -> Wrote taniyan.md ({len(new_tan):,} chars)")

  # 3. Write standalone Appendices+Bibliography+Index file
  app_path = os.path.join(ANANDA_DIR, "01_appendices_bibliography_index.md")
  open(app_path, "w", encoding="utf-8").write(
    "+++\n"
    "title = \"Appendices 1–4, Bibliography & Word Index\"\n"
    "text_extraction_tools = [\"pymupdf 20261206\"]\n"
    "proofreader = [\"Gemini 4 Hydrogen\"]\n"
    "+++\n\n" + app_combined + "\n"
  )
  print(f"  -> Wrote anandakichenin_en/01_appendices_bibliography_index.md ({len(app_combined):,} chars)")


if __name__ == "__main__":
  ap = argparse.ArgumentParser()
  ap.add_argument("--dry-run", action="store_true")
  args = ap.parse_args()
  run(dry_run=args.dry_run)
