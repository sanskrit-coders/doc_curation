import pytest

from doc_curation.sanskrit.accent.reconciler import (
  apply_marks_to_token,
  fill_vp_accents_from_padapatha,
  format_filled_vp_summary,
  format_padapatha_summary,
  format_suggested_vp_summary,
  parse_padapatha_items,
  reconcile_and_sync_markdown_blocks,
  reconcile_markdown_blocks,
  reconcile_vprastuti_and_tiikaa_texts,
  reconcile_vp_suggestions,
)


def test_apply_marks_to_token_preserves_clusters():
  assert apply_marks_to_token("ये᳓नावृत᳓ङ्", ["U", "U", "", ""]) == "ये᳓ना᳓वृतङ्"
  assert apply_marks_to_token("म᳓हतो", ["", "", "U"]) == "महतो᳓"
  assert apply_marks_to_token("विश्वं᳓", ["U", ""]) == "वि᳓श्वं"
  assert apply_marks_to_token("शा᳓न्तिश्शा᳓न्तिश्शा᳓न्तिः", ["U", "", "", "", "", ""]) == "शा᳓न्तिश्शान्तिश्शान्तिः"
  assert apply_marks_to_token("अ᳓जोऽन्यः", ["", "S", "U"]) == "अजो᳙ऽन्यः᳓"
  assert apply_marks_to_token("दानय्ँ", ["U", ""]) == "दा᳓नय्ँ"
  assert apply_marks_to_token("अग्निर्", ["", "U"]) == "अग्नि᳓र्"
  assert apply_marks_to_token("आ᳓ङ्क्ते᳓", ["U", ""]) == "आ᳓ङ्क्ते"


def test_reconcile_bold_sandhi_and_repeated_words():
  items = parse_padapatha_items(
    "- हृद᳓यम् → **हृ᳓दयम्** (*TS*, *RV*, *TB*)\n"
    "- च (अनुदात्तम्, पा॰ ८.१.१८)\n"
    "- अपि → **अ᳓पि** (*TS*, *RV*, *TB*, *AV*)\n"
    "- अधो᳓-मुखम् (*TS*)"
  )
  out, _ = reconcile_vp_suggestions("**हृद᳓यञ्** चाप्य् अधो᳓-मुखम्", items)
  assert out == "**[[हृद᳓यञ्|हृ᳓दयञ्]]** [[चाप्य्|चा᳓प्य्]] अधो᳓-मुखम्"

  items_rep = parse_padapatha_items(
    "- शा᳓न्तिः (*TS*, *RV*)\n"
    "- शा᳓न्तिः → **शान्तिः** (द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३)\n"
    "- शा᳓न्तिः → **शान्तिः** (द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३)"
  )
  out_rep, _ = reconcile_vp_suggestions("शा᳓न्तिश्शा᳓न्तिश्शा᳓न्तिः ।", items_rep)
  assert out_rep == "[[शा᳓न्तिश्शा᳓न्तिश्शा᳓न्तिः|शा᳓न्तिश्शान्तिश्शान्तिः]] ।"


def test_reconcile_onsetless_yan_and_space_rightward_sandhi():
  it_09 = parse_padapatha_items(
    "- दुरिताः᳓ (आरण्यक-पाठः)\n"
    "- अति → **अ᳓ति** (*TS*, *RV*, *TB*, *TK*)\n"
    "- अग्निः᳓ (*TS*, *RV*, *TB*, *TK*)"
  )
  assert reconcile_vp_suggestions("दुरिता᳓त्य् अग्निः᳓॥", it_09)[0] == "दुरिता᳓त्य् अग्निः᳓॥"

  it_m = parse_padapatha_items(
    "- नः (अनुदात्तम्, पा॰ ८.१.१८)\n"
    "- आ → **आ᳓** (*TS*, *RV*, *AV*)\n"
    "- अ᳓गात् → **अगात्** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*, *RV*)"
  )
  assert reconcile_vp_suggestions("न **आ᳓गाद्**", it_m)[0] == "न **आ᳓गाद्**"

  it_ag = parse_padapatha_items(
    "- प्रथम᳓म् (*TS*)\n"
    "- नु → **नु᳓** (*TS*)\n"
    "- आ → **आ᳓** (*TS*, *RV*, *AV*)\n"
    "- अगन् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)"
  )
  assert reconcile_vp_suggestions("प्रथमं᳓ न्व् **आ᳓गन्**", it_ag)[0] == "प्रथमं᳓ न्व् **आ᳓गन्**"

  it_t = parse_padapatha_items(
    "- सवित्रे᳓ (*TS*)\n"
    "- तु → **तु᳓** (*TS*, *RV*, *TB*)\n"
    "- अर्भु-म᳓ते (*MW*)"
  )
  assert reconcile_vp_suggestions("सवित्रे᳓ त्वर्भुम᳓ते", it_t)[0] == "सवित्रे᳓ [[त्वर्भुम᳓ते|त्व᳙र्भुम᳓ते]]"

  it_a = parse_padapatha_items(
    "- न → **न᳓** (*TS*, *RV*)\n"
    "- अ᳓स्य (*TS*, *RV*)\n"
    "- अक्षः → **अ᳓क्षः** (*TS*, *RV*)"
  )
  assert reconcile_vp_suggestions("नास्या᳓क्षो", it_a)[0] == "[[नास्या᳓क्षो|ना᳓स्या᳓क्षो]]"


