"""Selective Devanāgarī Sanskrit-span hyphenation inside mixed-language Markdown.

Designed for Hindi, English, or other vernacular scholarly prose containing
embedded Sanskrit verses, blockquotes, and inline quotations. Leaves
vernacular prose, headings, TOML/YAML frontmatter, code blocks, and editorial
metadata untouched while applying :func:`doc_curation.sanskrit.hyphenator.hyphene`
and merger-veto restoration only to verified Sanskrit spans.
"""
from __future__ import annotations

from collections.abc import Callable, Iterable
import regex

from indic_transliteration import sanscript

from doc_curation.llm.proofreader.guards import (
  canonical_sandhi_skeleton,
  mask_protected_blocks,
  rejoin_merger_violations,
  restore_protected_blocks,
)
try:
  from doc_curation import _core as _rust_core
except Exception:
  _rust_core = None

from md_curation.content_processor.details.common import replace_detail_blocks

DEFAULT_NON_SANSKRIT_WORDS: frozenset[str] = frozenset({
  "है", "हैं", "था", "थी", "थे", "का", "की", "के", "को", "में", "से", "पर", "ने", "और", "या",
  "यह", "वह", "कि", "नहीं", "भी", "ही", "तो", "हो", "गया", "गई", "गए", "रहा", "रही", "रहे",
  "कर", "कहा", "करते", "कहते", "लिखा", "होता", "होती", "होते", "उसी", "हमने", "हमारा", "हमारी",
  "उनके", "इनके", "उनका", "उनकी", "जिस", "जब", "तब", "क्योंकि", "लेकिन", "जैसे", "ऐसे",
  "यहाँ", "वहाँ", "जहाँ", "कहाँ", "कब", "कौन", "क्या", "कोई", "कुछ", "सब", "सभी", "अपने", "अपनी",
  "अपना", "करने", "वाले", "वाली", "वाला", "लिए", "साथ", "बाद", "पहले", "बिना", "द्वारा",
  "सकता", "सकती", "सकते", "जाता", "जाती", "जाते", "दिया", "दिए", "दी", "लिया", "ली",
  "हुआ", "हुई", "हुए", "कहकर", "बताया", "बताते", "मानते", "किया", "किए", "छपे", "छपा",
  "लगता", "बनकर", "दिखाया", "पड़ता", "चाहिए", "परन्तु", "परंतु", "किन्तु", "एक", "दो", "तीन",
  "इसमें", "उसमें", "उनमें", "इनमें", "जिसमें", "जिसका", "जिसकी", "जिसके", "उनसे", "इनसे",
  "उनको", "इनको", "हमको", "हमसे", "हमपर", "आप", "मैं", "तुम", "वे", "ये", "अभी", "कभी",
  "यही", "वही", "इस", "उस", "इन", "उन", "किस", "किसे", "किसी", "बहुत", "बड़ा", "बड़ी", "बड़े",
  "होगा", "होगी", "होंगे", "करना", "कहना", "मिलता", "मिलती", "मिलते", "छोड़ा", "छोड़े",
  "लिखते", "कहता", "कहती", "देता", "देती", "देते", "लेता", "लेती", "लेते", "पाता", "बना", "बनी",
  "पड़ा", "पड़ी", "गयी", "गये", "गयीं", "जाएगा", "जाएगी", "जाएँगे", "चाहते", "करता", "करती",
  "रहता", "रहती", "रहते", "आता", "आती", "आते", "जाना", "आना", "होकर", "बनता", "बनती",
  "लगा", "लगी", "लगे", "लगाया", "लगायी", "बोलने", "सुनकर", "देखकर",
  "हिन्दी", "हिंदी", "संस्कृत", "केवल", "इतना", "इतनी", "इतने", "जितना", "जितनी", "जितने",
  "उतना", "उतनी", "उतने", "पूरी", "पूरा", "पूरे", "दूसरा", "दूसरी", "दूसरे", "पहला", "पहली", "पहले",
  "अच्छा", "अच्छी", "अच्छे", "सही", "गलत", "बात", "बातें", "लोग", "लोगों", "तरह", "अर्थात्",
  "हूँ", "हों", "नही", "सकें", "चाहे", "मिला", "मिली", "मिले", "रखा", "रखी", "रखे", "बोल",
})

