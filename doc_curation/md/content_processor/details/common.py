import dataclasses
import logging

import regex
from doc_curation.utils import patterns
from indic_transliteration import sanscript


@dataclasses.dataclass(frozen=True)
class DetailBlock:
  """Parsed ``<details>`` element with exact character offsets in its source text."""

  start: int
  end: int
  attrs: str
  title: str
  body: str
  body_start: int
  close_start: int
  raw: str
  title_raw: str = ""
  body_raw: str = ""
  open_end: int = 0
  depth: int = 0
  has_children: bool = False
  has_summary: bool = True


def _remap_source_matches(source_map, dest_matches):
  if len(dest_matches) != len(source_map):
    logging.info(f"Skipping re-indexing. Lengths do not match. {len(dest_matches)} != {len(source_map)}")
    return source_map

  source_match_map_new = {}
  successful_mappings = 0

  # Pair the destination matches directly with the source map's VALUES
  # This still assumes order, but makes it much more explicit.
  source_values = source_map.values()
  for dest_match, source_value in zip(dest_matches, source_values):
    index_str = sanscript.transliterate(dest_match.group(1), _to=sanscript.IAST)

    if not index_str.isnumeric():
      logging.warning("Could not get numeric index for: %s. Skipping this entry.", dest_match.group())
      continue  # Skip this specific entry, but don't discard the whole operation

    index = int(index_str)

    # Check for potential duplicate keys in the destination text
    if index in source_match_map_new:
      logging.warning("Duplicate index %d found in destination matches. Overwriting previous value.", index)

    source_match_map_new[index] = source_value
    successful_mappings += 1

  # A more intelligent final check
  if successful_mappings != len(source_map):
    logging.error("Re-indexing failed. The original map will be used.")
    return source_map

  logging.info("Successfully re-indexed %d out of %d entries.", successful_mappings, len(source_map))
  return source_match_map_new

def _denumerify(title):
  title = regex.sub(patterns.ALL_DIGITS, "", title)
  title = regex.sub("[ -]*$", "", title)
  return title

def _get_number(title):
  matches = regex.findall(f"{patterns.ALL_DIGITS}+", title)
  if len(matches) > 0:
    return matches[-1]
  else:
    return None

def _normalize_spaces(content):
  content = regex.sub(r"(?<=\n)(<\w+)", r"\n\n\1", content)
  content = regex.sub(r"\n *\n *\s+", "\n\n", content)
  return content


_DETAIL_TAG_RE = regex.compile(r"</details\s*>|<details\b([^>]*)>", flags=regex.IGNORECASE)
_DIV_TAG_RE = regex.compile(r"<div\b[^>]*>|</div>", flags=regex.IGNORECASE)
_JS_INCLUDE_CLASS_RE = regex.compile(
  r"""\bclass=(?:"[^"]*\bjs_include\b[^"]*"|'[^']*\bjs_include\b[^']*'|js_include\b)""",
  flags=regex.IGNORECASE,
)
_SUMMARY_RE = regex.compile(r"<summary\b[^>]*>(.*?)</summary\s*>", flags=regex.DOTALL | regex.IGNORECASE)
_OPEN_DETAIL_TAG_RE = regex.compile(r"<details\b", flags=regex.IGNORECASE)


def is_js_include_open_tag(open_tag: str) -> bool:
  """Return True iff ``open_tag`` is an opening ``<div ...>`` tag with class ``js_include``."""
  stripped = (open_tag or "").lstrip()
  return stripped[:4].lower() == "<div" and bool(_JS_INCLUDE_CLASS_RE.search(stripped))


def _find_own_summary(content, open_end, close_start):
  """Return this block's own ``<summary>`` match before any nested ``<details>``."""
  summary_match = _SUMMARY_RE.search(content, open_end, close_start)
  if summary_match is None:
    return None
  if _OPEN_DETAIL_TAG_RE.search(content, open_end, summary_match.start()):
    return None
  return summary_match


