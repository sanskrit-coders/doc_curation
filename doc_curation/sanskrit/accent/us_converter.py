"""Frontmatter- and ``js_include``-aware Vedic accent conversion to US (``᳓`` / ``᳙``) notation.

Pure text conversion is ported to Rust (``doc_curation._core``). File/tree
traversal orchestration remains Python glue (uses ``md_curation.library.apply_function``
and ``md_curation.content_processor.include.transformer.surgical_prefill_transitive``).
"""

from __future__ import annotations

import logging
from pathlib import Path
from typing import Callable, Sequence

from doc_curation import _core

DEFAULT_US_PAUSES = _core.DEFAULT_US_PAUSES
DEFAULT_SKIP_PATTERN = _core.DEFAULT_SKIP_PATTERN


def split_frontmatter_verbatim(markdown_text: str) -> tuple[str, str]:
  """Split leading Hugo TOML (``+++``) or YAML (``---``) frontmatter without altering its bytes."""
  return _core.split_frontmatter_verbatim(markdown_text)


def dependent_to_us_preserving(
  text: str,
  pauses: str = DEFAULT_US_PAUSES,
  skip_pattern: str = DEFAULT_SKIP_PATTERN,
) -> str:
  """Convert dependent Vedic accents to US notation while keeping existing ``᳓``/``᳙``."""
  return _core.dependent_to_us_preserving(text, pauses, skip_pattern)


def to_us_accents_markdown(
  markdown_text: str,
  *,
  pauses: str = DEFAULT_US_PAUSES,
  preserve_existing_us: bool = False,
  skip_pattern: str = DEFAULT_SKIP_PATTERN,
) -> str:
  """Convert dependent Vedic accents in Markdown to US notation while preserving frontmatter and ``js_include`` divs."""
  return _core.to_us_accents_markdown(markdown_text, pauses, preserve_existing_us, skip_pattern)


def convert_file_to_us_accents(
  file_path: str | Path,
  *,
  pauses: str = DEFAULT_US_PAUSES,
  preserve_existing_us: bool = False,
  skip_pattern: str = DEFAULT_SKIP_PATTERN,
  dry_run: bool = False,
) -> bool:
  """Convert a single Markdown file in place to US accent notation; return whether its content changed."""
  return _core.convert_file_to_us_accents(str(file_path), pauses, preserve_existing_us, skip_pattern, dry_run)


def convert_tree_to_us_accents(
  dir_path: str | Path,
  *,
  pauses: str = DEFAULT_US_PAUSES,
  preserve_existing_us: bool = False,
  skip_pattern: str = DEFAULT_SKIP_PATTERN,
  file_pattern: str = "**/*.md",
  file_name_filter: Callable[[str], bool] | None = None,
  refresh_host_dirs: Sequence[str | Path] = (),
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  exclude_path_substrings: Sequence[str] = (),
  dry_run: bool = False,
) -> dict[str, list[str]]:
  """Bulk-convert Markdown files under ``dir_path`` to US notation and optionally refresh transitive ``js_include`` hosts.

  Glue seam: traversal uses Python ``md_curation.library.apply_function`` and host refresh uses
  ``md_curation.content_processor.include.transformer.surgical_prefill_transitive``.
  """
  from md_curation.library import apply_function

  results = apply_function(
    convert_file_to_us_accents,
    dir_path=str(dir_path),
    file_pattern=file_pattern,
    file_name_filter=file_name_filter,
    pauses=pauses,
    preserve_existing_us=preserve_existing_us,
    skip_pattern=skip_pattern,
    dry_run=dry_run,
  )
  changed_files = sorted(str(path) for path, changed in results.items() if changed)
  logging.info("Converted %d file(s) under %s to US accents", len(changed_files), dir_path)

  updated_hosts: list[str] = []
  if changed_files and refresh_host_dirs and not dry_run:
    from md_curation.content_processor.include.transformer import surgical_prefill_transitive

    updated = surgical_prefill_transitive(
      [str(p) for p in refresh_host_dirs],
      set(changed_files),
      hugo_base_dir=hugo_base_dir,
      exclude_path_substrings=tuple(exclude_path_substrings),
      dry_run=dry_run,
    )
    updated_hosts = sorted(updated)
  return {"changed_files": changed_files, "updated_hosts": updated_hosts}
