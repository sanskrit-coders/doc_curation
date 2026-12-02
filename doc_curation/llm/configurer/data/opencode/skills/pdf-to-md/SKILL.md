---
name: pdf-to-md
description: Converts PDFs to Markdown — extracts the text layer, OCRs when extraction yields garbage (via the ocr skill), proofreads, then hyphenates Sanskrit, and updates the source-to-site-page catalog. Use when a PDF must become a Markdown page.
---

Convert the PDF you are given to Markdown. Work in this order and skip a step when it is unnecessary.

1. **Acquire the PDF if needed.** If the source is a Google Drive share/view-only link (or bare file id), download it with `doc_curation.pdf.drive_viewonly.download_drive_pdf(...)` — it tries the direct download first and falls back to the viewer-preview image protocol for view-only files. Save the PDF under an appropriate topic subdirectory of `/media/vvasuki/vData/text/granthasangrahaH/` when that mount is available (e.g. `purANam/`, `stotram/`, `vedAH/`, `kAvyam/`; pick the best-matching existing subdir, create a sensible subdir only when needed). Use a meaningful filename (something like author_title.pdf, as is seen with other files in that location; also see `curation_utils.file_helper.get_storage_name(SANSKRIT_TEXT, source_script=sanscript.IAST)`).

2. **Text layer first.** Check the file with `pdfinfo`, then extract with `pdftotext`. If it yields clean prose in the right script, skip OCR.

3. **OCR when extraction is garbage, or when vision OCR is needed to decipher scans** — no text layer, mojibake, one word per line, wrong script, missing footnotes/accents, or page after page of `...[[??]]`. Hand the OCR (model choice and Drive/Kaggle execution) to the `ocr` skill rather than doing it here.

4. **Proofread, then hyphenate.** Hand the Markdown to the `proofreader-hyphenator` skill — it cleans up and corrects the text, then hyphenates the Sanskrit (including Sanskrit embedded in other-language text) once its fixes are settled.

5. **Update the spreadsheet catalog upon conversion.** When the output Markdown lands under `~/gitland/vishvAsa` (it backs a Hugo site) and the PDF is within `/media/vvasuki/vData/text/granthasangrahaH/` (currently mounted), hand the catalog update to the `archival-cataloging` skill (md_to_site_path/post_append_rows recipe there).


Report which steps ran, where the PDF was acquired/saved (if downloaded), what was OCR'd, where the Markdown output landed, and the `source_path` → `site_path` row added/pushed (with sheet row number / `Pending=add` confirmation).
