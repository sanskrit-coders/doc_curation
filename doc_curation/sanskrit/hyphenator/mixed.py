"""Selective Devanāgarī Sanskrit-span hyphenation inside mixed-language Markdown.

Designed for Hindi, English, or other vernacular scholarly prose containing
embedded Sanskrit verses, blockquotes, and inline quotations. Leaves
vernacular prose, headings, TOML/YAML frontmatter, code blocks, and editorial
metadata untouched while applying :func:`doc_curation.sanskrit.hyphenator.hyphene`
and merger-veto restoration only to verified Sanskrit spans.
"""
from __future__ import annotations

from collections.abc import Callable, Iterable
import regex

from indic_transliteration import sanscript

from doc_curation.llm.proofreader.guards import (
  canonical_sandhi_skeleton,
  mask_protected_blocks,
  rejoin_merger_violations,
  restore_protected_blocks,
)
from doc_curation import _core as _rust_core

from md_curation.content_processor.details.common import replace_detail_blocks

DEFAULT_NON_SANSKRIT_WORDS: frozenset[str] = frozenset(_rust_core.mixed_default_non_sanskrit_words())
DEFAULT_UNSPLIT_WORDS: frozenset[str] = frozenset(_rust_core.mixed_default_unsplit_words())

_EDITORIAL_MARKER_RE = regex.compile(r"\[\[[^\]]+\]\]|\[\^[^\]\s]+\]:?")
_PURE_PAGE_MARKER_RE = regex.compile(r"\[\[P\d+[a-zA-Z]?\]\]")
_DOUBLE_QUOTE_RE = regex.compile(r'(["“])([^"”\n]{4,})(["”])')
_SINGLE_QUOTE_RE = regex.compile(r"(['‘])([^'’\n]{4,})(['’])")


def is_sanskrit_span(
  span: str,
  *,
  non_sanskrit_words: Iterable[str] = DEFAULT_NON_SANSKRIT_WORDS,
  unsplit_words: Iterable[str] = DEFAULT_UNSPLIT_WORDS,
) -> bool:
  """Return True if ``span`` is plausibly Devanāgarī Sanskrit rather than vernacular prose."""
  return _rust_core.is_sanskrit_span(
    span,
    non_sanskrit_words=list(non_sanskrit_words),
    unsplit_words=list(unsplit_words),
  )


def hyphenate_sanskrit_span(
  span: str,
  *,
  hyphenate_fn: Callable[[str], str] | None = None,
) -> str:
  """Hyphenate a single Sanskrit span while masking editorial markers and enforcing guards."""
  if not span:
    return span
  if hyphenate_fn is None:
    from . import hyphene
    hyphenate_fn = lambda s: hyphene(s, clause_newlines=False)

  masks: dict[str, str] = {}

  def _mask(match: regex.Match) -> str:
    key = f" §M{len(masks)}§ "
    masks[key] = match.group(0)
    return key

  masked = _EDITORIAL_MARKER_RE.sub(_mask, span)
  out = hyphenate_fn(masked)
  out = rejoin_merger_violations(masked, out)
  if canonical_sandhi_skeleton(out) != canonical_sandhi_skeleton(masked):
    return span
  for key, orig in masks.items():
    out = out.replace(key.strip(), orig).replace(key, orig)
  return regex.sub(r" {2,}", " ", out)


def _record_and_hyphenate(
  inner: str,
  *,
  non_sanskrit_words: Iterable[str],
  unsplit_words: Iterable[str],
  hyphenate_fn: Callable[[str], str] | None,
  record_diffs: list[tuple[str, str]] | None,
) -> str | None:
  if not is_sanskrit_span(inner, non_sanskrit_words=non_sanskrit_words, unsplit_words=unsplit_words):
    return None
  updated = hyphenate_sanskrit_span(inner, hyphenate_fn=hyphenate_fn)
  if updated != inner and record_diffs is not None:
    record_diffs.append((inner, updated))
  return updated


