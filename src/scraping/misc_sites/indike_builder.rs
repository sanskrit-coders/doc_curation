//! Rust core for `doc_curation.scraping.misc_sites.indike_builder`.
//!
//! Pure text conversion, n-gram + pratika commentary alignment, exact-loc
//! verification, attribution/Markdown rendering, and tree-wide structural auditing.

use crate::scraping::misc_sites::indike;
use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn to_deva_num(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0' => '०',
            '1' => '१',
            '2' => '२',
            '3' => '३',
            '4' => '४',
            '5' => '५',
            '6' => '६',
            '7' => '७',
            '8' => '८',
            '9' => '९',
            _ => c,
        })
        .collect()
}

pub fn strip_sup(text: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[¹²³⁴⁵⁶⁷⁸⁹⁰]+").unwrap())
        .replace_all(text, "")
        .into_owned()
}

pub fn sa_deva(text: &str) -> Result<String, String> {
    static RE_Q1: OnceLock<FRegex> = OnceLock::new();
    static RE_Q2: OnceLock<FRegex> = OnceLock::new();
    static RE_Q3: OnceLock<FRegex> = OnceLock::new();
    static RE_AV1: OnceLock<Regex> = OnceLock::new();
    static RE_AV2: OnceLock<FRegex> = OnceLock::new();
    static RE_AV3: OnceLock<Regex> = OnceLock::new();
    static RE_DD1: OnceLock<Regex> = OnceLock::new();
    static RE_DD2: OnceLock<FRegex> = OnceLock::new();
    static RE_D1: OnceLock<FRegex> = OnceLock::new();
    static RE_D2: OnceLock<FRegex> = OnceLock::new();
    static RE_SL1: OnceLock<FRegex> = OnceLock::new();
    static RE_SL2: OnceLock<FRegex> = OnceLock::new();

    let s = strip_sup(text);
    let mut d = indike::transliterate_indike_sa_to_devanagari(&s, None)?;
    // Fix mixed ASCII-apostrophe opening/closing quotes paired with curly single quotes
    d = RE_Q1
        .get_or_init(|| FRegex::new(r"(?m)(?:(?<=^)|(?<=[\s(\[—–,-]))ऽ(?=[^\n’]{1,300}’)").unwrap())
        .replace_all(&d, "‘")
        .into_owned();
    d = RE_Q2
        .get_or_init(|| FRegex::new(r"(?<=‘)([^’\n]{1,300})ऽ").unwrap())
        .replace_all(&d, "$1’")
        .into_owned();
    d = RE_Q3
        .get_or_init(|| FRegex::new(r"(?m)(?:(?<=^)|(?<=[\s(\[—–,-]))ऽ(?=[अआइईउऊऋएऐओऔ])").unwrap())
        .replace_all(&d, "‘")
        .into_owned();
    // Fix stray avagraha after halanta before vowel or at word end
    d = RE_AV1
        .get_or_init(|| Regex::new(r"्ऽ([अआइईउऊऋएऐओऔ])").unwrap())
        .replace_all(&d, "् $1")
        .into_owned();
    d = RE_AV2
        .get_or_init(|| FRegex::new(r"([अ-ह्ा-ौ])ऽ(?=[\s.,।॥)\]]|$)").unwrap())
        .replace_all(&d, "$1’")
        .into_owned();
    d = RE_AV3
        .get_or_init(|| Regex::new(r"ऽ([अआइईउऊऋएऐओऔ])").unwrap())
        .replace_all(&d, "’ $1")
        .into_owned();
    d = d.replace("’-", "ऽ-");
    // Convert GRETIL ASCII dandas immediately following Devanagari / closing quote
    d = RE_DD1
        .get_or_init(|| Regex::new(r" \.\. ([०-९]+) \.\.").unwrap())
        .replace_all(&d, " ॥ $1 ॥")
        .into_owned();
    d = RE_DD2
        .get_or_init(|| FRegex::new(r"(?m)(?<=[\u{0900}-\u{097F}’])\s*\.\.(?=\s|$|’)").unwrap())
        .replace_all(&d, " ॥")
        .into_owned();
    d = RE_D1
        .get_or_init(|| FRegex::new(r"(?m)(?<=[\u{0900}-\u{097F}’])\s+\.(?=\s|$|’)").unwrap())
        .replace_all(&d, " ।")
        .into_owned();
    d = RE_D2
        .get_or_init(|| FRegex::new(r"(?m)(?<=[\u{0900}-\u{097F}])\.(?=\s|$)").unwrap())
        .replace_all(&d, "।")
        .into_owned();
    d = RE_SL1
        .get_or_init(|| FRegex::new(r"(?m)(?<=[\u{0900}-\u{097F}])/([ \t]*)$").unwrap())
        .replace_all(&d, " ।$1")
        .into_owned();
    d = RE_SL2
        .get_or_init(|| FRegex::new(r"(?<=[\u{0900}-\u{097F}])/\s+(?=[\u{0900}-\u{097F}])").unwrap())
        .replace_all(&d, " । ")
        .into_owned();
    Ok(d)
}

pub fn clean_sa_deva(text: &str) -> Result<String, String> {
    static RE_CARET: OnceLock<Regex> = OnceLock::new();
    let s = text
        .trim()
        .replace("/ /", " // ")
        .replace('†', "")
        .replace('‡', "")
        .replace('§', "");
    let s = RE_CARET
        .get_or_init(|| Regex::new(r"\^\d+").unwrap())
        .replace_all(&s, "")
        .into_owned();
    sa_deva(&s)
}

pub fn fmt_verse_deva(text: &str) -> Result<String, String> {
    let d = sa_deva(text)?;
    let lines: Vec<&str> = d.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() > 1 {
        Ok(lines.join("  \n"))
    } else {
        Ok(d.trim().to_string())
    }
}

