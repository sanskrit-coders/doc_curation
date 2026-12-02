"""Merge Pālimāru Mahābhārata (``pAlimAru-saMskaraNam``) into Kumbhakonam
(``kumbhakoNam``) to form the Southern Recension tree ``dAxinAtya-pAThaH``.

Pipeline overview:
1. Build a per-parva ``M:N`` correspondence plan pairing PM chapters
   (``laxAlankAraH/``) with KM chapters (``sarva-prastutiH/``) via 6-gram
   connected components in reading order (honoring ``js_include`` subfiles in
   ``01_anukramaNikAparva`` and ``01_pauShyaparva`` and resolving parva/upaparva
   ``_index.md`` Tātparyanirṇaya attachments).
2. Clean PM artifacts: strip broken ``[^missing]`` refs and ``[^missing]: ...``
   stubs, skip non-Devanagari placeholders (``(??)``, Kannada notes), repair
   accidental inline running-header artifacts inside post-colophon
   Tātparyanirṇaya sections, and extract unwrapped Mādhva commentaries
   (unwrapped ``लक्षालङ्कारः`` paragraphs, Vādirāja's ``सनत्सुजातीय-वाक्यार्थः``,
   and Bhārataśrīnivāsācārya's व्याख्या).
3. Rename KM summaries (``मूलम्`` → ``मूलम् (कुम्भकोण-पाठः)``,
   ``मूलम् (समाप्तिः)`` → ``मूलम् (समाप्तिः) (कुम्भकोण-पाठः)``,
   ``विषयः`` → ``विषयः (कुम्भकोण-पाठः)``) while preserving KM's ``टीका``,
   ``टीका (समाप्तिः)``, ``मानसतरङ्गिणीकृत्*``, ``नमस्कारः``, ``भागसूचना``,
   ``विश्वास-प्रस्तुतिः``, and ``विश्वास-टिप्पनी``.
4. Align PM units onto KM clusters via ``sarva_merger.align_items_dp``, insert
   ``मूलम् (पालिमारु-पाठः)`` only on genuine pāṭha diffs (ignoring spaces,
   avagraha, punctuation, anusvāra, ``(सर्व)``, ``[^missing]``, and compatible
   speaker forms like ``वैशम्पायनः`` ≡ ``वैशम्पायन उवाच``), insert extra
   PM verses as ``विश्वास-प्रस्तुतिः - अधिकः पाठः (पालिमारु-पाठः)``, and wrap
   ``लक्षालङ्कारः``, ``श्रीमन्महाभारततात्पर्यनिर्णयः``, ``वादिराजः``, and
   ``भारत-श्रीनिवासाचार्यः`` inside ``<details><summary>माध्वम्</summary>``
   within ``सर्वाष् टीकाः``.
5. Move ``kumbhakoNam`` to ``dAxinAtya-pAThaH`` (``title = "+दाक्षिणात्य-पाठः"``),
   place PM's ``parichayaH.md``, ``footnotes.txt``, and ``tAtparyanirNaya.txt``
   under ``dAxinAtya-pAThaH/meta/``, and optionally delete
   ``pAlimAru-saMskaraNam/`` after balanced verification.
"""
from __future__ import annotations

import argparse
import dataclasses
import logging
import os
import re
import shutil
from collections import Counter, defaultdict
from collections.abc import Callable, Mapping
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Sequence, Tuple

from indic_transliteration import sanscript

from doc_curation.md.content_processor.commentary import sarva_merger
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.library import arrangement
from doc_curation_projects.puraaNa.mahaabhaarata import audichya_merger

logger = logging.getLogger(__name__)

DEFAULT_VYASA_ROOT = Path("/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH")
DEFAULT_KM_ROOT = DEFAULT_VYASA_ROOT / "kumbhakoNam"
DEFAULT_PM_ROOT = DEFAULT_VYASA_ROOT / "pAlimAru-saMskaraNam"
DEFAULT_DAXINATYA_ROOT = DEFAULT_VYASA_ROOT / "dAxinAtya-pAThaH"

VP_EXTRA_PM_TITLE = "विश्वास-प्रस्तुतिः - अधिकः पाठः (पालिमारु-पाठः)"
KM_MULA_TITLE = "मूलम् (कुम्भकोण-पाठः)"
KM_MULA_CLOSING_TITLE = "मूलम् (समाप्तिः) (कुम्भकोण-पाठः)"
KM_VISHAYA_TITLE = "विषयः (कुम्भकोण-पाठः)"
PM_MULA_TITLE = "मूलम् (पालिमारु-पाठः)"
PM_MULA_CLOSING_TITLE = "मूलम् (समाप्तिः) (पालिमारु-पाठः)"
PM_VISHAYA_TITLE = "विषयः (पालिमारु-पाठः)"

LAXALANKARA_TITLE = "लक्षालङ्कारः"
TATPARAYA_TITLE = "श्रीमन्महाभारततात्पर्यनिर्णयः"
VADIRAJ_SANAT_TITLE = "वादिराजः (सनत्सुजातीय-वाक्यार्थः)"
BHARATA_SHRI_TITLE = "भारत-श्रीनिवासाचार्यः"
MADHVA_SUBGROUP = "माध्वम्"

KM_RENAME_PAIRS: Dict[str, str] = {
  "मूलम्": KM_MULA_TITLE,
  "मूलम् (समाप्तिः)": KM_MULA_CLOSING_TITLE,
  "विषयः": KM_VISHAYA_TITLE,
}

MADHVA_TITLES = frozenset({
  LAXALANKARA_TITLE,
  TATPARAYA_TITLE,
  "महाभारततात्पर्यनिर्णयः",
  VADIRAJ_SANAT_TITLE,
  BHARATA_SHRI_TITLE,
})

_MISSING_FN_REF_RE = re.compile(r"\[\^missing\]")
_MISSING_FN_DEF_RE = re.compile(r"(?m)^[ \t]*\[\^missing\]:.*(?:\r?\n|$)")
_FN_DEF_LINE_RE = re.compile(r"(?m)^[ \t]*\[\^([^\]]+)\]:[ \t]*(.*?)[ \t]*$")
_EDITORIAL_NOTE_LINE_RE = re.compile(
  r"^[ \t]*(?:\(\s*!!\s*[^)\n]*(?:नोडबेकु|बिट्टु|इल्लि|याके)[^)\n]*\)|!{4,})[ \t]*$",
  re.M,
)
_TP_HDR_LINE_RE = re.compile(
  r"^[ \t]*(?:#+\s*)?(?:श्रीमन?्?\s*)?महाभारततात्पर्यनिर्णय[ःे](?=$|[\s\-–—:(\[,])(.*)$",
  re.M,
)
_INLINE_TP_RUNNING_HDR_RE = re.compile(r"[ \t]*महाभारततात्पर्यनिर्णयः[ \t]*")
_SARVA_TAG_RE = re.compile(r"\(\s*सर्व\s*\)")

_PM_COLOPHON_START_RE = re.compile(
  r"^\s*(?:[।॥]\s*)?(?:"
  r"इति\s+(?:श्री(?:मन?्|मद्)?\s*(?:महा|माहा)भारते|श्री(?:मद्)?भगवद्गीतासु|\S+पर्वणि)"
  r"|वैयासिक्या[ंम्]?(?:\s|$).*?(?:पर्वणि|[अऽ।]ध्यायः|भागः)"
  r"|समाप्त[ंः]?\S*(?:\s+\S+)?\s*(?:पर्व|अध्याय|॥|$)"
  r"|\S*(?:पर्वणि|संहितायां)(?:\s|$).*?(?:[अऽ।]ध्यायः|समाप्त|भागः)"
  r"|(?:\S+[अऽ।]ध्यायः\s*॥\s*[०-९0-9]+\s*॥)"
  r")"
)
_PM_COLOPHON_CONT_RE = re.compile(
  r"^\s*(?:वैयासिक्या[ंम्]?(?:\s|$)|स्रिकायां\s+संहितायां|.*?(?:नामाध्यायः|नाम\s+\S+ोऽध्यायः|[अऽ।]ध्यायः\s*॥|पर्वणि(?:\s|$).*?(?:[अऽ।]ध्यायः|समाप्त|भागः)|॥\s*श्री\S*र्पणमस्तु))"
)
_VADIRAJ_START_RE = re.compile(r"^\s*(?:श्रीवादिराज\S*वाक्यार्थः|!!(?![!]*$))")
_BHARATA_START_RE = re.compile(
  r"^\s*\(\s*(?:भारतश्रीनिवासाचार्याणां\s+व्याख्या|भा\.?\s*श्री\.?)\s*\)\s*(.*)$"
)
_LAX_UNWRAPPED_CUE_RE = re.compile(
  r"(?:^\([क-ह]\)\s*|^[क-ह]\)\s+|(?:इत्यत्र|इति\s+वचनात्|इत्यनेन|इति\s+भावः|इति\s+शेषः|इति\s+योजना|सत्पदेन)(?:\s|$|।|–|-))"
)
_VERSE_NUM_END_RE = re.compile(r"॥\s*([०-९0-9]+)\s*॥\s*$")
_JS_INCLUDE_URL_RE = re.compile(r'<div\s+class="js_include"[^>]*\burl="([^"/]+)/?"')

_SPEAKER_TAIL_RE = re.compile(
  r"(?:ruvAca|ovAca|[uU]vAca|Ucu[Hḥ]|Ucatu[Hḥ]|[y]?Ucu[Hḥ]|Aha|Ahatu[Hḥ]|Ahu[Hḥ]|abravIt|provAca)$"
)
_SIMPLE_PM_SPEAKER_RE = re.compile(
  r"^[\u0905-\u0939\u093e-\u094d\u0902\u0903\-]{2,28}$"
)
_PM_SPEAKER_SUFFIX_OK_RE = re.compile(r"(?:ः|न्|त्|यौ|औ|ई|आ|ओ|उ|ए)$")


@dataclasses.dataclass
class PmUnit:
  """One verse or prose unit parsed from a Pālimāru chapter."""

  idx: int
  speaker: str
  body: str
  verse_num: Optional[int] = None
  laxalankara: str = ""
  vadiraja: str = ""
  bharata_shri: str = ""

  @property
  def full_mula(self) -> str:
    if self.speaker and self.body:
      return f"{self.speaker}  \n{self.body}"
    return self.body or self.speaker


@dataclasses.dataclass
class PmChapter:
  """Parsed sections of a single Pālimāru Mahābhārata chapter."""

  vishaya: str
  units: List[PmUnit]
  colophon: str
  tatparyanirnaya: str
  intro_comms: Dict[str, str] = dataclasses.field(default_factory=dict)


@dataclasses.dataclass
class ChapterMergeGroup:
  """One connected alignment component linking PM chapters and KM files."""

  parva: str
  pm_paths: List[Path]
  km_paths: List[Path]
  standalone_dest_rel: str = ""
  standalone_title: str = ""
  match_score: float = 0.0


@dataclasses.dataclass
class IndexMergeTask:
  """Mapping from one PM ``_index.md`` with TN text to a target KM ``_index.md``."""

  pm_index_path: Path
  target_km_index_rel: str
  tatparya_body: str


def madhva_subgroup_classifier(title: str) -> Optional[str]:
  """Classify Mādhva sub-commentary blocks for ``सर्वाष् टीकाः`` sub-wrapping."""
  t = title.strip()
  if t in MADHVA_TITLES or any(
    t.startswith(p)
    for p in (
      LAXALANKARA_TITLE,
      TATPARAYA_TITLE,
      "महाभारततात्पर्यनिर्णयः",
      "वादिराजः",
      "भारत-श्रीनिवासाचार्यः",
    )
  ):
    return MADHVA_SUBGROUP
  return None


