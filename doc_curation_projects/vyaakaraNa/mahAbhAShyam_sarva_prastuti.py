"""Build and maintain the Mahābhāṣya sarva-prastutiH tree under vishvAsa/sanskrit.

Combines:
- Existing hand-curated विश्वास-प्रस्तुतिः in ``01_paspashAhnikam/`` (preserving all
  user glosses, emphasis marks, headings, and विश्वास-टिप्पनी blocks while fixing
  concrete text bugs).
- Clean Sanskrit mūla + Kaiyaṭa's Pradīpa + Nāgeśa's Uddyota for Āhnikas 1–2 from
  ``aShTAdhyAyI-com-data/mahabhashyam/{1,2}.txt``.
- Complete Sanskrit mūla for all 1,702 commented sūtras across Adhyāyas 1–8 from
  ``aShTAdhyAyI-com-data/sutraani/bhashya.txt`` & ``data.txt``.
- P. S. Subrahmanya Sastri's *Lectures on Patañjali's Mahābhāṣya* (Vols. I–VI,
  Āhnikas 1–28 / Adhyāyas 1–2) from the sister folder ``subrahmaNya-shAstrI/``.
- Pramāṇa (`indike.org/pramana`) ``Gemini 3.8 Flash`` English translation
  (``in.vedanga.vyakarana.astadhyayi-school.astadhyayi!mahabhasya~en-mt``, CC0 1.0)
  for Paspaśā, Pratyāhāra, and Adhyāyas 1–3 & 5–8.
- Fast batched local SLP1 ONNX hyphenation (``doc_curation.sanskrit.hyphenator``) on
  generated ``विश्वास-प्रस्तुतिः`` layers (leaving ``मूलम्`` unhyphenated).
"""

from __future__ import annotations

import argparse
import difflib
import json
import logging
import os
import re
import unicodedata
from collections import defaultdict
from pathlib import Path
from typing import Any

from doc_curation.md.content_processor.details import common as details_common
from doc_curation.sanskrit import hyphenator
from doc_curation.scraping.misc_sites import indike
from indic_transliteration import sanscript

logging.basicConfig(level=logging.INFO, format="%(levelname)s:%(name)s:%(message)s")
logger = logging.getLogger(__name__)

# Paths
MB_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/sanskrit/content/vyAkaraNam/pANinIyam/mUlAni/mahA-bhAShyam"
)
SARVA_DIR = MB_ROOT / "sarva-prastutiH"
BACKUP_DIR = Path("/tmp/opencode/mahA-bhAShyam_sarva-prastutiH_backup")
CHARUDEV_PATH = MB_ROOT / "Ahnika_1-9_Charudev Shastri.pdf.txt"
SUBRAHMANYA_DIR = MB_ROOT / "subrahmaNya-shAstrI"
ASHTADHYAYI_DATA_DIR = Path(
  "/home/vvasuki/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data"
)
HYPHEN_CACHE_PATH = Path("/tmp/opencode/mahabhashya_hyphen_map.json")

CHARUDEV_SUMMARY_TITLE = "चारुदेव-शास्त्री (हिन्दी)"

INDIKE_SA_REF = "in.vedanga.vyakarana.astadhyayi-school.astadhyayi!mahabhasya"
INDIKE_EN_REF = "in.vedanga.vyakarana.astadhyayi-school.astadhyayi!mahabhasya~en-mt"

DEV_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")

ADHYAYA_TITLES = {
  1: "+१ प्रथमोऽध्यायः",
  2: "+२ द्वितीयोऽध्यायः",
  3: "+३ तृतीयोऽध्यायः",
  4: "+४ चतुर्थोऽध्यायः",
  5: "+५ पञ्चमोऽध्यायः",
  6: "+६ षष्ठोऽध्यायः",
  7: "+७ सप्तमोऽध्यायः",
  8: "+८ अष्टमोऽध्यायः",
}

PADA_ORD = {
  1: "प्रथमः पादः",
  2: "द्वितीयः पादः",
  3: "तृतीयः पादः",
  4: "चतुर्थः पादः",
}

AHNIKA_ORD_DEV = {
  3: "तृतीयमाह्निकम् (वृद्ध्याह्निकम्)",
  4: "चतुर्थमाह्निकम्",
  5: "पञ्चममाह्निकम्",
  6: "षष्ठमाह्निकम्",
  7: "सप्तममाह्निकम्",
  8: "अष्टममाह्निकम्",
  9: "नवममाह्निकम्",
  10: "दशममाह्निकम्",
  11: "एकादशमाह्निकम्",
  12: "द्वादशमाह्निकम्",
  13: "त्रयोदशमाह्निकम्",
  14: "चतुर्दशमाह्निकम्",
  15: "पञ्चदशमाह्निकम्",
  16: "षोडशमाह्निकम्",
  17: "सप्तदशमाह्निकम्",
  18: "अष्टादशमाह्निकम्",
  19: "ऊनविंशमाह्निकम्",
  20: "विंशमाह्निकम्",
  21: "एकविंशमाह्निकम्",
  22: "द्वाविंशमाह्निकम्",
  23: "त्रयोविंशमाह्निकम्",
  24: "चतुर्विंशमाह्निकम्",
  25: "पञ्चविंशमाह्निकम्",
  26: "षड्विंशमाह्निकम्",
  27: "सप्तविंशमाह्निकम्",
  28: "अष्टाविंशमाह्निकम्",
}

# (ahnika_num, adhyaya, pada, start_sutra, end_sutra, subrahmanya_vol, start_line, end_line)
AHNIKA_SPECS: list[tuple[int, int, int, int, int, int, int, int]] = [
  (3, 1, 1, 1, 3, 1, 3777, 4745),
  (4, 1, 1, 4, 10, 2, 217, 1484),
  (5, 1, 1, 11, 26, 2, 1484, 3028),
  (6, 1, 1, 27, 44, 2, 3029, 4829),
  (7, 1, 1, 45, 55, 3, 288, 1811),
  (8, 1, 1, 56, 59, 3, 1812, 3636),
  (9, 1, 1, 60, 75, 3, 3637, 5862),
  (10, 1, 2, 1, 44, 4, 308, 1919),
  (11, 1, 2, 45, 63, 4, 1920, 2859),
  (12, 1, 2, 64, 73, 4, 2862, 4077),
  (13, 1, 3, 1, 11, 4, 4079, 5311),
  (14, 1, 3, 12, 93, 4, 5313, 6592),
  (15, 1, 4, 1, 2, 5, 353, 1228),
  (16, 1, 4, 3, 22, 5, 1229, 1876),
  (17, 1, 4, 23, 55, 5, 1878, 2848),
  (18, 1, 4, 56, 110, 5, 2849, 4038),
  (19, 2, 1, 1, 1, 5, 4041, 5043),
  (20, 2, 1, 2, 50, 5, 5045, 5913),
  (21, 2, 1, 51, 72, 5, 5915, 6687),
  (22, 2, 2, 1, 23, 5, 6689, 7408),
  (23, 2, 2, 24, 38, 6, 259, 1368),
  (24, 2, 3, 1, 17, 6, 1372, 2079),
  (25, 2, 3, 18, 45, 6, 2081, 2524),
  (26, 2, 3, 46, 73, 6, 2526, 3104),
  (27, 2, 4, 1, 61, 6, 3106, 4015),
  (28, 2, 4, 62, 85, 6, 4017, 4714),
]


def to_dev_digits(s: str | int) -> str:
  return str(s).translate(DEV_DIGITS)


def natural_loc_key(loc: str) -> tuple:
  parts = []
  for seg in re.split(r"(\d+)", loc):
    if seg.isdigit():
      parts.append((0, int(seg), ""))
    elif seg:
      parts.append((1, 0, seg))
  return tuple(parts)


def clean_devanagari_encoding(text: str) -> str:
  """Fix doubled ञ्ञ encoding artifact and ashtadhyayi.com markup brackets."""
  if not text:
    return ""
  # Non-overlapping replace fixes both single ञ (ञ्ञ->ञ) and genuine double ञ (ञ्ञ्ञ्ञ->ञ्ञ).
  s = text.replace("ञ्ञ", "ञ")
  # Clean ashtadhyayi.com sutra cross-refs: [[1.1.69]] -> (१.१.६९)
  s = re.sub(
    r"\[\[\s*(\d+\.\d+\.\d+)\s*\]\]",
    lambda m: f"({to_dev_digits(m.group(1))})",
    s,
  )
  # Clean <<...>> sutra quote markup -> ‘...’
  s = re.sub(r"<<([^<>]+)>>", r"‘\1’", s)
  # Clean any stray HTML-like pratīka tags if present
  s = re.sub(r"<[xy]>\s*(.*?)\s*</[xy]>", r"**\1**", s, flags=re.DOTALL)
  s = re.sub(r"<v>\s*(.*?)\s*</v>", r"**\1**", s, flags=re.DOTALL)
  s = re.sub(r"\\r\\n", "\n", s)
  return s.strip()


def clean_commentary_chunk(text: str) -> str:
  """Clean Pradīpa/Uddyota chunk from mahabhashyam/{1,2}.txt."""
  if not text:
    return ""
  s = text.strip()
  s = s.replace("ञ्ञ", "ञ")
  s = re.sub(r"<[xy]>\s*(.*?)\s*</[xy]>", lambda m: f"**{m.group(1).strip()}**", s, flags=re.DOTALL)
  s = re.sub(r"<v>\s*(.*?)\s*</v>", lambda m: f"**{m.group(1).strip()}**", s, flags=re.DOTALL)
  s = re.sub(
    r"\[\[\s*(\d+\.\d+\.\d+)\s*\]\]",
    lambda m: f"({to_dev_digits(m.group(1))})",
    s,
  )
  s = re.sub(r"<<([^<>]+)>>", r"‘\1’", s)
  # Normalize whitespace on each line while preserving paragraph newlines
  lines = [re.sub(r"[ \t]+", " ", ln).strip() for ln in s.splitlines()]
  return "\n\n".join(ln for ln in lines if ln)


def clean_bhashya_mula(text: str) -> str:
  """Clean a sūtra's bhāṣya from bhashya.txt for मूलम् (no hyphenation)."""
  s = clean_devanagari_encoding(text)
  s = re.sub(r"[ \t]+", " ", s)
  return s.strip()


def format_bhashya_vp(text: str, hyphen_map: dict[str, str]) -> str:
  """Format a bhāṣya segment for विश्वास-प्रस्तुतिः with hyphenation & readable breaks."""
  s = clean_bhashya_mula(text)
  if not s:
    return ""
  # Apply hyphenation map to long Devanagari tokens outside +++(...)+++
  if hyphen_map:
    s = _apply_token_map(s, hyphen_map)
  # Add clean paragraph breaks before adhikaraṇa / bhāṣya labels and double-daṇḍa topic breaks
  s = re.sub(r"\s+(?=\([^()]{3,45}(?:अधिकरणम्|भाष्यम्|वार्तिकम्|सूत्रम्)[^()]*\))", "\n\n", s)
  # Break long single-line runs (>450 chars) at ॥ boundaries into readable lines
  paras = []
  for para in s.split("\n\n"):
    para = para.strip()
    if not para:
      continue
    if len(para) > 450:
      # Insert hard line break (two spaces + newline) after ॥ followed by space and Devanagari
      para = re.sub(r"(॥)\s+(?=[\u0900-\u097f\(‘\"'-])", r"\1  \n", para)
    paras.append(para)
  return "\n\n".join(paras)


def _apply_token_map(text: str, hyphen_map: dict[str, str]) -> str:
  """Apply word->hyphenated_word map outside +++(...)+++ spans."""
  masks: dict[str, str] = {}

  def _mask(m: re.Match) -> str:
    k = f"§§M{len(masks)}§§"
    masks[k] = m.group(0)
    return k

  masked = re.sub(r"\+\+\+\(.*?\)\+\+\+", _mask, text, flags=re.DOTALL)
  out = re.sub(
    r"[\u0900-\u0963\u0966-\u097f]{10,}",
    lambda m: hyphen_map.get(m.group(0), m.group(0)),
    masked,
  )
  for k, v in masks.items():
    out = out.replace(k, v)
  return out


def build_hyphenation_map(texts: list[str], min_len: int = 10) -> dict[str, str]:
  """Batch-hyphenate all unique long Devanagari tokens using local SLP1 ONNX model."""
  cache: dict[str, str] = {}
  if HYPHEN_CACHE_PATH.exists():
    try:
      cache = json.loads(HYPHEN_CACHE_PATH.read_text(encoding="utf-8"))
    except Exception:
      cache = {}

  unique_tokens: set[str] = set()
  for txt in texts:
    if not txt:
      continue
    for tok in re.findall(r"[\u0900-\u0963\u0966-\u097f]{10,}", txt):
      if len(tok) >= min_len and tok not in cache:
        unique_tokens.add(tok)

  if unique_tokens:
    logger.info(
      "Hyphenating %d new unique Devanagari tokens (cache already has %d)...",
      len(unique_tokens),
      len(cache),
    )
    sorted_toks = sorted(unique_tokens)
    for idx, tok in enumerate(sorted_toks, 1):
      try:
        hyp = hyphenator.hyphenate_word(tok)
        # Validate: stripping hyphens/spaces shouldn't corrupt letters wildly;
        # neural_hyphene does sandhi splits so just ensure non-empty Devanagari output.
        if hyp and isinstance(hyp, str) and len(hyp) >= len(tok) - 2:
          cache[tok] = hyp
        else:
          cache[tok] = tok
      except Exception:
        cache[tok] = tok
      if idx % 2000 == 0:
        logger.info("  hyphenated %d / %d tokens...", idx, len(sorted_toks))
    HYPHEN_CACHE_PATH.parent.mkdir(parents=True, exist_ok=True)
    HYPHEN_CACHE_PATH.write_text(
      json.dumps(cache, ensure_ascii=False), encoding="utf-8"
    )
    logger.info("Saved hyphenation cache (%d tokens) to %s", len(cache), HYPHEN_CACHE_PATH)
  return cache


