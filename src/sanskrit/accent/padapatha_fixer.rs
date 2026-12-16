//! Port of `doc_curation.sanskrit.accent.padapatha_fixer` (mechanical core).
//!
//! Conservative bulk padapāṭha repair helpers. Pure/regex repair logic is here;
//! orchestrators that need Python-only counters/lexicons/vidyut.kosha or heavy
//! corpus IO stay Python-primary in the shell (documented seams).

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::sanskrit::accent::provenance::{
    self, format_corpus_count, is_declinable_nominal, word_to_key_and_marks, VedicCorpusCounter,
};
use crate::sanskrit::accent::reconciler::{
    bare_devanagari, find_js_include_spans, get_inherited_padapatha_source, has_us_accents,
    parse_padapatha_header, sync_padapatha_and_vp_summary_counts, transform_outside_includes,
    US_SVARITA, US_UDATTA,
};
use crate::sanskrit::accent::shatapatha_solver::{
    derive_paninian_krdanta_and_compound_accents, fast_apply_us_marks, UnifiedVedicLexicon,
};
use crate::sanskrit::accent::{auditor, backfill, kosha, validator};
use crate::sanskrit::hyphenator;

pub const US_SVARITA_STR: &str = "\u{1CD9}";
pub const US_UDATTA_STR: &str = "\u{1CD3}";

fn re_bullet() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\s*-\s+)([^\s(→]+)\s*\((.*)\)(\s*)$").unwrap())
}
fn re_full_bullet() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\s*-\s+)([^\s(→]+)(?:\s*→\s*\*\*([^\s*]+)\*\*)?\s*\((.*)\)(\s*)$").unwrap())
}
fn re_asya_8128() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"तिङन्तम्\s+अनुदात्तम्,\s*पा॰\s*८\.१\.२८").unwrap())
}
fn re_high_pronoun_count() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\*(?:TS|RV|TB|AV|MS|SB-M|SB-K)\*-(?:[1-9]\d{2,}|[5-9]\d)").unwrap())
}
fn re_commentator_cite() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[—–]\s*(?:हरदत्त|भास्कर|भट्टभास्कर|सायण|रङ्गरामानुज|शङ्कर)").unwrap())
}
fn re_bogus_8119() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:अपादादिः|अपादादौ)\s*आमन्त्रितम्\s*अनुदात्तम्,?\s*पा॰\s*८\.१\.१९,?\s*").unwrap())
}
fn re_mula_rubber() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:,\s*)?(?:मूल-पाठः|अनाम्नातम्\s*\(अनुमानम्\))(?:\s*,)?").unwrap())
}
fn re_pp_header() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"^पद-पाठः \(यान्त्रिकः").unwrap())
}
fn re_colophon_kw() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"स्थानक|प्रपाठक|सम्पूर्ण|परिपूर्ण|समाप्त|चरकशाखा|काठके|इठिमिका|मध्यमिका|ओरिमिका").unwrap())
}
fn re_colophon_lead() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(?:इति|इत्य्|इत्यु|इत्ये|सम्पूर्णा|भद्रमस्तु|श्रीग्रन्थत्रये|ओं\s+सम्पूर्णा|ct\.\s*Kap\.)").unwrap())
}
fn re_te_enclitic_line() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\s*)-\s+ते\s+\(अनुदात्तम्,\s*पा॰\s*८\.१\.१८,[^\n]+\)(\s*)$").unwrap())
}
fn re_tag_space() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[ \t]+").unwrap())
}

pub fn safe_enclitic_8118() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["च","वा","ह","उ","ऊ","स्म","इव","चित्","चन","नः","वः","मे","ते","त्वा","मा","नौ","वाम्","ईम्","सीम्","अह","समह","स्वित्","कम्","तु","घ","घा","वै","खलु","किल"].into_iter().collect())
}
pub fn safe_anvadesha_2432() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["अस्य","अस्मै","अस्मात्","अस्मिन्","अस्याः","अस्याम्","अस्यै","अस्योः","एनम्","एनाम्","एनत्","एनान्","एनेन","एनया","एनौ","एने","एनयोः","एनाः","एनानि","एषाम्","आसाम्","एभ्यः","आभ्यः","एषु","आसु","एभिः","आभिः","आभ्याम्","अनेन","अनया","अनयोः","इमम्","इमाम्","इदम्","इमान्","इमाः","इमानि"].into_iter().collect())
}
pub fn asya_verb_upasargas() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["वि","अप","नि","परा","प्र","उत्","उद्","अभि","सम्","सं","परि","अति","अव","आ"].into_iter().collect())
}
pub fn safe_unlic_vocatives() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["अद्रिवः","त्वष्टः","दीदिवः","देव-यजनि","निः-ऋते","भगवः","भुवन-पते","मनसस्पते","मरुत्वः","वृत्र-हना","वृषणा","शचीवः","शविष्ठ","सरस्वः","हरिवः","जातवेदः","प्रजापते","बृहस्पते"].into_iter().collect())
}
pub fn vedic_unlicensed_finite_verbs() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| [
        "अकर्","अकर्त","अक्रत","अक्रन्","अक्रमुः","अगन्म","अगन्महि","अगान्","अग्रभम्","अगृभ्णन्","अगृभ्णाः","अगृभ्णाम्","अघ्नत","अघ्नाताम्","अक्षत्","अचार्षम्","अचुच्यवीतन","अचुच्यवुः","अछिद्यत","अजनत्","अजनन्","अजयन्त","अणुदत","अणिहि","अतांसीत्","अतिरम्","अतिरतम्","अदिमहि","अदुह्र","अदृश्रन्","अनमन्त","अनावन्","अनिहि","अनैत्","अभूम्","अमदन्त","अयछत्","अयाट्","अयुवत","अरुहन्","अरुहम्","अर्छेत्","अवाट्","अवृत्रन्","अवृत्सत","अशयत्","अशेम","अश्याम्","अश्युः","अशीः","अशीमहि","अशीय","अश्रेत्","अश्नवत्","अश्नुवन्ति","अश्नुवन्तु","अश्नोति","अश्नोतु","अष्ठात्","अष्टु","असश्चत","असुषोत्","असृजन्त","अस्कभायत्","अष्कभ्नाः","अस्कुर्वन्","अस्थिरन्","अस्वदयत्","अहिण्वन्","आजन्त","आनट्","आनश","आनशुः","आममत्","आशत",
        "इछ","इछते","इच्छन्ति","इतन","इधीमहि","इयक्षसि","इलयति","इषन्","इषुध्यति","इन्धिषताम्","ईडेथाम्","ईधे","ईधिरे","ईमहे","ईरया","ईशत","उरुष्यति","उश्मसि","ऊढ्वम्","ऊर्णु","ऊहतः","ऊहति","ऊहन्ति","ऊहामि","ऊहेत्","ऋच्छन्ते","ऋध्यते","ऐछन्त","ऐच्छन्त",
        "कण्डूयते","कण्डूयेत","करत्","करतः","करति","करामहे","कल्पयाति","कृणवा","कृणुहि","कृणोत","कृणोतन","कृधि","क्रमिषम्","क्षेष्ठाः","खिदन्ति",
        "गछ","गछत्","गछति","गछन्ति","गछन्ते","गछानि","गन्त","गन्तन","गन्ताम्","गन्म","गमन्","गमन्तु","गमाम","गमेमहि","गमेयम्","गात","गायते","गेषम्","गोपायस्व","गृणे","गृभाय","गृभ्णन्ति","गृभ्णाति","गृभ्णातु","गृभ्णामि","गृभ्णीत","गृह्णात्","घोषेथाम्",
        "चकृमा","चरण्यत्","चरेते","चाकशीहि","चामेत्","चारीत्","चिकित्रे","चिनवत्","चोदस्व","च्योष्ठाः","छित्सि",
        "जगम्यात्","जगम्याम्","जङ्घनत्","जभार","जयेथे","जिघर्ति","जिघर्मि","जिन्वेथाम्","जीवात्","जुजोषन्","जुजुष्टन","जुषन्त","जुहुरे","जुहोत","जुहोतन","जुहोमि","जेष्म",
        "ततनः","तनुहि","तनोत","तन्मसि","तपत्","तरता","ताढि","ताप्तम्","ताप्सीत्","तारिषः","तारिषत्","तारीः","तारीत्","तिर","तिरत","तिरते","तिरतम्","तिरन्तु","तिरसि","तिरामि","तुतुर्यात्","तुरण्यति","तृम्पतम्","त्रायात्",
        "दधर्षीत्","दधातन","दध्रे","दभन्","दभेयम्","दम्भिषः","दसत्","दिदिड्ढि","दिदीहि","दीदिहि","दीदिही","दीया","दीपयामसि","दुदुह्रे","दुवस्य","दुवस्यत","दुवस्यति","दुह्रे","दुहै","दृक्षम्","दोहसे","धक्षि","धनायति","धात्","धारया","धारयन्त","धारयामसि","धिषीय","धिष्व","धीमहि","धुक्षत","धूवेत्",
        "नक्षध्वम्","नमन्त","नमन्ताम्","नमयामसि","नमस्व","नम्भय","नयात्","नयामसि","नशते","नशन्","नुदस्व",
        "पच्यस्व","पनयन्त","पनस्यते","पप्तत्","पविष्ट","पातम्","पिन्वस्व","पिपीहि","पिपृग्धि","पिबाथः","पीपाय","पुनाहि","पुपूर्याः","पुषेम","पुषेयम्","पृच्छ","पृच्छेत्","पृणध्वम्","पृणस्व","पृणेथाम्","प्रथन्तु",
        "बाधिष्ट","बिभृता","ब्रव","ब्रवः","ब्रवाम","भरा","भरामसि","भवा","भवाति","भवासि","भिषज्यतः","भिषज्यति","भिषज्यतु","भित्थाः","भुवत्","भूत्","भूतन","भूतु","भूवन्","भैः","भ्रशत्",
        "मंस्थाः","मत्सत्","मथ्नते","मनामहे","मन्यत","ममत्सि","मरामहे","मर्जयन्त","मर्जयेम","महयामसि","मिनाति","मिमाति","मिमिक्षिरे","मिमिक्षुः","मिमीयात्","मिमीहि","मुञ्चता","मुमुग्धि","मुमोक्तु","मृडय","मृडयन्तु","मृडात्","मृडातः","मृढ्वम्","मेक्षयति","मोषीः","मौक्",
        "यंसत्","यंसन्","यक्षत्","यक्षसे","यक्ष्व","यछ","यछति","यछते","यछन्ति","यछन्ते","यच्छतः","यच्छतम्","यच्छते","यच्छात्","यजात्","यजासि","याचिषामहे","यामयान्ति","यामयन्ति","यासत्","यासिसीष्ठाः","युच्छसि","युज्महे","युयवन्","युयोतु","युवसे","युवस्व","यूयुपाम","योषत्","योषति","योषम्","यौषम्","यौष्म",
        "रक्षते","रक्षध्वम्","रक्षस्व","रम्णातु","राधिषि","रास्व","रिषत्","रिषाम","रिषण्यः","रिष्याति","रीरधः","रीरमाम","रीरिषः","रुन्धे","रुहत्","रुहेम","रुहेयम्","रेजत","रेजते","रोचत","लेखीः",
        "वदामसि","वनते","वनवत्","वधीः","वधीत्","वरिवस्यन्तु","वर्तयामसि","वर्तयासि","वर्धया","वर्षयता","ववन्द","ववर्थ","ववृत्यात्","ववृत्याम्","ववृत्स्व","वहतम्","वाजयामसि","वावनत्","वावृधे","विक्थाः","विदाथ","विधेम","वित्तम्","वित्से","वित्सि","वित्स्व","विशस्व","विहि","वुरीत","वृङ्धि","वृधा","वृधातः","वृधातु","वृश्चते","वोच","वोचः","वोचत्","वोचतम्","वोचेम","व्यन्तु","व्ययामसि","व्रतयति",
        "शकेम","शकेयम्","शंसिषत्","शंसिषम्","शमायते","शमीध्वम्","शमीष्व","शिम्यन्तु","शिशाधि","शिशीत","शिश्रथः","शुन्धध्वम्","शुन्धस्व","शुम्भस्व","शूशुवत्","शृणवन्","शृण्विरे","शृण्वे","शोचा","शोचीः","श्यायति","श्रवयतम्","श्रिषत्","श्रुधी","श्रुवन्तु",
        "सचन्त","सत्सि","सदत","सदताम्","सदन्तु","सदेम","सपर्यत","सश्चत","सश्चसि","सश्चिम","सश्चिरे","सश्चुः","ससाहिषे","साविषत्","सावीः","सिषक्ति","सिषक्तु","सिस्रते","सिसृतम्","सीदस्व","सीदात्","सुणोति","सुणुयात्","सुवध्वम्","सुवन्ताम्","सुवाति","सुवामसि","सूदयाति","सृक्षाथाम्","सृजन्ते","सृजामहै","सृजावहै","सृजेथाम्","सृजेय","स्कान्","स्कुरुते","स्तरामहे","स्तवते","स्तिघ्नोति","स्तोषाम","स्तौत्","स्थः","स्थन","स्थात्","स्थेयाम","स्थेषम्","स्पृशेथाम्","स्फरीः","स्वदयति",
        "हन्महे","हर्षसे","हवन्त","हवन्ते","हवामहे","हासिष्ट","हासिषम्","हासीत्","हासुः","हिंसिष्टम्","हिंसिषम्","हिंसीः","हिंसीत्","हिणोति","हिणोमि","हिनोत","हुवामहे","हुवे","हुवेम",
    ].into_iter().collect())
}

pub fn abhinihita_a_verbs() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["अब्रुवन्","अकामयन्त","अविदुः","अमन्यन्त","अमृजत","अस्रवन्","अवन्तु","असृजन्त","अभवन्","अतिष्ठन्","अगच्छन्","अदधुः","अकुर्वन्","अपश्यन्"].into_iter().collect())
}

#[derive(Clone, Debug)]
struct SandhiLeakSpec {
    new_tok: &'static str,
    rule_tag: &'static str,
    is_enclitic_8118: bool,
    fallback_counts: &'static str,
}
fn sandhi_leak_table() -> &'static HashMap<&'static str, SandhiLeakSpec> {
    static M: OnceLock<HashMap<&'static str, SandhiLeakSpec>> = OnceLock::new();
    M.get_or_init(|| {
        let mut m = HashMap::new();
        m.insert("णः", SandhiLeakSpec{new_tok:"नः", rule_tag:"णत्वम् पा॰ ८.४.२७", is_enclitic_8118:true, fallback_counts:"*TS*-587, *RV*-2404"});
        m.insert("ट्वा", SandhiLeakSpec{new_tok:"त्वा", rule_tag:"ष्टुत्वम् पा॰ ८.४.४१", is_enclitic_8118:true, fallback_counts:"*TS*-814, *RV*-590"});
        m.insert("टे", SandhiLeakSpec{new_tok:"ते", rule_tag:"ष्टुत्वम् पा॰ ८.४.४१", is_enclitic_8118:true, fallback_counts:"*TS*-541, *RV*-1280"});
        m.insert("ट्व᳓म्", SandhiLeakSpec{new_tok:"त्व᳓म्", rule_tag:"ष्टुत्वम् पा॰ ८.४.४१", is_enclitic_8118:false, fallback_counts:"*TS*-158/313, *RV*-678/1488"});
        m.insert("ट᳓म्", SandhiLeakSpec{new_tok:"त᳓म्", rule_tag:"ष्टुत्वम् पा॰ ८.४.४१", is_enclitic_8118:false, fallback_counts:"*TS*-356/4761, *RV*-540/3136"});
        m.insert("ट᳓त्", SandhiLeakSpec{new_tok:"त᳓त्", rule_tag:"ष्टुत्वम् पा॰ ८.४.४१", is_enclitic_8118:false, fallback_counts:"*TS*-687/4761, *RV*-552/3136"});
        m.insert("टा᳓न्", SandhiLeakSpec{new_tok:"ता᳓न्", rule_tag:"ष्टुत्वम् पा॰ ८.४.४१", is_enclitic_8118:false, fallback_counts:"*TS*-120/4761, *RV*-110/3136"});
        m.insert("टाः᳓", SandhiLeakSpec{new_tok:"ताः᳓", rule_tag:"ष्टुत्वम् पा॰ ८.४.४१", is_enclitic_8118:false, fallback_counts:"*TS*-136/4761, *RV*-70/3136"});
        m.insert("षु᳓", SandhiLeakSpec{new_tok:"सु᳓", rule_tag:"षत्वम् पा॰ ८.३.१०७", is_enclitic_8118:false, fallback_counts:"*TS*-8, *RV*-200"});
        m.insert("ष्वित्", SandhiLeakSpec{new_tok:"स्वित्", rule_tag:"षत्वम् पा॰ ८.३.१०७", is_enclitic_8118:true, fallback_counts:"*TS*-25, *RV*-110"});
        m.insert("अस्मिं᳓ल्", SandhiLeakSpec{new_tok:"अस्मि᳓न्", rule_tag:"तोरलि पा॰ ८.४.६०", is_enclitic_8118:false, fallback_counts:"*TS*-112/965, *RV*-110/1247"});
        m.insert("अमु᳓ष्मिंल्", SandhiLeakSpec{new_tok:"अमु᳓ष्मिन्", rule_tag:"तोरलि पा॰ ८.४.६०", is_enclitic_8118:false, fallback_counts:"*TS*-62/211, *SB-M*-55/648"});
        m
    })
}

pub fn strip_us(s: &str) -> String {
    s.chars().filter(|&c| c != US_UDATTA && c != US_SVARITA).collect()
}

fn normalize_newlines(s: &str) -> String {
    if !s.contains("\r\n") { return s.to_string(); }
    s.replace("\r\n", "\n")
}

/// Find padapatha (यान्त्रिकः) detail blocks as (summary, body_start, body_end, full_start, full_end).
/// Lightweight scan: matches `<details...><summary>पद-पाठः (यान्त्रिकः...` then body until next `</details>`.
/// This is safe for leaf padapatha blocks (which do not nest other details).
pub fn find_padapatha_leaf_blocks(text: &str) -> Vec<(String, usize, usize, usize, usize)> {
    let re_open = Regex::new(r"(?s)<details([^>]*)>\s*<summary([^>]*)>(.*?)</summary>").unwrap();
    let mut out = Vec::new();
    for cap in re_open.captures_iter(text) {
        let summary = cap.get(3).unwrap().as_str().trim().to_string();
        if !summary.starts_with("पद-पाठः (यान्त्रिकः") { continue; }
        let full_start = cap.get(0).unwrap().start();
        let body_start = cap.get(0).unwrap().end();
        // find next </details>
        if let Some(rel) = text[body_start..].find("</details>") {
            let body_end = body_start + rel;
            let full_end = body_end + "</details>".len();
            out.push((summary, body_start, body_end, full_start, full_end));
        }
    }
    out
}

pub fn transform_padapatha_bodies<F>(markdown_text: &str, mut f: F, skip_js_includes: bool) -> (String, i32)
where F: FnMut(&str) -> (String, i32) {
    let mut total: i32 = 0;
    let transform_seg = |seg: &str, total: &mut i32, f: &mut F| -> String {
        let blocks = find_padapatha_leaf_blocks(seg);
        if blocks.is_empty() { return seg.to_string(); }
        // apply from end to start
        let mut out = seg.to_string();
        let mut blocks2 = blocks;
        blocks2.sort_by(|a,b| b.3.cmp(&a.3));
        for (_summary, body_start, body_end, _fs, _fe) in blocks2 {
            let body = &out[body_start..body_end];
            let (new_body, changed) = f(body);
            if changed > 0 {
                *total += changed;
                out = format!("{}{}{}", &out[..body_start], new_body, &out[body_end..]);
            }
        }
        out
    };
    if !skip_js_includes {
        let out = transform_seg(markdown_text, &mut total, &mut f);
        return (out, total);
    }
    let spans = find_js_include_spans(markdown_text);
    if spans.is_empty() {
        let out = transform_seg(markdown_text, &mut total, &mut f);
        return (out, total);
    }
    // md_curation spans are CHAR indices; convert to byte offsets for slicing.
    let byte_idx: Vec<usize> = markdown_text.char_indices().map(|(b, _)| b).collect();
    let to_byte = |char_idx: usize| -> usize {
        if char_idx >= byte_idx.len() { markdown_text.len() } else { byte_idx[char_idx] }
    };
    let mut out = String::new();
    let mut pos = 0usize;
    for (s_c, e_c) in spans {
        let (s, e) = (to_byte(s_c), to_byte(e_c));
        if pos < s {
            let seg = &markdown_text[pos..s];
            out.push_str(&transform_seg(seg, &mut total, &mut f));
        }
        out.push_str(&markdown_text[s..e]);
        pos = e;
    }
    if pos < markdown_text.len() {
        out.push_str(&transform_seg(&markdown_text[pos..], &mut total, &mut f));
    }
    (out, total)
}

pub fn repair_asya_body(body: &str) -> (String, i32) {
    let mut changed: i32 = 0;
    let mut prev_bare = String::new();
    let mut out_lines: Vec<String> = Vec::new();
    for ln in body.split_inclusive('\n') {
        let mut line = ln.to_string();
        if line.trim_start().starts_with("- ") {
            if let Some(caps) = re_bullet().captures(&line) {
                let pref = caps.get(1).unwrap().as_str().to_string();
                let tok = caps.get(2).unwrap().as_str().to_string();
                let prov = caps.get(3).unwrap().as_str().to_string();
                let trail = caps.get(4).unwrap().as_str().to_string();
                let bare = bare_devanagari(&tok);
                if safe_anvadesha_2432().contains(bare.as_str())
                    && !has_us_accents(&tok)
                    && re_asya_8128().is_match(&prov)
                    && !(bare == "अस्य" && asya_verb_upasargas().contains(prev_bare.as_str()) && !re_high_pronoun_count().is_match(&prov))
                {
                    let new_prov = re_asya_8128().replace(&prov, "अन्वादेशे अनुदात्तम्, पा॰ २.४.३२").to_string();
                    line = format!("{}{} ({}){}", pref, tok, new_prov, trail);
                    changed += 1;
                }
                prev_bare = bare;
            } else {
                prev_bare.clear();
            }
        } else {
            // keep prev_bare? Python resets on non-bullet? actually only resets when not starting with "- " but line structure; Python: if ln.lstrip().startswith("- "): ... else: prev_bare=""
            prev_bare.clear();
        }
        out_lines.push(line);
    }
    // handle case where body doesn't end with newline but last was processed
    (out_lines.join(""), changed)
}

pub fn repair_asya_tinanta_misapplied(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    if !markdown_text.contains("८.१.२८") { return (markdown_text.to_string(), 0); }
    transform_padapatha_bodies(markdown_text, |b| repair_asya_body(b), skip_js_includes)
}

pub fn repair_sandhi_leaks_body(body: &str) -> (String, i32) {
    let mut changed: i32 = 0;
    let mut out_lines: Vec<String> = Vec::new();
    for ln in body.split_inclusive('\n') {
        let mut line = ln.to_string();
        if line.trim_start().starts_with("- ") {
            if let Some(caps) = re_bullet().captures(&line) {
                let pref = caps.get(1).unwrap().as_str();
                let tok = caps.get(2).unwrap().as_str();
                let prov = caps.get(3).unwrap().as_str();
                let trail = caps.get(4).unwrap().as_str();
                if let Some(spec) = sandhi_leak_table().get(tok) {
                    let mut cleaned_prov = re_bogus_8119().replace_all(prov, "").to_string();
                    cleaned_prov = re_mula_rubber().replace_all(&cleaned_prov, "").to_string();
                    cleaned_prov = cleaned_prov.trim().trim_matches(|c: char| c == ' ' || c == ',').to_string();
                    let mut parts: Vec<String> = Vec::new();
                    if spec.is_enclitic_8118 && !["८.१.१८","८.१.२१","८.१.२२","८.१.२३"].iter().any(|t| cleaned_prov.contains(t)) {
                        parts.push("अनुदात्तम्, पा॰ ८.१.१८".to_string());
                    }
                    if !cleaned_prov.contains(spec.rule_tag) {
                        parts.push(spec.rule_tag.to_string());
                    }
                    if !cleaned_prov.is_empty() { parts.push(cleaned_prov); }
                    else { parts.push(spec.fallback_counts.to_string()); }
                    line = format!("{}{} ({}){}", pref, spec.new_tok, parts.join(", "), trail);
                    changed += 1;
                }
            }
        }
        out_lines.push(line);
    }
    (out_lines.join(""), changed)
}

pub fn repair_sandhi_leaks(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") { return (markdown_text.to_string(), 0); }
    transform_padapatha_bodies(markdown_text, |b| repair_sandhi_leaks_body(b), skip_js_includes)
}

pub fn repair_amredita_body(body: &str) -> (String, i32) {
    let mut changed: i32 = 0;
    let mut prev_tok = String::new();
    let mut prev_bare = String::new();
    let mut out_lines: Vec<String> = Vec::new();
    for ln in body.split_inclusive('\n') {
        if ln.trim_start().starts_with("- ") {
            if let Some(caps) = re_full_bullet().captures(ln) {
                let pref = caps.get(1).unwrap().as_str();
                let tok = caps.get(2).unwrap().as_str();
                let ar = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                let prov = caps.get(4).unwrap().as_str();
                let trail = caps.get(5).unwrap().as_str();
                let bare = strip_us(tok).replace('-', "");
                if ar.is_empty() && !has_us_accents(tok) && !prev_bare.is_empty() && prev_bare == bare && has_us_accents(&prev_tok) {
                    // check unlicensed
                    let is_unlic = !validator::find_unlicensed_unaccented_padas(&[ln.trim().to_string()], false).is_empty();
                    if is_unlic {
                        let clean_p = re_mula_rubber().replace_all(prov, "").to_string();
                        let clean_p = clean_p.trim().trim_matches(|c: char| c==' '||c==',').to_string();
                        let tail_s = if clean_p.is_empty() { String::new() } else { format!(", {}", clean_p) };
                        out_lines.push(format!("{}{} (द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३{}){}", pref, tok, tail_s, trail));
                        changed += 1;
                        prev_tok = tok.to_string();
                        prev_bare = bare;
                        continue;
                    }
                }
                prev_tok = if ar.is_empty() { tok.to_string() } else { ar.to_string() };
                prev_bare = bare;
            } else {
                prev_tok.clear(); prev_bare.clear();
            }
        } else {
            prev_tok.clear(); prev_bare.clear();
        }
        out_lines.push(ln.to_string());
    }
    (out_lines.join(""), changed)
}

pub fn repair_amredita_bullets(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") { return (markdown_text.to_string(), 0); }
    transform_padapatha_bodies(markdown_text, |b| repair_amredita_body(b), skip_js_includes)
}

pub fn repair_abhinihita_te_body(body: &str, is_verb: &dyn Fn(&str) -> bool) -> (String, i32) {
    if !body.contains(&format!("अ{}", US_SVARITA_STR)) { return (body.to_string(), 0); }
    let mut changed: i32 = 0;
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i: usize = 0;
    while i < lines.len() {
        let ln = lines[i];
        if i + 1 < lines.len() {
            if let Some(m1) = re_te_enclitic_line().captures(ln) {
                let ind1 = m1.get(1).unwrap().as_str();
                let tr1 = m1.get(2).unwrap().as_str();
                if let Some(m2) = re_full_bullet().captures(lines[i+1]) {
                    let pref2 = m2.get(1).unwrap().as_str();
                    let tok2 = m2.get(2).unwrap().as_str();
                    let prov2 = m2.get(4).unwrap().as_str();
                    let tr2 = m2.get(5).unwrap().as_str();
                    if tok2.starts_with(&format!("अ{}", US_SVARITA_STR)) && !tok2.contains(US_UDATTA) {
                        let bare2 = bare_devanagari(tok2);
                        let stripped_tok2 = tok2.replace(US_SVARITA_STR, "").replace('-', "");
                        let cleaned_p2 = re_mula_rubber().replace_all(prov2, "").to_string();
                        let cleaned_p2 = cleaned_p2.trim().trim_matches(|c: char| c==' '||c==',').to_string();
                        if safe_anvadesha_2432().contains(bare2.as_str()) {
                            let tail = if cleaned_p2.is_empty() { String::new() } else { format!(", {}", cleaned_p2) };
                            out.push(format!("{}- ते᳓ (*TS*-266/4763, *RV*-345/3136, *TB*-195/2709, *AV*-210/3165, *SB-M*-1400/20457){}", ind1, tr1));
                            out.push(format!("{}{} (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२{}){}", pref2, stripped_tok2, tail, tr2));
                            changed += 1; i += 2; continue;
                        }
                        let is_v = abhinihita_a_verbs().contains(bare2.as_str()) || vedic_unlicensed_finite_verbs().contains(bare2.as_str()) || is_verb(&bare2);
                        if is_v {
                            let tail = if cleaned_p2.is_empty() { "*TS*-20, *SB-M*-50".to_string() } else { cleaned_p2 };
                            out.push(format!("{}- ते᳓ (*TS*-266/4763, *RV*-345/3136, *TB*-195/2709, *AV*-210/3165, *SB-M*-1400/20457){}", ind1, tr1));
                            out.push(format!("{}{} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, {}){}", pref2, stripped_tok2, tail, tr2));
                            changed += 1; i += 2; continue;
                        }
                    }
                }
            }
        }
        out.push(ln.to_string());
        i += 1;
    }
    (out.join(""), changed)
}

pub fn repair_abhinihita_te_svarita(markdown_text: &str, skip_js_includes: bool, is_verb: &dyn Fn(&str) -> bool) -> (String, i32) {
    if !markdown_text.contains(&format!("अ{}", US_SVARITA_STR)) { return (markdown_text.to_string(), 0); }
    transform_padapatha_bodies(markdown_text, |b| repair_abhinihita_te_body(b, is_verb), skip_js_includes)
}

pub trait CountLike {
    fn count(&self, word: &str, corpus: &str) -> i64;
}

pub fn repair_spurious_trailing_visarga_body(body: &str, counter: &dyn CountLike, exclude_corpus: &str) -> (String, i32) {
    // body-level; caller provides context. Here we only operate when we see मूल-पाठः/अनाम्नातम्.
    if !body.contains("मूल-पाठः") && !body.contains("अनाम्नातम्") { return (body.to_string(), 0); }
    // This function expects to be used where mula plain is known; but easier to handle at chunk level in Python.
    // Keep as no-op placeholder; Python shell will do chunk-level logic with full context.
    let _ = (counter, exclude_corpus);
    (body.to_string(), 0)
}

/// Find `bare` word with its accents in a mula body. Returns normalized accented token or None.
/// Faithful to Python: normalizes GRETIL trailing-virāma accent and drops svarita when both present.
pub fn find_mula_accent_on_word(bare: &str, mula_body: &str) -> Option<String> {
    if bare.is_empty() || bare.chars().count() < 2 || mula_body.is_empty() { return None; }
    let re_split = Regex::new(r"[\s।॥,;|\\]+").unwrap();
    let re_trail = Regex::new(r"([\u0915-\u0939]\u094D)([\u1CD3\u1CD9])").unwrap();
    for raw_tok in re_split.split(mula_body) {
        if raw_tok.is_empty() { continue; }
        if !raw_tok.contains(US_UDATTA) && !raw_tok.contains(US_SVARITA) { continue; }
        let norm = re_trail.replace_all(raw_tok, "$2$1").to_string();
        let norm_no_sv = if norm.contains(US_UDATTA) && norm.contains(US_SVARITA) {
            norm.replace(US_SVARITA_STR, "")
        } else {
            norm.clone()
        };
        let stripped = strip_us(&norm_no_sv);
        if stripped == bare {
            return Some(norm_no_sv);
        }
        if bare.ends_with("म्") {
            let bare_prefix: String = bare.chars().take(bare.chars().count().saturating_sub(2)).collect();
            let expected = format!("{}ं", bare_prefix);
            if stripped == expected {
                if norm_no_sv.ends_with(&format!("ं{}", US_UDATTA_STR)) {
                    let mut out: String = norm_no_sv.chars().take(norm_no_sv.chars().count().saturating_sub(2)).collect();
                    out.push(US_UDATTA);
                    out.push_str("म्");
                    return Some(out);
                }
                if norm_no_sv.ends_with(&format!("ं{}", US_SVARITA_STR)) {
                    let mut out: String = norm_no_sv.chars().take(norm_no_sv.chars().count().saturating_sub(2)).collect();
                    out.push(US_SVARITA);
                    out.push_str("म्");
                    return Some(out);
                }
                if norm_no_sv.ends_with('ं') {
                    let mut out: String = norm_no_sv.chars().take(norm_no_sv.chars().count().saturating_sub(1)).collect();
                    out.push_str("म्");
                    return Some(out);
                }
            }
        }
    }
    None
}

