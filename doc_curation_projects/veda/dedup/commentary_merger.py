"""General cross-śākhā commentary disambiguation and `सर्वाष् टीकाः` merging."""
from __future__ import annotations

import collections
import difflib
import functools
import os
import re
from typing import Callable, Mapping, Sequence

from doc_curation.md.content_processor import section_helper
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.include import seeker as include_seeker
from doc_curation.md.content_processor.include.seeker import resolve_include_file_path
from doc_curation.sanskrit.accent.us_converter import split_frontmatter_verbatim
from doc_curation_projects.veda.dedup.targets import VedaCorpusSpec
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.norm import normalize_phonetic
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.section_parser import _split_top_level_chunks
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.tika_merger import (
  format_details_block,
  merge_author_bodies,
)

def _rewrite_inline_sarva_wrappers(seg: str, chunk_fn: Callable[[str], str]) -> str:
  """Rewrite inline ``सर्वाष् टीकाः`` wrapper blocks in a non-include Markdown segment."""
  if "यान्त्रिकः -" not in seg or "सर्वाष् टीकाः" not in seg:
    return seg
  has_canon = any(
    re.fullmatch(r"पद-?पाठः(?:\s*[-–(][^या<]*)?", blk.title)
    for blk in details_common.parse_details(seg, skip_js_includes=False, recursive=True, require_summary=True)
  )
  if not has_canon:
    return seg

  def _repl(blk: details_common.DetailBlock) -> str:
    inner_old = blk.body
    inner_new = chunk_fn(inner_old)
    if inner_new == inner_old:
      return blk.raw
    open_head = blk.raw[: blk.body_start - blk.start]
    return f"{open_head}\n\n{inner_new}\n</details>"

  return details_common.replace_detail_blocks(
    seg,
    _repl,
    title_pattern=r"सर्वाष् टीकाः",
    skip_js_includes=False,
    recursive=False,
    require_summary=True,
  )


def inline_nested_tika_includes(
  body: str,
  container_path: str = "",
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
) -> str:
  """Inline any nested static `js_include` (such as `bhaTTa-bhAskara-TIkA`) inside commentary text."""
  if "js_include" not in body:
    return body.strip()
  inc_blocks = include_seeker.parse_js_includes(body, recursive=False)
  if not inc_blocks:
    return body.strip()

  out = body
  for blk in reversed(inc_blocks):
    replacement = None
    if blk.url:
      fp = resolve_include_file_path(url=blk.url, hugo_base_dir=hugo_base_dir, current_file_path=container_path)
      if fp and os.path.isfile(fp):
        _, inc_body = split_frontmatter_verbatim(open(fp, encoding="utf-8").read())
        replacement = inc_body.strip()
    if replacement is None:
      # Fallback to stripped prefilled inner body if external file missing.
      replacement = blk.body
    out = out[: blk.start] + "\n\n" + replacement.strip() + "\n\n" + out[blk.end :]
  return re.sub(r"\n{3,}", "\n\n", out).strip()


def _similar_text(a: str, b: str, *, threshold: float = 0.85) -> bool:
  na = re.sub(r"\s+", " ", a.strip()).lower()
  nb = re.sub(r"\s+", " ", b.strip()).lower()
  if not na or not nb:
    return False
  if na == nb:
    return True
  if min(len(na), len(nb)) > 400:
    return difflib.SequenceMatcher(None, na[:400], nb[:400]).ratio() >= threshold
  return difflib.SequenceMatcher(None, na, nb).ratio() >= threshold


def _disambiguate_incoming_entry(
  ttl: str,
  body: str,
  src_spec: VedaCorpusSpec,
  target_spec: VedaCorpusSpec,
  existing_by_title: dict[str, list[str]],
  *,
  is_exact_reading: bool,
) -> tuple[str, str] | None:
  """Return disambiguated ``(target_summary, clean_body)`` or ``None`` if redundant."""
  t = ttl.strip()
  b = body.strip()
  if not b or t in ("मूलम् (संयुक्तम्)", "परिचयः") or t.startswith("विस्तारः"):
    return None

  if t == "मूलम्":
    cand_norm = normalize_phonetic(b, include_accents=True, fold_orthography=True)
    for k, vals in existing_by_title.items():
      if k.startswith("मूलम्") and any(
        normalize_phonetic(v, include_accents=True, fold_orthography=True) == cand_norm for v in vals
      ):
        return None
    if is_exact_reading and any(
      normalize_phonetic(v, include_accents=False, fold_orthography=True) == normalize_phonetic(b, include_accents=False, fold_orthography=True)
      for k, vals in existing_by_title.items() if k.startswith("मूलम्")
      for v in vals
    ):
      return None
    return f"मूलम् - {src_spec.shAkha_label}", b

  if t.startswith("मूलम् - ") or t.startswith("मूलम् ("):
    m_rec = re.fullmatch(r"मूलम्\s*\(([A-Za-z0-9_-]+)\)", t)
    if m_rec and src_spec.name != target_spec.name:
      if is_exact_reading and src_spec.name == "AV-P" and any(k.startswith("मूलम्") for k in existing_by_title):
        return None
      out_t = f"मूलम् - {src_spec.shAkha_label} ({m_rec.group(1)})"
    elif t == "मूलम् - विस्वरम्" and src_spec.name in ("SB-M", "SB-K") and not target_spec.name.startswith("SB-"):
      out_t = f"मूलम् - विस्वरम् ({src_spec.shAkha_label})"
    else:
      out_t = t
    cand_norm = normalize_phonetic(b, include_accents=True, fold_orthography=True)
    if any(normalize_phonetic(v, include_accents=True, fold_orthography=True) == cand_norm for v in existing_by_title.get(out_t, ())):
      return None
    return out_t, b

  if t in ("पदपाठः", "पद-पाठः"):
    return src_spec.pada_label, b

  if t.startswith("पद-पाठः (यान्त्रिकः"):
    if src_spec.name == target_spec.name:
      # Same recension already has its own native padapāṭha block in target; never duplicate/concatenate.
      if any(k.startswith("पद-पाठः (यान्त्रिकः") for k in existing_by_title):
        return None
      return t, b
    ym_in = _YANT_PP_TITLE_RE.match(t)
    qual_sh = (ym_in.group(1) or "").split(" - ")[0].strip() if ym_in else ""
    if qual_sh and "व्यत्यस्त" not in qual_sh and qual_sh != src_spec.shAkha_label:
      # Carried-along downstream śākhā mechanical padapāṭha (e.g. तैत्तिरीयारण्यकम्/पैप्पलादम्/काठकम्
      # carried inside AV when merging AV -> RV): preserve its own śākhā qualification verbatim.
      if qual_sh == target_spec.shAkha_label:
        return None
      return t, b
    if is_exact_reading and "व्यत्यस्त" not in t and src_spec.name not in ("SB-M", "SB-K") and any(
      k.startswith(("पदपाठः", "पद-पाठः")) for k in existing_by_title
    ):
      return None
    if src_spec.shAkha_label in t:
      return t, b
    if src_spec.name in ("SB-M", "SB-K"):
      if src_spec.pada_label.startswith("पद-पाठः (यान्त्रिकः"):
        return _qualify_pada_label(src_spec.pada_label, t), b
      return _qualify_pada_label(f"पद-पाठः (यान्त्रिकः - {src_spec.shAkha_label})", t), b
    return _qualify_pada_label(f"पद-पाठः (यान्त्रिकः - {src_spec.shAkha_label})", t), b

  if t.startswith("पदपाठः - ") or t.startswith("पद-पाठः - "):
    return t, b

  if t == "स्वर-व्युत्पत्तिः":
    if is_exact_reading and any(k.startswith("स्वर-व्युत्पत्तिः") for k in existing_by_title):
      return None
    if "स्वर-व्युत्पत्तिः" in existing_by_title:
      return f"स्वर-व्युत्पत्तिः - {src_spec.shAkha_label}", b
    return t, b

  if t.startswith("स्वर-व्युत्पत्तिः - "):
    return t, b

  if t in ("सायणः", "सायण-टीका", "सायणटीका"):
    if src_spec.name in ("SB-M", "SB-K"):
      if target_spec.name == src_spec.name:
        if any(_similar_text(b, ex, threshold=0.88) for ex in existing_by_title.get("सायणः", ())):
          return None
        return "सायणः", b
      return src_spec.sayana_variant_label, b
    if src_spec.name == "VS-K":
      return src_spec.sayana_variant_label, b
    if "सायण-टीका" in existing_by_title:
      if any(_similar_text(b, ex, threshold=0.88) for ex in existing_by_title["सायण-टीका"]):
        return None
      return src_spec.sayana_variant_label, b
    return (src_spec.sayana_variant_label if target_spec.name in ("VS-M", "TS", "TB", "TK", "MS", "KS", "EK", "TA") else "सायण-टीका"), b

  if t == "भट्टभास्कर-टीका":
    if "भट्टभास्कर-टीका" in existing_by_title:
      if any(_similar_text(b, ex, threshold=0.85) for ex in existing_by_title["भट्टभास्कर-टीका"]):
        return None
      return (src_spec.bb_variant_label or f"भट्टभास्कर-टीका ({src_spec.shAkha_label})"), b
    return t, b

  if t == "अधिमन्त्रम् (VC)":
    if "अधिमन्त्रम् (VC)" in existing_by_title:
      if any(_similar_text(b, ex, threshold=0.85) for ex in existing_by_title["अधिमन्त्रम् (VC)"]):
        return None
      return f"अधिमन्त्रम् (VC - {src_spec.shAkha_label})", b
    return t, b

  if t == "Griffith":
    if "Griffith" in existing_by_title:
      if any(_similar_text(b, ex, threshold=0.80) for ex in existing_by_title["Griffith"]):
        return None
      return f"Griffith ({src_spec.shAkha_label})", b
    return t, b

  if t == "Keith":
    if "Keith" in existing_by_title:
      if any(_similar_text(b, ex, threshold=0.80) for ex in existing_by_title["Keith"]):
        return None
      return (src_spec.keith_variant_label or f"Keith ({src_spec.shAkha_label})"), b
    return t, b

  if t == "Gemini 3.8 Flash":
    if "Gemini 3.8 Flash" in existing_by_title:
      if any(_similar_text(b, ex, threshold=0.80) for ex in existing_by_title["Gemini 3.8 Flash"]):
        return None
      return f"Gemini 3.8 Flash ({src_spec.shAkha_label})", b
    return t, b

  if t.startswith("दयानन्द-सरस्वती"):
    if t in existing_by_title:
      if any(_similar_text(b, ex, threshold=0.82) for ex in existing_by_title[t]):
        return None
      qual = src_spec.dayananda_qual or src_spec.shAkha_label
      if " - " in t:
        head, rest = t.split(" - ", 1)
        if head.endswith(")"):
          new_t = f"{head[:-1]}, {qual}) - {rest}"
        else:
          new_t = f"{head} ({qual}) - {rest}"
        return new_t, b
      return f"{t} ({qual})", b
    return t, b

  return t, b


