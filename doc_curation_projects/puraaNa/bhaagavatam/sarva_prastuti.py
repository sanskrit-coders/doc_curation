"""Consolidate Bhāgavatam ``goraxapura-pAThaH`` + ``gauDIya-prastutiH`` into ``sarva-prastutiH``.

Thin project driver built on :mod:`doc_curation.md.content_processor.commentary.sarva_merger`:
- Parses all 335 chapters from ``gauDIya-prastutiH`` (including multi-chapter ``03/24`` and
  ``10/None.md`` covering 10.80–10.86) via ``parse_verse_delimited_multi_commentator``.
- Normalizes commentator ``<summary>`` titles cleanly and omits empty ``*न व्याख्यातम्।*`` stubs.
- Aligns every Gauḍīya verse-group to the wrapped ``sarva-prastutiH`` host clusters via
  global monotonic Viterbi DP (``align_items_dp``) using mūla 4-grams + pratīka + verse number.
- Non-destructively renames bare ``मूलम्`` → ``मूलम् (गोरक्षपुरम्)`` and inserts aligned
  commentaries (and mūla-level footnotes) inside each cluster's ``सर्वाष् टीकाः``,
  preserving all existing layers (``अनुवाद (हिन्दी)``, ``अनुवाद (कन्नड)``, ``वीरराघवः``,
  ``श्रीसुदर्शनसूरिः``, ``मूलम् - कर्णावती``, ``मूलम् - तिरुपदि``, ``पादटिप्पनी``,
  ``विश्वास-टिप्पनी``, etc.) byte-for-byte.
- Preserves ``gauDIya-prastutiH/*/_index.md`` provenance notes in ``sarva-prastutiH/*/_index.md``.
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import glob
import os
import re
from typing import Dict, List, Optional, Sequence, Tuple

from doc_curation.md.content_processor.commentary import sarva_merger as sm
from doc_curation.md.content_processor.details.common import parse_details

BASE_DEFAULT = "/home/vvasuki/gitland/vishvAsa/purANam_vaiShNavam/content/bhAgavatam"
SARVA_DEFAULT = os.path.join(BASE_DEFAULT, "sarva-prastutiH")
GAU_DEFAULT = os.path.join(BASE_DEFAULT, "gauDIya-prastutiH")
ABHAYA_DEFAULT = os.path.join(BASE_DEFAULT, "gauDIyo_abhaya-charaNaH")
MADHVA_SP_DEFAULT = os.path.join(BASE_DEFAULT, "madhva-tAtparya-nirNayaH", "sarva-prastutiH")
GIRIDHARA_DEFAULT = os.path.join(BASE_DEFAULT, "TIkA", "giridhArI_bAlabodhinI")

BHAGAVATAM_RENAME_MAP: Dict[str, str] = {
  "मूलम् (गोरक्षपुरम्)": "मूलम्",
  "अनुवाद (हिन्दी)": "हिन्दी",
  "अनुवाद (कन्नड)": "कन्नड",
}

SAMPRADAYA_GROUP_ORDER: Tuple[str, ...] = (
  "रामानुजीयाः",
  "शाङ्करादि",
  "गौडीय-टीकाः",
  "माध्व-टीकाः",
  "वाल्लभ-टीकाः",
  "गोरक्षपुरानुवादः",
)

_RAMANUJA_KW: Tuple[str, ...] = ("वीरराघव", "श्रीसुदर्शनसूरि")
_SHANKARADI_KW: Tuple[str, ...] = (
  "श्रीधर",
  "वंशीधर",
  "गङ्गासहाय",
  "शुकदेवः",
  "हेमाद्रि",
  "मधुसूदन-सरस्वती",
  "नीलकण्ठी",
  "श्रीधरानुयायिनी",
  "श्रीनिवासाचार्य",
  "मानसतरङ्गिणी",
)
_SHANKARADI_EXACT: frozenset[str] = frozenset({"अन्वयः", "विवृतिः", "तथ्यः"})
_MADHVA_KW: Tuple[str, ...] = (
  "मध्वाचार्य",
  "भागवत-तात्पर्य",
  "विजयध्वज",
  "पद-रत्नावली",
  "यादवार्य",
  "भागवत-प्रकाशिका",
  "सत्यधर्मतीर्थ",
  "सुमनोरञ्जिनी",
  "छलारी-शेषाचार्य",
  "वंशपल्ली-श्रीनिवासतीर्थ",
  "ताम्रपर्णी-आनन्दतीर्थाचार्य",
  "प्रमेय-चन्द्रिका",
  "लिङ्गेरी-श्रीनिवासाचार्य",
  "सत्याभिनवतीर्थ",
  "दुर्घट-भाव-दीपिका",
  "चट्टी-व्याख्या",
  "व्यासतत्त्वज्ञ",
  "मन्दनन्दिनी",
  "पाङ्घरी-श्रीनिवासाचार्य",
  "विरोधोद्धार",
)
_VALLABHA_KW: Tuple[str, ...] = (
  "वल्लभ",
  "गिरिधरः (बाल-प्रबोधिनी)",
  "वाल्लभ",
  "सुबोधिनी",
  "बाल-प्रबोधिनी",
  "बालबोधिनी",
)
_GORAKHPUR_ANUVADA_TITLES: frozenset[str] = frozenset({
  "हिन्दी",
  "कन्नड",
  "अनुवाद (हिन्दी)",
  "अनुवाद (कन्नड)",
  "अनुवाद (समाप्ति)",
  "अनुवाद (समाप्तिः) (कन्नड)",
})
_GAUDIYA_KW: Tuple[str, ...] = (
  "सनातन",
  "जीव-गोस्वामी",
  "रूप-गोस्वामी",
  "श्रीनाथ-चक्रवर्ती",
  "विश्वनाथ",
  "बलदेव-विद्याभूषण",
  "नारायण-भट्ट",
  "प्रबोधानन्द-सरस्वती",
  "मुकुन्द",
  "विष्णुदास",
  "सिद्धान्त-सरस्वती",
  "सरस्वती",
  "गौडीय-भाष्य",
  "जगदानन्द",
  "क्रम-सन्दर्भ",
  "भक्ति-सन्दर्भ",
  "प्रीति-सन्दर्भ",
  "भगवत्-सन्दर्भ",
  "कृष्ण-सन्दर्भ",
  "परमात्म-सन्दर्भ",
  "तत्त्व-सन्दर्भ",
  "हरि-भक्ति-विलास",
  "अभय-चरणः",
)
_NON_GAUDIYA_KW: Tuple[str, ...] = (
  "मूलम्",
  "विश्वास-प्रस्तुति",
  "सर्वाष् टीका",
  "अनुवाद",
  "हिन्दी",
  "कन्नड",
  "गोरक्षपुरानुवाद",
  "भागसूचना",
  "पादटिप्पनी",
  "विषय",
  "Misc Detail",
  "विश्वास-टिप्पनी",
  "मानसतरङ्गिणी",
  "Subba Rau",
  "श्रीधर",
  "वंशीधर",
  "हेमाद्रि",
  "मध्वाचार्य",
  "विजयध्वज",
  "यादवार्य",
  "सत्यधर्मतीर्थ",
  "सुमनोरञ्जिनी",
  "छलारी",
  "वंशपल्ली",
  "ताम्रपर्णी",
  "प्रमेय-चन्द्रिका",
  "लिङ्गेरी",
  "सत्याभिनव",
  "दुर्घट-भाव-दीपिका",
  "चट्टी-व्याख्या",
  "व्यासतत्त्वज्ञ",
  "मन्दनन्दिनी",
  "पाङ्घरी",
  "विरोधोद्धार",
  "गङ्गासहाय",
  "मधुसूदन-सरस्वती",
  "नीलकण्ठी",
  "शुकदेवः",
  "श्रीनिवासाचार्य",
  "अन्वयः",
  "विवृतिः",
  "तथ्यः",
  "वीरराघव",
  "श्रीसुदर्शनसूरि",
  "वल्लभ",
  "गिरिधर",
  "रामानुजीयाः",
  "शाङ्करादि",
  "गौडीय-टीकाः",
  "माध्व-टीकाः",
  "वाल्लभ-टीकाः",
)


def is_bhagavatam_pre_mula_title(title: str) -> bool:
  """Return True for verse-level Subba Rau English translation blocks placed above ``मूलम्``."""
  t = title.strip()
  return t == "Subba Rau" or t.startswith("Subba Rau (")


def is_bhagavatam_mula_title(title: str) -> bool:
  """Return True for inner mūla blocks that belong right after ``Subba Rau`` in ``सर्वाष् टीकाः``."""
  t = title.strip()
  return t == "मूलम्" or t.startswith("मूलम् -") or t == "मूलम् (क्वाचित्कम्)" or t == "मूलम् (गोरक्षपुरम्)"


def classify_bhagavatam_sampradaya(title: str) -> Optional[str]:
  """Classify a Bhāgavatam ``<summary>`` title into a sampradāya/anuvāda wrapper, or ``None``."""
  t = title.strip()
  if t in _GORAKHPUR_ANUVADA_TITLES:
    return "गोरक्षपुरानुवादः"
  if any(k in t for k in _RAMANUJA_KW):
    return "रामानुजीयाः"
  if any(k in t for k in _MADHVA_KW):
    return "माध्व-टीकाः"
  if any(k in t for k in _VALLABHA_KW):
    return "वाल्लभ-टीकाः"
  if t in _SHANKARADI_EXACT or any(k in t for k in _SHANKARADI_KW):
    return "शाङ्करादि"
  if any(k in t for k in _GAUDIYA_KW) and not any(k in t for k in _NON_GAUDIYA_KW):
    return "गौडीय-टीकाः"
  return None

KNOWN_AUTHOR_KW: Tuple[str, ...] = (
  "श्रीधर", "स्वामिचरणाः", "विश्वनाथ", "जीव-गोस्वामी", "जीव गोस्वामी",
  "ज् जीव-गोस्वामी", "ज् ईव-गोस्वामी",
  "सनातन", "वंशीधर", "श्रीनाथ", "बलदेव", "मध्व", "माध्व",
  "कैवल्य-दीपिका", "हेमाद्रि", "क्द्", "नारायण-भट्ट", "प्रबोधानन्द",
  "नीलकण्ठी", "निलकण्ठी", "क्रम-सन्दर्भ", "क्रम सन्दर्भ", "बृहत्-क्रम",
  "भगवत्-सन्दर्भ", "भक्ति-सन्दर्भ", "प्रीति-सन्दर्भ", "प्रीटि-सन्दर्भ",
  "कृष्ण-सन्दर्भ", "परमात्म-सन्दर्भ", "तत्त्व-सन्दर्भ", "चैतन्य-मत-मञ्जुषा",
  "दिग्दर्शिनी", "दिग्-दर्शिनी", "दिग्-दर्षिनी", "श्रीधरानुयायिनी", "श्रीधरानुयायी",
  "श्रीनिवासाचार्य", "मधुसूदन", "विष्णुदास", "गिरिधर", "मुकुन्द",
  "जगदानन्द", "तथ्यः", "अन्वयः", "विवृतिः", "गौडीय-भाष्य", "सरस्वती",
  "चक्रवर्ती", "गोस्वामी", "भावार्थ-दीपिका", "सारार्थ-दर्शि", "वैष्णव-तोषणी",
  "वैष्णवानन्दिनी", "भागवत-तात्पर्य", "रसिकाह्लादिनी", "श्रुति-स्तुति",
  "वल्लभ", "विजयध्वज", "वीरराघव", "शुकदेव", "सुबोधिनी", "सर्व-संवादिनी",
  "माधुर्य-कादम्बिनी", "सिद्धान्त-सरस्वती",
)

_EXACT_AUTHOR_MAP: Dict[str, str] = {
  "श्रीधरः": "श्रीधर-स्वामी (भावार्थ-दीपिका)",
  "श्रीधर-स्वामी": "श्रीधर-स्वामी (भावार्थ-दीपिका)",
  "स्वामिचरणाः": "श्रीधर-स्वामी (भावार्थ-दीपिका)",
  "विश्वनाथः": "विश्वनाथ-चक्रवर्ती (सारार्थ-दर्शिनी)",
  "विश्वनाथ-चक्रवर्ती": "विश्वनाथ-चक्रवर्ती (सारार्थ-दर्शिनी)",
  "क्रम-सन्दर्भः": "जीव-गोस्वामी (क्रम-सन्दर्भः)",
  "क्रम-सन्दर्भ": "जीव-गोस्वामी (क्रम-सन्दर्भः)",
  "बृहत्-क्रम-सन्दर्भः": "जीव-गोस्वामी (बृहत्-क्रम-सन्दर्भः)",
  "क्रम-सन्दर्भः, बृहत्-क्रम-सन्दर्भः": "जीव-गोस्वामी (क्रम-सन्दर्भः, बृहत्-क्रम-सन्दर्भः)",
  "वंशीधरः": "वंशीधरः (भावार्थ-दीपिका-प्रकाशः)",
  "चैतन्य-मत-मञ्जुषा": "श्रीनाथ-चक्रवर्ती (चैतन्य-मत-मञ्जुषा)",
  "श्रीनाथ-चक्रवर्ती": "श्रीनाथ-चक्रवर्ती (चैतन्य-मत-मञ्जुषा)",
  "बलदेव-विद्याभूषणः": "बलदेव-विद्याभूषणः (वैष्णवानन्दिनी)",
  "मध्वः": "मध्वाचार्यः (भागवत-तात्पर्यम्)",
  "माध्वः": "मध्वाचार्यः (भागवत-तात्पर्यम्)",
  "मध्वाचार्यः": "मध्वाचार्यः (भागवत-तात्पर्यम्)",
  "कैवल्य-दीपिका": "हेमाद्रिः (कैवल्य-दीपिका)",
  "क्द्": "हेमाद्रिः (कैवल्य-दीपिका)",
  "सनातनः": "सनातन-गोस्वामी",
  "वैष्णव-तोषणी": "सनातन-गोस्वामी (वैष्णव-तोषणी)",
  "श्रीधरानुयायिनीः": "श्रीधरानुयायिनी",
  "श्रीधरानुयायी": "श्रीधरानुयायिनी",
  "प्रबोधानन्दः": "प्रबोधानन्द-सरस्वती (श्रुति-स्तुति-व्याख्या)",
  "प्रबोधानन्द-सरस्वती": "प्रबोधानन्द-सरस्वती (श्रुति-स्तुति-व्याख्या)",
  "प्रबोधानन्दः श्रुति-स्तुति-व्याख्या": "प्रबोधानन्द-सरस्वती (श्रुति-स्तुति-व्याख्या)",
  "वीरराघवः (व्याख्या)": "वीरराघवः (गौडीय-प्रस्तुतिः)",
  "कृष्ण-सन्दर्भः": "जीव-गोस्वामी (कृष्ण-सन्दर्भः)",
  "परमात्म-सन्दर्भः": "जीव-गोस्वामी (परमात्म-सन्दर्भः)",
  "भगवत्-सन्दर्भः": "जीव-गोस्वामी (भगवत्-सन्दर्भः)",
  "भक्ति-सन्दर्भः": "जीव-गोस्वामी (भक्ति-सन्दर्भः)",
  "प्रीति-सन्दर्भः": "जीव-गोस्वामी (प्रीति-सन्दर्भः)",
  "तत्त्व-सन्दर्भः": "जीव-गोस्वामी (तत्त्व-सन्दर्भः)",
}

_STANDALONE_SANDARBHA_RE = re.compile(
  r"^(?:श्री-)?(तत्त्व|भगवत्|परमात्म|कृष्ण|भक्ति|प्रीति)-सन्दर्भः?\s*(.*)$"
)
_STANDALONE_DIGDARSHINI_RE = re.compile(r"^दिग्-?दर्शिनी\s*(.*)$")


def is_known_gaudiya_header(cand: str) -> bool:
  if not cand or len(cand) < 2 or len(cand) > 260:
    return False
  return any(kw in cand for kw in KNOWN_AUTHOR_KW)


def _split_top_level_commas(s: str) -> List[str]:
  parts: List[str] = []
  buf: List[str] = []
  depth = 0
  for ch in s:
    if ch == "(":
      depth += 1
      buf.append(ch)
    elif ch == ")":
      depth = max(0, depth - 1)
      buf.append(ch)
    elif ch in (",", ";") and depth == 0:
      parts.append("".join(buf).strip())
      buf = []
    else:
      buf.append(ch)
  if buf:
    parts.append("".join(buf).strip())
  return [p for p in parts if p]


def _normalize_single_part(raw: str) -> str:
  s = raw.strip()
  s = re.sub(r"\\?\[|\\?\]|\*\*", "", s)
  s = s.strip(" :：,;")
  s = re.sub(r"\s+", " ", s)
  # Fix OCR/spelling variants across gauDIya-prastutiH
  replacements = (
    ("ज् जीव-गोस्वामी", "जीव-गोस्वामी"),
    ("ज् ईव-गोस्वामी", "जीव-गोस्वामी"),
    ("बलदेव-विद्यभूषणः", "बलदेव-विद्याभूषणः"),
    ("बलदेव-विद्यभूषण", "बलदेव-विद्याभूषणः"),
    ("बलदेव विद्याभूषणः", "बलदेव-विद्याभूषणः"),
    ("बलदेव विद्यभूषणः", "बलदेव-विद्याभूषणः"),
    ("सारार्थ-दर्शिणी", "सारार्थ-दर्शिनी"),
    ("सारार्थ-दर्षिनी", "सारार्थ-दर्शिनी"),
    ("सारार्थ दर्शिनी", "सारार्थ-दर्शिनी"),
    ("दिग्-दिग्दर्शिनी", "दिग्-दर्शिनी"),
    ("दिग्दर्शिनी", "दिग्-दर्शिनी"),
    ("दिग्-दर्षिनी", "दिग्-दर्शिनी"),
    ("दिग्-दर्शिणी", "दिग्-दर्शिनी"),
    ("सनातन गोस्वामी", "सनातन-गोस्वामी"),
    ("जीव गोस्वामी", "जीव-गोस्वामी"),
    ("क्रम सन्दर्भः", "क्रम-सन्दर्भः"),
    ("बृहत्-क्रम सन्दर्भः", "बृहत्-क्रम-सन्दर्भः"),
    ("(क्रम-सन्दर्भ)", "(क्रम-सन्दर्भः)"),
    ("निलकण्ठी", "नीलकण्ठी"),
    ("प्रीटि-सन्दर्भ", "प्रीति-सन्दर्भ"),
    ("हेमाद्रि (", "हेमाद्रिः ("),
    ("कैवल्य-दीपिका-टीका", "कैवल्य-दीपिका"),
    ("चतुः-श्लोकी-भाष्यं", "चतुः-श्लोकी-भाष्यम्"),
    ("वंशीधरः भावार्थ-दीपिका-प्रकाशः)", "वंशीधरः (भावार्थ-दीपिका-प्रकाशः)"),
    ("भावार्थ-दीपिका-प्रकाश)", "भावार्थ-दीपिका-प्रकाशः)"),
    ("बृहद्वैष्णव-तोषणी", "बृहद्-वैष्णव-तोषणी"),
    ("लघु-वैष्णव तोषणी", "लघु-वैष्णव-तोषणी"),
    ("लघु-वैष्णव-तोषणी )", "लघु-वैष्णव-तोषणी)"),
    ("श्रुति-स्तुति-व्याख्याः", "श्रुति-स्तुति-व्याख्या"),
    ("विश्वनाथः (माधुर्य-कादम्बिनी", "विश्वनाथ-चक्रवर्ती (माधुर्य-कादम्बिनी"),
  )
  for a, b in replacements:
    s = s.replace(a, b)

  # Balance unmatched parens like "जीव-गोस्वामी (भगवत्-सन्दर्भः (४४)" or missing ")"
  # First flatten accidental double inner open-paren like "(भक्ति-सन्दर्भः (३७)" -> "(भक्ति-सन्दर्भः ३७)"
  s = re.sub(r"\(([^()]+?)\s*\(([०-९0-9.\-–]+)\)?\)", r"(\1 \2)", s)
  if s.count("(") > s.count(")"):
    s = s + ")" * (s.count("(") - s.count(")"))
  elif s.count(")") > s.count("(") and "(" not in s:
    s = s.rstrip(")")
  # Clean spaces before ')'
  s = re.sub(r"\s+\)", ")", s)
  # Normalize Sandarbha visarga & spacing before section digits (e.g. प्रीति-सन्दर्भ ३३२ -> प्रीति-सन्दर्भः ३३२)
  s = re.sub(r"(सन्दर्भ)(?!ः)(\s*[०-९0-9])", r"\1ः\2", s)
  s = re.sub(r"(सन्दर्भः)([०-९0-9])", r"\1 \2", s)

  if s in _EXACT_AUTHOR_MAP:
    return _EXACT_AUTHOR_MAP[s]

  # Standalone Sandarbha citation (e.g. "भक्ति-सन्दर्भ (१८)", "प्रीति-सन्दर्भः ८८") -> "जीव-गोस्वामी (...)"
  ms = _STANDALONE_SANDARBHA_RE.match(s)
  if ms:
    work = f"{ms.group(1)}-सन्दर्भः"
    tail = ms.group(2).strip().strip("()").strip()
    return f"जीव-गोस्वामी ({work} {tail})" if tail else f"जीव-गोस्वामी ({work})"

  md = _STANDALONE_DIGDARSHINI_RE.match(s)
  if md:
    tail = md.group(1).strip().strip("()").strip()
    return f"सनातन-गोस्वामी (दिग्-दर्शिनी, {tail})" if tail else "सनातन-गोस्वामी (दिग्-दर्शिनी)"

  return s


def normalize_gaudiya_header(raw_hdr: str) -> str:
  """Normalize any raw Gauḍīya commentator header into a clean canonical ``<summary>`` title."""
  s = raw_hdr.strip()
  # Handle doubled header typos like "श्रीधरः : श्रीधरः" or "श्रीधर-स्वामी (...) : श्रीधर-स्वामी (...)"
  if ":" in s or "：" in s:
    halves = [h.strip() for h in re.split(r"[:：]", s) if h.strip()]
    if len(halves) == 2 and halves[0] == halves[1]:
      s = halves[0]
  parts = _split_top_level_commas(s)
  norm_parts = [_normalize_single_part(p) for p in parts]
  # Deduplicate identical adjacent parts while preserving order
  deduped: List[str] = []
  for p in norm_parts:
    if p and p not in deduped:
      deduped.append(p)
  return ", ".join(deduped)


def discover_host_chapters(sarva_dir: str) -> Dict[Tuple[int, int], str]:
  """Map ``(skandha, chapter)`` -> host Markdown file path under ``sarva-prastutiH``."""
  mapping: Dict[Tuple[int, int], str] = {}
  for entry in sorted(os.listdir(sarva_dir)):
    full = os.path.join(sarva_dir, entry)
    if not os.path.isdir(full) or entry == "0":
      continue
    m_sk = re.match(r"^(\d+)[ab]?$", entry)
    if not m_sk:
      continue
    sk = int(m_sk.group(1))
    for fn in sorted(os.listdir(full)):
      if not fn.endswith(".md") or fn == "_index.md":
        continue
      # Skip 05/09_hi.md duplicate (05/09.md is the full multi-layer chapter)
      if sk == 5 and fn == "09_hi.md":
        continue
      m_ch = re.match(r"^(\d+)(?:_.*)?\.md$", fn)
      if not m_ch:
        continue
      ch = int(m_ch.group(1))
      assert (sk, ch) not in mapping, f"Duplicate host chapter {(sk, ch)}: {mapping[(sk, ch)]} vs {fn}"
      mapping[(sk, ch)] = os.path.join(full, fn)
  return mapping


def parse_all_gaudiya_chapters(
  gau_dir: str,
) -> Tuple[
  Dict[Tuple[int, int], List[sm.VerseCommentaries]],
  Dict[Tuple[int, int], List[str]],
  Dict[Tuple[int, int], List[str]],
  List[Tuple[str, str]],
  int,
]:
  """Parse all non-redundant files under ``gauDIya-prastutiH`` (using ``10/None.md`` for 10.80–86)."""
  files = sorted(
    f
    for f in glob.glob(os.path.join(gau_dir, "**", "*.md"), recursive=True)
    if os.path.basename(f) != "_index.md" and "/10/80-86/" not in f
  )
  verses_by_ch: Dict[Tuple[int, int], List[sm.VerseCommentaries]] = defaultdict(list)
  subjects_by_ch: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  closing_by_ch: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  unhandled: List[Tuple[str, str]] = []
  total_stubs = 0

  for f in files:
    rel = os.path.relpath(f, gau_dir)
    exp_sk = int(rel.split(os.sep)[0])
    fn = os.path.basename(rel)
    m_fn = re.match(r"^(\d+)", fn)
    if rel == "03/24_kapilAvatAraH.md":
      allowed_chs: Optional[Sequence[int]] = tuple(range(24, 34))
    elif rel == "10/None.md":
      allowed_chs = tuple(range(80, 87))
    elif rel.startswith("10/88-90/"):
      allowed_chs = (88, 89, 90)
    elif m_fn:
      allowed_chs = (int(m_fn.group(1)),)
    else:
      allowed_chs = None
    raw = open(f, encoding="utf-8").read()
    res = sm.parse_verse_delimited_multi_commentator(
      raw,
      is_known_header=is_known_gaudiya_header,
      normalize_header=normalize_gaudiya_header,
      source_label="GAU",
      source_file=rel,
      allowed_skandhas=(exp_sk,),
      allowed_chapters=allowed_chs,
    )
    for k, vcs in res.verses_by_chapter.items():
      verses_by_ch[k].extend(vcs)
    for k, subjs in res.chapter_subjects.items():
      subjects_by_ch[k].extend(subjs)
    for k, notes in res.chapter_closing_notes.items():
      closing_by_ch[k].extend(notes)
    for u in res.unhandled_lines:
      unhandled.append((rel, u))
    total_stubs += res.stub_count

  return dict(verses_by_ch), dict(subjects_by_ch), dict(closing_by_ch), unhandled, total_stubs


def align_gaudiya_verses_to_clusters(
  vcs: Sequence[sm.VerseCommentaries],
  clusters: Sequence[sm.HostCluster],
) -> Tuple[List[int], List[float]]:
  """Align a chapter's Gauḍīya verse-groups to host clusters using ``sarva_merger.align_items_dp``."""
  rep_items: List[sm.CommentaryItem] = []
  for vc in vcs:
    mula_slp1 = sm.norm_dev_to_slp1(vc.mula_raw)
    mula_4g = sm.make_4grams(mula_slp1)
    pratika = vc.commentaries[0].pratika_slp1 if vc.commentaries else ""
    rep_items.append(
      sm.CommentaryItem(
        author="GAU_VERSE",
        text=vc.commentaries[0].text if vc.commentaries else vc.mula_raw,
        preceding_mula_raw=vc.mula_raw,
        preceding_mula_slp1=mula_slp1,
        preceding_mula_4g=mula_4g,
        preceding_mula_nums=list(vc.verse_nums),
        trailing_nums=list(vc.verse_nums),
        pratika_slp1=pratika,
      )
    )
  return sm.align_items_dp(rep_items, clusters)


