//! Port of `doc_curation.sanskrit.accent.shatapatha`.
//! Pure/algorithmic ŚB accent analysis helpers.
//! Complex VP/PP alignment (build/audit/apply updates) remains in the Python shell,
//! which delegates to these Rust helpers where available.

use regex::Regex;
use std::sync::OnceLock;

use crate::sanskrit::accent::reconciler::{
    format_padapatha_summary, parse_padapatha_items, split_vyanjanas_and_svaras, PadapathaItem,
};

pub const SB_UDATTA_DROP: char = '\u{1CD8}'; // ᳘
pub const SB_END_DROP: char = '\u{1CDF}'; // ᳟
pub const WEBER_SVARITA_ANTE: char = '\u{0957}'; // ॗ

fn yogavaahas() -> &'static std::collections::HashSet<char> {
    static V: OnceLock<std::collections::HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "ंःँᳫ᳭ᳮ\u{A8F3}".chars().collect())
}
fn pauses() -> &'static std::collections::HashSet<char> {
    static V: OnceLock<std::collections::HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "।॥".chars().collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SbSyllable {
    pub key: (String, String), // (normalized_onset, vowel_family)
    pub mark: String,          // "H", "G", or ""
    pub before_pause: bool,
    pub raw: String,
}

fn re_footnote_def() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^\[\^[^\]]+\]:.*$").unwrap())
}
fn re_footnote_ref() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\^[^\]]+\]").unwrap())
}
fn re_shri_pratika() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\(\s*[\u{0900}-\u{097f}\u{1cd0}-\u{1cff}\u{0951}-\u{0957}\sऽ]{1,14}\)\s*").unwrap())
}
fn re_bang_bracket() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[!+\]\]").unwrap())
}
fn re_broken_hyphen_wrap() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?P<p>[\u{0900}-\u{097f}\u{1cd0}-\u{1cff}\u{a8f3}])[-–]\s+").unwrap())
}
fn re_adj_colon() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?P<p>[\u{0900}-\u{097f}\u{1cd0}-\u{1cff}\u{a8f3}]):").unwrap())
}
fn re_hiatus_avagraha() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| fancy_regex::Regex::new(r"ऽ(?=[अआइईउऊऋॠएऐओऔ])").unwrap())
}
fn re_multi_space() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r" {2,}").unwrap())
}
fn re_m_anusvara() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"ᳫ[ंँ]?").unwrap())
}
fn re_double_anusvara() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"ं{2,}").unwrap())
}

pub fn strip_weber_footnotes(text: &str) -> String {
    let s = re_footnote_def().replace_all(text, "");
    let s = re_footnote_ref().replace_all(&s, "");
    s.trim().to_string()
}

pub fn strip_shri_pratika(text: &str) -> String {
    let s = re_footnote_def().replace_all(text, "");
    let s = re_footnote_ref().replace_all(&s, "");
    let s = re_bang_bracket().replace_all(&s, "");
    let s = re_shri_pratika().replace_all(&s, "");
    s.trim().to_string()
}

pub fn normalize_kanva_mula_for_sb(text: &str) -> String {
    let s = text.replace('\u{200c}', "").replace('\u{200d}', "").replace('`', "");
    let s = re_broken_hyphen_wrap().replace_all(&s, "$p");
    let s = re_adj_colon().replace_all(&s, "$pः");
    s.to_string()
}

pub fn normalize_sb_orthography(text: &str) -> String {
    let s = normalize_kanva_mula_for_sb(&strip_shri_pratika(text));
    let s = sanscript::accent::strip_accents(&s);
    let mut s = s.replace('᳟', "").replace('᳭', "").replace('ᳮ', "");
    s = re_m_anusvara().replace_all(&s, "ं").to_string();
    s = re_double_anusvara().replace_all(&s.replace('\u{A8F3}', "ं"), "ं").to_string();
    s = re_hiatus_avagraha().replace_all(&s, "").to_string();
    for (src, dst) in [
        ("स्स्फ", "स्फ"), ("व्व्र", "व्र"), ("व्वै", "वै"), ("व्वा", "वा"), ("व्वे", "वे"), ("व्वो", "वो"),
        ("व्वि", "वि"), ("व्वी", "वी"), ("व्वृ", "वृ"), ("व्वद", "वद"), ("व्वज्र", "वज्र"), ("व्वर्", "वर्"),
        ("र्व्व", "र्व"), ("र्द्ध", "र्ध"), ("र्म्म", "र्म"), ("र्न्न", "र्न"), ("र्य्य", "र्य"), ("र्त्त", "र्त"),
        ("र्द्दी", "र्दी"), ("र्द्द", "र्द"), ("क्लृ", "कॢ"),
    ] { s = s.replace(src, dst); }
    re_multi_space().replace_all(&s, " ").trim().to_string()
}

