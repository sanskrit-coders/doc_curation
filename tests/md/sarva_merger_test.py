"""Unit tests for doc_curation.md.content_processor.commentary.sarva_merger."""

import re

from doc_curation.md.content_processor.commentary.sarva_merger import (
  CommentaryItem,
  align_items_dp,
  align_lecture_runs_dp,
  assemble_and_wrap_chapter,
  extract_pratika_slp1,
  extract_verse_nums_from_dev,
  make_4grams,
  norm_dev_to_loose_roman,
  norm_dev_to_slp1,
  norm_roman_to_loose,
  parse_bold_mula_multi_commentator,
  parse_host_clusters,
  parse_interleaved_mula_commentary,
  parse_shloka_header_lecture,
  reconcile_commentary_sources,
  set_containment,
  verify_merged_markdown,
)
from doc_curation.md.content_processor.details.common import parse_details
from doc_curation_projects.puraaNa.viShNu_puraaNam.sarva_prastuti import (
  SVC_HEADER_HANDLERS,
  SVC_SKIP_LINE_RE,
  VCE_SHLOKA_HEADER_RE,
  VCM_HEADER_RE,
  classify_svc_colophon,
  merge_chapter_texts,
)


def test_roman_devanagari_loose_alignment_preserves_roopa_and_kruta():
  # Regression test: "oo"->"u" must NOT feed into "ru"->"f" and corrupt svaroopa/purusha
  dev_svarupa = norm_dev_to_loose_roman("एकानेकस्वरूपाय स्थूलसूक्ष्मात्मने नमः")
  rom_svarupa = norm_roman_to_loose("Eka aneka svaroopaaya sthoola sookshmaatmane namah")
  assert set_containment(make_4grams(rom_svarupa), make_4grams(dev_svarupa)) >= 0.80

  dev_kruta = norm_dev_to_loose_roman("कृतपौर्वाह्णिकक्रियम् पुरुषोत्तमः")
  rom_kruta = norm_roman_to_loose("kruta pourvaanhika kriyam purushottamah")
  assert set_containment(make_4grams(rom_kruta), make_4grams(dev_kruta)) >= 0.70


def test_verse_num_and_pratika_extractors():
  assert extract_verse_nums_from_dev("॥ ३,७.२६ ॥") == [26]
  assert extract_verse_nums_from_dev("॥ १-३ ॥") == [1, 2, 3]
  assert extract_verse_nums_from_dev("पुण्य-पाप-**परिक्षये ॥** ९९ ॥") == [99]
  assert "parasara" in extract_pratika_slp1("अथ भगवान् पराशरः प्रश्नं निबध्नाति—पराशराम् इति श्लोकेन ॥")


def test_parse_host_clusters_drops_empty_triplet_and_preserves_existing():
  host_md = """+++
title = "०१"
+++
[पहला अध्याय]

<details><summary>विषय</summary>

उपोद्घातः
</details>

<details open><summary>मूलम् (वचनम्)</summary>

श्रीसूत उवाच
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

पराशरं मुनिवरं कृतपौर्वाह्णिकक्रियम् ॥ १ ॥
</details>

<details><summary>मूलम्</summary>

पराशरं मुनिवरं कृतपौर्वाह्णिकक्रियम् ॥ १ ॥
</details>

<details><summary>विष्णुचित्तः</summary>

हस्त-सम्पादित-विष्णुचित्त-टीका ॥ १ ॥
</details>

<details><summary>अनुवाद (हिन्दी)</summary>

श्रीसूतजी बोले ॥ १ ॥
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

</details>

<details><summary>मूलम्</summary>

</details>

<details><summary>अनुवाद (हिन्दी)</summary>

</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

त्वत्तो हि वेदाध्ययनम् अधीतम् अखिलं गुरो ॥ २ ॥
</details>

<details><summary>मूलम्</summary>

त्वत्तो हि वेदाध्ययनम् अधीतम् अखिलं गुरो ॥ २ ॥
</details>
"""
  fm, tokens, clusters = parse_host_clusters(
    host_md,
    existing_commentary_map={"विष्णुचित्तः": "vishnuchitta"},
  )
  assert 'title = "०१"' in fm
  assert len(clusters) == 2
  assert clusters[0].verse_nums == [1]
  assert clusters[0].existing_commentaries["vishnuchitta"] == ["हस्त-सम्पादित-विष्णुचित्त-टीका ॥ १ ॥"]
  assert clusters[1].verse_nums == [2]


def test_parse_bold_mula_multi_commentator_dedup_joint_prakshepa_and_narrowing():
  svc_md = """+++
title = "०१"
+++

**पराशरं मुनिवरं कृतपौर्वाह्णिकक्रियम् ॥१॥**

**श्रीधरः : पराशरम्** इति स्वस्मिन् परोक्ष-निर्देशः[^१] ॥१॥

**विष्णुचित्तः-** पराशराम् इति श्लोकेन । परान् आशृणाति इति पराशरः ॥१॥

<details><summary>प्रक्षेपः (द्रष्टुं नोद्यम्)</summary>

अयं पाठः सन्दिग्धः ।
</details>

**त्वत्तो हि वेदाध्ययनम् अधीतम् अखिलं गुरो ॥२॥**

**श्रीधरः** — त्वत्तो वेदाध्ययनम् अधीतं कृतम् इत्य् अर्थः ॥२॥

**धर्म-शास्त्राणि सर्वाणि तथाङ्गानि यथा-क्रमम् ॥३॥**

**श्रीधरः** — त्वत्तो वेदाध्ययनम् अधीतं कृतम् इत्य् अर्थः ॥३॥

**विष्णु-चित्तः, श्रीधरः : **उभय-साधारण-व्याख्या ॥३॥

**सोऽहम् इच्छामि धर्मज्ञ श्रोतुं त्वत्तो यथा जगत् ॥४॥**
**यन्-मयं च जगद् ब्रह्मन् यतश् चैतच् चराचरम् ॥५॥**
**यत्-प्रमाणानि भूतानि देवादीनां च सम्भवम् ॥६॥**
**सूर्यादीनां च संस्थानं प्रमाणं मुनि-सत्तम ॥७॥**
**कल्पान् कल्प-विभागांश् च चातुर्युग-विकल्पितान् ॥८॥**

**जीव-गोस्वामी** : कल्पान् महाकल्पान् इति विशेषः ।

[^१]: पाद-टिप्पनी एकम् ।
"""
  res = parse_bold_mula_multi_commentator(
    svc_md,
    SVC_HEADER_HANDLERS,
    source_label="SVC",
    colophon_classifier=classify_svc_colophon,
    skip_line_re=SVC_SKIP_LINE_RE,
  )
  assert res.unhandled_lines == []
  assert res.dedup_counts["sridhara"] == 1
  # Sridhara: v1 + v2 (v3 duplicate removed) + joint v3 = 3 items
  sri = res.items_by_author["sridhara"]
  assert len(sri) == 3
  assert sri[0].text.startswith("**पराशरम्** इति")
  assert "१" in sri[0].fn_defs

  # Vishnuchitta: v1 (with attached प्रक्षेपः) + joint v3 = 2 items
  vc = res.items_by_author["vishnuchitta"]
  assert len(vc) == 2
  assert vc[0].extra_blocks == [("प्रक्षेपः (द्रष्टुं नोद्यम्)", "अयं पाठः सन्दिग्धः ।")]

  # Unnumbered Jiva after 5 skipped verses narrows preceding_mula to the last 2 verses (7, 8)
  jiva = res.items_by_author["jiva"]
  assert len(jiva) == 1
  assert jiva[0].preceding_mula_nums == [7, 8]