def _is_madhva_leading_title(title: str) -> bool:
  return title.strip().startswith("मूलम्")


def _clean_pm_text(text: str) -> str:
  """Strip ``[^missing]`` markers/defs and known PM editorial scribal notes."""
  out = _MISSING_FN_DEF_RE.sub("", text)
  out = _MISSING_FN_REF_RE.sub("", out)
  out = _EDITORIAL_NOTE_LINE_RE.sub("", out)
  return out


def _extract_fn_defs_and_clean(text: str) -> Tuple[str, Dict[str, str]]:
  """Extract non-missing ``[^id]: ...`` footnote defs and remove def lines from ``text``."""
  cleaned = _clean_pm_text(text)
  fn_defs: Dict[str, str] = {}

  def _collect(m: re.Match) -> str:
    fn_id = m.group(1).strip()
    fn_val = _clean_pm_text(m.group(2)).strip()
    if fn_id != "missing" and fn_val and "Footnote missing" not in fn_val:
      fn_defs[fn_id] = fn_val
    return ""

  stripped = _FN_DEF_LINE_RE.sub(_collect, cleaned)
  return stripped, fn_defs


def _inline_block_fns(text: str, fn_defs: Dict[str, str]) -> str:
  """Keep only footnote defs referenced in ``text`` inline inside that block."""
  if not fn_defs or "[^" not in text:
    return text.strip()
  used = {m.group(1): fn_defs[m.group(1)] for m in re.finditer(r"\[\^([^\]]+)\]", text) if m.group(1) in fn_defs}
  if not used:
    return text.strip()
  return sarva_merger.inline_footnotes_for_block(text.strip(), used)


def _norm_speaker_stem(speaker: str) -> str:
  """Normalize Devanagari speaker label (``वैशम्पायनः`` / ``वैशम्पायन उवाच``) to SLP1 root."""
  s = re.sub(r"[।॥\[\]\^\*०-९0-9\s\.\-]+", "", speaker or "")
  if not s:
    return ""
  slp = sanscript.transliterate(s, sanscript.DEVANAGARI, sanscript.SLP1)
  slp = _SPEAKER_TAIL_RE.sub("", slp)
  # Common sandhi repairs left when uvAca/UcuH fused with stem end:
  # e.g. sOtir(uvAca) -> sOti, um(ovAca) -> umA/uma, bfhadASvar(uvAca) -> bfhadASva
  if slp.endswith("r"):
    slp = slp[:-1]
  elif slp.endswith(("o", "O", "e")):
    slp = slp[:-1] + "a"
  elif slp.endswith(("y", "v")):
    slp = slp[:-1] + "i"
  # Strip nominative singular/plural visarga/ending after stem normalization
  slp = re.sub(r"(?:AH|aH|au|O|A|H)$", "", slp)
  slp = re.sub(r"[MNnYm]", "M", slp)
  # Canonicalize सूत vs सौति equivalence only when needed in compatibility helper
  return slp


def _speakers_compatible(pm_speaker: str, km_speaker: str) -> bool:
  """Return True when two speaker labels refer to the same speaker."""
  if not pm_speaker or not km_speaker:
    return True
  ps = _norm_speaker_stem(pm_speaker)
  ks = _norm_speaker_stem(km_speaker)
  if not ps or not ks:
    return True
  if ps == ks:
    return True
  if {ps, ks} <= {"sUt", "sUta", "sOti"}:
    return True
  if min(len(ps), len(ks)) >= 3 and (ps.startswith(ks) or ks.startswith(ps)):
    return True
  return False


def _extract_speaker_and_body(text: str, *, is_pm: bool = False) -> Tuple[str, str]:
  """Split leading speaker phrase (e.g. ``वैशम्पायनः`` or ``वैशम्पायन उवाच``) from verse body."""
  lines = [ln.strip() for ln in text.strip().splitlines() if ln.strip()]
  if not lines:
    return "", ""
  first = lines[0]
  # Check `X उवाच ...` pattern (even inline before danda) via audichya_merger's helper first
  spk, body = audichya_merger._strip_speaker_line("\n".join(lines))
  if spk:
    return spk, body
  # Check bare PM speaker line on line 0 (`वैशम्पायनः`, `श्रीभगवान्`, etc.)
  if len(lines) > 1 and _is_pm_speaker_line(first):
    return first, "\n".join(lines[1:])
  return "", "\n".join(lines)


def _is_pm_speaker_line(line: str) -> bool:
  """Return True if a standalone line in PM looks like a speaker heading (e.g. ``वैशम्पायनः``)."""
  s = line.strip()
  if not s or "।" in s or "॥" in s or "‘" in s or "’" in s:
    return False
  words = s.split()
  if len(words) > 2 or len(s) > 28:
    return False
  compact = "".join(words)
  if not _SIMPLE_PM_SPEAKER_RE.match(compact):
    return False
  return bool(_PM_SPEAKER_SUFFIX_OK_RE.search(compact))


def _norm_for_pm_km_compare(text: str) -> str:
  """Normalize Devanagari text for PM-vs-KM comparison ignoring spaces, avagraha, punct, and ``(सर्व)``."""
  t = _SARVA_TAG_RE.sub("", text or "")
  t = _clean_pm_text(t)
  return audichya_merger._norm_for_patha_diff(t)


def is_same_mula_pm_km(km_mula: str, pm_units: Sequence[PmUnit]) -> bool:
  """Return True if KM ``मूलम्`` and merged PM unit(s) differ only by trivial formatting/speaker style."""
  pm_concat = "\n".join(u.full_mula for u in pm_units if u.full_mula.strip())
  if not pm_concat.strip():
    return True
  km_spk, km_body = _extract_speaker_and_body(km_mula, is_pm=False)
  # Combine PM speakers/bodies across merged units:
  pm_bodies = [u.body for u in pm_units if u.body.strip()]
  pm_body_joined = "\n".join(pm_bodies)
  if _norm_for_pm_km_compare(km_body) != _norm_for_pm_km_compare(pm_body_joined):
    return False
  # Verse body matches! Check if both have conflicting explicit opening speakers.
  first_pm_spk = next((u.speaker for u in pm_units if u.speaker), "")
  return _speakers_compatible(first_pm_spk, km_spk)


def extract_tatparyanirnaya_from_markdown(raw_markdown: str) -> Tuple[str, str]:
  """Split ``raw_markdown`` into ``(pre_tatparya, cleaned_tatparya_body)``."""
  _, body = sarva_merger.strip_frontmatter(raw_markdown)
  cleaned, fn_defs = _extract_fn_defs_and_clean(body)
  # Search for _TP_HDR_LINE_RE only outside <details> blocks
  pieces = details_common.split_details_and_gaps(cleaned, skip_js_includes=True)
  pre_parts: List[str] = []
  tp_parts: List[str] = []
  found_tp = False
  for blk, seg in pieces:
    if found_tp:
      tp_parts.append(blk.raw if blk is not None else seg)
      continue
    if blk is not None:
      pre_parts.append(blk.raw)
      continue
    m = _TP_HDR_LINE_RE.search(seg)
    if not m:
      pre_parts.append(seg)
      continue
    found_tp = True
    pre_parts.append(seg[: m.start()])
    hdr_full = m.group(0).strip()
    hdr_suffix = m.group(1).strip()
    # Keep citation metadata such as `(अ.१९/श्लो.१८-३१)` or `२२ अध्याये`
    if hdr_full.startswith("महाभारततात्पर्यनिर्णये"):
      cite_line = hdr_full.replace("महाभारततात्पर्यनिर्णये", "", 1).strip()
      if cite_line:
        tp_parts.append(f"({cite_line})\n")
    elif hdr_suffix:
      tp_parts.append(hdr_suffix.lstrip("-–—: ").strip() + "\n")
    tp_parts.append(seg[m.end() :])

  tp_raw = "".join(tp_parts).strip()
  if tp_raw:
    # Remove accidental running-header string `महाभारततात्पर्यनिर्णयः` pasted mid-line inside verses (e.g. 01/056.md)
    tp_raw = _INLINE_TP_RUNNING_HDR_RE.sub(" ", tp_raw)
    tp_raw = re.sub(r"[ \t]{2,}", " ", tp_raw)
    tp_raw = "\n".join(ln.rstrip() + "  " if ln.strip() else "" for ln in tp_raw.splitlines()).strip()
    tp_raw = _inline_block_fns(tp_raw, fn_defs)
  return "".join(pre_parts), tp_raw


def _attach_laxalankara(units: List[PmUnit], lax_body: str, intro_comms: Dict[str, str]) -> None:
  """Attach a ``लक्षालङ्कारः`` commentary string to the most recent ``PmUnit``."""
  text = lax_body.strip()
  if not text:
    return
  if not units:
    prev = intro_comms.get(LAXALANKARA_TITLE, "")
    intro_comms[LAXALANKARA_TITLE] = f"{prev}\n\n{text}".strip() if prev else text
    return
  target = units[-1]
  if target.laxalankara:
    target.laxalankara = f"{target.laxalankara}\n\n{text}"
  else:
    target.laxalankara = text


def _append_unit_comm(unit: PmUnit, mode: str, text: str) -> None:
  t = text.strip()
  if not t:
    return
  if mode == "laxalankara":
    unit.laxalankara = f"{unit.laxalankara}\n\n{t}".strip() if unit.laxalankara else t
  elif mode == "vadiraja":
    unit.vadiraja = f"{unit.vadiraja}\n\n{t}".strip() if unit.vadiraja else t
  elif mode == "bharata_shri":
    unit.bharata_shri = f"{unit.bharata_shri}\n\n{t}".strip() if unit.bharata_shri else t


def _looks_like_verse_start_after_lax(s: str, quote_depth: int) -> bool:
  """Heuristic to end an unwrapped ``लक्षालङ्कारः`` continuation and start next PM verse."""
  if quote_depth > 0 or not s:
    return False
  if _LAX_UNWRAPPED_CUE_RE.search(s) or s.startswith(("‘", "!!", "(")):
    return False
  if _is_pm_speaker_line(s):
    return True
  # Short metrical half-verse ending in `।` or complete verse ending `॥N॥`, without mid-line `।`
  if _VERSE_NUM_END_RE.search(s):
    return True
  if s.endswith("।") and s.count("।") == 1 and len(s) <= 85 and "’" not in s:
    return True
  if len(s) <= 65 and "।" not in s and "॥" not in s and "’" not in s and "इति " not in s:
    return True
  return False


def _strip_comm_prefix(line: str, mode: str) -> str:
  if mode == "vadiraja":
    if line.strip().startswith("!!"):
      return line.strip()[2:].strip()
    return line.strip()
  if mode == "bharata_shri":
    m = _BHARATA_START_RE.match(line.strip())
    return m.group(1).strip() if m else line.strip()
  return line.strip()


def _pop_trailing_verse_from_comm_buf(comm_buf: List[str], end_line: str) -> Tuple[List[str], List[str]]:
  """Pop 1 (half-śloka ending in ``।``) or 3 (4-pāda meter) preceding verse lines off ``comm_buf``."""
  verse_lines = [end_line]
  popped = 0
  while comm_buf and popped < 3:
    cand = comm_buf[-1].strip()
    if not cand:
      break
    if (
      cand.startswith(("!!", "(भा.", "(भारत", "‘", "ॐ", "श्रीवादिराज"))
      or "’" in cand
      or len(cand) > 75
      or "॥" in cand
      or _LAX_UNWRAPPED_CUE_RE.search(cand)
      or cand.endswith(("इति ।", "भावः ।", "शेषः ।", "अर्थः ।", "योजना ।", "॥"))
    ):
      break
    if cand.count("।") > 1 or ("।" in cand and not cand.endswith("।")):
      break
    if popped == 0:
      verse_lines.insert(0, comm_buf.pop())
      popped += 1
      # If previous line ends in single `।`, this is a standard 2-line verse — do not pop earlier prose!
      if cand.endswith("।"):
        break
    elif popped == 1:
      # Previous popped line had no danda (3rd pāda); 2nd pāda typically ends in `।`
      verse_lines.insert(0, comm_buf.pop())
      popped += 1
    else:
      # 1st pāda should not end with sentence-ending `।`
      if cand.endswith("।"):
        break
      verse_lines.insert(0, comm_buf.pop())
      popped += 1
  return comm_buf, verse_lines


