---
name: commentary-translation
description: Interleaves, formats and wraps translations, commentaries and avatārikās in Markdown files with विश्वास-प्रस्तुतिः and मूलम् blocks (also files with only such blocks) — सर्वा अवतारिकाः / सर्वाष् टीकाः wrappers, विश्वास-प्रस्तुतिः - VERSE_ID titles for selective inclusion, near-use footnotes, layer/pāṭha normalization, cross-recension reuse/deduplication. Use when aligning translations/ṭīkās/avatārikās, structuring विश्वास-प्रस्तुतिः / मूलम् files, wrapping commentary clusters, or consolidating across recensions.
---

Interleave and wrap translations, avatārikās, and commentaries into the Markdown files you are given.
In doing this, heed what has been said in the `md-processing` skill.

**Required imports:**
```python
from md_curation.content_processor.commentary import helper, interleaver
```

(`helper` is Rust-backed via `md_curation/src/content_processor/commentary/helper.rs`; `interleaver` is still Python.)

## Pending paid-LLM work (default for demanding languages/scripts)

- Do not block interleaving on a paid-LLM pass, and do not launch one by default.
- This applies whenever good paid-LLM judgement is needed, e.g.:
  - Grantha, Tamil, Kannada, Telugu, Malayalam, Bengali, or Oriya commentary/translation;
  - dense Sanskrit śāstra, mixed-script pages, or column-scrambled OCR;
  - alignment needing semantic boundary checks, or OCR cleanup needing contextual proofreading.
- Deterministic/local DP alignment (below) may proceed and be published.
- Paid-LLM-heavy work left undone must be recorded, never silently claimed as done:
  - Add a `TODO: Pending details` block at the top of the host file, after frontmatter and any `> **Source**:` line, before the body.
  - Mirror the same pending items in the directory `_index.md` when a directory page exists or is created for the work.
  - Name the source(s), what local/deterministic alignment was done, and exactly what remains.
  - Remaining work typically includes: semantic spot-checks (Verification checklist item 7), doubtful-span resolution, and any paid proofreading of OCR/commentary text.
- Remove the `TODO: Pending details` block (file and `_index.md`) only when that pending pass is actually completed.

## Preparation

### Generate or split `मूलम्` blocks if missing or coarse

- If the files have no `<details><summary>मूलम्</summary>` blocks (or have coarse blocks that should be split to sense units), use the `text_to_blocks` skill first (`text_to_vipra_mula_blocks(..., use_local_hyphenator=True)` / local `hyphene` for fast clean-text hyphenation; `Qwen3-14B` `proofread_text` when OCR cleanup & discourse clause breaks are also needed).

### Ready translation & commentary source — Pramāṇa (`https://indike.org/pramana/`)

- Check Pramāṇa first whenever a work needs an English translation (`~en-mt` CC0 `Gemini 3.8 Flash`, or public-domain scholarly translations such as `~en-jolly` / `~en-buhler`) or commentary (`!...`) across `in.veda`, `in.purana`, `in.niti`, `in.darsana`, `in.lit`, etc.
- Reuse `doc_curation.scraping.misc_sites.indike` (caches JSON under `~/.cache/doc_curation/indike_pramana/json/`; bulk sync via `doc_curation_projects/sites/pramana_sync`):

```python
from doc_curation.scraping.misc_sites import indike

# 1. Discover available works / translations / commentaries:
children = indike.list_node_children("in.purana.varaha")
info = indike.fetch_node_info("in.purana.varaha~en-mt")  # check edition/model & license

# 2. Fetch paired Sanskrit + translation JSON (untruncated) and group by chapter:
sa_payload = indike.fetch_doc_json("in.purana.varaha")
en_payload = indike.fetch_doc_json("in.purana.varaha~en-mt")
by_ch = indike.group_indike_bilingual_chapters(sa_payload, en_payload)

# 3. Interleave above मूलम् (Sanskrit-to-Sanskrit monotonic DP + bilingual DP for m:1 prose/splits)
#    and wrap clusters in सर्वाष् टीकाः (idempotent):
updated_md, stats = indike.interleave_indike_translation_into_markdown(
    host_md,
    by_ch["1"],
    summary_title=indike.GEMINI_SUMMARY_TITLE,  # "Gemini 3.8 Flash" for ~en-mt, or author surname
    wrap_sarvash_tikah=True,
)
# 4. Record collapsible attribution in the directory's _index.md:
attr_block = indike.format_attribution_details(en_payload, summary_prefix=indike.GEMINI_SUMMARY_TITLE)
```

#### Scholarly and human translations from Pramāṇa

- For Sacred-Texts / SBE scholarly translations with embedded footnotes (`~en-jolly` etc.), also see `indike.extract_jolly_passages` and `doc_curation_projects/smRti/jolly_indike`.
- For **human translations and Sanskrit commentaries** from Pramāṇa (`~en-<author>` and `!...`, without `~en-mt`), reuse the dedicated helpers in `doc_curation.scraping.misc_sites.indike`:

##### Verse-numbered human translations

- `parse_subbarau_chapters`, `parse_vijnanananda_chapters`, `parse_taluqdar_chapters` + `align_numbered_translations_to_mula_blocks` + `insert_commentary_or_translation_blocks(..., position="above_mula", range_labels=labels)` (places human translation ahead of `Gemini 3.8 Flash` when present and annotates multi-verse spans as `(vv. a–b)`).

##### Unnumbered English prose translations (with footnotes)

- `parse_prose_chapters_with_notes` + `map_english_chapters_monotonic` (or cross-lingual `map_english_chapters_to_sanskrit_monotonic` supporting `1:1`, `m:1`, and `1:k` splits when no local English reference exists) + `align_prose_translation_to_verses(local_mulas, passages, local_ref_en=...)`.
- Alignment engine: monotonic Viterbi DP combining normalized Indic-English IDF overlap against existing per-verse English, direct Sanskrit anchors, speaker cues, and near-use footnote binding

##### Sanskrit commentaries (`!...`)

- `map_commentary_chapters_monotonic` (inverted-index IDF 6-gram cosine DP) + `align_sanskrit_commentary_to_mula_blocks` (opening-pratīka + IDF 5-gram monotonic DP with Devanagari transliteration).
- Then `insert_commentary_or_translation_blocks(..., position="below_mula")` (or direct append to `static/.../sarvASh_TIkAH/` files followed by `include.transformer.surgical_prefill_transitive`).
- Plus `append_attribution_to_index` for `_index.md`.