DEFAULT_UNSPLIT_WORDS: frozenset[str] = frozenset({
  "चातुर्वर्ण्य-संस्कृति-विमर्श", "श्रीसनातनधर्मालोक", "बृहद्देवता", "वायुपुराण", "मत्स्यपुराण",
  "ब्रह्मांडपुराण", "स्कंदपुराण", "मार्कंडेयपुराण", "बृहद्धर्मपुराण", "विष्णुपुराण", "पद्मपुराण",
  "महाभारत", "रामायण", "मनुस्मृति", "याज्ञवल्क्यस्मृति", "पराशरमाधवीय", "पराशरस्मृति",
  "धर्मकोश", "धर्मशास्त्र", "नीतिमंजरी", "अमरकोश", "ऋग्वेद", "यजुर्वेद", "अथर्ववेद",
  "तैत्तिरीय", "आरण्यक", "निरुक्त", "अष्टाध्यायी", "महाभाष्य", "शांतिपर्व", "आदिपर्व",
  "सभापर्व", "द्रोणपर्व", "अनुशासनपर्व", "सेतुखंड", "प्रभासखंड", "नागरखंड", "सह्याद्रिखंड",
  "करपात्री", "दीनानाथ", "महेश्वरानंद", "शंकराचार्य", "विश्वामित्र", "दीर्घतमा", "कक्षीवान्",
  "काक्षीवान्", "तथाकथित", "मूललेख", "वेदार्थपारिजात", "भावार्थदीपिका", "मिताक्षरा",
})

_SANSKRIT_SLP1_SUFFIXES = (
  "ena", "eRa", "At", "Ad", "Am", "AM", "An", "ezu", "EH", "BiH", "ByaH", "ByAm",
  "yAH", "yAM", "yAm", "asya", "At", "tvA", "tum", "ati", "anti", "ante", "yate",
  "nute", "Eva", "iva", "iti", "syAt", "Bavet",
)
_SANSKRIT_SLP1_PARTICLES = frozenset({"ca", "tu", "hi", "api", "eva", "iva", "vA", "iti"})
_DEV_WORD_RE = regex.compile(r"[\u0900-\u0963\u0971-\u097f]+")
_SANSKRIT_MARKER_RE = regex.compile(r"[ःऽ॥]|[\u0915-\u0939]\u094d(?:\s|$|[।॥\"'’”\)])")
_EDITORIAL_MARKER_RE = regex.compile(r"\[\[[^\]]+\]\]|\[\^[^\]\s]+\]:?")
_PURE_PAGE_MARKER_RE = regex.compile(r"\[\[P\d+[a-zA-Z]?\]\]")
_DOUBLE_QUOTE_RE = regex.compile(r'(["“])([^"”\n]{4,})(["”])')
_SINGLE_QUOTE_RE = regex.compile(r"(['‘])([^'’\n]{4,})(['’])")


def _has_sanskrit_ending(word: str) -> bool:
  slp = sanscript.transliterate(word, sanscript.DEVANAGARI, sanscript.SLP1)
  return (
    slp in _SANSKRIT_SLP1_PARTICLES
    or slp.endswith(_SANSKRIT_SLP1_SUFFIXES)
    or (len(slp) >= 4 and slp != "evaM" and slp.endswith(("aM", "am")))
    or (len(slp) >= 6 and slp.endswith("O"))
  )


