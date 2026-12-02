---
name: ocr
description: OCRs PDFs and scans to text. Default is Google Drive OCR (doc_curation pdf/drive_ocr); custom Tesseract or other bulk batch jobs run on Kaggle or Colab, never on the local machine, and only when explicitly directed. Use when a PDF or scan must be OCR'd, whether standalone or as part of pdf-to-md.
---

OCR the PDF or scan you are given.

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

## Special tools — custom / bulk & Kaggle VLM OCR

Run custom or Kaggle VLM OCR when explicitly directed or when Drive/PDF extraction needs vision OCR. Custom (Tesseract, Kraken) and VLM OCR batch jobs run on **Kaggle or Colab**, never on the local machine.

### Choosing a Kaggle open-weights vision / OCR model

- **Multi-script Indic + Latin/English + tables/layouts (90–111 languages):**
  - `PaddlePaddle/PaddleOCR-VL-1.5` (`0.9B`, Apache-2.0): ultra-fast on `1×T4`, 111 languages (incl. Devanagari, Tamil, Telugu, and Bengali added in v1.5), handles tables & skewed/warped scans.
  - `datalab-to/surya-ocr-2` (`~0.65B`, `qwen3_5`, OpenRAIL): compact `1×T4` layout analysis + multi-script OCR across 90+ languages.
  - `datalab-to/chandra-ocr-2` (`~5.3B`, `qwen3_5`, OpenRAIL): 90+ languages → Markdown/HTML/JSON with strong tables/forms/handwriting (tight on 16 GB `T4` — keep single-page batches or run quantized/`2×T4`).
- **Mixed scripts (English + Roman IAST diacritics + Devanagari), complex footnotes, or scan diff QA:** **`Qwen/Qwen3-VL`** — e.g. `unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF` (`Q4_K_M`) via `llama.cpp` across `2×T4` (as in `doc_curation/llm/proofreader/kaggle_jobs/infer_vlm_footnotes.py`), `Qwen/Qwen3-VL-4B-Instruct` (FP16 on `1×T4`), or `Qwen/Qwen3-VL-8B-Instruct` in 4-bit (community Sanskrit fine-tune: `diabolic6045/Sanskrit-Qwen2.5-VL-7B-Instruct-OCR`).
- **Printed Devanagari Sanskrit books: [`MuseMesh/sansar-ocr-2b`](https://huggingface.co/MuseMesh/sansar-ocr-2b)**
  - `2.2B` `Qwen/Qwen3.5-2B` VLM (`CC BY-NC 4.0` weights, Apache-2.0 tokenizer & `ocr_page.py`; requires `transformers>=5.18`, `accelerate`, `pillow`, `numpy`). `1.05%` median letter CER on 54 held-out Archive.org pages vs Google Cloud Vision `1.69%` and Archive.org `9.03%`. Easily fits in one 16 GB Kaggle `T4`/`P100` via `doc_curation.pdf.ocr.sansar_ocr` (`revision="v0.1.0"`).
  - *Preprocessing & runtime:* `ocr_page.py` trims near-white outer margins and resizes pages to `<= 1,800,000` pixels (sides multiples of 32). Split two-up / two-column scans *before* inference (`splitter.split_double_page_pdf`, `ocr_helper.split_two_column_images`) so columns do not read across. On NVIDIA Tesla `T4` (which lacks native hardware `bf16`), check `float16` vs `bfloat16` on a tiny probe before bulk batches (`ocr_page.py` defaults to `torch.bfloat16` on CUDA), and watch for repeat-line loops hitting `max_new_tokens=3072` on degraded scans.
  - *Important limits:* Printed Devanagari Sanskrit only (Latin/IAST rare & un-evaluated; other Indic scripts & manuscripts unsupported); frequently omits running heads, page numbers (`[[Pnnn]]`), and footnotes (`[^n]`); Vedic accents & punctuation are outside its `1.05%` letter CER metric (`overall CER 3.50%`).
- **Historical / curved-baseline Devanagari manuscripts:** `tadad/midf-sanskrit-ocr` (Kraken BLLA v1.2 topline segmenter + PP-OCRv6 recognizer, `3.45%` CER on `M00638`).
- **Graphic Vedic svaras & cloud APIs:** Use `doc_curation.pdf.ocr.vedic_accent_cv` for printed udātta/svarita bars (`|`, `||`) and anudātta underlines (`_`); hosted fallbacks: `doc_curation.pdf.drive_ocr` (default), `doc_curation.pdf.google_vision_pdf`, or proprietary **Sarvam Vision** API (22 Indian languages + English; no open weights).

### Kaggle execution rules

- Keep run scripts, dataset staging and a short README with kernel/dataset IDs and commands **in the project**, not only in `/tmp` — `/tmp` is wiped on session restart.
- For Tesseract jobs, install dependencies inside every run: `poppler-utils` for `pdf2image`, and language data via `tessdata_best/<lang>.traineddata` when apt lacks it (e.g. `tesseract-ocr-san`); confirm with `tesseract --list-langs`.
- Run CPU/Tesseract OCR **sequentially**. On a 4-vCPU Kaggle box, 4 workers turn a 7 s page into a >120 s timeout — parallelism is a pessimisation for OCR.
- Wrap each page in `subprocess.run(..., timeout=…)` (or flush each VLM page row immediately to JSONL/text) so one pathological scan cannot hang the session and partial results survive.
- Kaggle publishes no logs or outputs until a kernel finishes, so `RUNNING` says nothing about progress. Prefer several short, targeted runs over one long one, and print per-chunk progress lines.
- If a bulk job stalls twice, stop retrying. Count exactly which pages are actually needed and OCR only those.

## Report

Report the tool used (drive OCR or custom), the input paths, where the OCR output landed, and anything skipped or left ambiguous.
