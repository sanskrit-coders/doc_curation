//! Pure Rust parser, transliterator, prose aligner, and Markdown updater for TITUS texts
//! (specifically Atharvaveda Śaunaka `avsNNN.htm` from `titus.uni-frankfurt.de`).
//! HTTP fetching and Selenium browser automation remain in Python (`titus.py`).

use regex::Regex;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const DEFAULT_SHAUNAKA_SUMMARY: &str =
    "मूलम् - शौनकम् (Roth & Whitney; Orlandi, Petr & Vavroušek)";

const CONSONANTS: &[(&str, &str)] = &[
    ("k͟ʰ", "ख़"),
    ("ṛʰ", "ढ़"),
    ("kʰ", "ख"),
    ("gʰ", "घ"),
    ("cʰ", "छ"),
    ("jʰ", "झ"),
    ("ṭʰ", "ठ"),
    ("ḍʰ", "ढ"),
    ("tʰ", "थ"),
    ("dʰ", "ध"),
    ("pʰ", "फ"),
    ("bʰ", "भ"),
    ("k", "क"),
    ("g", "ग"),
    ("ṅ", "ङ"),
    ("c", "च"),
    ("j", "ज"),
    ("ñ", "ञ"),
    ("ṭ", "ट"),
    ("ḍ", "ड"),
    ("ṇ", "ण"),
    ("t", "त"),
    ("d", "द"),
    ("n", "न"),
    ("p", "प"),
    ("b", "ब"),
    ("m", "म"),
    ("y", "य"),
    ("r", "र"),
    ("l", "ल"),
    ("v", "व"),
    ("ś", "श"),
    ("ṣ", "ष"),
    ("s", "स"),
    ("h", "ह"),
    ("ḷ", "ळ"),
    ("q", "क़"),
    ("ġ", "ग़"),
    ("z", "ज़"),
    ("ṛ", "ड़"),
    ("f", "फ़"),
    ("ẏ", "य़"),
    ("ṟ", "ऱ"),
    ("ḻ", "ऴ"),
];

