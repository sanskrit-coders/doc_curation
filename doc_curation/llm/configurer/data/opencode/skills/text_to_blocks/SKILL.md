---
name: text_to_blocks
description: Splits Sanskrit Markdown text into finer विश्वास-प्रस्तुतिः, मूलम् and commentary details blocks, one sense-unit per block. Use when bare Sanskrit text must be wrapped in mUlam blocks or existing blocks must be split finer.
---

**Goal:** Split the text (or existing blocks) into the smallest विश्वास-प्रस्तुतिः, मूलम्, commentary blocks that still make complete sense on their own.

Apply the procedures below as need.

**Required imports:**
```python
from md_curation import library
from md_curation.content_processor.details import maker
from md_curation.file import MdFile
```

These Python APIs are thin shells over the Rust cores (`md_curation/src/`, `doc_curation/src/llm/proofreader/block_splitter.rs` for the sense-unit splitter primitives); `text_to_vipra_mula_blocks` orchestration (hyphenator/LLM seams) remains Python.

## Common non-details text
In most cases, choose between plain sentence wrapping and local sense-unit + hyphenated block generation:

```python
# 1. Plain sentence-per-block wrapping (no hyphenation, uses doc_curation.sanskrit.split_to_sentences):
library.apply_function(
    fn=MdFile.transform, dir_path=dir_path,
    content_transformer=lambda c, *args, **kwargs: maker.generic_sanskrit_vipra_mUla(c),
)

# 2. Sense-unit block splitting (Tests 1–5) + fast local SLP1 ONNX hyphenation on विश्वास-प्रस्तुतिः
#    (preserves मूलम् verbatim, converts ॒/॑ -> US ᳓/᳙ in विश्वास-प्रस्तुतिः, <20 ms/block on CPU):
from doc_curation.llm.proofreader import text_to_vipra_mula_blocks

library.apply_function(
    fn=MdFile.transform, dir_path=dir_path,
    content_transformer=lambda c, *args, **kwargs: text_to_vipra_mula_blocks(
        c, use_local_hyphenator=True, clause_newlines=True,
    ),
)
```

> **Tool-choice recommendation:**
> - Use local `hyphene` / `text_to_vipra_mula_blocks(..., use_local_hyphenator=True)` for fast clean-text block creation and hyphenation.
> - Use `Qwen3-14B` (`proofread_text` / `ProofreaderBackend`, see **Specialist models** below and `doc_curation/llm/proofreader/README.md`) when OCR cleanup (`[[OLD|NEW]]`), discourse clause breaks, or translation-guided ambiguous boundary merges are also needed.
>
> **Mandatory random quality check & redo:** After running `generic_sanskrit_vipra_mUla`, `text_to_vipra_mula_blocks`, or `ProofreaderBackend`, always inspect a random sample of generated clusters across the file(s) and re-split, merge, or redo any flawed blocks directly. Check:
> - Tests 1–5 (same Ṛk, `yad`/`tad` correlatives, embedded quotes/frames, `-tvā`/`-ya` sequential actions, mid-sentence reference numbers);
> - `मूलम्` byte-fidelity;
> - US accent conversion;
> - hyphenation quality.

## Common text in details blocks
- **Parallel fine re-splitting of existing coarse clusters:**
  - Applies when existing `विश्वास-प्रस्तुतिः` + `सर्वाष् टीकाः` clusters (containing `मूलम्`, translations like `GPT*`/`Claude`, and optional numbered commentaries) are too coarse (e.g. long prose or multi-verse blocks).
  - Use `doc_curation.llm.proofreader.cluster_splitter`:
  ```python
  from doc_curation.llm.proofreader import resplit_clusters_content, resplit_file_finely

  # In-place file re-split (applies Tests 1–5 to मूलम्/VP, aligns translations in parallel,
  # hoists leading headings, preserves [[P...]] markers & custom VP edits):
  stats = resplit_file_finely(file_path, min_block_chars=500, dry_run=False)
  # Or on Markdown text directly:
  updated_md, stats = resplit_clusters_content(content, min_block_chars=500)
  ```
- **Editorial glosses in `विश्वास-प्रस्तुतिः` (`+++(...)+++`):**
  - Always mask `+++(...)+++` when splitting on daṇḍas (`।`/`॥`).
  - If `विश्वास-प्रस्तुतिः` explicitly supplies an elliptical finite verb inside `+++(...)+++` (e.g. `+++(निरमिमीत)+++`, `+++(आदधाति)+++`, `+++(भवति)+++`), treat that segment as having its finite verb (self-contained).
  - Only truly verb-less short segments attach to the preceding action sentence under Test 5. Examples: bare datives of purpose `रक्षसाम् अपहत्यै ।`, `सुवर्गस्य लोकस्य समष्ट्यै ।`, or bare `अथ + accusative` list items `अथ श्मश्रूणि ।` with no supplied verb and no `एव`.