def test_parse_interleaved_mula_commentary_strips_html_and_extra_mula():
  host_md = """+++
title = "०१"
+++
<details open><summary>विश्वास-प्रस्तुतिः</summary>

भगवन् यन् नरैः कार्यं साधु-कर्मण्य् अवस्थितैः ॥ १ ॥
</details>

<details><summary>मूलम्</summary>

भगवन् यन् नरैः कार्यं साधु-कर्मण्य् अवस्थितैः ॥ १ ॥
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

ततश् च नरः ॥ ४० ॥
</details>

<details><summary>मूलम्</summary>

ततश् च नरः ॥ ४० ॥
</details>
"""
  _, _, clusters = parse_host_clusters(host_md)
  vcm_md = """+++
title = "01"
+++
<div id="pl-73202" claऽऽ="panel-layout">
<div id="panel-73202-0-0-0" claऽऽ="ऽo-panel">

**श्रीविष्णुपुराणम्**

**अथ प्रथमोऽध्यायः**

श्रीभगवानुवाच

भगवन्यन्नरैः कार्यं साधुकर्मण्यवस्थितैः ॥ १ ॥

एवं संक्षिप्योक्तं दर्शयति-भगवन्नेति ॥ नित्यनैमित्तिकात्मकम् उक्तम् ॥ १ ॥

तस्माच्च दमः ॥ ३५ ॥

ततश्च नरः ॥ ४० ॥

नर इति ॥ तस्य पुत्रः ॥ ४० ॥

</div></div>
"""
  # Verse 35 is omitted by GP host, but supplied via extra_mula_slp1 from parallel edition
  items, cols = parse_interleaved_mula_commentary(
    vcm_md,
    clusters,
    author="vishnuchitta",
    extra_mula_slp1=[norm_dev_to_slp1("तस्माच्च दमः ॥ ३५ ॥")],
    header_re=VCM_HEADER_RE,
  )
  assert cols == []
  # Must contain ONLY the 2 real commentary blocks (guṇa-sandhi भगवन्नेति and नर इति),
  # NOT the WordPress div, NOT श्रीभगवानुवाच, and NOT the host-omitted verse 35!
  assert len(items) == 2
  assert "भगवन्नेति" in items[0].text
  assert "नर इति" in items[1].text


def test_parse_lecture_and_recap_run_dp_alignment():
  host_md = """+++
title = "०२"
+++
<details open><summary>विश्वास-प्रस्तुतिः</summary>

अविकाराय शुद्धाय नित्याय परमात्मने ॥ १ ॥
नमो हिरण्यगर्भाय हरये शङ्कराय च ॥ २ ॥
</details>
<details><summary>मूलम्</summary>

अविकाराय शुद्धाय नित्याय परमात्मने ॥ १ ॥
नमो हिरण्यगर्भाय हरये शङ्कराय च ॥ २ ॥
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

एकानेकस्वरूपाय स्थूलसूक्ष्मात्मने नमः ॥ ३ ॥
</details>
<details><summary>मूलम्</summary>

एकानेकस्वरूपाय स्थूलसूक्ष्मात्मने नमः ॥ ३ ॥
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

सर्गस्थितिविनाशानां जगतो यो जगन्मयः ॥ ४ ॥
</details>
<details><summary>मूलम्</summary>

सर्गस्थितिविनाशानां जगतो यो जगन्मयः ॥ ४ ॥
</details>
"""
  _, _, clusters = parse_host_clusters(host_md)
  vce_md = """+++
title = "02"
+++

## 1
_____
Sri Vishnu Puraana, Amsha 1, Chapter 2, Shloka 1:
Avikaaraaya shuddhaaya nityaaya paramaatmane ||
First class explanation of shloka 1.

## 2
Sri Vishnu Puraana, Amsha 1, Chapter 2, Shloka 3:
Eka aneka svaroopaaya sthoola sookshmaatmane namah ||
First class explanation of shloka 3.

Sri Vishnu Puraana, Amsha 1, Chapter 2, Shloka 4:
Sarga sthiti vinaashaanaam jagato yo jaganmayah ||
End of class 1 on shloka 4 (cf. Amsha 1, Chapter 9, Shloka 1: cross-ref ignored).

## 3
Sri Vishnu Puraana, Amsha 1, Chapter 2, Shloka 2:
Namo hiranya garbhaaya haraye shankaraaya cha ||
Class 2 recap of shloka 2.

Sri Vishnu Puraana, Amsha 1, Chapter 2, Shloka 3:
Eka aneka svaroopaaya sthoola sookshmaatmane namah ||
Class 2 recap of shloka 3.
"""
  pre, items = parse_shloka_header_lecture(
    vce_md,
    VCE_SHLOKA_HEADER_RE,
    author="narasimhan",
    expected_book=1,
    expected_chapter=2,
  )
  assert pre == ""
  # Cross-reference to Chapter 9 Shloka 1 was NOT split into a fake item!
  assert len(items) == 5
  assert all("## " not in it.text and "_____" not in it.text for it in items)

  assign, scores = align_lecture_runs_dp(items, clusters)
  # Shloka 1 -> cluster 0, Shloka 3 -> cluster 1, Shloka 4 -> cluster 2,
  # Recap Shloka 2 -> BACK to cluster 0, Recap Shloka 3 -> cluster 1!
  assert assign == [0, 1, 2, 0, 1]
  assert all(sc >= 4.0 for sc in scores)


def test_reconcile_repairs_corruption_fills_gap_and_rejects_foreign_paste():
  host_md = """+++
title = "०८"
+++
<details open><summary>विश्वास-प्रस्तुतिः</summary>

पुलस्त्यवरदानेन ममाप्येतत् स्मृतिं गतम् ॥ ५० ॥
</details>
<details><summary>मूलम्</summary>

पुलस्त्यवरदानेन ममाप्येतत् स्मृतिं गतम् ॥ ५० ॥
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

कंसस्तदोद्विग्नमनाः प्राह सर्वान्महासुरान् ॥ ५१ ॥
</details>
<details><summary>मूलम्</summary>

कंसस्तदोद्विग्नमनाः प्राह सर्वान्महासुरान् ॥ ५१ ॥
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

यस्मिन् न्यस्तमतिर् न याति नरकम् ॥ ५७ ॥
</details>
<details><summary>मूलम्</summary>

यस्मिन् न्यस्तमतिर् न याति नरकम् ॥ ५७ ॥
</details>
"""
  _, _, clusters = parse_host_clusters(host_md)

  # Primary has corrupted v50 and pure अस्पष्टम् on v57, missing v51
  p50 = CommentaryItem(
    author="vishnuchitta",
    text="ममाप्येतत् स्मृतिं गतम् इति पूर्वम् उक्तम् उपजीव्योच्यते । \\#\\# कृत-युगे दक्षादि \\#\\# अस्पष्टम्",
    source="SVC",
    preceding_mula_slp1=clusters[0].mula_slp1,
    preceding_mula_4g=clusters[0].mula_4g,
    preceding_mula_nums=[50],
  )
  p57 = CommentaryItem(
    author="vishnuchitta",
    text="अस्पष्टम् मनो-निवेशेन ध्यानं, भगवति चेतः-स्थितिः समाधिः ॥५७॥",
    source="SVC",
    preceding_mula_slp1=clusters[2].mula_slp1,
    preceding_mula_4g=clusters[2].mula_4g,
    trailing_nums=[57],
  )

  # Fallback has clean v50, missing v51, clean v57, plus a foreign-chapter verse with low match score
  f50 = CommentaryItem(
    author="vishnuchitta",
    text="पुलस्त्येति ॥ ममाप्येतत् स्मृतिं गतमिति पूर्वमुक्तमुपजीव्योच्यते । आद्ये कृतयुगे दक्षादिपुरकुत्सान्तः संप्रदायः ॥ ५० ॥",
    source="VCM",
    preceding_mula_slp1=clusters[0].mula_slp1,
    preceding_mula_4g=clusters[0].mula_4g,
    trailing_nums=[50],
    pratika_slp1=extract_pratika_slp1("पुलस्त्येति ॥"),
  )
  f51 = CommentaryItem(
    author="vishnuchitta",
    text="कंस इति ॥ उद्विग्नमनाः सन्तप्तचित्तः सर्वान्महासुरान् प्राह ॥ ५१ ॥",
    source="VCM",
    preceding_mula_slp1=clusters[1].mula_slp1,
    preceding_mula_4g=clusters[1].mula_4g,
    trailing_nums=[51],
    pratika_slp1=extract_pratika_slp1("कंस इति ॥"),
  )
  f57 = CommentaryItem(
    author="vishnuchitta",
    text="यस्मिन्निति ॥ मतिः ज्ञानं, आत्मनि मनोनिवेशनं ध्यानं, भगवति चेतःस्थितिः समाधिः ॥ ५७ ॥",
    source="VCM",
    preceding_mula_slp1=clusters[2].mula_slp1,
    preceding_mula_4g=clusters[2].mula_4g,
    trailing_nums=[57],
    pratika_slp1=extract_pratika_slp1("यस्मिन्निति ॥"),
  )

  # Foreign-chapter paste (different verse text & unrelated number) must be rejected!
  f_foreign = CommentaryItem(
    author="vishnuchitta",
    text="संस्तुत इति ॥ भावगम्भीरं सूचितार्थगहनम् देवराजेन केशवः ॥ ११ ॥",
    source="VCM",
    preceding_mula_slp1=norm_dev_to_slp1("संस्तुतो भगवानित्थं देवराजेन केशवः ॥ ११ ॥"),
    preceding_mula_4g=make_4grams(norm_dev_to_slp1("संस्तुतो भगवानित्थं देवराजेन केशवः ॥ ११ ॥")),
    trailing_nums=[11],
    pratika_slp1=extract_pratika_slp1("संस्तुत इति ॥"),
  )

  reconciled, rep = reconcile_commentary_sources(
    clusters, [p50, p57], [f_foreign, f50, f51, f57], author="vishnuchitta"
  )
  assert len(rep.repairs) == 2
  assert len(rep.gap_fills) == 1
  assert "दक्षादिपुरकुत्सान्तः" in reconciled[0][0].text
  assert "\\#" not in reconciled[0][0].text
  assert "सन्तप्तचित्तः" in reconciled[1][0].text
  assert "चेतःस्थितिः समाधिः" in reconciled[2][0].text
  all_text = " ".join(it.text for lst in reconciled.values() for it in lst)
  assert "भावगम्भीरं" not in all_text


