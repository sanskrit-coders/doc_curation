import html
import json
import logging
import os

import regex
from bs4 import BeautifulSoup
from markdown_it import MarkdownIt
from doc_curation.md import content_processor, library
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.include.maker import make_alt_include
from doc_curation.md.content_processor.include.seeker import (
  JsIncludeBlock,
  _ATTR_URL_RE,
  _DIV_TAG_RE,
  _OPEN_DIV_RE,
  attrs_to_dict,
  check_tag_balance,
  file_path_from_url,
  format_open_tag,
  get_code_spans,
  get_tag_attr,
  has_balanced_tags,
  is_js_include_open_tag,
  parse_js_includes,
  parse_open_tag_attrs,
  resolve_include_file_path,
  set_tag_attr,
)
from doc_curation.md.content_processor.section_helper import fix_headers
from doc_curation.md.file import MdFile
from doc_curation.md.library import arrangement
from doc_curation.scraping.html_scraper import souper


def replace_js_includes(
  content: str,
  replacer,
  *,
  recursive: bool = False,
  url_pattern: str | None = None,
  title_pattern: str | None = None,
  require_url: bool = False,
  collapse_blank_lines: bool = False,
  skip_fenced_code: bool = True,
) -> str:
  """Replace or remove balanced ``js_include`` blocks using ``replacer(block) -> str | None``.

  When ``recursive=False`` (default), operates strictly on top-level
  ``js_include`` blocks without descending into nested prefilled snapshots.
  When ``recursive=True``, transforms inner ``js_include`` children first so
  outer blocks see updated bodies.
  """
  if not content or "js_include" not in content.lower():
    return content

  all_blocks = parse_js_includes(content, recursive=recursive, require_url=require_url, skip_fenced_code=skip_fenced_code)
  if not all_blocks:
    return content

  url_rx = regex.compile(url_pattern) if isinstance(url_pattern, str) else url_pattern
  title_rx = regex.compile(title_pattern) if isinstance(title_pattern, str) else title_pattern

  def _matches(blk: JsIncludeBlock) -> bool:
    if url_rx is not None and not url_rx.search(blk.url):
      return False
    if title_rx is not None and not title_rx.search(blk.title or ""):
      return False
    return True

  if not recursive:
    targets = [blk for blk in all_blocks if _matches(blk)]
    if not targets:
      return content
    out = []
    pos = 0
    for blk in targets:
      if blk.start > pos:
        out.append(content[pos:blk.start])
      rep = replacer(blk)
      if rep is not None:
        out.append(rep)
      pos = blk.end
    if pos < len(content):
      out.append(content[pos:])
    result = "".join(out)
    return regex.sub(r"\n{3,}", "\n\n", result) if collapse_blank_lines else result

  def _render_range(range_start: int, range_end: int, cand_indices: list[int]) -> str:
    out_parts: list[str] = []
    cursor = range_start
    n = len(cand_indices)
    i = 0
    while i < n:
      idx = cand_indices[i]
      blk = all_blocks[idx]
      child_indices: list[int] = []
      j = i + 1
      while j < n and all_blocks[cand_indices[j]].end <= blk.end:
        child_indices.append(cand_indices[j])
        j += 1

      if blk.start > cursor:
        out_parts.append(content[cursor:blk.start])

      if child_indices:
        new_body_raw = _render_range(blk.open_end, blk.close_start, child_indices)
        cur_raw = f"{blk.open_tag}{new_body_raw}</div>"
        cur_blk = JsIncludeBlock(
          start=blk.start,
          open_end=blk.open_end,
          close_start=blk.open_end + len(new_body_raw),
          end=blk.open_end + len(new_body_raw) + len("</div>"),
          open_tag=blk.open_tag,
          raw=cur_raw,
          body_raw=new_body_raw,
          url=blk.url,
          title=blk.title,
          h1_level=blk.h1_level,
          collapsed=blk.collapsed,
          depth=blk.depth,
          has_nested_includes=blk.has_nested_includes,
        )
      else:
        cur_blk = blk

      if _matches(cur_blk):
        rep = replacer(cur_blk)
        if rep is not None:
          out_parts.append(rep)
      else:
        out_parts.append(cur_blk.raw)

      cursor = blk.end
      i = j
    if cursor < range_end:
      out_parts.append(content[cursor:range_end])
    return "".join(out_parts)

  result = _render_range(0, len(content), list(range(len(all_blocks))))
  return regex.sub(r"\n{3,}", "\n\n", result) if collapse_blank_lines else result


def strip_js_includes(
  content: str,
  *,
  url_pattern: str | None = None,
  title_pattern: str | None = None,
  recursive: bool = False,
  require_url: bool = False,
  collapse_blank_lines: bool = True,
  skip_fenced_code: bool = True,
) -> str:
  """Remove balanced ``js_include`` blocks (optionally filtered by URL/title) from ``content``."""
  return replace_js_includes(
    content,
    lambda _blk: "",
    recursive=recursive,
    url_pattern=url_pattern,
    title_pattern=title_pattern,
    require_url=require_url,
    collapse_blank_lines=collapse_blank_lines,
    skip_fenced_code=skip_fenced_code,
  )


def transform_include_lines(md_file, transformer, dry_run=False):
  """Transform balanced top-level ``js_include`` blocks via ``transformer(JsIncludeBlock) -> str``."""
  [_, content] = md_file.read()
  new_content = replace_js_includes(content, transformer, recursive=False)
  md_file.replace_content_metadata(new_content=new_content, dry_run=dry_run)

def _transform_includes_with_soup_impl(content, metadata, transformer, *args, **kwargs):
  # Stray usage of < can fool the soup parser. Hence the below.
  # This will still pass through md files with non js_inclde tags which can be messed up, like  
  # {{< figure src="images/vaidika-puM-deva-jAlam.jpg" title="" class="thumbnail">}}  
    # but that will be fixed later.
  if "js_include" not in content:
    return content
  
  # Having divs within markdown list items can lead to this function producing the closing tag outside the list item. This can then lead to mangled html, which can then cause page inclusion javascript calls to fail. 
  content = regex.sub(r"(?=\n|^)( *[-*] .+)<div", "$1\n\n<div", content)
  soup = content_processor._soup_from_content(content=content, metadata=metadata)
  if soup is None:
    return content
  includes = soup.select("div.js_include")
  # logging.debug(f"Processing {metadata['_file_path']}")
  for inc in includes:
    top_level_include = True
    parents = list(inc.parents)
    if len(parents) == 0:
      # Decomposed include?
      continue
    for parent in parents:
      if "js_include" in parent.get("class", []):
        top_level_include = False
        break
    if top_level_include:
      transformer(inc, metadata["_file_path"], *args, **kwargs)
  new_content = content_processor._make_content_from_soup(soup=soup)

  # The below is for hugo shortcuts. Eg.
  # {{< figure src="images/vaidika-puM-deva-jAlam.jpg" title="" class="thumbnail">}}  
  new_content = new_content.replace("{{&lt;", "{{<").replace("&gt;}}", ">}}")

  # Fix quotation symbols in markdown
  new_content = regex.sub(r"(?<=\s)&gt;", ">", new_content)

  html_escapes = list(regex.findall(r"&[lg]t;(?=/?d(iv|etails))", new_content))
  if len(html_escapes) > 0:
    logging.warning(f"Somehow < or > was replaced in " + metadata["_file_path"])
    return content
  return new_content


def transform_includes_with_soup(content, metadata, transformer, *args, **kwargs):
  if not content or "js_include" not in content:
    return content

  # If there are no real js_include directives outside code blocks, leave content untouched.
  if not parse_js_includes(content, recursive=True):
    return content

  code_spans = get_code_spans(content)
  code_spans = [s for s in code_spans if "js_include" in content[s[0]:s[1]]]
  if code_spans:
    parts = []
    pos = 0
    for s, e in code_spans:
      if s > pos:
        parts.append(_transform_includes_with_soup_impl(content[pos:s], metadata, transformer, *args, **kwargs))
      parts.append(content[s:e])
      pos = e
    if pos < len(content):
      parts.append(_transform_includes_with_soup_impl(content[pos:], metadata, transformer, *args, **kwargs))
    return "".join(parts)
  return _transform_includes_with_soup_impl(content, metadata, transformer, *args, **kwargs)

def old_include_remover(inc, *args, **kwargs):
  """To be used with transform_include_lines.
  
  :param inc: 
  :return: 
  """
  if "title_to_exclude" in kwargs:
    if not inc.attrs["title"] == kwargs["title_to_exclude"]:
      return inc.decompose()
  elif "url_to_exclude" in kwargs:
    if not regex.fullmatch(kwargs["url_to_exclude"], inc.attrs["url"]):
      return inc.decompose()
  elif not "includetitle" in inc.attrs:
    return inc.decompose()

def _served_dir(file_path, is_md_raw=False):
  """Map a Hugo ``static/`` or ``content/`` file path to its served URL-equivalent folder path."""
  norm_path = str(file_path)
  if "/static/" in norm_path:
    served = norm_path.replace("/static/", "/", 1)
    return os.path.dirname(served) if (is_md_raw or served.endswith("_index.md")) else served + "/"
  if "/content/" in norm_path:
    served = norm_path.replace("/content/", "/", 1)
    return os.path.dirname(served) if served.endswith("_index.md") else served + "/"
  if norm_path.endswith("_index.md"):
    return os.path.dirname(norm_path)
  return norm_path + "/"


