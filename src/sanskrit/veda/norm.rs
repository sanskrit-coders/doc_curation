//! Text normalization and VS-K <-> VS-M chapter alignment constants for Vedic deduplication
//! ported from `doc_curation_projects/veda/yajuH/vaajasaneyi/dedup/norm.py`.

use std::sync::OnceLock;

use curation_utils::file_helper::get_storage_name;
use fancy_regex::Regex as FRegex;
use regex::{Captures, Regex};

use crate::sanskrit::accent::samhita_splitter::strip_vedic_accents;

pub const VSM_RK_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/saMhitA/Rk";
pub const VSM_YAJUH_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/saMhitA/yajuH/sarva-prastutiH";
pub const VSM_SARVA_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH";
pub const VSK_SARVA_DIR: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/saMhitA/sarva-prastutiH";

pub const STATIC_URL_RK_VP: &str =
    "/vedAH_yajuH/vAjasaneyam/mAdhyandinam/saMhitA/Rk/vishvAsa-prastutiH";
pub const STATIC_URL_RK_TK: &str =
    "/vedAH_yajuH/vAjasaneyam/mAdhyandinam/saMhitA/Rk/sarvASh_TIkAH";
pub const STATIC_URL_YAJUH: &str =
    "/vedAH_yajuH/vAjasaneyam/mAdhyandinam/saMhitA/yajuH/sarva-prastutiH";

const REPHA_DOUBLING_FOLDS: &[(&str, &str)] = &[
    ("र्द्ध", "र्ध"),
    ("र्त्थ", "र्थ"),
    ("र्म्म", "र्म"),
    ("र्य्य", "र्य"),
    ("र्व्व", "र्व"),
    ("र्त्त", "र्त"),
    ("र्च्च", "र्च"),
    ("र्ज्ज", "र्ज"),
    ("र्न्न", "र्न"),
    ("र्ग्घ", "र्घ"),
    ("र्ब्भ", "र्भ"),
];

pub fn to_dev_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x0966 + (c as u32 - '0' as u32)).unwrap(),
            _ => c,
        })
        .collect()
}

pub fn to_ascii_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '०'..='९' => char::from_u32('0' as u32 + (c as u32 - 0x0966)).unwrap(),
            _ => c,
        })
        .collect()
}

fn re_trailing_ref() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| {
        FRegex::new(
            r"(?:(?<=[।॥\s\)])\(\s*[०-९\d]+\s*\)|[।॥]+\s*[०-९\d]+\s*[।॥]*|(?<=[।॥\s])[०-९\d]+\s*[।॥]*|^\s*[०-९\d]+\s*[।॥]*)$",
        )
        .unwrap()
    })
}

fn re_trailing_danda() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[।॥\s]+$").unwrap())
}

fn re_gloss_fn() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]").unwrap())
}

fn re_sug_old() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[([^|\]]*)\|[^\]]*\]\]").unwrap())
}

fn re_invis_sup() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{200c}\u{200d}\u{00b2}\u{00b3}\u{00b9}\u{2070}-\u{2079}]").unwrap())
}

fn re_extra_accents() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{1cdf}\u{0953}\u{0954}\u{a8e0}-\u{a8f1}]").unwrap())
}

pub fn strip_trailing_refs(text: &str) -> String {
    let mut out = text.trim().to_string();
    loop {
        let prev = out.clone();
        out = re_trailing_ref()
            .replace(&out, "")
            .trim_end()
            .to_string();
        out = re_trailing_danda().replace(&out, "").into_owned();
        if out == prev {
            break;
        }
    }
    out
}

fn vowel_join_char(v: &str) -> &'static str {
    match v {
        "अ" => "",
        "आ" => "ा",
        "इ" => "ि",
        "ई" => "ी",
        "उ" => "ु",
        "ऊ" => "ू",
        "ऋ" => "ृ",
        "ॠ" => "ॄ",
        "ऌ" => "ॢ",
        "ए" => "े",
        "ऐ" => "ै",
        "ओ" => "ो",
        "औ" => "ौ",
        _ => "",
    }
}