def norm_dev_only(s: str) -> str:
  """Strip everything except Devanagari letters for robust alignment."""
  return re.sub(r"[^\u0900-\u0963\u0966-\u097f]", "", s).replace("ञ्ञ", "ञ")


def norm_iast_to_dev_letters(s: str) -> str:
  """Transliterate IAST text to stripped Devanagari letters for cross-script alignment."""
  # Handle GRETIL conventions
  s_clean = re.sub(r"[^a-zA-ZāīūṛṝḷḹēōṃṁḥṅñṭḍṇśṣĀĪŪṚṜḶḸĒŌṂṀḤṄÑṬḌṆŚṢ\s]", " ", s)
  dev = sanscript.transliterate(s_clean.lower(), sanscript.IAST, sanscript.DEVANAGARI)
  return norm_dev_only(dev)


def short_opening_words(dev_text: str, max_words: int = 3, max_chars: int = 28) -> str:
  """Extract short Devanagari opening words for विश्वास-प्रस्तुतिः summary suffix."""
  # Strip +++(...)+++, markdown bold/bullets/quotes, leading sutra refs
  s = re.sub(r"\+\+\+\(.*?\)\+\+\+", " ", dev_text, flags=re.DOTALL)
  s = re.sub(r"^[#>*\-\s]+", "", s)
  s = re.sub(r"\([^()]*\)", " ", s)
  s = s.replace("**", "").replace("*", "").replace("‘", "").replace("’", "").replace("'", "").replace('"', "")
  words = [w.strip("।॥,.;:?—–-") for w in s.split()]
  words = [w for w in words if w and re.search(r"[\u0900-\u097f]", w)]
  out = []
  total = 0
  for w in words[:max_words]:
    if total + len(w) + (1 if out else 0) > max_chars and out:
      break
    out.append(w)
    total += len(w) + (1 if out else 0)
  return " ".join(out)


def render_details(summary: str, body: str, *, open_tag: bool = False) -> str:
  body = body.strip()
  # Guard against stray unbalanced <details or </details inside OCR'd text
  tag = "<details open>" if open_tag else "<details>"
  return f"{tag}<summary>{summary}</summary>\n\n{body}\n</details>"


def render_cluster(
  cluster_id: str,
  vp_body: str,
  mula_body: str,
  *,
  subrahmanya_body: str | None = None,
  charudev_body: str | None = None,
  gemini_body: str | None = None,
  kaiyata_body: str | None = None,
  nagesha_body: str | None = None,
  avatarika_subrahmanya: str | None = None,
  opening_hint: str | None = None,
) -> str:
  """Render one canonical Mahābhāṣya sarva-prastutiH cluster."""
  parts: list[str] = []

  if avatarika_subrahmanya and avatarika_subrahmanya.strip():
    av_inner = render_details("Subrahmanya Sastri - अवतारिका", avatarika_subrahmanya)
    parts.append(render_details("सर्वा अवतारिकाः", av_inner))

  opening = opening_hint if opening_hint is not None else short_opening_words(vp_body)
  vp_title = f"विश्वास-प्रस्तुतिः - {cluster_id}" + (f" {opening}" if opening else "")
  parts.append(render_details(vp_title, vp_body, open_tag=True))

  inner_tikas: list[str] = []
  if subrahmanya_body and subrahmanya_body.strip():
    inner_tikas.append(render_details("Subrahmanya Sastri", subrahmanya_body))
  if charudev_body and charudev_body.strip():
    inner_tikas.append(render_details(CHARUDEV_SUMMARY_TITLE, charudev_body))
  if gemini_body and gemini_body.strip():
    inner_tikas.append(render_details(indike.GEMINI_SUMMARY_TITLE, gemini_body))
  if mula_body and mula_body.strip():
    inner_tikas.append(render_details("मूलम्", mula_body))
  if kaiyata_body and kaiyata_body.strip():
    inner_tikas.append(render_details("कैयटः (प्रदीपः)", kaiyata_body))
  if nagesha_body and nagesha_body.strip():
    inner_tikas.append(render_details("नागेशः (उद्योतः)", nagesha_body))

  if inner_tikas:
    parts.append(render_details("सर्वाष् टीकाः", "\n\n".join(inner_tikas)))

  return "\n\n".join(parts)


# ---------------------------------------------------------------------------
# Subrahmanya Sastri OCR cleaner & slicer
# ---------------------------------------------------------------------------

def _strip_latin_diacritics(s: str) -> str:
  """Fold Latin diacritics to plain ASCII while preserving non-Latin scripts."""
  out = []
  for ch in s:
    if ord(ch) > 127 and "LATIN" in unicodedata.name(ch, ""):
      decomp = unicodedata.normalize("NFKD", ch)
      out.append("".join(c for c in decomp if not unicodedata.combining(c)))
    else:
      out.append(ch)
  return "".join(out)


_ASCII_RUNNING_HEADER_RE = re.compile(
  r"^(?:"
  r"\d{0,4}\s*[\.\-]?\s*(?:ILALL\s+)?LECTURES\s+(?:ON|IN|UN)\s+.*|"
  r"\d{0,4}\s*[\.\-]?\s*PASPAS['’`\s]*A?H?NIKA.*|"
  r"\d{0,4}\s*[\.\-]?\s*PRATYAHARAHNIKA.*|"
  r"\d{0,4}\s*[\.\-]?\s*VRDDHYAHNIKA.*|"
  r"\d{0,4}\s*[\.\-]?\s*(?:FIRST|SECOND|THIRD|FOURTH|FIFTH|SIXTH|SEVENTH|SEVENTI|EIGHTH|NINTH|TENTH|"
  r"ELEVENTH|TWELFTH|THIRTEENTH|FOURTEENTH|FIFTEENTH|SIXTEENTH|SEVENTEENTH|"
  r"EIGHTEENTH|NINETEENTH|TWENTIETH|TWENTY[- ]?(?:FIRST|SECOND|THIRD|FOURTH|FIFTH|SIXTH|SEVENTH|EIGHTH)|"
  r"AIINIKA|AHNIKA\s+TWENTY)\b.*|"
  r"\[\[\d+\]\]|"
  r"\d{1,4}\s*|"
  r"[.,;:!|`~*•·\-–—={}\[\]()'\"\\/#?]+|"
  r"[A-Za-z]\s*"
  r")$",
  re.IGNORECASE,
)

_LEADING_HEADER_STRIP_RE = re.compile(
  r"^(?:"
  r"\d{0,4}\s*[\.\-]?\s*LECTURES\s+(?:ON|IN|UN)\s+PAT[A-Z\s']+MAH[A-Z\s']+\s+|"
  r"\d{0,4}\s*[\.\-]?\s*(?:FOURTH|FIFTH|SIXTH|SEVENTH|SEVENTI|EIGHTH|NINTH|TENTH|"
  r"ELEVENTH|TWELFTH|THIRTEENTH|FOURTEENTH|FIFTEENTH|SIXTEENTH|SEVENTEENTH|"
  r"EIGHTEENTH|NINETEENTH|TWENTIETH|TWENTY[- ]?(?:FIRST|SECOND|THIRD|FOURTH|FIFTH|SIXTH|SEVENTH|EIGHTH))"
  r"\s+AHNIKA[^\u0900-\u097f]{0,80}?\d{1,3}\s+"
  r")",
  re.IGNORECASE,
)

_ROMAN_HEADING_RE = re.compile(r"^(I|II|III|IV|V|VI|VII|VIII|IX|X|XI|XII|XIII|XIV|XV)\.?$")


def clean_subrahmanya_lines(lines: list[str]) -> str:
  """Clean OCR running headers, page numbers, and stray artifacts from Subrahmanya Sastri."""
  cleaned: list[str] = []
  for raw in lines:
    s = raw.strip()
    if not s:
      continue
    s = s.replace("<details", "&lt;details").replace("</details", "&lt;/details")
    if _ROMAN_HEADING_RE.match(s):
      cleaned.append(f"**{s.rstrip('.')}.**")
      continue

    s_ascii = _strip_latin_diacritics(s)

    # First strip stuck-on running header prefix before Devanagari/prose on the same line
    m_lead = _LEADING_HEADER_STRIP_RE.match(s_ascii)
    if m_lead:
      # Map character offset safely by stripping the matching prefix length in original string
      # (NFKD folding of single Latin chars preserves 1:1 length with base letters unless multi-char)
      dev_idx = re.search(r"[\u0900-\u097f]", s)
      if dev_idx and dev_idx.start() >= 15:
        s = s[dev_idx.start() :].strip()
        s_ascii = _strip_latin_diacritics(s)

    if _ASCII_RUNNING_HEADER_RE.match(s_ascii):
      # Keep genuine prose lines that happen to contain Devanagari beyond a running header
      if re.search(r"[\u0900-\u097f]{4,}", s) and len(s) > 45 and not re.search(r"PRATYAHAR|VRDDHY|AHNIKA|PASPAS", s_ascii, re.I):
        pass
      else:
        continue

    # Strip "Ahnika ... ends" boilerplate lines
    if re.search(r"(?:ahnik|abnika|आह्निक).*\bends\b|VOLUME\s+[IVX]+\s+ENDS", s_ascii, re.I) and len(s) < 95:
      continue
    if re.match(r"^\((?:First|Second)\s+Adhyaya.*(?:ahnika|pada).*ends?\.?\)$", s_ascii, re.I):
      continue
    if len(s) <= 4 and not re.search(r"[\u0900-\u097f0-9a-zA-Z]{2,}", s):
      continue
    s = re.sub(r"[ \t]+", " ", s).strip()
    if not s:
      continue
    if (
      cleaned
      and not cleaned[-1].endswith((".", "!", "?", "।", "॥", ":", "**"))
      and not re.match(r"^(?:\*\*|NOTE|Note|NorE|\d+\.|[\u0900-\u097f])", s)
      and re.match(r"^[a-z]", s)
    ):
      cleaned[-1] = cleaned[-1] + " " + s
    else:
      cleaned.append(s)

  return "\n\n".join(cleaned).strip()


def split_subrahmanya_overview(cleaned_text: str) -> tuple[str, str]:
  """Split optional leading 'There are N topics...' overview from a sūtra's Subrahmanya lecture."""
  paras = [p.strip() for p in cleaned_text.split("\n\n") if p.strip()]
  if len(paras) < 2:
    return "", cleaned_text
  first = paras[0]
  if (
    re.match(
      r"^(?:Here |There are |Two |Three |Four |Five |Six |Seven |Eight |Nine |Ten |Eleven |Twelve |"
      r"This [aā]hnika|In this |Only one |It is discussed|is discussed here|First |Firstly )",
      first,
      re.I,
    )
    and re.search(r"\b(?:topics?|dealt with|discussed here|this s[uū]tra|this [aā]hnika)\b", first, re.I)
  ):
    ov_paras = [first]
    rest_idx = 1
    while rest_idx < len(paras) - 1 and re.match(r"^\(\d+\)", paras[rest_idx]):
      ov_paras.append(paras[rest_idx])
      rest_idx += 1
    return "\n\n".join(ov_paras), "\n\n".join(paras[rest_idx:])
  return "", cleaned_text


