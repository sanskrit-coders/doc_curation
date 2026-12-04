---
name: text-extraction-ocr
description: Extracts text from PDFs and scans — first via font/content-stream decoders (doc_curation.pdf.font_decoder, PdfContentStreamExtractor, indic_transliteration.font_converter), falling back to OCR when extraction yields garbage or scans must be read visually (Google Drive OCR default via doc_curation.pdf.drive_ocr; custom Tesseract or bulk VLM OCR unattended on Kaggle GPU, never locally and never on Colab unless explicitly requested). Use whenever text must be extracted or OCR'd from a PDF or scan, whether standalone or as part of pdf-to-md.
---

Extract text from the PDF or scan you are given. Always inspect the embedded text layer and fonts first before falling back to OCR. Use `~/gitland/python_venv/bin/python` for all Python tools below.

## Text Extraction (Font-Aware & Content-Stream Decoders)

### 1. Audit PDF Fonts, Hidden Glyphs, and Layout
- Run `pdfinfo` / `pdftotext` for a quick sanity check on plain Unicode PDFs.
- Audit embedded fonts and producers with `doc_curation.pdf.book_extractor.inspect_pdf_fonts(pdf_path)` and `scan_decodable_pdfs(root_dir)`.
- **Stale / embedded OCR layers (`GlyphLessFont`, `HiddenHorzOCR`, `V6X_OCR`, or noisy OCR over page scans):** An existing text layer on a scanned PDF is very often old, low-accuracy, or drops diacritics/Indic conjuncts. Do **not** blindly trust an embedded OCR text layer — inspect sample pages, and whenever the embedded OCR is unsatisfactory, run **fresh OCR** (passing `detext=True` to `drive_ocr` so the stale embedded text layer is stripped before OCR and cannot fool the engine; or skip if strictly operating in a zero-OCR pass).
- Check for hidden non-empty glyphs mapped to `U+0020` (space) in broken `ToUnicode` CMaps (common in `Mangal`/`Latha` subsets) with `doc_curation.pdf.font_decoder.detect_hidden_space_glyphs(pdf_path)`.
- Detect pages with text lines converted to vector curves (invisible to text extraction, common in press PDFs) with `doc_curation.pdf.book_extractor.detect_vector_outlined_text_pages(pdf_path)`.
- Detect two-up spread layouts with `doc_curation.pdf.detector.detect_double_page_layout(...)` / `find_page_gutter(...)`.

### 2. Font-Aware Extraction (`doc_curation.pdf.font_decoder`)
- **`PdfFontExtractor` / `extract_pdf_text`** — primary extractor for Unicode, OpenType-PUA, and legacy Indic PDFs; dispatches spans automatically to `indic_transliteration.font_converter`:
  - **Devanāgarī OpenType & legacy fonts:** `Sanskrit2003` (OpenType GSUB PUA inversion), `Sanskrit98`/`Sanskrit99` (with cross-span 98+99 merging), `DV-TTSurekh`/`DV-TTVedic`/`SD-TTSurekh` (with cross-span DV+SD merging), `SHREE-DEV7` (both Win1252 and per-page MacRoman `/Differences` `SHREE-DEV-0701`), `APS-DV` (`APS-DV-Stardust`/`Prakash`/etc.), `Walkman-Chanakya` (901/905, with automatic `reattach_walkman_chanakya_overprints` for shifted `Ä`+`ï`/`õ` `ङ्क`/`ङ्ग` glyphs), Summit Indica `Chanakya`/`Natraj` (MacRoman), `KrutiDev`, and `ArialUnicodeMS` Devanāgarī GIDs (`0x1B43..0x1CF8`).
  - **Tamil & Grantha-Tamil legacy fonts:** `TAM` (`SaiIndira`, `TSCu_Paranar`, `TMNews`, etc.), `InaiKathir`/`InaiMathi`/`Mylai-Sri` (cross-span Type0 `flags & 4 == 0` vs. WinAnsi `flags & 4 != 0` merging), `e-Grantamil` (embedded `ToUnicode` + `FontFile2` `post` glyph names), `ArialUnicodeMS` Tamil GIDs (`0x1F8A..0x1FC6`), and `Latha` PDF heading ligatures (`0xA2..0xAF`).
  - **Roman IAST & supplemental fonts:** `Balaram`/`Tamal`/`ScaGaelic` (`decode_balaram_iast`), `TransIndicLS` (`decode_transindic_combining`), `MinionIndologist`/`TimesIndologist` (`decode_indologist_glyph_name`), LaTeX/OUP overprint diacritics (`reattach_tex_cm_overprints`, `reattach_latex_floating_accents`, `decode_latex_iast`), and supplemental `Deva` conjuncts (`decode_deva_supplemental`).
  - **Key options:** `normalize_rotation=True` (upright coordinates for rotated PageMaker/press-proof PDFs), `merge_same_y_tolerance=3.0`, `min_char_gap_space` (with Devanāgarī and Kannada combining-mark guards), `extract_logical_pages(...)` (automatic 2-up spread unwrapping).