pub fn prakrit_deva(text: &str) -> Result<String, String> {
    static RE_U1: OnceLock<Regex> = OnceLock::new();
    static RE_U2: OnceLock<Regex> = OnceLock::new();
    let s = text
        .trim()
        .replace('ï', " \u{E001} ")
        .replace('ü', " \u{E002} ")
        .replace('ë', "e")
        .replace('ö', "o");
    let mut d = fmt_verse_deva(&s)?;
    d = RE_U1
        .get_or_init(|| Regex::new(r"\s*\u{E001}\s*").unwrap())
        .replace_all(&d, "इ")
        .into_owned();
    d = RE_U2
        .get_or_init(|| Regex::new(r"\s*\u{E002}\s*").unwrap())
        .replace_all(&d, "उ")
        .into_owned();
    Ok(d)
}

pub fn clean_en(text: &str) -> String {
    static RE_FN1: OnceLock<Regex> = OnceLock::new();
    static RE_FN2: OnceLock<Regex> = OnceLock::new();
    static RE_SP: OnceLock<Regex> = OnceLock::new();
    let mut s = strip_sup(text.trim())
        .replace(r"\[", "[")
        .replace(r"\]", "]")
        .replace(r"\*", "*");
    s = RE_FN1
        .get_or_init(|| Regex::new(r"footnote\{([^}]+)\}").unwrap())
        .replace_all(&s, " ($1)")
        .into_owned();
    s = RE_FN2
        .get_or_init(|| Regex::new(r"footnote\{").unwrap())
        .replace_all(&s, " (")
        .into_owned();
    RE_SP
        .get_or_init(|| Regex::new(r"[ \t]{2,}").unwrap())
        .replace_all(&s, " ")
        .into_owned()
}

pub fn clean_native(text: &str) -> String {
    static RE_FN1: OnceLock<Regex> = OnceLock::new();
    static RE_FN2: OnceLock<Regex> = OnceLock::new();
    let mut s = strip_sup(text.trim())
        .replace(r"\[", "[")
        .replace(r"\]", "]")
        .replace(r"\*", "*");
    s = RE_FN1
        .get_or_init(|| Regex::new(r"footnote\{([^}]+)\}").unwrap())
        .replace_all(&s, " ($1)")
        .into_owned();
    s = RE_FN2
        .get_or_init(|| Regex::new(r"footnote\{").unwrap())
        .replace_all(&s, " (")
        .into_owned();
    let lines: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() > 1 {
        lines.join("  \n")
    } else {
        s
    }
}

pub fn norm_sa(text: &str) -> String {
    static RE_NAS: OnceLock<Regex> = OnceLock::new();
    static RE_KEEP: OnceLock<Regex> = OnceLock::new();
    let low = text.to_lowercase();
    let s = RE_NAS
        .get_or_init(|| Regex::new(r"[ṃṅñṇnm]").unwrap())
        .replace_all(&low, "n");
    RE_KEEP
        .get_or_init(|| Regex::new(r"[^a-zāīūṛṝḷḹēōḥśṣṭḍ]").unwrap())
        .replace_all(&s, "")
        .into_owned()
}

pub fn ascii_fold_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'ā' => out.push('a'),
            'ī' => out.push('i'),
            'ū' => out.push('u'),
            'ṛ' | 'ṝ' => out.push('r'),
            'ḷ' | 'ḹ' => out.push('l'),
            'ē' => out.push('e'),
            'ō' => out.push('o'),
            'ṭ' => out.push('t'),
            'ḍ' => out.push('d'),
            'ś' | 'ṣ' => out.push('s'),
            'ṃ' | 'ṅ' | 'ñ' | 'ṇ' | 'm' => out.push('n'),
            'ḥ' => out.push('h'),
            _ => out.push(ch),
        }
    }
    out
}

pub fn norm_sa_ascii(text: &str) -> String {
    static RE_ANNO: OnceLock<Regex> = OnceLock::new();
    static RE_DEVA: OnceLock<Regex> = OnceLock::new();
    static RE_VEDIC: OnceLock<Regex> = OnceLock::new();
    static RE_NONAZ: OnceLock<Regex> = OnceLock::new();

    let mut s = RE_ANNO
        .get_or_init(|| Regex::new(r"(?s)\+\+\+.*?\+\+\+").unwrap())
        .replace_all(text, "")
        .into_owned();
    if RE_DEVA
        .get_or_init(|| Regex::new(r"[\u{0900}-\u{097F}]").unwrap())
        .is_match(&s)
    {
        s = RE_VEDIC
            .get_or_init(|| Regex::new(r"[\u{0951}-\u{0954}\u{1cd0}-\u{1cff}]").unwrap())
            .replace_all(&s, "")
            .into_owned();
        s = sanscript::transliterate(&s, sanscript::Scheme::Devanagari, sanscript::Scheme::Iast);
    }
    let folded = ascii_fold_str(&s.to_lowercase());
    RE_NONAZ
        .get_or_init(|| Regex::new(r"[^a-z]").unwrap())
        .replace_all(&folded, "")
        .into_owned()
}

pub fn char_ngrams(text: &str, n: usize) -> HashSet<String> {
    let chars: Vec<char> = text.chars().collect();
    if n == 0 || chars.len() < n {
        return HashSet::new();
    }
    let mut set = HashSet::with_capacity(chars.len() - n + 1);
    for w in chars.windows(n) {
        set.insert(w.iter().collect());
    }
    set
}

pub fn base_loc(loc: &str) -> String {
    static RE_PN: OnceLock<Regex> = OnceLock::new();
    static RE_TAIL: OnceLock<Regex> = OnceLock::new();
    let s = RE_PN
        .get_or_init(|| Regex::new(r"\.[pn]\d+.*$").unwrap())
        .replace(loc, "");
    RE_TAIL
        .get_or_init(|| Regex::new(r"[-_]\d+$").unwrap())
        .replace(&s, "")
        .into_owned()
}

pub fn is_duplicate_payload(payload_a: &Value, payload_b: &Value, sample_n: usize) -> bool {
    let sample = |p: &Value| -> Vec<String> {
        let mut out = Vec::new();
        if let Some(arr) = p.get("passages").and_then(|v| v.as_array()) {
            for item in arr {
                let txt = item.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let nt = norm_sa_ascii(txt);
                if !nt.is_empty() {
                    out.push(nt.chars().take(120).collect());
                    if out.len() >= sample_n {
                        break;
                    }
                }
            }
        }
        out
    };
    let sa = sample(payload_a);
    let sb = sample(payload_b);
    if sa.is_empty() || sb.is_empty() {
        return false;
    }
    let k = sa.len().min(sb.len());
    sa[..k] == sb[..k]
}

