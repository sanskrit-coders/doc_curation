from pathlib import Path

import pytest

from doc_curation.md.content_processor.details import common, maker
from doc_curation.md.file import MdFile


def test_top_level_detail_spans_and_nested_parsing():
  text = (
    "# शीर्षकम्\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "अग्निमीळे\n"
    "</details>\n\n"
    "<details><summary>व्याख्या</summary>\n\n"
    "व्याख्या-वाक्यम्\n\n"
    "<details><summary>विश्वास-टिप्पनी</summary>\n\n"
    "टिप्पनी-वाक्यम्\n"
    "</details>\n\n"
    "उत्तर-वाक्यम्\n"
    "</details>\n"
  )
  spans = common.get_top_level_detail_spans(text)
  assert len(spans) == 2
  parsed = common.parse_top_level_details(text)
  assert [p[2] for p in parsed] == ["विश्वास-प्रस्तुतिः", "व्याख्या"]
  assert "<details><summary>विश्वास-टिप्पनी</summary>" in parsed[1][3]
  assert "उत्तर-वाक्यम्" in parsed[1][3]


def test_generic_sanskrit_vipra_mUla_accents_and_nested_details():
  content = (
    "+++\n"
    "title = \"01\"\n"
    "+++\n\n"
    "<details><summary>पूर्वम्</summary>\n\n"
    "<details><summary>अन्तः</summary>\n\n"
    "रक्ष्यम्\n"
    "</details>\n"
    "</details>\n\n"
    "## 1.1\n\n"
    "आशा॑स्स॒मस्ताः॑ । स्वाहाा॑ ॥\n\n"
    "---\n\n"
    "नमो भगवते ॥\n"
  )
  out = maker.generic_sanskrit_vipra_mUla(
    content,
    split_sentences=False,
    to_us_accents=True,
    unaccented_vishvaasa_title="विश्वास-प्रस्तुतिः (स्वराः पूर्याः)",
    vishvaasa_preprocessor=lambda s: s.replace("ाा", "ा"),
  )
  assert out.startswith("+++\ntitle = \"01\"\n+++\n\n")
  # Existing nested <details> block stays intact
  assert "<details><summary>अन्तः</summary>\n\nरक्ष्यम्\n</details>" in out
  # Horizontal rule `---` mid-file is kept verbatim and later unaccented mantra is wrapped
  assert "\n---\n\n<details open><summary>विश्वास-प्रस्तुतिः (स्वराः पूर्याः)</summary>\n\nनमो भगवते ॥\n</details>" in out
  # Internal sentence not split (`split_sentences=False`), preprocessor fixed `ाा` in विश्वास only
  assert out.count("<summary>मूलम्</summary>") == 2
  assert "स्वाहाा॑ ॥" in out
  parsed = common.parse_top_level_details(out)
  vipra_1 = [b for _, _, t, b in parsed if t == "विश्वास-प्रस्तुतिः"][0]
  assert "।" in vipra_1 and "॥" in vipra_1
  assert "ाा" not in vipra_1
  assert "᳓" in vipra_1 or "᳙" in vipra_1


def test_interleave_from_file_callable_source_multiple_files(tmp_path):
  target_dir = tmp_path / "target"
  source_dir = tmp_path / "source"
  target_dir.mkdir()
  source_dir.mkdir()

  target_body = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "मन्त्रः ॥ १ ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "मन्त्रः ॥ १ ॥\n"
    "</details>\n"
  )
  (target_dir / "01.md").write_text(f"+++\ntitle = '01'\n+++\n\n{target_body}", encoding="utf-8")
  (target_dir / "02.md").write_text(f"+++\ntitle = '02'\n+++\n\n{target_body}", encoding="utf-8")
  (source_dir / "01.md").write_text("1 Commentary one\n", encoding="utf-8")
  (source_dir / "02.md").write_text("1 Commentary two\n", encoding="utf-8")

  md_files = [
    MdFile(file_path=str(target_dir / "01.md")),
    MdFile(file_path=str(target_dir / "02.md")),
  ]
  maker.interleave_from_file(
    md_files=md_files,
    source_file=lambda fp: str(source_dir / Path(fp).name),
    detail_title="टीका",
    dry_run=False,
  )

  _, c1 = MdFile(file_path=str(target_dir / "01.md")).read()
  _, c2 = MdFile(file_path=str(target_dir / "02.md")).read()
  assert "Commentary one" in c1 and "Commentary two" not in c1
  assert "Commentary two" in c2 and "Commentary one" not in c2


