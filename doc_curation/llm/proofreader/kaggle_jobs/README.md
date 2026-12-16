# Sanskrit Proofreader, Hyphenator & Interleaver LLM (`Qwen3-14B`)

Text-only QLoRA adapter on **`Qwen/Qwen3-14B`** (also compatible with **`Qwen/Qwen3-14B-AWQ`** on 1×T4 Colab/Kaggle and **`Qwen/Qwen3-32B-AWQ`** on 2×T4 Kaggle) covering:

1. **`proofreader-hyphenator` skill:**
   - Separable sandhi & compound splitting (`-` within samāsa, `–` at upapada seams, space at pada seams) with **absolute non-separable merger veto** (`धर्मार्थ`, `स्वप्रकाशाद्वितीय`, `महोत्सव`, `सदैव` kept whole) — including embedded Sanskrit inside English/Indic prose.
   - Inline source-error suggestions `[[OLD|NEW]]` & illegible markers `[[??]]`, page markers `[[P64]]`, footnotes `[^12_1]`, and `<details><summary>मूलम्</summary>` preservation.
   - **Instruction-conditioned formatting:** Toggle `clause_newlines=True` (separating intra-sentence syntactic phrases/clauses onto soft-broken lines `  \n`) or pass custom rules via `extra_instructions="..."`.
   - **Deterministic Python post-guards (`guards.py`):** Pre-masks `मूलम्` blocks, snaps back any accidental merger-veto violations, and wraps any silent lexical edit into `[[OLD|NEW]]`.
2. **`commentary-translation` skill ("no retyping, ever"):**
   - Native cursor-index alignment for `doc_curation.llm.translation_matcher` (`{"starts": ..., "skip": ..., "next_en": ...}`).
   - Multi-role commentary & translation segment-to-core JSON alignment (`interleave_helper.py`: `viniyoga`, `avatarika`, `translation`, `tika`, `note`, `viniyoga_sangraha`, `heading`), enforcing `sarvASh_TIkAH` vs `sarva-prastutiH` placement rules.
3. **`accenting` skill (lexicon-grounded `पद-पाठः (यान्त्रिकः)`):**
   - `accent_helper.py` retrieves candidate accents from `rv-padasvara-dev` / `kyv-ts-padasvara` / `av-padasvara` / `mw-cologne` + `accent.to_US_accents(मूलम्)` and produces `<details><summary>पद-पाठः (यान्त्रिकः...)</summary>` blocks for `reconciler.py` & `validator.py`.
   - Open-ended `grammar` sūtra Q&A is intentionally left to deterministic `vidyut`/`airaavata` & `aShTAdhyAyI-com-data` to keep the adapter lean (~120 MB) and hallucination-free.

---

## Local & Kaggle Identifiers

