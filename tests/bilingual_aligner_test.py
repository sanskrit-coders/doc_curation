"""Unit tests for ``doc_curation.md.content_processor.commentary.bilingual_aligner``."""

import pytest

from doc_curation.md.content_processor.commentary import bilingual_aligner as ba


def test_split_english_sentences_unclosed_brackets_never_glue_rest():
  txt = (
    "Here is an unclosed [bracket from OCR. "
    "Second sentence must still split cleanly. "
    "Also an unclosed (paren here. "
    "Third sentence splits too."
  )
  sents = ba.split_english_sentences(txt)
  assert sents == [
    "Here is an unclosed [bracket from OCR.",
    "Second sentence must still split cleanly.",
    "Also an unclosed (paren here.",
    "Third sentence splits too.",
  ]

  # Matched brackets DO protect internal periods
  matched = "He quotes (cf. Br. Up. 1.4.7) here. Next sentence follows."
  assert ba.split_english_sentences(matched) == [
    "He quotes (cf. Br. Up. 1.4.7) here.",
    "Next sentence follows.",
  ]


def test_split_english_sentences_etc_and_abbreviations():
  txt = (
    "Earth, water, fire, etc. and air are elements. "
    "They bind the body, senses, etc. That is the opponent's view. "
    "See e.g. Brahman in 2.47 for details."
  )
  sents = ba.split_english_sentences(txt)
  assert sents == [
    "Earth, water, fire, etc. and air are elements.",
    "They bind the body, senses, etc.",
    "That is the opponent's view.",
    "See e.g. Brahman in 2.47 for details.",
  ]


def test_split_english_sentences_translator_notes_and_secondary():
  txt = (
    r"The Self is immutable. \[Translator note: see Śaṅkara's gloss.\] "
    "Next sentence starts here; another clause follows."
  )
  primary = ba.split_english_sentences(txt, secondary=False)
  assert primary == [
    r"The Self is immutable. \[Translator note: see Śaṅkara's gloss.\]",
    "Next sentence starts here; another clause follows.",
  ]
  secondary = ba.split_english_sentences(txt, secondary=True)
  assert secondary == [
    r"The Self is immutable. \[Translator note: see Śaṅkara's gloss.\]",
    "Next sentence starts here;",
    "another clause follows.",
  ]
  assert ba.split_english_sentences("") == []


def test_extract_pratika_stems_sandhi_aware():
  assert "अग्निरपि" in ba.extract_pratika_stems("**अग्निरपीति।** अत्र अग्निशब्दः।")
  tasmad = ba.extract_pratika_stems("**तस्मादिति।** अत्र हेतुमाह।")
  assert "तस्मात" in tasmad or "तस्माद" in tasmad
  nanu = ba.extract_pratika_stems("**नन्विति।** चोद्यते।")
  assert "ननु" in nanu
  avyakta = ba.extract_pratika_stems("**अव्यक्तोऽयमिति।** दर्शयति।")
  assert "अव्यक्तोयम" in avyakta or "अव्यक्तोयं" in avyakta
  assert "साधु" in ba.extract_pratika_stems("**साधूति।** प्रशंसति।")
  assert "तथा" in ba.extract_pratika_stems("**तथेति।** अनुवदति।")
  # Fallback to verb + pratika when no bold spans exist
  verb_stems = ba.extract_pratika_stems("अत्र हेतुमाह — तस्मादिति ।")
  assert "तस्मात" in verb_stems or "तस्माद" in verb_stems
  assert "अग्निरपि" in ba.extract_pratika_stems("व्याचष्टे अग्निरपीति ।")


def test_align_fragments_to_units_en_notes_no_drift():
  units = [
    "तस्मात् न कर्मणा मोक्षः उपपद्यते अविद्यानिवृत्तेः ज्ञानसाध्यत्वात्।",
    "अत्र कश्चिद् आचक्षीत यज्ञादिना अपि शुद्धिसम्भवात् इति।",
    "तत्तु न सम्यक् अग्निर् यथा दाहकः तथा ज्ञानम् अविद्यां दहति।",
  ]
  frags = [
    "Therefore, liberation cannot come from action since ignorance ceases only through knowledge.",
    r"\[Translator note: Here the opponent mentions fire, sacrifice, liberation, and the Self at length to explain background doctrine.\] "
    "Here someone might argue that purity arises even through sacrifice.",
    "That is not correct: just as fire burns, so knowledge burns up ignorance.",
  ]
  assign = ba.align_fragments_to_units(frags, units, kind="en")
  assert assign == [0, 1, 2]


