"""Unit tests for the Vaikhānasa Mantra-Saṁhitā (`te-1945` + `Resnick`) integration pipeline."""

from __future__ import annotations

import os
import pytest

from doc_curation.sanskrit.accent import reconciler, sandhi_check
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa import (
  canonical_matcher as cm,
  padapatha_builder as pb,
  padapatha_coverage as pc,
  pipeline,
  shuddhipatram as shp,
  source_parser as sp,
)


def test_strip_intro_header_all_variants():
  # Praśna 7 Śrīnivāsa recension header
  hdr, body = sp._strip_intro_header(
    "पारमात्मिकोपनिषत् श्री श्रीनिवास दीक्षितीय भाष्यानुसारी हरिःओम्। विष्णु॒स्सर्वे॑षा॒ मधि॑पतिः।"
  )
  assert "पारमात्मिकोपनिषत्" in hdr
  assert body.startswith("विष्णु॒स्सर्वे॑षा")

  # Praśna 2 spaced header
  hdr2, body2 = sp._strip_intro_header(
    "श्रीनिवास परब्रह्मणेनमः. श्री वै खा न स म न्त्र प्र श्ना ष्ट के २६ २७ २८ हरिःओम्॥ धाताददा॑तुनो॒र॑यि"
  )
  assert "श्रीनिवास" in hdr2
  assert body2.startswith("धाताददा॑तुनो")

  # Praśna 5/2 rubric
  hdr3, body3 = sp._strip_intro_header("आवरणसप्तकेषूक्त मूर्तिहोमः ॐविष्णवे॑ स्वाहा॑ ।")
  assert hdr3 == "आवरणसप्तकेषूक्त मूर्तिहोमः"
  assert body3.startswith("ॐविष्णवे॑")

  # Praśna 8 śatāṣṭaka title
  hdr4, body4 = sp._strip_intro_header("भगवच्छता॒ष्टक॒म्. नारा॒यणाय॒ स्वाहा॑ ।")
  assert "भगवच्छता" in hdr4
  assert body4.startswith("नारा॒यणाय")


def test_split_khanda_and_litany_detection():
  litany = "नारा॒यणाय॒ स्वाहा॑ । न॒राय॒ स्वाहा॑ । शौर॑ये॒ स्वाहा॑ । चक्र॑पाणये॒ स्वाहा॑ ॥ १ ॥"
  clauses = sp.split_khanda_into_clauses(litany)
  assert len(clauses) == 4
  assert clauses[-1].endswith("॥ १ ॥")
  assert sp.is_litany_khanda(clauses)

  non_litany = "इन्द्रोऽहमस्मि यज॒माना॒य देवाः । उ॒भाभ्यान्देवसवितः प्रहरेम वीतये॑ ॥ १ ॥"
  clauses2 = sp.split_khanda_into_clauses(non_litany)
  assert len(clauses2) == 2
  assert not sp.is_litany_khanda(clauses2)


def test_normalize_vaikhaanasa_orthography():
  # Telugu gum-kāra `ग्ꣳ` / `ग्ग्ꣳ` / `ग्गं` + ASCII colon `:` + Southern space-before-doubled-sibilant
  s = pb.normalize_vaikhaanasa_orthography("मा᳓हि᳓ग्ꣳसत् वीर᳓ग्ꣳ᳓ मग्गंस्थाः वि᳓ष्णो: प्र᳓सृता स्सम᳓स्ता ॥ १.१ ॥")
  assert "ग्ं" not in s and "ग्म्" not in s and "ꣳ" not in s and "ग्गं" not in s
  assert "मंस्थाः" in s
  assert "वि᳓ष्णोः" in s
  assert "प्र᳓सृताः सम᳓स्ता" in s
  assert s.endswith("॥")

  # Telugu line-wrap cluster joining repairs impossible initial clusters without touching valid ones
  joined = pb._join_telugu_linewrap_clusters(
    "भगवा न्विष्णुः पशुभि र्ब्रह्म विष्व ङ्व्यक्रामत् प्रणय न्तम् मेभूया त्स्वाहा"
  )
  assert joined == "भगवान्विष्णुः पशुभिर्ब्रह्म विष्वङ्व्यक्रामत् प्रणयन्तम् मेभूयात्स्वाहा"
  preserved = pb._join_telugu_linewrap_clusters(
    "वयं द्विष्मः अहनी द्यौरिवासि देव स्तनयन् ते म्रियन्ते स न्यस्तः"
  )
  assert preserved == "वयं द्विष्मः अहनी द्यौरिवासि देव स्तनयन् ते म्रियन्ते स न्यस्तः"


