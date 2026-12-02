"""Unit tests for doc_curation.sanskrit.accent.auditor."""

from __future__ import annotations

import json
from pathlib import Path

from doc_curation.sanskrit.accent.auditor import (
  audit_directory_trees,
  audit_padapatha_markdown,
  audit_vp_file_for_tiikaa_includes,
  extract_canonical_padapatha_blocks,
  main as auditor_main,
)


def test_extract_canonical_blocks_skips_js_include():
  md = """
<div class="js_include" url="/foo/bar.md">
<details><summary>मूलम्</summary>

अ॒ग्निम् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अग्नि᳓म् (*TS*-293)
</details>
</div>

<details><summary>मूलम्</summary>

इ॒मम् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- इम᳓म् (*TS*-107)
</details>
<details><summary>हरदत्तः</summary>

इमम् इति ।
</details>
"""
  blocks = extract_canonical_padapatha_blocks(md)
  assert len(blocks) == 1
  assert "इम᳓म्" in blocks[0].pp_body
  assert "हरदत्तः" in blocks[0].commentaries


def test_commentator_missing_and_unstated_svara_checks():
  md = """
<details><summary>मूलम्</summary>

अ॒ग्निम् आ॒र्द्रया॑ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अग्नि᳓म् (*TS*-293 — भास्करः)
- आर्द्र᳓या (*TB*-1, पा॰ ३.१.३ — हरदत्तः)
- एजा᳓य (छान्दसो जकारः — हरदत्तः)
</details>
<details><summary>हरदत्तः</summary>

आर्द्रया आज्याक्तया । एजाय एतेर्लिटि छान्दसो जकारः ।
</details>
"""
  findings, n_blocks = audit_padapatha_markdown(md, path="test.md", include_validator_issues=False)
  assert n_blocks == 1
  cats = [(f.category, f.line) for f in findings]
  assert any(c == "commentator_missing_block" and "अग्नि᳓म्" in ln for c, ln in cats)
  assert any(c == "commentator_unstated_svara" and "आर्द्र᳓या" in ln for c, ln in cats)
  # Genuine Haradatta remark ("छान्दसो जकारः") must NOT be flagged
  assert not any("एजा᳓य" in ln for _, ln in cats)


def test_ekadesha_vocative_mw_svarita_and_false_compound_diagnostics():
  md = """
<details><summary>मूलम्</summary>

अ॒प्सुजा॑त आर्द्रया॑रण्य॒ देवि॑ दि॒श्याः॑ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 5/5 व्यत्यस्त-स्वराः)</summary>

- अप्सु-जात → **अप्सु᳓-जात** (पा॰ ६.१.१९८)
- आर्द्र᳓या᳓ → **आर्द्र᳓या** (*TB*-1)
- अरण्या (प्रातिपदिकम् अ᳓रण्य (*MW*))
- देवि → **दे᳓वि** (पा॰ ६.१.१९८, *TS*-1)
- दिश्याः᳓ → **दि᳓श्याः** (प्रातिपदिकम् दि᳓श्य (*MW*))
</details>
<details><summary>भट्टभास्कर-टीका</summary>

हे देवि!
</details>
"""
  vp = "अप्सु᳓ जात आर्द्र᳓याऽरण्या देवि! दिश्याः᳙ ।"
  findings, _ = audit_padapatha_markdown(md, path="diag.md", paired_vp_text=vp, include_validator_issues=False)
  cats = {f.category for f in findings}
  assert "false_compound_candidate" in cats
  assert "ekadesha_multi_accent_ar" in cats
  assert "non_initial_61198_vocative" in cats
  assert "possible_missed_vocative" in cats
  assert "mw_only_arrow" in cats
  assert "mula_svarita_misread" in cats


def test_svarita_824_placement_check():
  md = """
<details><summary>मूलम्</summary>

श्व॑श्र्वः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- श्व᳙श्र्वः (उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४)
- त᳙त्र (उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="yan.md", include_validator_issues=False)
  hits = [f for f in findings if f.category == "svarita_824_placement"]
  assert len(hits) == 1
  assert "त᳙त्र" in hits[0].line


def test_vp_includes_tiikaa_and_directory_cli(tmp_path: Path):
  vp_dir = tmp_path / "vishvAsa-prastutiH"
  tk_dir = tmp_path / "sarvASh_TIkAH"
  vp_dir.mkdir()
  tk_dir.mkdir()

  bad_vp = vp_dir / "01_test.md"
  bad_vp.write_text(
    '+++\ntitle = "01"\n+++\n'
    '<div class="js_include" url="/vedAH_yajuH/taittirIyam/foo/sarvASh_TIkAH/01_other.md"></div>\n',
    encoding="utf-8",
  )
  assert len(audit_vp_file_for_tiikaa_includes(bad_vp.read_text(encoding="utf-8"), path="01_test.md")) == 1

  tk_file = tk_dir / "01_test.md"
  tk_file.write_text(
    "<details><summary>मूलम्</summary>\n\nअ॒ग्निम् ।\n</details>\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- अग्नि᳓म् (*TS*-293)\n</details>\n",
    encoding="utf-8",
  )

  report = audit_directory_trees([str(tmp_path)], base_dir=str(tmp_path))
  assert report.files_scanned == 1
  assert report.blocks_scanned == 1
  assert report.counts() == {"vp_includes_tiikaa": 1}

  out_json = tmp_path / "report.json"
  rc = auditor_main([str(tmp_path), "--base-dir", str(tmp_path), "--json", str(out_json)])
  assert rc == 0
  payload = json.loads(out_json.read_text(encoding="utf-8"))
  assert payload["counts"] == {"vp_includes_tiikaa": 1}


def test_ek_external_padapatha_flagged_while_non_ek_and_intra_ek_allowed(tmp_path: Path):
  ek_vp = tmp_path / "ekAgnikANDam/vishvAsa-prastutiH/1_06"
  ek_tk = tmp_path / "ekAgnikANDam/sarvASh_TIkAH/1_06"
  ta_vp = tmp_path / "AraNyakam/Rk/vishvAsa-prastutiH/06"
  ta_tk = tmp_path / "AraNyakam/Rk/sarvASh_TIkAH/06"
  for d in (ek_vp, ek_tk, ta_vp, ta_tk):
    d.mkdir(parents=True)

  # 1. EK with external RV include + canonical padapatha -> flagged
  (ek_vp / "01_ext.md").write_text(
    '+++\ntitle = "01"\n+++\n<div class="js_include" url="/vedAH_Rk/shAkalam/saMhitA/vishvAsa-prastutiH/10/085/01.md">x</div>\n',
    encoding="utf-8",
  )
  (ek_tk / "01_ext.md").write_text(
    "<details><summary>मूलम्</summary>\n\nअ॒ग्निम् ।\n</details>\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- अग्नि᳓म् (*TS*-293)\n</details>\n",
    encoding="utf-8",
  )

  # 2. Intra-EK include + canonical padapatha -> allowed
  (ek_vp / "02_intra.md").write_text(
    '+++\ntitle = "02"\n+++\n<div class="js_include" url="/vedAH_yajuH/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/vishvAsa-prastutiH/1_06/01_ext.md">x</div>\n',
    encoding="utf-8",
  )
  (ek_tk / "02_intra.md").write_text(
    "<details><summary>मूलम्</summary>\n\nअ॒ग्निम् ।\n</details>\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- अग्नि᳓म् (*TS*-293)\n</details>\n",
    encoding="utf-8",
  )

  # 3. Non-EK (AraNyakam) with external RV include + canonical padapatha -> allowed
  (ta_vp / "01_ta.md").write_text(
    '+++\ntitle = "01"\n+++\n<div class="js_include" url="/vedAH_Rk/shAkalam/saMhitA/vishvAsa-prastutiH/10/085/01.md">x</div>\n',
    encoding="utf-8",
  )
  (ta_tk / "01_ta.md").write_text(
    "<details><summary>मूलम्</summary>\n\nअ॒ग्निम् ।\n</details>\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- अग्नि᳓म् (*TS*-293)\n</details>\n",
    encoding="utf-8",
  )

  report = audit_directory_trees([str(tmp_path)], include_validator_issues=False, base_dir=str(tmp_path / "ekAgnikANDam"))
  hits = [f for f in report.findings if f.category == "redundant_ek_external_padapatha"]
  assert len(hits) == 1
  assert hits[0].path.endswith("sarvASh_TIkAH/1_06/01_ext.md")
  wrapper_hits = [f for f in report.findings if f.category == "redundant_ek_external_wrapper"]
  assert len(wrapper_hits) == 1
  assert wrapper_hits[0].path.endswith("vishvAsa-prastutiH/1_06/01_ext.md")


def test_auditor_recognizes_vs_m_and_vs_k_corpus_tags():
  from doc_curation.sanskrit.accent.auditor import CORPUS_COUNT_TAG_RE

  assert CORPUS_COUNT_TAG_RE.search("*VS-M*-12")
  assert CORPUS_COUNT_TAG_RE.search("*VS-K*-0/4")
  assert CORPUS_COUNT_TAG_RE.search("*VS*-3")


def test_auditor_flags_weak_rv_av_override_false_citations_and_antipatterns():
  from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter, word_to_key_and_marks

  bad_md = """<details open><summary>विश्वास-प्रस्तुतिः (3/6 व्यत्यस्त-स्वराः)</summary>

