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


def test_assess_ocr_quality_soft_cap_and_escalation():
  good_body = "This is a clean page of philosophical prose with accurate text extraction. " * 2
  clean_text = "\n\n".join(f"[[P{i}]]\n\n{good_body}" for i in range(1, 11))
  r_ok = ocr_helper.assess_ocr_quality(clean_text)
  assert r_ok["total_pages"] == 10
  assert r_ok["local_vision_soft_cap"] == 2
  assert r_ok["flagged_count"] == 0
  assert not r_ok["exceeds_soft_cap"]
  assert r_ok["recommendation"] == "ok"

  # 1 flagged page out of 10 -> within 1-in-5 cap (soft_cap = 2)
  spot_text = clean_text.replace(f"[[P5]]\n\n{good_body}", "[[P5]]\n\ntiny")
  r_spot = ocr_helper.assess_ocr_quality(spot_text)
  assert r_spot["flagged_count"] == 1
  assert not r_spot["exceeds_soft_cap"]
  assert r_spot["recommendation"] == "spot_check_within_cap"

  # 4 flagged pages out of 10 -> exceeds 1-in-5 soft cap -> escalate
  bad_pages = [
    f"[[P{i}]]\n\n{'नमः श्रीरामानुजाय। 漢字漢字漢字漢字漢字 ' + good_body if i <= 4 else good_body}"
    for i in range(1, 11)
  ]
  r_esc = ocr_helper.assess_ocr_quality("\n\n".join(bad_pages))
  assert r_esc["flagged_count"] == 4
  assert r_esc["exceeds_soft_cap"]
  assert r_esc["recommendation"] == "escalate_kaggle_or_confirm_paid_vision"


def test_broken_deva_wrap_ignores_blank_line_and_word_final_halant():
  para_text = "आभारनिवेदनम्\n\nसर्वप्रथमं नमः।\nराघवन्\nसुनिल् फलम्\n११\n"
  rep = ocr_helper.detect_faux_bold_stuttering(para_text)
  assert not rep["has_stuttering"]
  assert ocr_helper.clean_faux_bold_stuttering(para_text) == para_text

