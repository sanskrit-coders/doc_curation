"""Utilities for filtering ``sarva-prastutiH`` includes and cleaning Vedic paddhati Markdown files.

Promotes reusable helpers for:
- Adding ``detailsPattern="^विश्वास-प्रस्तुतिः.*"`` to unfiltered ``/sarva-prastutiH/``
  ``js_include`` blocks and cascading updates via :func:`surgical_prefill_content` and
  :func:`surgical_prefill_transitive`.
- Masking ``js_include`` blocks and excluded ``<details>`` sections (such as ``मूलम्``,
  ``पद-पाठः``, ``तमिऴ्``, and ``विश्वास-टिप्पनी``) while preserving character offsets.
- Scanning for OCR accent/nasal corruption, residual dependent accents, and accented
  comma-split *pada-pāṭha* clauses.
- Safely transforming unmasked text (US accent conversion or verified replacements) while
  checking HTML tag balance, ``[[NN]]`` page markers, and ``[^fn]`` footnotes.
"""

from __future__ import annotations

import dataclasses
import logging
import os
import re
from collections import Counter
from pathlib import Path
from typing import Callable, Iterable, Sequence

import regex
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.include import seeker, transformer
from doc_curation.sanskrit.accent import us_converter

DEFAULT_HUGO_BASE_DIR = "/home/vvasuki/gitland/vishvAsa"
DEFAULT_VP_DETAILS_PATTERN = r"^विश्वास-प्रस्तुतिः.*"
DEFAULT_SARVA_PRASTUTI_URL_SUBSTR = "/sarva-prastutiH/"
DEFAULT_SARVASH_TIKAH_URL_SUBSTR = "/sarvASh_TIkAH/"
DEFAULT_EXCLUDE_TIKAH_URL_SUBSTRINGS = ("sUtra-pAThaH/sarvASh_TIkAH/",)
DEFAULT_EXCLUDE_INCLUDE_FILTER_SUBSTRINGS = ("ArSheya-kANDa-vibhAgaH",)
DEFAULT_EXCLUDE_INCLUDE_FILTER_FILES = (
  "bhRgu-vallI/01_brahmajijnAsA.md",
  "ApastambaH/gRhyam/sarva-prastutiH/04_vivAhaprakaraNam.md",
)
DEFAULT_EXCLUDED_DETAILS_KEYWORDS = (
  "मूलम्",
  "पद-पाठः",
  "पदपाठः",
  "तमिऴ्",
  "द्राविड",
  "विश्वास-टिप्पनी",
)

# Clear OCR / encoding corruption outside valid Vedic anunasika & classical marks:
# - `ऑ`, `ॅ`, `ॉ`, `᳴` (PDF font/chandra encoding artifacts)
# - `ःँ` (visarga followed by chandrabindu) or `ँँ`
# - `ँ` followed by vowel-matra or virama (e.g. Telugu->Devanagari `एकविँ्शः`) — valid
#   Vedic accents (`॒`, `॑`, `᳜`, `᳓`, `᳙`) AFTER `ँ` (e.g. `पाँ॒सु॒रे`, `ओँ᳓`) are allowed.
# - Dependent/US svara placed BEFORE `ँ` (`[\u0951\u0952\u1cdc\u1cd3\u1cd9]ँ`)
# - Medial OCR digits embedded inside Devanagari words (`निध९वि`, `सन्धानाध९ं`, `अ१॒॑स्मभ्यं`),
#   avoiding trailing abbreviation `०` (`प्रक्षा०`) and trailing footnote numbers (`अभक्ष्यम्१२१`).
# - Unicode replacement char `\ufffd` or `?` strictly flanked by Devanagari letters.
_MANGLED_PATTERNS = (
  regex.compile(r"[ऑॅॉ᳴]|ःँ|ँँ"),
  regex.compile(r"ँ[\u093e-\u094d]"),
  regex.compile(r"[\u0951\u0952\u1cdc\u1cd3\u1cd9]ँ"),
  regex.compile(r"(?<=[\u0905-\u0939\u093e-\u094d])[०४५६७८९]+(?=[\u0902\u0903\u0905-\u0939\u093e-\u094d])"),
  regex.compile(r"(?<=[\u0905-\u0939])[१२३]+(?=[\u0951\u0952\u1cdc\u1cd3\u1cd9\u093e-\u094d])"),
  regex.compile(r"\ufffd|(?<=[\u0905-\u0939\u093e-\u094d])\?(?=[\u0905-\u0939\u093e-\u094d])"),
)