[[अ᳓यशः|अयशः᳓]] मा हिंसीः᳓ [[प᳓रा|परा᳓]] तथा᳓ दीप्य᳓मानः ।
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

अयशो मा हिंसीः परा तथा दीप्यमानः ।
</details>

<details><summary>पद-पाठः (यान्त्रिकः - 3/6 व्यत्यस्त-स्वराः)</summary>

- अ᳓यशः → **अयशः᳓** (*RV*-1)
- मा (अनुदात्तम्, पा॰ ८.१.१८, *TS*-202)
- हिंसीः᳓ (*SB-M*-15)
- प᳓रा → **परा᳓** (*AV*, *RV*)
- तथा᳓ (*AV*, *RV*, *TB*, *TS*)
- दीप्य᳓मानः (यक् पा॰ ३.१.६७, पा॰ ३.१.३)
</details>
</details>
"""
  # Offline mode (counter=None): catches weak RV/AV arrow and both antipatterns
  offline_findings, _ = audit_padapatha_markdown(bad_md, path="x.md", include_validator_issues=False)
  offline_cats = {f.category for f in offline_findings}
  assert "weak_rv_av_override" in offline_cats
  assert "known_false_svara_antipattern" in offline_cats
  assert sum(1 for f in offline_findings if f.category == "known_false_svara_antipattern") == 2

  # Online mode with VedicCorpusCounter: additionally catches false bare citations & missing YV counts
  stub = VedicCorpusCounter()
  stub._add("TS", *word_to_key_and_marks("अ᳓यशः"), freq=4)
  stub._add("AV", *word_to_key_and_marks("प᳓रा"), freq=86)
  stub._add("RV", *word_to_key_and_marks("प᳓रा"), freq=78)
  stub._add("TS", *word_to_key_and_marks("प᳓रा"), freq=90)
  stub._add("SB-K", *word_to_key_and_marks("तथा᳓"), freq=24)
  stub._finalize_secondary_tables()

  online_findings, _ = audit_padapatha_markdown(
    bad_md, path="x.md", include_validator_issues=False, counter=stub
  )
  online_cats = [f.category for f in online_findings]
  assert online_cats.count("weak_rv_av_override") == 2
  assert online_cats.count("false_corpus_citation") == 2  # *AV* and *RV* on प᳓रा → परा᳓
  assert online_cats.count("missing_yv_corpus_counts") == 1  # तथा᳓ (*SB-K*-24)
  assert online_cats.count("known_false_svara_antipattern") == 2

  good_md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

मा हिंसीः दी᳓प्यमानः ।
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

मा हिंसीः दीप्यमानः ।
</details>

<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- मा (अनुदात्तम्, पा॰ ८.१.१८, *TS*-202)
- हिंसीः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-28, *SB-M*-24)
- दी᳓प्यमानः (*SB-M*-11, दिवादिभ्यः श्यन् पा॰ ३.१.६९)
</details>
</details>
"""
  good_findings, _ = audit_padapatha_markdown(
    good_md, path="good.md", include_validator_issues=False, counter=stub
  )
  assert not good_findings


def test_auditor_guards_kan_amredita_and_yad_clause_8128():
  bad_md = """<details><summary>मूलम्</summary>

धेनुका ते मा नमः यस्माद् वै भूतानि जायन्ते ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 3/8 व्यत्यस्त-स्वराः)</summary>

- धेनुका᳓ (कन् पा॰ ३.१.३)
- ते (द्विर्वचने अनुदात्तम्, पा॰ ८.१.३)
- मा᳓ → **मा** (द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३)
- न᳓मः → **नमः** (द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३)
- य᳓स्मात् (*TS*-10)
- वै᳓ (*TS*-20)
- भूता᳓नि (*TS*-5)
- जा᳓यन्ते → **जायन्ते** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
"""
  findings, _ = audit_padapatha_markdown(bad_md, path="bad_guards.md", include_validator_issues=False)
  antipatterns = [f for f in findings if f.category == "known_false_svara_antipattern"]
  assert len(antipatterns) == 5
  assert any("धेनुका᳓" in f.line and "कन्" in f.detail for f in antipatterns)
  assert any("Enclitic 'ते'" in f.detail for f in antipatterns)
  assert any("Enclitic 'मा'" in f.detail for f in antipatterns)
  assert any("नमः" in f.line and "preceding repeated word" in f.detail for f in antipatterns)
  assert any("जायन्ते" in f.line and "relative यद्" in f.detail for f in antipatterns)

  good_md = """<details><summary>मूलम्</summary>

धेनुका मा मा आपम् आपाम् यावत् वा यावत् नमः यद् भवति तद् एति यदि कामयेत जुहुयात् यत्किञ्चित् विद्धि याः ताः मुञ्चति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 5/22 व्यत्यस्त-स्वराः)</summary>

- धेनुका᳓ (स्वार्थे कः पा॰ ५.३.७०, प्रत्ययस्वरः पा॰ ३.१.३)
- मा᳓ (*TS*-10)
- मा (आबाधे च पा॰ ८.१.१०, आम्रेडितम् अनुदात्तम् पा॰ ८.१.३)
- आप᳓म् (*TS*-1)
- आपाम् (आम्रेडितम् अनुदात्तम्, पा॰ ८.१.३)
- या᳓वत् (*TS*-1)
- वा (*TS*-1, पा॰ ८.१.१८)
- यावत् (आम्रेडितम् अनुदात्तम्, पा॰ ८.१.३)
- न᳓मः᳓ → **न᳓मः** (वाक्यभेदात् न पा॰ ८.१.३)
- य᳓त् (*TS*-10)
- भ᳓वति (यद्वृत्तान्नित्यम्, पा॰ ८.१.६६)
- त᳓त् (*TS*-10)
- ए᳓ति → **एति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- य᳓दि (*TS*-10)
- काम᳓येत (निपातैर्यद्यदि... पा॰ ८.१.३०)
- जुहुया᳓त् → **जुहुयात्** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- य᳓त् (*TS*-10)
- कि᳓म् (*TS*-10)
- चि᳓त् (*TS*-10)
- वि᳓द्धि → **विद्धि** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- याः᳓ (*TS*-10)
- ताः᳓ (*TS*-10)
- मुञ्च᳓ति → **मुञ्चति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
"""
  good_findings, _ = audit_padapatha_markdown(good_md, path="good_guards.md", include_validator_issues=False)
  assert not [f for f in good_findings if f.category == "known_false_svara_antipattern"]


