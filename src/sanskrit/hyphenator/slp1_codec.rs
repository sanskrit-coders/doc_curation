//! Full port of `doc_curation.sanskrit.hyphenator.slp1_codec`.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use super::lexicon::{is_vowel_slp, merger_exps, ClosedSets, HyphenLexicon, MarisaLexicon};
use crate::llm::proofreader::guards::{
    canonical_sandhi_skeleton, mask_protected_blocks, rejoin_merger_violations,
    restore_protected_blocks,
};
use crate::sanskrit::accent::sandhi_check::{devanagari_to_slp1, slp1_to_devanagari};

pub const SLP1_CHARS: &str =
    "aAiIuUfFxXeEoOMHkKgGNcCjJYwWqQRtTdDnpPbBmyrlvSzshL|Z'~0123456789 -–।॥,;.?!\"()>";
pub const NUM_SEP_CLASSES: usize = 5;
pub const NUM_CLAUSE_CLASSES: usize = 7;

fn is_short_vowel(ch: char) -> bool {
    matches!(ch, 'a' | 'i' | 'u' | 'f' | 'x')
}
fn is_merged_vowel(ch: char) -> bool {
    matches!(ch, 'A' | 'I' | 'U' | 'F' | 'X' | 'e' | 'E' | 'o' | 'O')
}
fn is_all_vowel(ch: char) -> bool {
    is_short_vowel(ch) || is_merged_vowel(ch)
}
fn is_halant_coda_ok(ch: char) -> bool {
    matches!(
        ch,
        'm' | 'y' | 'v' | 'r' | 's' | 'S' | 'z' | 'd' | 'c' | 'j' | 'g' | 'b' | 'R' | 'n' | 't' | 'k' | 'p' | 'l'
    )
}
fn is_stop(ch: char) -> bool {
    matches!(
        ch,
        'k' | 'K' | 'g' | 'G' | 'c' | 'C' | 'j' | 'J' | 'w' | 'W' | 'q' | 'Q' | 't' | 'T' | 'd' | 'D' | 'p' | 'P' | 'b' | 'B'
    )
}
fn is_voiceless_cons(ch: char) -> bool {
    matches!(
        ch,
        'k' | 'K' | 'c' | 'C' | 'w' | 'W' | 't' | 'T' | 'p' | 'P' | 'S' | 'z' | 's'
    )
}

fn bound_suffixes() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "tva", "tvam", "tvaM", "tvAya", "tvena", "tvAt", "tvAd", "tve", "tvasya", "tvayoH",
            "tvAni", "tvAByAm", "tveByaH", "tvAnAm", "tvezu", "tA", "tAm", "tAyE", "tAyAH",
            "tAsu", "maya", "mayaH", "mayI", "mayam", "mayAm",
            "tama", "tamaH", "tamam", "tamaM", "tamA", "tamAH", "tamAm", "tamAn", "tamARi",
            "tamAyE", "tamAyAH", "tamayA", "tame", "tameRa", "tamasya", "tamEH", "tameByaH",
            "tamezu", "tamAnAm", "tamARAm",
            "tara", "taraH", "taram", "taraM", "tarA", "tarAH", "tarAm", "tarAn", "tarARi",
            "tarAyE", "tarAyAH", "tarayA", "tare", "tareRa", "tarasya", "tarEH", "tareByaH",
            "tarezu", "tarAnAm", "tarARAm",
            "kIya", "kIyaH", "kIyam", "kIyaM", "kIyA", "kIyAH", "kIyAm", "kIyAM", "kIye",
            "kIyena", "kIyeRa", "kIyasya", "kIyAnAm", "kIyARAm", "kIyezu", "kIyEH", "kIyAni",
            "kIyARi",
            "Dvam", "Dve", "DvaH", "sva", "zva", "masi", "taH", "tas", "Imahi",
            "Asam", "ate", "ati", "anti", "ante", "AnAH", "AnA", "AnAm", "Anas", "svantam",
            "svanto", "svantaH", "vantam", "vanto", "vantaH", "vatI", "vatIm", "vatIH", "matI",
            "matIm", "matIH", "tIH",
        ]
        .into_iter()
        .collect()
    })
}

fn clitic_hyphen_veto(s: &str) -> bool {
    matches!(s, "vas" | "vaH" | "nas" | "naH")
}
fn valid_two_char_space_word(s: &str) -> bool {
    matches!(s, "nu" | "ko" | "so" | "sa" | "yo" | "ya" | "vE")
}
fn unhyphenatable_right_pada(s: &str) -> bool {
    matches!(
        s,
        "asi"
            | "asmi"
            | "asti"
            | "sTa"
            | "sTu"
            | "astu"
            | "santu"
            | "vettu"
            | "smArjmi"
            | "CunDAmi"
            | "pAhi"
            | "Bava"
            | "dehi"
            | "DeHi"
            | "vada"
            | "yaja"
            | "gacCa"
            | "muYca"
    )
}
fn tin_anti_verb(s: &str) -> bool {
    matches!(
        s,
        "eti"
            | "upEti"
            | "paryeti"
            | "aveti"
            | "samaveti"
            | "prEti"
            | "aByeti"
            | "anveti"
            | "atyeti"
            | "vyeti"
            | "sameti"
            | "punareti"
            | "antareti"
            | "apeti"
            | "apyeti"
            | "udeti"
            | "pratyeti"
            | "aDyeti"
            | "Ayureti"
    )
}
fn ends_with_tin_anti_verb(s: &str) -> bool {
    [
        "eti", "upEti", "paryeti", "aveti", "samaveti", "prEti", "aByeti", "anveti", "atyeti",
        "vyeti", "sameti", "punareti", "antareti", "apeti", "apyeti", "udeti", "pratyeti",
        "aDyeti", "Ayureti",
    ]
    .iter()
    .any(|v| s.ends_with(v))
}
fn compound_single_char_right(s: &str) -> bool {
    matches!(
        s,
        "ja" | "jA"
            | "jAH"
            | "jam"
            | "jaM"
            | "da"
            | "dA"
            | "daH"
            | "ga"
            | "gA"
            | "gaH"
            | "vit"
            | "jYa"
            | "jYaM"
            | "jYaH"
            | "pAH"
            | "kft"
            | "BUH"
    )
}
fn ends_with_r_stem(s: &str) -> bool {
    matches!(
        s,
        _ if s.ends_with("punar")
            || s.ends_with("prAtar")
            || s.ends_with("antar")
            || s.ends_with("svar")
            || s.ends_with("ahar")
    )
}

fn clause_split_pair(cl_act: usize, ch: char) -> Option<(&'static str, &'static str)> {
    match (cl_act, ch) {
        (3, 'A') => Some(("a", "a")),
        (3, 'I') => Some(("i", "i")),
        (3, 'U') => Some(("u", "u")),
        (4, 'A') => Some(("a", "A")),
        (4, 'I') => Some(("i", "I")),
        (4, 'U') => Some(("u", "U")),
        (5, 'e') => Some(("a", "i")),
        (5, 'o') => Some(("a", "u")),
        (6, 'E') => Some(("a", "e")),
        (6, 'O') => Some(("a", "o")),
        _ => None,
    }
}

pub fn char_to_id(ch: char) -> usize {
    SLP1_CHARS
        .chars()
        .position(|c| c == ch)
        .map(|p| p + 2)
        .unwrap_or(1)
}

pub fn phon_category(ch: char) -> i64 {
    match ch {
        'a' | 'i' | 'u' | 'f' | 'x' => 1,
        'A' | 'I' | 'U' | 'F' | 'X' | 'e' | 'E' | 'o' | 'O' => 2,
        'M' | 'H' => 3,
        'y' | 'r' | 'l' | 'v' | 'L' => 4,
        'N' | 'Y' | 'R' | 'n' | 'm' => 5,
        'S' | 'z' | 's' | 'h' => 6,
        'k' | 'K' | 'g' | 'G' | 'c' | 'C' | 'j' | 'J' | 'w' | 'W' | 'q' | 'Q' | 't' | 'T'
        | 'd' | 'D' | 'p' | 'P' | 'b' | 'B' => 7,
        'Z' | '\'' => 8,
        ' ' | '-' | '–' | '।' | '॥' | ',' | ';' | '.' | '?' | '!' | '"' | '(' | ')' | '>' => 9,
        _ => 0,
    }
}

