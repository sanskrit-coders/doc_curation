#!/usr/bin/env python3
"""Idempotent extractor, cleaner, Kannada->Devanāgarī transliterator, and interleaver
for Śrī Saccidānandendra Sarasvatī Svāmī's 2-volume Kannada translation & notes on
Śaṅkara's *Gītābhāṣya* (``bhagavad-gItA_01-09.pdf.txt`` and ``bhagavadgItA_10-18.pdf.txt``)
into ``mahAbhAratam/static/.../shankaraH/sarvASh_TIkAH/``.

CRITICAL: Only writes inside ``shankaraH/sarvASh_TIkAH/``. Never modifies any
pre-existing commentary block, ``content/``, ``rAmAnujaH/``, or git state.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import os
from pathlib import Path
import re
import sys
from typing import Dict, List, Optional, Sequence, Tuple

import numpy as np
import regex

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor import space_helper
from doc_curation.md.content_processor.commentary import bilingual_aligner as ba
from doc_curation.md.content_processor.commentary import book_segmenter as bs
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.sanskrit import fixer
from indic_transliteration import sanscript

SRC_DIR = Path(
  "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/brAhmaH/sachchidAnandendraH/kn"
)
VOL1_TXT = SRC_DIR / "bhagavad-gItA_01-09.pdf.txt"
VOL2_TXT = SRC_DIR / "bhagavadgItA_10-18.pdf.txt"

STATIC_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/shankaraH/sarvASh_TIkAH"
)
MULA_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/mUlam"
)

TITLE_BASE = "सच्चिदानन्देन्द्रः (क) (यान्त्रिक-पाठः)"
TITLE_UPODGHATA = f"{TITLE_BASE} - उपोद्घातः"
TITLE_AVATARIKA = f"{TITLE_BASE} - अवतारिका"
SOURCE_NOTE = (
  "Source: Śrī Saccidānandendra Sarasvatī, Śrīśāṅkarabhāṣyasameta Śrīmadbhagavadgītā "
  "(Kannada), Adhyātma Prakāśa Kāryālaya, Google Drive OCR"
)

# Exact line bounds (1-based inclusive) verified from both OCR files:
# (chapter, src_vol, start_line, body_end_line, summary_start_line, summary_end_line)
CHAPTER_SPECS: List[Tuple[int, int, int, int, Optional[int], Optional[int]]] = [
  (1, 1, 475, 705, None, None),
  (2, 1, 706, 2758, 2759, 2772),
  (3, 1, 2773, 3890, 3891, 3905),
  (4, 1, 3906, 5117, 5118, 5136),
  (5, 1, 5137, 5916, 5917, 5928),
  (6, 1, 5929, 6921, 6922, 6937),
  (7, 1, 6938, 7505, 7506, 7516),
  (8, 1, 7517, 8083, 8084, 8094),
  (9, 1, 8095, 8801, 8802, 8812),
  (10, 2, 329, 930, 931, 937),
  (11, 2, 938, 1991, 1992, 2001),
  (12, 2, 2002, 2479, 2480, 2490),
  (13, 2, 2491, 4247, 4248, 4266),
  (14, 2, 4267, 4815, 4816, 4835),
  (15, 2, 4836, 5393, 5394, 5403),
  (16, 2, 5404, 5816, 5817, 5830),
  (17, 2, 5831, 6382, 6383, 6392),
  (18, 2, 6393, 8910, 8911, 8935),
]

# --- Skeleton & K-gram helpers for anchoring & routing ---

_KN_CONS = {
  "ಕ": "k", "ಖ": "k", "ಗ": "k", "ಘ": "k", "ಙ": "n",
  "ಚ": "c", "ಛ": "c", "ಜ": "c", "ಝ": "c", "ಞ": "n",
  "ಟ": "w", "ಠ": "w", "ಡ": "w", "ಢ": "w", "ಣ": "n",
  "ತ": "t", "ಥ": "t", "ದ": "t", "ಧ": "t", "ನ": "n",
  "ಪ": "p", "ಫ": "p", "ಬ": "p", "ಭ": "p", "ಮ": "n",
  "ಯ": "y", "ರ": "r", "ಱ": "r", "ಲ": "l", "ಳ": "l", "ೞ": "l", "ವ": "v",
  "ಶ": "c", "ಷ": "c", "ಸ": "c", "ಹ": "h",
}
_SLP1_CONS_TRANS = str.maketrans({
  "K": "k", "g": "k", "G": "k",
  "C": "c", "j": "c", "J": "c", "S": "c", "z": "c", "s": "c",
  "W": "w", "q": "w", "Q": "w",
  "T": "t", "d": "t", "D": "t",
  "P": "p", "b": "p", "B": "p",
  "M": "n", "m": "n", "N": "n", "Y": "n", "R": "n", "f": "n",
  "a": "", "A": "", "i": "", "I": "", "u": "", "U": "",
  "F": "", "x": "", "X": "", "e": "", "E": "", "o": "", "O": "",
  "H": "", "h": "",
})


def _cons_skel(s: str) -> str:
  if re.search(r"[\u0900-\u097f]", s):
    s = re.sub(
      r"[\u0900-\u097f]+",
      lambda m: sanscript.transliterate(m.group(0), sanscript.DEVANAGARI, sanscript.SLP1),
      s,
    )
  out: List[str] = []
  for ch in s:
    if ch in _KN_CONS:
      out.append(_KN_CONS[ch])
    elif ("a" <= ch <= "z") or ("A" <= ch <= "Z"):
      c = ch.translate(_SLP1_CONS_TRANS).lower()
      if c:
        out.append(c)
  return re.sub(r"(.)\1+", r"\1", "".join(out))


def _kgrams(s: str, k: int = 4) -> set[str]:
  return {s[i : i + k] for i in range(max(0, len(s) - k + 1))}


# --- Noise & running-header cleaning ---

_STRAY_ORNAMENT_RE = regex.compile(
  r"[\u0a80-\u0aff\u0600-\u06ff\u0b00-\u0b7f\u1000-\u109f\u0700-\u074f"
  r"\uac00-\ud7af\u4e00-\u9fff\u0370-\u03ff\u0400-\u04ff"
  r"\u200c\u200d€¿∞•·❤☎]"
)

_CH_HDR_RE = re.compile(
  r"^(?:ಒಂದ|ಎರಡ|ಮೂರ|ನಾಲ್ಕ|ಐದ|ಆರ|ಏಳ|ಎಂಟ|ಒಂಬತ್ತ|ಹತ್ತ|ಹನ್ನೊಂದ|ಹನ್ನೆರಡ|"
  r"ಹದಿಮೂರ|ಹದಿನಾಲ್ಕ|ಹದಿನೈದ|ಹದಿನಾರ|ಹದಿನೇಳ|ಹದಿನೆಂಟ)ನೆಯ\s+ಅಧ್ಯಾಯ"
)
_COLOPHON_RE = re.compile(
  r"^(?:\[?ಇತಿ\s+ಶ್ರೀ(?:ಮದ್ಭಗವದ್ಗೀತಾ|ಭಗವದ್ಗೀತಾ|ಮಹಾಭಾರತೇ|ಮತ್ಪರಮಹಂಸ)|"
  r"ಅಷ್ಟಾದಶೋ|ಸಪ್ತದಶೋ|ಷೋಡಶೋ|ಪಞ್ಚದಶೋ|ಚತುರ್ದಶೋ|ತ್ರಯೋದಶೋ|ದ್ವಾದಶೋ|ಏಕಾದಶೋ|"
  r"ದಶಮೋ|ನವಮೋ|ಅಷ್ಟಮೋ|ಸಪ್ತಮೋ|ಷಷ್ಠೋ|ಪಞ್ಚಮೋ|ಚತುರ್ಥೋ|ತೃತೀಯೋ|ಪ್ರಥಮೋ).*ಧ್ಯಾಯ|"
  r"^ಓಂ\s+ತತ್\s+ಸತ್\s*$|"
  r"^ಶಾಂಕರಭಾಷ್ಯ\s+ಸಮೇತವಾದ\s*$"
)
_BHASHYA_TAG_RE = re.compile(r"^\(ಭಾಷ(?:್ಯ|ೆ)?\s*\)?\.?$")
_BHASHYARTHA_TAG_RE = re.compile(r"^\(ಭಾಷ(?:್ಯ|್ಮ)?[ಾ]?ರ್ಥ\s*\)?")
_LEFT_HDR_RE = re.compile(r"^ಶ್ರೀಮದ್ಭಗವದ್ಗೀತ[ೆ]?\s*[:.]?$")
_BRACKET_OPEN_RE = re.compile(r"^\[[^\]]{1,20}$")
_BRACKET_CLOSE_RE = re.compile(r"^[^\[]{1,20}\]$")
_PAGE_NUM_ONLY_RE = re.compile(r"^(?:[\u0ce6-\u0cef]{1,4}|\d{1,4}|[ivxlcdm]{1,6})$", re.I)
_FOOTNOTE_START_RE = re.compile(r"^([1-9]\d?)\.\s+(.*)$")
_KN_VERSE_TRANS_RE = re.compile(
  r"^([\u0ce6-\u0cef]+(?:\s*[-–,]\s*[\u0ce6-\u0cef]+)*)[.,]\s+(.*)$"
)
_DANDA_NUM_RE = re.compile(r"(?:\|\||॥|ll|11|II|Il|lI|To|lo|1o)[o\u0ce6-\u0cef\d]*(?:\|\||॥|ll|11|II|Il|lI)|^\|[\u0ce6-\u0cef\d]+\|\|")

_HEADER_NUM_OCR_SET = {"lloll", "loll", "11911", "11211", "110911", "119811", "112011", "119211", "118811", "119011", "118911", "112211", "112311", "112411", "113011", "Oares", "oxes", "OHE", "CON", "DAR", "www", "ww", "T", "G", "F", "A", "K", "W", "e", "6", "02", "209", "102", "202", "989", "220", "222", "228", "500"}


def _strip_line_jitter(raw: str) -> str:
  s = raw.strip()
  for a, b in (
    ("\\-", "-"), ("\\.", "."), ("\\!", "!"), ("\\[", "["),
    ("\\]", "]"), ("\\,", ","), ("\\?", "?"), ("\\:", ":"),
  ):
    s = s.replace(a, b)
  s = s.replace("**", "").replace("*", "")
  s = _STRAY_ORNAMENT_RE.sub("", s)
  s = re.sub(r"^#{1,6}\s+", "", s).strip()
  # Remove visit-us stamp if present
  if "adhyatmaprakasha" in s.lower() or "visit us" in s.lower():
    return ""
  return s


def _expand_chapter_lines(raw_lines: List[str], ch: int) -> List[str]:
  """Pre-split glued markers (like chapter heading, Bhāṣya tags, running headers) onto clean lines."""
  out: List[str] = []
  for raw in raw_lines:
    s = _strip_line_jitter(raw)
    if not s:
      out.append("")
      continue
    # Ch 18 p.1122-1123 blurred scan fragment before 18.71's tail (L8797..8809):
    # Skip blurred OCR garbage lines and insert (ಭಾಷ್ಯ) before 'ತದಗ್ರಹಣೇ ಜ್ಞಾತೇ'
    if ch == 18 and (
      s.startswith("ಕೇಳುವರೋ, ಅವರೂ ಮಕ್ಕವಾಗಿ")
      or s.startswith("ಅರ್ಜುನನಿಗೆ ಮೋಹವು ಹೋಗಿ")
      or "adid" in s.lower()
      or "sword ordinare" in s.lower()
    ):
      continue
    if ch == 18 and s.startswith("ತದಗ್ರಹಣೇ ಜ್ಞಾತೇ"):
      out.append("(ಭಾಷ್ಯ)")
      out.append(s)
      continue

    # Split glued chapter heading at end of previous sentence (e.g. "ಇಲ್ಲ ವಾಗುವದು.ನಾಲ್ಕನೆಯ ಅಧ್ಯಾಯ...")
    m_ch = re.search(
      r"^(.+?[.!?।॥])\s*((?:ಒಂದ|ಎರಡ|ಮೂರ|ನಾಲ್ಕ|ಐದ|ಆರ|ಏಳ|ಎಂಟ|ಒಂಬತ್ತ|ಹತ್ತ|ಹನ್ನೊಂದ|ಹನ್ನೆರಡ|ಹದಿಮೂರ|ಹದಿನಾಲ್ಕ|ಹದಿನೈದ|ಹದಿನಾರ|ಹದಿನೇಳ|ಹದಿನೆಂಟ)ನೆಯ\s+ಅಧ್ಯಾಯ.*)$",
      s,
    )
    if m_ch:
      out.extend([m_ch.group(1).strip(), m_ch.group(2).strip()])
      continue

    # Split glued trailing "ಶ್ರೀಮದ್ಭಗವದ್ಗೀತೆ" or "ಮ|| ಮೈ.೨೪೬" page number
    s = re.sub(r"\.ಶ್ರೀಮದ್ಭಗವದ್ಗೀತ[ೆ]?\s*$", ".", s)
    s = re.sub(r"\s+ಶ್ರೀಮದ್ಭಗವದ್ಗೀತ[ೆ]?\s*$", "", s)
    s = re.sub(r"((?:ಮ|ಮೈ|ನಿ|ಗು|ವಾ)\|\|)\.?[\u0ce6-\u0cef]{2,4}\s*$", r"\1", s).strip()

    # Split "(ಭಾಷ್ಯಾರ್ಥ)" / "(ಭಾಷ್ಯ)" when glued with text on the same line
    # NOTE: Longer alternatives MUST precede "(ಭಾಷ್ಯ)" so "(ಭಾಷ್ಯಾರ್ಥ)" is never split!
    parts = re.split(r"(\(ಭಾಷ(?:್ಯ|್ಮ)?[ಾ]?ರ್ಥ\s*\)|\(ಭಾಷ(?:್ಯ|ೆ)?\s*\)?\.?)", s)
    for p in parts:
      p = p.strip()
      if not p:
        continue
      # Split "<shloka ||N||> <N. Kannada verse translation>" on same line (e.g. 2.10, 18.66, 18.76)
      m_sh = re.match(
        r"^(.+?(?:(?:\|\||॥)\s*[\u0ce6-\u0cef\d]+\s*(?:\|\||॥)|(?:ll|11|II|l)[o\u0ce6-\u0cef\d]*(?:ll|11|II)))\s+([\u0ce6-\u0cef\d]+(?:\s*[-–,]\s*[\u0ce6-\u0cef\d]+)*[.,]\s+.+)$",
        p,
      )
      if m_sh:
        out.extend([m_sh.group(1).strip(), m_sh.group(2).strip()])
      else:
        out.append(p)
  return out


def _is_pure_noise_line(s: str) -> bool:
  if not s:
    return False
  if s in _HEADER_NUM_OCR_SET:
    return True
  if _LEFT_HDR_RE.match(s) or _BRACKET_OPEN_RE.match(s) or _BRACKET_CLOSE_RE.match(s):
    return True
  if _PAGE_NUM_ONLY_RE.match(s):
    return True
  # Short lines with < 3 Kannada letters (and not a footnote or short verse ref or Bhashya marker)
  kn_cnt = len(re.findall(r"[\u0c85-\u0cb9]", s))
  if kn_cnt < 3 and not _FOOTNOTE_START_RE.match(s) and not _KN_VERSE_TRANS_RE.match(s):
    # Preserve lines that are short valid words like "2" ? No, those are superscripts/page nums!
    # Wait: preserve lines that are Devanagari/Telugu? No, none here except noise.
    if not re.search(r"[\u0c85-\u0cb9]{2,}", s):
      return True
  return False


# --- Kannada -> Devanagari cleaning & transliteration ---

def clean_and_transliterate_kannada(text: str) -> str:
  """Clean Drive OCR artifacts and transliterate Kannada -> Devanāgarī cleanly.

  Follows exact pipeline:
  1. Transliterate Kannada (and stray Telugu OCR glitches) -> Devanāgarī (never hyphenating Kannada).
  2. Restore ``s``/``S``/``z`` avagrahas cleanly -> ``ऽ``.
  3. Apply ``fixer.fix_misused_devanagari_symbols(..., fix_ocr=True)``.
  4. Apply ``fixer.fix_kannada_ocr_devanagari(..., rejoin_linewrap_hyphens=True)``.
  5. Apply ``fixer.fix_lazy_anusvaara(..., preserve_brackets=True)``.
  6. Apply ``space_helper.remove_fake_newlines_safe``.
  7. Ensure zero ``#`` headings inside details and zero Kannada codepoints.
  """
  if not text or not text.strip():
    return ""
  s = _STRAY_ORNAMENT_RE.sub("", text)
  # Normalize "||" -> "॥" and "|" -> "।" (preserving URLs)
  s = re.sub(r"(?<!:)//", "//", s)
  s = s.replace("||", "॥").replace("|", "।")
  # Transliterate Kannada runs (and rare Telugu OCR vowel glitches) -> Devanāgarī
  s = regex.sub(
    r"[\u0c80-\u0cff]+(?:\s+[\u0c80-\u0cff]+)*",
    lambda m: sanscript.transliterate(m.group(0), sanscript.KANNADA, sanscript.DEVANAGARI),
    s,
  )
  s = regex.sub(
    r"[\u0c00-\u0c7f]+(?:\s+[\u0c00-\u0c7f]+)*",
    lambda m: sanscript.transliterate(m.group(0), sanscript.TELUGU, sanscript.DEVANAGARI),
    s,
  )
  # Restore OCR'd avagraha (s / S / z) embedded in or after vowel-o/e Devanāgarī
  s = regex.sub(r"(?<=[\u0900-\u097f])[sSz](?=[\u0900-\u097f])", "ऽ", s)
  s = regex.sub(r"(?<=[\u094b\u0947\u094a\u0946])\s*[sSz](?=\s*[\u0900-\u097f])", "ऽ", s)
  # Standard doc_curation fixers
  s = fixer.fix_misused_devanagari_symbols(s, fix_ocr=True)
  s = fixer.fix_kannada_ocr_devanagari(s, rejoin_linewrap_hyphens=True)
  s = fixer.fix_lazy_anusvaara(s, preserve_brackets=True)
  s = space_helper.remove_fake_newlines_safe(s)
  # Restore OCR'd || abbreviation markers: \\, !!, trailing ll after Kannada/Devanāgarī letters
  s = re.sub(r"(?<=[\u0900-\u097f])(?:\\{1,2}|!!|ll(?=\s|$|[.,;:]))", "॥", s)
  # Strip any intra-detail markdown headings
  s = re.sub(r"(?m)^#{1,6}\s+", "", s)
  # Collapse excess blank lines and horizontal spaces (keeping double-space EOL if any, though prose uses paragraphs)
  s = re.sub(r"[ \t]{2,}", " ", s)
  s = re.sub(r"\n{3,}", "\n\n", s).strip()
  return s


def _join_raw_paragraphs(lines: List[str]) -> str:
  """Join wrapped OCR lines into paragraphs using ``book_segmenter.rejoin_mid_sentence_paragraphs``."""
  if not lines:
    return ""
  # First group non-empty lines into raw paragraph chunks separated by blank lines
  chunks: List[str] = []
  cur: List[str] = []
  for ln in lines:
    if not ln.strip():
      if cur:
        chunks.append("\n".join(cur))
        cur = []
    else:
      cur.append(ln.strip())
  if cur:
    chunks.append("\n".join(cur))
  if not chunks:
    return ""
  deva_chunks = [clean_and_transliterate_kannada(c) for c in chunks]
  deva_chunks = [c for c in deva_chunks if c]
  rejoined, _ = bs.rejoin_mid_sentence_paragraphs(deva_chunks)
  return "\n\n".join(rejoined)


# --- Data structures for parsed chapter items ---

@dataclass
class BhashyaItem:
  bhashya_sa_kn: str
  bhashyartha_lines: List[str] = field(default_factory=list)
  footnotes: List[str] = field(default_factory=list)
  heading: str = ""


@dataclass
class VerseGroupItem:
  shloka_kn: str
  trans_lines: List[str] = field(default_factory=list)
  footnotes: List[str] = field(default_factory=list)
  heading: str = ""
  vns: List[int] = field(default_factory=list)
  bhashya_items: List[BhashyaItem] = field(default_factory=list)


@dataclass
class ParsedChapter:
  chapter: int
  intro_bhashya: List[BhashyaItem] = field(default_factory=list)
  verse_groups: List[VerseGroupItem] = field(default_factory=list)
  summary_md: str = ""


def _parse_kn_digits(tok: str) -> int:
  d = sanscript.transliterate(tok, sanscript.KANNADA, sanscript.IAST)
  return int(re.sub(r"\D", "", d))


def _is_shloka_line(s: str, in_shloka: bool) -> bool:
  """Heuristic to detect Kannada-script Sanskrit Mūla śloka lines & speaker labels."""
  if not s:
    return False
  if re.match(r"^(?:ಶ್ರೀ\s*ಭಗರ್ವಾ|ಶ್ರೀ\s*ಭಗವಾನ್|ಅರ್ಜುನ|ಸಞ್ಚಯ|ಧೃತರಾಷ್ಟ್ರ)\s*ಉವಾಚ\s*[-:—.]*$", s):
    return True
  # Explicit verse ending marker like ||೧|| or ||೧-೨|| or loll / 11911
  if _DANDA_NUM_RE.search(s):
    return True
  kn_cnt = len(re.findall(r"[\u0c85-\u0cb9]", s))
  # Pipe-split Sanskrit half-verse (e.g. "ರಾಜ್ಯಂ ಸಮೃದ್ಧಮ್ |") without Kannada prose endings
  if "|" in s and not re.search(r"\|\|", s) and kn_cnt >= 5:
    if not re.search(r"(?:ದನು|ತ್ತದೆ|ತ್ತಾರೆ|ವದು|ವನು|ವರು|ತ್ತೇನೆ|ದ್ದಾರೆ|ಯಿತು|ರುವರು|ಗುವದು|ದ್ದು|ವುದು)[.?!”'\s]*$", s):
      return True
  if in_shloka and kn_cnt >= 12 and not _KN_VERSE_TRANS_RE.match(s) and not _FOOTNOTE_START_RE.match(s):
    if not re.search(r"(?:ದನು|ತ್ತದೆ|ತ್ತಾರೆ|ವದು|ವನು|ವರು|ತ್ತೇನೆ|ದ್ದಾರೆ|ಯಿತು|ರುವರು|ಗುವದು)[.?!”'\s]*$", s):
      return True
  return False


def _format_footnotes_md(footnotes: List[str]) -> str:
  if not footnotes:
    return ""
  cleaned: List[str] = []
  for fn in footnotes:
    fn_deva = clean_and_transliterate_kannada(fn)
    if fn_deva:
      cleaned.append(fn_deva)
  if not cleaned:
    return ""
  return "**टिप्पनी:** " + " ".join(cleaned)


def _extract_leading_vrange(trans_line: str) -> Optional[Tuple[int, int]]:
  m = _KN_VERSE_TRANS_RE.match(trans_line.strip())
  if not m:
    return None
  nums = [
    int(re.sub(r"\D", "", sanscript.transliterate(p, sanscript.KANNADA, sanscript.IAST)))
    for p in re.split(r"\s*[-–,]\s*", m.group(1))
    if re.search(r"[\u0ce6-\u0cef]", p)
  ]
  if not nums:
    return None
  return (nums[0], nums[-1])


def _anchor_verse_groups(ch: int, verse_groups: List[VerseGroupItem]) -> List[List[int]]:
  """Monotonically anchor extracted Mūla ślokas in chapter ``ch`` against ``mUlam/``."""
  cdir = sorted(MULA_ROOT.glob(f"{ch:02d}_*"))[0]
  vfiles = sorted(f for f in cdir.iterdir() if f.is_file() and f.name != "_index.md")
  if ch == 13:
    # Saccidānandendra omits 13.01 (प्रकृतिं पुरुषं चैव); starts at 13.02 (इदं शरीरं)
    vfiles = [f for f in vfiles if not f.name.startswith("01_")]

  verse_meta = []
  for vf in vfiles:
    vn = int(vf.name[:2])
    pdf_vn = (vn - 1) if ch == 13 else vn
    txt = vf.read_text(encoding="utf-8")
    body = txt.split("+++", 2)[2]
    blks = details_common.parse_details(body)
    mula_raw = blks[0].body if blks else body
    mula_clean = re.sub(
      r"^(?:अर्जुन\s*उवाच|श्री\s*भगवानुवाच|सञ्जय\s*उवाच|संजय\s*उवाच|धृतराष्ट्र\s*उवाच)\s*",
      "",
      mula_raw.strip(),
    )
    verse_meta.append((vn, pdf_vn, _kgrams(_cons_skel(mula_clean), 4)))

  V, C = len(verse_meta), len(verse_groups)
  cand_kgs = [
    _kgrams(_cons_skel(vg.shloka_kn or " ".join(vg.trans_lines[:2])), 4)
    for vg in verse_groups
  ]
  cand_ranges = [
    _extract_leading_vrange(vg.trans_lines[0]) if vg.trans_lines else None
    for vg in verse_groups
  ]
  scores = np.zeros((V, C), dtype=np.float64)
  for i, (vn, pdf_vn, vkg) in enumerate(verse_meta):
    d = max(1, len(vkg))
    for j, (ckg, vr) in enumerate(zip(cand_kgs, cand_ranges)):
      sc = len(vkg & ckg) / d
      if vr is not None and vr[0] <= pdf_vn <= vr[1]:
        sc += 0.25
      scores[i, j] = sc

  dp = np.full((V, C), -1e9, dtype=np.float64)
  ptr = np.zeros((V, C), dtype=np.int32)
  dp[0] = scores[0]
  for i in range(1, V):
    bp, bk = -1e9, 0
    for j in range(C):
      if dp[i - 1, j] > bp:
        bp, bk = dp[i - 1, j], j
      dp[i, j] = bp + scores[i, j]
      ptr[i, j] = bk

  j = int(np.argmax(dp[V - 1]))
  path = [0] * V
  for i in range(V - 1, -1, -1):
    path[i] = j
    j = int(ptr[i, j])

  by_cand: List[List[int]] = [[] for _ in range(C)]
  for i, (vn, _, _) in enumerate(verse_meta):
    by_cand[path[i]].append(vn)
  return by_cand


def _parse_chapter(
  ch: int,
  body_lines_raw: List[str],
  summary_lines_raw: Optional[List[str]],
) -> ParsedChapter:
  lines = _expand_chapter_lines(body_lines_raw, ch)
  pc = ParsedChapter(chapter=ch)

  # State: "PRE" | "SHLOKA" | "TRANS" | "BHASHYA" | "BHASHYARTHA" | "FOOTNOTE"
  state = "PRE"
  prev_prose_state = "PRE"
  after_header_flag = False
  seen_headings: set[str] = set()
  pending_heading = ""

  cur_bhashya_sa: List[str] = []
  cur_bhashyartha: List[str] = []
  cur_footnotes: List[str] = []
  cur_shloka: List[str] = []
  cur_trans: List[str] = []
  cur_trans_footnotes: List[str] = []
  pending_vnum: str = ""
  shloka_ended: bool = False
  cur_group: Optional[VerseGroupItem] = None

  def _flush_bhashya():
    nonlocal cur_bhashya_sa, cur_bhashyartha, cur_footnotes, pending_heading
    if cur_bhashya_sa or cur_bhashyartha or cur_footnotes:
      item = BhashyaItem(
        bhashya_sa_kn="\n".join(cur_bhashya_sa).strip(),
        bhashyartha_lines=list(cur_bhashyartha),
        footnotes=list(cur_footnotes),
        heading=pending_heading,
      )
      pending_heading = ""
      if cur_group is None:
        pc.intro_bhashya.append(item)
      else:
        cur_group.bhashya_items.append(item)
    cur_bhashya_sa = []
    cur_bhashyartha = []
    cur_footnotes = []

  def _flush_group():
    nonlocal cur_group, cur_shloka, cur_trans, cur_trans_footnotes, pending_vnum, shloka_ended
    _flush_bhashya()
    if cur_group is not None:
      cur_group.trans_lines = list(cur_trans)
      cur_group.footnotes = list(cur_trans_footnotes)
      pc.verse_groups.append(cur_group)
    cur_group = None
    cur_shloka = []
    cur_trans = []
    cur_trans_footnotes = []
    pending_vnum = ""
    shloka_ended = False

  i = 0
  while i < len(lines):
    s = lines[i]
    if not s:
      # Preserve blank lines inside prose states for paragraph boundaries
      if state == "BHASHYARTHA" and cur_bhashyartha and cur_bhashyartha[-1] != "":
        cur_bhashyartha.append("")
      elif state == "TRANS" and cur_trans and cur_trans[-1] != "":
        cur_trans.append("")
      i += 1
      continue

    if _CH_HDR_RE.match(s) or _COLOPHON_RE.match(s):
      after_header_flag = False
      i += 1
      continue

    # Detect page-break header lines: ONLY "]" right-page header carries a running section title after it!
    if _BRACKET_CLOSE_RE.match(s):
      after_header_flag = True
      i += 1
      continue
    if _LEFT_HDR_RE.match(s) or _BRACKET_OPEN_RE.match(s):
      i += 1
      continue

    # Standalone śloka-end danda marker like ||೧೧||, 11911, loll, Ilaall, |19|| BEFORE noise filter!
    # Do NOT treat it as a NEW śloka if we are on lines 1-2 of TRANS (where Drive OCR put ||N|| right below verse-trans line 1).
    if re.match(r"^(?:\|\||॥|ll|11|II|Il|lI|lo|1o|To|\|)[o\u0ce6-\u0cef\d]*(?:\|\||॥|ll|11|II|Il|lI)$", s):
      if state == "TRANS" and len(cur_trans) <= 2:
        i += 1
        continue
      if state in ("BHASHYARTHA", "PRE", "SHLOKA") or (state == "TRANS" and len(cur_trans) > 2):
        if state != "SHLOKA":
          _flush_bhashya()
          if cur_group is not None:
            _flush_group()
          cur_shloka = []
          state = "SHLOKA"
        shloka_ended = True
        cur_shloka.append(s)
        i += 1
        continue

    if _is_pure_noise_line(s):
      i += 1
      continue

    # Check if this short line immediately following a right-page "]" bracket is a repeated running section title
    if after_header_flag:
      kn_cnt = len(re.findall(r"[\u0c85-\u0cb9]", s))
      if kn_cnt < 45 and not _BHASHYA_TAG_RE.match(s) and not _BHASHYARTHA_TAG_RE.match(s) and not _FOOTNOTE_START_RE.match(s) and not _KN_VERSE_TRANS_RE.match(s):
        after_header_flag = False
        i += 1
        continue
      after_header_flag = False

    # Lone Kannada/OCR verse number like "೩೮.", "೩೩.", "02.", "O." on its own line BEFORE noise/footnote filter!
    if state in ("SHLOKA", "BHASHYARTHA", "TRANS") and re.match(r"^(?:[\u0ce6-\u0cef]{1,2}|0\d|O)(?:\s*[-–,]\s*[\u0ce6-\u0cef]{1,2})*\.\s*$", s):
      pending_vnum = "೧." if s.startswith("O") else s
      shloka_ended = True
      i += 1
      continue

    # Footnote line (`1. ...`, `2. ...`)
    # Distinguish genuine footnotes (1., 2., ... at page bottom) from OCR-garbled verse translations right after a śloka
    m_fn = _FOOTNOTE_START_RE.match(s)
    m_ocr_vt = re.match(r"^(?:Ok|0\d)\.\s+([\u0c80-\u0cff].+)$", s) if state == "SHLOKA" else None
    is_ascii_verse_trans = bool(m_ocr_vt)
    if m_fn and state == "SHLOKA" and cur_shloka:
      fn_num = int(m_fn.group(1))
      fn_body = m_fn.group(2)
      expected_vn = (pc.verse_groups[-1].vns[-1] + 1) if (pc.verse_groups and pc.verse_groups[-1].vns) else (len(pc.verse_groups) + 1)
      is_likely_footnote = bool(
        re.search(r"(?:^['\"“]|ಮ\|\||ನಿ\|\||ಮೈ\|\||ಗು\|\||ವಾ\|\||ಅ\|\||ಭಾ\.|ಪಾಠ|ಎಂದೂ|ಎಂದರ್ಥ|ಎಂದು ಭಾವ|ನೋಡಿ|ಹೆಚ್ಚಾಗಿದೆ)", fn_body)
      )
      # Only treat ASCII N. as verse translation if N is near expected verse number (or OCR'd digits like 22.=73, 20.=21, 96.=29)
      if not is_likely_footnote and (
        (fn_num == 1 and len(pc.verse_groups) == 0)
        or (fn_num >= 2 and abs(fn_num - expected_vn) <= 3)
        or (fn_num >= 10 and re.search(r"(?:ನಿಂತೆಂದನು|ಉವಾಚ|ಆದರೆ|ಕೆಲವರು|ಯಜ್ಞಶಿಷ್ಟ|ಪಾರ್ಥನೆ|ಅರ್ಜುನನೆ|ಕೌಂತೇಯ|ಭಾರತ|ಶ್ರೇಷ್ಠ|ಪುರಾತನ)", fn_body))
      ):
        is_ascii_verse_trans = True
    if m_fn and not is_ascii_verse_trans:
      if state != "FOOTNOTE":
        prev_prose_state = state if state in ("BHASHYARTHA", "TRANS", "BHASHYA", "SHLOKA") else prev_prose_state
        state = "FOOTNOTE"
      if prev_prose_state in ("TRANS", "SHLOKA") and not cur_bhashya_sa and not cur_bhashyartha:
        cur_trans_footnotes.append(s)
      else:
        cur_footnotes.append(s)
      i += 1
      continue

    # Continuation of footnote before page header or next marker
    if state == "FOOTNOTE":
      if _BHASHYARTHA_TAG_RE.match(s) or _BHASHYA_TAG_RE.match(s) or _KN_VERSE_TRANS_RE.match(s) or _is_shloka_line(s, False):
        state = prev_prose_state
      else:
        # Check if previous footnote ended cleanly or if this is a continuation
        target_fns = cur_trans_footnotes if (prev_prose_state in ("TRANS", "SHLOKA") and not cur_bhashya_sa and not cur_bhashyartha) else cur_footnotes
        # Wait: if it follows a page break and prev_prose_state was BHASHYARTHA/BHASHYA, it's resuming prose, not footnote!
        if i > 0 and any(_LEFT_HDR_RE.match(lines[k]) or _BRACKET_CLOSE_RE.match(lines[k]) or _BRACKET_OPEN_RE.match(lines[k]) for k in range(max(0, i-4), i)):
          state = prev_prose_state
        elif target_fns and not re.search(r"[.?!”']\s*$", target_fns[-1]):
          target_fns[-1] += " " + s
          i += 1
          continue
        else:
          state = prev_prose_state

    # Explicit (ಭಾಷ್ಯಾರ್ಥ) marker MUST be checked BEFORE (ಭಾಷ್ಯ)!
    if _BHASHYARTHA_TAG_RE.match(s):
      state = "BHASHYARTHA"
      rem = _BHASHYARTHA_TAG_RE.sub("", s).strip()
      if rem:
        cur_bhashyartha.append(rem)
      i += 1
      continue

    # Explicit (ಭಾಷ್ಯ) marker
    if _BHASHYA_TAG_RE.match(s):
      _flush_bhashya()
      state = "BHASHYA"
      rem = _BHASHYA_TAG_RE.sub("", s).strip()
      if rem:
        cur_bhashya_sa.append(rem)
      i += 1
      continue

    # If in BHASHYA, stay in BHASHYA until BHASHYARTHA or SHLOKA or VERSE_TRANS
    if state == "BHASHYA":
      # Rarely OCR drops (ಭಾಷ್ಯಾರ್ಥ) on a transitional line? Check if a Mūla śloka or Kannada trans starts
      if _KN_VERSE_TRANS_RE.match(s) and cur_shloka:
        pass
      else:
        cur_bhashya_sa.append(s)
        i += 1
        continue

    # Detect Kannada verse translation line (right after Mūla śloka)
    if pending_vnum and state == "SHLOKA" and not _is_shloka_line(s, False):
      s = f"{pending_vnum} {s}"
      pending_vnum = ""

    m_vt = _KN_VERSE_TRANS_RE.match(s)
    # Guard against 3-4 digit Bhāṣya section numbers (e.g. ೮೦೧. where "(ಭಾಷ್ಯ)" was OCR-dropped)
    if m_vt and len(re.sub(r"\D", "", sanscript.transliterate(m_vt.group(1).split("-")[0], sanscript.KANNADA, sanscript.IAST))) >= 3:
      _flush_bhashya()
      state = "BHASHYA"
      cur_bhashya_sa.append(s)
      i += 1
      continue

    # Also catch OCR-garbled/omitted verse numbers right after a śloka ending (e.g. 15.17 "02.", 16.7 no num, 18.8 "es.")
    # Guard strictly against Sanskrit śloka half-lines (e.g. 1.39 after ||38||, or 1.45 line 2 after ||45||)
    nxt_non_empty = next((lines[k] for k in range(i + 1, min(len(lines), i + 3)) if lines[k].strip()), "")
    looks_like_kannada_prose = bool(
      re.search(
        r"(?:ದನು|ತ್ತದೆ|ತ್ತಾರೆ|ವದು|ವನು|ವರು|ತ್ತೇನೆ|ದ್ದಾರೆ|ಯಿತು|ರುವರು|ಗುವದು|ವುದು|ಬೇಕು|ಇಲ್ಲ|ನಾನು|ನೀನು|ಯಾವ|ಆದರೆ|ಎಂದು|ಎಲೈ|ಆಗ|ಇದು|ಹೀಗೆ|ಇವರು|ಅವರು)|^(?:0\d|Ok|es)\.",
        s,
      )
    )
    is_post_shloka_prose = (
      state == "SHLOKA"
      and (shloka_ended or any(_DANDA_NUM_RE.search(x) for x in cur_shloka))
      and not _is_shloka_line(s, False)
      and looks_like_kannada_prose
      and not _DANDA_NUM_RE.search(nxt_non_empty)
      and len(re.findall(r"[\u0c85-\u0cb9]", s)) >= 8
    )

    if (m_vt and (state == "SHLOKA" or (state in ("BHASHYARTHA", "TRANS", "PRE") and cur_shloka))) or is_ascii_verse_trans or is_post_shloka_prose:
      sh_saved = "\n".join(cur_shloka).strip()
      if cur_group is not None or cur_shloka:
        _flush_group()
      cur_group = VerseGroupItem(shloka_kn=sh_saved, heading=pending_heading)
      pending_heading = ""
      cur_shloka = []
      shloka_ended = False
      state = "TRANS"
      cur_trans.append(s)
      i += 1
      continue

    # Detect Mūla śloka line
    if state in ("PRE", "TRANS", "BHASHYARTHA", "SHLOKA") and _is_shloka_line(s, state == "SHLOKA"):
      if state != "SHLOKA":
        _flush_bhashya()
        if cur_group is not None:
          _flush_group()
        cur_shloka = []
        state = "SHLOKA"
      if _DANDA_NUM_RE.search(s):
        shloka_ended = True
      cur_shloka.append(s)
      i += 1
      continue

    # Detect standalone section subheading (8+ chars, prev prose ended cleanly or blank, before Bhāṣya or śloka)
    prev_non_empty = next((lines[k] for k in range(i - 1, -1, -1) if lines[k].strip()), "")
    prev_clean_end = (not prev_non_empty) or bool(re.search(r"[.?!।॥:\]]\s*$|\(ಭಾಷ|\(ಭಾಷ್ಯ", prev_non_empty)) or _is_pure_noise_line(prev_non_empty)
    if (
      state in ("PRE", "TRANS", "BHASHYARTHA")
      and prev_clean_end
      and 8 <= len(s) < 60
      and not re.search(r"[.?!।॥,;:'\"”\-]$", s)
      and i + 1 < len(lines)
      and (_BHASHYA_TAG_RE.match(lines[i + 1]) or _is_shloka_line(lines[i + 1], False) or (i + 2 < len(lines) and _BHASHYA_TAG_RE.match(lines[i + 2])))
    ):
      seen_headings.add(s)
      pending_heading = s
      i += 1
      continue

    # Otherwise append to active prose state
    if state == "BHASHYARTHA":
      cur_bhashyartha.append(s)
    elif state == "TRANS":
      cur_trans.append(s)
    elif state == "SHLOKA":
      # Continuation of speaker/shloka if not matched above
      cur_shloka.append(s)
    else:
      # PRE prose (should be rare — e.g. Ch 1/2 if any)
      if not cur_group:
        cur_bhashyartha.append(s)

    i += 1

  _flush_group()

  # Anchor verse groups against mUlam/
  if pc.verse_groups:
    vns_list = _anchor_verse_groups(ch, pc.verse_groups)
    for vg, vns in zip(pc.verse_groups, vns_list):
      vg.vns = vns

  # Parse chapter summary (ಅಧ್ಯಾಯದ ಸಾರ)
  if summary_lines_raw:
    sum_lines = _expand_chapter_lines(summary_lines_raw, ch)
    kept_sum: List[str] = []
    after_hdr = False
    for s in sum_lines:
      if not s:
        if kept_sum and kept_sum[-1] != "":
          kept_sum.append("")
        continue
      if "ಅಧ್ಯಾಯದ ಸಾರ" in s or _COLOPHON_RE.match(s):
        continue
      if _LEFT_HDR_RE.match(s) or _BRACKET_OPEN_RE.match(s) or _BRACKET_CLOSE_RE.match(s):
        after_hdr = True
        continue
      if _is_pure_noise_line(s):
        continue
      if after_hdr and len(s) < 40 and not _KN_VERSE_TRANS_RE.match(s):
        after_hdr = False
        continue
      after_hdr = False
      kept_sum.append(s)
    sum_body = _join_raw_paragraphs(kept_sum)
    if sum_body:
      pc.summary_md = f"**अध्यायस्य सारः**\n\n{sum_body}"

  return pc


# --- Parse Frontmatter & Śaṅkara's Upodghāta ---

def parse_frontmatter_and_upodghata() -> Tuple[str, List[str]]:
  """Return ``(saccidananda_upodghata_md, shankara_upodghata_sections_md)``."""
  v1_lines = VOL1_TXT.read_text(encoding="utf-8").splitlines()
  v2_lines = VOL2_TXT.read_text(encoding="utf-8").splitlines()

  def _clean_intro_slice(raw_slice: List[str], vol_label: str) -> str:
    cleaned: List[str] = []
    for raw in raw_slice:
      s = _strip_line_jitter(raw)
      if not s:
        if cleaned and cleaned[-1] != "":
          cleaned.append("")
        continue
      # Skip Roman numeral page headers (iv, v, vi, ..., xviii)
      if re.match(r"^[ivxlcdm]{1,6}$", s, re.I) or _PAGE_NUM_ONLY_RE.match(s):
        continue
      if _is_pure_noise_line(s):
        continue
      if s in ("ಗ್ರಂಥಕರ್ತ", "ಯ. ಸುಬ್ರಹ್ಮಣ್ಯಶರ್ಮ"):
        cleaned.append(f"*{s}*")
        continue
      if s in ("ಎರಡನೆಯ ಸಂಸ್ಕರಣದ ಮೊದಲ ಮಾತು", "ಪೀಠಿಕೆ"):
        cleaned.append(f"**{s}**")
        continue
      # Bold short subheadings inside पೀಠಿಕೆ
      if (
        len(s) < 60
        and not re.search(r"[.?!।॥,;:'\"”\-]$", s)
        and not _FOOTNOTE_START_RE.match(s)
      ):
        cleaned.append(f"**{s}**")
        continue
      cleaned.append(s)
    body = _join_raw_paragraphs(cleaned)
    # Restore bolding cleanly on headings that got processed
    return f"**{vol_label}**\n\n{body}"

  v1_intro = _clean_intro_slice(v1_lines[108:192], "संपुट १ — पीठिका")
  v2_intro = _clean_intro_slice(v2_lines[100:168], "संपुट २ — पीठिका")
  upodghata_md = f"{SOURCE_NOTE}\n\n{v1_intro}\n\n{v2_intro}"

  # Parse Śaṅkara's Upodghāta (Vol 1 L344..474: ಭಾಷ್ಯಕಾರರ ಅವತರಣಿಕೆ)
  up_lines = _expand_chapter_lines(v1_lines[343:474], 0)
  sections: List[str] = []
  # Group into chunks: initial Maṅgala (before first ಭಾಷ್ಯ) + each (ಭಾಷ್ಯ)->(ಭಾಷ್ಯಾರ್ಥ)
  state = "MANGALA"
  after_hdr = False
  cur_prose: List[str] = []
  cur_fns: List[str] = []
  prev_state = "MANGALA"

  def _flush_up_sec():
    nonlocal cur_prose, cur_fns
    body = _join_raw_paragraphs(cur_prose)
    fns = _format_footnotes_md(cur_fns)
    part = "\n\n".join(x for x in (body, fns) if x)
    if part:
      sections.append(part)
    cur_prose = []
    cur_fns = []

  for s in up_lines:
    if not s:
      if state in ("MANGALA", "BHASHYARTHA") and cur_prose and cur_prose[-1] != "":
        cur_prose.append("")
      continue
    if s in ("ಭಾಷ್ಯಕಾರರ ಅವತರಣಿಕೆ",) or _LEFT_HDR_RE.match(s) or _BRACKET_OPEN_RE.match(s) or _BRACKET_CLOSE_RE.match(s):
      after_hdr = True
      continue
    if _is_pure_noise_line(s):
      continue
    if after_hdr and len(s) < 40 and not _BHASHYA_TAG_RE.match(s) and not _BHASHYARTHA_TAG_RE.match(s) and not _FOOTNOTE_START_RE.match(s):
      after_hdr = False
      continue
    after_hdr = False

    m_fn = _FOOTNOTE_START_RE.match(s)
    if m_fn:
      if state != "FOOTNOTE":
        prev_state = state
        state = "FOOTNOTE"
      cur_fns.append(s)
      continue
    if state == "FOOTNOTE":
      if _BHASHYA_TAG_RE.match(s) or _BHASHYARTHA_TAG_RE.match(s):
        state = prev_state
      elif cur_fns and not re.search(r"[.?!”']\s*$", cur_fns[-1]):
        cur_fns[-1] += " " + s
        continue
      else:
        state = prev_state

    if _BHASHYA_TAG_RE.match(s):
      _flush_up_sec()
      state = "BHASHYA"
      continue
    if _BHASHYARTHA_TAG_RE.match(s):
      state = "BHASHYARTHA"
      continue
    if state == "BHASHYA":
      continue
    if state == "MANGALA":
      # Drop Kannada-script Sanskrit Maṅgala śloka & mantra before ೧.
      if "ನಾರಾಯಣಃ ಪರೋ" in s or "ಓಂ ನಮೋ" in s or "ಅಣ್ಣ ಸ್ಕಾನ" in s:
        continue
    cur_prose.append(s)
  _flush_up_sec()

  return upodghata_md, sections


# --- Safe block removal & insertion (0-byte mutation of existing blocks) ---

def _remove_existing_saccid_blocks(container_raw: str) -> str:
  blocks = details_common.parse_details(container_raw)
  to_remove = [b for b in blocks if b.title.startswith(TITLE_BASE)]
  if not to_remove:
    return container_raw
  out = container_raw
  for b in reversed(to_remove):
    left = out[: b.start].rstrip("\n")
    right = out[b.end :].lstrip("\n")
    if left and right:
      out = left + "\n\n" + right
    else:
      out = left + right
  return out


def _insert_block_in_container(
  container_raw: str,
  title: str,
  body_md: str,
  *,
  after_patterns: Sequence[str] = (r"^सुदर्शन-राम-सुब्रह्मण्य-राजा", r"^आनन्दगिरिः", r"^हरिकृष्णदासः", r"^गम्भीरानन्दः"),
) -> str:
  """Insert ``<details><summary>{title}</summary>`` preserving all pre-existing blocks verbatim."""
  cleaned = _remove_existing_saccid_blocks(container_raw)
  blocks = details_common.parse_details(cleaned)

  tippani_idx = next((i for i, b in enumerate(blocks) if b.title.startswith("विश्वास-टिप्पनी")), len(blocks))
  search_slice = blocks[:tippani_idx]

  ins_after_idx: Optional[int] = None
  for pat in after_patterns:
    hits = [i for i, b in enumerate(search_slice) if re.search(pat, b.title)]
    if hits:
      ins_after_idx = hits[-1]
      break

  new_block = f"<details><summary>{title}</summary>\n\n{body_md.strip()}\n</details>"

  if ins_after_idx is not None:
    pos = blocks[ins_after_idx].end
    left = cleaned[:pos].rstrip("\n")
    right = cleaned[pos:].lstrip("\n")
    return left + "\n\n" + new_block + ("\n\n" + right if right else "\n")
  elif tippani_idx < len(blocks):
    pos = blocks[tippani_idx].start
    left = cleaned[:pos].rstrip("\n")
    right = cleaned[pos:].lstrip("\n")
    return (left + "\n\n" if left else "") + new_block + "\n\n" + right
  else:
    base = cleaned.rstrip("\n")
    return (base + "\n\n" if base else "") + new_block + "\n"


def _insert_into_sarvash_tikah_unit(st_raw: str, title: str, body_md: str) -> str:
  blocks = details_common.parse_details(st_raw)
  assert len(blocks) == 1 and blocks[0].title == "सर्वाष् टीकाः"
  st = blocks[0]
  new_inner = _insert_block_in_container(st.body_raw, title, body_md)
  return st_raw[: st.body_start] + "\n\n" + new_inner.strip("\n") + "\n" + st_raw[st.close_start :]


def _split_sentences_safe(paras: List[str]) -> List[Tuple[int, str]]:
  """Split paragraphs into sentences without breaking inside quotes, parens, or after numbers/abbrevs."""
  out: List[Tuple[int, str]] = []
  for pi, p in enumerate(paras):
    p = p.strip()
    if not p:
      continue
    # Do not split tippani lines
    if p.startswith("**टिप्पनी:**"):
      out.append((pi, p))
      continue
    sents: List[str] = []
    buf: List[str] = []
    paren_depth = 0
    in_dq = False
    n = len(p)
    i = 0
    while i < n:
      ch = p[i]
      buf.append(ch)
      if ch in ("(", "["):
        paren_depth += 1
      elif ch in (")", "]") and paren_depth > 0:
        paren_depth -= 1
      elif ch == "“":
        in_dq = True
      elif ch == "”":
        in_dq = False
      elif ch == '"' and not in_dq:
        in_dq = True
      elif ch == '"' and in_dq:
        in_dq = False

      if ch in (".", "।", "?", "!") and paren_depth == 0 and not in_dq:
        # Check next char is whitespace and NOT preceded by digits/short abbrev (1-3 Deva letters before .)
        if i + 1 < n and p[i + 1].isspace():
          cur_s = "".join(buf)
          # Avoid splitting after "१." or "बृ." or "छा." or "सू."
          is_num_or_abbr = bool(re.search(r"(?:^|\s)(?:[०-९\d]{1,3}|[\u0900-\u097f]{1,3})\.$", cur_s))
          if not is_num_or_abbr:
            sents.append(cur_s.strip())
            buf = []
      i += 1
    rem = "".join(buf).strip()
    if rem:
      sents.append(rem)
    for s in sents:
      out.append((pi, s))
  return out


def _join_aligned_frags(items: List[Tuple[int, str]]) -> str:
  by_p: Dict[int, List[str]] = {}
  order_p: List[int] = []
  for pi, s in items:
    if pi not in by_p:
      by_p[pi] = []
      order_p.append(pi)
    by_p[pi].append(s)
  return "\n\n".join(" ".join(by_p[pi]) for pi in order_p)


# --- Route lead-in Bhashya items between adjacent verses using exact Sanskrit matching ---

def _get_shankara_unit_gaps(fp: Path) -> List[str]:
  txt = fp.read_text(encoding="utf-8").split("+++", 2)[2]
  shs = [b for b in details_common.parse_details(txt) if b.title == "शङ्करः"]
  if not shs:
    return []
  sh = shs[0]
  if "दृश्या।]]" in sh.body and len(sh.body.strip()) < 100:
    return []
  segs = details_common.split_details_and_gaps(sh.body_raw)
  gaps: List[str] = []
  cur = ""
  for blk, raw in segs:
    if blk is None:
      cur += raw
    elif blk.title == "सर्वाष् टीकाः":
      gaps.append(cur.strip())
      cur = ""
  return gaps


def _score_sa_match(bhashya_sa_kn: str, gap_text: str) -> float:
  if not bhashya_sa_kn or not gap_text:
    return 0.0
  b_kg = _kgrams(_cons_skel(bhashya_sa_kn), 4)
  g_kg = _kgrams(_cons_skel(gap_text), 4)
  if not b_kg or not g_kg:
    return 0.0
  return len(b_kg & g_kg) / max(1, min(len(b_kg), len(g_kg)))


def _format_bhashya_item_paras(bi: BhashyaItem) -> List[str]:
  paras: List[str] = []
  body = _join_raw_paragraphs(bi.bhashyartha_lines)
  if bi.heading:
    h_deva = clean_and_transliterate_kannada(bi.heading)
    if h_deva and body:
      body = f"**{h_deva}**\n\n{body}"
    elif h_deva:
      body = f"**{h_deva}**"
  if body:
    paras.append(body)
  fn_md = _format_footnotes_md(bi.footnotes)
  if fn_md:
    paras.append(fn_md)
  return paras


def _format_verse_group_trans_paras(vg: VerseGroupItem) -> List[str]:
  paras: List[str] = []
  body = _join_raw_paragraphs(vg.trans_lines)
  if vg.heading:
    h_deva = clean_and_transliterate_kannada(vg.heading)
    if h_deva and body:
      body = f"**{h_deva}**\n\n{body}"
    elif h_deva:
      body = f"**{h_deva}**"
  if body:
    paras.append(body)
  fn_md = _format_footnotes_md(vg.footnotes)
  if fn_md:
    paras.append(fn_md)
  return paras


def _build_chapter_verse_payloads(
  pc: ParsedChapter,
  ch_dir: Path,
) -> Tuple[List[str], Dict[int, List[str]], Dict[int, int]]:
  """Route every BhashyaItem & VerseGroupItem cleanly to ``(_index_paras, by_verse_paras, redirects)``."""
  idx_path = ch_dir / "_index.md"
  idx_has_sh = bool(idx_path.exists() and _get_shankara_unit_gaps(idx_path))

  v_files: Dict[int, Path] = {}
  v_gaps: Dict[int, List[str]] = {}
  for fp in sorted(ch_dir.iterdir()):
    if fp.is_file() and fp.name != "_index.md" and re.match(r"^\d{2}_", fp.name):
      vn = int(fp.name[:2])
      v_files[vn] = fp
      v_gaps[vn] = _get_shankara_unit_gaps(fp)

  idx_paras: List[str] = []
  by_vn: Dict[int, List[str]] = {}
  redirects: Dict[int, int] = {}

  # 1. Chapter intro BhashyaItems (before verse 1)
  for bi in pc.intro_bhashya:
    ps = _format_bhashya_item_paras(bi)
    if idx_has_sh:
      idx_paras.extend(ps)
    else:
      # Ch 7, 8, 10, 11, 17: opening bhāṣya lives in 01_*.md!
      by_vn.setdefault(1, []).extend(ps)

  # 2. Verse groups + trailing lead-in routing
  for gi, vg in enumerate(pc.verse_groups):
    vns = vg.vns
    if not vns:
      continue
    trans_paras = _format_verse_group_trans_paras(vg)
    nxt_vns = pc.verse_groups[gi + 1].vns if gi + 1 < len(pc.verse_groups) else []
    nxt_vn = nxt_vns[0] if nxt_vns else None

    # Ch 18 p.1122-1123 blurred scan omits 18.70; do NOT emit a misleading redirect from 18.70 -> 18.69!
    if pc.chapter == 18 and 69 in vns and 70 in vns:
      vns = [v for v in vns if v != 70]

    # Check if this verse group spans multiple verses AND has separate शङ्करः in vns[1:]
    # Case A: No BhashyaItems (Ch 1, Ch 2.1-9) or Ch 5 redirects (05/09, 05/28)
    non_empty_sh_vns = [v for v in vns if v_gaps.get(v)]
    if not non_empty_sh_vns or len(non_empty_sh_vns) == 1:
      canon = non_empty_sh_vns[0] if non_empty_sh_vns else vns[0]
      by_vn.setdefault(canon, []).extend(trans_paras)
      for bi in vg.bhashya_items:
        # Check if last bhashya_item is a lead-in to nxt_vn's GAP[0]!
        if nxt_vn and bi is vg.bhashya_items[-1] and v_gaps.get(nxt_vn) and bi.bhashya_sa_kn:
          sc_cur = _score_sa_match(bi.bhashya_sa_kn, v_gaps[canon][-1]) if v_gaps.get(canon) else 0.0
          sc_nxt = _score_sa_match(bi.bhashya_sa_kn, v_gaps[nxt_vn][0])
          if sc_nxt > sc_cur + 0.15 and sc_nxt >= 0.35:
            by_vn.setdefault(nxt_vn, []).extend(_format_bhashya_item_paras(bi))
            continue
        by_vn.setdefault(canon, []).extend(_format_bhashya_item_paras(bi))
      for v_sib in vns:
        if v_sib != canon:
          redirects[v_sib] = canon
    else:
      # Case B: Multiple verses in group AND multiple have separate शङ्करः (e.g. 16.1-3, 2.42-44, 12.3-4)
      by_vn.setdefault(vns[0], []).extend(trans_paras)
      if len(vg.bhashya_items) >= len(non_empty_sh_vns):
        # Align each BhashyaItem to best matching verse in non_empty_sh_vns monotonically
        # (and check last item against nxt_vn too!)
        cand_vns = list(non_empty_sh_vns)
        if nxt_vn and v_gaps.get(nxt_vn):
          cand_vns_with_nxt = cand_vns + [nxt_vn]
        else:
          cand_vns_with_nxt = cand_vns

        cur_vi = 0
        for bi_idx, bi in enumerate(vg.bhashya_items):
          is_last = (bi_idx == len(vg.bhashya_items) - 1)
          pool = cand_vns_with_nxt if is_last else cand_vns
          best_v = cand_vns[min(cur_vi, len(cand_vns) - 1)]
          best_sc = -1.0
          for vi_pos in range(cur_vi, len(pool)):
            v_cand = pool[vi_pos]
            if v_cand == nxt_vn:
              sc = _score_sa_match(bi.bhashya_sa_kn, v_gaps[v_cand][0]) - 0.12
            else:
              sc = max((_score_sa_match(bi.bhashya_sa_kn, g) for g in v_gaps[v_cand]), default=0.0)
            if sc > best_sc:
              best_sc = sc
              best_v = v_cand
          if best_v in cand_vns:
            cur_vi = max(cur_vi, cand_vns.index(best_v))
          by_vn.setdefault(best_v, []).extend(_format_bhashya_item_paras(bi))
        for v_c in non_empty_sh_vns:
          if v_c not in by_vn and v_c not in redirects:
            redirects[v_c] = vns[0]
      else:
        # Single combined BhashyaItem for multiple verses (e.g. 2.42-44, 11.41-42) ->
        # Check if individual sentences of bi.bhashyartha_lines can distribute across non_empty_sh_vns
        # via bilingual_aligner across concatenated units!
        concat_units: List[str] = []
        unit_owner: List[int] = []
        for v_c in non_empty_sh_vns:
          for g in v_gaps[v_c]:
            concat_units.append(g)
            unit_owner.append(v_c)

        all_bi_paras: List[str] = []
        for bi in vg.bhashya_items:
          if nxt_vn and bi is vg.bhashya_items[-1] and v_gaps.get(nxt_vn) and len(vg.bhashya_items) > 1:
            sc_cur = max((_score_sa_match(bi.bhashya_sa_kn, g) for g in v_gaps[vns[-1]]), default=0.0)
            sc_nxt = _score_sa_match(bi.bhashya_sa_kn, v_gaps[nxt_vn][0])
            if sc_nxt > sc_cur + 0.15 and sc_nxt >= 0.35:
              by_vn.setdefault(nxt_vn, []).extend(_format_bhashya_item_paras(bi))
              continue
          all_bi_paras.extend(_format_bhashya_item_paras(bi))

        if all_bi_paras and concat_units:
          sent_items = _split_sentences_safe(all_bi_paras)
          frags = [s for _, s in sent_items]
          aligned = ba.align_fragments_to_units(frags, concat_units, kind="sa", w_lin=1.5, w_quad=15.0)
          per_v_items: Dict[int, List[Tuple[int, str]]] = {}
          for item, u_idx in zip(sent_items, aligned):
            owner_v = unit_owner[u_idx]
            per_v_items.setdefault(owner_v, []).append(item)
          for v_c in non_empty_sh_vns:
            items_c = per_v_items.get(v_c, [])
            if items_c:
              by_vn.setdefault(v_c, []).append(_join_aligned_frags(items_c))
            elif v_c not in by_vn:
              redirects[v_c] = vns[0]
        else:
          for v_c in non_empty_sh_vns:
            if v_c != vns[0] and v_c not in by_vn:
              redirects[v_c] = vns[0]

  return idx_paras, by_vn, redirects


# --- File writers (100% idempotent, 0-byte diff on existing blocks) ---

def _apply_to_shankara_container(
  body: str,
  paras: List[str],
  *,
  title: str = TITLE_BASE,
  is_redirect: bool = False,
  redirect_target: Optional[int] = None,
) -> str:
  """Insert ``paras`` (or redirect) into ``<details><summary>शङ्करः</summary>`` -> ``सर्वाष् टीकाः``
  or at top-level / single top-level ``सर्वाष् टीकाः`` when ``शङ्करः`` is absent or redirect."""
  top_blocks = details_common.parse_details(body)
  sh_blks = [b for b in top_blocks if b.title == "शङ्करः"]

  if is_redirect and redirect_target is not None:
    v_deva = sanscript.transliterate(str(redirect_target), sanscript.IAST, sanscript.DEVANAGARI)
    redir_body = f"[[{v_deva}-तमस्य व्याख्या दृश्या।]]"
    if sh_blks and not ("दृश्या।]]" in sh_blks[0].body and len(sh_blks[0].body.strip()) < 100):
      sh = sh_blks[0]
      segs = details_common.split_details_and_gaps(sh.body_raw)
      done = False
      new_sh_parts: List[str] = []
      for blk, raw in segs:
        if blk is not None and blk.title == "सर्वाष् टीकाः" and not done:
          new_sh_parts.append(_insert_into_sarvash_tikah_unit(raw, title, redir_body))
          done = True
        elif blk is not None and blk.title == "सर्वाष् टीकाः":
          b0 = details_common.parse_details(raw)[0]
          cleaned_in = _remove_existing_saccid_blocks(b0.body_raw)
          if cleaned_in != b0.body_raw:
            new_sh_parts.append(raw[: b0.body_start] + "\n\n" + cleaned_in.strip("\n") + "\n" + raw[b0.close_start :])
          else:
            new_sh_parts.append(raw)
        else:
          new_sh_parts.append(raw)
      new_sh_body = "".join(new_sh_parts)
      new_body = body[: sh.body_start] + new_sh_body + body[sh.close_start :]
      return _remove_existing_saccid_blocks(new_body)
    elif len(top_blocks) == 1 and top_blocks[0].title == "सर्वाष् टीकाः":
      st = top_blocks[0]
      new_st = _insert_into_sarvash_tikah_unit(body[st.start : st.end], title, redir_body)
      return body[: st.start] + new_st + body[st.end :]
    else:
      return _insert_block_in_container(body, title, redir_body, after_patterns=(r"^शङ्करः$",))

  full_md = "\n\n".join(p.strip() for p in paras if p.strip())
  if not full_md:
    if sh_blks:
      sh = sh_blks[0]
      segs = details_common.split_details_and_gaps(sh.body_raw)
      new_sh_parts: List[str] = []
      for blk, raw in segs:
        if blk is not None and blk.title == "सर्वाष् टीकाः":
          b0 = details_common.parse_details(raw)[0]
          cleaned_in = _remove_existing_saccid_blocks(b0.body_raw)
          if cleaned_in != b0.body_raw:
            new_sh_parts.append(raw[: b0.body_start] + "\n\n" + cleaned_in.strip("\n") + "\n" + raw[b0.close_start :])
          else:
            new_sh_parts.append(raw)
        else:
          new_sh_parts.append(raw)
      body = body[: sh.body_start] + "".join(new_sh_parts) + body[sh.close_start :]
    return _remove_existing_saccid_blocks(body)

  if not sh_blks or ("दृश्या।]]" in sh_blks[0].body and len(sh_blks[0].body.strip()) < 100):
    if len(top_blocks) == 1 and top_blocks[0].title == "सर्वाष् टीकाः":
      st = top_blocks[0]
      new_st = _insert_into_sarvash_tikah_unit(body[st.start : st.end], title, full_md)
      return body[: st.start] + new_st + body[st.end :]
    return _insert_block_in_container(body, title, full_md, after_patterns=(r"^शङ्करः$",))

  sh = sh_blks[0]
  segs = details_common.split_details_and_gaps(sh.body_raw)
  unit_texts: List[str] = []
  st_indices: List[int] = []
  cur_gap = ""
  for si, (blk, raw) in enumerate(segs):
    if blk is None:
      cur_gap += raw
    elif blk.title == "सर्वाष् टीकाः":
      unit_texts.append(cur_gap.strip())
      st_indices.append(si)
      cur_gap = ""

  if not st_indices:
    return _insert_block_in_container(body, title, full_md, after_patterns=(r"^शङ्करः$",))

  per_unit_items: Dict[int, List[Tuple[int, str]]] = {u: [] for u in range(len(st_indices))}
  if len(st_indices) == 1:
    sent_items = _split_sentences_safe(paras)
    per_unit_items[0] = sent_items if sent_items else [(0, full_md)]
  else:
    sent_items = _split_sentences_safe(paras)
    frags = [s for _, s in sent_items]
    aligned = ba.align_fragments_to_units(frags, unit_texts, kind="sa", w_lin=2.0, w_quad=25.0)
    for item, u in zip(sent_items, aligned):
      per_unit_items[u].append(item)

  new_sh_parts: List[str] = []
  st_pos = 0
  for si, (blk, raw) in enumerate(segs):
    if blk is not None and blk.title == "सर्वाष् टीकाः":
      items = per_unit_items.get(st_pos, [])
      if items:
        chunk_md = _join_aligned_frags(items)
        new_sh_parts.append(_insert_into_sarvash_tikah_unit(raw, title, chunk_md))
      else:
        b0 = details_common.parse_details(raw)[0]
        cleaned_in = _remove_existing_saccid_blocks(b0.body_raw)
        if cleaned_in != b0.body_raw:
          new_sh_parts.append(raw[: b0.body_start] + "\n\n" + cleaned_in.strip("\n") + "\n" + raw[b0.close_start :])
        else:
          new_sh_parts.append(raw)
      st_pos += 1
    else:
      new_sh_parts.append(raw)

  new_sh_body = "".join(new_sh_parts)
  new_body = body[: sh.body_start] + new_sh_body + body[sh.close_start :]
  return _remove_existing_saccid_blocks(new_body)


def _split_fm(txt: str) -> Tuple[str, str]:
  m = re.match(r"\A(\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$))", txt, flags=re.S)
  fm = m.group(1) if m else ""
  return fm, txt[len(fm) :]


def run_interleave(*, dry_run: bool = True, verbose: bool = False) -> Dict[str, object]:
  v1_lines = VOL1_TXT.read_text(encoding="utf-8").splitlines()
  v2_lines = VOL2_TXT.read_text(encoding="utf-8").splitlines()

  changed_files: List[str] = []
  per_ch_stats: List[Dict[str, object]] = []

  # 1. Root _index.md (Saccidānandendra Upodghāta + Śaṅkara Upodghāta translation)
  upodghata_md, sh_up_sections = parse_frontmatter_and_upodghata()
  root_idx = STATIC_ROOT / "_index.md"
  orig_root = root_idx.read_text(encoding="utf-8")
  fm_r, body_r = _split_fm(orig_root)
  # First interleave Śaṅkara's Upodghāta Kannada translation inside <summary>शङ्करः</summary>
  body_r = _apply_to_shankara_container(body_r, sh_up_sections, title=TITLE_BASE)
  # Then insert Saccidānandendra's own Upodghāta at top-level (before विश्वास-टिप्पनी if any)
  body_r = _insert_block_in_container(
    body_r,
    TITLE_UPODGHATA,
    upodghata_md,
    after_patterns=(r"^उपनिषद्ब्रह्मयोगी", r"^शङ्करानन्दः", r"^श्रीधर-स्वामी", r"^वासुदेवशास्त्री", r"^Mahadeva Sastri", r"^आनन्दगिरिः", r"^शङ्करः"),
  )
  new_root = fm_r + body_r
  assert details_common.has_balanced_details(new_root), f"Unbalanced details in {root_idx}"
  assert not re.search(r"[\u0c80-\u0cff]", new_root), f"Remaining Kannada in {root_idx}"
  if new_root != orig_root:
    changed_files.append(str(root_idx))
    if not dry_run:
      root_idx.write_text(new_root, encoding="utf-8")

  # 2. Chapters 1..18
  ch_dirs = {
    int(d.name[:2]): d
    for d in sorted(STATIC_ROOT.iterdir())
    if d.is_dir() and re.match(r"^\d{2}_", d.name)
  }

  for ch, vol, s_ln, e_ln, sum_s, sum_e in CHAPTER_SPECS:
    src_lines = v1_lines if vol == 1 else v2_lines
    body_slice = src_lines[s_ln - 1 : e_ln]
    sum_slice = src_lines[sum_s - 1 : sum_e] if (sum_s and sum_e) else None
    pc = _parse_chapter(ch, body_slice, sum_slice)
    cdir = ch_dirs[ch]

    idx_paras, by_vn, redirects = _build_chapter_verse_payloads(pc, cdir)

    # Chapter _index.md
    idx_p = cdir / "_index.md"
    idx_written = False
    if idx_p.exists() and (idx_paras or pc.summary_md):
      orig_i = idx_p.read_text(encoding="utf-8")
      fm_i, body_i = _split_fm(orig_i)
      if idx_paras:
        body_i = _apply_to_shankara_container(body_i, idx_paras, title=TITLE_BASE)
      if pc.summary_md:
        body_i = _insert_block_in_container(
          body_i,
          TITLE_AVATARIKA,
          pc.summary_md,
          after_patterns=(r"^धनपतिः", r"^मधुसूदन", r"^श्रीधर", r"^Mahadeva", r"^शङ्करः"),
        )
      new_i = fm_i + body_i
      assert details_common.has_balanced_details(new_i), f"Unbalanced details in {idx_p}"
      assert not re.search(r"[\u0c80-\u0cff]", new_i), f"Remaining Kannada in {idx_p}"
      if new_i != orig_i:
        changed_files.append(str(idx_p))
        idx_written = True
        if not dry_run:
          idx_p.write_text(new_i, encoding="utf-8")

    # Verse files (iterate ALL existing verse files so removed/updated redirects clean up idempotently)
    direct_cnt = 0
    redir_cnt = 0
    bytes_added = 0
    for fp in sorted(cdir.iterdir()):
      if not fp.is_file() or fp.name == "_index.md" or not re.match(r"^\d{2}_", fp.name):
        continue
      vn = int(fp.name[:2])
      orig_v = fp.read_text(encoding="utf-8")
      fm_v, body_v = _split_fm(orig_v)
      if vn in redirects:
        new_body_v = _apply_to_shankara_container(
          body_v, [], title=TITLE_BASE, is_redirect=True, redirect_target=redirects[vn]
        )
        redir_cnt += 1
      elif vn in by_vn:
        new_body_v = _apply_to_shankara_container(body_v, by_vn[vn], title=TITLE_BASE)
        direct_cnt += 1
      else:
        new_body_v = _apply_to_shankara_container(body_v, [], title=TITLE_BASE)
      new_v = fm_v + new_body_v
      assert details_common.has_balanced_details(new_v), f"Unbalanced details in {fp}"
      assert not re.search(r"[\u0c80-\u0cff]", new_v), f"Remaining Kannada in {fp}"
      bytes_added += len(new_v.encode("utf-8")) - len(orig_v.encode("utf-8"))
      if new_v != orig_v:
        changed_files.append(str(fp))
        if not dry_run:
          fp.write_text(new_v, encoding="utf-8")

    per_ch_stats.append({
      "ch": ch,
      "direct": direct_cnt,
      "redirect": redir_cnt,
      "total": direct_cnt + redir_cnt,
      "idx_updated": idx_written,
      "bytes_delta": bytes_added,
    })
    if verbose:
      print(
        f"Ch {ch:02d}: direct={direct_cnt:2d}, redir={redir_cnt:2d}, total={direct_cnt + redir_cnt:2d}, "
        f"idx={idx_written}, delta={bytes_added:+d} B"
      )

  return {
    "changed_count": len(changed_files),
    "changed_files": changed_files,
    "per_chapter": per_ch_stats,
  }


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--apply", action="store_true", help="Write changes (default is dry-run).")
  ap.add_argument("--verbose", action="store_true", help="Print per-chapter coverage.")
  args = ap.parse_args()
  res = run_interleave(dry_run=not args.apply, verbose=args.verbose)
  print(f"Done (dry_run={not args.apply}): {res['changed_count']} files changed.")


if __name__ == "__main__":
  main()
