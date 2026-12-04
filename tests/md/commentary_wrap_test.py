import regex

from doc_curation.md.content_processor.commentary.helper import (
  wrap_commentaries_in_details,
  wrap_vedic_details,
)
from doc_curation.md.content_processor.details.common import (
  get_js_include_spans,
  get_top_level_detail_spans,
)


def _assert_balanced_and_idempotent(fn, src, out):
  assert out.count("<details") == out.count("</details>"), "Unbalanced <details> tags"
  assert len(regex.findall(r"<div\b", out, flags=regex.IGNORECASE)) == len(
    regex.findall(r"</div>", out, flags=regex.IGNORECASE)
  ), "Unbalanced <div> tags"
  assert fn(out) == out, "Transform must be strictly idempotent"


def test_get_js_include_spans_handles_nested_divs():
  text = (
    '<details><summary>A</summary>\n\nx\n</details>\n\n'
    '<div class="js_include" url="/outer.md">\n'
    '<details open><summary>outer</summary>\n'
    '<div class="js_include" url="/inner.md">\n'
    '<details><summary>inner</summary>\ny\n</details>\n'
    '</div>\n'
    '</details>\n'
    '</div>\n\n'
    '<details><summary>B</summary>\n\nz\n</details>\n'
  )
  inc_spans = get_js_include_spans(text)
  assert len(inc_spans) == 1
  assert text[inc_spans[0][0]:inc_spans[0][1]].startswith('<div class="js_include" url="/outer.md">')
  assert text[inc_spans[0][0]:inc_spans[0][1]].endswith("</div>")

  det_spans = get_top_level_detail_spans(text, skip_js_includes=True)
  assert len(det_spans) == 2
  assert [text[s:e].splitlines()[0] for s, e in det_spans] == [
    "<details><summary>A</summary>",
    "<details><summary>B</summary>",
  ]


def test_wrap_commentaries_in_details_skips_js_include_blocks():
  src = (
    "## ०१ समिधाग्निम्\n"
    "<details><summary>उवटः - विनियोगः</summary>\n\nआश्वत्थीः।\n</details>\n\n"
    '<div class="js_include" title="विश्वास-प्रस्तुतिः" url="/vp/01.md">\n'
    "<details open><summary><h3>विश्वास-प्रस्तुतिः ...{Loading}...</h3></summary>\n"
    "समिधाग्निम्\n"
    "</details>\n"
    "</div>\n"
    '<div class="js_include collapsed" title="सर्वाष् टीकाः" url="/tik/01.md">\n'
    "<details><summary><h3>सर्वाष् टीकाः ...{Loading}...</h3></summary>\n"
    "<details><summary>मूलम्</summary>\n\nसमिधाग्निम्\n</details>\n"
    "</details>\n"
    "</div>\n"
  )
  # Default single-wrapper call still skips js_include untouched
  out_single = wrap_commentaries_in_details(src)
  assert '<div class="js_include" title="विश्वास-प्रस्तुतिः"' in out_single
  assert '<details><summary><h3>सर्वाष् टीकाः ...{Loading}...</h3></summary>\n<details><summary>मूलम्</summary>' in out_single
  _assert_balanced_and_idempotent(wrap_commentaries_in_details, src, out_single)

  # Vedic two-tier wrap puts preceding viniyoga into सर्वा अवतारिकाः and preserves both js_includes verbatim
  out_vedic = wrap_vedic_details(src)
  assert "<details><summary>सर्वा अवतारिकाः</summary>\n\n<details><summary>उवटः - विनियोगः</summary>" in out_vedic
  assert out_vedic.count("<summary>सर्वाष् टीकाः</summary>") == 0
  assert src[src.index('<div class="js_include"'):] in out_vedic
  _assert_balanced_and_idempotent(wrap_vedic_details, src, out_vedic)