pub fn strip_accents_tracking(slp_with_accents: &str) -> (String, HashMap<usize, String>) {
    let mut clean: Vec<char> = Vec::new();
    let mut accents: HashMap<usize, String> = HashMap::new();
    for ch in slp_with_accents.chars() {
        let is_accent =
            ('\u{0951}'..='\u{0954}').contains(&ch) || ('\u{1CD0}'..='\u{1CFF}').contains(&ch);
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

pub fn encode_curated_sentence<R: rand::Rng + ?Sized>(
    curated_text: &str,
    rng: &mut R,
    has_clause_breaks: bool,
) -> Option<(String, Vec<u8>, Vec<u8>)> {
    let anno_re = Regex::new(r"(?s)\+\+\+\(.*?\)\+\+\+").unwrap();
    let sug_re = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap();
    let acc_re = Regex::new(r"[\u{0951}-\u{0954}\u{1cd0}-\u{1cff}]").unwrap();
    let dd_re = FRegex::new(r"(?<=\S)--(?=\S)").unwrap();
    let avag_re = Regex::new(r"([ेो])ऽ").unwrap();
    let dev_re = Regex::new(r"[\u{0905}-\u{0939}]").unwrap();

    let txt = anno_re.replace_all(curated_text, "");
    let txt = sug_re.replace_all(&txt, "$2");
    let txt = acc_re.replace_all(&txt, "");
    let txt = dd_re.replace_all(&txt, "–");
    let txt = avag_re.replace_all(&txt, "$1 ऽ");
    if txt.contains('<') || txt.contains("[[") || !dev_re.is_match(&txt) {
        return None;
    }

    let slp_raw = to_codec_slp1(txt.trim(), "DEVANAGARI");
    let slp = Regex::new(r"[ \t]*\n[ \t]*")
        .unwrap()
        .replace_all(&slp_raw, "\n");
    let slp = Regex::new(r"[ \t]{2,}").unwrap().replace_all(&slp, " ");
    let chars: Vec<char> = slp.chars().collect();
    let n = chars.len();

    let mut raw_chars: Vec<char> = Vec::new();
    let mut sep_y: Vec<u8> = Vec::new();
    let mut clause_y: Vec<u8> = Vec::new();

    let mut i = 0usize;
    while i < n {
        let ch = chars[i];
        if ch == '\n' && !raw_chars.is_empty() {
            let prev = *raw_chars.last().unwrap();
            let nxt = chars.get(i + 1).copied();
            if has_clause_breaks && nxt.is_some() && rng.random::<f64>() < 0.75 {
                let nxt_c = nxt.unwrap();
                if prev == 'H' && "tTsScCjJwWqQ".contains(nxt_c) {
                    let rep = if "tTs".contains(nxt_c) {
                        's'
                    } else if "cCS".contains(nxt_c) {
                        'S'
                    } else {
                        'z'
                    };
                    *raw_chars.last_mut().unwrap() = rep;
                    *clause_y.last_mut().unwrap() = 2;
                    i += 1;
                    continue;
                }
                let mut matched = false;
                for (cl_id, lv, rv, mv) in [
                    (3u8, 'a', 'a', 'A'),
                    (3, 'i', 'i', 'I'),
                    (3, 'u', 'u', 'U'),
                    (4, 'a', 'A', 'A'),
                    (4, 'i', 'I', 'I'),
                    (4, 'u', 'U', 'U'),
                    (5, 'a', 'i', 'e'),
                    (5, 'a', 'u', 'o'),
                    (6, 'a', 'e', 'E'),
                    (6, 'a', 'o', 'O'),
                ] {
                    if prev == lv && nxt_c == rv {
                        *raw_chars.last_mut().unwrap() = mv;
                        *clause_y.last_mut().unwrap() = cl_id;
                        i += 2;
                        matched = true;
                        break;
                    }
                }
                if matched {
                    continue;
                }
            }
            if has_clause_breaks {
                *clause_y.last_mut().unwrap() = 1;
            }
            if let Some(nxt_c) = nxt {
                if prev != ' ' && !is_halant_coda_ok(prev) {
                    raw_chars.push(' ');
                    sep_y.push(0);
                    clause_y.push(0);
                } else if is_halant_coda_ok(prev) {
                    let _ = nxt_c;
                    *sep_y.last_mut().unwrap() = 3;
                }
            }
            i += 1;
            continue;
        }

        if (ch == '-' || ch == '–') && !raw_chars.is_empty() {
            *sep_y.last_mut().unwrap() = if ch == '-' { 1 } else { 2 };
            i += 1;
            continue;
        }

        if ch == ' ' && !raw_chars.is_empty() && i + 1 < n {
            let prev = *raw_chars.last().unwrap();
            let nxt = chars[i + 1];
            if (prev == 'o' || prev == 'e')
                && chars.get(i + 1) == Some(&'Z')
                && chars.get(i + 2) == Some(&'r')
                && i + 3 < n
                && !is_all_vowel(chars[i + 3])
                && rng.random::<f64>() < 0.45
            {
                *sep_y.last_mut().unwrap() = 4;
                i += 2;
                continue;
            }
            if (nxt == 'Z' || is_halant_coda_ok(prev)) && rng.random::<f64>() < 0.90 {
                *sep_y.last_mut().unwrap() = 3;
                i += 1;
                continue;
            }
            if is_all_vowel(prev) && !is_all_vowel(nxt) && rng.random::<f64>() < 0.06 {
                *sep_y.last_mut().unwrap() = 3;
                i += 1;
                continue;
            }
        }

        raw_chars.push(ch);
        sep_y.push(0);
        clause_y.push(0);
        i += 1;
    }

    if raw_chars.len() >= 3 {
        Some((raw_chars.into_iter().collect(), sep_y, clause_y))
    } else {
        None
    }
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
            let dev = sanscript::transliterate(
                text,
                sanscript::Scheme::Iast,
                sanscript::Scheme::Devanagari,
            );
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

fn slp_slice(s: &str, from: usize, to: usize) -> &str {
    // SLP1 codec strings are predominantly ASCII (or single non-ASCII punctuation).
    if s.is_ascii() {
        return &s[from..to];
    }
    let b0 = s.char_indices().nth(from).map(|(b, _)| b).unwrap_or(s.len());
    let b1 = s.char_indices().nth(to).map(|(b, _)| b).unwrap_or(s.len());
    &s[b0..b1]
}

fn suffix_last_n(s: &str, k: usize) -> &str {
    if s.len() <= k {
        s
    } else {
        &s[s.len() - k..]
    }
}

fn is_valid_o_avagraha_cut(
    slp_tok: &[u8],
    pos: usize,
    prev_cut: usize,
    next_cut: usize,
    lex: &dyn HyphenLexicon,
) -> bool {
    if pos < prev_cut + 2 || pos + 2 >= next_cut || slp_tok[pos] != b'o' || slp_tok[pos + 1] != b'r'
    {
        return false;
    }
    if is_all_vowel(slp_tok[pos + 2] as char) {
        return false;
    }
    let l_seg = std::str::from_utf8(&slp_tok[prev_cut..=pos]).unwrap_or("");
    let r_seg = std::str::from_utf8(&slp_tok[pos + 1..next_cut]).unwrap_or("");
    let a_rest = format!("a{r_seg}");
    let a_stem_wc = lex
        .stem_base_slp1(&a_rest)
        .map(|st| lex.word_count_slp1(&st))
        .unwrap_or(0);
    let a_score = lex.word_count_slp1(&a_rest).max(a_stem_wc);
    let l_vis = format!("{}aH", &l_seg[..l_seg.len() - 1]);
    let has_una_merger = [("a", "u"), ("a", "U"), ("A", "u"), ("A", "U")]
        .iter()
        .any(|(lv, rv)| {
            let lu = format!("{}{lv}", &l_seg[..l_seg.len() - 1]);
            let rr = format!("{rv}{r_seg}");
            lex.is_valid_member_slp1(&lu, false)
                && (lex.word_count_slp1(&rr) >= 1 || rr.starts_with("Urj"))
        });
    a_score >= 5
        && lex.word_count_slp1(r_seg) == 0
        && lex.word_count_slp1(&l_vis) >= 2
        && !has_una_merger
}

fn is_valid_left_piece(l_seg: &str, lex: &dyn HyphenLexicon) -> bool {
    if (l_seg.ends_with("tum") || l_seg.ends_with("tvA") || l_seg.ends_with("tvI"))
        && l_seg.len() >= 5
    {
        return true;
    }
    if lex
        .restore_left_member_slp1(l_seg)
        .iter()
        .any(|c| lex.is_valid_member_slp1(c, true))
    {
        return true;
    }
    if l_seg.len() >= 6 {
        for k in [8usize, 6, 5, 4] {
            if l_seg.len() > k {
                let lt = &l_seg[l_seg.len() - k..];
                if lex
                    .restore_left_member_slp1(lt)
                    .iter()
                    .any(|c| lex.is_valid_member_slp1(c, k >= 6) || lex.word_count_slp1(c) >= 2)
                {
                    return true;
                }
            }
        }
        if [
            "Adi", "Adya", "AdiBiH", "AdInAm", "rUpa", "rUpA", "maya", "BUta",
        ]
        .iter()
        .any(|suf| l_seg.ends_with(suf))
        {
            return true;
        }
        if !lex.split_vowel_merger_slp1(l_seg).is_empty() {
            return true;
        }
    }
    lex.stem_base_slp1(l_seg).is_some() || lex.word_count_slp1(l_seg) >= 2
}

fn is_valid_right_piece(r_seg: &str, lex: &dyn HyphenLexicon) -> bool {
    let r_norm_owned;
    let r_norm = if let Some(rest) = r_seg.strip_prefix('Z') {
        r_norm_owned = format!("a{rest}");
        r_norm_owned.as_str()
    } else {
        r_seg
    };
    if lex.is_valid_member_slp1(r_norm, true) {
        return true;
    }
    let restored = lex.restore_left_member_slp1(r_norm);
    if restored
        .iter()
        .any(|c| lex.is_valid_member_slp1(c, true) || !lex.split_vowel_merger_slp1(c).is_empty())
    {
        return true;
    }
    if r_norm.ends_with('y') && r_norm.len() >= 4 {
        let base = &r_norm[..r_norm.len() - 1];
        if !lex.split_vowel_merger_slp1(&format!("{base}i")).is_empty()
            || !lex.split_vowel_merger_slp1(&format!("{base}I")).is_empty()
        {
            return true;
        }
    }
    if r_norm.ends_with('v') && r_norm.len() >= 4 {
        let base = &r_norm[..r_norm.len() - 1];
        if !lex.split_vowel_merger_slp1(&format!("{base}u")).is_empty()
            || !lex.split_vowel_merger_slp1(&format!("{base}U")).is_empty()
        {
            return true;
        }
    }
    let closed_all = lex.closed_sets().all;
    if lex
        .split_vowel_merger_slp1(r_norm)
        .iter()
        .any(|(lu, _)| (lu.len() >= 3 && lex.word_count_slp1(lu) >= 4) || closed_all.contains(lu))
    {
        return true;
    }
    if r_norm.len() >= 8 {
        if r_norm.chars().any(is_merged_vowel)
            && (3..r_norm.len().saturating_sub(2)).any(|k| {
                lex.word_count_slp1(&r_norm[..k]) >= 4
                    && ((r_norm.len() - k >= 8 && r_norm[k..].chars().any(is_merged_vowel))
                        || lex.is_valid_member_slp1(&r_norm[k..], true)
                        || lex
                            .split_vowel_merger_slp1(&r_norm[k..])
                            .iter()
                            .any(|(lu, _)| lu.len() >= 3))
            })
        {
            return true;
        }
        if (3..r_norm.len().saturating_sub(2)).any(|k| {
            lex.is_valid_member_slp1(&r_norm[..k], false)
                && lex.is_valid_member_slp1(&r_norm[k..], true)
        }) {
            return true;
        }
    }
    false
}

fn is_valid_space_coda(ch: char, next_ch: char) -> bool {
    match ch {
        'S' => matches!(next_ch, 'c' | 'C' | 'S'),
        'z' => matches!(next_ch, 'w' | 'W' | 'z'),
        's' => matches!(next_ch, 't' | 'T' | 's'),
        'm' => is_all_vowel(next_ch) || next_ch == 'm',
        _ => true,
    }
}

fn stem_or_word_count(slp_w: &str, lex: &dyn HyphenLexicon) -> i64 {
    let mut best = lex.word_count_slp1(slp_w).max(
        lex.stem_base_slp1(slp_w)
            .map(|st| lex.word_count_slp1(&st))
            .unwrap_or(0),
    );
    if best == 0
        && slp_w.len() >= 3
        && slp_w.ends_with(['o', 'r', 's', 'S', 'z', 'd', 'y', 'v'])
    {
        for c in lex.restore_left_member_slp1(slp_w) {
            let sc = lex
                .stem_base_slp1(&c)
                .map(|st| lex.word_count_slp1(&st))
                .unwrap_or(0);
            best = best.max(lex.word_count_slp1(&c)).max(sc);
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn recover_clitic_and_yv_cut(
    slp_tok: &str,
    i: usize,
    l_piece: &str,
    r_seg_next: &str,
    tok_valid: bool,
    closed: &ClosedSets,
    lex: &dyn HyphenLexicon,
) -> i64 {
    let b = slp_tok.as_bytes();
    let ch = b[i] as char;
    let r0 = r_seg_next.as_bytes().first().copied().unwrap_or(0) as char;
    let is_clitic_r = closed.pronouns.contains(r_seg_next) || closed.particles.contains(r_seg_next);

    if ch == 'm'
        && !tok_valid
        && l_piece.len() >= 4
        && is_clitic_r
        && is_all_vowel(r0)
        && lex.is_valid_member_slp1(l_piece, true)
    {
        return 3;
    }
    if matches!(ch, 's' | 'S' | 'z' | 'r') && !tok_valid && is_clitic_r {
        let visarga_ok = (ch == 's' && matches!(r0, 't' | 'T' | 's'))
            || (ch == 'S' && matches!(r0, 'c' | 'C' | 'S'))
            || (ch == 'z' && matches!(r0, 'w' | 'W' | 'z'))
            || (ch == 'r'
                && l_piece.len() >= 3
                && !is_voiceless_cons(r0)
                && (!matches!(l_piece.as_bytes()[l_piece.len() - 2] as char, 'a' | 'A')
                    || ends_with_r_stem(l_piece)));
        let l_cand = format!("{}H", &l_piece[..l_piece.len() - 1]);
        if visarga_ok
            && (lex.word_count_slp1(&l_cand) >= 2
                || (l_cand.len() >= 6 && lex.is_valid_member_slp1(&l_cand, true)))
        {
            return 3;
        }
    }
    if matches!(ch, 'y' | 'v')
        && !tok_valid
        && !is_all_vowel(b[i - 1] as char)
        && is_all_vowel(r0)
        && !lex.is_valid_member_slp1(&format!("{l_piece}{r_seg_next}"), true)
        && !lex
            .restore_left_member_slp1(&format!("{l_piece}{r_seg_next}"))
            .iter()
            .any(|c| lex.is_valid_member_slp1(c, true))
        && !(is_merged_vowel(r0) && lex.is_merger_veto_slp1(slp_tok, i + 1))
    {
        let l_fem_ok = lex.word_count_slp1(&format!("{l_piece}A")) >= 1
            || lex.stem_base_slp1(&format!("{l_piece}A")).is_some();
        if r0 == 'A'
            && l_fem_ok
            && is_valid_right_piece(&format!("a{}", &r_seg_next[1..]), lex)
        {
            return 0;
        }
        let all_rests = lex.restore_left_member_slp1(l_piece);
        if !all_rests.iter().any(|c| closed.upasargas.contains(c)) {
            let rests: Vec<String> = all_rests
                .into_iter()
                .filter(|c| lex.word_count_slp1(c) >= 5)
                .collect();
            let a_stem_wc = lex
                .word_count_slp1(&format!("{l_piece}a"))
                .max(lex.word_count_slp1(&format!("{l_piece}A")));
            let r_direct_ok = lex.word_count_slp1(r_seg_next) >= 2 || is_clitic_r;
            let max_rest = rests.iter().map(|c| lex.word_count_slp1(c)).max().unwrap_or(0);
            if !rests.is_empty()
                && a_stem_wc < max_rest
                && r_direct_ok
                && (r_seg_next.len() >= 3 || is_clitic_r)
            {
                return if rests[0] == "iti" { 3 } else { 1 };
            }
        }
    }
    if ch == 'a'
        && matches!(&slp_tok[i + 1..], "ja" | "jA" | "jam" | "jaM" | "jaH")
        && lex.word_count_slp1(&l_piece[i.saturating_sub(7)..]) >= 5
    {
        return 1;
    }
    0
}

fn recover_subthreshold_cuts(
    slp_tok: &str,
    cuts: &mut [i64],
    p_non_zero: &[f64],
    best_cls: &[i64],
    closed: &ClosedSets,
    lex: &dyn HyphenLexicon,
) {
    let b = slp_tok.as_bytes();
    let n = b.len();
    let tok_valid = lex.is_valid_member_slp1(slp_tok, true)
        || (slp_tok.ends_with('M')
            && lex.is_valid_member_slp1(&format!("{}m", &slp_tok[..n - 1]), true));

    for i in 1..n.saturating_sub(1) {
        if cuts[i] != 0 {
            continue;
        }
        let next_existing = (i + 1..n - 1)
            .find(|&k| cuts[k] != 0)
            .unwrap_or(n - 1);
        let l_piece = &slp_tok[..=i];
        let r_piece = &slp_tok[i + 1..];
        let r_seg_next = &slp_tok[i + 1..=next_existing];
        if !l_piece.chars().any(is_all_vowel) || !r_seg_next.chars().any(is_all_vowel) {
            continue;
        }
        let ch = b[i] as char;
        if !tok_valid && is_valid_o_avagraha_cut(b, i, 0, next_existing + 1, lex) {
            cuts[i] = 4;
            continue;
        }
        if l_piece.ends_with("tum")
            && l_piece.len() >= 5
            && is_all_vowel(r_piece.as_bytes()[0] as char)
            && !tok_valid
            && !["maya", "mayI", "mayA", "maye", "mAn", "mat"]
                .iter()
                .any(|p| slp_tok[i..].starts_with(p))
            && lex.is_valid_member_slp1(r_seg_next, true)
        {
            cuts[i] = 3;
            continue;
        }
        if p_non_zero[i] >= 0.10 {
            let mut l_ok = false;
            for k in [l_piece.len(), 8, 6, 5] {
                let lt = suffix_last_n(l_piece, k);
                if lex
                    .restore_left_member_slp1(lt)
                    .iter()
                    .any(|c| lex.is_valid_member_slp1(c, true))
                {
                    l_ok = true;
                    break;
                }
            }
            let r_ok = lex.is_valid_member_slp1(r_seg_next, true)
                || lex
                    .restore_left_member_slp1(r_seg_next)
                    .iter()
                    .any(|c| lex.is_valid_member_slp1(c, true));
            if matches!(ch, 'm' | 'd' | 'r' | 's' | 'S' | 'z' | 'c') && l_ok && r_ok {
                if !(p_non_zero[i] < 0.50
                    && lex.word_count_slp1(r_seg_next) < 2
                    && !closed.pronouns.contains(r_seg_next)
                    && !closed.particles.contains(r_seg_next))
                {
                    cuts[i] = best_cls[i];
                }
            } else if matches!(ch, 'y' | 'v') && l_ok && r_ok {
                cuts[i] = best_cls[i];
            } else if p_non_zero[i] >= 0.35
                && is_short_vowel(ch)
                && r_ok
                && (lex.word_count_slp1(l_piece) >= 2
                    || lex
                        .split_vowel_merger_slp1(l_piece)
                        .iter()
                        .any(|(_, ru)| lex.word_count_slp1(ru) >= 5 && ru.len() >= 4))
            {
                cuts[i] = best_cls[i];
            }
        }
        if matches!(ch, 's' | 'S' | 'z')
            && !tok_valid
            && l_piece.len() >= 4
            && i + 1 < n - 1
            && (b[i + 1] as char) == ch
            && !matches!(r_seg_next, "su" | "zu")
            && !["nis", "dus", "niS", "duS"]
                .iter()
                .any(|p| l_piece.ends_with(p))
        {
            let l_vis_ok = lex.is_valid_member_slp1(&format!("{}H", &l_piece[..l_piece.len() - 1]), true)
                || [8usize, 6]
                    .into_iter()
                    .filter(|&k| l_piece.len() >= k)
                    .any(|k| {
                        let lt = &l_piece[l_piece.len() - k..];
                        lt.len() >= 4
                            && lex.is_valid_member_slp1(&format!("{}H", &lt[..lt.len() - 1]), true)
                    });
            let r_sib_ok = lex.word_count_slp1(r_seg_next) >= 1
                || lex.is_valid_member_slp1(r_seg_next, true)
                || (4..8.min(r_seg_next.len()))
                    .any(|k| lex.word_count_slp1(&r_seg_next[..k]) >= 10);
            if l_vis_ok && r_sib_ok {
                cuts[i] = 3;
                continue;
            }
        }
        if cuts[i] == 0 && n <= 22 {
            cuts[i] =
                recover_clitic_and_yv_cut(slp_tok, i, l_piece, r_seg_next, tok_valid, closed, lex);
        }
    }
    // Undo subthreshold stem-sharding when l_seg + prefix of r_seg is a high-frequency noun (e.g. rajas + valA -> rajasvalA)
    for i in 1..n.saturating_sub(1) {
        if cuts[i] != 0 && p_non_zero[i] < 0.50 {
            let next_c = (i + 1..n - 1).find(|&k| cuts[k] != 0).unwrap_or(n - 1);
            let combined_seg = &slp_tok[..=next_c];
            let l_sc = lex.word_count_slp1(&slp_tok[..=i]);
            let comb_sc = stem_or_word_count(combined_seg, lex);
            if comb_sc >= 50 && comb_sc >= l_sc * 3 && lex.word_count_slp1(&slp_tok[i + 1..=next_c]) < 10 {
                cuts[i] = 0;
            }
        }
    }
}

fn prune_pre_cuts(slp_tok: &str, cuts: &mut [i64], lex: &dyn HyphenLexicon) {
    let b = slp_tok.as_bytes();
    let n = b.len();
    let pre_pos: Vec<usize> = (0..n.saturating_sub(1))
        .filter(|&i| cuts[i] != 0)
        .collect();
    let mut last_kept = 0usize;
    for (idx_k, &pos) in pre_pos.iter().enumerate() {
        let cls = cuts[pos];
        let prev_cut = last_kept;
        let next_cut = if idx_k + 1 < pre_pos.len() {
            pre_pos[idx_k + 1] + 1
        } else {
            n
        };
        let l_seg = &slp_tok[prev_cut..=pos];
        let r_seg = &slp_tok[pos + 1..next_cut];
        let ch = b[pos] as char;
        if cls == 3
            && ch == 'n'
            && pos >= prev_cut + 3
            && (b[pos - 2] as char) == 'm'
            && is_all_vowel(b[pos - 1] as char)
            && stem_or_word_count(&slp_tok[prev_cut..=pos - 2], lex) >= 20
            && stem_or_word_count(&slp_tok[pos - 1..next_cut], lex)
                >= 10.max(stem_or_word_count(r_seg, lex) * 5)
        {
            cuts[pos] = 0;
            cuts[pos - 2] = 3;
            last_kept = pos - 1;
            continue;
        }
        if matches!(cls, 1 | 2)
            && is_all_vowel(ch)
            && pos + 3 < next_cut
            && !is_all_vowel(b[pos + 1] as char)
            && is_all_vowel(b[pos + 2] as char)
            && stem_or_word_count(r_seg, lex) == 0
            && !lex.is_valid_member_slp1(r_seg, true)
            && lex.word_count_slp1(&slp_tok[prev_cut..=pos + 2]) >= 20
            && stem_or_word_count(&slp_tok[pos + 3..next_cut], lex) >= 10
        {
            cuts[pos] = 0;
            cuts[pos + 2] = cls;
            last_kept = pos + 3;
            continue;
        }
        if !l_seg.chars().any(is_all_vowel) || !r_seg.chars().any(is_all_vowel) {
            cuts[pos] = 0;
        } else if cls == 3 && !is_valid_space_coda(ch, b[pos + 1] as char) {
            cuts[pos] = 0;
        } else if cls == 3 && !is_valid_left_piece(l_seg, lex) {
            cuts[pos] = 0;
        } else if matches!(cls, 1 | 2)
            && is_all_vowel(ch)
            && l_seg.len() <= 7
            && !is_valid_left_piece(l_seg, lex)
        {
            cuts[pos] = 0;
        }
        if cuts[pos] != 0 {
            last_kept = pos + 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn should_veto_yv_cut(
    slp_tok: &str,
    pos: usize,
    next_cut: usize,
    l_seg: &str,
    r_seg: &str,
    closed: &ClosedSets,
    lex: &dyn HyphenLexicon,
) -> bool {
    let l_rests = lex.restore_left_member_slp1(l_seg);
    let l_closed = l_rests
        .iter()
        .any(|c| closed.upasargas.contains(c) || closed.particles.contains(c) || closed.pronouns.contains(c));
    if !l_closed
        && lex
            .restore_left_member_slp1(&format!("{l_seg}{r_seg}"))
            .iter()
            .any(|c| lex.is_valid_member_slp1(c, true))
    {
        return true;
    }
    let b = slp_tok.as_bytes();
    if pos + 1 < b.len() && is_merged_vowel(b[pos + 1] as char) {
        let l_strong = l_closed || l_rests.iter().any(|c| lex.word_count_slp1(c) >= 10);
        let l_fem_ok = !l_closed
            && (lex.word_count_slp1(&format!("{l_seg}A")) >= 1
                || lex.stem_base_slp1(&format!("{l_seg}A")).is_some());
        return (lex.is_merger_veto_slp1(slp_tok, pos + 1) && !l_strong)
            || ((b[pos + 1] as char) == 'A'
                && is_valid_right_piece(&format!("a{}", &slp_tok[pos + 2..next_cut]), lex)
                && (!l_strong || (l_fem_ok && lex.word_count_slp1(r_seg) < 10)));
    }
    false
}

fn fix_shifted_hyphen_cut(
    slp_tok: &str,
    cuts: &mut [i64],
    pos: usize,
    prev_cut: usize,
    l_seg: &str,
    r_seg: &str,
    lex: &dyn HyphenLexicon,
) {
    let b = slp_tok.as_bytes();
    let ch = b[pos] as char;
    if ch == 'u'
        && l_seg.len() >= 8
        && lex.word_count_slp1(l_seg) == 0
        && matches!(&l_seg[l_seg.len() - 3..l_seg.len() - 1], "cC" | "CC")
        && (lex.word_count_slp1(&format!("Su{r_seg}")) >= 2
            || (r_seg.ends_with("ma")
                && lex.word_count_slp1(&format!("Su{}", &r_seg[..r_seg.len() - 2])) >= 2))
    {
        cuts[pos] = 0;
        cuts[pos - 2] = 3;
        return;
    }
    if ch != 'a' || pos < prev_cut + 2 {
        return;
    }
    if (b[pos - 1] as char) == 'k'
        && lex.word_count_slp1(l_seg) == 0
        && lex.stem_base_slp1(l_seg).is_none()
        && l_seg.len() >= 6
        && is_stop(l_seg.as_bytes()[l_seg.len() - 3] as char)
        && lex.word_count_slp1(&format!("ka{r_seg}")) >= 2
    {
        cuts[pos] = 0;
        cuts[pos - 2] = 3;
        return;
    }
    if pos >= prev_cut + 4
        && is_all_vowel(b[pos - 2] as char)
        && (is_stop(b[pos - 1] as char) || matches!(b[pos - 1] as char, 'S' | 'z' | 's'))
    {
        let l_back2 = &l_seg[..l_seg.len() - 2];
        let r_back2 = format!("{}{r_seg}", &l_seg[l_seg.len() - 2..]);
        let l_cur_sc = stem_or_word_count(l_seg, lex);
        let r_cur_sc = stem_or_word_count(r_seg, lex);
        let l_sh_sc = stem_or_word_count(l_back2, lex);
        let r_sh_sc = stem_or_word_count(&r_back2, lex);
        let r_back2_merged_ok = r_cur_sc == 0 && !lex.split_vowel_merger_slp1(&r_back2).is_empty();
        if l_back2.len() >= 3
            && l_sh_sc >= 20.max(l_cur_sc * 10)
            && ((r_sh_sc >= 20 && r_sh_sc > r_cur_sc * 2) || (l_cur_sc == 0 && r_back2_merged_ok))
        {
            cuts[pos] = 0;
            cuts[pos - 2] = 1;
            return;
        }
    }
    let l_back = &l_seg[..l_seg.len() - 1];
    let r_back = format!("a{r_seg}");
    if l_seg == "antara" && r_seg.starts_with("jAyamAn") {
        cuts[pos] = 0;
        cuts[pos - 1] = 3;
    } else if (b[pos - 1] as char) == 'r'
        && !is_valid_left_piece(l_seg, lex)
        && lex.is_valid_member_slp1(&r_back, true)
    {
        cuts[pos] = 0;
        cuts[pos - 1] = 3;
    } else if (b[pos - 1] as char) == 'm'
        && is_all_vowel(b[pos - 2] as char)
        && lex.word_count_slp1(l_seg) == 0
        && lex.stem_base_slp1(l_seg).is_none()
        && (lex.word_count_slp1(&l_back[..l_back.len() - 1]) >= 2
            || [5usize, 6]
                .into_iter()
                .filter(|&k| l_back.len() > k)
                .any(|k| lex.is_valid_member_slp1(&l_back[l_back.len() - k..l_back.len() - 1], true))
            || l_back.ends_with("Cukram"))
        && lex.is_valid_member_slp1(&r_back, true)
        && !(l_seg.len() >= 5
            && (l_seg.ends_with("krama") || l_seg.ends_with("rama"))
            && !l_seg.ends_with("Cukrama"))
    {
        cuts[pos] = 0;
        cuts[pos - 1] = 3;
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_hyphen_cut(
    slp_tok: &str,
    cuts: &mut [i64],
    p_non_zero: &[f64],
    pos: usize,
    prev_cut: usize,
    next_cut: usize,
    l_seg: &str,
    r_seg: &str,
    tok_valid: bool,
    closed: &ClosedSets,
    lex: &dyn HyphenLexicon,
) {
    let b = slp_tok.as_bytes();
    let ch = b[pos] as char;
    let r0 = r_seg.as_bytes()[0] as char;
    if is_short_vowel(ch)
        && lex.word_count_slp1(r_seg) == 0
        && pos + 1 < next_cut - 1
        && is_halant_coda_ok(b[pos + 1] as char)
    {
        let l_sh = format!("{l_seg}{}", b[pos + 1] as char);
        let r_sh = &slp_tok[pos + 2..next_cut];
        let is_clitic_sh = closed.pronouns.contains(r_sh) || closed.particles.contains(r_sh);
        if (lex.word_count_slp1(l_seg) < 5 || is_clitic_sh)
            && r_sh.chars().any(is_all_vowel)
            && lex
                .restore_left_member_slp1(&l_sh)
                .iter()
                .any(|c| lex.is_valid_member_slp1(c, true))
            && (lex.word_count_slp1(r_sh) >= 2
                || (!lex.is_valid_member_slp1(r_seg, true)
                    && lex.is_valid_member_slp1(r_sh, true)))
        {
            cuts[pos] = 0;
            cuts[pos + 1] = if is_clitic_sh || (b[pos + 1] as char) == 'm' {
                3
            } else {
                1
            };
            return;
        }
    }

    if matches!(ch, 'a' | 'A')
        && pos >= prev_cut + 2
        && (b[pos - 1] as char) == 'm'
        && is_all_vowel(b[pos - 2] as char)
        && (lex.word_count_slp1(r_seg) < 5 || lex.word_count_slp1(l_seg) == 0)
    {
        let l_prev = &slp_tok[prev_cut..pos];
        let r_prev = &slp_tok[pos..next_cut];
        let l_cur_sc = stem_or_word_count(l_seg, lex);
        let r_cur_sc = stem_or_word_count(r_seg, lex);
        let r_prev_sc = stem_or_word_count(r_prev, lex);
        let keep_compound = l_cur_sc >= 2 && r_cur_sc >= 5 && r_prev_sc <= r_cur_sc * 2;
        if !keep_compound {
            let l_prev_ok = [l_prev.len(), 8, 6, 5].into_iter().any(|k| {
                let lt = suffix_last_n(l_prev, k);
                lt.len() >= 4 && lex.is_valid_member_slp1(lt, true)
            });
            if l_prev_ok && is_valid_right_piece(r_prev, lex) {
                cuts[pos] = 0;
                cuts[pos - 1] = 3;
                return;
            }
        }
    }

    if matches!(ch, 'a' | 'A')
        && pos >= prev_cut + 3
        && (b[pos - 1] as char) == 'r'
        && lex.word_count_slp1(l_seg) == 0
    {
        let l_prev = &slp_tok[prev_cut..pos];
        let r_prev = &slp_tok[pos..next_cut];
        if !matches!(b[pos - 2] as char, 'a' | 'A') || ends_with_r_stem(l_prev) {
            let l_prev_ok = [l_prev.len(), 8, 6, 5].into_iter().any(|k| {
                let lt = suffix_last_n(l_prev, k);
                lt.len() >= 3
                    && lex
                        .restore_left_member_slp1(lt)
                        .iter()
                        .any(|c| lex.word_count_slp1(c) >= 1)
            });
            if l_prev_ok && is_valid_right_piece(r_prev, lex) {
                cuts[pos] = 0;
                cuts[pos - 1] = 3;
                return;
            }
        }
    }

    if ["sva", "svA", "sve", "svo", "svO"]
        .iter()
        .any(|p| r_seg.starts_with(p))
        && (l_seg.len().saturating_sub(8)..l_seg.len().saturating_sub(1))
            .any(|k| lex.word_count_slp1(&format!("{}sva", &l_seg[k..])) >= 2)
    {
        cuts[pos] = 0;
        return;
    }
    if (l_seg == "saro" || l_seg.ends_with("saro"))
        && stem_or_word_count(&format!("saro{r_seg}"), lex) >= 20
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 'A' && l_seg.len() >= 4 && !matches!(l_seg, "mahA" | "viSvA") {
        let l_short_a = format!("{}a", &l_seg[..l_seg.len() - 1]);
        if lex.word_count_slp1(&l_short_a) >= 50.max(lex.word_count_slp1(l_seg) * 20) {
            cuts[pos] = 0;
            return;
        }
    }
    if r_seg.starts_with("nA")
        && r_seg.len() >= 5
        && stem_or_word_count(&format!("{l_seg}na"), lex) >= 20
        && stem_or_word_count(&format!("a{}", &r_seg[2..]), lex) >= 5
    {
        cuts[pos] = 0;
        return;
    }
    if r_seg.starts_with("mAn")
        && l_seg.contains('r')
        && (stem_or_word_count(&format!("{l_seg}{r_seg}"), lex) >= 20
            || {
                let mut dedup = String::with_capacity(l_seg.len() + r_seg.len());
                let lb = l_seg.as_bytes();
                for idx in 0..lb.len() {
                    if idx >= 1
                        && idx + 1 < lb.len()
                        && lb[idx - 1] == b'r'
                        && matches!(lb[idx], b'd' | b't' | b'D' | b'T')
                        && matches!(lb[idx + 1], b'd' | b't' | b'D' | b'T')
                        && lb[idx].eq_ignore_ascii_case(&lb[idx + 1])
                    {
                        continue;
                    }
                    dedup.push(lb[idx] as char);
                }
                dedup.push_str(r_seg);
                stem_or_word_count(&dedup, lex) >= 20
            })
    {
        cuts[pos] = 0;
        return;
    }
    {
        let l_sc = stem_or_word_count(l_seg, lex);
        for p in 2..=6.min(r_seg.len()) {
            let pref = &r_seg[..p];
            let pref_wc = lex.word_count_slp1(pref);
            if pref_wc < 10 {
                let cand = format!("{l_seg}{pref}");
                let comb_sc = stem_or_word_count(&cand, lex);
                if comb_sc >= 50 && (comb_sc >= l_sc * 3 || pref_wc < 5) {
                    if p == r_seg.len() {
                        cuts[pos] = 0;
                        return;
                    } else if pos + p < next_cut - 1 && is_valid_right_piece(&r_seg[p..], lex) {
                        cuts[pos] = 0;
                        cuts[pos + p] = 1;
                        return;
                    } else if pref_wc < 5 {
                        cuts[pos] = 0;
                        return;
                    }
                }
            }
        }
    }
    if bound_suffixes().contains(r_seg)
        || clitic_hyphen_veto(r_seg)
        || l_seg == "anA"
        || (l_seg == "an" && !is_all_vowel(r0))
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 'a'
        && (r_seg.starts_with("vas") || r_seg.starts_with("vaH"))
        && (l_seg.len().saturating_sub(10)..l_seg.len().saturating_sub(1))
            .any(|k| lex.word_count_slp1(&format!("{}u", &l_seg[k..l_seg.len() - 1])) >= 2)
    {
        cuts[pos] = 0;
        return;
    }
    if l_seg.len() <= 2 && !matches!(l_seg, "go" | "BU") {
        cuts[pos] = 0;
        return;
    }
    if r_seg.len() <= 3
        && !compound_single_char_right(r_seg)
        && (lex
            .restore_left_member_slp1(&format!("{l_seg}{r_seg}"))
            .iter()
            .any(|c| lex.is_valid_member_slp1(c, true))
            || lex.word_count_slp1(r_seg) < 20
            || (l_seg.len() <= 8 && lex.word_count_slp1(l_seg) == 0))
    {
        cuts[pos] = 0;
        return;
    }
    if tok_valid && l_seg.len() <= 3 && !matches!(l_seg, "go" | "BU" | "nO" | "strI") {
        cuts[pos] = 0;
        return;
    }
    if is_all_vowel(ch) && l_seg.len() <= 8 && !is_valid_left_piece(l_seg, lex) {
        cuts[pos] = 0;
        return;
    }
    if ch == 'r'
        && ((l_seg.len() >= 2
            && matches!(l_seg.as_bytes()[l_seg.len() - 2] as char, 'a' | 'A')
            && !ends_with_r_stem(l_seg))
            || (is_voiceless_cons(r0) && !ends_with_r_stem(l_seg))
            || (r0 == 'a' && r_seg.len() >= 3 && bound_suffixes().contains(&r_seg[1..]))
            || !is_valid_left_piece(l_seg, lex))
    {
        cuts[pos] = 0;
        return;
    }
    if l_seg.len() >= 8
        && ch == 'a'
        && lex.word_count_slp1(l_seg) == 0
        && l_seg.ends_with("Ana")
        && lex.word_count_slp1(&format!("{}a", &l_seg[..l_seg.len() - 3])) >= 5
    {
        cuts[pos] = 0;
        return;
    }
    if !is_valid_right_piece(r_seg, lex)
        && !(compound_single_char_right(r_seg)
            && l_seg.len() >= 4
            && is_valid_left_piece(l_seg, lex))
    {
        cuts[pos] = 0;
        return;
    }
    if is_short_vowel(ch) {
        for k in l_seg.len().saturating_sub(8)..l_seg.len().saturating_sub(3) {
            let lt = &l_seg[k..];
            let joined_cand = format!("{lt}{r_seg}");
            let joined_wc = stem_or_word_count(&joined_cand, lex);
            let lt_wc = lex.word_count_slp1(lt);
            let cond = (p_non_zero[pos] < 0.75 && joined_wc >= 50)
                || if lt_wc > 0 {
                    joined_wc > 20.max(lt_wc * 3)
                } else {
                    true
                };
            if joined_wc >= 2 && cond {
                cuts[pos] = 0;
                return;
            }
        }
    }
    if ch == 's' && lex.word_count_slp1(&format!("{l_seg}{r_seg}")) >= 500 {
        cuts[pos] = 0;
        return;
    }
    if slp_tok[pos + 1..].contains("or") && l_seg == "prARa" && slp_tok.contains("Atmanor") {
        cuts[pos] = 0;
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_space_cut(
    slp_tok: &str,
    cuts: &mut [i64],
    p_non_zero: &[f64],
    pos: usize,
    prev_cut: usize,
    next_cut: usize,
    l_seg: &str,
    r_seg: &str,
    closed: &ClosedSets,
    lex: &dyn HyphenLexicon,
) {
    let b = slp_tok.as_bytes();
    let ch = b[pos] as char;
    let r0 = r_seg.as_bytes()[0] as char;
    if !is_valid_space_coda(ch, b[pos + 1] as char) {
        cuts[pos] = 0;
        return;
    }
    if bound_suffixes().contains(r_seg) || l_seg == "anA" || (l_seg == "an" && !is_all_vowel(r0)) {
        cuts[pos] = 0;
        return;
    }
    if l_seg.len() == 2
        && is_short_vowel(ch)
        && !is_all_vowel(b[pos + 1] as char)
        && (lex.is_valid_member_slp1(slp_tok, true)
            || (l_seg == "ha"
                && (prev_cut == 0
                    || (2..8.min(r_seg.len()).saturating_add(1))
                        .any(|k| lex.is_valid_member_slp1(&format!("{l_seg}{}", &r_seg[..k]), true)))))
    {
        cuts[pos] = 0;
        return;
    }
    let lr = format!("{l_seg}{r_seg}");
    if l_seg.len() <= 2
        && lex.word_count_slp1(&lr) >= 10
        && !matches!(r_seg, "ca" | "vA" | "hi")
        && !matches!(lr.as_str(), "saca" | "nahi" | "yadi")
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 'm'
        && r_seg.starts_with("As")
        && lex
            .restore_left_member_slp1(&format!("{l_seg}As"))
            .iter()
            .any(|c| lex.is_valid_member_slp1(c, true))
    {
        cuts[pos] = 0;
        return;
    }
    if ch == (b[pos + 1] as char)
        && !matches!(ch, 's' | 'S' | 'z')
        && !lex.is_valid_member_slp1(r_seg, true)
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 'm'
        && lex.word_count_slp1(r_seg) == 0
        && lex.stem_base_slp1(r_seg).is_none()
        && lex.word_count_slp1(l_seg) == 0
    {
        let has_prefix_stem = (1.max(l_seg.len().saturating_sub(8))..l_seg.len().saturating_sub(2))
            .any(|k| lex.word_count_slp1(&l_seg[k..l_seg.len() - 1]) > 20);
        if lex.stem_base_slp1(l_seg).is_none() || has_prefix_stem {
            cuts[pos] = 0;
            return;
        }
    }
    if ch == 'm'
        && l_seg.len() >= 4
        && !closed.particles.contains(r_seg)
        && !closed.pronouns.contains(r_seg)
        && lex.word_count_slp1(&l_seg[..l_seg.len() - 1]) > 20.max(lex.word_count_slp1(l_seg) * 5)
    {
        let m_right = format!("m{r_seg}");
        if lex.word_count_slp1(r_seg) == 0
            && lex
                .restore_left_member_slp1(&m_right)
                .iter()
                .any(|c| lex.is_valid_member_slp1(c, true))
        {
            cuts[pos] = 0;
            return;
        }
        if lex.word_count_slp1(&m_right) > lex.word_count_slp1(r_seg).max(1) * 5
            || (lex.word_count_slp1(r_seg) == 0
                && lex.stem_base_slp1(r_seg).is_none()
                && stem_or_word_count(&m_right, lex) >= 20)
        {
            cuts[pos] = 0;
            cuts[pos - 1] = 1;
            return;
        }
    }
    if r_seg == "Aya" && l_seg.ends_with('m') && lex.stem_base_slp1(&lr).is_some() {
        cuts[pos] = 0;
        return;
    }
    if lex.word_count_slp1(l_seg) == 0
        && !lex
            .restore_left_member_slp1(l_seg)
            .iter()
            .any(|c| lex.word_count_slp1(c) >= 1)
        && r_seg.len() <= 3
        && l_seg.len() >= 2
        && lex.word_count_slp1(&format!("{}{r_seg}", &l_seg[l_seg.len() - 2..])) >= 10
    {
        cuts[pos] = 0;
        return;
    }
    if !closed.particles.contains(r_seg)
        && !closed.pronouns.contains(r_seg)
        && ((r_seg.len() <= 2 && !valid_two_char_space_word(r_seg))
            || (r_seg.len() <= 3
                && (lex.word_count_slp1(&lr) >= 2
                    || lex.stem_base_slp1(&lr).is_some()
                    || r_seg == "ntu")))
    {
        cuts[pos] = 0;
        return;
    }
    let r_valid = is_valid_right_piece(r_seg, lex)
        || (ch == 'c'
            && r_seg.starts_with('C')
            && (is_valid_right_piece(&format!("S{}", &r_seg[1..]), lex)
                || (r_seg.ends_with("ma")
                    && is_valid_right_piece(&format!("S{}", &r_seg[1..r_seg.len() - 2]), lex))));
    if !is_valid_left_piece(l_seg, lex) || !r_valid {
        cuts[pos] = 0;
        return;
    }
    if matches!(ch, 's' | 'S' | 'z' | 'r') && p_non_zero[pos] < 0.70 {
        let l_ok = [l_seg.len(), 8, 6, 5, 4].into_iter().any(|k| {
            let lt = suffix_last_n(l_seg, k);
            lex.restore_left_member_slp1(lt)
                .iter()
                .any(|c| lex.is_valid_member_slp1(c, true))
        });
        let r_sib_ok = lex.is_valid_member_slp1(r_seg, true)
            || (4..8.min(r_seg.len())).any(|k| lex.word_count_slp1(&r_seg[..k]) >= 10);
        if !l_ok && !r_sib_ok {
            cuts[pos] = 0;
            return;
        }
    }
    if ch == 'd'
        && pos >= prev_cut + 3
        && (b[pos - 2] as char) == 'd'
        && is_all_vowel(b[pos - 1] as char)
    {
        let l_ok = [l_seg.len(), 8, 6].into_iter().any(|k| {
            let lt = suffix_last_n(l_seg, k);
            lex.restore_left_member_slp1(lt)
                .iter()
                .any(|c| lex.word_count_slp1(c) >= 2)
        });
        let r_back_ok = lex.word_count_slp1(&slp_tok[pos - 1..next_cut]) >= 5
            || (4..10.min(next_cut - pos + 2))
                .any(|k| lex.word_count_slp1(&slp_tok[pos - 1..pos - 1 + k]) >= 10);
        if !l_ok && lex.word_count_slp1(r_seg) == 0 && r_back_ok {
            cuts[pos] = 0;
            cuts[pos - 2] = 3;
            return;
        }
    }
    if ch == 'r'
        && !lex.is_valid_member_slp1(r_seg, true)
        && lex.split_vowel_merger_slp1(r_seg).is_empty()
        && !lex
            .restore_left_member_slp1(l_seg)
            .iter()
            .any(|c| lex.is_valid_member_slp1(c, true))
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 'n'
        && pos >= prev_cut + 3
        && (b[pos - 2] as char) == 'm'
        && is_all_vowel(b[pos - 1] as char)
        && !closed.particles.contains(r_seg)
        && !closed.pronouns.contains(r_seg)
    {
        let l_m = &slp_tok[prev_cut..=pos - 2];
        let r_m = &slp_tok[pos - 1..next_cut];
        if stem_or_word_count(l_m, lex) >= 20
            && stem_or_word_count(r_m, lex) >= 10.max(stem_or_word_count(r_seg, lex) * 5)
        {
            cuts[pos] = 0;
            cuts[pos - 2] = 3;
            return;
        }
    }
    if ch == 'r'
        && l_seg.len() >= 2
        && matches!(l_seg.as_bytes()[l_seg.len() - 2] as char, 'a' | 'A')
        && !ends_with_r_stem(l_seg)
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 'r'
        && ((r0 == 'a' && r_seg.len() >= 3 && bound_suffixes().contains(&r_seg[1..]))
            || (matches!(r0, 'a' | 'A')
                && !ends_with_r_stem(l_seg)
                && !lex.is_valid_member_slp1(l_seg, false)
                && lex
                    .restore_left_member_slp1(l_seg)
                    .iter()
                    .all(|c| lex.word_count_slp1(c) < 5)
                && lex.word_count_slp1(&format!("{l_seg}a")) >= 10))
    {
        cuts[pos] = 0;
        return;
    }
    if matches!(ch, 'a' | 'A')
        && pos >= prev_cut + 3
        && matches!(b[pos - 1] as char, 'y' | 'v')
    {
        let l_prev = &slp_tok[prev_cut..pos];
        let r_prev = &slp_tok[pos..next_cut];
        if lex
            .restore_left_member_slp1(l_prev)
            .iter()
            .any(|c| lex.word_count_slp1(c) >= 20)
        {
            let r_prev_sc = lex.word_count_slp1(r_prev).max(
                lex.stem_base_slp1(r_prev)
                    .map(|st| lex.word_count_slp1(&st))
                    .unwrap_or(0),
            );
            let r_cur_sc = lex.word_count_slp1(r_seg).max(
                lex.stem_base_slp1(r_seg)
                    .map(|st| lex.word_count_slp1(&st))
                    .unwrap_or(0),
            );
            if r_prev_sc > r_cur_sc * 2 {
                cuts[pos] = 0;
                cuts[pos - 1] = 3;
                return;
            }
        }
    }
    if ch == 'd'
        && lex.word_count_slp1(l_seg) == 0
        && pos >= prev_cut + 2
        && matches!(b[pos - 1] as char, 'a' | 'A')
    {
        let l_ok = [l_seg.len(), 8, 6].into_iter().any(|k| {
            let lt = suffix_last_n(l_seg, k);
            lex.restore_left_member_slp1(lt)
                .iter()
                .any(|c| lex.word_count_slp1(c) >= 20)
        });
        if !l_ok
            && lex.word_count_slp1(&r_seg[..r_seg.len().min(5)]) < 10
            && (4..10.min(next_cut - pos + 2))
                .any(|k| lex.word_count_slp1(&slp_tok[pos - 1..pos - 1 + k]) >= 50)
        {
            cuts[pos] = 0;
            return;
        }
    }
    if ch == 'r'
        && l_seg.ends_with("Atmanor")
        && lex.word_count_slp1(r_seg) >= 5
        && !closed.pronouns.contains(r_seg)
        && !closed.particles.contains(r_seg)
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 'r'
        && pos > prev_cut + 2
        && matches!(b[pos + 1] as char, 'a' | 'A')
        && !closed.particles.contains(r_seg)
        && !closed.pronouns.contains(r_seg)
        && lex.word_count_slp1(l_seg) == 0
    {
        let l_sh = &l_seg[..l_seg.len() - 1];
        let r_sh = format!("r{r_seg}");
        let l_sh_sc = stem_or_word_count(l_sh, lex);
        let r_sh_sc = stem_or_word_count(&r_sh, lex);
        let r_cur_sc = stem_or_word_count(r_seg, lex);
        if l_sh_sc >= 20 && r_sh_sc >= 20.max(r_cur_sc * 5) {
            cuts[pos] = 0;
            cuts[pos - 1] = 1;
            return;
        }
        if r_cur_sc < 10 && stem_or_word_count(&lr, lex) >= 20 {
            cuts[pos] = 0;
            return;
        }
    }
    if ch == 'm'
        && pos + 1 < next_cut - 1
        && (b[pos + 1] as char) == 'a'
        && !closed.particles.contains(r_seg)
        && !closed.pronouns.contains(r_seg)
    {
        let l_sh = format!("{l_seg}a");
        let r_sh = &r_seg[1..];
        let l_sh_sc = stem_or_word_count(&l_sh, lex);
        let r_sh_sc = stem_or_word_count(r_sh, lex);
        let r_cur_sc = stem_or_word_count(r_seg, lex);
        let r_sh_prefix_ok =
            (3..=10.min(r_sh.len())).any(|k| lex.word_count_slp1(&r_sh[..k]) >= 20);
        let r_cur_prefix_ok =
            (4..=10.min(r_seg.len())).any(|k| lex.word_count_slp1(&r_seg[..k]) >= 20);
        if l_sh_sc >= 20
            && (r_sh_sc >= 20.max(r_cur_sc * 5)
                || (r_cur_sc == 0
                    && !r_cur_prefix_ok
                    && (r_sh_sc >= 2 || (is_valid_right_piece(r_sh, lex) && r_sh_prefix_ok))))
        {
            cuts[pos] = 0;
            cuts[pos + 1] = 1;
            return;
        }
    }
    if is_short_vowel(ch)
        && r_seg.starts_with("sT")
        && matches!(
            r_seg,
            "sTa" | "sTA" | "sTam" | "sTaM" | "sTaH" | "sTe" | "sTAn" | "sTAnAm" | "sTena" | "sTAt" | "sTAd"
        )
    {
        cuts[pos] = 1;
        return;
    }
    if ch == 'm'
        && l_seg.len() >= 5
        && ["ayam", "ayaH", "ayA", "ayI", "aye", "ayo"]
            .iter()
            .any(|p| r_seg.starts_with(p))
        && (stem_or_word_count(&lr, lex) >= 2
            || lex.word_count_slp1(&format!("{}maya", &l_seg[..l_seg.len() - 1])) >= 2)
    {
        cuts[pos] = 0;
        return;
    }
    if ch == 's'
        && pos + 2 < next_cut - 1
        && r_seg.starts_with("tu")
        && r_seg.len() >= 4
        && stem_or_word_count(r_seg, lex) == 0
        && stem_or_word_count(&format!("{l_seg}tu"), lex) >= 20
        && stem_or_word_count(&r_seg[2..], lex) >= 2
    {
        cuts[pos] = 0;
        cuts[pos + 2] = 1;
        return;
    }
    if ch == 'd'
        && lex.word_count_slp1(l_seg) == 0
        && !closed.particles.contains(r_seg)
        && !closed.pronouns.contains(r_seg)
        && l_seg.len() >= 3
        && stem_or_word_count(&format!("{}{r_seg}", &l_seg[l_seg.len() - 3..]), lex) >= 2
        && lex.word_count_slp1(&format!("{}t", &l_seg[..l_seg.len() - 1])) == 0
    {
        cuts[pos] = 0;
    }
}

fn is_prefix_merger_veto(l_seg: &str, r_seg: &str, lex: &dyn HyphenLexicon) -> bool {
    let ch = match l_seg.as_bytes().last() {
        Some(&b) => b as char,
        None => return false,
    };
    let Some(exps) = merger_exps(ch) else {
        return false;
    };
    let l_pre = &l_seg[..l_seg.len() - 1];
    if l_pre.is_empty() || r_seg.is_empty() {
        return false;
    }
    for &(lv, rv) in exps {
        let lu = format!("{l_pre}{lv}");
        let lu_ok = lex.word_count_slp1(&lu) >= 4
            || (lu.len() >= 6
                && [8usize, 6, 5, 4]
                    .into_iter()
                    .any(|k| lu.len() > k && lex.word_count_slp1(&lu[lu.len() - k..]) >= 4));
        if !lu_ok {
            continue;
        }
        let ru = format!("{rv}{r_seg}");
        let ru_ok = lex.is_valid_member_slp1(&ru, true)
            || (ru.len() >= 8
                && (4..ru.len().saturating_sub(2)).any(|k| {
                    stem_or_word_count(&ru[..k], lex) >= 5 && is_valid_right_piece(&ru[k..], lex)
                }));
        if ru_ok {
            if lex.word_count_slp1(l_seg) >= 6
                && lex.is_valid_member_slp1(r_seg, true)
                && lex.word_count_slp1(&lu) < 10
            {
                continue;
            }
            return true;
        }
    }
    false
}

pub fn refine_token_cuts_with_lexicon(
    slp_tok: &str,
    raw_sep_preds: &[i64],
    is_prob_matrix: bool,
    sep_probs: Option<&[Vec<f64>]>,
    lex: &dyn HyphenLexicon,
) -> Vec<i64> {
    let b = slp_tok.as_bytes();
    let n = b.len();
    if n == 0 {
        return Vec::new();
    }
    if !slp_tok.is_ascii() {
        return vec![0; slp_tok.chars().count()];
    }
    let closed = lex.closed_sets();
    let tok_valid = lex.word_count_slp1(slp_tok) >= 2
        || (slp_tok.ends_with('M')
            && lex.word_count_slp1(&format!("{}m", &slp_tok[..n - 1])) >= 2);

    let (mut cuts, p_non_zero, best_cls): (Vec<i64>, Vec<f64>, Vec<i64>) =
        if is_prob_matrix {
            if let Some(probs) = sep_probs {
                let mut c = Vec::with_capacity(n);
                let mut pnz = Vec::with_capacity(n);
                let mut bc = Vec::with_capacity(n);
                for row in probs.iter().take(n) {
                    let argmax = row
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                        .map(|(i, _)| i as i64)
                        .unwrap_or(0);
                    let best_c = row[1..]
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                        .map(|(i, _)| (i + 1) as i64)
                        .unwrap_or(1);
                    c.push(argmax);
                    pnz.push(1.0 - row[0]);
                    bc.push(best_c);
                }
                (c, pnz, bc)
            } else {
                let c = raw_sep_preds[..n.min(raw_sep_preds.len())].to_vec();
                let pnz = c.iter().map(|&x| if x > 0 { 1.0 } else { 0.0 }).collect();
                let bc = c.clone();
                (c, pnz, bc)
            }
        } else {
            let c = raw_sep_preds[..n.min(raw_sep_preds.len())].to_vec();
            let pnz = c.iter().map(|&x| if x > 0 { 1.0 } else { 0.0 }).collect();
            let bc = c.clone();
            (c, pnz, bc)
        };
    if cuts.len() < n {
        cuts.resize(n, 0);
    }
    cuts[n - 1] = 0;
    recover_subthreshold_cuts(slp_tok, &mut cuts, &p_non_zero, &best_cls, &closed, lex);
    prune_pre_cuts(slp_tok, &mut cuts, lex);

    for _ in 0..2 {
        let active_pos: Vec<usize> = (0..n.saturating_sub(1))
            .filter(|&i| cuts[i] != 0)
            .collect();
        for (idx_k, &pos) in active_pos.iter().enumerate() {
            let cls = cuts[pos];
            let prev_cut = if idx_k > 0 {
                active_pos[idx_k - 1] + 1
            } else {
                0
            };
            let next_cut = if idx_k + 1 < active_pos.len() {
                active_pos[idx_k + 1] + 1
            } else {
                n
            };
            let l_seg = &slp_tok[prev_cut..=pos];
            let r_seg = &slp_tok[pos + 1..next_cut];
            let ch = b[pos] as char;

            if !l_seg.chars().any(is_all_vowel) || !r_seg.chars().any(is_all_vowel) {
                cuts[pos] = 0;
                continue;
            }
            if cls == 4 {
                if !is_valid_o_avagraha_cut(b, pos, prev_cut, next_cut, lex) {
                    cuts[pos] = 0;
                }
                continue;
            }
            if (!(is_all_vowel(ch) || matches!(ch, 'M' | 'H') || is_halant_coda_ok(ch)))
                || (is_stop(ch) && !is_halant_coda_ok(ch) && is_all_vowel(b[pos + 1] as char))
            {
                cuts[pos] = 0;
                continue;
            }
            if is_merged_vowel(ch)
                && matches!(cls, 1 | 2 | 3)
                && (lex.is_merger_veto_slp1(slp_tok, pos)
                    || lex.is_merger_veto_slp1(&slp_tok[prev_cut..next_cut], pos - prev_cut)
                    || is_prefix_merger_veto(l_seg, r_seg, lex))
            {
                cuts[pos] = 0;
                continue;
            }
            if matches!(ch, 'y' | 'v')
                && matches!(cls, 1 | 2 | 3)
                && should_veto_yv_cut(slp_tok, pos, next_cut, l_seg, r_seg, &closed, lex)
            {
                cuts[pos] = 0;
                continue;
            }
            if matches!(cls, 1 | 2) && closed.upasargas.contains(l_seg) {
                cuts[pos] = 0;
                continue;
            }
            if matches!(cls, 1 | 2) && l_seg == "sva" {
                let veto = (pos + 3..n.min(pos + 14)).any(|m_end| {
                    is_merged_vowel(b[m_end] as char)
                        && lex.is_merger_veto_slp1(slp_tok, m_end)
                        && ["a", "A", "i", "u"]
                            .iter()
                            .any(|lv| lex.word_count_slp1(&format!("{}{lv}", &slp_tok[prev_cut..m_end])) >= 4)
                });
                if veto {
                    cuts[pos] = 0;
                    continue;
                }
            }
            if matches!(cuts[pos], 1 | 2) {
                handle_hyphen_cut(
                    slp_tok,
                    &mut cuts,
                    &p_non_zero,
                    pos,
                    prev_cut,
                    next_cut,
                    l_seg,
                    r_seg,
                    tok_valid,
                    &closed,
                    lex,
                );
                if matches!(cuts[pos], 1 | 2) {
                    fix_shifted_hyphen_cut(slp_tok, &mut cuts, pos, prev_cut, l_seg, r_seg, lex);
                }
            }
            if cuts[pos] == 3 {
                handle_space_cut(
                    slp_tok,
                    &mut cuts,
                    &p_non_zero,
                    pos,
                    prev_cut,
                    next_cut,
                    l_seg,
                    r_seg,
                    &closed,
                    lex,
                );
            }
        }
    }

    let active_pos: Vec<usize> = (0..n.saturating_sub(1))
        .filter(|&i| cuts[i] != 0)
        .collect();
    for (idx_k, &pos) in active_pos.iter().enumerate() {
        if matches!(cuts[pos], 1 | 2) {
            let prev_cut = if idx_k > 0 {
                active_pos[idx_k - 1] + 1
            } else {
                0
            };
            let next_cut = if idx_k + 1 < active_pos.len() {
                active_pos[idx_k + 1] + 1
            } else {
                n
            };
            let l_seg = &slp_tok[prev_cut..=pos];
            let r_seg = &slp_tok[pos + 1..next_cut];
            let ch = b[pos] as char;
            if closed.particles.contains(r_seg)
                || closed.pronouns.contains(r_seg)
                || (unhyphenatable_right_pada(r_seg) && !(r_seg == "sTa" && next_cut < n))
                || matches!(
                    l_seg,
                    "tvam" | "tad" | "yad" | "aham" | "vayam" | "idam" | "etad" | "videt" | "asi"
                )
                || (r_seg == "Di" && ch == 'd')
                || ((l_seg.ends_with("yEtad")
                    || l_seg.ends_with("yatad")
                    || l_seg.ends_with("yEtat"))
                    && matches!(ch, 'd' | 't'))
                || ((l_seg.ends_with("or") || l_seg.ends_with("er"))
                    && l_seg.len() >= 5
                    && !(l_seg.ends_with("gor") || l_seg.ends_with("hor") || l_seg.ends_with("dor")))
            {
                cuts[pos] = 3;
            }
        }
    }
    cuts
}

fn dev_letter_count(text: &str) -> usize {
    text.chars()
        .filter(|&c| ('\u{0905}'..='\u{0939}').contains(&c) || c.is_ascii_alphabetic())
        .count()
}

fn can_apply_clause_vowel_split(
    slp_tok: &str,
    pos: usize,
    lv: &str,
    rv: &str,
    sep_preds: &[i64],
    lex: &dyn HyphenLexicon,
) -> bool {
    let b = slp_tok.as_bytes();
    let n = b.len();
    if pos < 2 || pos >= n.saturating_sub(2) {
        return false;
    }
    if matches!(b[pos] as char, 'e' | 'o')
        && (b[pos + 1] as char) == 'r'
        && (pos + 2 >= n || !is_all_vowel(b[pos + 2] as char))
    {
        return false;
    }
    if tin_anti_verb(slp_tok) || ends_with_tin_anti_verb(slp_tok) {
        return false;
    }
    let prev_cut = (0..pos)
        .rev()
        .find(|&k| sep_preds[k] != 0)
        .map(|k| k + 1)
        .unwrap_or(0);
    let next_cut = (pos + 1..n - 1)
        .find(|&k| sep_preds[k] != 0)
        .map(|k| k + 1)
        .unwrap_or(n);
    let l_cand = format!("{}{lv}", &slp_tok[prev_cut..pos]);
    let r_cand = format!("{rv}{}", &slp_tok[pos + 1..next_cut]);
    let closed = lex.closed_sets();
    if (r_cand.len() < 3 && !closed.particles.contains(&r_cand)) || r_cand.ends_with('r') {
        return false;
    }
    if !is_valid_left_piece(&l_cand, lex) {
        return false;
    }
    if closed.particles.contains(&r_cand) {
        return true;
    }
    is_valid_right_piece(&r_cand, lex) && (lex.word_count_slp1(&r_cand) >= 2 || r_cand.len() >= 5)
}

#[allow(clippy::too_many_arguments)]
pub fn reconstruct_token_from_slp1(
    orig_tok: &str,
    slp_tok: &str,
    accents: &HashMap<usize, String>,
    raw_sep_preds: &[i64],
    sep_probs: Option<&[Vec<f64>]>,
    clause_preds: Option<&[i64]>,
    scheme: &str,
    is_prob_matrix: bool,
    line_prefix_letters: usize,
    line_suffix_letters: usize,
    lex: &dyn HyphenLexicon,
) -> String {
    if !slp_tok.is_ascii() {
        return orig_tok.to_string();
    }
    let sep_preds =
        refine_token_cuts_with_lexicon(slp_tok, raw_sep_preds, is_prob_matrix, sep_probs, lex);
    let mut pieces_out: Vec<String> = Vec::new();
    let mut cur_slp: Vec<String> = Vec::new();
    let b = slp_tok.as_bytes();
    let n = b.len();
    let mut cur_line_letters = line_prefix_letters;

    let flush = |p: &str| -> String {
        if p.is_empty() {
            String::new()
        } else {
            from_codec_slp1(p, scheme)
        }
    };
    let can_newline_at = |cur_ll: usize, left_dev: &str, rem_slp: &str| -> bool {
        cur_ll + dev_letter_count(left_dev) >= 18
            && dev_letter_count(&flush(rem_slp)) + line_suffix_letters >= 14
    };

    let mut i = 0usize;
    while i < n {
        let ch = b[i] as char;
        let acc = accents.get(&i).map(String::as_str).unwrap_or("");
        let cl_act = clause_preds
            .and_then(|cp| cp.get(i))
            .copied()
            .unwrap_or(0) as usize;

        if cl_act == 2
            && matches!(ch, 's' | 'S' | 'z' | 'r')
            && (2..n.saturating_sub(1)).contains(&i)
            && sep_preds[i] == 3
        {
            let left_dev = flush(&format!("{}H{acc}", cur_slp.concat()));
            if can_newline_at(cur_line_letters, &left_dev, &slp_tok[i + 1..]) {
                pieces_out.push(left_dev);
                pieces_out.push("  \n".to_string());
                cur_line_letters = 0;
                cur_slp.clear();
                i += 1;
                continue;
            }
        }
        if let Some((lv, rv)) = clause_split_pair(cl_act, ch) {
            if can_apply_clause_vowel_split(slp_tok, i, lv, rv, &sep_preds, lex) {
                let left_dev = flush(&format!("{}{lv}{acc}", cur_slp.concat()));
                if can_newline_at(cur_line_letters, &left_dev, &format!("{rv}{}", &slp_tok[i + 1..])) {
                    pieces_out.push(left_dev);
                    pieces_out.push("  \n".to_string());
                    cur_line_letters = 0;
                    cur_slp = vec![rv.to_string()];
                    i += 1;
                    continue;
                }
            }
        }

        cur_slp.push(format!("{ch}{acc}"));
        let sep_cls = sep_preds.get(i).copied().unwrap_or(0);
        if i + 1 < n && sep_cls != 0 {
            let flushed = flush(&cur_slp.concat());
            pieces_out.push(flushed.clone());
            let last_word = flushed.split_whitespace().last().unwrap_or("");
            if cl_act == 1
                && sep_cls == 3
                && !matches!(ch, 'c' | 'j' | 'w' | 'q' | 'g' | 'd')
                && cur_slp.len() >= 4
                && (n - i - 1) >= 5
                && dev_letter_count(last_word) >= 2
                && can_newline_at(cur_line_letters, &flushed, &slp_tok[i + 1..])
            {
                pieces_out.push("  \n".to_string());
                cur_line_letters = 0;
            } else if sep_cls == 4 {
                pieces_out.push(" ".to_string());
                cur_line_letters += dev_letter_count(&flushed);
                cur_slp = vec!["Z".to_string()];
                i += 1;
                continue;
            } else {
                let sep_str = match sep_cls {
                    1 => "-",
                    2 => "–",
                    _ => " ",
                };
                pieces_out.push(sep_str.to_string());
                cur_line_letters += dev_letter_count(&flushed);
            }
            cur_slp.clear();
        } else if i + 1 == n && cl_act == 1 {
            let fl = flush(&cur_slp.concat());
            if cur_line_letters + dev_letter_count(&fl) >= 18 && line_suffix_letters >= 14 {
                pieces_out.push(fl);
                pieces_out.push("  \n".to_string());
                cur_line_letters = 0;
                cur_slp.clear();
            }
        }
        i += 1;
    }

    if !cur_slp.is_empty() {
        pieces_out.push(flush(&cur_slp.concat()));
    }
    let mut cand = pieces_out.concat();
    if scheme.eq_ignore_ascii_case("DEVANAGARI") {
        let orig_chars: HashSet<char> = orig_tok.chars().collect();
        let added_avagraha = cand.chars().any(|c| c == 'ऽ' && !orig_chars.contains(&c));
        if !cand.contains('\n') && !added_avagraha {
            cand = rejoin_merger_violations(orig_tok, &cand);
            if canonical_sandhi_skeleton(&cand) != canonical_sandhi_skeleton(orig_tok) {
                return orig_tok.to_string();
            }
        } else if cand.contains('\n') {
            cand = cand
                .split('\n')
                .map(|ln| rejoin_merger_violations(orig_tok, ln))
                .collect::<Vec<_>>()
                .join("\n");
        }
    }
    if scheme.eq_ignore_ascii_case("IAST") {
        cand = restore_iast_casing(orig_tok, &cand);
    }
    let _ = slp_slice;
    cand
}

fn restore_iast_casing(orig_tok: &str, cand: &str) -> String {
    let alpha_chars: Vec<char> = orig_tok.chars().filter(|c| c.is_alphabetic()).collect();
    if alpha_chars.is_empty() || !alpha_chars.iter().any(|c| c.is_uppercase()) {
        return cand.to_string();
    }
    if alpha_chars.iter().all(|c| c.is_uppercase()) {
        return cand.to_uppercase();
    }
    let orig_chars: Vec<char> = orig_tok.chars().collect();
    let cand_chars: Vec<char> = cand.chars().collect();
    let mut out = String::with_capacity(cand.len());
    let mut oi = 0usize;
    let mut ci = 0usize;
    while ci < cand_chars.len() {
        let cc = cand_chars[ci];
        if matches!(cc, '-' | '–' | ' ' | '\'') && orig_chars.get(oi).copied() != Some(cc) {
            out.push(cc);
            ci += 1;
            continue;
        }
        while oi < orig_chars.len()
            && matches!(orig_chars[oi], '-' | '–' | ' ' | '\'')
            && !matches!(cc, '-' | '–' | ' ' | '\'')
        {
            oi += 1;
        }
        if let Some(&oc) = orig_chars.get(oi) {
            if oc.is_uppercase() && oc.to_lowercase().eq(cc.to_lowercase()) {
                for uc in cc.to_uppercase() {
                    out.push(uc);
                }
                oi += 1;
                ci += 1;
                continue;
            }
            if oc.to_lowercase().eq(cc.to_lowercase()) {
                out.push(cc);
                oi += 1;
                ci += 1;
                continue;
            }
        }
        if ci == 0 && orig_chars.first().is_some_and(|c| c.is_uppercase()) {
            for uc in cc.to_uppercase() {
                out.push(uc);
            }
        } else {
            out.push(cc);
        }
        ci += 1;
        if oi < orig_chars.len() {
            oi += 1;
        }
    }
    out
}

fn blockquote_line_prefix(para: &str) -> Option<String> {
    let first = para.lines().find(|l| !l.trim().is_empty())?;
    if !first.trim_start().starts_with('>') {
        return None;
    }
    if !para
        .lines()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with('>'))
    {
        return None;
    }
    let bytes = first.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
        i += 1;
    }
    while i < bytes.len() && bytes[i] == b'>' {
        i += 1;
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
            i += 1;
        }
    }
    Some(first[..i].to_string())
}

fn anno_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)\+\+\+\(.*?\)\+\+\+").unwrap())
}
fn md_protect_inline_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?m)^[ \t]*(?:#{1,6}\s+[^\n]*|\|[^\n]*|(?:-{3,}|\*{3,})[ \t]*|Source:[^\n]*)$|\[\[\?\?\]\]|\[\^[^\]\s]+\]:?|\[[^\]]*\]\([^)\n]*\)|<[^>]+>|<<(?:MULAM|JSINC|FM|CODE|TAG)_\d{4}>>",
        )
        .unwrap()
    })
}
fn correction_old_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[[^|\]]+\|").unwrap())
}
fn dev_span_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u0900-\u0963\u0966-\u097f\u1cd0-\u1cff\-–—]+").unwrap())
}
fn iast_diacritic_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[āīūṛṝḷḹṅñṭḍṇśṣṃḥĀĪŪṚṜḶḸṄÑṬḌṆŚṢṂḤ]").unwrap())
}
fn iast_word_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[A-Za-zāīūṛṝḷḹṅñṭḍṇśṣṃḥĀĪŪṚṜḶḸṄÑṬḌṆŚṢṂḤ'’\-–]+").unwrap())
}