def fix_rel_urls(content, from_path, to_path):
  src_folder = _served_dir(from_path, is_md_raw=str(from_path).endswith(".md") and "/static/" in str(from_path))
  dest_folder = _served_dir(to_path)

  def _relativize(orig_url):
    # Skip if URL has a scheme (http:, mailto:, javascript:, tel:, data: ...) or starts with '#' or '/'
    if regex.match(r'[a-zA-Z][a-zA-Z0-9+.\-]*:', orig_url) or orig_url.startswith(('#', '/')):
      return orig_url
    resolved = os.path.normpath(os.path.join(src_folder, orig_url))
    return os.path.relpath(resolved, dest_folder)

  def replacer(match):
    return f'{match.group(1)}{_relativize(match.group(2))}{match.group(3)}'

  # Fix both image ![](url) and link [](url) references
  pattern = regex.compile(r'(!?\[.*?\]\()([^\)\s]+)(\))')
  return pattern.sub(replacer, content)


_TAG_ATTR_RE = regex.compile(
  r"""\b([a-zA-Z_:][a-zA-Z0-9_.:-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?"""
)
_INNER_HTML_TAG_RE = regex.compile(r"<[^>]+>")
_extract_open_tag_attrs = attrs_to_dict


def _extract_bs_attrs(tag) -> dict[str, str]:
  """Normalize BeautifulSoup tag attributes into lowercase string values matching ``_extract_open_tag_attrs``."""
  attrs: dict[str, str] = {}
  for k, v in (tag.attrs or {}).items():
    kl = str(k).lower()
    if isinstance(v, list):
      attrs[kl] = " ".join(str(x) for x in v)
    elif v is None:
      attrs[kl] = ""
    else:
      attrs[kl] = str(v)
  return attrs


_MD_RENDERER = MarkdownIt()


def _extract_detail_content_text(body_raw: str) -> str:
  """Extract rendered visible text of a ``<details>`` body (excluding tags/attributes, matching JS ``textContent``)."""
  # Insert blank lines around nested <details>/<summary> tags so CommonMark parses Markdown inside them.
  normalized = regex.sub(r"</?(?:details|summary)\b[^>]*>", "\n\n", body_raw).strip()
  if not normalized:
    return ""
  rendered = _MD_RENDERER.render(normalized)
  return html.unescape(_INNER_HTML_TAG_RE.sub("", rendered)).strip()


def _compile_optional_detail_pattern(pattern: str | None, attr_name: str):
  if not pattern or pattern.strip() == ".*":
    return None
  try:
    return regex.compile(pattern, flags=regex.DOTALL)
  except regex.error as exc:
    logging.error(f"Invalid {attr_name} regex {pattern!r}: {exc}")
    raise ValueError(exc) from exc


def _is_trivial_detail_filter(details_pattern: str | None, detail_content_pattern: str | None) -> bool:
  dp_trivial = not details_pattern or details_pattern.strip() == ".*"
  dcp_trivial = not detail_content_pattern or detail_content_pattern.strip() == ".*"
  return dp_trivial and dcp_trivial


def _parse_inherited_filters_attr(raw: str | None) -> list[dict[str, str]]:
  if not raw:
    return []
  try:
    parsed = json.loads(html.unescape(raw))
  except (ValueError, TypeError):
    return []
  if not isinstance(parsed, list):
    return []
  out: list[dict[str, str]] = []
  for item in parsed:
    if isinstance(item, dict):
      out.append({
        "detailsPattern": str(item.get("detailsPattern") or ".*"),
        "detailContentPattern": str(item.get("detailContentPattern") or ".*"),
        "summaryPrefix": str(item.get("summaryPrefix") or ""),
      })
  return out


def _encode_inherited_filters_attr(filters: list[dict[str, str]]) -> str:
  """Serialize inherited filters as compact JSON safe inside single-quoted HTML attributes without ``&quot;`` escapes."""
  compact: list[dict[str, str]] = []
  for flt in filters:
    dp = str(flt.get("detailsPattern") or ".*")
    dcp = str(flt.get("detailContentPattern") or ".*")
    sp = str(flt.get("summaryPrefix") or "")
    entry: dict[str, str] = {}
    if dp != ".*" or (dcp == ".*" and not sp):
      entry["detailsPattern"] = dp
    if dcp != ".*":
      entry["detailContentPattern"] = dcp
    if sp:
      entry["summaryPrefix"] = sp
    compact.append(entry)
  raw_json = json.dumps(compact, ensure_ascii=False, separators=(",", ":"))
  return (
    raw_json
    .replace("'", "\\u0027")
    .replace("<", "\\u003c")
    .replace(">", "\\u003e")
    .replace("&", "\\u0026")
  )


def _append_inherited_filter_to_open_tag(
  open_tag: str,
  flt_spec: dict[str, str],
  *,
  suppress_title: bool = False,
) -> str:
  tag_attrs = parse_open_tag_attrs(open_tag)
  existing = _parse_inherited_filters_attr(get_tag_attr(tag_attrs, "data-inherited-filters"))
  existing.append({
    "detailsPattern": str(flt_spec.get("detailsPattern") or ".*"),
    "detailContentPattern": str(flt_spec.get("detailContentPattern") or ".*"),
    "summaryPrefix": str(flt_spec.get("summaryPrefix") or ""),
  })
  tag_attrs = set_tag_attr(tag_attrs, "data-inherited-filters", _encode_inherited_filters_attr(existing))
  if suppress_title:
    tag_attrs = set_tag_attr(tag_attrs, "title", None)
    tag_attrs = set_tag_attr(tag_attrs, "includetitle", "false")
  return format_open_tag(tag_attrs)


def _get_explicit_include_title(attrs: dict[str, str]) -> str:
  inc_title_attr = attrs.get("includetitle")
  if inc_title_attr is not None and str(inc_title_attr).strip().lower() == "false":
    return ""
  return (attrs.get("title") or "").strip()


def _parse_top_level_details_and_includes(text: str) -> list[tuple[str, object]]:
  """Return disjoint top-level ``("details", DetailBlock)`` and ``("include", JsIncludeBlock)`` items in order."""
  details_blocks = details_common.parse_details(text, recursive=False, require_summary=False, skip_js_includes=True)
  detail_spans = [(b.start, b.end) for b in details_blocks]
  inc_blocks = [
    ib for ib in parse_js_includes(text, recursive=False, require_url=False)
    if not any(ds <= ib.start and ib.end <= de for ds, de in detail_spans)
  ]
  items: list[tuple[str, object]] = [("details", b) for b in details_blocks] + [("include", b) for b in inc_blocks]
  items.sort(key=lambda pair: pair[1].start)
  return items


def _filter_markdown_with_includes(
  content: str,
  details_pattern: str | None = None,
  detail_content_pattern: str | None = None,
  *,
  summary_prefix: str = "",
  resolve_include_fn=None,
) -> str:
  """Filter ``<details>`` blocks and recursively propagate filters into nested ``js_include`` blocks."""
  try:
    details_pat = _compile_optional_detail_pattern(details_pattern, "detailsPattern")
    content_pat = _compile_optional_detail_pattern(detail_content_pattern, "detailContentPattern")
  except ValueError:
    return content
  if details_pat is None and content_pat is None:
    return content

  use_summary_path = bool(details_pat is not None and details_pattern and "/" in details_pattern)
  norm_dp = details_pattern or ".*"
  norm_dcp = detail_content_pattern or ".*"

  def _collect(text: str, out: list[str], cur_prefix: str, inside_rejected_details: bool) -> None:
    for kind, item in _parse_top_level_details_and_includes(text):
      if kind == "details":
        block = item.raw
        summary_raw = item.title_raw
        summary_text = _INNER_HTML_TAG_RE.sub("", summary_raw).strip()
        summary_path = (
          (f"{cur_prefix}/{summary_text}" if summary_text else cur_prefix)
          if cur_prefix
          else summary_text
        )
        body_raw = item.body_raw
        summary_matches = (
          details_pat is None
          or bool(details_pat.search(summary_text))
          or (use_summary_path and bool(details_pat.search(summary_path)))
        )
        content_matches = (
          True
          if not summary_matches or content_pat is None
          else bool(content_pat.search(_extract_detail_content_text(body_raw)))
        )
        if summary_matches and content_matches:
          out.append(block)
        elif body_raw:
          _collect(body_raw, out, summary_path, True)
      else:
        inc_attrs = _extract_open_tag_attrs(item.open_tag)
        inc_title = _get_explicit_include_title(inc_attrs)
        inc_path = (
          (f"{cur_prefix}/{inc_title}" if inc_title else cur_prefix)
          if cur_prefix
          else inc_title
        )
        if inside_rejected_details:
          if details_pat is None or not inc_title:
            continue
          if not details_pat.search(inc_title) and not (use_summary_path and details_pat.search(inc_path)):
            continue
        flt_spec = {
          "detailsPattern": norm_dp,
          "detailContentPattern": norm_dcp,
          "summaryPrefix": cur_prefix,
        }
        if resolve_include_fn is not None:
          resolved_html = resolve_include_fn(item, inc_attrs, flt_spec)
          if resolved_html and resolved_html.strip():
            out.append(resolved_html.strip())
        else:
          # Pure string fallback (no file resolution): match explicit title or recurse into prefilled body.
          inner_body, existing_summary, _, _ = _extract_existing_wrapper(item.body_raw)
          eff_title = inc_title or existing_summary
          eff_path = (
            (f"{cur_prefix}/{eff_title}" if eff_title else cur_prefix)
            if cur_prefix
            else eff_title
          )
          title_matches = bool(
            eff_title and (
              details_pat is None
              or details_pat.search(eff_title)
              or (use_summary_path and details_pat.search(eff_path))
            )
          )
          content_matches = title_matches and (
            content_pat is None or bool(content_pat.search(_extract_detail_content_text(inner_body)))
          )
          if title_matches and content_matches:
            out.append(item.raw)
          elif inner_body:
            _collect(inner_body, out, eff_path if eff_title else cur_prefix, False)

  matched: list[str] = []
  _collect(content, matched, summary_prefix or "", False)
  return "\n\n".join(matched)