- **`PdfContentStreamExtractor`** — use when `ToUnicode` CMaps are missing or corrupted (Type0 `Nirmala UI`, `Latha`, anonymized `Sanskrit2003` GIDs, Word CID-first `ArialUnicodeMS` with broken rakāra-vs-reph `/ToUnicode`, TeX `Velthuis-dvng` Type1 `/Encoding /Differences`, or `MinionIndologist` Type1 `/Differences`). Decodes raw PDF content streams via embedded font GSUB/outline signatures and `/Differences` tables, handles `q`/`Q` graphics-state save/restore, normalizes `/Rotate` (`90°`/`180°`/`270°`) and `/CropBox` 2-up booklet clipping, deduplicates fake-bold overprinting (`dedup_fake_bold=True`), and marks superscripts via median-baseline detection (`format_superscript=lambda s: f"[^{s}]"`).
- **Layout & cleanup helpers (`doc_curation.pdf.font_decoder` & `doc_curation.pdf.book_extractor`):**
  - `merge_same_y_lines`, `dedupe_overlapping_spans` & `dedupe_fake_bold_lines` (Word/LibreOffice drop-shadow & fake-bold overprinted title spans), `unwrap_two_up_lines`, `merge_orphan_superscript_lines`, `fold_overprinted_latin_diacritics`, `reattach_walkman_chanakya_overprints`, `reattach_tex_cm_overprints`, `reattach_latex_floating_accents`, `build_missing_tounicode_glyf_maps` (recovers TrueType subsets missing `/ToUnicode` by matching flattened `glyf` outlines against working subsets in the same PDF).
  - `doc_curation.pdf.book_extractor`: `BodyLine`, `ChapterSpec`, `split_lines_into_chapters` (monotonic chapter slicing with line-coverage checks), header/footer `y`-band filtering, and Sanskrit verse-line cleanup.
  - **Watermarks:** Use `filter_diagonal_watermark_lines(...)` (or pass `max_line_height=80.0` / `watermark_substrings=(...)` to `PdfFontExtractor`) so diagonal/overlay watermark spans (e.g., copyright banners spanning `> 80pt` vertically) are filtered *before* `merge_same_y_lines` and body lines near the vertical midpoint are never merged onto the watermark and dropped.
  - **Embedded Tamil quotes:** Transliterate Tamil to Devanāgarī with `aksharamukha.transliterate.process("Tamil", "Devanagari", ...)` (stripping `\u200c`/`\u200d`), and leave Tamil-origin Devanāgarī unhyphenated.

### 3. Adding New Font Decoders
- Pure font/script converters and their TOML glyph tables live in `indic_transliteration/font_converter/` (data in `indic_transliteration/font_converter/data/*.toml`); PDF-specific helpers live in `doc_curation/pdf/`.
- When adding or modifying a converter in `indic_transliteration`, bump `setup.py`, wait for GitHub Actions CI + PyPI publication, bump `doc_curation/requirements.txt`, and run `pytest tests/pdf/font_decoder_test.py tests/optional_deps_test.py` plus `scripts/verify_clean_ci.py`.

## OCR Fallback

Fall back to fresh OCR whenever text extraction yields garbage or scans must be read visually — no text layer, an old/unsatisfactory embedded OCR layer (`GlyphLessFont`, `HiddenHorzOCR`, `V6X_OCR`, or visible OCR errors over scanned pages), mojibake from an undecodable font, one word per line, wrong script, missing footnotes/accents, or dense `...[[??]]`. When a PDF already carries an unsatisfactory embedded OCR layer, strip it first (`detext=True` in `drive_ocr`, or render page images directly for VLM OCR) so stale embedded text does not corrupt fresh OCR.

In case you have a 2-page scan, or multi-column pages, consider splitting before OCR (use and modify as needed `doc_curation.pdf.splitter` for splitting two-up scanned PDFs into single pages, or `doc_curation.md.content_processor.ocr_helper.split_two_column_image` / `split_two_column_images` for cropping two-column page images around the whitespace gutter).

**Default: Google Drive OCR via `doc_curation`'s `pdf/drive_ocr`.** OCR yourself only if explicitly directed otherwise — never run custom OCR jobs on the local machine.

Split large PDFs into small chunks before OCR — Drive's OCR quality degrades on long files:

```python
from doc_curation.pdf import drive_ocr

drive_ocr.split_and_ocr_all(dir_path=..., small_pdf_pages=10, file_pattern=r"(?!.*-double\.pdf$)[^_].*\.pdf")
```

