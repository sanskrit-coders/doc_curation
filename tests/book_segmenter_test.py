"""Unit tests for ``doc_curation.md.content_processor.commentary.book_segmenter``."""

import re

import pytest
from indic_transliteration import sanscript

from doc_curation.md.content_processor.commentary import book_segmenter as bs


_KN_PROSE_RE = re.compile(
  r"(?:^|[\s,.;:!?\"'“”\-])("
  r"ಎಂದರೆ|ಎಂದು|ಎಂಬ|ಇಲ್ಲಿ|ಇದರಿಂದ|ಅದರಿಂದ|ಭಾವವು|ಅರ್ಥವು|ತಾತ್ಪರ್ಯವು|"
  r"ಹೇಳುತ್ತಾರೆ|ತಿಳಿಸುತ್ತಾರೆ|ಹೇಳಲ್ಪಟ್ಟಿತು|ಕೇಳುತ್ತಾನೆ|ಇದರ|ಹೀಗಿದೆ"
  r")(?:[\s,.;:!?\"'“”\-]|$)"
  r"|[\u0C80-\u0CFF]{2,}(?:ಗಳಲ್ಲಿ|ಗಳಿಂದ|ಗಳಿಗೆ|ಗಳನ್ನು|ದಲ್ಲಿ|ದಿಂದ|ತ್ತಾನೆ|ತ್ತಾರೆ|ತ್ತದೆ)(?=[\s,.;:!?\"'“”\-]|$)"
)


def _has_kn_prose(text: str) -> bool:
  return bool(_KN_PROSE_RE.search(text))


def test_normalize_devanagari_and_char_kgrams():
  assert bs.normalize_devanagari("धर्म-क्षेत्रे कुरुक्षेत्रे ॥ १ ॥") == "धर्मक्षेत्रेकुरुक्षेत्रे"
  assert bs.normalize_devanagari("ॐ तत्सत् ब्रह्म-निर्वाणम्") == "ओंतत्सत्व्रह्मनिर्वाणं"
  assert bs.normalize_devanagari("सञ्जय किमकुर्वत") == "संजयकिमकुर्वत"
  assert bs.normalize_devanagari("ದ್ವಾದಶೋzಧ್ಯಾಯಃ", source_script=sanscript.KANNADA) == "द्वादशोध्यायः"
  assert bs.normalize_devanagari("ధర్మక్షేత్రే", source_script=sanscript.TELUGU) == "धर्मक्षेत्रे"

  assert bs.char_kgrams("", k=5) == set()
  assert bs.char_kgrams("अत्र", k=5) == {"अत्र"}
  assert bs.char_kgrams("अत्रकेचिद्", k=5) == {"अत्रक", "त्रके", "्रकेच", "रकेचि", "केचिद", "ेचिद्"}
  with pytest.raises(ValueError):
    bs.char_kgrams("अत्र", k=0)