def test_auditor_vp_line_boundary_and_concat_compound_guards():
  md = """<details open><summary>विश्वास-प्रस्तुतिः - ऋक्</summary>

इदं᳓ ह᳓विः ।  
व᳓रुत्र्य् उग्रा᳓ विराजः᳓ प्र᳓ वर्धय प्रवर्धन त्वोत्तुदः᳓ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- इद᳓म् (*TS*-10)
- ह᳓विः (*TS*-10)
- व᳓रुत्रि (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- उग्रा᳓ (*RV*-1)
- वि-राजः᳓ (*TS*-3/61)
- प्र᳓ (*TS*-10)
- वर्धय (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- प्र-वर्धन (*AV*-1)
- उत्-तुदः᳓ (*AV*-1)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="avp_boundary.md", include_validator_issues=False)
  cats = {f.category for f in findings}
  assert "non_initial_61198_vocative" not in cats
  assert "false_compound_candidate" not in cats


def test_auditor_guards_lut_8129_8156_57_8173_62116_61182():
  bad_md = """<details><summary>मूलम्</summary>

कर्ता पचति चित् पचति अग्ने गृहपते अमृतः गवा ब्रह्मबन्ध्वा ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 6/9 व्यत्यस्त-स्वराः)</summary>

- कर्ता᳓ → **कर्ता** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- प᳓चति → **पचति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- चित् (*TS*-10)
- प᳓चति (यद्धितुपरं छन्दसि पा॰ ८.१.५६)
- अ᳓ग्ने (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- गृ᳓हपते → **गृहपते** (आमन्त्रितं पूर्वमविद्यमानवत् पा॰ ८.१.७२)
- अ-मृ᳓तः → **अ-मृतः᳓** (नञ्सुभ्याम् पा॰ ६.२.१७२)
- ग᳓वा → **गवा᳓** (सावेकाचस्तृतीयादिर्विभक्तिः पा॰ ६.१.१६८)
- ब्र᳓ह्मबन्ध्वा → **ब्रह्मबन्ध्वा᳓** (उदात्तयणो हल्पूर्वात् पा॰ ६.१.१७४)
</details>
"""
  bad_findings, _ = audit_padapatha_markdown(bad_md, path="bad_padasvara.md", include_validator_issues=False)
  anti = [f for f in bad_findings if f.category == "known_false_svara_antipattern"]
  assert any("८.१.२९" in f.detail and "कर्ता" in f.line for f in anti)
  assert any("८.१.५७" in f.detail and "पचति" in f.line for f in anti)
  assert any("८.१.५६" in f.detail and "प᳓चति" in f.line for f in anti)
  assert any("८.१.७३" in f.detail and "गृहपते" in f.line for f in anti)
  assert any("६.२.११६" in f.detail and "अ-मृतः᳓" in f.line for f in anti)
  assert any("६.१.१८२" in f.detail and "गवा᳓" in f.line for f in anti)
  assert any("६.१.१७५" in f.detail and "ब्रह्मबन्ध्वा᳓" in f.line for f in anti)

  good_md = """<details><summary>मूलम्</summary>

श्वः कर्ता । उदसृजो यद् अङ्गिरः । पचति चित् ।
अग्ने इन्द्र ।
अग्ने गृहपते अमृतः गवा ब्रह्मबन्ध्वा ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- श्वः᳓ (*TS*-10)
- कर्ता᳓ (न लुट् पा॰ ८.१.२९, *TS*-10)
- उद᳓सृजः (यद्धितुपरं छन्दसि पा॰ ८.१.५६, *RV*-1)
- य᳓त् (*TS*-10)
- अङ्गिरः (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- प᳓चति (चनचिदिवगोत्रादितद्धिताम्रेडितेष्वगतेः पा॰ ८.१.५७)
- चित् (*TS*-10)
- अ᳓ग्ने (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- इ᳓न्द्र (आमन्त्रितं पूर्वमविद्यमानवत् पा॰ ८.१.७२, पा॰ ६.१.१९८)
- अ᳓ग्ने (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- गृहपते (नामन्त्रिते समानाधिकरणे सामान्यवचनम् पा॰ ८.१.७३, पा॰ ८.१.१९)
- अ-मृ᳓तः (नञो जरमरमित्रमृताः पा॰ ६.२.११६, *TS*-10)
- ग᳓वा (न गोश्वन्त्साववर्णराडङ्क्रुङ्कृद्भ्यः पा॰ ६.१.१८२, *TS*-10)
- ब्रह्मबन्ध्वा᳙ (नोङ्धात्वोः पा॰ ६.१.१७५, पा॰ ८.२.४)
</details>
"""
  good_findings, _ = audit_padapatha_markdown(good_md, path="good_padasvara.md", include_validator_issues=False)
  assert not [f for f in good_findings if f.category in ("known_false_svara_antipattern", "non_initial_61198_vocative")]


def test_ekagnikanda_8170_8166_and_vocative_audits():
  md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

स᳓मा᳓ धावन्तु । अयं᳓ वाम् [[अश्विनौ|अश्वि᳓नौ]] । त᳓त् सत्यं᳓ य᳓द् अहं᳓ ब्र᳓वीम्य् अ᳓धरो म᳓द् असौ᳓ [[वदात्|व᳓दात्]] ।
</details>
<details><summary>मूलम्</summary>

सँस्र॑वन्तु॒ म॒हीस्समा धा॑वन्तु । अ॒यं वा॑म॒श्विनौ॒ रथो॒ । तत्स॒त्यं यद॒हं ब्रवी॒म्यध॑रो॒ मद॒सौ व॑दात् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 2/11 व्यत्यस्त-स्वराः)</summary>

- स᳓म् (*TS*-13)
- आ᳓ → **आ** (गतिर्गतौ, पा॰ ८.१.७०)
- अनु → **अ᳓नु** (गतिर्गतौ पा॰ ८.१.७०, *RV*-475)
- अय᳓म् (*TS*-92/968)
- अश्वि᳓नौ (*TS*-21/63)
- त᳓त् (*TS*-687/4763)
- य᳓त् (*TS*-1461/3383)
- ब्र᳓वीमि (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
- अ᳓धरः (*TS*-0/10)
- म᳓त् (*TS*-3/565)
- वदात् → **व᳓दात्** (यद्वृत्तान्नित्यम्, पा॰ ८.१.६६)
</details>
<details><summary>हरदत्तः</summary>

हे अश्विना अश्विनौ अयं रथः ।
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="ek_regressions.md", include_validator_issues=False)
  anti = [f for f in findings if f.category == "known_false_svara_antipattern"]
  voc = [f for f in findings if f.category == "possible_missed_vocative"]
  assert any("de-accents preceding गति" in f.detail and "आ᳓ → **आ**" in f.line for f in anti)
  assert any("never restores an accent" in f.detail and "अनु → **अ᳓नु**" in f.line for f in anti)
  assert any("without same-clause यद्-word" in f.detail and "वदात्" in f.line for f in anti)
  assert any("अश्वि᳓नौ" in f.line for f in voc)

  ok_md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

अ᳓हिँस । या᳓म् ज᳓नाः प्रतिन᳓न्दन्ति । य᳓स्यै म᳓नः ता᳓साम् त्व᳓म् नि᳓र्दह ।
</details>
<details><summary>मूलम्</summary>

अहिँस । यां जनाः॑ प्रतिनन्द॒न्ति । यस्यै॒ मनः॑ तासां॒ निर्द॑ह ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 2/11 व्यत्यस्त-स्वराः)</summary>

- अ᳓-हिँस (पादादावामन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- या᳓म् (*TS*-29/3383)
- ज᳓नाः (*TS*-3/33)
- प्रति-नन्दन्ति᳓ → **प्रति-न᳓न्दन्ति** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, तिङि चोदात्तवति पा॰ ८.१.७१)
- य᳓स्यै (*TS*-5/3383)
- म᳓नः (*TS*-65/141)
- ता᳓साम् (*TS*-25/4763)
- त्व᳓म् (*TS*-158/313)
- निः (*TS*-292)
- द᳓ह → **दह** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- स्वा᳓हा (*TS*-875)
</details>
<details><summary>हरदत्तः</summary>

हे अहिँस मा हिंसीः ।
</details>
"""
  ok_findings, _ = audit_padapatha_markdown(ok_md, path="ek_ok.md", include_validator_issues=False)
  assert not [f for f in ok_findings if f.category in ("known_false_svara_antipattern", "possible_missed_vocative")]


def test_clause_boundary_precision_and_non_arrow_yantra_guards():
  bad_md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

स᳓मा᳓ हन्तासि । दीप्यते इव । र᳓क्षत दधासि द्विषते᳓ अस्यै वि᳓ ।
</details>
<details><summary>मूलम्</summary>

समा हन्तासि । दीप्यत इव । रक्षत दधासि द्विषते अस्यै वि ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 0/12 व्यत्यस्त-स्वराः)</summary>

- स᳓म् (*TS*-13)
- आ (गतिर्गतौ, पा॰ ८.१.७०)
- वि᳓ (गतिः, पा॰ ८.१.७०)
- हन्तासि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- दधासि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- दीप्यते (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- इव (निपातः, पा॰ ८.१.१८)
- र᳓क्षत (यद्वृत्तान्नित्यम्, पा॰ ८.१.६६)
- द्विषते᳓ (शतृ, यद्वृत्तान्नित्यम्, पा॰ ८.१.६६)
- अस्यै (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
"""
  findings, _ = audit_padapatha_markdown(bad_md, path="non_arrow_bad.md", include_validator_issues=False)
  cats = [(f.category, f.line, f.detail) for f in findings]
  assert any(c == "known_false_svara_antipattern" and "de-accents preceding गति" in d for c, _, d in cats)
  assert any(c == "known_false_svara_antipattern" and "never restores an accent" in d for c, _, d in cats)
  assert any(c == "known_false_svara_antipattern" and "८.१.२९" in d and "हन्तासि" in l for c, l, d in cats)
  assert not any("दधासि" in l and c == "known_false_svara_antipattern" for c, l, _ in cats)
  assert any(c == "known_false_svara_antipattern" and "८.१.५७" in d and "दीप्यते" in l for c, l, d in cats)
  assert any(c == "non_arrow_8166_without_yad" and "र᳓क्षत" in l for c, l, _ in cats)
  assert any(c == "non_tinanta_8128_8166" and "द्विषते᳓" in l for c, l, _ in cats)
  assert any(c == "non_tinanta_8128_8166" and "अस्यै" in l for c, l, _ in cats)

  ok_md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

यः᳓ एवं᳓ वे᳓द याः᳓ ते प्र य᳓न्ति उ᳓प पर्या᳓वर्तन्ते य᳓त् कि᳓ञ् च गच्छति ।
</details>
<details><summary>मूलम्</summary>

य एवं वेद यास्ते प्रयन्त्युप पर्यावर्तन्ते यत्किञ्च गच्छति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 4/14 व्यत्यस्त-स्वराः)</summary>

- यः᳓ (*TS*-10)
- एवम् → **एव᳓म्** (*TS*-10)
- वेद → **वे᳓द** (यद्वृत्तान्नित्यम्, पा॰ ८.१.६६)
- याः᳓ (*TS*-10)
- ते (अनुदात्तम्, पा॰ ८.१.१८)
- प्र (तिङि चोदात्तवति, पा॰ ८.१.७१)
- यन्ति → **य᳓न्ति** (यद्वृत्तान्नित्यम्, पा॰ ८.१.६६)
- उ᳓प (कर्मप्रवचनीयः, प्रादिप्रसङ्गे कर्मप्रवचनीयानां प्रतिषेधः)
- परि (गतिर्गतौ, पा॰ ८.१.७०)
- आ᳓ (*TS*-10)
- वर्तन्ते (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- य᳓त् (*TS*-10)
- कि᳓म् (*TS*-10)
- च (निपातः, पा॰ ८.१.१८)
- ग᳓च्छति → **गच्छति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
"""
  ok_findings, _ = audit_padapatha_markdown(ok_md, path="clause_ok.md", include_validator_issues=False)
  assert not [
    f for f in ok_findings
    if f.category in ("known_false_svara_antipattern", "non_arrow_8166_without_yad", "non_tinanta_8128_8166")
  ]


def test_yad_vai_tad_keeps_8166_in_same_clause():
  ok_md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

य᳓त् वै᳓ त᳓त् न᳓ रस᳓यते । वे᳓त्थ य᳓तिथ्याम् व᳓दन्ती३ ।
</details>
<details><summary>मूलम्</summary>

यद्वै तन्न रसयते । वेत्थ यतिथ्यां वदन्ती३ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- य᳓त् (*SB-M*-10)
- वै᳓ (*TS*-10)
- त᳓त् (*TS*-10)
- न᳓ (*RV*-10)
- रसयते → **रस᳓यते** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, णिच् पा॰ ३.१.३)
- वे᳓त्थ (*TS*-1)
- य᳓तिथ्याम् (*SB-K*-1)
- व᳓दन्ती३ (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, पा॰ ६.१.१९७, *TB*-1)
</details>
"""
  ok_findings, _ = audit_padapatha_markdown(ok_md, path="yad_vai_tad_ok.md", include_validator_issues=False)
  assert not [
    f for f in ok_findings
    if f.category in ("known_false_svara_antipattern", "non_arrow_8166_without_yad")
  ]

  bad_md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

य᳓त् ब्र᳓ह्म त᳓त् वे᳓द ।
</details>
<details><summary>मूलम्</summary>

यद्ब्रह्म तद्वेद ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- य᳓त् (*SB-M*-10)
- ब्र᳓ह्म (*TS*-10)
- त᳓त् (*TS*-10)
- वेद → **वे᳓द** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
</details>
"""
  bad_findings, _ = audit_padapatha_markdown(bad_md, path="yad_vai_tad_bad.md", include_validator_issues=False)
  assert any(
    f.category == "known_false_svara_antipattern" and "वे᳓द" in f.line
    for f in bad_findings
  )


def test_yasyam_tatah_keeps_8166_in_same_clause():
  ok_md = """<details><summary>मूलम्</summary>

स य᳘स्यां ततो दिश्यापो भवन्ति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- सः᳓ (*SB-M*-10)
- य᳓स्याम् (*TS*-10)
- ततः → **त᳓तः** (*TS*-10)
- दिशि → **दिशि᳓** (*TS*-10)
- आपः → **आ᳓पः** (*TS*-10)
- भवन्ति → **भ᳓वन्ति** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, *TS*-25)
</details>
"""
  findings, _ = audit_padapatha_markdown(ok_md, path="yasyam_tatah_ok.md", include_validator_issues=False)
  assert not [
    f for f in findings
    if f.category in ("non_arrow_8166_without_yad", "known_false_svara_antipattern")
  ]


def test_yenaa_keeps_8166_in_same_clause():
  ok_md = """<details><summary>मूलम्</summary>

येना सु᳓पर्णः प᳓श्यति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- येना᳓ (*AV*-1)
- सुपर्णः᳓ (*AV*-1)
- पश्यति → **प᳓श्यति** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, *AV*-5)
</details>
"""
  findings, _ = audit_padapatha_markdown(ok_md, path="yenaa_ok.md", include_validator_issues=False)
  assert not [
    f for f in findings
    if f.category in ("non_arrow_8166_without_yad", "known_false_svara_antipattern")
  ]


def test_yad_derivatives_and_compounds_keep_8166():
  ok_md = """<details><summary>मूलम्</summary>

य᳓त्-कामास् ते जुहुमः᳓ । यतमा᳓न् त्व᳓म् वृणीषे᳓ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- य᳓त्-कामाः (*TS*-1)
- ते (अनुदात्तम्, पा॰ ८.१.१८)
- जुहुमः᳓ (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, *TS*-2)
- यतमा᳓न् (*AV*-1)
- त्व᳓म् (*AV*-1)
- वृणीषे᳓ (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, *AV*-2)
</details>
"""
  findings, _ = audit_padapatha_markdown(ok_md, path="yad_derivs.md", include_validator_issues=False)
  assert not [
    f for f in findings
    if f.category in ("non_arrow_8166_without_yad", "known_false_svara_antipattern")
  ]


def test_auditor_sandhi_leak_nonvoc_8119_unhyphenated_dual_and_summary_filter():
  md = """<details><summary>मूलम् - शौनकम्</summary>

प्रजापतिष्ट्वा बध्नात्।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - शौनकम्)</summary>

- ट्वा (अनुदात्तम्, पा॰ ८.१.१८)
</details>

<details><summary>मूलम् - पैप्पलादम् (GR)</summary>

प्रजापतिष् ट्वा बध्नात् बृहस्पतिर् णयति।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>

- टे (अनुदात्तम्, पा॰ ८.१.१८)
- णयति (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- बृ᳓हस्प᳓तिः (*TS*-10)
- तिष्ठासि (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- स्व᳓प्न (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- खल् (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- अग्ने (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- बृ᳓हस्-प᳓तिः (*TS*-10)
- छन्दः᳓ (*RV*-5)
</details>
"""
  findings, nb = audit_padapatha_markdown(
    md,
    path="shared.md",
    include_validator_issues=False,
    summary_include_substring="पैप्पलाद",
  )
  assert nb == 1
  by_cat = {}
  for f in findings:
    by_cat.setdefault(f.category, []).append(f.line)
  # Only पैप्पलाद block audited (शौनकम् ट्वा excluded)
  assert len(by_cat.get("sandhi_leak_in_padapatha", [])) == 2
  assert any("टे" in l for l in by_cat["sandhi_leak_in_padapatha"])
  assert any("णयति" in l for l in by_cat["sandhi_leak_in_padapatha"])
  assert not any("छन्दः" in l for l in by_cat["sandhi_leak_in_padapatha"])
  assert len(by_cat.get("non_vocative_8119", [])) == 3
  assert not any("अग्ने" in l for l in by_cat["non_vocative_8119"])
  assert len(by_cat.get("unhyphenated_dual_accent_compound", [])) == 1
  assert "बृ᳓हस्प᳓तिः" in by_cat["unhyphenated_dual_accent_compound"][0]


def test_brahmana_appositive_tad_veda_clause_and_accented_cit():
  md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

सः᳓ यः᳓ सः᳓ प्रजा᳓पतिर् व्य᳓स्रंसत । त᳓द् य᳓त् त᳓म् आ᳓ह । य᳓त् आधीतयजूं᳓षि इ᳓ति आख्याय᳓न्ते । यः᳓ एव᳓म् वे᳓द पुत्रः᳓ श्रे᳓यान् भवति । त᳓स्माद् आह चि᳓द् असि । स्वा᳓हा न᳓ ।
</details>
<details><summary>मूलम्</summary>

स यः स प्रजापतिर्व्यस्रंसत । तद्यत्तमाह । यदाधीतयजूँषीत्याख्यायन्ते । य एवं वेद पुत्रः श्रेयान्भवति । तस्मादाह चिदसि । स्वाहा न ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- सः᳓ (*TS*-10)
- यः᳓ (*TS*-10)
- सः᳓ (*TS*-10)
- प्रजा᳓-पतिः (*TS*-10)
- वि (*TS*-10)
- अस्रंसत → **अ᳓स्रंसत** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
- त᳓त् (*TS*-10)
- य᳓त् (*TS*-10)
- त᳓म् (*TS*-10)
- आह → **आ᳓ह** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
- य᳓त् (*TS*-10)
- आ-धीतयजूं᳓षि (*SB-M*-1)
- इ᳓ति (*TS*-10)
- आ (*TS*-10)
- ख्यायन्ते → **ख्याय᳓न्ते** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
- यः᳓ (*TS*-10)
- एव᳓म् (*TS*-10)
- वे᳓द (*TS*-10)
- पुत्रः᳓ (*TS*-10)
- श्रे᳓यान् (*TS*-10)
- भ᳓वति → **भवति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- त᳓स्मात् (*TS*-10)
- आह (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- चि᳓त् (*VS-M*-3)
- असि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- स्वा᳓हा (*TS*-875)
- न᳓ (*RV*-2095)
</details>
<details><summary>टीका</summary>

स्वाहा! अहम् अत्र न! [[!!]]
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="sb_clause.md", include_validator_issues=False)
  assert not [
    f for f in findings
    if f.category in ("known_false_svara_antipattern", "possible_missed_vocative")
  ]

  md2 = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

या᳓वती मा᳓त्रा ता᳓वतीभिर् दक्षयति । ग्र᳓हे यजुष्-टः᳓ । गौतमस्य पुत्र सम्राट् भगवति ।
</details>
<details><summary>मूलम्</summary>

यावती मात्रा तावतीभिर्दक्षयति । ग्रहे यजुष्टः । गौतमस्य पुत्र सम्राट् भगवति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- या᳓वती (*TS*-10)
- मा᳓त्रा (*TS*-10)
- ता᳓वतीभिः (*TS*-10)
- द᳓क्षयति → **दक्षयति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- ग्र᳓हे (*SB-M*-3)
- यजुष्-टः᳓ (*SB-M*-12)
- गौतमस्य (सुबामन्त्रिते पराङ्गवत् स्वरे, पा॰ २.१.२, पा॰ ८.१.१९)
- पुत्र (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- सम्-राट् (आमन्त्रितस्य च, पा॰ ८.१.१९)
- भगवति (आमन्त्रितस्य च, पा॰ ८.१.१९)
- आह (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- सरस्वति → **स᳓रस्वति** (पादादौ आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
</details>
<details><summary>टीका</summary>

हे सरस्वति!
</details>
"""
  findings2, _ = audit_padapatha_markdown(md2, path="sb_clause2.md", include_validator_issues=False)
  assert not [
    f for f in findings2
    if f.category in ("known_false_svara_antipattern", "possible_missed_vocative", "non_vocative_8119", "non_initial_61198_vocative")
  ]


def test_tavat_correlative_and_ek_chat_fem_ante_vocative():
  bad_md = """<details open><summary>विश्वास-प्रस्तुतिः (1/5 व्यत्यस्त-स्वराः)</summary>

या᳓वान् अग्निः᳓ ता᳓वता [[प्रीणाति|प्रीणा᳓ति]] ।
</details>
<details><summary>मूलम्</summary>

यावानग्निस्तावता प्रीणाति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 1/5 व्यत्यस्त-स्वराः)</summary>

- या᳓वान् (*TS*-10)
- अग्निः᳓ (*TS*-10)
- ता᳓वता (*SB-M*-10)
- प्रीणाति → **प्रीणा᳓ति** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, *TS*-2)
</details>
"""
  bad_findings, _ = audit_padapatha_markdown(bad_md, path="tavat_bad.md", include_validator_issues=False)
  assert any(
    f.category == "known_false_svara_antipattern" and "प्रीणा᳓ति" in f.line
    for f in bad_findings
  )

  ok_md = """<details open><summary>विश्वास-प्रस्तुतिः (1/3 व्यत्यस्त-स्वराः)</summary>

[[अग्ने|अ᳓ग्ने]] रथ-क्रान्ते छ᳓त् ।
</details>
<details><summary>मूलम्</summary>

अग्ने रथक्रान्ते छत् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 1/3 व्यत्यस्त-स्वराः)</summary>

- अग्ने → **अ᳓ग्ने** (पादादावामन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- रथ-क्रान्ते (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- छ᳓त् (भर्त्सननिपातः, *TB*-1)
</details>
<details><summary>हरदत्तः</summary>

हे अग्ने रथक्रान्ते !
</details>
"""
  ok_findings, _ = audit_padapatha_markdown(ok_md, path="ek_exempts.md", include_validator_issues=False)
  assert not [
    f for f in ok_findings
    if f.category in ("possible_missed_vocative", "non_vocative_8119", "sandhi_leak_in_padapatha")
  ]


def test_non_vocative_61198_tavaai_infinitive_and_su_compound_exemptions():
  md = """<details><summary>मूलम्</summary>

पृष्ठानि सप्त भगवः असौ विश्वकर्मः नक्तोषासा एष्टवै सुरेताः मत्स्यहनः अपित्वम् यम्यम् दधति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- पृ᳓ष्ठानि (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- स᳓प्त (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- भगवः → **भगवः᳓** (आमन्त्रितस्य च, पा॰ ६.१.१९८)
- स᳓रस्वति (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- अ᳓सौ (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- वि᳓श्वकर्मः (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- न᳓क्तोषा᳓सा (*TS*-6)
- ए᳓ष्टवै᳓ (*SB-K*-1)
- सु-रेताः᳓ → **सु-रे᳓ताः** (*TS*-6)
- मत्स्य᳓-ह᳓नः → **मत्स्य-ह᳓नः** (गतिकारकोपपदात् कृत्, पा॰ ६.२.१३९)
- अपि-त्वम् → **अपि-त्व᳓म्** (*SB-M*-3)
- य᳓म्-यम् (*TS*-10)
- द᳓धति (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, *RV*-4)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="nv61198.md", include_validator_issues=False)
  nv = [f.line for f in findings if f.category == "non_vocative_61198"]
  assert len(nv) == 3
  assert any("पृ᳓ष्ठानि" in l for l in nv)
  assert any("स᳓प्त" in l for l in nv)
  assert any("भगवः᳓" in l for l in nv)
  assert not any("स᳓रस्वति" in l for l in nv)
  assert not any("अ᳓सौ" in l for l in nv)
  assert not any("वि᳓श्वकर्मः" in l for l in nv)
  assert not [f for f in findings if f.category == "unhyphenated_dual_accent_compound"]
  assert not [f for f in findings if f.category == "false_compound_candidate"]
  assert not [f for f in findings if f.category == "non_arrow_8166_without_yad"]


def test_vocative_secondary_notes_feminine_i_and_yatha_te_clause():
  md = """<details><summary>मूलम्</summary>

रेवतीः समानः भूमि शमि यथा ते तत्र वर्तेरन् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- रेवतीः → **रेव᳓तीः** (*RV*-4; पादादावामन्त्रिते रे᳓वतीः पा॰ ६.१.१९८)
- समानः → **समानः᳓** (*TS*-4; भास्करमते वैकल्पिकः पाक्षः पा॰ ८.१.१९)
- भूमि (आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)
- शमि᳓ → **श᳓मि** (आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)
- य᳓था (*TS*-10)
- ते᳓ (*TS*-10)
- त᳓त्र (*TS*-10)
- वर्तेर᳓न् → **व᳓र्तेरन्** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="ta_exempts.md", include_validator_issues=False)
  assert not [
    f for f in findings
    if f.category in ("non_vocative_61198", "non_vocative_8119", "known_false_svara_antipattern")
  ]


def test_bhashika_mula_preference_vocative_and_middle_gati_8170():
  md = """<details open><summary>विश्वास-प्रस्तुतिः</summary>

सो᳓माय प्र᳓ विश्व᳓तः सोम᳓ वृ᳓ष्ण्यम् अ᳓पि सम᳓वद्येयुस् ।
</details>
<details><summary>मूलम् - Weber</summary>

सो᳘माय प्र᳘ विश्व᳘तः सोम वृ᳘ष्ण्यम् अ᳘पि सम᳘वद्येयुः ।
</details>
<details><summary>मूलम् - विस्वरम्</summary>

सोमाय प्र विश्वतः सोम वृष्ण्यम् अपि समवद्येयुः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- सो᳓माय (*TS*-10)
- प्र᳓ (*RV*-100)
- विश्व᳓तः (*RV*-65)
- सोम᳓ (*TS*-3/5)
- वृ᳓ष्ण्यम् (*RV*-12)
- अ᳓पि (कर्मप्रवचनीयः पा॰ १.४.९६, *AV*-94)
- सम् (गतिर्गतौ पा॰ ८.१.७०, *TB*-68)
- अ᳓व (*TS*-497)
- द्येयुस् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
<details><summary>सायणः</summary>

हे प्रजापते हे सोम रक्ष ।
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="sbm_bhashika.md", include_validator_issues=False)
  vocs = [f.line for f in findings if f.category == "possible_missed_vocative"]
  assert len(vocs) == 1 and "सोम᳓" in vocs[0]
  assert not [f for f in findings if f.category == "known_false_svara_antipattern"]


def test_denovo_accented_8128_gati_verb_and_noninit_vocative_audits():
  md = """<details><summary>मूलम् (GR)</summary>

इन्द्रो अपि कृतत् शिरः ।
परि दध्मसि त्वाम् अग्ने ॥
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- इ᳓न्द्रः (*RV*-564/1345)
- अ᳓पि (*AV*-94)
- कृत᳓त् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- शि᳓रः (*AV*-36)
- प᳓रि (*AV*-297)
- दध्म᳓सि (*AV*-1/6)
- त्वा᳓म् (*AV*-69/628)
- अ᳓ग्ने (*AV*-59)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="avp_denovo.md", include_validator_issues=False)
  by_cat = {f.category: f.line for f in findings}
  assert "known_false_svara_antipattern" in by_cat and "कृत᳓त्" in by_cat["known_false_svara_antipattern"]
  assert "gati_plus_accented_verb" in by_cat and "प᳓रि" in by_cat["gati_plus_accented_verb"]
  assert "non_initial_accented_vocative" in by_cat and "अ᳓ग्ने" in by_cat["non_initial_accented_vocative"]

  ok_md = """<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम् (GR)</summary>

अग्ने परि दध्मसि त्वाम् ।  
-अग्ने ममार क्षिणीहि ।  
अति ताम् ऊर्ध्वम् ॥
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- अ᳓ग्ने (*AV*-59)
- प᳓रि (*AV*-297)
- दध्मसि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *AV*-5)
- त्वा᳓म् (*AV*-69/628)
- अ᳓ग्ने (*AV*-59)
- ममा᳓र (तिङः पा॰ ८.१.२८ अप्रवृत्तेः)
- क्षिणीहि᳓ (तिङः परत्वात् पा॰ ८.१.२८ अप्रवृत्तेः)
- अ᳓ति (*AV*-103)
- ता᳓म् (*AV*-149/3165)
- ऊर्ध्व᳓म् (*AV*-7/48)
</details>
</details>
"""
  ok_findings, _ = audit_padapatha_markdown(ok_md, path="avp_ok.md", include_validator_issues=False)
  assert not [
    f for f in ok_findings
    if f.category in ("known_false_svara_antipattern", "gati_plus_accented_verb", "non_initial_accented_vocative")
  ]

  mixed_md = """<details><summary>मूलम् (GR)</summary>

त्वम् इन्द्रासि विश्ववित्  
इन्द्रेमं स्तोमम् एरयस्व ॥
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- त्व᳓म् (*AV*-336/628)
- इ᳓न्द्र (*AV*-95)
- असि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
- विश्व-वि᳓त् (*AV*-1)
- इ᳓न्द्र (*AV*-95)
- इम᳓म् (*AV*-100)
- स्तो᳓मम् (*AV*-10)
- एरयस्व (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
"""
  mixed_findings, _ = audit_padapatha_markdown(mixed_md, path="avp_mixed.md", include_validator_issues=False)
  voc_hits = [f for f in mixed_findings if f.category == "non_initial_accented_vocative"]
  assert len(voc_hits) == 1

  verb_phit_md = """<details><summary>मूलम् (GR)</summary>

इन्द्रं हुवे वृत्रहणं पुरन्दरम् ।
कुष्ठो नो विश्वतस् पातु ।
अशरीकं शाशद्महे वयम् ॥
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- इ᳓न्द्रम् (*RV*-359/1345)
- हुवे᳓ (*RV*-27)
- वृत्र-ह᳓णम् (*RV*-10)
- पुरम्-दर᳓म् (*RV*-5)
- कु᳓ष्ठः (*AV*-5)
- नः (अनुदात्तम्, पा॰ ८.१.१८)
- विश्व᳓तः (*RV*-65)
- पा᳓तु (*AV*-5/7)
- अ᳓-शरीकम् (फिषोऽन्त उदात्तः फि॰ १.१)
- शाशद्महे᳓ (फिषोऽन्त उदात्तः फि॰ १.१)
- वय᳓म् (*RV*-100)
</details>
"""
  vp_findings, _ = audit_padapatha_markdown(verb_phit_md, path="avp_verb_phit.md", include_validator_issues=False)
  mv_hits = [f.line for f in vp_findings if f.category == "main_clause_accented_verb"]
  phit_hits = [f for f in vp_findings if f.category == "known_false_svara_antipattern"]
  assert any("हुवे᳓" in l for l in mv_hits) and any("पा᳓तु" in l for l in mv_hits)
  assert any("शाशद्महे᳓" in f.line and "finite verb" in f.detail for f in phit_hits)
  assert any("अ᳓-शरीकम्" in f.line and "ādyudātta" in f.detail for f in phit_hits)

  ok_sub_md = """<details><summary>मूलम् (GR)</summary>

पातु नो देवी सरस्वती ।
यो नः पातु हन्तु च ।
महे देवाय हिंसिषम् ॥
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- पा᳓तु (*AV*-5/7)
- नः (अनुदात्तम्, पा॰ ८.१.१८)
- देवी᳓ (*RV*-42)
- स᳓रस्वती (*RV*-20)
- यः᳓ (*RV*-1038)
- नः (अनुदात्तम्, पा॰ ८.१.१८)
- पा᳓तु (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
- ह᳓न्तु (यद्वृत्तान्नित्यम् पा॰ ८.१.६६)
- च (अनुदात्तम्, पा॰ ८.१.१८)
- महे᳓ (फिषोऽन्त उदात्तः फि॰ १.१)
- देवा᳓य (*RV*-50)
- हिंसिष᳓म् (फिषोऽन्त उदात्तः फि॰ १.१)
</details>
"""
  ok_sub_findings, _ = audit_padapatha_markdown(ok_sub_md, path="avp_sub_ok.md", include_validator_issues=False)
  assert not [f for f in ok_sub_findings if f.category == "main_clause_accented_verb" and "हिंसिष" not in f.line]
  phit_sub = [f for f in ok_sub_findings if f.category == "known_false_svara_antipattern"]
  assert len(phit_sub) == 1 and "हिंसिष᳓म्" in phit_sub[0].line


def test_validator_allows_vidatha_simplex_and_ks_aa_antariksham_hiatus():
  md = """<details><summary>मूलम् - काठकम्</summary>

न᳓ तं᳓ विदाथ । आ अन्तरिक्षम् ऋषयः प्रथन्तु ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>

- न᳓ (*TS*-758)
- त᳓म् (*TS*-356/4761)
- विदाथ (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-1, *RV*-1)
- आ᳓ (*TS*-1105)
- अन्त᳓रिक्षम् (*TS*-105/180)
- ऋ᳓षयः (*TS*-21/56)
- प्रथन्तु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-1)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="ks_simplex_hiatus.md", include_validator_issues=True)
  val_issues = [f for f in findings if f.category == "validator_issue"]
  assert val_issues == []


def test_split_upasarga_krdanta_compound_and_ng_for_d_ocr_checks():
  md = """<details><summary>मूलम्</summary>

सव्ँ॒ वेश॑नः । अनुपवि᳘श्य । पष्ठवाङ्गौः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 2/6 व्यत्यस्त-स्वराः)</summary>

- सम् → **स᳓म्** (*TS*-547)
- वे᳓शनः (ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७)
- अनु → **अ᳓नु** (*RV*-475)
- उप-वि᳓श्य (*AV*-1)
- पष्ठ-ङ्वा᳓ट् (*VS-M*-1)
- गौः᳓ (*RV*-10)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="split_and_ocr.md", include_validator_issues=False)
  split_hits = [f for f in findings if f.category == "split_upasarga_krdanta_compound"]
  ocr_hits = [f for f in findings if f.category == "suspicious_ng_for_d_ocr"]
  assert len(split_hits) == 2
  assert any("सम् → **स᳓म्**" in f.line for f in split_hits)
  assert any("अनु → **अ᳓नु**" in f.line for f in split_hits)
  assert len(ocr_hits) == 1
  assert "पष्ठ-ङ्वा᳓ट्" in ocr_hits[0].line
  # Verify 2sg aorist अधृषः is allowed under पा॰ ८.१.२८ without false unsplit_upasarga_tinanta
  aor_md = """<details><summary>मूलम्</summary>

एव᳘ मेद᳘मधृषः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- एव᳓ (*TS*-3243)
- मा (अनुदात्तम्, पा॰ ८.१.१८)
- इद᳓म् (*TS*-139/965)
- अधृषः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)
</details>
"""
  aor_findings, _ = audit_padapatha_markdown(aor_md, path="adhrshah.md", include_validator_issues=True)
  assert [f for f in aor_findings if f.category == "validator_issue"] == []


def test_dual_accent_parasavarna_and_false_compound_two_padas_checks():
  from doc_curation.sanskrit.accent.shatapatha_solver import _is_dual_accent_word
  assert _is_dual_accent_word("इन्द्रावरुणयोः")
  assert _is_dual_accent_word("इंद्रावरुणयोः")
  assert _is_dual_accent_word("इ᳓न्द्रा-व᳓रुणयोः")
  assert _is_dual_accent_word("इ᳓न्द्रा-व᳓रुणाभ्याम्")

  bad_md = """<details><summary>मूलम्</summary>

इ᳓न्द्राव᳓रुणयोः सुव॑र्ग॒ताः ओ᳓त᳓ आ᳓यं᳓ इड᳓स्पदे᳓ ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 5/5 व्यत्यस्त-स्वराः)</summary>

- इ᳓न्द्रा-व᳓रुणयोः → **इ᳓न्द्रावरुणयोः** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)
- सु᳓वर्-गताः᳓ → **सुवर्-गताः᳓** (पा॰ ६.२.१४४)
- आ᳓-उत᳓ → **आ-उत᳓** (अनेकोदात्त-दोषः पा॰ ६.१.१५८, पा॰ ६.२.१३९)
- आ᳓-य᳓न् → **आ᳓-यन्** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)
- इड᳓स्-पदे᳓ → **इडस्-पदे᳓** (अनेकोदात्त-दोषः पा॰ ६.१.१५८, पा॰ ६.१.२२३)
</details>
"""
  findings, _ = audit_padapatha_markdown(bad_md, path="dual_and_false_cpd.md", include_validator_issues=False)
  assert [f for f in findings if f.category == "false_dual_accent_strip"]
  two_pada_hits = [f for f in findings if f.category == "false_compound_two_padas"]
  assert len(two_pada_hits) == 4

  yati_and_vi_md = """<details><summary>मूलम्</summary>

यति॒ ष्ठ । वि॑मृ॒तैः ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 2/4 व्यत्यस्त-स्वराः)</summary>

- य᳓ति (*RV*-4/1367)
- स्थ᳓ → **स्थ** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-7)
- वि → **वि᳓** (*RV*-952)
- मृतैः᳓ (*RV*-1/4)
</details>
"""
  yv_findings, _ = audit_padapatha_markdown(yati_and_vi_md, path="yati_and_vi.md", include_validator_issues=True)
  assert any(f.category == "validator_issue" and "false_nighata_arrow" in f.detail for f in yv_findings)
  assert any(f.category == "split_upasarga_krdanta_compound" and "वि → **वि᳓**" in f.line for f in yv_findings)


def test_uncompacted_variant_padapatha_and_canon_split_mismatch_checks():
  fp_rv = "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH/10/075/05_imaM_me.md"
  bad_split_md = (
    "<details><summary>मूलम् - शाकलम्</summary>\n\n"
    "इ॒मं मे॑ गङ्गे यमुने सरस्वति॒ शुतु॑द्रि॒ स्तोमं॑ सचता॒ परु॒ष्ण्या ।\n"
    "</details>\n\n"
    "<details><summary>मूलम् - तैत्तिरीयारण्यकम्</summary>\n\n"
    "इ॒मं मे॑ गङ्गे यमुने सरस्वति॒ शुतु॑द्रि॒ स्तोमँ॑ सचता॒ परु॒ष्णिया ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\n"
    "इ॒मम् । मे॒ । ग॒ङ्गे॒ । य॒मु॒ने॒ । स॒र॒स्व॒ति॒ । शुतु॑द्रि । स्तोम॑म् । स॒च॒त॒ । परु॑ष्णि । आ ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम् - 1/9 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- इम᳓म् (*TS*-107)\n"
    "- मे (अनुदात्तम्, पा॰ ८.१.१८)\n"
    "- गङ्गे (आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- यमुने (आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- सरस्वति (आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- शु᳓तुद्रि (आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)\n"
    "- स्तो᳓मम् (*TS*-21)\n"
    "- सचता (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- प᳓रुष्णिया᳓ → **परुष्णिया᳓** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)\n"
    "</details>\n"
  )
  findings, _ = audit_padapatha_markdown(bad_split_md, path=fp_rv, include_validator_issues=False)
  assert any(f.category == "uncompacted_variant_padapatha" for f in findings)
  assert any(
    f.category == "canon_padapatha_split_mismatch" and "परु॑ष्णि | आ" in f.line
    for f in findings
  )

  # After splitting `प᳓रुष्णि` + `आ᳓` and compacting against RV-10.75.5, both findings disappear.
  clean_md = (
    "<details><summary>मूलम् - शाकलम्</summary>\n\n"
    "इ॒मं मे॑ गङ्गे यमुने सरस्वति॒ शुतु॑द्रि॒ स्तोमं॑ सचता॒ परु॒ष्ण्या ।\n"
    "</details>\n\n"
    "<details><summary>मूलम् - तैत्तिरीयारण्यकम्</summary>\n\n"
    "इ॒मं मे॑ गङ्गे यमुने सरस्वति॒ शुतु॑द्रि॒ स्तोमँ॑ सचता॒ परु॒ष्णिया ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\n"
    "इ॒मम् । मे॒ । ग॒ङ्गे॒ । य॒मु॒ने॒ । स॒र॒स्व॒ति॒ । शुतु॑द्रि । स्तोम॑म् । स॒च॒त॒ । परु॑ष्णि । आ ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम्)</summary>\n\n"
    "(Non-differing pada-s from the almost identical RV-10.75.5)\n\n"
    "- इम᳓म्\n- मे\n- गङ्गे\n- यमुने\n- सरस्वति\n- शु᳓तुद्रि\n- स्तो᳓मम्\n"
    "- सचता (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *MS*-1)\n"
    "- प᳓रुष्णि\n- आ᳓\n"
    "</details>\n"
  )
  clean_findings, _ = audit_padapatha_markdown(clean_md, path=fp_rv, include_validator_issues=True)
  assert not [
    f for f in clean_findings
    if f.category in ("uncompacted_variant_padapatha", "canon_padapatha_split_mismatch")
  ]

  # Equal-count sandhi boundary shift (`छाया᳓म् + ऋ᳓तम्` vs `छाया + अमृतम्`) MUST fire,
  # while genuine morphological variants (`अप + कृणुत` vs `अपि + कृणुता`) must NOT fire.
  shift_md = (
    "<details><summary>मूलम् - शाकलम्</summary>\n\nयस्य॑ छा॒यामृतं॒ यस्य॑ मृ॒त्युः ।\n</details>\n\n"
    "<details><summary>मूलम् - मैत्रायणीयम्</summary>\n\nय᳓स्य छाया᳓मृ᳓तँ य᳓स्य मृत्युः᳓\n</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\nयस्य॑ । छा॒या । अ॒मृत॑म् । यस्य॑ । मृ॒त्युः ॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - मैत्रायणीयम्)</summary>\n\n"
    "(Non-differing pada-s from the almost identical RV-10.121.2)\n\n"
    "- य᳓स्य\n- छाया᳓म् (*RV*-1/3)\n- ऋ᳓तम् (*TS*-3/7)\n- य᳓स्य\n- मृत्युः᳓\n</details>\n"
  )
  shift_findings, _ = audit_padapatha_markdown(shift_md, path=fp_rv, include_validator_issues=False)
  assert any(
    f.category == "canon_padapatha_split_mismatch" and "छा॒या | अ॒मृत॑म्" in f.line
    for f in shift_findings
  )

  morph_md = (
    "<details><summary>मूलम् - शौनकम्</summary>\n\nयथाभिचक्र देवास्तथाप कृणुत पुनः ।\n</details>\n\n"
    "<details><summary>मूलम् - पैप्पलादम् (GR)</summary>\n\nयथाभिचक्र देवास् तथापि कृणुता पुनः ।\n</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\nयथा॑। अ॒भि॒ऽच॒क्र॒। दे॒वाः। तथा॑। अप॑। कृ॒णु॒त॒। पुनः॑।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>\n\n"
    "(Non-differing pada-s from the almost identical AV-3.9.1)\n\n"
    "- य᳓था\n- अभि-चक्र\n- देवाः᳓\n- त᳓था\n- अ᳓पि (*AV*-1)\n- कृणुता (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n- पु᳓नः\n</details>\n"
  )
  morph_findings, _ = audit_padapatha_markdown(morph_md, path=fp_rv, include_validator_issues=False)
  assert not [f for f in morph_findings if f.category == "canon_padapatha_split_mismatch"]


def test_non_lit_61193_antipattern():
  md = """<details><summary>मूलम्</summary>

उ॒त्तमे॑ शिख॑रे मश॑कः आका᳘शम् ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 2/4 व्यत्यस्त-स्वराः)</summary>

- उत्तमे᳓ (*TS*-5)
- शि᳓खरे → **शिख᳓रे** (शिख᳓र *MW*, रप्रत्ययः पा॰ ५.२.१०७, ६.१.१९३)
- म᳓शकः → **मश᳓कः** (*TS*-0/1, कन्/ड्वुन् लिति पा॰ ६.१.१९३)
- आ-का᳓शम् (णमुल्, लिति पा॰ ६.१.१९३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="liti_test.md", include_validator_issues=False)
  bad = [f for f in findings if f.category == "known_false_svara_antipattern" and "६.१.१९३" in f.detail]
  assert len(bad) == 2
  assert any("शिख᳓रे" in f.line for f in bad)
  assert any("मश᳓कः" in f.line for f in bad)
  assert not any("आ-का᳓शम्" in f.line for f in bad)


def test_secondary_qualified_padapatha_inherits_cluster_vp_in_combined_file():
  md = """## ०१ हिरण्यवर्णां

<details open><summary>विश्वास-प्रस्तुतिः - ०१ ऋक्</summary>

हि᳓रण्य-वर्णां ह᳓रिणीं सुवर्ण-रजत᳓-स्रजाम् ।  
चन्द्रां᳓ हिरण्म᳓यीं लक्ष्मीं᳓  
जा᳓तवेदो म᳓मा᳓ वह ॥ १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

हिर॑ण्यवर्णां॒ हरि॑णीं सुवर्णरज॒तस्र॑जाम् ।  
च॒न्द्रां हि॑र॒ण्मयीं॑ ल॒क्ष्मीं जात॑वेदो॒ ममा व॑ह ॥ १ ॥
</details>

<details><summary>पद-पाठः (यान्त्रिकः)</summary>

- जा᳓त-वेदः (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, *RV*-11)
</details>

<details><summary>मूलम् - शाकल-खिलम्</summary>

हि᳓रण्यवर्णां᳓ ह᳓रिणीं सुव᳓र्णरजत᳓स्रजाम् ।  
चन्द्रां᳓ हिर᳓ण्मयीं लक्ष्मीं᳓ जा᳓तवेदो म᳓मा᳓ वह ॥ १ ॥
</details>

<details><summary>पद-पाठः (यान्त्रिकः - शाकल-खिलम्)</summary>

- जा᳓त-वेदः (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, *RV*-11)
</details>
</details>
"""
  findings, nb = audit_padapatha_markdown(md, path="combined_multi.md", include_validator_issues=False)
  assert nb == 2
  assert not [f for f in findings if f.category == "non_initial_61198_vocative"]


def test_ekadesha_multi_accent_ar_skips_consonant_final_pada():
  md = """<details><summary>मूलम्</summary>

छ्रियामा् आ॑दधा॒ति ।
</details>
<details><summary>पद-पाठः (यान्त्रिकः - 3/3 व्यत्यस्त-स्वराः)</summary>

- श्रि᳓या᳓म् → **श्रिया᳓म्** (अनेकोदात्त-दोषः पा॰ ६.१.१५८, *SB-M*-4/28)
- आ → **आ᳓** (उपसर्गः, *TS*-1105)
- दधाति᳓ → **दधाति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-400)
</details>
"""
  findings, _ = audit_padapatha_markdown(md, path="halanta_ekadesha.md", include_validator_issues=False)
  assert not [f for f in findings if f.category == "ekadesha_multi_accent_ar"]