def test_reconcile_spaced_avagraha_ekadesha_and_revalidation():
  # पा॰ ८.२.५: anudātta + udātta अ᳓ -> udātta on Word1 (even across spaced ऽ)
  it_vid = parse_padapatha_items(
    "- विद्यते (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*)\n"
    "- अ᳓यनाय (प्रातिपदिकम् अ᳓यन (*MW*))"
  )
  out_vid, logs_vid = reconcile_vp_suggestions("ना᳓न्यः᳓ प᳓न्था [[विद्यते᳓|विद्यते]] ऽयनाय । २", it_vid)
  assert out_vid == "ना᳓न्यः᳓ प᳓न्था विद्यते᳓ ऽयनाय । २"
  assert any("UNWRAP_SUG" in lg for lg in logs_vid)

  it_vac = parse_padapatha_items(
    "- वा᳓चस्पते (आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, *TB*)\n"
    "- अ᳓च्छिद्रया (आरण्यक-पाठः (अनाम्नातम्))"
  )
  assert reconcile_vp_suggestions("[[वा᳓चस्पते᳓|वा᳓चस्पते]] ऽच्छिद्रया वाचा᳓ ।", it_vac)[0] == "वा᳓चस्पते᳓ ऽच्छिद्रया वाचा᳓ ।"

  # Update both Word1 ekādeśa and unelided tail of ऽWord2
  it_viv = parse_padapatha_items(
    "- वि᳓विच्यन्ते → **विविच्यन्ते** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- अथ᳓ → **अ᳓थ** (*TS*, *RV*, *TB*, *TK*)"
  )
  out_viv, _ = reconcile_vp_suggestions("इह᳓ [[वि᳓विच्यन्ते|विविच्यन्ते]]\nऽथा᳓ यन्ति", it_viv)
  assert out_viv == "इह᳓ [[वि᳓विच्यन्ते|विविच्यन्ते᳓]]\n[[ऽथा᳓|ऽथा]] यन्ति"

  # Update invalid merged boundary while fixing double udātta
  it_raj = parse_padapatha_items(
    "- राजा → **रा᳓जा** (*TS*, *RV*, *TB*)\n"
    "- अभि → **अभि᳓** (*TS*, *RV*, *TB*, *TK*)"
  )
  assert reconcile_vp_suggestions("[[रा᳓जा᳓भि|रा᳓जा᳓भि᳓]]", it_raj)[0] == "[[रा᳓जा᳓भि|रा᳓जाभि᳓]]"

  # Punctuation prevents false cross-comma coalescence
  it_comma = parse_padapatha_items(
    "- ब्रह्म-कोश᳓म् (*TS*)\n- प्र᳓ (*TS*)\n- पद्ये (पा॰ ८.१.२८)\n- अमृ᳓तम् (*TS*, *RV*, *TB*)"
  )
  assert reconcile_vp_suggestions("ब्रह्मकोशं᳓ प्र᳓पद्ये,\nऽमृ᳓तं", it_comma)[0] == "ब्रह्मकोशं᳓ प्र᳓पद्ये,\nऽमृ᳓तं"

  # Savarṇa-dīrgha आ᳓ + अ stays आ᳓ (पा॰ ८.२.५), while ए᳓ + अ allows both S and U (पा॰ ८.२.६)
  it_sav = parse_padapatha_items("- आ᳓ (*TS*, *RV*, *AV*)\n- अस्मा᳓सु (*TS*, *RV*)")
  assert reconcile_vp_suggestions("आ᳓ ऽस्मा᳓सु", it_sav)[0] == "आ᳓ ऽस्मा᳓सु"

  it_ehi = parse_padapatha_items(
    "- शेषे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n- आ᳓ (*TS*, *RV*, *AV*)\n- इहि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)"
  )
  assert reconcile_vp_suggestions("उ᳓पशेष **[[ए᳓हि|एहि]]** ।", it_ehi)[0] == "उ᳓पशेष **ए᳓हि** ।"

  # Stale 1-to-1 suggestion matching PP is unwrapped cleanly
  it_pat = parse_padapatha_items("- पत᳓यन्ति (तिङः परं तिङ् न निहन्यते, पा॰ ८.१.२८)")
  assert reconcile_vp_suggestions("[[पत᳓यन्ति|पतयन्ति]] विद्यु᳓त", it_pat)[0] == "पत᳓यन्ति विद्यु᳓त"


def test_reconcile_markdown_blocks_skips_js_include_and_summary():
  assert format_padapatha_summary(0, 5) == "पद-पाठः (यान्त्रिकः)"
  assert format_padapatha_summary(2, 5) == "पद-पाठः (यान्त्रिकः - 2/5 व्यत्यस्त-स्वराः)"

  md = (
    '<div class="js_include" url="/foo">\n'
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n[[विद्यते᳓|विद्यते]] ऽयनाय\n</details>\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- विद्यते (पा॰ ८.१.२८)\n- अ᳓यनाय (*TS*)\n</details>\n"
    "</div>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n[[विद्यते᳓|विद्यते]] ऽयनाय\n</details>\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- विद्यते (पा॰ ८.१.२८)\n- अ᳓यनाय (*TS*)\n</details>\n"
  )
  updated, logs = reconcile_markdown_blocks(md)
  assert len(logs) == 1
  # Inside js_include untouched; standalone inline block unwrapped
  assert updated.count("[[विद्यते᳓|विद्यते]]") == 1
  assert updated.count("विद्यते᳓ ऽयनाय") == 1


def test_reconcile_vprastuti_and_tiikaa_texts_preserves_frontmatter():
  vp = "+++\ntitle = \"test\"\n+++\n\nना᳓न्यः᳓ प᳓न्था [[विद्यते᳓|विद्यते]] ऽयनाय । २\n"
  tk = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- न᳓ (*TS*)\n- अन्यः᳓ (*TS*)\n- प᳓न्थाः (*TS*)\n"
    "- विद्यते (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*)\n"
    "- अ᳓यनाय (*TS*)\n</details>\n"
  )
  out, _ = reconcile_vprastuti_and_tiikaa_texts(vp, tk)
  assert out.startswith("+++\ntitle = \"test\"\n+++\n\n")
  assert "विद्यते᳓ ऽयनाय" in out

  # Masks <div class="js_include">, stage-direction parens/brackets, and slices abbreviated '…' pratīkas
  vp_complex = (
    "+++\ntitle = \"complex\"\n+++\n\n"
    "(उत्तरस्याम्) धर्माय᳓ स्वा᳓हा [स्थू᳓णे अभि᳓रक्षतु] …।\n"
    "<div class=\"js_include\" url=\"/x.md\">\nधर्माय᳓\n</div>\n"
  )
  tk_complex = (
    "<details><summary>मूलम्</summary>\n\nधर्मा॑य॒ स्वाहा॑ । अ॒द्भ्यः स्वाहा॑ ।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 1/4 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- धर्माय᳓ → **ध᳓र्माय** (*TS*)\n"
    "- स्वा᳓हा (*TS*)\n"
    "- अद्भ्यः᳓ (*TS*)\n"
    "- स्वा᳓हा (*TS*)\n</details>\n"
  )
  out_c, _ = reconcile_vprastuti_and_tiikaa_texts(vp_complex, tk_complex)
  assert "(उत्तरस्याम्) [[धर्माय᳓|ध᳓र्माय]] स्वा᳓हा [स्थू᳓णे अभि᳓रक्षतु] …।" in out_c
  assert "<div class=\"js_include\" url=\"/x.md\">\nधर्माय᳓\n</div>" in out_c


