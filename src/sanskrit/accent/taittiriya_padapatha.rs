//! Port of `doc_curation.sanskrit.accent.taittiriya_padapatha`.
//! Core pure helpers ported; block-building remains Python glue for now (depends on shatapatha_solver/lexicon).

use regex::Regex;
use std::sync::OnceLock;

fn re_ttr() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // (क्ष|नक्ष|पु|रा|हो|स्तो|गो|सू|वस्|शस्|मन्|प|अ|च)([\u0951\u0952\u1cd3\u1cd9]*)त्त्र
    R.get_or_init(|| Regex::new(r"(क्ष|नक्ष|पु|रा|हो|स्तो|गो|सू|वस्|शस्|मन्|प|अ|च)([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)त्त्र").unwrap())
}

/// Normalize Taittirīya saṁhitā orthography while preserving exact syllable count & accents.
pub fn normalize_taittiriya_orthography(text: &str) -> String {
    let mut s = text.to_string();
    s = s.replace('ᳵ', "ः").replace('ᳶ', "ः").replace('ꣳ', "ं");
    // nasalized glides: ([वयल])्[ँं]([accent]*) -> ं\2
    let re_nasal = Regex::new(r"([वयल])्[ँं]([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)").unwrap();
    s = re_nasal.replace_all(&s, "ं$2").into_owned();
    // spaced nasal + sibilant
    let re_sp = Regex::new(r"ँ([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)\s+(?=स्[तथ]|श्[चछ]|ष्[टठ])").unwrap();
    s = re_sp.replace_all(&s, "ं$1").into_owned();
    s = s.replace('ँ', "ं");
    // degeminate r+CC
    let re_rgem = Regex::new(r"र्([क-ह])्\1").unwrap();
    s = re_rgem.replace_all(&s, "र्$1").into_owned();
    s = re_ttr().replace_all(&s, "${1}${2}त्र").into_owned();
    let re_sv = Regex::new(r"(?<![\u0900-\u097f])सं([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)\s+वत्सर").unwrap();
    s = re_sv.replace_all(&s, "सं${1}वत्सर").into_owned();
    let re_ws = Regex::new(r"\s+").unwrap();
    s = re_ws.replace_all(&s, " ").trim().to_string();
    s
}
