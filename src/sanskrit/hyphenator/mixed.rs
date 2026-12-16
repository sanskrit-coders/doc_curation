//! Port of pure helpers from `doc_curation.sanskrit.hyphenator.mixed`.
//! The markdown orchestration stays in Python shell (depends on guards/md_curation).

use fancy_regex::Regex as FRegex;
use std::collections::HashSet;

fn dev_word_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[\u0900-\u0963\u0971-\u097f]+").unwrap())
}
fn sanskrit_marker_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r####"[ःऽ॥]|[\u0915-\u0939]\u094d(?:\s|$|[।॥"'’”\)])"####).unwrap())
}

pub fn default_non_sanskrit_words() -> HashSet<String> {
    let words = [
        "है", "हैं", "था", "थी", "थे", "का", "की", "के", "को", "में", "से", "पर", "ने", "और", "या",
        "यह", "वह", "कि", "नहीं", "भी", "ही", "तो", "हो", "गया", "गई", "गए", "रहा", "रही", "रहे",
        "कर", "कहा", "करते", "कहते", "लिखा", "होता", "होती", "होते", "उसी", "हमने", "हमारा", "हमारी",
        "उनके", "इनके", "उनका", "उनकी", "जिस", "जब", "तब", "क्योंकि", "लेकिन", "जैसे", "ऐसे",
        "यहाँ", "वहाँ", "जहाँ", "कहाँ", "कब", "कौन", "क्या", "कोई", "कुछ", "सब", "सभी", "अपने", "अपनी",
        "अपना", "करने", "वाले", "वाली", "वाला", "लिए", "साथ", "बाद", "पहले", "बिना", "द्वारा",
        "सकता", "सकती", "सकते", "जाता", "जाती", "जाते", "दिया", "दिए", "दी", "लिया", "ली",
        "हुआ", "हुई", "हुए", "कहकर", "बताया", "बताते", "मानते", "किया", "किए", "छपे", "छपा",
        "लगता", "बनकर", "दिखाया", "पड़ता", "चाहिए", "परन्तु", "परंतु", "किन्तु", "एक", "दो", "तीन",
        "इसमें", "उसमें", "उनमें", "इनमें", "जिसमें", "जिसका", "जिसकी", "जिसके", "उनसे", "इनसे",
        "उनको", "इनको", "हमको", "हमसे", "हमपर", "आप", "मैं", "तुम", "वे", "ये", "अभी", "कभी",
        "यही", "वही", "इस", "उस", "इन", "उन", "किस", "किसे", "किसी", "बहुत", "बड़ा", "बड़ी", "बड़े",
        "होगा", "होगी", "होंगे", "करना", "कहना", "मिलता", "मिलती", "मिलते", "छोड़ा", "छोड़े",
        "लिखते", "कहता", "कहती", "देता", "देती", "देते", "लेता", "लेती", "लेते", "पाता", "बना", "बनी",
        "पड़ा", "पड़ी", "गयी", "गये", "गयीं", "जाएगा", "जाएगी", "जाएँगे", "चाहते", "करता", "करती",
        "रहता", "रहती", "रहते", "आता", "आती", "आते", "जाना", "आना", "होकर", "बनता", "बनती",
        "लगा", "लगी", "लगे", "लगाया", "लगायी", "बोलने", "सुनकर", "देखकर",
        "हिन्दी", "हिंदी", "संस्कृत", "केवल", "इतना", "इतनी", "इतने", "जितना", "जितनी", "जितने",
        "उतना", "उतनी", "उतने", "पूरी", "पूरा", "पूरे", "दूसरा", "दूसरी", "दूसरे", "पहला", "पहली", "पहले",
        "अच्छा", "अच्छी", "अच्छे", "सही", "गलत", "बात", "बातें", "लोग", "लोगों", "तरह", "अर्थात्",
        "हूँ", "हों", "नही", "सकें", "चाहे", "मिला", "मिली", "मिले", "रखा", "रखी", "रखे", "बोल",
    ];
    words.iter().map(|s| s.to_string()).collect()
}

pub fn default_unsplit_words() -> HashSet<String> {
    let words = [
        "चातुर्वर्ण्य-संस्कृति-विमर्श", "श्रीसनातनधर्मालोक", "बृहद्देवता", "वायुपुराण", "मत्स्यपुराण",
        "ब्रह्मांडपुराण", "स्कंदपुराण", "मार्कंडेयपुराण", "बृहद्धर्मपुराण", "विष्णुपुराण", "पद्मपुराण",
        "महाभारत", "रामायण", "मनुस्मृति", "याज्ञवल्क्यस्मृति", "पराशरमाधवीय", "पराशरस्मृति",
        "धर्मकोश", "धर्मशास्त्र", "नीतिमंजरी", "अमरकोश", "ऋग्वेद", "यजुर्वेद", "अथर्ववेद",
        "तैत्तिरीय", "आरण्यक", "निरुक्त", "अष्टाध्यायी", "महाभाष्य", "शांतिपर्व", "आदिपर्व",
        "सभापर्व", "द्रोणपर्व", "अनुशासनपर्व", "सेतुखंड", "प्रभासखंड", "नागरखंड", "सह्याद्रिखंड",
        "करपात्री", "दीनानाथ", "महेश्वरानंद", "शंकराचार्य", "विश्वामित्र", "दीर्घतमा", "कक्षीवान्",
        "काक्षीवान्", "तथाकथित", "मूललेख", "वेदार्थपारिजात", "भावार्थदीपिका", "मिताक्षरा",
    ];
    words.iter().map(|s| s.to_string()).collect()
}

