//! Deterministic Śatapatha Brāhmaṇa (Mādhyandina) Padapāṭha + US-Accent Solver.

pub mod candidates;
pub mod lexicon;
pub mod splitter;
pub mod viterbi;

pub use candidates::*;
pub use lexicon::*;
pub use splitter::*;
pub use viterbi::*;

use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

use crate::sanskrit::accent::reconciler::{
    apply_marks_to_token, syllables_with_marks, PadapathaItem,
};
use crate::sanskrit::accent::sandhi_check;
use crate::sanskrit::accent::shatapatha::{
    extract_sb_syllables as sb_extract, SbAuditReport, SbSyllable,
};

pub const US_UDATTA: char = '\u{1CD3}';
pub const US_SVARITA: char = '\u{1CD9}';

pub const DEFAULT_DICT_ROOT: &str = "/home/vvasuki/gitland/indic-dict/dicts";
pub const DEFAULT_SB_M_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH";
pub const DEFAULT_VS_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH";
pub const DEFAULT_VS_M_DIR: &str = DEFAULT_VS_DIR;
pub const DEFAULT_VS_K_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/saMhitA";
pub const DEFAULT_TB_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/sarva-prastutiH";

pub fn default_data_available(dict_root: Option<&str>, vs_dir: Option<&str>) -> bool {
    let dr = dict_root.unwrap_or(DEFAULT_DICT_ROOT);
    let vs = vs_dir.unwrap_or(DEFAULT_VS_DIR);
    let padasvara = [
        "stardict-sanskrit-kAvya/rv-padasvara-dev/rv-padasvara-dev.babylon",
        "stardict-sanskrit-kAvya/kyv-ts-padasvara/kyv-ts-padasvara.babylon",
        "stardict-sanskrit-kAvya/av-padasvara/av-padasvara.babylon",
    ];
    std::path::Path::new(vs).is_dir()
        && padasvara
            .iter()
            .all(|rel| std::path::Path::new(dr).join(rel).is_file())
}

pub fn upasarga_slp_to_deva(slp: &str) -> Option<&'static str> {
    match slp {
        "pra" => Some("प्र"),
        "parA" => Some("परा"),
        "apa" => Some("अप"),
        "sam" => Some("सम्"),
        "anu" => Some("अनु"),
        "ava" => Some("अव"),
        "nis" | "nir" | "niH" => Some("निः"),
        "dus" | "dur" | "duH" => Some("दुः"),
        "vi" => Some("वि"),
        "A" | "AN" => Some("आ"),
        "ni" => Some("नि"),
        "aDi" => Some("अधि"),
        "api" => Some("अपि"),
        "ati" => Some("अति"),
        "su" => Some("सु"),
        "ut" | "ud" => Some("उत्"),
        "aBi" => Some("अभि"),
        "prati" => Some("प्रति"),
        "pari" => Some("परि"),
        "upa" => Some("उप"),
        _ => None,
    }
}

pub fn upasarga_accent_marks(deva: &str) -> Option<&'static [&'static str]> {
    match deva {
        "प्र" | "सम्" | "सं" | "निः" | "निस्" | "निर्" | "दुः" | "दुस्" | "दुर्" | "वि" | "आ"
        | "नि" | "सु" | "उत्" | "उद्" => Some(&["U"]),
        "परा" | "अभि" => Some(&["", "U"]),
        "अप" | "अनु" | "अव" | "अधि" | "अपि" | "अति" | "प्रति" | "परि" | "उप" => {
            Some(&["U", ""])
        }
        _ => None,
    }
}

pub fn is_upasarga_deva(deva: &str) -> bool {
    upasarga_accent_marks(deva).is_some()
}

pub fn always_anudatta_enclitics() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "च", "मे", "त्वा", "नः", "णः", "वः", "ह", "स्म", "उ", "इव", "चन", "चित्", "समह",
        ]
        .into_iter()
        .collect()
    })
}

pub fn ambiguous_enclitic_accent(deva: &str) -> Option<&'static [&'static str]> {
    match deva {
        "वा" | "ते" | "मा" | "वाम्" | "नौ" | "त्वाम्" => Some(&["U"]),
        _ => None,
    }
}

pub fn anvadesha_2432() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "अस्य", "अस्मै", "अस्मात्", "अस्मिन्", "अस्याः", "अस्यै", "अस्याम्", "अनेन", "अनया",
            "अयोः", "अनयोः", "आभ्याम्", "एभिः", "एभ्यः", "एषाम्", "एषु", "आभिः", "आभ्यः",
            "आसाम्", "आसु",
        ]
        .into_iter()
        .collect()
    })
}

pub fn anvadesha_2434() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "एनम्", "एनाम्", "एनत्", "एनौ", "एने", "एनान्", "एनाः", "एनानि", "एनेन", "एनया",
            "एनयोः",
        ]
        .into_iter()
        .collect()
    })
}

pub fn yad_vrtta_triggers() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "यः", "या", "यत्", "यद्", "यम्", "याम्", "येन", "यया", "यस्मै", "यस्यै", "यस्मात्",
            "यस्याः", "यस्य", "यस्मिन्", "यस्याम्", "यौ", "ये", "याः", "यान्", "यानि", "यैः",
            "याभिः", "येभिः", "याभ्याम्", "येभ्यः", "याभ्यः", "येषाम्", "यासाम्", "येषु", "यासु",
            "ययोः", "यत्र", "यदा", "यथा", "यावत्", "यतः", "यति", "यर्हि", "यथैव", "यथावित्",
            "यादृशः", "यादृशम्",
        ]
        .into_iter()
        .collect()
    })
}

