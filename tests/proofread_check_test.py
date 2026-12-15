"""Tests for doc_curation.sanskrit.proofread_check (Rust-backed)."""

from doc_curation.sanskrit.proofread_check import (
    check_footnotes,
    check_markdown,
    check_page_markers,
    find_js_include_edits,
    find_junk_lines,
    find_unresolved_suggestions,
)


def kinds(issues):
    return [i["kind"] for i in issues]


def test_footnote_duplicate_dangling_unused():
    text = "word[^a] and other[^b].\n\n[^a]: first\n[^a]: second\n[^c]: unused\n"
    issues = check_footnotes(text)
    assert kinds(issues) == [
        "duplicate_footnote_definition",
        "dangling_footnote_ref",
        "unused_footnote_definition",
    ]
    assert [i["line"] for i in issues] == [4, 1, 5]
    assert all(set(i) == {"kind", "line", "message"} for i in issues)


def test_footnote_clean():
    text = "Text[^a].\n\n[^a]: note\n"
    assert check_footnotes(text) == []


def test_page_markers_duplicate_order_mid_sentence():
    text = "First sentence.\n\n[[P10]]\n\nmid sentence continues\n[[P12]]\n\n[[P11]]\n\n[[P12]]\n"
    ks = kinds(check_page_markers(text))
    assert "page_marker_mid_sentence" in ks
    assert "page_marker_out_of_order" in ks
    assert "duplicate_page_marker" in ks


def test_page_marker_at_paragraph_break_ok():
    text = "End of para.\n\n[[P10]]\n\nNext para starts.\n"
    assert check_page_markers(text) == []


def test_unresolved_suggestions_and_junk():
    text = "clean line\n[[old|new]] here\n\"\"\n"
    u = find_unresolved_suggestions(text)
    assert len(u) == 1 and u[0]["line"] == 2
    j = find_junk_lines(text)
    assert len(j) == 1 and j[0]["line"] == 3


def test_check_markdown_sorted_and_complete():
    text = "\"\"\n[[old|new]]\nword[^x]\n"
    issues = check_markdown(text)
    lines = [i["line"] for i in issues]
    assert lines == sorted(lines)
    assert len(issues) >= 3
    ks = kinds(issues)
    assert "junk_line" in ks
    assert "unresolved_suggestion" in ks
    assert "dangling_footnote_ref" in ks


def test_js_include_edits():
    text = 'before\n<div class="js_include" url="/a/b.md">\n<div>inner संस्कृत</div>\n</div>\nafter\n'
    issues = find_js_include_edits(text, [1, 3, 5])
    assert kinds(issues) == ["js_include_edit"]
    assert issues[0]["line"] == 3


def test_package_level_exports():
    import doc_curation.sanskrit as s

    for name in (
        "check_footnotes",
        "check_markdown",
        "check_page_markers",
        "find_js_include_edits",
        "find_junk_lines",
        "find_unresolved_suggestions",
    ):
        assert name in s.__all__
        assert callable(getattr(s, name))
