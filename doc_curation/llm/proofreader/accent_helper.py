"""RAG-grounded Vedic ``पद-पाठः (यान्त्रिकः)`` helper for the ``/accenting`` skill.

Dict parsing/indexing/lookup ported to Rust (``doc_curation._core``).
Samasa decomposition stays in Python (uses hyphenator-backed lexicon) and feeds
member candidates to Rust lookup.
"""
from __future__ import annotations

import os
import regex
from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent

from doc_curation import _core
from doc_curation.sanskrit.accent.samasa import decompose_samasa_for_padasvara
from .prompts import PADAPATHA_ACCENT_SYSTEM_PROMPT

DEFAULT_DICT_ROOT = _core.ah_padasvara_data_available.__doc__ and "/home/vvasuki/gitland/indic-dict/dicts" or "/home/vvasuki/gitland/indic-dict/dicts"
DEFAULT_DICT_ROOT = "/home/vvasuki/gitland/indic-dict/dicts"

_PADASVARA_REL_PATHS = (
  ("RV", "stardict-sanskrit-kAvya/rv-padasvara-dev/rv-padasvara-dev.babylon"),
  ("TS", "stardict-sanskrit-kAvya/kyv-ts-padasvara/kyv-ts-padasvara.babylon"),
  ("AV", "stardict-sanskrit-kAvya/av-padasvara/av-padasvara.babylon"),
  ("MW", "stardict-sanskrit/sa-head/en-entries/mw-cologne/mw-cologne.babylon"),
)


def padasvara_data_available(dict_root: str = DEFAULT_DICT_ROOT) -> bool:
  """Whether the indic-dict padasvara/MW babylon lexica backing lookups are installed."""
  return _core.ah_padasvara_data_available(dict_root)


def _stem_fallbacks(clean_tok: str) -> list[str]:
  return list(_core.ah_stem_fallbacks(clean_tok))


def retrieve_accent_candidates(
  mula_text: str,
  *,
  dict_root: str = DEFAULT_DICT_ROOT,
) -> list[str]:
  """Look up candidate lexical accents for whole tokens, inflected stems, and samāsa/sandhi members."""
  bare = accent.strip_accents(mula_text)
  tokens = [t for t in regex.findall(r"[\u0900-\u0963\u0971-\u097f\-ऽ]+", bare) if len(t) >= 2]
  member_candidates_by_token: dict[str, list[str]] = {}
  for tok in tokens:
    mcs = []
    for mc in decompose_samasa_for_padasvara(tok):
      mcs.append(mc)
    member_candidates_by_token[tok] = mcs
  return list(_core.ah_retrieve_accent_candidates_from_members(mula_text, dict_root, member_candidates_by_token))


def format_padapatha_user_prompt(
  mula_text: str,
  *,
  commentary_text: str = "",
  translation_text: str = "",
  lexicon_hits: list[str] | None = None,
) -> str:
  """Construct the context-grounded user prompt for ``पद-पाठः (यान्त्रिकः)`` generation."""
  us_proj = accent.to_US_accents(mula_text.strip(), pauses=r"[।॥,;]+")
  return _core.ah_format_padapatha_user_prompt(
    mula_text, us_proj, commentary_text=commentary_text, translation_text=translation_text, lexicon_hits=list(lexicon_hits or []),
  )