def _hyphenate_quote_spans(
  text: str,
  quote_re: regex.Pattern,
  *,
  non_sanskrit_words: Iterable[str],
  unsplit_words: Iterable[str],
  hyphenate_fn: Callable[[str], str] | None,
  record_diffs: list[tuple[str, str]] | None,
  nested_quote_re: regex.Pattern | None = None,
) -> str:
  def _replace(match: regex.Match) -> str:
    lq, inner, rq = match.group(1), match.group(2), match.group(3)
    updated = _record_and_hyphenate(
      inner,
      non_sanskrit_words=non_sanskrit_words,
      unsplit_words=unsplit_words,
      hyphenate_fn=hyphenate_fn,
      record_diffs=record_diffs,
    )
    if updated is not None:
      return f"{lq}{updated}{rq}"
    if nested_quote_re is not None and any(q in inner for q in ("'", "‘")):
      nested = _hyphenate_quote_spans(
        inner,
        nested_quote_re,
        non_sanskrit_words=non_sanskrit_words,
        unsplit_words=unsplit_words,
        hyphenate_fn=hyphenate_fn,
        record_diffs=record_diffs,
      )
      return f"{lq}{nested}{rq}"
    return match.group(0)

  return quote_re.sub(_replace, text)


def _mask_non_prose(text: str, *, protect_summary_details: bool) -> tuple[str, dict[str, str]]:
  masked, masks = mask_protected_blocks(text, protect_markdown_containers=True)
  if protect_summary_details:
    def _mask_detail(block) -> str:
      key = f"<<SUMMARY_{len(masks):04d}>>"
      masks[key] = block.raw
      return key

    masked = replace_detail_blocks(
      masked,
      _mask_detail,
      title_pattern=r"(?is).*\bsummary\b.*",
      skip_js_includes=False,
      recursive=False,
    )
  return masked, masks


def hyphenate_mixed_markdown(
  text: str,
  *,
  non_sanskrit_words: Iterable[str] = DEFAULT_NON_SANSKRIT_WORDS,
  unsplit_words: Iterable[str] = DEFAULT_UNSPLIT_WORDS,
  hyphenate_fn: Callable[[str], str] | None = None,
  protect_summary_details: bool = True,
  record_diffs: list[tuple[str, str]] | None = None,
) -> str:
  """Selectively hyphenate Sanskrit blockquotes and quotes in mixed-language Markdown."""
  if not text:
    return text
  masked, masks = _mask_non_prose(text, protect_summary_details=protect_summary_details)

  out_lines: list[str] = []
  for line in masked.splitlines():
    trailing_break = "  " if line.endswith("  ") else ""
    core = line[:-2] if trailing_break else line
    stripped = core.strip()

    if (
      not stripped
      or stripped.startswith(("#", "| ---", "<<"))
      or _PURE_PAGE_MARKER_RE.fullmatch(stripped)
    ):
      out_lines.append(line)
      continue

    if core.lstrip().startswith(">"):
      bq_m = regex.match(r"^(\s*>\s*)(.*)$", core)
      if bq_m:
        pref, body = bq_m.groups()
        updated = _record_and_hyphenate(
          body,
          non_sanskrit_words=non_sanskrit_words,
          unsplit_words=unsplit_words,
          hyphenate_fn=hyphenate_fn,
          record_diffs=record_diffs,
        )
        if updated is not None:
          out_lines.append(pref + updated + trailing_break)
          continue

    updated_core = _hyphenate_quote_spans(
      core,
      _DOUBLE_QUOTE_RE,
      non_sanskrit_words=non_sanskrit_words,
      unsplit_words=unsplit_words,
      hyphenate_fn=hyphenate_fn,
      record_diffs=record_diffs,
      nested_quote_re=_SINGLE_QUOTE_RE,
    )

    dq_masks: dict[str, str] = {}

    def _mask_dq(match: regex.Match) -> str:
      key = f"@@DQ{len(dq_masks)}@@"
      dq_masks[key] = match.group(0)
      return key

    tmp = _DOUBLE_QUOTE_RE.sub(_mask_dq, updated_core)
    tmp = _hyphenate_quote_spans(
      tmp,
      _SINGLE_QUOTE_RE,
      non_sanskrit_words=non_sanskrit_words,
      unsplit_words=unsplit_words,
      hyphenate_fn=hyphenate_fn,
      record_diffs=record_diffs,
    )
    for key, orig in dq_masks.items():
      tmp = tmp.replace(key, orig)
    out_lines.append(tmp + trailing_break)

  joined = "\n".join(out_lines)
  if text.endswith("\n") and not joined.endswith("\n"):
    joined += "\n"
  return restore_protected_blocks(joined, masks)
