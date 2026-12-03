"""Reusable helpers for turning font-decoded Sanskrit PDFs into structured Markdown.

Built on top of :mod:`doc_curation.pdf.font_decoder`, this module extracts:
- Running header/footer filtering & printed folio number detection by ``y``-band.
- Sanskrit verse-line cleanup (missing spaces after visarga, trailing verse-number
  normalization, speaker/colophon detection, Markdown asterisk escaping).
- Monotonic chapter slicing (:class:`ChapterSpec`, :func:`split_lines_into_chapters`)
  with 100% line-coverage verification.
- Fast font/producer auditing (:func:`inspect_pdf_fonts`, :func:`scan_decodable_pdfs`)
  to find PDFs decodable without OCR via ``PdfFontExtractor`` (OpenType-PUA
  Devanagari like ``Sanskrit2003``, TAM Tamil like ``SaiIndira``, or ``e-Grantamil``).

All heavy PDF dependencies (``pymupdf``) are imported lazily inside functions.
"""

from __future__ import annotations

import logging
import os
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Dict, Iterable, List, Optional, Sequence, Tuple

from doc_curation.pdf.font_decoder import (
  APS_DV_FONT_FAMILIES,
  BALARAM_FONT_FAMILIES,
  CHANAKYA_FONT_FAMILIES,
  DV_TT_FONT_FAMILIES,
  ExtractedLine,
  INAI_FONT_FAMILIES,
  KRUTIDEV_FONT_FAMILIES,
  MYLAI_SRI_FONT_FAMILIES,
  PdfFontExtractor,
  SANSKRIT98_FONT_FAMILIES,
  SANSKRIT99_FONT_FAMILIES,
  SD_TT_FONT_FAMILIES,
  SHREE_DEV7_FONT_FAMILIES,
  TAM_FONT_FAMILIES,
  TRANSINDIC_FONT_FAMILIES,
  WALKMAN_CHANAKYA_FONT_FAMILIES,
  normalize_font_family,
  strip_subset_prefix,
)

logger = logging.getLogger(__name__)

DEVANAGARI_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")
ASCII_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")

# Known Sanskrit prefixes/stems where visarga remains attached inside compounds.
VISARGA_COMPOUND_PREFIXES: Tuple[str, ...] = (
  "दुः", "निः", "बहिः", "अन्तः", "पुनः", "चतुः", "स्वः", "प्रातः",
  "मनः", "तपः", "यशः", "शिरः", "उरः", "नभः", "तेजः", "रजः", "तमः",
  "अधः", "पुरः", "आविः", "प्रादुः", "हविः", "ज्योतिः", "आयुः", "चक्षुः",
  "वपुः", "धनुः", "सद्यः", "श्रेयः", "नमः", "वयः", "सरः", "पयः", "छन्दः",
)

# Font-family tokens that indicate OpenType-PUA or legacy Indic encoding
# handled directly by PdfFontExtractor without OCR.
DECODABLE_FONT_TOKENS: Tuple[str, ...] = (
  "sanskrit2003",
  "sanskrit 2003",
  "grantamil",
  *SANSKRIT98_FONT_FAMILIES,
  *SANSKRIT99_FONT_FAMILIES,
  *TAM_FONT_FAMILIES,
  *INAI_FONT_FAMILIES,
  *MYLAI_SRI_FONT_FAMILIES,
  *KRUTIDEV_FONT_FAMILIES,
  *DV_TT_FONT_FAMILIES,
  *SD_TT_FONT_FAMILIES,
  *SHREE_DEV7_FONT_FAMILIES,
  *APS_DV_FONT_FAMILIES,
  *CHANAKYA_FONT_FAMILIES,
  *WALKMAN_CHANAKYA_FONT_FAMILIES,
  *BALARAM_FONT_FAMILIES,
  *TRANSINDIC_FONT_FAMILIES,
)

