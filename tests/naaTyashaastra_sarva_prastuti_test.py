"""Unit and synthetic end-to-end tests for Nāṭyaśāstra sarva-prastutiH pipeline."""

from __future__ import annotations

import re
from pathlib import Path

from doc_curation_projects.kaavya import naaTyashaastra_sarva_prastuti as nsp


def test_preclean_chapter_raw():
    raw = (
        '+++\ntitle = "Test"\n+++\n\n'
        '<pb n="200"/>\n'
        "मूलश्लोकः1।\n"
        "<details><summary>Notes</summary>\n\n"
        "(मू) 1 पाठभेदः।\n"
        '<pb n="201"/>\n\n'
        "अपरः श्लोकः॥\n"
        "</details>\n"
        "<!-- COMMENTARY page 201 !-->\n"
        "<i>टीका</i> <b>वाक्यम्</b> [^...]: रिक्तम्\n"
    )
    cleaned = nsp.preclean_chapter_raw(raw, "01_test.md")
    assert "*टीका* **वाक्यम्** ...: रिक्तम्" in cleaned
    # Case B: <pb n="201"/> trapped inside Notes + next page Mūlam moved cleanly outside </details>
    assert (
        '<details><summary>Notes</summary>\n\n(मू) 1 पाठभेदः।\n</details>\n\n<pb n="201"/>'
        in cleaned
    )
    assert "अपरः श्लोकः॥" in cleaned
    assert "<details><summary>Abh</summary>" in cleaned

    # Apparatus comment conversion
    raw_app = (
        '<pb n="100"/>\n'
        "श्लोकः।\n"
        "<!-- APPARATUS page 100 !-->\n"
        "(मू) 1 क-पाठः।\n"
    )
    assert "<details><summary>Notes</summary>\n\n(मू) 1 क-पाठः।\n</details>" in nsp.preclean_chapter_raw(
        raw_app, "01_test.md"
    )

    # Case A: Abh ending immediately after <pb n="201"/>
    raw_case_a = (
        '<pb n="200"/>\n'
        "<details><summary>Abh</summary>\n\n"
        "अभिनववाक्यम्।\n"
        '<pb n="201"/>\n'
        "</details>\n"
    )
    cleaned_a = nsp.preclean_chapter_raw(raw_case_a, "33_test.md")
    assert '</details>\n\n<pb n="201"/>' in cleaned_a

    # Chapter 29 bhinna-patha-krama unwrapping + unwrapped page wrapping
    raw_29 = (
        '<pb n="126"/>\n'
        "एकोनत्रिंशोऽध्यायः ।\n\n"
        "भिन्नपाठक्रमः\n\n"
        "<details><summary>Abh</summary>\n\nअतिरिक्तमूलम्॥\n</details>\n"
    )
    cleaned_29 = nsp.preclean_chapter_raw(raw_29, "29_tatAtodyavidhAnam.md")
    assert "<summary>Abh</summary>" not in cleaned_29
    assert "अतिरिक्तमूलम्॥" in cleaned_29

    raw_01_unwrapped = '<pb n="036"/>\n\nकेवलटीकापाठः।\n'
    cleaned_01 = nsp.preclean_chapter_raw(raw_01_unwrapped, "01_nATyotpattiH.md")
    assert "<details><summary>Abh</summary>\n\nकेवलटीकापाठः।\n</details>" in cleaned_01

    assert nsp.preclean_chapter_raw("[^59]: पाठः", "22_sAmAnyAbhinayaH.md") == "59: पाठः"
    assert nsp.preclean_chapter_raw("[^59]: पाठः", "22_vaishikaH.md") == "59: पाठः"


def test_strip_fn_with_map_preserves_leading_and_double_danda():
    raw = "[^p001_m_1]ब्रह्मणा यदभिहितं तच्छृणुध्वम् ।।"
    clean, c2s, c2e = nsp._strip_fn_with_map(raw)
    assert clean == "ब्रह्मणा यदभिहितं तच्छृणुध्वम् ॥"
    assert raw[c2s[0] : c2e[-1]] == "ब्रह्मणा यदभिहितं तच्छृणुध्वम् ।।"
    # Leading footnote belongs strictly before c2s[0]
    assert raw[: c2s[0]] == "[^p001_m_1]"