def filter_details_by_pattern(
  content: str,
  details_pattern: str | None = None,
  detail_content_pattern: str | None = None,
  *,
  summary_prefix: str = "",
) -> str:
  """Keep only ``<details>`` blocks whose ``<summary>`` and content match ``details_pattern`` and ``detail_content_pattern``."""
  return _filter_markdown_with_includes(
    content,
    details_pattern=details_pattern,
    detail_content_pattern=detail_content_pattern,
    summary_prefix=summary_prefix,
    resolve_include_fn=None,
  )


def _format_metadata_detail(metadata: dict, detail_name: str) -> str:
  """Render frontmatter metadata inside ``<details>`` matching ``mdInclude.js``."""
  clean_meta = {k: v for k, v in (metadata or {}).items() if not str(k).startswith("_")}
  meta_json = json.dumps(clean_meta, indent=2, ensure_ascii=False, default=str)
  meta_md = regex.sub(r"(\s*[\{\[\]\}])", "", meta_json)
  meta_md = regex.sub(r"(\n +)", r"\1- ", meta_md).strip()
  return f"<details><summary>{detail_name}</summary>\n\n{meta_md}\n</details>"


def _apply_md_frontmatter_options(inc_meta: dict, inc_content: str, attrs: dict[str, str], url: str) -> str:
  """Apply ``mdInclude.js`` frontmatter options (``fieldNames`` and ``metadataDetailName``) for ``.md`` targets."""
  clean_url = (url or "").split("#", 1)[0].split("?", 1)[0]
  if not clean_url.endswith(".md"):
    return inc_content
  out = inc_content
  if "metadatadetailname" in attrs:
    raw_name = (attrs.get("metadatadetailname") or "").strip()
    if raw_name.lower() != "false":
      detail_name = raw_name or "Metadata"
      out = f"{_format_metadata_detail(inc_meta, detail_name)}\n\n{out}"
  field_names = (attrs.get("fieldnames") or "").strip()
  if field_names:
    clean_meta = {k: v for k, v in (inc_meta or {}).items() if not str(k).startswith("_")}
    parts = []
    for raw_field in field_names.split(","):
      fn = raw_field.strip()
      if fn in clean_meta and clean_meta[fn] is not None:
        parts.append(f"{fn} : {clean_meta[fn]}")
      else:
        parts.append("")
    out = "\n\n".join(parts) + "\n\n" + out
  return out


def _effective_h1_level(raw_new_level, h1_level_offset=0, default_level=2):
  """Compute clamped effective H1 level (1..6 or ``"b[]"``), matching JS nested include math."""
  if h1_level_offset == "b[]" or raw_new_level == "b[]":
    return "b[]"
  if raw_new_level is not None and str(raw_new_level).strip().isdigit():
    own = int(str(raw_new_level).strip())
    if own < 1 or own > 6:
      own = 6
  else:
    own = default_level
  if isinstance(h1_level_offset, int) and h1_level_offset > 0:
    return min(6, (own - 1) + h1_level_offset)
  return max(1, min(6, own))


def _resolve_title_from_attrs(attrs: dict[str, str], inc_meta: dict, fallback_title: str = "") -> tuple[str, bool]:
  """Resolve ``(title, is_plain)`` using JS ``includeTitle`` / ``title`` precedence."""
  inc_title_attr = attrs.get("includetitle")
  title_attr = (attrs.get("title") or "").strip()
  add_title = inc_title_attr if inc_title_attr is not None else (title_attr or None)
  if not add_title or str(add_title).strip().lower() == "false":
    return "", False
  resolved = title_attr or str((inc_meta or {}).get("title") or fallback_title).strip()
  is_plain = str(add_title).strip().lower() == "plain"
  return resolved, is_plain


def _set_summary_heading_level(text: str, target_h1_level) -> str:
  """Update ``<summary><hN>...</hN></summary>`` wrapper headings to match ``target_h1_level`` (``1..6`` or ``"b[]"``)."""
  def _repl(match):
    prefix, _lvl, attr_tail, inner, suffix = match.groups()
    if target_h1_level == "b[]":
      return f"{prefix}{inner}{suffix}"
    lvl = max(1, min(6, int(target_h1_level)))
    return f"{prefix}<h{lvl}{attr_tail}>{inner}</h{lvl}>{suffix}"

  return regex.sub(
    r"(<summary\b[^>]*>\s*)<h(\d+)(\b[^>]*)>(.*?)</h\2>(\s*</summary>)",
    _repl,
    text,
    flags=regex.S | regex.IGNORECASE,
  )


def _shift_summary_headings(text: str, parent_h1_level) -> str:
  """Shift ``<summary><hN>...</hN></summary>`` headings in included HTML by ``parent_h1_level``."""
  if parent_h1_level == "b[]":
    return _set_summary_heading_level(text, "b[]")
  if not isinstance(parent_h1_level, int) or parent_h1_level <= 0:
    return text

  def _repl(match):
    prefix, lvl_str, attr_tail, inner, suffix = match.groups()
    shifted = _effective_h1_level(int(lvl_str), h1_level_offset=parent_h1_level)
    return f"{prefix}<h{shifted}{attr_tail}>{inner}</h{shifted}>{suffix}"

  return regex.sub(
    r"(<summary\b[^>]*>\s*)<h([1-6])(\b[^>]*)>(.*?)</h\2>(\s*</summary>)",
    _repl,
    text,
    flags=regex.S | regex.IGNORECASE,
  )


def _normalize_open_tag_inherited_filters(attrs: list[tuple[str, str | None, str]]) -> list[tuple[str, str | None, str]]:
  raw_inherited = get_tag_attr(attrs, "data-inherited-filters")
  if raw_inherited is None:
    return attrs
  parsed = _parse_inherited_filters_attr(raw_inherited)
  if not parsed:
    return attrs
  return set_tag_attr(attrs, "data-inherited-filters", _encode_inherited_filters_attr(parsed))


def _relativize_html_attrs(content: str, from_path: str, to_path: str, parent_h1_level=None) -> str:
  """Relativize HTML ``src``, nested ``js_include`` ``url``/``newLevelForH1``, and Markdown links/images."""
  content = fix_rel_urls(content=content, from_path=from_path, to_path=to_path)
  src_folder = _served_dir(from_path, is_md_raw=str(from_path).endswith(".md") and "/static/" in str(from_path))
  dest_folder = _served_dir(to_path)

  def _relativize(orig_url: str) -> str:
    if not orig_url or regex.match(r'[a-zA-Z][a-zA-Z0-9+.\-]*:', orig_url) or orig_url.startswith(('#', '/')):
      return orig_url
    resolved = os.path.normpath(os.path.join(src_folder, orig_url))
    return os.path.relpath(resolved, dest_folder)

  content = regex.sub(
    r"""(<(?:img|source|div)\b[^>]*?\bsrc=["'])([^"']+)(["'])""",
    lambda m: f"{m.group(1)}{_relativize(m.group(2))}{m.group(3)}",
    content,
    flags=regex.IGNORECASE,
  )

  def _fix_nested_inc(match):
    tag = match.group(0)
    if not is_js_include_open_tag(tag):
      return tag
    attrs = parse_open_tag_attrs(tag)
    orig_url = get_tag_attr(attrs, "url")
    if orig_url is not None:
      attrs = set_tag_attr(attrs, "url", _relativize(orig_url))
    if parent_h1_level == "b[]":
      if get_tag_attr(attrs, "newLevelForH1") is not None:
        attrs = set_tag_attr(attrs, "newLevelForH1", "b[]")
    elif isinstance(parent_h1_level, int) and parent_h1_level > 0:
      raw_nl = get_tag_attr(attrs, "newLevelForH1")
      if raw_nl is not None and raw_nl.strip().isdigit():
        shifted = min(6, (int(raw_nl.strip()) - 1) + parent_h1_level)
        attrs = set_tag_attr(attrs, "newLevelForH1", str(shifted))
    attrs = _normalize_open_tag_inherited_filters(attrs)
    return format_open_tag(attrs)

  content = _OPEN_DIV_RE.sub(_fix_nested_inc, content)
  return _shift_summary_headings(content, parent_h1_level)