pub fn normalize_phonetic(text: &str, include_accents: bool, fold_orthography: bool) -> String {
    let mut cleaned = re_gloss_fn().replace_all(text, "").into_owned();
    cleaned = re_sug_old().replace_all(&cleaned, "$1").into_owned();
    cleaned = re_invis_sup().replace_all(&cleaned, "").into_owned();
    cleaned = strip_trailing_refs(&cleaned);

    if fold_orthography {
        cleaned = Regex::new(r"ृ([᳓᳙\u{0951}\u{0952}]*)\u{0304}")
            .unwrap()
            .replace_all(&cleaned, "ॄ$1")
            .into_owned();
        cleaned = Regex::new(r"र्?्?\u{0140}\u{0325}")
            .unwrap()
            .replace_all(&cleaned, "्लृ")
            .into_owned();
        cleaned = cleaned.replace('\u{a8f3}', "ं");
        cleaned = Regex::new(r"([वयल])्[ँं]")
            .unwrap()
            .replace_all(&cleaned, "ं")
            .into_owned();
        cleaned = cleaned.replace('ँ', "ं").replace('ᳵ', "ः").replace('ᳶ', "ः");
        cleaned = FRegex::new(r"ङ्(?=[क-घ])|ञ्(?=[च-झ])|ण्(?=[ट-ढ])")
            .unwrap()
            .replace_all(&cleaned, "ं")
            .into_owned();
        cleaned = FRegex::new(r"म्(?=\s+[क-ह])")
            .unwrap()
            .replace_all(&cleaned, "ं")
            .into_owned();
        cleaned = FRegex::new(r"([सर])्(?=[᳓᳙\u{0951}\u{0952}]*\s*(?:[।॥]|$))")
            .unwrap()
            .replace_all(&cleaned, "ः")
            .into_owned();
        cleaned = FRegex::new(r"([सशष])्(?=[᳓᳙\u{0951}\u{0952}]*\s*[सशष])")
            .unwrap()
            .replace_all(&cleaned, "ः")
            .into_owned();
    }
    if !include_accents {
        cleaned = strip_vedic_accents(&cleaned);
    }
    cleaned = Regex::new(r"[\*\.,!\?\|\-—–\s\(\)।॥]+")
        .unwrap()
        .replace_all(&cleaned, "")
        .into_owned();
    cleaned = FRegex::new(r"([ेो]़?[᳓᳙\u{0951}\u{0952}]?)ऽ(?![अआइईउऊऋॠऌएऐओऔ])")
        .unwrap()
        .replace_all(&cleaned, "${1}अ")
        .into_owned();
    cleaned = cleaned.replace('ऽ', "");
    cleaned = Regex::new(r"्([अआइईउऊऋॠऌएऐओऔ])")
        .unwrap()
        .replace_all(&cleaned, |c: &Captures| vowel_join_char(&c[1]).to_string())
        .into_owned();
    if fold_orthography {
        for (src, dst) in REPHA_DOUBLING_FOLDS {
            cleaned = cleaned.replace(src, dst);
        }
        cleaned = cleaned.replace("च्छ", "छ");
    }
    if include_accents {
        cleaned = Regex::new(r"[᳓\u{0951}]")
            .unwrap()
            .replace_all(&cleaned, "U")
            .into_owned();
        cleaned = Regex::new(r"[᳙\u{0952}]")
            .unwrap()
            .replace_all(&cleaned, "S")
            .into_owned();
        if fold_orthography {
            cleaned = Regex::new(r"([US])([ंः])")
                .unwrap()
                .replace_all(&cleaned, "$2$1")
                .into_owned();
        }
    }
    cleaned
}

