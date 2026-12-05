---
name: pdf-to-md
description: Converts PDFs to Markdown — checks duplicates, extracts text or OCRs (via the text-extraction-ocr skill), proofreads and hyphenates Sanskrit, and updates the source-to-site-page catalog. Use when a PDF must become a Markdown page.
---

Convert the PDF you are given to Markdown. Work through the sections below in order, skipping any section that does not apply.

## Duplicate Check and Acquisition

Before converting any PDF, check whether the work is already ingested in `~/gitland/vishvAsa/` or already mapped in the source-to-site-page catalog (`doc_curation.hugo_site.catalog.vv_pdf_library.get_sheet_entries()`). If an already-ingested duplicate is missing from the sheet, append a catalog row pointing to the existing site page and skip re-conversion.

If the source is a Google Drive share/view-only link (or bare file id), download it with `doc_curation.pdf.drive_viewonly.download_drive_pdf(...)` — it tries direct download first and falls back to the viewer-preview image protocol for view-only files. Save the PDF under an appropriate topic subdirectory of `/media/vvasuki/vData/text/granthasangrahaH/` when mounted (e.g. `purANam/`, `stotram/`, `vedAH/`, `kAvyam/`, `AgamaH/`; pick the best-matching existing subdir and create a new one only when needed). Use a meaningful `author_title.pdf` filename (see `curation_utils.file_helper.get_storage_name(SANSKRIT_TEXT, source_script=sanscript.IAST)`).

## Text Extraction and OCR

Hand off text extraction and OCR to the `text-extraction-ocr` skill:
- Always audit fonts/layout and attempt zero-OCR font-aware or content-stream text extraction (`PdfFontExtractor`, `PdfContentStreamExtractor`) first before falling back to OCR.
- Fall back to OCR (Google Drive OCR or Kaggle VLM/Tesseract per `text-extraction-ocr`) only when text extraction yields garbage or scans must be read visually — no text layer, `GlyphLessFont` / noisy OCR, undecodable mojibake, broken layout, missing footnotes/accents, or dense `...[[??]]`. Skip image-only / `GlyphLessFont` PDFs when operating under a zero-OCR workflow.
- Retain any metadata returned by the `text-extraction-ocr` skill in the Markdown (notably `text_extraction_tools`, e.g. `["drive 20261206"]` or `["indic_transliteration_font 20261206"]`).

## Proofreading, Hyphenation, and Validation

Hand the extracted Markdown to the `proofreader-hyphenator` skill:
- Hyphenate **Sanskrit only** (never English, Hindi, Kannada, or Tamil prose/verses), and spot-check `doc_curation.sanskrit.hyphenator.hyphene` output before proofreading.
- Proofread with Gemini 4 Hydrogen (keeping concurrency ≤ 2 subagents within RAM budget) and record `proofreader = ["Gemini 4 Hydrogen"]` in frontmatter (maintaining `<details><summary>LLM proofreading state</summary>` in `_index.md` for multi-volume/multi-Kāṇḍa checkpoints and removing it upon completion).
- Validate every converted file and directory with `doc_curation.md.content_processor.ocr_helper.audit_proofread_dir(..., strict_markers=True, check_headings=True)` and `audit_cross_file_pages(...)` before committing and pushing to the target `~/gitland/vishvAsa/` repository.

## Catalog Update

When output Markdown lands under `~/gitland/vishvAsa` and the source PDF is under `/media/vvasuki/vData/text/granthasangrahaH/`, hand the catalog update to the `archival-cataloging` skill: post **1 row per source book** pointing to its root page via `md_to_site_path`, `get_catalog_source_path`, and `doc_curation.hugo_site.catalog.appscript_client.post_append_rows`.

## Reporting

Report which steps ran, where the PDF was acquired/saved (if downloaded), which font/extraction tools (or OCR path) were used, where the Markdown output landed (with commit hash and audit status), and the `source_path` → `site_path` catalog row(s) added/pushed (with sheet row number confirmation).