pub fn is_reliable_exact(r_keys: &[String], c_locs: &[String], is_en: bool) -> bool {
    if r_keys.is_empty() || c_locs.is_empty() {
        return false;
    }
    if c_locs.iter().take(20).all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_digit())) {
        let max_num = c_locs
            .iter()
            .filter_map(|l| l.parse::<usize>().ok())
            .max();
        if let Some(m) = max_num {
            if m > r_keys.len() + 5 {
                return false;
            }
        }
    }
    let r_set: HashSet<&str> = r_keys.iter().map(String::as_str).collect();
    let c_bases: HashSet<String> = c_locs
        .iter()
        .filter(|l| !l.ends_with(".p0"))
        .map(|l| base_loc(l))
        .collect();
    let hits = c_bases.iter().filter(|b| r_set.contains(b.as_str())).count();
    let thresh = if is_en { 0.45 } else { 0.40 };
    let min_req = 3usize.max((r_keys.len() as f64 * thresh) as usize);
    hits >= min_req
}

pub fn align_exact_en(payload: &Value, r_key_set: &HashSet<String>) -> (HashMap<String, String>, usize) {
    let mut main_by_k: HashMap<String, Vec<String>> = HashMap::new();
    let mut notes_by_k: HashMap<String, Vec<(String, String)>> = HashMap::new();
    if let Some(arr) = payload.get("passages").and_then(|v| v.as_array()) {
        for p in arr {
            let loc = match p.get("loc") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                _ => String::new(),
            };
            let raw = p.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let txt = clean_en(raw);
            if txt.is_empty() {
                continue;
            }
            let b = base_loc(&loc);
            if !r_key_set.contains(&b) {
                continue;
            }
            if let Some((_prefix, n_num)) = loc.rsplit_once(".n") {
                notes_by_k.entry(b).or_default().push((n_num.to_string(), txt));
            } else {
                main_by_k.entry(b).or_default().push(txt);
            }
        }
    }
    let mut out = HashMap::new();
    for (k, main_paras) in main_by_k {
        let mut body = main_paras.join("\n\n");
        if let Some(notes) = notes_by_k.get(&k) {
            if !notes.is_empty() {
                let notes_md: Vec<String> = notes
                    .iter()
                    .map(|(n, nt)| format!("- *Note {n}*: {nt}"))
                    .collect();
                body.push_str("\n\n**Notes:**\n");
                body.push_str(&notes_md.join("\n"));
            }
        }
        out.insert(k, body);
    }
    let cnt = out.len();
    (out, cnt)
}

pub fn align_sa_comm(
    payload: &Value,
    r_units: &[(String, String)],
    min_ratio: f64,
    min_window: usize,
    max_window: usize,
) -> Result<(HashMap<String, String>, Vec<String>, usize, String), String> {
    let mut c_paras: Vec<(String, String)> = Vec::new();
    if let Some(arr) = payload.get("passages").and_then(|v| v.as_array()) {
        for p in arr {
            let raw = p.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw.is_empty() {
                continue;
            }
            let loc = match p.get("loc") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                _ => String::new(),
            };
            c_paras.push((loc, raw.to_string()));
        }
    }
    if c_paras.is_empty() || r_units.is_empty() {
        return Ok((HashMap::new(), Vec::new(), 0, "empty".to_string()));
    }
    let r_keys: Vec<String> = r_units.iter().map(|(l, _)| l.clone()).collect();
    let r_key_set: HashSet<String> = r_keys.iter().cloned().collect();
    let c_locs: Vec<String> = c_paras.iter().map(|(l, _)| l.clone()).collect();

    if is_reliable_exact(&r_keys, &c_locs, false) {
        let mut by_k: HashMap<String, Vec<String>> = HashMap::new();
        let mut intro: Vec<String> = Vec::new();
        let mut seen_any = false;
        for (loc, txt) in &c_paras {
            let b = base_loc(loc);
            if r_key_set.contains(&b) {
                by_k.entry(b).or_default().push(txt.clone());
                seen_any = true;
            } else if !seen_any && (loc.contains(".p") || loc.starts_with('p') || loc.starts_with('0')) {
                intro.push(txt.clone());
            }
        }
        let mut out = HashMap::new();
        for (k, v) in by_k {
            let mut conv = Vec::with_capacity(v.len());
            for t in v {
                conv.push(sa_deva(&t)?);
            }
            out.insert(k, conv.join("\n\n"));
        }
        let mut intro_out = Vec::with_capacity(intro.len());
        for t in intro {
            intro_out.push(sa_deva(&t)?);
        }
        let cnt = out.len();
        return Ok((out, intro_out, cnt, "exact".to_string()));
    }

    // Mode 2: Unbounded-first-anchor monotonic quote/pratika match
    let c_norm: Vec<String> = c_paras.iter().map(|(_, t)| norm_sa(t)).collect();
    let mut anchors: Vec<(String, usize)> = Vec::new();
    let mut last_i = 0usize;
    let ratio = c_paras.len() / r_units.len().max(1);
    let window = (ratio * 6 + 60).clamp(min_window, max_window);

    for (loc, txt) in r_units {
        let ns: Vec<char> = norm_sa(txt).chars().collect();
        if ns.len() < 10 {
            continue;
        }
        let mut keys: Vec<String> = Vec::new();
        if ns.len() > 12 {
            let limit = (ns.len() - 12).min(90);
            for k in (0..limit).step_by(8) {
                if k + 12 <= ns.len() {
                    keys.push(ns[k..k + 12].iter().collect());
                }
            }
        }
        if keys.is_empty() {
            keys.push(ns[..ns.len().min(10)].iter().collect());
        }
        let lim = if anchors.is_empty() {
            c_paras.len()
        } else {
            c_paras.len().min(last_i + window)
        };
        let mut found: Option<usize> = None;
        for i in last_i..lim {
            if keys.iter().take(5).any(|k| c_norm[i].contains(k)) {
                found = Some(i);
                break;
            }
        }
        if let Some(idx) = found {
            anchors.push((loc.clone(), idx));
            last_i = idx;
        }
    }

    let min_req = 4usize.max((r_units.len() as f64 * min_ratio) as usize);
    if anchors.len() < min_req {
        return Ok((HashMap::new(), Vec::new(), anchors.len(), "low".to_string()));
    }

    let intro_raw: Vec<String> = if anchors[0].1 > 0 && anchors[0].1 < 40 {
        c_paras[..anchors[0].1].iter().map(|(_, t)| t.clone()).collect()
    } else {
        Vec::new()
    };

    let mut by_k_out = HashMap::new();
    for (a_i, (loc, s_st)) in anchors.iter().enumerate() {
        if a_i > 0 && anchors[a_i - 1].1 == *s_st {
            continue;
        }
        let mut s_en = c_paras.len();
        for (_, nxt_s) in &anchors[a_i + 1..] {
            if *nxt_s > *s_st {
                s_en = *nxt_s;
                break;
            }
        }
        if a_i + 1 == anchors.len() && s_en - *s_st > window * 2 {
            s_en = *s_st + window;
        }
        if *s_st < s_en {
            let mut conv = Vec::with_capacity(s_en - *s_st);
            for i in *s_st..s_en {
                conv.push(sa_deva(&c_paras[i].1)?);
            }
            if !conv.is_empty() {
                by_k_out.insert(loc.clone(), conv.join("\n\n"));
            }
        }
    }
    let mut intro_out = Vec::with_capacity(intro_raw.len());
    for t in intro_raw {
        intro_out.push(sa_deva(&t)?);
    }
    let cnt = by_k_out.len();
    Ok((by_k_out, intro_out, cnt, "mono".to_string()))
}

