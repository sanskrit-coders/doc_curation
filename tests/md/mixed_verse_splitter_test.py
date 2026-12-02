import regex

from doc_curation.md.content_processor.commentary.helper import (
  reorder_cluster_details_before_anchor,
)
from doc_curation.md.content_processor.commentary.mixed_verse_splitter import (
  classify_mixed_verse_commentary,
  extract_adjacent_vipra_for_mula,
  format_interleaved_verse_commentary,
  load_chapter_verse_lookup,
  split_glued_verse_leadins,
)
from doc_curation.md.content_processor.details import common as details_common
from doc_curation_projects.darshana.tantraloka import (
  fix_known_tantraloka_curated_bugs,
  format_tantraloka_chapter,
)


def test_reorder_cluster_details_before_anchor_unwrapped_and_wrapped():
  unwrapped = (
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n'
    'मुनिना मोक्षधर्मादाव् एतच् च\n</details>\n\n'
    '<details><summary>मूलम्</summary>\n\n'
    'मुनिना मोक्षधर्मादावेतच्च प्रविवेचितम् ।\n</details>\n\n'
    '<details><summary>English</summary>\n\n'
    'This has been decided.\n</details>\n\n'
    '<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n'
    'यदुक्तं तेन--\n</details>'
  )
  out = reorder_cluster_details_before_anchor(unwrapped)
  assert out.index('<summary>English</summary>') < out.index('<summary>मूलम्</summary>')
  assert out.index('<summary>मूलम्</summary>') < out.index('<summary>विस्तारः')
  assert reorder_cluster_details_before_anchor(out) == out

  wrapped = (
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n'
    'श्लोकः\n</details>\n\n'
    '<details><summary>सर्वाष् टीकाः</summary>\n\n'
    '<details><summary>मूलम्</summary>\n\n'
    'श्लोकः\n</details>\n\n'
    '<details><summary>English</summary>\n\n'
    'Verse.\n</details>\n</details>'
  )
  out_w = reorder_cluster_details_before_anchor(wrapped)
  assert '<details><summary>सर्वाष् टीकाः</summary>' in out_w
  assert out_w.index('<summary>English</summary>') < out_w.index('<summary>मूलम्</summary>')
  assert reorder_cluster_details_before_anchor(out_w) == out_w


def test_split_glued_verse_leadins_sandhi_and_guards():
  src = (
    "ननु कीदृग्विभागः ? -- इत्याशङ्क्याह -- नव वर्गांस्तु ये प्राहुस्तेषां प्राणशती रवीन् (विः) ॥\n"
    "तदाह येन केनाप्युपायेन गुरुमाराध्य भक्तितः ॥ ४-७० ॥\n"
    "एतदेव प्रथमार्धेनोपसंहरति इत्येष दर्शितोऽस्माभिस्तत्त्वाध्वा विस्तरादथ ।\n"
    "रुद्रजातय एवैते इत्याह भगवाञ्छिवः ॥ ८-२१४ ॥\n"
    "अथ पुत्रकत्वसिद्ध्यै निरूप्यते शिवनिरूपितोऽत्र विधिः ।\n"
    "तमेवाह-\n"
    "यदा तु समयस्थस्य ॥ १६-१ ॥"
  )
  out = split_glued_verse_leadins(src)
  assert "इत्याशङ्क्याह --  \n\nनव वर्गांस्तु" in out
  assert "तदाह  \n\nयेन केनाप्युपायेन" in out
  assert "प्रथमार्धेनोपसंहरति  \n\nइत्येष दर्शितोऽस्माभिः" not in out  # preserves sandhi spelling दर्शितोऽस्माभिस्तत्त्वाध्वा
  assert "प्रथमार्धेनोपसंहरति  \n\nइत्येष दर्शितोऽस्माभिस्तत्त्वाध्वा विस्तरादथ ।  " in out
  # Mid-verse इत्याह inside 8-214 must stay glued
  assert "रुद्रजातय एवैते इत्याह भगवाञ्छिवः ॥ ८-२१४ ॥" in out
  # Standalone तमेवाह- gets blank separator above and below
  assert "विधिः ।\n\nतमेवाह-\n\nयदा तु" in out


