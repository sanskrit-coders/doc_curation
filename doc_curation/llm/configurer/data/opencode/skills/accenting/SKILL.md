---
name: accenting
description: "Applies, converts, checks and repairs Vedic accent marks (US udAtta ᳓ / svarita ᳙, dependent ॒/॑/᳜) with the sanscript Rust crate's accent module (wrapped in Python by indic_transliteration), recording provenance for any accent it invents."
---

Apply and evaluate Vedic accent marks. All accent conversion and detection logic lives in the **`sanscript` Rust crate** (`~/gitland/indic-transliteration/sanscript.rust/src/accent.rs`); Python's `indic_transliteration` (`venv: ~/gitland/python_venv`) exposes a thin PyO3 wrapper over `sanscript::accent` (pivoting non-Devanagari Brahmic schemes through Devanagari):

- **Rust (preferred for new/bulk code):**
  ```rust
  use sanscript::accent::{to_us_accents, add_dependent_accents, UsAccentParams, DependentAccentParams};
  let us = to_us_accents(text, &UsAccentParams::default());
  ```
- **Python wrapper (scripts / CLI):**
  ```python
  from indic_transliteration import sanscript
  from indic_transliteration.sanscript.schemes.brahmic import accent
  ```

`doc_curation::sanskrit::accent` audit/fix logic lives in pure Rust under `doc_curation/src/sanskrit/accent/` (`doc-curation accent ...` CLI).

## Changing accent notation

Match the notation to the block: `विश्वास-प्रस्तुतिः` always uses **US accents** (`᳓` / `᳙`, using uniform `᳙` on independent svaritas such as *abhinihita* `सो᳙ऽकामयत`; use `to_us_accents_markdown(..., preserve_existing_us=True)` when files mix dependent and US marks so conversion is not skipped).

- Use US accents especially in shared `static/.../vishvAsa-prastutiH/` and `yajuH/sarva-prastutiH/` files (`commentary-translation` and `vedic` skills).
- `मूलम्` keeps the source's own notation (classically dependent `॒`/`॑`).

### US accents (᳓ / ᳙)

```python
accent.to_US_accents(text)  # Devanagari assumed
accent.to_US_accents(text, pauses=r"[।॥,;]+")  # recommended when odd/viṣama pādas wrap across newlines without ।
accent.to_US_accents(text, scheme=sanscript.SCHEMES[sanscript.TELUGU])  # other scripts
```

Converts traditional/dependent notation (`॒`/`॑`, or `᳚`/`᳛`) into independent udAtta (᳓) / svarita (᳙) marks; `+++(...)+++` annotations are skipped. By default `pauses=r"[।॥\n,;]+"` treats every newline as a pause;

- pass `pauses=r"[।॥,;]+"` when pādas wrap without a daṇḍa so line-start syllables do not acquire spurious phrase-initial udāttas.
- Note also one inherent notation ambiguity: an independent svarita (`᳙`) immediately following an udātta syllable (`परमे᳓ व्यो᳙मन्न्`) collapses to dependent `॑` (`पर॒मे व्यो॑मन्न्`), so `to_US_accents` drops `᳙` there even when the classical source intends `᳙`.
- The input must already carry dependent accents — unaccented (or already US-accented) text is returned unchanged. `scheme` takes a **scheme object** (`sanscript.SCHEMES[...]`), not an identifier like `sanscript.DEVANAGARI`.

### Dependent accents (॒ / ॑ / ᳜)

```python
accent.add_dependent_accents(text, UDATTA_NEW="", DEP_SVARITA="॑")
```

The inverse of `to_US_accents`: an anudAtta rising to a following accent gets a sannatara (॒), one falling from a preceding udAtta becomes a dependent svarita, and independent svaritas (᳙) are left alone. By default it leaves the udAtta alone as well.

With `UDATTA_NEW=""` and `DEP_SVARITA="॑"` it round-trips classical Yajurveda print:

```python
classical == accent.add_dependent_accents(accent.to_US_accents(classical), UDATTA_NEW="", DEP_SVARITA="॑")
```

- Always generate classical dependent notation programmatically via `add_dependent_accents` — never hand-place `॒`/`॑` or attach a svara mark after a halanta/virāma (`म्॑`, `न्॑`, `म्॒` are invalid; marks attach to the preceding vowel syllable: `प॒वित्र॑म्`, `इन्द्र॑म्`, `स॒म्ऽआयु॑क्तम्`).
- Note that `add_dependent_accents` marks only the syllable immediately preceding an udātta (`धन-ईश्व॒रम्`); for isolated classical padapāṭha displays expecting all leading anudāttas marked (`ध॒न॒ऽई॒श्व॒रम्`), mark leading anudātta syllables explicitly before the first udātta.

## Checking and correcting bad accents

### General rule: suggest, don't alter

Do not directly alter svara-s in an accented text (especially in `विश्वास-प्रस्तुतिः`) — make the correction a reviewable inline suggestion in the `[[OLD|NEW]]` format from the `proofreader-hyphenator` skill, on the smallest span that carries the wrong accent, e.g. `[[अग्निमीळे|अ॒ग्निमी॑ळे]]`.

- State the source behind the suggestion (dictionary, corpus, or sūtra) in the same breath.
- Emit `[[OLD|NEW]]` suggestions in `विश्वास-प्रस्तुतिः` only for errors actually present in `विश्वास-प्रस्तुतिः` itself (never from `मूलम्`-only errors when `विश्वास-प्रस्तुतिः` is already right), and only when backed by solid corpus attestations or clear grammatical rules (`*TS*`, `*RV*`, `*TB*`, enclitics, finite verbs, vocatives, āmreḍita) — not uncertain `*MW*` stem guesses.
- Furthermore, when generating or applying `[[OLD|NEW]]` suggestions in `विश्वास-प्रस्तुतिः`:

- **Never skip bold tokens or split combining marks across `**`/`[[...]]`:**
  - Keep markdown `**...**` delimiters outside the suggestion bracket (`**[[ये᳓नावृत᳓ङ्|ये᳓ना᳓वृतङ्]]**`), so bold words in `विश्वास-प्रस्तुतिः` are checked and suggested just like unbolded ones.
  - **Never** close `**` or `[[...]]` between a Devanagari base character and trailing vowel signs, anusvāra, visarga, virāma, or svara marks (`᳓`/`᳙`) — e.g., never `**मा**᳓` or `**[[मा|मा᳓]]**᳓`;
  - keep all combining marks inside (`**[[मा|मा᳓]]**`, checked/repaired by `validator.find_vp_integrity_issues` and `reconciler.normalize_vp_bolding_splits`).
- **Match through external sandhi & endings:** Propagate every solid `पद-पाठः` correction even when saṁhitā fuses it with adjacent padas (`आवृत᳓म् → **आ᳓वृतम्**` inside `**ये᳓नावृत᳓ङ्**` → `**[[ये᳓नावृत᳓ङ्|ये᳓ना᳓वृतङ्]]**`, `त्या᳓गेनैके` → `त्या᳓गेनै᳓के`, `स्वध᳓ये᳓हि` → `स्वध᳓येहि`) or mutates its final (`-म्` → `-ं`/`-न्`/`-ञ्`/`-ङ्`/`-व्ँ`, `-ः` → `-ो`/`-र्`/`-स्`/`-श्`, `-त्` → `-च्`/`-द्`).
- **Align by occurrence, never blind `count=1`:** Repeated words such as *āmreḍita* (`शा᳓न्तिः शा᳓न्तिः शा᳓न्तिः`, `मा᳓ मा`, `म᳓धु म᳓धु`, `अस्मे᳓ अस्मे`) or clause pairs (`अस्मि` in `सो᳓ऽह᳓म् अस्मि` vs `यो᳓ऽह᳓म् अस्मि`, `ते` in `ते᳓ ... ते`) have different expected accents per position; align syllable-by-syllable so the suggestion lands on the exact offending occurrence(s).

#### Respect cross-pada sandhi accents (`पा॰ ८.२.४–६`), even across spaced avagraha (`Word1 ऽWord2`)

- Never flag or strip an accent at the end of a word in `विश्वास-प्रस्तुतिः` when it legitimately arises from *ekādeśa* with the next word: anudātta `-ए`/`-ओ`/`-अ`/`-आ` + udātta `अ᳓-` (elided as `ऽ` — never `पा॰ ८.२.६`, since the initial is not *anudātta*) yields **udātta (`᳓`)** by `पा॰ ८.२.५ एकादेश उदात्तेनोदात्तः`, e.g.
  - `विद्यते` + `अ᳓यनाय` → `विद्यते᳓ ऽयनाय` (never `[[विद्यते᳓|विद्यते]] ऽयनाय`), `वा᳓चस्पते` + `अ᳓च्छिद्रया` → `वा᳓चस्पते᳓ ऽच्छिद्रया`, `ज्या᳓यः` + `अ᳓स्ति` → `ज्या᳓यो᳓ऽस्ति`, `विविच्यन्ते` + `अ᳓थ` → `विविच्यन्ते᳓ ऽथ`.
- Udātta `-ए᳓`/`-ओ᳓` + anudātta `अ-` yields **svarita (`᳙`) or udātta (`᳓`)** by `पा॰ ८.२.६ स्वरितो वाऽनुदात्ते पदादौ` (`यो᳙ऽपां᳓`/`सो᳙ऽग्रीवः᳓`, or `यो᳓ऽस्मा᳓न्`); do not alter either valid choice, and note that *savarṇa-dīrgha* `आ᳓` + anudātta `अ-` obeys `पा॰ ८.२.५` (always `आ᳓`, never `आ᳙`, e.g. `आ᳓ ऽस्मा᳓सु`, `मा᳓ ऽह᳓म्`).
- Udātta `इ᳓`/`उ᳓`/`ऋ᳓` + anudātta vowel (*yaṇ*) yields **svarita (`᳙`)** by `पा॰ ८.२.४ उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य` (`देव्ये᳙तु`, `त्व᳙र्भुम᳓ते`, `ह्ये᳙व᳓`, and across spaced virāma `पाणि᳓ना ह्य् **[[अवम᳓र्शतु|अ᳙वम᳓र्शतु]]**` where vowelless `ह्य्` places the *kṣaipra svarita* on the following anudātta vowel `अ-`).
- When `पद-पाठः (यान्त्रिकः)` updates either member across a sandhi boundary (`वि᳓विच्यन्ते → विविच्यन्ते` + `अथ᳓ → अ᳓थ`), propagate **both** the resulting *ekādeśa* on Word1 and any change on the unelided tail of `ऽWord2` (`[[वि᳓विच्यन्ते|विविच्यन्ते᳓]] [[ऽथा᳓|ऽथा]]`),
  - and prune/re-validate any existing `[[OLD|NEW]]` whose `NEW` disagrees with `पद-पाठः` + `पा॰ ८.२.४–६` (programmatically via `doc_curation::sanskrit::accent::{reconciler,validator}`).

The exceptions below — fake accents, wrong de-novo insertion, splitting errors — may be applied directly.

### De-novo accents (यन्त्र-स्वरः)

Do not accent classical Sanskrit, and do not insert accents of your own where the source has none — only when explicitly asked. When you do, both of these are mandatory:

1. append `(यन्त्र-स्वरः)` to the `open`-ed details block name, i.e. `<details open><summary>विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)</summary>`;
2. add a `पद-पाठः (यान्त्रिकः)` block directly below the `मूलम्` and **above** Sanskrit commentaries (`*-टीका`), as specified in the next two subsections.

#### Contents of the `पद-पाठः (यान्त्रिकः)` block

1. One list item per pada, in US accents (`᳓` / `᳙`), giving its accented form.
2. Add concise source abbreviation(s) with exact and across-all-cases corpus occurrence counts.
   - Examples: `*TS*-2/14, *RV*-0/5, *TB*-3`, `*TK*-M/N`, `*AV*-M/N`, `*SB-M*-M/N`, `*SB-K*-M/N`, `*VS-M*-M/N`, `*VS-K*-M/N`, `*KS*-M/N`, `*MS*-M/N`, plus legacy `*ŚB*` and `*VS*` aliases for Mādhyandina.
   - Counts are produced via `doc_curation::sanskrit::accent::provenance::annotate_padapatha_markdown_counts`.
   - For accented declinable nominals (`सुबन्त`s), show `*CORPUS*-M/N` where `M` is the exact inflected pada count and `N` is the count across all `सुप्` case forms of that stem with consistent lexical svara, whenever `N > M`.
   - That includes `*CORPUS*-0/N` when only other cases occur in that corpus.
   - Surface the major corpora `*TS*, *RV*, *TB*, *AV*, *SB-M*, *SB-K*, *VS-M*, *VS-K*` whenever `N > 0`.
   - Show a single `*CORPUS*-M` when `N == M`, and for indeclinables, finite `तिङन्त` verbs, enclitics, and vocatives.
   - **Never** leave a `*CORPUS*` tag without `-M` or `-M/N` (`N >= 1`), and **never** emit bare `*-0` or `*-M/0`.
   - Dictionary tags `*MW*`, `*Macdonell*`, `*Lanman*` omit counts.
3. **Never** use `*TA*` (Taittirīya Āraṇyaka) or `*EK*` (Ekāgnikāṇḍa) as sources for `पद-पाठः (यान्त्रिकः)`; their traditional svara-s are dubious.
   - Permitted: `*SB-M*` (Mādhyandina Śatapatha), `*SB-K*` (Kāṇva Śatapatha), `*VS-M*` (Mādhyandina Vājasaneya Saṁhitā), `*VS-K*` (Kāṇva Vājasaneya Saṁhitā), and legacy `*ŚB*`/`*VS*`.