def test_wrap_vedic_details_splits_contiguous_tika_and_viniyoga_between_vps():
  src = (
    "+++\ntitle = 'test'\n+++\n\n"
    "<details><summary>भास्करोक्त-विनियोगः</summary>\n\nविनियोग १।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र १।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nमन्त्र १।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\nमन्त्र । १ ।\n</details>\n\n"
    "<details><summary>भट्टभास्कर-टीका</summary>\n\nटीका १।\n</details>\n\n"
    "<details><summary>भास्करोक्त-विनियोगः</summary>\n\nविनियोग २।\n</details>\n\n"
    "<details><summary>सायणोक्त-विनियोगः</summary>\n\nसायण-विनियोग २।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - ऋक्</summary>\n\nमन्त्र २।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nमन्त्र २।\n</details>\n\n"
    "<details><summary>सायण-टीका</summary>\n\nटीका २।\n</details>\n\n"
    "<details><summary>विनियोगसङ्ग्रहः</summary>\n\nअत्र विनियोगसंग्रहः।\n</details>\n"
  )
  out = wrap_vedic_details(src)
  _assert_balanced_and_idempotent(wrap_vedic_details, src, out)

  assert out.count("<summary>सर्वा अवतारिकाः</summary>") == 2
  assert out.count("<summary>सर्वाष् टीकाः</summary>") == 2

  # First Mantra's टीका stays in सर्वाष् टीकाः, second Mantra's विनियोगः in सर्वा अवतारिकाः
  t1_pos = out.index("<summary>सर्वाष् टीकाः</summary>")
  av2_pos = out.index("<summary>सर्वा अवतारिकाः</summary>", t1_pos)
  vp2_pos = out.index("<summary>विश्वास-प्रस्तुतिः - ऋक्</summary>")
  assert t1_pos < out.index("टीका १।") < av2_pos < out.index("विनियोग २।") < out.index("सायण-विनियोग २।") < vp2_pos

  # विनियोगसङ्ग्रहः sits outside the last सर्वाष् टीकाः
  last_tika_close = out.rindex("</details>", 0, out.index("<summary>विनियोगसङ्ग्रहः</summary>"))
  assert out.index("टीका २।") < last_tika_close < out.index("<details><summary>विनियोगसङ्ग्रहः</summary>")


def test_wrap_vedic_details_mula_samyukta_context_sensitivity():
  src = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र १।\n</details>\n\n"
    "<details><summary>Keith</summary>\n\nMantra 1.\n</details>\n\n"
    "<details><summary>मूलम् (संयुक्तम्)</summary>\n\nसंयुक्त १।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nमन्त्र १।\n</details>\n\n"
    "<details><summary>भट्टभास्कर-टीका</summary>\n\nटीका १।\n</details>\n\n"
    "<details><summary>मूलम् (संयुक्तम्)</summary>\n\nसंयुक्त २।\n</details>\n\n"
    "<details><summary>भास्करोक्त-विनियोगः</summary>\n\nविनियोग २।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र २।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nमन्त्र २।\n</details>\n\n"
    "<details><summary>मूलम् (संयुक्तम्)</summary>\n\nसंयुक्त ३।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र ३।\n</details>\n"
  )
  out = wrap_vedic_details(src)
  _assert_balanced_and_idempotent(wrap_vedic_details, src, out)

  # संयुक्त १ (between Keith and मूलम्) stays inside first सर्वाष् टीकाः
  # संयुक्त २ (before भास्करोक्त-विनियोगः + VP2) joins सर्वा अवतारिकाः of VP2
  # संयुक्त ३ (immediately before VP3 after मूलम्) goes into सर्वा अवतारिकाः of VP3
  assert out.count("<summary>सर्वाष् टीकाः</summary>") == 2
  assert out.count("<summary>सर्वा अवतारिकाः</summary>") == 2
  av1 = out.index("<summary>सर्वा अवतारिकाः</summary>")
  av2 = out.index("<summary>सर्वा अवतारिकाः</summary>", av1 + 1)
  assert out.index("संयुक्त १।") < out.index("टीका १।") < av1 < out.index("संयुक्त २।") < out.index("विनियोग २।")
  assert out.index("मन्त्र २।") < av2 < out.index("संयुक्त ३।") < out.index("मन्त्र ३।")


