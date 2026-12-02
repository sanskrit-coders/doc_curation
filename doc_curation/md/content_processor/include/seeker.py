import argparse
import dataclasses
import logging
import os
from collections.abc import Sequence
from urllib.parse import urljoin

import regex
from doc_curation.md.content_processor.details import common as details_common

_DIV_TAG_RE = details_common._DIV_TAG_RE
_DETAILS_TAG_RE = details_common._DETAIL_TAG_RE
_OPEN_DIV_RE = regex.compile(r"<div\b[^>]*>", regex.S | regex.IGNORECASE)
_TAG_BALANCE_RE = regex.compile(r"<(/?)(details|div)\b[^>]*>", regex.S | regex.IGNORECASE)
_ATTR_URL_RE = regex.compile(r"""\burl=["']([^"']+)["']""", regex.IGNORECASE)
_EXTERNAL_URL_RE = regex.compile(r"^(?:https?:|mailto:|javascript:|#)", regex.IGNORECASE)
_JS_INCLUDE_CLASS_RE = details_common._JS_INCLUDE_CLASS_RE
is_js_include_open_tag = details_common.is_js_include_open_tag
_OPEN_TAG_ATTR_RE = regex.compile(r"""([A-Za-z_:][A-Za-z0-9_.:-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?""")
_FENCED_CODE_RE = regex.compile(
  r"(?ms)^[ \t]*(?P<fence>\x60{3,}|~{3,})[^\n]*\r?\n.*?(?:^[ \t]*(?P=fence)(?:\x60|~)*[ \t]*(?:\r?\n|\Z)|\Z)"
)
_INLINE_CODE_RE = regex.compile(
  r"(?s)(?P<ticks>\x60+)(?![\x60])(?:(?!\r?\n[ \t]*\r?\n).)*?(?<![\x60])(?P=ticks)(?![\x60])"
)
_HTML_CODE_RE = regex.compile(r"(?is)<(pre|code)\b[^>]*>.*?</\1>")


def get_code_spans(content: str) -> list[tuple[int, int]]:
  """Return sorted disjoint ``(start, end)`` spans for fenced code blocks, inline code, and HTML code/pre tags."""
  if not content or ("`" not in content and "~" not in content and "<" not in content):
    return []
  spans: list[tuple[int, int]] = []
  if "`" in content or "~" in content:
    for m in _FENCED_CODE_RE.finditer(content):
      spans.append((m.start(), m.end()))
  if "<" in content:
    for m in _HTML_CODE_RE.finditer(content):
      spans.append((m.start(), m.end()))
  if "`" in content:
    for m in _INLINE_CODE_RE.finditer(content):
      spans.append((m.start(), m.end()))
  if not spans:
    return []
  spans.sort()
  merged: list[tuple[int, int]] = [spans[0]]
  for s, e in spans[1:]:
    last_s, last_e = merged[-1]
    if s <= last_e:
      merged[-1] = (last_s, max(last_e, e))
    else:
      merged.append((s, e))
  return merged


def parse_open_tag_attrs(open_tag: str) -> list[tuple[str, str | None, str]]:
  """Parse attributes of a ``<div ...>`` opening tag preserving case and quotes."""
  inner = open_tag.strip()
  if inner.startswith("<"):
    m_head = regex.match(r"^<\s*\w+\b", inner)
    if m_head:
      inner = inner[m_head.end():]
  if inner.endswith(">"):
    inner = inner[:-1].rstrip("/")
  inner = inner.strip()
  attrs: list[tuple[str, str | None, str]] = []
  for m in _OPEN_TAG_ATTR_RE.finditer(inner):
    key = m.group(1)
    if m.group(2) is not None:
      attrs.append((key, m.group(2), '"'))
    elif m.group(3) is not None:
      attrs.append((key, m.group(3), "'"))
    elif m.group(4) is not None:
      attrs.append((key, m.group(4), ""))
    else:
      attrs.append((key, None, ""))
  return attrs


def _pick_attr_quote(value: str, preferred: str = '"') -> str:
  q = preferred or '"'
  if q in value:
    alt = "'" if q == '"' else '"'
    if alt not in value:
      return alt
  return q