def test_strip_top_band_requotes_multiline_midline_and_preserves_prose():
  canonical_texts = [
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः। मामकाः पाण्डवाश्चैव किमकुर्वत सञ्जय॥",
    "अत्र केचिदाहुः कर्मणैव मोक्षः सिध्यतीति मतम्।",
  ]
  top_band_re = re.compile(r"^(?:ಮೂ|ಭಾ)[\.,:\-\s]+")

  lines = [
    # Multi-line top-band Mūla (line 1 + continuation line 2 ending with ॥)
    "ಮೂ. ಧರ್ಮಕ್ಷೇತ್ರೇ ಕುರುಕ್ಷೇತ್ರೇ ಸಮವೇತಾ ಯುಯುತ್ಸವಃ।",
    "ಮಾಮಕಾಃ ಪಾಂಡವಾಶ್ಚೈವ ಕಿಮಕುರ್ವತ ಸಂಜಯ ॥ ೧ ॥",
    # Genuine Kannada commentary prose quoting a Sanskrit phrase MUST be preserved
    "ಇಲ್ಲಿ 'ಧರ್ಮಕ್ಷೇತ್ರೇ ಕುರುಕ್ಷೇತ್ರೇ' ಎಂಬುದರ ಅರ್ಥವು ಏನೆಂದರೆ ಯುದ್ಧಭೂಮಿಯಲ್ಲಿ ಎಂದು ಹೇಳುತ್ತಾರೆ.",
    # Unrelated pure-Sanskrit citation in commentary MUST be preserved
    "यथा श्रुतौ — सत्यं ज्ञानमनन्तं ब्रह्म।",
    # Mid-line transition after Bhāṣya top band with ॥ delimiter
    "ಭಾ. ಅತ್ರ ಕೇಚಿದಾಹುಃ ಕರ್ಮಣೈವ ಮೋಕ್ಷಃ ॥ ಇದರ ಭಾವಾರ್ಥವು ಹೀಗಿದೆ.",
    # Mid-line transition without ॥ delimiter
    "ಭಾ. ಅತ್ರ ಕೇಚಿದಾಹುಃ ಕರ್ಮಣೈವ ಮೋಕ್ಷಃ ಸಿಧ್ಯತೀತಿ ಇಲ್ಲಿ ಕೆಲವರು ಹೇಳುತ್ತಾರೆ.",
    # Genuine commentary prose that happens to start near a keyword
    "ಭಾವವು ಏನೆಂದರೆ ಸಕಲ ಧರ್ಮಗಳೂ ಭಗವಂತನನ್ನು ಕುರಿತಾದುವು.",
  ]

  cleaned = bs.strip_top_band_requotes(
    lines,
    canonical_texts=canonical_texts,
    top_band_prefix_re=top_band_re,
    prose_detector=_has_kn_prose,
    source_script=sanscript.KANNADA,
    k=5,
    overlap_threshold=0.45,
  )

  assert cleaned == [
    "ಇಲ್ಲಿ 'ಧರ್ಮಕ್ಷೇತ್ರೇ ಕುರುಕ್ಷೇತ್ರೇ' ಎಂಬುದರ ಅರ್ಥವು ಏನೆಂದರೆ ಯುದ್ಧಭೂಮಿಯಲ್ಲಿ ಎಂದು ಹೇಳುತ್ತಾರೆ.",
    "यथा श्रुतौ — सत्यं ज्ञानमनन्तं ब्रह्म।",
    "ಇದರ ಭಾವಾರ್ಥವು ಹೀಗಿದೆ.",
    "ಇಲ್ಲಿ ಕೆಲವರು ಹೇಳುತ್ತಾರೆ.",
    "ಭಾವವು ಏನೆಂದರೆ ಸಕಲ ಧರ್ಮಗಳೂ ಭಗವಂತನನ್ನು ಕುರಿತಾದುವು.",
  ]
  assert bs.strip_top_band_requotes(
    [],
    canonical_texts=canonical_texts,
    top_band_prefix_re=top_band_re,
    prose_detector=_has_kn_prose,
  ) == []