def test_reconcile_intra_compound_and_samasa_sutra_provenance():
  items = parse_padapatha_items(
    "- हिरण्य-कक्ष्या᳓न् → **हि᳓रण्य-कक्ष्यान्** (बहुव्रीहौ पा॰ ६.२.१; *KS* हि᳓रण्यकेशान्)\n"
    "- सु-धु᳓रान् (*KS*, *RV* सुधु᳓रम्; पा॰ ६.२.११९)\n"
    "- हिरण्य-अक्षा᳓न् (*KS*, *RV* हिरण्याक्षः᳓; पा॰ ५.४.११३, ६.१.१६३)\n"
    "- अयस्-शफा᳓न् → **अ᳓यस्-शफान्** (पा॰ ६.२.१; *KS* अ᳓यश्शफान्)\n"
    "- अ᳓श्वान् (*TS*, *RV*, *TB*)\n"
    "- अन᳓श्यतः → **अ᳓नश्यतः** (पा॰ ६.२.२; *KS* अ᳓नश्यतो)\n"
    "- दानम् → **दा᳓नम्** (*TS*, *RV*)\n"
    "- यमः᳓ (*TS*, *RV*, *AV*)\n"
    "- राजा → **रा᳓जा** (*TS*, *RV*, *TB*)\n"
    "- अभि → **अभि᳓** (*TS*, *RV*, *TB*, *TK*)\n"
    "- ति᳓ष्ठति → **तिष्ठति** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*, *RV*)"
  )
  vp = (
    "हिरण्य-कक्ष्यान्+++(=कुक्षीन्)+++ सु-धुरान्  \n"
    "हिरण्याक्षान् अयश्-शफान् ।  \n"
    "अ᳓श्वान् अनश्यतो दानय्ँ  \n"
    "यमो᳓ रा᳓जा᳓भि **तिष्ठति** ।  "
  )
  out, _ = reconcile_vp_suggestions(vp, items)
  assert out == (
    "[[हिरण्य-कक्ष्यान्|हि᳓रण्य-कक्ष्यान्]]+++(=कुक्षीन्)+++ [[सु-धुरान्|सु-धु᳓रान्]]  \n"
    "[[हिरण्याक्षान्|हिरण्याक्षा᳓न्]] [[अयश्-शफान्|अ᳓यश्-शफान्]] ।  \n"
    "अ᳓श्वान् [[अनश्यतो|अ᳓नश्यतो]] [[दानय्ँ|दा᳓नय्ँ]]  \n"
    "यमो᳓ [[रा᳓जा᳓भि|रा᳓जाभि᳓]] **तिष्ठति** ।  "
  )

  it_sapta = parse_padapatha_items(
    "- सप्त᳓-अर्चिषः (सप्त᳓ (*TS*, *RV*) + अर्चिः᳓ (*TB*), पा॰ ६.२.१; मूले स॒प्तार्चिष॑स्)"
  )
  assert reconcile_vp_suggestions("सप्ता᳓र्चि᳓षस्", it_sapta)[0] == "[[सप्ता᳓र्चि᳓षस्|सप्ता᳓र्चिषस्]]"

  # Compound item split across clause punctuation in VP must not emit a half-compound suggestion
  it_bp = parse_padapatha_items(
    "- ब्र᳓ह्म-पूता᳓ → **ब्र᳓ह्म-पूता** (पा॰ ६.२.२; *AV* ब्रह्म॑पूता)\n- पुनातु (पा॰ ८.१.२८)"
  )
  vp_bp = "ब्र᳓ह्म +++(च)+++, +++(सा)+++ पूता᳓ पुनातु"
  assert reconcile_vp_suggestions(vp_bp, it_bp)[0] == vp_bp


def test_reconcile_spaced_yan_and_panini_provenance():
  items = parse_padapatha_items(
    "- पाणि᳓ना (प्रातिपदिकम् पाणि᳓ (*MW*))\n"
    "- हि → **हि᳓** (*TS*, *RV*, *TB*, *TK*)\n"
    "- अव-म᳓र्शतु (हि च पा॰ ८.१.३४, तिङि चोदात्तवति पा॰ ८.१.७१)"
  )
  vp = "पाणि᳓ना ह्य् **अवम᳓र्शतु** ।"
  out1, _ = reconcile_vp_suggestions(vp, items)
  assert out1 == "पाणि᳓ना ह्य् **[[अवम᳓र्शतु|अ᳙वम᳓र्शतु]]** ।"
  # Idempotence on second pass
  out2, logs2 = reconcile_vp_suggestions(out1, items)
  assert out2 == out1
  assert logs2 == []

  # Pāṇinian kṛt/taddhita rules (पा॰ ३.१.३, ५.२.११५, ८.१.६६) count as solid provenance
  it_pan = parse_padapatha_items(
    "- दन्तिः → **दन्तिः᳓** (*MS*, पा॰ ५.२.११५, ३.१.३ — भास्करः)\n"
    "- स्तब्धः → **स्तब्धः᳓** (प्रत्ययः पा॰ ३.१.३)\n"
    "- श्रूयते → **श्रूय᳓ते** (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, पा॰ ३.१.६७)"
  )
  assert reconcile_vp_suggestions("दन्तिः स्तब्धो श्रूयते", it_pan)[0] == (
    "[[दन्तिः|दन्तिः᳓]] [[स्तब्धो|स्तब्धो᳓]] [[श्रूयते|श्रूय᳓ते]]"
  )

  # Resyllabified consonant-final pada + compound merge + polysyllabic spaced yaṇ
  it_up = parse_padapatha_items(
    "- त᳓त् (*TS*)\n"
    "- उ᳓प-आसितव्य᳓म् → **उप-आसितव्य᳙म्** (पा॰ ३.१.९६, ६.१.१८५, ६.२.१३९)"
  )
  assert reconcile_vp_suggestions("त᳓दु᳓पासितव्य᳓म्", it_up)[0] == "[[त᳓दु᳓पासितव्य᳓म्|त᳓दुपासितव्य᳙म्]]"

  it_atm = parse_padapatha_items(
    "- वि᳓श्वस्य (*TS*)\n"
    "- आत्म-ई᳓श्वरम् → **आत्म-ईश्वर᳓म्** (पा॰ ६.१.२२३)"
  )
  assert reconcile_vp_suggestions("वि᳓श्वस्यात्मे᳓श्वरँ", it_atm)[0] == "[[वि᳓श्वस्यात्मे᳓श्वरँ|वि᳓श्वस्यात्मेश्वरँ᳓]]"

  it_jag = parse_padapatha_items(
    "- जगति → **ज᳓गति** (*RV*)\n- अस्मिन् (अनुदात्तम्, पा॰ २.४.३२)"
  )
  assert reconcile_vp_suggestions("जगत्य् अस्मिन्", it_jag)[0] == "[[जगत्य्|ज᳓गत्य्]] अस्मिन्"