def build_chapter_insertions(
  vcs: Sequence[sm.VerseCommentaries],
  clusters: Sequence[sm.HostCluster],
) -> Tuple[Dict[int, List[Tuple[str, str]]], List[Tuple[int, int, float, str]]]:
  """Align ``vcs`` to ``clusters`` and return ``(insertions_by_cluster, low_score_warnings)``."""
  if not vcs or not clusters:
    return {}, []
  assign, scores = align_gaudiya_verses_to_clusters(vcs, clusters)
  by_cl: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
  low_scores: List[Tuple[int, int, float, str]] = []

  for vc, cj, sc in zip(vcs, assign, scores):
    if sc < 2.5 and (vc.commentaries or vc.mula_footnotes):
      low_scores.append((min(vc.verse_nums), cj, sc, vc.mula_raw[:70]))
    if vc.mula_footnotes:
      fn_lines = [f"[^{fid}]: {fbody}" for fid, fbody in vc.mula_footnotes.items()]
      by_cl[cj].append(("पादटिप्पनी (गौडीय-प्रस्तुतिः)", "\n\n".join(fn_lines)))
    for comm in vc.commentaries:
      by_cl[cj].append((comm.author, comm.text))

  return dict(by_cl), low_scores


def merge_index_provenance(gau_dir: str, sarva_dir: str, *, dry_run: bool = True) -> List[str]:
  """Copy English provenance notes from ``gauDIya-prastutiH/*/_index.md`` into ``sarva-prastutiH/*/_index.md``."""
  notes_by_sk: Dict[str, List[Tuple[str, str]]] = defaultdict(list)
  for f in sorted(glob.glob(os.path.join(gau_dir, "**", "_index.md"), recursive=True)):
    rel = os.path.relpath(f, gau_dir)
    if rel == "_index.md":
      continue
    parts = rel.split(os.sep)
    sk = parts[0]
    txt = open(f, encoding="utf-8").read()
    eng_blocks = [
      b.body_raw.strip()
      for b in parse_details(txt, recursive=True)
      if b.title.strip().lower() == "english" and b.body_raw.strip()
    ]
    if not eng_blocks:
      continue
    label = "/".join(parts[:-1])
    if sk == "10" and len(parts) == 3:
      sub = parts[1]
      m = re.match(r"^(\d+)", sub)
      target_sk = "10a" if (m and int(m.group(1)) <= 49) else "10b"
      notes_by_sk[target_sk].append((label, "\n\n".join(eng_blocks)))
    elif sk == "10":
      notes_by_sk["10a"].append((label, "\n\n".join(eng_blocks)))
    else:
      notes_by_sk[sk].append((label, "\n\n".join(eng_blocks)))

  updated: List[str] = []
  for target_sk, entries in sorted(notes_by_sk.items()):
    dest = os.path.join(sarva_dir, target_sk, "_index.md")
    if not os.path.exists(dest):
      continue
    orig = open(dest, encoding="utf-8").read()
    if "गौडीय-प्रस्तुतिः - English" in orig:
      continue
    chunks = []
    for label, body in entries:
      if len(entries) > 1:
        chunks.append(f"**{label}**\n\n{body}")
      else:
        chunks.append(body)
    block = sm.format_detail("गौडीय-प्रस्तुतिः - English", "\n\n".join(chunks))
    new_txt = orig.rstrip() + "\n\n" + block + "\n"
    updated.append(dest)
    if not dry_run:
      with open(dest, "w", encoding="utf-8") as fh:
        fh.write(new_txt)
  return updated