/// `(titus_token, independent_devanagari, matra_devanagari, optional_accent_mark)`
const VOWELS: &[(&str, &str, &str, &str)] = &[
    // Long vocalic r with acute/grave in all combining orders
    ("ŕ̥̄", "ॠ", "ॄ", "\u{1CD3}"),
    ("ŕ̥̄", "ॠ", "ॄ", "\u{1CD3}"),
    ("ŕ̥̄", "ॠ", "ॄ", "\u{1CD3}"),
    ("r̥̄́", "ॠ", "ॄ", "\u{1CD3}"),
    ("r̥̄́", "ॠ", "ॄ", "\u{1CD3}"),
    ("r̥̄́", "ॠ", "ॄ", "\u{1CD3}"),
    ("ŕ̥̄", "ॠ", "ॄ", "\u{1CD3}"),
    ("ŕ̥̄", "ॠ", "ॄ", "\u{1CD3}"),
    ("r̥̀̄", "ॠ", "ॄ", "\u{1CD9}"),
    ("r̥̄̀", "ॠ", "ॄ", "\u{1CD9}"),
    ("r̥̄̀", "ॠ", "ॄ", "\u{1CD9}"),
    ("r̥̄̀", "ॠ", "ॄ", "\u{1CD9}"),
    ("r̥̀̄", "ॠ", "ॄ", "\u{1CD9}"),
    ("r̥̀̄", "ॠ", "ॄ", "\u{1CD9}"),
    // Short vocalic r with acute/grave
    ("ŕ̥", "ऋ", "ृ", "\u{1CD3}"),
    ("ŕ̥", "ऋ", "ृ", "\u{1CD3}"),
    ("ŕ̥", "ऋ", "ृ", "\u{1CD3}"),
    ("r̥̀", "ऋ", "ृ", "\u{1CD9}"),
    ("r̥̀", "ऋ", "ृ", "\u{1CD9}"),
    // Plain long/short vocalic r & l
    ("r̥̄", "ॠ", "ॄ", ""),
    ("r̥̄", "ॠ", "ॄ", ""),
    ("l̥̄", "ॡ", "ॣ", ""),
    ("r̥", "ऋ", "ृ", ""),
    ("l̥", "ऌ", "ॢ", ""),
    // Diphthongs (check before single vowels)
    ("aí", "ऐ", "ै", "\u{1CD3}"),
    ("ái", "ऐ", "ै", "\u{1CD3}"),
    ("aí", "ऐ", "ै", "\u{1CD3}"),
    ("aì", "ऐ", "ै", "\u{1CD9}"),
    ("aì", "ऐ", "ै", "\u{1CD9}"),
    ("aú", "औ", "ौ", "\u{1CD3}"),
    ("áu", "औ", "ौ", "\u{1CD3}"),
    ("aú", "औ", "ौ", "\u{1CD3}"),
    ("aù", "औ", "ौ", "\u{1CD9}"),
    ("aù", "औ", "ौ", "\u{1CD9}"),
    ("ai", "ऐ", "ै", ""),
    ("au", "औ", "ौ", ""),
    // Simple accented vowels
    ("ā́", "आ", "ा", "\u{1CD3}"),
    ("ā̀", "आ", "ा", "\u{1CD9}"),
    ("ī́", "ई", "ी", "\u{1CD3}"),
    ("ī̀", "ई", "ी", "\u{1CD9}"),
    ("ū́", "ऊ", "ू", "\u{1CD3}"),
    ("ū̀", "ऊ", "ू", "\u{1CD9}"),
    ("á", "अ", "", "\u{1CD3}"),
    ("á", "अ", "", "\u{1CD3}"),
    ("à", "अ", "", "\u{1CD9}"),
    ("à", "अ", "", "\u{1CD9}"),
    ("í", "इ", "ि", "\u{1CD3}"),
    ("í", "इ", "ि", "\u{1CD3}"),
    ("ì", "इ", "ि", "\u{1CD9}"),
    ("ì", "इ", "ि", "\u{1CD9}"),
    ("ú", "उ", "ु", "\u{1CD3}"),
    ("ú", "उ", "ु", "\u{1CD3}"),
    ("ù", "उ", "ु", "\u{1CD9}"),
    ("ù", "उ", "ु", "\u{1CD9}"),
    ("é", "ए", "े", "\u{1CD3}"),
    ("é", "ए", "े", "\u{1CD3}"),
    ("è", "ए", "े", "\u{1CD9}"),
    ("è", "ए", "े", "\u{1CD9}"),
    ("ó", "ओ", "ो", "\u{1CD3}"),
    ("ó", "ओ", "ो", "\u{1CD3}"),
    ("ò", "ओ", "ो", "\u{1CD9}"),
    ("ò", "ओ", "ो", "\u{1CD9}"),
    // Plain vowels
    ("ā", "आ", "ा", ""),
    ("ī", "ई", "ी", ""),
    ("ū", "ऊ", "ू", ""),
    ("ĕ", "ऎ", "ॆ", ""),
    ("ŏ", "ऒ", "ॊ", ""),
    ("æ", "ऍ", "ॅ", ""),
    ("ô", "ऑ", "ॉ", ""),
    ("a", "अ", "", ""),
    ("i", "इ", "ि", ""),
    ("u", "उ", "ु", ""),
    ("e", "ए", "े", ""),
    ("o", "ओ", "ो", ""),
];

const OTHER_TOKENS: &[(&str, &str)] = &[
    ("oṃ", "ॐ"),
    ("ŏṃ", "ॐ"),
    ("m̐", "ँ"),
    ("ṁ", "ँ"),
    ("ṃ", "ं"),
    ("ḥ", "ः"),
    ("//", "॥"),
    ("..", "॥"),
    ("/", "।"),
    (".", "।"),
    ("'", "ऽ"),
    ("0", "०"),
    ("1", "१"),
    ("2", "२"),
    ("3", "३"),
    ("4", "४"),
    ("5", "५"),
    ("6", "६"),
    ("7", "७"),
    ("8", "८"),
    ("9", "९"),
    ("\u{032D}", "॑"),
    ("\u{0331}", "॒"),
    ("\u{0300}", "᳙"),
    ("\u{0301}", "᳓"),
    ("¹", "꣡"),
    ("²", "꣢"),
    ("³", "꣣"),
    ("⁴", "꣤"),
    ("⁵", "꣥"),
    ("⁶", "꣦"),
    ("⁷", "꣧"),
    ("⁸", "꣨"),
    ("⁹", "꣩"),
];

fn match_ci<'a>(slice: &str, pat: &str) -> Option<usize> {
    if slice.starts_with(pat) {
        return Some(pat.len());
    }
    let mut s_chars = slice.chars();
    let mut byte_len = 0usize;
    for pc in pat.chars() {
        let sc = s_chars.next()?;
        if sc != pc && sc.to_lowercase().to_string() != pc.to_string() {
            return None;
        }
        byte_len += sc.len_utf8();
    }
    Some(byte_len)
}