def test_fill_vp_accents_and_filled_summary():
  assert format_filled_vp_summary("विश्वास-प्रस्तुतिः (स्वराः पूर्याः)", 5, 25) == "विश्वास-प्रस्तुतिः (5/25 व्यत्यस्त-स्वराः)"
  assert format_filled_vp_summary("विश्वास-प्रस्तुतिः - ऋक् (स्वराः पूर्याः)", 4, 11) == "विश्वास-प्रस्तुतिः - ऋक् (4/11 व्यत्यस्त-स्वराः)"
  assert format_filled_vp_summary("विश्वास-प्रस्तुतिः (स्वराः व्यत्यस्ताः 3/10)", 5, 10) == "विश्वास-प्रस्तुतिः (5/10 व्यत्यस्त-स्वराः)"
  assert format_filled_vp_summary("विश्वास-प्रस्तुतिः (स्वराः पूर्याः)", 0, 8) == "विश्वास-प्रस्तुतिः"
  assert format_filled_vp_summary("विश्वास-प्रस्तुतिः (स्वराः पूर्याः)", 0, 8, mula_has_accents=False) == "विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)"
  assert format_suggested_vp_summary("विश्वास-प्रस्तुतिः (स्वराः व्यत्यस्ताः 2/5)", 2, 5) == "विश्वास-प्रस्तुतिः (2/5 व्यत्यस्त-स्वराः)"

  items_30 = parse_padapatha_items(
    "- ब्राह्मणे᳙भ्यः → **ब्राह्मणे᳓भ्यः** (*AV*, *TS*)\n"
    "- हि → **हि᳓** (*TS*, *RV*)\n"
    "- अनु-ज्ञानम् → **अनु-ज्ञा᳓नम्** (पा॰ ३.३.११५, ६.१.१९३)\n"
    "- गच्छ᳓ → **ग᳓च्छ** (*TS*, *RV*; पा॰ ८.१.३४)"
  )
  filled, unmapped = fill_vp_accents_from_padapatha("ब्राह्मणेभ्यो ह्य् अनुज्ञानङ्\nगच्छ", items_30)
  assert unmapped == []
  assert filled == "ब्राह्मणे᳓भ्यो ह्य् अ᳙नुज्ञा᳓नङ्\nग᳓च्छ"

  items_pr = parse_padapatha_items(
    "- स्व᳓रः (*TS*)\n- प्र-उक्तः → **प्र᳓-उक्तः** (पा॰ ६.२.४९)\n- अङ्गु᳓ष्ठ᳓म् → **अङ्गुष्ठ᳓म्** (*TS*)\n- च (पा॰ ८.१.१८)"
  )
  filled_pr, unm_pr = fill_vp_accents_from_padapatha("स्वरः प्रोक्तो\nऽङ्गुष्ठञ्च", items_pr)
  assert unm_pr == []
  assert filled_pr == "स्व᳓रः प्रो᳓क्तो\nऽङ्गुष्ठ᳓ञ्च"

  # Direct-filled VP blocks migrate `(स्वराः व्यत्यस्ताः N/P)` -> `(N/P व्यत्यस्त-स्वराः)` and remain directly refillable
  md_direct = (
    "<details open><summary>विश्वास-प्रस्तुतिः (स्वराः व्यत्यस्ताः 2/2)</summary>\n\n"
    "वेद᳓मनू᳓च्य ।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- वे᳓द᳓म् → **वे᳓दम्** (श्रुत्यर्थे वे᳓दम् आद्युदात्तम् श्रेयः, पा॰ ६.१.२०३, *AV*; दर्भमुष्टौ वेद᳓म् *TS*)\n"
    "- अ᳓नू᳓च्य᳓ → **अनू᳓च्य** (*TS*, *TB*, ल्यप् पा॰ ६.१.१९३, ६.२.१३९)\n</details>\n"
  )
  updated_direct, dlogs = reconcile_markdown_blocks(md_direct)
  assert "विश्वास-प्रस्तुतिः (2/2 व्यत्यस्त-स्वराः)" in updated_direct
  assert "वे᳓दमनू᳓च्य ।" in updated_direct
  assert "पद-पाठः (यान्त्रिकः - 2/2 व्यत्यस्त-स्वराः)" in updated_direct
  assert any("REFILLED_VP" in lg for lg in dlogs)
  assert reconcile_markdown_blocks(updated_direct, fixed_point=True) == (updated_direct, [])

  # Editing padapāṭha on a canonical `(2/2 व्यत्यस्त-स्वराः)` non-ŚB direct VP refills without inserting `[[|]]`
  edited_pp = updated_direct.replace("- वे᳓द᳓म् → **वे᳓दम्**", "- वे᳓दम् → **वेद᳓म्**")
  refilled_canon, cl_logs = reconcile_markdown_blocks(edited_pp, fixed_point=True)
  assert "वेद᳓मनू᳓च्य ।" in refilled_canon
  assert "[[" not in refilled_canon
  assert any("REFILLED_VP" in lg for lg in cl_logs)
  assert reconcile_and_sync_markdown_blocks(refilled_canon) == (refilled_canon, [])