fn vowel_family_deva(c: char) -> &'static str {
    match c {
        'अ' | 'आ' => "a",
        'इ' | 'ई' => "i",
        'उ' | 'ऊ' => "u",
        'ऋ' | 'ॠ' => "r",
        'ऌ' | 'ॡ' => "l",
        'ए' => "e",
        'ऐ' => "ai",
        'ओ' => "o",
        'औ' => "au",
        _ => "a",
    }
}
fn is_deva_vowel(c: char) -> bool { matches!(c, 'अ'|'आ'|'इ'|'ई'|'उ'|'ऊ'|'ऋ'|'ॠ'|'ऌ'|'ॡ'|'ए'|'ऐ'|'ओ'|'औ') }
fn stop_norm_deva(c: char) -> char {
    match c { 'ख'=>'क','घ'=>'ग','छ'=>'च','झ'=>'ज','ठ'=>'ट','ढ'=>'ड','ण'=>'न','ञ'=>'न','ङ'=>'न','थ'=>'त','ध'=>'द','फ'=>'प','भ'=>'ब','श'=>'स','ष'=>'स','ळ'=>'ड', _=>c }
}

pub fn extract_sb_syllables(text: &str, source: &str) -> Vec<SbSyllable> {
    let clean = if source == "weber" { strip_weber_footnotes(text) } else { normalize_kanva_mula_for_sb(&strip_shri_pratika(text)) };
    let lets = split_vyanjanas_and_svaras(&clean);
    let mut syls: Vec<SbSyllable> = Vec::new();
    let mut onset = String::new();
    let mut i: usize = 0;
    let n = lets.len();
    let yv = yogavaahas();
    let ps = pauses();
    while i < n {
        let lt = &lets[i];
        if lt.is_empty() { i += 1; continue; }
        let Some(first) = lt.chars().next() else { i += 1; continue; };
        if is_deva_vowel(first) {
            let mut raw_parts: Vec<String> = vec![lt.clone()];
            let mut has_g = lt.contains(WEBER_SVARITA_ANTE);
            let mut has_h = lt.contains(SB_UDATTA_DROP) || lt.contains(SB_END_DROP);
            let mut j = i + 1;
            while j < n {
                let lj = &lets[j];
                let Some(fj) = lj.chars().next() else { break; };
                if yv.contains(&fj) || fj == SB_UDATTA_DROP || fj == SB_END_DROP || fj == WEBER_SVARITA_ANTE {
                    raw_parts.push(lj.clone());
                    if lj.contains(WEBER_SVARITA_ANTE) { has_g = true; }
                    if lj.contains(SB_UDATTA_DROP) || lj.contains(SB_END_DROP) { has_h = true; }
                    j += 1;
                } else { break; }
            }
            let mut k = j;
            let mut before_pause = false;
            while k < n {
                let lk = &lets[k];
                let Some(fk) = lk.chars().next() else { k += 1; continue; };
                if is_deva_vowel(fk) { break; }
                if lk.chars().any(|c| ps.contains(&c)) { before_pause = true; break; }
                k += 1;
            }
            let v0 = sanscript::accent::strip_accents(lt).chars().next().unwrap_or('अ');
            let vf = vowel_family_deva(v0).to_string();
            let mut c_norm: String = onset.chars().map(stop_norm_deva).collect();
            let mut collapsed = String::new();
            for ch in c_norm.chars() {
                if collapsed.chars().last() == Some(ch) { continue; }
                collapsed.push(ch);
            }
            c_norm = collapsed;
            let raw_joined = raw_parts.concat();
            if raw_joined.contains(&format!("{}{}", SB_END_DROP, SB_END_DROP)) { has_g = true; }
            let mk = if source == "weber" {
                if has_g { "G".to_string() } else if has_h { "H".to_string() } else { String::new() }
            } else if has_h || has_g { "H".to_string() } else { String::new() };
            syls.push(SbSyllable { key: (c_norm, vf), mark: mk, before_pause, raw: raw_joined });
            onset.clear();
            i = j;
        } else {
            let cons: String = lt.chars().filter(|c| ('\u{0915}'..='\u{0939}').contains(c)).collect();
            if !cons.is_empty() { onset.push_str(&cons); }
            i += 1;
        }
    }
    syls
}

