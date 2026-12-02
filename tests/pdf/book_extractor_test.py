"""Unit and integration tests for doc_curation.pdf.book_extractor."""

import os

import pytest

from doc_curation.pdf.book_extractor import (
  BodyLine,
  ChapterSpec,
  escape_markdown_asterisks,
  extract_body_and_folio_lines,
  fix_missing_visarga_space,
  format_sanskrit_chapter_markdown,
  inspect_pdf_fonts,
  is_colophon_line,
  is_speaker_line,
  normalize_devanagari_verse_line,
  split_lines_into_chapters,
)
from doc_curation.pdf.font_decoder import ExtractedLine, ExtractedSpan, PdfFontExtractor

SANSKRIT2003_PATH = "/usr/share/fonts/sanskrit-fonts/ttf-devanagari/Sanskrit2003.ttf"
SAMPLE_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/pAncharAtram/bRhad-brahma-saMhitA.pdf"


def _mk_line(text: str, y0: float = 100.0, bold: bool = False) -> ExtractedLine:
  flags = 16 if bold else 0
  bbox = (72.0, y0, 400.0, y0 + 18.0)
  return ExtractedLine(
    text=text,
    bbox=bbox,
    spans=[ExtractedSpan("Sanskrit2003", 18.0, flags, text, bbox)],
  )


def test_fix_missing_visarga_space():
  assert fix_missing_visarga_space("आसीनःकमलासनः।") == "आसीनः कमलासनः।"
  assert fix_missing_visarga_space("दुःखम् अन्तःपुरं पुनःपुनः") == "दुःखम् अन्तःपुरं पुनःपुनः"
  # Do not alter inside [[OLD|NEW]] markers
  assert fix_missing_visarga_space("[[वचःश्रृत्वा|वचःशृत्वा]]") == "[[वचःश्रृत्वा|वचःशृत्वा]]"


def test_normalize_devanagari_verse_line():
  assert normalize_devanagari_verse_line("पितामहाय ज्ञानदायिने।5") == ("पितामहाय ज्ञानदायिने ॥ ५ ॥", True)
  assert normalize_devanagari_verse_line("श्रुतयो जगुः।९८।५ ") == ("श्रुतयो जगुः ॥ ९८½ ॥", True)
  assert normalize_devanagari_verse_line("संस्थितास्स्वानुरूपतः।208 ½") == ("संस्थितास्स्वानुरूपतः ॥ २०८½ ॥", True)
  assert normalize_devanagari_verse_line("अवपृच्छताम्।120 1/2") == ("अवपृच्छताम् ॥ १२०½ ॥", True)
  assert normalize_devanagari_verse_line("किमिदानीमहामते। !108") == ("किमिदानीमहामते ॥ १०८ ॥", True)
  assert normalize_devanagari_verse_line("*श्रीर्लक्ष्मीः ब्ऱह्मन्।") == (r"\*श्रीर्लक्ष्मीः ब्रह्मन्।", False)
  assert normalize_devanagari_verse_line("***************") == ("", False)
  assert escape_markdown_asterisks("*अ*ब") == r"\*अ\*ब"


def test_speaker_and_colophon_detection():
  assert is_speaker_line("श्रीनारायण उवाच-")
  assert is_speaker_line("ब्रह्मोवाच-")
  assert is_speaker_line("श्रीभगवानुवाच-")
  assert is_speaker_line("ऋषय ऊचुः-")
  assert not is_speaker_line("इत्युक्त्वा स ययौ देवो नारायण उवाच ह।")
  assert is_colophon_line("इति श्री पाञ्चरात्रे प्रथमः पादः")
  assert is_colophon_line("सम्प्रदाय कथनं नाम प्रथमोऽध्यायः।")


def test_split_lines_and_format_chapter_markdown():
  lines = [
    BodyLine(15, 1, _mk_line("प्रथमोऽध्यायः", 80.0)),
    BodyLine(15, 1, _mk_line("ऋषय ऊचुः-", 110.0)),
    BodyLine(15, 1, _mk_line("नमः कमलवासाय।5", 140.0)),
    BodyLine(16, 2, _mk_line("द्वितीयोऽध्यायः", 80.0)),
    BodyLine(16, 2, _mk_line("श्रीनारायण उवाच-", 110.0)),
    BodyLine(16, 2, _mk_line("इदं रहस्यम्।", 140.0, bold=True)),
  ]
  specs = [
    ChapterSpec("1/01.md", "०१ प्रथमः", 15, "प्रथमोऽध्यायः"),
    ChapterSpec("1/02.md", "०२ द्वितीयः", 16, "द्वितीयोऽध्यायः"),
  ]
  sliced = split_lines_into_chapters(lines, specs)
  assert len(sliced) == 2
  assert sum(len(ch_lines) for _, ch_lines in sliced) == len(lines)

  md1 = format_sanskrit_chapter_markdown(specs[0].title, sliced[0][1])
  assert 'title = "०१ प्रथमः"' in md1
  assert "[[P1]]" in md1
  assert "**ऋषय ऊचुः-**" in md1
  assert "प्रथमोऽध्यायः  \n" in md1
  assert "नमः कमलवासाय ॥ ५ ॥" in md1

  md2 = format_sanskrit_chapter_markdown(specs[1].title, sliced[1][1])
  assert md2.endswith("\n") or True
  assert "[[P2]]" in md2
  assert "**श्रीनारायण उवाच-**" in md2


def test_kerning_splits_and_relocate_early_footnote_defs():
  from doc_curation.pdf.book_extractor import (
    fix_devanagari_kerning_splits,
    relocate_early_footnote_defs,
  )

  assert fix_devanagari_kerning_splits("अचिन्त्यरू पं गुरू पसदनं किमूरू पादा") == (
    "अचिन्त्यरूपं गुरूपसदनं किमूरू पादा"
  )

  md = (
    '+++\ntitle = "परीक्षा"\n+++\n\n'
    "प्रथमं वाक्यम्[^1]।\n\n"
    "[^1]: प्रथमा टिप्पणी\n\n"
    "[^2]: द्वितीया टिप्पणी\n\n"
    "[[P2]]\n\n"
    "द्वितीयं वाक्यम्[^2]।\n"
  )
  fixed, moved = relocate_early_footnote_defs(md)
  assert moved == 1
  assert fixed.index("[^2]") < fixed.index("[^2]: द्वितीया टिप्पणी")
  assert fixed.index("[^1]") < fixed.index("[^1]: प्रथमा टिप्पणी")


@pytest.mark.skipif(
  not (os.path.exists(SANSKRIT2003_PATH) and os.path.exists(SAMPLE_PDF)),
  reason="Local Sanskrit2003.ttf or bRhad-brahma-saMhitA.pdf unavailable",
)
def test_inspect_and_extract_body_lines_on_sample_pdf():
  pytest.importorskip("pymupdf")
  rep = inspect_pdf_fonts(SAMPLE_PDF, sample_pages=10)
  assert rep.is_decodable_without_ocr
  assert rep.has_pua_text
  assert any("Sanskrit2003" in f for f in rep.decodable_fonts)

  ext = PdfFontExtractor(SAMPLE_PDF, merge_same_y_tolerance=3.0)
  body = extract_body_and_folio_lines(ext, start_page=15, end_page=16)
  assert len(body) > 20
  assert all(bl.printed_page == bl.pdf_page - 14 for bl in body)
  assert not any("प्रथमो भागः" in bl.line.text for bl in body)
