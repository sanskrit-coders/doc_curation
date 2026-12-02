"""Unit tests for doc_curation.sanskrit.accent.vyutpatti."""

from __future__ import annotations

import pytest

from doc_curation.sanskrit.accent import shatapatha_solver as ss, vyutpatti as vy

needs_local_data = pytest.mark.skipif(
  not (ss.default_data_available() and ss.vidyut_kosha_available()),
  reason="local indic-dict padasvara lexica, VS corpus, or vidyut.kosha not installed",
)


@pytest.fixture(scope="module")
def lex():
  return ss.UnifiedVedicLexicon.load_or_build()


@pytest.fixture(scope="module")
def tables():
  return vy.load_grammar_tables()


def test_strip_iast_accents_preserves_sh():
  assert vy._strip_iast_accents_preserving_sh("śútudri") == "śutudri"
  assert vy._strip_iast_accents_preserving_sh("śr̥ṇuhí") == "śṛṇuhi"
  assert vy._strip_iast_accents_preserving_sh("agním") == "agnim"
  assert vy._strip_iast_accents_preserving_sh("Śā́kala") == "Śākala"


def test_unmarked_monosyllable_maa_vs_enclitics():
  # Unmarked `मा` (no `॒`) is prohibitive `मा᳓`; explicit `मा॒` is enclitic `मा`.
  tp_prohib = vy.normalize_trad_pp_token("मा")
  assert tp_prohib is not None and tp_prohib.us_form == "मा᳓"
  tp_encl = vy.normalize_trad_pp_token("मा॒")
  assert tp_encl is not None and tp_encl.us_form == "मा"
  # Pure enclitic `च` is always unaccented even without `॒`
  tp_cha = vy.normalize_trad_pp_token("च")
  assert tp_cha is not None and tp_cha.us_form == "च"


@needs_local_data
def test_rv_1_1_1_all_eight_padas(lex, tables):
  pp = """अ॒ग्निम् । ई॒ळे॒ । पु॒रःऽहि॑तम् । य॒ज्ञस्य॑ । दे॒वम् । ऋ॒त्विज॑म् ।
होता॑रम् । र॒त्न॒ऽधात॑मम् ॥"""
  vw_txt = """
**Morph**
agním ← agní- (nominal stem)
{case:ACC, gender:M, number:SG}

īḷe ← √īḍ- ~ √īḷ- (root)
{number:SG, person:1, mood:IND, tense:PRS, voice:MED}
"""
  padas = vy.parse_trad_padapatha(pp)
  entries = vy.derive_mantra_svara_vyutpatti(
    padas, lex=lex, tables=tables, vedaweb_morph=vy.parse_vedaweb_morph(vw_txt)
  )
  by_p = dict(entries)
  assert len(entries) == 8
  assert "उणा॰ ४.५०" in (by_p["अग्नि᳓म्"] or "")
  assert "८.१.२८" in (by_p["ईळे"] or "")
  assert "६.२.४९" in (by_p["पुरः᳓-हितम्"] or "")
  assert "३.३.९०" in (by_p["यज्ञ᳓स्य"] or "")
  assert "३.१.१३४" in (by_p["देव᳓म्"] or "")
  assert "३.२.५९" in (by_p["ऋत्वि᳓जम्"] or "")
  assert "६.१.१९७" in (by_p["हो᳓तारम्"] or "")
  assert "६.२.१३९" in (by_p["रत्न-धा᳓तमम्"] or "") and "३.१.४" in (by_p["रत्न-धा᳓तमम्"] or "")


@needs_local_data
def test_avyutpanna_listed_bare_without_comment(lex, tables):
  # `इम᳓म्` / `वित᳓स्तया` are listed bare (`- इम᳓म्`) without comment; derivable padas carry `(rule)`.
  md = """<details><summary>पद-पाठः</summary>

इ॒मम् । मे॒ । ग॒ङ्गे॒ । स्तोम॑म् । सच॑त ।
</details>"""
  out, st = vy.insert_svara_vyutpatti_in_text(md, lex=lex, tables=tables)
  assert st["blocks_written"] == 1
  assert "- इम᳓म्\n" in out
  assert "- मे (अनुदात्तम्, पा॰ ८.१.२२)" in out
  assert "- स्तो᳓मम् (उणा॰ १.१३७" in out
  # Idempotent on second run
  out2, _ = vy.insert_svara_vyutpatti_in_text(out, lex=lex, tables=tables)
  assert out2 == out


@needs_local_data
def test_vibhakti_61168_kanva_geminate_and_not_61170(lex, tables):
  # `इषे᳓`, `ऊर्ज्जे᳓`, `वाचः᳓` all get पा॰ ६.१.१६८ (never पा॰ ६.१.१७० or false finite verb!).
  pp = "इ॒षे । त्वा॒ । ऊ॒र्ज्जे । वा॒चः ।"
  padas = vy.parse_trad_padapatha(pp)
  entries = dict(vy.derive_mantra_svara_vyutpatti(padas, lex=lex, tables=tables))
  assert "६.१.१६८" in (entries["इषे᳓"] or "")
  assert "६.१.१६८" in (entries["ऊर्ज्जे᳓"] or "")
  assert "६.१.१६८" in (entries["वाचः᳓"] or "")
  assert "६.१.१७०" not in (entries["वाचः᳓"] or "")