def _iter_balanced_detail_nodes(content, skip_js_includes=False):
  """Return sorted ``(start, open_end, close_start, end, attrs, depth, has_children)`` nodes."""
  if not content:
    return []
  inc_spans = get_js_include_spans(content) if skip_js_includes else []
  inc_idx = 0
  n_inc = len(inc_spans)
  stack = []
  nodes = []
  for match in _DETAIL_TAG_RE.finditer(content):
    pos = match.start()
    while inc_idx < n_inc and inc_spans[inc_idx][1] <= pos:
      inc_idx += 1
    if inc_idx < n_inc and inc_spans[inc_idx][0] <= pos < inc_spans[inc_idx][1]:
      continue
    if match.group().lower().startswith("</"):
      if stack:
        start, open_end, attrs, has_children = stack.pop()
        nodes.append((start, open_end, pos, match.end(), attrs, len(stack), has_children))
    else:
      if stack:
        stack[-1][3] = True
      attrs = (match.group(1) or "").strip()
      stack.append([pos, match.end(), attrs, False])
  nodes.sort(key=lambda item: item[0])
  return nodes


def _scan_detail_tag_balance(content, skip_js_includes=False):
  """Return ``(open_count, close_count, cleanly_nested)`` for ``<details>`` / ``</details>`` tags."""
  if not content:
    return 0, 0, True
  inc_spans = get_js_include_spans(content) if skip_js_includes else []
  inc_idx = 0
  n_inc = len(inc_spans)
  opens = 0
  closes = 0
  depth = 0
  underflow = False
  for match in _DETAIL_TAG_RE.finditer(content):
    pos = match.start()
    while inc_idx < n_inc and inc_spans[inc_idx][1] <= pos:
      inc_idx += 1
    if inc_idx < n_inc and inc_spans[inc_idx][0] <= pos < inc_spans[inc_idx][1]:
      continue
    if match.group().lower().startswith("</"):
      closes += 1
      depth -= 1
      if depth < 0:
        underflow = True
    else:
      opens += 1
      depth += 1
  return opens, closes, (not underflow and depth == 0)


def count_details_tags(content, skip_js_includes=False):
  """Return ``(open_count, close_count)`` for ``<details>`` / ``</details>`` tags."""
  opens, closes, _clean = _scan_detail_tag_balance(content, skip_js_includes=skip_js_includes)
  return opens, closes


def has_balanced_details(content, skip_js_includes=False):
  """Return True iff every ``<details>``/``</details>`` nests cleanly with no underflow."""
  _opens, _closes, clean = _scan_detail_tag_balance(content, skip_js_includes=skip_js_includes)
  return clean


def check_details_balanced(content, label="content", skip_js_includes=False):
  """Warn and return False if ``<details>`` and ``</details>`` counts do not match."""
  opens, closes = count_details_tags(content, skip_js_includes=skip_js_includes)
  if opens != closes:
    logging.warning(
      "Details tag imbalance in %s: <details>=%d, </details>=%d",
      label, opens, closes,
    )
    return False
  return True


def get_js_include_spans(content):
  """Return balanced ``(start, end)`` spans of top-level ``<div ...js_include...>`` blocks."""
  spans = []
  depth = 0
  start = None
  for match in _DIV_TAG_RE.finditer(content or ""):
    tok = match.group()
    if tok.lower().startswith("</"):
      if depth > 0:
        depth -= 1
        if depth == 0 and start is not None:
          spans.append((start, match.end()))
          start = None
    else:
      if depth == 0:
        if _JS_INCLUDE_CLASS_RE.search(tok):
          start = match.start()
          depth = 1
      else:
        depth += 1
  return spans


