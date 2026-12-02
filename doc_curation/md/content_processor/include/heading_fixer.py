import dataclasses
import logging
import os
from pathlib import Path

import regex

from doc_curation.md.content_processor import section_helper
from doc_curation.md.content_processor.include.seeker import (
  _iter_markdown_files,
  format_open_tag,
  get_tag_attr,
  parse_js_includes,
  parse_open_tag_attrs,
  resolve_include_file_path,
  set_tag_attr,
)
from doc_curation.md.content_processor.include.transformer import (
  _filter_markdown_with_includes,
  _is_trivial_detail_filter,
  _parse_inherited_filters_attr,
  surgical_prefill_content,
  surgical_prefill_transitive,
)

# URLs/paths representing intra-sūkta / mantra-unit / sūtra-leaf content whose inline subheadings belong in bold (`b[]`) when untitled.
_INTRA_SUKTA_PATH_RE = regex.compile(
  r"(?:/vedAH_Rk/|/saMhitA/|sUkta|anuvAk|/sUtra-pAThaH/vishvAsa-prastutiH/"
  r"|/brAhmaNam/(?!.*paniShat)|/AraNyakam/(?!.*paniShat))",
  regex.IGNORECASE,
)
_STRUCTURAL_CHAPTER_PATH_RE = regex.compile(
  r"(?:paniShat|viShaya-vibhAgaH|/karmANi/|/angAni/|dharma-sUtram|paddhatiH|paravastu-sAma/devaH)",
  regex.IGNORECASE,
)


@dataclasses.dataclass(frozen=True)
class IncludeHeadingIssue:
  """One heading-level mismatch detected on a top-level ``js_include`` block."""

  file_path: str
  line_number: int
  url: str
  enclosing_heading_level: int
  current_new_level: str | None
  suggested_new_level: str
  reason: str
  has_title_heading: bool = False
  target_min_heading_level: int | None = None
  target_max_heading_level: int | None = None
  target_heading_count: int = 0


@dataclasses.dataclass(frozen=True)
class IncludeHeadingChange:
  """One ``newLevelForH1`` rewrite applied inside a Markdown file."""

  file_path: str
  line_number: int
  url: str
  old_new_level: str | None
  new_new_level: str
  reason: str


@dataclasses.dataclass(frozen=True)
class IncludeHeadingFixReport:
  """Aggregate summary returned by :func:`fix_include_heading_levels`."""

  scanned_files: int
  changed_files: tuple[str, ...]
  changes: tuple[IncludeHeadingChange, ...]
  propagated_files: tuple[str, ...] = ()
  issues: tuple[IncludeHeadingIssue, ...] = ()


def include_emits_heading_title(attrs_or_tag) -> bool:
  """Return True iff the include attributes cause Hugo JS to render a ``<hN>`` title heading."""
  inc_title = get_tag_attr(attrs_or_tag, "includetitle")
  title_attr = get_tag_attr(attrs_or_tag, "title")
  add_title = inc_title if (inc_title is not None and inc_title.strip() != "") else title_attr
  if not add_title:
    return False
  return add_title.strip().lower() not in ("false", "plain")


def _default_b_bracket_predicate(
  url: str,
  target_fp: str | None,
  target_headings: list[section_helper.HeadingMatch],
  attrs,
  enc_lvl: int,
) -> bool:
  """Return True for untitled intra-sūkta / mantra-unit targets whose headings should use ``b[]``."""
  if not target_headings or include_emits_heading_title(attrs):
    return False
  probe = f"{url or ''} {target_fp or ''}"
  if _STRUCTURAL_CHAPTER_PATH_RE.search(probe):
    return False
  return bool(_INTRA_SUKTA_PATH_RE.search(probe))