# `ँ` followed by a Devanagari consonant/vowel (`ँ[अ-ह]`), often valid Vedic anunasika but
# also a common OCR corruption (e.g. substituting for `ः` or vowel marks).
_CANDRABINDU_INLINE_RE = regex.compile(r"[\u0900-\u097f\u0951\u0952\u1cdc\u1cd3\u1cd9]*ँ[\u0905-\u0939][\u0900-\u097f\u0951\u0952\u1cdc\u1cd3\u1cd9]*")
_DEPENDENT_ACCENT_RE = regex.compile(r"[\u0951\u0952\u1cdc]")
# Comma separating two short accented/mangled tokens/clauses on a line.
_COMMA_PADAPATHA_RE = regex.compile(
  r"(?:^|[\s।॥\(\[])"
  r"([^\s,।॥\(\[]{1,40}[\u0951\u0952\u1cdc\u1cd3\u1cd9ॅॉ᳴][^\s,।॥\(\[]{0,25})"
  r"\s*,\s*"
  r"([^\s,।॥\(\[]{1,40}(?:[\u0951\u0952\u1cdc\u1cd3\u1cd9ॅॉ᳴]|[\u0905-\u0939])[^\s,।॥]{0,25})"
)

# Common legitimate Vedic anunasika stems/suffixes (strip accents & visarga-sandhi noise before matching).
_VALID_ANUNASIKA_WORD_RE = regex.compile(
  r"^(?:"
  r"सिँह.*|हँस.*|वँश.*|अँश.*|अँह.*|पाँस.*|माँस.*|पुँस.*|पुँश.*|पुँस्.*|"
  r".*सँ(?:र|श|स|ह|स्थ|स्र|सि|शित|शी|स्प|सृ).*|"
  r".*(?:शँस|हिँस|दँश|दृँह|रँह|भँस|मँस|ध्वँस|स्रँस|त्रयस्त्रिँश|एकविँश|द्वाविँश|चतुर्विँश|सप्तविँश|त्रिँश).*|"
  r".*(?:हवीँ|ज्योतीँ|तपूँ|यजूँ|छन्दाँ|परूँ|रोचीँ|शोचीँ|आँशु).*|"
  r".*(?:यासाँ|ताँ|याँ|काँ|वाँ|इमाँ|देवाँ|लोकाँ|पशूँ|रक्षाँ|वेदाँ|द्वेषाँ|यज्ञाँ|गुणाँ|पाशाँ).*"
  r")$"
)
_ACCENT_STRIP_RE = regex.compile(r"[\u0951\u0952\u1cdc\u1cd3\u1cd9\u094d\u093d]+$")
_PAGE_MARKER_RE = re.compile(r"\[\[([0-9०-९]+)\]\]")
_FOOTNOTE_ID_RE = re.compile(r"\[\^([^\]]+)\]")
_LINE_CLEAN_SNIPPET_RE = re.compile(r"\s+")
_BARE_HEADING_OR_HR_RE = re.compile(r"^(?:#{1,6}\s+.*|[_-]{3,})$")


@dataclasses.dataclass(frozen=True)
class DocumentInvariantReport:
  """Structural and editorial invariant verification between ``original`` and ``updated`` Markdown."""

  file_path: str
  tag_balance_issue: seeker.TagBalanceIssue | None
  missing_page_marks: tuple[str, ...]
  extra_page_marks: tuple[str, ...]
  missing_footnotes: tuple[str, ...]
  extra_footnotes: tuple[str, ...]

  @property
  def ok(self) -> bool:
    return (
      self.tag_balance_issue is None
      and not self.missing_page_marks
      and not self.extra_page_marks
      and not self.missing_footnotes
      and not self.extra_footnotes
    )


@dataclasses.dataclass(frozen=True)
class IncludeFilterReport:
  """Summary of ``detailsPattern`` injection and transitive prefill over target trees."""

  files_scanned: int
  files_modified: tuple[str, ...]
  includes_updated: int
  hosts_refreshed: tuple[str, ...]
  invariant_failures: tuple[DocumentInvariantReport, ...]


@dataclasses.dataclass(frozen=True)
class AccentScanFinding:
  """Single line-level accent, OCR, or *pada-pāṭha* comma finding in unmasked Markdown."""

  file_path: str
  line_no: int
  kind: str  # "mangled" | "suspect_candrabindu" | "dependent" | "comma_padapatha"
  snippet: str
  line: str


