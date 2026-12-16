# `sanskrit-hyphenator-slp1` — Distilled Local SLP1 Sanskrit Neural Hyphenator

Lightweight CPU-first ONNX weights (`7,948,812` parameters) for Sanskrit sandhi/*samāsa* hyphenation and optional syntactic clause soft-breaks (`  \n`).

- **Runtime Package:** `doc_curation.sanskrit.hyphenator` (`neural_slp1.py`, `slp1_codec.py`, `lexicon.py`)
- **Architecture, Training & Distillation Guide:** [`doc_curation/llm/proofreader/distill/README.md`](../../../llm/proofreader/distill/README.md)
- **Proofreading Benchmarks:** [`sanskrit-coders/llm-eval` Proofreading Comparison](https://sanskrit-coders.github.io/llm-eval/proofreading/llm-comparison/)
- **Kaggle ONNX Dataset / Distillation Kernel:** `vishvasvasuki/sanskrit-hyphenator-slp1-onnx` · `vishvasvasuki/sanskrit-hyphenator-slp1-distill`

---

## Artifacts (`config.json`, `distill_eval_report.json`)

| File | Size / Details | Notes |
|---|---|---|
| `hyphenator_slp1.onnx` | `30.4 MB` (FP32) | Default ONNX Runtime graph (`8` Conformer-Transformer layers, `d_model=256`, `vocab_size=80` Extended-SLP1) |
| `hyphenator_slp1_int8.onnx` | `7.88 MB` (INT8) | Quantized CPU variant |
| `config.json` | Model metadata | Extended-SLP1 alphabet (`80` chars), `d_model=256`, `n_layers=8` |
| `distill_eval_report.json` | Training & eval metrics | Trained on `44,000` curated `rAmAnujIya` sequences + `339` sandhi-verified `Qwen3-14B` teacher sequences (`22` epochs) |

---

## Evaluation Summary

- **Full hybrid pipeline (`hyphene` = ONNX + `BytesTrie` lexicon + merger-veto guard):** **`60/60` (`100.0%`)** on `hyphenations.toml` & `tests/hyphenator_test.py` in **`~3–16 ms`/sentence** on CPU (`<40 MB` RAM).
- **Raw ONNX tagger alone (zero lexicon):** `84.54%` exact separator F1 (`88.63%` recall, `80.81%` precision) at epoch 22; `39/60` (`65.0%`) raw adversarial edge-case pass before lexicon refinement.
- **Scope limit:** Preserves root characters verbatim (never emits `[[OLD|NEW]]` OCR typo repairs). Pair with [`qwen3-14b-sanskrit-lora`](../qwen3-14b-sanskrit-lora/MODEL_CARD.md) or Gemini 4 when OCR typo repair is needed.

---

## Input / Output Examples

```python
from doc_curation.sanskrit.hyphenator import hyphene, hyphenate_word

# Separable yaṇ sandhi -> hyphen; non-separable vowel merger -> kept intact
hyphenate_word("इत्येवम्")          # -> "इत्य्-एवम्"
hyphenate_word("स्वप्रकाशाद्वितीय")  # -> "स्वप्रकाशाद्वितीय"

# Mixed Markdown / Sanskrit prose (protects +++(...)+++ glosses and `code`)
text = "तत्र धर्मार्थकामानां कारणविशेषे निश्चिते सति ईक्षणादयः प्रवर्तन्ते।"
hyphene(text, clause_newlines=False)
# -> "तत्र धर्मार्थ-कामानां कारण-विशेषे निश्चिते सति ईक्षणादयः प्रवर्तन्ते।"

hyphene(text, clause_newlines=True)
# -> "तत्र धर्मार्थ-कामानां कारण-विशेषे निश्चिते सति  \nईक्षणादयः प्रवर्तन्ते।"
```