def parse_pm_chapter(raw_markdown: str) -> PmChapter:
  """Parse a Pālimāru chapter Markdown file into structured ``PmChapter`` units."""
  _, raw_body = sarva_merger.strip_frontmatter(raw_markdown)
  cleaned_all, fn_defs = _extract_fn_defs_and_clean(raw_body)
  pre_tp, tp_body = extract_tatparyanirnaya_from_markdown(raw_markdown)

  pieces = details_common.split_details_and_gaps(pre_tp, skip_js_includes=True)
  vishaya = ""
  units: List[PmUnit] = []
  colophon_lines: List[str] = []
  intro_comms: Dict[str, str] = {}

  for blk, seg in pieces:
    if blk is not None:
      title = blk.title.strip()
      body_clean = _inline_block_fns(_clean_pm_text(blk.body_raw).strip(), fn_defs)
      if title == "विषयः":
        if body_clean and re.search(r"[\u0905-\u0939]", body_clean):
          vishaya = body_clean
      elif title == LAXALANKARA_TITLE:
        _attach_laxalankara(units, body_clean, intro_comms)
      continue

    # Parse bare gap lines in exact reading order
    pending_speaker = ""
    pending_verse_lines: List[str] = []
    comm_mode: Optional[str] = None
    comm_buf: List[str] = []
    quote_depth = 0
    in_vadiraja_mangala = False
    in_colophon = False

    def _flush_verse() -> None:
      nonlocal pending_speaker, pending_verse_lines
      body_txt = "\n".join(ln.rstrip() for ln in pending_verse_lines).strip()
      if body_txt and re.search(r"[\u0905-\u0939]", body_txt):
        m_num = _VERSE_NUM_END_RE.search(body_txt)
        v_num = sarva_merger.dev_int(m_num.group(1)) if m_num else None
        body_final = _inline_block_fns(body_txt, fn_defs)
        units.append(
          PmUnit(
            idx=len(units),
            speaker=pending_speaker,
            body=body_final,
            verse_num=v_num,
          )
        )
      pending_speaker = ""
      pending_verse_lines = []

    def _flush_comm() -> None:
      nonlocal comm_mode, comm_buf, quote_depth, in_vadiraja_mangala
      if not comm_mode:
        comm_buf = []
        quote_depth = 0
        in_vadiraja_mangala = False
        return
      txt = "\n".join(comm_buf).strip()
      if txt:
        txt = _inline_block_fns(txt, fn_defs)
        if units:
          _append_unit_comm(units[-1], comm_mode, txt)
        else:
          target_key = {
            "laxalankara": LAXALANKARA_TITLE,
            "vadiraja": VADIRAJ_SANAT_TITLE,
            "bharata_shri": BHARATA_SHRI_TITLE,
          }[comm_mode]
          prev = intro_comms.get(target_key, "")
          intro_comms[target_key] = f"{prev}\n\n{txt}".strip() if prev else txt
      comm_mode = None
      comm_buf = []
      quote_depth = 0
      in_vadiraja_mangala = False

    for raw_ln in seg.splitlines():
      s = raw_ln.strip()
      if not s:
        if pending_verse_lines and not comm_mode and not in_colophon:
          # Preserve blank separation only if verse already ended in danda/num or prose gadyam
          if _VERSE_NUM_END_RE.search(pending_verse_lines[-1]) or "॥" in pending_verse_lines[-1]:
            _flush_verse()
        continue

      # 1. Colophon detection (multi-line safe)
      if _PM_COLOPHON_START_RE.match(s) or (in_colophon and _PM_COLOPHON_CONT_RE.match(s)):
        _flush_verse()
        _flush_comm()
        colophon_lines.append(s)
        in_colophon = not ("॥" in s and s.endswith("॥"))
        continue
      in_colophon = False

      # 2. Explicit Sanatsujātīya commentary starts (`श्रीवादिराज...`, `!! ...`, `(भा.श्री)...`)
      if _VADIRAJ_START_RE.match(s):
        _flush_verse()
        _flush_comm()
        comm_mode = "vadiraja"
        in_vadiraja_mangala = s.startswith("श्रीवादिराज")
        cleaned_ln = _strip_comm_prefix(s, "vadiraja")
        if cleaned_ln:
          comm_buf.append(cleaned_ln)
        quote_depth = cleaned_ln.count("‘") - cleaned_ln.count("’")
        continue

      if _BHARATA_START_RE.match(s):
        _flush_verse()
        _flush_comm()
        comm_mode = "bharata_shri"
        in_vadiraja_mangala = False
        cleaned_ln = _strip_comm_prefix(s, "bharata_shri")
        if cleaned_ln:
          comm_buf.append(cleaned_ln)
        quote_depth = cleaned_ln.count("‘") - cleaned_ln.count("’")
        continue

      # 3. Currently inside unwrapped commentary (`laxalankara`, `vadiraja`, `bharata_shri`)
      if comm_mode is not None:
        if comm_mode == "vadiraja" and in_vadiraja_mangala and s.startswith("ॐ"):
          in_vadiraja_mangala = False
        if _is_pm_speaker_line(s) and quote_depth <= 0 and not in_vadiraja_mangala:
          _flush_comm()
          pending_speaker = s
          continue
        if comm_mode == "laxalankara" and _looks_like_verse_start_after_lax(s, quote_depth):
          _flush_comm()
          if _is_pm_speaker_line(s):
            pending_speaker = s
          else:
            pending_verse_lines.append(s)
            if _VERSE_NUM_END_RE.search(s):
              _flush_verse()
          continue
        if (
          comm_mode in ("vadiraja", "bharata_shri")
          and not in_vadiraja_mangala
          and quote_depth <= 0
          and _VERSE_NUM_END_RE.search(s)
          and "’" not in s
          and "इति" not in s
        ):
          comm_buf, verse_lines = _pop_trailing_verse_from_comm_buf(comm_buf, s)
          _flush_comm()
          pending_verse_lines.extend(verse_lines)
          _flush_verse()
          continue
        comm_buf.append(s)
        quote_depth = max(0, quote_depth + s.count("‘") - s.count("’"))
        continue

      # 4. At start of a unit (`not pending_verse_lines`): check unwrapped `लक्षालङ्कारः`
      if not pending_verse_lines and not pending_speaker:
        if _LAX_UNWRAPPED_CUE_RE.search(s) or s.startswith("‘"):
          if not _VERSE_NUM_END_RE.search(s):
            comm_mode = "laxalankara"
            comm_buf = [s]
            quote_depth = max(0, s.count("‘") - s.count("’"))
            continue

      # 5. Standalone speaker line
      if not pending_verse_lines and _is_pm_speaker_line(s):
        if pending_speaker:
          # Unexpected consecutive speaker -> treat previous as short line or override
          pending_verse_lines.append(pending_speaker)
          _flush_verse()
        pending_speaker = s
        continue

      # 6. Normal verse/prose line
      pending_verse_lines.append(s)
      if _VERSE_NUM_END_RE.search(s):
        _flush_verse()

    _flush_verse()
    _flush_comm()

  colophon_text = "\n".join(ln.rstrip() + "  " for ln in colophon_lines[:-1]) + (
    "\n" + colophon_lines[-1].rstrip() if colophon_lines else ""
  )
  colophon_text = colophon_text.strip()
  colophon_text = _inline_block_fns(colophon_text, fn_defs) if colophon_text else ""

  return PmChapter(
    vishaya=vishaya,
    units=units,
    colophon=colophon_text,
    tatparyanirnaya=tp_body,
    intro_comms=intro_comms,
  )


# ---------------------------------------------------------------------------
# Stage 2: Per-Parva Chapter Correspondence (6-gram Connected Components)
# ---------------------------------------------------------------------------


def _chapter_6grams(text: str) -> frozenset[str]:
  clean = re.sub(r"[^\u0905-\u0939\u093e-\u094d]", "", text or "")
  if len(clean) < 6:
    return frozenset()
  return frozenset(clean[i : i + 6] for i in range(len(clean) - 5))


_QUICK_KM_MULA_RE = re.compile(r"<summary>(?:मूलम्|मूलम् \(कुम्भकोण-पाठः\))</summary>(.*?)</details>", re.S)
_QUICK_DETAILS_RE = re.compile(r"<details\b.*?</details>", re.S)


def _km_file_mula_text(km_path: Path) -> str:
  raw = km_path.read_text(encoding="utf-8")
  return "\n".join(
    _extract_speaker_and_body(m, is_pm=False)[1] for m in _QUICK_KM_MULA_RE.findall(raw)
  )


def _pm_file_mula_text(pm_path: Path) -> str:
  raw = pm_path.read_text(encoding="utf-8")
  _, body = sarva_merger.strip_frontmatter(raw)
  m_tp = _TP_HDR_LINE_RE.search(body)
  if m_tp:
    body = body[: m_tp.start()]
  bare = _QUICK_DETAILS_RE.sub("", body)
  kept: List[str] = []
  in_unw = False
  for ln in bare.splitlines():
    s = ln.strip()
    if not s:
      continue
    if _VADIRAJ_START_RE.match(s) or _BHARATA_START_RE.match(s):
      in_unw = True
      continue
    if _VERSE_NUM_END_RE.search(s) and "’" not in s:
      in_unw = False
      kept.append(s)
    elif not in_unw and not _LAX_UNWRAPPED_CUE_RE.search(s) and not s.startswith("‘"):
      kept.append(s)
  return "\n".join(kept)


def _order_km_files_for_parva(parva_dir: Path) -> List[Path]:
  """Collect KM files inside ``parva_dir`` preserving ``js_include`` reading order."""
  all_mds = sorted(parva_dir.rglob("*.md"))
  by_dir: Dict[Path, List[Path]] = defaultdict(list)
  for p in all_mds:
    by_dir[p.parent].append(p)

  ordered: List[Path] = []
  visited: set[Path] = set()
  for folder in sorted(by_dir):
    files = by_dir[folder]
    idx_file = folder / "_index.md"
    non_idx = [f for f in files if f.name != "_index.md"]
    if idx_file.exists():
      idx_txt = idx_file.read_text(encoding="utf-8")
      has_mula = "<summary>मूलम्" in idx_txt
      inc_slugs = _JS_INCLUDE_URL_RE.findall(idx_txt)
      if has_mula:
        ordered.append(idx_file)
        visited.add(idx_file)
      if inc_slugs:
        slug_map = {f.stem: f for f in non_idx}
        for slug in inc_slugs:
          sub = slug_map.get(slug)
          if sub and sub not in visited:
            ordered.append(sub)
            visited.add(sub)
    for f in non_idx:
      if f not in visited:
        ordered.append(f)
        visited.add(f)
  return ordered


def _collect_pm_files_for_parva(parva_dir: Path) -> List[Path]:
  return sorted(p for p in parva_dir.rglob("*.md") if p.name != "_index.md")


def _extract_leading_num(name: str) -> Optional[int]:
  m = re.match(r"^(\d+)", name)
  return int(m.group(1)) if m else None