def format_open_tag(attrs: Sequence[tuple[str, str | None, str]]) -> str:
  """Serialize parsed attribute tuples back into an opening ``<div ...>`` tag."""
  parts = ["<div"]
  for key, val, quote in attrs:
    if val is None:
      parts.append(key)
    else:
      q = quote or _pick_attr_quote(val)
      parts.append(f"{key}={q}{val}{q}")
  return " ".join(parts) + ">"


def get_tag_attr(attrs_or_tag: Sequence[tuple[str, str | None, str]] | str, name: str) -> str | None:
  """Return attribute value (case-insensitive name) from parsed attributes or an opening tag."""
  attrs = parse_open_tag_attrs(attrs_or_tag) if isinstance(attrs_or_tag, str) else attrs_or_tag
  lname = name.lower()
  for key, val, _ in attrs:
    if key.lower() == lname:
      return val
  return None


def set_tag_attr(
  attrs: Sequence[tuple[str, str | None, str]],
  name: str,
  value: str | None,
) -> list[tuple[str, str | None, str]]:
  """Set or delete an attribute in parsed opening-tag tuples, preserving quote conventions."""
  lname = name.lower()
  found = False
  out: list[tuple[str, str | None, str]] = []
  for key, val, quote in attrs:
    if key.lower() == lname:
      found = True
      if value is not None:
        out.append((name if key.lower() in ("title", "includetitle", "class") else key, value, _pick_attr_quote(value, quote or '"')))
    else:
      out.append((key, val, quote))
  if found or value is None:
    return out
  inserted = False
  attr_quote = _pick_attr_quote(value)
  ordered: list[tuple[str, str | None, str]] = []
  for item in out:
    if not inserted and item[0].lower() in ("unfilled", "url"):
      ordered.append((name, value, attr_quote))
      inserted = True
    ordered.append(item)
  if not inserted:
    ordered.append((name, value, attr_quote))
  return ordered


def set_collapsed_class(
  attrs: Sequence[tuple[str, str | None, str]],
  collapsed: bool,
) -> list[tuple[str, str | None, str]]:
  """Add or remove the ``collapsed`` class token on parsed ``js_include`` tag attributes."""
  cls_val = get_tag_attr(attrs, "class") or "js_include"
  tokens = cls_val.split()
  if collapsed:
    if "collapsed" not in tokens:
      tokens.append("collapsed")
  else:
    tokens = [t for t in tokens if t != "collapsed"]
  return set_tag_attr(attrs, "class", " ".join(tokens))


def attrs_to_dict(open_tag: str) -> dict[str, str]:
  """Parse an HTML opening tag into a lowercase-keyed dict (valueless flags map to ``\"\"``)."""
  return {key.lower(): ("" if val is None else val) for key, val, _ in parse_open_tag_attrs(open_tag)}


def extract_include_url(open_tag_or_block: "str | JsIncludeBlock") -> str | None:
  """Return the ``url`` attribute from a ``<div class='js_include' ...>`` tag or :class:`JsIncludeBlock`."""
  if isinstance(open_tag_or_block, JsIncludeBlock):
    return open_tag_or_block.url or None
  return get_tag_attr(open_tag_or_block, "url")


@dataclasses.dataclass(frozen=True)
class JsIncludeBlock:
  """Parsed ``<div class="js_include" ...>...</div>`` block with balanced boundaries."""

  start: int
  open_end: int
  close_start: int
  end: int
  open_tag: str
  raw: str
  body_raw: str
  url: str
  title: str | None
  h1_level: str | None
  collapsed: bool
  depth: int = 0
  has_nested_includes: bool = False

  @property
  def body_start(self) -> int:
    return self.open_end

  @property
  def body_end(self) -> int:
    return self.close_start

  @property
  def body(self) -> str:
    return self.body_raw.strip()

  def attrs_dict(self) -> dict[str, str]:
    return attrs_to_dict(self.open_tag)

  def get_attr(self, name: str, default: str | None = None) -> str | None:
    val = get_tag_attr(self.open_tag, name)
    return default if val is None else val