def test_normalize_vaikhaanasa_for_us():
  us = pb.normalize_vaikhaanasa_for_us("नारा॒यणाय॒ स्वाहा॑ । विष्णो:")
  assert "᳓" in us
  assert ":" not in us and "ः" in us
  assert "\u0951" not in us and "\u0952" not in us


def test_normalize_non_jatya_svarita_marks():
  # `स्वः᳙` (`्` + `व`) keeps `S`; non-jātya `अज᳙रम्` / `हि᳙` converts `S` -> `U`
  res = pb._normalize_non_jatya_svarita_marks(
    ["स्वः", "अ-जरम्", "हि"],
    [("S",), ("", "S", ""), ("S",)],
  )
  assert res == [("S",), ("", "U", ""), ("U",)]


def test_same_clause_subordinator_and_padadi_and_vocative_shape():
  assert pb._has_same_clause_subordinator(["यत्कामाः", "ते", "जुहुमः"], [0, 0, 0], 2)
  assert not pb._has_same_clause_subordinator(["अग्निः", "ददाति"], [0, 0], 1)
  assert pb._is_at_padadi(0, "प्रजापते", "", "प्रजापते न त्वदेतानि")
  assert not pb._is_at_padadi(5, "सूक्ष्म", "परम", "विष्णुः सर्वेषां परम सूक्ष्म")
  assert not pb._is_plausible_vocative_shape("कक्")
  assert not pb._is_plausible_vocative_shape("मूर्ति")
  assert pb._is_plausible_vocative_shape("विष्णो")
  assert pb._is_plausible_vocative_shape("भगवन्")


def test_align_te_stream_to_mantra_targets_handles_dve_cha():
  stream = "विष्णुः सर्वेषां स्वाहा । पित्रे स्वाहा द्वेच ॥ १० ॥"
  res = sp.align_te_stream_to_mantra_targets(stream, ["विष्णुः सर्वेषां स्वाहा", "पित्रे स्वाहा द्वे च"])
  assert len(res) == 2
  assert res[0][1] > 0.8
  assert res[1][1] > 0.8


def test_format_vp_summary_and_prashna7_st_idempotency():
  assert pb.format_vp_summary_with_vyat("विश्वास-प्रस्तुतिः - ०१ विष्णुः", 3, 15) == "विश्वास-प्रस्तुतिः - ०१ विष्णुः (3/15 व्यत्यस्त-स्वराः)"
  assert pb.format_vp_summary_with_vyat("विश्वास-प्रस्तुतिः - ०१ विष्णुः (2/10 व्यत्यस्त-स्वराः)", 0, 15) == "विश्वास-प्रस्तुतिः - ०१ विष्णुः"
  assert pb.format_vp_summary_with_vyat("विश्वास-प्रस्तुतिः", 0, 10, is_yantra_svara=True) == "विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)"

  st_orig = "<details><summary>मूलम्</summary>\n\nविष्णुः\n</details>\n\n<details><summary>श्रीनिवास-यज्वा</summary>\n\nभाष्यम्\n</details>"
  r72 = sp.ResnickMantra("7.2.1.1", "1.1", "विष्णुः", "विष्णुः", [(1, "Test note.")])
  once = pipeline._inject_into_prashna7_st(
    st_orig, te71="विष्णुः द्र", te72="विष्णुः श्री", res71=None, res72=r72,
    pp_summary="पद-पाठः (यान्त्रिकः)", pp_lines=["- वि᳓ष्णुः (*TS*-10)"],
  )
  twice = pipeline._inject_into_prashna7_st(
    once, te71="विष्णुः द्र", te72="विष्णुः श्री", res71=None, res72=r72,
    pp_summary="पद-पाठः (यान्त्रिकः)", pp_lines=["- वि᳓ष्णुः (*TS*-10)"],
  )
  assert once == twice
  assert "मूलम् - १९४५ (श्रीनिवास-दीक्षितीयम्)" in once
  assert "मूलम् - १९४५ (भास्करीयम्)" in once
  assert "मूलम् - Resnick (श्रीनिवास-दीक्षितीयम्)" in once
  assert "*Resnick n.1:* Test note." in once
  assert once.index("पद-पाठः (यान्त्रिकः)") < once.index("श्रीनिवास-यज्वा")


