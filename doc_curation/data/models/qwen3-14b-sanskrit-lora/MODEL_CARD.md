---
base_model: Qwen/Qwen3-14B
library_name: peft
pipeline_tag: text-generation
license: apache-2.0
language:
  - sa
  - en
tags:
  - base_model:adapter:Qwen/Qwen3-14B
  - lora
  - transformers
  - sanskrit
  - proofreading
  - hyphenation
  - sanskrit-coders
---

# `sanskrit-coders/qwen3-14b-sanskrit-lora`

Specialist QLoRA adapter on [`Qwen/Qwen3-14B`](https://huggingface.co/Qwen/Qwen3-14B) for Sanskrit Markdown proofreading, sandhi/*samāsa* hyphenation, syntactic clause formatting, zero-retyping commentary & translation index alignment, and lexicon-grounded Vedic *padapāṭha* drafting.

> This `MODEL_CARD.md` is tracked canonically in [`sanskrit-coders/doc_curation`](https://github.com/sanskrit-coders/doc_curation/blob/master/doc_curation/data/models/qwen3-14b-sanskrit-lora/MODEL_CARD.md) and mirrored as `README.md` on [Hugging Face (`sanskrit-coders/qwen3-14b-sanskrit-lora`)](https://huggingface.co/sanskrit-coders/qwen3-14b-sanskrit-lora).

## Model Details

- **Developed by:** `sanskrit-coders` (`vishvasv`)
- **Model type:** PEFT LoRA causal LM adapter (`r=16`, `lora_alpha=32`, `lora_dropout=0.05` on `q/k/v/o/gate/up/down_proj`)
- **Base model:** [`Qwen/Qwen3-14B`](https://huggingface.co/Qwen/Qwen3-14B) (also compatible with `Qwen/Qwen3-14B-AWQ`)
- **Language(s):** Sanskrit (`sa`, Devanāgarī & IAST) + English (`en`) scholarly/mixed Markdown
- **License:** Apache 2.0 (inherits base model terms)
- **Repository & Guardrails:** [`sanskrit-coders/doc_curation/doc_curation/llm/proofreader`](https://github.com/sanskrit-coders/doc_curation/tree/master/doc_curation/llm/proofreader)
- **Live Benchmarks:** [`sanskrit-coders/llm-eval` Proofreading Comparison](https://sanskrit-coders.github.io/llm-eval/proofreading/llm-comparison/)
- **Kaggle Training / Adapter / Inference IDs:** `vishvasvasuki/sanskrit-proofreader-sft-data` · `vishvasvasuki/qwen3-14b-sanskrit-proofreader` (`2× Tesla T4`, 24 steps, 64.7 min) · `vishvasvasuki/qwen3-14b-sanskrit-proofreader-lora` · `vishvasvasuki/qwen3-14b-sanskrit-proofreader-infer`

---

## Uses & Limitations

- **Direct Use:** Sandhi-preserving Sanskrit hyphenation, clause-newline formatting (`clause_newlines=True`), zero-retyping commentary/translation alignment (`translation_matcher` / `interleave_helper`), and lexicon-grounded Vedic *padapāṭha* drafting.
- **Required Post-Guards:** Always wrap raw outputs with `doc_curation.llm.proofreader.guards` (`मूलम्` masking, inline non-separable merger-veto snap-back, and `[[OLD|NEW]]` silent-edit wrapping).
- **Out-of-Scope / Known Limits:**
  - Live Kaggle `T4` evaluation (`llm-comparison.md`) showed `0/12` (`sa`), `0/8` (`kn(D)`), and `0/5` (`ta(D)`) raw OCR typo proposals and Tamil prose corruption — use Gemini 4 (`hydrogen#medium` / `neon#medium`) for noisy OCR typo repair.
  - For fast clean-text Sanskrit hyphenation without GPU, prefer the distilled local `7.95M` ONNX SLP1 hyphenator ([`sanskrit-hyphenator-slp1/README.md`](../sanskrit-hyphenator-slp1/README.md)).

---

## Held-out Evaluation Summary (`eval_report.json`)

- **Proofreading `विश्वास-प्रस्तुतिः` prose:** `97.0%` character similarity (`+4.1%` over zero-shot base `Qwen/Qwen3-14B`).
- **Translation span alignment (`translation_matcher`):** `100%` valid partition, `94.4%` span word-F1, `93.2%` ≤2-word boundary accuracy, `0.77` words MAE (`68.8%` all-boundaries-exact).
- **Commentary interleaving (`commentary_interleaver`):** `100%` valid JSON, `100%` role accuracy, `93.8%` `unmatched_from` cutoff, `84.9%` raw core match.
- **Clause-newline instruction following:** `62.5%` multi-line clause rate (`+37.5%` over zero-shot base); `2/3` on multi-clause probe.
- **Hyphenation edge-case suite (`hyphenations.toml`):** `69.6%` exact / `73.9%` segment accuracy raw → `100%` merger-veto safety after `guards.py`.
- **Vedic *padapāṭha* drafting:** `46.5%` char similarity (`+27.9%` over zero-shot base) when grounded with lexicon candidates.

---

## Input / Output Examples

### 1. Sandhi-preserving Hyphenation + Clause Soft-Breaks (`clause_newlines=True`)

Splits separable sandhi (`-` inside *samāsa*, space at *pada* boundary), preserves inline non-separable vowel mergers (`धर्मार्थ`), and undoes external sandhi only across syntactic clause newlines (`  \n`).

**System prompt:** `doc_curation.llm.proofreader.build_system_prompt(clause_newlines=True, suggest_corrections=True)`

**Input:**
```markdown
तत्र धर्मार्थकामानां कारणविशेषे निश्चिते सतीक्षणादयः प्रवर्तन्त इति सिद्धम्।
```

**Output:**
```markdown
तत्र धर्मार्थ-कामानां कारण-विशेषे निश्चिते सति  
ईक्षणादयः प्रवर्तन्त इति सिद्धम्।
```

**Input (`clause_newlines=False`):**
```markdown
तस्मादीदृशं जगदुपसंहारित्वरूपं भोक्तृत्वं परमात्मन एव ॥ ९॥
```

**Output (`clause_newlines=False`):**
```markdown
तस्माद् ईदृशं जगद्-उपसंहारित्व-रूपं भोक्तृत्वं परमात्मन एव ॥ ९॥
```

---

### 2. OCR Markdown Proofreading + `मूलम्` Preservation (`sa.md` eval)

`<details><summary>मूलम्</summary>` blocks are masked before inference by `guards.mask_protected_blocks` and restored verbatim.

**Input:**
```markdown
एवमत्यन्तावश्यकरूपविशिष्टजीवस्वरूपविचारं परिसमाप्य, अनन्तानन्तकर्मचत्रपतितस्यास्य मुमुक्षासंभावना वा कथम्? साधनाद्यनुष्ठानं वा निरन्तरायं कथं संभवति ? कथं मुक्तेस्संभवः ? इत्याद्याशङ्कानां समाधानमाह - कर्माविद्यादीत्यादिना ।
```

**Output (live Kaggle `T4` eval `qwen3-14b-lora_sa.md`):**
```markdown
एवम् अत्यन्तावश्यकरूप-विशिष्ट-जीव-स्वरूप-विचारं परिसमाप्य, अनन्तानन्त-कर्म-चत्र-पतितस्यास्य मुमुक्षा-संभावना वा कथम्? साधनाद्य्-अनुष्ठानं वा निरन्तरायं कथं संभवति ? कथं मुक्तेस् संभवः ? इत्य्-आद्य्-आशङ्कानां समाधानम् आह - कर्माविद्यादीत्य्-आदिना ।
```

---

### 3. Zero-Retyping Translation Alignment (`translation_matcher`)

Maps core Sanskrit blocks to 0-based word offsets in an English translation paragraph without retyping any text.

**System prompt:** `TRANSLATION_MATCHER_SYSTEM_PROMPT`

**Input:**
```json
{
  "cores": [
    "अथातो धर्मजिज्ञासा ॥ १.१.१ ॥",
    "चोदनालक्षणोऽर्थो धर्मः ॥ १.१.२ ॥"
  ],
  "en_words": [
    "0:Now,", "1:therefore,", "2:the", "3:inquiry", "4:into", "5:dharma.",
    "6:Dharma", "7:is", "8:that", "9:which", "10:is", "11:characterized",
    "12:by", "13:Vedic", "14:injunction."
  ]
}
```

**Output:**
```json
{"starts": [0, 6], "skip": [], "next_en": 15}
```

---

### 4. Zero-Retyping Commentary Interleaving (`interleave_helper`)

Assigns each numbered commentary/rubric segment a role (`viniyoga`, `avatarika`, `translation`, `tika`, `note`, `heading`) and target `मूलम्` core index.

**System prompt:** `doc_curation.llm.proofreader.prompts.INTERLEAVER_SYSTEM_PROMPT`

**Input:**
```json
{
  "cores": ["[0] इषे त्वोजें त्वा वायव स्थोपायव स्थ ..."],
  "segments": [
    "[0] दर्शपूर्णमासयोः शाखां छिनत्ति — इषे त्वेति।",
    "[1] इष इति द्वितीयान्तम् अन्नाय त्वां छिनद्मीत्य् अर्थः।"
  ]
}
```

**Output:**
```json
{
  "alignments": [
    {"seg_idx": 0, "core_idx": 0, "role": "viniyoga"},
    {"seg_idx": 1, "core_idx": 0, "role": "tika"}
  ],
  "unmatched_from": null
}
```

---

### 5. Lexicon-Grounded Vedic `पद-पाठः (यान्त्रिकः)` Drafting (`accent_helper`)

Retrieves attested accent variants from local *RV* / *TS* / *AV* / *MW* dictionaries and formats a `पद-पाठः` block (verify afterward with `doc_curation.sanskrit.accent.{sandhi_check,validator}`).

**System prompt:** `doc_curation.llm.proofreader.prompts.PADAPATHA_ACCENT_SYSTEM_PROMPT`

**Input (excerpt with retrieved candidates):**
```markdown
मूलम्: विश्वे᳓भ्यः ... देवे᳓भ्यः ... स्वा᳓हा
Candidates:
- विश्वे: विश्वे᳓ (TS, RV)
- देवेभ्यः: दे॒वेभ्यः᳓ (TS, AV)
- स्वाहा: स्वाहा᳓ (TS, RV, AV)
```

**Output:**
```markdown
<details><summary>पद-पाठः (यान्त्रिकः - 2/3 व्यत्यस्त-स्वराः)</summary>

- वि᳓श्वे (मूलम्) → **विश्वे᳓** (*TS*, *RV*)
- देवे᳓भ्यस् (मूलम्) → **दे॒वेभ्यः᳓** (*TS*, *AV*)
- स्वा᳓हा (मूलम्) → **स्वाहा᳓** (*TS*, *RV*, *AV*)
</details>
```

---

## How to Get Started (`vLLM` + `doc_curation`)

```bash
vllm serve Qwen/Qwen3-14B-AWQ \
  --dtype float16 --quantization awq \
  --enable-lora --lora-modules sanskrit-proofreader=sanskrit-coders/qwen3-14b-sanskrit-lora \
  --max-model-len 4096 --port 8000
```
