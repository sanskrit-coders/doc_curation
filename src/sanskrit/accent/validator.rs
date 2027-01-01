//! Port of `doc_curation.sanskrit.accent.validator`.
//! Validators for US/classical Vedic accent notation, ``पद-पाठः (यान्त्रिकः)`` blocks,
//! and ``विश्वास-प्रस्तुतिः`` integrity.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

use crate::sanskrit::accent::reconciler::{
    bare_devanagari, extract_vp_pieces, flatten_pp_syllables, has_us_accents,
    map_pp_to_vp_syllables, merged_valid_marks, parse_padapatha_items, parse_padapatha_header,
    pp_member_starts, syllables_with_marks, split_padapatha_line_comment, find_js_include_spans,
    sanitize_us_accents, get_inherited_padapatha_source, US_UDATTA, US_SVARITA,
};
use crate::sanskrit::accent::sandhi_check::word_to_slp_options;

pub const LINE_BREAK_PAUSES: &str = r"[।॥,;]+";

pub const VALID_ANUDATTA_RULE_TAGS: &[&str] = &[
  "८.१.२८","८.१.१८","८.१.१९","८.१.२०","८.१.२१","८.१.२२","८.१.२३","८.१.३","८.१.७०","८.१.७१",
  "२.४.३२","२.४.३४","६.१.१९१","सर्वस्य सुपि","सर्वानुदात्त","स्वरव्यत्यय",
];

pub fn upasarga_prefixes() -> &'static Vec<&'static str> {
    static V: OnceLock<Vec<&'static str>> = OnceLock::new();
    V.get_or_init(|| vec![
        "परा","अप","सम्","सं","अनु","अव","निस्","निर्","दुस्","दुर्","अधि","अपि","अति","उत्","उद्","अभि","प्रति","परि","उप","प्र","सु","नि","वि","आ",
        "सम","समा","समि","समी","समु","समू","समृ","समे","समै","समो","उद","उदा","उदि","उदी","उदु","उदे","उदै","निर","निरा","निरि","निरु","निरे","दुर","दुरा","दुरु",
        "सँ","सङ्","सञ्","सण्","सन्","सम्ब","सम्भ","सम्म","उच्च","उच्छ","उज्ज","उड्ड","उत्त","उन्न","उल्ल","निष","निश्","निः","दुष","दुश्","दुः",
        "अन्व","अन्वा","अन्वि","अन्वी","अन्वे","अध्य","अध्या","अध्यु","अध्ये","अप्य","अत्य","अत्या","अभ्य","अभ्या","अभ्यु","अभ्ये","प्रत्य","प्रत्या","प्रत्यु","पर्य","पर्या","पर्यु","न्य","न्या","न्यु","व्य","व्या","व्यु","व्यू","व्ये",
        "प्रे","प्रै","प्रो","परे","परै","अपे","अपै","अवे","अवै","उपे","उपै","अधी","अती","अभी","प्रती","परी",
    ])
}