def extract_subrahmanya_sutras(
  sdata: list[dict[str, Any]], bhashya: dict[str, str]
) -> tuple[dict[str, tuple[str, str]], dict[int, list[str]]]:
  """Extract Subrahmanya Sastri lectures for all commented sūtras in Adhyāyas 1 & 2.

  Returns:
    sutra_map: ``"1.1.4" -> (overview_avatarika, cleaned_body)``
    vols: raw lines per volume 1..6 (reused for Āhnikas 1 & 2)
  """
  vols = {
    v: (SUBRAHMANYA_DIR / f"{v}.md").read_text(encoding="utf-8").splitlines()
    for v in range(1, 7)
  }

  bh_sutras_by_ap: dict[tuple[int, int], list[tuple[int, str]]] = defaultdict(list)
  for d in sdata:
    if d["a"] in ("1", "2") and (bhashya.get(d["i"]) or "").strip():
      bh_sutras_by_ap[(int(d["a"]), int(d["p"]))].append((int(d["n"]), d["s"]))

  sutra_map: dict[str, tuple[str, str]] = {}
  total_expected = 0
  total_matched = 0

  for ahn, a, p, n1, n2, vol, l1, l2 in AHNIKA_SPECS:
    lines = vols[vol][l1 - 1 : l2]
    expected = [(n, s) for n, s in bh_sutras_by_ap[(a, p)] if n1 <= n <= n2]
    total_expected += len(expected)

    # Collect candidate sūtra header lines inside this āhnika
    cands: list[tuple[int, str, str, re.Match | None]] = []
    for idx, raw in enumerate(lines):
      s = raw.strip()
      if not s or len(s) > 165:
        continue
      if re.match(r"^\d+\.\s*(?:Under|Cf|This|In |The |See |By )", s):
        continue
      if re.search(r"LECTURES ON|LECTURES IN", s, re.I):
        continue
      # Skip all-caps running headers without parenthesized sūtra citation
      if (
        re.search(
          r"(?:FOURTH|FIFTH|SIXTH|SEVENTH|EIGHTH|NINTH|TENTH|ELEVENTH|TWELFTH|"
          r"THIRTEENTH|FOURTEENTH|FIFTEENTH|SIXTEENTH|SEVENTEENTH|EIGHTEENTH|"
          r"NINETEENTH|TWENTIETH|TWENTY|ĀHNIKA|AHNIKA|VRDDHY|AIINIKA).*[A-Z]{4}",
          s,
        )
        and not re.search(r"\(\s*[12I]\s*[-,\.]\s*[1-48]\s*[-,\.]\s*\d", s)
      ):
        continue
      m_num = re.search(r"\(\s*([12I])\s*[-,\.]\s*([1-48])\s*[-,\.]\s*(\d{1,3})\s*\)", s)
      dev = norm_dev_only(s)
      # Skip obvious English prose lines (unless they end with a sūtra citation and aren't a long sentence)
      is_english_sentence = bool(
        re.match(r"^(?:The |In |By |If |This |That |Note|NOTE|NorE|Since |For |Here |There |When |Where |What |Why |How |Or |But |And )", s)
      )
      if is_english_sentence and not s.startswith("##"):
        continue
      if m_num or s.startswith("##") or (len(dev) >= 3 and len(s) < 90):
        cands.append((idx, s, dev, m_num))

    M, C = len(expected), len(cands)
    S = [[-1e9] * C for _ in range(M)]
    for i, (n, stext) in enumerate(expected):
      nd = norm_dev_only(stext)
      for j, (idx, s, dev, m_num) in enumerate(cands):
        sc = 0.0
        exact_num = False
        near_num = False
        other_pada_num = False
        if m_num:
          ca_s, cp_s, cn = m_num.group(1), m_num.group(2), int(m_num.group(3))
          ca = 1 if ca_s == "I" else int(ca_s)
          cp = 3 if (cp_s == "8" and p == 3) else int(cp_s)
          if ca == a and cp == p and cn == n:
            sc += 1.4
            exact_num = True
          elif ca == a and cp == p and abs(cn - n) <= 6:
            sc += 0.35
            near_num = True
          elif ca == a and cn == n:
            # Pada digit OCR error (e.g. (1, 2, 25) for (1, 3, 25) or (1, 1, 27) for (1, 4, 27))
            sc += 0.75
            near_num = True
          elif ca == a and abs(cn - n) <= 6:
            sc += 0.2
            other_pada_num = True
          else:
            other_pada_num = True
        dev_ratio = 0.0
        if dev and nd:
          dev_ratio = difflib.SequenceMatcher(None, nd, dev[: len(nd) + 8]).ratio()
          if nd in dev or (len(dev) >= 5 and dev in nd):
            dev_ratio = max(dev_ratio, 0.96)
          sc += dev_ratio * 1.3
        if s.startswith("##"):
          sc += 0.35
        # Guard against cross-reference citations of other pādas unless Devanagari matches very strongly
        if other_pada_num and dev_ratio < 0.78:
          continue
        # Accept strong match (exact sūtra number at end of short header OR strong Devanagari match)
        if exact_num and len(s) < 95:
          S[i][j] = max(sc, 1.35)
        elif dev_ratio >= 0.72 and (m_num or s.startswith("##") or len(s) < 65):
          S[i][j] = sc
        elif near_num and len(s) < 55 and not re.search(r"\b(?:is|are|was|the|from|under|by)\b", s, re.I):
          S[i][j] = max(sc, 0.95)

    # Global monotonic DP
    dp = [[0.0] * (C + 1) for _ in range(M + 1)]
    choice: list[list[tuple[str, int, int] | None]] = [[None] * (C + 1) for _ in range(M + 1)]
    for i in range(1, M + 1):
      for j in range(C + 1):
        best_v = dp[i - 1][j]
        best_c: tuple[str, int, int] = ("skip_s", i - 1, j)
        if j > 0 and dp[i][j - 1] > best_v:
          best_v = dp[i][j - 1]
          best_c = ("skip_c", i, j - 1)
        if j > 0 and S[i - 1][j - 1] > 0:
          v = dp[i - 1][j - 1] + S[i - 1][j - 1]
          if v > best_v:
            best_v = v
            best_c = ("match", i - 1, j - 1)
        dp[i][j] = best_v
        choice[i][j] = best_c

    matched_pairs: list[tuple[int, int]] = []  # (expected_idx, line_idx_in_ahnika)
    ci, cj = M, C
    while ci > 0 or cj > 0:
      ch = choice[ci][cj]
      if ch is None:
        break
      act, pi, pj = ch
      if act == "match":
        matched_pairs.append((pi, cands[pj][0]))
      ci, cj = pi, pj
    matched_pairs.reverse()
    total_matched += len(matched_pairs)

    # Slice lines between matched sūtra headers
    for k, (ei, start_idx) in enumerate(matched_pairs):
      end_idx = matched_pairs[k + 1][1] if k + 1 < len(matched_pairs) else len(lines)
      # Skip the sūtra heading line itself
      body_lines = lines[start_idx + 1 : end_idx]
      cleaned = clean_subrahmanya_lines(body_lines)
      if cleaned:
        overview, body = split_subrahmanya_overview(cleaned)
        sid = f"{a}.{p}.{expected[ei][0]}"
        sutra_map[sid] = (overview, body)

  logger.info(
    "Subrahmanya Sastri sūtra extraction (Adhyāyas 1–2): matched %d / %d commented sūtras",
    total_matched,
    total_expected,
  )
  return sutra_map, vols


# ---------------------------------------------------------------------------
# Charudev Shastri (Hindi translation + vivaraṇa, Āhnikas 1–9) cleaner & slicer
# ---------------------------------------------------------------------------

_CHARUDEV_RUNNING_HEADER_RE = re.compile(
  r"^(?:"
  r"[०-९\d]{1,4}\s*|"
  r"['’`\s]*(?:व्याकरण[\s\-]*म[हद]{1,2}ाभाष्य\S*|व्याकरण\s*महाभाष्य\S*)\s*|"
  r"['’`\s]*(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|यतुर्थ|पञ्चम|पचम|पश्चिम|षष्ठ|पठ|सप्तम|अष्टम|नवम|मवम|नंवम)\s*[आमा]?ह्?न?ि?क[ं\.\s]*|"
  r"RVIE\s*अष्टम\s*आह्निक\s*|"
  r"[.,;:!|`~*•·\-–—={}\[\]()'\"\\/#?।॥]+"
  r")$"
)

_CHARUDEV_TRAILING_HEADER_RE = re.compile(
  r"\s*(?:RVIE)?(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|यतुर्थ|पञ्चम|पचम|पश्चिम|षष्ठ|पठ|सप्तम|अष्टम|नवम|मवम|नंवम)\s*[आमा]?ह्निक[ं\.\s]*$"
)

_CHARUDEV_DEV_DIGITS_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

# (ahnika_num, start_sutra, end_sutra, sara_start_1b, sara_end_1b, body_start_1b, body_end_1b)
CHARUDEV_AHNIKA_3_9_SPECS: list[tuple[int, int, int, int, int, int, int]] = [
  (3, 1, 3, 2800, 2833, 2834, 4183),
  (4, 4, 10, 4184, 4241, 4242, 5701),
  (5, 11, 26, 5702, 5758, 5759, 6781),
  (6, 27, 44, 6782, 6833, 6834, 8242),
  (7, 45, 55, 8243, 8274, 8275, 9372),
  (8, 56, 59, 9373, 9408, 9409, 10988),
  (9, 60, 75, 10988, 11029, 11030, 12988),
]


def _drop_vertical_gutter_runs(lines: list[str]) -> list[str]:
  """Drop OCR vertical gutter-slice artifacts (runs of >=5 ultra-short lines)."""
  n = len(lines)
  keep = [True] * n
  i = 0
  while i < n:
    s = lines[i].strip()
    if 0 < len(s) <= 13 and not re.search(r"[।॥?]$", s):
      j = i
      while j < n:
        sj = lines[j].strip()
        if sj == "" or (len(sj) <= 13 and not re.match(r"^[१-९1-9]\.\s+", sj)):
          j += 1
        else:
          break
      nonempty = [lines[k].strip() for k in range(i, j) if lines[k].strip()]
      if len(nonempty) >= 5 and (sum(len(x) for x in nonempty) / len(nonempty)) <= 9.0:
        for k in range(i, j):
          keep[k] = False
      i = max(j, i + 1)
    else:
      i += 1
  return [lines[k] for k in range(n) if keep[k]]


def clean_charudev_lines(lines: list[str]) -> str:
  """Clean running headers, page numbers, and gutter artifacts from Charudev Shastri OCR."""
  filtered = _drop_vertical_gutter_runs(lines)
  cleaned: list[str] = []
  for raw in filtered:
    s = raw.strip()
    if not s:
      continue
    s = s.replace("<details", "&lt;details").replace("</details", "&lt;/details")
    s = s.replace("ञ्ञ", "ञ")
    if _CHARUDEV_RUNNING_HEADER_RE.match(s):
      continue
    # Strip trailing running header stuck onto a real line
    s = _CHARUDEV_TRAILING_HEADER_RE.sub("", s).strip()
    if not s or _CHARUDEV_RUNNING_HEADER_RE.match(s):
      continue
    # Drop colophon/ending boilerplate of an ahnika
    if re.search(r"(?:यहां|यहाँ).*(?:आह्निक).*(?:समाप्त हुआ)|आह्निक का अनुवाद समाप्त", s) and len(s) < 85:
      continue
    s = re.sub(r"[ \t]+", " ", s).strip()
    if len(s) <= 2 and not re.search(r"[\u0900-\u097f]{2}", s):
      continue
    cleaned.append(s)
  return "\n\n".join(cleaned).strip()


def extract_charudev_data(
  sdata: list[dict[str, Any]], bhashya: dict[str, str]
) -> tuple[list[str], dict[int, str], dict[str, str]]:
  """Extract Charudev Shastri Hindi data across Āhnikas 1–9.

  Returns:
    raw_lines: full lines of Charudev file (for Āhnikas 1–2 slicing)
    ahnika_saras: ``ahnika_num -> cleaned संक्षिप्त सार`` (Āhnikas 2–9)
    sutra_map: ``"1.1.n" -> cleaned Hindi lecture`` (Āhnikas 3–9)
  """
  raw_lines = CHARUDEV_PATH.read_text(encoding="utf-8").splitlines()

  ahnika_saras: dict[int, str] = {}
  # Āhnika 2 summary: L1108..L1128
  ahnika_saras[2] = clean_charudev_lines(raw_lines[1107:1129])

  s11 = [
    (int(d["n"]), d["s"])
    for d in sdata
    if d["a"] == "1" and d["p"] == "1" and (bhashya.get(d["i"]) or "").strip()
  ]

  sutra_map: dict[str, str] = {}
  total_expected = 0
  total_matched = 0

  for ahn, n1, n2, s1, s2, l1, l2 in CHARUDEV_AHNIKA_3_9_SPECS:
    sara_raw_lines = list(raw_lines[s1 - 1 : s2])
    if ahn == 9 and sara_raw_lines and "नवम आह्निक में प्रतिपादित विषय का संक्षिप्त सार" in sara_raw_lines[0]:
      marker = "नवम आह्निक में प्रतिपादित विषय का संक्षिप्त सार"
      sara_raw_lines[0] = sara_raw_lines[0][sara_raw_lines[0].index(marker) :]
    sara = clean_charudev_lines(sara_raw_lines)
    if sara:
      ahnika_saras[ahn] = sara

    expected = [(n, s) for n, s in s11 if n1 <= n <= n2]
    total_expected += len(expected)
    sub_lines = list(raw_lines[l1 - 1 : l2])
    if ahn == 8 and sub_lines and "नवम आह्निक में प्रतिपादित विषय का संक्षिप्त सार" in sub_lines[-1]:
      marker = "नवम आह्निक में प्रतिपादित विषय का संक्षिप्त सार"
      sub_lines[-1] = sub_lines[-1][: sub_lines[-1].index(marker)].strip()

    cands: list[tuple[int, str, str, re.Match | None]] = []
    for idx, raw in enumerate(sub_lines):
      s = raw.strip()
      if not s or len(s) > 135:
        continue
      s_num = s.translate(_CHARUDEV_DEV_DIGITS_TO_ASCII)
      m_num = re.search(
        r"[।|॥\(]\s*1\s*[।|॥,\.\-]\s*1\s*[।|॥,\.\-]\s*(\d{1,2})\s*[।|॥\)]",
        s_num,
      )
      dev = norm_dev_only(s)
      if m_num or (len(dev) >= 3 and len(s) < 60):
        cands.append((idx, s, dev, m_num))

    M, C = len(expected), len(cands)
    S = [[-1e9] * C for _ in range(M)]
    for i, (n, stext) in enumerate(expected):
      nd = norm_dev_only(stext)
      for j, (idx, s, dev, m_num) in enumerate(cands):
        sc = 0.0
        exact_num = False
        near_num = False
        if m_num:
          cn = int(m_num.group(1))
          if cn == n:
            sc += 1.6
            exact_num = True
          elif abs(cn - n) <= 1 and n == 17 and cn == 18:
            # Jointly headed उञः ऊँ ॥१|१|१८॥ (covers 1.1.17-18)
            sc += 1.5
            exact_num = True
          elif abs(cn - n) <= 2:
            sc += 0.35
            near_num = True
        r = difflib.SequenceMatcher(None, nd, dev[: len(nd) + 8]).ratio() if dev and nd else 0.0
        if nd and (nd in dev or (len(dev) >= 5 and dev in nd)):
          r = max(r, 0.96)
        sc += r * 1.3
        if exact_num or (r >= 0.78 and len(s) < 65) or (near_num and r >= 0.55):
          S[i][j] = sc

    dp = [[0.0] * (C + 1) for _ in range(M + 1)]
    choice: list[list[tuple[str, int, int] | None]] = [[None] * (C + 1) for _ in range(M + 1)]
    for i in range(1, M + 1):
      for j in range(C + 1):
        bv, bc = dp[i - 1][j], ("s", i - 1, j)
        if j > 0 and dp[i][j - 1] > bv:
          bv, bc = dp[i][j - 1], ("c", i, j - 1)
        if j > 0 and S[i - 1][j - 1] > 0 and dp[i - 1][j - 1] + S[i - 1][j - 1] > bv:
          bv, bc = dp[i - 1][j - 1] + S[i - 1][j - 1], ("m", i - 1, j - 1)
        dp[i][j], choice[i][j] = bv, bc

    matched_pairs: list[tuple[int, int]] = []
    ci, cj = M, C
    while ci > 0 or cj > 0:
      ch = choice[ci][cj]
      if ch is None:
        break
      act, pi, pj = ch
      if act == "m":
        matched_pairs.append((pi, cands[pj][0]))
      ci, cj = pi, pj
    matched_pairs.reverse()
    total_matched += len(matched_pairs)

    for k, (ei, start_idx) in enumerate(matched_pairs):
      end_idx = matched_pairs[k + 1][1] if k + 1 < len(matched_pairs) else len(sub_lines)
      cleaned = clean_charudev_lines(sub_lines[start_idx + 1 : end_idx])
      if cleaned:
        sutra_map[f"1.1.{expected[ei][0]}"] = cleaned

  logger.info(
    "Charudev Shastri sūtra extraction (1.1, Āhnikas 3–9): matched %d / %d commented sūtras",
    total_matched,
    total_expected,
  )
  return raw_lines, ahnika_saras, sutra_map