- `split_and_ocr_all(dir_path=...)` handles a whole directory; `split_and_ocr_on_drive(pdf_path=...)` a single file.
- `small_pdf_pages` defaults to 25; pass 10 for better Drive OCR quality on dense or long books.
- `detext=True` strips an existing text layer first — text in the input can fool the OCR. It defaults to `False` in `split_and_ocr_all` and `None` in `split_and_ocr_on_drive`; leave it unset when the text layer is sound.
- `google_key` defaults to the local `ocr_app_oauth.json`; OCR fails when that credential is missing or unauthorized.
- Segment files, tmp intermediates and `clear_tmp_files(base_dir=...)` cleanup live beside the source PDFs.

## Special tools — custom / bulk VLM OCR (Kaggle)

Run custom or Kaggle VLM OCR when explicitly directed or when Drive/PDF extraction needs vision OCR. Custom (Tesseract, Kraken) and VLM OCR batch jobs run **unattended on a Kaggle GPU** (`NvidiaTeslaT4`, `2×T4`), never on the local machine.

- **Rely on Kaggle — do NOT use Google Colab unless the user explicitly asks for Colab.** Colab requires manual user intervention (opening the notebook, selecting a GPU runtime, mounting Drive, clicking Run all) and dies on ~90 min idle / ~12 h. Keep remote GPU jobs unattended on Kaggle.
- **Kaggle dataset readiness rule:** After `kaggle datasets create` / `version`, always wait until `kaggle datasets status <owner/slug>` reports `ready` **before** calling `kaggle kernels push` (pushing while the dataset is still processing can wedge the kernel in `QUEUED` while holding one of the 2 concurrent batch GPU slots).

### Choosing an open-weights vision / OCR model (ordered by empirical benchmark)

Evaluated head-to-head on 7 hard Mahābhāṣya pages (`doc_curation_projects/vyaakaraNa/ocr_eval_kaggle/` — 2 pure Devanāgarī Sanskrit+Hindi+footnote pages from Charudev Shastri, 5 mixed English+IAST+inline Devanāgarī+Vedic-accent+Tamil+footnote pages from Subrahmanya Sastri Vol. I, on Kaggle `2×T4`):

| Model | Overall CER | Pure Deva | Mixed Eng+Deva | Inline Deva | Tamil | IAST Recall | Vedic Svara | Speed (`T4`) | Best Use |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| **`datalab-to/surya-ocr-2`** (`0.65B`, `1×T4`) | **3.44%** | **2.61%** | **3.93%** | **4.80%** | **8.57%** | 32% | 0% | 133 s (HF) | **#1 general multi-script VLM** (zero loops, best inline Deva + Tamil) |
| **`datalab-to/chandra-ocr-2`** (`5.3B`, `2×T4`, 1st-pass) | **3.41%** | **2.32%** | 4.07% | 9.34% | 50.48% | **85%** | 0% | 344 s (HF*) | **#1 when IAST + Devanāgarī + layout all matter** (*must use `chandra-ocr`/`vllm` or dedup bbox wrap-around) |
| **Google Drive OCR** (`drive_ocr`, cloud) | 4.77% | 5.42% | 4.38% | 7.32% | **8.57%** | 25% | **10%** | **2.9 s** | **Default first pass** (45× faster, zero GPU quota) |
| **`MuseMesh/sansar-ocr-2b`** (`2.2B`, `1×T4`) | *fail mixed* | **2.61%** | 269.95% | fail | 100% | 3% | 0% | 127 s (Deva) | **Pure printed Devanāgarī Sanskrit/Hindi ONLY** |
| **`tadeva-maNipravALa-ocr`** (`script_cls.pt` + Drive OCR) | **3.89%** *(3/7)* / **0.37%** *(Maṇipr.)* | **3.50%** | 5.41% *(p087)* | 9.39% *(p087)* / **0.37%** *(Maṇipr.)* | **7.62%** *(p087)* / **0.37–0.67%** *(Maṇipr.)* | 60% *(p087)* | 0% | **~5 s** *(~1.3 faux pp)* | **#1 bulk Devanāgarī + Tamil Maṇipravāḷa** (intra-word `dev↔tam` splits; beats Drive on pure Deva & all open/cloud on Tamil; zero GPU OCR) |
| **`Qwen3-VL-30B-A3B` / `8B`** (`llama-server`) | 7.56–8.39% | 7.27–10.30% | 7.24–7.73% | 17.3–22.6% | 36–100% | **82–92%** | 0% | **37–55 s** | **English + IAST diacritics & footnote/layout diff QA** (`Q4_K_M` min) |
| **`PaddlePaddle/PaddleOCR-VL-1.5`** (`0.9B`, `1×T4`) | 52.84% | 47.98% | 55.77% | 133% | 97.14% | 36% | 0% | 2,459 s | **Avoid** on Sanskrit/Indic (severe `ॐ`/Tamil hallucination loops) |

