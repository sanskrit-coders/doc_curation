#!/usr/bin/env python3
"""Idempotent extractor, cleaner, Kannada->Devanāgarī transliterator, and interleaver
for Hosakere Cidambarayya's Kannada *Gītārthacandrike* (Adhyātma Prakāśa Kāryālaya,
Holenarasipur, 2008; ``gItArtha-chandrike.pdf.txt``) into
``mahAbhAratam/static/.../shankaraH/sarvASh_TIkAH/``, followed by surgical
``js_include`` prefill refresh in ``sarva-prastutiH/``.

CRITICAL: Only writes inside ``shankaraH/sarvASh_TIkAH/`` (and optionally refreshes
``/shankaraH/`` prefills inside ``sarva-prastutiH/``). Never modifies any
pre-existing commentary block, ``rAmAnujaH/``, ``meta/``, or git state.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
from pathlib import Path
import re
import sys
from typing import Dict, List, Optional, Sequence, Set, Tuple

import regex

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.sanskrit import fixer
from indic_transliteration import sanscript
from md_curation.content_processor import space_helper
from md_curation.content_processor.commentary import book_segmenter as bs
from md_curation.content_processor.details import common as details_common

SRC_TXT = Path(
  "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/brAhmaH/sachchidAnandendraH/kn/gItArtha-chandrike.pdf.txt"
)
BASE_DIR = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam"
)
STATIC_ROOT = BASE_DIR / "shankaraH" / "sarvASh_TIkAH"
MULA_ROOT = BASE_DIR / "mUlam"
HOST_DIR = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH"
)
HUGO_BASE_DIR = "/home/vvasuki/gitland/vishvAsa"

TITLE_BASE = "होसकॆरॆ चिदम्बरय्यः - गीतार्थचन्द्रिका (क) (यान्त्रिक-पाठः)"
TITLE_UPODGHATA = f"{TITLE_BASE} - उपोद्घातः"
TITLE_AVATARIKA = f"{TITLE_BASE} - अवतारिका"
SOURCE_NOTE = (
  "Source: Hosakere Cidambarayya, Gītārthacandrike (Kannada), "
  "Adhyātma Prakāśa Kāryālaya, 2008, Google Drive OCR"
)

# Verified 1-based inclusive line bounds in gItArtha-chandrike.pdf.txt
CH_BOUNDS: List[Tuple[int, int, int]] = [
  (1, 216, 462),
  (2, 464, 1025),
  (3, 1027, 1300),
  (4, 1302, 1563),
  (5, 1565, 1739),
  (6, 1740, 2012),
  (7, 2014, 2177),
  (8, 2178, 2360),
  (9, 2360, 2563),
  (10, 2564, 2756),
  (11, 2757, 3124),
  (12, 3124, 3227),
  (13, 3229, 3465),
  (14, 3466, 3610),
  (15, 3612, 3755),
  (16, 3756, 3875),
  (17, 3876, 4011),
  (18, 4012, 4449),
]

_ORD_HDR_PATTERN = (
  r"(?:ಮೊದಲನೆ|ಎರಡನೆ|ಮೂರನೆ|ನಾಲ್ಕನೆ|ಐದನೆ|ಆರನೆ|ಏಳನೆ|ಎಂಟನೆ|ಒಂಬತ್ತನೆ|ಹತ್ತನೆ|"
  r"ಹನ್ನೊಂದನೆ|ಹನ್ನೆರಡನೆ|ಹದಿಮೂರನೆ|ಹದಿನಾಲ್ಕನೆ|ಹದಿನೈದನೆ|ಹದಿನಾರನೆ|ಹದಿನೇಳನೆ|ಹದಿನೆಂಟನೆ)\s+ಅಧ್ಯಾಯ"
)
_ORD_HDR_RE = re.compile(_ORD_HDR_PATTERN)

_STRAY_ORNAMENT_RE = regex.compile(
  r"[\u0a80-\u0aff\u0b00-\u0b7f\u0c00-\u0c7f\u1000-\u109f\u0905-\u0939"
  r"\u0f00-\u0fff\u1780-\u17ff\u3040-\u309f\u200c\u200d€¿∞•·❤☎→]"
)

_KN_PROSE_RE = re.compile(
  r"\([\u0c80-\u0cff]{2,}|"
  r"(?:ತ್ತದೆ|ತ್ತಾರೆ|ತ್ತೇವೆ|ತ್ತೇನೆ|ತ್ತೀಯ|ತ್ತಾನೆ|ವದು|ವುದು|ವನು|ವರು|ದನು|ದರು|ದವು|"
  r"ಯಿತು|ರುವದು|ರುವರು|ಗುವದು|ಬೇಕು|ಬಾರದು|ಇಲ್ಲ|ಎಂದರೆ|ಎಂದು|ಎಂಬ|ಹೇಳಿದ್ದು|ಕೇಳಿದ್ದು|"
  r"ಆದ್ದರಿಂದ|ಏಕೆಂದರೆ|ಮತ್ತೇನೆಂದರೆ|ಕೇಳು)(?=\s|$|[.,!?;:\-])|"
  r"(?:^|\s)(?:ಪಾಠಾಂತರ|ಶ್ರು\.|ಅರ್ಥ\b)"
)

_SPEAKER_GLOSS_RE = re.compile(r"(?:ಹೇಳಿದ್ದು|ಕೇಳಿದ್ದು)\s*[:-]*\s*$")
_SPEAKER_ONLY_RE = re.compile(
  r"^[“\"]?(?:ಧೃತರಾಷ್ಟ್ರ|ಸಂಜಯ|ಅರ್ಜುನ|ಶ್ರೀ\s*ಭಗವಾನ್)\s*ಉವಾಚ\s*[:-]*$"
)
_VERSE_END_ONLY_RE = re.compile(
  r"^(?:\|\||॥|11|II|\|)\s*(?:\d{1,2}|S)\s*(?:\|\||॥|11|II|IF|\|)?$"
)
_FN_START_RE = re.compile(
  r"^(?:([1-9])[.,]\s*(.+)|([1-4])\s+([‘'\"“(\u0c85-\u0cb9].{8,}))$"
)


def _strip_ocr_jitter(raw: str) -> str:
  s = raw.strip()
  for a, b in (
    (r"\-", "-"), (r"\.", "."), (r"\!", "!"), (r"\[", "["),
    (r"\]", "]"), (r"\,", ","), (r"\?", "?"), (r"\:", ":"),
  ):
    s = s.replace(a, b)
  s = s.replace("**", "").replace("*", "")
  s = _STRAY_ORNAMENT_RE.sub("", s)
  s = re.sub(r"^#{1,6}\s+", "", s).strip()
  return s


def clean_and_transliterate_kannada(text: str) -> str:
  """Clean OCR artifacts and transliterate Kannada -> Devanāgarī cleanly.

  Never hyphenates Kannada prose. Restores ``s``/``S``/``z`` avagrahas, then applies
  ``fix_misused_devanagari_symbols``, ``fix_kannada_ocr_devanagari``,
  ``fix_lazy_anusvaara``, and ``remove_fake_newlines_safe``.
  """
  if not text or not text.strip():
    return ""
  s = _STRAY_ORNAMENT_RE.sub("", text)
  s = s.replace("||", "॥").replace("|", "।")
  # Restore OCR'd Kannada avagraha 'z' or 'S' between/adjacent to Kannada letters
  s = regex.sub(r"(?<=[\u0c80-\u0cff])[sSz](?=[\u0c80-\u0cff\s])", "ಽ", s)
  # Transliterate Kannada runs -> Devanāgarī
  s = regex.sub(
    r"[\u0c80-\u0cff]+(?:\s+[\u0c80-\u0cff]+)*",
    lambda m: sanscript.transliterate(m.group(0), sanscript.KANNADA, sanscript.DEVANAGARI),
    s,
  )
  # Restore any remaining OCR'd s/S/z avagraha adjacent to Devanāgarī
  s = regex.sub(r"(?<=[\u0900-\u097f])[sSz](?=[\u0900-\u097f])", "ऽ", s)
  s = regex.sub(r"(?<=[\u094b\u0947\u094a\u0946])\s*[sSz](?=\s*[\u0900-\u097f])", "ऽ", s)

  s = fixer.fix_misused_devanagari_symbols(s, fix_ocr=True)
  s = fixer.fix_kannada_ocr_devanagari(s, rejoin_linewrap_hyphens=True)
  s = fixer.fix_lazy_anusvaara(s, preserve_brackets=True)
  s = space_helper.remove_fake_newlines_safe(s)
  # Strip any intra-detail markdown headings and stray leading quote before speaker label
  s = re.sub(r"(?m)^#{1,6}\s+", "", s)
  s = re.sub(r"^[“\"'](?=(?:श्री\s*भगवानुवाच|अर्जुन\s*उवाच|सञ्जय\s*उवाच|धृतराष्ट्र\s*उवाच))", "", s)
  # Normalize stray multiple spaces
  s = re.sub(r"[ \t]{2,}", " ", s)
  s = re.sub(r"\n{3,}", "\n\n", s).strip()
  return s


def _join_raw_paragraphs(lines: Sequence[str]) -> List[str]:
  """Group blank-line-separated chunks, transliterate, and rejoin mid-sentence wraps."""
  chunks: List[str] = []
  cur: List[str] = []
  for ln in lines:
    s = ln.strip()
    if not s:
      if cur:
        chunks.append("\n".join(cur))
        cur = []
    else:
      cur.append(s)
  if cur:
    chunks.append("\n".join(cur))
  if not chunks:
    return []
  deva_chunks = [clean_and_transliterate_kannada(c) for c in chunks]
  deva_chunks = [c for c in deva_chunks if c]
  rejoined, _ = bs.rejoin_mid_sentence_paragraphs(deva_chunks)
  return rejoined


def _load_chapter_mulas(ch: int) -> Dict[int, str]:
  """Load canonical Devanāgarī Mūla ślokas for chapter ``ch`` (skipping 13.01)."""
  mula_dir = sorted(MULA_ROOT.glob(f"{ch:02d}_*"))[0]
  vfiles = sorted(f for f in mula_dir.iterdir() if f.is_file() and f.name != "_index.md")
  if ch == 13:
    vfiles = [f for f in vfiles if not f.name.startswith("01_")]
  verse_mulas: Dict[int, str] = {}
  for vf in vfiles:
    vn = int(vf.name[:2])
    body = vf.read_text(encoding="utf-8").split("+++", 2)[2]
    blks = details_common.parse_details(body)
    mula_raw = blks[0].body if blks else body
    mula_clean = re.sub(
      r"^(?:अर्जुन\s*उवाच|श्री\s*भगवानुवाच|सञ्जय\s*उवाच|संजय\s*उवाच|धृतराष्ट्र\s*उवाच)\s*",
      "",
      mula_raw.strip(),
    )
    verse_mulas[vn] = mula_clean
  return verse_mulas


def _expand_chapter_lines(
  raw_slice: Sequence[str],
  ch: int,
  v_kgs: Dict[int, Set[str]],
) -> List[str]:
  """Clean Drive OCR jitter/headers/page numbers and split glued shloka/prose lines."""
  out: List[str] = []

  def _looks_like_shloka_fragment(txt: str) -> bool:
    if not txt or "(" in txt or _KN_PROSE_RE.search(txt) or _SPEAKER_GLOSS_RE.search(txt):
      return False
    norm = bs.normalize_devanagari(txt, source_script="kannada")
    if len(norm) < 8:
      return False
    lkg = bs.char_kgrams(norm, 4)
    best = max((len(lkg & mkg) / max(1, min(len(lkg), len(mkg))) for mkg in v_kgs.values()), default=0.0)
    return best >= 0.25 or ("|" in txt and best >= 0.16)

  for raw in raw_slice:
    s = _strip_ocr_jitter(raw)
    if not s:
      out.append("")
      continue

    # Handle Ch 8/9 and Ch 11/12 boundary line where end + next chapter header were glued
    if "ಮುಗಿಯಿತು" in s:
      if ch == 9 and "ಒಂಬತ್ತನೆ ಅಧ್ಯಾಯ" in s:
        s = s.split("ಒಂಬತ್ತನೆ ಅಧ್ಯಾಯ", 1)[1].strip()
      elif ch == 12 and "ಹನ್ನೆರಡನೆ ಅಧ್ಯಾಯ" in s:
        s = s.split("ಹನ್ನೆರಡನೆ ಅಧ್ಯಾಯ", 1)[1].strip()
      elif ch == 8 and "ಒಂಬತ್ತನೆ ಅಧ್ಯಾಯ" in s:
        s = s.split("ಒಂಬತ್ತನೆ ಅಧ್ಯಾಯ", 1)[0].strip()
      elif ch == 11 and "ಹನ್ನೆರಡನೆ ಅಧ್ಯಾಯ" in s:
        s = s.split("ಹನ್ನೆರಡನೆ ಅಧ್ಯಾಯ", 1)[0].strip()

    # Strip glued trailing running chapter header (e.g. "ಹೊಂದುವದು.ಮೊದಲನೆ ಅಧ್ಯಾಯ", "|| 4 ||ಏಳನೆ ಅಧ್ಯಾಯ")
    s = re.sub(r"(?:\s*|(?<=[\u0c80-\u0cff.!|]))" + _ORD_HDR_PATTERN + r"\s*$", "", s).strip()
    # Strip stray leading single Kannada consonant glued before running chapter header (e.g. L4157 "ವಹದಿನೆಂಟನೆ ಅಧ್ಯಾಯ")
    if re.match(r"^[\u0c85-\u0cb9]?" + _ORD_HDR_PATTERN + r"\s*$", s):
      if out and out[-1] != "":
        out.append("")
      continue
    if not s or s == "ಗೀತಾರ್ಥಚಂದ್ರಿಕೆ":
      if out and out[-1] != "":
        out.append("")
      continue

    # Drop standalone page numbers, Roman numerals, pure punctuation, stray single-syllable ornament noise
    if re.match(r"^(?:\d{1,3}\.?|[ivxlcdm]{1,5}|[-–—.|,\'\"`]+|[A-Za-z ]{1,12})$", s, re.I):
      if out and out[-1] != "":
        out.append("")
      continue
    # Drop isolated 1-4 char non-verse Kannada noise lines (ornaments OCR'd as single aksharas like ಬಿಗಿ, ಧ, ಕ, ಈ)
    if len(s) <= 4 and not _VERSE_END_ONLY_RE.match(s) and not re.search(r"[.!?:|]", s):
      if s not in ("ಮತ್ತು", "ಆದರೆ", "ಹಾಗೂ", "ಅಲ್ಲದೆ", "ತಿಳಿಯು", "ಇದೆ"):
        continue

    # Drop colophon lines & Ch 1 colophon explanatory footnote
    if (
      "ಇತಿ ಶ್ರೀಮಹಾಭಾರತೇ" in s
      or "ಪ್ರಥಮೋsಧ್ಯಾಯಃ" in s
      or "ಮೋಕ್ಷ ಸಂನ್ಯಾಸಯೋಗೋ ನಾಮ" in s
      or "ಮುಗಿಯಿತು" in s
      or re.match(r"^ಇಲ್ಲಿಗೆ\s+.+ವೆಂಬ\s*$", s)
      or re.match(r"^2\.\s*ಇಲ್ಲಿಗೆ ವ್ಯಾಸರು ರಚಿಸಿದ", s)
    ):
      continue

    # Skip stray "ಅವರಿಗೆ" OCR noise line right below Ch 18 heading (L4014) and "ಹೆಚ್ಚಿನ" (L830)
    if (ch == 18 and s == "ಅವರಿಗೆ") or (ch == 2 and s == "ಹೆಚ್ಚಿನ"):
      continue

    queue = [s]
    while queue:
      cur = queue.pop(0).strip()
      if not cur:
        continue

      # 1. Split "<prose> :- <speaker> ಉವಾಚ..." when glued on same line (e.g. 17.1 L3877)
      m_pre_sp = re.match(
        r"^(.+?[:-]{1,2})\s+((?:ಧೃತರಾಷ್ಟ್ರ|ಸಂಜಯ|ಅರ್ಜುನ|ಶ್ರೀ\s*ಭಗವಾನ್)\s*ಉವಾಚ.+)$",
        cur,
      )
      if m_pre_sp and not _SPEAKER_GLOSS_RE.search(m_pre_sp.group(1)):
        queue = [m_pre_sp.group(1).strip(), m_pre_sp.group(2).strip()] + queue
        continue

      # 1b. Split speaker label glued with shloka
      m_sp = re.match(r"^(.+?(?:ಹೇಳಿದ್ದು|ಕೇಳಿದ್ದು)\s*[:-]+)\s+(.+)$", cur)
      if m_sp and not m_sp.group(1).lstrip().startswith("("):
        head, tail = m_sp.group(1).strip(), m_sp.group(2).strip()
        if tail:
          queue = [head, tail] + queue
          continue

      # 2. Split prose ending in ":-", ":", ".", "?", ",", or "ಂದರೆ" glued with shloka on same line
      split_done = False
      for pat in (
        r"^(.+?(?:[:-]{1,2}|[.?]))\s+([\u0c85-\u0cb9`\"'“‘][^(]{15,})$",
        r"^(.+?(?:ವೆಂದರೆ|ನೆಂದರೆ|ದ್ದರೂ,))\s+([\u0c85-\u0cb9`\"'“‘][^(]{15,})$",
        r"^(.+?,\s*)\s+([\u0c85-\u0cb9][^(]{15,}(?:\||॥|\|\||11|II).*)$",
        r"^(.+?[.?!]\s+ಮತ್ತು)\s+([\u0c85-\u0cb9][^(]{15,})$",
      ):
        m_av = re.match(pat, cur)
        if m_av and not re.match(r"^\d+[.,]\s+", cur) and _looks_like_shloka_fragment(m_av.group(2).lstrip("`\"'“‘")):
          queue = [m_av.group(1).strip(), m_av.group(2).strip()] + queue
          split_done = True
          break
      if split_done:
        continue

      # 3. Split after || N || followed by commentary on same line
      m_end = re.match(
        r"^(.+?(?:\|\||॥|11|II|\|)\s*\d{1,2}\s*(?:\|\||॥|11|II|IF|\|))\s+(.+)$",
        cur,
      )
      if m_end and not re.match(r"^\d+[.,]\s+", cur):
        queue = [m_end.group(1).strip(), m_end.group(2).strip()] + queue
        continue

      # 4. Split bare "...|| (<pratīka>" (e.g. 8.12)
      m_bare = re.match(r"^([^()]+?(?:\|\||॥))\s+(\([\u0c80-\u0cff].+)$", cur)
      if m_bare and not re.match(r"^\d+[.,]\s+", cur):
        queue = [m_bare.group(1).strip(), m_bare.group(2).strip()] + queue
        continue

      # 5. Split trailing "1. <footnote>" glued onto prose if any
      out.append(cur)

  return out


@dataclass
class VerseItem:
  vns: List[int]
  avat_lines: List[str] = field(default_factory=list)
  comm_lines: List[str] = field(default_factory=list)
  fn_lines: List[str] = field(default_factory=list)


def _split_lead_in(prev_lines: List[str]) -> Tuple[List[str], List[str]]:
  """Split trailing lead-in sentence(s) introducing the next verse from ``prev_lines``."""
  if not prev_lines:
    return [], []
  # Walk backwards from end of prev_lines (ignoring trailing blanks) to find contiguous lead-in lines
  n = len(prev_lines)
  end = n
  while end > 0 and not prev_lines[end - 1].strip():
    end -= 1
  if end == 0:
    return prev_lines, []

  # A lead-in block typically:
  # - starts with speaker gloss (e.g. ಅರ್ಜುನ ಉವಾಚ ...) OR short intro ending in :- / : / , / -
  # - does NOT start with '(' pratīka
  # - is preceded by a line ending with terminal punctuation (., ?, !) or a blank line or footnote
  lead_start = end
  idx = end - 1
  while idx >= 0:
    ln = prev_lines[idx].strip()
    if not ln:
      # Stop if we already collected a lead-in ending in :- / : / , / - or speaker
      if lead_start < end:
        break
      idx -= 1
      continue
    if "(" in ln or _FN_START_RE.match(ln):
      break
    # Check if this line is part of a speaker/lead-in tail
    if _SPEAKER_GLOSS_RE.search(ln) or re.search(r"(?:[:-]{1,2}|[,\-])$", ln) or (
      lead_start < end and len(ln) < 120 and not re.search(r"[.?!]\s*$", ln)
    ):
      lead_start = idx
      idx -= 1
      # If the preceding line ends with sentence-terminal punctuation, stop here!
      if idx >= 0 and prev_lines[idx].strip() and re.search(r"[.?!]\s*$", prev_lines[idx].strip()):
        break
      continue
    # Single-line short lead-in even if ending with ? or .? No, usually ends with :- / : / , / -
    break

  if lead_start == end:
    # Check if the very last non-empty line has `<sentence>. <short lead-in> :-` on the same line
    last_ln = prev_lines[end - 1].strip()
    m_inline = re.match(r"^(.+?[.?!])\s+([^()]{5,120}(?:[:-]{1,2}|[,]))$", last_ln)
    if m_inline:
      return prev_lines[: end - 1] + [m_inline.group(1).strip()], [m_inline.group(2).strip()]
    return prev_lines, []

  return prev_lines[:lead_start], prev_lines[lead_start:end]


def _format_footnotes_kn(fn_lines: List[str]) -> str:
  """Group wrapped footnote lines and format cleanly as ``**टिप्पनी:** ...``."""
  if not fn_lines:
    return ""
  grouped: List[str] = []
  for ln in fn_lines:
    s = ln.strip()
    if not s:
      continue
    m = _FN_START_RE.match(s)
    if m:
      num = m.group(1) or m.group(3)
      body = (m.group(2) or m.group(4)).strip()
      grouped.append(f"{num}. {body}")
    elif grouped:
      grouped[-1] += " " + s
    else:
      grouped.append(s)
  deva_fns: List[str] = []
  for g in grouped:
    d = clean_and_transliterate_kannada(g)
    if d:
      deva_fns.append(d)
  if not deva_fns:
    return ""
  return "**टिप्पनी:** " + " ".join(deva_fns)


def parse_chapter(
  ch: int,
  raw_lines: Sequence[str],
  *,
  ch1_extra_intro: Sequence[str] = (),
) -> Tuple[str, Dict[int, str], Dict[int, int]]:
  """Parse chapter ``ch`` into ``(ch_intro_md, by_vn_md, redirects)``."""
  _, s_ln, e_ln = CH_BOUNDS[ch - 1]
  ch_slice = list(ch1_extra_intro) + list(raw_lines[s_ln - 1 : e_ln])
  verse_mulas = _load_chapter_mulas(ch)
  v_kgs = {
    vn: bs.char_kgrams(bs.normalize_devanagari(m), 4)
    for vn, m in verse_mulas.items()
  }

  lines = _expand_chapter_lines(ch_slice, ch, v_kgs)

  # Tag each line: "SH" (shloka), "FN" (footnote), or "PR" (prose/lead-in)
  tags: List[str] = ["PR"] * len(lines)
  in_fn = False
  for idx, s in enumerate(lines):
    if not s:
      in_fn = False
      continue
    if _FN_START_RE.match(s):
      tags[idx] = "FN"
      in_fn = not bool(re.search(r"(?:ಶ್ರು\.|ಅರ್ಥ\.|ವ್ಯತ್ಯಾಸವಿಲ್ಲ\.|ಎಂದಿದೆ\.)\s*$", s))
      continue

    # Check if SH
    is_sh_cand = False
    if "(" not in s and not _KN_PROSE_RE.search(s) and not _SPEAKER_GLOSS_RE.search(s):
      if _VERSE_END_ONLY_RE.match(s) or _SPEAKER_ONLY_RE.match(s):
        is_sh_cand = True
      else:
        norm = bs.normalize_devanagari(s, source_script="kannada")
        if len(norm) >= 4:
          lkg = bs.char_kgrams(norm, 4)
          best_ov = max(
            (len(lkg & mkg) / max(1, min(len(lkg), len(mkg))) for mkg in v_kgs.values()),
            default=0.0,
          )
          if best_ov >= 0.28 or (("|" in s or "||" in s) and best_ov >= 0.14):
            is_sh_cand = True
    if is_sh_cand:
      tags[idx] = "SH"
      in_fn = False
      continue

    if in_fn:
      # Continuation of footnote if it looks like a short wrapped fragment or translation of śruti quote
      if "(" not in s and not _SPEAKER_GLOSS_RE.search(s) and len(s) < 95:
        tags[idx] = "FN"
        if re.search(r"[.?!”']\s*$", s):
          in_fn = False
        continue
      in_fn = False

  # Collect SH spans, merging across FN/blanks when no PR prose lies between two SH spans (e.g. 2.42-44, 15.5, 15.15)
  sh_blocks: List[Dict[str, object]] = []
  i = 0
  while i < len(lines):
    if tags[i] == "SH":
      start = i
      end = i
      sh_texts: List[str] = [lines[i]]
      trapped_fns: List[str] = []
      j = i + 1
      while j < len(lines):
        if tags[j] == "SH":
          end = j
          sh_texts.append(lines[j])
          j += 1
        elif not lines[j]:
          j += 1
        elif tags[j] == "FN":
          # Bridge across FN if another SH line follows before any PR prose line
          k = j
          cand_fns: List[str] = []
          while k < len(lines) and (tags[k] == "FN" or not lines[k]):
            if tags[k] == "FN":
              cand_fns.append(lines[k])
            k += 1
          if k < len(lines) and tags[k] == "SH":
            trapped_fns.extend(cand_fns)
            end = k
            sh_texts.append(lines[k])
            j = k + 1
            continue
          break
        else:
          break

      joined_sh = " ".join(sh_texts)
      norm_g = bs.normalize_devanagari(joined_sh, source_script="kannada")
      if len(norm_g) >= 15:
        sh_blocks.append({
          "start": start,
          "end": end,
          "sh_text": joined_sh,
          "trapped_fns": trapped_fns,
        })
      i = end + 1
    else:
      i += 1

  # Extract explicit || N || verse numbers per sh_block as hints for DP alignment
  offset = 1 if ch == 13 else 0
  valid_vs = sorted(verse_mulas.keys())
  valid_set = set(valid_vs)
  explicit_nums_per_block: List[List[int]] = []
  header_hints: List[Optional[int]] = []
  for b in sh_blocks:
    b_txt = str(b["sh_text"])
    nums: List[int] = []
    for m_n in re.finditer(r"(?:\|\||॥|11|II|\|)\s*(\d{1,2})\s*(?:\|\||॥|11|II|IF|\|)", b_txt):
      val = int(m_n.group(1))
      if (val + offset) in valid_set:
        if not nums or val >= nums[-1]:
          nums.append(val)
    explicit_nums_per_block.append(nums)
    header_hints.append(nums[0] if nums else None)

  # Align sh_blocks monotonically to verses via book_segmenter.align_segments_to_verses_dp
  seg_texts = [str(b["sh_text"]) for b in sh_blocks]
  aligned_starts = bs.align_segments_to_verses_dp(
    seg_texts,
    verse_mulas,
    header_hints=header_hints,
    verse_offset=offset,
    source_script="kannada",
  )

  # Expand grouped blocks (when sh_block[i] contains multiple verses)
  v_to_idx = {v: idx for idx, v in enumerate(valid_vs)}

  verse_items: List[VerseItem] = []
  last_allocated_pos = -1
  for bi, b in enumerate(sh_blocks):
    v_anchor = aligned_starts[bi]
    anchor_pos = v_to_idx[v_anchor]
    next_v = aligned_starts[bi + 1] if bi + 1 < len(sh_blocks) else (valid_vs[-1] + 1)
    end_pos = v_to_idx[next_v] if next_v in v_to_idx else len(valid_vs)

    b_text = str(b["sh_text"])
    exp_nums = explicit_nums_per_block[bi]
    nxt_exp = explicit_nums_per_block[bi + 1] if bi + 1 < len(sh_blocks) else []

    # When current block has explicit || N || markers consistent with anchor_pos, trust explicit range,
    # while also capturing any immediately preceding unallocated verse matched inside this block (e.g. 3.42, 10.4)
    b_kg = bs.char_kgrams(bs.normalize_devanagari(b_text, source_script="kannada"), 4)

    def _matches_in_block(cand_v: int) -> bool:
      if nxt_exp and cand_v >= (nxt_exp[0] + offset):
        return False
      ov = len(b_kg & v_kgs[cand_v]) / max(1, len(v_kgs[cand_v]))
      if ov >= 0.30:
        return True
      pdf_cand = cand_v - offset
      return bool(re.search(rf"(?:\|\||॥|11|II|\|)\s*{pdf_cand}\s*(?:\|\||॥|11|II|IF|\|)", b_text))

    if exp_nums and (exp_nums[0] + offset) == v_anchor and (not nxt_exp or (exp_nums[-1] + offset) < (nxt_exp[0] + offset)):
      start_pos = anchor_pos
      while start_pos - 1 > last_allocated_pos and _matches_in_block(valid_vs[start_pos - 1]):
        start_pos -= 1
      stop_pos = v_to_idx[exp_nums[-1] + offset] + 1
      while stop_pos < end_pos and _matches_in_block(valid_vs[stop_pos]):
        stop_pos += 1
      vns = [valid_vs[pos] for pos in range(start_pos, stop_pos)]
      last_allocated_pos = stop_pos - 1
    else:
      start_pos = anchor_pos
      while start_pos - 1 > last_allocated_pos and _matches_in_block(valid_vs[start_pos - 1]):
        start_pos -= 1

      stop_pos = anchor_pos + 1
      while stop_pos < end_pos and _matches_in_block(valid_vs[stop_pos]):
        stop_pos += 1

      vns = [valid_vs[pos] for pos in range(start_pos, stop_pos)]
      last_allocated_pos = stop_pos - 1

    # Collect post-shloka prose & footnotes between b["end"]+1 and next_block["start"]
    nxt_start = int(sh_blocks[bi + 1]["start"]) if bi + 1 < len(sh_blocks) else len(lines)
    post_prose: List[str] = []
    post_fns: List[str] = list(b["trapped_fns"])  # type: ignore[arg-type]
    for k in range(int(b["end"]) + 1, nxt_start):
      if tags[k] == "FN":
        post_fns.append(lines[k])
      elif tags[k] == "PR":
        post_prose.append(lines[k])

    verse_items.append(VerseItem(vns=vns, comm_lines=post_prose, fn_lines=post_fns))

  # Extract pre-verse-1 region (chapter intro + verse 1 speaker/lead-in)
  first_sh_start = int(sh_blocks[0]["start"]) if sh_blocks else len(lines)
  pre_lines = [lines[k] for k in range(0, first_sh_start) if tags[k] != "SH"]

  if ch in (1, 2):
    # Ch 1 & 2 have no _index.md in shankaraH/sarvASh_TIkAH/; keep opening narrative with verse 1
    ch_intro_md = ""
    if verse_items:
      verse_items[0].avat_lines = pre_lines + verse_items[0].avat_lines
  else:
    # For Ch 3..18, everything before the opening speaker label ("ಅರ್ಜುನ ಉವಾಚ..." / "ಶ್ರೀಭಗವಾನುವಾಚ...")
    # is the chapter avatārikā; the speaker label itself stays on verse 1.
    sp_idx = next(
      (idx for idx, ln in enumerate(pre_lines) if _SPEAKER_GLOSS_RE.search(ln.strip())),
      len(pre_lines),
    )
    ch_intro_lines = pre_lines[:sp_idx]
    v1_lead = pre_lines[sp_idx:]
    ch_intro_paras = _join_raw_paragraphs(ch_intro_lines)
    ch_intro_md = "\n\n".join(ch_intro_paras)
    if verse_items and v1_lead:
      verse_items[0].avat_lines = v1_lead + verse_items[0].avat_lines

  # Move trailing lead-ins from verse_items[i-1].comm_lines into verse_items[i].avat_lines
  for vi in range(1, len(verse_items)):
    comm_kept, lead_out = _split_lead_in(verse_items[vi - 1].comm_lines)
    verse_items[vi - 1].comm_lines = comm_kept
    if lead_out:
      verse_items[vi].avat_lines = lead_out + verse_items[vi].avat_lines

  # Build final Devanagari Markdown per canonical verse + redirects for grouped siblings
  by_vn_md: Dict[int, str] = {}
  redirects: Dict[int, int] = {}
  for vi in verse_items:
    canon_vn = vi.vns[0]
    parts: List[str] = []
    if vi.avat_lines:
      parts.extend(_join_raw_paragraphs(vi.avat_lines))
    if vi.comm_lines:
      parts.extend(_join_raw_paragraphs(vi.comm_lines))
    # Rejoin across avat_lines/comm_lines boundary if needed
    if parts:
      parts, _ = bs.rejoin_mid_sentence_paragraphs(parts)
    fn_md = _format_footnotes_kn(vi.fn_lines)
    if fn_md:
      parts.append(fn_md)
    md = "\n\n".join(p for p in parts if p.strip())
    if md:
      if canon_vn in by_vn_md:
        by_vn_md[canon_vn] = by_vn_md[canon_vn] + "\n\n" + md
      else:
        by_vn_md[canon_vn] = md
    for v_sib in vi.vns[1:]:
      if v_sib != canon_vn:
        redirects[v_sib] = canon_vn

  return ch_intro_md, by_vn_md, redirects


def parse_frontmatter(raw_lines: Sequence[str]) -> Tuple[str, List[str]]:
  """Return ``(root_upodghata_md, ch1_opening_narrative_kn)``.

  Keeps substantive preface (``ಮುನ್ನುಡಿ``, L42-75), author biographical sketches
  (L105-139), and the opening Maṅgala + Gītā introduction (L205-208).
  Skips cover/title/price/printings (L1-41), publisher edition prefaces (L78-104),
  and table of contents (L141-204).
  """
  def _clean_block(line_slice: Sequence[str], *, skip_line_re: Optional[re.Pattern[str]] = None) -> List[str]:
    cleaned: List[str] = []
    for raw in line_slice:
      s = _strip_ocr_jitter(raw)
      if not s:
        if cleaned and cleaned[-1] != "":
          cleaned.append("")
        continue
      if skip_line_re and skip_line_re.match(s):
        continue
      if re.match(r"^(?:\d{1,3}\.?|[-–—.]+|[A-Za-z ]{1,12})$", s):
        continue
      cleaned.append(s)
    return cleaned

  # 1. ಮುನ್ನುಡಿ (L42..75)
  munnudi_raw = _clean_block(raw_lines[41:75])
  munnudi_paras: List[str] = []
  if munnudi_raw and munnudi_raw[0] == "ಮುನ್ನುಡಿ":
    munnudi_paras.append("**मुन्नुडि**")
    munnudi_paras.extend(_join_raw_paragraphs(munnudi_raw[1:]))
  else:
    munnudi_paras.extend(_join_raw_paragraphs(munnudi_raw))

  # 2. Author bio & Saccidānandendra tribute (L105..111, L113..139)
  bio1_raw = _clean_block(raw_lines[104:111])
  bio1_paras: List[str] = []
  if bio1_raw:
    bio1_paras.append(f"**{clean_and_transliterate_kannada(bio1_raw[0])}**")
    bio1_paras.extend(_join_raw_paragraphs(bio1_raw[1:]))

  bio2_raw = _clean_block(
    raw_lines[112:139],
    skip_line_re=re.compile(r"^(?:ನಾನು|<<)$"),
  )
  bio2_paras: List[str] = []
  if len(bio2_raw) >= 2:
    bio2_paras.append(f"**{clean_and_transliterate_kannada(bio2_raw[0])}**")
    bio2_paras.append(f"*{clean_and_transliterate_kannada(bio2_raw[1])}*")
    bio2_paras.extend(_join_raw_paragraphs(bio2_raw[2:]))
  else:
    bio2_paras.extend(_join_raw_paragraphs(bio2_raw))

  # 3. Maṅgala & Gītā introduction (L205..208)
  mangala_raw = [x for x in _clean_block(raw_lines[204:208]) if x]
  mangala_paras: List[str] = []
  if len(mangala_raw) >= 4:
    mangala_paras.append(f"**{clean_and_transliterate_kannada(mangala_raw[0])}**")
    mangala_paras.append(f"**{clean_and_transliterate_kannada(mangala_raw[1])}**")
    mangala_paras.append(f"> {clean_and_transliterate_kannada(mangala_raw[2])}")
    mangala_paras.extend(_join_raw_paragraphs(mangala_raw[3:]))
  else:
    mangala_paras.extend(_join_raw_paragraphs(mangala_raw))

  all_paras = [SOURCE_NOTE] + munnudi_paras + bio1_paras + bio2_paras + mangala_paras
  root_md = "\n\n".join(p for p in all_paras if p.strip())

  # Ch 1 opening narrative (L210..215) — insert blank line after trailing "ಆಗ-" so speaker label stays separate
  ch1_open = list(raw_lines[209:214]) + [raw_lines[214].rstrip().rstrip("-") + " —", ""]
  return root_md, ch1_open


# --- Idempotent top-level block insertion (0-byte mutation of pre-existing blocks) ---

def _remove_existing_cidambarayya_blocks(raw: str) -> str:
  blocks = details_common.parse_details(raw)
  to_remove = [b for b in blocks if b.title.startswith(TITLE_BASE)]
  if not to_remove:
    return raw
  out = raw
  for b in reversed(to_remove):
    left = out[: b.start].rstrip("\n")
    right = out[b.end :].lstrip("\n")
    out = (left + "\n\n" + right) if (left and right) else (left + right)
  return out


def _insert_top_level_block(
  body: str,
  title: str,
  body_md: str,
  *,
  after_patterns: Sequence[str] = (),
) -> str:
  """Insert ``<details><summary>{title}</summary>`` at top level, strictly before ``विश्वास-टिप्पनी``."""
  cleaned = _remove_existing_cidambarayya_blocks(body)
  if not body_md.strip():
    return cleaned

  blocks = details_common.parse_details(cleaned)
  tippani_idx = next(
    (i for i, b in enumerate(blocks) if b.title.startswith("विश्वास-टिप्पनी")),
    len(blocks),
  )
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


def _split_fm(txt: str) -> Tuple[str, str]:
  m = re.match(r"\A(\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$))", txt, flags=re.S)
  fm = m.group(1) if m else ""
  return fm, txt[len(fm) :]


def _deva_num(n: int) -> str:
  return sanscript.transliterate(str(n), sanscript.IAST, sanscript.DEVANAGARI)


def run_interleave(
  *,
  dry_run: bool = True,
  refresh_prefills: bool = True,
  verbose: bool = False,
) -> Dict[str, object]:
  raw_lines = SRC_TXT.read_text(encoding="utf-8").splitlines()
  changed_files: List[str] = []
  per_ch_stats: List[Dict[str, object]] = []

  # 1. Root _index.md
  root_md, ch1_open = parse_frontmatter(raw_lines)
  assert not re.search(r"[\u0c80-\u0cff]", root_md), "Kannada left in root_md!"
  root_idx = STATIC_ROOT / "_index.md"
  orig_root = root_idx.read_text(encoding="utf-8")
  fm_r, body_r = _split_fm(orig_root)
  new_body_r = _insert_top_level_block(
    body_r,
    TITLE_UPODGHATA,
    root_md,
    after_patterns=(r"^सच्चिदानन्देन्द्रः", r"^उपनिषद्ब्रह्मयोगी", r"^शङ्करानन्दः"),
  )
  new_root = fm_r + new_body_r
  assert details_common.has_balanced_details(new_root), f"Unbalanced details in {root_idx}"
  assert not re.search(r"[\u0c80-\u0cff]", new_root), f"Kannada in {root_idx}"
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

  for ch in range(1, 19):
    cdir = ch_dirs[ch]
    ch_intro_md, by_vn_md, redirects = parse_chapter(
      ch,
      raw_lines,
      ch1_extra_intro=ch1_open if ch == 1 else (),
    )

    direct_cnt = 0
    redir_cnt = 0
    bytes_added = 0

    # Chapter _index.md (where _index.md and intro exist: 03..18)
    idx_p = cdir / "_index.md"
    idx_bytes = 0
    if idx_p.exists() and ch_intro_md:
      orig_i = idx_p.read_text(encoding="utf-8")
      fm_i, body_i = _split_fm(orig_i)
      new_body_i = _insert_top_level_block(
        body_i,
        TITLE_AVATARIKA,
        ch_intro_md,
        after_patterns=(r"^सच्चिदानन्देन्द्रः", r"^धनपतिः", r"^मधुसूदन-सरस्वती", r"^श्रीधर-स्वामी"),
      )
      new_i = fm_i + new_body_i
      assert details_common.has_balanced_details(new_i), f"Unbalanced details in {idx_p}"
      assert not re.search(r"[\u0c80-\u0cff]", new_i), f"Kannada in {idx_p}"
      idx_bytes = len(ch_intro_md.encode("utf-8"))
      bytes_added += idx_bytes
      if new_i != orig_i:
        changed_files.append(str(idx_p))
        if not dry_run:
          idx_p.write_text(new_i, encoding="utf-8")

    # Verse files
    missing_vs: List[int] = []
    for fp in sorted(cdir.iterdir()):
      if not fp.is_file() or fp.name == "_index.md" or not re.match(r"^\d{2}_", fp.name):
        continue
      vn = int(fp.name[:2])
      if ch == 13 and vn == 1:
        # Canonical 13.01 (प्रकृतिं पुरुषं चैव) is absent in 34-verse edition; ensure no stale block
        content_md = ""
      elif vn in by_vn_md:
        content_md = by_vn_md[vn]
        direct_cnt += 1
        bytes_added += len(content_md.encode("utf-8"))
      elif vn in redirects:
        tgt_deva = _deva_num(redirects[vn])
        content_md = f"[[{tgt_deva}-तमस्य व्याख्या दृश्या।]]"
        redir_cnt += 1
        bytes_added += len(content_md.encode("utf-8"))
      else:
        content_md = ""
        missing_vs.append(vn)

      orig_v = fp.read_text(encoding="utf-8")
      fm_v, body_v = _split_fm(orig_v)
      new_body_v = _insert_top_level_block(
        body_v,
        TITLE_BASE,
        content_md,
        after_patterns=(
          r"^श्रीधर-स्वामी",
          r"^हनुमत्",
          r"^गणेश-शास्त्री",
          r"^वेङ्कटनाथः",
          r"^मधुसूदन-सरस्वती",
          r"^नीलकण्ठः",
          r"^शङ्करानन्दः",
          r"^सर्वाष् टीकाः$",
          r"^शङ्करः$",
        ),
      )
      new_v = fm_v + new_body_v
      assert details_common.has_balanced_details(new_v), f"Unbalanced details in {fp}"
      assert not re.search(r"[\u0c80-\u0cff]", new_v), f"Kannada in {fp}"
      if new_v != orig_v:
        changed_files.append(str(fp))
        if not dry_run:
          fp.write_text(new_v, encoding="utf-8")

    per_ch_stats.append({
      "ch": ch,
      "direct": direct_cnt,
      "redir": redir_cnt,
      "total": direct_cnt + redir_cnt,
      "idx_bytes": idx_bytes,
      "bytes": bytes_added,
      "missing": missing_vs,
    })
    if verbose:
      print(
        f"Ch {ch:02d}: direct={direct_cnt:2d}, redir={redir_cnt:2d}, "
        f"total={direct_cnt + redir_cnt:2d}, idx_bytes={idx_bytes:4d}, "
        f"bytes={bytes_added:6d}, missing={missing_vs}"
      )

  prefill_updated = 0
  if not dry_run and refresh_prefills and changed_files:
    from md_curation.content_processor import include

    for hf in sorted(HOST_DIR.rglob("*.md")):
      orig_h = hf.read_text(encoding="utf-8")
      if "/shankaraH/" not in orig_h:
        continue
      new_h, n_upd = include.surgical_prefill_content(
        orig_h,
        str(hf),
        url_filter=r"/shankaraH/",
        hugo_base_dir=HUGO_BASE_DIR,
      )
      if n_upd > 0 and new_h != orig_h:
        hf.write_text(new_h, encoding="utf-8")
        prefill_updated += 1

  return {
    "root_bytes": len(root_md.encode("utf-8")),
    "changed_files": len(changed_files),
    "prefill_updated": prefill_updated,
    "per_ch_stats": per_ch_stats,
  }


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--apply", action="store_true", help="Write changes (default is dry-run).")
  ap.add_argument("--no-prefill", action="store_true", help="Skip refreshing shankaraH prefills.")
  ap.add_argument("--verbose", action="store_true")
  args = ap.parse_args()
  res = run_interleave(
    dry_run=not args.apply,
    refresh_prefills=not args.no_prefill,
    verbose=args.verbose,
  )
  print(
    f"Gitarthacandrike interleave (dry_run={not args.apply}): "
    f"root_bytes={res['root_bytes']}, changed_files={res['changed_files']}, "
    f"prefill_updated={res['prefill_updated']}"
  )


if __name__ == "__main__":
  main()