@dataclasses.dataclass(frozen=True)
class FileAccentSummary:
  """Per-file counts and sample findings from :func:`scan_accent_and_sandhi_issues`."""

  file_path: str
  mangled_count: int
  suspect_candrabindu_count: int
  dependent_count: int
  comma_padapatha_count: int
  findings: tuple[AccentScanFinding, ...]

  @property
  def total_count(self) -> int:
    return (
      self.mangled_count
      + self.suspect_candrabindu_count
      + self.dependent_count
      + self.comma_padapatha_count
    )


def _merge_spans(spans: Iterable[tuple[int, int]]) -> list[tuple[int, int]]:
  sorted_spans = sorted((s, e) for s, e in spans if e > s)
  if not sorted_spans:
    return []
  merged: list[tuple[int, int]] = [sorted_spans[0]]
  for start, end in sorted_spans[1:]:
    prev_start, prev_end = merged[-1]
    if start <= prev_end:
      merged[-1] = (prev_start, max(prev_end, end))
    else:
      merged.append((start, end))
  return merged


def _strip_js_includes(text: str) -> str:
  blocks = seeker.parse_js_includes(text, recursive=False)
  if not blocks:
    return text
  out: list[str] = []
  cursor = 0
  for blk in blocks:
    if blk.start > cursor:
      out.append(text[cursor:blk.start])
    out.append("\n" * text[blk.start:blk.end].count("\n"))
    cursor = blk.end
  if cursor < len(text):
    out.append(text[cursor:])
  return "".join(out)


def extract_page_markers(text: str, *, outside_js_includes: bool = True) -> Counter[str]:
  """Return counts of ``[[NN]]`` page markers in ``text`` (excluding ``js_include`` bodies by default)."""
  target = _strip_js_includes(text) if outside_js_includes else text
  return Counter(_PAGE_MARKER_RE.findall(target))


def extract_footnote_ids(text: str, *, outside_js_includes: bool = True) -> set[str]:
  """Return distinct ``[^id]`` footnote identifiers in ``text`` (excluding ``js_include`` bodies by default)."""
  target = _strip_js_includes(text) if outside_js_includes else text
  return set(_FOOTNOTE_ID_RE.findall(target))


def verify_document_invariants(
  original: str,
  updated: str,
  *,
  file_path: str = "",
  check_pages: bool = True,
  check_footnotes: bool = True,
) -> DocumentInvariantReport:
  """Verify tag balance and host page-marker / footnote preservation between ``original`` and ``updated``."""
  orig_balance = seeker.check_tag_balance(original, file_path=file_path)
  upd_balance = seeker.check_tag_balance(updated, file_path=file_path)
  # Only fail on tag balance if `updated` has a balance issue and didn't already have the exact same pre-existing one.
  balance_issue = upd_balance if (upd_balance is not None and upd_balance != orig_balance) else None

  missing_pages: list[str] = []
  extra_pages: list[str] = []
  if check_pages:
    orig_pages = extract_page_markers(original, outside_js_includes=True)
    upd_pages = extract_page_markers(updated, outside_js_includes=True)
    for k, cnt in (orig_pages - upd_pages).items():
      missing_pages.extend([k] * cnt)
    for k, cnt in (upd_pages - orig_pages).items():
      extra_pages.extend([k] * cnt)

  missing_fn: tuple[str, ...] = ()
  extra_fn: tuple[str, ...] = ()
  if check_footnotes:
    orig_fn = extract_footnote_ids(original, outside_js_includes=True)
    upd_fn = extract_footnote_ids(updated, outside_js_includes=True)
    missing_fn = tuple(sorted(orig_fn - upd_fn))
    extra_fn = tuple(sorted(upd_fn - orig_fn))

  return DocumentInvariantReport(
    file_path=file_path,
    tag_balance_issue=balance_issue,
    missing_page_marks=tuple(sorted(missing_pages)),
    extra_page_marks=tuple(sorted(extra_pages)),
    missing_footnotes=missing_fn,
    extra_footnotes=extra_fn,
  )


def is_unfiltered_sarva_prastuti_include(
  block: seeker.JsIncludeBlock,
  *,
  url_substring: str = DEFAULT_SARVA_PRASTUTI_URL_SUBSTR,
) -> bool:
  """Return True if ``block`` includes ``url_substring`` without ``detailsPattern`` or ``title`` filtering."""
  if not block.url or url_substring not in block.url:
    return False
  attrs = block.attrs_dict()
  return "detailspattern" not in attrs and "title" not in attrs


