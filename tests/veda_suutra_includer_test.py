"""Tests for doc_curation_projects.veda.suutra_includer."""

from doc_curation.md.content_processor.include import transformer
from doc_curation_projects.veda.suutra_includer import (
  audit_slp1_mantra_coverage,
  extract_rk_vps_to_static,
  is_forbidden_canonical_target,
  is_fragile_details_pattern,
  is_taittiriya_or_shakala_target,
  make_details_pattern,
  to_slp1_words,
  upgrade_fragile_details_patterns,
)


def test_slp1_mantra_coverage_full_sandhi_and_abbrev():
  raw = "ओम् इ॒षे त्वा॑ ऊ॒र्जे त्वा॑ वा॒यवः॑ (सू २.१)"
  canon = "इ॒षे त्वा᳙ ऊ॒र्जे त्वा᳙ वा॒यव᳓ स्थोपा॒यव᳓ स्थ ।"
  rep = audit_slp1_mantra_coverage(raw, canon)
  assert rep.coverage == 1.0
  assert not rep.missing_words

  # Sandhi-joined match across words
  rep_sandhi = audit_slp1_mantra_coverage("नमो रुद्राय", "नमोरुद्राय ते नमः")
  assert rep_sandhi.coverage == 1.0

  # Abbreviated pratīka range
  rep_abbrev = audit_slp1_mantra_coverage(
    "देवस्य त्वा सवितुः प्रसव॰ प्रतिगृह्णामि",
    "दे॒वस्य॑ त्वा सवि॒तुः प्र॑स॒वेऽश्विनो॑र्बा॒हुभ्यां॑ पू॒ष्णो हस्ता॑भ्यां प्र॒तिगृ॑ह्णामि ॥",
  )
  assert rep_abbrev.used_abbrev_mode
  assert rep_abbrev.coverage == 1.0

  # Missing words caught cleanly
  rep_bad = audit_slp1_mantra_coverage("अग्निमीळे पुरोहितम्", "नमो ब्रह्मणे नमस्ते वायो")
  assert rep_bad.coverage == 0.0
  assert "agnimILe" in to_slp1_words("अग्निमीळे")


def test_extract_rk_vps_to_static(tmp_path):
  canon_dir = tmp_path / "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/yajUHShi/sarva-prastutiH/01"
  canon_dir.mkdir(parents=True)
  canon_file = canon_dir / "01.md"
  canon_file.write_text(
    '+++\ntitle = "01"\n+++\n\n'
    '<div class="js_include" newlevelforh1="4" title="विश्वास-प्रस्तुतिः" url="/vedAH_Rk/shAkalam/saMhitA/vishvAsa-prastutiH/01/01/01.md">\n'
    '</div>\n\n'
    '<details open><summary>विश्वास-प्रस्तुतिः - ऋक्</summary>\n\n'
    'इ॒षे त्वा᳙ ऊ॒र्जे त्वा᳙ ॥\n'
    '</details>\n\n'
    '<details><summary>सर्वाष् टीकाः</summary>\n\n'
    'टीका इषे त्वा।\n'
    '</details>\n\n'
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n'
    'वा॒यव᳓ स्थ ॥\n'
    '</details>\n',
    encoding="utf-8",
  )

  dry = extract_rk_vps_to_static(canon_file, {0}, hugo_base_dir=str(tmp_path), dry_run=True)
  assert dry["extracted"][0]["tot_ord"] == 2
  assert dry["orig_idx_to_new_top_idx"] == {1: 0}
  assert not (tmp_path / "vedAH_yajuH/static").exists()

  live = extract_rk_vps_to_static(canon_file, {0}, hugo_base_dir=str(tmp_path), dry_run=False)
  vp_out = tmp_path / "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/yajUHShi/Rk/vishvAsa-prastutiH/01/01" / live["extracted"][0]["fname"]
  st_out = tmp_path / "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/yajUHShi/Rk/sarvASh_TIkAH/01/01" / live["extracted"][0]["fname"]
  assert vp_out.is_file() and st_out.is_file()
  assert "इ॒षे त्वा᳙" in vp_out.read_text(encoding="utf-8")
  assert "टीका इषे त्वा" in st_out.read_text(encoding="utf-8")
  updated_canon = canon_file.read_text(encoding="utf-8")
  assert f'url="{live["extracted"][0]["vp_url"]}"' in updated_canon
  assert "वा॒यव᳓ स्थ" in updated_canon