def test_shifted_edition_aligns_via_pratika_when_ignoring_preceding_mula():
  host_md = """+++
title = "०१"
+++
<details open><summary>विश्वास-प्रस्तुतिः</summary>

पराशरं मुनिवरं कृतपौर्वाह्णिकक्रियम् ॥ १ ॥
</details>
<details><summary>मूलम्</summary>

पराशरं मुनिवरं कृतपौर्वाह्णिकक्रियम् ॥ १ ॥
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

त्वत्तो हि वेदाध्ययनम् अधीतम् अखिलं गुरो ॥ २ ॥
</details>
<details><summary>मूलम्</summary>

त्वत्तो हि वेदाध्ययनम् अधीतम् अखिलं गुरो ॥ २ ॥
</details>
"""
  _, _, clusters = parse_host_clusters(host_md)
  # Preceding mula is wrongly shifted (wrong verse text + wrong verse num),
  # but pratika + trailing_nums point to verses 1 & 2!
  wrong_mula = norm_dev_to_slp1("जितं ते पुण्डरीकाक्ष नमस् ते विश्व-भावन ॥ १ ॥")
  c1 = CommentaryItem(
    author="vishnuchitta",
    text="अथ पराशरः प्रश्नं निबध्नाति—पराशराम् इति श्लोकेन ॥ १ ॥",
    preceding_mula_slp1=wrong_mula,
    preceding_mula_4g=make_4grams(wrong_mula),
    trailing_nums=[1],
    pratika_slp1=extract_pratika_slp1("अथ पराशरः प्रश्नं निबध्नाति—पराशराम् इति श्लोकेन ॥ १ ॥"),
  )
  c2 = CommentaryItem(
    author="vishnuchitta",
    text="त्वत्तो हीति द्वयेन गुरुं स्तौति ॥ २ ॥",
    preceding_mula_slp1=wrong_mula,
    preceding_mula_4g=make_4grams(wrong_mula),
    trailing_nums=[2],
    pratika_slp1=extract_pratika_slp1("त्वत्तो हीति द्वयेन गुरुं स्तौति ॥ २ ॥"),
  )
  assign, scores = align_items_dp([c1, c2], clusters, ignore_preceding_mula=True)
  assert assign == [0, 1]
  assert all(sc >= 6.0 for sc in scores)


def test_end_to_end_vishnu_purana_chapter_merge_and_verify():
  gp_md = """+++
title = "०७"
+++
[सातवाँ अध्याय]

<details><summary>विषय</summary>

यमगीता
</details>

<details open><summary>मूलम् (वचनम्)</summary>

यम उवाच
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

न चलति निज-वर्ण-धर्मतो यः
सम-मतिर् आत्म-सुहृद् विपक्ष-पक्षे ॥ २० ॥
</details>

<details><summary>मूलम्</summary>

न चलति निजवर्णधर्मतो यः
सममतिरात्मसुहृद्विपक्षपक्षे ॥ २० ॥
</details>

<details><summary>अनुवाद (हिन्दी)</summary>

जो पुरुष अपने वर्ण-धर्मसे विचलित नहीं होता ॥ २० ॥
</details>

<details><summary>मूलम् (समाप्तिः)</summary>

इति श्रीविष्णुपुराणे तृतीयांशे सप्तमोऽध्यायः ॥ ७ ॥
</details>
"""
  svc_md = """+++
title = "०७ यमगीता"
+++

**न चलति निज-वर्ण-धर्मतो यः सम-मतिर् आत्म-सुहृद् विपक्ष-पक्षे ॥२०॥**

**श्रीधरः** — निज-वर्ण-धर्मतः स्व-धर्मात् न चलति ॥२०॥

इति श्रीधर-स्वामि-कृतायाम् आत्म-प्रकाशाभिधायां विष्णु-पुराण-टीकायां सप्तमोऽध्यायः ।
"""
  vcm_md = """+++
title = "07"
+++
<div id="pl-1" claऽऽ="panel">
न चलति निजवर्णधर्मतो यः सममतिरात्मसुहृद्विपक्षपक्षे ॥ २० ॥

न चलतीति ॥ स्ववर्णाश्रमधर्मात् न च्यवते ॥ २० ॥

इति श्रीविष्णुपुराणव्याख्याने विष्णुचित्तीये सप्तमोऽध्यायः ॥
</div>
"""
  vce_md = """+++
title = "07"
+++

## 20
Sri Vishnu Puraana, Amsha 3, Chapter 7, Shloka 20:
Na chalati nija varna dharmato yah sama matih aatma suhrut vipaksha pakshe ||
One who does not deviate from his varna dharma.
"""
  villi_md = """+++
title = "+विल्लिवलं-यतिः"
+++
इप्-पॊऴुदुम् यमन् तन् किङ्गरनुक्कु उपदेशम्।
"""

  merged, _ = merge_chapter_texts(
    3, 7, gp_md, svc_md, vcm_md, vce_md, villivalam_md=villi_md
  )
  ver = verify_merged_markdown(
    merged,
    orig_host_md=gp_md,
    expected_mula_summary="मूलम् (गोरक्षपुरम्)",
  )
  assert ver.ok, ver
  assert ver.top_level_census["सर्वा अवतारिकाः"] == 1
  assert ver.top_level_census["सर्वाष् टीकाः"] == 2  # verse 20 cluster + closing colophons
  assert ver.top_level_census["मूलम् (वचनम्)"] == 1
  assert ver.top_level_census["मूलम् (समाप्तिः)"] == 1
  assert "विल्लिवलं-यतिः - अवतारिका" in merged

  # Verify canonical inner order inside verse 20's सर्वाष् टीकाः with रामानुजीयाः & शाङ्करादि wrappers
  from doc_curation_projects.puraaNa.viShNu_puraaNam.sarva_prastuti import (
    group_vishnu_sampradaya_in_markdown,
  )

  top = parse_details(merged, recursive=False)
  st = [b for b in top if b.title.strip() == "सर्वाष् टीकाः"][0]
  inner = parse_details(st.body_raw, recursive=False)
  assert [b.title.strip() for b in inner] == [
    "अनुवाद (हिन्दी)",
    "मूलम् (गोरक्षपुरम्)",
    "रामानुजीयाः",
    "शाङ्करादि",
  ]
  by_name = {b.title.strip(): [c.title.strip() for c in parse_details(b.body_raw, recursive=False)] for b in inner}
  assert by_name["रामानुजीयाः"] == ["विष्णुचित्तः", "AN Narasimhan"]
  assert by_name["शाङ्करादि"] == ["श्रीधरः"]
  # Idempotency check
  assert group_vishnu_sampradaya_in_markdown(merged) == merged