def run_pipeline(
  *,
  sarva_dir: str = SARVA_DEFAULT,
  gau_dir: str = GAU_DEFAULT,
  orig_backup_dir: Optional[str] = None,
  apply: bool = False,
  verify: bool = False,
) -> Dict[str, object]:
  host_map = discover_host_chapters(sarva_dir)
  verses_by_ch, subjects_by_ch, closing_by_ch, unhandled, stub_count = parse_all_gaudiya_chapters(gau_dir)

  missing_host = sorted(set(verses_by_ch.keys()) - set(host_map.keys()))
  missing_gau = sorted(set(host_map.keys()) - set(verses_by_ch.keys()))

  total_clusters = 0
  total_gau_verses = 0
  total_inserted_blocks = 0
  all_low_scores: List[Tuple[int, int, int, int, float, str]] = []
  header_counts: Counter = Counter()
  ver_failures: List[Tuple[str, sm.VerificationReport]] = []

  for ch_key in sorted(host_map.keys()):
    sk, ch = ch_key
    host_path = host_map[ch_key]
    src_path = (
      os.path.join(orig_backup_dir, os.path.relpath(host_path, sarva_dir))
      if orig_backup_dir
      else host_path
    )
    orig_md = open(src_path, encoding="utf-8").read()
    fm, tokens, clusters = sm.parse_wrapped_host_clusters(orig_md)
    total_clusters += len(clusters)

    vcs = verses_by_ch.get(ch_key, [])
    total_gau_verses += len(vcs)
    insertions, low_scores = build_chapter_insertions(vcs, clusters)

    for vnum, cj, sc, snip in low_scores:
      all_low_scores.append((sk, ch, vnum, cj, sc, snip))

    for blks in insertions.values():
      total_inserted_blocks += len(blks)
      for t, _ in blks:
        header_counts[t] += 1

    # Preserve Gauḍīya Sanskrit chapter subject inside chapter-top सर्वाष् टीकाः
    top_blocks: List[Tuple[str, str]] = []
    subjs = [s.strip() for s in subjects_by_ch.get(ch_key, []) if s.strip()]
    if subjs:
      # Deduplicate identical subject lines
      uniq_subjs = list(dict.fromkeys(subjs))
      top_blocks.append(("विषयः (गौडीय-प्रस्तुतिः)", "\n\n".join(uniq_subjs)))

    closing_blocks: List[Tuple[str, str]] = []
    cnotes = [n.strip() for n in closing_by_ch.get(ch_key, []) if n.strip()]
    if cnotes:
      closing_blocks.append(("पादटिप्पनी (गौडीय-प्रस्तुतिः)", "\n\n".join(cnotes)))

    merged_md = sm.insert_commentaries_into_wrapped_host(
      fm,
      tokens,
      insertions,
      rename_mula_to="मूलम् (गोरक्षपुरम्)",
      chapter_top_blocks=top_blocks,
      chapter_closing_blocks=closing_blocks,
    )

    if apply:
      with open(host_path, "w", encoding="utf-8") as fh:
        fh.write(merged_md)

    if verify:
      # Verify every inserted commentary's text appears in merged_md AND all host streams preserved
      expected_by_author: Dict[str, List[sm.CommentaryItem]] = defaultdict(list)
      for vc in vcs:
        for c in vc.commentaries:
          expected_by_author[c.author].append(c)
      rep = sm.verify_merged_markdown(
        merged_md,
        orig_host_md=orig_md,
        expected_mula_summary="मूलम् (गोरक्षपुरम्)",
        expected_commentaries=expected_by_author,
      )
      if not rep.ok:
        ver_failures.append((os.path.relpath(host_path, sarva_dir), rep))

  # Also rename bare मूलम् -> मूलम् (गोरक्षपुरम्) in non-chapter files (0/**, 05/09_hi.md)
  renamed_extra_files: List[str] = []
  host_set = set(host_map.values())
  for f in sorted(glob.glob(os.path.join(sarva_dir, "**", "*.md"), recursive=True)):
    if f in host_set:
      continue
    src_f = (
      os.path.join(orig_backup_dir, os.path.relpath(f, sarva_dir))
      if (orig_backup_dir and os.path.exists(os.path.join(orig_backup_dir, os.path.relpath(f, sarva_dir))))
      else f
    )
    txt = open(src_f, encoding="utf-8").read()
    new_txt = sm.rename_mulam_in_markdown(txt, new_title="मूलम् (गोरक्षपुरम्)")
    if new_txt != txt:
      renamed_extra_files.append(os.path.relpath(f, sarva_dir))
      if apply:
        with open(f, "w", encoding="utf-8") as fh:
          fh.write(new_txt)

  updated_indexes = merge_index_provenance(gau_dir, sarva_dir, dry_run=not apply)

  return {
    "host_chapters": len(host_map),
    "gau_chapters": len(verses_by_ch),
    "missing_host": missing_host,
    "missing_gau": missing_gau,
    "total_clusters": total_clusters,
    "total_gau_verses": total_gau_verses,
    "total_inserted_blocks": total_inserted_blocks,
    "stub_count": stub_count,
    "unhandled": unhandled,
    "low_scores": all_low_scores,
    "header_counts": header_counts,
    "ver_failures": ver_failures,
    "renamed_extra_files": renamed_extra_files,
    "updated_indexes": updated_indexes,
  }


