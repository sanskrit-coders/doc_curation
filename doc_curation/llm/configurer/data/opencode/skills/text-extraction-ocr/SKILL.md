---
name: text-extraction-ocr
description: Extracts text from PDFs and scans — first via font/content-stream decoders (doc_curation::pdf::font_decoder, PdfContentStreamExtractor), falling back to OCR when extraction yields garbage or scans must be read visually (Google Drive OCR by default; custom or bulk VLM OCR on Kaggle with Colab fallback when quota is exhausted, and vice versa — never locally; platform/quota mechanics in the remote-execution skill). Use whenever text must be extracted or OCR'd from a PDF or scan, standalone or as part of pdf-to-md.
---

Extract text from the PDF or scan you are given. Always inspect the embedded text layer and fonts first before falling back to OCR. Use `~/gitland/python_venv/bin/python` for all Python tools below.

## Text Extraction (Font-Aware & Content-Stream Decoders)

### 1. Audit PDF Fonts, Hidden Glyphs, and Layout
- Run `pdfinfo` / `pdftotext` for a quick sanity check on plain Unicode PDFs.
- Audit embedded fonts and producers with `doc-curation pdf inspect-fonts <pdf>` / `doc-curation pdf scan-decodable <dir>` (`doc_curation::pdf::font_decoder`).
- **Stale / embedded OCR layers (`GlyphLessFont`, `HiddenHorzOCR`, `V6X_OCR`, or noisy OCR over page scans):**
  - An existing text layer on a scanned PDF is very often old, low-accuracy, or drops diacritics/Indic conjuncts.
  - Do **not** blindly trust an embedded OCR text layer — inspect sample pages, and whenever the embedded OCR is unsatisfactory, run **fresh OCR** (passing `detext=True` to `drive_ocr` so the stale embedded text layer is stripped before OCR and cannot fool the engine; or skip if strictly operating in a zero-OCR pass).
- Check for hidden non-empty glyphs mapped to `U+0020` (space) in broken `ToUnicode` CMaps (common in `Mangal`/`Latha` subsets) with `doc_curation::pdf::font_decoder::detect_hidden_space_glyphs`.
- **Faux-bold / overprint stuttering (`word\nword\nword`, `: : : :`, repeated English phrases, broken Devanāgarī conjunct/mātrā wraps):**
  - Word/LibreOffice/press PDFs frequently fake boldface by overprinting the same glyph/word 2×–4× at a slight `x`/`y` offset, causing naive `pdftotext`/PyMuPDF dumps to stutter (`धर्मस्य\nधर्मस्य\nधर्मस्य`, `कालनियम: : : :`, `it is not that...` × 3).
  - Run `md_curation.content_processor.ocr_helper.detect_faux_bold_stuttering(sample_text)` during audit:
  - When extracting from the source PDF, **switch immediately** from `pdftotext` to geometric deduplication: `PdfFontExtractor` with `dedupe_overlapping_spans` / `dedupe_fake_bold_lines` or `PdfContentStreamExtractor(..., dedup_fake_bold=True)`.
  - When repairing already-extracted text where the source PDF is unavailable, run `md_curation.content_processor.ocr_helper.clean_faux_bold_stuttering(text)` (collapses faux-bold punctuation, 3×+ token/newline-2× repeats, 3+-word phrase stutters, and broken Devanāgarī conjunct/mātrā wraps while preserving genuine single-line 2× Sanskrit *vīpsā* like `यदा यदा`).
- Detect pages with text lines converted to vector curves (invisible to text extraction, common in press PDFs) with `doc_curation::pdf::book_extractor::detect_vector_outlined_text_pages`.
- Detect two-up spread layouts with `doc_curation::pdf::detector::{detect_double_page_layout,find_page_gutter}`.

### 2. Font-Aware Extraction (`doc_curation::pdf::font_decoder`)

#### `PdfFontExtractor` / `extract_pdf_text`

- Primary extractor for Unicode, OpenType-PUA, and legacy Indic PDFs; dispatches spans automatically to `indic_transliteration.font_converter`.

##### Devanāgarī OpenType & legacy fonts

