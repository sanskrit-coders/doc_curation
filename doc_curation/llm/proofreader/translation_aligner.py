"""Bilingual Sanskrit<->English monotonic DP aligner & LLM post-guard for ``translation_matcher``.

Pure logic ported to Rust (``doc_curation._core``). This module is a thin Python shell.
"""
from __future__ import annotations

from doc_curation import _core


def is_skippable_core(core_text: str) -> bool:
  """Return True if ``core_text`` is a bare rhetorical question, colophon, or synonym gloss."""
  return _core.is_skippable_core(core_text)


def candidate_word_starts(en_words: list[str]) -> dict[int, float]:
  """Map valid span-start word indices ``0..len(en_words)`` to boundary bonuses."""
  return dict(_core.ta_candidate_word_starts(list(en_words)))


def _iast_slp1_tokens(en_words):
  return _core.iast_slp1_tokens(list(en_words))


def find_core_anchor_hits(core_text, en_words, iast_stems=None):
  """Identify opening pivot positions and lexical/IAST word hits for ``core_text``."""
  return _core.find_core_anchor_hits(
    core_text, list(en_words),
    [tuple(x) for x in iast_stems] if iast_stems is not None else None)


def parse_translation_matcher_prompt(prompt_text: str):
  """Parse ``(c_start, cores, en_words, upcoming_cores)`` from a matcher prompt."""
  return _core.parse_translation_matcher_prompt(prompt_text)



def align_cores_to_formatted_translation(cores: list[str], en_text: str) -> list[str]:
  """Align ordered Sanskrit ``cores`` onto formatted English ``en_text``, preserving source newlines."""
  return list(_core.align_cores_to_formatted_translation(list(cores), en_text))


def align_cores_to_translation_dp(
  cores: list[str],
  en_words: list[str],
  *,
  c_start: int = 0,
  upcoming_cores: list[str] | None = None,
) -> dict:
  """Align ``cores`` monotonically to ``en_words`` (`{"starts", "skip", "next_en"}`)."""
  return _core.align_cores_to_translation_dp(list(cores), list(en_words), c_start, upcoming_cores)


def local_translation_generate_fn(prompt_text: str) -> str:
  """Drop-in zero-GPU ``generate_fn`` for ``doc_curation.llm.translation_matcher``."""
  return _core.local_translation_generate_fn(prompt_text)


def refine_translation_mapping(raw_reply: str, prompt_text: str) -> str:
  """Validate & boundary-snap an LLM JSON reply for ``translation_matcher``,
  falling back to ``align_cores_to_translation_dp`` on malformed output."""
  return _core.refine_translation_mapping(raw_reply, prompt_text)