def test_canonical_target_path_filters():
  # Taittirīya Sārasvata Kāṭhaka (*TK*) is allowed; Caraka-Kāṭhaka (*KS*) and Kapiṣṭhala are forbidden
  tk_content = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/kAThakam/sarva-prastutiH/1/5.md"
  tk_static = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/kAThakam/Rk/vishvAsa-prastutiH/1/01.md"
  ks_path = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH/01.md"
  kapisthala_only = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kaTha-kapiShTalAH/01.md"
  caraka_kathaka = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/kAThakam/saMhitA/01.md"
  assert not is_forbidden_canonical_target(tk_content)
  assert not is_forbidden_canonical_target(tk_static)
  assert is_taittiriya_or_shakala_target(tk_content)
  assert is_taittiriya_or_shakala_target(tk_static)
  for bad in ("", ks_path, kapisthala_only, caraka_kathaka, "kAThakam/saMhitA/01.md"):
    assert is_forbidden_canonical_target(bad)
    assert not is_taittiriya_or_shakala_target(bad)

  # Paddhati, mUlam, Bhattabhashkara, foreign śākhās vs allowed Taittirīya/Śākala targets
  mantradi_static = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/taittirIyam/sUtram/ApastambaH/gRhyam/paddhatiH/mantrAdi/01.md"
  other_paddhati = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/baudhAyanaH/gRhyam/paddhatiH/x.md"
  paraskara = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/vAjasaneyam/sUtram/pAraskara-gRhyam/01.md"
  rv_static = "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/vishvAsa-prastutiH/01/001/01_agnimILe.md"
  rv_khilam = "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/khilam/01.md"
  rv_content = "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/saMhitA/sarva-prastutiH/01/001.md"
  for forbidden in (
    other_paddhati,
    "/repo/taittirIyam/mUlam/01.md",
    "/repo/taittirIyam/private/01.md",
    "/repo/taittirIyam/bhaTTa-bhAskara-bhAShyam/01.md",
    "/repo/vedAH/atharva/paippalAdam/01.md",
    "/repo/vedAH_sAma/01.md",
  ):
    assert is_forbidden_canonical_target(forbidden)
    assert not is_taittiriya_or_shakala_target(forbidden)

  assert is_taittiriya_or_shakala_target(mantradi_static)
  assert is_taittiriya_or_shakala_target(rv_static)
  assert is_taittiriya_or_shakala_target(rv_khilam)
  assert not is_taittiriya_or_shakala_target(paraskara)
  assert not is_taittiriya_or_shakala_target(rv_content)