def _normalize_target_blocks(
  chunks: Sequence[tuple[str, object]],
  target_spec: VedaCorpusSpec,
  *,
  has_variant: bool,
) -> list[tuple[str, str, str]]:
  out: list[tuple[str, str, str]] = []
  for kind, data in chunks:
    if kind == "details":
      ttl, inner = data  # type: ignore[misc]
      if has_variant and ttl == "मूलम्":
        ttl = f"मूलम् - {target_spec.shAkha_label}"
      out.append(("details", ttl, inner))
    else:
      _, raw_inc = data  # type: ignore[misc]
      out.append(("include", "", raw_inc.strip()))
  return out


def _extract_vyat_suffix(summary: str) -> str:
  m = re.search(r"(\d+/\d+\s*व्यत्यस्त-स्वराः)", summary)
  return m.group(1) if m else ""


def _qualify_pada_label(pada_label: str, inc_summary: str) -> str:
  vyat = _extract_vyat_suffix(inc_summary)
  if not vyat or vyat in pada_label:
    return pada_label
  if pada_label.endswith(")"):
    return f"{pada_label[:-1]} - {vyat})"
  return f"{pada_label} ({vyat})"


_TRANSLATION_SUMMARY_PREFIXES = (
  "Eggeling",
  "C R Swaminathan",
  "En - सिद्धार्थः",
  "सिद्धार्थः - En",
  "Griffith",
  "Ralph T H Griffith",
  "Keith",
  "Whitney",
  "Wilson",
  "Jamison Brereton",
  "Thomson & Solcum",
  "Thomson",
  "Gemini",
  "Geldner",
  "Hume",
  "Radhakrishnan",
)


def _is_translation_summary(summary: str) -> bool:
  s = summary.strip()
  return any(s == p or s.startswith(f"{p} ") or s.startswith(f"{p}(") or s.startswith(f"{p} (") or s.startswith(f"{p} -") for p in _TRANSLATION_SUMMARY_PREFIXES)


_YANT_PP_TITLE_RE = re.compile(r"^पद-?पाठः\s*\(यान्त्रिकः(?:\s*-\s*(.+?))?\)\s*$")
_CANON_PP_TITLE_RE = re.compile(r"^पद-?पाठः(?:\s*[-–(]\s*(.+?)\s*\)?)?\s*$")
_SB_SHAKHA_LABELS = frozenset({"माध्यन्दिन-ब्राह्मणम्", "काण्व-ब्राह्मणम्"})
_YAN_I_MAP = {"अ": "", "आ": "ा", "उ": "ु", "ऊ": "ू", "ऋ": "ृ", "ए": "े", "ऐ": "ै", "ओ": "ो", "औ": "ौ"}
_YAN_U_MAP = {"अ": "", "आ": "ा", "इ": "ि", "ई": "ी", "ऋ": "ृ", "ए": "े", "ऐ": "ै", "ओ": "ो", "औ": "ौ"}


def _fold_orth_for_pada_redundancy(text: str) -> str:
  """Fold Vedic orthography, sandhi spelling, gemination, and editorial glosses for padapāṭha redundancy checks."""
  s = re.sub(r"\+\+\+.*?\+\+\+", " ", text, flags=re.DOTALL)
  s = re.sub(r"-\s*\n\s*-", "", s)
  s = re.sub(r"\[\^[^\]]+\]", "", s)
  s = re.sub(r"\[\[([^|\]]*)\|([^\]]*)\]\]", r"\1", s)
  s = re.sub(r"\[[^\]]*\]", "", s)
  s = re.sub(r"[०-९0-9]+", "", s)
  s = re.sub(r"[वय]्ँ", "ं", s)
  s = re.sub(r"[ᳵᳶ]", "ः", s)
  s = s.replace("ऽ", "")
  p = normalize_phonetic(s, include_accents=False, fold_orthography=True)
  p = p.replace("ळ", "ड").replace("ऽ", "")
  # Fold hiatus vs yaṇ-sandhi (e.g. `नक्तंजातासि ओषधे` vs `नक्तंजातास्य् ओषधे`, `प्रशस्तिषु अश्वा` vs `प्रशस्तिष्वश्वा`).
  p = re.sub(r"[िी]([अआउऊऋएऐओऔ])", lambda m: "्य" + _YAN_I_MAP[m.group(1)], p)
  p = re.sub(r"[ुू]([अआइईऋएऐओऔ])", lambda m: "्व" + _YAN_U_MAP[m.group(1)], p)
  p = re.sub(r"[ङञणनम]्(?=[क-ह])", "ं", p)
  p = p.replace("ँ", "ं")
  p = re.sub(r"[शषस]्(?=[क-ह])", "ः", p)
  p = re.sub(r"ः+", "ः", p)
  p = re.sub(r"ः(?=[अआइईउऊऋएऐओऔ])", "", p)
  p = re.sub(r"([क-ह])्\1", r"\1", p)
  p = p.replace("ष्ट", "स्त").replace("ण", "न").replace("ष", "स")
  p = re.sub(r"(?:ः|ं|म्)$", "", p)
  return p


def _norm_canon_padapatha_padas(body: str) -> list[str]:
  """Extract normalized bare pada list from a canonical ``पद-पाठः`` / ``पदपाठः`` block."""
  cb = re.sub(r"[०-९0-9]+", "", body)
  segs = [seg.strip() for seg in re.split(r"[।॥]+", cb) if seg.strip()]
  out: list[str] = []
  for seg in segs:
    m_iti = re.search(r"(?:इति|ित्य)\s*(.+)$", seg)
    if m_iti and len(seg) > 4:
      rhs = m_iti.group(1).strip()
      if "ित्य" in seg and not re.search(r"इति\s+", seg):
        rhs = re.sub(r"^.*?ित्य", "", seg).strip()
        if rhs.startswith("प्"):
          rhs = "अ" + rhs
      n = _fold_orth_for_pada_redundancy(rhs.replace("ऽ", "").replace("-", ""))
      if out and out[-1] == n:
        continue
      if n:
        out.append(n)
      continue
    for w in seg.split():
      w_clean = w.replace("ऽ", "").replace("-", "").strip()
      n = _fold_orth_for_pada_redundancy(w_clean)
      if n:
        out.append(n)
  return out


def _norm_yantrika_padapatha_padas(body: str) -> list[str]:
  """Extract normalized bare pada list from a ``पद-पाठः (यान्त्रिकः...)`` bullet or ``।``-separated block."""
  out: list[str] = []
  for ln in body.splitlines():
    m = re.match(r"^\s*-\s*([^\s(→]+)", ln)
    if m:
      w_clean = m.group(1).replace("ऽ", "").replace("-", "").strip()
      n = _fold_orth_for_pada_redundancy(w_clean)
      if n:
        out.append(n)
  if not out:
    out = _norm_canon_padapatha_padas(body)
  return out


def _canonical_padapatha_shakhas(
  canon_pps: Sequence[tuple[str, str]],
  host_shAkha: str,
) -> set[str]:
  """Map canonical padapāṭha titles present in a cluster to the śākhā labels they cover."""
  out: set[str] = set()
  for t, _ in canon_pps:
    if t in ("पदपाठः", "पद-पाठः"):
      if host_shAkha:
        out.add(host_shAkha)
    elif "तैत्तिरीय" in t:
      out.add("तैत्तिरीयम्")
    elif "काण्व" in t:
      out.add("काण्वम्")
    elif "दयानन्दादि" in t or "माध्यन्दिन" in t:
      out.add("माध्यन्दिनम्")
    elif "शाकल" in t:
      out.add("शाकलम्")
    elif "शौनक" in t:
      out.add("शौनकम्")
    elif "एकाग्निकाण्ड" in t:
      out.add("एकाग्निकाण्डम्")
  return out


def is_redundant_mechanical_padapatha(
  pp_title: str,
  pp_body: str,
  sibling_blocks: Sequence[tuple[str, str]],
  *,
  host_shAkha: str = "",
) -> str | None:
  """Return a non-empty redundancy reason iff a qualified ``पद-पाठः (यान्त्रिकः - <Śākhā>)`` is
  already fully covered by a canonical ``पद-पाठः`` / ``पदपाठः`` in ``sibling_blocks``.

  Preserves:
  - Śatapatha Brāhmaṇa (``माध्यन्दिन-ब्राह्मणम्``, ``काण्व-ब्राह्मणम्``) blocks used for bhāṣika audits;
  - Any block recording ``व्यत्यस्त-स्वराः`` corrections (``व्यत्यस्त`` in title or ``→`` in body);
  - Unqualified native ``पद-पाठः (यान्त्रिकः)`` blocks;
  - Any śākhā whose reading or pada sequence genuinely differs from every canonical-padapāṭha śākhā in the cluster.
  """
  t = pp_title.strip()
  ym = _YANT_PP_TITLE_RE.match(t)
  if not ym:
    return None
  qual = (ym.group(1) or "").strip()
  if not qual:
    return None
  sh = qual.split(" - ")[0].strip()
  if not sh or sh in _SB_SHAKHA_LABELS:
    return None
  if "व्यत्यस्त" in t or "→" in pp_body:
    return None

  canon_pps = [
    (st.strip(), sb)
    for st, sb in sibling_blocks
    if _CANON_PP_TITLE_RE.match(st.strip()) and "यान्त्रिकः" not in st
  ]
  if not canon_pps:
    return None

  canon_shs = _canonical_padapatha_shakhas(canon_pps, host_shAkha)
  mulas = [
    (st.strip(), sb)
    for st, sb in sibling_blocks
    if st.strip().startswith("मूलम्") and "विस्वर" not in st and "संयुक्तम्" not in st
  ]
  canon_mulas = [
    (mt, mb)
    for mt, mb in mulas
    if (mt == "मूलम्" and host_shAkha in canon_shs) or any(cs in mt for cs in canon_shs)
  ]
  q_mulas = [mb for mt, mb in mulas if sh in mt]

  if q_mulas and canon_mulas:
    qm_fold = _fold_orth_for_pada_redundancy(q_mulas[0])
    if any(qm_fold == _fold_orth_for_pada_redundancy(cm) for _, cm in canon_mulas):
      return "exact_canon_mula"

  yp = _norm_yantrika_padapatha_padas(pp_body)
  if yp:
    yp_joined = "".join(yp)
    for _, cb in canon_pps:
      cp = _norm_canon_padapatha_padas(cb)
      if cp == yp:
        return "same_canon_padas"
      if "".join(cp) == yp_joined:
        return "same_canon_joined"
  if not q_mulas and not yp:
    return "no_mula"
  return None


_SHAKHA_TO_CORPUS_ABBR: dict[str, str] = {
  "शौनकम्": "AV",
  "शाकलम्": "RV",
  "माध्यन्दिनम्": "VS-M",
  "काण्वम्": "VS-K",
  "तैत्तिरीयम्": "TS",
}
_CORPUS_ABBR_TO_SHAKHA: dict[str, str] = {v: k for k, v in _SHAKHA_TO_CORPUS_ABBR.items()}
_DEVA_TO_ASCII_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
_CANON_REF_AV_RE = re.compile(
  r"/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/(\d+)/(\d+)[^/]*/(\d+)[^/]*\.md$"
)
_CANON_REF_RV_RE = re.compile(
  r"/shAkalam/saMhitA/sarvASh_TIkAH/(\d+)/(\d+)[^/]*/(\d+)[^/]*\.md$"
)
_CANON_REF_VS_RE = re.compile(
  r"/vAjasaneyam/(mAdhyandinam|kANvam)/saMhitA/(?:Rk|yajuH)/sarvASh_TIkAH/(\d+)[^/]*/(\d+)[^/]*\.md$"
)
_CANON_REF_TS_RE = re.compile(
  r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/(?:Rk|yajuH|brAhmaNam)/sarvASh_TIkAH/(\d+)[^/]*/(\d+)[^/]*/(\d+)[^/]*/(?:(\d+)[^/]*|[^/]+)\.md$"
)
_CANON_REF_TS_DEEP_RE = re.compile(
  r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/(?:Rk|yajuH|brAhmaNam)/sarvASh_TIkAH/(\d+)[^/]*/(\d+)[^/]*/([^/]+)/([^/]+)/(?:(\d+)[^/]*|[^/]+)\.md$"
)
_CANON_REF_TS_CONTENT_RE = re.compile(
  r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/sarva-prastutiH/(\d+)[^/]*/(\d+)[^/]*/([^/]+)(?:/([^/]+))?\.md$"
)


