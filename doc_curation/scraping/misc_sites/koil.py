import hashlib
import logging
import os.path
import pathlib
import re
import time
from concurrent.futures import ThreadPoolExecutor
from typing import Dict, List, Optional, Tuple
from urllib.parse import urljoin

import regex
from bs4 import BeautifulSoup
from indic_transliteration import sanscript

from curation_utils import scraping
from doc_curation.ebook.pandoc_helper import get_md_with_pandoc
from md_curation import content_processor
from md_curation.file import MdFile
from md_curation.library import arrangement

# Base settings
BASE_URL = "https://divyaprabandham.koyil.org/"

# Pure helpers ported to Rust (`doc_curation._core`); Python keeps glue/fallback.
try:
  from doc_curation._core import (
    koil_unwrap_koyil_links_and_fake_newlines as _unwrap_koyil_links_and_fake_newlines,
    koil_clean_koyil_markdown as _clean_koyil_markdown,
    koil_strip_nav_bullets_from_centum_or_decad as _strip_nav_bullets_from_centum_or_decad,
  )
except Exception:
  _unwrap_koyil_links_and_fake_newlines = _clean_koyil_markdown = _strip_nav_bullets_from_centum_or_decad = None


_ORD_MAP = {
  "first": 1, "second": 2, "third": 3, "fourth": 4, "fifth": 5,
  "sixth": 6, "seventh": 7, "eighth": 8, "ninth": 9, "tenth": 10,
}