pub fn nipata_8130_triggers() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        ["यदि", "नेत्", "चेत्", "कुवित्", "हन्त", "कच्चित्"]
            .into_iter()
            .collect()
    })
}

pub fn hi_8134_triggers() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["हि"].into_iter().collect())
}

pub fn correlative_stops() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "तत्", "तद्", "सः", "स", "सा", "ते", "ताः", "तानि", "तत्र", "तदा", "तथा", "तस्मात्",
            "तेन", "तम्", "ताम्", "तस्मिन्", "तस्य", "तस्मै", "तान्", "ताभिः", "तैः", "ततः",
            "अथ", "अथो", "तर्हि", "तावत्", "एवम्",
        ]
        .into_iter()
        .collect()
    })
}

pub const DUAL_ACCENT_STEMS: &[&str] = &[
    "बृहस्पति", "बृहस्पत", "ब्रह्मणस्पति", "ब्रह्मणस्पत", "वाचस्पति", "वाचस्पत", "शचीपति",
    "शचीपत", "वनस्पति", "वनस्पत", "सदसस्पति", "जगतस्पति", "रायस्पोष", "नराशंस", "तनूनपात्",
    "द्यावा", "मित्रावरुण", "इन्द्रावरुण", "इन्द्राग्नी", "इन्द्राविष्णू", "इन्द्राबृहस्पती",
    "इन्द्रासोमा", "अग्नीषोम", "सोमारुद्र", "अहोरात्र", "परिधातवै", "उषासानक्ता", "नक्तोषासा",
    "नाभानेदिष्ठ", "शुनश्शेप", "शुनासीर", "यातवै", "वोढवे", "हन्तवै", "अनुएतवै", "अन्वेतवै",
    "अभिचरितवै", "अग्नाविष्णू", "अग्नीवरुण", "शण्डामर्क", "शुक्रामन्थिन", "बम्बाविश्ववयस",
    "अङ्गापरूंषि", "इध्माबर्हि", "सत्यराजान्",
];

