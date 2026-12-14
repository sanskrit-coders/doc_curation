"""IAST Sanskrit hyphenation, validation, and dictionary-patching utilities.

Delegates core logic to Rust (``doc_curation._core``).
"""
from __future__ import annotations

from collections.abc import Iterable, Mapping

from doc_curation import _core as _rust_core

DEFAULT_HYBRID_ENGLISH_SUFFIXES: tuple[str, ...] = (
  "-worship",
  "-worshippers",
  "-cult",
  "-cults",
  "-theory",
  "-legend",
  "-legends",
  "-doctrine",
  "-system",
  "-literature",
  "-text",
  "-texts",
  "-religion",
  "-tradition",
  "-hymn",
  "-hymns",
  "-god",
  "-gods",
  "-deity",
  "-deities",
  "-concept",
  "-idea",
  "-period",
  "-age",
  "-school",
  "-schools",
  "-sect",
  "-sects",
  "-element",
  "-ritual",
  "-sacrifice",
  "-myth",
  "-mythology",
  "-philosophy",
  "-conception",
  "-view",
  "-principle",
  "-process",
  "-stage",
  "-aspect",
  "-factor",
  "-feature",
  "-image",
  "-images",
  "-episode",
  "-episodes",
  "-ideology",
  "-ideologies",
)


def _split_edge_punctuation(token: str) -> tuple[str, str, str] | None:
  """Split leading/trailing Markdown or prose punctuation from a token."""
  return _rust_core.split_edge_punctuation(token)


def iast_to_devanagari(text: str) -> str:
  """Transliterate IAST text to lowercased Devanāgarī for sandhi checking."""
  return _rust_core.iast_to_devanagari(text)


def has_iast_merger_violation(unsplit_iast: str, split_iast: str) -> bool:
  """Return True if an inline IAST split violates dīrgha/guṇa/vṛddhi merger veto."""
  return _rust_core.has_iast_merger_violation(unsplit_iast, split_iast)


def mask_iast_protected_spans(
  text: str,
  *,
  sentinel_prefix: str = "§§P",
  sentinel_suffix: str = "§§",
) -> tuple[str, dict[str, str]]:
  """Replace protected ``<details>`` blocks, brackets, footnote markers, URLs, and tags with sentinels."""
  return _rust_core.mask_iast_protected_spans(text, sentinel_prefix, sentinel_suffix)


def restore_iast_protected_spans(text: str, masks: Mapping[str, str]) -> str:
  """Restore spans previously masked by :func:`mask_iast_protected_spans`."""
  return _rust_core.restore_iast_protected_spans(text, dict(masks))


def is_valid_iast_hyphen_edit(
  old_span: str,
  new_span: str,
  *,
  require_iast_diacritic: bool = True,
) -> bool:
  """Validate an IAST hyphenation or sandhi-separation edit."""
  return _rust_core.is_valid_iast_hyphen_edit(
    old_span,
    new_span,
    require_iast_diacritic=require_iast_diacritic,
  )


def build_validated_iast_map(
  raw_map: Mapping[str, str],
  *,
  excluded_tokens: Iterable[str] = (),
  expand_case_variants: bool = True,
  require_iast_diacritic: bool = False,
) -> dict[str, str]:
  """Filter an IAST hyphenation dictionary through sandhi and merger-veto checks."""
  return _rust_core.build_validated_iast_map(
    dict(raw_map),
    excluded_tokens=list(excluded_tokens),
    expand_case_variants=expand_case_variants,
    require_iast_diacritic=require_iast_diacritic,
  )


def apply_iast_hyphenation_map(
  text: str,
  hyphen_map: Mapping[str, str],
) -> tuple[str, list[tuple[str, str]]]:
  """Apply a vetted IAST hyphenation map safely while preserving protected spans."""
  return _rust_core.apply_iast_hyphenation_map(text, dict(hyphen_map))


def reconcile_iast_hyphenation(
  orig_text: str,
  cand_text: str,
) -> tuple[str, list[tuple[str, str]]]:
  """Accept only validated IAST hyphenation/sandhi edits from an LLM candidate string."""
  return _rust_core.reconcile_iast_hyphenation(orig_text, cand_text)


def find_iast_merger_violations(
  text: str,
  *,
  raw_text: str | None = None,
  require_iast_or_italic: bool = True,
  excluded_hybrid_suffixes: Iterable[str] = DEFAULT_HYBRID_ENGLISH_SUFFIXES,
) -> list[tuple[str, str]]:
  """Return ``(token, rejoined_devanagari)`` for hyphenated IAST tokens breaking merger veto."""
  return _rust_core.find_iast_merger_violations(
    text,
    raw_text=raw_text,
    require_iast_or_italic=require_iast_or_italic,
    excluded_hybrid_suffixes=list(excluded_hybrid_suffixes),
  )