**Selection order:**

1. **Default first pass — Google Drive OCR (`doc_curation.pdf.drive_ocr`):** At `2.9 s/page` and `4.77%` overall CER (with zero GPU quota), always try `drive_ocr` first (`small_pdf_pages=10`). Escalate to Kaggle VLM OCR when Drive drops short inline Devanāgarī inside English prose, strips Roman IAST diacritics, or struggles on degraded scans.
2. **#1 General multi-script Indic + English + layouts — [`datalab-to/surya-ocr-2`](https://huggingface.co/datalab-to/surya-ocr-2)** (`~0.65B`, `qwen3_5`, OpenRAIL, `1×T4`):
   - Best out-of-the-box open-weights VLM overall (`3.44%` CER, `0` repeat loops): beats Drive OCR by >2× on pure Devanāgarī (`2.61%` vs `5.42%`), leads on inline Devanāgarī inside English (`4.80%`), preserves footnotes & layout blocks (`<div data-label=... data-bbox=...>`), and ties Drive on Tamil (`8.57%`) without script hallucinations.
   - *Limits & runtime:* Drops many Roman IAST macrons/underdots (`ā` → space, `32%` IAST recall) and Vedic accents (`0%`). Raw HF `transformers` without `causal_conv1d`/`vllm` runs at `~133 s/page` on `T4`; serve via `vllm` / `surya-ocr` when batching large books.
