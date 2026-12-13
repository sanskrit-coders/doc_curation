"""PDF-level font-aware text extraction delegating decoding to ``indic_transliteration.font_converter``.

Pure font/script decoders live in :mod:`indic_transliteration.font_converter`:
- :mod:`indic_transliteration.font_converter.opentype_devanagari` (OpenType GSUB PUA
  inversion & visual Devanagari reordering, e.g. ``Sanskrit2003``).
- :mod:`indic_transliteration.font_converter.tamil` (TAM / ``SaiIndira`` and ``e-Grantamil``).
- :mod:`indic_transliteration.font_converter.krutidev2unicode` (``Kruti Dev``).

This module provides the PDF-specific layer:
- Reading embedded ``e-Grantamil`` ``ToUnicode`` + ``FontFile2`` ``post`` glyph names.
- Detecting hidden non-empty TrueType glyphs mapped to ``U+0020`` (space) in PDF
  ``ToUnicode`` CMaps (common in ``Mangal`` / ``Latha`` subsets).
- Span-level extraction with zero-width space stripping and same-``y`` row merging
  (:class:`PdfFontExtractor`, :func:`merge_same_y_lines`, :func:`extract_pdf_text`).

All optional PDF/font dependencies (``pymupdf``, ``pikepdf``, ``fontTools``) are
imported lazily inside functions.
"""

from __future__ import annotations

import io
import logging
import re
from dataclasses import dataclass, field
from typing import Callable, Dict, List, Optional, Sequence, Tuple

from indic_transliteration.font_converter._common import matches_font_family
from indic_transliteration.font_converter.aps_dv import (
  APS_DV_FONT_FAMILIES,
  ApsDvConverter,
  decode_aps_dv,
)
from indic_transliteration.font_converter.chanakya import (
  CHANAKYA_FONT_FAMILIES,
  ChanakyaConverter,
  decode_chanakya,
)
from indic_transliteration.font_converter.dv_tt import (
  DEVA_SUPPLEMENTAL_CHAR_MAP,
  DV_TT_FONT_FAMILIES,
  DvTtConverter,
  DvTtSurekhConverter,
  SD_TT_CHAR_MAP,
  SD_TT_FONT_FAMILIES,
  decode_deva_supplemental,
  decode_dv_tt,
  decode_sd_tt,
)
from indic_transliteration.font_converter.iast_legacy import (
  BALARAM_CHAR_MAP,
  BALARAM_FONT_FAMILIES,
  BalaramConverter,
  INDOLOGIST_FONT_FAMILIES,
  INDOLOGIST_GLYPH_NAME_MAP,
  OVERPRINT_ACUTE_MAP as _OVERPRINT_ACUTE_MAP,
  OVERPRINT_MACRON_MAP as _OVERPRINT_MACRON_MAP,
  TRANSINDIC_FONT_FAMILIES,
  TransIndicConverter,
  UNDERDOT_MAP as _UNDERDOT_MAP,
  decode_balaram_iast,
  decode_indologist_glyph_name,
  decode_transindic_combining,
)
from indic_transliteration.font_converter.krutidev2unicode import KRUTIDEV_FONT_FAMILIES
from indic_transliteration.font_converter.opentype_devanagari import (
  ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP,
  OpenTypeDevanagariConverter,
  _REPH_SENTINEL,
  _VATTU_SENTINEL,
  build_opentype_devanagari_gid_map,
  build_opentype_devanagari_glyph_map,
  build_opentype_devanagari_pua_map,
  decode_arial_unicode_devanagari,
  decode_devanagari_visual,
  find_system_font,
  flattened_glyf_signature,
  normalize_font_family,
  strip_subset_prefix,
)
from indic_transliteration.font_converter.sanskrit99 import (
  SANSKRIT98_FONT_FAMILIES,
  SANSKRIT99_CHAR_MAP,
  SANSKRIT99_FONT_FAMILIES,
  Sanskrit98Converter,
  Sanskrit99Converter,
  decode_sanskrit99,
)
from indic_transliteration.font_converter.shree_dev7 import (
  SHREE_DEV7_FONT_FAMILIES,
  ShreeDev7Converter,
  decode_shree_dev7,
)
from indic_transliteration.font_converter.shusha import (
  SHUSHA_FONT_FAMILIES,
  ShushaConverter,
  decode_shusha,
)
from indic_transliteration.font_converter.tamil import (
  ADHAWIN_CHAR_MAP,
  ADHAWIN_FONT_FAMILIES,
  ARIAL_UNICODE_TAMIL_GLYPH_MAP,
  AdhawinTamilConverter,
  BAMINI_CHAR_MAP,
  BAMINI_FONT_FAMILIES,
  BaminiTamilConverter,
  EGRANTAMIL_GLYPH_NAME_MAP,
  EGrantamilConverter,
  INAI_FONT_FAMILIES,
  InaiTamilConverter,
  LATHA_GLYPH_NAME_MAP,
  LATHA_PDF_LIGATURE_MAP,
  MYLAI_SRI_FONT_FAMILIES,
  MylaiSriConverter,
  NIRMALA_TAMIL_GLYPH_MAP,
  SUNTOMMY_CHAR_MAP,
  SUNTOMMY_FONT_FAMILIES,
  SunTommyTamilConverter,
  TAM_CHAR_MAP,
  TAM_FONT_FAMILIES,
  TM_TT_CHAR_MAP,
  TM_TT_FONT_FAMILIES,
  TamConverter,
  TmTtTamilConverter,
  TsciiConverter,
  VANAVIL_CHAR_MAP,
  VANAVIL_FONT_FAMILIES,
  VanavilTamilConverter,
  decode_adhawin_tamil,
  decode_arial_unicode_tamil,
  decode_bamini_tamil,
  decode_egrantamil,
  decode_inai_tamil,
  decode_inai_tamil_runs,
  decode_latha_glyph_name,
  decode_latha_pdf_tamil,
  decode_mylai_sri_tamil,
  decode_suntommy_tamil,
  decode_tam_tamil,
  decode_tm_tt_tamil,
  decode_tscii_tamil,
  decode_vanavil_tamil,
  reorder_inai_tamil_sentinels,
  reorder_tamil_visual,
)
from indic_transliteration.font_converter.velthuis_dvng import (
  VELTHUIS_DVNG_FONT_FAMILIES,
  VELTHUIS_DVNG_GLYPH_NAME_MAP,
  decode_velthuis_dvng_glyph_name,
  decode_velthuis_dvng_glyph_names,
  finalize_velthuis_dvng_text,
)
try:  # indic_transliteration>=2.3.116; older installs keep prior mojibake behavior
  from indic_transliteration.font_converter.anu_telugu import (
    ANU_TELUGU_FONT_FAMILIES,
    AnuTeluguConverter,
    decode_anu_telugu,
  )
except ImportError:  # pragma: no cover - pre-2.3.116 installs without anu_telugu
  ANU_TELUGU_FONT_FAMILIES = ()
  AnuTeluguConverter = None

  def decode_anu_telugu(text, *args, **kwargs):
    return text
from indic_transliteration.font_converter.walkman_chanakya import (
  WALKMAN_CHANAKYA_FONT_FAMILIES,
  WalkmanChanakyaConverter,
  decode_walkman_chanakya,
)

logger = logging.getLogger(__name__)


_OVERPRINT_OVERDOT_MAP = {"n": "ṅ", "N": "Ṅ", "m": "ṁ", "M": "Ṁ"}


def fold_overprinted_latin_diacritics(
  chars: Sequence[Tuple[str, Tuple[float, float, float, float]]],
  *,
  x_pad_left: float = 2.0,
  x_pad_right: float = 2.5,
  macron_max_dy: float = -2.0,
  underdot_min_dy: float = 0.8,
) -> str:
  """Fold geometrically overprinted ASCII/spacing diacritics (``-``, ``.``, ``´``, ``˙``) into Unicode IAST.

  Many legacy press-proof and journal PDFs (e.g. ``Helvetica``/PageMaker or Springer
  ``AdvTimes_new``) compose IAST letters by overprinting a raised ``-`` (macron), a
  lowered ``.`` or ``˙`` (underdot), a raised ``˙`` (overdot ``ṅ``/``ṁ``), or a raised
  ``´`` (acute) onto the preceding Latin base letter. Given ``(char, (x0, y0, x1, y1))``
  items in upright visual reading coordinates on a single text line, folds only marks
  whose horizontal center overlaps the preceding base letter and whose vertical shift
  matches an overprinted diacritic (leaving normal hyphens and periods untouched).
  """
  if not chars:
    return ""
  # Sort left-to-right, placing base letters before overlapping diacritic marks at the same x0.
  ordered = sorted(
    chars,
    key=lambda item: (round(item[1][0], 2), 1 if item[0] in "-.´˙" else 0),
  )
  out: List[List] = []  # [char, (x0, y0, x1, y1)]
  for ch, bbox in ordered:
    if ch in "-.´˙" and out:
      x0, y0, x1, _ = bbox
      xm = 0.5 * (x0 + x1)
      matched = False
      for back in range(len(out) - 1, max(-1, len(out) - 3), -1):
        prev_ch, (px0, py0, px1, _) = out[back]
        if prev_ch == " ":
          continue
        dy = y0 - py0
        x_ov = (px0 - x_pad_left <= xm <= px1 + x_pad_right)
        if ch == "-" and x_ov and dy <= macron_max_dy and prev_ch in _OVERPRINT_MACRON_MAP:
          out[back][0] = _OVERPRINT_MACRON_MAP[prev_ch]
          matched = True
          break
        if ch in ".˙" and x_ov and dy >= underdot_min_dy and prev_ch in _UNDERDOT_MAP:
          out[back][0] = _UNDERDOT_MAP[prev_ch]
          matched = True
          break
        if ch == "˙" and x_ov and dy < underdot_min_dy and prev_ch in _OVERPRINT_OVERDOT_MAP:
          out[back][0] = _OVERPRINT_OVERDOT_MAP[prev_ch]
          matched = True
          break
        if ch == "´" and (x_ov or abs(x0 - px1) < 2.0) and prev_ch in _OVERPRINT_ACUTE_MAP:
          out[back][0] = _OVERPRINT_ACUTE_MAP[prev_ch]
          matched = True
          break
      if matched:
        continue
    out.append([ch, bbox])
  return "".join(item[0] for item in out)


def reattach_walkman_chanakya_overprints(raw_dict: dict) -> int:
  """Re-attach zero-width overprinted ``ï`` (``ङ्क``) / ``õ`` (``ङ्ग``) spans onto overlapping ``Ä`` chars.

  ``Walkman-Chanakya-901`` PDFs often emit the subscript ``क`` (``ï``) or ``ग`` (``õ``)
  of ``ङ्क`` / ``ङ्ग`` as a separate narrow span shifted ~1.5pt below the baseline ``Ä``
  (``ङ``), which causes line-order sorting to append ``ड्ढ``/``ैं`` at the end of the line.
  Mutates ``raw_dict`` in place and returns the number of re-attached overprints.
  """
  overprints: List[Tuple[list, dict, float, float, str]] = []
  base_spans: List[dict] = []
  for block in raw_dict.get("blocks", []):
    if block.get("type", 0) != 0:
      continue
    for line in block.get("lines", []):
      spans = line.get("spans", [])
      for sp in spans:
        fl = strip_subset_prefix(sp.get("font", "")).lower()
        if not any(tok in fl for tok in WALKMAN_CHANAKYA_FONT_FAMILIES):
          continue
        chars = sp.get("chars")
        if not chars:
          continue
        st = "".join(c["c"] for c in chars).strip()
        bx = sp.get("bbox", (0.0, 0.0, 0.0, 0.0))
        if st in ("ï", "õ") and (bx[2] - bx[0]) <= 4.0:
          overprints.append((
            spans,
            sp,
            0.5 * (bx[0] + bx[2]),
            0.5 * (bx[1] + bx[3]),
            st,
          ))
        elif any(c["c"] == "Ä" for c in chars):
          base_spans.append(sp)

  if not overprints or not base_spans:
    return 0

  attached = 0
  for parent_spans, ov_sp, ox, oy, och in overprints:
    best = None
    best_dist = 12.1
    for sp in base_spans:
      sb = sp.get("bbox", (0.0, 0.0, 0.0, 0.0))
      if abs(oy - 0.5 * (sb[1] + sb[3])) > 8.0:
        continue
      for idx, ch_entry in enumerate(sp["chars"]):
        if ch_entry["c"] == "Ä":
          cb = ch_entry["bbox"]
          dist = abs(ox - 0.5 * (cb[0] + cb[2]))
          if dist < best_dist:
            best_dist = dist
            best = (sp, idx)
    if best is not None:
      sp, idx = best
      sp["chars"].insert(idx + 1, {"c": och, "bbox": sp["chars"][idx]["bbox"]})
      if ov_sp in parent_spans:
        parent_spans.remove(ov_sp)
      attached += 1
  return attached


def reattach_tex_cm_overprints(raw_dict: dict) -> int:
  """Re-attach OUP/LaTeX ``TeXCMMaths`` / ``STIXTwoText`` overprinted diacritics onto their exact base chars.

  Mutates ``raw_dict`` in place before line extraction:
  - Matches ``TeXCMMathsItalic`` ``:`` and ``TeXCMMathsSymbols`` ``\\x01`` dots onto the nearest
    base character by ``(same_line, |dx|, |dy|)`` (dot-above ``ṅ``/``Ṅ`` when ``yc_base - yc_dot > 2.0``,
    else underdot via :data:`_UNDERDOT_MAP`).
  - Converts ``TeXCMMathsSymbols`` ``!`` to ``→`` and ``STIXTwoText`` ``\\u0307`` onto ``n``/``N`` → ``ṅ``/``Ṅ``.
  - Normalizes Adobe Expert PUA digits (``\\uf730``..``\\uf739`` -> ``0``..``9``) and small-caps
    (``\\uf761``..``\\uf77a`` -> ``a``..``z``).
  """
  import unicodedata

  ov_dots: List[Tuple[float, float, str, int]] = []
  base_chars: List[Tuple[int, float, float, dict]] = []
  has_special = False

  lid = 0
  for block in raw_dict.get("blocks", []):
    if block.get("type", 0) != 0:
      continue
    for line in block.get("lines", []):
      lid += 1
      for sp in line.get("spans", []):
        fn = strip_subset_prefix(sp.get("font", ""))
        chars = sp.get("chars")
        if not chars:
          continue
        if "TeXCMMaths" in fn or "STIXTwoText" in fn:
          has_special = True
          kept = []
          for c in chars:
            ch = c["c"]
            bb = c["bbox"]
            xc = 0.5 * (bb[0] + bb[2])
            yc = 0.5 * (bb[1] + bb[3])
            if "TeXCMMaths" in fn:
              if ch in (":", "\x01"):
                ov_dots.append((xc, yc, ch, lid))
                continue
              if not ch.strip():
                continue
              if ch == "!":
                c["c"] = "→"
                kept.append(c)
                continue
            elif "STIXTwoText" in fn and ch == "\u0307":
              for blid, _, _, bc in reversed(base_chars):
                if blid == lid and bc["c"] in ("n", "N"):
                  bc["c"] = "ṅ" if bc["c"] == "n" else "Ṅ"
                  break
              continue
            kept.append(c)
          sp["chars"] = kept
          continue
        for c in chars:
          o = ord(c["c"])
          if 0xF730 <= o <= 0xF739 or 0xF761 <= o <= 0xF77A:
            c["c"] = chr(o - 0xF700)
          bb = c["bbox"]
          base_chars.append((lid, 0.5 * (bb[0] + bb[2]), 0.5 * (bb[1] + bb[3]), c))

  if not has_special or not ov_dots:
    return 0

  attached = 0
  for ux, uy, uch, ulid in ov_dots:
    best = None
    best_key = (2, 999.0, 999.0)
    best_dy = 0.0
    for blid, bxc, byc, bc in base_chars:
      ch = bc["c"]
      if not ch.strip():
        continue
      dx = abs(bxc - ux)
      dy = byc - uy
      if dx < 3.5 and -5.0 < dy < 7.0:
        key = (0 if blid == ulid else 1, dx, abs(dy))
        if key < best_key:
          best_key = key
          best = bc
          best_dy = dy
    if best is None:
      continue
    ch = best["c"]
    if best_dy > 2.0 and ch in ("n", "N", "m", "M"):
      best["c"] = unicodedata.normalize("NFC", ch + "\u0307")
      attached += 1
    elif ch in _UNDERDOT_MAP:
      best["c"] = _UNDERDOT_MAP[ch]
      attached += 1
    elif ch.isalpha():
      best["c"] = unicodedata.normalize("NFC", ch + "\u0323")
      attached += 1
  return attached


_LATEX_FLOATING_ACCENT_MAP: Dict[str, str] = {
  "¯": "\u0304",
  "ˉ": "\u0304",
  "´": "\u0301",
  "˜": "\u0303",
  "˙": "\u0307",
  "¨": "\u0308",
  "˘": "\u0306",
  "`": "\u0300",
  "¸": "\u0327",
  "ˆ": "\u0302",
  "˚": "\u0323",
}
_LATEX_UNDERDOT_BASES = frozenset("tdnsrhmlTDNSRHML")


NEO_DEVANAGARI_FONT_FAMILIES = (
  "neonatraj",
  "neoyogesh",
  "neoshridhar",
  "neonilesh",
  "neoshivaji",
  "neosurekh",
  "neodevanagari",
)

