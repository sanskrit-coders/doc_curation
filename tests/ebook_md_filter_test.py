from pathlib import Path

from doc_curation.ebook import md_book
from doc_curation_projects.general_tasks.ebooks import filter_ekAgnikANDam_en, filter_ekAgnikANDam_no_tr


SAMPLE_MD = """---
title: test
---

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
    detail_pattern_to_remove=None,
    detail_pattern_to_extract=".*सर्वाष् .*",
    details_pattern_to_prefix=r".*",
    scripts=[],
    md_filter=filter_ekAgnikANDam_en,
  )

  min_txt = (tmp_path / "book_min.md").read_text(encoding="utf-8")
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
    detail_pattern_to_remove=None,
    detail_pattern_to_extract=".*सर्वाष् .*",
    details_pattern_to_prefix=r".*",
    scripts=[],
    md_filter=filter_ekAgnikANDam_no_tr,
  )

  min_txt = (tmp_path / "book_min.md").read_text(encoding="utf-8")
  assert "स᳓र᳜स्-व॒ते᳓ ऽनु᳜ मन्यस्व" in min_txt
  assert "स᳓र॒स्-व᳓ते᳜ → **स᳓र᳜स्-वते**" in min_txt
  assert "May Sarasvati approve!" not in min_txt
  assert "Sanskrit commentary" not in min_txt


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
    lambda epub_path, dest_path=None, paper_size="a5", margins=None, move_toc=False, overwrite=True: (
      called_pdfs.append((paper_size, Path(epub_path).name, overwrite))
      or str(book_dir / f"sample_{paper_size}.pdf")
    ),
  )
  monkeypatch.setattr(booklet_maker, "to_booklet", lambda *a, **kw: called_pdfs.append(("booklet", "", False)))

  pdf_maker.make_script_pdfs(str(epub_path), scripts=[None], booklets=["a4"], metadata={}, overwrite="missing")
  # Only sample_a5.pdf was missing from both disk and manifest
  assert called_pdfs == [("a5", "sample_min_notoc.epub", False)]

