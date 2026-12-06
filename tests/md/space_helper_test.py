"""Unit tests for :mod:`doc_curation.md.content_processor.space_helper`."""

from doc_curation.md.content_processor import space_helper


def test_remove_fake_newlines_safe_joins_prose_and_hyphen_wraps():
  assert space_helper.remove_fake_newlines_safe("") == ""
  assert space_helper.remove_fake_newlines_safe("Line one\nline two") == "Line one line two"
  assert (
    space_helper.remove_fake_newlines_safe("इदं वाक्यं\nसङ्गच्छते ।")
    == "इदं वाक्यं सङ्गच्छते ।"
  )
  # Word-hyphen line wraps collapse without inserting space
  assert space_helper.remove_fake_newlines_safe("सत्-\nशास्त्र") == "सत्-शास्त्र"
  assert space_helper.remove_fake_newlines_safe("battle-\nfield") == "battle-field"
  assert space_helper.remove_fake_newlines_safe("mahā-\nbhārata") == "mahā-bhārata"
  # Dashes (-- and ' -') are NOT collapsed into the following word
  assert space_helper.remove_fake_newlines_safe("word--\nnext") == "word-- next"
  assert space_helper.remove_fake_newlines_safe("word -\nnext") == "word - next"


def test_remove_fake_newlines_safe_preserves_structure():
  doc = (
    '+++\ntitle = "Test\nTitle"\nweight = 1\n+++\n\n'
    "# Heading\n"
    "Paragraph one line a\n"
    "line b.\n\n"
    "Hard break  \n"
    "second line\\\n"
    "third line\n\n"
    "<details><summary>मूलम्</summary>\n"
    "verse line 1\n"
    "verse line 2\n"
    "</details>\n\n"
    "> Quote line 1\n"
    "> Quote line 2\n\n"
    "| Col1 | Col2 |\n"
    "| a | b |\n\n"
    "- Item 1\n"
    "wrapped item\n"
    "- Item 2\n"
    "1. Ordered 1\n"
    "2. Ordered 2\n\n"
    "[^fn1]: Footnote line 1\n"
    "wrapped footnote\n"
    "  indented continuation\n\n"
    "```\n"
    "code line 1\n"
    "code line 2\n"
    "```\n\n"
    "---\n\n"
    "[[२४]]\n"
    "After marker\n"
  )
  expected = (
    '+++\ntitle = "Test\nTitle"\nweight = 1\n+++\n\n'
    "# Heading\n"
    "Paragraph one line a line b.\n\n"
    "Hard break  \n"
    "second line\\\n"
    "third line\n\n"
    "<details><summary>मूलम्</summary>\n"
    "verse line 1 verse line 2\n"
    "</details>\n\n"
    "> Quote line 1\n"
    "> Quote line 2\n\n"
    "| Col1 | Col2 |\n"
    "| a | b |\n\n"
    "- Item 1 wrapped item\n"
    "- Item 2\n"
    "1. Ordered 1\n"
    "2. Ordered 2\n\n"
    "[^fn1]: Footnote line 1 wrapped footnote\n"
    "  indented continuation\n\n"
    "```\n"
    "code line 1\n"
    "code line 2\n"
    "```\n\n"
    "---\n\n"
    "[[२४]]\n"
    "After marker\n"
  )
  assert space_helper.remove_fake_newlines_safe(doc) == expected


def test_remove_fake_newlines_safe_preserves_details_and_backwards_compat():
  # Existing remove_fake_linebreaks remains untouched
  assert space_helper.remove_fake_linebreaks("abc\ndef") == "abc def"
  # </div> and ~~~ code fences and *** / ___ HRs stay intact
  src = "<div>\nhello\n</div>\n~~~\nx\ny\n~~~\n***\n___\n[[P12]]\nnext\n"
  expected = "<div>\nhello\n</div>\n~~~\nx\ny\n~~~\n***\n___\n[[P12]]\nnext\n"
  assert space_helper.remove_fake_newlines_safe(src) == expected
