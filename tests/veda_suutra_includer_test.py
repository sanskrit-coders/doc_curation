"""Tests for doc_curation_projects.veda.suutra_includer."""

from doc_curation_projects.veda.suutra_includer import (
  audit_slp1_mantra_coverage,
  extract_rk_vps_to_static,
  to_slp1_words,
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