pub fn apply_slp1_predictions_to_paragraph<F>(
    para: &str,
    predict_fn: &mut F,
    clause_newlines: bool,
    lex: &dyn HyphenLexicon,
) -> String
where
    F: FnMut(&str) -> Result<(Vec<Vec<f64>>, Vec<i64>), String>,
{
    let mut masks: Vec<(String, String)> = Vec::new();
    let mut mask_with = |input: &str, re: &Regex| -> String {
        re.replace_all(input, |caps: &regex::Captures| {
            let k = format!("§§ANNO{}§§", masks.len());
            masks.push((k.clone(), caps[0].to_string()));
            k
        })
        .into_owned()
    };

    let mut work = mask_with(para, anno_re());
    work = mask_with(&work, md_protect_inline_re());
    work = mask_with(&work, correction_old_re());

    struct Span<'a> {
        start: usize,
        end: usize,
        tok: &'a str,
        scheme: &'static str,
        already: bool,
    }
    let mut spans: Vec<Span> = Vec::new();
    for m in dev_span_re().find_iter(&work) {
        let tok = m.as_str();
        if tok.chars().any(|c| ('\u{0905}'..='\u{0939}').contains(&c)) {
            spans.push(Span {
                start: m.start(),
                end: m.end(),
                tok,
                scheme: "DEVANAGARI",
                already: tok.contains(['-', '–', '—']),
            });
        }
    }
    if spans.is_empty() && iast_diacritic_re().is_match(&work) {
        for m in iast_word_re().find_iter(&work) {
            let tok = m.as_str();
            if iast_diacritic_re().is_match(tok) {
                spans.push(Span {
                    start: m.start(),
                    end: m.end(),
                    tok,
                    scheme: "IAST",
                    already: tok.contains(['-', '–']),
                });
            }
        }
    }
    if spans.is_empty() {
        return para.to_string();
    }

    let mut slp_parts: Vec<String> = Vec::new();
    struct TokMeta {
        s_idx: usize,
        e_idx: usize,
        slp_clean: String,
        acc_map: HashMap<usize, String>,
        scheme: &'static str,
        already: bool,
    }
    let mut tok_meta = Vec::new();
    let mut cursor_slp = 0usize;
    for (idx, sp) in spans.iter().enumerate() {
        if idx > 0 {
            slp_parts.push(" ".to_string());
            cursor_slp += 1;
        }
        let (slp_clean, acc_map) = strip_accents_tracking(&to_codec_slp1(sp.tok, sp.scheme));
        let len_c = slp_clean.chars().count();
        slp_parts.push(slp_clean.clone());
        tok_meta.push(TokMeta {
            s_idx: cursor_slp,
            e_idx: cursor_slp + len_c,
            slp_clean,
            acc_map,
            scheme: sp.scheme,
            already: sp.already,
        });
        cursor_slp += len_c;
    }

    let Ok((sep_out, clause_all)) = predict_fn(&slp_parts.concat()) else {
        return para.to_string();
    };

    let effective_clause_newlines =
        clause_newlines && spans.iter().any(|s| s.scheme == "DEVANAGARI");
    let bq_prefix = if effective_clause_newlines {
        blockquote_line_prefix(para)
    } else {
        None
    };
    let nl_break = match &bq_prefix {
        Some(p) => format!("  \n{p}"),
        None => "  \n".to_string(),
    };

    let mut out_buf: Vec<String> = Vec::new();
    let mut last_end = 0usize;
    let danda_space_re = Regex::new(r"([।॥]+)[ \t]+").unwrap();
    let stop_re = Regex::new(r"[।॥\n]").unwrap();
    let open_punct_re = Regex::new(r#"[\(\[\{“‘"']\s*$"#).unwrap();

    for (i_sp, sp) in spans.iter().enumerate() {
        let mut gap = work[last_end..sp.start].to_string();
        let tail_from_tok = match stop_re.find(&work[sp.start..]) {
            Some(m) => &work[sp.start..sp.start + m.start()],
            None => &work[sp.start..],
        };
        let cur_joined = out_buf.concat();
        let cur_line = cur_joined.rsplit('\n').next().unwrap_or("");
        if i_sp > 0 && effective_clause_newlines && !gap.contains('\n') {
            let prev_end = tok_meta[i_sp - 1].e_idx.saturating_sub(1);
            if gap.contains('।') || gap.contains('॥') {
                gap = danda_space_re
                    .replace_all(&gap, format!("$1{nl_break}").as_str())
                    .into_owned();
            } else if prev_end < clause_all.len()
                && clause_all[prev_end] == 1
                && gap.contains([' ', '\t'])
                && !gap.trim_start().starts_with([']', ')', '-', '–', '—'])
                && !gap.trim_end().ends_with(['-', '–', '—'])
                && !open_punct_re.is_match(&gap)
            {
                let left_l = dev_letter_count(cur_line);
                let right_l = dev_letter_count(tail_from_tok);
                let last_word = cur_line.split_whitespace().last().unwrap_or("");
                if left_l >= 18
                    && right_l >= 14
                    && tok_meta[i_sp - 1].slp_clean.len() >= 4
                    && dev_letter_count(last_word) >= 2
                {
                    gap = format!("{}{nl_break}", gap.trim_end_matches([' ', '\t']));
                }
            }
        }
        out_buf.push(gap);
        let cur_joined2 = out_buf.concat();
        let line_pref = dev_letter_count(cur_joined2.rsplit('\n').next().unwrap_or(""));
        let after_span = match stop_re.find(&work[sp.end..]) {
            Some(m) => &work[sp.end..sp.end + m.start()],
            None => &work[sp.end..],
        };
        let line_suff = dev_letter_count(after_span);

        let meta = &tok_meta[i_sp];
        if meta.already || meta.slp_clean.len() < 3 || !meta.slp_clean.is_ascii() {
            out_buf.push(sp.tok.to_string());
        } else {
            let t_probs = &sep_out[meta.s_idx..meta.e_idx];
            let mut t_cl_vec: Vec<i64> = if effective_clause_newlines {
                clause_all[meta.s_idx..meta.e_idx].to_vec()
            } else {
                Vec::new()
            };
            if let Some(last) = t_cl_vec.last_mut() {
                *last = 0;
            }
            let t_cl_opt = if effective_clause_newlines {
                Some(t_cl_vec.as_slice())
            } else {
                None
            };
            let mut tok_out = reconstruct_token_from_slp1(
                sp.tok,
                &meta.slp_clean,
                &meta.acc_map,
                &[],
                Some(t_probs),
                t_cl_opt,
                meta.scheme,
                true,
                line_pref,
                line_suff,
                lex,
            );
            if bq_prefix.is_some() && tok_out.contains("  \n") {
                tok_out = tok_out.replace("  \n", &nl_break);
            }
            out_buf.push(tok_out);
        }
        last_end = sp.end;
    }
    out_buf.push(work[last_end..].to_string());
    let mut res = out_buf.concat();
    for (k, v) in masks.into_iter().rev() {
        res = res.replace(&k, &v);
    }
    res
}

