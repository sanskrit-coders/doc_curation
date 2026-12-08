#!/usr/bin/env python3
"""Idempotent extractor, cleaner, and interleaver for Dr. Madanamohan Agrawal's Hindi
*Pratibhā* translation & *Vimarśa* notes on Madhusūdana Sarasvatī's *Gūḍhārthadīpikā*
(``bhagavad-gItA-gUDhArtha-dIpikA_hi.pdf.txt``) into
``mahAbhAratam/static/.../shankaraH/sarvASh_TIkAH/``.

CRITICAL: Only writes inside ``shankaraH/sarvASh_TIkAH/`` (and optionally refreshes
prefills via ``surgical_prefill_content(..., url_filter=r"/shankaraH/")``).
NEVER alters a single byte of any pre-existing block!
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import pathlib
import re
import sys
from typing import Dict, List, Optional, Sequence, Set, Tuple

import numpy as np

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor import space_helper
from doc_curation.md.content_processor.commentary import book_segmenter as bs
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.sanskrit import fixer
from indic_transliteration import sanscript

SRC_TXT = pathlib.Path(
  "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/brAhmaH/madhusUdana-sarasvatI/bhagavad-gItA-gUDhArtha-dIpikA_hi.pdf.txt"
)
BASE_DIR = pathlib.Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam"
)
STATIC_ROOT = BASE_DIR / "shankaraH" / "sarvASh_TIkAH"
MULA_ROOT = BASE_DIR / "mUlam"
HOST_DIR = pathlib.Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH"
)
HUGO_BASE_DIR = "/home/vvasuki/gitland/vishvAsa"

TITLE_BASE = "मदनमोहन-अग्रवालः (हि) (यान्त्रिक-पाठः)"
TITLE_ROOT = f"{TITLE_BASE} - भूमिका"
TITLE_AVATARIKA = f"{TITLE_BASE} - अवतारिका"
SOURCE_NOTE = (
  "Source: Dr. Madanamohan Agrawal, Pratibhā Hindi Translation & Vimarśa on "
  "Madhusūdana Sarasvatī's Gūḍhārthadīpikā, Chaukhamba, Google Drive OCR"
)

# Verified 1-based inclusive chapter bounds in bhagavad-gItA-gUDhArtha-dIpikA_hi.pdf.txt
CHAPTER_BOUNDS: Dict[int, Tuple[int, int]] = {
  1: (3001, 3663),
  2: (3664, 6264),
  3: (6265, 7341),
  4: (7342, 8474),
  5: (8475, 9207),
  6: (9208, 10826),
  7: (10827, 11498),
  8: (11499, 12121),
  9: (12122, 12858),
  10: (12858, 13538),
  11: (13539, 14458),
  12: (14458, 14879),
  13: (14880, 15738),
  14: (15739, 16224),
  15: (16225, 16795),
  16: (16796, 17284),
  17: (17284, 17924),
  18: (17925, 20325),
}

# Grouped-verse redirect targets matching Madhusūdana's Sanskrit blocks in sarvASh_TIkAH/
GROUPED_REDIRECTS: Dict[Tuple[int, int], int] = {
  (2, 43): 42,
  (2, 44): 42,
  (2, 63): 62,
  (3, 3): 2,
  (5, 28): 27,
  (12, 4): 3,
  (12, 7): 6,
  (17, 6): 5,
}

# Unambiguous Hindi function/verb words (verified 0 false positives on canonical Sanskrit except 1 OCR typo)
STRICT_HINDI_RE = re.compile(
  r"(?:^|(?<=[\s।॥,.;:?!\"'\(\)\-—]))"
  r"(?:है|हैं|था|थी|थे|की|में|नहीं|होता|होती|होते|कहते|कहा|करते|किया|जाती|सकता|सकती|सकते|"
  r"हुआ|हुई|हुए|वाला|वाली|वाले|जिस|जिसे|जिसका|जिसकी|जिसके|इसप्रकार|उनका|उनकी|उनके|"
  r"इसका|इसकी|इसके|उसका|उसकी|उसके|अपना|अपनी|अपने|मुझको|तुमको|हमको|उन्होंने|इन्होंने|"
  r"जिन्होंने|जिसने|आपने|तुमने|मैंने|कहता|कहती|रहा|रही|रहे|होकर|करके|होने|करने|कहने|"
  r"जानने|दिखाने|बताने|बताते|कहलाता|कहलाती|कहलाते|होगा|होगी|होंगे|चाहिए|जाएगा|जायेगा|"
  r"गया|गयी|गई|गये|गए|देता|देती|देते|पाता|पाती|पाते|बनाता|बनता|रहता|रहती|रहते|"
  r"पड़ता|पड़ती|पड़ते|देखा|देखते|चाहता|चाहती|चाहते|यह|वह|भी|ही|जब|तब|क्यों|कैसे)"
  r"(?=$|[\s।॥,.;:?!\"'\(\)\-—])"
)

HDR_RE = re.compile(
  r"^(?:श्रीमद्भगवद्गीता|गूढार्थदीपिका|\[\s*अध्यायः\s*(?:\d+|\?)|"
  r"[\u0900-\u097F\s\-]*?(?:योग[ः:]?|दीपिका|उपोद्घात[ः:]?|भूमिका|विश्वरूपदर्शनम्)\s*\]?|"
  r"\[\s*(?:भूमिका|उपोद्घात[ः:]?)\s*\]?)$"
)
NOISE_RE = re.compile(
  r"^(?:[-–—.=·*wC•।\|,:\"'‘’“”T!]+|\d{1,3}|"
  r"भ०\s*गी०\s*गू?[०.]?\s*[-–]?\s*\d+|GOD|Chitre)$"
)

HINDI_PAGE_NUM_WORDS = frozenset({
  "एक", "दो", "तीन", "चार", "पाँच", "छः", "छह", "सात", "आठ", "नौ", "दस",
  "ग्यारह", "बारह", "तेरह", "चौदह", "पन्द्रह", "सोलह", "सत्रह", "अठारह", "उन्नीस",
  "बीस", "इक्कीस", "बाईस", "तेईस", "चौबीस", "पच्चीस", "छब्बीस", "सत्ताईस", "अट्ठाईस",
  "उनतीस", "तीस",
})


def _strip_ocr_noise(line: str) -> str:
  s = line.strip()
  if not s:
    return ""
  s = s.replace("**", "").replace("*", "").replace("\\", "")
  # Strip glued running chapter-header tails if any
  s = re.sub(r"\s*पुरुषोत्तमयोगः\s*\]\s*$", "", s)
  s = re.sub(r"\s*अथ\s*[अ-हऽ]+ऽध्यायः\s*$", "", s)
  s = s.strip()
  if not s or NOISE_RE.match(s):
    return ""
  return s


def clean_hindi_prose(text: str) -> str:
  """Clean Drive OCR Hindi/Devanāgarī text WITHOUT running fix_lazy_anusvaara."""
  if not text or not text.strip():
    return ""
  s = text.replace("**", "").replace("*", "").replace("\\", "")
  s = fixer.rejoin_devanagari_linewrap_hyphens(s)
  s = fixer.fix_misused_devanagari_symbols(s, fix_ocr=True)
  s = space_helper.remove_fake_newlines_safe(s)
  # Ensure zero intra-detail # headings
  s = re.sub(r"(?m)^#{1,6}\s+", "", s)
  s = re.sub(r"[ \t]{2,}", " ", s)
  s = re.sub(r"\n{3,}", "\n\n", s)
  return s.strip()


def _kgrams(s: str, k: int = 5) -> Set[str]:
  return bs.char_kgrams(bs.normalize_devanagari(s), k=k)


def _deva_num(n: int) -> str:
  return sanscript.transliterate(str(n), sanscript.IAST, sanscript.DEVANAGARI)


# --- Frontmatter: समीक्षात्मक भूमिका + Madhusūdana Upodghāta Hindi ---

def parse_frontmatter_and_upodghata(raw_lines: List[str]) -> str:
  """Extract & clean Dr. Agrawal's समीक्षात्मक भूमिका (L100..772) +
  Madhusūdana's opening Maṅgala/Upodghāta Hindi translation & Vimarśa (L2872..2999)."""

  # 1. समीक्षात्मक भूमिका (1-based L100..772)
  bhumika_lines: List[str] = []
  raw_bh = raw_lines[99:772]
  i = 0
  while i < len(raw_bh):
    s = _strip_ocr_noise(raw_bh[i])
    i += 1
    if not s:
      if bhumika_lines and bhumika_lines[-1] != "":
        bhumika_lines.append("")
      continue
    if s in ("भूमिका", "श्रीः", "श्रीगुरुः शरणम्", "मदन मोहन अग्रवाल", "तोभूमिका ]") or HDR_RE.match(s):
      continue
    if s in HINDI_PAGE_NUM_WORDS:
      continue
    # Bold major numbered headings like "01. जन्मस्थान एवं जीवनवृत्त ..." or "04. व्यक्तित्व :- ..."
    m_sec = re.match(r"^(0[1-9]\.\s+[^:]+?)(?::?-|\s+मधुसूदन)", s)
    if re.match(r"^0[1-9]\.\s+", s) and ":-" in s:
      head, rest = s.split(":-", 1)
      bhumika_lines.append(f"**{head.strip()}**")
      if rest.strip():
        bhumika_lines.append(rest.strip())
      continue
    if re.match(r"^(?:शिक्षा|वैराग्य)\s*:-\s*$", s):
      bhumika_lines.append(f"**{s.rstrip(' :-')}**")
      continue
    # Bare footnote number on its own line like "154." before body
    if re.match(r"^\d{1,3}\.$", s):
      # peek next non-empty line
      while i < len(raw_bh):
        nxt = _strip_ocr_noise(raw_bh[i])
        i += 1
        if not nxt:
          continue
        if HDR_RE.match(nxt) or nxt in HINDI_PAGE_NUM_WORDS:
          continue
        bhumika_lines.append(f"**{s}** {nxt}")
        break
      continue
    m_fn = re.match(r"^(\d{1,3}\.)\s+(.+)$", s)
    if m_fn and not re.match(r"^0\d\.", s):
      bhumika_lines.append(f"**{m_fn.group(1)}** {m_fn.group(2)}")
      continue
    bhumika_lines.append(s)

  # Group paragraphs cleanly
  bh_chunks: List[str] = []
  cur: List[str] = []
  for ln in bhumika_lines:
    if not ln:
      if cur:
        bh_chunks.append(clean_hindi_prose("\n".join(cur)))
        cur = []
    else:
      if ln.startswith("**") and cur:
        bh_chunks.append(clean_hindi_prose("\n".join(cur)))
        cur = [ln]
      else:
        cur.append(ln)
  if cur:
    bh_chunks.append(clean_hindi_prose("\n".join(cur)))
  bh_rejoined, _ = bs.rejoin_mid_sentence_paragraphs([c for c in bh_chunks if c])
  bhumika_md = "\n\n".join(bh_rejoined)

  # 2. Upodghāta (1-based L2872..2999): Drop Sanskrit Upodghāta verses, keep Hindi + Vimarśa
  up_slice = raw_lines[2871:2999]
  # Build Upodghāta Sanskrit k-grams from lines ending with ॥ N ॥ or Sanskrit lines without Hindi
  up_sa_parts = [
    x for x in up_slice
    if not STRICT_HINDI_RE.search(x) and not re.match(r"^\d{1,2}\.", x.strip())
  ]
  up_sa_kg = _kgrams(" ".join(up_sa_parts), k=5)

  pages = _lines_to_pages([(2872 + idx, x) for idx, x in enumerate(up_slice)])
  up_stream, up_fns = _extract_zone2_streams(pages, up_sa_kg, ch=0)
  up_prose_parts: List[str] = []
  for it in up_stream:
    c = clean_hindi_prose(it.text)
    if c:
      up_prose_parts.append(c)
  up_prose_parts, _ = bs.rejoin_mid_sentence_paragraphs(up_prose_parts)
  up_fn_parts: List[str] = []
  for _, fn_num, fn_txt in up_fns:
    c = clean_hindi_prose(fn_txt)
    if c:
      up_fn_parts.append(f"**{fn_num}.** {c}")

  sections = [
    SOURCE_NOTE,
    "**समीक्षात्मक भूमिका**",
    bhumika_md,
    "**मङ्गलाचरणम् एवं उपोद्घातः (हिन्दी भाष्यानुवाद एवं विमर्श)**",
    "\n\n".join(up_prose_parts),
  ]
  if up_fn_parts:
    sections.append("**विमर्शः —**\n\n" + "\n\n".join(up_fn_parts))
  return "\n\n".join(x for x in sections if x.strip())