def test_align_segments_to_verses_dp_exact_grouped_and_offset():
  verse_mulas = {
    1: "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः मामकाः पाण्डवाश्चैव किमकुर्वत सञ्जय",
    2: "दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा आचार्यमुपसङ्गम्य राजा वचनमब्रवीत्",
    3: "पश्यैतां पाण्डुपुत्राणाम् आचार्य महतीं चमूम् व्यूढां द्रुपदपुत्रेण तव शिष्येण धीमता",
    4: "अत्र शूरा महेष्वासा भीमार्जुनसमा युधि युयुधानो विराटश्च द्रुपदश्च महारथः",
    5: "धृष्टकेतुश्चेकितानः काशिराजश्च वीर्यवान् पुरुजित्कुन्तिभोजश्च शैब्यश्च नरपुङ्गवः",
  }

  # 1. Exact 1:1 chapter in Kannada script
  kn_segs = [
    "ಧರ್ಮಕ್ಷೇತ್ರೇ ಕುರುಕ್ಷೇತ್ರೇ ಸಮವೇತಾ ಯುಯುತ್ಸವಃ ಎಂಬುದರ ಅರ್ಥವು.",
    "ದೃಷ್ಟ್ವಾ ತು ಪಾಂಡವಾನೀಕಂ ವ್ಯೂಢಂ ದುರ್ಯೋಧನಸ್ತದಾ ಎಂದು ಹೇಳುತ್ತಾರೆ.",
    "ಪಶ್ಯೈತಾಂ ಪಾಂಡುಪುತ್ರಾಣಾಮ್ ಆಚಾರ್ಯ ಮಹತೀಂ ಚಮೂಮ್.",
    "ಅತ್ರ ಶೂರಾ ಮಹೇಷ್ವಾಸಾ ಭೀಮಾರ್ಜುನಸಮಾ ಯುಧಿ.",
    "ಧೃಷ್ಟಕೇತುಶ್ಚೇಕಿತಾನಃ ಕಾಶಿರಾಜಶ್ಚ ವೀರ್ಯವಾನ್.",
  ]
  assert bs.align_segments_to_verses_dp(
    kn_segs, verse_mulas, source_script=sanscript.KANNADA
  ) == [1, 2, 3, 4, 5]

  # 2. Grouped multi-verse commentary (verses 2-4 covered by a single commentary block)
  grouped_segs = [
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः इति प्रथमः।",
    "दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा अत्र शूरा महेष्वासा इति श्लोकत्रयस्य अर्थः।",
    "धृष्टकेतुश्चेकितानः काशिराजश्च वीर्यवान् इति पञ्चमः।",
  ]
  grouped_assigned = bs.align_segments_to_verses_dp(grouped_segs, verse_mulas)
  assert grouped_assigned[0] == 1
  assert grouped_assigned[1] in (2, 3, 4)
  assert grouped_assigned[2] == 5

  # 3. Gita Ch. 13 style +1 offset (edition skips canonical verse 1 and numbers from 1)
  ch13_mulas = {
    1: "प्रकृतिं पुरुषं चैव क्षेत्रं क्षेत्रज्ञमेव च एतद्वेदितुमिच्छामि ज्ञानं ज्ञेयं च केशव",
    2: "इदं शरीरं कौन्तेय क्षेत्रमित्यभिधीयते एतद्यो वेत्ति तं प्राहुः क्षेत्रज्ञ इति तद्विदः",
    3: "क्षेत्रज्ञं चापि मां विद्धि सर्वक्षेत्रेषु भारत क्षेत्रक्षेत्रज्ञयोर्ज्ञानं यत्तज्ज्ञानं मतं मम",
    4: "तत्क्षेत्रं यच्च यादृक् च यद्विकारि यतश्च यत् स च यो यत्प्रभावश्च तत्समासेन मे शृणु",
  }
  ch13_segs = [
    "इदं शरीरं कौन्तेय क्षेत्रमित्यभिधीयते ॥ १ ॥",
    "क्षेत्रज्ञं चापि मां विद्धि सर्वक्षेत्रेषु भारत ॥ २ ॥",
    "तत्क्षेत्रं यच्च यादृक् च यद्विकारि यतश्च यत् ॥ ३ ॥",
  ]
  assert bs.align_segments_to_verses_dp(
    ch13_segs,
    ch13_mulas,
    header_hints=[1, 2, 3],
    verse_offset=1,
  ) == [2, 3, 4]


def test_align_segments_to_verses_dp_hints_and_monotonicity():
  # Running-header cues disambiguate verses with identical refrain / zero mūla quote
  refrain_mulas = {
    1: "मन्मना भव मद्भक्तो मद्याजी मां नमस्कुरु",
    2: "अनन्याश्चिन्तयन्तो मां ये जनाः पर्युपासते",
    3: "मन्मना भव मद्भक्तो मद्याजी मां नमस्कुरु",
    4: "सर्वधर्मान्परित्यज्य मामेकं शरणं व्रज",
  }
  segs = [
    "यस्य वाक्यस्य तात्पर्यम् अत्र उच्यते।",
    "अनन्याश्चिन्तयन्तो मां ये जनाः पर्युपासते।",
    "मन्मना भव मद्भक्तो मद्याजी मां नमस्कुरु।",
    # Incidental earlier quote inside final commentary must not break monotonicity!
    "मन्मना भव मद्भक्तो इति पूर्वमुक्तम्, इदानीं सर्वधर्मान्परित्यज्य मामेकं शरणं व्रज।",
  ]
  assigned = bs.align_segments_to_verses_dp(
    segs,
    refrain_mulas,
    header_hints=[1, 2, 3, 4],
  )
  assert assigned == [1, 2, 3, 4]
  assert all(assigned[i] <= assigned[i + 1] for i in range(len(assigned) - 1))

  assert bs.align_segments_to_verses_dp([], refrain_mulas) == []
  assert bs.align_segments_to_verses_dp(segs, {}) == []
  with pytest.raises(ValueError):
    bs.align_segments_to_verses_dp(segs, refrain_mulas, header_hints=[1, 2])