pub fn score_root_comm(
    rnt: &str,
    rg: &HashSet<String>,
    nct: &str,
    cg: &HashSet<String>,
    head: &str,
    pratika_long_len: usize,
    pratika_long_bonus: f64,
    pratika_short_len: usize,
    pratika_short_bonus: f64,
) -> f64 {
    if rg.is_empty() || cg.is_empty() {
        return 0.0;
    }
    let r_chars: Vec<char> = rnt.chars().collect();
    let mut sc = if r_chars.len() < 12 {
        if !nct.contains(rnt) {
            return 0.0;
        }
        0.50
    } else {
        let ov = rg.iter().filter(|g| cg.contains(*g)).count();
        ov as f64 / rg.len() as f64
    };
    if r_chars.len() >= pratika_long_len {
        let p: String = r_chars[..pratika_long_len].iter().collect();
        if head.contains(&p) {
            return sc + pratika_long_bonus;
        }
    }
    if r_chars.len() >= pratika_short_len {
        let p: String = r_chars[..pratika_short_len].iter().collect();
        if head.contains(&p) {
            sc += pratika_short_bonus;
        }
    }
    sc
}

pub struct ContentAlignData {
    pub aligned: HashMap<String, Vec<String>>,
    pub unmatched: Vec<(String, String)>,
    pub matches: Vec<(String, String, f64)>,
}

#[allow(clippy::too_many_arguments)]
pub fn align_comm_entries_by_content(
    r_units: &[(String, String)],
    c_entries: &[(String, String)],
    ngram_n: usize,
    min_score: f64,
    head_chars: usize,
    monotonic_window: usize,
    monotonic_bonus: f64,
    pratika_long_len: usize,
    pratika_long_bonus: f64,
    pratika_short_len: usize,
    pratika_short_bonus: f64,
    search_window: Option<usize>,
    convert_deva: bool,
) -> Result<ContentAlignData, String> {
    if r_units.is_empty() || c_entries.is_empty() {
        return Ok(ContentAlignData {
            aligned: HashMap::new(),
            unmatched: c_entries.to_vec(),
            matches: Vec::new(),
        });
    }
    let r_index: Vec<(&str, String, HashSet<String>)> = r_units
        .iter()
        .map(|(rloc, rt)| {
            let rnt = norm_sa_ascii(rt);
            let rg = char_ngrams(&rnt, ngram_n);
            (rloc.as_str(), rnt, rg)
        })
        .collect();

    let mut aligned: HashMap<String, Vec<String>> = HashMap::new();
    let mut unmatched: Vec<(String, String)> = Vec::new();
    let mut matches: Vec<(String, String, f64)> = Vec::new();
    let mut prev_i: Option<usize> = None;
    let n_roots = r_index.len();

    for (ckey, ctext) in c_entries {
        let nct = norm_sa_ascii(ctext);
        let cg = char_ngrams(&nct, ngram_n);
        if cg.is_empty() {
            unmatched.push((ckey.clone(), ctext.clone()));
            continue;
        }
        let head: String = nct.chars().take(head_chars).collect();
        let (lo, hi) = match (search_window, prev_i) {
            (Some(sw), Some(pi)) => (pi.saturating_sub(2), n_roots.min(pi + sw + 1)),
            _ => (0, n_roots),
        };
        let mut best_sc = 0.0f64;
        let mut best_i: Option<usize> = None;
        for (i, (_, rnt, rg)) in r_index.iter().enumerate().take(hi).skip(lo) {
            if rg.is_empty() {
                continue;
            }
            let mut sc = score_root_comm(
                rnt,
                rg,
                &nct,
                &cg,
                &head,
                pratika_long_len,
                pratika_long_bonus,
                pratika_short_len,
                pratika_short_bonus,
            );
            let in_mono = match prev_i {
                Some(pi) => i > pi && i <= pi + monotonic_window,
                None => i <= monotonic_window,
            };
            if in_mono {
                sc += monotonic_bonus;
            }
            if sc > best_sc {
                best_sc = sc;
                best_i = Some(i);
            }
        }
        if best_sc >= min_score {
            if let Some(bi) = best_i {
                let target_loc = r_index[bi].0.to_string();
                let val = if convert_deva {
                    sa_deva(ctext)?
                } else {
                    ctext.clone()
                };
                aligned.entry(target_loc.clone()).or_default().push(val);
                prev_i = Some(bi);
                let rounded = (best_sc * 10000.0).round() / 10000.0;
                matches.push((ckey.clone(), target_loc, rounded));
                continue;
            }
        }
        unmatched.push((ckey.clone(), ctext.clone()));
    }
    Ok(ContentAlignData {
        aligned,
        unmatched,
        matches,
    })
}