_SPEAKER_RE = re.compile(r"(?:उवाच|ोवाच|ुवाच|ऊचुः|ऊचतुः)\s*[-–—:।]*$")
_COLOPHON_RE = re.compile(
  r"^(?:इति[\s\-।]|समाप्तो|द्वितीयपाद|\[\[द्वितीयपाद|सर्वं\s*श्रीकृष्णार्पणमस्तु)"
  r"|नाम\s*.*ध्यायः[\]\s।॥]*$"
)
_TRAILING_HALF_VERSE_RE = re.compile(
  r"([।॥]+)\s*([0-9०-९]+)\s*(?:[।.]\s*[5५]|1/2|½)\s*[।॥!]*\s*$"
)
_TRAILING_VERSE_NUM_RE = re.compile(r"([।॥]+)\s*!?\s*([0-9०-९]+)\s*[।॥!]*\s*$")
_TRAILING_BARE_NUM_RE = re.compile(r"(?<=\S)\s+([0-9०-९]{1,3})\s*$")
_TITLE_NUM_GUARD_KEYWORDS = ("अध्याय", "कथन", "आराधन", "निरूपण", "गमन", "पाद")


@dataclass(frozen=True)
class BodyLine:
  """A single extracted body line tagged with PDF page and printed folio number."""
  pdf_page: int
  printed_page: int
  line: ExtractedLine


@dataclass(frozen=True)
class ChapterSpec:
  """Specification for locating and naming a chapter/section start during splitting."""
  rel_path: str
  title: str
  start_pdf_page: int
  start_substr: str


@dataclass(frozen=True)
class PdfFontReport:
  """Summary of a PDF's fonts and whether it is decodable via :class:`PdfFontExtractor`."""
  pdf_path: str
  page_count: int
  producer: str
  creator: str
  all_fonts: Tuple[str, ...]
  decodable_fonts: Tuple[str, ...]
  has_pua_text: bool
  text_chars_sampled: int

  @property
  def is_decodable_without_ocr(self) -> bool:
    return bool(self.decodable_fonts) or (self.has_pua_text and self.text_chars_sampled > 50)


