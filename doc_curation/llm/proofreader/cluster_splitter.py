"""Parallel fine sense-unit re-splitting for multi-layer Markdown `<details>` clusters.

Pure logic ported to Rust (``doc_curation._core``). This module is a thin Python shell.
"""
from __future__ import annotations

from pathlib import Path

from doc_curation import _core
from md_curation.content_processor.details import common as details_common

DEFAULT_TRANSLATION_TITLE_PATTERN = _core.DEFAULT_TRANSLATION_TITLE_PATTERN


def split_mula_fine(sa_text: str) -> list[str]:
  """Split a Sanskrit ``मूलम्`` block into fine sense-unit blocks."""
  return list(_core.split_mula_fine(sa_text))


def resplit_clusters_content(
  content: str,
  min_block_chars: int = 500,
  translation_title_pattern: str = DEFAULT_TRANSLATION_TITLE_PATTERN,
  numbered_commentary_split: bool = True,
) -> tuple[str, dict[str, int]]:
  """Re-split coarse ``विश्वास-प्रस्तुतिः`` + ``सर्वाष् टीकाः`` clusters in Markdown text."""
  updated, stats = _core.resplit_clusters_content(content, min_block_chars, translation_title_pattern, numbered_commentary_split)
  return updated, dict(stats)


def resplit_file_finely(
  file_path: Path | str,
  min_block_chars: int = 500,
  translation_title_pattern: str = DEFAULT_TRANSLATION_TITLE_PATTERN,
  dry_run: bool = False,
) -> dict[str, int]:
  """Re-split coarse clusters in ``file_path`` in place (unless ``dry_run=True``)."""
  p = Path(file_path)
  updated, stats = resplit_clusters_content(
    p.read_text(encoding="utf-8"),
    min_block_chars=min_block_chars,
    translation_title_pattern=translation_title_pattern,
  )
  if not dry_run and stats["split_clusters"] > 0:
    p.write_text(updated, encoding="utf-8")
  return stats
