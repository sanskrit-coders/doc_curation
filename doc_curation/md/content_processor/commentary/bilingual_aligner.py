"""Generalized bilingual and multi-layer alignment utilities for commentary units.

Provides bracket-safe English sentence segmentation, sandhi-aware pratīka stem
extraction, IDF + position-guarded monotonic fragment alignment (for English,
Hindi, and Sanskrit commentaries/translations), and two-stage k-gram DP +
local-window alignment of alternating ``(sanskrit_quote, translation_text)``
paragraph pairs onto existing root sense-units without re-cutting.
"""

from __future__ import annotations

import collections
from difflib import SequenceMatcher
import math
import re
from typing import Mapping, Sequence
import unicodedata


_EN_STOP = frozenset({
  "the", "a", "an", "of", "to", "in", "is", "are", "be", "been", "being", "was",
  "were", "will", "would", "shall", "should", "can", "could", "may", "might",
  "must", "do", "does", "did", "done", "for", "with", "by", "as", "at", "on",
  "from", "into", "over", "under", "that", "this", "these", "those", "it", "its",
  "his", "her", "their", "our", "your", "my", "me", "him", "them", "us", "we",
  "you", "he", "she", "they", "or", "and", "nor", "but", "yet", "so", "if",
  "then", "than", "too", "very", "often", "also", "just", "only", "even", "still",
  "such", "no", "not", "own", "same", "which", "who", "whom", "whose", "what",
  "when", "where", "how", "why", "there", "here", "all", "any", "both", "each",
  "few", "more", "most", "other", "some", "one", "two", "three", "four", "o", "s",
  "t",
})

_EN_ABBR_NO_ETC = frozenset({
  "cf", "e.g", "i.e", "vs", "viz", "no", "st", "ch", "fig", "p", "pp", "v", "vv",
  "ast", "tr", "al", "ed", "vol", "ibid", "Br", "Su", "Mu", "Ma", "Ch", "Ba",
})

_WORD_RE = re.compile(r"[A-Za-z0-9\u0900-\u0963\u0966-\u097F]+")
_TR_NOTE_RE = re.compile(r"\\?\[[^\]]{10,1600}\\?\]")
_MASK_RE = re.compile(r"\+\+\+\(.*?\)\+\+\+|\[\[.*?\]\]", flags=re.S)
_CIT_RE = re.compile(r"\([^)]*[०-९0-9।.?][^)]*\)")
_PRATIKA_VERB_RE = re.compile(
  r"(?:आह|(?<=[मदरतन])ाह|व्याचष्टे|दर्शयति|अवतारयति|स्पष्टयति|विवृणोति|निगमयति|"
  r"कथयति|स्मारयति|शङ्कते|पृच्छति|आक्षिपति)(?:\s*[–—-]+\s*|\s+)"
  r"([^\s।,]+(?:\s+[^\s।,]+)?)\s*।"
)

_DEVA_VIRAMA_VOWEL = {
  "अ": "", "आ": "ा", "इ": "ि", "ई": "ी", "उ": "ु", "ऊ": "ू",
  "ऋ": "ृ", "ए": "े", "ऐ": "ै", "ओ": "ो", "औ": "ौ",
}
_DEVA_NASALS = frozenset("ङञणनम")
_DEVA_VIR = "\u094d"
_DIGIT_MAP = str.maketrans("०१२३४५६७८९।", "0123456789.")

_HI_DISC = (
  (re.compile(r"पू[०0₀]|आशङ्का|शङ्का"), ("ननु", "चेत्", "कथं", "कथम्", "किं")),
  (re.compile(r"उ[०0₀]|समाधान|उत्तर"), ("उच्यते", "आह", "न ", "परिहार")),
  (re.compile(r"अतः|इसलिये|सुतरां"), ("अतः", "तस्मात्")),
  (re.compile(r"इसके सिवा|किञ्च"), ("किञ्च", "किं च")),
)

