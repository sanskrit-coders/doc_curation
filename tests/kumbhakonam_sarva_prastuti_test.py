"""Unit tests for Kumbhakonam Mahābhārata sarva-prastutiH conversion."""
from __future__ import annotations

from pathlib import Path
import pytest

from doc_curation.md.content_processor.details import common as details_common
from doc_curation_projects.puraaNa.mahaabhaarata import kumbhakonam_sarva_prastuti as ksp


def test_preclean_lines_handles_frontmatter_kk_and_double_tabs():
  raw = (
    "+++\n"
    'title = "००४"\n'
    "+++\n"
    "अध्यायः 004\n"
    "सौतिरुवाच ।\t001\n"
    "प्रथमार्धम् ।\t001a\tद्वितीयार्धम् ॥\t001c\n"
    "\t\t058c\tलीडिंग्-टैब्-श्लोकः ॥\n"
    "\t\tKK04-04-039-068ac\tअथैनमब्रवीत्पार्थः ॥\n"
    "KK03-02-033-001  \tवैशम्पायन उवाच\n"
    "अन्तिमोऽर्धः ॥kk-13-01-038-0\n"
    "\tkk-13-01-038-0\t\n"
  )
  cleaned = ksp._preclean_lines(raw)
  assert cleaned[0] == "अध्यायः 004"
  assert "प्रथमार्धम् ।\t001a" in cleaned
  assert "द्वितीयार्धम् ॥\t001c" in cleaned
  assert "लीडिंग्-टैब्-श्लोकः ॥\t058c" in cleaned
  assert "अथैनमब्रवीत्पार्थः ॥\tKK04-04-039-068ac" in cleaned
  assert "वैशम्पायन उवाच\tKK03-02-033-001" in cleaned
  assert "अन्तिमोऽर्धः ॥" in cleaned
  assert not any("kk-13-01-038-0" in ln for ln in cleaned)


def test_parse_notes_block_and_stray_tab_strip():
  notes = (
    "सामान्यं वाक्यम् ।\n"
    "1-222-3 अत्र विशिष्यते ।\t001a\n"
    "1-222-3 द्वितीयः पाठः ।\nअनुवृत्तिः ॥\n"
    "द्वाविंशत्यधिकद्विशततमोऽध्यायः ॥ 222 ॥"
  )
  verse_notes, general_notes, tika_colophon = ksp._parse_notes_block(notes)
  assert len(verse_notes[3]) == 2
  assert "\t" not in verse_notes[3][0]
  assert verse_notes[3][0].endswith("अत्र विशिष्यते ।")
  assert "अनुवृत्तिः" in verse_notes[3][1]
  assert general_notes == ["सामान्यं वाक्यम् ।"]
  assert tika_colophon == "द्वाविंशत्यधिकद्विशततमोऽध्यायः ॥ 222 ॥"


def test_split_km_sections_namaskara_and_vishaya():
  raw = (
    "---\n"
    "title: ००५\n"
    "---\n"
    "- कुम्भकोणपाठे [ऽत्र](https://example.com)\n"
    "श्रीः\n"
    "अध्यायः 005\n"
    "शौनकस्य प्रश्नः ॥ 1 ॥\n"
    "शौनक उवाच ।\t001\n"
    "कथं समभवद्विप्र ॥\t001c\n"
    "इति श्रीमन्महाभारते आदिपर्वणि पञ्चमोऽध्यायः ॥ 5 ॥\n"
    "1-5-1 प्रश्नः ।\n"
  )
  lines = ksp._preclean_lines(raw)
  pre, bhaga_raw, vishaya, body, colo, notes = ksp._split_km_sections(lines)
  assert pre == ["- कुम्भकोणपाठे [ऽत्र](https://example.com)"]
  assert "__NAMASKARA__:श्रीः" in bhaga_raw
  assert "अध्यायः 005" in bhaga_raw
  assert vishaya == ["शौनकस्य प्रश्नः ॥ 1 ॥"]
  assert len(body) == 2
  assert colo == ["इति श्रीमन्महाभारते आदिपर्वणि पञ्चमोऽध्यायः ॥ 5 ॥"]
  assert "1-5-1 प्रश्नः ।" in notes


def test_extract_verse_num_edge_tags():
  assert ksp._extract_verse_num_from_tag("kk-13-01-038-038a") == 38
  assert ksp._extract_verse_num_from_tag("KKK0114218009a  ") == 9
  assert ksp._extract_verse_num_from_tag("KK01120021a  ") == 21
  assert ksp._extract_verse_num_from_tag("KK04-04-059-08a0  ") == 80
  assert ksp._extract_verse_num_from_tag("001AB") == 1