def test_resolve_raw_chapter_footnotes():
    raw = (
        '+++\ntitle = "Ch"\n+++\n\n'
        '<pb n="012"/>\n\n'
        "प्रणम्य1 शिरसा देवं वाक्2 च योजयेत्3 ॥\n\n"
        "<details><summary>Abh</summary>\n\n"
        "अत्र1 व्याख्यानं2 दृश्यते।\n"
        "</details>\n\n"
        "<details><summary>Notes</summary>\n\n"
        "(मू) 1. नत्वा क।\n"
        "2. **वाग्** इति ख। 3.वाच्यम् ग।\n"
        "(व्या) 1N: अत्रेति क।\n"
        "2. स्फुटं ग।\n"
        "</details>\n"
    )
    res = nsp.resolve_raw_chapter_footnotes(raw)
    mula_txt = res.mula_pages[0][1]
    abh_txt = res.abh_pages[0][1]
    assert "[^p012_m_1]" in mula_txt
    assert "[^p012_m_2]" in mula_txt
    assert "[^p012_m_3]" in mula_txt
    assert res.mula_defs["p012_m_1"] == "नत्वा क।"
    assert "**वाग्** इति ख।" in res.mula_defs["p012_m_2"]
    assert res.mula_defs["p012_m_3"].endswith("वाच्यम् ग।")
    # Abh lane resolved 1N: and 2 separately
    assert "[^p012_a_1]" in abh_txt
    assert "[^p012_a_2]" in abh_txt
    assert "अत्रेति क" in res.abh_defs["p012_a_1"]
    assert "स्फुटं ग" in res.abh_defs["p012_a_2"]
    assert all(k not in res.abh_defs for k in res.mula_defs)


def test_align_refs_ocr_confusable_recovery():
    # Inline '1' OCR-garbled as '4' alongside exact '2', and '*' OCR-garbled as '+'
    defs = [("1", "नत्वा क।"), ("2", "देवं ख।")]
    r2d, refs, unm = nsp.align_refs_to_defs("शिरसा4 देवं2 ॥", defs)
    assert unm == []
    assert [refs[r][2] for r in sorted(r2d)] == ["4", "2"]

    defs_sym = [("*", "क-पाठः।"), ("2", "ख-पाठः।")]
    r2d_s, refs_s, unm_s = nsp.align_refs_to_defs("शिरसा+ देवं2 ॥", defs_sym)
    assert unm_s == []
    assert [refs_s[r][2] for r in sorted(r2d_s)] == ["+", "2"]


def test_resolve_leading_footnote_and_unmatched_notes():
    raw = (
        '+++\ntitle = "Ch"\n+++\n\n'
        '<pb n="005"/>\n\n'
        "1आदौ श्लोकः प्रयुज्यते ॥ १ ॥\n\n"
        "<details><summary>Notes</summary>\n\n"
        "(मू) 1. क-पुस्तके अधिकः पाठः।\n"
        "9. असंबद्ध-टिप्पणी।\n"
        "</details>\n"
    )
    res = nsp.resolve_raw_chapter_footnotes(raw)
    assert res.mula_pages[0][1].startswith("[^p005_m_1]आदौ")
    assert ("005", "9", "असंबद्ध-टिप्पणी।") in res.mula_unmatched