fn match_vowel(slice: &str) -> Option<(usize, &'static str, &'static str, &'static str)> {
    for &(pat, indep, matra, acc) in VOWELS {
        if let Some(len) = match_ci(slice, pat) {
            return Some((len, indep, matra, acc));
        }
    }
    None
}

fn match_consonant(slice: &str) -> Option<(usize, &'static str)> {
    for &(pat, dev) in CONSONANTS {
        if let Some(len) = match_ci(slice, pat) {
            return Some((len, dev));
        }
    }
    None
}

fn is_yogavaaha_token(slice: &str) -> Option<(usize, &'static str)> {
    for (pat, dev) in [("m̐", "ँ"), ("ṁ", "ँ"), ("ṃ", "ं"), ("ḥ", "ः")] {
        if slice.starts_with(pat) {
            return Some((pat.len(), dev));
        }
    }
    None
}

/// Transliterate a TITUS Roman string to Devanagari with US accent notation (`᳓`/`᳙`),
/// keeping `[vowel][yogavaha][accent]` ordering consistent with `indic_transliteration`.
fn transliterate_titus_to_devanagari(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    let mut i = 0usize;
    let mut pending_acc: Option<&'static str> = None;

    while i < input.len() {
        let rest = &input[i..];

        // Check Om shortcut before vowel/consonant matching
        if rest.starts_with("oṃ") || rest.starts_with("ŏṃ") || match_ci(rest, "oṃ").is_some() {
            if let Some(len) = match_ci(rest, "oṃ").or_else(|| match_ci(rest, "ŏṃ")) {
                if let Some(a) = pending_acc.take() {
                    out.push_str(a);
                }
                out.push_str("ॐ");
                i += len;
                continue;
            }
        }

        // Flush pending accent after yogavaha (or before anything else)
        if let Some((ylen, ydev)) = is_yogavaaha_token(rest) {
            out.push_str(ydev);
            if let Some(a) = pending_acc.take() {
                out.push_str(a);
            }
            i += ylen;
            continue;
        }
        if let Some(a) = pending_acc.take() {
            out.push_str(a);
        }

        let v_match = match_vowel(rest);
        let c_match = match_consonant(rest);
        let use_vowel = match (v_match, c_match) {
            (Some((vl, _, _, _)), Some((cl, _))) => vl >= cl,
            (Some(_), None) => true,
            _ => false,
        };

        if use_vowel {
            let (vlen, indep, _matra, vacc) = v_match.unwrap();
            out.push_str(indep);
            if !vacc.is_empty() {
                pending_acc = Some(vacc);
            }
            i += vlen;
            continue;
        }

        if let Some((clen, cdev)) = c_match {
            out.push_str(cdev);
            i += clen;
            if let Some((vlen, _indep, matra, vacc)) = match_vowel(&input[i..]) {
                out.push_str(matra);
                if !vacc.is_empty() {
                    pending_acc = Some(vacc);
                }
                i += vlen;
            } else {
                out.push('्');
            }
            continue;
        }

        let mut matched_other = false;
        for &(pat, dev) in OTHER_TOKENS {
            if rest.starts_with(pat) {
                out.push_str(dev);
                i += pat.len();
                matched_other = true;
                break;
            }
        }
        if matched_other {
            continue;
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    if let Some(a) = pending_acc.take() {
        out.push_str(a);
    }
    out
}

fn span_open_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<span\b([^>]*)>").unwrap())
}

fn span_end_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)</?span\b").unwrap())
}

fn id_attr_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)\bid\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).unwrap())
}

fn av_anchor_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)NAME\s*=\s*"?AV_(?:ShS|ŚS)_(\d+)_(\d+)"#).unwrap())
}

fn tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<[^>]*>").unwrap())
}

fn bracket_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\d+\]|\{\d+\}").unwrap())
}

fn ws_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

fn trailing_danda_num_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"॥[०-९]+॥?").unwrap())
}

fn double_danda_split_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(//\d+(?://)?)").unwrap())
}

fn skel_strip_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"[᳓᳙॒॑᳡१३\s।॥०-९0-9\[\]\{\}(),.;:'ʼ\u{00A0}\-–—ऽ]+").unwrap()
    })
}

fn nasal_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[ङञणनमं]").unwrap())
}

