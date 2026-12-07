#!/usr/bin/env python3
"""Idempotent extractor, cleaner, Tamil->Devanāgarī transliterator, and interleaver
for Uttamūr Vīrarāghavācārya's 1972 Tamil *Gītārtham* (``gItArtham_ta.pdf.txt``)
into ``mahAbhAratam/static/.../rAmAnujaH/sarvASh_TIkAH/``, followed by surgical
``js_include`` prefill refresh in ``sarva-prastutiH/``.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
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
from indic_transliteration import aksharamukha_helper, sanscript

SRC_TXT = Path(
  "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/uttamUr-vIrarAghavAchAryaH/gItArtham_ta.pdf.txt"
)
STATIC_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/rAmAnujaH/sarvASh_TIkAH"
)
MULA_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/mUlam"
)
HOST_DIR = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH"
)
HUGO_BASE_DIR = "/home/vvasuki/gitland/vishvAsa"

TITLE_BASE = "उत्तमूरु-वीरराघवः - गीतार्थम् (त) (यान्त्रिक-पाठः)"
TITLE_UPODGHATA = f"{TITLE_BASE} - उपोद्घातः"
TITLE_AVATARIKA = f"{TITLE_BASE} - अवतारिका"
SOURCE_NOTE = "Source: Uttamūr Vīrarāghavācārya, Gītārtham (1972 Tamil), Google Drive OCR"

CH_BOUNDS: List[Tuple[int, int, int]] = [
  (1, 2011, 2968),
  (2, 2974, 4880),
  (3, 4884, 5983),
  (4, 5984, 7103),
  (5, 7105, 7843),
  (6, 7844, 9102),
  (7, 9105, 9998),
  (8, 10001, 10799),
  (9, 10802, 11806),
  (10, 11808, 12881),
  (11, 12884, 14556),
  (12, 14561, 15104),
  (13, 15108, 16004),
  (14, 16008, 16662),
  (15, 16666, 17212),
  (16, 17216, 17796),
  (17, 17800, 18488),
  (18, 18492, 20570),
]

# Consonant-only skeleton for fast, OCR-resilient verse anchoring across Devanagari & Tamil
_TA_CONS = {
  "க": "k", "ங": "n", "ச": "c", "ஜ": "c", "ஞ": "n", "ட": "w", "ண": "n",
  "த": "t", "ந": "n", "ன": "n", "ப": "p", "ம": "n",
  "ய": "y", "ர": "r", "ற": "r", "ல": "l", "ள": "l", "ழ": "l", "வ": "v",
  "ஷ": "c", "ஸ": "c", "ஹ": "h", "ஶ": "c",
}
_DEVA_CONS_TRANS = str.maketrans({
  "K": "k", "g": "k", "G": "k",
  "C": "c", "j": "c", "J": "c", "S": "c", "z": "c", "s": "c",
  "W": "w", "q": "w", "Q": "w",
  "T": "t", "d": "t", "D": "t",
  "P": "p", "b": "p", "B": "p",
  "M": "n", "m": "n", "N": "n", "Y": "n", "R": "n", "f": "n",
  "a": "", "A": "", "i": "", "I": "", "u": "", "U": "",
  "f": "", "F": "", "x": "", "X": "", "e": "", "E": "", "o": "", "O": "",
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
    if ch in _TA_CONS:
      out.append(_TA_CONS[ch])
    elif ("a" <= ch <= "z") or ("A" <= ch <= "Z"):
      c = ch.translate(_DEVA_CONS_TRANS).lower()
      if c:
        out.append(c)
  return re.sub(r"(.)\1+", r"\1", "".join(out))


def _kgrams(s: str, k: int = 4) -> set[str]:
  return {s[i : i + k] for i in range(max(0, len(s) - k + 1))}


def _strip_ocr_jitter(s: str) -> str:
  for a, b in (
    ("\\-", "-"), ("\\.", "."), ("\\!", "!"), ("\\[", "["),
    ("\\]", "]"), ("\\,", ","), ("\\?", "?"), ("\\:", ":"),
  ):
    s = s.replace(a, b)
  s = s.replace("**", "").replace("*", "")
  # Strip stray markdown heading prefixes inside prose
  s = re.sub(r"^#{1,6}\s+", "", s.strip())
  return s


_RUNNING_HEADER_PREFIX_RE = re.compile(
  r"^(?:கீதார்த்தம்?|கீதார்த்தம|பகவத்கீதை|பகவத்\s*கீதை|கீதாஸாரம்|கீதார்த்தஸங்க்ரஹவுரை)\s*(?:அ\.?\s*[\d.\-–,\s*]+|\d[\d.\-–,\s*]+)"
)
_RUNNING_HEADER_ONLY_RE = re.compile(
  r"^(?:கீதார்த்தம்?|கீதார்த்தம|பகவத்கீதை|பகவத்\s*கீதை|கீதாஸாரம்|கீதார்த்தஸங்க்ரஹவுரை)\s*(?:அ\.?\s*[\d.\-–,\s]*)?$"
)
_MARGIN_NOISE_RE = re.compile(
  r"^(?:Laj\s*\d|Nr\.?\s*P|See\s|Sie\s|Sec\s|Beer\s|fee\s|NH•P|TOT\s+GOOGL|"
  r"CIBRARY|LIBRARY|ACADEMY|MELKOTE|KARNATAK|Acch\.?\s*No|printing\.|the\s+same\.|"
  r"\.?B,?\s*S\.?\s*\d|→\s*ASP|Serrir\.|Fee\s+Nr|Se\s+N\.?P|Se\s+\d|My\s+\d|X\d{2}\s+\d|"
  r"பகவானின்\s+பேச்சு\s+முற்றிற்று\.?|ஸ்ரீக்ருஷ்ணாய\s+பரமாத்மநே\s+நம:|சுபமஸ்து)$",
  re.I,
)
_CHAPTER_END_RE = re.compile(
  r"^(?:\(?(?:முதல்|இரண்டாம்|மூன்றாம்|நான்காம்|ஐந்தாம?|ஆறாம்|ஏழாம்|எட்டாம்|ஒன்பதாம்|பத்தாவது|பதினோராவது|12-?ஆம்|பதின்மூன்றாம்|பதினான்காம்|பதினைந்தாம்|பதினாறாம்|பதினேழாம்|பதினெட்டாம்)\s*[-–]?\s*(?:அத்யாயம்|அத்தியாயம்)\s*(?:முற்றும்|முற்றிற்று)\.?\s*\)?|"
  r"இவ்வாறு\s+எல்லா\s+உபநிஷத்துக்களின்\s+ஸாரமான\s+பகவத்கீதாபர்வம்\s+முற்றும்\.?|[\*\-\s]+)$"
)


def _clean_noise_line(raw: str) -> str:
  s = _strip_ocr_jitter(raw)
  if not s:
    return ""
  # Remove stray standalone Tamil AU length mark (OCR artifact) not attached to a consonant/o
  s = re.sub(r"(?<![\u0b92-\u0bb9\u0bca])\u0bd7", "", s)
  # Strip running header prefix while keeping trailing content (e.g. chapter heading)
  s = _RUNNING_HEADER_PREFIX_RE.sub("", s).strip()
  # Strip trailing running header attached at end of prose line
  s = re.sub(
    r"\s+(?:கீதார்த்தம்?|பகவத்கீதை)\s*அ\.?\s*[\d.\-–,\s]+\s*$",
    "",
    s,
  ).strip()
  if not s or _RUNNING_HEADER_ONLY_RE.match(s):
    return ""
  if _CHAPTER_END_RE.match(s):
    return ""
  if _MARGIN_NOISE_RE.match(s):
    return ""
  if re.match(r"^(?:See|Sie|Sec|Beer|fee|Nr\.?\s*P|Se\s+N\.?P|Serrir\.|NH•P)\b", s, re.I):
    if len(re.findall(r"[\u0b85-\u0bb9]", s)) < 18:
      return ""
  # Standalone page numbers or OCR digit garbage
  if re.match(r"^[\d\s.\-–/*|]+$", s) and not re.match(r"^\(\d{1,2}\)$", s):
    return ""
  # Trailing handwritten English margin note
  s = re.sub(r"\s+\*?\s*(?:See|Sie|Nr|EST|but\s+on)\s+[A-Za-z0-9.,\-/'\" ]{10,}$", "", s).strip()
  # Inline handwritten margin refs like "See Nr. P. 26-2-74/76" or "Nr. P. 28-6-12/64"
  s = re.sub(r"\s*(?:See|Sie|Sec|Nr\.?)\s+(?:Nr\.?\s*)?P\.?\s*[\d.\-/]{4,}", "", s).strip()
  # Stray non-verse-number pure-ASCII/symbol lines (< 3 Tamil/Deva letters unless (N))
  if len(re.findall(r"[\u0905-\u0963\u0b85-\u0bb9]", s)) < 3 and not re.match(r"^\(?\d{1,2}\)?$", s):
    return ""
  return s


def _expand_mixed_lines(raw_lines: List[str]) -> List[Tuple[int, str]]:
  """Return ``[(orig_1based_lno, cleaned_or_split_line)]`` splitting merged lines cleanly."""
  out: List[Tuple[int, str]] = []
  for idx, raw in enumerate(raw_lines, 1):
    s = _clean_noise_line(raw)
    if not s:
      if not raw.strip():
        out.append((idx, ""))
      continue

    chunks: List[str] = [s]
    # Split "<shloka || N ||> <trailing text>" on same line (e.g. 1.34, 12.14)
    c2: List[str] = []
    for ch_s in chunks:
      m_sh_ta = re.match(
        r"^(.+?(?:\|\||॥|\|)\s*(?:[०-९\d]+)\s*(?:\|\||॥|\|+|\]|\}))\s+(.{6,})$",
        ch_s,
      )
      if m_sh_ta and len(re.findall(r"[\u0905-\u0963\u0b85-\u0bb9]", m_sh_ta.group(1))) >= 12:
        c2.extend([m_sh_ta.group(1).strip(), m_sh_ta.group(2).strip()])
      else:
        c2.append(ch_s)

    # Split "<Tamil avatārikā> <Devanāgarī śloka>" or "<Deva note> <Tamil avatārikā>"
    c3: List[str] = []
    for ch_s in c2:
      m_av_sh = re.match(
        r"^(.{12,}?[\u0b80-\u0bff][^\u0900-\u097f]{0,10}(?:[-:]|\.)\s*)([\u0900-\u097f].{18,})$",
        ch_s,
      )
      if m_av_sh and len(re.findall(r"[\u0905-\u0963]", m_av_sh.group(2))) >= 15 and (
        "॥" in m_av_sh.group(2) or "||" in m_av_sh.group(2) or len(re.findall(r"[\u0b80-\u0bff]", m_av_sh.group(2))) < 8
      ):
        c3.extend([m_av_sh.group(1).strip(), m_av_sh.group(2).strip()])
        continue
      m_sa_ta = re.match(
        r"^([\u0900-\u097f][^\u0b80-\u0bff]{40,}[।॥])\s+([\u0b80-\u0bff].{15,})$",
        ch_s,
      )
      if m_sa_ta and len(re.findall(r"[\u0b85-\u0bb9]", m_sa_ta.group(2))) >= 12:
        c3.extend([m_sa_ta.group(1).strip(), "", m_sa_ta.group(2).strip()])
        continue
      c3.append(ch_s)

    # Split "... (N) <trailing avatārikā>" on the same line (e.g. 14.10)
    for ch_s in c3:
      m_num_split = re.match(
        r"^(.{25,}\(\d{1,2}\))\s+([\u0b80-\u0bff\u0900-\u097f].{12,})$",
        ch_s,
      )
      if m_num_split and len(re.findall(r"[\u0b85-\u0bb9]", m_num_split.group(2))) >= 10:
        out.append((idx, m_num_split.group(1).strip()))
        out.append((idx, ""))
        out.append((idx, m_num_split.group(2).strip()))
      else:
        out.append((idx, ch_s))
  return out


def _is_shloka_cand(s: str) -> bool:
  if not s:
    return False
  deva_n = len(re.findall(r"[\u0905-\u0963]", s))
  ta_n = len(re.findall(r"[\u0b85-\u0bb9]", s))
  if deva_n < 10 and ta_n < 12:
    return False
  if (" - " in s or ":-" in s) and "||" not in s and "॥" not in s:
    return False
  if ta_n >= 15 and deva_n < 5 and not re.search(r"[|\]\d]", s) and re.search(r"[-.,?]$", s):
    return False
  return True


def _has_padavurai_marker(s: str) -> bool:
  """Return True if line carries 2-column padavurai gloss separators."""
  if not s:
    return False
  # Pure Sanskrit commentary line is never padavurai
  ta_n = len(re.findall(r"[\u0b80-\u0bff]", s))
  deva_n = len(re.findall(r"[\u0900-\u097f]", s))
  if deva_n >= 30 and ta_n < 10:
    return False
  # Leading dash or colon
  if re.match(r"^[-:]+\s*", s) and len(s) < 100:
    return True
  # Mid-line ":-" (colon-dash) in Tamil almost always marks padavurai (except "தாவது:-" / "ஆவது:-" / "என்னில்:-")
  if len(s) < 140 and re.search(r"(?<!தாவது)(?<!ஆவது)(?<!என்னில்)(?<!எனில்):-", s) and not re.search(r":-\s*$", s):
    return True
  # Short leading pratika (1-2 tokens) + :- / - on lines < 85 chars
  if len(s) < 85 and re.match(r"^(?:[^\s]{1,8}\s+){0,2}[^\s]{1,8}\s*[:-]\s*", s):
    return True
  # Mid-line short garbled/pratika 1-4 char token(s) followed by :- or - (never valid in Tamil prose!)
  if len(s) < 110 and re.search(
    r"(?:^|\s)[A-Za-z\u0b80-\u0bff\u0900-\u097f.:]{1,4}(?:\s+[A-Za-z\u0b80-\u0bff\u0900-\u097f.:]{1,3})?\s*[:-]\s",
    s,
  ):
    return True
  # Multiple gloss separators anywhere on a line < 240 chars
  if len(s) < 240 and len(re.findall(r"(?:^|\s)[A-Za-z\u0b80-\u0bff\u0900-\u097f.:]{1,18}\s*[:-]", s)) >= 2:
    return True
  return False


def _is_wide_prose_line(s: str) -> bool:
  """Return True if ``s`` looks like single-column poḻippurai or Sanskrit prose."""
  if not s:
    return False
  ta_n = len(re.findall(r"[\u0b80-\u0bff]", s))
  deva_n = len(re.findall(r"[\u0900-\u097f]", s))
  if deva_n >= 30 and ta_n < 10 and not re.search(r"(?:॥|\|\|)\s*[०-९\d]+\s*(?:॥|\|\|)", s):
    return True
  if _has_padavurai_marker(s):
    return False
  if ta_n >= 46:
    return True
  if re.search(r"(?:\(\s*\d{1,2}(?:\s*[-–,]\s*\d{1,2})*\s*\)|\.\d{1,2})\s*$", s) and ta_n >= 20:
    return True
  return False


def _is_prose_line(s: str) -> bool:
  return _is_wide_prose_line(s)


def _is_avatarika_line(s: str) -> bool:
  if not s or _has_padavurai_marker(s):
    return False
  ta_n = len(re.findall(r"[\u0b80-\u0bff]", s))
  if ta_n < 10:
    return False
  if re.search(
    r"(?:கிறார்|கிறான்|கின்றார்|கின்றான்|னார்|னான்|வது|படும்|ப்படும்|பெறும்|ன்னில்|னில்)\s*[-:—.]*\s*$"
    r"|(?:மறுமொழி|மறுமாற்றம்|மேலே)\s*[-:—]*\s*$",
    s,
  ):
    return True
  return False


# --- Tamil -> Devanagari transliteration & cleanup ---

def _clean_and_transliterate_chunk(text: str) -> str:
  """Clean OCR artifacts in Tamil+Devanāgarī text and transliterate ONLY Tamil runs via aksharamukha."""
  if not text.strip():
    return ""
  # Fix Tamil mid-word OCR spaces BEFORE transliteration
  s = fixer.fix_tamil_ocr_midword_spaces(text)
  # Collapse broken line-wrap spaces before isolated dead Tamil consonants (e.g. "சொல் லாமலே" when line wrapped? Only safe ones are already in fixer; preserve valid sandhi!)
  # Collapse single newlines safely
  s = space_helper.remove_fake_newlines_safe(s).strip()
  # Normalize "||" -> "॥" and "|" -> "।" before Devanagari symbol cleanup
  s = s.replace("||", "॥").replace("|", "।")
  # Clean existing Devanāgarī spans verbatim
  s = regex.sub(
    r"[\u0900-\u097f][\u0900-\u097f\s।॥०-९॰\-]*[\u0900-\u097f।॥०-९]",
    lambda m: fixer.fix_lazy_anusvaara(
      fixer.fix_misused_devanagari_symbols(m.group(0), fix_ocr=True),
      preserve_brackets=True,
    ),
    s,
  )
  # Transliterate ONLY Tamil runs (preserving Devanāgarī, Latin, numbers, punctuation)
  s = regex.sub(
    r"[\u0b80-\u0bff]+(?:\s+[\u0b80-\u0bff]+)*",
    lambda m: aksharamukha_helper.transliterate_tamil(m.group(0), dest_script="DEVANAGARI"),
    s,
  )
  # Fix Manipravala ":" used as visarga after Devanagari letters (never touch ":-")
  s = regex.sub(r"(?<=[\u0905-\u094c\u0950-\u0963]):(?![-\s]*[—=]|-)", "ः", s)
  # Convert sentence-ending "." after Devanagari letters into "।" (keep abbreviations & verse nums)
  s = regex.sub(r"(?<=[\u0900-\u097f])\.(?=\s|$|[)”\"'])", "।", s)
  s = regex.sub(r"(?<!।)।।(?!।)", "॥", s)
  # Remove any stray # headings inside detail prose
  s = regex.sub(r"(?m)^#{1,6}\s+", "", s)
  # Normalize stray multiple spaces (not double-space EOL)
  s = regex.sub(r"[ \t]{2,}", " ", s).strip()
  return s


@dataclass
class VerseContent:
  chapter: int
  verse: int
  avatarika: str
  pozh_paras: List[str]
  redirect_to: Optional[int] = None


def parse_gitartham_source() -> Tuple[str, Dict[int, str], Dict[Tuple[int, int], VerseContent]]:
  """Parse ``gItArtham_ta.pdf.txt`` into ``(root_intro_md, ch_intros, verse_contents)``."""
  raw_lines = SRC_TXT.read_text(encoding="utf-8").splitlines()

  # 1. Root frontmatter (preface L106..120 + opening L1995..2010)
  preface_lines = [_clean_noise_line(raw_lines[i]) for i in range(105, 120)]
  # Join wrapped paragraphs in preface (separated by blank lines)
  preface_paras: List[str] = []
  cur: List[str] = []
  for ln in preface_lines:
    if not ln:
      if cur:
        preface_paras.append(" ".join(cur))
        cur = []
    else:
      cur.append(ln)
  if cur:
    preface_paras.append(" ".join(cur))

  # Book opening L1995..2010 (mangala + Yamuna summary + Bhāṣya upodghāta)
  opening_lines = [_clean_noise_line(raw_lines[i]) for i in range(1994, 2010)]
  opening_paras: List[str] = []
  cur = []
  for ln in opening_lines:
    if not ln:
      if cur:
        opening_paras.append(" ".join(cur))
        cur = []
    else:
      cur.append(ln)
  if cur:
    opening_paras.append(" ".join(cur))

  root_ta = "\n\n".join(p for p in preface_paras + opening_paras if p.strip())
  root_deva = f"{SOURCE_NOTE}\n\n{_clean_and_transliterate_chunk(root_ta)}"

  # 2. Erratum for 2.30 (L124..146) -> L131 is the avatārikā prose for 2.30
  err_2_30 = _clean_noise_line(raw_lines[130])  # L131

  # 3. Parse Chapters 1..18
  mula_ch_dirs = {
    int(d.name[:2]): d
    for d in sorted(MULA_ROOT.iterdir())
    if d.is_dir() and re.match(r"^\d{2}_", d.name)
  }

  ch_intros: Dict[int, str] = {}
  verse_map: Dict[Tuple[int, int], VerseContent] = {}

  # Expand lines with original line number tracking per chapter
  for ch, l_start, l_end in CH_BOUNDS:
    ch_raw = raw_lines[l_start - 1 : l_end]
    # Keep track of lines relative to l_start
    exp = _expand_mixed_lines(ch_raw)
    # exp entries have 1-based index within ch_raw
    exp_lines = [s for _, s in exp]

    # Chapter intro: lines before first shloka candidate / speaker label in ch
    # Identify verse anchors using mUlam/
    cdir = mula_ch_dirs[ch]
    vfiles = sorted([f for f in cdir.iterdir() if f.is_file() and f.name != "_index.md"])
    if ch == 13:
      vfiles = [f for f in vfiles if not f.name.startswith("01_")]
    if ch == 2:
      vfiles = [f for f in vfiles if not f.name.startswith("30_")]
    if ch == 3:
      vfiles = [f for f in vfiles if not f.name.startswith("43_")]

    cands = []
    for idx, s in enumerate(exp_lines):
      if _is_shloka_cand(s):
        win = " ".join(exp_lines[idx + off] for off in range(3) if idx + off < len(exp_lines) and exp_lines[idx + off])
        cands.append((idx, s, _kgrams(_cons_skel(s), 4), _kgrams(_cons_skel(win), 4)))

    V, C = len(vfiles), len(cands)
    verse_meta = []
    for vf in vfiles:
      vn = int(vf.name[:2])
      pdf_vn = (vn - 1) if ch == 13 else vn
      txt = vf.read_text(encoding="utf-8")
      body = txt.split("+++", 2)[2]
      blocks = details_common.parse_details(body)
      mula_raw = blocks[0].body if blocks else body
      mula_clean = re.sub(
        r"^(?:अर्जुन\s*उवाच|श्री\s*भगवानुवाच|सञ्जय\s*उवाच|संजय\s*उवाच|धृतराष्ट्र\s*उवाच)\s*",
        "",
        mula_raw.strip(),
      )
      lines_m = [l.strip() for l in mula_clean.splitlines() if l.strip()]
      verse_meta.append((vn, pdf_vn, _kgrams(_cons_skel(lines_m[0]), 4), _kgrams(_cons_skel(mula_clean), 4)))

    scores = np.zeros((V, C), dtype=np.float32)
    for i, (vn, pdf_vn, h1kg, fkg) in enumerate(verse_meta):
      vn_deva = sanscript.transliterate(str(pdf_vn), sanscript.IAST, sanscript.DEVANAGARI)
      num_re = re.compile(rf"(?:\|\||॥|।|\|)\s*(?:{pdf_vn}|{vn_deva})\s*(?:\|\||॥|।|\||$)")
      d1, df = max(1, len(h1kg)), max(1, len(fkg))
      for j, (_, s, sk1, skw) in enumerate(cands):
        sc = 0.55 * (len(h1kg & sk1) / d1) + 0.45 * (len(fkg & skw) / df)
        if num_re.search(s):
          sc += 0.12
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

    # Build shloka groups
    groups = []
    for i, (vn, pdf_vn, h1kg, fkg) in enumerate(verse_meta):
      idx = cands[path[i]][0]
      # Walk UP to Devanāgarī line 1 if anchor landed on Tamil translit
      sh_start = idx
      for back in range(1, 10):
        k = idx - back
        if k < 0:
          break
        s = exp_lines[k]
        if not s:
          continue
        if (" - " in s or ":-" in s) and "||" not in s and "॥" not in s:
          break
        deva_n = len(re.findall(r"[\u0905-\u0963]", s))
        if deva_n >= 10 and (len(_kgrams(_cons_skel(s), 4) & fkg) >= 2 or re.search(r"॥\s*[०-९\d]+\s*॥", s)):
          sh_start = k
        elif len(re.findall(r"[\u0b85-\u0bb9]", s)) >= 12 and "||" not in s and _is_prose_line(s):
          break

      if groups:
        prev = groups[-1]
        if sh_start <= prev["last_anchor"] + 12:
          between = [exp_lines[k] for k in range(prev["last_anchor"], sh_start) if exp_lines[k]]
          has_gloss_or_prose = any(
            (" - " in b or ":-" in b or len(re.findall(r"[\u0b85-\u0bb9]", b)) >= 40)
            and "||" not in b
            and "॥" not in b
            for b in between
          )
          if not has_gloss_or_prose:
            prev["vns"].append(vn)
            prev["pdf_vns"].append(pdf_vn)
            prev["last_anchor"] = idx
            prev["fkg"] = prev["fkg"] | fkg
            continue
      groups.append({
        "vns": [vn],
        "pdf_vns": [pdf_vn],
        "start_idx": sh_start,
        "last_anchor": idx,
        "fkg": set(fkg),
      })

    # Find shloka end for each group
    for gi, g in enumerate(groups):
      nxt_start = groups[gi + 1]["start_idx"] if gi + 1 < len(groups) else len(exp_lines)
      sh_end = g["last_anchor"]
      fkg_len = max(1, len(g["fkg"]))
      for k in range(g["last_anchor"], min(nxt_start, g["last_anchor"] + 16)):
        s = exp_lines[k]
        if not s:
          continue
        if (" - " in s or ":-" in s) and "||" not in s and "॥" not in s:
          break
        sk = _kgrams(_cons_skel(s), 4)
        overlap = len(sk & g["fkg"])
        # Tamil transliteration lines never end with "." (or ".N") and do not contain Tamil prose grammar markers
        is_prose_guard = bool(re.search(r"[.?!](?:\s*\d{1,2})?$|ஆவது|என்ற|படும்|ஆகும்|கூறிய|எனில்|அப்படியே|ஆகின்றனரே", s))
        if (
          (overlap >= 4 and not is_prose_guard)
          or (overlap >= 2 and len(s) < 160 and not is_prose_guard and not _is_avatarika_line(s))
          or (not is_prose_guard and re.search(r"(?:\|\||॥|\|)\s*\d+\s*(?:\|\||॥|\||\]|\})?", s))
        ):
          sh_end = k
          continue
        if _is_prose_line(s):
          break
      g["sh_end"] = sh_end

    # Extract pre-verse-1 lines (chapter intro + verse 1 avatārikā)
    first_sh = groups[0]["start_idx"]
    pre_lines = [exp_lines[k] for k in range(0, first_sh)]
    # Strip chapter heading line itself (e.g. "இனி ஆறாம் அத்தியாயம்", "பத்தாம் அத்தியாயம் -")
    pre_paras: List[str] = []
    cur_p: List[str] = []
    for s in pre_lines:
      if not s:
        if cur_p:
          pre_paras.append(" ".join(cur_p))
          cur_p = []
        continue
      if re.match(
        r"^(?:இனி\s+)?(?:2வது|மூன்றாம்|நான்காம்|ஐந்தாம்|ஆறாம்|ஏழாம்|எட்டாவது|ஒன்பதாம்|பத்தாம்|"
        r"பதினோராவது|பன்னிரண்டாம்|பதின்மூன்றாம்|பதினான்காம்|பதினைந்தாம்|பதினாறாம்|பதினேழாம்|பதினெட்டாம்)\s*"
        r"(?:அத்யாயம்|அத்தியாயம்)[.\s\-]*$",
        s,
      ):
        continue
      # Skip stray 2-col OCR noise above first shloka (like Ch 6 L7848-7849)
      if ch == 6 and ("லிங்கப்பண்டியநீய" in s or "மெறும்ந்நாள" in s):
        continue
      # For Ch 1, L1995..2010 already went to root _index.md
      if ch == 1 and not re.search(r"த்ருதராஷ்ட்ரன்", s):
        continue
      cur_p.append(s)
    if cur_p:
      pre_paras.append(" ".join(cur_p))

    # Split speaker/v1 avatārikā (last short line/para ending in சொன்னதாவது/சொன்னார்/கேட்பதாவது) from chapter intro
    v1_av = ""
    if pre_paras:
      last_p = pre_paras[-1]
      # Check if last_p is a short speaker label (< 65 chars)
      if len(last_p) < 70 and _is_avatarika_line(last_p):
        v1_av = pre_paras.pop()
    if ch == 13:
      # Include L15106 (3rd shatka intro) right above L15108
      shatka3 = _clean_noise_line(raw_lines[15105])
      if shatka3 and shatka3 not in " ".join(pre_paras):
        pre_paras.insert(0, shatka3)
    if ch != 1 and pre_paras:
      ch_intro_txt = "\n\n".join(pre_paras)
      if len(re.findall(r"[\u0b80-\u0bff]", ch_intro_txt)) >= 20:
        ch_intros[ch] = _clean_and_transliterate_chunk(ch_intro_txt)

    # Extract inter-verse regions: R[gi] between groups[gi]["sh_end"] and groups[gi+1]["start_idx"]
    cur_avat = v1_av
    for gi, g in enumerate(groups):
      nxt_start = groups[gi + 1]["start_idx"] if gi + 1 < len(groups) else len(exp_lines)
      post_slice = exp_lines[g["sh_end"] + 1 : nxt_start]

      # State-machine filter over post_slice:
      # Handles single-block padavurai->poḻippurai AND half-verse splits (śloka1 -> pad1 -> poḻ1 -> śloka2 -> pad2 -> poḻ2)
      prose_slice: List[str] = []
      state = "IN_PAD"
      for idx, s in enumerate(post_slice):
        if not s:
          if state == "IN_PROSE":
            prose_slice.append("")
          continue
        # Detect half-verse 2 śloka lines inside post_slice (e.g. 6.44, 15.4, 18.5)
        sk = _kgrams(_cons_skel(s), 4)
        is_prose_guard = bool(re.search(r"[.?!](?:\s*\d{1,2})?$|ஆவது|என்ற|படும்|ஆகும்|கூறிய|எனில்|அப்படியே|ஆகின்றனரே", s))
        is_half_shloka = (
          (len(sk & g["fkg"]) >= 4 and not is_prose_guard and not _is_avatarika_line(s) and len(s) < 160)
          or bool(re.search(r"(?:\|\||॥)\s*(?:[०-९\d]+)\s*(?:\|\||॥|\])", s))
        )
        if is_half_shloka:
          state = "IN_PAD"
          continue
        if _has_padavurai_marker(s):
          state = "IN_PAD"
          continue
        if state == "IN_PAD":
          if _is_wide_prose_line(s):
            state = "IN_PROSE"
            prose_slice.append(s)
          else:
            # Check if remaining non-empty lines form a trailing multi-line avatārikā (no padavurai markers ahead)
            rem = [x for x in post_slice[idx:] if x]
            if len(rem) <= 4 and _is_avatarika_line(" ".join(rem)) and not any(_has_padavurai_marker(x) for x in rem):
              state = "IN_PROSE"
              prose_slice.append(s)
        else:
          prose_slice.append(s)

      tail_avat = ""
      pozh_paras_raw: List[str] = []

      # Group prose_slice into paragraphs (splitting on blank lines and (N) / (N-M) / .N boundaries)
      _END_NUM_RE = re.compile(r"(?:\(\s*\d{1,2}(?:\s*[-–,]\s*\d{1,2})*\s*\)|(?<=[.\u0b80-\u0bff])\.\s*\d{1,2})\s*$")
      paras: List[str] = []
      buf: List[str] = []
      for idx_p, s in enumerate(prose_slice):
        if not s:
          # Peek next non-empty line: never join across blank line if next line opens an avatārikā
          nxt_s = next((x for x in prose_slice[idx_p + 1 :] if x), "")
          if (
            buf
            and not re.search(r"(?:[.?!)।॥\-:]|\(\s*\d{1,2}(?:\s*[-–,]\s*\d{1,2})*\s*\))\s*$", buf[-1])
            and not re.match(r"^(?:இனி|இவ்வாறு|அதற்கு|ஆகில்|இப்படி)(?=[\s,.\-:]|$)", nxt_s)
          ):
            continue
          if buf:
            paras.append(" ".join(buf))
            buf = []
          continue
        if re.match(r"^\(\s*\d{1,2}(?:\s*[-–,]\s*\d{1,2})*\s*\)$", s):
          if buf:
            paras.append(" ".join(buf) + f" {s}")
            buf = []
          continue
        buf.append(s)
        if _END_NUM_RE.search(s):
          paras.append(" ".join(buf))
          buf = []
      if buf:
        paras.append(" ".join(buf))

      # Filter out stray padavurai-looking short fragments that slipped in
      paras = [
        p for p in paras
        if not (len(p) < 40 and len(re.findall(r"(?:^|\s)[^\s\-]{1,10}\s*[:;]*-\s", p)) >= 1 and not _is_avatarika_line(p))
      ]

      # Separate trailing avatārikā for next verse (ONLY when gi + 1 < len(groups))
      if gi + 1 < len(groups) and paras:
        n_marker_idx = None
        for pi, p in enumerate(paras):
          if _END_NUM_RE.search(p):
            n_marker_idx = pi
        if n_marker_idx is not None:
          # Keep up to n_marker_idx + any immediately following pure-Devanagari note para
          keep_end = n_marker_idx + 1
          while keep_end < len(paras) and len(re.findall(r"[\u0905-\u0963]", paras[keep_end])) >= 30 and len(re.findall(r"[\u0b85-\u0bb9]", paras[keep_end])) < 10:
            keep_end += 1
          pozh_paras_raw = paras[:keep_end]
          if keep_end < len(paras):
            tail_avat = "\n\n".join(paras[keep_end:])
        else:
          # No explicit (N): if last paragraph is an avatārikā introducing next verse, split it off!
          last_p = paras[-1]
          if _is_avatarika_line(last_p) and len(last_p) < 350:
            pozh_paras_raw = paras[:-1]
            tail_avat = last_p
          else:
            pozh_paras_raw = paras
      else:
        # Last verse of chapter (e.g. 18.78): keep all paras (including colophon), drop nothing
        pozh_paras_raw = paras

      # Strip "(N)" / "(N-M)" / trailing ".N" verse number markers at the very end of poḻippurai paragraphs
      cleaned_pozh: List[str] = []
      for p in pozh_paras_raw:
        p2 = re.sub(r"\s*\(\s*\d{1,2}(?:\s*[-–,]\s*\d{1,2})*\s*\)\s*$", "", p).strip()
        p2 = re.sub(r"(?<=\.)\s*\d{1,2}\s*$", "", p2).strip()
        if p2:
          p_dev = _clean_and_transliterate_chunk(p2)
          if p_dev:
            cleaned_pozh.append(p_dev)

      av_dev = _clean_and_transliterate_chunk(cur_avat) if cur_avat.strip() else ""
      cur_avat = tail_avat

      # Determine canonical verse for this group (prefer verse that has non-redirect रामानुजः if unique)
      vns = g["vns"]
      canon_vn = vns[0]
      if len(vns) > 1:
        ch_sdir = sorted(STATIC_ROOT.glob(f"{ch:02d}_*"))[0]
        non_redir = []
        for v_cand in vns:
          vf_hits = sorted(ch_sdir.glob(f"{v_cand:02d}_*.md"))
          if vf_hits:
            b_txt = vf_hits[0].read_text(encoding="utf-8").split("+++", 2)[2]
            r_blks = [b for b in details_common.parse_details(b_txt) if b.title == "रामानुजः"]
            if r_blks and not ("दृश्या।]]" in r_blks[0].body and len(r_blks[0].body.strip()) < 100):
              non_redir.append(v_cand)
        if len(non_redir) == 1:
          canon_vn = non_redir[0]

      if av_dev or cleaned_pozh:
        verse_map[(ch, canon_vn)] = VerseContent(
          chapter=ch,
          verse=canon_vn,
          avatarika=av_dev,
          pozh_paras=cleaned_pozh,
          redirect_to=None,
        )
        for v_sib in vns:
          if v_sib != canon_vn:
            verse_map[(ch, v_sib)] = VerseContent(
              chapter=ch,
              verse=v_sib,
              avatarika="",
              pozh_paras=[],
              redirect_to=canon_vn,
            )

  # Insert 2.30 erratum avatārikā
  if err_2_30:
    verse_map[(2, 30)] = VerseContent(
      chapter=2,
      verse=30,
      avatarika=_clean_and_transliterate_chunk(err_2_30),
      pozh_paras=[],
      redirect_to=None,
    )

  return root_deva, ch_intros, verse_map


# --- Safe block insertion helpers (0-byte mutation of existing blocks) ---

def _remove_existing_gitartham_blocks(container_raw: str) -> str:
  blocks = details_common.parse_details(container_raw)
  to_remove = [b for b in blocks if b.title.startswith(TITLE_BASE)]
  if not to_remove:
    return container_raw
  out = container_raw
  for b in reversed(to_remove):
    # Trim surrounding excess blank lines cleanly
    left = out[: b.start].rstrip("\n")
    right = out[b.end :].lstrip("\n")
    if left and right:
      out = left + "\n\n" + right
    else:
      out = left + right
  return out


def _insert_block_in_container(container_raw: str, title: str, body_md: str) -> str:
  cleaned = _remove_existing_gitartham_blocks(container_raw)
  blocks = details_common.parse_details(cleaned)

  # Find insertion position: after रसास्वादः / वेङ्कटनाथः / आदिदेवानन्दः and strictly BEFORE विश्वास-टिप्पनी
  tippani_idx = next((i for i, b in enumerate(blocks) if b.title.startswith("विश्वास-टिप्पनी")), len(blocks))
  search_slice = blocks[:tippani_idx]

  ins_after_idx: Optional[int] = None
  for pat in (r"उत्तमूरु-वीरराघवः - रसास्वादः", r"^वेङ्कटनाथः", r"^आदिदेवानन्दः"):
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
  """Insert inside a ``<details><summary>सर्वाष् टीकाः</summary>...</details>`` raw block."""
  blocks = details_common.parse_details(st_raw)
  assert len(blocks) == 1 and blocks[0].title == "सर्वाष् टीकाः"
  st = blocks[0]
  new_inner = _insert_block_in_container(st.body_raw, title, body_md)
  # Preserve opening/closing tags verbatim
  return st_raw[: st.body_start] + "\n\n" + new_inner.strip("\n") + "\n" + st_raw[st.close_start :]


def _split_sentences_for_units(paras: List[str]) -> List[Tuple[int, str]]:
  """Return ``[(para_idx, sentence)]`` preserving paragraph grouping."""
  out: List[Tuple[int, str]] = []
  for pi, p in enumerate(paras):
    sents = [s.strip() for s in re.split(r"(?<=[।?!])\s+", p) if s.strip()]
    if not sents:
      sents = [p.strip()]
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


def apply_to_file_content(
  orig_txt: str,
  vc: VerseContent,
) -> str:
  m_fm = re.match(r"\A(\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$))", orig_txt, flags=re.S)
  fm = m_fm.group(1) if m_fm else ""
  body = orig_txt[len(fm) :]

  if vc.redirect_to is not None:
    v_deva = sanscript.transliterate(str(vc.redirect_to), sanscript.IAST, sanscript.DEVANAGARI)
    redir_body = f"[[{v_deva}-तमस्य व्याख्या दृश्या।]]"
    # Check if रामानुजः is present and non-redirect
    top_blocks = details_common.parse_details(body)
    ram_blks = [b for b in top_blocks if b.title == "रामानुजः"]
    if ram_blks and not ("दृश्या।]]" in ram_blks[0].body and len(ram_blks[0].body.strip()) < 100):
      ram = ram_blks[0]
      segs = details_common.split_details_and_gaps(ram.body_raw)
      first_st_done = False
      new_ram_parts: List[str] = []
      for blk, raw in segs:
        if blk is not None and blk.title == "सर्वाष् टीकाः" and not first_st_done:
          new_ram_parts.append(_insert_into_sarvash_tikah_unit(raw, TITLE_BASE, redir_body))
          first_st_done = True
        elif blk is not None and blk.title == "सर्वाष् टीकाः":
          # Ensure idempotent removal in other units
          b0 = details_common.parse_details(raw)[0]
          cleaned_in = _remove_existing_gitartham_blocks(b0.body_raw)
          new_ram_parts.append(raw[: b0.body_start] + "\n\n" + cleaned_in.strip("\n") + "\n" + raw[b0.close_start :] if cleaned_in != b0.body_raw else raw)
        else:
          new_ram_parts.append(raw)
      new_ram_body = "".join(new_ram_parts)
      new_body = body[: ram.body_start] + new_ram_body + body[ram.close_start :]
      # Also ensure no stale top-level block
      new_body = _remove_existing_gitartham_blocks(new_body)
      return fm + new_body
    else:
      new_body = _insert_block_in_container(body, TITLE_BASE, redir_body)
      return fm + new_body

  # Full content (avatarika + pozh_paras)
  full_md_parts: List[str] = []
  if vc.avatarika:
    full_md_parts.append(vc.avatarika)
  full_md_parts.extend(vc.pozh_paras)
  full_md = "\n\n".join(p for p in full_md_parts if p.strip())

  top_blocks = details_common.parse_details(body)
  ram_blks = [b for b in top_blocks if b.title == "रामानुजः"]
  if not ram_blks or ("दृश्या।]]" in ram_blks[0].body and len(ram_blks[0].body.strip()) < 100):
    # Top-level insertion (when रामानुजः is absent or a redirect)
    new_body = _insert_block_in_container(body, TITLE_BASE, full_md)
    return fm + new_body

  # Inside रामानुजः -> सर्वाष् टीकाः units
  ram = ram_blks[0]
  segs = details_common.split_details_and_gaps(ram.body_raw)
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
    # Fallback top level
    new_body = _insert_block_in_container(body, TITLE_BASE, full_md)
    return fm + new_body

  # Distribute fragments across st_indices
  per_unit_items: Dict[int, List[Tuple[int, str]]] = {u: [] for u in range(len(st_indices))}
  if len(st_indices) == 1:
    per_unit_items[0] = [(i, p) for i, p in enumerate(full_md_parts)]
  else:
    # Check if Unit 0 is pre-bhāṣya (only ॥CH.V॥ or speaker label, no prose)
    u0_clean = re.sub(r"॥[\d.]+॥", "", unit_texts[0]).strip()
    u0_is_pre = len(re.findall(r"[\u0905-\u0963]", u0_clean)) < 12

    next_p_idx = 0
    if vc.avatarika:
      per_unit_items[0].append((0, vc.avatarika))
      next_p_idx = 1

    if vc.pozh_paras:
      target_units = unit_texts[1:] if (u0_is_pre and len(unit_texts) > 1) else unit_texts
      unit_offset = 1 if (u0_is_pre and len(unit_texts) > 1) else 0
      sent_items = _split_sentences_for_units(vc.pozh_paras)
      # Offset paragraph indices past avatarika
      sent_items = [(pi + next_p_idx, s) for pi, s in sent_items]
      frags = [s for _, s in sent_items]
      aligned = ba.align_fragments_to_units(
        frags, target_units, kind="sa", w_lin=1.0, w_quad=10.0
      )
      for item, u in zip(sent_items, aligned):
        per_unit_items[u + unit_offset].append(item)

  new_ram_parts = []
  st_pos = 0
  for si, (blk, raw) in enumerate(segs):
    if blk is not None and blk.title == "सर्वाष् टीकाः":
      items = per_unit_items.get(st_pos, [])
      if items:
        chunk_md = _join_aligned_frags(items)
        new_ram_parts.append(_insert_into_sarvash_tikah_unit(raw, TITLE_BASE, chunk_md))
      else:
        b0 = details_common.parse_details(raw)[0]
        cleaned_in = _remove_existing_gitartham_blocks(b0.body_raw)
        if cleaned_in != b0.body_raw:
          new_ram_parts.append(raw[: b0.body_start] + "\n\n" + cleaned_in.strip("\n") + "\n" + raw[b0.close_start :])
        else:
          new_ram_parts.append(raw)
      st_pos += 1
    else:
      new_ram_parts.append(raw)

  new_ram_body = "".join(new_ram_parts)
  new_body = body[: ram.body_start] + new_ram_body + body[ram.close_start :]
  new_body = _remove_existing_gitartham_blocks(new_body)
  return fm + new_body


def apply_to_index_content(orig_txt: str, title: str, content_md: str, *, allow_inside_ram: bool) -> str:
  m_fm = re.match(r"\A(\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$))", orig_txt, flags=re.S)
  fm = m_fm.group(1) if m_fm else ""
  body = orig_txt[len(fm) :]
  if allow_inside_ram:
    top_blocks = details_common.parse_details(body)
    ram_blks = [b for b in top_blocks if b.title == "रामानुजः"]
    if ram_blks:
      ram = ram_blks[0]
      segs = details_common.split_details_and_gaps(ram.body_raw)
      done = False
      new_parts = []
      for blk, raw in segs:
        if blk is not None and blk.title == "सर्वाष् टीकाः" and not done:
          new_parts.append(_insert_into_sarvash_tikah_unit(raw, title, content_md))
          done = True
        else:
          new_parts.append(raw)
      if done:
        new_body = body[: ram.body_start] + "".join(new_parts) + body[ram.close_start :]
        new_body = _remove_existing_gitartham_blocks(new_body)
        return fm + new_body
  new_body = _insert_block_in_container(body, title, content_md)
  return fm + new_body


def run_interleave(*, dry_run: bool = True, refresh_prefills: bool = True) -> Dict[str, int]:
  root_deva, ch_intros, verse_map = parse_gitartham_source()
  changed_paths: List[str] = []

  # 1. Root _index.md
  root_idx = STATIC_ROOT / "_index.md"
  orig_root = root_idx.read_text(encoding="utf-8")
  new_root = apply_to_index_content(orig_root, TITLE_UPODGHATA, root_deva, allow_inside_ram=False)
  assert details_common.has_balanced_details(new_root), f"Unbalanced details in {root_idx}"
  if new_root != orig_root:
    changed_paths.append(str(root_idx))
    if not dry_run:
      root_idx.write_text(new_root, encoding="utf-8")

  # 2. Chapter _index.md files
  ch_dirs = {
    int(d.name[:2]): d
    for d in sorted(STATIC_ROOT.iterdir())
    if d.is_dir() and re.match(r"^\d{2}_", d.name)
  }
  ch_intro_written = 0
  for ch, intro_md in sorted(ch_intros.items()):
    idx_p = ch_dirs[ch] / "_index.md"
    orig = idx_p.read_text(encoding="utf-8")
    has_ram = any(b.title == "रामानुजः" for b in details_common.parse_details(orig.split("+++", 2)[2]))
    t_idx = TITLE_BASE if has_ram else TITLE_AVATARIKA
    new_txt = apply_to_index_content(orig, t_idx, intro_md, allow_inside_ram=has_ram)
    assert details_common.has_balanced_details(new_txt), f"Unbalanced details in {idx_p}"
    if new_txt != orig:
      ch_intro_written += 1
      changed_paths.append(str(idx_p))
      if not dry_run:
        idx_p.write_text(new_txt, encoding="utf-8")

  # 3. Verse files
  direct_cnt = 0
  redir_cnt = 0
  verse_updated = 0
  for (ch, vn), vc in sorted(verse_map.items()):
    cdir = ch_dirs[ch]
    hits = sorted(cdir.glob(f"{vn:02d}_*.md"))
    assert hits, f"Missing target file for {ch:02d}.{vn:02d}"
    fp = hits[0]
    orig = fp.read_text(encoding="utf-8")
    new_txt = apply_to_file_content(orig, vc)
    assert details_common.has_balanced_details(new_txt), f"Unbalanced details in {fp}"
    if vc.redirect_to is not None:
      redir_cnt += 1
    else:
      direct_cnt += 1
    if new_txt != orig:
      verse_updated += 1
      changed_paths.append(str(fp))
      if not dry_run:
        fp.write_text(new_txt, encoding="utf-8")

  if not dry_run and refresh_prefills and changed_paths:
    from doc_curation.md.content_processor import include

    include.surgical_prefill_transitive(
      [str(STATIC_ROOT), str(HOST_DIR)],
      changed_paths,
      hugo_base_dir=HUGO_BASE_DIR,
    )

  stats = {
    "ch_intros": ch_intro_written,
    "direct_verses": direct_cnt,
    "redirect_verses": redir_cnt,
    "total_verses": direct_cnt + redir_cnt,
    "files_changed": len(changed_paths),
  }
  print(f"Gitartham interleave (dry_run={dry_run}): {stats}")
  return stats


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--apply", action="store_true", help="Write changes (default dry-run)")
  ap.add_argument("--no-prefill", action="store_true", help="Skip surgical_prefill_transitive")
  args = ap.parse_args()
  run_interleave(dry_run=not args.apply, refresh_prefills=not args.no_prefill)


if __name__ == "__main__":
  main()
