"""Split interleaved Sanskrit root verses and prose commentaries into structured `<details>` clusters.

Generalizes formatting of texts where bare verses (`॥ ch-v ॥` or unnumbered half-verses)
and Sanskrit prose commentaries (such as Jayaratha's Viveka) alternate without pre-existing
`<details>` wrappers:

1. Splits commentary lead-ins glued onto verse beginnings (including sandhi forms such as
   ``इत्याशङ्क्याह``, ``तदाह``, and ``प्रथमार्धेनोपसंहरति``).
2. Matches any pre-existing bare ``विश्वास-प्रस्तुतिः`` above a curated ``मूलम्`` block.
3. Distinguishes numbered stanzas, compound-split long-metre pādas, unnumbered ardhas,
   colophons, chapter-intro commentary/maṅgalas, quotes, and pratīka prose glosses.
4. Emits `<details open><summary>विश्वास-प्रस्तुतिः</summary>` paired with
   `<details><summary>सर्वाष् टीकाः</summary>` wrapping translations (`English`), `मूलम्`,
   and commentary (`विस्तारः (द्रष्टुं नोद्यम्)`), leaving chapter-intro blocks unwrapped.
"""

from __future__ import annotations

import difflib
import os
from collections.abc import Callable, Sequence

import regex

from doc_curation.md.content_processor.commentary import helper as commentary_helper
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.file import MdFile

_DEV_TO_ASCII_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
_FRONTMATTER_RE = regex.compile(
  r"\A(?:\+\+\+.*?^\+\+\+|---.*?^---)[ \t]*\n*",
  flags=regex.DOTALL | regex.MULTILINE,
)

# Verb stems introducing a following root verse; `\S*ाह` covers sandhi compounds
# (`तदाह`, `इत्याह`, `इत्याशङ्क्याह`, `तदेवाह`) while `\bआह` catches standalone `आह`.
DEFAULT_LEADIN_VERBS = (
  r"(?:\S*ाह|\bआह|उपक्रमते|\S*ोपक्रमते|प्रतिजानीते|\S*[उो]पसंहरति|दर्शयति|विभजति|समाधत्ते|"
  r"\S*पठति|प्रपञ्चयति|अतिदिशति|निर्णयति|अभिधत्ते|सङ्गिरते|विवृणोति|प्रदर्शयति|"
  r"लक्षयति|संवादयति|अवतारयति|उपोद्घातयति|उपक्षिपति|सन्दधत्|आशङ्कते|ब्रूते|वक्ति|"
  r"व्याचष्टे|निगमयति|प्रशमयति|उपपादयति|अभिमुखयति|निराकरोति|उदाहरति)"
)

ABHINAVA_LEADIN_RE = regex.compile(
  rf"(?:--|-\s+[–—]|(?:\s|[?:।॥\"])\s*-\s*$|[–—]\s*$|{DEFAULT_LEADIN_VERBS}\s*[-–—↓।]*\s*$|"
  r"(?:तदुक्तम्|यदुक्तम्|तत्र\s+हेतुः|इति)\s*-\s*$)"
)
ABHINAVA_VERB_LEADIN_RE = regex.compile(rf"{DEFAULT_LEADIN_VERBS}\s*(?:[-–—↓]+|।\s*$)")

QUOTE_INTRO_RE = regex.compile(
  r"(?:यदुक्तम्|तदुक्तम्|यथोक्तम्|उक्तं\s*च|उक्तम्|यदाहुः|तदाहुः|यद्वक्ष्यति|इति\s*वक्ष्यति|यथाह|तद्यथा|"
  r"तथा\s*चोक्तम्|तथा\s*चाह)"
  r"(?:\s+(?:तत्र|तेन|अनेन|श्री\S*))?\s*[-–—↓]+\s*$"
  r"|^(?:तथा\s*च|तद्यथा|यदुक्तं\s*तत्र|तदुक्तं\s*तत्र)\s*[-–—↓]*\s*$"
)
STRICT_PROSE_START_RE = regex.compile(
  r'^(?:["“\']|इह\s+खलु|न\s+चैवम्|तथा\s+चोक्त\S*\s*[-–—]|इति\s*(?:[।॥]|भावः|अर्थः|शेषः|यावत्|शिवम्)|इत्यादि\b)'
)
DEFAULT_ABHI_COLOPHON_RE = regex.compile(r"^\s*इति\s+(?:श्रीमदाचार्याभिनवगुप्त|श्रामदाचार्याभिनवगुप्त)")
DEFAULT_COMMENTARY_COLOPHON_RE = regex.compile(r"जयरथ|जयद्रथ|विवेकाभिख्य|प्रकाशाख्यव्याख्योपेते")
DEFAULT_CHAPTER_HEADER_RE = regex.compile(r"^\s*\S+माह्निकम्\s*$")
QUOTE_CLOSER_NEXT_RE = regex.compile(r'^["“]?\s*(?:इति(?:\s|$|[।॥])|इत्यादि|इत्याद्य|"\s*$)')