NEO_DEVANAGARI_CHAR_MAP: Dict[int, str] = {
  0x20: " ", 0x21: "!", 0x22: '"', 0x23: "#", 0x24: "$", 0x25: "%", 0x26: "&", 0x27: "'",
  0x28: "(", 0x29: ")", 0x2A: "*", 0x2B: "+", 0x2C: ",", 0x2D: "-", 0x2E: ".", 0x2F: "/",
  0x30: "०", 0x31: "१", 0x32: "२", 0x33: "३", 0x34: "४", 0x35: "५", 0x36: "६", 0x37: "७", 0x38: "८", 0x39: "९",
  0x3A: "ः", 0x3B: ";", 0x3C: "‘", 0x3D: "=", 0x3E: "’", 0x3F: "?", 0x40: "।",
  0x44: "ऽ", 0x45: "अ", 0x46: "इ", 0x47: "उ", 0x48: "ऊ", 0x4A: "ऋ", 0x4B: "ऌ", 0x4C: "ए",
  0x4D: "क्", 0x4E: "क", 0x4F: "क्त", 0x50: "ख्", 0x51: "ख", 0x52: "स्न्",
  0x53: "ग्", 0x54: "ग", 0x55: "घ्", 0x56: "घ", 0x57: "ङ",
  0x58: "च्", 0x59: "च", 0x5A: "छ", 0x5B: "ज्", 0x5C: "ज", 0x5D: "इ", 0x5E: "झ",
  0x60: "ञ्", 0x61: "ञ", 0x62: "ट", 0x63: "ट्ट", 0x65: "ठ", 0x67: "ड", 0x68: "ड्ड", 0x69: "ड्ढ", 0x6A: "ढ",
  0x6C: "ण्", 0x6D: "ण", 0x6E: "त्", 0x6F: "त", 0x70: "ळ", 0x71: "क्ष", 0x72: "ज्ञ", 0x73: "थ", 0x74: "द",
  0x75: "\uE001",  # visual short-i matra (reordered right)
  0x77: "ृ", 0x78: "ॄ", 0x79: "ी", 0x7A: "े", 0x7B: "ै",
  0x7C: "\uE002",  # visual repha (reordered left; इ + repha -> ई)
  0x7D: "ँ", 0x7E: "्र",
  0x80: "च्च्", 0x81: "क्व", 0x82: "ङ्ग", 0x83: "ङ्ग्र", 0x84: "ङ्घ्र", 0x85: "ङ्क्त",
  0x86: "ध्", 0x87: "ध", 0x88: "ङ्ख्य", 0x8B: "न्", 0x8C: "न", 0x8E: "त्र्य",
  0x91: "न्न्", 0x92: "्न", 0x93: "द्ब्र", 0x94: "्क", 0x95: "्ग", 0x96: "्म",
  0x98: "ङ्ख", 0x99: "ङ्घ", 0x9A: "श्ल", 0x9B: "प्", 0x9C: "प", 0x9D: "द्ग्र", 0x9E: "्व", 0x9F: "प्र",
  0xA0: " ", 0xA2: "फ", 0xA3: "ब्", 0xA4: "ब", 0xA5: "भ्", 0xA6: "ज्ज्", 0xA7: "भ", 0xA8: "ल्ल",
  0xA9: "म्", 0xAA: "म", 0xAB: "य्", 0xAC: "ङ्क्ष", 0xAE: "य", 0xAF: "ञ्च्",
  0xB0: "्य", 0xB1: "ञ्ज्", 0xB2: "क्क", 0xB3: "श्च्", 0xB5: "द्द्व", 0xB7: "द्द्र", 0xB8: "ळ्",
  0xBA: "र", 0xBB: "रु", 0xBD: "्", 0xBE: "श्व्", 0xBF: "रू",
  0xC0: "्र", 0xC1: "ल्", 0xC2: "ल", 0xC3: "व्", 0xC4: "व", 0xC5: "श्", 0xC6: "श", 0xC7: "श्", 0xC8: "श्र",
  0xC9: "ष्", 0xCA: "ष", 0xCB: "स्", 0xCC: "स", 0xCD: "स्त्र्", 0xCE: "स्न्", 0xCF: "स्र्",
  0xD0: "दृ", 0xD1: "ह्", 0xD2: "ह", 0xD3: "हृ", 0xD4: "ह्ण", 0xD5: "ह्न", 0xD6: "ह्म",
  0xD8: "ह्य", 0xD9: "ह्र", 0xDA: "ह्ल", 0xDB: "ह्व", 0xDC: "त्त्", 0xDE: "त्र", 0xDF: "क्ष्",
  0xE0: "त्र्", 0xE1: "थ्", 0xE2: "्", 0xE3: "", 0xE4: "़", 0xE5: "ँ", 0xE6: "ं", 0xE7: "ा",
  0xE8: "द्ग", 0xE9: "द्घ", 0xEA: "द्ब", 0xEB: "ीं", 0xEC: "ु", 0xED: "ु", 0xEE: "ू", 0xEF: "ू",
  0xF0: "त्त", 0xF1: "द्द", 0xF2: "द्ध", 0xF4: "द्भ", 0xF5: "ें", 0xF6: "द्म", 0xF8: "ैं", 0xF9: "द्य",
  0xFA: "\uE002ं",  # repha + anusvara
  0xFB: "द्व", 0xFC: "द्र", 0xFE: "",
}


def decode_neo_devanagari(text: str) -> str:
  """Decode NeoNatraj / NeoYogesh / NeoShridhar / NeoNilesh (Symbol-PUA 0xF020..0xF0FF) Devanāgarī."""
  if not text:
    return text
  has_pua = any(0xF020 <= ord(ch) <= 0xF0FF for ch in text)
  out: List[str] = []
  for ch in text:
    cp = ord(ch)
    if 0xF020 <= cp <= 0xF0FF:
      out.append(NEO_DEVANAGARI_CHAR_MAP.get(cp - 0xF000, ch))
    elif not has_pua and 0x20 <= cp <= 0xFF:
      out.append(NEO_DEVANAGARI_CHAR_MAP.get(cp, ch))
    else:
      out.append(ch)
  s = "".join(out)
  # Half-consonant + ा (0xE7) -> full consonant (e.g. च्च्+ा -> च्च, श्व्+ा -> श्व, न्न्+ा -> न्न)
  s = re.sub(r"([\u0915-\u0939])्ा", r"\1", s)
  # Independent vowel combinations
  s = s.replace("इ\uE002", "ई")
  s = s.replace("अाे", "ओ").replace("अाै", "औ").replace("अाें", "ओं").replace("अाैं", "ौं").replace("अा", "आ")
  s = s.replace("एे", "ऐ").replace("एॅ", "ऍ")
  # Matra combinations: ा + े/ै/ें/ैं -> ो/ौ/ों/ौं; collapse duplicate ेें/ोें -> ें/ों; fix pre-base nukta ़ड/़ढ -> ड़/ढ़
  s = s.replace("ाे", "ो").replace("ाै", "ौ").replace("ाें", "ों").replace("ाैं", "ौं").replace("ेें", "ें").replace("ोें", "ों")
  s = re.sub(r"़([डढ])", r"\1़", s)
  s = s.replace("््", "्")
  # Reorder visual short-i (\uE001) right past consonant cluster
  s = re.sub(r"\uE001((?:[\u0915-\u0939]़?्)*[\u0915-\u0939]़?)", r"\1ि", s)
  s = s.replace("\uE001", "ि")
  # Reorder visual repha (\uE002) left before consonant cluster + matras
  s = re.sub(r"((?:[\u0915-\u0939]़?्)*[\u0915-\u0939]़?[\u093e-\u094c\u0962\u0963]*)\uE002", r"र्\1", s)
  s = s.replace("\uE002", "र्")
  s = s.replace("।।", "॥")
  return s


SOUTH_ASIA_ROMAN_FONT_FAMILIES = ("southasiaroman",)

SOUTH_ASIA_ROMAN_CHAR_MAP: Dict[str, str] = {
  "\x01": "ḍ",
  "\x02": "ṅ",
  "~": "ṇ",
  "¨": "ū",
  "ª": "ḥ",
  "¬": "ḷ",
  "®": "ṛ",
  "¸": "Ṛ",
  "Å": "Ā",
  "å": "ā",
  "Ç": "Ś",
  "ç": "ś",
  "‚": "ṣ",
  "†": "ṭ",
  "\uf0da": "ī",
  "\uf0fd": "Ṭ",
  "μ": "ṃ",
}
_SOUTH_ASIA_ROMAN_TRANS = str.maketrans(SOUTH_ASIA_ROMAN_CHAR_MAP)


def decode_south_asia_roman(text: str) -> str:
  """Decode ``SouthAsiaRoman`` IAST legacy/subset glyph characters to NFC Unicode."""
  if not text:
    return text
  return text.translate(_SOUTH_ASIA_ROMAN_TRANS)


_CUP_OUP_PUA_TRANS = str.maketrans(
  {
    **{chr(0xF730 + i): str(i) for i in range(10)},
    **{chr(0xF761 + i): chr(ord("a") + i) for i in range(26)},
  }
)


def normalize_cup_oup_diacritics(text: str) -> str:
  """Normalize Cambridge/Oxford Press PUA oldstyle digits (``U+F730``–``U+F739``), PUA small caps
  (``U+F761``–``U+F77A``), dotless ``ı`` + spacing macron ``¯``/``ˉ``, and spacing acute ``´``
  into NFC Unicode."""
  if not text:
    return text
  import unicodedata

  s = text.translate(_CUP_OUP_PUA_TRANS)
  s = re.sub(
    r"([ıaeiouAEIOU])[¯ˉ]\s*(?=[a-zA-Z\u0100-\u024F\u1E00-\u1EFF]|$|\W)",
    lambda m: unicodedata.normalize("NFC", ("i" if m.group(1) == "ı" else m.group(1)) + "\u0304"),
    s,
  )
  # Collapse stray spacing after floating acute (e.g. "S´ ra¯ddha" -> "Śrāddha")
  s = re.sub(
    r"([sScCnNzZrRlLaeiouAEIOU])´(?:\s+(?=[a-zA-Z\u0100-\u024F\u1E00-\u1EFF]))?",
    lambda m: unicodedata.normalize("NFC", m.group(1) + "\u0301"),
    s,
  )
  return unicodedata.normalize("NFC", s)