fn shaunaka_details_re() -> &'static fancy_regex::Regex {
    static RE: OnceLock<fancy_regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        fancy_regex::Regex::new(
            r"(?s)<details><summary>मूलम् - शौनकम्(?: \(Roth & Whitney; Orlandi, Petr & Vavroušek\))?</summary>\s*\n(.*?)\n</details>",
        )
        .unwrap()
    })
}

fn js_include_url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"url="([^"]+)""#).unwrap())
}

fn html_unescape(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace('\u{00A0}', " ")
}

fn strip_html_tags(s: &str) -> String {
    html_unescape(&tag_re().replace_all(s, ""))
}

/// Convert a TITUS Roman line into Devanagari with US accent notation (`᳓` / `᳙`).
pub fn titus_to_devanagari(raw: &str) -> String {
    let sp_norm = raw.replace('\u{00A0}', " ");
    let cleaned = bracket_re().replace_all(&sp_norm, "");
    let normalized = ws_re().replace_all(cleaned.trim(), " ");
    let dev = transliterate_titus_to_devanagari(&normalized);
    trailing_danda_num_re()
        .replace_all(&dev, "॥")
        .trim()
        .to_string()
}

/// Parse a TITUS Atharvaveda Śaunaka hymn HTML page (`avsNNN.htm`).
/// Returns `(book, hymn, verses_by_h5)` where each verse is a `Vec<String>` of raw TITUS lines.
pub fn parse_titus_av_hymn_html(html: &str) -> Option<(u32, u32, Vec<Vec<String>>)> {
    let mut book: Option<u32> = None;
    let mut hymn: Option<u32> = None;
    let mut verses: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut skip_h6 = false;

    for cap in span_open_re().captures_iter(html) {
        let full = cap.get(0).unwrap();
        let attrs = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let Some(id_cap) = id_attr_re().captures(attrs) else {
            continue;
        };
        let sid = id_cap
            .get(1)
            .or_else(|| id_cap.get(2))
            .or_else(|| id_cap.get(3))
            .map(|m| m.as_str().to_ascii_lowercase())
            .unwrap_or_default();

        let body_start = full.end();
        let body_end = span_end_re()
            .find_at(html, body_start)
            .map(|m| m.start())
            .unwrap_or(html.len());
        let body = &html[body_start..body_end];

        match sid.as_str() {
            "h4" => {
                if let Some(m) = av_anchor_re().captures(body) {
                    book = m.get(1).and_then(|x| x.as_str().parse().ok());
                    hymn = m.get(2).and_then(|x| x.as_str().parse().ok());
                }
            }
            "h5" => {
                if !cur.is_empty() {
                    verses.push(std::mem::take(&mut cur));
                }
                skip_h6 = false;
            }
            "h6" => {
                let h6_txt = strip_html_tags(body);
                skip_h6 = h6_txt.contains("[-]");
            }
            "iovmla16" | "iovpla16" => {
                if !skip_h6 {
                    let line = strip_html_tags(body);
                    let trimmed = line.trim().to_string();
                    if !trimmed.is_empty() {
                        cur.push(trimmed);
                    }
                }
            }
            _ => {}
        }
    }
    if !cur.is_empty() {
        verses.push(cur);
    }

    Some((book?, hymn?, verses))
}

/// Split raw TITUS verses along `//N//` (or `//N`) markers when traditional verse counts
/// split a single `h5` block into multiple verses (e.g. AV 2.36, 15.6, 16.5, 16.8).
pub fn split_titus_by_double_danda(verses_h5: &[Vec<String>]) -> Vec<Vec<String>> {
    let mut chunks: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();

    for v in verses_h5 {
        for sp_txt in v {
            let cleaned = bracket_re()
                .replace_all(&sp_txt.replace('\u{00A0}', " "), "")
                .trim()
                .to_string();
            let mut last = 0usize;
            for m in double_danda_split_re().find_iter(&cleaned) {
                let before = cleaned[last..m.start()].trim();
                if !before.is_empty() {
                    cur.push(before.to_string());
                }
                cur.push(m.as_str().trim().to_string());
                chunks.push(vec![cur.join(" ")]);
                cur.clear();
                last = m.end();
            }
            let tail = cleaned[last..].trim();
            if !tail.is_empty() {
                cur.push(tail.to_string());
            }
        }
    }
    if !cur.is_empty() {
        chunks.push(vec![cur.join(" ")]);
    }
    chunks
}

pub fn skeleton_for_alignment(dev: &str) -> String {
    let s = skel_strip_re().replace_all(dev, "");
    let s = s.replace('ळ', "ड").replace('ँ', "ं");
    let s = s.replace("म्", "ं").replace("न्", "ं");
    nasal_re().replace_all(&s, "ं").to_string()
}

/// Character-level Myers/LCS similarity in `[0.0, 1.0]` (matching difflib-style `2*M / (len1 + len2)`).
pub fn char_similarity(a: &str, b: &str) -> f64 {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let n = ac.len();
    let m = bc.len();
    if n == 0 && m == 0 {
        return 1.0;
    }
    if n == 0 || m == 0 {
        return 0.0;
    }
    let matches = lcs_matching_blocks(&ac, &bc)
        .iter()
        .map(|&(_, _, len)| len)
        .sum::<usize>();
    (2.0 * matches as f64) / ((n + m) as f64)
}

/// Compute non-overlapping matching blocks `(a_start, b_start, len)` via LCS DP.
fn lcs_matching_blocks(ac: &[char], bc: &[char]) -> Vec<(usize, usize, usize)> {
    let n = ac.len();
    let m = bc.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if ac[i] == bc[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if ac[i] == bc[j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
    for (pi, pj) in pairs {
        if let Some(last) = blocks.last_mut() {
            if last.0 + last.2 == pi && last.1 + last.2 == pj {
                last.2 += 1;
                continue;
            }
        }
        blocks.push((pi, pj, 1));
    }
    blocks
}

/// Align a prose hymn (e.g. AV 15.2, 15.5, 15.6) whose local verse chunk boundaries differ from TITUS.
pub fn align_titus_prose_hymn(
    book: u32,
    hymn: u32,
    local_mulas: &[String],
    titus_lines_dev: &[String],
) -> Vec<String> {
    if local_mulas.is_empty() {
        return Vec::new();
    }
    let mut t_text = titus_lines_dev.join(" ");
    if (book, hymn) == (15, 2) {
        t_text = t_text
            .replace("दिश्य् उ᳙षाः᳓", "दिशि᳓ उषाः᳓")
            .replace("दिशी᳓रा᳓", "दिशि᳓ इरा᳓");
    }

    let mut t_words: Vec<String> = Vec::new();
    for tok in t_text.split_whitespace() {
        if (tok == "।" || tok == "॥") && !t_words.is_empty() {
            if let Some(last) = t_words.last_mut() {
                last.push(' ');
                last.push_str(tok);
            }
        } else {
            t_words.push(tok.to_string());
        }
    }

    let mut t_cum: Vec<usize> = Vec::with_capacity(t_words.len() + 1);
    t_cum.push(0);
    let mut full_t_skel = String::new();
    for w in &t_words {
        let sk = skeleton_for_alignment(w);
        t_cum.push(t_cum.last().unwrap() + sk.chars().count());
        full_t_skel.push_str(&sk);
    }

    let mut l_cum: Vec<usize> = Vec::with_capacity(local_mulas.len() + 1);
    l_cum.push(0);
    let mut full_l_skel = String::new();
    for m in local_mulas {
        let sk = skeleton_for_alignment(m);
        l_cum.push(l_cum.last().unwrap() + sk.chars().count());
        full_l_skel.push_str(&sk);
    }

    let lc: Vec<char> = full_l_skel.chars().collect();
    let tc: Vec<char> = full_t_skel.chars().collect();
    let blocks = lcs_matching_blocks(&lc, &tc);

    let map_pos = |l_pos: usize| -> usize {
        let mut best_t = 0usize;
        for &(a, b, sz) in &blocks {
            if a <= l_pos && l_pos <= a + sz {
                return b + (l_pos - a);
            }
            if a + sz <= l_pos {
                best_t = b + sz;
            }
        }
        best_t
    };

    let mut word_bounds: Vec<usize> = Vec::with_capacity(local_mulas.len() + 1);
    word_bounds.push(0);
    for i in 1..local_mulas.len() {
        let tp = map_pos(l_cum[i]);
        let prev = *word_bounds.last().unwrap();
        let best_wi = (prev..t_cum.len())
            .min_by_key(|&wi| t_cum[wi].abs_diff(tp))
            .unwrap_or(prev);
        word_bounds.push(best_wi);
    }
    word_bounds.push(t_words.len());

    let mut out = Vec::with_capacity(local_mulas.len());
    for i in 0..local_mulas.len() {
        let start = word_bounds[i];
        let end = word_bounds[i + 1];
        let mut cleaned: Vec<String> = Vec::new();
        for j in start..end {
            let mut w = t_words[j].clone();
            if j + 1 < end && w.ends_with(" ॥") {
                w.truncate(w.len() - " ॥".len());
                w.push_str(" ।");
            }
            cleaned.push(w);
        }
        let mut seg = cleaned.join(" ").trim().to_string();
        let local_trimmed = local_mulas[i].trim();
        let local_ends_single = local_trimmed.ends_with('।');
        if !seg.ends_with('।') && !seg.ends_with('॥') {
            seg.push_str(if local_ends_single { " ।" } else { " ॥" });
        } else if seg.ends_with(" ।") && local_trimmed.ends_with('॥') {
            seg.truncate(seg.len() - " ।".len());
            seg.push_str(" ॥");
        }
        out.push(seg);
    }
    out
}

/// Replace the `<details><summary>मूलम् - शौनकम्...</summary>...</details>` block in `content`.
/// Returns `None` if no matching block was found or if replacing would unbalance `<details>` tags.
pub fn replace_shaunaka_mulam_block(
    content: &str,
    new_body: &str,
    summary: &str,
) -> Option<String> {
    let m = shaunaka_details_re().find(content).ok()??;
    // Ensure there isn't a second matching block
    if shaunaka_details_re()
        .find_from_pos(content, m.end())
        .ok()
        .flatten()
        .is_some()
    {
        return None;
    }
    let replacement = format!(
        "<details><summary>{}</summary>\n\n{}\n</details>",
        summary,
        new_body.trim()
    );
    let mut out = String::with_capacity(content.len() + replacement.len());
    out.push_str(&content[..m.start()]);
    out.push_str(&replacement);
    out.push_str(&content[m.end()..]);

    if out.matches("<details").count() != out.matches("</details>").count() {
        return None;
    }
    Some(out)
}

fn resolve_static_url(url: &str, vedah_static: &Path, vedah_rk_static: &Path) -> Option<PathBuf> {
    if let Some(rest) = url.strip_prefix("/vedAH/") {
        Some(vedah_static.join(rest))
    } else if let Some(rest) = url.strip_prefix("/vedAH_Rk/") {
        Some(vedah_rk_static.join(rest))
    } else {
        None
    }
}

fn extract_shaunaka_mulam_body(content: &str) -> Option<String> {
    let caps = shaunaka_details_re().captures(content).ok()??;
    Some(caps.get(1)?.as_str().trim().to_string())
}

fn collect_md_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let p = entry.path();
        if p.is_dir() {
            collect_md_files(&p, out)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("md") {
            out.push(p);
        }
    }
    Ok(())
}

/// Choose the final Śaunaka mūla body for a static file (handling shared `vedAH_Rk` occurrences).
pub fn choose_shaunaka_variant(occs: &[((u32, u32, u32), String, f64, String)]) -> String {
    if occs.len() == 1 {
        return occs[0].1.clone();
    }
    let mut uniq: Vec<&((u32, u32, u32), String, f64, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for occ in occs {
        let key = ws_re().replace_all(occ.1.trim(), " ").to_string();
        if seen.insert(key) {
            uniq.push(occ);
        }
    }
    if uniq.len() == 1 {
        return uniq[0].1.clone();
    }
    let old_m = &occs[0].3;
    if old_m.matches('॥').count() <= 1 {
        let best = uniq
            .iter()
            .max_by(|a, b| {
                let sa = (a.2 * 1_000_000.0).round() as i64;
                let sb = (b.2 * 1_000_000.0).round() as i64;
                sa.cmp(&sb).then_with(|| b.0.cmp(&a.0))
            })
            .unwrap();
        best.1.clone()
    } else {
        uniq.iter()
            .map(|x| x.1.as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// Parse cached TITUS `avs*.htm` pages in `titus_dir` and update all `sarvASh_TIkAH/` files
/// referenced from `sp_base` (`sarva-prastutiH`). Returns the sorted list of modified file paths.
pub fn import_shaunaka_mulam_from_html_dir(
    titus_dir: &str,
    sp_base: &str,
    vedah_static: &str,
    vedah_rk_static: &str,
    summary: &str,
    dry_run: bool,
) -> Result<Vec<String>, String> {
    let titus_path = Path::new(titus_dir);
    let mut html_files: Vec<PathBuf> = fs::read_dir(titus_path)
        .map_err(|e| format!("{}: {e}", titus_path.display()))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .map(|n| n.starts_with("avs") && n.ends_with(".htm"))
                .unwrap_or(false)
        })
        .collect();
    html_files.sort();

    let mut titus_by_bh: BTreeMap<(u32, u32), Vec<Vec<String>>> = BTreeMap::new();
    for fp in html_files {
        let html = fs::read_to_string(&fp).map_err(|e| format!("{}: {e}", fp.display()))?;
        if let Some((b, h, verses)) = parse_titus_av_hymn_html(&html) {
            titus_by_bh.insert((b, h), verses);
        }
    }

    let sp_root = Path::new(sp_base);
    let vedah_static_p = Path::new(vedah_static);
    let vedah_rk_static_p = Path::new(vedah_rk_static);

    let mut assignments: BTreeMap<PathBuf, Vec<((u32, u32, u32), String, f64, String)>> =
        BTreeMap::new();

    for b in 1u32..=20 {
        let book_dir = sp_root.join(format!("{b:02}"));
        if !book_dir.is_dir() {
            continue;
        }
        let mut sp_files: Vec<PathBuf> = Vec::new();
        collect_md_files(&book_dir, &mut sp_files)?;
        sp_files.retain(|p| {
            !p.file_name()
                .and_then(|s| s.to_str())
                .map(|n| n.starts_with('_'))
                .unwrap_or(false)
        });
        sp_files.sort();

        let mut hymn_groups: BTreeMap<u32, Vec<PathBuf>> = BTreeMap::new();
        for f in sp_files {
            let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let h_str = stem.split('_').next().unwrap_or("0");
            let h: u32 = h_str
                .parse()
                .map_err(|_| format!("Invalid hymn number in {}", f.display()))?;
            let mapped_h = if b == 13 && h >= 4 { 4 } else { h };
            hymn_groups.entry(mapped_h).or_default().push(f);
        }

        for (h, flist) in hymn_groups {
            let mut urls: Vec<String> = Vec::new();
            for f in flist {
                let txt = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
                for cap in js_include_url_re().captures_iter(&txt) {
                    let u = cap.get(1).unwrap().as_str();
                    if u.contains("sarvASh_TIkAH")
                        && !u.ends_with("_index.md")
                        && urls.last().map(|s| s.as_str()) != Some(u)
                    {
                        urls.push(u.to_string());
                    }
                }
            }
            let fps: Vec<PathBuf> = urls
                .iter()
                .map(|u| {
                    resolve_static_url(u, vedah_static_p, vedah_rk_static_p)
                        .ok_or_else(|| format!("Unresolvable URL: {u}"))
                })
                .collect::<Result<Vec<_>, _>>()?;

            let mut local_mulas: Vec<String> = Vec::with_capacity(fps.len());
            for fp in &fps {
                let txt =
                    fs::read_to_string(fp).map_err(|e| format!("{}: {e}", fp.display()))?;
                let body = extract_shaunaka_mulam_body(&txt)
                    .ok_or_else(|| format!("Missing मूलम् - शौनकम् in {}", fp.display()))?;
                local_mulas.push(body);
            }

            let t_h5 = titus_by_bh
                .get(&(b, h))
                .ok_or_else(|| format!("Missing TITUS hymn AV {b}.{h}"))?;

            let new_verses: Vec<String> = if urls.len() == t_h5.len() {
                t_h5.iter()
                    .map(|sp_list| {
                        sp_list
                            .iter()
                            .map(|s| titus_to_devanagari(s))
                            .collect::<Vec<_>>()
                            .join("  \n")
                    })
                    .collect()
            } else {
                let t_dd = split_titus_by_double_danda(t_h5);
                if urls.len() == t_dd.len() {
                    t_dd.iter()
                        .map(|sp_list| {
                            sp_list
                                .iter()
                                .map(|s| titus_to_devanagari(s))
                                .collect::<Vec<_>>()
                                .join("  \n")
                        })
                        .collect()
                } else {
                    let t_raw: Vec<String> = t_h5
                        .iter()
                        .flat_map(|sp_list| sp_list.iter().map(|s| titus_to_devanagari(s)))
                        .collect();
                    if urls.len() == t_raw.len() {
                        t_raw
                    } else {
                        align_titus_prose_hymn(b, h, &local_mulas, &t_raw)
                    }
                }
            };

            if new_verses.len() != fps.len() {
                return Err(format!(
                    "Verse count mismatch AV {b}.{h}: {} vs {}",
                    new_verses.len(),
                    fps.len()
                ));
            }

            for (idx, ((fp, old_m), new_m)) in fps
                .into_iter()
                .zip(local_mulas.into_iter())
                .zip(new_verses.into_iter())
                .enumerate()
            {
                let sim = char_similarity(
                    &skeleton_for_alignment(&old_m),
                    &skeleton_for_alignment(&new_m),
                );
                assignments.entry(fp).or_default().push((
                    (b, h, (idx + 1) as u32),
                    new_m,
                    sim,
                    old_m,
                ));
            }
        }
    }

    let mut changed_files: Vec<String> = Vec::new();
    for (fp, occs) in assignments {
        let new_body = choose_shaunaka_variant(&occs);
        let txt = fs::read_to_string(&fp).map_err(|e| format!("{}: {e}", fp.display()))?;
        let new_txt = replace_shaunaka_mulam_block(&txt, &new_body, summary)
            .ok_or_else(|| format!("Failed replacing मूलम् - शौनकम् in {}", fp.display()))?;
        if new_txt != txt {
            if !dry_run {
                fs::write(&fp, &new_txt).map_err(|e| format!("{}: {e}", fp.display()))?;
            }
            changed_files.push(fp.to_string_lossy().into_owned());
        }
    }
    Ok(changed_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titus_to_devanagari_handles_svaras_long_r_and_danda_numbers() {
        let inp = "gʰr̥taścútaḥ śúcayo yā́ḥ pāvakā́s tā́ na ā́paḥ śáṃ syonā́ bʰavantu //4//";
        let out = titus_to_devanagari(inp);
        assert_eq!(
            out,
            "घृतश्चु᳓तः शु᳓चयो याः᳓ पावका᳓स् ता᳓ न आ᳓पः शं᳓ स्योना᳓ भवन्तु ॥"
        );
        let long_r = titus_to_devanagari("pitr\u{0301}\u{0304}\u{0325}n //1// [2]");
        assert_eq!(long_r, "पितॄ᳓न् ॥");
    }

    #[test]
    fn parse_titus_av_hymn_html_skips_bracketed_extra_halfverses() {
        let html = r#"
<span id=h4><!Level 4>Hymn: 96<A NAME="AV_ShS_20_96">&nbsp;</A></sPAN>
<span id=h5>Verse: 22</sPAN>
<span id=h6>Halfverse: a_[-]</sPAN><span id=iovmla16>méhanād lómabʰyas /</span>
<span id=h6>Halfverse: c_[-]</sPAN><span id=iovmla16>yákṣmaṃ //22//</span>
<span id=h6>Halfverse: [a]</sPAN><span id=iovmla16><a id=iovmla16 href="x">astʰíbʰyas</a> te</span>
<span id=h6>Halfverse: [c]</sPAN><span id=iovmla16>yákṣmaṃ //22//</span>
"#;
        let (b, h, verses) = parse_titus_av_hymn_html(html).unwrap();
        assert_eq!((b, h), (20, 96));
        assert_eq!(verses.len(), 1);
        assert_eq!(verses[0], vec!["astʰíbʰyas te", "yákṣmaṃ //22//"]);
    }

    #[test]
    fn split_by_double_danda_splits_avs071_trailing_7() {
        let verses = vec![vec![
            "idáṃ //7".to_string(),
            "ā́ te //8//".to_string(),
        ]];
        let split = split_titus_by_double_danda(&verses);
        assert_eq!(split.len(), 2);
        assert_eq!(split[0], vec!["idáṃ //7"]);
        assert_eq!(split[1], vec!["ā́ te //8//"]);
    }

    #[test]
    fn replace_shaunaka_mulam_block_preserves_balance() {
        let md = "+++\ntitle = \"x\"\n+++\n\n<details><summary>मूलम् - शौनकम्</summary>\n\nघृ॑तः ॥\n</details>\n";
        let updated =
            replace_shaunaka_mulam_block(md, "घृतश्चु᳓तः ॥", DEFAULT_SHAUNAKA_SUMMARY).unwrap();
        assert!(updated.contains(DEFAULT_SHAUNAKA_SUMMARY));
        assert!(updated.contains("घृतश्चु᳓तः ॥"));
        // Idempotent re-replace
        let updated2 = replace_shaunaka_mulam_block(
            &updated,
            "घृतश्चु᳓तः ॥",
            DEFAULT_SHAUNAKA_SUMMARY,
        )
        .unwrap();
        assert_eq!(updated, updated2);
    }
}