fn has_sanskrit_ending(word: &str) -> bool {
    // Approximate via transliteration to SLP1 using sandhi_check mapping.
    let slp = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(word);
    let suffixes = ["ena","eRa","At","Ad","Am","AM","An","ezu","EH","BiH","ByaH","ByAm",
        "yAH","yAM","yAm","asya","At","tvA","tum","ati","anti","ante","yate",
        "nute","Eva","iva","iti","syAt","Bavet"];
    let particles = ["ca","tu","hi","api","eva","iva","vA","iti"];
    if particles.contains(&slp.as_str()) { return true; }
    if suffixes.iter().any(|suf| slp.ends_with(suf)) { return true; }
    if slp.len() >= 4 && slp != "evaM" && (slp.ends_with("aM") || slp.ends_with("am")) { return true; }
    if slp.len() >= 6 && slp.ends_with('O') { return true; }
    false
}

pub fn is_sanskrit_span(span: &str, non_sanskrit_words: &HashSet<String>, unsplit_words: &HashSet<String>) -> bool {
    if span.is_empty() { return false; }
    // ASCII 3+ letters => not sanskrit span
    let ascii_re = FRegex::new(r"[A-Za-z]{3,}").unwrap();
    if ascii_re.is_match(span).unwrap_or(false) { return false; }
    let mut words: Vec<String> = Vec::new();
    for m in dev_word_re().find_iter(span) {
        if let Ok(mat) = m { words.push(mat.as_str().to_string()); }
    }
    if words.is_empty() { return false; }
    if words.iter().any(|w| non_sanskrit_words.contains(w)) { return false; }
    if words.len() == 1 && unsplit_words.contains(&words[0]) { return false; }
    if sanskrit_marker_re().is_match(span).unwrap_or(false) { return true; }
    if words.len() >= 2 && words.iter().any(|w| has_sanskrit_ending(w)) { return true; }
    if words.len() == 1 {
        let w = &words[0];
        let chars: Vec<char> = w.chars().collect();
        let len = chars.len();
        let ends_bad = w.ends_with("ता") || w.ends_with("पन") || w.ends_with("वाला");
        if !ends_bad && (len >= 14 || (len >= 9 && has_sanskrit_ending(w))) {
            return true;
        }
    }
    false
}

use crate::llm::proofreader::guards::{
    canonical_sandhi_skeleton, mask_protected_blocks, rejoin_merger_violations,
    restore_protected_blocks,
};
use md_curation::content_processor::details::common as details_common;
use regex::Regex;
use std::sync::OnceLock;