def test_wrapped_host_parse_rename_and_insert():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    insert_commentaries_into_wrapped_host,
    parse_wrapped_host_clusters,
    rename_mulam_in_markdown,
  )

  host_md = """+++
title = "०१"
+++

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>भागसूचना</summary>

अध्याय-सारांशः
</details>
</details>

#### श्लोक-१

<details open><summary>मूलम् (वचनम्)</summary>

श्रीशुक उवाच
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

जन्माद्यस्य यतोऽन्वयादितरतश्चार्थेष्वभिज्ञः स्वराट् ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

जन्माद्यस्य यतोऽन्वयादितरतश्चार्थेष्वभिज्ञः स्वराट् ॥ १ ॥
</details>

<details><summary>मूलम् - कर्णावती</summary>

जन्माद्यस्य पाठभेदः ॥ १ ॥
</details>

<details><summary>अनुवाद (हिन्दी)</summary>

हिन्दी अनुवाद १।
</details>

<details><summary>अनुवाद (कन्नड)</summary>

कन्नड अनुवाद १।
</details>

<details><summary>वीरराघवः</summary>

वीरराघव-व्याख्या १।
</details>

<details><summary>विश्वास-टिप्पनी</summary>

सम्पादकीय-टिप्पनी।
</details>
</details>

#### श्लोक-२

<details open><summary>विश्वास-प्रस्तुतिः</summary>

धर्मः प्रोज्झितकैतवोऽत्र परमो निर्मत्सराणां सताम् ॥
</details>

<details><summary>मूलम्</summary>

धर्मः प्रोज्झितकैतवोऽत्र परमो निर्मत्सराणां सताम् ॥ २ ॥
</details>

<details><summary>अनुवाद (हिन्दी)</summary>

हिन्दी अनुवाद २।
</details>
"""
  fm, tokens, clusters = parse_wrapped_host_clusters(host_md)
  assert len(clusters) == 2
  assert clusters[0].verse_nums == [1]
  assert clusters[1].verse_nums == [2]

  merged = insert_commentaries_into_wrapped_host(
    fm,
    tokens,
    {
      0: [("श्रीधर-स्वामी (भावार्थ-दीपिका)", "**जन्माद्य्** इति श्रीधरः ॥१॥")],
      1: [("विश्वनाथ-चक्रवर्ती (सारार्थ-दर्शिनी)", "**धर्मः** इति विश्वनाथः ॥२॥")],
    },
    rename_mula_to="मूलम् (गोरक्षपुरम्)",
    chapter_top_blocks=[("विषयः", "नैमिष-क्षेत्रे शौनकादि-प्रश्नः ।")],
  )
  ver = verify_merged_markdown(
    merged,
    orig_host_md=host_md,
    expected_mula_summary="मूलम् (गोरक्षपुरम्)",
  )
  assert ver.ok, ver
  assert ver.all_level_census["मूलम्"] == 0
  assert ver.all_level_census["मूलम् (गोरक्षपुरम्)"] == 2
  assert ver.all_level_census["मूलम् (वचनम्)"] == 1
  assert ver.all_level_census["मूलम् - कर्णावती"] == 1
  assert ver.top_level_census["सर्वाष् टीकाः"] == 3  # top + v1 + newly-wrapped v2!

  # Verify inner order on v1: newly inserted श्रीधर precedes विश्वास-टिप्पनी and follows वीरराघवः
  top_sts = [b for b in parse_details(merged, recursive=False) if b.title.strip() == "सर्वाष् टीकाः"]
  assert [b.title.strip() for b in parse_details(top_sts[0].body_raw, recursive=False)] == [
    "भागसूचना",
    "विषयः",
  ]
  assert [b.title.strip() for b in parse_details(top_sts[1].body_raw, recursive=False)] == [
    "मूलम् (गोरक्षपुरम्)",
    "मूलम् - कर्णावती",
    "अनुवाद (हिन्दी)",
    "अनुवाद (कन्नड)",
    "वीरराघवः",
    "श्रीधर-स्वामी (भावार्थ-दीपिका)",
    "विश्वास-टिप्पनी",
  ]
  assert [b.title.strip() for b in parse_details(top_sts[2].body_raw, recursive=False)] == [
    "मूलम् (गोरक्षपुरम्)",
    "अनुवाद (हिन्दी)",
    "विश्वनाथ-चक्रवर्ती (सारार्थ-दर्शिनी)",
  ]

  # Standalone rename_mulam_in_markdown preserves non-exact मूलम् titles
  renamed_only = rename_mulam_in_markdown(host_md)
  assert "<summary>मूलम्</summary>" not in renamed_only
  assert "<summary>मूलम् (वचनम्)</summary>" in renamed_only
  assert "<summary>मूलम् - कर्णावती</summary>" in renamed_only


def test_parse_verse_delimited_multi_commentator():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    parse_verse_delimited_multi_commentator,
  )

  sample = """+++
title = "२४"
+++

<details><summary>विषयः</summary>

कपिलावतारः ।
</details>

**॥ ३.२४.१ ॥**

**मैत्रेय उवाच---**

**निर्वेद-वादिनीम् एवं**[^१] **मनोर् दुहितरं मुनिः ।**

[^१]: पाठभेदः।

**श्रीधर-स्वामी (भावार्थ-दीपिका) : निर्वेद-वादिनीम्** इति श्रीधरः[^२] ॥१॥

[^२]: श्रीधर-टिप्पनी।

**जीव-गोस्वामी (क्रम-सन्दर्भः) : _न व्याख्यातम्।_**

—————————————————

**मध्वः- **कथञ्चिन् नेक्षते पृथक् ॥१॥

**श्रीधर-स्वामी (भावार्थ-दीपिका)**, **विश्वनाथ-चक्रवर्ती (सारार्थ-दर्शिणी) :** समान-व्याख्या[^३] ॥१॥

**(३.२५)**

**अथ पञ्चविंशोऽध्यायः**

**देवहूतिकपिलसंवादः ।**

॥ ३.२५.१ ॥**

**शौनक उवाच---**

कपिलस् तत्त्व-सङ्ख्याता भगवाञ् जगदीश्वरः ॥

**मध्वः**[^४]**:** कपिल-व्याख्या ॥१॥

[^३]: बाह्य-टिप्पनी।

[^४]: मध्व-शीर्षक-टिप्पनी।
"""
  known = ("श्रीधर", "जीव", "मध्व", "विश्वनाथ")
  res = parse_verse_delimited_multi_commentator(
    sample,
    is_known_header=lambda h: any(k in h for k in known),
    normalize_header=lambda h: h.strip(),
  )
  assert res.unhandled_lines == []
  assert res.stub_count == 1
  assert sorted(res.verses_by_chapter.keys()) == [(3, 24), (3, 25)]
  assert res.chapter_subjects[(3, 24)] == ["कपिलावतारः ।"]
  assert res.chapter_subjects[(3, 25)] == ["देवहूतिकपिलसंवादः ।"]

  v24 = res.verses_by_chapter[(3, 24)][0]
  assert v24.verse_nums == [1]
  assert "१" in v24.mula_footnotes
  assert len(v24.commentaries) == 3
  assert v24.commentaries[0].text.startswith("**निर्वेद-वादिनीम्** इति श्रीधरः[^२]")
  assert "[^२]: श्रीधर-टिप्पनी।" in v24.commentaries[0].text
  assert v24.commentaries[1].author == "मध्वः"
  assert v24.commentaries[2].author == "श्रीधर-स्वामी (भावार्थ-दीपिका), विश्वनाथ-चक्रवर्ती (सारार्थ-दर्शिणी)"
  # Cross-block footnote [^३] was resolved and inlined into commentary 2!
  assert "[^३]: बाह्य-टिप्पनी।" in v24.commentaries[2].text

  v25 = res.verses_by_chapter[(3, 25)][0]
  assert v25.verse_nums == [1]
  assert len(v25.commentaries) == 1
  assert "[^४]: मध्व-शीर्षक-टिप्पनी।" in v25.commentaries[0].text
  # Transition lines were peeled off v24's last commentary!
  assert "(३.२५)" not in v24.commentaries[2].text
  assert "पञ्चविंशोऽध्यायः" not in v24.commentaries[2].text

  # Regression: bare cross-reference without dandas (e.g. `१.२.२८१\]`) must NOT match as verse marker
  from doc_curation.md.content_processor.commentary.sarva_merger import parse_verse_marker_line

  assert parse_verse_marker_line(r"१.२.२८१\]") is None
  assert parse_verse_marker_line("**॥ ७.५.३१ ]।**") == (7, 5, [31], [])