def test_upadhmaniya_jihvamuliya_handling():
  # `reconciler` preserves `ᳶ`/`ᳵ` in rebuilt tokens and normalizes them to visarga `ः` in bare form
  assert reconciler.bare_devanagari("आ᳓पᳶ") == "आपः"
  assert reconciler.bare_devanagari("दे᳓वᳵ") == "देवः"
  rebuilt = reconciler.apply_marks_to_token("उभा᳓भ्या᳓न्दे᳓व᳓स᳓वि᳓तᳶ", ["", "U", "", "U", "", "U", "", ""])
  assert rebuilt == "उभा᳓भ्यान्दे᳓वस᳓वितᳶ"
  assert sandhi_check.verify_mantra_sandhi(["आपः", "पुनन्तु"], "आपᳶ पुनन्तु")[0]
  assert pb.normalize_vaikhaanasa_orthography("आ᳓पᳶ पादावनेजनी") == "आ᳓पः पादावनेजनी"
  assert pipeline._first_words_label("आ᳓पᳶ पादावनेजनी") == "आपः पादावनेजनी"


def test_meter_aware_rk_grouping_prevents_bad_half_verse_splits():
  # Gāyatrī `16 + 8` written with single dandas must stay 1 unit, never split at hemistich!
  clauses = [
    "उदु त्यं जातवेदसं देवं वहन्ति केतवः ।",
    "दृशे विश्वाय सूर्यम् ।",
    "चित्रं देवानामुदगादनीकं चक्षुर्मित्रस्य वरुणस्याग्नेः ।",
    "आप्रा द्यावापृथिवी अन्तरिक्षं सूर्य आत्मा जगतस्तस्थुषश्च ।",
  ]
  grouped = cm.group_clauses_into_complete_mantras(clauses, canon_index=None)
  assert len(grouped) == 2
  assert "उदु त्यं" in grouped[0][0] and "दृशे विश्वाय" in grouped[0][0]
  assert "चित्रं देवानाम्" not in grouped[0][0] and "चित्रं" in grouped[1][0] and "जगतस्तस्थुषश्च" in grouped[1][0]