def _suggest_standalone_pm_dest(
  pm_path: Path,
  pv: str,
  km_parva_dir: Path,
  anchor_km: Optional[Path],
  next_km: Optional[Path],
  used_rels: set[str],
  km_sarva_dir: Path,
) -> Tuple[str, str]:
  """Choose a deterministic non-colliding dest path & title for a PM-only chapter."""
  ch = parse_pm_chapter(pm_path.read_text(encoding="utf-8"))
  num = _extract_leading_num(pm_path.stem)
  dev_num = audichya_merger.to_dev_digits(num, width=3) if num is not None else pm_path.stem

  # Special clean slot: Vanaparva post-270 SARIT lacuna (`258..303`)
  if pv == "03" and num is not None and 258 <= num <= 303:
    rel = f"{km_parva_dir.name}/18_vanaparva-sheShaH/{num:03d}.md"
    return rel, dev_num

  # Special clean slot: Shalyaparva Gadāparva closing (`034..035`) after KM `064`
  if pv == "09" and anchor_km is not None and "56_gadAparva" in anchor_km.parts:
    base_n = 65 if num == 34 else 66
    cand_rel = f"{km_parva_dir.name}/56_gadAparva/{base_n:03d}.md"
    while cand_rel in used_rels:
      base_n += 1
      cand_rel = f"{km_parva_dir.name}/56_gadAparva/{base_n:03d}.md"
    return cand_rel, audichya_merger.to_dev_digits(base_n, width=3)

  # General slot relative to neighboring KM anchor
  if anchor_km is not None:
    parent_rel = str(anchor_km.parent.relative_to(km_sarva_dir))
    base_stem = anchor_km.stem.split("_")[0]
    for letter in "bcdefghijklmnopqrstuvwxyz":
      cand = f"{parent_rel}/{base_stem}{letter}_{pm_path.stem}.md"
      if cand not in used_rels:
        return cand, dev_num
  if next_km is not None:
    parent_rel = str(next_km.parent.relative_to(km_sarva_dir))
    next_num = _extract_leading_num(next_km.stem)
    pref = f"{max(0, next_num - 1):03d}" if next_num is not None else "000"
    for letter in "abcdefghijklmnopqrstuvwxyz":
      cand = f"{parent_rel}/{pref}{letter}_{pm_path.stem}.md"
      if cand not in used_rels:
        return cand, dev_num

  return f"{km_parva_dir.name}/{pm_path.stem}_pm.md", dev_num


def _resolve_index_target(
  pm_idx: Path,
  km_parva_dir: Path,
  km_sarva_dir: Path,
  pm_to_km_map: Dict[Path, List[Path]],
) -> str:
  """Resolve a PM parva/upaparva ``_index.md`` with Tātparyanirṇaya to a KM ``_index.md`` path."""
  p_cur = pm_idx.parent
  parva_node = None
  while p_cur != p_cur.parent:
    if re.match(r"^\d\d_", p_cur.name) and "parva" in p_cur.name.lower():
      parva_node = p_cur
    p_cur = p_cur.parent
  if parva_node is None:
    parva_node = pm_idx.parent
  sub_rel = pm_idx.relative_to(parva_node)
  exact_km = km_parva_dir / sub_rel
  if exact_km.exists():
    return str(exact_km.relative_to(km_sarva_dir))

  # Otherwise find matched KM chapters belonging to PM files inside `pm_idx.parent`
  sib_kms: List[Path] = []
  for sib in sorted(pm_idx.parent.rglob("*.md")):
    if sib.name == "_index.md":
      continue
    sib_kms.extend(pm_to_km_map.get(sib, ()))
  if sib_kms:
    # Prefer deepest common subdir under parva if all matched siblings live in it,
    # otherwise pick the upaparva subdir containing the most matched siblings (ties broken earliest).
    common = Path(os.path.commonpath([str(k.parent) for k in sib_kms]))
    try:
      rel_common = common.relative_to(km_parva_dir)
    except ValueError:
      rel_common = Path(".")
    if str(rel_common) != "." and (common / "_index.md").exists():
      return str((common / "_index.md").relative_to(km_sarva_dir))
    dir_counts = Counter(k.parent for k in sib_kms if (k.parent / "_index.md").exists())
    if dir_counts:
      # Walk up one level if majority directory is a sub-upakhyana (depth > 2 from parva) and PM is upaparva
      best_dir = dir_counts.most_common(1)[0][0]
      if len(best_dir.relative_to(km_parva_dir).parts) >= 2 and (best_dir.parent / "_index.md").exists():
        # Check if parent upaparva dir matches majority of siblings better
        parent_counts = Counter(k.parent.parent for k in sib_kms if len(k.parent.relative_to(km_parva_dir).parts) >= 2)
        if parent_counts and parent_counts.most_common(1)[0][1] >= dir_counts.most_common(1)[0][1]:
          up_cand = parent_counts.most_common(1)[0][0] / "_index.md"
          if up_cand.exists():
            return str(up_cand.relative_to(km_sarva_dir))
      return str((best_dir / "_index.md").relative_to(km_sarva_dir))
  return str((km_parva_dir / "_index.md").relative_to(km_sarva_dir))


def build_merge_plan(
  km_sarva_dir: Path = DEFAULT_KM_ROOT / "sarva-prastutiH",
  pm_lax_dir: Path = DEFAULT_PM_ROOT / "laxAlankAraH",
) -> Tuple[List[ChapterMergeGroup], List[IndexMergeTask]]:
  """Build the 18-parva ``M:N`` chapter alignment plan and ``_index.md`` TN mapping."""
  km_parvas: Dict[str, Path] = {
    d.name[:2]: d
    for d in sorted(km_sarva_dir.iterdir())
    if d.is_dir() and re.match(r"^\d\d_", d.name)
  }
  pm_parvas: Dict[str, Path] = {
    d.name[:2]: d
    for d in sorted(pm_lax_dir.iterdir())
    if d.is_dir() and re.match(r"^\d\d_", d.name)
  }

  groups: List[ChapterMergeGroup] = []
  index_tasks: List[IndexMergeTask] = []
  used_km_rels = {str(p.relative_to(km_sarva_dir)) for p in km_sarva_dir.rglob("*.md")}

  for pv in sorted(km_parvas.keys() | pm_parvas.keys()):
    km_pdir = km_parvas.get(pv)
    pm_pdir = pm_parvas.get(pv)
    km_files = _order_km_files_for_parva(km_pdir) if km_pdir else []
    pm_files = _collect_pm_files_for_parva(pm_pdir) if pm_pdir else []

    km_grams = [_chapter_6grams(_km_file_mula_text(p)) for p in km_files]
    pm_grams = [_chapter_6grams(_pm_file_mula_text(p)) for p in pm_files]

    km_inv: Dict[str, List[int]] = defaultdict(list)
    for ki, gs in enumerate(km_grams):
      for g in gs:
        km_inv[g].append(ki)

    # Build bipartite similarity edges between PM[pi] and KM[ki]
    adj_pm: Dict[int, List[int]] = defaultdict(list)
    adj_km: Dict[int, List[int]] = defaultdict(list)
    edge_scores: Dict[Tuple[int, int], float] = {}

    for pi, pgs in enumerate(pm_grams):
      if not pgs:
        continue
      overlaps: Counter[int] = Counter()
      for g in pgs:
        for ki in km_inv.get(g, ()):
          overlaps[ki] += 1
      for ki, shared in overlaps.items():
        kgs = km_grams[ki]
        if not kgs:
          continue
        c_pm = shared / len(pgs)
        c_km = shared / len(kgs)
        max_c = max(c_pm, c_km)
        min_len = min(len(pgs), len(kgs))
        # High precision 6-gram match threshold (prevents unrelated chapters merging transitively)
        if (max_c >= 0.30 and (shared >= 18 or c_pm >= 0.45 or c_km >= 0.45)) or (
          min_len < 60 and max_c >= 0.45 and shared >= 10
        ):
          adj_pm[pi].append(ki)
          adj_km[ki].append(pi)
          edge_scores[(pi, ki)] = max_c

    # Secondary single-edge rescue for heavy-variant PM chapters (e.g., 04/017, 05/042, 05/161)
    for pi, pgs in enumerate(pm_grams):
      if adj_pm[pi] or not pgs:
        continue
      overlaps: Counter[int] = Counter()
      for g in pgs:
        for ki in km_inv.get(g, ()):
          overlaps[ki] += 1
      best_cand: Optional[Tuple[int, float, int]] = None  # (prefer_orphan_km, max_c, ki)
      for ki, shared in overlaps.items():
        kgs = km_grams[ki]
        if not kgs or shared < 200:
          continue
        max_c = max(shared / len(pgs), shared / len(kgs))
        if max_c >= 0.16:
          cand = (1 if not adj_km[ki] else 0, max_c, ki)
          if best_cand is None or cand > best_cand:
            best_cand = cand
      if best_cand is not None:
        _, best_mc, best_ki = best_cand
        adj_pm[pi].append(best_ki)
        adj_km[best_ki].append(pi)
        edge_scores[(pi, best_ki)] = best_mc

    # Extract connected components
    seen_pm: set[int] = set()
    seen_km: set[int] = set()
    pm_to_km_map: Dict[Path, List[Path]] = {}
    parva_groups: List[ChapterMergeGroup] = []

    for ki_start in range(len(km_files)):
      if ki_start in seen_km:
        continue
      if not adj_km[ki_start]:
        seen_km.add(ki_start)
        parva_groups.append(
          ChapterMergeGroup(parva=pv, pm_paths=[], km_paths=[km_files[ki_start]], match_score=0.0)
        )
        continue
      comp_pm: set[int] = set()
      comp_km: set[int] = set()
      stack: List[Tuple[str, int]] = [("km", ki_start)]
      while stack:
        kind, idx = stack.pop()
        if kind == "km":
          if idx in comp_km:
            continue
          comp_km.add(idx)
          seen_km.add(idx)
          for pi in adj_km[idx]:
            if pi not in comp_pm:
              stack.append(("pm", pi))
        else:
          if idx in comp_pm:
            continue
          comp_pm.add(idx)
          seen_pm.add(idx)
          for ki in adj_pm[idx]:
            if ki not in comp_km:
              stack.append(("km", ki))

      sorted_km_idx = sorted(comp_km)
      # Order PM indices within component chronologically (respecting KM order if M PM map to different KMs)
      def _pm_order_key(pi_val: int) -> Tuple[float, int]:
        linked_k = sorted(adj_pm[pi_val])
        avg_k = sum(linked_k) / len(linked_k) if linked_k else float(pi_val)
        return (avg_k, pi_val)

      sorted_pm_idx = sorted(comp_pm, key=_pm_order_key)
      best_edge = max(
        (edge_scores.get((pi, ki), 0.0) for pi in sorted_pm_idx for ki in sorted_km_idx),
        default=0.0,
      )
      p_paths = [pm_files[pi] for pi in sorted_pm_idx]
      k_paths = [km_files[ki] for ki in sorted_km_idx]
      for pp in p_paths:
        pm_to_km_map[pp] = k_paths
      parva_groups.append(
        ChapterMergeGroup(parva=pv, pm_paths=p_paths, km_paths=k_paths, match_score=best_edge)
      )

    # Unmatched PM-only chapters
    for pi in range(len(pm_files)):
      if pi in seen_pm:
        continue
      anchor_km: Optional[Path] = None
      for prev_pi in range(pi - 1, -1, -1):
        if pm_files[prev_pi] in pm_to_km_map:
          anchor_km = pm_to_km_map[pm_files[prev_pi]][-1]
          break
      next_km: Optional[Path] = None
      for next_pi in range(pi + 1, len(pm_files)):
        if pm_files[next_pi] in pm_to_km_map:
          next_km = pm_to_km_map[pm_files[next_pi]][0]
          break
      assert km_pdir is not None
      dest_rel, st_title = _suggest_standalone_pm_dest(
        pm_files[pi], pv, km_pdir, anchor_km, next_km, used_km_rels, km_sarva_dir
      )
      used_km_rels.add(dest_rel)
      parva_groups.append(
        ChapterMergeGroup(
          parva=pv,
          pm_paths=[pm_files[pi]],
          km_paths=[],
          standalone_dest_rel=dest_rel,
          standalone_title=st_title,
          match_score=0.0,
        )
      )

    groups.extend(parva_groups)

    # Index _index.md Tātparyanirṇaya mapping for this parva
    if pm_pdir and km_pdir:
      for pm_idx in sorted(pm_pdir.rglob("_index.md")):
        raw_idx = pm_idx.read_text(encoding="utf-8")
        _, tp_body = extract_tatparyanirnaya_from_markdown(raw_idx)
        if not tp_body:
          continue
        target_rel = _resolve_index_target(pm_idx, km_pdir, km_sarva_dir, pm_to_km_map)
        index_tasks.append(
          IndexMergeTask(pm_index_path=pm_idx, target_km_index_rel=target_rel, tatparya_body=tp_body)
        )

  return groups, index_tasks


