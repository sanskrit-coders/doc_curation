//! Port of `doc_curation.sanskrit.accent.taittiriya_padapatha`.
//! Core pure helpers ported; block-building remains Python glue for now (depends on shatapatha_solver/lexicon).

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;

fn re_ttr() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(क्ष|नक्ष|पु|रा|हो|स्तो|गो|सू|वस्|शस्|मन्|प|अ|च)([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)त्त्र").unwrap())
}

fn re_nasal() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"([वयल])्[ँं]([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)").unwrap())
}

fn re_sp() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"ँ([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)\s+(?=स्[तथ]|श्[चछ]|ष्[टठ])").unwrap())
}

fn re_rgem() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"र्([क-ह])्\1").unwrap())
}

fn re_sv() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?<![\u{0900}-\u{097f}])सं([\u{0951}\u{0952}\u{1cd3}\u{1cd9}]*)\s+वत्सर").unwrap())
}

fn re_ws() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s+").unwrap())
}

/// Normalize Taittirīya saṁhitā orthography while preserving exact syllable count & accents.
pub fn normalize_taittiriya_orthography(text: &str) -> String {
    let mut s = text.replace('ᳵ', "ः").replace('ᳶ', "ः").replace('ꣳ', "ं");
    s = re_nasal().replace_all(&s, "ं$2").into_owned();
    s = re_sp().replace_all(&s, "ं$1").into_owned();
    s = s.replace('ँ', "ं");
    s = re_rgem().replace_all(&s, "र्$1").into_owned();
    s = re_ttr().replace_all(&s, "${1}${2}त्र").into_owned();
    s = re_sv().replace_all(&s, "सं${1}वत्सर").into_owned();
    re_ws().replace_all(&s, " ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_taittiriya_orthography() {
        assert_eq!(normalize_taittiriya_orthography("आतपँ॒ स्तप॑न्"), "आतपं॒स्तप॑न्");
        assert_eq!(normalize_taittiriya_orthography("सं वत्सरः"), "संवत्सरः");
        assert_eq!(normalize_taittiriya_orthography("क्ष॒त्त्रम् र्त्तम्"), "क्ष॒त्रम् र्तम्");
    }
}
