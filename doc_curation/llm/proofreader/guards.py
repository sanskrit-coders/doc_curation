"""Deterministic pre-masking and post-generation verification guards.

Pure text logic is ported to Rust (``doc_curation._core``). This module is a thin Python shell.
"""
from __future__ import annotations

from doc_curation import _core

# Re-exported for callers that referenced these (best-effort; Rust owns canonical logic).
# Keep names stable.
def strip_llm_wrappers(text: str) -> str:
  if not text:
    return ""
  return _core.strip_llm_wrappers(text)


def mask_protected_blocks(
  text: str,
  *,
  protect_markdown_containers: bool = False,
  protect_mulam: bool = True,
) -> tuple[str, dict[str, str]]:
  """Mask immutable blocks with sequential placeholders for safe LLM or hyphenation passes."""
  masked, masks = _core.mask_protected_blocks(text, protect_markdown_containers, protect_mulam)
  return masked, dict(masks)


def restore_protected_blocks(text: str, masks: dict[str, str]) -> str:
  return _core.restore_protected_blocks(text, dict(masks))


def canonical_sandhi_skeleton(text: str) -> str:
  """Collapse inline separable-sandhi splits & separators to a canonical skeleton."""
  return _core.canonical_sandhi_skeleton(text)


def forward_fuse_candidates(left: str, right: str) -> set[str]:
  """Return plausible forward-sandhi merged skeletons of ``(left, right)`` across a newline."""
  return set(_core.forward_fuse_candidates(left, right))


def rejoin_merger_violations(raw_input: str, output_text: str) -> str:
  """Snap back inline hyphenated dīrgha/guṇa/vṛddhi splits (leaves newlines untouched)."""
  return _core.rejoin_merger_violations(raw_input, output_text)


def wrap_silent_mutations(raw_input: str, output_text: str, *, allow_suggestions: bool = True) -> str:
  """Detect genuine inline silent lexical mutations and wrap them in ``[[OLD|NEW]]``."""
  return _core.wrap_silent_mutations(raw_input, output_text, allow_suggestions)


def enforce_post_guards(raw_input: str, model_output: str, *, allow_suggestions: bool = True) -> str:
  out = _core.enforce_post_guards(raw_input, model_output, allow_suggestions)
  return out
