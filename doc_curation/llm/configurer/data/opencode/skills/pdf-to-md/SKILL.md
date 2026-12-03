---
name: pdf-to-md
description: Converts PDFs to Markdown — checks duplicates, extracts the text layer via font/content-stream decoders, OCRs when extraction yields garbage (via the ocr skill), proofreads and hyphenates Sanskrit, and updates the source-to-site-page catalog. Use when a PDF must become a Markdown page.
---

Convert the PDF you are given to Markdown. Work through the sections below in order, skipping any section that does not apply.

## Duplicate Check and Acquisition

Before converting any PDF, check whether the work is already ingested in `~/gitland/vishvAsa/` or already mapped in the source-to-site-page catalog (`doc_curation.hugo_site.catalog.vv_pdf_library.get_sheet_entries()`). If an already-ingested duplicate is missing from the sheet, append a catalog row pointing to the existing site page and skip re-conversion.

If the source is a Google Drive share/view-only link (or bare file id), download it with `doc_curation.pdf.drive_viewonly.download_drive_pdf(...)` — it tries direct download first and falls back to the viewer-preview image protocol for view-only files. Save the PDF under an appropriate topic subdirectory of `/media/vvasuki/vData/text/granthasangrahaH/` when mounted (e.g. `purANam/`, `stotram/`, `vedAH/`, `kAvyam/`, `AgamaH/`; pick the best-matching existing subdir and create a new one only when needed). Use a meaningful `author_title.pdf` filename (see `curation_utils.file_helper.get_storage_name(SANSKRIT_TEXT, source_script=sanscript.IAST)`).

## Text Extraction

Always inspect the text layer and fonts before considering OCR. Use `~/gitland/python_venv/bin/python` for all Python tools below.

### 1. Audit PDF Fonts, Hidden Glyphs, and Layout
- Run `pdfinfo` / `pdftotext` for a quick sanity check on plain Unicode PDFs.
- Audit embedded fonts and producers with `doc_curation.pdf.book_extractor.inspect_pdf_fonts(pdf_path)` and `scan_decodable_pdfs(root_dir)` — immediately skip `GlyphLessFont` (messy OCR overlays) or image-only scans if operating under a zero-OCR workflow, or route them to the `ocr` skill.
- Check for hidden non-empty glyphs mapped to `U+0020` (space) in broken `ToUnicode` CMaps (common in `Mangal`/`Latha` subsets) with `doc_curation.pdf.font_decoder.detect_hidden_space_glyphs(pdf_path)`.
- Detect two-up spread layouts with `doc_curation.pdf.detector.detect_double_page_layout(...)` / `find_page_gutter(...)`.

### 2. Font-Aware Extraction (`doc_curation.pdf.font_decoder`)
- **`PdfFontExtractor` / `extract_pdf_text`** — primary extractor for Unicode, OpenType-PUA, and legacy Indic PDFs; dispatches spans automatically to `indic_transliteration.font_converter`:
  - **Devanāgarī OpenType & legacy fonts:** `Sanskrit2003` (OpenType GSUB PUA inversion), `Sanskrit98`/`Sanskrit99` (with cross-span 98+99 merging), `DV-TTSurekh`/`DV-TTVedic`/`SD-TTSurekh` (with cross-span DV+SD merging), `SHREE-DEV7`, `APS-DV` (`APS-DV-Stardust`/`Prakash`/etc.), `Walkman-Chanakya` (901/905, with automatic `reattach_walkman_chanakya_overprints` for shifted `Ä`+`ï`/`õ` `ङ्क`/`ङ्ग` glyphs), Summit Indica `Chanakya`/`Natraj` (MacRoman), `KrutiDev`, and `ArialUnicodeMS` Devanāgarī GIDs (`0x1B43..0x1CF6`).
  - **Tamil & Grantha-Tamil legacy fonts:** `TAM` (`SaiIndira`, `TSCu_Paranar`, `TMNews`, etc.), `InaiKathir`/`InaiMathi`/`Mylai-Sri` (cross-span Type0 `flags & 4 == 0` vs. WinAnsi `flags & 4 != 0` merging), `e-Grantamil` (embedded `ToUnicode` + `FontFile2` `post` glyph names), `ArialUnicodeMS` Tamil GIDs (`0x1F8A..0x1FC6`), and `Latha` PDF heading ligatures (`0xA2..0xAF`).
  - **Roman IAST & supplemental fonts:** `Balaram`/`Tamal`/`ScaGaelic` (`decode_balaram_iast`), `TransIndicLS` (`decode_transindic_combining`), supplemental `Deva` conjuncts (`decode_deva_supplemental`).
  - **Key options:** `normalize_rotation=True` (upright coordinates for rotated PageMaker/press-proof PDFs), `merge_same_y_tolerance=3.0`, `min_char_gap_space` (with Devanāgarī and Kannada combining-mark guards), `extract_logical_pages(...)` (automatic 2-up spread unwrapping).
