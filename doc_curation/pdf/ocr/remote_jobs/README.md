# Sansar OCR 2B remote runner — Kaggle & Colab (`doc_curation.pdf.ocr.sansar_ocr`)

Runs [`MuseMesh/sansar-ocr-2b`](https://huggingface.co/MuseMesh/sansar-ocr-2b) (`v0.1.0`, `CC BY-NC 4.0`) on a **remote GPU** — Kaggle (`NvidiaTeslaT4` kernel) or a free **Google Colab T4** — for printed Devanāgarī Sanskrit scan pages. Never run it on the local machine.

- **Kaggle dataset ID:** `vishvasvasuki/sansar-ocr-2b-batch`
- **Kaggle kernel ID:** `vishvasvasuki/sansar-ocr-2b-infer` (`infer_sansar_ocr.py`, `kernel-metadata.json`)
- **Colab artifacts:** `sansar_ocr_batch.zip` + `sansar_ocr_colab.ipynb`, both written into the staging dir by `package-colab`
- **Qwen3-VL dataset / kernel (`doc_curation.pdf.ocr.qwen_vl`):** `vishvasvasuki/qwen-vl-ocr-batch` · `vishvasvasuki/qwen-vl-ocr-infer` (`infer_qwen_vl.py`, `qwen-vl-kernel-metadata.json`)

## C. Qwen3-VL Mixed-Script OCR & Scan QA (Kaggle `2×T4` / `1×T4`)

```bash
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.qwen_vl stage \
  --task-id page_audit \
  --source /path/to/book.pdf \
  --pages 841 \
  --halves \
  --staging-dir /tmp/qwen_vl_stage \
  --push

~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.qwen_vl push-kernel \
  --kernel-dir /tmp/qwen_vl_kernel

~/.local/bin/kaggle kernels status vishvasvasuki/qwen-vl-ocr-infer
~/.local/bin/kaggle kernels output vishvasvasuki/qwen-vl-ocr-infer -p /tmp/qwen_vl_out
```

`infer_qwen_vl.py` is also platform-neutral (`/kaggle/input`, `/content`, Drive, or an explicit
manifest; `--out-dir`, `--resume`). On a single Colab T4 it automatically switches from
`Qwen3-VL-30B-A3B-Q4_K_M` to `Qwen3-VL-8B-Instruct-Q4_K_M`:

```bash
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.qwen_vl stage \
  --task-id page_audit --source /path/to/book.pdf --pages 841 --halves \
  --staging-dir /tmp/qwen_vl_stage --colab --drive-upload
```

`infer_sansar_ocr.py` is platform-neutral: it finds `manifest.json` under `/kaggle/input`, `/content`, `/content/drive/MyDrive` or an explicit path, writes results to `/kaggle/working` (Kaggle) or `--out-dir` (Colab), flushes each page to JSONL, and `--resume` skips pages already done.

## A. Kaggle (unattended, longest runs)

```bash
# 1. Stage targeted PDF pages and push the dataset
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr stage \
  --doc-id my_book \
  --source /path/to/book.pdf \
  --pages 12,13 \
  --staging-dir /tmp/sansar_stage \
  --push

# 2. Push & run the Kaggle GPU kernel, then pull results
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr push-kernel \
  --kernel-dir /tmp/sansar_kernel

~/.local/bin/kaggle kernels status vishvasvasuki/sansar-ocr-2b-infer
~/.local/bin/kaggle kernels output vishvasvasuki/sansar-ocr-2b-infer -p /tmp/sansar_out
```

## B. Google Colab (interactive, no Kaggle quota)

```bash
# Stage + package in one go (drop --drive-upload to skip Drive; see below)
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr stage \
  --doc-id my_book \
  --source /path/to/book.pdf \
  --pages 12,13 \
  --staging-dir /tmp/sansar_stage \
  --colab --drive-upload

# …or package an already-staged batch
~/gitland/python_venv/bin/python -m doc_curation.pdf.ocr.sansar_ocr package-colab \
  --staging-dir /tmp/sansar_stage --drive-upload
```

Then:

1. Open `sansar_ocr_colab.ipynb` in Colab (from the uploaded Drive copy, or **File → Upload notebook**).
2. **Runtime → Change runtime type → T4 GPU.**
3. Make `sansar_ocr_batch.zip` available: it is already in the Drive folder used by `--drive-upload`, otherwise drag it into the notebook's **Files** pane.
4. **Runtime → Run all.** The notebook gates on `nvidia-smi`, unpacks the batch, runs `infer_sansar_ocr.py --resume` writing results straight to `MyDrive/sansar_ocr/<batch>/` (finished pages survive a disconnect), then posts `<batch>_results.zip` to `MyDrive/sansar_ocr/` plus a browser download.

```python
# Local: load results posted back from Colab
from doc_curation.pdf.ocr.sansar_ocr import load_colab_results_zip

rows = load_colab_results_zip("/path/to/my_book_results.zip")
print([(r["page_id"], r["status"], r["has_repeat_loop"]) for r in rows])
```

`--drive-upload` uses `curation_utils.google.drive` (the `SANSAR_DRIVE_KEY` / `ocr_app_oauth.json` OAuth key) and uploads the zip + notebook into that client's Drive folder. Use the **OAuth** key (as Drive OCR does), not a service-account key — service-account-owned files are invisible to your Colab session. The notebook searches Drive by zip name, so any subfolder works.

## Notes

- Free Colab disconnects on ~90 min idle / ~12 h wall clock and wipes `/content`; keep batches to a few dozen pages and rely on `--resume` (the JSONL is flushed after every page).
- Split two-up / two-column scans before staging (`--split-two-column`, or `splitter.split_double_page_pdf`).
- `load_sansar_ocr_results()` / `load_colab_results_zip()` add `has_repeat_loop`, which flags degenerate repeated-line hallucinations from hitting `max_new_tokens=3072` on degraded scans.
