"""Unit tests for Devanāgarī hyphenation token-map validation and application."""
import json
from pathlib import Path

from doc_curation.sanskrit.hyphenator import (
  apply_hyphenation_map,
  apply_hyphenation_map_to_details_dir,
  apply_hyphenation_map_to_details_text,
  build_validated_hyphenation_map,
  collect_long_tokens_in_details_dir,
  collect_long_unsplit_devanagari_tokens,
  curate_details_dir,
  curate_residual_tokens_with_llm,
  has_suspicious_consonant_bridge_split,
  is_valid_devanagari_hyphen_edit,
  partition_tokens_with_hyphene,
  validate_devanagari_hyphen_edit,
)


def test_collect_long_unsplit_devanagari_tokens():
  sample = (
    "एवमृग्भिश्चान्यैरस्तुवत्। रथाश्वेभ-नरेन्द्राणां धर्मः\n"
    "ॐ नमः सर्वविघ्नविनायकेभ्यः। पर्यश्रवसमिन्द्राभम्॥१॥\n"
    "एवमृग्भिश्चान्यैरस्तुवत् पर्यश्रवसमिन्द्राभं ।\n"
  )
  got = collect_long_unsplit_devanagari_tokens(sample, min_slp1_chars=20)
  assert got == ["एवमृग्भिश्चान्यैरस्तुवत्", "सर्वविघ्नविनायकेभ्यः", "पर्यश्रवसमिन्द्राभम्", "पर्यश्रवसमिन्द्राभं"]


def test_validate_devanagari_hyphen_edit_guards():
  # Valid separable sandhi + samāsa splits (including valid मध्व्-अरिः compound yaṇ seam)
  assert is_valid_devanagari_hyphen_edit("एवमृग्भिश्चान्यैरस्तुवत्", "एवम् ऋग्भिश् चान्यैर् अस्तुवत्")
  assert is_valid_devanagari_hyphen_edit("रथाश्वेभनरेन्द्राणां", "रथाश्वेभ-नरेन्द्राणां")
  assert is_valid_devanagari_hyphen_edit("प्रत्यजानन्नरिन्दम", "प्रत्यजानन्न् अरिन्दम")
  assert is_valid_devanagari_hyphen_edit("मध्वरिः", "मध्व्-अरिः")
  assert is_valid_devanagari_hyphen_edit("देवज", "देव-ज")

  # Rejoins inline dīrgha/guṇa merger violations automatically while preserving skeleton
  cleaned, reason = validate_devanagari_hyphen_edit("धर्मार्थकामाः", "धर्म-अर्थ-कामाः")
  assert reason is None
  assert cleaned == "धर्मार्थ-कामाः"

  # Rejects lost doubled consonant, m-halant-hyphen-vowel, unsafe markup, and dangling hyphen
  assert validate_devanagari_hyphen_edit("प्रत्यजानन्नरिन्दम", "प्रत्यजानन् अरिन्दम")[1] == "skeleton_mismatch"
  assert validate_devanagari_hyphen_edit("एवमस्तु", "एवम्-अस्तु")[1] == "halant_hyphen_vowel"
  assert validate_devanagari_hyphen_edit("धर्मार्थावभिसंत्यज्य", "धर्म-ार्थाव् अभिसंत्यज्य")[1] == "dangling_mark"
  assert validate_devanagari_hyphen_edit("अव्यक्तैकत्वम्", "अव्यक्त-ैकत्वम्")[1] == "dangling_mark"
  assert is_valid_devanagari_hyphen_edit("्यास्त्रसम्पन्नः", "्यास्त्र-सम्पन्नः")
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

  text = "सुपुण्यगन्धाभिरलङ्कृताभि-\nयद् वृत्तं भर-तर्ष-भ।।"
  out, count = apply_hyphenation_map(text, accepted)
  assert count == 2
  assert out == "सुपुण्य-गन्धाभिर् अलङ्कृताभि-\nयद् वृत्तं भरतर्षभ।।"

  # Does not partially mutate inside longer words or across hyphens/en-dashes
  untouched, count0 = apply_hyphenation_map(
    "असुपुण्यगन्धाभिरलङ्कृताभि धर्म–सुपुण्यगन्धाभिरलङ्कृताभि", accepted
  )
  assert count0 == 0
  assert untouched == "असुपुण्यगन्धाभिरलङ्कृताभि धर्म–सुपुण्यगन्धाभिरलङ्कृताभि"


def test_collect_and_apply_hyphenation_map_in_details_dir(tmp_path: Path):
  chapter = tmp_path / "001.md"
  chapter.write_text(
    "+++\ntitle = 'test'\n+++\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "ॐ नमः सर्वविघ्नविनायकेभ्यः।\n</details>\n\n"
    "<details><summary>विश्वास-प्रस्तुतिः - अधिकः पाठः (पालिमारु-पाठः)</summary>\n\n"
    "रथाश्वेभनरेन्द्राणां\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "सर्वविघ्नविनायकेभ्यः।\n</details>\n",
    encoding="utf-8",
  )
  collected = collect_long_tokens_in_details_dir(tmp_path, min_slp1_chars=20)
  assert list(collected) == ["सर्वविघ्नविनायकेभ्यः"]

  # Helper handles raw text transformation on matching blocks only
  new_md, n_blk, n_tok = apply_hyphenation_map_to_details_text(
    chapter.read_text(encoding="utf-8"),
    {"सर्वविघ्नविनायकेभ्यः": "सर्व-विघ्न-विनायकेभ्यः"},
  )
  assert (n_blk, n_tok) == (1, 1)
  assert "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nॐ नमः सर्व-विघ्न-विनायकेभ्यः।" in new_md
  assert "<details><summary>मूलम्</summary>\n\nसर्वविघ्नविनायकेभ्यः।" in new_md

  stats = apply_hyphenation_map_to_details_dir(
    tmp_path,
    {"सर्वविघ्नविनायकेभ्यः": "सर्व-विघ्न-विनायकेभ्यः", "bad": "mutated"},
    apply=True,
  )
  assert stats == {
    "accepted_keys": 1,
    "rejected_keys": 1,
    "files_checked": 1,
    "files_modified": 1,
    "blocks_modified": 1,
    "token_replacements": 1,
  }
  on_disk = chapter.read_text(encoding="utf-8")
  assert "सर्व-विघ्न-विनायकेभ्यः।" in on_disk
  assert "<details><summary>मूलम्</summary>\n\nसर्वविघ्नविनायकेभ्यः।" in on_disk
  assert "रथाश्वेभनरेन्द्राणां" in on_disk