- `Sanskrit2003` (OpenType GSUB PUA inversion).
- `Sanskrit98`/`Sanskrit99` (with cross-span 98+99 merging).
- `DV-TTSurekh`/`DV-TTVedic`/`SD-TTSurekh` (with cross-span DV+SD merging).
- `SHREE-DEV7` (both Win1252 and per-page MacRoman `/Differences` `SHREE-DEV-0701`).
- `NeoDevanagari` (`NeoNatraj`/`NeoYogesh`/`NeoShridhar`/`NeoNilesh`, Symbol-PUA `0xF020..0xF0FF` via `decode_neo_devanagari`).
- `APS-DV` (`APS-DV-Stardust`/`Prakash`/etc.).
- `Walkman-Chanakya` (901/905, with automatic `reattach_walkman_chanakya_overprints` for shifted `Ä`+`ï`/`õ` `ङ्क`/`ङ्ग` glyphs).
- Summit Indica `Chanakya`/`Natraj` (MacRoman), `KrutiDev`, and `ArialUnicodeMS` Devanāgarī GIDs (`0x1B43..0x1CF8`).

##### Tamil & Grantha-Tamil legacy fonts

- `TAM` (`SaiIndira`, `TSCu_Paranar`, `TMNews`, etc.).
- `InaiKathir`/`InaiMathi`/`Mylai-Sri` (cross-span Type0 `flags & 4 == 0` vs. WinAnsi `flags & 4 != 0` merging).
- `e-Grantamil` (embedded `ToUnicode` + `FontFile2` `post` glyph names).
- `ArialUnicodeMS` Tamil GIDs (`0x1F8A..0x1FC6`).
- `Latha` PDF heading ligatures (`0xA2..0xAF`).

##### Roman IAST & supplemental fonts

- `Balaram`/`Tamal`/`ScaGaelic` (`decode_balaram_iast`).
- `TransIndicLS` (`decode_transindic_combining`).
- `MinionIndologist`/`TimesIndologist` (`decode_indologist_glyph_name`).
- LaTeX/OUP overprint diacritics (`reattach_tex_cm_overprints`, `reattach_latex_floating_accents`, `decode_latex_iast`).
- Supplemental `Deva` conjuncts (`decode_deva_supplemental`).

##### Key options

- `normalize_rotation=True` (upright coordinates for rotated PageMaker/press-proof PDFs).
- `merge_same_y_tolerance=3.0`.
- `min_char_gap_space` (with Devanāgarī and Kannada combining-mark guards).
- `extract_logical_pages(...)` (automatic 2-up spread unwrapping).

#### `PdfContentStreamExtractor`

- Use when `ToUnicode` CMaps are missing or corrupted: Type0 `Nirmala UI`, `Latha`, anonymized `Sanskrit2003` GIDs, Word CID-first `ArialUnicodeMS` with broken rakāra-vs-reph `/ToUnicode`, TeX `Velthuis-dvng` Type1 `/Encoding /Differences`, or `MinionIndologist` Type1 `/Differences`.
- Decodes raw PDF content streams via embedded font GSUB/outline signatures and `/Differences` tables.
- Handles `q`/`Q` graphics-state save/restore.
- Normalizes `/Rotate` (`90°`/`180°`/`270°`) and `/CropBox` 2-up booklet clipping.
- Deduplicates fake-bold overprinting (`dedup_fake_bold=True`).
- Marks superscripts via median-baseline detection (`format_superscript=lambda s: f"[^{s}]"`).

#### Layout & cleanup helpers (`doc_curation::pdf::{font_decoder,book_extractor}`)

- `merge_same_y_lines`, `dedupe_overlapping_spans` & `dedupe_fake_bold_lines` (Word/LibreOffice drop-shadow & fake-bold overprinted title spans), `unwrap_two_up_lines`, `merge_orphan_superscript_lines`, `fold_overprinted_latin_diacritics`, `reattach_walkman_chanakya_overprints`, `reattach_tex_cm_overprints`.
- `reattach_latex_floating_accents`: handles LaTeX/dvips CMR floating diacritics including lowercase vowel macrons, OUP `AdvP*`/`AdvPi3`, and Springer `AdvP4C4E51`/`AdvP4C4E59` `:` underdots + `AdvPSMP` `Æ` bullets.
- `extract_rawdict_with_gap_spaces`: reconstructs inter-word spaces on tightly kerned / justified PDFs such as EB Garamond where PyMuPDF glues adjacent words.
- `build_missing_tounicode_glyf_maps`: recovers TrueType subsets missing `/ToUnicode` by matching flattened `glyf` outlines against working subsets in the same PDF.
- `doc_curation::pdf::book_extractor`: `BodyLine`, `ChapterSpec`, `split_lines_into_chapters` (monotonic chapter slicing with line-coverage checks), header/footer `y`-band filtering, and Sanskrit verse-line cleanup.