SIMPLE_PASURAM_ORD_PATS: Dict[str, List[str]] = {
  "en": [
    r"First\s+pAs[ur]{2}am", r"Second\s+pAs[ur]{2}am", r"Third\s+pAs[ur]{2}am",
    r"Fourth\s+pAs[ur]{2}am", r"Fifth\s+pAs[ur]{2}am", r"Sixth\s+pAs[ur]{2}am",
    r"Seventh\s+pAs[ur]{2}am", r"Eighth\s+pAs[ur]{2}am", r"Ninth\s+pAs[ur]{2}am",
    r"Tenth\s+pAs[ur]{2}am", r"Eleventh\s+pAs[ur]{2}am",
  ],
  "ta": [
    r"முதல்\s+பாசுரம்", r"இரண்டாம்\s+பாசுரம்", r"மூன்றாம்\s+பாசுரம்",
    r"நான்காம்\s+பாசுரம்", r"ஐந்தாம்\s+பாசுரம்", r"ஆறாம்\s+பாசுரம்",
    r"ஏழாம்\s+பாசுரம்", r"எட்டாம்\s+பாசுரம்", r"ஒன்பதாம்\s+பாசுரம்",
    r"பத்தாம்\s+பாசுரம்", r"பதினொன்றாம்\s+பாசுரம்",
  ],
  "hi": [
    r"(?:पहला|प्रथम)\s*पा[सश]ुर[मं]्?",
    r"(?:दूसरा|द्वितीय)\s*पा[सश]ुर[मं]्?",
    r"(?:तीसरा|तीसरे|तृतीय)\s*पा[सश]ुरा?[मं]्?",
    r"(?:चौथा|चौथे|चतुर्थ)\s*पा[सश]ुर[मं]्?",
    r"(?:पा(?:ँ|ं)?चव(?:ा|ाँ|ां|ें|े)|पञ्चम|पंचम)\s*पा[सश]ुर[मं]्?",
    r"(?:छ(?:ट|ठ)(?:व(?:ा|ाँ|ां|ें|े)|ा|े)?|षष्ठ|षष्ट)\s*पा[सश]ुर[मं]्?",
    r"(?:सातव(?:ा|ाँ|ां|ें|े)|सप्तम)\s*पा[सश]ुर[मं]्?",
    r"(?:आठव(?:ा|ाँ|ां|ें|े)|अष्टम)\s*पा[सश]ुर[मं]्?",
    r"(?:न(?:ौ|ो|व)?व?(?:ा|ाँ|ां|ें|े|ीं)?|नवम)\s*पा[सश]ुर[मं]्?",
    r"(?:दसव(?:ा|ाँ|ां|ें|े)|दशम)\s*पा[सश]ुर[मं]्?",
    r"(?:ग्यारहव(?:ी|ीं|ा|ाँ|ां|ें|े)|एकादश(?:\s*\([^\)]+\))?)\s*पा[सश]ुर[मं]्?",
  ],
  "kn": [
    r"(?:೧\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೧|ಮೊದಲನೆಯ\s+ಪಾಸುರಮ್|1\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*1(?!\d))",
    r"(?:೨\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಪಾಸುರಮ್\s*[–-]?\s*೨|ಪಾಸುರಮ್\s*[–-]?\s*೨|ಎರಡನೆಯ\s+ಪಾಸುರಮ್|2\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*2(?!\d))",
    r"(?:೩\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೩|ಮೂರನೆಯ\s+ಪಾಸುರಮ್|3\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*3(?!\d))",
    r"(?:೪\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೪|ನಾಲ್ಕನೆಯ\s+ಪಾಸುರಮ್|4\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*4(?!\d))",
    r"(?:೫\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೫|ಐದನೆಯ\s+ಪಾಸುರಮ್|5\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*5(?!\d))",
    r"(?:೬\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೬|ಆರನೆಯ\s+ಪಾಸುರಮ್|6\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*6(?!\d))",
    r"(?:೭\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*[೭୭]|ಏಳನೆಯ\s+ಪಾಸುರಮ್|7\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*7(?!\d))",
    r"(?:೮\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೮|ಎಂಟನೆಯ\s+ಪಾಸುರಮ್|8\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*8(?!\d))",
    r"(?:೯\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೯|ಒಂ?[ಬಭ]ತ್ತನೆಯ\s+ಪಾಸುರಮ್|9\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*9(?!\d))",
    r"(?:೧೦\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೧೦|ಹತ್ತನೆಯ\s+ಪಾಸುರಮ್|10\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*10(?!\d))",
    r"(?:೧೧\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*೧೧|ಹನ್ನೊಂದನೆಯ\s+ಪಾಸುರಮ್|11\s*[.\-–]\s*ಪಾಸುರಮ್|ಪಾಸುರಮ್\s*[–-]?\s*11(?!\d))",
  ],
  "te": [
    r"మొ[దడ]టి\s+పాశురము", r"రెండవ\s+పాశురము", r"మూడవ\s+పాశురము",
    r"(?:నాలు|నాల్)గవ\s+పాశురము", r"ఐదవ\s+పాశురము", r"ఆరవ\s+పాశురము",
    r"ఏడవ\s+పాశురము", r"ఎనిమిదవ\s+పాశురము", r"తొమ్మిదవ\s+పాశురము",
    r"పదవ\s+పాశురము", r"పదకొండవ\s+పాశురము",
  ],
}


def fetch_cached(
  url: str,
  cache_dir: Optional[pathlib.Path] = None,
  session=None,
  max_retries: int = 5,
  sleep_s: float = 0.1,
) -> str:
  """Fetch a koyil.org page with optional disk caching and exponential backoff."""
  import requests

  if cache_dir is not None:
    cache_dir.mkdir(parents=True, exist_ok=True)
    key = hashlib.sha256(url.encode("utf-8")).hexdigest()[:24] + ".html"
    fp = cache_dir / key
    if fp.exists():
      return fp.read_text(encoding="utf-8")
  else:
    fp = None

  sess = session or requests.Session()
  if "User-Agent" not in sess.headers:
    sess.headers["User-Agent"] = "Mozilla/5.0 (compatible; doc_curation/1.0)"
  for attempt in range(max_retries):
    try:
      r = sess.get(url, timeout=30)
      if r.status_code == 200:
        if fp is not None:
          fp.write_text(r.text, encoding="utf-8")
        if sleep_s:
          time.sleep(sleep_s)
        return r.text
    except Exception:
      pass
    time.sleep(1.5 * (attempt + 1))
  raise RuntimeError(f"Failed to fetch {url} after {max_retries} attempts")


