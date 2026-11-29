"""General cross-śākhā commentary disambiguation and `सर्वाष् टीकाः` merging."""
from __future__ import annotations

import difflib
import os
import re
from typing import Sequence

from doc_curation.md.content_processor.include.seeker import resolve_include_file_path
from doc_curation.sanskrit.accent.reconciler import find_js_include_spans
from doc_curation.sanskrit.accent.us_converter import split_frontmatter_verbatim
from doc_curation_projects.veda.dedup.targets import VedaCorpusSpec
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.norm import normalize_phonetic
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.section_parser import _split_top_level_chunks
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.tika_merger import (
  format_details_block,
  merge_author_bodies,
)

URL_ATTR_RE = re.compile(r"""url=["']([^"']+)["']""")


def inline_nested_tika_includes(
  body: str,
  container_path: str = "",
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
) -> str:
  """Inline any nested static `js_include` (such as `bhaTTa-bhAskara-TIkA`) inside commentary text."""
  if "js_include" not in body:
    return body.strip()
  spans = find_js_include_spans(body)
  if not spans:
    return body.strip()

  out = body
  for a, b in reversed(spans):
    chunk = out[a:b]
    m_url = URL_ATTR_RE.search(chunk)
    replacement = chunk
    if m_url:
      fp = resolve_include_file_path(url=m_url.group(1), hugo_base_dir=hugo_base_dir, current_file_path=container_path)
      if fp and os.path.isfile(fp):
        _, inc_body = split_frontmatter_verbatim(open(fp, encoding="utf-8").read())
        replacement = inc_body.strip()
    if replacement == chunk:
      # Fallback to stripped prefilled inner body if external file missing.
      inner = re.sub(r"^<div\b[^>]*>|</div>\s*$", "", chunk, flags=re.S).strip()
      replacement = inner
    out = out[:a] + "\n\n" + replacement.strip() + "\n\n" + out[b:]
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
    if "व्यत्यस्त" not in t and re.search(r"यान्त्रिकः\s*-\s*\S", t):
      return t, b
    return f"पद-पाठः (यान्त्रिकः - {src_spec.shAkha_label})", b

  if t.startswith("पदपाठः - ") or t.startswith("पद-पाठः - "):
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
  s = re.sub(r"[०-९0-9]+", "", s)
  p = normalize_phonetic(s, include_accents=False, fold_orthography=True)
  p = p.replace("ळ", "ड").replace("ऽ", "")
  # Fold hiatus vs yaṇ-sandhi (e.g. `नक्तंजातासि ओषधे` vs `नक्तंजातास्य् ओषधे`, `प्रशस्तिषु अश्वा` vs `प्रशस्तिष्वश्वा`).
  p = re.sub(r"[िी]([अआउऊऋएऐओऔ])", lambda m: "्य" + _YAN_I_MAP[m.group(1)], p)
  p = re.sub(r"[ुू]([अआइईऋएऐओऔ])", lambda m: "्व" + _YAN_U_MAP[m.group(1)], p)
  p = re.sub(r"[ङञणनम]्(?=[क-ह])", "ं", p)
  p = p.replace("ँ", "ं")
  p = re.sub(r"[शषस]्(?=[क-ह])", "ः", p)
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
  """Extract normalized bare pada list from a ``पद-पाठः (यान्त्रिकः...)`` bullet block."""
  out: list[str] = []
  for ln in body.splitlines():
    m = re.match(r"^\s*-\s*([^\s(→]+)", ln)
    if m:
      w_clean = m.group(1).replace("ऽ", "").replace("-", "").strip()
      n = _fold_orth_for_pada_redundancy(w_clean)
      if n:
        out.append(n)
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

  if not q_mulas:
    return "no_mula"
  if canon_mulas:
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
  return None


_SHAKHA_TO_CORPUS_ABBR: dict[str, str] = {
  "शौनकम्": "AV",
  "शाकलम्": "RV",
  "माध्यन्दिनम्": "VS-M",
  "काण्वम्": "VS-K",
  "तैत्तिरीयम्": "TS",
}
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
  r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/(?:Rk|yajuH)/sarvASh_TIkAH/(\d+)[^/]*/(\d+)[^/]*/(\d+)[^/]*/(?:(\d+)[^/]*|[^/]+)\.md$"
)