def test_sampradaya_subgroup_wrapping_idempotent_and_bbt_parser():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    insert_commentaries_into_wrapped_host,
    parse_bbt_verse_markdown,
    parse_wrapped_host_clusters,
  )

  host_md = """+++
title = "०३"
+++

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>भागसूचना</summary>

अवताराः
</details>
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

एते चांशकलाः पुंसः कृष्णस्तु भगवान् स्वयम् ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>Subba Rau</summary>

English translation.
</details>

<details><summary>मूलम् (गोरक्षपुरम्)</summary>

एते चांशकलाः पुंसः कृष्णस्तु भगवान् स्वयम् ॥ २८ ॥
</details>

<details><summary>वीरराघवः</summary>

वीरराघव-व्याख्या।
</details>

<details><summary>श्रीसुदर्शनसूरिः</summary>

सुदर्शन-व्याख्या।
</details>

<details><summary>श्रीधर-स्वामी (भावार्थ-दीपिका)</summary>

श्रीधर-व्याख्या।
</details>

<details><summary>जीव-गोस्वामी (क्रम-सन्दर्भः)</summary>

जीव-व्याख्या।
</details>

<details><summary>वल्लभाचार्यः (सुबोधिनी)</summary>

वल्लभ-व्याख्या।
</details>

<details><summary>गङ्गासहायः (अन्वितार्थ-प्रकाशिका)</summary>

गङ्गासहाय-व्याख्या।
</details>

<details><summary>विश्वास-टिप्पनी</summary>

सम्पादकीयम्।
</details>
</details>
"""

  bbt_md = """+++
title = "03 Kṛṣṇa Is the Source"
+++
CHAPTER THREE

This chapter describes the incarnations.

## Invocation

### Devanagari

ॐ नमो भगवते वासुदेवाय ।

### Synonyms

*om* — O Lord.

### Translation

**O my Lord.**

## Text 28

### Devanagari

एते चांशकलाः पुंसः कृष्णस्तु भगवान् स्वयम् ॥ २८ ॥

### Verse text

*ete cāṁśa-kalāḥ puṁsaḥ kṛṣṇas tu bhagavān svayam*

### Synonyms

*ete* — all these; *kṛṣṇaḥ* — Lord Kṛṣṇa.

### Translation

**All of the above-mentioned incarnations are either plenary portions, but Lord Śrī Kṛṣṇa is the original Personality of Godhead.**

### Purport

Śrīla Jīva Gosvāmī explains this verse.
"""
  top_blks, bbt_entries = parse_bbt_verse_markdown(bbt_md)
  assert [t for t, _ in top_blks] == [
    "अभय-चरणः - Chapter Summary",
    "अभय-चरणः - Invocation (Synonyms)",
    "अभय-चरणः - Invocation (Translation)",
  ]
  assert len(bbt_entries) == 1
  assert bbt_entries[0].verse_nums == [28]
  assert [t for t, _ in bbt_entries[0].blocks] == [
    "अभय-चरणः - Synonyms",
    "अभय-चरणः - Translation",
    "अभय-चरणः - Purport",
  ]

  def classify(t: str):
    if "वीरराघव" in t or "श्रीसुदर्शनसूरि" in t:
      return "रामानुजीयाः"
    if "जीव-गोस्वामी" in t or "अभय-चरणः" in t:
      return "गौडीय-टीकाः"
    if "वल्लभाचार्य" in t:
      return "वाल्लभ-टीकाः"
    return None

  group_order = ("रामानुजीयाः", "गौडीय-टीकाः", "वाल्लभ-टीकाः")

  fm, tokens, clusters = parse_wrapped_host_clusters(host_md)
  merged = insert_commentaries_into_wrapped_host(
    fm,
    tokens,
    {0: bbt_entries[0].blocks},
    rename_mula_to="मूलम् (गोरक्षपुरम्)",
    chapter_top_blocks=top_blks,
    subgroup_classifier=classify,
    subgroup_order=group_order,
  )
  # Check idempotency: running grouping a second time produces byte-identical output!
  fm2, tokens2, _ = parse_wrapped_host_clusters(merged)
  merged2 = insert_commentaries_into_wrapped_host(
    fm2,
    tokens2,
    {},
    rename_mula_to="मूलम् (गोरक्षपुरम्)",
    subgroup_classifier=classify,
    subgroup_order=group_order,
  )
  assert merged2 == merged

  # Check structure of verse cluster's सर्वाष् टीकाः
  top_sts = [b for b in parse_details(merged, recursive=False) if b.title.strip() == "सर्वाष् टीकाः"]
  assert len(top_sts) == 2
  # Chapter-top सर्वाष् टीकाः puts अभय-चरणः summary + invocation under गौडीय-टीकाः
  assert [b.title.strip() for b in parse_details(top_sts[0].body_raw, recursive=False)] == [
    "भागसूचना",
    "गौडीय-टीकाः",
  ]
  # Verse cluster सर्वाष् टीकाः keeps non-grouped blocks in order, then 3 sampradaya wrappers, then विश्वास-टिप्पनी
  v_children = parse_details(top_sts[1].body_raw, recursive=False)
  assert [b.title.strip() for b in v_children] == [
    "Subba Rau",
    "मूलम् (गोरक्षपुरम्)",
    "श्रीधर-स्वामी (भावार्थ-दीपिका)",
    "गङ्गासहायः (अन्वितार्थ-प्रकाशिका)",
    "रामानुजीयाः",
    "गौडीय-टीकाः",
    "वाल्लभ-टीकाः",
    "विश्वास-टिप्पनी",
  ]
  by_name = {b.title.strip(): [c.title.strip() for c in parse_details(b.body_raw, recursive=False)] for b in v_children}
  assert by_name["रामानुजीयाः"] == ["वीरराघवः", "श्रीसुदर्शनसूरिः"]
  assert by_name["गौडीय-टीकाः"] == [
    "जीव-गोस्वामी (क्रम-सन्दर्भः)",
    "अभय-चरणः - Synonyms",
    "अभय-चरणः - Translation",
    "अभय-चरणः - Purport",
  ]
  assert by_name["वाल्लभ-टीकाः"] == ["वल्लभाचार्यः (सुबोधिनी)"]