3. **#2 Mixed English + Roman IAST + Devanāgarī + complex layouts — [`datalab-to/chandra-ocr-2`](https://huggingface.co/datalab-to/chandra-ocr-2)** (`~5.3B`, `qwen3_5`, OpenRAIL, `2×T4`):
   - Highest first-pass accuracy on pure Devanāgarī (`2.32%` CER) and strong mixed English+IAST+Devanāgarī (`4.07%` CER, `85%` IAST recall — far ahead of `surya-ocr-2`'s `32%`).
   - *Critical caveats:* In naive HF `transformers` greedy decoding (`do_sample=False`), it wraps back to the top of the page and loops until `max_new_tokens` on every page (`320–455 s/page`); **always** run via the official `chandra-ocr` (`vllm` / `chandra.model.hf.generate_hf`) harness or stop/deduplicate on repeated `data-bbox`/block prefixes. On trilingual pages containing Tamil, watch for Sanskrit Devanāgarī lines bleeding into Tamil script (`50.5%` Tamil CER).
4. **#3 Pure printed Devanāgarī Sanskrit/Hindi books — [`MuseMesh/sansar-ocr-2b`](https://huggingface.co/MuseMesh/sansar-ocr-2b)** (`2.2B` `Qwen/Qwen3.5-2B`, `CC BY-NC 4.0`, `1×T4`):
   - Tied #1 on pure Devanāgarī (`2.61%` CER on Charudev Sanskrit+Hindi; `1.05%` median letter CER on 54 held-out Archive.org Sanskrit pages) with ready-to-use `doc_curation.pdf.ocr.sansar_ocr` (`revision="v0.1.0"`, `ocr_page.py` trims outer margins and resizes to `<= 1,800,000` px; split two-up / two-column scans first; `~115–130 s/page` in HF `bfloat16` on `T4` without `causal_conv1d`/`flash-linear-attention`; `load_sansar_ocr_results()` flags `has_repeat_loop`).
   - *Strict scope:* **Pure printed Devanāgarī ONLY.** Never run on English-mixed, IAST, or Tamil scans — it hallucinates Sanskrit Devanāgarī over English/Tamil and hits endless `max_new_tokens=3072` repeat loops (`270%` CER on Subrahmanya Sastri). Also frequently omits running heads, page numbers, footnotes, and Vedic accents (`0%`).
5. **Bulk Devanāgarī + Tamil Maṇipravāḷa (especially intra-word script switching) — [`~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr`](~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr) (`tadevaOCR`):**
   - Purpose-built production pipeline (`training/scripts/script_cls/pipeline.py` + `training/local/script_cls.pt`, 48×48 patch CNN at `0.9921` real-page accuracy) for mixed Devanāgarī + Tamil books with intra-word script transitions (`श्रियःபதியாய்`, `पुरुषार्थलाभத்தில்`, `अर्थத்தை`) where unsplit Google Drive OCR collapses (`0.435` block CER), `sansar-ocr-2b` fails, and `chandra-ocr-2` bleeds Sanskrit into Tamil.
   - *How it works:* pitch-based recursive line segmentation → patch script classification + ink-free intra-word `dev↔tam` splitting → same-script phrase-strip faux pages (`#T01..#T40` + 6-consonant script anchors `கஙசஞடண` / `कखगघङच` on narrow rows) → parallel `text/plain` Google Drive OCR (`drive_ocr_images.py`) with missing-tag retry → fault-tolerant line & `---` section-rule reassembly (`[[Pnnn]]`).
   - *Benchmarks:*
     - *Lakṣmy-upāyatva-dīpa* (printed p. 142 / PDF p. 170, 1,339 chars, mixed Tamil commentary with inline & intra-word Devanāgarī `सामान्यकारणமே`): **`0.37%` CER (`5/1,339` edits, `~5 s/page` CPU + Drive)** — near-parity with paid **`Gemini 4 Neon`** (**`0.00%`**, `0/1,339`) and **`Gemini 4 Hydrogen`** (**`0.30%`**, `4/1,339`), beating **`Muse (muse-wonder-1.0)`** (`2.09%`), **`Gemini 3.5 Flash`** (`4.41%`), **`Gemini 3.5 Flash Lite`** (`7.09%`), **`Gemini 3 Flash Preview`** (`8.66%`), **`Muse (muse-ember-1.0)`** (`8.96%`), **`PaddleOCR-VL-1.5`** (`9.78%`), **`Qwen3-VL-30B-A3B`** (`15.83%`), single-image Drive OCR (`17.85%`), and unsplit PDF Drive OCR (`75.58%`).
     - *Mahābhāṣya 3-page subset* (`charu_p011_pas.png`, `charu_p012_svara.png`, `sub_p087_tamil.png`, scored via `score_eval.py`): **`3.89%` overall CER (`198/5,094`)**, **`3.50%` pure Devanāgarī** (`142/4,058`, beating unsplit Drive's `5.42%`), **`5.41%` mixed (`sub_p087`)**, **`9.39%` inline Devanāgarī**, and **`7.62%` Tamil** (`8/105`, #1 open/cloud ahead of `surya-ocr-2` / Drive `8.57%` and `chandra-ocr-2` `50.48%`); `60%` IAST recall (`6/10`), `0%` Vedic svara.
     - *Rahasya-traya-sāra* (`RTS_sb_01` camera-photographed Maṇipravāḷa blocks): `0.112` block CER (**3.9× better** than unsplit Drive `0.435`, **2.1× better** than Kraken `devTamCharsOCR` `0.238`, **2.0× better** than script-split Tesseract `0.227`); **`0.67%` diplomatic CER (`16/2,374`, `0.80%` with spaces)** on flat 300-DPI five-commentary `p00029`; `100%` (`568/568`) first-pass tag recovery on Vol. 1 pilot (`p00029..p00055`); deployed across all 4 *Rahasya-traya-sāra* 5-commentary volumes (`2,970` PDF pages, `57,150+` intra-word mixed tokens via `training/scripts/script_cls/ocr_5comm_kaggle.py --push --monitor`).
   - *Gotchas:* **Never** pass the retired `--word-classifier training/local/script_sep.pt` or `word_cls.pt` (let `pipeline.py` use the default `training/local/script_cls.pt`), and never feed isolated wordwise crops to Drive OCR (context starvation drops 76–100% of Devanāgarī). Scope is Devanāgarī + Tamil only (not English/IAST).
   - *CLI:*
     ```bash
     ~/gitland/python_venv/bin/python ~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr/training/scripts/script_cls/pipeline.py \
       --pdf /path/to/book.pdf --pages 29,32,35 --out /path/to/out --workdir /path/to/work --md-dir /path/to/md --page-offset 16
     ```
6. **#4 English + Roman IAST scholarly text, footnote/layout diff QA — `Qwen/Qwen3-VL` (`llama-server`):**
   - Via `doc_curation.pdf.ocr.qwen_vl` (`infer_qwen_vl.py`) or `doc_curation/llm/proofreader/kaggle_jobs/infer_vlm_footnotes.py` (`unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF` `Q4_K_M` on `2×T4` at `~39–125 s/page`; `unsloth/Qwen3-VL-8B-Instruct-GGUF` `Q4_K_M` on `1×T4` at `~55 s/page`).
   - Best Roman IAST diacritic fidelity (`82–92%` recall) and fast `llama-server` throughput — ideal for **English+IAST verification, footnote recovery, and scan-diff QA**, **not** primary Devanāgarī (`7.3–10.3%` pure / `17–23%` inline CER) or Tamil (`36%` at `8B Q4_K_M`). **Never quantize below `Q4_K_M` on Indic scans** (`30B UD-Q2_K_XL` hallucinated Devanāgarī over Tamil = `100%` CER). (`diabolic6045/Sanskrit-Qwen2.5-VL-7B-Instruct-OCR` reports `13.6%` CER on HF and is superseded by `surya-ocr-2` / `sansar-ocr-2b`.)
7. **Historical manuscripts, graphic Vedic svaras, & cloud fallbacks:**
   - *Curved-baseline Devanāgarī manuscripts:* `tadad/midf-sanskrit-ocr` (Kraken BLLA v1.2 + PP-OCRv6, `3.45%` CER on `M00638`).
   - *Printed Vedic svaras:* **All open-weights VLMs scored `0%` on Vedic accent marks** — always use `doc_curation.pdf.ocr.vedic_accent_cv` for printed udātta/svarita bars (`|`, `||`) and anudātta underlines (`_`).
   - *Hosted fallbacks:* `doc_curation.pdf.google_vision_pdf` or proprietary **Sarvam Vision** API (22 Indian languages + English; no open weights).
8. **Avoid for Sanskrit / mixed Indic — `PaddlePaddle/PaddleOCR-VL-1.5` (`0.9B`, Apache-2.0):**
   - **Do not use on Sanskrit or mixed Indic scans.** Despite its small size, in HF `transformers` `bfloat16` on Kaggle `T4` it averaged `2,459 s/page` (`41 min/page`) and `52.84%` overall CER — repeatedly entering 80-minute hallucination loops (emitting `ॐ` ×1,500 on Devanāgarī pages and Tamil gibberish on non-Tamil pages) and severely mangling Devanāgarī conjuncts even on non-looping pages (`248–635 s/page`).

### Token-limited / paid vision models (Gemini vs. Muse — ordered by empirical benchmark)

Evaluated on the **same 7 hard Mahābhāṣya pages** (`doc_curation_projects/vyaakaraNa/ocr_eval_kaggle/`). Use these for **targeted hard pages, Vedic-accented scans, or paragraph-level repair** (`doc_curation.pdf.ocr.gemini_repair` sends only garbled paragraphs) rather than burning token/window quotas on bulk 500-page books (use `drive_ocr` or Kaggle `datalab_ocr` for bulk):

| Rank | Model | Cost / Quota | Overall CER | Pure Deva | Mixed Eng+Deva | Inline Deva | Tamil | IAST Recall | Vedic Svara | Speed | Best Use & Caveats |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | **`Gemini 4 Neon`** (`gemini-4-neon` / Antigravity `agy`) | `$3/$15` per 1M (or Antigravity quota) | **1.03%** | **1.16%** | **0.95%** | **0.35%** | 2.86% | **100%** | **100%** | ~8 s/pg | **Default Gemini Vision choice & ONLY Gemini model superior to `tadevaOCR`** (`0.00%` *Lakṣmy*, `0.41%` *5-ṭīkā*, `100%` Vedic svara). |
| 2 | **`Gemini 4 Hydrogen`** (`gemini-4-hydrogen` / Antigravity) | `$1.50/$7.50` per 1M (half of Neon) | **1.44%** | 2.17% | 1.01% | **0.35%** | **0.00%** | **100%** | **96%** | ~6 s/pg | *Lakṣmy* `0.30%` CER (`0.37%` `tadevaOCR`); use Neon instead for Gemini Vision. |
| 3 | **`Muse (muse-wonder-1.0)`** (`muse exec --image … --json`) | Subscription 5-hr rolling window (very tight) | **1.53%** *(4/7, dedup)* | **1.95%** | **0.77%** | **0.32%** | 1.90% | **100%** | **0%** | ~23–53 s/pg | **Near-Neon accuracy on non-Vedic pages** (beats Hydrogen on pure Deva & mixed), **but** `0%` Vedic svara, exhausts 5-hr window in ~5 dense pages (`429`), and plain stdout can print text twice on long pages (use `--json` → `run_terminal.text`). |
| 4 | **`Gemini 3 Flash Preview`** (`gemini-3-flash-preview`) | Free-tier rotated keys (AI Studio) | 2.55% *(1/7 Deva)* | 2.55% | — | — | — | — | — | backoff-bound | Avoid for OCR/repair when `Neon` is available (`8.66%` raw / `4.41%` repair on *Lakṣmy*, far worse than `tadevaOCR`, and can loop/duplicate paragraphs). Only a fallback when `gemini-4-neon` has `limit: 0` on free AI Studio keys. |
| 5 | **`Muse (muse-ember-1.0)`** | Same Muse rolling window | 2.90% *(1/7)* | — | 2.90% | 3.97% | 10.48% | 90% | 0% | ~21 s/pg | Measurably weaker on Indic/Tamil while burning the same tight Muse window — prefer `muse-wonder-1.0` when using Muse. |
| 6 | **`Gemini 3.5 Flash Lite`** (`gemini-3.5-flash-lite` / Antigravity) | `$0.30/$2.50` per 1M (10× cheaper than Neon) | 3.50% | 5.13% | 2.52% | 4.85% | 15.24% | 80% | 40% | ~5 s/pg | Weak on Devanāgarī (`5.13%`) & Tamil (`15.24%`, `7.09%` on *Lakṣmy*); Kaggle `surya-ocr-2`/`sansar-ocr-2b` (`2.61%`) and `tadevaOCR` (`0.37%`) beat it for free. |

**Gemini vs. Muse decision guide:**

1. **Whenever using Gemini Vision — always use `Gemini 4 Neon` (`agy --model gemini-4-neon-low` / `doc_curation.pdf.ocr.gemini_repair` `--backend agy` or paid `gemini-4-neon`):** `Gemini 4 Neon` is the **only Gemini Vision model superior to `tadevaOCR`** (`0.00%` on *Lakṣmy* vs. `0.37%` `tadevaOCR`, `0.41%` on 5-ṭīkā `p00029`, `1.03%` on *Mahābhāṣya*, and `100%` Vedic svara). Do **not** use `gemini-3-flash-preview`, `3.5-flash`, `3.5-flash-lite`, or `4-hydrogen` for Gemini Vision OCR/repair when `Neon` is available (`gemini-3-flash-preview` has `8.66%` raw / `4.41%` repair CER on *Lakṣmy* and can duplicate blocks; `4-neon` has `limit: 0` on free AI Studio keys so invoke it via `agy` or a paid key).
2. **Bulk baseline first, `Neon` only for targeted hard pages/paragraphs:** For bulk 500-page books, run `tadevaOCR` (Maṇipravāḷa), `drive_ocr`, or Kaggle `datalab_ocr` (`surya-ocr-2` / `chandra-ocr-2` / `sansar-ocr-2b`) first, and send only genuinely garbled spans or Vedic-accented pages to `Gemini 4 Neon`.
3. **Vedic-accented scans (`॒`/`॑`) — `Gemini 4 Neon` (`100%` svara):** `Muse` and all open-weights VLMs scored `0%` on Vedic svaras; `Gemini 4 Neon` (`100%`) is the gold standard.
4. **Muse (`muse-wonder-1.0`) — targeted non-Vedic hard pages only:** Matches or edges `Gemini 4 Hydrogen` on clean non-Vedic Devanāgarī (`1.95%`) and mixed English+IAST+Devanāgarī (`0.77%`), **but** hits `429 Subscription quota exhausted` after ~5 dense image OCR pages in a 5-hour window, drops Vedic accents (`0%`), and runs slower (`23–53 s/pg`). Always invoke with `--json --disable-shell --disable-write --approval-mode never` and extract `run_terminal.text` (plain stdout can duplicate long pages). Skip `muse-ember-1.0` (weaker on Indic/Tamil on the same quota) and do not use Muse for bulk OCR.

### Kaggle execution

**Recommended (`surya-ocr-2` / `chandra-ocr-2` via `doc_curation.pdf.ocr.datalab_ocr`):**
Tries `vllm` first on Kaggle `2×T4` for fast `qwen3_5` inference and automatically falls back to HF `transformers>=5.18` with bbox/block-repeat deduplication; `export` strips `Page-Header`/`Page-Footer` layout blocks automatically:

```bash
# 1. stage pages + push dataset (waits automatically until dataset status is 'ready')
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.datalab_ocr stage \
  --model surya --doc-id my_book --source /path/to/book.pdf --pages 12-50 \
  --staging-dir /tmp/datalab_stage --push
# (pass --model chandra when Roman IAST diacritics + Devanāgarī + layout all matter)

# 2. push GPU kernel & pull results
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.datalab_ocr push-kernel --kernel-dir /tmp/datalab_kernel
~/.local/bin/kaggle kernels status vishvasvasuki/datalab-ocr-infer
~/.local/bin/kaggle kernels output vishvasvasuki/datalab-ocr-infer -p /tmp/datalab_out

# 3. export clean Markdown (headers/footers stripped via layout labels)
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.datalab_ocr export \
  --jsonl /tmp/datalab_out/datalab_ocr_results.jsonl --dest /path/to/output.md --title "My Book"
```

**Pure printed Devanāgarī Sanskrit (`sansar-ocr-2b` via `doc_curation.pdf.ocr.sansar_ocr`):**

```bash
# 1. stage pages + push the dataset; 2. stage/push the GPU kernel; 3. pull results
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr stage \
  --doc-id my_book --source /path/to/book.pdf --pages 12,13 \
  --staging-dir /tmp/sansar_stage --push
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr push-kernel --kernel-dir /tmp/sansar_kernel

~/.local/bin/kaggle kernels status vishvasvasuki/sansar-ocr-2b-infer
~/.local/bin/kaggle kernels output vishvasvasuki/sansar-ocr-2b-infer -p /tmp/sansar_out
```

### Colab execution (only if explicitly requested by the user)

Do **not** package or upload Colab notebooks by default (Colab requires manual user intervention). Only use `doc_curation.remote_jobs` / `--colab` when the user explicitly asks to run interactively on Colab:

```bash
# stage + zip + notebook (add --drive-upload to put both in Drive via curation_utils.google.drive)
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr stage \
  --doc-id my_book --source /path/to/book.pdf --pages 12,13 \
  --staging-dir /tmp/sansar_stage --colab --drive-upload

# …or package a batch staged earlier (e.g. for Kaggle)
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr package-colab \
  --staging-dir /tmp/sansar_stage --drive-upload
```

- This writes `sansar_ocr_batch.zip` + `sansar_ocr_colab.ipynb`; open the notebook in Colab (**Runtime → Change runtime type → T4 GPU**), make the zip available (Drive copy from `--drive-upload`, or drag it into the **Files** pane), and **Run all**. The notebook gates on `nvidia-smi`/`torch.cuda.is_available()`, unpacks to `/content`, runs `infer_sansar_ocr.py … --resume` with `--out-dir` under `MyDrive/sansar_ocr/<batch>` (so finished pages survive a disconnect), then zips the results as `<batch>_results.zip` into `MyDrive/sansar_ocr/` and offers a download.
- `infer_sansar_ocr.py` is platform-neutral (manifest auto-discovered under `/kaggle/input`, `/content`, `/content/drive/MyDrive`, or given explicitly; `--out-dir` defaults to `/kaggle/working` or cwd) and flushes one JSONL row per page, so a dropped session resumes without redoing GPU work.
- Load results locally with `load_colab_results_zip("/path/<batch>_results.zip")` (or `load_sansar_ocr_results(jsonl)`), which also tags `has_repeat_loop`.
- The zip/notebook/Drive plumbing is shared: `doc_curation.remote_jobs` (`zip_batch`, `build_colab_notebook`, `prepare_colab_batch`, `unpack_results`). Reuse it for any new Colab job instead of writing another notebook generator; the proofreader batch (`kaggle_runner.prepare_colab_batch` / `apply_colab_results`) already does.
- The same pattern covers Qwen3-VL: `python -m doc_curation.pdf.ocr.qwen_vl stage … --colab --drive-upload` (or `package-colab`) writes `qwen_vl_batch.zip` + `qwen_vl_colab.ipynb`; `infer_qwen_vl.py` takes `--out-dir`/`--resume` and drops to the 8B model on a single T4. `doc_curation.pdf.ocr.qwen_vl.load_colab_results_zip()` loads its results.
- Other bulk VLM/`llama.cpp` footnote jobs (`doc_curation/llm/proofreader/kaggle_jobs/infer_vlm_footnotes.py`) now find a staged `audit_manifest.json` under `/content` too, but their tensor split is tuned for **2×T4** — Colab's single free T4 is not a drop-in substitute; keep those on Kaggle.

### Remote execution rules (Kaggle & Colab)

- Keep run scripts, dataset staging and a short README with kernel/dataset IDs and commands **in the project**, not only in `/tmp` — `/tmp` is wiped on session restart.
- For Tesseract jobs, install dependencies inside every run: `poppler-utils` for `pdf2image`, and language data via `tessdata_best/<lang>.traineddata` when apt lacks it (e.g. `tesseract-ocr-san`); confirm with `tesseract --list-langs`.
- Run CPU/Tesseract OCR **sequentially**. On a 4-vCPU remote box, 4 workers turn a 7 s page into a >120 s timeout — parallelism is a pessimisation for OCR.
- Wrap each page in `subprocess.run(..., timeout=…)` (or flush each VLM page row immediately to JSONL/text) so one pathological scan cannot hang the session and partial results survive.
- Kaggle publishes no logs or outputs until a kernel finishes, so `RUNNING` says nothing about progress. Prefer several short, targeted runs over one long one, and print per-chunk progress lines.
- Colab: confirm the GPU runtime *before* loading weights (`!nvidia-smi`, `torch.cuda.is_available()`) — the default runtime is CPU and the run wastes the session. Mount Drive **before** the batch so output survives; `/content` and any pip installs are lost each session. Free tier limits are ~90 min idle and ~12 h total, so stage fewer pages per session and resume from the JSONL rather than restarting.
- Colab free tier also throttles/refuses GPU allocation at busy times; if `nvidia-smi` fails repeatedly, switch to Kaggle or retry later instead of retrying the OCR loop.
- If a bulk job stalls twice, stop retrying. Count exactly which pages are actually needed and OCR only those.

## Report

Report the tool used (pdf text extraction, drive OCR or custom), the input paths, where the text output landed, and anything skipped or left ambiguous.  
For remote GPU jobs say which platform ran it (Kaggle kernel id / Colab session), where the batch zip and results zip live, and whether any page was left un-OCR'd or resumed.
