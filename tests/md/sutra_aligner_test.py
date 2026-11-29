"""Unit tests for doc_curation.md.content_processor.commentary.sutra_aligner."""

import regex

from doc_curation.md.content_processor.commentary.sutra_aligner import (
  BuhlerUnit,
  SanskritCluster,
  align_buhler_to_clusters,
  align_reordered_verses,
  integrate_buhler_into_gautama_chapter,
  jolly_passages_to_buhler_units,
  parse_narada_file,
  parse_vasistha_chapters,
  parse_visnu_chapter,
  render_smrti_chapter,
  render_vasistha_chapter,
  repair_gautama_chapter,
  rescue_missing_maskari,
  scope_footnote_ids,
  upgrade_brhaspati_chapter,
)
from doc_curation.scraping.misc_sites import indike


def _balanced_details(text: str) -> None:
  assert len(regex.findall(r"<details\b", text)) == len(regex.findall(r"</details>", text))


def test_scope_footnote_ids_and_near_use():
  raw = "1. A rule on fire [^1] and water [^2].\n\nSecond para.\n\n[^1]: Agni note.\n\n[^2]: Ap note.\n"
  scoped = scope_footnote_ids(raw, "b_01_01")
  assert "[^b_01_01_1]" in scoped
  assert "[^b_01_01_1]: Agni note." in scoped
  # Definition sits right below first para referencing it (before "Second para.")
  assert scoped.index("[^b_01_01_1]: Agni note.") < scoped.index("Second para.")
  # Idempotent if already scoped
  assert scope_footnote_ids(scoped, "b_01_01") == scoped


def test_align_buhler_handles_swaps_gaps_merges_and_splits():
  # Simulates: 1=1, 2+3 merged into B2, 4=B3, missing B4, swapped 6/5, extra sanskrit 7
  clusters = [
    SanskritCluster(0, 1, "वेदो धर्ममूलम् १"),
    SanskritCluster(1, 2, "मातापित्रोर्वा २"),
    SanskritCluster(2, 3, "तन्निमित्तत्वान्मातुरित्येके ३"),
    SanskritCluster(3, 5, "ब्राह्मणो दशरात्रेण ५"),
  ]
  buhlers = [
    BuhlerUnit(1, "01", "1. The Veda is the source of sacred law.", "The Veda is the source of sacred law."),
    BuhlerUnit(2, "02", "2. Or for the mother and father; some (declare) the mother. [^b_01_02_1]\n\n[^b_01_02_1]: Note.", "Or for the mother and father; some (declare) the mother."),
    BuhlerUnit(4, "04", "4. Penance omitted in Sanskrit.", "Penance omitted in Sanskrit."),
    BuhlerUnit(5, "05", "5. A Brāhmaṇa after ten days.", "A Brāhmaṇa after ten days."),
  ]
  steps = align_buhler_to_clusters(clusters, buhlers, trust_sutra_numbers=True)
  # Check Bühler 4 was emitted standalone without swallowing Brāhmaṇa 5!
  b4_steps = [s for s in steps if not s.cluster_indices and "04" in s.buhler_labels]
  assert len(b4_steps) == 1
  c3_step = [s for s in steps if 3 in s.cluster_indices][0]
  assert "Brāhmaṇa" in c3_step.buhler_bodies[0]

  # Swapped exact numbers (like Vasiṣṭha Ch 06 25/24)
  swap_clusters = [
    SanskritCluster(0, 25, "ये शान्तदान्ताः २५"),
    SanskritCluster(1, 24, "शूद्रलक्षणम् २४"),
  ]
  swap_buhlers = [
    BuhlerUnit(24, "24", "24. Characteristics of a Śūdra.", "Characteristics of a Śūdra."),
    BuhlerUnit(25, "25", "25. Those Brāhmaṇas can save.", "Those Brāhmaṇas can save."),
  ]
  swap_steps = align_buhler_to_clusters(swap_clusters, swap_buhlers, trust_sutra_numbers=True)
  assert "Brāhmaṇas" in swap_steps[0].buhler_bodies[0]
  assert "Śūdra" in swap_steps[1].buhler_bodies[0]