### Implementation notes for multi-layer Vedic files

- **Vedic accents in `विश्वास-प्रस्तुतिः`:** When generating new `विश्वास-प्रस्तुतिः` and `मूलम्` blocks from bare Vedic text (which has `॒`/`॑` accent marks):
  - Convert the `विश्वास-प्रस्तुतिः` text to udātta (`᳓`) / svarita (`᳙`) (US) accents using the `accenting` skill.
  - Keep the original `॒`/`॑` text in `मूलम्`.
  - Strip `+++(...)+++` editorial glosses from `मूलम्` if they were added to the bare text before block creation.
- **Parallel splitting of paired layers:** When splitting an existing multi-layer cluster into `k` fine blocks, emit `k` complete sub-clusters, each containing its paired `विश्वास-प्रस्तुतिः`, translations (if present), `मूलम्`, and corresponding `*टीका` slice (see `commentary_translation` skill for commentary/translation alignment, cluster wrapping, and viniyoga separation).

## Translation-guided prose splitting
**(`;`, `.`, `!`, and parallel clauses):** 

Sanskrit prose often joins multiple independent finite-verb or nominal sentences inside one block or between single daṇḍas.

- When a translation is available, inspect for independent sense units:
  - **both** `.`/`!` **and `;`** (semicolon-separated independent clauses);
  - repeated parallel clauses, e.g. serial prayers/invocations `मयि ... अग्निः ...; मयि ... इन्द्रः ...; मयि ... सूर्यः`;
  - comma-joined litanies like `The earth is the peace, the mid-region is the peace, the heaven is the peace...`.
- Split both the Sanskrit (`विश्वास-प्रस्तुतिः` + `मूलम्`) and the translation cleanly in parallel.
- Keep metrical Ṛks intact across internal `;`/`.` unless separate viniyogas require splitting (`text_to_blocks` Exception).
- Keep tight `yad`/`tad` correlatives or short quotative frames with their quotes unless compound/long.
- Never split mid-akṣara across sandhi-fused Devanagari characters.
  - When prose clauses meet without sandhi (or across clean word boundaries), split both layers directly.
  - If saṁhitā sandhi fuses the boundary, resolve the boundary cleanly per local `मूलम्` rules below while separating cleanly in `विश्वास-प्रस्तुतिः`.

## Pūrvapakṣa and quotation decomposition (mandatory)

This applies to a pūrvapakṣa whether it stands under `## पूर्वः पक्षः` or is introduced by `ननु`, `यदि`, `किं`, `कुतः`, `इति चेत्`, etc. It overrides Test 4 (same quotation) and the "doubtful cases" rule for such passages.

- **Multi-sentence pūrvapakṣa:**
  - Split one block per sentence/argument, not one block for the whole objection.
  - A bare question with its immediate short answer (`किं युक्तम्?` + `प्रधानम् इति।`) is one sense unit and may stay together.
  - A question followed by several reasons or verses is split reason-by-reason.
- **Quotations in a pūrvapakṣa:**
  - A quotation containing more than one verse is split one block per verse, even when a single `इति` closes the whole quotation.
  - A prose quotation containing several sentences is split sentence-by-sentence.
  - The quotative frame (`> ...`, `तत्राह –`, `उदाहरन्ति`, etc.) stays with the first unit.
  - Later units remain blockquotes (add `>` if only the first line carried it) without inventing a new frame.
  - A connector that introduces a later unit (`तथा —`, `And`, `To the same effect is the passage`) moves with that unit and must not be left dangling at the end of the previous block.
- **Uttarapakṣa after `इति चेत्`:**
  - End the pūrvapakṣa block at `इति चेत्`.
  - If the reply follows in the same block, split immediately after the pūrvapakṣa frame so that `तन्न`, `नेति`, `अत्रोत्तरम्`, etc. begins a new block.
  - For the fused `चेन्न`, do not split inside the sūtra word; a sūtra containing `चेन्न` remains one block and its explanation is separate.
- **Quotations in the uttarapakṣa:**
  - Apply the same per-verse/per-sentence decomposition.
  - A reply clause that introduces a quotation stays with the first verse; subsequent verses form their own blocks.
