---
name: raamaanujiiyam
description: Answers Viśiṣṭādvaita / rAmAnujIyam doctrine and kriyā questions from our local collection (`~/gitland/vishvAsa/rAmAnujIyam/content/{tattvam,kriyA}`, `static/tattvam`) — especially Lakṣmī (puruṣakāra/upāya, śarīra/prakāra) in PM/MD/TS/LUD, prapatti, and ācāra polemics such as *Sad-anuṣṭhāna-darpaṇam* on *aupāsanam*. Use for any rAmAnujIyam tattva, kriyā, śākhā-lineage, or puruṣakāra/prapatti question about this collection.
---

# Skill: raamaanujiiyam

Answer Viśiṣṭādvaita doctrine questions from the local rAmAnujIyam collection first. Quote the Sanskrit actually present in the files (with file path), per work, before generalizing about "the Viśiṣṭādvaita view" — later masters in different śākhās do not always gloss a term the same way.

## 1. Where the collection lives

- **Root:** `~/gitland/vishvAsa/rAmAnujIyam/` — the shorthand `rAmAnujIyam/content/tattvam` is relative to the `vishvAsa` repo, not to `~/gitland` (there is no `~/gitland/rAmAnujIyam`).
- **Doctrine and *kriyā* texts:** `content/tattvam/` (doctrine), `content/kriyA/` (*ācāra*/*kriyā* works, including `vishvAsa-sankalanam/` and `lokAchArya-shAkhA/varadarAja-sad-anuShThAna-darpaNam/`), and `static/tattvam/`.
- **Branch (śākhā) layout under `content/tattvam/`:** `venkaTa-nAtha-shAkhA/` (with sub-branches such as `ahobila-shAkhA/`, `para-kAla-shAkhA/`), `lokAchArya-shAkhA/`, `rAmAnujaH/`, `yAmunaH/`, `nAthamuniH/`, `shAnkhAntarANi/`, `misc/`, `parichaya-sanxepAH/`. A work's śākhā placement is itself a doctrinal signal — name it when reporting a position.
- ***Rahasya-traya-sāra* queries:** refer to `~/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH/sarva-prastutiH/` (prefer this unified interleaved edition over separate subtrees under `rahasya-traya-sAraH/`).
- **User's own notes (विश्वासः):** `content/tattvam/venkaTa-nAtha-shAkhA/vishvAsaH/` — working notes. Check here for the user's own framing of any tattva question.
  - `pramANAni/` (pramāṇa notes): `brahma-sUtrANi`, `nArAyaNaH`, `nirguNAdi`, `advaita-mahAvAkyArthaH`, etc.
  - `prameyAH/` (prameya notes): `devAH`, `jIvAnAM_sheShatvam`, `jaDatva-chetanatve`, `tattva-sankhyAnam`, `viShNu-pAramyam`.
  - `vAdaH/` (vāda/bheda notes).
  - Distinguish these notes (including `+++` queries and विश्वास-टिप्पनी layers) from the source mūla texts.
- **LLM analysis notes:** follow the `website` skill ("LLM analysis notes (`LLM/` subfolders)" section).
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

Verified per-work findings on *"is Nārāyaṇa Lakṣmī's śarīri?"* (line-numbered PM, MD, TS, and LUD Sanskrit citations plus synthesis) live in `content/tattvam/venkaTa-nAtha-shAkhA/vishvAsaH/prameyAH/lakShmyAH_sharIratvam.md` — read and cite the original mūla/commentary layers there (never the secondary `GPT 6 Sol.` translation layer).

### 3.3 Pitfalls

- **śarīra ≠ mere physical body / container:** in this literature it is a relational, apr̥thaksiddhi-defined term; answering with everyday "body" imagery misleads.
- **Inseparability ≠ identity, and ≠ subordination in the disparaging sense:**
  - apr̥thak-siddha viśeṣaṇa language is about how Brahman is cognized/presented as saviśeṣa.
  - śeṣa-language is ontological subsidiarity, not inferiority of dignity.
  - Flag anachronistic readings.
- **Lakṣmī in avatāra contexts** (e.g. part/whole, *aṃśa*, earthly forms) is a different question from Mahālakṣmī in the nitya-vibhūti.
  - Check which register the passage is in before answering an upāya/puruṣakāra question with avatāra material.
- **Namesakes:** `nyAya-siddhAnjanam` (Vedānta Deśika) ≠ `Tattva-siddhāñjana` (TS here); several `tattva-*` works in the collection are unrelated titles — match on author + title, not filename substring alone.

## 4. *Sad-anuṣṭhāna-darpaṇam* on *aupāsanam*

*Sad-anuṣṭhāna-darpaṇam* (SAD; Śuddhasattva Varadācārya / Tiruvazhi Aṇṇan, 1881 CE, *lokācārya-śākhā*) lives at `content/kriyA/lokAchArya-shAkhA/varadarAja-sad-anuShThAna-darpaNam/`. Its stance on *aupāsanam* is **internally inconsistent**: affirmed as mandatory with *pratyavāya* in *āhnika* contexts, yet downgraded to optional (*vaikalpika*) and *kāmya* while arguing against *vaiśvadeva*.

### 4.1 Textual positions in SAD

- **Pratiphalanam 1 (*Āhnika*, `mUlam/1_utthAnAdi.md`):**
  - Prescribes daily morning (`औपासन-मात्रं कुर्यात्`) and evening (`सायं-सन्ध्या-जपोपासनानि विधाय`) performance (l. 49).
  - Glosses `अग्निः — औपासनम्` on `द्वादशाहम् अन्-अग्निस् तु सन्ध्या-हीनो दिन-त्रयम् … शूद्र एव न संशयः` (ll. 539–542).
  - Under `औपासन-करणे… प्रमाणम्`, cites *Parāśara-saṃhitā* (`सूर्य-नारायणं दृष्ट्वा कुर्याद् औपासनं शुचिः`, ll. 648–655).
- **Pratiphalanam 5 (`mUlam/5_prAtaH-snAnAdi-kartavyam.md`):**
  - Pairs Śāṇḍilya's daily *homa* with Bhāradvāja (`सर्वत्र हरिर् एवार्च्यो नाग्नि-कर्मेति केचन`, ll. 143–151).
  - Leaves daily *agni-kārya* discretionary: `अतो ऽग्नि-कर्म कार्यं न वेति यथोचितं ग्राह्यम् ॥` (l. 152).
- **Pratiphalanam 17 — early affirmation (`mUlam/17_vaishvadevAkaraNam.md`, ll. 132–201):**
  - Quotes a *pūrvācārya* *nitya-nitya* list including `नित्यौपासनमुम्` alongside *sandhyā-traya* (ll. 132–137).
  - Under `औपासनम्` (ll. 163–201), states `प्रपन्नानाम् औपासनम् आवश्यकं` (l. 165).
  - Cites *Parāśara-saṃhitā* 4, *Arcanā-navanīta* (`औपासन-विहीनस् तु द्विजः शूद्रसमोभवेत्`), and `द्वादशाहम् अनग्निस् तु…`, concluding `इति तद्-अकरणे प्रत्यवायश्रवणात्` (l. 201).
- **Pratiphalanam 17 — later reversal (`mUlam/17_vaishvadevAkaraNam.md`, ll. 983–2158):**
  - Subsumes *gārhasthya* / *āśramāṅga-karma*s under *kāmya* rites abandoned by *paramaikāntin*s (`उभय-विध-यज्ञाद्य्-अननुष्ठानं सिद्धम्`, ll. 983–1158).
  - Denies that *aupāsanāgni* performance implies *nityatva* (`औपासन-सम्बन्धः`, ll. 1365–1376), citing *sīmanta* and *jīva/gayā-śrāddha*.
  - Cites Bhāradvāja's `नाग्निकर्मेति केचन` against *agni-karma* / *pañca-yajña*s (ll. 1855–1864).
  - Concludes under `औपासनादि-वैकल्पिकता` (ll. 2155–2158) that *aupāsana* and *agnyādheya* are optional: `अग्निकार्य-शब्दितौपासन-+अग्न्य्-आधेयन्तु "नाग्निकर्मेति केचने"त्य्-आदिभिः अवगत-पक्ष-भेदेन वैकल्पिकम् इति यथाचारं व्यवस्था ॥`.

### 4.2 Assessment

- **Self-contradiction and *viṣama-dṛṣṭi*:** SAD invokes *pūrvācārya* lists and *pratyavāya* texts to preserve *aupāsanam* and *sandhyā* early in Pr. 17, then abandons that principle whenever needed to defeat *vaiśvadeva*.
- **Collateral collapse of *nitya-karma*s:** As noted in `vishvAsa-sankalanam/vaishvadeva-kAryatA.md` (l. 28: `औपासनाद्य् अपि, आश्रमाङ्गकर्माण्य् अपि काम्यानि ख्यापयति…`) and `LLM/vaishvadeva-like-sandhyAvandana.md` (§4), SAD's *kāmyatva*/*āśrama-tyāga* arguments dismantle *aupāsanam* and *sandhyā-vandana* equally.
- **Misread *agni-karma* proof-text:** As the `विश्वास-टिप्पनी` on Pr. 17 (ll. 1866–1881) notes, Bhāradvāja's `नाग्निकर्मेति केचन` concerns *dhūpa*-heating in *tāpa-saṃskāra* (or *āpad*), not abolishing daily *aupāsanam* or *pañca-mahāyajña*s.
- **Video critique (`https://youtu.be/pbzxsT89NcI`):** Summarized in `~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/ten-vaDa-kalais/sad-anuShThAna-darpaNa/2026-04-14_sachcharitra-raxA-fraud.md` ("Degeneracy extant - homa unnecessary?"), exposing how SAD renders *aupāsanam*, *samidādhāna*, *vaiṣṇava homa*s, and all *āśramāṅga-karma*s optional.
- **Polemical pattern and actual practice:** See `LLM/venkaTa-nAtha-vikaraNam.md` on SAD's broader citation unreliability; `vaishvadeva-kAryatA.md` (ll. 27–30) notes many *lokācārya-śākhā* adherents still observe *aupāsanam* (especially in *śrāddha*s).

## 5. Workflow for doctrine questions in this collection

### 5.1 Locate

1. Start in `~/gitland/vishvAsa/rAmAnujIyam/content/{tattvam,kriyA}/` (then `static/tattvam/`), in the relevant śākhā/author folder.
2. Use `glob`/`grep` with spelling variants across scripts/storage transliteration, e.g. for Lakṣmī: `lakShmI`/`laxmi`/`laxmy`/`lakṣmī`/`लक्ष्मी`/`श्री`; title variants `puruSha-kAra`, `maNi-dIpikA`, `siddhAnjan`, `upAyatva`.

### 5.2 Verify and quote

1. Search the candidate files for the load-bearing terms: `शरीर`/`sharIra`, `शरीरी`/`sharIrI` (and `śariri`), `अप्रथक्`/`aprthak`, `प्रकार`/`prakAra`, `विशेषण`/`viśeṣaṇa`, `उपाय`/`upAya`, `पुरुषकार`/`puruShakAra` — in Devanagari and in storage transliteration, since files mix scripts.
2. Quote the exact line(s) verbatim with path (and line number where available). Never silently skip intervening words or merge non-adjacent clauses as a continuous quote; always insert `…` (`U+2026`) wherever a quotation is condensed or words are omitted. Distinguish mūla, commentary (MD on PM; Śrīvatsāṅka on LUD), and any `sarva-prastutiH` layering.
3. If the passage is not found in any of the four works, say so plainly and state where you searched; do not invent a citation. Suggest checking archive.org / print sources via the `archival-cataloging` skill, or conversion via the `pdf-to-md` skill, as next steps.

### 5.3 Report

- Lead with the per-work answer (PM / MD / TS / LUD separately), then a one-line synthesis of agreement/divergence.
- Name the śākhā placement of each work when it matters to interpretation.
- Keep Sanskrit terms in IAST in prose, quoting file text verbatim (note its script if it differs).

## 6. Related skills

- `commentary-translation` — `<details>` block structure for विश्वास-प्रस्तुतिः/मूलम् and commentary layers in these Markdown files.
- `proofreader-hyphenator` — proofreading/hyphenating the Sanskrit of these files.
- `text-to-blocks` — splitting bare Sanskrit in this collection into sense-unit blocks.
- `website` — Hugo site structure, `js_include`s and prefills for the vishvAsa sites.
- `archival-cataloging` — looking up / archiving a work (e.g. a missing MD or TS) on archive.org.
- `pdf-to-md` + `text-extraction-ocr` — converting a print/PDF copy of a work into the collection.