def is_narrowable_vp_include(
  block: seeker.JsIncludeBlock,
  current_file_path: str | Path | None = None,
  *,
  url_substring: str = DEFAULT_SARVA_PRASTUTI_URL_SUBSTR,
  hugo_base_dir: str = DEFAULT_HUGO_BASE_DIR,
  details_pattern: str = DEFAULT_VP_DETAILS_PATTERN,
  include_dual_details: bool = False,
) -> bool:
  """Return True if ``block`` should be narrowed to ``details_pattern``.

  Always matches unfiltered includes whose URL contains ``url_substring``. When
  ``include_dual_details=True`` and ``current_file_path`` is provided, also matches
  unfiltered includes whose resolved target consists solely of ``<details>`` blocks
  (excluding headings/horizontal rules) and contains at least one match for ``details_pattern``.
  """
  if is_unfiltered_sarva_prastuti_include(block, url_substring=url_substring):
    return True
  if not include_dual_details or current_file_path is None or not block.url:
    return False
  attrs = block.attrs_dict()
  if "detailspattern" in attrs or "title" in attrs:
    return False
  target_path = seeker.resolve_include_file_path(
    block.url,
    hugo_base_dir,
    current_file_path=str(current_file_path),
  )
  if not target_path or not os.path.isfile(target_path):
    return False
  raw = Path(target_path).read_text(encoding="utf-8")
  _, body = us_converter.split_frontmatter_verbatim(raw)
  if not transformer.filter_details_by_pattern(body, details_pattern).strip():
    return False
  rem = body
  for det in sorted(
    details_common.parse_details(body, recursive=False, require_summary=False),
    key=lambda d: d.start,
    reverse=True,
  ):
    rem = rem[:det.start] + rem[det.end:]
  return all(
    _BARE_HEADING_OR_HR_RE.match(line.strip())
    for line in rem.splitlines()
    if line.strip()
  )


def _filter_narrowable_includes(
  text: str,
  *,
  details_pattern: str,
  url_substring: str,
  current_file_path: str | Path | None,
  hugo_base_dir: str,
  include_dual_details: bool,
) -> tuple[str, set[str], int]:
  blocks = seeker.parse_js_includes(text, recursive=False)
  targets = [
    b for b in blocks
    if is_narrowable_vp_include(
      b,
      current_file_path=current_file_path,
      url_substring=url_substring,
      hugo_base_dir=hugo_base_dir,
      details_pattern=details_pattern,
      include_dual_details=include_dual_details,
    )
  ]
  if not targets:
    return text, set(), 0

  updated = text
  for blk in sorted(targets, key=lambda b: b.start, reverse=True):
    attrs = seeker.parse_open_tag_attrs(blk.open_tag)
    new_attrs = seeker.set_tag_attr(attrs, "detailsPattern", details_pattern)
    new_open = seeker.format_open_tag(new_attrs)
    updated = updated[:blk.start] + new_open + updated[blk.open_end:]
  return updated, {b.url for b in targets if b.url}, len(targets)


def filter_sarva_prastuti_includes_in_text(
  text: str,
  *,
  details_pattern: str = DEFAULT_VP_DETAILS_PATTERN,
  url_substring: str = DEFAULT_SARVA_PRASTUTI_URL_SUBSTR,
  current_file_path: str | Path | None = None,
  hugo_base_dir: str = DEFAULT_HUGO_BASE_DIR,
  include_dual_details: bool = False,
) -> tuple[str, int]:
  """Inject ``detailsPattern`` into unfiltered ``/sarva-prastutiH/`` (or dual-detail VP) top-level ``js_include`` tags.

  Returns ``(updated_text, num_includes_updated)``.
  """
  updated, _, cnt = _filter_narrowable_includes(
    text,
    details_pattern=details_pattern,
    url_substring=url_substring,
    current_file_path=current_file_path,
    hugo_base_dir=hugo_base_dir,
    include_dual_details=include_dual_details,
  )
  return updated, cnt


def _iter_md_files(
  roots: Sequence[str | Path],
  *,
  exclude_path_substrings: Sequence[str] = (),
  exclude_file_suffixes: Sequence[str] = (),
) -> list[Path]:
  files: list[Path] = []
  seen: set[Path] = set()
  for root in roots:
    root_p = Path(root)
    if not root_p.exists():
      continue
    if root_p.is_file():
      if root_p.suffix == ".md":
        resolved = root_p.resolve()
        if resolved not in seen:
          seen.add(resolved)
          files.append(root_p)
      continue
    for dirpath, dirnames, filenames in os.walk(root_p):
      dirnames[:] = sorted(
        d for d in dirnames
        if d != ".git" and not any(ex in d for ex in exclude_path_substrings)
      )
      if any(ex in dirpath for ex in exclude_path_substrings):
        continue
      for fn in sorted(filenames):
        if not fn.endswith(".md"):
          continue
        full = Path(dirpath) / fn
        full_str = str(full)
        if any(ex in full_str for ex in exclude_path_substrings):
          continue
        if any(full_str.endswith(sfx) for sfx in exclude_file_suffixes):
          continue
        resolved = full.resolve()
        if resolved not in seen:
          seen.add(resolved)
          files.append(full)
  return files