_UNNUM_PROSE_CUES_RE = regex.compile(
  r",|"
  r"(?:^|\s)इति(?:\s|$|[।॥])|^इत्यादि|त्यादि(?:ना)?\s*[।॥]|"
  r"त्यर्थः|त्यनेन|इत्याख्य|शब्दो?\s|शब्देन|शब्दात्|शब्दाद्|विवरण|प्रकरण|इत्यत|आख्या\s|"
  r"निरूपितम्|उदीरितम्|श्रुतिविरोध|समनन्तरमेव|विचारितमिति|प्राग्व्याख्यान|"
  r"परामर्शः|परामृष्टः|कटाक्षीकृत|प्रमेयमुक्तम्|निबन्धनत्वं\s+हेतुः|हेतुः\s*॥|विभज्य\s+व्याख्यात|"
  r"प्रकारेण\s*[।॥]|ह्यर्थे|अर्थे\s*॥|(?:शब्दः|च्छब्दः)\s*॥|इयता\s+च|अत\s+एव\s+अत्र|"
  r"\S+ति\s+(?:भावः|शेषः|अर्थः|उक्तप्राय)|उक्तप्रायम्|दोषः\s*॥|संवादः\s*॥|"
  r"न\s+केवलं\s|अनाश्वासात्\s*॥|रहस्य\s+आचारः\s*॥|"
  r"(?:ेति|मिति|तीति|रिति|ीति)\s*[।॥]\s*$"
)

DEFAULT_EXTRA_GLUED_SPLITTERS: tuple[regex.Pattern, ...] = (
  regex.compile(r"^(.*?प्रतिजानीते)\s+(उच्यते\s+त्रिकशास्त्र.*[।॥]\s*)$"),
  regex.compile(r"^(तदाह)\s+([^\"“\s].*॥\s*[०-९]+-[०-९]+\s*॥\s*)$"),
  regex.compile(r"^(एतदेव\s+प्रथमार्धेनोपसंहरति)\s+(इत्येष\s+दर्शितो.*[।॥]\s*)$"),
)


def parse_devanagari_int(text: str) -> int:
  """Parse a Devanagari-numeral integer string to ``int``."""
  return int(text.translate(_DEV_TO_ASCII_DIGITS))


def to_devanagari_int(num: int) -> str:
  """Format a non-negative integer using Devanagari digits."""
  return "".join(chr(0x0966 + int(d)) for d in str(num))


def consonant_skeleton(text: str) -> str:
  """Return consonant-only skeleton after stripping ``+++(...)+++`` annotations."""
  s = regex.sub(r"\+\+\+\(.*?\)\+\+\+", "", text, flags=regex.DOTALL)
  s = regex.sub(r"[^\u0915-\u0939]", "", s)
  # Fold frequent OCR confusions (`ङ`/`ड`, `ब`/`व`) for matching curated variants.
  return s.replace("ङ", "ड").replace("ब", "व")


def _sanskrit_syllable_count(text: str) -> int:
  """Approximate Devanagari syllable (akṣara) count excluding editorial notes."""
  s = regex.sub(r"\+\+\+\(.*?\)\+\+\+", "", text)
  return len(
    regex.findall(
      r"[\u0904-\u0914]|[\u0915-\u0939](?!\u094d|[\u093e-\u094c\u0962\u0963])|[\u093e-\u094c\u0962\u0963]",
      s,
    )
  )


def ensure_verse_line_breaks(raw_text: str) -> str:
  """Ensure multi-line verse lines carry trailing two spaces for Markdown line breaks."""
  lines = [line.rstrip() for line in raw_text.strip().splitlines()]
  if len(lines) <= 1:
    return raw_text.strip()
  out: list[str] = []
  for idx, line in enumerate(lines):
    if idx < len(lines) - 1 and line.strip():
      out.append(line + "  ")
    else:
      out.append(line)
  return "\n".join(out)


def load_chapter_verse_lookup(paths: Sequence[str | os.PathLike]) -> dict[tuple[int, int], str]:
  """Build a ``(chapter, verse) -> verse_text`` lookup map from canonical verse files."""
  lookup: dict[tuple[int, int], str] = {}
  for path in paths:
    if not path or not os.path.isfile(path):
      continue
    _, body = MdFile(str(path)).read()
    paras = [p.strip() for p in regex.split(r"\n(?:[ \t]*\n)+", body.strip()) if p.strip()]
    for p in paras:
      for m in regex.finditer(r"॥\s*([०-९]+)\s*-\s*([०-९]+)\s*॥", p):
        ch = parse_devanagari_int(m.group(1))
        v = parse_devanagari_int(m.group(2))
        if (ch, v) not in lookup and not p.lstrip().startswith('"') and "इत्यादि" not in p:
          lookup[(ch, v)] = p
  return lookup