# ---------------------------------------------------------------------------
# Alignment helpers (splitting bhashya.txt & Subrahmanya Sastri across sub-sections)
# ---------------------------------------------------------------------------


def split_sanskrit_sentences(text: str) -> list[str]:
  """Split Sanskrit prose into daṇḍa/question-delimited sentences without splitting inside (...)."""
  if not text:
    return []
  masks: dict[str, str] = {}

  def _mask(m: re.Match) -> str:
    k = f"§§P{len(masks)}§§"
    masks[k] = m.group(0)
    return k

  masked = re.sub(r"\([^()]*\)", _mask, text.strip())
  parts = re.split(r"(?<=[।॥?])\s+", masked)
  out = []
  for p in parts:
    for k, v in masks.items():
      p = p.replace(k, v)
    p = p.strip()
    if p:
      out.append(p)
  return out


def _char_ngrams(s: str, n: int = 4) -> set[str]:
  if len(s) < n:
    return {s} if s else set()
  return {s[i : i + n] for i in range(len(s) - n + 1)}


def _opening_similarity(target_dev: str, cand_dev: str) -> float:
  if not target_dev or not cand_dev:
    return 0.0
  t = target_dev[:80]
  c = cand_dev[:100]
  g1 = _char_ngrams(t, 4)
  g2 = _char_ngrams(c, 4)
  if not g1 or not g2:
    return 0.0
  inter = len(g1 & g2)
  return inter / max(1, min(len(g1), len(g2)))


def split_bhashya_to_indike_sections(
  bhashya_text: str, indike_sa_sections: list[str]
) -> list[str]:
  """Split a sūtra's Devanagari bhāṣya monotonically to align with k indike SA sections."""
  k = len(indike_sa_sections)
  if k <= 1:
    return [bhashya_text.strip()]

  sents = split_sanskrit_sentences(bhashya_text)
  N = len(sents)
  if N <= k:
    # Fewer sentences than sections; distribute proportionally
    out = []
    for i in range(k):
      lo = (i * N) // k
      hi = ((i + 1) * N) // k
      out.append(" ".join(sents[lo:hi]) if hi > lo else "")
    return out

  # Precompute normalized opening windows of bhashya sentences
  sent_norms = [norm_dev_only(s) for s in sents]
  win_norms = []
  for i in range(N):
    # Window of 3 sentences starting at i (enough for 80+ Devanagari chars)
    win_norms.append("".join(sent_norms[i : min(N, i + 4)])[:120])

  sec_norms = [norm_iast_to_dev_letters(sec)[:100] for sec in indike_sa_sections]
  sec_lens = [max(1, len(norm_iast_to_dev_letters(sec))) for sec in indike_sa_sections]
  total_sec_len = sum(sec_lens)
  cum_ratios = []
  acc = 0
  for ln in sec_lens:
    cum_ratios.append(acc / total_sec_len)
    acc += ln

  # Find boundary indices b[0]=0 < b[1] < ... < b[k-1] < N via monotonic DP
  # Boundary i (for i in 1..k-1) aligns sec_norms[i] with win_norms[j]
  # Plus mild length-prior to prevent collapse on repeated short phrases
  sent_cum_len = [0]
  for sn in sent_norms:
    sent_cum_len.append(sent_cum_len[-1] + max(1, len(sn)))
  total_sent_len = max(1, sent_cum_len[-1])

  # Score choosing start sentence j for section i (1 <= i < k)
  def boundary_score(i: int, j: int) -> float:
    sim = _opening_similarity(sec_norms[i], win_norms[j])
    pos_ratio = sent_cum_len[j] / total_sent_len
    pos_pen = abs(pos_ratio - cum_ratios[i]) * 0.35
    return sim - pos_pen

  # DP over i = 1..k-1, j = i .. N - (k - i)
  prev_dp = {0: 0.0}
  back: list[dict[int, int]] = [{} for _ in range(k)]
  for i in range(1, k):
    cur_dp: dict[int, float] = {}
    j_min = i
    j_max = N - (k - i)
    for j in range(j_min, j_max + 1):
      bscore = boundary_score(i, j)
      best_val = -1e9
      best_p = -1
      for p_j, p_val in prev_dp.items():
        if p_j < j:
          val = p_val + bscore
          if val > best_val:
            best_val = val
            best_p = p_j
      cur_dp[j] = best_val
      back[i][j] = best_p
    prev_dp = cur_dp

  # Pick best ending j for section k-1
  best_last = max(prev_dp.items(), key=lambda kv: kv[1])[0]
  bounds = [0] * k
  bounds[k - 1] = best_last
  for i in range(k - 1, 1, -1):
    bounds[i - 1] = back[i][bounds[i]]
  bounds[0] = 0

  chunks = []
  for i in range(k):
    lo = bounds[i]
    hi = bounds[i + 1] if i + 1 < k else N
    chunks.append(" ".join(sents[lo:hi]).strip())

  # Shift any trailing parenthetical adhikaraṇa/bhāṣya/vārttika intro label from chunk i to chunk i+1
  trailing_label_re = re.compile(
    r"(\s*(?:\([^()]{3,65}(?:अधिकरणम्|भाष्यम्|वार्तिकम्|सूत्रम्)[^()]*\)\s*)+)$"
  )
  for i in range(k - 1):
    m = trailing_label_re.search(chunks[i])
    if m and chunks[i][: m.start()].strip():
      label = m.group(1).strip()
      chunks[i] = chunks[i][: m.start()].strip()
      chunks[i + 1] = label + " " + chunks[i + 1]
  return chunks


def split_subrahmanya_to_sections(
  sub_body: str, dev_sections: list[str]
) -> list[str]:
  """Split a sūtra's Subrahmanya Sastri lecture monotonically across k Devanagari sections."""
  k = len(dev_sections)
  if not sub_body or k <= 1:
    return [sub_body] + [""] * max(0, k - 1) if k >= 1 else []

  paras = [p.strip() for p in sub_body.split("\n\n") if p.strip()]
  N = len(paras)
  if N <= k:
    out = [""] * k
    for idx, p in enumerate(paras):
      out[min(idx, k - 1)] = p
    return out

  sec_norms = [norm_dev_only(s) for s in dev_sections]
  sec_grams = [_char_ngrams(sn, 5) for sn in sec_norms]
  sec_lens = [max(1, len(sn)) for sn in sec_norms]
  tot_sec = sum(sec_lens)
  cum_ratios = []
  acc = 0
  for ln in sec_lens:
    cum_ratios.append(acc / tot_sec)
    acc += ln

  # For each paragraph, compute affinity to each section via Devanagari quote 5-grams
  para_aff = []
  para_cum_len = [0]
  for p in paras:
    para_cum_len.append(para_cum_len[-1] + max(1, len(p)))
    dn = norm_dev_only(p)
    if len(dn) >= 8:
      pg = _char_ngrams(dn, 5)
      aff = [len(pg & sg) / max(1, len(pg)) for sg in sec_grams]
    else:
      aff = [0.0] * k
    para_aff.append(aff)
  tot_para = max(1, para_cum_len[-1])

  # Assign each paragraph p_idx to a monotonic section s_idx in 0..k-1 via Viterbi DP
  # State: dp[p_idx][s_idx] = max score
  dp = [[-1e9] * k for _ in range(N)]
  back = [[0] * k for _ in range(N)]
  for s in range(k):
    if s == 0:
      dp[0][s] = para_aff[0][s]
  for i in range(1, N):
    pos_r = para_cum_len[i] / tot_para
    for s in range(k):
      # Expected center ratio of section s
      sec_mid = cum_ratios[s] + 0.5 * (sec_lens[s] / tot_sec)
      prior = -0.08 * abs(pos_r - sec_mid)
      emit = para_aff[i][s] + prior
      # Can stay in s or transition from s-1 (or jump if needed)
      best_v = dp[i - 1][s] + emit
      best_prev = s
      if s > 0 and dp[i - 1][s - 1] + emit > best_v:
        best_v = dp[i - 1][s - 1] + emit
        best_prev = s - 1
      # Small penalty for skipping a section if needed
      for prev_s in range(0, max(0, s - 1)):
        cand_v = dp[i - 1][prev_s] + emit - 0.15 * (s - prev_s - 1)
        if cand_v > best_v:
          best_v = cand_v
          best_prev = prev_s
      dp[i][s] = best_v
      back[i][s] = best_prev

  # Backtrack from best ending state (prefer k-1 if close)
  end_s = max(range(k), key=lambda s: dp[N - 1][s])
  assign = [0] * N
  assign[N - 1] = end_s
  for i in range(N - 1, 0, -1):
    assign[i - 1] = back[i][assign[i]]

  grouped: list[list[str]] = [[] for _ in range(k)]
  for i, s in enumerate(assign):
    grouped[s].append(paras[i])
  return ["\n\n".join(g).strip() for g in grouped]


def align_chunks_to_clusters(
  chunks: list[dict[str, Any]], cluster_texts: list[str]
) -> list[tuple[str, str]]:
  """Align mahabhashyam/{1,2}.txt chunks (with pradeep & uddyot) monotonically to clusters."""
  k = len(cluster_texts)
  if k == 0:
    return []
  if not chunks:
    return [("", "")] * k
  if k == 1:
    pr = "\n\n".join(clean_commentary_chunk(c.get("pradeep", "")) for c in chunks if (c.get("pradeep") or "").strip())
    ud = "\n\n".join(clean_commentary_chunk(c.get("uddyot", "")) for c in chunks if (c.get("uddyot") or "").strip())
    return [(pr, ud)]

  # Match each chunk's bhashya monotonically to cluster_texts using 5-gram overlap
  cl_grams = [_char_ngrams(norm_dev_only(t), 5) for t in cluster_texts]
  N = len(chunks)
  aff = []
  for c in chunks:
    bn = norm_dev_only(c.get("bhashya", ""))
    bg = _char_ngrams(bn, 5)
    aff.append([len(bg & cg) / max(1, len(bg)) if bg else 0.0 for cg in cl_grams])

  dp = [[-1e9] * k for _ in range(N)]
  back = [[0] * k for _ in range(N)]
  dp[0][0] = aff[0][0]
  for i in range(1, N):
    for s in range(k):
      emit = aff[i][s]
      best_v = dp[i - 1][s] + emit
      best_prev = s
      if s > 0 and dp[i - 1][s - 1] + emit > best_v:
        best_v = dp[i - 1][s - 1] + emit
        best_prev = s - 1
      for prev_s in range(0, max(0, s - 1)):
        v = dp[i - 1][prev_s] + emit - 0.1 * (s - prev_s - 1)
        if v > best_v:
          best_v = v
          best_prev = prev_s
      dp[i][s] = best_v
      back[i][s] = best_prev

  end_s = max(range(k), key=lambda s: dp[N - 1][s])
  assign = [0] * N
  assign[N - 1] = end_s
  for i in range(N - 1, 0, -1):
    assign[i - 1] = back[i][assign[i]]

  out: list[tuple[str, str]] = []
  for s in range(k):
    pr_parts = []
    ud_parts = []
    for i, a in enumerate(assign):
      if a == s:
        p_txt = clean_commentary_chunk(chunks[i].get("pradeep", ""))
        u_txt = clean_commentary_chunk(chunks[i].get("uddyot", ""))
        if p_txt:
          pr_parts.append(p_txt)
        if u_txt:
          ud_parts.append(u_txt)
    out.append(("\n\n".join(pr_parts), "\n\n".join(ud_parts)))
  return out


# ---------------------------------------------------------------------------
# Pramāṇa (indike) loader & passage pairing
# ---------------------------------------------------------------------------