def test_group_body_units_variants():
  # 1. KK-tagged and prefix-tagged lines
  lines_tagged = [
    "वैशम्पायन उवाच ।",
    "प्रथमः पादः ।\tkk-08-01-001-001a",
    "द्वितीयः पादः ॥\tkk-08-01-001-001c",
    "002a\tतृतीयः पादः ।",
    "002c चतुर्थः पादः ॥",
  ]
  items = ksp._group_body_units(lines_tagged)
  assert len(items) == 2
  assert items[0][1][0] == 1
  assert "वैशम्पायन उवाच" in items[0][1][1]
  assert items[1][1][0] == 2

  # 2. Unnumbered alternating । / ॥ verse chapter (06/064 style)
  lines_unnum = [
    "सञ्जय उवाच ।",
    "ततो भूरिश्रवा राजन्सात्यकिं नवभिः शरैः ।",
    "प्राविध्यद्भृशसङ्क्रुद्धस्तोत्रैरिव महाद्विपम् ॥",
    "प्रथमं प्रहरन्तीह शूराः सङ्ग्राममूर्धनि ।",
    "द्वितीयं च प्रहरति यो धीमान्न पराङ्मुखः ॥",
    "तृतीयं च महाबाहुरभिमन्युः प्रतापवान् ।",
    "अभ्यद्रवद्रणे क्रुद्धो रथेनादित्यवर्चसा ॥",
  ]
  items_un = ksp._group_body_units(lines_unnum)
  assert [x[1][0] for x in items_un] == [1, 2, 3]
  assert all(x[1][2] is True for x in items_un)

  # 3. Stuck repeated tag (05/164 style) splits complete ॥ verses and carries trailing । line to next tag
  stuck_lines = [
    "सञ्जय उवाच ।",
    "001a प्रथमपादः ।",
    "001a द्वितीयपादः ॥",
    "001a तृतीयपादः ।",
    "001a चतुर्थपादः ॥",
    "001a पञ्चमपादः ।",
    "001a षष्ठपादः ॥",
    "001a सप्तमपादः ।",
    "009c अष्टमपादः ॥",
  ]
  stuck_items = ksp._group_body_units(stuck_lines)
  assert [x[1][0] for x in stuck_items] == [1, 2, 3, 9]
  assert "सप्तमपादः" in stuck_items[3][1][1] and "अष्टमपादः" in stuck_items[3][1][1]


def test_group_body_units_mixed_split_subfile_does_not_absorb_prose():
  body = [
    "एवं स्तुवन्नपि नागान्यदा ते कुण्डले नालभद् अथापश्यत्स्त्रियौ ॥",
    "",
    "य ऐरावतराजानः सर्पाः समितिशोभनाः ।\t134c",
    "क्षरन्त इव जीमूताः सविद्युत्पवनेरिताः ॥\t134e",
    "सुरूपा बहुरूपाश्च तथा कल्माषकुण्डलाः ।\t135a",
    "आदित्यवन्नाकपृष्ठे रेजुरैरावतोद्भवाः ॥\t135c",
    "",
    "अथ स तुष्टाव एभिर्मन्त्रवादश्लोकैः ॥",
    '"त्रीण्यर्पितान्यत्र शतानि मध्ये; षष्टिश्च नित्यं चरति ध्रुवेऽस्मिन्॥',
    'चक्रे चतुर्विंशतिपर्वयोगे; षड्यत्कुमाराः परिवर्तयन्ति॥',
    'तन्त्रं चेदं विश्वरूपं युवत्यौ; वयतस्तन्तून्सततं वर्तयन्त्यौ॥',
    'कृष्णान्सितांश्चैव विवर्तयन्त्यौ; भूतान्यजस्रं भुवनानि चैव॥"',
  ]
  items = ksp._group_body_units(body, is_split_subfile=True)
  v_nums = [payload[0] for kind, payload in items if kind == "unit"]
  assert 134 in v_nums and 135 in v_nums
  # Leading & trailing prose/stuti must remain separate from 134 and 135
  assert v_nums[0] is None
  assert v_nums[-1] is None
  assert len(items) == 6  # 1 prose + 2 tagged verses (134, 135) + 1 prose intro + 2 Triṣṭubh verses