def parse_js_includes(
  content: str,
  *,
  recursive: bool = True,
  url_pattern: str | None = None,
  title_pattern: str | None = None,
  require_url: bool = False,
  skip_fenced_code: bool = True,
) -> list[JsIncludeBlock]:
  """Return balanced :class:`JsIncludeBlock` items sorted by document offset.

  Properly handles multi-class ``js_include`` declarations (e.g.
  ``class="collapsed js_include"``), arbitrary attribute ordering, nested plain
  ``<div>`` containers, and nested ``js_include`` snapshots. Setting
  ``recursive=False`` keeps only outermost top-level ``js_include`` blocks.
  When ``skip_fenced_code=True``, ignore ``js_include`` tags inside code blocks.
  """
  if not content or "js_include" not in content.lower():
    return []

  url_rx = regex.compile(url_pattern) if isinstance(url_pattern, str) else url_pattern
  title_rx = regex.compile(title_pattern) if isinstance(title_pattern, str) else title_pattern

  code_spans = get_code_spans(content) if skip_fenced_code else []
  code_idx = 0
  n_code = len(code_spans)

  stack: list[list] = []
  js_depth = 0
  blocks: list[JsIncludeBlock] = []

  for match in _DIV_TAG_RE.finditer(content):
    pos = match.start()
    while code_idx < n_code and code_spans[code_idx][1] <= pos:
      code_idx += 1
    if code_idx < n_code and code_spans[code_idx][0] <= pos < code_spans[code_idx][1]:
      continue
    tok = match.group(0)
    if not tok.lower().startswith("</"):
      is_js = is_js_include_open_tag(tok)
      if is_js:
        if js_depth > 0:
          for frame in reversed(stack):
            if frame[3]:
              frame[5] = True
              break
        my_js_depth = js_depth
        js_depth += 1
      else:
        my_js_depth = js_depth
      stack.append([match.start(), match.end(), tok, is_js, my_js_depth, False])
    elif stack:
      s_open, e_open, open_tok, is_js, my_js_depth, has_nested = stack.pop()
      if is_js:
        js_depth -= 1
        if not recursive and my_js_depth > 0:
          continue
        parsed_attrs = parse_open_tag_attrs(open_tok)
        url = get_tag_attr(parsed_attrs, "url") or ""
        if require_url and not url:
          continue
        if url_rx is not None and not url_rx.search(url):
          continue
        title = get_tag_attr(parsed_attrs, "title")
        if title_rx is not None and not title_rx.search(title or ""):
          continue
        cls_tokens = (get_tag_attr(parsed_attrs, "class") or "").split()
        blocks.append(
          JsIncludeBlock(
            start=s_open,
            open_end=e_open,
            close_start=match.start(),
            end=match.end(),
            open_tag=open_tok,
            raw=content[s_open:match.end()],
            body_raw=content[e_open:match.start()],
            url=url,
            title=title,
            h1_level=get_tag_attr(parsed_attrs, "newlevelforh1"),
            collapsed=("collapsed" in cls_tokens),
            depth=my_js_depth,
            has_nested_includes=has_nested,
          )
        )

  blocks.sort(key=lambda b: b.start)
  return blocks


def get_js_include_spans(
  content: str,
  *,
  recursive: bool = False,
  url_pattern: str | None = None,
  title_pattern: str | None = None,
  skip_fenced_code: bool = True,
) -> list[tuple[int, int]]:
  """Return balanced ``(start, end)`` spans of ``js_include`` blocks."""
  return [
    (blk.start, blk.end)
    for blk in parse_js_includes(
      content,
      recursive=recursive,
      url_pattern=url_pattern,
      title_pattern=title_pattern,
      skip_fenced_code=skip_fenced_code,
    )
  ]


def innermost_js_include(pos: int, includes: Sequence[JsIncludeBlock]) -> JsIncludeBlock | None:
  """Return the innermost :class:`JsIncludeBlock` enclosing character position ``pos``."""
  best: JsIncludeBlock | None = None
  for blk in includes:
    if blk.start <= pos < blk.end:
      if best is None or blk.depth > best.depth or (blk.depth == best.depth and blk.start > best.start):
        best = blk
  return best


@dataclasses.dataclass(frozen=True)
class BrokenInclude:
  """A ``js_include`` directive whose ``url`` does not resolve to an existing file."""

  file_path: str
  line_number: int
  url: str
  reason: str = "missing_target"


@dataclasses.dataclass(frozen=True)
class TagBalanceIssue:
  """Unbalanced ``<details>`` or ``<div>`` tags in a Markdown file."""

  file_path: str
  details_delta: int
  div_delta: int
  underflow: bool = False