pub fn group_comm_passages(
    passages: &[Value],
    section_depth: usize,
) -> (HashMap<String, Vec<(String, String)>>, HashMap<String, Vec<String>>) {
    let mut grouped_order: HashMap<String, Vec<String>> = HashMap::new();
    let mut grouped_texts: HashMap<(String, String), Vec<String>> = HashMap::new();
    let mut intros: HashMap<String, Vec<String>> = HashMap::new();

    for p in passages {
        let txt = p.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
        let loc = match p.get("loc") {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        if txt.is_empty() || loc.is_empty() {
            continue;
        }
        let (sec, rest) = if section_depth == 0 {
            (String::new(), loc)
        } else {
            let parts: Vec<&str> = loc.split('.').collect();
            if parts.len() <= section_depth {
                let sec = if !parts[0].is_empty() && parts[0].chars().all(|c| c.is_ascii_digit()) {
                    parts[0].to_string()
                } else {
                    String::new()
                };
                intros.entry(sec).or_default().push(txt.to_string());
                continue;
            }
            (
                parts[..section_depth].join("."),
                parts[section_depth..].join("."),
            )
        };
        let b_rest = base_loc(&rest);
        let head_tok = b_rest.split('.').next().unwrap_or("");
        let head_num = head_tok.parse::<usize>().ok();
        if head_tok.is_empty()
            || !head_tok.chars().all(|c| c.is_ascii_digit())
            || head_num == Some(0)
        {
            intros.entry(sec).or_default().push(txt.to_string());
            continue;
        }
        let entry_key = if sec.is_empty() {
            head_tok.to_string()
        } else {
            format!("{sec}.{head_tok}")
        };
        let k = (sec.clone(), entry_key.clone());
        if !grouped_texts.contains_key(&k) {
            grouped_order.entry(sec).or_default().push(entry_key);
        }
        grouped_texts.entry(k).or_default().push(txt.to_string());
    }

    let mut entries_by_sec = HashMap::new();
    for (sec, keys) in grouped_order {
        let list = keys
            .into_iter()
            .map(|ek| {
                let joined = grouped_texts
                    .get(&(sec.clone(), ek.clone()))
                    .map(|v| v.join("\n\n"))
                    .unwrap_or_default();
                (ek, joined)
            })
            .collect();
        entries_by_sec.insert(sec, list);
    }
    (entries_by_sec, intros)
}

pub fn verify_exact_loc_content(
    r_units: &[(String, String)],
    c_by_loc: &HashMap<String, String>,
    sample_size: usize,
    ngram_n: usize,
    neighbor_radius: usize,
    min_score: f64,
    min_confirm_rate: f64,
) -> (bool, f64) {
    let shared_idxs: Vec<usize> = r_units
        .iter()
        .enumerate()
        .filter(|(_, (loc, _))| c_by_loc.contains_key(loc))
        .map(|(i, _)| i)
        .collect();
    if shared_idxs.is_empty() {
        return (false, 0.0);
    }
    let step = (shared_idxs.len() / sample_size.max(1)).max(1);
    let sampled: Vec<usize> = shared_idxs
        .into_iter()
        .step_by(step)
        .take(sample_size)
        .collect();

    let r_norm: Vec<(String, HashSet<String>)> = r_units
        .iter()
        .map(|(_, rt)| {
            let rnt = norm_sa_ascii(rt);
            let rg = char_ngrams(&rnt, ngram_n);
            (rnt, rg)
        })
        .collect();

    let mut confirmed = 0usize;
    let mut checked = 0usize;
    for idx in sampled {
        let loc = &r_units[idx].0;
        let nct = norm_sa_ascii(&c_by_loc[loc]);
        let cg = char_ngrams(&nct, ngram_n);
        if cg.is_empty() || r_norm[idx].1.is_empty() {
            continue;
        }
        checked += 1;
        let head: String = nct.chars().take(180).collect();
        let own_sc = score_root_comm(
            &r_norm[idx].0,
            &r_norm[idx].1,
            &nct,
            &cg,
            &head,
            8,
            0.35,
            6,
            0.20,
        );
        let mut best_nb = own_sc;
        let lo = idx.saturating_sub(neighbor_radius);
        let hi = r_units.len().min(idx + neighbor_radius + 1);
        for (j, (rnt_j, rg_j)) in r_norm.iter().enumerate().take(hi).skip(lo) {
            if j == idx || rg_j.is_empty() {
                continue;
            }
            let sc = score_root_comm(rnt_j, rg_j, &nct, &cg, &head, 8, 0.35, 6, 0.20);
            if sc > best_nb {
                best_nb = sc;
            }
        }
        if own_sc >= min_score && own_sc >= best_nb - 1e-6 {
            confirmed += 1;
        }
    }
    if checked == 0 {
        return (false, 0.0);
    }
    let rate = confirmed as f64 / checked as f64;
    let rounded = (rate * 10000.0).round() / 10000.0;
    (rate >= min_confirm_rate, rounded)
}

pub fn fmt_attribution(payload: &Value, node: &str, label: &str) -> String {
    let attr = indike::extract_source_attribution(payload);
    let mut bits = Vec::new();
    if let Some(ed) = attr.get("edition").filter(|s| !s.is_empty()) {
        bits.push(ed.clone());
    }
    let url = format!("https://indike.org/pramana/{node}");
    let mut src_line = format!("[Pramāṇa (`{node}`)]({url})");
    if let Some(src) = attr.get("source").filter(|s| !s.is_empty()) {
        src_line.push_str(&format!(", {src}"));
    }
    if let Some(lic) = attr.get("license").filter(|s| !s.is_empty()) {
        src_line.push_str(&format!(", {lic}"));
    }
    bits.push(format!("({src_line})"));
    let body = format!("{}.", bits.join(" "));
    format!("<details><summary>{label} - विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n{body}\n</details>")
}

pub fn insert_after_frontmatter(text: &str, block: &str) -> String {
    static RE_FM: OnceLock<Regex> = OnceLock::new();
    let re = RE_FM.get_or_init(|| Regex::new(r"(?s)^(\+\+\+\n.*?\n\+\+\+|---\n.*?\n---)[ \t]*\n?").unwrap());
    if let Some(m) = re.find(text) {
        let cap = re.captures(text).unwrap();
        let fm = cap.get(1).unwrap().as_str();
        let rest = text[m.end()..].trim_start_matches('\n');
        format!("{fm}\n\n{}\n\n{rest}", block.trim())
    } else {
        format!("{}\n\n{text}", block.trim())
    }
}

pub fn is_clean_payload(payload: &Value, sample_n: usize) -> bool {
    static RE_JUNK: OnceLock<Regex> = OnceLock::new();
    let Some(arr) = payload.get("passages").and_then(|v| v.as_array()) else {
        return false;
    };
    let ps: Vec<&str> = arr
        .iter()
        .filter_map(|p| p.get("text").and_then(|v| v.as_str()))
        .filter(|s| !s.trim().is_empty())
        .take(sample_n)
        .collect();
    if ps.is_empty() {
        return false;
    }
    let joined = ps.join("\n");
    !RE_JUNK
        .get_or_init(|| {
            Regex::new(r"(?i)jainelibrary\.org|egangotri|digitized by google|archive\.org/details|www\.sanskritweb").unwrap()
        })
        .is_match(&joined)
}

#[derive(Default, Clone, Debug)]
pub struct AuditReportData {
    pub files: usize,
    pub blocks: usize,
    pub unbal: usize,
    pub indent: usize,
    pub empty: usize,
    pub sup: usize,
    pub bad: usize,
    pub qrem: usize,
}

impl AuditReportData {
    pub fn ok(&self) -> bool {
        (self.unbal + self.indent + self.empty + self.sup + self.bad + self.qrem) == 0
    }
}

fn collect_md_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        if p.is_dir() {
            collect_md_files(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(p);
        }
    }
    Ok(())
}

