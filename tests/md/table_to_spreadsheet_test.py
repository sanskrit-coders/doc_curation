"""Tests for Markdown pipe-table -> `[[data]]` TOML spreadsheet conversion."""
import tomllib

import pytest

from doc_curation.md.table_to_spreadsheet import (
  MarkdownTable,
  clean_cell,
  convert_markdown_tables,
  main,
  parse_markdown_tables,
)


def test_convert_simple_table_preserves_order_and_devanagari():
  text = """
| Model | Speed |
| :--- | ---: |
| `gemini-4-hydrogen#medium` | `38–57 s` |
| **muse** | — |
"""
  data = tomllib.loads(convert_markdown_tables(text))["data"]
  assert list(data[0]) == ["Model", "Speed"]
  assert data[0]["Model"] == "gemini-4-hydrogen#medium"
  assert data[0]["Speed"] == "38–57 s"
  assert data[1]["Model"] == "muse"
  assert data[1]["Speed"] == "—"


def test_escaped_pipes_and_pipes_inside_code_spans():
  text = """
| Error | Fix |
| --- | --- |
| `[[देह / तिरेकं\\|देहातिरेकं]]` | exact |
| `a | b` | literal pipe in code |
"""
  tables = parse_markdown_tables(text)
  assert len(tables) == 1
  assert len(tables[0].rows) == 2
  assert tables[0].rows[0] == ["`[[देह / तिरेकं|देहातिरेकं]]`", "exact"]
  assert tables[0].rows[1] == ["`a | b`", "literal pipe in code"]

  data = tomllib.loads(tables[0].to_toml())["data"]
  assert data[0]["Error"] == "[[देह / तिरेकं|देहातिरेकं]]"
  assert data[1]["Error"] == "a | b"


def test_links_bold_and_html_are_stripped():
  text = """
| Model | Verdict |
| --- | --- |
| [surya](https://example.com) **best** | line1<br>line2 &nbsp; ok |
"""
  data = tomllib.loads(convert_markdown_tables(text))["data"]
  assert data[0]["Model"] == "surya best"
  assert data[0]["Verdict"] == "line1 line2 ok"


def test_multiple_tables_skip_fenced_code_and_select_by_index():
  text = """
```md
| A | B |
| --- | --- |
| 1 | 2 |
```

| C | D |
| --- | --- |
| 3 | 4 |

| E | F |
| --- | --- |
| 5 | 6 |
"""
  tables = parse_markdown_tables(text)
  assert len(tables) == 2
  assert tables[0].header == ["C", "D"]
  assert tables[1].header == ["E", "F"]
  assert tomllib.loads(convert_markdown_tables(text, table_index=2))["data"] == [{"E": "5", "F": "6"}]


def test_short_rows_are_padded_and_long_rows_rejected():
  table = MarkdownTable(header=["A", "B", "C"], rows=[["1", "2"]])
  data = tomllib.loads(table.to_toml())["data"]
  assert data == [{"A": "1", "B": "2", "C": ""}]

  table = MarkdownTable(header=["A"], rows=[["1", "2"]])
  with pytest.raises(ValueError, match="cells"):
    table.to_toml()


def test_duplicate_headers_and_empty_tables_are_rejected():
  with pytest.raises(ValueError, match="duplicate"):
    MarkdownTable(header=["Model", "**Model**"], rows=[["a", "b"]]).to_toml()
  with pytest.raises(ValueError, match="no data rows"):
    MarkdownTable(header=["Model"], rows=[]).to_toml()


def test_header_keys_with_punctuation_are_quoted():
  text = """
| Speed (s/pg) | Verdict |
| --- | --- |
| 38–57 | default |
"""
  toml_text = convert_markdown_tables(text)
  assert '"Speed (s/pg)" = "38–57"' in toml_text
  assert tomllib.loads(toml_text)["data"] == [{"Speed (s/pg)": "38–57", "Verdict": "default"}]


def test_prose_with_pipes_is_not_a_table():
  text = """
This | is prose, not a table.

| Real | Table |
| --- | --- |
| 1 | 2 |
"""
  tables = parse_markdown_tables(text)
  assert len(tables) == 1
  assert tables[0].header == ["Real", "Table"]


def test_clean_cell_keeps_old_new_markers_and_sanskrit():
  assert clean_cell(" **`[[न्यरूपि|निरूपि]]`** ") == "[[न्यरूपि|निरूपि]]"
  assert clean_cell("`[[घनीयम्|??]]`") == "[[घनीयम्|??]]"


def test_cli_lists_and_writes_selected_table(tmp_path, capsys):
  source = tmp_path / "skill.md"
  source.write_text(
    "| A | B |\n| --- | --- |\n| 1 | 2 |\n\n| C | D |\n| --- | --- |\n| 3 | 4 |\n",
    encoding="utf-8",
  )
  assert main([str(source), "--list"]) == 0
  listed = capsys.readouterr().out
  assert "1: A | B (1 rows)" in listed
  assert "2: C | D (1 rows)" in listed

  out = tmp_path / "table.toml"
  assert main([str(source), "--table", "2", "--out", str(out)]) == 0
  assert tomllib.loads(out.read_text(encoding="utf-8"))["data"] == [{"C": "3", "D": "4"}]

  assert main([str(source), "--table", "9"]) == 1