# ---------------------------------------------------------------------------
# Stage 3: Merging PM Units into KM Clusters & Formatting Standalone Chapters
# ---------------------------------------------------------------------------


def _hyphenate_pm_text(text: str) -> str:
  """Hyphenate Sanskrit text for extra/standalone ``विश्वास-प्रस्तुतिः`` using local ``hyphene``.

  Separates fused danda/verse-number punctuation first so ``hyphene`` sees clean
  final syllables, then applies ``guards.rejoin_merger_violations`` to prevent
  erroneous inline dīrgha/guṇa/vṛddhi splits while normalizing ``॥ N ॥`` spacing.
  """
  if not text.strip():
    return ""
  from doc_curation.llm.proofreader import guards
  from doc_curation.sanskrit.hyphenator import hyphene

  clean = _SARVA_TAG_RE.sub("", _clean_pm_text(text))
  clean = re.sub(r"([^\s।॥])([।॥])", r"\1 \2", clean)
  clean = re.sub(r"([।॥])(?=[०-९0-9\u0900-\u097f])", r"\1 ", clean)
  clean = re.sub(r"॥\s*([०-९0-9]+)\s*॥", r"॥ \1 ॥", clean)
  clean = re.sub(r"[ \t]{2,}", " ", clean)
  out_lines: List[str] = []
  for ln in clean.splitlines():
    s = ln.strip()
    if not s:
      continue
    h = hyphene(s, clause_newlines=False).strip()
    h = guards.rejoin_merger_violations(s, h)
    h = sarva_merger._collapse_devanagari_word_per_line_runs(h)
    h = re.sub(r"\s+([।॥])", r" \1", h)
    h = re.sub(r"॥\s*([०-९0-9]+)\s*॥", r"॥ \1 ॥", h)
    out_lines.append(h)
  return "  \n".join(out_lines)


def _format_mula_lines_md(text: str) -> str:
  """Format Devanagari verse lines with Markdown two-space line breaks (matching KM style)."""
  lines = [ln.rstrip() for ln in _clean_pm_text(text).splitlines() if ln.strip()]
  if not lines:
    return ""
  return "  \n".join(lines)


def _format_extra_pm_cluster(unit: PmUnit) -> str:
  """Render an unmatched PM verse unit into a standalone/extra ``विश्वास-प्रस्तुतिः`` cluster."""
  mula_lines = _format_mula_lines_md(unit.full_mula)
  vp_body = _hyphenate_pm_text(unit.full_mula) or mula_lines
  vp_block = sarva_merger.format_detail(VP_EXTRA_PM_TITLE, vp_body, open_attr=True)

  madhva_parts: List[str] = []
  if unit.laxalankara:
    madhva_parts.append(sarva_merger.format_detail(LAXALANKARA_TITLE, unit.laxalankara))
  if unit.vadiraja:
    madhva_parts.append(sarva_merger.format_detail(VADIRAJ_SANAT_TITLE, unit.vadiraja))
  if unit.bharata_shri:
    madhva_parts.append(sarva_merger.format_detail(BHARATA_SHRI_TITLE, unit.bharata_shri))

  inner_blocks = [sarva_merger.format_detail(PM_MULA_TITLE, mula_lines)]
  if madhva_parts:
    inner_blocks.append(sarva_merger.format_detail(MADHVA_SUBGROUP, "\n\n".join(madhva_parts)))
  wrapper = sarva_merger.format_detail("सर्वाष् टीकाः", "\n\n".join(inner_blocks))
  return f"{vp_block}\n\n{wrapper}"


def _pm_unit_to_commentary_item(unit: PmUnit) -> sarva_merger.CommentaryItem:
  mula_no_tag = _SARVA_TAG_RE.sub("", unit.body)
  slp = sarva_merger.norm_dev_to_slp1(mula_no_tag)
  loose = sarva_merger.norm_dev_to_loose_roman(mula_no_tag)
  return sarva_merger.CommentaryItem(
    author=LAXALANKARA_TITLE,
    text=unit.laxalankara or mula_no_tag,
    preceding_mula_raw=unit.full_mula,
    preceding_mula_slp1=slp,
    preceding_mula_4g=sarva_merger.make_4grams(slp),
    preceding_mula_nums=[],
    pratika_slp1=slp[:24],
    roman_mula_loose=loose,
    roman_mula_4g=sarva_merger.make_4grams(loose),
  )


def _best_nonmonotonic_cluster_match(
  pm_unit: PmUnit,
  clusters: Sequence[sarva_merger.HostCluster],
  claimed_g_idxs: set[int],
) -> Optional[int]:
  """Rescue transposed shared verses (e.g. ``02_005``) that fall out of monotonic order."""
  pm_body = _SARVA_TAG_RE.sub("", pm_unit.body)
  pm_g = sarva_merger.make_4grams(sarva_merger.norm_dev_to_slp1(pm_body))
  if len(pm_g) < 12:
    return None
  best_idx: Optional[int] = None
  best_key: Tuple[int, float] = (-1, 0.0)
  for cl in clusters:
    kg = cl.mula_4g
    if not kg:
      continue
    shared = len(pm_g & kg)
    if shared < 14:
      continue
    cont = shared / min(len(pm_g), len(kg))
    dice = (2.0 * shared) / (len(pm_g) + len(kg))
    if cont >= 0.68 and dice >= 0.62:
      unclaimed_pref = 1 if cl.idx not in claimed_g_idxs else 0
      key = (unclaimed_pref, dice + cont)
      if key > best_key:
        best_key = key
        best_idx = cl.idx
  return best_idx


def _is_genuine_pm_cluster_match(pm_unit: PmUnit, km_mula: str) -> bool:
  """Check if aligned ``pm_unit`` truly matches ``km_mula`` (not a forced DP gap)."""
  _, km_body = _extract_speaker_and_body(km_mula, is_pm=False)
  pm_body = _SARVA_TAG_RE.sub("", pm_unit.body)
  pm_slp = sarva_merger.norm_dev_to_slp1(pm_body)
  km_slp = sarva_merger.norm_dev_to_slp1(km_body)
  pm_g = sarva_merger.make_4grams(pm_slp)
  km_g = sarva_merger.make_4grams(km_slp)
  if not pm_g or not km_g:
    return bool(pm_slp and pm_slp == km_slp)
  shared = len(pm_g & km_g)
  dice = (2.0 * shared) / (len(pm_g) + len(km_g))
  cont = shared / min(len(pm_g), len(km_g))
  return cont >= 0.35 or dice >= 0.30 or shared >= 10


def _inject_extra_pm_runs_into_tokens(
  tokens: Sequence[Tuple[str, ...]],
  extra_after_cl: Dict[int, List[PmUnit]],
) -> List[Tuple[str, ...]]:
  """Insert unmatched extra PM clusters at exact cluster boundaries without disturbing KM clusters."""
  if not extra_after_cl:
    return list(tokens)
  out_tokens: List[Tuple[str, ...]] = []
  leading = extra_after_cl.get(-1, ())
  if leading:
    rendered = "\n\n".join(_format_extra_pm_cluster(u) for u in leading)
    out_tokens.append(("GAP", f"\n\n{rendered}\n\n"))
  for tok in tokens:
    out_tokens.append(tok)
    if tok[0] == "WRAPPED_CLUSTER":
      cl = tok[1]
      extras = extra_after_cl.get(cl.idx, ())
      if extras:
        rendered = "\n\n".join(_format_extra_pm_cluster(u) for u in extras)
        out_tokens.append(("GAP", f"\n\n{rendered}\n\n"))
  return out_tokens


