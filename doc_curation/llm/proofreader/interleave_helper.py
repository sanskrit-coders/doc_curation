"""Hybrid deterministic + LLM commentary & translation interleaver ("no retyping, ever").

Pure prompt/parse/assemble/verify logic ported to Rust (``doc_curation._core``).
LLM-calling orchestration stays as Python glue.
"""
from __future__ import annotations

import json
import regex

from doc_curation import _core
from md_curation.content_processor import section_helper
from md_curation.content_processor.details import common as details_common
from .interleave_aligner import align_commentary_segments, refine_interleave_plan
from .prompts import INTERLEAVER_SYSTEM_PROMPT

VALID_ROLES = frozenset({
  "viniyoga",
  "avatarika",
  "translation",
  "tika",
  "note",
  "viniyoga_sangraha",
  "heading",
})


def split_quote_safe_segments(text: str) -> list[str]:
  """Split commentary/translation text into sentence/paragraph segments without
  cutting inside quotes/parentheses/+++ glosses."""
  if not text or not text.strip():
    return []
  return list(_core.ih_split_quote_safe_segments(text))


def sanitize_details_footnotes(text: str) -> str:
  """Convert ``[^32]`` to ``[32]`` inside ``<details>`` so renderers keep notes inline."""
  return _core.ih_sanitize_details_footnotes(text)


def join_prose_segments(segments: list[str] | tuple[str, ...]) -> str:
  """Join prose segments using Markdown soft breaks (`  \\n`) after punctuation or spaces mid-sentence."""
  return _core.ih_join_prose_segments(list(segments))


def normalize_bhashya_prose(
  text: str,
  *,
  resolve_editorial_suggestions: bool = True,
  drop_line_pattern: regex.Pattern | str | None = None,
) -> str:
  """Remove fake blank-line paragraph breaks in commentary prose while preserving blockquotes."""
  if not text or not text.strip():
    return ""
  s = text
  if resolve_editorial_suggestions:
    from doc_curation.sanskrit import fixer
    s = fixer.resolve_suggestions(s)
  pat = drop_line_pattern.pattern if isinstance(drop_line_pattern, regex.Pattern) else drop_line_pattern
  return _core.ih_normalize_bhashya_prose_core(s, drop_line_pattern=pat)


def annotate_translation_matcher_prompt(prompt_text: str) -> str:
  """Enrich a ``translation_matcher`` prompt with unambiguous ``[i]`` word indices and DP hints."""
  return _core.ih_annotate_translation_matcher_prompt(prompt_text)


def format_interleave_prompt(
  cores: list[str],
  segments: list[str],
  *,
  upcoming_cores: list[str] | None = None,
  author_label: str = "टीका",
  is_sarvash_tikah: bool = False,
  include_hints: bool = True,
) -> str:
  """Build the user prompt for JSON segment-to-core & role alignment."""
  return _core.ih_format_interleave_prompt(
    list(cores), list(segments), upcoming_cores=list(upcoming_cores) if upcoming_cores else None,
    author_label=author_label, is_sarvash_tikah=is_sarvash_tikah, include_hints=include_hints,
  )


def parse_interleave_json(raw_reply: str, num_cores: int, num_segments: int) -> dict:
  """Parse and validate LLM JSON reply for commentary/translation interleaving."""
  return _core.ih_parse_interleave_json(raw_reply, num_cores, num_segments)


def summary_for_role(
  author_label: str,
  role: str,
  *,
  is_sanskrit_commentary: bool = True,
  role_labels: dict[str, str] | None = None,
) -> str:
  """Map ``(author_label, role)`` to canonical ``<summary>`` title per commentary-translation skill."""
  return _core.ih_summary_for_role(author_label, role, is_sanskrit_commentary=is_sanskrit_commentary, role_labels=role_labels)


def assemble_cluster_blocks(
  clusters: list[dict[str, str]],
  segments: list[str],
  parsed_plan: dict,
  *,
  author_label: str = "टीका",
  is_sanskrit_commentary: bool = True,
  is_sarvash_tikah: bool = False,
  role_labels: dict[str, str] | None = None,
) -> tuple[str, list[str]]:
  """Insert verbatim source segments into clusters in canonical order."""
  assembled, withheld = _core.ih_assemble_cluster_blocks(
    list(clusters), list(segments), parsed_plan,
    author_label=author_label, is_sanskrit_commentary=is_sanskrit_commentary,
    is_sarvash_tikah=is_sarvash_tikah, role_labels=role_labels,
  )
  return assembled, list(withheld)