def load_indike_pair() -> tuple[dict[str, Any], dict[str, Any], dict[str, list[tuple[str, str, str]]]]:
  """Load Pramāṇa SA + EN-MT Mahābhāṣya and harmonize per-sūtra (loc, sa_text, en_text) tuples."""
  sa_doc = indike.fetch_doc_json(INDIKE_SA_REF)
  en_doc = indike.fetch_doc_json(INDIKE_EN_REF)

  sa_by_loc = {p["loc"]: p["text"] for p in sa_doc["passages"] if p.get("text")}
  en_by_loc = {p["loc"]: p["text"] for p in en_doc["passages"] if p.get("text")}

  # Group 1..8 passages by sūtra prefix (first 3 dot-components, e.g. "1.1.1" or "1.1.17-18")
  sa_by_sutra: dict[str, list[str]] = defaultdict(list)
  en_by_sutra: dict[str, list[str]] = defaultdict(list)

  for loc in sorted(sa_by_loc, key=natural_loc_key):
    parts = loc.split(".")
    if len(parts) >= 3 and parts[0].isdigit() and parts[0] != "0":
      sa_by_sutra[".".join(parts[:3])].append(loc)

  for loc in sorted(en_by_loc, key=natural_loc_key):
    parts = loc.split(".")
    if len(parts) >= 3 and parts[0].isdigit() and parts[0] != "0":
      en_by_sutra[".".join(parts[:3])].append(loc)

  paired_by_sutra: dict[str, list[tuple[str, str, str]]] = {}

  for s_key in sorted(set(sa_by_sutra) | set(en_by_sutra), key=natural_loc_key):
    sa_locs = sa_by_sutra.get(s_key, [])
    en_locs = en_by_sutra.get(s_key, [])
    if not en_locs:
      continue

    # Align EN locs with SA locs (handling parent-vs-child splits cleanly):
    # - If en_loc is in sa_by_loc -> 1:1
    # - If en_loc is prefix of multiple sa_locs (e.g. EN 1.1.1.3 vs SA 1.1.1.3.1..4) -> join SA children
    # - If multiple en_locs share a parent in sa_by_loc (e.g. EN 1.1.9.2.1..4 vs SA 1.1.9.2) -> join EN children under parent
    # First collapse EN children whose parent exists in SA (and parent itself not in EN)
    merged_en: list[tuple[str, str]] = []
    used_en: set[str] = set()
    for loc in en_locs:
      if loc in used_en:
        continue
      parent = ".".join(loc.split(".")[:-1])
      if loc not in sa_by_loc and parent in sa_by_loc and parent not in en_by_loc:
        sibs = [l for l in en_locs if l.startswith(parent + ".")]
        for s_l in sibs:
          used_en.add(s_l)
        merged_en.append((parent, "\n\n".join(en_by_loc[l].strip() for l in sibs)))
      else:
        used_en.add(loc)
        merged_en.append((loc, en_by_loc[loc].strip()))

    entries: list[tuple[str, str, str]] = []
    for loc, en_txt in merged_en:
      if loc in sa_by_loc:
        sa_txt = sa_by_loc[loc]
      else:
        children = [l for l in sa_locs if l.startswith(loc + ".")]
        if children:
          sa_txt = "\n\n".join(sa_by_loc[l] for l in children)
        else:
          sa_txt = ""
      entries.append((loc, sa_txt, en_txt))

    # Map combined sūtra keys like "1.1.17-18" -> assign to the first sūtra that has bhāṣya
    if "-" in s_key.split(".")[2]:
      a_s, p_s, rng = s_key.split(".")
      lo_s, hi_s = rng.split("-")
      first_key = f"{a_s}.{p_s}.{lo_s}"
      second_key = f"{a_s}.{p_s}.{hi_s}"
      # Store under first_key (caller checks both!)
      paired_by_sutra[s_key] = entries
      paired_by_sutra.setdefault(first_key, entries)
      paired_by_sutra.setdefault(f"__pair_of__{second_key}", [])
    else:
      paired_by_sutra[s_key] = entries

  return sa_doc, en_doc, paired_by_sutra


# ---------------------------------------------------------------------------
# Part 1: Fix & Enrich 01_paspashAhnikam/
# ---------------------------------------------------------------------------


def strip_vipra_to_mula(vp_text: str) -> str:
  """Fallback clean mūla from a विश्वास-प्रस्तुतिः paragraph (strips +++(...)+++ & markdown bullets)."""
  s = re.sub(r"\+\+\+\(.*?\)\+\+\+", "", vp_text, flags=re.DOTALL)
  s = re.sub(r"\*\*([^*]+)\*\*", r"\1", s)
  s = re.sub(r"^\s*[-*]\s+", "", s, flags=re.MULTILINE)
  s = re.sub(r"^\s*>\s?", "", s, flags=re.MULTILINE)
  s = re.sub(r"[ \t]+", " ", s)
  return s.strip()


def build_paspasa(
  en_doc: dict[str, Any],
  vols: dict[int, list[str]],
  charu_lines: list[str],
) -> None:
  """Fix & enrich all 12 files + _index.md of 01_paspashAhnikam/."""
  src_dir = BACKUP_DIR / "01_paspashAhnikam"
  dst_dir = SARVA_DIR / "01_paspashAhnikam"
  dst_dir.mkdir(parents=True, exist_ok=True)

  en_by_loc = {p["loc"]: p["text"].strip() for p in en_doc["passages"] if p.get("text")}

  # Load mahabhashyam/1.txt grouped by adhikarana_id (1..12)
  d1 = json.loads((ASHTADHYAYI_DATA_DIR / "mahabhashyam/1.txt").read_text(encoding="utf-8"))
  chunks_by_adh: dict[int, list[dict[str, Any]]] = defaultdict(list)
  for it in d1["data"]:
    chunks_by_adh[int(it["adhikarana_id"])].append(it)

  # Subrahmanya Sastri Vol 1 Āhnika 1: L1259..L2305
  vol1 = vols[1]
  paspasa_intro = clean_subrahmanya_lines(vol1[1259:1270])  # after 'पस्पशाह्निकम्' to before 'I'
  sub_body_all = clean_subrahmanya_lines(vol1[1270:2306])

  # Write 01_paspashAhnikam/_index.md
  idx_md = (
    '+++\n'
    'title = "+०१ पस्पशाह्निकम्"\n'
    'unicode_script = "devanagari"\n'
    '+++\n\n'
    + render_details("सर्वा अवतारिकाः", render_details("Subrahmanya Sastri - अवतारिका", paspasa_intro))
    + "\n"
  )
  (dst_dir / "_index.md").write_text(idx_md, encoding="utf-8")

  # Exact line spans in Vol 1 AND Charudev Shastri for each of the 12 adhikaraṇas
  # Format: adh_num -> (filename, sub_l1, sub_l2, charu_l1, charu_l2, indike_en_locs)
  # Note: adh 4, 5, 6 share printed page boundaries at L485..L577 in Charudev; handled cleanly below!
  PASPASA_MAP: list[tuple[int, str, int, int, int, int, list[str]]] = [
    (1, "01_shabda-svarUpa-nirNyaH.md", 1271, 1440, 84, 144, ["0.p1.pas_1", "0.p1.pas_2"]),
    (
      2,
      "02_shabda-shAstra-prayojanam.md",
      1440,
      1748,
      144,
      407,
      [
        "0.p1.pas_3",
        "0.p1.pas_4.1",
        "0.p1.pas_4.2",
        "0.p1.pas_4.3",
        "0.p1.pas_4.4",
        "0.p1.pas_4.5",
        "0.p1.pas_4.6",
        "0.p1.pas_4.7",
        "0.p1.pas_4.8",
        "0.p1.pas_4.9",
        "0.p1.pas_4.10",
        "0.p1.pas_4.11",
        "0.p1.pas_4.12",
        "0.p1.pas_4.13",
        "0.p1.pas_5",
      ],
    ),
    (3, "03_nirmANa-rItiH.md", 1748, 1790, 407, 485, ["0.p1.pas_6", "0.p1.pas_7"]),
    (4, "04_jAti-vyakti-padArtha-nirNayaH.md", 1790, 1798, 485, 494, ["0.p1.pas_8"]),
    (5, "05_shabdanityatA.md", 1798, 1807, 494, 503, ["0.p1.pas_9"]),
    (6, "06_dharmajanakatA.md", 1807, 1867, 495, 577, ["0.p1.pas_10.1"]),
    (7, "07_nityatA-paxa-nirNayaH.md", 1867, 1908, 577, 660, ["0.p1.pas_10.2"]),
    (8, "08_dharma-niyamaH.md", 1908, 1938, 660, 687, ["0.p1.pas_11"]),
    (9, "09_shabda-viSayaH.md", 1938, 2005, 687, 757, ["0.p1.pas_12"]),
    (10, "10_shabdajJNAna-dharmajanakatA.md", 2005, 2076, 757, 839, ["0.p1.pas_13"]),
    (11, "11_vyAkaraNam.md", 2076, 2178, 839, 959, ["0.p1.pas_14"]),
    (12, "12_varNopadeshaH.md", 2178, 2306, 959, 1096, ["0.p1.pas_15"]),
  ]

  # Pre-split Charudev shared page L494..L577 cleanly between adh 5 (नित्यता) and adh 6 (सिद्धे शब्दार्थसम्बन्धे)
  charu_5_6_raw = clean_charudev_lines(charu_lines[493:577])
  charu_5_text, charu_6_text = "", ""
  if charu_5_6_raw:
    p56 = [p.strip() for p in charu_5_6_raw.split("\n\n") if p.strip()]
    p5_list, p6_list = [], []
    for para in p56:
      if any(k in para for k in ["नित्यः शब्द", "क्या शब्द नित्य", "संग्रह ग्रन्थ", "नित्य\n", "है वा अनित्य"]):
        p5_list.append(para)
      else:
        p6_list.append(para)
    charu_5_text = "\n\n".join(p5_list).strip()
    charu_6_text = "\n\n".join(p6_list).strip()

  for adh_num, fname, sl1, sl2, cl1, cl2, en_locs in PASPASA_MAP:
    raw_file = (src_dir / fname).read_text(encoding="utf-8")
    fm_m = re.match(r"^\+\+\+\n.*?\n\+\+\+\n*", raw_file, flags=re.DOTALL)
    fm = fm_m.group(0).strip() if fm_m else f'+++\ntitle = "{fname}"\nunicode_script = "devanagari"\n+++'
    if "unicode_script" not in fm:
      fm = fm.replace("\n+++", '\nunicode_script = "devanagari"\n+++')
    body = raw_file[fm_m.end() :] if fm_m else raw_file

    # Pull out any trailing <details open><summary>विश्वास-टिप्पनी</summary> block
    tippani_blocks: list[str] = []
    for sp_start, sp_end, sp_title, _sp_body in reversed(details_common.parse_top_level_details(body)):
      if "विश्वास-टिप्पनी" in sp_title:
        tippani_blocks.insert(0, body[sp_start:sp_end].strip())
        body = body[:sp_start] + body[sp_end:]
    body = body.strip()

    # Apply the 3 exact bug fixes on hand-curated 01_paspashAhnikam files:
    if adh_num == 2:
      # Fix 1: restore omitted ऊहः bullet between रक्षार्थं and आगमः
      if "ऊहः" not in body:
        uha_line = (
          "- **ऊहः** खल्व् अपि । न सर्वैर् लिङ्गैर् न च सर्वाभिर् विभक्तिभिर् वेदे मन्त्रा निगदिताः । "
          "ते चावश्यं यज्ञ-गतेन यथा-यथं विपरिणमयितव्याः । तान् नावैयाकरणः शक्नोति यथा-यथं विपरिणमयितुम् । "
          "तस्माद् अध्येयं व्याकरणम् ॥  \n"
        )
        body = body.replace("- **आगमः**", uha_line + "- **आगमः**", 1)
      # Fix 2: literal \r\n on line 47
      body = body.replace("\\r\\n", "  \n")
    elif adh_num == 6:
      # Fix 3: remove duplicated trailing paragraph (which already opens 07_nityatA-paxa-nirNayaH.md with glosses)
      dup_idx = body.find("अथ कं पुनः पदार्थं मत्वा")
      if dup_idx != -1:
        body = body[:dup_idx].strip()

    # Slice the file into logical clusters matching headings / en_locs
    sub_text = clean_subrahmanya_lines(vol1[sl1 - 1 : sl2 - 1])
    adh_chunks = chunks_by_adh[adh_num]

    # Build (optional_heading, cluster_id, vp_text, gemini_text) units per adhikaraṇa
    units: list[tuple[str | None, str, str, str]] = []

    if adh_num == 1:
      # Split between केषां शब्दानाम् ... and अथ गौरित्यत्र कः शब्दः?
      cut = body.find("अथ गौरित्यत्र")
      vp1, vp2 = body[:cut].strip(), body[cut:].strip()
      units.append((None, "0.1", vp1, en_by_loc.get("0.p1.pas_1", "")))
      units.append((None, "0.2", vp2, en_by_loc.get("0.p1.pas_2", "")))

    elif adh_num == 2:
      # Split into:
      # 0.3 (मुख्यप्रयोजनानि)
      # 0.4.1..0.4.13 (13 गौणप्रयोजनानि)
      # 0.5 (## प्रयोजनवचनं कुतः?)
      cut_gauna = body.find("+++(एतदेवानुवदति")
      cut_kuta = body.find("## प्रयोजनवचनं कुतः?")
      vp_mukhya = body[:cut_gauna].strip()
      vp_gauna_block = body[cut_gauna:cut_kuta].strip()
      vp_kuta_full = body[cut_kuta:].strip()
      vp_kuta_lines = vp_kuta_full.splitlines()
      kuta_heading = vp_kuta_lines[0].strip()
      vp_kuta = "\n".join(vp_kuta_lines[1:]).strip()

      units.append(("## मुख्य-प्रयोजनानि", "0.3", vp_mukhya, en_by_loc.get("0.p1.pas_3", "")))

      # Split vp_gauna_block into its intro + 13 bullets (- **तेऽसुराः** .. - **सुदेवो असि वरुण**)
      gauna_parts = re.split(r"(?m)^(?=- \*\*)", vp_gauna_block)
      gauna_intro = gauna_parts[0].strip()
      gauna_items = [g.strip() for g in gauna_parts[1:] if g.strip()]
      assert len(gauna_items) == 13, f"Expected 13 gauna items, got {len(gauna_items)}"
      # First gauna item includes the list lead-in (matching indike 0.p1.pas_4.1!)
      gauna_items[0] = gauna_intro + "\n\n" + gauna_items[0]
      for idx_g, g_vp in enumerate(gauna_items, 1):
        h = "## गौण-प्रयोजनानि" if idx_g == 1 else None
        units.append((h, f"0.4.{idx_g}", g_vp, en_by_loc.get(f"0.p1.pas_4.{idx_g}", "")))

      units.append((kuta_heading, "0.5", vp_kuta, en_by_loc.get("0.p1.pas_5", "")))

    elif adh_num == 3:
      cut = body.find("अथैतस्मिञ् शब्दोपदेशे")
      vp1, vp2 = body[:cut].strip(), body[cut:].strip()
      units.append((None, "0.6", vp1, en_by_loc.get("0.p1.pas_6", "")))
      units.append((None, "0.7", vp2, en_by_loc.get("0.p1.pas_7", "")))

    else:
      # Adhikaranas 4..12: keep all existing ## / ### headings outside <details>
      # If there are no headings, single cluster; if headings exist, one cluster per heading section
      # (and keep Gemini aligned nicely: for single en_loc, attach to the whole adhikarana if 1 unit,
      #  or keep headings inside VP? WAIT: let's check headings in 06..12!)
      # In 06..12, there are 1–6 markdown headings (e.g. ## ज्ञानपक्षः, ## प्रयोगपक्षः, ## उभयपक्षः).
      # Putting ## headings OUTSIDE <details> splits 1 Gemini passage across sections OR we can split
      # Gemini proportionally/by anchor? Better: split body at top-level ## headings ONLY when we can
      # cleanly split Gemini too, OR keep one cluster per ## heading and align Gemini sentences?
      # Let's check: in 06..12, each file is only 335..4425 chars total!
      # Wait: splitting at ## headings into 2–4 clusters per file and keeping ## headings outside
      # <details> is WAY better for navigation, AND we can align Subrahmanya Sastri + Kaiyaṭa + Nāgeśa
      # + Gemini cleanly! Let's check: for Gemini (1 passage in 0.p1.pas_10.1..15), we can split
      # Gemini paragraphs cleanly by bilingual / sentence proportion OR keep 1 cluster per heading if
      # Gemini has matching paragraphs! Let's inspect how many paragraphs en_by_loc[0.p1.pas_10..15] has:
      # Even simpler and 100% lossless: split at ## headings into clusters, split Subrahmanya +
      # Kaiyaṭa + Nāgeśa via Sanskrit quote DP, and split Gemini paragraphs via bilingual DP
      # (or doc_curation.llm.proofreader.translation_aligner)!
      en_full = "\n\n".join(en_by_loc.get(loc, "") for loc in en_locs if en_by_loc.get(loc))
      sec_splits = re.split(r"(?m)^(#{2,4}\s+.+)$", body)
      sec_list: list[tuple[str | None, str]] = []
      cur_h: str | None = None
      for piece in sec_splits:
        piece = piece.strip()
        if not piece:
          continue
        if re.match(r"^#{2,4}\s+", piece):
          cur_h = piece
        else:
          sec_list.append((cur_h, piece))
          cur_h = None

      base_id = en_locs[0].replace("0.p1.pas_", "0.")
      if len(sec_list) <= 1:
        h, txt = sec_list[0] if sec_list else (None, body)
        units.append((h, base_id, txt, en_full))
      else:
        # Split Gemini English across sec_list monotonically using translation_aligner or paragraph proportion
        en_slices = _split_english_by_sanskrit_sections(en_full, [t for _, t in sec_list])
        for si, ((h, txt), en_sl) in enumerate(zip(sec_list, en_slices), 1):
          units.append((h, f"{base_id}.{si}", txt, en_sl))

    # Align Subrahmanya Sastri, Charudev Shastri, Mūlam, Kaiyaṭa, Nāgeśa across units
    vp_texts = [u[2] for u in units]
    sub_slices = split_subrahmanya_to_sections(sub_text, vp_texts)
    if adh_num == 5:
      charu_text = charu_5_text
    elif adh_num == 6:
      charu_text = charu_6_text
    else:
      charu_text = clean_charudev_lines(charu_lines[cl1 - 1 : cl2 - 1])
    charu_slices = split_subrahmanya_to_sections(charu_text, vp_texts)
    kn_slices = align_chunks_to_clusters(adh_chunks, vp_texts)

    # Also build clean Mūlam from mahabhashyam/1.txt chunks aligned to each cluster (fallback: strip_vipra_to_mula)
    mula_chunks_aligned = _align_mula_chunks_to_clusters(adh_chunks, vp_texts)

    out_parts = [fm]
    for idx_u, (heading, cid, vp_txt, en_txt) in enumerate(units):
      if heading:
        out_parts.append(heading)
      mula_txt = mula_chunks_aligned[idx_u] or strip_vipra_to_mula(vp_txt)
      pr_txt, ud_txt = kn_slices[idx_u]
      cluster_md = render_cluster(
        cid,
        vp_txt,
        mula_txt,
        subrahmanya_body=sub_slices[idx_u],
        charudev_body=charu_slices[idx_u],
        gemini_body=en_txt,
        kaiyata_body=pr_txt,
        nagesha_body=ud_txt,
      )
      out_parts.append(cluster_md)

    for tip in tippani_blocks:
      out_parts.append(tip)

    (dst_dir / fname).write_text("\n\n".join(out_parts) + "\n", encoding="utf-8")
    logger.info("Wrote 01_paspashAhnikam/%s (%d clusters)", fname, len(units))