pub fn audit_markdown_tree(target_dir: &Path, allow_math_sup: bool) -> Result<AuditReportData, String> {
    static RE_OPEN: OnceLock<Regex> = OnceLock::new();
    static RE_CLOSE: OnceLock<Regex> = OnceLock::new();
    static RE_INDENT: OnceLock<Regex> = OnceLock::new();
    static RE_EMPTY: OnceLock<Regex> = OnceLock::new();
    static RE_SUP: OnceLock<Regex> = OnceLock::new();
    static RE_QREM: OnceLock<FRegex> = OnceLock::new();
    static RE_FM: OnceLock<Regex> = OnceLock::new();
    static RE_BAD: OnceLock<Regex> = OnceLock::new();

    let re_open = RE_OPEN.get_or_init(|| Regex::new(r"<details\b").unwrap());
    let re_close = RE_CLOSE.get_or_init(|| Regex::new(r"</details>").unwrap());
    let re_indent = RE_INDENT.get_or_init(|| Regex::new(r"(?m)^[ \t]+</?details").unwrap());
    let re_empty = RE_EMPTY
        .get_or_init(|| Regex::new(r"<details[^>]*><summary>[^<]*</summary>\s*</details>").unwrap());
    let re_sup = RE_SUP.get_or_init(|| Regex::new(r"[¹²³⁴⁵⁶⁷⁸⁹⁰]").unwrap());
    let re_qrem = RE_QREM
        .get_or_init(|| FRegex::new(r"ऽ[अआइईउऊऋएऐओऔ]|[अ-ह्ा-ौ]ऽ(?:[\s.,।॥)\]]|$)").unwrap());
    let re_fm = RE_FM.get_or_init(|| Regex::new(r"(?s)^\+\+\+\n(.*?)\n\+\+\+").unwrap());
    let re_bad = RE_BAD.get_or_init(|| {
        Regex::new(r"<script|javascript:|footnote\{|Upload an image|जैनेलिब्रर्य्|प्लचेहोल्द्|प्रिवते उसे").unwrap()
    });

    let mut files = Vec::new();
    collect_md_files(target_dir, &mut files)?;
    files.sort();
    let mut rep = AuditReportData::default();
    for f in files {
        rep.files += 1;
        let t = fs::read_to_string(&f).map_err(|e| e.to_string())?;
        let opens = re_open.find_iter(&t).count();
        let closes = re_close.find_iter(&t).count();
        rep.blocks += opens;
        if opens != closes {
            rep.unbal += 1;
        }
        if re_indent.is_match(&t) {
            rep.indent += 1;
        }
        if re_empty.is_match(&t) {
            rep.empty += 1;
        }
        if !allow_math_sup && re_sup.is_match(&t) {
            rep.sup += 1;
        }
        if re_qrem.is_match(&t).unwrap_or(false) {
            rep.qrem += 1;
        }
        let mut bad_fm = false;
        if let Some(cap) = re_fm.captures(&t) {
            let fm_body = &cap[1];
            if fm_body.contains("<details") || toml::from_str::<toml::Value>(fm_body).is_err() {
                bad_fm = true;
            }
        }
        if bad_fm || re_bad.is_match(&t) {
            rep.bad += 1;
        }
    }
    Ok(rep)
}

pub fn render_unit_core(
    vid: &str,
    mula_deva: &str,
    vp_deva: &str,
    en_blocks: &[(String, String)],
    sa_comms: &[(String, String)],
    heading: Option<&str>,
) -> String {
    let mut out = Vec::new();
    if let Some(h) = heading.filter(|s| !s.is_empty()) {
        out.push(format!("## {h}"));
    }
    let summary_vp = if vid.is_empty() {
        "विश्वास-प्रस्तुतिः".to_string()
    } else {
        format!("विश्वास-प्रस्तुतिः - {vid}")
    };
    out.push(format!(
        "<details open><summary>{summary_vp}</summary>\n\n{vp_deva}\n</details>"
    ));
    for (label, body) in en_blocks {
        let bt = body.trim();
        if !bt.is_empty() {
            out.push(format!("<details><summary>{label}</summary>\n\n{bt}\n</details>"));
        }
    }
    let valid_comms: Vec<(&str, &str)> = sa_comms
        .iter()
        .map(|(l, t)| (l.as_str(), t.trim()))
        .filter(|(_, t)| !t.is_empty())
        .collect();
    if !valid_comms.is_empty() {
        let mut inner = vec![format!("<details><summary>मूलम्</summary>\n\n{mula_deva}\n</details>")];
        for (lbl, txt) in valid_comms {
            inner.push(format!("<details><summary>{lbl}</summary>\n\n{txt}\n</details>"));
        }
        out.push(format!(
            "<details><summary>सर्वाष् टीकाः</summary>\n\n{}\n</details>",
            inner.join("\n\n")
        ));
    } else {
        out.push(format!("<details><summary>मूलम्</summary>\n\n{mula_deva}\n</details>"));
    }
    out.join("\n\n")
}

