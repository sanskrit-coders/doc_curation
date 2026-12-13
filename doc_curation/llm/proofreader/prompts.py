"""Composable system prompts loaded from ``data/prompts.toml``.

Pure prompt construction is ported to Rust (``doc_curation._core``). This module is a thin Python shell.
"""
from __future__ import annotations

from doc_curation import _core

INTERLEAVER_SYSTEM_PROMPT: str = _core.interleaver_system_prompt()
PADAPATHA_ACCENT_SYSTEM_PROMPT: str = _core.padapatha_accent_system_prompt()


def build_system_prompt(
  *,
  clause_newlines: bool = True,
  suggest_corrections: bool = True,
  markdown_cleanup: bool = True,
  extra_instructions: str = "",
  variant: int = 0,
) -> str:
  """Construct a modular system prompt for training or inference."""
  return _core.build_system_prompt(
    clause_newlines=clause_newlines,
    suggest_corrections=suggest_corrections,
    markdown_cleanup=markdown_cleanup,
    extra_instructions=extra_instructions,
    variant=variant,
  )