def _align_mula_chunks_to_clusters(
  chunks: list[dict[str, Any]], cluster_texts: list[str]
) -> list[str]:
  """Align mahabhashyam/{1,2}.txt bhashya texts to clusters."""
  k = len(cluster_texts)
  if not chunks:
    return [""] * k
  if k == 1:
    return ["\n\n".join(clean_bhashya_mula(c.get("bhashya", "")) for c in chunks if (c.get("bhashya") or "").strip())]
  cl_grams = [_char_ngrams(norm_dev_only(t), 5) for t in cluster_texts]
  N = len(chunks)
  aff = []
  for c in chunks:
    bn = norm_dev_only(c.get("bhashya", ""))
    bg = _char_ngrams(bn, 5)
    aff.append([len(bg & cg) / max(1, len(bg)) if bg else 0.0 for cg in cl_grams])
  dp = [[-1e9] * k for _ in range(N)]
  back = [[0] * k for _ in range(N)]
  dp[0][0] = aff[0][0]
  for i in range(1, N):
    for s in range(k):
      emit = aff[i][s]
      best_v = dp[i - 1][s] + emit
      best_prev = s
      if s > 0 and dp[i - 1][s - 1] + emit > best_v:
        best_v = dp[i - 1][s - 1] + emit
        best_prev = s - 1
      for prev_s in range(0, max(0, s - 1)):
        v = dp[i - 1][prev_s] + emit - 0.1 * (s - prev_s - 1)
        if v > best_v:
          best_v = v
          best_prev = prev_s
      dp[i][s] = best_v
      back[i][s] = best_prev
  end_s = max(range(k), key=lambda s: dp[N - 1][s])
  assign = [0] * N
  assign[N - 1] = end_s
  for i in range(N - 1, 0, -1):
    assign[i - 1] = back[i][assign[i]]
  out = []
  for s in range(k):
    parts = [clean_bhashya_mula(chunks[i].get("bhashya", "")) for i, a in enumerate(assign) if a == s and (chunks[i].get("bhashya") or "").strip()]
    out.append("\n\n".join(parts))
  return out


def _split_english_by_sanskrit_sections(en_text: str, sa_sections: list[str]) -> list[str]:
  """Split an English translation string across k Sanskrit sections using local bilingual DP."""
  k = len(sa_sections)
  if not en_text or k <= 1:
    return [en_text] + [""] * max(0, k - 1)
  # Split English into sentences/lines
  lines = [ln.strip() for ln in en_text.splitlines() if ln.strip()]
  if len(lines) < k:
    lines = [s.strip() for s in re.split(r"(?<=[.!?])\s+", en_text.strip()) if s.strip()]
  N = len(lines)
  if N <= k:
    out = [""] * k
    for idx, ln in enumerate(lines):
      out[min(idx, k - 1)] = ln
    return out

  # Use length proportion + IAST/Sanskrit cognate stem overlap
  sa_lens = [max(1, len(norm_dev_only(s))) for s in sa_sections]
  tot_sa = sum(sa_lens)
  sa_mids = []
  acc = 0
  for ln in sa_lens:
    sa_mids.append((acc + 0.5 * ln) / tot_sa)
    acc += ln

  # Extract IAST/Sanskritized stems from each Sanskrit section
  sa_stems = []
  for s in sa_sections:
    iast = sanscript.transliterate(
      re.sub(r"\+\+\+\(.*?\)\+\+\+", " ", s, flags=re.DOTALL),
      sanscript.DEVANAGARI,
      sanscript.IAST,
    ).lower()
    stems = {re.sub(r"[^a-z]", "", w)[:5] for w in iast.split() if len(re.sub(r"[^a-z]", "", w)) >= 4}
    sa_stems.append(stems)

  line_cum = [0]
  for ln in lines:
    line_cum.append(line_cum[-1] + max(1, len(ln)))
  tot_en = max(1, line_cum[-1])

  dp = [[-1e9] * k for _ in range(N)]
  back = [[0] * k for _ in range(N)]
  dp[0][0] = 0.0
  for i in range(1, N):
    pos_r = line_cum[i] / tot_en
    en_stems = {re.sub(r"[^a-z]", "", w.lower())[:5] for w in lines[i].split() if len(re.sub(r"[^a-z]", "", w)) >= 4}
    for s in range(k):
      overlap = len(en_stems & sa_stems[s]) / max(1, len(en_stems)) if en_stems else 0.0
      emit = overlap * 0.6 - abs(pos_r - sa_mids[s]) * 0.5
      best_v = dp[i - 1][s] + emit
      best_prev = s
      if s > 0 and dp[i - 1][s - 1] + emit > best_v:
        best_v = dp[i - 1][s - 1] + emit
        best_prev = s - 1
      dp[i][s] = best_v
      back[i][s] = best_prev

  end_s = max(range(k), key=lambda s: dp[N - 1][s])
  assign = [0] * N
  assign[N - 1] = end_s
  for i in range(N - 1, 0, -1):
    assign[i - 1] = back[i][assign[i]]

  grouped: list[list[str]] = [[] for _ in range(k)]
  for i, s in enumerate(assign):
    grouped[s].append(lines[i])
  return ["\n\n".join(g).strip() for g in grouped]


# ---------------------------------------------------------------------------
# Part 2: Fix & Split 02_pratyAhArAhnikam/
# ---------------------------------------------------------------------------


def clean_pratyahara_raw(text: str) -> str:
  """Clean raw text from the backed-up 02_pratyAhArAhnikam/_index.md."""
  s = text.replace("अःथ्द्य;उण्", "अइउण्").replace("ञ्ञ", "ञ")
  # Strip Kielhorn/edition page tags like '-0-1-087- (1-1-1) ' or '(1-2-1) ' or '(3-0) '
  s = re.sub(r"(?m)^(?:-0-1-\d+-\s*)?(?:\(\d+-\d+(?:-\d+)?\)\s*)", "", s)
  # Re-join mid-sentence broken line wraps (line not ending in । ॥ ? - : followed by Devanagari)
  lines = [ln.strip() for ln in s.splitlines()]
  joined: list[str] = []
  for ln in lines:
    if not ln:
      continue
    if joined and not re.search(r"[।॥?\-:\"]$", joined[-1]) and re.match(r"^[\u0900-\u097f]", ln):
      joined[-1] = joined[-1] + " " + ln
    else:
      joined.append(ln)
  return "\n\n".join(joined)