def test_reconcile_and_sync_markdown_blocks_and_fixed_point(monkeypatch):
  # 1. Default reconcile_markdown_blocks leaves drifted ŚB VP summary untouched; sync_vp_summaries=True repairs it.
  sb_md = (
    "## ०१\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "[[तत्|त᳓त्]] स᳓विता ॥\n</details>\n\n"
    "<details><summary>मूलम् - Weber</summary>\n\nतत् स᳘विता॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 2/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- तत् → **त᳓त्** (*TS*-10)\n"
    "- स᳓विता (*TS*-10)\n</details>\n\n"
    "## ०२\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः (0/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "त᳓त् स᳓विता ॥\n</details>\n\n"
    "<details><summary>मूलम् - Weber</summary>\n\nत᳘त् स᳘विता॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- त᳓त् (*TS*-10)\n"
    "- स᳓विता (*TS*-10)\n</details>\n"
  )
  default_out, _ = reconcile_markdown_blocks(sb_md)
  assert "<summary>विश्वास-प्रस्तुतिः</summary>" in default_out
  assert "<summary>विश्वास-प्रस्तुतिः (0/2 व्यत्यस्त-स्वराः)</summary>" in default_out

  synced_out, sync_logs = reconcile_and_sync_markdown_blocks(sb_md)
  assert "<summary>विश्वास-प्रस्तुतिः (1/2 व्यत्यस्त-स्वराः)</summary>" in synced_out
  assert "<summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>" in synced_out
  assert synced_out.count("<summary>विश्वास-प्रस्तुतिः</summary>") == 1
  assert "<summary>पद-पाठः (यान्त्रिकः)</summary>" in synced_out
  assert any("VP_HDR:" in lg for lg in sync_logs)
  assert reconcile_and_sync_markdown_blocks(synced_out) == (synced_out, [])

  # 2. Preserved no-bracket ŚB cluster with पा॰ ८.२.६ svarita and `(1/2 व्यत्यस्त-स्वराः)` must NOT be overwritten
  sb_826 = (
    "<details open><summary>विश्वास-प्रस्तुतिः (1/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "एवै᳙त᳓त् ॥\n</details>\n\n"
    "<details><summary>मूलम् - Weber</summary>\n\nएॗवैत᳘त्॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- एव → **एव᳓** (*RV*-10)\n"
    "- एत᳓त् (*TS*-10)\n</details>\n"
  )
  assert reconcile_and_sync_markdown_blocks(sb_826) == (sb_826, [])

  # 3. Non-ŚB plain cluster with non-solid arrow (no `[[` emitted) stays plain, avoiding false direct-fill on pass 2
  ts_unsolid = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "अ᳓ग्निम् ॥\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nअ॒ग्निम् ॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 1/1 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- अ᳓ग्निम् → **अग्निम्᳓** (*MW*)\n</details>\n"
  )
  assert reconcile_and_sync_markdown_blocks(ts_unsolid) == (ts_unsolid, [])

  # 4. fixed_point=True iterates until convergence across multiple passes and validates max_passes
  from doc_curation.sanskrit.accent import reconciler as rec_mod

  orig_once = rec_mod._reconcile_markdown_blocks_once
  calls = []

  def two_step_once(text, **kwargs):
    calls.append(text)
    if text == "step0":
      return "step1", ["PASS1"]
    if text == "step1":
      return "step2", ["PASS2"]
    return text, []

  monkeypatch.setattr(rec_mod, "_reconcile_markdown_blocks_once", two_step_once)
  assert reconcile_markdown_blocks("step0", fixed_point=False) == ("step1", ["PASS1"])
  assert len(calls) == 1
  calls.clear()
  assert reconcile_and_sync_markdown_blocks("step0") == ("step2", ["PASS1", "PASS2"])
  assert calls == ["step0", "step1", "step2"]

  monkeypatch.setattr(rec_mod, "_reconcile_markdown_blocks_once", orig_once)
  with pytest.raises(ValueError, match="max_passes"):
    reconcile_markdown_blocks("x", fixed_point=True, max_passes=0)


def test_is_solid_provenance_excludes_ta_ek_allows_sb():
  from doc_curation.sanskrit.accent.reconciler import is_solid_provenance

  assert is_solid_provenance("*ŚB*-12")
  assert is_solid_provenance("*TS*-5, *ŚB*-2")
  assert not is_solid_provenance("*TA*")
  assert not is_solid_provenance("*TA*-12")
  assert not is_solid_provenance("*EK*")
  assert not is_solid_provenance("*EK* मूल-पाठः")


def test_reconcile_mirror_coalesce_and_ayanta_merges():
  it_mir = parse_padapatha_items("- य᳓त् (*TS*)\n- अदः → **अदः᳓** (*TS*)\n- बहिर्धा᳓ (*TS*)\n- एव → **एव᳓** (*TS*)")
  assert fill_vp_accents_from_padapatha("यददो बहिर्धैव", it_mir) == ("य᳓ददो᳓ बहिर्धै᳓व᳓", [])

  it_ay = parse_padapatha_items("- अ᳓ग्रे (*TS*)\n- आ᳓ (*RV*)\n- अनक्ति (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)")
  assert reconcile_vp_suggestions("अग्र आनक्ति", it_ay)[0] == "[[अग्र|अ᳓ग्र]] आनक्ति"

  it_au = parse_padapatha_items("- लोकौ → **लोकौ᳓** (*TS*)\n- अव → **अ᳓व** (*TS*)\n- अरुन्ध (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)")
  assert fill_vp_accents_from_padapatha("लोकाववारुन्ध", it_au) == ("लोका᳓व᳓वारुन्ध", [])

  it_ai_non_glide = parse_padapatha_items(
    "- अ᳓जीजनत (*TS*)\n- त᳓स्यै (*TS*)\n- वै᳓ (*TS*)\n- अह᳓म् (*TS*)\n- अस्मि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n- इ᳓ति (*TS*)"
  )
  assert fill_vp_accents_from_padapatha("अजीजनत तस्यैवाहमस्मीति", it_ai_non_glide) == ("अ᳓जीजनत त᳓स्यैवा᳓ह᳓मस्मी᳓ति", [])


def test_qualified_padapatha_headers_and_shared_cluster_reconcile():
  from doc_curation.sanskrit.accent.reconciler import (
    PP_HEADER_RE,
    format_padapatha_summary,
    parse_padapatha_header,
  )
  from doc_curation.sanskrit.accent.validator import check_padapatha_header, validate_accented_markdown

  assert parse_padapatha_header("पद-पाठः (यान्त्रिकः)") == (None, 0, None)
  assert parse_padapatha_header("पद-पाठः (यान्त्रिकः - 1/21 व्यत्यस्त-स्वराः)") == (None, 1, 21)
  assert parse_padapatha_header("पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम्)") == ("काण्व-ब्राह्मणम्", 0, None)
  assert parse_padapatha_header("पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 2/15 व्यत्यस्त-स्वराः)") == ("काण्व-ब्राह्मणम्", 2, 15)
  assert format_padapatha_summary(2, 15, shAkha_label="काण्व-ब्राह्मणम्") == "पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 2/15 व्यत्यस्त-स्वराः)"
  assert PP_HEADER_RE.match("पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 1/2 व्यत्यस्त-स्वराः)").groups() == ("1", "2")
  assert check_padapatha_header("पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 1/2 व्यत्यस्त-स्वराः)", "- अ → **अ᳓** (*TS*)\n- ब᳓ (*RV*)") is None

  shared_static = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nत᳓त् स᳓विता ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम् - श्रीधरादि</summary>\n\nत᳘त्स᳘विता॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- त᳓त् (*TS*-1)\n- स᳓विता (*TS*-1)\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 1/2 व्यत्यस्त-स्वराः)</summary>\n\n- तत् → **त᳓त्** (*TB*-1)\n- स᳓विता (*TS*-1)\n</details>\n"
    "</details>\n"
  )
  out, logs = reconcile_markdown_blocks(shared_static, sync_vp_summaries=True)
  assert logs == []
  assert out == shared_static
  assert validate_accented_markdown(shared_static) == []


