---
name: ocr
description: OCRs PDFs and scans to text. Default is Google Drive OCR (doc_curation pdf/drive_ocr); custom Tesseract or other bulk batch jobs run on Kaggle or a Google Colab GPU, never on the local machine, and only when explicitly directed. Use when a PDF or scan must be OCR'd, whether standalone or as part of pdf-to-md.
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

## Special tools — custom / bulk VLM OCR (Kaggle or Colab)

Run custom or Kaggle/Colab VLM OCR when explicitly directed or when Drive/PDF extraction needs vision OCR. Custom (Tesseract, Kraken) and VLM OCR batch jobs run on **a remote GPU — Kaggle or Google Colab**, never on the local machine. Kaggle is better for unattended multi-run batches (dataset + kernel push, output survives a browser close); Colab is faster to start and interactive (no Kaggle quota/verification, free `T4`), but its sessions die on ~90 min idle / ~12 h and wipe `/content`, so batch in short runs and rely on `--resume`.

### Choosing an open-weights vision / OCR model

- **Multi-script Indic + Latin/English + tables/layouts (90–111 languages):**
  - `PaddlePaddle/PaddleOCR-VL-1.5` (`0.9B`, Apache-2.0): ultra-fast on `1×T4`, 111 languages (incl. Devanagari, Tamil, Telugu, and Bengali added in v1.5), handles tables & skewed/warped scans. Observed to hallucinates tamil.
  - `datalab-to/surya-ocr-2` (`~0.65B`, `qwen3_5`, OpenRAIL): compact `1×T4` layout analysis + multi-script OCR across 90+ languages.
  - `datalab-to/chandra-ocr-2` (`~5.3B`, `qwen3_5`, OpenRAIL): 90+ languages → Markdown/HTML/JSON with strong tables/forms/handwriting (tight on 16 GB `T4` — keep single-page batches or run quantized/`2×T4`).
- **Mixed scripts (English + Roman IAST diacritics + Devanagari), complex footnotes, or scan diff QA:** **`Qwen/Qwen3-VL`** — via `doc_curation.pdf.ocr.qwen_vl` (`infer_qwen_vl.py`) or `doc_curation/llm/proofreader/kaggle_jobs/infer_vlm_footnotes.py` (`unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF` `Q4_K_M` via `llama.cpp` across `2×T4`, falling back to `unsloth/Qwen3-VL-8B-Instruct-GGUF` on `1×T4`), `Qwen/Qwen3-VL-4B-Instruct` (FP16 on `1×T4`), or `diabolic6045/Sanskrit-Qwen2.5-VL-7B-Instruct-OCR`.
- **Printed Devanagari Sanskrit books: [`MuseMesh/sansar-ocr-2b`](https://huggingface.co/MuseMesh/sansar-ocr-2b)**
  - `2.2B` `Qwen/Qwen3.5-2B` VLM (`CC BY-NC 4.0` weights, Apache-2.0 tokenizer & `ocr_page.py`; requires `transformers>=5.18`, `accelerate`, `pillow`, `numpy`). `1.05%` median letter CER on 54 held-out Archive.org pages vs Google Cloud Vision `1.69%` and Archive.org `9.03%`. Easily fits in one 16 GB Kaggle `T4`/`P100` **or a free Colab `T4`** via `doc_curation.pdf.ocr.sansar_ocr` (`revision="v0.1.0"`).
  - *Preprocessing & runtime:* `ocr_page.py` trims near-white outer margins and resizes pages to `<= 1,800,000` pixels (sides multiples of 32). Split two-up / two-column scans *before* inference (`splitter.split_double_page_pdf`, `ocr_helper.split_two_column_images`) so columns do not read across. On Kaggle `NvidiaTeslaT4` (identical on a Colab `T4`), `transformers>=5.18` with `torch.bfloat16` (matching `ocr_page.py`) works cleanly (`~115–120 s/page` for ~1.1k tokens without `causal_conv1d` / `flash-linear-attention`; `infer_sansar_ocr.py` falls back to `float16` on failure), and watch for repeat-line loops hitting `max_new_tokens=3072` on degraded scans.
  - *Important limits:* Printed Devanagari Sanskrit only (Latin/IAST rare & un-evaluated; other Indic scripts & manuscripts unsupported); frequently omits running heads, page numbers (`[[Pnnn]]`), and footnotes (`[^n]`); Vedic accents & punctuation are outside its `1.05%` letter CER metric (`overall CER 3.50%`).
- **Historical / curved-baseline Devanagari manuscripts:** `tadad/midf-sanskrit-ocr` (Kraken BLLA v1.2 topline segmenter + PP-OCRv6 recognizer, `3.45%` CER on `M00638`).
- **Graphic Vedic svaras & cloud APIs:** Use `doc_curation.pdf.ocr.vedic_accent_cv` for printed udātta/svarita bars (`|`, `||`) and anudātta underlines (`_`); hosted fallbacks: `doc_curation.pdf.drive_ocr` (default), `doc_curation.pdf.google_vision_pdf`, or proprietary **Sarvam Vision** API (22 Indian languages + English; no open weights).

### Kaggle execution

```bash
# 1. stage pages + push the dataset; 2. stage/push the GPU kernel; 3. pull results
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr stage \
  --doc-id my_book --source /path/to/book.pdf --pages 12,13 \
  --staging-dir /tmp/sansar_stage --push
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr push-kernel --kernel-dir /tmp/sansar_kernel

~/.local/bin/kaggle kernels status vishvasvasuki/sansar-ocr-2b-infer
~/.local/bin/kaggle kernels output vishvasvasuki/sansar-ocr-2b-infer -p /tmp/sansar_out
```

The batch staged here can be re-packaged for Colab at any time with `package-colab --staging-dir /tmp/sansar_stage`.

### Colab execution (alternative to Kaggle)

`doc_curation.pdf.ocr.sansar_ocr` prepares everything Colab needs — a batch zip with the runner script inside, and a ready-to-run notebook:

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

Report the tool used (drive OCR or custom), the input paths, where the OCR output landed, and anything skipped or left ambiguous. For remote GPU jobs say which platform ran it (Kaggle kernel id / Colab session), where the batch zip and results zip live, and whether any page was left un-OCR'd or resumed.