def split_glued_verse_leadins(
  text: str,
  *,
  leadin_verbs: str = DEFAULT_LEADIN_VERBS,
  extra_splitters: Sequence[regex.Pattern] = DEFAULT_EXTRA_GLUED_SPLITTERS,
) -> str:
  """Separate prose lead-in verbs glued onto following root verse lines onto blank-line blocks."""
  glued_re = regex.compile(rf"^(.*?{leadin_verbs}\s*(?:[-–—↓]+|।\s*))\s*([^\"“\s].*[।॥]\s*)$")
  standalone_leadin_re = regex.compile(r"^(?:तमेवाह|तामेवाह|तदेवाह|तदाह|एतदेवाह|इत्याह)\s*[-–—↓]*\s*$")
  trailing_leadin_re = regex.compile(rf"{leadin_verbs}\s*(?:[-–—↓]+|।\s*)$")

  raw_lines = text.splitlines()
  out_lines: list[str] = []
  for idx, line in enumerate(raw_lines):
    s = line.replace("$$$$$", "")
    st = s.strip()
    if out_lines and out_lines[-1].strip() and not st.startswith('"') and standalone_leadin_re.match(st):
      out_lines.append("")

    m = glued_re.match(st)
    if not m:
      for pat in extra_splitters:
        m = pat.match(st)
        if m:
          break
    if m:
      after = m.group(2).strip()
      has_ch_num = bool(regex.search(r"॥\s*[०-९]+-[०-९]+\s*॥", after))
      if not has_ch_num and (
        after.startswith('"')
        or regex.search(r"(?:इत्यादि|इत्यर्थः)\s*[।॥]*$", after)
        or regex.search(r"इति\s*[।॥]*$", after)
      ):
        m = None
    if m:
      out_lines.append(m.group(1).strip() + "  ")
      out_lines.append("")
      out_lines.append(m.group(2).strip() + "  ")
      continue

    out_lines.append(s)
    if (
      idx + 1 < len(raw_lines)
      and raw_lines[idx + 1].strip()
      and not st.startswith('"')
      and trailing_leadin_re.search(st)
      and not QUOTE_INTRO_RE.search(st)
      and not raw_lines[idx + 1].strip().startswith('"')
    ):
      out_lines.append("")
  return "\n".join(out_lines)


def extract_adjacent_vipra_for_mula(gap_text: str, mula_body: str) -> tuple[str, str | None]:
  """Peel a matching bare ``विश्वास-प्रस्तुतिः`` suffix immediately preceding a curated ``मूलम्``.

  Returns ``(remaining_gap_text, vipra_text_or_None)``. Stops upward scanning at real
  prose lead-ins (``--``, ``↓``, or verb lead-ins outside ``+++(...)+++``) rather than
  hyphenated samāsa words.
  """
  target_sk = consonant_skeleton(mula_body)
  if not target_sk:
    return gap_text, None
  lines = gap_text.splitlines()
  end = len(lines)
  while end > 0 and not lines[end - 1].strip():
    end -= 1
  if end == 0:
    return gap_text, None

  best_start = None
  best_ratio = 0.0
  for start in range(end - 1, max(-1, end - 22), -1):
    st = lines[start].strip()
    st_no_anno = regex.sub(r"\+\+\+\(.*?\)\+\+\+", "", st, flags=regex.DOTALL).strip()
    if (
      st_no_anno.endswith("--")
      or " --" in st_no_anno
      or "↓" in st_no_anno
      or ABHINAVA_VERB_LEADIN_RE.search(st_no_anno)
    ) and "॥" not in st:
      break
    cand = "\n".join(lines[start:end])
    cand_sk = consonant_skeleton(cand)
    if not cand_sk:
      continue
    if cand_sk == target_sk:
      best_start = start
      break
    if min(len(cand_sk), len(target_sk)) >= 10:
      if target_sk.startswith(cand_sk) and len(cand_sk) >= 20:
        ratio = 0.85
      else:
        ratio = difflib.SequenceMatcher(None, cand_sk, target_sk).ratio()
      if ratio >= 0.80 and ratio > best_ratio and (cand_sk[:6] == target_sk[:6] or cand_sk[-6:] == target_sk[-6:]):
        best_ratio = ratio
        best_start = start
    if len(cand_sk) > len(target_sk) + 25:
      break

  if best_start is not None:
    return "\n".join(lines[:best_start]).rstrip(), "\n".join(lines[best_start:end]).strip()
  return gap_text, None