pub fn sb_function_words_slp() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "saH", "sA", "tat", "tam", "tAm", "tena", "tayA", "tasmE", "tasyE", "tasmAt",
            "tasyAH", "tasya", "tasmin", "tasyAm", "tO", "te", "tAH", "tAn", "tAni", "tEH",
            "tABiH", "teByaH", "tAByaH", "tezAm", "tAsAm", "tezu", "tAsu", "tayoH",
            "yaH", "yA", "yat", "yam", "yAm", "yena", "yayA", "yasmE", "yasyE", "yasmAt",
            "yasyAH", "yasya", "yasmin", "yasyAm", "yO", "ye", "yAH", "yAn", "yAni", "yEH",
            "yABiH", "yeByaH", "yAByaH", "yezAm", "yAsAm", "yezu", "yAsu", "yayoH",
            "ezaH", "ezA", "etat", "etam", "etAm", "etena", "etayA", "etasmE", "etasmAt",
            "etasya", "etasmin", "etO", "ete", "etAH", "etAn", "etAni", "etEH", "etABiH",
            "eteByaH", "etezAm", "etezu", "etayoH",
            "ayam", "iyam", "idam", "imam", "imAm", "anena", "anayA", "asmE", "asyE",
            "asmAt", "asyAH", "asya", "asmin", "asyAm", "imO", "ime", "imAH", "imAn",
            "imAni", "eBiH", "ABiH", "eByaH", "AByaH", "ezAm", "AsAm", "ezu", "Asu",
            "enam", "enAm", "enat", "enO", "ene", "enAn", "enAH", "enAni", "enena", "enayA",
            "aham", "mAm", "mA", "mayA", "mahyam", "me", "mat", "mama", "mayi", "vayam",
            "asmAn", "naH", "asmABiH", "asmaByam", "asmAkam", "asmAsu",
            "tvam", "tvAm", "tvA", "tvayA", "tuByam", "te", "tvat", "tava", "tvayi",
            "yUyam", "yuzmAn", "vaH", "yuzmABiH", "yuzmaByam", "yuzmAkam",
            "kaH", "kA", "kim", "kam", "kAm", "kena", "kayA", "kasmE", "kasmAt", "kasya",
            "praugam", "praugaH", "prauge", "praugasya", "praugAni",
            "kasmin", "kO", "ke", "kAH", "kAn", "kAni",
            "ca", "vA", "vE", "hi", "u", "ha", "sma", "eva", "iva", "iti", "aTa", "aTo",
            "na", "nu", "tu", "net", "cet", "Kalu", "api", "atra", "tatra", "yatra",
            "taTA", "yaTA", "yadi", "yadA", "tadA", "tataH", "ataH", "evam", "punaH",
            "prAtaH", "antaH", "aDaH", "aDastAt", "upari", "uparizwAt", "paScAt", "purastAt",
            "pUrvam", "pUrvaH", "uttaram", "uttareRa", "dakziRena", "antareRa", "svayam",
            "sarvam", "sarve", "sarvAH", "sarvARi", "sarvasya", "anyaH", "anyat", "anyam",
            "ekaH", "ekam", "ekA", "dvO", "dve", "trayaH", "trIRi", "catvAraH", "paYca",
            "zaw", "sapta", "azwO", "nava", "daSa", "SataM", "Satam", "sahasram",
            "pra", "parA", "apa", "sam", "anu", "ava", "niH", "duH", "vi", "A", "ni",
            "aDi", "ati", "su", "ut", "aBi", "prati", "pari", "upa",
        ]
        .into_iter()
        .collect()
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct PadaCandidate {
    pub r#ref: String,
    pub marks: Vec<String>,
    pub prov: String,
    pub role: String,
    pub solid: bool,
    pub prior_cost: f64,
    pub is_vyat: bool,
    pub ar: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct KandikaCluster {
    pub heading: String,
    pub sub_idx: usize,
    pub vp_summary: String,
    pub vp_body: String,
    pub is_already_us: bool,
    pub weber: String,
    pub shri: String,
    pub visvara: String,
    pub sayana: String,
    pub harisvami: String,
    pub eggeling: String,
    pub swaminathan: String,
    pub mula_header: String,
}

impl KandikaCluster {
    pub fn key(&self) -> String {
        if self.sub_idx == 0 {
            self.heading.clone()
        } else {
            format!("{}#{}", self.heading, self.sub_idx)
        }
    }
}

#[derive(Clone, Debug)]
pub struct SolveResult {
    pub kandika_id: String,
    pub heading: String,
    pub sub_idx: usize,
    pub status: String,
    pub vp_clean: String,
    pub vp_summary: String,
    pub vp_accented: String,
    pub items: Vec<PadapathaItem>,
    pub padapatha_block: String,
    pub preserve_vp: bool,
    pub reasons: Vec<String>,
    pub audit: Option<SbAuditReport>,
    pub ambiguous_padas: Vec<serde_json::Value>,
    pub validation_issues: Vec<String>,
    pub reconciler_logs: Vec<String>,
    pub sandhi_ok: (bool, bool, bool),
    pub unmapped: Vec<(String, usize)>,
    pub lexicon_hits: Vec<String>,
    pub disagree_details: Vec<serde_json::Value>,
}

pub(crate) fn is_deva_vowel(c: char) -> bool {
    matches!(
        c,
        'अ' | 'आ' | 'इ' | 'ई' | 'उ' | 'ऊ' | 'ऋ' | 'ॠ' | 'ऌ' | 'ॡ' | 'ए' | 'ऐ' | 'ओ' | 'औ'
    )
}
pub(crate) fn is_matra(c: char) -> bool {
    matches!(
        c,
        'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'ॄ' | 'ॢ' | 'ॣ' | 'े' | 'ै' | 'ो' | 'ौ'
    )
}
pub(crate) fn is_cons(c: char) -> bool {
    ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ'
}
fn is_modifier(c: char) -> bool {
    matches!(
        c,
        'ँ' | 'ं'
            | 'ः'
            | '᳓'
            | '᳙'
            | '॑'
            | '॒'
            | '᳖'
            | '᳚'
            | '᳛'
            | '᳡'
            | 'ऽ'
            | '\u{1CE2}'
            | '\u{1CE3}'
            | '\u{A8E0}'..='\u{A8F1}'
    ) || c == US_UDATTA
        || c == US_SVARITA
}

#[derive(Clone, Debug)]
pub struct FastSylSpan {
    pub start: usize,
    pub end: usize,
    pub us_marks: String,
}

pub fn fast_scan_deva_syllables(word: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = word.chars().collect();
    let n = chars.len();
    let mut out = Vec::new();
    let mut i: usize = 0;
    while i < n {
        let ch = chars[i];
        if is_deva_vowel(ch) {
            let mut j = i + 1;
            let mut acc = String::new();
            while j < n && is_modifier(chars[j]) {
                if chars[j] == US_UDATTA || chars[j] == US_SVARITA {
                    acc.push(chars[j]);
                }
                j += 1;
            }
            out.push((i, j, acc));
            i = j;
        } else if is_cons(ch) {
            if i + 1 < n && chars[i + 1] == '्' {
                i += 2;
                continue;
            }
            let mut j = i + 1;
            if j < n && is_matra(chars[j]) {
                j += 1;
            }
            let mut acc = String::new();
            while j < n && is_modifier(chars[j]) {
                if chars[j] == US_UDATTA || chars[j] == US_SVARITA {
                    acc.push(chars[j]);
                }
                j += 1;
            }
            out.push((i, j, acc));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

pub fn fast_scan_deva_marks_and_glides(word: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = word.chars().collect();
    let n = chars.len();
    let mut syls = Vec::new();
    let mut i = 0usize;
    let mut cons_cluster: Vec<char> = Vec::new();
    let is_tail_mod = |c: char| {
        matches!(
            c,
            'ं' | 'ः'
                | 'ँ'
                | '\u{0951}'
                | '\u{0952}'
                | '\u{1CD3}'
                | '\u{1CD9}'
                | '\u{1CE1}'
                | '\u{1CD8}'
                | '\u{1CDF}'
                | '\u{0957}'
        )
    };
    while i < n {
        let ch = chars[i];
        if is_cons(ch) {
            cons_cluster.push(ch);
            if i + 1 < n && chars[i + 1] == '्' {
                i += 2;
                continue;
            }
            let is_jatya =
                cons_cluster.len() >= 2 && matches!(cons_cluster.last(), Some('य' | 'व'));
            cons_cluster.clear();
            i += 1;
            if i < n && is_matra(chars[i]) {
                i += 1;
            }
            let mut mks = String::new();
            while i < n && is_tail_mod(chars[i]) {
                if matches!(
                    chars[i],
                    '\u{0951}' | '\u{0952}' | '\u{1CD3}' | '\u{1CD9}' | '\u{1CE1}'
                ) {
                    mks.push(chars[i]);
                }
                i += 1;
            }
            syls.push((mks, is_jatya));
        } else if is_deva_vowel(ch) {
            let is_jatya =
                cons_cluster.len() >= 2 && matches!(cons_cluster.last(), Some('य' | 'व'));
            cons_cluster.clear();
            i += 1;
            let mut mks = String::new();
            while i < n && is_tail_mod(chars[i]) {
                if matches!(
                    chars[i],
                    '\u{0951}' | '\u{0952}' | '\u{1CD3}' | '\u{1CD9}' | '\u{1CE1}'
                ) {
                    mks.push(chars[i]);
                }
                i += 1;
            }
            syls.push((mks, is_jatya));
        } else {
            if matches!(ch, '-' | 'ऽ' | ' ') {
                cons_cluster.clear();
            }
            i += 1;
        }
    }
    syls
}

pub fn fast_syllable_count(word: &str) -> usize {
    fast_scan_deva_syllables(word).len()
}

pub fn syllable_has_jatya_glide(word_deva: &str, syl_idx: usize) -> bool {
    let syls = fast_scan_deva_marks_and_glides(word_deva);
    syls.get(syl_idx).is_some_and(|(_, is_g)| *is_g)
}

pub fn fast_apply_us_marks(tok: &str, marks: &[String]) -> String {
    if tok.contains("्ं") || tok.contains("्ः") || tok.contains("्ँ") {
        if let Ok(s) = apply_marks_to_token(tok, marks) {
            return s;
        }
    }
    let chars: Vec<char> = tok.chars().collect();
    let spans = fast_scan_deva_syllables(tok);
    if spans.is_empty() {
        return tok.to_string();
    }
    let mut out: Vec<char> = Vec::new();
    let mut prev_end: usize = 0;
    for (si, (start, end, _acc)) in spans.iter().enumerate() {
        out.extend_from_slice(&chars[prev_end..*start]);
        for c in &chars[*start..*end] {
            if *c != US_UDATTA && *c != US_SVARITA {
                out.push(*c);
            }
        }
        let mark = marks.get(si).map(|s| s.as_str()).unwrap_or("");
        if mark == "U" {
            out.push(US_UDATTA);
        } else if mark == "S" {
            out.push(US_SVARITA);
        }
        prev_end = *end;
    }
    out.extend_from_slice(&chars[prev_end..]);
    out.into_iter().collect()
}

pub fn fast_apply_vp_marks(
    vp_clean: &str,
    vp_pieces: &[crate::sanskrit::accent::reconciler::VpPiece],
    flat_us_marks: &[String],
) -> String {
    let mut out = String::with_capacity(vp_clean.len());
    let mut last = 0usize;
    let mut cursor = 0usize;
    for pc in vp_pieces {
        let n_k = pc.keys.len();
        if pc.start >= last && pc.start <= vp_clean.len() {
            out.push_str(&vp_clean[last..pc.start]);
        }
        let end_c = (cursor + n_k).min(flat_us_marks.len());
        let seg_marks = if cursor < end_c {
            &flat_us_marks[cursor..end_c]
        } else {
            &[]
        };
        cursor += n_k;
        if seg_marks.len() == n_k {
            out.push_str(&fast_apply_us_marks(&pc.old, seg_marks));
        } else {
            out.push_str(&pc.old);
        }
        last = pc.end.min(vp_clean.len());
    }
    if last < vp_clean.len() {
        out.push_str(&vp_clean[last..]);
    }
    out
}

pub fn fast_syllables_with_marks(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    syllables_with_marks(text)
}

pub fn fast_extract_sb_syllables(text: &str, source: &str) -> Vec<SbSyllable> {
    sb_extract(text, source)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VpPiece {
    pub old: String,
    pub start: usize,
    pub end: usize,
    pub is_sug: bool,
    pub keys: Vec<(String, String)>,
}

pub fn fast_extract_vp_pieces(vp_work: &str) -> Vec<VpPiece> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| {
        Regex::new(r"\[\[([^\|\]]+)\|([^\]]+)\]\]|[\u{0900}-\u{0963}\u{0969}\u{0971}-\u{097f}\u{1cd0}-\u{1cff}\u{0951}\u{0952}\-ऽ]+").unwrap()
    });
    let mut out = Vec::new();
    for cap in re.captures_iter(vp_work) {
        let whole = cap.get(0).unwrap();
        let (old, is_sug) = if let Some(newm) = cap.get(2) {
            (newm.as_str().to_string(), true)
        } else {
            (whole.as_str().to_string(), false)
        };
        let (keys, _marks) = syllables_with_marks(&old);
        let start = vp_work[..whole.start()].chars().count();
        let end = start + whole.as_str().chars().count();
        out.push(VpPiece {
            old,
            start,
            end,
            is_sug,
            keys,
        });
    }
    out
}

pub fn join_virama_vowels(text: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| Regex::new(r"्([अआइईउऊऋॠऌॡएऐओऔ])").unwrap());
    re.replace_all(text, |caps: &regex::Captures| {
        let m = match caps.get(1).unwrap().as_str() {
            "अ" => "",
            "आ" => "ा",
            "इ" => "ि",
            "ई" => "ी",
            "उ" => "ु",
            "ऊ" => "ू",
            "ऋ" => "ृ",
            "ॠ" => "ॄ",
            "ऌ" => "ॢ",
            "ॡ" => "ॣ",
            "ए" => "े",
            "ऐ" => "ै",
            "ओ" => "ो",
            "औ" => "ौ",
            x => x,
        };
        m.to_string()
    })
    .into_owned()
}

pub fn normalize_lookup_key(word_deva: &str) -> String {
    static ALL_ACC: OnceLock<Regex> = OnceLock::new();
    static PARASAVARNA: OnceLock<FRegex> = OnceLock::new();
    let acc_re = ALL_ACC.get_or_init(|| Regex::new(r"[\u{0951}-\u{0957}\u{1cd0}-\u{1cf4}\u{1cf7}-\u{1cff}]").unwrap());
    let ps_re = PARASAVARNA.get_or_init(|| {
        FRegex::new(r"ङ्(?=[कखगघ])|ञ्(?=[चछजझ])|ण्(?=[टठडढ])|न्(?=[तथदध])|म्(?=[पफबभ])").unwrap()
    });
    let mut w = acc_re
        .replace_all(word_deva, "")
        .replace('-', "")
        .replace('ऽ', "");
    w = join_virama_vowels(w.trim());
    for (src, dst) in [
        ("ᳵ", "ः"),
        ("ᳶ", "ः"),
        ("ᳫँ᳭", "ं"),
        ("ᳫं᳭", "ं"),
        ("ᳫँ", "ं"),
        ("ᳫं", "ं"),
        ("ᳫ", "ं"),
        ("\u{a8f3}", "ं"),
        ("᳭", ""),
        ("ᳮ", ""),
        ("᳟", ""),
        ("व्ँ", "ं"),
        ("य्ँ", "ं"),
        ("ल्ँ", "ं"),
        ("ँ", "ं"),
    ] {
        if w.contains(src) {
            w = w.replace(src, dst);
        }
    }
    let mut w = ps_re.replace_all(&w, "ं").into_owned();
    if w.ends_with('ं') && w.chars().count() >= 2 {
        w.pop();
        w.push_str("म्");
    }
    w
}

pub fn is_dual_accent_word(bare: &str) -> bool {
    let norm = normalize_lookup_key(bare);
    if norm == "वाव" {
        return true;
    }
    DUAL_ACCENT_STEMS
        .iter()
        .any(|st| norm.contains(&normalize_lookup_key(st)))
}

pub fn deva_to_slp(s: &str) -> String {
    sandhi_check::devanagari_to_slp1(s)
}
pub fn slp_to_deva(s: &str) -> String {
    sandhi_check::slp1_to_devanagari(s)
}

pub fn slp_homorganic_to_anusvara(slp_w: &str) -> String {
    static R: OnceLock<FRegex> = OnceLock::new();
    let re = R.get_or_init(|| {
        FRegex::new(r"N(?=[kKgG])|Y(?=[cCjJ])|R(?=[wWqQ])|n(?=[tTdD])|m(?=[pPbB])").unwrap()
    });
    re.replace_all(slp_w, "M").into_owned()
}

pub fn slp_anusvara_to_homorganic(slp_w: &str) -> String {
    if !slp_w.contains('M') {
        return slp_w.to_string();
    }
    crate::sanskrit::accent::kosha::restore_homorganic_nasals_slp(slp_w)
}

pub fn kanva_orth_alias(key_deva: &str) -> String {
    key_deva
        .replace("म्व", "ंव")
        .replace("ळ्ह", "ढ")
        .replace('ळ', "ड")
}

pub fn pause_norm_slp(slp: &str) -> String {
    let mut s = slp.to_string();
    let rules = [
        (r"aH(?=[gGNjJYqQRdDnbBmyrlvh])", "o"),
        (r"AH(?=[aAiIuUfFeEoOgGNjJYqQRdDnbBmyrlvh])", "A"),
        (r"H(?=[cC])", "S"),
        (r"H(?=[wW])", "z"),
        (r"H(?=[tT])", "s"),
        (r"H(?=[gGNjJYqQRdDnbBmyrlvhaAiIuUfFeEoO])", "r"),
        (r"t(?=[gGdDbByrvhaAiIuUfFeEoO])", "d"),
        (r"m(?=[kKgGcCjJwWqQtTdDpPbBmyrlvSzsh])", "M"),
    ];
    for (pat, rep) in rules {
        s = FRegex::new(pat).unwrap().replace_all(&s, rep).into_owned();
    }
    s = s.replace('H', "");
    sandhi_check::canonical_geminates(&s)
}

pub fn seq_ratio(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let n = ac.len();
    let m = bc.len();
    if n == 0 || m == 0 {
        return 0.0;
    }
    let mut prev = vec![0usize; m + 1];
    let mut cur = vec![0usize; m + 1];
    for i in 0..n {
        for j in 0..m {
            cur[j + 1] = if ac[i] == bc[j] {
                prev[j] + 1
            } else {
                prev[j + 1].max(cur[j])
            };
        }
        std::mem::swap(&mut prev, &mut cur);
        cur.fill(0);
    }
    (2.0 * prev[m] as f64) / ((n + m) as f64)
}

pub fn repair_visvara_quote_iti(text: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| {
        Regex::new(r#"([\u{0915}-\u{0939}\u{093c}]*)([ेोैौािीुू]?)["”’']\s*[-—–]?\s*इति"#)
            .unwrap()
    });
    re.replace_all(text, |caps: &regex::Captures| {
        let cons = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let mat = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        if cons.is_empty() {
            return caps[0]
                .replace('"', "")
                .replace('”', "")
                .replace('’', "")
                .replace('\'', "");
        }
        match mat {
            "" | "ा" => format!("{cons}ेति"),
            "ि" | "ी" => format!("{cons}ीति"),
            "ु" | "ू" => format!("{cons}्विति"),
            "े" => format!("{cons} इति"),
            _ => format!("{cons}{mat} इति"),
        }
    })
    .into_owned()
}

fn non_compound_hyphen_rights() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "भिः", "भ्यः", "भ्याम्", "सु", "षु", "स्मात्", "स्मिन्", "स्मै", "स्य", "स्याः", "स्यै",
            "स्याम्", "मत्", "मन्तः", "मन्तम्", "मती", "मतीः", "वत्", "वन्तः", "वन्तम्", "वती",
            "त्व", "त्वम्", "ता", "ताम्", "तर", "तरः", "तरम्", "तरेण", "तम", "तमः", "तमम्",
            "तीय", "तीयम्", "तीयः", "तस्", "तः", "त्रा", "था", "दा", "हम्", "पः", "वः", "यः",
            "यम्", "याः", "इव",
        ]
        .into_iter()
        .collect()
    })
}