_KOYIL_FOOTER_START_RE = re.compile(
  r"^(?:In the next article|We shall (?:next consider|move on to)|adiy[eE]n\s+(?:sarathy|ramanuja|krishNa)|अडिये[न्ऩ]्\s+[^\n]*रामा[नऩ]ुज|"
  r"அடியேன்|ಅಡಿಯೇನ್|అడియేన్|वलैत्तळम्\s*[–-]\s*<?https?://|(?:मूल|मूलमु|स्रोत|आधार|Source)\s*[-–:]\s*<?https?://|"
  r"पॊंदुपरिचिन\s+स्थानमु|आर्कैव्\s+माडलागिदॆ|"
  r"archived in |pramEyam \(goal\)|प्रमेय[मं]ु?\s*\()",
  re.I,
)


def unwrap_koyil_links_and_fake_newlines(text: str) -> str:
  """Remove ``.koyil.org`` links, decorative images, transliterated footers, and Pandoc soft-wrap (fake) newlines."""
  if _unwrap_koyil_links_and_fake_newlines is not None:
    return _unwrap_koyil_links_and_fake_newlines(text)
  # 1. Drop image-wrapped or bare koyil/blogspot banner images (including inline ones glued to captions)
  text = re.sub(r"\[!\[[^\]]*\]\([^)\n]+\)\]\([^)\n]+\)\s*", "", text)
  text = re.sub(r"!\[[^\]]*\]\([^)\n]+\)\s*", "", text)

  # 2. Unwrap [text](https?://...koyil.org...) links (including scheme-less & multi-line wraps)
  koyil_link_pat = re.compile(r"\[([^\[\]]+)\]\((?:https?:/+)?[^()\s]*koyil\.org[^()]*\)")
  while koyil_link_pat.search(text):
    text = koyil_link_pat.sub(lambda m: re.sub(r"\s*\n\s*", " ", m.group(1)), text)

  # Drop bare angle-bracketed or standalone koyil.org URLs (e.g. "<https://acharyas.koyil.org/...>")
  # Note: run footer check BEFORE stripping bare URLs so "मूल- <https://...koyil.org>" matches _KOYIL_FOOTER_START_RE!
  raw_lines = text.splitlines()
  trimmed: List[str] = []
  for idx_ln, ln in enumerate(raw_lines):
    if _KOYIL_FOOTER_START_RE.match(ln.strip()):
      # Only break if this signature/footer is at the end (not a mid-page signature before *****)
      tail_w = "\n".join(raw_lines[idx_ln + 1:idx_ln + 8])
      if not tail_w.strip() or re.search(r"koyil\.org|archived in|pramEyam|वलैत्तळम्|प्रमेय|வலைத்தளம்|ப்ரமேயம்|ಪ್ರಮೇಯ|ప్రమేయ", tail_w, re.I) or re.match(r"^(?:In the next article|We shall )", ln.strip(), re.I):
        break
      continue
    trimmed.append(ln)

  text = re.sub(r"\s*<?(?:https?:/+)?[^\s>()\[\]]*koyil\.org[^\s>()\[\]]*>?", "", "\n".join(trimmed))

  # Clean split bold spans like "**Highlights from ****piLLAn****‘s**" or stray "**  **"
  text = re.sub(r"\*\*(\s*)\*\*", r"\1", text)

  # 3. Clean trailing spaces inside bold headings like "**Highlights ...  **"
  text = re.sub(r"(?m)^(\*\*[^*\n]+?)\s+(\*\*)\s*$", r"\1\2", text)

  # 4. Unwrap fake newlines inside paragraphs and indented bullet continuations
  out: List[str] = []
  block_start_re = re.compile(r"^\s*(?:#{1,6}\s|[-*+]\s|\d+[.)]\s|>\s|</?details\b|---+$|\*\*\*+$)")
  bold_line_re = re.compile(r"^\*\*[^\n]+\*\*\s*$")

  for ln in text.splitlines():
    if not out:
      out.append(ln)
      continue
    prev = out[-1]
    if not ln.strip() or not prev.strip():
      out.append(ln)
      continue
    if prev.endswith("  "):
      out.append(ln)
      continue
    if block_start_re.match(ln) or bold_line_re.match(ln.strip()) or bold_line_re.match(prev.strip()):
      out.append(ln)
      continue
    out[-1] = prev.rstrip() + " " + ln.lstrip()

  res = "\n".join(out).strip()
  return re.sub(r"\n{3,}", "\n\n", res)