@dataclasses.dataclass(frozen=True)
class IncludeAuditReport:
  """Summary of broken ``js_include`` URLs and tag balance across scanned trees."""

  broken_includes: tuple[BrokenInclude, ...]
  unbalanced_files: tuple[TagBalanceIssue, ...]
  scanned_files: int


def _strip_url_query_fragment(url: str) -> str:
  return url.split("#", 1)[0].split("?", 1)[0]


def _is_ignored_include_url(url: str) -> bool:
  return not url or bool(_EXTERNAL_URL_RE.match(url.strip()))


def file_path_from_url(url, hugo_base_dir, current_file_path=None):
  """Resolve a local Hugo include ``url`` to a file path matching Hugo ``static/`` vs ``content/`` rules."""
  if _is_ignored_include_url(url):
    return None
  clean_url = _strip_url_query_fragment(url)
  file_path = None
  if clean_url.startswith("/"):
    parts = clean_url.lstrip("/").split("/", 1)
    if len(parts) < 2 or not parts[0] or not parts[1].strip("/"):
      return None
    site, raw_rel = parts[0], parts[1].rstrip("/")
    rel = os.path.normpath(raw_rel)
    if rel in (".", "") or rel.startswith(".."):
      return None
    if clean_url.endswith(".md"):
      file_path = os.path.join(hugo_base_dir, site, "static", rel)
    else:
      file_path = os.path.join(hugo_base_dir, site, "content", rel + ".md")
      if not os.path.isfile(file_path):
        file_path = os.path.join(hugo_base_dir, site, "content", rel, "_index.md")
  else:
    if current_file_path is None:
      return None
    # relative path: _index.md and raw static .md files resolve from their containing directory.
    if os.path.basename(current_file_path) == "_index.md" or ("/static/" in str(current_file_path) and str(current_file_path).endswith(".md")):
      file_path = urljoin(str(current_file_path), clean_url)
    else:
      file_path = urljoin(str(current_file_path) + "/", clean_url)
    if file_path.endswith(".md"):
      if "/content/" in file_path:
        file_path = file_path.replace("/content/", "/static/")
    else:
      file_path = regex.sub("(?<=[^/])/*(?=$)", ".md", file_path)
  if file_path is not None:
    file_path = os.path.normpath(regex.sub("//+", "/", file_path))
    if not os.path.isfile(file_path) and "/content/" in file_path:
      if os.path.isdir(file_path):
        idx_cand = os.path.join(file_path, "_index.md")
        if os.path.isfile(idx_cand):
          return idx_cand
      elif file_path.endswith(".md") and os.path.basename(str(current_file_path)) != "_index.md":
        idx_cand = regex.sub(r"\.md$", "/_index.md", file_path)
        if os.path.isfile(idx_cand):
          return idx_cand
    if os.path.isfile(file_path):
      return file_path
    return None


def resolve_hugo_include_file_path(url, hugo_base_dir, current_file_path=None):
  """Strictly resolve a ``js_include`` ``url`` using Hugo runtime rules (``.md`` -> ``static/``, else ``content/``)."""
  p = file_path_from_url(url=url, hugo_base_dir=hugo_base_dir, current_file_path=current_file_path)
  return str(p) if p and os.path.isfile(p) else None


def resolve_include_file_path(url, hugo_base_dir, current_file_path=None):
  """Resolve a ``js_include`` ``url`` to an existing Markdown file path (with permissive ``.md`` fallback)."""
  p = resolve_hugo_include_file_path(url=url, hugo_base_dir=hugo_base_dir, current_file_path=current_file_path)
  if p:
    return p
  clean_url = _strip_url_query_fragment(url)
  for cand in (
    clean_url,
    regex.sub("/$", "", clean_url) + "/_index.md",
    clean_url[:-3] if clean_url.endswith(".md") else (clean_url[:-1] if clean_url.endswith(".md/") else regex.sub("/$", "", clean_url) + ".md"),
  ):
    alt_url = cand.replace("/content/", "/").replace("/static/", "/").replace("//", "/")
    p2 = file_path_from_url(url=alt_url, hugo_base_dir=hugo_base_dir, current_file_path=current_file_path)
    if p2 and os.path.isfile(p2):
      return str(p2)
  return None


