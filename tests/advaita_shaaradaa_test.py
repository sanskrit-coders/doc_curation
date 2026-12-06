from doc_curation.md.content_processor.details import common as details_common
from doc_curation.scraping.misc_sites import advaita_shaaradaa


def test_clean_split_html_strips_soft_hyphens_and_bolds_pratika():
  html = 'अथ <span class="pratika">युष्म\xadदस्मद्</span> इति ।<br/>द्वितीयं वाक्यम्&nbsp;।'
  out = advaita_shaaradaa.clean_split_html(html)
  assert "\u00ad" not in out
  assert "\u00a0" not in out
  assert out == "अथ **युष्मदस्मद्** इति ।  \nद्वितीयं वाक्यम् ।"


def test_format_vyakhya_items_adds_lemma_once():
  items = [
      {"lemma": "अथातः", "html": "व्याख्यानम्<br/>अग्रिमम्"},
      {"lemma": "इति", "html": '<span class="pratika">इति</span> समाप्तिः'},
  ]
  out = advaita_shaaradaa.format_vyakhya_items(items)
  assert "**अथातः**  \nव्याख्यानम्  \nअग्रिमम्" in out
  assert "**इति** समाप्तिः" in out
  assert out.count("**इति**") == 1


def test_build_multitika_units_pairs_multiple_commentaries_and_section_tikas():
  read_html = """
  <p class="chapter-head">प्रथमोऽध्यायः</p>
  <p class="unit kind-heading" id="T_C01_S01">प्रथमोऽनुवाकः</p>
  <div class="unit verse" id="T_C01_S01_V01"><span class="verse-text">शं नो मित्रः ।</span></div>
  <p class="unit" id="T_C01_S01_V01_B1">मित्रो दिनस्य देवता ।</p>
  """
  at = {"T_C01_S01_V01_B1": [{"lemma": "मित्रः", "html": "दिनस्याभिमानी ।"}]}
  tv = {"T_C01_S01": [{"lemma": "", "html": "वार्तिक-श्लोकः ॥ १ ॥"}]}
  tvn = {"T_C01_S01_V01_B1": [{"lemma": "मित्रः", "html": "वनमाला-विवरणम् ।"}]}

  items = advaita_shaaradaa.build_multitika_units(
      read_html,
      [("AT", "आनन्दगिरिः - टीका", at), ("TV", "सुरेश्वरः - वार्तिकम्", tv), ("TVN", "अच्युतकृष्णानन्द-तीर्थः - वनमाला", tvn)],
  )
  kinds = [it["kind"] for it in items]
  assert kinds == ["chapter-head", "heading", "section-tika", "cluster"]
  assert items[2]["tikas"][0][0] == "सुरेश्वरः - वार्तिकम्"
  cl = items[3]
  assert "शं नो मित्रः" in cl["mula"] and "मित्रो दिनस्य देवता" in cl["mula"]
  assert [t for t, _ in cl["tikas"]] == ["आनन्दगिरिः - टीका", "अच्युतकृष्णानन्द-तीर्थः - वनमाला"]

  rendered = advaita_shaaradaa.render_multitika_cluster(cl["mula"], cl["tikas"])
  assert details_common.has_balanced_details(rendered)
  assert "<details open><summary>विश्वास-प्रस्तुतिः</summary>" in rendered
  assert "<details><summary>सर्वाष् टीकाः</summary>" in rendered