def get_top_level_detail_spans(content, skip_js_includes=False):
  """Return ``(start, end)`` spans of top-level ``<details>...</details>`` blocks.

  When ``skip_js_includes=True``, any ``<details>`` tags inside balanced
  ``<div class="js_include"...>...</div>`` blocks are ignored so host-file
  transforms never reach into prefilled include snapshots.
  """
  return [(s, e) for s, _oe, _cs, e, _a, depth, _hc in _iter_balanced_detail_nodes(
    content, skip_js_includes=skip_js_includes
  ) if depth == 0]


def parse_details(
  content,
  *,
  title_pattern=None,
  skip_js_includes=False,
  recursive=False,
  leaves_only=False,
  require_summary=True,
):
  """Return balanced :class:`DetailBlock` objects for ``<details>`` blocks in ``content``."""
  if not content:
    return []
  blocks = []
  for start, open_end, close_start, end, attrs, depth, has_children in _iter_balanced_detail_nodes(
    content, skip_js_includes=skip_js_includes
  ):
    if leaves_only:
      if has_children:
        continue
    elif not recursive and depth != 0:
      continue
    summary_match = _find_own_summary(content, open_end, close_start)
    if summary_match is None:
      if require_summary:
        continue
      title_raw = ""
      title = ""
      body_start = open_end
    else:
      title_raw = summary_match.group(1) or ""
      title = title_raw.strip()
      body_start = summary_match.end()
    if title_pattern is not None and not regex.fullmatch(title_pattern, title):
      continue
    body_raw = content[body_start:close_start]
    blocks.append(
      DetailBlock(
        start=start,
        end=end,
        attrs=attrs,
        title=title,
        body=body_raw.strip(),
        body_start=body_start,
        close_start=close_start,
        raw=content[start:end],
        title_raw=title_raw,
        body_raw=body_raw,
        open_end=open_end,
        depth=depth,
        has_children=has_children,
        has_summary=(summary_match is not None),
      )
    )
  return blocks


def parse_top_level_details(content, skip_js_includes=False):
  """Return ``[(start, end, title, body)]`` for top-level ``<details>`` blocks."""
  return [
    (b.start, b.end, b.title, b.body)
    for b in parse_details(content, skip_js_includes=skip_js_includes, require_summary=True)
  ]


def split_details_and_gaps(content, *, skip_js_includes=False, require_summary=False):
  """Split ``content`` into alternating ``(DetailBlock | None, slice_text)`` segments."""
  if not content:
    return []
  blocks = parse_details(
    content,
    skip_js_includes=skip_js_includes,
    recursive=False,
    require_summary=require_summary,
  )
  segments = []
  pos = 0
  for block in blocks:
    if block.start > pos:
      segments.append((None, content[pos:block.start]))
    segments.append((block, block.raw))
    pos = block.end
  if pos < len(content):
    segments.append((None, content[pos:]))
  return segments


def replace_detail_blocks(
  content,
  replacer,
  *,
  title_pattern=None,
  skip_js_includes=True,
  recursive=False,
  require_summary=False,
):
  """Replace balanced ``<details>`` blocks matching ``title_pattern`` via ``replacer(block)``."""
  if not content:
    return content
  blocks = parse_details(
    content,
    skip_js_includes=skip_js_includes,
    recursive=False,
    require_summary=False,
  )
  if not blocks:
    return content

  out = []
  pos = 0
  for block in blocks:
    out.append(content[pos:block.start])
    cur_block = block
    if recursive and block.has_children:
      new_body_raw = replace_detail_blocks(
        block.body_raw,
        replacer,
        title_pattern=title_pattern,
        skip_js_includes=skip_js_includes,
        recursive=True,
        require_summary=require_summary,
      )
      if new_body_raw != block.body_raw:
        prefix = content[block.start:block.body_start]
        close_tag = content[block.close_start:block.end]
        new_raw = f"{prefix}{new_body_raw}{close_tag}"
        cur_block = dataclasses.replace(
          block,
          end=block.start + len(new_raw),
          body=new_body_raw.strip(),
          body_raw=new_body_raw,
          close_start=block.body_start + len(new_body_raw),
          raw=new_raw,
        )

    matches_summary = (not require_summary) or cur_block.has_summary
    matches_title = title_pattern is None or (cur_block.has_summary and bool(regex.fullmatch(title_pattern, cur_block.title)))
    if matches_summary and matches_title:
      out.append(replacer(cur_block))
    else:
      out.append(cur_block.raw)
    pos = block.end
  out.append(content[pos:])
  return "".join(out)