def merge_pm_chapters_into_km_files(
  km_texts: Sequence[str],
  pm_texts: Sequence[str],
  *,
  km_stems: Optional[Sequence[str]] = None,
) -> Tuple[List[str], Dict[str, int]]:
  """Merge 1+ PM chapters into 1+ KM host files preserving KM layout & alignment."""
  stats: Counter[str] = Counter()
  pm_chapters = [parse_pm_chapter(txt) for txt in pm_texts]
  all_pm_units: List[PmUnit] = []
  for ch in pm_chapters:
    for u in ch.units:
      all_pm_units.append(dataclasses.replace(u, idx=len(all_pm_units)))

  # Parse every KM host file
  parsed_km = [
    sarva_merger.parse_wrapped_host_clusters(
      txt, vp_title="विश्वास-प्रस्तुतिः", mula_titles=("मूलम्", KM_MULA_TITLE)
    )
    for txt in km_texts
  ]

  # Build global pooled cluster list across KM files in reading order (honoring js_include slots)
  global_clusters: List[sarva_merger.HostCluster] = []
  global_to_local: List[Tuple[int, int]] = []  # (km_file_idx, local_cluster_idx)
  included_file_idxs: set[int] = set()

  def _append_local_cluster(f_idx: int, cl: sarva_merger.HostCluster) -> None:
    _, km_body = _extract_speaker_and_body(cl.mula_body, is_pm=False)
    cl_for_align = dataclasses.replace(cl, idx=len(global_clusters))
    body_text = km_body or cl.mula_body
    slp = sarva_merger.norm_dev_to_slp1(body_text)
    loose = sarva_merger.norm_dev_to_loose_roman(body_text)
    cl_for_align.mula_slp1 = slp
    cl_for_align.mula_4g = sarva_merger.make_4grams(slp)
    cl_for_align.mula_loose = loose
    cl_for_align.mula_loose_4g = sarva_merger.make_4grams(loose)
    cl_for_align.line_starts_slp1 = [
      sarva_merger.norm_dev_to_slp1(ln) for ln in body_text.splitlines() if ln.strip()
    ]
    cl_for_align.verse_nums = []
    global_clusters.append(cl_for_align)
    global_to_local.append((f_idx, cl.idx))

  def _emit_file_in_reading_order(f_idx: int, stem_to_idx: Dict[str, int]) -> None:
    if f_idx in included_file_idxs:
      return
    included_file_idxs.add(f_idx)
    _, f_tokens, _ = parsed_km[f_idx]
    for tok in f_tokens:
      kind = tok[0]
      if kind == "GAP":
        for slug in _JS_INCLUDE_URL_RE.findall(str(tok[1])):
          sub_idx = stem_to_idx.get(slug)
          if sub_idx is not None and sub_idx not in included_file_idxs:
            _emit_file_in_reading_order(sub_idx, stem_to_idx)
      elif kind == "WRAPPED_CLUSTER":
        _append_local_cluster(f_idx, tok[1])

  # Note: build_merge_plan does not know file stems when called standalone via merge_pm_chapters_into_km_files;
  # match js_include URLs either by stem_map (if provided via Path) or heuristically by title/order when 2 files exist.
  # Check `url="..."` inside GAPs across `parsed_km`:
  url_list: List[str] = []
  for _, f_toks, _ in parsed_km:
    for tok in f_toks:
      if tok[0] == "GAP":
        url_list.extend(_JS_INCLUDE_URL_RE.findall(str(tok[1])))
  if url_list and len(parsed_km) > 1:
    stem_to_idx: Dict[str, int] = {}
    if km_stems and len(km_stems) == len(parsed_km):
      for i, st in enumerate(km_stems):
        stem_to_idx[st] = i
    else:
      remaining_subs = [i for i in range(1, len(parsed_km))]
      for u in url_list:
        for sub_i in list(remaining_subs):
          if u not in stem_to_idx:
            stem_to_idx[u] = sub_i
            remaining_subs.remove(sub_i)
            break
    root_idx = stem_to_idx.get("_index", 0)
    _emit_file_in_reading_order(root_idx, stem_to_idx)
  for f_idx in range(len(parsed_km)):
    _emit_file_in_reading_order(f_idx, {})

  pm_items = [_pm_unit_to_commentary_item(u) for u in all_pm_units]
  matched_units_by_global: Dict[int, List[PmUnit]] = defaultdict(list)
  extra_by_file_and_local: Dict[int, Dict[int, List[PmUnit]]] = defaultdict(lambda: defaultdict(list))

  if pm_items and global_clusters:
    aligned_g_idxs, _ = sarva_merger.align_items_dp(
      pm_items, global_clusters, same_cluster_penalty=0.05, skip_cluster_penalty=0.002
    )
    claimed_g: set[int] = set()
    initial_matched: List[Optional[int]] = []
    for u, g_idx in zip(all_pm_units, aligned_g_idxs):
      if g_idx >= 0 and _is_genuine_pm_cluster_match(u, global_clusters[g_idx].mula_body):
        initial_matched.append(g_idx)
        claimed_g.add(g_idx)
      else:
        initial_matched.append(None)

    last_anchor_g = -1
    for u, m_g in zip(all_pm_units, initial_matched):
      target_g = m_g
      if target_g is None:
        rescued = _best_nonmonotonic_cluster_match(u, global_clusters, claimed_g)
        if rescued is not None:
          target_g = rescued
          claimed_g.add(rescued)
          stats["rescued_transposed_pm_units"] += 1
      if target_g is not None:
        matched_units_by_global[target_g].append(u)
        if m_g is not None:
          last_anchor_g = target_g
        stats["matched_pm_units"] += 1
      else:
        if last_anchor_g >= 0:
          f_idx, l_cl = global_to_local[last_anchor_g]
          extra_by_file_and_local[f_idx][l_cl].append(u)
        else:
          extra_by_file_and_local[0][-1].append(u)
        stats["extra_pm_units"] += 1
  elif all_pm_units:
    for u in all_pm_units:
      extra_by_file_and_local[0][-1].append(u)
      stats["extra_pm_units"] += 1

  # Determine which KM file owns chapter-top (`विषयः`) & chapter-closing (`तात्पर्यनिर्णयः`, colophon)
  # When `_index.md` + subfiles (`01/01`, `01/03`) are pooled, top belongs on file 0 and closing on the
  # single file containing `मूलम् (समाप्तिः)` (or file -1 / file 0 if none).
  top_file_idx = 0
  closing_file_idx = len(km_texts) - 1
  for f_idx, txt in enumerate(km_texts):
    if "मूलम् (समाप्तिः)" in txt or KM_MULA_CLOSING_TITLE in txt:
      closing_file_idx = f_idx

  out_texts: List[str] = []
  for f_idx, (fm, tokens, clusters) in enumerate(parsed_km):
    # Pre-clean existing KM `[^missing]` if any (safety)
    local_insertions: Dict[int, List[Tuple[str, str]]] = {}

    # Any PM intro_comms (`units == []` edge case) go onto first cluster or top
    if f_idx == top_file_idx:
      first_cl_idx = clusters[0].idx if clusters else None
      intro_comms = pm_chapters[0].intro_comms if pm_chapters else {}
      if first_cl_idx is not None and intro_comms:
        local_insertions.setdefault(first_cl_idx, []).extend(intro_comms.items())

    for g_idx, units in matched_units_by_global.items():
      gf, l_cl = global_to_local[g_idx]
      if gf != f_idx:
        continue
      km_cl = clusters[l_cl]
      blocks: List[Tuple[str, str]] = []
      if not is_same_mula_pm_km(km_cl.mula_body, units):
        pm_mula_txt = "\n\n".join(_format_mula_lines_md(u.full_mula) for u in units if u.full_mula.strip())
        if pm_mula_txt:
          blocks.append((PM_MULA_TITLE, pm_mula_txt))
          stats["inserted_pm_mula"] += 1
      else:
        stats["skipped_identical_pm_mula"] += 1

      lax_txt = "\n\n".join(u.laxalankara for u in units if u.laxalankara)
      if lax_txt:
        blocks.append((LAXALANKARA_TITLE, lax_txt))
        stats["inserted_laxalankara"] += 1
      vad_txt = "\n\n".join(u.vadiraja for u in units if u.vadiraja)
      if vad_txt:
        blocks.append((VADIRAJ_SANAT_TITLE, vad_txt))
        stats["inserted_vadiraja"] += 1
      bh_txt = "\n\n".join(u.bharata_shri for u in units if u.bharata_shri)
      if bh_txt:
        blocks.append((BHARATA_SHRI_TITLE, bh_txt))
        stats["inserted_bharata_shri"] += 1
      if blocks:
        local_insertions.setdefault(l_cl, []).extend(blocks)

    cur_tokens = list(tokens)
    closing_blocks: List[Tuple[str, str]] = []
    if f_idx == closing_file_idx and clusters:
      cur_tokens, km_closing = audichya_merger._detach_trailing_colophon(cur_tokens, clusters[-1].idx)
      for t, b in km_closing:
        closing_blocks.append((KM_RENAME_PAIRS.get(t, t), b))

      km_col_body = "\n".join(b for t, b in km_closing if t in ("मूलम् (समाप्तिः)", KM_MULA_CLOSING_TITLE))
      pm_cols = [ch.colophon for ch in pm_chapters if ch.colophon]
      pm_col_joined = "\n\n".join(pm_cols)
      if pm_col_joined and (
        not km_col_body or _norm_for_pm_km_compare(pm_col_joined) != _norm_for_pm_km_compare(km_col_body)
      ):
        closing_blocks.append((PM_MULA_CLOSING_TITLE, pm_col_joined))
        stats["inserted_pm_colophon"] += 1

      pm_tps = [ch.tatparyanirnaya for ch in pm_chapters if ch.tatparyanirnaya]
      if pm_tps:
        closing_blocks.append((TATPARAYA_TITLE, "\n\n".join(pm_tps)))
        stats["inserted_chapter_tp"] += 1

    # Top `विषयः (पालिमारु-पाठः)`
    top_blocks: List[Tuple[str, str]] = []
    if f_idx == top_file_idx:
      km_vis_m = re.search(r"<summary>(?:विषयः|" + re.escape(KM_VISHAYA_TITLE) + r")</summary>(.*?)</details>", km_texts[f_idx], re.S)
      km_vis_body = km_vis_m.group(1).strip() if km_vis_m else ""
      pm_vis_list: List[str] = []
      for ch in pm_chapters:
        if ch.vishaya and ch.vishaya not in pm_vis_list:
          pm_vis_list.append(ch.vishaya)
      pm_vis_joined = "\n\n".join(pm_vis_list)
      if pm_vis_joined and (
        not km_vis_body or _norm_for_pm_km_compare(pm_vis_joined) != _norm_for_pm_km_compare(km_vis_body)
      ):
        top_blocks.append((PM_VISHAYA_TITLE, pm_vis_joined))
        stats["inserted_pm_vishaya"] += 1

    # Inject any unmatched extra PM verses into token stream right before colophon
    file_extras = extra_by_file_and_local.get(f_idx, {})
    if file_extras:
      cur_tokens = _inject_extra_pm_runs_into_tokens(cur_tokens, file_extras)

    merged_md = sarva_merger.insert_commentaries_into_wrapped_host(
      fm,
      cur_tokens,
      local_insertions,
      rename_mula_to=KM_MULA_TITLE,
      rename_titles=KM_RENAME_PAIRS,
      wrapper_title="सर्वाष् टीकाः",
      chapter_top_blocks=top_blocks,
      chapter_closing_blocks=closing_blocks,
      subgroup_classifier=madhva_subgroup_classifier,
      subgroup_order=(MADHVA_SUBGROUP,),
      leading_predicate=_is_madhva_leading_title,
      wrappers_after_leading=True,
    )
    out_texts.append(merged_md)
  return out_texts, dict(stats)


def rename_km_only_markdown(km_md: str) -> str:
  """Apply Kumbhakonam title suffixing and Mādhva grouping check on KM-only files."""
  fm, tokens, clusters = sarva_merger.parse_wrapped_host_clusters(
    km_md, vp_title="विश्वास-प्रस्तुतिः", mula_titles=("मूलम्", KM_MULA_TITLE)
  )
  return sarva_merger.insert_commentaries_into_wrapped_host(
    fm,
    tokens,
    {},
    rename_mula_to=KM_MULA_TITLE,
    rename_titles=KM_RENAME_PAIRS,
    wrapper_title="सर्वाष् टीकाः",
    subgroup_classifier=madhva_subgroup_classifier,
    subgroup_order=(MADHVA_SUBGROUP,),
    leading_predicate=_is_madhva_leading_title,
    wrappers_after_leading=True,
  )


def convert_standalone_pm_chapter(pm_md: str, *, title: str) -> str:
  """Convert a PM-only chapter (absent from KM) into standalone ``sarva-prastutiH`` format."""
  ch = parse_pm_chapter(pm_md)
  parts: List[str] = [f'+++\ntitle = "{title}"\nunicode_script = "devanagari"\n+++\n']

  if ch.vishaya:
    vis_blk = sarva_merger.format_detail(PM_VISHAYA_TITLE, ch.vishaya)
    parts.append(sarva_merger.format_detail("सर्वाष् टीकाः", vis_blk))

  for u in ch.units:
    parts.append(_format_extra_pm_cluster(u))

  end_inner: List[str] = []
  if ch.colophon:
    end_inner.append(sarva_merger.format_detail(PM_MULA_CLOSING_TITLE, ch.colophon))
  if ch.tatparyanirnaya:
    tp_blk = sarva_merger.format_detail(TATPARAYA_TITLE, ch.tatparyanirnaya)
    end_inner.append(sarva_merger.format_detail(MADHVA_SUBGROUP, tp_blk))
  if end_inner:
    parts.append(sarva_merger.format_detail("सर्वाष् टीकाः", "\n\n".join(end_inner)))

  result = "\n\n".join(parts) + "\n"
  assert details_common.has_balanced_details(result), f"Unbalanced <details> in standalone PM chapter {title}"
  return result


