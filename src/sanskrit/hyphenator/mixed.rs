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
    // Keep in sync with Python DEFAULT_NON_SANSKRIT_WORDS (subset not required; Python shell owns canonical set)
    let words = [
        "है","हैं","था","थी","थे","का","की","के","को","में","से","पर","ने","और","या",
        "यह","वह","कि","नहीं","भी","ही","तो","हो","गया","गई","गए","रहा","रही","रहे",
        "कर","कहा","करते","कहते","लिखा","होता","होती","होते","उसी","हमने","हमारा","हमारी",
        "उनके","इनके","उनका","उनकी","जिस","जब","तब","क्योंकि","लेकिन","जैसे","ऐसे",
        "यहाँ","वहाँ","जहाँ","कहाँ","कब","कौन","क्या","कोई","कुछ","सब","सभी","अपने","अपनी",
        "अपना","करने","वाले","वाली","वाला","लिए","साथ","बाद","पहले","बिना","द्वारा",
    ];
    words.iter().map(|s| s.to_string()).collect()
}

pub fn default_unsplit_words() -> HashSet<String> {
    let words = ["महाभारत","रामायण","मनुस्मृति","ऋग्वेद","यजुर्वेद","अथर्ववेद"];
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