def test_wrap_vedic_details_file_top_bhumika_vs_post_include_tika_and_open_tippani():
  # File-top bhūmikā (TB 1.1.1 pattern) -> all in सर्वा अवतारिकाः
  bhumika_src = (
    "---\ntitle: test\n---\n"
    "<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\nविस्तार।\n</details>\n\n"
    "<details><summary>भट्टभास्कर-टीका</summary>\n\nभट्टभास्करभाष्यभूमिका।\n</details>\n\n"
    "<details><summary>भास्करोक्त-विनियोगः</summary>\n\nअथ विनियोगः।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nब्रह्म सन्धत्तम्।\n</details>\n"
  )
  out_bh = wrap_vedic_details(bhumika_src)
  _assert_balanced_and_idempotent(wrap_vedic_details, bhumika_src, out_bh)
  assert out_bh.count("<summary>सर्वा अवतारिकाः</summary>") == 1
  assert out_bh.count("<summary>सर्वाष् टीकाः</summary>") == 0

  # Mid-file after js_include(सर्वाष् टीकाः): local सायण-टीका must stay सर्वाष् टीकाः, NOT join next अवतारिका
  mid_src = (
    '<div class="js_include" title="सर्वाष् टीकाः" url="/tik/1.md">\n'
    "<details><summary><h3>सर्वाष् टीकाः ...{Loading}...</h3></summary>\n</details>\n"
    "</div>\n\n"
    "<details><summary>सायण-टीका</summary>\n\nमन्त्र १ सायण।\n</details>\n\n"
    "<details><summary>भास्करोक्त-विनियोगः</summary>\n\nमन्त्र २ विनियोग।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र २।\n</details>\n"
  )
  out_mid = wrap_vedic_details(mid_src)
  _assert_balanced_and_idempotent(wrap_vedic_details, mid_src, out_mid)
  assert out_mid.count("<summary>सर्वाष् टीकाः</summary>") == 1
  assert out_mid.count("<summary>सर्वा अवतारिकाः</summary>") == 1
  assert out_mid.index("मन्त्र १ सायण।") < out_mid.index("<summary>सर्वा अवतारिकाः</summary>") < out_mid.index("मन्त्र २ विनियोग।")

  # Open विश्वास-टिप्पनी stays unwrapped while open मूलम् IS wrapped
  open_src = (
    "<details open><summary>विश्वास-टिप्पनी</summary>\n\nसम्पादक-टिप्पनी।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र।\n</details>\n\n"
    "<details open><summary>मूलम्</summary>\n\nमन्त्र मूलम्।\n</details>\n"
  )
  out_open = wrap_vedic_details(open_src)
  _assert_balanced_and_idempotent(wrap_vedic_details, open_src, out_open)
  assert out_open.startswith("<details open><summary>विश्वास-टिप्पनी</summary>")
  assert "<details><summary>सर्वाष् टीकाः</summary>\n\n<details open><summary>मूलम्</summary>" in out_open


def test_wrap_vedic_details_js_include_nested_inside_details_blocks():
  src = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    'ततो वाचयिता - <div class="js_include" includetitle="false" url="/m/1.md">\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nअन्तःमन्त्रः।\n</details>\n"
    "</div>\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nमूलपाठः।\n</details>\n\n"
    "<details><summary>भट्टभास्कर-टीका</summary>\n\n"
    'व्याख्यातम् - <div class="js_include" includetitle="false" url="/t/1.md">\n'
    "उद्धरणम्।\n"
    "</div>\n"
    "</details>\n\n"
    "<details open><summary>आन्ध्रपाठे ऽधिकाः</summary>\n"
    '<div class="js_include" title="विश्वास-प्रस्तुतिः" url="/a/1.md">\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nअधिकमन्त्रः।\n</details>\n"
    "</div>\n"
    "</details>\n"
  )
  out = wrap_vedic_details(src)
  _assert_balanced_and_idempotent(wrap_vedic_details, src, out)
  assert out.count('url="/m/1.md"') == 1
  assert out.count('url="/t/1.md"') == 1
  assert out.count('url="/a/1.md"') == 1
  assert out.count("<summary>सर्वाष् टीकाः</summary>") == 1
  # आन्ध्रपाठे ऽधिकाः (contains विश्वास-प्रस्तुतिः include) stays unwrapped
  assert "<details open><summary>आन्ध्रपाठे ऽधिकाः</summary>" in out
  assert out.index("</details>\n\n<details open><summary>आन्ध्रपाठे ऽधिकाः</summary>") > out.index('url="/t/1.md"')


