//! Pure-Rust repair of flagged `सन्दिग्ध-विच्छेदः`, `सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्`,
//! `उत्तरपद-खण्डः`, and `सन्दिग्ध-स्वरितः` split/sandhi fragments in `पद-पाठः (यान्त्रिकः...)` blocks.
//!
//! Operates in three high-precision stages (never modifying `js_include` spans or arrowed lines):
//! 1. Exact verified multi-token rejoins & split/sandhi-leak fixes (e.g. `अष्टा᳓ + कप् + आलन् → अष्टा᳓-कपालम्`,
//!    `वीः + य᳙न् → वीर्य᳙म्`, `अनुः + टु᳓क् → अनु-ष्टु᳓क्`, `अर्ध् + नुवन् → आर्ध्नुवन्`,
//!    `आ᳓पउन्दन्तु → आ᳓पः + उन्दन्तु`, `श्चस्वा᳓हा → च + स्वा᳓हा`, `नाः + V → नः`, `अग्नाः + V → अग्ने`,
//!    `पव + साः (+ इति) → पवसे`, `ऊ᳓र्ण + म्रदम् → ऊ᳓र्ण-म्रदम्`, `दा᳓न᳓ + कामाः → दा᳓न-कामाः`, etc.).
//! 2. General attested compound rejoin for any `(उत्तरपद-खण्डः)` or 0-accent `(सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्)`
//!    immediately following an accented non-arrow pada, gated by `UnifiedVedicLexicon`, `VedicCorpusCounter`, or
//!    live `vidyut-kosha` attestation of the joined compound.
//! 3. General external sandhi-leak normalization (`-ङ्/-ञ्/-न् → -म्`, `-ओ → -अः`, `-स्/-श्/-ष्/-र् → -ः`,
//!    leading geminates `ज्/च्/त्/प्/स्`, MS/KS `छ → च्छ`) on single-accent `(सन्दिग्ध-विच्छेदः)` tokens,
//!    strictly gated by Kosha/Lexicon/Corpus verification, followed by full vyākaraṇa + cross-corpus justification.

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common as details_common;
use rayon::prelude::*;
use regex::Regex;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use vidyut_kosha::entries::PadaEntry;
use walkdir::WalkDir;

use super::kosha::kosha_get_slp;
use super::mula_recovery::recover_mula_in_markdown;
use super::provenance::{format_corpus_count, is_declinable_nominal, VedicCorpusCounter};
use super::reconciler::syllables_with_marks;
use super::shatapatha_solver::{
    deva_to_slp, fast_apply_us_marks, normalize_lookup_key, UnifiedVedicLexicon,
};
use super::vyutpatti::{load_grammar_tables, GrammarTables};

const MAJOR_CORPORA: &[&str] = &[
    "TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS",
];

fn re_bul() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\s*-\s+)([^(\n]+?)\s*\(([^\n]+)\)(.*)$").unwrap())
}

fn re_bare_corpus_tag() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| {
        fancy_regex::Regex::new(
            r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS)\*(?!-\d)",
        )
        .unwrap()
    })
}

fn re_bogus_8119_clause() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:अपादादिः\s*|अपादादौ\s*)?आमन्त्रितम्\s*(?:अनुदात्तम्)?,?\s*पा[॰०]\s*८\.१\.१९")
            .unwrap()
    })
}

fn re_bogus_8166_clause() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:यद्वृत्तान्नित्यम्,?\s*)?पा[॰०]\s*८\.१\.६६").unwrap()
    })
}

fn re_bogus_61198_clause() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:पादादावामन्त्रितम्\s*आद्युदात्तम्|पादादिः\s*आमन्त्रितम्\s*आद्युदात्तम्|आमन्त्रितम्\s*आद्युदात्तम्),?\s*पा[॰०]\s*६\.१\.१९८")
            .unwrap()
    })
}

fn is_yad_or_ca_va(w: &str) -> bool {
    w == "च"
        || w == "वा"
        || w.starts_with("यद")
        || w.starts_with("यद्")
        || w.starts_with("याव")
        || matches!(
            w,
            "यः" | "या" | "यत्" | "यम्" | "याम्" | "येन" | "येना" | "यया" | "यस्मै" | "यस्यै"
                | "यस्मात्" | "यस्याः" | "यस्य" | "यस्मिन्" | "यस्याम्" | "यत्र" | "यत्रा"
                | "यथा" | "यतः" | "यर्हि" | "ये" | "यौ" | "याः" | "यान्" | "यानि" | "याभ्याम्"
                | "यैः" | "येभिः" | "याभिः" | "येषाम्" | "यासाम्" | "येभ्यः" | "याभ्यः"
                | "ययोः" | "येषु" | "यासु"
        )
}

fn clean_prov_punct(s: &str) -> String {
    let mut out = s.to_string();
    loop {
        let next = out
            .replace(", ,", ",")
            .replace(",,", ",")
            .replace("; ;", ";")
            .replace(";;", ";")
            .replace(", ;", ";")
            .replace("; ,", ";")
            .replace("  ", " ");
        if next == out {
            break;
        }
        out = next;
    }
    out.trim()
        .trim_matches(|c: char| matches!(c, ',' | ';' | ' '))
        .to_string()
}

fn prune_bare_corpus_tags(prov: &str) -> Option<String> {
    if !re_bare_corpus_tag().is_match(prov).unwrap_or(false) {
        return None;
    }
    let stripped = re_bare_corpus_tag().replace_all(prov, "").into_owned();
    let cleaned = clean_prov_punct(&stripped);
    if cleaned == prov.trim() {
        None
    } else {
        Some(cleaned)
    }
}