def _strip_ws(s: str) -> str:
  return re.sub(r"\s+", "", s or "")


def _leaf_multiset(md_text: str, wrapper_titles: Sequence[str]) -> Counter:
  """Return a multiset of ``(title, stripped_body)`` for all non-wrapper leaf ``<details>`` blocks."""
  wset = set(wrapper_titles)
  c: Counter = Counter()
  for b in parse_details(md_text, skip_js_includes=True, recursive=True):
    t = b.title.strip()
    if t in wset:
      continue
    c[(t, _strip_ws(b.body_raw))] += 1
  return c


def run_abhaya_and_sampradaya_grouping(
  *,
  sarva_dir: str = SARVA_DEFAULT,
  abhaya_dir: str = ABHAYA_DEFAULT,
  orig_backup_dir: Optional[str] = None,
  apply: bool = False,
  verify: bool = False,
) -> Dict[str, object]:
  """Interleave ``gauDIyo_abhaya-charaNaH`` (3 blocks per verse) and group sampradāya wrappers."""
  host_map = discover_host_chapters(sarva_dir)
  wrapper_names = ("सर्वाष् टीकाः",) + SAMPRADAYA_GROUP_ORDER

  total_ac_chapters = 0
  total_ac_verses = 0
  total_ac_blocks = 0
  total_ch_top_blocks = 0
  low_scores: List[Tuple[int, int, List[int], int, float, str]] = []
  group_counts: Counter = Counter()
  ver_failures: List[Tuple[str, str]] = []

  for ch_key in sorted(host_map.keys()):
    sk, ch = ch_key
    host_path = host_map[ch_key]
    rel = os.path.relpath(host_path, sarva_dir)
    src_path = os.path.join(orig_backup_dir, rel) if orig_backup_dir else host_path
    orig_md = open(src_path, encoding="utf-8").read()

    fm, tokens, clusters = sm.parse_wrapped_host_clusters(orig_md)

    insertions: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
    top_blocks: List[Tuple[str, str]] = []
    expected_new_leafs: Counter = Counter()

    ac_path = os.path.join(abhaya_dir, f"{sk:02d}", f"{ch:02d}.md")
    if os.path.exists(ac_path):
      ac_raw = open(ac_path, encoding="utf-8").read()
      ch_top, entries = sm.parse_bbt_verse_markdown(ac_raw, author_prefix="अभय-चरणः")
      if entries or ch_top:
        total_ac_chapters += 1
      top_blocks.extend(ch_top)
      total_ch_top_blocks += len(ch_top)
      for t, b in ch_top:
        expected_new_leafs[(t, _strip_ws(b))] += 1

      if entries and clusters:
        rep_items = []
        for ent in entries:
          m_slp = sm.norm_dev_to_slp1(ent.devanagari)
          rep_items.append(
            sm.CommentaryItem(
              author="AC",
              text=ent.blocks[0][1],
              preceding_mula_raw=ent.devanagari,
              preceding_mula_slp1=m_slp,
              preceding_mula_4g=sm.make_4grams(m_slp),
              preceding_mula_nums=list(ent.verse_nums),
              trailing_nums=list(ent.verse_nums),
            )
          )
        assign, scores = sm.align_items_dp(rep_items, clusters)
        for ent, cj, sc in zip(entries, assign, scores):
          total_ac_verses += 1
          if sc < 2.5:
            low_scores.append((sk, ch, ent.verse_nums, cj, sc, ent.devanagari.splitlines()[0][:65] if ent.devanagari else ""))
          for t, b in ent.blocks:
            insertions[cj].append((t, b))
            expected_new_leafs[(t, _strip_ws(b))] += 1
            total_ac_blocks += 1

    merged_md = sm.insert_commentaries_into_wrapped_host(
      fm,
      tokens,
      dict(insertions),
      rename_mula_to="मूलम् (गोरक्षपुरम्)",
      chapter_top_blocks=top_blocks,
      subgroup_classifier=classify_bhagavatam_sampradaya,
      subgroup_order=SAMPRADAYA_GROUP_ORDER,
    )

    if apply:
      with open(host_path, "w", encoding="utf-8") as fh:
        fh.write(merged_md)

    for b in parse_details(merged_md, skip_js_includes=True, recursive=True):
      t = b.title.strip()
      if t in SAMPRADAYA_GROUP_ORDER or t.startswith("अभय-चरणः"):
        group_counts[t] += 1

    if verify:
      errs: List[str] = []
      if not sm.has_balanced_details(merged_md):
        errs.append("unbalanced_details")
      # Check no double-nested sampradaya wrappers & no bare मूलम्
      all_blks = parse_details(merged_md, skip_js_includes=True, recursive=True)
      for b in all_blks:
        bt = b.title.strip()
        if bt == "मूलम्":
          errs.append("bare_mulam")
          break
        if bt in SAMPRADAYA_GROUP_ORDER:
          for ch_b in parse_details(b.body_raw, skip_js_includes=True, recursive=False):
            if ch_b.title.strip() in SAMPRADAYA_GROUP_ORDER:
              errs.append(f"double_nested:{bt}->{ch_b.title.strip()}")
      # Exact leaf-block conservation: orig_leaves + expected_new_leafs == merged_leaves!
      orig_leaves = _leaf_multiset(orig_md, wrapper_names)
      merged_leaves = _leaf_multiset(merged_md, wrapper_names)
      expected_total = orig_leaves + expected_new_leafs
      if merged_leaves != expected_total:
        missing = expected_total - merged_leaves
        extra = merged_leaves - expected_total
        errs.append(f"leaf_diff:missing={sum(missing.values())},extra={sum(extra.values())}")
      if errs:
        ver_failures.append((rel, "; ".join(errs)))

  return {
    "host_chapters": len(host_map),
    "ac_chapters": total_ac_chapters,
    "ac_verses": total_ac_verses,
    "ac_blocks": total_ac_blocks,
    "ch_top_blocks": total_ch_top_blocks,
    "low_scores": low_scores,
    "group_counts": group_counts,
    "ver_failures": ver_failures,
  }


# ---------------------------------------------------------------------------
# Mādhva Commentaries (dvaitavedanta.in) Parser, Skandha Aligner & Reorg
# ---------------------------------------------------------------------------

