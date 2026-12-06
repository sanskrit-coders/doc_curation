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


