"""Unit tests for merging goraxapura-pAThaH + nIla-kaNTha-chatur-dharaH -> audIchya-pAThaH."""
from __future__ import annotations

import pytest

import doc_curation.sanskrit.hyphenator as hyphenator_mod
from doc_curation.md.content_processor.details import common as details_common
from doc_curation_projects.puraaNa.mahaabhaarata import audichya_merger as am


def test_rename_gp_summaries_idempotent_and_preserves_other_titles():
  src = (
    "+++\n"
    'title = "०८०"\n'
    "+++\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>भागसूचना</summary>\n\nप्रथमोऽध्यायः\n</details>\n\n"
    "<details><summary>सूचना (हिन्दी)</summary>\n\nविषयः\n</details>\n"
    "</details>\n\n"
    "<details open><summary>मूलम् (वचनम्)</summary>\n\nसंजय उवाच\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nश्लोकः ॥ १ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\nश्लोकः ॥ १ ॥\n</details>\n\n"
    "<details><summary>अनुवाद (हिन्दी)</summary>\n\nहिन्दी ॥१॥\n</details>\n\n"
    "<details><summary>अनुवाद (कन्नड)</summary>\n\nकन्नड\n</details>\n\n"
    "<details><summary>मूलम् - GRETIL</summary>\n\nअतिरिक्तम्\n</details>\n\n"
    "<details><summary>मूलम् (समाप्तिः)</summary>\n\nइति ॥\n</details>\n\n"
    "<details><summary>अनुवाद (हिन्दी - समाप्ति)</summary>\n\nसमाप्त ॥\n</details>\n"
    "</details>\n"
  )
  once = am.rename_gp_summaries_in_markdown(src)
  twice = am.rename_gp_summaries_in_markdown(once)
  assert once == twice
  assert details_common.has_balanced_details(once)
  for expected in (
    "<summary>मूलम् (गोरक्षपुर-पाठः)</summary>",
    "<summary>मूलम् (वचनम्) (गोरक्षपुर-पाठः)</summary>",
    "<summary>मूलम् (समाप्तिः) (गोरक्षपुर-पाठः)</summary>",
    "<summary>अनुवाद (हिन्दी) (गोरक्षपुर-पाठः)</summary>",
    "<summary>अनुवाद (हिन्दी - समाप्ति) (गोरक्षपुर-पाठः)</summary>",
    "<summary>सूचना (हिन्दी) (गोरक्षपुर-पाठः)</summary>",
    "<summary>मूलम् - GRETIL</summary>",
    "<summary>अनुवाद (कन्नड)</summary>",
    "<summary>भागसूचना</summary>",
  ):
    assert expected in once


def test_is_same_mula_as_gp():
  # Pure punctuation / ZWNJ / avagraha / space / anusvara / speaker equivalence
  assert am.is_same_mula_as_gp(
    "भवान् भीष्मश्च कर्णश्च कृपश्च समितिंजयः ।  \nअद्\u200cभिर्मूलफलैस्तथा परे ॥ १ ॥",
    "भवान्भीष्मश्च कर्णश्च कृपश्च समितिञ्जयः।  \nअद्भिर्मूलफलैस्तथाऽपरे ॥१॥",
  )
  assert am.is_same_mula_as_gp(
    "साहं तव सुतस्यास्य तद् रक्षो ननु पातितम् ॥ १३ ॥",
    "साऽहं तव सुतस्यास्य तद्रक्षो ननु पातितम् ॥१३॥",
  )
  # Leading speaker separated into GP मूलम् (वचनम्), including sandhied रुवाच
  assert am.is_same_mula_as_gp(
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥ १ ॥",
    "धृतराष्ट्र उवाच ।  \nधर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥१॥",
    gp_prev_vachana="धृतराष्ट्र उवाच",
  )
  assert am.is_same_mula_as_gp(
    "ततोऽभ्रशिखराकारैरधो भूमेः प्रतिष्ठितम् ॥ १ ॥",
    "सौतिरुवाच।  \nततोऽभ्रशिखराकारैरधोभूमेः प्रतिष्ठितम्॥१॥",
    gp_prev_vachana="सौतिरुवाच",
  )
  # Different speaker -> genuine diff
  assert not am.is_same_mula_as_gp(
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥ १ ॥",
    "संजय उवाच ।  \nधर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥१॥",
    gp_prev_vachana="धृतराष्ट्र उवाच",
  )
  # Genuine pāṭhabheda -> False
  assert not am.is_same_mula_as_gp(
    "अपृच्छत् स तपोवृद्धिं सद्भिश्चैवाभिपूजितः ॥ ४ ॥",
    "अपृच्छन्स तपोवृद्धिं सद्भिश्चैवाभिपूजितः ॥४॥",
  )