def _parse_leading_int(text: str) -> int | None:
  m = re.match(r"\s*([0-9०-९]+)", text)
  return int(m.group(1).translate(_DEVA_TO_ASCII_DIGITS)) if m else None


def _extract_canon_ref_from_path(path_str: str, canon_sh: str) -> str | None:
  """Extract a finer canonical mantra/anuvāka ref from a native static or content path."""
  if not path_str or not canon_sh:
    return None
  p = path_str.replace(os.sep, "/")
  if canon_sh == "शौनकम्":
    m = _CANON_REF_AV_RE.search(p)
    if m:
      return f"AV-{int(m.group(1))}.{int(m.group(2))}.{int(m.group(3))}"
  elif canon_sh == "शाकलम्":
    m = _CANON_REF_RV_RE.search(p)
    if m:
      return f"RV-{int(m.group(1))}.{int(m.group(2))}.{int(m.group(3))}"
  elif canon_sh in ("माध्यन्दिनम्", "काण्वम्"):
    m = _CANON_REF_VS_RE.search(p)
    if m:
      kind = "VS-M" if m.group(1) == "mAdhyandinam" else "VS-K"
      if (kind == "VS-M" and canon_sh == "माध्यन्दिनम्") or (kind == "VS-K" and canon_sh == "काण्वम्"):
        return f"{kind}-{int(m.group(2))}.{int(m.group(3))}"
  elif canon_sh == "तैत्तिरीयम्":
    m = _CANON_REF_TS_RE.search(p)
    if m:
      base = f"TS-{int(m.group(1))}.{int(m.group(2))}.{int(m.group(3))}"
      return f"{base}.{int(m.group(4))}" if m.group(4) else base
    md = _CANON_REF_TS_DEEP_RE.search(p)
    if md:
      k, pr = int(md.group(1)), int(md.group(2))
      seg3, seg4, mnum = md.group(3), md.group(4), md.group(5)
      if "ashvamedha" in seg3:
        anuv = _parse_leading_int(seg4)
        if anuv is not None:
          base = f"TS-{k}.{pr}.{anuv}"
          return f"{base}.{int(mnum)}" if mnum else base
      else:
        anuv = _parse_leading_int(seg3)
        if anuv is not None:
          return f"TS-{k}.{pr}.{anuv}"
    mc = _CANON_REF_TS_CONTENT_RE.search(p)
    if mc:
      k, pr = int(mc.group(1)), int(mc.group(2))
      seg3, seg4 = mc.group(3), mc.group(4)
      if seg4 and "ashvamedha" in seg3:
        anuv = _parse_leading_int(seg4)
      else:
        anuv = _parse_leading_int(seg3)
      if anuv is not None:
        return f"TS-{k}.{pr}.{anuv}"
  return None


def _static_path_to_hugo_url(file_path: str) -> tuple[str, str]:
  """Return ``(hugo_base_dir, hugo_url)`` for a ``<base>/<repo>/static/...`` path, else ``("", "")``."""
  if not file_path:
    return "", ""
  p = file_path.replace(os.sep, "/")
  m = re.match(r"^(.+?)/(vedAH(?:_[^/]+)?|devaH|kalpAntaram)/static/(.+)$", p)
  if not m:
    return "", ""
  return m.group(1), f"/{m.group(2)}/{m.group(3)}"


def _canonical_ref_sort_key(ref: str) -> tuple[int, ...]:
  nums = [int(x) for x in re.findall(r"\d+", ref)]
  return tuple(nums) if nums else (999999,)


@functools.lru_cache(maxsize=4)
def build_reverse_canonical_ref_index(
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
) -> dict[tuple[str, str], tuple[str, ...]]:
  """Map ``(static_hugo_url, corpus_abbr)`` -> sorted canonical finer refs (``TS-5.6.1``, ``VS-M-12.56``, ``VS-K-4.34``).

  Scans only top-level ``js_include`` directives (outside nested includes) in canonical
  ``sarva-prastutiH`` content trees so non-host canonical padapāṭhas always resolve to their
  finer location rather than bare corpus names.
  """
  if not hugo_base_dir or not os.path.isdir(hugo_base_dir):
    return {}

  corpus_roots = (
    ("TS", os.path.join(hugo_base_dir, "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/saMhitA/sarva-prastutiH")),
    ("VS-M", os.path.join(hugo_base_dir, "vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH")),
    ("VS-K", os.path.join(hugo_base_dir, "vedAH_yajuH/content/vAjasaneyam/kANvam/saMhitA/sarva-prastutiH")),
  )
  raw_map: dict[tuple[str, str], set[str]] = collections.defaultdict(set)

  for corpus_abbr, croot in corpus_roots:
    if not os.path.isdir(croot):
      continue
    for dp, _, fns in os.walk(croot):
      for fn in sorted(fns):
        if not fn.endswith(".md") or fn == "_index.md":
          continue
        cfp = os.path.join(dp, fn)
        txt = open(cfp, encoding="utf-8", errors="ignore").read()
        if "js_include" not in txt:
          continue
        all_incs = include_seeker.parse_js_includes(txt, recursive=True, require_url=True)
        if corpus_abbr == "TS":
          rel_c = os.path.relpath(cfp, croot).replace(os.sep, "/")
          segs = rel_c.split("/")
          k = _parse_leading_int(segs[0]) if len(segs) >= 1 else None
          pr = _parse_leading_int(segs[1]) if len(segs) >= 2 else None
          anuv = None
          if len(segs) == 3:
            anuv = _parse_leading_int(segs[2])
          elif len(segs) == 4:
            anuv = _parse_leading_int(segs[3] if "ashvamedha" in segs[2] else segs[2])
          if k is not None and pr is not None and anuv is not None:
            ts_ref = f"TS-{k}.{pr}.{anuv}"
            for inc in all_incs:
              if "/sarvASh_TIkAH/" in inc.url or "/sarva-prastutiH/" in inc.url:
                raw_map[(inc.url, "TS")].add(ts_ref)
          continue

        outer_incs = [inc for inc in all_incs if inc.depth == 0]
        headings = [
          (h.start, h.title)
          for h in section_helper.find_headings(txt, skip_js_includes=True, skip_frontmatter=False)
        ]

        h_ptr = 0
        cur_h = ""
        for outer_inc in outer_incs:
          a, b = outer_inc.start, outer_inc.end
          while h_ptr < len(headings) and headings[h_ptr][0] < a:
            cur_h = headings[h_ptr][1]
            h_ptr += 1
          adh = _parse_leading_int(os.path.splitext(fn)[0])
          kand = _parse_leading_int(cur_h)
          if adh is None or kand is None:
            continue
          vs_ref = f"{corpus_abbr}-{adh}.{kand}"
          for inc in all_incs:
            if a <= inc.start < inc.end <= b and ("/sarvASh_TIkAH/" in inc.url or "/sarva-prastutiH/" in inc.url):
              raw_map[(inc.url, corpus_abbr)].add(vs_ref)

  return {k: tuple(sorted(v, key=_canonical_ref_sort_key)) for k, v in raw_map.items()}


def _pick_best_canonical_ref(refs: Sequence[str], canon_pp_body: str = "") -> str:
  """Choose the best canonical ref among multiple occurrences, matching any trailing kaṇḍikā number in ``canon_pp_body``."""
  if not refs:
    return ""
  if len(refs) == 1:
    return refs[0]
  if canon_pp_body:
    m_end = re.search(r"[।॥]\s*([0-9०-९]+)\s*[।॥]?\s*$", canon_pp_body.strip())
    if m_end:
      kand_num = int(m_end.group(1).translate(_DEVA_TO_ASCII_DIGITS))
      for r in refs:
        m_r = re.search(r"-(\d+)\.(\d+)$", r)
        if m_r and int(m_r.group(2)) == kand_num:
          return r
  return refs[0]


def infer_canonical_mantra_ref(
  file_path: str,
  canon_pp_title: str,
  *,
  host_shAkha: str = "",
  canon_pp_body: str = "",
  ref_by_corpus: Mapping[str, str] | None = None,
  hugo_base_dir: str = "",
) -> str:
  """Infer a concise authoritative mantra/anuvāka reference (e.g. ``AV-1.7.7``, ``RV-1.3.9``, ``TS-5.6.1``, ``VS-M-12.56``, ``VS-K-4.34``)."""
  ct = canon_pp_title.strip()
  p = file_path.replace(os.sep, "/") if file_path else ""

  canon_sh = ""
  if ct in ("पदपाठः", "पद-पाठः"):
    if "/atharva/shaunakam/" in p:
      canon_sh = "शौनकम्"
    elif "/shAkalam/" in p:
      canon_sh = "शाकलम्"
    elif "/taittirIyam/" in p:
      canon_sh = "तैत्तिरीयम्"
    elif "/vAjasaneyam/mAdhyandinam/" in p:
      canon_sh = "माध्यन्दिनम्"
    elif "/vAjasaneyam/kANvam/" in p:
      canon_sh = "काण्वम्"
    else:
      canon_sh = host_shAkha
  elif "दयानन्दादि" in ct or "माध्यन्दिन" in ct:
    canon_sh = "माध्यन्दिनम्"
  elif "काण्व" in ct:
    canon_sh = "काण्वम्"
  elif "तैत्तिरीय" in ct:
    canon_sh = "तैत्तिरीयम्"
  elif "शाकल" in ct:
    canon_sh = "शाकलम्"
  elif "शौनक" in ct:
    canon_sh = "शौनकम्"
  elif ct in _CORPUS_ABBR_TO_SHAKHA:
    canon_sh = _CORPUS_ABBR_TO_SHAKHA[ct]

  abbr = _SHAKHA_TO_CORPUS_ABBR.get(canon_sh, "")
  if ref_by_corpus:
    for key in (abbr, canon_sh):
      if key and ref_by_corpus.get(key) and re.search(r"\d", ref_by_corpus[key]):
        return ref_by_corpus[key]

  if p and canon_sh:
    direct = _extract_canon_ref_from_path(p, canon_sh)
    if direct:
      return direct

  if p and abbr:
    inferred_base, static_url = _static_path_to_hugo_url(p)
    base_dir = hugo_base_dir or inferred_base
    if static_url and base_dir:
      rev_idx = build_reverse_canonical_ref_index(base_dir)
      refs = rev_idx.get((static_url, abbr))
      if refs:
        return _pick_best_canonical_ref(refs, canon_pp_body)

  return abbr or ct or "canonical padapāṭha"


