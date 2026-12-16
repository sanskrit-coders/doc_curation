---
name: vedic
description: Consolidates, structures, and maintains Vedic mantra corpora across śākhās (Śākala, AV, VS-M, VS-K, TS, TB, TK, KS, MS) — Vedic cross-śākhā dedup pipelines, yajuH/sarva-prastutiH conventions, split-hemistich viniyoga granularity, and corpus/accent coordination. Use when editing, using or linking Vedic mantra files (`~/gitland/vishvAsa/vedAH*`), running Vedic dedup pipelines across recensions, or organizing Vedic static vs. host trees.
---

Manage Vedic mantra corpora across `~/gitland/vishvAsa/vedAH*` (`vedAH_Rk`, `vedAH_yajuH`, `vedAH`, `vedAH_sAma`) and host inclusions (venv: `~/gitland/python_venv`).

## Cross-śākhā Vedic reuse & deduplication

For the general two-part static layout (`vishvAsa-prastutiH/` + `sarvASh_TIkAH/`), pāṭha normalization, exact-vs-variant sharing rules, `js_include` `title` attributes, and `सर्वा अवतारिकाः` / `सर्वाष् टीकाः` wrapping, see the `commentary-translation` skill. Vedic-specific pipelines and rules follow.

### Pipelines & corpus registry

- Consolidate parallel mantras across Vedic śākhās (`Śākala`/`AV`/`VS-M`/`VS-K`/`TS`/`TB`/`TK`, and `KS`/`MS`) via:
  - `doc_curation_projects.veda.dedup` (`doc_curation_projects/veda/dedup/cross_veda_targets.toml`);
  - `doc_curation_projects.veda.yajuH.vaajasaneyi.dedup`;
  - `doc_curation_projects.veda.yajuH.ks_ms`.

### Comparison significance & accents

- Preserve internal pluta digits (`२`/`३`), `ड`/`ळ` and nasal variants, and US accents (`᳓`/`᳙`) as significant when comparing mantras (`normalize_phonetic` / `is_no_patha_bheda`).
- All shared `vishvAsa-prastutiH/` and combined `yajuH/sarva-prastutiH/` files must use **US accents only** (see the `accenting` skill).

### Combined non-Ṛk `yajuH/sarva-prastutiH/` vs. `Rk/`

- For shared strict non-Ṛk blocks (`>= 2` callers) without a separate `sarvASh_TIkAH/` split, use a combined `{yajuH,brAhmaNam}/sarva-prastutiH/{ch:02d}/{k:02d}_{storage_name}.md` (`includetitle="false"`).
- Never share combined `sarva-prastutiH/` on minor pāṭha variants.
  - Keep `विश्वास-प्रस्तुतिः` separate/local in each host śākhā.
  - Share only `sarvASh_TIkAH/` (`title="सर्वाष् टीकाः"`).

### No single-caller Vedic `static/` files & unit-type suffixes

- Do not keep `<= 1`-caller files under non-sūtra Vedic `static/` trees (`vishvAsa-prastutiH/`, `sarvASh_TIkAH/`, `{yajuH,brAhmaNam}/sarva-prastutiH/`).
- Keep variant or single-caller `विश्वास-प्रस्तुतिः` blocks inline in the host until a 2nd exact caller requires sharing.
- `doc_curation_projects.veda.dedup.static_fixer.inline_single_caller_veda_static` inlines `1`-caller and prunes `0`-caller files across `vishvAsa/*/{content,static}`.
- Any inlined or variant-retained `विश्वास-प्रस्तुतिः` `<summary>` carries a `- ऋक्`, `- यजुः`, or `- ब्राह्मणम्` suffix.
  - Place it immediately before any trailing `(यन्त्र-स्वरः)` or `(N/P व्यत्यस्त-स्वराः)` tag (`block_parser.format_vp_summary_with_kind`).
  - Example: `विश्वास-प्रस्तुतिः - ब्राह्मणम् (1/13 व्यत्यस्त-स्वराः)`.

### Śākhā labels in shared `sarvASh_TIkAH/`

Disambiguate with:

- `<summary>मूलम् - <Śākhā></summary>`: `मूलम् - शाकलम्`, `मूलम् - शौनकम्`, `मूलम् - माध्यन्दिनम्`, `मूलम् - काण्वम्`, `मूलम् - तैत्तिरीयम्`.
- `<summary>पदपाठः - <Śākhā></summary>`: `पदपाठः - शौनकः`, `पदपाठः - काण्वः`, `पदपाठः - दयानन्दादि`, `पदपाठः - तैत्तिरीयः`.
- Śākhā-qualified commentator titles: `<summary>सायण-टीका (काण्वी)</summary>`, `<summary>अधिमन्त्रम् (VC - शौनकम्)</summary>`.

### Host-local `सर्वा अवतारिकाः` & Ṛk hemistich granularity

- Never place `*विनियोगः` blocks inside Yajurveda `sarvASh_TIkAH/` files (`commentary-translation` skill).
- Keep `<details><summary>सर्वा अवतारिकाः</summary>` (`*विनियोगः`, `*अवतारिका`) per śākhā in the host file above `विश्वास-प्रस्तुतिः`/`js_include`.
- Merge split-hemistich Ṛk halves in a host when no liturgical viniyoga divides them (relocating misattached whole-stanza/next-clause viniyogas).
- If a genuine split viniyoga separates the halves, split the shared `static` files and update all host includes across repos.

### Corpus provenance

- After editing shared hosts, refresh transitive `js_include` prefills across `vishvAsa` repos (see the `website` skill).
- Verify `VedicCorpusCounter` (`doc_curation.sanskrit.accent.provenance`, see the `accenting` skill) excludes foreign `मूलम् - <OtherŚākhā>` blocks when ingesting shared hosts.

## Sibling skills (canonical homes of shared rules)

- **Vedic accents (`accenting` skill):**
  - `विश्वास-प्रस्तुतिः` always uses US accents (`accent.to_US_accents` / `to_us_accents_markdown(..., preserve_existing_us=True)`); `मूलम्` keeps the source's own notation.
  - `[[OLD|NEW]]` svara suggestions, `पद-पाठः (यान्त्रिकः...)` provenance (valid corpora, never `*TA*`/`*EK*`), and the `validator` / `reconciler` / `auditor` run after accent or layout edits (`~/gitland/python_venv/bin/python -m doc_curation.sanskrit.accent.auditor <dirs...> --with-reconciler`) are all specified there.
  - See `grammar` skill §6 for padasvara/prakṛti-svara lookups.
  - Never embed `sarvASh_TIkAH/` or `पद-पाठः (यान्त्रिकः)` inside `vishvAsa-prastutiH/` files.
- **Commentaries, translations & wrappers (`commentary-translation` skill):**
  - Alignment of `*विनियोगः`, `*- अवतारिका`, `विश्वास-प्रस्तुतिः`, translations, `मूलम्`, `*-टीका`.
  - Wrapping non-`विश्वास-प्रस्तुतिः` blocks into `सर्वाष् टीकाः` / `सर्वा अवतारिकाः`.
  - `js_include` `title` rules (`title="विश्वास-प्रस्तुतिः"` / `विश्वास-प्रस्तुतिः - <ID>` / `सर्वाष् टीकाः`, the nested/quoted `includetitle="false"` exception, `include.audit_vp_include_titles`) and never wrapping single-layer `static/` files.
- **Markdown structure & bulk transforms (`md-processing` skill):** `js_include` divs are atomic boundaries; preserve `<details>` invariants; run `MdFile` bulk transforms.
- **Sense-unit block creation/splitting (`text_to_blocks` skill):** paired `विश्वास-प्रस्तुतिः` / `मूलम्` clusters, with `मूलम्` verbatim and `विश्वास-प्रस्तुतिः` in US accents.
- **Includes & prefills (`website` skill):**
  - `include.resolve_include_file_path` and `include.surgical_prefill_transitive`.
  - Selective `detailsPattern` regexes via `doc_curation_projects.veda.suutra_includer.make_details_pattern`: omit volatile `(यन्त्र-स्वरः)` / `(N/P व्यत्यस्त-स्वराः)` tags and invalid JS `/u` escapes (see also `commentary-translation`).