##### Reusable directory drivers & CLI (human-only by default, refuses `~en-mt` without `--allow-mt`)

- `indike.interleave_human_commentary_into_dir`, `indike.interleave_human_prose_into_dir`, zero-drop hybrid exact-ID + monotonic DP drivers (`indike.interleave_human_commentary_zero_drop`, `indike.interleave_human_prose_zero_drop`), and bulk `pramANa-sankalanam` directory driver `indike.interleave_pramana_dir`
- Or via CLI: `~/gitland/python_venv/bin/python -m doc_curation.scraping.misc_sites.indike --mode commentary|prose|commentary-zero-drop|prose-zero-drop|pramana-dir [--git-repo <repo/content> --sync-catalog --map-source LLM-<model>] ...`.

### Local DP aligners vs. `Qwen3-14B` LoRA (`doc_curation/llm/proofreader/README.md`)

- Use the zero-GPU local DP aligners by default — `interleave_source_into_markdown(..., backend=None)` (`99.1%` segment-to-core & `100.0%` role in `<3 ms`/segment via Sandhi/Pratīka Viterbi DP) for Sanskrit commentaries
- Also `translation_matcher.insert_translation_details(..., backend=None)` (`100%` partition validity & `72.4%` span word-F1 in `~34 ms`/batch via Bilingual Monotonic DP) for instant zero-GPU plain-translation alignment.
- When specifically requested (or when free/idiomatic translations lack lexical anchors), `backend=ProofreaderBackend(...)` reaches `94.4%` span word-F1 (`0.77` words MAE, `68.8%` all-boundaries-exact) on `translation_matcher` and `100.0%` role / `93.8%` cutoff on `commentary_interleaver`.

## Commentary / translation insertion
### Matching & alignment
**Empty layer:** if the source has no commentary for a core text (e.g. only a colophon follows), omit it's commentary block for the group rather than leaving an empty block.

**Verifying alignment & digitization artifacts:** Never align solely by translation item numbers—verify lexical/semantic correspondence against the Sanskrit so shifted, misplaced, or duplicated translation passages are caught.

- Check section-level `> *Note:*` blocks carefully (print/OCR sources often leave the introductory note for section `N+1` at the end of section `N`, or duplicate an inline footnote) and place each note only at the section or block it actually introduces.

#### Normalization

##### Layer & pratīka alignment

- `विश्वास-प्रस्तुतिः` often adds `+++(...)+++` glosses, supplied elliptical verbs, hyphens, and punctuation not present in `मूलम्`.
- Mask or strip `+++(...)+++` glosses, svaras (`[\u0951-\u0954\u1cd0-\u1cff]`), and nasal/visarga variants when aligning sentence segments or commentary pratīkas across layers (including yaṇ-sandhi restoration `इ/ई → य्`, `उ/ऊ → व्`, `ऋ → र्`), and never split on daṇḍas inside `+++(...)+++`, quotes (`"..."`, `“...”`, `'...'`), or parentheses (`(...)`, `[...]`).

##### Cross-recension pāṭha comparison

- Before comparing parallel passages across recensions or śākhās (`doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.norm.normalize_phonetic` / `is_no_patha_bheda`), ignore all of the following:
  - verse/stanza/kaṇḍikā numbers (`॥२४॥`), punctuation, whitespace/line wraps, `-` hyphens, `**...**`, `+++(...)+++` glosses;
  - inter-word halant+vowel joins (`म् अ` ↔ `म`);
  - `ऽ`/`ऽअ` hiatus orthography;
  - pure scribal gemination after `र्` (`र्द्ध`↔`र्ध`, `र्म्म`↔`र्म`).
- Preserve internal pluta digits (`२`/`३`), `ड`/`ळ` and nasal variants, and — for accented texts — US accents (`᳓`/`᳙`) as significant.

#### Cross-recension alignment, reuse & deduplication (`विश्वास-प्रस्तुतिः` vs. `सर्वाष् टीकाः`)

When consolidating parallel passages across recensions or śākhās (Smṛti, Epics, Śāstra, Veda, etc.):

##### Two-part static layout (no separate `mUlam/` dirs)