def filter_sarva_prastuti_tree(
  roots: Sequence[str | Path] | str | Path,
  *,
  hugo_base_dir: str = DEFAULT_HUGO_BASE_DIR,
  details_pattern: str = DEFAULT_VP_DETAILS_PATTERN,
  url_substring: str = DEFAULT_SARVA_PRASTUTI_URL_SUBSTR,
  exclude_path_substrings: Sequence[str] = DEFAULT_EXCLUDE_INCLUDE_FILTER_SUBSTRINGS,
  exclude_file_suffixes: Sequence[str] = DEFAULT_EXCLUDE_INCLUDE_FILTER_FILES,
  prefill: bool = True,
  refresh_host_dirs: Sequence[str | Path] = (),
  only_if_prefilled_hosts: bool = True,
  skip_sources_with_empty_includes: bool = False,
  include_dual_details: bool = False,
  dry_run: bool = False,
) -> IncludeFilterReport:
  """Filter unfiltered ``/sarva-prastutiH/`` (or dual-detail VP) includes across ``roots`` and refresh prefilled hosts."""
  root_list = [roots] if isinstance(roots, (str, Path)) else list(roots)
  md_files = _iter_md_files(
    root_list,
    exclude_path_substrings=exclude_path_substrings,
    exclude_file_suffixes=exclude_file_suffixes,
  )
  modified_files: list[str] = []
  total_includes = 0
  invariant_failures: list[DocumentInvariantReport] = []

  for path in md_files:
    orig = path.read_text(encoding="utf-8")
    updated, selected_urls, cnt = _filter_narrowable_includes(
      orig,
      details_pattern=details_pattern,
      url_substring=url_substring,
      current_file_path=path,
      hugo_base_dir=hugo_base_dir,
      include_dual_details=include_dual_details,
    )
    if cnt == 0:
      continue
    if prefill:
      updated, _ = transformer.surgical_prefill_content(
        updated,
        str(path),
        url_filter=lambda u, su=selected_urls: u in su,
        hugo_base_dir=hugo_base_dir,
        only_if_prefilled=True,
      )
    inv = verify_document_invariants(orig, updated, file_path=str(path))
    if not inv.ok:
      invariant_failures.append(inv)
      logging.warning("Skipping include-filter write due to invariant issue in %s: %s", path, inv)
      continue
    modified_files.append(str(path))
    total_includes += cnt
    if not dry_run:
      path.write_text(updated, encoding="utf-8")

  hosts_refreshed: list[str] = []
  if modified_files and refresh_host_dirs and not dry_run:
    refreshed = transformer.surgical_prefill_transitive(
      [str(d) for d in refresh_host_dirs],
      set(modified_files),
      hugo_base_dir=hugo_base_dir,
      exclude_path_substrings=tuple(exclude_path_substrings),
      skip_sources_with_empty_includes=skip_sources_with_empty_includes,
      only_if_prefilled=only_if_prefilled_hosts,
      dry_run=dry_run,
    )
    hosts_refreshed = sorted(refreshed)

  return IncludeFilterReport(
    files_scanned=len(md_files),
    files_modified=tuple(modified_files),
    includes_updated=total_includes,
    hosts_refreshed=tuple(hosts_refreshed),
    invariant_failures=tuple(invariant_failures),
  )


def _outermost_blocks(blocks: Sequence[seeker.JsIncludeBlock]) -> list[seeker.JsIncludeBlock]:
  """Drop nested blocks contained inside another matched block."""
  ordered = sorted(blocks, key=lambda b: (b.start, -b.end))
  kept: list[seeker.JsIncludeBlock] = []
  last_end = -1
  for blk in ordered:
    if blk.start < last_end:
      continue
    kept.append(blk)
    last_end = blk.end
  return kept