def test_wrap_vedic_details_mid_run_avatarika_does_not_split_sarvash_tikah():
  src = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र १।\n</details>\n\n"
    "<details><summary>English</summary>\n\nEng 1.\n</details>\n\n"
    "<details><summary>विजय-राघवः (क) - अवतारिका</summary>\n\nIntro to VR.\n</details>\n\n"
    "<details><summary>विजय-राघवः (क)</summary>\n\nVR 1.\n</details>\n\n"
    "<details><summary>विजय-राघवः (क) - अवतारिका</summary>\n\nIntro to VP 2.\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र २।\n</details>\n"
  )
  out = wrap_vedic_details(src)
  _assert_balanced_and_idempotent(wrap_vedic_details, src, out)
  assert out.count("<summary>सर्वाष् टीकाः</summary>") == 1
  assert out.count("<summary>सर्वा अवतारिकाः</summary>") == 1
  assert out.index("Intro to VR.") < out.index("VR 1.") < out.index("<summary>सर्वा अवतारिकाः</summary>") < out.index("Intro to VP 2.")


def test_wrap_commentaries_merges_adjacent_existing_wrappers():
  src = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमन्त्र १।\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n<details><summary>Eng</summary>\n\nE1\n</details>\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nM1\n</details>\n\n"
    "<details><summary>टीका</summary>\n\nT1\n</details>\n"
  )
  out = wrap_commentaries_in_details(
    src,
    block_name="सर्वाष् टीकाः",
    exclude=(r"विश्वास-प्रस्तुति",),
    avatarika_block_name="सर्वा अवतारिकाः",
    merge_adjacent_wrappers=True,
  )
  _assert_balanced_and_idempotent(
    lambda s: wrap_commentaries_in_details(
      s,
      block_name="सर्वाष् टीकाः",
      exclude=(r"विश्वास-प्रस्तुति",),
      avatarika_block_name="सर्वा अवतारिकाः",
      merge_adjacent_wrappers=True,
    ),
    src,
    out,
  )
  assert out.count("<summary>सर्वाष् टीकाः</summary>") == 1
  assert out.index("E1") < out.index("M1") < out.index("T1")