4. **Never** rubber-stamp unattested words as bare `(मूल-पाठः)`, `(मूल-पाठः (अनाम्नातम्))`, `(आरण्यक-पाठः (अनाम्नातम्))`, bare no-parens bullets (outside compacted blocks), bare `समासस्वरः` / `- समासः`, or bare lexicon-only tags like `(*MW*)` without a grammatical derivation.
   - A dictionary tag (`*MW*`, `*Whitney*`, `*Lanman*`) only records attestation — it is **not** a derivation (`व्युत्पत्तिः`) and must never substitute for the governing svara rule (`auditor`'s `lexicon_only_no_derivation`).
   - Always cite the governing Pāṇinian/Uṇādi/Phiṭ rule (e.g. `पादादावामन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८` for pāda-initial sambodhana like `वा᳓सात्यौ`, `पा॰ ६.२.१`/`६.२.२`, or `कृत्`/`तद्धित` sūtras) alongside `*MW*` / commentator notes.
   - Always derive the accent by Pāṇinian vyākaraṇa (`पा॰`, `उणादि॰`, `फि॰`) + cross-corpus counts + lexica/commentaries (`doc-curation accent recover-mula`; guarded permanently by `auditor`'s `bare_mula_provenance`).
   - Under `पा॰ ६.२.१` (`बहुव्रीहौ प्रकृत्या पूर्वपदम्`) or `पा॰ ६.२.२`, always verify and cite the **pūrvapada's** attested prakṛti-svara (correcting `मूलम्` via `OLD → **NEW**` on mismatch, e.g. `विभ्रा᳓ष्टि-वसनः → **वि᳓भ्राष्टि-वसनः**` from `वि᳓भ्राष्टि` `*RV*-1, *TS*-1`).
   - Guarded by `auditor`'s `uttarapada_only_prov_621`, `purvapada_svara_mismatch_621`, `accent_on_uttarapada_621`, and cross-corpus `purvapada_corpus_svara_mismatch_621` (via `doc-curation accent audit --with-corpus-counter`).
   - Correct `मूलम्` via `OLD → **NEW**` whenever vyākaraṇa proves `मूलम्` wrong (especially in verses that already contain accent errors).
5. **Never** invent fake or oxymoronic sūtra names like `बहुव्रीहौ समासस्य`; verify every sūtra against Aṣṭādhyāyī.
6. Always write Pāṇinian sūtra references with `पा॰` (`U+0970` Devanagari abbreviation sign), **never** `पा०` (`U+0966` digit zero), e.g. `पा॰ x.y.z`, `भास्करः`, `सायणः`.
7. Record any doubts as trailing `+++(...!!)+++` review comments at line end after `(...)`; preserve them.
8. Bulk-backfill new corpus counts safely via `doc-curation accent backfill --dir <dir> --corpora ...`.

#### Title of the `पद-पाठः (यान्त्रिकः)` block

Title the block by the number `N` of corrected (*vyatyasta*) padas out of `P`:

- `N == 0` (de-novo, or zero *vyatyasta* padas found): `<details><summary>पद-पाठः (यान्त्रिकः)</summary>`.
- `N > 0` when auditing an already-accented source: `<details><summary>पद-पाठः (यान्त्रिकः - N/P व्यत्यस्त-स्वराः)</summary>`.
- Write corrected padas as `- आङ्गीर᳓सः → **आङ्गीरसः᳓** (प्रातिपदिकम् आङ्गीरस᳓ (*MW*))`.
- Unchanged padas omit any redundant prefix: `- आङ्गीरसः᳓ (प्रातिपदिकम् आङ्गीरस᳓ (*MW*))`.

Where to find an accent and how to derive it: `grammar` skill, section 6.

Shape of the result (illustrative — fill provenance from the actual source):

````markdown
<details open><summary>विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)</summary>

ब्र᳓ह्म स᳓न्धत्तम् +++(मया सह)+++। त᳓न् +++(ब्रह्म)+++ मे जिन्वतम्+++(=प्रीणयतम्)+++ ॥
</details>

<details><summary>मूलम्</summary>

ब्रह्म॒ सन्ध॑त्त॒न्तन्मे॑ जिन्वतम् ।
</details>

<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- ब्र᳓ह्म (*TS*-70/157, *RV*-96/237, *SB-M*-138/203)
- स᳓म् (*TS*-589, *RV*-654)
- धत्तम् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-18, *SB-M*-2)
- त᳓त् (*TS*-687/2840, *RV*-552/3110)
- मे (अनुदात्तम्, पा॰ ८.१.१८, *TS*-396, *RV*-690)
- जिन्वतम् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-11)
</details>
````

#### Redundant & compact variant `पद-पाठः (यान्त्रिकः - <Śākhā>)`

##### Align splits & accents against any sibling canonical padapāṭha FIRST

- Before emitting splits, compounds, or `→` arrows in a variant `पद-पाठः (यान्त्रिकः - <Śākhā>...)` (TA, EK, KS, MS, Paippalāda, etc.), inspect any sibling authoritative canonical padapāṭha (`पदपाठः` / `पद-पाठः` from Śākala, Śaunaka, VS-M, VS-K, or TS — **never** `*EK*` or `*TA*`) in the same cluster.
- Following the sibling canonical padapāṭha prevents false split bugs (see the bullets below).
  - `परु॑ष्णि | आ` collapsed into `प᳓रुष्णिया᳓ → **परुष्णिया᳓**`, `ज॒हा | कः` fused into `ज᳓हाकः`, `अ॒नु॒ऽपा॒लय॑न्ती` split into `अ᳓नु + पाल᳓यन्ती`, `न॒हि` split into `न᳓ + हि᳓`, `वि॒व॒क्ति॒` split into `वि᳓ + वक्ति`, `विश्व॑स्याम्` split into `वि᳓ + श्वस्याम्`, `नस्या॑नि` split into `नः + यानि`
  - `म॒रुता॑म्` split into `मरू᳓ + ता᳓म्`, etc.
- `auditor` flags non-benign split divergences against a near-identical sibling canonical padapāṭha as `canon_padapatha_split_mismatch`.

##### Prune redundant mechanical padapāṭhas

- When a shared `sarvASh_TIkAH/` cluster already has an authoritative canonical padapāṭha (`पदपाठः` / `पद-पाठः` from Śākala, Śaunaka, VS-M, VS-K, or TS — **never** `*EK*` or `*TA*`), delete any qualified `पद-पाठः (यान्त्रिकः - <Śākhā>)` (bulleted or `।`-separated) whose reading/pada sequence is identical (see the bullets below).
  - `doc_curation::sanskrit::veda::dedup::commentary_merger::prune_redundant_mechanical_padapathas` (CLI: `doc-curation veda prune-mechanical-padapatha`); preserves ŚB `माध्यन्दिन-ब्राह्मणम्`/`काण्व-ब्राह्मणम्` blocks and blocks carrying `व्यत्यस्त-स्वराः` arrows

##### Compact near-identical variant padapāṭhas — INCLUDING `व्यत्यस्त-स्वराः` blocks — with a finer canonical location

- Whenever a variant śākhā matches `>= 50%` (and `>= 2` non-arrow padas) of a sibling canonical padapāṭha, compact it via `compact_variant_mechanical_padapathas` / `compact_variant_mechanical_padapatha`.
  - This **includes** `पद-पाठः (यान्त्रिकः - <Śākhā> - N/P व्यत्यस्त-स्वराः)` blocks carrying `→` arrows.
  - Prepend `(Non-differing pada-s from the almost identical <FINER-REF>)`.
  - Copy non-differing non-arrow padas bare, without redundant per-line provenance.
  - Keep full provenance only on differing padas and `→` arrow lines.
  - `recompact=True` re-compacts edited blocks.
- **Always include the finer canonical location** (`AV-1.7.7`, `RV-10.75.5`, `TS-5.6.1`, `VS-M-12.56`, `VS-K-4.34`) — **never** a bare corpus name (`TS`, `VS-M`, `VS-K`, `AV`, `RV`). `auditor` flags uncompacted/redundant blocks as `uncompacted_variant_padapatha` and bare refs as `bare_inherited_padapatha_ref`;
- `commentary_merger.upgrade_bare_inherited_padapatha_refs` (backed by `build_reverse_canonical_ref_index`) upgrades bare refs for both native and cross-śākhā static files.

### Fake accents

Some Vedic texts (e.g. some taittirīya āraṇyaka sections) carry fake accents — typically mechanically applied runs of udAtta. Detect:

```python
accent.detect_fake_US_accents(text)  # → suspicious runs of >5 consecutive ᳓; empty list = nothing found
```

If you are explicitly asked, you may also spot other fake-accented US text beyond what the above detector finds. Here direct correction is allowed:

1. Remove **all** accents from that `विश्वास-प्रस्तुतिः` block (`accent.strip_accents(text)`), or keep the unaccented text if that was already done by hand. In both cases, append `(स्वराः पूर्याः)` ("accents still to be supplied") to the details block name, i.e. `<details open><summary>विश्वास-प्रस्तुतिः (स्वराः पूर्याः)</summary>`.
2. Re-insert accents only when asked — and when filling US svara-s into an unaccented or `(स्वराः पूर्याः)` `विश्वास-प्रस्तुतिः` block whose `मूलम्` carried accents:
- Ensure `<details><summary>पद-पाठः (यान्त्रिकः...)</summary>` is present and clean below `मूलम्`, then populate US accents directly onto `विश्वास-प्रस्तुतिः` (`doc_curation::sanskrit::accent::reconciler::fill_vp_accents_from_padapatha`).
- Update the `विश्वास-प्रस्तुतिः` summary (via `format_filled_vp_summary`) to append `(D/P व्यत्यस्त-स्वराः)` when `D > 0` of `P` padas differed from `मूलम्` (mirroring `पद-पाठः (यान्त्रिकः - D/P व्यत्यस्त-स्वराः)`, e.g. `<details open><summary>विश्वास-प्रस्तुतिः (5/25 व्यत्यस्त-स्वराः)</summary>`),
  - omit the suffix when `D == 0` (`<details open><summary>विश्वास-प्रस्तुतिः</summary>`), or use `(यन्त्र-स्वरः)` when `मूलम्` itself was completely unaccented.
  - Use `reconcile_and_sync_markdown_blocks` (or `reconcile_markdown_blocks(..., sync_vp_summaries=True, fixed_point=True)`) to reconcile `[[OLD|NEW]]` spans, direct-filled blocks, and `<summary>` counts to fixed point.

### Splitting errors

Typical `मूलम्`-block errors are at the beginnings and terminations of split blocks, e.g.

> "सम्मा॑ऽऽसिञ्चन्तु म॒रुत॒स् समिन्द्र॒स् सं बृह॒स्पतिः॑ । सम्मा॒यम॒ग्निस् सि॑ञ्च॒त्वायु॑षा च॒ बले॑न॒ चायु॑ष्मन्तङ् करोत॒ मा" इति।

has a missing svarita at the end. These errors likely arose from faulty splitting by a human. Where an error is found, fix it in the `मूलम्` block and in the corresponding `विश्वास-प्रस्तुतिः` block. In such cases, you can correct directly, without the [[OLD|NEW]] suggestion.

### Interactive review workflow (`pada_svara`) & corpus backfill

#### Review GUI (`pada_svara`)

- Launch / location: `~/gitland/python_venv/bin/pada_svara --dir <path>` / `~/gitland/python_venv/bin/python -m pada_svara --dir <path>`, packaged at `/home/vvasuki/gitland/sanskrit-coders/diff_san/vishvAsa/pada_svara`.

- Presents `[[OLD|NEW]]` suggestions alongside aligned `मूलम्` / `पद-पाठः` context backed by `pada_svara.review`.
- default filter `Pending` `Alt+P`, excluding `!!` feedback items from pending counts and filter
- `Accept`/`Reject`/`Feedback` `Alt+1`/`Alt+2`/`Alt+3`, `Enter` submit / `Ctrl+Enter` accept+submit, `Ctrl+R` rescan, `Ctrl+Z` undo, `←`/`→` collapse/expand, GoldenDict, `ashtadhyayi.com/sutraani/<a>/<p>/<n>` Pāṇini sūtra links, & IntelliJ links
- Accept/Reject edits `विश्वास-प्रस्तुतिः`, feedback inserts `+++(FEEDBACK!!)+++` at the corresponding line/item, and paired `static/`/`content/` prefill snapshots are synced.
- **Important:** `pada_svara` caches per-item `विश्वास-प्रस्तुतिः` block snapshots from the last scan to locate exact suggestion offsets.
- If underlying files are modified on disk (e.g. while fixing `!!` flags externally), press **`Ctrl+R`** in the GUI to rescan before submitting further decisions so edits do not fail with `"Could not locate target विश्वास-प्रस्तुतिः block"`.

#### Feedback handling (user & `!!` corrections)

Treat every piece of user feedback (in chat or `+++(...!!)+++` comments) as an expert directional lead, **never** as raw text to paste verbatim:

1. **Proofread and verify the feedback's own Sanskrit, gloss, and compound analysis before writing it.**
   - Fix typos or slips in the user's shorthand rather than copying them blindly (e.g., feedback `अपां गुणम् अद्गुणम्` on `अ᳓द्गणम्` must be corrected to `अपां गणम् अद्-गणम्`, never left as `गुणम्`/`अद्गुणम्`).
   - Cross-check the gloss and *vigraha* against local commentaries (`भट्टभास्करः`, `सायणः`, `हरदत्तः`) and lexica (`*MW*`).