def inspect_pdf_fonts(
  pdf_path: str,
  sample_pages: int = 12,
  sample_page_indices: Optional[Sequence[int]] = None,
) -> PdfFontReport:
  """Inspect a PDF's embedded font families, producer, and PUA presence."""
  import pymupdf

  with pymupdf.open(str(pdf_path)) as doc:
    n_pages = len(doc)
    meta = doc.metadata or {}
    producer = str(meta.get("producer") or "")
    creator = str(meta.get("creator") or "")

    if sample_page_indices is not None:
      idxs = [i for i in sample_page_indices if 0 <= i < n_pages]
    elif n_pages <= sample_pages:
      idxs = list(range(n_pages))
    else:
      # Sample front, middle, and late pages so body fonts are always seen.
      step = max(1, n_pages // sample_pages)
      idxs = sorted({0, 1, 2, *range(0, n_pages, step), n_pages - 1})[:sample_pages + 4]

    fonts = set()
    has_pua = False
    chars = 0
    for i in idxs:
      page = doc[i]
      for f in page.get_fonts():
        fonts.add(strip_subset_prefix(f[3]))
      txt = page.get_text("text")
      chars += len(txt.strip())
      if not has_pua and any(0xE000 <= ord(c) <= 0xF8FF for c in txt):
        has_pua = True

  sorted_fonts = tuple(sorted(fonts))
  decodable = tuple(
    f for f in sorted_fonts
    if any(tok in normalize_font_family(f).lower() or tok in f.lower() for tok in DECODABLE_FONT_TOKENS)
  )
  return PdfFontReport(
    pdf_path=str(pdf_path),
    page_count=n_pages,
    producer=producer,
    creator=creator,
    all_fonts=sorted_fonts,
    decodable_fonts=decodable,
    has_pua_text=has_pua,
    text_chars_sampled=chars,
  )


def scan_decodable_pdfs(
  dir_path: str,
  *,
  max_file_size_mb: Optional[float] = 25.0,
  sample_pages: int = 8,
  skip_suffixes: Tuple[str, ...] = ("_tiny.pdf", "-double.pdf"),
) -> List[PdfFontReport]:
  """Recursively scan ``dir_path`` for PDFs decodable via :class:`PdfFontExtractor`.

  By default skips huge (>25 MiB) scanned PDFs so directories with thousands of
  image scans can be audited in seconds (set ``max_file_size_mb=None`` to scan all).
  """
  root = Path(dir_path)
  results: List[PdfFontReport] = []
  max_bytes = None if max_file_size_mb is None else int(max_file_size_mb * 1024 * 1024)
  for p in sorted(root.rglob("*.pdf")):
    if any(p.name.endswith(sfx) for sfx in skip_suffixes):
      continue
    if max_bytes is not None:
      try:
        if p.stat().st_size > max_bytes:
          continue
      except OSError:
        continue
    try:
      rep = inspect_pdf_fonts(str(p), sample_pages=sample_pages)
      if rep.is_decodable_without_ocr:
        results.append(rep)
    except Exception as exc:
      logger.debug("Skipping unreadable PDF %s: %s", p, exc)
  return results


def fix_missing_visarga_space(
  line: str,
  compound_prefixes: Sequence[str] = VISARGA_COMPOUND_PREFIXES,
) -> str:
  """Insert a space after visarga ``ः`` when immediately followed by a Devanagari letter
  and not part of a known visarga-retaining compound prefix (or inside ``[[...]]``)."""
  out: List[str] = []
  n = len(line)
  for i, ch in enumerate(line):
    out.append(ch)
    if ch == "ः" and i + 1 < n and ("\u0904" <= line[i + 1] <= "\u0939" or line[i + 1] == "ॐ"):
      before = line[: i + 1]
      if before.rfind("[[") > before.rfind("]]"):
        continue
      if any(before.endswith(pref) for pref in compound_prefixes):
        continue
      out.append(" ")
  return "".join(out)


def escape_markdown_asterisks(line: str) -> str:
  """Escape bare literal asterisks ``*`` (editor highlight markers) as ``\\*``."""
  if "*" not in line:
    return line
  return line.replace("*", r"\*")


def normalize_devanagari_verse_line(
  text: str,
  *,
  normalize_eyelash_ra: bool = True,
  escape_asterisks: bool = True,
  add_visarga_spaces: bool = True,
  normalize_verse_numbers: bool = True,
) -> Tuple[str, bool]:
  """Clean a raw extracted Sanskrit verse line.

  Returns ``(cleaned_line, is_numbered_verse_end)``.
  """
  s = re.sub(r"[ \t]+", " ", text.strip())
  if not s or s == "]" or re.fullmatch(r"\*{5,}", s):
    return "", False
  if normalize_eyelash_ra and "\u0931" in s:
    s = s.replace("\u0931", "र")
  if escape_asterisks:
    s = escape_markdown_asterisks(s)
  if add_visarga_spaces:
    s = fix_missing_visarga_space(s)
  if normalize_verse_numbers:
    m_half = _TRAILING_HALF_VERSE_RE.search(s)
    if m_half:
      num_deva = m_half.group(2).translate(ASCII_DIGITS).translate(DEVANAGARI_DIGITS)
      prefix = s[: m_half.start()].rstrip()
      return f"{prefix} ॥ {num_deva}½ ॥", True
    m = _TRAILING_VERSE_NUM_RE.search(s)
    if m:
      num_deva = m.group(2).translate(ASCII_DIGITS).translate(DEVANAGARI_DIGITS)
      prefix = s[: m.start()].rstrip()
      return f"{prefix} ॥ {num_deva} ॥", True
    m2 = _TRAILING_BARE_NUM_RE.search(s)
    if m2 and not any(k in s for k in _TITLE_NUM_GUARD_KEYWORDS):
      num_deva = m2.group(1).translate(ASCII_DIGITS).translate(DEVANAGARI_DIGITS)
      prefix = s[: m2.start()].rstrip().rstrip("।॥").rstrip()
      return f"{prefix} ॥ {num_deva} ॥", True
  return s, False


def is_speaker_line(line: str, max_len: int = 48) -> bool:
  """Return True if ``line`` is a short Sanskrit speaker label (e.g. ``श्रीनारायण उवाच-``)."""
  s = line.strip()
  return (
    len(s) < max_len
    and "।" not in s[:-1]
    and bool(_SPEAKER_RE.search(s))
  )


def is_colophon_line(line: str) -> bool:
  """Return True if ``line`` looks like a Sanskrit chapter/part colophon."""
  return bool(_COLOPHON_RE.search(line.strip()))


def extract_body_and_folio_lines(
  extractor: PdfFontExtractor,
  *,
  start_page: int = 1,
  end_page: Optional[int] = None,
  body_y_min: float = 65.0,
  body_y_max: float = 713.0,
  folio_offset: Optional[int] = None,
) -> List[BodyLine]:
  """Extract body lines within ``[body_y_min, body_y_max)`` with printed folio numbers.

  If ``folio_offset`` is ``None``, detects numeric folio numbers from the footer
  (``y0 >= body_y_max``) or header (``y0 < body_y_min``) and falls back to
  ``pdf_page`` when no printed folio number appears on a page.
  """
  pages = extractor.extract_pages(start_page=start_page, end_page=end_page)
  body_lines: List[BodyLine] = []
  for pdf_page, lines in pages:
    printed = None
    if folio_offset is not None:
      printed = pdf_page - folio_offset
    else:
      for ln in lines:
        y0 = ln.bbox[1]
        t = ln.text.strip()
        if (y0 >= body_y_max or y0 < body_y_min) and re.fullmatch(r"[0-9०-९]+", t):
          printed = int(t.translate(ASCII_DIGITS))
          break
      if printed is None:
        printed = pdf_page
    for ln in lines:
      if body_y_min <= ln.bbox[1] < body_y_max and ln.text.strip():
        body_lines.append(BodyLine(pdf_page=pdf_page, printed_page=printed, line=ln))
  return body_lines


def split_lines_into_chapters(
  body_lines: Sequence[BodyLine],
  chapters: Sequence[ChapterSpec],
) -> List[Tuple[ChapterSpec, List[BodyLine]]]:
  """Slice ``body_lines`` monotonically according to ``chapters``, preserving 100% of lines."""
  if not chapters:
    return []
  starts: List[int] = []
  cursor = 0
  for spec in chapters:
    found = None
    for i in range(cursor, len(body_lines)):
      bl = body_lines[i]
      if bl.pdf_page == spec.start_pdf_page and spec.start_substr in bl.line.text.strip():
        found = i
        break
      if bl.pdf_page > spec.start_pdf_page:
        break
    if found is None:
      raise ValueError(
        f"Chapter start not found for {spec.rel_path} on PDF p.{spec.start_pdf_page}: {spec.start_substr!r}"
      )
    starts.append(found)
    cursor = found + 1

  result: List[Tuple[ChapterSpec, List[BodyLine]]] = []
  for idx, spec in enumerate(chapters):
    s_i = starts[idx]
    e_i = starts[idx + 1] if idx + 1 < len(starts) else len(body_lines)
    result.append((spec, list(body_lines[s_i:e_i])))
  return result


def format_sanskrit_chapter_markdown(
  title: str,
  items: Sequence[BodyLine],
  *,
  line_normalizer: Optional[Callable[[str, int], Tuple[str, bool]]] = None,
) -> str:
  """Render a chapter's :class:`BodyLine` sequence into clean Markdown with ``[[Pnnn]]`` markers."""
  if not items:
    return f'+++\ntitle = "{title}"\n+++\n'

  norm_fn = line_normalizer or (lambda txt, _p: normalize_devanagari_verse_line(txt))
  out: List[str] = [
    "+++",
    f'title = "{title}"',
    "+++",
    "",
    f"[[P{items[0].printed_page}]]",
    "",
    f"## {title}",
    "",
  ]
  cur_printed = items[0].printed_page
  in_stanza = False

  for item in items:
    if item.printed_page != cur_printed:
      if in_stanza:
        out.append("")
        in_stanza = False
      out.append(f"[[P{item.printed_page}]]")
      out.append("")
      cur_printed = item.printed_page

    s, numbered = norm_fn(item.line.text, item.pdf_page)
    if not s:
      continue

    if is_speaker_line(s):
      if in_stanza:
        out.append("")
        in_stanza = False
      out.append(f"**{s}**")
      out.append("")
      continue

    if is_colophon_line(s):
      if in_stanza:
        out.append("")
        in_stanza = False
      out.append(f"{s}  ")
      continue

    if item.line.is_bold and len(s) >= 20:
      out.append(f"**{s}**  ")
    else:
      out.append(f"{s}  ")
    in_stanza = True
    if numbered:
      out.append("")
      in_stanza = False

  text = "\n".join(out)
  return re.sub(r"\n{3,}", "\n\n", text).rstrip() + "\n"


def detect_footnote_separator_y(
  page,
  *,
  left_margin: float,
  min_width: float = 100.0,
  max_height: float = 4.0,
  x_tolerance: float = 25.0,
  min_y: float = 150.0,
  bottom_margin: float = 60.0,
) -> Optional[float]:
  """Return the ``y`` coordinate of the horizontal footnote separator rule on a PyMuPDF page.

  Picks the lowest qualifying horizontal rule starting near ``left_margin`` so
  mid-page text underlines above the footnote block are ignored.
  """
  max_y = float(page.rect.height) - bottom_margin
  ys = sorted(
    float(dr["rect"].y0)
    for dr in page.get_drawings()
    if dr["rect"].width >= min_width
    and dr["rect"].height < max_height
    and dr["rect"].x0 <= left_margin + x_tolerance
    and min_y < dr["rect"].y0 < max_y
  )
  return ys[-1] if ys else None


def fix_devanagari_kerning_splits(text: str) -> str:
  """Fix known legacy-font kerning splits inside Devanāgarī words (e.g. ``DV-TT`` ``रू प`` -> ``रूप``)."""
  return re.sub(r"(?<!किमू)रू\s+प", "रूप", text)


_FN_DEF_LINE_RE = re.compile(r"^\[\^(\d+)\]:")
_FN_CALL_INLINE_RE = re.compile(r"\[\^(\d+)\](?!:)")


def relocate_early_footnote_defs(md_text: str) -> Tuple[str, int]:
  """Ensure every ``[^k]:`` definition block appears after the block containing ``[^k]``.

  Returns ``(updated_markdown, moved_count)``.
  """
  m_fm = re.match(r"(\+\+\+\n.*?\n\+\+\+\n+)", md_text, re.S)
  fm = m_fm.group(1) if m_fm else ""
  body = md_text[len(fm):]

  blocks = [b for b in re.split(r"\n\n+", body.strip()) if b.strip()]
  call_block_idx: Dict[str, int] = {}
  for idx, blk in enumerate(blocks):
    if _FN_DEF_LINE_RE.match(blk):
      continue
    for fid in _FN_CALL_INLINE_RE.findall(blk):
      call_block_idx.setdefault(fid, idx)

  early_defs: Dict[int, List[str]] = {}
  kept: List[Tuple[int, str]] = []
  moved = 0
  for idx, blk in enumerate(blocks):
    m = _FN_DEF_LINE_RE.match(blk)
    if m:
      c_idx = call_block_idx.get(m.group(1))
      if c_idx is not None and idx < c_idx:
        early_defs.setdefault(c_idx, []).append(blk)
        moved += 1
        continue
    kept.append((idx, blk))

  if moved == 0:
    return md_text, 0

  out_blocks: List[str] = []
  for orig_idx, blk in kept:
    out_blocks.append(blk)
    if orig_idx in early_defs:
      out_blocks.extend(early_defs[orig_idx])

  return fm + "\n\n".join(out_blocks) + "\n", moved


def join_split_ordinal_suffixes(text: str) -> str:
  """Rejoin English ordinal suffixes split onto standalone lines by superscript positioning.

  Example: ``"19\\n\\nth\\n\\ncentury"`` -> ``"19th century"``.
  """
  out = re.sub(r"(\d+)\n\n(st|nd|rd|th)\n\n", r"\1\2 ", text)
  out = re.sub(r"(\d+)\n\n(st|nd|rd|th)([,.;:)])", r"\1\2\3", out)
  return out


def detect_font_size_footnote_start(
  lines: Sequence[ExtractedLine],
  *,
  min_y: float = 380.0,
  max_x: float = 118.0,
  max_num_size: float = 8.5,
  max_body_size: float = 11.5,
  ignore_font_substrings: Sequence[str] = ("transindic", "timesnew"),
) -> Optional[int]:
  """Return the index of the first footnote line when footnotes lack a horizontal separator rule.

  Detects pages where footnotes sit at the bottom in smaller type (e.g. 11pt body led by a
  7pt footnote number at the left margin) below 12pt+ main text.
  """
  for idx, ln in enumerate(lines):
    if ln.bbox[1] < min_y or ln.bbox[0] >= max_x:
      continue
    first_sp = next((s for s in ln.spans if s.text.strip()), None)
    if first_sp is None:
      continue
    if first_sp.size <= max_num_size and re.fullmatch(r"\d{1,3}", first_sp.text.strip()):
      other_sizes = [
        s.size for s in ln.spans[1:]
        if s.text.strip()
        and not any(tok in s.font.lower() for tok in ignore_font_substrings)
      ]
      if not other_sizes or min(other_sizes) <= max_body_size:
        return idx
  return None


def parse_endnotes_lines(
  lines,
  *,
  max_num_x: float = 118.0,
  max_sup_size: float = 10.5,
  max_note_num: int = 300,
) -> Dict[int, str]:
  """Parse numbered endnote definitions from ``ContentStreamLine`` rows (e.g. a chapter ``NOTES`` section).

  Handles both raised superscript note-number lines immediately preceding their text line
  (``dy <= 12pt``) and inline ``N text`` note starts, rejoining wrapped lines and end-of-line
  English hyphenation.
  """
  merged: List[Tuple[Optional[int], str]] = []
  i = 0
  while i < len(lines):
    ln = lines[i]
    t = ln.text.strip()
    if not t:
      i += 1
      continue
    x0 = ln.spans[0].x if getattr(ln, "spans", None) else 0.0
    if (
      getattr(ln, "max_size", 14.0) <= max_sup_size
      and re.fullmatch(r"\d{1,3}", t)
      and x0 < max_num_x
      and i + 1 < len(lines)
      and abs(ln.y - lines[i + 1].y) <= 12.0
    ):
      merged.append((int(t), lines[i + 1].text.strip()))
      i += 2
      continue
    m = re.match(r"^(\d{1,3})\s+(.+)$", t)
    if m and x0 < max_num_x and int(m.group(1)) <= max_note_num:
      merged.append((int(m.group(1)), m.group(2).strip()))
      i += 1
      continue
    merged.append((None, t))
    i += 1

  defs: Dict[int, str] = {}
  cur_num: Optional[int] = None
  for num, txt in merged:
    if not txt:
      continue
    if num is not None and (cur_num is None or (cur_num < num <= cur_num + 5)):
      cur_num = num
      defs[cur_num] = txt
    elif cur_num is not None:
      prev = defs[cur_num]
      if prev.endswith("-") and not prev.endswith(" -") and txt and txt[0].islower():
        defs[cur_num] = prev[:-1] + txt
      else:
        defs[cur_num] = prev + " " + txt
  return defs


def detect_vector_outlined_text_pages(
  pdf_path: str,
  *,
  min_curve_items: int = 50,
  start_page: int = 1,
  end_page: Optional[int] = None,
) -> Dict[int, int]:
  """Flag 1-based PDF pages whose ``page.get_drawings()`` suggests vector-outlined text.

  Some press/publisher PDFs (e.g. UniorPress monographs) convert selective lines or
  characters to Bézier vector curves, making them invisible to text-layer extractors.
  Returns ``{page_num_1based: bezier_curve_item_count}`` for pages meeting ``min_curve_items``.
  """
  import pymupdf

  flagged: Dict[int, int] = {}
  with pymupdf.open(str(pdf_path)) as doc:
    last = len(doc) if end_page is None else min(end_page, len(doc))
    for pno in range(max(1, start_page), last + 1):
      curves = sum(
        1
        for dr in doc[pno - 1].get_drawings()
        for it in dr.get("items", ())
        if it[0] == "c"
      )
      if curves >= min_curve_items:
        flagged[pno] = curves
  return flagged