def test_align_fragments_to_units_sa_pratikas_and_hi():
  units = [
    "ननु कथम् अस्य कर्मणः त्यागः उपपद्यते इति चोद्यते।",
    "अव्यक्तो ऽयम् अचिन्त्यो ऽयम् अविकार्यो ऽयम् उच्यते २.२५।",
    "तस्मात् अग्निरपि प्रकाशकः न तु स्वयम् आत्मानं वेत्ति।",
  ]
  sa_frags = [
    "**नन्विति।** पूर्वपक्षमुत्थापयति।",
    "**अव्यक्तोऽयमिति।** २.२५ श्लोकपदं व्याचष्टे।",
    "**तस्मादिति।** **अग्निरपीति।** दृष्टान्तमुपसंहरति।",
  ]
  assert ba.align_fragments_to_units(sa_frags, units, kind="sa") == [0, 1, 2]

  hi_frags = [
    "पू० - यहाँ शङ्का होती है कि इस कर्म का त्याग कैसे सम्भव है?",
    "यह आत्मा अव्यक्त और अचिन्त्य कहा गया है (२.२५)।",
    "अतः इसलिये अग्नि भी प्रकाशक होकर स्वयं को नहीं जानता।",
  ]
  assert ba.align_fragments_to_units(hi_frags, units, kind="hi") == [0, 1, 2]


def test_align_fragments_to_units_custom_glossary_and_edge_cases():
  units = [
    "घट-पट-आदि-कार्यम् मृदा कारणेन उत्पद्यते।",
    "रजत-बुद्धिः शुक्तौ भ्रान्ति-मात्रम् भवति।",
  ]
  frags = [
    "The pot arises from clay.",
    "The silver appearance on nacre is illusion.",
  ]
  assert ba.align_fragments_to_units(frags, units, kind="en", glossary={"pot": ["घट"], "silver": ["रजत"]}) == [0, 1]
  assert ba.align_fragments_to_units([], units, kind="sa") == []
  assert ba.align_fragments_to_units(frags, [], kind="en") == []
  assert ba.align_fragments_to_units(frags, [units[0]], kind="en") == [0, 0]
  with pytest.raises(ValueError):
    ba.align_fragments_to_units(frags, units, kind="ta")


def test_align_paired_paragraphs_to_units_anchors_gaps_and_multi_t():
  units = [
    "अत्र केचिद् आहुः कर्मणा एव केवलम् मोक्षः सिध्यति इति मतम्।",
    "तत्तु नोपपद्यते श्रुति-न्याय-विरोधात् इति अत्र परिहारः।",
    "अयं सङ्क्षेपः।",
    "तस्मात् ज्ञान-निष्ठया एव परमं श्रेयः अधिगम्यते न अन्यथा इति सिद्धम्।",
  ]
  pairs = [
    # Strong Stage-1 anchor (long Sanskrit quote with citation stripped)
    ("अत्र केचिद् आहुः कर्मणा एव केवलं मोक्षः सिध्यति इति मतम् (शङ्करः १.१)।", "T0: Some say liberation comes from action alone."),
    # Local Stage-2 fill with multiple T paragraphs & anusvara/class-nasal normalization
    ("तत्तु नोपपद्यते श्रुतिन्यायविरोधात्", ["T1a: That does not hold.", "T1b: Because it contradicts scripture and reasoning."]),
    # Unmatched / empty translation skipped gracefully; unit[2] is a short gap
    ("इति संक्षेपः।", None),
    # Strong Stage-1 anchor on unit[3]
    ("तस्मात् ज्ञाननिष्ठया एव परमं श्रेयः अधिगम्यते न अन्यथा इति सिद्धम्।", "T3: Therefore supreme good is attained by steadfastness in knowledge."),
  ]
  aligned = ba.align_paired_paragraphs_to_units(units, pairs, k=8)
  assert aligned == {
    0: ["T0: Some say liberation comes from action alone."],
    1: ["T1a: That does not hold.\n\nT1b: Because it contradicts scripture and reasoning."],
    3: ["T3: Therefore supreme good is attained by steadfastness in knowledge."],
  }


