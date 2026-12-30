---
name: vedic
description: Consolidates, structures, and maintains Vedic mantra corpora across śākhās (Śākala, AV, VS-M, VS-K, TS, TB, TK, KS, MS) — Vedic cross-śākhā dedup pipelines, yajuH/sarva-prastutiH conventions, split-hemistich viniyoga granularity, and corpus/accent coordination. Use when editing, using or linking Vedic mantra files (`~/gitland/vishvAsa/vedAH*`), running Vedic dedup pipelines across recensions, or organizing Vedic static vs. host trees.
---

Manage Vedic mantra corpora across `~/gitland/vishvAsa/vedAH*` (`vedAH_Rk`, `vedAH_yajuH`, `vedAH`, `vedAH_sAma`) and host inclusions (venv: `~/gitland/python_venv`).

## Cross-śākhā Vedic reuse & deduplication

For the general two-part static layout (`vishvAsa-prastutiH/` + `sarvASh_TIkAH/`), pāṭha normalization, exact-vs-variant sharing rules, `js_include` `title` attributes, and `सर्वा अवतारिकाः` / `सर्वाष् टीकाः` wrapping, see the `commentary-translation` skill. Vedic-specific pipelines and rules follow.

### Pipelines & corpus registry

- Consolidate parallel mantras across Vedic śākhās (`Śākala`/`AV`/`VS-M`/`VS-K`/`TS`/`TB`/`TK`, and `KS`/`MS`) via Rust modules & `doc-curation veda` subcommands:
  - `doc_curation::sanskrit::veda::dedup` (`doc_curation/data/cross_veda_targets.toml`; `doc-curation veda cascade-stage` / `sb-dedup`);
  - `doc_curation::sanskrit::veda::vaajasaneyi_dedup` (`doc-curation veda vsk-vsm-dedup` / `vsk-vsm-validate`);
  - `doc_curation::sanskrit::veda::paippalada` (`doc-curation veda paippalada-dedup`);
  - `doc_curation::sanskrit::veda::ks_ms` (`doc-curation veda ks-ms-validate`).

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
- `doc_curation::sanskrit::veda::dedup::static_fixer::inline_single_caller_veda_static` (CLI: `doc-curation veda inline-single-caller`) inlines `1`-caller and prunes `0`-caller files across `vishvAsa/*/{content,static}`.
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
- Verify `VedicCorpusCounter` (`doc_curation::sanskrit::accent::provenance`, see the `accenting` skill) excludes foreign `मूलम् - <OtherŚākhā>` blocks when ingesting shared hosts.

## Sibling skills (canonical homes of shared rules)

- **Vedic accents (`accenting` skill):** US accent notation (`विश्वास-प्रस्तुतिः`) vs source notation (`मूलम्`), `[[OLD|NEW]]` svara suggestions, `पद-पाठः (यान्त्रिकः...)` provenance, `validator`/`reconciler`/`auditor` (`doc-curation accent audit`), and never embedding `sarvASh_TIkAH/` inside `vishvAsa-prastutiH/`.
  - See `grammar` skill §6 for padasvara/prakṛti-svara lookups.
- **Commentaries, translations & wrappers (`commentary-translation` skill):** alignment of `*विनियोगः`, `*- अवतारिका`, `विश्वास-प्रस्तुतिः`, translations, `मूलम्`, `*-टीका`; `सर्वाष् टीकाः` / `सर्वा अवतारिकाः` wrapping; `js_include` `title` rules (`audit_vp_include_titles`).
- **Markdown structure & bulk transforms (`md-processing` skill):** `js_include` divs as atomic boundaries, `<details>` invariants, and `include.*` / `MdFile` APIs.
- **Sense-unit block creation/splitting (`text-to-blocks` skill):** paired `विश्वास-प्रस्तुतिः` / `मूलम्` clusters.
- **Includes, prefills & selective patterns (`website` and `commentary-translation` skills):** URL path resolution, `surgical_prefill_transitive` refreshes, and `suutra_includer.make_details_pattern` regex rules.