def infer_canonical_mantra_ref(
  file_path: str,
  canon_pp_title: str,
  *,
  host_shAkha: str = "",
) -> str:
  """Infer a concise authoritative mantra/śākhā reference (e.g. ``AV-1.7.7``, ``RV-1.3.9``, ``TS-1.1.5``, ``VS-M-17.4``)."""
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

  if p:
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

  return _SHAKHA_TO_CORPUS_ABBR.get(canon_sh, ct or "canonical padapāṭha")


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
  min_match_ratio: float = 0.50,
  min_copied_padas: int = 2,
) -> tuple[str, dict[str, object] | None]:
  """Compact a variant ``पद-पाठः (यान्त्रिकः - <Śākhā>)`` by copying non-differing padas from an
  authoritative canonical padapāṭha in ``sibling_blocks`` with a leading note
  ``(Non-differing pada-s from the almost identical <REF>)``.

  Differing padas retain their full mechanical provenance ``(...)``.
  Returns ``(new_body, info_dict_or_None)``.
  """
  from indic_transliteration.sanscript.schemes.brahmic import accent

  from doc_curation.sanskrit.accent.reconciler import (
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
  if "व्यत्यस्त" in t or "→" in pp_body:
    return pp_body, None
  if get_inherited_padapatha_source(pp_body) is not None:
    return pp_body, None

  bullet_lines = [ln.strip() for ln in pp_body.splitlines() if ln.strip().startswith("- ")]
  if not bullet_lines:
    return pp_body, None
  non_bullet_lines = [ln.strip() for ln in pp_body.splitlines() if ln.strip() and not ln.strip().startswith("- ")]
  if non_bullet_lines:
    return pp_body, None

  parsed_bullets = [parse_padapatha_items(ln) for ln in bullet_lines]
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
      best_cand = (score, ratio, ct, c_entries, sm.get_opcodes(), c_mula_raw)

  if best_cand is None or best_cand[1] < min_match_ratio:
    return pp_body, None

  _, best_ratio, best_ct, c_entries, opcodes, c_mula_raw = best_cand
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

  ref_label = infer_canonical_mantra_ref(file_path, best_ct, host_shAkha=host_shAkha)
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
  skip_js_includes: bool = True,
  min_match_ratio: float = 0.50,
  min_copied_padas: int = 2,
) -> tuple[str, list[tuple[str, dict[str, object]]]]:
  """Rewrite near-identical ``पद-पाठः (यान्त्रिकः - <Śākhā>)`` blocks in a Markdown document
  to copy non-differing padas from the sibling authoritative canonical padapāṭha.

  Works on standalone static ``sarvASh_TIkAH/`` files and inline ``सर्वाष् टीकाः`` wrappers
  (leaving ``js_include`` spans untouched).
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
          min_match_ratio=min_match_ratio,
          min_copied_padas=min_copied_padas,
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
  if skip_js_includes and "js_include" in body and "<summary>सर्वाष् टीकाः</summary>" in body:
    from doc_curation.sanskrit.accent.reconciler import transform_outside_includes

    def _compact_inline_sarva(seg: str) -> str:
      if "यान्त्रिकः -" not in seg or "सर्वाष् टीकाः" not in seg:
        return seg
      if not re.search(r"<summary>\s*पद-?पाठः(?:\s*[-–(][^या<]*)?\s*</summary>", seg):
        return seg
      out_s: list[str] = []
      pos = 0
      start_re = re.compile(r"<details(?:\s+open)?><summary>\s*सर्वाष् टीकाः\s*</summary>")
      while True:
        sm = start_re.search(seg, pos)
        if sm is None:
          out_s.append(seg[pos:])
          break
        idx = sm.start()
        out_s.append(seg[pos:idx])
        depth = 0
        end_idx = -1
        for tm in re.finditer(r"<details\b|</details>", seg[idx:]):
          if tm.group(0).startswith("</"):
            depth -= 1
            if depth == 0:
              end_idx = idx + tm.end()
              break
          else:
            depth += 1
        if end_idx == -1:
          out_s.append(seg[idx:])
          break
        full_blk = seg[idx:end_idx]
        inner_old = full_blk[len(sm.group(0)) : -len("</details>")].strip()
        inner_new = _compact_chunk_body(inner_old)
        if inner_new != inner_old:
          out_s.append(f"{sm.group(0)}\n\n{inner_new}\n</details>")
        else:
          out_s.append(full_blk)
        pos = end_idx
      return "".join(out_s)

    new_body = transform_outside_includes(body, _compact_inline_sarva)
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
  if skip_js_includes and "js_include" in body and "<summary>सर्वाष् टीकाः</summary>" in body:
    from doc_curation.sanskrit.accent.reconciler import transform_outside_includes

    # Inside content/ files, only rewrite `<details><summary>सर्वाष् टीकाः</summary>...</details>` wrappers outside includes.
    def _prune_inline_sarva(seg: str) -> str:
      if "यान्त्रिकः -" not in seg or "सर्वाष् टीकाः" not in seg:
        return seg
      if not re.search(r"<summary>\s*पद-?पाठः(?:\s*[-–(][^या<]*)?\s*</summary>", seg):
        return seg
      out_s: list[str] = []
      pos = 0
      # Use balanced scanning because inner <details> tags exist inside सर्वाष् टीकाः.
      start_re = re.compile(r"<details(?:\s+open)?><summary>\s*सर्वाष् टीकाः\s*</summary>")
      while True:
        sm = start_re.search(seg, pos)
        if sm is None:
          out_s.append(seg[pos:])
          break
        idx = sm.start()
        out_s.append(seg[pos:idx])
        depth = 0
        end_idx = -1
        for tm in re.finditer(r"<details\b|</details>", seg[idx:]):
          if tm.group(0).startswith("</"):
            depth -= 1
            if depth == 0:
              end_idx = idx + tm.end()
              break
          else:
            depth += 1
        if end_idx == -1:
          out_s.append(seg[idx:])
          break
        full_blk = seg[idx:end_idx]
        inner_old = full_blk[len(sm.group(0)) : -len("</details>")].strip()
        inner_new = _prune_chunk_body(inner_old)
        if inner_new != inner_old:
          out_s.append(f"{sm.group(0)}\n\n{inner_new}\n</details>")
        else:
          out_s.append(full_blk)
        pos = end_idx
      return "".join(out_s)

    new_body = transform_outside_includes(body, _prune_inline_sarva)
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

  m_wrap = re.match(
    r"^\s*(<details(?:\s+open)?>\s*<summary>\s*सर्वाष् टीकाः\s*</summary>)\s*(.*?)\s*</details>\s*$",
    rendered_block,
    re.DOTALL,
  )
  open_tag = m_wrap.group(1) if m_wrap else ""
  body = m_wrap.group(2) if m_wrap else rendered_block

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
  if m_wrap:
    return f"{open_tag}\n\n{rebuilt_body}\n</details>"
  return rebuilt_body