def test_bolding_combining_mark_splits_normalized_and_healed():
  from doc_curation.sanskrit.accent.reconciler import normalize_vp_bolding_splits
  from doc_curation.sanskrit.fixer import fix_intra_word_bolds

  assert fix_intra_word_bolds("**मा**᳓ ते गृहे᳓") == "**मा᳓** ते गृहे᳓"

  fixed_plain, logs_plain = normalize_vp_bolding_splits("**मा**᳓ ते")
  assert fixed_plain == "**मा᳓** ते"
  assert any(lg.startswith("FIX_BOLD_COMB_SPLIT:") for lg in logs_plain)

  fixed_sug, logs_sug = normalize_vp_bolding_splits("**[[मा|मा᳓]]**᳓ ते")
  assert fixed_sug == "**मा᳓** ते"
  assert any(lg.startswith("FIX_BOLD_SUG_SPLIT:") for lg in logs_sug)

  fixed_diff, _ = normalize_vp_bolding_splits("**[[मा|मा᳙]]**᳓ ते")
  assert fixed_diff == "**[[मा᳓|मा᳙]]** ते"

  items = parse_padapatha_items("- मा᳓ (*TS*-205)\n- ते (पा॰ ८.१.१८)\n")
  out1, _ = reconcile_vp_suggestions("**मा**᳓ ते", items)
  assert out1 == "**मा᳓** ते"
  out2, _ = reconcile_vp_suggestions("**[[मा|मा᳓]]**᳓ ते", items)
  assert out2 == "**मा᳓** ते"


def test_double_avagraha_triple_vowel_coalesce_preserves_udatta():
  """``ज्यो᳓तिषा + आ᳓ + अगुः -> ज्यो᳓तिषा᳓ ऽऽगुः`` must preserve the fused ``आ᳓`` udātta (पा॰ ८.२.५)."""
  items = parse_padapatha_items(
    "- अ᳓नु (*TS*-471)\n"
    "- ज्यो᳓तिषा (*TS*-27)\n"
    "- आ᳓ (*TS*-1107)\n"
    "- अगुः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-4)\n"
  )
  # Spaced double-avagraha (`ज्यो᳓तिषा᳓ ऽऽगुः`) must not suggest dropping `षा᳓`, and must unwrap bad suggestion.
  out_ok, logs_ok = reconcile_vp_suggestions("अ᳓नु ज्यो᳓तिषा᳓ ऽऽगुः ।", items)
  assert out_ok == "अ᳓नु ज्यो᳓तिषा᳓ ऽऽगुः ।"
  assert logs_ok == []

  out_unwrap, logs_unwrap = reconcile_vp_suggestions("अ᳓नु [[ज्यो᳓तिषा᳓|ज्यो᳓तिषा]] ऽऽगुः ।", items)
  assert out_unwrap == "अ᳓नु ज्यो᳓तिषा᳓ ऽऽगुः ।"
  assert any("UNWRAP" in lg for lg in logs_unwrap)

  # Direct fill works for spaced `ऽऽ`, unspaced `ऽऽ`, and fully fused `ज्योतिषागुः`.
  assert fill_vp_accents_from_padapatha("अनु ज्योतिषा ऽऽगुः ।", items) == ("अ᳓नु ज्यो᳓तिषा᳓ ऽऽगुः ।", [])
  assert fill_vp_accents_from_padapatha("अनु ज्योतिषाऽऽगुः ।", items) == ("अ᳓नु ज्यो᳓तिषा᳓ऽऽगुः ।", [])
  assert fill_vp_accents_from_padapatha("अनु ज्योतिषागुः ।", items) == ("अ᳓नु ज्यो᳓तिषा᳓गुः ।", [])

  # Leading syllable of 3-way merge carries the udātta (`तथा᳓ + आ + अगुः -> तथा᳓ ऽऽगुः`).
  items_lead = parse_padapatha_items(
    "- तथा᳓ (*TS*-10)\n"
    "- आ (*TS*-1)\n"
    "- अगुः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-4)\n"
  )
  assert fill_vp_accents_from_padapatha("तथा ऽऽगुः ।", items_lead) == ("तथा᳓ ऽऽगुः ।", [])
  assert reconcile_vp_suggestions("तथा᳓ ऽऽगुः ।", items_lead) == ("तथा᳓ ऽऽगुः ।", [])

  # 3-way yaṇ + vowel + vowel (`अभि᳓ + आ + इहि -> अभ्ये᳙हि` vs `अभि + आ᳓ + इहि -> अभ्ये᳓हि`).
  items_yan_s = parse_padapatha_items("- अभि᳓ (*TS*-1)\n- आ (*TS*-1)\n- इहि (पा॰ ८.१.२८)\n")
  assert fill_vp_accents_from_padapatha("अभ्येहि", items_yan_s) == ("अभ्ये᳙हि", [])
  items_yan_u = parse_padapatha_items("- अभि (पा॰ ८.१.७०)\n- आ᳓ (*TS*-1)\n- इहि (पा॰ ८.१.२८)\n")
  assert fill_vp_accents_from_padapatha("अभ्येहि", items_yan_u) == ("अभ्ये᳓हि", [])


def test_stutva_and_chatva_sandhi_onset_alignment():
  """Paippalāda external ष्टुत्व (``त↔ट``, ``थ↔ठ``, ``द↔ड``) and छत्व (``श↔छ``) align without unmapped syllables."""
  items = parse_padapatha_items(
    "- अग्निः᳓ (*TS*-10)\n"
    "- ते (अनुदात्तम्, पा॰ ८.१.१८)\n"
    "- त᳓त् (*TS*-10)\n"
    "- शि᳓रः (*TS*-10)\n"
  )
  assert fill_vp_accents_from_padapatha("अग्निष् टे टद् छिरः", items) == ("अग्नि᳓ष् टे ट᳓द् छि᳓रः", [])