def test_shuddhipatram_parsing_and_guarded_page_replacement(tmp_path):
  sp_md = tmp_path / "sp.md"
  sp_md.write_text(
    "[[P203]]\n\n"
    "| पुट | पङ्क्ति | असाधु | साधु |\n"
    "| :--- | :--- | :--- | :--- |\n"
    "| ७८ | १७ | परि॑ष्वज॥ | परि॑ष्वज॥ नमो॑ |\n"
    "|  |  |  | वा॒चे। |\n"
    "| ,, | १८ | स॑न्निभ | सन्नि॑भम् |\n",
    encoding="utf-8",
  )
  entries = shp.parse_shuddhipatram(str(sp_md), "SHARIRA")
  assert len(entries) == 2
  assert entries[0].target_page == 78 and entries[0].right == "परि॑ष्वज॥ नमो॑ वा॒चे।"
  assert entries[1].target_page == 78 and entries[1].line_num == 18

  # Syllable-boundary guard: `म॒धु॒श्च्य` must NOT split before `ु` in `म॒धु॒श्च्युत`
  parts = shp._split_by_pages("[[P003]]\nम॒धु॒श्च्युत॒श्शुच॑यो॒\n")
  ok, reason = shp._replace_on_page(parts, 3, "म॒धु॒श्च्य", "म॒धु॒श्चु", is_auto=True)
  assert not ok and reason == "already_or_absent"

  # Suffix-doubling guard: `स॑न्निभ` -> `सन्नि॑भम्` must NOT double `म्` when body already has `स॑न्निभम्`
  parts2 = shp._split_by_pages("[[P039]]\nकोश॒ स॑न्निभम् ।\n")
  ok2, reason2 = shp._replace_on_page(parts2, 39, "स॑न्निभ", "सन्नि॑भम्", is_auto=True)
  assert not ok2 and reason2 == "suffix_already_present"

  # Clean idempotent insertion on exact page
  parts3 = shp._split_by_pages("[[P078]]\nपरिष्वज ।\n")
  ok3, _ = shp._replace_on_page(parts3, 78, "परिष्वज", "परिष्वज ॥ नमो॑ वा॒चे ।")
  assert ok3 and "नमो॑ वा॒चे" in "".join(parts3)
  ok4, reason4 = shp._replace_on_page(parts3, 78, "परिष्वज", "परिष्वज ॥ नमो॑ वा॒चे ।")
  assert not ok4 and reason4 == "already_applied"


def test_canonical_matcher_stride1_query_parity_and_js_include_spans():
  # 1-char visarga deletion early in a mantra must NOT break stride-2 indexed 6-gram matching!
  ent = cm.CanonicalMantraEntry(
    source_tag="RV",
    priority=5,
    is_static_pair=True,
    vp_url="/vedAH_Rk/shAkalam/saMhitA/vishvAsa-prastutiH/01/089/08_bhadraM_karNebhiH.md",
    st_url="/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/01/089/08_bhadraM_karNebhiH.md",
    details_pattern="",
    title_hint="०८ भद्रं कर्णेभिः",
    norm=cm.canonical_match_norm(
      "भद्रं कर्णेभिः शृणुयाम देवा भद्रं पश्येमाक्षभिर्यजत्राः स्थिरैरङ्गैस्तुष्टुवांसस्तनूभिर्व्यशेम देवहितं यदायुः"
    ),
    n_chars=100,
  )
  idx = cm.CanonicalMantraIndex([ent])
  m = idx.match_mantra(
    "भ॒द्रंकर्णे॑भि श्शृणुयामदेवा भ॒द्रंपश्ये॑ माक्ष॒भिर्य॑ जत्राः । स्थि॒रैरंगै॑ स्तुष्टु॒वां स॑स्त॒नूभि॒ र्व्यशे॑म दे॑वहितं य॑दायुः॑ ॥"
  )
  assert m is not None and m.is_exact and m.score > 0.99

  # `find_js_include_spans` handles both `class="js_include"` and `class="js_include collapsed"`
  sample = (
    '<div class="js_include" url="/a/vp.md"><div>nested</div></div>\n'
    '<div class="js_include collapsed" url="/b/st.md">body</div>'
  )
  spans = cm.find_js_include_spans(sample)
  assert [sp_item[3] for sp_item in spans] == ["/a/vp.md", "/b/st.md"]


def test_split_khanda_merges_stray_non_letter_markers():
  clauses = sp.split_khanda_into_clauses(
    "सूर्य॑ऐ॒ष ते॑पु॒त्र स्तं ते॒परि॑ददामि । (तच्चक्षु॑र्दे॒वहि॑तं पु॒रस्ता॑च्छुक्रमु॒च्चर॑त् ॥ ) ४७ ॥"
  )
  assert len(clauses) == 2
  assert clauses[-1].endswith(") ४७ ॥")