fn unsandhi_auditor_leak(tok: &str) -> Option<(String, &'static str)> {
    let bare = sanscript::accent::strip_accents(tok).replace('-', "");
    if bare.is_empty()
        || matches!(
            bare.as_str(),
            "छन्दः" | "छन्दसा" | "छन्दसि" | "छन्दांसि" | "छन्दोभिः" | "छन्दःसु" | "छदिः" | "छर्दिसः" | "छर्दिः" | "छविः" | "छत्"
        )
    {
        return None;
    }
    let (_, mks) = syllables_with_marks(tok);
    let exact_rep: Option<(&str, &str)> = match bare.as_str() {
        "टे" => Some(("ते", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "ट्वा" => Some(("त्वा", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "ट्वया" => Some(("त्वया", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "टत्" => Some(("तत्", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "ट्वम्" => Some(("त्वम्", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "टम्" => Some(("तम्", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "टाः" => Some(("ताः", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "टा" => Some(("ता", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "टान्" => Some(("तान्", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "टः" => Some(("तः", "ष्टुना ष्टुः पा॰ ८.४.४१")),
        "णः" => Some(("नः", "णत्वम् पा॰ ८.४.२७")),
        "ष्मा" => Some(("स्मा", "षत्वम् पा॰ ८.३.५९")),
        "ष्म" => Some(("स्म", "षत्वम् पा॰ ८.३.५९")),
        "षु" => Some(("सु", "षत्वम् पा॰ ८.३.५९")),
        "र्ते" => Some(("ऋते", "सन्धि-पाठः")),
        "ष्ठ" => Some(("स्थ", "षत्वम् पा॰ ८.३.५९")),
        "ष्ठात्" => Some(("स्थात्", "षत्वम् पा॰ ८.३.५९")),
        "ष्वा" => Some(("स्वा", "षत्वम् पा॰ ८.३.५९")),
        "ष्य" => Some(("स्य", "षत्वम् पा॰ ८.३.५९")),
        "ष्या" => Some(("स्या", "षत्वम् पा॰ ८.३.५९")),
        "ष्यत" => Some(("स्यत", "षत्वम् पा॰ ८.३.५९")),
        "ष्याम" => Some(("स्याम", "षत्वम् पा॰ ८.३.५९")),
        "ष्यामि" => Some(("स्यामि", "षत्वम् पा॰ ८.३.५९")),
        "ष्यतु" => Some(("स्यतु", "षत्वम् पा॰ ८.३.५९")),
        "षेदुः" => Some(("सेदुः", "षत्वम् पा॰ ८.३.५९")),
        "ष्परत्" => Some(("स्परत्", "षत्वम् पा॰ ८.३.५९")),
        _ => None,
    };
    if let Some((rep_bare, note)) = exact_rep {
        if syllables_with_marks(rep_bare).0.len() == mks.len() {
            return Some((fast_apply_us_marks(rep_bare, &mks), note));
        }
    }
    let pref_rules: &[(&str, &str, &str)] = &[
        ("णय", "नय", "णत्वम् पा॰ ८.४.२७"),
        ("णुद", "नुद", "णत्वम् पा॰ ८.४.२७"),
        ("ण्या", "न्या", "णत्वम् पा॰ ८.४.२७"),
        ("षीद", "सीद", "षत्वम् पा॰ ८.३.५९"),
        ("ष्कभ", "स्कभ", "षत्वम् पा॰ ८.३.५९"),
        ("ष्कन्द", "स्कन्द", "षत्वम् पा॰ ८.३.५९"),
        ("ष्ट्या", "स्त्या", "षत्वम् पा॰ ८.३.५९"),
        ("ष्यन्द", "स्यन्द", "षत्वम् पा॰ ८.३.५९"),
        ("ष्वज", "स्वज", "षत्वम् पा॰ ८.३.५९"),
        ("ष्पर", "स्पर", "षत्वम् पा॰ ८.३.५९"),
        ("ट्वा", "त्वा", "ष्टुना ष्टुः पा॰ ८.४.४१"),
        ("टे", "ते", "ष्टुना ष्टुः पा॰ ८.४.४१"),
        ("छिर", "शिर", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छिव", "शिव", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छची", "शची", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छपथ", "शपथ", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छुक्र", "शुक्र", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छुक", "शुक", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छत", "शत", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छप्त", "शप्त", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छ्वक", "श्वक", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छशी", "शशी", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छिथ", "शिथ", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छकध", "शकध", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छुन्ध", "शुन्ध", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छ्यै", "श्यै", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छिल", "शिल", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छ्रे", "श्रे", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छरद", "शरद", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छृत", "शृत", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छ्लि", "श्लि", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छलूल", "शलूल", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छक्न", "शक्न", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छेव", "शेव", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छिष", "शिष", "शश्छोऽटि पा॰ ८.४.६३"),
        ("छृण", "शृण", "शश्छोऽटि पा॰ ८.४.६३"),
    ];
    for &(p_old, p_new, note) in pref_rules {
        if let Some(rest) = bare.strip_prefix(p_old) {
            let rep_bare = format!("{p_new}{rest}");
            if syllables_with_marks(&rep_bare).0.len() == mks.len() {
                return Some((fast_apply_us_marks(&rep_bare, &mks), note));
            }
        }
    }
    None
}

fn is_nonvoc_8119(tok: &str, prov: &str) -> bool {
    let prov_primary = prov.split(';').next().unwrap_or(prov);
    if !prov_primary.contains("८.१.१९")
        || prov_primary.contains("न पा॰ ८.१.१९")
        || prov_primary.contains("२.१.२")
    {
        return false;
    }
    let bare = sanscript::accent::strip_accents(tok).replace('-', "");
    if matches!(
        bare.as_str(),
        "सम्राट्" | "भगवति" | "आङ्गिरसि" | "सरस्वति" | "भूमि" | "शमि" | "प्रवत्वति" | "अरुन्धति" | "अदिति"
    ) {
        return false;
    }
    let has_acc = tok.contains('᳓') || tok.contains('᳙');
    let is_bad_hal =
        bare.ends_with('्') && !bare.ends_with("न्") && !bare.ends_with("त्") && !bare.ends_with("र्");
    let nonvoc_ends = [
        "ति", "न्ति", "न्ते", "सि", "मि", "मः", "तु", "न्तु", "ताम्", "मसि", "आमि", "आसि",
        "अत्", "आत्", "ईत्", "उः", "अम्", "आम्", "ईम्", "ऊम्", "एभ्यः", "आभ्यः", "एभिः", "आभिः",
        "आनाम्", "स्य", "आयाः", "आनि", "ईनि", "ऊनि", "ऐः",
    ];
    let has_nonvoc_tail = nonvoc_ends.iter().any(|s| bare.ends_with(s)) && !bare.ends_with("ान्ते");
    has_acc || is_bad_hal || has_nonvoc_tail
}

#[derive(Debug, Clone)]
struct BulletLine {
    raw: String,
    pref: String,
    head: String, // may contain `→`
    prov: String,
    trail: String,
    is_arrow: bool,
    is_flagged: bool,
}

fn parse_bullet_line(ln: &str) -> Option<BulletLine> {
    let c = re_bul().captures(ln)?;
    let head = c[2].trim().to_string();
    let prov = c[3].trim().to_string();
    let is_arrow = head.contains('→');
    let is_flagged = !is_arrow
        && (prov.contains("सन्दिग्ध-विच्छेदः")
            || prov.contains("उत्तरपद-खण्डः")
            || prov.contains("सन्दिग्ध-स्वरितः"));
    Some(BulletLine {
        raw: ln.to_string(),
        pref: c[1].to_string(),
        head,
        prov,
        trail: c[4].to_string(),
        is_arrow,
        is_flagged,
    })
}

fn starts_with_vowel(tok: &str) -> bool {
    let b = sanscript::accent::strip_accents(tok);
    b.chars().next().is_some_and(|c| {
        matches!(
            c,
            'अ' | 'आ' | 'इ' | 'ई' | 'उ' | 'ऊ' | 'ऋ' | 'ॠ' | 'ऌ' | 'ए' | 'ऐ' | 'ओ' | 'औ'
        )
    })
}

fn infer_self_corpus(path: &Path, block_title: &str) -> Option<&'static str> {
    if block_title.contains("तैत्तिरीय-ब्राह्मणम्") {
        return Some("TB");
    }
    if block_title.contains("तैत्तिरीय-काठकम्") {
        return Some("TK");
    }
    if block_title.contains("काठकम्") {
        return Some("KS");
    }
    if block_title.contains("मैत्रायणीयम्") {
        return Some("MS");
    }
    let ps = path.to_string_lossy();
    if ps.contains("/maitrAyaNIyam/") {
        Some("MS")
    } else if ps.contains("/kaTha-kapiShTalAH/") {
        Some("KS")
    } else if ps.contains("/taittirIyam/") && ps.contains("/brAhmaNam/") {
        Some("TB")
    } else if ps.contains("/taittirIyam/") && ps.contains("/kAThakam/") {
        Some("TK")
    } else if ps.contains("/taittirIyam/") && ps.contains("/saMhitA/") {
        Some("TS")
    } else {
        None
    }
}

fn format_corpus_tags(
    pada: &str,
    rule_hint: &str,
    counter: &VedicCorpusCounter,
    forbid: Option<&str>,
) -> Vec<String> {
    let has_acc = pada.contains('᳓') || pada.contains('᳙');
    let allow_stem = has_acc && is_declinable_nominal(pada, rule_hint);
    let mut out = Vec::new();
    for &cp in MAJOR_CORPORA {
        if forbid == Some(cp) {
            continue;
        }
        let (m, n) = counter.count_with_stem(pada, cp, allow_stem);
        if let Some(fmt) = format_corpus_count(cp, m, Some(n)) {
            out.push(fmt);
        }
    }
    out
}

fn lookup_dict_tags(pada: &str, lex: &mut UnifiedVedicLexicon) -> Vec<String> {
    let (_, marks) = syllables_with_marks(pada);
    let key = normalize_lookup_key(pada);
    let acc_map = lex.lookup_form(&key);
    let mut out = Vec::new();
    if let Some(srcs) = acc_map.get(&marks) {
        for tag in ["MW", "Macdonell", "Lanman", "Whitney"] {
            if srcs.get(tag).copied().unwrap_or(0) > 0 {
                out.push(format!("*{tag}*"));
            }
        }
    }
    out
}

fn kosha_entries(bare: &str) -> Vec<PadaEntry<'static>> {
    let norm = bare.replace('ँ', "ं").replace('-', "");
    let slp = deva_to_slp(&norm);
    let mut res = kosha_get_slp(&slp);
    if res.is_empty() && slp.contains('M') {
        let alt = super::kosha::restore_homorganic_nasals_slp(&slp);
        if alt != slp {
            res = kosha_get_slp(&alt);
        }
    }
    res
}

fn format_justified_line(
    pref: &str,
    pada: &str,
    base_rule: &str,
    counter: &VedicCorpusCounter,
    lex: &mut UnifiedVedicLexicon,
    forbid: Option<&str>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !base_rule.is_empty() {
        parts.push(base_rule.to_string());
    }
    let ctags = format_corpus_tags(pada, base_rule, counter, forbid);
    parts.extend(ctags);
    if parts.is_empty() {
        parts.extend(lookup_dict_tags(pada, lex));
    }
    if parts.is_empty() {
        parts.push("प्रातिपदिकस्वरः पा॰ ३.१.४".to_string());
    }
    format!("{pref}{pada} ({})", parts.join(", "))
}

fn try_sandhi_leak_normalize(
    tok: &str,
    counter: &VedicCorpusCounter,
    lex: &mut UnifiedVedicLexicon,
    forbid: Option<&str>,
) -> Option<(String, String)> {
    let acc_cnt = tok.chars().filter(|&c| c == '᳓' || c == '᳙').count();
    if acc_cnt != 1 {
        return None;
    }
    let bare_hyph = sanscript::accent::strip_accents(tok);
    let (_, mks) = syllables_with_marks(tok);
    let mut candidates: Vec<(String, &'static str)> = Vec::new();

    // 1. Trailing external parasavarṇa / sandhi-final leaks
    for (suf, rep, note) in [
        ("ङ्", "म्", "अनुस्वारपरसवर्णः पा॰ ८.४.५८"),
        ("ञ्", "म्", "अनुस्वारपरसवर्णः पा॰ ८.४.५८"),
        ("न्", "म्", "अनुस्वारपरसवर्णः पा॰ ८.४.५८"),
        ("ँ", "म्", "अनुनासिकसन्धिः"),
        ("ो", "ः", "हशि च / अतो रोरप्लुतादप्लुते पा॰ ६.१.११३–११४"),
        ("स्", "ः", "विसर्जनीयस्य सः पा॰ ८.३.३४"),
        ("श्", "ः", "स्तोः श्चुना श्चुः पा॰ ८.४.४०"),
        ("ष्", "ः", "विसर्गसन्धिः पा॰ ८.३.३४"),
        ("र्", "ः", "ससजुषो रुः पा॰ ८.२.६६"),
        ("थ्", "त्", "सन्धि-पाठः"),
        ("द्", "त्", "जश्त्वम् पा॰ ८.२.३९"),
    ] {
        if let Some(stem) = bare_hyph.strip_suffix(suf) {
            if stem.chars().count() >= 2 {
                candidates.push((format!("{stem}{rep}"), note));
            }
        }
    }
    // 2. Leading geminate consonant leaked across word boundary (ज्जनुषम् -> जनुषम्)
    let chars: Vec<char> = bare_hyph.chars().collect();
    if chars.len() >= 4 && chars[1] == '्' && chars[0] == chars[2] {
        let stripped: String = chars[2..].iter().collect();
        candidates.push((stripped, "द्वित्व-सन्धिः"));
    }
    if let Some(rest) = bare_hyph.strip_prefix("च्छ") {
        candidates.push((format!("छ{rest}"), "छे च पा॰ ६.१.७३"));
        candidates.push((format!("श{rest}"), "शश्छोऽटि पा॰ ८.४.६३"));
    }
    // 3. MS/KS single छ -> च्छ, क्श -> ख्य
    if bare_hyph.contains('छ') && !bare_hyph.contains("च्छ") {
        candidates.push((bare_hyph.replace('छ', "च्छ"), "छान्दस-लेखनम् (छ→च्छ)"));
    }
    if bare_hyph.contains("क्श") {
        candidates.push((bare_hyph.replace("क्श", "ख्य"), "मैत्रायणीय-लेखनम् (क्श→ख्य)"));
    }

    for (cand_bare, note) in candidates {
        let cand_syls = syllables_with_marks(&cand_bare).0.len();
        if cand_syls != mks.len() {
            continue;
        }
        let cand_us = fast_apply_us_marks(&cand_bare, &mks);
        let ctags = format_corpus_tags(&cand_us, "", counter, forbid);
        let dtags = lookup_dict_tags(&cand_us, lex);
        let kents = kosha_entries(&cand_bare);
        if !ctags.is_empty() || !dtags.is_empty() || !kents.is_empty() {
            let mut parts: Vec<String> = Vec::new();
            parts.extend(ctags);
            if parts.is_empty() {
                parts.extend(dtags);
            }
            if parts.is_empty() {
                // Kosha recognized — pick basic rule matching accent position
                let acc_idx = mks.iter().position(|m| !m.is_empty()).unwrap_or(0);
                if acc_idx + 1 == cand_syls && cand_syls >= 2 {
                    parts.push("फिषोऽन्त उदात्तः फि॰ १.१".to_string());
                } else {
                    parts.push("प्रातिपदिकस्वरः पा॰ ३.१.४".to_string());
                }
            }
            parts.push(note.to_string());
            return Some((cand_us, parts.join(", ")));
        }
    }
    None
}

#[derive(Debug, Default, Clone)]
pub struct SplitRepairStats {
    pub files_scanned: usize,
    pub files_changed: usize,
    pub exact_rewrites: usize,
    pub compound_rejoins: usize,
    pub sandhi_normalizations: usize,
    pub bare_tags_pruned: usize,
    pub nonvoc_8119_fixed: usize,
    pub spurious_8166_fixed: usize,
    pub non_init_61198_fixed: usize,
}

pub fn repair_splits_in_markdown(
    markdown_text: &str,
    file_path: &Path,
    counter: &VedicCorpusCounter,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
) -> (String, SplitRepairStats) {
    let mut stats = SplitRepairStats::default();
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") {
        return (markdown_text.to_string(), stats);
    }

    let raw_matches =
        details_common::parse_details(markdown_text, None, false, true, false, true)
            .unwrap_or_default();
    if raw_matches.is_empty() {
        return (markdown_text.to_string(), stats);
    }
    let cmap = CharMap::new(markdown_text);
    let js_spans: Vec<(usize, usize)> = details_common::get_js_include_spans(markdown_text)
        .into_iter()
        .map(|(a, b)| (cmap.byte_index(a), cmap.byte_index(b)))
        .collect();
    let in_js = |bp: usize| js_spans.iter().any(|&(a, b)| bp >= a && bp < b);

    let mut block_edits: Vec<(usize, usize, String)> = Vec::new();
    let mut touched_any_block = false;

    for m in raw_matches {
        let start_b = cmap.byte_index(m.start);
        if in_js(start_b) || !m.title.starts_with("पद-पाठः (यान्त्रिकः") {
            continue;
        }
        if m.body_raw.contains("Non-differing pada-s") {
            continue;
        }

        let forbid = infer_self_corpus(file_path, &m.title);
        let raw_lines: Vec<&str> = m.body_raw.lines().collect();
        let parsed: Vec<Option<BulletLine>> =
            raw_lines.iter().map(|ln| parse_bullet_line(ln)).collect();
        let mut bullet_order_bare: Vec<String> = Vec::new();
        let mut line_to_bidx: Vec<Option<usize>> = vec![None; raw_lines.len()];
        for (li, opt) in parsed.iter().enumerate() {
            if let Some(b) = opt {
                let rtok = if b.is_arrow {
                    b.head
                        .split_once('→')
                        .map(|(_, r)| r.trim().trim_matches('*'))
                        .unwrap_or(&b.head)
                } else {
                    b.head.trim_matches('*')
                };
                line_to_bidx[li] = Some(bullet_order_bare.len());
                bullet_order_bare.push(sanscript::accent::strip_accents(rtok).replace('-', ""));
            }
        }

        let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len());
        let mut blk_changed = false;
        let mut i = 0usize;

        while i < raw_lines.len() {
            let Some(cur) = &parsed[i] else {
                out_lines.push(raw_lines[i].to_string());
                i += 1;
                continue;
            };

            let nxt1 = parsed.get(i + 1).and_then(|o| o.as_ref());
            let nxt2 = parsed.get(i + 2).and_then(|o| o.as_ref());

            // --- Stage 1a: Exact 3-token split rejoins ---
            if let (Some(b1), Some(b2)) = (nxt1, nxt2) {
                if cur.is_flagged || b1.is_flagged || b2.is_flagged {
                    let h0 = cur.head.as_str();
                    let h1 = b1.head.as_str();
                    let h2 = b2.head.as_str();
                    if h0 == "अष्टा᳓" && h1 == "कप्" && matches!(h2, "आलन्" | "आलम्" | "आलाः") {
                        let joined = if h2 == "आलाः" {
                            "अष्टा᳓-कपालाः"
                        } else {
                            "अष्टा᳓-कपालम्"
                        };
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            joined,
                            "तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२ / ६.२.२९",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 3;
                        continue;
                    }
                    if h0 == "अ᳓व" && h1 == "रुन्" && matches!(h2, "द्वे" | "धे") {
                        out_lines.push(cur.raw.clone());
                        out_lines.push(format_justified_line(
                            &b1.pref,
                            "रुन्धे",
                            "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 3;
                        continue;
                    }
                    if h0 == "पव" && h1 == "साः" && h2 == "इ᳓ति" {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "पवसे",
                            "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८; लोपः शाकल्यस्य पा॰ ८.३.१९",
                            counter,
                            lex,
                            forbid,
                        ));
                        out_lines.push(b2.raw.clone());
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 3;
                        continue;
                    }
                    if h0 == "अवीव" && h1 == "साः" && h2 == "इ᳓ति" {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "अवीवसे",
                            "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८; लोपः शाकल्यस्य पा॰ ८.३.१९",
                            counter,
                            lex,
                            forbid,
                        ));
                        out_lines.push(b2.raw.clone());
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 3;
                        continue;
                    }
                }
            }

            // --- Stage 1b: Exact 2-token split rejoins ---
            if let Some(b1) = nxt1 {
                if cur.is_flagged || b1.is_flagged {
                    let h0 = cur.head.as_str();
                    let h1 = b1.head.as_str();
                    let exact2: Option<Vec<(&str, &str)>> = match (h0, h1) {
                        ("वीः", "य᳙न्" | "य᳙म्") => {
                            Some(vec![("वीर्य᳙म्", "तित्स्वरितम् पा॰ ६.१.१८५")])
                        }
                        ("अनुः", "टु᳓क्" | "टु᳓प्" | "ष्टु᳓क्") => {
                            Some(vec![("अनु-ष्टु᳓क्", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९")])
                        }
                        ("अर्ध्", "नुवन्") => {
                            Some(vec![("आर्ध्नुवन्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८")])
                        }
                        ("रुत्", "रा᳓या" | "रा᳓य") => {
                            Some(vec![("रुद्रा᳓य", "उणा॰ २.२२ रक् प्रत्ययस्वरः पा॰ ३.१.३")])
                        }
                        ("रुत्", "र᳓न्" | "र᳓म्") => {
                            Some(vec![("रुद्र᳓म्", "उणा॰ २.२२ रक् प्रत्ययस्वरः पा॰ ३.१.३")])
                        }
                        ("अ᳓ग", "छन्") => {
                            Some(vec![("अ᳓गच्छन्", "लुङ्लङ्लृङ्क्ष्वडुदात्तः पा॰ ६.४.७१")])
                        }
                        ("अग", "छन्") => {
                            Some(vec![("अगच्छन्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८")])
                        }
                        ("द᳓श", "हूतः") => {
                            Some(vec![("द᳓श-हूतः", "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१")])
                        }
                        ("ऊ᳓र्ण", "म्रदम्") => {
                            Some(vec![("ऊ᳓र्ण-म्रदम्", "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१")])
                        }
                        ("दा᳓न᳓" | "दा᳓न", "कामाः") => {
                            Some(vec![("दा᳓न-कामाः", "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१")])
                        }
                        ("प्र᳓तिष्ठि", "तिः") => {
                            Some(vec![("प्र᳓ति-ष्ठितिः", "तादौ च निति कृत्यतौ पा॰ ६.२.५०")])
                        }
                        ("अहु" | "आहु", "तिः") => {
                            Some(vec![("आ᳓-हुतिः", "तादौ च निति कृत्यतौ पा॰ ६.२.५०")])
                        }
                        ("अ᳓न्नवन्", "तङ्" | "तम्") => {
                            Some(vec![("अ᳓न्न-वन्तम्", "मतुप् पा॰ ३.१.४")])
                        }
                        ("ज्यो᳓तिः", "मट्" | "मत्") => {
                            Some(vec![("ज्यो᳓तिष्-मत्", "मतुप् पा॰ ३.१.४")])
                        }
                        ("अ᳓वी", "रहणाः") => Some(vec![(
                            "अ᳓-वीर-हणाः",
                            "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२",
                        )]),
                        ("स्व᳓म्", "कृतः") => Some(vec![(
                            "स्व᳓-कृतः",
                            "तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२",
                        )]),
                        ("अ᳓-च्छिन्न", "रायम्") => Some(vec![(
                            "अ᳓-च्छिन्न-रायम्",
                            "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१",
                        )]),
                        ("पश्चिमाः", "क᳓म्") => {
                            Some(vec![("पश्चिम-अर्क᳓म्", "समासस्य पा॰ ६.१.२२३")])
                        }
                        ("अग्निः᳓", "मीळे") => Some(vec![
                            ("अग्नि᳓म्", "उणा॰ ४.५० नि प्रत्ययस्वरः पा॰ ३.१.३"),
                            ("ईळे", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८"),
                        ]),
                        _ => None,
                    };
                    if let Some(items) = exact2 {
                        for (tok, rule) in items {
                            out_lines.push(format_justified_line(
                                &cur.pref, tok, rule, counter, lex, forbid,
                            ));
                        }
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 2;
                        continue;
                    }
                    // `वैश्वः` + `देवम् → **देव᳓म्**` -> `वैश्व-देव᳓म्` (non-arrow)
                    if h0 == "वैश्वः" && (h1 == "देव᳓म्" || h1 == "देवम् → **देव᳓म्**") {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "वैश्व-देव᳓म्",
                            "समासस्य पा॰ ६.१.२२३",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 2;
                        continue;
                    }
                    // `प्रतिज` + `ग्रह्` (+ optional `उषः`)
                    if h0 == "प्रतिज" && h1 == "ग्रह्" {
                        if let Some(b2) = nxt2 {
                            let h2b = sanscript::accent::strip_accents(&b2.head);
                            if h2b == "उषः" || h2b == "हुषः" {
                                out_lines.push(format_justified_line(
                                    &cur.pref,
                                    "प्रति-जग्रहुषः᳓",
                                    "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९, क्वसु प्रत्ययस्वरः पा॰ ३.१.३",
                                    counter,
                                    lex,
                                    forbid,
                                ));
                                stats.exact_rewrites += 1;
                                blk_changed = true;
                                i += 3;
                                continue;
                            }
                        }
                    }

                    // --- Stage 2: General attested compound rejoin (prev accented + cur 0-accent flagged) ---
                    let cur_acc = cur.head.chars().filter(|&c| c == '᳓' || c == '᳙').count();
                    let b1_acc = b1.head.chars().filter(|&c| c == '᳓' || c == '᳙').count();
                    if !cur.is_arrow
                        && !b1.is_arrow
                        && cur_acc == 1
                        && b1_acc == 0
                        && b1.is_flagged
                        && (b1.prov.contains("उत्तरपद-खण्डः")
                            || b1.prov.contains("अस्वरित-मूलम्"))
                    {
                        let p0_bare = sanscript::accent::strip_accents(&cur.head);
                        let p1_bare = sanscript::accent::strip_accents(&b1.head).replace('-', "");
                        let p0_stem = p0_bare.trim_end_matches('ः');
                        let (_, p0_mks) = syllables_with_marks(&cur.head);
                        let p1_syls = syllables_with_marks(&p1_bare).0.len();
                        if !p0_stem.is_empty() && !p1_bare.is_empty() && p1_syls >= 1 {
                            let joined_plain = format!("{}{}", p0_stem.replace('-', ""), p1_bare);
                            let joined_hyph = format!("{p0_stem}-{p1_bare}");
                            let mut joined_mks = p0_mks.clone();
                            joined_mks.extend(std::iter::repeat_n(String::new(), p1_syls));

                            let key = normalize_lookup_key(&joined_plain);
                            let lex_hit = lex
                                .lookup_form(&key)
                                .get(&joined_mks)
                                .is_some_and(|srcs| srcs.values().sum::<i64>() > 0);
                            let joined_us_hyph = if p0_bare.ends_with('ः') {
                                let p0_us_no_v = cur.head.trim_end_matches('ः');
                                format!("{p0_us_no_v}-{p1_bare}")
                            } else {
                                format!("{}-{p1_bare}", cur.head)
                            };
                            let ctags = format_corpus_tags(&joined_us_hyph, "", counter, forbid);
                            let kosha_sub = kosha_entries(&joined_plain)
                                .iter()
                                .any(|e| matches!(e, PadaEntry::Subanta(_)));
                            if lex_hit || !ctags.is_empty() || kosha_sub {
                                let rule = if p0_stem == "अ" || p0_stem == "अन्" {
                                    "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
                                } else {
                                    "बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२"
                                };
                                let _ = joined_hyph;
                                out_lines.push(format_justified_line(
                                    &cur.pref,
                                    &joined_us_hyph,
                                    rule,
                                    counter,
                                    lex,
                                    forbid,
                                ));
                                stats.compound_rejoins += 1;
                                blk_changed = true;
                                i += 2;
                                continue;
                            }
                        }
                    }
                }
            }

            // --- Stage 1c: Single-token exact fixes on flagged bullets ---
            if cur.is_flagged {
                match cur.head.as_str() {
                    "आ᳓पउन्दन्तु" => {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "आ᳓पः",
                            "प्रातिपदिकस्वरः पा॰ ३.१.४",
                            counter,
                            lex,
                            forbid,
                        ));
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "उन्दन्तु",
                            "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 1;
                        continue;
                    }
                    "श्चस्वा᳓हा" => {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "च",
                            "अनुदात्तम्, पा॰ ८.१.१८",
                            counter,
                            lex,
                            forbid,
                        ));
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "स्वा᳓हा",
                            "निपातः आद्युदात्तः फि॰ ४.१२",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 1;
                        continue;
                    }
                    "नाः" if nxt1.is_some_and(|n| starts_with_vowel(&n.head)) => {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "नः",
                            "अनुदात्तम्, पा॰ ८.१.२१; लोपः शाकल्यस्य पा॰ ८.३.१९",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 1;
                        continue;
                    }
                    "अग्नाः" if nxt1.is_some_and(|n| starts_with_vowel(&n.head)) => {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "अग्ने",
                            "अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९; लोपः शाकल्यस्य पा॰ ८.३.१९",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 1;
                        continue;
                    }
                    "धुवते" => {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "धुवते",
                            "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 1;
                        continue;
                    }
                    "कृतच्छिरः᳓" => {
                        out_lines.push(format_justified_line(
                            &cur.pref,
                            "कृत-शिरः᳓",
                            "समासस्य पा॰ ६.१.२२३; शश्छोऽटि पा॰ ८.४.६३",
                            counter,
                            lex,
                            forbid,
                        ));
                        stats.exact_rewrites += 1;
                        blk_changed = true;
                        i += 1;
                        continue;
                    }
                    _ => {}
                }

                // --- Stage 3: General external sandhi-leak normalization ---
                if let Some((fixed_us, fixed_prov)) =
                    try_sandhi_leak_normalize(&cur.head, counter, lex, forbid)
                {
                    out_lines.push(format!("{}{fixed_us} ({fixed_prov}){}", cur.pref, cur.trail));
                    stats.sandhi_normalizations += 1;
                    blk_changed = true;
                    i += 1;
                    continue;
                }
            }

            // --- Stage 4: General audit cleanup on ALL bullets (sandhi leaks, non-vocative 8.1.19, bare 0-count corpus tags) ---
            let mut eff_head = cur.head.clone();
            let mut eff_prov = cur.prov.clone();
            let mut line_mod = false;

            // 4a. Unsandhi auditor-flagged sandhi leaks (non-arrow bullets)
            if !cur.is_arrow {
                if let Some((fixed_us, rule_note)) = unsandhi_auditor_leak(&eff_head) {
                    eff_head = fixed_us;
                    let ctags = format_corpus_tags(&eff_head, rule_note, counter, forbid);
                    let mut p_clean = clean_prov_punct(&eff_prov);
                    if !p_clean.contains(rule_note) {
                        if p_clean.is_empty() {
                            p_clean = rule_note.to_string();
                        } else {
                            p_clean = format!("{rule_note}, {p_clean}");
                        }
                    }
                    for ct in ctags {
                        let tag_id = ct.split('-').next().unwrap_or("");
                        if !tag_id.is_empty() && !p_clean.contains(tag_id) {
                            p_clean = format!("{p_clean}, {ct}");
                        }
                    }
                    eff_prov = p_clean;
                    stats.sandhi_normalizations += 1;
                    line_mod = true;
                }
            }

            // 4b. Remove bogus non-vocative पा॰ ८.१.१९ on accented/oblique/finite bullets
            let ref_tok = if cur.is_arrow {
                eff_head
                    .split_once('→')
                    .map(|(_, r)| r.trim().trim_matches('*').to_string())
                    .unwrap_or_else(|| eff_head.clone())
            } else {
                eff_head.clone()
            };
            if is_nonvoc_8119(&ref_tok, &eff_prov) {
                let stripped = re_bogus_8119_clause().replace_all(&eff_prov, "").into_owned();
                let mut p_clean = clean_prov_punct(&stripped);
                let has_acc = ref_tok.contains('᳓') || ref_tok.contains('᳙');
                let bare_ref = sanscript::accent::strip_accents(&ref_tok).replace('-', "");
                let verb_ends = [
                    "ति", "न्ति", "न्ते", "सि", "मि", "मः", "तु", "न्तु", "ताम्", "मसि", "आमि",
                    "आसि", "अत्", "ईत्", "उः",
                ];
                if !has_acc
                    && (verb_ends.iter().any(|s| bare_ref.ends_with(s))
                        || kosha_entries(&bare_ref)
                            .iter()
                            .any(|e| matches!(e, PadaEntry::Tinanta(_))))
                {
                    if p_clean.is_empty() {
                        p_clean = "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८".to_string();
                    } else if !p_clean.contains("८.१.२८") {
                        p_clean = format!("तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, {p_clean}");
                    }
                }
                eff_prov = p_clean;
                stats.nonvoc_8119_fixed += 1;
                line_mod = true;
            }

            // 4c. Prune legacy uncounted bare `*CORPUS*` tags (0 hits after backfill)
            if let Some(pruned) = prune_bare_corpus_tags(&eff_prov) {
                eff_prov = pruned;
                stats.bare_tags_pruned += 1;
                line_mod = true;
            }

            // 4d. Remove spurious `पा॰ ८.१.६६` when NO preceding `यद्`/`च`/`वा` exists in the block
            let bidx = line_to_bidx.get(i).copied().flatten().unwrap_or(0);
            if eff_prov.contains("८.१.६६")
                && !["८.१.२८", "८.१.५९", "८.१.६४", "मुख्यवाक्य", "अनेकाख्यात", "चवायोग", "पादादि"]
                    .iter()
                    .any(|t| eff_prov.contains(t))
            {
                let has_prec_yad = bullet_order_bare[..bidx]
                    .iter()
                    .any(|w| is_yad_or_ca_va(w));
                if !has_prec_yad {
                    let stripped = re_bogus_8166_clause().replace_all(&eff_prov, "").into_owned();
                    eff_prov = clean_prov_punct(&stripped);
                    stats.spurious_8166_fixed += 1;
                    line_mod = true;
                }
            }

            // 4e. Remove spurious non-initial `पा॰ ६.१.१९८` vocative at `bidx > 0`
            // (when not after `आह`/`उवाच`/`आहुः`/`इति`, and without `८.१.७२`, and when the word is not a pure vocative)
            if bidx > 0
                && (ref_tok.contains('᳓') || ref_tok.contains('᳙'))
                && eff_prov.contains("६.१.१९८")
                && !eff_prov.contains("८.१.७२")
                && !eff_prov.contains("मते")
            {
                let prev_b = bullet_order_bare.get(bidx - 1).map(|s| s.as_str()).unwrap_or("");
                let at_quote = matches!(prev_b, "आह" | "उवाच" | "आहुः" | "इति");
                if !at_quote {
                    let stripped = re_bogus_61198_clause().replace_all(&eff_prov, "").into_owned();
                    let cleaned = clean_prov_punct(&stripped);
                    if cleaned != eff_prov.trim() {
                        eff_prov = cleaned;
                        stats.non_init_61198_fixed += 1;
                        line_mod = true;
                    }
                }
            }

            // 4f. Fix `कर्ता` under `पा॰ ८.१.२८` (`न लुट् पा॰ ८.१.२९`)
            let bare_ref_4f = sanscript::accent::strip_accents(&ref_tok).replace('-', "");
            if bare_ref_4f == "कर्ता"
                && !ref_tok.contains('᳓')
                && !ref_tok.contains('᳙')
                && eff_prov.contains("८.१.२८")
                && !eff_prov.contains("८.१.२९")
            {
                eff_prov = eff_prov.replace(
                    "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८",
                    "अपादादिः आमन्त्रितम् / लुट्-अपवादः पा॰ ८.१.२९",
                );
                line_mod = true;
            }

            if line_mod {
                blk_changed = true;
                if eff_prov.is_empty() {
                    // Leave bare so trailing `recover_mula_in_markdown` justifies it cleanly!
                    out_lines.push(format!("{}{eff_head}{}", cur.pref, cur.trail));
                } else {
                    out_lines.push(format!("{}{eff_head} ({eff_prov}){}", cur.pref, cur.trail));
                }
            } else {
                out_lines.push(cur.raw.clone());
            }
            i += 1;
        }

        if blk_changed {
            touched_any_block = true;
            let new_body = out_lines.join("\n");
            let new_title = if m.title.contains("व्यत्यस्त-स्वराः") {
                let n_tot = out_lines
                    .iter()
                    .filter(|l| l.trim_start().starts_with("- "))
                    .count();
                let n_vyat = out_lines
                    .iter()
                    .filter(|l| l.trim_start().starts_with("- ") && l.contains(" → **"))
                    .count();
                let re_cnt = Regex::new(r"\d+/\d+\s+व्यत्यस्त-स्वराः").unwrap();
                if n_vyat == 0 {
                    Regex::new(r"\s*-\s*\d+/\d+\s+व्यत्यस्त-स्वराः")
                        .unwrap()
                        .replace(&m.title, "")
                        .to_string()
                } else {
                    re_cnt
                        .replace(&m.title, format!("{n_vyat}/{n_tot} व्यत्यस्त-स्वराः"))
                        .to_string()
                }
            } else {
                m.title.clone()
            };
            let new_blk = format!(
                "<details><summary>{}</summary>\n\n{}\n</details>",
                new_title,
                new_body.trim()
            );
            block_edits.push((start_b, cmap.byte_index(m.end), new_blk));
        }
    }

    let mut working = if !block_edits.is_empty() {
        block_edits.sort_by_key(|e| e.0);
        let mut out = String::with_capacity(markdown_text.len() + 512);
        let mut last = 0usize;
        for (s, e, rep) in block_edits {
            out.push_str(&markdown_text[last..s]);
            out.push_str(&rep);
            last = e;
        }
        out.push_str(&markdown_text[last..]);
        out
    } else {
        markdown_text.to_string()
    };

    if touched_any_block {
        let (rechecked, _) = recover_mula_in_markdown(&working, file_path, counter, lex, tables);
        working = rechecked;
    }

    if working != markdown_text {
        stats.files_changed = 1;
    }
    stats.files_scanned = 1;
    (working, stats)
}

pub fn repair_splits_paths(paths: &[PathBuf], write: bool) -> Result<Value, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for p in paths {
        if p.is_file() {
            files.push(p.clone());
        } else if p.is_dir() {
            for e in WalkDir::new(p).into_iter().filter_map(|e| e.ok()) {
                if !e.file_type().is_file() {
                    continue;
                }
                let ep = e.into_path();
                if ep.extension().and_then(|s| s.to_str()) != Some("md") {
                    continue;
                }
                let ps = ep.to_string_lossy();
                if ps.contains("/vishvAsa-prastutiH/") || ps.contains("/mUlam/") {
                    continue;
                }
                files.push(ep);
            }
        }
    }
    files.sort();
    files.dedup();

    let base_lex = UnifiedVedicLexicon::load_or_build(true, false);
    let tables = load_grammar_tables(None);
    let counter = VedicCorpusCounter::load_or_build(None, None, None, false);

    let process_one = |fp: &Path, lex: &mut UnifiedVedicLexicon| -> Result<SplitRepairStats, String> {
        let Ok(orig) = fs::read_to_string(fp) else {
            return Ok(SplitRepairStats::default());
        };
        if !orig.contains("पद-पाठः (यान्त्रिकः") {
            return Ok(SplitRepairStats::default());
        }
        let (updated, st) = repair_splits_in_markdown(&orig, fp, &counter, lex, &tables);
        if write && updated != orig {
            fs::write(fp, updated).map_err(|e| format!("write {}: {e}", fp.display()))?;
        }
        Ok(st)
    };

    let results: Vec<Result<SplitRepairStats, String>> =
        if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(2).build() {
            pool.install(|| {
                files
                    .par_iter()
                    .map_init(|| base_lex.clone(), |lex, fp| process_one(fp, lex))
                    .collect()
            })
        } else {
            let mut lex = base_lex;
            files.iter().map(|fp| process_one(fp, &mut lex)).collect()
        };

    let mut tot = SplitRepairStats::default();
    for r in results {
        let st = r?;
        tot.files_scanned += st.files_scanned;
        tot.files_changed += st.files_changed;
        tot.exact_rewrites += st.exact_rewrites;
        tot.compound_rejoins += st.compound_rejoins;
        tot.sandhi_normalizations += st.sandhi_normalizations;
        tot.bare_tags_pruned += st.bare_tags_pruned;
        tot.nonvoc_8119_fixed += st.nonvoc_8119_fixed;
        tot.spurious_8166_fixed += st.spurious_8166_fixed;
        tot.non_init_61198_fixed += st.non_init_61198_fixed;
    }
    Ok(json!({
        "files_scanned": tot.files_scanned,
        "files_changed": tot.files_changed,
        "exact_rewrites": tot.exact_rewrites,
        "compound_rejoins": tot.compound_rejoins,
        "sandhi_normalizations": tot.sandhi_normalizations,
        "bare_tags_pruned": tot.bare_tags_pruned,
        "nonvoc_8119_fixed": tot.nonvoc_8119_fixed,
        "spurious_8166_fixed": tot.spurious_8166_fixed,
        "non_init_61198_fixed": tot.non_init_61198_fixed,
        "write": write,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_split_repair_rejoins_and_sandhi_normalizes() {
        let mut lex = UnifiedVedicLexicon::default();
        // Seed lexical attestation for चमस᳓म् so the test does not depend on local vidyut-kosha data in CI.
        let mut mw_src = HashMap::new();
        mw_src.insert("MW".to_string(), 1);
        let mut camasa_acc = HashMap::new();
        camasa_acc.insert(vec![String::new(), String::new(), "U".to_string()], mw_src);
        lex.form_accents.insert("चमसम्".to_string(), camasa_acc);
        let tables = load_grammar_tables(None);
        let counter = VedicCorpusCounter::new();
        let md = concat!(
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- अष्टा᳓ (प्रातिपदिकस्वरः पा॰ ३.१.४)\n",
            "- कप् (सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्)\n",
            "- आलन् (सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्)\n",
            "- वीः (सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्)\n",
            "- य᳙न् (सन्दिग्ध-विच्छेदः)\n",
            "- आ᳓पउन्दन्तु (सन्दिग्ध-विच्छेदः)\n",
            "- नाः (सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्)\n",
            "- आ᳓गात् (पादादिः)\n",
            "- ऊ᳓र्ण (*RV*-1)\n",
            "- म्रदम् (सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्)\n",
            "- चमस᳓ङ् (सन्दिग्ध-विच्छेदः)\n",
            "</details>\n",
        );
        let (out, st) = repair_splits_in_markdown(
            md,
            Path::new("/tmp/test.md"),
            &counter,
            &mut lex,
            &tables,
        );
        assert!(out.contains("- अष्टा᳓-कपालम् ("), "expected अष्टा᳓-कपालम्:\n{out}");
        assert!(out.contains("- वीर्य᳙म् ("), "expected वीर्य᳙म्:\n{out}");
        assert!(out.contains("- आ᳓पः (") && out.contains("- उन्दन्तु ("), "expected आ᳓पः + उन्दन्तु:\n{out}");
        assert!(out.contains("- नः (अनुदात्तम्, पा॰ ८.१.२१"), "expected नः before आ᳓गात्:\n{out}");
        assert!(out.contains("- ऊ᳓र्ण-म्रदम् ("), "expected ऊ᳓र्ण-म्रदम्:\n{out}");
        assert!(out.contains("- चमस᳓म् ("), "expected चमस᳓ङ् -> चमस᳓म्:\n{out}");
        assert_eq!(st.files_changed, 1);
    }

    #[test]
    fn test_stage4_bare_tags_nonvoc_8119_and_sandhi_leaks() {
        let mut lex = UnifiedVedicLexicon::default();
        let tables = load_grammar_tables(None);
        let counter = VedicCorpusCounter::new();
        let md = concat!(
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- देव᳓-हितम् (*RV*-6, *SB-M*-1, *SB-K*, *VS-M*-3)\n",
            "- नमः᳓ (*TS*)\n",
            "- णः (अनुदात्तम्, पा॰ ८.१.२१)\n",
            "- छृण᳓त्तु (पादादिः)\n",
            "- भवति (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n",
            "- देव᳓स्य (आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n",
            "</details>\n",
        );
        let (out, st) = repair_splits_in_markdown(
            md,
            Path::new("/tmp/test4.md"),
            &counter,
            &mut lex,
            &tables,
        );
        assert!(out.contains("- देव᳓-हितम् (*RV*-6, *SB-M*-1, *VS-M*-3)"), "bare *SB-K* must be pruned:\n{out}");
        assert!(!out.contains("- नमः᳓ (*TS*)") && !out.contains("- नमः᳓\n"), "empty prov after bare tag prune must be re-justified:\n{out}");
        assert!(out.contains("- नः (णत्वम् पा॰ ८.४.२७"), "णः must unsandhi to नः:\n{out}");
        assert!(out.contains("- शृण᳓त्तु (शश्छोऽटि पा॰ ८.४.६३"), "छृण᳓त्तु must unsandhi to शृण᳓त्तु:\n{out}");
        assert!(out.contains("- भवति (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)"), "भवति under 8.1.19 must become 8.1.28:\n{out}");
        assert!(!out.contains("देव᳓स्य (आमन्त्रितम्"), "accented genitive देव᳓स्य must not cite 8.1.19:\n{out}");
        assert_eq!(st.bare_tags_pruned, 2);
        assert_eq!(st.nonvoc_8119_fixed, 2);

        // Verify spurious 8.1.66 without yad and non-initial 6.1.198 cleanup
        let md2 = concat!(
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- अ᳓ग्निः (*TS*-100)\n",
            "- उ᳓प-भृत् (पादादावामन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, *TS*-1)\n",
            "- प्रा᳓पयेत् (यद्वृत्तान्नित्यम् पा॰ ८.१.६६, णिच् पा॰ ३.१.३)\n",
            "</details>\n",
        );
        let (out2, st2) = repair_splits_in_markdown(
            md2,
            Path::new("/tmp/test4b.md"),
            &counter,
            &mut lex,
            &tables,
        );
        assert!(out2.contains("- उ᳓प-भृत् (*TS*-1)"), "non-initial 6.1.198 must be stripped:\n{out2}");
        assert!(out2.contains("- प्रा᳓पयेत् (णिच् पा॰ ३.१.३)"), "spurious 8.1.66 without yad must be stripped:\n{out2}");
        assert_eq!(st2.spurious_8166_fixed, 1);
        assert_eq!(st2.non_init_61198_fixed, 1);
    }
}
