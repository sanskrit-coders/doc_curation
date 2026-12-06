"""Unit tests for faux-bold / overprint stuttering detection and cleanup in ocr_helper."""

from doc_curation.md.content_processor import ocr_helper


def test_detect_and_clean_faux_bold_stuttering_devanagari_and_punct():
  mangled = (
    '+++\ntitle = "test"\n+++\n\n'
    "न कालनियम  \nकालनियम  \nकालनियम: : : : अस्मत्सम्भवस्य  \nअस्मत्सम्भवस्य  \nअस्मत्सम्भवस्य; ; ; ;\n"
    "अवस्थितस्य कर्तव्यस्  \nय ग्लानिः मुह्य  \nामि।\n"
  )
  rep = ocr_helper.detect_faux_bold_stuttering(mangled)
  assert rep["has_stuttering"]
  assert len(rep["punct_repeats"]) == 2
  assert len(rep["token_repeats"]) >= 2
  assert len(rep["broken_deva_wraps"]) == 2

  cleaned = ocr_helper.clean_faux_bold_stuttering(mangled)
  assert cleaned.startswith('+++\ntitle = "test"\n+++\n\n')
  assert "न कालनियम: अस्मत्सम्भवस्य;" in cleaned
  assert "कर्तव्यस्य" in cleaned
  assert "मुह्यामि" in cleaned
  assert not ocr_helper.detect_faux_bold_stuttering(cleaned)["has_stuttering"]


def test_detect_and_clean_faux_bold_english_phrase_stutter():
  mangled = (
    "I (aham) - it is not that I was not there (na "
    "it is not that I was not there (na "
    "it is not that I was not there (na aasam na)."
  )
  rep = ocr_helper.detect_faux_bold_stuttering(mangled)
  assert rep["has_stuttering"]
  assert len(rep["phrase_repeats"]) == 1

  cleaned = ocr_helper.clean_faux_bold_stuttering(mangled)
  assert cleaned == "I (aham) - it is not that I was not there (na aasam na)."
  assert not ocr_helper.detect_faux_bold_stuttering(cleaned)["has_stuttering"]


def test_faux_bold_stuttering_preserves_genuine_sanskrit_vipsa():
  clean = (
    "यदा यदा हि धर्मस्य ग्लानिर्भवति भारत ।\n"
    "तत्र तत्र पुनः पुनः यं यं वापि स्मरन् भावं तत् तत् सर्वं सर्वं भवति ॥\n"
  )
  rep = ocr_helper.detect_faux_bold_stuttering(clean)
  assert not rep["has_stuttering"]
  assert ocr_helper.clean_faux_bold_stuttering(clean) == clean