def test_sync_padapatha_and_vp_summary_counts_headers_only():
  from doc_curation.sanskrit.accent.reconciler import (
    sync_padapatha_and_vp_summary_counts,
    sync_padapatha_summary_counts,
    sync_vp_summary_counts,
  )

  # 1. SB-K suggestion-mode cluster: VP has 1 [[OLD|NEW]] + [[!!]], PP has 1 arrow out of 3 bullets.
  # Headers are stale (2/4); bodies must NOT be rewritten.
  md = (
    '<div class="js_include" url="/vedAH/x.md">\n'
    "<details><summary>पद-पाठः (यान्त्रिकः - 9/9 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- अ᳓ग्निः (*TS*-1)\n"
    "</details>\n"
    "</div>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः (2/4 व्यत्यस्त-स्वराः)</summary>\n\n"
    "या᳓वान् [[अग्निः|अग्निः᳓]] प्रीणाति [[!!]] ।\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "या᳘वानग्निः प्रीणाति\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 2/4 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- या᳓वान् (*TS*-32)\n"
    "- अग्निः → **अग्निः᳓** (*TS*-403)\n"
    "- प्रीणाति (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः (1/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "अग्निः᳓ प्रीणाति ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- अग्निः᳓ (*TS*-403)\n"
    "- प्रीणाति (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n"
  )
  out_pp, logs_pp = sync_padapatha_summary_counts(md)
  assert "पद-पाठः (यान्त्रिकः - 9/9 व्यत्यस्त-स्वराः)" in out_pp  # js_include untouched
  assert "पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 1/3 व्यत्यस्त-स्वराः)" in out_pp
  assert "<summary>पद-पाठः (यान्त्रिकः)</summary>" in out_pp
  assert len(logs_pp) == 2

  out_both, logs_both = sync_padapatha_and_vp_summary_counts(md)
  assert "<summary>विश्वास-प्रस्तुतिः (1/3 व्यत्यस्त-स्वराः)</summary>" in out_both
  assert "<summary>विश्वास-प्रस्तुतिः</summary>\n\nअग्निः᳓ प्रीणाति" in out_both
  assert "या᳓वान् [[अग्निः|अग्निः᳓]] प्रीणाति [[!!]] ।" in out_both  # VP body untouched
  assert len(logs_both) == 4
  assert sync_padapatha_and_vp_summary_counts(out_both) == (out_both, [])

  # 2. Non-SB direct-fill cluster: no [[OLD|NEW]] in VP, paired PP still has 1/2 arrows -> preserve 1/2.
  direct_md = (
    "<details open><summary>विश्वास-प्रस्तुतिः (2/3 व्यत्यस्त-स्वराः)</summary>\n\n"
    "अग्निः᳓ ईळे ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- अग्निः → **अग्निः᳓** (*TS*-403)\n"
    "- ईळे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n"
  )
  out_dir, logs_dir = sync_vp_summary_counts(direct_md)
  assert "<summary>विश्वास-प्रस्तुतिः (1/2 व्यत्यस्त-स्वराः)</summary>" in out_dir
  assert len(logs_dir) == 1

  # 3. Sandhi-merged [[OLD|NEW]] covering 2 vyatyasta padas: keep PP arrow count (2/3), not 1/3.
  merged_md = (
    "<details open><summary>विश्वास-प्रस्तुतिः (1/3 व्यत्यस्त-स्वराः)</summary>\n\n"
    "[[वार्ष्णो᳓ऽयक्ष्यतेति|वार्ष्णो᳙ऽयक्ष्यते᳓ति]] ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 2/3 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- वा᳓र्ष्णः (*TS*-1)\n"
    "- अ᳓यक्ष्यत → **अयक्ष्यत** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- इति → **इ᳓ति** (*TS*-1796)\n"
    "</details>\n"
  )
  out_merged, logs_merged = sync_vp_summary_counts(merged_md)
  assert "<summary>विश्वास-प्रस्तुतिः (2/3 व्यत्यस्त-स्वराः)</summary>" in out_merged
  assert len(logs_merged) == 1
  assert sync_vp_summary_counts(out_merged) == (out_merged, [])

  # 4. When paired PP is inside js_include (pp_total is None), leave VP summary untouched;
  #    and for accepted SB blocks (n_sug == 0, pp_vyat > 0), keep (N/P) by default.
  inc_and_accepted_md = (
    "<details open><summary>विश्वास-प्रस्तुतिः (3/14 व्यत्यस्त-स्वराः)</summary>\n\n"
    "[[उ᳓त्पुनामीत्यच्छिद्रेण|उ᳓त्पुनामी᳓त्य᳓च्छिद्रेण]] [[रश्मिभिरि᳓ति|रश्मि᳓भिरि᳓ति]] ।\n"
    "</details>\n\n"
    '<div class="js_include" url="/x.md">\n'
    "<details><summary>पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 3/14 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- सः᳓ (*TS*-1)\n"
    "</details>\n"
    "</div>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः (2/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "अग्निः᳓ ई᳓ळे ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काण्व-ब्राह्मणम् - 2/2 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- अग्निः → **अग्निः᳓** (*TS*-403)\n"
    "- ईळे → **ई᳓ळे** (*RV*-1)\n"
    "</details>\n"
  )
  out_ia, logs_ia = sync_vp_summary_counts(inc_and_accepted_md)
  assert (out_ia, logs_ia) == (inc_and_accepted_md, [])


def test_hyphenate_dual_accent_bullets_skips_includes_and_provenance():
  from doc_curation.sanskrit.accent.reconciler import hyphenate_dual_accent_bullets

  md = (
    '<div class="js_include" url="/foo.md">\n'
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- बृ᳓हस्प᳓तिः (*TS*-10)\n"
    "</details>\n"
    "</div>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- बृ᳓हस्प᳓तिः (*TS*-10, बृ᳓हस्प᳓तिः)\n"
    "- द्या᳓वापृथिवी᳓भ्याम् (*TS*-5)\n"
    "- इ᳓न्द्रावि᳓ष्णू (*RV*-2)\n"
    "</details>\n"
  )
  out, cnt = hyphenate_dual_accent_bullets(md)
  assert cnt == 3
  # js_include bullet left untouched
  assert '<div class="js_include" url="/foo.md">\n<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- बृ᳓हस्प᳓तिः (*TS*-10)' in out
  # canonical bullets hyphenated in head, provenance untouched
  assert "- बृ᳓हस्-प᳓तिः (*TS*-10, बृ᳓हस्प᳓तिः)" in out
  assert "- द्या᳓वा-पृथिवी᳓भ्याम् (*TS*-5)" in out
  assert "- इ᳓न्द्रा-वि᳓ष्णू (*RV*-2)" in out
  assert hyphenate_dual_accent_bullets(out) == (out, 0)