- **`PdfContentStreamExtractor`** — use when `ToUnicode` CMaps are missing or corrupted (Type0 `Nirmala UI`, `Latha`, anonymized `Sanskrit2003` GIDs). Decodes raw PDF content streams via embedded font GSUB/outline signatures, handles `q`/`Q` graphics-state save/restore, deduplicates fake-bold overprinting (`dedup_fake_bold=True`), and marks superscripts via median-baseline detection (`format_superscript=lambda s: f"[^{s}]"`).
- **Layout & cleanup helpers (`doc_curation.pdf.font_decoder` & `doc_curation.pdf.book_extractor`):**
  - `merge_same_y_lines`, `dedupe_overlapping_spans` (drop-shadow / double-printed title spans), `unwrap_two_up_lines`, `merge_orphan_superscript_lines`, `fold_overprinted_latin_diacritics` (geometrically overprinted IAST `-`/`.`/`´` in press-proof `Helvetica` PDFs), `reattach_walkman_chanakya_overprints`.
  - `doc_curation.pdf.book_extractor`: `BodyLine`, `ChapterSpec`, `split_lines_into_chapters` (monotonic chapter slicing with line-coverage checks), header/footer `y`-band filtering, and Sanskrit verse-line cleanup.
  - **Watermarks:** Filter diagonal/overlay watermark spans (e.g., copyright banners spanning `> 80pt` vertically) *before* calling `merge_same_y_lines` so body lines near the vertical midpoint are never merged onto the watermark and dropped.
  - **Embedded Tamil quotes:** Transliterate Tamil to Devanāgarī with `aksharamukha.transliterate.process("Tamil", "Devanagari", ...)` (stripping `\u200c`/`\u200d`), and leave Tamil-origin Devanāgarī unhyphenated.

### 3. Adding New Font Decoders
- Pure font/script converters and their TOML glyph tables live in `indic_transliteration/font_converter/` (data in `indic_transliteration/font_converter/data/*.toml`); PDF-specific tables live in `doc_curation/pdf/data/*.toml`.
- When adding or modifying a converter in `indic_transliteration`, bump `setup.py`, wait for GitHub Actions CI + PyPI publication, bump `doc_curation/requirements.txt`, and run `pytest tests/pdf/font_decoder_test.py tests/optional_deps_test.py` plus `scripts/verify_clean_ci.py`.

## OCR Fallback

Hand off to the `ocr` skill whenever text extraction yields garbage or scans must be read visually — no text layer, `GlyphLessFont` / noisy OCR, mojibake from an undecodable font, one word per line, wrong script, missing footnotes/accents, or dense `...[[??]]`. Do not run heavy local OCR or vision transcription here.

## Proofreading, Hyphenation, and Validation

Hand the extracted Markdown to the `proofreader-hyphenator` skill:
- Hyphenate **Sanskrit only** (never English, Hindi, Kannada, or Tamil prose/verses), and spot-check `doc_curation.sanskrit.hyphenator.hyphene` output before proofreading.
- Proofread with Gemini 4 Hydrogen (keeping concurrency ≤ 2 subagents within RAM budget) and record `proofreader = ["Gemini 4 Hydrogen"]` in frontmatter (maintaining `<details><summary>LLM proofreading state</summary>` in `_index.md` for multi-volume/multi-Kāṇḍa checkpoints and removing it upon completion).
- Validate every converted file and directory with `doc_curation.md.content_processor.ocr_helper.audit_proofread_dir(..., strict_markers=True, check_headings=True)` and `audit_cross_file_pages(...)` before committing and pushing to the target `~/gitland/vishvAsa/` repository.

## Catalog Update

When output Markdown lands under `~/gitland/vishvAsa` and the source PDF is under `/media/vvasuki/vData/text/granthasangrahaH/`, hand the catalog update to the `archival-cataloging` skill: post **1 row per source book** pointing to its root page via `md_to_site_path`, `get_catalog_source_path`, and `doc_curation.hugo_site.catalog.appscript_client.post_append_rows`.

## Reporting

Report which steps ran, where the PDF was acquired/saved (if downloaded), which font/extraction tools (or OCR path) were used, where the Markdown output landed (with commit hash and audit status), and the `source_path` → `site_path` catalog row(s) added/pushed (with sheet row number confirmation).
