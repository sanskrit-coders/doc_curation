# Remote OCR Runners — Kaggle & Colab (`doc_curation::pdf::ocr`)

Runs VLM OCR models on a **remote GPU** — Kaggle (`NvidiaTeslaT4` / `2×T4`) or a free **Google Colab `1×T4`** — never on the local machine.

- **Chitrapathak-2 (`doc_curation::pdf::ocr::chitrapathak_ocr`):** `vishvasvasuki/chitrapathak-ocr-batch` · `vishvasvasuki/chitrapathak-ocr-infer` (`infer_chitrapathak_ocr.py`, `3B` FP16 fits `1×T4`)
- **Datalab Surya/Chandra (`doc_curation::pdf::ocr::datalab_ocr`):** `vishvasvasuki/datalab-ocr-batch` · `vishvasvasuki/datalab-ocr-infer` (`infer_datalab_ocr.py`, `surya-ocr-2` `0.65B` / `mitra-sanskrit-ocr` fit `1×T4`; `chandra-ocr-2` needs `2×T4`)
- **Sansar OCR 2B (`doc_curation::pdf::ocr::sansar_ocr`):** `vishvasvasuki/sansar-ocr-2b-batch` · `vishvasvasuki/sansar-ocr-2b-infer` (`infer_sansar_ocr.py`, pure printed Devanāgarī only, `1×T4`)
- **Qwen3-VL (`doc_curation::pdf::ocr::qwen_vl`):** `vishvasvasuki/qwen-vl-ocr-batch` · `vishvasvasuki/qwen-vl-ocr-infer` (`infer_qwen_vl.py`, auto-downshifts from `30B-A3B` to `8B` on `1×T4`)

## CLI Staging & Colab Packaging (`doc-curation ocr`)

```bash
# Single PDF or multi-PDF targets JSON -> Colab zip + .ipynb (optional --drive-upload)
doc-curation ocr chitrapathak-stage \
  --targets-json /path/to/targets.json \
  --staging-dir /tmp/opencode/chitra_stage \
  --colab --batch-name grantha_pilot --drive-upload

doc-curation ocr datalab-stage \
  --model surya \
  --targets-json /path/to/targets.json \
  --staging-dir /tmp/opencode/surya_stage \
  --colab --batch-name grantha_pilot --drive-upload

doc-curation ocr qwen-vl-stage \
  --targets-json /path/to/targets.json \
  --staging-dir /tmp/opencode/qwen_stage \
  --colab --batch-name grantha_pilot --drive-upload
```

Tracked target specs in this directory:
- `grantha_pilot_targets.json`: 10-page cross-script pilot (2 pp each across `visheSha-sUktAni_ta`, `dvAdasha-sUktam`, `taptachakrAnkana-vijaya-tUlAvatUlA`, `vedAnta-kaustubhaH`, and handwritten `shArIraka-dIpikA_grantha`) to benchmark `Chitrapathak-2` vs `surya-ocr-2` vs `Qwen3-VL-8B` on Grantha prints/manuscripts before running full books.
- `grantha_vaikhanasa_targets.json`: full 141-page Vaikhānasa Grantha batch (`visheSha-sUktAni_ta` 31p + `dvAdasha-sUktam` 53p + `taptachakrAnkana-vijaya-tUlAvatUlA` 57p).

Drive a staged Colab notebook unattended via logged-in `chrome-agent` CDP (pure Rust, auto-approves Drive OAuth and disconnects runtime on completion):

```bash
doc-curation remote-jobs colab-run --notebook <drive-file-id-or-url>
```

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
