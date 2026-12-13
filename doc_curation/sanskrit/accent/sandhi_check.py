"""Fast Pāṇinian and Vedic forward-sandhi round-trip verifier.

Thin Python shell delegating pure logic to ``doc_curation._core`` (Rust).
"""

from __future__ import annotations

from typing import Sequence

from doc_curation import _core

# Constants kept for compatibility (also available in Rust).
SLP_VOWELS = frozenset("aAiIuUfFxXeEoO")
SLP_VOICED_CONS = frozenset("gGNjJYqQRdDnbBmyrlvhM")
SLP_VOICELESS_CONS = frozenset("kKcCwWtTpPSzs")


def clean_deva_for_sandhi(text: str) -> str:
  """Normalize Devanagari saṁhitā or padapāṭha text before SLP1 conversion."""
  return _core.clean_deva_for_sandhi(text)


def canonical_geminates(slp: str) -> str:
  """Collapse recensional consonant geminates, epentheses, and orthographic variants."""
  return _core.canonical_geminates(slp)


def to_norm_slp(deva_text: str) -> str:
  """Convert Devanagari text to canonicalized SLP1 with ``ळ``/``ळ्ह`` normalized."""
  return _core.to_norm_slp(deva_text)


def join_vowels(v1: str, v2: str) -> list[str]:
  """Return possible SLP1 vowel-sandhi mid segments for ``v1 + v2``."""
  return _core.join_vowels(v1, v2)


def right_variants(r: str, after_retro_trigger: bool, after_r_pra_pari: bool) -> list[str]:
  """Return Vedic ṣatva and ṇatva variants of initial consonant in ``r``."""
  return _core.right_variants(r, after_retro_trigger, after_r_pra_pari)


def sandhi_step(
  left: str,
  right_raw: str,
  is_compound: bool = False,
  left_word_slp: str = "",
  *,
  allow_vedic_natva: bool = True,
) -> set[str]:
  """Compute candidate canonicalized SLP1 strings from joining ``left + right_raw``."""
  return _core.sandhi_step(left, right_raw, is_compound, left_word_slp, allow_vedic_natva)


def word_to_slp_options(pada_deva: str) -> set[str]:
  """Convert a padapāṭha token (allowing ``-`` samāsa splits) to candidate SLP1 forms."""
  return _core.word_to_slp_options(pada_deva)


def verify_mantra_sandhi(
  padas_strs: Sequence[str],
  mula_text: str,
  *,
  pauses: str | None = r"[।॥;]+",
  allow_vedic_natva: bool = True,
) -> tuple[bool, int, str, str]:
  """Verify whether ``padas_strs`` reconstruct ``mula_text`` under forward sandhi."""
  return _core.verify_mantra_sandhi(list(padas_strs), mula_text, pauses, allow_vedic_natva)