def remove_details(
  content,
  title_pattern=None,
  *,
  skip_js_includes=True,
  recursive=False,
  clean_newlines=True,
):
  """Remove balanced ``<details>`` blocks (all if ``title_pattern`` is None, else matching)."""
  updated = replace_detail_blocks(
    content,
    lambda _block: "",
    title_pattern=title_pattern,
    skip_js_includes=skip_js_includes,
    recursive=recursive,
    require_summary=(title_pattern is not None),
  )
  if clean_newlines and updated != content:
    updated = regex.sub(r"\n{3,}", "\n\n", updated).strip()
  return updated


def _get_disjoint_protected_spans(content, skip_details=True, skip_js_includes=True):
  """Return sorted non-overlapping ``(start, end)`` spans to leave untouched."""
  spans = []
  if skip_js_includes:
    spans.extend(get_js_include_spans(content))
  if skip_details:
    spans.extend(get_top_level_detail_spans(content, skip_js_includes=skip_js_includes))
  spans.sort()
  disjoint = []
  for start, end in spans:
    if disjoint and start < disjoint[-1][1]:
      continue
    disjoint.append((start, end))
  return disjoint


def transform_outside_spans(content, gap_transformer, skip_details=True, skip_js_includes=True):
  """Apply ``gap_transformer`` only to slices outside protected ``<details>`` / ``js_include`` spans."""
  protected = _get_disjoint_protected_spans(
    content,
    skip_details=skip_details,
    skip_js_includes=skip_js_includes,
  )
  if not protected:
    return gap_transformer(content)
  parts = []
  pos = 0
  for start, end in protected:
    if start > pos:
      parts.append(gap_transformer(content[pos:start]))
    parts.append(content[start:end])
    pos = end
  if pos < len(content):
    parts.append(gap_transformer(content[pos:]))
  return "".join(parts)


def transform_top_level_details(
  content,
  *,
  body_transformer=None,
  title_transformer=None,
  title_pattern=None,
  skip_js_includes=True,
  recursive=False,
):
  """Transform top-level (and optionally nested) ``<details>`` blocks without regex slicing.

  Uses balanced span parsing via :func:`parse_details`, preserves surrounding
  Markdown and ``js_include`` wrappers byte-for-byte, and never descends parent transforms
  into child ``<details>`` or nested ``js_include`` blocks.
  """
  blocks = parse_details(
    content,
    skip_js_includes=skip_js_includes,
    recursive=False,
    require_summary=False,
  )
  if not blocks:
    return content

  out = []
  pos = 0
  for block in blocks:
    out.append(content[pos:block.start])
    if not block.has_summary:
      if recursive and block.has_children:
        new_body_raw = transform_top_level_details(
          block.body_raw,
          body_transformer=body_transformer,
          title_transformer=title_transformer,
          title_pattern=title_pattern,
          skip_js_includes=skip_js_includes,
          recursive=True,
        )
        if new_body_raw != block.body_raw:
          out.append(
            f"{content[block.start:block.body_start]}{new_body_raw}{content[block.close_start:block.end]}"
          )
        else:
          out.append(block.raw)
      else:
        out.append(block.raw)
      pos = block.end
      continue

    matches_title = title_pattern is None or bool(regex.fullmatch(title_pattern, block.title))
    inner = block.body_raw
    new_inner = inner
    if recursive and block.has_children:
      new_inner = transform_top_level_details(
        new_inner,
        body_transformer=body_transformer,
        title_transformer=title_transformer,
        title_pattern=title_pattern,
        skip_js_includes=skip_js_includes,
        recursive=True,
      )

    header = content[block.start:block.body_start]
    new_header = header
    if matches_title and title_transformer is not None:
      orig_title = block.title_raw
      transformed_title = title_transformer(block.title)
      lead_t = orig_title[:len(orig_title) - len(orig_title.lstrip())]
      trail_t = orig_title[len(orig_title.rstrip()):]
      new_title = f"{lead_t}{transformed_title}{trail_t}"
      sm = _SUMMARY_RE.search(content, block.open_end, block.body_start)
      prefix_to_summary = content[block.start:sm.start()] if sm else content[block.start:block.open_end]
      new_header = f"{prefix_to_summary}<summary>{new_title}</summary>"

    if matches_title and body_transformer is not None:
      lead_b = new_inner[:len(new_inner) - len(new_inner.lstrip())]
      trail_b = new_inner[len(new_inner.rstrip()):]
      core = new_inner[len(lead_b):len(new_inner) - len(trail_b)] if trail_b else new_inner[len(lead_b):]
      if core:
        new_core = transform_outside_spans(
          core,
          body_transformer,
          skip_details=True,
          skip_js_includes=skip_js_includes,
        )
        new_inner = f"{lead_b or chr(10)*2}{new_core}{trail_b or chr(10)}"

    if new_header == header and new_inner == inner:
      out.append(block.raw)
    else:
      out.append(f"{new_header}{new_inner}{content[block.close_start:block.end]}")
    pos = block.end

  out.append(content[pos:])
  return "".join(out)