##### Watermarks

- Use `filter_diagonal_watermark_lines(...)` (or pass `max_line_height=80.0` / `watermark_substrings=(...)` to `PdfFontExtractor`) so diagonal/overlay watermark spans (e.g., copyright banners spanning `> 80pt` vertically) are filtered *before* `merge_same_y_lines`.
- That way body lines near the vertical midpoint are never merged onto the watermark and dropped.

##### Embedded Tamil quotes

- Transliterate Tamil to Devanāgarī and leave Tamil-origin Devanāgarī unhyphenated per the `website` skill ("Content conventions").

### 3. Adding New Font Decoders
- Pure font/script converters and their TOML glyph tables live in the standalone **`font_converter` Rust crate** (`~/gitland/indic-transliteration/font_converter/`, data in `data/*.toml`, published on crates.io as `font_converter`);
  - `indic_transliteration.font_converter` wraps it via PyO3 `_core`, `font_converter::opentype_devanagari` handles pure-Rust OpenType `GSUB` inversion + visual reordering, `font_converter::rtf` decodes multi-font RTF (`pdftortf` / `doc-curation pdf to-rtf` & `decode-rtf`), and PDF-specific helpers live in `doc_curation/src/pdf/font_decoder.rs`.
  - For legacy C++ `pdftortf` (modified Xpdf 4.03 outputting RTF with font metadata and optional GIDs), see `sanskrit-coders/xpdf-rtf`.
- When adding or modifying a scheme or font converter: edit the TOML + Rust code in `~/gitland/indic-transliteration/sanscript.rust` (crate `sanscript`) or `~/gitland/indic-transliteration/font_converter` (crate `font_converter`), bump `Cargo.toml`, `cargo publish`, wait for crates.io,
  - then update & rebuild `indic_transliteration`'s `python/` PyO3 wrapper (`cargo build --release` + `pytest`) and `doc_curation`.
  - Then run `cargo test --lib --bins` and `cargo run --bin verify-clean-ci` in `doc_curation`.

## OCR Fallback

Fall back to fresh OCR whenever text extraction yields garbage or scans must be read visually — no text layer, an old/unsatisfactory embedded OCR layer (`GlyphLessFont`, `HiddenHorzOCR`, `V6X_OCR`, or visible OCR errors over scanned pages), mojibake from an undecodable font, one word per line, wrong script, missing footnotes/accents, or dense `...[[??]]`.

- When a PDF already carries an unsatisfactory embedded OCR layer, strip it first (`detext=True` in `drive_ocr`, or render page images directly for VLM OCR) so stale embedded text does not corrupt fresh OCR.

In case you have a 2-page scan, or multi-column pages, consider splitting before OCR:
- Single file or tree via `doc_curation::pdf::splitter` (Rust layout detection in `src/pdf/detector.rs` + splitter in `src/pdf/splitter.rs`):
  - `doc-curation pdf inventory-doubles <dir> --state-jsonl <path> --exclude-dir <name>` (read-only resumable scan, geometry prefilter skips portrait-only books).
  - `doc-curation pdf split-doubles <dir|file> [--inventory-jsonl <path>] [--state-jsonl <path>]` (writes split 1-up PDF back to `<name>.pdf`, keeps `<name>-double.pdf` backup).
  - Follow up with `doc-curation pdf clean-doubles <dir> --tsv-path .../map.tsv` once verified to remove obsolete `*-double.pdf` backups and migrate `map.tsv` entries (catalog format: `archival-cataloging` skill → `hugo_site/catalog/README.md`).
