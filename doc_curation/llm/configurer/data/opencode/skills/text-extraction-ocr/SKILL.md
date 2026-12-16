---
name: text-extraction-ocr
description: Extracts text from PDFs and scans — first via font/content-stream decoders (doc_curation.pdf.font_decoder, PdfContentStreamExtractor), falling back to OCR when extraction yields garbage or scans must be read visually (Google Drive OCR by default; custom or bulk VLM OCR unattended on Kaggle, never locally or on Colab unless asked). Use whenever text must be extracted or OCR'd from a PDF or scan, standalone or as part of pdf-to-md.
---

Extract text from the PDF or scan you are given. Always inspect the embedded text layer and fonts first before falling back to OCR. Use `~/gitland/python_venv/bin/python` for all Python tools below.

## Text Extraction (Font-Aware & Content-Stream Decoders)

### 1. Audit PDF Fonts, Hidden Glyphs, and Layout
- Run `pdfinfo` / `pdftotext` for a quick sanity check on plain Unicode PDFs.
- Audit embedded fonts and producers with `doc_curation.pdf.book_extractor.inspect_pdf_fonts(pdf_path)` and `scan_decodable_pdfs(root_dir)`.
- **Stale / embedded OCR layers (`GlyphLessFont`, `HiddenHorzOCR`, `V6X_OCR`, or noisy OCR over page scans):**
  - An existing text layer on a scanned PDF is very often old, low-accuracy, or drops diacritics/Indic conjuncts.
  - Do **not** blindly trust an embedded OCR text layer — inspect sample pages, and whenever the embedded OCR is unsatisfactory, run **fresh OCR** (passing `detext=True` to `drive_ocr` so the stale embedded text layer is stripped before OCR and cannot fool the engine; or skip if strictly operating in a zero-OCR pass).
- Check for hidden non-empty glyphs mapped to `U+0020` (space) in broken `ToUnicode` CMaps (common in `Mangal`/`Latha` subsets) with `doc_curation.pdf.font_decoder.detect_hidden_space_glyphs(pdf_path)`.
- **Faux-bold / overprint stuttering (`word\nword\nword`, `: : : :`, repeated English phrases, broken Devanāgarī conjunct/mātrā wraps):**
  - Word/LibreOffice/press PDFs frequently fake boldface by overprinting the same glyph/word 2×–4× at a slight `x`/`y` offset, causing naive `pdftotext`/PyMuPDF dumps to stutter (`धर्मस्य\nधर्मस्य\nधर्मस्य`, `कालनियम: : : :`, `it is not that...` × 3).
  - Run `md_curation.content_processor.ocr_helper.detect_faux_bold_stuttering(sample_text)` during audit:
  - When extracting from the source PDF, **switch immediately** from `pdftotext` to geometric deduplication: `PdfFontExtractor` with `dedupe_overlapping_spans` / `dedupe_fake_bold_lines` or `PdfContentStreamExtractor(..., dedup_fake_bold=True)`.
  - When repairing already-extracted text where the source PDF is unavailable, run `md_curation.content_processor.ocr_helper.clean_faux_bold_stuttering(text)` (collapses faux-bold punctuation, 3×+ token/newline-2× repeats, 3+-word phrase stutters, and broken Devanāgarī conjunct/mātrā wraps while preserving genuine single-line 2× Sanskrit *vīpsā* like `यदा यदा`).
- Detect pages with text lines converted to vector curves (invisible to text extraction, common in press PDFs) with `doc_curation.pdf.book_extractor.detect_vector_outlined_text_pages(pdf_path)`.
- Detect two-up spread layouts with `doc_curation.pdf.detector.detect_double_page_layout(...)` / `find_page_gutter(...)`.

### 2. Font-Aware Extraction (`doc_curation.pdf.font_decoder`)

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

#### Layout & cleanup helpers (`doc_curation.pdf.font_decoder` & `doc_curation.pdf.book_extractor`)

- `merge_same_y_lines`, `dedupe_overlapping_spans` & `dedupe_fake_bold_lines` (Word/LibreOffice drop-shadow & fake-bold overprinted title spans), `unwrap_two_up_lines`, `merge_orphan_superscript_lines`, `fold_overprinted_latin_diacritics`, `reattach_walkman_chanakya_overprints`, `reattach_tex_cm_overprints`.
- `reattach_latex_floating_accents`: handles LaTeX/dvips CMR floating diacritics including lowercase vowel macrons, OUP `AdvP*`/`AdvPi3`, and Springer `AdvP4C4E51`/`AdvP4C4E59` `:` underdots + `AdvPSMP` `Æ` bullets.
- `extract_rawdict_with_gap_spaces`: reconstructs inter-word spaces on tightly kerned / justified PDFs such as EB Garamond where PyMuPDF glues adjacent words.
- `build_missing_tounicode_glyf_maps`: recovers TrueType subsets missing `/ToUnicode` by matching flattened `glyf` outlines against working subsets in the same PDF.
- `doc_curation.pdf.book_extractor`: `BodyLine`, `ChapterSpec`, `split_lines_into_chapters` (monotonic chapter slicing with line-coverage checks), header/footer `y`-band filtering, and Sanskrit verse-line cleanup.

