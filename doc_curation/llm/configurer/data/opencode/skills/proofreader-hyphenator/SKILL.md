---
name: proofreader-hyphenator
description: >
  Proofreads and edits Markdown (cleanup, page markers, footnotes, doubtful
  readings) and hyphenates its Sanskrit — a space at separable word joints and
  a hyphen inside samAsa-sama compounds — including Sanskrit embedded within
  other-language text. Use for scanned/OCR'd or newly converted Markdown, or
  whenever you're asked to proofread anything or hyphenate sanskrit.
---

Proofread and edit the given Markdown (with external OCR/VLM output when source text is corrupt), then hyphenate its Sanskrit — including Sanskrit embedded within text in other languages.

> **Hyphenation & deterministic cleanup are NOT proofreading.** Local tools (`hyphene`, `doc_curation.sanskrit.fixer`, `token_map`, regex OCR-strip) only normalize formatting, insert clause breaks, and split separable word/compound seams without contextual or grammatical checking of OCR *akṣara* errors (`[[OLD|NEW]]`) or doubtful spans (`[[??]]`).
> - **Never** claim, log, or report a `hyphene` / `fixer` / regex cleanup pass as "proofreading", and **never** add a tool/script name or non-proofreading run to `proofreader = []` frontmatter metadata.
> - **Never silently downgrade on API/quota failure:** If an LLM backend hits `503` overload, rate limits, or quota exhaustion, do **not** fall back to `hyphene`/`fixer` and report proofreading as done. Route to a qualified proofreading LLM (remote `Qwen3-14B` on Kaggle/Colab, `antigravity`, etc.) or explicitly report that only mechanical cleanup & hyphenation ran and OCR proofreading remains pending.