def test_repair_and_integrate_gautama_chapter():
  sample = (
    '+++\ntitle = "२५"\n+++\n'
    "**अथ पञ्चविंशो ऽध्यायः**\n\n"
    "उक्तानि रहस्यानि ।\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "तद् आहुः ॥ २५।१ ॥\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "तद् आहुः ॥ २५।१ ॥\n</details>\n\n"
    "<details><summary>हरदत्तः</summary>\n\n"
    "तद् इति ।\n\n"
    "        **मरुतः प्राणेन ॥ २५।२ ॥**\n\n"
    "प्राणेन प्रविशति ॥ २५।२ ॥\n"
    "</details>\n\n"
    "<details><summary>मस्करी</summary>\n\n"
    "कतिप्रकारम् ॥ २५.१ ॥\n</details>\n\n"
    "        **तृतीयं सूत्रम् ॥ २५।३ ॥**\n\n"
    "तृतीयव्याख्या ॥ २५।३ ॥\n\n"
    "**इति पञ्चविंशो ऽध्यायः**\n"
  )
  repaired = repair_gautama_chapter(sample, chapter_num=25)
  _balanced_details(repaired)
  assert repaired.count("<summary>विश्वास-प्रस्तुतिः</summary>") == 3
  assert repaired.count("<summary>हरदत्तः</summary>") == 3
  assert "<details><summary>हरदत्त-प्रस्तावः</summary>\n\nउक्तानि रहस्यानि ।" in repaired

  buhlers = [
    BuhlerUnit(1, "01", "1. Now they say. [^b_25_01_1]\n\n[^b_25_01_1]: TA II, 18.", "Now they say."),
    BuhlerUnit(2, "02", "2. The Maruts with vital spirits.", "The Maruts with vital spirits."),
    BuhlerUnit(3, "03", "3. Third sūtra.", "Third sūtra."),
  ]
  integrated, _ = integrate_buhler_into_gautama_chapter(sample, buhlers, chapter_num=25)
  _balanced_details(integrated)
  assert "<summary>सर्वा अवतारिकाः</summary>" in integrated
  assert integrated.count("<summary>सर्वाष् टीकाः</summary>") == 3
  assert "<summary>विश्वास-प्रस्तुतिः - २५.१ तद् आहुः</summary>" in integrated
  assert "<summary>विश्वास-प्रस्तुतिः - २५.२ मरुतः प्राणेन</summary>" in integrated
  assert integrated.index("<summary>Bühler</summary>") < integrated.index("<summary>मूलम्</summary>") < integrated.index("<summary>हरदत्तः</summary>")
  assert "**इति पञ्चविंशो ऽध्यायः**" in integrated


def test_rescue_missing_maskari_preserves_intro_and_footnotes():
  sp = {
    "01": (
      '+++\ntitle = "०१"\n+++\n'
      "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nदृष्टो धर्मव्यतिक्रमः साहसं च महताम् ॥ १।३ ॥\n</details>\n\n"
      "<details><summary>मूलम्</summary>\n\nदृष्टो धर्मव्यतिक्रमः साहसं च महताम् ॥ १।३ ॥\n</details>\n\n"
      "<details><summary>हरदत्तः</summary>\n\nहरदत्तव्याख्या ।\n</details>\n\n"
      "<details><summary>मस्करी</summary>\n\nधर्ममूलत्वं न प्राप्नोतीति शेषः ॥ १.३ ॥\n</details>\n"
    )
  }
  for c in range(2, 29):
    sp[f"{c:02d}"] = f'+++\ntitle = "{c:02d}"\n+++\n'
  mask = (
    '+++\ntitle = "मस्करी"\n+++\n'
    "<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\nOlivelle credit.\n</details>\n\n"
    "> सर्वधर्मस्वरूपाय[^१] ।\n\n[^१]:\n     Missing in Mysore.\n\n"
    "**वेदो धर्ममूलम् ॥ १.१ ॥**\n\n"
    "**दृष्टो धर्मव्यतिक्रमः ॥ १.३ ॥**\n\nधर्ममूलत्वं न प्राप्नोतीति शेषः ॥ १.३ ॥\n\n"
    "**साहसं च महताम् ॥ १.४ ॥**\n\nअत्रापि धर्ममूलत्वं न प्राप्नोतीति विशेषो वाक्यशेषः ॥ १.४ ॥\n"
  )
  updated, attr, stats = rescue_missing_maskari(sp, mask)
  assert "Olivelle credit." in attr
  assert "<summary>मस्करी - प्रस्तावः</summary>" in updated["01"]
  assert "अत्रापि धर्ममूलत्वं" in updated["01"]
  assert "[^१]:" in updated["01"]
  assert stats["appended_split_blocks"] == 1