pub(crate) fn never_hyphenate_words() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "तस्मात्", "तस्मिन्", "तस्मै", "तस्य", "यस्मात्", "यस्मिन्", "यस्मै", "यस्य",
            "अस्मात्", "अस्मिन्", "अस्मै", "अस्य", "कस्मात्", "कस्मिन्", "कस्मै", "कस्य", "अहम्",
            "त्वम्", "इदम्", "अयम्", "इयम्", "एतत्", "एतम्", "एतेन", "एतस्य", "आपः", "अपः",
            "अपां", "अपाम्", "अद्भिः", "तृतीयम्", "तृतीयः", "द्वितीयम्", "प्रथमः", "प्रथमेन",
            "अन्तरेण", "अन्तरतः", "उत्तरतः", "अधस्तात्", "पुरस्तात्", "उपरिष्टात्", "तथा", "यथा",
            "तत्र", "यत्र", "अत्र", "अनृतम्", "अनृतात्", "अन्यः", "अन्यत्", "अन्यत्र", "एवम्",
            "सर्वम्", "भूयिष्ठाः",
        ]
        .into_iter()
        .collect()
    })
}

fn vrddhi_non_samasa_prefixes() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "नै", "वै", "सौ", "पौ", "दै", "तै", "बौ", "भौ", "गौ", "प्रै", "प्रौ", "औ", "आभि",
            "आनु", "औप", "सां", "पार्", "गार्ह", "चै", "शै", "जौ", "लौ", "मौ", "रौ", "हौ",
            "याज्ञ",
        ]
        .into_iter()
        .collect()
    })
}