def test_audit_commentary_redirects_healthy_chained_and_wrong_neighbor():
  verse_mulas = {
    1: "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः मामकाः पाण्डवाश्चैव किमकुर्वत सञ्जय",
    2: "दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा आचार्यमुपसङ्गम्य राजा वचनमब्रवीत्",
    3: "पश्यैतां पाण्डुपुत्राणाम् आचार्य महतीं चमूम् व्यूढां द्रुपदपुत्रेण तव शिष्येण धीमता",
    4: "अत्र शूरा महेष्वासा भीमार्जुनसमा युधि युयुधानो विराटश्च द्रुपदश्च महारथः",
    5: "धृष्टकेतुश्चेकितानः काशिराजश्च वीर्यवान् पुरुजित्कुन्तिभोजश्च शैब्यश्च नरपुङ्गवः",
  }

  # Healthy chapter: verse 2 redirects to 1, and verse 1's commentary discusses verse 2's mūla
  healthy_comms = {
    1: "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः। तथा दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा आचार्यमुपसङ्गम्य राजा वचनमब्रवीत्।",
    2: "[[१-तमस्य व्याख्या दृश्या।]]",
    3: "पश्यैतां पाण्डुपुत्राणाम् आचार्य महतीं चमूम् इति।",
    4: "अत्र शूरा महेष्वासा भीमार्जुनसमा युधि इति।",
    5: "धृष्टकेतुश्चेकितानः काशिराजश्च वीर्यवान् इति।",
  }
  assert bs.audit_commentary_redirects(healthy_comms, verse_mulas) == []

  # Broken / chained / wrong-neighbor chapter
  bad_comms = {
    1: "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः।",
    # Chained redirect: 2 -> 3 -> 4
    2: "[[३-तमस्य व्याख्या दृश्या।]]",
    3: "[[४-तमस्य व्याख्या दृश्या।]]",
    # Wrong neighbor: 5 redirects to 1 (no v5 tokens), while 4 actually comments on v5's mūla!
    4: "अत्र शूरा महेष्वासा भीमार्जुनसमा युधि। तथा धृष्टकेतुश्चेकितानः काशिराजश्च वीर्यवान् पुरुजित्कुन्तिभोजश्च शैब्यश्च नरपुङ्गवः।",
    5: "[[१-तमस्य व्याख्या दृश्या।]]",
  }
  issues = bs.audit_commentary_redirects(bad_comms, verse_mulas)
  by_verse = {it["verse"]: it for it in issues}

  assert by_verse[2]["reason"] == "chained_redirect"
  assert by_verse[2]["target"] == 3
  assert by_verse[2]["next_target"] == 4

  assert by_verse[5]["reason"] == "better_sibling_target"
  assert by_verse[5]["target"] == 1
  assert by_verse[5]["suggested_target"] == 4
  assert by_verse[5]["suggested_score"] > by_verse[5]["target_score"]


def test_rejoin_mid_sentence_paragraphs():
  paras = [
    "इल्लि कृच्छ्रचान्द्राय",
    "णादि व्रतगळू",
    "आचरिसल्पडुत्तवॆ।",
    "द्वितीयं वाक्यम्।",
    "तृतीयं वाक्यम् ॥ १ ॥",
    "चतुर्थम्.",
    "पञ्चमम्",
    "षष्ठम्।",
  ]
  rejoined, stats = bs.rejoin_mid_sentence_paragraphs(paras)
  assert rejoined == [
    "इल्लि कृच्छ्रचान्द्रायणादि व्रतगळू आचरिसल्पडुत्तवॆ।",
    "द्वितीयं वाक्यम्।",
    "तृतीयं वाक्यम् ॥ १ ॥",
    "चतुर्थम्.",
    "पञ्चमम् षष्ठम्।",
  ]
  assert stats == {"rejoin_nospace": 1, "rejoin_space": 2}

  # Custom continuation_prefixes
  custom_out, custom_stats = bs.rejoin_mid_sentence_paragraphs(
    ["धर्म", "क्षेत्रे कुरुक्षेत्रे।"],
    continuation_prefixes=["क्षेत्रे"],
  )
  assert custom_out == ["धर्मक्षेत्रे कुरुक्षेत्रे।"]
  assert custom_stats == {"rejoin_nospace": 1, "rejoin_space": 0}
  assert bs.rejoin_mid_sentence_paragraphs(["", "  "]) == ([], {"rejoin_nospace": 0, "rejoin_space": 0})