def test_parse_and_render_vasistha_chapter():
  raw = (
    '+++\ntitle = "वासिष्ठधर्मशास्त्रम्"\n+++\n'
    "<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\nCredits here.\n</details>\n\n"
    "अथ श्रीवासिष्ठधर्मशास्त्रं प्रारभ्यते\n\n"
    "अथातः पुरुषनिःश्रेयसार्थं धर्मजिज्ञासा १\n\n"
    "ज्ञात्वा चानुतिष्ठन्धार्मिकः २\n\n"
  ) + "".join(
    f"इति वासिष्ठधर्मशास्त्रे अध्याय {i} {i}\n\n"
    if i == 1
    else f"स धर्मः १\n\nइति वासिष्ठधर्मशास्त्रे अध्याय {i}\n\n"
    for i in range(1, 31)
  ) + "समाप्तं चेयं श्रिवासिष्ठधर्मशास्त्रम्\n"
  credits, chs = parse_vasistha_chapters(raw)
  assert "Credits here." in credits
  assert len(chs) == 30
  assert chs[0]["preamble"] == "अथ श्रीवासिष्ठधर्मशास्त्रं प्रारभ्यते"
  buhlers = [
    BuhlerUnit(1, "01", "1. Now follows the desire to know duty.", "Now follows the desire to know duty."),
    BuhlerUnit(2, "02", "2. Knowing and practising it he is righteous.", "Knowing and practising it he is righteous."),
  ]
  rendered, _ = render_vasistha_chapter(chs[0], buhlers)
  _balanced_details(rendered)
  assert "<details open><summary>विश्वास-प्रस्तुतिः - १.१ अथातः</summary>" in rendered
  assert "<summary>सर्वाष् टीकाः</summary>" in rendered
  assert rendered.index("<summary>Bühler</summary>") < rendered.index("<summary>मूलम्</summary>")


def test_comma_split_and_no_hijack_and_maskari_ch_intro():
  # Multi-sūtra comma split (like Gautama 2.12-14 & 5.39-40)
  g_clusters = [
    SanskritCluster(0, 12, "अग्नीन्धनभक्षचरणे ॥ २।१२ ॥"),
    SanskritCluster(1, 13, "सत्यवचनम् ॥ २।१३ ॥"),
    SanskritCluster(2, 14, "अपाम् उपस्पर्शनम् ॥ २।१४ ॥"),
  ]
  g_buhlers = [
    BuhlerUnit(
      8,
      "08",
      "8. (Also) to offer (daily) sacred fuel in the fire, and to beg, to speak the truth, (and) to bathe (daily).",
      "(Also) to offer (daily) sacred fuel in the fire, and to beg, to speak the truth, (and) to bathe (daily).",
    )
  ]
  g_steps = align_buhler_to_clusters(g_clusters, g_buhlers, trust_sutra_numbers=False)
  assert len(g_steps) == 3
  assert "fire" in g_steps[0].buhler_bodies[0]
  assert "beg" in g_steps[0].buhler_bodies[0]
  assert "truth" in g_steps[1].buhler_bodies[0]
  assert "bathe" in g_steps[2].buhler_bodies[0]

  # Long untranslated sūtra must not hijack next sūtra's Bühler block (Vasiṣṭha 16.35-36 pattern)
  v_clusters = [
    SanskritCluster(0, 34, "पञ्च कन्यानृते हन्ति दश हन्ति गवानृते ३४"),
    SanskritCluster(1, 35, "व्यवहारे मृतेदारे प्रायश्चित्तं कुलस्त्रियाः तेषां पूर्वपरिच्छेदात् ३५"),
    SanskritCluster(2, 36, "उद्वाहकाले रतिसम्प्रयोगे प्राणात्यये सर्वधनापहारे विप्रस्य चार्थे ह्यनृतं वदेयुः ३६"),
  ]
  v_buhlers = [
    BuhlerUnit(34, "34", "34. He kills five by false testimony regarding a maiden; ten regarding kine.", "He kills five by false testimony regarding a maiden; ten regarding kine."),
    BuhlerUnit(35, "35", "35. Men may speak an untruth at the time of marriage, during dalliance, when lives are in danger.", "Men may speak an untruth at the time of marriage, during dalliance, when lives are in danger."),
  ]
  v_steps = align_buhler_to_clusters(v_clusters, v_buhlers, trust_sutra_numbers=True)
  assert v_steps[1].buhler_bodies == ()
  assert "marriage" in v_steps[2].buhler_bodies[0]

  # Chapter colophon + header must not swallow following _lead-in_ prose across newlines
  sp = {f"{c:02d}": f'+++\ntitle = "{c:02d}"\n+++\n' for c in range(1, 29)}
  sp["02"] = '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमातेत्य् एके ॥ २।५८ ॥\n</details>\n'
  sp["03"] = '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nतस्याश्रमविकल्पम् ॥ ३।१ ॥\n</details>\n'
  mask = (
    "**वेदो धर्ममूलम् ॥ १.१ ॥**\n\n"
    "** मातेत्य् एके ॥ २.५८ ॥**\n\nटीका ॥ २.५८ ॥\n\n"
    "**इति मस्करीये गौतमभाष्ये द्वितीयो ऽध्यायः ॥**\n\n"
    "**तृतीयो ऽध्यायः**\n\n"
    "_एवं कृतनियमस्य कृतविद्यस्य च ।_\n\n"
    "** तस्याश्रमविकल्पम् एके ब्रुवते ॥ ३.१ ॥**\n\nतस्याखण्डित ॥ ३.१ ॥\n"
  )
  updated, _, _ = rescue_missing_maskari(sp, mask)
  assert "<details><summary>मस्करी - प्रस्तावः</summary>\n\n_एवं कृतनियमस्य कृतविद्यस्य च ।_" in updated["03"]


