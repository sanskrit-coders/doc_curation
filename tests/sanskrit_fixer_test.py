from doc_curation.sanskrit import fixer


def test_is_minor_roman_change_diacritics():
    assert fixer.is_minor_roman_change("rāma", "rama")
    assert fixer.is_minor_roman_change("śivaṃ", "sivam")
    assert fixer.is_minor_roman_change("kṛṣṇa", "krsna")
    assert fixer.is_minor_roman_change("ṛtam", "r̥tam")
    assert fixer.is_minor_roman_change("tapaḥ", "tapah")
    assert not fixer.is_minor_roman_change("rāma", "nāma")


def test_is_minor_roman_change_spaces_and_punctuation():
    assert fixer.is_minor_roman_change("sva-dharma", "svadharma")
    assert fixer.is_minor_roman_change("tapaḥ + sva", "tapaḥ sva")
    assert fixer.is_minor_roman_change("devāḥ, lokāḥ", "devah lokah")
    assert not fixer.is_minor_roman_change("agnim īḷe", "agni īḷe")


def test_is_minor_roman_change_leaves_other_scripts():
    assert not fixer.is_minor_roman_change("अग्निमीळे", "अग्निमीले")


def test_is_minor_dev_change_anunaasika_and_visarga():
    assert fixer.is_minor_dev_change("अँगुलिः", "अंगुलिः")
    assert fixer.is_minor_dev_change("देवाः", "देवास्")
    assert fixer.is_minor_dev_change("अग्निः", "अग्निर्")
    assert not fixer.is_minor_dev_change("रसः", "हसः")
    assert not fixer.is_minor_dev_change("रामः", "नामः")


def test_is_minor_dev_change_spaces_and_punctuation():
    assert fixer.is_minor_dev_change("संस्कृतम् ।", "संस्कृतम्।")
    assert fixer.is_minor_dev_change("रामः गच्छति", "रामस्  गच्छति")
    assert not fixer.is_minor_dev_change("रामः", "राम")


def test_accept_minor_changes():
    text = "देवाः [[रामः|रामस्]] गच्छति [[मातुलंगकैः|मातुलुङ्गकैः]] । [[tejaḥ sva|tejaḥ  sva]] [[prarabvaṁ|prārabdhaṁ]]"
    assert fixer.accept_minor_changes(text) == "देवाः रामस् गच्छति [[मातुलंगकैः|मातुलुङ्गकैः]] । tejaḥ  sva [[prarabvaṁ|prārabdhaṁ]]"


def test_accept_minor_changes_leaves_page_numbers():
    assert fixer.accept_minor_changes("रामः [[P64]]") == "रामः [[P64]]"


def test_accept_minor_changes_does_not_swallow_page_markers():
    text = "[[P12]] tejaḥ sva [[P13]] and more text | with a pipe]] tail"
    assert fixer.accept_minor_changes(text) == text
    text = "[[P12]] [[tejaḥ sva|tejaḥsva]] | prose ]"
    assert fixer.accept_minor_changes(text) == "[[P12]] tejaḥsva | prose ]"


def test_accept_minor_changes_handles_footnote_refs():
    text = "[[names160s|names[^151]]] and [[विद्यास्|विद्यास्]]"
    assert fixer.accept_minor_changes(text) == "[[names160s|names[^151]]] and विद्यास्"
    text = "[[twelve ;146|twelve;[^146]]]"
    assert fixer.accept_minor_changes(text) == "twelve;[^146]"


