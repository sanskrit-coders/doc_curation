---
name: translation
description: Translates Sanskrit and Indic/world-language texts — choosing between existing Pramāṇa translations, the Vedic specialist model mitra-vedic-translate-gguf, frontier LLMs, and Google Translate helpers, then handing off Markdown placement to commentary-translation. Use when generating new translations of Vedic, classical Sanskrit, or other texts.
---

Generate translations for Sanskrit and other texts, then hand off Markdown integration to the `commentary-translation` skill.

## Check existing translations first

- Before translating from scratch, check Pramāṇa (`https://indike.org/pramana/`, via `doc_curation::scraping::misc_sites::indike`) and existing `vishvAsa` repos for ready human or MT translations (`commentary-translation` skill).

## Model and tool selection

- **Vedic Sanskrit → English (Śrauta/Gṛhya/Dharma Sūtras, *prayogas*, Saṃhitās, Brāhmaṇas, Āraṇyakas, Principal Upaniṣads):**
  - Use [`kkranga/mitra-vedic-translate-gguf`](https://huggingface.co/kkranga/mitra-vedic-translate-gguf) (`9B`, `Q6_K`, Apache-2.0, QLoRA fine-tune of `buddhist-nlp/mitra-qwen35-translate`), or `gemini-4-hydrogen` (`doc_curation::llm::gemini`).
- **Classical / Buddhist Sanskrit → English:**
  - Use `buddhist-nlp/mitra-qwen35-translate` or frontier LLMs (`gemini-4-hydrogen`).
- **Ornate *kāvya*, dense *śāstra* commentary, or Indic vernaculars (Tamil, Kannada, Hindi, etc.):**
  - Use `doc_curation::llm::gemini::{process_text_chunks_with_keys,process_details_with_keys}` (`src/llm/gemini.rs`, `gemini-4-hydrogen` or better) or a frontier LLM.
- **General non-Sanskrit bulk translation (e.g. Spanish, Hindi):**
  - Use `doc_curation::translation::{translate,translate_partwise,sentences_to_translated_details}` (`src/translation/mod.rs`; driver `doc_curation_projects/general_tasks/content/translation.py`).

## Using `kkranga/mitra-vedic-translate-gguf`

### Scope and input requirements

- **Domain limits:** Tuned for Vedic ritual, *sūtra*, *prayoga*, and canonical prose/mantras across all four Vedas; avoid on ornate classical *kāvya* or *śāstra* commentary.
- **Clean input:** OCR conjunct/vowel errors degrade quality; run OCR/cleanup first (`text-extraction-ocr` and `proofreader-hyphenator` skills).
- **Script & chunking:** Convert Devanāgarī to **unaccented IAST** first (strip Vedic pitch marks; use `transliteration` skill / `sanscript` or companion `scripts/deva-to-iast`) and split into ~400–550-character chunks respecting `|` and `||` boundaries.

### Running on a remote GPU (`remote-execution` skill)

- Never run 9B GGUF/`Ollama` inference on the local machine (`AGENTS.md`, "Compute"); run on Kaggle or Colab GPU per the `remote-execution` skill.
- **Ollama:** `ollama run hf.co/kkranga/mitra-vedic-translate-gguf:Q6_K`, or download `mitra-vedic-translate-Q6_K.gguf` + `Modelfile` and run `ollama create mitra-vedic-translate -f Modelfile`.
- **`llama.cpp` server / CLI:** `llama serve -hf kkranga/mitra-vedic-translate-gguf:Q6_K` (OpenAI-compatible `/v1` endpoint) or `llama cli -hf kkranga/mitra-vedic-translate-gguf:Q6_K`.

### Prompt format and companion files

- **Inference parameters (`Modelfile`):** `think: false`, `temperature: 0.1`, `repeat_penalty: 1.1`, `num_ctx: 3072`.
- **Closed-book prompt:**
  ```text
  Translate the following Sanskrit text to English:
  <IAST_SANSKRIT>
  ```
- **Glossary-RAG prompt (recommended for ritual manuals):** prepend `<TERM_OR_PHRASE> Means in English: <MEANING>` lines before the closed-book prompt.
- **HF companion assets (`https://huggingface.co/kkranga/mitra-vedic-translate-gguf/tree/main`):**
  - `vedic_ritual_glossary.tsv` — 267-term Śrauta/Gṛhya/Prayoga glossary.
  - `scripts/sanskrit-translate-local` — resumable per-page chunked Ollama CLI supporting TSV glossaries, SQLite FTS5 translation memory, and Mitra's full system/RAG prompt template (`"think": false`).
  - `scripts/deva-to-iast` — deterministic Devanāgarī-to-unaccented-IAST converter preserving English text.

## Output and Markdown integration

- Place translated blocks above `<details><summary>मूलम्</summary>` (inside `सर्वाष् टीकाः`) and wrap unreviewed machine translations with `<Author/Model> (यान्त्रिक-पाठः)` per the `commentary-translation` skill.
- When remote GPU jobs run, follow "Reporting" in the `remote-execution` skill.