def reattach_latex_floating_accents(raw_dict: dict) -> int:
  """Re-attach LaTeX/dvips and OUP ``AdvP``/``AdvPi3`` floating accents and underdots onto base chars.

  Handles:
  - Floating top/bottom accents (``¯``, ``´``, ``˜``, ``˙``, ``¨``, ``˘``, `` ` ``, ``¸``, ``ˆ``, ``˚``),
    distinguishing macron-below (``ṉ``, ``ṟ``, ``ḻ``) and dot-below (``ṣ``, ``ṭ``, ``ḍ``, ``ṇ``, ``ṛ``)
    by vertical offset ``dy = y0_accent - y0_base > 0.25 * size``.
  - OUP ``AdvP*``/``AdvPi3`` overprinted ``_`` (dot-above/below) and ``\\x01`` (Tamil ``ṉ``/``ṟ``/``ḷ``),
    dropping dummy kerning spaces adjacent to removed diacritics when neighboring glyphs touch.
  - Baseline-shifted ``.`` underdots (``origin_y - line_y >= 1.1``) and ``txsy`` ``|``/``∥`` dandas.
  Mutates ``raw_dict`` in place before line extraction.
  """
  import unicodedata

  # Quick check: only run on Latin/LaTeX/OUP spans (never legacy Devanagari/Tamil fonts whose glyphs
  # reuse `, ¨, ´, ¯, ¸, ˆ, ˚, _) when a non-ASCII floating LaTeX/OUP accent appears on the page.
  _ALL_LEGACY_FAMILIES = (
    DV_TT_FONT_FAMILIES
    + SD_TT_FONT_FAMILIES
    + SHREE_DEV7_FONT_FAMILIES
    + NEO_DEVANAGARI_FONT_FAMILIES
    + SHUSHA_FONT_FAMILIES
    + SANSKRIT98_FONT_FAMILIES
    + SANSKRIT99_FONT_FAMILIES
    + KRUTIDEV_FONT_FAMILIES
    + APS_DV_FONT_FAMILIES
    + WALKMAN_CHANAKYA_FONT_FAMILIES
    + ANU_TELUGU_FONT_FAMILIES
    + CHANAKYA_FONT_FAMILIES
    + BALARAM_FONT_FAMILIES
    + TAM_FONT_FAMILIES
    + INAI_FONT_FAMILIES
    + MYLAI_SRI_FONT_FAMILIES
    + ADHAWIN_FONT_FAMILIES
    + TM_TT_FONT_FAMILIES
    + BAMINI_FONT_FAMILIES
    + VANAVIL_FONT_FAMILIES
    + SUNTOMMY_FONT_FAMILIES
    + ("egrantamil", "akruti", "brh", "natraj", "indica", "latha", "nirmala", "arialunicode", "mangal")
  )
  _NON_ASCII_ACCENTS = frozenset("¯ˉ´˜˙¨˘˚")
  _ADVP_EXTRA_ACCENTS = frozenset("¸ˆ_\x01")
  _SPRINGER_UNDERDOT_BASES = frozenset("ndtsrmhlNDTSRMHL")

  def _is_legacy_indic(font_name: str) -> bool:
    return matches_font_family(font_name, _ALL_LEGACY_FAMILIES)

  def _is_oup_advp(font_name: str) -> bool:
    fl = strip_subset_prefix(font_name).lower()
    return fl.startswith("advp")

  def _is_springer_underdot_font(font_name: str) -> bool:
    base = strip_subset_prefix(font_name).upper()
    return base.startswith("ADVP4C4E51") or base.startswith("ADVP4C4E59")

  def _is_springer_smp_font(font_name: str) -> bool:
    return strip_subset_prefix(font_name).upper().startswith("ADVPSMP")

  has_accents = False
  for block in raw_dict.get("blocks", []):
    if block.get("type", 0) != 0:
      continue
    for line in block.get("lines", []):
      for sp in line.get("spans", []):
        fn = sp.get("font", "")
        if _is_legacy_indic(fn):
          continue
        is_advp = _is_oup_advp(fn)
        is_sp_dot = _is_springer_underdot_font(fn)
        is_sp_smp = _is_springer_smp_font(fn)
        for c in sp.get("chars") or ():
          ch = c["c"]
          if (
            ch in _NON_ASCII_ACCENTS
            or (is_advp and ch in _ADVP_EXTRA_ACCENTS)
            or (is_sp_dot and ch == ":")
            or (is_sp_smp and ch == "Æ")
          ):
            has_accents = True
            break
        if has_accents:
          break
      if has_accents:
        break
    if has_accents:
      break
  if not has_accents:
    return 0

  attached = 0
  for block in raw_dict.get("blocks", []):
    if block.get("type", 0) != 0:
      continue
    for line in block.get("lines", []):
      line_chars: List[Tuple[dict, dict, float, bool]] = []  # (span, char_dict, size, is_advp)
      anchor_ys: List[float] = []
      for sp in line.get("spans", []):
        fn = sp.get("font", "")
        if _is_legacy_indic(fn):
          continue
        chars = sp.get("chars")
        if not chars:
          continue
        base_fn = strip_subset_prefix(fn)
        is_advp = _is_oup_advp(fn)
        sz = float(sp.get("size", 10.0))
        for c in chars:
          if base_fn == "txsy":
            if c["c"] == "|":
              c["c"] = "।"
            elif c["c"] == "∥":
              c["c"] = "॥"
          elif _is_springer_smp_font(fn) and c["c"] == "Æ":
            c["c"] = "·"
          line_chars.append((sp, c, sz, is_advp))
          if c["c"] not in _LATEX_FLOATING_ACCENT_MAP and c["c"] != " " and sz > 7.0:
            orig = c.get("origin")
            if orig:
              anchor_ys.append(float(orig[1]))
      if not anchor_ys:
        continue
      anchor_ys.sort()
      cy = anchor_ys[len(anchor_ys) // 2]

      accents: List[Tuple[dict, dict, float, float, str, bool]] = []
      underdots: List[Tuple[dict, dict, float]] = []
      bases: List[Tuple[dict, float, float, float, str]] = []  # (c, xmid, y0, sz, ch)
      for sp, c, sz, is_advp in line_chars:
        ch = c["c"]
        bb = c["bbox"]
        xmid = 0.5 * (bb[0] + bb[2])
        orig = c.get("origin")
        oy = float(orig[1]) if orig else bb[3]
        if ch in _NON_ASCII_ACCENTS or ch == "`":
          accents.append((sp, c, xmid, bb[1], ch, is_advp))
        elif is_advp and ch in _ADVP_EXTRA_ACCENTS:
          accents.append((sp, c, xmid, bb[1], ch, True))
        elif ch == ":" and _is_springer_underdot_font(sp.get("font", "")):
          # Springer AdvP4C4E51/AdvP4C4E59 encodes combining underdot as ':' (never collides with English colons in AdvPSTIM)
          underdots.append((sp, c, xmid))
        elif ch == "." and (oy - cy) >= min(1.1, max(0.85, 0.11 * sz)):
          underdots.append((sp, c, xmid))
        elif ch != " ":
          bases.append((c, xmid, bb[1], sz, ch))

      if not bases or (not accents and not underdots):
        continue

      removed_ids = set()
      for sp_u, c, ux in underdots:
        is_sp_colon = c["c"] == ":" and _is_springer_underdot_font(sp_u.get("font", ""))
        allowed_bases = _SPRINGER_UNDERDOT_BASES if is_sp_colon else _LATEX_UNDERDOT_BASES
        valid = [(bc, bx) for bc, bx, _, _, bch in bases if bch in allowed_bases]
        if not valid:
          continue
        if is_sp_colon:
          # Springer AdvP4C4E51 ':' sits directly over/after its preceding base character
          preceding = [(bc, bx) for bc, bx in valid if bx <= ux + 2.0]
          bc, bx = min(preceding or valid, key=lambda item: abs(ux - item[1]))
        else:
          bc, bx = min(valid, key=lambda item: abs(ux - item[1]))
        if abs(ux - bx) < 7.0:
          bc["c"] = unicodedata.normalize("NFC", bc["c"] + "\u0323")
          removed_ids.add(id(c))
          attached += 1

      for _, c, ax, ay0, ach, is_advp in accents:
        cand_bases = bases
        if ach == "˚":
          rl_cands = [item for item in bases if item[4] in ("r", "R", "l", "L") and (ay0 - item[2]) > item[3] * 0.25 and abs(ax - item[1]) < max(7.0, item[3] * 0.75)]
          if rl_cands:
            cand_bases = rl_cands
        bc, bx, by0, bsz, _ = min(cand_bases, key=lambda item: abs(ax - item[1]))
        if abs(ax - bx) >= max(7.0, bsz * 0.75):
          continue
        dy = ay0 - by0
        base_ch = "i" if bc["c"] == "ı" else bc["c"]
        if ach in ("¯", "ˉ"):
          comb = "\u0304" if base_ch.lower() in ("a", "e", "i", "o", "u") else ("\u0331" if dy > bsz * 0.25 else "\u0304")
        elif ach == "˙":
          comb = "\u0323" if dy > bsz * 0.25 else "\u0307"
        elif ach == "_":
          comb = "\u0307" if dy < bsz * 0.15 else "\u0323"
        elif ach == "\x01":
          comb = "\u0331" if base_ch.lower() in ("n", "r") else "\u0323"
        elif ach == "˚":
          comb = "\u030A" if (dy <= bsz * 0.25 and base_ch.lower() in ("a", "u")) else "\u0323"
        else:
          comb = _LATEX_FLOATING_ACCENT_MAP[ach]
        bc["c"] = unicodedata.normalize("NFC", base_ch + comb)
        removed_ids.add(id(c))
        attached += 1

      if removed_ids:
        # Also drop dummy kerning spaces adjacent to removed diacritics when real neighbors touch.
        for idx, (sp, c, sz, is_advp) in enumerate(line_chars):
          if c["c"] != " " or id(c) in removed_ids:
            continue
          if (is_advp and strip_subset_prefix(sp.get("font", "")).endswith("4E59")):
            removed_ids.add(id(c))
            continue
          prev_rm = idx > 0 and id(line_chars[idx - 1][1]) in removed_ids
          next_rm = idx + 1 < len(line_chars) and id(line_chars[idx + 1][1]) in removed_ids
          if prev_rm or next_rm:
            p = idx - 1
            while p >= 0 and (id(line_chars[p][1]) in removed_ids or line_chars[p][1]["c"] == " "):
              p -= 1
            n = idx + 1
            while n < len(line_chars) and (id(line_chars[n][1]) in removed_ids or line_chars[n][1]["c"] == " "):
              n += 1
            if p >= 0 and n < len(line_chars):
              gap = line_chars[n][1]["bbox"][0] - line_chars[p][1]["bbox"][2]
              if gap < sz * 0.18:
                removed_ids.add(id(c))
        for sp in line.get("spans", []):
          if sp.get("chars"):
            sp["chars"] = [c for c in sp["chars"] if id(c) not in removed_ids]
  return attached


def decode_indology_pua_diacritics(text: str) -> str:
  """Normalize PUA diacritics from Indological PDFs (``TimesExtRoman`` / ``TimesNewRoman``
  combining underdots ``U+F01F``–``U+F02C`` and ``GandhariUnicode`` PUA ``U+E835``/``U+E807``).

  Handles patterns found in dissertations and catalogues such as Benke (*Śūdrācāraśiromaṇi*)
  and S. R. Sarma (*Indian Astronomical Instruments*):
  - ``TimesExtRoman``/Word PUA underdots ``\\uf01f`` (on ``m``/``M``) and ``\\uf023``–``\\uf02c``
    following IAST base letters ``r/s/n/t/d/h/m/l`` → combining dot below (``U+0323``), NFC-folded.
  - ``GandhariUnicode`` PUA vocalics ``\\ue835``→``ṛ``, ``\\ue836``→``ṝ``, ``\\ue807``→``ḷ``,
    ``\\ue808``→``ḹ`` and ``\\uf020``→space.
  """
  if not text:
    return text
  import unicodedata

  s = (
    text.replace("\ue835", "ṛ")
    .replace("\ue836", "ṝ")
    .replace("\ue807", "ḷ")
    .replace("\ue808", "ḹ")
    .replace("\uf020", " ")
  )
  # Combine TimesExtRoman/TimesNewRoman PUA underdots (\uf01f on m/M, \uf023..\uf02c on r/s/n/t/d/h/m/l)
  s = re.sub(r"([mM])\uf01f", lambda m: unicodedata.normalize("NFC", m.group(1) + "\u0323"), s)
  s = re.sub(
    r"([rsntdhmlRSNTDHML])[\uf023-\uf02c]",
    lambda m: unicodedata.normalize("NFC", m.group(1) + "\u0323"),
    s,
  )
  return unicodedata.normalize("NFC", s)


def extract_rawdict_with_gap_spaces(raw_dict: dict, *, gap_ratio: float = 0.14) -> str:
  """Reconstruct paragraph text from a PyMuPDF ``rawdict`` inserting spaces on inter-char gaps.

  Fixes justified or tightly kerned PDFs (such as EB Garamond in *Śaiva–Buddhist Encounters*)
  where PyMuPDF's default ``get_text("text")`` glues adjacent words together when horizontal
  word spacing drops below PyMuPDF's built-in heuristic.
  """
  import unicodedata
  blocks_out: List[str] = []
  for blk in raw_dict.get("blocks", []):
    if blk.get("type", 0) != 0:
      continue
    blk_lines: List[str] = []
    for ln in blk.get("lines", []):
      chars: List[Tuple[str, Tuple[float, float, float, float], float]] = []
      for sp in ln.get("spans", []):
        sz = float(sp.get("size", 10.0))
        for c in sp.get("chars") or ():
          chars.append((c["c"], c["bbox"], sz))
      buf: List[str] = []
      for idx, (ch, bb, sz) in enumerate(chars):
        if idx > 0 and ch != " " and buf and buf[-1] != " ":
          prev_bb = chars[idx - 1][1]
          gap = bb[0] - prev_bb[2]
          if gap > sz * gap_ratio:
            buf.append(" ")
        buf.append(ch)
      s = unicodedata.normalize("NFC", "".join(buf)).replace("\xa0", " ").strip()
      if s:
        blk_lines.append(s)
    if blk_lines:
      blocks_out.append("\n".join(blk_lines))
  return "\n\n".join(blocks_out)


def build_missing_tounicode_glyf_maps(pdf_path: str) -> Dict[str, Dict[str, str]]:
  """Recover ``{chr(gid): unicode_str}`` maps for embedded TrueType subsets lacking ``/ToUnicode``.

  When a PDF embeds both a working subset of a font family (with ``/ToUnicode`` and
  ``/FontFile2``) and another subset of the same font family without ``/ToUnicode``
  (e.g. ``NZXCGM+EBGaramond-Regular`` alongside ``CNRUNI+EBGaramond-Regular``), PyMuPDF
  emits raw glyph IDs as codepoints for the subset lacking ``/ToUnicode``. This helper
  matches flattened TrueType ``glyf`` outline signatures across subsets of the same
  normalized font name (and maps empty-outline positive-advance glyphs to ``" "``),
  returning ``{normalized_font_name: {chr(gid): unicode_str}}``.
  """
  import pikepdf
  from fontTools.ttLib import TTFont

  ref_sigs: Dict[str, Dict[tuple, str]] = {}
  missing_tts: Dict[str, List[TTFont]] = {}
  with pikepdf.open(pdf_path) as pdf:
    seen = set()
    for page in pdf.pages:
      res = page.get("/Resources")
      if not res or "/Font" not in res:
        continue
      for _, fref in res["/Font"].items():
        oid = fref.objgen
        if oid in seen:
          continue
        seen.add(oid)
        bf = str(fref.get("/BaseFont", ""))
        norm = strip_subset_prefix(bf.lstrip("/"))
        if not norm:
          continue
        desc = fref.get("/DescendantFonts")[0] if "/DescendantFonts" in fref else fref
        fd = desc.get("/FontDescriptor") if desc is not None else None
        ff2 = fd.get("/FontFile2") if fd is not None else None
        if ff2 is None:
          continue
        if "/ToUnicode" in fref:
          try:
            tt = TTFont(io.BytesIO(bytes(ff2.read_bytes())))
          except Exception:
            continue
          if "glyf" not in tt:
            continue
          raw_tu = bytes(fref["/ToUnicode"].read_bytes()).decode("latin1", errors="replace")
          c2u = _parse_tounicode_cmap(raw_tu)
          gnames = tt.getGlyphOrder()
          bucket = ref_sigs.setdefault(norm, {})
          for cid, u in c2u.items():
            if 0 <= cid < len(gnames):
              sig = flattened_glyf_signature(tt, gnames[cid])
              if sig and sig not in bucket:
                bucket[sig] = u
        else:
          try:
            tt = TTFont(io.BytesIO(bytes(ff2.read_bytes())))
          except Exception:
            continue
          if "glyf" in tt:
            missing_tts.setdefault(norm, []).append(tt)

  maps: Dict[str, Dict[str, str]] = {}
  for norm, tts in missing_tts.items():
    bucket = ref_sigs.get(norm)
    if not bucket:
      continue
    cmap: Dict[str, str] = {}
    space_candidates: set = set()
    non_empty_gids: set = set()
    for tt in tts:
      gnames = tt.getGlyphOrder()
      glyf = tt["glyf"]
      hmtx = tt["hmtx"].metrics if "hmtx" in tt else None
      for gid, gn in enumerate(gnames):
        if gid == 0:
          continue
        sig = flattened_glyf_signature(tt, gn)
        if sig:
          non_empty_gids.add(gid)
          if sig in bucket:
            cmap[chr(gid)] = bucket[sig]
        elif gn in glyf and getattr(glyf[gn], "numberOfContours", 0) == 0:
          adv = hmtx[gn][0] if (hmtx is not None and gn in hmtx) else 0
          if adv > 0:
            space_candidates.add(gid)
    for gid in space_candidates - non_empty_gids:
      cmap.setdefault(chr(gid), " ")
    if cmap:
      maps[norm] = cmap
  return maps


def build_egrantamil_map_from_pdf(pdf_path: str) -> Dict[str, str]:
  """Build a ``{char: decoded_str}`` map for embedded ``e-Grantamil`` fonts in a PDF."""
  import pikepdf
  from fontTools.ttLib import TTFont

  char_map: Dict[str, str] = {}
  with pikepdf.open(pdf_path) as pdf:
    seen = set()
    for page in pdf.pages:
      res = page.get("/Resources")
      if not res or "/Font" not in res:
        continue
      for _, fref in res["/Font"].items():
        oid = fref.objgen
        if oid in seen:
          continue
        seen.add(oid)
        bf = str(fref.get("/BaseFont", ""))
        if "grantamil" not in bf.lower():
          continue
        tu = fref.get("/ToUnicode")
        fd = fref.get("/FontDescriptor")
        ff2 = fd.get("/FontFile2") if fd is not None else None
        if tu is None or ff2 is None:
          continue
        gnames = TTFont(io.BytesIO(bytes(ff2.read_bytes()))).getGlyphOrder()
        raw = bytes(tu.read_bytes()).decode("latin1", errors="replace")
        for blk in re.findall(r"beginbfchar(.*?)endbfchar", raw, re.S):
          for src_hex, dst_hex in re.findall(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>", blk):
            cp = int(dst_hex, 16)
            gid = int(src_hex, 16) - 0x20 + 2
            if 0 <= gid < len(gnames):
              gn = gnames[gid]
              if gn in EGRANTAMIL_GLYPH_NAME_MAP:
                char_map[chr(cp)] = EGRANTAMIL_GLYPH_NAME_MAP[gn]
  return char_map


@dataclass(frozen=True)
class HiddenGlyphInfo:
  """A non-empty embedded glyph whose PDF ``ToUnicode`` CMap maps it to space."""
  obj_id: Tuple[int, int]
  base_font: str
  char_code_hex: str
  gid: int
  glyph_name: str
  num_contours: int


def detect_hidden_space_glyphs(pdf_path: str) -> List[HiddenGlyphInfo]:
  """Find embedded TrueType glyphs that have non-empty outlines but map to ``U+0020``."""
  import pikepdf
  from fontTools.ttLib import TTFont

  findings: List[HiddenGlyphInfo] = []
  with pikepdf.open(pdf_path) as pdf:
    seen = set()
    for page in pdf.pages:
      res = page.get("/Resources")
      if not res or "/Font" not in res:
        continue
      for _, fref in res["/Font"].items():
        oid = fref.objgen
        if oid in seen:
          continue
        seen.add(oid)
        tu = fref.get("/ToUnicode")
        fd = fref.get("/FontDescriptor")
        ff2 = fd.get("/FontFile2") if fd is not None else None
        if tu is None or ff2 is None:
          continue
        bf = str(fref.get("/BaseFont", ""))
        tt = TTFont(io.BytesIO(bytes(ff2.read_bytes())))
        gnames = tt.getGlyphOrder()
        glyf = tt["glyf"] if "glyf" in tt else None
        if glyf is None:
          continue
        raw = bytes(tu.read_bytes()).decode("latin1", errors="replace")
        for blk in re.findall(r"beginbfchar(.*?)endbfchar", raw, re.S):
          for src_hex, dst_hex in re.findall(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>", blk):
            cp = int(dst_hex, 16)
            if cp != 0x0020:
              continue
            gid = int(src_hex, 16) - 0x20 + 2
            if not (0 <= gid < len(gnames)):
              continue
            gn = gnames[gid]
            glyph = glyf[gn] if gn in glyf else None
            n_contours = getattr(glyph, "numberOfContours", 0) if glyph is not None else 0
            if n_contours != 0:
              findings.append(HiddenGlyphInfo(
                obj_id=oid,
                base_font=bf,
                char_code_hex=src_hex,
                gid=gid,
                glyph_name=gn,
                num_contours=n_contours,
              ))
  return findings


@dataclass
class ExtractedSpan:
  font: str
  size: float
  flags: int
  text: str
  bbox: Tuple[float, float, float, float]

  @property
  def is_bold(self) -> bool:
    return bool(self.flags & 16) or "bold" in self.font.lower()


@dataclass
class ExtractedLine:
  text: str
  bbox: Tuple[float, float, float, float]
  spans: List[ExtractedSpan] = field(default_factory=list)

  @property
  def primary_font(self) -> str:
    if not self.spans:
      return ""
    return max(self.spans, key=lambda s: len(s.text.strip())).font

  @property
  def max_size(self) -> float:
    return max((s.size for s in self.spans), default=0.0)

  @property
  def is_bold(self) -> bool:
    non_empty = [s for s in self.spans if s.text.strip()]
    return bool(non_empty) and all(s.is_bold for s in non_empty)



def _span_from_dict(d):
  return ExtractedSpan(font=d["font"], size=float(d["size"]), flags=int(d["flags"]), text=d["text"], bbox=tuple(d["bbox"]))

def _line_from_dict(d):
  return ExtractedLine(text=d["text"], bbox=tuple(d["bbox"]), spans=[_span_from_dict(s) for s in d.get("spans", [])])

def _line_to_dict(ln):
  return {
    "text": ln.text,
    "bbox": tuple(ln.bbox),
    "spans": [{"font": s.font, "size": s.size, "flags": s.flags, "text": s.text, "bbox": tuple(s.bbox)} for s in getattr(ln, "spans", [])],
  }


def merge_same_y_lines(
  lines: Sequence[ExtractedLine],
  y_tolerance: float = 3.0,
) -> List[ExtractedLine]:
  """Merge :class:`ExtractedLine` items that lie on the same visual text row."""
  try:
    from doc_curation._core import pdf_font_decoder_merge_same_y_lines_data
    out = pdf_font_decoder_merge_same_y_lines_data([_line_to_dict(ln) for ln in lines], y_tolerance)
    return [_line_from_dict(d) for d in out]
  except Exception:
    if not lines:
      return []
    rows: List[List[ExtractedLine]] = []
    for ln in lines:
      if not ln.text.strip():
        continue
      y_mid = 0.5 * (ln.bbox[1] + ln.bbox[3])
      placed = False
      for row in rows:
        ref_y = 0.5 * (row[0].bbox[1] + row[0].bbox[3])
        if abs(y_mid - ref_y) <= y_tolerance:
          row.append(ln)
          placed = True
          break
      if not placed:
        rows.append([ln])
    rows.sort(key=lambda r: min(x.bbox[1] for x in r))
    merged: List[ExtractedLine] = []
    for row in rows:
      row.sort(key=lambda x: x.bbox[0])
      spans: List[ExtractedSpan] = []
      parts: List[str] = []
      for idx, ln in enumerate(row):
        if idx > 0:
          prev = row[idx - 1]
          gap = ln.bbox[0] - prev.bbox[2]
          if gap > 1.0 and not parts[-1].endswith(" ") and not ln.text.startswith(" "):
            parts.append(" ")
        parts.append(ln.text)
        spans.extend(ln.spans)
      bbox = (
        min(x.bbox[0] for x in row),
        min(x.bbox[1] for x in row),
        max(x.bbox[2] for x in row),
        max(x.bbox[3] for x in row),
      )
      merged.append(ExtractedLine(text="".join(parts), bbox=bbox, spans=spans))
    return merged


def dedupe_overlapping_spans(
  lines: Sequence[ExtractedLine],
  *,
  coord_bucket: float = 4.0,
) -> List[ExtractedLine]:
  """Remove drop-shadow / double-printed identical spans common on title pages."""
  try:
    from doc_curation._core import pdf_font_decoder_dedupe_overlapping_spans_data
    out = pdf_font_decoder_dedupe_overlapping_spans_data([_line_to_dict(ln) for ln in lines], coord_bucket)
    return [_line_from_dict(d) for d in out]
  except Exception:
    seen = set()
    out: List[ExtractedLine] = []
    for ln in lines:
      kept: List[ExtractedSpan] = []
      for sp in ln.spans:
        stripped = sp.text.strip()
        if stripped:
          key = (round(sp.bbox[0] / coord_bucket), round(sp.bbox[1] / coord_bucket), stripped)
          if key in seen:
            continue
          seen.add(key)
        kept.append(sp)
      if kept:
        parts: List[str] = []
        for idx, sp in enumerate(kept):
          if idx > 0:
            gap = sp.bbox[0] - kept[idx - 1].bbox[2]
            if gap > 2.5 and parts and not parts[-1].endswith(" ") and not sp.text.startswith(" "):
              parts.append(" ")
          parts.append(sp.text)
        bbox = (
          min(s.bbox[0] for s in kept),
          min(s.bbox[1] for s in kept),
          max(s.bbox[2] for s in kept),
          max(s.bbox[3] for s in kept),
        )
        out.append(ExtractedLine(text="".join(parts), bbox=bbox, spans=kept))
    return out


def merge_orphan_superscript_lines(
  lines: Sequence[ExtractedLine],
  *,
  max_sup_size: float = 13.5,
  min_body_size: float = 16.5,
  max_y_gap: float = 9.0,
) -> List[ExtractedLine]:
  """Merge standalone superscript footnote-number lines into the following body line at ``x0``."""
  try:
    from doc_curation._core import pdf_font_decoder_merge_orphan_superscript_lines_data
    out = pdf_font_decoder_merge_orphan_superscript_lines_data([_line_to_dict(ln) for ln in lines], max_sup_size, min_body_size, max_y_gap)
    return [_line_from_dict(d) for d in out]
  except Exception:
    out: List[ExtractedLine] = []
    i = 0
    n = len(lines)
    while i < n:
      ln = lines[i]
      txt = ln.text.strip()
      if (
        i + 1 < n
        and len(ln.spans) == 1
        and ln.spans[0].size <= max_sup_size
        and re.fullmatch(r"\d{1,2}", txt)
        and 0.0 <= (lines[i + 1].bbox[1] - ln.bbox[1]) <= max_y_gap
        and lines[i + 1].max_size >= min_body_size
      ):
        nxt = lines[i + 1]
        merged_spans = sorted(list(nxt.spans) + [ln.spans[0]], key=lambda s: s.bbox[0])
        parts: List[str] = []
        for idx, sp in enumerate(merged_spans):
          if idx > 0:
            gap = sp.bbox[0] - merged_spans[idx - 1].bbox[2]
            if gap > 2.5 and parts and not parts[-1].endswith(" ") and not sp.text.startswith(" "):
              parts.append(" ")
          parts.append(sp.text)
        bbox = (
          min(s.bbox[0] for s in merged_spans),
          min(s.bbox[1] for s in merged_spans),
          max(s.bbox[2] for s in merged_spans),
          max(s.bbox[3] for s in merged_spans),
        )
        out.append(ExtractedLine(text="".join(parts), bbox=bbox, spans=merged_spans))
        i += 2
        continue
      out.append(ln)
      i += 1
    return out


def unwrap_two_up_lines(
  lines: Sequence[ExtractedLine],
  split_x: float,
  *,
  y_tolerance: Optional[float] = None,
) -> Tuple[List[ExtractedLine], List[ExtractedLine]]:
  """Split lines from a wide 2-up spread at ``split_x`` into left and right pages."""
  try:
    from doc_curation._core import pdf_font_decoder_unwrap_two_up_lines_data
    left, right = pdf_font_decoder_unwrap_two_up_lines_data([_line_to_dict(ln) for ln in lines], float(split_x))
    left_lines = [_line_from_dict(d) for d in left]
    right_lines = [_line_from_dict(d) for d in right]
  except Exception:
    left_lines = []
    right_lines = []
    for ln in lines:
      if not ln.spans:
        mid_x = 0.5 * (ln.bbox[0] + ln.bbox[2])
        if mid_x < split_x:
          left_lines.append(ln)
        else:
          b = ln.bbox
          right_lines.append(ExtractedLine(text=ln.text, bbox=(b[0] - split_x, b[1], b[2] - split_x, b[3]), spans=[]))
        continue
      lsp=[]; rsp=[]
      for sp in ln.spans:
        mid_x = 0.5 * (sp.bbox[0] + sp.bbox[2])
        if mid_x < split_x:
          lsp.append(sp)
        else:
          rsp.append(ExtractedSpan(font=sp.font,size=sp.size,flags=sp.flags,text=sp.text,bbox=(sp.bbox[0]-split_x,sp.bbox[1],sp.bbox[2]-split_x,sp.bbox[3])))
      if lsp:
        bbox=(min(s.bbox[0] for s in lsp),min(s.bbox[1] for s in lsp),max(s.bbox[2] for s in lsp),max(s.bbox[3] for s in lsp))
        left_lines.append(ExtractedLine(text="".join(s.text for s in lsp), bbox=bbox, spans=lsp))
      if rsp:
        bbox=(min(s.bbox[0] for s in rsp),min(s.bbox[1] for s in rsp),max(s.bbox[2] for s in rsp),max(s.bbox[3] for s in rsp))
        right_lines.append(ExtractedLine(text="".join(s.text for s in rsp), bbox=bbox, spans=rsp))
  if y_tolerance is not None:
    left_lines = merge_same_y_lines(left_lines, y_tolerance=y_tolerance)
    right_lines = merge_same_y_lines(right_lines, y_tolerance=y_tolerance)
  return left_lines, right_lines

def dedupe_fake_bold_lines(
  lines: Sequence[ExtractedLine],
  *,
  x_tolerance: float = 3.0,
  y_tolerance: float = 2.5,
) -> List[ExtractedLine]:
  """Drop Word/LibreOffice fake-bold overprinted duplicate spans BEFORE ``merge_same_y_lines``.

  When a PDF emulates bold by printing identical text 2–4× with ~0.2–2pt horizontal/vertical
  offsets across separate lines, deduplicating spans with identical stripped text within
  ``(x_tolerance, y_tolerance)`` prevents fused repetitions like ``अवतारिकाअवतारिका``.
  """
  seen: List[Tuple[str, float, float]] = []
  out: List[ExtractedLine] = []
  for ln in lines:
    if not ln.spans:
      out.append(ln)
      continue
    kept: List[ExtractedSpan] = []
    for sp in ln.spans:
      st = sp.text.strip()
      if not st:
        kept.append(sp)
        continue
      x0, y0 = sp.bbox[0], sp.bbox[1]
      if any(t == st and abs(x0 - sx) <= x_tolerance and abs(y0 - sy) <= y_tolerance for t, sx, sy in seen):
        continue
      seen.append((st, x0, y0))
      kept.append(sp)
    if kept:
      txt = "".join(s.text for s in kept)
      if txt.strip():
        bbox = (
          min(s.bbox[0] for s in kept),
          min(s.bbox[1] for s in kept),
          max(s.bbox[2] for s in kept),
          max(s.bbox[3] for s in kept),
        )
        out.append(ExtractedLine(text=txt, bbox=bbox, spans=kept))
  return out


def filter_diagonal_watermark_lines(
  lines: Sequence[ExtractedLine],
  *,
  max_line_height: Optional[float] = 80.0,
  watermark_substrings: Sequence[str] = (),
) -> List[ExtractedLine]:
  """Drop diagonal/overlay watermark spans and lines BEFORE ``merge_same_y_lines``.

  Rotated/diagonal watermark banners (e.g. copyright overlays spanning the page)
  have a large vertical bounding-box height (typically ``> 80pt``) whose vertical
  midpoint can coincide with a real body line. Filtering them *before*
  :func:`merge_same_y_lines` ensures no body line is ever merged onto a watermark
  and lost.
  """
  needles = tuple(s.lower() for s in watermark_substrings if s)
  kept: List[ExtractedLine] = []
  for ln in lines:
    if max_line_height is not None and (ln.bbox[3] - ln.bbox[1]) > max_line_height:
      continue
    if needles:
      if ln.spans:
        clean_spans = [
          sp for sp in ln.spans
          if not any(n in sp.text.lower() for n in needles)
          and (max_line_height is None or (sp.bbox[3] - sp.bbox[1]) <= max_line_height)
        ]
        if not clean_spans:
          continue
        txt = "".join(sp.text for sp in clean_spans)
        if not txt.strip() or any(n in txt.lower() for n in needles):
          continue
        bbox = (
          min(sp.bbox[0] for sp in clean_spans),
          min(sp.bbox[1] for sp in clean_spans),
          max(sp.bbox[2] for sp in clean_spans),
          max(sp.bbox[3] for sp in clean_spans),
        )
        kept.append(ExtractedLine(text=txt, bbox=bbox, spans=clean_spans))
        continue
      if any(n in ln.text.lower() for n in needles):
        continue
    kept.append(ln)
  return kept


def unwrap_two_up_lines(
  lines: Sequence[ExtractedLine],
  split_x: float,
  *,
  y_tolerance: Optional[float] = None,
) -> Tuple[List[ExtractedLine], List[ExtractedLine]]:
  """Split lines from a wide 2-up spread at ``split_x`` into left and right pages.

  Spans whose horizontal midpoint lies left of ``split_x`` go to the left page;
  spans at or right of ``split_x`` go to the right page with their ``x`` coordinates
  shifted by ``-split_x``. Each half is sorted top-to-bottom (and optionally merged
  by ``y_tolerance`` independently so text never merges across the center gutter).
  """
  left_lines: List[ExtractedLine] = []
  right_lines: List[ExtractedLine] = []

  def _shift_span(sp: ExtractedSpan, dx: float) -> ExtractedSpan:
    b = sp.bbox
    return ExtractedSpan(
      font=sp.font,
      size=sp.size,
      flags=sp.flags,
      text=sp.text,
      bbox=(b[0] + dx, b[1], b[2] + dx, b[3]),
    )

  def _bbox_of(sps: Sequence[ExtractedSpan]) -> Tuple[float, float, float, float]:
    return (
      min(s.bbox[0] for s in sps),
      min(s.bbox[1] for s in sps),
      max(s.bbox[2] for s in sps),
      max(s.bbox[3] for s in sps),
    )

  for ln in lines:
    if not ln.spans:
      mid_x = 0.5 * (ln.bbox[0] + ln.bbox[2])
      if mid_x < split_x:
        left_lines.append(ln)
      else:
        b = ln.bbox
        right_lines.append(
          ExtractedLine(text=ln.text, bbox=(b[0] - split_x, b[1], b[2] - split_x, b[3]), spans=[])
        )
      continue
    l_sps = [sp for sp in ln.spans if 0.5 * (sp.bbox[0] + sp.bbox[2]) < split_x]
    r_sps = [_shift_span(sp, -split_x) for sp in ln.spans if 0.5 * (sp.bbox[0] + sp.bbox[2]) >= split_x]
    if l_sps:
      left_lines.append(
        ExtractedLine(text="".join(s.text for s in l_sps), bbox=_bbox_of(l_sps), spans=l_sps)
      )
    if r_sps:
      right_lines.append(
        ExtractedLine(text="".join(s.text for s in r_sps), bbox=_bbox_of(r_sps), spans=r_sps)
      )

  if y_tolerance is not None:
    left_lines = merge_same_y_lines(left_lines, y_tolerance=y_tolerance)
    right_lines = merge_same_y_lines(right_lines, y_tolerance=y_tolerance)
  else:
    left_lines.sort(key=lambda ln: (ln.bbox[1], ln.bbox[0]))
    right_lines.sort(key=lambda ln: (ln.bbox[1], ln.bbox[0]))
  return left_lines, right_lines


_ANON_PS_FONT_RE = re.compile(r"^TT[0-9A-Fa-f]{2,12}[tToO]00$")
_EN_STOPWORDS = frozenset({
  "the", "and", "of", "to", "in", "is", "for", "that", "with", "this", "from", "are",
  "which", "their", "have", "been", "will", "not", "all", "his", "her", "our", "who",
  "lord", "sri", "swami", "table", "contents", "introduction", "chapter", "page",
})
_SUNTOMMY_HIGH_CHARS = frozenset("ÜÝÞßàáâãäåæèêëìíîïðñòóôõö÷øùûüÿ£ª«¬¡‚ƒ„…†‡ˆ‰Š‹Œ˜™š›œŸ")
_SUNTOMMY_DISJOINT = frozenset("£ª¬‚ƒˆ‰Š‹˜™œŸèêîïðñòóõù")
_TSCII_HIGH_CHARS = frozenset("¡¢£¤¥¦§¨ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþ‚ƒ„…†‡ˆ‰Š‹Œ")
_TSCII_DISJOINT = frozenset("¢¦§¨¸º¾ÀÁÂÃÄÅÇÉìý")
_SANSKRIT99_MARKERS = frozenset("ï»›ù&<>àáÉÊÌÍÎÏÑÓÔÖ×ØÙÚÛÜÝÞß")
_MYLAI_SRI_PULLI_RE = re.compile(r"[kctpmnrlyvsz]f(?:\b|[^a-z])")
_MYLAI_SRI_GLYPHS = frozenset("^\\[]{}@`")


def is_anonymous_ps_font(font_name: str) -> bool:
  """Return True for anonymous Windows PostScript-driver font names like ``TTE1328A90t00`` / ``TT295t00``."""
  base = strip_subset_prefix(font_name)
  return bool(_ANON_PS_FONT_RE.fullmatch(base))


def detect_anonymous_legacy_font(sample_text: str) -> Optional[str]:
  """Infer the legacy Indic encoding of an anonymous PostScript ``TT*`` font from its text sample.

  Returns one of ``"sanskrit99"``, ``"mylai_sri"``, ``"tscii"``, ``"suntommy"``, or ``None``
  when the sample is plain English/ASCII or ambiguous. Conservative thresholds prevent false
  positives on ordinary English fonts emitted as ``TTE*t00``.
  """
  if not sample_text:
    return None
  non_ws = [c for c in sample_text if not c.isspace()]
  n = len(non_ws)
  if n < 6:
    return None
  # Never re-decode text that already contains Indic Unicode scripts or control-byte corruption.
  if any(0x0900 <= ord(c) <= 0x0D7F for c in non_ws):
    return None
  ctl_ratio = sum(1 for c in non_ws if ord(c) < 0x20 or (0x80 <= ord(c) <= 0x9F)) / n
  if ctl_ratio > 0.03:
    return None

  # Check high-byte Tamil encodings first (SunTommy/STMZH vs TSCII 1.7)
  high_chars = [c for c in non_ws if ord(c) >= 0xA0 or c in "‚ƒ„…†‡ˆ‰Š‹Œ˜™š›œŸ"]
  high_ratio = len(high_chars) / n
  if high_ratio >= 0.35:
    st_hits = sum(1 for c in non_ws if c in _SUNTOMMY_HIGH_CHARS)
    st_disjoint = sum(1 for c in non_ws if c in _SUNTOMMY_DISJOINT)
    ts_hits = sum(1 for c in non_ws if c in _TSCII_HIGH_CHARS)
    ts_disjoint = sum(1 for c in non_ws if c in _TSCII_DISJOINT)
    if st_disjoint > ts_disjoint and st_disjoint >= 2 and st_hits / n >= 0.35:
      return "suntommy"
    if ts_disjoint > st_disjoint and ts_disjoint >= 2 and ts_hits / n >= 0.35:
      return "tscii"

  # Reject ordinary English prose before testing 7-bit/hybrid ASCII encodings
  words = [w.lower() for w in re.findall(r"[A-Za-z]{2,}", sample_text)]
  if len(words) >= 4:
    en_ratio = sum(1 for w in words if w in _EN_STOPWORDS) / len(words)
    if en_ratio >= 0.12:
      return None

  # Sanskrit99 signature: characteristic Latin-1/punctuation conjuncts & visarga/anusvara patterns
  s99_char_hits = sum(1 for c in non_ws if c in _SANSKRIT99_MARKERS)
  s99_lex = (
    ("ïI" in sample_text)
    or ("nm>" in sample_text)
    or ("Aae<" in sample_text)
    or bool(re.search(r"[a-zA-Z][mtn]!", sample_text))
    or bool(re.search(r"[a-zA-Z]R[a-zA-Z>]", sample_text))
  )
  if s99_lex and (s99_char_hits >= 2 or "ïI" in sample_text or "nm>" in sample_text):
    return "sanskrit99"

  # Mylai-Sri 7-bit Tamil signature: consonant+f pulli clusters + Tamil glyph chars
  pulli_hits = len(_MYLAI_SRI_PULLI_RE.findall(sample_text))
  mylai_glyph_hits = sum(1 for c in non_ws if c in _MYLAI_SRI_GLYPHS)
  if (pulli_hits >= 2 and mylai_glyph_hits >= 1) or (
    "tiR" in sample_text and (pulli_hits >= 1 or mylai_glyph_hits >= 1)
  ):
    return "mylai_sri"

  return None


class PdfFontExtractor:
  """Font-aware PDF text extractor dispatching spans to ``indic_transliteration.font_converter``."""

  def __init__(
    self,
    pdf_path: str,
    font_paths: Optional[Dict[str, str]] = None,
    extra_font_dirs: Sequence[str] = (),
    strip_zero_width_spaces: bool = True,
    merge_same_y_tolerance: Optional[float] = None,
    min_char_gap_space: Optional[float] = None,
    custom_span_decoder: Optional[Callable[[int, str, str], Optional[str]]] = None,
    normalize_rotation: bool = True,
    max_line_height: Optional[float] = None,
    watermark_substrings: Sequence[str] = (),
  ):
    self.pdf_path = str(pdf_path)
    self.extra_font_dirs = tuple(extra_font_dirs)
    self.strip_zero_width_spaces = strip_zero_width_spaces
    self.merge_same_y_tolerance = merge_same_y_tolerance
    self.min_char_gap_space = min_char_gap_space
    self.custom_span_decoder = custom_span_decoder
    self.normalize_rotation = normalize_rotation
    self.max_line_height = max_line_height
    self.watermark_substrings = tuple(watermark_substrings)
    self._pua_maps: Dict[str, Dict[str, str]] = {}
    self._explicit_font_paths: Dict[str, str] = {
      normalize_font_family(k).lower(): v for k, v in (font_paths or {}).items()
    }
    self._egrantamil_map: Optional[Dict[str, str]] = None
    self._macroman_shree_dev7_pages: Optional[Dict[int, set]] = None
    self._anon_font_families: Optional[Dict[str, Optional[str]]] = None
    self._checked_fonts: set = set()

  def _get_macroman_shree_dev7_pages(self) -> Dict[int, set]:
    """Lazily map 0-based page index -> base font names using MacRoman ``/Differences`` for SHREE-DEV7."""
    if self._macroman_shree_dev7_pages is not None:
      return self._macroman_shree_dev7_pages
    out: Dict[int, set] = {}
    try:
      import pikepdf

      _MAC_MARKERS = {"/lessequal", "/Omega", "/approxequal", "/lozenge", "/fraction"}
      with pikepdf.open(self.pdf_path) as pdf:
        for pi, pg in enumerate(pdf.pages):
          fonts = set()
          for _, fref in pg.get("/Resources", {}).get("/Font", {}).items():
            bf = strip_subset_prefix(str(fref.get("/BaseFont", "")).lstrip("/"))
            if not self._is_shree_dev7_font(bf):
              continue
            enc = fref.get("/Encoding")
            if isinstance(enc, pikepdf.Dictionary) and "/Differences" in enc:
              diffs = {str(x) for x in enc["/Differences"] if isinstance(x, pikepdf.Name)}
              if diffs & _MAC_MARKERS:
                fonts.add(bf)
          if fonts:
            out[pi] = fonts
    except Exception:
      pass
    self._macroman_shree_dev7_pages = out
    return out

  @staticmethod
  def _macroman_to_cp1252(text: str, *, is_0701: bool = False) -> str:
    """Remap pre-1998 MacRoman-decoded SHREE-DEV7 characters back to Windows-1252 codepoints."""
    # Pre-SHREE-DEV7-0708 MacRoman SHREE-DEV-0701 maps 0x91/0x92/0xb6 to ङ्क/ङ्ख/ङ्म.
    if is_0701:
      text = text.replace("ë>", "ङ्क").replace("ë", "ङ्क").replace("í", "ङ्ख").replace("¶", "ङ्म")
    out = []
    for ch in text:
      if ord(ch) < 128 or (0x0900 <= ord(ch) <= 0x097F):
        out.append(ch)
      elif ch == "\u00a4":
        # Pre-1998 Mac OS 8.0 MacRoman mapped byte 0xDB to /currency (¤), which is cp1252 'Û' (द्व).
        out.append("Û")
      else:
        try:
          out.append(ch.encode("mac_roman").decode("cp1252", errors="replace"))
        except Exception:
          out.append(ch)
    return "".join(out)

  def _get_pua_map(self, font_name: str) -> Optional[Dict[str, str]]:
    fam = normalize_font_family(font_name).lower()
    if fam in self._pua_maps:
      return self._pua_maps[fam]
    if fam in self._checked_fonts:
      return None
    self._checked_fonts.add(fam)

    fpath = self._explicit_font_paths.get(fam) or find_system_font(font_name, self.extra_font_dirs)
    if fpath:
      try:
        pmap = build_opentype_devanagari_pua_map(fpath)
        if pmap:
          self._pua_maps[fam] = pmap
          logger.info("Loaded OpenType Devanagari PUA map (%d glyphs) for %s from %s",
                      len(pmap), font_name, fpath)
          return pmap
      except Exception as exc:
        logger.warning("Failed to build OpenType PUA map for %s (%s): %s", font_name, fpath, exc)
    pmap = self._get_embedded_pua_map(font_name)
    if pmap:
      self._pua_maps[fam] = pmap
      return pmap
    return None

  def _get_embedded_pua_map(self, font_name: str) -> Optional[Dict[str, str]]:
    """Build an OpenType Devanagari PUA map from an embedded TTF (e.g. ``CIDFont+F3``)."""
    import io
    import os
    import tempfile

    if not os.path.exists(self.pdf_path):
      return None
    target_base = strip_subset_prefix(font_name)
    try:
      import pymupdf
      from fontTools.ttLib import TTFont
    except Exception:
      return None

    try:
      with pymupdf.open(self.pdf_path) as doc:
        seen_xrefs: set = set()
        for pg in doc:
          for f in pg.get_fonts(full=True):
            xref, bn = f[0], f[3]
            if xref in seen_xrefs:
              continue
            seen_xrefs.add(xref)
            if bn != font_name and strip_subset_prefix(bn) != target_base:
              continue
            _, ext, _, buf = doc.extract_font(xref)
            if ext != "ttf" or not buf:
              continue
            tt = TTFont(io.BytesIO(buf))
            cmap = tt.getBestCmap() or {}
            has_pua = any(0xE000 <= cp <= 0xF8FF for cp in cmap)
            if has_pua and "GSUB" in tt:
              tmp_fd, tmp_path = tempfile.mkstemp(suffix=".ttf")
              try:
                os.write(tmp_fd, buf)
                os.close(tmp_fd)
                pmap = build_opentype_devanagari_pua_map(tmp_path)
                if pmap:
                  logger.info(
                    "Loaded OpenType Devanagari PUA map (%d glyphs) for %s from embedded TTF (xref=%d)",
                    len(pmap), font_name, xref,
                  )
                  return pmap
              finally:
                if os.path.exists(tmp_path):
                  os.remove(tmp_path)
            if "name" in tt:
              for rec in tt["name"].names:
                if rec.nameID in (6, 1):
                  try:
                    sys_path = find_system_font(rec.toUnicode(), self.extra_font_dirs)
                  except Exception:
                    sys_path = None
                  if sys_path:
                    pmap = build_opentype_devanagari_pua_map(sys_path)
                    if pmap:
                      logger.info(
                        "Loaded OpenType Devanagari PUA map (%d glyphs) for %s via embedded name %s (%s)",
                        len(pmap), font_name, rec.toUnicode(), sys_path,
                      )
                      return pmap
    except Exception as exc:
      logger.warning("Failed to inspect embedded TTF for %s in %s: %s", font_name, self.pdf_path, exc)
    return None

  def _get_egrantamil_map(self) -> Dict[str, str]:
    if self._egrantamil_map is None:
      self._egrantamil_map = build_egrantamil_map_from_pdf(self.pdf_path)
    return self._egrantamil_map

  @staticmethod
  def _is_inai_tamil_font(font_name: str) -> bool:
    return matches_font_family(font_name, INAI_FONT_FAMILIES)

  @staticmethod
  def _is_mylai_sri_font(font_name: str) -> bool:
    return matches_font_family(font_name, MYLAI_SRI_FONT_FAMILIES)

  @staticmethod
  def _is_adhawin_tamil_font(font_name: str) -> bool:
    return matches_font_family(font_name, ADHAWIN_FONT_FAMILIES)

  @staticmethod
  def _is_tm_tt_tamil_font(font_name: str) -> bool:
    return matches_font_family(font_name, TM_TT_FONT_FAMILIES)

  @staticmethod
  def _is_bamini_tamil_font(font_name: str) -> bool:
    return matches_font_family(font_name, BAMINI_FONT_FAMILIES)

  @staticmethod
  def _is_vanavil_tamil_font(font_name: str) -> bool:
    return matches_font_family(font_name, VANAVIL_FONT_FAMILIES)

  @staticmethod
  def _is_suntommy_tamil_font(font_name: str) -> bool:
    return matches_font_family(font_name, SUNTOMMY_FONT_FAMILIES)

  def _resolve_anonymous_font_family(self, font_name: str, fallback_sample: str = "") -> Optional[str]:
    """Lazily infer the legacy encoding family of an anonymous PostScript ``TT*`` font."""
    base = strip_subset_prefix(font_name)
    if not _ANON_PS_FONT_RE.fullmatch(base):
      return None
    if self._anon_font_families is None:
      detected: Dict[str, Optional[str]] = {}
      try:
        import os
        if os.path.exists(self.pdf_path):
          import pymupdf
          samples: Dict[str, List[str]] = {}
          sample_lens: Dict[str, int] = {}
          with pymupdf.open(self.pdf_path) as doc:
            step = max(1, len(doc) // 40)
            for p_idx in range(0, len(doc), step):
              for block in doc[p_idx].get_text("dict").get("blocks", []):
                if block.get("type", 0) != 0:
                  continue
                for line in block.get("lines", []):
                  for sp in line.get("spans", []):
                    bf = strip_subset_prefix(sp.get("font", ""))
                    if not _ANON_PS_FONT_RE.fullmatch(bf):
                      continue
                    if sample_lens.get(bf, 0) >= 600:
                      continue
                    st = sp.get("text", "").strip()
                    if st:
                      samples.setdefault(bf, []).append(st)
                      sample_lens[bf] = sample_lens.get(bf, 0) + len(st)
          for bf, parts in samples.items():
            detected[bf] = detect_anonymous_legacy_font(" ".join(parts))
      except Exception:
        pass
      self._anon_font_families = detected
    if base in self._anon_font_families:
      return self._anon_font_families[base]
    # Standalone decode_span_text() call without an on-disk PDF: inspect span text directly.
    return detect_anonymous_legacy_font(fallback_sample)

  @staticmethod
  def _is_shusha_font(font_name: str) -> bool:
    return matches_font_family(font_name, SHUSHA_FONT_FAMILIES)

  @staticmethod
  def _is_tam_font(font_name: str) -> bool:
    return matches_font_family(font_name, TAM_FONT_FAMILIES)

  @staticmethod
  def _is_egrantamil_font(font_name: str) -> bool:
    return matches_font_family(font_name, ("grantamil",))

  @staticmethod
  def _is_krutidev_font(font_name: str) -> bool:
    return matches_font_family(font_name, KRUTIDEV_FONT_FAMILIES)

  @staticmethod
  def _is_dv_tt_font(font_name: str) -> bool:
    return matches_font_family(font_name, DV_TT_FONT_FAMILIES, exclude=("advtt",))

  @staticmethod
  def _is_sd_tt_font(font_name: str) -> bool:
    return matches_font_family(font_name, SD_TT_FONT_FAMILIES)

  @staticmethod
  def _is_shree_dev7_font(font_name: str) -> bool:
    return matches_font_family(font_name, SHREE_DEV7_FONT_FAMILIES)

  @staticmethod
  def _is_neo_devanagari_font(font_name: str) -> bool:
    return matches_font_family(font_name, NEO_DEVANAGARI_FONT_FAMILIES)

  @staticmethod
  def _is_sanskrit99_font(font_name: str) -> bool:
    return matches_font_family(font_name, SANSKRIT99_FONT_FAMILIES)

  @staticmethod
  def _is_sanskrit98_font(font_name: str) -> bool:
    return matches_font_family(font_name, SANSKRIT98_FONT_FAMILIES)

  @staticmethod
  def _is_aps_dv_font(font_name: str) -> bool:
    return matches_font_family(font_name, APS_DV_FONT_FAMILIES)

  @staticmethod
  def _is_anu_telugu_font(font_name: str) -> bool:
    return matches_font_family(font_name, ANU_TELUGU_FONT_FAMILIES)

  @staticmethod
  def _is_walkman_chanakya_font(font_name: str) -> bool:
    return matches_font_family(font_name, WALKMAN_CHANAKYA_FONT_FAMILIES)

  @staticmethod
  def _is_chanakya_font(font_name: str) -> bool:
    return matches_font_family(
      font_name,
      CHANAKYA_FONT_FAMILIES,
      exclude=("walkman", "bbtuni", "dv-", "dv1-", "neonatraj"),
    )

  @staticmethod
  def _is_balaram_font(font_name: str) -> bool:
    return matches_font_family(font_name, BALARAM_FONT_FAMILIES)

  @staticmethod
  def _is_south_asia_roman_font(font_name: str) -> bool:
    return matches_font_family(font_name, SOUTH_ASIA_ROMAN_FONT_FAMILIES)

  @staticmethod
  def _is_transindic_font(font_name: str) -> bool:
    return matches_font_family(font_name, TRANSINDIC_FONT_FAMILIES)

  def _is_combining_or_reph(self, ch: str, pmap: Optional[Dict[str, str]]) -> bool:
    cp = ord(ch)
    # Note: U+093F (short-i matra) sits visually BEFORE its syllable in OpenType
    # PDF streams, so a horizontal gap before U+093F IS a real word space!
    if cp == 0x093F:
      return False
    if (
      (0x0900 <= cp <= 0x0903)
      or (0x093C <= cp <= 0x094D)
      or (0x0951 <= cp <= 0x0954)
      or cp in (0x0962, 0x0963)
      or (0x0C82 <= cp <= 0x0C83)
      or (0x0CBE <= cp <= 0x0CCD)
      or (0x0CD5 <= cp <= 0x0CD6)
    ):
      return True
    if pmap and ch in pmap:
      val = pmap[ch]
      if _REPH_SENTINEL in val or _VATTU_SENTINEL in val:
        return True
      if len(val) == 1 and ord(val) != 0x093F and (0x093C <= ord(val) <= 0x094D or 0x0900 <= ord(val) <= 0x0903):
        return True
    return False

  @staticmethod
  def _transform_bbox(bbox: Tuple[float, float, float, float], rot_matrix) -> Tuple[float, float, float, float]:
    if rot_matrix is None:
      return tuple(bbox)
    import pymupdf
    r = pymupdf.Rect(bbox) * rot_matrix
    return (float(r.x0), float(r.y0), float(r.x1), float(r.y1))

  def _extract_span_raw_text(self, span: dict, font_name: str = "", rot_matrix=None) -> str:
    chars = span.get("chars")
    if not chars:
      return span.get("text", "")
    has_deva_reph = any(
      chars[i]["c"] == "\u0930" and i + 1 < len(chars) and chars[i + 1]["c"] == "\u094d"
      for i in range(len(chars) - 1)
    )
    if not self.strip_zero_width_spaces and self.min_char_gap_space is None and not has_deva_reph:
      return "".join(c["c"] for c in chars)
    pmap = self._get_pua_map(font_name) if (self.min_char_gap_space is not None and font_name) else None
    out = []
    n = len(chars)
    bboxes = [self._transform_bbox(c["bbox"], rot_matrix) for c in chars]
    prev_x1: Optional[float] = None
    i = 0
    while i < n:
      ch = chars[i]["c"]
      x0, _, x1, _ = bboxes[i]
      if (
        self.strip_zero_width_spaces
        and ch == " "
        and i + 1 < n
        and abs(x0 - bboxes[i + 1][0]) < 0.5
      ):
        i += 1
        continue
      # XeLaTeX/OpenType Devanagari PDFs (e.g. Sanskrit2003) map the visually post-base
      # zero-width reph glyph to literal 'र'+'्' (x1 - x0 < 0.5) AFTER the host syllable,
      # whereas a real word-final 'र्' has a full consonant advance width. Convert only
      # zero-width post-base 'र्' into _REPH_SENTINEL so decode_devanagari_visual moves it
      # before its host cluster cleanly without disturbing real 'र्' or spacing.
      if (
        ch == "\u0930"
        and i + 1 < n
        and chars[i + 1]["c"] == "\u094d"
        and (x1 - x0) < 0.5
        and out
      ):
        out.append(_REPH_SENTINEL)
        i += 2
        continue
      if (
        self.min_char_gap_space is not None
        and out
        and out[-1] != " "
        and ch != " "
        and prev_x1 is not None
      ):
        gap = x0 - prev_x1
        if gap >= self.min_char_gap_space and not self._is_combining_or_reph(ch, pmap):
          out.append(" ")
      out.append(ch)
      if (x1 - x0) >= 0.5 or ch == " ":
        prev_x1 = x1
      elif prev_x1 is None:
        prev_x1 = x1
      i += 1
    return "".join(out)

  def decode_span_text(self, page_num: int, font_name: str, text: str, flags: int = 0) -> str:
    """Decode a single span's raw extracted text according to its font."""
    if not text:
      return text
    if self.custom_span_decoder is not None:
      override = self.custom_span_decoder(page_num, font_name, text)
      if override is not None:
        return override

    if self._is_krutidev_font(font_name):
      from indic_transliteration.font_converter.krutidev2unicode import kru2uni
      res = kru2uni(text)
      return res.decode("utf-8") if isinstance(res, bytes) else res
    if self._is_dv_tt_font(font_name):
      return decode_dv_tt(text, vedic=("vedic" in font_name.lower()))
    if self._is_sd_tt_font(font_name):
      st = text.strip()
      is_short_supplement = (
        len(st) <= 2
        and ("normal" in font_name.lower() or all(ch in SD_TT_CHAR_MAP for ch in st))
      )
      return decode_sd_tt(text, full=not is_short_supplement)
    if self._is_shree_dev7_font(font_name):
      base_fn = strip_subset_prefix(font_name)
      if base_fn in self._get_macroman_shree_dev7_pages().get(page_num, ()):
        text = self._macroman_to_cp1252(text, is_0701=("0701" in base_fn))
      return decode_shree_dev7(text)
    if self._is_neo_devanagari_font(font_name):
      return decode_neo_devanagari(text)
    if self._is_sanskrit98_font(font_name):
      return decode_sanskrit99(text, is_sanskrit98=True)
    if self._is_sanskrit99_font(font_name):
      return decode_sanskrit99(text, is_sanskrit98=False)
    if self._is_aps_dv_font(font_name):
      return decode_aps_dv(text)
    if self._is_walkman_chanakya_font(font_name):
      return decode_walkman_chanakya(text)
    if self._is_anu_telugu_font(font_name):
      return decode_anu_telugu(text)
    if self._is_chanakya_font(font_name):
      return decode_chanakya(text)
    if self._is_balaram_font(font_name):
      return decode_balaram_iast(text)
    if self._is_south_asia_roman_font(font_name):
      return decode_south_asia_roman(text)
    if self._is_shusha_font(font_name):
      return decode_shusha(text)
    if self._is_adhawin_tamil_font(font_name):
      return decode_adhawin_tamil(text)
    if self._is_tm_tt_tamil_font(font_name):
      return decode_tm_tt_tamil(text)
    if self._is_bamini_tamil_font(font_name):
      return decode_bamini_tamil(text, divya_variant=("divya" in font_name.lower()))
    if self._is_vanavil_tamil_font(font_name):
      return decode_vanavil_tamil(text)
    if self._is_suntommy_tamil_font(font_name):
      return decode_suntommy_tamil(text)
    if self._is_mylai_sri_font(font_name):
      return decode_mylai_sri_tamil(text)
    if self._is_inai_tamil_font(font_name):
      return decode_inai_tamil(text, winansi_subset=bool(flags & 4))
    if self._is_tam_font(font_name):
      return decode_tam_tamil(text)
    if self._is_egrantamil_font(font_name):
      return decode_egrantamil(text, self._get_egrantamil_map())

    if is_anonymous_ps_font(font_name):
      anon_fam = self._resolve_anonymous_font_family(font_name, fallback_sample=text)
      if anon_fam == "sanskrit99":
        return decode_sanskrit99(text, is_sanskrit98=False)
      if anon_fam == "mylai_sri":
        return decode_mylai_sri_tamil(text)
      if anon_fam == "tscii":
        return decode_tscii_tamil(text)
      if anon_fam == "suntommy":
        return decode_suntommy_tamil(text)

    low_font = strip_subset_prefix(font_name).lower().replace(" ", "")
    if "arialunicode" in low_font:
      if any(ch in ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP for ch in text):
        return decode_arial_unicode_devanagari(text)
      if any((0x0B80 <= ord(ch) <= 0x0BFF) or (ch in ARIAL_UNICODE_TAMIL_GLYPH_MAP) for ch in text):
        return decode_arial_unicode_tamil(text)
    if "latha" in low_font:
      if any((0x0B80 <= ord(ch) <= 0x0BFF) or (ch in LATHA_PDF_LIGATURE_MAP) for ch in text):
        return decode_latha_pdf_tamil(text)

    has_pua = any(0xE000 <= ord(ch) <= 0xF8FF for ch in text)
    has_deva = any(0x0900 <= ord(ch) <= 0x097F for ch in text)
    if has_pua or has_deva:
      pmap = self._get_pua_map(font_name) if has_pua else None
      if pmap or has_deva:
        return decode_devanagari_visual(text, pmap)
    return text

  def extract_page_lines(
    self,
    doc,
    page_index: int,
    *,
    apply_merge: bool = True,
  ) -> List[ExtractedLine]:
    """Extract decoded :class:`ExtractedLine` objects from a 0-based ``pymupdf`` page.

    When ``self.normalize_rotation`` is True and ``page.rotation != 0`` (e.g.
    270-degree rotated PageMaker PDFs), all span/line bounding boxes are mapped
    into upright visual reading coordinates via ``page.rotation_matrix``.
    """
    page = doc[page_index]
    page_num = page_index + 1
    rot_matrix = page.rotation_matrix if (self.normalize_rotation and page.rotation) else None
    raw = page.get_text("rawdict")
    reattach_walkman_chanakya_overprints(raw)
    reattach_tex_cm_overprints(raw)
    reattach_latex_floating_accents(raw)
    lines: List[ExtractedLine] = []
    for block in raw.get("blocks", []):
      if block.get("type", 0) != 0:
        continue
      for line in block.get("lines", []):
        spans_out: List[ExtractedSpan] = []
        pieces: List[str] = []
        raw_spans = line.get("spans", [])
        has_transindic = False
        idx = 0
        while idx < len(raw_spans):
          s = raw_spans[idx]
          font = s.get("font", "")
          if self._is_transindic_font(font):
            has_transindic = True
          size = float(s.get("size", 0.0))
          flags = int(s.get("flags", 0))
          bbox = self._transform_bbox(s.get("bbox", (0.0, 0.0, 0.0, 0.0)), rot_matrix)
          raw_txt = self._extract_span_raw_text(s, font, rot_matrix=rot_matrix)
          is_dv_group = self._is_dv_tt_font(font) or self._is_sd_tt_font(font)
          is_skt9x_group = self._is_sanskrit98_font(font) or self._is_sanskrit99_font(font)
          is_inai_group = self._is_inai_tamil_font(font) or self._is_mylai_sri_font(font)
          group_items: List[Tuple[str, int, str]] = [(font, flags, raw_txt)]
          j = idx + 1
          while j < len(raw_spans):
            nxt = raw_spans[j]
            nxt_font = nxt.get("font", "")
            nxt_flags = int(nxt.get("flags", 0))
            same_style = (
              nxt_font == font
              and nxt_flags == flags
              and abs(float(nxt.get("size", 0.0)) - size) < 0.2
            )
            # Merge adjacent DV-TT and supplemental SD-TT spans on the same baseline
            # so cross-span short-i ('Ê') and aa-matra ('É') combine with SD-TT conjuncts.
            dv_sd_pair = (
              is_dv_group
              and (self._is_dv_tt_font(nxt_font) or self._is_sd_tt_font(nxt_font))
              and abs(float(nxt.get("size", 0.0)) - size) < 1.5
            )
            # Merge adjacent Sanskrit98 and Sanskrit99 spans on the same baseline
            # so cross-span short-i ('i') and repha ('R') combine with conjuncts.
            skt9x_pair = (
              is_skt9x_group
              and (self._is_sanskrit98_font(nxt_font) or self._is_sanskrit99_font(nxt_font))
              and abs(float(nxt.get("size", 0.0)) - size) < 1.5
            )
            # Merge adjacent InaiKathir / InaiMathi / Mylai-Sri spans across Type0
            # (flags&4==0) and WinAnsi (flags&4!=0) subsets (and across stray
            # whitespace-only font-shim spans) so pre-base vowels reorder cleanly.
            nxt_is_inai = self._is_inai_tamil_font(nxt_font) or self._is_mylai_sri_font(nxt_font)
            nxt_is_inai_ws_bridge = (
              not nxt_is_inai
              and j + 1 < len(raw_spans)
              and (
                self._is_inai_tamil_font(raw_spans[j + 1].get("font", ""))
                or self._is_mylai_sri_font(raw_spans[j + 1].get("font", ""))
              )
              and not self._extract_span_raw_text(nxt, nxt_font, rot_matrix=rot_matrix).strip()
            )
            inai_pair = (
              is_inai_group
              and self.custom_span_decoder is None
              and (nxt_is_inai or nxt_is_inai_ws_bridge)
              and abs(float(nxt.get("size", 0.0)) - size) <= 2.5
            )
            if same_style or dv_sd_pair or skt9x_pair or inai_pair:
              nxt_txt = self._extract_span_raw_text(nxt, nxt_font, rot_matrix=rot_matrix)
              nb = self._transform_bbox(nxt.get("bbox", bbox), rot_matrix)
              if (
                self.min_char_gap_space is not None
                and group_items[-1][2]
                and not group_items[-1][2].endswith(" ")
                and nxt_txt
                and not nxt_txt.startswith(" ")
                and (nb[0] - bbox[2]) >= self.min_char_gap_space
              ):
                group_items.append((nxt_font, nxt_flags, " "))
              group_items.append((nxt_font, nxt_flags, nxt_txt))
              bbox = (min(bbox[0], nb[0]), min(bbox[1], nb[1]),
                      max(bbox[2], nb[2]), max(bbox[3], nb[3]))
              j += 1
            else:
              break
          if is_inai_group and self.custom_span_decoder is None:
            mapped_parts = [
              decode_mylai_sri_tamil(t) if self._is_mylai_sri_font(f)
              else (
                decode_inai_tamil(t, winansi_subset=bool(fl & 4), reorder=False)
                if self._is_inai_tamil_font(f)
                else t
              )
              for f, fl, t in group_items
            ]
            decoded = reorder_inai_tamil_sentinels("".join(mapped_parts))
          else:
            if is_dv_group and any(self._is_dv_tt_font(f) for f, _, _ in group_items):
              raw_txt = "".join(
                decode_sd_tt(t, full=False) if self._is_sd_tt_font(f) else t
                for f, _, t in group_items
              )
              font = next(f for f, _, _ in group_items if self._is_dv_tt_font(f))
            elif is_skt9x_group and len(group_items) > 1 and any(
              self._is_sanskrit98_font(f) for f, _, _ in group_items
            ) and any(
              self._is_sanskrit99_font(f) for f, _, _ in group_items
            ):
              # Normalize Sanskrit98 '-' -> 'É' (भ) per sub-span so mixed 98+99 lines decode cleanly
              raw_txt = "".join(
                t.replace("-", "\u00c9") if self._is_sanskrit98_font(f) else t
                for f, _, t in group_items
              )
              font = next(f for f, _, _ in group_items if self._is_sanskrit99_font(f))
            else:
              raw_txt = "".join(t for _, _, t in group_items)
            decoded = self.decode_span_text(page_num, font, raw_txt, flags=flags)
          spans_out.append(ExtractedSpan(font=font, size=size, flags=flags,
                                         text=decoded, bbox=bbox))
          pieces.append(decoded)
          idx = j
        line_text = "".join(pieces)
        if has_transindic:
          line_text = decode_transindic_combining(line_text)
        lines.append(ExtractedLine(
          text=line_text,
          bbox=self._transform_bbox(line.get("bbox", (0.0, 0.0, 0.0, 0.0)), rot_matrix),
          spans=spans_out,
        ))
    if self.max_line_height is not None or self.watermark_substrings:
      lines = filter_diagonal_watermark_lines(
        lines,
        max_line_height=self.max_line_height,
        watermark_substrings=self.watermark_substrings,
      )
    if apply_merge and self.merge_same_y_tolerance is not None:
      lines = merge_same_y_lines(lines, y_tolerance=self.merge_same_y_tolerance)
      for ln in lines:
        if any(self._is_transindic_font(sp.font) for sp in ln.spans):
          ln.text = decode_transindic_combining(ln.text)
    elif rot_matrix is not None and apply_merge:
      lines.sort(key=lambda ln: (ln.bbox[1], ln.bbox[0]))
    return lines

  def extract_logical_pages(
    self,
    start_page: int = 1,
    end_page: Optional[int] = None,
    *,
    split_two_up_width: Optional[float] = None,
    split_two_up_ratio: Optional[float] = 1.5,
  ) -> List[Tuple[int, int, List[ExtractedLine]]]:
    """Extract logical pages as ``(pdf_page_1based, half_idx, lines)``, unwrapping 2-up spreads.

    When ``split_two_up_width`` is provided (or when ``split_two_up_ratio`` is set
    and a page's visual width exceeds ``median_width * split_two_up_ratio``), wide
    2-up pages are split into left (``half_idx=0``) and right (``half_idx=1``) halves
    with ``x`` coordinates normalized to ``[0, page_width/2]``.
    """
    import pymupdf

    results: List[Tuple[int, int, List[ExtractedLine]]] = []
    with pymupdf.open(self.pdf_path) as doc:
      total = len(doc)
      last = total if end_page is None else min(end_page, total)
      threshold = split_two_up_width
      if threshold is None and split_two_up_ratio is not None and total > 0:
        widths = sorted(float(doc[i].rect.width) for i in range(total))
        median_w = widths[len(widths) // 2]
        threshold = median_w * split_two_up_ratio

      for p in range(max(1, start_page), last + 1):
        page = doc[p - 1]
        page_w = float(page.rect.width)
        is_two_up = threshold is not None and page_w > threshold
        if is_two_up:
          raw_lines = self.extract_page_lines(doc, p - 1, apply_merge=False)
          left, right = unwrap_two_up_lines(
            raw_lines,
            split_x=page_w / 2.0,
            y_tolerance=self.merge_same_y_tolerance,
          )
          if left:
            results.append((p, 0, left))
          if right:
            results.append((p, 1, right))
        else:
          results.append((p, 0, self.extract_page_lines(doc, p - 1)))
    return results

  def extract_pages(
    self,
    start_page: int = 1,
    end_page: Optional[int] = None,
  ) -> List[Tuple[int, List[ExtractedLine]]]:
    """Extract decoded lines for 1-based page range ``[start_page, end_page]``."""
    import pymupdf

    results: List[Tuple[int, List[ExtractedLine]]] = []
    with pymupdf.open(self.pdf_path) as doc:
      total = len(doc)
      last = total if end_page is None else min(end_page, total)
      for p in range(max(1, start_page), last + 1):
        results.append((p, self.extract_page_lines(doc, p - 1)))
    return results

  def extract_text(
    self,
    start_page: int = 1,
    end_page: Optional[int] = None,
    page_separator: str = "\n\n",
  ) -> str:
    """Extract full decoded text across a 1-based page range."""
    pages = self.extract_pages(start_page=start_page, end_page=end_page)
    page_texts = [
      "\n".join(line.text.rstrip() for line in lines)
      for _, lines in pages
    ]
    return page_separator.join(page_texts)


def extract_pdf_text(
  pdf_path: str,
  start_page: int = 1,
  end_page: Optional[int] = None,
  font_paths: Optional[Dict[str, str]] = None,
  extra_font_dirs: Sequence[str] = (),
  strip_zero_width_spaces: bool = True,
  merge_same_y_tolerance: Optional[float] = None,
  min_char_gap_space: Optional[float] = None,
  custom_span_decoder: Optional[Callable[[int, str, str], Optional[str]]] = None,
) -> str:
  """Convenience wrapper to extract decoded text from a PDF without OCR."""
  extractor = PdfFontExtractor(
    pdf_path=pdf_path,
    font_paths=font_paths,
    extra_font_dirs=extra_font_dirs,
    strip_zero_width_spaces=strip_zero_width_spaces,
    merge_same_y_tolerance=merge_same_y_tolerance,
    min_char_gap_space=min_char_gap_space,
    custom_span_decoder=custom_span_decoder,
  )
  return extractor.extract_text(start_page=start_page, end_page=end_page)


_ADOBE_BASIC_GLYPHS: Dict[str, str] = {
  "space": " ", "period": ".", "comma": ",", "colon": ":", "semicolon": ";",
  "hyphen": "-", "endash": "–", "emdash": "—", "parenleft": "(", "parenright": ")",
  "bracketleft": "[", "bracketright": "]", "slash": "/", "question": "?",
  "exclam": "!", "ampersand": "&", "plus": "+", "bar": "|", "underscore": "_",
  "quotedblleft": "“", "quotedblright": "”", "quoteleft": "‘", "quoteright": "’",
  "ellipsis": "…", "bullet": "•",
  "zero": "0", "one": "1", "two": "2", "three": "3", "four": "4",
  "five": "5", "six": "6", "seven": "7", "eight": "8", "nine": "9",
  "u0964": "।", "u0965": "॥",
}

_WIN1252_EXTRA: Dict[int, str] = {
  0x91: "‘", 0x92: "’", 0x93: "“", 0x94: "”", 0x96: "–", 0x97: "—",
}


def _decode_utf16be_hex(hex_str: str) -> str:
  raw = bytes.fromhex(hex_str)
  if len(raw) % 2 == 1:
    raw = b"\x00" + raw
  return raw.decode("utf-16-be", errors="replace")


def _parse_tounicode_cmap(tu_str: str) -> Dict[int, str]:
  mp: Dict[int, str] = {}
  for blk in re.findall(r"beginbfchar(.*?)endbfchar", tu_str, re.S):
    for src, dst in re.findall(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>", blk):
      mp[int(src, 16)] = _decode_utf16be_hex(dst)
  for blk in re.findall(r"beginbfrange(.*?)endbfrange", tu_str, re.S):
    # Array form: <lo> <hi> [<d0> <d1> ...]
    for lo_s, hi_s, arr_s in re.findall(
      r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*\[(.*?)\]", blk, re.S
    ):
      lo, hi = int(lo_s, 16), int(hi_s, 16)
      dsts = re.findall(r"<([0-9A-Fa-f]+)>", arr_s)
      for idx, dst_hex in enumerate(dsts):
        if lo + idx <= hi:
          mp[lo + idx] = _decode_utf16be_hex(dst_hex)
    # Strip array-form ranges before scanning scalar-form ranges
    blk_scalar = re.sub(
      r"<[0-9A-Fa-f]+>\s*<[0-9A-Fa-f]+>\s*\[.*?\]", "", blk, flags=re.S
    )
    # Scalar range form: <lo> <hi> <dst> (increments the last UTF-16 code unit)
    for lo_s, hi_s, dst_s in re.findall(
      r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>", blk_scalar
    ):
      lo, hi = int(lo_s, 16), int(hi_s, 16)
      prefix_str = _decode_utf16be_hex(dst_s[:-4]) if len(dst_s) > 4 else ""
      last_u = int(dst_s[-4:], 16)
      for c in range(lo, hi + 1):
        cp = last_u + (c - lo)
        if 0 <= cp <= 0x10FFFF:
          mp[c] = prefix_str + chr(cp)
  return mp


def _parse_encoding_differences(enc_obj_str: str) -> Dict[int, str]:
  code_to_diff: Dict[int, str] = {}
  m = re.search(r"/Differences\s*\[(.*?)\]", enc_obj_str, re.S)
  if not m:
    return code_to_diff
  cur = 0
  for tok in re.findall(r"\d+|/[A-Za-z0-9_.\-]+", m.group(1)):
    if tok.startswith("/"):
      code_to_diff[cur] = tok[1:]
      cur += 1
    else:
      cur = int(tok)
  return code_to_diff


def _decode_adobe_uni_glyph_name(dn: str) -> Optional[str]:
  """Decode Adobe Type1 ``/Differences`` glyph names like ``uni0917094D0927``, ``uni093F.710``,
  ``uni0935094D.alt``, and post-base reph ligatures (``uni0930094D``, ``uni093F0930094D.950``,
  ``uni09470930094D``, ``uni0930094D0902``) into visual Devanāgarī tokens."""
  base = dn.split(".", 1)[0]
  if not re.fullmatch(r"uni(?:[0-9A-Fa-f]{4})+", base):
    return None
  chars = "".join(chr(int(h, 16)) for h in re.findall(r"[0-9A-Fa-f]{4}", base[3:]))
  if chars == "र्":
    return _REPH_SENTINEL
  if chars == "र्ं":
    return _REPH_SENTINEL + "ं"
  if len(chars) >= 3 and chars.endswith("र्") and chars[0] in "\u093e\u093f\u0940\u0947\u0948\u094b\u094c":
    return chars[:-2] + _REPH_SENTINEL
  return chars


@dataclass
class ContentStreamSpan:
  """A decoded text run extracted directly from a PDF page content stream."""
  y: float
  x: float
  size: float
  script: str
  text: str
  x_end: float = 0.0
  is_bold: bool = False
  is_superscript: bool = False
  font_name: str = ""


@dataclass
class ContentStreamLine:
  """A visually grouped text row from :class:`PdfContentStreamExtractor`."""
  y: float
  spans: List[ContentStreamSpan] = field(default_factory=list)
  text: str = ""

  @property
  def max_size(self) -> float:
    return max((s.size for s in self.spans), default=0.0)

  @property
  def is_bold(self) -> bool:
    non_empty = [s for s in self.spans if s.text.strip()]
    return bool(non_empty) and all(s.is_bold for s in non_empty)


class PdfContentStreamExtractor:
  """Content-stream PDF extractor for anonymized TrueType subsets (``TTxxxxt00``).

  Decodes PDFs generated by Adobe Distiller / MS Word where embedded TrueType fonts
  were renamed to anonymous ``TTxxxxt00`` subsets and their ``ToUnicode`` CMaps were
  stripped or corrupted, while preserving original ``glyf`` vector outlines and
  ``/Encoding /Differences`` glyph names:

  - **Devanāgarī subsets** (e.g. ``Sanskrit2003``): matched bit-for-bit via flattened
    ``glyf`` vector outlines + ``GSUB`` inversion from reference system fonts.
  - **Latha Tamil subsets** (433 glyphs, ``upem=2048``, ``desc=-1352``): decoded via
    :func:`decode_latha_glyph_name` + :func:`reorder_tamil_visual`.
  - **Nirmala UI Tamil subsets** (4658 glyphs, ``upem=2048``, ``asc=2210``): decoded
    via ``ToUnicode`` + cross-xref ``/gNNNN`` pooling + :data:`NIRMALA_TAMIL_GLYPH_MAP`
    + :func:`reorder_tamil_visual`.
  - **Fake-bold overprinting** (identical text drawn multiple times within ~1.5 pt)
    is deduplicated and flagged ``is_bold=True``.
  """

  def __init__(
    self,
    pdf_path: str,
    devanagari_reference_fonts: Sequence[str] = ("Sanskrit2003", "Lohit-Devanagari"),
    extra_font_dirs: Sequence[str] = (),
    y_tolerance: float = 4.0,
    dedup_fake_bold: bool = True,
  ):
    self.pdf_path = str(pdf_path)
    self.devanagari_reference_fonts = tuple(devanagari_reference_fonts)
    self.extra_font_dirs = tuple(extra_font_dirs)
    self.y_tolerance = y_tolerance
    self.dedup_fake_bold = dedup_fake_bold

    self._deva_g2u: Dict[str, str] = {}
    self._deva_sig2u: Dict[Tuple, str] = {}
    self._deva_refs_loaded = False
    self._xref_decoders: Dict[int, Tuple[str, Dict[int, str], str, Dict[int, float], bool]] = {}
    self._nirmala_g2u: Dict[str, str] = dict(NIRMALA_TAMIL_GLYPH_MAP)
    self._scanned_xrefs = False

  def _load_deva_refs(self) -> None:
    if self._deva_refs_loaded:
      return
    self._deva_refs_loaded = True
    for ref in self.devanagari_reference_fonts:
      fpath = ref if re.search(r"\.[ot]tf$", ref, re.I) else find_system_font(ref, self.extra_font_dirs)
      if not fpath:
        continue
      g2u, sig2u = build_opentype_devanagari_glyph_map(fpath)
      for k, v in g2u.items():
        self._deva_g2u.setdefault(k, v)
      for k, v in sig2u.items():
        self._deva_sig2u.setdefault(k, v)

  @staticmethod
  def _parse_widths(obj_str: str) -> Dict[int, float]:
    m_fc = re.search(r"/FirstChar\s+(\d+)", obj_str)
    m_w = re.search(r"/Widths\s*\[(.*?)\]", obj_str, re.S)
    if not (m_fc and m_w):
      return {}
    fc = int(m_fc.group(1))
    vals = [float(x) for x in re.findall(r"-?\d+(?:\.\d+)?", m_w.group(1))]
    return {fc + i: w for i, w in enumerate(vals)}

  def _init_xref_maps(self, doc) -> None:
    if self._scanned_xrefs:
      return
    self._scanned_xrefs = True
    from fontTools.ttLib import TTFont

    self._load_deva_refs()
    raw_info: Dict[int, Tuple[str, Dict[int, str], Dict[int, str], Optional[TTFont], Tuple[int, int, int, int], Dict[int, float], bool]] = {}
    pooled_type0_cmaps: Dict[Tuple[int, int, int, int], Dict[int, str]] = {}
    for page in doc:
      for f in page.get_fonts(full=True):
        xref, bn = f[0], f[3]
        if xref in raw_info:
          continue
        obj = doc.xref_object(xref)
        is_type0_id = ("/Subtype /Type0" in obj and "/Identity-H" in obj)
        widths = self._parse_widths(obj)
        c2d: Dict[int, str] = {}
        m_enc = re.search(r"/Encoding\s+(\d+)\s+0\s+R", obj)
        if m_enc:
          c2d = _parse_encoding_differences(doc.xref_object(int(m_enc.group(1))))
        tu: Dict[int, str] = {}
        m_tu = re.search(r"/ToUnicode\s+(\d+)\s+0\s+R", obj)
        if m_tu:
          tu = _parse_tounicode_cmap(
            doc.xref_stream(int(m_tu.group(1))).decode("latin1", errors="replace")
          )
        tt_p = None
        metrics = (0, 0, 0, 0)
        try:
          _, fext, _, content = doc.extract_font(xref)
          if content and fext in ("ttf", "otf"):
            tt_p = TTFont(io.BytesIO(content))
            metrics = (
              tt_p["maxp"].numGlyphs,
              tt_p["head"].unitsPerEm,
              tt_p["hhea"].ascent,
              tt_p["hhea"].descent,
            )
        except Exception:
          pass
        # Pool Nirmala UI /gNNNN -> Unicode across xrefs (4658 glyphs, upem=2048, asc=2210)
        if metrics[:3] == (4658, 2048, 2210):
          for c, dn in c2d.items():
            if c in tu:
              self._nirmala_g2u[dn] = tu[c]
        # Pool embedded cmap gid -> char across sibling Type0/Identity-H subsets
        if is_type0_id and tt_p is not None and "GSUB" in tt_p and "cmap" in tt_p:
          gorder = tt_p.getGlyphOrder()
          gn2gid = {gn: gid for gid, gn in enumerate(gorder)}
          pool = pooled_type0_cmaps.setdefault(metrics, {})
          for cp, gn in (tt_p.getBestCmap() or {}).items():
            if 0xE000 <= cp <= 0xF8FF:
              continue
            gid = gn2gid.get(gn)
            if gid is not None and (gid not in pool or (0x0900 <= cp <= 0x097F)):
              pool[gid] = chr(cp)
        raw_info[xref] = (bn, c2d, tu, tt_p, metrics, widths, is_type0_id)

    for xref, (bn, c2d, tu, tt_p, metrics, widths, is_type0_id) in raw_info.items():
      ng, upem, asc, desc = metrics
      # 0. Type0 /Identity-H OpenType Devanagari with embedded GSUB (bypasses corrupted ToUnicode)
      if is_type0_id and tt_p is not None and "GSUB" in tt_p:
        gid_map = build_opentype_devanagari_gid_map(
          tt_p, extra_gid_map=pooled_type0_cmaps.get(metrics)
        )
        has_deva = any(
          0x0900 <= ord(ch) <= 0x097F for val in gid_map.values() for ch in val
        )
        if has_deva:
          for c, v in tu.items():
            gid_map.setdefault(c, v)
          self._xref_decoders[xref] = ("deva", gid_map, bn, widths, True)
          continue

      # 0b. Detect TeX Velthuis dvng Type1 Devanagari via BaseFont or /Differences glyph names
      if c2d and matches_font_family(bn, VELTHUIS_DVNG_FONT_FAMILIES):
        mp: Dict[int, str] = {}
        for c, dn in c2d.items():
          dec = decode_velthuis_dvng_glyph_name(dn)
          if dec is not None:
            mp[c] = dec
          elif dn in _ADOBE_BASIC_GLYPHS:
            mp[c] = _ADOBE_BASIC_GLYPHS[dn]
          elif c in tu:
            mp[c] = tu[c]
        self._xref_decoders[xref] = ("velthuis_dvng", mp, bn, widths, False)
        continue

      # 0c. Detect MinionIndologist / TimesIndologist Type1 IAST fonts via /Differences glyph names
      if c2d and matches_font_family(bn, INDOLOGIST_FONT_FAMILIES):
        mp: Dict[int, str] = dict(tu)
        for c, dn in c2d.items():
          dec = decode_indologist_glyph_name(dn)
          if dec is not None:
            mp[c] = dec
          elif dn in _ADOBE_BASIC_GLYPHS:
            mp[c] = _ADOBE_BASIC_GLYPHS[dn]
          elif len(dn) == 1 and dn.isascii():
            mp[c] = dn
        self._xref_decoders[xref] = ("other", mp, bn, widths, False)
        continue

      # 0d. Detect Type0 /Identity-H ArialUnicodeMS Devanagari (bypass Word's buggy ToUnicode
      # which maps both reph 0x1b45 and rakara ligatures 0x1b93..0x1bb3 identically to C+र+्)
      if is_type0_id and "arialunicode" in strip_subset_prefix(bn).lower().replace(" ", ""):
        has_deva = any(
          0x0900 <= ord(ch) <= 0x097F for val in tu.values() for ch in val
        )
        if has_deva:
          mp = dict(tu)
          for ch_gid, val in ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP.items():
            mp[ord(ch_gid)] = val
          self._xref_decoders[xref] = ("deva", mp, bn, widths, True)
          continue

      # 1. Detect Latha Tamil by /Differences glyph names or (433, 2048, 2048, -1352) metrics
      is_latha = (
        metrics == (433, 2048, 2048, -1352)
        or any(dn.startswith(("uni0B", "tm_")) for dn in c2d.values())
      ) and not any(dn.startswith("g29") or dn.startswith("g30") for dn in c2d.values())
      if is_latha and c2d:
        mp: Dict[int, str] = {}
        for c, dn in c2d.items():
          if dn in _ADOBE_BASIC_GLYPHS:
            mp[c] = _ADOBE_BASIC_GLYPHS[dn]
          elif len(dn) == 1 and dn.isascii():
            mp[c] = dn
          else:
            dec = decode_latha_glyph_name(dn)
            if dec is not None:
              mp[c] = dec
            elif c in tu:
              mp[c] = tu[c]
        self._xref_decoders[xref] = ("tamil", mp, bn, widths, False)
        continue

      # 2. Detect Nirmala UI Tamil (4658, 2048, 2210, -514)
      if metrics[:3] == (4658, 2048, 2210):
        mp = dict(tu)
        for c, dn in c2d.items():
          if c not in mp:
            if dn in self._nirmala_g2u:
              mp[c] = self._nirmala_g2u[dn]
            elif dn in _ADOBE_BASIC_GLYPHS:
              mp[c] = _ADOBE_BASIC_GLYPHS[dn]
            elif len(dn) == 1 and dn.isascii():
              mp[c] = dn
            elif re.fullmatch(r"uni[0-9A-Fa-f]{4}", dn):
              mp[c] = chr(int(dn[3:], 16))
        has_tamil = any(
          0x0B80 <= ord(ch) <= 0x0BFF for val in mp.values() for ch in val
        )
        self._xref_decoders[xref] = ("tamil" if has_tamil else "other", mp, bn, widths, is_type0_id)
        continue

      # 3. Detect OpenType Devanagari subset via flattened glyf outline matching
      if is_type0_id and tt_p is not None and self._deva_sig2u and "glyf" in tt_p:
        gorder = tt_p.getGlyphOrder()
        tentative: Dict[int, str] = {}
        deva_hits = 0
        non_empty = 0
        for gid, gn in enumerate(gorder):
          g = tt_p["glyf"][gn]
          if g.numberOfContours == 0:
            continue
          non_empty += 1
          sig = flattened_glyf_signature(tt_p, gn)
          u = self._deva_sig2u.get(sig) if sig is not None else None
          if u is None and gn in self._deva_g2u:
            u = self._deva_g2u[gn]
          if u is not None:
            tentative[gid] = u
            if any(0x0900 <= ord(ch) <= 0x097F for ch in u):
              deva_hits += 1
        if deva_hits >= 5 and (non_empty == 0 or deva_hits / non_empty >= 0.25):
          for c, v in tu.items():
            tentative.setdefault(c, v)
          self._xref_decoders[xref] = ("deva", tentative, bn, widths, True)
          continue

      if tt_p is not None and c2d and self._deva_sig2u:
        pdf_cmap: Dict[int, str] = {}
        if "cmap" in tt_p:
          for t in tt_p["cmap"].tables:
            if t.platformID == 3 and t.platEncID == 0:
              for k, v in t.cmap.items():
                pdf_cmap[k & 0xFF] = v
            elif t.platformID == 1 and t.platEncID == 0 and not pdf_cmap:
              pdf_cmap.update(t.cmap)
        outline_hits = 0
        non_basic = 0
        tentative: Dict[int, str] = {}
        for c, dn in c2d.items():
          if dn in _ADOBE_BASIC_GLYPHS:
            tentative[c] = _ADOBE_BASIC_GLYPHS[dn]
            continue
          non_basic += 1
          p_gn = pdf_cmap.get(c)
          u = None
          if p_gn:
            sig = flattened_glyf_signature(tt_p, p_gn)
            if sig is not None and sig in self._deva_sig2u:
              u = self._deva_sig2u[sig]
              outline_hits += 1
          if u is None and dn in self._deva_g2u:
            u = self._deva_g2u[dn]
          if u is not None:
            tentative[c] = u
        if non_basic > 0 and (outline_hits / non_basic >= 0.35 or (outline_hits >= 5 and len(tentative) == len(c2d))):
          self._xref_decoders[xref] = ("deva", tentative, bn, widths, False)
          continue

      # 3b. Detect Type1 AdobeDevanagari (/Encoding /Differences /uniXXXX... + reph ligatures)
      # whose /ToUnicode CMap truncates multi-codepoint Devanāgarī conjuncts.
      if not is_type0_id and c2d:
        uni_mp: Dict[int, str] = {}
        uni_deva_hits = 0
        uni_complex_hits = 0
        for c, dn in c2d.items():
          if dn in _ADOBE_BASIC_GLYPHS:
            uni_mp[c] = _ADOBE_BASIC_GLYPHS[dn]
          elif len(dn) == 1 and dn.isascii():
            uni_mp[c] = dn
          else:
            dec = _decode_adobe_uni_glyph_name(dn)
            if dec is not None:
              uni_mp[c] = dec
              if any(0x0900 <= ord(ch) <= 0x097F for ch in dec) or _REPH_SENTINEL in dec:
                uni_deva_hits += 1
                if len(dec) > 1 or _REPH_SENTINEL in dec or "." in dn:
                  uni_complex_hits += 1
            elif c in tu:
              uni_mp[c] = tu[c]
        if uni_deva_hits >= 5 and uni_complex_hits >= 1:
          for c, v in tu.items():
            uni_mp.setdefault(c, v)
          self._xref_decoders[xref] = ("deva", uni_mp, bn, widths, False)
          continue

      # 4. Generic ToUnicode / WinAnsi / ASCII font
      mp = dict(tu)
      if is_type0_id and tt_p is not None and "cmap" in tt_p:
        gorder = tt_p.getGlyphOrder()
        gn2gid = {gn: gid for gid, gn in enumerate(gorder)}
        for cp, gn in (tt_p.getBestCmap() or {}).items():
          if cp >= 0x20 and not (0xE000 <= cp <= 0xF8FF):
            gid = gn2gid.get(gn)
            if gid is not None:
              mp.setdefault(gid, chr(cp))
      for c, dn in c2d.items():
        if c not in mp:
          if dn in _ADOBE_BASIC_GLYPHS:
            mp[c] = _ADOBE_BASIC_GLYPHS[dn]
          elif len(dn) == 1 and dn.isascii():
            mp[c] = dn
          elif re.fullmatch(r"uni[0-9A-Fa-f]{4}", dn):
            mp[c] = chr(int(dn[3:], 16))
      has_deva_generic = any(0x0900 <= ord(ch) <= 0x097F for val in mp.values() for ch in val)
      self._xref_decoders[xref] = ("deva" if has_deva_generic else "other", mp, bn, widths, is_type0_id)

  def _dedup_overprints(self, spans: List[ContentStreamSpan]) -> List[ContentStreamSpan]:
    if not self.dedup_fake_bold or len(spans) < 2:
      return spans
    out: List[ContentStreamSpan] = []
    for sp in spans:
      sp_norm = sp.text.strip()
      if not sp_norm:
        # Skip duplicate whitespace-only overprint spans at the same position
        if out and not out[-1].text.strip() and abs(out[-1].y - sp.y) <= 1.8 and abs(out[-1].x - sp.x) <= 2.0:
          continue
        out.append(sp)
        continue
      # Effective start x of the first non-whitespace glyph (approximate leading spaces)
      lead_ws = len(sp.text) - len(sp.text.lstrip(" "))
      sp_x_text = sp.x + lead_ws * (sp.size * 0.25)
      dup = False
      for prev in reversed(out[-12:]):
        prev_norm = prev.text.strip()
        if not prev_norm or prev.script != sp.script or abs(prev.y - sp.y) > 1.8:
          continue
        prev_lead_ws = len(prev.text) - len(prev.text.lstrip(" "))
        prev_x_text = prev.x + prev_lead_ws * (prev.size * 0.25)
        same_start = abs(sp_x_text - prev_x_text) <= 2.5 or abs(sp.x - prev.x) <= 2.0
        same_end = abs(sp.x_end - prev.x_end) <= 2.0
        # Case 1: exact same text overprinted at the same coordinates
        if prev_norm == sp_norm and (same_start or same_end):
          prev.is_bold = True
          if sp.text.endswith(" ") and not prev.text.endswith(" "):
            prev.text += " "
          dup = True
          break
        # Case 2: final fake-bold pass repeats `prev_norm` and immediately continues with new text
        # (e.g. 'सप्त' overprinted 3x, then 4th pass emits 'सप्तदशस्सग' in one run).
        if (
          same_start
          and len(sp_norm) > len(prev_norm)
          and sp_norm.startswith(prev_norm)
          and prev.x_end < sp.x_end - 1.0
        ):
          prev.is_bold = True
          # Strip the overprinted prefix and advance sp.x to the continuation start
          idx_after = sp.text.find(prev_norm) + len(prev_norm)
          sp = ContentStreamSpan(
            y=sp.y, x=prev.x_end, x_end=sp.x_end,
            size=sp.size, script=sp.script, text=sp.text[idx_after:],
            is_bold=True, font_name=sp.font_name, is_superscript=sp.is_superscript,
          )
          sp_norm = sp.text.strip()
          sp_x_text = sp.x
          if not sp_norm:
            dup = True
            break
      if not dup:
        out.append(sp)
    return out

  def _finalize_line_spans(
    self,
    raw_spans: List[ContentStreamSpan],
    format_superscript: Optional[Callable[[str], str]] = None,
  ) -> str:
    pieces: List[str] = []
    i = 0
    n = len(raw_spans)
    while i < n:
      sp = raw_spans[i]
      if sp.is_superscript:
        txt = sp.text.strip()
        if txt:
          pieces.append(format_superscript(txt) if format_superscript else txt)
        i += 1
        continue
      st = sp.script
      buf = sp.text
      while i + 1 < n and not raw_spans[i + 1].is_superscript and raw_spans[i + 1].script == st:
        prev_sp = raw_spans[i]
        i += 1
        nxt_sp = raw_spans[i]
        if (
          st == "velthuis_dvng"
          and prev_sp.x_end > 0.0
          and nxt_sp.x - prev_sp.x_end >= 2.2
          and buf
          and not buf.endswith(" ")
          and buf[-1] not in "\u0941\u0942\u0943\u0944\u094d\u0930"
          and not nxt_sp.text.startswith(" ")
        ):
          buf += " "
        buf += nxt_sp.text
      if st == "deva":
        buf = decode_devanagari_visual(buf)
      elif st == "velthuis_dvng":
        buf = finalize_velthuis_dvng_text(buf)
      elif st == "tamil":
        buf = reorder_tamil_visual(buf)
      pieces.append(buf)
      i += 1
    return "".join(pieces)

  def extract_pages(
    self,
    start_page: int = 1,
    end_page: Optional[int] = None,
    format_superscript: Optional[Callable[[str], str]] = None,
  ) -> List[Tuple[int, List[ContentStreamLine]]]:
    """Extract decoded :class:`ContentStreamLine` objects for 1-based page range."""
    from decimal import Decimal
    import pikepdf
    import pymupdf

    results: List[Tuple[int, List[ContentStreamLine]]] = []
    with pymupdf.open(self.pdf_path) as doc, pikepdf.open(self.pdf_path) as pk:
      self._init_xref_maps(doc)
      total = len(doc)
      last = total if end_page is None else min(end_page, total)
      for pnum in range(max(1, start_page), last + 1):
        p_fitz = doc[pnum - 1]
        p_pk = pk.pages[pnum - 1]
        page_rot = int(p_fitz.rotation) % 360
        mb = p_fitz.mediabox
        mb_w, mb_h = float(mb.width), float(mb.height)
        crop_clip: Optional[Tuple[float, float, float, float]] = None
        if "/CropBox" in p_pk and "/MediaBox" in p_pk:
          cb_vals = [float(v) for v in p_pk["/CropBox"]]
          mb_vals = [float(v) for v in p_pk["/MediaBox"]]
          if any(abs(a - b) > 1.0 for a, b in zip(cb_vals, mb_vals)):
            crop_clip = (min(cb_vals[0], cb_vals[2]), min(cb_vals[1], cb_vals[3]), max(cb_vals[0], cb_vals[2]), max(cb_vals[1], cb_vals[3]))

        def _rot_pt(px: float, py: float) -> Tuple[float, float]:
          if page_rot == 90:
            return py, mb_w - px
          if page_rot == 180:
            return mb_w - px, mb_h - py
          if page_rot == 270:
            return mb_h - py, px
          return px, py
        # Prefer the page's own /Resources/Font mapping over Form XObject fonts that may reuse
        # the same resource name (e.g. /T1_0) with a different /Encoding /Differences table!
        res_fonts: Dict[str, int] = {}
        pk_res = p_pk.get("/Resources")
        if pk_res and "/Font" in pk_res:
          for rname, fref in pk_res["/Font"].items():
            if hasattr(fref, "objgen") and fref.objgen[0]:
              res_fonts[str(rname).lstrip("/")] = int(fref.objgen[0])
        for f in p_fitz.get_fonts(full=True):
          res_fonts.setdefault(f[4], f[0])
        cur_xref: Optional[int] = None
        cur_fs = 12.0
        tm_a, tm_b, tm_c, tm_d = 1.0, 0.0, 0.0, 1.0
        tm_scale = 1.0
        lm_x = lm_y = tm_x = tl = 0.0
        # Track PDF graphics-state stack (q / Q): CTM plus text-state parameters
        # Tf (font, font size) and TL (leading) per ISO 32000-1 §8.4.1 / §9.3.1.
        # Word/PDF24 wrap superscript markers in ``q /F_small 9 Tf ... Q`` and
        # rely on ``Q`` restoring the surrounding font for subsequent ``TJ`` ops.
        ctm = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)
        gstate_stack: List[Tuple[
          Tuple[float, float, float, float, float, float],
          Optional[int],
          float,
          float,
        ]] = []
        raw_spans: List[ContentStreamSpan] = []

        def _mat_mul(
          m1: Tuple[float, float, float, float, float, float],
          m2: Tuple[float, float, float, float, float, float],
        ) -> Tuple[float, float, float, float, float, float]:
          a1, b1, c1, d1, e1, f1 = m1
          a2, b2, c2, d2, e2, f2 = m2
          return (
            a1 * a2 + b1 * c2,
            a1 * b2 + b1 * d2,
            c1 * a2 + d1 * c2,
            c1 * b2 + d1 * d2,
            e1 * a2 + f1 * c2 + e2,
            e1 * b2 + f1 * d2 + f2,
          )

        for operands, operator in pikepdf.parse_content_stream(p_pk):
          op = str(operator)
          if op == "q":
            gstate_stack.append((ctm, cur_xref, cur_fs, tl))
          elif op == "Q":
            if gstate_stack:
              ctm, cur_xref, cur_fs, tl = gstate_stack.pop()
          elif op == "cm" and len(operands) >= 6:
            m = (
              float(operands[0]), float(operands[1]),
              float(operands[2]), float(operands[3]),
              float(operands[4]), float(operands[5]),
            )
            ctm = _mat_mul(m, ctm)
          elif op == "BT":
            tm_a, tm_b, tm_c, tm_d = 1.0, 0.0, 0.0, 1.0
            lm_x = lm_y = tm_x = 0.0
            tm_scale = 1.0
          elif op == "Tf":
            cur_xref = res_fonts.get(str(operands[0]).lstrip("/"))
            cur_fs = float(operands[1])
          elif op == "TL":
            tl = float(operands[0])
          elif op == "Tm":
            tm_a, tm_b = float(operands[0]), float(operands[1])
            tm_c, tm_d = float(operands[2]), float(operands[3])
            tm_scale = ((tm_a * tm_a + tm_b * tm_b) ** 0.5) or 1.0
            lm_x, lm_y = float(operands[4]), float(operands[5])
            tm_x = lm_x
          elif op == "Td":
            tx, ty = float(operands[0]), float(operands[1])
            lm_x += tx * tm_a + ty * tm_c
            lm_y += tx * tm_b + ty * tm_d
            tm_x = lm_x
          elif op == "TD":
            tx, ty = float(operands[0]), float(operands[1])
            tl = -ty
            lm_x += tx * tm_a + ty * tm_c
            lm_y += tx * tm_b + ty * tm_d
            tm_x = lm_x
          elif op == "T*":
            lm_x += -tl * tm_c
            lm_y += -tl * tm_d
            tm_x = lm_x
          elif op in ("Tj", "TJ", "'", '"'):
            if op in ("'", '"'):
              lm_x += -tl * tm_c
              lm_y += -tl * tm_d
              tm_x = lm_x
            if cur_xref is None or cur_xref not in self._xref_decoders:
              continue
            st, mp, bn, widths, is_two_byte = self._xref_decoders[cur_xref]
            ctm_scale = ((ctm[0] * ctm[0] + ctm[1] * ctm[1]) ** 0.5) or 1.0
            eff_fs = round(cur_fs * tm_scale * ctm_scale, 1)
            adv_fs = cur_fs * tm_scale
            is_bold = "bold" in bn.lower()
            items = list(operands[0]) if op == "TJ" else [operands[-1]]
            # Track exact horizontal cursor inside TJ so leftward overprint back-jumps
            # (positive kern > 500 in TJ) split into separate sub-spans for fake-bold dedup.
            seg_x = tm_x
            buf: List[str] = []

            def _flush_seg():
              nonlocal seg_x
              if buf:
                dx0 = seg_x - lm_x
                dx1 = tm_x - lm_x
                ux0 = lm_x + dx0 * (tm_a / tm_scale)
                uy0 = lm_y + dx0 * (tm_b / tm_scale)
                ux1 = lm_x + dx1 * (tm_a / tm_scale)
                uy1 = lm_y + dx1 * (tm_b / tm_scale)
                px0 = ux0 * ctm[0] + uy0 * ctm[2] + ctm[4]
                py0 = ux0 * ctm[1] + uy0 * ctm[3] + ctm[5]
                if crop_clip is not None and not (
                  crop_clip[0] - 2.0 <= px0 <= crop_clip[2] + 2.0
                  and crop_clip[1] - 2.0 <= py0 <= crop_clip[3] + 2.0
                ):
                  buf.clear()
                  return
                px1 = ux1 * ctm[0] + uy1 * ctm[2] + ctm[4]
                py1 = ux1 * ctm[1] + uy1 * ctm[3] + ctm[5]
                vx0, vy0 = _rot_pt(px0, py0)
                vx1, _ = _rot_pt(px1, py1)
                raw_spans.append(ContentStreamSpan(
                  y=round(vy0, 2), x=round(vx0, 2), x_end=round(vx1, 2),
                  size=eff_fs, script=st, text="".join(buf),
                  is_bold=is_bold, font_name=bn,
                ))
                buf.clear()

            for it in items:
              if isinstance(it, pikepdf.String):
                raw_bytes = bytes(it)
                if is_two_byte:
                  for k in range(0, len(raw_bytes) - 1, 2):
                    cid = (raw_bytes[k] << 8) | raw_bytes[k + 1]
                    if cid in mp:
                      buf.append(mp[cid])
                    tm_x += (widths.get(cid, 500.0) / 1000.0) * adv_fs
                else:
                  for b in raw_bytes:
                    if b in mp:
                      buf.append(mp[b])
                    elif b in _WIN1252_EXTRA:
                      buf.append(_WIN1252_EXTRA[b])
                    elif 32 <= b <= 126 or 160 <= b <= 255:
                      buf.append(chr(b))
                    tm_x += (widths.get(b, 500.0) / 1000.0) * adv_fs
              elif isinstance(it, (int, float, Decimal)):
                adj = float(it)
                if adj > 500.0 and buf:
                  _flush_seg()
                  tm_x -= (adj / 1000.0) * adv_fs
                  seg_x = tm_x
                else:
                  if st == "velthuis_dvng" and adj <= -180.0 and buf and not buf[-1].endswith(" "):
                    buf.append(" ")
                  tm_x -= (adj / 1000.0) * adv_fs
            _flush_seg()

        raw_spans = self._dedup_overprints(raw_spans)
        # Group spans into visual rows while attaching raised superscript numbers
        # (+3..+9 pt above current body line, smaller font) onto the same line.
        rows: List[Tuple[float, List[ContentStreamSpan]]] = []
        for idx, sp in enumerate(raw_spans):
          if not rows:
            rows.append((sp.y, [sp]))
            continue
          prev_y, prev_sps = rows[-1]
          prev_max_fs = max(s.size for s in prev_sps)
          dy = sp.y - prev_y
          # Case A: inline superscript number raised above current body row
          if (
            3.0 <= dy <= 9.0
            and sp.size <= prev_max_fs - 2.5
            and sp.text.strip().isdigit()
          ):
            sp.is_superscript = True
            prev_sps.append(sp)
            continue
          # Case B: footnote number (smaller, raised) emitted just BEFORE its body/footnote row
          if (
            len(prev_sps) == 1
            and prev_sps[0].size <= 9.5
            and prev_sps[0].text.strip().isdigit()
            and -7.5 <= dy <= -1.8
            and sp.size >= prev_sps[0].size + 2.0
          ):
            prev_sps[0].is_superscript = True
            rows[-1] = (sp.y, prev_sps + [sp])
            continue
          if abs(dy) <= self.y_tolerance:
            prev_sps.append(sp)
          else:
            rows.append((sp.y, [sp]))

        import statistics
        lines_out: List[ContentStreamLine] = []
        for y, sps in rows:
          nonsp = [s for s in sps if s.text.strip()]
          if nonsp:
            max_fs = max(s.size for s in nonsp)
            body_ys = [s.y for s in nonsp if s.size >= max_fs - 1.5]
            if body_ys:
              base_y = statistics.median(body_ys)
              for s in sps:
                if (
                  not s.is_superscript
                  and s.size <= max_fs - 2.5
                  and s.text.strip().isdigit()
                  and 1.8 <= (s.y - base_y) <= 9.5
                ):
                  s.is_superscript = True
          text = self._finalize_line_spans(sps, format_superscript=format_superscript)
          lines_out.append(ContentStreamLine(y=y, spans=sps, text=text))
        results.append((pnum, lines_out))
    return results


__all__ = [
  "ADHAWIN_CHAR_MAP",
  "ADHAWIN_FONT_FAMILIES",
  "AdhawinTamilConverter",
  "ContentStreamLine",
  "ContentStreamSpan",
  "DEVA_SUPPLEMENTAL_CHAR_MAP",
  "DV_TT_FONT_FAMILIES",
  "DvTtConverter",
  "DvTtSurekhConverter",
  "EGRANTAMIL_GLYPH_NAME_MAP",
  "EGrantamilConverter",
  "ExtractedLine",
  "ExtractedSpan",
  "HiddenGlyphInfo",
  "KRUTIDEV_FONT_FAMILIES",
  "LATHA_GLYPH_NAME_MAP",
  "MYLAI_SRI_FONT_FAMILIES",
  "MylaiSriConverter",
  "NIRMALA_TAMIL_GLYPH_MAP",
  "OpenTypeDevanagariConverter",
  "PdfContentStreamExtractor",
  "PdfFontExtractor",
  "SANSKRIT98_FONT_FAMILIES",
  "SANSKRIT99_CHAR_MAP",
  "SANSKRIT99_FONT_FAMILIES",
  "SD_TT_CHAR_MAP",
  "SD_TT_FONT_FAMILIES",
  "NEO_DEVANAGARI_FONT_FAMILIES",
  "SHREE_DEV7_FONT_FAMILIES",
  "SOUTH_ASIA_ROMAN_FONT_FAMILIES",
  "SHUSHA_FONT_FAMILIES",
  "Sanskrit98Converter",
  "Sanskrit99Converter",
  "ShreeDev7Converter",
  "ShushaConverter",
  "TAM_CHAR_MAP",
  "TAM_FONT_FAMILIES",
  "TamConverter",
  "build_egrantamil_map_from_pdf",
  "build_opentype_devanagari_gid_map",
  "build_opentype_devanagari_glyph_map",
  "build_opentype_devanagari_pua_map",
  "decode_adhawin_tamil",
  "decode_balaram_iast",
  "decode_deva_supplemental",
  "decode_devanagari_visual",
  "decode_dv_tt",
  "decode_egrantamil",
  "decode_indology_pua_diacritics",
  "decode_latha_glyph_name",
  "decode_mylai_sri_tamil",
  "decode_neo_devanagari",
  "decode_sanskrit99",
  "decode_south_asia_roman",
  "decode_sd_tt",
  "decode_shree_dev7",
  "decode_shusha",
  "decode_tam_tamil",
  "decode_transindic_combining",
  "detect_hidden_space_glyphs",
  "extract_pdf_text",
  "extract_rawdict_with_gap_spaces",
  "find_system_font",
  "flattened_glyf_signature",
  "merge_same_y_lines",
  "normalize_cup_oup_diacritics",
  "normalize_font_family",
  "reattach_latex_floating_accents",
  "reorder_tamil_visual",
  "strip_subset_prefix",
]