# --- Page splitting, Zone 1/Zone 2 separation & Stream extraction ---

@dataclass
class Zone2Item:
  page_idx: int
  kind: str  # "MULA_HI" | "PRATIBHA"
  text: str
  v_num: Optional[int] = None
  v_end: Optional[int] = None
  p_num: Optional[int] = None


def _split_glued_windowed(txt: str, sa_kg: Set[str]) -> Optional[Tuple[str, str]]:
  m_h = STRICT_HINDI_RE.search(txt)
  m_b = re.search(r"\[[^\]]", txt)
  pos_cands = [m.start() for m in (m_h, m_b) if m]
  if not pos_cands:
    return None
  earliest = min(pos_cands)
  if earliest < 12:
    return None

  best_sc = -1e9
  best_pos: Optional[Tuple[str, str, float, float]] = None
  for m in re.finditer(r"\s+", txt[: earliest + 1]):
    pos = m.end()
    if pos < 12:
      continue
    pref = txt[:pos].strip()
    suf = txt[pos:].strip()
    if not suf:
      continue
    m_num = re.search(r"\s+(\d{1,3})$", pref)
    if (
      m_num
      and m_num.start() >= 12
      and not pref[: m_num.start()].rstrip().endswith(("॥", "||", "।।"))
      and not suf.lstrip().startswith(("॥", "||", "।।", "।"))
    ):
      pref_c = pref[: m_num.start()].strip()
      suf_c = m_num.group(1) + " " + suf
    else:
      pref_c, suf_c = pref, suf
    if re.match(r"^[\"'“‘]|^\d+\.\s", pref_c):
      continue
    # Allow split before explicit paragraph number `\d+ ` even if an edge-clipped quote exists in Zone 1
    is_explicit_pnum_start = bool(re.match(r"^\d{1,3}\s+[\u0900-\u097F]", suf_c))
    if not is_explicit_pnum_start and (
      pref_c.count("'") % 2 == 1
      or pref_c.count('"') % 2 == 1
      or (pref_c.count("“") > pref_c.count("”"))
      or (pref_c.count("‘") > pref_c.count("’"))
    ):
      continue
    if STRICT_HINDI_RE.search(pref_c):
      continue
    w_pre = bs.normalize_devanagari(pref_c[-45:])
    w_suf = bs.normalize_devanagari(suf_c[:50])
    kg_pre = bs.char_kgrams(w_pre, k=5)
    kg_suf = bs.char_kgrams(w_suf, k=5)
    if len(kg_pre) < 8:
      continue
    ov_pre = len(kg_pre & sa_kg) / len(kg_pre)
    ov_suf = (len(kg_suf & sa_kg) / len(kg_suf)) if len(kg_suf) >= 8 else 0.0
    if ov_pre < 0.55:
      continue
    bonus = 0.0
    if suf_c.startswith("[") or re.match(r"^\d{1,3}\s", suf_c):
      bonus += 0.5
    if pref_c.endswith(("।", "॥", "-")) or re.search(r"॥\s*\d+\s*॥$", pref_c):
      bonus += 0.25
    sc = (ov_pre - ov_suf) + bonus
    if sc > best_sc:
      best_sc = sc
      best_pos = (pref_c, suf_c, ov_pre, ov_suf)
  if best_pos and best_pos[2] >= 0.55 and (
    best_pos[3] < 0.45
    or best_pos[1].startswith("[")
    or (bool(re.match(r"^\d{1,3}\s+[\u0900-\u097F'\"“‘]", best_pos[1])) and best_pos[3] < 0.55)
  ):
    return best_pos[0], best_pos[1]
  return None