- Shared static trees consist of `vishvAsa-prastutiH/` + `sarvASh_TIkAH/` (do not create or keep separate `mUlam/` directories; put each recension's mūlam inside `sarvASh_TIkAH/` as `<details><summary>मूलम् - <Recension/Śākhā></summary>`).

##### No real pāṭha-bheda (exact normalized text, and matching US accents when accented)

- Share and `js_include` **both** `vishvAsa-prastutiH/` **and** `sarvASh_TIkAH/` (`title="सर्वाष् टीकाः"`) — or, for shared strict blocks without a separate `sarvASh_TIkAH/` split (e.g. non-Ṛk `yajuH/sarva-prastutiH/`), use a combined `sarva-prastutiH/...md` with `includetitle="false"`.
- Title rule for the `vishvAsa-prastutiH/` include: `title="विश्वास-प्रस्तुतिः"`, **except** inside another `vishvAsa-prastutiH` file/block where it has no title — `includetitle="false"` with no `title` attribute
- Shared `vishvAsa-prastutiH/` and combined `sarva-prastutiH/` files must use **US accents only** when accented (see the `accenting` skill).

##### Minor pāṭha variant

- Keep `विश्वास-प्रस्तुतिः` **separate/local** in each host (do not share combined `sarva-prastutiH/` on variants) and merge/`js_include` **only** `sarvASh_TIkAH/` (`title="सर्वाष् टीकाः"`).
- Inside the shared `sarvASh_TIkAH/` file or `सर्वाष् टीकाः` block, disambiguate variants explicitly:
  - Always qualify recension/śākhā mūlams explicitly as `<summary>मूलम् - <Recension/Śākhā></summary>` (e.g. `मूलम् - द्राविडः`, `मूलम् - शाकलम्`, `मूलम् - शौनकम्`, `मूलम् - माध्यन्दिनम्`, `मूलम् - काण्वम्`, `मूलम् - तैत्तिरीयम्`).
  - Add `<summary>पदपाठः - <Recension/Śākhā></summary>` when present (e.g. `पदपाठः - काण्वः`, `पदपाठः - दयानन्दादि`, `पदपाठः - तैत्तिरीयः`).
  - Qualify colliding commentator titles by recension/śākhā (e.g. `<summary>सायण-टीका (काण्वी)</summary>` when multiple recensions' Sāyaṇa commentaries coexist).

##### Interleaving a different recension into a single host file

- When interleaving a commentary or translation based on another recension (e.g. Sāyaṇa pāṭha vs. Drāviḍa pāṭha) into a single host file, align by parallel verse/mantra/clause boundaries while leaving the host's `मूलम्` and `विश्वास-प्रस्तुतिः` unchanged.

##### Variant-edition mūlam interleaving (procedure)

- When a whole variant edition (not just its commentary) must live alongside the canonical text, align variant verses to canonical mūlam blocks first — monotonic word-level alignment tolerating sandhi/orthographic differences and merged-vs-split verse segmentation (break length-mismatched anchors and re-solve with local span DP; verify low-similarity pairs by hand).
- Then insert `<details><summary>मूलम् (<source>-पाठः)</summary>` (e.g. `मूलम् (इण्डिक-पाठः)`, after the `मूलम् - <Recension>` / `मूलम् (<edition>)` pattern) carrying the variant's pāṭha — including any variant-only speaker/chapter-header lines, which the canonical edition often merges into the verse block.
- Insert only where the variant genuinely differs; leave identical verses solo. Wrap only clusters that gain an alternate block. Reusable driver: `md_curation.content_processor.commentary.variant_merger.interleave_directory` (plus `wrap_bare_verses`, `insert_variant_only_clusters`, `audit_alignment`, and a CLI).

##### Variant-only text (no canonical counterpart)

- Never silently drop verses the variant alone carries. Create new clusters for them in sequential position — a `विश्वास-प्रस्तुतिः` block (variant text as presentation) plus a `सर्वाष् टीकाः` wrapper holding only the variant mūlam block (no canonical `मूलम्`, since none exists).

##### Interleaving report block in the directory `_index.md`

- Record every variant interleaving in a `<details><summary>LLM-<model> - <variant> interleaving</summary>` block (e.g. `LLM-muse-spark - indike interleaving`) so future editions can account for it.
- The block records: method summary, paired/unpaired counts, the canonical-only list (colophons + verses with incipits), the integrated variant-only list with host positions, any bare-verse normalization performed, and known quirks.
- Known quirks include: doubtful readings, offset half-verse segmentation in mantra sections, forward-merged alternate blocks covering following canon verses, split-canon merges attached to the first block only, divergent adhyāya divisions.

##### Other cross-recension rules

- **Keep `सर्वा अवतारिकाः` local & align unit granularity:** Keep `<details><summary>सर्वा अवतारिकाः</summary>` (`*- अवतारिका`, `*विनियोगः`) local per recension/context in the host file above `विश्वास-प्रस्तुतिः`/`js_include`. Align stanza/verse granularity across shared `static` files and update all host includes across repos when splitting or merging units.
- **Propagation & Vedic specifics:** After editing shared hosts or `static/` targets, refresh transitive `js_include` prefills across `vishvAsa` repos (see the `website` skill). For Vedic dedup pipelines, split-hemistich viniyoga rules, and `VedicCorpusCounter` provenance checks, see the `vedic` skill.

#### Sanskrit commentary - alignment engines

##### 1. Multi-role Vedic & Śāstric interleaving (`interleave_source_into_markdown`, zero retyping)

What it does:

- Slices source text quote-safely (never cutting inside `"..."`, `“...”`, Sanskrit `'...'`, `(...)`, or `+++...+++`).
- Extracts sandhi-restored pratīkas (`**bold**`, unquoted `... इति`, dash lead-ins, opening headwords, stem-IDF overlap), while masking `'...' इति` sūtra citations.
- Classifies `/commentary_translation` roles: `heading`, `viniyoga` + *kalpa* continuations, `avatarika` (including multi-ṛk *chandas* & edition notes), `tika` (including single-ṛk *chandas* notes), `translation`, `note`, `viniyoga_sangraha`.
- Solves a global Monotonic Viterbi DP, and runs the 6-point verification checklist automatically:

```python
from doc_curation.llm.proofreader import interleave_source_into_markdown

res = interleave_source_into_markdown(
    host_md,
    source_commentary_text,
    author_label="भट्टभास्करः",
    is_sarvash_tikah=is_sarvash_tikah,
    backend=None,  # Pure local sandhi/pratīka Viterbi DP (no GPU/LLM needed)
)
assert res["verification"]["ok"], res["verification"]
updated_md = res["markdown"]
host_only_viniyogas = res["withheld_viniyogas"]
```

##### 2. Plain `*-टीका` below `मूलम्` (`interleave_TIkA_below_mUla`)

When placing a single-role Sanskrit commentary directly below `<details><summary>मूलम्</summary>` from file paths:

```python
interleaver.interleave_TIkA_below_mUla(dest_file, commentary_file, tika_title="भट्टभास्कर-टीका")
interleaver.verify_sentence_order(dest_file, commentary_file, tika_title="भट्टभास्कर-टीका")
```
Both file arguments are **file paths (str)**, not `MdFile` objects; `tika_title` defaults to `"टीका"` across `interleave_TIkA_below_mUla`, `verify_sentence_order`, `remove_commentary_blocks`, and `realign_TIkA_below_mUla`.

##### 3. Multi-source `sarva-prastutiH` consolidation (`md_curation.content_processor.commentary.sarva_merger`)

When consolidating multiple commentary / translation editions (e.g. Purāṇa/Śāstra multi-author bold-mūla editions, unlabelled interleaved mūla+ṭīkā files, or English/vernacular lecture transcripts with backward class recaps) into a `विश्वास-प्रस्तुतिः` host tree wrapped in `सर्वाष् टीकाः` / `सर्वा अवतारिकाः`:

```python
from md_curation.content_processor.commentary import sarva_merger

fm, tokens, clusters = sarva_merger.parse_host_clusters(host_md)
parsed = sarva_merger.parse_bold_mula_multi_commentator(src_md, header_handlers)
assert not parsed.unhandled_lines  # audit 100% of commentary lines before merging
idxs, scores = sarva_merger.align_items_dp(parsed.items_by_author["श्रीधरः"], clusters)
# Also available: parse_wrapped_host_clusters + insert_commentaries_into_wrapped_host
# (non-destructive merge into already-wrapped सर्वाष् टीकाः hosts, with optional
# idempotent sampradāya/anuvāda subgroup wrapping via group_details_in_wrapper_body /
# subgroup_classifier + subgroup_order + pre_leading_predicate + leading_predicate + wrappers_after_leading,
# rename_details_titles_recursive, and strip_shloka_number_headings),
# parse_verse_delimited_multi_commentator (॥ SK.CH.V ॥ multi-chapter/author editions),
# parse_details_mula_multi_commentator + align_items_sparse_dp + render_standalone_commentary_chapter
# (whole-skandha alignment across recensions with differing chapter divisions and standalone extra chapters), parse_pothi_commentary_chapters
# (pothi scans with embedded bold/unbolded mūla boxes and per-page footnotes),
# parse_bbt_verse_markdown (## Text N + ### Synonyms/Translation/Purport),
# parse_interleaved_mula_commentary, parse_shloka_header_lecture, align_lecture_runs_dp,
# clean_lecture_pdf_artifacts, transform_details_bodies_recursive, and
# reconcile_commentary_sources.
merged = sarva_merger.assemble_and_wrap_chapter(
    fm, tokens, [("श्रीधरः", by_cluster)], mula_summary="मूलम् (गोरक्षपुरम्)",
)
report = sarva_merger.verify_merged_markdown(
    merged, orig_host_md=host_md, expected_mula_summary="मूलम् (गोरक्षपुरम्)",
)
assert report.ok
```

See `doc_curation_projects/puraaNa/viShNu_puraaNam/sarva_prastuti` (unwrapped host) and `doc_curation_projects/puraaNa/bhaagavatam/sarva_prastuti` (already-wrapped host + verse-delimited multi-commentator source) for full drivers.

##### Plain translation streams - alignment engine

When placing a plain English/vernacular translation stream above `<details><summary>मूलम्</summary>` (and below `विश्वास-प्रस्तुतिः`) with **zero retyping**, use `doc_curation.llm.translation_matcher.insert_translation_details`.

- With `generate_fn=None` (default when `backend=None`), it runs the fast local bilingual Monotonic DP aligner (`doc_curation.llm.proofreader.translation_aligner.local_translation_generate_fn` — discourse-pivot, sūtra-number, technical-lexicon, and IAST→SLP1 stem anchors at `~34 ms/batch` with `100%` partition validity):

```python
from doc_curation.llm import translation_matcher

translation_matcher.insert_translation_details(
    dest_md_path,
    translation_md_path,
    backend=None,        # Pure local bilingual Monotonic DP (no GPU/LLM needed)
    generate_fn=None,
    translation_title="Thibaut",  # Custom <AuthorName> summary; defaults to "Translation"
    dry_run=False,
)
```

### Order & cluster anatomy

**Block order within each unit cluster (e.g. Śāstric, Smṛti, Vedānta, or Vedic text):**

1. Optional `<details><summary>सर्वा अवतारिकाः</summary>` (wrapping pre-presentation blocks such as `<details><summary>*- अवतारिका</summary>`, `*- प्रस्तावः`, `*- भूमिका`, `*विनियोगः`, `भास्करोक्त-विनियोगः`, `सायणोक्त-विनियोगः`, `त्रिभुवनः - विनियोगः`, etc.) at the top of the unit, **above** `विश्वास-प्रस्तुतिः` (or above an included `js_include`).
2. `<details open><summary>विश्वास-प्रस्तुतिः...</summary>` (or a `js_include` of `vishvAsa-prastutiH/` with `title="विश्वास-प्रस्तुतिः"` — **exception:** if included inside another `vishvAsa-prastutiH` file/block, omit `title` using `includetitle="false"` and no `title` attribute).
3. **By default, wrap non-`विश्वास-प्रस्तुतिः` post-presentation blocks into `<details><summary>सर्वाष् टीकाः</summary>` — especially when there are multiple such blocks** (or use `<div class="js_include collapsed" title="सर्वाष् टीकाः" ...>` when included from `sarvASh_TIkAH/`), ordering the inner blocks as:
   1. Optional translation blocks (e.g. `<details><summary>Houben</summary>`, `<details><summary>त्रिभुवनः</summary>`) placed **above** `<details><summary>मूलम्</summary>` (and below `विश्वास-प्रस्तुतिः`).
   2. `<details><summary>मूलम्</summary>` (plus optional `पद-पाठः` / `पद-पाठः (यान्त्रिकः)`).
   3. Sanskrit commentary blocks (`<details><summary>भट्टभास्कर-टीका</summary>`, `<details><summary>सायण-टीका</summary>`, `<details><summary>टीका</summary>`, etc.) placed **below** `<details><summary>मूलम्</summary>`.

Section-intro blocks (`विस्तारः (द्रष्टुं नोद्यम्)`), explicitly-`open` `विश्वास-टिप्पनी`, and trailing summaries (`विनियोगसङ्ग्रहः`) sit outside individual unit clusters (and stay unwrapped).

#### No bare non-quoted non-Sanskrit paragraphs outside `00/` or pure non-Sanskrit intro/appendix parts

- Every non-quoted Tamil/vernacular/English paragraph (explanation, translation, rubric, or editorial note such as `(See pg ...)`) outside `00/` frontmatter/TOC/errata folders or pure non-Sanskrit introductory parts must be wrapped in a `<details><summary>...</summary>...</details>` block.
- Summary titles: e.g. `तमिऴ्`, `द्राविडम्`, `<AuthorName>`, or `विश्वास-टिप्पनी`.
- Absorb any immediately preceding non-Sanskrit `#` heading into the block and bold it there (`details.transformer.bold_detail_headings` / `section_helper.headings_to_bold`).
- Leave bare outside `<details>` **only**: (a) files inside `00/` folders or pure non-Sanskrit introductory files/parts, (b) Markdown blockquotes (`> ...`), and (c) canonical Sanskrit prose/mantras/headings.
- Wrap bare non-Sanskrit paragraphs via `details.maker.paragraphs_to_details` / `pattern_to_details` (never ad-hoc `<details>` regexes).

### Placement of translations and commentaries

- Unless specified otherwise, insert each translated segment directly above its corresponding `<details><summary>मूलम्</summary>` block (and below `विश्वास-प्रस्तुतिः`), preserving the original Sanskrit text verbatim.
- Commentaries are inserted after `मूलम्`.

### Wrapping clusters (`सर्वा अवतारिकाः` / `सर्वाष् टीकाः`)

Applies across **all** commentary-bearing texts (Śāstric, Smṛti, Vedānta, Gītā, Kāvya, Vedic — not Veda-specific):

- **Default wrapping rule:**
  - By default, wrap non-`विश्वास-प्रस्तुतिः` blocks in a cluster into `<details><summary>सर्वाष् टीकाः</summary>` — especially whenever there are multiple post-`विश्वास-प्रस्तुतिः` blocks (e.g. translation + `मूलम्` + `*-टीका`, or multiple commentaries/translations) — and wrap pre-`विश्वास-प्रस्तुतिः` avatārikā/viniyoga/bhūmikā blocks into `<details><summary>सर्वा अवतारिकाः</summary>`.
- Use `md_curation.content_processor.commentary.helper.wrap_commentaries_in_details(..., block_name="सर्वाष् टीकाः", exclude=(r"विश्वास-प्रस्तुति", r"^विनियोगसङ्ग्रहः$"), avatarika_block_name="सर्वा अवतारिकाः", skip_js_includes=True, exclude_open_patterns=(r"^विश्वास-टिप्पनी",))` (or `helper.wrap_vedic_details`, which is a preset alias with those exact defaults). It:
  - treats balanced `js_include` divs as atomic boundaries,
  - splits contiguous commentary vs. avatārikā runs (`DEFAULT_AVATARIKA_PATTERNS`: `अवतारिका`, `विनियोग(?!सङ्ग्रह|संग्रह)`, `प्रस्तावः`, `भूमिका`, `^विषयः$`, `^त्रिभुवनः - Note$`) between `विश्वास-प्रस्तुतिः` blocks,
  - routes leading-compatible blocks (`मूलम् (संयुक्तम्)`, `संयुक्त-मूलम्`, `विस्तारः`, `विश्वास-टिप्पनी*`) and file-top bhūmikās to `सर्वा अवतारिकाः` when pre-VP / paired with avatārikā, and post-VP translations/`मूलम्`/commentaries to `सर्वाष् टीकाः`,
  - leaves `विश्वास-प्रस्तुतिः*`, `विनियोगसङ्ग्रहः`, explicitly-`open` `विश्वास-टिप्पनी`, and VP-containing container blocks unwrapped.
- **Include titles & never wrapping single-layer `static/` files:**
  - Always include `sarvASh_TIkAH/` files with `title="सर्वाष् टीकाः"` (typically `class="js_include collapsed"`) and `vishvAsa-prastutiH/` files with `title="विश्वास-प्रस्तुतिः"` — **exception:** when a `vishvAsa-prastutiH/` file is included inside another `vishvAsa-prastutiH` file, let there be no title (use `includetitle="false"` and omit `title`).
  - **Never wrap single-layer `static/.../sarvASh_TIkAH/` or `static/.../vishvAsa-prastutiH/` files** internally — host pages already wrap them via `title="सर्वाष् टीकाः"` / `title="विश्वास-प्रस्तुतिः"`.
  - Wrap only VP-bearing files (`sarva-prastutiH/` and standalone core-text files), then refresh transitive prefills (see the `website` skill).
- **Nested-`<details>` hazard:**
  - Once commentaries/translations/`मूलम्`/padapāṭha live inside `<details><summary>सर्वाष् टीकाः</summary>` (or `सर्वा अवतारिकाः`), shallow `<details[^>]*>...</details>` regexes swallow inner child blocks.
  - Parse and transform hierarchically using `details.common.parse_top_level_details`, `details.common.transform_top_level_details`, or `details.transformer.transform_detail_tags_with_soup` (never custom `<details>` regexes — see the `md-processing` skill).

### Block naming

#### Commentaries & translations: author name as prefix

- Always put the author / commentator / translator name as the **prefix** in commentary and translation block summary titles — never omit the author name or bury it in trailing parentheses.
- Use `<AuthorName>`, `<AuthorName> - <WorkName>`, `<AuthorName> - <WorkName> (<Lang/Layer>)`, `<AuthorName> - प्रतिपदार्थः`, `<AuthorName> - प्रवेशम्`, `<AuthorName> - अवतारिका`, or `<AuthorName> - टीका`.
- Good: `तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ् - आऱायिरप्पडि (६०००)`, `नम्पिळ्ळै-वडक्कुत्तिरुवीदिप्पिळ्ळै - ईडु (३६०००)`, `Rangaswami - ईडु (en)`, `उत्तमूर् वीरराघवाचार्यः - प्रतिपदार्थः`.
- **Never**: `आऱायिरप्पडि (तिरुक्कुरुगैप्पिराऩ् पिळ्ळाऩ्)`, `ईडु (Rangaswami en)`, or `प्रतिपदार्थः (UV)`.

#### Unreviewed OCR / machine-generated blocks (`(यान्त्रिक-पाठः)`)

- Whenever a commentary or translation block comes from OCR or machine translation and has not been reviewed by a human, append `(यान्त्रिक-पाठः)` to its `<summary>` title (e.g., `१७५० गोपाल-देशिकः - सारास्वादिनी (यान्त्रिक-पाठः)`, `नीलमेघः (सं) (यान्त्रिक-पाठः)`, `माडभूषण-कृष्णमाचार्यः (क) (यान्त्रिक-पाठः)`, `उत्तमूर्-वीरराघवः (यान्त्रिक-पाठः)`).
- Only omit `(यान्त्रिक-पाठः)` once a human has reviewed/proofread the text (or for cleanly typed digital sources such as `श्रीधरः (त)`).
- **Grouping translations (`अनुवादाः`) and multi-part commentaries:**
  - When multiple translation layers exist (e.g. verse/prose translations in Sanskrit, English, Kannada, Hindi such as `सहस्रगीतिः (सं)`, `Hart`, `गरणि-गद्यानुवादः`), wrap them together in `<details><summary>अनुवादाः</summary>` placed above `<details><summary>मूलम्</summary>` inside `सर्वाष् टीकाः`.
  - When a single commentator has multiple sub-blocks (e.g. `प्रतिपदार्थः` + `विस्तारः` / `व्याख्यानम्`, or multi-language layers of the same commentary), wrap them inside a single `<details><summary><AuthorName></summary>` (or `<AuthorName> - <WorkName>`) wrapper.
- **Verse / unit IDs on `विश्वास-प्रस्तुतिः` for selective inclusion:** In verse/sūtra/mantra series (and whenever `विश्वास-प्रस्तुतिः` blocks should be individually addressable from other pages), suffix `<summary>विश्वास-प्रस्तुतिः</summary>` with `- <VERSE_ID>` and optional short opening words via `commentary.helper.add_verse_ids_to_prastuti` — e.g.:

```markdown
<details open><summary>विश्वास-प्रस्तुतिः - ५.१ श्रुत्वैतान्</summary>

श्रुत्वैतान् ऋषयो धर्मान्  
स्नातकस्य यथोदितान् ।  
इदम् ऊचुर् महात्मानम्  
अनल-प्रभवं भृगुम्  ॥ ५.१ ॥
</details>
```

That allows another file to selectively embed individual verses via `<div class="js_include" ... detailsPattern="^विश्वास-प्रस्तुतिः - ५\.१(?:\s|$).*">` without splitting per-verse host files. Note that `wrap_commentaries_in_details` / `wrap_vedic_details` (`vp_pattern=r"विश्वास-प्रस्तुति"`) preserve suffixed headers as `विश्वास-प्रस्तुतिः` boundaries.

### Commentary Splitting
- Core Text splitting was explained in the `text_to_blocks` skill.
- **Distributing multi-sentence commentary across fine `मूलम्` blocks:** When commentary blocks span multiple `मूलम्` blocks, split commentary sentences quote-safely (respecting quotes and parentheses so quoted verses/mantras with internal `।`/`॥` are not broken) and align them monotonically to the `मूलम्` blocks using pratīka matching (`... इति`, quoted phrases, and normalized Devanagari stems).

#### Viniyoga and AvatArikA separation

##### Pre-block and lead-ins

- Source prose before the first quote (introduction, often ending in a lead-in) becomes a commentary-only block (with suffix "अवतारिका" or "विनियोगः" as the case may be) placed before the first group, directly under the section heading.

##### Viniyoga separation

- In Vedic commentaries and translations (Bhaṭṭa Bhāskara, Sāyaṇa, Tribhuvana, etc.), separate leading ritual application (viniyoga) statements and genuine ritual/rubric footnotes (`*(Mantra ...)*`, `*(Kaṇḍikā ...)*`, etc., describing sacrificial use or prayer purpose) into one of these blocks:
  - `<details><summary>भास्करोक्त-विनियोगः</summary>`
  - `<details><summary>सायणोक्त-विनियोगः</summary>`
  - `<details><summary><Translator> - विनियोगः</summary>` (e.g. `<details><summary>त्रिभुवनः - विनियोगः</summary>`)
- Place them together **above** the corresponding `विश्वास-प्रस्तुतिः` block (or above a `js_include`), stripping the `[P...]` viniyoga marker from the translation block.

##### Never in yajur-veda `sarvASh_TIkAH` files

- No `*विनियोगः` block may ever be placed in a yajur-veda `sarvASh_TIkAH/` file (viniyoga is ritual/host-specific, whereas `sarvASh_TIkAH/` holds only mantra-intrinsic translations and commentaries).
- Place `*विनियोगः` blocks only in `sarva-prastutiH/` files (either in the host file above the `js_include` or in a shared ritual `sarva-prastutiH/` file; see the `vedic` skill).

##### Viniyoga vs. Avatārikā vs. pure chandas, and kalpa continuations

- Extract genuine ritual application statements, along with any immediately continuing explanatory *kalpa* gloss sentences (e.g. `तदिति स्कन्नमाज्यमुच्यते। ...`), into `*विनियोगः`.
- Markers of such statements: `विनियोगः`, `कल्पः`, `जपति`, `जुहोति`, `उपतिष्ठते`, `आदत्ते`, `अभ्यादधाति`, `विनियुज्यते`, explicit ritual/ section/ brick-placement intro such as `हृदयेष्टका` / `षोडशेष्टका` even when followed by a meter note like `अथ सप्तहोतुः हृदयेष्टका आन्तादनुवाकस्य - इन्द्र इति द्विपदा त्रिष्टुप् ॥`.
- Contextual/thematic/stuti lead-ins state the topic, deity, or praise context before `... इति ॥` / `-` without prescribing ritual action.
  - Examples: `एवमिन्द्रस्यात्मनाऽविभागेन दशहोता स्तुतः, इदानीं इन्द्राभेदेनापि स्तूयते - अन्तः प्रविष्ट इति ॥`, `... स्तौति`, `... स्तूयन्ते`, `इदानीम् ... आह`, `तदेवाह`.
  - Do **not** collapse them into `*-टीका`, nor mislabel them as `*विनियोगः`.
  - Mark them as `<details><summary><Author> - अवतारिका</summary>` (e.g. `<details><summary>भट्टभास्करः - अवतारिका</summary>`), placed above `विश्वास-प्रस्तुतिः` (or above the `js_include` when host-flow-specific).

##### Translator/editorial notes (`त्रिभुवनः - अवतारिका` vs. `त्रिभुवनः - विनियोगः`)

- Editorial, text-critical, edition-variant, concordance, and Prapāṭhaka/Anuvāka/Kaṇḍikā numbering notes, as well as pure narrative/anecdote introductions without ritual prescription, belong in `<details><summary><Translator> - अवतारिका</summary>` (e.g. `<details><summary>त्रिभुवनः - अवतारिका</summary>`), **not** `- विनियोगः`.
- Examples of such notes:
  - `Sāyaṇa considers this Prapathaka as the third Anuvaka of the VIII Prapathaka. Regular number of the kaṇḍikās have not been given...`, `Hume does not give the Prayer-Mantra.`, `Prapathaka V according to Commentator Bhaṭṭa Bhāskara...`, `*(Mantras)* Identical with the First Anuvaka except for certain changes of tense.`
  - `*(Mantras)* Peace chanted once more in the Ānandāśrama edition.`, `A Yajus Mantra.`
- If a single note combines editorial/numbering info with a genuine ritual rubric, split them into `<Translator> - अवतारिका` and `<Translator> - विनियोगः` above `विश्वास-प्रस्तुतिः`.
- Closing śānti repetitions belong in `<Translator> - शान्तिपाठः (समाप्तिः)`.

##### Pure meter/chandas-only notes: single-ṛk vs. multi-ṛk / group-level

- Pure chandas notes that describe only **that single ṛk/mantra** (`त्रिपदा त्रिष्टुप् ॥`, `गायत्री ॥`, `प्रथमा षट्पदा जगती ।`, etc.) stay inside that mantra's `*-टीका`.
- Chandas or group lead-ins that talk about **multiple ṛks/mantras or a whole section/sūkta** do **not** belong inside a single mantra's `*-टीका` (nor inside any `sarvASh_TIkAH/` file).
  - Examples: `वेदेत्यादयः तिस्रस्त्रिष्टुभः ॥`, `यो देवेभ्य इत्याद्ये अनुष्टुभौ ॥ अधुना स एव आदित्वो वर्ण्यते ।`, `अतः परं तिस्रो गायत्र्यः - आ यस्मिन्निति ॥`, `सर्वास्त्रिष्टुभः, विशेषो वक्ष्यते ।`.
- Extract them into `<details><summary><Author> - अवतारिका</summary>` placed above `विश्वास-प्रस्तुतिः`.
- In the host file, put it right above the `js_include` of the first mantra of that group when individual ṛks are included from `sarvASh_TIkAH/`.

#### Trailing summaries
Keep trailing verse summaries in `<details><summary>विनियोगसङ्ग्रहः</summary>`.

#### Footnotes & endnotes inside `<details>` blocks
**`footnote_helper.define_footnotes_near_use` is preferred** (`from md_curation.content_processor.footnote import helper as footnote_helper`; Rust core `md_curation/src/content_processor/footnote/helper.rs`):

- Keep standard Markdown footnote syntax (`[^id]` references and `[^id]: ...` definitions) inside the owning `<details><summary>...</summary>...</details>` block (or section/anuvāka intro `<details>` block) and run `define_footnotes_near_use(..., preserve_ids=True)` so each `[^id]: ...` definition sits immediately below the paragraph referencing it.
- Do **not** strip `^` from `[^id]` to `[id]`, and **never undo existing `define_footnotes_near_use` placement** when transforming, splitting, or extracting `*- अवतारिका` blocks (do not move unrelated `[^id]: ...` definitions to the bottom of the block or duplicate numeric variants).
- When extracting a sub-slice (such as a leading/trailing `*- अवतारिका`), move only footnote definitions referenced exclusively inside that extracted slice and bind them near use inside the extracted block (`define_footnotes_near_use(..., preserve_ids=True)`).
- Longer notes may be placed in an adjacent `<details><summary><TranslatorName/ CommentatorName> - Note</summary>` block.

### Include directives

Applies to `js_include` targets (`vishvAsa-prastutiH` / `sarvASh_TIkAH` / shared `sarva-prastutiH`).

#### Required `title` attributes

- Include `vishvAsa-prastutiH/` files within `sarva-prastutiH/` files with `title="विश्वास-प्रस्तुतिः"` or `title="विश्वास-प्रस्तुतिः - <ID>"` **only**.
- That means: no opening words/incipit, no `includetitle="true"`, no top-level `includetitle="false"`.
- **Exceptions:** nested inside another `vishvAsa-prastutiH` file/block or quoted `quote="1"` inside a `<details>` note; there `includetitle="false"` with no `title` attribute is used.
- Include `sarvASh_TIkAH/` files with `title="सर्वाष् टीकाः"` (typically `class="js_include collapsed"`).
- Include combined `sarva-prastutiH/` files (which already contain both inner `<details>` blocks) with `includetitle="false"`.
- Bulk-normalize existing trees via `md_curation.content_processor.include.fix_include_titles(..., enforce_sarva_vp_title_id_only=True)` (with `propagate_transitive=True` when propagating prefills upward).
- Explicitly audit any remaining violations via `include.audit_vp_include_titles(...)`.

#### Selective verse inclusion from `sarva-prastutiH/` / `vishvAsa-prastutiH/`

- Applies when referencing specific verses from a chapter/prakaraṇa file whose `विश्वास-प्रस्तुतिः` blocks carry `- <VERSE_ID>` suffixes (`विश्वास-प्रस्तुतिः - ५.१ श्रुत्वैतान्` or `विश्वास-प्रस्तुतिः - ७० तद् अप्य् (13/23 व्यत्यस्त-स्वराः)`).
- Use regex to match **only the stable unique prefix** (verse/ordinal ID or invariant base words + `.*`), instead of escaping volatile tags like `(13/23 व्यत्यस्त-स्वराः)` or `(यन्त्र-स्वरः)` that break when future svara fixes change or remove the suffix.
- Examples: `detailsPattern="^विश्वास-प्रस्तुतिः - ५\.१(?:\s|$).*"` or `detailsPattern="^विश्वास-प्रस्तुतिः - ७०(?:\s|$).*"` / `detailsPattern="विश्वास-प्रस्तुतिः - ७० तद् अप्य्.*"`.
- Set `includeTitle="false"` when embedded inline (see the `website` skill).
- Patterns are compiled by browser JS via `new RegExp(pattern, "us")` (`handleIncludes.js`).
  - **Never** use Python `re.escape()` identity escapes like `\-` or `\ ` (which throw `SyntaxError: Invalid escape` in JS `/u` mode).
  - **Never** use ASCII-only `\b` next to Devanagari characters (use `(?:\s|$)` instead).
- Prefer `doc_curation_projects.veda.suutra_includer.make_details_pattern`.

#### Content of the included `sarvASh_TIkAH` / shared `sarva-prastutiH` file

- When a mantra or passage is included via `js_include` from such a file:
  - Place its intrinsic translation (e.g. `<details><summary>त्रिभुवनः</summary>`) and any missing commentary directly inside that included file, alongside existing translations above `मूलम्` and commentaries below `मूलम्`.
  - Strip host-specific numbering (`1\. `, `2\. `) and host-context viniyoga footnotes.
  - Run `transformer.prefill_includes` / `surgical_prefill_transitive` (see the `website` skill).
- Never place duplicate inline translation/commentary blocks adjacent to the `js_include` in host files, and never place any `*विनियोगः` block inside a yajur-veda `sarvASh_TIkAH/` file.
- Only host-context additions stay in the host file: such as a `*विनियोगः` / `त्रिभुवनः - विनियोगः` / `*- अवतारिका` block in a `sarva-prastutiH/` host above the include, or an appended ritual utterance like `Om Peace, Peace, Peace.`

### Headings

- **Intra-detail headings must be bold lines (`**...**`), never `#` headings:** Never keep `#`/`##`/`###` Markdown headings inside `<details>` blocks (they pollute the page TOC and break collapsible layout); convert any `#..######` headings inside `<details>` blocks to **bold lines** (`**...**`).
- **Source headings outside `<details>`:**
  - A source heading opening a commentary block is hoisted to a real `###` heading immediately before the group's `विश्वास-प्रस्तुतिः` (one blank line before, none between); a heading after prose has begun stays bold inside the block (`**name॥**` plus hard break).
  - A source heading already mirrored by the host's own `##` is dropped (its label may still be hoisted as `###`). No commentary block may start or end with a bold heading.
- **Never rstrip** source prose lines: trailing double spaces are hard breaks, one clause per line.

#### Web/Pandoc scraped commentaries (e.g. `divyaprabandham.koyil.org` / `तोताद्रि-सारथिः`)

- Unwrap site-internal cross-reference links (`[text](https?://...koyil.org/...)` → `text`, stripping decorative banner images).
- Convert `<pre class="wp-block-preformatted">` wrappers to `<p>`.
- Remove Pandoc's 72-column soft-wrap ("fake") newlines inside prose paragraphs and bullet continuations.
  - Pass `--wrap=none` to Pandoc.
  - Join soft line wraps while preserving intentional `  \n` line breaks, `\n\n` paragraph breaks, list items, blockquotes, and bold heading lines.

## Build technique (no retyping, ever)
- Work from the source file plus a saved copy of the pre-change host page (back it up before overwriting); once installed, the page is already re-cut and the script is not re-runnable.
- Use a build script: slice the source by **line ranges**; split host blocks with `split_seq(text, markers)` where each marker is asserted unique (`text.count(marker) == 1`).
- If a split point is hidden by sandhi, restore the sandhi **only in the `मूलम्` being split**, never globally.

## Specialist model (only when specifically requested)

When explicitly asked to run `/commentary_translation` with the fine-tuned `Qwen3-14B` Sanskrit interleaver LoRA (`doc_curation/data/models/qwen3-14b-sanskrit-lora/`, Kaggle: `vishvasvasuki/qwen3-14b-sanskrit-proofreader-lora`; remote mechanics: `remote-execution`), use `ProofreaderBackend` and `interleave_helper` — both operate strictly by **0-based JSON indices ("no retyping, ever")**:

### 1. Plain translation streams (`doc_curation.llm.translation_matcher`)

- Pass `backend=ProofreaderBackend(base_url="https://<tunnel>/v1")` and `translation_title="<AuthorName>"` to `translation_matcher.insert_translation_details(...)`.
- `backend.generate_content` pre-indexes `TRANSLATION WORDS:` with unambiguous `[0]..[W-1]` word tags + `BILINGUAL ANCHOR PRIOR` cues.
- It post-guards replies with `refine_translation_mapping`: repairing `2×` whitespace-split index offsets, snapping `±1` boundaries to sentence/dash starts, and enforcing `skip` consistency.
- It falls back to `local_translation_generate_fn` on invalid partitions.

### 2. Multi-role commentaries & Vedic translations (`interleave_source_into_markdown` with `ProofreaderBackend`)

Pass `backend=ProofreaderBackend(...)` to enrich prompts with sandhi-resolved `{cue: CORE k via '...', role=...}` hints + `UPCOMING CORES` lookahead and post-guard LLM JSON replies with `refine_interleave_plan`:

```python
from doc_curation.llm.proofreader import ProofreaderBackend, interleave_source_into_markdown

backend = ProofreaderBackend(base_url="https://<tunnel>/v1")
res = interleave_source_into_markdown(
    host_md,
    source_commentary_text,
    author_label="भट्टभास्करः",
    is_sarvash_tikah=is_sarvash_tikah,
    backend=backend,
)
assert res["verification"]["ok"], res["verification"]
updated_md = res["markdown"]
withheld_viniyogas = res["withheld_viniyogas"]
```

## Verification checklist
1. **Coverage**: every source content line appears verbatim in the page after stripping `>`, surrounding quotes, and heading markers → expect `missing: []`.
2. `<details>` count == `</details>` count.
3. Summary census matches intent; every `विश्वास-प्रस्तुतिः` block `open`.
4. Host sections not being edited are byte-identical before/after.
5. No stray sentinel text (e.g. `None`).
6. Structural lint: block order within each group; no empty blocks; no commentary block starts or ends with a `**…॥**` heading; verse markers all still present, each once.
7. **Random semantic spot-check & redo (mandatory whenever alignment tools are used):**
  - Programmatic coverage/tag assertions catch dropped text, not semantic boundary drift.
  - Always sample several random clusters across the page (early, middle, late, short/skip-adjacent cores, and section-boundary `> *Note:*` blocks) to verify that each translation/commentary slice truly explains its paired `मूलम्` block and carries the right role (`*विनियोगः` vs `*- अवतारिका` vs `*-टीका`, single-ṛk vs multi-ṛk *chandas*);
  - re-slice or redo any misaligned blocks directly.
  - If this needs a paid LLM (see `Pending paid-LLM work` above), defer it explicitly in the file/`_index.md` `TODO: Pending details` block instead of claiming it done.

## Final report
Report which step you ran and what changed.
Also report any `TODO: Pending details` blocks left for deferred paid-LLM work.
