//! Pāṇinian, Uṇādi, and Phiṭ svara derivation engine for traditional Vedic padapāṭha blocks.
//!
//! Port of `doc_curation.sanskrit.accent.vyutpatti`.

use fancy_regex::Regex as FRegex;
use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common as details_common;
use md_curation::content_processor::include::seeker as include_seeker;
use regex::Regex;
use sanscript::accent::{to_us_accents, UsAccentParams};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use super::kosha::{kosha_all_stems_deva, kosha_subanta_info_full};
use super::shatapatha_solver::{
    classical_padapatha_to_us, derive_paninian_krdanta_and_compound_accents,
    derive_paninian_tinanta_accent, detect_clause_contexts, deva_to_slp, fast_apply_us_marks,
    fast_scan_deva_marks_and_glides, fast_syllable_count, is_dual_accent_word,
    normalize_lookup_key, slp_anusvara_to_homorganic, stem_final_syl_idx,
    UnifiedVedicLexicon,
};

pub const ASHTADHYAYI_DATA_DIR: &str =
    "/home/vvasuki/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data";

pub const US_UDATTA: char = '\u{1CD3}'; // ᳓
pub const US_SVARITA: char = '\u{1CD9}'; // ᳙
pub const US_UDATTA_STR: &str = "\u{1CD3}";
pub const US_SVARITA_STR: &str = "\u{1CD9}";
pub const CL_SVARITA: char = '\u{0951}';
pub const CL_ANUDATTA: char = '\u{0952}';
pub const CL_SVARITA_STR: &str = "\u{0951}";
pub const CL_ANUDATTA_STR: &str = "\u{0952}";

fn all_accents_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}\u{1CD0}-\u{1CFF}]").unwrap())
}
fn deva_letter_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}\u{0960}\u{0961}]").unwrap())
}
fn re_trad_pp_summary() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^पद-?पाठः(?:\s*-\s*(?P<qual>[^()\n]+?))?\s*$").unwrap())
}
fn re_vyutpatti_summary() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^स्वर-व्युत्पत्तिः(?:\s*-\s*(?P<qual>[^()\n]+?))?\s*$").unwrap())
}

fn to_us_single_pauses(text: &str) -> String {
    let mut params = UsAccentParams::default();
    params.pauses = "[।॥,;]+".to_string();
    to_us_accents(text, &params)
}

pub fn to_deva_num(s: &str) -> String {
    const DEVA_DIGITS: [char; 10] = ['०', '१', '२', '३', '४', '५', '६', '७', '८', '९'];
    let mut out = String::new();
    for ch in s.chars() {
        if let Some(d) = ch.to_digit(10) {
            out.push(DEVA_DIGITS[d as usize]);
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn clean_gana_tokens(words_str: &str) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    let no_paren = Regex::new(r"\([^)]*\)").unwrap().replace_all(words_str, " ");
    let re_trim = Regex::new(r"^[^\u{0905}-\u{097F}]+|[^\u{0905}-\u{097F}]+$").unwrap();
    for tok in Regex::new(r"[\s,।॥]+").unwrap().split(&no_paren) {
        let t = tok.trim();
        if t.is_empty() {
            continue;
        }
        if deva_letter_re().is_match(t) {
            let cleaned = re_trim.replace_all(t, "").into_owned();
            if !cleaned.is_empty() && deva_letter_re().is_match(&cleaned) {
                out.insert(cleaned);
            }
        }
    }
    out.into_iter().collect()
}

pub fn strip_all_accents(s: &str) -> String {
    all_accents_re().replace_all(s, "").into_owned()
}

fn re_virama_trail_acc() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"((?:[क-ह]्)+)([\u{0951}\u{0952}]+)(?=$|[\s\-ऽ।॥])").unwrap())
}

pub fn fix_virama_trailing_accents(s: &str) -> String {
    re_virama_trail_acc().replace_all(s, "$2$1").into_owned()
}

pub fn strip_iast_accents_preserving_sh(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if matches!(
            ch,
            '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0304}' | '\u{0306}' | '\u{030C}' | '\u{0331}' | '\u{0341}'
        ) {
            continue;
        }
        out.push(ch);
    }
    let res: String = out
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'ā' => 'ā',
            'í' => 'i',
            'ī' => 'ī',
            'ú' => 'u',
            'ū' => 'ū',
            'é' => 'e',
            'ó' => 'o',
            'ŕ' => 'ṛ',
            'ḿ' => 'm',
            'ń' => 'n',
            'ĺ' => 'l',
            'Á' => 'A',
            'Í' => 'I',
            'Ú' => 'U',
            'É' => 'E',
            'Ó' => 'O',
            _ => c,
        })
        .collect();
    res.replace("r̥̄", "ṝ").replace("r̥", "ṛ").replace("l̥", "ḷ")
}

pub fn single_udatta_idx(marks: &[String]) -> Option<usize> {
    let mut found: Option<usize> = None;
    for (i, m) in marks.iter().enumerate() {
        if m.contains('U') || m.contains(US_UDATTA) {
            if found.is_some() {
                return None;
            }
            found = Some(i);
        }
    }
    found
}

pub fn single_svarita_idx(marks: &[String]) -> Option<usize> {
    let mut found: Option<usize> = None;
    for (i, m) in marks.iter().enumerate() {
        if m.contains('S') || m.contains(US_SVARITA) || m.contains(CL_SVARITA) {
            if found.is_some() {
                return None;
            }
            found = Some(i);
        }
    }
    found
}

pub fn apply_us_marks_to_hyph(hyph_bare: &str, marks: &[String]) -> String {
    if marks.is_empty() || marks.iter().all(|m| m.is_empty()) {
        return hyph_bare.to_string();
    }
    let mut rendered: Vec<String> = Vec::new();
    let mut idx = 0usize;
    for p in hyph_bare.split('-').filter(|p| !p.is_empty()) {
        let k = fast_syllable_count(p);
        let end = (idx + k).min(marks.len());
        let sub = if idx < marks.len() { &marks[idx..end] } else { &[] };
        idx += k;
        rendered.push(fast_apply_us_marks(p, sub));
    }
    rendered.join("-")
}

pub fn is_deva_consonant(c: char) -> bool {
    ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ'
}
pub fn is_deva_vowel(c: char) -> bool {
    matches!(
        c,
        'अ' | 'आ' | 'इ' | 'ई' | 'उ' | 'ऊ' | 'ऋ' | 'ॠ' | 'ऌ' | 'ॡ' | 'ए' | 'ऐ' | 'ओ' | 'औ'
    )
}

const ENCLITIC_8118_SET: &[&str] = &[
    "च", "वा", "ह", "उ", "इव", "स्म", "घ", "स्वित्", "ष्वित्",
    "कम्", "ईम्", "सीम्", "अह", "चित्", "चिद्",
];

fn enclitic_pronoun_rule(w: &str) -> Option<&'static str> {
    match w {
        "वाम्" | "नौ" => Some("अनुदात्तम्, पा॰ ८.१.२०"),
        "वः" | "नः" => Some("अनुदात्तम्, पा॰ ८.१.२१"),
        "ते" | "मे" => Some("अनुदात्तम्, पा॰ ८.१.२२"),
        "त्वा" | "मा" => Some("अनुदात्तम्, पा॰ ८.१.२३"),
        _ => None,
    }
}

const ANVADESHA_2432_SET: &[&str] = &[
    "अस्य", "अस्मै", "अस्मात्", "अस्मिन्", "अस्यै", "अस्याः", "अस्याम्",
    "अनेन", "अनया", "अनयोः", "अयोः", "आभ्याम्", "आभिः", "आभ्यः",
    "आसाम्", "आसु", "एभिः", "एभ्यः", "एषाम्", "एषु",
];
const ANVADESHA_2434_SET: &[&str] = &[
    "एनम्", "एनाम्", "एनत्", "एनौ", "एने", "एनान्", "एनाः", "एनानि",
    "एनेन", "एनया", "एनयोः",
];
const PHIT_410_SET: &[&str] = &[
    "त्वत्", "त्वः", "त्वम्", "त्वे", "त्वस्मै", "समः", "समम्", "समे", "समस्मै",
    "सिमः", "सिमम्", "सिमे", "सिमस्मै",
];
const UPASARGA_ADYUDATTA: &[&str] = &[
    "प्र", "परा", "अप", "सम्", "सं", "अनु", "अव", "निः", "निर्", "निस्",
    "दुः", "दुर्", "दुस्", "वि", "आ", "नि", "अधि", "अपि", "अति", "सु",
    "उत्", "उद्", "प्रति", "परि", "उप",
];
const PHIT_412_NIPATAS: &[&str] = &[
    "स्वाहा", "उत", "अथ", "अथो", "अथा", "इति", "न", "मा", "हि", "नु", "नू",
    "वै", "तु", "इत्", "इह", "अत्र", "तत्र", "यत्र", "कुत्र", "अध",
    "कथा", "यथा", "तथा", "इत्था", "सदा", "यदा", "तदा", "कदा", "अद्य",
    "सद्यः", "पुनः", "अन्तः", "बहिः", "अधः", "हन्त", "किल", "खलु", "आत्",
    "अद्धा", "ननु", "वाव", "श्वः", "ह्यः", "प्रातः", "सायम्", "मृषा", "ऋते",
    "शश्वत्", "युगपत्", "सकृत्", "सत्रा", "विना", "नाना", "मिथः", "मुहुः",
    "वषट्", "स्वधा", "वौषट्", "श्रौषट्", "अरे", "बत", "बट्", "यदि", "चेत्",
    "नेत्", "कुवित्", "कच्चित्", "जातु", "मक्षु", "आशु", "तूर्णि", "भूयः",
    "सपदि", "साकम्", "सार्धम्", "तूष्णीम्", "पृथक्", "ईषत्", "मनाक्",
    "कथम्", "कुतः", "ततः", "यतः", "अतः", "इतः", "चिरम्", "दिवा", "नक्तम्",
];
const PHIT_414_ANTODATTA: &[&str] = &[
    "एव", "एवा", "एवम्", "सह", "अधा", "सचा", "उता", "नूनम्",
];
const PANINI_5339_ASI: &[&str] = &["पुरः", "अधः", "अवः"];
const ASTATI_ADVERBS: &[&str] = &[
    "पुरस्तात्", "अधस्तात्", "अवस्तात्", "उपरिष्टात्", "पश्चात्", "परस्तात्",
];
const PHIT_318_STEMS: &[&str] = &[
    "उशीर", "दाशेर", "कपाल", "पलाल", "शैवाल", "श्यामाक", "शारीर",
    "शरीर", "शराव", "हृदय", "हिरण्य", "अरण्य", "अपत्य", "देवर",
];
const PHIT_48_STEMS: &[&str] = &[
    "तिल्य", "शिक्य", "मत्य", "कार्ष्मर्य", "धान्य", "कन्या", "राजन्य", "मनुष्य",
];
const PHIT_49_STEMS: &[&str] = &["बिल्व", "भक्ष्य", "वीर्य"];
const PHIT_26_STEMS: &[&str] = &[
    "विश्व", "सर्व", "अन्य", "अन्यतर", "इतर", "उभय", "उभ", "नेम",
    "पूर्व", "पर", "अवर", "दक्षिण", "उत्तर", "अधर", "अन्तर", "एक", "स्व",
    "कर्ण", "ओष्ठ", "अंस", "कण्ठ", "पृष्ठ",
];
const PHIT_29_STEMS: &[&str] = &["वरुण", "अर्जुन", "स्वसृ", "पीवन्", "धन्वन्", "पर्वन्"];
const PHIT_210_STEMS: &[&str] = &["एत", "हरिण", "शिति", "पृश्नि", "हरित्"];
const PHIT_215_STEMS: &[&str] = &["ग्राम", "याम", "काम", "श्याम", "धाम"];
const PANINI_61171_STEMS: &[&str] = &[
    "इदम्", "पद्", "दत्", "नस्", "मास्", "हृद्", "निश्", "अस्", "यूष्",
    "दोषन्", "यकन्", "शकन्", "उदन्", "आसन्", "अप्", "पुंस्", "रै", "दिव्", "द्यौ",
];
const PANINI_61168_STEMS: &[&str] = &[
    "वाच्", "दिश्", "दृश्", "विश्", "त्वच्", "रुच्", "शुच्", "युध्", "क्षुध्",
    "मुद्", "निज्", "स्रज्", "क्षम्", "गम्", "दम्", "जम्", "धी", "भी", "श्री",
    "भू", "नू", "गो", "नौ", "प्सु", "ऋच्", "ऊर्ज्", "इष्", "त्विष्", "द्विष्",
    "नभ्", "रप्श्", "स्पश्", "सद्", "क्षुप्", "स्तुभ्", "छुभ्", "द्य्", "ख",
    "व्रज्", "व्राज्", "प्राच्", "मृध्", "ध्रुव्", "सुव्", "गिर", "गिर्", "पुर्", "धुर्",
];
const PANINI_3259_STEMS: &[&str] = &["ऋत्विज्", "दधृज्", "दधृष्", "स्रज्", "दिश्", "उष्णिह्"];
const PANINI_61214_STEMS: &[&str] = &["ईड्य", "वन्द्य", "वर्य", "शंस्य", "दोह्य", "दुह्य"];
const VANASPATYADI_PREFIXES: &[&str] = &[
    "वनस्पत", "वनस्-पत", "वन-स्पत", "बृहस्पत", "बृहस्-पत", "बृह-स्पत",
    "शचीपत", "शची-पत", "तनूनपा", "तनू-नपा", "तनूनप्त", "तनू-नप्त", "नराशंस", "नरा-शंस", "नराशँस", "नरा-शँस",
    "शुनःशेप", "शुनः-शेप", "तन्वा", "सदसस्पत", "सदसस्-पत", "सदस-स्पत",
    "नभानेदिष्ठ", "नभा-नेदिष्ठ", "अपान्नपा", "अपां-नपा",
];
const DEVATA_DVANDVA_PREFIXES: &[&str] = &[
    "इन्द्रावरुण", "इन्द्रा-वरुण", "इन्द्राविष्ण", "इन्द्रा-विष्ण",
    "इन्द्रवायु", "इन्द्र-वायु", "इन्द्राग्नी", "इन्द्रा-ग्नी", "इन्द्रा-अग्नी",
    "इन्द्रासोम", "इन्द्रा-सोम", "इन्द्राबृहस्पत", "इन्द्रा-बृहस्पत",
    "इन्द्रापूष", "इन्द्रा-पूष", "इन्द्रापर्जन्य", "इन्द्रा-पर्जन्य",
    "मित्रावरुण", "मित्रा-वरुण", "मित्रवरुण", "मित्र-वरुण",
    "द्यावापृथिव", "द्यावा-पृथिव", "द्यावाक्षाम", "द्यावा-क्षाम",
    "द्यावाभूम", "द्यावा-भूम", "उषसानक्त", "उषासानक्त", "उषसा-नक्त", "उषासा-नक्त",
    "नक्तोषास", "नक्तो-षास", "नक्तोषस", "नक्तो-षस", "सोमारुद्र", "सोमा-रुद्र", "सोमापूष", "सोमा-पूष",
    "अग्नीषोम", "अग्नी-षोम", "अग्नी-सोम", "अग्नीवरुण", "अग्नी-वरुण",
    "अग्नाविष्ण", "अग्ना-विष्ण", "सूर्याचन्द्रम", "सूर्या-चन्द्रम",
    "वातापर्जन्य", "वाता-पर्जन्य", "शण्डामर्क", "शण्डा-मर्क",
    "शुक्रामन्थ", "शुक्रा-मन्थ", "होतापोतार", "होता-पोतार",
    "मातापितर", "मातरापितर", "माता-पितर", "मातरा-पितर",
    "पर्जन्यवात", "पर्जन्य-वात", "अहोरात्र", "अहो-रात्र",
    "इध्माबर्हि", "इध्मा-बर्हि", "अङ्गापरू", "अङ्गा-परू",
];

const PP_SUP_SUFFIXES: &[&str] = &["भिः", "भ्यः", "भ्याम्", "सु", "षु"];
const PP_TAMAP_PREFIXES: &[&str] = &["तम", "तर"];
const PP_MATUP_PREFIXES: &[&str] = &[
    "मत्", "मन्त्", "मान्", "मन्त", "मत", "मद्", "वत्", "वन्त्", "वान्", "वन्त", "वत", "वद्",
];
const PACADYAC_31134_STEMS: &[&str] = &[
    "देव", "भव", "नद", "चोर", "जर", "मर", "वर", "सर", "कर", "हर", "चर", "धर",
    "प्लव", "जव", "स्तव", "हव", "नय", "जय", "क्षय", "चय", "लय", "क्रय", "त्रय",
];
const NON_YAT_STEMS: &[&str] = &["अन्य", "स्य", "त्य", "तस्य", "यस्य", "अस्य", "कस्य", "मर्त्य", "सत्य", "नित्य"];
const CLEAR_TINANTA_ENDINGS_SLP: &[&str] = &[
    "ti", "te", "nti", "nte", "si", "se", "zi", "ze", "mi", "maH", "vaH", "masi",
    "tu", "tAm", "ntu", "ntAm", "sva", "zva", "Dvam", "Dve", "hi", "Di", "ta", "Ta",
    "tana", "Tana", "mahe", "vahe", "yAt", "yAtAm", "yAma", "yAH", "eyuH", "eran",
    "at", "an", "anta", "ata", "It", "Ita", "ItAm", "uH", "ire", "At", "An",
];