def _lines_to_pages(numbered_lines: List[Tuple[int, str]]) -> List[List[Tuple[int, str]]]:
  pages: List[List[Tuple[int, str]]] = [[]]
  in_hdr = False
  for ln, raw in numbered_lines:
    t = _strip_ocr_noise(raw)
    if not t:
      continue
    if HDR_RE.match(t):
      if not in_hdr and pages[-1]:
        pages.append([])
      in_hdr = True
      continue
    in_hdr = False
    pages[-1].append((ln, t))
  return [pg for pg in pages if pg]


def _split_page_z1_z2(
  pg_lines: List[Tuple[int, str]], sa_kg: Set[str]
) -> Tuple[List[Tuple[int, str]], List[Tuple[int, str]]]:
  exp: List[Tuple[int, str]] = []
  in_z2 = False
  for ln, t in pg_lines:
    if not in_z2:
      sp = _split_glued_windowed(t, sa_kg)
      if sp:
        exp.append((ln, sp[0]))
        exp.append((ln, sp[1]))
        in_z2 = True
        continue
      n = bs.normalize_devanagari(t)
      kg = bs.char_kgrams(n, k=5)
      ov = (len(kg & sa_kg) / len(kg)) if len(kg) >= 8 else 0.0
      hi_cnt = len(STRICT_HINDI_RE.findall(t))
      is_mula_hi = t.startswith("[") and len(t) >= 15 and (hi_cnt >= 1 or ov < 0.50)
      is_fn = bool(re.match(r"^\d{1,3}\.\s", t)) and (hi_cnt >= 1 or ov < 0.50)
      if is_mula_hi or is_fn or (hi_cnt >= 2 and ov < 0.75) or (hi_cnt >= 1 and ov < 0.55):
        in_z2 = True
    exp.append((ln, t))

  split_k = len(exp)
  for k, (ln, t) in enumerate(exp):
    n = bs.normalize_devanagari(t)
    kg = bs.char_kgrams(n, k=5)
    ov = (len(kg & sa_kg) / len(kg)) if len(kg) >= 8 else 0.0
    hi_cnt = len(STRICT_HINDI_RE.findall(t))
    is_mula_hi = t.startswith("[") and len(t) >= 15 and (hi_cnt >= 1 or ov < 0.50)
    is_fn = bool(re.match(r"^\d{1,3}\.\s", t)) and (hi_cnt >= 1 or ov < 0.50)
    if is_mula_hi or is_fn or (hi_cnt >= 2 and ov < 0.75) or (hi_cnt >= 1 and ov < 0.55):
      # Guard against isolated 1-word Hindi OCR blip inside Zone 1 Sanskrit
      if len(t) < 25 and not is_mula_hi and not is_fn and k + 1 < len(exp):
        nxt_t = exp[k + 1][1]
        kg2 = bs.char_kgrams(bs.normalize_devanagari(nxt_t), k=5)
        ov2 = (len(kg2 & sa_kg) / len(kg2)) if len(kg2) >= 8 else 0.0
        if ov2 >= 0.75 and not STRICT_HINDI_RE.search(nxt_t):
          continue
      split_k = k
      break
  return exp[:split_k], exp[split_k:]


def _is_chapter_colophon_noise(t: str) -> bool:
  return bool(
    re.match(
      r"^(?:इति\s+श्रीमत्परमहंस|इति\s+श्रीमद्भगवद्गीता|\(समाप्तेयं|"
      r"श्रीमद्भगवद्गीतागूढार्थदीपिकायां\s+.*ध्यायः|"
      r"अथ\s+(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|पञ्चम|षष्ठ|सप्तम|अष्टम|नवम|दशम|ैकादश|एकादश|द्वादश|त्रयोदश|चतुर्दश|पञ्चदश|षोडश|सप्तदश|अष्टादश))",
      t.strip(),
    )
  )


_V_RANGE_END_RE = re.compile(
  r"(?:॥|\|\||।।|II|I\||\|1|11|\|)\s*"
  r"(\d{1,2})(?:[अआब]?\s*[-–,]+\s*(?:\d{1,2}[अआब]?\s*[-–,]+\s*)*(\d{1,2}))?[अआब]?\s*"
  r"(?:॥|\|\||।।|II|I\||11|\|)\s*\]?\s*$"
)


def _extract_v_range(t: str, *, allow_bare_num: bool = False) -> Optional[Tuple[int, int]]:
  m = _V_RANGE_END_RE.search(t)
  if not m:
    # Handle `[... ||17-18` where closing `||` was dropped at end of MULA_HI
    m_open = re.search(
      r"(?:॥|\|\||।।)\s*(\d{1,2})(?:[अआब]?\s*[-–,]+\s*(?:\d{1,2}[अआब]?\s*[-–,]+\s*)*(\d{1,2}))?[अआब]?\s*\]?\s*$",
      t,
    )
    if m_open:
      v1 = int(m_open.group(1))
      v2 = int(m_open.group(2)) if m_open.group(2) else v1
      if 1 <= v1 <= 78 and v1 <= v2 <= 78 and (v2 - v1) <= 5:
        return (v1, v2)
    # Handle OCR `|146||]` or `||47|1]`
    m_gl = re.search(r"\|1(\d{2})\s*(?:॥|\|\||II)\s*\]?\s*$", t)
    if m_gl:
      v = int(m_gl.group(1))
      if 1 <= v <= 78:
        return (v, v)
    m_gl2 = re.search(r"(?:॥|\|\|)(\d{1,2})\|1\s*\]?\s*$", t)
    if m_gl2:
      v = int(m_gl2.group(1))
      if 1 <= v <= 78:
        return (v, v)
    # Handle `। 33` or `। 43 ।। ]` or `39 ||]` when inside/closing MULA_HI
    if allow_bare_num or "]" in t:
      m_b = re.search(r"(?:^|\s|।)(\d{1,2})\s*(?:॥|\|\||।।|II|I\||11|\|)?\s*\]?\s*$", t)
      if m_b:
        v = int(m_b.group(1))
        if 1 <= v <= 78:
          return (v, v)
    return None
  v1 = int(m.group(1))
  v2 = int(m.group(2)) if m.group(2) else v1
  if 1 <= v1 <= 78 and v1 <= v2 <= 78 and (v2 - v1) <= 5:
    return (v1, v2)
  return None