def clean_koyil_markdown(md: str, convert_headings_to_bold: bool = True) -> str:
  """Strip koyil.org WordPress boilerplate (invocation, breadcrumbs, Listen, footer) and optionally bold headings."""
  if _clean_koyil_markdown is not None:
    return _clean_koyil_markdown(md, convert_headings_to_bold)
  lines = md.splitlines()
  out: List[str] = []
  for idx, ln in enumerate(lines):
    s = ln.strip()
    if re.match(r"^(?:SrI:|srI:|श्री:|ஸ்ரீ:|ಶ್ರೀ:|శ్రీ:)\s*(?:SrImathE|srImathE|श्रीमते|ஸ்ரீமதே|ಶ್ರೀಮತೇ|శ్రీమతే|$)", s, re.I):
      continue
    if re.match(r"^(?:srImathE|SrImathE|srImadh|SrImadh)\s+", s, re.I) and "nama:" in s.lower():
      continue
    if s in {"Previous", "Next", "Full Series", "iraNdAm Ayiram", "mudhalAyiram", "periyAzhwAr thirumozhi"}:
      continue
    if s.startswith((
      "[Full series]", "[kOyil thiruvA", "[कोयिल तिरुवाय्",
      "[கோயில் திருவாய்", "[ಕೋಯಿಲ್", "[కోయిల్",
      "[\\<\\<", "[<<", "[Previous Article]", "[Next Article]", "[Audio]", "[Previous]", "[Next]",
    )):
      continue
    if re.match(r"^#{1,4}\s+\[Listen\]", s) or re.match(r"^\[Listen\]\(http", s):
      continue
    if re.match(r"^#*\s*\[?\s*(?:<<|\<\<|\\<\\<)\s*[\d.]+\s*[–-]", s):
      continue
    if re.match(r"^(?:In the next article|We shall (?:next consider|move on to))\b", s, re.I):
      break
    if re.match(r"^(?:adiy[eE]n\s+(?:sarathy|krishNa|rAmAnuja|ramanuja)|अडियेन्|அடியேன்|ಅಡಿಯೇನ್|అడియేన్)\b", s, re.I):
      tail_window = "\n".join(lines[idx + 1:idx + 8])
      if not tail_window.strip() or re.search(r"koyil\.org|archived in|pramEyam|वलैत्तळम्|प्रमेय|வலைத்தளம்|ப்ரமேயம்|ಪ್ರಮೇಯ|ప్రమేయ", tail_window, re.I):
        break
      continue
    if s.startswith(("archived in ", "pramEyam (goal)", "Source: ", "periyAzhwAr thirumozhi", "[periyAzhwAr thirumozhi]", "[periya thirumozhi]")):
      if s.startswith("[periyAzhwAr thirumozhi]") or s.startswith("[periya thirumozhi]"):
        continue
      if s == "periyAzhwAr thirumozhi":
        continue
      break
    if re.match(r"^(?:https://divyaprabandham\.koyil\.org/|<https://divyaprabandham\.koyil\.org/|Source\s*[-–:])", s):
      continue
    if re.match(r"^\[?!\[[^\]]*\]\(https?://[^)]+\)(?:\]\([^)]+\))?$", s):
      continue
    if convert_headings_to_bold:
      m_h = re.match(r"^#{1,6}(?:\s+(.*))?$", s)
      if m_h:
        htxt = (m_h.group(1) or "").strip()
        if not htxt or htxt == "Listen":
          continue
        if not (htxt.startswith("**") and htxt.endswith("**")):
          htxt = f"**{htxt.strip('*')}**"
        out.append(htxt)
        continue
    out.append(ln)
  res = "\n".join(out).strip()
  return unwrap_koyil_links_and_fake_newlines(res)