def test_add_verse_ids_to_prastuti_and_nested_include_safety():
  from doc_curation.md.content_processor.commentary.helper import add_verse_ids_to_prastuti

  src = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "श्रुत्वैतान् ऋषयो धर्मान्  \n"
    "स्नातकस्य यथोदितान् ।  \n"
    "इदम् ऊचुर् महात्मानम्  \n"
    "अनल-प्रभवं भृगुम्  ॥ ५.१ ॥\n"
    "</details>\n\n"
    '<div class="js_include collapsed" title="सर्वाष् टीकाः" url="/s/1.md">\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "अन्तर्भूतं वाक्यम् ॥ ५.९९ ॥\n"
    "</details>\n"
    "</div>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "+++(अस्य विस्तारो [ऽत्र](https://example.org/x))+++  \n"
    "क्रियमाणोपकारे तु  \n"
    "भेषजाग्नि-क्रियासु च  ॥ ३.२८३: ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "वेदो धर्ममूलम् ॥ १।१ \n"
    "</details>\n"
  )
  out = add_verse_ids_to_prastuti(src)
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ५.१ श्रुत्वैतान्</summary>" in out
  # js_include inner block stays untouched
  assert "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nअन्तर्भूतं वाक्यम्" in out
  # nested +++([link](url))+++ annotation stripped cleanly & trailing ':' normalized to '.१'
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ३.२८३.१ क्रियमाणोपकारे</summary>" in out
  # danda-separated sūtra marker without closing ॥ normalized cleanly
  assert "<details open><summary>विश्वास-प्रस्तुतिः - १.१ वेदो धर्ममूलम्</summary>" in out
  # idempotent
  assert add_verse_ids_to_prastuti(out) == out


def test_upsert_detail_before_anchor():
  from doc_curation.md.content_processor.commentary.helper import upsert_detail_before_anchor

  src = (
    '+++\n'
    'title = "001 test"\n'
    '+++\n\n'
    '<details><summary>मूलम्</summary>\n\n'
    'मूलपाठः ॥ १ ॥\n'
    '</details>\n\n'
    '<details open><summary>विज्ञानेश्वरः</summary>\n\n'
    'व्याख्या ।\n'
    '</details>\n'
  )
  with_tr = upsert_detail_before_anchor(src, "Gemini 3.8 Flash", "Line 1.  \nLine 2.", anchor_title="मूलम्")
  assert with_tr.startswith('+++\ntitle = "001 test"\n+++\n\n<details><summary>Gemini 3.8 Flash</summary>\n\nLine 1.  \nLine 2.\n</details>\n\n<details><summary>मूलम्</summary>')
  assert "<details open><summary>विज्ञानेश्वरः</summary>" in with_tr
  # Idempotent repeat and clean update
  assert upsert_detail_before_anchor(with_tr, "Gemini 3.8 Flash", "Line 1.  \nLine 2.") == with_tr
  updated = upsert_detail_before_anchor(with_tr, "Gemini 3.8 Flash", "Updated line.")
  assert updated.count("<summary>Gemini 3.8 Flash</summary>") == 1
  assert "Updated line." in updated and "Line 1." not in updated
  # Empty body strips existing block cleanly, restoring exact original
  assert upsert_detail_before_anchor(updated, "Gemini 3.8 Flash", "") == src
  # No anchor falls back cleanly to start or end
  no_anchor = "<details><summary>टीका</summary>\n\nx\n</details>\n"
  at_start = upsert_detail_before_anchor(no_anchor, "G", "tr", anchor_title="मूलम्", fallback_position="start")
  assert at_start.index("<summary>G</summary>") < at_start.index("<summary>टीका</summary>")
  at_end = upsert_detail_before_anchor(no_anchor, "G", "tr", anchor_title="मूलम्", fallback_position="end")
  assert at_end.index("<summary>टीका</summary>") < at_end.index("<summary>G</summary>")


def test_sequential_vedic_prastuti_ids_and_ext_include_gap_splitting():
  from doc_curation.md.content_processor.commentary.helper import (
    add_verse_ids_to_prastuti,
    find_interleaved_includes_in_vp_span,
    iter_prastuti_sequence,
    split_vp_span_by_ext_includes,
  )

  src = (
    '+++\ntitle = "canon"\n+++\n\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "अ॒ग्निमी॑ळे पु॒रोहि॑तम् ॥\n"
    "</details>\n\n"
    '<div class="js_include" title="विश्वास-प्रस्तुतिः" url="/vedAH_Rk/shAkalam/saMhitA/vishvAsa-prastutiH/01/01/02.md">\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "अ॒ग्निः पूर्वे॑भिः ॥\n"
    "</details>\n"
    "</div>\n\n"
    '<div class="js_include collapsed" title="सर्वाष् टीकाः" url="/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/01/01/02.md">\n'
    "</div>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः (1/20 व्यत्यस्त-स्वराः)</summary>\n\n"
    "[[इ॒षे त्वा॑|इ॒षे त्वा]] ऊ॒र्जे त्वा॑ ।\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "+++(टिप्पनी)+++ अ॒ग्न आ या॑हि वी॒तये॑ ।\n"
    "</details>\n"
  )
  out = add_verse_ids_to_prastuti(
    src,
    sequential_ids=True,
    strip_svaras=True,
    preserve_paren_pattern=r"\([^)]*व्यत्यस्त-स्वराः[^)]*\)",
  )
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ०१ अग्निमीळे</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ०२ इषे त्वा (1/20 व्यत्यस्त-स्वराः)</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ०३ अग्न आ</summary>" in out
  # Nested VP inside EXT include must stay untouched
  assert "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nअ॒ग्निः पूर्वे॑भिः ॥" in out
  assert add_verse_ids_to_prastuti(
    out,
    sequential_ids=True,
    strip_svaras=True,
    preserve_paren_pattern=r"\([^)]*व्यत्यस्त-स्वराः[^)]*\)",
  ) == out

  seq = iter_prastuti_sequence(out)
  assert [it.kind for it in seq] == ["INLINE_VP", "EXT_VP", "INLINE_VP", "INLINE_VP"]
  assert [it.inline_idx for it in seq] == [0, None, 1, 2]

  interleaved = find_interleaved_includes_in_vp_span(out, 0, 2)
  assert len(interleaved) == 1
  assert interleaved[0].url.endswith("/01/01/02.md")

  segs = split_vp_span_by_ext_includes(out, 0, 2)
  assert len(segs) == 3
  assert segs[0] == ("INLINE_RUN", (0, 0))
  assert segs[1][0] == "EXT_VP" and segs[1][1].url.endswith("/01/01/02.md")
  assert segs[2] == ("INLINE_RUN", (1, 2))


def test_add_verse_ids_to_prastuti_ascii_mixed_digits_and_rubrics():
  from doc_curation.md.content_processor.commentary.helper import add_verse_ids_to_prastuti

  src = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "धरण्युवाच ।  \n"
    "आदौ नारायणो देवः ॥ 9.1 ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "तत्र स्थित्वा महाभागः ॥ 174.१० ॥ (आवाहनम्)\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "तत्रासौ विगतक्लमः ।165.३०॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "उपविश्याथ मणेः कारणम् ॥ ११. १०२ ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "पृथिव्या एवम् उक्तस् तु ॥ ५।\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "विष्णुसायुज्यम् आप्नुयात् २४॥ ॐ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "अनृतं नाशम् आयाति ॥\n"
    "२ यत्र क्षीरवहा नद्यः\n"
    "</details>\n"
  )
  out = add_verse_ids_to_prastuti(src)
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ९.१ धरण्युवाच आदौ</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः - १७४.१० तत्र स्थित्वा</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः - १६५.३० तत्रासौ</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ११.१०२ उपविश्याथ मणेः</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ५ पृथिव्या एवम्</summary>" in out
  assert "<details open><summary>विश्वास-प्रस्तुतिः - २४ विष्णुसायुज्यम्</summary>" in out
  # Unnumbered ॥ followed by newline + digit must not cross newline
  assert "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nअनृतं नाशम् आयाति" in out
  # Idempotent
  assert add_verse_ids_to_prastuti(out) == out

  # Hyphenated (Narada), letter-prefixed (Markandeya), and GRETIL pada-tagged (Siva) markers
  extra = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "तमादिदेवं चिद्रूपं भजे ॥ १-२ ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "नारायणं नमस्कृत्य व्यासं ततो जयमुदीरयेत् ॥ म.३ ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "धर्मक्षेत्रे महाक्षेत्रे ॥ ॥१,१।१अब्।  \n"
    "प्रयागे परमे पुण्ये ॥ ॥१,१।१च्द्।\n"
    "</details>\n"
  )
  out_ex = add_verse_ids_to_prastuti(extra)
  assert "<summary>विश्वास-प्रस्तुतिः - १.२ तमादिदेवम्</summary>" in out_ex
  assert "<summary>विश्वास-प्रस्तुतिः - म.३ नारायणम्</summary>" in out_ex
  assert "<summary>विश्वास-प्रस्तुतिः - १.१.१ धर्मक्षेत्रे</summary>" in out_ex
  assert add_verse_ids_to_prastuti(out_ex) == out_ex





