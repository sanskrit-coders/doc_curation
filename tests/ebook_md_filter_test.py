from pathlib import Path

from doc_curation.ebook import md_book
from doc_curation_projects.general_tasks.ebooks import (
  EK_DETAIL_REMOVE_EN,
  EK_DETAIL_REMOVE_NO_TR,
  filter_ekAgnikANDam,
)


SAMPLE_MD = """---
title: test
---

<details open><summary><h1>ॐ</h1></summary>
<details><summary>हरदत्तः</summary>

Intro verse
</details>
</details>

<details open><summary><h2>०३ सरस्-वतेऽनु मन्यस्व</h2></summary>

स᳓रस्-वते᳓ ऽनु मन्यस्व।

</details>

<details><summary><h3>सर्वाष् टीकाः</h3></summary>
<details><summary>मूलम्</summary>

सर॑स्-वतेऽनु॑ मन्यस्व।
</details>

<details><summary>पद-पाठः (यान्त्रिकः - 1/3 व्यत्यस्त-स्वराः)</summary>

- स᳓रस्-व᳓ते → **स᳓रस्-वते** (पादादावामन्त्रितम् आद्युदात्तम्)
- अ᳓नु (*TS*-471)
- मन्यस्व (तिङन्तम्)
</details>

<details><summary>Griffith</summary>

May Sarasvati approve!
</details>

<details><summary>Geldner</summary>

German text
</details>

<details><summary>हरदत्तः</summary>

Sanskrit commentary
</details>
</details>
"""


def test_make_min_full_md_applies_md_filter(tmp_path: Path):
  src_md = tmp_path / "book.md"
  src_md.write_text(SAMPLE_MD, encoding="utf-8")

  md_book.make_min_full_md(
    md_path=str(src_md),
    source_dir=str(tmp_path),
    detail_pattern_to_remove=EK_DETAIL_REMOVE_EN,
    detail_pattern_to_extract=".*सर्वाष् .*",
    details_pattern_to_prefix=r".*",
    scripts=[],
    md_filter=filter_ekAgnikANDam,
  )

  min_txt = (tmp_path / "book_min.md").read_text(encoding="utf-8")
  assert "---\n\n**वि॰प्र॰**—" in min_txt
  assert "Intro verse" not in min_txt
  assert "०३ सरस्-वतेऽनु मन्यस्व" not in min_txt
  assert "स᳓र᳜स्-व॒ते᳓ ऽनु᳜ मन्यस्व" in min_txt
  assert "स᳓र॒स्-व᳓ते᳜ → **स᳓र᳜स्-वते**" in min_txt
  assert "May Sarasvati approve!" in min_txt
  assert "अ᳓नु (*TS*-471)" not in min_txt
  assert "Sanskrit commentary" not in min_txt
  assert "German text" not in min_txt
  assert "सर॑स्-वतेऽनु॑ मन्यस्व" not in min_txt


def test_filter_ekAgnikANDam_no_tr(tmp_path: Path):
  src_md = tmp_path / "book.md"
  src_md.write_text(SAMPLE_MD, encoding="utf-8")

  md_book.make_min_full_md(
    md_path=str(src_md),
    source_dir=str(tmp_path),
    detail_pattern_to_remove=EK_DETAIL_REMOVE_NO_TR,
    detail_pattern_to_extract=".*सर्वाष् .*",
    details_pattern_to_prefix=r".*",
    scripts=[],
    md_filter=filter_ekAgnikANDam,
  )

  min_txt = (tmp_path / "book_min.md").read_text(encoding="utf-8")
  assert "---\n\n**वि॰प्र॰**—" in min_txt
  assert "Intro verse" not in min_txt
  assert "०३ सरस्-वतेऽनु मन्यस्व" not in min_txt
  assert "स᳓र᳜स्-व॒ते᳓ ऽनु᳜ मन्यस्व" in min_txt
  assert "स᳓र॒स्-व᳓ते᳜ → **स᳓र᳜स्-वते**" in min_txt
  assert "May Sarasvati approve!" not in min_txt
  assert "Sanskrit commentary" not in min_txt


