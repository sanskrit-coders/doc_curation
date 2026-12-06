"""Convert Markdown pipe tables to the `[[data]]` TOML spreadsheets used by the Hugo sites.

The site renderer (``spreadsheetsLazy.js``) expects a TOML file whose top-level ``data``
array holds one object per row, and derives the column order from ``Object.keys(data[0])``.
This module parses one or more Markdown tables, strips inline Markdown (code spans, links,
emphasis, HTML) because spreadsheet cells are plain text, and emits that TOML shape.

Example::

  python -m doc_curation.md.table_to_spreadsheet SKILL.md --table 2 --out table.toml

The same API is available programmatically::

  from doc_curation.md.table_to_spreadsheet import convert_markdown_tables
  toml_text = convert_markdown_tables(skill_text, table_index=1)
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path

__all__ = [
  "MarkdownTable",
  "clean_cell",
  "convert_markdown_tables",
  "parse_markdown_tables",
]

_SEPARATOR_RE = re.compile(r"^:?-{3,}:?$")
_PLAIN_KEY_RE = re.compile(r"[A-Za-z0-9_-]+")
_FENCE_RE = re.compile(r"^(`{3,}|~{3,})")


def _split_row(line: str) -> list[str]:
  """Split a pipe-table row on unescaped `|`, ignoring pipes inside code spans."""
  text = line.strip()
  if text.startswith("|"):
    text = text[1:]
  if text.endswith("|") and not text.endswith("\\|"):
    text = text[:-1]

  cells: list[str] = []
  buf: list[str] = []
  code_fence = 0
  i = 0
  while i < len(text):
    char = text[i]
    if char == "\\" and i + 1 < len(text) and text[i + 1] == "|":
      buf.append("|")
      i += 2
      continue
    if char == "`":
      run_end = i
      while run_end < len(text) and text[run_end] == "`":
        run_end += 1
      run_len = run_end - i
      if code_fence == 0:
        code_fence = run_len
      elif code_fence == run_len:
        code_fence = 0
      buf.append(text[i:run_end])
      i = run_end
      continue
    if char == "|" and code_fence == 0:
      cells.append("".join(buf).strip())
      buf = []
      i += 1
      continue
    buf.append(char)
    i += 1
  cells.append("".join(buf).strip())
  return cells


def _is_separator_row(cells: list[str]) -> bool:
  return bool(cells) and all(_SEPARATOR_RE.match(cell) for cell in cells)


@dataclass
class MarkdownTable:
  """A parsed Markdown pipe table (raw cell text, not yet cleaned)."""

  header: list[str]
  rows: list[list[str]]

  def to_toml(self) -> str:
    """Render the table as `[[data]]` blocks, one object per row."""
    headers = [clean_cell(cell) for cell in self.header]
    if not headers or any(not header for header in headers):
      raise ValueError(f"table has an empty header: {self.header!r}")
    if len(set(headers)) != len(headers):
      raise ValueError(f"table has duplicate headers after cleaning: {headers!r}")
    if not self.rows:
      raise ValueError("table has no data rows; the site renderer needs data[0]")

    lines: list[str] = []
    for row in self.rows:
      if len(row) < len(headers):
        row = row + [""] * (len(headers) - len(row))
      elif len(row) > len(headers):
        raise ValueError(f"row has {len(row)} cells but header has {len(headers)}: {row!r}")
      lines.append("[[data]]")
      for header, value in zip(headers, row):
        key = header if _PLAIN_KEY_RE.fullmatch(header) else json.dumps(header, ensure_ascii=False)
        lines.append(f"{key} = {json.dumps(clean_cell(value), ensure_ascii=False)}")
      lines.append("")
    return "\n".join(lines)


def _stash_code_spans(text: str) -> tuple[str, list[str]]:
  spans: list[str] = []

  def _stash(match: re.Match[str]) -> str:
    spans.append(re.sub(r"\s+", " ", match.group(2)).strip())
    return f"\x00{len(spans) - 1}\x00"

  return re.sub(r"(`+)(.+?)\1", _stash, text), spans


def clean_cell(value: str) -> str:
  """Strip inline Markdown/HTML from a cell; spreadsheet cells are plain text."""
  text = value.strip()
  text, code_spans = _stash_code_spans(text)
  text = re.sub(r"!\[([^\]]*)\]\([^)]*\)", r"\1", text)  # images
  text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)  # links
  text = re.sub(r"<br\s*/?>", " ", text, flags=re.IGNORECASE)
  text = re.sub(r"<[^>]+>", "", text)  # other HTML tags
  text = (text.replace("&nbsp;", " ").replace("&amp;", "&")
          .replace("&lt;", "<").replace("&gt;", ">"))
  text = re.sub(r"\*\*(.+?)\*\*", r"\1", text)
  text = re.sub(r"(?<!\w)__(.+?)__(?!\w)", r"\1", text)
  text = re.sub(r"(?<!\*)\*([^*]+)\*(?!\*)", r"\1", text)
  text = re.sub(r"\s+", " ", text).strip()
  return re.sub(r"\x00(\d+)\x00", lambda m: code_spans[int(m.group(1))], text)


def parse_markdown_tables(text: str) -> list[MarkdownTable]:
  """Parse every Markdown pipe table in `text`, skipping fenced code blocks."""
  lines = text.splitlines()
  tables: list[MarkdownTable] = []
  fence: str | None = None
  i = 0
  while i < len(lines) - 1:
    stripped = lines[i].strip()
    fence_match = _FENCE_RE.match(stripped)
    if fence_match:
      marker = fence_match.group(1)[0]
      if fence is None:
        fence = marker
      elif fence == marker:
        fence = None
      i += 1
      continue
    if fence is not None:
      i += 1
      continue

    if "|" not in lines[i]:
      i += 1
      continue
    header = _split_row(lines[i])
    separator = _split_row(lines[i + 1])
    if _is_separator_row(header) or not _is_separator_row(separator) or len(header) != len(separator):
      i += 1
      continue

    rows: list[list[str]] = []
    j = i + 2
    while j < len(lines) and lines[j].strip() and "|" in lines[j]:
      rows.append(_split_row(lines[j]))
      j += 1
    tables.append(MarkdownTable(header=header, rows=rows))
    i = j
  return tables


def convert_markdown_tables(text: str, table_index: int = 1) -> str:
  """Convert the `table_index`-th (1-based) Markdown table in `text` to TOML."""
  tables = parse_markdown_tables(text)
  if not tables:
    raise ValueError("no Markdown pipe tables found")
  if not 1 <= table_index <= len(tables):
    raise ValueError(f"table_index={table_index} out of range (found {len(tables)} tables)")
  return tables[table_index - 1].to_toml()


def _build_cli() -> argparse.ArgumentParser:
  parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
  parser.add_argument("path", help="Markdown file to read, or - for stdin")
  parser.add_argument("--table", type=int, default=1, help="1-based table index (default: 1)")
  parser.add_argument("--out", type=Path, default=None, help="write TOML here instead of stdout")
  parser.add_argument("--list", action="store_true", help="list tables and exit")
  return parser


def main(argv: list[str] | None = None) -> int:
  args = _build_cli().parse_args(argv)
  text = sys.stdin.read() if args.path == "-" else Path(args.path).read_text(encoding="utf-8")
  tables = parse_markdown_tables(text)
  if args.list:
    for index, table in enumerate(tables, start=1):
      print(f"{index}: {' | '.join(clean_cell(cell) for cell in table.header)} ({len(table.rows)} rows)")
    return 0
  if not tables:
    print("no Markdown pipe tables found", file=sys.stderr)
    return 1
  if not 1 <= args.table <= len(tables):
    print(f"table {args.table} out of range (found {len(tables)} tables)", file=sys.stderr)
    return 1
  toml_text = tables[args.table - 1].to_toml()
  if args.out:
    args.out.write_text(toml_text, encoding="utf-8")
    print(f"wrote {args.out} ({len(tables[args.table - 1].rows)} rows)")
  else:
    print(toml_text)
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