def test_normalize_mAdhyandina():
    assert fixer.normalize_mAdhyandina("प्र᳓त्युष्टाऽअ᳓रातयः") == "प्र᳓त्युष्टा अ᳓रातयः"
    assert fixer.normalize_mAdhyandina("बह्वी᳓ः बु॒ध्न्य᳙ः देवा॒व्य᳖ँ") == "बह्वीः᳓ बु॒ध्न्यः᳙ देवा॒व्यँ᳖"
    assert fixer.normalize_mAdhyandina("आ᳓प्यायध्वमघ्न्याऽइ᳓न्द्राय भागं᳓") == "आ᳓प्यायध्वमघ्न्या इ᳓न्द्राय भाग᳓म्"
    assert fixer.normalize_mAdhyandina("आ। प्या॒य॒ध्व॒म्। अ॒घ्न्याः॒। इन्द्रा॑य। भा॒गं।") == "आ। प्या॒य॒ध्व॒म्। अ॒घ्न्याः॒। इन्द्रा॑य। भा॒गम्।"
    assert fixer.normalize_mAdhyandina("आप्या॑यध्वमघ्न्या॒ऽइन्द्रा॑य भा॒गं", normalize_pre_vowel_avagrahas=False) == "आप्या॑यध्वमघ्न्या॒ऽइन्द्रा॑य भा॒गम्"
    assert fixer.normalize_mAdhyandina("जुषाणो᳓ऽ अग्नि᳓र् त᳓दग्नेऽसि") == "जुषाणो᳓ अग्नि᳓र् त᳓दग्नेऽसि"
    assert fixer.normalize_mAdhyandina("स᳓कामाँ२ ॥ऽअ᳓ध्वनस्कुरु") == "स᳓कामाँ२ ॥ अ᳓ध्वनस्कुरु"
    assert fixer.normalize_mAdhyandina("त्॒वा। द्वि॒ऽपदीम्॑। संँ᳓रा") == "त्वा॒। द्वि॒ऽपदी॑म्। सँ᳓रा"
    assert fixer.normalize_mAdhyandina("ता᳓न् उ᳓ज्जेषंम्") == "ता᳓न् उ᳓ज्जेषम्"
    # Preserve +++(...)+++ annotations and Hindi-style -ें/-ों endings
    assert fixer.normalize_mAdhyandina("स॒रम्+++(=सरणं)+++ में॒। पूर्वें॑।") == "स॒रम्+++(=सरणं)+++ में॒। पूर्वें॑।"
    assert fixer.normalize_mAdhyandina("स्वयं-भूः") == "स्वयं-भूः"


def test_fix_stray_indic_scripts():
    assert fixer.fix_stray_indic_scripts("अप्र" + "వి" + "श्याग्नीन्") == "अप्रविश्याग्नीन्"
    assert fixer.fix_stray_indic_scripts("तథोद्यन्तमादित्यम्") == "तथोद्यन्तमादित्यम्"
    # Leading dependent Bengali mātrā attached cleanly after Devanāgarī consonant
    assert fixer.fix_stray_indic_scripts("अग्ने\u09c7 हव्यम्") == "अग्नेे हव्यम्"
    # Monolingual non-Devanāgarī text is left untouched
    assert fixer.fix_stray_indic_scripts("అగ్నిమీళే పురోహితమ్") == "అగ్నిమీళే పురోహితమ్"


def test_resolve_suggestions():
    raw = "[[P12]] अत्र [[अग्नये|अग्नये / अग्नौ]] देवम् [[old|]] [[bad|[[??]]]] कथ्यते।"
    assert fixer.resolve_suggestions(raw) == "अत्र अग्नये देवम् [[??]] कथ्यते।"
    assert fixer.resolve_suggestions("अत्र [[P12]] देवम् ।") == "अत्र देवम् ।"
    assert fixer.resolve_suggestions("[[P45]]\nपाठः [[k|ख]]।", strip_page_markers=False) == "[[P45]]\nपाठः ख।"


def test_fix_grantha_spaces():
    assert fixer.fix_grantha_spaces("अभिरता श्चातुर्वर्ण्य") == "अभिरताश् चातुर्वर्ण्य"
    assert fixer.fix_grantha_spaces("लालिताङ्घ्रि र्मम योनिभूतः") == "लालिताङ्घ्रिर् मम योनिभूतः"
    assert fixer.fix_grantha_spaces("सेवका स्सेवया मम") == "सेवकास् सेवया मम"
    assert fixer.fix_grantha_spaces("गतिर्नासी न्न ज्ञानं") == "गतिर्नासीन् न ज्ञानं"
    assert fixer.fix_grantha_spaces("कुतोयस्मा त्सर्व") == "कुतोयस्मात् सर्व"
    assert fixer.fix_grantha_spaces("नमःकुर्या न्मन्त्रो") == "नमःकुर्यान् मन्त्रो"
    # Valid word-initial clusters like द्व / त्सरु / श्चोत are not shifted
    assert fixer.fix_grantha_spaces("अपि द्वेधा च त्सरुः श्चोतति") == "अपि द्वेधा च त्सरुः श्चोतति"
    # Preserves [[OLD| side verbatim
    assert fixer.fix_grantha_spaces("[[अभिरता श्च|अभिरता श्च]]") == "[[अभिरता श्च|अभिरताश् च]]"