fn update_summary_counts(summary: &str, is_vp: bool, n_vyat: usize, n_total: usize) -> String {
    let re_pp = Regex::new(r"\s*-\s*\d+/\d+\s+व्यत्यस्त-स्वराः").unwrap();
    let re_vp = Regex::new(r"\s*\(\d+/\d+\s+व्यत्यस्त-स्वराः\)").unwrap();
    if is_vp {
        let base = re_vp.replace(summary, "").to_string();
        if n_vyat > 0 && !base.contains("यन्त्र-स्वरः") {
            format!("{} ({}/{} व्यत्यस्त-स्वराः)", base.trim_end(), n_vyat, n_total)
        } else {
            base
        }
    } else {
        let base = re_pp.replace(summary, "").to_string();
        if n_vyat > 0 {
            if let Some(pos) = base.rfind(')') {
                format!("{} - {}/{} व्यत्यस्त-स्वराः{}", &base[..pos], n_vyat, n_total, &base[pos..])
            } else {
                format!("{} - {}/{} व्यत्यस्त-स्वराः", base, n_vyat, n_total)
            }
        } else {
            base
        }
    }
}

fn count_pp_bullets(pp_body: &str) -> (usize, usize) {
    let mut total = 0usize;
    let mut vyat = 0usize;
    for ln in pp_body.lines() {
        let t = ln.trim();
        if t.starts_with("- ") {
            total += 1;
            if t.contains(" → **") {
                vyat += 1;
            }
        }
    }
    (vyat, total)
}

fn re_resnick_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)<details[^>]*><summary>मूलम्\s*-\s*Resnick</summary>(.*?)</details>").unwrap())
}
fn re_vp_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)<details\s+open><summary>(विश्वास-प्रस्तुतिः[^<]*)</summary>(.*?)</details>").unwrap())
}
fn re_dev_word() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}\u{093E}-\u{094D}\u{0901}-\u{0903}]+").unwrap())
}
fn re_strip_counts() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r",?\s*\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS)\*(?:-\d+(?:/\d+)?)?").unwrap())
}

fn strip_stale_counts_keep_rules(prov: &str) -> String {
    static RE_STALE_VOC: OnceLock<Regex> = OnceLock::new();
    let re_voc = RE_STALE_VOC.get_or_init(|| {
        Regex::new(r"(?:,\s*)?(?:अपादादिः|अपादादौ|पादादिः)\s*आमन्त्रितम्\s*(?:अनुदात्तम्|आद्युदात्तम्)\s*,?\s*पा॰\s*(?:८\.१\.१९|६\.१\.१९८)").unwrap()
    });
    let cleaned = re_strip_counts().replace_all(prov, "").to_string();
    let cleaned = re_voc.replace_all(&cleaned, "").to_string();
    let trimmed = cleaned.trim().trim_matches(',').trim_matches(';').trim().to_string();
    if trimmed.is_empty() {
        "द्वितीयान्तम्, प्रातिपदिक-स्वरः".to_string()
    } else {
        trimmed
    }
}

/// Apply a cluster-level repair function over every non-`js_include` segment split at
/// `<details open><summary>विश्वास-प्रस्तुतिः` boundaries.
fn transform_mantra_clusters<F>(markdown_text: &str, mut f: F, skip_js_includes: bool) -> (String, i32)
where F: FnMut(&str) -> (String, i32) {
    let mut total: i32 = 0;
    let run_seg = |seg: &str, total: &mut i32, f: &mut F| -> String {
        let marker = "<details open><summary>विश्वास-प्रस्तुतिः";
        let mut starts: Vec<usize> = seg.match_indices(marker).map(|(i, _)| i).collect();
        if starts.is_empty() {
            let (out, c) = f(seg);
            *total += c;
            return out;
        }
        let mut out = String::with_capacity(seg.len());
        if starts[0] > 0 {
            out.push_str(&seg[..starts[0]]);
        }
        starts.push(seg.len());
        for w in starts.windows(2) {
            let chunk = &seg[w[0]..w[1]];
            let (rep, c) = f(chunk);
            *total += c;
            out.push_str(&rep);
        }
        out
    };

    if !skip_js_includes {
        let out = run_seg(markdown_text, &mut total, &mut f);
        return (out, total);
    }
    let spans = find_js_include_spans(markdown_text);
    if spans.is_empty() {
        let out = run_seg(markdown_text, &mut total, &mut f);
        return (out, total);
    }
    let byte_idx: Vec<usize> = markdown_text.char_indices().map(|(b, _)| b).collect();
    let to_byte = |char_idx: usize| -> usize {
        if char_idx >= byte_idx.len() { markdown_text.len() } else { byte_idx[char_idx] }
    };
    let mut out = String::new();
    let mut pos = 0usize;
    for (s_c, e_c) in spans {
        let (s, e) = (to_byte(s_c), to_byte(e_c));
        if pos < s {
            out.push_str(&run_seg(&markdown_text[pos..s], &mut total, &mut f));
        }
        out.push_str(&markdown_text[s..e]);
        pos = e;
    }
    if pos < markdown_text.len() {
        out.push_str(&run_seg(&markdown_text[pos..], &mut total, &mut f));
    }
    (out, total)
}

fn sync_cluster_headers(cluster: &str) -> String {
    let blocks = find_padapatha_leaf_blocks(cluster);
    if blocks.len() != 1 { return cluster.to_string(); }
    let (pp_sum, body_s, body_e, full_s, _) = &blocks[0];
    let (n_vyat, n_total) = count_pp_bullets(&cluster[*body_s..*body_e]);
    let new_pp_sum = update_summary_counts(pp_sum, false, n_vyat, n_total);
    let mut out = cluster.to_string();
    let old_pp_tag = format!("<summary>{}</summary>", pp_sum);
    let new_pp_tag = format!("<summary>{}</summary>", new_pp_sum);
    if let Some(rel) = out[*full_s..].find(&old_pp_tag) {
        let abs = *full_s + rel;
        out.replace_range(abs..abs + old_pp_tag.len(), &new_pp_tag);
    }
    if let Some(cap) = re_vp_block().captures(&out.clone()) {
        let vp_sum = cap.get(1).unwrap().as_str();
        let new_vp_sum = update_summary_counts(vp_sum, true, n_vyat, n_total);
        if new_vp_sum != vp_sum {
            let s = cap.get(1).unwrap().start();
            let e = cap.get(1).unwrap().end();
            out.replace_range(s..e, &new_vp_sum);
        }
    }
    out
}

/// Merge Resnick-confirmed split compounds (`- X → **X́**` + `- Ý` where `X+Y` appears joined in
/// `<summary>मूलम् - Resnick</summary>`), updating paired VP suggestions and `(N/P व्यत्यस्त-स्वराः)` counts.
pub fn repair_resnick_split_compounds(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    let skip_first: HashSet<&str> = [
        "न","च","वा","हि","तु","उ","ह","एव","इव","अथ","अथो","इति","इह","अत्र","तत्र","यत्र",
        "यथा","तथा","सदा","पुरा","सह","विना","तव","मम","मा","सा","या","ता","का","अह","उत","अपि",
        "फट्","स्वाहा","स्वधा","वषट्","के","ते","मे","ये","ऋताय","स्नापया","धृति",
        "त्वयि","मयि","दिशि","विक्षु","सखा","अर्यमा","सुत्वा","हविषा","मन्थिना","शीर्षा","उक्था",
        "वरा","मृता","अदि","द्वि","ष्णु","रभि","ष्ठा","ष्ट्वा","त्रा","तस्त्वा",
    ].into_iter().collect();
    let ok_halanta: HashSet<&str> = ["जगत्","सरित्","बृहत्","महत्","मरुत्","विद्युत्","सत्","चित्"].into_iter().collect();
    let suffix_frags: HashSet<&str> = ["काय","नाय","त्याय","याय","मकाय","राय","केभ्यः","कः","तान्"].into_iter().collect();
    let krdanta_tails = ["भु᳓वे","धरा᳓य","धरा᳓यै","वासिन्यै᳓","वासिने᳓","ना᳓भाय","प्राप्या᳓यै","पूज्या᳓य","धारि᳓ण्यै"];
    let savarna_a_tails = ["भायै","भाय","धाराय","रोहायै"];

    transform_mantra_clusters(markdown_text, |cluster| {
        let resn_cap = match re_resnick_block().captures(cluster) {
            Some(c) => c,
            None => return (cluster.to_string(), 0),
        };
        let resn_words: HashSet<String> = re_dev_word()
            .find_iter(resn_cap.get(1).unwrap().as_str())
            .map(|m| m.as_str().to_string())
            .collect();
        let blocks = find_padapatha_leaf_blocks(cluster);
        if blocks.len() != 1 { return (cluster.to_string(), 0); }
        let (_pp_sum, body_s, body_e, _fs, _fe) = &blocks[0];
        let body = &cluster[*body_s..*body_e];

        let raw_lines: Vec<&str> = body.split_inclusive('\n').collect();
        let mut new_lines: Vec<String> = Vec::with_capacity(raw_lines.len());
        let mut vp_replacements: Vec<(String, String, String, String, bool)> = Vec::new();
        let mut changed: i32 = 0;
        let mut i = 0usize;
        while i < raw_lines.len() {
            if i + 1 < raw_lines.len() {
                if let (Some(c1), Some(c2)) = (re_full_bullet().captures(raw_lines[i]), re_full_bullet().captures(raw_lines[i + 1])) {
                    let old1 = c1.get(2).unwrap().as_str();
                    let new1_opt = c1.get(3).map(|m| m.as_str());
                    let old2 = c2.get(2).unwrap().as_str();
                    let new2_opt = c2.get(3).map(|m| m.as_str());
                    let prov2 = c2.get(4).unwrap().as_str();
                    if let (Some(new1), None) = (new1_opt, new2_opt) {
                        if !has_us_accents(old1) && has_us_accents(new1) && has_us_accents(old2)
                            && !prov2.contains("तिङन्त") && !prov2.contains("८.१.२८") && !prov2.contains("८.१.१८")
                        {
                            let bare1 = strip_us(old1).replace('-', "");
                            let bare2 = strip_us(old2).replace('-', "");
                            let joined = format!("{}{}", bare1, bare2);
                            let stem_ok = bare1.chars().count() >= 2
                                && bare2.chars().count() >= 2
                                && !skip_first.contains(bare1.as_str())
                                && !["स्वाहा","स्वधा","नमः","वषट्","ते","मे","नः","वः","मि","चन","चित्"].contains(&bare2.as_str())
                                && !bare1.ends_with('ः') && !bare1.ends_with("म्") && !bare1.ends_with('ं')
                                && (!bare1.ends_with('्') || ok_halanta.contains(bare1.as_str()));
                            let bare2_no_v = bare2.trim_end_matches(|c| c == 'ः' || c == 'ं');
                            let bare2_stem = bare2_no_v.strip_suffix("म्").unwrap_or(bare2_no_v);
                            let joined_stem = format!("{}{}", bare1, bare2_stem);
                            let bare2_full_ending = [
                                "भ्यः","भ्य","ाय","ायै","स्य","म्","या","र्ति","याः","भिः",
                                "ेषु","ासु","ानाम्","ाणाम्","ेभ्यः","ाभ्यः","न्","ः",
                            ].iter().any(|s| bare2.ends_with(s));
                            let resn_match = resn_words.contains(&joined)
                                || resn_words.contains(&joined_stem)
                                || (bare2_full_ending
                                    && bare2_stem.chars().count() >= 2
                                    && resn_words.iter().any(|rw| rw.starts_with(&joined_stem)));
                            if stem_ok && resn_match {
                                let is_frag = suffix_frags.contains(bare2.as_str());
                                let merged_tok = if is_frag {
                                    format!("{}{}", bare1, old2)
                                } else if bare1.ends_with('ा') && savarna_a_tails.contains(&bare2.as_str()) {
                                    let stem_a: String = bare1.chars().take(bare1.chars().count() - 1).collect();
                                    format!("{}-आ{}", stem_a, old2)
                                } else {
                                    format!("{}-{}", old1, old2)
                                };
                                let prov_str = if is_frag {
                                    "प्रत्ययस्वरः पा॰ ३.१.३"
                                } else if krdanta_tails.iter().any(|t| old2.ends_with(t)) {
                                    "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"
                                } else {
                                    "समासस्य पा॰ ६.१.२२३"
                                };
                                let pref = c1.get(1).unwrap().as_str();
                                let trail = c2.get(5).unwrap().as_str();
                                new_lines.push(format!("{}{} ({}){}", pref, merged_tok, prov_str, trail));
                                vp_replacements.push((old1.to_string(), new1.to_string(), old2.to_string(), bare1, !is_frag));
                                changed += 1;
                                i += 2;
                                continue;
                            }
                        }
                    }
                }
            }
            new_lines.push(raw_lines[i].to_string());
            i += 1;
        }
        if changed == 0 {
            return (cluster.to_string(), 0);
        }
        let new_body = new_lines.concat();
        let mut out = format!("{}{}{}", &cluster[..*body_s], new_body, &cluster[*body_e..]);
        // Update paired VP block
        if let Some(vp_cap) = re_vp_block().captures(&out.clone()) {
            let vp_s = vp_cap.get(2).unwrap().start();
            let vp_e = vp_cap.get(2).unwrap().end();
            let mut vp_body = out[vp_s..vp_e].to_string();
            for (old1, new1, tok2, bare1, use_hyphen) in &vp_replacements {
                let b1 = old1.replace('-', "");
                let n1 = new1.replace('-', "");
                let t2 = tok2.replace('-', "");
                let joiner = if *use_hyphen { "-" } else { "" };
                let target = format!("{}{}{}", bare1, joiner, t2);
                // Case 1: [[old1|new1]] tok2
                let pat1 = format!("[[{}|{}]] {}", b1, n1, t2);
                if vp_body.contains(&pat1) {
                    vp_body = vp_body.replace(&pat1, &target);
                }
                // Case 2: [[old1tok2|new1tok2]]
                let pat2 = format!("[[{}{}|{}{}", b1, t2, n1, t2);
                let pat2_full = format!("{}]]", pat2);
                if vp_body.contains(&pat2_full) {
                    vp_body = vp_body.replace(&pat2_full, &target);
                }
                // Case 3: [[old1|new1]] followed by space+tok2 where old1 had hyphen/different form
                let pat3 = format!("[[{}|{}]]", b1, n1);
                if vp_body.contains(&pat3) {
                    vp_body = vp_body.replace(&pat3, bare1);
                }
            }
            out.replace_range(vp_s..vp_e, &vp_body);
        }
        out = sync_cluster_headers(&out);
        (out, changed)
    }, skip_js_includes)
}

/// Repair Vaikhānasa `मावा॑हयामि` / `नावा॑हयामि` mis-splits (`- मा᳓` + `- अ᳓व` + `- आहयामि` →
/// accusative `-म्`/`-न्` on preceding pada + `- आ᳓` + `- वाहयामि`), including `ब्रह्म + अ᳓ण → ब्रह्मा᳓णम्`.
pub fn repair_avahayami_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    const AA_PROV: &str = "*TS*-1105, *RV*-2810, *TB*-560, *TK*-33, *AV*-1042, *SB-M*-2168, *SB-K*-2148, *VS-M*-464, *VS-K*-399, *KS*-205, *MS*-1134";
    const BRAHMANAM_PROV: &str = "*TS*-1/23, *RV*-5/47, *TB*-3/36, *AV*-4/64, *VS-M*-2/14, *VS-K*-3/14, *MS*-1/28";

    transform_mantra_clusters(markdown_text, |cluster| {
        if !cluster.contains("आहयामि") && !cluster.contains("आह᳓यामि") && !cluster.contains("आ᳓हयामि") && !cluster.contains("आ᳙हयामि") && !cluster.contains("- आह") {
            return (cluster.to_string(), 0);
        }
        let blocks = find_padapatha_leaf_blocks(cluster);
        if blocks.len() != 1 { return (cluster.to_string(), 0); }
        let (_pp_sum, body_s, body_e, _fs, _fe) = &blocks[0];
        let body = &cluster[*body_s..*body_e];

        let raw_lines: Vec<&str> = body.split_inclusive('\n').collect();
        let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len());
        let mut changed: i32 = 0;
        let mut unwrap_brahma = false;
        let mut i = 0usize;
        while i < raw_lines.len() {
            if i + 2 < raw_lines.len() {
                if let (Some(c1), Some(c2), Some(c3)) = (
                    re_full_bullet().captures(raw_lines[i]),
                    re_full_bullet().captures(raw_lines[i + 1]),
                    re_full_bullet().captures(raw_lines[i + 2]),
                ) {
                    let t1 = c1.get(2).unwrap().as_str();
                    let t1_arrow = c1.get(3).is_some();
                    let t2 = c2.get(2).unwrap().as_str();
                    let t3_old = c3.get(2).unwrap().as_str();
                    let t3_new = c3.get(3).map(|m| m.as_str());
                    let is_ma_or_na = !t1_arrow && matches!(t1, "मा᳓" | "मा" | "न᳓");
                    let is_ava = matches!(t2, "अ᳓व" | "अव" | "अव᳓");
                    let t3_bare = strip_us(t3_old);
                    let mut is_ahayami = t3_bare == "आहयामि" && (t3_new.is_none() || t3_new == Some("आहयामि"));
                    let mut step_len = 3usize;
                    let mut trail_end = c3.get(5).unwrap().as_str();
                    let mut vah_has_vyat = t3_new.is_some() || has_us_accents(t3_old);
                    let mut t4_old_opt: Option<&str> = None;
                    if !is_ahayami && t3_bare == "आह" && i + 3 < raw_lines.len() {
                        if let Some(c4) = re_full_bullet().captures(raw_lines[i + 3]) {
                            let t4_old = c4.get(2).unwrap().as_str();
                            let t4_new = c4.get(3).map(|m| m.as_str());
                            if strip_us(t4_old) == "यामि" && (t4_new.is_none() || t4_new == Some("यामि")) {
                                is_ahayami = true;
                                step_len = 4;
                                trail_end = c4.get(5).unwrap().as_str();
                                t4_old_opt = Some(t4_old);
                                vah_has_vyat = t3_new.is_some() || t4_new.is_some() || has_us_accents(t3_old) || has_us_accents(t4_old);
                            }
                        }
                    }

                    if is_ma_or_na && is_ava && is_ahayami {
                        let suf = if t1 == "न᳓" { "न्" } else { "म्" };
                        // Check if last two emitted lines are ब्रह्म + अ᳓ण
                        let mut handled_brahma = false;
                        if suf == "म्" && out_lines.len() >= 2 {
                            if let (Some(pb1), Some(pb2)) = (
                                re_full_bullet().captures(&out_lines[out_lines.len() - 2]),
                                re_full_bullet().captures(&out_lines[out_lines.len() - 1]),
                            ) {
                                let b1_old = pb1.get(2).unwrap().as_str();
                                let b2_old = pb2.get(2).unwrap().as_str();
                                let b1_bare = strip_us(b1_old);
                                let b2_bare = strip_us(b2_old);
                                if b1_bare == "ब्रह्म" && b2_bare == "अण" {
                                    let pref = pb1.get(1).unwrap().as_str().to_string();
                                    let trail = pb2.get(5).unwrap().as_str().to_string();
                                    let was_dual = b1_old == "ब्र᳓ह्म";
                                    out_lines.pop();
                                    out_lines.pop();
                                    if was_dual {
                                        out_lines.push(format!("{}ब्र᳓ह्मा᳓णम् → **ब्रह्मा᳓णम्** (अनेकोदात्त-दोषः पा॰ ६.१.१५८, {}){}", pref, BRAHMANAM_PROV, trail));
                                    } else {
                                        out_lines.push(format!("{}ब्रह्मा᳓णम् ({}){}", pref, BRAHMANAM_PROV, trail));
                                        unwrap_brahma = true;
                                    }
                                    handled_brahma = true;
                                }
                            }
                        }
                        // Otherwise append -म् / -न् to previous emitted bullet if it doesn't end in म्/न्/ः/ं
                        if !handled_brahma && !out_lines.is_empty() {
                            if let Some(prev_cap) = re_full_bullet().captures(&out_lines[out_lines.len() - 1].clone()) {
                                let p_pref = prev_cap.get(1).unwrap().as_str();
                                let p_old = prev_cap.get(2).unwrap().as_str();
                                let p_new = prev_cap.get(3).map(|m| m.as_str());
                                let p_prov = prev_cap.get(4).unwrap().as_str();
                                let p_trail = prev_cap.get(5).unwrap().as_str();
                                let p_bare = strip_us(p_old);
                                if !p_bare.ends_with("म्") && !p_bare.ends_with("न्") && !p_bare.ends_with('ः') && !p_bare.ends_with('ं') && !p_bare.ends_with('्') {
                                    let clean_prov = strip_stale_counts_keep_rules(p_prov);
                                    let updated = if let Some(pn) = p_new {
                                        format!("{}{}{} → **{}{}{}** ({}){}", p_pref, p_old, suf, pn, suf, "", clean_prov, p_trail)
                                    } else {
                                        format!("{}{}{} ({}){}", p_pref, p_old, suf, clean_prov, p_trail)
                                    };
                                    *out_lines.last_mut().unwrap() = updated;
                                }
                            }
                        }
                        let pref1 = c1.get(1).unwrap().as_str();
                        let trail1 = c1.get(5).unwrap().as_str();
                        if t1 == "मा" {
                            out_lines.push(format!("{}आ → **आ᳓** (उपसर्गाश्चाभिवर्जम् फि॰ ४.१३, {}){}", pref1, AA_PROV, trail1));
                        } else {
                            out_lines.push(format!("{}आ᳓ ({}){}", pref1, AA_PROV, trail1));
                        }
                        // Preserve any vyatyasta accent on वाहयामि
                        let vah_line = if vah_has_vyat {
                            let old_vah = if let Some(t4o) = t4_old_opt {
                                format!("{}{}", t3_old.replacen("आ", "वा", 1), t4o)
                            } else {
                                t3_old.replacen("आ", "वा", 1)
                            };
                            format!("{}{} → **वाहयामि** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८){}", pref1, old_vah, trail_end)
                        } else {
                            format!("{}वाहयामि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८){}", pref1, trail_end)
                        };
                        out_lines.push(vah_line);
                        changed += 1;
                        i += step_len;
                        continue;
                    }
                }
            }
            out_lines.push(raw_lines[i].to_string());
            i += 1;
        }
        if changed == 0 {
            return (cluster.to_string(), 0);
        }
        let new_body = out_lines.concat();
        let mut out = format!("{}{}{}", &cluster[..*body_s], new_body, &cluster[*body_e..]);
        if unwrap_brahma {
            if let Some(vp_cap) = re_vp_block().captures(&out.clone()) {
                let vp_s = vp_cap.get(2).unwrap().start();
                let vp_e = vp_cap.get(2).unwrap().end();
                let mut vp_body = out[vp_s..vp_e].to_string();
                vp_body = vp_body.replace("[[ब्रह्मा᳓ण|ब्र᳓ह्मा᳓ण]]", "ब्रह्मा᳓ण");
                out.replace_range(vp_s..vp_e, &vp_body);
            }
        }
        out = sync_cluster_headers(&out);
        (out, changed)
    }, skip_js_includes)
}

/// Repair Vaikhānasa `मूलम् - १९४५` stray-space dative splits `<X> य॒स्वाहा॑` / `<X> यै॒स्वाहा॑`
/// where `पद-पाठः` split `यस्वाहा` / `यैस्वाहा` into `- यः` / `- यैः → **यैः᳓**` + `- वा᳓हा`.
pub fn repair_ya_svaha_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    const SVAHA_PROV: &str = "*TS*-875, *RV*-19, *TB*-405, *TK*-98, *AV*-171, *SB-M*-482, *SB-K*-444, *VS-M*-591, *VS-K*-480, *KS*-113, *MS*-519";
    let re_vp_sug_ya = Regex::new(r"\[\[([^\[\]|]+)\|([^\[\]|]+)\]\]\s+(?:\[\[यस्वा\u{1CD3}हा\|य\u{1CD3}स्वा\u{1CD3}हा\]\]|यस्वा\u{1CD3}हा)").unwrap();
    let re_vp_sug_yai = Regex::new(r"\[\[([^\[\]|]+)\|([^\[\]|]+)\]\]\s+(?:\[\[यैस्वा\u{1CD3}हा\|यै\u{1CD3}स्वा\u{1CD3}हा\]\]|यैस्वा\u{1CD3}हा)").unwrap();
    let re_vp_plain_ya = Regex::new(r"([^\s\[\]|]+)\s+(?:\[\[यस्वा\u{1CD3}हा\|य\u{1CD3}स्वा\u{1CD3}हा\]\]|यस्वा\u{1CD3}हा)").unwrap();
    let re_vp_plain_yai = Regex::new(r"([^\s\[\]|]+)\s+(?:\[\[यैस्वा\u{1CD3}हा\|यै\u{1CD3}स्वा\u{1CD3}हा\]\]|यैस्वा\u{1CD3}हा)").unwrap();

    transform_mantra_clusters(markdown_text, |cluster| {
        if !cluster.contains("- वा᳓हा") {
            return (cluster.to_string(), 0);
        }
        let blocks = find_padapatha_leaf_blocks(cluster);
        if blocks.len() != 1 { return (cluster.to_string(), 0); }
        let (_pp_sum, body_s, body_e, _fs, _fe) = &blocks[0];
        let body = &cluster[*body_s..*body_e];

        let raw_lines: Vec<&str> = body.split_inclusive('\n').collect();
        let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len());
        let mut changed: i32 = 0;
        let mut i = 0usize;
        while i < raw_lines.len() {
            if i + 1 < raw_lines.len() && !out_lines.is_empty() {
                if let (Some(c1), Some(c2)) = (
                    re_full_bullet().captures(raw_lines[i]),
                    re_full_bullet().captures(raw_lines[i + 1]),
                ) {
                    let t1_old = c1.get(2).unwrap().as_str();
                    let t1_new = c1.get(3).map(|m| m.as_str());
                    let t2_old = c2.get(2).unwrap().as_str();
                    let t2_new = c2.get(3).map(|m| m.as_str());
                    let is_ya = matches!(t1_old, "यः" | "यः᳓") && t1_new.is_none();
                    let is_yai = t1_old == "यैः" && (t1_new.is_none() || t1_new == Some("यैः᳓"));
                    let is_vaha = t2_old == "वा᳓हा" && t2_new.is_none();
                    if (is_ya || is_yai) && is_vaha {
                        let tail = if is_yai { "यै" } else { "य" };
                        let prev_line = out_lines.last().unwrap().clone();
                        if let Some(pc) = re_full_bullet().captures(&prev_line) {
                            let p_pref = pc.get(1).unwrap().as_str();
                            let p_old = pc.get(2).unwrap().as_str();
                            let p_new = pc.get(3).map(|m| m.as_str());
                            let p_prov = pc.get(4).unwrap().as_str();
                            let p_trail = pc.get(5).unwrap().as_str();
                            let p_old_base = p_old.strip_suffix('ः').unwrap_or(p_old);
                            let clean_prov = {
                                let cleaned = re_strip_counts().replace_all(p_prov, "").to_string();
                                let trimmed = cleaned.trim().trim_matches(',').trim_matches(';').trim().to_string();
                                if trimmed.is_empty() { "चतुर्थ्यन्तम्, प्रातिपदिक-स्वरः".to_string() } else { trimmed }
                            };
                            let updated = if let Some(pn) = p_new {
                                let pn_base = pn.strip_suffix('ः').unwrap_or(pn);
                                format!("{}{}{} → **{}{}{}** ({}){}", p_pref, p_old_base, tail, pn_base, tail, "", clean_prov, p_trail)
                            } else {
                                let suf_acc = if t1_old == "यः᳓" && !has_us_accents(p_old_base) { "य᳓" } else { tail };
                                format!("{}{}{} ({}){}", p_pref, p_old_base, suf_acc, clean_prov, p_trail)
                            };
                            *out_lines.last_mut().unwrap() = updated;
                            let pref1 = c1.get(1).unwrap().as_str();
                            let trail2 = c2.get(5).unwrap().as_str();
                            out_lines.push(format!("{}स्वा᳓हा ({}){}", pref1, SVAHA_PROV, trail2));
                            changed += 1;
                            i += 2;
                            continue;
                        }
                    }
                }
            }
            out_lines.push(raw_lines[i].to_string());
            i += 1;
        }
        if changed == 0 {
            return (cluster.to_string(), 0);
        }
        let new_body = out_lines.concat();
        let mut out = format!("{}{}{}", &cluster[..*body_s], new_body, &cluster[*body_e..]);
        if let Some(vp_cap) = re_vp_block().captures(&out.clone()) {
            let vp_s = vp_cap.get(2).unwrap().start();
            let vp_e = vp_cap.get(2).unwrap().end();
            let mut vp_body = out[vp_s..vp_e].to_string();
            vp_body = re_vp_sug_ya.replace_all(&vp_body, "[[${1}य|${2}य]] स्वा᳓हा").to_string();
            vp_body = re_vp_sug_yai.replace_all(&vp_body, "[[${1}यै|${2}यै]] स्वा᳓हा").to_string();
            vp_body = re_vp_plain_ya.replace_all(&vp_body, "${1}य स्वा᳓हा").to_string();
            vp_body = re_vp_plain_yai.replace_all(&vp_body, "${1}यै स्वा᳓हा").to_string();
            out.replace_range(vp_s..vp_e, &vp_body);
        }
        out = sync_cluster_headers(&out);
        (out, changed)
    }, skip_js_includes)
}