def test_merge_chapter_files_does_not_duplicate_first_chapter(tmp_path: Path):
  import zipfile
  from doc_curation.ebook.epub import merge_chapter_files

  epub_path = tmp_path / "sample.epub"
  container = '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>'
  opf = (
    '<?xml version="1.0" encoding="utf-8"?>'
    '<package xmlns="http://www.idpf.org/2007/opf" version="3.0">'
    '<manifest>'
    '<item id="title" href="title.xhtml" media-type="application/xhtml+xml"/>'
    '<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>'
    '<item id="ch2" href="ch2.xhtml" media-type="application/xhtml+xml"/>'
    '</manifest>'
    '<spine><itemref idref="title"/><itemref idref="ch1"/><itemref idref="ch2"/></spine>'
    '</package>'
  )
  with zipfile.ZipFile(epub_path, "w") as z:
    z.writestr("META-INF/container.xml", container)
    z.writestr("EPUB/content.opf", opf)
    z.writestr("EPUB/title.xhtml", "<html><body><h1>Title</h1></body></html>")
    z.writestr("EPUB/ch1.xhtml", "<html><body><h1>Ch1</h1><p>Alpha</p></body></html>")
    z.writestr("EPUB/ch2.xhtml", "<html><body><h1>Ch2</h1><p>Beta</p></body></html>")

  merge_chapter_files(str(epub_path), keep_first_n=1, max_files_per_chapter=10)
  with zipfile.ZipFile(epub_path, "r") as z:
    ch1 = z.read("EPUB/ch1.xhtml").decode("utf-8")
  assert ch1.count("Alpha") == 1
  assert ch1.count("Beta") == 1


def test_pdf_maker_skips_existing_and_manifest_pdfs(tmp_path: Path, monkeypatch):
  import json
  from doc_curation.ebook.pdf_book import pdf_maker, booklet_maker
  from doc_curation.ebook import calibre_helper

  manifest_path = tmp_path / "books_manifest.json"
  book_dir = tmp_path / "vedAH_yajuH" / "ApastambaH" / "sample"
  book_dir.mkdir(parents=True)
  epub_path = book_dir / "sample.epub"
  epub_path.write_bytes(b"fake")
  (book_dir / "sample_min.epub").write_bytes(b"fake")
  (book_dir / "sample_min_notoc.epub").write_bytes(b"fake")
  (book_dir / "sample_min_notoc_2cols.epub").write_bytes(b"fake")

  # Existing PDF on disk + released PDF recorded in books_manifest.json
  existing_online = book_dir / "sample_a4_online.pdf"
  existing_online.write_bytes(b"old-online")
  manifest_path.write_text(
    json.dumps({"vedAH_yajuH/ApastambaH/sample/sample_a4.pdf": {"download_url": "https://example.com/a4.pdf"}}),
    encoding="utf-8",
  )

  called_pdfs = []
  monkeypatch.setattr(calibre_helper, "has_2170285_fix", lambda: True)
  monkeypatch.setattr(
    calibre_helper,
    "to_pdf",
    lambda epub_path, dest_path=None, paper_size="a5", margins=None, move_toc=False, overwrite=True, **kwargs: (
      called_pdfs.append((paper_size, Path(epub_path).name, overwrite))
      or str(book_dir / f"sample_{paper_size}.pdf")
    ),
  )
  monkeypatch.setattr(booklet_maker, "to_booklet", lambda *a, **kw: called_pdfs.append(("booklet", "", False)))

  pdf_maker.make_script_pdfs(str(epub_path), scripts=[None], booklets=["a4"], metadata={}, overwrite="missing")
  # Only sample_a5.pdf was missing from both disk and manifest
  assert called_pdfs == [("a5", "sample_min_notoc.epub", False)]

