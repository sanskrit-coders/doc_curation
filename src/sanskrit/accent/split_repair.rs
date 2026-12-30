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
}

pub fn repair_splits_in_markdown(
    markdown_text: &str,
    file_path: &Path,
    counter: &VedicCorpusCounter,
    lex: &mut UnifiedVedicLexicon,
    tables: &GrammarTables,
) -> (String, SplitRepairStats) {
    let mut stats = SplitRepairStats::default();
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः")
        || (!markdown_text.contains("सन्दिग्ध-") && !markdown_text.contains("उत्तरपद-खण्डः"))
    {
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
        if !m.body_raw.contains("सन्दिग्ध-") && !m.body_raw.contains("उत्तरपद-खण्डः") {
            continue;
        }

        let forbid = infer_self_corpus(file_path, &m.title);
        let raw_lines: Vec<&str> = m.body_raw.lines().collect();
        let parsed: Vec<Option<BulletLine>> =
            raw_lines.iter().map(|ln| parse_bullet_line(ln)).collect();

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

            out_lines.push(cur.raw.clone());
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
        if !orig.contains("सन्दिग्ध-") && !orig.contains("उत्तरपद-खण्डः") {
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
    }
    Ok(json!({
        "files_scanned": tot.files_scanned,
        "files_changed": tot.files_changed,
        "exact_rewrites": tot.exact_rewrites,
        "compound_rejoins": tot.compound_rejoins,
        "sandhi_normalizations": tot.sandhi_normalizations,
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
}