def test_normalize_south_indian_devanagari():
    raw = "श्रिया च नीळया सेवका स्सेवया निरय-वर्द्धनः [[कळेभरम्|कळेबरम्]] [[P12]]"
    expected = "श्रिया च नीलया सेवकास् सेवया निरय-वर्धनः [[कळेभरम्|कलेबरम्]] [[P12]]"
    assert fixer.normalize_south_indian_devanagari(raw) == expected
    # Preserve Vedic ळ when normalize_lla=False
    assert fixer.normalize_south_indian_devanagari("अग्निमीळे र्मम", normalize_lla=False) == "अग्निमीळेर् मम"


def test_fix_devanagari_ocr_artifacts_positive():
    # 1. Reordered ि् inside multi-consonant conjuncts
    assert fixer.fix_devanagari_ocr_artifacts("रज्जि्वति") == "रज्ज्विति"
    assert fixer.fix_devanagari_ocr_artifacts("तत्ति्रविधं") == "तत्त्रिविधं"
    assert fixer.fix_devanagari_ocr_artifacts("त्कि्रया") == "त्क्रिया"
    assert fixer.fix_devanagari_ocr_artifacts("त\u093f\u094dक\u094dरया") == "त्क्रिया"
    # 2. Missing virama on ङ before velars
    assert fixer.fix_devanagari_ocr_artifacts("शङकते आशङक्य सङघः अङगम्") == "शङ्कते आशङ्क्य सङ्घः अङ्गम्"
    # 3. Stray OCR nukta after Devanagari vowels / mātrās
    assert fixer.fix_devanagari_ocr_artifacts("कि़ञ्चेति जन्माभावे़ऽपि अ़त्र") == "किञ्चेति जन्माभावेऽपि अत्र"
    assert fixer.fix_devanagari_ocr_artifacts("") == ""


def test_fix_devanagari_ocr_artifacts_negative():
    # Valid nukta consonants (both decomposed consonant+nukta and precomposed NFC) stay untouched
    nukta_words = "क़लम ख़बर ग़ज़ल ज़मीन ड़ाल ढ़ंग फ़ायदा क़ख़ग़ज़ड़ढ़फ़"
    assert fixer.fix_devanagari_ocr_artifacts(nukta_words) == nukta_words
    decomposed_nukta = "क\u093c ख\u093c ग\u093c ज\u093c ड\u093c ढ\u093c फ\u093c"
    assert fixer.fix_devanagari_ocr_artifacts(decomposed_nukta) == decomposed_nukta
    # Valid halant ङ forms (before non-velars or already having virama) stay untouched
    valid_ng = "वाङ्मय सङ्ख्या शङ्का अङ्गुलिः पराङ्मुखः"
    assert fixer.fix_devanagari_ocr_artifacts(valid_ng) == valid_ng


def test_fix_misused_devanagari_symbols_positive():
    # Subscript 0, Deva+०, Deva+0 -> ॰
    assert fixer.fix_misused_devanagari_symbols("पु₀ तै₀ अ० च0") == "पु॰ तै॰ अ॰ च॰"
    # Exact two single dandas -> double danda ॥
    assert fixer.fix_misused_devanagari_symbols("रामाय नमः ।। १ ।।") == "रामाय नमः ॥ १ ॥"
    # Garbled omkara \u0901\u093c -> ॐ
    assert fixer.fix_misused_devanagari_symbols("ँ़ तत् सत्") == "ॐ तत् सत्"
    # Optional fix_ocr composition
    raw = "कि़ञ्चेति पु० ।।"
    assert fixer.fix_misused_devanagari_symbols(raw) == "कि़ञ्चेति पु॰ ॥"
    assert fixer.fix_misused_devanagari_symbols(raw, fix_ocr=True) == "किञ्चेति पु॰ ॥"