def build_pratyahara(
  sa_doc: dict[str, Any],
  en_doc: dict[str, Any],
  vols: dict[int, list[str]],
  charu_lines: list[str],
  charu_saras: dict[int, str],
  hyphen_map: dict[str, str],
) -> None:
  """Fix & split 02_pratyAhArAhnikam/ into clean _index.md + 6 Śivasūtra files."""
  src_raw = (BACKUP_DIR / "02_pratyAhArAhnikam/_index.md").read_text(encoding="utf-8")
  dst_dir = SARVA_DIR / "02_pratyAhArAhnikam"
  dst_dir.mkdir(parents=True, exist_ok=True)

  sa_by_loc = {p["loc"]: p["text"].strip() for p in sa_doc["passages"] if p.get("text")}
  en_by_loc = {p["loc"]: p["text"].strip() for p in en_doc["passages"] if p.get("text")}

  # Load mahabhashyam/2.txt (clean Kaiyaṭa + Nāgeśa for अइउण्, chunks 0..46!)
  d2 = json.loads((ASHTADHYAYI_DATA_DIR / "mahabhashyam/2.txt").read_text(encoding="utf-8"))
  chunks_2_adh1 = [c for c in d2["data"][:47] if int(c.get("adhikarana_id", 0)) == 1 and (c.get("bhashya") or "").strip()]
  chunks_2_adh2 = [c for c in d2["data"][:47] if int(c.get("adhikarana_id", 0)) == 2 and (c.get("bhashya") or "").strip()]

  # Subrahmanya Sastri Vol 1 Āhnika 2: L2312..L3775
  vol1 = vols[1]
  prat_intro = clean_subrahmanya_lines(vol1[2312:2316])

  av_blocks = [render_details("Subrahmanya Sastri - अवतारिका", prat_intro)]
  if charu_saras.get(2):
    av_blocks.append(render_details("चारुदेव-शास्त्री - अवतारिका", charu_saras[2]))

  idx_md = (
    '+++\n'
    'title = "+०२ प्रत्याहाराह्निकम्"\n'
    'unicode_script = "devanagari"\n'
    '+++\n\n'
    + render_details("सर्वा अवतारिकाः", "\n\n".join(av_blocks))
    + "\n"
  )
  (dst_dir / "_index.md").write_text(idx_md, encoding="utf-8")

  raw_lines = src_raw.splitlines()

  # Locate exact line anchors inside raw 02_pratyAhArAhnikam/_index.md (1-based verified earlier)
  def slice_raw(l1: int, l2: int) -> str:
    # Skip any ## heading lines when extracting body text
    blk = [ln for ln in raw_lines[l1 - 1 : l2 - 1] if not ln.strip().startswith("##")]
    return clean_pratyahara_raw("\n".join(blk))

  # Locate exact Subrahmanya Sastri Vol 1 line ranges for the 6 Śivasūtra files
  rlrk_sub_start = 2590
  for i in range(2500, 2740):
    if re.search(r"ऋलृक्|ऋलक्|लृकारोपदेशः किमर्थः", vol1[i]):
      rlrk_sub_start = i + 1
      break

  FILES_SPEC: list[dict[str, Any]] = [
    {
      "file": "01_a-i-uN.md",
      "title": "०१ अइउण्",
      "sub_range": (2316, rlrk_sub_start),
      "charu_range": (1149, 1501),
      "sections": [
        (
          "## विवृतोपदेशप्रतिज्ञानिरूपणम्",
          "0.s1.1",
          slice_raw(12, 66),
          en_by_loc.get("0.p1.ss_1.1", ""),
          chunks_2_adh1,
        ),
        (
          "## वर्णसमाम्नाये जातिपक्षाधिकरणम्",
          "0.s1.2",
          slice_raw(67, 120),
          en_by_loc.get("0.p1.ss_1.2", ""),
          chunks_2_adh2,
        ),
      ],
    },
    {
      "file": "02_R-lRk.md",
      "title": "०२ ऋलृक्",
      "sub_range": (rlrk_sub_start, 2738),
      "charu_range": (1501, 1715),
      "sections": [
        (
          "## लृकारोपदेशप्रयोजननिरूपणम्",
          "0.s2",
          slice_raw(121, 171),
          en_by_loc.get("0.p1.ss_2", ""),
          [],
        ),
      ],
    },
    {
      "file": "03_e-oN_ai-auch.md",
      "title": "०३ एओङ्, ऐऔच्",
      "sub_range": (2738, 3114),
      "charu_range": (1715, 2084),
      "sections": [
        (
          "## सन्ध्यक्षरेष्व् अतपर-पाठ-निर्णयः",
          "0.s3-4.1",
          slice_raw(172, 224),
          en_by_loc.get("0.p1.ss_3-4.1", ""),
          [],
        ),
        (
          "## वर्णैकदेशविचारः",
          "0.s3-4.2",
          slice_raw(224, 274),
          en_by_loc.get("0.p1.ss_3-4.2", ""),
          [],
        ),
      ],
    },
    {
      "file": "04_ha-ya-va-raT.md",
      "title": "०४ हयवरट्",
      "sub_range": (3116, 3541),
      "charu_range": (2084, 2562),
      "sections": [],  # populated dynamically by splitting L275..L438 against indike 0.s5.1..0.s5.6
    },
    {
      "file": "05_laN.md",
      "title": "०५ लण्",
      "sub_range": (3541, 3695),
      "charu_range": (2562, 2746),
      "sections": [
        (
          "## व्याख्यानत इति परिभाषाधिकरणम्",
          "0.s6",
          slice_raw(439, 496),
          en_by_loc.get("0.p1.ss_6", ""),
          [],
        ),
      ],
    },
    {
      "file": "06_JNa-ma-Na-Na-nam_jha-bhaJN.md",
      "title": "०६ ञमङणनम्, झभञ्",
      "sub_range": (3695, 3775),
      "charu_range": (2746, 2800),
      "sections": [
        (
          "## ञमङणनम् - झभञ्",
          "0.s7-8.1",
          slice_raw(496, 515),
          en_by_loc.get("0.p1.ss_7-8.1", ""),
          [],
        ),
        (
          "## अक्षरशब्दनिर्वचनम्",
          "0.s7-8.2",
          slice_raw(516, 524),
          en_by_loc.get("0.p1.ss_7-8.2", ""),
          [],
        ),
        (
          "## अक्षर-समाम्नायोपदेश-प्रयोजनम्",
          "0.s7-8.3",
          slice_raw(525, len(raw_lines) + 1),
          en_by_loc.get("0.p1.ss_7-8.3", ""),
          [],
        ),
      ],
    },
  ]

  # Refine 03_e-oN_ai-auch.md split boundary using indike SA 0.s3-4.1 vs 0.s3-4.2
  eo_raw = slice_raw(172, 274)
  sa_eo1 = sa_by_loc.get("0.s3-4.1", "")
  sa_eo2 = "\n\n".join(sa_by_loc.get(f"0.s3-4.2.{i}", "") for i in range(1, 6))
  eo_parts = split_bhashya_to_indike_sections(eo_raw, [sa_eo1, sa_eo2])
  FILES_SPEC[2]["sections"] = [
    ("## सन्ध्यक्षरेष्व् अतपर-पाठ-निर्णयः", "0.s3-4.1", eo_parts[0], en_by_loc.get("0.p1.ss_3-4.1", ""), []),
    ("## वर्णैकदेशविचारः", "0.s3-4.2", eo_parts[1], en_by_loc.get("0.p1.ss_3-4.2", ""), []),
  ]

  # Populate 04_ha-ya-va-raT.md by aligning L275..L438 against indike 0.s5.1..0.s5.6
  hy_raw = slice_raw(275, 438)
  hy_sa_secs = [
    sa_by_loc.get("0.s5.1", ""),
    sa_by_loc.get("0.s5.2", ""),
    sa_by_loc.get("0.s5.3", ""),
    "\n\n".join(sa_by_loc.get(f"0.s5.4.{i}", "") for i in range(1, 5)),
    sa_by_loc.get("0.s5.5", ""),
    sa_by_loc.get("0.s5.6", ""),
  ]
  hy_headings = [
    "## हकारस्य द्विरुपदेशाधिकरणम्",
    "## रेफस्य परोपदेशविचारः",
    "## अयोगवाहोपदेशाधिकरणम्",
    "## वर्णानाम् अर्थवत्त्वविचारः",
    "## प्रत्याहारेऽनुबन्धानां ग्रहणाभावः",
    "## अन्तःस्थानाम् अण्सूपदेशः",
  ]
  hy_parts = split_bhashya_to_indike_sections(hy_raw, hy_sa_secs)
  FILES_SPEC[3]["sections"] = [
    (hy_headings[i], f"0.s5.{i+1}", hy_parts[i], en_by_loc.get(f"0.p1.ss_5.{i+1}", ""), [])
    for i in range(6)
  ]

  for spec in FILES_SPEC:
    sl1, sl2 = spec["sub_range"]
    cl1, cl2 = spec["charu_range"]
    sub_text = clean_subrahmanya_lines(vol1[sl1 - 1 : sl2 - 1])
    sub_overview, sub_body_rest = split_subrahmanya_overview(sub_text)
    charu_text = clean_charudev_lines(charu_lines[cl1 - 1 : cl2 - 1])
    secs = spec["sections"]
    sub_slices = split_subrahmanya_to_sections(sub_body_rest, [s[2] for s in secs])
    charu_slices = split_subrahmanya_to_sections(charu_text, [s[2] for s in secs])

    out_parts = [f'+++\ntitle = "{spec["title"]}"\nunicode_script = "devanagari"\n+++']
    for i, (heading, cid, mula_txt, en_txt, kn_chunks) in enumerate(secs):
      out_parts.append(heading)
      vp_txt = format_bhashya_vp(mula_txt, hyphen_map)
      pr_txt, ud_txt = ("", "")
      if kn_chunks:
        pr_txt, ud_txt = align_chunks_to_clusters(kn_chunks, [mula_txt])[0]
      out_parts.append(
        render_cluster(
          cid,
          vp_txt,
          mula_txt,
          subrahmanya_body=sub_slices[i],
          charudev_body=charu_slices[i],
          gemini_body=en_txt,
          kaiyata_body=pr_txt,
          nagesha_body=ud_txt,
          avatarika_subrahmanya=sub_overview if i == 0 else None,
        )
      )
    (dst_dir / spec["file"]).write_text("\n\n".join(out_parts) + "\n", encoding="utf-8")
    logger.info("Wrote 02_pratyAhArAhnikam/%s (%d clusters)", spec["file"], len(secs))


# ---------------------------------------------------------------------------
# Part 3: Grow Adhyāyas 1..8 (all 32 pādas, all 1,702 commented sūtras)
# ---------------------------------------------------------------------------


def render_sutra_section(
  sid: str,
  sutra_text: str,
  bhashya_raw: str,
  paired_indike: dict[str, list[tuple[str, str, str]]],
  sub_map: dict[str, tuple[str, str]],
  charu_map: dict[str, str],
  hyphen_map: dict[str, str],
) -> tuple[str, int]:
  """Render one sūtra (heading + 1..k clusters). Returns (markdown, cluster_count)."""
  mula_full = clean_bhashya_mula(bhashya_raw)
  heading = f"## {to_dev_digits(sid)} {sutra_text}"

  # Look up Pramāṇa paired SA/EN entries for this sūtra
  ind_entries = paired_indike.get(sid, [])
  sub_overview, sub_body = sub_map.get(sid, ("", ""))
  charu_body = charu_map.get(sid, "")

  if len(ind_entries) > 1 and all(e[1] for e in ind_entries):
    # Multi-section sūtra aligned to Pramāṇa sub-sections!
    mula_slices = split_bhashya_to_indike_sections(mula_full, [e[1] for e in ind_entries])
    sub_slices = split_subrahmanya_to_sections(sub_body, mula_slices)
    charu_slices = split_subrahmanya_to_sections(charu_body, mula_slices)
    clusters = []
    for idx, ((loc, _sa, en_txt), m_sl, s_sl, c_sl) in enumerate(
      zip(ind_entries, mula_slices, sub_slices, charu_slices)
    ):
      if not m_sl.strip():
        continue
      vp_sl = format_bhashya_vp(m_sl, hyphen_map)
      clusters.append(
        render_cluster(
          loc,
          vp_sl,
          m_sl,
          subrahmanya_body=s_sl,
          charudev_body=c_sl,
          gemini_body=en_txt,
          avatarika_subrahmanya=sub_overview if idx == 0 else None,
        )
      )
    return heading + "\n\n" + "\n\n".join(clusters), len(clusters)

  # Single-section sūtra (or Adhyāya 4 where indike is absent)
  en_full = "\n\n".join(e[2] for e in ind_entries if e[2]).strip()
  # For very long Adhyāya 4 sūtras (>4000 chars) with explicit (....अधिकरणम्) markers, split cleanly
  if not ind_entries and len(mula_full) > 4000:
    adh_parts = re.split(r"(?=\([^()]{3,45}अधिकरणम्\))", mula_full)
    adh_parts = [p.strip() for p in adh_parts if p.strip()]
    if len(adh_parts) > 1:
      # Merge tiny leading header-only piece (<120 chars) into next adhikarana
      if len(adh_parts[0]) < 120:
        adh_parts[1] = adh_parts[0] + " " + adh_parts[1]
        adh_parts = adh_parts[1:]
      clusters = []
      for idx, m_sl in enumerate(adh_parts, 1):
        vp_sl = format_bhashya_vp(m_sl, hyphen_map)
        clusters.append(
          render_cluster(
            f"{sid}.{idx}",
            vp_sl,
            m_sl,
            subrahmanya_body=sub_body if idx == 1 else None,
            charudev_body=charu_body if idx == 1 else None,
            avatarika_subrahmanya=sub_overview if idx == 1 else None,
          )
        )
      return heading + "\n\n" + "\n\n".join(clusters), len(clusters)

  vp_full = format_bhashya_vp(mula_full, hyphen_map)
  cl = render_cluster(
    sid,
    vp_full,
    mula_full,
    subrahmanya_body=sub_body,
    charudev_body=charu_body,
    gemini_body=en_full,
    avatarika_subrahmanya=sub_overview,
  )
  return heading + "\n\n" + cl, 1