- **Layer alignment:**
  - Re-cut all paired layers at the same boundaries.
  - Keep a commentary paragraph with the unit it explains.
  - If a translation sentence spans the boundary, split it at the nearest clause boundary rather than leaving the new block starting mid-sentence.

## Commentary fully quoting core text
When the source quotes the core text fully, not just pratIka-s (source-driven re-segmentation)

When the incoming commentary presents the core text passage by passage (each passage quoted, then explained), its quotes are the **segmentation authority**:

- Every quoted core-text passage opens a new group.
- All host layers are re-cut — split or merged — at those boundaries so that each group treats the same unit of text.
- New layers (presentation + incoming commentary) come from the source.
- Host layers (`मूलम्`, existing commentaries) are only re-cut, never rewritten.
- **Core-text quotes vs inline citations:**
  - Only quotes of the host core text open groups.
  - Citations of other texts, pūrvapakṣa pratīkas, and quotes of other commentaries stay inline inside the commentary block with their `>` markers kept.
  - Test: a group needs host `मूलम्` to cut — a quote with no host counterpart cannot be a group.



## Split clause text

**Definitions:**
- **Sentence segment:** A string ending in a daNDa, either `।` or `॥`. Do not split inside a segment.
- **Block:** One or more sentence segments kept together (within विश्वास-प्रस्तुतिः, मूलम्, टीका details blocks) because they form a single sense unit.
- **Boundary:** The point between two consecutive sentence segments. The decision is made boundary by boundary.

**Default rule:**
- By default, every sentence segment goes to a separate block.
- Do not split at a boundary if any of the tests below applies.
- Check the tests in this order.
- If a boundary passes an earlier test, keep the segments together and do not need the later tests.

**1. Same Rk:** If several sentence segments together form one Rk, mantra, or verse, keep them together.
- The metrical unity overrides the daNDa.
- The Rk is one block even if it contains multiple daNDas.
- Do not do prose clause-newline rewrapping.
- Per pāda line breaks are allowed.

**2. Same conditional-correlative unit:** This is the Sanskrit `yad` / `tad` construction, not the English word "if" alone.

- It covers pairs like `yaH / saH`, `yat / tat`, `yatra / tatra`, `yadA / tadA`, `yathA / tathA`, `yAni / tAni`, `yad / etad`, and similar.
- A boundary is inside one conditional unit when:
  - **(a) Protasis first:** The left segment opens with a `yad`-word, and the right segment gives its correlative or consequence.
  - **(b) Main clause first:** The left segment is a main statement, and the right segment opens with a `yad`-word that explains, qualifies, or defines it.
  - **(c) Continuation:** The left segment is already inside an open conditional, and the right segment continues, elaborates, or concludes it, even if it has no explicit `tad`-word.
- In other words, a `yad`-segment attaches to its counterpart, whether that counterpart comes before it or after it.

Examples:

> यः का॒मये॑त॒ दान॑कामा मे प्र॒जाः स्यु॒रिति॑ । स पूर्व॑योः॒ फल्गु॑न्योर॒ग्निमाद॑धीत ॥

Protasis first, apodosis second. One block.

> अ॒र्य॒म्णो वा ए॒तन्नक्ष॑त्रम् । यत्पूर्वे॒ फल्गु॑नी ।

Main statement first, explanatory `yat` second. One block.

A conditional can extend beyond a pair. All segments that complete the same conditional stay together:

> य᳓ एवं᳓ विद्वा᳓न् लोहितायसे᳓न नि᳓वर्त᳓यते ॥
> एत᳓द् एव᳓ रूपं᳓ कृत्वा᳓ नि᳓वर्तयते ॥
> स᳓ त᳓तः श्वः᳓_श्वो भू᳓यान् भ᳓वन्न् एति ॥
> प्र᳓_एव᳓ जायते ॥

- **Self-contained `yad` sentences in Test 2:**
  - A single-daṇḍa segment opening with `yad` that already contains its `tad`-correlative (`स`, `सा`, `तत्`, `तेन`, etc., or comma-separated apodosis within the same segment) is already a complete conditional-correlative unit.
  - It does not force-merge with the next segment.


**3. Quotation inside a conditional:** If a quotation is embedded inside a conditional, do not split at the quotation boundary.
- The whole span, protasis plus embedded quote plus resolution, is one block.
- The quotation does not break the conditional, and the conditional does not break the quotation.

Example:

> स᳓ य᳓द् ब्रूया᳓त् ॥
> क᳓स् ता᳓नि नि᳓रमिमी᳓त_इ᳓ति ॥
> प्रजा᳓पतिर् इ᳓ति ब्रूयात् ॥