def _resolve_target_cached(
  clean_url: str,
  current_file_path: str,
  hugo_base_dir: str,
  resolve_cache: dict[tuple[str, str], str | None],
) -> str | None:
  base_dir = "" if clean_url.startswith("/") else os.path.dirname(os.path.abspath(current_file_path))
  key = (clean_url, base_dir)
  if key not in resolve_cache:
    fp = resolve_include_file_path(
      url=clean_url,
      hugo_base_dir=hugo_base_dir,
      current_file_path=current_file_path,
    )
    resolve_cache[key] = fp if (fp and os.path.isfile(fp)) else None
  return resolve_cache[key]


def _get_filtered_target_headings(
  target_fp: str | None,
  attrs,
  text_cache: dict[str, str],
  heading_cache: dict[tuple[str, str, str, str], list[section_helper.HeadingMatch]],
) -> list[section_helper.HeadingMatch]:
  if not target_fp:
    return []
  dp = get_tag_attr(attrs, "detailspattern") or ""
  dcp = get_tag_attr(attrs, "detailcontentpattern") or ""
  raw_inherited = get_tag_attr(attrs, "data-inherited-filters") or ""
  cache_key = (target_fp, dp, dcp, raw_inherited)
  if cache_key in heading_cache:
    return heading_cache[cache_key]

  if target_fp not in text_cache:
    try:
      text_cache[target_fp] = Path(target_fp).read_text(encoding="utf-8", errors="replace")
    except OSError:
      text_cache[target_fp] = ""
  tgt_text = text_cache[target_fp]

  filtered = tgt_text
  if not _is_trivial_detail_filter(dp, dcp):
    if "<details" in filtered or "js_include" in filtered:
      filtered = _filter_markdown_with_includes(
        filtered,
        details_pattern=dp or None,
        detail_content_pattern=dcp or None,
      )
    else:
      filtered = ""

  for flt in _parse_inherited_filters_attr(raw_inherited):
    if not filtered.strip():
      break
    f_dp = flt.get("detailsPattern")
    f_dcp = flt.get("detailContentPattern")
    if _is_trivial_detail_filter(f_dp, f_dcp):
      continue
    if "<details" in filtered or "js_include" in filtered:
      filtered = _filter_markdown_with_includes(
        filtered,
        details_pattern=f_dp,
        detail_content_pattern=f_dcp,
        summary_prefix=flt.get("summaryPrefix", ""),
      )
    else:
      filtered = ""

  headings = section_helper.find_headings(filtered, skip_details=True, skip_js_includes=True)
  heading_cache[cache_key] = headings
  return headings


def _compute_suggested_level(
  enc_lvl: int,
  has_title: bool,
  min_tgt: int | None,
  max_tgt: int | None,
  prefer_b: bool,
) -> str:
  desired_start = (enc_lvl + 1) if enc_lvl > 0 else 2
  if desired_start > 6:
    return "b[]"
  if prefer_b:
    return "b[]"
  if min_tgt is None:
    return str(desired_start)

  nl_fit = desired_start if has_title else max(1, desired_start + 1 - min_tgt)
  if max_tgt is not None and (nl_fit - 1) + max_tgt > 6:
    return "b[]"
  return str(min(6, nl_fit))


