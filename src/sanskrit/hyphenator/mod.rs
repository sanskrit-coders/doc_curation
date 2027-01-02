//! Port of `doc_curation.sanskrit.hyphenator`.

pub mod iast;
pub mod lexicon;
pub mod mahabharata_pm;
pub mod mixed;
pub mod neural_slp1;
pub mod slp1_codec;
pub mod token_map;

use regex::Regex;
use std::sync::OnceLock;

use crate::sanskrit::accent::sandhi_check::{devanagari_to_slp1, slp1_to_devanagari};
use lexicon::{
    is_merger_veto_slp1, is_valid_member_slp1, is_vowel_slp, restore_left_member_slp1,
    word_count_slp1,
};

pub fn fallback_lexicon_split_word(word: &str) -> String {
    if word.chars().count() < 4 || word.contains(['-', '–', '—']) {
        return word.to_string();
    }
    let slp = devanagari_to_slp1(word);
    if !slp.is_ascii() || word_count_slp1(&slp) >= 8 || slp.len() < 4 {
        return word.to_string();
    }
    let b = slp.as_bytes();
    for cut in 3..b.len().saturating_sub(1) {
        let l_s = &slp[..cut];
        let r_s = &slp[cut..];
        let l_last = l_s.as_bytes()[l_s.len() - 1] as char;
        let r0 = r_s.as_bytes()[0] as char;
        if matches!(l_last, 'A' | 'I' | 'U' | 'F' | 'X' | 'e' | 'E' | 'o' | 'O')
            && is_merger_veto_slp1(&slp, cut - 1)
        {
            continue;
        }
        if !is_valid_member_slp1(r_s, true) {
            continue;
        }
        if matches!(
            l_last,
            'm' | 'y' | 'v' | 'r' | 's' | 'S' | 'z' | 'd' | 'c' | 'j' | 'g' | 't'
        ) && restore_left_member_slp1(l_s)
            .iter()
            .any(|c| word_count_slp1(c) >= 4)
        {
            if matches!(l_last, 'y' | 'v')
                && !matches!(r0, 'a' | 'A' | 'i' | 'I' | 'u' | 'U' | 'f' | 'e' | 'E' | 'o' | 'O')
            {
                continue;
            }
            let sep = if l_last == 'm' || matches!(r_s, "ca" | "eva" | "iti" | "api" | "tu" | "hi")
            {
                " "
            } else {
                "-"
            };
            return format!("{}{sep}{}", slp1_to_devanagari(l_s), slp1_to_devanagari(r_s));
        }
        if matches!(l_last, 'a' | 'A' | 'i' | 'I' | 'u' | 'U')
            && !matches!(r0, 'a' | 'A' | 'i' | 'I' | 'u' | 'U' | 'f' | 'e' | 'E' | 'o' | 'O')
            && word_count_slp1(l_s) >= 4
        {
            let _ = is_vowel_slp(l_last);
            return format!("{}-{}", slp1_to_devanagari(l_s), slp1_to_devanagari(r_s));
        }
    }
    word.to_string()
}

pub fn hyphenate_word(word: &str) -> String {
    if word.chars().count() < 2 {
        return word.to_string();
    }
    if neural_slp1::is_neural_hyphenator_available(None) {
        if let Ok(out) = neural_slp1::neural_hyphene(word, false, None) {
            return out;
        }
    }
    fallback_lexicon_split_word(word)
}

fn anno_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)\+\+\+\(.*?\)\+\+\+").unwrap())
}
fn deva_word_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u0900-\u0963\u0966-\u097f\-–—]+").unwrap())
}