pub fn is_valid_compound_hyphenation(hyph_bare: &str, bare_key: &str) -> bool {
    if hyph_bare.is_empty() || !hyph_bare.contains('-') || never_hyphenate_words().contains(bare_key)
    {
        return false;
    }
    let parts: Vec<&str> = hyph_bare.split('-').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return false;
    }
    let last = *parts.last().unwrap();
    if non_compound_hyphen_rights().contains(last) || vrddhi_non_samasa_prefixes().contains(parts[0])
    {
        return false;
    }
    if !matches!(
        parts[0],
        "अ" | "अन्" | "आ" | "वि" | "नि" | "सु" | "प्र" | "दुः" | "निः" | "सम्" | "सं" | "उत्" | "उद्"
    ) && parts[0].chars().count() < 2
    {
        return false;
    }
    if last.chars().count() < 2 && !matches!(last, "गः" | "जः" | "दः" | "पः") {
        return false;
    }
    if matches!(parts[0], "अ" | "अन्")
        && last.ends_with('य')
        && Regex::new(r"^(?:अव|अति|अधि|अनु|अन्त|अप|अपि|अभि)")
            .unwrap()
            .is_match(&parts.concat())
    {
        return false;
    }
    true
}

fn deva_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}\u{0950}]").unwrap())
}