pub fn is_no_patha_bheda(vp_a: &str, vp_b: &str) -> bool {
    normalize_phonetic(vp_a, true, true) == normalize_phonetic(vp_b, true, true)
}

pub fn chapter_distance(vsk_ch: usize, vsm_ch: usize) -> usize {
    let targets: &[usize] = match vsk_ch {
        1 => &[1],
        2 => &[2],
        3 => &[3],
        4 => &[4],
        5 => &[5],
        6 => &[6],
        7 => &[7],
        8 => &[8],
        9 => &[8, 9],
        10 => &[9],
        11 => &[10],
        12 => &[11],
        13 => &[12],
        14 => &[13],
        15 => &[14],
        16 => &[15],
        17 => &[16],
        18 => &[17],
        19 => &[17, 18],
        20 => &[18, 19],
        21 => &[19],
        22 => &[20],
        23 => &[21],
        24 => &[22],
        25 => &[23],
        26 => &[24],
        27 => &[25],
        28 => &[26],
        29 => &[27],
        30 => &[28],
        31 => &[29],
        32 => &[33, 32],
        33 => &[34, 33],
        34 => &[30, 31],
        35 => &[31, 32, 35],
        36 => &[36],
        37 => &[37],
        38 => &[38],
        39 => &[39],
        40 => &[40],
        other => return other.abs_diff(vsm_ch),
    };
    targets.iter().map(|t| t.abs_diff(vsm_ch)).min().unwrap_or(0)
}

pub fn short_opening_words(vp: &str, max_words: usize, max_chars: usize) -> String {
    let mut cleaned = re_gloss_fn().replace_all(vp, "").into_owned();
    cleaned = re_sug_old().replace_all(&cleaned, "$1").into_owned();
    cleaned = strip_vedic_accents(&cleaned);
    cleaned = re_extra_accents().replace_all(&cleaned, "").into_owned();
    cleaned = Regex::new(r"[*_~]+").unwrap().replace_all(&cleaned, "").into_owned();
    cleaned = Regex::new(r#"[०-९0-9।॥\.,!\?\|\-—–\(\)\[\]"'\\“”‘’]+"#)
        .unwrap()
        .replace_all(&cleaned, " ")
        .into_owned();
    let mut out: Vec<&str> = Vec::new();
    let mut total = 0usize;
    for w in cleaned
        .split_whitespace()
        .filter(|x| x.chars().any(|c| ('\u{0900}'..='\u{097f}').contains(&c)))
        .take(max_words)
    {
        let wlen = w.chars().count();
        if !out.is_empty() && total + wlen + 1 > max_chars {
            break;
        }
        out.push(w);
        total += wlen + if out.len() > 1 { 1 } else { 0 };
    }
    if out.is_empty() {
        "मन्त्रः".to_string()
    } else {
        out.join(" ")
    }
}

pub fn format_static_title_and_stem(
    vp: &str,
    num_prefix: &str,
    max_words: usize,
    max_chars: usize,
    max_slug_len: usize,
) -> (String, String) {
    let opening = short_opening_words(vp, max_words, max_chars);
    let stem = get_storage_name(&opening, Some("devanagari"), Some(max_slug_len), "auto", false)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "mantraH".to_string());
    let title = if num_prefix.is_empty() {
        opening
    } else {
        format!("{} {opening}", to_dev_digits(num_prefix))
    };
    (title, stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phonetic_normalization_folds_sandhi_and_keeps_accents() {
        let a = "आ᳓ त्वाऽहार्षम् अन्त᳓र् **अभूः** ॥१॥";
        let b = "आ᳓ त्वा ऽहार्षम्, अन्त᳓र् अभूः ।";
        assert!(is_no_patha_bheda(a, b));
        let (title, stem) = format_static_title_and_stem(a, "01", 3, 36, 40);
        assert!(title.starts_with("०१ "));
        assert!(!stem.is_empty());
    }
}