def test_clean_lecture_pdf_artifacts_and_recursive_transform():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    clean_lecture_pdf_artifacts,
    transform_details_bodies_recursive,
  )

  raw = """***

Sri Vishnu Puraana, Amsha 3, Chapter 1, Shloka 23:  **www.sadagopan.org  [[5]] of 219

Sri Vishnu Puraana, Amsha 3

Soota aadeh tu*** [[16]] ***vilomajasya api puraana vachanam.

Our thanks to *Sri Raman*, who have  [[193]] of 194

Sri Vishnu Puraanam – Amsha 6 all been taking care of organizing these lectures.

www.sadagopan.orgSri Vishnu Puraana, Amsha 4 getting a son, he got a daughter.

We also thank *Sri Sadagopan Swamy* for hosting on *sadagopan.org*.

**॥

इति

श्री

विष्णु

पुराणे

पञ्चमे

अंशे

अष्टत्त्रंशो

अध्यायः

॥
 *

*Sri Krishnaarpanamastu* \\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_\\_

[[249]] of 249

www.sadagopan.org

i **www.sadagopan.org** Sincere thanks to: SrI Nrsimha Seva Rasikan, Oppiliappan Koil SrI V.Sadagopan SvAmi for hosting this title in his website, sadagopan.org Cover Picture: Sri Oppiliappan Swamy Released on: 27th September 2020 ii **www.sadagopan.org**

iii **www.sadagopan.org** **Sri Vishnu Puraana** Classes conducted online by **Sri A Narasimhan** Notes prepared by Dr Amarnath Organized by Sri Tirunarayana Trust **\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*** Villa 16, Brigade PalmGrove, Mysuru. Trust Website: www.tirunarayana.in**Sri Vishnu Purana Class Notes:**https://groups.google.com/forum/\\

\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*\\*
**Classes Started on : 15 August 2018**
"""
  cleaned = clean_lecture_pdf_artifacts(raw)
  assert "www.sadagopan.org" not in cleaned
  assert "[[" not in cleaned
  assert "of 219" not in cleaned
  assert "Sri Vishnu Puraana, Amsha 3\n" not in cleaned
  assert "Sri Vishnu Puraanam – Amsha 6" not in cleaned
  assert "Sri Vishnu Puraana, Amsha 4" not in cleaned
  assert "Sincere thanks" not in cleaned
  assert "Brigade PalmGrove" not in cleaned
  assert "Classes Started on" not in cleaned
  assert "\\_\\_\\_" not in cleaned
  assert "\\*\\*\\*\\*" not in cleaned
  # Genuine shloka citation, spoken thanks, healed sentences, and rejoined colophon are preserved!
  assert "***Sri Vishnu Puraana, Amsha 3, Chapter 1, Shloka 23:" in cleaned
  assert "Soota aadeh tu vilomajasya api puraana vachanam." in cleaned
  assert "who have all been taking care of organizing these lectures." in cleaned
  assert "We also thank *Sri Sadagopan Swamy* for hosting on *sadagopan.org*." in cleaned
  assert "**॥ इति श्री विष्णु पुराणे पञ्चमे अंशे अष्टत्त्रंशो अध्यायः ॥**" in cleaned

  # Recursive transform updates ONLY matching details blocks and preserves all others byte-for-byte
  md = """+++
title = "०१"
+++

<details open><summary>विश्वास-प्रस्तुतिः</summary>

पराशरं मुनिवरम् ॥ १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>विष्णुचित्तः</summary>

विष्णुचित्त-व्याख्या [[1]] अपरिवर्तिता।
</details>

<details><summary>AN Narasimhan</summary>

www.sadagopan.org [[12]] of 200
Sri Vishnu Puraana, Amsha 3
Clean prose here.
</details>
</details>
"""
  out = transform_details_bodies_recursive(
    md,
    lambda t: "AN Narasimhan" in t,
    lambda _t, b: clean_lecture_pdf_artifacts(b),
  )
  # Non-matching block untouched byte-for-byte (including [[1]]!)
  assert "विष्णुचित्त-व्याख्या [[1]] अपरिवर्तिता।" in out
  assert "www.sadagopan.org" not in out
  assert "[[12]]" not in out
  assert "Clean prose here." in out