def test_repair_pratikas_from_canon():
  canon_bhashya = (
    "यतो हि भगवत्प्रीणनकर्मयोग्यतापादनस्य करणम् स्नान-दान-तपःप्रभृति, "
    "तथा द्वादश्युपवासादेः फलम् अपि अत्र अभिप्रेतम् इति।"
  )
  commentary = (
    "द्वादश्यु पवासादॆः - इदर अर्थवु एनेंदरॆ व्रतगळिंद फलवु हॊंदुत्तदॆ। "
    "तथा “भगवणन कर योग तापादनस णम” - इदु भगवद्भक्तिय स्वरूपवु। "
    "मत्तु कृच्छ्रचान्द्रायणादि व्रतगळिंद इदरिंद फलवु हॊंदुत्तदॆ - इदु कन्नड वाक्यवु।"
  )
  repaired, replacements = bs.repair_pratikas_from_canon(commentary, canon_bhashya)
  assert "द्वादश्युपवासादेः - इदर अर्थवु" in repaired
  assert "“भगवत्प्रीणनकर्मयोग्यतापादनस्य करणम्” - इदु" in repaired
  # Kannada prose must NEVER be modified even when preceding a gloss dash!
  assert "कृच्छ्रचान्द्रायणादि व्रतगळिंद इदरिंद फलवु हॊंदुत्तदॆ - इदु कन्नड वाक्यवु।" in repaired
  assert replacements == [
    ("भगवणन कर योग तापादनस णम", "भगवत्प्रीणनकर्मयोग्यतापादनस्य करणम्"),
    ("द्वादश्यु पवासादॆः", "द्वादश्युपवासादेः"),
  ]

  # Unquoted pratīka with leading Sanskrit connective preserved
  unquoted = "तथा भगवणन कर योग तापादनस णम - इदर अर्थवु।"
  rep_unq, reps_unq = bs.repair_pratikas_from_canon(unquoted, canon_bhashya)
  assert "भगवत्प्रीणनकर्मयोग्यतापादनस्य करणम् - इदर अर्थवु।" in rep_unq
  assert reps_unq

  # Preserves leading connective when trailing pratīka matches canon almost exactly
  with_lead = "अत्र द्वादश्यु पवासादॆः - अस्य फलम्।"
  rep_lead, _ = bs.repair_pratikas_from_canon(with_lead, canon_bhashya)
  assert rep_lead == "अत्र द्वादश्युपवासादेः - अस्य फलम्।"


def test_extract_unique_apparatus_segments():
  canon_texts = [
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः। मामकाः पाण्डवाश्चैव किमकुर्वत सञ्जय॥",
    "अत्र भाष्यकारः आह यत् सर्वधर्मान्परित्यज्य मामेकं शरणं व्रजेति तात्पर्यचन्द्रिकायां स्पष्टम्।",
  ]
  lines = [
    "श्रीभगवद्गीताभाष्यम्",
    "अत्र भाष्यकारः आह यत् सर्वधर्मान्-",
    "परित्यज्य मामेकं शरणं व्रजेति तात्पर्यचन्द्रिकायां स्पष्टम्।",
    "१. अत्र पाठान्तरे तु कश्चिद्विशेषो दृश्यते यतो हि",
    "प्राचीनकोशेषु पाठः एवं पठ्यते।",
    "तात्पर्यचन्द्रिका — २४",
    "| द्वितीयायां टिप्पण्यां विस्तरः",
    "श्रीमद्भगवद्गीता",
    "अत्रैव ग्रन्थान्तरे समुपलभ्यते।",
    "१. धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः।",
    "मामकाः पाण्डवाश्चैव किमकुर्वत सञ्जय॥",
  ]
  notes = bs.extract_unique_apparatus_segments(lines, canon_texts)
  assert len(notes) == 2
  assert notes[0] == "१. अत्र पाठान्तरे तु कश्चिद्विशेषो दृश्यते यतो हि प्राचीनकोशेषु पाठः एवं पठ्यते।"
  assert notes[1] == "| द्वितीयायां टिप्पण्यां विस्तरः अत्रैव ग्रन्थान्तरे समुपलभ्यते।"

  # Hyphenated canonical Candrikā line with corrupted leading marker is still dropped
  lines_hyphen_canon = [
    "| सर्वधर्मान्-",
    "परित्यज्य मामेकं शरणं व्रजेति तात्पर्यचन्द्रिकायां स्पष्टम्।",
    "२. अत्र केषांचित् कोशानां पाठः विलक्षणः।",
  ]
  assert bs.extract_unique_apparatus_segments(lines_hyphen_canon, canon_texts) == [
    "२. अत्र केषांचित् कोशानां पाठः विलक्षणः।"
  ]