def test_interleave_paired_mUla_commentary_and_file_removal(tmp_path):
  target = (
    "# प्रथमः\n\n"
    "## 1.1\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "मन्त्रः एकः ॥ १ ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "मन्त्रः एकः ॥ १ ॥\n"
    "</details>\n\n"
    "## 1.2\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "मन्त्रः द्वौ ॥ २ ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "मन्त्रः द्वौ ॥ २ ॥\n"
    "</details>\n\n"
    "## 1.3 हयग्रीव\n\n"
    "## 1.4 कोरवै\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "अन्तः ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "अन्तः ॥\n"
    "</details>\n"
  )
  source = (
    "<details open><summary>मूलम्</summary>\n\n"
    "> मन्त्रः एकः ॥ १ ॥\n"
    "</details>\n\n"
    "<details><summary>व्याख्या</summary>\n\n"
    "प्रथम-व्याख्या\n"
    "</details>\n\n"
    "<details open><summary>मूलम्</summary>\n\n"
    "> मन्त्रः द्वौ पाठान्तरम् ॥ २ ॥\n"
    "</details>\n\n"
    "<details><summary>व्याख्या</summary>\n\n"
    "द्वितीय-व्याख्या\n\n"
    "<details><summary>विश्वास-टिप्पनी</summary>\n\n"
    "अन्तर्निहितम्\n"
    "</details>\n"
    "</details>\n\n"
    "<details open><summary>मूलम्</summary>\n\n"
    "> हयग्रीव-मन्त्रः ॥ ३ ॥\n"
    "</details>\n\n"
    "<details><summary>व्याख्या</summary>\n\n"
    "तृतीय-व्याख्या\n"
    "</details>\n\n"
    "<details open><summary>मूलम्</summary>\n\n"
    "[[मातृकायामेतावदेवोपलभ्यम्]]\n"
    "</details>\n"
  )

  new_target, new_source = maker.interleave_paired_mUla_commentary(
    target_content=target,
    source_content=source,
    commentary_title="श्रीनिवास-यज्वा",
    variant_mUla_title="मूलम् - श्रीनिवास-यज्वा",
    mUla_clean_fn=lambda s: "\n".join(line.lstrip("> ") for line in s.splitlines()).strip(),
  )

  details = common.parse_top_level_details(new_target)
  titles = [t for _, _, t, _ in details]
  assert titles == [
    "विश्वास-प्रस्तुतिः",
    "मूलम्",
    "श्रीनिवास-यज्वा",
    "विश्वास-प्रस्तुतिः",
    "मूलम्",
    "मूलम् - श्रीनिवास-यज्वा",
    "श्रीनिवास-यज्वा",
    "मूलम् - श्रीनिवास-यज्वा",
    "श्रीनिवास-यज्वा",
    "विश्वास-प्रस्तुतिः",
    "मूलम्",
  ]
  # Nested details inside 1.2 commentary stayed intact
  assert "<details><summary>विश्वास-टिप्पनी</summary>" in details[6][3]
  # 1.3 हयग्रीव received both variant mUla and commentary
  idx_13 = new_target.index("## 1.3 हयग्रीव")
  idx_14 = new_target.index("## 1.4 कोरवै")
  section_13 = new_target[idx_13:idx_14]
  assert "हयग्रीव-मन्त्रः ॥ ३ ॥" in section_13
  assert "तृतीय-व्याख्या" in section_13

  # Identical mUla 1 and unpaired trailing mUla note stay in source;
  # inserted mUla 2 & 3 and all 3 commentaries removed
  rem_titles = [t for _, _, t, _ in common.parse_top_level_details(new_source)]
  assert rem_titles == ["मूलम्", "मूलम्"]
  assert "मन्त्रः एकः" in new_source
  assert "[[मातृकायामेतावदेवोपलभ्यम्]]" in new_source
  assert "[[मातृकायामेतावदेवोपलभ्यम्]]" not in new_target

  # Empty source file deletion check via file API
  t_path = tmp_path / "t.md"
  s_path = tmp_path / "s.md"
  t_path.write_text(
    "+++\ntitle = 't'\n+++\n\n<details><summary>मूलम्</summary>\n\nकः\n</details>\n",
    encoding="utf-8",
  )
  s_path.write_text(
    "+++\ntitle = 's'\n+++\n\n<details open><summary>मूलम्</summary>\n\nखः\n</details>\n\n"
    "<details><summary>व्याख्या</summary>\n\nटीका\n</details>\n",
    encoding="utf-8",
  )
  maker.interleave_paired_mUla_commentary_file(
    target_md_file=MdFile(file_path=str(t_path)),
    source_file=s_path,
    commentary_title="श्रीनिवास-यज्वा",
    variant_mUla_title="मूलम् - श्रीनिवास-यज्वा",
    remove_from_source=True,
    delete_empty_source=True,
  )
  assert not s_path.exists()
  _, final_t = MdFile(file_path=str(t_path)).read()
  assert "मूलम् - श्रीनिवास-यज्वा" in final_t
  assert "टीका" in final_t