> **Do NOT perform heavy vision-based PDF examination or bulk `[[??]]` scan transcription locally.** Whenever many pages require reading scans against the PDF (dense `...[[??]]` / `[[...|??]]` spans, missing passages, wrong scripts, or multi-page footnote verification), **hand off to the `text-extraction-ocr` skill** (using Kaggle VLM/OCR per that skill's routing rules). Reserve local `read_file` scan image inspection only for isolated, single-spot doubts.

Where the input contains blocks whose `<summary>` starts with `मूलम्` (e.g.
`<details><summary>मूलम्</summary>...</details>`), or an active
`<details><summary>LLM proofreading state</summary>...</details>` tracking
block, preserve those blocks verbatim during text-cleanup/hyphenation passes and
process only the surrounding text; otherwise, process all Sanskrit text
provided.

## Proofreading state and `proofreader` metadata

To prevent loss of learned offsets, local quirks, and checkpoint progress across
interrupted, rate-limited, or pruned agent sessions:

- **Check existing state first:** Before editing, inspect the top of the target
  file (and the directory's `_index.md`, plus parent `_index.md` if relevant) for
  an existing `<details><summary>LLM proofreading state</summary>` block and
  follow its recorded PDF offsets, conventions, and pending work.
- **Maintain a state `<details>` block while in progress:**
  - **Where to place it:** Immediately below the frontmatter (`+++` / `---`) at
    the top of the **file being proofread** (single-file work), or at the top of
    the **`_index.md` file in the directory being proofread** (multi-file or
    volume/chapter batch work; create minimal TOML frontmatter such as
    `+++\ntitle = "+<dir>"\n+++\n` if `_index.md` lacks one). If an individual
    file in a batch is paused mid-way, you may also keep file-level state at the
    top of that file.
  - **Format:**
    ```markdown
    <details><summary>LLM proofreading state</summary>

    - **Model / updated:** <LLM model name>, YYYY-MM-DD
    - **Scope & progress:** completed vs. in-progress vs. remaining files/pages/slices
    - **Source & offsets:** PDF/OCR paths, PDF-to-printed-folio offset(s), drift/missing spreads
    - **Lessons & conventions:** book-specific quirks (footnote skips/suffixes, columns, script/vision notes, audit checks, remaining `...[[??]]` or blockers)
    </details>
    ```
  - Keep it **brief but adequate** — concise bullet points capturing everything a
    fresh session needs to resume without re-discovering offsets/quirks or
    re-doing completed pages. Update it at major checkpoints or waves rather
    than waiting until the end, and do **not** run Sanskrit hyphenation or
    `[[OLD|NEW]]` edits on this block itself.
- **Budget & quota guard (Antigravity & Muse):**
  - When running Gemini models via **Antigravity** (`agy`, e.g.
    `swarm{action:"models", all:true}` checking `quota_remaining` /
    `quota_resets`) or **Muse** (`muse usage --json` / session usage
    telemetry reporting `window` and `weekly` `usedPercent`), check remaining
    5-hour and weekly quota before launching large waves and between batches.
  - If **over 70% of either quota is consumed (<30% remaining)**, do **not**
    start new chapters or heavy batches: validate and save any already-finished
    clean slices/files, update `<details><summary>LLM proofreading state</summary>`
    with exact progress/offsets/pending files, and **stop** cleanly.
- **On completion, unlesss specifically asked to save some info — remove state and record `proofreader` metadata:**
  - Once proofreading of the file (or the directory covered by `_index.md`) is
    complete, **remove** the `<details><summary>LLM proofreading state</summary>...</details>`
    block cleanly (leaving no extra blank lines after frontmatter).
  - Add `"<LLM model name>"` (human-readable model name, e.g.
    `"Gemini 4 Hydrogen"`, `"Claude Sonnet 4.6"`, `"Qwen3-14B"`) to a
    `proofreader = []` list attribute in the corresponding frontmatter metadata
    (each completed file's frontmatter, and `_index.md` when directory-level
    proofreading completes). Preserve any existing entries without duplicating
    (using TOML `proofreader = ["..."]` under `+++` — preferred — or YAML
    `proofreader:` list under `---`; add TOML frontmatter if none existed).
  - For scripted updates, use `get_llm_proofreading_state`,
    `set_llm_proofreading_state`, `remove_llm_proofreading_state`, and
    `complete_llm_proofreading` in
    `doc_curation.md.content_processor.ocr_helper`.

## Text cleanup and normalization

- Remove arbitrary print-column / hard-wrapped line breaks inside phrases, and
  separate sentences and syntactic phrases/clauses onto clean Markdown soft-break
  lines (`  \n`, see **Sentence and phrase line breaks** and **Final Markdown
  formatting**).
- Correct obvious typographical errors (e.g. a space in the middle of a word).
- Insert an omitted sentence-ending daṇḍa (`।`) followed by `  \n` when syntax
  (and `मूलम्` context, if present) unmistakably shows two separate sentences or
  commentary glosses fused without punctuation (never add `।` mid-clause).
- Remove wasteful newlines, like those before `</details>` or between half-verses.
- Preserve intentional styles like **bold** and *italic*.
- **Preserve editorial notes `+++(...)+++` and broken-sandhi `+` markers:**
  - `+++(...)+++` marks an inline editorial gloss/note, and a standalone `+` adjacent to a word marks a deliberately broken sandhi (e.g. `+अनुमित–`, `स्वान्तस्य + आन्तर...`).
  - When a broken-sandhi `+` sits immediately before or after an editorial note, they concatenate into **`++++(...)+++`** (4 leading `+`, 3 trailing `+` — e.g. `स्वान्तस्य ++++(सुखाद्य्-)+++आन्तरगुणाधारतावभास`, `न ++++(प्रधान-)+++अनुमानापेक्षा`, `स्वकीयेन ++++(जीव-)+++आत्मना`) or **`+++(...)++++`** (3 leading, 4 trailing). Two adjacent notes form **`+++(...)++++++(...)+++`** (6 `+` in the middle).
  - **Never strip** an asymmetric 4-plus opener/closer at a potential sandhi joint or a 6-plus seam between adjacent notes. Only collapse clearly accidental symmetric multi-wrapping (e.g. `++++++(...)++++++`, `+++++++++(...)+++++++++`) or `++++(` where no sandhi is possible (e.g. immediately after `।`/`॥` or before `।`).
- Preserve existing titles, headings, and paragraphs; when adding or reorganizing navigation headings (see **Navigation headings** below), build cleanly around existing headings rather than dropping them.

## Source errors and doubtful readings

- **Distinct from sandhi separation:** fix clear spelling or grammatical errors
  in the *source words themselves*, suggesting the correction inline as
  `[[OLD|NEW]]` — e.g. `[[prarabvaṁ|prārabdhaṁ]]`.
- Never guess at illegible text: mark the smallest span (`…[[??]]`) and move on. When resolving many `[[??]]` / `[[...|??]]` spans or re-verifying corrupted pages requires substantial vision-based inspection of PDF scans, hand off the targeted page range to the **`text-extraction-ocr`** skill (on Kaggle) rather than reading pages visually one by one locally.
- Check `[[Pnnn]]` page markers against the printed folio, if one is provided —
  PDF/book offsets drift between volumes and even within one volume.

## Sanskrit hyphenation

Apply to every Sanskrit segment of the text — Devanagari or non-Devanagari
(romanized/IAST, Kannada, etc.) — even when embedded inside English or
other-language prose/words; those surrounding languages are never hyphenated.

Hyphenate everything outside `मूलम्`.* details blocks (unless explicitly asked to
process bare or `मूलम्` text). Hyphenate only after your editorial fixes are
settled — word fixes change where boundaries fall.

### Definitions and core principles

1. **Word or stem boundary:** The point where two words or stems are joined
   (possibly, though not always, involving sandhi) without a space or hyphen —
   the character sequence spanning the end of the first word/stem and the
   beginning of the second.
2. **The separation principle:** Identify separable boundaries and insert the
   right separator — a **hyphen (`-`)** inside compounds (`samāsa`, e.g.
   `पुण्य-पापैः`, `मध्व्-अरिः`) and a **space (` `)** for all other separable
   word joints (e.g. `इत्य् एवम्`, `रामो ऽस्ति`).
3. **Cardinal rule for inline hyphenation — never revert sandhi:** Within a line,
   split the *result* of the sandhi, do not undo it. (Breaking sandhi across a
   syntactic phrase, clause, or quote newline is allowed — see **Sentence and
   phrase line breaks**.)
4. **Rule of precedence — non-separability is absolute inline (veto rule):**
   For inline hyphenation within a line, non-separation rules **always** take
   precedence over separation rules. **If an inline boundary is non-separable,
   you MUST NOT split it with a space or hyphen for any reason, even if the
   words form a compound (`samāsa`).** (Only syntactic clause, quote, or
   sentence newline breaks may undo a fused sandhi.)

### Boundary types and examples

**A. Non-separable boundaries (MUST NOT be split):**

- **Vowel lengthening (`dīrgha` sandhi):** Two vowels merge into a single long
  vowel (`आ`, `ई`, `ऊ`, `ॠ`).
  - `दया + आर्द्र → दयार्द्र` (boundary `या` is non-separable).
  - `अपि + इच्छा → अपीच्छा` (boundary `पी` is non-separable).
  - **Crucial compound example:** `धर्म + अर्थ → धर्मार्थ` (`dīrgha` sandhi
    inside a compound **must remain `धर्मार्थ`**, never `धर्म-अर्थ` / `dharmArtha`).
  - **Error case study:** `स्वप्रकाशाद्वितीय` (from `स्वप्रकाश + अद्वितीय`)
    **must remain `स्वप्रकाशाद्वितीय`**, NOT `स्वप्रकाश-अद्वितीय`.
- **Vowel combination (`guṇa` / `vṛddhi` sandhi):** Two vowels merge into a new,
  single vowel (`ए`, `ओ`, `ऐ`, `औ`).
  - `महा + उत्सव → महोत्सव` (boundary `हो` is non-separable).
  - `राम + इति → रामेति` (boundary `मे` is non-separable).
  - `सदा + एव → सदैव` (boundary `दै` is non-separable).

**B. Separable boundaries (MUST be split unless vetoed above):**

- **Vowel to semivowel (`yaṇ` sandhi):** The transformed semivowel (`य्` or `व्`)
  stays with the first word.
  - `इति + एवम् → इत्येवम्` → `इत्य् एवम्` (`इ` became `य्`; `य्` is kept).
  - `मधु + अरिः → मध्वरिः` → `मध्व्-अरिः`.
- **Visarga (`ः`) sandhi:**
  - `visarga` to `ो`: `रामः + अस्ति → रामोऽस्ति` → `रामो ऽस्ति` (the avagraha
    `ऽ` is part of the boundary; keep it attached to the right word).
  - `visarga` to `र्`: `दुः + प्रकृतेः + अस्य → दुष्प्रकृतेरस्य` →
    `दुष्प्रकृतेर् अस्य`.
  - `visarga` to `स्/श्/ष्`: `नमः + ते → नमस्ते` → `नमस् ते`.
- **Final `म्` before a vowel:** Separate with a space.
  - `फलम् + अश्नुते → फलमश्नुते` → `फलम् अश्नुते`.
  - `अर्थम् + इति → अर्थमिति` → `अर्थम् इति`.
- **Consonant assimilation:**
  - `तत् + हि → तद्धि` → `तद् धि`.
- **Plain `samāsa` concatenation:** Compounds without a non-separable vowel
  merger split with `-` (e.g. `पुण्य-पापैः`).

### Processing algorithm

Iterate through each potential word/stem boundary in strict order:

1. **First check (the veto):** Is the boundary a non-separable `dīrgha`,
   `guṇa`, or `vṛddhi` sandhi? If **YES**, do nothing and move to the next
   boundary.
2. **Second check (separation):** Is it one of the separable types above (or
   plain compound concatenation)? If **NO**, do nothing and move on.
3. **Apply separator:** Insert `-` if the words form a compound (`samāsa`, e.g.
   `पुण्य-पापैः`, `मध्व्-अरिः`), or a space (` `) for all other separable cases
   (e.g. `इत्य् एवम्`).

### Sentence and phrase line breaks

In Sanskrit prose (commentaries and multi-clause `विश्वास-प्रस्तुतिः` / prose
blocks), separate sentences and distinct syntactic phrases/clauses onto their own
lines ended with two trailing spaces (`  `, Markdown soft break). Use blank
lines (`\n\n`) only between distinct paragraphs, blockquotes (`>`), or blocks —
never insert blank lines between every sentence inside one paragraph.

- **Where to break:** Place a line break at every natural pause/virāma where a
  reader would naturally pause — not a paragraph break. Heuristics: recognise
  clause-boundary markers such as kvānta/lyabanta (`-त्वा`, `-य`) forms, and
  group words sharing the same vibhakti/case role.
- **Sentence boundaries within a paragraph:** Break with `  \n` after `।`, `॥`,
  `?`, `!`, or `;` (keeping any closing quote or immediate citation reference
  attached to the sentence). When a source omits `।` between syntactically
  disjoint sentences or commentary glosses — e.g. commentary on `निर्मिते भवने
  पित्रा यावदच्युतदर्शनम्`: `पित्रा सवित्रा यावद् अच्युतस्य श्री-कृष्णस्य दर्शनं
  तावन् निवसामि ॥` → `पित्रा सवित्रा।  \nयावद् अच्युतस्य श्री-कृष्णस्य दर्शनं तावन्
  निवसामि ॥` (where instrumental `पित्रा सवित्रा` closes the gloss on `निर्मिते`
  and cannot govern the active `निवसामि` clause) — insert the missing `।  \n`.
  Only insert `।` when the syntactic break (incompatible case/verb government
  or `मूलम्` parallel) is clear; for clauses within one sentence, use `  \n`
  without adding `।`.
- **Syntactic phrase / clause boundaries within a sentence:** Break with `  \n`
  at natural sense-unit boundaries (matching curated `rAmAnujIya` formatting):
  - **Absolutive / gerundial phrases (`-त्वा`, `-य`):** e.g.
    `तीर्थे गत्वा,  \nशुचौ देशे, पादौ प्रक्षाल्य,  \nआचम्य,`
  - **Causal ablatives (`-त्वात्`, `-आत्`) and reason clauses:** e.g.
    `... सापेक्षत्वात्  \nतद्-अप्रतिपत्त्या प्रसिद्धि-प्राचुर्यस्य सापवादत्वात् ।`
  - **Locative absolutes (*sati saptamī*) and participial phrases (`-अन्`,
    `-मानः`):** e.g.
    `... **प्रकाशितासु**  \nसर्वैर् अपि ... **अशक्यतां बुद्ध्वा**  \nनिवृत्तोद्योगः ... **उपालभते** –`
  - **Quotative (`इति`), correlative (`यत्`/`तत्`), and comma/dash-delimited
    clauses:** e.g. `अर्थान्तर-परिग्रहः अनुपपन्नः इति,  \nभाष्यादिषु स्थापितम् ।`
  - **Long parallel modifiers or compound chains:** break before distinct
    predicates/appositives or at major `--`/`–` boundaries when a long chain
    spans multiple clauses (e.g. `जीवात्मनः स्वरूपं  \nदेव-मनुष्यादि-प्रकृति-परिणाम-विशेष-रूप--  \nनाना-विध--**भेद-रहितं**  \nज्ञानानन्दैक-गुणम्।`).
  - **Gloss / meaning restatement (अर्थ-वचनम्):** When a commentary gives a
    word and then its gloss/meaning as a separate utterance, treat them as
    separate sentences/clauses — insert appropriate punctuation (`।`, `,`, `—`,
    as warranted) and `  \n`. E.g. `हे वीर ! दुर्दान्ताः अशिक्षिताः दुरवग्रहाः
    अपरायत्ताः।` → `हे वीर!  \nदुर्दान्ताः अशिक्षिताः।  \nदुरवग्रहाः अपरायत्ताः।`
    (each pair is a term followed by its gloss).
  - **Pratīka-grahaṇa (quoting a symbol/passage):** When introducing a quoted
    pratīka or cited passage (e.g. after `आह`, `निदर्शनमाह`, `उच्यते`), place
    a punctuation marker (`—`, `–`, `:`) and a `  \n` before the quoted text.
    E.g. `तत्र निदर्शनमाह एतैर्गोवृषैर्भिन्नानि...` → `तत्र निदर्शनमाह —  \nएतैर्
    गो-वृषैर् भिन्नानि...`
- **Virāma and sandhi:** `यत्र यत्र विरामः स्वीक्रियते, तत्र तत्र सन्धिः न भवति;
  परन्तु यत्र विरामः न स्वीक्रियते, तत्र अवश्यं सन्धिर्भवति।` — where a pause/virāma
  is taken, do not force sandhi across it; where there is no pause, sandhi must
  hold. A pratīka/quotation break therefore blocks sandhi
  (`तत्र निदर्शनमाह, एतैः...` / `तत्र निदर्शनमाह —  \nएतैः...`, not
  `*निदर्शनमाहैतैः`).
- **Breaking sandhi at phrase / clause / quote newlines:**
  - When a separable seam already sits cleanly at the break, prefer splitting
    without reverting sandhi (`निश्चयादयं` → `निश्चयाद्  \nअयं`,
    `वह्नेर्दाह्यसन्निधौ` → `वह्नेर्  \nदाह्य-सन्निधौ`, `अप्युपपद्यते` →
    `अप्य्  \nउपपद्यते`, `ब्रह्मणोऽभिधेयतया` → `ब्रह्मणो  \nऽभिधेयतया`).
  - When external sandhi (`dīrgha`, `guṇa`, `vṛddhi`, `yaṇ`, or `visarga`)
    fuses two distinct clauses, a `>` blockquote boundary, or a trailing `इति` /
    participial / locative-absolute clause that belongs on its own line, you
    **may break (revert) the sandhi across the newline** (never inline within a
    line):
    - `dīrgha` broken across clause/`इति` breaks: `निश्चिते सतीक्षणादयः` →
      `निश्चिते सति  \nईक्षणादयः`; `जीवस्यानादि...` → `जीवस्य  \nअनादि-कर्म-रूपाविद्या-तिरोहित-स्वरूपस्य`;
      `भवतीति` → `भवति  \nइति शक्यं वक्तुम्,`
    - `guṇa` / `vṛddhi` broken across quote/`इति`/clause breaks:
      `अत्रौदनोपसेचनसूचितोऽत्ता ... उत परमात्मेति सन्दिह्यते` →
      `अत्र\n\n> ओदनोपसेचन-सूचितो ऽत्ता ...\nउत परमात्मा\n\nइति सन्दिह्यते ।`;
      `प्रधानस्याचेतनस्यैवंरूपो` → `प्रधानस्याचेतनस्य  \nएवं-रूपो`
    - `visarga` restored at major clause breaks: `पृष्टो मृत्युस्तस्यार्थस्य` →
      `पृष्टो मृत्युः  \nतस्यार्थस्य`; `परस्य ब्रह्मणश्शरीरतया` →
      `परस्य ब्रह्मणः\n\nशरीरतया`
- **Keep intact (do not over-split):**
  - Leave short single-clause sentences on one line.
  - Never break inside a compound unit (unless at a major `--`/`–` sub-phrase
    seam in a very long chain), across tight noun-modifier pairs, inside
    `[[OLD|NEW]]` / `+++(...)+++`, or so as to strand clitics (`च`, `वा`, `अपि`,
    `एव`, `हि`, `न`, `तु`) alone on a line.
  - Keep verse/śloka pādas one pāda per line ending with `  `.

### Optional sandhi-recreation variants (only when requested)

- **Recreate sandhi:** If the source has an unnatural separation (e.g.
  `अथ स्थापकः अनिरुद्धः`), recreate the correct sandhi (`अथ स्थापको ऽनिरुद्धो`)
  unless punctuation (`।` or `,`) justifies the pause. Never remove a
  pre-existing avagraha (`ऽ`).

### Special hyphenation tools (only when specifically requested)

> **Proofreading vs. hyphenation routing:**
> - **For clean, already-proofread Sanskrit text** needing only sandhi/*samāsa* hyphenation and syntactic clause breaks: use local `hyphene` (`doc_curation.sanskrit.hyphenator`).
> - **For OCR'd or unproofread text** needing contextual error detection (`[[OLD|NEW]]`, `[[??]]`), missing `।` restoration, and discourse-aware clause breaks: **must use a qualified LLM proofreader** (`Qwen3-14B` via Kaggle/Colab tunnel or batch, or a verified frontier model via `antigravity`/`gemini`) — `hyphene` alone is **not** proofreading and must never be reported as such.
>
> **Mandatory random quality check & redo:** Whenever you run `hyphene`, `proofread_text` / `ProofreaderBackend`, or batch `gemini`, inspect a random sample of paragraphs/blocks across the file(s) (and review `git diff` hunks) for merger-veto violations, missed or bad splits (*yaṇ*, *visarga*, final-*m*, compounds), awkward `  \n` clause breaks, missed OCR typos or false `[[OLD|NEW]]` proposals, and untouched `मूलम्` / `+++(...)+++` spans. Redo or hand-correct any subpar passages directly (and fix `doc_curation` if you spot a systematic lexicon/rule gap). If a proofread pass fails to catch obvious OCR errors (`[[OLD|NEW]]`), treat it as under-performing and re-run with a stronger model/effort rather than accepting the output.

**Distilled local SLP1 neural hyphenator (`doc_curation.sanskrit.hyphenator`)** — fast local ONNX model (`doc_curation/data/models/sanskrit-hyphenator-slp1/hyphenator_slp1.onnx`, `60/60` on `hyphenations.toml`, `~3–16 ms`/sentence via `onnxruntime`, zero GPU/server needed), backed by `<2 ms` memory-mapped `BytesTrie` merger-veto & lexicon witnesses (`lexicon.py`, vocabulary in `doc_curation/llm/proofreader/data/vocabulary/`). Performs hyphenation and optional syntactic clause soft-breaks (`clause_newlines=True/False`) without editorial source-word changes, while preserving `<details><summary>मूलम्...</summary>` blocks, `+++(...)+++` glosses, and Vedic US accents (`᳓`/`᳙`):

```python
from doc_curation.md import library
from doc_curation.md.file import MdFile
from doc_curation.sanskrit.hyphenator import hyphene, hyphenate_word

# Single string or word:
clean_hyphenated = hyphene(text, clause_newlines=False)

# Bulk directory transform:
library.apply_function(
    fn=MdFile.transform, dir_path=dir_path,
    content_transformer=lambda c, *args, **kwargs: hyphene(c, clause_newlines=True),
)
```

**Long-token residual curation chain (`doc_curation.sanskrit.hyphenator.token_map`)** — after a bulk `hyphene` pass (and `rejoin_merger_violations` / punctuation normalization), residual long unsplit Devanāgarī tokens (`>= 20` SLP1 chars, plus any spot-checked 1-char bad hyphen splits) can be curated as a compact `{raw_token: segmented_token}` map via a free/lightweight coding agent and applied back safely:

```python
from doc_curation.sanskrit.hyphenator import (
    apply_hyphenation_map_to_details_dir,
    build_validated_hyphenation_map,
    collect_long_tokens_in_details_dir,
    curate_details_dir,
    curate_residual_tokens_with_llm,
    has_suspicious_consonant_bridge_split,
    partition_tokens_with_hyphene,
)

# 1. Extract unique unhyphenated tokens >= 20 SLP1 chars across target blocks:
long_tokens = collect_long_tokens_in_details_dir(dir_path, title_pattern=r"विश्वास-प्रस्तुतिः", min_slp1_chars=20)

# 2. Shrink via deterministic hyphene (recovering [म्त्न्]्-vowel seams and filtering
#    consonant-bridge / clipped-stem artifacts via has_suspicious_consonant_bridge_split):
vetted_map, residual = partition_tokens_with_hyphene(long_tokens, reject_consonant_bridge=True)

# 3. Curate residual unsplit tokens via resumable LLM batches + deferred repair
#    (or swap in a custom llm_json_fn; validate_devanagari_hyphen_edit blocks vowel-merger splits
#    and orphan combining marks `[\s\-–]\p{M}`):
llm_curated, _ = curate_residual_tokens_with_llm(residual, checkpoint_path=ckpt_json, rejected_path=rej_json)
merged, rejected = build_validated_hyphenation_map({**vetted_map, **llm_curated})

# 4. Apply boundary-safe replacements across only matching blocks (leaving मूलम्* untouched):
stats = apply_hyphenation_map_to_details_dir(dir_path, merged, validate=False, apply=True)
# Or run steps 1-4 in one call / CLI:
# stats = curate_details_dir(dir_path, use_llm=True, checkpoint_path=ckpt_json, apply=True)
# python -m doc_curation.sanskrit.hyphenator.token_map <dir_path> --use-llm --checkpoint ckpt.json --apply
```

(For Mahābhārata `dAxinAtya-pAThaH` PM-extra blocks, `doc_curation_projects.puraaNa.mahaabhaarata.daxinatya_merger` wraps steps 1 and 4 directly in `collect_long_tokens_in_extra_pm_blocks` and `apply_token_map_to_extra_pm_blocks`.)

## Final Markdown formatting

- **Quotes & mantras**: quotes under five words in `"..."`; longer quotes and mantras as blockquotes (`>`).
- **Structure**: end verse pāda lines, prose sentence lines within a paragraph, and separated syntactic phrase/clause lines with two trailing spaces (`  `, soft break); use a blank line (`\n\n`) only between paragraphs, blockquotes, or blocks.
- **Navigation headings**:
  - **Prose and long articles (outside `<details>`):** Add concise, informative topic-level Markdown headings (`##`, `###`, `####`) to make navigation and browsing easy (and `## A`–`## Z` letter headings for alphabetical indices); leave trivial single-topic notes unsplit.
  - **Respect existing headings:** Keep existing titles and structural headings (e.g. `# Title`, `## Intro`, `## Lecture One`), normalize malformed or out-of-order heading transitions so hierarchy stays strictly monotonic (never skip levels, e.g. `##` → `####`), and nest newly inserted `##` / `###` / `####` subheadings cleanly beneath them.
  - **Placement invariants:** Never insert a heading directly before an unrelated footnote definition (`[^id]:`), a mid-sentence continuation paragraph, a trailing attribution line (e.g. `[First published: ...]`), or joined on the same line cluster as `[[Pnnn]]` without a blank line; if a topic change occurs mid-paragraph, split at a sentence boundary first and re-pair each `[^id]:` definition with the half-paragraph referencing it.
  - **Inside `<details>` blocks:** Never use Markdown `#` headings inside `<details>...</details>` blocks — format internal section labels inside details blocks as bold lines (`**...**  `) instead (and never edit `<details><summary>मूलम्...</summary>` blocks).
- **Page numbers**: format page numbers (e.g. `६४`) as `[[P64]]` at the precise break point, even mid-paragraph.
- **Footnotes**: Markdown footnote syntax `[^n]`, definitions placed next to the paragraph containing the reference, references unique and reflecting the source numbering where possible (e.g. page-12's footnote 1 → `12_1`).
- Preserve `<details><summary>मूलम्...</summary>...</details>` blocks untouched and process only text outside them.

## Specialist & batch LLM tools

### Empirical Model Choice by Language & Effort (TMK 3-Language Eval)

Based on side-by-side testing across raw OCR Sanskrit (`sa`), Kannada-in-Devanāgarī with embedded Sanskrit (`kn`), and Tamil-in-Devanāgarī with embedded Sanskrit (`ta`) — see `doc_curation/llm/proofreader/README.md` for `Qwen3-14B` held-out metrics:

| Model / Tier | Sanskrit (`sa`) | Kannada-in-Devanāgarī (`kn`) | Tamil-in-Devanāgarī (`ta`) | Speed & Notes |
| :--- | :--- | :--- | :--- | :--- |
| **`gemini-4-hydrogen#xhigh`** | **`12/12`**, exact `[[देह / तिरेकं\|देहातिरेकं]]`, caught `6-4-2→4-4-2`, `[[घनीयम्\|??]]`, `strict_ok=True` | **`8/8`**, `[[स्याब्यास्\|??]]`, `strict_ok=True` | **`5/5`** + title, `0` Tamil over-edits, `strict_ok=True` | `361–762 s` (`61k–88k` output+thinking tokens) via `agy`; highest precision/honesty (`[[??]]`) for short critical passages. |
| **`gemini-4-hydrogen#high`** | `11/12` + caught `6-4-2→4-4-2` Upaniṣad ref, `strict_ok=True` | `8/8` hits (watch `[[[` bracket typo → validate `strict_markers=True`) | `5/5` embedded Skt hits, `0` Tamil over-edits, `strict_ok=True` | `129–169 s` via `agy`; use for subtle citation/verse doubts. |
| **`gemini-4-hydrogen#medium`** *(Recommended default)* | **`12/12` OCR hits**, `0` false edits, `strict_ok=True` | **`8/8` hits**, clean headers, `0` Kn over-hyphenation, `strict_ok=True` | **`5/5` embedded Skt hits**, **`0` Tamil over-edits**, `strict_ok=True` | **`38–57 s`** via `agy`; best accuracy/speed balance across all 3 languages. |
| **`gemini-4-hydrogen#low`** | `12/12` (marks `[[??]]` instead of guessing), `strict_ok=True` | `6/8` hits (missed `वर्ष्म` / `चर्मदृष्टेर्`, `[[[` typo) | `5/5` + caught title, `0` Tamil over-edits, `strict_ok=True` | `20–23 s`; viable for clean Tamil-Devanāgarī or fast first pass if verified. |
| **`gemini-4-neon#high` / `#xhigh`** | *Timed out `>900 s`* | *Timed out `>900 s`* | *Not reached (`>900 s`)* | Exceeds 15 min per ~1.5 KB snippet — **do not use** for bulk proofreading. |
| **`gemini-4-neon#medium`** | `11/12` + exact `[[देह / तिरेकं\|देहातिरेकं]]` & `[[??]]`, `strict_ok=True` | `8/8` hits, `strict_ok=True` | `5/5` embedded Skt hits, `0` Tamil over-edits, `strict_ok=True` | `109–137 s` (`2–3×` slower than `hydrogen#medium`). |
| **`gemini-4-neon#low`** | `12/12` (`[[घनीयम्\|गणनीयम्]]`), `strict_ok=True` | `6/8` hits, `strict_ok=True` | `5/5` embedded Skt hits, `0` Tamil over-edits, `strict_ok=True` | `40–67 s`; solid secondary option if `hydrogen` quota is tight. |
| **`muse-spark-1.3`** (`low`/`medium`/`high`) | `7–9/12`, **false edits on valid Sanskrit** (`न्यरूपि→निरूपि`, inline sandhi broken) | `2–4/8`, missed Kannada OCR & kept `नीत-रागो` | `low`/`med`: **12–15 false rewrites** of Tamil phonology (`प्रम्ह→ब्रह्म`, `पोदायनर्→बोधायनर्`); `high`: `5/5` + title, `0` over-edits (`21.8k` output+reasoning tokens) | **Avoid `muse-spark-1.3` (`low`/`medium`) for Indic OCR proofreading** (`high` works on `ta` at high token cost, still hallucinations on `sa`/`kn`). |
| **`Qwen3-14B` LoRA** (`doc_curation.llm.proofreader`) | Held-out `eval_report.json`: **`97.0%` char sim**, `62.5%` clause breaks, **`0.0%` raw `[[OLD\|NEW]]` recall** on subtle 1-char typos (`merger_veto_acc=42.9%` pre-guard, `100%` post-guard) | *Sanskrit-only SFT* (not trained for Kannada prose) | *Sanskrit-only SFT* (not trained for Tamil prose) | Offline Kaggle/Colab T4 (`never run locally`); live 3-lang Kaggle eval `vishvasvasuki/qwen3-14b-sanskrit-proofreader-infer` queued. Good for Sanskrit discourse/clause formatting + `guards.py`, weak on subtle 1-char OCR proposals without frontier verification. |

> **Default routing:** Use **`antigravity` `gemini-4-hydrogen#medium`** (or `gemini-4-hydrogen` via `llm/gemini` when API keys are unthrottled) for Sanskrit, Kannada-in-Devanāgarī, and Tamil-in-Devanāgarī OCR proofreading; escalate tricky Sanskrit passages to `gemini-4-hydrogen#high` or `gemini-4-neon#medium`. Always run `validate_proofread_markdown(..., strict_markers=True)` on outputs.

**1. Fine-tuned `Qwen3-14B` Sanskrit proofreader LoRA (`doc_curation.llm.proofreader`) — only when specifically requested** — covers the **full skill** when OCR cleanup (`[[OLD|NEW]]` source-error suggestions, `[[??]]` illegible spans, `[[P64]]` page tags, footnotes), discourse-aware syntactic clause soft-breaks (including cross-newline sandhi restoration), and sandhi-preserving hyphenation are needed together (pass `suggest_corrections=False` for hyphenation/formatting only; see `doc_curation/llm/proofreader/README.md`). Local adapter weights live at `doc_curation/data/models/qwen3-14b-sanskrit-lora/` (Kaggle: `vishvasvasuki/qwen3-14b-sanskrit-proofreader-lora`), wrapped with deterministic `मूलम्` masking, inline merger-veto snap-back, and `[[OLD|NEW]]` silent-edit guards (`guards.py`). Use via an OpenAI-compatible `vLLM` Colab/Kaggle tunnel (`proofread_text` or `ProofreaderBackend` with `text_chunker` / `detail_chunker`) or offline Kaggle/Colab batch jobs (`kaggle_runner.stage_batch_dataset` → Kaggle kernel, or `kaggle_runner.prepare_colab_batch` → `apply_colab_results` for a free Colab T4; `apply_downloaded_outputs` applies Kaggle outputs):

```python
from doc_curation.llm import text_chunker
from doc_curation.llm.proofreader import ProofreaderBackend, build_system_prompt, proofread_text
from doc_curation.md import library

backend = ProofreaderBackend(base_url="https://<tunnel>/v1")

# Single string:
cleaned = proofread_text(raw_md, backend=backend, clause_newlines=True, suggest_corrections=True)

# Whole directory:
prompt = build_system_prompt(clause_newlines=True, suggest_corrections=True)
library.apply_function(
    fn=text_chunker.process_text_chunks, dir_path=dir_path,
    prompt=prompt, backend=backend,
)
```

**2. Gemini Hydrogen (`llm/gemini`) — free key rotator, can be used at will (quota may run out)**:

> **Use `gemini-4-hydrogen` or better for Sanskrit proofreading.** Do **not** use weak/older flash models (e.g. `gemini-3.8-flash`, `gemini-2.0-flash`, `gemini-flash-lite*`) — they produce poor Sanskrit, sandhi, and hyphenation.

```python
import os
from doc_curation import llm
from doc_curation.llm import gemini
from doc_curation.md import library

prompt_path = os.path.expanduser("~/gitland/vishvAsa/dyumatsyAH/content/prakriyA/proofreading/editing/AI-prompt/Sanskrit_devanAgarI_markdown.md")
library.apply_function(
    fn=gemini.process_text_chunks_with_keys, dir_path=...,
    prompt=llm.get_prompt(prompt_path),
    model_id="gemini-4-hydrogen",
    dry_run=False,
)
```

To process only details blocks, use `gemini.process_details_with_keys` instead
(using `bare-hyphenator.md` in the same directory when processing `मूलम्` or
standalone detail blocks).

## Validation, two-column scans, and witness alignment (`ocr_helper`)

`doc_curation.md.content_processor.ocr_helper` provides deterministic verification
and scan/witness helpers for coding-agent proofreading passes:

- **Strict marker & structure validation:** Run
  `validate_proofread_markdown(..., strict_markers=True)` (single string) or
  `audit_proofread_dir(..., strict_markers=True)` (directory audit returning
  per-file reports and `proofreaders` frontmatter metadata). Pass
  `strict_markers=True` explicitly (it defaults to `False` for legacy callers)
  so `report["ok"]` also rejects:
  - `inner_bracket_corrections`: literal `[` or `]` inside unnested `[[...|...]]`
  - `multi_pipe_corrections`: more than one `|` inside `[[...]]`
  - `empty_right_corrections`: empty replacement side `[[OLD|]]` (`[[|NEW]]`
    insertions remain valid)
  - `unbracketed_pipes`: stray `|` outside fenced code blocks, GFM tables,
    balanced `[[...]]`, escaped `\|`, inline backtick spans, and HTML `<...>` tags
  Combine with `ignore_html_tags=("details", "summary", "img", "br")`,
  `check_headings=True` (`section_helper.audit_headings`), and
  `ignore_unspaced_page_markers=True` when intentional mid-word `[[Pnnn]]` breaks
  exist.
- **Two-column scan image & OCR text helpers:**
  - For heavy scan re-OCR or multi-page vision verification, delegate to the `text-extraction-ocr` skill (on Kaggle, or `doc_curation.llm.proofreader.kaggle_jobs.vlm_footnote_auditor` for batch footnote audits).
  - Before vision/OCR reading on two-column pages (indices, glossaries,
    appendices), crop left/right strips with overlap around the detected
    whitespace gutter using `find_column_split_fraction`,
    `split_two_column_image`, or `split_two_column_images` (lazy-imports
    `PIL.Image`).
  - When existing OCR mixes columns side-by-side (`|` dividers or wide space
    gaps), restore left-then-right reading order per page via
    `extract_page_segments`, `decolumnize_two_column_page`, and
    `decolumnize_two_column_markdown`.
- **Parallel witness & reference alignment:** When a clean reference edition or
  alternate OCR witness exists alongside scanned pages (`[[Pnnn]]`), use
  `segment_reference_entries`, `align_entries_to_pages`,
  `insert_page_markers_from_witness`, and `reorder_page_entries_by_witness` to
  align entries monotonically (Viterbi DP with script-aware diacritic folding),
  transfer missing `[[Pnnn]]` markers, or un-scramble column-shuffled blocks.

## Report

Explicitly separate **proofreading** (`[[OLD|NEW]]` contextual OCR/source-error review performed by a qualified LLM/human) from **hyphenation/cleanup** (`hyphene`, `fixer`, `token_map`, regex normalization). Report the edits and hyphenation performed, validation results (`validate_proofread_markdown(..., strict_markers=True)` / `audit_proofread_dir(..., strict_markers=True)`), which random spot-checks you ran (and any blocks you redid/fixed after tool execution), whether `LLM proofreading state` was updated (in progress) or removed with `proofreader` metadata updated (on completion of an actual proofreading pass — never for hyphenation-only passes), and list anything left for a human — unproofread layers, doubtful readings, missing source images, style rules that did not apply.