2. **Always supply an explicit svara justification — never stop at a meaning gloss or bare `- समासः`.**
   - Cite the exact Pāṇinian/Uṇādi/Phiṭ svara rule that produces the attested syllable accent (and note any competing *vigraha*'s svara where helpful — e.g., `- अ᳓द्-गणम् (अपां गणम् अद्-गणम्; बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१ — अपः गणः यस्य तत् तमः, अ᳓प् *MW* + गण᳓ *MW*; षष्ठीतत्पुरुषे तु समासस्य पा॰ ६.१.२२३ अद्-गण᳓म् स्यात्)`).
3. **Update structure as well as provenance.**
   - Apply compound hyphenation (`अ᳓द्-गणम्`), split/rejoin fixes, and `विश्वास-प्रस्तुतिः` / header-count reconciliation whenever feedback reveals a compound, split, or accent error.

#### Resolving `!!` feedback end-to-end

When resolving a flagged `!!` comment (steps below):

1. Inspect local commentary (`हरदत्तः`, `भास्करः`, `सायणः`), sibling canonical `पद-पाठः` (`RV`/`AV`/`TS`/`VS-M`/`VS-K`), recensional `mUlam/`, and adjacent/parallel mantra clusters (`2_17/09–12`)
2. Fix both `sarvASh_TIkAH/` (`पद-पाठः` + `N/P` header, compacting against any near-identical sibling canonical `पद-पाठः` with `compact_variant_mechanical_padapathas(..., recompact=True)`, removing `!!`) and paired `vishvAsa-prastutiH/` (`[[OLD|NEW]]` or unwrap cleanly)
3. **Propagate the root-cause fix across all affected Vedic corpora, de-novo accented texts, and de-novo `पद-पाठः (यान्त्रिकः...)` blocks** (see below) and harden `validator`/`auditor`/`padapatha_fixer`/`shatapatha_solver` + unit tests against regressions
4. Sync prefilled containers via `surgical_prefill_transitive(..., only_if_prefilled=True, require_balanced_tags=True)`
5. **Regenerate every resultant svara `.babylon` dictionary** whose source corpus changed and refresh local provenance/lexicon caches (see below)
6. Verify with `validator`, `auditor --with-reconciler --with-corpus-counter`, and `pytest`.

#### Cross-corpus propagation & svara-dictionary regeneration (mandatory on any error or skill improvement)

Whenever an accent, pada-split, sandhi, OCR, or Pāṇinian-rule error is found in **one** corpus — or whenever this `accenting` skill itself is improved — do **not** fix only one file; sweep the canonical registries in `~/gitland/vishvAsa/vedAH/content/meta/svara-pariShkAraH.md`:

##### 1. Sweep `## स्वर-योग-भाजः` (de-novo `(यन्त्र-स्वरः)` texts)

- Scan and repair parallel mantras and analogous patterns across every corpus listed under `## स्वर-योग-भाजः` in `~/gitland/vishvAsa/vedAH/content/meta/svara-pariShkAraH.md` (and keep that table updated whenever new de-novo texts are added).
- Update `मूलम्` (when an OCR/split typo is proven), `पद-पाठः (यान्त्रिकः...)`, and `विश्वास-प्रस्तुतिः ... (यन्त्र-स्वरः)` (or `[[OLD|NEW]]` suggestions) via `reconcile_and_sync_markdown_blocks`.

##### 2. Sweep `## स्वर-परिष्कार-भाजः` (all audited `पद-पाठः (यान्त्रिकः...)` blocks across repos)

- Check both native trees and cross-śākhā hosted `sarvASh_TIkAH/` files for every text listed under `## स्वर-परिष्कार-भाजः` in `~/gitland/vishvAsa/vedAH/content/meta/svara-pariShkAraH.md` (including cross-śākhā mechanical padapāṭhas hosted inside `vedAH_Rk`, `vedAH`, and `vedAH_yajuH` static trees).

##### 3. Sync prefilled `js_include` containers first

- Run `surgical_prefill_transitive` over `[vedAH_yajuH/content, vedAH_yajuH/static, vedAH/content, vedAH/static, vedAH_Rk/content, vedAH_Rk/static, vedAH_sAma/content, devaH/content]` (`only_if_prefilled=True, require_balanced_tags=True`) **before** rebuilding dictionaries, because the `TB`/`TK`/`MS`/`KS`/`VS`/`ŚB` builders read from `content/.../sarva-prastutiH/`.

##### 4. Regenerate resultant svara `.babylon` dictionaries (`dictionary` skill)

- One-command wrapper (`doc_curation::sanskrit::accent::rebuild_dicts`): maps modified native and cross-śākhā hosted files to the affected `padasvara` + batched `prakrti_svara` builders, validates the rebuilt `.babylon` dicts, and refreshes local caches (`~/.cache/doc_curation/*.json`).
- Per-corpus Python builder commands (`dict_curation_projects/.../veda/`), `.babylon`-only output, main-clone destination, and automatic `.babylon_final`/release rules live in the `dictionary` skill ("Vedic svara generators" and "Build & maintenance rules").
- Exclusion rule: texts marked `न` in `## स्वर-परिष्कार-भाजः` and all `## स्वर-योग-भाजः` `(यन्त्र-स्वरः)` blocks in `svara-pariShkAraH.md` intentionally have no attested svara `.babylon` dictionaries — never feed dubious or machine-accented blocks into attested svara dicts.

##### 5. Rebuild derived local accent caches

- Refresh `VedicCorpusCounter` (`VedicCorpusCounter::load_or_build(true)` → `~/.cache/doc_curation/vedic_corpus_counts_v1.json`) and, when `RV`/`TS`/`AV`/`VS`/`ŚB` changed,
  - `UnifiedVedicLexicon` (`UnifiedVedicLexicon::load_or_build(true)` → `~/.cache/doc_curation/unified_vedic_lexicon{,_sbm}.json`) so subsequent `doc-curation accent audit --with-reconciler`, `padapatha_fixer`, and `backfill` runs reflect the updated counts immediately.

#### Corpus-count backfill CLI (`doc-curation accent backfill --dir <dir> --corpora ...`)

Safely backfills newly added corpora into `पद-पाठः (यान्त्रिकः)` blocks with pre-write structural/tag guards and optional `surgical_prefill_transitive` refresh.

#### Bulk mechanical padapāṭha repair (`doc_curation::sanskrit::accent::padapatha_fixer`)

Runs the full idempotent, validator-gated repair + provenance-recovery pipeline across Markdown trees with balanced-`<details>` & hard/soft non-regression gating (`--validate-modified-only` validates only modified files for fast large-tree scans), per-block śākhā exclusion, deterministic unified-diff sampling, and optional `--prefill-root` transitive refresh.

## Pada-pāṭha decision procedure

Never split padas or assign accents mechanically from word lists alone. Decide the pada-pāṭha and each pada's expected svara in this order:

### 1. Read interleaved commentaries and parallels first

Check `भट्टभास्कर-टीका`, `सायण-टीका`, `रङ्ग-रामानुजः`, etc., and translations in the same mantra cluster **before** classifying any pada or assigning accents.

- Commentaries gloss each pada's exact sense, part of speech, gender/case/number, compound *vigraha*, finite verb root/person, and Vedic Pāṇinian rules (`परादिश्छन्दसि` पा॰ ६.२.१९९, `चवायोगे प्रथमा` पा॰ ८.१.५९, `उपाद् द्व्यजजिनमगौरादयः` पा॰ ६.२.१९४, `छान्दसं दीर्घत्वम्/ह्रस्वत्वम्`, `स्वरव्यत्ययः`):

#### Part-of-speech & underlying-form disambiguation

##### Subanta/kṛdanta vs tiṅanta vs āmantrita

- Never guess from surface endings (see the bullets below).
  - `प्रसूती` in `यतः प्रसूता जगतः प्रसूती` = nom. sg. fem. `प्र᳓-सूतिः` with *chāndasa* `-ई` per Bhāskara `"प्रसूती त्रिगुणात्मिका प्रकृतिः ... छान्दसं दीर्घत्वम्"` & Sāyaṇa `"प्रसूतिः सृष्टिः"`, never an unsplit or unaccented verb; `प्र-दुघे᳓` = fem. dual *kṛdanta* `"प्रकर्षेण दोग्ध्र्यौ"`, not a finite verb
  - `दिश` in `दि᳓शो दिश` = 2sg *loṭ* `"प्रयच्छ / देहि"`, not *āmreḍita* `दिशः`; `सुत` = 2pl *loṭ* `"अनुजानीत"`, not `सुतः`; `तरसे` in `सुत᳓रसि तरसे! न᳓मः` = non-initial vocative per Bhāskara

- **Avoid false `पा॰ ८.१.२८` nominal/participle misclassifications:**
  - Never misclassify `-तः` directional adverbs (`अन्ततः`, `उत्तरतः`, `दक्षिणतः`, `पुरतः`, `पृष्ठतः`, `उभयतः`, `अन्यतः`, `अग्रतः`, `मध्यतः`, `परतः`, `स्वतः`, `एकतः`) or non-finite `-ताम्`/`-तः`/`-ये` nominals (`व्यस्त᳓ये`, `लुट्`/participle homographs lacking explicit verb provenance; note periphrastic future `लुट्` itself is immune via `पा॰ ८.१.२९ न लुट्`) as `पा॰ ८.१.२८` finite verbs.
- **Distinguish homophonous suffixes:** Separate active *divādi* (`श्यन्` `पा॰ ३.१.६९`) participles (`दी᳓प्यमानः`, `पा॰ ६.१.१९७`) from homophonous passive `यक्` (`पा॰ ३.१.६७`), non-`नुम्` `शतृ` before `ङीप्`/vowel endings (`प्र-मृशतः᳓` via `पा॰ ६.१.१७३ शतुरनुमो नद्यजादी`), and `नित्` `कन्` (`म᳓न्थाककः` `पा॰ ५.३.७५` + `पा॰ ६.१.१९७` — never `कन् पा॰ ३.१.३`!) from plain `क` (`पा॰ ३.१.३`).
- **Underlying case/gender behind *parasavarṇa* & Vedic endings:**
  - Check commentaries to undo `पा॰ ८.४.५८ अनुस्वारस्य ययि परसवर्णः` (`गन्धद्वारान् दुराधर्षान् नित्यपुष्टाम्` → fem. acc. sg. `गन्ध᳓-द्वाराम्`, `दुर्-आधर्षा᳓म्` modifying `श्रियम्`; `सहस्रशीर्षन् देवम्` → masc. acc. sg. `सह᳓स्र-शीर्षम्` modifying `देवम्`, never vocative `स᳓हस्र-शीर्षन्`; `यस्मान् न` → `य᳓स्मात्`; `सवितारन् नृचक्षसम्` → `सविता᳓रम्`) and Vedic neut. pl.
  - `-आ` (`पा॰ ६.१.७०`: `दुः-इता᳓`, `जाता᳓` — never `-आः`).

#### Two-pada sandhi vs single compound

- **Separate sandhi-joined padas:** Use commentary glosses to identify *yaṇ*/vowel-joined separate padas (`अ-कार्य-कारी᳓` + `अव-कीर्णी᳓` in `अकार्यकार्य᳙वकीर्णी᳓` via `पा॰ ८.२.४`; `ब्र᳓ह्म` + `पूता᳓`; `विष्ण॑वे॒ ते` = non-initial vocative `विष्णो` `पा॰ ८.१.१९` + `एते᳓` per *RV* 7.99.3 & Bhāskara/Sāyaṇa `"हे विष्णो"`, never dative `वि᳓ष्णवे` + `ते᳓`).

##### Preserve commentary-attested compounds

- Keep genuine single compounds joined (see the bullets below).
  - `प्रज᳓या सम्-विदानः᳓` — never phantom `स᳓न्` + `विदानः᳓` or split `सम् → **स᳓म्**` + `विदानः᳓`/`वे᳓शनः`/`पा᳓रणः`, `अनु → **अ᳓नु**` + `उप-वि᳓श्य`/`परि-इ᳓त्य`, `अप/उत्/सम् → **अ᳓प/उ᳓त्/स᳓म्**` + `आन᳓म्`; `घोर-घो᳓र-तरेभ्यः` per Bhāskara
  - `उच्चैर्-वादि᳓` per Haradatta `"उच्चैर्वादयतीति उच्चैर्वादि"` — never split a commentary-attested compound or `गतिकृदन्त` into `<upasarga> → **<accented>**` + `<kṛdanta>`, which fabricates a *vyatyasta* and double-udātta corruptions in `विश्वास-प्रस्तुतिः`; `auditor` flags these as `split_upasarga_krdanta_compound`

#### Commentator attributions & parallel padapāṭhas

- **Verify every commentator attribution locally:**
  - Never append `— हरदत्तः`, `— भास्करः`, `— सायणः`, etc. unless that commentator's block exists in the same mantra cluster **and** actually discusses that pada's gloss, *vigraha*, or svara rule. Reserve trailing `— <commentator>` stamps for explicit grammatical/svara citations;
  - when citing a commentator solely for a *vigraha* or gloss (not a svara rule), quote it inline (e.g. `'उच्चैर्वादयतीति उच्चैर्वादि' इति हरदत्तः`) and supply the Pāṇinian svara rule separately.

##### Follow attested corpus padapāṭhas & let historical analysis override commentators on similar Ṛks

- Where a mantra or pāda has a sibling authoritative `<summary>पद-पाठः</summary>` / `<summary>पदपाठः</summary>` (`*RV*`, `*AV*`, `*TS*`, `*VS-M*`, `*VS-K*`) or parallel in `rv-padapATha-dev`, follow its attested division and historical analysis first — overriding later commentarial folk-etymologies (see the bullets below),
  - while recording the commentator's reading in the parenthetical note — and compact near-identical variant blocks (including `व्यत्यस्त-स्वराः` blocks) with `(Non-differing pada-s from the almost identical <FINER-REF>)`.
  - `प्रत्नः᳓ + असि → प्रत्नो᳓ऽषि` over Bhāskara/Sāyaṇa's `प्रतनोषि`; `उप-मा᳓म्` over `उ᳓प + मा᳓म्`; `जहा᳓ + कः᳓` over `ज᳓हाकः`; `नहि᳓` over `न᳓ + हि᳓`; `प्र᳓ + सु᳓ + ग्म᳓न्ता` over Haradatta's `प्रसुग्मन्ता`

### 2. Split distinct sandhi-joined padas; never club non-compounds

#### External sandhi & pause-final boundaries

##### Undo external vowel, visarga, and consonant sandhi

- Split into normalized isolated padas (see the bullets below).
  - `देवीर्भुवनसूवरीः` → `देवीः᳓` + `भुवन-सू᳓वरीः`; `उत्तानस् त्वाङ्गीरसः` → `उत्तानः᳓`, `त्वा`, `आङ्गीरसः᳓`; `सह सञ्चस्करर्धिया` → `सह᳓`, `सञ्चस्कर`, `ऋ᳓द्धिया`; visarga-lopa `पार्थिवस्यैक इद्वशी` → `पा᳓र्थिवस्य`, `ए᳓कः`, `इ᳓त्`, `वशी᳓`, never `एकम्`
  - `लोपः शाकल्यस्य` `पा॰ ८.३.१९` prevocalic `वा᳓`/`वेह` → `वै᳓`, `-स्मा` → `-स्मै`, dual `-औ` → `-आ` before vowels such as `मित्रावरुणा ओजस्या`/`अविष्टम्` → `मित्रा-वरुणौ` never `मित्रा-वरुणै`, and `-ए` → `-आ` such as `दध्रा आ᳓पो` → `दध्रे`; `-आँश्च`/`-ईँश्च`/`-ऊँश्च` via `पा॰ ८.३.७` → `-आन्`/`-ईन्`/`-ऊन्` + `च`
  - `भूर्भुवस्सुवः` → `भूः`, `भु᳓वः`, `स्वः᳙`; periphrastic perfects `मीमांसाम्` + `चक्रे`, `आम्` + `आस`

##### Handle MS/KS recensional orthography & GRETIL/OCR hazards

- Normalize Maitrāyaṇīya `ख्य → क्श` (`अ᳓नुक्शात्यै` → `अ᳓नु-ख्यात्यै`, `विक्शा᳓य` → `वि-ख्या᳓य`), MS/KS single `छ ↔ च्छ` (`गछति`, `इछन्ति`, `प्रयुछसि`), KS `क्लृ ↔ कॢ` (`कॢ᳓प्तिः`, `कॢ᳓प्त्यै`),
  - Devanagari `ड् ↔ ङ्` OCR confusions (`पष्ठवाङ्गौः` → `पष्ठवाड्गौः`, `तुर्यवाङ्गौः` → `तुर्यवाड्गौः`, `अनङ्वान्` → `अनड्वान्`, flagged by `auditor` as `suspicious_ng_for_d_ocr`), GRETIL virāma-trailing accents (`अ᳙ग्निम्᳓` → `अग्नि᳓म्`, `भागं᳓` → `भाग᳓म्`, via `padapatha_fixer.find_mula_accent_on_word`),
  - MS abhinihita-svarita `ते᳙ ऽX` misparses (`ते (पा॰ ८.१.१८) + अ᳙X` → `ते᳓ + X`, via `repair_abhinihita_te_svarita`), spurious trailing visargas (`इ᳓न्द्रायः` → `इ᳓न्द्राय`, `नुदस्वः` → `नुदस्व`, via `repair_spurious_trailing_visarga`),
  - split/sandhi-leaked nouns & `च`-fusions (`अ᳓व` + `कान्` → `अ᳓वकान्`, `बः` + `स्वै᳙` → `बर्स्वैः᳙`, line-wrapped `च-` / `-अस्मिंल्` → `च` + `अस्मि᳓न्` `पा॰ ८.४.६०`), and pure post-Vedic scribal colophons (`इति ... प्रपाठकः / स्थानकः सम्पूर्णः` — strip bogus `पद-पाठः (यान्त्रिकः)` and restore unaccented VP text via `strip_scribal_colophons`).

- **Honor pause-final sandhi (`पा॰ ८.३.१५ खरवसानयोर्विसर्जनीयः`):** Visarga (`-ः`) never drops before `।` or `॥`. Never "restore" `-ः` onto a word ending in `-अ` at pause (`मे सुत ।`, `इतोहित ।`).

#### Non-compounds that must stay separate

- **Never club `न` + word as a compound:** `नञ्-तत्पुरुष` drops `न्` (`पा॰ ६.३.७३ नलोपो नञः` → `अ-`/`अन्-`), so `नान्यः`, `नान्यत्`, `नैनम्` (`न᳓` + `एनम्`), `नाणीयः` (`न᳓` + `अ᳓णीयः`), `नापरम्` (`न᳓` + `अ᳓परम्`) are always two separate padas, never `न-अन्यः` or `नैनम्`.

##### Never club pronouns, particles, enclitics, copulas, or inflected words

- Keep `मा`, standalone pronouns/indefinites (`यः`, `सः`, `तम्`, `अहम्`, `अस्य`, `एनम्`, `एतत्`, `इयम्`), particles/enclitics (`च`, `चन`, `चित्`, `वा`, `हि`, `उ`, `ह`, `एव`, `इति`, `मे`, `ते`, `त्वा`, `नः`, `वः`), copulas/verbs (`-असि`, `-अस्मि`, `-अस्ति`, `-एति`), and case-inflected `सुबन्त`s separate.
- Keep them separate even when sandhi/anunāsika binds them or when the source leaves a space (see the bullets below).
  - `सञ् च` → `स᳓म्` + `च`, never `स᳓ञ्च`; `महद्भिश्च` → `महद्भिः᳓` + `च`; `किञ्च` → `कि᳓म्` + `च`; `किञ्चन`/`कश्चन`/`किञ्चित्`/`कश्चित्` → `कि᳓म्`/`कः᳓` + `चन`/`चित्` per *TS*/*RV* padapāṭha `किम् । चन`, `कः । चन`, `कः । चित्`; `अहमस्मि` → `अह᳓म्` + `अस्मि`; `ब्रह्माहमस्मि` → `ब्र᳓ह्म` + `अह᳓म्` + `अस्मि`
  - `घर्मैतत्` → `घ᳓र्म` + `एत᳓त्`; `धारितेयम्` → `धारिता᳓` + `इय᳓म्`; `सामभिराक्तखन्त्वा` → `सा᳓मभिः` + `आ᳓क्त-खम्` + `त्वा`

##### Permitted compound/iterative exceptions

- Keep genuine Vedic *aluk* (`पा॰ ६.३.१`, `६.३.२१`, etc.), *iva*-samāsa (`द्यौः᳓-इव`, *RV* `ऽइव`), *upapada* compounds (`तपसः-पते`, `वाचः-पतिः`, `आयुः-दाः`, `स्वयम्-भु`), and *vīpsā* iteratives (`पा॰ ८.१.४ नित्यवीप्सयोः`, e.g. `सप्त-सप्त`, `दमे-दमे`, `दिवे-दिवे`, `अहः-अहः`) hyphenated like *TS*/*RV* `ऽ`/`-`,
  - whereas clausal *āmreḍita* repetitions (`पा॰ ८.१.३`) remain two separate bullets (`आ᳓पम्`, `आपाम्`).

### 3. Keep samasta-padas together with `-` at compound joints

#### Hyphenation & suffix boundaries

- **Keep compound members on one bullet:**
  - Never split a *samasta-pada* across multiple bullets. Keep it as one item with `-` between compound members (`वायु-अ᳓श्वाः`, `रश्मि-प᳓तयः`, `म᳓रीचि-आत्मानः`, `भुवन-सू᳓वरीः`), undoing internal sandhi cleanly at `-`.
  - For automated ordered compound hyphenation, use `doc_curation::sanskrit::hyphenator::hyphenate_word` (verifying member attestation) — **never** join `samasa::decompose_samasa_for_padasvara(...)` with `"-"` (which returns unordered/partial stems).
- **Keep `गतिकृदन्त` compounds hyphenated:** Participles and verbal derivatives with `गति` (`नि-द᳓धत्`, `सं-भू᳓तः`, `वि-द᳓धत्`, `पा॰ ६.२.१३९ गतिकारकोपपदात्कृत्`) remain hyphenated compounds — never treat them as finite `तिङन्त` verbs (`पा॰ ८.१.२८` does not apply to participles).
- **Do not hyphenate before derivational suffixes:** Never place `-` before *kṛt* or *taddhita* suffixes (`पुत्रवत्त्वा᳓य`, `आङ्गीरसः᳓`).

### 4. Separate or compound `upasarga` (`गति`) + finite verb (`तिङन्त`) by clause type

#### Main clause (unaccented verb, `पा॰ ८.१.२८ तिङ्ङतिङः`)

- **Split every main-clause `upasarga + तिङन्त`:** Separate them into distinct padas even when the finite verb already lost its accent cleanly without `→` (`सम॑वर्त॒ताधि॑` → `स᳓म्`, `अवर्तत`, `अ᳓धि`; `सञ्चस्कर` → `सम्`, `चस्कर`; `उपह्वये` → `उ᳓प`, `ह्वये`; `प्रसृपत` → `प्र᳓`, `सृपत`; `आ᳓वह` → `आ᳓`, `वह`), where the `गति` keeps its udātta and the finite verb is unaccented.
- **Chained `गति`s (`पा॰ ८.१.७० गतिर्गतौ`):**
  - When consecutive `गति`s precede a main-clause verb, each preceding `गति` becomes **anudātta** before the following `गति`, so only the **final** `गति` in the chain retains its udātta (`अनु` + `आ᳓` + `वर्ते` → `अन्वा᳓वर्ते`; `अप` + `प्र᳓` + `सृपत`; `अभि` + `स᳓म्` + `बभूव`; `उत्` + `आ᳓` + `हरति` — never cite `गतिर्गतावत्`).
  - Where an audited passage shows an initial `अभि᳓` accented before a compound verb (`अभि᳓ संबभूवुः᳓`), verify whether `अभि᳓` is a *karmapravacanīya* (`पा॰ १.४.९१ अभिरभागे`, not a `गति`); never cite `*TA*` or `*EK*` as a source.

##### Boundary `-आ᳓` + verb sandhi (`पा॰ ८.२.५`)

- When `मूलम्` has `-आ᳓` + verb (`जैत्र्या॒यावि॑शताम्`, `मामा वि॑शतात्`, `ज्योति॒षागुः`, `इ॒हाग॑ताम्`), hypothesize `आ᳓` (see the bullets below) rather than inventing a vyatyasta on the preceding word + an `अ-`verb (`अविशताम्`), and never emit double-canceling `आ → **आ᳓**` + `अ᳓गात् → **अगात्**` arrows when `आ᳓ + अगात् = आ᳓गात्` already matches `मूलम्`.
  - `upasarga`, yielding `-आ᳓` by `पा॰ ८.२.५` with 0 vyatyasta: `जै᳓त्र्याय` + `आ᳓` + `विशताम्`, `ज्यो᳓तिषा` + `आ᳓` + `अगुः`, double avagraha `ऽऽ` in `विश्वास-प्रस्तुतिः`

- **Do not over-split:** Never split simplex roots or `अ-`/`आ-` augments that merely resemble prefixes (`आस्ते`, `आहुः`, `आशत`, `अवतु`, `विद्यते`, `विवेश`, `अपश्यत्`, `अवसन्`, `अतिरम्`), nor noun/kṛt compounds (`सु-कृ᳓ताम्`, `प्रति-ष्ठा᳓म्`).

#### `पादादि`, `तिङः परं तिङ्`, & vocative exemptions (`पा॰ ८.१.१८`, `८.१.२८`, `८.१.७२–७३`)

- **Clause scope (`एकतिङ् वाक्यम्` / `समानवाक्ये`):** *Svaranighāta* (`पा॰ ८.१.२८ तिङ्ङतिङः`) operates within a single finite-verb clause (`समानवाक्ये`) and **only** on *non-pāda-initial* finite verbs immediately following an *atiṅ* (`अ᳓दर्शम् ज्योतिः, अ᳓विदाम देवान्`).
- **Finite verb after finite verb (`तिङः परं तिङ्`):** A finite verb immediately after another `तिङन्त` is **not** de-accented (`वान्ति पत᳓यन्ति`, `आ᳓ वह माद᳓यस्व`, `जिहते पि᳓न्वते`, `आ᳓ववर्तिन्न् अ᳓भूद्`).
- **Vocative visibility (`पा॰ ८.१.७२–७३`):**
  - By `पा॰ ८.१.७२ आमन्त्रितं पूर्वमविद्यमानवत्`, a pāda-initial vocative is treated as non-existent for the following word's nighāta, so a finite verb right after it stands at *pādādi* and retains its udātta (`मृ᳓त्तिके ह᳓न`, `मृ᳓त्तिके दे᳓हि`), whereas if another non-vocative word precedes (`वित᳓स्तया ऽऽर्जीकीये श्रुणुहि`), `श्रुणुहि` still becomes anudātta.
  - By `पा॰ ८.१.७३ नामन्त्रिते समानाधिकरणे सामान्यवचनम्`, a pāda-initial generic qualifier vocative (`सामान्यवचन`) followed by a co-referential vocative (`अ᳓ग्ने गृहपते`) is **not** *avidyamānavat*, so the following vocative/verb still undergoes *nighāta*.
- **Metrical *pādādi* verbs:**
  - A finite verb standing at the start of **any** metrical *pāda* or sentence (after `।`, `॥`, or at an unmarked 8/11/12-syllable *pāda* boundary — e.g. `आ᳓पम्` in `आ᳓पम् आपाम्`, `ल᳓म्बति`, `वोचे᳓म`, `ज᳓हाति`, `जी᳓वामि`, `पुन᳓न्तु`, `विधे᳓म`) retains its udātta;
  - never flag it with `पा॰ ८.१.२८` or strip its accent in `विश्वास-प्रस्तुतिः`. When `गति + तिङन्त` opens a main-clause pāda (`उ᳓द् दीप्यस्व`, `प्र᳓ तिष्ठति`, `स᳓म् तापयति`), the `गति` occupies *pādādi* and keeps its udātta while the following `तिङन्त` follows an *atiṅ* (`गति`) and becomes anudātta (`पा॰ ८.१.२८`).
  - Distinguish participles, gerundives, and nominal forms (`प्र-दुघे᳓`, `उच्च᳓रत्`, `रेज᳓ती`, `निधा᳓य्यः`, `सम्-दृ᳓शे`) from finite verbs.

#### Subordinate & nighāta-blocked clauses (accented verb, `पा॰ ८.१.२९–६८`, `८.१.७१`)

- **Primary Vedic & syntactic blockers:** Check the *same* clause for:
  - `यद्`-वृत्त words (`यः`, `यम्`, `यत्`, `येन`, `यस्य`, `यत्र`, `यदा`, `यथा`, `यदि` — `पा॰ ८.१.६६ यद्वृत्तान्नित्यम्`, e.g. `यो᳓ ... प᳓श्यत`, `य᳓च् च ... श्रूय᳓ते`, `य᳓थै᳓क ऋ᳓षिर् वि-जा᳓नते`);
  - `हि` (`पा॰ ८.१.३४ हि च`, including linked verbs in Chandas via `पा॰ ८.१.३५ छन्दस्यनेकमपि साकाङ्क्षम्`);
  - `यदि`/`हन्त`/`कुवित्`/`नेत्`/`चेत्`/`चण्`/`कच्चित्`/`यत्र` (`पा॰ ८.१.३० निपातैर्यद्यदिहन्तकुविन्नेच्चेच्चण्कच्चिद्यत्रयुक्तम्`);
  - `यावत्`/`यथा` (`पा॰ ८.१.३६ यावद्यथाभ्याम्`, constrained by `पा॰ ८.१.३७–३८ पूजायां नानन्तरम्` / `उपसर्गव्यपेतं च`);
  - `किम्`-वृत्त + `चित्` (`पा॰ ८.१.४८ किम्वृत्तं च चिदुत्तरम्`, e.g. `क᳓श्चिद् भुङ्क्ते᳓`, `के᳓नचित् करो᳓ति`);
  - `च`/`वा` verb coordination (`पा॰ ८.१.५९ चवायोगे प्रथमा`: `स्वां᳓ चाग्ने तनु᳓वं पिप्र᳓यस्वास्म᳓भ्यं च ... आ᳓ यजस्व`) and ellipsis (`पा॰ ८.१.६३ चादिलोपे विभाषा`: `सं᳓ बाहु᳓भ्यान् न᳓मति सं᳓ प᳓तत्रैः`);
  - `वै`/`वाव` (`पा॰ ८.१.६४ वैवावेति च च्छन्दसि` optional *nighāta* block in Vedic, e.g. `न᳓ वै᳓ ... जघा᳓न`);
  - following particles in Chandas (`पा॰ ८.१.५६ यद्धितुपरं छन्दसि`: verb immediately followed by `यत्`/`हि`/`तु` retains accent, e.g. `उद᳓सृजो य᳓द् अङ्गिरः`, `उश᳓न्ति हि᳓`);
  - post-verb `चन`/`चित्`/`इव`/etc. without `गति` (`पा॰ ८.१.५७ चनचिदिवगोत्रादितद्धिताम्रेडितेष्वगतेः`, e.g. `प᳓चति चित्`, `प᳓चतीव`) and post-verb `चादि` (`पा॰ ८.१.५८ चादिषु च`);
  - periphrastic future `लुट्` (`पा॰ ८.१.२९ न लुट्`: `कर्ता᳓`, `कर्ता᳓रौ`, `कर्ता᳓रः` never lose their accent).

##### Additional particle & mood exemptions (`पा॰ ८.१.३१–५५, ६०–६८`)

- `नह` (`८.१.३१`), `सत्यम्` (`८.१.३२`), `अङ्ग` (`८.१.३३`), praise `तु`/`पश्य`/`पश्यत`/`अह`/`अहो` (`८.१.३९–४१`), `पुरा` (`८.१.४२`), `ननु` (`८.१.४३`), `किम्`-question & elision (`८.१.४४–४५`), `एहिमन्ये लृट्` (`८.१.४६`), `जातु` (`८.१.४७`), `आहो`/`उताहो` (`८.१.४९–५०`), `गत्यर्थ-लोट्` + `लृङ्`/`लोट्`/`हन्त` (`८.१.५१–५४`), `आम्` (`८.१.५५`),
  - `ह`/`अह` (`८.१.६०–६२`), and Vedic `एक`/`अन्य` (`८.१.६५`) — **except** `पा॰ ८.१.६७–६८ पूजनात् पूजितमनुदात्तं काष्ठादिभ्यः / सगतिरपि तिङ्` where `काष्ठादि` praise restores *nighāta* even with `यद्`/`गति`.

- **Strict scoping to finite `तिङन्त`s in the same clause:**
  - Never cite `पा॰ ८.१.२८–६८` or `पा॰ ८.१.७१` on non-`तिङन्त` pronouns, particles, upasargas, *kṛdantas*/`क्त`-participles, or nominals (e.g. `प्रसूता` after `यतः` is a `क्त`-participle *subanta* governed by `पा॰ ६.२.४९ गतिरनन्तरः → प्र᳓-सूता`, not a finite verb under `पा॰ ८.१.६६`/`८.१.७१`; likewise never on `अस्य`, `मम`, `वाम्`, `अहम्`, `ते`, `उत्`, `परि`).
  - Never bleed `हि च` or `यद्वृत्तान्नित्यम्` into preceding main clauses (`उदीर्ष्वातः पतिवती ह्येषा`, `अग्निः प्राश्नातु प्रथमः स हि वेद`), following `मा`/`नो`/`उ`/`तत्`/`सः`/`तस्मै`/`एवम्` main clauses (`मा रिषामा वयं तव`), correlative `तद्`-clauses (`य᳓द् ... त᳓द् अ᳓प गच्छतात्`), or main clauses following verbless relative pādas (`यो᳓ऽस्य ... वशी᳓ । यमं ... गाय`).
  - Prohibitive `मा` (`माङ्`) with injunctives or *s*-aorists (`मा ... हिंसीः`, `मा ... वोचः`, `मा ... उद्वधीत्` — note `हिंसीः`/`हिंसीत्`/`लेखीः` are finite *s*-aorists) obeys `पा॰ ८.१.२८` *anudātta*, never `*SB-M*-15`/`*SB-K*-32`, `पा॰ ८.१.६६`, or isolated subordinate `*RV*` hits.
- **`गति` treatment under `पा॰ ८.१.७१ तिङि चोदात्तवति`:**
  - When the `तिङन्त` retains its accent, an immediately adjacent preceding `गति` becomes anudātta (`पा॰ ८.१.७१`) and compounds as a single bullet with the `तिङ्` (`उदाजहा᳓र`, `प्रचोद᳓यात्`, `अभि-ऐ᳓रयन्त`, `वि-भ्रा᳓जते`, `अव-म᳓र्शतु` — except in ŚB where `forbid_compound_upasarga_tinanta` keeps the `पा॰ ८.१.७१` anudātta `गति` on its own bullet).
  - Whenever a particle or other word **intervenes** (*tmesis* / व्यवधान, e.g. `च`, `उ`, `अपि`, `बाहु᳓भ्याम्`), `पा॰ ८.१.७१` and `गति + तिङ्` compounding do **not** cross it: split each `गति`, intervening word, and accented verb as its own bullet preserving original udāttas (`- स᳓म्`, `- च`, `- वि᳓`, `- च`, `- ए᳓ति`).

### 5. Verify the forward-sandhi round-trip invariant

#### Programmatic reconstruction & hiatus rules

- **Verify round-trip reconstruction:** Joining the proposed `पद-पाठः` sequence with Pāṇinian and Vedic sandhi rules must reconstruct `मूलम्` via `doc_curation::sanskrit::accent::sandhi_check::verify_mantra_sandhi` (modulo recensional allographs such as `ळ/ड`, `व्ँ/ं`, and gemination after `र्`).
- **Handle line wraps without daṇḍa:** Without an intervening `।`/`॥`, samhitā sandhi still applies across *viṣama-pāda* line wraps (`\n`): e.g. `भव्य॑म् आ \nइ॒दन्` is *visarga-lopa* (`आः + इदम् → आ इदम्`, verified in commentaries as `आसीत्`), never `आ + इदम्`.
- **Treat mismatches as split/inflection bugs:** Any discrepancy (`एकम् + इत् → एकमित् ≠ एक इत्` [`एकः + इत्`], `आ + इदम् → एदम् ≠ आ इदम्` [`आः + इदम्`], `सुप्रयतौ + इह → सुप्रयताविह ≠ सुप्रयतेह` [`सु-प्रयते + ह`], or `हिंसीः + जातवेदः → हिंसीर्जातवेदो ≠ हिंसीज्जातवेदो` [`हिंसीत्`]) proves a wrong inflection or split and must be repaired before checking accents.
- **Constrain `V + V` hiatus:** Never allow unconstrained hiatus in forward-sandhi checks; accept hiatus only across `।`/`॥` pauses, grammatically licensed splits (*pragṛhya* `-ई`/`-ऊ`/`-ए` duals & `-ओ` nipātas, `लोपः शाकल्यस्य` `-ए`/`-ऐ`/`-ओ`, `-आः`/`-अः` visarga-lopa), or documented metrical hiatuses.

### 6. Project sandhi accents from `मूलम्` and evaluate `वाक्य-स्वरः`

#### Mūla projection, `॑`-after-udātta ambiguity, & no fake sandhi arrows (`पा॰ ८.२.४–६`, `६.१.१६१`)

##### Project strictly from `मूलम्`

- Derive `पद-पाठः` accents from `मूलम्` (`accent.to_US_accents(text, pauses=r"[।॥,;]+")` when line breaks lack `।`/`॥` so `\n` is not treated as a pause), never from `विश्वास-प्रस्तुतिः` (which is checked separately for `[[OLD|NEW]]` suggestions),
  - and never mistake classical dependent svarita `॑` (one syllable *after* the udātta, e.g. `य॒मो ह॑वे॒ह` = `यमो᳓ ह वेह᳓`, where `ह` is unaccented) for an udātta on the marked syllable.

- **Respect `॑`-immediately-after-udātta ambiguity:**
  - When `मूलम्` places `॑` immediately after an udātta syllable without intervening `॒` (`पर॒मे व्यो॑मन्न्`, matching *TS* `प॒र॒मे । व्यो॑म॒न्`), classical notation leaves dependent svarita and independent `᳙` indistinguishable so `to_US_accents` omits `᳙` on `व्यो`.
  - Do **not** flag such a pada as a `vyatyasta-svara` (`व्योमन्न् → **व्यो᳙मन्न्**`) — record `- व्यो᳙मन्न् (*TS*-12/13)` directly and omit it from `N/P`, while still checking whether US-accented `विश्वास-प्रस्तुतिः` dropped `᳙` (`[[व्योमन्|व्यो᳙मन्]]`).

##### Attribute merged boundary udāttas & block fake sandhi arrows

- Attribute a merged boundary udātta (`-त + अ᳓- → -ता᳓-` in `अवर्तता᳓धि`, `-अ + ऋ᳓- → -अर्᳓-` in `सञ्चस्कर᳓र्धिया`, or MS/KS *pūrvarūpa* `ए᳓/ओ᳓ + अ᳓ → ए᳓ ऽ / ओ᳓ ऽ` via `पा॰ ८.२.५`) using each pada's syntactic role and attested accent (`अवर्तत` unaccented + `अ᳓धि`; `सञ्चस्कर` unaccented + `ऋ᳓द्धिया`).
- **Never emit a fake `ar → **ref**` correction when `ref` under external or compound-internal sandhi (`पा॰ ६.१.७७/८७/८८/१०१/१०९` + `पा॰ ८.२.४–६`) already yields `मूलम्`'s exact saṁhitā svara** — e.g.
- *yaṇ* udātta + udātta (`पोषयित्नु᳓` + `आ᳓` → `पोषयि॒त्न्वा`, `वाचि᳓` + `अ᳓पि` → `वा॒च्यपि॑`, where `पा॰ ८.२.४` produces svarita **only** before an *anudātta* vowel!), *ekādeśa* (`वित᳓स्तया` + `आ᳓र्जीकीये` → `वि॒तस्त॒या ऽऽर्जी॑कीये`, `हि᳓` + `ए᳓कः` → `ह्येको॑`, `शत᳓-अङ्कुरा` → `श॒ताङ्कु॑रा`, `चन᳓` + `आममत्` → `च॒नाम॑मत्`),
  - or *kṣaipra*/*abhinihita* svarita (`वि᳓` + `अस्तभ्नात्` → `व्य॑ष्टभ्नात्`, `अजः᳓` + `असि` → `अ॒जो॑ऽसि`) — nor when `ar` and `ref` differ only by hyphenation (`वि᳓धृते → **वि᳓-धृते**`);
- `validator.find_fake_sandhi_svara_arrows` flags all such fake arrows.

- **Map independent svarita `᳙` accurately:**
  - Sandhi-induced independent svarita `᳙` (*kṣaipra* `व्य᳙शेम`, *abhinihita* `यो᳙ऽपा᳓म्`) corresponds to padapāṭha udātta `᳓` (`वि᳓`, `यः᳓`);
  - keep `᳙` in padapāṭha only on lexical svaritas (`स्वः᳙`, `क्व᳙`, `वीर्य᳙म्`), never misread an independent svarita `᳙` in `मूलम्` as udātta `᳓`, and whenever citing `पा॰ ८.२.४` (*yaṇ*-svarita), verify that `᳙` lands on the syllable carrying the `यण्` (`य्`/`व्`/`र्`/`ल्`).
- **Udātta deletion before anudātta (`पा॰ ६.१.१६१ अनुदात्तस्य च यत्रोदात्तलोपः`):** When an udātta vowel drops before an anudātta suffix or vowel (`भस्य टेर्लोपः` `पा॰ ७.१.८८` or `ई` deletion), the following anudātta becomes udātta (`कुमार᳓` + `ई` → `कुमारी᳓`, `पथि᳓न्` + `ए` → `पथे᳓`, `कुमुद᳓` + `मतुप्` → `कुमुद्वा᳓न्`).

#### Āmreḍita (`पा॰ ८.१.३–४`, `८.१.१०`)

- **De-accent repeated word only:** The repeated second word (`आ᳓पम् आपाम्`, `अस्मा᳓त् अस्मात्`) must be unaccented (`पा॰ ८.१.३ अनुदात्तं च`).
- **Do not over-apply `पा॰ ८.१.३`:**
  - Apply it only to genuine single-word *dvivacana* (`पा॰ ८.१.४`), **never** across separate clauses or *pādādi* (`श्वेता᳓य वैदर्वा᳓य न᳓मो । न᳓मः श्वेता᳓य वैदर्वा᳓य`, `अपादादौ पा॰ ८.१.१८`), homophonous enclitics (`ते᳓ ते`, `मा᳓ मा` 'do not ... me' under `पा॰ ८.१.१८` / `८.१.१०`), or `<vocative> + <nominative>` across sandhi (`अहिँस-अतिबलः᳓` → `अ᳓-हिँस` voc. `पा॰ ६.१.१९८` + `अति-बलः᳓`).

#### Vocatives (`आमन्त्रित`: `पा॰ ६.१.१९८`, `८.१.१९`, `८.१.७२–७३`)

- **Position determines svara:** Clause/pāda-initial vocatives are *ādyudātta* (`पा॰ ६.१.१९८`); non-initial vocatives are unaccented (`पा॰ ८.१.१९`), except when preceded by a distinct non-co-referential vocative (`पा॰ ८.१.७२`, vs co-referential generic qualifier vocatives `पा॰ ८.१.७३`: `अ᳓ग्ने गृहपते`).
- **Metrical pāda-b/d boundaries:** In unmarked 2-pāda hemistich lines (e.g. 16-syllable anuṣṭubh `न᳓मस् ते अस्तु भगवन् | श᳓त-रश्मे तमो-नुद ।`), count metrical syllables (8/11/12) to catch pāda-initial vocatives (`श᳓त-रश्मे`, `पा॰ ६.१.१९८`), and break lines at pāda boundaries in `विश्वास-प्रस्तुतिः`/`मूलम्` so `auditor`'s `non_initial_61198_vocative` recognizes them.
- **Verify boundary & commentary before restoring:** Always verify actual metrical pāda/clause start before citing `पा॰ ६.१.१९८`, and check local commentary (`"हे ..."`, `"सम्बुद्धौ"`, e.g. `सी᳓रा` per Haradatta `"सम्बुद्धौ चाकारः"`) and `विश्वास-प्रस्तुतिः` (`"!"`) before "restoring" an accent onto a 0-accent pada that may actually be a non-initial vocative (`विष्णो`, `देवि`, `शर्व`, `वृषभ`).

#### Enclitics, *anvādeśa* pronouns, & homophones (`पा॰ ८.१.१८–२३`, `२.४.३२–३४`)

- **Always-unaccented enclitics:**
  - `मे`, `ते`, `त्वा`, `मा`, `नः`, `वः`, `वाम्`, `नौ` (`पा॰ ८.१.२०–२३`, contrasting accented `म᳓म`, `त᳓व`, `तु᳓भ्यम्`, `म᳓ह्यम्`) and `च`, `वा`, `उ`, `ह`, `स्वित्`, `स्म` (`पा॰ ८.१.१८ अनुदात्तं सर्वमपादादौ`) never stand at clause/pāda start — never override enclitic `स्वित्` with rare `*RV*` `स्वि᳓त्`/`स्वि᳙त्` hits.
  - Note also that `वाव` is an attested dual-accent particle (`वा᳓व᳓`, exempted in `validator.find_multi_udatta_padas`).
- ***Anvādeśa* pronouns:** Unemphatic anaphoric `इदम्`/`एतद्` forms lose their accent via `पा॰ २.४.३२ इदमोऽन्वादेशेऽशनुदात्तस्तृतीयादौ` (oblique `अस्य`, `अस्मै`, `अस्मात्`, `अस्मिन्`, `आभ्याम्`, `एभिः`), `पा॰ २.४.३३ एतदस्त्रतसोस्त्रतसौ चानुदात्तौ` (`एतस्मिन्`, `एतस्मात्`, `अत्र`, `अतः`), and `पा॰ २.४.३४ द्वितीयाटौस्स्वेनः` (+ *vārttika*: `एनम्`, `एनेन`, `एनयोः`, `एनत्`).
- **Disambiguate accented homophones:** Never misclassify prohibitive `मा᳓` (`माङ्`, always udātta at clause start or before injunctives / `मे` / `नः` / `मम` / `मा`) vs enclitic `मा` ("me"); demonstrative nom. pl. `ते᳓` (`तद्`) vs enclitic `ते`; or particle `वै᳓` (prevocalic `वा᳓`, `ह वै᳓` — ignore saṁhitā `'वा᳓'` attestations in TB/TK/AV when resolving enclitic `वा`) vs enclitic `वा` ("or").

### 7. Derive & verify pada-level svara (`प्रत्यय-धातु-सुबन्त-समास-स्वरः`)

#### Suffix, root, particle, & augment accents (`प्रत्यय-धात्वागम-स्वरः`)

- **General defaults (`पा॰ ३.१.१–४`, `६.१.१६२`, `फि॰ १.१`, `४.१२–१७`):**
  - Suffixes default to initial udātta (`पा॰ ३.१.३ आद्युदात्तश्च`), except `सुप्` and `पित्` which are anudātta (`पा॰ ३.१.४ अनुदात्तौ सुप्पितौ`), throwing accent onto the root-final vowel (`पा॰ ६.१.१६२ धातोः`: `प᳓चति`, `प᳓ठति`, `ऊर्णो᳓ति`, `गोपाय᳓ति`, `या᳓ति`).
  - Underived *prātipadikas* default to *antodātta* (`फि॰ १.१ फिषोऽन्त उदात्तः`);
  - *nipātas* default to *ādyudātta* (`फि॰ ४.१२`), *upasargas* likewise *ādyudātta* except `अभि᳓` (`फि॰ ४.१३ उपसर्गाश्चाभिवर्जम्`: `प्र᳓`, `उ᳓प`, `अ᳓प`, `प᳓रि`), `एवादीनाम्` *antodātta* (`फि॰ ४.१४`), `चादि`s *anudātta* (`फि॰ ४.१६`), `यथा` *antodātta* at pāda end (`फि॰ ४.१७`), and time `-दा` (`पा॰ ५.३.१५` + `३.१.३`: `सर्वदा᳓`, `एकदा᳓`, `यदा᳓`).

##### It-letter rules (`चित्`/`कितः`/`तित्`/`लित्`/`ञित्`/`नित्`/`रित्`)

- `चित्` (`पा॰ ६.१.१६३ चितः`, `६.१.१६४ तद्धितस्य`): *antodātta* (`घुरच्` `भङ्गुर᳓म्`, `डतमच्` `पा॰ ५.३.९३` `कतमः᳓`, `षच्` `हिरण्य-अक्षः᳓`).
- `कितः` (`पा॰ ६.१.१६५ कितः`): *taddhita* *antodātta* (`फक्` `नाडायनः᳓`).
- `तित्` (`पा॰ ६.१.१८५ तित्स्वरितम्`): suffix-initial *svarita* (`ण्यत्` `कार्य᳙म्`, `चिकीर्ष्य᳙म्`), overridden by `पा॰ ६.१.२१३ यतोऽनावः` (disyllabic `यत्` other than `नाव्य᳙म्` → *ādyudātta*: `चे᳓यम्`, `जे᳓यम्`, `तु᳓ल्य-`) and `पा॰ ६.१.२१४ ईडवन्दवृशंसदुहां ण्यतः` (`ई᳓ड्यम्`, `व᳓न्द्यम्`, `वा᳓र्यम्`, `श᳓स्यम्`, `दो᳓ह्या`).
- `लित्` (`पा॰ ६.१.१९३ लिति`): syllable immediately preceding the suffix (`ल्युट्` `द᳓र्शनम्`, `निर्व᳓चनम्`; `ण्वुल्` `चिकी᳓र्षकः`, `आ-ख्या᳓यिकाः`; `णमुल्` `आ-का᳓शम्`; `तसिल्` `विश्व᳓तः`; `त्रल्` `अ᳓त्र`, `य᳓त्र`; `तल्` `अर्वाचीन᳓ता`) — never cite `पा॰ ६.१.१९३` on non-`लित्` suffixes (`र` `पा॰ ५.२.१०७` + `३.१.३` / `अरच्` `चितः ६.१.१६३` → `शिखरे᳓`, `कन्` `नित् ६.१.१९७`, `घञ्`, `अच्`).
- `ञित्`/`नित्` (`पा॰ ६.१.१९७ ञ्नित्यादिर्नित्यम्`): stem-initial *ādyudātta* (see the bullets below), overridden by `पा॰ ६.१.१५९ कर्षात्वतो घञोऽन्त उदात्तः` (`कर्षः᳓` of *bhvādi* `कृष्`, `पाकः᳓`, `त्यागः᳓`, `रागः᳓`, `दायः᳓`, `धायः᳓`, vs `रा᳓मः`).
  - `तुमुन्` `क᳓र्तुम्`, `क्तिन्` `स्मृ᳓तिः`, `ष्ट्रन्` `सू᳓त्रम्`, `तृन्` `दा᳓ता`, `यञ्` `गा᳓र्ग्यः`, `ईयसुन्` `श्रे᳓यान्`, `श्यन्` `दी᳓प्यमानः`, `संज्ञायां कन्` `म᳓न्थाककः`, `घञ्` `दो᳓षः`
- `रित्` (`पा॰ ६.१.२१७ उपोत्तमं रिति`): penultimate syllable of the word (`अनीयर्` `करणी᳓यम्`, `हरणी᳓यम्`).

- **Unprefixed `निष्ठा` (`क्त`) exceptions:** `पा॰ ६.१.२०५ निष्ठा च द्व्यजनात्` (disyllabic non-`आ`-initial *saṃjñā*: `द᳓त्तः`, `गु᳓प्तः`, `बु᳓द्धः`), `पा॰ ६.१.२०६ शुष्कधृष्टौ` (`शु᳓ष्कः`, `धृ᳓ष्टः`), `पा॰ ६.१.२०७ आशितः कर्ता`, `पा॰ ६.१.२०८ रिक्ते विभाषा`, and `पा॰ ६.१.२०९ जुष्टार्पिते च छन्दसि` (`जु᳓ष्टः`/`जुष्टः᳓`, `अ᳓र्पितः`/`अर्पितः᳓`).
- **`ल-सार्वधातुक` (`तिङ्`, `शतृ`, `शानच्`), `विकरण`, & `अदुपदेश` (`पा॰ ६.१.१८६`):**
  - After `तासि`, `अनुदात्तेत्` roots (`आ᳓स्ते`, `व᳓स्ते`), `ङित्` roots (`सू᳓ते`, `शे᳓ते` — except `ह्नुङ्`/`इङ्`, e.g. `अधीते᳓`), and `अदुपदेश` (`अकारान्तोपदेश`: `शप्`, `यक्`, `श्यन्`, `शः`), `ल-सार्वधातुक` endings/`शतृ`/`शानच्` are anudātta (`प᳓चति`, `भ᳓वामः`, `नि-षी᳓दत्`, `रक्ष्य᳓माणम्`, `दी᳓प्यमानः`, `तुद᳓तः`).
  - Athematic non-`अदुपदेश` classes (`अदादि` `शब्लुक्`, `जुहोत्यादि` `श्लु`, `स्वादि` `श्नु`, `रुधादि` `श्नम्`, `तनादि` `उ`, `क्र्यादि` `श्ना`) keep `पा॰ ३.१.३` on non-`पित्` vikaraṇas/endings (`जुहुमः᳓`, `विधूनुते᳓`, `विद्महे᳓`; `पा॰ ६.१.१८९ अभ्यस्तानामादिः` before vowel-initial non-`इट्` endings `द᳓दति`, `द᳓धति`).
- **Augments & optative `यासुट्`:** Augments are anudātta except `पा॰ ६.४.७१–७२ लुङ्लङ्लृङ्क्ष्वडुदात्तः / आडजादीनाम्` (`अट्`/`आट्` in `लुङ्`/`लङ्`/`लृङ्`: `अ᳓दर्शम्`, `अ᳓विदाम`, `ऐ᳓रयन्त`) and `पा॰ ३.४.१०३ यासुट् परस्मैपदेषूदात्तो ङिच्च` (`कुर्युः᳓`).
- **`मतुप्` & feminine `-ई`:**
  - `पा॰ ६.१.१७६ ह्रस्वनुड्भ्यां मतुप्` (*antodātta* stem ending in short `इ`/`उ`/`ऋ` taking `-मत्-` or `नुट्` shifts udātta onto `मतुप्`: `अग्निमा᳓न्`, `वायुमा᳓न्`, `पशुमा᳓न्`, `नेतृम᳓ती`, `अक्षण्वता᳓` — whereas `-अ` stems taking `-वत्-` preserve the stem's accent via `पा॰ ३.१.४`, e.g. `पुत्र᳓वती`, `स्तोत्र᳓वन्तः`, `धूम᳓वती`, `व᳓सुमान्`, `पु᳓ष्पवान्`);
  - `पा॰ ६.१.२१९–२२१` (`उदुम्बरा᳓वती`, `अजिरवती᳓`, `अहीवती᳓`); feminine `ङीप्` (`३.१.४` anudātta) vs `ङीष्` (`३.१.३` udātta).

#### Case-ending shift in subantas (`विभक्ति-स्वरः`, `पा॰ ६.१.१६८–१८२`)

- **Monosyllabic *antodātta* stems (`पा॰ ६.१.१६८–१६९`):**
  - By `पा॰ ६.१.१६८ सावेकाचस्तृतीयादिर्विभक्तिः`, stems monosyllabic in nom. sg. (`सु`) shift udātta to 3rd–7th case endings (`वाचा᳓`, `वाग्भ्या᳓म्`, `अप्सु᳓`; `वाचः᳓`/`महः᳓` abl./gen. sg. vs `वा᳓चः`/`म᳓हः` nom./acc. pl.);
  - by `पा॰ ६.१.१६९ अन्तोदात्तादुत्तरपदादन्यतरस्यामनित्यसमासे`, non-*nitya* compounds with a monosyllabic *antodātta* final shift optionally (`परम-वा᳓चा` or `परम-वाचा᳓`).
- **Special stems (`पा॰ ६.१.१७०–१७१`):** Vedic `-अञ्च्` stems (`पा॰ ६.१.१७० अञ्चेश्छन्दस्यसर्वनामस्थानम्`: `प्रतीचः᳓`, `दधीचः᳓`) and *antodātta* `ऊठ्`, deictic `इदम्` (`आभ्या᳓म्`, `एभिः᳓`, overcoming `२.४.३२`), `पदादि`, `अप्`, `पुंस्` (`पुंसा᳓`), `रै`, `दिव्` (`पा॰ ६.१.१७१ ऊडिदम्पदाद्यप्पुम्रैद्युभ्यः`) take udātta on all non-*sarvanāmasthāna* endings.
- **Participles & post-consonantal `यण्`/`न्` (`पा॰ ६.१.१७३–१७५`, `१७७`):**
  - Non-`नुम्` `शतृ` (`पा॰ ६.१.१७३ शतुरनुमो नद्यजादी` + `वा॰ बृहन्महतोरुपसंख्यानम्`: `तुदती᳓`, `तुदता᳓`, `प्र-मृशतः᳓`, `बृहते᳓`, `महते᳓`, vs `नुम्` `तुद᳓न्ती` via `८.२.५`);
  - post-consonantal udātta `यण्`/`न्` (`पा॰ ६.१.१७४ उदात्तयणो हल्पूर्वात्` + `वा॰ नकारग्रहणम्`: `कर्त्री᳓`, `कर्त्रा᳓`, `प्रसवित्रा᳓`, blocked for `ऊङ्`/root-`उ`/`इ` by `पा॰ ६.१.१७५ नोङ्धात्वोः` → `ब्रह्मबन्ध्वा᳙` via `८.२.४`); and optional gen. pl.
  - `-नाम्` (`पा॰ ६.१.१७७ नामन्यतरस्याम्`: `अग्नीना᳓म्`/`अग्नी᳓नाम्`, `बहूना᳓म्`/`बहू᳓नाम्`).
- **Blocking exceptions (`पा॰ ६.१.१८२ न गोश्वन्त्साववर्णराडङ्क्रुङ्कृद्भ्यः`):** Blocks `६.१.१६८`/`१७१` for `गो` (`ग᳓वा`, `सु-ग᳓वे`), `श्वन्` (`शु᳓ना`), `अवर्णान्त` pronouns (`ये᳓भ्यः`, `ते᳓भ्यः`, `के᳓भ्यः`), `राज्`, non-Chandas `-अञ्च्`, `क्रुञ्च्`, and monosyllabic `कृत्` nouns (`कृ᳓ता`, `कृ᳓ते`).
- **Gender-homograph & `अन्`-stem disambiguation (`पा॰ ६.४.१३७`):** Never pick the highest-frequency corpus homograph without checking gender/meaning — e.g. neuter `ब्र᳓ह्मन्` ("hymn/creation": `ब्र᳓ह्मणा`) vs masculine `ब्रह्म᳓न्` ("Brahmā/priest": `ब्रह्मा᳓णम्`, instr. `ब्रह्म᳓णा`), or `अ᳓पः` (neut.) vs `अपः᳓` (fem. acc. pl.).
  - In `ब्रह्म᳓न् + टा`, `पा॰ ६.४.१३७ न संयोगाद्वमन्तात्` blocks `अल्लोप`, keeping udātta on `ह्म` (`ब्रह्म᳓णा`, unlike `राज्ञा᳓`/`पथे᳓`).
- **Rare-word sandhi lookup & double sandhi:** When `VedicCorpusCounter` misses a rare word, grep `vedAH*/static/` by stem prefix to catch visarga-lopa forms (e.g. `व्यध्वा᳓या दिशो᳓` in *AV*-Ś 4.40.6 confirming `व्यध्वा᳓म्`); in late/kalpaja texts also recognize sense-driven double sandhi (e.g. `नः + उद᳓रे → नोद᳓रे` 'in our belly').

#### Compound accents (`समास-स्वरः`): Bahuvrīhi & Dvandva

Never apply mechanical `पा॰ ६.१.२२३` *antodātta* or single-member `*MW*` extrapolation blindly:

##### Default *bahuvrīhi* (`पा॰ ६.२.१ बहुव्रीहौ प्रकृत्या पूर्वपदम्`)

- Keeps the *pūrvapada*'s *prakṛtisvara* (see the bullets below), including `स-` (`सहस्य सः` `पा॰ ६.३.८२`, retaining `स᳓-` initial udātta via `पा॰ ६.२.१` — do **not** split non-`सह` *taddhita* stems such as `सरस्यकाः᳓` `पा॰ ३.१.३` into `स-रस्यकाः`!).
  - `हि᳓रण्य-कक्ष्यान्`, `अ᳓यस्-शफान्`, `गन्ध᳓-द्वारान्`, `ए᳓क-नीळम्`, `स᳓र्व-रूपाः`, `अग्नि᳓-वर्णाम्`, `वि᳓ष्णु-क्रान्ते`, `ऊर्ध्व᳓-रेतम्`, `नारायण᳓-परम्`, `शत᳓-बाहुना`, `त्रि᳓-सुपर्णम्`, `पु᳓ष्कर-स्रजा`, `आदित्य᳓-वर्णम्`

##### *Bahuvrīhi* *apavāda*s

- `विश्व` epithets (`पा॰ ६.२.१०६ बहुव्रीहौ विश्वं संज्ञायाम्` *pūrvapada-antodātta*: `विश्व᳓-कर्मणः`, `विश्व᳓-शं-भुवम्`, `विश्व᳓-रूपाय`, `विश्व᳓-आत्मानम्`).
- `नञ्` + `जर`/`मर`/`मित्र`/`मृत` (`पा॰ ६.२.११६ नञो जरमरमित्रमृताः` *uttarapada-ādyudātta*: `अ-ज᳓रः`, `अ-म᳓रः`, `अ-मि᳓त्रः`, `अ-मृ᳓तः`).
- `सु` + `-मन्`/`-अस्` (`पा॰ ६.२.११७ सोर्मनसी अलोमोषसी`: `सु-क᳓र्मा`, `सु-म᳓नाभिः`), `सु` + `क्रत्वादि` (`पा॰ ६.२.११८`: `सु-क्र᳓तुः`, `सु-दृ᳓शीकः`, `सु-प्र᳓तीकः`, `सु-ह᳓व्यः`, `सु-भ᳓गः`), `सु` + disyllabic `आद्युदात्त` in Chandas (`पा॰ ६.२.११९ आद्युदात्तं द्व्यच् छन्दसि`: `सु-धु᳓रान्`, `सु-सो᳓मया`, `स्व᳓श्वः`, `सु-र᳓थः`),
  - and `सु` + `वीर`/`वीर्य` (`पा॰ ६.२.१२० वीरवीर्यौ च`: `सु-वी᳓रः`, `सु-वी᳓र्यस्य`).
- Remaining `नञ्`/`सु`/`बहु` *bahuvrīhi*s (`पा॰ ६.२.१७२ नञ्सुभ्याम्` *antodātta*: `अक्रतु᳓म्`, `अनन्त᳓म्`), with `-कप्` (`पा॰ ६.२.१७३ कपि पूर्वम्` `अ-कुमारी᳓कः`; `पा॰ ६.२.१७४ ह्रस्वान्तेऽन्त्यात् पूर्वम्` `अ-य᳓वकः`, `सु-य᳓वकः`), and `बहु` abundance (`पा॰ ६.२.१७५ बहोर्नञ्वदुत्तरपदभूम्नि`: `बहु-व्रीहिः᳓`, `बहु-ज᳓रः`, `बहु-य᳓वकः`).
- *Svāṅga* `-अक्ष`/`-सक्थ` (`पा॰ ५.४.११३ + ६.१.१६३` `षच्` *antodātta*: `हिरण्य-अक्षा᳓न्`, `विश्व-अक्ष᳓म्`, `विरूप-अक्ष᳓म्`, `सहस्र-अक्ष᳓स्य`); `-मुख` blocked after *avyaya*/etc. (`पा॰ ६.२.१६८`: `विश्व᳓तः-मुखः`, `अधो᳓-मुखम्`, `प्रत्य᳓ङ्-मुखाः`);
  - optional *antodātta* on `द्वि`/`त्रि` + `पाद्`/`दत्`/`मूर्धन्` (`पा॰ ६.२.१९७ द्वित्रिभ्यां पाद्दन्मूर्धसु बहुव्रीहौ`: `द्वि᳓-पात्`/`द्वि-पा᳓त्`, `द्वि᳓-मूर्धा`/`द्वि-मूर्धा᳓`).

##### Dual-udātta `वनस्पत्यादि`, `देवताद्वन्द्व`, & Tripādī pluta (`पा॰ ६.२.१४०–१४२`, `८.२.८२/८४/९७`, `८.२.१`)

- `पा॰ ६.२.१४० उभे वनस्पत्यादिषु युगपत्` (`ब्र᳓ह्मणस्-प᳓तिः`, `बृ᳓हस्-प᳓तिः`);
- `पा॰ ६.२.१४१ देवताद्वन्द्वे च` (`इ᳓न्द्रा-सो᳓मा`, `इ᳓न्द्रा-व᳓रुणा`, `इ᳓न्द्रा-बृ᳓हस्-प᳓ती`), blocked when the second member is *anudāttādi* except `पृथिवी`/`रुद्र`/`पूषन्`/`मन्थिन्` (`पा॰ ६.२.१४२ नोत्तरपदेऽनुदात्तादावपृथिवीरुद्रपूषमन्थिषु`: `इन्द्राग्नी᳓`, `इन्द्रवायू᳓` vs `द्या᳓वा-पृथिवी᳓`, `सो᳓मा-रुद्रा᳓`).
- Likewise, Tripādī pluta udātta (`पा॰ ८.२.८२ वाक्यस्य टेः प्लुत उदात्तः`, `८.२.८४ दूराद्धूते च`, `८.२.९७ विचार्यमाणानाम्`) is *asiddha* to `पा॰ ६.१.१५८` via `पा॰ ८.२.१ पूर्वत्रासिद्धम्`, so **both** the lexical udātta and the final pluta udātta legally co-occur in the same word (see the bullets below).
- **Never** flag pluta dual-udātta as `अनेकोदात्त-दोषः पा॰ ६.१.१५८` or split the word around `३`.
  - `उपस्थे᳓या᳓३ः` TS 1.5.9 — Bhaṭṭabhāskara: *"ततस्तस्यासिद्धत्वात् कृदुत्तरपदप्रकृतिस्वरत्वम् ... तेन द्वयोरुदात्तयोश्श्रवणं भवति"*; `सम्-स्था᳓प्या᳓३म्` MS 1.8.7/3.7.9; `अभि-घा᳓र्या᳓३ः` MS 1.10.20; `प्रा᳓श्या᳓३म्` TB 1.3.10; `गा᳓र्हपत्या᳓३म्` MS 1.8.5; `अ᳓ग्ना᳓३इ प᳓त्नीवा᳓३न्` TS 1.4.27/MS 1.3.29; `ब्र᳓ह्मा᳓३न्` MS 2.6.12

#### Compound accents (`समास-स्वरः`): Avyayībhāva, Tatpuruṣa, Kṛdanta, & Chandas

- **Avyayībhāva apavādas:** Default *avyayībhāva* follows `पा॰ ६.१.२२३` unless overridden by `पा॰ ६.२.१२१ कूलतीरतूलमूलशालाऽक्षसममव्ययीभावे` (*uttarapada-ādyudātta*: `परि-कू᳓लम्`, `उप-शा᳓लम्`, `उप-अ᳓क्षम्`, `सु-ष᳓मम्`, `वि-ष᳓मम्`) or `पा॰ ६.२.३३ परिप्रत्युपापा वर्ज्यमानाहोरात्रावयवेषु` (*pūrvapada-prakṛtisvara*: `प्र᳓ति-पूर्वाह्णम्`, `अ᳓प-त्रिगर्तम्`).

##### *Tatpuruṣa* *pūrvapada-prakṛtisvara* (`पा॰ ६.२.२`, `१८–१९`, `२२`, `३८`, `४६–५०`)

- `पा॰ ६.२.२ तत्पुरुषे तुल्यार्थतृतीयासप्तम्युपमानाव्ययद्वितीयाकृत्याः`: `तुल्यार्थ` (`तु᳓ल्य-श्वेतः`), `तृतीया` (`शङ्कुला᳓-खण्डः`), `सप्तमी` (`अक्ष᳓-शौण्डः`), `उपमान` (`हंस᳓-गद्गदा`), `अव्यय` including `नञ्` (`अ᳓-ब्राह्मणः` *ādyudātta* in *tatpuruṣa* vs `६.२.१७२` *antodātta* in *bahuvrīhi*; `प्र᳓-कृतः`), `द्वितीया` (`मुहूर्त᳓-सुखम्`), and `कृत्य` (`भोज्य᳙-लवणम्`, `पानी᳓य-शीतम्`).
- Named *pūrvapada* rules: `पा॰ ६.२.१८ पत्यावैश्वर्ये` (`गण᳓-पतिः`, `गृह᳓-पतिः`) vs `पा॰ ६.२.१९ न भूवाक्चिद्दिधिषु` (`भूपतिः᳓`, `वाक्पतिः᳓`, `चित्पतिः᳓`, `दिधिषूपतिः᳓`); `पा॰ ६.२.२२ पूर्वे भूतपूर्वे` (`कृत᳓-पूर्वम्`, `आढ्य᳓-पूर्वः`); `पा॰ ६.२.३८ महान् व्रीह्यपराह्णगृष्टीष्वासजाबालभारभारतहैलिहिलरौरवप्रवृद्धेषु` (`महा᳓-व्रीहिः`, `महे᳓ष्वासः`, `महा᳓-भारः`).
- Before `क्त` / `त`-initial `नित्` `कृत्`: `पा॰ ६.२.४६ कर्मधारयेऽनिष्ठा` (`श्रे᳓णि-कृताः`, `निध᳓न-कृताः`), `पा॰ ६.२.४७ अहीने द्वितीया` (`कष्ट᳓-श्रितः`, `ग्रा᳓म-गतः`), `पा॰ ६.२.४८ तृतीया कर्मणि` (`अहि᳓-हतः`, `वज्र᳓-हतः` — also overrides `६.२.४९`/`६.२.१३९` when the `क्त` carries an upasarga: `व᳓रुण-संमिताः`, `सह᳓स्र-संमितः`),
  - `पा॰ ६.२.४९ गतिरनन्तरः` for `गति + क्त` broadly — both transitive *karmaṇi* and intransitive *kartari* (`आ᳓-गतः`, `वि᳓-नतः`, `प्र᳓-गतः`, `प्र᳓-सूता`, `नि᳓र्मुक्तः`, `प्र᳓-ओतः`, `स᳓म्-युक्तम्`, `च्वि`/`ऊर्यादि` `सरली᳓-कृतम्`; stacked *gatis* keep the *adjacent* inner `गति`'s accent: `अभि-आ᳓-गतः`, `सम्-आ᳓-युक्तम्`, `सम्-आ᳓-हितः`, never `३.१.३`/`६.२.१४४`/`फि॰ १.१`),
  - and `पा॰ ६.२.५० तादौ च निति कृत्यतौ` for non-`-अत्` `त`-initial `नित्` `कृत्` (`तृन्` `प्र᳓-कर्ता`, `तुमुन्` `प्र᳓-कर्तुम्`, `क्तिन्` `प्र᳓-सूती`/`प्र᳓-सूत्यै`, `स᳓म्-ऋद्धीः`, `नि᳓र्-ऋतिः` — never cite `६.२.४९` or `उणादिप्रत्ययस्वरः` for `क्तिन्`, and never apply `६.२.५०` to `पाकन्` `प्रजल्पा᳓कः` or `तुन्` `आगन्तुः᳓`).

- ***Tatpuruṣa* *uttarapada-ādyudātta* (`पा॰ ६.२.१२२–१२५`, `१३२`):** `द्विकं᳓सः` (`६.२.१२२`), `ब्राह्मण-शा᳓लम्` (`६.२.१२३` neut.), `सौशमि-क᳓न्थम्` (`६.२.१२४` neut.), `राज-पु᳓त्रः` (`६.२.१३२`).
- **`गतिकारकोपपदात् कृत्` (`पा॰ ६.२.१३९`) & Paribhāṣā 28:**
  - *Kṛdanta* *uttarapada* keeps its `कृत्` *prakṛtisvara*, including two-layer `[कारक + [गति + कृत्]]` (`कृद्ग्रहणे गतिकारकपूर्वस्यापि ग्रहणम्`): `ल्यु`/`ल्युट्` `पा॰ ६.१.१९३ लिति` (`इध्म-प्रव्र᳓श्चनः`, `वाल-ब᳓न्धनः`, `अघ-म᳓र्षणः`, `अमृत-उपस्त᳓रणम्`, `अमृत-अपिधा᳓नम्`, `द्वार-पिधा᳓नः`, `कल-विक᳓रणाय`; `च्वि` `स्वादूक᳓रणम्` `पा॰ १.४.६१`);
  - `ण्वुल्` `पा॰ ६.१.१९३ लिति` (`आ-ख्या᳓यिकाः`, `अधि-आ᳓यकः` — never `३.१.३`!); `णिनिः` `पा॰ ३.१.३` (never `नित्`!; Vedic `-वादिन्` `पा॰ ३.२.७८ + ३.१.३ + ६.२.१३९` retains `-दि᳓-` rather than classical `पा॰ ६.२.७९ णिनि` ādyudātta: `लोक-धारि᳓णी`, `अन्ते-वासि᳓नम्`, `उच्चैर्-वादि᳓`, `ब्रह्म-वादि᳓नः`, `प्रिय-वादि᳓नम्`);
  - `क्विप्` (`अग्र-भु᳓क्`, `पुण्य-कृ᳓तः`); `ण्यत्` `पा॰ ६.१.१८५ तित्स्वरितम्` (never `६.१.२१३ यतोऽनावः`!: `भिक्षा-चर्य᳙म्`, `उप-आस्य᳙म्`); `क्वसु`/participles (`सव्ँ-विदानः᳓`, `शत्रु-ह᳓त्यै`, `गुरु-तल्प-गः᳓`, `पुरमद्ध्य-सँस्थ᳓म्`, `सद्यो-जात᳓म्`); `शतृ` before `ङीप्`/vowel *sup* (`पा॰ ६.१.१७३`: `प्र-मृशतः᳓`);
  - active *divādi* `श्यन्` (`पा॰ ३.१.६९, ६.१.१९७`: `दी᳓प्यमानः`, never `यक् पा॰ ३.१.६७`); `संज्ञायां कन्` (`पा॰ ५.३.७५ + ६.१.१९७`: `म᳓न्थाककः`, never `कन् पा॰ ३.१.३`).

##### `६.२.१३९` *apavāda*s, default `६.१.२२३`, & Vedic `६.२.१९९`

- `पा॰ ६.२.१४४ थाथघञ्क्ताजबित्रकाणाम्` (`क्थन्` `सुनीथः᳓`, `अवभृथः᳓`; `घञ्` `प्र-बोधः᳓`; `अच्` `प्र-क्षयः᳓`; `अप्` `प्र-लवः᳓`; `इत्र` `प्र-लवित्र᳓म्`; `क` `जीवन-प्रदः᳓`, `निधि-गोपः᳓`; and `क्त` only where `६.२.४९` does not apply — non-`गति`/non-adjacent/bhāva: `पराङ्-गताः᳓`, `आतप-शुष्कः᳓`, `दूराद्-आगतः᳓`);
  - `पा॰ ६.२.१४५ सूपमानात् क्तः` (`सु-तृप्त᳓म्`); `पा॰ ६.२.१५० अनो भावकर्मवचनः` (`अति-आशना᳓त्`, `वेद-अनुवचन᳓म्`); `पा॰ ६.२.१५१` (`छन्दो-व्याख्यान᳓म्`, `गो-स्थान᳓म्`); `पा॰ ६.२.१९१ अतेरकृत्पदे` (`अति-बलः᳓`, `अत्यङ्कुशः᳓`); `पा॰ ६.२.१६०` (`नञ्` + `कृत्य`: `अनाधृष्यः᳓`).
- Non-*kāraka* *karmadhāraya* (`परम-कारक᳓म्`), *śeṣa-ṣaṣṭhī* (`देवदत्त-कारकः᳓`), and *dvandva* without apavāda follow `पा॰ ६.१.२२३ समासस्य` (`अन्न-पाने᳓`, `इष्टा-पूर्त᳓म्`, `विश्वाधि᳓कः`, `सन्न्यास-योगा᳓त्`, `ज्योतिर्-आत्मा᳓`).
- Vedic overrides (`पा॰ ६.२.१९९ परादिश्छन्दसि बहुलम्` — *"परादिश्च परान्तश्च पूर्वान्तश्चापि दृश्यते। पूर्वादयश्च दृश्यन्ते व्यत्ययो बहुलं ततः"*): e.g. `अञ्जि-स᳓क्थम्`, `लोमश-स᳓क्थौ`, `ऋजु-बा᳓हुः`, `वाक्-प᳓तिः`, `चित्-प᳓तिः`.

#### Single-accent & non-zero-accent invariants (`पा॰ ६.१.१५८`) & automated audits

##### No zero-accent non-nighāta padas

- Every Sanskrit pada carries **one** accent (`᳓` or `᳙`, or two under `पा॰ ६.२.१४०–१४२`) unless de-accented by an explicit Pāṇinian rule cited in its provenance (see the bullets below).
  - `पा॰ ८.१.२८` main-clause `तिङन्त` with any `गति` split off as its own accented pada, `पा॰ ८.१.१८–२३` enclitics, `पा॰ ८.१.१९` non-initial vocatives such as `देवि`, `शर्व`, `वृषभ`, `पा॰ ८.१.३` *āmreḍita*, `पा॰ ८.१.७०–७१` *gati*, `पा॰ २.४.३२–३४` *anvādeśa* `अस्य`, `एतस्मिन्`, `एनम्`
- **Never** leave a *subanta*, *kṛdanta*, compound, adverb, or main-clause *upasarga* with 0 accents (`प्र-सूती → **प्र᳓-सूती**`, `जात्यै → **जा᳓त्यै**`, `दन्तिः → **दन्तिः᳓**`, `स्तब्धः → **स्तब्धः᳓**`, `महा-ज्ञेयम् → **महा-ज्ञेय᳓म्**`, `प्र → **प्र᳓**`), **never** leave `→ **?**` unresolved, and **never** rubber-stamp an unaccented or unanalyzed form as `(आरण्यक-पाठः (अनाम्नातम्))`.
- Watch for word-initial udāttas hidden in `पा॰ ८.२.५` *ekādeśa* with the prior word (`नाति॑भवे` = `न᳓` + `अ᳓ति-भवे`, `वि॒तस्त॒या ऽऽर्जी॑कीये` = `वित᳓स्तया` + `आ᳓र्जीकीये`) or lost behind a prior word's dependent `॑` in corrupt prints (`तं प्र॑पद्यामि`, `सोऽक्ष॑रः`, `कि॒ञ्चिज्ज॑गत्य॒स्मिन्`).

- **No unresolved multi-udātta padas:**
  - Resolve every multi-udātta compound via the rules above rather than leaving `**?**`, checking whether `to_US_accents` duplicated an *ekādeśa* udātta across internal vowel sandhi (`विश्वा᳓त्मन्` → `विश्व᳓-आ᳓त्मानम्`, `सप्ता᳓र्चिषः` → `सप्त᳓-अर्चि᳓षः`) or misread missing `॒` marks in printed `मूलम्`.
  - Where printed `मूलम्` has a spurious dual udātta on a non-`६.२.१४०` stem (`म᳓न्थाककः᳓`), resolve to the single Pāṇinian accent (`म᳓न्थाककः`) rather than inventing `पा॰ ३.१.३`.

##### Never rubber-stamp blind `अनाम्नातम् (अनुमानम्)` syllable-0 guesses

- Unaccented prose/mantra drafts (e.g. KS) often place a placeholder udātta on syllable 0 (`हा᳓तव्या`, `व्र᳓ष्टव्यः`, `अ᳓नु-अव-इत्य`, `अ᳓भिप्रयायी`, `गृ᳓हवान्`, `क्षियते`).
- Always **recompute** the true accent via `padapatha_fixer.recover_padapatha_provenance` in strict priority order: (1) exact/orthographic `VedicCorpusCounter` counts (falling back to sister KYV `*MS*` when major corpora lack a KS guess), (2) `UnifiedVedicLexicon` (`*MW*`/`*Macdonell*`/`*Lanman*`/`*Whitney*`),
  - (3) unambiguous Pāṇinian suffix rules (see the bullets below) **before** generic samāsa rules, (4) bare-stem `count_with_stem` (`n_syl >= 3`), and (5) guarded `shatapatha_solver` derivations — guarding `-ते` `तिङन्त`/`शतृ` homographs (`क्षियते` finite verb vs dative `क्षियते᳓` `पा॰ ६.१.१७३`), unprefixed `तृन्` only (`not prefixes`), and active *divādi* `श्यन्` (`दी᳓प्यमानः`) vs passive `यक्`.
  - `[तट]व्य` `तव्यत् पा॰ ६.१.१८५`, `अनीयर् पा॰ ६.१.२१७`, `ल्यप् पा॰ ६.१.१९३` including hyphenated multi-upasarga forms, `क्त्वा पा॰ ३.१.३`, `इमनिच् पा॰ ५.१.१२२`, `त्व पा॰ ३.१.३`, `ईयसुन् पा॰ ६.१.१९७`, `णिनिः पा॰ ३.१.३ + ६.२.१३९`, `यथा- पा॰ ६.२.२`, passive `यक् पा॰ ३.१.६७`, `मतुप् पा॰ ३.१.४`/`६.१.१७६`

##### Reusable bulk repair toolkit (`doc_curation::sanskrit::accent::padapatha_fixer`)

- Before writing ad-hoc repair scripts, run the validator-gated Rust repair pipeline (`padapatha_fixer::repair_padapatha_directories` / `repair_padapatha_document`, see the bullets below).
  - backed by `PadapathaRepairStats`, `repair_padapatha_document`, and `repair_padapatha_directories`, mirroring the backfill tooling with balanced-`<details>` & non-regression hard/soft gating plus optional `--prefill-root` `surgical_prefill_transitive` refresh
  - `--validate-modified-only` skips `_count_padapatha_issues` on unchanged files while preserving full `<details>` balance and before/after non-regression gating on modified files
- It composes the idempotent `js_include`-safe helpers in order: `strip_scribal_colophons`, `repair_broken_splits_and_dropped_accents` (+ `find_mula_accent_on_word`, `ँ→ं`-normalized *savarṇa-dīrgha*/*guṇa*/*yaṇ*/*visarga* internal-sandhi compound rejoins gated by `find_unlicensed_unaccented_padas`,
  - `अ᳓वकान्`/`बर्स्वैः᳙`/`चास्मिं᳓ल्` verified split fixes, `८.१.१९` vocative chains, and `count_with_stem`-backed `M/N` count preservation during dropped-accent restoration so non-initial vocatives like `सजाताः` remain guarded), `repair_amredita_bullets` (`पा॰ ८.१.३`), `repair_spurious_trailing_visarga`, `repair_abhinihita_te_svarita`,
  - `repair_padapatha_markdown` (dual-accent hyphenation, `repair_sandhi_leaks`, `repair_asya_tinanta_misapplied`, `repair_unlicensed_anudatta_bullets` with `VEDIC_UNLICENSED_FINITE_VERBS` / `SAFE_UNLIC_VOCATIVES` / `SAFE_ANVADESHA_2432` / `SAFE_ENCLITIC_8118`, optional `repair_non_initial_accented_vocatives`),
  - `recover_padapatha_provenance` (see the bullets below), and final `sync_padapatha_and_vp_summary_counts`.
  - per-block śākhā-aware corpus exclusion via `_resolve_block_corpus_tag` so embedded `मैत्रायणीयम्`/`काठकम्` blocks exclude `MS`/`KS` instead of the host directory's tag, surface-normalizing external sandhi leaks such as `-ूंर्→-ून्` `पा॰ ८.३.९`, `-न्न्→-न्` `पा॰ ८.३.३२`, `-ेभ्यो→-ेभ्यः` `पा॰ ६.१.११४`, `-स्→-ः`
  - guarded `तितः स्वरितम् पा॰ ६.१.१८५` vs `-ई᳓`/yaṇ kṣaipra `पा॰ ८.२.४`, Devanagari `अन्-`/`अ-` nañ splitting, and corpus-corroborated `पा॰ ६.२.१–२`/`६.२.४९–५०`/`६.२.१३९`/`६.१.२२३`
- Always dry-run with `--sample-diffs` and spot-check sampled unified diffs before applying.

##### Traditional padapāṭha `स्वर-व्युत्पत्तिः` blocks (`doc_curation::sanskrit::accent::vyutpatti`)

- Directly beneath every traditional padapāṭha block (`पद-पाठः` / `पदपाठः` / `पदपाठः - <Śākhā>` in Śākala, Śaunaka, Taittirīya, VS-M, VS-K),
  - maintain an idempotent `<details><summary>स्वर-व्युत्पत्तिः</summary>` (or `स्वर-व्युत्पत्तिः - <Śākhā>` for differing padas of secondary hosted traditional padapāṭhas).
  - List every pada in sequential US notation as `- <us_pada> (<brief verified Pāṇinian/Uṇādi/Phiṭ rule>)` when derivable, and bare `- <us_pada>` (no comment) for *avyutpanna* padas.
  - Never pad with generic `फिषोऽन्तः फि॰ १.१`; every emitted rule must predict the exact attested syllable accent.
- Svara `.babylon` dicts (`padasvara` and `prakRti-svara` via `padasvara_common.collect_corpus_svara_derivations`) automatically aggregate all unique derivations per word/stem into an `<i>व्युत्पत्तिः:</i> ...` line.

##### Mandatory deterministic validation & cross-repo sync

- Always run **both** `doc_curation::sanskrit::accent::validator` (`src/sanskrit/accent/validator.rs`) (`validate_accented_markdown` / `validate_paired_vp_and_tk`, enforcing header counts, `पा॰ ६.१.१५८` non-zero accents, no `→ **?**`,
  - no unsplit `पा॰ ८.१.२८` `upasarga + tiṅanta` including nominal homograph guards, no `split_combining_after_markup` / malformed bolding, and commentator attribution) **and** `doc_curation::sanskrit::accent::auditor` (see the bullets below).
  - `audit_directory_trees`, or CLI `doc-curation accent audit <dirs...> --with-reconciler`, which runs `validator` + `reconciler` plus heuristics for false commentator stamps, `पा॰ ८.२.४` *yaṇ*-svarita placement, *ekādeśa* multi-accent arrows
  - non-initial `पा॰ ६.१.१९८` vocatives, `MW`-only arrows, `मूलम्` svarita misreads, false compounds, `bare_inherited_padapatha_ref`, `false_corpus_citation`, `weak_rv_av_override`, `missing_yv_corpus_counts`, `known_false_svara_antipattern`, and `vp_includes_tiikaa` nesting — on large trees
  - pre-filter candidate files via `rg -l` before `--with-corpus-counter` scans
- Never include `sarvASh_TIkAH/` or embed `पद-पाठः (यान्त्रिकः)` blocks inside `vishvAsa-prastutiH/` files.
- `vedAH_yajuH/static` and `vedAH_yajuH/content` can be separate git repos.
- After editing included `static/` files, refresh downstream prefilled containers (`website` skill, `surgical_prefill_transitive` with `only_if_prefilled=True`; distinguish śākhā-specific `पद-पाठः` headers like `SB-M` vs `SB-K`).
- Whenever an accent, split, or textual error is fixed in **any** corpus, also propagate the fix across de-novo accented corpora & de-novo `पद-पाठः (यान्त्रिकः...)` blocks and regenerate the affected svara `.babylon` dictionaries + local caches (see *Cross-corpus propagation & svara-dictionary regeneration* below).

#### Attestation priority, Taittirīya normalization, & multi-accent homographs

- **Prefer attested Vedic forms over extrapolation:** Prefer attested forms (`*TS*`, `*RV*`, `*TB*`, `*TK*`, `*AV*`, `*SB-M*`, `*SB-K*`, legacy `*ŚB*`, `*VS-M*`, `*VS-K*`, legacy `*VS*`, `*KS*`, `*MS*` — **never** use `*TA*` Taittirīya Āraṇyaka or `*EK*` Ekāgnikāṇḍa as sources since their traditional svara-s are dubious) over `*MW*` stem extrapolation.

##### Normalize Taittirīya & guard weak overrides

- Normalize Taittirīya anunāsika (`व्ँ`/`य्ँ`/`ल्ँ` ↔ `ं`) when matching against `*TS*`/`*TB*`, and never cite bare unverified `*CORPUS*` tags (`NEW` 0 hits while `OLD` is attested),
  - override a valid single-accent or YV-attested `OLD` form with weak (`<=2`/bare) non-Pāṇinian `*RV*`/`*AV*` hits (`यमत् → **य᳓मत्**`, `स्वि᳓त्`, `व᳓धीत्`, `वो᳓चः`), or override it with an unattested `*MW*` homograph stem.

##### Disambiguate multi-accent homographs explicitly

- Whenever a pada or stem has **multiple genuine lexical, inflectional, or śākhā accents** (see the bullets below), select the accent required by context/commentaries and **list the alternative accent(s) inside the parentheses**,
  - stating why the chosen form is preferred (sense, gender, case, *vigraha*, or recension — e.g. `- वे᳓द᳓म् → **वे᳓दम्** (श्रुत्यर्थे वे᳓दम् आद्युदात्तम् श्रेयः, वृषादिः पा॰ ६.१.२०३, *AV*, *RV* वे᳓दः, *TB*; दर्भमुष्टौ धने वा वेद᳓म् अन्तोदात्तम्, *TS* वेदः᳓, *MW*)`).
  - `वे᳓द` 'Śruti/knowledge' `पा॰ ६.१.२०३` vs `वेद᳓` 'darbha-muṣṭi/wealth' `घञ्`; `ध᳓र्म` 'sacred duty/law' vs `धर्म᳓` 'bearer'; `ब्र᳓ह्मन्` neut. 'Brahman/Veda' vs `ब्रह्म᳓न्` masc. 'Brahmā/priest'; `अ᳓न्तक` 'Death/ender' vs `अन्तक᳓` 'border'; `म᳓हः` neut. 'greatness/light' vs `महः᳓` oblique of `मह्` `पा॰ ६.१.१६८`
  - `वा᳓चः`/`रा᳓यः`/`दि᳓शः`/`ऊ᳓र्जः` nom./acc. pl. vs `वाचः᳓`/`रायः᳓`/`दिशः᳓`/`ऊर्जः᳓` gen./abl. sg. `पा॰ ६.१.१६८`; `वैदेहः᳓` `अण्` 'of the bodiless' vs `वै᳓देहः` `अञ्` 'king of Videha'; `सह᳓` adv. vs `स᳓हः` neut.; `सु-कृत᳓म्` adj. `पा॰ ६.२.१४५` vs `सु᳓-कृतम्` neut. `पा॰ ६.२.२`

## Local hyphenation & specialist models (only when specifically requested)

**Recommendation (`doc_curation/llm/proofreader/README.md`):** Use local `doc-curation hyphenate` (`doc_curation::sanskrit::hyphenator`, `distill/README.md`) for fast clean-text hyphenation of US-accented `विश्वास-प्रस्तुतिः` (`᳓`/`᳙` preserved losslessly).

- Use `Qwen3-14B` (`proofread_text` when OCR cleanup & discourse clause breaks are also needed, or `accent_helper` below only when specifically requested as a RAG-grounded `पद-पाठः` draft assistant).

**Mandatory random quality check & redo:** Whenever `hyphene`, `accent_helper`, `reconciler`, or `proofread_text` is run:

1. Randomly spot-check sampled mantra clusters: commentary glosses, `पा॰ ६.१.१५८` / `६.२.*` / `८.१.२८` / `८.२.४–६`, compound splits, and `[[OLD|NEW]]` spans.
2. Also run `sandhi_check`, `validator`, and `auditor` (`doc-curation accent audit <dirs...> --with-reconciler`).
3. Redo any flawed padas or blocks directly.

### Distilled local SLP1 neural hyphenator (`doc_curation::sanskrit::hyphenator::hyphene`)

- Used automatically by `doc_curation::sanskrit::accent::samasa::decompose_samasa_for_padasvara` (see the bullets below), and can be called directly (`hyphene(vp_text, true)` or `doc-curation hyphenate`) on CPU in `~3–16 ms`/sentence.
  - alongside `<2 ms` memory-mapped FST lexicon lookup in `src/sanskrit/hyphenator/` and `src/sanskrit/accent/samasa.rs` (pure Rust via `ort` and `fst`).

2. **Fine-tuned `Qwen3-14B` LoRA `पद-पाठः (यान्त्रिकः)` draft assistant (`doc_curation::llm::proofreader::accent_helper`, only when specifically requested):**
   - Grounds `doc_curation/data/models/qwen3-14b-sanskrit-lora/` (`~46.5%` draft char similarity) with retrieved `*RV*`/`*TS*`/`*AV*`/`*MW*` Babylon candidates.
   - Always run the deterministic sandhi/accent validators afterward (`sandhi_check::verify_mantra_sandhi`, `validator::validate_accented_markdown`, `reconciler::reconcile_markdown_blocks`, `auditor::audit_directory_trees`).