def test_repair_gautama_handles_blockquote_embedded_sutra_dandas_and_orphan_defs():
  sample = (
    '+++\ntitle = "२६"\n+++\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "युवभ्यो दानं प्रथमम् ॥ १५ १० ।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "युवभ्यो दानं प्रथमम् । १५ १० ॥\n</details>\n\n"
    "<details><summary>हरदत्तः</summary>\n\n"
    "स्पष्टम् ॥ २६।१८ ॥\n\n"
    "> **यावत् सकृद् आददीत तावद् अश्नीयात् ॥ २६।१९ ॥ **\n\n"
    "एकेन पाणिना ॥ २६।१९ ॥\n"
    "</details>\n\n"
    "<details><summary>मस्करी</summary>\n\n"
    "[^७२]:\n     म्य्सोरे रीडिङ्ग् ।\n\n"
    "मरुतो वायून् ।\n"
    "</details>\n"
  )
  repaired = repair_gautama_chapter(sample, chapter_num=26)
  assert repaired.count("<summary>विश्वास-प्रस्तुतिः</summary>") == 2
  assert "युवभ्यो दानं प्रथमम् ॥ १५।१० ॥" in repaired
  assert "यावत् सकृद् आददीत तावद् अश्नीयात् ॥ २६।१९ ॥" in repaired
  assert "सूत्रपाठः[^७२]" in repaired
  assert repaired.index("मरुतो वायून् ।") < repaired.index("[^७२]:")