/// Deterministically project US syllable marks (``U``/``S``/``""``) to ŚB marks.
pub fn us_marks_to_sb_marks(us_marks: &[String], style: &str, next_first_mark: Option<&str>) -> Vec<String> {
    let n = us_marks.len();
    let mut out: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let cur = us_marks[i].as_str();
        let nxt: Option<&str> = if i + 1 < n { Some(us_marks[i + 1].as_str()) } else { next_first_mark };
        let mk = if nxt == Some("S") {
            if style == "weber" { "G" } else { "H" }
        } else if cur == "U" && (nxt == Some("") || nxt.is_none()) {
            "H"
        } else {
            ""
        };
        out.push(mk.to_string());
    }
    out
}

pub fn format_padapatha_block(items: &[PadapathaItem]) -> String {
    let n_vyat = items.iter().filter(|it| it.vyat).count() as i32;
    let hdr = format_padapatha_summary(n_vyat, items.len() as i32, None);
    let mut lines: Vec<String> = Vec::new();
    for it in items {
        if it.vyat {
            lines.push(format!("- {} → **{}** ({})", it.ar, it.r#ref, it.prov));
        } else {
            lines.push(format!("- {} ({})", it.r#ref, it.prov));
        }
    }
    format!("<details><summary>{}</summary>\n\n{}\n</details>", hdr, lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_us_marks_to_sb_marks_all_nine_transitions() {
        let us: Vec<String> = ["U","U","","","S","S","U","S","","U"].iter().map(|s| s.to_string()).collect();
        let weber = us_marks_to_sb_marks(&us, "weber", None);
        let shri = us_marks_to_sb_marks(&us, "shri", None);
        assert_eq!(weber, vec!["","H","","G","G","","G","","","H"]);
        assert_eq!(shri,  vec!["","H","","H","H","","H","","","H"]);
    }

    #[test]
    fn test_extract_sb_syllables_basic() {
        let weber = "अ᳘थ स᳘ᳫं᳘स्थिते वि᳘सृजते॥ [^wbr_1]\n\n[^wbr_1]: note";
        let shri = "(त्य᳘) अ᳘थ स᳘ᳫं᳘स्थिते व्वि᳘सृजते॥";
        let ws = extract_sb_syllables(weber, "weber");
        let ss = extract_sb_syllables(shri, "shri");
        let wm: Vec<String> = ws.iter().map(|s| s.mark.clone()).collect();
        let sm: Vec<String> = ss.iter().map(|s| s.mark.clone()).collect();
        assert_eq!(wm, vec!["H","","H","","","H","","",""]);
        assert_eq!(sm, vec!["H","","H","","","H","","",""]);
    }

    #[test]
    fn test_normalize_sb_orthography() {
        let raw = "(न्न᳘) अ᳘न्तरेणाहवनी᳘यञ्च व्व्रत᳘म् ऽउ᳘पस्पृशति सो ऽग्नि᳘म् स᳘ᳫँ᳭स्थिते";
        let clean = normalize_sb_orthography(raw);
        assert_eq!(clean, "अन्तरेणाहवनीयञ्च व्रतम् उपस्पृशति सो ऽग्निम् संस्थिते");
    }

    #[test]
    fn test_strip_footnotes_and_pratika() {
        let weber = "त᳘द्वै॥ [^1]\n\n[^1]: note";
        assert_eq!(strip_weber_footnotes(weber), "त᳘द्वै॥");
        let shri = "(न्न᳘) त᳘द्वै";
        assert_eq!(strip_shri_pratika(shri), "त᳘द्वै");
    }
}