def test_iti_glosses_pracaya_taittiriya_and_pragrhya():
  cases = {
    # Taittirīya pracaya after `इति॑` + avagraha `-` pause
    "स॒न्धु॒वा॒ना इति॑ सम्-धु॒वा॒नाः": "सम्-धुवानाः᳓",
    "सव्ँ॒वर॑ण॒ इति॑ सम्-वर॑णे": "सम्-व᳓रणे",
    "स॒प॒त्न॒हेति॑ सपत्न-हा": "सपत्न-हा᳓",
    "गो॒पामिति॑ गो-पाम्": "गो-पा᳓म्",
    "पु॒रोहि॑त॒मिति॑ पु॒रः-हि॒त॒म्": "पुरः᳓-हितम्",
    "र॒त्न॒धात॑म॒मिति॑ रत्न-धात॑मम्": "रत्न-धा᳓तमम्",
    "प्रोक्षि॑त॒ इति॒ प्र-उक्षि॑तः": "प्र-उ᳓क्षितः",
    "सो॒मा॒रौ॒द्रमिति॒ सोमा-रौ॒द्रम्": "सोमा-रौद्र᳓म्",
    "पृ॒त्स्विति॑ पृत्-सु": "पृत्-सु᳓",
    "अ॒प्स्वित्य॑प्-सु": "अप्-सु᳓",
    # RV/AV continuous avagraha `ऽ` + fused `Cिति` / `इत्य*`
    "स॒प॒त्न॒हेति॑ सपत्न॒ऽहा": "सपत्न-हा᳓",
    "विभृ॑त॒मिति॒ विऽभृ॑तम्": "वि᳓-भृतम्",
    "उ॒प॒स॒त्तेत्यु॑पऽस॒त्ता": "उप-सत्ता᳓",
    "उ॒प॒चि॒न्वन्तीत्यु॑प-चि॒न्वन्ति॑": "उप-चिन्व᳓न्ति",
    "अ॒ध्येतीत्य॑धि-एति॑": "अधि-ए᳓ति",
    "अँ॒हो॒मुच॒मित्यँ॑हः-मुच॑म्": "अँहः-मु᳓चम्",
    "उ॒द्गी॒थ इ॑त्युत्-गी॒थः": "उत्-गीथः᳓",
    "सम॑ष्ट्या॒ इति॒ सम्-अ॑ष्ट्यै": "स᳓म्-अष्ट्यै",
    # All-anudātta pragṛhyas, r-stems, upasargas, vocatives, verbs
    "द्या॒वा॒पृ॒थि॒वी॒ इति॑": "द्यावापृथिवी",
    "स॒वि॒त॒रिति॑": "सवितः",
    "ए॒ति॒": "आ",
    "ऊं॒ इति॑": "ऊं",
    "ऊँ॒ऽइत्यूँ॑": "ऊँ",
    "आ॒व॒रित्या॑वः": "आवः",
    "क॒रिति॑ कः": "कः",
    "जा॒त॒वे॒द॒ इति॑ जात-वे॒दः॒": "जात-वेदः",
    "सु॒क्र॒तो॒ इति॑ सु-क्र॒तो॒": "सु-क्रतो",
    "म॒घ॒व॒न्निति॑ मघऽवन्": "मघ-वन्",
    # Virāma-trailing accents, ASCII colon visarga, US svarita, dual accents
    "सु॒यमा॒निति॑ सु-यमान्॑": "सु-य᳓मान्",
    "म॒नु॒ष्यान्॑": "मनुष्या᳙न्",
    "वि॒स्था इति॑ वि॒ऽस्था:": "वि-स्थाः᳓",
    "स्व॒रिति॒ स्वः᳙": "स्वः᳙",
    "तनू॒नपा॒दिति॒ तनू॑-नपा॑त्": "त᳓नू-न᳓पात्",
    "नक्तो॒षसा॑": "न᳓क्तोष᳓सा",
    # Non-`इति` words must NOT be mangled
    "आ॒दि॒त्याः": "आदित्याः᳓",
    "आ॒दि॒त्येभ्यः॑": "आदित्ये᳓भ्यः",
    "सम्ऽइ॑तिः": "स᳓म्-इतिः",
  }
  for raw, expected in cases.items():
    tp = vy.normalize_trad_pp_token(raw)
    assert tp is not None, f"dropped {raw!r}"
    assert tp.us_form == expected, f"{raw!r}: got {tp.us_form!r}, expected {expected!r}"


def test_parse_trad_padapatha_rejoins_stray_danda_iti():
  pp = "उ॒प॒मा । इत्यु॑प॒माः । वि॒ष्ठा इति॑ वि-स्थाः ।"
  padas = vy.parse_trad_padapatha(pp)
  assert [p.us_form for p in padas] == ["उपमाः᳓", "वि-स्थाः᳓"]