def test_transform_outside_includes_preserves_include_spans():
  from doc_curation.sanskrit.accent.reconciler import transform_outside_includes

  md = (
    "before FOO\n"
    '<div class="js_include" url="/vedAH/foo.md">\n'
    "inside FOO\n"
    "</div>\n"
    "after FOO\n"
  )
  out = transform_outside_includes(md, lambda s: s.replace("FOO", "BAR"))
  assert out == (
    "before BAR\n"
    '<div class="js_include" url="/vedAH/foo.md">\n'
    "inside FOO\n"
    "</div>\n"
    "after BAR\n"
  )


def test_sync_yantra_vp_block_voc_gati_verb_and_yan_svarita():
  from doc_curation.sanskrit.accent.reconciler import sync_yantra_vp_block

  pp = (
    "- अ᳓ग्ने (*RV*-100)\n"
    "- त्व᳓म् (*RV*-100)\n"
    "- इ᳓न्द्र (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- प्र᳓ (*RV*-100)\n"
    "- नय (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- य᳓त् (*RV*-100)\n"
    "- आ (तिङि चोदात्तवति पा॰ ८.१.७१)\n"
    "- भ᳓रसि (*RV*-10)\n"
    "- हुवे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- वि᳓ (*RV*-100)\n"
    "- अनिजम् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
  )
  # Note: इ᳓न्द्र should be unaccented in PP for 8.1.19; test actual unaccented PP form + exact/sandhi/gati/verb/yan-svarita
  pp = pp.replace("- इ᳓न्द्र (अपादादौ", "- इन्द्र (अपादादौ")
  vp = (
    "\n"
    "अ᳓ग्ने त्व᳓म् इ᳓न्द्र प्र᳓ न᳓य ।\n"
    "य᳓त् आ᳓ भ᳓रसि त᳓त् हुवे᳓ ।\n"
    "हुवे᳓ ते व्य् अ᳙निजम् ॥\n"
  )
  out, st = sync_yantra_vp_block(vp, pp, include_standalone_verbs=True)
  # Pāda-start अ᳓ग्ने and हुवे᳓ preserved; non-initial इ᳓न्द्र, प्र᳓ न᳓य, आ᳓ भ᳓रसि, non-initial हुवे᳓ synced; व्य् अ᳙निजम् preserved!
  assert "अ᳓ग्ने त्व᳓म् इन्द्र प्र᳓ नय ।" in out
  assert "य᳓त् आ भ᳓रसि त᳓त् हुवे ।" in out
  assert "हुवे᳓ ते व्य् अ᳙निजम् ॥" in out
  assert st["vp_voc_exact_sync"] == 1
  assert st["vp_gati_verb_sync"] == 1
  assert st["vp_sub_gati_sync"] == 1
  assert st["vp_standalone_verb_sync"] == 1
  # Idempotent on second pass
  out2, st2 = sync_yantra_vp_block(out, pp, include_standalone_verbs=True)
  assert out2 == out
  assert sum(st2.values()) == 0

  # Visarga-drop nominal homograph guard: जीवः᳓ एषः -> जीव᳓ एषः must NOT be stripped when verb जीव (8.1.28) also occurs
  pp_hom = (
    "- जरा᳓म् (*AV*-5)\n"
    "- जीवः᳓ (*RV*-10)\n"
    "- एषः᳓ (*RV*-50)\n"
    "- जीव (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
  )
  vp_hom = "\nजरां᳓ प्रे᳓प्सतु जीव᳓ एष᳓ ॥\n"
  out_hom, st_hom = sync_yantra_vp_block(vp_hom, pp_hom, include_standalone_verbs=True)
  assert "जीव᳓ एष᳓" in out_hom
  assert st_hom["vp_standalone_verb_sync"] == 0


def test_sync_yantra_vp_markdown_inline_and_include(tmp_path):
  from doc_curation.sanskrit.accent.reconciler import sync_yantra_vp_markdown

  static_file = tmp_path / "vedAH" / "static" / "atharva" / "sample.md"
  static_file.parent.mkdir(parents=True)
  static_file.write_text(
    "<details><summary>पद-पाठः (यान्त्रिकः — पैप्पलादम्)</summary>\n\n"
    "- कु᳓ष्ठः (*AV*-5)\n"
    "- नः (अनुदात्तम्, पा॰ ८.१.१८)\n"
    "- पातु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n",
    encoding="utf-8",
  )

  md = (
    "<details><summary>विश्वास-प्रस्तुतिः - १.१ (यन्त्र-स्वरः)</summary>\n\n"
    "कु᳓ष्ठो नः पा᳓तु ॥\n"
    "</details>\n"
    '<div class="js_include" url="/vedAH/atharva/sample.md">\n'
    "<!-- untouched inside include -->\n"
    "<details><summary>विश्वास-प्रस्तुतिः - १.१ (यन्त्र-स्वरः)</summary>\n\n"
    "कु᳓ष्ठो नः पा᳓तु ॥\n"
    "</details>\n"
    "</div>\n\n"
    "<details><summary>विश्वास-प्रस्तुतिः - १.२ (यन्त्र-स्वरः)</summary>\n\n"
    "दे᳓वो नः पा᳓तु ॥\n"
    "</details>\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- दे᳓वः (*RV*-100)\n"
    "- नः (अनुदात्तम्, पा॰ ८.१.१८)\n"
    "- पातु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n"
  )
  out, totals = sync_yantra_vp_markdown(md, hugo_base_dir=str(tmp_path), include_standalone_verbs=True)
  assert totals["vp_standalone_verb_sync"] == 2
  # Outside includes updated
  assert "विश्वास-प्रस्तुतिः - १.१ (यन्त्र-स्वरः)</summary>\n\nकु᳓ष्ठो नः पातु ॥" in out
  assert "विश्वास-प्रस्तुतिः - १.२ (यन्त्र-स्वरः)</summary>\n\nदे᳓वो नः पातु ॥" in out
  # Inside js_include untouched
  assert "<!-- untouched inside include -->\n<details><summary>विश्वास-प्रस्तुतिः - १.१ (यन्त्र-स्वरः)</summary>\n\nकु᳓ष्ठो नः पा᳓तु ॥" in out