pub fn write_root_index(
    target_dir: &Path,
    attributions: &[(String, String, Value)],
    title: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
    let title_q = serde_json::to_string(title).map_err(|e| e.to_string())?;
    let mut parts = vec![format!("+++\ntitle = {title_q}\nunicode_script = \"devanagari\"\n+++\n")];
    for (node, label, payload) in attributions {
        parts.push(fmt_attribution(payload, node, label));
    }
    let idx = target_dir.join("_index.md");
    fs::write(&idx, format!("{}\n", parts.join("\n\n"))).map_err(|e| e.to_string())?;
    Ok(idx)
}

fn clean_loc_label(loc: &str) -> String {
    static RE_P: OnceLock<Regex> = OnceLock::new();
    // replace leading `p` before digit or `.p` before digit
    let s = RE_P
        .get_or_init(|| Regex::new(r"(^|\.)p(\d)").unwrap())
        .replace_all(loc, "$1$2");
    to_deva_num(&s)
}

pub fn write_chunked_comm_dir(
    out_dir: &Path,
    node: &str,
    title: &str,
    label: &str,
    payload: &Value,
    chunk_size: usize,
    is_en: bool,
) -> Result<PathBuf, String> {
    write_root_index(
        out_dir,
        &[(node.to_string(), label.to_string(), payload.clone())],
        title,
    )?;
    let mut ps: Vec<(String, String)> = Vec::new();
    if let Some(arr) = payload.get("passages").and_then(|v| v.as_array()) {
        for p in arr {
            let raw = p.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw.is_empty() {
                continue;
            }
            let cleaned = if is_en {
                clean_en(raw).trim().to_string()
            } else {
                clean_sa_deva(raw)?.trim().to_string()
            };
            if !cleaned.is_empty() {
                let loc = match p.get("loc") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => String::new(),
                };
                ps.push((loc, cleaned));
            }
        }
    }
    for (idx_0, chunk) in ps.chunks(chunk_size.max(1)).enumerate() {
        let idx = idx_0 + 1;
        let lo_l = clean_loc_label(&chunk[0].0);
        let hi_l = clean_loc_label(&chunk[chunk.len() - 1].0);
        let idx2 = to_deva_num(&format!("{idx:02}"));
        let idx_d = to_deva_num(&idx.to_string());
        let ftitle = format!("{idx2} भागः {idx_d} ({lo_l}–{hi_l})");
        let ftitle_q = serde_json::to_string(&ftitle).map_err(|e| e.to_string())?;
        let body: String = chunk
            .iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let content = format!(
            "+++\ntitle = {ftitle_q}\nunicode_script = \"devanagari\"\n+++\n\n<details open><summary>{label}</summary>\n\n{body}\n</details>\n"
        );
        fs::write(out_dir.join(format!("{idx:02}.md")), content).map_err(|e| e.to_string())?;
    }
    Ok(out_dir.to_path_buf())
}

pub fn write_native_dir(
    out_dir: &Path,
    node: &str,
    title: &str,
    label: &str,
    payload: &Value,
    unicode_script: &str,
    chunk_size: usize,
) -> Result<PathBuf, String> {
    write_root_index(
        out_dir,
        &[(node.to_string(), label.to_string(), payload.clone())],
        title,
    )?;
    let mut ps: Vec<(String, String)> = Vec::new();
    if let Some(arr) = payload.get("passages").and_then(|v| v.as_array()) {
        for p in arr {
            let raw = p.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw.is_empty() {
                continue;
            }
            let cleaned = clean_native(raw).trim().to_string();
            if !cleaned.is_empty() {
                let loc = match p.get("loc") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => String::new(),
                };
                ps.push((loc, cleaned));
            }
        }
    }
    let script_q = serde_json::to_string(unicode_script).map_err(|e| e.to_string())?;
    for (idx_0, chunk) in ps.chunks(chunk_size.max(1)).enumerate() {
        let idx = idx_0 + 1;
        let lo_l = &chunk[0].0;
        let hi_l = &chunk[chunk.len() - 1].0;
        let ftitle = format!("{idx:02} Part {idx} ({lo_l}–{hi_l})");
        let ftitle_q = serde_json::to_string(&ftitle).map_err(|e| e.to_string())?;
        let body: String = chunk
            .iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let content = format!(
            "+++\ntitle = {ftitle_q}\nunicode_script = {script_q}\n+++\n\n<details open><summary>{label}</summary>\n\n{body}\n</details>\n"
        );
        fs::write(out_dir.join(format!("{idx:02}.md")), content).map_err(|e| e.to_string())?;
    }
    Ok(out_dir.to_path_buf())
}

