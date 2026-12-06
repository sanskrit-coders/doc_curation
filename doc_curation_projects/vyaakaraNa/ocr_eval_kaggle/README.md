# Mahābhāṣya Vision OCR Benchmark (Kaggle `2×T4`)

Evaluates open-weights vision OCR models listed in the `text-extraction-ocr` skill alongside Google Drive OCR (`drive_ocr`) on 7 representative hard pages from the Mahābhāṣya project:

- **Dataset ID:** `vishvasvasuki/mahabhashya-ocr-eval`
  - `charu_p011_pas.png`, `charu_p012_svara.png` — Charudev Shastri (pure Devanāgarī Sanskrit + Hindi + footnotes + Vedic accents)
  - `sub_p082_mixed.png`, `sub_p086_trilingual.png`, `sub_p087_tamil.png`, `sub_p088_vedic.png`, `sub_p256_vrddhi.png` — Subrahmanya Sastri Vol. I (mixed English + Roman IAST + inline Devanāgarī + Vedic accents + Tamil quote + footnotes)

- **Kaggle Kernel IDs:**
  - `vishvasvasuki/mahabhashya-ocr-eval-hf` (`hf_eval/eval_hf_models.py`) — `PaddlePaddle/PaddleOCR-VL-1.5`, `datalab-to/surya-ocr-2`, `datalab-to/chandra-ocr-2`, `MuseMesh/sansar-ocr-2b`
  - `vishvasvasuki/mahabhashya-ocr-eval-qwen3vl` (`qwen3vl_eval/eval_qwen3vl.py`) — `unsloth/Qwen3-VL-8B-Instruct-GGUF` (`Q4_K_M`) and `unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF` (`UD-Q2_K_XL`)

## Page provenance (re-render for future evals)

`sub_pNNN` / `charu_pNNN` = **1-based** PDF page of the source file; `kn_smk` files were rendered from **0-based** indices (filenames keep the index).