def merge_tatparya_into_index_markdown(existing_index_md: str, tp_body: str) -> str:
  """Insert ``श्रीमन्महाभारततात्पर्यनिर्णयः`` inside ``सर्वाष् टीकाः`` -> ``माध्वम्`` on an ``_index.md``."""
  cleaned_tp = tp_body.strip()
  if not cleaned_tp:
    return existing_index_md

  # Avoid duplicate insertion of the exact same TN body on re-runs
  if cleaned_tp in existing_index_md:
    return existing_index_md

  tp_detail = sarva_merger.format_detail(TATPARAYA_TITLE, cleaned_tp)
  madhva_detail = sarva_merger.format_detail(MADHVA_SUBGROUP, tp_detail)

  fm, body = sarva_merger.strip_frontmatter(existing_index_md)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)
  for idx, (blk, _) in enumerate(pieces):
    if blk is not None and blk.title.strip() == "सर्वाष् टीकाः":
      # Append new TN block (group_details_in_wrapper_body consolidates inside माध्वम्)
      new_inner = sarva_merger.group_details_in_wrapper_body(
        f"{blk.body_raw.strip()}\n\n{tp_detail}",
        madhva_subgroup_classifier,
        (MADHVA_SUBGROUP,),
        leading_predicate=_is_madhva_leading_title,
        wrappers_after_leading=True,
      )
      attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
      rep = f"<details{attrs_str}><summary>{blk.title}</summary>\n\n{new_inner}\n</details>"
      rebuilt = "".join(
        rep if i == idx else (b.raw if b is not None else s)
        for i, (b, s) in enumerate(pieces)
      )
      return fm + rebuilt

  wrapper = sarva_merger.format_detail("सर्वाष् टीकाः", madhva_detail)
  body_clean = body.rstrip()
  sep = "\n\n" if body_clean else ""
  out = f"{fm}{body_clean}{sep}{wrapper}\n"
  assert details_common.has_balanced_details(out)
  return out


# ---------------------------------------------------------------------------
# Stage 4: Execution & Worker Orchestration
# ---------------------------------------------------------------------------


def _worker_merge_group(
  args: Tuple[List[str], List[str], str, str, str, bool]
) -> Tuple[str, Dict[str, int], bool]:
  km_paths_s, pm_paths_s, dest_root_s, standalone_rel, standalone_title, dry_run = args
  km_paths = [Path(p) for p in km_paths_s]
  pm_paths = [Path(p) for p in pm_paths_s]
  dest_root = Path(dest_root_s)

  try:
    if km_paths and pm_paths:
      km_texts = [p.read_text(encoding="utf-8") for p in km_paths]
      pm_texts = [p.read_text(encoding="utf-8") for p in pm_paths]
      merged_texts, stats = merge_pm_chapters_into_km_files(
        km_texts, pm_texts, km_stems=[p.stem for p in km_paths]
      )
      for kp, out in zip(km_paths, merged_texts):
        if not details_common.has_balanced_details(out):
          return (f"UNBALANCED {kp}", stats, False)
        if not dry_run:
          kp.write_text(out, encoding="utf-8")
      return (f"MERGED {len(pm_paths)}PM->{len(km_paths)}KM ({km_paths[0].name})", stats, True)

    if km_paths and not pm_paths:
      for kp in km_paths:
        out = rename_km_only_markdown(kp.read_text(encoding="utf-8"))
        if not details_common.has_balanced_details(out):
          return (f"UNBALANCED {kp}", {"km_only": 1}, False)
        if not dry_run:
          kp.write_text(out, encoding="utf-8")
      return (f"KM_ONLY {km_paths[0].name}", {"km_only": len(km_paths)}, True)

    if pm_paths and not km_paths:
      assert len(pm_paths) == 1
      out = convert_standalone_pm_chapter(pm_paths[0].read_text(encoding="utf-8"), title=standalone_title)
      dest_p = dest_root / standalone_rel
      if not dry_run:
        dest_p.parent.mkdir(parents=True, exist_ok=True)
        dest_p.write_text(out, encoding="utf-8")
      return (f"PM_ONLY {standalone_rel}", {"pm_only": 1}, True)

    return ("EMPTY", {}, True)
  except Exception as exc:
    logger.exception("Worker error on km=%s pm=%s", km_paths_s, pm_paths_s)
    return (f"ERROR {exc}", {"errors": 1}, False)


def _rewrite_root_and_meta(
  target_root: Path,
  pm_root: Path,
  *,
  dry_run: bool,
) -> None:
  """Update ``target_root/_index.md`` title, create ``meta/``, and ensure Vanaparva 18 index."""
  if dry_run:
    return
  root_idx = target_root / "_index.md"
  root_idx.write_text('+++\ntitle = "+दाक्षिणात्य-पाठः"\nunicode_script = "devanagari"\n+++\n', encoding="utf-8")

  meta_dir = target_root / "meta"
  meta_dir.mkdir(parents=True, exist_ok=True)
  (meta_dir / "_index.md").write_text(
    '+++\ntitle = "+परिचयादि-सामग्री"\nunicode_script = "devanagari"\n+++\n',
    encoding="utf-8",
  )
  for fname in ("parichayaH.md", "footnotes.txt", "tAtparyanirNaya.txt"):
    src = pm_root / fname
    dst = meta_dir / fname
    if src.exists():
      shutil.copy2(src, dst)

  # Ensure any newly created standalone Vanaparva section `_index.md` exists cleanly
  van_shesha_idx = target_root / "sarva-prastutiH/03_vanaparva/18_vanaparva-sheShaH/_index.md"
  if van_shesha_idx.parent.exists() and not van_shesha_idx.exists():
    van_shesha_idx.write_text(
      '+++\ntitle = "+१८ वनपर्व-शेषः (पालिमारु-पाठः)"\nunicode_script = "devanagari"\n+++\n',
      encoding="utf-8",
    )
  arrangement.fix_index_files(str(target_root / "sarva-prastutiH"), dry_run=False, overwrite=False)


def run_pipeline(
  *,
  km_root: Path = DEFAULT_KM_ROOT,
  pm_root: Path = DEFAULT_PM_ROOT,
  target_root: Path = DEFAULT_DAXINATYA_ROOT,
  max_workers: int = 6,
  dry_run: bool = False,
  plan_only: bool = False,
  cleanup_pm: bool = False,
  limit: Optional[int] = None,
) -> Dict[str, int]:
  """Execute the ``kumbhakoNam`` + ``pAlimAru-saMskaraNam`` → ``dAxinAtya-pAThaH`` merge."""
  if not dry_run and not plan_only and km_root != target_root:
    if target_root.exists():
      raise FileExistsError(f"Target already exists: {target_root}. Move or specify --target-root.")
    shutil.move(str(km_root), str(target_root))
    host_root = target_root
  else:
    host_root = target_root if target_root.exists() else km_root

  host_sarva = host_root / "sarva-prastutiH"
  pm_lax = pm_root / "laxAlankAraH"

  groups, index_tasks = build_merge_plan(host_sarva, pm_lax)
  if plan_only:
    summary: Counter[str] = Counter()
    for g in groups:
      if g.pm_paths and g.km_paths:
        summary["merged_groups"] += 1
        if len(g.pm_paths) == 1 and len(g.km_paths) == 1:
          summary["1_to_1"] += 1
        else:
          summary["M_to_N"] += 1
      elif g.km_paths:
        summary["km_only_groups"] += 1
      else:
        summary["pm_only_groups"] += 1
    summary["index_tasks"] = len(index_tasks)
    return dict(summary)

  work_groups = groups[:limit] if limit is not None else groups
  tasks = [
    (
      [str(p) for p in g.km_paths],
      [str(p) for p in g.pm_paths],
      str(host_sarva),
      g.standalone_dest_rel,
      g.standalone_title,
      dry_run,
    )
    for g in work_groups
  ]

  agg: Counter[str] = Counter()
  failures: List[str] = []
  with ProcessPoolExecutor(max_workers=max(1, max_workers)) as pool:
    for msg, st, ok in pool.map(_worker_merge_group, tasks, chunksize=8):
      agg.update(st)
      agg["groups_processed"] += 1
      if not ok:
        failures.append(msg)

  if not dry_run and not limit:
    grouped_idx: Dict[str, List[str]] = defaultdict(list)
    for it in index_tasks:
      grouped_idx[it.target_km_index_rel].append(it.tatparya_body)
    for rel_idx, bodies in grouped_idx.items():
      t_idx = host_sarva / rel_idx
      if t_idx.exists():
        joined_tp = "\n\n".join(b.strip() for b in bodies if b.strip())
        new_idx = merge_tatparya_into_index_markdown(t_idx.read_text(encoding="utf-8"), joined_tp)
        t_idx.write_text(new_idx, encoding="utf-8")
        agg["index_tp_merged"] += len(bodies)
      else:
        failures.append(f"MISSING_TARGET_INDEX {t_idx}")

    _rewrite_root_and_meta(host_root, pm_root, dry_run=dry_run)

  agg["failures"] = len(failures)
  if failures:
    for f in failures[:20]:
      logger.error("Merge failure: %s", f)
  elif cleanup_pm and not dry_run and not limit and pm_root.exists():
    shutil.rmtree(pm_root)
    agg["pm_deleted"] = 1

  return dict(agg)