def is_clean_verse_candidate(
  paragraph: str,
  ch_dev: str,
  *,
  allow_leading_quote: bool = False,
  colophon_re: regex.Pattern = DEFAULT_ABHI_COLOPHON_RE,
  commentary_colophon_re: regex.Pattern = DEFAULT_COMMENTARY_COLOPHON_RE,
) -> bool:
  """Return True if a non-empty paragraph plausibly represents root verse text."""
  st = paragraph.strip()
  if not st:
    return False
  if not allow_leading_quote and st.startswith(('"', "“")):
    return False
  if st.endswith(('"', "”")):
    return False
  if colophon_re.match(st) or commentary_colophon_re.search(st) or "इति शिवम्" in st or "समाप्तोऽयं" in st:
    return False
  if allow_leading_quote and st.startswith(('"', "“")):
    if not regex.match(rf'^["“].*["”].*॥\s*{ch_dev}\s*-', st):
      return False
  elif STRICT_PROSE_START_RE.match(st):
    return False
  if ABHINAVA_LEADIN_RE.search(st) and not regex.search(rf"॥\s*{ch_dev}\s*-\s*[०-९]+\s*॥", st):
    return False
  if regex.search(r"(?:इत्यादि|इत्यर्थः|इति\s*भावः|इति\s*यावत्|इति\s*शेषः)\s*[।॥\s०-९]*$", st):
    return False
  if not regex.search(rf"॥\s*{ch_dev}\s*-\s*[०-९]+\s*॥", st) and (
    regex.search(r"(?:मिति|इति)\s*॥\s*[०-९]+\s*॥\s*$", st)
    or ("," in st and '"' in st and any(len(line) > 100 for line in st.splitlines()))
  ):
    return False
  lines = [line.strip() for line in st.splitlines() if line.strip()]
  if any(len(line) > 155 for line in lines):
    return False
  return not any(
    regex.search(r"\([०-९\u0900-\u097f।\s]+\d*\)\s*$", line)
    and not regex.search(rf"॥\s*{ch_dev}\s*-\s*[०-९]+\s*॥", line)
    for line in lines
  )


def is_strict_unnumbered_ardha(
  paragraph: str,
  ch_dev: str,
  *,
  allow_closing_iti: bool = False,
  allow_bare_pratika: bool = True,
  colophon_re: regex.Pattern = DEFAULT_ABHI_COLOPHON_RE,
  commentary_colophon_re: regex.Pattern = DEFAULT_COMMENTARY_COLOPHON_RE,
) -> bool:
  """Return True for a clean unnumbered half-verse (``अर्धश्लोकः``), excluding pratīka glosses."""
  p_norm = regex.sub(r"\(\S{1,6}\)\s*॥\s*$", "॥", paragraph.strip())
  if not is_clean_verse_candidate(
    p_norm,
    ch_dev,
    allow_leading_quote=False,
    colophon_re=colophon_re,
    commentary_colophon_re=commentary_colophon_re,
  ):
    return False
  lines = [line.strip() for line in p_norm.splitlines() if line.strip()]
  if len(lines) >= 2 and lines[-1] == "॥":
    lines = lines[:-1]
  st = "\n".join(lines)
  if not lines or len(lines) > 2:
    return False
  if any(
    QUOTE_INTRO_RE.search(line)
    or (ABHINAVA_LEADIN_RE.search(line) and not (line.endswith("-") and not line.endswith("--")))
    for line in lines
  ):
    return False
  if "--" in st or "—" in st or '"' in st or "“" in st or "?" in st or "(" in st or ")" in st or "…" in st or "..." in st:
    return False
  if regex.search(r"॥\s*[०-९]+\s*॥", st):
    return False
  if _sanskrit_syllable_count(st) < 12:
    return False
  prose_target = regex.sub(r"^इति\b", "", st).strip() if allow_closing_iti else st
  if _UNNUM_PROSE_CUES_RE.search(prose_target):
    return False
  if not allow_bare_pratika and regex.match(r"^(?:न\s+तथा\s+दृढामिति|\S+(?:ेति|मिति|तीति|रिति|्येति|्वेति|निति|दिति))\s", st):
    return False
  if not regex.search(r"[।॥-]$", lines[-1]):
    return False
  return not (len(lines) == 1 and (lines[0].count("।") > 1 or len(lines[0]) > 68))


def is_strict_pre_mula_line(
  paragraph: str,
  ch_dev: str,
  *,
  colophon_re: regex.Pattern = DEFAULT_ABHI_COLOPHON_RE,
  commentary_colophon_re: regex.Pattern = DEFAULT_COMMENTARY_COLOPHON_RE,
) -> bool:
  """Return True when ``paragraph`` is an unnumbered preceding half/pāda of a following verse."""
  if not is_clean_verse_candidate(
    paragraph,
    ch_dev,
    allow_leading_quote=False,
    colophon_re=colophon_re,
    commentary_colophon_re=commentary_colophon_re,
  ):
    return False
  st = paragraph.strip()
  if "--" in st or "—" in st or '"' in st or "“" in st or "?" in st or "(" in st or ")" in st or "…" in st:
    return False
  if regex.search(r"॥\s*[०-९]+\s*॥", st):
    return False
  if _UNNUM_PROSE_CUES_RE.search(st):
    return False
  lines = [line.strip() for line in st.splitlines() if line.strip()]
  if any(QUOTE_INTRO_RE.search(line) or ABHINAVA_LEADIN_RE.search(line) or regex.search(r"(?:तत्र|तथा|अत्र|इति)-$", line) for line in lines):
    return False
  return len(lines) <= 4 and not any(len(line) > 85 for line in lines)