def _remove_span_preserving_newlines(text: str, start: int, end: int) -> str:
  """Remove ``text[start:end]`` and tidy line breaks around the splice point."""
  cut_start = start
  cut_end = end
  line_start = text.rfind("\n", 0, start) + 1
  if not text[line_start:start].strip():
    cut_start = line_start
    if text[end:end + 2] == "\r\n":
      cut_end = end + 2
    elif text[end:end + 1] in ("\n", "\r"):
      cut_end = end + 1
    elif cut_end == len(text):
      while cut_start > 0 and text[cut_start - 1] in "\r\n":
        cut_start -= 1
      if cut_start > 0:
        cut_start += 1
  before = text[:cut_start]
  after = text[cut_end:]
  while before.endswith("\n\n") and after.startswith("\n"):
    after = after[1:]
  while before.endswith("\n") and after.startswith("\n\n"):
    after = after[1:]
  return before + after


def strip_tiikaa_includes_in_text(
  text: str,
  *,
  url_substring: str = DEFAULT_SARVASH_TIKAH_URL_SUBSTR,
  exclude_url_substrings: Sequence[str] = DEFAULT_EXCLUDE_TIKAH_URL_SUBSTRINGS,
  recursive: bool = True,
) -> tuple[str, int]:
  """Remove balanced ``js_include`` blocks whose URL includes ``url_substring``.

  Intended for ``paddhatiH`` files where ``vishvAsa-prastutiH`` is already present and
  accompanying ``sarvASh_TIkAH`` commentary blocks (top-level or nested inside a
  prefilled ``js_include``) should be stripped without breaking outer ``<div>`` balance.
  Returns ``(updated_text, num_includes_removed)``.
  """
  blocks = seeker.parse_js_includes(text, recursive=recursive)
  targets = [
    b for b in blocks
    if b.url
    and url_substring in b.url
    and not any(ex in b.url for ex in exclude_url_substrings)
  ]
  if not targets:
    return text, 0
  outer = _outermost_blocks(targets)
  updated = text
  for blk in sorted(outer, key=lambda b: b.start, reverse=True):
    updated = _remove_span_preserving_newlines(updated, blk.start, blk.end)
  return updated, len(outer)


def strip_tiikaa_includes_tree(
  roots: Sequence[str | Path] | str | Path,
  *,
  url_substring: str = DEFAULT_SARVASH_TIKAH_URL_SUBSTR,
  exclude_url_substrings: Sequence[str] = DEFAULT_EXCLUDE_TIKAH_URL_SUBSTRINGS,
  exclude_path_substrings: Sequence[str] = DEFAULT_EXCLUDE_INCLUDE_FILTER_SUBSTRINGS,
  exclude_file_suffixes: Sequence[str] = DEFAULT_EXCLUDE_INCLUDE_FILTER_FILES,
  recursive: bool = True,
  dry_run: bool = False,
) -> IncludeFilterReport:
  """Strip matching ``sarvASh_TIkAH`` ``js_include`` blocks across ``roots`` with invariant checks."""
  root_list = [roots] if isinstance(roots, (str, Path)) else list(roots)
  md_files = _iter_md_files(
    root_list,
    exclude_path_substrings=exclude_path_substrings,
    exclude_file_suffixes=exclude_file_suffixes,
  )
  modified_files: list[str] = []
  total_removed = 0
  invariant_failures: list[DocumentInvariantReport] = []

  for path in md_files:
    orig = path.read_text(encoding="utf-8")
    updated, cnt = strip_tiikaa_includes_in_text(
      orig,
      url_substring=url_substring,
      exclude_url_substrings=exclude_url_substrings,
      recursive=recursive,
    )
    if cnt == 0:
      continue
    inv = verify_document_invariants(orig, updated, file_path=str(path))
    if not inv.ok:
      invariant_failures.append(inv)
      logging.warning("Skipping tiikaa-strip write due to invariant issue in %s: %s", path, inv)
      continue
    modified_files.append(str(path))
    total_removed += cnt
    if not dry_run:
      path.write_text(updated, encoding="utf-8")

  return IncludeFilterReport(
    files_scanned=len(md_files),
    files_modified=tuple(modified_files),
    includes_updated=total_removed,
    hosts_refreshed=(),
    invariant_failures=tuple(invariant_failures),
  )


def get_excluded_spans(
  body_text: str,
  *,
  excluded_details_keywords: Sequence[str] = DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
  exclude_js_includes: bool = True,
) -> list[tuple[int, int]]:
  """Return sorted non-overlapping ``(start, end)`` offsets in ``body_text`` for ``js_include`` and excluded ``<details>`` blocks."""
  spans: list[tuple[int, int]] = []
  if exclude_js_includes:
    for inc in seeker.parse_js_includes(body_text, recursive=False):
      spans.append((inc.start, inc.end))
  if excluded_details_keywords:
    # Check both outermost blocks (and leaves_only fallback when an outer block is not excluded
    # so excluded nested blocks such as <details><summary>मूलम्</summary> still stay protected).
    for blk in details_common.parse_details(
      body_text,
      skip_js_includes=True,
      recursive=True,
      require_summary=True,
    ):
      if any(kw in blk.title for kw in excluded_details_keywords):
        spans.append((blk.start, blk.end))
  return _merge_spans(spans)


