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
  n = len(en_words)
  cands: dict[int, float] = {0: 3.0, n: 2.5}
  conj_starts = {"or", "and", "nor", "but", "yet", "for", "so", "where", "when", "which", "who", "that", "as"}
  for i in range(1, n):
    prev = en_words[i - 1]
    cur = en_words[i]
    cur_low = cur.lstrip("('\"“‘-–—").lower()
    if cur.startswith(("--", "—", "–")):
      cands[i] = 3.2
    elif prev.endswith((".", "?", "!", ".'", '".', "'.", '".', ").", "?'", '?"', "'?", '"?')):
      cands[i] = 2.6
    elif prev.endswith((";", ":", ";'", ":'", "';", '";', "':", '":')):
      cands[i] = 1.8
    elif prev.lower() in ("&c.", "etc.", "&c.,"):
      cands[i] = 2.0
    elif prev.endswith((",", ",'", ',"', "',", '",', "),")) or cur.startswith(("'", '"', "‘", "“", "(")):
      cands[i] = 0.8
    elif cur_low in conj_starts:
      cands[i] = 0.6
  return cands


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