def is_sanskrit_span(
  span: str,
  *,
  non_sanskrit_words: Iterable[str] = DEFAULT_NON_SANSKRIT_WORDS,
  unsplit_words: Iterable[str] = DEFAULT_UNSPLIT_WORDS,
) -> bool:
  """Return True if ``span`` is plausibly Devanāgarī Sanskrit rather than vernacular prose."""
  if not span or regex.search(r"[A-Za-z]{3,}", span):
    return False
  words = _DEV_WORD_RE.findall(span)
  if not words:
    return False
  non_skt = non_sanskrit_words if isinstance(non_sanskrit_words, (frozenset, set)) else frozenset(non_sanskrit_words)
  if any(w in non_skt for w in words):
    return False
  unsplit = unsplit_words if isinstance(unsplit_words, (frozenset, set)) else frozenset(unsplit_words)
  if len(words) == 1 and words[0] in unsplit:
    return False
  if _SANSKRIT_MARKER_RE.search(span):
    return True
  if len(words) >= 2 and any(_has_sanskrit_ending(w) for w in words):
    return True
  return (
    len(words) == 1
    and (
      len(words[0]) >= 14
      or (len(words[0]) >= 9 and _has_sanskrit_ending(words[0]))
    )
    and not words[0].endswith(("ता", "पन", "वाला"))
  )


def hyphenate_sanskrit_span(
  span: str,
  *,
  hyphenate_fn: Callable[[str], str] | None = None,
) -> str:
  """Hyphenate a single Sanskrit span while masking editorial markers and enforcing guards."""
  if not span:
    return span
  if hyphenate_fn is None:
    from . import hyphene
    hyphenate_fn = lambda s: hyphene(s, clause_newlines=False)

  masks: dict[str, str] = {}

  def _mask(match: regex.Match) -> str:
    key = f" §M{len(masks)}§ "
    masks[key] = match.group(0)
    return key

  masked = _EDITORIAL_MARKER_RE.sub(_mask, span)
  out = hyphenate_fn(masked)
  out = rejoin_merger_violations(masked, out)
  if canonical_sandhi_skeleton(out) != canonical_sandhi_skeleton(masked):
    return span
  for key, orig in masks.items():
    out = out.replace(key.strip(), orig).replace(key, orig)
  return regex.sub(r" {2,}", " ", out)


def _record_and_hyphenate(
  inner: str,
  *,
  non_sanskrit_words: Iterable[str],
  unsplit_words: Iterable[str],
  hyphenate_fn: Callable[[str], str] | None,
  record_diffs: list[tuple[str, str]] | None,
) -> str | None:
  if not is_sanskrit_span(inner, non_sanskrit_words=non_sanskrit_words, unsplit_words=unsplit_words):
    return None
  updated = hyphenate_sanskrit_span(inner, hyphenate_fn=hyphenate_fn)
  if updated != inner and record_diffs is not None:
    record_diffs.append((inner, updated))
  return updated


def _hyphenate_quote_spans(
  text: str,
  quote_re: regex.Pattern,
  *,
  non_sanskrit_words: Iterable[str],
  unsplit_words: Iterable[str],
  hyphenate_fn: Callable[[str], str] | None,
  record_diffs: list[tuple[str, str]] | None,
  nested_quote_re: regex.Pattern | None = None,
) -> str:
  def _replace(match: regex.Match) -> str:
    lq, inner, rq = match.group(1), match.group(2), match.group(3)
    updated = _record_and_hyphenate(
      inner,
      non_sanskrit_words=non_sanskrit_words,
      unsplit_words=unsplit_words,
      hyphenate_fn=hyphenate_fn,
      record_diffs=record_diffs,
    )
    if updated is not None:
      return f"{lq}{updated}{rq}"
    if nested_quote_re is not None and any(q in inner for q in ("'", "‘")):
      nested = _hyphenate_quote_spans(
        inner,
        nested_quote_re,
        non_sanskrit_words=non_sanskrit_words,
        unsplit_words=unsplit_words,
        hyphenate_fn=hyphenate_fn,
        record_diffs=record_diffs,
      )
      return f"{lq}{nested}{rq}"
    return match.group(0)

  return quote_re.sub(_replace, text)