fn strip_all_accents_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}\u{1cd0}-\u{1cff}]").unwrap())
}

pub fn classical_padapatha_to_us(raw_form: &str) -> Option<(String, Vec<String>, Option<String>)> {
    let mut s = raw_form.trim().to_string();
    if s.is_empty() || !deva_re().is_match(&s) {
        return None;
    }
    s = s
        .replace('᳡', "\u{0951}")
        .replace("ᳫँ", "ं")
        .replace("ᳫं", "ं")
        .replace('ँ', "ं");
    s = s
        .trim_matches(&['।', '॥', ',', '.', ' ', ';', ':', '+'][..])
        .trim_matches('ऽ')
        .to_string();
    if s.is_empty() {
        return None;
    }
    let clean_for_split = s.replace('ऽ', "").replace('-', "");
    let scanned = fast_scan_deva_marks_and_glides(&clean_for_split);
    let n_syl = scanned.len();
    if n_syl == 0 {
        return None;
    }
    let bare_key = normalize_lookup_key(&clean_for_split);
    if bare_key.is_empty() {
        return None;
    }
    let mut hyph_bare = None;
    if s.contains('ऽ') {
        let parts: Vec<String> = s
            .split('ऽ')
            .filter(|p| !p.is_empty())
            .map(|p| strip_all_accents_re().replace_all(p, "").into_owned())
            .collect();
        if parts.len() >= 2 && parts.iter().all(|p| deva_re().is_match(p)) {
            let cand_h = parts.join("-");
            if is_valid_compound_hyphenation(&cand_h, &bare_key) {
                hyph_bare = Some(cand_h);
            }
        }
    }

    let raw_marks: Vec<&str> = scanned
        .iter()
        .map(|(mks, _)| {
            let has_l = mks.contains('\u{0952}');
            let has_s = mks.contains('\u{0951}');
            if has_l && has_s {
                "LS"
            } else if has_l {
                "L"
            } else if has_s {
                "S"
            } else {
                ""
            }
        })
        .collect();

    if n_syl == 1 {
        let us = match raw_marks[0] {
            "L" => vec![String::new()],
            "S" | "LS" => vec![if scanned[0].1 { "S" } else { "U" }.to_string()],
            _ => vec!["U".to_string()],
        };
        return Some((bare_key, us, hyph_bare));
    }
    if raw_marks.iter().all(|&m| m == "L") {
        return Some((bare_key, vec![String::new(); n_syl], hyph_bare));
    }

    let mut us_list = Vec::with_capacity(n_syl);
    let mut in_pracaya = false;
    for (idx, &mk) in raw_marks.iter().enumerate() {
        if mk == "L" {
            us_list.push(String::new());
            in_pracaya = false;
        } else if matches!(mk, "S" | "LS") {
            if idx > 0 && us_list[idx - 1] == "U" {
                us_list.push(String::new());
            } else if scanned[idx].1 {
                us_list.push("S".to_string());
            } else {
                return None;
            }
            in_pracaya = true;
        } else {
            us_list.push(if in_pracaya { String::new() } else { "U".to_string() });
        }
    }
    let n_acc = us_list.iter().filter(|m| !m.is_empty()).count();
    if n_acc > 1 && !is_dual_accent_word(&bare_key) {
        return None;
    }
    Some((bare_key, us_list, hyph_bare))
}