def test_interleave_paired_rejects_unbalanced_details():
  with pytest.raises(ValueError, match="Unbalanced <details>"):
    maker.extract_paired_details(
      "<details><summary>व्याख्या</summary>\n\nअपूर्णम्\n",
    )


def test_bold_detail_headings_skips_js_include_and_handles_nested():
  from doc_curation.md.content_processor.details import transformer

  src = (
    "# बाह्यम्\n\n"
    '<div class="js_include" url="/x.md">\n'
    "<details><summary>तमिऴ्</summary>\n\n"
    "## न परिवर्तनीयम्\n\nपाठः\n</details>\n"
    "</div>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>तमिऴ्</summary>\n\n"
    "### १० अर्च्चऩम्\n\n"
    "## **पूर्वमेव स्थूलम्**\n\n"
    "वाक्यम्\n"
    "</details>\n\n"
    "### बाह्य-लघ्वी\n"
    "</details>\n"
  )
  out = transformer.bold_detail_headings(
    src, title_pattern=r".*(?:तमि|द्राविड).*", recursive=True
  )
  assert "# बाह्यम्" in out
  assert "## न परिवर्तनीयम्" in out
  assert "**१० अर्च्चऩम्**" in out
  assert "**पूर्वमेव स्थूलम्**" in out and "****" not in out
  # Non-matching outer wrapper heading is untouched
  assert "### बाह्य-लघ्वी" in out
  assert out.count("<details") == out.count("</details>")
  assert transformer.bold_detail_headings(
    out, title_pattern=r".*(?:तमि|द्राविड).*", recursive=True
  ) == out


def test_paragraphs_to_details_and_pattern_to_details_respect_spans_and_quotes():
  src = (
    "+++\ntitle = 'test'\n+++\n\n"
    "## संस्कृतम्\n\n"
    "संस्कृत-वाक्यम् ।\n\n"
    "> तमिल-वाक्यम् उद्धृतम्\n\n"
    "## तमिळ्-शीर्षकम्\n\n"
    "पिरम्मचारि सॆय्य वेण्डुम्।\n\n"
    "द्वितीयम् तमिऴ् वाक्यम्।\n\n"
    '<div class="js_include" url="/inc.md">\n'
    "<details><summary>मूलम्</summary>\n\n"
    "सॆय्य वेण्डुम् इदम्।\n"
    "</details>\n"
    "</div>\n\n"
    "<details><summary>तमिऴ्</summary>\n\n"
    "पूर्वमेव वेष्टितम्।\n"
    "</details>\n"
  )
  is_tam = lambda p: ("वेण्डुम्" in p or "तमि" in p)
  out = maker.paragraphs_to_details(src, paragraph_predicate=is_tam, title="तमिऴ्")
  assert "## संस्कृतम्" in out
  assert "> तमिल-वाक्यम् उद्धृतम्\n\n<details><summary>तमिऴ्</summary>" in out
  # Preceding Tamil heading and consecutive bare paragraphs wrapped together
  assert "<details><summary>तमिऴ्</summary>\n\n## तमिळ्-शीर्षकम्\n\nपिरम्मचारि सॆय्य वेण्डुम्।\n\nद्वितीयम् तमिऴ् वाक्यम्।\n</details>" in out
  # Existing details & js_include untouched and idempotent
  assert out.count("<summary>तमिऴ्</summary>") == 2
  assert "सॆय्य वेण्डुम् इदम्।" in out
  assert maker.paragraphs_to_details(out, paragraph_predicate=is_tam, title="तमिऴ्") == out

  # pattern_to_details also skips existing details & js_include
  src_pat = (
    "<details><summary>तमिऴ्</summary>\n\nவணக்கம்\n</details>\n\n"
    "நமஸ்காரம்\n"
  )
  out_pat = maker.pattern_to_details(src_pat, title="द्राविडम्")
  assert "<summary>तमिऴ्</summary>\n\nவணக்கம்\n</details>" in out_pat
  assert "<summary>द्राविडम्</summary>\n\nநமஸ்காரம்\n</details>" in out_pat