MADHVA_SKANDHA_DIRS: Dict[int, Tuple[str, ...]] = {
  1: ("01_prathamaskandhaH",),
  2: ("02_dvitIyaskandhaH",),
  3: ("03_tRtIyaskandhaH",),
  4: ("04_chaturthaskandhaH",),
  5: ("05_panchamaskandhaH",),
  6: ("06_ShaShThaskandhaH",),
  7: ("07_saptamaskandhaH",),
  8: ("08_aShTamaskandhaH",),
  9: ("09_navamaskandhaH",),
  10: (
    "10_dashamaskandhasya_pUrvArdhaH_1",
    "11_dashamaskandhasya_pUrvArdhaH_2",
    "12_dashamaskandhasya_uttarArdhaH_1",
    "13_dashamaskandhasya_uttarArdhaH_2",
  ),
  11: ("14_ekAdashaskandhaH",),
  12: ("15_dvAdashaskandhaH",),
}

MADHVA_AUTHOR_ORDER: Tuple[str, ...] = (
  "मध्वाचार्यः (भागवत-तात्पर्यम्)",
  "विजयध्वजः (पद-रत्नावली)",
  "यादवार्यः (भागवत-प्रकाशिका)",
  "सत्यधर्मतीर्थः (भागवत-टिप्पनी)",
  "सत्याभिनवतीर्थः (दुर्घट-भाव-दीपिका)",
  "छलारी-शेषाचार्यः (भागवत-टिप्पनी)",
  "लिङ्गेरी-श्रीनिवासाचार्यः (भागवत-टिप्पनी)",
  "वंशपल्ली-श्रीनिवासतीर्थः (भागवत-टिप्पनी)",
  "ताम्रपर्णी-आनन्दतीर्थाचार्यः (प्रमेय-चन्द्रिका)",
  "व्यासतत्त्वज्ञः (मन्दनन्दिनी)",
  "चट्टी-व्याख्या (भागवत-टिप्पनी)",
  "सुमनोरञ्जिनी (गूढकर्तृका)",
  "पाङ्घरी-श्रीनिवासाचार्यः (विरोधोद्धारः)",
)

_MADHVA_HEADER_TABLE: Tuple[Tuple[re.Pattern, str], ...] = (
  (
    re.compile(
      r"^(?:##\s+\*{0,2}(?:तात्पर्यम्|व्तात्पर्यम्|श्रीमद्भागवततात्पर्यनिर्णयः)\*{0,2}\s*$|"
      r"\*{0,2}श्रीमद्[\s\-]*आनन्दतीर्थ\s*भगवत्पादाचार्यविरचितः\s+श्रीमद्भागवततात्पर्यनिर्णयः\*{0,2}\s*$|"
      r"\*{0,2}तात्पर्यम्\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "मध्वाचार्यः (भागवत-तात्पर्यम्)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}पदरत्नावली\*{0,2}\s*$|"
      r"\*{0,2}पदरत्नावली\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "विजयध्वजः (पद-रत्नावली)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}(?:भागवत)?प्रकाशिका\*{0,2}\s*$|"
      r"\*{0,2}(?:भागवत)?प्रकाशिका\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "यादवार्यः (भागवत-प्रकाशिका)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}(?:श्री)?सत्यधर्म(?:ीया|ा)?\*{0,2}(?:\s*[—–\-:]\s*(.+))?$|"
      r"\*{0,2}(?:श्री)?सत्यधर्म(?:ीया|ा)?\*{0,2}\s*[—–\-:]\s*(.*)$)"
    ),
    "सत्यधर्मतीर्थः (भागवत-टिप्पनी)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}दुर्घटभावदीपिका\*{0,2}(?:\s*[—–\-:]\s*(.+))?$|"
      r"\*{0,2}दुर्घटभावदीपिका\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "सत्याभिनवतीर्थः (दुर्घट-भाव-दीपिका)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}छलारी\*{0,2}\s*$|"
      r"\*{0,2}छलारी\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "छलारी-शेषाचार्यः (भागवत-टिप्पनी)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}लिङ्[गघ]ेरी\*{0,2}\s*$|"
      r"\*{0,2}लिङ्[गघ]ेरी\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "लिङ्गेरी-श्रीनिवासाचार्यः (भागवत-टिप्पनी)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}श्रीनिवासतीर्थीया\*{0,2}\s*$|"
      r"\*{0,2}श्रीनिवासतीर्थीया\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "वंशपल्ली-श्रीनिवासतीर्थः (भागवत-टिप्पनी)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}प्रमेयचन्द्रिका\*{0,2}\s*$|"
      r"\*{0,2}प्रमेयचन्द्रिका\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "ताम्रपर्णी-आनन्दतीर्थाचार्यः (प्रमेय-चन्द्रिका)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}मन्दनन्दिनी\*{0,2}\s*$|"
      r"\*{0,2}मन्दनन्दिनी\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "व्यासतत्त्वज्ञः (मन्दनन्दिनी)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}चट्टी\*{0,2}\s*$|"
      r"\*{0,2}चट्टी\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "चट्टी-व्याख्या (भागवत-टिप्पनी)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}सुमनोर[ञञ्च]्?चिनी\*{0,2}\s*$|###\s+\*{0,2}सुमनोरञ्जिनी\*{0,2}\s*$|"
      r"\*{0,2}सुमनोर[ञञ्च]्?[जच]िनी\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "सुमनोरञ्जिनी (गूढकर्तृका)",
  ),
  (
    re.compile(
      r"^(?:###\s+\*{0,2}विरो[धद]ोद्धारः?\*{0,2}\s*$|"
      r"\*{0,2}विरो[धद]ोद्धारः?\*{0,2}\s*[—–\-:]\s*(.+)$)"
    ),
    "पाङ्घरी-श्रीनिवासाचार्यः (विरोधोद्धारः)",
  ),
)

_MADHVA_AUTHOR_INTRO_RE = re.compile(
  r"^(?:###\s+)?\*{0,2}(?:॥\s*)?"
  r"(?:"
  r"श्रीमद्[\s\-]*आनन्दतीर्थ\s*भगवत्पादाचार्यविरचितः.*|"
  r"(?:श्रीमद्|श्री)?विजयध्वजतीर्थ(?:पूज्यचरण)?विरचित.*|"
  r"श्री\s*यादवार्यविरचिता.*|"
  r"अथ\s+श्रीमद्भागवतटिप्पणी.*|"
  r"अथ\s+श्रीचट्टी\s*विरचिता.*|"
  r"सत्याभिनवयतिकृता\s*|"
  r"श्रीसत्याभिनवतीर्थविरचिता.*|"
  r"श्रीसत्यधर्मयतिकृता\s+भागवतटिप्पणी.*|"
  r"श्रीव्यासतत्वज्ञविरचिता.*|"
  r"श्री\s*वंशपल्ली\s*श्रीनिवासतीर्थविरचिता.*|"
  r"ताम्रपर्णी\s*आनन्दतीर्थाचार्यविरचिता.*|"
  r"पाङ्घरी\s*श्रीनिवासाचार्यकृत.*|"
  r"श्रीमद्भागवत(?:दशमस्कन्धा?पूर्वार्ध)?व्याख्या\s*\(गूढकर्तृका\).*"
  r")\*{0,2}$"
)


def match_madhva_header(line: str) -> Optional[Tuple[str, str]]:
  """Match a Mādhva commentary heading or inline-dash header in ``dvaitavedanta.in`` files."""
  s = line.strip()
  if not s:
    return None
  for pat, canonical in _MADHVA_HEADER_TABLE:
    m = pat.match(s)
    if m:
      rest = next((g for g in m.groups() if g is not None), "").strip()
      # Clean unmatched leading/trailing ** left by e.g. `**पदरत्नावली- text**`
      if rest.endswith("**") and rest.count("**") % 2 == 1:
        rest = rest[:-2].rstrip()
      return canonical, rest
  return None


def is_madhva_author_intro_line(line: str) -> bool:
  """Return True for standalone opening author-attribution lines immediately above ``###`` headings."""
  s = line.strip()
  if not s or "इति " in s or "इति\u200c" in s:
    return False
  return bool(_MADHVA_AUTHOR_INTRO_RE.match(s))


def postprocess_madhva_body(author: str, body: str) -> str:
  """Strip outer all-bold ``**...**`` formatting on ``तात्पर्यम्`` paragraphs so prose renders cleanly."""
  if author != "मध्वाचार्यः (भागवत-तात्पर्यम्)":
    return body
  out_lines: List[str] = []
  for ln in body.splitlines():
    s = ln.strip()
    if s.startswith("**") and s.endswith("**") and len(s) > 4 and "**" not in s[2:-2]:
      out_lines.append(s[2:-2].strip())
    else:
      out_lines.append(ln)
  return "\n".join(out_lines).strip()


def parse_all_madhva_skandhas(
  madhva_sp_dir: str = MADHVA_SP_DEFAULT,
) -> Tuple[Dict[int, List[sm.DetailsMulaVerseGroup]], List[str]]:
  """Parse all 345 chapters under ``madhva-tAtparya-nirNayaH/sarva-prastutiH`` grouped by Skandha."""
  by_skandha: Dict[int, List[sm.DetailsMulaVerseGroup]] = {}
  unhandled_all: List[str] = []
  for sk, subdirs in sorted(MADHVA_SKANDHA_DIRS.items()):
    sk_groups: List[sm.DetailsMulaVerseGroup] = []
    for sub in subdirs:
      sub_path = os.path.join(madhva_sp_dir, sub)
      if not os.path.isdir(sub_path):
        continue
      for fn in sorted(os.listdir(sub_path)):
        if not fn.endswith(".md") or fn == "_index.md":
          continue
        fpath = os.path.join(sub_path, fn)
        rel = f"{sub}/{fn}"
        raw = open(fpath, encoding="utf-8").read()
        vgs, un = sm.parse_details_mula_multi_commentator(
          raw,
          match_header=match_madhva_header,
          is_author_intro_line=is_madhva_author_intro_line,
          postprocess_body=postprocess_madhva_body,
          source_file=rel,
        )
        sk_groups.extend(vgs)
        unhandled_all.extend(un)
    by_skandha[sk] = sk_groups
  return by_skandha, unhandled_all