/// Repair recurring Vaikhānasa `मूलम् - १९४५` OCR/sandhi mis-splits in `पद-पाठः` and paired `विश्वास-प्रस्तुतिः`:
/// 1. `भूता᳓नाम्` + `ऋता-षा᳓ट्` (`- मृता → **मृता᳓**` + `- षा᳓ट्`/`- पा᳓ट्`/`- पा᳓त्`)
/// 2. `त्राता᳓रम्` + `इ᳓न्द्रम्` (`- त्रा → **त्रा᳓**` + `- ता᳓र` + `- मि᳓न्` + `- द्रम्`)
/// 3. `सु᳓वः` + `आदित्या᳓य` (`- सु᳓` + `- वरा → **व᳓रा**` + `- दित्या᳓य`)
/// 4. `अ᳓दिते` / `अदिते` (`- अदि → **अ᳓दि**` + `- ते`/`- ते᳓`)
/// 5. `सर्प-जि᳓त्` + `विष्णु-वा᳓हनः` (`- सर्प्` + `- अ᳓जि` + `- द्वि → **द्वि᳓**` + `- ष्णु → **ष्णु᳓**` + `- वा᳓हनः`)
pub fn repair_vaikhanasa_sandhi_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    const BHUTANAM_PROV: &str = "*TS*-14/162, *RV*-11/43, *TB*-10/90, *AV*-28/143, *VS-M*-9/38, *VS-K*-8/31, *MS*-10/123";
    const RTASHAT_PROV: &str = "*TS*-1, *VS-M*-1, *VS-K*-1, *KS*-1, *MS*-1";
    const AGNIH_PROV: &str = "*TS*-403/1199, *RV*-393/856, *TB*-199/467, *TK*-20/100, *AV*-219/419, *SB-M*-1226/2495, *SB-K*-1173/2312, *VS-M*-122/324, *VS-K*-116/345, *KS*-72/169, *MS*-475/1168";
    const TVAT_PROV: &str = "*TS*-6/313, *RV*-46/1488, *TB*-9/98, *AV*-24/628, *SB-M*-32/388, *SB-K*-58/387, *VS-M*-8/215, *VS-K*-7/167, *KS*-2/65, *MS*-2/271";
    const TRATARAM_PROV: &str = "*TS*-2/5, *RV*-1/14, *TB*-2, *AV*-2/10, *VS-M*-1, *VS-K*-1, *MS*-2/5";
    const INDRAM_PROV: &str = "*TS*-120/497, *RV*-483/1345, *TB*-69/273, *TK*-3/8, *AV*-177/607, *SB-M*-184/536, *SB-K*-162/509, *VS-M*-90/390, *VS-K*-83/370, *KS*-30/109, *MS*-169/617";
    const SUVAH_PROV: &str = "*TS*-67, *RV*-199, *TB*-16, *TK*-22, *AV*-172, *SB-M*-100, *SB-K*-95, *VS-M*-100, *VS-K*-88, *KS*-30, *MS*-178";
    const ADITYAYA_PROV: &str = "*TS*-11/195, *TB*-6/125, *TK*-1/21, *AV*-2/71, *SB-M*-2/445, *SB-K*-2/438, *VS-M*-1/44, *VS-K*-2/58, *KS*-2/46, *MS*-11/218";
    const ADITE_PROV: &str = "*TS*-11/45, *RV*-5/28, *TB*-3/28, *AV*-2/12, *SB-M*-16/127, *SB-K*-14/125, *VS-M*-2/11, *VS-K*-2/15, *MS*-3/29";

    transform_mantra_clusters(markdown_text, |cluster| {
        if !cluster.contains("- मृता → **मृता᳓**")
            && !cluster.contains("- त्रा → **त्रा᳓**")
            && !cluster.contains("- वरा → **व᳓रा**")
            && !cluster.contains("- अदि → **अ᳓दि**")
            && !cluster.contains("- ष्णु → **ष्णु᳓**")
            && !cluster.contains("- स्तप् ")
        {
            return (cluster.to_string(), 0);
        }
        let blocks = find_padapatha_leaf_blocks(cluster);
        if blocks.len() != 1 { return (cluster.to_string(), 0); }
        let (_pp_sum, body_s, body_e, _fs, _fe) = &blocks[0];
        let body = &cluster[*body_s..*body_e];

        let raw_lines: Vec<&str> = body.split_inclusive('\n').collect();
        let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len());
        let mut vp_subs: Vec<(&str, &str)> = Vec::new();
        let mut changed: i32 = 0;
        let mut i = 0usize;
        let mut bullet_idx: usize = 0;

        let cap_toks = |ln: &str| -> Option<(String, String, Option<String>, String)> {
            let c = re_full_bullet().captures(ln)?;
            Some((
                c.get(1).unwrap().as_str().to_string(),
                c.get(2).unwrap().as_str().to_string(),
                c.get(3).map(|m| m.as_str().to_string()),
                c.get(5).unwrap().as_str().to_string(),
            ))
        };

        while i < raw_lines.len() {
            // 1. भूता᳓नाम् + ऋता-षा᳓ट्
            if i + 1 < raw_lines.len() {
                if let (Some((pref1, t1_old, t1_new, _)), Some((_, t2_old, t2_new, trail2))) = (
                    cap_toks(raw_lines[i]),
                    cap_toks(raw_lines[i + 1]),
                ) {
                    if t1_old == "मृता"
                        && t1_new.as_deref() == Some("मृता᳓")
                        && matches!(t2_old.as_str(), "षा᳓ट्" | "पा᳓ट्" | "पा᳓त्")
                        && t2_new.is_none()
                    {
                        let mut matched_prev = false;
                        // Sub-case A: preceded by - भूत / - भू᳓त + - अ᳓ना
                        if out_lines.len() >= 2 {
                            if let (Some((_, p1o, p1n, _)), Some((_, p2o, p2n, _))) = (
                                cap_toks(&out_lines[out_lines.len() - 2]),
                                cap_toks(&out_lines[out_lines.len() - 1]),
                            ) {
                                if matches!(p1o.as_str(), "भूत" | "भू᳓त") && p1n.is_none()
                                    && p2o == "अ᳓ना" && p2n.is_none()
                                {
                                    out_lines.pop();
                                    out_lines.pop();
                                    out_lines.push(format!("{}भूता᳓नाम् ({})\n", pref1, BHUTANAM_PROV));
                                    out_lines.push(format!("{}ऋता-षा᳓ट् ({}){}", pref1, RTASHAT_PROV, trail2));
                                    matched_prev = true;
                                }
                            }
                        }
                        // Sub-case B: preceded by - अग्नि᳓भू + - ता᳓न् + - आ
                        if !matched_prev && out_lines.len() >= 3 {
                            if let (Some((_, p1o, _, _)), Some((_, p2o, _, _)), Some((_, p3o, _, _))) = (
                                cap_toks(&out_lines[out_lines.len() - 3]),
                                cap_toks(&out_lines[out_lines.len() - 2]),
                                cap_toks(&out_lines[out_lines.len() - 1]),
                            ) {
                                if p1o == "अग्नि᳓भू" && p2o == "ता᳓न्" && p3o == "आ" {
                                    out_lines.pop();
                                    out_lines.pop();
                                    out_lines.pop();
                                    out_lines.push(format!("{}अग्निः᳓ ({})\n", pref1, AGNIH_PROV));
                                    out_lines.push(format!("{}भूता᳓नाम् ({})\n", pref1, BHUTANAM_PROV));
                                    out_lines.push(format!("{}ऋता-षा᳓ट् ({}){}", pref1, RTASHAT_PROV, trail2));
                                    matched_prev = true;
                                }
                            }
                        }
                        // Sub-case B2: preceded by - ता᳓न् + - आ (when भू was already consumed or separate)
                        if !matched_prev && out_lines.len() >= 2 {
                            if let (Some((_, p1o, _, _)), Some((_, p2o, _, _))) = (
                                cap_toks(&out_lines[out_lines.len() - 2]),
                                cap_toks(&out_lines[out_lines.len() - 1]),
                            ) {
                                if p1o == "ता᳓न्" && p2o == "आ" {
                                    out_lines.pop();
                                    out_lines.pop();
                                    out_lines.push(format!("{}भूता᳓नाम् ({})\n", pref1, BHUTANAM_PROV));
                                    out_lines.push(format!("{}ऋता-षा᳓ट् ({}){}", pref1, RTASHAT_PROV, trail2));
                                    matched_prev = true;
                                }
                            }
                        }
                        // Sub-case C: preceded by - त्व᳓/त्व + - दग्नि᳓[र्]भूता᳓ना → **द᳓ग्नि[र्]भूताना**
                        if !matched_prev && out_lines.len() >= 2 {
                            if let (Some((_, p1o, p1n, _)), Some((_, p2o, p2n, _))) = (
                                cap_toks(&out_lines[out_lines.len() - 2]),
                                cap_toks(&out_lines[out_lines.len() - 1]),
                            ) {
                                if matches!(p1o.as_str(), "त्व᳓" | "त्व") && p1n.is_none()
                                    && matches!(p2o.as_str(), "दग्नि᳓र्भूता᳓ना" | "दग्नि᳓भूता᳓ना")
                                    && p2n.is_some()
                                {
                                    out_lines.pop();
                                    out_lines.pop();
                                    out_lines.push(format!("{}त्व᳓त् ({})\n", pref1, TVAT_PROV));
                                    out_lines.push(format!("{}अग्निः᳓ ({})\n", pref1, AGNIH_PROV));
                                    out_lines.push(format!("{}भूता᳓नाम् ({})\n", pref1, BHUTANAM_PROV));
                                    out_lines.push(format!("{}ऋता-षा᳓ट् ({}){}", pref1, RTASHAT_PROV, trail2));
                                    vp_subs.push(("[[दग्नि᳓र्भूता᳓ना|द᳓ग्निर्भूताना]]", "दग्नि᳓र्भूता᳓ना"));
                                    vp_subs.push(("[[दग्नि᳓भूता᳓ना|द᳓ग्निभूताना]]", "दग्नि᳓भूता᳓ना"));
                                    matched_prev = true;
                                }
                            }
                        }
                        // Sub-case D: preceded by combined - प्र᳓जापतेन᳓त्व᳓द्दग्नि᳓र्भूता᳓ना → ...
                        if !matched_prev && !out_lines.is_empty() {
                            if let Some((_, p1o, _, _)) = cap_toks(&out_lines[out_lines.len() - 1]) {
                                if p1o.ends_with("भूता᳓ना") {
                                    out_lines.push(format!("{}ऋता-षा᳓ट् ({}){}", pref1, RTASHAT_PROV, trail2));
                                    matched_prev = true;
                                }
                            }
                        }
                        if matched_prev {
                            vp_subs.push(("[[मृताषा᳓ट्|मृता᳓षा᳓ट्]]", "मृताषा᳓ट्"));
                            vp_subs.push(("[[मृतापा᳓ट्|मृता᳓पा᳓ट्]]", "मृतापा᳓ट्"));
                            vp_subs.push(("[[मृतापा᳓त्|मृता᳓पा᳓त्]]", "मृतापा᳓त्"));
                            vp_subs.push(("[[मृता|मृता᳓]]", "मृता"));
                            changed += 1;
                            i += 2;
                            bullet_idx += 2;
                            continue;
                        }
                    }
                }
            }

            // 2. त्राता᳓रम् + इ᳓न्द्रम्
            if i + 3 < raw_lines.len() {
                if let (
                    Some((pref1, t1o, t1n, _)),
                    Some((_, t2o, t2n, _)),
                    Some((_, t3o, t3n, _)),
                    Some((_, t4o, t4n, trail4)),
                ) = (
                    cap_toks(raw_lines[i]),
                    cap_toks(raw_lines[i + 1]),
                    cap_toks(raw_lines[i + 2]),
                    cap_toks(raw_lines[i + 3]),
                ) {
                    if t1o == "त्रा" && t1n.as_deref() == Some("त्रा᳓")
                        && t2o == "ता᳓र" && t2n.is_none()
                        && t3o == "मि᳓न्" && t3n.is_none()
                        && t4o == "द्रम्" && t4n.is_none()
                    {
                        out_lines.push(format!("{}त्राता᳓रम् ({})\n", pref1, TRATARAM_PROV));
                        out_lines.push(format!("{}इ᳓न्द्रम् ({}){}", pref1, INDRAM_PROV, trail4));
                        vp_subs.push(("[[त्राता᳓र|त्रा᳓ता᳓र]]", "त्राता᳓र"));
                        vp_subs.push(("[[त्रा|त्रा᳓]]", "त्रा"));
                        changed += 1;
                        i += 4;
                        bullet_idx += 4;
                        continue;
                    }
                }
            }

            // 3. सु᳓वः + आदित्या᳓य
            if i + 2 < raw_lines.len() {
                if let (
                    Some((pref1, t1o, t1n, _)),
                    Some((_, t2o, t2n, _)),
                    Some((_, t3o, t3n, trail3)),
                ) = (
                    cap_toks(raw_lines[i]),
                    cap_toks(raw_lines[i + 1]),
                    cap_toks(raw_lines[i + 2]),
                ) {
                    if t1o == "सु᳓" && t1n.is_none()
                        && t2o == "वरा" && t2n.as_deref() == Some("व᳓रा")
                        && t3o == "दित्या᳓य" && t3n.is_none()
                    {
                        out_lines.push(format!("{}सु᳓वः ({})\n", pref1, SUVAH_PROV));
                        out_lines.push(format!("{}आदित्या᳓य ({}){}", pref1, ADITYAYA_PROV, trail3));
                        vp_subs.push(("[[सु᳓वरा|सु᳓व᳓रा]]", "सु᳓वरा"));
                        vp_subs.push(("[[वरा|व᳓रा]]", "वरा"));
                        changed += 1;
                        i += 3;
                        bullet_idx += 3;
                        continue;
                    }
                }
            }

            // 4. अ᳓दिते / अदिते (- अदि → **अ᳓दि** + - ते / - ते᳓)
            if i + 1 < raw_lines.len() {
                if let (
                    Some((pref1, t1o, t1n, _)),
                    Some((_, t2o, t2n, trail2)),
                ) = (
                    cap_toks(raw_lines[i]),
                    cap_toks(raw_lines[i + 1]),
                ) {
                    if t1o == "अदि" && t1n.as_deref() == Some("अ᳓दि")
                        && matches!(t2o.as_str(), "ते" | "ते᳓") && t2n.is_none()
                    {
                        if bullet_idx == 0 {
                            if t2o == "ते᳓" {
                                out_lines.push(format!("{}अदिते᳓ → **अ᳓दिते** (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, {}){}", pref1, ADITE_PROV, trail2));
                            } else {
                                out_lines.push(format!("{}अदिते → **अ᳓दिते** (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, {}){}", pref1, ADITE_PROV, trail2));
                            }
                            vp_subs.push(("[[अदि|अ᳓दि]] ते᳓", "[[अदिते᳓|अ᳓दिते]]"));
                            vp_subs.push(("[[अदि|अ᳓दि]] ते", "[[अदिते|अ᳓दिते]]"));
                        } else {
                            out_lines.push(format!("{}अदिते (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, {}){}", pref1, ADITE_PROV, trail2));
                            vp_subs.push(("[[अदि|अ᳓दि]] ते", "अदिते"));
                            vp_subs.push(("[[अदि|अ᳓दि]]", "अदि"));
                        }
                        changed += 1;
                        i += 2;
                        bullet_idx += 2;
                        continue;
                    }
                }
            }

            // 5. सर्प-जि᳓त् + विष्णु-वा᳓हनः
            if i + 4 < raw_lines.len() {
                if let (
                    Some((pref1, t1o, t1n, _)),
                    Some((_, t2o, t2n, _)),
                    Some((_, t3o, t3n, _)),
                    Some((_, t4o, t4n, _)),
                    Some((_, t5o, t5n, trail5)),
                ) = (
                    cap_toks(raw_lines[i]),
                    cap_toks(raw_lines[i + 1]),
                    cap_toks(raw_lines[i + 2]),
                    cap_toks(raw_lines[i + 3]),
                    cap_toks(raw_lines[i + 4]),
                ) {
                    if t1o == "सर्प्" && t1n.is_none()
                        && t2o == "अ᳓जि" && t2n.is_none()
                        && t3o == "द्वि" && t3n.as_deref() == Some("द्वि᳓")
                        && t4o == "ष्णु" && t4n.as_deref() == Some("ष्णु᳓")
                        && t5o == "वा᳓हनः" && t5n.is_none()
                    {
                        out_lines.push(format!("{}सर्प-जि᳓त् (गतिकारकोपपदात् कृत् पा॰ ६.२.१३९)\n", pref1));
                        out_lines.push(format!("{}विष्णु-वा᳓हनः (समासस्य पा॰ ६.१.२२३){}", pref1, trail5));
                        vp_subs.push(("[[द्विष्णुवा᳓हनः|द्वि᳓ष्णु᳓वा᳓हनः]]", "द्विष्णुवा᳓हनः"));
                        changed += 1;
                        i += 5;
                        bullet_idx += 5;
                        continue;
                    }
                }
            }

            // 6a. सः᳓ + त᳓पः + तप्त्वा᳓ (- स᳓त् + - अ᳓प + - स्तप् + - त्वा᳓ → **त्वा**)
            if i + 3 < raw_lines.len() {
                if let (
                    Some((pref1, t1o, t1n, _)),
                    Some((_, t2o, t2n, _)),
                    Some((_, t3o, t3n, _)),
                    Some((_, t4o, t4n, trail4)),
                ) = (
                    cap_toks(raw_lines[i]),
                    cap_toks(raw_lines[i + 1]),
                    cap_toks(raw_lines[i + 2]),
                    cap_toks(raw_lines[i + 3]),
                ) {
                    if t1o == "स᳓त्" && t1n.is_none()
                        && t2o == "अ᳓प" && t2n.is_none()
                        && t3o == "स्तप्" && t3n.is_none()
                        && t4o == "त्वा᳓" && t4n.as_deref() == Some("त्वा")
                    {
                        out_lines.push(format!("{}सः᳓ (*TS*-766, *RV*-1037, *TB*-504, *TK*-78, *AV*-690, *VS-M*-123, *VS-K*-92, *KS*-161, *MS*-740)\n", pref1));
                        out_lines.push(format!("{}त᳓पः (*TS*-18/46, *RV*-4/21, *TB*-22/43, *TK*-21/30, *AV*-36/88, *SB-M*-64/97, *SB-K*-56/89, *VS-M*-6/20, *VS-K*-5/22, *KS*-4/8, *MS*-18/37)\n", pref1));
                        out_lines.push(format!("{}तप्त्वा᳓ (क्त्वा, प्रत्ययस्वरः पा॰ ३.१.३, *TS*-1, *TB*-3, *TK*-5, *SB-M*-2, *SB-K*-2){}", pref1, trail4));
                        vp_subs.push(("[[स्तप्त्वा᳓|स्तप्त्वा]]", "स्तप्त्वा᳓"));
                        vp_subs.push(("[[त्वा᳓|त्वा]]", "त्वा᳓"));
                        changed += 1;
                        i += 4;
                        bullet_idx += 4;
                        continue;
                    }
                }
            }

            // 6b. शु᳓द्धः + तपो-म᳓यम् (- शु᳓द्ध + - स्तप् + - ओम् → **ओ᳓म्** + - अ᳓य᳓म्/अयम् → **अय᳓म्**)
            if i + 3 < raw_lines.len() {
                if let (
                    Some((pref1, t1o, t1n, _)),
                    Some((_, t2o, t2n, _)),
                    Some((_, t3o, t3n, _)),
                    Some((_, t4o, t4n, trail4)),
                ) = (
                    cap_toks(raw_lines[i]),
                    cap_toks(raw_lines[i + 1]),
                    cap_toks(raw_lines[i + 2]),
                    cap_toks(raw_lines[i + 3]),
                ) {
                    if t1o == "शु᳓द्ध" && t1n.is_none()
                        && t2o == "स्तप्" && t2n.is_none()
                        && t3o == "ओम्" && t3n.as_deref() == Some("ओ᳓म्")
                        && matches!(t4o.as_str(), "अ᳓य᳓म्" | "अयम्") && t4n.as_deref() == Some("अय᳓म्")
                    {
                        out_lines.push(format!("{}शु᳓द्धः (*SB-M*-1, *SB-K*-1)\n", pref1));
                        out_lines.push(format!("{}तपो-म᳓यम् (मयट्, प्रत्ययस्वरः पा॰ ३.१.३){}", pref1, trail4));
                        changed += 1;
                        i += 4;
                        bullet_idx += 4;
                        continue;
                    }
                }
            }

            if raw_lines[i].trim_start().starts_with("- ") {
                bullet_idx += 1;
            }
            out_lines.push(raw_lines[i].to_string());
            i += 1;
        }

        if changed == 0 {
            return (cluster.to_string(), 0);
        }
        let new_body = out_lines.concat();
        let mut out = format!("{}{}{}", &cluster[..*body_s], new_body, &cluster[*body_e..]);
        if !vp_subs.is_empty() {
            if let Some(vp_cap) = re_vp_block().captures(&out.clone()) {
                let vp_s = vp_cap.get(2).unwrap().start();
                let vp_e = vp_cap.get(2).unwrap().end();
                let mut vp_body = out[vp_s..vp_e].to_string();
                for (pat, rep) in &vp_subs {
                    if vp_body.contains(pat) {
                        vp_body = vp_body.replace(pat, rep);
                    }
                }
                out.replace_range(vp_s..vp_e, &vp_body);
            }
        }
        out = sync_cluster_headers(&out);
        (out, changed)
    }, skip_js_includes)
}

/// Repair Vaikhānasa `मूलम् - १९४५` stray-space dative-plural splits `<X> भ्यस्स्वाहा`
/// where `पद-पाठः` split off `- भ्यस् (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)` before `- स्वा᳓हा` / `- स्वा᳓`.
pub fn repair_bhyas_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    let re_vp_bhyas_svaha = Regex::new(r"([^\s\[\]|]+)\s+भ्यस्स्वा\u{1CD3}हा").unwrap();
    let re_vp_sug_bhyas_svaha = Regex::new(r"\[\[([^\[\]|]+)\|([^\[\]|]+)\]\]\s+भ्यस्स्वा\u{1CD3}हा").unwrap();

    transform_mantra_clusters(markdown_text, |cluster| {
        if !cluster.contains("- भ्यस् ") {
            return (cluster.to_string(), 0);
        }
        let blocks = find_padapatha_leaf_blocks(cluster);
        if blocks.len() != 1 { return (cluster.to_string(), 0); }
        let (_pp_sum, body_s, body_e, _fs, _fe) = &blocks[0];
        let body = &cluster[*body_s..*body_e];

        let raw_lines: Vec<&str> = body.split_inclusive('\n').collect();
        let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len());
        let mut changed: i32 = 0;
        let mut i = 0usize;
        while i < raw_lines.len() {
            if !out_lines.is_empty() {
                if let Some(c1) = re_full_bullet().captures(raw_lines[i]) {
                    let t1_old = c1.get(2).unwrap().as_str();
                    let t1_new = c1.get(3).map(|m| m.as_str());
                    if t1_old == "भ्यस्" && t1_new.is_none() {
                        let prev_line = out_lines.last().unwrap().clone();
                        if let Some(pc) = re_full_bullet().captures(&prev_line) {
                            let p_pref = pc.get(1).unwrap().as_str();
                            let p_old = pc.get(2).unwrap().as_str();
                            let p_new = pc.get(3).map(|m| m.as_str());
                            let p_prov = pc.get(4).unwrap().as_str();
                            let p_trail = pc.get(5).unwrap().as_str();
                            let p_old_base = p_old.strip_suffix("ः᳓")
                                .map(|s| format!("{}᳓", s))
                                .or_else(|| p_old.strip_suffix('ः').map(|s| s.to_string()))
                                .unwrap_or_else(|| p_old.to_string());
                            let clean_prov = {
                                let cleaned = strip_stale_counts_keep_rules(p_prov);
                                if cleaned == "द्वितीयान्तम्, प्रातिपदिक-स्वरः" {
                                    "चतुर्थ्यन्तम्, प्रातिपदिक-स्वरः".to_string()
                                } else {
                                    cleaned
                                }
                            };
                            let updated = if let Some(pn) = p_new {
                                let pn_base = pn.strip_suffix("ः᳓")
                                    .map(|s| format!("{}᳓", s))
                                    .or_else(|| pn.strip_suffix('ः').map(|s| s.to_string()))
                                    .unwrap_or_else(|| pn.to_string());
                                format!("{}{}भ्यः → **{}भ्यः** ({}){}", p_pref, p_old_base, pn_base, clean_prov, p_trail)
                            } else {
                                format!("{}{}भ्यः ({}){}", p_pref, p_old_base, clean_prov, p_trail)
                            };
                            *out_lines.last_mut().unwrap() = updated;
                            changed += 1;
                            i += 1;
                            continue;
                        }
                    }
                }
            }
            out_lines.push(raw_lines[i].to_string());
            i += 1;
        }
        if changed == 0 {
            return (cluster.to_string(), 0);
        }
        let new_body = out_lines.concat();
        let mut out = format!("{}{}{}", &cluster[..*body_s], new_body, &cluster[*body_e..]);
        if let Some(vp_cap) = re_vp_block().captures(&out.clone()) {
            let vp_s = vp_cap.get(2).unwrap().start();
            let vp_e = vp_cap.get(2).unwrap().end();
            let mut vp_body = out[vp_s..vp_e].to_string();
            vp_body = re_vp_sug_bhyas_svaha.replace_all(&vp_body, "[[${1}भ्यः|${2}भ्यः]] स्वा᳓हा").to_string();
            vp_body = re_vp_bhyas_svaha.replace_all(&vp_body, "${1}भ्यः स्वा᳓हा").to_string();
            out.replace_range(vp_s..vp_e, &vp_body);
        }
        out = sync_cluster_headers(&out);
        (out, changed)
    }, skip_js_includes)
}

/// Remove stale vocative `पा॰ ८.१.१९` provenance from accusative `-म्` bullets immediately
/// preceding `- आ᳓` / `- आ → **आ᳓**` + `- वाहयामि`.
pub fn repair_accusative_8119_before_avahayami(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    transform_mantra_clusters(markdown_text, |cluster| {
        if !cluster.contains("८.१.१९") || !cluster.contains("वाहयामि") {
            return (cluster.to_string(), 0);
        }
        let blocks = find_padapatha_leaf_blocks(cluster);
        if blocks.len() != 1 { return (cluster.to_string(), 0); }
        let (_pp_sum, body_s, body_e, _fs, _fe) = &blocks[0];
        let body = &cluster[*body_s..*body_e];

        let raw_lines: Vec<&str> = body.split_inclusive('\n').collect();
        let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len());
        let mut changed: i32 = 0;
        let mut i = 0usize;
        while i < raw_lines.len() {
            if i + 2 < raw_lines.len() {
                if let (Some(c1), Some(c2), Some(c3)) = (
                    re_full_bullet().captures(raw_lines[i]),
                    re_full_bullet().captures(raw_lines[i + 1]),
                    re_full_bullet().captures(raw_lines[i + 2]),
                ) {
                    let t1_old = c1.get(2).unwrap().as_str();
                    let t1_new = c1.get(3).map(|m| m.as_str());
                    let p1 = c1.get(4).unwrap().as_str();
                    let t2_old = c2.get(2).unwrap().as_str();
                    let t3_old = c3.get(2).unwrap().as_str();
                    let t3_new = c3.get(3).map(|m| m.as_str());
                    let is_aa = matches!(t2_old, "आ᳓" | "आ");
                    let is_vah = strip_us(t3_new.unwrap_or(t3_old)) == "वाहयामि";
                    if t1_new.is_none()
                        && strip_us(t1_old).ends_with("म्")
                        && p1.contains("८.१.१९")
                        && is_aa
                        && is_vah
                    {
                        let pref = c1.get(1).unwrap().as_str();
                        let trail = c1.get(5).unwrap().as_str();
                        let clean_prov = strip_stale_counts_keep_rules(p1);
                        out_lines.push(format!("{}{} ({}){}", pref, t1_old, clean_prov, trail));
                        changed += 1;
                        i += 1;
                        continue;
                    }
                }
            }
            out_lines.push(raw_lines[i].to_string());
            i += 1;
        }
        if changed == 0 {
            return (cluster.to_string(), 0);
        }
        let new_body = out_lines.concat();
        let out = format!("{}{}{}", &cluster[..*body_s], new_body, &cluster[*body_e..]);
        (out, changed)
    }, skip_js_includes)
}


pub fn is_unambiguous_vidyut_tinanta(bare: &str) -> bool {
    kosha::is_unambiguous_vidyut_tinanta(bare)
}

const MAJOR_RECOVERY_CORPORA: &[&str] = &[
    "TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K",
];
const ALL_RECOVERY_CORPORA: &[&str] = &[
    "TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS",
];

fn shakha_to_corpus_tag(sh: &str) -> Option<&'static str> {
    match sh {
        "काठकम्" => Some("KS"),
        "मैत्रायणीयम्" => Some("MS"),
        "तैत्तिरीय-ब्राह्मणम्" => Some("TB"),
        "तैत्तिरीय-काठकम्" => Some("TK"),
        "तैत्तिरीयम्" | "तैत्तिरीय-संहिता" => Some("TS"),
        "माध्यन्दिन-ब्राह्मणम्" => Some("SB-M"),
        "काण्व-ब्राह्मणम्" => Some("SB-K"),
        "माध्यन्दिनम्" => Some("VS-M"),
        "काण्वम्" => Some("VS-K"),
        "शौनकम्" => Some("AV"),
        "शाकलम्" => Some("RV"),
        "पैप्पलादम्" | "एकाग्निकाण्डम्" | "तैत्तिरीयारण्यकम्" => Some(""),
        _ => None,
    }
}

fn resolve_block_corpus_tag(header: &str, fallback_corpus_tag: &str) -> String {
    let (sh_opt, _, _) = parse_padapatha_header(header);
    match sh_opt.as_deref().and_then(shakha_to_corpus_tag) {
        Some(tag) => tag.to_string(),
        None => fallback_corpus_tag.to_string(),
    }
}

fn format_recovery_corpus_counts(
    counter: Option<&VedicCorpusCounter>,
    per_corpus_entry: &HashMap<String, i64>,
    word: &str,
    exclude_corpus: &str,
    rule_hint: &str,
) -> String {
    if let (Some(vc), false) = (counter, word.is_empty()) {
        let allow_stem = is_declinable_nominal(word, rule_hint);
        let mut parts = Vec::new();
        for &c in ALL_RECOVERY_CORPORA {
            if c == exclude_corpus {
                continue;
            }
            let (m_c, n_c) = vc.count_with_stem(word, c, allow_stem);
            if let Some(fmt) = format_corpus_count(c, m_c, Some(n_c)) {
                parts.push(fmt);
            }
        }
        if !parts.is_empty() {
            return parts.join(", ");
        }
    }
    let parts_ex: Vec<String> = ALL_RECOVERY_CORPORA
        .iter()
        .copied()
        .filter(|&c| c != exclude_corpus)
        .filter_map(|c| {
            let cnt = per_corpus_entry.get(c).copied().unwrap_or(0);
            if cnt > 0 {
                Some(format!("*{c}*-{cnt}"))
            } else {
                None
            }
        })
        .take(6)
        .collect();
    parts_ex.join(", ")
}