def test_convert_chapter_text_end_to_end_and_mula_cleanliness(monkeypatch):
  monkeypatch.setattr(ksp, "hyphene", lambda text, clause_newlines=False: text.replace("महाधनं", "महा-धनं"))

  km_raw = (
    "अध्यायः 098\n"
    "निजनगरं गच्छतः ॥ 1 ॥\n"
    "शकुनिरुवाच\t009\n"
    "अमुञ्चत्स्थविरो यद्वो धनं पूजितमेव तत् ।\t009a\n"
    "महाधनं ग्लहं त्वेकं शृणु भो भरतर्षभ ॥\t009c\n"
    "इति श्रीमन्महाभारते सभापर्वणि अष्टनवतितमोऽध्यायः ॥ 98 ॥\n"
    "2-98-9 ग्लहं पणम् ॥\n"
  )
  kp_src = (
    "---\n"
    "title: ०९८ गान्धारीप्रबोधनम्\n"
    "---\n"
    "अध्यायः 098\n"
    "निजनगरं गच्छतः ॥ 1 ॥\n"
    "शकुनिरुवाच\t009\n"
    "अमुञ्चत् स्थविरो यद् वो धनं पूजितम् एव तत् ।\t009a\n"
    "महा-धनं ग्लहं+++(=पणं)+++ त्व् एकं शृणु भो भरतर्षभ ॥\t009c\n"
    "इति श्रीमन्महाभारते सभापर्वणि अष्टनवतितमोऽध्यायः ॥ 98 ॥\n"
  )
  notes_raw = "2-98-9 ग्लहं पणम् ॥"
  out = ksp.convert_chapter_text(
    kp_src,
    title="०९८ गान्धारीप्रबोधनम्",
    extra_notes_raw=notes_raw,
    km_raw_text=km_raw,
  )
  assert details_common.has_balanced_details(out)
  assert "\t" not in out
  assert 'title = "०९८ गान्धारीप्रबोधनम्"' in out
  assert "<summary>भागसूचना</summary>" in out
  assert "<summary>विषयः</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः</summary>" in out
  assert "+++(=पणं)+++" in out
  assert "महा-धनं" in out
  # मूलम् should prefer clean unhyphenated raw text when only hyphens/annotations differ
  assert "महाधनं ग्लहं त्वेकं" in out
  assert "<details><summary>टीका</summary>\n\n2-98-9 ग्लहं पणम् ॥\n</details>" in out
  assert "<summary>मूलम् (समाप्तिः)</summary>" in out


def test_convert_chapter_text_empty_and_split_exclusions(monkeypatch):
  monkeypatch.setattr(ksp, "hyphene", lambda text, clause_newlines=False: text)

  empty_out = ksp.convert_chapter_text("", title="१८९")
  assert "मूलपाठः कुम्भकोण-अङ्कीकृत-प्रतौ रिक्तः" in empty_out
  assert details_common.has_balanced_details(empty_out)

  split_idx = (
    "अध्यायः 003\n"
    "सौतिरुवाच ।\t001\n"
    "जनमेजयः पारिक्षितः ॥\t001a\n"
    '<div class="js_include" url="01-dhaumya-shixA/"></div>\n'
  )
  extra_notes = "1-3-1 जनमेजयस्य ॥\n1-3-25 धौम्यशिष्यः ॥"
  idx_out = ksp.convert_chapter_text(
    split_idx,
    title="+००३ पौष-पर्व",
    extra_notes_raw=extra_notes,
    exclude_note_vs={25},
  )
  assert 'url="01_dhaumya-shixA/"' in idx_out
  assert "1-3-1 जनमेजयस्य ॥" in idx_out
  assert "1-3-25 धौम्यशिष्यः ॥" not in idx_out


@pytest.mark.skipif(
  not (ksp.TARGET_SARVA_DIR.is_dir() or (ksp.VYASA_DIR / "dAxinAtya-pAThaH/sarva-prastutiH").is_dir()),
  reason="Converted Kumbhakonam / Daxinatya corpus not present",
)
def test_generated_corpus_spot_check():
  base_dir = (
    ksp.TARGET_SARVA_DIR
    if ksp.TARGET_SARVA_DIR.is_dir()
    else (ksp.VYASA_DIR / "dAxinAtya-pAThaH/sarva-prastutiH")
  )
  sample = next(base_dir.rglob("004_*.md"), None)
  if sample is None:
    pytest.skip("Sample chapter not yet generated")
  text = sample.read_text(encoding="utf-8")
  assert details_common.has_balanced_details(text)
  assert "\t" not in text