def test_merge_nk_into_gp_m_to_1_diff_and_extra_trailing_before_colophon(monkeypatch):
  monkeypatch.setattr(hyphenator_mod, "hyphene", lambda t, clause_newlines=False: t)

  gp_md = (
    "+++\n"
    'title = "००१"\n'
    "+++\n\n"
    "<details open><summary>मूलम् (वचनम्)</summary>\n\nधृतराष्ट्र उवाच\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ।  \n"
    "मामकाः पाण्डवाश्चैव किमकुर्वत संजय ॥ १ ॥  \n"
    "दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा ।  \n"
    "आचार्यमुपसंगम्य राजा वचनमब्रवीत् ॥ २ ॥\n"
    "</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ।  \n"
    "मामकाः पाण्डवाश्चैव किमकुर्वत संजय ॥ १ ॥  \n"
    "दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा ।  \n"
    "आचार्यमुपसंगम्य राजा वचनमब्रवीत् ॥ २ ॥\n"
    "</details>\n\n"
    "<details><summary>अनुवाद (हिन्दी)</summary>\n\nहिन्दी १-२\n</details>\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "पश्यैतां पाण्डुपुत्राणामाचार्य महतीं चमूम् ।  \n"
    "व्यूढां द्रुपदपुत्रेण तव शिष्येण धीमता ॥ ३ ॥\n"
    "</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "पश्यैतां पाण्डुपुत्राणामाचार्य महतीं चमूम् ।  \n"
    "व्यूढां द्रुपदपुत्रेण तव शिष्येण धीमता ॥ ३ ॥\n"
    "</details>\n\n"
    "<details><summary>अनुवाद (हिन्दी)</summary>\n\nहिन्दी ३\n</details>\n\n"
    "<details><summary>मूलम् (समाप्तिः)</summary>\n\nइति प्रथमोऽध्यायः ॥ १ ॥\n</details>\n\n"
    "<details><summary>अनुवाद (हिन्दी - समाप्ति)</summary>\n\nसमाप्त ॥ १ ॥\n</details>\n"
    "</details>\n"
  )

  # NK splits 1 and 2 identically, differs on 3, and adds an unmatched extra verse 4 at the end
  nk_md = (
    "+++\n"
    'title = "001"\n'
    "+++\n"
    "<details open><summary>मूलम् - 001</summary>\n\n"
    "धृतराष्ट्र उवाच ।  \n"
    "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ।  \n"
    "मामकाः पाण्डवाश्चैव किमकुर्वत सञ्जय ॥१॥\n"
    "</details>\n\n"
    "<details><summary>नील-कण्ठ–चतुर्-धरः - 001</summary>\n\nभाष्य १ ॥१॥\n</details>\n\n"
    "<details open><summary>मूलम् - 002</summary>\n\n"
    "दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा ।  \n"
    "आचार्यमुपसङ्गम्य राजा वचनमब्रवीत् ॥२॥\n"
    "</details>\n\n"
    "<details><summary>नील-कण्ठ–चतुर्-धरः - 002</summary>\n\nभाष्य २ ॥२॥\n</details>\n\n"
    "<details open><summary>मूलम् - 003</summary>\n\n"
    "पश्यैतां पाण्डुपुत्राणामाचार्य महतीं चमूम् ।  \n"
    "व्यूढां द्रुपदपुत्रेण तव शिष्येण वेधसा ॥३॥\n"
    "</details>\n\n"
    "<details><summary>नील-कण्ठ–चतुर्-धरः - 003</summary>\n\nभाष्य ३ ॥३॥\n</details>\n\n"
    "<details open><summary>मूलम् - 004</summary>\n\n"
    "अतिरिक्तो नूतनः श्लोकः पूर्वोक्तात् सर्वतोऽन्यः ।  \n"
    "व्याख्यातो नीलकण्ठेन सद्भिर्ज्ञेयः स सर्वदा ॥४॥\n"
    "</details>\n\n"
    "<details><summary>नील-कण्ठ–चतुर्-धरः - 004</summary>\n\nभाष्य ४ ॥४॥\n</details>\n"
  )

  merged, stats = am.merge_nk_into_gp_chapter(gp_md, nk_md)
  assert details_common.has_balanced_details(merged)
  assert stats["matched_nk"] == 3
  assert stats["extra_nk"] == 1
  # Cluster 0 matches verses 1+2 identically (with anusvara & speaker), so only 1 differing mula (verse 3)
  assert stats["mula_same"] == 1
  assert stats["mula_diff"] == 1
  assert merged.count("<summary>मूलम् (नील-कण्ठ-पाठः)</summary>") == 2  # verse 3 + extra verse 4
  assert "भाष्य १ ॥१॥\n\nभाष्य २ ॥२॥" in merged
  assert "विश्वास-प्रस्तुतिः - अधिकः पाठः (नील-कण्ठ-पाठः)" in merged
  # Trailing extra verse must appear BEFORE chapter closing colophon
  assert merged.index("अतिरिक्तो नूतनः") < merged.index("मूलम् (समाप्तिः) (गोरक्षपुर-पाठः)")
  assert "<summary>अनुवाद (हिन्दी - समाप्ति) (गोरक्षपुर-पाठः)</summary>" in merged