- Image-level column splits: `md_curation.content_processor.ocr_helper.split_two_column_image` / `split_two_column_images` for cropping two-column page images around the whitespace gutter.

**Default: Google Drive OCR via `doc_curation`'s `pdf/drive_ocr`.** OCR yourself only if explicitly directed otherwise — never run custom OCR jobs on the local machine.

- Local compute and the vision/PDF image budget (no pre-rendered `png/` dirs, soft cap of 1 page per 5 on `read()` vision checks, escalate to Kaggle VLM OCR beyond it): see "Compute" in `AGENTS.md`.
- `assess_ocr_quality` flags when `> 1 in 5` pages need re-OCR; escalate to Kaggle VLM OCR (quota check first: `remote-execution` skill), or ask the user for confirmation if paid vision genuinely helps.

Split large PDFs into small chunks before OCR — Drive's OCR quality degrades on long files:

```bash
doc-curation pdf drive-ocr /path/to/book.pdf [--google-key <OAUTH_JSON>] --small-pdf-pages 10
```

- `doc_curation::pdf::drive_ocr::split_and_ocr_all` handles a whole directory; `split_and_ocr_on_drive` (and `doc-curation pdf drive-ocr`) a single file.
- `small_pdf_pages` defaults to 25; pass 10 for better Drive OCR quality on dense or long books.
- `detext=True` strips an existing text layer first — text in the input can fool the OCR. It defaults to `False` in `split_and_ocr_all` and `None` in `split_and_ocr_on_drive`; leave it unset when the text layer is sound.
- `google_key` defaults to the Google OAuth client credential in the `keys` skill; OCR fails when that credential is missing or unauthorized.
- Segment files, tmp intermediates and `clear_tmp_files(base_dir=...)` cleanup live beside the source PDFs.

## Special tools — custom / bulk VLM OCR (Kaggle / Colab)

Run custom or Kaggle/Colab VLM OCR when explicitly directed or when Drive/PDF extraction needs vision OCR. Custom (Tesseract, Kraken) and VLM OCR batch jobs run on a **Kaggle GPU** (`NvidiaTeslaT4`, `2×T4`) with **Colab** fallback when Kaggle GPU quota is exhausted (and vice versa — see the `remote-execution` skill), never on the local machine.

- Platform choice, quota check (before launch), Kaggle dataset readiness, stuck-queue bypass and session cleanup: see the `remote-execution` skill — the canonical home for remote mechanics.
- Execution commands specific to each OCR model below stay here.

### Choosing an open-weights vision / OCR model (ordered by empirical benchmark)

Benchmarked head-to-head on 7 hard Mahābhāṣya pages on Kaggle `2×T4` — 2 pure Devanāgarī Sanskrit+Hindi+footnote pages from Charudev Shastri, 5 mixed English+IAST+inline Devanāgarī+Vedic-accent+Tamil+footnote pages from Subrahmanya Sastri Vol. I. **The CER tables live in `sanskrit-coders/llm-eval`, not in this file** (they are TOML spreadsheets so they stay editable and sortable):

- `~/gitland/sanskrit-coders/llm-eval/content/ocr/open-weight-models.toml` — open-weights + Drive OCR baseline
- `~/gitland/sanskrit-coders/llm-eval/content/ocr/paid-vision-models.toml` — Gemini 4 / Claude 5.5 / Muse
- Both rendered, with page provenance and the exact re-render/re-score commands, in `content/ocr/comparison.md` → <https://sanskrit-coders.github.io/llm-eval/ocr/comparison/>

Numbers there are our own measurements unless marked *vendor*; `-` means the model has not been run in this harness yet. **Add or refresh a row in the TOML after a run — do not re-inline tables here.**

#### Selection order (full CER benchmarks live in `comparison.md`)

##### Option 1: Google Drive OCR (default first pass)

- Tool: `doc-curation pdf drive-ocr <pdf> --google-key <key>` (`doc_curation::pdf::drive_ocr`); always try `drive_ocr` first (`small_pdf_pages=10`).
- Escalate to Kaggle VLM OCR when Drive drops short inline Devanāgarī, strips Roman IAST diacritics, misses archaic Telugu/Kannada curled nakāra-pollu, or struggles on degraded scans.