fn repair_unlicensed_and_voc_chunk(
    chunk: &str,
    path: &str,
    extra_finite_verbs: &HashSet<String>,
    extra_vocatives: &HashSet<String>,
    use_vidyut: bool,
    fix_non_initial_vocatives: bool,
) -> (String, HashMap<String, usize>) {
    let mut stats: HashMap<String, usize> = HashMap::new();
    if !chunk.contains("पद-पाठः (यान्त्रिकः") {
        return (chunk.to_string(), stats);
    }
    let leaves = md_curation::content_processor::details::common::parse_details(
        chunk, None, false, true, true, true,
    )
    .unwrap_or_default();
    let mut pp_lines: Vec<String> = Vec::new();
    for blk in leaves {
        if blk.title.starts_with("पद-पाठः (यान्त्रिकः") {
            let has_inh = get_inherited_padapatha_source(&blk.body_raw).is_some();
            for ln in blk.body_raw.lines() {
                let s_ln = ln.trim();
                if !s_ln.starts_with("- ") {
                    continue;
                }
                if has_inh && !s_ln.contains('(') {
                    continue;
                }
                pp_lines.push(s_ln.to_string());
            }
        }
    }
    if pp_lines.is_empty() {
        return (chunk.to_string(), stats);
    }

    let mut need_voc_audit = false;
    if fix_non_initial_vocatives {
        for ln in &pp_lines {
            if let Some(caps) = re_bullet().captures(ln) {
                let tok = caps.get(2).unwrap().as_str();
                if has_us_accents(tok)
                    && auditor::pure_voc_sg_set().contains(auditor::strip_marks_for_probe(tok).as_str())
                {
                    need_voc_audit = true;
                    break;
                }
            }
        }
    }

    let mut unlic_lines: HashSet<String> = HashSet::new();
    let mut voc_lines: HashSet<String> = HashSet::new();
    if !need_voc_audit {
        for ln in validator::find_unlicensed_unaccented_padas(&pp_lines, false) {
            unlic_lines.insert(ln);
        }
    } else {
        let (findings, _) = auditor::audit_padapatha_markdown_with_options(
            chunk,
            path,
            None,
            true,
            false,
            None,
            None,
            None,
        );
        for f in findings {
            if f.category == "validator_issue" && f.detail.starts_with("unlicensed_anudatta:") {
                unlic_lines.insert(f.line.trim().to_string());
            } else if f.category == "non_initial_accented_vocative" {
                voc_lines.insert(f.line.trim().to_string());
            }
        }
    }
    if unlic_lines.is_empty() && voc_lines.is_empty() {
        return (chunk.to_string(), stats);
    }

    let mut out_lines: Vec<String> = Vec::new();
    for ln in chunk.split_inclusive('\n') {
        let s = ln.trim();
        if unlic_lines.contains(s) {
            if let Some(caps) = re_bullet().captures(ln) {
                let pref = caps.get(1).unwrap().as_str();
                let tok = caps.get(2).unwrap().as_str();
                let prov = caps.get(3).unwrap().as_str();
                let trail = caps.get(4).unwrap().as_str();
                let bare = bare_devanagari(tok);
                if !has_us_accents(tok) {
                    let clean_prov = re_mula_rubber().replace_all(prov, "");
                    let clean_prov = clean_prov.trim().trim_matches(|c| c == ' ' || c == ',');
                    let tail_prov = if clean_prov.is_empty() {
                        String::new()
                    } else {
                        format!(", {clean_prov}")
                    };
                    if safe_enclitic_8118().contains(bare.as_str()) && !tok.contains('-') {
                        *stats.entry("unlic_enclitic_tagged".to_string()).or_insert(0) += 1;
                        out_lines.push(format!("{pref}{tok} (अनुदात्तम्, पा॰ ८.१.१८{tail_prov}){trail}"));
                        continue;
                    }
                    if safe_anvadesha_2432().contains(bare.as_str()) && !tok.contains('-') {
                        *stats.entry("unlic_anvadesha_tagged".to_string()).or_insert(0) += 1;
                        out_lines.push(format!("{pref}{tok} (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२{tail_prov}){trail}"));
                        continue;
                    }
                    if safe_unlic_vocatives().contains(tok)
                        || safe_unlic_vocatives().contains(bare.as_str())
                        || extra_vocatives.contains(tok)
                        || extra_vocatives.contains(&bare)
                    {
                        *stats.entry("unlic_voc_tagged".to_string()).or_insert(0) += 1;
                        out_lines.push(format!("{pref}{tok} (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९{tail_prov}){trail}"));
                        continue;
                    }
                    if !tok.contains('-')
                        && (vedic_unlicensed_finite_verbs().contains(bare.as_str())
                            || extra_finite_verbs.contains(&bare)
                            || (use_vidyut && is_unambiguous_vidyut_tinanta(&bare)))
                    {
                        let test_line = vec![format!("- {tok} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८{tail_prov})")];
                        if validator::find_unsplit_upasarga_tinantas(&test_line, false, Some(&is_unambiguous_vidyut_tinanta)).is_empty()
                            && validator::find_tinanta_sutra_on_non_tinanta(&test_line, Some(&kosha::nominal_tin_homograph_check)).is_empty()
                        {
                            let lot_tag = if bare.ends_with("ताम्") { "लोट्, " } else { "" };
                            *stats.entry("unlic_verb_tagged".to_string()).or_insert(0) += 1;
                            out_lines.push(format!("{pref}{tok} (तिङन्तम् अनुदात्तम्, {lot_tag}पा॰ ८.१.२८{tail_prov}){trail}"));
                            continue;
                        }
                    }
                }
            }
        }
        if voc_lines.contains(s) {
            if let Some(caps) = re_bullet().captures(ln) {
                let pref = caps.get(1).unwrap().as_str();
                let tok = caps.get(2).unwrap().as_str();
                let prov = caps.get(3).unwrap().as_str();
                let trail = caps.get(4).unwrap().as_str();
                if !["पादादि", "६.१.१९८", "८.१.७२"].iter().any(|t| prov.contains(t))
                    && !re_commentator_cite().is_match(prov)
                {
                    let bare_tok = strip_us(tok);
                    *stats.entry("voc_deacc_8119".to_string()).or_insert(0) += 1;
                    out_lines.push(format!("{pref}{bare_tok} (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, {prov}){trail}"));
                    continue;
                }
            }
        }
        out_lines.push(ln.to_string());
    }
    (out_lines.concat(), stats)
}

pub fn repair_unlicensed_anudatta_bullets(
    markdown_text: &str,
    path: &str,
    extra_finite_verbs: &HashSet<String>,
    extra_vocatives: &HashSet<String>,
    use_vidyut: bool,
    skip_js_includes: bool,
) -> (String, HashMap<String, usize>) {
    let mut totals: HashMap<String, usize> = HashMap::new();
    let mut run = |seg: &str| -> String {
        let (res, st) = repair_unlicensed_and_voc_chunk(
            seg, path, extra_finite_verbs, extra_vocatives, use_vidyut, false,
        );
        for (k, v) in st {
            *totals.entry(k).or_insert(0) += v;
        }
        res
    };
    let out = if skip_js_includes {
        transform_outside_includes(markdown_text, run)
    } else {
        run(markdown_text)
    };
    (out, totals)
}

pub fn repair_non_initial_accented_vocatives(
    markdown_text: &str,
    path: &str,
    skip_js_includes: bool,
) -> (String, usize) {
    let mut total = 0usize;
    let empty = HashSet::new();
    let mut run = |seg: &str| -> String {
        let (res, st) = repair_unlicensed_and_voc_chunk(seg, path, &empty, &empty, false, true);
        total += st.get("voc_deacc_8119").copied().unwrap_or(0);
        res
    };
    let out = if skip_js_includes {
        transform_outside_includes(markdown_text, run)
    } else {
        run(markdown_text)
    };
    (out, total)
}

pub fn repair_padapatha_markdown(
    markdown_text: &str,
    path: &str,
    extra_finite_verbs: &HashSet<String>,
    extra_vocatives: &HashSet<String>,
    use_vidyut: bool,
    fix_non_initial_vocatives: bool,
    fix_sandhi_leaks: bool,
    sync_headers: bool,
    skip_js_includes: bool,
) -> (String, HashMap<String, usize>) {
    let mut totals: HashMap<String, usize> = HashMap::new();
    let (mut txt, n_hyph) = crate::sanskrit::accent::reconciler::hyphenate_dual_accent_bullets(
        markdown_text,
        skip_js_includes,
    );
    if n_hyph > 0 {
        *totals.entry("dual_accent_hyphenated".to_string()).or_insert(0) += n_hyph;
    }
    if fix_sandhi_leaks {
        let (t2, n_sl) = repair_sandhi_leaks(&txt, skip_js_includes);
        txt = t2;
        if n_sl > 0 {
            *totals.entry("sandhi_leaks_repaired".to_string()).or_insert(0) += n_sl as usize;
        }
    }
    let (t3, n_asya) = repair_asya_tinanta_misapplied(&txt, skip_js_includes);
    txt = t3;
    if n_asya > 0 {
        *totals.entry("anvadesha_2432_repaired".to_string()).or_insert(0) += n_asya as usize;
    }
    let mut run_unlic = |seg: &str| -> String {
        let (res, st) = repair_unlicensed_and_voc_chunk(
            seg,
            path,
            extra_finite_verbs,
            extra_vocatives,
            use_vidyut,
            fix_non_initial_vocatives,
        );
        for (k, v) in st {
            *totals.entry(k).or_insert(0) += v;
        }
        res
    };
    txt = if skip_js_includes {
        transform_outside_includes(&txt, run_unlic)
    } else {
        run_unlic(&txt)
    };
    if sync_headers {
        let (t4, hdr_logs) = sync_padapatha_and_vp_summary_counts(&txt, skip_js_includes, false);
        txt = t4;
        if !hdr_logs.is_empty() {
            *totals.entry("headers_synced".to_string()).or_insert(0) += hdr_logs.len();
        }
    }
    (txt, totals)
}

fn strip_colophons_chunk(seg: &str) -> (String, HashMap<String, usize>) {
    let mut stats: HashMap<String, usize> = HashMap::new();
    if !seg.contains("पद-पाठः (यान्त्रिकः") {
        return (seg.to_string(), stats);
    }
    let all_leaves = md_curation::content_processor::details::common::parse_details(
        seg, None, false, true, true, true,
    )
    .unwrap_or_default();
    let cmap = md_curation::charmap::CharMap::new(seg);
    let pp_matches: Vec<_> = all_leaves
        .iter()
        .filter(|m| m.title.starts_with("पद-पाठः (यान्त्रिकः"))
        .collect();
    if pp_matches.is_empty() {
        return (seg.to_string(), stats);
    }
    let mula_matches: Vec<_> = all_leaves.iter().filter(|m| m.title.starts_with("मूलम्")).collect();
    let vp_matches: Vec<_> = all_leaves
        .iter()
        .filter(|m| m.title.contains("विश्वास-प्रस्तुतिः"))
        .collect();
    let re_ys = Regex::new(r"\s*\(यन्त्र-स्वरः\)").unwrap();
    let re_rk = FRegex::new(r"\s*-\s*ऋक्(?=$|\s)").unwrap();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    for pm in pp_matches {
        let pm_start = cmap.byte_index(pm.start);
        let pm_end = cmap.byte_index(pm.end);
        let mm = mula_matches.iter().rev().find(|cand| {
            let ce = cmap.byte_index(cand.end);
            ce <= pm_start && pm_start - ce < 1500
        });
        let Some(mm) = mm else {
            continue;
        };
        let mula_plain = sanscript::accent::strip_accents(&mm.body).trim().to_string();
        if mula_plain.is_empty()
            || mula_plain.chars().count() > 260
            || !re_colophon_kw().is_match(&mula_plain)
        {
            continue;
        }
        let first_line = mula_plain.lines().next().unwrap_or("").trim();
        if !re_colophon_lead().is_match(first_line) {
            continue;
        }
        let mut pp_start = pm_start;
        let bytes = seg.as_bytes();
        while pp_start > 0 && matches!(bytes[pp_start - 1], b' ' | b'\t' | b'\n') {
            pp_start -= 1;
        }
        if pp_start > 0 {
            pp_start += 1;
        }
        edits.push((pp_start, pm_end, String::new()));
        *stats.entry("colophons_stripped".to_string()).or_insert(0) += 1;

        let mm_start = cmap.byte_index(mm.start);
        let vm = vp_matches.iter().rev().find(|cand| {
            let ce = cmap.byte_index(cand.end);
            ce <= mm_start && mm_start - ce < 3500
        });
        if let Some(vm) = vm {
            if vm.title_raw.contains("यन्त्र-स्वरः") || has_us_accents(&vm.body_raw) {
                let s1 = re_ys.replace_all(&vm.title, "");
                let new_vp_sum = re_rk.replace_all(&s1, "").trim().to_string();
                let open_attr = if vm.attrs.to_lowercase().split_whitespace().any(|t| t == "open") {
                    " open"
                } else {
                    ""
                };
                let new_vp = format!(
                    "<details{open_attr}><summary>{new_vp_sum}</summary>\n\n{mula_plain}\n</details>"
                );
                edits.push((cmap.byte_index(vm.start), cmap.byte_index(vm.end), new_vp));
                *stats.entry("colophon_vps_cleaned".to_string()).or_insert(0) += 1;
            }
        }
    }
    if edits.is_empty() {
        return (seg.to_string(), stats);
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out = seg.to_string();
    for (a, b, repl) in edits {
        out.replace_range(a..b, &repl);
    }
    (out, stats)
}

pub fn strip_scribal_colophons(
    markdown_text: &str,
    skip_js_includes: bool,
) -> (String, HashMap<String, usize>) {
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") {
        return (markdown_text.to_string(), HashMap::new());
    }
    let mut totals: HashMap<String, usize> = HashMap::new();
    let mut run = |seg: &str| -> String {
        let (res, st) = strip_colophons_chunk(seg);
        for (k, v) in st {
            *totals.entry(k).or_insert(0) += v;
        }
        res
    };
    let out = if skip_js_includes {
        transform_outside_includes(markdown_text, run)
    } else {
        run(markdown_text)
    };
    (out, totals)
}

fn repair_spurious_visarga_chunk(
    chunk: &str,
    counter: &VedicCorpusCounter,
    exclude_corpus: &str,
) -> (String, usize) {
    if !chunk.contains("पद-पाठः (यान्त्रिकः")
        || (!chunk.contains("मूल-पाठः") && !chunk.contains("अनाम्नातम्"))
    {
        return (chunk.to_string(), 0);
    }
    let all_leaves = md_curation::content_processor::details::common::parse_details(
        chunk, None, false, true, true, true,
    )
    .unwrap_or_default();
    let cmap = md_curation::charmap::CharMap::new(chunk);
    let mulas: Vec<(usize, usize, &str)> = all_leaves
        .iter()
        .filter(|m| m.title.starts_with("मूलम्"))
        .map(|m| (cmap.byte_index(m.start), cmap.byte_index(m.end), m.body_raw.as_str()))
        .collect();
    let pps: Vec<_> = all_leaves
        .iter()
        .filter(|m| m.title.starts_with("पद-पाठः (यान्त्रिकः"))
        .collect();
    if pps.is_empty() {
        return (chunk.to_string(), 0);
    }
    let mut changed = 0usize;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for pm in pps {
        if !pm.body_raw.contains("मूल-पाठः") && !pm.body_raw.contains("अनाम्नातम्") {
            continue;
        }
        let pm_start = cmap.byte_index(pm.start);
        let eff_exclude = resolve_block_corpus_tag(&pm.title, exclude_corpus);
        let mbody = mulas
            .iter()
            .rev()
            .find(|&&(_, me, _)| me <= pm_start && pm_start - me < 2500)
            .map(|&(_, _, mb)| mb)
            .unwrap_or("");
        let mula_plain = strip_us(mbody);
        let mut new_lines = Vec::new();
        let mut blk_changed = false;
        for ln in pm.body_raw.split_inclusive('\n') {
            if let Some(caps) = re_full_bullet().captures(ln) {
                let pref = caps.get(1).unwrap().as_str();
                let tok = caps.get(2).unwrap().as_str();
                let ar = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                let prov = caps.get(4).unwrap().as_str();
                let trail = caps.get(5).unwrap().as_str();
                if ar.is_empty()
                    && tok.ends_with('ः')
                    && has_us_accents(tok)
                    && (prov.contains("मूल-पाठः") || prov.contains("अनाम्नातम्"))
                    && !mula_plain.contains(&strip_us(tok).replace('-', ""))
                {
                    let orig_hits: i64 = ALL_RECOVERY_CORPORA
                        .iter()
                        .filter(|&&c| c != eff_exclude)
                        .map(|&c| counter.count(tok, c))
                        .sum();
                    if orig_hits == 0 {
                        let cand = tok.strip_suffix('ः').unwrap_or(tok);
                        let major_hits: i64 = MAJOR_RECOVERY_CORPORA
                            .iter()
                            .filter(|&&c| c != eff_exclude)
                            .map(|&c| counter.count(cand, c))
                            .sum();
                        if major_hits >= 2 {
                            let parts: Vec<String> = ALL_RECOVERY_CORPORA
                                .iter()
                                .filter(|&&c| c != eff_exclude)
                                .filter_map(|&c| {
                                    let cnt = counter.count(cand, c);
                                    if cnt > 0 { Some(format!("*{c}*-{cnt}")) } else { None }
                                })
                                .take(6)
                                .collect();
                            if !parts.is_empty() {
                                new_lines.push(format!("{pref}{cand} ({}){trail}", parts.join(", ")));
                                changed += 1;
                                blk_changed = true;
                                continue;
                            }
                        }
                    }
                }
            }
            new_lines.push(ln.to_string());
        }
        if blk_changed {
            edits.push((
                cmap.byte_index(pm.body_start),
                cmap.byte_index(pm.close_start),
                new_lines.concat(),
            ));
        }
    }
    if edits.is_empty() {
        return (chunk.to_string(), 0);
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out = chunk.to_string();
    for (a, b, repl) in edits {
        out.replace_range(a..b, &repl);
    }
    (out, changed)
}

pub fn repair_spurious_trailing_visarga(
    markdown_text: &str,
    counter: &VedicCorpusCounter,
    exclude_corpus: &str,
    skip_js_includes: bool,
) -> (String, usize) {
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") {
        return (markdown_text.to_string(), 0);
    }
    let mut total = 0usize;
    let mut run = |seg: &str| -> String {
        let (res, c) = repair_spurious_visarga_chunk(seg, counter, exclude_corpus);
        total += c;
        res
    };
    let out = if skip_js_includes {
        transform_outside_includes(markdown_text, run)
    } else {
        run(markdown_text)
    };
    (out, total)
}

const UNAMBIGUOUS_GUESS_RULES: &[&str] = &[
    "तव्यत्",
    "अनीयर्",
    "लिति पा॰ ६.१.१९३",
    "क्त्वा",
    "इमनिच्",
    "ईयसुन्",
    "गतिरनन्तरः पा॰ ६.२.४९",
    "पत्यावैश्वर्ये पा॰ ६.२.१८",
    "तृच् प्रत्ययस्वरः पा॰ ३.१.३",
    "उदात्तयणो हल्पूर्वात् पा॰ ६.१.१७४",
    "शतुरनुमो नद्यजादी पा॰ ६.१.१७३",
    "यक् पा॰ ३.१.६७",
    "अभ्यस्तानामादिः पा॰ ६.१.१८९",
    "एनप् पा॰ ५.३.३५",
    "अव्ययीभावश्च पा॰ ६.२.२",
    "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२",
    "त्व, प्रत्ययस्वरः पा॰ ३.१.३",
    "क्तः प्रत्ययस्वरः पा॰ ३.१.३",
];

const DIVADI_ACTIVE_YAMA_STEMS: &[&str] = &[
    "दीप्य", "विद्य", "बुध्य", "युध्य", "मन्य", "पद्य", "जाय", "क्रुध्य", "शुध्य", "तप्य",
    "नश्य", "पश्य", "हृष्य", "तुष्य", "शाम्य", "श्राम्य", "भ्राम्य", "मद्य", "पुष्य", "तृप्य",
    "क्षुध्य", "मुह्य", "स्निह्य", "नृत्य", "व्यध्य", "सिध्य", "ऋध्य", "राध्य",
];

const II_FEM_KSAIPRA_STEMS: &[&str] = &[
    "कुमारी", "गायत्री", "मण्डूकी", "बृहती", "पृथिवी", "देवी", "नदी", "पत्नी", "मही", "वाजी",
    "अश्विनी", "सरस्वती", "रोहिणी", "वरुणी", "इन्द्राणी", "अग्नायी", "शची",
];

const UPASARGA_PREFIXES_HYPH: &[&str] = &[
    "प्र-", "परा-", "अप-", "सम्-", "सं-", "अनु-", "अव-", "निस्-", "निर्-", "निः-",
    "वि-", "आ-", "नि-", "अधि-", "अपि-", "अति-", "उत्-", "उद्-", "अभि-", "प्रति-", "परि-", "उप-",
    "पुनर्-",
];
const UPASARGA_PREFIXES_PLAIN: &[&str] = &[
    "प्र", "परा", "अप", "सम्", "सं", "अनु", "अव", "निस्", "निर्", "निः",
    "वि", "आ", "नि", "अधि", "अपि", "अति", "उत्", "उद्", "अभि", "प्रति", "परि", "उप", "पुनर्",
];
const KNOWN_LYAP_HYPH_TAILS: &[&str] = &[
    "-इत्य", "-द्रुत्य", "-मृश्य", "-क्रम्य", "-क्राम्य", "-वृत्य", "-आप्य", "-कृत्य", "-हृत्य",
    "-धाय", "-दाय", "-स्थाय", "-नीय", "-भूय", "-गत्य", "-गम्य", "-श्रुत्य", "-च्युत्य",
    "-प्लुत्य", "-अच्य", "-कष्य", "-अकूय", "-उह्य", "-उष्य", "-उद्य", "-इष्य", "-श्रित्य",
    "-रुह्य", "-सिच्य", "-मज्ज्य", "-सृज्य", "-भृश्य", "-भृज्य", "-क्षिप्य", "-लिप्य",
    "-आदाय", "-अवसाय",
];
const KNOWN_LYAP_PLAIN_TAILS: &[&str] = &[
    "इत्य", "द्रुत्य", "मृश्य", "क्रम्य", "क्राम्य", "वृत्य", "आप्य", "कृत्य", "हृत्य",
    "धाय", "दाय", "स्थाय", "नीय", "भूय", "गत्य", "गम्य", "श्रुत्य", "च्युत्य",
    "प्लुत्य", "अच्य", "कष्य", "अकूय", "उह्य", "उष्य", "उद्य", "इष्य", "श्रित्य",
    "रुह्य", "सिच्य", "मज्ज्य", "सृज्य", "भृश्य", "भृज्य", "क्षिप्य", "लिप्य",
    "आदाय", "अवसाय",
];
const NINI_KRT_TAILS: &[&str] = &[
    "यायी", "यायिनम्", "यायिनः", "यायिना", "यायिने", "यायिनी",
    "वादी", "वादिनम्", "वादिनः", "वादिना", "वादिने", "वादिनी",
    "चारी", "चारिणम्", "चारिणः", "चारिणा", "चारिणे", "चारिणी",
    "कारी", "कारिणम्", "कारिणः", "कारिणा", "कारिणे", "कारिणी",
    "धारी", "धारिणम्", "धारिणः", "धारिणा", "धारिणे", "धारिणी",
];
const MATUP_ENDINGS: &[&str] = &[
    "वन्तम्", "वन्तः", "वताम्", "वतः", "वते", "वता", "वति", "वतीम्", "वती", "वत्याः", "वत्या", "वत्यै", "वद्भ्यः", "वद्भिः", "वान्",
    "मन्तम्", "मन्तः", "मताम्", "मतः", "मते", "मता", "मति", "मतीम्", "मती", "मत्याः", "मत्या", "मत्यै", "मद्भ्यः", "मद्भिः", "मान्",
];
const TARAP_TAMAP_ENDINGS: &[(&str, &str)] = &[
    ("तरायाः", "तरप्"), ("तरायाम्", "तरप्"), ("तरेभ्यः", "तरप्"), ("तराणाम्", "तरप्"), ("तरेण", "तरप्"), ("तराय", "तरप्"), ("तरस्य", "तरप्"), ("तरात", "तरप्"), ("तरात्", "तरप्"),
    ("तरः", "तरप्"), ("तरम्", "तरप्"), ("तराः", "तरप्"), ("तराम्", "तरप्"), ("तरा", "तरप्"), ("तरे", "तरप्"),
    ("तमायाः", "तमप्"), ("तमायाम्", "तमप्"), ("तमेभ्यः", "तमप्"), ("तमानाम्", "तमप्"), ("तमेन", "तमप्"), ("तमाय", "तमप्"), ("तमस्य", "तमप्"), ("तमात्", "तमप्"),
    ("तमः", "तमप्"), ("तमम्", "तमप्"), ("तमाः", "तमप्"), ("तमाम्", "तमप्"), ("तमा", "तमप्"), ("तमे", "तमप्"),
];
const TWO_SYL_SUP_ENDINGS: &[&str] = &[
    "स्य", "ेन", "ेण", "ाय", "ात्", "ानि", "ाणि", "ेषु", "ेभ्यः", "ाभिः", "ाभ्यः", "ानाम्", "ाणाम्",
    "ायाः", "ायाम्", "ायै", "योः", "भ्याम्", "भ्यः", "भिः", "षु", "सु", "नाम्", "णाम्",
];
const UPASARGA_BARE_SET: &[&str] = &[
    "प्र", "परा", "अप", "सम्", "सं", "अनु", "अव", "निस्", "निर्", "निः", "दुस्", "दुर्", "दुः",
    "वि", "आ", "नि", "अधि", "अपि", "अति", "सु", "उत्", "उद्", "अभि", "प्रति", "परि", "उप",
];

fn matra_to_vowel(ch: char) -> Option<&'static str> {
    match ch {
        'ा' => Some("आ"), 'ि' => Some("इ"), 'ी' => Some("ई"), 'ु' => Some("उ"), 'ू' => Some("ऊ"),
        'ृ' => Some("ऋ"), 'ॄ' => Some("ॠ"), 'े' => Some("ए"), 'ै' => Some("ऐ"), 'ो' => Some("ओ"), 'ौ' => Some("औ"),
        _ => None,
    }
}

fn surface_ortho_variants_for_recovery(bare_hyph: &str) -> Vec<(String, String, bool)> {
    static RE_CH: OnceLock<FRegex> = OnceLock::new();
    static RE_NASAL_REPHA: OnceLock<Regex> = OnceLock::new();
    static RE_SHORT_NSI: OnceLock<Regex> = OnceLock::new();
    let re_ch = RE_CH.get_or_init(|| FRegex::new(r"(?<!च्)छ").unwrap());
    let re_nr = RE_NASAL_REPHA.get_or_init(|| Regex::new(r"([ाीू])[ंँ]र्$").unwrap());
    let re_nsi = RE_SHORT_NSI.get_or_init(|| Regex::new(r"([िु])ंषि$").unwrap());

    let mut out = vec![(bare_hyph.to_string(), String::new(), false)];
    let mut seen: HashSet<String> = [bare_hyph.to_string()].into_iter().collect();
    let bare_no_hyph = bare_hyph.replace('-', "");
    let bare_chars = bare_no_hyph.chars().count();

    let mut add = |v: String, note: &str, replace_surface: bool| {
        if !v.is_empty() && seen.insert(v.clone()) {
            out.push((v, note.to_string(), replace_surface));
        }
    };

    if bare_hyph.contains("क्लृ") {
        add(bare_hyph.replace("क्लृ", "कॢ"), "", false);
    }
    if bare_hyph.contains("कॢ") {
        add(bare_hyph.replace("कॢ", "क्लृ"), "", false);
    }
    if bare_hyph.contains('छ') && !bare_hyph.contains("च्छ") {
        add(re_ch.replace_all(bare_hyph, "च्छ").into_owned(), "", false);
    }
    if let Some(rest) = bare_hyph.strip_prefix("च्छ") {
        add(rest.to_string(), "", false);
    }
    if re_nr.is_match(bare_hyph) {
        add(
            re_nr.replace(bare_hyph, "${1}न्").into_owned(),
            "दीर्घादटि समानपादे पा॰ ८.३.९",
            true,
        );
    }
    if bare_chars >= 5 {
        if let Some(s) = bare_hyph.strip_suffix("न्न्") {
            add(s.to_string(), "ङमो ह्रस्वादचि पा॰ ८.३.३२", true);
        }
        if let Some(s) = bare_hyph.strip_suffix("म्म्") {
            add(s.to_string(), "ङमो ह्रस्वादचि पा॰ ८.३.३२", true);
        }
    }
    if bare_chars >= 4 {
        if let Some(s) = bare_hyph.strip_suffix("स्") {
            add(format!("{s}ः"), "", true);
        }
    }
    if bare_chars >= 6 {
        if let Some(s) = bare_hyph.strip_suffix("ेभ्यो") {
            let v_ebhya = format!("{s}ेभ्यः");
            add(v_ebhya.clone(), "हशि च पा॰ ६.१.११४", true);
            if v_ebhya.contains("ब्राहमण") {
                add(v_ebhya.replace("ब्राहमण", "ब्राह्मण"), "हशि च पा॰ ६.१.११४", true);
            }
        }
    }
    if bare_hyph.contains("ब्राहमण") {
        add(bare_hyph.replace("ब्राहमण", "ब्राह्मण"), "", true);
    }
    if bare_hyph.contains("दक्सिण") {
        add(bare_hyph.replace("दक्सिण", "दक्षिण"), "", true);
    }
    if let Some(caps) = re_nsi.captures(bare_hyph) {
        let long_m = if caps.get(1).unwrap().as_str() == "ि" { "ी" } else { "ू" };
        add(re_nsi.replace(bare_hyph, format!("{long_m}ंषि")).into_owned(), "", true);
    }
    if bare_hyph.contains("क्श") {
        add(bare_hyph.replace("क्श", "ख्य"), "मैत्रायणीये ख्य→क्श", false);
    }
    if bare_hyph.contains("क्श्") {
        add(bare_hyph.replace("क्श्", "ख्य्"), "मैत्रायणीये ख्य→क्श", false);
    }
    if bare_hyph.contains("ृृ") {
        add(bare_hyph.replace("ृृ", "ृ"), "", false);
    }
    if bare_hyph.contains("सं") {
        add(bare_hyph.replace("सं", "सम्"), "", false);
    }
    if bare_hyph.contains("सम्") {
        add(bare_hyph.replace("सम्", "सं"), "", false);
    }
    if bare_hyph.contains("श्श") {
        add(bare_hyph.replace("श्श", "श"), "", false);
    }
    if bare_hyph.contains("स्स") {
        add(bare_hyph.replace("स्स", "स"), "", false);
    }
    out
}

fn apply_marks_safe(word: &str, marks: &[String]) -> Option<String> {
    let bare = strip_us(word);
    let (s_list, _) = crate::sanskrit::accent::reconciler::syllables_with_marks(&bare);
    if s_list.len() != marks.len() {
        return None;
    }
    Some(fast_apply_us_marks(&bare, marks))
}

fn is_valid_recovered_bullet(ln: &str) -> bool {
    let s = vec![ln.trim().to_string()];
    validator::find_invalid_or_rubberstamp_provenance(&s).is_empty()
        && validator::find_unlicensed_unaccented_padas(&s, false).is_empty()
        && validator::find_unsplit_upasarga_tinantas(&s, false, Some(&is_unambiguous_vidyut_tinanta)).is_empty()
        && validator::find_tinanta_sutra_on_non_tinanta(&s, Some(&kosha::nominal_tin_homograph_check)).is_empty()
        && validator::find_multi_udatta_padas(&s).is_empty()
}

fn format_lex_dict_tags(srcs: &HashMap<String, i64>) -> String {
    let mut tags = Vec::new();
    if srcs.contains_key("MW_SB") {
        tags.push("*MW* ŚBr.");
    } else if srcs.contains_key("MW") {
        tags.push("*MW*");
    }
    if srcs.contains_key("Macdonell") {
        tags.push("*Macdonell*");
    }
    if srcs.contains_key("Lanman") {
        tags.push("*Lanman*");
    }
    if srcs.contains_key("Whitney") {
        tags.push("*Whitney*");
    }
    tags.join(", ")
}

struct RecoveryTables {
    major_acc: HashMap<String, HashMap<Vec<String>, i64>>,
    major_unacc: HashMap<String, i64>,
    per_corpus: HashMap<(String, Vec<String>), HashMap<String, i64>>,
    sister_acc: HashMap<String, HashMap<String, HashMap<Vec<String>, i64>>>,
}