def _strict_pada_match_key(w: str) -> str:
  """Strict per-pada normalization preserving inflectional endings (ः/म्/न्/त्) while folding harmless allographs."""
  s = re.sub(r"[\u0951\u0952\u1cd0-\u1cff\u1ce1\-ऽ।॥०-९0-9\s]", "", w)
  s = s.replace("ळ", "ड").replace("ऴ", "ढ").replace("ँ", "ं").replace("ध्द", "द्ध")
  s = re.sub(r"र्([क-ह])्\1", r"र्\1", s)
  s = s.replace("च्छ", "छ")
  return s


def _is_possible_dropped_final_anudatta(raw_tok: str) -> bool:
  """Return True if a classical padapāṭha token has ``॒`` on all syllables except the last and no ``॑``."""
  if "\u0951" in raw_tok or "\u1ce1" in raw_tok or "\u0952" not in raw_tok:
    return False
  from doc_curation.sanskrit.accent.shatapatha_solver import _fast_scan_deva_syllables

  scanned = _fast_scan_deva_syllables(raw_tok.replace("ऽ", "").replace("-", ""))
  if len(scanned) < 2:
    return False
  return all("\u0952" in mks for mks, _ in scanned[:-1]) and ("\u0952" not in scanned[-1][0])


_STANDALONE_PARIGRAHA_MAP: dict[str, str] = {
  "वीति": "वि",
  "समिति": "सम्",
  "प्रेति": "प्र",
  "अन्विति": "अनु॑",
  "अधीति": "अधि॑",
  "अभीति": "अ॒भि",
  "प्रतीति": "प्रति॑",
  "अन्तरिति": "अ॒न्तः",
  "उपेति": "उप॑",
  "उदिति": "उत्",
  "परीति": "परि॑",
  "पुनरिति": "पुनः॑",
  "नीति": "नि",
  "अतीति": "अति॑",
  "अपीति": "अपि॑",
  "परेति": "परा॑",
  "स्विति": "सु",
  "अपेति": "अप॑",
  "निरिति": "निः",
  "अवेति": "अव॑",
}


def _expand_standalone_parigraha_units(body: str) -> str:
  """Normalize standalone TS/VS *parigraha* units (``उदिति॑`` -> ``उत्``, ``परीति॑`` -> ``परि॑``) before extraction."""
  if "ति" not in body:
    return body

  def _repl(m: re.Match) -> str:
    raw = m.group(1)
    bare = re.sub(r"[\u0951\u0952\u1cd0-\u1cff\u1ce1]", "", raw)
    mapped = _STANDALONE_PARIGRAHA_MAP.get(bare)
    if mapped is None:
      return m.group(0)
    # If the original parigraha unit was all-anudātta (e.g. `समिति॒`? rare), preserve anudātta.
    if "\u0952" in raw and "\u0951" not in raw and raw.endswith("\u0952"):
      return re.sub(r"[\u0951\u0952]", "", mapped) + "\u0952"
    return mapped

  return re.sub(r"(?:(?<=^)|(?<=[।॥\s]))([^\s।॥]+?ति[\u0951\u0952]*)(?=\s*[।॥])", _repl, body)


def _parse_canonical_padapatha_us(
  body: str,
  *,
  canon_mula_bare: str = "",
) -> list[tuple[tuple[str, ...] | None, str | None, str, bool, str]]:
  """Parse a classical accented canonical padapāṭha into ``(us_marks, hyph_bare, strict_key, dropped_final_l, raw_tok)``."""
  from doc_curation.sanskrit.accent.samhita_splitter import extract_padapatha_words
  from doc_curation.sanskrit.accent.shatapatha_solver import classical_padapatha_to_us

  words = extract_padapatha_words(_expand_standalone_parigraha_units(body), keep_avagraha=True)
  mula_key_pool = _strict_pada_match_key(canon_mula_bare) if canon_mula_bare else ""
  out: list[tuple[tuple[str, ...] | None, str | None, str, bool, str]] = []
  for w in words:
    if not re.search(r"[\u0905-\u0939]", w):
      continue
    conv = classical_padapatha_to_us(w)
    dropped_l = _is_possible_dropped_final_anudatta(w)
    if conv is None:
      key = _strict_pada_match_key(w)
      if "व" in key and mula_key_pool:
        b_alt = key.replace("व", "ब")
        if b_alt != key and b_alt in mula_key_pool and key not in mula_key_pool:
          key = b_alt
      out.append((None, None, key, dropped_l, w))
      continue
    _, mks, hyph = conv
    base = hyph if hyph else re.sub(r"[\u0951\u0952\u1cd0-\u1cff\u1ce1।॥०-९0-9]", "", w).replace("ऽ", "-")
    base = base.strip("-")
    key = _strict_pada_match_key(base)
    if "व" in key and mula_key_pool:
      b_alt = key.replace("व", "ब")
      if b_alt != key and b_alt in mula_key_pool and key not in mula_key_pool:
        key = b_alt
        if hyph:
          hyph = hyph.replace("व", "ब")
    out.append((tuple(mks), hyph, key, dropped_l, w))
  return out


def _canon_mula_confirms_marks(
  canon_mula_us: str,
  y_bare_key: str,
  expected_mks: tuple[str, ...],
) -> bool:
  """Check that ``canon_mula_us`` contains a word matching ``y_bare_key`` (allowing final visarga/anusvāra sandhi) with ``expected_mks``."""
  if not canon_mula_us or not y_bare_key:
    return False
  from doc_curation.sanskrit.accent.reconciler import syllables_with_marks

  alts = {y_bare_key}
  if y_bare_key.endswith("ः") and len(y_bare_key) >= 2:
    stem = y_bare_key[:-1]
    alts.update({stem + "ो", stem + "स्", stem + "श्", stem + "ष्", stem + "र्", stem})
  elif y_bare_key.endswith("म्") and len(y_bare_key) >= 2:
    stem = y_bare_key[:-2]
    alts.update({stem + "ं", stem + "न्", stem + "ञ्", stem + "ङ्"})

  for tok in re.split(r"[\s।॥,;]+", canon_mula_us):
    if not tok:
      continue
    tk = _strict_pada_match_key(tok)
    if tk in alts:
      _, mks = syllables_with_marks(tok)
      if tuple(mks) == expected_mks:
        return True
  return False


def _canon_mula_contradicts_anudatta(canon_mula_us: str, y_bare_key: str) -> bool:
  """Return True if ``canon_mula_us`` explicitly accents a standalone word matching ``y_bare_key``."""
  if not canon_mula_us or not y_bare_key:
    return False
  from doc_curation.sanskrit.accent.reconciler import syllables_with_marks

  alts = {y_bare_key}
  if y_bare_key.endswith("ः") and len(y_bare_key) >= 2:
    stem = y_bare_key[:-1]
    alts.update({stem + "ो", stem + "स्", stem + "श्", stem + "ष्", stem + "र्", stem})
  elif y_bare_key.endswith("म्") and len(y_bare_key) >= 2:
    stem = y_bare_key[:-2]
    alts.update({stem + "ं", stem + "न्", stem + "ञ्", stem + "ङ्"})

  saw_unacc = False
  saw_acc = False
  for tok in re.split(r"[\s।॥,;]+", canon_mula_us):
    if not tok:
      continue
    if _strict_pada_match_key(tok) in alts:
      _, mks = syllables_with_marks(tok)
      if any(m != "" for m in mks):
        saw_acc = True
      else:
        saw_unacc = True
  return saw_acc and not saw_unacc


