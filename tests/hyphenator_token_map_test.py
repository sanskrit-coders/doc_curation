"""Unit tests for Devanāgarī hyphenation token-map validation and application."""
from doc_curation.sanskrit.hyphenator import (
  apply_hyphenation_map,
  build_validated_hyphenation_map,
  collect_long_unsplit_devanagari_tokens,
  is_valid_devanagari_hyphen_edit,
  validate_devanagari_hyphen_edit,
)


def test_collect_long_unsplit_devanagari_tokens():
  sample = (
    "एवमृग्भिश्चान्यैरस्तुवत् रथाश्वेभ-नरेन्द्राणां धर्मः\n"
    "एवमृग्भिश्चान्यैरस्तुवत् पर्यश्रवसमिन्द्राभं ।\n"
  )
  got = collect_long_unsplit_devanagari_tokens(sample, min_slp1_chars=20)
  assert got == ["एवमृग्भिश्चान्यैरस्तुवत्", "पर्यश्रवसमिन्द्राभं"]


def test_validate_devanagari_hyphen_edit_guards():
  # Valid separable sandhi + samāsa splits
  assert is_valid_devanagari_hyphen_edit("एवमृग्भिश्चान्यैरस्तुवत्", "एवम् ऋग्भिश् चान्यैर् अस्तुवत्")
  assert is_valid_devanagari_hyphen_edit("रथाश्वेभनरेन्द्राणां", "रथाश्वेभ-नरेन्द्राणां")
  assert is_valid_devanagari_hyphen_edit("प्रत्यजानन्नरिन्दम", "प्रत्यजानन्न् अरिन्दम")
  assert is_valid_devanagari_hyphen_edit("देवज", "देव-ज")

  # Rejoins inline dīrgha/guṇa merger violations automatically while preserving skeleton
  cleaned, reason = validate_devanagari_hyphen_edit("धर्मार्थकामाः", "धर्म-अर्थ-कामाः")
  assert reason is None
  assert cleaned == "धर्मार्थ-कामाः"

  # Rejects lost doubled consonant, broken halant-hyphen-vowel, unsafe markup, and dangling hyphen
  assert validate_devanagari_hyphen_edit("प्रत्यजानन्नरिन्दम", "प्रत्यजानन् अरिन्दम")[1] == "skeleton_mismatch"
  assert validate_devanagari_hyphen_edit("एवमस्तु", "एवम्-अस्तु")[1] == "halant_hyphen_vowel"
  assert validate_devanagari_hyphen_edit("तत्", "<tag>")[1] == "unsafe_chars"
  assert validate_devanagari_hyphen_edit("तत्", "तत्-")[1] == "dangling_part"
  assert validate_devanagari_hyphen_edit("तत्", "")[1] == "empty_or_non_str"


def test_build_and_apply_hyphenation_map_handles_trailing_line_hyphen_and_exclusion():
  raw_map = {
    "सुपुण्यगन्धाभिरलङ्कृताभि": "सुपुण्य-गन्धाभिर् अलङ्कृताभि",
    "प्रत्यजानन्नरिन्दम": "प्रत्यजानन् अरिन्दम",  # rejected mismatch
    "भर-तर्ष-भ": "भरतर्षभ",  # accepted cleanup of broken split
    "सुग्रीवेणाभ्युपस्थितः": "सुग्रीवेणाभ्युपस्थितः",  # unchanged skipped by default
  }
  accepted, rejected = build_validated_hyphenation_map(raw_map)
  assert accepted == {
    "सुपुण्यगन्धाभिरलङ्कृताभि": "सुपुण्य-गन्धाभिर् अलङ्कृताभि",
    "भर-तर्ष-भ": "भरतर्षभ",
  }
  assert len(rejected) == 1
  assert rejected[0][0] == "प्रत्यजानन्नरिन्दम"

  text = "सुपुण्यगन्धाभिरलङ्कृताभि-\nयद् वृत्तं भर-तर्ष-भ ।"
  out, count = apply_hyphenation_map(text, accepted)
  assert count == 2
  assert out == "सुपुण्य-गन्धाभिर् अलङ्कृताभि-\nयद् वृत्तं भरतर्षभ ।"

  # Does not partially mutate inside longer words
  untouched, count0 = apply_hyphenation_map("असुपुण्यगन्धाभिरलङ्कृताभि", accepted)
  assert count0 == 0
  assert untouched == "असुपुण्यगन्धाभिरलङ्कृताभि"