def test_consonant_bridge_detection_and_partition_with_hyphene(monkeypatch):
  assert has_suspicious_consonant_bridge_split("विक्रमम् एक-माहुस्तदा")
  assert has_suspicious_consonant_bridge_split("वड-वामुख-दीप्ताग्नेस्")
  assert has_suspicious_consonant_bridge_split("समागतैस्तैर्भुज-गेन्द्र-मुख्यैः")
  assert not has_suspicious_consonant_bridge_split("कृष्ण-नयनस् ताम्र-वर्णो")
  assert not has_suspicious_consonant_bridge_split("शास्त्र-धर्मार्थ-तत्त्व-वित्")

  accepted, rejected = build_validated_hyphenation_map(
    {
      "विक्रममेकमाहुस्तदा": "विक्रमम् एक-माहुस्तदा",
      "ताम्रवर्णोऽथ": "ताम्र-वर्णोऽथ",
    },
    reject_consonant_bridge=True,
  )
  assert accepted == {"ताम्रवर्णोऽथ": "ताम्र-वर्णोऽथ"}
  assert len(rejected) == 1 and rejected[0][2] == "consonant_bridge"

  import doc_curation.sanskrit.hyphenator as hyp_pkg

  fake_outputs = {
    "दिव्यानामस्त्राणामप्रसन्नताम्": "दिव्यानाम्-अस्त्राणाम्-अप्रसन्नताम्",  # recovered to spaces
    "विक्रममेकमाहुस्तदा": "विक्रमम् एक-माहुस्तदा",  # rejected bridge -> residual
    "असम्भव्यम्": "असम्भव्यम्",  # unchanged -> residual
  }
  monkeypatch.setattr(
    hyp_pkg,
    "hyphene",
    lambda text: "\n".join(fake_outputs.get(line, line) for line in text.splitlines()),
  )
  vetted, residual = partition_tokens_with_hyphene({k: k for k in fake_outputs})
  assert vetted == {"दिव्यानामस्त्राणामप्रसन्नताम्": "दिव्यानाम् अस्त्राणाम् अप्रसन्नताम्"}
  assert set(residual) == {"विक्रममेकमाहुस्तदा", "असम्भव्यम्"}


def test_curate_residual_tokens_with_llm_and_curate_details_dir(tmp_path: Path, monkeypatch):
  ckpt = tmp_path / "ckpt.json"
  rej = tmp_path / "rej.json"
  calls = []

  def fake_llm(prompt: str) -> str:
    calls.append(prompt)
    if len(calls) == 1:
      return "```json\n" + json.dumps({
        "सर्वविघ्नविनायकेभ्यः": "सर्व-विघ्न-विनायकेभ्यः",
        "धर्मार्थावभिसन्त्यज्य": "धर्म-ार्थाव् अभिसन्त्यज्य",  # triggers dangling_mark -> repaired next
      }, ensure_ascii=False) + "\n```"
    return json.dumps({"धर्मार्थावभिसन्त्यज्य": "धर्मार्थाव् अभिसन्त्यज्य"}, ensure_ascii=False)

  curated, rem_rej = curate_residual_tokens_with_llm(
    {"सर्वविघ्नविनायकेभ्यः": "ctx1", "धर्मार्थावभिसन्त्यज्य": "ctx2"},
    checkpoint_path=ckpt,
    rejected_path=rej,
    batch_size=10,
    llm_json_fn=fake_llm,
  )
  assert len(calls) == 2
  assert curated == {
    "सर्वविघ्नविनायकेभ्यः": "सर्व-विघ्न-विनायकेभ्यः",
    "धर्मार्थावभिसन्त्यज्य": "धर्मार्थाव् अभिसन्त्यज्य",
  }
  assert rem_rej == {}
  assert json.loads(ckpt.read_text(encoding="utf-8")) == curated

  # End-to-end deterministic directory helper (use_llm=False)
  chapter = tmp_path / "md" / "001.md"
  chapter.parent.mkdir()
  chapter.write_text(
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "सर्वविघ्नविनायकेभ्यः\n</details>\n",
    encoding="utf-8",
  )
  import doc_curation.sanskrit.hyphenator as hyp_pkg

  monkeypatch.setattr(hyp_pkg, "hyphene", lambda t: t.replace("सर्वविघ्नविनायकेभ्यः", "सर्व-विघ्न-विनायकेभ्यः"))
  stats = curate_details_dir(chapter.parent, apply=True)
  assert stats["long_tokens_found"] == 1
  assert stats["hyphene_vetted"] == 1
  assert stats["residual_after_hyphene"] == 0
  assert stats["token_replacements"] == 1
  assert "सर्व-विघ्न-विनायकेभ्यः" in chapter.read_text(encoding="utf-8")