def _wrap_child_include_block(
  inc_blk: JsIncludeBlock,
  inc_attrs: dict[str, str],
  child_meta: dict,
  child_body: str,
  child_h1_level,
  *,
  suppress_wrapper: bool,
  flt_spec: dict[str, str],
  dynamic_loading: bool = True,
) -> str:
  """Render a resolved nested ``js_include`` block after recursive filtering."""
  if not child_body.strip():
    return ""
  child_quote_level = _parse_quote_level(inc_attrs.get("quote"))
  if suppress_wrapper:
    had_title = bool(_resolve_title_from_attrs(inc_attrs, child_meta, fallback_title="")[0])
    new_open_tag = _append_inherited_filter_to_open_tag(
      inc_blk.open_tag,
      flt_spec,
      suppress_title=had_title,
    )
    inner = child_body.strip()
    if child_quote_level > 0:
      inner = _quote_markdown(inner, child_quote_level)
    return f"{new_open_tag}\n{inner}\n</div>"

  # Title wrapper satisfied the filter: keep open_tag and preserve/build {Loading} wrapper.
  unquoted_prev, _ = _strip_leading_blockquote(inc_blk.body_raw)
  loading_match = _match_loading_details_wrapper(unquoted_prev)
  m_hash = None if loading_match else _HASH_LOADING_RE.match(unquoted_prev)
  if loading_match:
    blk, _, _ = loading_match
    wrap_head = _set_summary_heading_level(unquoted_prev[:blk.body_start], child_h1_level)
    old_inner = blk.body_raw
    wrap_tail = unquoted_prev[blk.close_start:]
    lead_ws = old_inner[: len(old_inner) - len(old_inner.lstrip())] or "\n\n"
    trail_ws = old_inner[len(old_inner.rstrip()) :] or "\n"
    wrapped = wrap_head + lead_ws + child_body.strip() + trail_ws + wrap_tail
  elif m_hash:
    wrap_head, _, old_inner = m_hash.group(1), m_hash.group(2), m_hash.group(3)
    lead_ws = old_inner[: len(old_inner) - len(old_inner.lstrip())] or "\n"
    trail_ws = old_inner[len(old_inner.rstrip()) :] or "\n\n"
    wrapped = wrap_head + lead_ws + child_body.strip() + trail_ws
  else:
    child_title, is_plain = _resolve_title_from_attrs(inc_attrs, child_meta, fallback_title="")
    if child_title:
      disp_title = f"{child_title} …{{Loading}}…" if dynamic_loading else child_title
      if is_plain or child_h1_level == "b[]":
        summary_html = disp_title
      else:
        summary_html = f"<h{child_h1_level}>{disp_title}</h{child_h1_level}>"
      classes = inc_attrs.get("class", "").split()
      open_attr = " open" if "collapsed" not in classes else ""
      wrapped = f"<details{open_attr}><summary>{summary_html}</summary>\n\n{child_body.strip()}\n</details>"
    else:
      wrapped = child_body.strip()

  if child_quote_level > 0:
    wrapped = _quote_markdown(wrapped.strip("\n"), child_quote_level)
  return f"{inc_blk.open_tag}\n{wrapped.strip()}\n</div>"


def _render_included_markdown(
  inc_meta,
  inc_content,
  attrs,
  url,
  target_fp,
  container_fp,
  h1_level,
  *,
  inherited_filters=(),
  strip_rel_url_shift=False,
  prefill_nested=False,
  hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
  visited_paths: frozenset[str] = frozenset(),
  dynamic_loading: bool = True,
) -> tuple[str, bool]:
  """Apply frontmatter, own filters, recursive inherited filters, optional nested prefill, headers, and URL relativization.

  Returns ``(rendered_markdown, suppress_wrapper)``.
  """
  rendered = _apply_md_frontmatter_options(inc_meta, inc_content, attrs, url)
  own_dp = attrs.get("detailspattern")
  own_dcp = attrs.get("detailcontentpattern")
  all_inherited = _parse_inherited_filters_attr(attrs.get("data-inherited-filters")) + list(inherited_filters)
  abs_target = os.path.abspath(str(target_fp))
  next_visited = visited_paths | {abs_target}

  def _make_child_resolver():
    def _resolve_child(inc_blk: JsIncludeBlock, inc_attrs: dict[str, str], flt_spec: dict[str, str]) -> str:
      child_url = inc_attrs.get("url", "")
      clean_child_url = child_url.split("#", 1)[0].split("?", 1)[0]
      child_fp = resolve_include_file_path(
        url=clean_child_url,
        hugo_base_dir=hugo_base_dir,
        current_file_path=str(target_fp),
      ) if clean_child_url else None
      if (
        not child_fp
        or not os.path.isfile(child_fp)
        or os.path.abspath(child_fp) in next_visited
      ):
        # Fallback to string-only filtering on prefilled snapshot if target file is missing/circular.
        return _filter_markdown_with_includes(
          inc_blk.raw,
          details_pattern=flt_spec.get("detailsPattern"),
          detail_content_pattern=flt_spec.get("detailContentPattern"),
          summary_prefix=flt_spec.get("summaryPrefix", ""),
          resolve_include_fn=None,
        )
      child_meta, child_content = MdFile(file_path=child_fp).read()
      child_h1 = _effective_h1_level(inc_attrs.get("newlevelforh1"), default_level=2)
      child_body, child_suppress = _render_included_markdown(
        child_meta,
        child_content,
        inc_attrs,
        child_url,
        child_fp,
        target_fp,
        child_h1,
        inherited_filters=[flt_spec],
        strip_rel_url_shift=False,
        prefill_nested=prefill_nested,
        hugo_base_dir=hugo_base_dir,
        visited_paths=next_visited,
        dynamic_loading=dynamic_loading,
      )
      return _wrap_child_include_block(
        inc_blk,
        inc_attrs,
        child_meta,
        child_body,
        child_h1,
        suppress_wrapper=child_suppress,
        flt_spec=flt_spec,
        dynamic_loading=dynamic_loading,
      )
    return _resolve_child

  child_resolver = _make_child_resolver()

  # 1. Apply this include's own detailsPattern / detailContentPattern first (before 2nd-order includes inside rejected <details>).
  if not _is_trivial_detail_filter(own_dp, own_dcp):
    rendered = _filter_markdown_with_includes(
      rendered,
      details_pattern=own_dp,
      detail_content_pattern=own_dcp,
      summary_prefix="",
      resolve_include_fn=child_resolver,
    )

  # 2. Apply inherited ancestor filters sequentially ON TOP of this include's own filtered output.
  own_title, _ = _resolve_title_from_attrs(attrs, inc_meta, fallback_title="")
  suppress_wrapper = False
  for flt in all_inherited:
    if not rendered.strip():
      suppress_wrapper = True
      break
    f_dp = flt.get("detailsPattern") or ".*"
    f_dcp = flt.get("detailContentPattern") or ".*"
    f_prefix = flt.get("summaryPrefix") or ""
    try:
      f_details_pat = _compile_optional_detail_pattern(f_dp, "detailsPattern")
      f_content_pat = _compile_optional_detail_pattern(f_dcp, "detailContentPattern")
    except ValueError:
      continue
    if f_details_pat is None and f_content_pat is None:
      continue
    f_use_path = bool(f_details_pat is not None and "/" in f_dp)
    own_path = (f"{f_prefix}/{own_title}" if own_title else f_prefix) if f_prefix else own_title
    title_matches = bool(
      not suppress_wrapper
      and own_title
      and (
        f_details_pat is None
        or f_details_pat.search(own_title)
        or (f_use_path and f_details_pat.search(own_path))
      )
    )
    content_matches = title_matches and (
      f_content_pat is None or bool(f_content_pat.search(_extract_detail_content_text(rendered)))
    )
    if title_matches and content_matches:
      continue
    next_prefix = own_path if (not suppress_wrapper and own_title) else f_prefix
    suppress_wrapper = True
    rendered = _filter_markdown_with_includes(
      rendered,
      details_pattern=f_dp,
      detail_content_pattern=f_dcp,
      summary_prefix=next_prefix,
      resolve_include_fn=child_resolver,
    )

  if not rendered.strip():
    return "", (suppress_wrapper or bool(all_inherited))

  if prefill_nested and "js_include" in rendered:
    rendered, _ = surgical_prefill_content(
      rendered,
      target_fp,
      hugo_base_dir=hugo_base_dir,
    )
  rendered = fix_headers(rendered, h1_level)
  if os.path.abspath(str(target_fp)) != os.path.abspath(str(container_fp)):
    rendered = _relativize_html_attrs(
      rendered,
      from_path=target_fp,
      to_path=str(container_fp),
      parent_h1_level=None if strip_rel_url_shift else h1_level,
    )
  return rendered, suppress_wrapper


def _prepare_included_content(
  inc_meta,
  inc_content,
  attrs,
  url,
  target_fp,
  container_fp,
  h1_level,
  strip_rel_url_shift=False,
  prefill_nested=False,
  hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
):
  """Apply JS-equivalent ``js_include`` transforms (frontmatter fields/details, recursive ``detailsPattern``/``detailContentPattern``, optional nested prefill, headers, relative URLs)."""
  rendered, _ = _render_included_markdown(
    inc_meta,
    inc_content,
    attrs,
    url,
    target_fp,
    container_fp,
    h1_level,
    strip_rel_url_shift=strip_rel_url_shift,
    prefill_nested=prefill_nested,
    hugo_base_dir=hugo_base_dir,
  )
  return rendered

def _parse_quote_level(raw_quote: str | None) -> int:
  raw = (raw_quote or "").strip()
  if not raw:
    return 0
  try:
    n = int(raw)
    return n if n > 0 else 0
  except ValueError:
    return 0


def _quote_markdown(text: str, quote_level: int) -> str:
  """Prefix every line of ``text`` with ``quote_level`` Markdown ``>`` blockquote markers."""
  if quote_level <= 0 or not text:
    return text
  prefix = ">" * quote_level
  lines = text.strip("\n").splitlines()
  return "\n".join(f"{prefix} {ln}" if ln else prefix for ln in lines)


def _strip_leading_blockquote(text: str, max_levels: int | None = None) -> tuple[str, int]:
  """Strip uniform leading ``>`` blockquote markers shared by all non-empty lines."""
  stripped = text.strip("\n")
  if not stripped:
    return text, 0
  lines = stripped.splitlines()
  levels = 0
  while max_levels is None or levels < max_levels:
    non_empty = [ln for ln in lines if ln.strip()]
    if not non_empty or not all(ln.lstrip().startswith(">") for ln in non_empty):
      break
    lines = [regex.sub(r"^\s*> ?", "", ln, count=1) if ln.strip() else "" for ln in lines]
    levels += 1
  if levels == 0:
    return text, 0
  return "\n".join(lines), levels