#[allow(clippy::too_many_arguments)]
pub fn build_chunked_work_tree(
    work_dir: &Path,
    work_title: &str,
    root_node: &str,
    root_label: &str,
    root_payload: &Value,
    is_prakrit: bool,
    chunk_size: usize,
    chapter_word: &str,
    max_auto_chapters: usize,
) -> Result<AuditReportData, String> {
    let mut units: Vec<(String, String)> = Vec::new();
    if let Some(arr) = root_payload.get("passages").and_then(|v| v.as_array()) {
        for p in arr {
            let raw = p.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
            if raw.is_empty() {
                continue;
            }
            let cleaned = if is_prakrit {
                prakrit_deva(raw)?
            } else {
                let d = clean_sa_deva(raw)?;
                let lines: Vec<&str> = d.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                if lines.len() > 1 {
                    lines.join("  \n")
                } else {
                    d.trim().to_string()
                }
            };
            if !cleaned.trim().is_empty() {
                let loc = match p.get("loc") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => String::new(),
                };
                units.push((loc, cleaned.trim().to_string()));
            }
        }
    }
    fs::create_dir_all(work_dir).map_err(|e| e.to_string())?;
    let idx = work_dir.join("_index.md");
    if !idx.exists() {
        let tq = serde_json::to_string(work_title).map_err(|e| e.to_string())?;
        fs::write(&idx, format!("+++\ntitle = {tq}\nunicode_script = \"devanagari\"\n+++\n"))
            .map_err(|e| e.to_string())?;
    }
    let sp_dir = work_dir.join("sarva-prastutiH");
    write_root_index(
        &sp_dir,
        &[(root_node.to_string(), root_label.to_string(), root_payload.clone())],
        "+सर्व-प्रस्तुतिः",
    )?;
    let mut by_ch: BTreeMap<usize, Vec<(String, String)>> = BTreeMap::new();
    for (loc, mula) in &units {
        if let Some((c0, _)) = loc.split_once('.') {
            if let Ok(ch) = c0.parse::<usize>() {
                if ch > 0 {
                    by_ch.entry(ch).or_default().push((loc.clone(), mula.clone()));
                }
            }
        }
    }
    let ch_count: usize = by_ch.values().map(|v| v.len()).sum();
    if (2..=max_auto_chapters).contains(&by_ch.len()) && (ch_count as f64) >= (units.len() as f64) * 0.85 {
        for (ch, items) in by_ch {
            let ftitle = format!("{} {chapter_word} {}", to_deva_num(&format!("{ch:02}")), to_deva_num(&ch.to_string()));
            let tq = serde_json::to_string(&ftitle).map_err(|e| e.to_string())?;
            let mut parts = vec![format!("+++\ntitle = {tq}\nunicode_script = \"devanagari\"\n+++")];
            for (loc, mula) in items {
                parts.push(render_unit_core(&loc, &mula, &mula, &[], &[], Some(&to_deva_num(&loc))));
            }
            fs::write(sp_dir.join(format!("{ch:02}.md")), format!("{}\n", parts.join("\n\n"))).map_err(|e| e.to_string())?;
        }
    } else {
        for (idx0, chunk) in units.chunks(chunk_size.max(1)).enumerate() {
            let cnum = idx0 + 1;
            let lo = to_deva_num(&chunk[0].0);
            let hi = to_deva_num(&chunk[chunk.len() - 1].0);
            let ftitle = format!("{} भागः {} ({lo}–{hi})", to_deva_num(&format!("{cnum:02}")), to_deva_num(&cnum.to_string()));
            let tq = serde_json::to_string(&ftitle).map_err(|e| e.to_string())?;
            let mut parts = vec![format!("+++\ntitle = {tq}\nunicode_script = \"devanagari\"\n+++")];
            for (loc, mula) in chunk {
                parts.push(render_unit_core(loc, mula, mula, &[], &[], Some(&to_deva_num(loc))));
            }
            fs::write(sp_dir.join(format!("{cnum:02}.md")), format!("{}\n", parts.join("\n\n"))).map_err(|e| e.to_string())?;
        }
    }
    audit_markdown_tree(&sp_dir, false)
}

#[allow(dead_code)]
fn _unused_btree_marker(_: BTreeMap<String, String>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_sa_deva_and_ascii_fold() {
        assert_eq!(to_deva_num("1.23"), "१.२३");
        let out = sa_deva("dhvaniriti . 'apekṣate’ .. 1 .. ‘ayam pitā'").unwrap();
        assert!(out.contains('।'));
        assert!(out.contains("॥ १ ॥"));
        assert!(!out.contains("ऽअ"));

        let iast = "duḥkhatrayābhighātāj jijñāsā tadapaghātake hetau";
        let deva = "दुःख-त्रयाभिघाताज् +++(आध्यात्मिकादेः)+++ जिज्ञासा तदपघातके हेतौ";
        assert_eq!(norm_sa_ascii(iast), norm_sa_ascii(deva));
    }

    #[test]
    fn test_align_comm_entries_by_content() {
        let r_units = vec![
            ("1.1".to_string(), "पुरतः प्रसृतं पयोधिमम्बुदैः समाक्रान्तं विलोक्य चातकः".to_string()),
            ("1.2".to_string(), "अतिरिक्तः श्लोकः यस्य टीका नास्ति कदाचिदपि ग्रन्थे".to_string()),
            ("1.3".to_string(), "आपातमात्रमधुरं विषयं विहाय धीराः प्रयान्ति परमां गतिम्".to_string()),
            ("1.4".to_string(), "गङ्गातरङ्गकणशीकरशीतलानि विद्याधराध्युषितचारुशिलातलानि".to_string()),
        ];
        let c_entries = vec![
            ("1.0".to_string(), "अथ प्रणयप्रकाशः प्रारभ्यते गणेशाय नमः".to_string()),
            ("1.1".to_string(), "purataḥ prasṛtaṃ payodhim ambudaiḥ samākrāntam iti prathamaślokasya vyākhyā".to_string()),
            ("1.2".to_string(), "āpātamātramadhuraṃ viṣayaṃ vihāya dhīrāḥ prayānti iti dvitīyaślokārthaḥ".to_string()),
            ("1.3".to_string(), "gaṅgātaraṅgakaṇaśīkaraśītalāni vidyādharādhyuṣita iti tṛtīyasyārthaḥ".to_string()),
        ];
        let res = align_comm_entries_by_content(
            &r_units, &c_entries, 4, 0.30, 180, 12, 0.03, 8, 0.35, 6, 0.20, None, false,
        ).unwrap();
        assert_eq!(res.matches.len(), 3);
        assert_eq!(res.unmatched.len(), 1);
    }

    #[test]
    fn test_is_clean_payload() {
        let ok = json!({"passages": [{"loc": "1", "text": "hello"}]});
        let bad = json!({"passages": [{"loc": "1", "text": "Digitized by Google"}]});
        assert!(is_clean_payload(&ok, 25));
        assert!(!is_clean_payload(&bad, 25));
    }
}
