"""Thin Python shell delegating pure logic to `doc_curation._core` (Rust).

Mechanical proofread checks for Sanskrit Markdown, extracted from the
dyuganga PR-review workflow: footnote definition/reference integrity
(duplicate definitions, dangling references, unused definitions),
`[[P…]]` page-marker sequence/placement, unresolved `[[OLD|NEW]]`
suggestion markup, and junk lines. Each check returns a list of dicts
``{"kind": str, "line": int, "message": str}`` with 1-based line numbers.
"""

from doc_curation import _core


def check_footnotes(text: str) -> list[dict]:
    """Duplicate/dangling/unused footnote definitions and references."""
    return _core.check_footnotes(text)


def check_page_markers(text: str) -> list[dict]:
    """Duplicate, out-of-order, or mid-sentence `[[P…]]` page markers."""
    return _core.check_page_markers(text)


def find_unresolved_suggestions(text: str) -> list[dict]:
    """Leftover `[[OLD|NEW]]` suggestion markup occurrences."""
    return _core.find_unresolved_suggestions(text)


def find_junk_lines(text: str) -> list[dict]:
    """Junk lines consisting solely of `\"\"`."""
    return _core.find_junk_lines(text)


def find_js_include_edits(text: str, changed_lines: list[int]) -> list[dict]:
    """Flag 1-based `changed_lines` inside `<div class=\"js_include\" ...>` blocks."""
    return _core.find_js_include_edits(text, changed_lines)


def check_markdown(text: str) -> list[dict]:
    """All proofread checks combined, sorted by (line, kind)."""
    return _core.check_markdown(text)