def test_make_details_pattern_and_transformer_parity():
  import pytest

  with pytest.raises(ValueError):
    make_details_pattern([], ["विश्वास-प्रस्तुतिः - ०१ क"])

  all_titles = [
    "विश्वास-प्रस्तुतिः - ०१ अग्निम्",
    "विश्वास-प्रस्तुतिः - ०१ अग्निम् (1/4 व्यत्यस्त-स्वराः)",
    "विश्वास-प्रस्तुतिः - ०२ वायुम्",
    "अन्या - विश्वास-प्रस्तुतिः - ०३ इन्द्रम्",
    "विश्वास-प्रस्तुतिः - ०३ इन्द्रम्",
    "विश्वास-प्रस्तुतिः - १० सूर्यम्",
    "विश्वास-प्रस्तुतिः - ७० तद् अप्य् (13/23 व्यत्यस्त-स्वराः)",
    "विश्वास-प्रस्तुतिः - ऋक् (यन्त्र-स्वरः)",
  ]

  # Single title that is a prefix of another distinct entry in all_titles gets exact ^...$ anchoring
  pat1 = make_details_pattern(["विश्वास-प्रस्तुतिः - ०१ अग्निम्"], all_titles)
  assert pat1 == "^विश्वास-प्रस्तुतिः - ०१ अग्निम्$"
  assert r"\-" not in pat1 and r"\ " not in pat1

  # Unique numbered single title drops incipit and volatile (N/P व्यत्यस्त-स्वराः) tag
  pat2 = make_details_pattern(["विश्वास-प्रस्तुतिः - ०२ वायुम्"], all_titles)
  assert pat2 == r"^विश्वास-प्रस्तुतिः - ०२(?:\s|$).*"

  pat70 = make_details_pattern(["विश्वास-प्रस्तुतिः - ७० तद् अप्य् (13/23 व्यत्यस्त-स्वराः)"], all_titles)
  assert pat70 == r"^विश्वास-प्रस्तुतिः - ७०(?:\s|$).*"
  # Survives future svara-count updates or complete tag removal
  assert transformer.filter_details_by_pattern(
    "<details open><summary>विश्वास-प्रस्तुतिः - ७० तद् अप्य् (2/23 व्यत्यस्त-स्वराः)</summary>\n\nBody\n</details>",
    details_pattern=pat70,
  )
  assert transformer.filter_details_by_pattern(
    "<details open><summary>विश्वास-प्रस्तुतिः - ७० तद् अप्य्</summary>\n\nBody\n</details>",
    details_pattern=pat70,
  )

  # Unnumbered block with volatile (यन्त्र-स्वरः) tag strips the volatile suffix
  pat_rk = make_details_pattern(["विश्वास-प्रस्तुतिः - ऋक् (यन्त्र-स्वरः)"], all_titles)
  assert pat_rk == r"^विश्वास-प्रस्तुतिः - ऋक्(?:\s|$).*"

  # Duplicate single title collapses cleanly
  assert make_details_pattern(["विश्वास-प्रस्तुतिः - ०२ वायुम्", "विश्वास-प्रस्तुतिः - ०२ वायुम्"], all_titles) == pat2

  # Numbered multi-title drops volatile/incipit cleanly; mixed/ambiguous multi-title composes clean JS-safe stems
  pat_mixed = make_details_pattern(
    ["विश्वास-प्रस्तुतिः - ०२ वायुम्", "अन्या - विश्वास-प्रस्तुतिः - ०३ इन्द्रम्"],
    all_titles,
  )
  assert pat_mixed.startswith("^(?:")
  assert r"\-" not in pat_mixed and r"\ " not in pat_mixed
  pat_compact = make_details_pattern(
    ["विश्वास-प्रस्तुतिः - ०२ वायुम्", "विश्वास-प्रस्तुतिः - १० सूर्यम्"],
    all_titles,
  )
  assert pat_compact == r"^विश्वास-प्रस्तुतिः - (?:०२|१०)(?:\s|$).*"

  # Anchoring protects विश्वास-प्रस्तुतिः - ०३ इन्द्रम् against अन्या - विश्वास-प्रस्तुतिः - ०३ इन्द्रम्
  pat_indram = make_details_pattern(["विश्वास-प्रस्तुतिः - ०३ इन्द्रम्"], all_titles)
  assert pat_indram == r"^विश्वास-प्रस्तुतिः - ०३(?:\s|$).*"

  # End-to-end verification with transformer.filter_details_by_pattern
  sample_md = "\n\n".join(
    f"<details open><summary>{t}</summary>\n\nBody of {t}\n</details>"
    for t in all_titles
  )
  for selected in (
    ["विश्वास-प्रस्तुतिः - ०१ अग्निम्"],
    ["विश्वास-प्रस्तुतिः - ०२ वायुम्"],
    ["विश्वास-प्रस्तुतिः - ७० तद् अप्य् (13/23 व्यत्यस्त-स्वराः)"],
    ["विश्वास-प्रस्तुतिः - ऋक् (यन्त्र-स्वरः)"],
    ["विश्वास-प्रस्तुतिः - ०२ वायुम्", "अन्या - विश्वास-प्रस्तुतिः - ०३ इन्द्रम्"],
    ["विश्वास-प्रस्तुतिः - ०२ वायुम्", "विश्वास-प्रस्तुतिः - १० सूर्यम्"],
    ["विश्वास-प्रस्तुतिः - ०३ इन्द्रम्", "विश्वास-प्रस्तुतिः - १० सूर्यम्"],
  ):
    pat = make_details_pattern(selected, all_titles)
    filtered = transformer.filter_details_by_pattern(sample_md, details_pattern=pat)
    for t in all_titles:
      expected = t in selected
      assert (f"Body of {t}" in filtered) is expected