def test_extract_adjacent_vipra_ignores_annotations_and_stops_at_prose_leadin():
  gap = (
    'प्रथमं तावदपरां देवीमभिमुखयति--\n\n'
    'मातृ-मान-प्रमेयांश-  \n'
    'शूलाम्बु-ज+++(--→क-)+++कृतास्पदाम् ॥ १-२ ॥'
  )
  mula_body = "मातृमानप्रमेयांश\nशूलाम्बुजकृतास्पदाम् ॥ १-२ ॥"
  rem, vp = extract_adjacent_vipra_for_mula(gap, mula_body)
  assert rem == "प्रथमं तावदपरां देवीमभिमुखयति--"
  assert vp is not None
  assert "शूलाम्बु-ज+++(--→क-)+++कृतास्पदाम् ॥ १-२ ॥" in vp


def test_classify_handles_compound_splits_pratika_glosses_and_closing_ardha():
  paras = [
    "चतुस्त्रिंशमाह्निकम्",
    '" विवेकः "',
    "सुशिवः शिवाय भूयाद्भूयोभूयः सतां महानादः ।\nयो बहिरुल्लसितोऽपि स्वस्माद्रूपान्न निष्क्रान्तः ॥",
    "ननु कथम् ? -- इत्याशङ्क्याह --",
    "इत्थं क्रमोदितिविबोधमहामरीचि-",
    "सम्पूरितप्रसरभैरवभावभागी ॥ ३४-३ ॥",
    "तेनेति, प्राणस्य संवेद्यत्वेन हेतुनेत्यर्थः ।",
    "प्रत्ययो निजमन्त्रस्फारसंवादः ॥",
    "एतदेव श्लोकस्य प्रथमार्धेनोपसंहरति --",
    "इत्यनुत्तरपदप्रविकासे शाक्तमौपयिकमद्य विविक्तम् ॥",
    "इति श्रीमदाचार्याभिनवगुप्तपादविरचिते श्रीतन्त्रालोके स्वरूपप्रकाशनं नाम चतुस्त्रिंशमाह्निकम् ॥ ३४ ॥",
    "इति जयरथविरचितविवेकाख्यव्याख्योपेते समाप्तम् ॥ ३४ ॥",
  ]
  labels, last_v, found = classify_mixed_verse_commentary(
    paras, 34, is_file_top_gap=True, has_seen_mula_before=False
  )
  assert labels == [
    "CHAPTER_HDR",
    "INTRO_VIVEKA",
    "INTRO_VIVEKA",
    "INTRO_VIVEKA",
    "MULA",
    "MULA",
    "VIVEKA",
    "VIVEKA",
    "VIVEKA",
    "MULA",
    "MULA_COL",
    "VIVEKA",
  ]
  assert last_v == 3
  assert found == {3}