def test_parse_mg_file_and_chapter_mapping(tmp_path: Path):
    mg_dir = tmp_path / "mg"
    mg_dir.mkdir()

    # MG 19 style scoped duplicate keys + [^mg1] + multi-line *Tr*. continuation
    (mg_dir / "19.md").write_text(
        '+++\ntitle = "19"\n+++\n\n'
        "1\\. First verse[^mg1]: gloss here.\n\n"
        "*Tr*. Extra gloss paragraph.\n\n"
        "[^1]: First note body.\n\n"
        "2\\. Second verse[^8].\n\n"
        "[^8]: Earlier note eight.\n\n"
        "3-4\\. Paired verses[^8].\n\n"
        "[^8]: Later note eight.\n",
        encoding="utf-8",
    )
    items19 = nsp.parse_mg_file("19", mg_dir=mg_dir)
    assert len(items19) == 3
    assert items19[0].v_start == 1 and items19[0].v_end == 1
    assert "Extra gloss paragraph" in items19[0].text
    assert items19[0].fn_defs == {"mg19_1_1": "First note body."}
    assert items19[1].fn_defs == {"mg19_8_2": "Earlier note eight."}
    assert items19[2].v_start == 3 and items19[2].v_end == 4
    assert items19[2].fn_defs == {"mg19_8_3": "Later note eight."}

    # Test chapter slicing/remapping rules: 32/33 split at 493/494, 26 from 35[22..56], 35 excluding 22..56
    (mg_dir / "32.md").write_text(
        "493\\. Dhruva part A.\n\n494\\. Musicians part B.\n", encoding="utf-8"
    )
    (mg_dir / "35.md").write_text(
        "21\\. Before slice.\n\n22\\. In Ch 26 start.\n\n56\\. In Ch 26 end.\n\n57\\. After slice.\n",
        encoding="utf-8",
    )
    (mg_dir / "36.md").write_text(
        "51\\. Ch 36 end.\n\n52\\. Ch 37 start.\n", encoding="utf-8"
    )
    (mg_dir / "17.md").write_text(
        "10\\. Ten.\n\n42\\. Forty-two.\n\n43\\. Forty-three.\n", encoding="utf-8"
    )

    m32, mode32 = nsp.get_mg_items_for_chapter("32_dhruvAdhyAyaH.md", mg_dir=mg_dir)
    assert mode32 == "normal" and [x.v_start for x in m32] == [493]
    m33, _ = nsp.get_mg_items_for_chapter("33_guNavivekAdhyAyaH.md", mg_dir=mg_dir)
    assert [x.v_start for x in m33] == [1]
    m26, _ = nsp.get_mg_items_for_chapter("26_chitrAbhinayaH.md", mg_dir=mg_dir)
    assert [x.v_start for x in m26] == [1, 35]
    m35, _ = nsp.get_mg_items_for_chapter("35_bhUmikAvikalpaH.md", mg_dir=mg_dir)
    assert [x.v_start for x in m35] == [21, 22]
    m36, _ = nsp.get_mg_items_for_chapter("36_nATyAvatAraH.md", mg_dir=mg_dir)
    assert [x.v_start for x in m36] == [51]
    m37, _ = nsp.get_mg_items_for_chapter("37_guhyatattvakathanam.md", mg_dir=mg_dir)
    assert [x.v_start for x in m37] == [1]
    m16_1, mode16_1 = nsp.get_mg_items_for_chapter("16_1_anubandhaH.md", mg_dir=mg_dir)
    assert mode16_1 == "normal" and [x.v_start for x in m16_1] == [10, 42]
    _, mode16_0 = nsp.get_mg_items_for_chapter("16_0_vRttalakShaNam.md", mg_dir=mg_dir)
    assert mode16_0 == "ch16_0"


def test_safe_split_abh_segments_bounds_unclosed_quote():
    text = (
        '"अत्रोच्यते प्रथमवाक्यं असमाप्तोद्धरणं वर्तते।\n\n'
        "द्वितीयवाक्यं समाप्तम्।\n\n"
        "तृतीयवाक्यं न बध्यते।"
    )
    segs = nsp._safe_split_abh_segments(text)
    assert len(segs) >= 2
    assert "तृतीयवाक्यं न बध्यते।" in segs[-1]


