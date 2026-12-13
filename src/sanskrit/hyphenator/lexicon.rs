//! Port of `doc_curation.sanskrit.hyphenator.lexicon`.
//!
//! The marisa-trie `.trie` files are not read in Rust. Lookup logic is
//! expressed over a `HyphenLexicon` trait; the Python shell supplies an adapter
//! backed by marisa_trie.BytesTrie.

use std::collections::HashSet;

pub const MERGER_EXPS_SLP: &[(&str, &[(&str, &str)])] = &[
    ("A", &[("a","a"),("a","A"),("A","a"),("A","A")]),
    ("I", &[("i","i"),("i","I"),("I","i"),("I","I")]),
    ("U", &[("u","u"),("u","U"),("U","u"),("U","U")]),
    ("F", &[("f","f")]),
    ("e", &[("a","i"),("a","I"),("A","i"),("A","I")]),
    ("o", &[("a","u"),("a","U"),("A","u"),("A","U")]),
    ("E", &[("a","e"),("a","E"),("A","e"),("A","E")]),
    ("O", &[("a","o"),("a","O"),("A","o"),("A","O")]),
];

pub fn merger_exps(ch: char) -> Option<&'static [(&'static str, &'static str)]> {
    match ch {
        'A' => Some(&[("a","a"),("a","A"),("A","a"),("A","A")]),
        'I' => Some(&[("i","i"),("i","I"),("I","i"),("I","I")]),
        'U' => Some(&[("u","u"),("u","U"),("U","u"),("U","U")]),
        'F' => Some(&[("f","f")]),
        'e' => Some(&[("a","i"),("a","I"),("A","i"),("A","I")]),
        'o' => Some(&[("a","u"),("a","U"),("A","u"),("A","U")]),
        'E' => Some(&[("a","e"),("a","E"),("A","e"),("A","E")]),
        'O' => Some(&[("a","o"),("a","O"),("A","o"),("A","O")]),
        _ => None,
    }
}

pub const VOWELS_SLP: &str = "aAiIuUfFxXeEoO";

pub fn slp1_to_hk(slp: &str) -> String {
    let mut out = String::new();
    for ch in slp.chars() {
        let s = match ch {
            'K'=>"kh",'G'=>"gh",'N'=>"G",'C'=>"ch",'J'=>"jh",'Y'=>"J",
            'w'=>"T",'W'=>"Th",'q'=>"D",'Q'=>"Dh",'R'=>"N",
            'T'=>"th",'D'=>"dh",'P'=>"ph",'B'=>"bh",
            'S'=>"z",'z'=>"S",'f'=>"R",'F'=>"RR",'x'=>"lR",'X'=>"lRR",
            'E'=>"ai",'O'=>"au",'Z'=>"'",
            _ => { out.push(ch); continue; }
        };
        out.push_str(s);
    }
    out
}

/// Closed sets needed by slp1_codec refinement.
#[derive(Clone, Debug, Default)]
pub struct ClosedSets {
    pub upasargas: HashSet<String>,
    pub pronouns: HashSet<String>,
    pub particles: HashSet<String>,
}

/// Trait abstracting trie-backed lexicon operations.
pub trait HyphenLexicon {
    fn word_count_slp1(&self, slp_w: &str) -> i64;
    fn is_valid_member_slp1(&self, slp_w: &str, is_right: bool) -> bool;
    fn restore_left_member_slp1(&self, slp_left: &str) -> Vec<String>;
    fn split_vowel_merger_slp1(&self, slp_w: &str) -> Vec<(String, String)>;
    fn stem_base_slp1(&self, slp_w: &str) -> Option<String>;
    fn is_merger_veto_slp1(&self, slp_tok: &str, pos: usize) -> bool;
    fn closed_sets(&self) -> ClosedSets;
}

/// Default closed-set constructor (matches Python load_closed_sets defaults, without TOML).
pub fn default_closed_sets() -> ClosedSets {
    let mut upas: HashSet<String> = HashSet::new();
    // Minimal; Python loads from misc-vocab.toml. The adapter should pass real ones.
    for s in ["pra","upa","apa","ava","anu","nir","nis","dus","dur","vi","sam","saM","ati","aDi","aBi","prati","pari","su","ud","ut"] { upas.insert(s.to_string()); }
    let mut prons: HashSet<String> = ["te","me","tvA","mA","naH","vaH","asya","ayam","ayaM","idam","idaM","etad","etat","tad","tat","tena","tasmAt","tasmAd","yasya"].iter().map(|s| s.to_string()).collect();
    let mut particles: HashSet<String> = ["ca","vA","eva","iti","api","hi","Di","tu","na","no","sma","ha","vE"].iter().map(|s| s.to_string()).collect();
    prons.insert("ayam".into());
    ClosedSets { upasargas: upas, pronouns: prons, particles }
}