def _mask_non_prose(text: str, *, protect_summary_details: bool) -> tuple[str, dict[str, str]]:
  masked, masks = mask_protected_blocks(text, protect_markdown_containers=True)
  if protect_summary_details:
    def _mask_detail(block) -> str:
      key = f"<<SUMMARY_{len(masks):04d}>>"
      masks[key] = block.raw
      return key

    masked = replace_detail_blocks(
      masked,
      _mask_detail,
      title_pattern=r"(?is).*\bsummary\b.*",
      skip_js_includes=False,
      recursive=False,
    )
  return masked, masks


def hyphenate_mixed_markdown(
  text: str,
  *,
  non_sanskrit_words: Iterable[str] = DEFAULT_NON_SANSKRIT_WORDS,
  unsplit_words: Iterable[str] = DEFAULT_UNSPLIT_WORDS,
  hyphenate_fn: Callable[[str], str] | None = None,
  protect_summary_details: bool = True,
  record_diffs: list[tuple[str, str]] | None = None,
) -> str:
  """Selectively hyphenate Sanskrit blockquotes and quotes in mixed-language Markdown."""
  if not text:
    return text
  masked, masks = _mask_non_prose(text, protect_summary_details=protect_summary_details)

  out_lines: list[str] = []
  for line in masked.splitlines():
    trailing_break = "  " if line.endswith("  ") else ""
    core = line[:-2] if trailing_break else line
    stripped = core.strip()

    if (
      not stripped
      or stripped.startswith(("#", "| ---", "<<"))
      or _PURE_PAGE_MARKER_RE.fullmatch(stripped)
    ):
      out_lines.append(line)
      continue

    if core.lstrip().startswith(">"):
      bq_m = regex.match(r"^(\s*>\s*)(.*)$", core)
      if bq_m:
        pref, body = bq_m.groups()
        updated = _record_and_hyphenate(
          body,
          non_sanskrit_words=non_sanskrit_words,
          unsplit_words=unsplit_words,
          hyphenate_fn=hyphenate_fn,
          record_diffs=record_diffs,
        )
        if updated is not None:
          out_lines.append(pref + updated + trailing_break)
          continue

    updated_core = _hyphenate_quote_spans(
      core,
      _DOUBLE_QUOTE_RE,
      non_sanskrit_words=non_sanskrit_words,
      unsplit_words=unsplit_words,
      hyphenate_fn=hyphenate_fn,
      record_diffs=record_diffs,
      nested_quote_re=_SINGLE_QUOTE_RE,
    )

    dq_masks: dict[str, str] = {}

    def _mask_dq(match: regex.Match) -> str:
      key = f"@@DQ{len(dq_masks)}@@"
      dq_masks[key] = match.group(0)
      return key

    tmp = _DOUBLE_QUOTE_RE.sub(_mask_dq, updated_core)
    tmp = _hyphenate_quote_spans(
      tmp,
      _SINGLE_QUOTE_RE,
      non_sanskrit_words=non_sanskrit_words,
      unsplit_words=unsplit_words,
      hyphenate_fn=hyphenate_fn,
      record_diffs=record_diffs,
    )
    for key, orig in dq_masks.items():
      tmp = tmp.replace(key, orig)
    out_lines.append(tmp + trailing_break)

  joined = "\n".join(out_lines)
  if text.endswith("\n") and not joined.endswith("\n"):
    joined += "\n"
  return restore_protected_blocks(joined, masks)


# --- Rust core delegation ---
if _rust_core is not None:
  _py_is_sanskrit_span = is_sanskrit_span
  def is_sanskrit_span(span: str, *, non_sanskrit_words=DEFAULT_NON_SANSKRIT_WORDS, unsplit_words=DEFAULT_UNSPLIT_WORDS) -> bool:
    try:
      ns = list(non_sanskrit_words) if not isinstance(non_sanskrit_words, (list, tuple)) else list(non_sanskrit_words)
      us = list(unsplit_words) if not isinstance(unsplit_words, (list, tuple)) else list(unsplit_words)
      return _rust_core.is_sanskrit_span(span, non_sanskrit_words=ns, unsplit_words=us)
    except Exception:
      return _py_is_sanskrit_span(span, non_sanskrit_words=non_sanskrit_words, unsplit_words=unsplit_words)