def test_upgrade_fragile_details_patterns(tmp_path):
  target_dir = tmp_path / "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/AraNyakam/sarva-prastutiH"
  target_dir.mkdir(parents=True)
  (target_dir / "10.md").write_text(
    '+++\ntitle = "10"\n+++\n\n'
    '<details open><summary>विश्वास-प्रस्तुतिः - ०४ अनड्वाहम्</summary>\n\n'
    'अनड्वा᳓हम् अन्वा᳓रभामहे ।\n'
    '</details>\n\n'
    '<details open><summary>विश्वास-प्रस्तुतिः - ७० तद् अप्य् (13/23 व्यत्यस्त-स्वराः)</summary>\n\n'
    'त᳓द् अप्य् एष᳓ श्लो᳓को भवति ।\n'
    '</details>\n',
    encoding="utf-8",
  )

  host_dir = tmp_path / "vedAH_yajuH/content/taittirIyam/sUtram/baudhAyanaH/gRhyam/paddhatiH"
  host_dir.mkdir(parents=True)
  host = host_dir / "test.md"
  host.write_text(
    '+++\ntitle = "t"\n+++\n\n'
    '<div class="js_include" includetitle="false" newlevelforh1="5" unfilled detailsPattern="विश्वास\\-प्रस्तुतिः\\ \\-\\ ०४\\ अनड्वाहम्\\ \\(1/14\\ व्यत्यस्त\\-स्वराः\\)" url="/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/AraNyakam/sarva-prastutiH/10">\n'
    '<details open><summary>विश्वास-प्रस्तुतिः - ०४ अनड्वाहम् (1/14 व्यत्यस्त-स्वराः)</summary>\n\n'
    'stale body\n'
    '</details>\n'
    '</div>\n\n'
    '<div class="js_include" includetitle="false" newlevelforh1="5" unfilled detailsPattern="विश्वास\\-प्रस्तुतिः\\ \\-\\ ७०\\ तद्\\ अप्य्\\ \\(13/23\\ व्यत्यस्त\\-स्वराः\\)" url="/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/AraNyakam/sarva-prastutiH/10">\n'
    '</div>\n',
    encoding="utf-8",
  )

  assert is_fragile_details_pattern(r"विश्वास\-प्रस्तुतिः\ \-\ ०४")
  assert is_fragile_details_pattern(r"विश्वास-प्रस्तुतिः - ५\.१\b.*")
  assert not is_fragile_details_pattern(r"^विश्वास-प्रस्तुतिः - ७०(?:\s|$).*")

  dry = upgrade_fragile_details_patterns(host_dir, hugo_base_dir=str(tmp_path), dry_run=True)
  assert len(dry["changes"]) == 2
  assert "stale body" in host.read_text(encoding="utf-8")

  live = upgrade_fragile_details_patterns(host_dir, hugo_base_dir=str(tmp_path), dry_run=False)
  assert len(live["changes"]) == 2
  updated = host.read_text(encoding="utf-8")
  assert r'detailsPattern="^विश्वास-प्रस्तुतिः - ०४(?:\s|$).*"' in updated
  assert r'detailsPattern="^विश्वास-प्रस्तुतिः - ७०(?:\s|$).*"' in updated
  assert "अनड्वा᳓हम् अन्वा᳓रभामहे" in updated
  assert "stale body" not in updated