def compact_variant_mechanical_padapatha(
  pp_title: str,
  pp_body: str,
  sibling_blocks: Sequence[tuple[str, str]],
  *,
  file_path: str = "",
  host_shAkha: str = "",
  ref_by_corpus: Mapping[str, str] | None = None,
  hugo_base_dir: str = "",
  min_match_ratio: float = 0.50,
  min_copied_padas: int = 2,
  recompact: bool = False,
) -> tuple[str, dict[str, object] | None]:
  """Compact a variant ``पद-पाठः (यान्त्रिकः - <Śākhā>...)`` by copying non-differing padas from an
  authoritative canonical padapāṭha in ``sibling_blocks`` with a leading note
  ``(Non-differing pada-s from the almost identical <REF>)``.

  Also applies to ``व्यत्यस्त-स्वराः`` blocks carrying ``→`` arrows: arrow lines and ``+++`` feedback
  lines are preserved intact with full provenance, while non-differing non-arrow padas are copied bare.
  Differing padas retain their full mechanical provenance ``(...)``.
  Returns ``(new_body, info_dict_or_None)``.
  """
  from indic_transliteration.sanscript.schemes.brahmic import accent

  from doc_curation.sanskrit.accent.reconciler import (
    INHERITED_PADAPATHA_NOTE_RE,
    US_SVARITA,
    US_UDATTA,
    apply_marks_to_token,
    get_inherited_padapatha_source,
    parse_padapatha_items,
    syllables_with_marks,
  )
  from doc_curation.sanskrit.accent.validator import VALID_ANUDATTA_RULE_TAGS

  t = pp_title.strip()
  ym = _YANT_PP_TITLE_RE.match(t)
  if not ym:
    return pp_body, None
  qual = (ym.group(1) or "").strip()
  if not qual:
    return pp_body, None
  sh = qual.split(" - ")[0].strip()
  if not sh or sh in _SB_SHAKHA_LABELS:
    return pp_body, None
  existing_inh = get_inherited_padapatha_source(pp_body)
  if existing_inh is not None and not recompact:
    return pp_body, None

  bullet_lines = [ln.strip() for ln in pp_body.splitlines() if ln.strip().startswith("- ")]
  if not bullet_lines:
    return pp_body, None
  non_bullet_lines = [
    ln.strip()
    for ln in pp_body.splitlines()
    if ln.strip()
    and not ln.strip().startswith("- ")
    and not (recompact and existing_inh is not None and INHERITED_PADAPATHA_NOTE_RE.match(ln.strip()))
  ]
  if non_bullet_lines:
    return pp_body, None

  parse_prefix = f"(Non-differing pada-s from the almost identical {existing_inh})\n" if existing_inh else ""
  parsed_bullets = [parse_padapatha_items(f"{parse_prefix}{ln}") for ln in bullet_lines]
  if any(not its for its in parsed_bullets):
    return pp_body, None
  y_items = [its[0] for its in parsed_bullets]
  y_keys = [_strict_pada_match_key(it.ref) for it in y_items]

  canon_pps = [
    (st.strip(), sb)
    for st, sb in sibling_blocks
    if _CANON_PP_TITLE_RE.match(st.strip())
    and "यान्त्रिकः" not in st
    and "एकाग्निकाण्ड" not in st
    and "आरण्यक" not in st
    and ("\u0951" in sb or "\u0952" in sb)
  ]
  if not canon_pps:
    return pp_body, None

  mulas = [
    (st.strip(), sb)
    for st, sb in sibling_blocks
    if st.strip().startswith("मूलम्") and "विस्वर" not in st and "संयुक्तम्" not in st
  ]
  q_mulas = [mb for mt, mb in mulas if sh in mt]
  mula_has_accents = bool(
    q_mulas and any(c in q_mulas[0] for c in ("\u0951", "\u0952", US_UDATTA, US_SVARITA))
  )
  q_mula_plain = accent.strip_accents(q_mulas[0]) if q_mulas else ""

  best_cand = None
  for ct, cb in canon_pps:
    c_shs = _canonical_padapatha_shakhas([(ct, cb)], host_shAkha)
    c_mulas = [
      mb
      for mt, mb in mulas
      if (mt == "मूलम्" and host_shAkha in c_shs) or any(cs in mt for cs in c_shs)
    ]
    c_mula_raw = c_mulas[0] if c_mulas else ""
    c_mula_bare = accent.strip_accents(c_mula_raw) if c_mula_raw else ""
    c_entries = _parse_canonical_padapatha_us(cb, canon_mula_bare=c_mula_bare)
    if not c_entries:
      continue
    c_keys = [e[2] for e in c_entries]
    sm = difflib.SequenceMatcher(None, c_keys, y_keys, autojunk=False)
    ratio = sm.ratio()
    is_host_pp = ct in ("पदपाठः", "पद-पाठः")
    score = (ratio, 1 if is_host_pp else 0)
    if best_cand is None or score > best_cand[0]:
      best_cand = (score, ratio, ct, cb, c_entries, sm.get_opcodes(), c_mula_raw)

  if best_cand is None or best_cand[1] < min_match_ratio:
    return pp_body, None

  _, best_ratio, best_ct, best_cb, c_entries, opcodes, c_mula_raw = best_cand
  c_mula_us = accent.to_US_accents(c_mula_raw, pauses=r"[।॥,;]+") if c_mula_raw else ""

  aligned_map: dict[int, int] = {}
  for tag, i1, i2, j1, j2 in opcodes:
    if tag == "equal":
      for ci, yi in zip(range(i1, i2), range(j1, j2)):
        aligned_map[yi] = ci

  out_lines: list[str] = []
  copied_count = 0
  accent_overrides: list[tuple[str, str]] = []
  for yi, (raw_ln, it) in enumerate(zip(bullet_lines, y_items)):
    if it.vyat or "→" in raw_ln or "+++" in raw_ln:
      out_lines.append(raw_ln)
      continue
    ci = aligned_map.get(yi)
    if ci is None:
      out_lines.append(raw_ln)
      continue
    c_mks, c_hyph, _, c_dropped_l, _ = c_entries[ci]
    _, y_mks_list = syllables_with_marks(it.ref)
    y_mks = tuple(y_mks_list)
    y_key = y_keys[yi]

    chosen_mks: tuple[str, ...] | None = None
    if c_mks is not None and len(c_mks) == len(y_mks):
      if y_mks == c_mks:
        chosen_mks = c_mks
      elif c_dropped_l and all(m == "" for m in y_mks):
        has_valid_anud = any(tag in it.prov for tag in VALID_ANUDATTA_RULE_TAGS)
        if has_valid_anud or _canon_mula_confirms_marks(c_mula_us, y_key, y_mks):
          chosen_mks = y_mks
      elif not mula_has_accents:
        if all(m == "" for m in c_mks) and any(m != "" for m in y_mks):
          at_variant_start = yi == 0 or (
            bool(q_mula_plain)
            and bool(y_key)
            and bool(re.search(rf"(?:^|[।॥\n]\s*){re.escape(y_key[:min(len(y_key), 4)])}", _strict_pada_match_key(q_mula_plain)))
            and (yi - 1 not in aligned_map)
          )
          if not at_variant_start and not _canon_mula_contradicts_anudatta(c_mula_us, y_key):
            chosen_mks = c_mks
        elif (
          all(m == "" for m in y_mks)
          and sum(1 for m in c_mks if m) == 1
          and not any(tag in it.prov for tag in VALID_ANUDATTA_RULE_TAGS)
        ):
          if not c_mula_us or _canon_mula_confirms_marks(c_mula_us, y_key, c_mks):
            chosen_mks = c_mks
    elif c_mks is None and _canon_mula_confirms_marks(c_mula_us, y_key, y_mks):
      chosen_mks = y_mks

    if chosen_mks is None:
      out_lines.append(raw_ln)
      continue

    y_base = accent.strip_accents(it.ref)
    if c_hyph and "-" in c_hyph and "-" not in y_base and _strict_pada_match_key(c_hyph) == _strict_pada_match_key(y_base):
      if c_hyph.replace("-", "") == y_base:
        y_base = c_hyph
    try:
      copied_tok = apply_marks_to_token(y_base, chosen_mks)
    except Exception:
      out_lines.append(raw_ln)
      continue
    if chosen_mks != y_mks:
      accent_overrides.append((it.ref, copied_tok))
    out_lines.append(f"- {copied_tok}")
    copied_count += 1

  if copied_count < min_copied_padas or (copied_count / len(bullet_lines)) < min_match_ratio:
    return pp_body, None

  ref_label = infer_canonical_mantra_ref(
    file_path,
    best_ct,
    host_shAkha=host_shAkha,
    canon_pp_body=best_cb,
    ref_by_corpus=ref_by_corpus,
    hugo_base_dir=hugo_base_dir,
  )
  header_note = f"(Non-differing pada-s from the almost identical {ref_label})"
  new_body = f"{header_note}\n\n" + "\n".join(out_lines)
  return new_body, {
    "ref": ref_label,
    "canon_title": best_ct,
    "copied": copied_count,
    "total": len(bullet_lines),
    "differing": len(bullet_lines) - copied_count,
    "ratio": round(best_ratio, 3),
    "accent_overrides": accent_overrides,
  }


def compact_variant_mechanical_padapathas(
  markdown_text: str,
  *,
  file_path: str = "",
  host_shAkha: str = "",
  ref_by_corpus: Mapping[str, str] | None = None,
  hugo_base_dir: str = "",
  skip_js_includes: bool = True,
  min_match_ratio: float = 0.50,
  min_copied_padas: int = 2,
  recompact: bool = False,
) -> tuple[str, list[tuple[str, dict[str, object]]]]:
  """Rewrite near-identical ``पद-पाठः (यान्त्रिकः - <Śākhā>...)`` blocks in a Markdown document
  to copy non-differing padas from the sibling authoritative canonical padapāṭha.

  Works on standalone static ``sarvASh_TIkAH/`` files and inline ``सर्वाष् टीकाः`` wrappers
  (leaving ``js_include`` spans untouched), including ``व्यत्यस्त-स्वराः`` blocks carrying ``→`` arrows.
  Returns ``(updated_text, [(title, info_dict), ...])``.
  """
  if "यान्त्रिकः" not in markdown_text:
    return markdown_text, []
  if "पदपाठः" not in markdown_text and "पद-पाठः" not in markdown_text:
    return markdown_text, []

  compacted: list[tuple[str, dict[str, object]]] = []

  def _compact_chunk_body(body_text: str) -> str:
    chunks = _split_top_level_chunks(body_text)
    if not chunks:
      return body_text
    has_wrapper = any(k == "details" and d[0].strip() == "सर्वाष् टीकाः" for k, d in chunks)  # type: ignore[index]
    if has_wrapper:
      out_parts: list[str] = []
      changed_any = False
      for k, d in chunks:
        if k == "details" and d[0].strip() == "सर्वाष् टीकाः":  # type: ignore[index]
          inner_old = d[1]  # type: ignore[index]
          inner_new = _compact_chunk_body(inner_old)
          if inner_new != inner_old:
            changed_any = True
          out_parts.append(format_details_block("सर्वाष् टीकाः", inner_new))
        elif k == "details":
          out_parts.append(format_details_block(d[0], d[1]))  # type: ignore[index]
        else:
          out_parts.append(d[1].strip())  # type: ignore[index]
      if not changed_any:
        return body_text
      return "\n\n".join(out_parts).strip()

    sibling_blocks = [(d[0], d[1]) for k, d in chunks if k == "details"]  # type: ignore[index]
    out_parts = []
    changed = False
    for k, d in chunks:
      if k == "details":
        ttl, inner = d  # type: ignore[misc]
        new_inner, info = compact_variant_mechanical_padapatha(
          ttl,
          inner,
          sibling_blocks,
          file_path=file_path,
          host_shAkha=host_shAkha,
          ref_by_corpus=ref_by_corpus,
          hugo_base_dir=hugo_base_dir,
          min_match_ratio=min_match_ratio,
          min_copied_padas=min_copied_padas,
          recompact=recompact,
        )
        if info is not None and new_inner != inner:
          compacted.append((ttl.strip(), info))
          changed = True
          out_parts.append(format_details_block(ttl, new_inner))
          continue
        out_parts.append(format_details_block(ttl, inner))
      else:
        out_parts.append(d[1].strip())  # type: ignore[index]
    if not changed:
      return body_text
    return "\n\n".join(out_parts).strip()

  fm, body = split_frontmatter_verbatim(markdown_text)
  if skip_js_includes and "js_include" in body and "सर्वाष् टीकाः" in body:
    from doc_curation.sanskrit.accent.reconciler import transform_outside_includes

    new_body = transform_outside_includes(
      body, lambda seg: _rewrite_inline_sarva_wrappers(seg, _compact_chunk_body)
    )
    if not compacted:
      return markdown_text, []
    return f"{fm}{new_body}", compacted

  new_body = _compact_chunk_body(body)
  if not compacted:
    return markdown_text, []
  trailing = "\n" if markdown_text.endswith("\n") else ""
  if fm:
    return f"{fm.rstrip()}\n\n{new_body}{trailing}", compacted
  return f"{new_body}{trailing}", compacted


_SPLIT_UPASARGAS = frozenset({
  "प्र", "परा", "अप", "सम्", "अनु", "अव", "निस्", "निर्", "निः",
  "दुस्", "दुर्", "दुः", "वि", "आ", "नि", "अधि", "अपि", "अति",
  "सु", "उत्", "उद्", "अभि", "प्रति", "परि", "उप", "अच्छ", "अच्छा",
})


def _infer_host_shakha_from_path(path_str: str) -> str:
  p = path_str.replace(os.sep, "/") if path_str else ""
  if "/shAkalam/" in p:
    return "शाकलम्"
  if "/atharva/shaunakam/" in p:
    return "शौनकम्"
  if "/taittirIyam/" in p and "/AraNyakam/" not in p and "/brAhmaNam/" not in p and "/kAThakam/" not in p:
    return "तैत्तिरीयम्"
  if "/vAjasaneyam/mAdhyandinam/saMhitA/" in p:
    return "माध्यन्दिनम्"
  if "/vAjasaneyam/kANvam/saMhitA/" in p:
    return "काण्वम्"
  return ""