def build_sutras(
  sdata: list[dict[str, Any]],
  bhashya: dict[str, str],
  paired_indike: dict[str, list[tuple[str, str, str]]],
  sub_map: dict[str, tuple[str, str]],
  charu_map: dict[str, str],
  charu_saras: dict[int, str],
  hyphen_map: dict[str, str],
) -> None:
  """Generate Adhyāyas 1..8 (Āhnika-split for Adhyāyas 1–2; Pāda files for Adhyāyas 3–8)."""
  # Group commented sūtras by (a, p)
  by_ap: dict[tuple[int, int], list[tuple[int, str, str]]] = defaultdict(list)
  for d in sdata:
    bh_txt = (bhashya.get(d["i"]) or "").strip()
    if bh_txt:
      by_ap[(int(d["a"]), int(d["p"]))].append((int(d["n"]), d["s"], bh_txt))

  total_sutras = 0
  total_clusters = 0

  # Adhyāyas 1 & 2: structured by Adhyāya / Pāda / Āhnika (Āhnikas 3..28)
  for a in (1, 2):
    a_dir = SARVA_DIR / str(a)
    a_dir.mkdir(parents=True, exist_ok=True)
    (a_dir / "_index.md").write_text(
      f'+++\ntitle = "{ADHYAYA_TITLES[a]}"\nunicode_script = "devanagari"\n+++\n',
      encoding="utf-8",
    )
    for p in (1, 2, 3, 4):
      p_dir = a_dir / f"{p:02d}"
      p_dir.mkdir(parents=True, exist_ok=True)
      (p_dir / "_index.md").write_text(
        f'+++\ntitle = "+{to_dev_digits(a)}.{to_dev_digits(p)} {PADA_ORD[p]}"\nunicode_script = "devanagari"\n+++\n',
        encoding="utf-8",
      )
      ap_specs = [sp for sp in AHNIKA_SPECS if sp[1] == a and sp[2] == p]
      ap_sutras = by_ap[(a, p)]
      covered: set[int] = set()
      for ahn, _, _, n1, n2, _, _, _ in ap_specs:
        items = [(n, s, bh) for n, s, bh in ap_sutras if n1 <= n <= n2]
        for n, _, _ in items:
          covered.add(n)
        fname = f"{ahn:02d}_{a}.{p}.{n1}-{a}.{p}.{n2}.md" if n1 != n2 else f"{ahn:02d}_{a}.{p}.{n1}.md"
        rng_dev = (
          f"{to_dev_digits(a)}.{to_dev_digits(p)}.{to_dev_digits(n1)}–{to_dev_digits(n2)}"
          if n1 != n2
          else f"{to_dev_digits(a)}.{to_dev_digits(p)}.{to_dev_digits(n1)}"
        )
        title = f"{to_dev_digits(f'{ahn:02d}')} {AHNIKA_ORD_DEV[ahn]} ({rng_dev})"
        parts = [f'+++\ntitle = "{title}"\nunicode_script = "devanagari"\n+++']
        if charu_saras.get(ahn):
          parts.append(
            render_details(
              "सर्वा अवतारिकाः",
              render_details("चारुदेव-शास्त्री - अवतारिका", charu_saras[ahn]),
            )
          )
        file_clusters = 0
        for n, stext, bh_txt in items:
          sid = f"{a}.{p}.{n}"
          md_sec, cl_cnt = render_sutra_section(
            sid, stext, bh_txt, paired_indike, sub_map, charu_map, hyphen_map
          )
          parts.append(md_sec)
          file_clusters += cl_cnt
          total_sutras += 1
        total_clusters += file_clusters
        (p_dir / fname).write_text("\n\n".join(parts) + "\n", encoding="utf-8")
        logger.info("Wrote %d/%02d/%s (%d sutras, %d clusters)", a, p, fname, len(items), file_clusters)
      # Verify no sūtra in (a, p) was missed by Āhnika ranges
      missed = [n for n, _, _ in ap_sutras if n not in covered]
      assert not missed, f"Uncovered sutras in {a}.{p}: {missed}"

  # Adhyāyas 3..8: clean Pāda files 01.md..04.md
  for a in range(3, 9):
    a_dir = SARVA_DIR / str(a)
    a_dir.mkdir(parents=True, exist_ok=True)
    (a_dir / "_index.md").write_text(
      f'+++\ntitle = "{ADHYAYA_TITLES[a]}"\nunicode_script = "devanagari"\n+++\n',
      encoding="utf-8",
    )
    for p in (1, 2, 3, 4):
      items = by_ap[(a, p)]
      title = f"{to_dev_digits(f'{p:02d}')} {PADA_ORD[p]} ({to_dev_digits(a)}.{to_dev_digits(p)})"
      parts = [f'+++\ntitle = "{title}"\nunicode_script = "devanagari"\n+++']
      file_clusters = 0
      for n, stext, bh_txt in items:
        sid = f"{a}.{p}.{n}"
        md_sec, cl_cnt = render_sutra_section(
          sid, stext, bh_txt, paired_indike, sub_map, charu_map, hyphen_map
        )
        parts.append(md_sec)
        file_clusters += cl_cnt
        total_sutras += 1
      total_clusters += file_clusters
      fname = f"{p:02d}.md"
      (a_dir / fname).write_text("\n\n".join(parts) + "\n", encoding="utf-8")
      logger.info("Wrote %d/%s (%d sutras, %d clusters)", a, fname, len(items), file_clusters)

  logger.info("Finished Adhyāyas 1–8: %d commented sūtras, %d clusters", total_sutras, total_clusters)


def build_root_index(en_doc: dict[str, Any]) -> None:
  """Update sarva-prastutiH/_index.md with clean frontmatter & collapsible source attributions."""
  gemini_attr = indike.format_attribution_details(
    en_doc, summary_prefix=indike.GEMINI_SUMMARY_TITLE
  )
  # Append coverage note inside Gemini attribution
  gemini_attr = gemini_attr.replace(
    "\n</details>",
    " Covers Paspaśāhnika, Pratyāhārāhnika, and Adhyāyas 1–3 & 5–8 (Adhyāya 4 is currently absent on Pramāṇa).\n</details>",
  )

  mula_attr = render_details(
    "मूलम् (अष्टाध्यायी-जालस्थानम्) - विस्तारः (द्रष्टुं नोद्यम्)",
    "Vyākaraṇa-Mahābhāṣya Sanskrit text across all 8 Adhyāyas (1,702 commented sūtras), plus Kaiyaṭa's *Pradīpa* and Nāgeśa's *Uddyota* for Āhnikas 1–2, sourced from [ashtadhyayi.com](https://ashtadhyayi.com/) open data (`aShTAdhyAyI-com-data`).",
  )

  sub_attr = render_details(
    "Subrahmanya Sastri - विस्तारः (द्रष्टुं नोद्यम्)",
    "P. S. Subrahmanya Sastri, *Lectures on Patañjali's Mahābhāṣya*, Vols. I–VI (Āhnikas 1–28, covering Paspaśāhnika, Pratyāhārāhnika, and Adhyāyas 1–2), Annamalai University / Tiruchirapalli / Thiruvaiyaru, 1944–1962 (from the sister folder `../subrahmaNya-shAstrI/`).",
  )

  charu_attr = render_details(
    f"{CHARUDEV_SUMMARY_TITLE} - विस्तारः (द्रष्टुं नोद्यम्)",
    "चारुदेव शास्त्री, *व्याकरण-महाभाष्य (प्रथम नवाह्निक): हिन्दी अनुवाद तथा विवरण*, मोतीलाल बनारसीदास, दिल्ली, १९६८ / १९८८ (covering Āhnikas 1–9: Paspaśāhnika, Pratyāhārāhnika, and Adhyāya 1 Pāda 1; from `../Ahnika_1-9_Charudev Shastri.pdf.txt`).",
  )

  md = (
    '+++\n'
    'title = "+सर्व-प्रस्तुतिः"\n'
    'unicode_script = "devanagari"\n'
    '+++\n\n'
    + "\n\n".join([mula_attr, sub_attr, charu_attr, gemini_attr])
    + "\n"
  )
  (SARVA_DIR / "_index.md").write_text(md, encoding="utf-8")


# ---------------------------------------------------------------------------
# Verification Suite
# ---------------------------------------------------------------------------


def verify_tree() -> bool:
  """Run comprehensive structural & content lint across all files in sarva-prastutiH/."""
  md_files = sorted(SARVA_DIR.rglob("*.md"))
  errors: list[str] = []
  stats = defaultdict(int)

  for p in md_files:
    rel = str(p.relative_to(SARVA_DIR))
    txt = p.read_text(encoding="utf-8")
    stats["files"] += 1

    # 1. Balanced <details> / </details>
    opens = len(re.findall(r"<details\b", txt))
    closes = len(re.findall(r"</details>", txt))
    if opens != closes:
      errors.append(f"{rel}: unbalanced details ({opens} opens vs {closes} closes)")

    # 2. No stray sentinel / raw markup / literal \r\n / encoding bugs / running headers
    for bad_name, pat in [
      ("literal_rn", r"\\r\\n"),
      ("doubled_nya_bug", r"ञ्ञ्ञ|पतञ्ञ्ज|व्यञ्ञ्ज|सञ्ञ्ज्ञ|पञ्ञ्च"),
      ("raw_xml_tag", r"</?[xyv]>"),
      ("raw_sutra_ref", r"\[\[\d+\.\d+\.\d+\]\]"),
      ("raw_chevrons", r"<<[^<>]+>>"),
      ("none_sentinel", r"(?m)^None$"),
      ("running_header", r"LECTURES\s+(?:ON|IN|UN)|PASPAS['’`\s]*[AĀÁ]HNIKA"),
    ]:
      if re.search(pat, txt):
        errors.append(f"{rel}: matched forbidden pattern {bad_name}")

    # 3. Parse top-level details blocks
    if p.name == "_index.md":
      continue
    top_spans = details_common.parse_top_level_details(txt)
    vp_cnt = 0
    st_cnt = 0
    for sp_start, sp_end, sp_title, sp_body in top_spans:
      sp_raw = txt[sp_start:sp_end]
      if sp_title.startswith("विश्वास-प्रस्तुतिः"):
        vp_cnt += 1
        if not sp_raw.startswith("<details open>"):
          errors.append(f"{rel}: VP block not open: {sp_title}")
      elif sp_title == "सर्वाष् टीकाः":
        st_cnt += 1
        inner = details_common.parse_top_level_details(sp_body)
        summaries = [i_title for _, _, i_title, _ in inner]
        # Verify order: translations before मूलम्, Sanskrit commentaries after मूलम्
        if "मूलम्" in summaries:
          m_idx = summaries.index("मूलम्")
          for idx_i, sm in enumerate(summaries):
            if sm in ("Subrahmanya Sastri", CHARUDEV_SUMMARY_TITLE, indike.GEMINI_SUMMARY_TITLE) and idx_i > m_idx:
              errors.append(f"{rel}: translation {sm} placed after मूलम्")
            if sm in ("कैयटः (प्रदीपः)", "नागेशः (उद्योतः)") and idx_i < m_idx:
              errors.append(f"{rel}: commentary {sm} placed before मूलम्")
            stats[f"layer:{sm}"] += 1
        for _, _, i_title, i_body in inner:
          if not i_body.strip():
            errors.append(f"{rel}: empty inner block {i_title}")
      elif sp_title == "सर्वा अवतारिकाः":
        stats["layer:सर्वा अवतारिकाः"] += 1
      elif sp_title.startswith("विश्वास-टिप्पनी"):
        stats["layer:विश्वास-टिप्पनी"] += 1
      else:
        errors.append(f"{rel}: unexpected top-level details block: {sp_title}")

    if vp_cnt == 0:
      errors.append(f"{rel}: zero विश्वास-प्रस्तुतिः blocks")
    if vp_cnt != st_cnt:
      errors.append(f"{rel}: VP count ({vp_cnt}) != सर्वाष् टीकाः count ({st_cnt})")
    stats["clusters"] += vp_cnt

    # 4. Check no bare non-Sanskrit paragraphs outside <details>
    stripped = txt
    # remove top-level details blocks first (using original offsets!)
    for sp_start, sp_end, _, _ in reversed(top_spans):
      stripped = stripped[:sp_start] + stripped[sp_end:]
    # remove frontmatter
    stripped = re.sub(r"^\+\+\+\n.*?\n\+\+\+\n*", "", stripped, flags=re.DOTALL)
    for ln in stripped.splitlines():
      s = ln.strip()
      if not s or s.startswith("#") or s.startswith(">"):
        continue
      if re.search(r"[A-Za-z]{4,}", s):
        errors.append(f"{rel}: bare non-Sanskrit line outside <details>: {s[:80]}")

  logger.info("=== VERIFICATION SUMMARY ===")
  for k, v in sorted(stats.items()):
    logger.info("  %-30s: %d", k, v)
  if errors:
    logger.error("FOUND %d ERRORS (showing first 30):", len(errors))
    for e in errors[:30]:
      logger.error("  %s", e)
    return False
  logger.info("ALL CHECKS PASSED WITH ZERO ERRORS!")
  return True


def main() -> None:
  parser = argparse.ArgumentParser(description="Build Mahābhāṣya sarva-prastutiH")
  parser.add_argument(
    "--part",
    choices=["all", "paspasa", "pratyahara", "sutras", "index", "verify"],
    default="all",
  )
  args = parser.parse_args()

  if args.part == "verify":
    ok = verify_tree()
    raise SystemExit(0 if ok else 1)

  sdata = json.loads((ASHTADHYAYI_DATA_DIR / "sutraani/data.txt").read_text(encoding="utf-8"))["data"]
  bhashya = json.loads((ASHTADHYAYI_DATA_DIR / "sutraani/bhashya.txt").read_text(encoding="utf-8"))
  sa_doc, en_doc, paired_indike = load_indike_pair()
  sub_map, vols = extract_subrahmanya_sutras(sdata, bhashya)
  charu_lines, charu_saras, charu_map = extract_charudev_data(sdata, bhashya)

  # Pre-build batched hyphenation map across 02_pratyAhArAhnikam + all 1,702 sūtras
  hyphen_map: dict[str, str] = {}
  if args.part in ("all", "pratyahara", "sutras"):
    raw_texts = [clean_bhashya_mula(v) for v in bhashya.values() if v and v.strip()]
    prat_raw = (BACKUP_DIR / "02_pratyAhArAhnikam/_index.md").read_text(encoding="utf-8")
    raw_texts.append(clean_pratyahara_raw(prat_raw))
    hyphen_map = build_hyphenation_map(raw_texts, min_len=10)

  if args.part in ("all", "index"):
    build_root_index(en_doc)
  if args.part in ("all", "paspasa"):
    build_paspasa(en_doc, vols, charu_lines)
  if args.part in ("all", "pratyahara"):
    build_pratyahara(sa_doc, en_doc, vols, charu_lines, charu_saras, hyphen_map)
  if args.part in ("all", "sutras"):
    build_sutras(sdata, bhashya, paired_indike, sub_map, charu_map, charu_saras, hyphen_map)

  ok = verify_tree()
  raise SystemExit(0 if ok else 1)


if __name__ == "__main__":
  main()