- **Local Saved LoRA Adapter (`DEFAULT_LOCAL_ADAPTER_DIR`):** `doc_curation/data/models/qwen3-14b-sanskrit-lora/` (persisted via `save_adapter_locally()`, with `*.safetensors` and `tokenizer.json` git-ignored while tracking `adapter_config.json` and `eval_report.json`)
- **Hugging Face Repo:** [`sanskrit-coders/qwen3-14b-sanskrit-lora`](https://huggingface.co/sanskrit-coders/qwen3-14b-sanskrit-lora)
- **Training Dataset:** `vishvasvasuki/sanskrit-proofreader-sft-data`
- **Training Kernel:** `vishvasvasuki/qwen3-14b-sanskrit-proofreader` (`2× NvidiaTeslaT4`)
- **Trained LoRA Adapter Dataset:** `vishvasvasuki/qwen3-14b-sanskrit-proofreader-lora`
- **Batch Inference Kernel:** `vishvasvasuki/qwen3-14b-sanskrit-proofreader-infer`
- **VLM Footnote-Audit Dataset:** `vishvasvasuki/kane-vlm-footnote-audit-batch`
- **VLM Footnote-Audit Kernel:** `vishvasvasuki/kane-vlm-footnote-audit` (`2× NvidiaTeslaT4`)

---

## Usage

### A. Interactive / Streaming via Colab or Kaggle Tunnel (`vLLM` + `doc_curation`)

On a Colab 1×T4 or Kaggle 1×/2×T4 notebook:

```bash
pip install -q vllm
vllm serve Qwen/Qwen3-14B-AWQ \
  --dtype float16 --quantization awq \
  --enable-lora --lora-modules sanskrit-proofreader=/path/to/adapter \
  --max-model-len 4096 \
  --speculative-config '{"method":"ngram","num_speculative_tokens":5,"prompt_lookup_max":4}' \
  --port 8000
# Expose with: cloudflared tunnel --url http://localhost:8000
```

Then locally in `~/gitland/python_venv/bin/python`:

```python
from doc_curation.llm.proofreader import ProofreaderBackend, build_system_prompt, proofread_text
from doc_curation.llm import text_chunker
from md_curation import library

backend = ProofreaderBackend(
    base_url="https://<tunnel>.trycloudflare.com/v1",
    model_id="sanskrit-proofreader",
)

# 1. Single string (with intra-sentence clause newlines enabled!)
out = proofread_text(
    raw_markdown,
    backend=backend,
    clause_newlines=True,
    suggest_corrections=True,
    extra_instructions="Keep short quotations inline in double quotes.",
)

# 2. Whole directory via doc_curation text_chunker
prompt = build_system_prompt(clause_newlines=True, suggest_corrections=True)
library.apply_function(
    fn=text_chunker.process_text_chunks,
    dir_path="/path/to/md_dir",
    prompt=prompt,
    backend=backend,
)
```

### B. Rebuilding Dataset & Retraining on Kaggle

```bash
PYTHONPATH=/home/vvasuki/gitland/sanskrit-coders/doc_curation \
  ~/gitland/python_venv/bin/python -m doc_curation.llm.proofreader.dataset \
  --out-dir /tmp/sft_data
~/.local/bin/kaggle datasets version -p /tmp/sft_data -m "Update SFT data"
~/.local/bin/kaggle kernels push -p doc_curation/llm/proofreader/kaggle_jobs/kernel_train
```

### C. VLM Scan-Verified Footnote Audit (`2×T4` Multimodal `Qwen3-VL`)

- **Staged Batch Dataset:** `vishvasvasuki/kane-vlm-footnote-audit-batch`
- **VLM Audit Kernel:** `vishvasvasuki/kane-vlm-footnote-audit` (`vlm-footnote-kernel-metadata.json` / `infer_vlm_footnotes.py`, `2× NvidiaTeslaT4`)

```bash
# 1. Stage remaining .md files + 400/800 dpi bottom crops and push dataset
PYTHONPATH=/home/vvasuki/gitland/sanskrit-coders/doc_curation \
  ~/gitland/python_venv/bin/python -m doc_curation.llm.proofreader.kaggle_jobs.vlm_footnote_auditor stage \
  --history-dir /home/vvasuki/gitland/vishvAsa/kalpAntaram/content/dharmaH/nibandhaH/en/kANe/history \
  --staging-dir /path/to/stage \
  --v4-crops-dir /path/to/fn_400dpi/v4 \
  --v3-crops-dir /path/to/fn_400dpi/v3 \
  --push

# 2. Push & run Kaggle VLM kernel, then pull /kaggle/working/footnote_diffs.jsonl
PYTHONPATH=/home/vvasuki/gitland/sanskrit-coders/doc_curation \
  ~/gitland/python_venv/bin/python -m doc_curation.llm.proofreader.kaggle_jobs.vlm_footnote_auditor push-kernel \
  --kernel-dir /path/to/kernel_stage
~/.local/bin/kaggle kernels output vishvasvasuki/kane-vlm-footnote-audit -p /path/to/out

# 3. Apply verified footnote-only JSON diffs locally (preserving prose outside [^...]:)
PYTHONPATH=/home/vvasuki/gitland/sanskrit-coders/doc_curation \
  ~/gitland/python_venv/bin/python -m doc_curation.llm.proofreader.kaggle_jobs.vlm_footnote_auditor apply \
  --history-dir /home/vvasuki/gitland/vishvAsa/kalpAntaram/content/dharmaH/nibandhaH/en/kANe/history \
  --diffs-jsonl /path/to/out/footnote_diffs.jsonl \
  --report-json /path/to/out/apply_report.json
```

### D. Colab T4 batch (no Kaggle quota) — `kaggle_runner.prepare_colab_batch`

`infer_batch.py` runs on a free Colab T4 via the `transformers` + `peft` 4-bit path
(`Qwen/Qwen3-14B` + LoRA ≈ 10 GB VRAM). Packaging is shared with the OCR jobs through
`doc_curation.remote_jobs`:

```python
from doc_curation.llm.proofreader.kaggle_jobs.kaggle_runner import (
  apply_colab_results, prepare_colab_batch, stage_batch_dataset,
)

st = stage_batch_dataset("path/to/md_dir", "/tmp/proofreader_stage", "vishvasvasuki/proofreader-batch")
batch = prepare_colab_batch(
  str(st),
  batch_name="my_book",
  # adapter_dir=DEFAULT_LOCAL_ADAPTER_DIR,  # bundle the LoRA instead of downloading it
  drive_upload=True,                        # needs the OAuth Drive key (see OCR README)
)
print(batch.zip_path, batch.notebook_path)
```

1. Open `proofreader_colab.ipynb` in Colab (Drive copy or **File → Upload notebook**), set
   **Runtime → Change runtime type → T4 GPU**, make `proofreader_batch.zip` available (Drive
   or the **Files** pane), then **Runtime → Run all**.
2. The notebook downloads the adapter from `vishvasvasuki/qwen3-14b-sanskrit-proofreader-lora`
   (add an `HF_TOKEN` secret if private; or pass `adapter_dir=` to bundle it) and runs
   `infer_batch.py --engine peft`. Each Markdown file is written straight to
   `MyDrive/proofreader/<batch>/out_md/`, so a disconnect keeps finished files.
3. The last cell posts `<batch>_results.zip` to `MyDrive/proofreader/`; apply it locally:

```python
from doc_curation.llm.proofreader.kaggle_jobs.kaggle_runner import apply_colab_results

apply_colab_results("/path/to/my_book_results.zip", "path/to/md_dir")
```

Kaggle remains the choice for 2×T4/`Qwen3-32B` runs and unattended batches; Colab is the
quick interactive option and shares the same staged batch format.
