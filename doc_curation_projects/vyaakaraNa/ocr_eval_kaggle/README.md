# Mahābhāṣya Vision OCR Benchmark (Kaggle `2×T4`)

Evaluates open-weights vision OCR models listed in the `ocr` skill alongside Google Drive OCR (`drive_ocr`) on 7 representative hard pages from the Mahābhāṣya project:

- **Dataset ID:** `vishvasvasuki/mahabhashya-ocr-eval`
  - `charu_p011_pas.png`, `charu_p012_svara.png` — Charudev Shastri (pure Devanāgarī Sanskrit + Hindi + footnotes + Vedic accents)
  - `sub_p082_mixed.png`, `sub_p086_trilingual.png`, `sub_p087_tamil.png`, `sub_p088_vedic.png`, `sub_p256_vrddhi.png` — Subrahmanya Sastri Vol. I (mixed English + Roman IAST + inline Devanāgarī + Vedic accents + Tamil quote + footnotes)

- **Kaggle Kernel IDs:**
  - `vishvasvasuki/mahabhashya-ocr-eval-hf` (`hf_eval/eval_hf_models.py`) — `PaddlePaddle/PaddleOCR-VL-1.5`, `datalab-to/surya-ocr-2`, `datalab-to/chandra-ocr-2`, `MuseMesh/sansar-ocr-2b`
  - `vishvasvasuki/mahabhashya-ocr-eval-qwen3vl` (`qwen3vl_eval/eval_qwen3vl.py`) — `unsloth/Qwen3-VL-8B-Instruct-GGUF` (`Q4_K_M`) and `unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF` (`UD-Q2_K_XL`)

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

## Token-Limited / Paid Vision Models (same 7 pages, 2026-12-03)

| Model | All CER | Charu (Deva) | Sub (Mixed) | Inline Deva | Tamil | IAST Recall | Svara | `s/pg` | Notes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `Gemini 4 Neon` (`antigravity-gemini-4-neon-low`) | **1.03%** | **1.16%** | **0.95%** | **0.35%** | 2.86% | **100%** | **100%** | ~8 | #1 overall; only model with 100% Vedic svara |
| `Gemini 4 Hydrogen` (`antigravity-gemini-4-hydrogen-low`) | **1.44%** | 2.17% | 1.01% | **0.35%** | **0.00%** | **100%** | **96%** | ~6 | Best cost/quality sweet spot (half Neon's list price) |
| `Muse (muse-wonder-1.0)` (4/7, dedup) | **1.53%** | **1.95%** | **0.77%** | **0.32%** | 1.90% | **100%** | 0% | ~38 | Superb non-Vedic accuracy; 5-hr quota hit after ~5 pages (`429`); plain stdout duplicated long pages (use `--json`) |
| `Gemini 3 Flash Preview` (`gemini_friends`, 1/7 Deva) | 2.55% | 2.55% | — | — | — | — | — | backoff | Free-tier rotated keys (`gemini-2.5-flash` returned 404 retired) |
| `Muse (muse-ember-1.0)` (1/7) | 2.90% | — | 2.90% | 3.97% | 10.48% | 90% | 0% | ~21 | Weaker than Wonder on same quota window |
| `Gemini 3.5 Flash Lite` (`antigravity-gemini-3.5-flash-lite`) | 3.50% | 5.13% | 2.52% | 4.85% | 15.24% | 80% | 40% | ~5 | Cheapest paid tier for mixed English+IAST+Deva |

## Pull & Score

```bash
~/.local/bin/kaggle kernels output vishvasvasuki/mahabhashya-ocr-eval-hf -p /tmp/opencode/ocr_eval_out_hf
~/.local/bin/kaggle kernels output vishvasvasuki/mahabhashya-ocr-eval-qwen3vl -p /tmp/opencode/ocr_eval_out_qwen
~/gitland/python_venv/bin/python doc_curation_projects/vyaakaraNa/ocr_eval_kaggle/score_eval.py \
  /tmp/opencode/ocr_eval_out_hf/hf_ocr_eval.jsonl \
  /tmp/opencode/ocr_eval_out_qwen/qwen3vl_ocr_eval.jsonl
```
