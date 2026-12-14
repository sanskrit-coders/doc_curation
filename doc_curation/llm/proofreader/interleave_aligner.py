"""Deterministic + SLP1-stem-aware monotonic DP commentary & translation aligner.

Pure logic is ported to Rust (``doc_curation._core``). This module is a thin Python shell.
"""
from __future__ import annotations

import regex

from doc_curation import _core

_ITI_RE = regex.compile(r"([िइेी])त(ि|्य)")


def _clean_sanskrit_surface(text: str) -> str:
  return _core.ia_clean_sanskrit_surface(text or "")


def _stem_of(word: str) -> str:
  return _core.ia_stem_of(word)


def normalize_for_alignment(text: str) -> dict:
  """Return compact sandhi-normalized string, word-start char offsets, and content stems."""
  return _core.ia_normalize_for_alignment(text or "")


def _iti_candidates_from_match(text: str, m: regex.Match, *, max_words: int = 3) -> list[str]:
  return list(_core.ia_iti_candidates_from_match(text, m.start(), m.end(), m.group(1), max_words))


def extract_segment_cues(segment: str) -> dict:
  """Extract explicit pratīkas, opening headwords, and structural flags from one segment."""
  return _core.ia_extract_segment_cues(segment or "")


def classify_segment_role(
  segment: str,
  *,
  cues: dict | None = None,
  prev_role: str | None = None,
  seen_tika_on_core: bool = False,
) -> str:
  """Classify a segment's ``/commentary_translation`` role deterministically."""
  return _core.ia_classify_segment_role(segment or "", prev_role, seen_tika_on_core)


def score_segment_against_cores(
  cues: dict,
  seg_norm: dict,
  core_norms: list[dict],
  stem_idf: dict[str, float],
) -> tuple[list[float], dict[int, str]]:
  """Score a segment against every core (target + lookahead) with matched witness."""
  scores, witness = _core.ia_score_segment_against_cores(cues, seg_norm, core_norms, stem_idf)
  return list(scores), dict(witness)


def align_commentary_segments(
  cores: list[str],
  segments: list[str],
  *,
  upcoming_cores: list[str] | None = None,
  is_sarvash_tikah: bool = False,
) -> dict:
  """Align segments monotonically to ``cores`` (+ ``upcoming_cores``) via Viterbi DP (Rust core)."""
  return _core.align_commentary_segments(cores, segments, upcoming_cores, is_sarvash_tikah)


def refine_interleave_plan(
  plan: dict,
  cores: list[str],
  segments: list[str],
  *,
  upcoming_cores: list[str] | None = None,
  is_sarvash_tikah: bool = False,
) -> dict:
  """Validate & guard an LLM interleave JSON plan against deterministic pratīka anchors (Rust core)."""
  return _core.refine_interleave_plan(plan, cores, segments, upcoming_cores, is_sarvash_tikah)