def test_common_parse_split_replace_and_remove_nested_details():
  from doc_curation.md.content_processor.details import common

  src = (
    "Intro line.\n\n"
    '<div class="js_include" url="/inc.md">\n'
    "<details><summary>Included</summary>\n\ninc body\n</details>\n"
    "</div>\n\n"
    "<details open><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>सायण-भाष्यम्</summary>\n\nभाष्यम्।\n</details>\n\n"
    "<details><summary>LLM_PROOFREADING_STATE</summary>\n\nstate\n</details>\n"
    "</details>\n\n"
    "Outro line.\n"
  )

  top = common.parse_details(src, skip_js_includes=True)
  assert len(top) == 1
  assert top[0].attrs == "open"
  assert top[0].title == "सर्वाष् टीकाः"
  assert top[0].has_children is True

  leaves = common.parse_details(src, skip_js_includes=True, leaves_only=True)
  assert [b.title for b in leaves] == ["सायण-भाष्यम्", "LLM_PROOFREADING_STATE"]

  all_blocks = common.parse_details(src, skip_js_includes=True, recursive=True)
  assert [b.title for b in all_blocks] == ["सर्वाष् टीकाः", "सायण-भाष्यम्", "LLM_PROOFREADING_STATE"]

  segs = common.split_details_and_gaps(src, skip_js_includes=True)
  assert "".join(text for _, text in segs) == src
  assert [b.title if b else None for b, _ in segs] == [None, "सर्वाष् टीकाः", None]

  stripped_state = common.remove_details(src, title_pattern="LLM_PROOFREADING_STATE", recursive=True)
  assert "LLM_PROOFREADING_STATE" not in stripped_state
  assert "सायण-भाष्यम्" in stripped_state
  assert "Included" in stripped_state

  stripped_all = common.remove_details(src, skip_js_includes=True)
  assert "सर्वाष् टीकाः" not in stripped_all
  assert "Intro line." in stripped_all
  assert "Outro line." in stripped_all
  assert "Included" in stripped_all

  # Ensure an outer wrapper lacking <summary> never steals a child's <summary>.
  no_outer_summary = (
    "<details>\n"
    "<details><summary>Child</summary>\n\nx\n</details>\n"
    "</details>\n"
  )
  parsed_nosum = common.parse_details(no_outer_summary, require_summary=False)
  assert len(parsed_nosum) == 1
  assert parsed_nosum[0].has_summary is False
  assert parsed_nosum[0].title == ""
  assert common.check_details_balanced(src) is True
  assert common.check_details_balanced("<details><summary>x</summary>\ny\n") is False
  assert common.normalize_details_spacing("a\n<details><summary>t</summary>x</details>\nb") == (
    "a\n\n<details><summary>t</summary>x\n</details>\n\nb"
  )


def test_interleave_and_move_detail_by_title_id(tmp_path):
  dest_file = tmp_path / "dest" / "01.md"
  dest_file.parent.mkdir(parents=True)
  dest_file.write_text(
    "+++\ntitle = \"01\"\n+++\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - १</summary>\n\nv1\n</details>\n"
    "</details>\n",
    encoding="utf-8",
  )
  src_file = tmp_path / "src.md"
  src_file.write_text(
    "+++\ntitle = \"src\"\n+++\n"
    "<details><summary>टीका - १</summary>\n\nt1\n</details>\n",
    encoding="utf-8",
  )
  maker.interleave_from_file(
    md_files=[MdFile(file_path=str(dest_file))],
    source_file=str(src_file),
    dest_title_id_pattern=r"विश्वास-प्रस्तुतिः *- *(\S+)",
    source_title_id_pattern=r".*?- *(\S+)",
    detail_title=None,
    dry_run=False,
  )
  _, dest_body = MdFile(file_path=str(dest_file)).read()
  assert "<details><summary>टीका - १</summary>" in dest_body
  assert dest_body.count("<details") == dest_body.count("</details>")
  assert common.has_balanced_details(dest_body)

  # Verify move_detail_to_matching_file with source_title_id_pattern & dest_title_pattern.
  from doc_curation.md.content_processor.commentary import helper as commentary_helper
  m_dest_dir = tmp_path / "move_dest"
  m_dest_dir.mkdir()
  (m_dest_dir / "02.md").write_text(
    "+++\ntitle = \"02\"\n+++\n<details><summary>मूलम्</summary>\n\nm2\n</details>\n",
    encoding="utf-8",
  )
  m_src = tmp_path / "move_src.md"
  m_src.write_text(
    "+++\ntitle = \"ms\"\n+++\n<details><summary>भाष्यम् - २</summary>\n\nb2\n</details>\n",
    encoding="utf-8",
  )
  commentary_helper.move_detail_to_matching_file(
    dest_dir=str(m_dest_dir),
    source_file=str(m_src),
    dest_title_pattern=".*",
    dest_body_pattern=None,
    source_title_id_pattern=r"[^<]+? *- *([०-९]+)",
    dry_run=False,
  )
  _, moved_body = MdFile(file_path=str(m_dest_dir / "02.md")).read()
  assert "<details><summary>भाष्यम् - २</summary>" in moved_body
  assert MdFile(file_path=str(m_src)).read()[1].strip() == ""
