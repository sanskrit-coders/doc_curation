//! Port of `doc_curation.sanskrit.hyphenator.slp1_codec` (core pure helpers).
//! Full refinement logic remains in Python shell; Rust provides codec/transliteration helpers.

use std::collections::HashMap;
use crate::sanskrit::accent::sandhi_check::{devanagari_to_slp1, slp1_to_devanagari};
use super::lexicon::HyphenLexicon;

pub const SLP1_CHARS: &str = "aAiIuUfFxXeEoOMHkKgGNcCjJYwWqQRtTdDnpPbBmyrlvSzshL|Z'~0123456789 -–।॥,;.?!\"()>";

pub fn char_to_id(ch: char) -> usize {
    SLP1_CHARS.chars().position(|c| c == ch).map(|p| p + 2).unwrap_or(1)
}

pub fn phon_category(ch: char) -> i64 {
    match ch {
        'a'|'i'|'u'|'f'|'x' => 1,
        'A'|'I'|'U'|'F'|'X'|'e'|'E'|'o'|'O' => 2,
        'M'|'H' => 3,
        'y'|'r'|'l'|'v'|'L' => 4,
        'N'|'Y'|'R'|'n'|'m' => 5,
        'S'|'z'|'s'|'h' => 6,
        'k'|'K'|'g'|'G'|'c'|'C'|'j'|'J'|'w'|'W'|'q'|'Q'|'t'|'T'|'d'|'D'|'p'|'P'|'b'|'B' => 7,
        'Z'|'\'' => 8,
        ' ' | '-' | '–' | '।' | '॥' | ',' | ';' | '.' | '?' | '!' | '"' | '(' | ')' | '>' => 9,
        _ => 0,
    }
}

pub fn strip_accents_tracking(slp_with_accents: &str) -> (String, HashMap<usize, String>) {
    let mut clean: Vec<char> = Vec::new();
    let mut accents: HashMap<usize, String> = HashMap::new();
    for ch in slp_with_accents.chars() {
        let is_accent = ('\u{0951}'..='\u{0954}').contains(&ch) || ('\u{1CD0}'..='\u{1CFF}').contains(&ch);
        if is_accent {
            if !clean.is_empty() {
                let idx = clean.len() - 1;
                accents.entry(idx).or_default().push(ch);
            }
        } else {
            clean.push(ch);
        }
    }
    (clean.into_iter().collect(), accents)
}

pub fn text_to_ids_and_cats(slp_str: &str) -> (Vec<i64>, Vec<i64>) {
    let mut ids = Vec::new();
    let mut cats = Vec::new();
    for ch in slp_str.chars() {
        ids.push(char_to_id(ch) as i64);
        cats.push(phon_category(ch));
    }
    (ids, cats)
}

pub fn to_codec_slp1(text: &str, from_scheme: &str) -> String {
    let mut slp = match from_scheme.to_uppercase().as_str() {
        "DEVANAGARI" | "DEV" => devanagari_to_slp1(text),
        "SLP1" => text.to_string(),
        "IAST" => {
            let dev = sanscript::transliterate(text, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari);
            devanagari_to_slp1(&dev)
        }
        _ => devanagari_to_slp1(text),
    };
    slp = slp.replace('\'', "Z");
    slp
}

pub fn from_codec_slp1(slp: &str, to_scheme: &str) -> String {
    let s = slp.replace('Z', "'");
    match to_scheme.to_uppercase().as_str() {
        "DEVANAGARI" | "DEV" => slp1_to_devanagari(&s),
        "SLP1" => s,
        "IAST" => {
            let dev = slp1_to_devanagari(&s);
            sanscript::transliterate(&dev, sanscript::Scheme::Devanagari, sanscript::Scheme::Iast)
        }
        _ => slp1_to_devanagari(&s),
    }
}

/// Refinement stub: returns raw predictions. Python shell keeps the full refinement logic.
pub fn refine_token_cuts_with_lexicon(_slp_tok: &str, raw_sep_preds: &[i64], _is_prob_matrix: bool, _sep_probs: Option<&[Vec<f64>]>, _lex: &dyn HyphenLexicon) -> Vec<i64> {
    raw_sep_preds.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_text_to_ids_and_cats_basic() {
        let (ids, cats) = text_to_ids_and_cats("a");
        assert_eq!(ids.len(), 1);
        assert_eq!(cats[0], 1);
    }
    #[test]
    fn test_codec_roundtrip_deva() {
        let slp = to_codec_slp1("राम", "DEVANAGARI");
        let back = from_codec_slp1(&slp, "DEVANAGARI");
        assert_eq!(back, "राम");
    }
}