def _blank_preserving_newlines(segment: str) -> str:
  return "".join(ch if ch in "\r\n" else " " for ch in segment)


def mask_excluded_regions(
  text: str,
  *,
  excluded_details_keywords: Sequence[str] = DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
  exclude_js_includes: bool = True,
  mask_frontmatter: bool = True,
) -> str:
  """Blank excluded regions (frontmatter, ``js_include``, excluded ``<details>``) while preserving exact line numbers."""
  fm, body = us_converter.split_frontmatter_verbatim(text)
  fm_out = _blank_preserving_newlines(fm) if mask_frontmatter else fm
  spans = get_excluded_spans(
    body,
    excluded_details_keywords=excluded_details_keywords,
    exclude_js_includes=exclude_js_includes,
  )
  if not spans:
    return f"{fm_out}{body}"

  out: list[str] = [fm_out]
  cursor = 0
  for start, end in spans:
    if start > cursor:
      out.append(body[cursor:start])
    out.append(_blank_preserving_newlines(body[start:end]))
    cursor = end
  if cursor < len(body):
    out.append(body[cursor:])
  return "".join(out)


def transform_unmasked_markdown(
  text: str,
  transform_fn: Callable[[str], str],
  *,
  excluded_details_keywords: Sequence[str] = DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
  exclude_js_includes: bool = True,
) -> str:
  """Apply ``transform_fn`` exclusively to body gaps outside frontmatter, ``js_include``, and excluded ``<details>``."""
  fm, body = us_converter.split_frontmatter_verbatim(text)
  spans = get_excluded_spans(
    body,
    excluded_details_keywords=excluded_details_keywords,
    exclude_js_includes=exclude_js_includes,
  )
  if not spans:
    return f"{fm}{transform_fn(body)}"

  out: list[str] = [fm]
  cursor = 0
  for start, end in spans:
    if start > cursor:
      out.append(transform_fn(body[cursor:start]))
    out.append(body[start:end])
    cursor = end
  if cursor < len(body):
    out.append(transform_fn(body[cursor:]))
  return "".join(out)


def is_likely_valid_anunasika(word: str) -> bool:
  """Return True if ``word`` containing ``ँ`` matches a common Vedic or Sanskrit *anunāsika* stem."""
  stripped = regex.sub(r"[\u0951\u0952\u1cdc\u1cd3\u1cd9\u093d]+", "", word)
  stripped = _ACCENT_STRIP_RE.sub("", stripped)
  if not stripped or "ँ" not in stripped:
    return False
  return bool(_VALID_ANUNASIKA_WORD_RE.match(stripped))


def scan_accent_and_sandhi_issues(
  text: str,
  *,
  file_path: str = "",
  excluded_details_keywords: Sequence[str] = DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
  max_findings_per_kind: int | None = None,
) -> FileAccentSummary:
  """Scan unmasked Markdown ``text`` for OCR accent/nasal corruption, dependent accents, and comma-split *pada-pāṭha*s."""
  masked = mask_excluded_regions(
    text,
    excluded_details_keywords=excluded_details_keywords,
    exclude_js_includes=True,
    mask_frontmatter=True,
  )
  counts = {"mangled": 0, "suspect_candrabindu": 0, "dependent": 0, "comma_padapatha": 0}
  findings: list[AccentScanFinding] = []

  def _record(line_no: int, kind: str, snippet: str, line_text: str) -> None:
    counts[kind] += 1
    if max_findings_per_kind is None or counts[kind] <= max_findings_per_kind:
      findings.append(
        AccentScanFinding(
          file_path=file_path,
          line_no=line_no,
          kind=kind,
          snippet=_LINE_CLEAN_SNIPPET_RE.sub(" ", snippet).strip(),
          line=line_text.strip(),
        )
      )

  for line_no, line in enumerate(masked.splitlines(), start=1):
    if not line.strip():
      continue
    # Skip Markdown table separators / HTML comments / pure image links.
    if line.lstrip().startswith("<!--"):
      continue

    for pat in _MANGLED_PATTERNS:
      m = pat.search(line)
      if m:
        _record(line_no, "mangled", m.group(0), line)
        break

    for m_cb in _CANDRABINDU_INLINE_RE.finditer(line):
      tok = m_cb.group(0)
      if not is_likely_valid_anunasika(tok):
        _record(line_no, "suspect_candrabindu", tok, line)
        break

    m_dep = _DEPENDENT_ACCENT_RE.search(line)
    if m_dep:
      _record(line_no, "dependent", m_dep.group(0), line)

    m_comma = _COMMA_PADAPATHA_RE.search(line)
    if m_comma:
      _record(line_no, "comma_padapatha", m_comma.group(0).strip(), line)

  return FileAccentSummary(
    file_path=file_path,
    mangled_count=counts["mangled"],
    suspect_candrabindu_count=counts["suspect_candrabindu"],
    dependent_count=counts["dependent"],
    comma_padapatha_count=counts["comma_padapatha"],
    findings=tuple(findings),
  )