_GIRIDHARA_COLOPHON_RE = re.compile(
  r"इति\s*श्रीवल्लभ.{10,450}?(?:बालप्रबोधिनी|बालबोधिनी|टीका\s+गोप्य).{5,260}?॥\s*[३६]\s*॥"
  r"(?:\s*इति\s+दशमपूर्वार्धटीका[^।\n]*॥)?",
  re.S,
)
_GIRIDHARA_COMM_CUE_RE = re.compile(
  r"इत्यन्वयः|इत्यर्थः|इति\s+भावः|इति\s+शेषः|इत्याशङ्क्य|तत्राह|अत्राह|व्याख्या|ननु\s+|"
  r"इति\s*श्रीवल्लभ|बालप्रबोधिनी|बालबोधिनी|पादसेवाधिकारि|आह\s*[—–\-]|वर्ण्यते\?"
)
GIRIDHARA_SKANDHA_SPEC: Dict[int, Tuple[str, Tuple[int, ...]]] = {
  10: ("10.md", tuple(range(1, 50))),
  12: ("12.md", tuple(range(1, 14))),
}

# Extra Southern-recension-only chapters in Vijayadhvaja's Skandha 10 (absent from Gorakhpur's 90-ch Skandha 10).
# Maps source_file relative to madhva_sp_dir -> (dest_subdir, dest_filename, TOML title, chapter_label).
MADHVA_EXTRA_CHAPTER_SPEC: Dict[str, Tuple[str, str, str, str]] = {
  "12_dashamaskandhasya_uttarArdhaH_1/02_panchAsho-dhyAyaH.md": (
    "10b",
    "50a_jarAsandhayuddham_1_mAdhvaH.md",
    "५०अ जरासन्धयुद्धम् १ (माध्व-पाठः)",
    "[माध्व-पाठे पञ्चाशोऽध्यायः]",
  ),
  "12_dashamaskandhasya_uttarArdhaH_1/03_ekapanchAsho-dhyAyaH.md": (
    "10b",
    "50b_jarAsandhayuddham_2_mAdhvaH.md",
    "५०आ जरासन्धयुद्धम् २ (माध्व-पाठः)",
    "[माध्व-पाठे एकपञ्चाशोऽध्यायः]",
  ),
  "12_dashamaskandhasya_uttarArdhaH_1/04_dvipanchAsho-dhyAyaH.md": (
    "10b",
    "50c_shRgAlavAsudevavadhaH_mAdhvaH.md",
    "५०इ शृगालवासुदेववधः (माध्व-पाठः)",
    "[माध्व-पाठे द्विपञ्चाशोऽध्यायः]",
  ),
  "12_dashamaskandhasya_uttarArdhaH_1/08_ShaTpanchAsho-dhyAyaH.md": (
    "10b",
    "52a_drupadabandhashravaNam_mAdhvaH.md",
    "५२अ द्रुपदबन्धश्रवणम् (माध्व-पाठः)",
    "[माध्व-पाठे षट्पञ्चाशोऽध्यायः]",
  ),
  "12_dashamaskandhasya_uttarArdhaH_1/17_panchaShaShThiradhyAyaH.md": (
    "10b",
    "59a_pArijAtaharaNam_1_mAdhvaH.md",
    "५९अ पारिजातहरणम् १ (माध्व-पाठः)",
    "[माध्व-पाठे पञ्चषष्ठोऽध्यायः]",
  ),
  "12_dashamaskandhasya_uttarArdhaH_1/18_ShaTShaShThiradhyAyaH.md": (
    "10b",
    "59b_pArijAtaharaNam_2_mAdhvaH.md",
    "५९आ पारिजातहरणम् २ (माध्व-पाठः)",
    "[माध्व-पाठे षट्षष्ठोऽध्यायः]",
  ),
  "12_dashamaskandhasya_uttarArdhaH_1/19_saptaShaShThiradhyAyaH.md": (
    "10b",
    "59c_pArijAtaharaNam_3_mAdhvaH.md",
    "५९इ पारिजातहरणम् ३ (माध्व-पाठः)",
    "[माध्व-पाठे सप्तषष्ठोऽध्यायः]",
  ),
  "13_dashamaskandhasya_uttarArdhaH_2/23_saptanavatitamo-dhyAyaH.md": (
    "10b",
    "86a_bhAratayuddhavarNanam_mAdhvaH.md",
    "८६अ भारतयुद्धवर्णनम् (माध्व-पाठः)",
    "[माध्व-पाठे सप्तनवतितमोऽध्यायः]",
  ),
}


def _extract_upstream_url(fpath: str) -> Optional[str]:
  if not os.path.exists(fpath):
    return None
  txt = open(fpath, encoding="utf-8").read(600)
  m = re.search(r'upstream_url\s*=\s*"([^"]+)"', txt)
  return m.group(1) if m else None