def test_end_to_end_process_chapter(tmp_path: Path):
    mg_dir = tmp_path / "mg"
    mg_dir.mkdir()
    (mg_dir / "01.md").write_text(
        '+++\ntitle = "01"\n+++\n\n'
        "1\\. With bowed head[^1] I declare the Nāṭyaveda.\n\n"
        "[^1]: Reference to Brahmā.\n",
        encoding="utf-8",
    )

    ch_path = tmp_path / "01_test.md"
    ch_path.write_text(
        '+++\ntitle = "01 प्रथमोऽध्यायः"\n+++\n\n'
        "## प्रथमोऽध्यायः ।\n\n"
        '<pb n="001"/>\n\n'
        "1प्रणम्य शिरसा देवौ2 पितामहमहेश्वरौ ।  \n"
        "नाट्यशास्त्रं प्रवक्ष्यामि ब्रह्मणा यदुदाहृतम् ॥ १ ॥\n\n"
        "<details><summary>Abh</summary>\n\n"
        "श्रीमहामाहेश्वराचार्यवर्य-अभिनवगुप्तपादाचार्यविरचिता अभिनवभारती ।\n\n"
        "**प्रणम्य शिरसा देवौ** इत्यादौ व्याख्यानं1 क्रियते ।\n"
        "</details>\n\n"
        "<details><summary>Notes</summary>\n\n"
        "(मू) 1. नमो नमः क।\n"
        "2. देवं ख।\n"
        "9. अप्रयुक्तः पाठः।\n"
        "(व्या) 1. स्पष्टं ग।\n"
        "</details>\n\n"
        '<pb n="002"/>\n\n'
        "<details><summary>Abh</summary>\n\n"
        "तत्र पितामहमहेश्वरयोर्नाट्यवेद-प्रवर्तकत्वं बोध्यम् ।\n"
        "</details>\n",
        encoding="utf-8",
    )

    out = nsp.process_chapter(
        ch_path, mg_dir=mg_dir, use_local_hyphenator=False
    )

    # Frontmatter and top heading preserved
    assert 'title = "01 प्रथमोऽध्यायः"' in out
    assert "## प्रथमोऽध्यायः ।" in out

    # Leading avatārikā wrapped cleanly
    assert "<details><summary>सर्वा अवतारिकाः</summary>" in out
    assert "अभिनवभारती" in out

    # Cluster wrapper + VP + सर्वाष् टीकाः + 3 child blocks
    assert re.search(
        r"<details open><summary>विश्वास-प्रस्तुतिः - १ [^<]+</summary>", out
    )
    assert "<details><summary>सर्वाष् टीकाः</summary>" in out
    assert "<details><summary>Manomohan Ghosh</summary>" in out
    assert "<details><summary>मूलम्</summary>" in out
    assert "<details><summary>अभिनवगुप्तः</summary>" in out

    # No footnote refs inside विश्वास-प्रस्तुतिः block
    vp_m = re.search(
        r"<details open><summary>विश्वास-प्रस्तुतिः - १ [^<]+</summary>([\s\S]*?)<details><summary>सर्वाष् टीकाः</summary>",
        out,
    )
    assert vp_m and not re.search(r"\[\^[^\]]+\]", vp_m.group(1))

    # Mula, Abh, and MG each own their resolved local footnote definitions + unmatched blockquote
    assert "[^p001_m_1]: नमो नमः क।" in out
    assert "[^p001_m_2]: देवं ख।" in out
    assert "> **पाठान्तरम् (पु. 001, 9)**: अप्रयुक्तः पाठः।" in out
    assert "[^p001_a_1]: स्पष्टं ग।" in out
    assert "[^mg01_1_1]: Reference to Brahmā." in out

    # Page breaks preserved cleanly (including pure-Abh <pb n="002"/>)
    assert '<pb n="001"/>' in out
    assert '<pb n="002"/>' in out

    # Balanced <details> tags
    assert out.count("<details") == out.count("</details>")