def _iter_sibling_block_groups(markdown_text: str, *, skip_js_includes: bool = True) -> list[list[tuple[str, str]]]:
  """Collect sibling ``(title, body)`` block groups per ``सर्वाष् टीकाः`` wrapper or top-level document."""
  groups: list[list[tuple[str, str]]] = []

  def _walk(body_text: str) -> None:
    chunks = _split_top_level_chunks(body_text)
    if not chunks:
      return
    has_wrapper = any(k == "details" and d[0].strip() == "सर्वाष् टीकाः" for k, d in chunks)  # type: ignore[index]
    if has_wrapper:
      for k, d in chunks:
        if k == "details" and d[0].strip() == "सर्वाष् टीकाः":  # type: ignore[index]
          _walk(d[1])  # type: ignore[index]
      return
    siblings = [(d[0].strip(), d[1]) for k, d in chunks if k == "details"]  # type: ignore[index]
    if siblings:
      groups.append(siblings)

  _, body = split_frontmatter_verbatim(markdown_text)
  if skip_js_includes and "js_include" in body:
    from doc_curation.sanskrit.accent.reconciler import find_js_include_spans

    spans = find_js_include_spans(body)
    cur = 0
    outside_parts: list[str] = []
    for a, b in spans:
      outside_parts.append(body[cur:a])
      cur = b
    outside_parts.append(body[cur:])
    body_outside = "".join(outside_parts)
    if "यान्त्रिकः" not in body_outside or ("पदपाठः" not in body_outside and "पद-पाठः" not in body_outside):
      return groups
    if "सर्वाष् टीकाः" in body_outside:
      for blk in details_common.parse_details(
        body_outside, skip_js_includes=False, recursive=False, require_summary=True
      ):
        if blk.title == "सर्वाष् टीकाः":
          _walk(blk.body)
    else:
      _walk(body_outside)
  else:
    _walk(body)
  return groups


def find_uncompacted_variant_padapathas(
  markdown_text: str,
  *,
  file_path: str = "",
  host_shAkha: str = "",
  summary_include_substring: str | None = None,
  skip_js_includes: bool = True,
) -> list[tuple[str, str, dict[str, object]]]:
  """Find qualified non-ŚB ``पद-पाठः (यान्त्रिकः - <Śākhā>...)`` blocks that can be pruned or compacted
  against a sibling authoritative canonical padapāṭha.

  Returns ``[(title, action, info_dict), ...]`` where ``action`` is ``'prune'`` or ``'compact'``.
  """
  if "यान्त्रिकः" not in markdown_text:
    return []
  if "पदपाठः" not in markdown_text and "पद-पाठः" not in markdown_text:
    return []
  from doc_curation.sanskrit.accent.reconciler import get_inherited_padapatha_source

  h_sh = host_shAkha or _infer_host_shakha_from_path(file_path)
  out: list[tuple[str, str, dict[str, object]]] = []
  for siblings in _iter_sibling_block_groups(markdown_text, skip_js_includes=skip_js_includes):
    for ttl, inner in siblings:
      if summary_include_substring and summary_include_substring not in ttl:
        continue
      if get_inherited_padapatha_source(inner) is not None:
        continue
      reason = is_redundant_mechanical_padapatha(ttl, inner, siblings, host_shAkha=h_sh)
      if reason is not None:
        out.append((ttl, "prune", {"reason": reason}))
        continue
      new_inner, info = compact_variant_mechanical_padapatha(
        ttl,
        inner,
        siblings,
        file_path=file_path,
        host_shAkha=h_sh,
      )
      if info is not None and new_inner != inner:
        out.append((ttl, "compact", info))
  return out


def _fold_sandhi_boundary_key(s: str) -> str:
  """Fold Devanagari vowel/virama/nasal boundaries to detect equal-count sandhi boundary shifts
  (e.g. ``छायाम् + ऋतम्`` vs ``छाया + अमृतम्``, ``रथे + अना`` vs ``रथेन + आ``, ``ऋत + स्यात्`` vs ``ऋतस्य + आत्``).
  """
  t = re.sub(r"[ःंँऽ\-]", "", s)
  for ind, matra in (
    ("अ", ""), ("आ", "ा"), ("इ", "ि"), ("ई", "ी"), ("उ", "ु"), ("ऊ", "ू"),
    ("ऋ", "ृ"), ("ए", "े"), ("ऐ", "ै"), ("ओ", "ो"), ("औ", "ौ"),
  ):
    t = t.replace("्" + ind, matra)
  t = (
    t.replace("आ", "अ").replace("ा", "")
    .replace("ई", "इ").replace("ी", "ि")
    .replace("ऊ", "उ").replace("ू", "ु")
    .replace("अ", "")
  )
  return t


def find_canon_padapatha_split_mismatches_in_markdown(
  markdown_text: str,
  *,
  summary_include_substring: str | None = None,
  skip_js_includes: bool = True,
  min_match_ratio: float = 0.45,
) -> list[dict[str, object]]:
  """Detect non-benign pada-split mismatches between a variant ``पद-पाठः (यान्त्रिकः - <Śākhā>...)``
  and a near-identical sibling authoritative canonical ``पद-पाठः`` / ``पदपाठः``.
  """
  if "यान्त्रिकः" not in markdown_text:
    return []
  if "पदपाठः" not in markdown_text and "पद-पाठः" not in markdown_text:
    return []

  from indic_transliteration.sanscript.schemes.brahmic import accent

  from doc_curation.sanskrit.accent.reconciler import (
    get_inherited_padapatha_source,
    parse_padapatha_items,
  )

  mismatches: list[dict[str, object]] = []
  for siblings in _iter_sibling_block_groups(markdown_text, skip_js_includes=skip_js_includes):
    canon_pps = [
      (st, sb)
      for st, sb in siblings
      if _CANON_PP_TITLE_RE.match(st)
      and "यान्त्रिकः" not in st
      and "एकाग्निकाण्ड" not in st
      and "आरण्यक" not in st
      and ("\u0951" in sb or "\u0952" in sb)
    ]
    if not canon_pps:
      continue
    for ttl, inner in siblings:
      if summary_include_substring and summary_include_substring not in ttl:
        continue
      ym = _YANT_PP_TITLE_RE.match(ttl)
      if not ym:
        continue
      qual = (ym.group(1) or "").strip()
      if not qual:
        continue
      sh = qual.split(" - ")[0].strip()
      if not sh or sh in _SB_SHAKHA_LABELS:
        continue
      blines = [ln.strip() for ln in inner.splitlines() if ln.strip().startswith("- ")]
      if not blines:
        continue
      inh_src = get_inherited_padapatha_source(inner)
      prefix = f"(Non-differing pada-s from the almost identical {inh_src})\n" if inh_src else ""
      parsed = [parse_padapatha_items(f"{prefix}{ln}") for ln in blines]
      if any(not its for its in parsed):
        continue
      y_items = [its[0] for its in parsed]
      y_keys = [_strict_pada_match_key(it.ref) for it in y_items]

      best = None
      for ct, cb in canon_pps:
        ce = _parse_canonical_padapatha_us(cb)
        if not ce:
          continue
        ck = [e[2] for e in ce]
        sm = difflib.SequenceMatcher(None, ck, y_keys, autojunk=False)
        if best is None or sm.ratio() > best[0]:
          best = (sm.ratio(), ct, ce, sm.get_opcodes())
      if not best or best[0] < min_match_ratio:
        continue

      ratio, ct, ce, opcodes = best
      for tag, i1, i2, j1, j2 in opcodes:
        if tag != "replace":
          continue
        nc, ny = i2 - i1, j2 - j1
        c_seg = [ce[k][4] for k in range(i1, i2)]
        y_seg_lines = [blines[k] for k in range(j1, j2)]
        y_seg_items = [y_items[k] for k in range(j1, j2)]
        c_join = "".join(ce[k][2] for k in range(i1, i2))
        y_join = "".join(y_keys[k] for k in range(j1, j2))
        if not c_join or not y_join:
          continue

        has_arrow = any(it.vyat or "→" in ln for it, ln in zip(y_seg_items, y_seg_lines))
        if nc == ny:
          if nc < 2:
            continue
          if not has_arrow and any(
            "प्रादिसमास" in (it.prov or "")
            or "भिन्नपदम्" in (it.prov or "")
            or bool(re.search(r"\*(?:RV|AV|TS|VS-[MK])-\d", it.prov or ""))
            for it in y_seg_items
          ):
            continue
          c_f = _fold_sandhi_boundary_key(c_join)
          y_f = _fold_sandhi_boundary_key(y_join)
          if not c_f or not y_f:
            continue
          fold_sim = difflib.SequenceMatcher(None, c_f, y_f, autojunk=False).ratio()
          if fold_sim < 0.88:
            continue
          c_ks = [ce[k][2] for k in range(i1, i2)]
          y_ks = [y_keys[k] for k in range(j1, j2)]
          c_fs = [_fold_sandhi_boundary_key(a) for a in c_ks]
          y_fs = [_fold_sandhi_boundary_key(b) for b in y_ks]
          len_diffs = [len(fb) - len(fa) for fa, fb in zip(c_fs, y_fs)]
          if not (any(d > 0 for d in len_diffs) and any(d < 0 for d in len_diffs)):
            continue
          indiv_close = all(
            difflib.SequenceMatcher(None, fa, fb, autojunk=False).ratio() >= 0.72
            for fa, fb in zip(c_fs, y_fs)
          )
          if indiv_close:
            continue
          mismatches.append({
            "title": ttl,
            "canon_title": ct,
            "ratio": round(ratio, 3),
            "canon_padas": c_seg,
            "yantrika_padas": [it.ref for it in y_seg_items],
            "yantrika_lines": y_seg_lines,
            "has_arrow": has_arrow,
            "exact_join": c_join == y_join,
            "join_sim": round(fold_sim, 3),
          })
          continue

        # Benign conventions (single or adjacent multi-token windows):
        if ny > nc:
          # Check whether every canonical token in c_seg decomposes strictly via benign
          # `इव`, `वीप्सा`, `पा॰ ८.१.७१`, or main-clause `ऽ`/`-` `upasarga(s) + पा॰ ८.१.२८ verb` splits.
          yi_ptr = 0
          all_benign = True
          for ci_tok in c_seg:
            c_plain = accent.strip_accents(ci_tok)
            c_k = _strict_pada_match_key(c_plain)
            matched_step = False
            if yi_ptr + 2 <= ny:
              y0_k = _strict_pada_match_key(accent.strip_accents(y_seg_items[yi_ptr].ref))
              y1_k = _strict_pada_match_key(accent.strip_accents(y_seg_items[yi_ptr + 1].ref))
              if y0_k + y1_k == c_k:
                if y1_k == "इव" and c_plain.endswith("इव") and not (
                  y_seg_items[yi_ptr + 1].vyat or "→" in y_seg_lines[yi_ptr + 1]
                ):
                  yi_ptr += 2
                  matched_step = True
                elif not has_arrow and y0_k == y1_k and ("ऽ" in c_plain or "-" in c_plain):
                  yi_ptr += 2
                  matched_step = True
                elif not has_arrow and ("ऽ" in c_plain or "-" in c_plain) and y0_k in _SPLIT_UPASARGAS and (
                  "८.१.७१" in (y_seg_items[yi_ptr].prov or "")
                  or "८.१.२८" in (y_seg_items[yi_ptr + 1].prov or "")
                ):
                  yi_ptr += 2
                  matched_step = True
            if not matched_step and not has_arrow and yi_ptr + 3 <= ny and ("ऽ" in c_plain or "-" in c_plain):
              y0_k = _strict_pada_match_key(accent.strip_accents(y_seg_items[yi_ptr].ref))
              y1_k = _strict_pada_match_key(accent.strip_accents(y_seg_items[yi_ptr + 1].ref))
              y2_k = _strict_pada_match_key(accent.strip_accents(y_seg_items[yi_ptr + 2].ref))
              if y0_k + y1_k + y2_k == c_k and y0_k in _SPLIT_UPASARGAS and y1_k in _SPLIT_UPASARGAS and (
                "८.१.२८" in (y_seg_items[yi_ptr + 2].prov or "")
                or ("८.१.७१" in (y_seg_items[yi_ptr].prov or "") and "८.१.७१" in (y_seg_items[yi_ptr + 1].prov or ""))
              ):
                yi_ptr += 3
                matched_step = True
            if not matched_step:
              all_benign = False
              break
          if all_benign and yi_ptr == ny:
            continue

        if not has_arrow and any(
          "प्रादिसमास" in (it.prov or "")
          or "भिन्नपदम्" in (it.prov or "")
          or bool(re.search(r"\*(?:RV|AV|TS|VS-[MK])-\d", it.prov or ""))
          for it in y_seg_items
        ):
          continue

        if nc == 2 and ny == 1 and "-" in y_seg_items[0].ref:
          c1_k = ce[i1 + 1][2]
          y_rhs_k = _strict_pada_match_key(accent.strip_accents(y_seg_items[0].ref.split("-", 1)[1]))
          if c1_k and y_rhs_k and difflib.SequenceMatcher(None, c1_k, y_rhs_k, autojunk=False).ratio() < 0.5:
            continue

        exact_join = c_join == y_join
        c_sandhi = c_join.replace("आइ", "ए").replace("आउ", "ओ").replace("अइ", "ए").replace("अउ", "ओ").replace("आअ", "आ")
        join_sim = 1.0 if exact_join else max(
          difflib.SequenceMatcher(None, c_join, y_join, autojunk=False).ratio(),
          difflib.SequenceMatcher(None, c_sandhi, y_join, autojunk=False).ratio(),
        )
        if not (exact_join or (has_arrow and join_sim >= 0.72)):
          continue
        mismatches.append({
          "title": ttl,
          "canon_title": ct,
          "ratio": round(ratio, 3),
          "canon_padas": c_seg,
          "yantrika_padas": [it.ref for it in y_seg_items],
          "yantrika_lines": y_seg_lines,
          "has_arrow": has_arrow,
          "exact_join": exact_join,
          "join_sim": round(join_sim, 3),
        })
  return mismatches