def scan_tree_for_accent_issues(
  roots: Sequence[str | Path] | str | Path,
  *,
  file_filter: Callable[[Path], bool] | None = None,
  exclude_path_substrings: Sequence[str] = (),
  excluded_details_keywords: Sequence[str] = DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
  max_findings_per_file: int = 3,
) -> list[FileAccentSummary]:
  """Scan Markdown trees under ``roots`` and return sorted :class:`FileAccentSummary` items with findings."""
  root_list = [roots] if isinstance(roots, (str, Path)) else list(roots)
  summaries: list[FileAccentSummary] = []
  for path in _iter_md_files(root_list, exclude_path_substrings=exclude_path_substrings):
    if file_filter is not None and not file_filter(path):
      continue
    try:
      text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
      logging.warning("Skipping non-UTF-8 file in scan_tree_for_accent_issues: %s", path)
      continue
    summary = scan_accent_and_sandhi_issues(
      text,
      file_path=str(path),
      excluded_details_keywords=excluded_details_keywords,
      max_findings_per_kind=max_findings_per_file,
    )
    if summary.total_count > 0:
      summaries.append(summary)
  return summaries


def convert_unmasked_to_us_accents(
  text: str,
  *,
  pauses: str = us_converter.DEFAULT_US_PAUSES,
  preserve_existing_us: bool = True,
  skip_pattern: str = us_converter.DEFAULT_SKIP_PATTERN,
  excluded_details_keywords: Sequence[str] = DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
) -> str:
  """Convert dependent accents to US notation outside frontmatter, ``js_include``, and excluded ``<details>``."""
  def _convert_body_slice(chunk: str) -> str:
    # Ensure a body slice beginning with `+++` or `---` cannot trigger split_frontmatter_verbatim.
    prefix = ""
    work = chunk
    if work.startswith(("+++", "---")):
      prefix = "\n"
      work = f"\n{work}"
    converted = us_converter.to_us_accents_markdown(
      work,
      pauses=pauses,
      preserve_existing_us=preserve_existing_us,
      skip_pattern=skip_pattern,
    )
    return converted[len(prefix):] if prefix else converted

  return transform_unmasked_markdown(
    text,
    _convert_body_slice,
    excluded_details_keywords=excluded_details_keywords,
    exclude_js_includes=True,
  )


def apply_text_replacements(
  text: str,
  replacements: Sequence[tuple[str, str]],
  *,
  file_path: str = "",
  excluded_details_keywords: Sequence[str] = DEFAULT_EXCLUDED_DETAILS_KEYWORDS,
  outside_excluded_only: bool = True,
) -> tuple[str, int]:
  """Apply exact ``(old, new)`` string replacements and assert structural/editorial invariants.

  When ``outside_excluded_only=True``, edits only occur outside frontmatter, ``js_include``,
  and excluded ``<details>`` blocks. Raises ``ValueError`` if any invariant breaks.
  """
  applied = 0

  def _apply_slice(chunk: str) -> str:
    nonlocal applied
    cur = chunk
    for old, new in replacements:
      if old and old in cur:
        applied += cur.count(old)
        cur = cur.replace(old, new)
    return cur

  if outside_excluded_only:
    updated = transform_unmasked_markdown(
      text,
      _apply_slice,
      excluded_details_keywords=excluded_details_keywords,
      exclude_js_includes=True,
    )
  else:
    updated = _apply_slice(text)

  inv = verify_document_invariants(text, updated, file_path=file_path)
  if not inv.ok:
    raise ValueError(f"Replacement broke document invariants in {file_path or '<memory>'}: {inv}")
  return updated, applied