DEFAULT_VEDANTA_GLOSSARY: dict[str, tuple[str, ...]] = {
  "objection": ("ननु", "चेत्", "आशङ्क", "चोद्य", "कथं", "कथम्", "किं", "किम्"),
  "opponent": ("ननु", "चेत्", "आह", "वदन्ति", "परे", "केचित्"),
  "counter": ("ननु", "चेत्", "सत्यम्"),
  "vedantin": ("न ", "उच्यते", "परिहार", "अत्रोच्यते", "समाधान"),
  "reply": ("न ", "उच्यते", "तत्र", "परिहार"),
  "therefore": ("तस्मात्", "अतः", "तेन"),
  "hence": ("अतः", "तस्मात्", "अत एव"),
  "similarly": ("तथा", "एवम्", "तद्वत्"),
  "further": ("किञ्च", "किं च", "अपि च"),
  "moreover": ("किञ्च", "किं च", "अपि च"),
  "self": ("आत्म", "प्रत्यग्"),
  "brahman": ("ब्रह्म",),
  "action": ("कर्म", "क्रिया"),
  "actions": ("कर्म", "क्रिया"),
  "inaction": ("अकर्म",),
  "duty": ("धर्म", "कर्म", "कर्तव्य"),
  "duties": ("धर्म", "कर्म"),
  "knowledge": ("ज्ञान", "विद्या", "विज्ञान", "दर्शन", "विद्"),
  "enlightened": ("विद्व", "ज्ञानि", "तत्त्ववित्", "ज्ञानी"),
  "unenlightened": ("अविद्व", "अज्ञ"),
  "ignorant": ("अविद्व", "अज्ञ"),
  "ignorance": ("अविद्या", "अज्ञान", "मोह"),
  "renunciation": ("संन्यास", "त्याग", "परित्याग"),
  "renounce": ("संन्य", "त्यज्", "त्याग"),
  "abandon": ("त्यज्", "त्याग", "परित्याग"),
  "liberation": ("मोक्ष", "मुक्ति", "निर्वाण", "कैवल्य", "अमृत"),
  "lord": ("भगव", "ईश्वर", "परमेश्वर", "नारायण", "वासुदेव"),
  "scripture": ("शास्त्र", "श्रुति", "आगम", "वेद", "उपनिषद्"),
  "scriptures": ("शास्त्र", "श्रुति", "आगम", "वेद"),
  "upanisad": ("श्रुति", "उपनिष"),
  "upanisads": ("श्रुति", "उपनिष"),
  "mind": ("मनस्", "मनः", "मनसा", "चित्त", "अन्तःकरण"),
  "intellect": ("बुद्धि", "धी"),
  "body": ("देह", "शरीर", "काय", "क्षेत्र"),
  "organs": ("इन्द्रिय", "करण"),
  "senses": ("इन्द्रिय", "करण"),
  "sense": ("इन्द्रिय", "करण"),
  "sacrifice": ("यज्ञ", "हवन", "होम"),
  "sacrifices": ("यज्ञ",),
  "ladle": ("अर्पण", "स्रुक्"),
  "oblation": ("हवि", "आहुति"),
  "oblations": ("हवि",),
  "fire": ("अग्नि", "वह्नि"),
  "silver": ("रजत",),
  "nacre": ("शुक्ति",),
  "pot": ("घट",),
  "cloth": ("पट",),
  "clay": ("मृद्", "मृत्"),
  "barren": ("वन्ध्या",),
  "hare": ("शश",),
  "horns": ("विषाण", "शृङ्ग"),
  "moon": ("चन्द्र",),
  "moons": ("चन्द्र",),
  "stump": ("स्थाणु",),
  "tree": ("स्थाणु", "वृक्ष"),
  "cow": ("गौः", "गो"),
  "horse": ("अश्व",),
  "white": ("शुक्ल",),
  "black": ("कृष्ण",),
  "potter": ("कुलाल",),
  "wheel": ("चक्र",),
  "stick": ("दण्ड",),
  "image": ("प्रतिमा",),
  "images": ("प्रतिमा",),
  "nonexistence": ("अभाव", "असत्", "नास्ति"),
  "nonexistent": ("असत्", "अभाव"),
  "existent": ("सत्", "भाव"),
  "existence": ("सत्", "सत्ता", "भाव", "अस्ति"),
  "immutable": ("अविक्रिय", "कूटस्थ", "निर्विकार"),
  "changeless": ("अविक्रिय", "निर्विकार"),
  "indestructible": ("अविनाश", "अव्यय"),
  "eternal": ("नित्य", "शाश्वत"),
  "origination": ("उत्पत्ति", "जन्म"),
  "destruction": ("नाश", "विनाश", "प्रध्वंस"),
  "antecedent": ("प्रागभाव", "प्राग्"),
  "inherence": ("समवाय",),
  "inherent": ("समवेत", "समवाय"),
  "relationship": ("संबन्ध", "सम्बन्ध"),
  "relation": ("संबन्ध", "सम्बन्ध", "सम्बन्धी"),
  "agent": ("कर्तृ", "कर्ता", "कारक"),
  "agentship": ("कर्तृत्व",),
  "result": ("फल", "कार्य"),
  "results": ("फल", "कार्य"),
  "fruit": ("फल",),
  "cause": ("कारण", "हेतु"),
  "causes": ("कारण", "हेतु"),
  "effect": ("कार्य",),
  "word": ("शब्द", "पद"),
  "words": ("शब्द", "पद"),
  "compound": ("समास", "समस्त", "बहुव्रीहि"),
  "genus": ("जाति",),
  "quality": ("गुण",),
  "qualities": ("गुण",),
  "attributes": ("विशेष", "गुण"),
  "negation": ("प्रतिषेध", "निषेध"),
  "contradictory": ("विरुद्ध", "विरोध", "विप्रतिषिद्ध"),
  "example": ("दृष्टान्त", "उदाहरण"),
  "killer": ("हन्तृ", "हन्ता", "हनन"),
  "kill": ("हन्ति", "हनन", "घातयति"),
  "killing": ("हनन", "हन्ते"),
  "monk": ("संन्यासि", "यति", "परिव्राज"),
  "vaisesikas": ("वैशेषिक", "काणाद"),
  "kanada": ("काणाद",),
  "sankhyas": ("साङ्ख्य", "सांख्य"),
  "transformation": ("परिणाम", "विकार"),
  "manifestation": ("अभिव्यक्ति",),
  "disappearance": ("तिरोभाव",),
  "superimposed": ("अध्यारोप", "अध्यास"),
  "defect": ("दोष",),
  "fault": ("दोष",),
  "evil": ("दोष", "पाप"),
  "fear": ("भय",),
  "grieve": ("शुच", "शोक"),
  "sorrow": ("शोक", "दुःख"),
  "doubt": ("संशय", "सन्देह"),
  "valid": ("प्रमाण",),
  "perception": ("प्रत्यक्ष",),
  "inference": ("अनुमान",),
  "dyad": ("द्व्यणुक",),
  "knowable": ("ज्ञेय",),
  "knower": ("क्षेत्रज्ञ", "ज्ञ", "वित्", "विद्व"),
  "field": ("क्षेत्र",),
  "beginningless": ("अनादि",),
  "immortality": ("अमृत",),
  "supersensuous": ("अतीन्द्रिय",),
  "adjuncts": ("उपाधि", "करणोपाधि"),
  "deluded": ("मोह", "विमुह्य"),
  "desire": ("काम", "इच्छा", "चिकीर्ष"),
  "death": ("मरण", "मृत्यु", "प्रयाण"),
  "birth": ("जन्म", "जाति"),
  "mantra": ("मन्त्र",),
  "verse": ("श्लोक",),
  "rope": ("रज्जु", "रज्ज्व"),
  "snake": ("सर्प",),
  "lamp": ("प्रदीप", "दीप"),
  "light": ("प्रकाश", "प्रदीप", "दीप"),
  "darkness": ("तमस्", "तमो", "अन्धकार"),
  "purposeless": ("अनर्थक",),
  "cutting": ("छेदन",),
  "friction": ("मन्थन",),
  "accessories": ("कारक", "साधन"),
}