pub fn simplex_tinanta_allowlist() -> &'static HashSet<&'static str> {
    static V: OnceLock<HashSet<&'static str>> = OnceLock::new();
    V.get_or_init(|| {
        [
            "विक्थाः",
            "आजन्त",
            "अजनयः",
            "अवाः",
            "विद्युः",
            "विद्रे",
            "विजते",
            "सुवाति",
            "सुवासि",
            "सुवानि",
            "सुवति",
            "सुवन्ति",
            "सुवतु",
            "सुवन्तु",
            "सुवताम्",
            "सुवन्ताम्",
            "अतिरतम्",
            "आनश",
            "विहि",
            "वित्से",
            "ततनः",
            "रिषण्यः",
            "दुवस्य",
            "अभवत्",
            "अभिनत्",
            "अगृभ्णाम्",
            "अपस्पृधेथाम्",
            "अदत्ताम्",
            "अशपत्",
            "अगतम्",
            "अगतः",
            "अजानि",
            "अभूत्",
            "अभुवन्",
            "अब्रुवन्",
            "अवर्तत",
            "अववर्तिन्",
            "अववृत्रन्",
            "अशृणवत्",
            "अपश्यत्",
            "अपृणात्",
            "अप्राः",
            "अवसन्",
            "अवहन्",
            "अवयन्",
            "अवाक्षुः",
            "आशत",
            "अवित्सि",
            "अविन्दन्",
            "अवृणोत्",
            "अवृञ्जन्",
            "असृजत",
            "अजायत",
            "अतिष्ठत्",
            "अतिरम्",
            "असन्",
            "असि",
            "अस्मि",
            "अस्ति",
            "अस्तु",
            "अगात्",
            "अगन्",
            "अद्मि",
            "आद्मि",
            "आदयत",
            "अवधोत्",
            "अपिपत",
            "आशन्",
            "आमते",
            "आर्त",
            "अवतु",
            "अवन्तु",
            "अवतात्",
            "अवमीत्",
            "अहोष्यः",
            "अव्यथन्",
            "आः",
            "आवाः",
            "आसीत्",
            "आसीत",
            "आध्वम्",
            "आसते",
            "आसन्",
            "आस्ते",
            "आसताम्",
            "आहुः",
            "आनशुः",
            "आनट्",
            "आरत्",
            "आप्नोति",
            "आप्नुयात्",
            "आप्नुवन्ति",
            "आपन्",
            "आशयामि",
            "विद्यते",
            "विद्धि",
            "विविदे",
            "विविच्यन्ते",
            "विदध्मसि",
            "विद्म",
            "विद्मः",
            "विद्महे",
            "विद्यात्",
            "विदुः",
            "विन्दते",
            "विन्दस्व",
            "विवेश",
            "विशति",
            "विशते",
            "विशध्वम्",
            "विशन्ति",
            "विशन्तु",
            "विशतात्",
            "विशामि",
            "विशेत्",
            "प्रीणाति",
            "सुव",
            "सुवति",
            "सुवतु",
            "निनीयात्",
            "निन्युः",
            "अवृत्रन्",
            "अवादिषुः",
            "अवीवृतत्",
            "आपाम",
            "आराम",
            "आमयति",
            "आक्षि",
            "अपात्",
            "अपातम्",
            "आरुक्त",
            "आममत्",
            "अविन्दत्",
            "अवथः",
            "वित्सि",
            "विवित्से",
            "वित्स्व",
            "विव्यज्मि",
            "उदेयम्",
            "निक्ष्व",
            "अवदत्",
            "विधेम",
            "विशस्व",
            "विशताम्",
            "विद्ध्यामि",
            "अवादिषम्",
            "आवीत्",
            "आसीः",
            "अपश्यन्",
            "अव्यात्",
            "अपप्तत्",
            "सुवामसि",
            "सुवामि",
            "सुक्रतूयसि",
            "सुक्रतूयसे",
            "सन्तु",
            "सन्ति",
            "स्यन्दन्ते",
            "व्यथते",
            "व्यथः",
            "व्ययन्तु",
            "व्ययस्व",
            "उच्छन्तु",
            "उच्छतु",
            "ऐच्छम्",
            "अनुष्व",
            "वीरयध्वम्",
            "वीहि",
            "नीयते",
            "एति",
            "एधि",
            "सुवः",
            "अवीः",
            "ऐत्",
            "आयन्",
            "आस्यत्",
            "सुषुप्थाः",
            "अविदत्",
            "अविदम्",
            "अविदन्त",
            "विदन्",
            "विशाति",
            "आनृधत्",
            "आवाट्",
            "अपतत्",
            "आपयेत्",
            "आपयति",
            "आपयन्ति",
            "आपयते",
            "आप्नुयाम्",
            "आप्नुयाम",
            "आप्नुहि",
            "आप्नुवते",
            "आशयति",
            "आशति",
            "आह",
            "आहुः",
            "आहतुः",
            "आत्थ",
            "आस",
            "आसुः",
            "आसन्",
            "आसीत्",
            "आसीः",
            "आसम्",
            "आस्थ",
            "आस्म",
            "आस्ताम्",
            "आस्",
            "आस्ते",
            "आसते",
            "आसाते",
            "आप",
            "आपुः",
            "आप्नोति",
            "आप्नुवन्ति",
            "आप्नोत्",
            "आर",
            "आरुः",
            "आन",
            "आट्",
            "आनशुः",
            "आनृचुः",
            "आदत्",
            "आदन्",
            "आर्चत्",
            "आर्ध्नोत्",
            "आर्षीत्",
            "आसतुः",
            "आवम्",
            "अवृणीत",
            "अवृणीध्वम्",
            "सुस्राव",
            "विनक्ति",
            "विनक्तु",
            "विच्यते",
            "प्रथस्व",
            "प्रथताम्",
            "विन्दति",
            "वेद",
            "विदुः",
            "विद्म",
            "विद्मसि",
            "विदथ",
            "विदाथ",
            "विदतुः",
            "विदः",
            "विदत्",
            "विदते",
            "विदन्ते",
            "विदे",
            "विदेत",
            "विदेरन्",
            "विद्यात्",
            "विद्याताम्",
            "विद्युः",
            "विद्याम्",
            "विद्याम",
            "वेत्ति",
            "विदन्ति",
            "विद्धि",
            "वेत्तु",
            "विदन्तु",
            "अवेत्",
            "अविदन्",
            "विशति",
            "विशतः",
            "विशन्ति",
            "विशसि",
            "विशथ",
            "विशामि",
            "विशामः",
            "विशते",
            "विशन्ते",
            "विशतु",
            "विशतात्",
            "विशन्तु",
            "विशस्व",
            "विशन्ताम्",
            "विशेयुः",
            "विशेत",
            "विशेरन्",
            "अविशत्",
            "अविशन्",
            "विवेश",
            "विविशुः",
            "विविशे",
            "विविशिरे",
            "आस्से",
            "आसध्वम्",
            "आसे",
            "आस्महे",
            "आसताम्",
            "आस्व",
            "आसत",
            "आसीरन्",
            "आस्त",
            "आसिथ",
            "आसथुः",
            "आसिम",
            "आप्नुतः",
            "आप्नोषि",
            "आप्नोमि",
            "आप्नुमः",
            "आप्नुवन्",
            "आप्नोतु",
            "आप्नुवन्तु",
            "आप्नुयात्",
            "आप्नुयुः",
            "आपतुः",
            "आप्स्यति",
            "आप्स्यन्ति",
            "अवति",
            "अवतः",
            "अवन्ति",
            "अवसि",
            "अवथ",
            "अवामि",
            "अवामः",
            "अवतात्",
            "अवतु",
            "अवताम्",
            "अवन्तु",
            "अवेयुः",
            "आवत्",
            "आवन्",
            "आव",
            "आवतुः",
            "आवुः",
            "आवीत्",
            "आविषुः",
            "सूते",
            "सूवते",
            "सुवति",
            "सुवतः",
            "सुवन्ते",
            "सुवतु",
            "सुवतात्",
            "सुवन्तु",
            "सुवस्व",
            "सुवताम्",
            "सुवेत्",
            "सूत",
            "सौति",
            "असौषीत्",
            "सोष्यति",
            "सोष्यते",
            "अवधीत्",
            "अवधीः",
            "अवधीम्",
            "अवधिषुः",
            "अवधिष्ट",
            "आद",
            "आदुः",
            "आजत्",
            "आजन्",
            "आजत",
            "आजन्त",
            "आर्चन्",
            "आनर्च",
            "आर्ध्नुवन्",
            "आरतुः",
            "आयम्",
            "ऐताम्",
            "विजते",
            "विजन्ते",
            "विजेत",
            "अतिष्ठत्",
            "अतिष्ठन्",
            "अतिष्ठताम्",
            "अप्रीणात्",
            "अप्रीणन्",
            "आशयात्",
            "अवृज्यत",
            "अपद्यत",
            "निन्ये",
            "अपादयत",
            "अपादयत्",
            "अपादयन्",
            "अवपत्",
            "अवपन्",
            "अवपत",
            "अवपन्त",
            "उद्यते",
            "उद्यन्ते",
            "अप्रथयत्",
            "अप्रथयन्",
            "अप्रथत",
            "अविशन्त",
            "अपादि",
            "व्ययामसि",
            "प्रैषम्",
            "वित्ते",
            "विदते",
            "अपाः",
            "अवात्",
            "अपूयत्",
            "निनाय",
            "विवासन्ति",
            "अवृहन्",
            "वित्तात्",
            "विवेद",
            "विदति",
            "विध्यति",
            "सुनोति",
            "सुन्वन्ति",
            "सुवते",
            "सुवन्ति",
            "प्रथते",
            "प्रथयति",
            "अधिषि",
            "व्यन्तु",
            "अविषः",
            "अव्लीनात्",
            "अपिक्षन्",
            "आवीः",
            "विदेयम्",
            "अक्रुक्षः",
            "अशकः",
            "अविदुः",
            "आप्सीत्",
            "अवृञ्जन्त",
            "सुवान्",
            "सुवध्वम्",
            "सुवान्तै",
            "अपद्महि",
            "आक्षीः",
            "प्राक्षीः",
            "अप्राक्षीः",
            "अदिदीक्षः",
            "अवसाम",
            "सुवात्",
            "रिषः",
            "अरोपयः",
            "अभरः",
            "विदत",
            "व्यथिष्ठाः",
            "विदेम",
            "अरोहः",
            "अदिद्विषः",
            "आनिषुः",
            "अनुदः",
            "अधावयः",
            "अपद्रन्",
            "अवीवरथाः",
            "अरूरुहः",
            "अरुक्षः",
            "अवारीः",
            "दीपयः",
            "सुवामः",
            "त्रायेते",
            "निक्षि",
            "अवाट्",
            "विशासि",
        ].into_iter().collect()
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccentValidationIssue {
    pub kind: String,
    pub message: String,
    pub line: String,
}

pub fn check_padapatha_header(header: &str, pp_body: &str) -> Option<AccentValidationIssue> {
    let lines: Vec<&str> = pp_body.lines().map(|l| l.trim()).filter(|l| l.starts_with("- ")).collect();
    let n_arrows = lines.iter().filter(|ln| ln.contains("→ **")).count() as i32;
    let p_total = lines.len() as i32;
    let h = header.trim();
    let re = FRegex::new(r"^पद-पाठः \(यान्त्रिकः(?:\s*-\s*(?!\s*\d+/\d+\s*व्यत्यस्त-स्वराः)[^)]+?)?(?:\s*-\s*(\d+)/(\d+)\s*व्यत्यस्त-स्वराः)?\)$").unwrap();
    let m_hdr = re.captures(h).ok().flatten();
    if m_hdr.is_none() {
        return Some(AccentValidationIssue { kind:"header_mismatch".into(), message: format!("Malformed header {:?} (expected N={}, P={})", header, n_arrows, p_total), line:String::new() });
    }
    let c = m_hdr.unwrap();
    let n_h = c.get(1).and_then(|x| x.as_str().parse::<i32>().ok()).unwrap_or(0);
    let p_h = c.get(2).and_then(|x| x.as_str().parse::<i32>().ok());
    if n_h != n_arrows || (p_h.is_some() && p_h.unwrap() != p_total) || (n_arrows > 0 && p_h.is_none()) || (n_arrows == 0 && p_h.is_some()) {
        return Some(AccentValidationIssue { kind:"header_mismatch".into(), message: format!("Header {:?} != actual {}/{}", header, n_arrows, p_total), line:String::new() });
    }
    None
}

pub fn find_virama_matra_glitches(pp_lines: &[String]) -> Vec<String> {
    let mut hits = Vec::new();
    for ln in pp_lines {
        let (ln_no_comment, _) = split_padapatha_line_comment(ln);
        let head = ln_no_comment.split('(').next().unwrap_or(&ln_no_comment);
        let no_chandrabindu = ln_no_comment.replace("्ँ", "");
        if Regex::new(r"्[ा-ौःंँ]").unwrap().is_match(&no_chandrabindu) || head.contains('+') || head.contains(',') {
            hits.push(ln.clone());
        }
    }
    hits
}

pub fn find_unresolved_question_arrows(pp_lines: &[String]) -> Vec<String> {
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        if !items.is_empty() && items[0].r#ref.contains('?') { hits.push(ln.clone()); }
    }
    hits
}

pub fn find_forbidden_accent_sources(pp_lines: &[String]) -> Vec<String> {
    let re = Regex::new(r"\*(?:TA|EK)\*(?:-\d+)?").unwrap();
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        let target = if !items.is_empty() { items[0].prov.clone() } else { ln.clone() };
        if re.is_match(&target) { hits.push(ln.clone()); }
    }
    hits
}

pub fn find_malformed_arrows(pp_lines: &[String]) -> Vec<String> {
    let re = Regex::new(r"(?:→|->)\s*\*\*").unwrap();
    let mut hits = Vec::new();
    for ln in pp_lines {
        if re.find_iter(ln).count() > 1 { hits.push(ln.clone()); }
    }
    hits
}

pub fn find_vp_integrity_issues(vp_body: &str) -> Vec<String> {
    let mut issues: Vec<String> = Vec::new();
    // Glitches like `्अ` (without intervening space) usually come from broken syl joining.
    // Legal Sanskrit hiatus `र्ऋ` (e.g. `निर्ऋतिः`, `नाभिर्ऋतस्य`) cannot fuse into a mātrā and is allowed.
    let re_virama_vowel = FRegex::new(r".{0,10}(?:(?<!र)्ऋ|्[अआइईउऊएऐओऔ]).{0,10}").unwrap();
    for m in re_virama_vowel.find_iter(vp_body) {
        if let Ok(mat) = m { issues.push(format!("virama_vowel: {:?}", mat.as_str())); }
    }
    // cleaned = re.sub(r"\[\[(?:\d+|P\d+|\?+|!+|[^\[\]\n|]+\|[^\[\]\n|]+)\]\]", "", vp_body)
    let re_clean = FRegex::new(r"\[\[(?:\d+|P\d+|\?+|!+|[^\[\]\n|]+\|[^\[\]\n|]+)\]\]").unwrap();
    let cleaned = re_clean.replace_all(vp_body, "");
    let cleaned_str = cleaned.as_ref();
    if cleaned_str.contains("[[") || cleaned_str.contains("]]") {
        let trim: String = cleaned_str.chars().take(120).collect();
        issues.push(format!("unbalanced_brackets: {:?}", trim.trim()));
    }
    // no_comments = re.sub(r"\+\+\+.*?\+\+\+", " ", vp_body, flags=re.S)
    let re_comments = Regex::new(r"(?s)\+\+\+.*?\+\+\+").unwrap();
    let no_comments = re_comments.replace_all(vp_body, " ");
    let no_comments_str = no_comments.as_ref();
    // split combining after markup
    let re_split = FRegex::new(r#"(\*\*[^*\n]+\*\*|\[\[[^\]\n]+\]\])[\u0900-\u0903\u093a-\u093c\u093e-\u0957\u0962-\u0963\u1cd0-\u1cff]+|(?:^|[\s(\[{"'\-])\*\*[\u0900-\u0903\u093a-\u093c\u093e-\u0957\u0962-\u0963\u1cd0-\u1cff]"#).unwrap();
    for m in re_split.find_iter(no_comments_str) {
        if let Ok(mat) = m { issues.push(format!("split_combining_after_markup: {:?}", mat.as_str())); }
    }
    if no_comments_str.contains("***") || no_comments_str.matches("**").count() % 2 != 0 {
        let trim: String = no_comments_str.chars().take(120).collect();
        issues.push(format!("malformed_bold_stars: {:?}", trim.trim()));
    }
    issues
}

fn is_consonant_only_syllable(s: &str) -> bool {
    // consonant-only token like "प्", "व्" (ends with halant, no independent vowel/matra)
    if s.is_empty() { return false; }
    let has_vowel = s.chars().any(|c| matches!(c, '\u{0904}'..='\u{0914}' | '\u{0960}'..='\u{0961}' | '\u{093E}'..='\u{094C}' | '\u{0962}'..='\u{0963}') );
    if has_vowel { return false; }
    s.chars().any(|c| ('\u{0915}'..='\u{0939}').contains(&c))
}

pub fn has_post_udatta_svarita_in_mula(mula_clean: &str, target_word_bare: &str, _pauses: &str) -> bool {
    let params = sanscript::accent::UsAccentParams {
        udatta: "᳓".to_string(),
        svarita_new: "᳙".to_string(),
        pauses: _pauses.to_string(),
        skip_pattern: r"\+\+\+(?:.+?)\+\+\+".to_string(),
        sannatara_new: String::new(),
        dep_svarita_new: String::new(),
    };
    let us = sanscript::accent::to_us_accents(mula_clean, &params);
    let raw_syls = crate::sanskrit::accent::reconciler::split_vyanjanas_and_svaras(mula_clean);
    let us_syls = crate::sanskrit::accent::reconciler::split_vyanjanas_and_svaras(&us);
    if raw_syls.len() != us_syls.len() { return false; }
    let pauses_re = Regex::new(r"^[।॥,;]+$").unwrap();
    for idx in 0..raw_syls.len() {
        let syl = &raw_syls[idx];
        if syl.contains('\u{0951}') && !syl.contains('\u{0952}') && !syl.contains('᳙') {
            let mut prev_i: Option<usize> = None;
            let mut j = idx as isize - 1;
            while j >= 0 {
                let s = &raw_syls[j as usize];
                if s.chars().all(|c| c.is_whitespace()) || pauses_re.is_match(s) || is_consonant_only_syllable(s) { j -= 1; continue; }
                prev_i = Some(j as usize); break;
            }
            if let Some(pi) = prev_i {
                if us_syls[pi].contains('᳓') && !us_syls[idx].contains('᳙') {
                    let mut ws = idx;
                    while ws > 0 {
                        let s = &raw_syls[ws-1];
                        if s.chars().all(|c| c.is_whitespace()) || pauses_re.is_match(s) { break; }
                        ws -= 1;
                    }
                    let mut we = idx+1;
                    while we < raw_syls.len() {
                        let s = &raw_syls[we];
                        if s.chars().all(|c| c.is_whitespace()) || pauses_re.is_match(s) { break; }
                        we += 1;
                    }
                    let w_bare = sanscript::accent::strip_accents(&crate::sanskrit::accent::reconciler::join_strings(&raw_syls[ws..we]));
                    if w_bare.contains(target_word_bare) { return true; }
                }
            }
        }
    }
    false
}

pub fn find_false_post_udatta_svarita_arrows(pp_lines: &[String], mula_clean: &str) -> Vec<String> {
    if mula_clean.is_empty() { return vec![]; }
    let mut hits = Vec::new();
    let re = Regex::new(r"^- ([^→\n]+?)\s*→\s*\*\*([^*]+)\*\*").unwrap();
    for ln in pp_lines {
        if let Some(c) = re.captures(ln) {
            let ar = c.get(1).unwrap().as_str();
            let rf = c.get(2).unwrap().as_str();
            if rf.contains('᳙') && !ar.contains('᳙') {
                let ar_clean = ar.trim().replace('-', "");
                let ref_without_svarita = rf.trim().replace('᳙', "").replace('-', "");
                if ar_clean == ref_without_svarita {
                    let w_bare = sanscript::accent::strip_accents(rf).replace('-', "");
                    if has_post_udatta_svarita_in_mula(mula_clean, &w_bare, "[।॥,;]+") { hits.push(ln.clone()); }
                }
            }
        }
    }
    hits
}

pub fn find_unexplained_aa_hiatuses(pp_lines: &[String], mula_clean: &str, verified_prakrtibhava_pairs: Option<&HashSet<(String,String)>>) -> Vec<(String,String,String)> {
    if mula_clean.is_empty() { return vec![]; }
    // default allow set
    let default_allow: HashSet<(String,String)> = [
        ("सप्त","इमे"),("शता","अस्य"),("अमुष्य","ओम्"),("ता","अतुर्यथुः"),("ता","अविसृष्टौ"),("भरन्ता","अस्मयुम्"),("सरमा","इति"),("च","उग्रात्"),("वह्नि-शिखा","अणीयस्-ऊर्ध्वा"),("ऊत","एकम्"),("इन्द्रियाय","ऋषिभ्यः"),("सम्मा","असि"),("उन्मा","असि"),("विश्व-वार","उप"),("विश्व-वार","उपो"),("स्याम","उपयामगृहीतः"),("स्याम","उपयाम-गृहीतः"),("स्थ","अप्सु-क्षितः"),("स्थ","अप्सुक्षितः"),("विश्वस्य","अ-रिष्ट्यै"),("विश्वस्य","अरिष्ट्यै"),("सदना","अकर्म"),("च","इन्द्राय"),("घोर","आसन्"),("विदित","आ-मन्त्रितः"),("विदित","आमन्त्रितः"),("राजा","इति"),("राजा ३","इति"),("द्रवन्ता","आ"),("संवत्सर","आस"),("आसिथ","उप"),("भव","आत्मा"),("अधूषत","अस्तोषत"),("माता","आभ्याम्"),("होता","एव"),("पितरा","अश्विना"),("लोक-ंपृणा","आत्मना"),("वि-कृत्या","इतः"),("प्रति-ष्ठा","अथ"),("नि-चुम्पुण","अव"),("स्थ","इति"),("होता","अन्नम्"),("ऐक्षत","इमे"),("तव","उत्"),("यथा","अश्वत्थस्य"),("भूत्वा","अस्य"),("उत","आ-हितः"),("अन्तरिक्ष-प्र","उरोः"),("अन्तरिक्षप्र","उरोः"),("उभा","उपांशु"),("उभा","उप-अंशु"),("आ","अन्तरिक्षम्"),("जित्वा","एव"),("महित्वा","अदृंहथाः")
    ].into_iter().map(|(a,b)|(a.to_string(),b.to_string())).collect();
    let allow = verified_prakrtibhava_pairs.unwrap_or(&default_allow);

    let mut padas: Vec<String> = Vec::new();
    for ln in pp_lines {
        let body_l = if ln.starts_with("- ") { ln[2..].trim().to_string() } else { ln.trim().to_string() };
        let re_arr = Regex::new(r"^([^→\n]+?)\s*→\s*\*\*([^*]+)\*\*").unwrap();
        if let Some(c) = re_arr.captures(&body_l) {
            let r = c.get(2).unwrap().as_str().trim();
            if r != "?" { padas.push(sanscript::accent::strip_accents(r)); continue; }
        }
        let first = body_l.split_whitespace().next().unwrap_or("").trim_matches(&['*',',','.'][..]);
        padas.push(sanscript::accent::strip_accents(first));
    }

    let flat_mula = Regex::new(r"\+\+\+\([^)]*\)\+\+\+").unwrap().replace_all(mula_clean, "");
    let flat_mula = Regex::new(r"\n\s*\n|  +\n").unwrap().replace_all(&flat_mula, " । ");
    let mula_joined_bare = sanscript::accent::strip_accents(&Regex::new(r"\s+").unwrap().replace_all(&flat_mula, " ").trim().to_string());
    let mut hits = Vec::new();
    let mut mula_slp: Option<String> = None;
    let va_coalesce_slp: std::collections::HashMap<char, &str> = [
        ('a', "vA"), ('A', "vA"), ('i', "ve"), ('I', "ve"), ('u', "vo"),
        ('U', "vo"), ('e', "vE"), ('E', "vE"), ('o', "vO"), ('O', "vO"),
    ].into_iter().collect();
    let deva_vowels = "अआइईउऊएऐओऔ";
    for pi in 0..(padas.len().saturating_sub(1)) {
        let w1 = &padas[pi]; let w2 = &padas[pi+1];
        let w1_c = w1.replace('-', ""); let w2_c = w2.replace('-', "");
        if allow.contains(&(w1.clone(), w2.clone())) || allow.contains(&(w1_c.clone(), w2_c.clone())) { continue; }
        if w1_c.is_empty() || w2_c.is_empty() { continue; }
        let w2_first = w2_c.chars().next().unwrap();
        if !deva_vowels.contains(w2_first) { continue; }
        let c1 = w1_c.chars().last().unwrap();
        let is_cons = ('\u{0915}'..='\u{0939}').contains(&c1);
        if !(c1=='अ' || c1=='आ' || c1=='ा' || is_cons) { continue; }
        let w2_pat = if w2_c.chars().count() < 2 { format!("{}(?:$|[\\s।॥,\\-])", regex::escape(&w2_c)) } else { regex::escape(&w2_c.chars().take(2).collect::<String>()) };
        let pat = format!(r"(?:^|[\s।॥,\-]){}\s+{}", regex::escape(&w1_c), w2_pat);
        let re = FRegex::new(&pat).unwrap();
        if let Ok(Some(m)) = re.find(&mula_joined_bare) {
            let matched = &mula_joined_bare[m.start()..m.end()];
            if !matched.contains('।') && !matched.contains('॥') && !matched.contains(';') {
                // Avoid false positives when a separate `वै` + vowel pair
                // (पा॰ ८.३.१९ -> `वा V`) produces the matched substring while
                // the queried `वा` + vowel pair itself appears coalesced.
                let mut skip_hit = false;
                if w1_c == "वा" {
                    if mula_slp.is_none() {
                        mula_slp = Some(crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(&mula_joined_bare));
                    }
                    let s2 = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(&w2_c);
                    if let Some(fc) = s2.chars().next() {
                        if let Some(coal) = va_coalesce_slp.get(&fc) {
                            let tail: String = s2.chars().skip(1).take(3).collect();
                            let tail = tail.trim_end_matches(|c| "HmMr".contains(c));
                            let needle = format!("{}{}", coal, tail);
                            if mula_slp.as_ref().unwrap().contains(&needle) {
                                let w2_prefix2: String = w2_c.chars().take(2).collect();
                                if (0..padas.len().saturating_sub(1)).any(|k| padas[k] == "वै" && padas[k + 1].replace('-', "").starts_with(&w2_prefix2)) {
                                    skip_hit = true;
                                }
                            }
                        }
                    }
                }
                if !skip_hit {
                    hits.push((w1.clone(), w2.clone(), matched.to_string()));
                }
            }
        }
    }
    hits
}

pub fn find_bad_gati_kta_purvapadas(pp_lines: &[String]) -> Vec<String> {
    let gati_prefixes = ["प्र","परा","अप","सम्","सङ्","सं","सञ्","सन्","सँ","अनु","अव","निस्","निर्","निः","वि","आ","नि","अधि","अपि","अति","उत्","उद्","अभि","प्रति","परि","उप"];
    let kta_re = Regex::new(r"^(गत|कृत|हत|तत|यत|हित|नत|रत|मत|जित|श्रित|स्थित|भूत|पूत|युक्त|मुक्त|वृत्त|वृत|दत्त|लब्ध|सिद्ध|बुद्ध|शुद्ध|बद्ध|सक्त|क्रान्त|क्लान्त|शान्त|दान्त|भ्रान्त)$").unwrap();
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        if items.is_empty() { continue; }
        let it = &items[0];
        if it.r#ref.contains('?') || !it.r#ref.contains('-') { continue; }
        let is_bv_621 = (it.prov.contains("६.२.१") || it.prov.contains("बहुव्री")) && !["६.२.१७२","६.२.१७७","६.२.१९९","५.४.११३","६.२.१०६","६.२.११७","६.२.११९"].iter().any(|ap| it.prov.contains(ap));
        let is_6249 = it.prov.contains("६.२.४९") || it.prov.contains("गतिरनन्तरः");
        if !(is_bv_621 || is_6249) { continue; }
        let p0 = it.r#ref.split('-').next().unwrap_or("");
        let p0_plain = sanscript::accent::strip_accents(p0, );
        for g in &gati_prefixes {
            if p0_plain.starts_with(g) && p0_plain.chars().count() > g.chars().count() {
                let rem: String = p0_plain.chars().skip(g.chars().count()).collect();
                if kta_re.is_match(&rem) {
                    let (_, marks) = syllables_with_marks(p0);
                    if !marks.is_empty() && !marks.last().unwrap().is_empty() && marks[0].is_empty() { hits.push(ln.clone()); }
                    break;
                }
            }
        }
    }
    hits
}

pub fn find_unlicensed_unaccented_padas(pp_lines: &[String], allow_bare_inherited: bool) -> Vec<String> {
    let always_anudatta_enclitics: HashSet<&str> = ["च","वा","ह","उ","ऊ","इ","स्म","इव","चित्","चन","नः","णः","वः","पः","मे","ते","मा","त्वा","नौ","वाम्","ईम्","सीम्","अह","समह","स्वित्","कम्","तु","घ","घा","हि","खलु","किल","इत्","नु","सु","शम्","वै","एव","अङ्ग","उत","स्य","स","सा","तत्","तम्","ताम्","तस्य","तस्मै","तस्मात्","तस्मिन्","तस्याः","तस्याम्","तस्या","तस्यै","तेन","तया","तयोः","तेषाम्","तासाम्","तान्","ताः","तानि","तौ","अस्य","अस्मै","अस्मात्","अस्मिन्","अस्याः","अस्याम्","अस्या","अस्यै","अस्योः","एनम्","एनाम्","एनत्","एनान्","एनेन","एनया","एनौ","एने","एनयोः","एनाः","एनानि","एषाम्","आसाम्","एभ्यः","आभ्यः","एषु","आसु","एभिः","आभिः","एतम्","एताम्","एतत्","एतस्य","एतस्मै","एतस्मात्","एतस्मिन्","एतस्याः","एतस्याम्","एतेन","एतया","एतयोः","एतेषाम्","एतासाम्","एते","एतान्","एताः","एतानि","एतौ","इमम्","इमाम्","इदम्","इमान्","इमाः","इमानि","अनेन","अनया","अनयोः","अमुम्","अमूम्","अदः","अमुष्य","अमुष्मै","अमुष्मात्","अमुष्मिन्","त्वः","त्वम्","त्वत्","त्वे","त्वाः","बत","वत","समः","समम्","समे","समस्य","समान्","समाः","समानि","नेमः"].into_iter().collect();
    let non_8118: Vec<&str> = VALID_ANUDATTA_RULE_TAGS.iter().copied().filter(|t| *t != "८.१.१८").collect();
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        if items.is_empty() { continue; }
        let it = &items[0];
        if allow_bare_inherited && it.prov.is_empty() { continue; }
        if it.r#ref.contains('?') || has_us_accents(&it.r#ref) { continue; }
        let bare = bare_devanagari(&it.r#ref);
        if bare == "भूः" || bare == "ओम्" { continue; }
        if !VALID_ANUDATTA_RULE_TAGS.iter().any(|t| it.prov.contains(t)) { hits.push(ln.clone()); continue; }
        if it.prov.contains("८.१.१८") && !non_8118.iter().any(|t| it.prov.contains(t)) {
            if bare == "यथा" && (it.prov.contains("उपमा") || it.prov.contains("निपात")) { continue; }
            if it.r#ref.contains('-') || !always_anudatta_enclitics.contains(bare.as_str()) { hits.push(ln.clone()); }
        }
    }
    hits
}

pub fn find_unsplit_upasarga_tinantas(pp_lines: &[String], forbid_compound_upasarga_tinanta: bool, vidyut_simplex: Option<&dyn Fn(&str)->bool>) -> Vec<String> {
    let nominal_8128_endings = ["तः","ताः","तौ","तिः","निः","नीः","लः","रः","णः","कः","शः","षः","नः","भः","यः","हः","भिः","भ्यः","षु","सु","स्य","नाम्","णाम्"];
    let finite_sip_allow: HashSet<&str> = ["आः","अकः","अभूः","अधाः","अदाः","अस्थाः","अपाः","अगाः","अजाः","आवाः","अप्राः","अहः","वेत्थ","आत्थ","तारिषः","दम्भिषः","मोषीः","भैषीः","शारीः","अस्य","सुवः","कः","वृहः","रीरिषः","अबिभः","मांस्ताः","जीह्वरः","दहः","उरुष्यः","अवीः","पूरिष्ठाः","अहाः","रिषः","अरोपयः","अभरः","अरोहः","अदिद्विषः","अनुदः","अधावयः","अरूरुहः","अरुक्षः","अवारीः","दीपयः","अतृणः","वावनः","जङ्घनः","शिषः","चाकशः","अधृषः"].into_iter().collect();
    let coalesced_up_tinantas: HashSet<&str> = ["ऐतु","ऐति","अवैत्","अवैति","अवेति","प्रैत्","प्रैति","प्रैतु","प्रेति","उपैत्","उपैति","उपैतु","समेति","समैति","उदैति","प्रेरते","उपेहि","अपेहि","एहि","परेहि","परीहि","प्रेयात्","उपेयात्","अवेयात्","अपेयात्","समेयात्"].into_iter().collect();
    let subordinate_verb_tags = ["८.१.६६","८.१.३४","८.१.३०","८.१.५९","८.१.६३","८.१.७१","८.१.७२","पादादि"];
    let extra_verb_tags = ["तिङन्त","वाक्यादि","८.१.२८","लेट्","लट्","लङ्","लोट्","लिङ्","लिट्","लुङ्","लृट्"];
    let nominal_prov_tags = ["६.२.","६.१.२२३","२.१.","५.४.","४.३.","मयट्","अव्ययीभाव","बहुव्रीह","तत्पुरुष","कर्मधारय","नञ्","क्त्वा","ल्यप्","तुमुन्","तवै","शतृ","शानच्","निष्ठा","क्त","घञ्","ल्युट्","क्तिन्","क्विप्","तव्यत्","अनीयर्","ण्यत्","यत्","कप्","प्रातिपदिकम्","नामपदम्","स्त्रीलिङ्ग","पुंलिङ्ग","नपुंसक","कृदन्त"];
    let accented_verb_roots: HashSet<&str> = ["चोदयात्","चोदयाति","मृध्यताम्","मृद्ध्यताम्","अगात्","अहार्षम्","विश","भजासि","प्यायय","यच्छ","वापय","वापया","तरेम","रभेथाम्","मृश","स्पृश","वह","अगन्महि","सृज","सृजस्व","स्रवन्तु","शारीः","ताप्तम्","महेम","महेमा","एधिषीमहि","नये","जीवाथ","गहि","आध्वम्","आद्ध्वम्","असरत्","दह","अस्य","राज","वधिष्ठाः","हर","हरा","अरुक्षम्","स्रसत्"].into_iter().collect();
    let gati_hyphen_prefixes: HashSet<&str> = ["प्र","परा","अप","सम्","सं","सँ","सङ्","सञ्","सण्","सन्","अनु","अव","निस्","निर्","निः","निष्","निश्","दुस्","दुर्","दुः","दुष्","दुश्","वि","आ","नि","अधि","अपि","अति","सु","उत्","उद्","उच्","उज्","उन्","उल्","अभि","प्रति","परि","उप"].into_iter().collect();
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        if items.is_empty() { continue; }
        let it = &items[0];
        if it.r#ref.contains('?') { continue; }
        let bare = bare_devanagari(&it.r#ref);
        let is_vidyut = vidyut_simplex.map(|f| f(&bare)).unwrap_or(false);
        let starts_with_special = ["विन्द","विध्य","विद्यति","विद्यते","विद्ध","विवेश","विविश","विविच","विविदिष","विविदु","विदेय","विद्रते","विदाम","विनक्","विच्य","विजत","विजन्त","विजे","विवक्","विवच","विवेक्","विवेच","विवेष","विविष","सुन्व","सुनो","सुनु","सुण्व","सुणो","सुणु","सुषाव","सुषुव","सुस्र","सुषुप","सुषूद","प्रथ","प्रच्छ","पृच्छ","प्रीण","प्रक्ष्य","अवृण","अवृध","अवृज","अवृत","अवृह","अववृत्र","अववृत","अतिष्ठ","अप्रीण","अपद्य","अपादय","अवप","अपश्य","अपत","अपिब","अवद","अवह","अभव","अभज","अनय","अविन्द","अविध्य","अवर्त","अवर्ध","अवस","अप्लव","अप्लाय","अपाव","अपुना","अपुन","अपच","अपृच्छ","अपृण","अप्रथ","अवच","अवोच","अवर्ष्","अवात्स","अवादिष","अवादी","अपिपतिष","अपीपिप","अपीपद","अपूपुर","अवेदिष","अवेपय","अभिषज्","अभिष्ण","अध्याय","अधुक्ष","अप्लाव","अस्पृक्ष","आप्न","आप्य","आपय","आदय","आदित्य","आश्नु","आश्न","आर्ध्य","आञ्च","आवथ","आसात","आसास","आशिष","निन्य","निन्द","शंसिष"].iter().any(|p| bare.starts_with(p));
        if simplex_tinanta_allowlist().contains(bare.as_str()) || bare=="अवद्यात्" || bare=="उपास्य" || bare=="आवः" || (bare=="अविशताम्" && it.prov.contains("लङ्")) || (bare=="हतः" && ["लट्","√हन्"].iter().any(|k| it.prov.contains(k))) || starts_with_special || (!it.r#ref.contains('-') && !coalesced_up_tinantas.contains(bare.as_str()) && is_vidyut) {
            continue;
        }
        if !has_us_accents(&it.r#ref) {
            if !it.prov.contains("८.१.२८") { continue; }
            if it.r#ref.contains('-') || coalesced_up_tinantas.contains(bare.as_str()) { hits.push(ln.clone()); continue; }
            let ends_nom = nominal_8128_endings.iter().any(|e| bare.ends_with(e));
            let bad_nom = (ends_nom && !bare.ends_with("थः") && !bare.ends_with("तः")) || (bare.ends_with("तः") && ["स्मृतः","कृतः","भृतः","धृतः","श्रितः","स्थितः","जातः","गतः","हतः","मतः","युक्तः","मुक्तः","प्रोक्तः","उक्तः"].contains(&bare.as_str()));
            if !finite_sip_allow.contains(bare.as_str()) && bad_nom { hits.push(ln.clone()); continue; }
            let has_up = upasarga_prefixes().iter().any(|up| {
                if bare.starts_with(up) && bare.chars().count() > up.chars().count()+1 {
                    let up_last = up.chars().last().unwrap();
                    let next_char = bare.chars().nth(up.chars().count()).unwrap();
                    if ('\u{0915}'..='\u{0939}').contains(&up_last) && "ृॄॢॣ".contains(next_char) { return false; }
                    return true;
                }
                false
            });
            if has_up { hits.push(ln.clone()); }
        } else {
            // accented
            if ln.contains("→ **") && !has_us_accents(&it.ar) && (bare.ends_with("तन") || bare.ends_with("थन")) && !subordinate_verb_tags.iter().any(|t| it.prov.contains(t)) {
                hits.push(ln.clone()); continue;
            }
            let is_nominal_prov = nominal_prov_tags.iter().any(|t| it.prov.contains(t));
            let is_verb_prov = subordinate_verb_tags.iter().any(|t| it.prov.contains(t)) || extra_verb_tags.iter().any(|t| it.prov.contains(t));
            if forbid_compound_upasarga_tinanta && !is_nominal_prov {
                if !upasarga_prefixes().contains(&bare.as_str()) && !["सम्","निस्","निर्","दुस्","दुर्","उद्"].contains(&bare.as_str()) {
                    if it.prov.contains("८.१.७१") { hits.push(ln.clone()); continue; }
                    if is_verb_prov {
                        if it.r#ref.contains('-') {
                            let first = bare_devanagari(it.r#ref.split('-').next().unwrap_or(""));
                            if gati_hyphen_prefixes.contains(first.as_str()) { hits.push(ln.clone()); continue; }
                        }
                        if coalesced_up_tinantas.contains(bare.as_str()) { hits.push(ln.clone()); continue; }
                        let (_, ref_marks) = syllables_with_marks(&it.r#ref);
                        if !ref_marks.is_empty() && ref_marks[0].is_empty() {
                            let has_up = upasarga_prefixes().iter().any(|up| {
                                if bare.starts_with(up) && bare.chars().count() > up.chars().count()+1 {
                                    let up_last = up.chars().last().unwrap();
                                    let next_char = bare.chars().nth(up.chars().count()).unwrap();
                                    if ('\u{0915}'..='\u{0939}').contains(&up_last) && "ृॄॢॣ".contains(next_char) { return false; }
                                    return true;
                                }
                                false
                            });
                            if has_up { hits.push(ln.clone()); continue; }
                        }
                    }
                }
            }
            if subordinate_verb_tags.iter().any(|t| it.prov.contains(t)) || is_nominal_prov { continue; }
            if upasarga_prefixes().contains(&bare.as_str()) || ["सम्","निस्","निर्","दुस्","दुर्","उद्"].contains(&bare.as_str()) || ((bare=="आस्य" || bare=="विवस्व") && !is_verb_prov && !it.vyat) { continue; }
            if it.r#ref.contains('-') && !is_verb_prov { continue; }
            if coalesced_up_tinantas.contains(bare.as_str()) { hits.push(ln.clone()); continue; }
            for up in upasarga_prefixes() {
                if bare.starts_with(up) && bare.chars().count() > up.chars().count()+1 {
                    let up_last = up.chars().last().unwrap();
                    let next_char = bare.chars().nth(up.chars().count()).unwrap();
                    if ('\u{0915}'..='\u{0939}').contains(&up_last) && "ृॄॢॣ".contains(next_char) { continue; }
                    let rest: String = bare.chars().skip(up.chars().count()).collect();
                    let mut rest_cands = vec![rest.clone()];
                    if ["आ","सम","उद","निर","दुर"].contains(up) { rest_cands.push(format!("अ{}", rest)); }
                    else if ["प्र","परा","अव","उप","अप"].contains(up) && rest.starts_with('ा') { let tail: String = rest.chars().skip(1).collect(); rest_cands.push(format!("अ{}", tail)); rest_cands.push(format!("आ{}", tail)); }
                    let matches_root = rest_cands.iter().any(|rc| accented_verb_roots.contains(rc.as_str()))
                        || bare=="अधिधाः"
                        || ((rest.ends_with("याताम्")||rest.ends_with("न्ताम्")||rest.ends_with("थाम्")||rest.ends_with("ध्वम्")||rest.ends_with("मसि")||rest.ends_with("महि")||rest.ends_with("ैषम्")||rest.ends_with("ार्षम्")||rest.ends_with("स्व")||rest.ends_with("र्षात्")||rest.ends_with("वपात्")) && !(bare.ends_with("ताम्")||bare.ends_with("नाम्")||bare.ends_with("णाम्")||bare.ends_with("स्थाम्")))
                        || (rest.ends_with("यात्") && is_verb_prov);
                    if matches_root { hits.push(ln.clone()); break; }
                }
            }
        }
    }
    hits
}

pub fn find_multi_udatta_padas(pp_lines: &[String]) -> Vec<String> {
    let dual_accent_stems = ["बृहस्पति","बृहस्पत","ब्रह्मणस्पति","ब्रह्मणस्पत","वाचस्पति","वाचस्पत","शचीपति","शचीपत","वनस्पति","वनस्पत","सदसस्पति","जगतस्पति","रायस्पोष","रायःपोष","शुभस्पती","शुभःपती","नराशंस","नराशँस","तनूनपात्","द्यावा","मित्रावरुण","मित्रा-वरुण","इन्द्रावरुण","इन्द्राग्नी","इन्द्राविष्णू","इन्द्राबृहस्पती","इन्द्रासोमा","अग्नीषोम","सोमारुद्र","अहोरात्र","परिधातवै","परि-धातवै","उषासानक्त","उषासा-नक्त","नक्तोषासा","नक्त-उषासा","शुनासीर","शुना-सीर","इध्माबर्हि","इध्मा-बर्हि"];
    let always_anudatta_enclitics: HashSet<&str> = ["च","मे","नः","वः","त्वा","ह","स्म"].into_iter().collect();
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        if items.is_empty() { continue; }
        let it = &items[0];
        if it.r#ref.contains('?') { continue; }
        let bare = bare_devanagari(&it.r#ref);
        if !Regex::new(r"[\u0905-\u0939]").unwrap().is_match(&bare) || it.r#ref.contains('\u{0951}') || it.r#ref.contains('\u{0952}') || it.r#ref.contains('।') || it.r#ref.contains('॥') { hits.push(ln.clone()); continue; }
        let n_acc = it.r#ref.chars().filter(|c| *c=='\u{1CD3}' || *c=='\u{1CD9}').count();
        if it.r#ref.contains('\u{1CD9}') {
            // keep ᳙ only on lexical (jātya) svaritas (after ् + य/व)
            let re_sv = Regex::new(r"(.{0,18})\u{1CD9}").unwrap();
            let mut bad = false;
            for caps in re_sv.captures_iter(&it.r#ref) {
                let prefix = caps.get(1).unwrap().as_str();
                if !Regex::new(r"्[यव][ािीुूृेैोौःंँ]*$").unwrap().is_match(prefix) { bad = true; break; }
            }
            if bad { hits.push(ln.clone()); continue; }
        }
        if n_acc >= 1 && always_anudatta_enclitics.contains(bare.as_str()) { hits.push(ln.clone()); continue; }
        if n_acc >= 2 {
            let ok = ["६.२.१४०","६.२.१४१","६.१.२००","अन्तश्च तवै","देवताद्वन्द्व","उभे वनस्पत्यादिषु","प्लुत","८.२.८२","८.२.८३","८.२.८४","८.२.९७"].iter().any(|t| it.prov.contains(t))
                || (n_acc==2 && (it.r#ref.contains('३') || it.r#ref.contains('3')))
                || bare=="वाव" || bare.ends_with("तवै") || dual_accent_stems.iter().any(|st| bare.contains(st));
            if ok { continue; }
            hits.push(ln.clone());
        }
    }
    hits
}

pub fn find_suspect_homograph_accents(pp_lines: &[String], mula_clean: &str) -> Vec<String> {
    let mut hits = Vec::new();
    let parsed: Vec<_> = pp_lines.iter().filter_map(|ln| { let items=parse_padapatha_items(ln); if items.is_empty(){None}else{Some((ln.clone(), items[0].clone()))} }).collect();
    let mula_bare_no_sp = Regex::new(r"\s+").unwrap().replace_all(&bare_devanagari(mula_clean), "").to_string();
    for idx in 0..parsed.len() {
        let (ref ln, ref it) = parsed[idx];
        let r = &it.r#ref; let bare = bare_devanagari(r); let prov = &it.prov;
        let (_, mks) = syllables_with_marks(r);
        if ["वेदम्","वेदः","वेदाः","वेदेन","वेदात्","वेदस्य","वेदे"].contains(&bare.as_str()) && mks.len()==2 && mks==vec!["".to_string(),"U".to_string()] {
            if (it.vyat || prov.contains("घञ्")) && !["दर्भ","मुष्टि","कुश","बर्हि","शिखा","धन","धर्मसाधन"].iter().any(|kw| prov.contains(kw)) { hits.push(ln.clone()); continue; }
        }
        if ["अन्तकः","अन्तकम्","अन्तकाय","अन्तकात्"].contains(&bare.as_str()) && mks.len()==3 && mks==vec!["".to_string(),"".to_string(),"U".to_string()] {
            if !["सीम","पर्यन्त"].iter().any(|kw| prov.contains(kw)) { hits.push(ln.clone()); continue; }
        }
        if bare=="महः" && it.vyat && mks==vec!["".to_string(),"U".to_string()] {
            if !["६.१.१६८","षष्ठ","पञ्चम","द्वितीयाबहु"].iter().any(|kw| prov.contains(kw)) { hits.push(ln.clone()); continue; }
        }
        if ["धर्मः","धर्मम्","धर्मात्","धर्माम्","धर्माय","धर्मे"].contains(&bare.as_str()) && it.vyat && mks.len()==2 && mks==vec!["".to_string(),"U".to_string()] {
            if !["धर्त","धारयित","स्थूण"].iter().any(|kw| prov.contains(kw)) { hits.push(ln.clone()); continue; }
        }
        if ["सत्याम्","धर्माम्","कुशलाम्"].contains(&bare.as_str()) && idx+1 < parsed.len() {
            let next_bare = bare_devanagari(&parsed[idx+1].1.r#ref);
            let stem_prefix: String = bare.chars().take(bare.chars().count().saturating_sub(2)).collect();
            if next_bare=="न" && (mula_bare_no_sp.is_empty() || mula_bare_no_sp.contains(&format!("{}न्न", stem_prefix))) { hits.push(ln.clone()); continue; }
        }
    }
    hits
}

pub fn find_false_nighata_arrows(pp_lines: &[String], mula_clean: &str) -> Vec<String> {
    // Port of the key cases used by tests.
    let items_per_line: Vec<Vec<_>> = pp_lines.iter().map(|ln| parse_padapatha_items(ln)).collect();
    let mut flat_items = Vec::new();
    for itl in &items_per_line { if itl.len()==1 { flat_items.push(itl[0].clone()); } else { return vec![]; } }
    if flat_items.len() != pp_lines.len() { return vec![]; }
    let gati_bare_set: HashSet<&str> = ["प्र","परा","अप","सम्","सं","सँ","अनु","अव","निस्","निर्","निः","दुस्","दुर्","दुः","वि","आ","नि","अधि","अपि","अति","सु","उत्","उद्","अभि","प्रति","परि","उप"].into_iter().collect();
    let yad_re = Regex::new(r"^(यत्|यद्|यः|यम्|येन|यस्य|यस्मै|यस्मात्|यस्मिन्|यत्र|यदा|यथा|यदि|यति|यतः|यावत्|यावान्|यावती|यावन्तः|या|ये|याः|यानि|येभिः|याभिः|यासाम्|येषाम्|यासु|येषु|यया|यैः|याभ्याम्|येभ्यः|याभ्यः|हि|चेत्|नेत्|कुवित्)$").unwrap();
    let correl_stop: HashSet<&str> = ["तत्","तद्","सः","स","सा","ते","ताः","तानि","तत्र","तदा","तथा","एवम्","एवा","तस्मात्","तेन","तम्","ताम्","तस्मिन्","तस्य","तस्मै","तान्","ताभिः","तैः","अथ","अथो"].into_iter().collect();

    // Build segs for metrical padaadi check
    let mut segs: Vec<(String,String,usize)> = Vec::new();
    if !mula_clean.is_empty() && (mula_clean.contains('\u{0951}') || mula_clean.contains('\u{0952}')) {
        let mula_stripped = Regex::new(r"\[[\d०-९]+\]|\([\d०-९]+\)|[०-९\d]+").unwrap().replace_all(mula_clean, "");
        for raw_seg in Regex::new(r"[।॥]+").unwrap().split(&mula_stripped) {
            let s = raw_seg.trim().to_string();
            if !s.is_empty() {
                let sb = sanscript::accent::strip_accents(&s);
                let (ks, _) = syllables_with_marks(&sb);
                segs.push((s, sb, ks.len()));
            }
        }
    }

    let mut hits = Vec::new();
    for i in 0..pp_lines.len() {
        let ln = &pp_lines[i];
        let it = &flat_items[i];
        if !(it.vyat && has_us_accents(&it.ar) && !has_us_accents(&it.r#ref)) { continue; }
        let is_8128 = it.prov.contains("८.१.२८");
        let is_8119 = it.prov.contains("८.१.१९");
        if !(is_8128 || is_8119) { continue; }
        if ["मिथ्या","पाठदोष","८.१.३","द्विर्वचन","मुख्यवाक्य","वाक्यभेद"].iter().any(|k| it.prov.contains(k)) { continue; }
        if i == 0 { hits.push(ln.clone()); continue; }
        let prev = &flat_items[i-1];
        let prev_bare = bare_devanagari(&prev.r#ref);
        // (b) after pada-initial vocative
        if i==1 && (prev.prov.contains("६.१.१९८") || prev.prov.contains("आमन्त्रित")) && has_us_accents(&prev.r#ref) {
            if !(is_8119 && it.prov.contains("८.१.७३")) { hits.push(ln.clone()); continue; }
        }
        // (c) finite verb after finite verb
        if is_8128 && !gati_bare_set.contains(prev_bare.as_str()) && prev_bare != "ओम्" {
            let prev_is_fin = ["८.१.२८","तिङन्त","आशीर्लिङ्"].iter().any(|t| prev.prov.contains(t)) || (prev.prov.contains("पादाद") && !prev.prov.contains("६.१.१९८") && !prev.prov.contains("आमन्त्रित"));
            if prev_is_fin { hits.push(ln.clone()); continue; }
        }
        // (d) चवायोगे प्रथमा
        if is_8128 && i+1 < flat_items.len() && ["च","वा"].contains(&bare_devanagari(&flat_items[i+1].r#ref).as_str()) {
            let end = (i+7).min(flat_items.len());
            let tail = &flat_items[i+2..end];
            let has_verb = tail.iter().any(|t| t.prov.contains("८.१.२८") || t.prov.contains("तिङन्त"));
            let has_chva = tail.iter().any(|t| ["च","वा"].contains(&bare_devanagari(&t.r#ref).as_str()));
            if has_verb && has_chva { hits.push(ln.clone()); continue; }
        }
        // (e) subordinate yadvrtta clause
        if is_8128 {
            let n_acc = it.ar.chars().filter(|c| *c=='\u{1CD3}' || *c=='\u{1CD9}').count();
            if n_acc == 1 {
                let start = if i>=6 { i-6 } else { 0 };
                let win_items = &flat_items[start..i];
                let win_bares: Vec<String> = win_items.iter().map(|x| bare_devanagari(&x.r#ref)).collect();
                let mut last_yad: isize = -1;
                for (idx_w, wb) in win_bares.iter().enumerate() { if yad_re.is_match(wb) { last_yad = idx_w as isize; } }
                if last_yad >= 0 {
                    let ly = last_yad as usize;
                    let between_items = &win_items[ly+1..];
                    let between_bares = &win_bares[ly+1..];
                    let had_prior_verb = between_items.iter().any(|bi| ["८.१.६६","८.१.३४","८.१.३०","८.१.२८","तिङन्त"].iter().any(|vt| bi.prov.contains(vt)));
                    if !had_prior_verb && !between_bares.iter().any(|wb| correl_stop.contains(wb.as_str())) { hits.push(ln.clone()); continue; }
                }
            }
        }
        // (f) metrical padadi
        if !segs.is_empty() {
            let n_acc = it.ar.chars().filter(|c| *c=='\u{1CD3}' || *c=='\u{1CD9}').count();
            if n_acc == 1 {
                if gati_bare_set.contains(prev_bare.as_str()) && has_us_accents(&prev.r#ref) { /* continue to no-hit */ }
                else {
                    let w_plain = bare_devanagari(&it.r#ref);
                    if w_plain.chars().count() >= 2 {
                        let probe: String = if w_plain.chars().count() >= 4 { w_plain.chars().take(w_plain.chars().count()-1).collect() } else { w_plain.clone() };
                        let mut occ_idx = 0usize;
                        for k in 0..i { if bare_devanagari(&flat_items[k].r#ref).contains(&probe) { occ_idx += 1; } }
                        let mut all_matches: Vec<(String,usize,usize)> = Vec::new();
                        for (_, sb, seg_syls) in &segs {
                            for m in sb.match_indices(&probe) { all_matches.push((sb.clone(), *seg_syls, m.0)); }
                        }
                        if occ_idx < all_matches.len() {
                            let (sb, seg_syls, pos_start) = &all_matches[occ_idx];
                            let prefix = sb[..*pos_start].trim().to_string();
                            let n_pre = if prefix.is_empty() { 0 } else { syllables_with_marks(&prefix).0.len() };
                            if (n_pre==0 && *seg_syls>=5) || (n_pre==8 && (15..=17).contains(seg_syls)) || (n_pre==11 && (21..=23).contains(seg_syls)) || (n_pre==12 && (23..=25).contains(seg_syls)) {
                                hits.push(ln.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    hits
}

pub fn find_missing_aa_upasarga_splits(pp_lines: &[String]) -> Vec<String> {
    let parsed: Vec<_> = pp_lines.iter().map(|ln| parse_padapatha_items(ln)).collect();
    let mut items = Vec::new();
    for itl in &parsed { if itl.len()!=1 { return vec![]; } items.push(itl[0].clone()); }
    let aa_verb_prefixes = ["अविश","अगुः","अगम","अगा","अगन्","अगत","अया","अवृत्","अस्था","असद","असीद","अदा","अधा","अहर","अवह","अनी","अनय","अरोह","अरुक्ष"];
    let mut hits = Vec::new();
    for i in 0..items.len().saturating_sub(1) {
        let it1=&items[i]; let it2=&items[i+1];
        if it1.r#ref.contains('?') || it2.r#ref.contains('?') { continue; }
        let b1 = bare_devanagari(&it1.r#ref); let b2 = bare_devanagari(&it2.r#ref);
        if b1=="आ" && it1.vyat && !has_us_accents(&it1.ar) && has_us_accents(&it1.r#ref) {
            if b2.starts_with('अ') && it2.vyat && has_us_accents(&it2.ar) && !has_us_accents(&it2.r#ref) { hits.push(pp_lines[i].clone()); continue; }
        }
        if it1.vyat && it2.prov.contains("८.१.२८") && !has_us_accents(&it2.r#ref) && aa_verb_prefixes.iter().any(|p| b2.starts_with(p)) {
            let s1 = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(&b1);
            if !s1.is_empty() {
                let last = s1.chars().last().unwrap();
                if last=='a' || last=='A' {
                    let (_, m_ar) = syllables_with_marks(&it1.ar);
                    let (_, m_ref) = syllables_with_marks(&it1.r#ref);
                    if !m_ar.is_empty() && !m_ref.is_empty() && !m_ar.last().unwrap().is_empty() && m_ref.last().unwrap().is_empty() { hits.push(pp_lines[i].clone()); }
                }
            }
        }
    }
    hits
}

pub fn find_invalid_or_rubberstamp_provenance(pp_lines: &[String]) -> Vec<String> {
    let fake_sutra_phrases = [
        "बहुव्रीहौ समासस्य",
        "अव्ययीभावे प्रकृत्या पूर्वपदम्",
        "द्वन्द्वे प्रकृत्या पूर्वपदम्",
        "णिनिः नित्",
        "णिनि नित्",
        "इनिः नित्",
        "इनि नित्",
        "ल्युः नित्",
        "ल्युट् नित्",
        "ल्यु नित्",
        "उदात्तं शुनः",
        "गतिर्गतावत्",
        "परो गतिरनुदात्तः",
        "द्विरुपसर्गे परो गति",
    ];
    let lyut_re = FRegex::new(r"ल्यु(?:ट्|ः|(?![अ-ह\u093e-\u094d]))").unwrap();
    let lyut_antodatta_allow = ["६.२.१५०","६.२.१५१","६.२.१४८","६.२.१४९","६.२.१५३","६.२.१५४","६.२.१६०","६.२.१७२","५.४.","द्वन्द्व","स्वरव्यत्यय","स्वरान्यत्व","छान्दस"];
    let sutra_re = Regex::new(r"पा॰\s*([०-९0-9]+)\.([०-९0-9]+)\.([०-९0-9]+)(?:[–\-]([०-९0-9]+))?").unwrap();
    let deva_to_ascii = |s:&str| -> String { s.chars().map(|c| match c { '०'=>'0','१'=>'1','२'=>'2','३'=>'3','४'=>'4','५'=>'5','६'=>'6','७'=>'7','८'=>'8','९'=>'9', _=>c }).collect() };
    let max_pada: [i32;32] = [75,73,93,110,72,38,73,85,150,188,176,117,178,145,168,144,136,140,119,160,223,199,139,175,103,118,120,97,74,108,119,68];
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        if items.is_empty() { continue; }
        let it = &items[0];
        let prov = &it.prov;
        if prov.is_empty() { continue; }

        // 1. Out-of-bounds पा॰ A.P.S reference or fake grammatical claims
        let mut bad_sutra = false;
        for caps in sutra_re.captures_iter(prov) {
            let a: i32 = deva_to_ascii(caps.get(1).unwrap().as_str()).parse().unwrap_or(0);
            let p: i32 = deva_to_ascii(caps.get(2).unwrap().as_str()).parse().unwrap_or(0);
            let s1: i32 = deva_to_ascii(caps.get(3).unwrap().as_str()).parse().unwrap_or(0);
            let s2: i32 = caps.get(4).map(|m| deva_to_ascii(m.as_str()).parse().unwrap_or(0)).unwrap_or(s1);
            if !(a >= 1 && a <= 8 && p >= 1 && p <= 4) { bad_sutra = true; break; }
            let pmax = max_pada[((a-1)*4 + (p-1)) as usize];
            if !(s1 >= 1 && s1 <= pmax && s1 <= s2 && s2 <= pmax) { bad_sutra = true; break; }
        }
        let gatir_gata_bad = FRegex::new(r"गतिर्गता(?!वत)(?=[,\s;)]|$)").unwrap().is_match(prov).unwrap_or(false);
        if bad_sutra || fake_sutra_phrases.iter().any(|fp| prov.contains(fp)) || gatir_gata_bad {
            hits.push(ln.clone());
            continue;
        }

        // 2. Bare `समासस्वरः` without explicit rule
        if prov.contains("समासस्वर") {
            let prov_no_61158 = FRegex::new(r"पा॰\s*६\.१\.१५८(?![०-९0-9])").unwrap().replace_all(prov, "");
            if !["पा॰","उणादि","फि॰"].iter().any(|k| prov_no_61158.contains(k)) {
                hits.push(ln.clone());
                continue;
            }
        }

        // 3. Rubber-stamped / bare मूल-पाठः etc
        if prov.contains("अनाम्नातम्") { hits.push(ln.clone()); continue; }
        if ["मूल-पाठः","आरण्यक-पाठः","एकाग्निकाण्ड-पाठः"].iter().any(|t| prov.contains(t))
            && !["पा॰","उणादि","फि॰","सामगान","स्तोभ","व्याहृति"].iter().any(|k| prov.contains(k)) {
            hits.push(ln.clone()); continue;
        }
        if prov.contains("पारिभाषिकः स्वरव्यत्ययः") && it.vyat && !has_us_accents(&it.r#ref) {
            hits.push(ln.clone()); continue;
        }

        // 4. ल्यप् misaccent
        if prov.contains("ल्यप्") && !prov.contains("नञ्") && !it.r#ref.contains('?') {
            let (_, mks) = syllables_with_marks(&it.r#ref);
            if !mks.is_empty() && !mks.last().unwrap().is_empty() { hits.push(ln.clone()); continue; }
            if it.r#ref.contains('-') {
                let first_mem = it.r#ref.split('-').next().unwrap_or("");
                if has_us_accents(first_mem) && upasarga_prefixes().contains(&bare_devanagari(first_mem).as_str()) {
                    // only gati prefixes set as in Python
                }
            }
            if it.r#ref.contains('-') {
                let first_mem = it.r#ref.split('-').next().unwrap_or("");
                let gati_set: HashSet<&str> = ["प्र","परा","अप","सम्","सं","सँ","सङ्","सञ्","सण्","सन्","अनु","अव","निस्","निर्","निः","निष्","निश्","दुस्","दुर्","दुः","दुष्","दुश्","वि","आ","नि","अधि","अपि","अति","सु","उत्","उद्","उच्","उज्","उन्","उल्","अभि","प्रति","परि","उप"].into_iter().collect();
                if has_us_accents(first_mem) && gati_set.contains(bare_devanagari(first_mem).as_str()) { hits.push(ln.clone()); continue; }
            }
        }

        // 5. ल्युट् / ल्युः misanalyzed as ६.१.२२३ antodātta
        let prov_primary = prov.split(';').next().unwrap_or(prov);
        if lyut_re.is_match(prov_primary).unwrap_or(false) && !it.r#ref.contains('?') && !lyut_antodatta_allow.iter().any(|al| prov.contains(al)) {
            if it.r#ref.contains('-') || prov_primary.contains("६.१.२२३") || prov_primary.contains("समासस्य") {
                let last_mem = it.r#ref.rsplit('-').next().unwrap_or(&it.r#ref);
                let re_na = FRegex::new(r"[क-हअ-औ][^-\s]*?[नण](?:(?:ा\u1cd3(?:य|त्|ः|न्|नि|भिः|भ्यः|नाम्|सु|म्)?)|(?:े\u1cd3(?:न|भ्यः|भिः|षु)?)|(?:ो\u1cd3ः)|(?:ौ\u1cd3)|(?:ी\u1cd3(?:ः|म्|भिः|भ्यः|नाम्|षु)?)|(?:[ंँः]?\u1cd3(?:म्|स्य|योः)?))$").unwrap();
                if re_na.is_match(last_mem).unwrap_or(false) { hits.push(ln.clone()); continue; }
            }
        }

        // 6. ण्वुल् / णल् missing लिति/६.१.१९३
        if (prov_primary.contains("ण्वुल्") || prov_primary.contains("णल्")) && prov_primary.contains("३.१.३")
            && !["६.१.१९३","लिति"].iter().any(|k| prov_primary.contains(k)) {
            hits.push(ln.clone()); continue;
        }

        // 7. शानच् / कानच् missing चित्/६.१.१६३/६.१.१८६
        if (prov_primary.contains("शानच्") || prov_primary.contains("कानच्")) && prov_primary.contains("३.१.३")
            && !["६.१.१६३","चित्","चितः","६.१.१८६","३.१.४","स्य","क्यच्","श्यन्"].iter().any(|k| prov_primary.contains(k)) {
            hits.push(ln.clone()); continue;
        }

        // 8. ण्यत् misattributed to ६.१.२१३
        if prov_primary.contains("ण्यत्") && (prov_primary.contains("यतोऽनावः") || prov_primary.contains("६.१.२१३")) {
            hits.push(ln.clone()); continue;
        }
    }
    hits
}

pub fn find_missing_commentator_attributions(pp_lines: &[String], available_commentators: &HashSet<String>) -> Vec<String> {
    if available_commentators.is_empty() { return vec![]; }
    let re = Regex::new(r"[—–]\s*(हरदत्त-सायणौ|भास्कर-सायणौ|सायण-भास्करौ|भट्टभास्करः|हरदत्तः|भास्करः|सायणः)(?:\s*(?:[,;)]|$))").unwrap();
    let mut hits = Vec::new();
    for ln in pp_lines {
        let items = parse_padapatha_items(ln);
        if items.is_empty() { continue; }
        let prov = &items[0].prov;
        if prov.is_empty() || prov.contains('"') || prov.contains('“') { continue; }
        let mut bad = false;
        for caps in re.captures_iter(prov) {
            let cname = caps.get(1).unwrap().as_str();
            let needed: Vec<&str> = match cname {
                "हरदत्त-सायणौ" => vec!["हरदत्तः","सायणः"],
                "भास्कर-सायणौ" | "सायण-भास्करौ" => vec!["भास्करः","सायणः"],
                "भट्टभास्करः" => vec!["भास्करः"],
                _ => vec![cname],
            };
            if needed.iter().any(|n| !available_commentators.contains(*n)) { bad = true; break; }
        }
        if bad { hits.push(ln.clone()); }
    }
    hits
}

pub fn find_tinanta_sutra_on_non_tinanta(pp_lines: &[String], nominal_homograph_checker: Option<&dyn Fn(&str, &str, &str, &str) -> bool>) -> Vec<String> {
    let tin_adhikara_re = FRegex::new(r"८\.१\.(?:२[८९]|[३४५][०-९]|६[०-८])(?![०-९])").unwrap();
    let negated_sutra_re = Regex::new(r"८\.१\.[०-९]+\s*न\s*प्रवर्तते|न\s*पा॰\s*८\.१\.").unwrap();
    let pronoun_non_tin: HashSet<&str> = ["अहम्","माम्","मा","मया","मह्यम्","मे","मत्","मम","मयि","आवाम्","नौ","वयम्","अस्मान्","नः","अस्माभिः","अस्मभ्यम्","अस्मत्","अस्माकम्","अस्मासु","त्वम्","त्वाम्","त्वा","त्वया","तुभ्यम्","ते","त्वत्","तव","त्वयि","युवाम्","वाम्","वान्","यूयम्","युष्मान्","वः","युष्माभिः","युष्मभ्यम्","युष्मत्","युष्माकम्","युष्मासु","सः","तम्","तेन","तस्मै","तस्मात्","तस्य","तस्मिन्","तौ","तान्","तैः","तेभ्यः","तेषाम्","तेषु","सा","ताम्","तया","तस्यै","तस्याः","तस्याम्","ताः","ताभिः","ताभ्यः","तासाम्","तासु","तत्","तद्","तानि","एषः","एतम्","एतेन","एतस्मै","एतस्मात्","एतस्य","एतस्मिन्","एषा","एताम्","एतस्यै","एतत्","एतद्","एते","एताः","एतानि","एनम्","एनाम्","एनत्","एनान्","अयम्","इमम्","अनेन","अस्मै","अस्मात्","अस्मिन्","इयम्","इमाम्","अनया","अस्यै","अस्याः","अस्याम्","इदम्","इमौ","इमे","इमान्","एभिः","एभ्यः","एषाम्","एषु","इमाः","आभिः","आभ्यः","आसाम्","आसु","इमानि","असौ","अमुम्","अमुना","अमुष्मै","अमुष्मात्","अमुष्य","अमुष्मिन्","अमू","अमी","अमून्","अमूः","अमूनि","यः","यम्","येन","यस्मै","यस्मात्","यस्य","यस्मिन्","या","याम्","यया","यस्यै","यस्याः","यस्याम्","यत्","यद्","यौ","ये","यान्","यैः","येभ्यः","येषाम्","येषु","याः","याभिः","याभ्यः","यासाम्","यासु","यावत्","तावत्","कम्","केन","कस्मै","कस्मात्","कस्य","कस्मिन्","का","काम्","किम्","के","काः","कानि"].into_iter().collect();
    let particle_gati_non_tin: HashSet<&str> = ["च","वा","उ","हि","नहि","ह","अह","इत्","चित्","स्म","किल","खलु","वै","एव","इव","न","नो","मो","नेत्","चेत्","कुवित्","कच्चित्","स्विद्","नु","सु","कम्","शम्","शमु","नमः","स्वस्ति","स्वाहा","स्वधा","वषट्","वट्","इह","चेह","नेह","अत्र","तत्र","यत्र","कुत्र","सर्वत्र","यदा","तदा","कदा","सदा","यथा","तथा","कथम्","एवम्","इति","अथ","अथो","उत","उतो","अद्य","श्वः","ह्यः","पुरा","पुनः","प्रातः","सायम्","उच्चैः","नीचैः","शनैः","अतः","ततः","यतः","पुरस्तात्","अभितः","परितः","सर्वतः","विश्वतः","अन्ततः","उत्तरतः","दक्षिणतः","पुरतः","पृष्ठतः","उभयतः","अन्यतः","अग्रतः","मध्यतः","परतः","स्वतः","एकतः","प्र","परा","अप","सम्","सं","सँ","अनु","अभि","निस्","निर्","निः","दुस्","दुर्","वि","आ","नि","अधि","अपि","अति","उत्","उद्","प्रति","परि","उप"].into_iter().collect();
    let verb_explicit_re = Regex::new(r"(?:√|लट्|लोट्|लिङ्|लङ्|लुङ्|लिट्|लेट्|लृट्|लृङ्|आशीर्लिङ्)").unwrap();
    let asya_upasargas: HashSet<&str> = ["वि","अप","नि","परा","प्र","उत्","उद्","अभि","सम्","सं","परि","अति"].into_iter().collect();
    let nom_prov_re = FRegex::new(r"(?:प्रातिपदिकम्|तत्पुरुष|बहुव्रीह|कर्मधारय|अव्ययीभाव|द्वन्द्व|समास|नञ्|(?<![अ-औक-ह])(?:क्तः|क्तिन्|शतृ|शानच्|ल्युट्|घञ्|ण्यत्|तव्यत्|तुमुन्|क्त्वा|ल्यप्|ष्यञ्)(?![अ-औक-ह]))").unwrap();
    let nom_endings = ["ायै","ायाः","ायाम्","ाभ्याम्","ेभ्यः","ाभ्यः","ृभ्यः","िभ्यः","ुभ्यः","ेभिः","ाभिः","िभिः","ुभिः","ृभिः","ेषु","ासु","िषु","ुषु","ृषु","ानाम्","ीनाम्","ूनाम्","ॄणाम्"];
    let hi_clause_breakers: HashSet<&str> = ["मा","नो","शमु","उ","तस्मै","तत्","सः","अथ","यत्र","यः","यत्"].into_iter().collect();

    let parsed: Vec<_> = pp_lines.iter().map(|ln| parse_padapatha_items(ln)).collect();
    let mut items = Vec::new();
    for itl in &parsed { if itl.len()!=1 { return vec![]; } items.push(itl[0].clone()); }
    let bares: Vec<String> = items.iter().map(|it| bare_devanagari(&it.r#ref)).collect();

    let mut hits = Vec::new();
    for (i, (ln, it)) in pp_lines.iter().zip(items.iter()).enumerate() {
        let bare = &bares[i];
        if it.r#ref.contains('?') { continue; }
        if tin_adhikara_re.is_match(&it.prov).unwrap_or(false) && !negated_sutra_re.is_match(&it.prov) {
            let prev_bare = if i>0 { bares[i-1].clone() } else { String::new() };
            let mut bad = false;
            if (bare=="याः" && ["√या","याति","यातेः","लुङ्","लङ्","लेट्"].iter().any(|k| it.prov.contains(k)))
                || (bare=="एताम्" && ["लोट्","√इ"].iter().any(|k| it.prov.contains(k))) {
                if nom_prov_re.is_match(&it.prov).unwrap_or(false) { bad = true; }
            } else if pronoun_non_tin.contains(bare.as_str()) || particle_gati_non_tin.contains(bare.as_str()) {
                bad = true;
            } else if bare == "अस्य" {
                let (_, mks) = syllables_with_marks(&it.r#ref);
                if mks == vec!["".to_string(), "U".to_string()] {
                    bad = true;
                } else if items.len() > 1 && !asya_upasargas.contains(prev_bare.as_str()) && !["अस्यत","असन","क्षिप","लोट्"].iter().any(|k| it.prov.contains(k)) {
                    bad = true;
                }
            } else if nom_prov_re.is_match(&it.prov).unwrap_or(false) {
                bad = true;
            } else if bare.ends_with("स्य") && bare != "अस्य" && bare != "दुवस्य"
                && !(bare=="स्य" && (upasarga_prefixes().contains(&prev_bare.as_str()) || verb_explicit_re.is_match(&it.prov)))
                && !["स्यति","स्यते","स्यसि","स्यथ","स्यामि","स्यामः","स्यन्ते","स्यन्ति","स्यस्व"].iter().any(|suf| bare.ends_with(suf)) {
                bad = true;
            } else if nom_endings.iter().any(|e| bare.ends_with(e))
                && !(bare=="यायाः" && ["लिङ्","√या","याति","यातेः"].iter().any(|k| it.prov.contains(k))) {
                bad = true;
            } else if let Some(cb) = nominal_homograph_checker {
                if cb(bare, &it.r#ref, &it.prov, &prev_bare) { bad = true; }
            }
            if bad { hits.push(ln.clone()); continue; }
        }

        if it.prov.contains("८.१.३४") && !negated_sutra_re.is_match(&it.prov) {
            let hi_indices: Vec<usize> = bares.iter().enumerate().filter_map(|(k,b)| if b=="हि" || b=="नहि" { Some(k) } else { None }).collect();
            if hi_indices.is_empty() { hits.push(ln.clone()); continue; }
            let last_hi = hi_indices.iter().copied().filter(|k| *k < i).max();
            if last_hi.is_none() {
                if hi_indices.contains(&(i+1)) { continue; }
                hits.push(ln.clone()); continue;
            }
            let last_hi = last_hi.unwrap();
            if it.vyat && !has_us_accents(&it.ar) && has_us_accents(&it.r#ref) {
                let between_b = &bares[last_hi+1..i];
                let between_it = &items[last_hi+1..i];
                if between_b.iter().any(|b| hi_clause_breakers.contains(b.as_str()))
                    || between_it.iter().any(|bi| bi.prov.contains("६.१.१९८") || bi.prov.contains("पादाद")) {
                    hits.push(ln.clone());
                    continue;
                }
            }
        }
    }
    hits
}

pub fn find_fake_sandhi_svara_arrows(pp_lines: &[String], mula_clean: &str) -> Vec<String> {
    let parsed_per_ln: Vec<Vec<crate::sanskrit::accent::reconciler::PadapathaItem>> =
        pp_lines.iter().map(|ln| parse_padapatha_items(ln)).collect();
    if parsed_per_ln.iter().any(|x| x.len() != 1) {
        return Vec::new();
    }
    let items: Vec<crate::sanskrit::accent::reconciler::PadapathaItem> =
        parsed_per_ln.into_iter().map(|mut x| x.remove(0)).collect();
    if !items.iter().any(|it| it.vyat) {
        return Vec::new();
    }

    let mut s_mula = Regex::new(r"\[\[[^\]]*\]\]").unwrap().replace_all(mula_clean, " ").to_string();
    s_mula = Regex::new(r"\([^)]*/[^)]*\)").unwrap().replace_all(&s_mula, " ").to_string();
    s_mula = Regex::new(r"\(\d+\)|\[\d+\]").unwrap().replace_all(&s_mula, " ").trim().to_string();
    let has_mula_accents = s_mula.chars().any(|ch| matches!(ch, '\u{0951}' | '\u{0952}' | '\u{1cd3}' | '\u{1cd9}'));

    let mut vp_pieces = Vec::new();
    let mut pp_keys: Vec<(String, String)> = Vec::new();
    let mut pp_meta: Vec<(usize, usize)> = Vec::new();
    let mut pp_refs: Vec<String> = Vec::new();
    let mut member_starts: HashSet<usize> = HashSet::new();
    let mut pp_si_to_mula: std::collections::HashMap<usize, (usize, usize, Vec<usize>)> = std::collections::HashMap::new();
    let mut item_pp_sis: std::collections::HashMap<usize, Vec<usize>> = (0..items.len()).map(|ii| (ii, Vec::new())).collect();
    let mut us_mula = String::new();

    if has_mula_accents {
        us_mula = if s_mula.contains('\u{1cd3}') || s_mula.contains('\u{1cd9}') {
            s_mula.clone()
        } else {
            let params = sanscript::accent::UsAccentParams {
                udatta: "᳓".to_string(),
                svarita_new: "᳙".to_string(),
                pauses: LINE_BREAK_PAUSES.to_string(),
                skip_pattern: r"\+\+\+(?:.+?)\+\+\+".to_string(),
                sannatara_new: String::new(),
                dep_svarita_new: String::new(),
            };
            sanscript::accent::to_us_accents(&s_mula, &params)
        };
        vp_pieces = extract_vp_pieces(&us_mula);
        if !vp_pieces.is_empty() {
            let (pk, pm, pr, _) = flatten_pp_syllables(&items);
            pp_keys = pk;
            pp_meta = pm;
            pp_refs = pr;
            let mut vp_keys: Vec<(String, String)> = Vec::new();
            let mut vp_meta: Vec<(usize, usize)> = Vec::new();
            for (pi, pc) in vp_pieces.iter().enumerate() {
                for (vsi, kv) in pc.keys.iter().enumerate() {
                    vp_keys.push(kv.clone());
                    vp_meta.push((pi, vsi));
                }
            }
            member_starts = pp_member_starts(&items);
            let pc_syl_sources = map_pp_to_vp_syllables(&us_mula, &vp_pieces, &pp_keys, &pp_meta, &vp_keys, &vp_meta, &member_starts);
            for (pi, pc_s) in pc_syl_sources.iter().enumerate() {
                for (vsi, srcs) in pc_s.iter().enumerate() {
                    for src in srcs {
                        for &psi in src {
                            pp_si_to_mula.insert(psi, (pi, vsi, src.clone()));
                        }
                    }
                }
            }
            for (psi, &(ii, _)) in pp_meta.iter().enumerate() {
                if let Some(v) = item_pp_sis.get_mut(&ii) {
                    v.push(psi);
                }
            }
        }
    }

    let spaced_yan_re = Regex::new(r"[यवरल]्\s+[अ-औ]").unwrap();
    let mut hits = Vec::new();
    for (ii, (ln, it)) in pp_lines.iter().zip(items.iter()).enumerate() {
        if !it.vyat || it.r#ref.contains('?') { continue; }
        if ["नश्यति", "लुप्त", "पाठभेद"].iter().any(|t| it.prov.contains(t)) { continue; }
        let same_bare = bare_devanagari(&it.ar) == bare_devanagari(&it.r#ref)
            || {
                let ar_opts: HashSet<String> = word_to_slp_options(&it.ar).into_iter().collect();
                word_to_slp_options(&it.r#ref).into_iter().any(|o| ar_opts.contains(&o))
            };
        if !same_bare { continue; }

        let (ks_ar, mks_ar) = syllables_with_marks(&it.ar);
        let (ks_rf, mks_rf) = syllables_with_marks(&it.r#ref);
        if ks_ar == ks_rf && mks_ar == mks_rf {
            hits.push(ln.clone());
            continue;
        }

        if vp_pieces.is_empty() { continue; }
        let psis = match item_pp_sis.get(&ii) {
            Some(v) if !v.is_empty() => v,
            _ => continue,
        };

        let unmapped: Vec<usize> = psis.iter().copied().filter(|psi| !pp_si_to_mula.contains_key(psi)).collect();
        let check_psis: &[usize] = if !unmapped.is_empty() {
            let last_psi = *psis.last().unwrap();
            if unmapped.len() == 1
                && psis.len() >= 2
                && unmapped[0] == last_psi
                && pp_refs[last_psi].is_empty()
                && ["i", "u", "r", "l"].contains(&pp_keys[last_psi].1.as_str())
                && spaced_yan_re.is_match(&us_mula)
            {
                &psis[..psis.len() - 1]
            } else {
                continue;
            }
        } else {
            psis.as_slice()
        };

        let mut prev_pos: Option<(usize, usize)> = None;
        for p_prev in (0..check_psis[0]).rev() {
            if let Some(&(pi, vsi, _)) = pp_si_to_mula.get(&p_prev) {
                prev_pos = Some((pi, vsi));
                break;
            }
        }
        let mut next_pos: Option<(usize, usize)> = None;
        for p_next in (*psis.last().unwrap() + 1)..pp_keys.len() {
            if let Some(&(pi, vsi, _)) = pp_si_to_mula.get(&p_next) {
                next_pos = Some((pi, vsi));
                break;
            }
        }
        let first_pos = (pp_si_to_mula[&check_psis[0]].0, pp_si_to_mula[&check_psis[0]].1);
        let last_psi_chk = *check_psis.last().unwrap();
        let last_pos = (pp_si_to_mula[&last_psi_chk].0, pp_si_to_mula[&last_psi_chk].1);
        if prev_pos.map_or(false, |pp| first_pos < pp) || next_pos.map_or(false, |np| last_pos > np) {
            continue;
        }

        let mut all_match = true;
        for &psi in check_psis {
            let (pi, vsi, ref src) = pp_si_to_mula[&psi];
            let pc = &vp_pieces[pi];
            let mula_mk = &pc.old_mks[vsi];
            let next_starts_av = (pi + 1 < vp_pieces.len()) && vp_pieces[pi + 1].old.starts_with('ऽ');

            if src.len() == 1 {
                let ref_mk = &pp_refs[psi];
                if mula_mk == ref_mk { continue; }
                if ref_mk == "S" && mula_mk.is_empty() && has_post_udatta_svarita_in_mula(&s_mula, &bare_devanagari(&it.r#ref), LINE_BREAK_PAUSES) {
                    continue;
                }
                all_match = false;
                break;
            }

            let s_first = src[0];
            let (i_first, si_first) = pp_meta[s_first];
            let (i_second, _) = pp_meta[src[1]];
            if i_first != i_second
                && si_first == item_pp_sis[&i_first].len().saturating_sub(1)
                && sanscript::accent::strip_accents(&items[i_first].r#ref).ends_with('्')
            {
                all_match = false;
                break;
            }

            let valid_mks: HashSet<String> = if src.len() == 2 {
                let (s1, s2) = (src[0], src[1]);
                let (_, si2) = pp_meta[s2];
                let (mut vm, _) = merged_valid_marks(
                    &pp_refs,
                    &pp_keys,
                    pc,
                    vsi,
                    s1,
                    s2,
                    next_starts_av,
                    true,
                    false,
                    si2 == 0 || member_starts.contains(&s2),
                    &[],
                );
                if pp_refs[s1].is_empty() && pp_refs[s2] == "U" {
                    vm = ["U".to_string()].into_iter().collect();
                }
                vm
            } else {
                let r_marks: Vec<&str> = src.iter().map(|&sx| pp_refs[sx].as_str()).collect();
                let mut vm: HashSet<String> = if r_marks.contains(&"U") {
                    ["U".to_string()].into_iter().collect()
                } else if r_marks.contains(&"S") {
                    ["S".to_string()].into_iter().collect()
                } else {
                    [String::new()].into_iter().collect()
                };
                if r_marks[0] == "U" && r_marks[1..].iter().all(|&x| x.is_empty()) {
                    vm = ["U".to_string(), "S".to_string()].into_iter().collect();
                }
                vm
            };

            if !valid_mks.contains(mula_mk.as_str()) {
                all_match = false;
                break;
            }
        }

        if all_match {
            hits.push(ln.clone());
        }
    }
    hits
}

pub fn find_uncounted_corpus_tags(pp_lines: &[String]) -> Vec<String> {
    let re = FRegex::new(r"\*(?:TS|RV|TB|TK|AV|ŚB|SB-M|SB-K|VS-M|VS-K|VS|KS|MS)\*(?!-\d)").unwrap();
    let mut hits=Vec::new();
    for ln in pp_lines { let items=parse_padapatha_items(ln); if items.is_empty(){continue;} if re.is_match(&items[0].prov).unwrap_or(false){ hits.push(ln.clone()); } }
    hits
}


pub fn validate_padapatha_block(
  header: &str,
  pp_body: &str,
  mula_body: &str,
  vp_body: &str,
  verified_prakrtibhava_pairs: Option<&HashSet<(String,String)>>,
  check_hiatus: bool,
  check_zero_accent: bool,
  check_unresolved_arrows: bool,
  check_upasarga_tinanta: bool,
  forbid_compound_upasarga_tinanta: bool,
  forbid_zero_abbreviation: bool,
  forbid_dubious_sources: bool,
  forbid_uncounted_corpus_tags: bool,
  forbid_rubberstamp_provenance: bool,
  check_nighata_arrows: bool,
  check_gati_kta: bool,
  check_homographs: bool,
  check_fake_sandhi_arrows: bool,
  vidyut_simplex_checker: Option<&dyn Fn(&str)->bool>,
  nominal_homograph_checker: Option<&dyn Fn(&str,&str,&str,&str)->bool>,
) -> Vec<AccentValidationIssue> {
  let mut issues: Vec<AccentValidationIssue> = Vec::new();
  let hdr_err = check_padapatha_header(header, pp_body);
  if let Some(h) = hdr_err { issues.push(h); }

  let pp_lines: Vec<String> = pp_body.lines().map(|ln| ln.trim().to_string()).filter(|ln| ln.starts_with("- ")).collect();
  for ln in find_virama_matra_glitches(&pp_lines) { issues.push(AccentValidationIssue{kind:"virama_matra_glitch".into(), message:"Invalid virāma+mātrā in padapāṭha".into(), line:ln}); }

  if forbid_zero_abbreviation {
    let re0 = Regex::new(r"[\u0905-\u0939][\u093e-\u094d\u0901-\u0903]*\u0966").unwrap();
    for ln in &pp_lines { if re0.is_match(ln) { issues.push(AccentValidationIssue{kind:"zero_abbrev_sign".into(), message:"Use Devanagari abbreviation sign पा॰ (U+0970), never digit-zero पा\u{0966} (U+0966)".into(), line:ln.clone()}); } }
  }

  if forbid_dubious_sources {
    for ln in find_forbidden_accent_sources(&pp_lines) { issues.push(AccentValidationIssue{kind:"forbidden_accent_source".into(), message:"Dubious accent sources *TA* and *EK* are forbidden in पद-पाठः (यान्त्रिकः) (*ŚB* is allowed)".into(), line:ln}); }
  }

  for ln in &pp_lines {
    let bad_zero = FRegex::new(r"\*[A-Za-zŚś][A-Za-z0-9Śś-]*\*-0(?![/0-9])").unwrap().is_match(ln).unwrap_or(false)
      || {
        let mut bad=false;
        let re = Regex::new(r"\*[A-Za-zŚś][A-Za-z0-9Śś-]*\*-(\d+)/(\d+)\b").unwrap();
        for c in re.captures_iter(ln) { let m_cnt: i32=c.get(1).unwrap().as_str().parse().unwrap_or(0); let n_cnt: i32=c.get(2).unwrap().as_str().parse().unwrap_or(0); if n_cnt<=0 || n_cnt<=m_cnt { bad=true; break; } }
        bad
      };
    if bad_zero { issues.push(AccentValidationIssue{kind:"zero_corpus_count".into(), message:"Corpus occurrence count must be positive (-M with M>=1, or -M/N with N>M>=0 and N>=1), never bare *-0 or *-M/0".into(), line:ln.clone()}); }
  }

  if forbid_uncounted_corpus_tags {
    for ln in find_uncounted_corpus_tags(&pp_lines) { issues.push(AccentValidationIssue{kind:"uncounted_corpus_tag".into(), message:"Corpus tag (*TS*, *RV*, *TB*, *TK*, *AV*, *ŚB*, *SB-M*, *SB-K*, *VS-M*, *VS-K*, *VS*, *KS*, *MS*) lacks positive -N frequency count".into(), line:ln}); }
  }

  if forbid_rubberstamp_provenance {
    for ln in find_invalid_or_rubberstamp_provenance(&pp_lines) { issues.push(AccentValidationIssue{kind:"invalid_or_rubberstamp_provenance".into(), message:"Fake/out-of-bounds पा॰ sūtra, bare समासस्वरः, misaccented ल्यप्, or unanalyzed मूल-पाठः/अनाम्नातम् provenance".into(), line:ln}); }
  }

  for ln in find_malformed_arrows(&pp_lines) { issues.push(AccentValidationIssue{kind:"malformed_arrow".into(), message:"Multiple arrows on a single padapāṭha bullet".into(), line:ln}); }

  if check_unresolved_arrows {
    for ln in find_unresolved_question_arrows(&pp_lines) { issues.push(AccentValidationIssue{kind:"unresolved_arrow".into(), message:"Unresolved → **?** placeholder in padapāṭha".into(), line:ln}); }
  }

  if check_gati_kta {
    for ln in find_bad_gati_kta_purvapadas(&pp_lines) { issues.push(AccentValidationIssue{kind:"bad_gati_kta_purvapada".into(), message:"Gati+kta pūrvapada places udātta on -ta instead of gati (पा॰ ६.२.४९ गतिरनन्तरः + ६.२.१)".into(), line:ln}); }
  }

  let has_inherited_note = get_inherited_padapatha_source(pp_body).is_some();
  if check_zero_accent {
    for ln in find_unlicensed_unaccented_padas(&pp_lines, has_inherited_note) { issues.push(AccentValidationIssue{kind:"unlicensed_anudatta".into(), message:"Zero-accent pada violates पा॰ ६.१.१५८ without explicit पा॰ ८.१.* / २.४.* nighāta rule".into(), line:ln}); }
  }

  if check_upasarga_tinanta {
    for ln in find_unsplit_upasarga_tinantas(&pp_lines, forbid_compound_upasarga_tinanta, vidyut_simplex_checker) {
      let msg = if forbid_compound_upasarga_tinanta {
        "Tiṅanta retains unseparated upasarga (must split upasarga into its own bullet) or misclassifies nominal/kṛdanta"
      } else {
        "Main-clause पा॰ ८.१.२८ tiṅanta retains unseparated upasarga or misclassifies nominal/kṛdanta"
      };
      issues.push(AccentValidationIssue{kind:"unsplit_upasarga_tinanta".into(), message: msg.into(), line:ln});
    }
  }

  for ln in find_multi_udatta_padas(&pp_lines) { issues.push(AccentValidationIssue{kind:"multi_udatta".into(), message:"Pada carries >1 accent violating पा॰ ६.१.१५८ without पा॰ ६.२.१४०/१४१ license".into(), line:ln}); }

  let mut mula_clean = mula_body.trim().to_string();
  mula_clean = Regex::new(r"(?m)^\[\^[^\]]+\]:.*$").unwrap().replace_all(&mula_clean, "").to_string();
  mula_clean = Regex::new(r"\[\^[^\]]+\]").unwrap().replace_all(&mula_clean, "").to_string();
  mula_clean = Regex::new(r"\+\+\+\([^)]*\)\+\+\+").unwrap().replace_all(&mula_clean, "").to_string();
  mula_clean = Regex::new(r"\[\[([^|\]]*)\|([^\]]*)\]\]").unwrap().replace_all(&mula_clean, "$1").to_string();
  for ln in find_false_post_udatta_svarita_arrows(&pp_lines, &mula_clean) { issues.push(AccentValidationIssue{kind:"false_svarita_arrow".into(), message:"Classical ॑ after udātta allows ᳙ without vyatyasta arrow".into(), line:ln}); }

  if check_nighata_arrows {
    for ln in find_false_nighata_arrows(&pp_lines, &mula_clean) { issues.push(AccentValidationIssue{kind:"false_nighata_arrow".into(), message:"False पा॰ ८.१.२८/८.१.१९ de-accenting arrow at पादादि (८.१.१८), after तिङ्, after पादादि-आमन्त्रित (८.१.७२), चवायोगे (८.१.५९), or in यद्वृत्त/हि clause (८.१.६६/८.१.३४)".into(), line:ln}); }
  }

  if check_homographs {
    for ln in find_suspect_homograph_accents(&pp_lines, &mula_clean) { issues.push(AccentValidationIssue{kind:"suspect_homograph_accent".into(), message:"Sense-sensitive homograph or parasavarṇa ablative uses unjustified rare/wrong-sense accent or case".into(), line:ln}); }
  }

  for ln in find_tinanta_sutra_on_non_tinanta(&pp_lines, nominal_homograph_checker) { issues.push(AccentValidationIssue{kind:"tinanta_sutra_misapplied".into(), message:"Tiṅ-adhikāra sūtra (पा॰ ८.१.२८–६८, e.g. हि च ८.१.३४ / यद्वृत्तान्नित्यम् ८.१.६६) misapplied to non-tiṅanta or across हि clause boundary".into(), line:ln}); }

  for ln in find_missing_aa_upasarga_splits(&pp_lines) { issues.push(AccentValidationIssue{kind:"missing_aa_upasarga_split".into(), message:"Final udātta before अ-verb or double-canceling आ + अ-verb arrows indicates आ᳓ + verb sandhi (पा॰ ८.२.५)".into(), line:ln}); }

  if check_fake_sandhi_arrows {
    for ln in find_fake_sandhi_svara_arrows(&pp_lines, &mula_clean) { issues.push(AccentValidationIssue{kind:"fake_sandhi_svara_arrow".into(), message:"Fake vyatyasta arrow: ref pada under sandhi (पा॰ ६.१.७७/८७/८८/१०१/१०९ + पा॰ ८.२.४–६) already produces मूलम्'s exact svara".into(), line:ln}); }
  }

  if check_hiatus {
    for (w1,w2,span) in find_unexplained_aa_hiatuses(&pp_lines, &mula_clean, verified_prakrtibhava_pairs) { issues.push(AccentValidationIssue{kind:"aa_hiatus".into(), message: format!("Uncoalesced -अ/-आ + vowel hiatus {} + {}", w1,w2), line:span}); }
  }

  if !vp_body.is_empty() {
    for msg in find_vp_integrity_issues(vp_body) { issues.push(AccentValidationIssue{kind:"vp_integrity".into(), message: msg, line:String::new()}); }
  }
  issues
}

pub fn validate_accented_markdown(
  text: &str,
  verified_prakrtibhava_pairs: Option<&HashSet<(String,String)>>,
  check_html_balance: bool,
  check_hiatus: bool,
  check_vp: bool,
  forbid_compound_upasarga_tinanta: Option<bool>,
  forbid_zero_abbreviation: Option<bool>,
  forbid_uncounted_corpus_tags: Option<bool>,
  forbid_rubberstamp_provenance: bool,
  check_fake_sandhi_arrows: Option<bool>,
  vidyut_simplex_checker: Option<&dyn Fn(&str)->bool>,
  nominal_homograph_checker: Option<&dyn Fn(&str,&str,&str,&str)->bool>,
) -> Vec<AccentValidationIssue> {
  let mut issues: Vec<AccentValidationIssue> = Vec::new();
  if check_html_balance {
    // matches Python: include_seeker.has_balanced_tags(text)
    let balanced = md_curation::content_processor::include::seeker::has_balanced_tags(text, false, true);
    if !balanced { issues.push(AccentValidationIssue { kind:"tag_unbalanced".into(), message:"Mismatched <details> or <div> closing tags".into(), line:String::new() }); }
  }

  let dmatches = md_curation::content_processor::details::common::parse_details(text, None, true, true, false, false);
  let blocks: Vec<(usize,usize,String,String)> = match dmatches {
    Ok(v) => v.into_iter().map(|d| (d.start, d.end, d.title.trim().to_string(), d.body_raw)).collect(),
    Err(_) => Vec::new(),
  };

  let mut doc_commentators: HashSet<String> = HashSet::new();
  for (_,_,bh,_) in &blocks {
    if bh.contains("हरदत्त") { doc_commentators.insert("हरदत्तः".to_string()); }
    if bh.contains("भास्कर") && !bh.contains("विनियोग") && !bh.contains("अवतारिका") { doc_commentators.insert("भास्करः".to_string()); }
    if bh.contains("सायण") && !bh.contains("विनियोग") { doc_commentators.insert("सायणः".to_string()); }
  }
  let has_kanva_sb_doc = text.contains("<summary>C R Swaminathan</summary>")
    || text.contains("<summary>मूलम् - काण्व-ब्राह्मणम्</summary>")
    || blocks.iter().any(|(_,_,bh,bb)| (bh=="मूलम्" || bh=="मूलम् - काण्व-ब्राह्मणम्" || bh=="मूलम् - काण्वम्") && bb.contains('\u{1CD8}'));

  for i in 0..blocks.len() {
    let (spos, _, ref hdr, ref body) = blocks[i];
    if !hdr.starts_with("पद-पाठः (यान्त्रिकः") { continue; }
    let mut mula_b = String::new();
    let mut mula_prio: i32 = -1;
    let mut vp_b = String::new();
    let mut is_sb_cluster = false;
    let mut j: isize = i as isize - 1;
    while j >= 0 {
      let (_, je, ref jh, ref jb) = blocks[j as usize];
      if jh.starts_with("पद-पाठः (यान्त्रिकः") { break; }
      if spos >= je { if let Some(slice) = text.get(je..spos) { if slice.contains("\n##") { break; } } else { /* unsafe boundary, skip */ } }
      if spos > je && (spos - je) > 40000 { break; }
      if jh == "मूलम् - Weber" || jh == "मूलम् - श्रीधरादि" || jh == "मूलम् - माध्यन्दिन-ब्राह्मणम्" || jh == "मूलम् - काण्व-ब्राह्मणम्" || jh == "मूलम् - माध्यन्दिनम्" || jh == "मूलम् - काण्वम्" || (jh == "मूलम्" && (jb.contains('\u{1CD8}') || has_kanva_sb_doc)) {
        is_sb_cluster = true;
      }
      if jh.starts_with("मूलम्") {
        let prio = if jh.contains("Weber") { 3 } else if jh.contains("श्रीधरादि") { 2 } else if jh.contains("विस्वर") || jh.contains("Makoto") { 0 } else { 1 };
        if prio > mula_prio { mula_b = jb.clone(); mula_prio = prio; }
      }
      if check_vp && vp_b.is_empty() && jh.starts_with("विश्वास-प्रस्तुतिः") { vp_b = jb.clone(); }
      j -= 1;
    }
    let forbid_up_tin = forbid_compound_upasarga_tinanta.unwrap_or(is_sb_cluster);
    let forbid_zero_ab = forbid_zero_abbreviation.unwrap_or(true);
    let forbid_unc_tags = forbid_uncounted_corpus_tags.unwrap_or(!is_sb_cluster);
    let chk_fake_sandhi = check_fake_sandhi_arrows.unwrap_or(!is_sb_cluster);
    issues.extend(validate_padapatha_block(
      hdr,
      body,
      &mula_b,
      &vp_b,
      verified_prakrtibhava_pairs,
      check_hiatus,
      true, // check_zero_accent
      true, // check_unresolved_arrows
      true, // check_upasarga_tinanta
      forbid_up_tin,
      forbid_zero_ab,
      true, // forbid_dubious_sources
      forbid_unc_tags,
      forbid_rubberstamp_provenance,
      true, // check_nighata_arrows
      true, // check_gati_kta
      true, // check_homographs
      chk_fake_sandhi,
      vidyut_simplex_checker,
      nominal_homograph_checker,
    ));
    if !doc_commentators.is_empty() {
      let pp_lines: Vec<String> = body.lines().map(|ln| ln.trim().to_string()).filter(|ln| ln.starts_with("- ")).collect();
      for ln in find_missing_commentator_attributions(&pp_lines, &doc_commentators) {
        issues.push(AccentValidationIssue { kind:"missing_commentator_attribution".into(), message:"Trailing commentator attribution (— हरदत्तः/भास्करः/सायणः) cites a commentator absent from this document".into(), line:ln });
      }
    }
  }
  issues
}

pub fn validate_paired_vp_and_tk(
  vp_text: &str,
  tk_text: &str,
  verified_prakrtibhava_pairs: Option<&HashSet<(String,String)>>,
  check_html_balance: bool,
  check_hiatus: bool,
  forbid_zero_abbreviation: Option<bool>,
  forbid_uncounted_corpus_tags: bool,
  forbid_rubberstamp_provenance: bool,
  check_fake_sandhi_arrows: Option<bool>,
  vidyut_simplex_checker: Option<&dyn Fn(&str)->bool>,
  nominal_homograph_checker: Option<&dyn Fn(&str,&str,&str,&str)->bool>,
) -> Vec<AccentValidationIssue> {
  let js_tk = crate::sanskrit::accent::reconciler::find_js_include_spans(tk_text);
  let cmap_tk = md_curation::charmap::CharMap::new(tk_text);
  // strip spans (find_js_include_spans returns char offsets; convert to byte offsets)
  let mut tk_outer = String::new();
  let mut last = 0usize;
  for (a_c, b_c) in &js_tk {
    let a = cmap_tk.byte_index(*a_c);
    let b = cmap_tk.byte_index(*b_c);
    if a > last { tk_outer.push_str(&tk_text[last..a]); }
    if b > last { last = b; }
  }
  tk_outer.push_str(&tk_text[last..]);
  let mut issues: Vec<AccentValidationIssue> = Vec::new();
  if check_html_balance && !md_curation::content_processor::include::seeker::has_balanced_tags(tk_text, false, true) {
    issues.push(AccentValidationIssue { kind:"tag_unbalanced".into(), message:"Mismatched <details> or <div> closing tags".into(), line:String::new() });
  }
  issues.extend(validate_accented_markdown(
      &tk_outer,
      verified_prakrtibhava_pairs,
      false,
      check_hiatus,
      false,
      None,
      forbid_zero_abbreviation,
      Some(forbid_uncounted_corpus_tags),
      forbid_rubberstamp_provenance,
      check_fake_sandhi_arrows,
      vidyut_simplex_checker,
      nominal_homograph_checker,
  ));
  let vp_body = if vp_text.starts_with("+++") {
      let parts: Vec<&str> = vp_text.splitn(3, "+++").collect();
      if parts.len()==3 { parts[2].to_string() } else { vp_text.to_string() }
  } else { vp_text.to_string() };
  let js_vp = crate::sanskrit::accent::reconciler::find_js_include_spans(&vp_body);
  let cmap_vp = md_curation::charmap::CharMap::new(&vp_body);
  let mut vp_outer = String::new();
  let mut last2 = 0usize;
  for (a_c, b_c) in &js_vp {
    let a = cmap_vp.byte_index(*a_c);
    let b = cmap_vp.byte_index(*b_c);
    if a > last2 { vp_outer.push_str(&vp_body[last2..a]); }
    if b > last2 { last2 = b; }
  }
  vp_outer.push_str(&vp_body[last2..]);
  for msg in find_vp_integrity_issues(&vp_outer) { issues.push(AccentValidationIssue { kind:"vp_integrity".into(), message: msg, line:String::new() }); }
  issues
}

pub fn validate_padapatha_block_auto(header: &str, pp_body: &str) -> Vec<AccentValidationIssue> {
    validate_padapatha_block(
        header,
        pp_body,
        "",
        "",
        None,
        true,
        true,
        true,
        true,
        false,
        false,
        true,
        true,
        false,
        true,
        true,
        true,
        true,
        Some(&super::kosha::is_vidyut_simplex_tinanta),
        Some(&super::kosha::nominal_tin_homograph_check),
    )
}

pub fn validate_accented_markdown_auto(text: &str) -> Vec<AccentValidationIssue> {
    validate_accented_markdown(
        text,
        None,
        true,
        true,
        true,
        None,
        None,
        None,
        false,
        None,
        Some(&super::kosha::is_vidyut_simplex_tinanta),
        Some(&super::kosha::nominal_tin_homograph_check),
    )
}

pub fn validate_paired_vp_and_tk_auto(vp_text: &str, tk_text: &str) -> Vec<AccentValidationIssue> {
    validate_paired_vp_and_tk(
        vp_text,
        tk_text,
        None,
        true,
        true,
        None,
        true,
        false,
        None,
        Some(&super::kosha::is_vidyut_simplex_tinanta),
        Some(&super::kosha::nominal_tin_homograph_check),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_paired_vp_and_tk_utf8_js_include_no_panic() {
        let vp = "+++\ntitle = \"देवो वस् सविता\"\n+++\n\nदेवो᳓ वः सविता᳓ ।\n<div class=\"js_include\" url=\"/foo/bar.md\"></div>\n";
        let tk = "---\ntitle: देवो वस् सविता\n---\n\n<details><summary>मूलम्</summary>\n\nदे॒वो वः॑ सवि॒ता ।\n</details>\n<div class=\"js_include\" url=\"/foo/baz.md\">\n<details><summary>टीका</summary>\n\nदेवो वः ।\n</details>\n</div>\n";
        let issues = validate_paired_vp_and_tk(vp, tk, None, true, true, None, true, false, None, None, None);
        assert!(issues.iter().all(|i| i.kind != "tag_unbalanced"), "unexpected issues: {issues:?}");
    }
}