def run_madhva_and_reorganize(
  *,
  sarva_dir: str = SARVA_DEFAULT,
  madhva_sp_dir: str = MADHVA_SP_DEFAULT,
  giridhara_dir: Optional[str] = GIRIDHARA_DEFAULT,
  orig_backup_dir: Optional[str] = None,
  skandhas: Optional[Sequence[int]] = None,
  apply: bool = False,
  verify: bool = False,
) -> Dict[str, object]:
  """Merge Mādhva + Giridhara commentaries, rename मूलम्/हिन्दी/कन्नड, reorder all 6 wrappers, strip shloka headings."""
  host_map = discover_host_chapters(sarva_dir)
  madhva_by_sk, unhandled = parse_all_madhva_skandhas(madhva_sp_dir)

  # Group host chapters by skandha
  host_by_sk: Dict[int, List[Tuple[Tuple[int, int], str]]] = defaultdict(list)
  for ch_key in sorted(host_map.keys()):
    host_by_sk[ch_key[0]].append((ch_key, host_map[ch_key]))

  # Process one Skandha at a time to keep memory footprint low (<250 MiB)
  madhva_author_rank = {a: idx for idx, a in enumerate(MADHVA_AUTHOR_ORDER)}
  wrapper_names = ("सर्वाष् टीकाः",) + SAMPRADAYA_GROUP_ORDER

  total_m_verses = 0
  total_m_comms_parsed = 0
  total_m_inserted = 0
  total_giridhara_inserted = 0
  total_madhva_tat_skipped_existing = 0
  total_madhva_tat_gapfilled = 0
  total_vijayadhvaja_replaced = 0
  low_scores: List[Tuple[int, str, List[int], Tuple[int, int], int, float, str]] = []
  giridhara_low_scores: List[Tuple[int, int, List[int], int, float, str]] = []
  author_inserted_counts: Counter = Counter()
  group_counts: Counter = Counter()
  ver_failures: List[Tuple[str, str]] = []
  standalone_extra_chapters: List[Tuple[str, int]] = []
  sk_filter = set(skandhas) if skandhas else None

  for sk in sorted(host_by_sk.keys()):
    if sk_filter is not None and sk not in sk_filter:
      continue
    sk_parsed: Dict[Tuple[int, int], Tuple[str, str, List[Tuple[str, ...]], List[sm.HostCluster]]] = {}
    sk_clusters: List[sm.HostCluster] = []
    sk_loc: List[Tuple[Tuple[int, int], int]] = []
    sk_existing_tat_4g: List[frozenset[str]] = []
    sk_has_vijayadhvaja: List[bool] = []

    for ch_key, host_path in host_by_sk[sk]:
      rel = os.path.relpath(host_path, sarva_dir)
      src_path = os.path.join(orig_backup_dir, rel) if orig_backup_dir else host_path
      orig_md = open(src_path, encoding="utf-8").read()
      fm, tokens, clusters = sm.parse_wrapped_host_clusters(orig_md)
      sk_parsed[ch_key] = (orig_md, fm, tokens, clusters)
      cl_to_post = {
        tok[1].idx: tok[2] for tok in tokens if tok[0] == "WRAPPED_CLUSTER"
      }
      for cl in clusters:
        sk_clusters.append(cl)
        sk_loc.append((ch_key, cl.idx))
        tat_texts: List[str] = []
        has_vj = False
        for pblk, _ in cl_to_post.get(cl.idx, ()):
          if pblk is None:
            continue
          for inner in parse_details(pblk.raw, skip_js_includes=True, recursive=True):
            it_t = inner.title.strip()
            if it_t == "मध्वाचार्यः (भागवत-तात्पर्यम्)":
              tat_texts.append(inner.body_raw)
            elif it_t == "विजयध्वजः (पद-रत्नावली)":
              has_vj = True
        sk_existing_tat_4g.append(
          sm.make_4grams(sm.norm_dev_to_slp1(" ".join(tat_texts))) if tat_texts else frozenset()
        )
        sk_has_vijayadhvaja.append(has_vj)

    insertions_by_ch_cl: Dict[Tuple[int, int], Dict[int, Dict[str, List[str]]]] = defaultdict(
      lambda: defaultdict(lambda: defaultdict(list))
    )
    replace_by_ch_cl: Dict[Tuple[int, int], Dict[int, set[str]]] = defaultdict(lambda: defaultdict(set))

    # 1. Align and merge Giridhara (बाल-प्रबोधिनी) for Skandha 10 (1..49) & Skandha 12 (1..13)
    if giridhara_dir and sk in GIRIDHARA_SKANDHA_SPEC:
      g_fn, g_chs = GIRIDHARA_SKANDHA_SPEC[sk]
      g_path = os.path.join(giridhara_dir, g_fn)
      if os.path.exists(g_path):
        g_raw = open(g_path, encoding="utf-8").read()
        host_cl_by_ch = {ch: sk_parsed[(sk, ch)][3] for ch in g_chs if (sk, ch) in sk_parsed}
        g_by_ch = sm.parse_pothi_commentary_chapters(
          g_raw,
          host_cl_by_ch,
          g_chs,
          author="गिरिधरः (बाल-प्रबोधिनी)",
          colophon_re=_GIRIDHARA_COLOPHON_RE,
          comm_cue_re=_GIRIDHARA_COMM_CUE_RE,
          source_label="GIRIDHARA",
        )
        for ch_num, g_items in sorted(g_by_ch.items()):
          ch_cls = host_cl_by_ch.get(ch_num, ())
          if not g_items or not ch_cls:
            continue
          g_assign, g_scores = sm.align_items_dp(g_items, ch_cls)
          for git, local_idx, gsc in zip(g_items, g_assign, g_scores):
            if gsc < 1.5:
              giridhara_low_scores.append((sk, ch_num, git.trailing_nums, local_idx, gsc, git.text[:70]))
            insertions_by_ch_cl[(sk, ch_num)][local_idx][git.author].append(git.text)
            total_giridhara_inserted += 1

    # 2. Align and merge Mādhva commentaries per Mādhva chapter file against the Skandha's inverted index
    # (handles BOTH differing chapter boundaries AND reordered chapters in Skandha 10 Uttarārdha,
    # and deduplicates files whose scrape duplicated verses such as 03/01!)
    vgs = madhva_by_sk.get(sk, [])
    if vgs and sk_clusters:
      sk_inv = sm.build_cluster_4gram_index(sk_clusters)
      vgs_by_file: Dict[str, List[sm.DetailsMulaVerseGroup]] = defaultdict(list)
      for vg in vgs:
        vgs_by_file[vg.source_file].append(vg)

      for sf, flist in sorted(vgs_by_file.items()):
        # Deduplicate exact repeated verses inside a single scraped file (e.g. 03/01 scraped twice)
        seen_sig: set[str] = set()
        ded_vgs: List[sm.DetailsMulaVerseGroup] = []
        for vg in flist:
          sig = sm.norm_dev_to_slp1(vg.mula_raw)
          if len(sig) >= 25 and sig in seen_sig:
            continue
          if len(sig) >= 25:
            seen_sig.add(sig)
          ded_vgs.append(vg)

        rep_items: List[sm.CommentaryItem] = []
        for vg in ded_vgs:
          m_slp = sm.norm_dev_to_slp1(vg.mula_raw)
          first_comm_txt = vg.commentaries[0][1] if vg.commentaries else vg.mula_raw
          rep_items.append(
            sm.CommentaryItem(
              author="MADHVA_VERSE",
              text=first_comm_txt,
              preceding_mula_raw=vg.mula_raw,
              preceding_mula_slp1=m_slp,
              preceding_mula_4g=sm.make_4grams(m_slp),
              preceding_mula_nums=[],
              trailing_nums=[],
              pratika_slp1=sm.extract_pratika_slp1(first_comm_txt),
            )
          )

        assign, scores = sm.align_items_sparse_dp(rep_items, sk_clusters, inv_index=sk_inv)

        # Do NOT spray an entire extra Southern-recension chapter (0 genuine mūla matches in host Skandha)
        # across unrelated chapters — emit it as its own standalone extra chapter instead!
        strong_mula_matches = sum(
          1
          for it, gj in zip(rep_items, assign)
          if it.preceding_mula_4g
          and sm.set_containment(it.preceding_mula_4g, sk_clusters[gj].mula_4g) >= 0.45
        )
        if (sf in MADHVA_EXTRA_CHAPTER_SPEC or strong_mula_matches == 0) and ded_vgs:
          spec = MADHVA_EXTRA_CHAPTER_SPEC.get(sf)
          if spec is not None:
            dest_sub, dest_fn, ch_title, ch_lbl = spec
          else:
            dest_sub = f"{sk:02d}" if sk != 10 else "10b"
            dest_fn = f"madhva_extra_{os.path.basename(sf)}"
            ch_title = f"{os.path.splitext(os.path.basename(sf))[0]} (माध्व-पाठः)"
            ch_lbl = None
          up_url = _extract_upstream_url(os.path.join(madhva_sp_dir, sf))
          standalone_md = sm.render_standalone_commentary_chapter(
            ch_title,
            ded_vgs,
            subgroup_title="माध्व-टीकाः",
            upstream_url=up_url,
            chapter_label=ch_lbl,
            author_order=MADHVA_AUTHOR_ORDER,
          )
          dest_path = os.path.join(sarva_dir, dest_sub, dest_fn)
          standalone_extra_chapters.append((os.path.join(dest_sub, dest_fn), len(ded_vgs)))
          if apply:
            with open(dest_path, "w", encoding="utf-8") as fh:
              fh.write(standalone_md)
          continue

        for vg, gj, sc in zip(ded_vgs, assign, scores):
          total_m_verses += 1
          ch_key, local_idx = sk_loc[gj]
          if sc < 2.0 and vg.commentaries:
            snip = vg.mula_raw.splitlines()[0][:65] if vg.mula_raw else ""
            low_scores.append((sk, vg.source_file, vg.verse_nums, ch_key, local_idx, sc, snip))

          for auth, ctext in vg.commentaries:
            total_m_comms_parsed += 1
            if auth == "मध्वाचार्यः (भागवत-तात्पर्यम्)":
              c4 = sm.make_4grams(sm.norm_dev_to_slp1(ctext))
              already_present = False
              for dj in range(-2, 3):
                nj = gj + dj
                if 0 <= nj < len(sk_existing_tat_4g) and sk_existing_tat_4g[nj]:
                  if dj == 0 or (c4 and sm.set_containment(c4, sk_existing_tat_4g[nj]) >= 0.45):
                    if c4 and sm.set_containment(c4, sk_existing_tat_4g[nj]) >= 0.35:
                      already_present = True
                      break
                    if dj == 0 and len(c4) < 15:
                      already_present = True
                      break
              if already_present:
                total_madhva_tat_skipped_existing += 1
                continue
              total_madhva_tat_gapfilled += 1
            elif auth == "विजयध्वजः (पद-रत्नावली)" and sk_has_vijayadhvaja[gj]:
              replace_by_ch_cl[ch_key][local_idx].add(auth)
              sk_has_vijayadhvaja[gj] = False
              total_vijayadhvaja_replaced += 1

            insertions_by_ch_cl[ch_key][local_idx][auth].append(ctext)

    # Render, write, and verify every chapter of Skandha `sk` before releasing memory
    for ch_key, host_path in host_by_sk[sk]:
      rel = os.path.relpath(host_path, sarva_dir)
      orig_md, fm, tokens, _ = sk_parsed[ch_key]

      ch_insertions: Dict[int, List[Tuple[str, str]]] = {}
      expected_new_leafs: Counter = Counter()
      for local_idx, by_auth in insertions_by_ch_cl.get(ch_key, {}).items():
        ordered_auths = sorted(by_auth.keys(), key=lambda a: (madhva_author_rank.get(a, 999), a))
        pairs: List[Tuple[str, str]] = []
        for auth in ordered_auths:
          combined = "\n\n".join(by_auth[auth]).strip()
          if combined:
            pairs.append((auth, combined))
            expected_new_leafs[(auth, _strip_ws(combined))] += 1
            author_inserted_counts[auth] += 1
            total_m_inserted += 1
        if pairs:
          ch_insertions[local_idx] = pairs

      ch_replace = dict(replace_by_ch_cl.get(ch_key, {}))

      merged_md = sm.insert_commentaries_into_wrapped_host(
        fm,
        tokens,
        ch_insertions,
        rename_mula_to=None,
        rename_titles=BHAGAVATAM_RENAME_MAP,
        subgroup_classifier=classify_bhagavatam_sampradaya,
        subgroup_order=SAMPRADAYA_GROUP_ORDER,
        pre_leading_predicate=is_bhagavatam_pre_mula_title,
        leading_predicate=is_bhagavatam_mula_title,
        wrappers_after_leading=True,
        strip_shloka_headings=True,
        replace_titles_by_cluster=ch_replace,
      )

      if apply:
        with open(host_path, "w", encoding="utf-8") as fh:
          fh.write(merged_md)

      for b in parse_details(merged_md, skip_js_includes=True, recursive=True):
        t = b.title.strip()
        if t in SAMPRADAYA_GROUP_ORDER or t in ("मूलम्", "हिन्दी", "कन्नड"):
          group_counts[t] += 1

      if verify:
        errs: List[str] = []
        if not sm.has_balanced_details(merged_md):
          errs.append("unbalanced_details")
        all_blks = parse_details(merged_md, skip_js_includes=True, recursive=True)
        for b in all_blks:
          bt = b.title.strip()
          if bt in BHAGAVATAM_RENAME_MAP:
            errs.append(f"unrenamed:{bt}")
            break
          if bt in SAMPRADAYA_GROUP_ORDER:
            for ch_b in parse_details(b.body_raw, skip_js_includes=True, recursive=False):
              if ch_b.title.strip() in SAMPRADAYA_GROUP_ORDER:
                errs.append(f"double_nested:{bt}->{ch_b.title.strip()}")
        _, m_body = sm.strip_frontmatter(merged_md)
        for blk, seg in sm.split_details_and_gaps(m_body, skip_js_includes=True):
          if blk is None and sm._SHLOKA_NUM_HEADING_LINE_RE.search(seg):
            errs.append("remaining_shloka_heading")
            break
        orig_leaves: Counter = Counter()
        replaced_title_set = set().union(*ch_replace.values()) if ch_replace else set()
        for b in parse_details(orig_md, skip_js_includes=True, recursive=True):
          bt = b.title.strip()
          if bt in wrapper_names:
            continue
          if bt in replaced_title_set:
            continue
          bt_mapped = BHAGAVATAM_RENAME_MAP.get(bt, bt)
          orig_leaves[(bt_mapped, _strip_ws(b.body_raw))] += 1
        merged_leaves = _leaf_multiset(merged_md, wrapper_names)
        expected_total = orig_leaves + expected_new_leafs
        if merged_leaves != expected_total:
          missing = expected_total - merged_leaves
          extra = merged_leaves - expected_total
          errs.append(f"leaf_diff:missing={sum(missing.values())},extra={sum(extra.values())}")
        if errs:
          ver_failures.append((rel, "; ".join(errs)))

  # Also update non-chapter files (0/**, 05/09_hi.md, etc.): rename titles, group गोरक्षपुरानुवादः, strip shloka headings
  extra_files_updated: List[str] = []
  host_set = set(host_map.values())
  for f in ([] if sk_filter is not None else sorted(glob.glob(os.path.join(sarva_dir, "**", "*.md"), recursive=True))):
    if f in host_set:
      continue
    rel = os.path.relpath(f, sarva_dir)
    src_f = (
      os.path.join(orig_backup_dir, rel)
      if (orig_backup_dir and os.path.exists(os.path.join(orig_backup_dir, rel)))
      else f
    )
    orig_txt = open(src_f, encoding="utf-8").read()
    fm_e, toks_e, _ = sm.parse_wrapped_host_clusters(orig_txt)
    if any(k in orig_txt for k in BHAGAVATAM_RENAME_MAP) or sm._SHLOKA_NUM_HEADING_LINE_RE.search(orig_txt):
      new_txt = sm.insert_commentaries_into_wrapped_host(
        fm_e,
        toks_e,
        {},
        rename_mula_to=None,
        rename_titles=BHAGAVATAM_RENAME_MAP,
        subgroup_classifier=classify_bhagavatam_sampradaya,
        subgroup_order=SAMPRADAYA_GROUP_ORDER,
        pre_leading_predicate=is_bhagavatam_pre_mula_title,
        leading_predicate=is_bhagavatam_mula_title,
        wrappers_after_leading=True,
        strip_shloka_headings=True,
      )
      if new_txt != orig_txt:
        extra_files_updated.append(rel)
        if apply:
          with open(f, "w", encoding="utf-8") as fh:
            fh.write(new_txt)

  return {
    "host_chapters": len(host_map),
    "madhva_verses": total_m_verses,
    "madhva_comms_parsed": total_m_comms_parsed,
    "madhva_blocks_inserted": total_m_inserted,
    "giridhara_items_inserted": total_giridhara_inserted,
    "giridhara_low_scores": giridhara_low_scores,
    "madhva_tat_skipped_existing": total_madhva_tat_skipped_existing,
    "madhva_tat_gapfilled": total_madhva_tat_gapfilled,
    "vijayadhvaja_replaced": total_vijayadhvaja_replaced,
    "unhandled": unhandled,
    "low_scores": low_scores,
    "author_inserted_counts": author_inserted_counts,
    "group_counts": group_counts,
    "extra_files_updated": extra_files_updated,
    "standalone_extra_chapters": standalone_extra_chapters,
    "ver_failures": ver_failures,
  }