pub fn us_padasvara_to_entry(raw_form: &str) -> Option<(String, Vec<String>, Option<String>)> {
    let mut s = raw_form.trim().to_string();
    if s.is_empty() || !deva_re().is_match(&s) {
        return None;
    }
    s = s
        .replace("ᳫँ", "ं")
        .replace("ᳫं", "ं")
        .replace('ँ', "ं")
        .trim_matches(&['।', '॥', ',', '.', ' ', ';', ':', '+'][..])
        .to_string();
    let clean_for_split = join_virama_vowels(&s.replace('-', "").replace('ऽ', ""));
    let scanned = fast_scan_deva_marks_and_glides(&clean_for_split);
    if scanned.is_empty() {
        return None;
    }
    let bare_key = normalize_lookup_key(&clean_for_split);
    if bare_key.is_empty() {
        return None;
    }
    let mut hyph_bare = None;
    if s.contains('-') || s.contains('ऽ') {
        let sep = if s.contains('-') { '-' } else { 'ऽ' };
        let parts: Vec<String> = s
            .split(sep)
            .filter(|p| !p.is_empty())
            .map(|p| strip_all_accents_re().replace_all(p, "").into_owned())
            .collect();
        if parts.len() >= 2 && parts.iter().all(|p| deva_re().is_match(p)) {
            let cand_h = parts.join("-");
            if is_valid_compound_hyphenation(&cand_h, &bare_key) {
                hyph_bare = Some(cand_h);
            }
        }
    }
    let marks: Vec<String> = scanned
        .into_iter()
        .map(|(mks, _)| {
            if mks.contains(US_SVARITA) {
                "S".to_string()
            } else if mks.contains(US_UDATTA) {
                "U".to_string()
            } else {
                String::new()
            }
        })
        .collect();
    if marks.iter().filter(|m| !m.is_empty()).count() > 1 && !is_dual_accent_word(&bare_key) {
        return None;
    }
    Some((bare_key, marks, hyph_bare))
}