impl RecoveryTables {
    fn from_counter(counter: Option<&VedicCorpusCounter>) -> Self {
        let mut major_acc: HashMap<String, HashMap<Vec<String>, i64>> = HashMap::new();
        let mut major_unacc: HashMap<String, i64> = HashMap::new();
        let mut per_corpus: HashMap<(String, Vec<String>), HashMap<String, i64>> = HashMap::new();
        let mut sister_acc: HashMap<String, HashMap<String, HashMap<Vec<String>, i64>>> = HashMap::new();
        sister_acc.insert("MS".to_string(), HashMap::new());
        sister_acc.insert("KS".to_string(), HashMap::new());

        if let Some(vc) = counter {
            for &c in ALL_RECOVERY_CORPORA {
                if let Some(tbl) = vc.exact_counts.get(c) {
                    for ((k, mks), &cnt) in tbl {
                        if cnt <= 0 {
                            continue;
                        }
                        per_corpus
                            .entry((k.clone(), mks.clone()))
                            .or_default()
                            .insert(c.to_string(), cnt);
                        if MAJOR_RECOVERY_CORPORA.contains(&c) {
                            if mks.iter().any(|m| !m.is_empty()) {
                                *major_acc
                                    .entry(k.clone())
                                    .or_default()
                                    .entry(mks.clone())
                                    .or_insert(0) += cnt;
                            } else {
                                *major_unacc.entry(k.clone()).or_insert(0) += cnt;
                            }
                        } else if let Some(sm) = sister_acc.get_mut(c) {
                            if mks.iter().any(|m| !m.is_empty()) {
                                *sm.entry(k.clone())
                                    .or_default()
                                    .entry(mks.clone())
                                    .or_insert(0) += cnt;
                            }
                        }
                    }
                }
            }
        }
        Self {
            major_acc,
            major_unacc,
            per_corpus,
            sister_acc,
        }
    }
}

fn most_common_marks(counts: &HashMap<Vec<String>, i64>) -> Option<(Vec<String>, i64)> {
    counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(k, &v)| (k.clone(), v))
}

fn derive_specific_suffix_accent(
    bare: &str,
    bare_hyph: &str,
    lexicon: Option<&mut UnifiedVedicLexicon>,
) -> Option<(Vec<String>, String)> {
    static RE_TAVYA_1: OnceLock<Regex> = OnceLock::new();
    static RE_TAVYA_2: OnceLock<Regex> = OnceLock::new();
    static RE_ANIYA_1: OnceLock<Regex> = OnceLock::new();
    static RE_ANIYA_2: OnceLock<Regex> = OnceLock::new();
    static RE_IMAN_1: OnceLock<Regex> = OnceLock::new();
    static RE_YAMA: OnceLock<Regex> = OnceLock::new();

    let (s_list, _) = crate::sanskrit::accent::reconciler::syllables_with_marks(bare);
    let n_syl = s_list.len();
    if n_syl < 2 {
        return None;
    }

    let mk_single = |idx: usize, mark: &str| -> Vec<String> {
        (0..n_syl)
            .map(|i| if i == idx { mark.to_string() } else { String::new() })
            .collect()
    };

    if n_syl >= 3
        && RE_TAVYA_1
            .get_or_init(|| Regex::new(r"[तट]व्य(?:ः|स्|म्|े|ौ|ा|ाः|ान्|ै|ैः|ाम्)$").unwrap())
            .is_match(bare)
    {
        return Some((mk_single(n_syl - 1, "S"), "तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५".to_string()));
    }
    if n_syl >= 4
        && RE_TAVYA_2
            .get_or_init(|| Regex::new(r"[तट]व्य(?:स्य|ेन|ायाः|ायाम्|ाय|ात्|ानि|ेषु|ेभ्यः|ाभिः|ाभ्यः|ानाम्)$").unwrap())
            .is_match(bare)
    {
        return Some((mk_single(n_syl - 2, "S"), "तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५".to_string()));
    }
    if n_syl >= 3
        && RE_ANIYA_1
            .get_or_init(|| Regex::new(r"[नण]ीय(?:ः|म्|े|ौ|ा|ाः|ान्|ै|ैः|ाम्)$").unwrap())
            .is_match(bare)
    {
        return Some((mk_single(n_syl - 2, "U"), "अनीयर्, रिति पा॰ ६.१.२१७".to_string()));
    }
    if n_syl >= 4
        && RE_ANIYA_2
            .get_or_init(|| Regex::new(r"[नण]ीय(?:स्य|ेन|ाय|ात्|ानि|ेषु|ेभ्यः|ानाम्)$").unwrap())
            .is_match(bare)
    {
        return Some((mk_single(n_syl - 3, "U"), "अनीयर्, रिति पा॰ ६.१.२१७".to_string()));
    }
    if n_syl >= 3
        && RE_IMAN_1
            .get_or_init(|| Regex::new(r"(?:इ|ि)म्न(?:ः|े|ा|ोः)$").unwrap())
            .is_match(bare)
    {
        return Some((
            mk_single(n_syl - 1, "U"),
            "इमनिच् पा॰ ५.१.१२२, विभक्तिस्वरः पा॰ ६.१.१७१".to_string(),
        ));
    }

    if n_syl >= 3
        && !bare_hyph.starts_with("अ-")
        && !bare_hyph.starts_with("अन्-")
        && ((bare_hyph.contains('-')
            && UPASARGA_PREFIXES_HYPH.iter().any(|p| bare_hyph.starts_with(p))
            && KNOWN_LYAP_HYPH_TAILS.iter().any(|t| bare_hyph.ends_with(t)))
            || (!bare_hyph.contains('-')
                && bare.chars().count() >= 5
                && UPASARGA_PREFIXES_PLAIN.iter().any(|p| {
                    KNOWN_LYAP_PLAIN_TAILS
                        .iter()
                        .filter(|t| !t.ends_with("ाय"))
                        .any(|t| bare.len() == p.len() + t.len() && bare.starts_with(p) && bare.ends_with(t))
                })))
    {
        return Some((mk_single(n_syl - 2, "U"), "ल्यप्, लिति पा॰ ६.१.१९३".to_string()));
    }

    if n_syl >= 3
        && NINI_KRT_TAILS.iter().any(|t| bare.ends_with(t))
        && !bare_hyph.starts_with("अ-")
        && !bare_hyph.starts_with("अन्-")
    {
        if ["यायी", "वादी", "चारी", "कारी", "धारी"].iter().any(|t| bare.ends_with(t)) {
            return Some((
                mk_single(n_syl - 1, "U"),
                "णिनिः पा॰ ३.१.३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९".to_string(),
            ));
        }
        return Some((
            mk_single(n_syl - 2, "U"),
            "णिनिः पा॰ ३.१.३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९".to_string(),
        ));
    }

    let morph = match lexicon {
        Some(lex) => lex.analyze_morph(bare),
        None => {
            let mut m = crate::sanskrit::accent::shatapatha_solver::MorphInfo::default();
            m.slp = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(bare);
            m
        }
    };
    let slp = &morph.slp;
    for k in &morph.krt_entries {
        if k.krt.contains("ktvA") {
            if !k.prefixes.is_empty()
                && slp.ends_with("ya")
                && !bare_hyph.starts_with("अ-")
                && !bare_hyph.starts_with("अन्-")
            {
                return Some((mk_single(n_syl - 2, "U"), "ल्यप्, लिति पा॰ ६.१.१९३".to_string()));
            }
            if k.prefixes.is_empty() && (slp.ends_with("tvA") || slp.ends_with("tvI")) {
                return Some((mk_single(n_syl - 1, "U"), "क्त्वा, प्रत्ययस्वरः पा॰ ३.१.३".to_string()));
            }
        }
    }
    if !morph.krt_entries.iter().any(|k| k.krt.contains("ktvA"))
        && !bare.starts_with('अ')
        && !bare.starts_with("अन")
        && n_syl >= 3
    {
        if ["त्वम्", "त्वात्", "त्वे"].iter().any(|s| bare.ends_with(s)) {
            return Some((mk_single(n_syl - 1, "U"), "त्व, प्रत्ययस्वरः पा॰ ३.१.३".to_string()));
        }
        if ["त्वाय", "त्वस्य", "त्वेन"].iter().any(|s| bare.ends_with(s)) {
            return Some((mk_single(n_syl - 2, "U"), "त्व, प्रत्ययस्वरः पा॰ ३.१.३".to_string()));
        }
    }
    if n_syl >= 3
        && ["IyAMsaH", "IyAMsam", "IyasaH", "IyasA", "IyasI", "IyasIm", "IyasInAm", "IyAn"]
            .iter()
            .any(|s| slp.ends_with(s))
    {
        return Some((mk_single(0, "U"), "ईयसुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७".to_string()));
    }
    if bare.starts_with("यथा") && bare.chars().count() >= 5 && bare.ends_with("म्") && !morph.is_tinanta {
        return Some((mk_single(0, "U"), "अव्ययीभावश्च पा॰ ६.२.२".to_string()));
    }
    if RE_YAMA.get_or_init(|| Regex::new(r"यमा[नण]").unwrap()).is_match(bare)
        && !DIVADI_ACTIVE_YAMA_STEMS.iter().any(|d| bare.contains(d))
    {
        for idx_s in (0..n_syl.saturating_sub(1)).rev() {
            if s_list[idx_s].0.contains('य')
                && idx_s + 1 < n_syl
                && s_list[idx_s + 1].0.contains('म')
                && matches!(s_list[idx_s + 1].1.as_str(), "a" | "A")
            {
                return Some((mk_single(idx_s, "U"), "यक् पा॰ ३.१.६७, पा॰ ३.१.३".to_string()));
            }
        }
    }
    None
}

fn lookup_stem_accents(
    stem: &str,
    lexicon: Option<&UnifiedVedicLexicon>,
    major_acc: &HashMap<String, HashMap<Vec<String>, i64>>,
) -> (HashSet<Vec<String>>, usize) {
    let st = stem.replace('-', "");
    if st.is_empty() {
        return (HashSet::new(), 0);
    }
    let (s_syls, _) = crate::sanskrit::accent::reconciler::syllables_with_marks(&st);
    let ns = s_syls.len();
    if ns == 0 {
        return (HashSet::new(), 0);
    }
    let mut out_mks: HashSet<Vec<String>> = HashSet::new();
    if matches!(st.as_str(), "अ" | "अन्" | "स") {
        out_mks.insert(vec!["U".to_string()]);
        return (out_mks, 1);
    }
    if st == "अभि" {
        out_mks.insert(vec![String::new(), "U".to_string()]);
        return (out_mks, 2);
    }
    if UPASARGA_BARE_SET.contains(&st.as_str()) {
        out_mks.insert((0..ns).map(|i| if i == 0 { "U".to_string() } else { String::new() }).collect());
        return (out_mks, ns);
    }
    let mut st_variants = vec![st.clone()];
    if st == "चतुष्" {
        st_variants.push("चतुर्".to_string());
        st_variants.push("चतुः".to_string());
    } else if st.ends_with("ष्") && st.chars().count() >= 4 {
        let pref = st.strip_suffix("ष्").unwrap();
        st_variants.push(format!("{pref}ः"));
        st_variants.push(format!("{pref}स्"));
    }
    for sv in st_variants {
        if let Some(lex) = lexicon {
            for mks in lex.lookup_stem(&sv).keys() {
                if mks.len() == ns && mks.iter().any(|m| !m.is_empty()) {
                    out_mks.insert(mks.clone());
                }
            }
            for mks in lex.lookup_form(&sv).keys() {
                if mks.len() == ns && mks.iter().any(|m| !m.is_empty()) {
                    out_mks.insert(mks.clone());
                }
            }
        }
        for suf in ["", "ः", "म्", "ा", "ाः", "ी"] {
            let cand = format!("{sv}{suf}");
            if let Some((km_k, _)) = word_to_key_and_marks(&cand) {
                if let Some(acc_c) = major_acc.get(&km_k) {
                    for (mks, &cnt) in acc_c {
                        if cnt >= 1 && mks.len() == ns && mks.iter().any(|m| !m.is_empty()) {
                            out_mks.insert(mks.clone());
                        }
                    }
                }
            }
        }
    }
    (out_mks, ns)
}

fn is_attested_member(
    piece: &str,
    cache: &mut HashMap<String, bool>,
    lexicon: Option<&mut UnifiedVedicLexicon>,
    major_acc: &HashMap<String, HashMap<Vec<String>, i64>>,
) -> bool {
    let p = piece.replace('-', "");
    if p.is_empty() {
        return false;
    }
    if let Some(&res) = cache.get(&p) {
        return res;
    }
    let mut res = false;
    if matches!(p.as_str(), "अ" | "अन्" | "सु" | "स") || UPASARGA_BARE_SET.contains(&p.as_str()) {
        res = true;
    } else if p.chars().count() >= 2 {
        if let Some(lex) = lexicon.as_deref() {
            if !lex.lookup_stem(&p).is_empty() || !lex.lookup_form(&p).is_empty() {
                res = true;
            }
        }
        if !res {
            for suf in ["", "ः", "म्", "ा", "ी"] {
                if let Some((k, _)) = word_to_key_and_marks(&format!("{p}{suf}")) {
                    if major_acc.contains_key(&k) {
                        res = true;
                        break;
                    }
                }
            }
        }
        if !res && p.chars().count() >= 3 {
            if let Some(lex) = lexicon {
                let m_p = lex.analyze_morph(&p);
                if m_p.is_subanta || !m_p.krt_entries.is_empty() {
                    res = true;
                }
            }
        }
    }
    cache.insert(p, res);
    res
}

fn is_attested_member_or_prefixed(
    piece: &str,
    cache: &mut HashMap<String, bool>,
    mut lexicon: Option<&mut UnifiedVedicLexicon>,
    major_acc: &HashMap<String, HashMap<Vec<String>, i64>>,
) -> bool {
    if is_attested_member(piece, cache, lexicon.as_deref_mut(), major_acc) {
        return true;
    }
    let p = piece.replace('-', "");
    if p.chars().count() < 5 {
        return false;
    }
    for up in UPASARGA_PREFIXES_PLAIN {
        if let Some(rest) = p.strip_prefix(up) {
            if rest.chars().count() >= 3
                && is_attested_member(rest, cache, lexicon.as_deref_mut(), major_acc)
            {
                return true;
            }
        }
    }
    false
}

fn split_nan_candidates(
    b: &str,
    cache: &mut HashMap<String, bool>,
    mut lexicon: Option<&mut UnifiedVedicLexicon>,
    major_acc: &HashMap<String, HashMap<Vec<String>, i64>>,
) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = b.chars().collect();
    if !b.starts_with('अ') || chars.len() < 4 {
        return out;
    }
    if b.starts_with("अन") && chars.len() >= 4 {
        let ch2 = chars[2];
        if ch2 != '्' {
            let tail3: String = chars[3..].iter().collect();
            let rest_an = if let Some(v) = matra_to_vowel(ch2) {
                if ch2 == 'ु' && is_attested_member(&tail3, cache, lexicon.as_deref_mut(), major_acc) {
                    String::new()
                } else {
                    format!("{v}{tail3}")
                }
            } else {
                let tail2: String = chars[2..].iter().collect();
                format!("अ{tail2}")
            };
            if rest_an.chars().count() >= 3
                && is_attested_member_or_prefixed(&rest_an, cache, lexicon.as_deref_mut(), major_acc)
            {
                out.push(format!("अन्-{rest_an}"));
            }
        }
    }
    let rest_a: String = chars[1..].iter().collect();
    if rest_a.chars().count() >= 3
        && is_attested_member_or_prefixed(&rest_a, cache, lexicon, major_acc)
    {
        out.push(format!("अ-{rest_a}"));
    }
    out
}