def parse_markdown_clusters(md_text: str) -> tuple[str, list[dict[str, str]], str, list[str]]:
  """Parse host Markdown into ``(preamble, clusters, postamble, core_mula_bodies)``."""
  preamble, clusters, postamble, mula_bodies = _core.ih_parse_markdown_clusters(md_text)
  return preamble, [dict(c) for c in clusters], postamble, list(mula_bodies)


def verify_interleaved_markdown(
  assembled_md: str,
  placed_segments: list[str],
  *,
  withheld_blocks: list[str] | None = None,
  is_sarvash_tikah: bool = False,
) -> dict:
  """Run the ``/commentary_translation`` 6-point verification checklist programmatically."""
  return _core.ih_verify_interleaved_markdown(
    assembled_md, list(placed_segments), withheld_blocks=list(withheld_blocks or []), is_sarvash_tikah=is_sarvash_tikah,
  )


def interleave_source_into_markdown(
  host_md: str,
  source_text: str,
  *,
  author_label: str = "टीका",
  is_sanskrit_commentary: bool = True,
  is_sarvash_tikah: bool = False,
  backend=None,
  batch_cores: int = 4,
  role_labels: dict[str, str] | None = None,
) -> dict:
  """Interleave ``source_text`` into ``host_md`` verbatim using local DP or LLM+DP."""
  preamble, clusters, postamble, mula_bodies = parse_markdown_clusters(host_md)
  segments = split_quote_safe_segments(source_text)
  if not clusters or not segments:
    return {
      "markdown": host_md,
      "withheld_viniyogas": [],
      "unmatched_segments": segments,
      "verification": verify_interleaved_markdown(host_md, [], is_sarvash_tikah=is_sarvash_tikah),
    }

  seg_cursor = 0
  global_assignments: list[dict] = []
  n_cores = len(clusters)
  n_segs = len(segments)
  eff_batch = n_cores if backend is None else max(1, batch_cores)

  for c_start in range(0, n_cores, eff_batch):
    if seg_cursor >= n_segs:
      break
    c_end = min(n_cores, c_start + eff_batch)
    batch_mulas = mula_bodies[c_start:c_end]
    upcoming_mulas = mula_bodies[c_end:c_end + 2]
    max_win = n_segs - seg_cursor if c_end == n_cores else min(n_segs - seg_cursor, max(12, (c_end - c_start) * 5))
    win_segs = segments[seg_cursor:seg_cursor + max_win]

    if backend is None:
      plan = align_commentary_segments(
        batch_mulas, win_segs, upcoming_cores=upcoming_mulas, is_sarvash_tikah=is_sarvash_tikah
      )
    else:
      prompt = format_interleave_prompt(
        batch_mulas,
        win_segs,
        upcoming_cores=upcoming_mulas,
        author_label=author_label,
        is_sarvash_tikah=is_sarvash_tikah,
        include_hints=True,
      )
      raw_json = backend.new_chat(INTERLEAVER_SYSTEM_PROMPT).send_text(prompt)
      raw_plan = parse_interleave_json(raw_json, num_cores=len(batch_mulas), num_segments=len(win_segs))
      plan = refine_interleave_plan(
        raw_plan, batch_mulas, win_segs, upcoming_cores=upcoming_mulas, is_sarvash_tikah=is_sarvash_tikah
      )

    for a in plan["assignments"]:
      global_assignments.append({
        "seg": seg_cursor + a["seg"],
        "core": c_start + a["core"],
        "role": a["role"],
      })
    seg_cursor += plan["unmatched_from"]

  merged_plan = {"assignments": global_assignments, "unmatched_from": seg_cursor}
  assembled_body, withheld = assemble_cluster_blocks(
    clusters,
    segments,
    merged_plan,
    author_label=author_label,
    is_sanskrit_commentary=is_sanskrit_commentary,
    is_sarvash_tikah=is_sarvash_tikah,
    role_labels=role_labels,
  )
  full_md = (preamble.rstrip() + "\n\n" if preamble.strip() else preamble) + assembled_body + (
    "\n\n" + postamble.lstrip() if postamble.strip() else "\n"
  )
  ver = verify_interleaved_markdown(
    full_md, segments[:seg_cursor], withheld_blocks=withheld, is_sarvash_tikah=is_sarvash_tikah
  )
  return {
    "markdown": full_md,
    "withheld_viniyogas": withheld,
    "unmatched_segments": segments[seg_cursor:],
    "verification": ver,
  }