pub fn iast_accented_to_deva_us(
    iast_word: &str,
    final_s_to_visarga: bool,
) -> Option<(String, Vec<String>, Option<String>)> {
    static VOW_RE: OnceLock<Regex> = OnceLock::new();
    let vow_re = VOW_RE.get_or_init(|| {
        Regex::new(r"(?:ai|au|a\u{0304}|i\u{0304}|u\u{0304}|r\u{0323}\u{0304}|l\u{0323}\u{0304}|r\u{0323}|l\u{0323}|[aiueo])[\u{0300}\u{0301}\u{0302}\u{0304}\u{0323}]*").unwrap()
    });
    let w = iast_word
        .trim()
        .trim_matches(&[
            '.', ',', ';', ':', '?', '!', '(', ')', '[', ']', '1', '2', '3', '4', '5', '6', '7',
            '8', '9', '0', '√', '-', '+', '*', '°', '˚', ' ',
        ][..]);
    if w.chars().count() < 2 {
        return None;
    }
    let nfc_lower: String = w.to_lowercase().nfc().collect();
    let w_prot = nfc_lower.replace('ś', "\x01");
    let nfd: String = w_prot.nfd().collect();
    if !nfd.contains(['\u{0301}', '\u{0300}', '\u{0302}']) {
        return None;
    }
    if Regex::new(r"[^a-z\x01\u{0300}-\u{036f}\-]").unwrap().is_match(&nfd) {
        return None;
    }
    let mut marks = Vec::new();
    for m in vow_re.find_iter(&nfd) {
        let seg = m.as_str();
        if seg.contains('\u{0301}') {
            marks.push("U".to_string());
        } else if seg.contains('\u{0300}') || seg.contains('\u{0302}') {
            marks.push("S".to_string());
        } else {
            marks.push(String::new());
        }
    }
    if marks.is_empty() || marks.iter().all(|m| m.is_empty()) {
        return None;
    }
    let stripped_nfd = Regex::new(r"[\u{0300}\u{0301}\u{0302}]")
        .unwrap()
        .replace_all(&nfd, "");
    let clean_iast = stripped_nfd.nfc().collect::<String>().replace('\x01', "ś");
    let mut joined_iast: String = clean_iast.split('-').filter(|p| !p.is_empty()).collect();
    if final_s_to_visarga && joined_iast.ends_with('s') {
        joined_iast.pop();
        joined_iast.push('ḥ');
    }
    let deva = sanscript::transliterate(
        &joined_iast,
        sanscript::Scheme::Iast,
        sanscript::Scheme::Devanagari,
    );
    if !deva_re().is_match(&deva) || Regex::new(r"[a-zA-Z]").unwrap().is_match(&deva) {
        return None;
    }
    let bare_key = normalize_lookup_key(&deva);
    let scanned = fast_scan_deva_marks_and_glides(&bare_key);
    if scanned.len() != marks.len() {
        return None;
    }
    for (idx, mk) in marks.iter().enumerate() {
        if mk == "S" && !scanned[idx].1 {
            return None;
        }
    }
    if marks.iter().filter(|m| !m.is_empty()).count() > 1 && !is_dual_accent_word(&bare_key) {
        return None;
    }
    Some((bare_key, marks, None))
}

pub fn mw_deva_to_us(mw_tok: &str) -> Option<(String, Vec<String>, Option<String>)> {
    let t = mw_tok
        .trim()
        .trim_matches(&[
            '.', ',', ';', ':', '?', '!', '(', ')', '[', ']', '1', '2', '3', '4', '5', '6', '7',
            '8', '9', '0', '°', '˚', ' ',
        ][..]);
    if t.is_empty() || (!t.contains('\u{0951}') && !t.contains(US_SVARITA)) {
        return None;
    }
    let hyph_parts: Vec<&str> = Regex::new(r"[—\-]+")
        .unwrap()
        .split(t)
        .filter(|p| !p.is_empty())
        .collect();
    let us_str = t
        .replace('\u{0951}', &US_UDATTA.to_string())
        .replace('—', "-")
        .replace('ँ', "ं");
    let bare_key = normalize_lookup_key(&us_str);
    if bare_key.is_empty() || Regex::new(r"[a-zA-Z]").unwrap().is_match(&bare_key) {
        return None;
    }
    let joined_us = join_virama_vowels(&us_str.replace('-', ""));
    let scanned = fast_scan_deva_marks_and_glides(&joined_us);
    if scanned.is_empty() {
        return None;
    }
    let marks: Vec<String> = scanned
        .iter()
        .map(|(mks, _)| {
            if mks.contains(US_SVARITA) {
                "S".to_string()
            } else if mks.contains(US_UDATTA) {
                "U".to_string()
            } else {
                String::new()
            }
        })
        .collect();
    if marks.iter().all(|m| m.is_empty()) {
        return None;
    }
    if marks.iter().filter(|m| !m.is_empty()).count() > 1 && !is_dual_accent_word(&bare_key) {
        return None;
    }
    for (idx, mk) in marks.iter().enumerate() {
        if mk == "S" && !scanned[idx].1 {
            return None;
        }
    }
    let mut hyph_bare = None;
    if hyph_parts.len() >= 2
        && (t.contains('—')
            || matches!(
                hyph_parts[0].replace('\u{0951}', "").as_str(),
                "अ" | "अन्" | "उप" | "अभि" | "प्रति" | "परि" | "अनु" | "अव" | "अति" | "अधि"
                    | "निः" | "दुः" | "प्र" | "वि" | "नि" | "सु" | "सम्" | "उत्" | "उद्"
                    | "तिरो"
            ))
    {
        let clean_parts: Vec<String> = hyph_parts
            .iter()
            .map(|p| {
                strip_all_accents_re()
                    .replace_all(p, "")
                    .replace('ँ', "ं")
            })
            .collect();
        let cand_h = clean_parts.join("-");
        if clean_parts.iter().all(|p| deva_re().is_match(p))
            && normalize_lookup_key(&clean_parts.concat()) == bare_key
            && is_valid_compound_hyphenation(&cand_h, &bare_key)
        {
            hyph_bare = Some(cand_h);
        }
    }
    Some((bare_key, marks, hyph_bare))
}