def test_strip_redundant_sanskrit_requotes_drops_requotes_preserves_citations_and_bilingual():
  mulam = "न त्वेवाहं जातु नासं न त्वं नेमे जनाधिपाः।\nन चैव न भविष्यामः सर्वे वयमतः परम्॥ २.१२॥"
  bhashya_u0 = "अत्र केचिद् आहुः कर्मणा एव केवलम् मोक्षः सिध्यति इति मतम्।"
  bhashya_u1 = "तत्तु नोपपद्यते श्रुति-न्याय-विरोधात् इति अत्र परिहारः।"
  refs = [mulam, bhashya_u0, bhashya_u1]

  paragraphs = [
    # Redundant Mūlam re-quote with speaker prefix, broken spaces, and colon-visarga OCR artifact
    "श्रीभगवानुवाच – न त्वे वा हं जा तु ना सम् । न त्वं ने मे जनाधिपा:",
    # Redundant Bhāṣya re-quote with missing visarga & class-nasal/anusvāra variant
    "भाष्यम् — अत्र केचिद् आहु कर्मणा एव केवलं मोक्षः सिध्यति इति मतम्।",
    # Redundant multi-unit Bhāṣya re-quote spanning bhashya_u0 + bhashya_u1
    "अत्र केचिद् आहुः कर्मणा एव केवलं मोक्षः सिध्यतीति मतम्। तत्तु नोपपद्यते श्रुतिन्यायविरोधादित्यत्र परिहारः।",
    # Pratīka-led English commentary paragraph MUST be preserved
    "न त्वेवाहम् – Never was there a time when I, the Lord, did not exist.",
    # Bilingual English + IAST paragraph MUST be preserved
    "Here Bhagavān teaches Arjuna the eternity of the jīvātman (cf. Kaṭha Upaniṣad).",
    # Unrelated Upaniṣad citation in pure Sanskrit MUST be preserved
    "नित्यो नित्यानां चेतनश्चेतनानाम् एको बहूनां यो विदधाति कामान्।",
    # Unrelated Āpastamba Smṛti citation in pure Sanskrit MUST be preserved
    "यथा च आपस्तम्ब-स्मृतौ — अक्रोधनः शौच-परः सततं ब्रह्म-चारिणः।",
    # Short pratīka cue / label below 6 Deva chars MUST be preserved
    "ततः।",
  ]

  kept = ba.strip_redundant_sanskrit_requotes(paragraphs, refs)
  assert kept == [
    "न त्वेवाहम् – Never was there a time when I, the Lord, did not exist.",
    "Here Bhagavān teaches Arjuna the eternity of the jīvātman (cf. Kaṭha Upaniṣad).",
    "नित्यो नित्यानां चेतनश्चेतनानाम् एको बहूनां यो विदधाति कामान्।",
    "यथा च आपस्तम्ब-स्मृतौ — अक्रोधनः शौच-परः सततं ब्रह्म-चारिणः।",
    "ततः।",
  ]
  assert ba.strip_redundant_sanskrit_requotes([], refs) == []
  assert ba.strip_redundant_sanskrit_requotes(paragraphs, []) == paragraphs
  with pytest.raises(ValueError):
    ba.strip_redundant_sanskrit_requotes(paragraphs, refs, k=0)


