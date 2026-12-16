---
name: rAmAnujIyam
description: Answers Viśiṣṭādvaita / rAmAnujIyam doctrine questions from our local collection (`~/gitland/vishvAsa/rAmAnujIyam/content/tattvam`, `static/tattvam`) — especially Lakṣmī questions (puruṣakāra/upāya; śarīra/prakāra/apr̥thak-siddha viśeṣaṇa; whether Nārāyaṇa is Lakṣmī's śarīri), grounded per work in Puruṣakāra-mīmāṃsā, Maṇidīpikā, Tattva-siddhāñjana and Lakṣmī-upāyatva-dīpa. Use for any rAmAnujIyam tattva, śākhā-lineage (venkaṭanātha/ahobila/parakāla, lokācārya), or puruṣakāra/prapatti question about this collection.
---

# Skill: rAmAnujIyam

Answer Viśiṣṭādvaita doctrine questions from the local rAmAnujIyam collection first. Quote the Sanskrit actually present in the files (with file path), per work, before generalizing about "the Viśiṣṭādvaita view" — later masters in different śākhās do not always gloss a term the same way.

## 1. Where the collection lives

- **Root:** `~/gitland/vishvAsa/rAmAnujIyam/` — the shorthand `rAmAnujIyam/content/tattvam` is relative to the `vishvAsa` repo, not to `~/gitland` (there is no `~/gitland/rAmAnujIyam`).
- **Doctrine texts:** `content/tattvam/`; shared/commentarial blocks also under `static/tattvam/`.
- **Branch (śākhā) layout under `content/tattvam/`:** `venkaTa-nAtha-shAkhA/` (with sub-branches such as `ahobila-shAkhA/`, `para-kAla-shAkhA/`), `lokAchArya-shAkhA/`, `rAmAnujaH/`, `yAmunaH/`, `nAthamuniH/`, `shAnkhAntarANi/`, `misc/`, `parichaya-sanxepAH/`. A work's śākhā placement is itself a doctrinal signal — name it when reporting a position.
- **User's own notes (विश्वासः):** `content/tattvam/venkaTa-nAtha-shAkhA/vishvAsaH/` — working notes. Check here for the user's own framing of any tattva question.
  - `pramANAni/` (pramāṇa notes): `brahma-sUtrANi`, `nArAyaNaH`, `nirguNAdi`, `advaita-mahAvAkyArthaH`, etc.
  - `prameyAH/` (prameya notes): `devAH`, `jIvAnAM_sheShatvam`, `jaDatva-chetanatve`, `tattva-sankhyAnam`, `viShNu-pAramyam`.
  - `vAdaH/` (vāda/bheda notes).
  - Distinguish these notes (including `+++` queries and विश्वास-टिप्पनी layers) from the source mūla texts.
- **File naming:**
  - Hugo storage names use a Harvard-Kyoto-flavoured transliteration (`puruSha-kAra-mImAMsA`, `laxmy-upAyatva-dIpaH`, `sh`).
  - Page titles/frontmatter and block summaries are usually in Devanagari (`+पुरुषकार-मीमांसा`).
  - Search in **both** scripts (see §4).

## 2. Key works for Lakṣmī / puruṣakāra / upāyatva questions

| Siglum | Work | Author | Local path / notes |
|---|---|---|---|
| PM | *Puruṣakāra-mīmāṃsā* | Śrīman Nārāyaṇa Muni | `content/tattvam/venkaTa-nAtha-shAkhA/ahobila-shAkhA/14-ahobila-nArAyaNa-muniH/puruSha-kAra-mImAMsA/` |
| MD | *Maṇidīpikā* | Śrīśaileśa, commentary on PM | `श्रीशैलेशः` layer inside PM's `sarva-prastutiH.md` |
| TS | *Tattva-siddhāñjana* | Sākṣāt Svāmi (Vedānta Rāmānuja Mahādeśika) | `content/tattvam/venkaTa-nAtha-shAkhA/sAxAd-vedAnta-rAmAnujaH/shrI-tattva-siddhAnjanam/_index.md` |
| LUD | *Lakṣmī-upāyatva-dīpa* | Śrīnivāsa Parakāla Mahādeśika, with the exposition of Śrīvatsāṅka | `content/tattvam/venkaTa-nAtha-shAkhA/para-kAla-shAkhA/1737-shrInivAsa-yatiH/laxmy-upAyatva-dIpaH.md` |

Notes per work:

- **PM:** the folder has `mUlam.md`, `sarva-prastutiH.md`, `excerpts.md`.
- **MD:**
  - There is no separate file; it is the `श्रीशैलेशः` layer in PM's `sarva-prastutiH.md` (same folder as PM; e.g. on vv. 28–29 and 49).
  - Report PM and MD separately.
- **TS:**
  - `_index.md` holds the full text with frontmatter/prefaces; TOC ch. 10 शरीरित्वोपादानत्वादि.
  - Do not confuse with Vedānta Deśika's `nyAya-siddhAnjanam`.
- **LUD:**
  - Note `laxmy-`, not `lakShmy-`, in the storage name.
  - Distinguish mūla from Śrīvatsāṅka's exposition.

For other tattva questions, start from the author's śākhā folder named above and, for shared commentarial material, `static/tattvam/`.

## 3. Lakṣmī / Śrī (श्री)

**Key note-file for Śrī:** `content/tattvam/venkaTa-nAtha-shAkhA/vishvAsaH/prameyAH/devAH.md` («देवाः» — the user's विश्वास notes presenting Rāmānuja-mata).

- Cite as notes, with their विश्वास-टिप्पनी / `+++` query layers, distinct from the mūla works PM/MD/TS/LUD in §2.
- Relevant parts:
  - `ईश्वरौ` (ll. 7–10: `लक्ष्मी-सहितो विष्णुर् एवेश्वरः`);
  - `लक्ष्म्याम् आकराः` (ll. 12–29, source list for Lakṣmī topics);
  - `अनेकत्व-सिद्धिः` (ll. 32–33);
  - `श्र्या ईश्वरत्वम्` (ll. 51–64);
  - `ब्रह्मत्वम्` with `अर्वाचोनाभिप्रायः` (ll. 96–134 — PM/TS vs. Parakāla positioning on `brahma-śabda`);
  - `निग्रह-नैय्यून्यम्` (l. 136ff.);
  - `सर्व-शरीरत्वम्` (ll. 346–347, pointing to `jIvAnAM_sheShatvam`).

### 3.1 The recurring question, and the terms it hinges on

Questions such as *"Is Nārāyaṇa the śarīri of Lakṣmī?"* / *"Is Lakṣmī Nārāyaṇa's śarīra?"* must be answered term-by-term, per work (PM, MD, TS, LUD above), not by a single yes/no:

- **śarīri / śarīra / śarīrātma-bhāva:**
  - In Rāmānuja's technical sense, a śarīra is what is *apr̥thak-siddha* (inseparably established / not cognized or existent apart) from the ātman, sustained and controlled by it (*dhāraṇa-poṣaṇa*), and subsidiary to it (*śeṣa*).
  - The standard example is body–self, extended to cit–acit as Brahman's viśeṣaṇas.
  - Whether "śarīra" is applied to Lakṣmī (a conscious, eternal person, Śrī) in this strict sense, in a wider sense, or reserved for cit/acit as classes, is exactly what the four works may differ on — quote, don't assume.
- **prakāra / apr̥thak-siddha viśeṣaṇa:**
  - Lakṣmī as a mode/qualifier by which Nārāyaṇa is presented (cf. *śrīpati*, *śrīnivāsa* compound analysis), inseparable from Him without being identical with nirviśeṣa-Brahman.
  - `apr̥thaksiddhi` (inseparability of existence/cognition) ≠ identity.
- **puruṣakāra:**
  - Lakṣmī's mediating role as *puruṣakāra* (the "means/agent" through whom grace reaches the Lord / the jīva approaches Him) — the theme of PM and its commentary MD.
  - Keep puruṣakāra (mediation toward Nārāyaṇa) distinct from upāyatva claims below.
- **upāya / upāyatva:**
  - Lakṣmī as *upāya* ("means") for attaining Nārāyaṇa — the theme of LUD.
  - Distinguish *sādhya-upāya* (a means to be effected) from *siddha-upāya* (an already-accomplished means) when the text raises it.
  - Distinguish an upāya claim from a śarīra claim: a work can hold Lakṣmī-upāyatva without phrasing it as śarīrātma-bhāva.
- **Person vs. qualifier:**
  - Later Viśiṣṭādvaita discussion often holds both registers at once — Śrī as a real eternal person (with Her own svarūpa, will, and puruṣakāra) *and* as apr̥thak-siddha to Nārāyaṇa.
  - Report **both** registers if the work uses both ("śarīra/prakāra **and** svatantra-person language"), rather than flattening to one.

### 3.2 Per-work positions to report

For the śarīri-of-Lakṣmī question:

- State separately what each of PM, MD, TS, and LUD (and, within LUD, Śrīvatsāṅka vs. Śrīnivāsa Parakāla) says, citing the exact Sanskrit line and file.
- If a work is silent on śarīra language but speaks of apr̥thaksiddhi / prakāra / upāya / puruṣakāra, say so — silence on one term with presence of another is itself the finding.
- Do not transfer a position from one work to another.
- Do not present the Deśika-lineage framing as if it were Rāmānuja's Śrībhāṣya wording without checking.

Verified findings on *"is Nārāyaṇa Lakṣmī's śarīri?"* (Sanskrit layers only — the `GPT 6 Sol.` translation layers embedded in these files are secondary and occasionally inconsistent; cite `मूलम्` / `विश्वास-प्रस्तुतिः` / `श्रीशैलेशः`, not the GPT layer):

#### Findings: PM

- **PM (mūla, `puruSha-kAra-mImAMsA/mUlam.md`):** Yes in the śarīra direction, no in the Pati direction.
- She *is* His body:
  - `तद्देहभूतलक्ष्म्यां तु साधारत्वमबाधितम् ॥३३॥` (line 102; `sarva-prastutiH` variant `तदाधारत्वम्`);
  - `आधेयत्वादिभिः लक्ष्म्याः शरीरत्वेन कार्यता ॥४९॥` (line 152).
- But she does not fit the Pati-definition of Īśvara as possessing all-else as body:
  - `लक्ष्म्यां नेश्वरलक्ष्मास्ति विद्यते जीवलक्षणम् ॥२८॥`;
  - `स्वज्ञानस्वेतराशेषशरीरा सेति को वदेत्? शेषत्वे सति बोद्धृत्वं लक्ष्म्याः को वा निवारयेत् ॥२९॥` (lines 87–91).
- Her fitting mark is `शेषत्वे सति बोद्धृत्वम्`.

#### Findings: MD

- **MD (Śrīśaileśa layer in PM `sarva-prastutiH.md`):** Same position, glossed.
- `स्वज्ञान-स्वेतर-द्रव्य-शरीरत्वं लक्ष्म्याम् अस्त्य् इति को वा प्रतिपादयेत्? न को ऽप्य् इत्य् अर्थः । न हि स्वेतर-भगवच्छरीरत्वस्य लक्ष्म्यां सम्भवः` (line 1617).
- Bhagavān (in that pati-mātra-lakṣaṇa application) is not *her* body/other-substance either.
- On v.49, ādheyatva etc. (vidheyatva, śeṣatva) make her kārya "in the technical sense" precisely as His body.
- This is reconciled with sāmya/aikya statements through eternal dāmpatya (vv.49–50, lines 2864–2910).

#### Findings: TS

- **TS (`shrI-tattva-siddhAnjanam/_index.md`):** Both directions asserted.
- Toward Bhagavān:
  - Even on the vibhu thesis, `श्रियः स्वरूप-प्रयुक्ता आधेयत्व-विधेयत्व-शेषत्व-शरीरत्वादयः` (line 2951) — her śarīratva etc. relative to Bhagavān.
  - This is siddhānta-side, not pūrvapakṣa: it sits in the `अस्मन्-मते तु` rejoinder sequence at ll. 2875ff., paired with the aṇutva-pakṣa sentence at l. 2932.
- Toward the world:
  - `शरीरि-लक्षणं द्रव्य-यावत्-सत्त-नियन्तृता। ईश्वरीं सर्व-भूतानाम् इति कण्ठ-रवोदिता॥` (lines 12767–68).
  - `अस्या ईश्वर-व्यतिरिक्ताशेष-शरीरित्वम् अपि कण्ठोक्तम् एव` (line 4694). Note the qualifier — *īśvara-vyatirikta*, all-except-Īśvara, nested inside her śarīratva toward Bhagavān, not unrestricted reciprocal identity.
  - `जगतो ऽसौ शरीरिणी` (lines 12893–94).
- Context: it first defines śarīra-lakṣaṇa as `चेतनत्वे सति द्रव्यापृथक्-सिद्ध-विशेष्यता` (lines 12830–31).
- It affirms sarvātmatva of *both* by sāmānādhikaraṇya: `अतः श्री-विष्णु-चिन्ताद्यैस् सर्वात्मत्वं द्वयोर् अपि। सामानाधिकरण्येन सिद्धम् इत्य् उपपादितम्॥` (ll. 12872–73).
- TS's editorial preface frames PM as its opponent (`_index.md` lines 182–224; disputed in the file's own विश्वास-टिप्पनी, lines 206–216) — report editor and text distinctly.

#### Findings: LUD

- **LUD (`laxmy-upAyatva-dIpaH.md`; Śrīvatsāṅka layer = `लक्ष्मी-कटाक्षम्`, Tamil):**
- Lakṣmī-rūpa-prakāra is the prominent mode among the Bhagavat-prakāras: `भगवत्-प्रकारेषु लक्ष्मी-रूप–प्रकारस्य प्राधान्यपरत्वात्` (line 3646); cf. lines 4572–4576, 4583–84: `रूढि-निमित्त-लक्ष्मी-स्वरूप-प्रकारक-बोध`, `भगवत्-स्वरूप-विशेषणतयैव भानं श्रियः`.
- A *single* śeṣitva residing jointly in Lakṣmī-Nārāyaṇa is apprehended as sarva-śarīratva (lines 4815–4817) — i.e. joint (vyāsajya-vṛtti) sovereignty/causality of the couple, not hers alone in the Pati sense.
- Ananyatva is read as mutual non-otherness without svarūpa-identity (mūla lines 11796–99, on reciprocal niyāmaka through vāllabhya; the English GPT layer at line 11806 is secondary).
- Distinguish mūla from Śrīvatsāṅka's exposition when citing.
- Cross-checked: the Śrīvatsāṅka (`लक्ष्मी-कटाक्षम्`) layer states no different śarīra relation; it glosses/restates the mūla with guardrails:
  - the two svarūpas cannot be said to be one; she is śeṣabhūtā to Him yet in Īśvara-koṭi, with joint śeṣitva toward all (lines 2107, 2117);
  - prakāra inseparability is `एकतत्त्वम् इव` — note the `iva`, not literal one-tattva (lines 3709–3713);
  - its ananyatva/apr̥thaksiddha gloss limits rather than contradicts the mūla (line 11843).

Synthesis for the śarīri question:

- All four place Lakṣmī inside the śarīrātma-bhāva complex on Bhagavān's side (PM: `tad-deha-bhūtā`; TS: `śarīratva`; LUD: `prakāra` — LUD does not use `tad-deha-bhūtā` of Lakṣmī).
- They diverge on the reciprocal claim:
  - PM/MD deny her Pati-sense sarva-śarīritva (she fits jīva-lakṣaṇa, specifically śeṣatve sati boddhṛtvam).
  - TS affirms her sarva-śarīritva over all-but-Īśvara.
  - LUD reframes śarīritva/śeṣitva as joint couple-level properties.

### 3.3 Pitfalls

- **śarīra ≠ mere physical body / container:** in this literature it is a relational, apr̥thaksiddhi-defined term; answering with everyday "body" imagery misleads.
- **Inseparability ≠ identity, and ≠ subordination in the disparaging sense:**
  - apr̥thak-siddha viśeṣaṇa language is about how Brahman is cognized/presented as saviśeṣa.
  - śeṣa-language is ontological subsidiarity, not inferiority of dignity.
  - Flag anachronistic readings.
- **Lakṣmī in avatāra contexts** (e.g. part/whole, *aṃśa*, earthly forms) is a different question from Mahālakṣmī in the nitya-vibhūti.
  - Check which register the passage is in before answering an upāya/puruṣakāra question with avatāra material.
- **Namesakes:** `nyAya-siddhAnjanam` (Vedānta Deśika) ≠ `Tattva-siddhāñjana` (TS here); several `tattva-*` works in the collection are unrelated titles — match on author + title, not filename substring alone.

## 4. Workflow for doctrine questions in this collection

### 4.1 Locate

1. Start in `~/gitland/vishvAsa/rAmAnujIyam/content/tattvam/` (then `static/tattvam/`), in the relevant śākhā/author folder.
2. Use `glob`/`grep` with spelling variants across scripts/storage transliteration, e.g. for Lakṣmī: `lakShmI`/`laxmi`/`laxmy`/`lakṣmī`/`लक्ष्मी`/`श्री`; title variants `puruSha-kAra`, `maNi-dIpikA`, `siddhAnjan`, `upAyatva`.

### 4.2 Verify and quote

1. Search the candidate files for the load-bearing terms: `शरीर`/`sharIra`, `शरीरी`/`sharIrI` (and `śariri`), `अप्रथक्`/`aprthak`, `प्रकार`/`prakAra`, `विशेषण`/`viśeṣaṇa`, `उपाय`/`upAya`, `पुरुषकार`/`puruShakAra` — in Devanagari and in storage transliteration, since files mix scripts.
2. Quote the exact line(s) with path (and line number where available). Distinguish mūla, commentary (MD on PM; Śrīvatsāṅka on LUD), and any `sarva-prastutiH` layering.
3. If the passage is not found in any of the four works, say so plainly and state where you searched; do not invent a citation. Suggest checking archive.org / print sources via the `archival-cataloging` skill, or conversion via the `pdf-to-md` skill, as next steps.

### 4.3 Report

- Lead with the per-work answer (PM / MD / TS / LUD separately), then a one-line synthesis of agreement/divergence.
- Name the śākhā placement of each work when it matters to interpretation.
- Keep Sanskrit terms in IAST in prose, quoting file text verbatim (note its script if it differs).

## 5. Related skills

- `commentary_translation` — `<details>` block structure for विश्वास-प्रस्तुतिः/मूलम् and commentary layers in these Markdown files.
- `proofreader-hyphenator` — proofreading/hyphenating the Sanskrit of these files.
- `text_to_blocks` — splitting bare Sanskrit in this collection into sense-unit blocks.
- `website` — Hugo site structure, `js_include`s and prefills for the vishvAsa sites.
- `archival-cataloging` — looking up / archiving a work (e.g. a missing MD or TS) on archive.org.
- `pdf-to-md` + `text-extraction-ocr` — converting a print/PDF copy of a work into the collection.