fn vidyut_krt_rule(krt: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match krt {
        "lyuw" => Some(("ल्युट्", "pre_suffix", "लिति पा॰ ६.१.१९३")),
        "Rvul" => Some(("ण्वुल्", "pre_suffix", "लिति पा॰ ६.१.१९३")),
        "Ramul" => Some(("णमुल्", "pre_suffix", "लिति पा॰ ६.१.१९३")),
        "Kal" => Some(("खल्", "pre_suffix", "लिति पा॰ ६.१.१९३")),
        "ktin" => Some(("क्तिन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "tfn" => Some(("तृन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "tumun" => Some(("तुमुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "GaY" => Some(("घञ्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "ztran" => Some(("ष्ट्रन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "manin" => Some(("मनिन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "asun" => Some(("असुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "kyun" => Some(("क्युन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "ukaY" => Some(("उकञ्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "vun" => Some(("वुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "zvun" => Some(("ष्वुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "Rvin" => Some(("ण्विन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "kvin" => Some(("क्विन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "nan" => Some(("नन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "taven" => Some(("तवेन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "tosun" => Some(("तोसुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "kasun" => Some(("कसुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७")),
        "kAnac" => Some(("कानच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "yuc" => Some(("युच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "Gurac" => Some(("घुरच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "varac" => Some(("वरच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "izRuc" => Some(("इष्णुच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "Aluc" => Some(("आलुच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "kurac" => Some(("कुरच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "ktic" => Some(("क्तिच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "aTuc" => Some(("अथुच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "Kac" => Some(("खच्", "stem_final", "चितः पा॰ ६.१.१६३")),
        "tfc" => Some(("तृच्", "stem_final", "तृच् प्रत्ययस्वरः पा॰ ३.१.३")),
        "tavyat" => Some(("तव्यत्", "svarita", "तित्स्वरितम् पा॰ ६.१.१८५")),
        "Ryat" => Some(("ण्यत्", "svarita", "तित्स्वरितम् पा॰ ६.१.१८५")),
        "yat" => Some(("यत्", "yat_or_svarita", "यतोऽनावः पा॰ ६.१.२१३")),
        "anIyar" => Some(("अनीयर्", "penult", "उपोत्तमं रिति पा॰ ६.१.२१७")),
        "kelimar" => Some(("केलिमर्", "penult", "उपोत्तमं रिति पा॰ ६.१.२१७")),
        "kta" => Some(("क्त", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३")),
        "ktavatu" => Some(("क्तवतु", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३")),
        "ktvA" => Some(("क्त्वा", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३")),
        "naN" => Some(("नङ्", "stem_final", "यजयाचयतविच्छप्रच्छरक्षो नङ् पा॰ ३.३.९०, प्रत्ययस्वरः पा॰ ३.१.३")),
        "tavya" => Some(("तव्य", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३")),
        "in" => Some(("इनि", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३")),
        "Rini" => Some(("णिनि", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३")),
        "kvasu" => Some(("क्वसु", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३")),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct UnaadiEntry {
    pub sutra_num: String,
    pub pratyay: String,
    pub mode: String,
    pub sutra_rule: String,
}

#[derive(Clone, Debug, Default)]
pub struct GrammarTables {
    pub vrsadi: HashSet<String>,
    pub unchadi: HashSet<String>,
    pub kurugarhapatadi: HashSet<String>,
    pub kratvadi: HashSet<String>,
    pub unaadi_by_stem: HashMap<String, Vec<UnaadiEntry>>,
}

fn unaadi_pratyay_accent_mode(pratyay: &str) -> Option<(&'static str, &'static str)> {
    let p = pratyay.trim();
    if p.is_empty() {
        return None;
    }
    if p.ends_with("न्") {
        return Some(("init", "नित् आद्युदात्तम् पा॰ ६.१.१९७"));
    }
    if p.ends_with("ञ्") {
        return Some(("init", "ञित् आद्युदात्तम् पा॰ ६.१.१९७"));
    }
    if p.ends_with("च्") {
        return Some(("stem_final", "चितः पा॰ ६.१.१६३"));
    }
    if p.ends_with("त्") {
        return Some(("svarita", "तित्स्वरितम् पा॰ ६.१.१८५"));
    }
    if !["प्", "ङ्", "क्", "ल्", "र्", "ट्", "ड्", "ष्", "श्"]
        .iter()
        .any(|s| p.ends_with(s))
    {
        return Some(("stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"));
    }
    None
}

fn unaadi_stem_matches_pratyay(stem: &str, pratyay: &str) -> bool {
    let slp = deva_to_slp(stem);
    let p = pratyay.trim();
    let ends: &[&str] = match p {
        "मनिन्" | "मनिण्" => &["man", "ma"],
        "कनिन्" => &["an", "van", "a"],
        "असुन्" => &["as"],
        "इसि" | "इसिन्" => &["is", "i"],
        "उसि" | "उसिन्" => &["us", "u"],
        "त्रन्" | "अत्रन्" | "ष्ट्रन्" => &["tra", "trA", "zwa", "zwra"],
        "मन्" => &["ma", "mA"],
        "क्वन्" | "वन्" => &["va", "vA"],
        "रन्" | "र" => &["ra", "rA", "la", "lA"],
        "नि" => &["ni"],
        "उति" => &["ut", "uti"],
        "ति" => &["ti"],
        "उण्" | "उन्" | "उ" => &["u", "U"],
        "तुन्" | "तु" => &["tu"],
        "तन्" | "त" => &["ta", "tA"],
        "कन्" | "क" => &["ka", "kA"],
        "इमनिच्" => &["iman", "imA"],
        _ => return false,
    };
    ends.iter().any(|e| slp.ends_with(e))
}

fn curated_unaadi() -> Vec<(&'static str, UnaadiEntry)> {
    let mk = |s: &str, p: &str, m: &str, r: &str| UnaadiEntry {
        sutra_num: s.to_string(),
        pratyay: p.to_string(),
        mode: m.to_string(),
        sutra_rule: r.to_string(),
    };
    vec![
        ("अग्नि", mk("४.५०", "नि", "stem_final", "उणा॰ ४.५० नि, प्रत्ययस्वरः पा॰ ३.१.३")),
        ("मरुत्", mk("१.९४", "उति", "stem_final", "उणा॰ १.९४ उति, प्रत्ययस्वरः पा॰ ३.१.३")),
        ("स्तोम", mk("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("सोम", mk("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("होम", mk("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("धर्म", mk("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("भाम", mk("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("अश्व", mk("१.१४९", "क्वन्", "init", "उणा॰ १.१४९ क्वन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("राजन्", mk("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("युवन्", mk("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("वृषन्", mk("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("तक्षन्", mk("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("इन्द्र", mk("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("वज्र", mk("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("अग्र", mk("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("विप्र", mk("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("ज्योतिस्", mk("२.११०", "इसिन्", "init", "उणा॰ २.११० इसिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("ब्रह्मन्", mk("४.१४५", "मनिन्", "init", "उणा॰ ४.१४५ मनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("सामन्", mk("४.१५२", "मनिन्", "init", "उणा॰ ४.१५२ मनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("आत्मन्", mk("४.१५२", "मनिण्", "stem_final", "उणा॰ ४.१५२ मनिण्, प्रत्ययस्वरः पा॰ ३.१.३")),
        ("होत्र", mk("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("यात्रा", mk("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("मात्रा", mk("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("श्रोत्र", mk("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("यशस्", mk("४.१९०", "असुन्", "init", "उणा॰ ४.१९० असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("ओजस्", mk("४.१९१", "असुन्", "init", "उणा॰ ४.१९१ असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("रेपस्", mk("४.१८९", "असुन्", "init", "उणा॰ ४.१८९ असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("मन्त्र", mk("४.१५९", "ष्ट्रन्", "init", "उणा॰ ४.१५९ ष्ट्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("नेत्र", mk("४.१५९", "ष्ट्रन्", "init", "उणा॰ ४.१५९ ष्ट्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("स्तोत्र", mk("४.१५९", "ष्ट्रन्", "init", "उणा॰ ४.१५९ ष्ट्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("क्षत्र", mk("४.१६६", "त्रन्", "init", "उणा॰ ४.१६६ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
        ("मित्र", mk("४.१६६", "त्रन्", "init", "उणा॰ ४.१६६ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")),
    ]
}

pub fn load_grammar_tables(data_dir: Option<&str>) -> GrammarTables {
    if data_dir.is_none() || data_dir == Some(ASHTADHYAYI_DATA_DIR) {
        static CACHE: OnceLock<GrammarTables> = OnceLock::new();
        return CACHE
            .get_or_init(|| load_grammar_tables_uncached(ASHTADHYAYI_DATA_DIR))
            .clone();
    }
    load_grammar_tables_uncached(data_dir.unwrap())
}

fn load_grammar_tables_uncached(data_dir: &str) -> GrammarTables {
    let mut gt = GrammarTables::default();
    let curated = curated_unaadi();
    let curated_keys: HashSet<&str> = curated.iter().map(|(k, _)| *k).collect();
    for (k, v) in curated {
        gt.unaadi_by_stem.entry(k.to_string()).or_default().push(v);
    }

    let gp_path = Path::new(data_dir).join("ganapath").join("data.txt");
    if gp_path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&gp_path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(arr) = val["data"].as_array() {
                    for g in arr {
                        let su = g["sutra"].as_str().unwrap_or("").trim();
                        let words = g["words"].as_str().unwrap_or("");
                        match su {
                            "6.1.203" => gt.vrsadi = clean_gana_tokens(words).into_iter().collect(),
                            "6.1.160" => gt.unchadi = clean_gana_tokens(words).into_iter().collect(),
                            "6.2.42" => {
                                gt.kurugarhapatadi = clean_gana_tokens(words).into_iter().collect()
                            }
                            "6.2.118" => gt.kratvadi = clean_gana_tokens(words).into_iter().collect(),
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    let un_path = Path::new(data_dir).join("unaadi").join("data.txt");
    if un_path.is_file() {
        let re_clause = Regex::new(r"[।॥]+").unwrap();
        let re_brackets = Regex::new(r"\[\[[^\]]*\]\]|<<[^>>]*>>").unwrap();
        if let Ok(raw) = std::fs::read_to_string(&un_path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(arr) = val["data"].as_array() {
                    for x in arr {
                        let ii = x["i"].as_str().unwrap_or("");
                        if ii.len() < 2 || !ii.chars().all(|c| c.is_ascii_digit()) {
                            continue;
                        }
                        let tail_num: usize = ii[1..].parse().unwrap_or(0);
                        let ch0 = ii.chars().next().unwrap();
                        let sutra_num = to_deva_num(&format!("{ch0}.{tail_num}"));
                        let pr_raw = x["pratyay"].as_str().unwrap_or("").trim();
                        if pr_raw.contains(',') || pr_raw.is_empty() {
                            continue;
                        }
                        let Some((mode, rule_suffix)) = unaadi_pratyay_accent_mode(pr_raw) else {
                            continue;
                        };
                        let sk = x["sk"].as_str().unwrap_or("");
                        for clause in re_clause.split(sk) {
                            let c = re_brackets.replace_all(clause, " ");
                            let c = c.trim();
                            if c.is_empty() {
                                continue;
                            }
                            let toks: Vec<&str> = c.split_whitespace().collect();
                            if toks.is_empty() {
                                continue;
                            }
                            let mut cand = toks[0].trim_matches(|ch| matches!(ch, ',' | ';' | ':' | '(' | ')' | ' '));
                            if cand.contains("इति") && toks.len() >= 2 {
                                cand = toks[1].trim_matches(|ch| matches!(ch, ',' | ';' | ':' | '(' | ')' | ' '));
                            }
                            if cand.is_empty() || !deva_letter_re().is_match(cand) {
                                continue;
                            }
                            let mut stem = cand.to_string();
                            let cc = cand.chars().count();
                            if cand.ends_with('ः') && cc >= 3 {
                                stem = cand.strip_suffix('ः').unwrap().to_string();
                            } else if cand.ends_with("म्") && cc >= 4 {
                                stem = cand.strip_suffix("म्").unwrap().to_string();
                            } else if cand.ends_with('ा') && matches!(pr_raw, "मनिन्" | "मनिण्" | "कनिन्") {
                                stem = format!("{}न्", cand.strip_suffix('ा').unwrap());
                            }
                            if stem.chars().count() < 2 || !unaadi_stem_matches_pratyay(&stem, pr_raw) {
                                continue;
                            }
                            if curated_keys.contains(stem.as_str()) {
                                continue;
                            }
                            let entry = UnaadiEntry {
                                sutra_num: sutra_num.clone(),
                                pratyay: pr_raw.to_string(),
                                mode: mode.to_string(),
                                sutra_rule: format!("उणा॰ {sutra_num} {pr_raw}, {rule_suffix}"),
                            };
                            let lst = gt.unaadi_by_stem.entry(stem).or_default();
                            if lst.iter().all(|e| e.sutra_num != entry.sutra_num) {
                                lst.push(entry);
                            }
                        }
                    }
                }
            }
        }
    }
    gt
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradPada {
    pub us_form: String,
    pub hyph_bare: String,
    pub clean_bare: String,
    pub marks: Vec<String>,
    pub is_pada_start: bool,
    pub has_pluta: bool,
}

fn ts_upasarga_iti(bare: &str) -> Option<&'static str> {
    match bare {
        "प्रेति" => Some("प्र᳓"),
        "उपेति" => Some("उ᳓प"),
        "समिति" => Some("स᳓म्"),
        "अवेति" => Some("अ᳓व"),
        "वीति" => Some("वि᳓"),
        "अन्विति" => Some("अ᳓नु"),
        "प्रतीति" => Some("प्र᳓ति"),
        "निरिति" => Some("निः᳓"),
        "अभीति" => Some("अभि᳓"),
        "उदिति" => Some("उ᳓त्"),
        "परीति" => Some("प᳓रि"),
        "अपेति" => Some("अ᳓प"),
        "नीति" => Some("नि᳓"),
        "अधीति" => Some("अ᳓धि"),
        "अपीति" => Some("अ᳓पि"),
        "परेति" => Some("प᳓रा"),
        "अतीति" => Some("अ᳓ति"),
        "स्विति" => Some("सु᳓"),
        "एति" => Some("आ᳓"),
        _ => None,
    }
}

fn iti_tyv_vowel(matra: &str) -> Option<&'static str> {
    match matra {
        "" => Some("अ"),
        "ा" => Some("आ"),
        "ु" => Some("उ"),
        "ू" => Some("ऊ"),
        "ृ" => Some("ऋ"),
        "ॄ" => Some("ॠ"),
        "े" => Some("ए"),
        "ै" => Some("ऐ"),
        "ो" => Some("ओ"),
        "ौ" => Some("औ"),
        _ => None,
    }
}

fn preclean_trad_pp_token(raw_tok: &str) -> String {
    static RE_BRK: OnceLock<Regex> = OnceLock::new();
    static RE_TI_I: OnceLock<Regex> = OnceLock::new();
    static RE_COL: OnceLock<Regex> = OnceLock::new();
    static RE_WS: OnceLock<Regex> = OnceLock::new();
    static RE_LNUM: OnceLock<Regex> = OnceLock::new();
    static RE_RNUM: OnceLock<Regex> = OnceLock::new();

    let mut tok = RE_BRK.get_or_init(|| Regex::new(r"\[[^\]]*\]").unwrap()).replace_all(raw_tok, "").into_owned();
    tok = tok.replace('\u{200d}', "").replace('\u{200c}', "");
    tok = tok.replace('᳡', CL_SVARITA_STR).replace('\u{1cd6}', CL_SVARITA_STR);
    tok = tok.replace("ᳫँ", "ँ").replace("ᳫं", "ं");
    tok = RE_TI_I.get_or_init(|| Regex::new(r"(ति[\u{0951}\u{0952}]+)ि").unwrap()).replace_all(&tok, "$1").into_owned();
    tok = RE_COL.get_or_init(|| Regex::new(r"([\u{0900}-\u{097f}]):").unwrap()).replace_all(&tok, "${1}ः").into_owned();
    tok = RE_WS.get_or_init(|| Regex::new(r"\s+").unwrap()).replace_all(&tok, " ").trim().to_string();
    tok = RE_LNUM.get_or_init(|| Regex::new(r"^[०-९0-9]+\s+").unwrap()).replace(&tok, "").into_owned();
    tok = RE_RNUM.get_or_init(|| Regex::new(r"\s+[०-९0-9]+$").unwrap()).replace(&tok, "").into_owned();
    tok
}

fn classical_word_to_us_marks(
    raw_word: &str,
    start_in_pracaya: bool,
    allow_non_jatya_svarita_after_l: bool,
) -> Option<Vec<String>> {
    let s = fix_virama_trailing_accents(raw_word.trim()).replace('ऽ', "").replace('-', "");
    if s.is_empty() || !deva_letter_re().is_match(&s) {
        return None;
    }
    let scanned = fast_scan_deva_marks_and_glides(&s);
    let n_syl = scanned.len();
    if n_syl == 0 {
        return None;
    }
    let mut raw_marks: Vec<&str> = Vec::with_capacity(n_syl);
    for (mks, _) in &scanned {
        let has_l = mks.contains(CL_ANUDATTA);
        let has_s = mks.contains(CL_SVARITA);
        raw_marks.push(if has_l && has_s {
            "LS"
        } else if has_l {
            "L"
        } else if has_s {
            "S"
        } else {
            ""
        });
    }
    if n_syl == 1 {
        return Some(vec![match raw_marks[0] {
            "L" => String::new(),
            "S" | "LS" => if scanned[0].1 { "S" } else { "U" }.to_string(),
            _ => if start_in_pracaya { "" } else { "U" }.to_string(),
        }]);
    }
    if raw_marks.iter().all(|&m| m == "L") {
        return Some(vec![String::new(); n_syl]);
    }
    let mut us_list: Vec<String> = Vec::with_capacity(n_syl);
    let mut in_pracaya = start_in_pracaya;
    for (idx, &mk) in raw_marks.iter().enumerate() {
        if mk == "L" {
            us_list.push(String::new());
            in_pracaya = false;
        } else if mk == "S" || mk == "LS" {
            if idx > 0 && us_list[idx - 1] == "U" {
                us_list.push(String::new());
            } else if scanned[idx].1 {
                us_list.push("S".to_string());
            } else if allow_non_jatya_svarita_after_l && idx > 0 && raw_marks[idx - 1] == "L" {
                us_list.push("U".to_string());
            } else {
                return None;
            }
            in_pracaya = true;
        } else {
            us_list.push(if in_pracaya { String::new() } else { "U".to_string() });
        }
    }
    Some(us_list)
}

fn iti_left_right_compatible(left_pre: &str, right: &str, fused_both: bool) -> bool {
    static RE_STRIP: OnceLock<Regex> = OnceLock::new();
    let re_strip = RE_STRIP.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}\u{1cd0}-\u{1cff}ऽ\-०-९0-9\s:ःँं]").unwrap());
    let lb: Vec<char> = re_strip.replace_all(left_pre, "").chars().collect();
    let rb: Vec<char> = re_strip.replace_all(right, "").chars().collect();
    if lb.is_empty() || rb.is_empty() {
        return false;
    }
    let rb_str: String = rb.iter().collect();
    if fused_both {
        if rb.len() < 2 || fast_syllable_count(&rb_str) < 2 {
            return false;
        }
        if lb.len() == 1 && rb.len() >= 3 {
            return false;
        }
        if !right.contains('-') && !right.contains('ऽ') {
            let mut rit = rb.iter();
            let mut shared = 0usize;
            for &ch in &lb {
                if rit.any(|&rc| rc == ch) {
                    shared += 1;
                }
            }
            let min_req = (lb.len().min(rb.len()) / 2).max(2);
            if shared < min_req {
                return false;
            }
        }
    } else if lb.len() == 1 && rb.len() >= 3 {
        return false;
    }
    if lb[0] == rb[0] {
        return true;
    }
    let is_v = |c: char| "अआइईउऊऋॠएऐओऔ".contains(c);
    if is_v(lb[0]) && is_v(rb[0]) {
        if lb.len() >= 2 && rb.len() >= 2 && (lb[1] == rb[1] || (rb.len() >= 3 && lb[1] == rb[2])) {
            return true;
        }
        if lb.len() == 1 && rb.len() <= 2 {
            return (matches!(lb[0], 'अ' | 'आ') && matches!(rb[0], 'अ' | 'आ') && lb[0] == rb[0])
                || (matches!(lb[0], 'इ' | 'ई') && matches!(rb[0], 'इ' | 'ई'))
                || (matches!(lb[0], 'उ' | 'ऊ') && matches!(rb[0], 'उ' | 'ऊ'));
        }
        if matches!(lb[0], 'ओ' | 'औ' | 'ए' | 'ऐ') && matches!(rb[0], 'अ' | 'आ') {
            return true;
        }
        return false;
    }
    if (lb[0] == 'व' && matches!(rb[0], 'उ' | 'ऊ' | 'ओ'))
        || (lb[0] == 'य' && matches!(rb[0], 'इ' | 'ई' | 'ए'))
    {
        return true;
    }
    if lb.len() >= 2 && rb.len() >= 2 && lb[..2] == rb[..2] {
        return true;
    }
    false
}

fn is_valid_dual_accent(hyph_bare: &str, clean_bare: &str, marks: &[String]) -> bool {
    if marks.iter().filter(|m| !m.is_empty()).count() != 2 {
        return false;
    }
    let norm_c = clean_bare.replace('ँ', "ं");
    if is_dual_accent_word(&normalize_lookup_key(&norm_c)) {
        return true;
    }
    if DEVATA_DVANDVA_PREFIXES
        .iter()
        .chain(VANASPATYADI_PREFIXES.iter())
        .any(|p| norm_c.starts_with(p) || hyph_bare.starts_with(p))
    {
        return true;
    }
    if (norm_c.ends_with("तवै") || norm_c.ends_with("तवा"))
        && !marks.first().is_none_or(|s| s.is_empty())
        && !marks.last().is_none_or(|s| s.is_empty())
    {
        return true;
    }
    false
}

fn parse_iti_right_gloss(
    right_str: &str,
    start_in_pracaya: bool,
    left_part: &str,
    is_space_iti: bool,
) -> Option<String> {
    static RE_PLUTA: OnceLock<Regex> = OnceLock::new();
    static RE_PAREN_DIG: OnceLock<Regex> = OnceLock::new();
    static RE_DIG_PUNCT: OnceLock<Regex> = OnceLock::new();
    static RE_CL_ACC: OnceLock<Regex> = OnceLock::new();
    let has_pluta = RE_PLUTA.get_or_init(|| Regex::new(r"[३3]|\([०-९0-9]+\)").unwrap()).is_match(right_str);
    let r = RE_PAREN_DIG.get_or_init(|| Regex::new(r"\([०-९0-9]+\)").unwrap()).replace_all(right_str, "");
    let r = RE_DIG_PUNCT
        .get_or_init(|| Regex::new(r"[०-९0-9\[\];,.]+").unwrap())
        .replace_all(&r, "")
        .replace('।', "")
        .replace('॥', "")
        .trim()
        .to_string();
    let r = fix_virama_trailing_accents(&r);
    if r.is_empty() || !deva_letter_re().is_match(&r) {
        return None;
    }
    if r.contains(US_UDATTA) || r.contains(US_SVARITA) {
        return Some(r.replace('ऽ', "-"));
    }
    let re_cl_acc = RE_CL_ACC.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}]").unwrap());
    if r.contains('-') {
        let parts: Vec<&str> = r.split('-').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return None;
        }
        let mut part_marks: Option<Vec<Vec<String>>> = Some(Vec::new());
        for (i, p) in parts.iter().enumerate() {
            let mut m_p = classical_word_to_us_marks(p, if i == 0 { start_in_pracaya } else { false }, true);
            if m_p.is_none() && i == 0 && start_in_pracaya {
                m_p = classical_word_to_us_marks(p, false, true);
            }
            match m_p {
                Some(mp) => part_marks.as_mut().unwrap().push(mp),
                None => {
                    part_marks = None;
                    break;
                }
            }
        }
        if let Some(mut pm) = part_marks {
            let mut marks: Vec<String> = pm.iter().flat_map(|v| v.iter().cloned()).collect();
            let hyph_bare = strip_all_accents(&r);
            let clean_bare = hyph_bare.replace('-', "");
            let mut n_acc = marks.iter().filter(|m| !m.is_empty()).count();
            if n_acc >= 2 && !has_pluta && !is_valid_dual_accent(&hyph_bare, &clean_bare, &marks) {
                let p0_has_cl = re_cl_acc.is_match(parts[0]);
                let p1_has_cl = parts[1..].iter().any(|p| re_cl_acc.is_match(p));
                let p0_acc = pm[0].iter().filter(|m| !m.is_empty()).count();
                let rest_acc: usize = pm[1..].iter().flat_map(|v| v.iter()).filter(|m| !m.is_empty()).count();
                if !p0_has_cl && p0_acc >= 1 && p1_has_cl && rest_acc == 1 {
                    pm[0] = vec![String::new(); pm[0].len()];
                    marks = pm.iter().flat_map(|v| v.iter().cloned()).collect();
                    n_acc = 1;
                }
            }
            if n_acc <= 1 || (n_acc == 2 && (has_pluta || is_valid_dual_accent(&hyph_bare, &clean_bare, &marks))) {
                if !re_cl_acc.is_match(&r) && n_acc == 1 && is_space_iti {
                    let lu = to_us_single_pauses(left_part);
                    if !lu.contains(US_UDATTA) && !lu.contains(US_SVARITA) && left_part.contains(CL_ANUDATTA) {
                        marks = vec![String::new(); marks.len()];
                    }
                }
                return Some(apply_us_marks_to_hyph(&hyph_bare, &marks));
            }
        }
    }

    let mut marks_c = classical_word_to_us_marks(&r, start_in_pracaya, true);
    if marks_c.is_none() && start_in_pracaya {
        marks_c = classical_word_to_us_marks(&r, false, true);
    }
    let marks_c = marks_c?;
    let hyph_bare = strip_all_accents(&r.replace('ऽ', "-"));
    let clean_bare = hyph_bare.replace('-', "");
    let n_acc = marks_c.iter().filter(|m| !m.is_empty()).count();
    if n_acc > 2 || (n_acc == 2 && !has_pluta && !is_valid_dual_accent(&hyph_bare, &clean_bare, &marks_c)) {
        return None;
    }
    Some(apply_us_marks_to_hyph(&hyph_bare, &marks_c))
}

fn resolve_trad_iti_gloss(raw_tok: &str) -> (String, bool) {
    static RE_ANY_ACC: OnceLock<Regex> = OnceLock::new();
    static RE_M1: OnceLock<Regex> = OnceLock::new();
    static RE_M2: OnceLock<Regex> = OnceLock::new();
    static RE_C3: OnceLock<Regex> = OnceLock::new();
    static RE_C3_US: OnceLock<Regex> = OnceLock::new();
    static RE_C3_PLAIN: OnceLock<Regex> = OnceLock::new();
    static RE_C4: OnceLock<Regex> = OnceLock::new();
    static RE_C4_US: OnceLock<Regex> = OnceLock::new();
    static RE_C4_PLAIN: OnceLock<Regex> = OnceLock::new();

    let tok = preclean_trad_pp_token(raw_tok);
    if tok.is_empty() {
        return (String::new(), false);
    }
    let bare = strip_all_accents(&tok);
    if bare == "इति" {
        return (tok, false);
    }
    let re_any_acc = RE_ANY_ACC.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}\u{1cd0}-\u{1cff}]").unwrap());
    if let Some(up_us) = ts_upasarga_iti(&bare) {
        if re_any_acc.is_match(&tok) {
            let us_check = to_us_single_pauses(&tok);
            if !us_check.contains(US_UDATTA) && !us_check.contains(US_SVARITA) && tok.contains(CL_ANUDATTA) {
                return (strip_all_accents(up_us), true);
            }
            return (up_us.to_string(), true);
        }
    }

    let re_m1 = RE_M1.get_or_init(|| {
        Regex::new(r"^(.+)(?:([\sऽ]+)इ[\u{0951}\u{0952}]*ति([\u{0951}\u{0952}]*)|([ेी])[\u{0951}\u{0952}]*ति([\u{0951}\u{0952}]*)|([क-ह])ि[\u{0951}\u{0952}]*ति([\u{0951}\u{0952}]*))\s+(\S+)$").unwrap()
    });
    if let Some(m1) = re_m1.captures(&tok) {
        let left_pre = m1.get(1).unwrap().as_str();
        let is_space_iti = m1.get(2).is_some();
        let is_fused_v = m1.get(4).is_some();
        let iti_acc = if is_space_iti {
            m1.get(3).map(|m| m.as_str()).unwrap_or("")
        } else if is_fused_v {
            m1.get(5).map(|m| m.as_str()).unwrap_or("")
        } else {
            m1.get(7).map(|m| m.as_str()).unwrap_or("")
        };
        let right = m1.get(8).unwrap().as_str();
        if iti_left_right_compatible(left_pre, right, false) {
            let start_prac = iti_acc.contains(CL_SVARITA) && !iti_acc.contains(CL_ANUDATTA);
            if let Some(us_right) = parse_iti_right_gloss(right, start_prac, left_pre, is_space_iti) {
                return (us_right, true);
            }
        }
    }

    let re_m2 = RE_M2.get_or_init(|| {
        Regex::new(r"^(.+)(?:([\sऽ]*)इ|[ेी]|[क-ह]ि)([\u{0951}\u{0952}]*)(?:त्य([ाुूृॄेैोौ]?)|ती)([ँं]?)([\u{0951}\u{0952}]*)(?:([^\s\u{0951}\u{0952}]\S*))?$").unwrap()
    });
    if let Some(m2) = re_m2.captures(&tok) {
        let left_pre = m2.get(1).unwrap().as_str();
        let sp_sep = m2.get(2).map(|m| m.as_str());
        let pre_acc = m2.get(3).map(|m| m.as_str()).unwrap_or("");
        let matra = m2.get(4).map(|m| m.as_str());
        let nasal = m2.get(5).map(|m| m.as_str()).unwrap_or("");
        let acc2 = m2.get(6).map(|m| m.as_str()).unwrap_or("");
        let right_tail = m2.get(7).map(|m| m.as_str()).unwrap_or("");
        let init_v = match matra {
            None => {
                let lb = strip_all_accents(left_pre);
                format!("{}{}", if lb.starts_with('ई') { "ई" } else { "इ" }, nasal)
            }
            Some(mt) => format!("{}{}", iti_tyv_vowel(mt).unwrap_or("अ"), nasal),
        };
        let (right, start_prac) = if acc2.contains(CL_ANUDATTA) {
            (format!("{init_v}{CL_ANUDATTA}{right_tail}"), false)
        } else if acc2.contains(CL_SVARITA) || (pre_acc.contains(CL_SVARITA) && acc2.is_empty()) {
            (format!("{init_v}{right_tail}"), true)
        } else {
            (format!("{init_v}{right_tail}"), false)
        };
        if iti_left_right_compatible(left_pre, &right, sp_sep.is_none()) {
            if let Some(us_right) = parse_iti_right_gloss(&right, start_prac, left_pre, false) {
                return (us_right, true);
            }
        }
    }

    let re_c3 = RE_C3.get_or_init(|| Regex::new(r"(?:\s+|ऽ)इ[\u{0951}\u{0952}]*ति[\u{0951}\u{0952}]*$").unwrap());
    if re_c3.is_match(&tok) {
        if re_any_acc.is_match(&tok) {
            let us = to_us_single_pauses(&tok);
            let cleaned = RE_C3_US
                .get_or_init(|| Regex::new(r"(?:\s+|ऽ)इ[\u{1cd3}\u{1cd9}]?ति[\u{1cd3}\u{1cd9}]?$").unwrap())
                .replace(&us, "")
                .trim()
                .to_string();
            return (cleaned, true);
        }
        let cleaned = RE_C3_PLAIN
            .get_or_init(|| Regex::new(r"(?:\s+|ऽ)इति$").unwrap())
            .replace(&tok, "")
            .trim()
            .to_string();
        return (cleaned, false);
    }

    let re_c4 = RE_C4.get_or_init(|| Regex::new(r"रि[\u{0951}\u{0952}]*ति[\u{0951}\u{0952}]*$").unwrap());
    if re_c4.is_match(&tok) && !tok.contains(' ') {
        if re_any_acc.is_match(&tok) {
            let us = to_us_single_pauses(&tok);
            let cleaned = RE_C4_US
                .get_or_init(|| Regex::new(r"रि[\u{1cd3}\u{1cd9}]?ति[\u{1cd3}\u{1cd9}]?$").unwrap())
                .replace(&us, "ः")
                .into_owned();
            return (cleaned, true);
        }
        let cleaned = RE_C4_PLAIN
            .get_or_init(|| Regex::new(r"रिति$").unwrap())
            .replace(&tok, "ः")
            .into_owned();
        return (cleaned, false);
    }

    (tok, false)
}

pub fn normalize_trad_pp_token(raw_tok: &str, is_pada_start: bool) -> Option<TradPada> {
    static RE_PLUTA: OnceLock<Regex> = OnceLock::new();
    static RE_PAREN_DIG: OnceLock<Regex> = OnceLock::new();
    static RE_DIG_PUNCT: OnceLock<Regex> = OnceLock::new();
    static RE_MULTI_HYPH: OnceLock<Regex> = OnceLock::new();
    let re_pluta = RE_PLUTA.get_or_init(|| Regex::new(r"[३3]|\(३\)|\(3\)").unwrap());

    let mut has_pluta = re_pluta.is_match(raw_tok);
    let (mut tok, already_us) = resolve_trad_iti_gloss(raw_tok);
    if tok.is_empty() {
        return None;
    }
    tok = tok.replace('\u{200d}', "").replace('\u{200c}', "");
    tok = tok.replace('᳡', CL_SVARITA_STR).replace('\u{1cd6}', CL_SVARITA_STR);
    tok = tok.replace("ᳫँ", "ँ").replace("ᳫं", "ं");
    has_pluta = has_pluta || re_pluta.is_match(&tok);
    tok = RE_PAREN_DIG.get_or_init(|| Regex::new(r"\([०-९0-9]+\)").unwrap()).replace_all(&tok, "").into_owned();
    tok = RE_DIG_PUNCT.get_or_init(|| Regex::new(r"[०-९0-9\[\]:;,.]+").unwrap()).replace_all(&tok, "").into_owned();
    tok = tok.replace('।', "").replace('॥', "").trim().to_string();
    tok = tok.replace('ऽ', "-");
    tok = RE_MULTI_HYPH.get_or_init(|| Regex::new(r"-{2,}").unwrap()).replace_all(&tok, "-").trim_matches('-').to_string();
    if tok.is_empty() || !deva_letter_re().is_match(&tok) {
        return None;
    }

    let hyph_bare = strip_all_accents(&tok);
    let clean_bare = hyph_bare.replace('-', "");
    if clean_bare.is_empty() || !deva_letter_re().is_match(&clean_bare) {
        return None;
    }
    let n_syl = fast_syllable_count(&clean_bare);
    if n_syl == 0 {
        return None;
    }

    if already_us || tok.contains(US_UDATTA) || tok.contains(US_SVARITA) {
        let syls = fast_scan_deva_marks_and_glides(&tok.replace('-', ""));
        if syls.len() != n_syl {
            return None;
        }
        let marks: Vec<String> = syls
            .into_iter()
            .map(|(mks, _)| {
                if mks.contains(US_UDATTA) {
                    "U".to_string()
                } else if mks.contains(US_SVARITA) {
                    "S".to_string()
                } else {
                    String::new()
                }
            })
            .collect();
        let us_form = apply_us_marks_to_hyph(&hyph_bare, &marks);
        return Some(TradPada {
            us_form,
            hyph_bare,
            clean_bare,
            marks,
            is_pada_start,
            has_pluta,
        });
    }

    tok = fix_virama_trailing_accents(&tok);
    let has_classical = tok.contains(CL_ANUDATTA) || tok.contains(CL_SVARITA);
    if !has_classical {
        if n_syl == 1 {
            let is_unamb_encl = ENCLITIC_8118_SET.contains(&clean_bare.as_str())
                || matches!(clean_bare.as_str(), "मे" | "नः" | "वः" | "त्वा" | "नौ");
            let marks = vec![if is_unamb_encl { String::new() } else { "U".to_string() }];
            let us_form = apply_us_marks_to_hyph(&hyph_bare, &marks);
            return Some(TradPada {
                us_form,
                hyph_bare,
                clean_bare,
                marks,
                is_pada_start,
                has_pluta,
            });
        }
        return None;
    }

    if let Some((_, marks, _)) = classical_padapatha_to_us(&tok.replace('-', "ऽ")) {
        if marks.len() == n_syl {
            let syls = fast_scan_deva_marks_and_glides(&clean_bare);
            let mut fixed = marks;
            for (i, m) in fixed.iter_mut().enumerate() {
                if m == "S" && i < syls.len() && !syls[i].1 {
                    *m = "U".to_string();
                }
            }
            let us_form = apply_us_marks_to_hyph(&hyph_bare, &fixed);
            return Some(TradPada {
                us_form,
                hyph_bare,
                clean_bare,
                marks: fixed,
                is_pada_start,
                has_pluta,
            });
        }
    }

    let us_try = to_us_single_pauses(&tok);
    let syls = fast_scan_deva_marks_and_glides(&us_try.replace('-', ""));
    if syls.len() != n_syl {
        return None;
    }
    let marks_f: Vec<String> = syls
        .into_iter()
        .map(|(mks, is_j)| {
            if mks.contains(US_UDATTA) {
                "U".to_string()
            } else if mks.contains(US_SVARITA) {
                if is_j { "S".to_string() } else { "U".to_string() }
            } else {
                String::new()
            }
        })
        .collect();
    let n_acc = marks_f.iter().filter(|m| !m.is_empty()).count();
    if n_acc > 2 || (n_acc == 2 && !has_pluta && !is_valid_dual_accent(&hyph_bare, &clean_bare, &marks_f)) {
        return None;
    }
    let us_form = apply_us_marks_to_hyph(&hyph_bare, &marks_f);
    Some(TradPada {
        us_form,
        hyph_bare,
        clean_bare,
        marks: marks_f,
        is_pada_start,
        has_pluta,
    })
}

pub fn parse_trad_padapatha(pp_body: &str) -> Vec<TradPada> {
    static RE_DANDA_SPLIT: OnceLock<Regex> = OnceLock::new();
    static RE_DANDA_ONLY: OnceLock<Regex> = OnceLock::new();
    static RE_STRAY_ITI: OnceLock<Regex> = OnceLock::new();

    let re_danda_split = RE_DANDA_SPLIT.get_or_init(|| Regex::new(r"[।॥]+").unwrap());
    let re_danda_only = RE_DANDA_ONLY.get_or_init(|| Regex::new(r"^[।॥]+$").unwrap());
    let re_stray_iti = RE_STRAY_ITI.get_or_init(|| {
        Regex::new(r"^इ[\u{0951}\u{0952}]*(?:ति[\u{0951}\u{0952}]*\s+\S+|(?:त्य[ाुूृॄेैोौ]?|ती)[ँं]?[\u{0951}\u{0952}]*\S+)$").unwrap()
    });

    let mut out = Vec::new();
    for line in pp_body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut chunks: Vec<&str> = Vec::new();
        let mut last = 0usize;
        for m in re_danda_split.find_iter(line) {
            if m.start() > last {
                chunks.push(&line[last..m.start()]);
            }
            chunks.push(m.as_str());
            last = m.end();
        }
        if last < line.len() {
            chunks.push(&line[last..]);
        }

        let mut merged: Vec<(String, bool)> = Vec::new();
        let mut next_is_start = true;
        let mut had_double_danda = false;
        for ch in chunks {
            let ch_s = ch.trim();
            if ch_s.is_empty() {
                continue;
            }
            if re_danda_only.is_match(ch_s) {
                if ch_s.contains('॥') {
                    next_is_start = true;
                    had_double_danda = true;
                }
                continue;
            }
            if !deva_letter_re().is_match(ch_s) {
                continue;
            }
            let ch_pre = preclean_trad_pp_token(ch_s);
            if !merged.is_empty() && !had_double_danda && re_stray_iti.is_match(&ch_pre) {
                let (prev_ch, prev_start) = merged.last().unwrap().clone();
                let cand_merged = format!("{prev_ch} {ch_s}");
                let (_, cand_is_us) = resolve_trad_iti_gloss(&cand_merged);
                if cand_is_us {
                    *merged.last_mut().unwrap() = (cand_merged, prev_start);
                    continue;
                }
            }
            merged.push((ch_s.to_string(), next_is_start));
            next_is_start = false;
            had_double_danda = false;
        }
        for (ch_s, is_start) in merged {
            if let Some(tp) = normalize_trad_pp_token(&ch_s, is_start) {
                out.push(tp);
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct VedawebMorphInfo {
    pub lemma_deva: String,
    pub is_verb: bool,
    pub is_vocative: bool,
    pub is_neuter: bool,
    pub case: String,
    pub tense: String,
    pub mood: String,
    pub voice: String,
    pub raw_feats: String,
}

pub fn parse_vedaweb_morph(file_text: &str) -> HashMap<String, Vec<VedawebMorphInfo>> {
    static RE_BLK: OnceLock<Regex> = OnceLock::new();
    static RE_ENT: OnceLock<Regex> = OnceLock::new();
    static RE_LEM_NUM: OnceLock<Regex> = OnceLock::new();
    static RE_HOM_ALIAS: OnceLock<FRegex> = OnceLock::new();

    if !file_text.contains("**Morph**") {
        return HashMap::new();
    }
    let Some(m_blk) = RE_BLK
        .get_or_init(|| Regex::new(r"(?s)\*\*Morph\*\*\s*(.*?)(?:\n_________|</details>|\z)").unwrap())
        .captures(file_text)
    else {
        return HashMap::new();
    };
    let blk = m_blk.get(1).unwrap().as_str();
    let re_ent = RE_ENT.get_or_init(|| {
        Regex::new(r"(?m)^\s*([^\s←]+)\s*←\s*([^\n(]+?)\s*\(([^)]+)\)\s*\n\s*\{([^}]*)\}").unwrap()
    });
    let re_lem_num = RE_LEM_NUM.get_or_init(|| Regex::new(r"\s*-\s*[0-9०-९]+\s*$").unwrap());
    let re_hom_alias = RE_HOM_ALIAS.get_or_init(|| {
        FRegex::new(r"ङ्(?=[कखगघ])|ञ्(?=[चछजझ])|ण्(?=[टठडढ])|न्(?=[तथदध])|म्(?=[पफबभ])").unwrap()
    });

    let mut out: HashMap<String, Vec<VedawebMorphInfo>> = HashMap::new();
    for m in re_ent.captures_iter(blk) {
        let form_clean = strip_iast_accents_preserving_sh(m.get(1).unwrap().as_str().trim());
        let lemma_raw0 = m.get(2).unwrap().as_str().trim().split('~').next().unwrap_or("").trim();
        let lemma_raw1 = lemma_raw0.trim_start_matches('√').trim_end_matches('-');
        let lemma_raw = re_lem_num.replace(lemma_raw1, "");
        let lemma_clean = strip_iast_accents_preserving_sh(&lemma_raw);
        let kind = m.get(3).unwrap().as_str().trim().to_lowercase();
        let feats = m.get(4).unwrap().as_str().trim().to_string();

        let form_deva = sanscript::transliterate(&form_clean.to_lowercase(), sanscript::Scheme::Iast, sanscript::Scheme::Devanagari)
            .replace("ळ्ह", "ढ")
            .replace('ळ', "ड");
        let lemma_deva = sanscript::transliterate(&lemma_clean.to_lowercase(), sanscript::Scheme::Iast, sanscript::Scheme::Devanagari)
            .replace("ळ्ह", "ढ")
            .replace('ळ', "ड");

        let mut feat_map: HashMap<String, String> = HashMap::new();
        for kv in feats.split(',') {
            if let Some((fk, fv)) = kv.split_once(':') {
                feat_map.insert(fk.trim().to_lowercase(), fv.trim().to_uppercase());
            }
        }
        let case = feat_map.get("case").cloned().unwrap_or_default();
        let tense = feat_map.get("tense").cloned().unwrap_or_default();
        let mood = feat_map.get("mood").cloned().unwrap_or_default();
        let voice = feat_map.get("voice").cloned().unwrap_or_default();
        let is_verb = !mood.is_empty()
            || (kind.contains("root") && case.is_empty() && (!tense.is_empty() || feat_map.contains_key("person")));
        let is_vocative = case == "VOC";
        let is_neuter = feat_map.get("gender").is_some_and(|g| g == "N");
        let info = VedawebMorphInfo {
            lemma_deva,
            is_verb,
            is_vocative,
            is_neuter,
            case,
            tense,
            mood,
            voice,
            raw_feats: feats,
        };
        let key = normalize_lookup_key(&form_deva);
        out.entry(key.clone()).or_default().push(info.clone());
        let alias = re_hom_alias.replace_all(&key, "ं").into_owned();
        if alias != key {
            out.entry(alias).or_default().push(info);
        }
    }
    out
}

fn stem_final_idx_for_stem(bare_deva: &str, n_syl: usize, stem_deva: &str) -> usize {
    if !stem_deva.is_empty() {
        let st_syl = fast_syllable_count(stem_deva);
        if stem_deva.ends_with('्') && (1..n_syl).contains(&st_syl) {
            return st_syl - 1;
        }
        if (1..=n_syl).contains(&st_syl) {
            return st_syl - 1;
        }
    }
    stem_final_syl_idx(bare_deva, n_syl)
}

pub fn norm_for_kosha(word_deva: &str) -> String {
    static RE_KANVA: OnceLock<FRegex> = OnceLock::new();
    let s = normalize_lookup_key(word_deva).replace("ळ्ह", "ढ").replace('ळ', "ड");
    RE_KANVA
        .get_or_init(|| FRegex::new(r"र्([क-ह])्\1").unwrap())
        .replace_all(&s, "र्$1")
        .into_owned()
}

fn kosha_get_deva_vyut(bare_deva: &str) -> Vec<vidyut_kosha::entries::PadaEntry<'static>> {
    let norm = norm_for_kosha(bare_deva);
    let slp = deva_to_slp(&norm);
    let mut ents = super::kosha::kosha_get_slp(&slp);
    if ents.is_empty() {
        let slp_hom = slp_anusvara_to_homorganic(&slp);
        if slp_hom != slp {
            ents = super::kosha::kosha_get_slp(&slp_hom);
        }
    }
    if ents.is_empty() && slp.ends_with('H') {
        let slp_s = format!("{}s", &slp[..slp.len() - 1]);
        ents = super::kosha::kosha_get_slp(&slp_s);
        if ents.is_empty() {
            ents = super::kosha::kosha_get_slp(&slp_anusvara_to_homorganic(&slp_s));
        }
    }
    ents
}

fn looks_vedic_tinanta_bare(bare_deva: &str) -> bool {
    let norm = norm_for_kosha(bare_deva);
    let slp = deva_to_slp(&norm);
    [
        "Ruhi", "nuhi", "Rota", "Rotu", "Roti", "Romi", "RumaH", "Rute", "Rvate",
        "masi", "tana", "Tana", "aTa", "anti", "ante", "anta", "antu", "antAm",
        "azva", "asva", "izva", "uzva", "sva", "Dve", "Dvam", "mahe", "vahe",
        "yAt", "yAtAm", "yAma", "yAH", "eyuH", "eran", "Ita", "ItAm", "tsi", "ata",
    ]
    .iter()
    .any(|e| slp.ends_with(e))
}

fn derive_vibhakti_shift(
    bare_deva: &str,
    marks: &[String],
    stems: &[String],
    vw_infos: &[VedawebMorphInfo],
) -> Option<String> {
    static RE_ANCA: OnceLock<Regex> = OnceLock::new();
    static RE_BRH: OnceLock<Regex> = OnceLock::new();
    static RE_YAN: OnceLock<Regex> = OnceLock::new();

    let u_idx = single_udatta_idx(marks)?;
    let n_syl = marks.len();
    if n_syl < 2 {
        return None;
    }
    let norm = norm_for_kosha(bare_deva);
    let slp = deva_to_slp(&norm);

    if u_idx == 0 {
        if matches!(norm.as_str(), "मम" | "तव") {
            return Some("युष्मदस्मदोर्ङसि पा॰ ६.१.२११".to_string());
        }
        if matches!(norm.as_str(), "मह्यम्" | "तुभ्यम्") {
            return Some("ङयि च पा॰ ६.१.२१२".to_string());
        }
    }
    if u_idx == n_syl - 1
        && ["AnAm", "InAm", "UnAm", "FnAm", "ARAm", "IRAm", "URAm", "FRAm"]
            .iter()
            .any(|e| slp.ends_with(e))
    {
        return Some("नामन्यतरस्याम् पा॰ ६.१.१७७".to_string());
    }
    if u_idx == n_syl - 1
        && RE_ANCA
            .get_or_init(|| {
                Regex::new(r"(?:प्रती|समी|उदी|अवा|परा|दधी|तिरश्च|सध्री|विश्वी|न्या)च(?:ा|े|ः|ि|ी|ीम्|्या|्यै|्याः|्याम्|ोः|ाम्)$").unwrap()
            })
            .is_match(&norm)
    {
        return Some("अञ्चेश्छन्दस्यसर्वनामस्थानम् पा॰ ६.१.१७०".to_string());
    }
    if u_idx == n_syl - 1
        && RE_BRH
            .get_or_init(|| {
                Regex::new(r"^(?:बृह|मह)(?:ता|ते|तः|ति|ती|तीम्|त्या|त्यै|त्याः|त्याम्|ताम्|तोः)$").unwrap()
            })
            .is_match(&norm)
    {
        return Some("शतुरनुमो नद्यजादी पा॰ ६.१.१७३".to_string());
    }

    let mut all_stems: Vec<&str> = stems.iter().map(String::as_str).collect();
    for v in vw_infos {
        if !v.lemma_deva.is_empty() {
            all_stems.push(&v.lemma_deva);
        }
    }
    let is_weak_vib = [
        "A", "e", "aH", "i", "oH", "Am", "BiH", "ByaH", "ByAm", "su", "zu", "sAm", "zAm", "nAm", "RAm",
    ]
    .iter()
    .any(|e| slp.ends_with(e));
    if is_weak_vib && u_idx == n_syl - 1 {
        if all_stems.iter().any(|st| PANINI_61171_STEMS.contains(st))
            || matches!(
                norm.as_str(),
                "आभ्याम्" | "एभिः" | "एभ्यः" | "एषाम्" | "एषु" | "आभिः" | "आभ्यः" | "आसाम्" | "आसु" | "अयोः"
                | "पदा" | "पदे" | "पदः" | "पदि" | "पद्भिः" | "पद्भ्यः" | "पत्सु"
                | "अद्भिः" | "अद्भ्यः" | "अप्सु" | "अपाम्" | "राया" | "राये" | "रायः"
                | "दिवा" | "दिवे" | "दिवः" | "दिवि" | "द्युभिः" | "द्युभ्यः" | "द्युषु"
                | "हृदा" | "हृदे" | "हृदः" | "हृदि" | "दता" | "दतः" | "मासा" | "मासः" | "पुंसा" | "पुंसः"
            )
        {
            return Some("ऊडिदम्पदाद्यप्पुम्रैद्युभ्यः पा॰ ६.१.१७१".to_string());
        }
        if all_stems.iter().any(|st| PANINI_61168_STEMS.contains(st))
            || matches!(
                norm.as_str(),
                "वाचा" | "वाचे" | "वाचः" | "वाचि" | "वाग्भिः" | "वाक्षु" | "वाचाम्"
                | "दिशा" | "दिशे" | "दिशः" | "दिशि" | "दिक्षु" | "विशा" | "विशे" | "विशः" | "विशि" | "विक्षु"
                | "धिया" | "धिये" | "धियः" | "धियि" | "धीभिः" | "धीषु" | "गवा" | "गवे" | "गवि" | "गवाम्"
                | "नावा" | "नावे" | "नावः" | "नावि" | "गिरा" | "गिरे" | "गिरः" | "गिरि" | "गीर्भिः"
                | "पुरा" | "पुरे" | "पुरः" | "पुरि" | "पूर्भिः" | "धूः" | "धुरा" | "धुरि"
                | "ऋचा" | "ऋचे" | "ऋचः" | "ऋचि" | "ऋग्भिः" | "ऊर्जा" | "ऊर्जे" | "ऊर्जः" | "इषा" | "इषे" | "इषः"
            )
        {
            return Some("सावेकाचस्तृतीयादिर्विभक्तिः पा॰ ६.१.१६८".to_string());
        }
    }

    if u_idx == n_syl - 1
        && RE_YAN
            .get_or_init(|| Regex::new(r"[क-ह]्[रवय](?:ा|े|ः|ि|ी|ै|ाम्|ोः)$").unwrap())
            .is_match(&norm)
        && (all_stems
            .iter()
            .any(|st| ["तृ", "सृ", "नु", "धू", "भू", "रु"].iter().any(|s| st.ends_with(s)))
            || [
                "त्रा", "त्रे", "त्राः", "त्री", "तन्वा", "तन्वे", "तन्वः", "तन्वि", "तन्वाम्", "धेन्वा", "धेन्वै",
            ]
            .iter()
            .any(|s| norm.ends_with(s)))
    {
        return Some("उदात्तयणो हल्पूर्वात् पा॰ ६.१.१७४".to_string());
    }
    None
}

fn derive_krdanta_svara(
    bare_deva: &str,
    marks: &[String],
    lex: &mut UnifiedVedicLexicon,
    allow_kvip_uttarapada: bool,
) -> Option<String> {
    static RE_KVIP: OnceLock<Regex> = OnceLock::new();
    static RE_LYUW: OnceLock<Regex> = OnceLock::new();
    static RE_RVUL: OnceLock<Regex> = OnceLock::new();

    let n_syl = marks.len();
    let u_idx = single_udatta_idx(marks);
    let s_idx = single_svarita_idx(marks);
    let norm = norm_for_kosha(bare_deva);

    if marks.iter().filter(|m| !m.is_empty()).count() == 2
        && (norm.ends_with("तवै") || norm.ends_with("तवा"))
        && !marks.first().is_none_or(|s| s.is_empty())
        && !marks.last().is_none_or(|s| s.is_empty())
    {
        return Some("अन्तश्च तवै युगपत् पा॰ ६.१.२००".to_string());
    }
    if u_idx == Some(0) && PANINI_61214_STEMS.iter().any(|st| norm.starts_with(st)) {
        return Some("ईडवन्दवृशंसदुहां ण्यतः पा॰ ६.१.२१४".to_string());
    }
    let stems = kosha_all_stems_deva(&norm);
    let end_idx = stem_final_syl_idx(&norm, n_syl);
    for st in &stems {
        let st_end = stem_final_idx_for_stem(&norm, n_syl, st);
        if PANINI_3259_STEMS.contains(&st.as_str()) && u_idx == Some(st_end) {
            if st == "ऋत्विज्" {
                return Some("पा॰ ३.२.५९, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९".to_string());
            }
            return Some("पा॰ ३.२.५९, प्रत्ययस्वरः पा॰ ३.१.३".to_string());
        }
        if PACADYAC_31134_STEMS.contains(&st.as_str()) && u_idx == Some(st_end) && n_syl >= 2 {
            return Some("पचाद्यच् पा॰ ३.१.१३४, चितः पा॰ ६.१.१६३".to_string());
        }
    }
    if u_idx == Some(0) && (norm.starts_with("जुष्ट") || norm.starts_with("अर्पित")) {
        return Some("जुष्टार्पिते च छन्दसि पा॰ ६.१.२०९".to_string());
    }
    if allow_kvip_uttarapada && n_syl <= 2 && u_idx == Some(end_idx) {
        let re_kvip = RE_KVIP.get_or_init(|| {
            Regex::new(r"(?:धा|दा|स्था|पा|गा|जा|या|भू|सू|नी|कृत्|जित्|विद्|वित्|सद्|हन्|घ्न|घ्नी|दः|दाः|दम्|जः|जम्|स्थः|स्थम्|गः|गम्|इत्|इज्|वाह्|वहः|वहम्|याज्|यज्|साह्|सहः|चक्ष्|दृश्|भृत्|श्रुत्|हुत्|स्तुत्|स्पृश्|मुच्|युज्|भुज्|रुध्|क्षिप्|तप्|दह्|वह्)").unwrap()
        });
        if re_kvip.is_match(&norm) {
            return Some("क्विप् / धातोः पा॰ ६.१.१६२".to_string());
        }
    }
    for (cand_m, cand_r) in derive_paninian_krdanta_and_compound_accents(&norm, lex) {
        if cand_m == marks && !cand_r.is_empty() {
            return Some(cand_r);
        }
    }
    let summary = kosha_subanta_info_full(&norm);
    if u_idx == Some(0) && n_syl >= 2 && summary.has_juhotyadi_satr {
        return Some("अभ्यस्तानामादिः पा॰ ६.१.१८९".to_string());
    }
    if summary.krt_list.is_empty() {
        return None;
    }
    let krt_prio = |k: &str| -> u8 {
        if matches!(
            k,
            "lyuw" | "Rvul" | "tfn" | "tfc" | "ktin" | "tumun" | "naN" | "anIyar"
            | "tavyat" | "Ryat" | "yat" | "ktvA" | "kta" | "ktavatu" | "manin"
            | "asun" | "ztran" | "kvasu"
        ) {
            0
        } else if matches!(k, "GaY" | "kAnac" | "yuc" | "izRuc" | "Aluc" | "varac" | "Gurac") {
            1
        } else {
            2
        }
    };
    let mut krt_sorted = summary.krt_list;
    krt_sorted.sort_by_key(|item| krt_prio(&item.1));
    let re_lyuw = RE_LYUW.get_or_init(|| Regex::new(r"[नण](?:म्|ः|े|ात्|स्य|ेन|ेण|ाय|ेषु|ानि)?$").unwrap());
    let re_rvul = RE_RVUL.get_or_init(|| Regex::new(r"क(?:ः|म्|े|ाः|ान्|स्य|ेन|ाय|ात्|ेषु)?$").unwrap());

    for (_, krt_name, st_deva, _) in krt_sorted {
        let Some((krt_deva, mode, sutra)) = vidyut_krt_rule(&krt_name) else {
            continue;
        };
        match mode {
            "init" => {
                if u_idx == Some(0) && n_syl >= 2 {
                    return Some(format!("{krt_deva} {sutra}"));
                }
            }
            "pre_suffix" => {
                if let Some(ui) = u_idx {
                    if n_syl >= 2 {
                        let st_syl = if st_deva.is_empty() { n_syl } else { fast_syllable_count(&st_deva) };
                        if krt_name == "lyuw" && re_lyuw.is_match(&norm) && ui == st_syl.saturating_sub(2) {
                            return Some(format!("{krt_deva} {sutra}"));
                        }
                        if krt_name == "Rvul" && re_rvul.is_match(&norm) && ui == st_syl.saturating_sub(2) {
                            return Some(format!("{krt_deva} {sutra}"));
                        }
                        if krt_name == "Ramul" && norm.ends_with("म्") && ui + 2 == n_syl {
                            return Some(format!("{krt_deva} {sutra}"));
                        }
                    }
                }
            }
            "stem_final" => {
                let st_end = stem_final_idx_for_stem(&norm, n_syl, &st_deva);
                if u_idx == Some(st_end) && n_syl >= 2 {
                    return Some(format!("{krt_deva} {sutra}"));
                }
            }
            "svarita" => {
                if s_idx == Some(end_idx) {
                    return Some(format!("{krt_deva} {sutra}"));
                }
                if krt_name == "tavyat" && u_idx == Some(end_idx.saturating_sub(1)) {
                    return Some("तव्य प्रत्ययस्वरः पा॰ ३.१.३".to_string());
                }
            }
            "yat_or_svarita" => {
                let st_syl = if st_deva.is_empty() { n_syl } else { fast_syllable_count(&st_deva) };
                if s_idx == Some(end_idx) {
                    return Some("यत् तित्स्वरितम् पा॰ ६.१.१८५".to_string());
                }
                if u_idx == Some(0) && st_syl == 2 && norm.find('य').is_some_and(|p| p > 0) {
                    return Some("यत् यतोऽनावः पा॰ ६.१.२१३".to_string());
                }
            }
            "penult" => {
                let st_syl = if st_deva.is_empty() { n_syl } else { fast_syllable_count(&st_deva) };
                if (u_idx == Some(st_syl.saturating_sub(2)) && norm.contains("नीय")) || norm.contains("णीय") {
                    return Some(format!("{krt_deva} {sutra}"));
                }
            }
            _ => {}
        }
    }
    None
}

fn derive_taddhita_svara(bare_deva: &str, marks: &[String]) -> Option<String> {
    static RE_ISTHA: OnceLock<Regex> = OnceLock::new();
    static RE_TVA: OnceLock<Regex> = OnceLock::new();
    static RE_MAYA: OnceLock<Regex> = OnceLock::new();
    static RE_SUP: OnceLock<Regex> = OnceLock::new();
    static RE_MAT: OnceLock<Regex> = OnceLock::new();

    let n_syl = marks.len();
    if n_syl < 2 {
        return None;
    }
    let u_idx = single_udatta_idx(marks);
    let s_idx = single_svarita_idx(marks);
    let norm = norm_for_kosha(bare_deva);
    let slp = deva_to_slp(&norm);
    let end_idx = stem_final_syl_idx(&norm, n_syl);

    if matches!(
        norm.as_str(),
        "दक्षिणेन" | "उत्तरेण" | "पूर्वेण" | "अपरेण" | "अधरेण" | "अन्तरेण"
    ) && u_idx == Some(n_syl - 2)
    {
        return Some("एनप् पा॰ ५.३.३५, प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if PANINI_5339_ASI.contains(&norm.as_str()) && u_idx == Some(n_syl - 1) {
        return Some("असि पा॰ ५.३.३९, प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if ASTATI_ADVERBS.contains(&norm.as_str()) && u_idx == Some(n_syl - 1) {
        return Some("अस्ताति प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if u_idx == Some(n_syl - 2) {
        if slp.ends_with("taH")
            && matches!(
                norm.as_str(),
                "अग्रतः" | "पृष्ठतः" | "दक्षिणतः" | "उत्तरतः" | "अभितः" | "परितः" | "उभयतः" | "सर्वतः"
                | "विश्वतः" | "मध्यतः" | "अन्ततः" | "पार्श्वतः" | "मूलतः" | "मुखतः" | "शिरस्तः" | "हृदतः"
            )
        {
            return Some("तसिल् लिति पा॰ ६.१.१९३".to_string());
        }
        if slp.ends_with("tra")
            && matches!(
                norm.as_str(),
                "विश्वत्र" | "अन्यत्र" | "सर्वत्र" | "एकत्र" | "उभयत्र" | "देवत्रा" | "मर्त्यत्रा" | "पुरुषत्रा"
            )
        {
            return Some("त्रल् लिति पा॰ ६.१.१९३".to_string());
        }
        if slp.ends_with("TA")
            && matches!(
                norm.as_str(),
                "सर्वथा" | "अन्यथा" | "उभयथा" | "विश्वथा" | "प्रत्नथा" | "पूर्वथा" | "ऋतुथा"
            )
        {
            return Some("थाल् लिति पा॰ ६.१.१९३".to_string());
        }
    }
    if u_idx == Some(0) {
        if n_syl >= 3
            && ["IyAn", "IyAMsam", "IyAMsaH", "IyasA", "Iyase", "IyasaH", "Iyasi", "IyasI", "IyaH"]
                .iter()
                .any(|e| slp.ends_with(e))
        {
            return Some("ईयसुन् नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
        }
        if n_syl >= 2
            && RE_ISTHA
                .get_or_init(|| {
                    Regex::new(r"(?:इष्ठ|एष्ठ)(?:ः|म्|े|ाः|ान्|स्य|ेन|ाय|ात्|ेषु|ा|ाम्)?$").unwrap()
                })
                .is_match(&norm)
        {
            return Some("इष्ठन् नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
        }
    }
    if u_idx == Some(end_idx)
        && n_syl >= 3
        && RE_TVA
            .get_or_init(|| Regex::new(r"त्व(?:म्|ाय|स्य|ेन|े|ात्)$").unwrap())
            .is_match(&norm)
    {
        return Some("त्व पा॰ ५.१.११९, प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if n_syl >= 3
        && RE_MAYA
            .get_or_init(|| Regex::new(r"मय(?:ः|म्|ी|ीम्|ेन|ाय|स्य|े|ाः|ान्|ानि)?$").unwrap())
            .is_match(&norm)
        && u_idx == Some(end_idx.saturating_sub(1))
    {
        return Some("मयट् प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if n_syl >= 3 {
        if let Some(m_sup) = RE_SUP
            .get_or_init(|| Regex::new(r"(तम|तर)(?:ः|म्|े|ा|ाम्|ाः|ान्|स्य|ेन|ाय|ात्|ेषु|ानि)?$").unwrap())
            .captures(&norm)
        {
            if let Some(ui) = u_idx {
                if ui < n_syl - 2 {
                    let suff = if m_sup.get(1).unwrap().as_str() == "तम" { "तमप्" } else { "तरप्" };
                    return Some(format!("{suff} पित् अनुदात्तः पा॰ ३.१.४"));
                }
            }
        }
        if RE_MAT
            .get_or_init(|| {
                Regex::new(r"(?:वन्त|मन्त|वान्|मान्|वतः|मतः|वते|मते|वता|मता|वतीः|मतीः|वतीम्|मतीम्|वती|मती|वत्सु|मत्सु|वद्भिः|मद्भिः|वद्भ्यः|मद्भ्यः|वत्|मत्)$").unwrap()
            })
            .is_match(&norm)
        {
            if let Some(ui) = u_idx {
                if ui >= n_syl - 2
                    && [
                        "vAn", "mAn", "vantaH", "mantaH", "vantam", "mantam", "vatA", "matA", "vate", "mate",
                        "vataH", "mataH", "vatI", "matI", "vatIH", "matIH", "vatIm", "matIm", "vat", "mat",
                    ]
                    .iter()
                    .any(|e| slp.ends_with(e))
                {
                    return Some(if ui == end_idx {
                        "ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६".to_string()
                    } else {
                        "मतुप् प्रत्ययस्वरः पा॰ ३.१.३".to_string()
                    });
                }
                if ui < n_syl - 2 {
                    return Some("मतुप् पित् अनुदात्तः पा॰ ३.१.४".to_string());
                }
            }
        }
    }
    if u_idx == Some(n_syl - 2)
        && n_syl >= 3
        && ["ता", "ताम्", "तया", "तायै", "तायाः", "तायाम्"]
            .iter()
            .any(|s| norm.ends_with(s))
        && !matches!(
            norm.as_str(),
            "होता" | "दाता" | "कर्ता" | "नेता" | "पोता" | "सविता" | "पिता" | "माता" | "भ्राता" | "दुहिता" | "स्वसा"
        )
        && ["देवता", "जनता", "बन्धुता", "मित्रता", "पुरुता", "वसुता", "अमृतता", "वीरता", "पुरुषता"]
            .iter()
            .any(|p| norm.starts_with(p))
    {
        return Some("तल् लिति पा॰ ६.१.१९३".to_string());
    }
    if s_idx == Some(end_idx)
        && !slp.ends_with("sya")
        && ["yaH", "yam", "yA", "ye", "yAH", "yAn", "yena", "yAya", "yAt", "yezu", "yAni"]
            .iter()
            .any(|e| slp.ends_with(e))
        && !NON_YAT_STEMS.iter().any(|st| norm.starts_with(st))
    {
        return Some("यत् तित्स्वरितम् पा॰ ६.१.१८५".to_string());
    }
    None
}

fn derive_compound_svara(
    tp: &TradPada,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
    vw_infos: &[VedawebMorphInfo],
    sub_rule: &str,
) -> Option<String> {
    static RE_SUP_TAIL: OnceLock<Regex> = OnceLock::new();
    static RE_KTA_SHAPE: OnceLock<Regex> = OnceLock::new();

    let parts: Vec<&str> = tp.hyph_bare.split('-').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let n_syl = tp.marks.len();
    let n_acc = tp.marks.iter().filter(|m| !m.is_empty()).count();
    let norm_clean = tp.clean_bare.replace('ँ', "ं");
    let last_p = parts[parts.len() - 1];

    if last_p == "इव" && parts.len() == 2 {
        let n0 = fast_syllable_count(parts[0]);
        if n_acc == 1 && n0 <= tp.marks.len() && tp.marks[..n0].iter().any(|m| !m.is_empty()) {
            return Some("इव अनुदात्तम् पा॰ ८.१.१८".to_string());
        }
        return None;
    }

    if PP_SUP_SUFFIXES.contains(&last_p) {
        if single_udatta_idx(&tp.marks) == Some(n_syl - 1) {
            if let Some(vr) = derive_vibhakti_shift(
                &tp.clean_bare,
                &tp.marks,
                &kosha_all_stems_deva(&tp.clean_bare),
                vw_infos,
            ) {
                return Some(vr);
            }
        }
        if parts.len() >= 3 {
            let left_hyph = parts[..parts.len() - 1].join("-");
            let left_clean = left_hyph.replace('-', "");
            let left_n = fast_syllable_count(&left_clean);
            if left_n < n_syl && tp.marks[left_n..].iter().all(|m| m.is_empty()) {
                let left_marks = tp.marks[..left_n].to_vec();
                let sub_tp = TradPada {
                    us_form: apply_us_marks_to_hyph(&left_hyph, &left_marks),
                    hyph_bare: left_hyph,
                    clean_bare: left_clean,
                    marks: left_marks,
                    is_pada_start: tp.is_pada_start,
                    has_pluta: tp.has_pluta,
                };
                return derive_compound_svara(&sub_tp, lex, tables, vw_infos, "");
            }
        }
        return None;
    }

    if PP_TAMAP_PREFIXES.iter().any(|px| last_p.starts_with(px)) && last_p.chars().count() <= 6 {
        let n_pre = n_syl.saturating_sub(fast_syllable_count(last_p));
        if n_acc == 1 && tp.marks[..n_pre].iter().any(|m| !m.is_empty()) {
            let suff = if last_p.starts_with("तम") { "तमप्" } else { "तरप्" };
            if parts.len() >= 3 {
                let left_hyph = parts[..parts.len() - 1].join("-");
                let left_clean = left_hyph.replace('-', "");
                let left_marks = tp.marks[..n_pre].to_vec();
                let sub_tp = TradPada {
                    us_form: apply_us_marks_to_hyph(&left_hyph, &left_marks),
                    hyph_bare: left_hyph,
                    clean_bare: left_clean,
                    marks: left_marks,
                    is_pada_start: tp.is_pada_start,
                    has_pluta: false,
                };
                if let Some(base_r) = derive_compound_svara(&sub_tp, lex, tables, vw_infos, "") {
                    return Some(format!("{base_r}; {suff} पित् अनुदात्तः पा॰ ३.१.४"));
                }
            }
            return Some(format!("{suff} पित् अनुदात्तः पा॰ ३.१.४"));
        }
    }

    if PP_MATUP_PREFIXES.iter().any(|px| last_p.starts_with(px)) && last_p.chars().count() <= 7 {
        let n_pre = n_syl.saturating_sub(fast_syllable_count(last_p));
        if let Some(ui) = single_udatta_idx(&tp.marks) {
            if ui >= n_pre {
                let left_slp = deva_to_slp(parts[parts.len() - 2]);
                if left_slp
                    .chars()
                    .last()
                    .is_some_and(|c| matches!(c, 'a' | 'i' | 'u' | 'f' | 'n' | 't' | 's' | 'H'))
                {
                    return Some("ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६".to_string());
                }
                return Some("मतुप् प्रत्ययस्वरः पा॰ ३.१.३".to_string());
            }
            return Some("मतुप् पित् अनुदात्तः पा॰ ३.१.४".to_string());
        }
    }

    if ["ताति", "तातय", "ताते", "तातौ"].iter().any(|p| last_p.starts_with(p))
        || matches!(last_p, "ता" | "ताम्" | "तया" | "तायै" | "तायाः" | "तायाम्")
    {
        let n_pre = n_syl.saturating_sub(fast_syllable_count(last_p));
        if single_udatta_idx(&tp.marks) == Some(n_pre.saturating_sub(1)) && n_pre >= 1 {
            let lbl = if last_p.starts_with("तात") { "तातिल्" } else { "तल्" };
            return Some(format!("{lbl} लिति पा॰ ६.१.१९३"));
        }
    }

    if last_p.starts_with("त्व") && last_p.chars().count() <= 5 {
        let n_pre = n_syl.saturating_sub(fast_syllable_count(last_p));
        if single_udatta_idx(&tp.marks) == Some(n_pre) {
            return Some("त्व प्रत्ययस्वरः पा॰ ३.१.३".to_string());
        }
    }

    if n_acc == 2 {
        if VANASPATYADI_PREFIXES.iter().any(|p| norm_clean.starts_with(p) || tp.hyph_bare.starts_with(p)) {
            return Some("उभे वनस्पत्यादिषु युगपत् पा॰ ६.२.१४०".to_string());
        }
        if DEVATA_DVANDVA_PREFIXES.iter().any(|p| norm_clean.starts_with(p) || tp.hyph_bare.starts_with(p)) {
            return Some("देवताद्वन्द्वे च पा॰ ६.२.१४१".to_string());
        }
        if (norm_clean.ends_with("तवै") || norm_clean.ends_with("तवा"))
            && !tp.marks.first().is_none_or(|s| s.is_empty())
            && !tp.marks.last().is_none_or(|s| s.is_empty())
        {
            return Some("अन्तश्च तवै युगपत् पा॰ ६.१.२००".to_string());
        }
        return None;
    }

    if n_acc != 1 {
        return None;
    }

    let u_idx = single_udatta_idx(&tp.marks);
    let s_idx = single_svarita_idx(&tp.marks);
    let p0 = parts[0];
    let p_rest = parts[1..].join("-");
    let p_rest_clean = p_rest.replace('-', "");
    let n0 = fast_syllable_count(p0);
    let end_idx = stem_final_syl_idx(&tp.clean_bare, n_syl);

    if UPASARGA_ADYUDATTA.contains(&p0) || p0 == "अभि" {
        let rest_norm = norm_for_kosha(&p_rest_clean);
        let rest_slp = deva_to_slp(&rest_norm);
        let rest_morph = lex.analyze_morph(&rest_norm);
        let is_vw_verb = vw_infos.iter().any(|v| v.is_verb);
        let is_clear_verb = is_vw_verb
            || (rest_morph.is_tinanta
                && (!rest_morph.is_subanta || CLEAR_TINANTA_ENDINGS_SLP.iter().any(|e| rest_slp.ends_with(e))))
            || looks_vedic_tinanta_bare(&rest_norm);
        if is_clear_verb && u_idx.is_some_and(|ui| ui >= n0) {
            let inner_marks = &tp.marks[n0..];
            for (cand_m, cand_r) in derive_paninian_tinanta_accent(&p_rest_clean, &rest_morph, "") {
                if cand_m == inner_marks && !cand_r.is_empty() {
                    let prefix = if sub_rule.is_empty() { String::new() } else { format!("{sub_rule}; ") };
                    return Some(format!(
                        "{prefix}तिङि चोदात्तवति पा॰ ८.१.७१, {}",
                        cand_r.trim_start_matches([',', ' '])
                    ));
                }
            }
            return Some(if sub_rule.is_empty() {
                "तिङि चोदात्तवति पा॰ ८.१.७१".to_string()
            } else {
                format!("{sub_rule}; तिङि चोदात्तवति पा॰ ८.१.७१")
            });
        }
    }

    if let Some(m_sup_tail) = RE_SUP_TAIL
        .get_or_init(|| Regex::new(r"(तम|तर)(?:ः|म्|े|ा|ाम्|ाः|ान्|स्य|ेन|ाय|ात्|ेषु|ानि)?$").unwrap())
        .captures(&p_rest_clean)
    {
        let st_byte = m_sup_tail.get(0).unwrap().start();
        if st_byte >= 1 {
            let base_rest = &p_rest_clean[..st_byte];
            let base_hyph = format!("{p0}-{base_rest}");
            let base_clean = base_hyph.replace('-', "");
            let base_n = fast_syllable_count(&base_clean);
            if base_n >= 1
                && base_n < n_syl
                && tp.marks[..base_n].iter().any(|m| !m.is_empty())
                && tp.marks[base_n..].iter().all(|m| m.is_empty())
            {
                let suff = if m_sup_tail.get(1).unwrap().as_str() == "तम" { "तमप्" } else { "तरप्" };
                let base_marks = tp.marks[..base_n].to_vec();
                let sub_tp = TradPada {
                    us_form: apply_us_marks_to_hyph(&base_hyph, &base_marks),
                    hyph_bare: base_hyph,
                    clean_bare: base_clean,
                    marks: base_marks,
                    is_pada_start: tp.is_pada_start,
                    has_pluta: false,
                };
                if let Some(base_r) = derive_compound_svara(&sub_tp, lex, tables, vw_infos, "") {
                    return Some(format!("{base_r}; {suff} पित् अनुदात्तः पा॰ ३.१.४"));
                }
                return Some(format!("{suff} पित् अनुदात्तः पा॰ ३.१.४"));
            }
        }
    }

    if u_idx == Some(0)
        && tables
            .kurugarhapatadi
            .iter()
            .any(|st| st.chars().count() >= 4 && norm_clean.starts_with(st.as_str()))
    {
        return Some("कुरुगार्हपतादिः पा॰ ६.२.४२".to_string());
    }

    if p0 == "अ" || p0 == "अन्" {
        if u_idx == Some(0) {
            return Some("नञ्-तत्पुरुषः पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२".to_string());
        }
        if p0 == "अ"
            && ["जर", "मर", "मित्र", "मृत"].iter().any(|x| p_rest_clean.starts_with(x))
            && u_idx == Some(n0)
        {
            return Some("नञो जरमरमित्रमृताः पा॰ ६.२.११६".to_string());
        }
        if u_idx == Some(end_idx) {
            return Some("नञ्सुभ्याम् पा॰ ६.२.१७२".to_string());
        }
    }

    if p0 == "सु" {
        if p_rest_clean.starts_with("मन") && u_idx == Some(n0) {
            return Some("सोर्मनसी अलोमोषसी पा॰ ६.२.११७".to_string());
        }
        if u_idx == Some(n0)
            && tables
                .kratvadi
                .iter()
                .any(|k| k.chars().count() >= 3 && p_rest_clean.starts_with(k.as_str()))
        {
            return Some("क्रत्वादयश्च पा॰ ६.२.११८".to_string());
        }
        if u_idx == Some(n0) {
            let kosha_st = kosha_all_stems_deva(&p_rest_clean);
            let rest_stems = if kosha_st.is_empty() {
                vec![p_rest_clean.clone()]
            } else {
                kosha_st
            };
            for rst in rest_stems {
                if fast_syllable_count(&rst) == 2 {
                    let r_hits = {
                        let s = lex.lookup_stem(&rst);
                        if s.is_empty() { lex.lookup_form(&rst) } else { s }
                    };
                    if r_hits.keys().any(|m| m.len() == 2 && m[0] == "U") {
                        return Some("आद्युदात्तं द्व्यच् छन्दसि पा॰ ६.२.११९".to_string());
                    }
                }
            }
        }
        if u_idx == Some(end_idx) {
            return Some("नञ्सुभ्याम् पा॰ ६.२.१७२".to_string());
        }
    }

    if p0 == "विश्व" && u_idx == Some(1) {
        return Some("बहुव्रीहौ विश्वं संज्ञायाम् पा॰ ६.२.१०६".to_string());
    }
    if p0 == "स" && u_idx == Some(0) {
        return Some("बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१, सहस्य सः पा॰ ६.३.८२".to_string());
    }
    if ["पति", "पते", "पत्य", "पतौ", "पती"].iter().any(|x| p_rest_clean.starts_with(x))
        && u_idx.is_some_and(|ui| ui < n0)
    {
        let p0_hits = {
            let s = lex.lookup_stem(p0);
            if s.is_empty() { lex.lookup_form(p0) } else { s }
        };
        if p0_hits.keys().any(|m| m.len() == n0 && m.as_slice() == &tp.marks[..n0]) {
            return Some("पत्यावैश्वर्ये पा॰ ६.२.१८".to_string());
        }
    }

    let is_gati = UPASARGA_ADYUDATTA.contains(&p0)
        || matches!(p0, "अभि" | "पुरः" | "तिरः" | "अस्तम्" | "नमः" | "अन्तः" | "आविः" | "प्रादुः");
    if is_gati {
        let krt_summary = kosha_subanta_info_full(&p_rest_clean);
        let re_kta = RE_KTA_SHAPE.get_or_init(|| {
            Regex::new(r"(?:त|न|ण|ढ|ष्ट|प्त|क्त|ग्ध)(?:ः|म्|े|ौ|ाः|ान्|ै|ा|ाम्|स्य|ेन|ेण|ाय|ात्|ेषु|ेभ्यः|ानाम्)?$").unwrap()
        });
        let is_kta = krt_summary.krt_list.iter().any(|(_, k, _, _)| k == "kta")
            || (re_kta.is_match(&p_rest_clean)
                && !["मान", "माण", "ष्यन्", "यन्त"].iter().any(|x| p_rest_clean.contains(x)));
        if is_kta && u_idx.is_some_and(|ui| ui < n0) {
            let expected_gati = if matches!(p0, "अभि" | "पुरः" | "तिरः" | "अस्तम्") { 1 } else { 0 };
            if u_idx == Some(expected_gati) {
                return Some("गतिरनन्तरः पा॰ ६.२.४९".to_string());
            }
        }
    }

    let rest_marks = &tp.marks[n0..];
    if rest_marks.iter().any(|m| !m.is_empty()) {
        if let Some(krt_r) = derive_krdanta_svara(&p_rest_clean, rest_marks, lex, true) {
            return Some(format!("गतिकारकोपपदात् कृत् पा॰ ६.२.१३९ ({krt_r})"));
        }
        for (cand_m, cand_r) in derive_paninian_krdanta_and_compound_accents(&tp.hyph_bare, lex) {
            if cand_m == tp.marks
                && !cand_r.is_empty()
                && (cand_r.contains("६.२.१३९") || cand_r.contains("६.२.४९") || cand_r.contains("६.२.१८"))
            {
                return Some(cand_r);
            }
        }
    }

    if u_idx.is_some_and(|ui| ui < n0) {
        let mut p0_hits = {
            let s = lex.lookup_stem(p0);
            if s.is_empty() { lex.lookup_form(p0) } else { s }
        };
        if p0_hits.is_empty() && p0.ends_with('े') && p0.chars().count() >= 2 {
            let p0_trim = p0.strip_suffix('े').unwrap();
            p0_hits = {
                let s = lex.lookup_stem(p0_trim);
                if s.is_empty() { lex.lookup_form(p0_trim) } else { s }
            };
        }
        if let Some((top_p0, _)) = p0_hits
            .iter()
            .max_by_key(|(_, counts)| counts.values().sum::<i64>())
        {
            if top_p0.len() == n0 && top_p0.as_slice() == &tp.marks[..n0] {
                if is_gati || PHIT_412_NIPATAS.contains(&p0) {
                    return Some("पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२".to_string());
                }
                return Some("बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१".to_string());
            }
        }
    }

    if u_idx == Some(n_syl - 1) {
        if let Some(vr) = derive_vibhakti_shift(
            &p_rest_clean,
            rest_marks,
            &kosha_all_stems_deva(&p_rest_clean),
            vw_infos,
        ) {
            if vr.contains("६.१.१७७") {
                return Some(vr);
            }
        }
    }

    if u_idx == Some(end_idx) {
        return Some("समासस्य पा॰ ६.१.२२३".to_string());
    }
    if s_idx.is_some_and(|si| si >= n0) {
        if let Some(krt_r) = derive_krdanta_svara(&p_rest_clean, rest_marks, lex, true) {
            return Some(format!("गतिकारकोपपदात् कृत् पा॰ ६.२.१३९ ({krt_r})"));
        }
    }
    None
}

fn derive_single_pada(
    idx: usize,
    tp: &TradPada,
    padas: &[TradPada],
    in_subordinate: bool,
    sub_rule: &str,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
    vw_map: &HashMap<String, Vec<VedawebMorphInfo>>,
    is_finite_verb_fn: &dyn Fn(usize, &mut UnifiedVedicLexicon) -> bool,
) -> Option<String> {
    let marks = &tp.marks;
    let n_syl = marks.len();
    let n_acc = marks.iter().filter(|m| !m.is_empty()).count();
    let norm = norm_for_kosha(&tp.clean_bare);
    let vw_infos = vw_map.get(&norm).map(Vec::as_slice).unwrap_or(&[]);
    let is_unaccented = n_acc == 0;

    if is_unaccented {
        if let Some(r) = enclitic_pronoun_rule(&norm) {
            return Some(r.to_string());
        }
        if ENCLITIC_8118_SET.contains(&norm.as_str()) {
            return Some("अनुदात्तम्, पा॰ ८.१.१८".to_string());
        }
        if ANVADESHA_2432_SET.contains(&norm.as_str()) {
            return Some("अन्वादेशे अनुदात्तम्, पा॰ २.४.३२".to_string());
        }
        if ANVADESHA_2434_SET.contains(&norm.as_str()) {
            return Some("अन्वादेशे अनुदात्तम्, पा॰ २.४.३४".to_string());
        }
        if PHIT_410_SET.contains(&norm.as_str()) {
            return Some("अनुदात्तम्, फि॰ ४.१०".to_string());
        }
        if norm == "यथा" && (idx + 1 == padas.len() || padas[idx + 1].is_pada_start) {
            return Some("यथेति पादान्ते अनुदात्तम्, फि॰ ४.१७".to_string());
        }
        if idx > 0
            && !tp.is_pada_start
            && norm_for_kosha(&padas[idx - 1].clean_bare) == norm
            && padas[idx - 1].marks.iter().any(|m| !m.is_empty())
        {
            return Some("आम्रेडितम् अनुदात्तम्, पा॰ ८.१.३".to_string());
        }
        if UPASARGA_ADYUDATTA.contains(&norm.as_str()) || norm == "अभि" {
            if idx + 1 < padas.len() {
                let nxt_b = norm_for_kosha(&padas[idx + 1].clean_bare);
                if UPASARGA_ADYUDATTA.contains(&nxt_b.as_str()) || nxt_b == "अभि" {
                    return Some("गतिर्गतौ अनुदात्तम्, पा॰ ८.१.७०".to_string());
                }
            }
            for j in (idx + 1)..padas.len().min(idx + 6) {
                if padas[j].is_pada_start {
                    break;
                }
                if padas[j].marks.iter().any(|m| !m.is_empty()) && is_finite_verb_fn(j, lex) {
                    return Some("तिङि चोदात्तवति अनुदात्तम्, पा॰ ८.१.७१".to_string());
                }
            }
            return Some("तिङि चोदात्तवति अनुदात्तम्, पा॰ ८.१.७१".to_string());
        }

        if !vw_infos.is_empty() {
            if vw_infos.iter().any(|v| v.is_vocative) {
                return Some("आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९".to_string());
            }
            if vw_infos.iter().any(|v| v.is_verb) {
                return Some("तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८".to_string());
            }
        }
        let sub_sum = kosha_subanta_info_full(&norm);
        let morph = lex.analyze_morph(&norm);
        if tp.hyph_bare.contains('-') && !morph.is_tinanta {
            let last_part = tp.hyph_bare.split('-').last().unwrap_or("");
            let last_sum = kosha_subanta_info_full(last_part);
            if last_sum.can_be_voc
                || ["े", "ो", "ि", "ु", "न्", "ः", "र", "त", "न", "स", "द", "प", "म", "य", "व"]
                    .iter()
                    .any(|e| last_part.ends_with(e))
            {
                return Some("आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९".to_string());
            }
        }
        if sub_sum.only_voc {
            return Some("आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९".to_string());
        }
        if morph.is_tinanta || looks_vedic_tinanta_bare(&norm) {
            if sub_sum.can_be_voc && !morph.is_tinanta {
                return Some("आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९".to_string());
            }
            return Some("तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८".to_string());
        }
        if sub_sum.can_be_voc {
            return Some("आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९".to_string());
        }
        return None;
    }

    if tp.has_pluta && n_acc == 2 {
        return Some("वाक्यस्य टेः प्लुत उदात्तः पा॰ ८.२.८२, पूर्वत्रासिद्धम् पा॰ ८.२.१".to_string());
    }

    let u_idx = single_udatta_idx(marks);
    if u_idx == Some(0) && n_syl >= 2 {
        if !vw_infos.is_empty() && vw_infos.iter().any(|v| v.is_vocative) {
            return Some("आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८".to_string());
        }
        if vw_infos.is_empty() {
            let sub_sum = kosha_subanta_info_full(&norm);
            if sub_sum.only_voc {
                return Some("आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८".to_string());
            }
            if tp.is_pada_start && tp.hyph_bare.contains('-') {
                let cparts: Vec<&str> = tp.hyph_bare.split('-').filter(|p| !p.is_empty()).collect();
                if cparts.len() >= 2 {
                    let p0_hits = {
                        let s = lex.lookup_stem(cparts[0]);
                        if s.is_empty() { lex.lookup_form(cparts[0]) } else { s }
                    };
                    let p0_non_init = !p0_hits.is_empty()
                        && p0_hits
                            .keys()
                            .all(|m| m.len() >= 2 && m[0].is_empty() && m[1..].iter().any(|x| !x.is_empty()));
                    let last_sum = kosha_subanta_info_full(cparts[cparts.len() - 1]);
                    if p0_non_init && last_sum.can_be_voc {
                        return Some("आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८".to_string());
                    }
                }
            }
            if tp.is_pada_start && sub_sum.can_be_voc {
                let stems = kosha_all_stems_deva(&norm);
                let non_init_stem = stems.iter().any(|st| {
                    lex.lookup_stem(st)
                        .keys()
                        .any(|m| m.len() >= 2 && m[0].is_empty() && m[1..].iter().any(|x| !x.is_empty()))
                });
                if non_init_stem {
                    return Some("आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८".to_string());
                }
            }
        }
    }

    if tp.hyph_bare.contains('-') {
        if let Some(comp_r) = derive_compound_svara(tp, lex, tables, vw_infos, sub_rule) {
            return Some(comp_r);
        }
    }

    let stems = kosha_all_stems_deva(&norm);
    if !vw_infos.iter().any(|v| v.is_verb) {
        if let Some(vib_r) = derive_vibhakti_shift(&norm, marks, &stems, vw_infos) {
            return Some(vib_r);
        }
    }

    let morph = lex.analyze_morph(&norm);
    let norm_slp = deva_to_slp(&norm);
    let is_verb_vw = vw_infos.iter().any(|v| v.is_verb);
    let is_verb_kosha = vw_infos.is_empty()
        && ((morph.is_tinanta
            && (!morph.is_subanta || CLEAR_TINANTA_ENDINGS_SLP.iter().any(|e| norm_slp.ends_with(e))))
            || looks_vedic_tinanta_bare(&norm));
    if (is_verb_vw || is_verb_kosha) && n_acc == 1 {
        let mut syn_tag = String::new();
        if in_subordinate && !sub_rule.is_empty() {
            syn_tag = sub_rule.to_string();
        } else if tp.is_pada_start {
            syn_tag = "पादादावनिघातः पा॰ ८.१.२८".to_string();
        } else {
            let has_ch_before = (idx.saturating_sub(5)..idx)
                .any(|j| matches!(norm_for_kosha(&padas[j].clean_bare).as_str(), "च" | "वा"));
            let has_ch_after = (idx + 1..padas.len().min(idx + 5))
                .any(|j| matches!(norm_for_kosha(&padas[j].clean_bare).as_str(), "च" | "वा"));
            if has_ch_before && has_ch_after {
                syn_tag = "चवायोगे प्रथमा पा॰ ८.१.५९".to_string();
            }
        }
        for (cand_m, cand_r) in derive_paninian_tinanta_accent(&norm, &morph, "") {
            if cand_m == *marks && !cand_r.is_empty() {
                let cr = cand_r.trim_start_matches([',', ' ']);
                return Some(if syn_tag.is_empty() {
                    cr.to_string()
                } else {
                    format!("{syn_tag}; {cr}")
                });
            }
        }
        if u_idx == Some(0)
            && norm.chars().next().is_some_and(|c| matches!(c, 'अ' | 'आ' | 'ऐ' | 'औ'))
            && vw_infos.iter().any(|v| matches!(v.tense.as_str(), "IMPF" | "AOR"))
        {
            let aug_r = if norm.starts_with('अ') {
                "लुङ्लङ्लृङ्क्ष्वडुदात्तः पा॰ ६.४.७१"
            } else {
                "आडजादीनाम् पा॰ ६.४.७२"
            };
            return Some(if syn_tag.is_empty() {
                aug_r.to_string()
            } else {
                format!("{syn_tag}; {aug_r}")
            });
        }
        if u_idx == Some(n_syl - 1) && (norm_slp.ends_with("Ruhi") || norm_slp.ends_with("nuhi")) {
            let r_hi = "तिङ् अपित् प्रत्ययस्वरः पा॰ ३.१.३";
            return Some(if syn_tag.is_empty() {
                r_hi.to_string()
            } else {
                format!("{syn_tag}; {r_hi}")
            });
        }
        if !syn_tag.is_empty() && (is_verb_vw || looks_vedic_tinanta_bare(&norm)) {
            return Some(syn_tag);
        }
    }

    if let Some(krt_r) = derive_krdanta_svara(&norm, marks, lex, false) {
        return Some(krt_r);
    }
    if let Some(tad_r) = derive_taddhita_svara(&norm, marks) {
        return Some(tad_r);
    }

    if UPASARGA_ADYUDATTA.contains(&norm.as_str()) && u_idx == Some(0) {
        return Some("उपसर्गाश्चाभिवर्जम् फि॰ ४.१३".to_string());
    }
    if norm == "अभि" && u_idx == Some(1) {
        return Some("अभिः अन्तोदात्तः फि॰ ४.१३".to_string());
    }
    if PHIT_414_ANTODATTA.contains(&norm.as_str()) && u_idx == Some(n_syl - 1) {
        return Some("एवादीनामन्तः फि॰ ४.१४".to_string());
    }
    if PHIT_412_NIPATAS.contains(&norm.as_str()) && u_idx == Some(0) {
        return Some("निपाता आद्युदात्ताः फि॰ ४.१२".to_string());
    }

    let s_idx = single_svarita_idx(marks);
    if s_idx.is_some() {
        if matches!(norm.as_str(), "स्वः" | "स्वर्" | "न्यङ्" | "न्यङ्ङ्") {
            return Some("न्यङ्स्वरौ स्वरितौ फि॰ ४.६".to_string());
        }
        let mut all_stems = stems.clone();
        for v in vw_infos {
            if !v.lemma_deva.is_empty() {
                all_stems.push(v.lemma_deva.clone());
            }
        }
        let end_idx = stem_final_syl_idx(&norm, n_syl);
        if s_idx == Some(end_idx) {
            if all_stems.iter().any(|st| PHIT_48_STEMS.contains(&st.as_str())) {
                return Some("तिल्यशिक्य...मनुष्याणामन्तः फि॰ ४.८".to_string());
            }
            if all_stems.iter().any(|st| PHIT_49_STEMS.contains(&st.as_str())) {
                return Some("बिल्वभक्ष्यवीर्याणि छन्दसि फि॰ ४.९".to_string());
            }
        }
    }

    let mut cand_stems: Vec<String> = Vec::new();
    for v in vw_infos {
        if !v.lemma_deva.is_empty() && !v.is_verb && !cand_stems.contains(&v.lemma_deva) {
            cand_stems.push(v.lemma_deva.clone());
        }
    }
    for st in stems {
        if !cand_stems.contains(&st) {
            cand_stems.push(st);
        }
    }

    for st in &cand_stems {
        let st_end = stem_final_idx_for_stem(&norm, n_syl, st);
        if u_idx == Some(0) && n_syl >= 2 && tables.vrsadi.contains(st) {
            return Some("वृषादीनां च पा॰ ६.१.२०३".to_string());
        }
        if u_idx == Some(st_end) && n_syl >= 2 && tables.unchadi.contains(st) {
            return Some("उञ्छादीनां च पा॰ ६.१.१६०".to_string());
        }
    }

    for st in &cand_stems {
        if let Some(u_entries) = tables.unaadi_by_stem.get(st) {
            let st_end = stem_final_idx_for_stem(&norm, n_syl, st);
            for ue in u_entries {
                if ue.mode == "init" && u_idx == Some(0) && n_syl >= 2 {
                    return Some(ue.sutra_rule.clone());
                }
                if ue.mode == "stem_final" && u_idx == Some(st_end) && n_syl >= 2 {
                    return Some(ue.sutra_rule.clone());
                }
                if ue.mode == "svarita" && s_idx == Some(st_end) {
                    return Some(ue.sutra_rule.clone());
                }
            }
        }
    }

    let sub_sum = kosha_subanta_info_full(&norm);
    let is_neuter = if !vw_infos.is_empty() {
        vw_infos.iter().any(|v| v.is_neuter)
    } else {
        sub_sum.is_neuter_only
    };
    if u_idx == Some(0) && n_syl >= 2 && is_neuter {
        for st in &cand_stems {
            if st.ends_with("अस्") || (st.chars().count() >= 3 && deva_to_slp(st).ends_with("as")) {
                return Some("उणा॰ ४.१८८ असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
            }
            if st.ends_with("मन्") {
                return Some("उणा॰ ४.१४४ मनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
            }
        }
    }

    if u_idx == Some(0) && n_syl >= 2 {
        for st in &cand_stems {
            if PHIT_318_STEMS.contains(&st.as_str()) {
                return Some("उशीरादिः आद्युदात्तः फि॰ ३.१८".to_string());
            }
            if PHIT_26_STEMS.contains(&st.as_str()) {
                return Some("स्वाङ्गशिटामदन्तानाम् फि॰ २.६".to_string());
            }
            if PHIT_29_STEMS.contains(&st.as_str()) {
                return Some("उनर्वन्नन्तानाम् फि॰ २.९".to_string());
            }
            if PHIT_210_STEMS.contains(&st.as_str()) {
                return Some("वर्णानां तणतिनितान्तानाम् फि॰ २.१०".to_string());
            }
            if PHIT_215_STEMS.contains(&st.as_str()) {
                return Some("ग्रामादीनां च फि॰ २.१५".to_string());
            }
        }
        if ["पञ्च", "चत्वार", "चतुर"].iter().any(|p| norm.starts_with(p)) {
            return Some("न्रः सङ्ख्यायाः फि॰ २.५".to_string());
        }
        if is_neuter && !cand_stems.iter().filter(|s| !s.is_empty()).any(|st| deva_to_slp(st).ends_with("is")) {
            return Some("नब्विषयस्यानिसन्तस्य फि॰ २.३".to_string());
        }
    }
    None
}

pub fn derive_mantra_svara_vyutpatti(
    padas: &[TradPada],
    lex: Option<&mut UnifiedVedicLexicon>,
    tables: Option<&GrammarTables>,
    vedaweb_morph: Option<&HashMap<String, Vec<VedawebMorphInfo>>>,
    context_text: &str,
    include_avyutpanna: bool,
) -> Vec<(String, Option<String>)> {
    if padas.is_empty() {
        return Vec::new();
    }
    let mut owned_lex;
    let lex_ref = match lex {
        Some(l) => l,
        None => {
            owned_lex = UnifiedVedicLexicon::load_or_build(false, false);
            &mut owned_lex
        }
    };
    let owned_tables;
    let tables_ref = match tables {
        Some(t) => t,
        None => {
            owned_tables = load_grammar_tables(None);
            &owned_tables
        }
    };
    let empty_vw = HashMap::new();
    let vw_map = vedaweb_morph.unwrap_or(&empty_vw);

    let bare_seq: Vec<String> = padas.iter().map(|p| p.clean_bare.clone()).collect();
    let mut clause_ids = Vec::with_capacity(padas.len());
    let mut cid = 0usize;
    for (i, p) in padas.iter().enumerate() {
        if i > 0 && p.is_pada_start {
            cid += 1;
        }
        clause_ids.push(cid);
    }
    let ctx_str = if context_text.is_empty() {
        bare_seq.join(" ")
    } else {
        context_text.to_string()
    };
    let empty_breaks = HashSet::new();
    let clause_ctx = detect_clause_contexts(
        &bare_seq,
        &ctx_str,
        lex_ref,
        Some(&clause_ids),
        &empty_breaks,
    );

    let is_finite_verb_fn = |idx: usize, l: &mut UnifiedVedicLexicon| -> bool {
        let b = norm_for_kosha(&padas[idx].clean_bare);
        if ENCLITIC_8118_SET.contains(&b.as_str())
            || enclitic_pronoun_rule(&b).is_some()
            || UPASARGA_ADYUDATTA.contains(&b.as_str())
            || b == "अभि"
        {
            return false;
        }
        if let Some(vw) = vw_map.get(&b) {
            return vw.iter().any(|v| v.is_verb);
        }
        let m = l.analyze_morph(&b);
        if m.is_tinanta
            && (!m.is_subanta || CLEAR_TINANTA_ENDINGS_SLP.iter().any(|e| deva_to_slp(&b).ends_with(e)))
        {
            return true;
        }
        looks_vedic_tinanta_bare(&b)
    };

    let mut results = Vec::new();
    for (i, tp) in padas.iter().enumerate() {
        let deriv = derive_single_pada(
            i,
            tp,
            padas,
            clause_ctx[i].in_subordinate,
            &clause_ctx[i].sub_rule,
            lex_ref,
            tables_ref,
            vw_map,
            &is_finite_verb_fn,
        );
        if deriv.is_some() || include_avyutpanna {
            results.push((tp.us_form.clone(), deriv));
        }
    }
    results
}

pub fn format_vyutpatti_block(entries: &[(String, Option<String>)], summary: &str) -> String {
    let lines: Vec<String> = entries
        .iter()
        .map(|(pada, rule)| match rule {
            Some(r) => format!("- {pada} ({r})"),
            None => format!("- {pada}"),
        })
        .collect();
    format!(
        "<details><summary>{summary}</summary>\n\n{}\n</details>",
        lines.join("\n")
    )
}

pub fn insert_svara_vyutpatti_in_text(
    text: &str,
    lex: Option<&mut UnifiedVedicLexicon>,
    tables: Option<&GrammarTables>,
) -> Result<(String, HashMap<String, usize>), String> {
    let mut stats: HashMap<String, usize> = [
        ("blocks_written", 0usize),
        ("padas_total", 0),
        ("padas_derived", 0),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    if !text.contains("पद-पाठः") && !text.contains("पदपाठः") {
        return Ok((text.to_string(), stats));
    }

    let mut owned_lex;
    let lex_ref = match lex {
        Some(l) => l,
        None => {
            owned_lex = UnifiedVedicLexicon::load_or_build(false, false);
            &mut owned_lex
        }
    };
    let owned_tables;
    let tables_ref = match tables {
        Some(t) => t,
        None => {
            owned_tables = load_grammar_tables(None);
            &owned_tables
        }
    };

    let vw_morph = parse_vedaweb_morph(text);
    let cmap = CharMap::new(text);
    let inc_spans: Vec<(usize, usize)> = include_seeker::get_js_include_spans(text, false, None, None, false)
        .unwrap_or_default()
        .into_iter()
        .map(|(a, b)| (cmap.byte_index(a), cmap.byte_index(b)))
        .collect();
    let in_include = |pos_b: usize| inc_spans.iter().any(|&(a, b)| a <= pos_b && pos_b < b);

    let all_details = details_common::parse_details(text, None, false, true, false, true)
        .map_err(|e| e.to_string())?;
    let live_blocks: Vec<_> = all_details
        .into_iter()
        .filter(|b| !in_include(cmap.byte_index(b.start)))
        .collect();

    let mut by_parent: HashMap<Option<usize>, Vec<_>> = HashMap::new();
    for b in &live_blocks {
        let parent = live_blocks
            .iter()
            .filter(|p| p.start < b.start && b.end <= p.end)
            .max_by_key(|p| p.start)
            .map(|p| p.start);
        by_parent.entry(parent).or_default().push(b.clone());
    }
    for lst in by_parent.values_mut() {
        lst.sort_by_key(|b| b.start);
    }

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for siblings in by_parent.values() {
        let mut primary_us_forms: Option<HashSet<String>> = None;
        let mut primary_qual: Option<String> = None;
        for (idx_s, blk) in siblings.iter().enumerate() {
            let Some(m_pp) = re_trad_pp_summary().captures(blk.title.trim()) else {
                continue;
            };
            let qual = m_pp
                .name("qual")
                .map(|m| m.as_str().trim().to_string())
                .unwrap_or_default();
            let padas = parse_trad_padapatha(&blk.body);
            if padas.is_empty() {
                continue;
            }
            let is_primary = primary_us_forms.is_none() || primary_qual.as_deref() == Some(qual.as_str());
            let mut entries = derive_mantra_svara_vyutpatti(
                &padas,
                Some(lex_ref),
                Some(tables_ref),
                Some(&vw_morph),
                &blk.body,
                true,
            );
            let target_summary = if is_primary {
                primary_us_forms = Some(
                    padas
                        .iter()
                        .map(|p| p.us_form.replace("ळ्ह", "ढ").replace('ळ', "ड"))
                        .collect(),
                );
                primary_qual = Some(qual);
                "स्वर-व्युत्पत्तिः".to_string()
            } else {
                let prim = primary_us_forms.as_ref().unwrap();
                entries.retain(|(u, _)| !prim.contains(&u.replace("ळ्ह", "ढ").replace('ळ', "ड")));
                if qual.is_empty() {
                    "स्वर-व्युत्पत्तिः".to_string()
                } else {
                    format!("स्वर-व्युत्पत्तिः - {qual}")
                }
            };

            let next_blk = siblings.get(idx_s + 1);
            let blk_end_b = cmap.byte_index(blk.end);
            let has_existing_vyut = next_blk.is_some_and(|nb| {
                let nb_start_b = cmap.byte_index(nb.start);
                re_vyutpatti_summary().is_match(nb.title.trim())
                    && text[blk_end_b..nb_start_b].trim().is_empty()
            });

            if entries.is_empty() {
                if has_existing_vyut {
                    if let Some(nb) = next_blk {
                        edits.push((blk_end_b, cmap.byte_index(nb.end), String::new()));
                    }
                }
                continue;
            }
            let new_block = format_vyutpatti_block(&entries, &target_summary);
            *stats.get_mut("blocks_written").unwrap() += 1;
            *stats.get_mut("padas_total").unwrap() += entries.len();
            *stats.get_mut("padas_derived").unwrap() += entries.iter().filter(|(_, r)| r.is_some()).count();

            if has_existing_vyut {
                if let Some(nb) = next_blk {
                    let nb_s = cmap.byte_index(nb.start);
                    let nb_e = cmap.byte_index(nb.end);
                    if &text[nb_s..nb_e] != new_block {
                        edits.push((nb_s, nb_e, new_block));
                    }
                }
            } else {
                edits.push((blk_end_b, blk_end_b, format!("\n\n{new_block}")));
            }
        }
    }

    if edits.is_empty() {
        return Ok((text.to_string(), stats));
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut out = text.to_string();
    for (s, e, rep) in edits {
        out.replace_range(s..e, &rep);
    }
    if !include_seeker::has_balanced_tags(&out, false, false) {
        return Err("Tag imbalance after inserting स्वर-व्युत्पत्तिः blocks".to_string());
    }
    Ok((out, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_iast_accents_preserving_sh() {
        assert_eq!(strip_iast_accents_preserving_sh("śútudri"), "śutudri");
        assert_eq!(strip_iast_accents_preserving_sh("śr̥ṇuhí"), "śṛṇuhi");
        assert_eq!(strip_iast_accents_preserving_sh("agním"), "agnim");
        assert_eq!(strip_iast_accents_preserving_sh("Śākala"), "Śākala");
    }

    #[test]
    fn test_to_deva_num() {
        assert_eq!(to_deva_num("4.50"), "४.५०");
    }

    #[test]
    fn test_apply_us_marks() {
        let marks = vec!["U".to_string(), "".to_string()];
        assert_eq!(apply_us_marks_to_hyph("अग्नि", &marks), "अ᳓ग्नि");
        let hmarks = vec!["".to_string(), "".to_string(), "".to_string(), "U".to_string()];
        assert_eq!(apply_us_marks_to_hyph("सम्-धुवानाः", &hmarks), "सम्-धुवानाः᳓");
    }

    #[test]
    fn test_unmarked_monosyllable_maa_vs_enclitics() {
        let tp_prohib = normalize_trad_pp_token("मा", false).unwrap();
        assert_eq!(tp_prohib.us_form, "मा᳓");
        let tp_encl = normalize_trad_pp_token("मा॒", false).unwrap();
        assert_eq!(tp_encl.us_form, "मा");
        let tp_cha = normalize_trad_pp_token("च", false).unwrap();
        assert_eq!(tp_cha.us_form, "च");
    }

    #[test]
    fn test_iti_glosses_pracaya_taittiriya_and_pragrhya() {
        let cases = [
            ("स॒न्धु॒वा॒ना इति॑ सम्-धु॒वा॒नाः", "सम्-धुवानाः᳓"),
            ("सव्ँ॒वर॑ण॒ इति॑ सम्-वर॑णे", "सम्-व᳓रणे"),
            ("स॒प॒त्न॒हेति॑ सपत्न-हा", "सपत्न-हा᳓"),
            ("गो॒पामिति॑ गो-पाम्", "गो-पा᳓म्"),
            ("पु॒रोहि॑त॒मिति॑ पु॒रः-हि॒त॒म्", "पुरः᳓-हितम्"),
            ("र॒त्न॒धात॑म॒मिति॑ रत्न-धात॑मम्", "रत्न-धा᳓तमम्"),
            ("प्रोक्षि॑त॒ इति॒ प्र-उक्षि॑तः", "प्र-उ᳓क्षितः"),
            ("सो॒मा॒रौ॒द्रमिति॒ सोमा-रौ॒द्रम्", "सोमा-रौद्र᳓म्"),
            ("पृ॒त्स्विति॑ पृत्-सु", "पृत्-सु᳓"),
            ("अ॒प्स्वित्य॑प्-सु", "अप्-सु᳓"),
            ("स॒प॒त्न॒हेति॑ सपत्न॒ऽहा", "सपत्न-हा᳓"),
            ("विभृ॑त॒मिति॒ विऽभृ॑तम्", "वि᳓-भृतम्"),
            ("उ॒प॒स॒त्तेत्यु॑पऽस॒त्ता", "उप-सत्ता᳓"),
            ("उ॒प॒चि॒न्वन्तीत्यु॑प-चि॒न्वन्ति॑", "उप-चिन्व᳓न्ति"),
            ("अ॒ध्येतीत्य॑धि-एति॑", "अधि-ए᳓ति"),
            ("अँ॒हो॒मुच॒मित्यँ॑हः-मुच॑म्", "अँहः-मु᳓चम्"),
            ("उ॒द्गी॒थ इ॑त्युत्-गी॒थः", "उत्-गीथः᳓"),
            ("सम॑ष्ट्या॒ इति॒ सम्-अ॑ष्ट्यै", "स᳓म्-अष्ट्यै"),
            ("द्या॒वा॒पृ॒थि॒वी॒ इति॑", "द्यावापृथिवी"),
            ("स॒वि॒त॒रिति॑", "सवितः"),
            ("ए॒ति॒", "आ"),
            ("ऊं॒ इति॑", "ऊं"),
            ("ऊँ॒ऽइत्यूँ॑", "ऊँ"),
            ("आ॒व॒रित्या॑वः", "आवः"),
            ("क॒रिति॑ कः", "कः"),
            ("जा॒त॒वे॒द॒ इति॑ जात-वे॒दः॒", "जात-वेदः"),
            ("सु॒क्र॒तो॒ इति॑ सु-क्र॒तो॒", "सु-क्रतो"),
            ("म॒घ॒व॒न्निति॑ मघऽवन्", "मघ-वन्"),
            ("सु॒यमा॒निति॑ सु-यमान्॑", "सु-य᳓मान्"),
            ("म॒नु॒ष्यान्॑", "मनुष्या᳙न्"),
            ("वि॒स्था इति॑ वि॒ऽस्था:", "वि-स्थाः᳓"),
            ("स्व॒रिति॒ स्वः᳙", "स्वः᳙"),
            ("तनू॒नपा॒दिति॒ तनू॑-नपा॑त्", "त᳓नू-न᳓पात्"),
            ("नक्तो॒षसा॑", "न᳓क्तोष᳓सा"),
            ("आ॒दि॒त्याः", "आदित्याः᳓"),
            ("आ॒दि॒त्येभ्यः॑", "आदित्ये᳓भ्यः"),
            ("सम्ऽइ॑तिः", "स᳓म्-इतिः"),
        ];
        for (raw, expected) in cases {
            let tp = normalize_trad_pp_token(raw, false).unwrap_or_else(|| panic!("dropped {raw:?}"));
            assert_eq!(tp.us_form, expected, "for {raw:?}");
        }
    }

    #[test]
    fn test_parse_trad_padapatha_rejoins_stray_danda_iti() {
        let pp = "उ॒प॒मा । इत्यु॑प॒माः । वि॒ष्ठा इति॑ वि-स्थाः ।";
        let padas = parse_trad_padapatha(pp);
        let forms: Vec<&str> = padas.iter().map(|p| p.us_form.as_str()).collect();
        assert_eq!(forms, vec!["उपमाः᳓", "वि-स्थाः᳓"]);
    }

    #[test]
    fn test_vyutpatti_rv_1_1_1_and_avyutpanna_when_local_data_available() {
        if !super::super::shatapatha_solver::default_data_available(None, None)
            || !super::super::kosha::vidyut_kosha_available()
        {
            return;
        }
        let mut lex = UnifiedVedicLexicon::load_or_build(false, false);
        let tables = load_grammar_tables(None);

        let pp = "अ॒ग्निम् । ई॒ळे॒ । पु॒रःऽहि॑तम् । य॒ज्ञस्य॑ । दे॒वम् । ऋ॒त्विज॑म् ।\nहोता॑रम् । र॒त्न॒ऽधात॑मम् ॥";
        let vw_txt = "\n**Morph**\nagnim ← agní- (nominal stem)\n{case:ACC, gender:M, number:SG}\n\nīḷe ← √īḍ- ~ √īḷ- (root)\n{number:SG, person:1, mood:IND, tense:PRS, voice:MED}\n";
        let padas = parse_trad_padapatha(pp);
        let vw = parse_vedaweb_morph(vw_txt);
        let entries = derive_mantra_svara_vyutpatti(&padas, Some(&mut lex), Some(&tables), Some(&vw), "", true);
        assert_eq!(entries.len(), 8);
        let by_p: HashMap<String, Option<String>> = entries.into_iter().collect();
        assert!(by_p["अग्नि᳓म्"].as_deref().unwrap_or("").contains("उणा॰ ४.५०"));
        assert!(by_p["ईळे"].as_deref().unwrap_or("").contains("८.१.२८"));
        assert!(by_p["पुरः᳓-हितम्"].as_deref().unwrap_or("").contains("६.२.४९"));
        assert!(by_p["यज्ञ᳓स्य"].as_deref().unwrap_or("").contains("३.३.९०"));
        assert!(by_p["देव᳓म्"].as_deref().unwrap_or("").contains("३.१.१३४"));
        assert!(by_p["ऋत्वि᳓जम्"].as_deref().unwrap_or("").contains("३.२.५९"));
        assert!(by_p["हो᳓तारम्"].as_deref().unwrap_or("").contains("६.१.१९७"));
        let rdh = by_p["रत्न-धा᳓तमम्"].as_deref().unwrap_or("");
        assert!(rdh.contains("६.२.१३९") && rdh.contains("३.१.४"));

        let md = "<details><summary>पद-पाठः</summary>\n\nइ॒मम् । मे॒ । ग॒ङ्गे॒ । स्तोम॑म् । सच॑त ।\n</details>";
        let (out, st) = insert_svara_vyutpatti_in_text(md, Some(&mut lex), Some(&tables)).unwrap();
        assert_eq!(st["blocks_written"], 1);
        assert!(out.contains("- इम᳓म्\n"));
        assert!(out.contains("- मे (अनुदात्तम्, पा॰ ८.१.२२)"));
        assert!(out.contains("- स्तो᳓मम् (उणा॰ १.१३७"));
        let (out2, _) = insert_svara_vyutpatti_in_text(&out, Some(&mut lex), Some(&tables)).unwrap();
        assert_eq!(out2, out);
    }
}