def _split_inline_z2_line(t: str, expected_fn: int, in_mula_hi: bool) -> List[str]:
  """Split Zone 2 lines where OCR glued `MULA_HI` / `Pratibhā` / `K. Vimarśa` on one line."""
  parts: List[str] = []
  queue = [t]

  while queue:
    cur = queue.pop(0).strip()
    if not cur:
      continue

    # 1. Split right after `]` if MULA_HI closed mid-line and prose follows
    if in_mula_hi or cur.startswith("["):
      m_br = re.search(r"\]\s+(.+)$", cur)
      if m_br and m_br.start() >= 10:
        head = cur[: m_br.start() + 1].strip()
        tail = m_br.group(1).strip()
        if len(head) >= 18 or _extract_v_range(head) is not None:
          in_mula_hi = False
          queue = [head, tail] + queue
          continue

    # 2. Split before inline `[ <MULA_HI>...` (even if another `]` appears later on the same line)
    m_open_br = re.search(
      r"(?<=[।॥\|\s:\-])(\[(?:हे|श्री|अर्जुन|संजय|धृतराष्ट्र|जो|जिस|मैं|तुम|इस|उस|ये|वे|सब|जहाँ|जब|यज्ञ|कर्म|प्रभु|विभु|फल|ब्रह्म|तत्त्व|पण्डित|रजोगुण|अन्तःकरण|जिससे|अपने|मनुष्यों|यदि|ओह|अतः|अतएव|वह|जिसका|जिन|क्योंकि|संसार|वे|महान्|आकाश)[^\]]{15,}(?:\]|$))",
      cur,
    )
    if not m_open_br:
      m_open_br = re.search(r"(?<=[।:\-])\s+(\[[^\]]{20,}(?:\]|$))", cur)
    if m_open_br and m_open_br.start() >= 8:
      head = cur[: m_open_br.start()].strip()
      tail = cur[m_open_br.start() :].strip()
      if head:
        queue = [head, tail] + queue
        continue

    # 3. Split before inline `| <MULA_HI>...` when preceded by `:--` (like Ch 8 L11511)
    m_pipe_mula = re.search(
      r"(?<=:--)\s+(\|\s*(?:अर्जुन|श्री\s*भगवान्|संजय|धृतराष्ट्र|हे)\s+[^\n]{15,})$",
      cur,
    )
    if m_pipe_mula:
      head = cur[: m_pipe_mula.start()].strip()
      tail = m_pipe_mula.group(1).strip()
      queue = [head, tail] + queue
      continue

    # 4. Split after `|| V ||` (even if trailing `||]` dropped, e.g. `||17-18 40 ...`) or `।` before `P <Hindi>`
    m_p_split = re.match(
      r"^(.+?(?:॥|\|\||।।|II|11|\|)\s*\d{1,2}(?:\s*[-–]\s*\d{1,2})*\s*(?:॥|\|\||।।|II|11|\|)?)\s+(\d{1,3}\s+[\u0900-\u097F'\"“‘].{12,})$",
      cur,
    )
    if not m_p_split:
      m_p_split = re.match(
        r"^(.+?[।॥\]])\s+(\d{1,3}\s+[\u0900-\u097F'\"“‘\[].{15,})$",
        cur,
      )
    if not m_p_split:
      # Also catch `...कहा गया है 103 अग्रे = ...` where `।` before paragraph number was OCR-dropped
      m_p_split = re.match(
        r"^(.+?(?:है|हैं|था|थी))\s+(\d{1,3}\s+[\u0900-\u097F]+\s*=.*)$",
        cur,
      )
    if m_p_split and len(m_p_split.group(1)) >= 15:
      head = m_p_split.group(1).strip()
      tail = m_p_split.group(2).strip()
      if STRICT_HINDI_RE.search(head) or head.startswith("["):
        queue = [head, tail] + queue
        continue

    # 5. Split before inline `K. <Vimarśa>` if `K` is close to expected_fn
    split_fn = False
    for m_fn in re.finditer(r"\s+(\d{1,3})\.\s+(?=[\u0900-\u097F'\"“‘\(=])", cur):
      k = int(m_fn.group(1))
      if max(1, expected_fn - 2) <= k <= expected_fn + 20:
        head = cur[: m_fn.start()].strip()
        tail = cur[m_fn.start() :].strip()
        if re.search(r"(?:गीता|मनु|बृह|छान्दोग्य|कठ|मुण्ड|श्वेता|योग|तैत्ति|अध्याय|श्लोक|पृष्ठ|कारिका|अमर|पा०|सू०|संवत्|ई०|,)\s*$", head):
          continue
        if len(head) >= 15 and STRICT_HINDI_RE.search(head):
          queue = [head, tail] + queue
          split_fn = True
          break
    if split_fn:
      continue

    parts.append(cur)
    if cur.startswith("[") and "]" not in cur and _extract_v_range(cur) is None:
      in_mula_hi = True
    elif "]" in cur or _extract_v_range(cur) is not None:
      in_mula_hi = False

  return parts


