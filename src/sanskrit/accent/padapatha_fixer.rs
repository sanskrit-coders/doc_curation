//! Port of `doc_curation.sanskrit.accent.padapatha_fixer` (mechanical core).
//!
//! Conservative bulk padapāṭha repair helpers. Pure/regex repair logic is here;
//! orchestrators that need Python-only counters/lexicons/vidyut.kosha or heavy
//! corpus IO stay Python-primary in the shell (documented seams).

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::sanskrit::accent::reconciler::{
    bare_devanagari, find_js_include_spans, has_us_accents, US_SVARITA, US_UDATTA,
};
use crate::sanskrit::accent::validator;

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
}