fn editorial_marker_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^\]]+\]\]|\[\^[^\]\s]+\]:?").unwrap())
}
fn pure_page_marker_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\[\[P\d+[a-zA-Z]?\]\]$").unwrap())
}
fn double_quote_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"(["“])([^"”\n]{4,})(["”])"#).unwrap())
}
fn single_quote_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(['‘])([^'’\n]{4,})(['’])").unwrap())
}

pub fn hyphenate_sanskrit_span(
    span: &str,
    hyphenate_fn: Option<&dyn Fn(&str) -> String>,
) -> String {
    if span.is_empty() {
        return String::new();
    }
    let mut masks: Vec<(String, String)> = Vec::new();
    let masked = editorial_marker_re()
        .replace_all(span, |caps: &regex::Captures| {
            let k = format!(" §M{}§ ", masks.len());
            masks.push((k.clone(), caps[0].to_string()));
            k
        })
        .into_owned();
    let mut out = match hyphenate_fn {
        Some(f) => f(&masked),
        None => super::hyphene(&masked, false),
    };
    out = rejoin_merger_violations(&masked, &out);
    if canonical_sandhi_skeleton(&out) != canonical_sandhi_skeleton(&masked) {
        return span.to_string();
    }
    for (key, orig) in masks {
        out = out.replace(key.trim(), &orig).replace(&key, &orig);
    }
    Regex::new(r" {2,}").unwrap().replace_all(&out, " ").into_owned()
}

fn hyphenate_quote_spans(
    text: &str,
    qre: &Regex,
    non_sanskrit_words: &HashSet<String>,
    unsplit_words: &HashSet<String>,
    hyphenate_fn: Option<&dyn Fn(&str) -> String>,
    record_diffs: &mut Option<&mut Vec<(String, String)>>,
    nested_qre: Option<&Regex>,
) -> String {
    qre.replace_all(text, |caps: &regex::Captures| {
        let lq = &caps[1];
        let inner = &caps[2];
        let rq = &caps[3];
        if is_sanskrit_span(inner, non_sanskrit_words, unsplit_words) {
            let updated = hyphenate_sanskrit_span(inner, hyphenate_fn);
            if updated != inner {
                if let Some(ref mut diffs) = record_diffs {
                    diffs.push((inner.to_string(), updated.clone()));
                }
            }
            return format!("{lq}{updated}{rq}");
        }
        if let Some(nq) = nested_qre {
            if inner.contains(['\'', '‘']) {
                let nested = hyphenate_quote_spans(
                    inner,
                    nq,
                    non_sanskrit_words,
                    unsplit_words,
                    hyphenate_fn,
                    record_diffs,
                    None,
                );
                return format!("{lq}{nested}{rq}");
            }
        }
        caps[0].to_string()
    })
    .into_owned()
}

pub fn hyphenate_mixed_markdown(
    text: &str,
    non_sanskrit_words: Option<&HashSet<String>>,
    unsplit_words: Option<&HashSet<String>>,
    hyphenate_fn: Option<&dyn Fn(&str) -> String>,
    protect_summary_details: bool,
    mut record_diffs: Option<&mut Vec<(String, String)>>,
) -> String {
    if text.is_empty() {
        return String::new();
    }
    let def_non = default_non_sanskrit_words();
    let def_unsplit = default_unsplit_words();
    let nsw = non_sanskrit_words.unwrap_or(&def_non);
    let usw = unsplit_words.unwrap_or(&def_unsplit);

    let (mut masked, mut masks) = mask_protected_blocks(text, true, true);
    if protect_summary_details {
        let counter = std::cell::RefCell::new(&mut masks);
        if let Ok(m2) = details_common::replace_detail_blocks(
            &masked,
            &|block| {
                let mut m = counter.borrow_mut();
                let key = format!("<<SUMMARY_{:04}>>", m.len());
                m.push((key.clone(), block.raw.clone()));
                key
            },
            Some(r"(?is).*\bsummary\b.*"),
            false,
            false,
            true,
        ) {
            masked = m2;
        }
    }

    let bq_re = Regex::new(r"^(\s*>\s*)(.*)$").unwrap();
    let mut out_lines: Vec<String> = Vec::new();
    for line in masked.lines() {
        let (core, trailing_break) = if let Some(c) = line.strip_suffix("  ") {
            (c, "  ")
        } else {
            (line, "")
        };
        let stripped = core.trim();
        if stripped.is_empty()
            || stripped.starts_with('#')
            || stripped.starts_with("| ---")
            || stripped.starts_with("<<")
            || pure_page_marker_re().is_match(stripped)
        {
            out_lines.push(line.to_string());
            continue;
        }
        if core.trim_start().starts_with('>') {
            if let Some(c) = bq_re.captures(core) {
                let pref = &c[1];
                let body = &c[2];
                if is_sanskrit_span(body, nsw, usw) {
                    let updated = hyphenate_sanskrit_span(body, hyphenate_fn);
                    if updated != body {
                        if let Some(ref mut diffs) = record_diffs {
                            diffs.push((body.to_string(), updated.clone()));
                        }
                    }
                    out_lines.push(format!("{pref}{updated}{trailing_break}"));
                    continue;
                }
            }
        }

        let updated_core = hyphenate_quote_spans(
            core,
            double_quote_re(),
            nsw,
            usw,
            hyphenate_fn,
            &mut record_diffs,
            Some(single_quote_re()),
        );
        let mut dq_masks: Vec<(String, String)> = Vec::new();
        let tmp = double_quote_re()
            .replace_all(&updated_core, |caps: &regex::Captures| {
                let k = format!("@@DQ{}@@", dq_masks.len());
                dq_masks.push((k.clone(), caps[0].to_string()));
                k
            })
            .into_owned();
        let mut tmp2 = hyphenate_quote_spans(
            &tmp,
            single_quote_re(),
            nsw,
            usw,
            hyphenate_fn,
            &mut record_diffs,
            None,
        );
        for (k, orig) in dq_masks {
            tmp2 = tmp2.replace(&k, &orig);
        }
        out_lines.push(format!("{tmp2}{trailing_break}"));
    }

    let mut joined = out_lines.join("\n");
    if text.ends_with('\n') && !joined.ends_with('\n') {
        joined.push('\n');
    }
    restore_protected_blocks(&joined, &masks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_sanskrit_span_distinguishes_hindi_english_and_sanskrit() {
        let nsw = default_non_sanskrit_words();
        let usw = default_unsplit_words();
        assert!(is_sanskrit_span("विधूय मातृजं कायं ब्राह्मण्यं प्राप्तवान् विभुः", &nsw, &usw));
        assert!(is_sanskrit_span("मन्त्रपूतेन जलेनाभिषिच्य ऋषिपुत्रीं कृत्वा", &nsw, &usw));
        assert!(is_sanskrit_span("धर्मशास्त्रविरोधेन", &nsw, &usw));
        assert!(!is_sanskrit_span("यह श्लोक वायुपुराण में नहीं मिलता है।", &nsw, &usw));
        assert!(!is_sanskrit_span("Kakshivan attains Brahminhood through tapas.", &nsw, &usw));
        assert!(!is_sanskrit_span("महाभारत", &nsw, &usw));
        assert!(!is_sanskrit_span("अविश्वसनीयता", &nsw, &usw));
        assert!(!is_sanskrit_span("भारतीय संस्कृति", &nsw, &usw));
        assert!(!is_sanskrit_span("प्रमुख व्यक्ति", &nsw, &usw));
    }

    #[test]
    fn test_hyphenate_sanskrit_span_preserves_markers_and_skeleton() {
        let src = "ब्राह्मण्यं प्राप्तवान्[[P12]] धर्मार्थकामानां[^5]";
        let f = |s: &str| {
            s.replace("धर्मार्थकामानां", "धर्म-अर्थ-कामानां")
        };
        let out = hyphenate_sanskrit_span(src, Some(&f));
        assert!(out.contains("[[P12]]"));
        assert!(out.contains("[^5]"));
        assert!(out.contains("धर्मार्थ"));
        assert_eq!(canonical_sandhi_skeleton(&out), canonical_sandhi_skeleton(src));

        let src2 = "इत्येवम् उक्तम्";
        let f2 = |_: &str| "इत्येवं कथितम्".to_string();
        assert_eq!(hyphenate_sanskrit_span(src2, Some(&f2)), src2);
    }

    #[test]
    fn test_hyphenate_mixed_markdown_preserves_hindi_and_structure() {
        let md = "+++\ntitle = \"परीक्षा\"\nproofreader = [ \"Gemini 4 Hydrogen\",]\n+++\n\
<details><summary>Gemini 4 Hydrogen - Summary</summary>\n\nSummary text mentioning \"ब्राह्मणकन्यायां\" should stay untouched.\n</details>\n\n\
[[P1]]\n\n## भाग १ - ब्राह्मणकन्यायां विषय\n\n\
यह हिंदी वाक्य है जिसमें \"महाभारत में नहीं मिलता\" और \"ब्राह्मणकन्यायां\" तथा \"तेनैव शुककन्यायां कृत्व्यां\" उद्धृत हैं।  \n\
इस हिंदी वाक्य में \"मूल ने कहा कि 'फलमश्नुते' प्रसिद्ध है\" भी आता है।\n\n\
> विधूय मातृजं कायं  \n> धर्मार्थप्राप्तिर् उच्यते ॥\n\n\
> यह हिंदी उद्धरण है जो बदला नहीं जाना चाहिए।\n\n\
```markdown\n\"फलमश्नुते\" inside code fence\n```\n";
        let mut diffs = Vec::new();
        let f = |s: &str| {
            s.replace("ब्राह्मणकन्यायां", "ब्राह्मण-कन्यायां")
                .replace("शुककन्यायां", "शुक-कन्यायां")
                .replace("फलमश्नुते", "फलम् अश्नुते")
                .replace("विधूय मातृजं कायं", "विधूय मातृ-जं कायं")
                .replace("धर्मार्थप्राप्तिर्", "धर्मार्थ-प्राप्तिर्")
        };
        let out = hyphenate_mixed_markdown(md, None, None, Some(&f), true, Some(&mut diffs));
        assert!(out.contains("title = \"परीक्षा\""));
        assert!(out.contains("\"ब्राह्मण-कन्यायां\""));
        assert!(out.contains("तेनैव शुक-कन्यायां कृत्व्यां"));
        assert!(out.contains("मूल ने कहा कि 'फलम् अश्नुते' प्रसिद्ध है"));
        assert!(out.contains("> विधूय मातृ-जं कायं  \n> धर्मार्थ-प्राप्तिर् उच्यते ॥"));
        assert!(out.contains("> यह हिंदी उद्धरण है जो बदला नहीं जाना चाहिए।"));
        assert!(out.contains("\"फलमश्नुते\" inside code fence"));
        assert_eq!(diffs.len(), 5);
        assert_eq!(canonical_sandhi_skeleton(&out), canonical_sandhi_skeleton(md));
    }
}