##### Watermarks

- Use `filter_diagonal_watermark_lines(...)` (or pass `max_line_height=80.0` / `watermark_substrings=(...)` to `PdfFontExtractor`) so diagonal/overlay watermark spans (e.g., copyright banners spanning `> 80pt` vertically) are filtered *before* `merge_same_y_lines`.
- That way body lines near the vertical midpoint are never merged onto the watermark and dropped.

##### Embedded Tamil quotes

- Transliterate Tamil to Devanāgarī with `aksharamukha.transliterate.process("Tamil", "Devanagari", ...)` (stripping `\u200c`/`\u200d`).
- Leave Tamil-origin Devanāgarī unhyphenated.

### 3. Adding New Font Decoders
- Pure font/script converters and their TOML glyph tables live in the **`font_converter` Rust crate** (`~/gitland/indic-transliteration/sanscript.rust/font_converter/`, data in `font_converter/data/*.toml`, published on crates.io as `font_converter`);
  - `indic_transliteration.font_converter` wraps it via PyO3 `_core` (with only `fontTools` GSUB inversion glue in `opentype_devanagari.py`), and PDF-specific helpers live in `doc_curation/pdf/`.
- When adding or modifying a scheme or font converter: edit the TOML + Rust code in `~/gitland/indic-transliteration/sanscript.rust` (crate `sanscript` for schemes/transliteration/dedup/roman_numerals/tamil_tools, crate `font_converter` for legacy font decoders), bump `Cargo.toml`, `cargo publish`, wait for crates.io,
  - then update & rebuild `indic_transliteration`'s `python/` PyO3 wrapper (`maturin` + `cargo test --workspace` + `pytest`).
  - Then run `pytest tests/pdf/font_decoder_test tests/optional_deps_test` plus `scripts/verify_clean_ci`.

## OCR Fallback

Fall back to fresh OCR whenever text extraction yields garbage or scans must be read visually — no text layer, an old/unsatisfactory embedded OCR layer (`GlyphLessFont`, `HiddenHorzOCR`, `V6X_OCR`, or visible OCR errors over scanned pages), mojibake from an undecodable font, one word per line, wrong script, missing footnotes/accents, or dense `...[[??]]`.

- When a PDF already carries an unsatisfactory embedded OCR layer, strip it first (`detext=True` in `drive_ocr`, or render page images directly for VLM OCR) so stale embedded text does not corrupt fresh OCR.