def html_to_clean_koyil_md(html: str, convert_headings_to_bold: bool = True) -> str:
  """Convert a koyil.org article HTML string to cleaned Markdown (unwrapping wp-block-preformatted)."""
  soup = BeautifulSoup(html, "html.parser")
  ec = soup.select_one("div.inside-article .entry-content") or soup
  for pre in ec.find_all("pre"):
    pre.name = "p"
  md = get_md_with_pandoc(
    content_in=str(ec),
    source_format="html",
    pandoc_extra_args=["--markdown-headings=atx", "--wrap=none"],
  )
  return clean_koyil_markdown(md, convert_headings_to_bold=convert_headings_to_bold)


def split_pasuram_sections(html: str) -> Dict[str, str]:
  """Split a koyil.org pasuram page HTML into ``{intro, wbw, trans, comm}`` sections."""
  soup = BeautifulSoup(html, "html.parser")
  ec = soup.select_one("div.inside-article .entry-content") or soup
  for pre in ec.find_all("pre"):
    pre.name = "p"
  md_raw = get_md_with_pandoc(
    content_in=str(ec),
    source_format="html",
    pandoc_extra_args=["--markdown-headings=atx", "--wrap=none"],
  )
  sec_pat = re.compile(
    r"(?im)^(?:#{1,4}\s+\*{0,3}\s*|\*{2,3}\s*)(Introduction\s+(?:for|of)\s+this\s+pAsuram|Highlights\s+from\s+avathArikai[^\n*]*|avathArikai(?:\s*\([^\)]*\))?|pAsuram(?:\s+\d+)?|Word[-–\s]+by[-–\s]+Word(?:\s+meanings?)?|padha\s+padhArththam[^\n*]*|Simple\s+transa?lations?|vyAkyAnams?(?:\s*\([^\)]*\))?|Highlights\s+from\s+vyAkyAnam[^\n*]*|vyAkhyAnam(?:\s*\([^\)]*\))?)[^\n]*$"
  )
  ms = list(sec_pat.finditer(md_raw))
  sections = {"intro": "", "wbw": "", "trans": "", "comm": ""}
  for i, m in enumerate(ms):
    end = ms[i + 1].start() if i + 1 < len(ms) else len(md_raw)
    hdr = m.group(1).lower()
    chunk = clean_koyil_markdown(md_raw[m.end():end])
    if hdr.startswith(("introduction", "highlights from avatharikai", "avatharikai")):
      # For periyAzhwAr / thirumAlai, avathArikai can be followed directly by the Tamil pAsuram without a pAsuram heading
      if hdr.startswith("avatharikai"):
        chunk = re.sub(r"(?:^|\n+)(?:\*[^\n*]+\*(?:  )?\n?){2,6}\s*$", "", chunk).strip()
        chunk = re.sub(r"(?:^|\n+)(?:[\u0b80-\u0bff][^\n]+\n?){2,6}\s*$", "", chunk).strip()
      stripped_lines = [
        ln.strip() for ln in chunk.splitlines()
        if ln.strip() and not ln.strip().startswith(("**Highlights", "No specific introduction", "See ["))
      ]
      if stripped_lines:
        sections["intro"] = chunk
    elif hdr.startswith("pasuram"):
      continue
    elif hdr.startswith(("word", "padha")):
      m_tr = re.search(r"(?im)^\*\*Simple\s+transa?lation[^\n]*\*\*\s*\n", chunk)
      if m_tr:
        sections["wbw"] = chunk[:m_tr.start()].strip()
        sections["trans"] = chunk[m_tr.end():].strip()
      else:
        sections["wbw"] = chunk
    elif hdr.startswith("simple"):
      sections["trans"] = chunk
    elif hdr.startswith(("vyakyana", "vyakhyanam", "highlights from vyakyanam")):
      sections["comm"] = chunk
  if not sections["comm"]:
    m_cont = re.search(r"(?im)^#{1,4}\s*\*{0,2}Highlights from [^\n]*(?:Continuation|vyAkyAnam)[^\n]*$", md_raw)
    if m_cont:
      sections["comm"] = clean_koyil_markdown(md_raw[m_cont.start():])
  return sections