def _extract_zone2_streams(
  pages: List[List[Tuple[int, str]]],
  sa_kg: Set[str],
  *,
  ch: int,
  mula_kg: Optional[Set[str]] = None,
) -> Tuple[List[Zone2Item], List[Tuple[int, int, str]]]:
  """Split pages into Zone 2 Pratibhā/Mūla-HI stream and Vimarśa footnotes.

  Returns:
    stream_items: list of Zone2Item
    footnotes: list of (page_idx, fn_num, fn_text)
  """
  stream_items: List[Zone2Item] = []
  footnotes: List[Tuple[int, int, str]] = []
  expected_fn = 17 if ch == 1 else 1
  expected_p = 1
  last_fn_open = False
  in_mula_hi = False

  for pg_idx, pg in enumerate(pages):
    _, z2 = _split_page_z1_z2(pg, sa_kg)
    in_fn_zone = False

    # Expand inline glued MULA_HI] + Pratibhā and Pratibhā + K. Vimarśa
    expanded_z2: List[str] = []
    temp_in_mula = in_mula_hi
    temp_exp_fn = expected_fn
    for _, raw_t in z2:
      for sub in _split_inline_z2_line(raw_t, temp_exp_fn, temp_in_mula):
        expanded_z2.append(sub)
        if sub.startswith("[") and "]" not in sub and _extract_v_range(sub) is None:
          temp_in_mula = True
        elif "]" in sub or _extract_v_range(sub) is not None:
          temp_in_mula = False
        mf_tmp = re.match(r"^(\d{1,3})\.\s+", sub)
        if mf_tmp and temp_exp_fn <= int(mf_tmp.group(1)) <= temp_exp_fn + 6:
          temp_exp_fn = max(temp_exp_fn, int(mf_tmp.group(1)) + 1)

    for idx_l, t in enumerate(expanded_z2):
      if _is_chapter_colophon_noise(t):
        continue
      # Drop stray unquoted Sanskrit Mūla śloka if page header was missing
      if mula_kg and not STRICT_HINDI_RE.search(t) and not t.startswith(("[", "'", '"', "“", "‘")):
        kg_m = bs.char_kgrams(bs.normalize_devanagari(t), k=5)
        if len(kg_m) >= 12 and (len(kg_m & mula_kg) / len(kg_m)) >= 0.72 and "(गीता" not in t:
          continue

      # Drop Dr. Agrawal's Hindi chapter-end boilerplate
      if re.search(r"गूढार्थदीपिका\s+के\s+हिन्दी\s*भाषानुवाद\s+का\s+.+अध्याय\s+समाप्त\s+होता\s+है", t) or re.match(
        r"^(?:के\s+हिन्दीभाषानुवाद\s+का|विरचित\s+श्रीमद्भगवद्गीता|सरस्वतीविरचित\s+श्रीमद्भगवद्गीता|"
        r"(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|पञ्चम|षष्ठ|सप्तम|अष्टम|नवम|दशम|एकादश|द्वादश|त्रयोदश|चतुर्दश|पञ्चदश|षोडश|सप्तदश|अष्टादश)\s+अध्याय\s+समाप्त\s+होता\s+है)",
        t,
      ):
        continue

      # Strict footnote continuation at very top of page (only if genuine mid-sentence / sub-item wrap)
      if idx_l == 0 and last_fn_open and footnotes:
        is_genuine_fn_cont = (
          bool(re.match(r"^\((?:[ivx]+|[अ-हa-z])\)\s", t))
          or (
            not t.startswith(("[", '"', "'", "“", "‘"))
            and not re.match(r"^\d{1,3}[.\s]", t)
            and not re.match(r"^(?:प्रथम|द्वितीय|तृतीय)\s+", t)
            and not in_mula_hi
            and not footnotes[-1][2].rstrip().endswith((")", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0"))
          )
        )
        if is_genuine_fn_cont:
          p_p, p_n, p_txt = footnotes[-1]
          footnotes[-1] = (p_p, p_n, p_txt + "\n" + t)
          last_fn_open = not bool(re.search(r"[।॥.?!\)\"”’]\s*$", t))
          continue

      # Detect Vimarśa footnote start (`K. ...`)
      m_fn = re.match(r"^(\d{1,3})\.\s*(.*)$", t)
      if m_fn:
        num = int(m_fn.group(1))
        body = m_fn.group(2).strip()
        is_fn_num = (
          in_fn_zone
          or (expected_fn <= num <= expected_fn + 25 and abs(num - expected_fn) <= abs(num - expected_p) + 2)
          or bool(re.match(r"^\((?:[अ-हa-z]|[ivx]+)\)", body))
          or bool(re.search(r"^(?:द्रष्टव्य|तुलना\s+करें|भाव\s+यह\s+है|तात्पर्य\s+यह\s+है|अर्थात्|यहाँ\s+['‘“])", body))
        )
        if not in_fn_zone and abs(num - expected_p) <= 1 and abs(num - expected_fn) > 3 and not re.search(r"^(?:द्रष्टव्य|तुलना|भाव\s+यह)", body):
          is_fn_num = False
        if is_fn_num and body:
          in_fn_zone = True
          in_mula_hi = False
          footnotes.append((pg_idx, num, body))
          expected_fn = max(expected_fn, num + 1)
          last_fn_open = not bool(re.search(r"[।॥.?!\)\"”’]\s*$", body))
          continue

      if in_fn_zone:
        m_pr_after = re.match(r"^(\d{1,3})\s+([^\d.].{15,})$", t)
        if m_pr_after and abs(int(m_pr_after.group(1)) - expected_p) <= 3 and int(m_pr_after.group(1)) > expected_fn:
          in_fn_zone = False
        elif t.startswith("[") and len(t) >= 20:
          in_fn_zone = False
        else:
          if footnotes:
            p_p, p_n, p_txt = footnotes[-1]
            footnotes[-1] = (p_p, p_n, p_txt + "\n" + t)
            last_fn_open = not bool(re.search(r"[।॥.?!\)\"”’]\s*$", t))
          continue

      last_fn_open = False

      # Inside Stream A (Pratibhā + Mūla Hindi):
      if in_mula_hi and stream_items and stream_items[-1].kind == "MULA_HI":
        if t.startswith("[") or re.match(r"^\d{1,3}\s+[\u0900-\u097F]", t):
          vr_prev = _extract_v_range(stream_items[-1].text, allow_bare_num=True)
          if vr_prev:
            stream_items[-1].v_num = vr_prev[0]
            stream_items[-1].v_end = vr_prev[1]
          in_mula_hi = False
        else:
          stream_items[-1].text += "\n" + t
          vr = _extract_v_range(t, allow_bare_num=True)
          if vr:
            stream_items[-1].v_num = vr[0]
            stream_items[-1].v_end = vr[1]
            in_mula_hi = False
          elif "]" in t:
            in_mula_hi = False
          continue

      # 2. Start of Mūla Hindi `[ ...` or OCR'd `|`/`।`/`(`/=` ...` with verse ending or speaker
      is_mula_start = (t.startswith("[") and len(t) >= 8) or (
        bool(re.match(r"^[\|।\(=]\s*[\u0900-\u097F]", t))
        and (
          _extract_v_range(t) is not None
          or "]" in t
          or bool(
            re.match(
              r"^[\|।\(]\s*(?:हे|श्री|अर्जुन|संजय|धृतराष्ट्र|जो|जिस|मैं|तुम|इस|उस|ये|वे|सब|जहाँ|जब|यज्ञ|कर्म|प्रभु|विभु|फल|ब्रह्म|तत्त्व|पण्डित|कर्मसंन्यास|जिसप्रकार)",
              t,
            )
          )
        )
      )
      if is_mula_start:
        vr = _extract_v_range(t, allow_bare_num=("]" in t))
        v_num, v_end = vr if vr else (None, None)
        stream_items.append(Zone2Item(page_idx=pg_idx, kind="MULA_HI", text=t, v_num=v_num, v_end=v_end))
        in_mula_hi = ("]" not in t) and (vr is None)
        continue

      # 3. Start of numbered Pratibhā paragraph `P ...` (but check if body is actually `॥ [MULA_HI]`!)
      m_p = re.match(r"^(\d{1,3})[.\s]\s*([^\d.].*)$", t)
      if m_p:
        p_num = int(m_p.group(1))
        body = m_p.group(2).strip()
        m_bm = re.match(r"^(?:॥|\|\||।)?\s*(\[.+)$", body)
        if m_bm:
          body_m = m_bm.group(1)
          vr = _extract_v_range(body_m, allow_bare_num=("]" in body_m))
          v_num, v_end = vr if vr else (None, None)
          stream_items.append(Zone2Item(page_idx=pg_idx, kind="MULA_HI", text=body_m, v_num=v_num, v_end=v_end))
          in_mula_hi = ("]" not in body_m) and (vr is None)
          continue
        if abs(p_num - expected_p) <= 15 or p_num >= expected_p:
          expected_p = max(expected_p, p_num + 1)
          stream_items.append(Zone2Item(page_idx=pg_idx, kind="PRATIBHA", text=body, p_num=p_num))
          continue

      # 4. Unnumbered Pratibhā line
      if (
        stream_items
        and stream_items[-1].kind == "PRATIBHA"
        and not re.search(r"(?:॥\s*\d+\s*॥|।|:\s*[-–—]+|हैं\s*[-–—]+|हूँ\s*[-–—]+|है\s*[-–—]+)\s*$", stream_items[-1].text.splitlines()[-1])
      ):
        stream_items[-1].text += "\n" + t
      elif stream_items and stream_items[-1].kind == "PRATIBHA" and idx_l == 0:
        stream_items[-1].text += "\n" + t
      else:
        vr_unb = _extract_v_range(t)
        if vr_unb and "]" in t and len(t) >= 25:
          stream_items.append(
            Zone2Item(page_idx=pg_idx, kind="MULA_HI", text=t, v_num=vr_unb[0], v_end=vr_unb[1])
          )
        else:
          stream_items.append(Zone2Item(page_idx=pg_idx, kind="PRATIBHA", text=t))

  return stream_items, footnotes


# --- Chapter-level unit loading & alignment ---

@dataclass
class TargetUnit:
  vn: int  # 0 for <ch>/_index.md, 1..max_v for verse files
  sa_text: str
  mula_text: str


CH_WITH_HINDI_AVATARIKA = frozenset({7, 8, 9, 10, 13, 14, 15, 16})


def _load_chapter_units(ch: int) -> List[TargetUnit]:
  units: List[TargetUnit] = []
  td = sorted(STATIC_ROOT.glob(f"{ch:02d}_*"))[0]
  md = sorted(MULA_ROOT.glob(f"{ch:02d}_*"))[0]

  idx_p = td / "_index.md"
  if ch in CH_WITH_HINDI_AVATARIKA and idx_p.exists():
    for b in details_common.parse_details(idx_p.read_text(encoding="utf-8")):
      if "मधुसूदन-सरस्वती" in b.title_raw:
        units.append(TargetUnit(vn=0, sa_text=_remove_existing_agrawal_blocks(b.body_raw), mula_text=""))

  mula_by_v: Dict[int, str] = {}
  for f in sorted(md.glob("*.md")):
    if f.name == "_index.md":
      continue
    vn = int(f.name[:2])
    mula_by_v[vn] = f.read_text(encoding="utf-8")

  for f in sorted(td.glob("*.md")):
    if f.name == "_index.md":
      continue
    vn = int(f.name[:2])
    if ch == 13 and vn == 1:
      continue  # Madhusūdana follows 34-verse Ch 13 starting at 13/02
    madhu_txt = ""
    def walk(bs_list):
      nonlocal madhu_txt
      for b in bs_list:
        if b.title_raw == "मधुसूदन-सरस्वती":
          madhu_txt = _remove_existing_agrawal_blocks(b.body_raw)
        else:
          walk(details_common.parse_details(b.body_raw))
    walk(details_common.parse_details(f.read_text(encoding="utf-8")))
    if "दृश्य" in madhu_txt and len(madhu_txt.strip()) < 100:
      continue
    # Note: sarvASh_TIkAH/01/46 mistakenly holds 1.47's Sanskrit text while 01/47 has none;
    # keep mula_text only for 01/46 and 01/47 so 1.46 & 1.47 align cleanly to their own verses.
    if ch == 1 and vn in (46, 47):
      madhu_txt = ""
    units.append(TargetUnit(vn=vn, sa_text=madhu_txt, mula_text=mula_by_v.get(vn, "")))
  return units


def _extract_zone1_para_to_unit(
  pages: List[List[Tuple[int, str]]],
  units: List[TargetUnit],
  sa_kg: Set[str],
) -> Dict[int, int]:
  """Align numbered Zone 1 Sanskrit paragraphs to ``units`` indices via DP."""
  z1_paras: List[Tuple[Optional[int], str]] = []
  for pg in pages:
    z1, _ = _split_page_z1_z2(pg, sa_kg)
    for _, raw_t in z1:
      # Split glued Zone 1 paragraphs like `...॥ 77 ॥ 191 एवं च सति...`
      sub_z1: List[str] = []
      rem_z1 = raw_t
      while True:
        m_z1 = re.match(r"^(.+?(?:॥|\|\|)\s*\d{1,2}\s*(?:॥|\|\|))\s+(\d{1,3}\s+[\u0900-\u097F].+)$", rem_z1)
        if not m_z1:
          sub_z1.append(rem_z1)
          break
        sub_z1.append(m_z1.group(1))
        rem_z1 = m_z1.group(2)
      for t in sub_z1:
        t = t.strip()
        if not t or _is_chapter_colophon_noise(t):
          continue
        m_p = re.match(r"^(\d{1,3})\s+([^\d.].*)$", t)
        if m_p:
          z1_paras.append((int(m_p.group(1)), m_p.group(2).strip()))
        elif z1_paras:
          p_n, p_t = z1_paras[-1]
          z1_paras[-1] = (p_n, p_t + " " + t)
        else:
          z1_paras.append((None, t))

  if not z1_paras or not units:
    return {}

  u_kgs = [_kgrams((u.mula_text + " " + u.sa_text), k=5) for u in units]
  P, U = len(z1_paras), len(units)
  scores = np.zeros((P, U), dtype=np.float64)
  for i, (_, txt) in enumerate(z1_paras):
    pkg = _kgrams(txt, k=5)
    d = max(1, len(pkg))
    for u in range(U):
      scores[i, u] = len(pkg & u_kgs[u]) / d

  dp = np.full((P, U), -1e9, dtype=np.float64)
  ptr = np.zeros((P, U), dtype=np.int32)
  dp[0] = scores[0]
  for i in range(1, P):
    bp, bk = -1e9, 0
    for u in range(U):
      if dp[i - 1, u] > bp:
        bp, bk = dp[i - 1, u], u
      dp[i, u] = bp + scores[i, u]
      ptr[i, u] = bk

  u_cur = int(np.argmax(dp[P - 1]))
  path = [0] * P
  for i in range(P - 1, -1, -1):
    path[i] = u_cur
    u_cur = int(ptr[i, u_cur])

  return {p_num: path[i] for i, (p_num, _) in enumerate(z1_paras) if p_num is not None}


def _map_mula_v_to_target_vn(ch: int, v_num: int) -> int:
  vn = v_num + 1 if ch == 13 else v_num
  return GROUPED_REDIRECTS.get((ch, vn), vn)


def _format_mula_hi(text: str) -> str:
  c = clean_hindi_prose(text)
  c = re.sub(r"^[\[\|।\(=]\s*", "", c)
  c = re.sub(r"\s*[\]\|]\s*$", "", c)
  # Fix `|146||` -> `॥ ४६ ॥`
  c = re.sub(
    r"\|1(\d{2})\s*(?:॥|\|\||II)\s*$",
    lambda m: f"॥ {_deva_num(int(m.group(1)))} ॥",
    c,
  )
  # Normalize trailing `|| 12 ||` or `|| 4-5-6 ||` -> `॥ १२ ॥` or `॥ ४-५-६ ॥`
  c = re.sub(
    r"(?:॥|\|\||।।|II|I\||11|\|)\s*"
    r"(\d{1,2}[अआब]?(?:\s*[-–,]+\s*\d{1,2}[अआब]?)*)\s*"
    r"(?:॥|\|\||।।|II|I\||11|\|)?\s*$",
    lambda m: f"॥ {m.group(1).translate(str.maketrans('0123456789', '०१२३४५६७८९'))} ॥",
    c,
  )
  return f"[{c.strip()}]"


def parse_chapter(ch: int, raw_lines: List[str]) -> Tuple[Dict[int, str], Dict[int, int]]:
  """Parse chapter ``ch`` and return ``({vn: formatted_md}, {redir_vn: canon_vn})``."""
  s, e = CHAPTER_BOUNDS[ch]
  if ch == 18:
    # Out-of-order pp. 784-785 (L17980..17993) precede pp. 786-787 (L17925..17979)
    seq = list(range(17980, 17994)) + list(range(17925, 17980)) + list(range(17994, e + 1))
  else:
    seq = list(range(s, e + 1))

  numbered_lines: List[Tuple[int, str]] = []
  for ln in seq:
    t = raw_lines[ln - 1]
    if ln == 14458 and ch == 11:
      t = t.split("।1 पूर्वाध्यायान्ते")[0] + "।"
    elif ln == 14458 and ch == 12:
      t = "1 पूर्वाध्यायान्ते ---"
    elif ln == 12858 and ch == 9:
      t = t.split("अथ दशमोऽध्यायः")[0]
    elif ln == 12858 and ch == 10:
      continue
    elif ln == 17284 and ch == 16:
      t = t.replace("अथ सप्तदशोऽध्यायः", "")
    elif ln == 17284 and ch == 17:
      continue
    elif ln == 17980 and ch == 18:
      t = t.replace("जो बारह दिन से अधिक", "")
    elif ln == 17979 and ch == 18:
      numbered_lines.append((ln, t))
      numbered_lines.append((17980, "जो बारह दिन से अधिक"))
      continue
    numbered_lines.append((ln, t))

  units = _load_chapter_units(ch)
  vn_to_u = {u.vn: idx for idx, u in enumerate(units)}
  sa_kg = _kgrams(" ".join(u.mula_text + " " + u.sa_text for u in units), k=5)
  mula_kg = _kgrams(" ".join(u.mula_text for u in units), k=5)

  pages = _lines_to_pages(numbered_lines)
  sa_p_to_u = _extract_zone1_para_to_unit(pages, units, sa_kg)
  stream_items, footnotes = _extract_zone2_streams(pages, sa_kg, ch=ch, mula_kg=mula_kg)

  if not stream_items:
    return {}, {}

  # Monotonic DP alignment of Stream A items -> units
  I, U = len(stream_items), len(units)
  u_kgs4 = [_kgrams((u.mula_text + " " + u.sa_text), k=4) for u in units]
  scores = np.zeros((I, U), dtype=np.float64)
  for i, it in enumerate(stream_items):
    ikg = _kgrams(it.text, k=4)
    d = max(1, len(ikg))
    for u in range(U):
      scores[i, u] = len(ikg & u_kgs4[u]) / d
    if it.kind == "MULA_HI" and it.v_num is not None:
      tgt_vn = _map_mula_v_to_target_vn(ch, it.v_num)
      if tgt_vn in vn_to_u:
        scores[i, :] -= 5.0
        scores[i, vn_to_u[tgt_vn]] += 10.0
    elif it.p_num is not None and it.p_num in sa_p_to_u:
      scores[i, sa_p_to_u[it.p_num]] += 2.5

  # Enforce hard MULA_HI anchor bounds so paragraphs before MULA_HI(V) don't jump past V,
  # and paragraphs after MULA_HI(V) don't stay behind V unless lead-in to V+1
  dp = np.full((I, U), -1e9, dtype=np.float64)
  ptr = np.zeros((I, U), dtype=np.int32)
  dp[0] = scores[0]
  for i in range(1, I):
    for u in range(U):
      best_prev = -1e9
      best_k = 0
      for k in range(u + 1):
        # Small gentle penalty for skipping multiple units in a single jump so 0/_index isn't skipped
        val = dp[i - 1, k] - 0.02 * max(0, (u - k) - 1)
        if val > best_prev:
          best_prev = val
          best_k = k
      dp[i, u] = best_prev + scores[i, u]
      ptr[i, u] = best_k

  u_cur = int(np.argmax(dp[I - 1]))
  item_u = [0] * I
  for i in range(I - 1, -1, -1):
    item_u[i] = u_cur
    u_cur = int(ptr[i, u_cur])

  # Attach Vimarśa footnotes to exact unit_idx
  page_items: Dict[int, List[int]] = {}
  for i, it in enumerate(stream_items):
    page_items.setdefault(it.page_idx, []).append(i)

  fn_u: List[Optional[int]] = [None] * len(footnotes)
  for fi, (pg_idx, fn_num, _) in enumerate(footnotes):
    cand_indices = page_items.get(pg_idx, []) + page_items.get(pg_idx - 1, [])
    pat = re.compile(rf"(?<!\d){fn_num}(?!\d)")
    matched_u = None
    for idx_i in cand_indices:
      if pat.search(stream_items[idx_i].text):
        matched_u = item_u[idx_i]
        break
    fn_u[fi] = matched_u

  # Interpolate unmatched footnotes monotonically within page item bounds
  for fi, (pg_idx, fn_num, fn_txt) in enumerate(footnotes):
    if fn_u[fi] is not None:
      continue
    lo = 0
    for k in range(fi - 1, -1, -1):
      if fn_u[k] is not None:
        lo = fn_u[k]
        break
    hi = U - 1
    for k in range(fi + 1, len(footnotes)):
      if fn_u[k] is not None:
        hi = fn_u[k]
        break
    pg_us = [item_u[idx_i] for idx_i in page_items.get(pg_idx, []) if lo <= item_u[idx_i] <= hi]
    if pg_us:
      # Best k-gram match among items on same page
      fkg = _kgrams(fn_txt, k=4)
      best_u = pg_us[0]
      best_ov = -1.0
      for idx_i in page_items.get(pg_idx, []):
        u = item_u[idx_i]
        if not (lo <= u <= hi):
          continue
        ikg = _kgrams(stream_items[idx_i].text, k=4)
        ov = len(fkg & ikg) / max(1, len(fkg))
        if ov > best_ov:
          best_ov = ov
          best_u = u
      fn_u[fi] = best_u
    else:
      fn_u[fi] = lo

  # Group output by target vn
  by_vn_prose: Dict[int, List[str]] = {}
  for i, it in enumerate(stream_items):
    vn = units[item_u[i]].vn
    if it.kind == "MULA_HI":
      by_vn_prose.setdefault(vn, []).append(_format_mula_hi(it.text))
    else:
      c = clean_hindi_prose(it.text)
      if c:
        if it.p_num is not None:
          c = f"**{it.p_num}.** {c}"
        by_vn_prose.setdefault(vn, []).append(c)

  by_vn_fns: Dict[int, List[str]] = {}
  for fi, (_, fn_num, fn_txt) in enumerate(footnotes):
    vn = units[fn_u[fi]].vn
    c = clean_hindi_prose(fn_txt)
    if c:
      by_vn_fns.setdefault(vn, []).append(f"**{fn_num}.** {c}")

  out_md: Dict[int, str] = {}
  all_vns = sorted(set(by_vn_prose) | set(by_vn_fns))
  for vn in all_vns:
    parts = by_vn_prose.get(vn, [])
    if parts:
      parts, _ = bs.rejoin_mid_sentence_paragraphs(parts)
    fns = by_vn_fns.get(vn, [])
    body_blocks = list(parts)
    if fns:
      body_blocks.append("**विमर्शः —**\n\n" + "\n\n".join(fns))
    if body_blocks:
      out_md[vn] = "\n\n".join(body_blocks)

  redirects = {
    v_sib: v_can
    for (c, v_sib), v_can in GROUPED_REDIRECTS.items()
    if c == ch and v_can in out_md
  }
  for it in stream_items:
    if it.kind == "MULA_HI" and it.v_num is not None and it.v_end is not None and it.v_end > it.v_num:
      canon_vn = _map_mula_v_to_target_vn(ch, it.v_num)
      if canon_vn in out_md:
        for v_sub in range(it.v_num + 1, it.v_end + 1):
          sib_vn = v_sub + 1 if ch == 13 else v_sub
          if sib_vn not in out_md and sib_vn not in redirects and sib_vn != canon_vn:
            redirects[sib_vn] = canon_vn
  return out_md, redirects


# --- Idempotent insertion (0-byte mutation of pre-existing blocks) ---

def _remove_existing_agrawal_blocks(raw: str) -> str:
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


def _insert_block(
  container_raw: str,
  title: str,
  body_md: str,
  *,
  after_patterns: Sequence[str] = (),
  prefer_end: bool = True,
) -> str:
  cleaned = _remove_existing_agrawal_blocks(container_raw)
  if not body_md.strip():
    return cleaned
  blocks = details_common.parse_details(cleaned)
  tippani_idx = next(
    (i for i, b in enumerate(blocks) if b.title.startswith("विश्वास-टिप्पनी")), len(blocks)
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


def _insert_into_madhu_block(madhu_raw: str, title: str, body_md: str) -> str:
  blocks = details_common.parse_details(madhu_raw)
  assert len(blocks) == 1 and "मधुसूदन-सरस्वती" in blocks[0].title
  mb = blocks[0]
  # Check if मधुसूदन-सरस्वती contains सर्वाष् टीकाः
  inner_blks = details_common.parse_details(mb.body_raw)
  st_blks = [b for b in inner_blks if b.title == "सर्वाष् टीकाः"]
  if st_blks:
    st = st_blks[-1]
    st_raw = mb.body_raw[st.start : st.end]
    new_st_inner = _insert_block(st.body_raw, title, body_md)
    # Preserve exact leading whitespace of st.body_raw
    if not new_st_inner.startswith("\n"):
      new_st_inner = "\n\n" + new_st_inner
    new_st = st_raw[: st.body_start] + new_st_inner.rstrip("\n") + "\n" + st_raw[st.close_start :]
    new_mb_body = mb.body_raw[: st.start] + new_st + mb.body_raw[st.end :]
    return madhu_raw[: mb.body_start] + new_mb_body + madhu_raw[mb.close_start :]
  else:
    new_mb_body = _insert_block(mb.body_raw, title, body_md)
    if not new_mb_body.startswith("\n"):
      new_mb_body = "\n\n" + new_mb_body
    return madhu_raw[: mb.body_start] + new_mb_body.rstrip("\n") + "\n" + madhu_raw[mb.close_start :]


def _apply_to_file_body(
  body: str,
  md_content: str,
  *,
  title: str = TITLE_BASE,
  fallback_title: Optional[str] = None,
  is_chapter_index: bool = False,
) -> str:
  top_blocks = details_common.parse_details(body)
  # Locate मधुसूदन-सरस्वती block (either at top-level or inside top-level सर्वाष् टीकाः)
  madhu_top = [b for b in top_blocks if "मधुसूदन-सरस्वती" in b.title]
  if madhu_top:
    mb = madhu_top[0]
    is_redir = ("दृश्य" in mb.body and len(mb.body.strip()) < 100)
    if not is_redir:
      raw_mb = body[mb.start : mb.end]
      new_mb = _insert_into_madhu_block(raw_mb, title, md_content)
      out = body[: mb.start] + new_mb + body[mb.end :]
      return _remove_existing_agrawal_blocks(out)
    else:
      # Redirect मधुसूदन-सरस्वती: insert at top-level right after मधुसूदन-सरस्वती (before विश्वास-टिप्पनी)
      return _insert_block(body, title, md_content, after_patterns=(r"^मधुसूदन-सरस्वती$",))

  if len(top_blocks) == 1 and top_blocks[0].title == "सर्वाष् टीकाः":
    st = top_blocks[0]
    inner = details_common.parse_details(st.body_raw)
    madhu_in = [b for b in inner if "मधुसूदन-सरस्वती" in b.title]
    if madhu_in:
      mb = madhu_in[0]
      is_redir = ("दृश्य" in mb.body and len(mb.body.strip()) < 100)
      if not is_redir:
        raw_mb = st.body_raw[mb.start : mb.end]
        new_mb = _insert_into_madhu_block(raw_mb, title, md_content)
        new_st_body = _remove_existing_agrawal_blocks(
          st.body_raw[: mb.start] + new_mb + st.body_raw[mb.end :]
        )
        new_st = body[st.start : st.body_start] + "\n\n" + new_st_body.strip("\n") + "\n" + body[st.close_start : st.end]
        out = body[: st.start] + new_st + body[st.end :]
        return _remove_existing_agrawal_blocks(out)

  # मधुसूदन-सरस्वती is absent (e.g. root _index.md, 01/47, 13/35): insert at top level (before विश्वास-टिप्पनी)
  use_title = fallback_title or title
  return _insert_block(
    body,
    use_title,
    md_content,
    after_patterns=(r"^मधुसूदन-सरस्वती", r"^शङ्करः$", r"^सर्वाष् टीकाः$"),
  )


def _split_fm(txt: str) -> Tuple[str, str]:
  m = re.match(r"\A(\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$))", txt, flags=re.S)
  fm = m.group(1) if m else ""
  return fm, txt[len(fm) :]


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
  root_idx = STATIC_ROOT / "_index.md"
  root_md = parse_frontmatter_and_upodghata(raw_lines)
  orig_root = root_idx.read_text(encoding="utf-8")
  fm_r, body_r = _split_fm(orig_root)
  new_body_r = _apply_to_file_body(body_r, root_md, title=TITLE_ROOT)
  new_root = fm_r + new_body_r
  assert details_common.has_balanced_details(new_root), f"Unbalanced details in {root_idx}"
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
    out_md, redirects = parse_chapter(ch, raw_lines)
    direct_cnt = 0
    redir_cnt = 0
    bytes_added = 0

    # Chapter _index.md
    idx_p = cdir / "_index.md"
    idx_bytes = 0
    if idx_p.exists() and 0 in out_md:
      orig_i = idx_p.read_text(encoding="utf-8")
      fm_i, body_i = _split_fm(orig_i)
      new_body_i = _apply_to_file_body(
        body_i,
        out_md[0],
        title=TITLE_BASE,
        fallback_title=TITLE_AVATARIKA,
        is_chapter_index=True,
      )
      new_i = fm_i + new_body_i
      assert details_common.has_balanced_details(new_i), f"Unbalanced details in {idx_p}"
      idx_bytes = len(out_md[0].encode("utf-8"))
      bytes_added += idx_bytes
      if new_i != orig_i:
        changed_files.append(str(idx_p))
        if not dry_run:
          idx_p.write_text(new_i, encoding="utf-8")

    # Verse files
    for fp in sorted(cdir.iterdir()):
      if not fp.is_file() or fp.name == "_index.md" or not re.match(r"^\d{2}_", fp.name):
        continue
      vn = int(fp.name[:2])
      if vn in out_md:
        content_md = out_md[vn]
        direct_cnt += 1
        bytes_added += len(content_md.encode("utf-8"))
      elif vn in redirects:
        tgt_deva = _deva_num(redirects[vn])
        content_md = f"[[{tgt_deva}-तमस्य व्याख्या दृश्या।]]"
        redir_cnt += 1
      else:
        content_md = ""

      orig_v = fp.read_text(encoding="utf-8")
      fm_v, body_v = _split_fm(orig_v)
      new_body_v = _apply_to_file_body(body_v, content_md, title=TITLE_BASE)
      new_v = fm_v + new_body_v
      assert details_common.has_balanced_details(new_v), f"Unbalanced details in {fp}"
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
    })

  prefill_updated = 0
  if not dry_run and refresh_prefills and changed_files:
    from doc_curation.md.content_processor import include

    changed_hosts: Set[str] = set()
    for hf in sorted(HOST_DIR.rglob("*.md")):
      orig_h = hf.read_text(encoding="utf-8")
      new_h, n_upd = include.surgical_prefill_content(
        orig_h,
        str(hf),
        url_filter=r"/shankaraH/",
        hugo_base_dir=HUGO_BASE_DIR,
      )
      if n_upd > 0 and new_h != orig_h:
        hf.write_text(new_h, encoding="utf-8")
        prefill_updated += 1
        changed_hosts.add(str(hf))

  return {
    "root_bytes": len(root_md.encode("utf-8")),
    "changed_files": len(changed_files),
    "prefill_updated": prefill_updated,
    "per_ch_stats": per_ch_stats,
  }


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--apply", action="store_true", help="Write changes (default is dry-run).")
  ap.add_argument("--no-prefill", action="store_true", help="Skip refreshing shankaraH prefills in host files.")
  ap.add_argument("--verbose", action="store_true")
  args = ap.parse_args()
  res = run_interleave(
    dry_run=not args.apply,
    refresh_prefills=not args.no_prefill,
    verbose=args.verbose,
  )
  print(
    f"Madhusudana Hindi interleave (dry_run={not args.apply}): "
    f"root_bytes={res['root_bytes']}, changed_files={res['changed_files']}, "
    f"prefill_updated={res['prefill_updated']}"
  )
  for st in res["per_ch_stats"]:
    print(
      f"  Ch {st['ch']:02d}: direct={st['direct']:2d}, redir={st['redir']:2d}, "
      f"total={st['total']:2d}, idx_bytes={st['idx_bytes']:5d}, bytes={st['bytes']:7d}"
    )


if __name__ == "__main__":
  main()