_BARE_INHERITED_NOTE_RE = re.compile(
  r"(\(Non-differing pada-s from the almost identical )([A-Za-z-]+)(\))"
)


def upgrade_bare_inherited_padapatha_refs(
  markdown_text: str,
  *,
  file_path: str = "",
  host_shAkha: str = "",
  ref_by_corpus: Mapping[str, str] | None = None,
  hugo_base_dir: str = "",
  skip_js_includes: bool = True,
) -> tuple[str, list[tuple[str, str]]]:
  """Replace bare corpus-only ``(Non-differing pada-s from the almost identical TS|VS-M|VS-K)`` notes
  outside ``js_include`` spans with their finer canonical location (e.g. ``TS-5.6.1``, ``VS-M-12.56``, ``VS-K-4.34``).
  """
  if "Non-differing pada-s from the almost identical " not in markdown_text:
    return markdown_text, []
  if not _BARE_INHERITED_NOTE_RE.search(markdown_text):
    return markdown_text, []

  from doc_curation.sanskrit.accent.reconciler import transform_outside_includes

  changes: list[tuple[str, str]] = []

  def _find_sibling_canon_body(seg: str, abbr: str) -> str:
    sh = _CORPUS_ABBR_TO_SHAKHA.get(abbr, "")
    if not sh:
      return ""
    for blk in details_common.parse_details(seg, skip_js_includes=False, recursive=True, require_summary=True):
      st = blk.title
      if not _CANON_PP_TITLE_RE.match(st) or "यान्त्रिकः" in st:
        continue
      if sh in _canonical_padapatha_shakhas([(st, blk.body_raw)], host_shAkha):
        return blk.body_raw
    return ""

  def _upgrade_seg(seg: str) -> str:
    if not _BARE_INHERITED_NOTE_RE.search(seg):
      return seg

    def _repl(m: re.Match) -> str:
      bare_ref = m.group(2)
      canon_body = _find_sibling_canon_body(seg, bare_ref)
      finer = infer_canonical_mantra_ref(
        file_path,
        bare_ref,
        host_shAkha=host_shAkha,
        canon_pp_body=canon_body,
        ref_by_corpus=ref_by_corpus,
        hugo_base_dir=hugo_base_dir,
      )
      if finer != bare_ref and re.search(r"\d", finer):
        changes.append((bare_ref, finer))
        return f"{m.group(1)}{finer}{m.group(3)}"
      return m.group(0)

    return _BARE_INHERITED_NOTE_RE.sub(_repl, seg)

  out = transform_outside_includes(markdown_text, _upgrade_seg) if skip_js_includes else _upgrade_seg(markdown_text)
  return out, changes


def prune_redundant_mechanical_padapathas(
  markdown_text: str,
  *,
  host_shAkha: str = "",
  skip_js_includes: bool = True,
) -> tuple[str, list[tuple[str, str]]]:
  """Remove redundant ``पद-पाठः (यान्त्रिकः - <Śākhā>)`` blocks already covered by canonical padapāṭha.

  Works both on standalone static ``sarvASh_TIkAH/`` files and on ``content/`` files containing
  inline ``<details><summary>सर्वाष् टीकाः</summary>`` wrappers (leaving ``js_include`` spans untouched).
  Returns ``(updated_text, [(removed_title, reason), ...])``.
  """
  if "यान्त्रिकः" not in markdown_text:
    return markdown_text, []

  removed: list[tuple[str, str]] = []

  def _prune_chunk_body(body_text: str) -> str:
    chunks = _split_top_level_chunks(body_text)
    if not chunks:
      return body_text
    # If this chunk contains wrapper `<details><summary>सर्वाष् टीकाः</summary>`, recurse into each wrapper.
    has_wrapper = any(k == "details" and d[0].strip() == "सर्वाष् टीकाः" for k, d in chunks)  # type: ignore[index]
    if has_wrapper:
      out_parts: list[str] = []
      changed_any = False
      for k, d in chunks:
        if k == "details" and d[0].strip() == "सर्वाष् टीकाः":  # type: ignore[index]
          inner_old = d[1]  # type: ignore[index]
          inner_new = _prune_chunk_body(inner_old)
          if inner_new != inner_old:
            changed_any = True
          out_parts.append(format_details_block("सर्वाष् टीकाः", inner_new))
        elif k == "details":
          out_parts.append(format_details_block(d[0], d[1]))  # type: ignore[index]
        else:
          out_parts.append(d[1].strip())  # type: ignore[index]
      if not changed_any:
        return body_text
      return "\n\n".join(out_parts).strip()

    sibling_blocks = [(d[0], d[1]) for k, d in chunks if k == "details"]  # type: ignore[index]
    kept_parts: list[str] = []
    changed = False
    for k, d in chunks:
      if k == "details":
        ttl, inner = d  # type: ignore[misc]
        reason = is_redundant_mechanical_padapatha(ttl, inner, sibling_blocks, host_shAkha=host_shAkha)
        if reason is not None:
          removed.append((ttl.strip(), reason))
          changed = True
          continue
        kept_parts.append(format_details_block(ttl, inner))
      else:
        kept_parts.append(d[1].strip())  # type: ignore[index]
    if not changed:
      return body_text
    return "\n\n".join(kept_parts).strip()

  fm, body = split_frontmatter_verbatim(markdown_text)
  if skip_js_includes and "js_include" in body and "सर्वाष् टीकाः" in body:
    from doc_curation.sanskrit.accent.reconciler import transform_outside_includes

    new_body = transform_outside_includes(
      body, lambda seg: _rewrite_inline_sarva_wrappers(seg, _prune_chunk_body)
    )
    if not removed:
      return markdown_text, []
    return f"{fm}{new_body}", removed

  new_body = _prune_chunk_body(body)
  if not removed:
    return markdown_text, []
  trailing = "\n" if markdown_text.endswith("\n") else ""
  if fm:
    return f"{fm.rstrip()}\n\n{new_body}{trailing}", removed
  return f"{new_body}{trailing}", removed


