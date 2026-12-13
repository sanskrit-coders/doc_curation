"""Reconcile US-accented ``विश्वास-प्रस्तुतिः`` inline ``[[OLD|NEW]]`` suggestions against ``पद-पाठः (यान्त्रिकः)``.

Pure logic is ported to Rust (``doc_curation._core``). This shell delegates core
functions to Rust when available, keeping Python fallbacks/orchestration glue.
"""

from __future__ import annotations

import dataclasses
import difflib
import functools
import os
import re
from typing import AbstractSet, Callable, Sequence

from md_curation.content_processor.details import common as details_common
from md_curation.content_processor.include import seeker as include_seeker
from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent

SCHEME = sanscript.SCHEMES[sanscript.DEVANAGARI]

US_UDATTA = "\u1cd3"  # ᳓
US_SVARITA = "\u1cd9"  # ᳙

DEVANAGARI_VOWELS = frozenset("अआइईउऊऋॠऌॡएऐओऔ")
_VOWEL_FAMILY = {
  "अ": "a", "आ": "a", "इ": "i", "ई": "i", "उ": "u", "ऊ": "u",
  "ऋ": "r", "ॠ": "r", "ऌ": "l", "ॡ": "l", "ए": "e", "ऐ": "ai", "ओ": "o", "औ": "au",
}
_STOP_NORM = {
  "ख": "क", "घ": "ग", "छ": "च", "झ": "ज", "ठ": "ट", "ढ": "ड",
  "ण": "न", "ञ": "न", "ङ": "न", "थ": "त", "ध": "द", "फ": "प", "भ": "ब", "श": "स", "ष": "स", "ळ": "ड",
}
_SAME_ONSET_PAIRS = frozenset({
  ("स", "च"), ("च", "स"), ("द", "न"), ("द", "ल"), ("द", "ज"),
  ("त", "च"), ("ग", "क"), ("ह", "ग"), ("ह", "द"), ("ह", "ड"), ("ह", "ब"),
  ("त", "ट"), ("ट", "त"), ("थ", "ठ"), ("ठ", "थ"), ("द", "ड"), ("ड", "द"),
  ("श", "छ"), ("छ", "श"),
  ("सत", "सट"), ("सट", "सत"), ("त", "सट"), ("सट", "त"), ("त", "सत"), ("सत", "त"),
  ("व", "रव"), ("रव", "व"), ("व", "गव"), ("गव", "व"),
})
_COMPOUND_STOP_VOICE_PAIRS = frozenset({
  ("त", "द"), ("द", "त"), ("प", "ब"), ("ब", "प"), ("ट", "ड"), ("ड", "ट"), ("क", "ग"),
})

def clean_vs_summary(title: str) -> str:
  """Strip optional ``<hN>...</hN>`` wrapper and ``...{Loading}...`` marker from a VS summary."""
  return re.sub(r"</?h\d+\b[^>]*>|\s*(?:\.\.\.|…)\{Loading\}(?:\.\.\.|…)", "", title, flags=re.I).strip()