def split_simple_decade_page(html: str, lang: str) -> Tuple[str, Dict[int, str]]:
  """Split a koyil.org ``Simple explanation`` decade page into ``(intro, {1..N: text})``."""
  if lang not in SIMPLE_PASURAM_ORD_PATS:
    raise ValueError(f"Unsupported simple language: {lang}")
  md = html_to_clean_koyil_md(html)
  pats = SIMPLE_PASURAM_ORD_PATS[lang]
  pos = 0
  starts: List[int] = []
  for vi, pat in enumerate(pats, 1):
    m = re.search(rf"(?im)^\s*[*_]*\s*(?:{pat})", md[pos:])
    if not m:
      raise ValueError(f"Failed simple split lang={lang} v={vi}")
    starts.append(pos + m.start())
    pos += m.end()

  src_script = {"ta": sanscript.TAMIL, "kn": sanscript.KANNADA, "te": sanscript.TELUGU}.get(lang)
  intro = md[:starts[0]].strip()
  if intro and src_script is not None:
    intro = content_processor.transliterate(intro, source_script=src_script)

  verses: Dict[int, str] = {}
  for vi in range(len(starts)):
    st = starts[vi]
    en = starts[vi + 1] if vi + 1 < len(starts) else len(md)
    chunk = md[st:en].strip()
    if src_script is not None:
      chunk = content_processor.transliterate(chunk, source_script=src_script)
    verses[vi + 1] = chunk
  return intro, verses


def strip_nav_bullets_from_centum_or_decad(md: str) -> str:
  """Strip trailing centum/decad/pasuram bullet navigation links and audio/ebook lines."""
  if _strip_nav_bullets_from_centum_or_decad is not None:
    return _strip_nav_bullets_from_centum_or_decad(md)
  lines = md.splitlines()
  out: List[str] = []
  for i, ln in enumerate(lines):
    s = ln.strip()
    if s.startswith("- ") and ("divyaprabandham.koyil.org" in s or "e-book" in s.lower()):
      rest = [r.strip() for r in lines[i:] if r.strip()]
      if all(r.startswith(("- ", "(e-book", "[")) or "http" in r or r.endswith(")") for r in rest):
        break
    if re.match(r"^(?:Listen to|Audio:|e-book\s*[-–:])", s, re.I):
      continue
    out.append(ln)
  return "\n".join(out).strip()