def test_format_interleaved_verse_commentary_end_to_end_and_idempotent():
  raw = (
    "+++\ntitle = '३४'\n+++\n\n"
    "चतुस्त्रिंशमाह्निकम्\n\n"
    '" विवेकः "\n\n'
    "इदानीमुपक्रमते--\n\n"
    "यदेतद्बहुधा प्रोक्तमाणवं शिवताप्तये ।  \n"
    "तत्रान्तरन्तराविश्य विश्राम्येत्सविधे पदे ॥ ३४-१ ॥\n\n"
    "तेनेति, प्राणस्य संवेद्यत्वेन हेतुनेत्यर्थः ।\n\n"
    "ननु एवं सति किं स्यात्?--इत्याशङ्क्याह--\n\n"
    "इत्थं क्रमोदितिविबोधमहामरीचि-\n\n"
    "सम्पूरितप्रसरभैरवभावभागी ॥ ३४-२ ॥\n\n"
    "एतदेव अर्धेन उपसंहरति--\n\n"
    "इत्यनुत्तरपदप्रविकासे शाक्तमौपयिकमद्य विविक्तम् ॥\n\n"
    "इति श्रीमदाचार्याभिनवगुप्तपादविरचिते श्रीतन्त्रालोके समाप्तम् ॥ ३४ ॥\n\n"
    "इति जयरथविरचितविवेकाख्यव्याख्योपेते समाप्तम् ॥ ३४ ॥\n"
  )
  stub_hyp = lambda s: s.replace("शिवताप्तये", "शिव-ताप्तये")
  out = format_interleaved_verse_commentary(raw, chapter_num=34, do_hyphene=True, hyphenator_fn=stub_hyp)
  assert details_common.has_balanced_details(out)
  # Chapter intro stays unwrapped before first VP
  first_vp = out.index("<details open><summary>विश्वास-प्रस्तुतिः</summary>")
  assert "चतुस्त्रिंशमाह्निकम्" in out[:first_vp]
  assert '<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n" विवेकः "\n\nइदानीमुपक्रमते--\n</details>' in out[:first_vp]
  assert "सर्वाष् टीकाः" not in out[:first_vp]
  # Compound split merged cleanly inside both VP and MULA of 34-2
  blks = details_common.parse_details(out, recursive=True)
  mulas = [b.body for b in blks if b.title == "मूलम्"]
  vps = [b.body for b in blks if b.title == "विश्वास-प्रस्तुतिः"]
  assert len(mulas) == len(vps) == 4
  assert "शिव-ताप्तये" in vps[0]
  assert "शिवताप्तये" in mulas[0]
  assert "महामरीचि-" in mulas[1] and "३४-२" in mulas[1]
  assert "इत्यनुत्तरपदप्रविकासे" in mulas[2]
  assert "तेनेति, प्राणस्य" in out
  # Idempotent when re-run with do_hyphene=False (existing blocks preserved)
  assert format_interleaved_verse_commentary(out, chapter_num=34, do_hyphene=False) == out


def test_fix_known_tantraloka_curated_bugs_and_lookup(tmp_path):
  ref = tmp_path / "m93.md"
  ref.write_text(
    "+++\ntitle = 'ref'\n+++\n\n"
    "मुनिना मोक्षधर्मादावेतच्च प्रविवेचितम् ॥ १५-५१३ ॥\n",
    encoding="utf-8",
  )
  lookup = load_chapter_verse_lookup([ref])
  assert lookup[(15, 513)].startswith("मुनिना मोक्षधर्मादावेतच्च")

  ch15 = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "मुनिना मोक्षधर्मादाव् एतच् च प्रविवेचितम्\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "मुकुटादिषु शास्त्रेषु ॥\n</details>"
  )
  fixed15 = fix_known_tantraloka_curated_bugs(15, ch15)
  assert "मुकुटादिषु" not in fixed15
  assert "मुनिना मोक्षधर्मादावेतच्च प्रविवेचितम् ।\n</details>" in fixed15

  ch15_full = f"+++\ntitle = '१५'\n+++\n{ch15}\n"
  formatted15 = format_tantraloka_chapter(15, ch15_full, lookup, do_hyphene=False)
  assert "मुनिना मोक्षधर्मादावेतच्च प्रविवेचितम् ।\n</details>" in formatted15
  assert "<summary>सर्वाष् टीकाः</summary>" in formatted15

  ch29 = (
    "<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n"
    "व्याख्या ॥ ४८ ॥\n\n"
    "प्रसरेच्छक्तिरुच्छूना सोल्लासो भैरवः पुनः ।\n</details>\n\n"
    "<details><summary>हिन्दी</summary>\n\n"
    "हिन्दी ४८।\n</details>"
  )
  fixed29 = fix_known_tantraloka_curated_bugs(29, ch29)
  assert regex.search(r"व्याख्या ॥ ४८ ॥\s*</details>\s*<details><summary>हिन्दी</summary>\s*हिन्दी ४८।\s*</details>\s*प्रसरेच्छक्तिरुच्छूना", fixed29)