def test_madhva_parser_sparse_align_wrapper_ordering_and_heading_strip():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    CommentaryItem,
    align_items_sparse_dp,
    insert_commentaries_into_wrapped_host,
    make_4grams,
    norm_dev_to_slp1,
    parse_details_mula_multi_commentator,
    parse_wrapped_host_clusters,
  )
  from doc_curation_projects.puraaNa.bhaagavatam.sarva_prastuti import (
    BHAGAVATAM_RENAME_MAP,
    SAMPRADAYA_GROUP_ORDER,
    classify_bhagavatam_sampradaya,
    is_bhagavatam_mula_title,
    is_bhagavatam_pre_mula_title,
    is_madhva_author_intro_line,
    match_madhva_header,
    postprocess_madhva_body,
  )

  madhva_md = """+++
title = "०१"
+++
## ॐ नमो भगवते वासुदेवाय

**श्रीभगवानुवाच—**

**जन्माद्यस्य यतोऽन्वयादितरतश्चार्थेष्वभिज्ञः स्वराट् ॥ १ ॥**

**श्रीमदानन्दतीर्थभगवत्पादाचार्यविरचितः**

## **श्रीमद्भागवततात्पर्यनिर्णयः**

**जन्माद्यस्येत्यादि । तं परं धीमहि ।**

**श्रीमद्विजयध्वजतीर्थविरचिता**

### **पदरत्नावली**

ॐ यतो जन्माद्यस्य ॥ १ ॥

<details open><summary>मूलम्</summary>

धर्मः प्रोज्झितकैतवोऽत्र परमो निर्मत्सराणां सताम् ॥ २ ॥
</details>

## **तात्पर्यम्**

**अधिकारिविषयफलान्युच्यन्ते धर्म इति ।**

पदरत्नावली—धर्मः प्रोज्झितकैतवः ॥ २ ॥

### **दुर्घटभावदीपिका**

### सुरा इत्यस्य भूसुरा इत्यर्थः ॥ २ ॥
"""
  vgs, un = parse_details_mula_multi_commentator(
    madhva_md,
    match_header=match_madhva_header,
    is_author_intro_line=is_madhva_author_intro_line,
    postprocess_body=postprocess_madhva_body,
    source_file="01/01.md",
  )
  assert un == []
  assert len(vgs) == 2
  assert vgs[0].verse_nums == [1]
  assert [a for a, _ in vgs[0].commentaries] == [
    "मध्वाचार्यः (भागवत-तात्पर्यम्)",
    "विजयध्वजः (पद-रत्नावली)",
  ]
  # All-bold तात्पर्यम् unbolded and author-intro line peeled off previous commentary!
  assert vgs[0].commentaries[0][1] == "जन्माद्यस्येत्यादि । तं परं धीमहि ।"
  assert "श्रीमद्विजयध्वजतीर्थविरचिता" not in vgs[0].commentaries[0][1]
  assert [a for a, _ in vgs[1].commentaries] == [
    "मध्वाचार्यः (भागवत-तात्पर्यम्)",
    "विजयध्वजः (पद-रत्नावली)",
    "सत्याभिनवतीर्थः (दुर्घट-भाव-दीपिका)",
  ]
  # Stray ### stripped on body paragraph
  assert vgs[1].commentaries[2][1] == "सुरा इत्यस्य भूसुरा इत्यर्थः ॥ २ ॥"

  host_md = """+++
title = "०१"
+++

## प्रस्तावः

#### श्लोक-१

<details open><summary>विश्वास-प्रस्तुतिः</summary>

जन्माद्यस्य यतोऽन्वयादितरतश्चार्थेष्वभिज्ञः स्वराट् ॥ १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>Subba Rau</summary>

Let us meditate on the Supreme Lord.
</details>

<details><summary>मूलम् (गोरक्षपुरम्)</summary>

जन्माद्यस्य यतोऽन्वयादितरतश्चार्थेष्वभिज्ञः स्वराट् ॥ १ ॥
</details>

<details><summary>मूलम् - कर्णावती</summary>

जन्माद्यस्य पाठभेदः ॥ १ ॥
</details>

<details><summary>अनुवाद (हिन्दी)</summary>

हिन्दी अनुवाद १।
</details>

<details><summary>अनुवाद (कन्नड)</summary>

कन्नड अनुवाद १।
</details>

<details><summary>श्रीधर-स्वामी (भावार्थ-दीपिका)</summary>

श्रीधर-व्याख्या १।
</details>

<details><summary>रामानुजीयाः</summary>

<details><summary>वीरराघवः</summary>

वीरराघव-व्याख्या १।
</details>
</details>

<details><summary>गौडीय-टीकाः</summary>

<details><summary>जीव-गोस्वामी (क्रम-सन्दर्भः)</summary>

जीव-व्याख्या १।
</details>
</details>

<details><summary>वाल्लभ-टीकाः</summary>

<details><summary>वल्लभाचार्यः (सुबोधिनी)</summary>

वल्लभ-व्याख्या १।
</details>
</details>

<details><summary>विश्वास-टिप्पनी</summary>

सम्पादकीयम्।
</details>
</details>

#### (गद्य - 2)

<details open><summary>विश्वास-प्रस्तुतिः</summary>

धर्मः प्रोज्झितकैतवोऽत्र परमो निर्मत्सराणां सताम् ॥ २ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम् (गोरक्षपुरम्)</summary>

धर्मः प्रोज्झितकैतवोऽत्र परमो निर्मत्सराणां सताम् ॥ २ ॥
</details>
</details>
"""
  fm, tokens, clusters = parse_wrapped_host_clusters(host_md)
  rep_items = [
    CommentaryItem(
      author="M",
      text=vg.commentaries[0][1],
      preceding_mula_raw=vg.mula_raw,
      preceding_mula_slp1=norm_dev_to_slp1(vg.mula_raw),
      preceding_mula_4g=make_4grams(norm_dev_to_slp1(vg.mula_raw)),
    )
    for vg in vgs
  ]
  assign, scores = align_items_sparse_dp(rep_items, clusters)
  assert assign == [0, 1]
  assert all(sc >= 3.5 for sc in scores)

  merged = insert_commentaries_into_wrapped_host(
    fm,
    tokens,
    {0: vgs[0].commentaries, 1: vgs[1].commentaries},
    rename_mula_to=None,
    rename_titles=BHAGAVATAM_RENAME_MAP,
    subgroup_classifier=classify_bhagavatam_sampradaya,
    subgroup_order=SAMPRADAYA_GROUP_ORDER,
    pre_leading_predicate=is_bhagavatam_pre_mula_title,
    leading_predicate=is_bhagavatam_mula_title,
    wrappers_after_leading=True,
    strip_shloka_headings=True,
  )
  # Shloka/gadya number headings stripped, genuine thematic heading kept!
  assert "#### श्लोक-१" not in merged
  assert "#### (गद्य - 2)" not in merged
  assert "## प्रस्तावः" in merged
  assert "मूलम् (गोरक्षपुरम्)" not in merged
  assert "अनुवाद (हिन्दी)" not in merged
  assert "अनुवाद (कन्नड)" not in merged

  # Check exact requested order inside verse 1's सर्वाष् टीकाः:
  # Subba Rau -> मूलम् -> मूलम् - कर्णावती -> रामानुजीयाः -> शाङ्करादि -> गौडीय-टीकाः -> माध्व-टीकाः -> वाल्लभ-टीकाः -> गोरक्षपुरानुवादः -> ungrouped -> विश्वास-टिप्पनी
  top_sts = [b for b in parse_details(merged, recursive=False) if b.title.strip() == "सर्वाष् टीकाः"]
  v1_children = parse_details(top_sts[0].body_raw, recursive=False)
  assert [b.title.strip() for b in v1_children] == [
    "Subba Rau",
    "मूलम्",
    "मूलम् - कर्णावती",
    "रामानुजीयाः",
    "शाङ्करादि",
    "गौडीय-टीकाः",
    "माध्व-टीकाः",
    "वाल्लभ-टीकाः",
    "गोरक्षपुरानुवादः",
    "विश्वास-टिप्पनी",
  ]
  by_name = {b.title.strip(): [c.title.strip() for c in parse_details(b.body_raw, recursive=False)] for b in v1_children}
  assert by_name["शाङ्करादि"] == ["श्रीधर-स्वामी (भावार्थ-दीपिका)"]
  assert by_name["माध्व-टीकाः"] == ["मध्वाचार्यः (भागवत-तात्पर्यम्)", "विजयध्वजः (पद-रत्नावली)"]
  assert by_name["गोरक्षपुरानुवादः"] == ["हिन्दी", "कन्नड"]

  # Idempotency check
  fm2, tokens2, _ = parse_wrapped_host_clusters(merged)
  merged2 = insert_commentaries_into_wrapped_host(
    fm2,
    tokens2,
    {},
    rename_mula_to=None,
    rename_titles=BHAGAVATAM_RENAME_MAP,
    subgroup_classifier=classify_bhagavatam_sampradaya,
    subgroup_order=SAMPRADAYA_GROUP_ORDER,
    pre_leading_predicate=is_bhagavatam_pre_mula_title,
    leading_predicate=is_bhagavatam_mula_title,
    wrappers_after_leading=True,
    strip_shloka_headings=True,
  )
  assert merged2 == merged


