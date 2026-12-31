//! Pure-Rust recovery of bare `(मूल-पाठः)` and bare no-parens bullets in de-novo / accent-corrected
//! `पद-पाठः (यान्त्रिकः...)` blocks using `VedicCorpusCounter`, `vyutpatti`, `padapatha_fixer`,
//! live `vidyut-kosha`, `UnifiedVedicLexicon`, and verified Pāṇinian vyākaraṇa rules.

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common as details_common;
use rayon::prelude::*;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use vidyut_kosha::entries::{PadaEntry, PratipadikaEntry};
use vidyut_prakriya::args::Vibhakti;
use walkdir::WalkDir;

use super::kosha::kosha_get_slp;
use super::padapatha_fixer::recover_padapatha_provenance;
use super::provenance::{format_corpus_count, is_declinable_nominal, VedicCorpusCounter};
use super::reconciler::syllables_with_marks;
use super::shatapatha_solver::{
    deva_to_slp, fast_scan_deva_syllables, is_dual_accent_word, normalize_lookup_key,
    split_chunk_to_padas_dp, UnifiedVedicLexicon,
};
use super::vyutpatti::{derive_mantra_svara_vyutpatti, load_grammar_tables, GrammarTables, TradPada};

const MAJOR_CORPORA: &[&str] = &[
    "TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS",
];

fn re_bullet_with_prov() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\s*-\s+)([^(\n]+?)\s*\(([^\n]+)\)(.*)$").unwrap())
}

fn re_bare_bullet() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\s*-\s+)([^(\n]+?)\s*$").unwrap())
}

fn is_bare_mula_prov(prov: &str) -> bool {
    matches!(
        prov.trim(),
        "मूल-पाठः"
            | "आरण्यक-पाठः"
            | "शाखा-पाठः"
            | "पाठान्तरम्"
            | "मूल-पाठः (अनाम्नातम्)"
            | "आरण्यक-पाठः (अनाम्नातम्)"
    )
}

fn is_lexicon_only_prov(prov: &str) -> bool {
    let p = prov.trim();
    if p.is_empty() {
        return false;
    }
    p.split(',').all(|part| {
        matches!(
            part.trim(),
            "*MW*" | "*Whitney*" | "*Lanman*" | "*Macdonell*" | "*Böhtlingk*"
        )
    })
}

fn is_recheckable_machine_prov(prov: &str) -> bool {
    let p = prov.trim();
    if is_bare_mula_prov(p) || is_lexicon_only_prov(p) {
        return true;
    }
    matches!(
        p,
        "प्रातिपदिकस्वरः पा॰ ३.१.४"
            | "फिषोऽन्त उदात्तः फि॰ १.१"
            | "एकाच् उदात्तम् पा॰ ६.१.१५८"
            | "स्वरितः पा॰ ६.१.१८५ / ८.२.४"
            | "उत्तरपद-खण्डः (पूर्वपदेन सह समासः)"
            | "पादादिः तिङन्तम्, पा॰ ८.१.२८"
            | "आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
            | "अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
            | "यद्वृत्तान्नित्यम् पा॰ ८.१.६६"
            | "गतिरनन्तरः पा॰ ६.२.४९"
            | "नब्विषयस्यानिसन्तस्य फि॰ २.३"
    )
}

fn has_nominal_case_tail(bare: &str) -> bool {
    [
        "स्य", "भ्यः", "भिः", "एषु", "आसु", "इषु", "उषु", "ायै", "स्यै", "ानाम्", "ईनाम्",
        "आनाम्", "त्वम्", "याः", "ायाम्", "ायाः", "एण", "एन", "अया", "ात्",
    ]
    .iter()
    .any(|suf| bare.ends_with(suf) && bare.chars().count() > suf.chars().count() + 1)
}

fn has_non_vocative_tail(bare: &str) -> bool {
    bare.ends_with('्')
        || bare.ends_with('ः')
        || bare.ends_with("म्")
        || bare.ends_with("क्त")
        || has_nominal_case_tail(bare)
        || bare.ends_with("ाय")
        || bare.ends_with("ाम्")
}

fn has_same_clause_yad_before(all_bare: &[String], idx: usize) -> bool {
    for w in all_bare[..idx].iter().rev() {
        if matches!(
            w.as_str(),
            "तत्" | "तद्" | "सः" | "सा" | "तत्र" | "तदा" | "तस्मात्" | "ततः" | "अथ" | "इति"
        ) {
            return false;
        }
        if matches!(
            w.as_str(),
            "यः" | "या" | "यत्" | "यद्" | "यम्" | "याम्" | "ये" | "याः" | "येन" | "यस्य"
                | "यस्मिन्" | "यदा" | "यत्र" | "यथा" | "यदि" | "यावत्" | "यतः" | "यस्याः"
                | "यस्मै" | "यस्मात्" | "यैः" | "येषाम्" | "येभ्यः" | "येषु"
        ) {
            return true;
        }
    }
    false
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
    if block_title.contains("माध्यन्दिन-ब्राह्मणम्") {
        return Some("SB-M");
    }
    if block_title.contains("काण्व-ब्राह्मणम्") {
        return Some("SB-K");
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
    } else if ps.contains("/mAdhyandinam/shatapatha") {
        Some("SB-M")
    } else if ps.contains("/kANvam/shatapatha") {
        Some("SB-K")
    } else {
        None
    }
}