def test_run_pipeline_rename_merge_and_preserve_tika(tmp_path, monkeypatch):
  monkeypatch.setattr(hyphenator_mod, "hyphene", lambda t, clause_newlines=False: t)

  gp_root = tmp_path / "goraxapura-pAThaH"
  nk_root = tmp_path / "nIla-kaNTha-chatur-dharaH"
  aud_root = tmp_path / "audIchya-pAThaH"

  (gp_root / "_index.md").parent.mkdir(parents=True)
  (gp_root / "_index.md").write_text('+++\ntitle = "+गोरक्षपुर-पाठः"\n+++\n')
  ch1 = gp_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva/001_test.md"
  ch1.parent.mkdir(parents=True)
  ch1.write_text(
    '+++\ntitle = "००१"\n+++\n'
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nधर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥ १ ॥\n</details>\n\n'
    '<details><summary>सर्वाष् टीकाः</summary>\n\n'
    '<details><summary>मूलम्</summary>\n\nधर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥ १ ॥\n</details>\n\n'
    '<details><summary>अनुवाद (हिन्दी)</summary>\n\nहिन्दी\n</details>\n</details>\n'
  )
  # Special dir file should NOT get Gorakhpur suffixes
  tika_p = gp_root / "sarva-prastutiH/01_Adiparva/TIkA/note.md"
  tika_p.parent.mkdir(parents=True)
  tika_p.write_text('+++\ntitle = "note"\n+++\n<details><summary>मूलम्</summary>\n\nअपौरुषेयम्\n</details>\n')

  nk_ch1 = nk_root / "01_Adi-parva/01_anukramaNikA-parva/001.md"
  nk_ch1.parent.mkdir(parents=True)
  nk_ch1.write_text(
    '+++\ntitle = "001"\n+++\n'
    '<details open><summary>मूलम् - 001</summary>\n\nधर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥१॥\n</details>\n\n'
    '<details><summary>नील-कण्ठ–चतुर्-धरः - 001</summary>\n\nटीका १\n</details>\n'
  )
  nk_only = nk_root / "01_Adi-parva/07_sambhava-parva/104.md"
  nk_only.parent.mkdir(parents=True)
  nk_only.write_text(
    '+++\ntitle = "104"\n+++\n'
    '<details open><summary>मूलम् - 001</summary>\n\nजामदग्न्येन रामेण पितुर्वधममृष्यता ॥१॥\n</details>\n'
  )

  totals = am.run_pipeline(
    gp_root=gp_root,
    nk_root=nk_root,
    audichya_root=aud_root,
    max_workers=1,
    cleanup_nk=True,
  )
  assert totals["unbalanced"] == 0
  assert not gp_root.exists()
  assert not nk_root.exists()
  assert (aud_root / "_index.md").read_text().find("+औदीच्य-पाठः") != -1
  merged_ch1 = (aud_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva/001_test.md").read_text()
  assert "<summary>मूलम् (गोरक्षपुर-पाठः)</summary>" in merged_ch1
  assert "<summary>अनुवाद (हिन्दी) (गोरक्षपुर-पाठः)</summary>" in merged_ch1
  assert "<summary>नील-कण्ठ–चतुर्-धरः</summary>" in merged_ch1
  assert "<summary>मूलम् (नील-कण्ठ-पाठः)</summary>" not in merged_ch1  # omitted because identical
  assert (aud_root / "sarva-prastutiH/01_Adiparva/07_sambhavaparva/07_niyogaH/103b_nIlakaNTha-pAThaH.md").is_file()
  # Special TIkA dir left untouched
  assert "<summary>मूलम्</summary>" in (aud_root / "sarva-prastutiH/01_Adiparva/TIkA/note.md").read_text()


@pytest.mark.skipif(not am.AUDICHYA_ROOT.is_dir(), reason="audIchya-pAThaH not yet generated")
def test_live_audichya_spot_check():
  sample = next((am.AUDICHYA_ROOT / "sarva-prastutiH").rglob("001_anukramaNikAparva.md"), None)
  if sample is None:
    pytest.skip("Sample chapter absent")
  txt = sample.read_text(encoding="utf-8")
  assert details_common.has_balanced_details(txt)
  assert "<summary>मूलम् (गोरक्षपुर-पाठः)</summary>" in txt
  assert "<summary>नील-कण्ठ–चतुर्-धरः</summary>" in txt


def test_parse_nk_chapter_skips_todo_missing():
  nk = (
    "+++\ntitle = \"002\"\n+++\n"
    "<details open><summary>मूलम् - 001</summary>\n\nश्लोकः ॥१॥\n</details>\n"
    "<details open><summary>मूलम् - 002</summary>\n\nTODO: MISSING\n</details>\n"
  )
  units = am.parse_nk_chapter(nk)
  assert len(units) == 1
  assert units[0].mula_raw.strip() == "श्लोकः ॥१॥"


def test_repair_swallowed_audio_details_recovers_clusters():
  broken = (
    "+++\n"
    'title = "१८३"\n'
    "+++\n"
    "<details open><summary>श्रावणम् (द्युगङ्गा)</summary>\n\n"
    '<div class="audioEmbed" src="p01.mp3"></div>\n\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nश्लोकः १ ॥ १ ॥\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nश्लोकः १ ॥ १ ॥\n</details>\n\n"
    '<div class="audioEmbed" src="p02.mp3"></div>\n</details>\n'
  )
  fixed = am._repair_swallowed_audio_details(broken)
  assert details_common.has_balanced_details(fixed)
  assert fixed.index("p02.mp3") < fixed.index("<summary>विश्वास-प्रस्तुतिः</summary>")
  nk = (
    "+++\ntitle = \"184\"\n+++\n"
    "<details open><summary>मूलम् - 001</summary>\n\nश्लोकः १ ॥१॥\n</details>\n"
    "<details><summary>नील-कण्ठ–चतुर्-धरः - 001</summary>\n\nटीका १\n</details>\n"
  )
  merged, st = am.merge_nk_into_gp_chapter(broken, nk)
  assert st["matched_nk"] == 1
  assert "<summary>नील-कण्ठ–चतुर्-धरः</summary>" in merged


def test_prune_redundant_nk_mula_in_text_removes_avagraha_and_speaker_only():
  sample = (
    "+++\n"
    'title = "००१"\n'
    "+++\n\n"
    "<details open><summary>मूलम् (वचनम्) (गोरक्षपुर-पाठः)</summary>\n\nसौतिरुवाच\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nतथा परे ॥ १ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम् (गोरक्षपुर-पाठः)</summary>\n\nतथा परे ॥ १ ॥\n</details>\n\n"
    "<details><summary>मूलम् (नील-कण्ठ-पाठः)</summary>\n\nसौतिरुवाच।  \nतथाऽपरे॥१॥\n</details>\n\n"
    "<details><summary>नील-कण्ठ–चतुर्-धरः</summary>\n\nटीका १\n</details>\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nयत् अन्यत् ॥ २ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम् (गोरक्षपुर-पाठः)</summary>\n\nयत् अन्यत् ॥ २ ॥\n</details>\n\n"
    "<details><summary>मूलम् (नील-कण्ठ-पाठः)</summary>\n\nयत् किञ्चित् ॥२॥\n</details>\n"
    "</details>\n"
  )
  pruned, cnt = am.prune_redundant_nk_mula_in_text(sample)
  assert cnt == 1
  assert details_common.has_balanced_details(pruned)
  assert "तथाऽपरे" not in pruned
  assert "<summary>नील-कण्ठ–चतुर्-धरः</summary>" in pruned
  assert "यत् किञ्चित् ॥२॥" in pruned
