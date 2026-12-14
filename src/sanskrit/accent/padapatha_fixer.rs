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
}
