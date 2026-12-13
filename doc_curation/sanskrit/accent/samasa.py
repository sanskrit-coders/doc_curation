"""Hyphenator-backed samāsa & sandhi member decomposition for pada-svara lookup.

Pure decomposition logic is ported to Rust (``doc_curation._core``). The lexicon
lookup (marisa-trie ``.trie`` files + hyphenator) remains a Python glue seam
because the MARISA BytesTrie format has no pure-Rust reader in this workspace;
the Python shell wires the real lexicon into the Rust core.
"""

from __future__ import annotations

from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent
import regex

from doc_curation import _core

_SPLIT_SEPS_RE = regex.compile(r"[\s\-–—ऽ]+")
_PARASAVARNA_RE = regex.compile(
    r"ङ्(?=[कखगघ])|ञ्(?=[चछजझ])|ण्(?=[टठडढ])|न्(?=[तथदध])|म्(?=[पफबभ])"
)


def normalize_anusvara_dev(word: str) -> str:
  """Convert internal homorganic nasal + stop (``सङ्गत``) to anusvāra (``संगत``) for RV/AV/MW lookup."""
  return _core.normalize_anusvara_dev(word)


class _LexiconAdapter:
  """Adapts Python hyphenator.lexicon functions to the Rust SamasaLexicon trait contract."""

  def __init__(self):
    from doc_curation.sanskrit.hyphenator import hyphenate_word
    from doc_curation.sanskrit.hyphenator.lexicon import (
        is_valid_member_slp1,
        restore_left_member_slp1,
        split_vowel_merger_slp1,
        stem_base_slp1,
        word_count_slp1,
    )
    self._hyphenate_word = hyphenate_word
    self._is_valid_member_slp1 = is_valid_member_slp1
    self._restore_left_member_slp1 = restore_left_member_slp1
    self._split_vowel_merger_slp1 = split_vowel_merger_slp1
    self._stem_base_slp1 = stem_base_slp1
    self._word_count_slp1 = word_count_slp1

  def is_valid_member_slp1(self, slp_w: str, is_right: bool) -> bool:
    return bool(self._is_valid_member_slp1(slp_w, is_right=is_right))

  def restore_left_member_slp1(self, slp_left: str) -> list[str]:
    return list(self._restore_left_member_slp1(slp_left))

  def split_vowel_merger_slp1(self, slp_w: str) -> list[tuple[str, str]]:
    return [tuple(x) for x in self._split_vowel_merger_slp1(slp_w)]

  def stem_base_slp1(self, slp_w: str):
    return self._stem_base_slp1(slp_w)

  def word_count_slp1(self, slp_w: str) -> int:
    return int(self._word_count_slp1(slp_w))

  def hyphenate_word(self, word: str) -> str:
    return str(self._hyphenate_word(word))


def decompose_samasa_for_padasvara(token: str) -> list[str]:
  """Decompose a Devanagari word/compound into candidate lexical members for padasvara lookup."""
  lex = _LexiconAdapter()
  return _core.decompose_samasa_for_padasvara(token, lex)