def _matched_bracket_ranges(text: str, max_span: int = 1600) -> bytearray:
  """Mark only properly matched ``(...)`` / ``[...]`` spans up to ``max_span``."""
  n = len(text)
  in_br = bytearray(n)
  stacks: dict[str, list[int]] = {"(": [], "[": []}
  pair = {")": "(", "]": "["}
  for i, ch in enumerate(text):
    if ch in stacks:
      stacks[ch].append(i)
    elif ch in pair:
      op = pair[ch]
      if stacks[op]:
        st = stacks[op].pop()
        if i - st <= max_span:
          for k in range(st, i + 1):
            in_br[k] = 1
  return in_br


def _protect_quotes(text: str) -> tuple[str, dict[str, str]]:
  """Replace well-formed ``"..."`` / ``'...'`` spans with private-use placeholders."""
  spans: dict[str, str] = {}
  counter = [0]

  def _repl(m: re.Match) -> str:
    ph = f"\uE012{counter[0]}\uE013"
    spans[ph] = m.group(0)
    counter[0] += 1
    return ph

  text = re.sub(r'"[^"\n]{1,300}"', _repl, text)
  text = re.sub(r'"[^"]{1,400}?"', _repl, text)
  text = re.sub(r"(?<![A-Za-z0-9_])'[^'\n]{1,300}'(?![A-Za-z0-9_])", _repl, text)
  text = re.sub(r"(?<![A-Za-z0-9_])'[^']{1,400}'(?![A-Za-z0-9_])", _repl, text)
  return text, spans


def _restore_spans(frags: list[str], spans: Mapping[str, str]) -> list[str]:
  if not spans:
    return frags
  out: list[str] = []
  for frag in frags:
    prev = None
    while prev != frag:
      prev = frag
      for key, val in spans.items():
        if key in frag:
          frag = frag.replace(key, val)
    out.append(frag)
  return out


def _merge_orphans(frags: list[str]) -> list[str]:
  """Merge fragments with no word characters into the preceding fragment."""
  out: list[str] = []
  for frag in frags:
    if not _WORD_RE.search(frag) and out:
      out[-1] = out[-1] + " " + frag
    else:
      out.append(frag)
  return out