def diagnose_include_url(url, hugo_base_dir, current_file_path=None) -> str | None:
  """Return ``None`` if ``url`` resolves strictly for Hugo, else a machine-readable failure reason."""
  if _is_ignored_include_url(url):
    return None
  if resolve_hugo_include_file_path(url=url, hugo_base_dir=hugo_base_dir, current_file_path=current_file_path):
    return None
  clean_url = _strip_url_query_fragment(url)
  permissive = resolve_include_file_path(url=url, hugo_base_dir=hugo_base_dir, current_file_path=current_file_path)
  if permissive:
    if clean_url.endswith(".md") and "/content/" in permissive:
      return "dot_md_points_to_content"
    if not clean_url.endswith(".md") and "/static/" in permissive:
      return "non_md_points_to_static"
    if "/content/" in clean_url or "/static/" in clean_url:
      return "redundant_content_or_static_prefix"
  return "missing_target"


def check_tag_balance(content: str, file_path: str = "", *, skip_fenced_code: bool = True) -> TagBalanceIssue | None:
  """Return a :class:`TagBalanceIssue` when ``<details>`` or ``<div>`` tags are unbalanced."""
  det = 0
  div = 0
  underflow = False
  code_spans = get_code_spans(content) if skip_fenced_code else []
  code_idx = 0
  n_code = len(code_spans)
  for m in _TAG_BALANCE_RE.finditer(content):
    pos = m.start()
    while code_idx < n_code and code_spans[code_idx][1] <= pos:
      code_idx += 1
    if code_idx < n_code and code_spans[code_idx][0] <= pos < code_spans[code_idx][1]:
      continue
    is_close = m.group(1) == "/"
    if m.group(2).lower() == "details":
      det += -1 if is_close else 1
      if det < 0:
        underflow = True
    else:
      div += -1 if is_close else 1
      if div < 0:
        underflow = True
  if underflow or det != 0 or div != 0:
    return TagBalanceIssue(file_path=file_path, details_delta=det, div_delta=div, underflow=underflow)
  return None


def has_balanced_divs(content: str, *, skip_fenced_code: bool = True) -> bool:
  """Return True iff every ``<div>`` and ``</div>`` nests cleanly without underflow."""
  depth = 0
  code_spans = get_code_spans(content) if skip_fenced_code else []
  code_idx = 0
  n_code = len(code_spans)
  for m in _DIV_TAG_RE.finditer(content or ""):
    pos = m.start()
    while code_idx < n_code and code_spans[code_idx][1] <= pos:
      code_idx += 1
    if code_idx < n_code and code_spans[code_idx][0] <= pos < code_spans[code_idx][1]:
      continue
    if m.group(0).lower().startswith("</"):
      depth -= 1
      if depth < 0:
        return False
    else:
      depth += 1
  return depth == 0


def has_balanced_tags(content: str, *, skip_js_includes: bool = False, skip_fenced_code: bool = True) -> bool:
  """Return True iff ``<details>`` and ``<div>`` tags are balanced cleanly."""
  if not skip_js_includes:
    return check_tag_balance(content or "", skip_fenced_code=skip_fenced_code) is None
  return has_balanced_divs(content, skip_fenced_code=skip_fenced_code) and details_common.has_balanced_details(content, skip_js_includes=True)


def audit_includes_in_content(
  content: str,
  container_file_path: str,
  hugo_base_dir: str,
  *,
  url_prefix: str | None = None,
  strict: bool = True,
) -> list[BrokenInclude]:
  """Find all broken ``js_include`` URLs inside ``content``."""
  if "js_include" not in content:
    return []
  broken: list[BrokenInclude] = []
  resolver = resolve_hugo_include_file_path if strict else resolve_include_file_path
  for m in _OPEN_DIV_RE.finditer(content):
    tok = m.group(0)
    if not is_js_include_open_tag(tok):
      continue
    url = extract_include_url(tok)
    if not url:
      continue
    if _is_ignored_include_url(url):
      continue
    if url_prefix is not None and not url.startswith(url_prefix):
      continue
    if resolver(url=url, hugo_base_dir=hugo_base_dir, current_file_path=container_file_path) is None:
      line_no = content.count("\n", 0, m.start()) + 1
      reason = diagnose_include_url(url=url, hugo_base_dir=hugo_base_dir, current_file_path=container_file_path) or "missing_target"
      broken.append(BrokenInclude(file_path=container_file_path, line_number=line_no, url=url, reason=reason))
  return broken