def prefill_include(inc, container_file_path, h1_level_offset=0, hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
                    dynamic_loading=True, hash_title=False):
  """Prefill a ``<div class="js_include">`` BeautifulSoup element to match runtime ``js_include`` behavior."""
  inc["unfilled"] = None
  souper.empty_tag(inc)

  attrs = _extract_bs_attrs(inc)
  url = attrs.get("url", "")
  clean_url = url.split("#", 1)[0].split("?", 1)[0]

  file_path = file_path_from_url(url=clean_url, hugo_base_dir=hugo_base_dir, current_file_path=container_file_path)
  if file_path is None:
    if clean_url.endswith(".md"):
      new_url = clean_url[:-3]
    elif clean_url.endswith(".md/"):
      new_url = clean_url[:-1]
    else:
      new_url = regex.sub("/$", "", clean_url) + ".md"

    # Neither of the below should appear in a valid url.
    new_url = new_url.replace("/content/", "/").replace("/static/", "/").replace("//", "/")

    file_path = file_path_from_url(url=new_url, hugo_base_dir=hugo_base_dir, current_file_path=container_file_path)
    if file_path is None:
      logging.warning(f"Could not fix: {url} in {container_file_path}")
      return
    else:
      logging.info(f"Corrected url to: {new_url} in {container_file_path}")
      url = new_url
      inc["url"] = url
  md_file = MdFile(file_path=file_path)
  (metadata, content) = md_file.read()
  metadata["_file_path"] = file_path
  if "newlevelforh1" not in attrs:
    logging.warning(f"No newlevelforh1 for {file_path} in {container_file_path}")
  h1_level = _effective_h1_level(attrs.get("newlevelforh1"), h1_level_offset=h1_level_offset, default_level=2)

  if file_path == container_file_path:
    logging.fatal(f"Circular include in {container_file_path}")
    return

  has_filters = (
    not _is_trivial_detail_filter(attrs.get("detailspattern"), attrs.get("detailcontentpattern"))
    or bool(_parse_inherited_filters_attr(attrs.get("data-inherited-filters")))
  )
  suppress_wrapper = False
  if has_filters:
    content, suppress_wrapper = _render_included_markdown(
      metadata,
      content,
      attrs,
      url,
      file_path,
      file_path,
      h1_level,
      strip_rel_url_shift=True,
      prefill_nested=False,
      hugo_base_dir=hugo_base_dir,
      dynamic_loading=dynamic_loading,
    )
    if suppress_wrapper and not content.strip():
      inc.decompose()
      return
    # Prefill any remaining nested includes inside matched <details> (e.g., Beta's child) relative to file_path.
    if "js_include" in content:
      content = transform_includes_with_soup(
        content=content,
        metadata=metadata,
        h1_level_offset=h1_level,
        transformer=prefill_include,
        dynamic_loading=dynamic_loading,
        hugo_base_dir=hugo_base_dir,
      )
    content = _relativize_html_attrs(content=content, from_path=file_path, to_path=container_file_path, parent_h1_level=None)
  else:
    content = _apply_md_frontmatter_options(metadata, content, attrs, url)
    content = fix_headers(content, h1_level)
    content = transform_includes_with_soup(content=content, metadata=metadata, h1_level_offset=h1_level, transformer=prefill_include, dynamic_loading=dynamic_loading, hugo_base_dir=hugo_base_dir)
    # TODO: Handle spreadsheets in includes
    content = _relativize_html_attrs(content=content, from_path=file_path, to_path=container_file_path, parent_h1_level=None)

  title, is_plain = _resolve_title_from_attrs(attrs, metadata, fallback_title="UNKNOWN_TITLE")
  if suppress_wrapper:
    title = ""
  if title == "UNKNOWN_TITLE":
    logging.warning(f"Could not get title for {file_path} in {container_file_path}")
  if title != "" and dynamic_loading:
    title += " …{Loading}…"

  title = title.strip()
  hash_title = hash_title or os.path.basename(container_file_path) == "full.md"
  classes = attrs.get("class", "").split()
  quote_level = _parse_quote_level(attrs.get("quote"))

  if title != "":
    if "collapsed" not in classes and hash_title:
      if h1_level != "b[]" and not is_plain:
        title = f"{'#' * h1_level} {title}"
      else:
        title = f"**{title}**"
      raw_block = f"{title}\n\n{content}"
    else:
      if is_plain or h1_level == "b[]":
        summary_html = title
      else:
        summary_html = f"<h{h1_level}>{title}</h{h1_level}>"
      open_attr = ' open=""' if "collapsed" not in classes else ""
      raw_block = f"<details{open_attr}><summary>{summary_html}</summary>\n\n{content}\n</details>"
  else:
    raw_block = content

  if quote_level > 0:
    raw_block = _quote_markdown(raw_block, quote_level)

  if title != "" and not ("collapsed" not in classes and hash_title) and quote_level == 0:
    details = BeautifulSoup(f"<body>{raw_block}</body>", 'html.parser').select_one("details")
  else:
    details = BeautifulSoup(raw_block, 'html.parser')

  # Guard against missing / invalid include content.
  if details is None:
    return
  # Skip empty tags to avoid bs4 insert/index issues.
  if getattr(details, "contents", None) == []:
    return
  if dynamic_loading:
    inc.append("\n\n")
    inc.append(details)
    inc.append("\n\n")
  else:
    inc.replace_with(details)

def prefill_includes(dir_path, file_name_filter=None, dry_run=False, *args, **kwargs):
  logging.info(f"Prefilling includes in {dir_path}")
  library.apply_function(fn=MdFile.transform, dir_path=dir_path, content_transformer=lambda x, metadata: transform_includes_with_soup(x, metadata, transformer=prefill_include, *args, **kwargs), file_name_filter=file_name_filter, dry_run=dry_run)


_HASH_LOADING_RE = regex.compile(
  r"^(\s*(#+)\s+[^\n]*?(?:\.\.\.|…)\{Loading\}(?:\.\.\.|…)\s*\n)(.*)$",
  regex.S,
)


def _has_balanced_details(text):
  """Return True iff every ``<details>``/``</details>`` inside ``text`` nests cleanly and closes back to depth 0."""
  return details_common.has_balanced_details(text)


def _extract_heading_from_summary(title_raw: str) -> tuple[str | None, str]:
  """If ``title_raw`` is wrapped in ``<hN>...</hN>``, return ``(str(N), inner_title)``."""
  m_h = regex.match(r"^\s*<h(\d+)\b[^>]*>(.*?)</h\1>\s*$", title_raw, flags=regex.S | regex.IGNORECASE)
  if m_h:
    return m_h.group(1), m_h.group(2)
  return None, title_raw


def _parse_single_outer_details(text: str):
  """Return the sole outer :class:`DetailBlock` if ``text`` is a single balanced ``<details>`` block."""
  blocks = details_common.parse_details(text, recursive=False, require_summary=True)
  if len(blocks) != 1:
    return None
  blk = blocks[0]
  if text[:blk.start].strip() or text[blk.end:].strip():
    return None
  if not details_common.has_balanced_details(blk.body_raw):
    return None
  return blk


def _match_loading_details_wrapper(text: str):
  """Return ``(block, h_lvl_str_or_none, inner_title)`` for a single ``{Loading}`` wrapper."""
  blk = _parse_single_outer_details(text)
  if blk is None:
    return None
  h_lvl, inner_title = _extract_heading_from_summary(blk.title_raw)
  if not regex.search(r"(?:\.\.\.|…)\{Loading\}(?:\.\.\.|…)", blk.title_raw):
    return None
  return blk, h_lvl, inner_title


def find_js_include_divs(content, skip_fenced_code: bool = True):
  """Return balanced ``(s_open, e_open, body_start, body_end, e_close, open_tag)`` tuples for all ``js_include`` divs."""
  return [
    (blk.start, blk.open_end, blk.body_start, blk.body_end, blk.end, blk.open_tag)
    for blk in parse_js_includes(content, recursive=True, skip_fenced_code=skip_fenced_code)
  ]