def test_fragment_merging_and_editorial_cleanup():
    # Preclean removes </section> </report> and collapses multi-line [^..]: lacunae
    raw_frag = (
        "</section>\n</report>\n\n"
        "निपुणः वेदी ।\n\n[^..]:\n\n[^..]:\n\n[^..]: दर्दरी च प्रशस्यते ।। २४३ ।।"
    )
    cleaned = nsp.preclean_chapter_raw(raw_frag, "34_1_vAdyAdhyAyaH.md")
    assert "</section>" not in cleaned and "</report>" not in cleaned
    assert "… दर्दरी च प्रशस्यते" in cleaned

    # Editorial '?' markers stay intact (never split verse mid-word/phrase)
    blks_q = nsp._segment_paragraph_text(
        "रत्नानि चात्र देयानि पूर्वे वजं/?नैऋ/?तानि च ॥ २ ॥\n\n"
        "जलहर विहा (?दा)ण पिहि (?अं) सोहो ॥",
        use_local_hyphenator=False,
    )
    assert len(blks_q) == 2
    assert "वजं/?नैऋ/?तानि" in blks_q[0]
    assert "(?दा)" in blks_q[1]

    # Prose Q&A, speaker labels, यथा--, and trailing sigils/+++(...)+++ merge cleanly
    mula_pages = [
        (
            "205",
            "दृश्यं श्रव्यं च यद्भवेत् ॥ ११ ।।+++(5)+++\n\n"
            "अत्राह--प्रवृत्तिरिति कस्मात् ? उच्यते--पृथिव्यां वृत्तिः प्रवृत्तिश्च निवेदने ।\n\n"
            "अथ विभाव इति कस्मात् ।\n\nउच्यते--विभावो विज्ञानार्थः ।\n\n"
            "यथा---\n\nदिग्ले जम्बुकपलितकते ।। ११२ ।।\n\n"
            "अत्राह--यथा पृथिव्यां नानादेशाः",
        ),
        (
            "206",
            "सन्ति कथमासां प्रयोगः ?\n\nउच्यते--तत्तु सत्यम् ।\n\n"
            "ऋषय उचुः\n\nयज्ञवद् ब्रह्मणा प्रोक्तम् ॥ ३८ ॥",
        ),
    ]
    # Also ensure +++(5)+++ does not lose digit 5 when 5 is a footnote key
    refs_plus = nsp.find_inline_refs("वेदैः5 समं ।। ११ ।।+++(5)+++", {"5"})
    assert len(refs_plus) == 1 and refs_plus[0][0] < 10

    _, clusters = nsp.build_mula_clusters(
        mula_pages, {}, [], use_local_hyphenator=False
    )
    vps = [c.vp_body for c in clusters]
    # Zero isolated fragment VP blocks
    assert not any(v.strip() in {"+++(5)+++", "यथा---", "ऋषय उचुः", "अत्राह--प्रवृत्तिरिति कस्मात् ?"} for v in vps)
    assert any("+++(5)+++" in v and "११" in v for v in vps)
    assert any("अत्राह--प्रवृत्तिरिति कस्मात् ?" in v and "उच्यते--पृथिव्यां" in v for v in vps)
    assert any("अथ विभाव इति कस्मात् ।  \nउच्यते--विभावो" in v for v in vps)
    assert any("यथा---" in v and "११२" in v for v in vps)
    assert any("नानादेशाः" in v and "सन्ति कथमासां प्रयोगः ?" in v and "उच्यते--तत्तु सत्यम्" in v for v in vps)
    assert any("ऋषय उचुः" in v and "३८" in v for v in vps)

    # Non-question sentences ending in '-ikA' or finite verb stay separate (no over-merging)
    _, keep_cls = nsp.build_mula_clusters(
        [("155", "अथ वृद्धस्य कर्तव्या गतिः कम्पित-देहिका ।\n\nभावानिदानीं व्याख्यास्यामः ।\n\nकुतः ।\n\nषोडशैव तु दृष्टानि ॥ १० ॥")],
        {},
        [],
        use_local_hyphenator=False,
    )
    assert len(keep_cls) == 3
    assert "कम्पित-देहिका" in keep_cls[0].vp_body
    assert "भावानिदानीं व्याख्यास्यामः" in keep_cls[1].vp_body
    assert "कुतः ।" in keep_cls[2].vp_body and "१०" in keep_cls[2].vp_body
