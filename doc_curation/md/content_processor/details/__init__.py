"""Details content-processor subpackage (split from details_helper.py).

Modules:
- :mod:`model` – :class:`Detail`.
- :mod:`common` – shared private helpers.
- :mod:`transformer` – in-place transforms of existing details.
- :mod:`maker` – creation of details from plain text.
- :mod:`seeker` – finding/reading details.
"""

from doc_curation.md.content_processor.details.common import (
  DetailBlock,
  DetailTitleCapture,
  _denumerify,
  _get_number,
  _normalize_spaces,
  _remap_source_matches,
  check_details_balanced,
  count_details_tags,
  find_detail_captures_by_title_id,
  get_detail_int_map,
  get_js_include_spans,
  get_top_level_detail_spans,
  has_balanced_details,
  normalize_details_spacing,
  parse_details,
  parse_top_level_details,
  remove_details,
  replace_detail_blocks,
  split_details_and_gaps,
  transform_outside_spans,
  transform_top_level_details,
)
from doc_curation.md.content_processor.details.maker import (
  interleave_from_file,
  non_detail_parts_to_detail,
  paragraphs_to_details,
  pattern_to_details,
  sections_to_details,
  shlokas_to_details,
  shlokas_to_muula_viprastuti_details,
  wrap_into_detail,
)
from doc_curation.md.content_processor.details.model import Detail
from doc_curation.md.content_processor.details.seeker import count_details, dump_detail_content, extract_detail_tags_from_file, get_detail, get_detail_bunches, get_detail_content, get_details, get_neighbor_detail, get_nieghbor_detail
from doc_curation.md.content_processor.details.transformer import (
  _rearrange_adjacent_details,
  add_detail_footnotes,
  adjascent_inserter,
  autonumber_details,
  bold_detail_headings,
  dedetailsify,
  detail_content_replacer_soup,
  detail_remover,
  details_to_latex,
  insert_adjascent_element,
  insert_duplicate_adjascent,
  lift_details_out_of_wrapper,
  merge_details,
  merge_successive,
  open_attribute_fixer,
  rearrange_details,
  remove_adjascent_duplicates,
  restore_mUla,
  set_id_from_neighbor,
  transform_detail_tags_with_soup,
  transform_details_with_soup,
  transliterate_details,
)

__all__ = ["Detail", "DetailBlock", "DetailTitleCapture", "_denumerify", "_get_number", "_normalize_spaces", "_remap_source_matches", "_rearrange_adjacent_details", "add_detail_footnotes", "adjascent_inserter", "autonumber_details", "bold_detail_headings", "check_details_balanced", "count_details_tags", "count_details", "dedetailsify", "detail_content_replacer_soup", "detail_remover", "details_to_latex", "dump_detail_content", "extract_detail_tags_from_file", "find_detail_captures_by_title_id", "get_detail", "get_detail_bunches", "get_detail_content", "get_detail_int_map", "get_details", "get_js_include_spans", "get_neighbor_detail", "get_nieghbor_detail", "get_top_level_detail_spans", "has_balanced_details", "insert_adjascent_element", "insert_duplicate_adjascent", "interleave_from_file", "lift_details_out_of_wrapper", "merge_details", "merge_successive", "non_detail_parts_to_detail", "normalize_details_spacing", "open_attribute_fixer", "paragraphs_to_details", "parse_details", "parse_top_level_details", "pattern_to_details", "rearrange_details", "remove_adjascent_duplicates", "remove_details", "replace_detail_blocks", "restore_mUla", "sections_to_details", "set_id_from_neighbor", "shlokas_to_details", "shlokas_to_muula_viprastuti_details", "split_details_and_gaps", "transform_detail_tags_with_soup", "transform_details_with_soup", "transform_outside_spans", "transform_top_level_details", "transliterate_details", "wrap_into_detail"]