def fold_leaked_colophon_clusters_in_text(raw_markdown: str) -> Tuple[str, int]:
  """Fold trailing colophon-only extra PM clusters into closing ``मूलम् (समाप्तिः) (पालिमारु-पाठः)``."""
  if VP_EXTRA_PM_TITLE not in raw_markdown:
    return raw_markdown, 0
  fm, body = sarva_merger.strip_frontmatter(raw_markdown)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)

  _COL_KW_RE = re.compile(r"(?:[अऽ।]ध्यायः|समाप्त|महाभारते|महा-भारते|भगवद्गीतासु|संहितायां|पर्वणि|भागः\s*॥|इति\s+श्रीम)")
  _COL_DIV_OR_BEN_RE = re.compile(r"^[=\-—–०\.\*\s]+$|^॥?\s*श्री\s*मध्वेशार्पण|^॥?\s*श्री\S*(?:र्पणमस्तु|पते|नमः)")

  def _is_colophon_only(text: str) -> bool:
    lines = [ln.strip() for ln in text.strip().splitlines() if ln.strip()]
    if not lines or len(lines) > 8:
      return False
    # Never fold 2-line metrical verses whose half-line ends with `।` (`02/103`, `03/261`, `03/282`)
    if any(ln.endswith("।") for ln in lines):
      return False
    if not any(_COL_KW_RE.search(ln) for ln in lines):
      return False
    return all(
      _COL_KW_RE.search(ln) or _COL_DIV_OR_BEN_RE.match(ln) or _PM_COLOPHON_START_RE.match(ln) or "स्रिकायां" in ln
      for ln in lines
    )

  # Identify adjacent VP_EXTRA_PM_TITLE + सर्वाष् टीकाः pairs whose inner PM_MULA_TITLE is colophon-only
  leaked_colophons: List[Tuple[int, int, str, List[str]]] = []
  skip_indices: set[int] = set()
  i = 0
  while i < len(pieces):
    blk, _ = pieces[i]
    if blk is not None and blk.title.strip() == VP_EXTRA_PM_TITLE:
      # Check paired सर्वाष् टीकाः immediately after (skipping whitespace gap)
      j = i + 1
      while j < len(pieces) and pieces[j][0] is None and not pieces[j][1].strip():
        j += 1
      paired_blk = pieces[j][0] if j < len(pieces) else None
      inner_mula = ""
      other_inner: List[str] = []
      if paired_blk is not None and paired_blk.title.strip() == "सर्वाष् टीकाः":
        for ib, _ in details_common.split_details_and_gaps(paired_blk.body_raw, skip_js_includes=True):
          if ib is not None and ib.title.strip() == PM_MULA_TITLE:
            inner_mula = ib.body_raw.strip()
          elif ib is not None:
            other_inner.append(ib.raw)
      if inner_mula and _is_colophon_only(inner_mula):
        leaked_colophons.append((i, j if paired_blk is not None else -1, inner_mula, other_inner))
        skip_indices.add(i)
        if paired_blk is not None:
          skip_indices.add(j)
        i = j + 1
        continue
    i += 1

  if not leaked_colophons:
    return raw_markdown, 0

  # Find preceding `सर्वाष् टीकाः` to host any sibling `माध्वम्` (e.g., trailing `लक्षालङ्कारः`)
  extras_to_merge: Dict[int, List[str]] = defaultdict(list)
  for vp_i, st_j, _, sibling_blocks in leaked_colophons:
    if sibling_blocks:
      # Walk backwards from vp_i to nearest non-skipped `सर्वाष् टीकाः`
      prev_st = -1
      for k in range(vp_i - 1, -1, -1):
        if k in skip_indices:
          continue
        kb = pieces[k][0]
        if kb is not None and kb.title.strip() == "सर्वाष् टीकाः":
          prev_st = k
          break
      if prev_st >= 0:
        extras_to_merge[prev_st].extend(sibling_blocks)
      else:
        extras_to_merge[-1].extend(sibling_blocks)

  kept_parts: List[str] = []
  for idx, (blk, seg) in enumerate(pieces):
    if idx in skip_indices:
      continue
    if idx in extras_to_merge and blk is not None:
      extra_inner: List[str] = []
      for sb in extras_to_merge[idx]:
        for sb_b, _ in details_common.split_details_and_gaps(sb, skip_js_includes=True):
          if sb_b is not None and sb_b.title.strip() == MADHVA_SUBGROUP:
            extra_inner.append(sb_b.body_raw.strip())
          else:
            extra_inner.append(sb)
      merged_st = sarva_merger.group_details_in_wrapper_body(
        f"{blk.body_raw.strip()}\n\n" + "\n\n".join(extra_inner),
        madhva_subgroup_classifier,
        (MADHVA_SUBGROUP,),
        leading_predicate=_is_madhva_leading_title,
        wrappers_after_leading=True,
      )
      kept_parts.append(sarva_merger.format_detail("सर्वाष् टीकाः", merged_st))
    else:
      kept_parts.append(blk.raw if blk is not None else seg)
  rebuilt = "".join(kept_parts)
  rep_pieces = details_common.split_details_and_gaps(rebuilt, skip_js_includes=True)

  appended = False
  col_joined = _format_mula_lines_md("\n".join(mc for _, _, mc, _ in leaked_colophons))
  closing_extra = extras_to_merge.get(-1, [])
  for idx in range(len(rep_pieces) - 1, -1, -1):
    blk, _ = rep_pieces[idx]
    if blk is not None and blk.title.strip() == "सर्वाष् टीकाः" and "समाप्तिः" in blk.body_raw:
      inner_pieces = details_common.split_details_and_gaps(blk.body_raw, skip_js_includes=True)
      has_pm_col = any(ib is not None and ib.title.strip() == PM_MULA_CLOSING_TITLE for ib, _ in inner_pieces)
      if has_pm_col:
        new_inner_parts: List[str] = []
        for ib, iseg in inner_pieces:
          if ib is not None and ib.title.strip() == PM_MULA_CLOSING_TITLE:
            merged_body = f"{ib.body_raw.strip()}  \n{col_joined}"
            new_inner_parts.append(sarva_merger.format_detail(PM_MULA_CLOSING_TITLE, merged_body))
          else:
            new_inner_parts.append(ib.raw if ib is not None else iseg)
        if closing_extra:
          new_inner_parts.extend(closing_extra)
        new_body = sarva_merger.group_details_in_wrapper_body(
          "".join(new_inner_parts).strip(),
          madhva_subgroup_classifier,
          (MADHVA_SUBGROUP,),
          leading_predicate=_is_madhva_leading_title,
          wrappers_after_leading=True,
        )
      else:
        pm_col_blk = sarva_merger.format_detail(PM_MULA_CLOSING_TITLE, col_joined)
        extra_s = ("\n\n" + "\n\n".join(closing_extra)) if closing_extra else ""
        new_body = sarva_merger.group_details_in_wrapper_body(
          f"{blk.body_raw.strip()}\n\n{pm_col_blk}{extra_s}",
          madhva_subgroup_classifier,
          (MADHVA_SUBGROUP,),
          leading_predicate=_is_madhva_leading_title,
          wrappers_after_leading=True,
        )
      rep_pieces[idx] = (None, sarva_merger.format_detail("सर्वाष् टीकाः", new_body))
      appended = True
      break

  if not appended:
    pm_col_blk = sarva_merger.format_detail(PM_MULA_CLOSING_TITLE, col_joined)
    rep_pieces.append((None, "\n\n" + sarva_merger.format_detail("सर्वाष् टीकाः", pm_col_blk) + "\n"))

  out = fm + re.sub(r"\n{4,}", "\n\n\n", "".join(b.raw if b is not None else s for b, s in rep_pieces))
  assert details_common.has_balanced_details(out)
  return out, len(leaked_colophons)


_EXTRA_PAIR_RE = re.compile(
  r"(<details open><summary>" + re.escape(VP_EXTRA_PM_TITLE) + r"</summary>\s*)(.*?)(\s*</details>\s*"
  r"<details><summary>सर्वाष् टीकाः</summary>\s*<details><summary>" + re.escape(PM_MULA_TITLE) + r"</summary>\s*)(.*?)(\s*</details>)",
  re.S,
)


def _update_extra_pm_file(
  path: Path,
  transform_fn: Callable[[str, str], Optional[str]],
  *,
  write: bool = True,
) -> Tuple[str, int, bool]:
  """Transform matched ``विश्वास-प्रस्तुतिः`` PM-extra blocks with skeleton & tag-balance guards."""
  from doc_curation.llm.proofreader import guards

  path_s = str(path)
  txt = path.read_text(encoding="utf-8")
  if VP_EXTRA_PM_TITLE not in txt:
    return (path_s, 0, True)

  updated = 0

  def _repl(m: re.Match) -> str:
    nonlocal updated
    old_vp = m.group(2).strip()
    mula = m.group(4).strip()
    clean_mula = _SARVA_TAG_RE.sub("", _clean_pm_text(mula)).strip()
    new_vp = transform_fn(old_vp, mula)
    if new_vp:
      new_vp = new_vp.strip()
    if new_vp and new_vp != old_vp and guards.canonical_sandhi_skeleton(clean_mula) == guards.canonical_sandhi_skeleton(new_vp):
      updated += 1
      return f"{m.group(1)}{new_vp}{m.group(3)}{mula}{m.group(5)}"
    return m.group(0)

  new_txt = _EXTRA_PAIR_RE.sub(_repl, txt)
  if updated > 0:
    if not details_common.has_balanced_details(new_txt):
      return (path_s, 0, False)
    if write:
      path.write_text(new_txt, encoding="utf-8")
  return (path_s, updated, True)


def _refine_extra_pm_worker(path_s: str) -> Tuple[str, int, bool]:
  return _update_extra_pm_file(Path(path_s), lambda _old_vp, mula: _hyphenate_pm_text(mula), write=True)


def refine_extra_pm_hyphenation(sarva_dir: Path, *, max_workers: int = 3) -> Dict[str, int]:
  """Re-hyphenate all ``विश्वास-प्रस्तुतिः - अधिकः पाठः (पालिमारु-पाठः)`` blocks cleanly."""
  md_paths = [str(p) for p in sorted(sarva_dir.rglob("*.md")) if p.name != "_index.md"]
  mod_files = 0
  mod_blocks = 0
  unbal = 0
  with ProcessPoolExecutor(max_workers=max(1, max_workers)) as pool:
    for _, n_upd, ok in pool.map(_refine_extra_pm_worker, md_paths, chunksize=32):
      if not ok:
        unbal += 1
      elif n_upd > 0:
        mod_files += 1
        mod_blocks += n_upd
  return {"modified_files": mod_files, "modified_blocks": mod_blocks, "unbalanced": unbal}


def collect_long_tokens_in_extra_pm_blocks(
  sarva_dir: Path,
  *,
  min_slp1_chars: int = 20,
) -> Dict[str, str]:
  """Collect unique long unsplit Devanāgarī tokens -> sample verse line across PM extra blocks."""
  from doc_curation.sanskrit.hyphenator import collect_long_unsplit_devanagari_tokens

  toks: Dict[str, str] = {}
  for p in sorted(sarva_dir.rglob("*.md")):
    if p.name == "_index.md":
      continue
    txt = p.read_text(encoding="utf-8")
    if VP_EXTRA_PM_TITLE not in txt:
      continue
    for m in _EXTRA_PAIR_RE.finditer(txt):
      vp = m.group(2).strip()
      for tok in collect_long_unsplit_devanagari_tokens(vp, min_slp1_chars=min_slp1_chars):
        if tok not in toks:
          line = next((ln.strip() for ln in vp.splitlines() if tok in ln), vp)
          toks[tok] = line
  return toks


def apply_token_map_to_extra_pm_blocks(
  sarva_dir: Path,
  token_map: Mapping[str, str],
  *,
  validate: bool = True,
  apply: bool = True,
) -> Dict[str, int]:
  """Apply a (validated) token hyphenation map to PM extra blocks with skeleton & balance checks."""
  from doc_curation.sanskrit.hyphenator import apply_hyphenation_map, build_validated_hyphenation_map

  if validate:
    vetted, rejected = build_validated_hyphenation_map(token_map)
  else:
    vetted = {k: v for k, v in token_map.items() if k and v != k}
    rejected = []

  files_checked = 0
  files_modified = 0
  blocks_modified = 0
  token_replacements = 0
  unbalanced = 0

  def _transform(old_vp: str, _mula: str) -> str:
    nonlocal token_replacements
    new_vp, n = apply_hyphenation_map(old_vp, vetted)
    if n > 0:
      token_replacements += n
    return new_vp

  for p in sorted(sarva_dir.rglob("*.md")):
    if p.name == "_index.md":
      continue
    txt = p.read_text(encoding="utf-8")
    if VP_EXTRA_PM_TITLE not in txt:
      continue
    files_checked += 1
    _, n_upd, ok = _update_extra_pm_file(p, _transform, write=apply)
    if not ok:
      unbalanced += 1
    elif n_upd > 0:
      files_modified += 1
      blocks_modified += n_upd

  return {
    "accepted_keys": len(vetted),
    "rejected_keys": len(rejected),
    "files_checked": files_checked,
    "files_modified": files_modified,
    "blocks_modified": blocks_modified,
    "token_replacements": token_replacements,
    "unbalanced": unbalanced,
  }


def fold_leaked_colophon_clusters(sarva_dir: Path) -> Dict[str, int]:
  """Clean up any trailing colophon-only extra PM blocks across ``sarva_dir``."""
  modified = 0
  folded = 0
  for p in sorted(sarva_dir.rglob("*.md")):
    if p.name == "_index.md":
      continue
    txt = p.read_text(encoding="utf-8")
    new_txt, n = fold_leaked_colophon_clusters_in_text(txt)
    if n > 0:
      p.write_text(new_txt, encoding="utf-8")
      modified += 1
      folded += n
  return {"modified_files": modified, "folded_clusters": folded}


def main() -> None:
  parser = argparse.ArgumentParser(description="Merge Pālimāru + Kumbhakonam into dAxinAtya-pAThaH.")
  parser.add_argument("--km-root", type=Path, default=DEFAULT_KM_ROOT)
  parser.add_argument("--pm-root", type=Path, default=DEFAULT_PM_ROOT)
  parser.add_argument("--target-root", type=Path, default=DEFAULT_DAXINATYA_ROOT)
  parser.add_argument("--workers", type=int, default=6)
  parser.add_argument("--plan-only", action="store_true")
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--cleanup-pm", action="store_true")
  parser.add_argument("--limit", type=int, default=None)
  args = parser.parse_args()

  logging.basicConfig(level=logging.INFO, format="%(levelname)s %(message)s")
  res = run_pipeline(
    km_root=args.km_root,
    pm_root=args.pm_root,
    target_root=args.target_root,
    max_workers=args.workers,
    dry_run=args.dry_run,
    plan_only=args.plan_only,
    cleanup_pm=args.cleanup_pm,
    limit=args.limit,
  )
  print(res)


if __name__ == "__main__":
  main()
