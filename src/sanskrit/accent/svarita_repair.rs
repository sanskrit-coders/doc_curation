//! Port of pure helpers from `doc_curation.sanskrit.accent.svarita_repair`.
//! Markdown-walking / js_include refresh remain Python glue.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;

pub const US_UDATTA: char = '\u{1CD3}';
pub const US_SVARITA: char = '\u{1CD9}';

fn re_syl1_svarita() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"^((?:[क-ह]्)*[अ-औक-ह][ा-ौःंँ]*)\u1cd9").unwrap())
}
fn re_dev_syl() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?:[क-ह]्)*[अ-औक-ह][ा-ौःंँ]*(?:[क-ह]्(?![अ-औक-ह]))?[\u0951\u0952\u1cd3\u1cd9\u1ce1]*").unwrap())
}
fn re_abhi_prefix() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"^(?:[क-ह]्)*[अ-औक-ह][ेो][ःंँ]*\u1cd9").unwrap())
}

pub fn bare_no_marks(text: &str) -> String {
    Regex::new(r"[\u0951-\u0957\u1cd0-\u1cf4\u1cf7-\u1cff]").unwrap().replace_all(text, "").into_owned()
}

fn re_norm_match_key() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[ंँ](?=[क-ह]|$)").unwrap())
}

pub fn norm_match_key(text: &str) -> String {
    let s = bare_no_marks(text).replace('ऽ', "");
    re_norm_match_key().replace_all(&s, "म्").into_owned()
}

pub fn strip_syl1_svarita(word: &str) -> String {
    re_syl1_svarita().replace(word, "$1").into_owned()
}

pub fn dev_syllables(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for m in re_dev_syl().find_iter(text) {
        if let Ok(mat) = m { out.push(text[mat.start()..mat.end()].to_string()); }
    }
    out
}

pub fn set_udatta_on_syllable(word: &str, target_idx: usize) -> String {
    let clean = strip_syl1_svarita(word);
    let mut idx = 0usize;
    let mut last_end = 0usize;
    for m in re_dev_syl().find_iter(&clean) {
        let mat = match m { Ok(x) => x, Err(_) => continue };
        if idx == target_idx {
            let mut seg = clean[mat.start()..mat.end()].to_string();
            seg = seg.replace(US_SVARITA, "").replace(US_UDATTA, "");
            // move coda to tail
            let re_coda = FRegex::new(r"(?:[क-ह]्(?![अ-औक-ह]))+$").unwrap();
            if let Ok(Some(cm)) = re_coda.captures(&seg) {
                let head = seg[..cm.get(0).unwrap().start()].to_string();
                let tail = seg[cm.get(0).unwrap().start()..].to_string();
                seg = format!("{}{}{}", head, US_UDATTA, tail);
            } else {
                seg.push(US_UDATTA);
            }
            return format!("{}{}{}", &clean[..mat.start()], seg, &clean[mat.end()..]);
        }
        idx += 1;
        last_end = mat.end();
    }
    clean
}

pub fn classical_pada_syllables_udatta(pp_word: &str) -> Vec<usize> {
    let syls = dev_syllables(&pp_word.replace('ऽ', ""));
    if syls.is_empty() { return vec![]; }
    let mut udatta_idxs: Vec<usize> = Vec::new();
    for (i, sy) in syls.iter().enumerate() {
        if sy.contains('\u{0951}') {
            if i == 0 {
                if syls.len() == 1 || (syls.len() > 1 && !syls[1].contains('\u{0952}')) {
                    udatta_idxs.push(0);
                }
            } else {
                udatta_idxs.push(i - 1);
            }
        }
    }
    if udatta_idxs.is_empty() && syls.len() == 1 && !syls[0].contains('\u{0952}') && !syls[0].contains('\u{1CE1}') {
        udatta_idxs.push(0);
    }
    udatta_idxs
}

pub fn is_svarita_position_genuine(w: &str, sv_start_byte: usize, sv_end_byte: usize) -> bool {
    // operate on bytes but indices come from regex on &str; safe if on char boundaries
    if !w.is_char_boundary(sv_start_byte) || !w.is_char_boundary(sv_end_byte) { return false; }
    let pre_local = &w[sv_start_byte.saturating_sub(18)..sv_start_byte]; // approx bytes; char-safe by boundary? may not be
    // safer: use char-based window
    let chars: Vec<char> = w.chars().collect();
    // map byte idx to char idx
    let mut byte = 0usize; let mut ci_start = 0usize; let mut ci_end = 0usize;
    for (i,c) in chars.iter().enumerate() { if byte == sv_start_byte { ci_start=i; } if byte == sv_end_byte { ci_end=i; break; } byte += c.len_utf8(); }
    if byte == sv_end_byte { ci_end = chars.len().min(ci_end); }
    let pre: String = chars[ci_start.saturating_sub(6)..ci_start].iter().collect();
    let after: String = chars[ci_end..(ci_end+3).min(chars.len())].iter().collect();
    let re1 = FRegex::new(r"्[यव][ा-ौःंँ]*$").unwrap();
    let re2 = FRegex::new(r"[ेोईी][ःंँ]*$").unwrap();
    re1.is_match(&pre).unwrap_or(false) || re2.is_match(&pre).unwrap_or(false) || pre.chars().any(|c| "१३᳡".contains(c)) || after.starts_with('ऽ')
}
