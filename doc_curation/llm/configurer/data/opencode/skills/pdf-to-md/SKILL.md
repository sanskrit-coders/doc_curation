---
name: pdf-to-md
description: Converts PDFs to Markdown — checks duplicates, extracts text or OCRs (via the text-extraction-ocr skill), proofreads and hyphenates Sanskrit, and updates the source-to-site-page catalog. Use when a PDF must become a Markdown page.
---

Convert the PDF you are given to Markdown. Work through the sections below in order, skipping any section that does not apply.

## Duplicate Check and Acquisition

Before converting any PDF, check whether the work is already ingested **anywhere** across **ALL** `~/gitland/vishvAsa/*/content/` repositories.

- Never search only one guessed repo: Vyākaraṇa/Vedānta works may live under `rAmAnujIyam`, `sanskrit`, or `AgamaH_vaiShNavaH`.
- Filenames/titles vary in Devanāgarī vs. IAST/Optitrans spelling (e.g. `tApinI` vs. `tApiny`, `chapeTikA` vs. `capetika`).

1. Run the cross-repo duplicate finder (normalizes Devanāgarī/IAST/Optitrans/HK variants across paths AND frontmatter `title`s across all `vishvAsa/*/content/` repos):
   ```bash
   ~/.cargo/bin/hugo-site audit --find-dup "<author> <title keywords>"
   ```
2. Also check whether it is already mapped in the catalog (`~/.cargo/bin/hugo-site catalog check --q '<regex>'`).
3. If an already-ingested duplicate is found on disk (even in a different repo or with variant spelling) and is missing from `map.tsv`:
   - Update/append `map.tsv` (format: `archival-cataloging` skill → `src/hugo_site/README.md`) pointing to the existing live page (or merge/upgrade that page in place, preserving user comments/notes).
   - **Do not create a duplicate file.**

### Acquiring the PDF

1. If the source is a Google Drive share/view-only link (or bare file id), download it with `doc-curation pdf drive-download <url-or-id> <out.pdf>` (`doc_curation::pdf::drive_viewonly::download_drive_pdf`).
   - It tries direct download first and falls back to the viewer-preview image protocol for view-only files.
   - For a Google Drive folder link/id (recursive download using the Google Drive OAuth token in the `keys` skill, automatic `.pdf`/`.docx`/`.xlsx`/`.pptx` extensions, and duplicate-filename disambiguation), use `doc-curation pdf drive-download-folder <folder-url-or-id> <out_dir> [--dry-run]` (`doc_curation::pdf::drive_viewonly::download_drive_folder`).
2. Save the PDF under an appropriate topic subdirectory of `/media/vvasuki/vData/text/granthasangrahaH/` when mounted.
   - Subdirs are e.g. `purANam/`, `stotram/`, `vedAH/`, `kAvyam/`, `AgamaH/`; pick the best-matching existing subdir and create a new one only when needed.
3. Use a meaningful `author_title.pdf` filename (see `curation_utils.file_helper.get_storage_name(SANSKRIT_TEXT, source_script=sanscript.IAST)`).

## Text Extraction and OCR

Hand off text extraction and OCR to the `text-extraction-ocr` skill:
- Always audit fonts/layout and attempt zero-OCR font-aware or content-stream text extraction (`PdfFontExtractor`, `PdfContentStreamExtractor`) first before falling back to OCR.
- Fall back to OCR (Google Drive OCR or Kaggle VLM/Tesseract per `text-extraction-ocr`) only when text extraction yields garbage or scans must be read visually:
  - no text layer, `GlyphLessFont` / noisy OCR, undecodable mojibake, broken layout, missing footnotes/accents, or dense `...[[??]]`.
- After `drive_ocr`, run `ocr_helper.assess_ocr_quality(...)`; escalate to Kaggle VLM OCR (`chitrapathak_ocr` / `datalab_ocr`; quota/platform mechanics: `remote-execution` skill) — or ask the user for confirmation — whenever `> 1 page per 5` needs visual recovery.
- Do **not** bulk-render PNGs locally for agent `read()` inspection (vision budget: see `AGENTS.md`).
- Skip image-only / `GlyphLessFont` PDFs when operating under a zero-OCR workflow.
- Retain any metadata returned by the `text-extraction-ocr` skill in the Markdown (notably `text_extraction_tools`, e.g. `["drive 20261206"]` or `["indic_transliteration_font 20261206"]`).

