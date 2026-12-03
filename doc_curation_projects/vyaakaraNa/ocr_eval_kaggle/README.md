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

## Pull & Score

```bash
~/.local/bin/kaggle kernels output vishvasvasuki/mahabhashya-ocr-eval-hf -p /tmp/opencode/ocr_eval_out_hf
~/.local/bin/kaggle kernels output vishvasvasuki/mahabhashya-ocr-eval-qwen3vl -p /tmp/opencode/ocr_eval_out_qwen
~/gitland/python_venv/bin/python doc_curation_projects/vyaakaraNa/ocr_eval_kaggle/score_eval.py \
  /tmp/opencode/ocr_eval_out_hf/hf_ocr_eval.jsonl \
  /tmp/opencode/ocr_eval_out_qwen/qwen3vl_ocr_eval.jsonl
```