##### Option 2: Chitrapathak-2 (best open-weights multi-script Indic OCR)

- Model: [`krutrim-ai-labs/Chitrapathak-2`](https://huggingface.co/krutrim-ai-labs/Chitrapathak-2) (`3B`, `Qwen2.5-VL` Indic SFT, research-only license, `1×T4`) — #1 open-weights model across Indic scripts and Kane (`comparison.md`).
- CLI (`doc-curation ocr chitrapathak-*`, `doc_curation::pdf::ocr::chitrapathak_ocr`):

```bash
doc-curation ocr chitrapathak-stage   --doc-id book --source /path/to/book.pdf --pages 1-20 --staging-dir /tmp/opencode/chitra_stage --push
doc-curation ocr chitrapathak-push-kernel   --kernel-dir /tmp/opencode/chitra_kernel --dry-run   # or omit --dry-run for batch push
doc-curation ocr chitrapathak-export   --jsonl /tmp/opencode/chitra_out/chitrapathak_ocr_results.jsonl --dest /tmp/opencode/book.md
```

- *Limits:* drops Vedic svaras, weakens IAST and archaic Telugu nakāra-pollu, drops Telugu `ఴ`, and truncates dense Telugu pages (~2,050 chars) at `max_new_tokens=3072` (`comparison.md`); research-only license.

##### Option 3: Surya OCR 2 / 2.5 (OpenRAIL general multi-script, pure Devanāgarī)

- Models: [`datalab-to/surya-ocr-2`](https://huggingface.co/datalab-to/surya-ocr-2) (`0.65B`) & [`datalab-to/surya-ocr-2.5`](https://huggingface.co/datalab-to/surya-ocr-2.5) (`0.7B`) (`qwen3_5`, OpenRAIL-M, `1×T4`).
- `surya-ocr-2.5` leads OpenRAIL on pure Devanāgarī and clean Kannada — strip its `<|[^|>]*|>` layout tokens before plain-text use, and **never** use it when Tamil quotes appear (`surya-ocr-2` is safer for Tamil). Both drop IAST and Vedic svaras, and `surya-ocr-2` emits literal Telugu `౯` for curled nakāra-pollu (`న్`) and collapses `ఴ`.

##### Option 4: mitra-sanskrit-ocr (Sanskrit + clean Kannada fine-tune of Surya 2)

- Model: [`buddhist-nlp/mitra-sanskrit-ocr`](https://huggingface.co/buddhist-nlp/mitra-sanskrit-ocr) (`~0.7B`, OpenRAIL-M, `1×T4`; `datalab-stage --model buddhist-nlp/mitra-sanskrit-ocr`).
- Use on clean Sanskrit/Kannada pages with loop guards (loops on Vedic/2-col dense pages).

##### Option 5: chandra-ocr-2 (mixed English + Roman IAST + Devanāgarī, complex layouts)

- Model: [`datalab-to/chandra-ocr-2`](https://huggingface.co/datalab-to/chandra-ocr-2) (`~5.3B`, `qwen3_5`, OpenRAIL, `2×T4`) — #1 open-weights for Roman IAST + mixed English/Devanāgarī (`comparison.md`).
- **Always** run via `chandra-ocr` (`vllm` / `chandra.model.hf.generate_hf`) or bbox/block dedup (naive HF greedy decoding loops endlessly); avoid on Tamil pages (Sanskrit bleeds into Tamil).

##### Option 6: sansar-ocr-2b (pure printed Devanāgarī Sanskrit/Hindi books)

- Model: [`MuseMesh/sansar-ocr-2b`](https://huggingface.co/MuseMesh/sansar-ocr-2b) (`2.2B`, `CC BY-NC 4.0`, `1×T4`, `doc_curation::pdf::ocr::sansar_ocr`, `revision="v0.1.0"`).
- **Pure printed Devanāgarī ONLY** — fails catastrophically on mixed/IAST/Tamil, and drops running heads, page numbers, footnotes, and Vedic svaras.

##### Option 7: tadevaOCR (bulk Devanāgarī + Tamil Maṇipravāḷa)

- Pipeline: [`~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr`](~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr) (`training/scripts/script_cls/pipeline` + `training/local/script_cls.pt`, CPU + Drive OCR) for mixed Devanāgarī + Tamil books with intra-word script switching (`श्रियःபதியாய்`).
- Steps: line segmentation → patch script classification + ink-free `dev↔tam` split → faux phrase-strip pages (`#T01..#T40` + script anchors) → parallel `text/plain` Drive OCR → `[[Pnnn]]` reassembly.
- *Gotchas:* **Never** pass retired `--word-classifier training/local/script_sep.pt` or `word_cls.pt`, and never feed isolated wordwise crops to Drive OCR; scope is Devanāgarī + Tamil only.
- CLI (also `training/scripts/script_cls/ocr_5comm_kaggle --push --monitor` for bulk multi-commentary volumes):

```bash
~/gitland/python_venv/bin/python ~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr/training/scripts/script_cls/pipeline.py   --pdf /path/to/book.pdf --pages 29,32,35 --out /path/to/out --workdir /path/to/work --md-dir /path/to/md --page-offset 16
```

##### Option 8: Qwen3-VL (English + Roman IAST scholarly text, footnote/layout diff QA)

- Via `doc_curation::pdf::ocr::qwen_vl` (`data/kaggle_workers/infer_qwen_vl.py`) or `infer_vlm_footnotes.py` (`unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF` `Q4_K_M` on `2×T4`; `8B` on `1×T4`).
- Use for English+IAST verification, footnote recovery, and scan-diff QA — not primary Devanāgarī/Tamil; **never quantize below `Q4_K_M` on Indic scans**.

##### Option 9: Historical manuscripts, graphic Vedic svaras, and cloud fallbacks

- *Curved-baseline Devanāgarī manuscripts:* `tadad/midf-sanskrit-ocr`.
- *Printed Vedic svaras:* all open-weights VLMs score `0%` — always use `doc_curation::pdf::ocr::vedic_accent_cv` for printed udātta/svarita bars (`|`, `||`) and anudātta underlines (`_`).
- *Hosted fallbacks:* `doc_curation::pdf::google_vision` or proprietary Sarvam Vision API.

##### Option 10: Avoid for Sanskrit / mixed Indic

- Avoid `PaddlePaddle/PaddleOCR-VL-1.5`, `zai-org/GLM-OCR` (English/IAST only), `bharatgenai/Patram1.5-7B` (English/IAST only; slower than `Qwen3-VL`), and `bharatgenai/patram-7b-instruct@patram1.2` (`comparison.md`).

**Updating evals:** eval assets, page provenance, and scoring (`score_eval.py`) live in `~/gitland/sanskrit-coders/llm-eval/ocr/` and `comparison.md`; stage new HF models with `doc-curation ocr datalab-stage --model <hf-id>`, then update the TOML rows there.

### Telugu & Telugu + sparse Tamil (`ఱ` / `ఴ`)

#### Plain archaic Telugu / Sanskrit prints

- Old Telugu presses print word-final/conjunct `న్` as a curled nakāra-pollu resembling the digit `౯` (`అథచాస్యాదర్శాన్`).
- `drive_ocr` and `surya-ocr-2` frequently emit literal `౯` or `క్`/`జ్` for curled `న్` (`comparison.md`).
- `Chitrapathak-2` improves plain Telugu CER over `drive_ocr`, but dense pages (`~2,500` chars) truncate at `max_new_tokens=3072`; raise `max_new_tokens` (`>= 4096`) when running dense Telugu.
- Use `gemini-4-hydrogen-medium` (or `gemini-4-neon-low`) when exact `న్` fidelity is required.

#### Telugu-script Tamil Maṇipravāḷam (`ఱ` + `ఴ`)

- Older Telugu *Bhagavad-Viṣayam* / Divya Prabandham editions encode Tamil `ற` as Telugu `ఱ` (`U+0C31`) and Tamil `ழ` as archaic Telugu `ఴ` (`U+0C34`, printed like Tamil `ழ` / hooked `ళ` taking Telugu vowel signs) alongside curled `న్`.
- **Paid tier flips vs. plain Telugu:** `gemini-4-neon-medium` leads overall CER (`2.88%`, `100%` `న్`, `63%` `ఴ`), while `claude-opus-5-5-low` (`4.06%`, `32.5 s/pg`) gets the best `ఴ` (`97%`) and `ఱ` (`96%`) recall; `gemini-4-neon-low` (`4.19%` / `3.76%` sans `\u200c`, `83%` `ఴ`) beats `gemini-4-hydrogen-medium` (`5.51%`, `43%` `ఴ`) on `ఴ` (`comparison.md`).
- Free and open-weights OCR models (`drive_ocr`, `surya-ocr-2`, `Chitrapathak-2`, `gemini-3-flash-preview`, `gemini-3.7-flash`) collapse `ఴ` (`0%` recall into `ళ`/`ద`/`ల`); among free models, `aistudio/gemini-3.7-flash` leads on overall CER and `ఱ`/`న్` recall while `aistudio/gemini-3.5-flash` recovers partial `ఴ` (`comparison.md`).
- **Do not prompt VLMs to emit mixed Telugu + inline Tamil `ற`/`ழ`:** requesting inline Tamil letters causes smaller/free VLMs (`gemini-2.5-flash`, `muse-ember-1.1-free`) to leak Tamil vowel signs and syllables mid-word (`వెమ్பெருమానై`, `తాழుమ్`).
- **Preferred workflow:** transcribe strictly into Telugu Unicode (`ఱ` `U+0C31`, `ఴ` `U+0C34`) and strip any stray `\u200c`, then deterministically map `ఱ`→`ற` and `ఴ`→`ழ` afterward if Tamil glyphs are desired.

### Token-limited / paid vision models (operational policy)

Use frontier vision models only for **targeted hard pages, old Telugu/Kannada nakāra-pollu, Vedic-accented scans, or paragraph-level repair** (`doc_curation::pdf::ocr::gemini_repair`), never for bulk 500-page books; all CER benchmarks and caveats live in `paid-vision-models.toml` / `comparison.md`.

1. **Default — `gemini-4-hydrogen-medium`** (or `#high` for hardest Kannada/mixed pages; `gemini-4-neon-low` when speed matters; `gemini-4-neon-high` for rare ceiling pages; avoid `gemini-3-flash-preview`, `3.5-flash-lite`, `gemini-4-carbon`).
2. **Claude fallback — `claude-opus-5-5-low`** when Gemini quota is constrained or Gemini triggers copyright blocks (e.g. Kane indexes), and for mixed English+IAST+Tamil+Kannada+Svara; **never use `Claude Sonnet 5.5` on Vedic-accented scans**.
3. **1-in-5 soft cap:** run `tadevaOCR` / `drive_ocr` / Kaggle VLMs first, keep paid/in-session vision within `AGENTS.md` "Compute"'s 1-in-5 soft cap, and get explicit user confirmation before exceeding it.
4. **Muse (`muse-wonder-1.0`):** targeted non-Vedic hard pages only (drops svaras, hits 429 after ~5 pages/5h, requires `--json --disable-shell --disable-write --approval-mode never`); skip `muse-ember-1.0`.

### Kaggle execution

**Recommended (`surya-ocr-2` / `chandra-ocr-2` via `doc_curation::pdf::ocr::datalab_ocr`):**
Tries `vllm` first on Kaggle `2×T4` for fast `qwen3_5` inference and automatically falls back to HF `transformers>=5.18` with bbox/block-repeat deduplication; `export` strips `Page-Header`/`Page-Footer` layout blocks automatically. Generic push/status/output mechanics and quota: `remote-execution` skill.

```bash
# 1. stage pages + push dataset (waits automatically until dataset status is 'ready')
doc-curation ocr datalab-stage \
  --model surya --doc-id my_book --source /path/to/book.pdf --pages 12-50 \
  --staging-dir /tmp/datalab_stage --push
# (pass --model chandra when Roman IAST diacritics + Devanāgarī + layout all matter;
#  pass --model buddhist-nlp/mitra-sanskrit-ocr for printed Sanskrit/IAST books — same prompt/output)

# 2. push GPU kernel & pull results
doc-curation ocr datalab-push-kernel --kernel-dir /tmp/datalab_kernel
~/.local/bin/kaggle kernels status vishvasvasuki/datalab-ocr-infer
~/.local/bin/kaggle kernels output vishvasvasuki/datalab-ocr-infer -p /tmp/datalab_out

# 3. export clean Markdown (headers/footers stripped via layout labels)
doc-curation ocr datalab-export \
  --jsonl /tmp/datalab_out/datalab_ocr_results.jsonl --dest /path/to/output.md --title "My Book"
```

**Pure printed Devanāgarī Sanskrit (`sansar-ocr-2b` via `doc_curation::pdf::ocr::sansar_ocr`):**

```bash
# 1. stage pages + push the dataset; 2. stage/push the GPU kernel; 3. pull results
doc-curation ocr sansar-stage \
  --doc-id my_book --source /path/to/book.pdf --pages 12,13 \
  --staging-dir /tmp/sansar_stage --push
doc-curation ocr sansar-push-kernel --kernel-dir /tmp/sansar_kernel

~/.local/bin/kaggle kernels status vishvasvasuki/sansar-ocr-2b-infer
~/.local/bin/kaggle kernels output vishvasvasuki/sansar-ocr-2b-infer -p /tmp/sansar_out
```

### Colab execution (when Kaggle is exhausted or requested)

Use `doc_curation::remote_jobs` / Colab helpers (`sansar_ocr::stage_sansar_ocr_dataset`, `package_sansar_colab_batch`) when Kaggle GPU quota is exhausted (`remote-execution` skill, "Platform choice" and "Colab runs") or when Colab is explicitly requested:

- This writes `sansar_ocr_batch.zip` + `sansar_ocr_colab.ipynb`; open the notebook in Colab (**Runtime → Change runtime type → T4 GPU**), make the zip available (Drive copy from `--drive-upload`, or drag it into the **Files** pane), and **Run all**.
  - The notebook gates on `nvidia-smi`/`torch.cuda.is_available()`, unpacks to `/content`, runs `data/kaggle_workers/infer_sansar_ocr.py … --resume` with `--out-dir` under `MyDrive/sansar_ocr/<batch>` (so finished pages survive a disconnect), then zips the results as `<batch>_results.zip` into `MyDrive/sansar_ocr/` and offers a download.
- `infer_sansar_ocr.py` is platform-neutral (manifest auto-discovered under `/kaggle/input`, `/content`, `/content/drive/MyDrive`, or given explicitly; `--out-dir` defaults to `/kaggle/working` or cwd) and flushes one JSONL row per page, so a dropped session resumes without redoing GPU work.
- Load results locally with `sansar_ocr::load_colab_results_zip` (or `load_sansar_ocr_results`), which also tags `has_repeat_loop`.
- The zip/notebook/Drive plumbing is shared via `doc_curation::remote_jobs` — see the `remote-execution` skill ("Colab runs"), which also covers the proofreader batch's reuse of it.
- The same pattern covers Qwen3-VL (`doc_curation::pdf::ocr::qwen_vl::{stage_qwen_vl_dataset,package_qwen_vl_colab_batch,load_colab_results_zip}`): writes `qwen_vl_batch.zip` + `qwen_vl_colab.ipynb`; `data/kaggle_workers/infer_qwen_vl.py` takes `--out-dir`/`--resume` and drops to the 8B model on a single T4.
- Other bulk VLM/`llama.cpp` footnote jobs (`data/kaggle_workers/infer_vlm_footnotes.py`) find a staged `audit_manifest.json` under `/content` too, but their tensor split is tuned for **2×T4**; keep those on Kaggle (`remote-execution` skill, "Platform choice").

## Report

Report the tool used (pdf text extraction, drive OCR or custom), the input paths, where the text/Markdown output landed, and anything skipped or left ambiguous.  
For remote GPU jobs, follow "Reporting" in the `remote-execution` skill.

**Output format (standardized):** Always return/save the extracted text as Markdown with frontmatter metadata. Set `text_extraction_tools` to a list of `"tool YYYYMMDD"` strings (extraction date), e.g.

- `text_extraction_tools = ["drive 20261206"]` (Google Drive OCR) or `text_extraction_tools = ["indic_transliteration_font 20261206"]` (font/content-stream extraction); include one entry per tool used. Put the extracted text in the Markdown body. If a caller integrates this output into another Markdown file, retain this metadata.