pub fn recover_padapatha_provenance(
    markdown_text: &str,
    counter: Option<&VedicCorpusCounter>,
    mut lexicon: Option<&mut UnifiedVedicLexicon>,
    corpus_tag: &str,
    allow_vyatyasta_consensus: bool,
    allow_paninian_derivation: bool,
    sync_headers: bool,
    skip_js_includes: bool,
) -> (String, HashMap<String, usize>) {
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः")
        || (!markdown_text.contains("मूल-पाठः") && !markdown_text.contains("अनाम्नातम्"))
    {
        return (markdown_text.to_string(), HashMap::new());
    }
    let mut totals: HashMap<String, usize> = HashMap::new();
    let tables = RecoveryTables::from_counter(counter);
    let mut attested_cache: HashMap<String, bool> = HashMap::new();
    let re_pre_y = Regex::new(r"्य.*$").unwrap();

    let fmt_counts = |k: &str, mks: &[String], word: &str, ex_corp: &str, rule_hint: &str| -> String {
        let empty = HashMap::new();
        let entry = tables.per_corpus.get(&(k.to_string(), mks.to_vec())).unwrap_or(&empty);
        format_recovery_corpus_counts(counter, entry, word, ex_corp, rule_hint)
    };

    let recover_bullet = |ln: &str,
                              block_lines: &[String],
                              idx: usize,
                              mbody: &str,
                              eff_corpus_tag: &str,
                              totals: &mut HashMap<String, usize>,
                              lexicon: &mut Option<&mut UnifiedVedicLexicon>,
                              attested_cache: &mut HashMap<String, bool>|
     -> Option<String> {
        let caps = re_full_bullet().captures(ln)?;
        let pref = caps.get(1).unwrap().as_str();
        let tok = caps.get(2).unwrap().as_str();
        let ar = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        let prov = caps.get(4).unwrap().as_str();
        let trail = caps.get(5).unwrap().as_str();
        if !ar.is_empty() || tok.contains('?') {
            return None;
        }
        let is_guess = prov.contains("अनाम्नातम्");
        let is_mula = prov.contains("मूल-पाठः");
        if !is_guess && !is_mula {
            return None;
        }
        if !has_us_accents(tok) {
            return None;
        }
        let bare_hyph = strip_us(tok);
        let bare = bare_hyph.replace('-', "");
        if bare.chars().count() < 2 {
            return None;
        }
        let (s_list, cur_mks) = crate::sanskrit::accent::reconciler::syllables_with_marks(tok);
        let n_syl = s_list.len();
        if n_syl == 0 {
            return None;
        }
        let mula_acc = !mbody.is_empty() && (mbody.contains(US_UDATTA) || mbody.contains(US_SVARITA));

        if counter.is_some() {
            for (v_hyph, ortho_note, replace_surface) in surface_ortho_variants_for_recovery(&bare_hyph) {
                let v_bare = v_hyph.replace('-', "");
                let Some((k, km_mks)) = word_to_key_and_marks(&v_bare) else {
                    continue;
                };
                let acc_c = tables.major_acc.get(&k);
                let ua = tables.major_unacc.get(&k).copied().unwrap_or(0);
                let tot_acc: i64 = acc_c.map(|m| m.values().sum()).unwrap_or(0);
                let tot = tot_acc + ua;
                if is_guess {
                    if !tok.contains('-')
                        && ua >= 2
                        && tot > 0
                        && (ua as f64 / tot as f64) >= 0.60
                        && (vedic_unlicensed_finite_verbs().contains(v_bare.as_str())
                            || is_unambiguous_vidyut_tinanta(&v_bare))
                    {
                        let disp_u = if replace_surface { &v_hyph } else { &bare_hyph };
                        let z_mks = vec![String::new(); km_mks.len()];
                        let u_cnt = fmt_counts(&k, &z_mks, disp_u, eff_corpus_tag, "तिङन्तम् अनुदात्तम्");
                        let tail = if u_cnt.is_empty() { String::new() } else { format!(", {u_cnt}") };
                        let cand = format!("{pref}{disp_u} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८{tail}){trail}");
                        if is_valid_recovered_bullet(&cand) {
                            *totals.entry("guess_deacc_verb".to_string()).or_insert(0) += 1;
                            return Some(cand);
                        }
                    }
                    if tot_acc >= 1 && tot > 0 && (ua as f64 / tot as f64) < 0.15 {
                        if let Some((top_mks, top_n)) = acc_c.and_then(most_common_marks) {
                            if (top_n as f64 / tot_acc as f64) >= 0.90 && top_mks.len() == n_syl {
                                let disp_base = if replace_surface { &v_hyph } else { &bare_hyph };
                                if let Some(new_tok) = apply_marks_safe(disp_base, &top_mks) {
                                    let cnt_s = fmt_counts(&k, &top_mks, &new_tok, eff_corpus_tag, "");
                                    if !cnt_s.is_empty() {
                                        let parts: Vec<&str> = [ortho_note.as_str(), cnt_s.as_str()]
                                            .into_iter()
                                            .filter(|p| !p.is_empty())
                                            .collect();
                                        let cand = format!("{pref}{new_tok} ({}){trail}", parts.join(", "));
                                        if is_valid_recovered_bullet(&cand) {
                                            *totals.entry("guess_corpus".to_string()).or_insert(0) += 1;
                                            return Some(cand);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if tot == 0 && eff_corpus_tag == "KS" {
                        if let Some(ms_c) = tables.sister_acc.get("MS").and_then(|m| m.get(&k)) {
                            let ms_tot: i64 = ms_c.values().sum();
                            if let Some((top_mks, top_n)) = most_common_marks(ms_c) {
                                if ms_tot >= 1 && top_n == ms_tot && top_mks.len() == n_syl {
                                    let disp_base = if replace_surface { &v_hyph } else { &bare_hyph };
                                    if let Some(new_tok) = apply_marks_safe(disp_base, &top_mks) {
                                        let cnt_s = fmt_counts(&k, &top_mks, &new_tok, eff_corpus_tag, "");
                                        if !cnt_s.is_empty() {
                                            let parts: Vec<&str> = [ortho_note.as_str(), cnt_s.as_str()]
                                                .into_iter()
                                                .filter(|p| !p.is_empty())
                                                .collect();
                                            let cand = format!("{pref}{new_tok} ({}){trail}", parts.join(", "));
                                            if is_valid_recovered_bullet(&cand) {
                                                *totals.entry("guess_sister_ms".to_string()).or_insert(0) += 1;
                                                return Some(cand);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    let mut eff_cur_mks = cur_mks.clone();
                    if cur_mks.len() == km_mks.len() + 1
                        && bare.contains("ब्राहमण")
                        && v_bare.contains("ब्राह्मण")
                    {
                        if let Some(h_idx) = s_list
                            .iter()
                            .enumerate()
                            .position(|(si, (stxt, svow))| stxt == "ह" && svow == "a" && cur_mks[si].is_empty())
                        {
                            eff_cur_mks.remove(h_idx);
                        }
                    }
                    if eff_cur_mks.len() == km_mks.len() {
                        let disp_tok_opt = if replace_surface {
                            apply_marks_safe(&v_hyph, &eff_cur_mks)
                        } else {
                            Some(tok.to_string())
                        };
                        if let Some(disp_tok) = disp_tok_opt {
                            let cnt_s = fmt_counts(&k, &eff_cur_mks, &disp_tok, eff_corpus_tag, "");
                            if !cnt_s.is_empty() {
                                let parts: Vec<&str> = [ortho_note.as_str(), cnt_s.as_str()]
                                    .into_iter()
                                    .filter(|p| !p.is_empty())
                                    .collect();
                                let cand = format!("{pref}{disp_tok} ({}){trail}", parts.join(", "));
                                if is_valid_recovered_bullet(&cand) {
                                    *totals.entry("mula_corpus".to_string()).or_insert(0) += 1;
                                    return Some(cand);
                                }
                            }
                        }
                    }
                    if allow_vyatyasta_consensus
                        && v_bare == bare
                        && tot_acc >= 10
                        && tot > 0
                        && (ua as f64 / tot as f64) < 0.05
                    {
                        if let Some((top_mks, top_n)) = acc_c.and_then(most_common_marks) {
                            if top_mks != cur_mks
                                && (top_n as f64 / tot_acc as f64) >= 0.95
                                && top_mks.len() == n_syl
                            {
                                if let Some(new_tok) = apply_marks_safe(&bare_hyph, &top_mks) {
                                    let cnt_s = fmt_counts(&k, &top_mks, &new_tok, eff_corpus_tag, "");
                                    if !cnt_s.is_empty() && mula_acc {
                                        let cand_arr = format!("{pref}{tok} → **{new_tok}** (स्वर-व्यत्ययः, {cnt_s}){trail}");
                                        let cand_plain = format!("{pref}{new_tok} ({cnt_s}){trail}");
                                        if is_valid_recovered_bullet(&cand_arr) {
                                            let mut test_lns = Vec::new();
                                            for (bi, x) in block_lines.iter().enumerate() {
                                                let s = if bi == idx { cand_arr.trim() } else { x.trim() };
                                                if s.starts_with("- ") {
                                                    test_lns.push(s.to_string());
                                                }
                                            }
                                            let fake = validator::find_fake_sandhi_svara_arrows(&test_lns, mbody);
                                            if fake.iter().any(|f| f.trim() == cand_arr.trim()) {
                                                if is_valid_recovered_bullet(&cand_plain) {
                                                    *totals.entry("mula_plain_sandhi_ok".to_string()).or_insert(0) += 1;
                                                    return Some(cand_plain);
                                                }
                                            } else {
                                                *totals.entry("mula_vyat_consensus".to_string()).or_insert(0) += 1;
                                                return Some(cand_arr);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(lex) = lexicon.as_deref() {
            for (v_hyph, ortho_note, replace_surface) in surface_ortho_variants_for_recovery(&bare_hyph) {
                let v_bare = v_hyph.replace('-', "");
                let lf = lex.lookup_form(&v_bare);
                if !lf.is_empty() {
                    let dict_cands: Vec<(Vec<String>, String)> = lf
                        .into_iter()
                        .filter_map(|(mks, srcs)| {
                            if mks.len() == n_syl && mks.iter().any(|m| !m.is_empty()) {
                                let ds = format_lex_dict_tags(&srcs);
                                if !ds.is_empty() {
                                    return Some((mks, ds));
                                }
                            }
                            None
                        })
                        .collect();
                    if is_guess && dict_cands.len() == 1 {
                        let (mks, ds) = &dict_cands[0];
                        let disp_base = if replace_surface { &v_hyph } else { &bare_hyph };
                        if let Some(new_tok) = apply_marks_safe(disp_base, mks) {
                            let parts: Vec<&str> = [ortho_note.as_str(), ds.as_str()]
                                .into_iter()
                                .filter(|p| !p.is_empty())
                                .collect();
                            let cand = format!("{pref}{new_tok} ({}){trail}", parts.join(", "));
                            if is_valid_recovered_bullet(&cand) {
                                *totals.entry("guess_lex_form".to_string()).or_insert(0) += 1;
                                return Some(cand);
                            }
                        }
                    } else if !is_guess {
                        for (mks, ds) in &dict_cands {
                            if mks == &cur_mks {
                                let disp_tok_opt = if replace_surface {
                                    apply_marks_safe(&v_hyph, &cur_mks)
                                } else {
                                    Some(tok.to_string())
                                };
                                if let Some(disp_tok) = disp_tok_opt {
                                    let parts: Vec<&str> = [ortho_note.as_str(), ds.as_str()]
                                        .into_iter()
                                        .filter(|p| !p.is_empty())
                                        .collect();
                                    let cand = format!("{pref}{disp_tok} ({}){trail}", parts.join(", "));
                                    if is_valid_recovered_bullet(&cand) {
                                        *totals.entry("mula_lex_form".to_string()).or_insert(0) += 1;
                                        return Some(cand);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if !allow_paninian_derivation {
            return None;
        }

        let mut work_hyph = bare_hyph.clone();
        let mut sandhi_note = String::new();
        if !is_guess {
            let bare_chars = bare.chars().count();
            if bare_chars >= 5 && work_hyph.ends_with("न्न्") {
                work_hyph = work_hyph.strip_suffix("न्न्").unwrap().to_string();
                sandhi_note = "ङमो ह्रस्वादचि पा॰ ८.३.३२".to_string();
            } else if bare_chars >= 5 && work_hyph.ends_with("म्म्") {
                work_hyph = work_hyph.strip_suffix("म्म्").unwrap().to_string();
                sandhi_note = "ङमो ह्रस्वादचि पा॰ ८.३.३२".to_string();
            } else if bare_chars >= 6 && work_hyph.ends_with("न्त्") {
                work_hyph = work_hyph.strip_suffix("न्त्").unwrap().to_string();
            } else if bare_chars >= 4 && work_hyph.ends_with("स्") {
                let p = work_hyph.strip_suffix("स्").unwrap();
                work_hyph = format!("{p}ः");
            }
        }
        let work_bare = work_hyph.replace('-', "");
        let work_tok = if work_hyph != bare_hyph {
            apply_marks_safe(&work_hyph, &cur_mks).unwrap_or_else(|| tok.to_string())
        } else {
            tok.to_string()
        };
        let with_sandhi_note = |rule_txt: &str| -> String {
            if sandhi_note.is_empty() {
                rule_txt.to_string()
            } else {
                format!("{sandhi_note}, {rule_txt}")
            }
        };

        if let Some((s_mks, s_rule)) = derive_specific_suffix_accent(&work_bare, &work_hyph, lexicon.as_deref_mut()) {
            if is_guess {
                let disp_base = if work_hyph.ends_with("तव्यस्") || work_hyph.ends_with("टव्यस्") {
                    format!("{}ः", work_hyph.strip_suffix("स्").unwrap())
                } else {
                    work_hyph.clone()
                };
                if let Some(new_tok) = apply_marks_safe(&disp_base, &s_mks) {
                    let cand = format!("{pref}{new_tok} ({s_rule}){trail}");
                    if is_valid_recovered_bullet(&cand) {
                        *totals.entry("guess_specific_panini".to_string()).or_insert(0) += 1;
                        return Some(cand);
                    }
                }
            } else {
                if s_mks == cur_mks {
                    let cand = format!("{pref}{work_tok} ({}){trail}", with_sandhi_note(&s_rule));
                    if is_valid_recovered_bullet(&cand) {
                        *totals.entry("mula_specific_panini".to_string()).or_insert(0) += 1;
                        return Some(cand);
                    }
                }
                return None;
            }
        }

        if !is_guess
            && cur_mks.iter().filter(|m| m.as_str() == "S").count() == 1
            && cur_mks.iter().filter(|m| m.as_str() == "U").count() == 0
        {
            let s_idx = cur_mks.iter().position(|m| m == "S").unwrap();
            let (ref s_syl_text, ref s_vow) = s_list[s_idx];
            if s_idx == 0 && ["व्यृ", "व्यु", "त्र्यु", "स्वप", "व्यन्"].iter().any(|p| work_bare.starts_with(p)) {
                let cand = format!(
                    "{pref}{work_tok} ({}){trail}",
                    with_sandhi_note("उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४")
                );
                if is_valid_recovered_bullet(&cand) {
                    *totals.entry("mula_svarita_824".to_string()).or_insert(0) += 1;
                    return Some(cand);
                }
            } else if s_idx >= 1
                && s_syl_text.chars().count() >= 2
                && s_syl_text.ends_with('य')
                && work_bare.contains("्य")
                && !work_bare.ends_with("्यक्")
            {
                let pre_y = re_pre_y.replace_all(&work_bare, "").into_owned();
                let fem_ii = format!("{pre_y}ी");
                let is_fem_ii_ksaipra = s_idx == n_syl - 1
                    && (work_bare.ends_with("्यौ")
                        || (["्याः", "्याम्", "्यै"].iter().any(|s| work_bare.ends_with(s))
                            && II_FEM_KSAIPRA_STEMS.contains(&fem_ii.as_str())));
                if is_fem_ii_ksaipra {
                    let cand = format!(
                        "{pref}{work_tok} ({}){trail}",
                        with_sandhi_note("उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४")
                    );
                    if is_valid_recovered_bullet(&cand) {
                        *totals.entry("mula_svarita_824".to_string()).or_insert(0) += 1;
                        return Some(cand);
                    }
                } else if (s_vow == "a" || s_vow == "A")
                    && (s_idx == n_syl - 1
                        || (s_idx == n_syl - 2
                            && ["्याय", "्याणि", "्यानि", "्येन", "्यस्य", "्याभिः", "्यायाम्", "्यायाः", "्याभ्यः", "्यानाम्", "्येषु", "्येभ्यः"]
                                .iter()
                                .any(|s| work_bare.ends_with(s))))
                {
                    let cand = format!(
                        "{pref}{work_tok} ({}){trail}",
                        with_sandhi_note("तितः स्वरितम् पा॰ ६.१.१८५")
                    );
                    if is_valid_recovered_bullet(&cand) {
                        *totals.entry("mula_svarita_61185".to_string()).or_insert(0) += 1;
                        return Some(cand);
                    }
                }
            }
        }

        for m_end in MATUP_ENDINGS {
            if let Some(st_m) = work_bare.strip_suffix(m_end) {
                if st_m.chars().count() >= 2 {
                    let (st_mks_set, n_st) = lookup_stem_accents(st_m, lexicon.as_deref(), &tables.major_acc);
                    if !st_mks_set.is_empty() && n_st < n_syl {
                        let (st_syls, _) = crate::sanskrit::accent::reconciler::syllables_with_marks(st_m);
                        let is_ik_short = st_syls
                            .last()
                            .is_some_and(|(_, v)| matches!(v.as_str(), "i" | "u" | "f"))
                            && m_end.starts_with('म');
                        if !is_guess {
                            if st_mks_set.contains(&cur_mks[..n_st].to_vec())
                                && cur_mks[n_st..].iter().all(|m| m.is_empty())
                            {
                                let cand = format!(
                                    "{pref}{work_tok} ({}){trail}",
                                    with_sandhi_note("मतुप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४")
                                );
                                if is_valid_recovered_bullet(&cand) {
                                    *totals.entry("mula_matup".to_string()).or_insert(0) += 1;
                                    return Some(cand);
                                }
                            }
                            if is_ik_short
                                && st_mks_set.iter().any(|sm| sm.last().is_some_and(|x| x == "U"))
                                && cur_mks[n_st] == "U"
                                && cur_mks.iter().filter(|m| !m.is_empty()).count() == 1
                            {
                                let cand = format!(
                                    "{pref}{work_tok} ({}){trail}",
                                    with_sandhi_note("ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६")
                                );
                                if is_valid_recovered_bullet(&cand) {
                                    *totals.entry("mula_matup".to_string()).or_insert(0) += 1;
                                    return Some(cand);
                                }
                            }
                        } else if st_mks_set.len() == 1 {
                            let only_sm = st_mks_set.iter().next().unwrap();
                            if is_ik_short && only_sm.last().is_some_and(|x| x == "U") {
                                let tgt_mks: Vec<String> = (0..n_syl)
                                    .map(|i| if i == n_st { "U".to_string() } else { String::new() })
                                    .collect();
                                if let Some(new_tok) = apply_marks_safe(&work_hyph, &tgt_mks) {
                                    let cand = format!("{pref}{new_tok} (ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६){trail}");
                                    if is_valid_recovered_bullet(&cand) {
                                        *totals.entry("guess_matup".to_string()).or_insert(0) += 1;
                                        return Some(cand);
                                    }
                                }
                            } else if st_syls.last().is_some_and(|(_, v)| v == "a") && m_end.starts_with('व') {
                                let mut tgt_mks = only_sm.clone();
                                tgt_mks.extend(std::iter::repeat_n(String::new(), n_syl - n_st));
                                if let Some(new_tok) = apply_marks_safe(&work_hyph, &tgt_mks) {
                                    let cand = format!("{pref}{new_tok} (मतुप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४){trail}");
                                    if is_valid_recovered_bullet(&cand) {
                                        *totals.entry("guess_matup".to_string()).or_insert(0) += 1;
                                        return Some(cand);
                                    }
                                }
                            }
                        }
                    }
                    break;
                }
            }
        }

        if !is_guess {
            for &(t_end, t_name) in TARAP_TAMAP_ENDINGS {
                if let Some(st_t) = work_bare.strip_suffix(t_end) {
                    if st_t.chars().count() >= 2 {
                        let (st_mks_set, n_st) = lookup_stem_accents(st_t, lexicon.as_deref(), &tables.major_acc);
                        if !st_mks_set.is_empty()
                            && n_st < n_syl
                            && st_mks_set.contains(&cur_mks[..n_st].to_vec())
                            && cur_mks[n_st..].iter().all(|m| m.is_empty())
                        {
                            let cand = format!(
                                "{pref}{work_tok} ({}){trail}",
                                with_sandhi_note(&format!("{t_name}, अनुदात्तौ सुप्पितौ पा॰ ३.१.४"))
                            );
                            if is_valid_recovered_bullet(&cand) {
                                *totals.entry("mula_tarap_tamap".to_string()).or_insert(0) += 1;
                                return Some(cand);
                            }
                        }
                        break;
                    }
                }
            }
        }

        if is_guess && counter.is_some() && bare.chars().count() >= 4 && n_syl >= 2 {
            let vc = counter.unwrap();
            let (is_tin_only, _) = match lexicon.as_deref_mut() {
                Some(lex) => {
                    let mg = lex.analyze_morph(&bare);
                    (mg.is_tinanta && !mg.is_subanta, ())
                }
                None => (false, ()),
            };
            if !is_tin_only {
                let mut cand_scores: HashMap<Vec<String>, (i64, i64, Vec<String>)> = HashMap::new();
                for pos in 0..n_syl {
                    let mks_opts: &[&str] = if pos + 2 >= n_syl { &["U", "S"] } else { &["U"] };
                    for &mk in mks_opts {
                        let mks: Vec<String> = (0..n_syl)
                            .map(|i| if i == pos { mk.to_string() } else { String::new() })
                            .collect();
                        let Some(w) = apply_marks_safe(&bare, &mks) else {
                            continue;
                        };
                        let mut tot_ex = 0i64;
                        let mut tot_st = 0i64;
                        let mut tags_s = Vec::new();
                        for &c in ALL_RECOVERY_CORPORA {
                            if c == eff_corpus_tag {
                                continue;
                            }
                            let (ex_n, st_n) = vc.count_with_stem(&w, c, true);
                            if ex_n > 0 || st_n > 0 {
                                tot_ex += ex_n;
                                tot_st += st_n;
                                if tags_s.len() < 5 {
                                    if st_n != ex_n {
                                        tags_s.push(format!("*{c}*-{ex_n}/{st_n}"));
                                    } else {
                                        tags_s.push(format!("*{c}*-{ex_n}"));
                                    }
                                }
                            }
                        }
                        if tot_ex > 0 || tot_st > 0 {
                            cand_scores.insert(mks, (tot_ex, tot_st, tags_s));
                        }
                    }
                }
                if !cand_scores.is_empty() {
                    let tot_all_st: i64 = cand_scores.values().map(|v| v.1).sum();
                    let (best_mks, (b_ex, b_st, b_tags)) = cand_scores
                        .iter()
                        .max_by(|a, b| a.1 .0.cmp(&b.1 .0).then(a.1 .1.cmp(&b.1 .1)))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .unwrap();
                    if (b_ex >= 1 || (b_st >= 2 && n_syl >= 3))
                        && tot_all_st > 0
                        && (b_st as f64 / tot_all_st as f64) >= 0.90
                    {
                        if let Some(disp) = apply_marks_safe(&bare_hyph, &best_mks).or_else(|| apply_marks_safe(&bare, &best_mks)) {
                            if !b_tags.is_empty() {
                                let cand = format!("{pref}{disp} ({}){trail}", b_tags.join(", "));
                                if is_valid_recovered_bullet(&cand) {
                                    *totals.entry("guess_cc_stem".to_string()).or_insert(0) += 1;
                                    return Some(cand);
                                }
                            }
                        }
                    }
                }
            }
        }

        let lex = lexicon.as_deref_mut()?;
        let morph = lex.analyze_morph(&work_bare);
        if morph.is_tinanta && !morph.is_subanta {
            return None;
        }
        let mut cand_forms = vec![work_hyph.clone()];
        if !work_hyph.contains('-') && work_bare.chars().count() >= 5 {
            let h_word = hyphenator::hyphenate_word(&work_bare);
            if h_word.contains('-') && !h_word.contains(' ') && h_word.replace('-', "") == work_bare {
                let parts_h: Vec<&str> = h_word.split('-').collect();
                if parts_h.len() >= 2
                    && parts_h.iter().all(|p| p.chars().count() >= 2 || *p == "अ")
                    && is_attested_member(parts_h[0], attested_cache, Some(lex), &tables.major_acc)
                    && is_attested_member(parts_h[parts_h.len() - 1], attested_cache, Some(lex), &tables.major_acc)
                {
                    cand_forms.push(h_word);
                }
            }
        }
        if !is_guess && !work_hyph.contains('-') && cur_mks[0] == "U" && work_bare.starts_with('अ') && work_bare.chars().count() >= 4 {
            for nan_cf in split_nan_candidates(&work_bare, attested_cache, Some(lex), &tables.major_acc) {
                if !cand_forms.contains(&nan_cf)
                    && crate::sanskrit::accent::reconciler::syllables_with_marks(&nan_cf).0.len() == n_syl
                {
                    cand_forms.push(nan_cf);
                }
            }
        }

        for cf in &cand_forms {
            let derivs = derive_paninian_krdanta_and_compound_accents(cf, lex);
            if derivs.is_empty() {
                continue;
            }
            if is_guess {
                let unamb: Vec<(Vec<String>, String)> = derivs
                    .into_iter()
                    .filter(|(mks, rule)| {
                        mks.len() == n_syl
                            && UNAMBIGUOUS_GUESS_RULES.iter().any(|u| rule.contains(u))
                            && !(rule.contains("६.१.१७३") && morph.is_tinanta && work_bare.ends_with("ते"))
                    })
                    .collect();
                let uniq_mks: HashSet<&Vec<String>> = unamb.iter().map(|(m, _)| m).collect();
                if uniq_mks.len() == 1 {
                    let (mks, rule) = &unamb[0];
                    if rule.contains("नञ्तत्पुरुषे") {
                        let is_kta = morph.krt_entries.iter().any(|k| k.krt.contains("kta"))
                            || ["तः", "तम्", "ता", "ताः", "तान्", "तेन", "ताय", "तस्य", "ते", "नः", "नम्", "ना", "ष्टः", "ष्टम्"]
                                .iter()
                                .any(|s| work_bare.ends_with(s));
                        if !is_kta {
                            continue;
                        }
                    }
                    if let Some(new_tok) = apply_marks_safe(cf, mks) {
                        let cand = format!("{pref}{new_tok} ({rule}){trail}");
                        if is_valid_recovered_bullet(&cand) {
                            *totals.entry("guess_panini_unamb".to_string()).or_insert(0) += 1;
                            return Some(cand);
                        }
                    }
                }
            } else {
                for (mks, rule) in derivs {
                    if mks == cur_mks {
                        let disp_tok = if work_tok.contains('-') {
                            work_tok.clone()
                        } else {
                            apply_marks_safe(cf, &cur_mks).unwrap_or_else(|| work_tok.clone())
                        };
                        let cand = format!("{pref}{disp_tok} ({}){trail}", with_sandhi_note(&rule));
                        if is_valid_recovered_bullet(&cand) {
                            *totals.entry("mula_panini".to_string()).or_insert(0) += 1;
                            return Some(cand);
                        }
                    }
                }
            }
        }

        if !is_guess && cur_mks.iter().filter(|m| !m.is_empty()).count() == 1 {
            for cf in &cand_forms {
                if !cf.contains('-') {
                    continue;
                }
                let parts_c: Vec<&str> = cf.split('-').filter(|p| !p.is_empty()).collect();
                if parts_c.len() < 2 {
                    continue;
                }
                let p0 = parts_c[0];
                let p_last = parts_c[parts_c.len() - 1];
                let last_ok = if matches!(p0, "अ" | "अन्") {
                    is_attested_member_or_prefixed(p_last, attested_cache, Some(lex), &tables.major_acc)
                } else {
                    is_attested_member(p_last, attested_cache, Some(lex), &tables.major_acc)
                };
                if !(is_attested_member(p0, attested_cache, Some(lex), &tables.major_acc) && last_ok) {
                    continue;
                }
                if matches!(p0, "असम्" | "असं") || (p0 == "आ" && p_last.starts_with('अ')) {
                    continue;
                }
                let (p0_mks_set, n_p0) = lookup_stem_accents(p0, Some(lex), &tables.major_acc);
                if !p0_mks_set.is_empty()
                    && n_p0 < n_syl
                    && p0_mks_set.contains(&cur_mks[..n_p0].to_vec())
                    && cur_mks[n_p0..].iter().all(|m| m.is_empty())
                {
                    let rule_c = if matches!(p0, "अ" | "अन्") {
                        "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
                    } else if UPASARGA_BARE_SET.contains(&p0)
                        && ["तः", "तम्", "ता", "ताः", "तान्", "तेन", "ताय", "तस्य", "ते", "नः", "नम्", "नाः", "ष्टः", "ष्टम्", "द्धः", "द्धम्"]
                            .iter()
                            .any(|s| p_last.ends_with(s))
                    {
                        "गतिरनन्तरः पा॰ ६.२.४९"
                    } else if UPASARGA_BARE_SET.contains(&p0)
                        && ["तिः", "तिम्", "त्या", "त्यै", "त्याः", "तये", "तयः"]
                            .iter()
                            .any(|s| p_last.ends_with(s))
                    {
                        "तादौ च निति कृत्यतौ पा॰ ६.२.५०"
                    } else {
                        "बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२"
                    };
                    let disp_tok = if work_tok.contains('-') {
                        work_tok.clone()
                    } else {
                        apply_marks_safe(cf, &cur_mks).unwrap_or_else(|| work_tok.clone())
                    };
                    let cand = format!("{pref}{disp_tok} ({}){trail}", with_sandhi_note(rule_c));
                    if is_valid_recovered_bullet(&cand) {
                        *totals.entry("mula_compound_p0".to_string()).or_insert(0) += 1;
                        return Some(cand);
                    }
                }
                let n_pl = crate::sanskrit::accent::reconciler::syllables_with_marks(p_last).0.len();
                let n_pre = n_syl.saturating_sub(n_pl);
                if n_syl > n_pl && n_pre > 0 && n_pl > 0 && cur_mks[..n_pre].iter().all(|m| m.is_empty()) {
                    let is_antodatta = cur_mks[n_syl - 1] == "U"
                        || (n_syl >= 3
                            && cur_mks[n_syl - 2] == "U"
                            && TWO_SYL_SUP_ENDINGS.iter().any(|s| p_last.ends_with(s)));
                    let (pl_mks_set, _) = lookup_stem_accents(p_last, Some(lex), &tables.major_acc);
                    if pl_mks_set.contains(&cur_mks[n_pre..].to_vec())
                        && !p_last.starts_with("तर")
                        && !p_last.starts_with("तम")
                        && !matches!(p_last, "नाम" | "नामानि" | "नाम्नः" | "नाम्ना" | "नाम्ने")
                    {
                        let m_pl = lex.analyze_morph(p_last);
                        let rule_u = if !m_pl.krt_entries.is_empty() {
                            "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"
                        } else if is_antodatta {
                            "समासस्य पा॰ ६.१.२२३"
                        } else {
                            ""
                        };
                        if !rule_u.is_empty() {
                            let disp_tok = if work_tok.contains('-') {
                                work_tok.clone()
                            } else {
                                apply_marks_safe(cf, &cur_mks).unwrap_or_else(|| work_tok.clone())
                            };
                            let cand = format!("{pref}{disp_tok} ({}){trail}", with_sandhi_note(rule_u));
                            if is_valid_recovered_bullet(&cand) {
                                *totals.entry("mula_compound_uttarapada".to_string()).or_insert(0) += 1;
                                return Some(cand);
                            }
                        }
                    } else if is_antodatta
                        && !(UPASARGA_BARE_SET.contains(&p0)
                            && (p_last.ends_with("ते") || lex.analyze_morph(p_last).is_tinanta))
                    {
                        let disp_tok = if work_tok.contains('-') {
                            work_tok.clone()
                        } else {
                            apply_marks_safe(cf, &cur_mks).unwrap_or_else(|| work_tok.clone())
                        };
                        let cand = format!(
                            "{pref}{disp_tok} ({}){trail}",
                            with_sandhi_note("समासस्य पा॰ ६.१.२२३")
                        );
                        if is_valid_recovered_bullet(&cand) {
                            *totals.entry("mula_compound_61223".to_string()).or_insert(0) += 1;
                            return Some(cand);
                        }
                    }
                }
            }
        }
        None
    };

    let mut process_seg = |seg: &str| -> String {
        if !seg.contains("पद-पाठः (यान्त्रिकः")
            || (!seg.contains("मूल-पाठः") && !seg.contains("अनाम्नातम्"))
        {
            return seg.to_string();
        }
        let all_leaves = md_curation::content_processor::details::common::parse_details(
            seg, None, false, false, false, true,
        )
        .unwrap_or_default();
        let cmap = md_curation::charmap::CharMap::new(seg);
        let mulas: Vec<(usize, usize, &str)> = all_leaves
            .iter()
            .filter(|m| m.title.starts_with("मूलम्"))
            .map(|m| (cmap.byte_index(m.start), cmap.byte_index(m.end), m.body_raw.as_str()))
            .collect();
        let pps: Vec<_> = all_leaves
            .iter()
            .filter(|m| m.title.starts_with("पद-पाठः (यान्त्रिकः"))
            .collect();
        if pps.is_empty() {
            return seg.to_string();
        }
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        for pm in pps {
            if !pm.body_raw.contains("मूल-पाठः") && !pm.body_raw.contains("अनाम्नातम्") {
                continue;
            }
            let eff_corpus_tag = resolve_block_corpus_tag(&pm.title, corpus_tag);
            let pm_start = cmap.byte_index(pm.start);
            let mbody = mulas
                .iter()
                .rev()
                .find(|&&(_, me, _)| me <= pm_start && pm_start - me < 2500)
                .map(|&(_, _, mb)| mb)
                .unwrap_or("");
            let lines: Vec<String> = pm.body_raw.split_inclusive('\n').map(str::to_string).collect();
            let mut new_lines = lines.clone();
            let mut blk_changed = false;
            for (idx, ln) in lines.iter().enumerate() {
                if !ln.contains("मूल-पाठः") && !ln.contains("अनाम्नातम्") {
                    continue;
                }
                if let Some(repl) = recover_bullet(
                    ln,
                    &new_lines,
                    idx,
                    mbody,
                    &eff_corpus_tag,
                    &mut totals,
                    &mut lexicon,
                    &mut attested_cache,
                ) {
                    if repl != *ln {
                        new_lines[idx] = repl;
                        blk_changed = true;
                    }
                }
            }
            if blk_changed {
                edits.push((
                    cmap.byte_index(pm.body_start),
                    cmap.byte_index(pm.close_start),
                    new_lines.concat(),
                ));
            }
        }
        if edits.is_empty() {
            return seg.to_string();
        }
        edits.sort_by(|a, b| b.0.cmp(&a.0));
        let mut out_s = seg.to_string();
        for (a, b, repl) in edits {
            out_s.replace_range(a..b, &repl);
        }
        if sync_headers {
            let (t_sync, hdr_logs) = sync_padapatha_and_vp_summary_counts(&out_s, false, false);
            out_s = t_sync;
            if !hdr_logs.is_empty() {
                *totals.entry("headers_synced".to_string()).or_insert(0) += hdr_logs.len();
            }
        }
        out_s
    };

    let out = if skip_js_includes {
        transform_outside_includes(markdown_text, process_seg)
    } else {
        process_seg(markdown_text)
    };
    (out, totals)
}

const BROKEN_SPLIT_SUFFIXES: &[&str] = &[
    "तमम्", "तमाम्", "तमः", "तमा", "तरा", "तरम्", "तरः", "तिमम्",
    "माणेषु", "मानाय", "मानः", "मानाः", "मानम्", "माने", "मानस्य",
    "वन्तौ", "वन्तः", "वन्तम्", "वतः", "वति", "वती",
    "णाम्", "नाम्", "भ्य", "भ्यः", "भ्याम्", "भिः",
    "सं-मिता", "सम्-मिताम्", "सं-मितः", "सं-मितम्", "सम्-मिता", "सम्-मितम्",
    "अ-रत्निः", "अरत्निः", "म्रदम्", "नष्टान्", "ओक्तिम्", "अवद्भ्यः", "रुद्धयै",
    "सूदनः", "शीर्णा", "वाजा", "जग्धेन", "मिध्यमानः", "ष्टा", "ष्ठा", "ष्ट्यो", "ष्टै", "स्थाम्",
    "श्रित्य", "व्रतः", "दश-कपालम्",
];
const BROKEN_SPLIT_PURVAPADAS: &[&str] = &[
    "पृथु", "उक्था", "हव्या", "सौमा", "ऐन्द्र", "आग्नि", "वैष्णव", "वसन्ता", "स्थूणा",
    "यज्ञपुरुषा", "नग्नम्", "ष्टु", "षिञ्", "मरू", "बहिः-वेदि", "वत्स",
];
const SKIP_CONSENSUS_DROP_RESTORE: &[&str] = &[
    "अ", "आ", "उ", "इ", "ए", "ओ", "म्", "न्", "त्", "स्", "ः", "ंस्", "ध्वम्", "थाम्", "थः", "वम्", "नम्", "धः", "धव्", "धिरम्",
    "वः", "नः", "मे", "ते", "त्वा", "मा", "च", "वा", "ह", "स्म", "इव", "चित्", "चन",
    "वै", "तु", "घ", "घा", "कम्", "स्वित्", "अह", "ईम्", "सीम्", "नौ", "वाम्", "ऊम्",
    "बृहतीः", "देवीः", "मातरः", "अन्तरिक्ष", "शुक्र", "उग्रा", "यजत्रा", "युवाना",
    "अमर्त्या", "सपत्न", "वसव्या", "अक्षरा", "देवाः", "विश्वे", "आदित्याः", "मरुतः",
    "पितरः", "ऋषयः", "अश्विना", "मित्रावरुणा", "इन्द्राग्नी", "द्यावापृथिवी",
    "पृथु", "वषट्", "छम्बट्", "अन्तः", "बहिः", "पश्", "वामा", "पृछ", "तमम्", "तरा",
    "अ-रत्निः", "त्वाय", "षम्", "शम्", "रसाम्", "शुच्", "अंश्", "प्त्यै", "नुक्", "सीन्",
    "यत्", "सः", "सा", "तत्", "ते", "ताः", "या", "यः", "ये", "याः", "इति", "हि", "न", "नु",
    "अस्य", "अस्मै", "अस्मात्", "अस्मिन्", "अस्याः", "अस्याम्", "अस्यै", "एनम्", "एनाम्", "एनत्",
    "एषाम्", "आसाम्", "एभ्यः", "आभ्यः", "एषु", "आसु", "अनेन", "अनया", "इमम्", "इमाम्", "इदम्",
    "उप-भृत्", "शतः", "शमी", "रन्त", "यन्त", "गह्", "क्", "उर्व्", "भ्य", "स्मात्", "स्मै", "धिरे",
    "अभि", "प्र", "परा", "अप", "सम्", "अनु", "अव", "निः", "निर्", "वि", "नि", "अधि", "अपि", "अति", "सु", "उत्", "प्रति", "परि", "उप",
    "कृतम्", "श्रुतम्", "विदाम्", "अमा", "नैत्", "पृतना", "शक्तिः", "व्रतः", "स्थूणा", "अछावाक", "अयाट्",
];

fn internal_sandhi_candidates(bp: &str, bt: &str) -> Vec<String> {
    let mut cands = vec![format!("{bp}{bt}")];
    if let Some(s) = bp.strip_suffix("म्").or_else(|| bp.strip_suffix("न्")) {
        cands.push(format!("{s}ं{bt}"));
    }
    if let Some(s) = bt.strip_prefix("सम्") {
        cands.push(format!("{bp}सं{s}"));
    }
    if let Some(s) = bt.strip_prefix("सं") {
        cands.push(format!("{bp}सम्{s}"));
    }
    let hal_or_vowel_ends = ["्", "ः", "ं", "ा", "ि", "ी", "ु", "ू", "ृ", "े", "ै", "ो", "ौ"];
    if !hal_or_vowel_ends.iter().any(|s| bp.ends_with(s)) {
        if let Some(s) = bt.strip_prefix('अ').or_else(|| bt.strip_prefix('आ')) {
            cands.push(format!("{bp}ा{s}"));
        } else if let Some(s) = bt.strip_prefix('ओ') {
            cands.push(format!("{bp}ो{s}"));
            cands.push(format!("{bp}ौ{s}"));
        } else if let Some(s) = bt.strip_prefix('उ') {
            cands.push(format!("{bp}ो{s}"));
        } else if let Some(s) = bt.strip_prefix('इ') {
            cands.push(format!("{bp}े{s}"));
        }
    } else if bp.ends_with('ा') && (bt.starts_with('अ') || bt.starts_with('आ')) {
        let s = bt.strip_prefix('अ').or_else(|| bt.strip_prefix('आ')).unwrap();
        cands.push(format!("{bp}{s}"));
    } else if bp.ends_with('ि') || bp.ends_with('ी') {
        let p = bp.strip_suffix('ि').or_else(|| bp.strip_suffix('ी')).unwrap();
        if let Some(s) = bt.strip_prefix('अ') {
            cands.push(format!("{p}्य{s}"));
        } else if let Some(s) = bt.strip_prefix('आ') {
            cands.push(format!("{p}्या{s}"));
        } else if let Some(s) = bt.strip_prefix('उ') {
            cands.push(format!("{p}्यु{s}"));
        } else if let Some(s) = bt.strip_prefix('ऊ') {
            cands.push(format!("{p}्यू{s}"));
        }
    } else if bp.ends_with('ु') || bp.ends_with('ू') {
        let p = bp.strip_suffix('ु').or_else(|| bp.strip_suffix('ू')).unwrap();
        if let Some(s) = bt.strip_prefix('अ') {
            cands.push(format!("{p}्व{s}"));
        } else if let Some(s) = bt.strip_prefix('आ') {
            cands.push(format!("{p}्वा{s}"));
        }
    } else if let Some(p) = bp.strip_suffix('ः') {
        cands.push(format!("{p}र्{bt}"));
        cands.push(format!("{p}ो{bt}"));
        cands.push(format!("{p}स्{bt}"));
    }
    if let Some(p) = bp.strip_suffix("त्") {
        if let Some(s) = bt.strip_prefix('अ') {
            cands.push(format!("{p}त{s}"));
        }
    }
    let mut extra = Vec::new();
    for c in &cands {
        let cc = c.chars().count();
        if cc >= 4 {
            if let Some(p) = c.strip_suffix("म्") {
                extra.push(format!("{p}ं"));
            } else if let Some(p) = c.strip_suffix('ः') {
                extra.push(p.to_string());
            }
        }
    }
    cands.extend(extra);
    cands
}

pub fn repair_broken_splits_and_dropped_accents(
    markdown_text: &str,
    counter: Option<&VedicCorpusCounter>,
    corpus_tag: &str,
    restore_dropped_consensus: bool,
    sync_headers: bool,
    skip_js_includes: bool,
) -> (String, HashMap<String, usize>) {
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") {
        return (markdown_text.to_string(), HashMap::new());
    }
    let mut totals: HashMap<String, usize> = HashMap::new();
    let tables = RecoveryTables::from_counter(counter);
    let re_join_nl = Regex::new(r"-\s*\n\s*-").unwrap();
    let re_ws_danda = Regex::new(r"[\s।॥,;|\\]+").unwrap();

    let fmt_counts_word = |word: &str, ex_corp: &str, rule_hint: &str| -> String {
        let Some(vc) = counter else {
            return String::new();
        };
        let empty = HashMap::new();
        let entry = word_to_key_and_marks(word)
            .and_then(|km| tables.per_corpus.get(&km))
            .unwrap_or(&empty);
        format_recovery_corpus_counts(Some(vc), entry, word, ex_corp, rule_hint)
    };
    let clean_tail = |prov: &str| -> String {
        re_mula_rubber()
            .replace_all(prov, "")
            .trim()
            .trim_matches(|c| c == ' ' || c == ',')
            .to_string()
    };

    let process_lines = |lines: &[String],
                         mula_body: &str,
                         eff_corpus_tag: &str,
                         totals: &mut HashMap<String, usize>|
     -> Vec<String> {
        let mula_plain = strip_us(mula_body);
        let mula_plain_norm = mula_plain.replace('ँ', "ं");
        let mula_joined_norm = re_join_nl.replace_all(&mula_plain_norm, "").into_owned();
        let mula_words: Vec<String> = re_ws_danda
            .split(&mula_plain)
            .filter(|w| !w.is_empty())
            .map(|w| w.replace('ँ', "ं"))
            .collect();
        let mula_acc = !mula_body.is_empty() && (mula_body.contains(US_UDATTA) || mula_body.contains(US_SVARITA));

        let mk_bullet = |pref: &str, tok: &str, extra_rule: &str, trail: &str, prov_fb: &str| -> String {
            let cnt_s = fmt_counts_word(tok, eff_corpus_tag, extra_rule);
            let tail = if cnt_s.is_empty() { prov_fb } else { cnt_s.as_str() };
            let parts: Vec<&str> = [extra_rule, tail].into_iter().filter(|p| !p.is_empty()).collect();
            format!("{pref}{tok} ({}){trail}", parts.join(", "))
        };

        let mut out: Vec<String> = Vec::new();
        let mut i = 0usize;
        let n = lines.len();
        while i < n {
            let ln = &lines[i];
            let Some(m1) = re_full_bullet().captures(ln) else {
                out.push(ln.clone());
                i += 1;
                continue;
            };
            let pref1 = m1.get(1).unwrap().as_str();
            let tok1 = m1.get(2).unwrap().as_str();
            let ar1 = m1.get(3).map(|m| m.as_str()).unwrap_or("");
            let prov1 = m1.get(4).unwrap().as_str();
            let trail1 = m1.get(5).unwrap().as_str();
            let b1 = strip_us(tok1);

            let m2 = lines.get(i + 1).and_then(|l| re_full_bullet().captures(l));
            let m3 = lines.get(i + 2).and_then(|l| re_full_bullet().captures(l));
            let m4 = lines.get(i + 3).and_then(|l| re_full_bullet().captures(l));

            if let (Some(c2), Some(c3), Some(c4)) = (&m2, &m3, &m4) {
                if ar1.is_empty() && c2.get(3).is_none() && c3.get(3).is_none() && c4.get(3).is_none() {
                    let tok2 = c2.get(2).unwrap().as_str();
                    let tok3 = c3.get(2).unwrap().as_str();
                    let tok4 = c4.get(2).unwrap().as_str();
                    let b3 = strip_us(tok3);
                    let b4 = strip_us(tok4);
                    if (b1 == "संभृततमे" || b1 == "सम्भृततमे")
                        && tok2 == "अना᳓"
                        && b3 == "यक्ष्"
                        && b4 == "असे"
                        && mula_plain_norm.contains("तमेनायक्षसे")
                    {
                        if has_us_accents(tok1) {
                            out.push(mk_bullet(pref1, &format!("{tok1}न"), "तमप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४", trail1, ""));
                        } else {
                            out.push(format!("{pref1}{b1}न → **सं᳓भृततमेन** (स्वर-लोपः, तमप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४){trail1}"));
                        }
                        out.push(mk_bullet(c2.get(1).unwrap().as_str(), "आ᳓", "", c2.get(5).unwrap().as_str(), ""));
                        out.push(mk_bullet(c3.get(1).unwrap().as_str(), "यक्षसे", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", c3.get(5).unwrap().as_str(), ""));
                        *totals.entry("pair_fix_sambhrtamenayaksase".to_string()).or_insert(0) += 1;
                        i += 4;
                        continue;
                    }
                }
            }

            if let (Some(c2), Some(c3)) = (&m2, &m3) {
                if ar1.is_empty() && c2.get(3).is_none() && c3.get(3).is_none() {
                    let tok2 = c2.get(2).unwrap().as_str();
                    let tok3 = c3.get(2).unwrap().as_str();
                    let b2 = strip_us(tok2);
                    let b3 = strip_us(tok3);
                    let p2 = c2.get(1).unwrap().as_str();
                    let tr2 = c2.get(5).unwrap().as_str();
                    if b2 == "नुक्" && (b3 == "शात्यै" || b3 == "शात्याः") && (mula_plain_norm.contains("नुक्शात्य") || mula_plain_norm.contains("नुक्शात्या")) {
                        let new_w = if b3 == "शात्यै" { "अ᳓नु-ख्यात्यै" } else { "अ᳓नु-ख्यात्याः" };
                        if tok1 == "अ᳓" {
                            out.push(mk_bullet(pref1, new_w, "तत्पुरुषे तुल्यार्थ... पा॰ ६.२.२, मैत्रायणीये ख्य→क्श", trail1, "*TS*-16, *TB*-6"));
                            *totals.entry("pair_fix_anukhyatya".to_string()).or_insert(0) += 1;
                            i += 3;
                            continue;
                        }
                        if matches!(b1.as_str(), "एवा" | "नाम" | "या" | "यान") {
                            let first_w = match b1.as_str() {
                                "एवा" => "एव᳓",
                                "नाम" => "ना᳓म",
                                "यान" => "या᳓न्",
                                _ => tok1,
                            };
                            out.push(mk_bullet(pref1, first_w, "", trail1, &clean_tail(prov1)));
                            out.push(mk_bullet(p2, new_w, "तत्पुरुषे तुल्यार्थ... पा॰ ६.२.२, मैत्रायणीये ख्य→क्श", tr2, "*TS*-16, *TB*-6"));
                            *totals.entry("pair_fix_anukhyatya".to_string()).or_insert(0) += 1;
                            i += 3;
                            continue;
                        }
                    }
                    if tok1 == "अ᳓प" && b2 == "रिषिम्" && b3 == "चन्" && mula_plain_norm.contains("अपरिषिञ्चन्") {
                        out.push(mk_bullet(pref1, "अ᳓-परि-सिञ्चन्", "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२", trail1, ""));
                        *totals.entry("pair_fix_aparishincan".to_string()).or_insert(0) += 1;
                        i += 3;
                        continue;
                    }
                    if tok1 == "अ᳓ब" && b2 == "लीय" && b3 == "सीन्" && mula_plain_norm.contains("अबलीयसीं") {
                        out.push(mk_bullet(pref1, "अ᳓-बलीयसीम्", "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२", trail1, ""));
                        *totals.entry("pair_fix_abaliyasim".to_string()).or_insert(0) += 1;
                        i += 3;
                        continue;
                    }
                    if b1 == "सोम" && b2 == "गृह" && b3 == "पतयाः" && mula_plain_norm.contains("सोमगृहपतया") {
                        out.push(mk_bullet(pref1, "सो᳓म-गृहपतयः", "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१, लोपः शाकल्यस्य पा॰ ८.३.१९", trail1, ""));
                        *totals.entry("pair_fix_somagrhapatayah".to_string()).or_insert(0) += 1;
                        i += 3;
                        continue;
                    }
                    if tok1 == "प्र᳓" && b2 == "ब्रव" && b3 == "अमा" && mula_plain_norm.contains("प्रब्रवामा") {
                        out.push(ln.clone());
                        out.push(mk_bullet(p2, "ब्रवाम", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", tr2, ""));
                        *totals.entry("pair_fix_bravama".to_string()).or_insert(0) += 1;
                        i += 3;
                        continue;
                    }
                    if b1 == "उ" && b2 == "दइ" && tok3 == "अणी᳓यः" && (mula_plain_norm.contains("उदयणीय") || mula_plain_norm.contains("उदयनीय")) {
                        out.push(mk_bullet(pref1, "उत्-अयनी᳓यः", "अनीयर्, रिति पा॰ ६.१.२१७", trail1, ""));
                        *totals.entry("pair_fix_udayaniyah".to_string()).or_insert(0) += 1;
                        i += 3;
                        continue;
                    }
                    if tok1 == "प्र᳓" && b2 == "युछ्" && b3 == "असि" && (mula_plain_norm.contains("प्रयुछस्य") || mula_plain_norm.contains("प्रयुछसि")) {
                        out.push(ln.clone());
                        out.push(mk_bullet(p2, "युच्छसि", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", tr2, ""));
                        *totals.entry("pair_fix_yucchasi".to_string()).or_insert(0) += 1;
                        i += 3;
                        continue;
                    }
                    if b1 == "बल" && b2 == "गह्" && tok3 == "आ᳓" && mula_plain_norm.contains("बलगहा") {
                        out.push(mk_bullet(pref1, "बलग-हा᳓", "समासस्य पा॰ ६.१.२२३", trail1, ""));
                        *totals.entry("pair_fix_balagaha".to_string()).or_insert(0) += 1;
                        i += 3;
                        continue;
                    }
                }
            }

            if let Some(c2) = &m2 {
                if ar1.is_empty() && c2.get(3).is_none() {
                    let pref2 = c2.get(1).unwrap().as_str();
                    let tok2 = c2.get(2).unwrap().as_str();
                    let trail2 = c2.get(5).unwrap().as_str();
                    let b2 = strip_us(tok2);
                    if b1 == "पश्"
                        && matches!(tok2, "रु᳓म्" | "रु᳓षु" | "रु᳓भ्यः" | "रु᳓भिः" | "रु᳓न्" | "रुः᳓" | "रु᳓ष्")
                        && mula_plain_norm.contains("पश्रु")
                    {
                        let nw = if tok2 == "रु᳓ष्" {
                            "पशुः᳓".to_string()
                        } else {
                            let rest: String = tok2.chars().skip(1).collect();
                            format!("पशु{rest}")
                        };
                        let cand_p = mk_bullet(pref1, &nw, "", trail1, "");
                        if !cand_p.contains("()") && is_valid_recovered_bullet(&cand_p) {
                            out.push(cand_p);
                            *totals.entry("pair_fix_pashu".to_string()).or_insert(0) += 1;
                            i += 2;
                            continue;
                        }
                    }
                    if b1 == "अंश्" && tok2 == "रुः᳓" && mula_plain_norm.contains("अंश्रु") {
                        out.push(mk_bullet(pref1, "अंशुः᳓", "", trail1, ""));
                        *totals.entry("pair_fix_amshuh".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "अ᳓न्ता" && tok2 == "दे᳓वान्तम्" && mula_plain_norm.contains("न्तादेवान्त") {
                        out.push(mk_bullet(pref1, "अ᳓न्तात्", "", trail1, ""));
                        out.push(mk_bullet(pref2, "एव᳓", "", trail2, ""));
                        out.push(mk_bullet(pref2, "अ᳓न्तम्", "", trail2, ""));
                        *totals.entry("pair_fix_antadevantam".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "कवष्" && tok2 == "यः᳓" && mula_plain_norm.contains("कवष्यो") {
                        out.push(mk_bullet(pref1, "कवष्यः᳙", "", trail1, "तितः स्वरितम् पा॰ ६.१.१८५"));
                        *totals.entry("pair_fix_kavasyah".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "अ᳓व" && b2 == "कान्" && mula_plain_norm.contains("अवकान्") {
                        out.push(mk_bullet(pref1, "अ᳓वकान्", "", trail1, "*MW* ŚBr., *Lanman*"));
                        *totals.entry("pair_fix_avakan".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "बः" && tok2 == "स्वै᳙" && mula_plain_norm.contains("बर्स्वै") {
                        out.push(mk_bullet(pref1, "बर्स्वैः᳙", "", trail1, "*MW*, दयानन्द-पदपाठः बर्स्वैः᳙"));
                        *totals.entry("pair_fix_barsvaih".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "प्र᳓" && b2 == "मेतोः" && !has_us_accents(tok2) && mula_plain_norm.contains("प्रमेतो") {
                        out.push(mk_bullet(pref1, "प्र᳓-मेतोः", "तादौ च निति कृत्यतौ पा॰ ६.२.५०", trail1, ""));
                        *totals.entry("pair_fix_prametoh".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "न᳓मः" && b2 == "कृतम्" && !has_us_accents(tok2) && mula_plain_norm.contains("नमस्कृत") {
                        out.push(mk_bullet(pref1, "न᳓मस्-कृतम्", "गतिरनन्तरः पा॰ ६.२.४९", trail1, ""));
                        *totals.entry("pair_fix_namaskrtam".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "रङ्गि" && b2 == "रसाम्" && mula_plain_norm.contains("रङ्गिरसा") {
                        out.push(mk_bullet(pref1, "अ᳓ङ्गिरसाम्", "", trail1, ""));
                        *totals.entry("pair_fix_angirasam".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "त्र᳓" && b2 == "स्मात्" && mula_plain_norm.contains("त्रस्मा") {
                        out.push(mk_bullet(pref1, "त᳓स्मात्", "", trail1, ""));
                        *totals.entry("pair_fix_tasmat".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "नि᳓धू" && tok2 == "वे᳓त्" && (mula_plain_norm.contains("धूवेत") || mula_plain_norm.contains("धूवेद")) {
                        out.push(mk_bullet(pref1, "नि᳓", "", trail1, ""));
                        out.push(mk_bullet(pref2, "धूवेत्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail2, ""));
                        *totals.entry("pair_fix_dhuvet".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "शमी" && b2 == "ध्वम्" && mula_plain_norm.contains("शमीध्व") {
                        out.push(mk_bullet(pref1, "शमीध्वम्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1, ""));
                        *totals.entry("pair_fix_shamidhvam".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if (b1 == "ईडे" || b1 == "जिन्वे") && b2 == "थाम्" && mula_plain_norm.contains(&format!("{b1}था")) {
                        out.push(mk_bullet(pref1, &format!("{b1}थाम्"), "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1, ""));
                        *totals.entry("pair_fix_verb_tham".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "इछन्" && b2 == "ति" && (mula_plain_norm.contains("इछन्ति") || mula_plain_norm.contains("इच्छन्ति")) {
                        out.push(mk_bullet(pref1, "इच्छन्ति", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1, ""));
                        *totals.entry("pair_fix_icchanti".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "धव्" && (tok2 == "इ᳓षाम्" || tok2 == "इष्य᳙म्") && (mula_plain_norm.contains("धविष") || mula_plain_norm.contains("धविष्य")) {
                        let nw = if b2 == "इषाम्" { "हवि᳓षाम्" } else { "हविष्य᳙म्" };
                        out.push(mk_bullet(pref1, nw, "", trail1, ""));
                        *totals.entry("pair_fix_havis".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "दित्" && tok2 == "इवः᳓" && mula_plain_norm.contains("दिदिवः") {
                        out.push(mk_bullet(pref1, "दिदिवः᳓", "", trail1, "*RV*-3"));
                        *totals.entry("pair_fix_didivah".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "दध्" && b2 == "राः" && mula_plain_norm.contains("दध्रा") {
                        out.push(mk_bullet(pref1, "दध्रे", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, लोपः शाकल्यस्य पा॰ ८.३.१९", trail1, ""));
                        *totals.entry("pair_fix_dadhre".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "स्तिक्" && b2 == "नोति" && mula_plain_norm.contains("स्तिङ्नोति") {
                        out.push(mk_bullet(pref1, "स्तिघ्नोति", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1, ""));
                        *totals.entry("pair_fix_stighnoti".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "अ᳓त्य" && b2 == "नैत्" && mula_plain_norm.contains("त्यनैत्") {
                        out.push(mk_bullet(pref1, "अ᳓ति", "", trail1, ""));
                        out.push(mk_bullet(pref2, "अनैत्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail2, ""));
                        *totals.entry("pair_fix_atyanait".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "आ᳓" && b2 == "सीन्" && (mula_plain_norm.contains("आसीञ्") || mula_plain_norm.contains("आसीन्")) {
                        out.push(mk_bullet(pref1, "आ᳓सीत्", "", trail1, ""));
                        *totals.entry("pair_fix_asit".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "भुवनः" && !has_us_accents(tok1) && b2 == "पते" && (mula_plain_norm.contains("भुवनपते") || mula_plain_norm.contains("भुवनस्पते")) {
                        let nw_bp = if mula_plain_norm.contains("भुवनस्पते") { "भुवनस्-पते" } else { "भुवन-पते" };
                        out.push(mk_bullet(pref1, nw_bp, "अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९", trail1, ""));
                        *totals.entry("pair_fix_bhuvanapate".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if b1 == "क्" && b2 == "प्त्यै" && mula_plain_norm.contains("प्त्यै") {
                        out.push(mk_bullet(pref1, "कॢ᳓प्त्यै", "", trail1, ""));
                        *totals.entry("pair_fix_klpti".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if (tok1 == "क्लृ᳓प्" || tok1 == "कॢ᳓प्") && b2 == "तिः" && (mula_plain_norm.contains("क्लृप्ति") || mula_plain_norm.contains("कॢप्ति")) {
                        out.push(mk_bullet(pref1, "कॢ᳓प्तिः", "", trail1, "*TS*-1/10"));
                        *totals.entry("pair_fix_klpti".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if (b1 == "वषट्" || b1 == "छम्बट्")
                        && !has_us_accents(tok1)
                        && !prov1.contains("८.१.७१")
                        && has_us_accents(tok2)
                        && ["कर", "कुर्", "कृ", "अक"].iter().any(|p| b2.starts_with(p))
                    {
                        out.push(mk_bullet(pref1, tok1, "तिङि चोदात्तवति पा॰ ८.१.७१", trail1, &clean_tail(prov1)));
                        *totals.entry("gati_vashat_8171".to_string()).or_insert(0) += 1;
                        i += 1;
                        continue;
                    }
                    if b1 == "विक्" && tok2 == "शा᳓य" && mula_plain_norm.contains("विक्शाय") {
                        out.push(mk_bullet(pref1, "वि-ख्या᳓य", "ल्यप् लिति पा॰ ६.१.१९३, मैत्रायणीये ख्य→क्श", trail1, ""));
                        *totals.entry("pair_fix_vikhyaya".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }
                    if tok1 == "अ᳓व" && b2 == "रुद्धयै" && (mula_plain_norm.contains("वरुद्धयै") || mula_plain_norm.contains("वरुद्ध्यै")) {
                        out.push(mk_bullet(pref1, "अ᳓व-रुद्ध्यै", "", trail1, "तादौ च निति कृत्यतौ पा॰ ६.२.५०"));
                        *totals.entry("pair_fix_avaruddhyai".to_string()).or_insert(0) += 1;
                        i += 2;
                        continue;
                    }

                    let bp = b1.replace('-', "");
                    let bt = b2.replace('-', "");
                    if has_us_accents(tok1)
                        && !has_us_accents(tok2)
                        && !validator::find_unlicensed_unaccented_padas(&[lines[i + 1].trim().to_string()], false).is_empty()
                        && !UPASARGA_BARE_SET.contains(&bp.as_str())
                        && !UPASARGA_BARE_SET.contains(&bt.as_str())
                        && !safe_enclitic_8118().contains(bt.as_str())
                        && !safe_anvadesha_2432().contains(bt.as_str())
                        && !vedic_unlicensed_finite_verbs().contains(bt.as_str())
                        && !safe_unlic_vocatives().contains(bt.as_str())
                        && !is_unambiguous_vidyut_tinanta(&bt)
                        && bp != bt
                        && bp.chars().count() >= 2
                        && bt.chars().count() >= 2
                    {
                        let sandhi_cands = internal_sandhi_candidates(&bp, &bt);
                        if mula_words.iter().any(|mw| sandhi_cands.iter().any(|c| mw.contains(c))) {
                            let joined_tok = if b2 == "भ्य" {
                                format!("{tok1}भ्यः")
                            } else if b2 == "ष्टै" && b1 == "अनुदि" {
                                "अ᳓नु-दिष्टैः".to_string()
                            } else if b1 == "अवि" && b2 == "नष्टान्" {
                                "अ᳓-विनष्टान्".to_string()
                            } else if b1 == "अपरि" && b2 == "श्रित्य" {
                                "अ᳓-परि-श्रित्य".to_string()
                            } else if b1 == "स्वत्" && b2 == "अवद्भ्यः" {
                                "स्व᳓-तवद्भ्यः".to_string()
                            } else if b1 == "नम" && b2 == "ओक्तिम्" {
                                "न᳓मो-उक्तिम्".to_string()
                            } else if b2 == "अ-रत्निः" || b2 == "अरत्निः" {
                                format!("{tok1}-अरत्निः")
                            } else if b2 == "व्रतः" && bp.ends_with('ः') {
                                format!("{}र्-{tok2}", tok1.strip_suffix('ः').unwrap_or(tok1))
                            } else if b2 == "दश-कपालम्" && bp == "त्रयः" {
                                format!("{}ो-{tok2}", tok1.strip_suffix('ः').unwrap_or(tok1))
                            } else if ["तमम्", "तमाम्", "तमः", "तमा", "तरा", "तरम्", "तरः", "तिमम्", "माणेषु", "मानाय", "मानः", "मानाः", "मानम्", "माने", "मानस्य", "वन्तौ", "वन्तः", "वन्तम्", "णाम्", "नाम्", "भ्यः", "भ्याम्", "भिः", "ष्टा", "ष्ठा"].contains(&b2.as_str()) {
                                format!("{tok1}{}", if b2 == "तिमम्" { "तमम्" } else { bt.as_str() })
                            } else {
                                format!("{tok1}-{tok2}")
                            };
                            let joined_cnt = fmt_counts_word(&joined_tok, eff_corpus_tag, "");
                            if BROKEN_SPLIT_SUFFIXES.contains(&b2.as_str()) || !joined_cnt.is_empty() {
                                let rule_s = if !joined_cnt.is_empty() {
                                    ""
                                } else if ["तमम्", "तमाम्", "तमः", "तमा", "तरा", "तरम्", "तरः", "तिमम्", "णाम्", "नाम्", "भ्य", "भ्यः", "भ्याम्", "भिः"].contains(&b2.as_str()) {
                                    "अनुदात्तौ सुप्पितौ पा॰ ३.१.४"
                                } else if ["माणेषु", "मानाय", "मानः", "मानाः", "मानम्", "माने", "मानस्य"].contains(&b2.as_str()) {
                                    "शानच् पा॰ ३.२.१२४"
                                } else if ["वन्तौ", "वन्तः", "वन्तम्"].contains(&b2.as_str()) {
                                    "मतुप् पा॰ ५.२.९४"
                                } else if ["अ-रत्निः", "अरत्निः", "म्रदम्", "व्रतः", "दश-कपालम्"].contains(&b2.as_str()) {
                                    "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१"
                                } else if joined_tok.starts_with("अ᳓-") || joined_tok.starts_with("अ᳓न्-") {
                                    "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
                                } else if b2 == "ष्टै" {
                                    "गतिरनन्तरः पा॰ ६.२.४९"
                                } else {
                                    "बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२"
                                };
                                let cand_b = mk_bullet(pref1, &joined_tok, rule_s, trail1, "");
                                if is_valid_recovered_bullet(&cand_b) {
                                    out.push(cand_b);
                                    *totals.entry("mula_join_prev_cur".to_string()).or_insert(0) += 1;
                                    i += 2;
                                    continue;
                                }
                            }
                        }
                    }

                    if !has_us_accents(tok1)
                        && !validator::find_unlicensed_unaccented_padas(&[lines[i].trim().to_string()], false).is_empty()
                        && has_us_accents(tok2)
                        && !UPASARGA_BARE_SET.contains(&bp.as_str())
                        && !safe_enclitic_8118().contains(bp.as_str())
                        && !safe_anvadesha_2432().contains(bp.as_str())
                        && !vedic_unlicensed_finite_verbs().contains(bp.as_str())
                        && !safe_unlic_vocatives().contains(bp.as_str())
                        && !is_unambiguous_vidyut_tinanta(&bp)
                        && bp != bt
                        && bp.chars().count() >= 2
                        && bt.chars().count() >= 2
                    {
                        let sandhi_cands = internal_sandhi_candidates(&bp, &bt);
                        if mula_words.iter().any(|mw| sandhi_cands.iter().any(|c| mw.contains(c))) {
                            let joined_tok = if b1 == "ष्टु" {
                                format!("स्तु{tok2}")
                            } else if b1 == "षिञ्" {
                                format!("सिञ्{tok2}")
                            } else if b1 == "मरू" {
                                format!("मरु{tok2}")
                            } else {
                                format!("{tok1}-{tok2}")
                            };
                            let joined_cnt = fmt_counts_word(&joined_tok, eff_corpus_tag, "");
                            if BROKEN_SPLIT_PURVAPADAS.contains(&b1.as_str()) || !joined_cnt.is_empty() {
                                let rule_s = if !joined_cnt.is_empty() { "" } else { "समासस्य पा॰ ६.१.२२३" };
                                let cand_b = mk_bullet(pref1, &joined_tok, rule_s, trail1, "");
                                if is_valid_recovered_bullet(&cand_b) {
                                    out.push(cand_b);
                                    *totals.entry("mula_join_cur_next".to_string()).or_insert(0) += 1;
                                    i += 2;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }

            if ar1.is_empty() {
                if tok1 == "चास्मिं᳓ल्" && (mula_joined_norm.contains("चास्मिंल्") || mula_joined_norm.contains("अस्मिंल्")) {
                    out.push(mk_bullet(pref1, "च", "अनुदात्तम्, पा॰ ८.१.१८", trail1, ""));
                    out.push(mk_bullet(pref1, "अस्मि᳓न्", "तोरलि पा॰ ८.४.६०, फिषोऽन्त उदात्तः फि॰ १.१", trail1, ""));
                    *totals.entry("tok_fix_chasmin".to_string()).or_insert(0) += 1;
                    i += 1;
                    continue;
                }
                if b1 == "अवरून्द्धे" && (mula_plain_norm.contains("वरून्द्धे") || mula_plain_norm.contains("वरुन्द्धे")) {
                    out.push(mk_bullet(pref1, "अ᳓व", "", trail1, ""));
                    out.push(mk_bullet(pref1, "रुन्धे", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1, ""));
                    *totals.entry("tok_fix_avarundhe".to_string()).or_insert(0) += 1;
                    i += 1;
                    continue;
                }
                if b1 == "इत्युक्तम्" && mula_plain_norm.contains("इत्युक्तम्") {
                    out.push(mk_bullet(pref1, "इ᳓ति", "", trail1, ""));
                    out.push(mk_bullet(pref1, "उक्त᳓म्", "", trail1, ""));
                    *totals.entry("tok_fix_ityuktam".to_string()).or_insert(0) += 1;
                    i += 1;
                    continue;
                }
                if b1 == "नोदकेन" && mula_plain_norm.contains("नोदकेन") {
                    out.push(mk_bullet(pref1, "न᳓", "", trail1, ""));
                    out.push(mk_bullet(pref1, "उदके᳓न", "", trail1, ""));
                    *totals.entry("tok_fix_nodakena".to_string()).or_insert(0) += 1;
                    i += 1;
                    continue;
                }
                if b1 == "देवाञ्जनम्" && mula_plain_norm.contains("देवाञ्जनम") {
                    out.push(mk_bullet(pref1, "देवा᳓न्", "", trail1, ""));
                    out.push(mk_bullet(pref1, "ज᳓नम्", "", trail1, ""));
                    *totals.entry("tok_fix_devanjanam".to_string()).or_insert(0) += 1;
                    i += 1;
                    continue;
                }
                if (b1 == "अमावस्या" || b1 == "अमावस्याम्") && (mula_plain_norm.contains("अमावस्य") || prov1.contains("अनाम्नातम्")) {
                    let nw = if b1 == "अमावस्या" { "अमावास्या᳙" } else { "अमावास्या᳙म्" };
                    out.push(mk_bullet(pref1, nw, "", trail1, ""));
                    *totals.entry("tok_fix_amavasya".to_string()).or_insert(0) += 1;
                    i += 1;
                    continue;
                }
                if b1 == "मित्रा-वरुणै" && !has_us_accents(tok1) && mula_plain_norm.contains("मित्रावरुणा") {
                    out.push(mk_bullet(pref1, "मित्रा-वरुणौ", "अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९", trail1, ""));
                    *totals.entry("tok_fix_mitravaruna".to_string()).or_insert(0) += 1;
                    i += 1;
                    continue;
                }
            }

            out.push(ln.clone());
            i += 1;
        }

        let mut out2: Vec<String> = Vec::new();
        let mut prev_prov = String::new();
        for (idx, ln) in out.iter().enumerate() {
            let Some(m) = re_full_bullet().captures(ln) else {
                out2.push(ln.clone());
                prev_prov.clear();
                continue;
            };
            let pref = m.get(1).unwrap().as_str();
            let tok = m.get(2).unwrap().as_str();
            let ar = m.get(3).map(|mm| mm.as_str()).unwrap_or("");
            let prov = m.get(4).unwrap().as_str();
            let trail = m.get(5).unwrap().as_str();
            let bare = strip_us(tok).replace('-', "");
            if ar.is_empty()
                && !has_us_accents(tok)
                && !validator::find_unlicensed_unaccented_padas(&[ln.trim().to_string()], false).is_empty()
            {
                if prev_prov.contains("८.१.१९")
                    && (matches!(tok, "बृहतीः" | "देवीः" | "विश्व-शम्भुवः" | "मातरः")
                        || matches!(bare.as_str(), "बृहतीः" | "देवीः" | "विश्वशम्भुवः" | "मातरः"))
                {
                    let ct = clean_tail(prov);
                    let tail_s = if ct.is_empty() { String::new() } else { format!(", {ct}") };
                    let new_prov = format!("अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९{tail_s}");
                    out2.push(format!("{pref}{tok} ({new_prov}){trail}"));
                    *totals.entry("vocative_chain_8119".to_string()).or_insert(0) += 1;
                    prev_prov = new_prov;
                    continue;
                }
                if mula_acc {
                    if let Some(m_acc) = find_mula_accent_on_word(&bare, mula_body) {
                        if has_us_accents(&m_acc) {
                            if let Some((_, km_m)) = word_to_key_and_marks(&m_acc) {
                                let acc_tok = apply_marks_safe(tok, &km_m).unwrap_or(m_acc);
                                let cnt_s = fmt_counts_word(&acc_tok, eff_corpus_tag, "");
                                if !cnt_s.is_empty() {
                                    out2.push(format!("{pref}{acc_tok} ({cnt_s}){trail}"));
                                    *totals.entry("mula_present_accent_restored".to_string()).or_insert(0) += 1;
                                    prev_prov = cnt_s;
                                    continue;
                                }
                            }
                        }
                    }
                }
                if restore_dropped_consensus
                    && counter.is_some()
                    && !SKIP_CONSENSUS_DROP_RESTORE.contains(&bare.as_str())
                    && !SKIP_CONSENSUS_DROP_RESTORE.contains(&tok)
                    && !vedic_unlicensed_finite_verbs().contains(bare.as_str())
                    && !safe_unlic_vocatives().contains(bare.as_str())
                    && !is_unambiguous_vidyut_tinanta(&bare)
                    && !prev_prov.contains("८.१.१९")
                {
                    if let Some((k, _)) = word_to_key_and_marks(&bare) {
                        let acc_c = tables.major_acc.get(&k);
                        let ua = tables.major_unacc.get(&k).copied().unwrap_or(0);
                        let tot_acc: i64 = acc_c.map(|m| m.values().sum()).unwrap_or(0);
                        let tot = tot_acc + ua;
                        if tot_acc >= 3 && tot > 0 && (ua as f64 / tot as f64) < 0.05 {
                            if let Some((top_mks, top_n)) = acc_c.and_then(most_common_marks) {
                                if (top_n as f64 / tot_acc as f64) >= 0.92 {
                                    if let Some(new_tok) = apply_marks_safe(tok, &top_mks) {
                                        if has_us_accents(&new_tok) {
                                            let cnt_s = fmt_counts_word(&new_tok, eff_corpus_tag, "");
                                            if !cnt_s.is_empty() {
                                                if mula_acc {
                                                    let cand_arrow = format!("{pref}{tok} → **{new_tok}** (स्वर-लोपः, {cnt_s}){trail}");
                                                    let cand_plain = format!("{pref}{new_tok} ({cnt_s}){trail}");
                                                    let mut win = Vec::new();
                                                    if let Some(last) = out2.last() {
                                                        if last.trim().starts_with("- ") {
                                                            win.push(last.trim().to_string());
                                                        }
                                                    }
                                                    win.push(cand_arrow.trim().to_string());
                                                    if let Some(nxt) = out.get(idx + 1) {
                                                        if nxt.trim().starts_with("- ") {
                                                            win.push(nxt.trim().to_string());
                                                        }
                                                    }
                                                    let fake = validator::find_fake_sandhi_svara_arrows(&win, mula_body);
                                                    if fake.iter().any(|f| f.trim() == cand_arrow.trim()) {
                                                        out2.push(cand_plain);
                                                        *totals.entry("dropped_acc_plain_sandhi_ok".to_string()).or_insert(0) += 1;
                                                    } else {
                                                        out2.push(cand_arrow);
                                                        *totals.entry("dropped_acc_vyatyasta".to_string()).or_insert(0) += 1;
                                                    }
                                                } else {
                                                    out2.push(format!("{pref}{new_tok} ({cnt_s}){trail}"));
                                                    *totals.entry("dropped_acc_unacc_mula".to_string()).or_insert(0) += 1;
                                                }
                                                prev_prov = cnt_s;
                                                continue;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            out2.push(ln.clone());
            prev_prov = prov.to_string();
        }
        out2
    };

    let mut process_seg = |seg: &str| -> String {
        if !seg.contains("पद-पाठः (यान्त्रिकः") {
            return seg.to_string();
        }
        let all_leaves = md_curation::content_processor::details::common::parse_details(
            seg, None, false, false, false, true,
        )
        .unwrap_or_default();
        let cmap = md_curation::charmap::CharMap::new(seg);
        let mulas: Vec<(usize, usize, &str)> = all_leaves
            .iter()
            .filter(|m| m.title.starts_with("मूलम्"))
            .map(|m| (cmap.byte_index(m.start), cmap.byte_index(m.end), m.body_raw.as_str()))
            .collect();
        let pps: Vec<_> = all_leaves
            .iter()
            .filter(|m| m.title.starts_with("पद-पाठः (यान्त्रिकः"))
            .collect();
        if pps.is_empty() {
            return seg.to_string();
        }
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        for pm in pps {
            let pm_start = cmap.byte_index(pm.start);
            let mbody = mulas
                .iter()
                .rev()
                .find(|&&(_, me, _)| me <= pm_start && pm_start - me < 2500)
                .map(|&(_, _, mb)| mb)
                .unwrap_or("");
            let eff_corpus_tag = resolve_block_corpus_tag(&pm.title, corpus_tag);
            let lines: Vec<String> = pm.body_raw.split_inclusive('\n').map(str::to_string).collect();
            let new_lines = process_lines(&lines, mbody, &eff_corpus_tag, &mut totals);
            let new_body = new_lines.concat();
            if new_body != pm.body_raw {
                edits.push((
                    cmap.byte_index(pm.body_start),
                    cmap.byte_index(pm.close_start),
                    new_body,
                ));
            }
        }
        if edits.is_empty() {
            return seg.to_string();
        }
        edits.sort_by(|a, b| b.0.cmp(&a.0));
        let mut out_s = seg.to_string();
        for (a, b, repl) in edits {
            out_s.replace_range(a..b, &repl);
        }
        if sync_headers {
            let (t_sync, hdr_logs) = sync_padapatha_and_vp_summary_counts(&out_s, false, false);
            out_s = t_sync;
            if !hdr_logs.is_empty() {
                *totals.entry("headers_synced".to_string()).or_insert(0) += hdr_logs.len();
            }
        }
        out_s
    };

    let out = if skip_js_includes {
        transform_outside_includes(markdown_text, process_seg)
    } else {
        process_seg(markdown_text)
    };
    (out, totals)
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct PadapathaRepairStats {
    pub scanned: usize,
    pub modified: usize,
    pub rejected: usize,
    pub unbalanced_hits: usize,
    pub before_hard: usize,
    pub after_hard: usize,
    pub before_soft: usize,
    pub after_soft: usize,
    pub op_counts: HashMap<String, usize>,
    pub modified_files: Vec<String>,
    pub rejected_files: Vec<String>,
    pub refreshed_containers: Vec<String>,
    pub warnings: Vec<String>,
    pub diff_samples: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PadapathaRepairOptions {
    pub corpus_tag: String,
    pub prefill_roots: Vec<PathBuf>,
    pub hugo_base_dir: PathBuf,
    pub skip_js_includes: bool,
    pub validate_gate: bool,
    pub validate_modified_only: bool,
    pub dry_run: bool,
    pub max_diff_samples: usize,
    pub strip_colophons: bool,
    pub fix_broken_splits: bool,
    pub restore_dropped_consensus: bool,
    pub recover_provenance: bool,
    pub allow_vyatyasta_consensus: bool,
    pub allow_paninian_derivation: bool,
    pub fix_non_initial_vocatives: bool,
    pub fix_sandhi_leaks: bool,
    pub use_vidyut: bool,
}

impl Default for PadapathaRepairOptions {
    fn default() -> Self {
        Self {
            corpus_tag: String::new(),
            prefill_roots: Vec::new(),
            hugo_base_dir: PathBuf::from("/home/vvasuki/gitland/vishvAsa"),
            skip_js_includes: true,
            validate_gate: true,
            validate_modified_only: false,
            dry_run: false,
            max_diff_samples: 0,
            strip_colophons: true,
            fix_broken_splits: true,
            restore_dropped_consensus: true,
            recover_provenance: true,
            allow_vyatyasta_consensus: true,
            allow_paninian_derivation: true,
            fix_non_initial_vocatives: false,
            fix_sandhi_leaks: true,
            use_vidyut: true,
        }
    }
}

fn is_soft_validation_kind(kind: &str) -> bool {
    matches!(kind, "invalid_or_rubberstamp_provenance" | "unlicensed_anudatta")
}

fn count_padapatha_issues(markdown_text: &str) -> (usize, usize) {
    let issues = validator::validate_accented_markdown_auto(markdown_text);
    let mut hard = 0usize;
    let mut soft = 0usize;
    for iss in issues {
        if is_soft_validation_kind(&iss.kind) {
            soft += 1;
        } else {
            hard += 1;
        }
    }
    (hard, soft)
}

pub fn repair_padapatha_document(
    markdown_text: &str,
    counter: Option<&VedicCorpusCounter>,
    mut lexicon: Option<&mut UnifiedVedicLexicon>,
    path: &str,
    opts: &PadapathaRepairOptions,
    sync_headers: bool,
) -> (String, HashMap<String, usize>) {
    if !markdown_text.contains("पद-पाठः (यान्त्रिकः") {
        return (markdown_text.to_string(), HashMap::new());
    }
    let mut totals: HashMap<String, usize> = HashMap::new();
    let merge = |totals: &mut HashMap<String, usize>, st: HashMap<String, usize>| {
        for (k, v) in st {
            *totals.entry(k).or_insert(0) += v;
        }
    };
    let mut txt = markdown_text.to_string();

    if opts.strip_colophons {
        let (t2, st) = strip_scribal_colophons(&txt, opts.skip_js_includes);
        txt = t2;
        merge(&mut totals, st);
    }
    if opts.fix_broken_splits {
        let (t2, st) = repair_broken_splits_and_dropped_accents(
            &txt,
            counter,
            &opts.corpus_tag,
            opts.restore_dropped_consensus,
            false,
            opts.skip_js_includes,
        );
        txt = t2;
        merge(&mut totals, st);
    }
    let (t2, n_am) = repair_amredita_bullets(&txt, opts.skip_js_includes);
    txt = t2;
    if n_am > 0 {
        *totals.entry("amredita_813".to_string()).or_insert(0) += n_am as usize;
    }
    if let Some(vc) = counter {
        let (t2, n_sv) = repair_spurious_trailing_visarga(&txt, vc, &opts.corpus_tag, opts.skip_js_includes);
        txt = t2;
        if n_sv > 0 {
            *totals.entry("spurious_visarga".to_string()).or_insert(0) += n_sv;
        }
    }
    let (t2, n_ab) = if opts.use_vidyut {
        repair_abhinihita_te_svarita(&txt, opts.skip_js_includes, &is_unambiguous_vidyut_tinanta)
    } else {
        repair_abhinihita_te_svarita(&txt, opts.skip_js_includes, &|_| false)
    };
    txt = t2;
    if n_ab > 0 {
        *totals.entry("abhinihita_te".to_string()).or_insert(0) += n_ab as usize;
    }

    let empty = HashSet::new();
    let (t2, st) = repair_padapatha_markdown(
        &txt,
        path,
        &empty,
        &empty,
        opts.use_vidyut,
        opts.fix_non_initial_vocatives,
        opts.fix_sandhi_leaks,
        false,
        opts.skip_js_includes,
    );
    txt = t2;
    merge(&mut totals, st);

    if opts.recover_provenance {
        let (t2, st) = recover_padapatha_provenance(
            &txt,
            counter,
            lexicon.as_deref_mut(),
            &opts.corpus_tag,
            opts.allow_vyatyasta_consensus,
            opts.allow_paninian_derivation,
            false,
            opts.skip_js_includes,
        );
        txt = t2;
        merge(&mut totals, st);
    }

    if sync_headers && txt != markdown_text {
        let (t2, hdr_logs) = sync_padapatha_and_vp_summary_counts(&txt, opts.skip_js_includes, false);
        txt = t2;
        if !hdr_logs.is_empty() {
            *totals.entry("headers_synced".to_string()).or_insert(0) += hdr_logs.len();
        }
    }
    (txt, totals)
}

fn extract_line_diff_hunks(old_text: &str, new_text: &str, label: &str) -> Vec<String> {
    let old_lines: Vec<&str> = old_text.lines().collect();
    let new_lines: Vec<&str> = new_text.lines().collect();
    let mut hunks = Vec::new();
    let max_len = old_lines.len().max(new_lines.len());
    let mut i = 0usize;
    while i < max_len {
        let o = old_lines.get(i).copied();
        let n = new_lines.get(i).copied();
        if o != n {
            let mut hunk = vec![format!("[{label}] @@ -{},+{} @@", i + 1, i + 1)];
            if let Some(ol) = o {
                hunk.push(format!("-{ol}"));
            }
            if let Some(nl) = n {
                hunk.push(format!("+{nl}"));
            }
            hunks.push(hunk.join("\n"));
        }
        i += 1;
    }
    hunks
}

pub fn repair_padapatha_directories(
    root_dirs: &[PathBuf],
    counter: Option<&VedicCorpusCounter>,
    lexicon: Option<&mut UnifiedVedicLexicon>,
    opts: &PadapathaRepairOptions,
) -> PadapathaRepairStats {
    use rand::Rng;
    use rand::SeedableRng;

    let owned_vc;
    let vc = match counter {
        Some(c) => c,
        None => {
            owned_vc = VedicCorpusCounter::load_or_build(None, None, None, false);
            &owned_vc
        }
    };
    let mut owned_lex;
    let mut lex_opt = match lexicon {
        Some(l) => Some(l),
        None if opts.recover_provenance => {
            owned_lex = UnifiedVedicLexicon::load_or_build(false, false);
            Some(&mut owned_lex)
        }
        None => None,
    };

    let mut stats = PadapathaRepairStats::default();
    let mut rng = rand::rngs::StdRng::seed_from_u64(42);
    let mut hunks_seen = 0usize;
    let abs_roots: Vec<PathBuf> = root_dirs
        .iter()
        .map(|r| std::fs::canonicalize(r).unwrap_or_else(|_| r.clone()))
        .collect();
    let rel_label = |fp: &Path| -> String {
        for r in &abs_roots {
            if r.is_dir() {
                if let Ok(rel) = fp.strip_prefix(r) {
                    return rel.to_string_lossy().into_owned();
                }
            }
        }
        fp.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    };

    for fp in backfill::iter_markdown_files(root_dirs) {
        let Ok(txt) = std::fs::read_to_string(&fp) else {
            continue;
        };
        if !txt.contains("पद-पाठः (यान्त्रिकः") {
            continue;
        }
        let fp_str = fp.to_string_lossy().into_owned();
        stats.scanned += 1;
        let (mut b_hard, mut b_soft) = if opts.validate_gate && !opts.validate_modified_only {
            count_padapatha_issues(&txt)
        } else {
            (0, 0)
        };
        if opts.validate_gate && !opts.validate_modified_only {
            stats.before_hard += b_hard;
            stats.before_soft += b_soft;
        }
        let (updated, st) = repair_padapatha_document(
            &txt,
            Some(vc),
            lex_opt.as_deref_mut(),
            &fp_str,
            opts,
            true,
        );
        if updated == txt {
            stats.after_hard += b_hard;
            stats.after_soft += b_soft;
            continue;
        }
        if opts.validate_gate && opts.validate_modified_only {
            (b_hard, b_soft) = count_padapatha_issues(&txt);
            stats.before_hard += b_hard;
            stats.before_soft += b_soft;
        }
        let expected_drop = st.get("colophons_stripped").copied().unwrap_or(0) as i64;
        let (b_open, _) = backfill::count_details_tags(&txt);
        let (a_open, a_close) = backfill::count_details_tags(&updated);
        if !backfill::is_balanced_details(&updated) || a_open != a_close || a_open != b_open - expected_drop {
            stats.unbalanced_hits += 1;
            stats.rejected += 1;
            stats.rejected_files.push(fp_str.clone());
            stats.after_hard += b_hard;
            stats.after_soft += b_soft;
            stats.warnings.push(format!("UNBALANCED {fp_str} ({b_open} -> {a_open}/{a_close})"));
            continue;
        }
        if opts.validate_gate {
            let (a_hard, a_soft) = count_padapatha_issues(&updated);
            if a_hard > b_hard || a_soft > b_soft {
                stats.rejected += 1;
                stats.rejected_files.push(fp_str.clone());
                stats.after_hard += b_hard;
                stats.after_soft += b_soft;
                stats.warnings.push(format!(
                    "REGRESSION {fp_str}: hard {b_hard}->{a_hard}, soft {b_soft}->{a_soft}"
                ));
                continue;
            }
            stats.after_hard += a_hard;
            stats.after_soft += a_soft;
        }
        stats.modified += 1;
        stats.modified_files.push(fp_str.clone());
        for (k, v) in st {
            *stats.op_counts.entry(k).or_insert(0) += v;
        }
        if opts.max_diff_samples > 0 {
            for hunk in extract_line_diff_hunks(&txt, &updated, &rel_label(&fp)) {
                hunks_seen += 1;
                if stats.diff_samples.len() < opts.max_diff_samples {
                    stats.diff_samples.push(hunk);
                } else {
                    let j = rng.random_range(0..hunks_seen);
                    if j < opts.max_diff_samples {
                        stats.diff_samples[j] = hunk;
                    }
                }
            }
        }
        if !opts.dry_run {
            if let Err(e) = std::fs::write(&fp, &updated) {
                stats.warnings.push(format!("WRITE FAILED {fp_str}: {e}"));
            }
        }
    }

    if !opts.prefill_roots.is_empty() && !stats.modified_files.is_empty() && !opts.dry_run {
        let p_roots: Vec<String> = opts.prefill_roots.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let h_base = opts.hugo_base_dir.to_string_lossy().into_owned();
        if let Ok(refreshed) = md_curation::content_processor::include::transformer::surgical_prefill_transitive(
            &p_roots,
            &stats.modified_files,
            &h_base,
            &[],
            true,
            true,
            true,
            16,
            false,
        ) {
            let mut v: Vec<String> = refreshed.into_iter().collect();
            v.sort();
            stats.refreshed_containers = v;
        }
    }
    stats
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_us() {
        assert_eq!(strip_us("अग्नि᳓म्"), "अग्निम्");
        assert_eq!(strip_us("स्व᳙र"), "स्वर");
    }

    #[test]
    fn test_find_mula_accent_on_word() {
        assert_eq!(find_mula_accent_on_word("अग्निम्", "सः᳓ अ᳙ग्निम्᳓ ईळे"), Some("अग्नि᳓म्".to_string()));
        assert_eq!(find_mula_accent_on_word("भागम्", "भागं᳓ देवाः᳓"), Some("भाग᳓म्".to_string()));
        assert_eq!(find_mula_accent_on_word("नहि", "न हि"), None);
    }

    #[test]
    fn test_repair_asya_tinanta_misapplied() {
        let md = "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- इद᳓म् (*TS*-10)\n- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-100)\n- वि᳓ (*TS*-379)\n- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-3)\n- एषाम् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-37)\n</details>\n";
        let (out, cnt) = repair_asya_tinanta_misapplied(md, true);
        assert_eq!(cnt, 2);
        assert!(out.contains("- अस्य (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, *TS*-100)"));
        assert!(out.contains("- एषाम् (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, *TS*-37)"));
        assert!(out.contains("- वि᳓ (*TS*-379)\n- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-3)"));
    }

    #[test]
    fn test_repair_sandhi_leaks() {
        let md = "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- णः (*TS*-4)\n- अस्मिं᳓ल् (मूल-पाठः)\n</details>\n";
        let (out, cnt) = repair_sandhi_leaks(md, true);
        assert_eq!(cnt, 2);
        assert!(out.contains("- नः (अनुदात्तम्, पा॰ ८.१.१८, णत्वम् पा॰ ८.४.२७, *TS*-4)"));
        assert!(out.contains("- अस्मि᳓न् (तोरलि पा॰ ८.४.६०, *TS*-112/965, *RV*-110/1247)"));
    }

    #[test]
    fn test_repair_amredita_bullets() {
        let md = "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- रूपे᳓ण (*TS*-20)\n- रूपेण (मूल-पाठः)\n</details>\n";
        let (out, cnt) = repair_amredita_bullets(md, true);
        assert_eq!(cnt, 1);
        assert!(out.contains("द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३"));
    }

    #[test]
    fn test_repair_resnick_split_compounds() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ०१ (1/3 व्यत्यस्त-स्वराः)</summary>\n\n",
            "[[पद्म|प᳓द्म]] माला᳓यै स्वा᳓हा ।\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n",
            "<details><summary>मूलम् - Resnick</summary>\n\nपद्ममालायै स्वाहा\n</details>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - 1/3 व्यत्यस्त-स्वराः)</summary>\n\n",
            "- पद्म → **प᳓द्म** (*MW*)\n",
            "- माला᳓यै (*MW*)\n",
            "- स्वा᳓हा (*TS*-875)\n",
            "</details>\n</details>\n"
        );
        let (out, cnt) = repair_resnick_split_compounds(md, true);
        assert_eq!(cnt, 1);
        assert!(out.contains("- पद्म-माला᳓यै (समासस्य पा॰ ६.१.२२३)"));
        assert!(out.contains("पद्म-माला᳓यै स्वा᳓हा ।"));
        assert!(out.contains("<summary>पद-पाठः (यान्त्रिकः)</summary>"));
        assert!(out.contains("<summary>विश्वास-प्रस्तुतिः - ०१</summary>"));
    }

    #[test]
    fn test_repair_avahayami_misplits() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ०३ (1/5 व्यत्यस्त-स्वराः)</summary>\n\n",
            "[[ब्रह्मा᳓ण|ब्र᳓ह्मा᳓ण]] मा᳓वाहयामि ।\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n",
            "<details><summary>मूलम् - १९४५</summary>\n\nब्र॒ह्माण॒ मावा॑हयामि ।\n</details>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - 1/5 व्यत्यस्त-स्वराः)</summary>\n\n",
            "- ब्रह्म → **ब्र᳓ह्म** (*TS*-70/157)\n",
            "- अ᳓ण (*SB-M*-1)\n",
            "- मा᳓ (*TS*-205)\n",
            "- अ᳓व (*TS*-497)\n",
            "- आहयामि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n",
            "</details>\n</details>\n"
        );
        let (out, cnt) = repair_avahayami_misplits(md, true);
        assert_eq!(cnt, 1);
        assert!(out.contains("- ब्रह्मा᳓णम् (*TS*-1/23"));
        assert!(out.contains("- आ᳓ (*TS*-1105"));
        assert!(out.contains("- वाहयामि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)"));
        assert!(out.contains("ब्रह्मा᳓ण मा᳓वाहयामि ।"));
        assert!(out.contains("<summary>पद-पाठः (यान्त्रिकः)</summary>"));
    }

    #[test]
    fn test_repair_ya_svaha_misplits() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ०१ (2/6 व्यत्यस्त-स्वराः)</summary>\n\n",
            "मौ᳓ळिमाला [[यैस्वा᳓हा|यै᳓स्वा᳓हा]] ।\n",
            "[[रत्ना᳓|र᳓त्ना]] यस्वा᳓हा ।\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - 2/6 व्यत्यस्त-स्वराः)</summary>\n\n",
            "- मौ᳓ळिमाला (तद्धितः पा॰ ६.१.१९७)\n",
            "- यैः → **यैः᳓** (*TS*-0/3399)\n",
            "- वा᳓हा (*TS*-0/1)\n",
            "- रत्ना᳓ → **र᳓त्ना** (*TS*-2/6)\n",
            "- यः (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, *TS*-3)\n",
            "- वा᳓हा (*TS*-0/1)\n",
            "</details>\n</details>\n"
        );
        let (out, cnt) = repair_ya_svaha_misplits(md, true);
        assert_eq!(cnt, 2);
        assert!(out.contains("- मौ᳓ळिमालायै (तद्धितः पा॰ ६.१.१९७)"));
        assert!(out.contains("- रत्ना᳓य → **र᳓त्नाय** (चतुर्थ्यन्तम्, प्रातिपदिक-स्वरः)"));
        assert!(out.contains("मौ᳓ळिमालायै स्वा᳓हा ।"));
        assert!(out.contains("[[रत्ना᳓य|र᳓त्नाय]] स्वा᳓हा ।"));
        assert!(out.contains("<summary>पद-पाठः (यान्त्रिकः - 1/4 व्यत्यस्त-स्वराः)</summary>"));
        assert!(out.contains("<summary>विश्वास-प्रस्तुतिः - ०१ (1/4 व्यत्यस्त-स्वराः)</summary>"));
    }

    #[test]
    fn test_repair_avahayami_four_bullet_split() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ०५</summary>\n\n",
            "विश्व᳓ मा᳓वाह यामि᳓ ।\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- विश्व᳓ (*MS*-1)\n",
            "- मा᳓ (*TS*-205)\n",
            "- अ᳓व (*TS*-497)\n",
            "- आह (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n",
            "- यामि᳓ (*VS-M*-2)\n",
            "</details>\n</details>\n"
        );
        let (out, cnt) = repair_avahayami_misplits(md, true);
        assert_eq!(cnt, 1);
        assert!(out.contains("- विश्व᳓म् (द्वितीयान्तम्, प्रातिपदिक-स्वरः)"));
        assert!(out.contains("- आ᳓ (*TS*-1105"));
        assert!(out.contains("- वाहयामि᳓ → **वाहयामि** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)"));
        assert!(out.contains("<summary>पद-पाठः (यान्त्रिकः - 1/3 व्यत्यस्त-स्वराः)</summary>"));
    }

    #[test]
    fn test_repair_resnick_prefix_sandhi_and_boundary_safety() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ०१ (2/5 व्यत्यस्त-स्वराः)</summary>\n\n",
            "[[धर्मसूनु|ध᳓र्मसूनु]] के᳓भ्यः [[द्वि|द्वि᳓]] भ्रा᳓जमानः ।\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n",
            "<details><summary>मूलम् - Resnick</summary>\n\nधर्मसूनुकेभ्यस्स्वाहा अर्णवाद्विभ्राजमानः\n</details>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - 2/5 व्यत्यस्त-स्वराः)</summary>\n\n",
            "- धर्मसूनु → **ध᳓र्मसूनु** (*MW*)\n",
            "- के᳓भ्यः (*MW*)\n",
            "- द्वि → **द्वि᳓** (*TS*-1)\n",
            "- भ्रा᳓जमानः (*TS*-1)\n",
            "- स्वा᳓हा (*TS*-875)\n",
            "</details>\n</details>\n"
        );
        let (out, cnt) = repair_resnick_split_compounds(md, true);
        assert_eq!(cnt, 1);
        assert!(out.contains("- धर्मसूनुके᳓भ्यः (प्रत्ययस्वरः पा॰ ३.१.३)"));
        // Must NOT merge अर्णवाद् + विभ्राजमानः into द्वि-भ्रा᳓जमानः
        assert!(out.contains("- द्वि → **द्वि᳓** (*TS*-1)"));
    }

    #[test]
    fn test_repair_vaikhanasa_sandhi_misplits() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ०१ (4/13 व्यत्यस्त-स्वराः)</summary>\n\n",
            "[[अदि|अ᳓दि]] ते᳓ [[दग्नि᳓र्भूता᳓ना|द᳓ग्निर्भूताना]] [[मृताषा᳓ट्|मृता᳓षा᳓ट्]] [[त्राता᳓र|त्रा᳓ता᳓र]] मि᳓न्द्रम् [[सु᳓वरा|सु᳓व᳓रा]] दित्या᳓य ।\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - 4/13 व्यत्यस्त-स्वराः)</summary>\n\n",
            "- अदि → **अ᳓दि** (*MS*-2/29)\n",
            "- ते᳓ (*TS*-451)\n",
            "- त्व᳓ (*TS*-171)\n",
            "- दग्नि᳓र्भूता᳓ना → **द᳓ग्निर्भूताना** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)\n",
            "- मृता → **मृता᳓** (*TS*-1/5)\n",
            "- षा᳓ट् (*RV*-1)\n",
            "- त्रा → **त्रा᳓** (*RV*-2)\n",
            "- ता᳓र (*RV*-1)\n",
            "- मि᳓न् (फिषोऽन्त उदात्तः फि॰ १.१)\n",
            "- द्रम् (*MS*)\n",
            "- सु᳓ (*TS*-24)\n",
            "- वरा → **व᳓रा** (*TS*-1/45)\n",
            "- दित्या᳓य (फिषोऽन्त उदात्तः फि॰ १.१)\n",
            "</details>\n</details>\n"
        );
        let (out, cnt) = repair_vaikhanasa_sandhi_misplits(md, true);
        assert_eq!(cnt, 4);
        assert!(out.contains("- अदिते᳓ → **अ᳓दिते** (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८"));
        assert!(out.contains("- त्व᳓त् (*TS*-6/313"));
        assert!(out.contains("- अग्निः᳓ (*TS*-403/1199"));
        assert!(out.contains("- भूता᳓नाम् (*TS*-14/162"));
        assert!(out.contains("- ऋता-षा᳓ट् (*TS*-1"));
        assert!(out.contains("- त्राता᳓रम् (*TS*-2/5"));
        assert!(out.contains("- इ᳓न्द्रम् (*TS*-120/497"));
        assert!(out.contains("- सु᳓वः (*TS*-67"));
        assert!(out.contains("- आदित्या᳓य (*TS*-11/195"));
        assert!(out.contains("[[अदिते᳓|अ᳓दिते]] दग्नि᳓र्भूता᳓ना मृताषा᳓ट् त्राता᳓र मि᳓न्द्रम् सु᳓वरा दित्या᳓य ।"));
        assert!(out.contains("<summary>पद-पाठः (यान्त्रिकः - 1/9 व्यत्यस्त-स्वराः)</summary>"));
        // Verify idempotency
        let (out2, cnt2) = repair_vaikhanasa_sandhi_misplits(&out, true);
        assert_eq!(cnt2, 0);
        assert_eq!(out2, out);
    }

    #[test]
    fn test_repair_bhyas_and_accusative_8119() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ०१ (1/6 व्यत्यस्त-स्वराः)</summary>\n\n",
            "भूते᳓ भ्यस्स्वा᳓हा । [[देव᳓ता᳓|देव᳓ता]] भ्यस्स्वा᳓हा । देव मा᳓वाहयामि ।\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - 1/6 व्यत्यस्त-स्वराः)</summary>\n\n",
            "- भूते᳓ (*TS*-5)\n",
            "- भ्यस् (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n",
            "- स्वा᳓हा (*TS*-875)\n",
            "- देव᳓ता᳓ → **देव᳓ता** (अनेकोदात्त-दोषः पा॰ ६.१.१५८, *TS*-80)\n",
            "- भ्यस् (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n",
            "- स्वा᳓हा (*TS*-875)\n",
            "- देवम् (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n",
            "- आ᳓ (*TS*-1105)\n",
            "- वाहयामि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n",
            "</details>\n</details>\n"
        );
        let (out1, c1) = repair_bhyas_misplits(md, true);
        assert_eq!(c1, 2);
        assert!(out1.contains("- भूते᳓भ्यः (चतुर्थ्यन्तम्, प्रातिपदिक-स्वरः)"));
        assert!(out1.contains("- देव᳓ता᳓भ्यः → **देव᳓ताभ्यः** (अनेकोदात्त-दोषः पा॰ ६.१.१५८)"));
        assert!(out1.contains("भूते᳓भ्यः स्वा᳓हा । [[देव᳓ता᳓भ्यः|देव᳓ताभ्यः]] स्वा᳓हा ।"));
        assert!(out1.contains("<summary>पद-पाठः (यान्त्रिकः - 1/7 व्यत्यस्त-स्वराः)</summary>"));

        let (out2, c2) = repair_accusative_8119_before_avahayami(&out1, true);
        assert_eq!(c2, 1);
        assert!(out2.contains("- देवम् (द्वितीयान्तम्, प्रातिपदिक-स्वरः)"));
        let (_, c3) = repair_accusative_8119_before_avahayami(&out2, true);
        assert_eq!(c3, 0);
    }

    #[test]
    fn test_strip_scribal_colophons_and_abhinihita_and_spurious_visarga() {
        let md_col = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः - ऋक् (यन्त्र-स्वरः)</summary>\n\n",
            "इ᳓ति श्री-यजु᳓षि काठके चरकशाखायां प्रथ᳓मं स्थानक᳓म् समाप्त᳓म् ॥\n",
            "</details>\n\n",
            "<details><summary>सर्वाष् टीकाः</summary>\n\n",
            "<details><summary>मूलम्</summary>\n\n",
            "इति श्रीयजुषि काठके चरकशाखायां प्रथमं स्थानकं समाप्तम् ॥\n",
            "</details>\n\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- इ᳓ति (*TS*-1796)\n",
            "</details>\n</details>\n"
        );
        let (out_c, st_c) = strip_scribal_colophons(md_col, true);
        assert_eq!(st_c.get("colophons_stripped").copied(), Some(1));
        assert!(!out_c.contains("- इ᳓ति (*TS*-1796)"));
        let (out_c2, st_c2) = strip_scribal_colophons(&out_c, true);
        assert_eq!(out_c2, out_c);
        assert!(st_c2.is_empty());

        let md_ab = concat!(
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- ते (अनुदात्तम्, पा॰ ८.१.१८, *TS*-541)\n",
            "- अ᳙ब्रुवन् (मूल-पाठः)\n",
            "- ते (अनुदात्तम्, पा॰ ८.१.१८, *TS*-541)\n",
            "- अ᳙स्मै (*TS*-100)\n",
            "</details>\n"
        );
        let (out_a, cnt_a) = repair_abhinihita_te_svarita(md_ab, true, &|_| false);
        assert_eq!(cnt_a, 2);
        assert!(out_a.contains("- अब्रुवन् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८"));
        assert!(out_a.contains("- अस्मै (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, *TS*-100)"));

        let mut vc = VedicCorpusCounter::new();
        vc.add("TS", "इन्द्राय", &vec!["U".into(), "".into(), "".into()], 100, "exact");
        vc.add("RV", "इन्द्राय", &vec!["U".into(), "".into(), "".into()], 100, "exact");
        vc.add("TS", "देवाः", &vec!["".into(), "U".into()], 10, "exact");
        vc.finalize_secondary_tables();
        let md_v = concat!(
            "<details><summary>मूलम्</summary>\n\nइ᳓न्द्राय देवा᳓ः स्वा᳓हा\n</details>\n\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- इ᳓न्द्रायः (मूल-पाठः)\n",
            "- देवा᳓ः (मूल-पाठः)\n",
            "</details>\n"
        );
        let (out_v, cnt_v) = repair_spurious_trailing_visarga(md_v, &vc, "MS", true);
        assert_eq!(cnt_v, 1);
        assert!(out_v.contains("- इ᳓न्द्राय (*TS*-100, *RV*-100)"));
        assert!(out_v.contains("- देवा᳓ः (मूल-पाठः)"));
    }

    #[test]
    fn test_recover_padapatha_provenance_and_broken_splits_and_pipeline() {
        let mut vc = VedicCorpusCounter::new();
        vc.add("TS", "पुनः", &vec!["U".into(), "".into()], 111, "exact");
        vc.add("RV", "पुनः", &vec!["U".into(), "".into()], 93, "exact");
        vc.add("TS", "अग्निम्", &vec!["".into(), "U".into()], 90, "exact");
        vc.add("RV", "अग्निम्", &vec!["".into(), "U".into()], 200, "exact");
        vc.finalize_secondary_tables();

        let md = concat!(
            "<details><summary>मूलम्</summary>\n\n",
            "पुनः᳓ हातव्या द्रढिम्नः शिथिलत्वायाभिचरणीयाम् उपहूय᳓मानायाम्\n",
            "</details>\n\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- पुनः᳓ (मूल-पाठः)\n",
            "- हा᳓तव्या (अनाम्नातम् (अनुमानम्))\n",
            "- द्र᳓ढिम्नः (अनाम्नातम् (अनुमानम्))\n",
            "- शि᳓थिलत्वाय (अनाम्नातम् (अनुमानम्))\n",
            "- अ᳓भिचरणीयाम् (अनाम्नातम् (अनुमानम्))\n",
            "- उप-हूय᳓मानायाम् (मूल-पाठः)\n",
            "</details>\n"
        );
        let (out, stats) = recover_padapatha_provenance(md, Some(&vc), None, "KS", true, true, true, true);
        assert_eq!(stats.get("mula_vyat_consensus").copied(), Some(1));
        assert_eq!(stats.get("guess_specific_panini").copied(), Some(4));
        assert_eq!(stats.get("mula_specific_panini").copied(), Some(1));
        assert!(out.contains("- पुनः᳓ → **पु᳓नः** (स्वर-व्यत्ययः, *TS*-111, *RV*-93)"));
        assert!(out.contains("- हातव्या᳙ (तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५)"));
        assert!(out.contains("- द्रढिम्नः᳓ (इमनिच् पा॰ ५.१.१२२, विभक्तिस्वरः पा॰ ६.१.१७१)"));
        assert!(out.contains("- शिथिलत्वा᳓य (त्व, प्रत्ययस्वरः पा॰ ३.१.३)"));
        assert!(out.contains("- अभिचरणी᳓याम् (अनीयर्, रिति पा॰ ६.१.२१७)"));
        assert!(out.contains("- उप-हूय᳓मानायाम् (यक् पा॰ ३.१.६७, पा॰ ३.१.३)"));
        assert!(out.contains("<summary>पद-पाठः (यान्त्रिकः - 1/6 व्यत्यस्त-स्वराः)</summary>"));
        assert!(validator::validate_accented_markdown_auto(&out).is_empty());

        let md_sp = concat!(
            "<details><summary>मूलम्</summary>\n\n",
            "दशारत्निः अ᳙ग्निम्᳓\n",
            "</details>\n\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n",
            "- द᳓श (*TS*-35)\n",
            "- अ-रत्निः (मूल-पाठः)\n",
            "- अग्निम् (मूल-पाठः)\n",
            "</details>\n"
        );
        let (out_sp, st_sp) = repair_broken_splits_and_dropped_accents(md_sp, Some(&vc), "MS", true, true, true);
        assert!(out_sp.contains("- द᳓श-अरत्निः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)"));
        assert!(out_sp.contains("- अग्नि᳓म् (*TS*-90, *RV*-200)"));
        assert_eq!(st_sp.get("mula_present_accent_restored").copied(), Some(1));
    }
}