| Page files | Source | PDF page (printed) | Render |
|---|---|---|---|
| `charu_p011_pas.png`, `charu_p012_svara.png` | archive.org [`in.ernet.dli.2015.406302`](https://archive.org/details/in.ernet.dli.2015.406302) → `2015.406302.Vyakaran-Mahabhashya.pdf` (local zip `~/Downloads/vyakaran-mahabhashya-charudev-shastri.zip`) | 11, 12 (6, 7) | `dpi=220` |
| `sub_p082_mixed.png`, `sub_p086_trilingual.png`, `sub_p087_tamil.png`, `sub_p088_vedic.png`, `sub_p256_vrddhi.png` | archive.org [`LecturesOnPatanjalisVyakaranaMahabhashya1`](https://archive.org/details/LecturesOnPatanjalisVyakaranaMahabhashya1) → `LecturesMahabhasya.pdf` | 82, 86, 87, 88, 256 (9, 13, 14, 15, 183) | `dpi=220` |
| `kn_smk_p030.png`, `kn_smk_p050.png` | `/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/venkaTanAthaH/rts/smk/rts-kn_smk_1.pdf` (Sāracandrikā Kannada edition) | **0-based** 30, 50 → PDF 31, 51 (Kannada intro folio `xi`; RTS main-text start) | `dpi=200, colorspace=pymupdf.csRGB` |

```python
import pymupdf
doc = pymupdf.open("LecturesMahabhasya.pdf")
for pno in (82, 86, 87, 88, 256):
    doc[pno - 1].get_pixmap(dpi=220).save(f"sub_p{pno:03d}.png")
```

Only the 7 Mahābhāṣya pages are in the Kaggle dataset; the 2 Kannada pages were scored locally (Gemini/Claude/Drive) from `/tmp/opencode/ocr_eval_dataset/`, which `/tmp` wipes — re-render them with the table above.

### Adding a model

- HF `transformers` path: copy `run_surya2()` in `hf_eval/eval_hf_models.py`, change `model_id`, add it to the `for fn in (run_paddle, run_surya2, …)` loop, then `kaggle kernels push -p hf_eval`.
- `doc_curation.pdf.ocr.datalab_ocr` path: `stage --model <hf-model-id>` (unknown ids get the surya prompt, so `buddhist-nlp/mitra-sanskrit-ocr` runs as a drop-in surya fine-tune).
- Score with `score_eval.py out1.jsonl out2.jsonl …`; each row is `{model, file, status, elapsed_s, text}` and `elapsed_s` feeds the `s/pg` column.

## Measured Results (2026-12-02/03, Kaggle `2×T4`)

| Model | All CER | Charu (Deva) | Sub (Mixed) | Inline Deva | Tamil | IAST Recall | Svara | `s/pg` | Loops |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `datalab-to/surya-ocr-2` (`0.65B`, HF `bf16`) | **3.44%** | **2.61%** | **3.93%** | **4.80%** | **8.57%** | 32% | 0% | 133.4 | 0 |
| `datalab-to/chandra-ocr-2` (`5.3B`, 1st-pass dedup) | **3.41%** | **2.32%** | 4.07% | 9.34% | 50.48% | **85%** | 0% | 344.0* | 0* |
| Google Drive OCR (`drive_ocr`) | 4.77% | 5.42% | 4.38% | 7.32% | **8.57%** | 25% | **10%** | **2.9** | 0 |
| `Qwen3-VL-30B-A3B` (`UD-Q2_K_XL`, `llama-server`) | 7.56% | 7.27% | 7.73% | 22.58% | 100.00% | **92%** | 0% | 36.9 | 0 |
| `Qwen3-VL-8B` (`Q4_K_M`, `llama-server`) | 8.39% | 10.30% | 7.24% | 17.32% | 36.19% | 82% | 0% | 55.1 | 0 |
| `MuseMesh/sansar-ocr-2b` (`2.2B`, `v0.1.0`) | 169.46% | **2.61%** | 269.95% | 856.31% | 100.00% | 3% | 0% | 181.3 | 1+ |
| `PaddlePaddle/PaddleOCR-VL-1.5` (`0.9B`) | 52.84% | 47.98% | 55.77% | 133.08% | 97.14% | 36% | 0% | 2459.0 | 3+ |

*\*`chandra-ocr-2` wrapped back to top-of-page in raw HF greedy decoding (`180.41%` CER raw before 1st-pass block dedup); run via `chandra-ocr`/`vllm` or dedup repeated `data-bbox` passes.*

## Token-Limited / Paid Vision Models (9 pages: 7 Mahābhāṣya + 2 Kannada, 2026-12-03..05)

| Model | `All7` | `All9` | Charu (Deva) | Sub (Mixed) | InlDeva | Tamil | Kannada | IAST% | Svara | `s/pg` | Notes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `Gemini 4 Neon (high)` | **0.67%** | **0.78%** | **0.94%** | **0.50%** | 0.56% | **0.00%** | **1.19%** | 99% | **100%** | 147.5 | #1 overall; slow (~2.5 min/pg) |
| `Gemini 4 Hydrogen (high)` | **0.97%** | **1.05%** | 1.97% | **0.37%** | **0.35%** | 1.90% | 1.33% | **100%** | **100%** | 76.2 | Beats `Neon (low)` overall & on Mixed+Kannada |
| `Gemini 4 Neon (low)` | **1.03%** | 1.27% | **1.16%** | 0.95% | **0.35%** | 2.86% | 2.16% | **100%** | **100%** | **13.1** | Fastest `~1%` Deva+Svara; weaker on Kannada (`2.16%`) |
| `Gemini 4 Carbon (medium)` | 1.13% | 1.22% | 1.72% | 0.77% | 1.01% | **0.00%** | 1.57% | 99% | 98% | 181.6 | Very slow (~3 min/pg) |
| `Gemini 4 Neon (medium)` | 1.16% | **1.15%** | 1.68% | 0.85% | **0.35%** | 3.81% | **1.12%** | 99% | **100%** | 54.6 | #1 Kannada (`1.12%`) |
| `Gemini 4 Hydrogen (medium)` | 1.19% | 1.24% | 1.65% | 0.91% | **0.20%** | 1.90% | 1.43% | **100%** | **100%** | **25.2** | Best overall quality/speed/cost balance (2.2× faster than `Neon medium`) |
| `Gemini 4 Carbon (low)` | 1.42% | 1.52% | 1.70% | 1.25% | 0.86% | **0.00%** | 1.92% | **100%** | 96% | 28.9 | Slower than `Hydrogen (low)` |
| `Gemini 4 Hydrogen (low)` | 1.44% | 1.49% | 2.17% | 1.01% | **0.35%** | **0.00%** | 1.64% | **100%** | 96% | **8.7** | Fastest `<1.5%` tier; strong Tamil & Kannada |
| `Muse (muse-wonder-1.0)` (4/7, dedup) | 1.53% | — | 1.95% | 0.77% | 0.32% | 1.90% | — | **100%** | 0% | ~38.0 | Tight 5-hr quota (~5 dense pages); plain stdout duplicated long pages |
| `Claude Opus 5.5 (low)` | 1.56% | 1.55% | 2.98% | **0.70%** | **0.25%** | **0.00%** | 1.53% | **100%** | **100%** | 21.3 | #1 Claude tier; excels on Mixed+Tamil+Kannada+Svara, weaker on pure Deva+Hindi |
| `Claude Opus 5.5 (high)` | 1.59% | 1.65% | 3.01% | 0.74% | 0.30% | **0.00%** | 1.88% | **100%** | **100%** | 30.7 | No gain over `Opus 5.5 (low)` |
| `Claude Sonnet 5.5 (low)` | 1.81% | 1.76% | 3.08% | 1.04% | 0.61% | 3.81% | 1.60% | 99% | 52% | 16.2 | Drops 48% Vedic svaras; `medium`/`high` drop 100% svaras (`0%`) |
| `Claude Sonnet 5.5 (medium)` | 1.81% | 1.92% | 2.91% | 1.14% | 0.71% | 2.86% | 2.34% | 99% | 0% | 16.0 | `0%` Vedic svara |
| `Claude Sonnet 5.5 (high)` | 1.86% | 1.93% | 3.10% | 1.11% | 0.66% | 2.86% | 2.20% | 99% | 0% | 16.4 | `0%` Vedic svara |
| `Claude Opus 5.5 (medium)` | 1.87% | 1.93% | 3.45% | 0.92% | **0.25%** | **0.00%** | 2.16% | **100%** | **100%** | 24.2 | Outperformed by `Opus 5.5 (low)` |
| `Gemini 3 Flash Preview` (`gemini_friends`, 1/7 Deva) | 2.55% | — | 2.55% | — | — | — | — | — | — | backoff | Free-tier rotated keys |
| `Muse (muse-ember-1.0)` (1/7) | 2.90% | — | — | 2.90% | 3.97% | 10.48% | — | 90% | 0% | 20.8 | Weaker than Wonder on same quota |
| `Gemini 3.5 Flash Lite` (7/7) | 3.50% | — | 5.13% | 2.52% | 4.85% | 15.24% | *retired* | 80% | 40% | 5.0 | Retired in `agy` |
| `Google Drive OCR (drive_ocr)` | 4.77% | 5.16% | 5.42% | 4.38% | 7.32% | 8.57% | 6.63% | 25% | 10% | **5.0** | Cloud baseline |

## Pull & Score

```bash
~/.local/bin/kaggle kernels output vishvasvasuki/mahabhashya-ocr-eval-hf -p /tmp/opencode/ocr_eval_out_hf
~/.local/bin/kaggle kernels output vishvasvasuki/mahabhashya-ocr-eval-qwen3vl -p /tmp/opencode/ocr_eval_out_qwen
~/gitland/python_venv/bin/python doc_curation_projects/vyaakaraNa/ocr_eval_kaggle/score_eval.py \
  /tmp/opencode/ocr_eval_out_hf/hf_ocr_eval.jsonl \
  /tmp/opencode/ocr_eval_out_qwen/qwen3vl_ocr_eval.jsonl
```