def split_english_sentences(text: str, secondary: bool = False) -> list[str]:
  """Split English commentary/translation prose into sentences safely.

  Uses matched-bracket tracking so unclosed ``[`` or ``(`` characters never
  suppress splitting for the remainder of a file, guards abbreviations and
  decimals, splits ``etc.`` only when followed by an uppercase letter, and
  keeps standalone ``[...]`` / ``\\[...]\\]`` translator notes attached to the
  preceding sentence.

  Args:
    text: Input English text.
    secondary: If ``True``, also split at semicolons outside brackets/quotes.
  """
  if not text or not text.strip():
    return []
  protected, qspans = _protect_quotes(text)
  in_br = _matched_bracket_ranges(protected)
  parts: list[str] = []
  buf: list[str] = []
  i, n = 0, len(protected)

  while i < n:
    ch = protected[i]
    if in_br[i]:
      buf.append(ch)
      i += 1
      if ch in ")]" and (i >= n or not in_br[i]):
        pre = "".join(buf[:-1])
        if re.search(r"[.!?]\\?$", pre):
          w_pre = re.findall(r"[A-Za-z]+(?=[.!?]\\?$)", pre)
          if not (w_pre and w_pre[0] in _EN_ABBR_NO_ETC):
            j = i
            while j < n and protected[j] in " \t\n":
              j += 1
            if j < n and (
              protected[j].isupper()
              or protected[j].isdigit()
              or protected[j] in "[\"“(\u0900-\u097F'\\‘"
            ):
              parts.append("".join(buf))
              buf = []
      continue
    if ch == ";" and secondary:
      buf.append(ch)
      i += 1
      parts.append("".join(buf))
      buf = []
      continue
    if ch in ".!?":
      pre = "".join(buf)
      w_plain = re.findall(r"[A-Za-z]+$", pre)
      w_dot = re.findall(r"[A-Za-z]+(?:\.[A-Za-z]+)+$", pre)
      j = i + 1
      while j < n and protected[j] in " \t\n":
        j += 1
      if (w_dot and w_dot[0].lower() in ("e.g", "i.e")) or (w_plain and w_plain[0] in _EN_ABBR_NO_ETC):
        buf.append(ch)
        i += 1
        continue
      if w_plain and w_plain[0] in ("etc", "Etc"):
        if not (j < n and protected[j].isupper()):
          buf.append(ch)
          i += 1
          continue
      if pre and pre[-1].isdigit() and j < n and protected[j].isdigit():
        buf.append(ch)
        i += 1
        continue
      if protected[i + 1 : i + 2] == ch:
        buf.append(ch)
        i += 1
        continue
      buf.append(ch)
      i += 1
      if j < n and (
        protected[j].isupper()
        or protected[j].isdigit()
        or protected[j] in "[\"“(\u0900-\u097F'\\‘"
      ):
        parts.append("".join(buf))
        buf = []
      continue
    buf.append(ch)
    i += 1

  if "".join(buf).strip():
    parts.append("".join(buf))
  parts = _restore_spans(parts, qspans)
  out = [p.strip() for p in parts if p.strip()]
  out = _merge_orphans(out)
  merged: list[str] = []
  for frag in out:
    fs = frag.strip()
    if merged and re.match(r"^\\?\[.*\\?\]$", fs, re.S):
      merged[-1] = merged[-1].rstrip() + " " + fs
    else:
      merged.append(frag)
  return merged


def _normalize_devanagari(raw: str, *, normalize_nasals: bool = False) -> str:
  """Normalize Devanāgarī letters for sandhi-tolerant matching."""
  raw = unicodedata.normalize("NFC", raw or "")
  masked = bytearray(len(raw))
  for m in _MASK_RE.finditer(raw):
    for i in range(m.start(), m.end()):
      masked[i] = 1
  out: list[str] = []
  for i, ch in enumerate(raw):
    if masked[i] or not ("\u0900" <= ch <= "\u097F"):
      continue
    if ch in "\u0964\u0965ऽ\u093c" or "\u0966" <= ch <= "\u096F":
      continue
    out.append("ं" if ch == "ँ" else ch)
  res: list[str] = []
  k = 0
  n = len(out)
  while k < n:
    if out[k] == _DEVA_VIR and k + 1 < n and out[k + 1] in _DEVA_VIRAMA_VOWEL:
      v = _DEVA_VIRAMA_VOWEL[out[k + 1]]
      if v:
        res.append(v)
      k += 2
      continue
    if normalize_nasals and out[k] in _DEVA_NASALS and k + 1 < n and out[k + 1] == _DEVA_VIR:
      res.append("ं")
      k += 2
      continue
    res.append(out[k])
    k += 1
  return "".join(res)