def merge_tika_additions(
  target_sarva_text: str,
  target_spec: VedaCorpusSpec,
  additions: Sequence[tuple[VedaCorpusSpec, bool, Sequence[tuple[str, str]], str]],
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  target_path: str = "",
) -> str:
  """Merge commentary blocks from one or more downstream corpora into a `sarvASh_TIkAH` file."""
  fm, body = split_frontmatter_verbatim(target_sarva_text)
  chunks = _split_top_level_chunks(body)
  has_variant = any(not is_ex for _, is_ex, _, _ in additions)
  base_blocks = _normalize_target_blocks(chunks, target_spec, has_variant=has_variant)

  existing_by_title: dict[str, list[str]] = {}
  for kind, ttl, inner in base_blocks:
    if kind == "details":
      existing_by_title.setdefault(ttl, []).append(inner)

  new_by_title: dict[str, list[str]] = {}
  ref_by_corpus: dict[str, str] = {}
  for src_spec, _, _, src_fp in additions:
    if src_spec.name in _CORPUS_ABBR_TO_SHAKHA and src_fp:
      inferred_ref = _extract_canon_ref_from_path(src_fp, src_spec.shAkha_label)
      if inferred_ref and src_spec.name not in ref_by_corpus:
        ref_by_corpus[src_spec.name] = inferred_ref

  for src_spec, is_ex, items, src_fp in additions:
    # Process non-padapāṭha entries first so incoming `मूलम् - <Śākhā>` is visible when checking padapāṭha redundancy.
    ordered_items = sorted(items, key=lambda kv: 1 if kv[0].strip().startswith("पद-पाठः (यान्त्रिकः") else 0)
    for ttl, raw_b in ordered_items:
      inlined = inline_nested_tika_includes(raw_b, container_path=src_fp, hugo_base_dir=hugo_base_dir)
      resolved = _disambiguate_incoming_entry(
        ttl, inlined, src_spec, target_spec, existing_by_title, is_exact_reading=is_ex,
      )
      if resolved is None:
        continue
      dst_ttl, clean_b = resolved
      if dst_ttl.startswith("पद-पाठः (यान्त्रिकः") and src_spec.name not in ("SB-M", "SB-K"):
        ym_in = _YANT_PP_TITLE_RE.match(dst_ttl)
        sh_in = (ym_in.group(1) or "").split(" - ")[0].strip() if ym_in else ""
        if sh_in and "व्यत्यस्त" not in sh_in and any(
          k.startswith("पद-पाठः (यान्त्रिकः")
          and (m_ex := _YANT_PP_TITLE_RE.match(k)) is not None
          and (m_ex.group(1) or "").split(" - ")[0].strip() == sh_in
          for k in existing_by_title
        ):
          continue
        sibling_blocks = [(k, v) for k, vals in existing_by_title.items() for v in vals]
        if is_redundant_mechanical_padapatha(
          dst_ttl, clean_b, sibling_blocks, host_shAkha=target_spec.shAkha_label
        ) is not None:
          continue
        clean_b, _ = compact_variant_mechanical_padapatha(
          dst_ttl,
          clean_b,
          sibling_blocks,
          file_path=target_path,
          host_shAkha=target_spec.shAkha_label,
          ref_by_corpus=ref_by_corpus,
          hugo_base_dir=hugo_base_dir,
          recompact=True,
        )
      is_pada = dst_ttl.startswith(("पदपाठः", "पद-पाठः"))
      is_mula = dst_ttl.startswith("मूलम्")
      if dst_ttl in existing_by_title and (
        is_pada or (not is_mula and any(_similar_text(clean_b, ex, threshold=0.92) for ex in existing_by_title[dst_ttl]))
      ):
        continue
      existing_by_title.setdefault(dst_ttl, []).append(clean_b)
      new_by_title.setdefault(dst_ttl, []).append(clean_b)

  if not new_by_title:
    rendered_base = [
      format_details_block(ttl, inner) if k == "details" else inner
      for k, ttl, inner in base_blocks
    ]
    cand = (fm.rstrip() + "\n\n" if fm else "") + "\n\n".join(rendered_base).strip() + "\n"
    return cand

  # Update existing matching details titles cleanly, and insert new categories near logical siblings.
  rendered: list[tuple[str, str]] = []
  inserted_keys: set[str] = set()
  for k, ttl, inner in base_blocks:
    if k != "details":
      rendered.append(("__inc__", inner))
      continue
    if ttl in new_by_title:
      merged = merge_author_bodies(
        [inner] + new_by_title[ttl],
        strip_trivial_crossref=False,
        include_accents=ttl.startswith("मूलम्"),
      )
      rendered.append((ttl, format_details_block(ttl, merged)))
      inserted_keys.add(ttl)
    else:
      rendered.append((ttl, format_details_block(ttl, inner)))

  mula_new = [(t, format_details_block(t, merge_author_bodies(new_by_title[t], strip_trivial_crossref=False, include_accents=True)))
              for t in new_by_title if t not in inserted_keys and t.startswith("मूलम्")]
  pada_new = [(t, format_details_block(t, merge_author_bodies(new_by_title[t], strip_trivial_crossref=False)))
              for t in new_by_title if t not in inserted_keys and (t.startswith("पदपाठः") or t.startswith("पद-पाठः"))]
  trans_new = [(t, format_details_block(t, merge_author_bodies(new_by_title[t], strip_trivial_crossref=False)))
               for t in new_by_title if t not in inserted_keys and _is_translation_summary(t)]
  comm_new = [(t, format_details_block(t, merge_author_bodies(new_by_title[t], strip_trivial_crossref=False)))
              for t in new_by_title if t not in inserted_keys
              and not t.startswith("मूलम्") and not t.startswith("पदपाठः") and not t.startswith("पद-पाठः")
              and not _is_translation_summary(t)]

  def _insert_after(seq: list[tuple[str, str]], add: list[tuple[str, str]], pred) -> list[tuple[str, str]]:
    if not add:
      return seq
    pos = None
    for idx, (t, _) in enumerate(seq):
      if pred(t):
        pos = idx + 1
    if pos is None:
      return seq + add
    return seq[:pos] + add + seq[pos:]

  def _insert_before(seq: list[tuple[str, str]], add: list[tuple[str, str]], pred) -> list[tuple[str, str]]:
    if not add:
      return seq
    for idx, (t, _) in enumerate(seq):
      if pred(t):
        return seq[:idx] + add + seq[idx:]
    return add + seq

  if trans_new:
    if any(_is_translation_summary(t) for t, _ in rendered):
      rendered = _insert_after(rendered, trans_new, _is_translation_summary)
    else:
      rendered = _insert_before(rendered, trans_new, lambda t: t.startswith(("मूलम्", "पदपाठः", "पद-पाठः")))
  rendered = _insert_after(rendered, mula_new, lambda t: t.startswith("मूलम्"))
  rendered = _insert_after(rendered, pada_new, lambda t: t.startswith(("पदपाठः", "पद-पाठः", "मूलम्")))
  rendered = _insert_after(
    rendered,
    comm_new,
    lambda t: any(
      x in t for x in (
        "उवट", "महीधर", "सायण", "हरिस्वामी", "शङ्कर", "श्रीमद्वासुदेव", "श्रीनारायण",
        "मानसतरङ्गिणी", "भट्टभास्कर", "आनन्दबोध", "अनन्ताचार्य", "Schroeder",
        "हरदत्त", "त्रिभुवन", "रङ्ग", "विश्वास-टिप्पनी",
      )
    ),
  )

  new_body = "\n\n".join(blk for _, blk in rendered).strip()
  return f"{fm.rstrip()}\n\n{new_body}\n" if fm else f"{new_body}\n"


def _resolve_corpus_spec_for_ref(
  url_or_path: object,
  specs: dict[str, VedaCorpusSpec],
) -> VedaCorpusSpec | None:
  """Resolve a Hugo static URL or filesystem path to its matching ``VedaCorpusSpec``."""
  raw = str(url_or_path).replace("\\", "/")
  best_score = 0
  best_spec: VedaCorpusSpec | None = None

  def _consider(needle: str, spec: VedaCorpusSpec) -> None:
    nonlocal best_score, best_spec
    if not needle:
      return
    norm = needle.rstrip("/") + "/"
    pos = raw.find(norm)
    if pos == -1:
      return
    score = len(norm) + (10000 if raw.startswith(norm) else 0)
    if score > best_score:
      best_score = score
      best_spec = spec

  url_attrs = (
    "vp_url_prefix", "sarva_url_prefix",
    "yajuh_vp_url", "yajuh_sarva_url", "yajuh_sarva_prastuti_url",
    "brahmana_vp_url", "brahmana_sarva_url", "brahmana_sarva_prastuti_url",
  )
  path_attrs = (
    "content_dir", "vp_dir", "sarva_dir",
    "yajuh_vp_dir", "yajuh_sarva_dir", "yajuh_sarva_prastuti_dir",
    "brahmana_vp_dir", "brahmana_sarva_dir", "brahmana_sarva_prastuti_dir",
  )
  for spec in specs.values():
    for attr in url_attrs:
      _consider(getattr(spec, attr, "") or "", spec)
    for attr in path_attrs:
      p_val = getattr(spec, attr, None)
      if p_val is None:
        continue
      p_str = str(p_val).replace("\\", "/")
      _consider(p_str, spec)
      m_rel = re.search(r"/(vedAH(?:_[^/]+)?/.+)$", p_str)
      if m_rel:
        rel_sub = "/" + m_rel.group(1)
        _consider(rel_sub, spec)
        if attr in ("content_dir", "vp_dir", "sarva_dir"):
          url_base = re.sub(r"/(?:content|static)/", "/", rel_sub)
          url_base = re.sub(r"/(?:sarva-prastutiH|vishvAsa-prastutiH|sarvASh_TIkAH)/?$", "/", url_base)
          _consider(url_base, spec)
          content_base = re.sub(r"/(?:sarva-prastutiH|vishvAsa-prastutiH|sarvASh_TIkAH)/?$", "/", rel_sub)
          content_base = re.sub(r"/static/", "/content/", content_base)
          _consider(content_base, spec)
          static_base = re.sub(r"/content/", "/static/", content_base)
          _consider(static_base, spec)
  return best_spec


def _qualify_cross_corpus_title(title: str, src_spec: VedaCorpusSpec) -> str:
  from doc_curation.sanskrit.accent.provenance import is_unqualified_sb_pp_header

  t = title.strip()
  if t == "मूलम्":
    return f"मूलम् - {src_spec.shAkha_label}"
  m_rec = re.fullmatch(r"मूलम्\s*\(([A-Za-z0-9_-]+)\)", t)
  if m_rec:
    return f"मूलम् - {src_spec.shAkha_label} ({m_rec.group(1)})"
  if t == "मूलम् - विस्वरम्":
    return f"मूलम् - विस्वरम् ({src_spec.shAkha_label})"
  if t in ("पदपाठः", "पद-पाठः"):
    if "यान्त्रिकः" not in src_spec.pada_label and (" - " in src_spec.pada_label or "(" in src_spec.pada_label):
      return src_spec.pada_label
    return f"पद-पाठः - {src_spec.shAkha_label}"
  if is_unqualified_sb_pp_header(t):
    return t.replace("पद-पाठः (यान्त्रिकः", f"पद-पाठः (यान्त्रिकः - {src_spec.shAkha_label}", 1)
  return t


def qualify_cross_corpus_sarva_tika(
  rendered_block: str,
  *,
  src_url: str,
  caller_fp: object,
) -> str:
  """Qualify unqualified source headers and preserve ŚB PP adjacency after cross-corpus ``sarvASh_TIkAH`` inlining."""
  from doc_curation_projects.veda.dedup.targets import load_corpus_specs

  specs = load_corpus_specs()
  src_spec = _resolve_corpus_spec_for_ref(src_url, specs)
  caller_spec = _resolve_corpus_spec_for_ref(caller_fp, specs)
  if src_spec is None or caller_spec is None or src_spec.name == caller_spec.name:
    return rendered_block

  top_blocks = details_common.parse_details(
    rendered_block,
    skip_js_includes=False,
    recursive=False,
    require_summary=True,
  )
  wrap_blk = (
    top_blocks[0]
    if len(top_blocks) == 1
    and top_blocks[0].title == "सर्वाष् टीकाः"
    and not rendered_block[: top_blocks[0].start].strip()
    and not rendered_block[top_blocks[0].end :].strip()
    else None
  )
  open_tag = wrap_blk.raw[: wrap_blk.body_start - wrap_blk.start] if wrap_blk else ""
  body = wrap_blk.body if wrap_blk else rendered_block

  norm_chunks: list[tuple[str, str, str]] = []
  for kind, data in _split_top_level_chunks(body):
    if kind != "details":
      _, raw_inc = data  # type: ignore[misc]
      norm_chunks.append(("include", "", raw_inc.strip()))
      continue
    ttl, inner = data  # type: ignore[misc]
    new_ttl = _qualify_cross_corpus_title(ttl, src_spec)
    norm_chunks.append(("details", new_ttl, format_details_block(new_ttl, inner)))

  if caller_spec.name in ("SB-M", "SB-K"):
    sb_side_tok = "माध्यन्दिन" if caller_spec.name == "SB-M" else "काण्व"
    def _is_caller_sb_pp(ttl: str) -> bool:
      return ttl.startswith("पद-पाठः (यान्त्रिकः") and sb_side_tok in ttl

    if any(_is_caller_sb_pp(t) for k, t, _ in norm_chunks if k == "details"):
      trad_pada = src_spec.pada_label if ("यान्त्रिकः" not in src_spec.pada_label and (" - " in src_spec.pada_label or "(" in src_spec.pada_label)) else f"पद-पाठः - {src_spec.shAkha_label}"
      foreign_mp: list[tuple[str, str, str]] = []
      kept: list[tuple[str, str, str]] = []
      for item in norm_chunks:
        k, t, blk = item
        if k == "details" and t.startswith(("मूलम्", "पदपाठः", "पद-पाठः")) and (
          src_spec.shAkha_label in t or t == trad_pada
        ) and not _is_caller_sb_pp(t):
          foreign_mp.append(item)
        else:
          kept.append(item)
      if foreign_mp:
        last_sb_pp = max(idx for idx, (k, t, _) in enumerate(kept) if k == "details" and _is_caller_sb_pp(t))
        norm_chunks = kept[: last_sb_pp + 1] + foreign_mp + kept[last_sb_pp + 1 :]

  rebuilt_body = "\n\n".join(blk for _, _, blk in norm_chunks).strip()
  if wrap_blk:
    return f"{open_tag}\n\n{rebuilt_body}\n</details>"
  return rebuilt_body