pub fn hyphene(text: &str, clause_newlines: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    if neural_slp1::is_neural_hyphenator_available(None) {
        if let Ok(out) = neural_slp1::neural_hyphene(text, clause_newlines, None) {
            return out;
        }
    }
    let mut masks: Vec<(String, String)> = Vec::new();
    let masked = anno_re()
        .replace_all(text, |caps: &regex::Captures| {
            let k = format!("§§A{}§§", masks.len());
            masks.push((k.clone(), caps[0].to_string()));
            k
        })
        .into_owned();
    let mut out = deva_word_re()
        .replace_all(&masked, |caps: &regex::Captures| {
            fallback_lexicon_split_word(&caps[0])
        })
        .into_owned();
    for (k, v) in masks {
        out = out.replace(&k, &v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_hyphenations_toml_suite() {
        if !neural_slp1::is_neural_hyphenator_available(None) {
            return;
        }
        let data_path = lexicon::data_dir().join("hyphenations.toml");
        let raw = fs::read_to_string(&data_path).unwrap();
        let tbl: toml::Table = raw.parse().unwrap();

        for sec in [
            "non_separable_mergers",
            "yan_sandhi",
            "visarga_sandhi",
            "avagraha",
            "final_m_sandhi",
            "consonant_assimilation",
            "samasa_and_inflected_words",
            "bad_split_regressions",
        ] {
            let cases = tbl[sec]["cases"].as_array().unwrap();
            for c in cases {
                let inp = c["input"].as_str().unwrap();
                let exp = c["expected"].as_str().unwrap();
                let got = hyphene(inp, false);
                assert_eq!(got, exp, "section={sec} input={inp}");
            }
        }

        for t in tbl["idempotence"]["texts"].as_array().unwrap() {
            let s = t.as_str().unwrap();
            assert_eq!(hyphene(s, false), s, "idempotence text={s}");
        }

        let inp = "इति [[बृहद्बृह्मसंहितायां|बृहद्ब्रह्मसंहितायां]] कथितम्।";
        let out = hyphene(inp, false);
        assert!(out.contains("[[बृहद्बृह्मसंहितायां|"));
        assert!(out.ends_with("कथितम्।"));

        let md_src = concat!(
            "+++\ntitle = \"महाभारतम्\"\n+++\n\n",
            "<div class=\"js_include\" url=\"/foo\">\nधर्मक्षेत्रे कुरुक्षेत्रे\n</div>\n\n",
            "<details><summary>मूलम्</summary>\nजगत्कारणम्\n</details>\n\n",
            "## महोत्सवः\n\n",
            "धर्मार्थकामाः[^1] [[दोदान|गोदान]] [लिङ्क्](url)\n\n",
            "[^1]: टिप्पणी फलमश्नुते\n\n",
            "```\nफलमश्नुते\n```\n"
        );
        let md_out = hyphene(md_src, false);
        assert!(md_out.contains("title = \"महाभारतम्\""));
        assert!(md_out.contains("<div class=\"js_include\" url=\"/foo\">\nधर्मक्षेत्रे कुरुक्षेत्रे\n</div>"));
        assert!(md_out.contains("<details><summary>मूलम्</summary>\nजगत्कारणम्\n</details>"));
        assert!(md_out.contains("## महोत्सवः"));
        assert!(md_out.contains("[लिङ्क्](url)"));
        assert!(md_out.contains("[^1]: टिप्पणी फलम् अश्नुते"));
        assert!(md_out.contains("```\nफलमश्नुते\n```"));
        assert!(md_out.contains("धर्मार्थ-कामाः[^1]"));
    }

    #[test]
    fn test_fallback_lexicon_split_word_non_ascii_slp_safe() {
        // Devanagari words with Tamil/Dravidian short vowels (e.g. ॊ/ॆ/ऱ) retain non-ASCII UTF-8
        // bytes after devanagari_to_slp1 and must return unchanged instead of panicking on byte slices.
        assert_eq!(fallback_lexicon_split_word("कॊण्डपॆण्डिरिति"), "कॊण्डपॆण्डिरिति");
        assert_eq!(fallback_lexicon_split_word("मऱ्ऱु"), "मऱ्ऱु");
    }
}