def extract_pratika_stems(text: str) -> list[str]:
  """Extract normalized, sandhi-stripped pratīka stems from a Sanskrit commentary span.

  Prefers ``**...**`` bolded pratīkas; falls back to verb + pratīka + ``।``
  patterns when no bold spans exist. Handles independent ``इति``/``इत्यादिना``/...,
  consonant-fused ``िति``/``ित्यादिना``/... (including ``दिति`` -> ``त``/``द`` and
  ``न्विति`` -> ``नु``), and vowel-sandhi ``ेति``/``ीति``/``ूति`` endings.
  """
  if not text:
    return []
  spans = re.findall(r"\*\*(.+?)\*\*", text, re.S)
  if not spans:
    spans = [m.group(1) for m in _PRATIKA_VERB_RE.finditer(text)]

  stems: list[str] = []
  _iti_suffixes = (
    "इत्यादिना", "इत्यादि", "इत्यनेन", "इत्यस्य", "इति",
    "ित्यादिना", "ित्यादि", "ित्यनेन", "ित्यस्य", "िति",
  )
  for sp in spans:
    s = _normalize_devanagari(sp, normalize_nasals=False)
    if not s:
      continue
    for suf in _iti_suffixes:
      if s.endswith(suf) and len(s) > len(suf) + 1:
        s = s[:-len(suf)]
        break
    else:
      m = re.match(r"^(.*?)([ेीू])(?:ति|त्यादिना|त्यादि|त्यनेन|त्यस्य)$", s)
      if m and len(m.group(1)) >= 2:
        base, v = m.group(1), m.group(2)
        if v == "े":
          stems.append(base)
          if len(base) == 2:
            stems.append(base + "ा")
        elif v == "ी":
          stems.append(base + "ि")
        elif v == "ू":
          stems.append(base + "ु")
        continue
    if s.endswith("्व") and len(s) >= 3:
      stems.append(s[:-2] + "ु")
    if s.endswith("द") and len(s) >= 4:
      stems.append(s[:-1] + "त")
    if s.endswith("म") and len(s) >= 4:
      stems.append(s[:-1] + "ं")
    if len(s) >= 3:
      stems.append(s)
    if len(s) >= 5:
      stems.append(s[:-1])
  return [x for x in dict.fromkeys(stems) if len(x) >= 3]


def _strip_tr_notes(s: str) -> str:
  return _TR_NOTE_RE.sub(" ", s)


def _nums_in(s: str) -> set[str]:
  return set(re.findall(r"\b\d+\.\d+\b", s.translate(_DIGIT_MAP)))


def _bow_deva(text: str) -> list[str]:
  return [w for w in _WORD_RE.findall(text) if len(w) > 1]


def _bow_en(text: str) -> list[str]:
  nfd = unicodedata.normalize("NFD", text.lower())
  folded = "".join(ch for ch in nfd if not unicodedata.combining(ch))
  return [w for w in re.findall(r"[a-z]+", folded) if len(w) > 1 and w not in _EN_STOP]


def _pratika_tokens(text: str) -> list[str]:
  toks: list[str] = []
  for sp in re.findall(r"\*\*(.+?)\*\*", text, re.S):
    toks.extend(_WORD_RE.findall(sp))
  return [w for w in toks if len(w) > 1]


def _skel_lat(s: str) -> str:
  nfd = unicodedata.normalize("NFD", s.lower())
  plain = "".join(c for c in nfd if not unicodedata.combining(c))
  plain = re.sub(r"[^a-z]", "", plain)
  return re.sub(r"[aeiouh]", "", plain)


def _skel_dev(w: str, cache: dict[str, str]) -> str:
  if w not in cache:
    from indic_transliteration import sanscript
    cache[w] = _skel_lat(sanscript.transliterate(w, sanscript.DEVANAGARI, sanscript.IAST))
  return cache[w]


def _dp_monotonic(sim: list[list[float]]) -> list[int]:
  a_len, c_len = len(sim), len(sim[0])
  neg = -1e18
  prev = [0.0] + [neg] * a_len
  back: list[list[int]] = []
  for c in range(c_len):
    pref = [0.0]
    for a in range(a_len):
      pref.append(pref[-1] + sim[a][c])
    cur = [neg] * (a_len + 1)
    bk = [0] * (a_len + 1)
    best, bestk = neg, 0
    for a in range(a_len + 1):
      v = prev[a] - pref[a]
      if v > best:
        best, bestk = v, a
      cur[a] = pref[a] + best
      bk[a] = bestk
    back.append(bk)
    prev = cur
  assign = [0] * a_len
  a = a_len
  for c in range(c_len - 1, -1, -1):
    k = back[c][a]
    for i in range(k, a):
      assign[i] = c
    a = k
  return assign