def _evaluate_include_block(
  inc,
  content: str,
  file_path: str,
  enc_lvl: int,
  *,
  hugo_base_dir: str,
  fix_deep: bool,
  fix_shallow_titles: bool,
  fix_top_h1_mirrors: bool,
  b_bracket_predicate,
  resolve_cache: dict[tuple[str, str], str | None],
  text_cache: dict[str, str],
  heading_cache: dict[tuple[str, str, str, str], list[section_helper.HeadingMatch]],
) -> IncludeHeadingIssue | None:
  attrs = parse_open_tag_attrs(inc.open_tag)
  url = (get_tag_attr(attrs, "url") or "").strip()
  if not url:
    return None
  clean_url = url.split("#", 1)[0].split("?", 1)[0]
  target_fp = _resolve_target_cached(clean_url, file_path, hugo_base_dir, resolve_cache)
  tgt_headings = _get_filtered_target_headings(target_fp, attrs, text_cache, heading_cache)

  has_title = include_emits_heading_title(attrs)
  if not tgt_headings and not has_title:
    return None

  nl_raw = get_tag_attr(attrs, "newLevelForH1")
  nl_clean = nl_raw.strip() if nl_raw is not None else None
  if nl_clean == "b[]":
    return None

  min_tgt = min((h.level for h in tgt_headings), default=None)
  max_tgt = max((h.level for h in tgt_headings), default=None)
  prefer_b = bool(b_bracket_predicate(url, target_fp, tgt_headings, attrs, enc_lvl))
  suggested = _compute_suggested_level(enc_lvl, has_title, min_tgt, max_tgt, prefer_b)
  line_no = content.count("\n", 0, inc.start) + 1

  def _make_issue(reason: str) -> IncludeHeadingIssue:
    return IncludeHeadingIssue(
      file_path=file_path,
      line_number=line_no,
      url=url,
      enclosing_heading_level=enc_lvl,
      current_new_level=nl_raw,
      suggested_new_level=suggested,
      reason=reason,
      has_title_heading=has_title,
      target_min_heading_level=min_tgt,
      target_max_heading_level=max_tgt,
      target_heading_count=len(tgt_headings),
    )

  # Validate explicit attribute syntax/range first (mirrors JS getIntLevelForH1: 1..6 or "b[]").
  if nl_clean is not None:
    if not nl_clean.isdigit() or not (1 <= int(nl_clean) <= 6):
      return _make_issue("invalid_new_level")
    nl_cur = int(nl_clean)
  else:
    # Omitted newLevelForH1 leaves headings unshifted in JS (effective level = 1).
    nl_cur = 1

  eff_candidates = []
  if has_title:
    eff_candidates.append(nl_cur)
  if min_tgt is not None:
    eff_candidates.append(min(6, (nl_cur - 1) + min_tgt))
  eff_min = min(eff_candidates)

  # Allow standalone mirror wrapper pages (enc=0, includetitle/title active, nl=1) unless opted in.
  is_top_h1_mirror = (enc_lvl == 0 and has_title and nl_cur == 1 and (min_tgt is None or min_tgt >= 2))

  if enc_lvl > 0 and eff_min <= enc_lvl:
    if min_tgt is None:
      if fix_shallow_titles:
        return _make_issue("shallow_title")
      return None
    return _make_issue("shallow_target_headings")

  if enc_lvl == 0 and eff_min <= 1 and not (is_top_h1_mirror and not fix_top_h1_mirrors):
    if min_tgt is None:
      return _make_issue("shallow_title") if fix_shallow_titles else None
    return _make_issue("shallow_target_headings")

  # Check target heading ceiling clamping or unnecessary deep nesting.
  if min_tgt is not None:
    desired_start = (enc_lvl + 1) if enc_lvl > 0 else 2
    if max_tgt is not None and (nl_cur - 1) + max_tgt > 6:
      if suggested != str(nl_cur):
        return _make_issue("clamped_target_headings")
    if fix_deep and eff_min > max(desired_start, min_tgt) and suggested != str(nl_cur):
      return _make_issue("deep_target_headings")

  return None