def classify_mixed_verse_commentary(
  paras: list[str],
  chapter_num: int,
  *,
  last_v_init: int = 0,
  has_seen_mula_before: bool = False,
  is_file_top_gap: bool = False,
  chapter_header_re: regex.Pattern = DEFAULT_CHAPTER_HEADER_RE,
  colophon_re: regex.Pattern = DEFAULT_ABHI_COLOPHON_RE,
  commentary_colophon_re: regex.Pattern = DEFAULT_COMMENTARY_COLOPHON_RE,
) -> tuple[list[str], int, set[int]]:
  """Classify paragraphs into ``CHAPTER_HDR``, ``INTRO_VIVEKA``, ``MULA``, ``MULA_COL``, or ``VIVEKA``."""
  ch_dev = to_devanagari_int(chapter_num)
  labels = ["UNK"] * len(paras)
  found_v: set[int] = set()
  last_v = last_v_init

  in_quote = [False] * len(paras)
  q_open = False
  for i, p in enumerate(paras):
    st = p.strip()
    if q_open:
      in_quote[i] = True
      if '"' in st or "”" in st or regex.match(r'^["“]?\s*(?:इति\b)', st):
        q_open = False
      continue
    if st.startswith(('"', "“")):
      if st.count('"') % 2 == 1 and not st.endswith('"'):
        q_open = True
        in_quote[i] = True
      elif (st.startswith('"') and st.endswith('"')) or st == '"':
        in_quote[i] = True
    if QUOTE_INTRO_RE.search(st) and i + 1 < len(paras) and not regex.search(rf"॥\s*{ch_dev}\s*-\s*[०-९]+\s*॥", paras[i + 1]):
      q_open = True

  for i, p in enumerate(paras):
    st = p.strip()
    if (
      st == '"'
      or (
        st.endswith('"')
        and not st.startswith('"')
        and not regex.search(r"॥\s*(?:[०-९]+-)?[०-९]+\s*॥", st)
        and st.count('"') == 1
      )
    ) and len(st.splitlines()) <= 2 and (st == '"' or regex.search(r'[।॥]\s*"$', st)):
      in_quote[i] = True
      k = i - 1
      steps = 0
      while k >= 0 and steps < 4:
        pk = paras[k].strip()
        if regex.search(r"॥\s*(?:[०-९]+-)?[०-९]+\s*॥", pk) or ABHINAVA_LEADIN_RE.search(pk) or "--" in pk:
          break
        in_quote[k] = True
        steps += 1
        if pk.startswith('"') or QUOTE_INTRO_RE.search(pk):
          break
        k -= 1

  has_next_verse_num = [
    bool(regex.search(r"॥\s*(?:[०-९]+-)?[०-९]+\s*॥", p)) and not p.lstrip().startswith('"') and "--" not in p
    for p in paras
  ]

  for i, p in enumerate(paras):
    if is_file_top_gap and i == 0 and chapter_header_re.match(p):
      labels[i] = "CHAPTER_HDR"
      continue
    if colophon_re.match(p) and not commentary_colophon_re.search(p):
      labels[i] = "MULA_COL"
      continue
    if commentary_colophon_re.search(p) or "इति शिवम्" in p or "समाप्तोऽयं" in p:
      labels[i] = "VIVEKA"
      continue

    ms = list(regex.finditer(rf"॥\s*{ch_dev}\s*-\s*([०-९]+)(?:\s*-\s*([०-९]+))?\s*॥", p))
    if (
      ms
      and is_clean_verse_candidate(
        p, ch_dev, allow_leading_quote=True, colophon_re=colophon_re, commentary_colophon_re=commentary_colophon_re
      )
      and not regex.match(r'^["“][^"”]+["”]\s*इति\b', p)
      and "--" not in p
    ):
      labels[i] = "MULA"
      for m_item in ms:
        n1 = parse_devanagari_int(m_item.group(1))
        n2 = parse_devanagari_int(m_item.group(2) or m_item.group(1))
        if n2 < last_v and (last_v // 100) >= 1:
          cand = (last_v // 100) * 100 + n2
          if last_v < cand <= last_v + 5:
            n1 = n2 = cand
        for k in range(n1, n2 + 1):
          found_v.add(k)
        last_v = max(last_v, n2)
      continue

    if not in_quote[i]:
      sm = list(regex.finditer(r"॥\s*([०-९]+)\s*॥", p))
      if (
        sm
        and is_clean_verse_candidate(
          p, ch_dev, allow_leading_quote=False, colophon_re=colophon_re, commentary_colophon_re=commentary_colophon_re
        )
        and "--" not in p
        and (i == 0 or not QUOTE_INTRO_RE.search(paras[i - 1]))
      ):
        is_intro_mangala = (
          is_file_top_gap
          and not has_seen_mula_before
          and any('" विवेक' in x for x in paras[:i])
          and i <= 10
          and not any(ABHINAVA_LEADIN_RE.search(x) for x in paras[:i])
        )
        if not is_intro_mangala:
          v_first = parse_devanagari_int(sm[0].group(1))
          v_last = parse_devanagari_int(sm[-1].group(1))
          if (
            (last_v == 0 and v_first == 1 and i > 0 and ABHINAVA_LEADIN_RE.search(paras[i - 1]))
            or (last_v > 0 and last_v < v_first <= last_v + 6)
          ) and (i + 1 >= len(paras) or has_next_verse_num[i + 1] or not QUOTE_CLOSER_NEXT_RE.match(paras[i + 1])):
            labels[i] = "MULA"
            for m_item in sm:
              found_v.add(parse_devanagari_int(m_item.group(1)))
            last_v = max(last_v, v_last)

  changed = True
  while changed:
    changed = False
    first_mula = next((k for k, lbl in enumerate(labels) if lbl in ("MULA", "MULA_COL")), len(paras))
    for i, p in enumerate(paras):
      if labels[i] != "UNK" or in_quote[i]:
        continue
      if (
        i + 1 < len(paras)
        and labels[i + 1] != "MULA"
        and QUOTE_CLOSER_NEXT_RE.match(paras[i + 1])
        and not colophon_re.match(paras[i + 1])
      ):
        continue
      if (
        i + 1 < len(paras)
        and labels[i + 1] == "MULA"
        and is_strict_pre_mula_line(p, ch_dev, colophon_re=colophon_re, commentary_colophon_re=commentary_colophon_re)
      ):
        if is_file_top_gap and not has_seen_mula_before and i < first_mula - 4:
          continue
        labels[i] = "MULA"
        changed = True
        continue

      prev_is_lead = (
        i > 0
        and labels[i - 1] not in ("MULA", "MULA_COL", "CHAPTER_HDR")
        and ABHINAVA_VERB_LEADIN_RE.search(paras[i - 1])
        and not QUOTE_INTRO_RE.search(paras[i - 1])
      )
      next_is_mula_col = i + 1 < len(paras) and labels[i + 1] == "MULA_COL"
      allow_close_iti = bool(next_is_mula_col or (prev_is_lead and regex.search(r"पसंहरति", paras[i - 1])))
      left_mula = i > 0 and labels[i - 1] == "MULA"
      st_cur = p.strip()
      is_ablative_reason = bool(
        len(st_cur.splitlines()) == 1
        and regex.search(r"(?:सद्भावात्|अभावात्|हेतुत्वात्|अभावतः)\s*[।॥]\s*$", st_cur)
        and left_mula
        and not prev_is_lead
      )
      if (
        not is_ablative_reason
        and is_strict_unnumbered_ardha(
          p,
          ch_dev,
          allow_closing_iti=allow_close_iti,
          allow_bare_pratika=not (left_mula and st_cur.endswith(("॥", "।"))),
          colophon_re=colophon_re,
          commentary_colophon_re=commentary_colophon_re,
        )
        and (left_mula or prev_is_lead or next_is_mula_col)
      ):
        if is_file_top_gap and not has_seen_mula_before and i < first_mula - 2:
          continue
        labels[i] = "MULA"
        changed = True

  first_mula_idx = next((k for k, lbl in enumerate(labels) if lbl in ("MULA", "MULA_COL")), len(paras))
  for i, lbl in enumerate(labels):
    if lbl == "UNK":
      if is_file_top_gap and not has_seen_mula_before and i < first_mula_idx:
        labels[i] = "INTRO_VIVEKA"
      else:
        labels[i] = "VIVEKA"
  return labels, last_v, found_v


def build_vp_and_mula_pair(
  raw_verse: str,
  chapter_num: int,
  verse_lookup: dict[tuple[int, int], str] | None = None,
  *,
  do_hyphene: bool = True,
  hyphenator_fn: Callable[[str], str] | None = None,
) -> str:
  """Render paired ``विश्वास-प्रस्तुतिः`` (open) and ``मूलम्`` (closed) `<details>` blocks."""
  if hyphenator_fn is None and do_hyphene:
    from doc_curation.sanskrit.hyphenator import hyphene

    hyphenator_fn = lambda s: hyphene(s, clause_newlines=False)

  has_manual_anno = "+++" in raw_verse or "**" in raw_verse
  has_word_hyphen = bool(regex.search(r"[\u0905-\u0963]-[\u0905-\u0963]", raw_verse))
  ch_dev = to_devanagari_int(chapter_num)
  lookup = verse_lookup or {}

  if has_manual_anno or has_word_hyphen:
    vp_txt = ensure_verse_line_breaks(raw_verse)
    if do_hyphene and not has_word_hyphen and hyphenator_fn is not None:
      vp_txt = hyphenator_fn(vp_txt)
    m = regex.findall(rf"॥\s*{ch_dev}\s*-\s*([०-९]+)\s*॥", raw_verse)
    mula_txt = None
    if len(m) == 1:
      v_num = parse_devanagari_int(m[0])
      cand = lookup.get((chapter_num, v_num))
      if cand and difflib.SequenceMatcher(None, consonant_skeleton(raw_verse), consonant_skeleton(cand)).ratio() >= 0.85:
        mula_txt = ensure_verse_line_breaks(cand)
    if mula_txt is None:
      stripped = regex.sub(r"\+\+\+\(.*?\)\+\+\+", "", raw_verse, flags=regex.DOTALL).replace("**", "")
      stripped = regex.sub(r"(?<=[\u0905-\u0963])-(?=[\u0905-\u0963])", "", stripped)
      stripped = regex.sub(r"\+(?=[\u0905-\u097f])", "", stripped)
      stripped = regex.sub(r"[ \t]{2,}(?=\S)", " ", stripped)
      mula_txt = ensure_verse_line_breaks(stripped)
  else:
    mula_txt = ensure_verse_line_breaks(raw_verse)
    vp_txt = hyphenator_fn(mula_txt) if (do_hyphene and hyphenator_fn is not None) else mula_txt

  return (
    f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp_txt}\n</details>\n\n"
    f"<details><summary>मूलम्</summary>\n\n{mula_txt}\n</details>"
  )


def _format_gap_items(
  paras: list[str],
  labels: list[str],
  chapter_num: int,
  verse_lookup: dict[tuple[int, int], str] | None,
  *,
  do_hyphene: bool,
  hyphenator_fn: Callable[[str], str] | None,
  commentary_title: str,
) -> list[str]:
  emitted: list[str] = []
  i = 0
  n = len(paras)

  if i < n and labels[i] == "CHAPTER_HDR":
    emitted.append(paras[i].strip())
    i += 1
  intro_buf: list[str] = []
  while i < n and labels[i] == "INTRO_VIVEKA":
    intro_buf.append(paras[i].strip())
    i += 1
  if intro_buf:
    emitted.append(f"<details><summary>{commentary_title}</summary>\n\n" + "\n\n".join(intro_buf) + "\n</details>")

  lead_viv: list[str] = []
  while i < n and labels[i] == "VIVEKA":
    lead_viv.append(paras[i].strip())
    i += 1
  if lead_viv:
    emitted.append(f"<details><summary>{commentary_title}</summary>\n\n" + "\n\n".join(lead_viv) + "\n</details>")

  while i < n:
    mula_buf: list[tuple[str, str]] = []
    while i < n and labels[i] in ("MULA", "MULA_COL"):
      mula_buf.append((labels[i], paras[i].strip()))
      i += 1
    units: list[str] = []
    pending_parts: list[str] = []
    for idx_m, (mlbl, mtxt) in enumerate(mula_buf):
      if mlbl == "MULA_COL":
        if pending_parts:
          units.append("\n\n".join(pending_parts))
          pending_parts = []
        units.append(mtxt)
        continue
      pending_parts.append(mtxt)
      if regex.search(r"॥\s*$", mtxt.splitlines()[-1].strip()) or idx_m == len(mula_buf) - 1:
        units.append("\n\n".join(pending_parts))
        pending_parts = []
    if pending_parts:
      units.append("\n\n".join(pending_parts))

    viv_buf: list[str] = []
    while i < n and labels[i] == "VIVEKA":
      viv_buf.append(paras[i].strip())
      i += 1

    for u in units:
      emitted.append(
        build_vp_and_mula_pair(
          u,
          chapter_num,
          verse_lookup,
          do_hyphene=do_hyphene,
          hyphenator_fn=hyphenator_fn,
        )
      )
    if viv_buf:
      emitted.append(f"<details><summary>{commentary_title}</summary>\n\n" + "\n\n".join(viv_buf) + "\n</details>")

  return emitted


def format_interleaved_verse_commentary(
  content: str,
  *,
  chapter_num: int,
  verse_lookup: dict[tuple[int, int], str] | None = None,
  do_hyphene: bool = True,
  hyphenator_fn: Callable[[str], str] | None = None,
  pre_cleaner: Callable[[str], str] | None = None,
  commentary_title: str = "विस्तारः (द्रष्टुं नोद्यम्)",
  wrapper_title: str = "सर्वाष् टीकाः",
  titles_before_mula: tuple[str, ...] = ("English",),
  extra_glued_splitters: Sequence[regex.Pattern] = DEFAULT_EXTRA_GLUED_SPLITTERS,
  chapter_header_re: regex.Pattern = DEFAULT_CHAPTER_HEADER_RE,
  colophon_re: regex.Pattern = DEFAULT_ABHI_COLOPHON_RE,
  commentary_colophon_re: regex.Pattern = DEFAULT_COMMENTARY_COLOPHON_RE,
) -> str:
  """Format mixed verse+commentary Markdown into structured ``विश्वास-प्रस्तुतिः`` / ``सर्वाष् टीकाः`` clusters.

  Preserves frontmatter, pre-existing `<details>` blocks, bare pre-``मूलम्`` curated
  ``विश्वास-प्रस्तुतिः`` lines, and unwrapped chapter-intro blocks before the first
  ``विश्वास-प्रस्तुतिः``. Idempotent when re-run on already-formatted files.
  """
  fm_match = _FRONTMATTER_RE.match(content or "")
  prefix = fm_match.group(0) if fm_match else ""
  raw_body = content[len(prefix) :] if fm_match else (content or "")
  body = pre_cleaner(raw_body) if pre_cleaner is not None else raw_body

  if hyphenator_fn is None and do_hyphene:
    from doc_curation.sanskrit.hyphenator import hyphene

    hyphenator_fn = lambda s: hyphene(s, clause_newlines=False)

  items = details_common.split_details_and_gaps(body, skip_js_includes=False)
  out_parts: list[str] = []
  last_v = 0
  ch_dev = to_devanagari_int(chapter_num)

  for idx, (blk, txt) in enumerate(items):
    if blk is not None:
      if blk.title == "मूलम्":
        for m in regex.finditer(rf"॥\s*(?:{ch_dev}\s*-\s*)?([०-९]+)(?:\s*-\s*([०-९]+))?\s*॥", blk.body):
          last_v = max(last_v, parse_devanagari_int(m.group(2) or m.group(1)))
      out_parts.append(blk.raw.strip())
      continue

    cleaned = split_glued_verse_leadins(txt, extra_splitters=extra_glued_splitters)
    extracted_vp = None
    if (
      cleaned.strip()
      and idx + 1 < len(items)
      and items[idx + 1][0] is not None
      and items[idx + 1][0].title == "मूलम्"
    ):
      cleaned, extracted_vp = extract_adjacent_vipra_for_mula(cleaned, items[idx + 1][0].body)

    paras = [p.strip() for p in regex.split(r"\n(?:[ \t]*\n)+", cleaned.strip()) if p.strip()]
    if paras:
      has_seen = any(
        (items[j][0] is not None and items[j][0].title in ("मूलम्", "विश्वास-प्रस्तुतिः")) for j in range(idx)
      ) or any("विश्वास-प्रस्तुतिः" in part for part in out_parts)
      lbls, last_v, _ = classify_mixed_verse_commentary(
        paras,
        chapter_num,
        last_v_init=last_v,
        has_seen_mula_before=has_seen,
        is_file_top_gap=(idx == 0),
        chapter_header_re=chapter_header_re,
        colophon_re=colophon_re,
        commentary_colophon_re=commentary_colophon_re,
      )
      out_parts.extend(
        _format_gap_items(
          paras,
          lbls,
          chapter_num,
          verse_lookup,
          do_hyphene=do_hyphene,
          hyphenator_fn=hyphenator_fn,
          commentary_title=commentary_title,
        )
      )

    if extracted_vp is not None:
      vp_body = ensure_verse_line_breaks(extracted_vp)
      if do_hyphene and hyphenator_fn is not None and not regex.search(r"[\u0905-\u0963]-[\u0905-\u0963]", vp_body):
        vp_body = hyphenator_fn(vp_body)
      out_parts.append(f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp_body}\n</details>")

  assembled = "\n\n".join(x for x in out_parts if x.strip())

  vp_pos = assembled.find("<details open><summary>विश्वास-प्रस्तुतिः")
  if vp_pos == -1:
    vp_pos = assembled.find("<details><summary>विश्वास-प्रस्तुतिः")
  if vp_pos != -1:
    head_part = assembled[:vp_pos]
    tail_part = commentary_helper.reorder_cluster_details_before_anchor(
      assembled[vp_pos:],
      titles_before=titles_before_mula,
      anchor_title="मूलम्",
      wrapper_title=wrapper_title,
    )
    tail_part = commentary_helper.wrap_commentaries_in_details(
      tail_part,
      block_name=wrapper_title,
      exclude=(r"विश्वास-प्रस्तुति",),
      avatarika_block_name=None,
      skip_js_includes=True,
    )
    assembled = head_part + tail_part

  final_doc = prefix + assembled.strip() + "\n"
  return details_common.normalize_details_spacing(final_doc)