def discover_koyil_prabandham_tree(
  index_url: str,
  cache_dir: Optional[pathlib.Path] = None,
  max_workers: int = 3,
) -> Dict:
  """Discover centums -> decades -> pasurams (+ simple multilingual index) from a koyil.org prabandham index."""
  def _links(url: str) -> List[Tuple[str, str]]:
    html = fetch_cached(url, cache_dir=cache_dir)
    soup = BeautifulSoup(html, "html.parser")
    ec = soup.select_one("div.inside-article .entry-content") or soup
    return [(a.get_text(" ", strip=True), urljoin(url, a["href"])) for a in ec.find_all("a", href=True)]

  idx_links = _links(index_url)
  centums: List[Tuple[int, str]] = []
  seen_c = set()
  for t, h in idx_links:
    m = re.search(r"\b(\d+)\s*(?:st|nd|rd|th)\s+centum\b", t, re.I)
    if m and "divyaprabandham.koyil.org" in h:
      c = int(m.group(1))
      if c not in seen_c:
        seen_c.add(c)
        centums.append((c, h))

  decades: Dict[Tuple[int, int], str] = {}
  for c, curl in centums:
    for t, h in _links(curl):
      if "divyaprabandham.koyil.org" not in h:
        continue
      m = re.search(r"\b(first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth)\s+decad\b", t, re.I)
      if m:
        decades[(c, _ORD_MAP[m.group(1).lower()])] = h
        continue
      m_cd = re.search(rf"\b{c}\.(\d+)\b", t)
      if m_cd:
        decades[(c, int(m_cd.group(1)))] = h

  with ThreadPoolExecutor(max_workers=max_workers) as ex:
    list(ex.map(lambda u: fetch_cached(u, cache_dir=cache_dir), decades.values()))

  pasurams: Dict[str, List[str]] = {}
  for (c, d), durl in sorted(decades.items()):
    for t, h in _links(durl):
      if "divyaprabandham.koyil.org" not in h or "audio" in h.lower():
        continue
      m = re.match(r"^pAsuram\s+(?:\d+\.\d+\.)?(\d+)(?:\b|[^\d]|$)", t.strip(), re.I)
      if m:
        pasurams[f"{c}.{d}.{int(m.group(1))}"] = [h]
      elif re.match(r"^Part\s+(\d+)$", t.strip(), re.I) and f"{c}-{d}-" in h:
        m_p = re.search(rf"{c}-{d}-(\d+)-", h)
        if m_p:
          pasurams.setdefault(f"{c}.{d}.{int(m_p.group(1))}", []).append(h)

  all_pas_urls = sorted({u for urls in pasurams.values() for u in urls})
  with ThreadPoolExecutor(max_workers=max_workers) as ex:
    list(ex.map(lambda u: fetch_cached(u, cache_dir=cache_dir), all_pas_urls))

  return {
    "index_url": index_url,
    "centums": centums,
    "decades": {f"{c}.{d}": u for (c, d), u in sorted(decades.items())},
    "pasurams": pasurams,
  }


def extract_main_content(url, source_script=sanscript.TAMIL):
  """Try to find the main article content"""
  (soup, _) = scraping.get_soup(url)
  if not soup:
    logging.info("Cannot continue - failed to load main page.")
    exit(1)
  main_div = soup.select_one("div.inside-article .entry-content")
  if not main_div:
    logging.warning(f"Could not locate main content area in {url}.")
    return "", "", soup
  for pre in main_div.find_all("pre"):
    pre.name = "p"

  title_div = soup.select_one("div.inside-article .entry-title")
  title = title_div.text
  if source_script is not None:
    title = content_processor.transliterate(text=title, source_script=source_script)

  html = str(main_div)
  md = get_md_with_pandoc(content_in=html, source_format="html")
  if source_script is not None:
    md = content_processor.transliterate(text=md, source_script=source_script)
    md = regex.sub(r"\nअडिये.् [^\n]+\n+[^\n]+https://.+", "", md.strip(), flags=regex.DOTALL)
  else:
    md = regex.sub(r"\n[^\n]+Dh?as\S+\n+archived[^\n]+https://.+", "", md.strip(), flags=regex.DOTALL | regex.IGNORECASE)
  return (md, title, soup)


def dump_text(index_url, dest_path, source_script=sanscript.TAMIL):
  logging.info(f"Scraping index from {index_url}")

  base_url = scraping.get_base_url(index_url)
  (md, title, soup) = extract_main_content(index_url, source_script=source_script)
  md = f"Source: [TW]({index_url})\n\n{md}"
  lang_code = os.path.basename(dest_path).split(".")[0]
  if lang_code in ["hi", "kn", "te", "en", "ta"]:
    title = lang_code

  main_div = soup.find("article") or \
            soup.find("div", class_=regex.compile(r"post-content|entry-content|content"))

  links = main_div.find_all("a", href=True)
  for link in links:
    link_url = link["href"]
    if link_url.endswith("/") and base_url in link_url:
      link_url = urljoin(index_url, link_url)
      (link_md, link_title, link_soup) = extract_main_content(url=link_url, source_script=source_script)
      md += f"\n\n# {link_title}\n{link_md}"

  md = md.replace("\n#", "\n##")
  md_file = MdFile(file_path=dest_path)
  md_file.dump_to_file(metadata={"title": title}, content=md, dry_run=False)
  arrangement.fix_index_files(os.path.dirname(os.path.dirname(dest_path)))
  logging.info("Done.")
