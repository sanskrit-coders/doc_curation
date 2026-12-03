"""Includes content-processor subpackage (split from include_helper.py).

Modules:
- :mod:`model` – :class:`Include`.
- :mod:`maker` – creation of include paths, titles and migrated texts.
- :mod:`transformer` – in-place transforms of includes in content.
- :mod:`seeker` – resolving file paths from include urls.
- :mod:`fixer` – normalizing ``title``/``includeTitle``/``collapsed`` attributes and wrappers.
"""

from doc_curation.md.content_processor.include.fixer import (
  IncludeTitleChange,
  IncludeTitleFixReport,
  VpIncludeTitleAuditReport,
  VpIncludeTitleViolation,
  audit_vp_include_titles,
  audit_vp_include_titles_in_content,
  fix_include_titles,
  fix_include_titles_in_content,
)
from doc_curation.md.content_processor.include.heading_fixer import (
  IncludeHeadingChange,
  IncludeHeadingFixReport,
  IncludeHeadingIssue,
  audit_include_heading_levels,
  audit_include_heading_levels_in_content,
  fix_include_heading_levels,
  fix_include_heading_levels_in_content,
  include_emits_heading_title,
)
from doc_curation.md.content_processor.include.maker import init_word_title_maker, make_alt_include, migrate_and_replace_texts, static_include_path_maker, vishvAsa_include_maker
from doc_curation.md.content_processor.include.model import Include
from doc_curation.md.content_processor.include.seeker import (
  BrokenInclude,
  IncludeAuditReport,
  JsIncludeBlock,
  TagBalanceIssue,
  attrs_to_dict,
  audit_includes,
  audit_includes_in_content,
  check_tag_balance,
  diagnose_include_url,
  extract_include_url,
  file_path_from_url,
  format_open_tag,
  get_code_spans,
  get_js_include_spans,
  get_tag_attr,
  has_balanced_divs,
  has_balanced_tags,
  innermost_js_include,
  is_js_include_open_tag,
  parse_js_includes,
  parse_open_tag_attrs,
  resolve_hugo_include_file_path,
  resolve_include_file_path,
  set_collapsed_class,
  set_tag_attr,
)
from doc_curation.md.content_processor.include.transformer import alt_include_adder, deinclude, deinclude_content, filter_details_by_pattern, find_js_include_divs, fix_rel_urls, include_basename_fixer, include_core_with_commentaries, include_to_details, includes_to_details, old_include_remover, prefill_include, prefill_includes, replace_js_includes, strip_js_includes, surgical_prefill_content, surgical_prefill_includes, surgical_prefill_transitive, transform_include_lines, transform_includes_with_soup

__all__ = ["BrokenInclude", "Include", "IncludeAuditReport", "IncludeHeadingChange", "IncludeHeadingFixReport", "IncludeHeadingIssue", "IncludeTitleChange", "IncludeTitleFixReport", "JsIncludeBlock", "TagBalanceIssue", "VpIncludeTitleAuditReport", "VpIncludeTitleViolation", "alt_include_adder", "attrs_to_dict", "audit_include_heading_levels", "audit_include_heading_levels_in_content", "audit_includes", "audit_includes_in_content", "audit_vp_include_titles", "audit_vp_include_titles_in_content", "check_tag_balance", "deinclude", "deinclude_content", "diagnose_include_url", "extract_include_url", "file_path_from_url", "filter_details_by_pattern", "find_js_include_divs", "fix_include_heading_levels", "fix_include_heading_levels_in_content", "fix_include_titles", "fix_include_titles_in_content", "fix_rel_urls", "format_open_tag", "get_code_spans", "get_js_include_spans", "get_tag_attr", "has_balanced_divs", "has_balanced_tags", "include_basename_fixer", "include_core_with_commentaries", "include_emits_heading_title", "include_to_details", "includes_to_details", "init_word_title_maker", "innermost_js_include", "is_js_include_open_tag", "make_alt_include", "migrate_and_replace_texts", "old_include_remover", "parse_js_includes", "parse_open_tag_attrs", "prefill_include", "prefill_includes", "replace_js_includes", "resolve_hugo_include_file_path", "resolve_include_file_path", "set_collapsed_class", "set_tag_attr", "static_include_path_maker", "strip_js_includes", "surgical_prefill_content", "surgical_prefill_includes", "surgical_prefill_transitive", "transform_include_lines", "transform_includes_with_soup", "vishvAsa_include_maker"]