def test_padapatha_coverage_helpers():
  # `split_top_level_sections` ignores `##` lines inside `<details>` blocks (e.g. Resnick text)
  md = (
    "+++\ntitle = \"test\"\n+++\n\n"
    "## ०१ पहला\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n<details><summary>मूलम् - Resnick</summary>\n\n## ९९ inner\nbody\n</details>\n</details>\n\n"
    "## ०२ दूसरा\n\nbody\n"
  )
  pre, secs = pc.split_top_level_sections(md)
  assert "title" in pre
  assert len(secs) == 2
  assert secs[0].startswith("## ०१ पहला") and secs[1].startswith("## ०२ दूसरा")

  # `_clean_prefilled_vp_for_padapatha` strips glosses, bold, HTML wrappers, and `[[OLD|NEW]]` -> OLD
  vp_div = (
    '<div class="js_include" url="/x">\n'
    '<details open><summary>विश्वास-प्रस्तुतिः - ०१</summary>\n\n'
    '**वैश्वानरो᳓** रश्मि᳓भिर् मा [[पु᳓नातु|पुना᳓तु]]+++(=शोधयतु)+++ ॥47॥\n'
    "</details>\n</div>"
  )
  cleaned = pc._clean_prefilled_vp_for_padapatha(vp_div)
  assert cleaned == "वैश्वानरो᳓ रश्मि᳓भिर् मा पु᳓नातु ॥"

  # `_insert_into_sarvash_tiikaah` places local PP before an existing ST `js_include`
  sec = (
    "## ०१ टेस्ट्\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम् - १९४५</summary>\n\nमन्त्रः\n</details>\n\n"
    '<div class="js_include" url="/st.md">\nbody\n</div>\n</details>\n'
  )
  inserted = pc._insert_into_sarvash_tiikaah(
    sec, "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- म᳓न्त्रः\n</details>", position="before_st_include"
  )
  assert inserted.index("मूलम् - १९४५") < inserted.index("पद-पाठः (यान्त्रिकः)") < inserted.index('/st.md')


def test_parse_resnick_part_skips_headings_and_detects_five_part_korvais(tmp_path):
  part_dir = tmp_path / "5" / "1"
  part_dir.mkdir(parents=True)
  (part_dir / "191.md").write_text(
    "+++\ntitle = \"191\"\n+++\n\n"
    "५.१.१९१.१ धन्याय स्वाहा\n"
    "## १\n"
    "५.१.०.४१.१ हरिण्यै स्वाहा\n",
    encoding="utf-8",
  )
  khandas = sp.parse_resnick_part("5/1", resnick_dir=str(tmp_path))
  assert len(khandas) == 1
  assert len(khandas[0].mantras) == 1
  assert "##" not in khandas[0].mantras[0].text
  assert len(khandas[0].korvais) == 1
  assert khandas[0].korvais[0].ref_id == "5.1.0.41.1"


@pytest.mark.skipif(
  not os.path.exists(sp.DEFAULT_TE1945_DIR) or not os.path.exists(sp.DEFAULT_RESNICK_DIR),
  reason="Local Vaikhānasa te-1945/Resnick corpus not present in CI",
)
def test_local_source_parsing_and_alignment_coverage():
  for te_rel in ("1.md", "2.md", "5/1.md", "7/1.md", "7/2.md", "8/2.md"):
    _, ans = sp.parse_te1945_file(te_rel, is_paramatmika=te_rel.startswith("7/"))
    assert ans and sum(len(a.khandas) for a in ans) > 0
  res51 = sp.parse_resnick_part("5/1")
  assert len(res51) >= 180
  # Verify structured `<details>` Resnick file `5/1/120_AtmasUktam.md` parses cleanly without HTML leakage
  atma = [k for k in res51 if k.khanda_num == 120]
  assert len(atma) == 1 and len(atma[0].mantras) >= 10
  assert all("<details" not in m.text and "</details>" not in m.text for m in atma[0].mantras)
  assert any(
    any("रामकृष्णदीक्षितः" in title for title, _ in m.extra_commentaries)
    for m in atma[0].mantras
  )