pub fn apply_slp1_predictions_to_text<F>(
    text: &str,
    mut predict_fn: F,
    clause_newlines: bool,
) -> String
where
    F: FnMut(&str) -> Result<(Vec<Vec<f64>>, Vec<i64>), String>,
{
    if text.is_empty() {
        return String::new();
    }
    let lex = MarisaLexicon::global();
    let (masked, masks) = mask_protected_blocks(text, true, true);
    let sep_re = if clause_newlines {
        Regex::new(r"\n\s*\n+").unwrap()
    } else {
        Regex::new(r"\n").unwrap()
    };
    let mut out = String::new();
    let mut last = 0usize;
    for m in sep_re.find_iter(&masked) {
        let p = &masked[last..m.start()];
        if !p.trim().is_empty() {
            out.push_str(&apply_slp1_predictions_to_paragraph(p, &mut predict_fn, clause_newlines, lex));
        } else {
            out.push_str(p);
        }
        out.push_str(m.as_str());
        last = m.end();
    }
    let tail = &masked[last..];
    if !tail.trim().is_empty() {
        out.push_str(&apply_slp1_predictions_to_paragraph(tail, &mut predict_fn, clause_newlines, lex));
    } else {
        out.push_str(tail);
    }
    restore_protected_blocks(&out, &masks)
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
    #[test]
    fn test_non_ascii_slp1_no_panic() {
        let lex = MarisaLexicon::global();
        let bad = "SOra\u{0946}ssaMmantritajagadDitAm";
        let cuts = refine_token_cuts_with_lexicon(bad, &[], false, None, lex);
        assert_eq!(cuts.len(), bad.chars().count());
        let out = reconstruct_token_from_slp1(
            "शौरॆस्सम्मन्त्रितजगद्धिताम्",
            bad,
            &HashMap::new(),
            &[],
            None,
            None,
            "DEVANAGARI",
            false,
            0,
            0,
            lex,
        );
        assert_eq!(out, "शौरॆस्सम्मन्त्रितजगद्धिताम्");
    }
    #[test]
    fn test_restore_iast_casing() {
        assert_eq!(restore_iast_casing("Mahābhāṣya", "mahābhāṣya"), "Mahābhāṣya");
        assert_eq!(
            restore_iast_casing("Vācaspatimiśra", "vācaspati-miśra"),
            "Vācaspati-miśra"
        );
        assert_eq!(
            restore_iast_casing("VācaspatiMiśra", "vācaspati-miśra"),
            "Vācaspati-Miśra"
        );
        assert_eq!(restore_iast_casing("ŚIVA", "śiva"), "ŚIVA");
        assert_eq!(restore_iast_casing("rāma", "rāma"), "rāma");
    }

    #[test]
    fn test_blockquote_line_prefix() {
        assert_eq!(blockquote_line_prefix("> धर्मक्षेत्रे"), Some("> ".to_string()));
        assert_eq!(blockquote_line_prefix(">> धर्मक्षेत्रे"), Some(">> ".to_string()));
        assert_eq!(blockquote_line_prefix("धर्मक्षेत्रे"), None);
        assert_eq!(blockquote_line_prefix("> धर्मक्षेत्रे\nकुरुक्षेत्रे"), None);
    }

    #[test]
    fn test_iast_footnote_preserves_case_and_no_clause_newlines() {
        use super::super::neural_slp1::is_neural_hyphenator_available;
        if !is_neural_hyphenator_available(None) {
            return;
        }
        let inp = "[^9_1]: Mahābhāṣya of Patañjali, c. 150 B.C. Kāśikāvṛtti and Yoga-Sūtra-bhāṣya-ṭīkā by Vācaspatimiśra.";
        let out = crate::sanskrit::hyphenator::hyphene(inp, true);
        assert!(!out.contains('\n'), "unexpected newline in English/IAST footnote: {out}");
        assert!(out.contains("Mahābhāṣya"), "case lost: {out}");
        assert!(out.contains("Patañjali"), "case lost: {out}");
        assert!(out.contains("Kāśikāvṛtti"), "case lost: {out}");
        assert!(out.contains("Yoga-Sūtra-bhāṣya-ṭīkā"), "altered already-hyphenated token: {out}");
        assert!(out.contains("Vācaspati-miśra"), "expected Vācaspati-miśra: {out}");
    }

    #[test]
    fn test_blockquote_clause_newlines_preserves_prefix() {
        use super::super::neural_slp1::is_neural_hyphenator_available;
        if !is_neural_hyphenator_available(None) {
            return;
        }
        let inp = "> धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः । मामकाः पाण्डवाश्चैव किमकुर्वत सञ्जय ॥";
        let out = crate::sanskrit::hyphenator::hyphene(inp, true);
        assert!(out.contains('\n'), "expected clause newline in long blockquote: {out}");
        for ln in out.lines() {
            assert!(ln.starts_with("> "), "wrapped blockquote line missing '> ': {ln:?} in {out:?}");
        }
    }

    #[test]
    fn test_repha_not_split() {
        use super::super::neural_slp1::is_neural_hyphenator_available;
        if !is_neural_hyphenator_available(None) {
            return;
        }
        let out = crate::sanskrit::hyphenator::hyphene(
            "प्रियकर्मगायति स्वपार्षद सीमातिलङ्घिस्थिरतरकरुणः",
            false,
        );
        assert!(!out.contains("कर्-म"), "split repha in {out}");
        assert!(!out.contains("पार्-ष"), "split repha in {out}");
        assert!(!out.contains("स्थिर् अतर"), "split repha+bound suffix in {out}");
        assert!(out.contains("स्थिरतर"), "expected intact स्थिरतर in {out}");
    }
}