def test_fix_misused_devanagari_symbols_negative():
    # Real ASCII and Devanāgarī numbers must never become ॰
    assert fixer.fix_misused_devanagari_symbols("10 20 १० २० श्लो१० अ01 अ0२ 0") == "10 20 १० २० श्लो१० अ01 अ0२ 0"
    # Single danda and decorative 3+ dandas stay untouched
    assert fixer.fix_misused_devanagari_symbols("एतत् । तत् ।।। इति ।।।।।।।।") == "एतत् । तत् ।।। इति ।।।।।।।।"
    # TOML frontmatter is skipped verbatim while body is cleaned
    doc = '+++\ntitle = "पु० 0 ।। ँ़"\nweight = 10\n+++\nप० नमः ।। ँ़\n'
    expected = '+++\ntitle = "पु० 0 ।। ँ़"\nweight = 10\n+++\nप॰ नमः ॥ ॐ\n'
    assert fixer.fix_misused_devanagari_symbols(doc) == expected
    assert fixer.fix_misused_devanagari_symbols("") == ""


def test_fix_tamil_ocr_midword_spaces_positive():
    # Space before non-word-initial consonants ற, ள, ழ, ன, ண
    assert fixer.fix_tamil_ocr_midword_spaces("பெ ற ஆ ள புக ழ் அவ ன் க ண் ம ணி") == "பெற ஆள புகழ் அவன் கண் மணி"
    assert fixer.fix_tamil_ocr_midword_spaces("ப ள் ள  ம்") == "பள்ள  ம்"
    # Space before ட + vowel sign or pulli
    assert fixer.fix_tamil_ocr_midword_spaces("வீட் டில் நாட் டு ஆண் டாள் கொட் டை பட் ட்") == "வீட்டில் நாட்டு ஆண்டாள் கொட்டை பட்ட்"
    # Space after க்ஷி before geminate cluster
    assert fixer.fix_tamil_ocr_midword_spaces("ரக்ஷி க்க ரக்ஷி த்து ரக்ஷி ப்பார் பக்ஷி க்கள்") == "ரக்ஷிக்க ரக்ஷித்து ரக்ஷிப்பார் பக்ஷிக்கள்"


def test_fix_tamil_ocr_midword_spaces_negative():
    # Valid Tamil word boundaries stay untouched
    valid = "தமிழ் மொழி அவன் வந்தான் நல்ல பையன் பக்ஷி பறந்தது பக்ஷி கூட்டம்"
    assert fixer.fix_tamil_ocr_midword_spaces(valid) == valid
    # Bare ட without vowel sign or pulli is untouched
    assert fixer.fix_tamil_ocr_midword_spaces("பெரிய டமருகம்") == "பெரிய டமருகம்"
    # Newlines and non-Tamil prefixes are never joined
    assert fixer.fix_tamil_ocr_midword_spaces("அவன்\nள 1 ள foo ண") == "அவன்\nள 1 ள foo ண"
    assert fixer.fix_tamil_ocr_midword_spaces("") == ""


def test_fix_kannada_ocr_devanagari_positive_and_negative():
    # Mid-word and non-abbreviation word-final ॰ -> ं, preserving abbreviations like (छा॰,
    assert fixer.fix_kannada_ocr_devanagari("स॰सारः फल॰। (छा॰, ३.१४.१) अ॰") == "संसारः फलं। (छा॰, ३.१४.१) अ॰"
    assert fixer.fix_kannada_ocr_devanagari("कि॰ कथ॰।") == "किं कथं।"

    # Kannada OCR visarga 8 -> ः after Devanāgarī letters
    assert fixer.fix_kannada_ocr_devanagari("राम8 गच्छति। कृष्ण 8 उवाच। राम'8") == "रामः गच्छति। कृष्णः उवाच। रामः"

    # Genuine numbers and labels like (8), 18, 8नॆय, श्लोक 8 stay untouched
    preserved = "(8) 18 8नॆय तथा श्लोक 8 अध्याय 8. पुट 8"
    assert fixer.fix_kannada_ocr_devanagari(preserved) == preserved
    assert fixer.fix_kannada_ocr_devanagari("गीता\n8. अत्र उच्यते") == "गीता\n8. अत्र उच्यते"

    # Stray Kannada length marks (\u0cd5 / \u0cd6) removed
    assert fixer.fix_kannada_ocr_devanagari("गीता\u0cd5 भाष्यम् \u0cd5 अपि\u0cd6") == "गीता भाष्यम् अपि"

    # TOML frontmatter preserved verbatim
    doc = '+++\ntitle = "स॰सारः राम8"\n+++\nस॰सारः राम8।\n'
    assert fixer.fix_kannada_ocr_devanagari(doc) == '+++\ntitle = "स॰सारः राम8"\n+++\nसंसारः रामः।\n'
    assert fixer.fix_kannada_ocr_devanagari("") == ""