def normalize_details_spacing(content: str) -> str:
  """Ensure line/blank-line spacing around ``<details>`` and ``</details>`` tags."""
  content = regex.sub(r"([^\n])[ \t]*(</details>)", r"\1\n\2", content)
  content = regex.sub(r"([^\n])\n(<details\b)", r"\1\n\n\2", content)
  content = regex.sub(r"(</details>)\n([^\n])", r"\1\n\n\2", content)
  return content


@dataclasses.dataclass(frozen=True)
class DetailTitleCapture:
  """Captured leaf ``DetailBlock`` and ``group(1)`` title key for uniform interleaving."""

  block: DetailBlock
  key: str

  @property
  def start(self) -> int:
    return self.block.start

  @property
  def end(self) -> int:
    return self.block.end

  def group(self, idx: int = 0) -> str:
    if idx == 1:
      return self.key
    return self.block.raw


def find_detail_captures_by_title_id(
  content: str,
  title_id_pattern: str,
  *,
  skip_js_includes: bool = False,
) -> list[DetailTitleCapture]:
  """Find leaf ``<details>`` blocks whose ``<summary>`` matches ``title_id_pattern`` with one capture group."""
  pat = regex.compile(title_id_pattern)
  captures: list[DetailTitleCapture] = []
  for blk in parse_details(
    content,
    skip_js_includes=skip_js_includes,
    leaves_only=True,
    require_summary=True,
  ):
    m = pat.fullmatch(blk.title)
    if m is not None:
      captures.append(DetailTitleCapture(block=blk, key=m.group(1)))
  return captures


def get_detail_int_map(
  content: str,
  title_id_pattern: str,
  *,
  use_ordinal: bool = False,
  skip_js_includes: bool = False,
) -> dict[int, DetailTitleCapture]:
  """Map integer ID (or 1-based ordinal) extracted from detail titles to ``DetailTitleCapture``."""
  matches = find_detail_captures_by_title_id(
    content, title_id_pattern, skip_js_includes=skip_js_includes
  )
  int_map: dict[int, DetailTitleCapture] = {}
  for ordinal, match in enumerate(matches, 1):
    if use_ordinal:
      int_map[ordinal] = match
    else:
      id_str = sanscript.transliterate(match.key, _to=sanscript.IAST)
      if not id_str.isnumeric():
        logging.warning("Skipping non-numeric detail ID: %s", match.block.title)
        continue
      int_map[int(id_str)] = match
  return int_map