def _iter_markdown_files(dir_paths, exclude_dir_names, exclude_dir_prefixes):
  if isinstance(dir_paths, (str, os.PathLike)):
    roots = [os.fspath(dir_paths)]
  else:
    roots = [os.fspath(p) for p in dir_paths]
  seen: set[str] = set()
  for root in roots:
    if os.path.isfile(root):
      ap = os.path.abspath(root)
      if ap not in seen:
        seen.add(ap)
        yield ap
      continue
    if not os.path.exists(root):
      continue
    for dirpath, dirnames, filenames in os.walk(root):
      dirnames[:] = sorted(
        d for d in dirnames
        if d not in exclude_dir_names and not any(d.startswith(pfx) for pfx in exclude_dir_prefixes)
      )
      for fn in sorted(filenames):
        if not fn.endswith(".md"):
          continue
        ap = os.path.abspath(os.path.join(dirpath, fn))
        # Guard against rare directories named ``*.md``.
        if ap in seen or not os.path.isfile(ap):
          continue
        seen.add(ap)
        yield ap


def audit_includes(
  dir_paths,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  *,
  url_prefix: str | None = None,
  strict: bool = True,
  check_tags: bool = True,
  exclude_dir_names=(".git", "public", "themes", "resources", "node_modules"),
  exclude_dir_prefixes=("build_",),
) -> IncludeAuditReport:
  """Audit ``js_include`` URLs and optional ``<details>``/``<div>`` tag balance across ``dir_paths``."""
  broken: list[BrokenInclude] = []
  unbalanced: list[TagBalanceIssue] = []
  scanned = 0
  exclude_names_set = set(exclude_dir_names)
  for fp in _iter_markdown_files(dir_paths, exclude_names_set, exclude_dir_prefixes):
    scanned += 1
    try:
      with open(fp, encoding="utf-8") as f:
        text = f.read()
    except UnicodeDecodeError:
      logging.warning(f"Skipping non-UTF-8 file in audit_includes: {fp}")
      continue
    broken.extend(
      audit_includes_in_content(
        text,
        fp,
        hugo_base_dir,
        url_prefix=url_prefix,
        strict=strict,
      )
    )
    if check_tags:
      issue = check_tag_balance(text, file_path=fp)
      if issue is not None:
        unbalanced.append(issue)
  return IncludeAuditReport(
    broken_includes=tuple(broken),
    unbalanced_files=tuple(unbalanced),
    scanned_files=scanned,
  )


def main(argv=None) -> int:
  parser = argparse.ArgumentParser(description="Audit Hugo js_include URLs and <details>/<div> balance.")
  parser.add_argument("paths", nargs="+", help="Root directories or Markdown files to scan.")
  parser.add_argument("--hugo-base-dir", default="/home/vvasuki/gitland/vishvAsa", help="Parent directory of Hugo site repos.")
  parser.add_argument("--url-prefix", default=None, help="Optional URL prefix filter (e.g. /vedAH).")
  parser.add_argument("--permissive", action="store_true", help="Allow legacy .md/non-.md cross-tree fallback.")
  parser.add_argument("--no-tag-check", action="store_true", help="Skip <details>/<div> balance check.")
  args = parser.parse_args(argv)
  report = audit_includes(
    args.paths,
    hugo_base_dir=args.hugo_base_dir,
    url_prefix=args.url_prefix,
    strict=not args.permissive,
    check_tags=not args.no_tag_check,
  )
  print(f"Scanned {report.scanned_files} Markdown files.")
  print(f"Broken includes: {len(report.broken_includes)}")
  for item in report.broken_includes:
    print(f"  [{item.reason}] {item.file_path}:{item.line_number} -> {item.url}")
  if not args.no_tag_check:
    print(f"Unbalanced files: {len(report.unbalanced_files)}")
    for item in report.unbalanced_files:
      print(f"  details_delta={item.details_delta}, div_delta={item.div_delta}, underflow={item.underflow}: {item.file_path}")
  return 1 if report.broken_includes else 0


if __name__ == "__main__":
  raise SystemExit(main())