def transform_padapatha_bodies(
  markdown_text: str,
  body_fn: Callable[[str], tuple[str, int]],
  *,
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """Apply ``body_fn(pp_core) -> (new_core, count)`` inside every ``पद-पाठः (यान्त्रिकः...)`` block."""
  total = 0

  def _tx(core: str) -> str:
    nonlocal total
    res, cnt = body_fn(core)
    total += cnt
    return res

  out = details_common.transform_top_level_details(
    markdown_text,
    body_transformer=_tx,
    title_pattern=r"पद-पाठः \(यान्त्रिकः.*",
    skip_js_includes=skip_js_includes,
    recursive=True,
  )
  return out, total


PP_HEADER_RE = re.compile(
  r"^पद-पाठः \(यान्त्रिकः(?:\s*-\s*(?!\s*\d+/\d+\s*व्यत्यस्त-स्वराः)[^)]+?)?(?:\s*-\s*(\d+)/(\d+)\s*व्यत्यस्त-स्वराः)?\)$"
)
_PP_HEADER_QUAL_RE = re.compile(
  r"^पद-पाठः \(यान्त्रिकः(?:\s*-\s*(?!\s*\d+/\d+\s*व्यत्यस्त-स्वराः)([^)]+?))?(?:\s*-\s*(\d+)/(\d+)\s*व्यत्यस्त-स्वराः)?\)$"
)


def parse_padapatha_header(header: str) -> tuple[str | None, int, int | None]:
  """Return ``(shAkha_label_or_None, n_vyat, p_total_or_None)`` for a ``पद-पाठः (यान्त्रिकः...)`` header."""
  m = _PP_HEADER_QUAL_RE.match(header.strip())
  if not m:
    return None, 0, None
  qual = m.group(1).strip() if m.group(1) else None
  n_v = int(m.group(2)) if m.group(2) else 0
  p_t = int(m.group(3)) if m.group(3) else None
  return qual, n_v, p_t
_VP_SUMMARY_TAG_RE = re.compile(
  r"\s*\((?:स्वराः पूर्याः|यन्त्र-स्वरः|स्वराः व्यत्यस्ताः[^)]*|\d+/\d+\s*व्यत्यस्त-स्वराः)\)\s*"
)
_VP_VYAT_SUMMARY_RE = re.compile(r"\((\d+)/(\d+)\s*व्यत्यस्त-स्वराः\)")
_SUG_SPAN_RE = re.compile(r"\[\[([^|\]]+)\|([^\]]+)\]\]")
_COMB_AFTER_BOLD_RE = re.compile(
  r"\*\*([^\*\n]+)\*\*([\u0900-\u0903\u093a-\u093c\u093e-\u0957\u0962-\u0963\u1cd0-\u1cff]+)"
)
_TRAILING_SUG_IN_BOLD_RE = re.compile(r"^(.*)\[\[([^|\]]+)\|([^\]]+)\]\]$", re.S)
_PIECE_PAT = re.compile(
  r"\[\[([^|\]]+)\|([^\]]+)\]\]|[\u0900-\u0963\u0969\u0971-\u097f\u1cd0-\u1cff\u0951\u0952\-ऽ]+"
)


@dataclasses.dataclass(frozen=True)
class PadapathaItem:
  """One bullet entry from a ``पद-पाठः (यान्त्रिकः)`` block."""

  ar: str
  ref: str
  prov: str
  vyat: bool
  solid: bool


def has_us_accents(text: str) -> bool:
  """Return True if ``text`` contains Vedic US udātta (᳓) or svarita (᳙) marks."""
  return US_UDATTA in text or US_SVARITA in text


@functools.lru_cache(maxsize=65536)
def sanitize_us_accents(text: str) -> str:
  """Collapse duplicate adjacent Vedic accent marks without removing distinct ones or ᳵ/ᳶ yogavāhas."""
  return re.sub(r"[\u1cd0-\u1cf4\u1cf7-\u1cff\u0951\u0952]+", lambda m: "".join(dict.fromkeys(m.group(0))), text)


@functools.lru_cache(maxsize=65536)
def bare_devanagari(text: str) -> str:
  """Strip accents and non-Devanagari characters for strict bare-form equality checks (mapping ᳵ/ᳶ -> ः)."""
  norm = accent.strip_accents(text).replace("ᳵ", "ः").replace("ᳶ", "ः")
  return re.sub(r"[^\u0900-\u097f]", "", norm)


@functools.lru_cache(maxsize=65536)
def _syllables_with_marks_cached(text: str) -> tuple[tuple[tuple[str, str], ...], tuple[str, ...]]:
  clean = sanitize_us_accents(text).replace("-", "")
  lets = SCHEME.split_vyanjanas_and_svaras(clean)
  keys: list[tuple[str, str]] = []
  mks: list[str] = []
  onset = ""
  for lt in lets:
    if not lt:
      continue
    if lt[0] in DEVANAGARI_VOWELS:
      v0 = accent.strip_accents(lt)[0]
      vf = _VOWEL_FAMILY.get(v0, "a")
      mk = "S" if US_SVARITA in lt else ("U" if US_UDATTA in lt else "")
      c_norm = "".join(_STOP_NORM.get(c, c) for c in onset)
      c_norm = re.sub(r"(.)\1+", r"\1", c_norm)
      keys.append((c_norm, vf))
      mks.append(mk)
      onset = ""
    else:
      cons = re.sub(r"[^\u0915-\u0939]", "", lt)
      if cons:
        onset += cons
  return tuple(keys), tuple(mks)


def syllables_with_marks(text: str) -> tuple[list[tuple[str, str]], list[str]]:
  """Return normalized ``(onset, vowel_family)`` syllable keys and US accent marks (``'U'``/``'S'``/``''``)."""
  keys, mks = _syllables_with_marks_cached(text)
  return list(keys), list(mks)


def apply_marks_to_token(tok: str, new_marks: Sequence[str]) -> str:
  """Apply per-syllable US marks onto Devanagari ``tok`` preserving consonants/mātrās via ``SCHEME.join_strings``."""
  clean = sanitize_us_accents(tok)
  # Protect virāma + independent-vowel hiatus (e.g. `र्ऋ` in नाभिर्ऋतस्य) from being coalesced into a matra by
  # SCHEME.join_strings, via a ZWNJ sentinel that is stripped again below.
  clean = re.sub(r"्(?=[अआइईउऊऋॠऌॡएऐओऔ])", "्\u200c", clean)
  lets = SCHEME.split_vyanjanas_and_svaras(clean)
  out: list[str] = []
  si = 0
  for lt in lets:
    if not lt:
      continue
    if lt[0] in DEVANAGARI_VOWELS and si < len(new_marks):
      base = re.sub(r"[\u1cd0-\u1cf4\u1cf7-\u1cff\u0951\u0952]", "", lt)
      mk = new_marks[si]
      u_char = US_UDATTA if mk == "U" else (US_SVARITA if mk == "S" else "")
      out.append(base + u_char)
      si += 1
    else:
      out.append(lt)
  if si != len(new_marks):
    raise ValueError(f"Syllable count mismatch for {tok!r}: {si} != {len(new_marks)}")
  # Must rejoin separated consonant+vowel elements via SCHEME.join_strings, never "".join(out).
  res = SCHEME.join_strings(out).replace("\u200c", "") if "\u200c" not in tok else SCHEME.join_strings(out)
  if bare_devanagari(res) != bare_devanagari(tok):
    raise ValueError(f"Bare Devanagari drifted for {tok!r} -> {res!r}")
  return res


@functools.lru_cache(maxsize=65536)
def is_solid_provenance(prov: str) -> bool:
  """Return True when a padapāṭha provenance note cites solid Vedic/Pāṇinian authority (not bare ``*MW*``)."""
  # Accept both canonical Devanagari abbreviation sign पा॰ (U+0970) and legacy पा\u0966 (U+0966).
  prov_n = prov.replace("पा\u0966", "पा॰")
  if any(
    c in prov_n
    for c in ("*TS*", "*RV*", "*TB*", "*AV*", "*VS-M*", "*VS-K*", "*VS*", "*KS*", "*MS*", "*ŚB*", "*SB-M*", "*SB-K*", "*TK*", "*Macdonell*", "*Lanman*")
  ):
    return True
  if any(
    r in prov_n
    for r in (
      "पा॰ २.४.",
      "पा॰ ३.१.",
      "पा॰ ३.२.",
      "पा॰ ३.३.",
      "पा॰ ३.४.",
      "पा॰ ४.१.",
      "पा॰ ४.२.",
      "पा॰ ४.३.",
      "पा॰ ४.४.",
      "पा॰ ५.१.",
      "पा॰ ५.२.",
      "पा॰ ५.३.",
      "पा॰ ५.४.",
      "पा॰ ६.१.१६",
      "पा॰ ६.१.१७",
      "पा॰ ६.१.१८",
      "पा॰ ६.१.१९",
      "पा॰ ६.१.२०",
      "पा॰ ६.१.२००",
      "पा॰ ६.१.२१",
      "पा॰ ६.१.२२",
      "पा॰ ६.२.",
      "पा॰ ६.४.",
      "पा॰ ८.१.२८",
      "पा॰ ८.१.१८",
      "पा॰ ८.१.३",
      "पा॰ ८.१.१९",
      "पा॰ ८.१.३०",
      "पा॰ ८.१.५९",
      "पा॰ ८.१.६३",
      "पा॰ ८.१.६५",
      "पा॰ ८.१.७०",
      "पा॰ ८.१.७१",
      "पा॰ ८.१.७२",
    )
  ):
    return True
  if "पा॰ ६.१.१५८" in prov_n and "अनाम्नातम्" not in prov_n:
    return True
  if ("पा॰ ८.१.६६" in prov_n or "पा॰ ८.१.३४" in prov_n) and any(
    x in prov_n for x in ("अनेकोदात्त", "अनुदात्त-दोषः", "यद्वृत्तान्नित्यम्", "हि च", "*TS*", "*RV*", "*TB*", "*TK*", "पा॰ ३.", "पा॰ ६.")
  ):
    return True
  return False


_TRAILING_PP_COMMENT_RE = re.compile(r"(?:\s*\+\+\+.*?\+\+\+)+\s*$")
INHERITED_PADAPATHA_NOTE_RE = re.compile(
  r"^\(Non-differing pada-s from the almost identical ([^)]+)\)\s*$",
  re.MULTILINE,
)


def get_inherited_padapatha_source(pp_body: str) -> str | None:
  """Return the referenced mantra ID if ``pp_body`` carries a ``(Non-differing pada-s from the almost identical <REF>)`` header."""
  m = INHERITED_PADAPATHA_NOTE_RE.search(pp_body)
  return m.group(1).strip() if m else None


def split_padapatha_line_comment(line: str) -> tuple[str, str]:
  """Split trailing ``+++(...)+++`` inline comments from a ``पद-पाठः`` bullet line."""
  m = _TRAILING_PP_COMMENT_RE.search(line)
  if not m:
    return line, ""
  return line[: m.start()].rstrip(), line[m.start() :]


def parse_padapatha_items(pp_body: str) -> list[PadapathaItem]:
  """Parse bullet lines of a ``पद-पाठः (यान्त्रिकः)`` block into structured items."""
  inh_src = get_inherited_padapatha_source(pp_body)
  items: list[PadapathaItem] = []
  for raw_line in pp_body.splitlines():
    if not raw_line.startswith("- "):
      continue
    line, _ = split_padapatha_line_comment(raw_line)
    m_arr = re.match(r"^-\s+(.*?)\s+→\s+\*\*(.*?)\*\*\s+\((.*)\)$", line)
    if m_arr:
      ar, ref, prov = m_arr.group(1).strip(), m_arr.group(2).strip(), m_arr.group(3).strip()
      items.append(PadapathaItem(ar=ar, ref=ref, prov=prov, vyat=True, solid=is_solid_provenance(prov) and ref != "?"))
    else:
      m_pl = re.match(r"^-\s+([^\s(]+)\s+\((.*)\)$", line)
      if m_pl:
        p, prov = m_pl.group(1).strip(), m_pl.group(2).strip()
        items.append(PadapathaItem(ar=p, ref=p, prov=prov, vyat=False, solid=is_solid_provenance(prov)))
      else:
        p = line[2:].split(" (")[0].strip()
        if inh_src:
          items.append(PadapathaItem(ar=p, ref=p, prov=f"from {inh_src}", vyat=False, solid=True))
        else:
          items.append(PadapathaItem(ar=p, ref=p, prov="", vyat=False, solid=False))
  return items


def format_padapatha_summary(
  n_vyat: int,
  p_total: int,
  *,
  shAkha_label: str | None = None,
) -> str:
  """Format the canonical ``<summary>`` title for ``पद-पाठः (यान्त्रिकः...)``."""
  prefix = f"पद-पाठः (यान्त्रिकः - {shAkha_label}" if shAkha_label else "पद-पाठः (यान्त्रिकः"
  if n_vyat > 0:
    return f"{prefix} - {n_vyat}/{p_total} व्यत्यस्त-स्वराः)"
  return f"{prefix})"


def format_filled_vp_summary(
  orig_summary: str,
  n_vyat: int,
  p_total: int,
  *,
  mula_has_accents: bool = True,
) -> str:
  """Format the ``<summary>`` title of a ``विश्वास-प्रस्तुतिः`` block after filling US accents from ``पद-पाठः``."""
  base = _VP_SUMMARY_TAG_RE.sub("", orig_summary).strip()
  base = re.sub(r"\s{2,}", " ", base) or "विश्वास-प्रस्तुतिः"
  if not mula_has_accents:
    return f"{base} (यन्त्र-स्वरः)"
  if n_vyat > 0 and p_total > 0:
    return f"{base} ({n_vyat}/{p_total} व्यत्यस्त-स्वराः)"
  return base


def format_suggested_vp_summary(
  orig_summary: str,
  n_vyat: int,
  p_total: int,
) -> str:
  """Format ``विश्वास-प्रस्तुतिः`` summary with the same ``(N/P व्यत्यस्त-स्वराः)`` appendix as ``पद-पाठः``."""
  return format_filled_vp_summary(orig_summary, n_vyat, p_total, mula_has_accents=True)


def _same_onset(c1: str, c2: str) -> bool:
  if c1 == c2:
    return True
  if not c1 or not c2:
    return False
  return c1[-1] == c2[-1] or (c1, c2) in _SAME_ONSET_PAIRS or (c1[-1], c2[-1]) in _SAME_ONSET_PAIRS


def _no_punct_between(vp_work: str, pc_a: dict, pc_b: dict) -> bool:
  """Return True when only spaces/newlines/editorial notes (not clause punctuation) separate two tokens."""
  gap = vp_work[pc_a["end"]:pc_b["start"]]
  gap_clean = re.sub(r"\+\+\+.*?\+\+\+", "", gap, flags=re.S)
  return not re.search(r"[,;।॥?!\|०-९\d]", gap_clean)


def unwrap_stale_suggestions(
  vp_body: str,
  items: Sequence[PadapathaItem],
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
) -> tuple[str, list[str]]:
  """Unwrap known bogus or ambiguous multi-occurrence suggestions before realignment."""
  logs: list[str] = []

  def _repl(m: re.Match[str]) -> str:
    o, n = m.group(1), m.group(2)
    if not has_us_accents(o + n) or bare_devanagari(o) != bare_devanagari(n):
      return m.group(0)
    ob = bare_devanagari(o)
    if o in extra_invalid_olds:
      still_vyat = any(it.vyat and bare_devanagari(it.ar) == ob and it.ref == n for it in items)
      if not still_vyat:
        logs.append(f"REMOVE_BOGUS_SUG: [[{o}|{n}]]")
        return o
    matching = [it for it in items if bare_devanagari(it.ar) == ob]
    if len(matching) > 1 and any(not it.vyat for it in matching):
      logs.append(f"UNWRAP_AMBIG_MULTI_FOR_REALIGN: [[{o}|{n}]]")
      return o
    return m.group(0)

  return _SUG_SPAN_RE.sub(_repl, vp_body), logs


def _extract_vp_pieces(vp_work: str) -> list[dict]:
  chars = list(vp_work)
  for m in re.finditer(r"\+\+\+.*?\+\+\+|\[\[(?:\?+|!+)\]\]", vp_work, re.S):
    for k in range(m.start(), m.end()):
      chars[k] = " "
  masked = "".join(chars)

  bold_spans = [(m.start(1), m.end(1)) for m in re.finditer(r"\*\*([^\*\n]+)\*\*", vp_work)]
  vp_pieces: list[dict] = []
  pending_yan: tuple[int, str] | None = None
  for m in _PIECE_PAT.finditer(masked):
    s, e = m.start(), m.end()
    if m.group(1) is not None:
      o, n, is_sug = m.group(1), m.group(2), True
    else:
      o, n, is_sug = m.group(0), m.group(0), False
    if not re.search(r"[\u0905-\u0939]", o):
      continue
    ks, old_mks = syllables_with_marks(o)
    _, new_mks = syllables_with_marks(n)
    if not ks:
      if not is_sug and o.endswith(("य्", "व्", "र्", "ल्")):
        cons = re.sub(r"[^\u0915-\u0939]", "", o)
        cons_stem = re.sub(r"[यवरल]$", "", cons)
        c_norm = re.sub(r"(.)\1+", r"\1", "".join(_STOP_NORM.get(c, c) for c in cons_stem))
        pending_yan = (e, c_norm)
      else:
        pending_yan = None
      continue
    if len(new_mks) != len(ks):
      pending_yan = None
      continue
    prev_yan_onset: str | None = None
    if (
      pending_yan is not None
      and ks[0][0] == ""
      and _no_punct_between(vp_work, {"end": pending_yan[0]}, {"start": s})
    ):
      prev_yan_onset = pending_yan[1]
    pending_yan = None
    avagraha_after: set[int] = set()
    let_si = 0
    for lt in SCHEME.split_vyanjanas_and_svaras(sanitize_us_accents(o)):
      if not lt:
        continue
      if lt[0] in DEVANAGARI_VOWELS:
        let_si += 1
      elif lt == "ऽ" and let_si > 0:
        avagraha_after.add(let_si - 1)
    prev_ends_semi = bool(
      vp_pieces
      and vp_pieces[-1]["ends_semi"]
      and ks[0][0] == ""
      and _no_punct_between(vp_work, vp_pieces[-1], {"start": s})
    )
    vp_pieces.append({
      "start": s,
      "end": e,
      "old": o,
      "new": n,
      "is_sug": is_sug,
      "bold": any(ba <= s and e <= bb for ba, bb in bold_spans),
      "keys": ks,
      "old_mks": old_mks,
      "new_mks": new_mks,
      "avagraha_after": avagraha_after,
      "ends_semi": o.endswith(("य्", "व्", "र्", "ल्")),
      "prev_yan_onset": prev_yan_onset,
      "prev_ends_semi": prev_ends_semi,
    })
  return vp_pieces


def _flatten_pp_syllables(items: Sequence[PadapathaItem]) -> tuple[list, list, list, list]:
  pp_keys, pp_meta, pp_refs, pp_ars = [], [], [], []
  for ii, it in enumerate(items):
    use_ref = it.ref if it.ref != "?" else it.ar
    ks_r, mks_r = syllables_with_marks(use_ref)
    _, mks_a = syllables_with_marks(it.ar)
    if len(mks_a) != len(ks_r):
      mks_a = [""] * len(ks_r)
    for si, (kv, mkr, mka) in enumerate(zip(ks_r, mks_r, mks_a)):
      pp_keys.append(kv)
      pp_meta.append((ii, si))
      pp_refs.append(mkr)
      pp_ars.append(mka)
  return pp_keys, pp_meta, pp_refs, pp_ars


def _refine_opcodes(ops: list[list], pp_keys: list, pp_meta: list, vp_keys: list) -> list[list]:
  # 1. Prevent deleted onsetless word (e.g. अति, अपि) from stealing identical vowel of next word.
  for idx in range(len(ops) - 2):
    op1, op2, op3 = ops[idx], ops[idx + 1], ops[idx + 2]
    if op1[0] == "equal" and op2[0] == "delete" and op3[0] == "equal":
      i1, i2, j1, j2 = op1[1:]
      d1, d2 = op2[1], op2[2]
      e1, _, ej1, _ = op3[1], op3[2], op3[3], op3[4]
      if i2 > i1 and d2 > d1 and e1 == d2:
        while (
          i2 > i1
          and d2 > d1
          and pp_keys[i2 - 1][0] == ""
          and pp_keys[i2 - 1] == pp_keys[d2 - 1]
          and pp_meta[d2 - 1][0] == pp_meta[d2][0]
        ):
          i2 -= 1
          d2 -= 1
          j2 -= 1
          e1 -= 1
          ej1 -= 1
        op1[2], op1[4] = i2, j2
        op2[1], op2[2], op2[3], op2[4] = i2, d2, j2, j2
        op3[1], op3[3] = e1, ej1

  # 2. Repair yaṇ sandhi emitted as insert(1), equal(k), delete(>=2).
  refined: list[list] = []
  idx = 0
  while idx < len(ops):
    if idx + 2 < len(ops):
      o1, o2, o3 = ops[idx], ops[idx + 1], ops[idx + 2]
      if (
        o1[0] == "insert"
        and o2[0] == "equal"
        and o3[0] == "delete"
        and (o1[4] - o1[3]) == 1
        and (o3[2] - o2[1]) >= (o2[2] - o2[1]) + 2
        and pp_keys[o3[2] - (o2[2] - o2[1]) : o3[2]] == vp_keys[o2[3] : o2[4]]
      ):
        eq_len = o2[2] - o2[1]
        mid_p = o3[2] - eq_len
        refined.append(["replace", o2[1], mid_p, o1[3], o1[4]])
        refined.append(["equal", mid_p, o3[2], o2[3], o2[4]])
        idx += 3
        continue
    refined.append(ops[idx])
    idx += 1

  # 3. Coalesce impossible `pp < vp` ops (`insert` or `replace` with `i2 - i1 < j2 - j1`) caused by
  #    `SequenceMatcher` jumping to a later repeated syllable/word (`लोकम्पृणाम्` #1 -> #2, lone `('व','a')`,
  #    or `ऋतवः + वै -> ऋतवो वा`), absorbing adjacent `equal` + `delete`/`replace` spans until `pp >= vp`.
  #    Prefer rightward merge (`short_pp + equal + delete/replace`) before leftward merge so an `insert + equal + delete`
  #    pair does not steal a preceding already-balanced `2->1` yaṇ merge.
  def _is_short_pp(op: list) -> bool:
    if op[0] == "insert" and ((op[1] == 0 and op[3] == 0) or (op[2] == len(pp_keys) and op[4] == len(vp_keys))):
      return False
    return op[0] in ("insert", "replace") and (op[2] - op[1]) < (op[4] - op[3])

  for allow_leftward in (False, True):
    changed = True
    while changed:
      changed = False
      merged: list[list] = []
      i = 0
      while i < len(refined):
        if (
          i + 2 < len(refined)
          and _is_short_pp(refined[i])
          and refined[i + 1][0] == "equal"
          and refined[i + 2][0] in ("delete", "replace", "insert")
          and (refined[i + 2][2] - refined[i][1]) <= 160
          and (refined[i + 2][4] - refined[i][3]) <= 160
        ):
          merged.append(["replace", refined[i][1], refined[i + 2][2], refined[i][3], refined[i + 2][4]])
          i += 3
          changed = True
        elif (
          allow_leftward
          and i + 2 < len(refined)
          and refined[i][0] in ("delete", "replace")
          and (refined[i][2] - refined[i][1]) > (refined[i][4] - refined[i][3])
          and refined[i + 1][0] == "equal"
          and _is_short_pp(refined[i + 2])
          and (refined[i + 2][2] - refined[i][1]) <= 160
          and (refined[i + 2][4] - refined[i][3]) <= 160
        ):
          merged.append(["replace", refined[i][1], refined[i + 2][2], refined[i][3], refined[i + 2][4]])
          i += 3
          changed = True
        elif i + 1 < len(refined) and _is_short_pp(refined[i]) and refined[i + 1][0] in ("delete", "replace", "insert"):
          merged.append(["replace", refined[i][1], refined[i + 1][2], refined[i][3], refined[i + 1][4]])
          i += 2
          changed = True
        elif allow_leftward and i + 1 < len(refined) and refined[i][0] in ("delete", "replace") and _is_short_pp(refined[i + 1]):
          merged.append(["replace", refined[i][1], refined[i + 1][2], refined[i][3], refined[i + 1][4]])
          i += 2
          changed = True
        elif (
          allow_leftward
          and i + 2 < len(refined)
          and refined[i][0] == "replace"
          and (refined[i][2] - refined[i][1]) >= 2
          and (refined[i][2] - refined[i][1]) == (refined[i][4] - refined[i][3])
          and refined[i + 1][0] == "equal"
          and (refined[i + 1][2] - refined[i + 1][1]) == 1
          and refined[i + 2][0] in ("delete", "replace", "insert")
          and (refined[i + 2][2] - refined[i + 2][1]) != (refined[i + 2][4] - refined[i + 2][3])
          and (refined[i + 2][2] - refined[i][1]) <= 160
          and (refined[i + 2][4] - refined[i][3]) <= 160
          and any(
            not _same_onset(pp_keys[refined[i][1] + o][0], vp_keys[refined[i][3] + o][0])
            for o in range(refined[i][2] - refined[i][1])
          )
        ):
          merged.append(["replace", refined[i][1], refined[i + 2][2], refined[i][3], refined[i + 2][4]])
          i += 3
          changed = True
        elif (
          allow_leftward
          and i + 2 < len(refined)
          and refined[i][0] in ("delete", "replace", "insert")
          and (refined[i][2] - refined[i][1]) != (refined[i][4] - refined[i][3])
          and refined[i + 1][0] == "equal"
          and (refined[i + 1][2] - refined[i + 1][1]) == 1
          and refined[i + 2][0] == "replace"
          and (refined[i + 2][2] - refined[i + 2][1]) == (refined[i + 2][4] - refined[i + 2][3])
          and (refined[i + 2][2] - refined[i][1]) <= 160
          and (refined[i + 2][4] - refined[i][3]) <= 160
          and (
            (
              (refined[i + 2][2] - refined[i + 2][1]) >= 2
              and any(
                not _same_onset(pp_keys[refined[i + 2][1] + o][0], vp_keys[refined[i + 2][3] + o][0])
                for o in range(refined[i + 2][2] - refined[i + 2][1])
              )
            )
            or (
              (refined[i + 2][2] - refined[i + 2][1]) == 1
              and refined[i][0] == "replace"
              and (refined[i][2] - refined[i][1]) == 2
              and (refined[i][4] - refined[i][3]) == 1
              and pp_keys[refined[i][1]][1] in ("ai", "au")
              and pp_keys[refined[i][1] + 1][0] == ""
              and vp_keys[refined[i + 1][3]][0] == ("य" if pp_keys[refined[i][1]][1] == "ai" else "व")
              and pp_keys[refined[i + 2][1]][0] == ""
              and vp_keys[refined[i + 2][3]][0] != ""
            )
          )
        ):
          merged.append(["replace", refined[i][1], refined[i + 2][2], refined[i][3], refined[i + 2][4]])
          i += 3
          changed = True
        else:
          merged.append(refined[i])
          i += 1
      refined = merged
  return refined


def _pp_member_starts(items: Sequence[PadapathaItem]) -> set[int]:
  starts: set[int] = set()
  idx = 0
  for it in items:
    use_ref = it.ref if it.ref != "?" else it.ar
    starts.add(idx)
    if "-" in use_ref:
      offset = 0
      for part in use_ref.split("-"):
        n_part = len(syllables_with_marks(part)[0])
        if n_part:
          starts.add(idx + offset)
          offset += n_part
    idx += len(syllables_with_marks(use_ref)[0])
  return starts


def _align_replace_span(
  vp_work: str,
  vp_pieces: Sequence[dict],
  pp_keys: list,
  pp_meta: list,
  vp_keys: list,
  vp_meta: list,
  member_starts: AbstractSet[int],
  i1: int,
  i2: int,
  j1: int,
  j2: int,
) -> tuple[dict[int, int], list[tuple[int, int, int]]] | None:
  """Align an arbitrary ``replace`` span ``(i1..i2, j1..j2)`` across chained sandhi/resyllabification."""
  memo: dict[tuple[int, int], tuple[int, list[tuple[str, tuple[int, ...]]]] | None] = {}

  def _solve(p: int, v: int) -> tuple[int, list[tuple[str, tuple[int, ...]]]] | None:
    if p == i2 and v == j2:
      return (0, [])
    state = (p, v)
    if state in memo:
      return memo[state]

    best: tuple[int, list[tuple[str, tuple[int, ...]]]] | None = None

    def _consider(score_delta: int, act: tuple[str, tuple[int, ...]], sub: tuple[int, list[tuple[str, tuple[int, ...]]]] | None) -> None:
      nonlocal best
      if sub is None:
        return
      cand = (score_delta + sub[0], [act] + sub[1])
      if best is None or cand[0] > best[0]:
        best = cand

    # 1. Leading 1->0 left-merge onto j1 - 1 (blocked when i1 - 1 ends in a coda consonant
    #    that resyllabifies onto vowel-initial i1 + i1+1 at j1, e.g. `-म् + आ᳓ + अ-` -> `-मा᳓-`).
    if (
      p == i1
      and v == j1
      and i1 > 0
      and j1 > 0
      and pp_keys[i1][0] == ""
      and (pp_meta[i1][1] == 0 or i1 in member_starts)
      and not ((i2 - i1) == 2 and (j2 - j1) == 1 and pp_keys[i1 + 1][0] == "" and vp_keys[j1][0] != "")
    ):
      ok_gap = True
      if j1 < len(vp_meta):
        pi_prev, pi_cur = vp_meta[j1 - 1][0], vp_meta[j1][0]
        ok_gap = pi_prev == pi_cur or _no_punct_between(vp_work, vp_pieces[pi_prev], vp_pieces[pi_cur])
      if ok_gap:
        _consider(3, ("merge", (i1 - 1, i1, j1 - 1)), _solve(p + 1, v))
        if i1 + 1 < i2 and pp_keys[i1 + 1][0] == "" and (pp_meta[i1 + 1][1] == 0 or (i1 + 1) in member_starts):
          # Leading 2->0 left-merge onto j1 - 1 (e.g. `यज्ञस्य + आ + ऋछेत् -> यज्ञस्यार्छेत्`).
          _consider(3, ("merge", (i1 - 1, i1, i1 + 1, j1 - 1)), _solve(p + 2, v))

    # 2. Trailing 1->0 right-merge of i2 - 1 with i2 onto j2.
    if p == i2 - 1 and v == j2 and j2 < len(vp_meta) and i2 < len(pp_keys):
      next_prev_yan = vp_pieces[vp_meta[j2][0]].get("prev_yan_onset") if vp_meta[j2][1] == 0 else None
      if (
        next_prev_yan is not None
        and pp_keys[p][1] in ("i", "u", "r", "l")
        and pp_keys[i2][0] == ""
        and _same_onset(pp_keys[p][0], next_prev_yan)
      ):
        _consider(3, ("merge", (p, i2, j2)), _solve(i2, j2))
      elif pp_keys[p][0] == "" and pp_keys[i2][0] == "" and _same_onset(pp_keys[p][0], vp_keys[j2][0]):
        _consider(3, ("merge", (p, i2, j2)), _solve(i2, j2))

    # 3. 1->1 syllable correspondence (same onset or consonant-final resyllabification).
    if p < i2 and v < j2:
      same_on = _same_onset(pp_keys[p][0], vp_keys[v][0])
      resyl_ok = (
        v > 0
        and vp_meta[v - 1][0] == vp_meta[v][0]
        and vp_keys[v][0] != ""
        and (
          (
            (pp_meta[p][1] == 0 or p in member_starts)
            and (
              (pp_keys[p][0] == "" and (pp_keys[p][1] == vp_keys[v][1] or (pp_keys[p][1] == "a" and vp_keys[v][1] in ("o", "e"))))
              or (pp_keys[p][0] != "" and vp_keys[v][0].endswith(pp_keys[p][0]) and (pp_keys[p][1] == vp_keys[v][1] or (pp_keys[p][1] == "a" and vp_keys[v][1] in ("o", "e"))))
            )
          )
          or (p > 0 and pp_keys[p - 1][1] == "r" and vp_keys[v][0] == "र" + pp_keys[p][0] and pp_keys[p][1] == vp_keys[v][1])
          or (p in member_starts and (pp_keys[p][0], vp_keys[v][0]) in _COMPOUND_STOP_VOICE_PAIRS and pp_keys[p][1] == vp_keys[v][1])
        )
      )
      if same_on or resyl_ok:
        sc = 4 if pp_keys[p] == vp_keys[v] else (3 if pp_keys[p][1] == vp_keys[v][1] else 2)
        _consider(sc, ("map", (p, v)), _solve(p + 1, v + 1))

    # 4. 2->1 sandhi coalescence (vowel sandhi, abhinihita, yaṇ, ŚB `नु+वै->न्वै/न्वा`, or resyllabified merge).
    if p + 1 < i2 and v < j2 and (
      pp_keys[p + 1][0] == ""
      or (pp_keys[p] == ("न", "u") and pp_keys[p + 1][0] == "व" and vp_keys[v][0] == "नव")
    ):
      nu_vai_merge = pp_keys[p] == ("न", "u") and pp_keys[p + 1][0] == "व" and vp_keys[v][0] == "नव"
      same_on = (_same_onset(pp_keys[p][0], vp_keys[v][0]) and pp_keys[p][1] not in ("ai", "au")) or nu_vai_merge
      yan_ok = (
        pp_keys[p][1] in ("i", "u", "r", "l")
        and (
          pp_keys[p][0] in vp_keys[v][0]
          or _same_onset(pp_keys[p][0], re.sub(r"[यवरल]+$", "", vp_keys[v][0]))
        )
        and any(sv in vp_keys[v][0] for sv in ("य", "व", "र", "ल"))
      )
      resyl_merge = (
        pp_keys[p][0] == ""
        and (pp_meta[p][1] == 0 or p in member_starts)
        and v > 0
        and vp_meta[v - 1][0] == vp_meta[v][0]
        and vp_keys[v][0] != ""
      )
      prev_yan = vp_pieces[vp_meta[v][0]].get("prev_yan_onset") if vp_meta[v][1] == 0 else None
      spaced_yan = (
        prev_yan is not None
        and pp_keys[p][1] in ("i", "u", "r", "l")
        and _same_onset(pp_keys[p][0], prev_yan)
      )
      if same_on or yan_ok or resyl_merge or spaced_yan:
        sc_m = 4 if (same_on or yan_ok or spaced_yan) else 3
        _consider(sc_m, ("merge", (p, p + 1, v)), _solve(p + 2, v + 1))

    # 5. 3->1 double coalescence:
    #    (a) yaṇ (i/u/r/l) + vowel + vowel -> 1 syllable (`अभि + आ + इहि -> अभ्येहि`, `वि + आ + अहरन् -> व्याहरन्`)
    #    (b) vowel + vowel + vowel (e.g. `न + आ + अश्नीयात् -> नाश्नीयात्`)
    if (
      p + 2 < i2
      and v < j2
      and pp_keys[p + 1][0] == ""
      and pp_keys[p + 2][0] == ""
      and (
        (
          pp_keys[p][1] in ("i", "u", "r", "l")
          and (
            pp_keys[p][0] in vp_keys[v][0]
            or _same_onset(pp_keys[p][0], re.sub(r"[यवरल]+$", "", vp_keys[v][0]))
          )
          and any(sv in vp_keys[v][0] for sv in ("य", "व", "र", "ल"))
        )
        or (
          pp_keys[p][1] == "a"
          and _same_onset(pp_keys[p][0], vp_keys[v][0])
          and pp_keys[p + 1][1] == "a"
          and (
            pp_keys[p + 2][1] == "a"
            or (pp_keys[p + 2][1] in ("i", "e", "ai") and vp_keys[v][1] in ("e", "ai"))
            or (pp_keys[p + 2][1] in ("u", "o", "au") and vp_keys[v][1] in ("o", "au"))
            or (pp_keys[p + 2][1] == "r" and vp_keys[v][1] in ("a", "r"))
          )
        )
      )
    ):
      _consider(4, ("merge", (p, p + 1, p + 2, v)), _solve(p + 3, v + 1))

    memo[state] = best
    return best

  ans = _solve(i1, j1)
  if ans is None:
    return None
  local_map: dict[int, int] = {}
  local_merges: list[tuple[int, int, int]] = []
  for kind, payload in ans[1]:
    if kind == "map":
      local_map[payload[0]] = payload[1]
    else:
      local_merges.append(payload)
  return local_map, local_merges


def _map_pp_to_vp_syllables(
  vp_work: str,
  vp_pieces: Sequence[dict],
  pp_keys: list,
  pp_meta: list,
  vp_keys: list,
  vp_meta: list,
  member_starts: AbstractSet[int] = frozenset(),
) -> list[list[tuple[int, ...]]]:
  sm = difflib.SequenceMatcher(None, pp_keys, vp_keys, autojunk=False)
  ops = _refine_opcodes([list(op) for op in sm.get_opcodes()], pp_keys, pp_meta, vp_keys)

  pp_to_vp: dict[int, int] = {}
  merged_pp_pairs: list[tuple[int, int, int]] = []
  for tag, i1, i2, j1, j2 in ops:
    if tag == "equal":
      for o in range(i2 - i1):
        pp_to_vp[i1 + o] = j1 + o
    elif tag == "replace":
      before_cnt = len(pp_to_vp) + len(merged_pp_pairs)
      if (i2 - i1) == (j2 - j1):
        for o in range(i2 - i1):
          p_idx, v_idx = i1 + o, j1 + o
          resyl_ok = (
            pp_keys[p_idx][1] == vp_keys[v_idx][1]
            and v_idx > 0
            and vp_meta[v_idx - 1][0] == vp_meta[v_idx][0]
            and vp_keys[v_idx][0] != ""
            and (
              ((pp_meta[p_idx][1] == 0 or p_idx in member_starts) and (pp_keys[p_idx][0] == "" or vp_keys[v_idx][0].endswith(pp_keys[p_idx][0])))
              or (p_idx > 0 and pp_keys[p_idx - 1][1] == "r" and vp_keys[v_idx][0] == "र" + pp_keys[p_idx][0])
              or (p_idx in member_starts and (pp_keys[p_idx][0], vp_keys[v_idx][0]) in _COMPOUND_STOP_VOICE_PAIRS)
            )
          )
          if _same_onset(pp_keys[p_idx][0], vp_keys[v_idx][0]) or resyl_ok:
            pp_to_vp[p_idx] = v_idx
      elif (
        (i2 - i1) == 3
        and (j2 - j1) == 1
        and i1 > 0
        and j1 > 0
        and pp_keys[i1][0] == ""
        and (pp_meta[i1][1] == 0 or i1 in member_starts)
        and pp_keys[i1 + 2][0] == ""
        and _same_onset(pp_keys[i1 + 1][0], vp_keys[j1][0])
      ):
        merged_pp_pairs.append((i1 - 1, i1, j1 - 1))
        if (
          pp_keys[i1 + 1][1] in ("e", "o")
          and vp_keys[j1][1] == "a"
          and j1 + 1 < len(vp_keys)
          and vp_keys[j1 + 1][0] == ""
          and i1 + 3 < len(pp_keys)
          and pp_keys[i1 + 3][0] == ""
        ):
          pp_to_vp[i1 + 1] = j1
          merged_pp_pairs.append((i1 + 2, i1 + 3, j1 + 1))
        else:
          merged_pp_pairs.append((i1 + 1, i1 + 2, j1))
      elif (i2 - i1) == 2 and (j2 - j1) == 1:
        next_prev_yan = (
          vp_pieces[vp_meta[j1 + 1][0]].get("prev_yan_onset")
          if j1 + 1 < len(vp_meta) and vp_meta[j1 + 1][1] == 0
          else None
        )
        if (
          next_prev_yan is not None
          and i1 + 2 < len(pp_keys)
          and _same_onset(pp_keys[i1][0], vp_keys[j1][0])
          and pp_keys[i1 + 1][1] in ("i", "u", "r", "l")
          and pp_keys[i1 + 2][0] == ""
          and _same_onset(pp_keys[i1 + 1][0], next_prev_yan)
        ):
          # e.g. ब्राह्मणेभ्यो + ह्य् अनुज्ञानम् where भ्यः->भ्यो + हि got grouped as 2->1
          pp_to_vp[i1] = j1
          merged_pp_pairs.append((i1 + 1, i1 + 2, j1 + 1))
        elif pp_keys[i1 + 1][0] != "":
          if pp_keys[i1] == ("न", "u") and pp_keys[i1 + 1][0] == "व" and vp_keys[j1][0] == "नव":
            merged_pp_pairs.append((i1, i1 + 1, j1))
          elif pp_keys[i1][0] == "" and _same_onset(pp_keys[i1 + 1][0], vp_keys[j1][0]):
            pp_to_vp[i1 + 1] = j1
            if i1 > 0 and j1 > 0 and (pp_meta[i1][1] == 0 or i1 in member_starts):
              pi_prev, pi_cur = vp_meta[j1 - 1][0], vp_meta[j1][0]
              if pi_prev == pi_cur or _no_punct_between(vp_work, vp_pieces[pi_prev], vp_pieces[pi_cur]):
                merged_pp_pairs.append((i1 - 1, i1, j1 - 1))
          elif _same_onset(pp_keys[i1][0], vp_keys[j1][0]):
            pp_to_vp[i1] = j1
        elif (
          pp_keys[i1][1] in ("e", "o")
          and vp_keys[j1][1] == "a"
          and _same_onset(pp_keys[i1][0], vp_keys[j1][0])
          and j1 + 1 < len(vp_keys)
          and vp_keys[j1 + 1][0] == ""
        ):
          pp_to_vp[i1] = j1
          if i1 + 2 < len(pp_keys) and pp_keys[i1 + 2][0] == "":
            merged_pp_pairs.append((i1 + 1, i1 + 2, j1 + 1))
        elif pp_keys[i1 + 1][0] == "" and (
          _same_onset(pp_keys[i1][0], vp_keys[j1][0])
          or (
            pp_keys[i1][1] in ("i", "u", "r")
            and (
              pp_keys[i1][0] in vp_keys[j1][0]
              or _same_onset(pp_keys[i1][0], re.sub(r"[यवरल]+$", "", vp_keys[j1][0]))
            )
            and any(sv in vp_keys[j1][0] for sv in ("य", "व", "र"))
          )
        ):
          merged_pp_pairs.append((i1, i1 + 1, j1))
      elif (i2 - i1) == 3 and (j2 - j1) == 2:
        if (
          _same_onset(pp_keys[i1][0], vp_keys[j1][0])
          and pp_keys[i1 + 2][0] == ""
          and _same_onset(pp_keys[i1 + 1][0], vp_keys[j1 + 1][0])
        ):
          # e.g. शेषे + आ᳓ + इ(हि) -> शेष ए᳓(हि)
          pp_to_vp[i1] = j1
          merged_pp_pairs.append((i1 + 1, i1 + 2, j1 + 1))
        elif (
          pp_keys[i1 + 1][0] == ""
          and _same_onset(pp_keys[i1][0], vp_keys[j1][0])
          and _same_onset(pp_keys[i1 + 2][0], vp_keys[j1 + 1][0])
        ):
          # e.g. प्र᳓-उक्तः -> प्रो᳓क्तो
          merged_pp_pairs.append((i1, i1 + 1, j1))
          pp_to_vp[i1 + 2] = j1 + 1
      if len(pp_to_vp) + len(merged_pp_pairs) == before_cnt:
        aligned = _align_replace_span(
          vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2
        )
        if aligned is not None:
          pp_to_vp.update(aligned[0])
          merged_pp_pairs.extend(aligned[1])
    elif tag == "delete":
      if (i2 - i1) == 1:
        next_is_av = j1 < len(vp_meta) and vp_pieces[vp_meta[j1][0]]["old"].startswith("ऽ")
        prev_yan = (
          vp_pieces[vp_meta[j1][0]].get("prev_yan_onset")
          if j1 < len(vp_meta) and vp_meta[j1][1] == 0
          else None
        )
        can_spaced_yan = (
          prev_yan is not None
          and i1 + 1 < len(pp_keys)
          and pp_keys[i1][1] in ("i", "u", "r", "l")
          and pp_keys[i1 + 1][0] == ""
          and _same_onset(pp_keys[i1][0], prev_yan)
        )
        can_ends_semi_yan = (
          j1 > 0
          and j1 < len(vp_meta)
          and vp_meta[j1][1] == 0
          and vp_pieces[vp_meta[j1 - 1][0]]["ends_semi"]
          and _no_punct_between(vp_work, vp_pieces[vp_meta[j1 - 1][0]], vp_pieces[vp_meta[j1][0]])
          and i1 + 1 < len(pp_keys)
          and pp_keys[i1][1] in ("i", "u", "r", "l")
          and pp_keys[i1 + 1][0] == ""
          and vp_keys[j1][0] == ""
        )
        can_right = (
          j1 < len(vp_keys)
          and i1 + 1 < len(pp_keys)
          and pp_keys[i1][0] == ""
          and pp_keys[i1 + 1][0] == ""
          and _same_onset(pp_keys[i1][0], vp_keys[j1][0])
        )
        can_left = j1 > 0 and (pp_meta[i1][1] == 0 or i1 in member_starts) and pp_keys[i1][0] == ""
        if can_left and j1 < len(vp_meta):
          pi_l, pi_r = vp_meta[j1 - 1][0], vp_meta[j1][0]
          if pi_l != pi_r and not _no_punct_between(vp_work, vp_pieces[pi_l], vp_pieces[pi_r]):
            can_left = False
        across_vp_space = j1 > 0 and j1 < len(vp_meta) and vp_meta[j1 - 1][0] != vp_meta[j1][0]
        if can_spaced_yan or can_ends_semi_yan:
          merged_pp_pairs.append((i1, i1 + 1, j1))
        elif next_is_av and can_left:
          merged_pp_pairs.append((i1 - 1, i1, j1 - 1))
        elif can_right and (across_vp_space or not can_left):
          merged_pp_pairs.append((i1, i1 + 1, j1))
        elif can_left:
          merged_pp_pairs.append((i1 - 1, i1, j1 - 1))
        elif can_right:
          merged_pp_pairs.append((i1, i1 + 1, j1))
      elif (i2 - i1) >= 2:
        can_right_tail = (
          j1 < len(vp_keys)
          and i2 < len(pp_keys)
          and pp_keys[i2 - 1][0] == ""
          and pp_keys[i2][0] == ""
          and _same_onset(pp_keys[i2 - 1][0], vp_keys[j1][0])
        )
        all_del_vowel_starts = all(
          pp_keys[k][0] == "" and (pp_meta[k][1] == 0 or k in member_starts) for k in range(i1, i2)
        )
        did_multi_left = False
        if not can_right_tail and all_del_vowel_starts and i1 > 0 and j1 > 0:
          prev_pi, prev_vsi = vp_meta[j1 - 1]
          same_piece = j1 < len(vp_meta) and vp_meta[j1][0] == prev_pi
          prev_has_av = prev_vsi in vp_pieces[prev_pi]["avagraha_after"]
          next_is_av = (
            j1 < len(vp_meta)
            and vp_pieces[vp_meta[j1][0]]["old"].startswith("ऽ")
            and _no_punct_between(vp_work, vp_pieces[prev_pi], vp_pieces[vp_meta[j1][0]])
          )
          if same_piece or prev_has_av or next_is_av:
            merged_pp_pairs.append(tuple(range(i1 - 1, i2)) + (j1 - 1,))
            did_multi_left = True
        if not did_multi_left:
          if pp_keys[i1][0] == "" and (pp_meta[i1][1] == 0 or i1 in member_starts) and i1 > 0 and j1 > 0:
            if vp_pieces[vp_meta[j1 - 1][0]]["ends_semi"]:
              merged_pp_pairs.append((i1 - 1, i1, j1 - 1))
          if can_right_tail:
            merged_pp_pairs.append((i2 - 1, i2, j1))

  pc_syl_sources = [[[] for _ in pc["keys"]] for pc in vp_pieces]
  merged_at_vs: set[int] = set()
  for tup in merged_pp_pairs:
    *srcs_p, vs = tup
    if all(0 <= s < len(pp_meta) for s in srcs_p) and 0 <= vs < len(vp_meta):
      pi, vsi = vp_meta[vs]
      merged_at_vs.add(vs)
      pc_syl_sources[pi][vsi].append(tuple(srcs_p))
  for pp_si, vs in pp_to_vp.items():
    if vs in merged_at_vs:
      continue
    pi, vsi = vp_meta[vs]
    pc_syl_sources[pi][vsi].append((pp_si,))

  if (
    any(not srcs for pc_s in pc_syl_sources for srcs in pc_s)
    and len(pp_keys) <= 250
    and len(vp_keys) <= 250
  ):
    full_aligned = _align_replace_span(
      vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, 0, len(pp_keys), 0, len(vp_keys)
    )
    if full_aligned is not None:
      pc_syl_sources = [[[] for _ in pc["keys"]] for pc in vp_pieces]
      merged_at_vs = set()
      for tup in full_aligned[1]:
        *srcs_p, vs = tup
        pi, vsi = vp_meta[vs]
        merged_at_vs.add(vs)
        pc_syl_sources[pi][vsi].append(tuple(srcs_p))
      for pp_si, vs in full_aligned[0].items():
        if vs not in merged_at_vs:
          pi, vsi = vp_meta[vs]
          pc_syl_sources[pi][vsi].append((pp_si,))
  return pc_syl_sources


def _merged_valid_marks(
  pp_refs: list[str],
  pp_keys: list[tuple[str, str]],
  pc: dict,
  vsi: int,
  s1: int,
  s2: int,
  next_starts_av: bool,
  *,
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
  is_pAdAdi_s2: bool = True,
  extra_prev: Sequence[int] = (),
) -> tuple[set[str], str]:
  """Compute valid Pāṇini 8.2.4-8.2.6 sandhi accents ``(valid_marks, preferred_mark)`` for ``s1 + s2`` (or ``extra_prev + s1 + s2``)."""
  r1, r2 = pp_refs[s1], pp_refs[s2]
  if extra_prev:
    acc_mk = pp_refs[extra_prev[0]]
    acc_v = pp_keys[extra_prev[0]][1]
    has_semi = any(sv in pc["keys"][vsi][0] for sv in ("य", "व", "र", "ल")) or (
      vsi == 0 and (pc.get("prev_yan_onset") is not None or pc.get("prev_ends_semi", False))
    )
    for sn in (*extra_prev[1:], s1):
      rn = pp_refs[sn]
      if acc_mk == "U" and rn == "" and acc_v in ("i", "u", "r", "l") and pp_keys[sn][0] == "" and has_semi:
        acc_mk = "S"
      elif "U" in (acc_mk, rn):
        acc_mk = "U"
      elif "S" in (acc_mk, rn):
        acc_mk = "S"
      else:
        acc_mk = ""
      acc_v = pp_keys[sn][1]
    r1 = acc_mk
  is_av_b = (vsi in pc["avagraha_after"]) or (vsi == len(pc["keys"]) - 1 and next_starts_av)
  is_abhinihita = (
    is_av_b
    and pc["keys"][vsi][1] in ("e", "o")
    and pp_keys[s2][0] == ""
    and pp_keys[s2][1] == "a"
  )
  is_yan_merge = (
    pp_keys[s1][1] in ("i", "u", "r", "l")
    and pp_keys[s2][0] == ""
    and (
      (
        len(pc["keys"][vsi][0]) > len(pp_keys[s1][0])
        and any(sv in pc["keys"][vsi][0] for sv in ("य", "व", "र", "ल"))
      )
      or (vsi == 0 and (pc.get("prev_yan_onset") is not None or pc.get("prev_ends_semi", False)))
    )
  )
  if r1 == "U" and r2 == "" and is_yan_merge:
    return {"S"}, "S"
  if r1 == "U" and r2 == "" and is_abhinihita:
    return {"S", "U"}, "S"
  if allow_8_2_6_ekadesha_svarita and r1 == "U" and r2 == "" and is_pAdAdi_s2 and pp_keys[s2][0] == "":
    return {"S", "U"}, ("S" if prefer_8_2_6_svarita else "U")
  if allow_8_2_6_ekadesha_svarita and is_abhinihita and r1 == "" and r2 == "U":
    return {"S", "U"}, ("S" if prefer_8_2_6_svarita else "U")
  if "U" in (r1, r2):
    return ({"U", "S"} if (r2 == "" and is_yan_merge) else {"U"}), "U"
  if "S" in (r1, r2):
    return {"S"}, "S"
  return {""}, ""


def _skip_elided_avagraha_lead(pc: dict, it: PadapathaItem, si: int, vsi: int = 0) -> bool:
  old = pc["old"]
  if not (vsi == 0 and old.startswith("ऽ") and si == 0):
    return False
  # `ऽ` before an independent vowel (`ऽआसीत्`, `ऽअतः`, `ऽउग्रः`) is a hiatus marker, NOT an elided `अ`.
  if len(old) > 1 and old[1] in DEVANAGARI_VOWELS:
    return False
  return True


def _reconcile_plain_piece(
  pc: dict,
  syl_sources: list[list[tuple[int, ...]]],
  items: Sequence[PadapathaItem],
  pp_keys: list,
  pp_meta: list,
  pp_refs: list[str],
  pp_ars: list[str],
  next_starts_av: bool,
  *,
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
) -> tuple[int, int, str, str, bool, str, str] | None:
  cur_mks = pc["old_mks"]
  target_mks = list(cur_mks)
  reasons: list[str] = []

  mapped_items = {pp_meta[psi][0] for srcs in syl_sources if srcs for psi in srcs[0]}
  single_item_full = False
  if len(mapped_items) == 1 and all(srcs for srcs in syl_sources):
    only_ii = next(iter(mapped_items))
    expected_n = len(syllables_with_marks(items[only_ii].ref)[0])
    if sum(len(srcs[0]) for srcs in syl_sources) == expected_n:
      single_item_full = True

  for vsi, srcs in enumerate(syl_sources):
    if not srcs:
      continue
    vp_mk = cur_mks[vsi]
    src = srcs[0]
    if len(src) == 1:
      pp_si = src[0]
      ii, si = pp_meta[pp_si]
      it = items[ii]
      if _skip_elided_avagraha_lead(pc, it, si, vsi):
        continue
      if not (it.solid and (it.vyat or single_item_full or len(syl_sources) == len(syllables_with_marks(it.ref)[0]))):
        continue
      ref_mk, ar_mk = pp_refs[pp_si], pp_ars[pp_si]
      if vp_mk == ref_mk or (vp_mk == "S" and ref_mk == "U"):
        continue
      if not it.vyat:
        if ar_mk != ref_mk or (not pc["old"].startswith("ऽ") and not single_item_full and len(pc["keys"]) != len(syllables_with_marks(it.ref)[0])):
          continue
      target_mks[vsi] = ref_mk
      reasons.append(f"{it.ar}->{it.ref} ({it.prov})")
    elif len(src) >= 2:
      s1, s2 = src[-2], src[-1]
      _, si2 = pp_meta[s2]
      its = [items[pp_meta[sx][0]] for sx in src]
      item_ids = {pp_meta[sx][0] for sx in src}
      intra_ok = (
        single_item_full
        and len(item_ids) == 1
        and its[0].solid
        and all(pp_refs[sx] == pp_ars[sx] for sx in src)
      )
      if not (intra_ok or any(it.vyat and it.solid for it in its)):
        continue
      if not all(it.solid or not it.vyat for it in its):
        continue
      valid_mks, pref_mk = _merged_valid_marks(
        pp_refs,
        pp_keys,
        pc,
        vsi,
        s1,
        s2,
        next_starts_av,
        allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
        prefer_8_2_6_svarita=prefer_8_2_6_svarita,
        is_pAdAdi_s2=(si2 == 0),
        extra_prev=src[:-2],
      )
      if vp_mk not in valid_mks:
        target_mks[vsi] = pref_mk
        vyat_it = next((it for it in its if it.vyat), its[-1])
        reasons.append(f"MERGE({vyat_it.ar}->{vyat_it.ref})")

  if target_mks != cur_mks:
    new_tok = apply_marks_to_token(pc["old"], target_mks)
    if new_tok != pc["old"]:
      return (pc["start"], pc["end"], pc["old"], f"[[{pc['old']}|{new_tok}]]", pc["bold"], "ADD", "; ".join(dict.fromkeys(reasons)))
  return None


def _validate_existing_sug_piece(
  pc: dict,
  syl_sources: list[list[tuple[int, ...]]],
  items: Sequence[PadapathaItem],
  pp_keys: list,
  pp_meta: list,
  pp_refs: list[str],
  next_starts_av: bool,
  *,
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
) -> tuple[int, int, str, str, bool, str, str] | None:
  new_mks = pc["new_mks"]
  repaired_mks = list(new_mks)
  reasons: list[str] = []

  for vsi, srcs in enumerate(syl_sources):
    if not srcs:
      continue
    nmk = new_mks[vsi]
    src = srcs[0]
    if len(src) == 1:
      pp_si = src[0]
      ii, si = pp_meta[pp_si]
      it = items[ii]
      if it.ref == "?" or _skip_elided_avagraha_lead(pc, it, si, vsi) or not it.solid:
        continue
      ref_mk = pp_refs[pp_si]
      valid_mks = {ref_mk} | ({"S"} if ref_mk == "U" else set())
      if nmk not in valid_mks:
        repaired_mks[vsi] = ref_mk
        reasons.append(f"REVAL({it.ar}->{it.ref})")
    elif len(src) >= 2:
      s1, s2 = src[-2], src[-1]
      _, si2 = pp_meta[s2]
      its = [items[pp_meta[sx][0]] for sx in src]
      if any(it.ref == "?" for it in its):
        continue
      if not all(it.solid or not it.vyat for it in its):
        continue
      valid_mks, pref_mk = _merged_valid_marks(
        pp_refs,
        pp_keys,
        pc,
        vsi,
        s1,
        s2,
        next_starts_av,
        allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
        prefer_8_2_6_svarita=prefer_8_2_6_svarita,
        is_pAdAdi_s2=(si2 == 0),
        extra_prev=src[:-2],
      )
      if nmk not in valid_mks:
        repaired_mks[vsi] = pref_mk
        reasons.append(f"REVAL_MERGE({'+'.join(f'{it.ar}->{it.ref}' for it in its)})")

  if repaired_mks != new_mks:
    fixed_new = apply_marks_to_token(pc["old"], repaired_mks)
    old_span = f"[[{pc['old']}|{pc['new']}]]"
    rsn = "; ".join(dict.fromkeys(reasons))
    if fixed_new == pc["old"]:
      return (pc["start"], pc["end"], old_span, pc["old"], pc["bold"], "UNWRAP", rsn)
    return (pc["start"], pc["end"], old_span, f"[[{pc['old']}|{fixed_new}]]", pc["bold"], "UPDATE", rsn)
  return None


def normalize_vp_bolding_splits(vp_text: str) -> tuple[str, list[str]]:
  """Repair closing bold ``**`` split before combining/accent marks (e.g. ``**मा**᳓`` or ``**[[मा|मा᳓]]**᳓``)."""
  logs: list[str] = []

  def _repl(m: re.Match[str]) -> str:
    inner, trailing = m.group(1), m.group(2)
    m_sug = _TRAILING_SUG_IN_BOLD_RE.match(inner)
    if m_sug:
      prefix, old_tok, new_tok = m_sug.group(1), m_sug.group(2), m_sug.group(3)
      merged_old = sanitize_us_accents(old_tok + trailing)
      if merged_old == sanitize_us_accents(new_tok):
        rep = f"**{prefix}{merged_old}**"
      else:
        rep = f"**{prefix}[[{merged_old}|{new_tok}]]**"
      logs.append(f"FIX_BOLD_SUG_SPLIT: {m.group(0)} -> {rep}")
      return rep
    rep = f"**{inner}{trailing}**"
    logs.append(f"FIX_BOLD_COMB_SPLIT: {m.group(0)} -> {rep}")
    return rep

  return _COMB_AFTER_BOLD_RE.sub(_repl, vp_text), logs


def reconcile_vp_suggestions(
  vp_body: str,
  items: Sequence[PadapathaItem],
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
) -> tuple[str, list[str]]:
  """Align ``विश्वास-प्रस्तुतिः`` against ``पद-पाठः (यान्त्रिकः)`` and add, unwrap, or update ``[[OLD|NEW]]`` spans."""
  logs: list[str] = []
  vp_work, bold_logs = normalize_vp_bolding_splits(vp_body)
  logs.extend(bold_logs)
  vp_work, unwrap_logs = unwrap_stale_suggestions(vp_work, items, extra_invalid_olds=extra_invalid_olds)
  logs.extend(unwrap_logs)

  vp_pieces = _extract_vp_pieces(vp_work)
  if not vp_pieces or not items:
    return vp_work, logs

  pp_keys, pp_meta, pp_refs, pp_ars = _flatten_pp_syllables(items)
  vp_keys = [kv for pc in vp_pieces for kv in pc["keys"]]
  vp_meta = [(pi, si) for pi, pc in enumerate(vp_pieces) for si in range(len(pc["keys"]))]
  pc_syl_sources = _map_pp_to_vp_syllables(vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, _pp_member_starts(items))

  edits = []
  for pi, pc in enumerate(vp_pieces):
    next_starts_av = (
      pi + 1 < len(vp_pieces)
      and vp_pieces[pi + 1]["old"].startswith("ऽ")
      and _no_punct_between(vp_work, pc, vp_pieces[pi + 1])
    )
    if not pc["is_sug"]:
      mapped_ids = {pp_meta[psi][0] for srcs in pc_syl_sources[pi] if srcs for psi in srcs[0]}
      if len(mapped_ids) == 1 and not pc["old"].startswith("ऽ"):
        ii_only = next(iter(mapped_ids))
        ref_only = items[ii_only].ref if items[ii_only].ref != "?" else items[ii_only].ar
        exp_n = len(syllables_with_marks(ref_only)[0])
        cov_n = sum(len(srcs[0]) for srcs in pc_syl_sources[pi] if srcs)
        if cov_n < exp_n:
          adj_prev = (
            pi > 0
            and _no_punct_between(vp_work, vp_pieces[pi - 1], pc)
            and any(pp_meta[psi][0] == ii_only for srcs in pc_syl_sources[pi - 1] if srcs for psi in srcs[0])
          )
          adj_next = (
            pi + 1 < len(vp_pieces)
            and _no_punct_between(vp_work, pc, vp_pieces[pi + 1])
            and any(pp_meta[psi][0] == ii_only for srcs in pc_syl_sources[pi + 1] if srcs for psi in srcs[0])
          )
          if not (adj_prev or adj_next):
            continue
      ed = _reconcile_plain_piece(
        pc,
        pc_syl_sources[pi],
        items,
        pp_keys,
        pp_meta,
        pp_refs,
        pp_ars,
        next_starts_av,
        allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
        prefer_8_2_6_svarita=prefer_8_2_6_svarita,
      )
    else:
      ed = _validate_existing_sug_piece(
        pc,
        pc_syl_sources[pi],
        items,
        pp_keys,
        pp_meta,
        pp_refs,
        next_starts_av,
        allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
        prefer_8_2_6_svarita=prefer_8_2_6_svarita,
      )
    if ed is not None:
      edits.append(ed)

  if not edits:
    return vp_work, logs

  out = list(vp_work)
  for s, e, old_span, rep, is_b, kind, rsn in reversed(edits):
    out[s:e] = list(rep)
    btag = "BOLD " if is_b else ""
    logs.append(f"{kind}_{btag}SUG: {old_span} -> {rep}  <-- {rsn}")
  return "".join(out), logs


def fill_vp_accents_from_padapatha(
  vp_body: str,
  items: Sequence[PadapathaItem],
  *,
  allow_8_2_6_ekadesha_svarita: bool = False,
  prefer_8_2_6_svarita: bool = False,
) -> tuple[str, list[tuple[str, int]]]:
  """Directly populate US accents (``᳓``/``᳙``) onto an unaccented ``विश्वास-प्रस्तुतिः`` body from ``items``.

  Preserves markdown bolding, ``+++(...)+++`` notes, hyphens, spaces, and exact bare Devanagari,
  applying Pāṇini ``8.2.4–8.2.6`` cross-pada sandhi rules. Returns ``(filled_vp_body, unmapped_syllables)``.
  """
  vp_body, _ = normalize_vp_bolding_splits(vp_body)
  vp_pieces = _extract_vp_pieces(vp_body)
  if not vp_pieces or not items:
    return vp_body, []

  pp_keys, pp_meta, pp_refs, _ = _flatten_pp_syllables(items)
  vp_keys = [kv for pc in vp_pieces for kv in pc["keys"]]
  vp_meta = [(pi, si) for pi, pc in enumerate(vp_pieces) for si in range(len(pc["keys"]))]
  pc_syl_sources = _map_pp_to_vp_syllables(vp_body, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, _pp_member_starts(items))

  unmapped: list[tuple[str, int]] = []
  out = list(vp_body)
  for pi, pc in reversed(list(enumerate(vp_pieces))):
    if pc["is_sug"]:
      continue
    next_starts_av = (
      pi + 1 < len(vp_pieces)
      and vp_pieces[pi + 1]["old"].startswith("ऽ")
      and _no_punct_between(vp_body, pc, vp_pieces[pi + 1])
    )
    target_mks = list(pc["old_mks"])
    for vsi, srcs in enumerate(pc_syl_sources[pi]):
      if not srcs:
        unmapped.append((pc["old"], vsi))
        continue
      src = srcs[0]
      if len(src) == 1:
        pp_si = src[0]
        ii, si = pp_meta[pp_si]
        if not _skip_elided_avagraha_lead(pc, items[ii], si, vsi):
          target_mks[vsi] = pp_refs[pp_si]
      elif len(src) >= 2:
        _, si2 = pp_meta[src[-1]]
        _, pref_mk = _merged_valid_marks(
          pp_refs,
          pp_keys,
          pc,
          vsi,
          src[-2],
          src[-1],
          next_starts_av,
          allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
          prefer_8_2_6_svarita=prefer_8_2_6_svarita,
          is_pAdAdi_s2=(si2 == 0),
          extra_prev=src[:-2],
        )
        target_mks[vsi] = pref_mk
    if target_mks != pc["old_mks"]:
      new_tok = apply_marks_to_token(pc["old"], target_mks)
      out[pc["start"]:pc["end"]] = list(new_tok)
  return "".join(out), list(reversed(unmapped))


def find_js_include_spans(markdown_text: str) -> list[tuple[int, int]]:
  """Return balanced ``(start, end)`` spans of top-level ``<div class="js_include">...</div>`` elements."""
  return details_common.get_js_include_spans(markdown_text)


def _is_direct_fill_vp_block(ps_stripped: str, vp_body: str, *, is_sb_cluster: bool) -> bool:
  """Return True when ``विश्वास-प्रस्तुतिः`` uses direct US accent fill rather than ``[[OLD|NEW]]`` suggestions."""
  if "[[" in vp_body:
    return False
  if "स्वराः व्यत्यस्ताः" in ps_stripped or "यन्त्र-स्वरः" in ps_stripped:
    return True
  return (not is_sb_cluster) and bool(_VP_VYAT_SUMMARY_RE.search(ps_stripped))


def _reconcile_markdown_blocks_once(
  markdown_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  skip_js_includes: bool = True,
  allow_8_2_6_ekadesha_svarita: bool | None = None,
  refill_direct_vp: bool = True,
  refresh_pp_summaries: bool = True,
  sync_vp_summaries: bool = False,
) -> tuple[str, list[str]]:
  """Execute one pass of :func:`reconcile_markdown_blocks`."""
  dmatches = details_common.parse_details(markdown_text, skip_js_includes=skip_js_includes, leaves_only=True)
  replacements: list[tuple[int, int, str]] = []
  all_logs: list[str] = []

  has_kanva_sb_doc = (
    "\u1cd8" in markdown_text
    or "<summary>C R Swaminathan</summary>" in markdown_text
    or "<summary>मूलम् - काण्व-ब्राह्मणम्</summary>" in markdown_text
  )
  _SB_MULA_TITLES = frozenset({
    "मूलम् - Weber",
    "मूलम् - श्रीधरादि",
    "मूलम् - माध्यन्दिन-ब्राह्मणम्",
    "मूलम् - काण्व-ब्राह्मणम्",
    "मूलम् - माध्यन्दिनम्",
    "मूलम् - काण्वम्",
  })
  for i, m in enumerate(dmatches):
    pp_hdr = m.title
    if not pp_hdr.startswith("पद-पाठः (यान्त्रिकः"):
      continue
    pp_shAkha, _, _ = parse_padapatha_header(pp_hdr)
    items = parse_padapatha_items(m.body)
    n_vyat = sum(1 for it in items if it.vyat)
    p_total = len(items)
    if refresh_pp_summaries and p_total > 0:
      expected_pp_hdr = format_padapatha_summary(n_vyat, p_total, shAkha_label=pp_shAkha)
      if expected_pp_hdr != pp_hdr:
        pp_open = " open" if "open" in m.attrs.lower().split() else ""
        replacements.append((m.start, m.end, f"<details{pp_open}><summary>{expected_pp_hdr}</summary>{m.body_raw}</details>"))
        all_logs.append(f"PP_HDR: {pp_hdr} -> {expected_pp_hdr}")

    # When a shared static file contains both an unqualified padapāṭha (for the primary VP)
    # and qualified padapāṭhas from secondary śākhās, skip VP reconciliation for the secondary ones.
    if pp_shAkha is not None:
      has_primary_pp = False
      for k in range(max(0, i - 6), min(len(dmatches), i + 6)):
        if k == i:
          continue
        kh = dmatches[k].title
        if kh.startswith("पद-पाठः (यान्त्रिकः") and parse_padapatha_header(kh)[0] is None:
          has_primary_pp = True
          break
      if has_primary_pp:
        continue

    is_sb_cluster = False
    for j in range(i - 1, max(-1, i - 12), -1):
      ps = dmatches[j].title_raw
      if ps.startswith("पद-पाठः (यान्त्रिकः"):
        if parse_padapatha_header(ps)[0] is not None:
          continue
        break
      if "\n##" in markdown_text[dmatches[j].end : m.start]:
        break
      if ps.strip() in _SB_MULA_TITLES or (
        ps == "मूलम्" and ("\u1cd8" in dmatches[j].body_raw or has_kanva_sb_doc)
      ):
        is_sb_cluster = True
      if ps.startswith("विश्वास-प्रस्तुतिः"):
        vp_m = dmatches[j]
        ps_stripped = vp_m.title
        vp_body = vp_m.body_raw
        allow_826 = is_sb_cluster if allow_8_2_6_ekadesha_svarita is None else allow_8_2_6_ekadesha_svarita
        if "स्वराः पूर्याः" in ps_stripped:
          break
        open_attr = " open" if "open" in vp_m.attrs.lower().split() else ""
        is_direct_vp = _is_direct_fill_vp_block(ps_stripped, vp_body, is_sb_cluster=is_sb_cluster)
        if not is_direct_vp and has_us_accents(vp_body):
          new_vp, vlogs = reconcile_vp_suggestions(
            vp_body,
            items,
            extra_invalid_olds=extra_invalid_olds,
            allow_8_2_6_ekadesha_svarita=allow_826,
          )
          new_ps = ps_stripped
          has_vyat_suffix = bool(_VP_VYAT_SUMMARY_RE.search(ps_stripped)) or "स्वराः व्यत्यस्ताः" in ps_stripped
          if (
            sync_vp_summaries
            and p_total > 0
            and "यन्त्र-स्वरः" not in ps_stripped
            and (is_sb_cluster or has_vyat_suffix or "[[" in new_vp)
          ):
            new_ps = format_suggested_vp_summary(ps_stripped, n_vyat, p_total)
          if new_vp != vp_body or new_ps != ps_stripped:
            hdr_out = new_ps if new_ps != ps_stripped else ps
            replacements.append((vp_m.start, vp_m.end, f"<details{open_attr}><summary>{hdr_out}</summary>{new_vp}</details>"))
            all_logs.extend(vlogs)
            if new_ps != ps_stripped:
              all_logs.append(f"VP_HDR: {ps_stripped} -> {new_ps}")
        elif refill_direct_vp and is_direct_vp:
          new_vp, unmapped = fill_vp_accents_from_padapatha(
            vp_body,
            items,
            allow_8_2_6_ekadesha_svarita=allow_826,
          )
          new_ps = format_filled_vp_summary(
            ps_stripped,
            n_vyat,
            p_total,
            mula_has_accents=("यन्त्र-स्वरः" not in ps_stripped),
          )
          if not unmapped and (new_vp != vp_body or new_ps != ps_stripped):
            replacements.append((vp_m.start, vp_m.end, f"<details{open_attr}><summary>{new_ps}</summary>{new_vp}</details>"))
            all_logs.append(f"REFILLED_VP: {ps_stripped} -> {new_ps}")
        break

  if not replacements:
    return markdown_text, []

  out = markdown_text
  for s, e, rep in sorted(replacements, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, all_logs


def reconcile_markdown_blocks(
  markdown_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  skip_js_includes: bool = True,
  allow_8_2_6_ekadesha_svarita: bool | None = None,
  refill_direct_vp: bool = True,
  refresh_pp_summaries: bool = True,
  sync_vp_summaries: bool = False,
  fixed_point: bool = False,
  max_passes: int = 5,
) -> tuple[str, list[str]]:
  """Reconcile paired ``विश्वास-प्रस्तुतिः`` and ``पद-पाठः (यान्त्रिकः)`` details blocks inside Markdown text.

  When ``sync_vp_summaries=True``, suggestion-mode ``विश्वास-प्रस्तुतिः`` headers in ŚB clusters,
  clusters with inline ``[[OLD|NEW]]`` spans, or headers already bearing a *vyatyasta* count suffix
  are also kept in sync via :func:`format_suggested_vp_summary`.
  When ``fixed_point=True``, iterates up to ``max_passes`` passes until a pass leaves the text unchanged.
  """
  if max_passes < 1:
    raise ValueError(f"max_passes must be >= 1, got {max_passes}")
  passes = max_passes if fixed_point else 1
  cur = markdown_text
  combined_logs: list[str] = []
  for _ in range(passes):
    nxt, logs = _reconcile_markdown_blocks_once(
      cur,
      extra_invalid_olds=extra_invalid_olds,
      skip_js_includes=skip_js_includes,
      allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
      refill_direct_vp=refill_direct_vp,
      refresh_pp_summaries=refresh_pp_summaries,
      sync_vp_summaries=sync_vp_summaries,
    )
    combined_logs.extend(logs)
    if nxt == cur:
      break
    cur = nxt
  return cur, combined_logs


def reconcile_and_sync_markdown_blocks(
  markdown_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  skip_js_includes: bool = True,
  allow_8_2_6_ekadesha_svarita: bool | None = None,
  refill_direct_vp: bool = True,
  max_passes: int = 5,
) -> tuple[str, list[str]]:
  """Run :func:`reconcile_markdown_blocks` to fixed point with ``पद-पाठः`` and ``विश्वास-प्रस्तुतिः`` summary sync."""
  return reconcile_markdown_blocks(
    markdown_text,
    extra_invalid_olds=extra_invalid_olds,
    skip_js_includes=skip_js_includes,
    allow_8_2_6_ekadesha_svarita=allow_8_2_6_ekadesha_svarita,
    refill_direct_vp=refill_direct_vp,
    refresh_pp_summaries=True,
    sync_vp_summaries=True,
    fixed_point=True,
    max_passes=max_passes,
  )


def sync_padapatha_summary_counts(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
) -> tuple[str, list[str]]:
  """Recompute ``N/M व्यत्यस्त-स्वराः`` headers on ``पद-पाठः (यान्त्रिकः...)`` blocks without editing bodies."""
  dmatches = details_common.parse_details(markdown_text, skip_js_includes=skip_js_includes, leaves_only=True)
  replacements: list[tuple[int, int, str]] = []
  logs: list[str] = []
  for m in dmatches:
    pp_hdr = m.title
    if not pp_hdr.startswith("पद-पाठः (यान्त्रिकः"):
      continue
    pp_shAkha, _, _ = parse_padapatha_header(pp_hdr)
    items = parse_padapatha_items(m.body)
    if not items:
      continue
    n_vyat = sum(1 for it in items if it.vyat)
    expected = format_padapatha_summary(n_vyat, len(items), shAkha_label=pp_shAkha)
    if expected != pp_hdr:
      open_attr = " open" if "open" in m.attrs.lower().split() else ""
      replacements.append((m.start, m.end, f"<details{open_attr}><summary>{expected}</summary>{m.body_raw}</details>"))
      logs.append(f"PP_HDR: {pp_hdr} -> {expected}")
  if not replacements:
    return markdown_text, []
  out = markdown_text
  for s, e, rep in sorted(replacements, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, logs


def sync_vp_summary_counts(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
  prefer_inline_suggestions: bool = False,
) -> tuple[str, list[str]]:
  """Recompute ``(N/M व्यत्यस्त-स्वराः)`` headers on ``विश्वास-प्रस्तुतिः`` blocks without editing bodies.

  - Counts inline ``[[OLD|NEW]]`` spans (excluding ``[[!!]]``) in each ``विश्वास-प्रस्तुतिः`` body, and pairs with
    the following non-included canonical ``पद-पाठः (यान्त्रिकः...)`` block's bullet count as denominator ``M``.
  - If no paired canonical ``पद-पाठः`` is present in the cluster outside ``js_include`` spans (``pp_total is None``),
    leaves the ``विश्वास-प्रस्तुतिः`` header untouched so clusters whose ``पद-पाठः`` lives inside a ``js_include`` are
    not miscounted.
  - By default (``prefer_inline_suggestions=False``), sets numerator ``N = pp_vyat`` (matching
    :func:`reconcile_markdown_blocks` and *padapāṭha* validation), handling sandhi-merged ``[[OLD|NEW]]`` spans and
    direct-fill / accepted clusters uniformly. When ``prefer_inline_suggestions=True``, falls back to ``n_sug`` if
    ``pp_vyat == 0`` and strips ``(N/M)`` when ``n_sug == 0`` on ŚB clusters.
  - Leaves ``यन्त्र-स्वरः``, ``स्वराः पूर्याः``, and plain headers with 0 suggestions untouched.
  """
  dmatches = details_common.parse_details(markdown_text, skip_js_includes=skip_js_includes, leaves_only=True)
  has_kanva_sb_doc = (
    "\u1cd8" in markdown_text
    or "<summary>C R Swaminathan</summary>" in markdown_text
    or "<summary>मूलम् - काण्व-ब्राह्मणम्</summary>" in markdown_text
  )
  sb_mula_titles = frozenset({
    "मूलम् - Weber",
    "मूलम् - श्रीधरादि",
    "मूलम् - माध्यन्दिन-ब्राह्मणम्",
    "मूलम् - काण्व-ब्राह्मणम्",
    "मूलम् - माध्यन्दिनम्",
    "मूलम् - काण्वम्",
  })
  replacements: list[tuple[int, int, str]] = []
  logs: list[str] = []

  for i, m in enumerate(dmatches):
    hdr = m.title
    if not hdr.startswith("विश्वास-प्रस्तुतिः"):
      continue
    if "यन्त्र-स्वरः" in hdr or "स्वराः पूर्याः" in hdr:
      continue
    body = m.body_raw
    n_sug = len(_SUG_SPAN_RE.findall(body))
    dm = _VP_VYAT_SUMMARY_RE.search(hdr)
    if dm is None and n_sug == 0:
      continue

    # Look ahead in the same cluster for a paired primary padapāṭha block & SB-cluster marker.
    pp_total: int | None = None
    pp_vyat = 0
    is_sb_cluster = False
    fallback_pp: tuple[int, int] | None = None
    for j in range(i + 1, min(len(dmatches), i + 12)):
      nh = dmatches[j].title
      if nh.startswith("विश्वास-प्रस्तुतिः") or "\n##" in markdown_text[m.end : dmatches[j].start]:
        break
      if nh in sb_mula_titles or (nh == "मूलम्" and ("\u1cd8" in dmatches[j].body_raw or has_kanva_sb_doc)):
        is_sb_cluster = True
      if nh.startswith("पद-पाठः (यान्त्रिकः"):
        shAkha, _, _ = parse_padapatha_header(nh)
        items = parse_padapatha_items(dmatches[j].body)
        if items:
          nv = sum(1 for it in items if it.vyat)
          if shAkha is None:
            pp_total, pp_vyat = len(items), nv
            break
          if fallback_pp is None:
            fallback_pp = (len(items), nv)
    if pp_total is None and fallback_pp is not None:
      pp_total, pp_vyat = fallback_pp

    if pp_total is None or pp_total <= 0:
      continue
    denom = pp_total

    if prefer_inline_suggestions and n_sug > 0:
      new_n = pp_vyat if pp_vyat > 0 else n_sug
    elif prefer_inline_suggestions and (is_sb_cluster or pp_vyat == 0):
      new_n = 0
    else:
      new_n = pp_vyat

    expected = format_suggested_vp_summary(hdr, new_n, denom)
    if expected != hdr:
      open_attr = " open" if "open" in m.attrs.lower().split() else ""
      replacements.append((m.start, m.end, f"<details{open_attr}><summary>{expected}</summary>{body}</details>"))
      logs.append(f"VP_HDR: {hdr} -> {expected}")

  if not replacements:
    return markdown_text, []
  out = markdown_text
  for s, e, rep in sorted(replacements, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, logs


def sync_padapatha_and_vp_summary_counts(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
  prefer_inline_suggestions: bool = False,
) -> tuple[str, list[str]]:
  """Sync both ``पद-पाठः (यान्त्रिकः...)`` and ``विश्वास-प्रस्तुतिः`` summary counts without editing bodies."""
  out1, logs1 = sync_padapatha_summary_counts(markdown_text, skip_js_includes=skip_js_includes)
  out2, logs2 = sync_vp_summary_counts(
    out1,
    skip_js_includes=skip_js_includes,
    prefer_inline_suggestions=prefer_inline_suggestions,
  )
  return out2, logs1 + logs2


DUAL_ACCENT_COMPOUND_HYPHEN_MAP: tuple[tuple[str, str], ...] = (
  ("बृ᳓हस्प᳓ति", "बृ᳓हस्-प᳓ति"),
  ("बृ᳓हस्प᳓ती", "बृ᳓हस्-प᳓ती"),
  ("बृ᳓हस्प᳓तय", "बृ᳓हस्-प᳓तय"),
  ("बृ᳓हस्प᳓ते", "बृ᳓हस्-प᳓ते"),
  ("व᳓नस्प᳓ति", "व᳓नस्-प᳓ति"),
  ("व᳓नस्प᳓तय", "व᳓नस्-प᳓तय"),
  ("व᳓नस्प᳓ती", "व᳓नस्-प᳓ती"),
  ("व᳓नस्प᳓ते", "व᳓नस्-प᳓ते"),
  ("द्या᳓वापृथिवी᳓", "द्या᳓वा-पृथिवी᳓"),
  ("द्या᳓वापृथिव्योः᳓", "द्या᳓वा-पृथिव्योः᳓"),
  ("द्या᳓वाक्षा᳓मा", "द्या᳓वा-क्षा᳓मा"),
  ("मित्रा᳓व᳓रुण", "मित्रा᳓-व᳓रुण"),
  ("न᳓राशं᳓स", "न᳓रा-शं᳓स"),
  ("माता᳓पित᳓र", "माता᳓-पित᳓र"),
  ("अग्नी᳓षो᳓म", "अग्नी᳓-षो᳓म"),
  ("ब्र᳓ह्मणस्प᳓ति", "ब्र᳓ह्मणस्-प᳓ति"),
  ("इ᳓न्द्रावि᳓ष्ण", "इ᳓न्द्रा-वि᳓ष्ण"),
  ("इ᳓न्द्रावा᳓यु", "इ᳓न्द्रा-वा᳓यु"),
  ("इ᳓न्द्राव᳓रुण", "इ᳓न्द्रा-व᳓रुण"),
  ("इ᳓न्द्रासो᳓म", "इ᳓न्द्रा-सो᳓म"),
  ("इ᳓न्द्रापू᳓ष", "इ᳓न्द्रा-पू᳓ष"),
  ("इ᳓न्द्राबृ᳓हस्प᳓ति", "इ᳓न्द्रा-बृ᳓हस्-प᳓ति"),
  ("उषा᳓सान᳓क्त", "उषा᳓सा-न᳓क्त"),
  ("राय᳓स्पो᳓ष", "राय᳓स्-पो᳓ष"),
  ("शु᳓नासी᳓र", "शु᳓ना-सी᳓र"),
)


def _hyphenate_dual_accent_body(
  body: str,
  mapping: Sequence[tuple[str, str]] = DUAL_ACCENT_COMPOUND_HYPHEN_MAP,
) -> tuple[str, int]:
  out_lines: list[str] = []
  changed = 0
  for ln in body.splitlines():
    if ln.startswith("- "):
      p_idx = ln.find("(")
      head, tail = (ln[:p_idx], ln[p_idx:]) if p_idx != -1 else (ln, "")
      new_head = head
      for old_s, new_s in mapping:
        if old_s in new_head:
          new_head = new_head.replace(old_s, new_s)
      if new_head != head:
        changed += 1
        ln = new_head + tail
    out_lines.append(ln)
  return "\n".join(out_lines), changed


def hyphenate_dual_accent_bullets(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
  mapping: Sequence[tuple[str, str]] = DUAL_ACCENT_COMPOUND_HYPHEN_MAP,
) -> tuple[str, int]:
  """Insert compound hyphens inside known dual-accent devatā-dvandva / vanaspati-class padapāṭha bullets.

  Leaves provenance parentheticals and (by default) ``<div class="js_include">...</div>`` spans untouched.
  """
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, 0
  return transform_padapatha_bodies(
    markdown_text,
    lambda body: _hyphenate_dual_accent_body(body, mapping=mapping),
    skip_js_includes=skip_js_includes,
  )


_NON_MULA_STAGE_RE = re.compile(
  r"\((?:उत्तरस्याम्|दक्षिणस्याम्|मध्ये|दश देवसेनाभ्यः)[^)]*\)|(?<!\[)\[[^\[\]]+\](?!\])"
)


def _split_toml_frontmatter(text: str) -> tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      lead_nl = "\n" * (len(parts[2]) - len(parts[2].lstrip("\n")))
      return "+++" + parts[1] + "+++" + lead_nl, parts[2].lstrip("\n")
  return "", text


def _mask_non_mula_spans(
  vp_body: str,
  mula_body: str = "",
  *,
  mask_stage_brackets: bool = True,
) -> tuple[str, list[tuple[str, str]]]:
  """Mask ``<div class="js_include">...</div>`` and non-``मूलम्`` stage-direction/anuṣaṅga brackets."""
  masks: list[tuple[str, str]] = []
  out = vp_body
  for s, e in reversed(find_js_include_spans(out)):
    tok = f"\x01JSMASK{len(masks)}\x02"
    masks.append((tok, out[s:e]))
    out = out[:s] + tok + out[e:]

  if mask_stage_brackets:
    mula_bare = bare_devanagari(mula_body) if mula_body else ""

    def _repl(m: re.Match) -> str:
      frag = m.group(0)
      frag_bare = bare_devanagari(frag)
      if frag_bare and mula_bare and frag_bare in mula_bare:
        return frag
      tok = f"\x01STMASK{len(masks)}\x02"
      masks.append((tok, frag))
      return tok

    out = _NON_MULA_STAGE_RE.sub(_repl, out)
  return out, masks


def _unmask_spans(text: str, masks: Sequence[tuple[str, str]]) -> str:
  out = text
  for tok, orig in reversed(masks):
    out = out.replace(tok, orig)
  return out


def _slice_items_for_partial_vp(items: Sequence[PadapathaItem], vp_masked: str) -> Sequence[PadapathaItem]:
  """Slice ``items`` to the prefix matching ``vp_masked`` when ``VP`` is an abbreviated pratīka (e.g. ``…``)."""
  vp_clean = re.sub(r"\+\+\+.*?\+\+\+", "", vp_masked, flags=re.S)
  vp_clean = re.sub(r"\[\[([^|\]]+)\|([^\]]+)\]\]", r"\1", vp_clean)
  vp_n = len(syllables_with_marks(vp_clean)[0])
  if vp_n == 0:
    return []
  pp_total = sum(len(syllables_with_marks(it.ref if it.ref != "?" else it.ar)[0]) for it in items)
  if pp_total - vp_n <= 3:
    return items
  cum = 0
  best_k = len(items)
  best_diff = abs(pp_total - vp_n)
  for k, it in enumerate(items, 1):
    cum += len(syllables_with_marks(it.ref if it.ref != "?" else it.ar)[0])
    diff = abs(cum - vp_n)
    if diff < best_diff:
      best_diff = diff
      best_k = k
  return items[:best_k]


def reconcile_vprastuti_and_tiikaa_texts(
  vprastuti_text: str,
  tiikaa_text: str,
  *,
  extra_invalid_olds: AbstractSet[str] = frozenset(),
  mask_stage_brackets: bool = True,
) -> tuple[str, list[str]]:
  """Reconcile a split ``vishvAsa-prastutiH`` file against its companion ``sarvASh_TIkAH`` (ṭīkā) file.

  In split Hugo corpus layouts:
  - ``vprastuti_text`` (``vishvAsa-prastutiH/<mantra>.md``) holds the reader-facing US-accented presentation text
    (optionally followed or wrapped by ``<div class="js_include">`` blocks, stage directions, or ``…`` pratīka abbreviations).
  - ``tiikaa_text`` (``sarvASh_TIkAH/<mantra>.md``, i.e. the ``टीका`` + ``मूलम्`` + ``पद-पाठः`` companion file)
    holds ``<details><summary>मूलम्</summary>``, ``<details><summary>पद-पाठः (यान्त्रिकः...)</summary>``, and commentaries.

  Only outer blocks outside ``<div class="js_include">...</div>`` are read from ``tiikaa_text`` and modified in ``vprastuti_text``.
  Stage-direction parentheses and single-bracketed anuṣaṅga supplements absent from ``मूलम्`` are masked during alignment,
  and abbreviated ``vprastuti_text`` prefixes are aligned against the matching prefix of ``पद-पाठः`` items.
  """
  tk_blocks = details_common.parse_details(tiikaa_text, skip_js_includes=True, leaves_only=True)
  m_pp = next((b for b in tk_blocks if b.title.startswith("पद-पाठः (यान्त्रिकः")), None)
  if m_pp is None:
    return vprastuti_text, []
  m_mula = next((b for b in tk_blocks if b.title.startswith("मूलम्")), None)
  mula_body = m_mula.body_raw if m_mula is not None else ""

  vp_hdr, vp_body = _split_toml_frontmatter(vprastuti_text)
  vp_masked, masks = _mask_non_mula_spans(vp_body, mula_body, mask_stage_brackets=mask_stage_brackets)
  if not has_us_accents(vp_masked):
    return vprastuti_text, []

  items = parse_padapatha_items(m_pp.body)
  sub_items = _slice_items_for_partial_vp(items, vp_masked)
  if not sub_items:
    return vprastuti_text, []

  new_masked, logs = reconcile_vp_suggestions(vp_masked, sub_items, extra_invalid_olds=extra_invalid_olds)
  new_vp_body = _unmask_spans(new_masked, masks)
  if new_vp_body == vp_body:
    return vprastuti_text, []
  return vp_hdr + new_vp_body, logs


def transform_outside_includes(text: str, fn: Callable[[str], str]) -> str:
  """Apply ``fn`` strictly to segments outside ``<div class="js_include">...</div>`` spans."""
  spans = sorted(find_js_include_spans(text))
  if not spans:
    return fn(text)
  out: list[str] = []
  last = 0
  for a, b in spans:
    if a > last:
      out.append(fn(text[last:a]))
    out.append(text[a:b])
    last = max(last, b)
  if last < len(text):
    out.append(fn(text[last:]))
  return "".join(out)


_YANTRA_PURE_VOC_SG_SET: frozenset[str] = frozenset({
  "अग्ने", "इन्द्र", "वरुण", "देव", "राजन्", "जातवेदः", "बृहस्पते", "प्रजापते",
  "पृथिवि", "सवितः", "वायो", "विष्णो", "सोम", "मघवन्", "शक्र", "रुद्र",
  "ब्रह्मन्", "भगवन्", "अश्विन्", "पूषन्", "वाचस्पते", "वनस्पते", "गृहपते", "विश्वकर्मन्",
  "देवि", "राज्ञि", "सरस्वति", "ओषधे", "अदिते", "इन्द्राणि", "वरुणानि", "अर्यमन्",
  "पते", "नृपते", "गोपते", "विश्पते", "भूतपते", "पशुपते", "क्षेत्रपते",
  "सखे", "ऋषे", "अद्रिवः", "हरिवः", "शचीवः", "वज्रिन्", "विभावसो",
})

_YANTRA_UPASARGA_SET: frozenset[str] = frozenset({
  "प्र", "परा", "अप", "सम्", "अनु", "अव", "निस्", "निर्", "निः", "दुस्", "दुर्", "दुः",
  "वि", "आ", "नि", "अधि", "अपि", "अति", "सु", "उत्", "उद्", "अभि", "प्रति", "परि", "उप",
})

_YANTRA_VOC_SANDHI_RULES: tuple[tuple[str, str, frozenset[str]], ...] = (
  (r"^अ[᳓᳙]ग्न$", "अग्ने", frozenset()),
  (r"^ओ[᳓᳙]षध$", "ओषधे", frozenset()),
  (r"^म[᳓᳙]घवन्न्$", "मघवन्", frozenset()),
  (r"^रा[᳓᳙]जन्न्$", "राजन्", frozenset()),
  (r"^राज[᳓᳙]न्न्$", "राजन्", frozenset()),
  (r"^स[᳓᳙]वित(?:र्|स्|ः)$", "सवितः", frozenset()),
  (r"^सवित[᳓᳙](?:र्|स्|ः)$", "सवितः", frozenset()),
  (r"^जा[᳓᳙]तवेद(?:ो|स्|ः|र्|)$", "जातवेदः", frozenset()),
  (r"^बृ[᳓᳙]हस्पत$", "बृहस्पते", frozenset()),
  (r"^प्र[᳓᳙]जापत$", "प्रजापते", frozenset()),
  (r"^प्रजा[᳓᳙]पत$", "प्रजापते", frozenset()),
  (r"^व[᳓᳙]नस्पत$", "वनस्पते", frozenset()),
  (r"^वा[᳓᳙]चस्पत$", "वाचस्पते", frozenset()),
  (r"^पृ[᳓᳙]थिव्य्$", "पृथिवि", frozenset({"पृथिवी", "पृथिवीः"})),
  (r"^दे[᳓᳙]व्य्$", "देवि", frozenset({"देवी", "देवीः"})),
  (r"^स[᳓᳙]रस्वत्य्$", "सरस्वति", frozenset({"सरस्वती", "सरस्वतीः"})),
  (r"^अ[᳓᳙]दित$", "अदिते", frozenset()),
)

def _yantra_gati_vp_regex(gati_bare: str) -> str:
  """Accented-only ``गति`` surface regex (never matches unaccented *yaṇ*-sandhi ``व्य्``/``न्य्``)."""
  mapping = {
    "सम्": r"(?:स[᳓᳙]म्|सं[᳓᳙]|स[᳓᳙]ञ्|स[᳓᳙]न्)",
    "निः": r"(?:नि[᳓᳙]ः|नि[᳓᳙]र्|नि[᳓᳙]ष्|नि[᳓᳙]स्|निः[᳓᳙])",
    "उत्": r"(?:उ[᳓᳙]त्|उ[᳓᳙]द्|उ[᳓᳙]ज्|उ[᳓᳙]च्)",
    "अभि": r"(?:अभि[᳓᳙]|अ᳓भि|अ᳓भ्य्)",
    "प्रति": r"प्र[᳓᳙]ति",
    "परि": r"(?:प[᳓᳙]रि|प᳓र्य्)",
    "अनु": r"(?:अ[᳓᳙]नु|अ᳓न्व्)",
    "अति": r"(?:अ[᳓᳙]ति|अ᳓त्य्)",
    "अधि": r"(?:अ[᳓᳙]धि|अ᳓ध्य्)",
    "अप": r"अ[᳓᳙]प",
    "अपि": r"(?:अ[᳓᳙]पि|अ᳓प्य्)",
    "अव": r"अ[᳓᳙]व",
    "उप": r"उ[᳓᳙]प",
    "प्र": r"प्र[᳓᳙]",
    "परा": r"परा[᳓᳙]",
    "वि": r"वि[᳓᳙]",
    "नि": r"नि[᳓᳙]",
    "आ": r"आ[᳓᳙]",
  }
  return mapping.get(gati_bare, re.escape(gati_bare))


def _yantra_verb_vp_regex(verb_bare: str) -> str:
  """Surface regex matching ``verb_bare`` with optional US marks and common final sandhi."""
  stem = verb_bare
  tail_pat = ""
  for suf, pat in (
    ("ताम्", r"(?:ताम्|तां)"),
    ("न्ति", r"(?:न्ति|न्त्य्|न्त)"),
    ("न्ते", r"(?:न्ते|न्त)"),
    ("न्तु", r"(?:न्तु|न्त्व्)"),
    ("स्व", r"(?:स्व|स्वा)"),
    ("म्", r"(?:म्|ं|न्|ञ्|ङ्|ँ)"),
    ("तु", r"(?:तु|त्व्)"),
    ("ति", r"(?:ति|त्य्)"),
    ("ते", r"(?:ते|त)"),
    ("हे", r"(?:हे|ह)"),
    ("वे", r"(?:वे|व)"),
    ("सि", r"(?:सि|स्य्)"),
    ("हि", r"(?:हि|ह्य्)"),
    ("धि", r"(?:धि|ध्य्)"),
  ):
    if stem.endswith(suf):
      stem = stem[: -len(suf)]
      tail_pat = pat
      break
  chars_pat = "".join(re.escape(ch) + r"[᳓᳙]?" for ch in stem)
  return (chars_pat + tail_pat + r"[᳓᳙]?") if tail_pat else chars_pat


def sync_yantra_vp_block(
  vp_body: str,
  pp_body: str,
  *,
  include_standalone_verbs: bool = True,
  pure_voc_set: AbstractSet[str] | None = None,
) -> tuple[str, dict[str, int]]:
  """Sync a de-novo ``विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)`` block against its paired ``पद-पाठः``.

  Updates:
  1. Main-clause ``गति`` + unaccented ``पा॰ ८.१.२८`` verb (strips udātta ``᳓`` on verb only; preserves ``पा॰ ८.२.४`` ``᳙``).
  2. Subordinate ``पा॰ ८.१.७१`` unaccented ``गति`` immediately before an accented verb.
  3. Non-pāda-initial ``पा॰ ८.१.१९`` unaccented vocatives (exact and unambiguous sandhi forms).
  4. Optional standalone non-pāda-initial ``पा॰ ८.१.२८`` unaccented verbs (skips word 0 of each pāda; preserves ``᳙``).
  """
  voc_set = _YANTRA_PURE_VOC_SG_SET if pure_voc_set is None else pure_voc_set
  items = parse_padapatha_items(pp_body)
  stats: dict[str, int] = {
    "vp_gati_verb_sync": 0,
    "vp_sub_gati_sync": 0,
    "vp_voc_exact_sync": 0,
    "vp_voc_sandhi_sync": 0,
    "vp_standalone_verb_sync": 0,
  }
  if not items:
    return vp_body, stats

  unacc_vocs: set[str] = set()
  unacc_verbs_8128: set[str] = set()
  accented_padas: set[str] = set()
  noninit_accented_padas: set[str] = set()
  accented_sandhi_stems: set[str] = set()
  main_gati_verbs: list[tuple[str, str]] = []
  sub_gati_verbs: list[tuple[str, str]] = []

  for i, it in enumerate(items):
    ref = it.ref.strip("* ")
    prov = it.prov or ""
    bare = bare_devanagari(ref).replace("-", "")
    has_acc = US_UDATTA in ref or US_SVARITA in ref
    if has_acc:
      accented_padas.add(bare)
      if bare.endswith("ः"):
        # Visarga drops before vowels / voiced consonants (e.g. जीवः᳓ एषः -> जीव᳓ एषः).
        accented_sandhi_stems.add(bare[:-1])
      if i > 0 and "पादादि" not in prov and "वाक्यादि" not in prov:
        noninit_accented_padas.add(bare)
    if not has_acc and "८.१.१९" in prov and bare in voc_set:
      unacc_vocs.add(bare)
    if not has_acc and "८.१.२८" in prov and "-" not in ref and bare:
      unacc_verbs_8128.add(bare)
    if i + 1 < len(items):
      nxt = items[i + 1]
      nxt_ref = nxt.ref.strip("* ")
      nxt_prov = nxt.prov or ""
      nxt_bare = bare_devanagari(nxt_ref).replace("-", "")
      nxt_acc = US_UDATTA in nxt_ref or US_SVARITA in nxt_ref
      if bare in _YANTRA_UPASARGA_SET and has_acc and not nxt_acc and "८.१.२८" in nxt_prov:
        main_gati_verbs.append((bare, nxt_bare))
      elif bare in _YANTRA_UPASARGA_SET and not has_acc and "८.१.७१" in prov and nxt_acc:
        sub_gati_verbs.append((bare, nxt_bare))

  new_body = vp_body

  # 1. Main-clause accented gati + unaccented verb (udātta-only strip; word boundary required)
  for gati_b, verb_b in main_gati_verbs:
    pat = re.compile(
      rf"(?:^|(?<=[\s।॥]))({_yantra_gati_vp_regex(gati_b)}\s*)({_yantra_verb_vp_regex(verb_b)})(?=\s|[।॥,]|$)"
    )

    def _deacc_verb(m: re.Match) -> str:
      g_part, v_part = m.group(1), m.group(2)
      if US_UDATTA not in v_part:
        return m.group(0)
      stats["vp_gati_verb_sync"] += 1
      return g_part + v_part.replace(US_UDATTA, "")

    new_body = pat.sub(_deacc_verb, new_body)

  # 2. Subordinate unaccented gati (८.१.७१) + accented verb (only when verb is accented)
  for gati_b, verb_b in sub_gati_verbs:
    pat = re.compile(
      rf"(?:^|(?<=[\s।॥]))({_yantra_gati_vp_regex(gati_b)})(\s*{_yantra_verb_vp_regex(verb_b)})(?=\s|[।॥,]|$)"
    )

    def _deacc_gati(m: re.Match) -> str:
      g_part, v_part = m.group(1), m.group(2)
      if (US_UDATTA not in g_part and US_SVARITA not in g_part) or (US_UDATTA not in v_part and US_SVARITA not in v_part):
        return m.group(0)
      stats["vp_sub_gati_sync"] += 1
      return g_part.replace(US_UDATTA, "").replace(US_SVARITA, "") + v_part

    new_body = pat.sub(_deacc_gati, new_body)

  # 3 & 4. Non-initial vocatives + optional standalone non-initial पा॰ ८.१.२८ verbs
  safe_standalone_verbs = (
    {v for v in unacc_verbs_8128 if v not in noninit_accented_padas and v not in accented_sandhi_stems}
    if include_standalone_verbs
    else set()
  )
  verb_sandhi_patterns: list[re.Pattern[str]] = [
    re.compile(rf"^{_yantra_verb_vp_regex(vb)}$") for vb in sorted(safe_standalone_verbs)
  ]
  if not unacc_vocs and not safe_standalone_verbs:
    return new_body, stats

  out_lines: list[str] = []
  for ln in new_body.splitlines(keepends=True):
    if US_UDATTA not in ln and US_SVARITA not in ln:
      out_lines.append(ln)
      continue
    segs = re.split(r"([।॥]+)", ln)
    new_segs: list[str] = []
    for seg in segs:
      if not seg or re.fullmatch(r"[।॥]+", seg):
        new_segs.append(seg)
        continue
      parts = re.split(r"(\s+)", seg)
      word_idx = 0
      for pi, part in enumerate(parts):
        if not part or part.isspace():
          continue
        is_first = word_idx == 0
        word_idx += 1
        if is_first or (US_UDATTA not in part and US_SVARITA not in part) or "+++" in part:
          continue
        m_p = re.match(r"^([^\s।॥,.;!?]+)([।॥,.;!?]*)$", part)
        if not m_p:
          continue
        tok, punct = m_p.group(1), m_p.group(2)
        bare = re.sub(r"[᳓᳙\-]", "", tok)
        if bare in unacc_vocs:
          parts[pi] = tok.replace(US_UDATTA, "").replace(US_SVARITA, "") + punct
          stats["vp_voc_exact_sync"] += 1
          continue
        matched_sandhi = False
        for rx, canon, blockers in _YANTRA_VOC_SANDHI_RULES:
          if canon in unacc_vocs and not (blockers & accented_padas) and re.match(rx, tok):
            parts[pi] = tok.replace(US_UDATTA, "").replace(US_SVARITA, "") + punct
            stats["vp_voc_sandhi_sync"] += 1
            matched_sandhi = True
            break
        if matched_sandhi:
          continue
        if "जातवेदः" in unacc_vocs and tok.startswith("जा᳓तवेदो᳓"):
          parts[pi] = "जातवेदो᳓" + tok[len("जा᳓तवेदो᳓") :] + punct
          stats["vp_voc_sandhi_sync"] += 1
          continue
        if (
          "इन्द्र" in unacc_vocs
          and "इन्द्रः" not in accented_padas
          and "इन्द्रा" not in accented_padas
          and re.match(r"^इ᳓न्द्र(?:ा|ो|े|ै|ौ|र्)", tok)
          and tok not in ("इ᳓न्द्रेण", "इ᳓न्द्रस्य", "इ᳓न्द्राय", "इ᳓न्द्रात्", "इ᳓न्द्रम्", "इ᳓न्द्राग्नि", "इ᳓न्द्राग्नी")
        ):
          parts[pi] = "इन्द्र" + tok[len("इ᳓न्द्र") :] + punct
          stats["vp_voc_sandhi_sync"] += 1
          continue
        if safe_standalone_verbs and US_UDATTA in tok:
          if bare in safe_standalone_verbs or any(vp_rx.match(tok) for vp_rx in verb_sandhi_patterns):
            parts[pi] = tok.replace(US_UDATTA, "") + punct
            stats["vp_standalone_verb_sync"] += 1
      new_segs.append("".join(parts))
    out_lines.append("".join(new_segs))
  return "".join(out_lines), stats


def _resolve_include_url_local(url: str, hugo_base_dir: str) -> str | None:
  clean = url.strip().split("#", 1)[0].split("?", 1)[0]
  if not clean.startswith("/"):
    return None
  parts = clean.lstrip("/").split("/", 1)
  if len(parts) != 2:
    return None
  repo, rel = parts
  for sub in ("static", "content"):
    cand = os.path.join(hugo_base_dir, repo, sub, rel)
    if os.path.isfile(cand):
      return cand
    if os.path.isfile(cand + ".md"):
      return cand + ".md"
  return None


def sync_yantra_vp_markdown(
  markdown_text: str,
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  static_text_cache: dict[str, str] | None = None,
  include_standalone_verbs: bool = True,
  prefer_summary_substring: str = "पैप्पलादम्",
) -> tuple[str, dict[str, int]]:
  """Sync all ``विश्वास-प्रस्तुतिः ... (यन्त्र-स्वरः)`` blocks in ``markdown_text`` outside ``js_include`` spans.

  Pairs each VP block with either its inline ``पद-पाठः (यान्त्रिकः...)`` block or the resolved
  ``<div class="js_include" url="...">`` companion file (preferring ``prefer_summary_substring``).
  """
  totals: dict[str, int] = {
    "vp_gati_verb_sync": 0,
    "vp_sub_gati_sync": 0,
    "vp_voc_exact_sync": 0,
    "vp_voc_sandhi_sync": 0,
    "vp_standalone_verb_sync": 0,
  }
  if "यन्त्र-स्वरः" not in markdown_text:
    return markdown_text, totals
  cache = {} if static_text_cache is None else static_text_cache
  inc_spans = sorted(find_js_include_spans(markdown_text))

  def _in_inc(pos: int) -> bool:
    for a, b in inc_spans:
      if a <= pos < b:
        return True
      if a > pos:
        break
    return False

  all_leaves = details_common.parse_details(markdown_text, skip_js_includes=True, leaves_only=True)
  vp_matches = [b for b in all_leaves if "विश्वास-प्रस्तुतिः" in b.title and "यन्त्र-स्वरः" in b.title]
  if not vp_matches:
    return markdown_text, totals

  inline_pps = [b for b in all_leaves if b.title.startswith("पद-पाठः (यान्त्रिकः")]
  replacements: list[tuple[int, int, str]] = []
  for vi, vm in enumerate(vp_matches):
    w_start = vm.end
    w_end = vp_matches[vi + 1].start if vi + 1 < len(vp_matches) else len(markdown_text)
    pp_body: str | None = None
    for pm in inline_pps:
      if w_start <= pm.start < w_end:
        pp_body = pm.body_raw
        break
    if pp_body is None:
      for inc_blk in include_seeker.parse_js_includes(markdown_text[w_start:w_end], recursive=True, require_url=True):
        resolved = _resolve_include_url_local(inc_blk.url, hugo_base_dir)
        if resolved and os.path.isfile(resolved):
          stxt = cache.get(resolved)
          if stxt is None:
            with open(resolved, encoding="utf-8") as fh:
              stxt = fh.read()
            cache[resolved] = stxt
          cand: str | None = None
          for spm in details_common.parse_details(stxt, skip_js_includes=False, leaves_only=True):
            ss = spm.title
            if ss.startswith("पद-पाठः (यान्त्रिकः"):
              if prefer_summary_substring and prefer_summary_substring in ss:
                cand = spm.body_raw
                break
              if cand is None:
                cand = spm.body_raw
          if cand is not None:
            pp_body = cand
            break
    if pp_body is None:
      continue
    old_vp = vm.body_raw
    new_vp, st = sync_yantra_vp_block(old_vp, pp_body, include_standalone_verbs=include_standalone_verbs)
    for k, v in st.items():
      totals[k] += v
    if new_vp != old_vp:
      replacements.append((vm.body_start, vm.close_start, new_vp))

  if not replacements:
    return markdown_text, totals
  out: list[str] = []
  pos = 0
  for a, b, rep in replacements:
    out.append(markdown_text[pos:a])
    out.append(rep)
    pos = b
  out.append(markdown_text[pos:])
  return "".join(out), totals


# --- Rust core delegation (overrides pure functions when extension is available) ---
try:
    from doc_curation import _core as _accent_core
except Exception:
    _accent_core = None

_HAS_ACCENT_CORE = _accent_core is not None and hasattr(_accent_core, 'rec_clean_vs_summary')

if _HAS_ACCENT_CORE:
    _py_clean_vs_summary = clean_vs_summary
    def clean_vs_summary(title: str) -> str:
        return _accent_core.rec_clean_vs_summary(title)

    def has_us_accents(text: str) -> bool:
        return _accent_core.rec_has_us_accents(text)

    def sanitize_us_accents(text: str) -> str:
        return _accent_core.rec_sanitize_us_accents(text)

    def bare_devanagari(text: str) -> str:
        return _accent_core.rec_bare_devanagari(text)

    def syllables_with_marks(text: str):
        ks, mks = _accent_core.rec_syllables_with_marks(text)
        return [tuple(x) for x in ks], list(mks)

    def apply_marks_to_token(tok: str, new_marks):
        return _accent_core.rec_apply_marks_to_token(tok, list(new_marks))

    def is_solid_provenance(prov: str) -> bool:
        return _accent_core.rec_is_solid_provenance(prov)

    def get_inherited_padapatha_source(pp_body: str):
        return _accent_core.rec_get_inherited_padapatha_source(pp_body)

    def split_padapatha_line_comment(line: str):
        return _accent_core.rec_split_padapatha_line_comment(line)

    def parse_padapatha_header(header: str):
        return _accent_core.rec_parse_padapatha_header(header)

    def _coerce_item(it):
        if isinstance(it, PadapathaItem):
            return it
        return PadapathaItem(ar=it.ar, ref=it.ref, prov=it.prov, vyat=it.vyat, solid=it.solid)

    def parse_padapatha_items(pp_body: str):
        return [_coerce_item(x) for x in _accent_core.rec_parse_padapatha_items(pp_body)]

    def format_padapatha_summary(n_vyat: int, p_total: int, *, shAkha_label: str | None = None) -> str:
        return _accent_core.rec_format_padapatha_summary(n_vyat, p_total, shAkha_label)

    def format_filled_vp_summary(orig_summary: str, n_vyat: int, p_total: int, *, mula_has_accents: bool = True) -> str:
        return _accent_core.rec_format_filled_vp_summary(orig_summary, n_vyat, p_total, mula_has_accents)

    def format_suggested_vp_summary(orig_summary: str, n_vyat: int, p_total: int) -> str:
        return _accent_core.rec_format_suggested_vp_summary(orig_summary, n_vyat, p_total)

    def unwrap_stale_suggestions(vp_body: str, items, *, extra_invalid_olds=frozenset()):
        return _accent_core.rec_unwrap_stale_suggestions(vp_body, list(items), list(extra_invalid_olds))

    def normalize_vp_bolding_splits(vp_text: str):
        return _accent_core.rec_normalize_vp_bolding_splits(vp_text)

    # NOTE: reconcile_vp_suggestions / fill_vp_accents_from_padapatha Rust
    # ports diverge on mirror-coalesce/ayānta merges; the original Python
    # implementations above remain primary for those two orchestrators.
    def find_js_include_spans(markdown_text: str):
        return _accent_core.rec_find_js_include_spans(markdown_text)