fn format_cross_corpus_tags(
    pada: &str,
    rule_hint: &str,
    counter: &VedicCorpusCounter,
    forbid_corpus: Option<&str>,
) -> Vec<String> {
    let has_acc = pada.contains('᳓') || pada.contains('᳙');
    let allow_stem = has_acc && is_declinable_nominal(pada, rule_hint);
    let mut out = Vec::new();
    for &cp in MAJOR_CORPORA {
        if forbid_corpus == Some(cp) {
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

fn kosha_entries_for_deva(bare: &str) -> Vec<PadaEntry<'static>> {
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

fn derive_paninian_fallback_for_single_pada(
    pada: &str,
    idx: usize,
    all_bare_padas: &[String],
    next_has_accented_verb: bool,
    lex: &mut UnifiedVedicLexicon,
) -> Option<String> {
    let bare_hyph = sanscript::accent::strip_accents(pada);
    let bare = bare_hyph.replace('-', "");
    if bare.is_empty() {
        return None;
    }
    let (syls, marks) = syllables_with_marks(pada);
    let n_syl = syls.len();
    if n_syl == 0 {
        return None;
    }
    let acc_positions: Vec<(usize, &str)> = marks
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.is_empty())
        .map(|(i, m)| (i, m.as_str()))
        .collect();

    // Case 0: Unaccented (0 accents)
    if acc_positions.is_empty() {
        if matches!(
            bare.as_str(),
            "च" | "वा" | "उ" | "ह" | "स्म" | "इव" | "चित्" | "घा" | "घ" | "सीम्" | "ईम्"
        ) {
            return Some("अनुदात्तम्, पा॰ ८.१.१८".to_string());
        }
        if matches!(bare.as_str(), "नः" | "वः" | "णः") {
            return Some("अनुदात्तम्, पा॰ ८.१.२१".to_string());
        }
        if matches!(bare.as_str(), "मे" | "ते") {
            return Some("अनुदात्तम्, पा॰ ८.१.२२".to_string());
        }
        if matches!(bare.as_str(), "त्वा" | "मा") {
            return Some("अनुदात्तम्, पा॰ ८.१.२३".to_string());
        }
        if matches!(
            bare.as_str(),
            "एनम्" | "एणम्" | "एनाम्" | "एनत्" | "एनान्" | "एनेन" | "एनया" | "अस्य" | "अस्याः" | "अस्मै" | "अस्यै" | "अस्मात्" | "अस्मिन्" | "अस्याम्" | "एषाम्" | "एषु" | "एभिः" | "एभ्यः"
        ) {
            return Some("अन्वादेशे अनुदात्तम्, पा॰ २.४.३२–३४".to_string());
        }
        if next_has_accented_verb
            && matches!(
                bare.as_str(),
                "प्र" | "परा" | "अप" | "सम्" | "अनु" | "अव" | "निः" | "निर्" | "वि" | "आ" | "नि" | "अधि" | "अपि" | "अति" | "उत्" | "अभि" | "प्रति" | "परि" | "उप"
            )
        {
            return Some("तिङि चोदात्तवति पा॰ ८.१.७१".to_string());
        }
        if has_nominal_case_tail(&bare) {
            return None;
        }
        let ents = kosha_entries_for_deva(&bare);
        if ents.iter().any(|e| matches!(e, PadaEntry::Tinanta(_))) {
            return Some("तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८".to_string());
        }
        let slp = deva_to_slp(&bare);
        let looks_verb = matches!(
            bare.as_str(),
            "सन्तु"
                | "सन्ति"
                | "अस्तु"
                | "अस्ति"
                | "स्यात्"
                | "स्युः"
                | "तिष्ठ"
                | "पुनाहि"
                | "कृधि"
                | "गन्म"
                | "ब्रवन्"
                | "धक्"
                | "पस्फरीः"
                | "अशीमहि"
                | "रुहेम"
        ) || [
            "mahi", "vahi", "masi", "Dvam", "tAm", "ntu", "antu", "eTa", "ema", "eya", "eyuH",
            "yAt", "yAm", "yAs", "sva", "tAt", "ati", "anti", "asi", "aTa", "Ami", "AmaH", "Avah",
            "ate", "ante", "ase", "aDve", "It", "uH", "eran",
        ]
        .iter()
        .any(|s| slp.ends_with(s) && slp.len() > s.len() + 2);
        if looks_verb && !ents.iter().any(|e| matches!(e, PadaEntry::Subanta(_))) {
            return Some("तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८".to_string());
        }
        if idx > 0
            && !has_non_vocative_tail(&bare)
            && ents.iter().any(|e| {
                matches!(e, PadaEntry::Subanta(s) if s.vibhakti() == Vibhakti::Sambodhana)
            })
        {
            return Some("अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९".to_string());
        }
        return None;
    }

    // Case 2+: Multiple accents (only dual-accent devatā-dvandvas are licensed)
    if acc_positions.len() > 1 {
        if is_dual_accent_word(&normalize_lookup_key(pada)) {
            return Some("देवताद्वन्द्वे च पा॰ ६.२.१४१".to_string());
        }
        return None;
    }

    // Case 1: Single accent
    let (acc_idx, acc_mk) = acc_positions[0];

    // Svarita rules — strictly verify yaṇ or tit on the exact svarita syllable!
    if acc_mk == "S" {
        let acc_syl = &syls[acc_idx].0;
        let has_yan = acc_syl.contains('य')
            || acc_syl.contains('व')
            || acc_syl.contains('र')
            || acc_syl.contains('ल');
        if has_yan {
            if bare.ends_with("तव्यम्")
                || bare.ends_with("तव्या")
                || bare.ends_with("तव्यः")
                || bare.ends_with("तव्ये")
                || (acc_idx + 1 == n_syl
                    && (bare.ends_with("यम्")
                        || bare.ends_with("या")
                        || bare.ends_with("यः")
                        || bare.ends_with("ये")))
            {
                return Some("तित्स्वरितम् पा॰ ६.१.१८५".to_string());
            }
            return Some("उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४".to_string());
        }
        return None;
    }

    // Hyphenated compound rules (guaranteed genuine compound with '-')
    if bare_hyph.contains('-') {
        let parts: Vec<&str> = bare_hyph.split('-').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 {
            let p0_syls = fast_scan_deva_syllables(parts[0]).len();
            let last_part = parts[parts.len() - 1];
            let last_syls = fast_scan_deva_syllables(last_part).len();
            let pre_last_syls = n_syl.saturating_sub(last_syls);

            // Stacked or single gati + kta: verify accent matches gati's lexical syllable!
            let is_kta_tail = last_part.ends_with("तः")
                || last_part.ends_with("ता")
                || last_part.ends_with("तम्")
                || last_part.ends_with("ताः")
                || last_part.ends_with("तान्")
                || last_part.ends_with("तेन")
                || last_part.ends_with("तस्य")
                || last_part.ends_with("तैः")
                || last_part.ends_with("ते")
                || last_part.ends_with("नः")
                || last_part.ends_with("ना")
                || last_part.ends_with("नम्")
                || last_part.ends_with("ने")
                || last_part.ends_with("धा")
                || last_part.ends_with("ढः")
                || last_part.ends_with("ष्टः")
                || last_part.ends_with("क्तः");
            if is_kta_tail && acc_idx < pre_last_syls {
                let gati_part = parts[parts.len() - 2];
                let gati_syls = fast_scan_deva_syllables(gati_part).len();
                let gati_start = pre_last_syls.saturating_sub(gati_syls);
                let gati_expected_idx = if gati_part == "अभि" {
                    Some(pre_last_syls.saturating_sub(1))
                } else if matches!(
                    gati_part,
                    "प्र" | "परा" | "अप" | "सम्" | "सं" | "अनु" | "अव" | "निः" | "निर्" | "वि" | "आ" | "नि" | "अधि" | "अपि" | "अति" | "उत्" | "प्रति" | "परि" | "उप" | "शम्"
                ) {
                    Some(gati_start)
                } else {
                    None
                };
                if gati_expected_idx == Some(acc_idx) {
                    return Some("गतिरनन्तरः पा॰ ६.२.४९".to_string());
                }
            }
            if matches!(parts[0], "अ" | "अन्") && acc_idx == 0 {
                return Some("नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२".to_string());
            }
            if acc_idx == n_syl - 1 {
                return Some("समासस्य पा॰ ६.१.२२३".to_string());
            }
            if acc_idx < p0_syls {
                if parts[0] == "अभि" && acc_idx == 0 {
                    return Some("छन्दसि पूर्वपद-आद्युदात्तम् पा॰ ६.२.१९९".to_string());
                }
                return Some("बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२".to_string());
            }
            if acc_idx >= pre_last_syls {
                return Some("गतिकारकोपपदात् कृत् पा॰ ६.२.१३९".to_string());
            }
            return Some("समासे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२".to_string());
        }
    }

    // Productive Pāṇinian suffix rules verified against exact accent index
    let slp = deva_to_slp(&bare);
    if (slp.ends_with("ayan")
        || slp.ends_with("ayat")
        || slp.ends_with("ayantam")
        || slp.ends_with("ayantaH")
        || slp.ends_with("ayantI")
        || slp.ends_with("ayatI"))
        && n_syl >= 3
        && (acc_idx + 2 == n_syl
            || ((slp.ends_with("ayantam")
                || slp.ends_with("ayantaH")
                || slp.ends_with("ayantI")
                || slp.ends_with("ayatI"))
                && acc_idx + 3 == n_syl))
    {
        return Some("णिच् प्रत्ययस्वरः पा॰ ३.१.३, शतृ पा॰ ६.१.१८६".to_string());
    }
    if (slp.contains("anIy") || slp.contains("aRIy") || slp.contains("AnIy") || slp.contains("ARIy"))
        && acc_idx + 2 == n_syl
    {
        return Some("अनीयर् पा॰ ६.१.२१७".to_string());
    }
    if slp.contains("tavya") && acc_idx + 1 == n_syl {
        return Some("तव्यत् पा॰ ३.१.९६, प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if (slp.ends_with("tvA") || slp.ends_with("tvAya")) && acc_idx + 1 == n_syl {
        return Some("क्त्वा प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if (slp.ends_with("tvaH") || slp.ends_with("tvam") || slp.ends_with("tvAya") || slp.ends_with("tvena"))
        && acc_idx + 1 == n_syl
    {
        return Some("त्व प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    // तल् (`पा॰ ५.१.११९`) is लित् -> udātta immediately before `त` (`लिति पा॰ ६.१.१९३`)
    if n_syl >= 3
        && (((slp.ends_with("tA") || slp.ends_with("tAm")) && acc_idx + 2 == n_syl)
            || ((slp.ends_with("tAyE")
                || slp.ends_with("tAyAH")
                || slp.ends_with("tAyAm")
                || slp.ends_with("tayA")
                || slp.ends_with("tayAH"))
                && acc_idx + 3 == n_syl))
    {
        return Some("तल् लिति पा॰ ६.१.१९३".to_string());
    }
    // तसिल् (`पा॰ ५.३.७` / सार्वविभक्तिकः) is लित् -> udātta immediately before `तः`/`तस्`
    if n_syl >= 3 && (slp.ends_with("taH") || slp.ends_with("tas")) && acc_idx + 2 == n_syl {
        if !slp.ends_with("ataH") || slp.ends_with("tarataH") || slp.ends_with("taratas") {
            return Some("तसिल् लिति पा॰ ६.१.१९३".to_string());
        }
    }
    if (slp.contains("Iyas") || slp.contains("IyAMs")) && acc_idx == 0 {
        return Some("ईयसुन् नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
    }
    if slp.contains("izW") && acc_idx == 0 && n_syl >= 3 {
        return Some("इष्ठन् नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
    }
    if slp.contains("iman") && acc_idx == 0 {
        return Some("इमनिच् पा॰ ५.१.१२२, आद्युदात्तम्".to_string());
    }
    if (slp.ends_with("ukaH")
        || slp.ends_with("ukA")
        || slp.ends_with("ukam")
        || slp.ends_with("ukAH")
        || slp.ends_with("ukena")
        || slp.ends_with("ukasya"))
        && n_syl >= 3
    {
        if acc_idx == 0 {
            return Some("उकञ् ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७".to_string());
        }
        if acc_idx + 3 == n_syl {
            return Some("उकञ् पा॰ ३.२.१५४, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९".to_string());
        }
    }
    // मतुप् / वतुप् (`पा॰ ५.२.९४`, `ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६`)
    if n_syl >= 2 {
        let acc_syl = &syls[acc_idx].0;
        let is_mat_vat_ending = slp.ends_with("man")
            || slp.ends_with("van")
            || slp.ends_with("mantam")
            || slp.ends_with("vantam")
            || slp.ends_with("mantaH")
            || slp.ends_with("vantaH")
            || slp.ends_with("matI")
            || slp.ends_with("vatI")
            || slp.ends_with("matIH")
            || slp.ends_with("vatIH")
            || slp.ends_with("matIs")
            || slp.ends_with("vatIs")
            || slp.ends_with("matyAH")
            || slp.ends_with("vatyAH")
            || slp.ends_with("matyA")
            || slp.ends_with("vatyA")
            || slp.ends_with("matyaH")
            || slp.ends_with("vatyaH")
            || slp.ends_with("matIBiH")
            || slp.ends_with("vatIBiH")
            || slp.ends_with("matIByAm")
            || slp.ends_with("vatIByAm");
        if is_mat_vat_ending {
            if (acc_syl.contains('म') || acc_syl.contains('व')) && acc_idx >= 1 {
                return Some("मतुप्/वतुप् प्रत्ययस्वरः पा॰ ३.१.३, ६.१.१७६".to_string());
            }
            if acc_idx < n_syl.saturating_sub(1) {
                return Some("मतुप्/वतुप् (प्रातिपदिक-प्रकृतिस्वरः पा॰ ६.१.१७६)".to_string());
            }
        }
    }
    // छ (`ईय` / `इय` प्रत्ययस्वरः `पा॰ ३.१.३`)
    if n_syl >= 3
        && (((slp.ends_with("IyaH")
            || slp.ends_with("Iyam")
            || slp.ends_with("IyAH")
            || slp.ends_with("iyam"))
            && acc_idx + 2 == n_syl)
            || ((slp.ends_with("Iyena") || slp.ends_with("Iyasya") || slp.ends_with("IyAya"))
                && acc_idx + 3 == n_syl))
    {
        return Some("छ प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if (slp.ends_with("yAsam") || slp.ends_with("yAt") || slp.ends_with("yAsma"))
        && acc_idx + 2 == n_syl
    {
        return Some("आशीर्लिङ् यासुट् पा॰ ३.४.१०३, प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    if slp.contains("yamAR") && acc_idx + 3 == n_syl {
        return Some("कर्मणि यक् पा॰ ३.१.६७, प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }

    // इनि (`पा॰ ५.२.११५` / `प्रत्ययस्वरः पा॰ ३.१.३`) — accent on `इ` of `-इन्` / `-इनी`
    if n_syl >= 3
        && (((slp.ends_with("inam") || slp.ends_with("inaH") || slp.ends_with("inI") || slp.ends_with("inyE") || slp.ends_with("inyAH"))
            && acc_idx + 2 == n_syl)
            || ((slp.ends_with("inena") || slp.ends_with("inasya") || slp.ends_with("inAya"))
                && acc_idx + 3 == n_syl))
    {
        return Some("इनि प्रत्ययस्वरः पा॰ ३.१.३".to_string());
    }
    // Check if an unhyphenated token has an obvious nañ prefix (`अ-`/`अन्-`, incl. vowel-merged `अनुप...`, `अनप...`, `अना...`)
    // Check BEFORE `for e in &ents` so Basic(_) Kosha entries don't shadow पा॰ ६.२.२ with generic पा॰ ३.१.४!
    let bare_nohyph_nan = bare.replace('-', "");
    if bare_nohyph_nan.starts_with('अ') && acc_idx == 0 && n_syl >= 3 {
        let mut nan_tails: Vec<String> = Vec::new();
        if let Some(t) = bare_nohyph_nan.strip_prefix("अन्") {
            nan_tails.push(t.to_string());
        } else if let Some(after_an) = bare_nohyph_nan.strip_prefix("अन") {
            let mut cs = after_an.chars();
            if let Some(first_c) = cs.next() {
                let rest: String = cs.collect();
                let restored = match first_c {
                    'ा' => Some(format!("आ{rest}")),
                    'ि' => Some(format!("इ{rest}")),
                    'ी' => Some(format!("ई{rest}")),
                    'ु' => Some(format!("उ{rest}")),
                    'ू' => Some(format!("ऊ{rest}")),
                    'ृ' => Some(format!("ऋ{rest}")),
                    'े' => Some(format!("ए{rest}")),
                    'ै' => Some(format!("ऐ{rest}")),
                    'ो' => Some(format!("ओ{rest}")),
                    'ौ' => Some(format!("औ{rest}")),
                    c if ('क'..='ह').contains(&c) => Some(format!("अ{after_an}")),
                    _ => None,
                };
                if let Some(rt) = restored {
                    nan_tails.push(rt);
                }
            }
        }
        nan_tails.push(bare_nohyph_nan['अ'.len_utf8()..].to_string());

        let known_upasarga_tail = |t: &str| {
            t.starts_with("उप")
                || t.starts_with("अप")
                || t.starts_with("अन्तर्")
                || t.starts_with("अन्तः")
                || t.starts_with("अन्व")
                || t.starts_with("अभि")
                || t.starts_with("अभ्य")
                || t.starts_with("एव")
                || t.starts_with("अपर")
        };
        if nan_tails.iter().any(|t| {
            !t.is_empty()
                && (known_upasarga_tail(t)
                    || !kosha_entries_for_deva(t).is_empty()
                    || !lex.lookup_form(&normalize_lookup_key(t)).is_empty())
        }) {
            return Some("नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२".to_string());
        }
    }

    // Consult live vidyut-kosha
    let ents = kosha_entries_for_deva(&bare);
    let has_sub = ents.iter().any(|e| matches!(e, PadaEntry::Subanta(_)));
    let has_yad_before = has_same_clause_yad_before(all_bare_padas, idx);

    if !has_nominal_case_tail(&bare) {
        if ents.iter().any(|e| matches!(e, PadaEntry::Tinanta(_))) && !has_sub {
            if has_yad_before {
                return Some("यद्वृत्तान्नित्यम् पा॰ ८.१.६६".to_string());
            }
            if idx == 0 {
                return Some("पादादिः तिङन्तम् (निघाताभावः पा॰ ८.१.१८)".to_string());
            }
            if acc_idx == 0 {
                return Some("धातुस्वरः पा॰ ६.१.१६२".to_string());
            }
            return Some("प्रत्ययस्वरः पा॰ ३.१.३".to_string());
        }
    }

    // Pāda-initial ādyudātta vocative (`पा॰ ६.१.१९८`): check BEFORE `Basic(_)` returns
    // `प्रातिपदिकस्वरः`, because dual/plural Kosha entries list Prathamā ahead of Sambodhana,
    // and Vedic hapax vocatives (e.g. `वा᳓सात्यौ`) may be absent from Kosha.
    let block_has_2nd_person = all_bare_padas.iter().skip(1).any(|w| {
        let b = w.replace('-', "");
        matches!(b.as_str(), "त्वम्" | "त्वा" | "ते" | "युवाम्" | "वाम्" | "यूयम्" | "वः")
            || b.ends_with("थः")
            || b.ends_with("थ")
            || b.ends_with("सि")
            || b.ends_with("हि")
            || b.ends_with("धि")
            || b.ends_with("तम्")
            || b.ends_with("स्व")
            || b.ends_with("ध्वम्")
    });
    if idx == 0 && acc_idx == 0 && n_syl >= 2 && !has_non_vocative_tail(&bare) {
        let has_kosha_sambodhana = ents
            .iter()
            .any(|e| matches!(e, PadaEntry::Subanta(s) if s.vibhakti() == Vibhakti::Sambodhana));
        let looks_hapax_voc = ents.is_empty()
            && (bare.ends_with('ौ')
                || bare.ends_with('े')
                || bare.ends_with('ो')
                || bare.ends_with('ा')
                || bare.ends_with('औ')
                || bare.ends_with('ए')
                || bare.ends_with('ओ')
                || bare.ends_with('आ')
                || bare.ends_with("न्"));
        if block_has_2nd_person && (has_kosha_sambodhana || looks_hapax_voc) {
            return Some("पादादावामन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८".to_string());
        }
    }

    for e in &ents {
        if let PadaEntry::Subanta(s) = e {
            match s.pratipadika_entry() {
                PratipadikaEntry::Krdanta(k) => {
                    let ks = k.krt().as_str();
                    if ks == "lyuw" && acc_idx + 2 == n_syl {
                        return Some("ल्युट् लिति पा॰ ६.१.१९३".to_string());
                    }
                    if ks == "ktin" && acc_idx == 0 {
                        return Some("क्तिन् नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string());
                    }
                    if ks == "kta" && acc_idx + 1 == n_syl {
                        return Some("क्त प्रत्ययस्वरः पा॰ ३.१.३".to_string());
                    }
                    if ks == "tfc" && acc_idx + 1 == n_syl {
                        return Some("तृच् प्रत्ययस्वरः पा॰ ३.१.३".to_string());
                    }
                    if ks == "GaY" && acc_idx == 0 {
                        return Some("घञ् ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७".to_string());
                    }
                    if ks == "Rvul" && acc_idx + 2 == n_syl {
                        return Some("ण्वुल् लिति पा॰ ६.१.१९३".to_string());
                    }
                    if ks == "Satf~" && acc_idx + 1 == n_syl {
                        return Some("शतुः पा॰ ६.१.१७३".to_string());
                    }
                    if acc_idx + 1 == n_syl {
                        return Some("प्रत्ययस्वरः पा॰ ३.१.३".to_string());
                    }
                    if acc_idx == 0 {
                        return Some("धातुस्वरः पा॰ ६.१.१६२".to_string());
                    }
                    return Some("प्रत्ययस्वरः पा॰ ३.१.३ / ६.२.१३९".to_string());
                }
                PratipadikaEntry::Basic(_) => {
                    if idx == 0
                        && acc_idx == 0
                        && s.vibhakti() == Vibhakti::Sambodhana
                        && !has_non_vocative_tail(&bare)
                    {
                        return Some("पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८".to_string());
                    }
                    if acc_idx + 1 == n_syl && n_syl >= 2 {
                        return Some("फिषोऽन्त उदात्तः फि॰ १.१".to_string());
                    }
                    return Some("प्रातिपदिकस्वरः पा॰ ३.१.४".to_string());
                }
            }
        }
    }

    // Only emit general prātipadika/phit/ekāc fallback if the word is genuinely recognized in Kosha or Lexicon!
    let is_recognized = !ents.is_empty()
        || lex.word_score_slp(&slp) > 0
        || !lex.lookup_form(&normalize_lookup_key(pada)).is_empty();
    if !is_recognized {
        return None;
    }

    if n_syl == 1 {
        if matches!(
            bare.as_str(),
            "प्र" | "वि" | "नि" | "आ" | "सु" | "मा" | "न" | "वै" | "हि" | "तु" | "नु" | "उ" | "उत्" | "सम्" | "निः" | "निर्" | "दुः" | "दुर्"
        ) {
            return Some("निपातः/उपसर्गः आद्युदात्तः फि॰ ४.१२–१३".to_string());
        }
        return Some("एकाच् उदात्तम् पा॰ ६.१.१५८".to_string());
    }
    if n_syl >= 2 && acc_idx + 1 == n_syl {
        return Some("फिषोऽन्त उदात्तः फि॰ १.१".to_string());
    }
    if n_syl >= 2 {
        return Some("प्रातिपदिकस्वरः पा॰ ३.१.४".to_string());
    }
    None
}

#[derive(Debug, Default, Clone)]
pub struct MulaRecoveryStats {
    pub files_scanned: usize,
    pub files_changed: usize,
    pub mula_recovered: usize,
    pub bare_recovered: usize,
    pub split_multi_accent: usize,
    pub marked_uncertain: usize,
}

pub fn recover_mula_in_markdown(
    markdown_text: &str,
    file_path: &Path,
    counter: &VedicCorpusCounter,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
) -> (String, MulaRecoveryStats) {
    let mut stats = MulaRecoveryStats::default();
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") {
        return (markdown_text.to_string(), stats);
    }

    // Step 1: Run existing `padapatha_fixer::recover_padapatha_provenance` first when `मूल-पाठः` is present
    let corpus_tag = infer_self_corpus(file_path, "").unwrap_or("");
    let (mut working, _) = if markdown_text.contains("मूल-पाठः") {
        recover_padapatha_provenance(
            markdown_text,
            Some(counter),
            Some(lex),
            corpus_tag,
            false,
            true,
            false,
            true,
        )
    } else {
        (markdown_text.to_string(), HashMap::new())
    };

    // Step 2: Sweep every non-js_include `पद-पाठः (यान्त्रिकः...)` block for any remaining
    // bare `(मूल-पाठः)`, bare no-parens bullets, or recheckable machine fallbacks.
    let raw_matches =
        details_common::parse_details(&working, None, false, true, false, true).unwrap_or_default();
    if raw_matches.is_empty() {
        return (working, stats);
    }
    let cmap = CharMap::new(&working);
    let js_spans: Vec<(usize, usize)> = details_common::get_js_include_spans(&working)
        .into_iter()
        .map(|(a, b)| (cmap.byte_index(a), cmap.byte_index(b)))
        .collect();
    let in_js = |bp: usize| js_spans.iter().any(|&(a, b)| bp >= a && bp < b);

    let mut block_edits: Vec<(usize, usize, String)> = Vec::new();
    for m in raw_matches {
        let start_b = cmap.byte_index(m.start);
        if in_js(start_b) || !m.title.starts_with("पद-पाठः (यान्त्रिकः") {
            continue;
        }
        if m.body_raw.contains("Non-differing pada-s") {
            continue;
        }
        let body = &m.body_raw;
        let lines: Vec<&str> = body.lines().collect();
        let has_target = lines.iter().any(|ln| {
            let s = ln.trim();
            if !s.starts_with("- ") {
                return false;
            }
            if let Some(c) = re_bullet_with_prov().captures(s) {
                !c[2].contains('→') && is_recheckable_machine_prov(c[3].trim())
            } else {
                !s.contains('(') && !s.contains('→')
            }
        });
        if !has_target {
            continue;
        }

        let forbid = infer_self_corpus(file_path, &m.title);

        let mut bullet_tokens: Vec<(usize, String, bool)> = Vec::new();
        let mut all_bare: Vec<String> = Vec::new();
        for (li, ln) in lines.iter().enumerate() {
            let s = ln.trim();
            if !s.starts_with("- ") {
                continue;
            }
            if let Some(c) = re_bullet_with_prov().captures(s) {
                let head = c[2].trim();
                let tok = if let Some((_, rhs)) = head.split_once('→') {
                    rhs.trim().trim_matches('*').to_string()
                } else {
                    head.trim_matches('*').to_string()
                };
                let is_tgt = !head.contains('→') && is_recheckable_machine_prov(c[3].trim());
                all_bare.push(sanscript::accent::strip_accents(&tok).replace('-', ""));
                bullet_tokens.push((li, tok, is_tgt));
            } else if !s.contains('(') && !s.contains('→') {
                if let Some(c) = re_bare_bullet().captures(s) {
                    let tok = c[2].trim().trim_matches('*').to_string();
                    all_bare.push(sanscript::accent::strip_accents(&tok).replace('-', ""));
                    bullet_tokens.push((li, tok, true));
                }
            }
        }

        let trad_padas: Vec<TradPada> = bullet_tokens
            .iter()
            .enumerate()
            .map(|(bi, (_, us, _))| {
                let hyph_bare = sanscript::accent::strip_accents(us);
                let clean_bare = hyph_bare.replace('-', "");
                let (_, mks) = syllables_with_marks(us);
                TradPada {
                    us_form: us.clone(),
                    hyph_bare,
                    clean_bare,
                    marks: mks,
                    is_pada_start: bi == 0,
                    has_pluta: us.contains('३') || us.contains('3'),
                }
            })
            .collect();
        let vyut_res = derive_mantra_svara_vyutpatti(
            &trad_padas,
            Some(lex),
            Some(tables),
            None,
            &all_bare.join(" "),
            true,
        );
        let mut vyut_by_line: HashMap<usize, Option<String>> = HashMap::new();
        let mut b_idx_by_line: HashMap<usize, usize> = HashMap::new();
        for (bi, ((li, _, _), (_, rule))) in
            bullet_tokens.iter().zip(vyut_res.into_iter()).enumerate()
        {
            vyut_by_line.insert(*li, rule);
            b_idx_by_line.insert(*li, bi);
        }

        let mut new_lines: Vec<String> = Vec::with_capacity(lines.len());
        let mut block_changed = false;
        for (li, ln) in lines.iter().enumerate() {
            let s = ln.trim();
            let (pref, tok, trail, was_mula, orig_lex_prov) = if let Some(c) = re_bullet_with_prov().captures(ln) {
                let head = c[2].trim();
                let p_raw = c[3].trim();
                if head.contains('→') || !is_recheckable_machine_prov(p_raw) {
                    new_lines.push((*ln).to_string());
                    continue;
                }
                let orig_lex = if is_lexicon_only_prov(p_raw) {
                    Some(p_raw.to_string())
                } else {
                    None
                };
                (
                    c[1].to_string(),
                    head.trim_matches('*').to_string(),
                    c[4].to_string(),
                    true,
                    orig_lex,
                )
            } else if s.starts_with("- ") && !s.contains('(') && !s.contains('→') {
                if let Some(c) = re_bare_bullet().captures(ln) {
                    (
                        c[1].to_string(),
                        c[2].trim().trim_matches('*').to_string(),
                        String::new(),
                        false,
                        None,
                    )
                } else {
                    new_lines.push((*ln).to_string());
                    continue;
                }
            } else {
                new_lines.push((*ln).to_string());
                continue;
            };

            let bi = b_idx_by_line.get(&li).copied().unwrap_or(0);
            let acc_cnt = tok.chars().filter(|&c| c == '᳓' || c == '᳙').count();

            // Multi-accent fused chunk: try splitting via DP splitter with live Kosha!
            if acc_cnt > 1 && !is_dual_accent_word(&normalize_lookup_key(&tok)) {
                if orig_lex_prov.is_some() {
                    new_lines.push((*ln).to_string());
                    continue;
                }
                let bare_raw = sanscript::accent::strip_accents(&tok).replace('-', "");
                let norm0 = bare_raw
                    .replace("थ्स", "त्स")
                    .replace("ग्ं", "म्")
                    .replace('ँ', "म्");
                let mut candidates = vec![norm0.clone()];
                if let Some(rest) = norm0.strip_prefix("स्") {
                    if rest.starts_with(|c: char| {
                        matches!(c, 'त' | 'प' | 'क' | 'च' | 'ट' | 'थ' | 'स')
                    }) {
                        candidates.push(rest.to_string());
                    }
                }
                let mut did_split = false;
                for cand in candidates {
                    let split_padas = split_chunk_to_padas_dp(&cand, lex, "", false, false);
                    if split_padas.len() < 2 {
                        continue;
                    }
                    let mut sub_ok = true;
                    let mut sub_lines = Vec::new();
                    for sp in &split_padas {
                        let sp_bare = sanscript::accent::strip_accents(sp).replace('-', "");
                        if sp_bare.chars().count() < 2
                            && !matches!(
                                sp_bare.as_str(),
                                "सः" | "सा" | "च" | "वा" | "वै" | "हि" | "उ" | "ह" | "नु" | "तु" | "न" | "मा" | "मे" | "नः" | "वः" | "आ" | "वि" | "नि" | "प्र" | "ते"
                            )
                        {
                            sub_ok = false;
                            break;
                        }
                        let key = normalize_lookup_key(sp);
                        let acc_map = lex.lookup_form(&key);
                        if let Some((best_mks, _)) = acc_map
                            .iter()
                            .max_by_key(|(_, srcs)| srcs.values().sum::<i64>())
                        {
                            let us_sp = super::shatapatha_solver::fast_apply_us_marks(sp, best_mks);
                            let ctags = format_cross_corpus_tags(&us_sp, "", counter, forbid);
                            let dtags = if ctags.is_empty() {
                                lookup_dict_tags(&us_sp, lex)
                            } else {
                                Vec::new()
                            };
                            let mut parts = ctags;
                            parts.extend(dtags);
                            if parts.is_empty() {
                                if let Some(r) = derive_paninian_fallback_for_single_pada(
                                    &us_sp,
                                    bi,
                                    &all_bare,
                                    false,
                                    lex,
                                ) {
                                    parts.push(r);
                                }
                            }
                            if parts.is_empty() {
                                sub_ok = false;
                                break;
                            }
                            sub_lines.push(format!("{pref}{us_sp} ({})", parts.join(", ")));
                        } else {
                            sub_ok = false;
                            break;
                        }
                    }
                    if sub_ok && sub_lines.len() >= 2 {
                        new_lines.extend(sub_lines);
                        block_changed = true;
                        stats.split_multi_accent += 1;
                        did_split = true;
                        break;
                    }
                }
                if did_split {
                    continue;
                }
                let out_ln = format!("{pref}{tok} (सन्दिग्ध-विच्छेदः){trail}");
                if out_ln != *ln {
                    block_changed = true;
                }
                new_lines.push(out_ln);
                stats.marked_uncertain += 1;
                continue;
            }

            // Single-accent or 0-accent pada: assemble verified vyākaraṇa + cross-corpus + dict provenance
            let mut parts: Vec<String> = Vec::new();
            let raw_vyut = vyut_by_line.get(&li).cloned().flatten();
            let bare_p = sanscript::accent::strip_accents(&tok);
            let bare_nohyph = bare_p.replace('-', "");
            let (tok_syls, tok_mks) = syllables_with_marks(&tok);
            let clean_vyut = raw_vyut.filter(|r| {
                if !tok.contains('-') && r.contains("६.२.१") && !r.contains("समास") {
                    return false;
                }
                if r.contains("६.१.१९८") && (bi > 0 || has_non_vocative_tail(&bare_nohyph)) {
                    return false;
                }
                if (r.contains("८.१.१९") || r.contains("आमन्त्रित"))
                    && (acc_cnt > 0
                        || has_non_vocative_tail(&bare_nohyph)
                        || !kosha_entries_for_deva(&bare_nohyph).iter().any(|e| {
                            matches!(e, PadaEntry::Subanta(sb) if sb.vibhakti() == Vibhakti::Sambodhana)
                        }))
                {
                    return false;
                }
                if r.contains("८.१.२८") && acc_cnt > 0 {
                    return false;
                }
                if r.contains("८.१.६६")
                    && (has_nominal_case_tail(&bare_nohyph)
                        || !has_same_clause_yad_before(&all_bare, bi))
                {
                    return false;
                }
                if r.contains("८.२.४") {
                    let has_yan_on_svarita = tok_mks.iter().enumerate().any(|(si, mk)| {
                        mk == "S"
                            && tok_syls.get(si).is_some_and(|sy| {
                                sy.0.contains('य')
                                    || sy.0.contains('व')
                                    || sy.0.contains('र')
                                    || sy.0.contains('ल')
                            })
                    });
                    if !has_yan_on_svarita {
                        return false;
                    }
                }
                if r.contains("६.२.४९") && bare_p.starts_with("अभि-") && tok_mks.first().map(|s| s.as_str()) == Some("U") {
                    return false;
                }
                if r.contains("फि॰ २.३")
                    && (bare_nohyph.ends_with("यै")
                        || bare_nohyph.ends_with("त्")
                        || bare_nohyph.ends_with("त"))
                {
                    return false;
                }
                true
            });

            let next_has_acc_verb = bullet_tokens.get(bi + 1).is_some_and(|(_, nt, _)| {
                (nt.contains('᳓') || nt.contains('᳙'))
                    && kosha_entries_for_deva(&sanscript::accent::strip_accents(nt))
                        .iter()
                        .any(|e| matches!(e, PadaEntry::Tinanta(_)))
            });

            let rule = clean_vyut.or_else(|| {
                derive_paninian_fallback_for_single_pada(
                    &tok,
                    bi,
                    &all_bare,
                    next_has_acc_verb,
                    lex,
                )
            });

            let rule_hint = rule.as_deref().unwrap_or("");
            let is_generic_314_only = rule_hint == "प्रातिपदिकस्वरः पा॰ ३.१.४";
            if let Some(ref r) = rule {
                if !(orig_lex_prov.is_some() && is_generic_314_only) {
                    parts.push(r.clone());
                }
            }
            let ctags = format_cross_corpus_tags(&tok, rule_hint, counter, forbid);
            parts.extend(ctags);
            if let Some(ref lex_orig) = orig_lex_prov {
                if parts.is_empty() {
                    // No specific Pāṇinian/Uṇādi/Phiṭ rule or corpus count found; keep original lexicon tag intact.
                    new_lines.push((*ln).to_string());
                    continue;
                }
                if !parts.iter().any(|p| p.contains(lex_orig.as_str())) {
                    parts.push(lex_orig.clone());
                }
            }
            if parts.is_empty() {
                parts.extend(lookup_dict_tags(&tok, lex));
            }
            if parts.is_empty() {
                if acc_cnt == 0 {
                    let joined_prev = if bi > 0 {
                        let prev_b = &all_bare[bi - 1];
                        let cur_b = &all_bare[bi];
                        let comb = format!("{prev_b}{cur_b}");
                        !lex.lookup_form(&normalize_lookup_key(&comb)).is_empty()
                            || !kosha_entries_for_deva(&comb).is_empty()
                    } else {
                        false
                    };
                    if joined_prev {
                        parts.push("उत्तरपद-खण्डः — पूर्वपदेन सह समासः".to_string());
                    } else {
                        parts.push("सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्".to_string());
                    }
                } else if tok.contains('᳙') {
                    parts.push("सन्दिग्ध-स्वरितः".to_string());
                } else {
                    parts.push("सन्दिग्ध-विच्छेदः".to_string());
                }
                stats.marked_uncertain += 1;
            } else if was_mula {
                stats.mula_recovered += 1;
            } else {
                stats.bare_recovered += 1;
            }

            let out_ln = format!("{pref}{tok} ({}){trail}", parts.join(", "));
            if out_ln != *ln {
                block_changed = true;
            }
            new_lines.push(out_ln);
        }

        if block_changed {
            let new_body = new_lines.join("\n");
            let new_title = if m.title.contains("व्यत्यस्त-स्वराः") {
                let n_tot = new_lines
                    .iter()
                    .filter(|l| l.trim_start().starts_with("- "))
                    .count();
                let n_vyat = new_lines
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

    if !block_edits.is_empty() {
        block_edits.sort_by_key(|e| e.0);
        let mut out = String::with_capacity(working.len() + 1024);
        let mut last = 0usize;
        for (s, e, rep) in block_edits {
            out.push_str(&working[last..s]);
            out.push_str(&rep);
            last = e;
        }
        out.push_str(&working[last..]);
        working = out;
    }

    if working != markdown_text {
        stats.files_changed = 1;
    }
    stats.files_scanned = 1;
    (working, stats)
}

pub fn recover_mula_paths(paths: &[PathBuf], write: bool) -> Result<Value, String> {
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

    let process_one = |fp: &Path, lex: &mut UnifiedVedicLexicon| -> Result<MulaRecoveryStats, String> {
        let Ok(orig) = fs::read_to_string(fp) else {
            return Ok(MulaRecoveryStats::default());
        };
        if !orig.contains("पद-पाठः (यान्त्रिकः") {
            return Ok(MulaRecoveryStats::default());
        }
        let (updated, st) = recover_mula_in_markdown(&orig, fp, &counter, lex, &tables);
        if write && updated != orig {
            fs::write(fp, updated).map_err(|e| format!("write {}: {e}", fp.display()))?;
        }
        Ok(st)
    };

    let results: Vec<Result<MulaRecoveryStats, String>> =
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

    let mut tot = MulaRecoveryStats::default();
    for r in results {
        let st = r?;
        tot.files_scanned += st.files_scanned;
        tot.files_changed += st.files_changed;
        tot.mula_recovered += st.mula_recovered;
        tot.bare_recovered += st.bare_recovered;
        tot.split_multi_accent += st.split_multi_accent;
        tot.marked_uncertain += st.marked_uncertain;
    }
    Ok(json!({
        "files_scanned": tot.files_scanned,
        "files_changed": tot.files_changed,
        "mula_recovered": tot.mula_recovered,
        "bare_recovered": tot.bare_recovered,
        "split_multi_accent": tot.split_multi_accent,
        "marked_uncertain": tot.marked_uncertain,
        "write": write,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recover_mula_replaces_bare_mula_and_guards_precision() {
        let mut lex = UnifiedVedicLexicon::default();
        let tables = load_grammar_tables(None);
        let counter = VedicCorpusCounter::new();
        let md = concat!(
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- वि-प्र᳓-सन्ने (मूल-पाठः)\n",
            "- अ᳓-तिरश्चात् (मूल-पाठः)\n",
            "- मृड᳓यन्\n",
            "- अ᳓भि-घृतम् (मूल-पाठः)\n",
            "- आ᳓पश्शि (मूल-पाठः)\n",
            "- अ᳙ग्नये (मूल-पाठः)\n",
            "- गो-व्यच्छस्य (आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n",
            "- सन्तु\n",
            "</details>\n",
        );
        let (out, st) = recover_mula_in_markdown(
            md,
            Path::new("/tmp/test.md"),
            &counter,
            &mut lex,
            &tables,
        );
        assert!(!out.contains("(मूल-पाठः)"), "must not leave bare (मूल-पाठः):\n{out}");
        assert!(out.contains("पा॰ ६.२.४९"), "expected 6.2.49 for वि-प्र᳓-सन्ने:\n{out}");
        assert!(out.contains("पा॰ ६.२.२"), "expected 6.2.2 for अ᳓-तिरश्चात्:\n{out}");
        assert!(out.contains("णिच् प्रत्ययस्वरः पा॰ ३.१.३, शतृ पा॰ ६.१.१८६"), "expected णिच्+शतृ for मृड᳓यन्:\n{out}");
        assert!(!out.contains("अ᳓भि-घृतम् (गतिरनन्तरः पा॰ ६.२.४९)"), "अ᳓भि- must not cite 6.2.49:\n{out}");
        assert!(out.contains("- आ᳓पश्शि (सन्दिग्ध-विच्छेदः)"), "unrecognized non-word must not cite 3.1.4:\n{out}");
        assert!(out.contains("- अ᳙ग्नये (सन्दिग्ध-स्वरितः)"), "non-yaṇ svarita must not cite 8.2.4:\n{out}");
        assert!(!out.contains("गो-व्यच्छस्य (आमन्त्रितम्"), "genitive -स्य must not cite 8.1.19:\n{out}");
        assert!(out.contains("पा॰ ८.१.२८"), "expected 8.1.28 for सन्तु:\n{out}");
        assert_eq!(st.files_changed, 1);

        // Pāda-initial hapax vocative `वा᳓सात्यौ` with 2nd-person verb `चरथः` must cite पा॰ ६.१.१९८
        let voc_md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n",
            "वा᳓सात्यौ चरथः ।\n</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n\n",
            "<details><summary>मूलम्</summary>\n\nवासा॑त्यौ चरथः ।\n</details>\n\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- वा᳓सात्यौ (मूल-पाठः)\n",
            "- चरथः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n",
            "</details>\n</details>\n"
        );
        let (voc_out, _) = recover_mula_in_markdown(
            voc_md,
            Path::new("/tmp/test_voc.md"),
            &counter,
            &mut lex,
            &tables,
        );
        assert!(
            voc_out.contains("पादादावामन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८"),
            "pāda-initial hapax vocative वा᳓सात्यौ must cite 6.1.198:\n{voc_out}"
        );

        // Bare (*MW*)-only bullets upgrade to specific Pāṇinian derivations while preserving *MW*
        let mw_md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n",
            "अ᳓-युपिता रो᳓चुकः यज्ञ᳓तायै अ᳓नुपरतः म᳓धुमन् पा᳓पिष्ठेन ।\n</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n\n",
            "<details><summary>मूलम्</summary>\n\nअयुपिता रोचुकः यज्ञतायै अनुपरतः मधुमन् पापिष्ठेन ।\n</details>\n\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- अ᳓-युपिता (*MW*)\n",
            "- रो᳓चुकः (*MW*)\n",
            "- यज्ञ᳓तायै (*MW*)\n",
            "- अ᳓नुपरतः (*MW*)\n",
            "- म᳓धुमन् (*MW*)\n",
            "- पा᳓पिष्ठेन (*MW*)\n",
            "</details>\n</details>\n"
        );
        let (mw_out, _) = recover_mula_in_markdown(
            mw_md,
            Path::new("/tmp/test_mw.md"),
            &counter,
            &mut lex,
            &tables,
        );
        assert!(
            mw_out.contains("अ᳓-युपिता (") && mw_out.contains("पा॰ ६.२.२") && mw_out.contains("*MW*"),
            "expected 6.2.2 + *MW* for अ᳓-युपिता:\n{mw_out}"
        );
        assert!(
            mw_out.contains("रो᳓चुकः (उकञ् ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७") && mw_out.contains("*MW*"),
            "expected उकञ् 6.1.197 + *MW* for रो᳓चुकः:\n{mw_out}"
        );
        assert!(
            mw_out.contains("यज्ञ᳓तायै (तल् लिति पा॰ ६.१.१९३") && mw_out.contains("*MW*"),
            "expected तल् 6.1.193 for यज्ञ᳓तायै:\n{mw_out}"
        );
        assert!(
            mw_out.contains("अ᳓नुपरतः (नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"),
            "expected vowel-merged नञ् 6.2.2 for अ᳓नुपरतः:\n{mw_out}"
        );
        assert!(
            mw_out.contains("म᳓धुमन् (मतुप्/वतुप्"),
            "expected मतुप् for म᳓धुमन्:\n{mw_out}"
        );
        assert!(
            mw_out.contains("पा᳓पिष्ठेन (इष्ठन् नित् आद्युदात्तम् पा॰ ६.१.१९७"),
            "expected इष्ठन् 6.1.197 for पा᳓पिष्ठेन:\n{mw_out}"
        );
    }
}
