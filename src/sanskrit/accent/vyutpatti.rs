//! Pure primitives for Pāṇinian/vedic svara-vyutpatti derivation.
//! Port of selected pure helpers from `doc_curation.sanskrit.accent.vyutpatti`.
//!
//! The full derivation engine (vidyut.kosha lookups, grammar-table loading from
//! local data files, lexicon-driven compound/kṛdanta/taddhita resolution, and
//! the mantra-level orchestrator) remains Python-primary in the shell; this
//! module exposes portable, testable primitives.

use regex::Regex;
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub const US_UDATTA: char = '\u{1CD3}'; // ᳓
pub const US_SVARITA: char = '\u{1CD9}'; // ᳙
pub const CL_SVARITA: char = '\u{0951}';
pub const CL_ANUDATTA: char = '\u{0952}';

fn all_accents_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0951}\u{0952}\u{1CD0}-\u{1CFF}]").unwrap())
}
fn deva_letter_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}\u{0960}\u{0961}]").unwrap())
}

pub fn to_deva_num(s: &str) -> String {
    const DEVA_DIGITS: [char; 10] = ['०','१','२','३','४','५','६','७','८','९'];
    let mut out = String::new();
    for ch in s.chars() {
        if let Some(d) = ch.to_digit(10) {
            out.push(DEVA_DIGITS[d as usize]);
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn clean_gana_tokens(words_str: &str) -> Vec<String> {
    // Keep Devanagari tokens, drop parenthetical/number markers roughly.
    let mut out: BTreeSet<String> = BTreeSet::new();
    // remove parenthesized chunks
    let no_paren = Regex::new(r"\([^)]*\)").unwrap().replace_all(words_str, " ");
    for tok in Regex::new(r"[\s,।॥]+").unwrap().split(&no_paren) {
        let t = tok.trim();
        if t.is_empty() { continue; }
        // keep only tokens that contain a Devanagari letter
        if deva_letter_re().is_match(t) {
            // strip trailing punctuation/numbers
            let cleaned = Regex::new(r"^[^\u{0905}-\u{097F}]+|[^\u{0905}-\u{097F}]+$").unwrap().replace_all(t, "").to_string();
            if !cleaned.is_empty() && deva_letter_re().is_match(&cleaned) {
                out.insert(cleaned);
            }
        }
    }
    out.into_iter().collect()
}

pub fn strip_all_accents(s: &str) -> String {
    all_accents_re().replace_all(s, "").to_string()
}

pub fn fix_virama_trailing_accents(s: &str) -> String {
    // Move accent marks that ended up after virama to before virama: e.g. "्᳓" -> "᳓्" not desired;
    // Python version fixes cases like consonant+virama+accent -> consonant+accent+virama.
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '्' && i + 1 < chars.len() && (chars[i + 1] == US_UDATTA || chars[i + 1] == US_SVARITA || chars[i + 1] == CL_SVARITA || chars[i + 1] == CL_ANUDATTA) {
            // swap: accent then virama
            out.push(chars[i + 1]);
            out.push('्');
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out.into_iter().collect()
}

/// Strip IAST combining acute/grave accents but preserve `ś/Ś` (distinct from `s/S`).
/// Mirrors Python `_strip_iast_accents_preserving_sh`.
pub fn strip_iast_accents_preserving_sh(s: &str) -> String {
    // Decompose-like handling: remove combining acute U+0301 and grave U+0300 and
    // other common combining marks used for Vedic accent in IAST, but do not touch
    // the base letters ś (U+015B) / Ś (U+015A) etc.
    // Also map accented vowels like á -> a, ī́ -> ī, ŕ̥ -> ṛ etc by stripping combining marks.
    let mut out = String::new();
    for ch in s.chars() {
        // Combining marks to strip (acute, grave, circumflex used as accent, combining low line etc.)
        if matches!(ch, '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0304}' | '\u{0306}' | '\u{030C}' | '\u{0331}' | '\u{0341}') {
            continue;
        }
        out.push(ch);
    }
    // NFD-style accented precomposed chars may remain in some inputs; handle common ones.
    out.chars().map(|c| match c {
        'á' => 'a', 'ā' => 'ā', 'í' => 'i', 'ī' => 'ī', 'ú' => 'u', 'ū' => 'ū',
        'é' => 'e', 'ó' => 'o', 'ŕ' => 'ṛ', 'ḿ' => 'm', 'ń' => 'n', 'ĺ' => 'l',
        'Á' => 'A', 'Í' => 'I', 'Ú' => 'U', 'É' => 'E', 'Ó' => 'O',
        // keep ś Ś ṣ ṛ ṭ ḍ ṅ ñ ḥ ṃ etc. as-is
        _ => c,
    }).collect()
}

pub fn single_udatta_idx(marks: &[String]) -> Option<usize> {
    let mut found: Option<usize> = None;
    for (i, m) in marks.iter().enumerate() {
        if m.contains('U') || m.contains(US_UDATTA) {
            if found.is_some() { return None; }
            found = Some(i);
        }
    }
    found
}

pub fn single_svarita_idx(marks: &[String]) -> Option<usize> {
    let mut found: Option<usize> = None;
    for (i, m) in marks.iter().enumerate() {
        if m.contains('S') || m.contains(US_SVARITA) || m.contains(CL_SVARITA) {
            if found.is_some() { return None; }
            found = Some(i);
        }
    }
    found
}

/// Apply US accent marks (sequence of ""/"U"/"S" per syllable token) to a hyphenated bare form.
/// Mirrors Python `_apply_us_marks_to_hyph`.
pub fn apply_us_marks_to_hyph(hyph_bare: &str, marks: &[String]) -> String {
    // Split into syllable-ish tokens aligned to marks: we walk the string and attach marks
    // after the vowel of each syllable.
    let chars: Vec<char> = hyph_bare.chars().collect();
    let mut out = String::new();
    let mut mi: usize = 0;
    let mut i: usize = 0;
    let mut pending_mark: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        out.push(c);
        let is_vowel = matches!(c, 'अ'|'आ'|'इ'|'ई'|'उ'|'ऊ'|'ऋ'|'ॠ'|'ऌ'|'ॡ'|'ए'|'ऐ'|'ओ'|'औ'
            | 'ा'|'ि'|'ी'|'ु'|'ू'|'ृ'|'ॄ'|'ॢ'|'ॣ'|'े'|'ै'|'ो'|'ौ'|'ॉ');
        // Determine if this char is a vowel nucleus end: vowel char, or consonant with implicit 'a' (not followed by virama/matra)
        let is_consonant = ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ';
        let next = chars.get(i + 1).copied();
        let next_is_matra = next.map(|n| matches!(n, 'ा'|'ि'|'ी'|'ु'|'ू'|'ृ'|'ॄ'|'ॢ'|'ॣ'|'े'|'ै'|'ो'|'ौ'|'ॉ'|'्'|'\u{093C}')).unwrap_or(false);
        let next_is_virama = next == Some('्');
        let syllable_end = if is_vowel {
            // vowel sign or independent vowel: end of syllable unless next is accent mark (we don't expect)
            true
        } else if is_consonant && !next_is_virama && !next_is_matra {
            // inherent-a consonant
            true
        } else {
            false
        };
        if syllable_end {
            if mi < marks.len() {
                let m = &marks[mi];
                if m.contains('U') { out.push(US_UDATTA); }
                else if m.contains('S') { out.push(US_SVARITA); }
                mi += 1;
            }
            let _ = pending_mark;
        }
        i += 1;
    }
    // If marks remain and we never placed them, append nothing (best-effort).
    out
}

pub fn is_deva_consonant(c: char) -> bool { ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ' }
pub fn is_deva_vowel(c: char) -> bool { matches!(c, 'अ'|'आ'|'इ'|'ई'|'उ'|'ऊ'|'ऋ'|'ॠ'|'ऌ'|'ॡ'|'ए'|'ऐ'|'ओ'|'औ') }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_iast_accents_preserving_sh() {
        assert_eq!(strip_iast_accents_preserving_sh("śútudri"), "śutudri");
        assert_eq!(strip_iast_accents_preserving_sh("śr̥ṇuhí"), "śr̥ṇuhi");
        assert_eq!(strip_iast_accents_preserving_sh("agním"), "agnim");
        // precomposed Ś stays
        assert_eq!(strip_iast_accents_preserving_sh("Śākala"), "Śākala");
    }

    #[test]
    fn test_to_deva_num() {
        assert_eq!(to_deva_num("4.50"), "४.५०");
    }

    #[test]
    fn test_apply_us_marks() {
        let marks = vec!["U".to_string(), "".to_string()];
        assert_eq!(apply_us_marks_to_hyph("अग्नि", &marks), "अ᳓ग्नि");
    }
}