def align_fragments_to_units(
  frags: Sequence[str],
  units: Sequence[str],
  kind: str = "sa",
  glossary: Mapping[str, Sequence[str]] | None = None,
  w_lin: float = 4.0,
  w_quad: float = 80.0,
) -> list[int]:
  """Monotonically align ordered commentary/translation fragments onto root sense-units.

  Uses IDF-weighted lexical/skeleton/pratīka matching, mild cluster-length
  normalization, and a linear + quadratic positional drift penalty.

  Args:
    frags: Ordered commentary or translation fragments.
    units: Ordered root sense-unit strings.
    kind: Language/style of ``frags``: ``"en"``, ``"hi"``, or ``"sa"``.
    glossary: Optional English-to-Sanskrit stem mapping overriding
      :data:`DEFAULT_VEDANTA_GLOSSARY` (used when ``kind == "en"``).
    w_lin: Linear positional-drift penalty weight.
    w_quad: Quadratic positional-drift penalty weight.

  Returns:
    Non-decreasing list of target unit indices ``[0..len(units)-1]`` of length
    ``len(frags)`` (or ``[]`` if either input is empty).
  """
  if kind not in ("en", "hi", "sa"):
    raise ValueError(f"Unsupported kind {kind!r}; expected 'en', 'hi', or 'sa'")
  a_len, c_len = len(frags), len(units)
  if a_len == 0 or c_len == 0:
    return []
  if c_len == 1:
    return [0] * a_len

  eff_glossary = DEFAULT_VEDANTA_GLOSSARY if glossary is None else glossary
  ctok = [set(_bow_deva(u)) for u in units]
  cjn = [_normalize_devanagari(u, normalize_nasals=False) for u in units]
  cnums = [_nums_in(u) for u in units]

  df_tok: dict[str, int] = {}
  for s in ctok:
    for w in s:
      df_tok[w] = df_tok.get(w, 0) + 1
  log_denom = math.log(c_len + 1.5)

  def _idf_tok(w: str) -> float:
    return math.log((c_len + 1.5) / (df_tok.get(w, 0) + 0.5)) / log_denom

  cskel: list[set[str]] = []
  cskel_long: list[list[str]] = []
  df_sk: dict[str, int] = {}
  df_gl: dict[str, int] = {}
  if kind == "en":
    skel_cache: dict[str, str] = {}
    cskel = [{s for s in (_skel_dev(w, skel_cache) for w in t) if len(s) >= 3} for t in ctok]
    cskel_long = [[s for s in cs if len(s) >= 4] for cs in cskel]
    for cs in cskel:
      for s in cs:
        df_sk[s] = df_sk.get(s, 0) + 1
    df_gl = {
      w: sum(1 for u in units if any(st in u for st in stems))
      for w, stems in eff_glossary.items()
    }

  def _idf_sk(s: str) -> float:
    return math.log((c_len + 1.5) / (df_sk.get(s, 0) + 0.5)) / log_denom

  def _idf_gl(w: str) -> float:
    return math.log((c_len + 1.5) / (df_gl.get(w, 0) + 0.5)) / log_denom

  clen = [max(1, len(x)) for x in cjn]
  med_clen = sorted(clen)[c_len // 2]
  cnorm = [1.0 / (max(1.0, length / max(50.0, med_clen)) ** 0.35) for length in clen]

  if kind == "en":
    flen = [max(1, len(_strip_tr_notes(f).strip())) for f in frags]
  elif kind == "sa":
    flen = [max(1, len(_normalize_devanagari(f, normalize_nasals=False))) for f in frags]
  else:
    flen = [max(1, len(f)) for f in frags]

  tc, tf = float(sum(clen)), float(sum(flen))
  cstart: list[float] = []
  acc = 0.0
  for length in clen:
    cstart.append(acc / tc)
    acc += length
  cend = [cstart[i] + clen[i] / tc for i in range(c_len)]
  fmid: list[float] = []
  acc = 0.0
  for length in flen:
    fmid.append((acc + length / 2.0) / tf)
    acc += length

  sim: list[list[float]] = []
  for a, frag in enumerate(frags):
    f_clean = _strip_tr_notes(frag) if kind == "en" else frag
    fnums = _nums_in(f_clean)
    fs: list[str] = []
    g_hits: list[str] = []
    tk: list[str] = []
    pstems: list[str] = []
    pr: list[str] = []

    if kind == "en":
      toks = list(dict.fromkeys(w for w in _bow_en(f_clean) if len(w) >= 3))
      fs = list(dict.fromkeys(s for s in (_skel_lat(w) for w in toks if len(w) >= 4) if len(s) >= 3))
      g_hits = [w for w in toks if w in eff_glossary]
    elif kind == "sa":
      tk = list(dict.fromkeys(_bow_deva(frag)))
      pstems = extract_pratika_stems(frag)
    else:
      tk = list(dict.fromkeys(_bow_deva(frag)))
      pr = _pratika_tokens(frag)

    row: list[float] = []
    for c in range(c_len):
      s = 0.0
      if fnums and cnums[c]:
        s += 4.0 * len(fnums & cnums[c])
      if kind == "en":
        for x in fs:
          if x in cskel[c]:
            s += 2.2 * _idf_sk(x)
          elif len(x) >= 4:
            for cs in cskel_long[c]:
              if x in cs or cs in x:
                s += 1.2 * _idf_sk(cs)
                break
        for w in g_hits:
          for stem in eff_glossary[w]:
            if stem in units[c]:
              s += 1.3 * _idf_gl(w)
              break
        s *= cnorm[c]
      elif kind == "sa":
        for w in tk:
          if w in ctok[c]:
            s += 1.3 * _idf_tok(w)
          elif len(w) >= 4:
            for cw in ctok[c]:
              if len(cw) >= 4 and (w in cw or cw in w):
                s += 0.7 * _idf_tok(cw)
                break
        s *= cnorm[c]
        if pstems:
          if any(st in cjn[c] for st in pstems):
            s += 6.5
          elif any(st[:4] in cjn[c] for st in pstems if len(st) >= 5):
            s += 2.5
      else:
        for w in tk:
          if w in ctok[c]:
            s += 1.4 * _idf_tok(w)
          elif len(w) >= 4:
            for cw in ctok[c]:
              if len(cw) >= 4 and (w in cw or cw in w):
                s += 0.8 * _idf_tok(cw)
                break
        s *= cnorm[c]
        s += sum(2.5 for w in pr if w in ctok[c])
        for pat, stems in _HI_DISC:
          if pat.search(frag) and any(st in units[c] for st in stems):
            s += 0.8
      d = 0.0
      if fmid[a] < cstart[c]:
        d = cstart[c] - fmid[a]
      elif fmid[a] > cend[c]:
        d = fmid[a] - cend[c]
      row.append(s - (w_lin * d + w_quad * d * d))
    sim.append(row)

  return _dp_monotonic(sim)


def _strip_citations(text: str) -> str:
  return _CIT_RE.sub("", text)


def _coerce_translation_text(val: str | Sequence[str] | None) -> str | None:
  if val is None:
    return None
  if isinstance(val, str):
    return val.strip() or None
  parts = [str(p).strip() for p in val if p is not None and str(p).strip()]
  return "\n\n".join(parts) if parts else None


def align_paired_paragraphs_to_units(
  units: Sequence[str],
  pairs: Sequence[tuple[str, str | Sequence[str] | None]],
  k: int = 8,
) -> dict[int, list[str]]:
  """Align alternating ``(sanskrit_quote, translation_text)`` pairs onto existing units.

  Performs two-stage alignment without re-cutting ``units``:
  1. Global ``k``-gram anchor matching with diagonal bucketing and monotonic DP
     on strong Sanskrit quotes.
  2. Local-window fill (exact substring, shorter k-gram, or ``SequenceMatcher``
     contiguous match) between adjacent locked anchors.

  Args:
    units: Existing ordered root sense-unit strings.
    pairs: Ordered ``(sanskrit_quote, translation_text)`` pairs where
      ``translation_text`` may be a string, sequence of paragraph strings, or
      ``None`` (skipped).
    k: Character k-gram width for Stage 1 global indexing.

  Returns:
    Mapping ``unit_idx -> list[str]`` of aligned translation texts in pair order.
  """
  if not units or not pairs or k < 1:
    return {}

  r_parts: list[str] = []
  unit_of: list[int] = []
  unit_jn_len: list[int] = []
  for uid, u in enumerate(units):
    ju = _normalize_devanagari(u, normalize_nasals=True)
    unit_jn_len.append(len(ju))
    r_parts.append(ju)
    unit_of.extend([uid] * len(ju))
  r_text = "".join(r_parts)
  if not r_text:
    return {}

  gi: dict[str, list[int]] = collections.defaultdict(list)
  for pos in range(len(r_text) - k + 1):
    gi[r_text[pos : pos + k]].append(pos)

  normalized_pairs: list[tuple[str, str]] = []
  active_js: list[int] = []
  for d, t_raw in pairs:
    t_txt = _coerce_translation_text(t_raw)
    idx = len(normalized_pairs)
    normalized_pairs.append((d or "", t_txt or ""))
    if t_txt is not None:
      active_js.append(idx)

  if not active_js:
    return {}

  min_anchor_len = max(16, 2 * k)
  cands: dict[int, list[tuple[int, int, float]]] = {}
  for j in active_js:
    d = normalized_pairs[j][0]
    variants = [_normalize_devanagari(d, normalize_nasals=True)]
    d_nc = _normalize_devanagari(_strip_citations(d), normalize_nasals=True)
    if d_nc and d_nc != variants[0]:
      variants.append(d_nc)
    best_spans: list[tuple[int, int, float]] = []
    for dj in variants:
      nn = len(dj) - k + 1
      if len(dj) < min_anchor_len or nn <= 0:
        continue
      hits = [(p - off, off, p) for off in range(nn) for p in gi.get(dj[off : off + k], ())]
      if not hits:
        continue
      by_b: dict[int, list[tuple[int, int, int]]] = collections.defaultdict(list)
      for h in hits:
        by_b[h[0] // 12].append(h)
      used_b: set[int] = set()
      for b in sorted(by_b.keys(), key=lambda x: -len(by_b[x])):
        if b in used_b:
          continue
        sel: list[tuple[int, int, int]] = []
        for db in (-1, 0, 1):
          if b + db in by_b:
            sel.extend(by_b[b + db])
            used_b.add(b + db)
        cov = len({h[1] for h in sel}) / nn
        if cov >= 0.42:
          st = max(0, min(h[2] for h in sel))
          en = min(len(r_text), max(h[2] + k for h in sel))
          best_spans.append((st, en, cov * len(dj)))
    if best_spans:
      best_spans.sort(key=lambda x: -x[2])
      kept: list[tuple[int, int, float]] = []
      for sp in best_spans:
        if not any(abs(sp[0] - kp[0]) < 15 and abs(sp[1] - kp[1]) < 15 for kp in kept):
          kept.append(sp)
      cands[j] = kept

  opts = [(j, st, en, wt) for j in sorted(cands) for st, en, wt in cands[j]]
  n_opt = len(opts)
  dp = [o[3] for o in opts]
  par = [-1] * n_opt
  for b_idx in range(n_opt):
    jb, stb, _enb, wtb = opts[b_idx]
    bp, bpi = 0.0, -1
    for a_idx in range(b_idx):
      ja, sta, ena, _ = opts[a_idx]
      if ja < jb and sta < stb and ena <= stb + 40 and dp[a_idx] > bp:
        bp, bpi = dp[a_idx], a_idx
    dp[b_idx] = bp + wtb
    par[b_idx] = bpi

  anchors: dict[int, tuple[int, int]] = {}
  if n_opt:
    cur = max(range(n_opt), key=lambda x: dp[x])
    while cur != -1:
      j, st, en, _ = opts[cur]
      anchors[j] = (st, en)
      cur = par[cur]

  a_js = sorted(anchors.keys())
  matched = dict(anchors)
  for j in active_js:
    if j in matched:
      continue
    d = normalized_pairs[j][0]
    prev_j = max((aj for aj in a_js if aj < j), default=None)
    next_j = min((aj for aj in a_js if aj > j), default=None)
    d_jn = _normalize_devanagari(d, normalize_nasals=True)
    lo_base = anchors[prev_j][1] - 35 if prev_j is not None else 0
    if prev_j is not None and len(d_jn) >= 20:
      lo_base = min(lo_base, anchors[prev_j][0])
    lo = max(0, lo_base)
    hi = min(len(r_text), anchors[next_j][0] + 30 if next_j is not None else len(r_text))
    sub = r_text[lo:hi]
    if not sub:
      continue

    variants = [d_jn]
    d_nc = _normalize_devanagari(_strip_citations(d), normalize_nasals=True)
    if d_nc and d_nc != variants[0]:
      variants.append(d_nc)
    if d_jn.endswith("ं") and 3 <= len(d_jn) <= 10:
      variants.append(d_jn[:-1] + "म")

    found_span: tuple[int, int] | None = None
    for dj in variants:
      if not dj:
        continue
      pos = sub.find(dj)
      if pos != -1:
        found_span = (lo + pos, lo + pos + len(dj))
        break
      kk = min(5, len(dj))
      if kk >= 4 and len(sub) >= kk:
        hits: list[tuple[int, int, int]] = []
        for off in range(len(dj) - kk + 1):
          gram = dj[off : off + kk]
          ip = sub.find(gram)
          while ip != -1:
            hits.append((ip - off, off, ip))
            ip = sub.find(gram, ip + 1)
        if hits:
          cnt = collections.Counter(h[0] // 4 for h in hits)
          best = max(cnt, key=lambda b: cnt[b] + cnt.get(b - 1, 0) + cnt.get(b + 1, 0))
          sel = [h for h in hits if abs(h[0] // 4 - best) <= 1]
          cov = len({h[1] for h in sel}) / (len(dj) - kk + 1)
          if cov >= 0.42:
            st = lo + max(0, min(h[2] for h in sel))
            en = lo + min(len(sub), max(h[2] + kk for h in sel))
            found_span = (st, en)
            break
      if len(dj) >= 12 and len(sub) >= 8:
        sm = SequenceMatcher(None, dj, sub, autojunk=False)
        mb = sm.find_longest_match(0, len(dj), 0, len(sub))
        if mb.size >= 10:
          found_span = (lo + mb.b, lo + mb.b + mb.size)
          break

    if found_span is not None:
      matched[j] = found_span

  unit_translations: dict[int, list[str]] = collections.defaultdict(list)
  for j in sorted(matched):
    st, en = matched[j]
    if st >= en or en > len(unit_of):
      continue
    counts = collections.Counter(unit_of[p] for p in range(st, en))
    if not counts:
      continue
    span_len = en - st
    sig_u = [
      u for u in sorted(counts)
      if (counts[u] >= 0.40 * unit_jn_len[u] and counts[u] >= min(8, unit_jn_len[u]))
      or counts[u] >= 0.40 * span_len
    ]
    uid = sig_u[0] if sig_u else max(counts, key=lambda u: counts[u])
    unit_translations[uid].append(normalized_pairs[j][1])

  return dict(unit_translations)