### Pending paid-LLM proofreading (default for demanding languages/scripts)

- Do not block an ingest on a paid-LLM proofread, and do not launch one by default.
- This applies whenever good paid-LLM judgement is needed, e.g.:
  - Grantha, Tamil, Kannada, Telugu, Malayalam, Bengali, or Oriya text;
  - dense Sanskrit śāstra, mixed-script pages, or column-scrambled OCR;
  - Vedic accent, doubtful `[[??]]` spans, or verse/commentary alignment needing semantic checks.
- Paid-LLM-heavy work left undone must be recorded, never silently claimed as done:
  - Add a `TODO: Pending` details block (`<details><summary>TODO: Pending</summary>`) at the top of the file, immediately after the `> **Source**:` line and before the body.
  - Mirror the same pending items in the directory `_index.md` when a directory page exists or is created for the work.
  - Name the source PDF, the OCR/extraction path, what deterministic/free-model work was done, and exactly what remains.
  - Remaining work typically includes: exhaustive contextual `[[OLD|NEW]]` proofreading, Sanskrit hyphenation spot-checks, verse alignment, accent checks.
- A free-model or deterministic cleanup pass may still be published, but only with that pending block retained.
- Stamp `proofreader` only for the pass actually performed; do not stamp a paid proofreader for pending work.
- Remove the `TODO: Pending` details block (file and `_index.md`) only when the pending paid/human pass is actually completed.

Example block (adapt the bullets to the work):

```markdown
<details><summary>TODO: Pending</summary>

Paid-LLM proofreading pending (do not treat as fully proofread).

- Source: `vv-pdfs:<path>.pdf`; OCR: Google Drive OCR.
- Done: deterministic cleanup only; Hindi/Kannada/Tamil prose left unhyphenated.
- Pending: exhaustive contextual proofread, doubtful-span resolution, verse alignment.
</details>
```

### Proofreading, Hyphenation, and Validation

Hand the extracted Markdown to the `proofreader-hyphenator` skill, and follow the `website` skill's placement and content conventions:
- Save images without text screenshots using descriptive Optitrans filenames, and keep neighboring `*_alt.md` / `private/` + `publish_date` conventions.
- Transliterate Tamil and Kannada to Devanāgarī (`unicode_script = "devanagari"`), and replace standalone `-+` lines with `_____` per `proofreader-hyphenator`.
- Hyphenate **Sanskrit only** (never English, Hindi, Kannada, or Tamil-origin prose/verses), and spot-check `doc-curation hyphenate` (`doc_curation::sanskrit::hyphenator::hyphene`) output before proofreading.
- Proofread with Gemini 4 Hydrogen (keeping concurrency ≤ 2 subagents within RAM budget) and record `proofreader = ["Gemini 4 Hydrogen"]` in frontmatter (maintaining `<details><summary>LLM proofreading state</summary>` in `_index.md` for multi-volume/multi-Kāṇḍa checkpoints and removing it upon completion).
  - If that paid pass is deferred, follow `Pending paid-LLM proofreading` above instead of stamping it.
- Validate every converted file and directory with `md_curation.content_processor.ocr_helper.audit_proofread_dir(..., strict_markers=True, check_headings=True)` and `audit_cross_file_pages(...)` before committing and pushing to the target `~/gitland/vishvAsa/` repository.

## Catalog Update

When output Markdown lands under `~/gitland/vishvAsa` and the source PDF is under `/media/vvasuki/vData/text/granthasangrahaH/`, hand the catalog update to the `archival-cataloging` skill: append **1 row per source book** pointing to its root page via `~/.cargo/bin/hugo-site md-to-site-path`, `~/.cargo/bin/hugo-site catalog source-path`, and `~/.cargo/bin/hugo-site catalog append`.

## Reporting

Report which steps ran, where the PDF was acquired/saved (if downloaded), which font/extraction tools (or OCR path) were used, where the Markdown output landed (with commit hash and audit status), and the `source_path` → `site_path` catalog row(s) added/pushed (with sheet row number confirmation).
Also report any `<details><summary>TODO: Pending</summary>` blocks left in files or directory `_index.md` files for deferred paid-LLM work.