def surgical_prefill_content(
  content,
  container_file_path,
  *,
  url_filter=None,
  hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
  only_if_prefilled=False,
  only_if_empty=False,
  skip_fenced_code=True,
):
  """Refresh ``js_include`` prefills via exact string slicing without BeautifulSoup re-serialization.

  Preserves ``<div ...>`` attributes, ``<details ...><summary>...{Loading}...</summary>`` wrapper headers,
  and all surrounding Markdown/HTML byte-for-byte. When an outer ``js_include`` div is skipped by ``url_filter``,
  descends into its nested ``js_include`` children so matching inner includes still get refreshed.
  When ``only_if_empty=True``, skips non-empty outer ``js_include`` divs (and their children) so only
  unfilled top-level ``js_include`` containers are populated.

  Returns ``(updated_content, num_divs_updated)``.
  """
  if only_if_prefilled and only_if_empty:
    raise ValueError("Cannot specify both only_if_prefilled and only_if_empty")
  if "js_include" not in content:
    return content, 0

  all_divs = find_js_include_divs(content, skip_fenced_code=skip_fenced_code)
  target_divs = []
  covered = []
  for d in sorted(all_divs, key=lambda x: (x[0], -(x[4] - x[0]))):
    if any(a <= d[0] and d[4] <= b for a, b in covered):
      continue
    attrs = _extract_open_tag_attrs(d[5])
    url = attrs.get("url", "")
    if not url:
      continue
    if url_filter is not None:
      matched = url_filter(url) if callable(url_filter) else bool(regex.search(url_filter, url))
      if not matched:
        continue
    if only_if_empty and content[d[2] : d[3]].strip():
      covered.append((d[0], d[4]))
      continue
    clean_url = url.split("#", 1)[0].split("?", 1)[0]
    file_path = resolve_include_file_path(
      url=clean_url,
      hugo_base_dir=hugo_base_dir,
      current_file_path=container_file_path,
    )
    if not file_path or str(file_path) == str(container_file_path) or not os.path.isfile(file_path):
      continue
    if only_if_prefilled and not content[d[2] : d[3]].strip():
      continue
    target_divs.append((d, url, attrs, str(file_path)))
    covered.append((d[0], d[4]))

  edits = []
  for (d_start, open_end, b_start, b_end, _, open_tok), url, attrs, target_fp in target_divs:
    if "data-inherited-filters" in attrs:
      norm_attrs = _normalize_open_tag_inherited_filters(parse_open_tag_attrs(open_tok))
      norm_open_tok = format_open_tag(norm_attrs)
      if norm_open_tok != open_tok:
        edits.append((d_start, open_end, norm_open_tok))
    inc_meta, inc_content = MdFile(file_path=target_fp).read()
    cur_body = content[b_start:b_end]
    unquoted_body, stripped_levels = _strip_leading_blockquote(cur_body)
    body_for_match = unquoted_body if stripped_levels > 0 else cur_body
    loading_match = _match_loading_details_wrapper(body_for_match)
    m_hash = None if loading_match else _HASH_LOADING_RE.match(body_for_match)
    if loading_match:
      blk, h_lvl_str, _inner_title = loading_match
      old_inner = blk.body_raw
      wrap_tail = body_for_match[blk.close_start:]
      raw_nl = attrs.get("newlevelforh1") if attrs.get("newlevelforh1") is not None else h_lvl_str
      h1_level = _effective_h1_level(raw_nl, default_level=2)
      wrap_head = _set_summary_heading_level(body_for_match[:blk.body_start], h1_level)
      rendered = _prepare_included_content(
        inc_meta, inc_content, attrs, url, target_fp, container_file_path, h1_level, hugo_base_dir=hugo_base_dir
      )
      lead_ws = old_inner[: len(old_inner) - len(old_inner.lstrip())] or "\n\n"
      trail_ws = old_inner[len(old_inner.rstrip()) :] or "\n"
      new_body = wrap_head + lead_ws + rendered.strip() + trail_ws + wrap_tail
    elif m_hash:
      wrap_head, hashes, old_inner = m_hash.group(1), m_hash.group(2), m_hash.group(3)
      raw_nl = attrs.get("newlevelforh1") if attrs.get("newlevelforh1") is not None else len(hashes)
      h1_level = _effective_h1_level(raw_nl, default_level=2)
      if isinstance(h1_level, int) and h1_level != len(hashes):
        wrap_head = regex.sub(r"^(#+)(\s+)", ("#" * h1_level) + r"\2", wrap_head)
      elif h1_level == "b[]":
        wrap_head = regex.sub(r"^#+\s+(.+?)\s*$", r"**\1**\n", wrap_head)
      rendered = _prepare_included_content(
        inc_meta, inc_content, attrs, url, target_fp, container_file_path, h1_level, hugo_base_dir=hugo_base_dir
      )
      lead_ws = old_inner[: len(old_inner) - len(old_inner.lstrip())] or "\n"
      trail_ws = old_inner[len(old_inner.rstrip()) :] or "\n\n"
      new_body = wrap_head + lead_ws + rendered.strip() + trail_ws
    else:
      h1_level = _effective_h1_level(attrs.get("newlevelforh1"), default_level=2)
      rendered = _prepare_included_content(
        inc_meta, inc_content, attrs, url, target_fp, container_file_path, h1_level, hugo_base_dir=hugo_base_dir
      )
      new_body = "\n" + rendered.strip() + "\n"

    quote_level = _parse_quote_level(attrs.get("quote"))
    if quote_level > 0:
      quoted = _quote_markdown(new_body.strip("\n"), quote_level)
      new_body = "\n\n" + quoted + "\n\n" if quoted else "\n"
    elif stripped_levels > 0 and (loading_match or m_hash):
      new_body = "\n" + new_body.strip("\n") + "\n"

    if new_body != cur_body:
      edits.append((b_start, b_end, new_body))

  if not edits:
    return content, 0

  out = content
  for s, e, rep in sorted(edits, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, len(edits)


def surgical_prefill_includes(
  dir_path,
  *,
  url_filter=None,
  file_name_filter=None,
  hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
  only_if_prefilled=False,
  only_if_empty=False,
  dry_run=False,
):
  """Surgically refresh ``js_include`` prefills across ``dir_path`` while preserving ``{Loading}`` wrappers."""
  logging.info(f"Surgically prefilling includes in {dir_path}")
  library.apply_function(
    fn=MdFile.transform,
    dir_path=dir_path,
    content_transformer=lambda x, metadata: surgical_prefill_content(
      x,
      metadata["_file_path"],
      url_filter=url_filter,
      hugo_base_dir=hugo_base_dir,
      only_if_prefilled=only_if_prefilled,
      only_if_empty=only_if_empty,
    )[0],
    file_name_filter=file_name_filter,
    dry_run=dry_run,
  )


def surgical_prefill_transitive(
  dir_paths,
  changed_file_paths,
  *,
  hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
  exclude_path_substrings=(),
  skip_sources_with_empty_includes=True,
  only_if_prefilled=False,
  require_balanced_tags=True,
  max_passes=6,
  dry_run=False,
) -> set[str]:
  """Propagate edits from ``changed_file_paths`` through all transitive ``js_include`` containers in topological waves.

  :param dir_paths: A single directory path or sequence of root directories to scan for ``js_include`` container ``.md`` files.
  :param changed_file_paths: Iterable of modified source Markdown file paths whose changes should propagate upward.
  :param hugo_base_dir: Base parent directory of Hugo repositories (e.g. ``/home/vvasuki/gitland/vishvAsa``).
  :param exclude_path_substrings: Substrings of directory/file paths to skip completely (e.g. ``("shatapatha-brAhmaNam",)``).
  :param skip_sources_with_empty_includes: When ``True``, skip pulling from an intermediate file that still has empty ``js_include`` divs.
  :param require_balanced_tags: When ``True``, refuse any update that unbalances a previously balanced ``<details>`` or ``<div>`` count.
  :param max_passes: Maximum topological propagation waves.
  :param dry_run: When ``True``, compute the set of affected container files without writing to disk.
  :return: Set of container file paths updated across all waves.
  """
  if isinstance(dir_paths, (str, os.PathLike)):
    roots = [os.fspath(dir_paths)]
  else:
    roots = [os.fspath(p) for p in dir_paths]

  abs_url_cache: dict[str, str | None] = {}
  rev_deps: dict[str, set[str]] = {}

  def _resolve_abs(url: str, container_fp: str) -> str | None:
    if url.startswith("/"):
      if url in abs_url_cache:
        return abs_url_cache[url]
      tgt = resolve_include_file_path(url=url, hugo_base_dir=hugo_base_dir, current_file_path=container_fp)
      res = os.path.abspath(tgt) if tgt else None
      abs_url_cache[url] = res
      return res
    tgt = resolve_include_file_path(url=url, hugo_base_dir=hugo_base_dir, current_file_path=container_fp)
    return os.path.abspath(tgt) if tgt else None

  def _index_host_urls(fp: str, txt: str) -> None:
    for blk in parse_js_includes(txt, recursive=True, require_url=True):
      tgt_abs = _resolve_abs(blk.url, fp)
      if tgt_abs:
        rev_deps.setdefault(tgt_abs, set()).add(fp)

  seen_cands: set[str] = set()
  for root in roots:
    if not os.path.exists(root):
      continue
    for dirpath, dirnames, filenames in os.walk(root):
      dirnames[:] = [
        d for d in dirnames
        if d != ".git" and not (exclude_path_substrings and any(ex in d for ex in exclude_path_substrings))
      ]
      if exclude_path_substrings and any(ex in dirpath for ex in exclude_path_substrings):
        continue
      for fn in sorted(filenames):
        if not fn.endswith(".md"):
          continue
        fp = os.path.abspath(os.path.join(dirpath, fn))
        if fp in seen_cands:
          continue
        if exclude_path_substrings and any(ex in fp for ex in exclude_path_substrings):
          continue
        try:
          with open(fp, encoding="utf-8") as f:
            txt = f.read()
        except UnicodeDecodeError:
          logging.warning(f"Skipping non-UTF-8 file in surgical_prefill_transitive: {fp}")
          continue
        if "js_include" in txt:
          seen_cands.add(fp)
          _index_host_urls(fp, txt)

  unfilled_cache: dict[str, bool] = {}
  in_memory_texts: dict[str, str] = {}

  def _has_empty_nested_include(fp: str) -> bool:
    if fp in unfilled_cache:
      return unfilled_cache[fp]
    txt = in_memory_texts.get(fp)
    if txt is None:
      try:
        with open(fp, encoding="utf-8") as f:
          txt = f.read()
      except UnicodeDecodeError:
        logging.warning(f"Skipping non-UTF-8 include target in surgical_prefill_transitive: {fp}")
        unfilled_cache[fp] = False
        return False
    if "js_include" not in txt:
      unfilled_cache[fp] = False
      return False
    divs = find_js_include_divs(txt)
    res = any(not txt[bs:be].strip() for _, _, bs, be, _, _ in divs)
    unfilled_cache[fp] = res
    return res

  frontier: set[str] = {os.path.abspath(os.fspath(p)) for p in changed_file_paths if p}
  expanded_sources: set[str] = set()
  touched_files: set[str] = set()
  pass_num = 0

  while frontier and pass_num < max_passes:
    pass_num += 1
    expanded_sources.update(frontier)
    wave_candidates = sorted({fp for src in frontier for fp in rev_deps.get(src, ())})
    newly_changed: set[str] = set()
    for fp in wave_candidates:
      orig = in_memory_texts.get(fp)
      if orig is None:
        with open(fp, encoding="utf-8") as f:
          orig = f.read()

      def _url_match(url: str, _fp: str = fp, _front: set[str] = frontier) -> bool:
        tgt_abs = _resolve_abs(url, _fp)
        if not tgt_abs or tgt_abs not in _front:
          return False
        if skip_sources_with_empty_includes and _has_empty_nested_include(tgt_abs):
          return False
        return True

      updated, n_divs = surgical_prefill_content(
        orig,
        fp,
        url_filter=_url_match,
        hugo_base_dir=hugo_base_dir,
        only_if_prefilled=only_if_prefilled,
      )
      if n_divs > 0 and updated != orig:
        if require_balanced_tags:
          if has_balanced_tags(orig) and not has_balanced_tags(updated):
            logging.warning(f"Skipping unbalanced transitive prefill in {fp}")
            continue
        if dry_run:
          in_memory_texts[fp] = updated
        else:
          with open(fp, "w", encoding="utf-8") as f:
            f.write(updated)
        touched_files.add(fp)
        unfilled_cache.pop(fp, None)
        _index_host_urls(fp, updated)
        if fp not in expanded_sources:
          newly_changed.add(fp)
    frontier = newly_changed
  return touched_files

def include_to_details(inc, container_file_path, title, url_pattern=None, prefill=False, hugo_base_dir="/home/vvasuki/gitland/vishvAsa", *args, **kwargs):
  """To be used with transform_includes_with_soup: convert a prefilled include into a plain details block.

  The include div is dropped and the (already prefilled) details tag within it is retained, with its summary text replaced by `title`.
  Use this when the included content is to be inlined in the host file and the source file deleted, eg. a `vishvAsa-prastutiH` include becoming a `विश्वास-प्रस्तुतिः` details block.
  """
  url = inc.get("url", "")
  if url_pattern is not None and not regex.search(url_pattern, url):
    return
  if prefill:
    prefill_include(inc, container_file_path, hugo_base_dir=hugo_base_dir)
  details = inc.select_one("details")
  if details is None:
    # Titleless includes (eg. includetitle="false") are prefilled without a details wrapper; wrap their bare content.
    body = inc.decode_contents()
  else:
    summary = details.select_one("summary")
    if summary is None:
      logging.warning(f"No summary in details extracted from include {url} in {container_file_path}")
      return
    body = details.decode_contents()
    if summary_str := str(summary):
      if summary_str not in body:
        logging.warning(f"Could not separate summary from body for include {url} in {container_file_path}")
        return
      body = body.split(summary_str, 1)[1]
  body = body.strip()
  details_new = BeautifulSoup(f"<details open><summary>{title}</summary>\n\n{body}\n</details>", "html.parser").select_one("details")
  inc.replace_with(details_new)

def includes_to_details(dir_path, title, url_pattern, prefill=False, file_name_filter=None, *args, **kwargs):
  """Replace includes matching `url_pattern` with plain details blocks titled `title`.

  `prefill` refreshes the included content from its source file before converting; otherwise run prefill_includes first.
  """
  def content_transformer(content, metadata, *args, **kwargs):
    return transform_includes_with_soup(content=content, metadata=metadata, transformer=include_to_details, title=title, url_pattern=url_pattern, prefill=prefill, **kwargs)

  library.apply_function(fn=MdFile.transform, dir_path=dir_path, content_transformer=content_transformer, file_name_filter=file_name_filter, *args, **kwargs)

_MD_LINK_URL_RE = regex.compile(r"""\]\(([^)\s]+)\)""")


def _clean_loading_title(raw_title: str) -> str:
  cleaned = regex.sub(r"</?h\d+>", "", raw_title)
  cleaned = regex.sub(r"\s*(?:\.\.\.|…)\{Loading\}(?:\.\.\.|…)\s*", "", cleaned)
  return cleaned.strip()


def _extract_existing_wrapper(cur_body: str, max_quote_levels: int = 0):
  """Return ``(inner_body, summary_title, h1_level, is_open_or_none)`` from a prefilled ``js_include`` body."""
  unquoted_body, stripped_levels = _strip_leading_blockquote(cur_body)
  candidate = unquoted_body if stripped_levels > 0 else cur_body
  loading_match = _match_loading_details_wrapper(candidate)
  if loading_match:
    blk, h_lvl_str, _inner_title = loading_match
    summary_title = _clean_loading_title(blk.title)
    h1_level = int(h_lvl_str) if h_lvl_str else None
    is_open = "open" in _extract_open_tag_attrs(candidate[blk.start:blk.open_end])
    return blk.body_raw.strip(), summary_title, h1_level, is_open
  m_hash = _HASH_LOADING_RE.match(candidate)
  if m_hash:
    wrap_head, hashes, old_inner = m_hash.group(1), m_hash.group(2), m_hash.group(3)
    raw_title = regex.sub(r"^\s*#+\s*", "", wrap_head).strip()
    return old_inner.strip(), _clean_loading_title(raw_title), len(hashes), True
  if max_quote_levels > 0:
    stripped_body, n_stripped = _strip_leading_blockquote(cur_body, max_levels=max_quote_levels)
    if n_stripped > 0:
      return stripped_body.strip(), "", None, None
  return cur_body.strip(), "", None, None


def deinclude_content(
  content,
  container_file_path,
  *,
  url_filter=None,
  prefill=True,
  title=None,
  preserve_open_state=True,
  hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
  skip_fenced_code=True,
):
  """Inline matching ``js_include`` divs directly into ``content`` via balanced string slicing.

  Preserves surrounding Markdown, Hugo shortcodes, and unmatched ``js_include`` divs byte-for-byte.
  For each matched ``js_include`` div:

  - When ``prefill=True``, reads fresh content from the resolved included file (refreshing nested
    ``js_include`` blocks, adjusting heading levels, and fixing relative URLs). Otherwise extracts
    the already-prefilled body while stripping any outer ``{Loading}`` ``<details>`` or heading wrapper.
  - Strips the outer ``<div class="js_include" ...> ... </div>``, ``{Loading}`` markers, and
    ``<hN>...</hN>`` tags inside ``<summary>``.
  - Preserves open vs. collapsed state (``<details open>`` vs. ``<details>``) when
    ``preserve_open_state=True``; otherwise emits ``<details open>``.
  - ``title`` may be ``None`` (derive from ``title="..."`` attribute, cleaned summary, or included
    file frontmatter; titleless ``includetitle="false"`` includes inline bare content), a ``str``,
    or a callable ``title(url, open_tag, default_title) -> str | None``.

  Returns ``(updated_content, deincluded_file_paths)``.
  """
  if "js_include" not in content:
    return content, []

  all_divs = find_js_include_divs(content, skip_fenced_code=skip_fenced_code)
  target_divs = []
  covered = []
  for d in sorted(all_divs, key=lambda x: (x[0], -(x[4] - x[0]))):
    if any(a <= d[0] and d[4] <= b for a, b in covered):
      continue
    open_tok = d[5]
    attrs = _extract_open_tag_attrs(open_tok)
    url = attrs.get("url", "")
    if not url:
      continue
    if url_filter is not None:
      matched = url_filter(url) if callable(url_filter) else bool(regex.search(url_filter, url))
      if not matched:
        continue
    clean_url = url.split("#", 1)[0].split("?", 1)[0]
    file_path = resolve_include_file_path(
      url=clean_url,
      hugo_base_dir=hugo_base_dir,
      current_file_path=container_file_path,
    )
    if prefill and (not file_path or str(file_path) == str(container_file_path) or not os.path.isfile(file_path)):
      logging.warning(f"Skipping deinclude of unresolved/self url={url} in {container_file_path}")
      continue
    target_divs.append((d, url, attrs, str(file_path) if file_path else None))
    covered.append((d[0], d[4]))

  if not target_divs:
    return content, []

  edits = []
  deincluded_paths = []
  for (s_open, _, b_start, b_end, e_close, open_tok), url, attrs, target_fp in target_divs:
    cur_body = content[b_start:b_end]
    quote_level = _parse_quote_level(attrs.get("quote"))
    existing_inner, existing_summary, existing_h1, existing_open = _extract_existing_wrapper(
      cur_body, max_quote_levels=quote_level
    )

    has_class_attr = "class" in attrs
    classes = attrs.get("class", "").split()
    is_collapsed = "collapsed" in classes
    raw_nl = existing_h1 if existing_h1 is not None else attrs.get("newlevelforh1")
    h1_level = _effective_h1_level(raw_nl, default_level=2)

    inc_meta = {}
    if prefill:
      inc_meta, inc_content = MdFile(file_path=target_fp).read()
      rendered = _prepare_included_content(
        inc_meta,
        inc_content,
        attrs,
        url,
        target_fp,
        container_file_path,
        h1_level,
        prefill_nested=True,
        hugo_base_dir=hugo_base_dir,
      )
      inner_body = rendered.strip()
    else:
      inner_body = filter_details_by_pattern(
        existing_inner,
        attrs.get("detailspattern"),
        attrs.get("detailcontentpattern"),
      )

    default_title, _ = _resolve_title_from_attrs(attrs, inc_meta, fallback_title=existing_summary)

    if callable(title):
      final_title = title(url, open_tok, default_title) or ""
    elif title is not None:
      final_title = title
    else:
      final_title = default_title

    if final_title:
      if preserve_open_state:
        is_open = (not is_collapsed) if has_class_attr else (existing_open if existing_open is not None else True)
      else:
        is_open = True
      open_attr = " open" if is_open else ""
      sep = "\n" if inner_body.startswith("<details") else "\n\n"
      replacement = f"<details{open_attr}><summary>{final_title}</summary>{sep}{inner_body}\n</details>"
    else:
      replacement = inner_body
    if quote_level > 0:
      replacement = _quote_markdown(replacement, quote_level)

    edits.append((s_open, e_close, replacement))
    if target_fp:
      deincluded_paths.append(os.path.abspath(target_fp))

  out = content
  for s, e, rep in sorted(edits, key=lambda x: x[0], reverse=True):
    out = out[:s] + rep + out[e:]
  return out, deincluded_paths


def _find_referenced_paths(
  candidate_paths: set[str],
  reference_check_roots,
  in_memory_texts: dict[str, str],
  hugo_base_dir: str,
) -> set[str]:
  """Return subset of ``candidate_paths`` still referenced by files under ``reference_check_roots``."""
  if not candidate_paths or not reference_check_roots:
    return set()
  if isinstance(reference_check_roots, (str, os.PathLike)):
    roots = [os.fspath(reference_check_roots)]
  else:
    roots = [os.fspath(p) for p in reference_check_roots]

  skip_dir_names = {".git", "public", "resources", "node_modules"}
  # Build quick token list to avoid scanning unrelated files
  tokens = set()
  for p in candidate_paths:
    bn = os.path.basename(p)
    if bn == "_index.md":
      tokens.add(os.path.basename(os.path.dirname(p)))
    else:
      tokens.add(bn[:-3] if bn.endswith(".md") else bn)

  all_files: list[str] = []
  seen: set[str] = set()
  for root in roots:
    if os.path.isfile(root):
      ap = os.path.abspath(root)
      if ap not in seen:
        seen.add(ap)
        all_files.append(ap)
      continue
    if not os.path.exists(root):
      continue
    for dirpath, dirnames, filenames in os.walk(root):
      dirnames[:] = [d for d in dirnames if d not in skip_dir_names and not d.startswith("build_")]
      for fn in filenames:
        if not fn.endswith(".md"):
          continue
        ap = os.path.abspath(os.path.join(dirpath, fn))
        if ap not in seen:
          seen.add(ap)
          all_files.append(ap)

  def _url_stem(u: str) -> str:
    u_clean = u.split("#", 1)[0].split("?", 1)[0].rstrip("/")
    bn = os.path.basename(u_clean)
    return bn[:-3] if bn.endswith(".md") else bn

  def _refs_in_file(fp: str) -> set[str]:
    txt = in_memory_texts.get(fp)
    if txt is None:
      try:
        with open(fp, encoding="utf-8") as f:
          txt = f.read()
      except OSError:
        return set()
    has_inc = "js_include" in txt
    has_link = "](" in txt
    if not has_inc and not has_link:
      return set()
    hits = set()
    if has_inc:
      for _, _, _, _, _, open_tok in find_js_include_divs(txt):
        m_u = _ATTR_URL_RE.search(open_tok)
        if not m_u:
          continue
        u = m_u.group(1)
        if _url_stem(u) not in tokens:
          continue
        tgt = resolve_include_file_path(url=u, hugo_base_dir=hugo_base_dir, current_file_path=fp)
        if tgt:
          tgt_abs = os.path.abspath(tgt)
          if tgt_abs in candidate_paths:
            hits.add(tgt_abs)
    if has_link:
      for m_l in _MD_LINK_URL_RE.finditer(txt):
        u = m_l.group(1)
        if _url_stem(u) not in tokens:
          continue
        tgt = resolve_include_file_path(url=u, hugo_base_dir=hugo_base_dir, current_file_path=fp)
        if tgt:
          tgt_abs = os.path.abspath(tgt)
          if tgt_abs in candidate_paths:
            hits.add(tgt_abs)
    return hits

  retained: set[str] = set()
  # Check all non-candidate files first
  for fp in all_files:
    if fp in candidate_paths:
      continue
    retained.update(_refs_in_file(fp))

  # Fixed point: if a retained candidate file itself references another candidate, retain that too
  checked_retained: set[str] = set()
  while retained - checked_retained:
    batch = list(retained - checked_retained)
    for fp in batch:
      checked_retained.add(fp)
      retained.update(_refs_in_file(fp))

  return retained


def deinclude(
  dir_path,
  *,
  url_filter=None,
  file_name_filter=None,
  file_pattern="**/*.md",
  prefill=True,
  title=None,
  preserve_open_state=True,
  delete_included_files=True,
  reference_check_roots=None,
  require_balanced_tags=True,
  hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
  dry_run=False,
) -> dict[str, set[str]]:
  """Inline matching ``js_include`` divs across ``dir_path`` and optionally delete the included source files.

  When ``delete_included_files=True`` and ``reference_check_roots`` is provided (a path or sequence of root
  directories), any included file still referenced elsewhere under ``reference_check_roots`` is kept instead
  of deleted and reported under ``"retained_referenced_files"``.

  Returns ``{"updated_files": set[str], "deleted_files": set[str], "retained_referenced_files": set[str]}``.
  """
  logging.info(f"De-including in {dir_path} (dry_run={dry_run}, delete_included_files={delete_included_files})")
  md_files = library.get_md_files_from_path(
    dir_path=dir_path,
    file_pattern=file_pattern,
    file_name_filter=file_name_filter,
  )

  updated_files: set[str] = set()
  in_memory_texts: dict[str, str] = {}
  candidate_deletes: set[str] = set()

  for md_file in md_files:
    fp = os.path.abspath(md_file.file_path)
    with open(fp, encoding="utf-8") as f:
      orig = f.read()
    if "js_include" not in orig:
      continue
    updated, deincluded_paths = deinclude_content(
      orig,
      fp,
      url_filter=url_filter,
      prefill=prefill,
      title=title,
      preserve_open_state=preserve_open_state,
      hugo_base_dir=hugo_base_dir,
    )
    if updated == orig:
      continue
    if require_balanced_tags:
      if has_balanced_tags(orig) and not has_balanced_tags(updated):
        logging.warning(f"Skipping unbalanced deinclude in {fp}")
        continue
    in_memory_texts[fp] = updated
    updated_files.add(fp)
    candidate_deletes.update(deincluded_paths)
    if not dry_run:
      with open(fp, "w", encoding="utf-8") as f:
        f.write(updated)

  retained_referenced_files: set[str] = set()
  deleted_files: set[str] = set()
  if delete_included_files and candidate_deletes:
    if reference_check_roots is not None:
      retained_referenced_files = _find_referenced_paths(
        candidate_paths=candidate_deletes,
        reference_check_roots=reference_check_roots,
        in_memory_texts=in_memory_texts,
        hugo_base_dir=hugo_base_dir,
      )
    to_delete = sorted(p for p in (candidate_deletes - retained_referenced_files) if os.path.isfile(p))
    for p in to_delete:
      deleted_files.add(p)
      if not dry_run:
        os.remove(p)
    for p in sorted(retained_referenced_files):
      logging.warning(f"Retaining still-referenced included file: {p}")

  return {
    "updated_files": updated_files,
    "deleted_files": deleted_files,
    "retained_referenced_files": retained_referenced_files,
  }

def alt_include_adder(inc, current_file_path, source_dir, alt_dirs, hugo_base_dir="/home/vvasuki/gitland/vishvAsa"):
  """To be used with transform_include_lines.
  
  :param match: 
  :param source_dir: Eg. "vishvAsa-prastutiH"
  :param alt_dirs: Eg: ["commentary-1", "commentary-2"]
  :return: 
  """
  url = inc["url"]
  file_path = file_path_from_url(url=url, hugo_base_dir=hugo_base_dir, current_file_path=current_file_path)
  h1_level = inc["newlevelforh1"]
  h1_level = int(h1_level) + 1
  for x in alt_dirs:
    if x in ["mUlam"] and regex.fullmatch(".+vedAH_yajuH.+(Rk|ekAgni).+", file_path):
      continue
    new_include = make_alt_include(url=url, source_dir=source_dir, file_path=file_path, h1_level=h1_level, target_dir=x)
    inc.insert_after("\n\n", new_include, "\n\n")

def include_basename_fixer(inc, ref_dir):
  """To be used with transform_include_lines.
  
  :param match: 
  :param ref_dir: 
  :return: 
  """
  sub_path_to_reference = arrangement.get_sub_path_to_reference_map(ref_dir=ref_dir)
  url = inc["url"]
  sub_path_id = arrangement.get_sub_path_id(regex.sub(".+?/%s(/.+)" % os.path.basename(ref_dir), "\\1", url))
  base_url = regex.sub("(.+?/%s)/.+" % os.path.basename(ref_dir), "\\1", url)
  new_sub_path = regex.sub(".+?/%s(/.+)" % os.path.basename(ref_dir), "\\1", str(sub_path_to_reference[sub_path_id].file_path))
  new_url = os.path.abspath(base_url + new_sub_path)
  inc["url"] = new_url

def include_core_with_commentaries(dir_path, alt_dirs, file_pattern="**/*.md", source_dir="vishvAsa-prastutiH"):
  def include_fixer(inc, file_path, *args, **kwargs):
    return alt_include_adder(inc=inc, current_file_path=file_path, source_dir=source_dir, alt_dirs=alt_dirs)

  # library.apply_function(fn=MdFile.transform, dir_path=dir_path, file_pattern=file_pattern, content_transformer=lambda x, y: transform_includes_with_soup(x, y,transformer=old_include_remover))
  library.apply_function(fn=MdFile.transform, dir_path=dir_path, file_pattern=file_pattern, content_transformer=lambda x, y: transform_includes_with_soup(x, y,transformer=include_fixer))
  # library.apply_function(fn=MdFile.transform, dir_path=dir_path, file_pattern=file_pattern, content_transformer=lambda content, m: regex.sub("\n\n+", "\n\n", content), dry_run=False)