Here `sa yad brUyAt` opens the conditional, the middle segment is the quoted question, and the last segment is the quoted answer. All three stay together.

**4. Same quotation:** If several segments belong to one quoted speech, keep them together with its quotative frame. A boundary is inside one quotation when:
- **(a)** The left segment is the frame, such as `so'bravIt`, `tadAhuH`, `brahmavAdino vadanti`, `iti brUyAt`, and the right segment begins the quote.
- **(b)** Both segments are inside the same quote, between the frame and the closing `iti`.
- **(c)** The quote itself contains several sentences. They are not split from each other or from the frame.

Example:

> सो॑ऽब्रवीत् ।
> स॒प्त॒द॒शेन॑ ह्रि॒यमा॑णो॒ व्य॑लेशिषि । भि॒षज्य॑त॒मेति॑ ।

Reference numbers like `१। ५। ११। २॥ ५६` are not sentence segments. They stay attached to the following text and do not create a split.

- **Distinguishing `इति` from `√i` (`एति`) verbs in Test 4:**
  - Do not confuse 3rd-singular verbs from `√i` with sandhi-fused `इति`: `उपैति`, `पर्येति`, `अवेति`, `समवेति`, `प्रैति`, `अभ्येति`, `अन्वेति`, `अत्येति`, `व्येति`, `समेति`, `पुनरेति`, `अन्तरेति`, `अपेति`, `अप्येति`, `उदेति`, `प्रत्येति`, `अध्येति`, `आयुरेति`.
  - Still recognize genuine sandhi-fused `इति` (e.g. `उपैतीति` = `उपैति + इति`).

**5. Same sequential action:** If one segment states a prior action and the next segment states the action that completes it, keep them together.
- Typically the first segment ends in an absolutive, such as `-tvA` or `-ya`.
- It is syntactically incomplete without the main verb in the next segment.

Example:

> स तप॑स्त॒प्त्वा । (33)
> अन्नं॒ ब्रह्मेति॒ व्य॑जानात् ।

`taptvA` alone does not complete the sense. It must stay with `vyajAnAt`.

### General notes
**Combination rule:**
- Merging is transitive: if segment A merges with B, and B merges with C, then A, B, and C form one block, even if A and C were merged under different tests.
- If none of the tests above applies at a boundary, split there.

**Exception:** If different viniyoga-s apply to different parts of a block (eg. different parts of a Rk), it should be split accordingly, even if the above rules (eg. single Rk) suggest otherwise.

**In doubtful cases:** Keep together. A split that breaks sense is worse than a slightly longer block.

**Reference / pañcāti / anuvāka markers mid-sentence:**
- Reference numbers (like `१। ५। ११। २॥ ५६`, `(2)`, `[41]`) and mechanical pañcāti or anuvāka divisions in Vedic texts often fall in the middle of a Ṛk or prose sentence.
- Keep cross-pañcāti and cross-anuvāka sentences/mantras together in a single block, keeping the marker in place at its token position.
- Use the metre, syntax, commentary pratīkas, and translations to identify true sentence/mantra boundaries.

## Specialist models (only when specifically requested)

When explicitly asked to run `/text_to_blocks` with the local distilled SLP1 hyphenator or the fine-tuned `Qwen3-14B` LoRA (`doc_curation/data/models/qwen3-14b-sanskrit-lora/`), use `doc_curation.llm.proofreader.block_splitter` (never retypes `मूलम्`):

```python
from doc_curation.llm.proofreader import (
    ProofreaderBackend,
    group_sense_unit_blocks,
    split_into_danda_segments,
    text_to_vipra_mula_blocks,
)

# 1. Local distilled SLP1 model + deterministic Pāṇinian Tests 1–5 (converts ॒/॑ -> US ᳓/᳙ in VP, strips +++(...)+++ from मूलम्):
out_md = text_to_vipra_mula_blocks(content, use_local_hyphenator=True, clause_newlines=True)

# 2. Fine-tuned Qwen3-14B LoRA backend (adds zero-retyping JSON {"merge_after": [...]} translation-guided boundary resolution):
backend = ProofreaderBackend(base_url="https://<tunnel>/v1")
segs = split_into_danda_segments(sanskrit_para)
units = group_sense_unit_blocks(segs, backend=backend, translation_hint=translation_para)
out_md = text_to_vipra_mula_blocks(content, backend=backend, clause_newlines=True)
```

## Report
Report which section you ran and what changed.