def run_regroup_only(
  sarva_dir: str = SARVA_DEFAULT,
  *,
  apply: bool = False,
  verify: bool = False,
) -> dict:
  """Idempotently regroup/reorder all ``सर्वाष् टीकाः`` blocks across ``sarva_dir``."""
  wrapper_names = set(SAMPRADAYA_GROUP_ORDER) | {"सर्वाष् टीकाः"}
  files_scanned = 0
  files_updated = 0
  ver_failures: List[Tuple[str, str]] = []
  for f in sorted(glob.glob(os.path.join(sarva_dir, "**", "*.md"), recursive=True)):
    files_scanned += 1
    rel = os.path.relpath(f, sarva_dir)
    orig_md = open(f, encoding="utf-8").read()
    if "सर्वाष् टीकाः" not in orig_md and not any(k in orig_md for k in BHAGAVATAM_RENAME_MAP):
      continue
    fm, tokens, _ = sm.parse_wrapped_host_clusters(orig_md)
    merged_md = sm.insert_commentaries_into_wrapped_host(
      fm,
      tokens,
      {},
      rename_mula_to=None,
      rename_titles=BHAGAVATAM_RENAME_MAP,
      subgroup_classifier=classify_bhagavatam_sampradaya,
      subgroup_order=SAMPRADAYA_GROUP_ORDER,
      pre_leading_predicate=is_bhagavatam_pre_mula_title,
      leading_predicate=is_bhagavatam_mula_title,
      wrappers_after_leading=True,
      strip_shloka_headings=True,
    )
    if merged_md != orig_md:
      files_updated += 1
      if apply:
        with open(f, "w", encoding="utf-8") as fh:
          fh.write(merged_md)
    if verify:
      errs: List[str] = []
      if not sm.has_balanced_details(merged_md):
        errs.append("unbalanced_details")
      orig_leaves = _leaf_multiset(orig_md, wrapper_names)
      merged_leaves = _leaf_multiset(merged_md, wrapper_names)
      if merged_leaves != orig_leaves:
        missing = orig_leaves - merged_leaves
        extra = merged_leaves - orig_leaves
        errs.append(f"leaf_diff:missing={sum(missing.values())},extra={sum(extra.values())}")
      if errs:
        ver_failures.append((rel, "; ".join(errs)))
  return {
    "files_scanned": files_scanned,
    "files_updated": files_updated,
    "ver_failures": ver_failures,
  }


def main() -> None:
  ap = argparse.ArgumentParser(description="Consolidate Bhāgavatam commentaries into sarva-prastutiH.")
  ap.add_argument(
    "--mode",
    choices=("gaudiya", "abhaya-and-group", "madhva-and-reorg", "regroup-only"),
    default="gaudiya",
  )
  ap.add_argument("--sarva-dir", default=SARVA_DEFAULT)
  ap.add_argument("--gau-dir", default=GAU_DEFAULT)
  ap.add_argument("--abhaya-dir", default=ABHAYA_DEFAULT)
  ap.add_argument("--madhva-sp-dir", default=MADHVA_SP_DEFAULT)
  ap.add_argument("--giridhara-dir", default=GIRIDHARA_DEFAULT)
  ap.add_argument("--orig-backup-dir", default=None)
  ap.add_argument("--skandhas", type=int, nargs="+", default=None)
  ap.add_argument("--apply", action="store_true")
  ap.add_argument("--verify", action="store_true")
  args = ap.parse_args()

  if args.mode == "regroup-only":
    stats = run_regroup_only(
      sarva_dir=args.sarva_dir,
      apply=args.apply,
      verify=args.verify,
    )
    print(
      f"Regroup-only: scanned={stats['files_scanned']}, updated={stats['files_updated']}, "
      f"ver_failures={len(stats['ver_failures'])}"
    )
    for rel, msg in stats["ver_failures"][:20]:
      print(f"  FAIL {rel}: {msg}")
    return

  if args.mode == "madhva-and-reorg":
    stats = run_madhva_and_reorganize(
      sarva_dir=args.sarva_dir,
      madhva_sp_dir=args.madhva_sp_dir,
      giridhara_dir=args.giridhara_dir,
      orig_backup_dir=args.orig_backup_dir,
      skandhas=args.skandhas,
      apply=args.apply,
      verify=args.verify,
    )
    print(
      f"Host chapters: {stats['host_chapters']}, Mādhva verse-groups: {stats['madhva_verses']}, "
      f"Mādhva comms parsed: {stats['madhva_comms_parsed']}, Giridhara items: {stats['giridhara_items_inserted']}, "
      f"Total inserted blocks: {stats['madhva_blocks_inserted']}, "
      f"Standalone extra chapters: {len(stats['standalone_extra_chapters'])}"
    )
    for rel_ex, n_vv in stats["standalone_extra_chapters"]:
      print(f"  EXTRA CHAPTER: {rel_ex} ({n_vv} verses)")
    print(
      f"Madhva तात्पर्यम्: skipped_existing={stats['madhva_tat_skipped_existing']}, "
      f"gapfilled={stats['madhva_tat_gapfilled']}, Vijayadhvaja replaced={stats['vijayadhvaja_replaced']}"
    )
    print(f"Unhandled lines in Mādhva source: {len(stats['unhandled'])}")
    for u in stats["unhandled"][:15]:
      print(f"  UNHANDLED: {u}")
    print(f"Mādhva low-score alignments (<2.0): {len(stats['low_scores'])}")
    for x in stats["low_scores"][:20]:
      print(f"  M_LOW sk={x[0]} {x[1]} v={x[2]} -> {x[3]} cl={x[4]} sc={x[5]:.2f} | {x[6]}")
    print(f"Giridhara low-score alignments (<1.5): {len(stats['giridhara_low_scores'])}")
    for x in stats["giridhara_low_scores"][:15]:
      print(f"  G_LOW sk={x[0]} ch={x[1]} v={x[2]} -> cl={x[3]} sc={x[4]:.2f} | {x[5]}")
    print("Inserted Mādhva commentary blocks by author:")
    for k, v in stats["author_inserted_counts"].most_common():
      print(f"  {v:6d}  {k}")
    print("Wrapper & renamed block counts:")
    for k, v in stats["group_counts"].most_common():
      print(f"  {v:6d}  {k}")
    print(f"Extra non-chapter files updated: {len(stats['extra_files_updated'])} {stats['extra_files_updated']}")
    if args.verify:
      print(f"Verification failures: {len(stats['ver_failures'])}")
      for rel, msg in stats["ver_failures"][:20]:
        print(f"  FAIL {rel}: {msg}")
    return

  if args.mode == "abhaya-and-group":
    stats = run_abhaya_and_sampradaya_grouping(
      sarva_dir=args.sarva_dir,
      abhaya_dir=args.abhaya_dir,
      orig_backup_dir=args.orig_backup_dir,
      apply=args.apply,
      verify=args.verify,
    )
    print(
      f"Host chapters: {stats['host_chapters']}, AC chapters: {stats['ac_chapters']}, "
      f"AC verse-groups: {stats['ac_verses']}, AC verse blocks: {stats['ac_blocks']}, "
      f"AC chapter-top blocks: {stats['ch_top_blocks']}"
    )
    print(f"Low-score alignments (<2.5): {len(stats['low_scores'])}")
    for x in stats["low_scores"][:20]:
      print(f"  AC_LOW sk={x[0]} ch={x[1]} v={x[2]} -> cl={x[3]} sc={x[4]:.2f} | {x[5]}")
    print("Wrapper & अभय-चरणः counts:")
    for k, v in stats["group_counts"].most_common():
      print(f"  {v:6d}  {k}")
    if args.verify:
      print(f"Verification failures: {len(stats['ver_failures'])}")
      for rel, msg in stats["ver_failures"][:20]:
        print(f"  FAIL {rel}: {msg}")
    return

  stats = run_pipeline(
    sarva_dir=args.sarva_dir,
    gau_dir=args.gau_dir,
    orig_backup_dir=args.orig_backup_dir,
    apply=args.apply,
    verify=args.verify,
  )
  print(f"Host chapters: {stats['host_chapters']}, GAU chapters: {stats['gau_chapters']}")
  print(f"Missing host: {stats['missing_host']}, Missing GAU: {stats['missing_gau']}")
  print(
    f"Host clusters: {stats['total_clusters']}, GAU verse-groups: {stats['total_gau_verses']}, "
    f"Inserted blocks: {stats['total_inserted_blocks']}, Skipped stubs: {stats['stub_count']}"
  )
  print(f"Unhandled pre-verse lines: {len(stats['unhandled'])}")
  for r, u in stats["unhandled"][:20]:
    print(f"  UNHANDLED [{r}]: {u[:100]}")
  print(f"Low-score alignments (<2.5): {len(stats['low_scores'])}")
  for x in stats["low_scores"][:30]:
    print(f"  LOW_SCORE sk={x[0]} ch={x[1]} v={x[2]} -> cl={x[3]} sc={x[4]:.2f} | {x[5]}")
  print(f"Distinct normalized summaries: {len(stats['header_counts'])}")
  for k, v in stats["header_counts"].most_common(35):
    print(f"  {v:6d}  {k}")
  print(f"Extra files with मूलम् renamed: {len(stats['renamed_extra_files'])}")
  print(f"Updated _index.md provenance files: {len(stats['updated_indexes'])}")
  if args.verify:
    print(f"Verification failures: {len(stats['ver_failures'])}")
    for rel, rep in stats["ver_failures"][:15]:
      print(f"  FAIL {rel}: balanced={rep.balanced} bare={rep.bare_mulam_count} empty={rep.empty_details} vp={rep.vp_stream_ok} mula={rep.mula_stream_ok} tr={rep.translation_stream_ok} missing={len(rep.missing_commentaries)}")


if __name__ == "__main__":
  main()