def test_rejoin_devanagari_linewrap_hyphens():
    assert fixer.rejoin_devanagari_linewrap_hyphens("शारीरक-\nभाष्यम् अस्ति- अत्र") == "शारीरकभाष्यम् अस्तिअत्र"
    # Optional flag on fix_kannada_ocr_devanagari
    assert fixer.fix_kannada_ocr_devanagari("स॰सा-\nर8", rejoin_linewrap_hyphens=True) == "संसारः"
    # Preserves intentional single-line compound hyphens, dash separators, and digit ranges
    kept = "भगवद्-गीता तथा कर्म - ज्ञान १-\n२"
    assert fixer.rejoin_devanagari_linewrap_hyphens(kept) == kept


def test_fix_lazy_anusvaara_preserve_brackets():
    src = "संसारः [[संग्रह|संग्रहः]] तथा [[अंते|अंते]] एवं [[तत्र|??]] [[P12]] अंकः।"
    # Default behavior normalizes everything (backward-compatible)
    default_out = fixer.fix_lazy_anusvaara(src)
    assert "[[सङ्ग्रह|सङ्ग्रहः]]" in default_out
    assert "[[अन्ते|अन्ते]]" in default_out

    # preserve_brackets=True keeps OLD verbatim while normalizing NEW and plain text
    safe_out = fixer.fix_lazy_anusvaara(src, preserve_brackets=True)
    assert safe_out == "संसारः [[संग्रह|सङ्ग्रहः]] तथा [[अंते|अन्ते]] एवं [[तत्र|??]] [[P12]] अङ्कः।"


def test_fix_lazy_anusvaara_preserve_brackets_whitespace():
    # Single spaces between adjacent edits must not duplicate.
    assert fixer.fix_lazy_anusvaara("a [[x|y]] [[p|q]] b", preserve_brackets=True) == "a [[x|y]] [[p|q]] b"
    assert fixer.fix_lazy_anusvaara("[[a|b]] [[c|d]]", preserve_brackets=True) == "[[a|b]] [[c|d]]"
    # Pre-existing doubles are preserved verbatim (not collapsed or quadrupled).
    assert fixer.fix_lazy_anusvaara("a  [[x|y]]  b", preserve_brackets=True) == "a  [[x|y]]  b"
    assert fixer.fix_lazy_anusvaara("[[a|b]]  [[c|d]]", preserve_brackets=True) == "[[a|b]]  [[c|d]]"
    assert fixer.fix_lazy_anusvaara("x [[a|b]]  [[c|d]] y", preserve_brackets=True) == "x [[a|b]]  [[c|d]] y"
    # Standalone markers stay intact and surrounding whitespace is preserved.
    assert fixer.fix_lazy_anusvaara("foo [[??]] bar", preserve_brackets=True) == "foo [[??]] bar"
    assert fixer.fix_lazy_anusvaara("foo  [[??]]  bar", preserve_brackets=True) == "foo  [[??]]  bar"
    assert fixer.fix_lazy_anusvaara("foo [[P12]] bar", preserve_brackets=True) == "foo [[P12]] bar"
    assert fixer.fix_lazy_anusvaara("foo  [[P12]]  bar", preserve_brackets=True) == "foo  [[P12]]  bar"
    # OLD stays verbatim (including doubles) while NEW/plain text is still normalized.
    assert fixer.fix_lazy_anusvaara("a [[old  with|संस्कृतं]] b", preserve_brackets=True) == "a [[old  with|संस्कृतं]] b"
    assert fixer.fix_lazy_anusvaara("X [[संग्रह|संग्रहः]] Y", preserve_brackets=True) == "X [[संग्रह|सङ्ग्रहः]] Y"
    assert fixer.fix_lazy_anusvaara("संग्रहः [[??]] अंते", preserve_brackets=True) == "सङ्ग्रहः [[??]] अन्ते"
    assert fixer.fix_lazy_anusvaara("संग्रहः [[P12]] अंते", preserve_brackets=True) == "सङ्ग्रहः [[P12]] अन्ते"
    # Plain-text doubles are preserved while anusvāras are still fixed.
    assert fixer.fix_lazy_anusvaara("संग्रहः  अंते", preserve_brackets=True) == "सङ्ग्रहः  अन्ते"
    assert fixer.fix_lazy_anusvaara("संग्रहः  अंते") == "सङ्ग्रहः  अन्ते"