In case you have a 2-page scan, or multi-column pages, consider splitting before OCR:
- Single file or tree via `doc_curation.pdf.splitter` (Rust-backed inventory/prefilter/state in `src/pdf/splitter.rs` + Rust layout detection in `src/pdf/detector.rs`, saving with `garbage=4` so shared XObjects don't double file size):
  - `python -m doc_curation.pdf.splitter inventory <dir> --state-jsonl <path> --exclude-dir <name>` (read-only resumable scan, geometry prefilter skips portrait-only books, isolates worker crashes per file).
  - `python -m doc_curation.pdf.splitter split <dir|file> [--inventory-jsonl <path>] [--state-jsonl <path>]` (writes split 1-up PDF back to `<name>.pdf`, keeps `<name>-double.pdf` backup).
  - Follow up with `python -m doc_curation.pdf.compressor clean-doubles <dir> --tsv-path .../map.tsv` once verified to remove obsolete `*-double.pdf` backups and migrate `map.tsv` entries.
- Image-level column splits: `md_curation.content_processor.ocr_helper.split_two_column_image` / `split_two_column_images` for cropping two-column page images around the whitespace gutter.

**Default: Google Drive OCR via `doc_curation`'s `pdf/drive_ocr`.** OCR yourself only if explicitly directed otherwise — never run custom OCR jobs on the local machine.

- Local compute and the vision/PDF image budget (no pre-rendered `png/` dirs, soft cap of 1 page per 5 on `read()` vision checks, escalate to Kaggle VLM OCR beyond it): see "Compute" in `AGENTS.md`.
- `assess_ocr_quality` flags when `> 1 in 5` pages need re-OCR; escalate to Kaggle VLM OCR, or ask the user for confirmation if paid vision genuinely helps.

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
- **Bypassing a stuck Kaggle batch queue (unattended):** If `kaggle kernels push` stays `QUEUED` despite available GPU quota (`kagglesdk` batch-scheduler incident), run the script unattended via Kaggle's **interactive session API** (`create_kernel_session` + Jupyter REST/WebSocket) using `doc_curation.remote_jobs`:
  ```bash
  ~/gitland/python_venv/bin/python -m doc_curation.remote_jobs kaggle-run \
    --slug vishvasvasuki/<kernel-slug> --script path/to/run \
    --out-dir /tmp/opencode/out --output-file results.jsonl
  ```
  It uploads the script, launches it detached, polls PID liveness (acting as keepalive) while snapshotting `run.log` + `--output-file`s every 60 s, and always cancels the GPU session in `finally` (`kaggle-cancel --session-id <id>` for manual cleanup). Always cancel queued sessions before `kernels_delete` so Kaggle doesn't retain phantom sessions.

### Choosing an open-weights vision / OCR model (ordered by empirical benchmark)

Benchmarked head-to-head on 7 hard Mahābhāṣya pages on Kaggle `2×T4` — 2 pure Devanāgarī Sanskrit+Hindi+footnote pages from Charudev Shastri, 5 mixed English+IAST+inline Devanāgarī+Vedic-accent+Tamil+footnote pages from Subrahmanya Sastri Vol. I. **The CER tables live in `sanskrit-coders/llm-eval`, not in this file** (they are TOML spreadsheets so they stay editable and sortable):

- `~/gitland/sanskrit-coders/llm-eval/content/ocr/open-weight-models.toml` — open-weights + Drive OCR baseline
- `~/gitland/sanskrit-coders/llm-eval/content/ocr/paid-vision-models.toml` — Gemini 4 / Claude 5.5 / Muse
- Both rendered, with page provenance and the exact re-render/re-score commands, in `content/ocr/comparison.md` → <https://sanskrit-coders.github.io/llm-eval/ocr/comparison/>

Numbers there are our own measurements unless marked *vendor*; `-` means the model has not been run in this harness yet. **Add or refresh a row in the TOML after a run — do not re-inline tables here.**

#### Selection order (see the options below, ordered by preference)


#### Option 1: Google Drive OCR (default first pass)

- Tool: `doc_curation.pdf.drive_ocr`: At `2.9–7.7 s/page` (`4.77%` All7, `9.38%` All15, zero GPU quota), always try `drive_ocr` first (`small_pdf_pages=10`).
- Escalate to Kaggle VLM OCR when Drive drops short inline Devanāgarī, strips Roman IAST diacritics (`36%`), misses archaic Telugu/Kannada curled nakāra-pollu (`46%`), or struggles on degraded scans.

#### Option 2: Chitrapathak-2 (best open-weights multi-script Indic OCR)

- Model/spec: #1 measured open-weights multi-script Indic OCR — [`krutrim-ai-labs/Chitrapathak-2`](https://huggingface.co/krutrim-ai-labs/Chitrapathak-2) (`3B`, `Qwen2.5-VL` Indic SFT, Krutrim Community / research-only license, `1×T4`)
- **Beats every other open-weights model and Drive OCR across all 15 hard pages** (`3.62%` All15, `2.67%` All7, `2.77%` All9, `0` loops, `109 s/pg` on T4).
- Per-script CER: `2.34%` pure Devanāgarī, `2.86%` mixed, `2.17%` inline Devanāgarī, `2.86%` Tamil (ahead of `tadeva` on `sub_p087`), `2.96%` Kannada (3 pp), `7.94%` Telugu (2 pp), and `3.64%` Kane (all 3 pp incl. 2-col index `p1312` at `4.35%`, zero copyright blocks).
- CLI (`doc_curation.pdf.ocr.chitrapathak_ocr`):

```bash
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.chitrapathak_ocr stage \
  --doc-id book --source /path/to/book.pdf --pages 1-20 --staging-dir /tmp/opencode/chitra_stage --push
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.chitrapathak_ocr push-kernel \
  --kernel-dir /tmp/opencode/chitra_kernel --dry-run   # or omit --dry-run for batch push
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.chitrapathak_ocr run-interactive \
  --out-dir /tmp/opencode/chitra_out   # unattended Kaggle interactive T4 (bypasses stuck batch queues)
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.chitrapathak_ocr export \
  --jsonl /tmp/opencode/chitra_out/chitrapathak_ocr_results.jsonl --dest /tmp/opencode/book.md
```

- *Limits:* Research-only license (Qwen2.5-VL); drops Vedic svaras (`0%`), `43%` IAST, and misreads archaic Telugu curled nakāra-pollu (`54%` Pollu, e.g. `అథచాస్యాదర్భాక్`).

#### Option 3: Surya OCR 2 / 2.5 (OpenRAIL general multi-script, pure Devanāgarī)

- Model/spec: #1 OpenRAIL general multi-script / pure Devanāgarī — [`datalab-to/surya-ocr-2`](https://huggingface.co/datalab-to/surya-ocr-2) (`0.65B`) & [`datalab-to/surya-ocr-2.5`](https://huggingface.co/datalab-to/surya-ocr-2.5) (`0.7B`) (`qwen3_5`, OpenRAIL-M, `1×T4`)
- **`surya-ocr-2.5`** leads open-weights on **pure Devanāgarī (`2.09%`)** and clean Kannada (`2.04%` `kn_hamsa`, `3.28%` `kn_smk_p030`; `8.29%` All15, `0` loops, `111 s/pg`) — emits `<|BlockLabel|><|x0|><|y0|><|x1|><|y1|>` special tokens (strip `<|[^|>]*|>` before plain text) and **fails on inline Tamil (`100%` Tamil — turns Tamil lines into Devanāgarī)**.
- **`surya-ocr-2`** (`3.44%` All7, `2.61%` pure Deva, `4.80%` inline Deva, `8.57%` Tamil, `0` loops, `~133 s/pg`) remains safer than 2.5 when Tamil quotes appear alongside Devanāgarī. Both drop IAST (`32–38%`) and Vedic svaras (`0%`).

#### Option 4: mitra-sanskrit-ocr (Sanskrit + clean Kannada fine-tune of Surya 2)

- Model/spec: Sanskrit + clean Kannada fine-tune of Surya 2 — [`buddhist-nlp/mitra-sanskrit-ocr`](https://huggingface.co/buddhist-nlp/mitra-sanskrit-ocr) (`~0.7B`, `qwen3_5`, OpenRAIL-M, `1×T4`)
- Full fine-tune of `surya-ocr-2` with identical prompt/output (`stage --model buddhist-nlp/mitra-sanskrit-ocr`).
- *Our 15-page T4 run* (`indic_ocr_eval_open.jsonl`, `max_new_tokens=3072`): achieved the **best single-page pure Devanāgarī (`1.51%` on `charu_p011_pas`) and best open-weights `kn_hamsa_p030` (`1.24%`)**, plus strong `sub_p082` (`1.71%`), `sub_p086` (`2.29%`), and `kane_v4_p058` (`3.03%`).
- *Caveat:* **still loops on `sub_p088_vedic` (`129.8%`) and truncates 2-col `kane_v2p2_p1312` (`51.2%`)**, dragging All15 to `19.06%` (`2.81%` Charu, `8.57%` Tamil, `12.80%` Kannada, `18.36%` Telugu, `0%` svara).
- Use on clean Sanskrit/Kannada pages with loop guards.

#### Option 5: chandra-ocr-2 (mixed English + Roman IAST + Devanāgarī, complex layouts)

- Model/spec: Mixed English + Roman IAST + Devanāgarī + complex layouts — [`datalab-to/chandra-ocr-2`](https://huggingface.co/datalab-to/chandra-ocr-2) (`~5.3B`, `qwen3_5`, OpenRAIL, `2×T4`)
- Strong pure Devanāgarī (`2.32%` CER) and #1 open-weights **Roman IAST recall (`85%`)** alongside mixed English+Devanāgarī (`4.07%` CER).
- *Critical caveat:* In naive HF `transformers` greedy decoding (`do_sample=False`), it wraps back to the top of the page and loops until `max_new_tokens` on every page (`320–455 s/page`).
- **Always** run via the official `chandra-ocr` (`vllm` / `chandra.model.hf.generate_hf`) harness or stop/deduplicate on repeated `data-bbox`/block prefixes.
- On trilingual pages containing Tamil, watch for Sanskrit Devanāgarī lines bleeding into Tamil script (`50.5%` Tamil CER).

#### Option 6: sansar-ocr-2b (pure printed Devanāgarī Sanskrit/Hindi books)

- Model/spec: Pure printed Devanāgarī Sanskrit/Hindi books — [`MuseMesh/sansar-ocr-2b`](https://huggingface.co/MuseMesh/sansar-ocr-2b) (`2.2B` `Qwen/Qwen3.5-2B`, `CC BY-NC 4.0`, `1×T4`)
- `2.61%` CER on Charudev Sanskrit+Hindi (`1.05%` median letter CER on 54 held-out Archive.org Sanskrit pages) with ready-to-use `doc_curation.pdf.ocr.sansar_ocr` (`revision="v0.1.0"`, `~115–130 s/page` on `T4`).
- *Strict scope:* **Pure printed Devanāgarī ONLY.** Never run on English-mixed, IAST, or Tamil scans (`270%` CER on Subrahmanya Sastri, repeat loops). Frequently omits running heads, page numbers, footnotes, and Vedic accents (`0%`).

#### Option 7: tadevaOCR (bulk Devanāgarī + Tamil Maṇipravāḷa)

- Model/spec: Bulk Devanāgarī + Tamil Maṇipravāḷa (especially intra-word script switching) — [`~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr`](~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr) (`tadevaOCR`)
- Purpose-built production pipeline (`training/scripts/script_cls/pipeline` + `training/local/script_cls.pt`, 48×48 patch CNN at `0.9921` real-page accuracy) for mixed Devanāgarī + Tamil books with intra-word script transitions (`श्रियःபதியாய்`, `पुरुषार्थलाभத்தில்`, `अर्थத்தை`).
- Why: unsplit Google Drive OCR collapses (`0.435` block CER), `sansar-ocr-2b` fails, and `chandra-ocr-2` bleeds Sanskrit into Tamil.
- *How it works:*
  1. Pitch-based recursive line segmentation.
  2. Patch script classification + ink-free intra-word `dev↔tam` splitting.
  3. Same-script phrase-strip faux pages (`#T01..#T40` + 6-consonant script anchors `கஙசஞடண` / `कखगघङच` on narrow rows).
  4. Parallel `text/plain` Google Drive OCR (`drive_ocr_images`) with missing-tag retry.
  5. Fault-tolerant line & `---` section-rule reassembly (`[[Pnnn]]`).
- *Gotchas:* **Never** pass the retired `--word-classifier training/local/script_sep.pt` or `word_cls.pt` (let `pipeline` use the default `training/local/script_cls.pt`), and never feed isolated wordwise crops to Drive OCR (context starvation drops 76–100% of Devanāgarī). Scope is Devanāgarī + Tamil only (not English/IAST).
- CLI:

```bash
~/gitland/python_venv/bin/python ~/gitland/sanskrit-coders/tadeva-maNipravALa-ocr/training/scripts/script_cls/pipeline.py \
  --pdf /path/to/book.pdf --pages 29,32,35 --out /path/to/out --workdir /path/to/work --md-dir /path/to/md --page-offset 16
```

##### tadevaOCR benchmarks

- *Lakṣmy-upāyatva-dīpa* (printed p. 142 / PDF p. 170, 1,339 chars, mixed Tamil commentary with inline & intra-word Devanāgarī `सामान्यकारणமே`):
  - **`0.37%` CER (`5/1,339` edits, `~5 s/page` CPU + Drive)** — near-parity with paid **`Gemini 4 Neon`** (**`0.00%`**, `0/1,339`) and **`Gemini 4 Hydrogen`** (**`0.30%`**, `4/1,339`).
  - Beating **`Muse (muse-wonder-1.0)`** (`2.09%`), **`Gemini 3.5 Flash`** (`4.41%`), **`Gemini 3.5 Flash Lite`** (`7.09%`), **`Gemini 3 Flash Preview`** (`8.66%`), **`Muse (muse-ember-1.0)`** (`8.96%`), **`PaddleOCR-VL-1.5`** (`9.78%`), **`Qwen3-VL-30B-A3B`** (`15.83%`), single-image Drive OCR (`17.85%`), and unsplit PDF Drive OCR (`75.58%`).
- *Mahābhāṣya 3-page subset* (`charu_p011_pas.png`, `charu_p012_svara.png`, `sub_p087_tamil.png`, scored via `score_eval`):
  - **`3.89%` overall CER (`198/5,094`)**, **`3.50%` pure Devanāgarī** (`142/4,058`, beating unsplit Drive's `5.42%`), **`5.41%` mixed (`sub_p087`)**, **`9.39%` inline Devanāgarī**.
  - And **`7.62%` Tamil** (`8/105`, #1 open/cloud ahead of `surya-ocr-2` / Drive `8.57%` and `chandra-ocr-2` `50.48%`).
  - `60%` IAST recall (`6/10`), `0%` Vedic svara.
- *Rahasya-traya-sāra* (`RTS_sb_01` camera-photographed Maṇipravāḷa blocks):
  - `0.112` block CER (**3.9× better** than unsplit Drive `0.435`, **2.1× better** than Kraken `devTamCharsOCR` `0.238`, **2.0× better** than script-split Tesseract `0.227`).
  - **`0.67%` diplomatic CER (`16/2,374`, `0.80%` with spaces)** on flat 300-DPI five-commentary `p00029`; `100%` (`568/568`) first-pass tag recovery on Vol. 1 pilot (`p00029..p00055`).
  - Deployed across all 4 *Rahasya-traya-sāra* 5-commentary volumes (`2,970` PDF pages, `57,150+` intra-word mixed tokens via `training/scripts/script_cls/ocr_5comm_kaggle --push --monitor`).

#### Option 8: Qwen3-VL (English + Roman IAST scholarly text, footnote/layout diff QA)

- Model/spec: #4 English + Roman IAST scholarly text, footnote/layout diff QA — `Qwen/Qwen3-VL` (`llama-server`)
- Via `doc_curation.pdf.ocr.qwen_vl` (`infer_qwen_vl`) or `doc_curation/llm/proofreader/kaggle_jobs/infer_vlm_footnotes` (`unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF` `Q4_K_M` on `2×T4` at `~39–125 s/page`; `unsloth/Qwen3-VL-8B-Instruct-GGUF` `Q4_K_M` on `1×T4` at `~55 s/page`).
- Best Roman IAST diacritic fidelity (`82–92%` recall) and fast `llama-server` throughput — ideal for **English+IAST verification, footnote recovery, and scan-diff QA**, **not** primary Devanāgarī (`7.3–10.3%` pure / `17–23%` inline CER) or Tamil (`36%` at `8B Q4_K_M`).
  - **Never quantize below `Q4_K_M` on Indic scans** (`30B UD-Q2_K_XL` hallucinated Devanāgarī over Tamil = `100%` CER). (`diabolic6045/Sanskrit-Qwen2.5-VL-7B-Instruct-OCR` reports `13.6%` CER on HF and is superseded by `surya-ocr-2` / `sansar-ocr-2b`.)

#### Option 9: Historical manuscripts, graphic Vedic svaras, and cloud fallbacks

- Model/spec: Historical manuscripts, graphic Vedic svaras, & cloud fallbacks
- *Curved-baseline Devanāgarī manuscripts:* `tadad/midf-sanskrit-ocr` (Kraken BLLA v1.2 + PP-OCRv6, `3.45%` CER on `M00638`).
- *Printed Vedic svaras:* **All open-weights VLMs scored `0%` on Vedic accent marks** — always use `doc_curation.pdf.ocr.vedic_accent_cv` for printed udātta/svarita bars (`|`, `||`) and anudātta underlines (`_`).
- *Hosted fallbacks:* `doc_curation.pdf.google_vision_pdf` or proprietary **Sarvam Vision** API (22 Indian languages + English; no open weights).

#### Option 10: Avoid for Sanskrit / mixed Indic (PaddleOCR-VL-1.5, GLM-OCR)

- Model/spec: Avoid for Sanskrit / mixed Indic — `PaddlePaddle/PaddleOCR-VL-1.5` (`0.9B`, Apache-2.0) & `zai-org/GLM-OCR` (`0.9B`, MIT)

  - **Do not use on Sanskrit or mixed Indic scans.** `PaddleOCR-VL-1.5` averaged `2,459 s/page` (`41 min/page`) and `52.84%` All7 CER with `ॐ`/Tamil hallucination loops. `GLM-OCR` averaged `79.48%` All15 CER (`162 s/pg`, `8` loops), emitting Malayalam (`അല്ലെങ്കിൽ`) loops on Telugu and Devanāgarī (`स्तान्तर`) loops on Kannada (only usable on English/IAST pages like `kane_v2p2_p1312` at `2.98%`).



**Eval assets (re-render & re-score before trusting or adding a row):** all **15 hard benchmark pages** (7 *Mahābhāṣya* + 3 Kannada + 2 old Telugu with `అథచాస్యాదర్శాన్`/nakāra-pollu + 3 hard Kane pages), verified `ground_truth/*.txt`, `score_eval`, runners, and raw JSONLs are collated in **[`sanskrit-coders/llm-eval/ocr`](https://github.com/sanskrit-coders/llm-eval/tree/master/ocr)**.

- Kaggle dataset **`vishvasvasuki/indic-ocr-eval`** (all 15 pages, CC0; legacy 7-page `vishvasvasuki/mahabhashya-ocr-eval`) and kernels **`vishvasvasuki/indic-ocr-eval-open`** (`Chitrapathak-2`, `GLM-OCR`, `mitra-sanskrit-ocr`, `surya-ocr-2.5` on T4), `vishvasvasuki/mahabhashya-ocr-eval-hf` / `…-qwen3vl`.

- **Page provenance** (source PDFs, PDF/printed page numbers, dpi, the 0-based Kannada indices) is tabulated in the comparison page: `~/gitland/sanskrit-coders/llm-eval/content/ocr/comparison.md` → <https://sanskrit-coders.github.io/llm-eval/ocr/comparison/>.
- Render with `pymupdf`: `doc[pno - 1].get_pixmap(dpi=220).save(...)`; for the Kannada pages `doc[idx].get_pixmap(dpi=200, colorspace=pymupdf.csRGB)`.
- Score: `~/gitland/python_venv/bin/python ~/gitland/sanskrit-coders/llm-eval/ocr/score_eval.py out1.jsonl out2.jsonl …`; each JSONL row is `{model, file, status, elapsed_s, text}` (`elapsed_s` → `s/pg`).
- **Adding a model:** copy `run_surya2()` (model id + `log_row`) in `hf_eval/eval_hf_models` and add it to the `for fn in (...)` loop, or stage it with `python -m doc_curation.pdf.ocr.datalab_ocr stage --model <hf-id>` (unknown ids fall through to the surya prompt). Then add or refresh the row in the relevant TOML (see *Choosing an open-weights vision / OCR model* above).

### Token-limited / paid vision models (Gemini vs. Muse vs. Claude — ordered by empirical benchmark)

Evaluated head-to-head on **9 hard pages** (`~/gitland/sanskrit-coders/llm-eval/ocr/`; page files, source PDFs/pages and re-score commands in *Eval assets* above — only the 7 Mahābhāṣya pages are in the Kaggle dataset): the 7 *Mahābhāṣya* pages (2 Charudev pure Devanāgarī Sanskrit+Hindi+footnotes+svara,

- 5 Subrahmanya Sastri mixed English+IAST+inline Devanāgarī+svara+Tamil) **plus** 2 *Sāracandrikā* Kannada pages (`kn_smk_p030.png` prose+Sanskrit quotes, `kn_smk_p050.png` Kannada-script Sanskrit ślokas; Drive OCR baseline on all 9: `4.77%` `All7` / `5.16%` `All9` / `6.63%` Kannada).

- Use these for **targeted hard pages, Vedic-accented scans, or paragraph-level repair** (`doc_curation.pdf.ocr.gemini_repair` sends only garbled paragraphs) rather than burning quotas on bulk 500-page books.

**The full 17-row table (All9/All7 CER, per-script CER, cost, `s/pg`, `agy` CLI ids and caveats) is the TOML spreadsheet `~/gitland/sanskrit-coders/llm-eval/content/ocr/paid-vision-models.toml`, rendered in `content/ocr/comparison.md` → <https://sanskrit-coders.github.io/llm-eval/ocr/comparison/>.** Refresh rows there after a run.

- Headline (15-page suite): `gemini-4-hydrogen-medium` is the default (`1.53%` Telugu, `1.20%` Kannada, `100%` nakāra-pollu, `0.44%` Kane prose — note Gemini 4 hits copyright blocks on Kane 2-col index `p1312`), `gemini-4-neon-low` is the fast ~1% tier, `gemini-4-neon-high` the accuracy ceiling,
  - and `claude-opus-5-5-low` is the #1 Claude tier (`1.78%` All15, `0.47%` on Kane `p1312` with no copyright block).

**Gemini vs. Muse vs. Claude decision guide:**

1. **Fast high-accuracy Deva/Tamil/Maṇipravāḷa & repair — `Gemini 4 Neon #low` (`gemini-4-neon-low`, `13.1 s/pg`, `1.03%` `All7`) or `Gemini 4 Hydrogen #medium` (`gemini-4-hydrogen-medium`, `25.2 s/pg`, `1.24%` `All9`):**
   - Use **`gemini-4-neon-low`** when speed on Devanāgarī/Maṇipravāḷa/Vedic-svara pages matters (`0.00%` *Lakṣmy*, `1.16%` Charu, `100%` svara, `~13 s/pg`; remember `0.37%` `tadevaOCR` already beats weaker Gemini models).
   - Use **`gemini-4-hydrogen-medium`** (or **`gemini-4-hydrogen-high`** for `1.05%` `All9`) as the **cost-efficient all-round default** — especially for **Kannada** (`1.43%` / `1.33%` vs `Neon #low` `2.16%`), **inline Devanāgarī** (`0.20%`), and mixed English+IAST+Indic (`0.37%` on `#high`), at half Neon's list price.
   - Escalate only the hardest critical pages to **`gemini-4-neon-high`** (`0.67%` `All7` / `0.78%` `All9`, `147.5 s/pg`) or **`gemini-4-neon-medium`** (`1.12%` Kannada, `54.6 s/pg`). Do **not** use `gemini-3-flash-preview` or `3.5-flash-lite` (`gemini-4-carbon` is also slower than `hydrogen` without accuracy upside).
2. **Antigravity Claude (`claude-opus-5-5-low` vs `claude-sonnet-5-5-low`):**
   - If Gemini quota is constrained or on **Mixed English+IAST+Tamil+Kannada+Svara** scans, **`claude-opus-5-5-low`** (`1.55%` `All9`, `0.70%` Mixed, `0.00%` Tamil, `1.53%` Kannada, `100%` IAST/svara, `21.3 s/pg`) is strong and outperforms `Opus 5.5 #medium/#high`. Note that Claude lags Gemini 4 on **pure Devanāgarī Sanskrit+Hindi** (`2.98%–3.45%` Charu vs `0.94%–1.68%` Neon/Hydrogen).
   - **`claude-sonnet-5-5`** (`#low` `1.76%`) is acceptable only on non-Vedic Mixed/Kannada (`1.60%` Kannada at `#low`); **never use `Claude Sonnet 5.5` on Vedic-accented scans** (`0%` svara at `#medium/#high`, `52%` at `#low`).
3. **Bulk baseline first, frontier VLM only with 1-in-5 soft cap + user confirmation:**
  - For bulk 500-page books, run `tadevaOCR` (Maṇipravāḷa), `drive_ocr`, or Kaggle `chitrapathak_ocr` / `datalab_ocr` (`surya-ocr-2` / `chandra-ocr-2` / `sansar-ocr-2b`) first.
  - Keep paid/in-session vision (`Gemini 4` / `Opus 5.5 #low` / `read()` on page PNGs) within the 1-in-5 soft cap of `AGENTS.md` "Compute", preferring cropped garbled spans via `gemini_repair`.
  - Get explicit user confirmation before exceeding 1 in 5 pages when paid vision genuinely helps (e.g., Vedic svaras, degraded tables, or non-Latin/Indic drops where Drive and Kaggle VLMs fail).
4. **Muse (`muse-wonder-1.0`) — targeted non-Vedic hard pages only:**
  - Matches `Gemini 4` on clean non-Vedic Devanāgarī (`1.95%`) and mixed English+IAST (`0.77%`), **but** hits `429 Subscription quota exhausted` after ~5 dense image OCR pages in a 5-hour window, drops Vedic accents (`0%`), and requires `--json --disable-shell --disable-write --approval-mode never` (`run_terminal.text`).
  - Skip `muse-ember-1.0` and do not use Muse for bulk OCR.

### Kaggle execution

**Recommended (`surya-ocr-2` / `chandra-ocr-2` via `doc_curation.pdf.ocr.datalab_ocr`):**
Tries `vllm` first on Kaggle `2×T4` for fast `qwen3_5` inference and automatically falls back to HF `transformers>=5.18` with bbox/block-repeat deduplication; `export` strips `Page-Header`/`Page-Footer` layout blocks automatically:

```bash
# 1. stage pages + push dataset (waits automatically until dataset status is 'ready')
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.datalab_ocr stage \
  --model surya --doc-id my_book --source /path/to/book.pdf --pages 12-50 \
  --staging-dir /tmp/datalab_stage --push
# (pass --model chandra when Roman IAST diacritics + Devanāgarī + layout all matter;
#  pass --model buddhist-nlp/mitra-sanskrit-ocr for printed Sanskrit/IAST books — same prompt/output)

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

- This writes `sansar_ocr_batch.zip` + `sansar_ocr_colab.ipynb`; open the notebook in Colab (**Runtime → Change runtime type → T4 GPU**), make the zip available (Drive copy from `--drive-upload`, or drag it into the **Files** pane), and **Run all**.
  - The notebook gates on `nvidia-smi`/`torch.cuda.is_available()`, unpacks to `/content`, runs `infer_sansar_ocr … --resume` with `--out-dir` under `MyDrive/sansar_ocr/<batch>` (so finished pages survive a disconnect), then zips the results as `<batch>_results.zip` into `MyDrive/sansar_ocr/` and offers a download.
- `infer_sansar_ocr` is platform-neutral (manifest auto-discovered under `/kaggle/input`, `/content`, `/content/drive/MyDrive`, or given explicitly; `--out-dir` defaults to `/kaggle/working` or cwd) and flushes one JSONL row per page, so a dropped session resumes without redoing GPU work.
- Load results locally with `load_colab_results_zip("/path/<batch>_results.zip")` (or `load_sansar_ocr_results(jsonl)`), which also tags `has_repeat_loop`.
- The zip/notebook/Drive plumbing is shared: `doc_curation.remote_jobs` (`zip_batch`, `build_colab_notebook`, `prepare_colab_batch`, `unpack_results`). Reuse it for any new Colab job instead of writing another notebook generator; the proofreader batch (`kaggle_runner.prepare_colab_batch` / `apply_colab_results`) already does.
- The same pattern covers Qwen3-VL: `python -m doc_curation.pdf.ocr.qwen_vl stage … --colab --drive-upload` (or `package-colab`) writes `qwen_vl_batch.zip` + `qwen_vl_colab.ipynb`; `infer_qwen_vl` takes `--out-dir`/`--resume` and drops to the 8B model on a single T4. `doc_curation.pdf.ocr.qwen_vl.load_colab_results_zip()` loads its results.
- Other bulk VLM/`llama.cpp` footnote jobs (`doc_curation/llm/proofreader/kaggle_jobs/infer_vlm_footnotes`) now find a staged `audit_manifest.json` under `/content` too, but their tensor split is tuned for **2×T4** — Colab's single free T4 is not a drop-in substitute; keep those on Kaggle.

### Remote execution rules (Kaggle & Colab)

- Keep run scripts, dataset staging and a short README with kernel/dataset IDs and commands **in the project**, not only in `/tmp` — `/tmp` is wiped on session restart.
- For Tesseract jobs, install dependencies inside every run: `poppler-utils` for `pdf2image`, and language data via `tessdata_best/<lang>.traineddata` when apt lacks it (e.g. `tesseract-ocr-san`); confirm with `tesseract --list-langs`.
- Run CPU/Tesseract OCR **sequentially**. On a 4-vCPU remote box, 4 workers turn a 7 s page into a >120 s timeout — parallelism is a pessimisation for OCR.
- Wrap each page in `subprocess.run(..., timeout=…)` (or flush each VLM page row immediately to JSONL/text) so one pathological scan cannot hang the session and partial results survive.
- Kaggle publishes no logs or outputs until a kernel finishes, so `RUNNING` says nothing about progress. Prefer several short, targeted runs over one long one, and print per-chunk progress lines.
- Colab: confirm the GPU runtime *before* loading weights (`!nvidia-smi`, `torch.cuda.is_available()`) — the default runtime is CPU and the run wastes the session. Mount Drive **before** the batch so output survives; `/content` and any pip installs are lost each session.
  - Free tier limits are ~90 min idle and ~12 h total, so stage fewer pages per session and resume from the JSONL rather than restarting.
- Colab free tier also throttles/refuses GPU allocation at busy times; if `nvidia-smi` fails repeatedly, switch to Kaggle or retry later instead of retrying the OCR loop.
- **Agent-driven Chrome for Kaggle/Colab web UI control** (checking/stopping stuck sessions in Kaggle **Active Events**, clicking **Run all** / Drive OAuth in Colab): see the `browser` skill's agent-driven Chrome section (chrome-agent CDP launch/connect, login pattern, never the user's main profile).
- If a bulk job stalls twice, stop retrying. Count exactly which pages are actually needed and OCR only those.

## Report

Report the tool used (pdf text extraction, drive OCR or custom), the input paths, where the text/Markdown output landed, and anything skipped or left ambiguous.  
For remote GPU jobs say which platform ran it (Kaggle kernel id / Colab session), where the batch zip and results zip live, and whether any page was left un-OCR'd or resumed.

**Output format (standardized):** Always return/save the extracted text as Markdown with frontmatter metadata. Set `text_extraction_tools` to a list of `"tool YYYYMMDD"` strings (extraction date), e.g.

- `text_extraction_tools = ["drive 20261206"]` (Google Drive OCR) or `text_extraction_tools = ["indic_transliteration_font 20261206"]` (font/content-stream extraction); include one entry per tool used. Put the extracted text in the Markdown body. If a caller integrates this output into another Markdown file, retain this metadata.