def test_parse_pothi_commentary_chapters_strips_mula_rejoins_and_inlines_footnotes():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    parse_pothi_commentary_chapters,
    parse_wrapped_host_clusters,
  )
  from doc_curation_projects.puraaNa.bhaagavatam.sarva_prastuti import (
    _GIRIDHARA_COLOPHON_RE,
    _GIRIDHARA_COMM_CUE_RE,
  )

  host_ch1 = """+++
title = "01"
+++
<details open><summary>विश्वास-प्रस्तुतिः</summary>

स्वधामानुगते कृष्णे यदुवंशविभूषणे कस्य वंशोऽभवत्पृथ्व्यामेतदाचक्ष्व मे मुने ॥ १ ॥
</details>
<details><summary>सर्वाष् टीकाः</summary>
<details><summary>मूलम्</summary>

स्वधामानुगते कृष्णे यदुवंशविभूषणे कस्य वंशोऽभवत्पृथ्व्यामेतदाचक्ष्व मे मुने ॥ १ ॥
</details>
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

योऽन्त्यः पुरञ्जयो नाम भाव्यो बार्हद्रथो नृपः तस्यामात्यस्तु शुनको हत्वा स्वामिनमात्मजम् ॥ २ ॥
</details>
<details><summary>सर्वाष् टीकाः</summary>
<details><summary>मूलम्</summary>

योऽन्त्यः पुरञ्जयो नाम भाव्यो बार्हद्रथो नृपः तस्यामात्यस्तु शुनको हत्वा स्वामिनमात्मजम् ॥ २ ॥
</details>
</details>
"""
  _, _, cl1 = parse_wrapped_host_clusters(host_ch1)

  pothi_md = """+++
title = "१२"
+++
[[Source: EB]]

<MISSING_FIG href="x.png"/>

श्रीकृष्णाय नमः॥ राजा पृच्छति—स्वधामानुगत इति। श्रीकृष्णे स्वधामानुगते सति कस्य वंशोऽभवत् एतन्मे आचक्ष्व कथय॥१॥ एव पृष्टः शुक आह—य इति। बार्हद्रथ-

**स्वधामानुगते कृष्णे यदुवंशविभूषणे॥ कस्य वंशोऽभवत्पृथ्व्यामेतदाचक्ष्व मे मुने॥१॥ योऽन्त्यः पुरञ्जयो नाम भाव्यो बार्हद्रथो नृपः॥ तस्यामात्यस्तु शुनको हत्वा स्वामिनमात्मजम्॥२॥**

——————————————————————

*बॉटम-मार्जिन-सुबोधिनी-पादटिप्पनी-अंशः।

वंशभवः[^1] पुरञ्जयः प्रोक्त इत्यर्थः॥२॥ इति श्रीवल्लभाचार्यवंश्यगोपालसूनुना॥ श्रीमन्मुकुन्दरायाणां पादसेवाधिकारिणा॥१॥ श्रीमद्गिरिधराख्येन भजनानन्दसिद्धये॥ श्रीमद्भागवतस्येयं टीका बालप्रबोधिनी॥२॥ रचिता द्वादशे तत्र प्रथमोऽध्यायः॥३॥

[^1]: "पाठे भविष्ये बार्हद्रथः।"
"""
  by_ch = parse_pothi_commentary_chapters(
    pothi_md,
    {1: cl1},
    (1,),
    author="गिरिधरः (बाल-प्रबोधिनी)",
    colophon_re=_GIRIDHARA_COLOPHON_RE,
    comm_cue_re=_GIRIDHARA_COMM_CUE_RE,
  )
  assert list(by_ch.keys()) == [1]
  items = by_ch[1]
  assert len(items) == 2
  assert items[0].trailing_nums == [1]
  assert items[1].trailing_nums == [2]
  # Hyphenated word across mūla box + HR bottom-margin extract rejoined cleanly!
  assert "बार्हद्रथवंशभवः[^1]" in items[1].text
  assert "बॉटम-मार्जिन-सुबोधिनी" not in items[1].text
  # Bold mūla box stripped!
  assert "तस्यामात्यस्तु शुनको हत्वा" not in items[0].text
  assert "तस्यामात्यस्तु शुनको हत्वा" not in items[1].text
  # Nearest footnote inlined near-use!
  assert '[^1]: "पाठे भविष्ये बार्हद्रथः।"' in items[1].text
  # Chapter colophon preserved on final verse!
  assert "बालप्रबोधिनी" in items[1].text


def test_host_cluster_ignores_multi_verse_dump_and_renders_standalone_chapter():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    DetailsMulaVerseGroup,
    HostCluster,
    has_balanced_details,
    render_standalone_commentary_chapter,
  )

  # HostCluster.compute_index ignores multi-verse dumps appended after _____
  cl = HostCluster(
    idx=0,
    vp_raw="",
    vp_body="स भवानरविन्दाक्षो दीनानामीशमानिनाम्॥",
    mula_body=(
      "स भवानरविन्दाक्षो दीनानामीशमानिनाम्॥ ३ ॥\n"
      "_________________\n"
      "(श्लोक-4)\nन ह्येकस्याद्वितीयस्य ब्रह्मणः परमात्मनः॥\n"
      "(श्लोक-5)\nन वै तेऽजित भक्तानां ममाहमिति माधव॥"
    ),
  )
  cl.compute_index()
  assert cl.verse_nums == [3]
  assert "brama" not in cl.mula_slp1
  assert "aravimdaks" in cl.mula_slp1

  # Standalone extra-recension chapter rendering
  vgs = [
    DetailsMulaVerseGroup(
      verse_nums=[1],
      mula_raw="**श्रीशुक उवाच–**\n**हत्वा नरकमत्युग्रं दानवं दानवान्तकः ।**\n**आरुह्य गरुडं देवः पारिजातम् उपाहरत् ॥ १ ॥**",
      commentaries=[
        ("सत्यधर्मतीर्थः (भागवत-टिप्पनी)", "नरकं हत्वेति ॥ १ ॥"),
        ("विजयध्वजः (पद-रत्नावली)", "पारिजातहरणं वक्ति ॥ १ ॥"),
      ],
    )
  ]
  md = render_standalone_commentary_chapter(
    "५९अ पारिजातहरणम् १ (माध्व-पाठः)",
    vgs,
    subgroup_title="माध्व-टीकाः",
    upstream_url="https://dvaitavedanta.in/example",
    chapter_label="[माध्व-पाठे पञ्चषष्ठोऽध्यायः]",
    author_order=("विजयध्वजः (पद-रत्नावली)", "सत्यधर्मतीर्थः (भागवत-टिप्पनी)"),
  )
  assert has_balanced_details(md)
  assert '<details open><summary>मूलम् (वचनम्)</summary>\n\nश्रीशुक उवाच\n</details>' in md
  assert '<details open><summary>विश्वास-प्रस्तुतिः</summary>' in md
  assert "**हत्वा" not in md
  assert "हत्वा नरकमत्युग्रं" in md
  # Canonical author ordering preserved inside माध्व-टीकाः
  assert md.index("विजयध्वजः (पद-रत्नावली)") < md.index("सत्यधर्मतीर्थः (भागवत-टिप्पनी)")


def test_parse_wrapped_host_preserves_vp_variants_avatarika_and_open_tippani():
  from doc_curation.md.content_processor.commentary.sarva_merger import (
    insert_commentaries_into_wrapped_host,
    parse_wrapped_host_clusters,
  )

  host_md = """+++
title = "०१"
+++

<details open><summary>विश्वास-प्रस्तुतिः</summary>

गद्यम् १ ।
</details>

<details open><summary>विश्वास-टिप्पनी</summary>

बाह्य-टिप्पनी ।
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

गद्यम् १ ।
</details>
</details>

<details><summary>सर्वा अवतारिकाः</summary>

<details><summary>अवतारिका</summary>

प्रस्तावः ।
</details>
</details>

<details open><summary>विश्वास-प्रस्तुतिः (सं॰प॰)</summary>

श्लोकः १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम् (सं॰प॰)</summary>

श्लोकः १ ॥
</details>
</details>

<details open><summary>विश्वास-टिप्पनी</summary>

पर-टिप्पनी ।
</details>

<details open><summary>विश्वास-प्रस्तुतिः (त॰प॰)</summary>

पाशुरम् १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम् (त॰प॰)</summary>

पाशुरम् १ ॥
</details>
</details>
"""
  fm, tokens, clusters = parse_wrapped_host_clusters(
    host_md,
    mula_titles=("मूलम्", "मूलम् (सं॰प॰)", "मूलम् (त॰प॰)"),
  )
  assert len(clusters) == 3
  merged = insert_commentaries_into_wrapped_host(
    fm,
    tokens,
    {
      0: [("टीका", "व्याख्या ०")],
      1: [("टीका", "व्याख्या १")],
      2: [("टीका", "व्याख्या २")],
    },
    rename_mula_to=None,
  )
  top_blks = parse_details(merged, recursive=False)
  assert [b.title.strip() for b in top_blks] == [
    "विश्वास-प्रस्तुतिः",
    "विश्वास-टिप्पनी",
    "सर्वाष् टीकाः",
    "सर्वा अवतारिकाः",
    "विश्वास-प्रस्तुतिः (सं॰प॰)",
    "सर्वाष् टीकाः",
    "विश्वास-टिप्पनी",
    "विश्वास-प्रस्तुतिः (त॰प॰)",
    "सर्वाष् टीकाः",
  ]
  assert "open" in top_blks[1].attrs.lower().split()
  assert "open" in top_blks[6].attrs.lower().split()
  sts = [b for b in top_blks if b.title.strip() == "सर्वाष् टीकाः"]
  assert len(sts) == 3
  assert "व्याख्या ०" in sts[0].body_raw
  assert "व्याख्या १" in sts[1].body_raw
  assert "व्याख्या २" in sts[2].body_raw