def audit_include_heading_levels_in_content(
  content: str,
  file_path: str,
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  fix_deep: bool = True,
  fix_shallow_titles: bool = True,
  fix_top_h1_mirrors: bool = False,
  b_bracket_predicate=None,
  _caches: tuple[dict, dict, dict] | None = None,
) -> list[IncludeHeadingIssue]:
  """Find top-level ``js_include`` blocks in ``content`` whose ``newLevelForH1`` breaks or over-indents heading folding."""
  if "js_include" not in content:
    return []
  resolve_cache, text_cache, heading_cache = _caches if _caches is not None else ({}, {}, {})
  predicate = b_bracket_predicate or _default_b_bracket_predicate

  host_headings = section_helper.find_headings(content, skip_details=True, skip_js_includes=True)
  h_idx = 0
  n_headings = len(host_headings)
  enc_lvl = 0
  issues: list[IncludeHeadingIssue] = []

  for inc in parse_js_includes(content, recursive=False, require_url=True):
    while h_idx < n_headings and host_headings[h_idx].start < inc.start:
      enc_lvl = host_headings[h_idx].level
      h_idx += 1
    issue = _evaluate_include_block(
      inc,
      content,
      file_path,
      enc_lvl,
      hugo_base_dir=hugo_base_dir,
      fix_deep=fix_deep,
      fix_shallow_titles=fix_shallow_titles,
      fix_top_h1_mirrors=fix_top_h1_mirrors,
      b_bracket_predicate=predicate,
      resolve_cache=resolve_cache,
      text_cache=text_cache,
      heading_cache=heading_cache,
    )
    if issue is not None:
      issues.append(issue)
  return issues


def fix_include_heading_levels_in_content(
  content: str,
  file_path: str,
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  fix_deep: bool = True,
  fix_shallow_titles: bool = True,
  fix_top_h1_mirrors: bool = False,
  b_bracket_predicate=None,
  sync_prefill: bool = True,
  _caches: tuple[dict, dict, dict] | None = None,
) -> tuple[str, list[IncludeHeadingChange]]:
  """Rewrite mismatched ``newLevelForH1`` attributes on top-level ``js_include`` blocks in ``content``."""
  if "js_include" not in content:
    return content, []

  resolve_cache, text_cache, heading_cache = _caches if _caches is not None else ({}, {}, {})
  predicate = b_bracket_predicate or _default_b_bracket_predicate
  host_headings = section_helper.find_headings(content, skip_details=True, skip_js_includes=True)
  h_idx = 0
  n_headings = len(host_headings)
  enc_lvl = 0

  edits: list[tuple[int, int, str]] = []
  changes: list[IncludeHeadingChange] = []

  for inc in parse_js_includes(content, recursive=False, require_url=True):
    while h_idx < n_headings and host_headings[h_idx].start < inc.start:
      enc_lvl = host_headings[h_idx].level
      h_idx += 1
    issue = _evaluate_include_block(
      inc,
      content,
      file_path,
      enc_lvl,
      hugo_base_dir=hugo_base_dir,
      fix_deep=fix_deep,
      fix_shallow_titles=fix_shallow_titles,
      fix_top_h1_mirrors=fix_top_h1_mirrors,
      b_bracket_predicate=predicate,
      resolve_cache=resolve_cache,
      text_cache=text_cache,
      heading_cache=heading_cache,
    )
    if issue is None:
      continue
    attrs = parse_open_tag_attrs(inc.open_tag)
    new_attrs = set_tag_attr(attrs, "newlevelforh1", issue.suggested_new_level)
    new_open_tag = format_open_tag(new_attrs)
    if new_open_tag != inc.open_tag:
      edits.append((inc.start, inc.open_end, new_open_tag))
      changes.append(
        IncludeHeadingChange(
          file_path=file_path,
          line_number=issue.line_number,
          url=issue.url,
          old_new_level=issue.current_new_level,
          new_new_level=issue.suggested_new_level,
          reason=issue.reason,
        )
      )

  if not edits:
    return content, []

  updated = content
  for s, e, rep in reversed(edits):
    updated = updated[:s] + rep + updated[e:]

  if sync_prefill:
    updated, _ = surgical_prefill_content(
      updated,
      file_path,
      hugo_base_dir=hugo_base_dir,
      only_if_prefilled=True,
    )
  return updated, changes


def _is_excluded_path(fp: str, exclude_path_substrings) -> bool:
  return any(sub in fp for sub in (exclude_path_substrings or ()))