def test_align_multipass_segments_to_units_single_and_twopass():
  units = [
    "अत्र केचिद् आहुः कर्मणा एव मोक्षः सिध्यति इति मतम्।",
    "तत्तु नोपपद्यते श्रुति-न्याय-विरोधात् अव्यक्त-अचिन्त्य-आत्म-स्वरूपात्।",
    "अग्निरपि दाहकः न तु स्वयम् आत्मानं वेत्ति इति दृष्टान्तः।",
    "तस्मात् ज्ञान-निष्ठया एव परमं श्रेयः अधिगम्यते न अन्यथा इति सिद्धम्।",
  ]

  # 1. Single-pass alignment (intro without pratīka + pratīka-led glosses)
  single_pass_segs = [
    "Introductory summary: liberation is debated here.",
    "अत्र केचिद् – Some hold that liberation is achieved by action alone.",
    "**तत्तु नोपपद्यते** — This is refuted as contrary to scripture and reasoning.",
    "अग्निरपि : Even fire burns without knowing itself.",
    "तस्मात् ज्ञान-निष्ठया - Therefore supreme good comes from knowledge.",
  ]
  assert ba.align_multipass_segments_to_units(single_pass_segs, units, kind="en") == [0, 0, 1, 2, 3]

  # 2. Two-pass alignment: Pass 1 = full English translation (no pratīkas);
  #    Pass 2 = clause-by-clause pratīka commentary restarting at unit 0.
  twopass_trans_then_pratika = [
    "Here some say that liberation is accomplished solely through action.",
    "That however does not hold, because it contradicts scripture and reasoning regarding the unmanifest Self.",
    "Fire too is an example: it burns, yet does not know itself.",
    "Therefore the supreme good is attained only through steadfastness in knowledge, not otherwise.",
    # Pass 2 restarts at unit 0 with strong leading pratīkas (dashes, bold, hyphenated compounds, visarga variants)
    "अत्र केचिद् – The Mīmāṃsakas advance this prima facie view.",
    "**अव्यक्त-अचिन्त्य-आत्म-स्वरूपात्** — Because the Self is unmanifest and inconceivable.",
    "अग्निरपि - By this example, insentient agency is illustrated.",
    "**तस्मात् ज्ञाननिष्ठया** : Thus steadfastness in knowledge is concluded.",
  ]
  assert ba.align_multipass_segments_to_units(twopass_trans_then_pratika, units, kind="en") == [
    0, 1, 2, 3,
    0, 1, 2, 3,
  ]

  # 3. Two-pass alignment where Pass 1 ALSO has pratīkas (reaching unit 3) and Pass 2 restarts at unit 0
  twopass_both_pratikas = [
    "अत्र केचिद् – Some say liberation comes from action.",
    "तस्मात् ज्ञान-निष्ठया – Therefore supreme good comes from knowledge.",
    "**अत्र केचिद्** : Detailed gloss on the opponent's view.",
    "**तत्तु नोपपद्यते** : Detailed gloss on the refutation.",
    "**अग्निरपि** : Detailed gloss on the fire example.",
  ]
  assert ba.align_multipass_segments_to_units(twopass_both_pratikas, units, kind="en") == [
    0, 3,
    0, 1, 2,
  ]


def test_align_multipass_segments_to_units_extras_sa_and_edge_cases():
  units = [
    "अत्र केचिद् आहुः कर्मणा एव मोक्षः सिध्यति।",
    "तत्तु नोपपद्यते श्रुति-विरोधात्।",
    "तस्मात् ज्ञान-निष्ठया एव परमं श्रेयः।",
  ]
  extras = [
    "अत्र केचिद् इति मीमांसकाः।",
    "तत्तु नोपपद्यते, यतः वेद-विरोधः स्यात्।",
    "परमं श्रेयः मोक्ष-लक्षणम्।",
  ]
  # Pratīka matches unit_extras[1] ("वेद-विरोधः") and unit_extras[2] ("मोक्ष-लक्षणम्")
  segs = [
    "First, liberation by action is proposed.",
    "वेद-विरोधः – Here Vedāntadeśika notes contradiction with the Veda.",
    "मोक्ष-लक्षणम् – Liberation is defined here.",
  ]
  assert ba.align_multipass_segments_to_units(
    segs, units, kind="en", unit_extras=extras, extra_bonus=3.0
  ) == [0, 1, 2]

  # Sanskrit 2-pass commentary with **...इति।** pratīkas
  sa_segs = [
    "**अत्र केचिदिति।** पूर्वपक्षः।",
    "**तस्मादिति।** सिद्धान्तः।",
    "**अत्र केचिदिति।** पुनः पद-विवरणम्।",
    "**तत्तु नोपपद्यत इति।** युक्ति-प्रदर्शनम्।",
  ]
  assert ba.align_multipass_segments_to_units(sa_segs, units, kind="sa") == [0, 2, 0, 1]

  # Edge cases
  assert ba.align_multipass_segments_to_units([], units) == []
  assert ba.align_multipass_segments_to_units(segs, []) == []
  assert ba.align_multipass_segments_to_units(segs, [units[0]]) == [0, 0, 0]
  with pytest.raises(ValueError):
    ba.align_multipass_segments_to_units(segs, units, kind="ta")
  with pytest.raises(ValueError):
    ba.align_multipass_segments_to_units(segs, units, unit_extras=extras[:2])