def test_jolly_sacred_texts_clean_split_and_reordered_brhaspati():
  ext = indike.extract_jolly_passages(
    {
      "passages": [
        {
          "loc": "65.2",
          "section": "65",
          "kind": "verse",
          "text": "Having called up in his mind.\n[LXV, LXVI. {p. 211}\n1 Note on Mantras.]",
        }
      ]
    },
    work_tag="jv",
    clean_sacred_texts_artifacts=True,
  )
  assert len(ext["65"]) == 1
  assert "[LXV" not in ext["65"][0].prose
  assert ext["65"][0].prose == "Having called up in his mind. [^jv_65_2_fn1]"
  assert ext["65"][0].notes[0][0] == "jv_65_2_fn1"

  # Bṛhaspati dual-verse + bracketed verse split and note relocation
  brh_split = jolly_passages_to_buhler_units(
    [
      indike.IndikePassage(
        loc="25.64",
        section="25",
        kind="verse",
        prose="Mother takes a share. 65, 66. To a father the funeral ball is offered. [^jb_25_64_n1] [^jb_25_64_n2]",
        notes=(("jb_25_64_n1", "Col. Dig. note."), ("jb_25_64_n2", "65, 66. Apararka note.")),
      ),
      indike.IndikePassage(
        loc="27.18",
        section="27",
        kind="verse",
        prose="Second transaction prevails. [19. Forbidden practices occur among Southerners. [^jb_27_18_n1]",
        notes=(("jb_27_18_n1", "19-24. Note."),),
      ),
    ],
    split_dual_group_numbers=True,
  )
  assert [u.file_num for u in brh_split] == [64, 65, 18, 19]
  assert "[^jb_25_64_n1]:" in brh_split[0].scoped_body
  assert "[^jb_25_64_n2]:" in brh_split[1].scoped_body
  assert brh_split[3].scoped_body.startswith("[Forbidden practices")
  assert "[^jb_27_18_n1]:" in brh_split[3].scoped_body

  # Viṣṇu .p1+.p2 continuation merge + N, comma split + S. OCR + [sic] cleanup
  p0 = indike.IndikePassage(
    loc="79.7",
    section="79",
    kind="verse",
    prose="Not fat. S. Clarified butter or oil.",
    notes=(),
  )
  assert [u.file_num for u in jolly_passages_to_buhler_units([p0], split_inline_sacred_texts=True)] == [7, 8]

  p1 = indike.IndikePassage(
    loc="64.5",
    section="64",
    kind="verse",
    prose="Nor without his clothes; 6. Nor at night; 8. Nor in the twilight. 9, He must bathe in the morning, with the words,",
    notes=(),
  )
  p2 = indike.IndikePassage(
    loc="64.5",
    section="64",
    kind="verse",
    prose="'The golden-coloured waters.' 19. Then he must dive three times [sic].",
    notes=(),
  )
  units = jolly_passages_to_buhler_units([p1, p2], split_inline_sacred_texts=True)
  assert [u.file_num for u in units] == [5, 6, 8, 9, 19]
  assert "with the words, 'The golden-coloured waters.'" in units[3].scoped_body
  assert "[sic]" not in units[4].scoped_body

  # Viṣṇu chapter parse fixes ॥ ६ ४१ ॥ and strips [Eन्दोf ড়र्त्१] transcription noise
  vis_parsed = parse_visnu_chapter(
    '+++\ntitle = "००६"\n+++\n\nप्रथमम् ॥ ६ ४१ ॥\n[Eन्दोf ড়र्त्१]\n', chapter_num=6
  )
  assert len(vis_parsed["units"]) == 1
  assert "॥ ६.४१ ॥" in vis_parsed["units"][0][1]
  assert vis_parsed["trailing"] == ""

  # Nārada file parse replaces Dev-encoded English note with readable archival note
  nar_parsed = parse_narada_file(
    '+++\ntitle = "२०"\n+++\nमातृका २ ( मातृका २ )\n[थे सेचोन्द्\nइस् नोत्\nइत्स् त्रन्स्लतिओन्]\n\n[धटः]\nदिव्यम् ॥ २०।८ ॥\nविषम् ॥ २०।९ ॥\nनारदीयधर्मशास्त्रः समाप्तः।\n',
    default_chapter_num=20,
  )
  assert "मातृका २" in nar_parsed["preamble"]
  assert "Found only in MS P" in nar_parsed["preamble"]
  assert "इस् नोत्" not in nar_parsed["preamble"]
  assert nar_parsed["trailing"] == "नारदीयधर्मशास्त्रः समाप्तः।"
  assert len(nar_parsed["items"]) == 3  # 1 heading + 2 verses

  # Bṛhaspati reordered partial 1:1 bipartite matching + unwrapped verse rescue + empty Jolly omitted
  brh_md = (
    '+++\ntitle = "२८"\n+++\n\n'
    '## २८।१ समाह्वयः\n\n'
    '<details><summary>विश्वास-प्रस्तुतिः - २८।१</summary>\n\n'
    'प्राणिभिः क्रियते यस् तु  \\\n'
    'स ज्ञेयः स समाह्वयः  ॥ २८।१ ॥\n</details>\n\n'
    '<details><summary>मूलम् - २८।१</summary>\n\n'
    'प्राणिभिः क्रियते यस् तु  \n'
    'स ज्ञेयः स समाह्वयः  ॥ २८।१ ॥\n</details>\n\n'
    'अदत्तोत्तरम् अन्याय्यं  #\nअन्यद् वर्जयेद् ॥ २८।२ ॥\n'
  )
  jolly_brh = [
    BuhlerUnit(1, "26.1", "Unrelated verse on dice.", "Unrelated verse on dice."),
    BuhlerUnit(3, "26.3", "Betting with animals is prize-fighting.", "Betting with animals is prize-fighting."),
  ]
  upgraded, b_steps, unmatched = upgrade_brhaspati_chapter(brh_md, jolly_brh, chapter_num=28, min_score=0.1)
  _balanced_details(upgraded)
  assert upgraded.count("<summary>सर्वाष् टीकाः</summary>") == 2
  assert "<details open><summary>विश्वास-प्रस्तुतिः - २८.१ प्राणिभिः</summary>" in upgraded
  assert "<details open><summary>विश्वास-प्रस्तुतिः - २८.२ अदत्तोत्तरम्</summary>" in upgraded
  assert "Betting with animals" in upgraded
  assert upgraded.count("<summary>Jolly</summary>") == 1
  assert [u.label for u in unmatched] == ["26.1"]
  assert b_steps[0].buhler_labels == ("26.3",)
  # Idempotent when re-run on already-upgraded Bṛhaspati chapter
  re_upgraded, _, _ = upgrade_brhaspati_chapter(upgraded, jolly_brh, chapter_num=28, min_score=0.1)
  assert re_upgraded == upgraded

