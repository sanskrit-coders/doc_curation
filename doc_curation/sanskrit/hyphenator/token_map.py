"""Validation and safe token-map application for Devanāgarī hyphenation/curation."""
from __future__ import annotations

from collections.abc import Iterable, Mapping
import regex
from indic_transliteration import sanscript

from doc_curation.llm.proofreader.guards import (
  canonical_sandhi_skeleton,
  rejoin_merger_violations,
)

_DEV_COMPOUND_TOKEN_RE = regex.compile(r"[\u0900-\u097f]+(?:-[\u0900-\u097f]+)*")
_HALANT_HYPHEN_VOWEL_RE = regex.compile(r"\S*्[-–][आअइईउऊएऐओऔ]\S*")
_FORBIDDEN_OUTPUT_CHARS = ("\n", "\r", "<", ">", "[", "]", "`")


def collect_long_unsplit_devanagari_tokens(
  text: str,
  *,
  min_slp1_chars: int = 20,
) -> list[str]:
  """Return distinct unhyphenated Devanāgarī tokens whose SLP1 form reaches ``min_slp1_chars``."""
  if not text or min_slp1_chars <= 0:
    return []
  seen: set[str] = set()
  long_tokens: list[str] = []
  for tok in _DEV_COMPOUND_TOKEN_RE.findall(text):
    if "-" in tok or tok in seen:
      continue
    if len(sanscript.transliterate(tok, sanscript.DEVANAGARI, sanscript.SLP1)) >= min_slp1_chars:
      seen.add(tok)
      long_tokens.append(tok)
  return long_tokens


def validate_devanagari_hyphen_edit(
  raw_token: str,
  candidate: str,
) -> tuple[str, str | None]:
  """Validate and normalize a proposed Devanāgarī hyphenation/sandhi split.

  Applies ``rejoin_merger_violations`` to heal erroneous inline vowel-merger splits,
  rejects markup/newline injections and broken halant-hyphen-vowel boundaries, and
  enforces exact ``canonical_sandhi_skeleton`` equivalence against ``raw_token``.

  Returns:
    ``(cleaned_value, None)`` if valid, else ``(raw_or_candidate, rejection_reason)``.
  """
  if not isinstance(candidate, str) or not candidate.strip():
    return str(candidate), "empty_or_non_str"
  cleaned = regex.sub(r"\s+", " ", candidate.strip())
  if any(ch in cleaned for ch in _FORBIDDEN_OUTPUT_CHARS):
    return cleaned, "unsafe_chars"
  if _HALANT_HYPHEN_VOWEL_RE.search(cleaned):
    return cleaned, "halant_hyphen_vowel"

  cleaned = rejoin_merger_violations(raw_token, cleaned)
  if canonical_sandhi_skeleton(raw_token) != canonical_sandhi_skeleton(cleaned):
    return cleaned, "skeleton_mismatch"

  for space_seg in cleaned.split(" "):
    hyphen_parts = space_seg.split("-")
    if any(not part or part == "्" for part in hyphen_parts):
      return cleaned, "dangling_part"
  return cleaned, None


def is_valid_devanagari_hyphen_edit(raw_token: str, candidate: str) -> bool:
  """Return True if ``candidate`` is a valid sandhi-preserving split of ``raw_token``."""
  _, reason = validate_devanagari_hyphen_edit(raw_token, candidate)
  return reason is None


def build_validated_hyphenation_map(
  raw_map: Mapping[str, str],
  *,
  excluded_tokens: Iterable[str] = (),
  keep_unchanged: bool = False,
) -> tuple[dict[str, str], list[tuple[str, str, str]]]:
  """Filter a ``{raw_token: split_token}`` dictionary through sandhi and merger-veto checks."""
  excluded = set(excluded_tokens)
  accepted: dict[str, str] = {}
  rejected: list[tuple[str, str, str]] = []
  for raw_tok, cand in raw_map.items():
    if raw_tok in excluded:
      continue
    cleaned, reason = validate_devanagari_hyphen_edit(raw_tok, cand)
    if reason is not None:
      rejected.append((raw_tok, str(cand), reason))
      continue
    if cleaned != raw_tok or keep_unchanged:
      accepted[raw_tok] = cleaned
  return accepted, rejected


def apply_hyphenation_map(
  text: str,
  token_map: Mapping[str, str],
) -> tuple[str, int]:
  """Apply a validated Devanāgarī token map safely at word/trailing-hyphen boundaries."""
  effective = {k: v for k, v in token_map.items() if k and v != k}
  if not text or not effective:
    return text, 0
  # Longest keys first in one pass prevents nested substring or cascade double-edits.
  alternation = "|".join(regex.escape(k) for k in sorted(effective, key=len, reverse=True))
  pat = regex.compile(rf"(?<![\u0900-\u097f\-])(?:{alternation})(?![\u0900-\u097f]|-[\u0900-\u097f])")
  return pat.subn(lambda m: effective[m.group(0)], text)