def audit_include_heading_levels(
  dir_paths,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  *,
  exclude_dir_names=(".git", "public", "themes", "resources", "node_modules"),
  exclude_dir_prefixes=("build_",),
  exclude_path_substrings=(),
  **kwargs,
) -> list[IncludeHeadingIssue]:
  """Audit top-level ``js_include`` heading levels across all Markdown files under ``dir_paths``."""
  caches = ({}, {}, {})
  issues: list[IncludeHeadingIssue] = []
  exclude_names_set = set(exclude_dir_names)
  for fp in _iter_markdown_files(dir_paths, exclude_names_set, exclude_dir_prefixes):
    if _is_excluded_path(fp, exclude_path_substrings):
      continue
    try:
      with open(fp, "rb") as bf:
        raw = bf.read()
      if b"js_include" not in raw:
        continue
      text = raw.decode("utf-8")
    except UnicodeDecodeError:
      logging.warning(f"Skipping non-UTF-8 file in audit_include_heading_levels: {fp}")
      continue
    issues.extend(
      audit_include_heading_levels_in_content(
        text,
        fp,
        hugo_base_dir=hugo_base_dir,
        _caches=caches,
        **kwargs,
      )
    )
  return issues


def fix_include_heading_levels(
  dir_paths,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  *,
  dry_run: bool = False,
  propagate_transitive: bool = False,
  exclude_dir_names=(".git", "public", "themes", "resources", "node_modules"),
  exclude_dir_prefixes=("build_",),
  exclude_path_substrings=(),
  **kwargs,
) -> IncludeHeadingFixReport:
  """Fix mismatched ``newLevelForH1`` attributes across Markdown files under ``dir_paths``."""
  caches = ({}, {}, {})
  scanned = 0
  changed_files: list[str] = []
  all_changes: list[IncludeHeadingChange] = []
  all_issues: list[IncludeHeadingIssue] = []
  exclude_names_set = set(exclude_dir_names)

  for fp in _iter_markdown_files(dir_paths, exclude_names_set, exclude_dir_prefixes):
    if _is_excluded_path(fp, exclude_path_substrings):
      continue
    scanned += 1
    try:
      with open(fp, "rb") as bf:
        raw = bf.read()
      if b"js_include" not in raw:
        continue
      orig = raw.decode("utf-8")
    except UnicodeDecodeError:
      logging.warning(f"Skipping non-UTF-8 file in fix_include_heading_levels: {fp}")
      continue
    if dry_run:
      issues = audit_include_heading_levels_in_content(
        orig,
        fp,
        hugo_base_dir=hugo_base_dir,
        _caches=caches,
        **kwargs,
      )
      if issues:
        all_issues.extend(issues)
        changed_files.append(fp)
        all_changes.extend(
          IncludeHeadingChange(
            file_path=i.file_path,
            line_number=i.line_number,
            url=i.url,
            old_new_level=i.current_new_level,
            new_new_level=i.suggested_new_level,
            reason=i.reason,
          )
          for i in issues
        )
      continue

    updated, file_changes = fix_include_heading_levels_in_content(
      orig,
      fp,
      hugo_base_dir=hugo_base_dir,
      _caches=caches,
      **kwargs,
    )
    if file_changes and updated != orig:
      with open(fp, "w", encoding="utf-8") as f:
        f.write(updated)
      changed_files.append(fp)
      all_changes.extend(file_changes)

  propagated_files: tuple[str, ...] = ()
  if not dry_run and propagate_transitive and changed_files:
    touched = surgical_prefill_transitive(
      dir_paths,
      changed_files,
      hugo_base_dir=hugo_base_dir,
      exclude_path_substrings=exclude_path_substrings,
      only_if_prefilled=True,
    )
    propagated_files = tuple(sorted(set(touched) - set(changed_files)))

  return IncludeHeadingFixReport(
    scanned_files=scanned,
    changed_files=tuple(changed_files),
    changes=tuple(all_changes),
    propagated_files=propagated_files,
    issues=tuple(all_issues),
  )
