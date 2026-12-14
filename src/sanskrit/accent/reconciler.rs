//! Port of `doc_curation.sanskrit.accent.reconciler`.
//! Reconciles US-accented ``विश्वास-प्रस्तुतिः`` inline ``[[OLD|NEW]]`` suggestions
//! against ``पद-पाठः (यान्त्रिकः)`` blocks.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub const US_UDATTA: char = '\u{1CD3}'; // ᳓
pub const US_SVARITA: char = '\u{1CD9}'; // ᳙
pub const US_UDATTA_STR: &str = "\u{1CD3}";
pub const US_SVARITA_STR: &str = "\u{1CD9}";

fn dev_vowels() -> &'static HashSet<char> {
    static V: OnceLock<HashSet<char>> = OnceLock::new();
    V.get_or_init(|| "अआइईउऊऋॠऌॡएऐओऔ".chars().collect())
}

fn vowel_family(c: char) -> &'static str {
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

fn stop_norm(c: char) -> char {
    match c {
        'ख' => 'क', 'घ' => 'ग', 'छ' => 'च', 'झ' => 'ज', 'ठ' => 'ट', 'ढ' => 'ड',
        'ण' => 'न', 'ञ' => 'न', 'ङ' => 'न', 'थ' => 'त', 'ध' => 'द', 'फ' => 'प',
        'भ' => 'ब', 'श' => 'स', 'ष' => 'स', 'ळ' => 'ड',
        _ => c,
    }
}

fn same_onset_pairs() -> &'static HashSet<(&'static str, &'static str)> {
    static V: OnceLock<HashSet<(&'static str, &'static str)>> = OnceLock::new();
    V.get_or_init(|| {
        [
            ("स","च"),("च","स"),("द","न"),("द","ल"),("द","ज"),
            ("त","च"),("ग","क"),("ह","ग"),("ह","द"),("ह","ड"),("ह","ब"),
            ("त","ट"),("ट","त"),("थ","ठ"),("ठ","थ"),("द","ड"),("ड","द"),
            ("श","छ"),("छ","श"),
            ("सत","सट"),("सट","सत"),("त","सट"),("सट","त"),("त","सत"),("सत","त"),
            ("व","रव"),("रव","व"),("व","गव"),("गव","व"),
        ].into_iter().collect()
    })
}

fn compound_stop_voice_pairs() -> &'static HashSet<(&'static str, &'static str)> {
    static V: OnceLock<HashSet<(&'static str, &'static str)>> = OnceLock::new();
    V.get_or_init(|| [("त","द"),("द","त"),("प","ब"),("ब","प"),("ट","ड"),("ड","ट"),("क","ग")].into_iter().collect())
}

fn re_pp_header() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"^पद-पाठः \(यान्त्रिकः(?:\s*-\s*(?!\s*\d+/\d+\s*व्यत्यस्त-स्वराः)[^)]+?)?(?:\s*-\s*(\d+)/(\d+)\s*व्यत्यस्त-स्वराः)?\)$").unwrap())
}
fn re_pp_header_qual() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"^पद-पाठः \(यान्त्रिकः(?:\s*-\s*(?!\s*\d+/\d+\s*व्यत्यस्त-स्वराः)([^)]+?))?(?:\s*-\s*(\d+)/(\d+)\s*व्यत्यस्त-स्वराः)?\)$").unwrap())
}
fn re_vp_summary_tag() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s*\((?:स्वराः पूर्याः|यन्त्र-स्वरः|स्वराः व्यत्यस्ताः[^)]*|\d+/\d+\s*व्यत्यस्त-स्वराः)\)\s*").unwrap())
}
fn re_vp_vyat_summary() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\((\d+)/(\d+)\s*व्यत्यस्त-स्वराः\)").unwrap())
}
fn re_sug_span() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap())
}
fn re_comb_after_bold() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"\*\*([^\*\n]+)\*\*([\u0900-\u0903\u093a-\u093c\u093e-\u0957\u0962-\u0963\u1cd0-\u1cff]+)").unwrap())
}
fn re_trailing_sug_in_bold() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)^(.*)\[\[([^|\]]+)\|([^\]]+)\]\]$").unwrap())
}
fn re_piece_pat() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]|[\u0900-\u0963\u0969\u0971-\u097f\u1cd0-\u1cff\u0951\u0952\-ऽ]+").unwrap())
}
fn re_trailing_pp_comment() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:\s*\+\+\+.*?\+\+\+)+\s*$").unwrap())
}
fn re_inherited_pp_note() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^\(Non-differing pada-s from the almost identical ([^)]+)\)\s*$").unwrap())
}
fn re_non_deva() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[^\u0900-\u097f]").unwrap())
}
fn re_multi_cons() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(.)\1+").unwrap())
}
fn re_accent_marks() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u1cd0-\u1cf4\u1cf7-\u1cff\u0951\u0952]+").unwrap())
}
fn re_accent_strip() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u1cd0-\u1cf4\u1cf7-\u1cff\u0951\u0952]").unwrap())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadapathaItem {
    pub ar: String,
    pub r#ref: String,
    pub prov: String,
    pub vyat: bool,
    pub solid: bool,
}

pub fn clean_vs_summary(title: &str) -> String {
    let re = Regex::new(r"(?i)</?h\d+\b[^>]*>|\s*(?:\.\.\.|…)\{Loading\}(?:\.\.\.|…)").unwrap();
    re.replace_all(title, "").trim().to_string()
}

pub fn has_us_accents(text: &str) -> bool {
    text.contains(US_UDATTA) || text.contains(US_SVARITA)
}

pub fn sanitize_us_accents(text: &str) -> String {
    re_accent_marks().replace_all(text, |caps: &regex::Captures| {
        let mut seen: HashSet<char> = HashSet::new();
        let mut out = String::new();
        for ch in caps[0].chars() {
            if seen.insert(ch) { out.push(ch); }
        }
        out
    }).to_string()
}

pub fn bare_devanagari(text: &str) -> String {
    let norm = sanscript::accent::strip_accents(text)
        .replace('ᳵ', "ः").replace('ᳶ', "ः");
    re_non_deva().replace_all(&norm, "").to_string()
}

fn is_dev_vowel(c: char) -> bool { dev_vowels().contains(&c) }
fn is_dev_consonant(c: char) -> bool { ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ' }
fn is_vowel_sign(c: char) -> bool { matches!(c, '\u{093E}'..='\u{094C}' | '\u{0962}' | '\u{0963}' | '\u{0944}' | '\u{093A}'..='\u{093B}') }
fn is_accent_mark(c: char) -> bool { matches!(c, '\u{1CD0}'..='\u{1CF4}' | '\u{1CF7}'..='\u{1CFF}' | '\u{0951}' | '\u{0952}') }
fn is_combining_post(c: char) -> bool { is_vowel_sign(c) || is_accent_mark(c) || matches!(c, '\u{0900}'..='\u{0903}' | '\u{093C}') } // anusvara/candrabindu/visarga/nukta

fn matra_to_independent(c: char) -> Option<char> {
    match c {
        'ा' => Some('आ'), 'ि' => Some('इ'), 'ी' => Some('ई'), 'ु' => Some('उ'), 'ू' => Some('ऊ'),
        'ृ' => Some('ऋ'), 'ॄ' => Some('ॠ'), 'ॢ' => Some('ऌ'), 'ॣ' => Some('ॡ'),
        'े' => Some('ए'), 'ै' => Some('ऐ'), 'ो' => Some('ओ'), 'ौ' => Some('औ'),
        _ => None,
    }
}
fn independent_to_matra(c: char) -> Option<char> {
    match c {
        'आ' => Some('ा'), 'इ' => Some('ि'), 'ई' => Some('ी'), 'उ' => Some('ु'), 'ऊ' => Some('ू'),
        'ऋ' => Some('ृ'), 'ॠ' => Some('ॄ'), 'ऌ' => Some('ॢ'), 'ॡ' => Some('ॣ'),
        'ए' => Some('े'), 'ऐ' => Some('ै'), 'ओ' => Some('ो'), 'औ' => Some('ौ'),
        'अ' => None, // inherent
        _ => None,
    }
}

/// Approximate `indic_transliteration`'s `split_vyanjanas_and_svaras` for Devanagari.
/// Produces tokens where consonants are represented as `C्` and vowels as independent vowel chars
/// (with attached marks/signs), matching the Python behavior relied upon by this module.
pub fn split_vyanjanas_and_svaras(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if is_dev_consonant(c) {
            // consonant cluster: consume consonant + optional nukta + optional virama chains
            // but emit as `C्` tokens; if followed by matra/implicit vowel, emit vowel token.
            // Handle consonant+halant+consonant sequences.
            let mut j = i;
            // collect a consonant run
            let mut cons_run: Vec<char> = Vec::new();
            loop {
                if j >= chars.len() || !is_dev_consonant(chars[j]) { break; }
                cons_run.push(chars[j]);
                j += 1;
                // consume nukta
                while j < chars.len() && chars[j] == '\u{093C}' { j += 1; }
                // if virama follows, this consonant is halanta; continue to next consonant
                if j < chars.len() && chars[j] == '्' {
                    // emit this consonant as halanta token
                    let mut tok = String::new();
                    tok.push(cons_run.last().copied().unwrap());
                    tok.push('्');
                    out.push(tok);
                    cons_run.pop();
                    j += 1; // skip virama
                    // if next is not a consonant and not a vowel sign situation handled below, continue
                    if j < chars.len() && is_dev_consonant(chars[j]) {
                        continue;
                    } else {
                        // halanta at end or before non-consonant: done with this cluster
                        cons_run.clear();
                        break;
                    }
                } else {
                    // no virama: this consonant has an inherent/matra vowel; handle below
                    break;
                }
            }
            if !cons_run.is_empty() {
                // last consonant has a vowel (matra or inherent)
                let cons = *cons_run.last().unwrap();
                // emit consonant as halanta token
                let mut ctok = String::new();
                ctok.push(cons);
                ctok.push('्');
                out.push(ctok);
                // now emit vowel token
                if j < chars.len() {
                    if let Some(ind) = matra_to_independent(chars[j]) {
                        let mut vtok = String::new();
                        vtok.push(ind);
                        j += 1;
                        // consume following accent marks / anusvara / visarga / candrabindu that attach to vowel
                        while j < chars.len() && (is_accent_mark(chars[j]) || matches!(chars[j], '\u{0900}'..='\u{0903}')) {
                            vtok.push(chars[j]);
                            j += 1;
                        }
                        out.push(vtok);
                        i = j;
                        continue;
                    }
                }
                // inherent 'a' vowel
                let mut vtok = String::new();
                vtok.push('अ');
                // consume following accent marks / anusvara / visarga / candrabindu
                while j < chars.len() && (is_accent_mark(chars[j]) || matches!(chars[j], '\u{0900}'..='\u{0903}')) {
                    vtok.push(chars[j]);
                    j += 1;
                }
                // absorb trailing halanta-consonant + nasal sign (e.g. य्ँ in दानय्ँ) into this vowel token
                loop {
                    if j + 2 < chars.len() && is_dev_consonant(chars[j]) && chars[j+1] == '्' && matches!(chars[j+2], '\u{0901}'..='\u{0903}') {
                        // but only if this is not followed by a matra/real vowel continuation making it a real cluster
                        // pattern: cons + virama + candrabindu/anusvara/visarga, and next is not a vowel sign
                        let k = j + 3;
                        if k < chars.len() && (is_vowel_sign(chars[k]) || chars[k] == '्') {
                            break;
                        }
                        vtok.push(chars[j]); vtok.push(chars[j+1]); vtok.push(chars[j+2]);
                        j += 3;
                        continue;
                    }
                    break;
                }
                out.push(vtok);
                i = j;
                continue;
            }
            i = j;
            continue;
        } else if is_dev_vowel(c) {
            // independent vowel: consume attached marks/signs
            let mut vtok = String::new();
            vtok.push(c);
            i += 1;
            while i < chars.len() && (is_accent_mark(chars[i]) || matches!(chars[i], '\u{0900}'..='\u{0903}' | '\u{093C}') || is_vowel_sign(chars[i])) {
                // vowel signs after independent vowel are unusual but keep attached
                vtok.push(chars[i]);
                i += 1;
            }
            out.push(vtok);
            continue;
        } else if c == 'ऽ' {
            out.push("ऽ".to_string());
            i += 1;
            continue;
        } else if is_accent_mark(c) || matches!(c, '\u{0900}'..='\u{0903}') {
            // stray combining mark: attach to previous token if any
            if let Some(last) = out.last_mut() {
                last.push(c);
            } else {
                out.push(c.to_string());
            }
            i += 1;
            continue;
        } else {
            out.push(c.to_string());
            i += 1;
        }
    }
    out
}

/// Join tokens produced by `split_vyanjanas_and_svaras` back into Devanagari text.
/// Mirrors `SCHEME.join_strings`.
pub fn join_strings(tokens: &[String]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        let chars: Vec<char> = tok.chars().collect();
        if chars.is_empty() { i += 1; continue; }
        // consonant+virama token
        if chars.len() >= 2 && chars.last() == Some(&'्') && is_dev_consonant(chars[0]) {
            // look ahead: if next is a vowel token, merge
            if i + 1 < tokens.len() {
                let next: Vec<char> = tokens[i + 1].chars().collect();
                if !next.is_empty() && is_dev_vowel(next[0]) {
                    // emit consonant (without virama)
                    out.push(chars[0]);
                    // emit matra or inherent
                    let v = next[0];
                    if v != 'अ' {
                        if let Some(m) = independent_to_matra(v) { out.push(m); }
                        else { out.push(v); }
                    }
                    // emit rest of vowel token (marks, anusvara etc)
                    for &ch in &next[1..] { out.push(ch); }
                    i += 2;
                    continue;
                }
            }
            // no following vowel: emit consonant+virama as-is
            out.push_str(tok);
            i += 1;
            continue;
        }
        // independent vowel token
        if is_dev_vowel(chars[0]) {
            out.push_str(tok);
            i += 1;
            continue;
        }
        // other
        out.push_str(tok);
        i += 1;
    }
    out
}

pub fn syllables_with_marks(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let clean = sanitize_us_accents(text).replace('-', "");
    let lets = split_vyanjanas_and_svaras(&clean);
    let mut keys: Vec<(String, String)> = Vec::new();
    let mut mks: Vec<String> = Vec::new();
    let mut onset = String::new();
    for lt in lets {
        if lt.is_empty() { continue; }
        let first = lt.chars().next().unwrap();
        if is_dev_vowel(first) {
            let v0 = sanscript::accent::strip_accents(&lt).chars().next().unwrap_or(first);
            let vf = vowel_family(v0).to_string();
            let mk = if lt.contains(US_SVARITA) { "S".to_string() } else if lt.contains(US_UDATTA) { "U".to_string() } else { String::new() };
            let mut c_norm: String = onset.chars().map(stop_norm).collect();
            // collapse geminates
            let mut collapsed = String::new();
            let mut prev: Option<char> = None;
            for ch in c_norm.chars() {
                if Some(ch) == prev { continue; }
                collapsed.push(ch);
                prev = Some(ch);
            }
            keys.push((collapsed, vf));
            mks.push(mk);
            onset.clear();
        } else {
            // consonant token: collect consonant chars
            for ch in lt.chars() {
                if ('\u{0915}'..='\u{0939}').contains(&ch) || ch == 'ळ' { onset.push(ch); }
            }
        }
    }
    (keys, mks)
}

pub fn apply_marks_to_token(tok: &str, new_marks: &[String]) -> Result<String, String> {
    let clean0 = sanitize_us_accents(tok);
    // Protect virāma + independent-vowel hiatus (e.g. `र्ऋ` in नाभिर्ऋतस्य) via ZWNJ sentinel.
    let re_virama_vowel = Regex::new(r"्([अआइईउऊऋॠऌॡएऐओऔ])").unwrap();
    let clean = re_virama_vowel.replace_all(&clean0, "्\u{200C}$1").to_string();
    let lets = split_vyanjanas_and_svaras(&clean);
    let mut out: Vec<String> = Vec::new();
    let mut si: usize = 0;
    for lt in lets {
        if lt.is_empty() { continue; }
        let first = lt.chars().next().unwrap();
        if is_dev_vowel(first) && si < new_marks.len() {
            let base: String = lt.chars().filter(|c| !is_accent_mark(*c)).collect();
            let mk = &new_marks[si];
            let mut s = base;
            if mk == "U" { s.push(US_UDATTA); }
            else if mk == "S" { s.push(US_SVARITA); }
            out.push(s);
            si += 1;
        } else {
            out.push(lt);
        }
    }
    if si != new_marks.len() {
        return Err(format!("Syllable count mismatch for {:?}: {} != {}", tok, si, new_marks.len()));
    }
    let mut res = join_strings(&out);
    // Keep ZWNJ if original had it; else strip
    if !tok.contains('\u{200C}') {
        res = res.replace('\u{200C}', "");
    }
    let bare_res = bare_devanagari(&res);
    let bare_tok = bare_devanagari(tok);
    if bare_res != bare_tok {
        return Err(format!("Bare Devanagari drifted for {:?} -> {:?}", tok, res));
    }
    Ok(res)
}

pub fn is_solid_provenance(prov: &str) -> bool {
    let prov_n = prov.replace("पा\u{0966}", "पा॰");
    for c in ["*TS*","*RV*","*TB*","*AV*","*VS-M*","*VS-K*","*VS*","*KS*","*MS*","*ŚB*","*SB-M*","*SB-K*","*TK*","*Macdonell*","*Lanman*"] {
        if prov_n.contains(c) { return true; }
    }
    for r in [
        "पा॰ २.४.","पा॰ ३.१.","पा॰ ३.२.","पा॰ ३.३.","पा॰ ३.४.","पा॰ ४.१.","पा॰ ४.२.","पा॰ ४.३.","पा॰ ४.४.",
        "पा॰ ५.१.","पा॰ ५.२.","पा॰ ५.३.","पा॰ ५.४.","पा॰ ६.१.१६","पा॰ ६.१.१७","पा॰ ६.१.१८","पा॰ ६.१.१९",
        "पा॰ ६.१.२०","पा॰ ६.१.२००","पा॰ ६.१.२१","पा॰ ६.१.२२","पा॰ ६.२.","पा॰ ६.४.","पा॰ ८.१.२८",
        "पा॰ ८.१.१८","पा॰ ८.१.३","पा॰ ८.१.१९","पा॰ ८.१.३०","पा॰ ८.१.५९","पा॰ ८.१.६३","पा॰ ८.१.६५",
        "पा॰ ८.१.७०","पा॰ ८.१.७१","पा॰ ८.१.७२",
    ] {
        if prov_n.contains(r) { return true; }
    }
    if prov_n.contains("पा॰ ६.१.१५८") && !prov_n.contains("अनाम्नातम्") { return true; }
    if (prov_n.contains("पा॰ ८.१.६६") || prov_n.contains("पा॰ ८.१.३४")) && ["अनेकोदात्त","अनुदात्त-दोषः","यद्वृत्तान्नित्यम्","हि च","*TS*","*RV*","*TB*","*TK*","पा॰ ३.","पा॰ ६."].iter().any(|x| prov_n.contains(x)) {
        return true;
    }
    false
}

pub fn get_inherited_padapatha_source(pp_body: &str) -> Option<String> {
    re_inherited_pp_note().captures(pp_body).map(|c| c.get(1).unwrap().as_str().trim().to_string())
}

pub fn split_padapatha_line_comment(line: &str) -> (String, String) {
    if let Some(m) = re_trailing_pp_comment().find(line) {
        (line[..m.start()].trim_end().to_string(), line[m.start()..].to_string())
    } else {
        (line.to_string(), String::new())
    }
}

pub fn parse_padapatha_header(header: &str) -> (Option<String>, i32, Option<i32>) {
    let h = header.trim();
    if let Ok(Some(m)) = re_pp_header_qual().captures(h) {
        let qual = m.get(1).map(|x| x.as_str().trim().to_string());
        let n_v = m.get(2).and_then(|x| x.as_str().parse::<i32>().ok()).unwrap_or(0);
        let p_t = m.get(3).and_then(|x| x.as_str().parse::<i32>().ok());
        (qual, n_v, p_t)
    } else {
        (None, 0, None)
    }
}

pub fn parse_padapatha_items(pp_body: &str) -> Vec<PadapathaItem> {
    let inh_src = get_inherited_padapatha_source(pp_body);
    let mut items: Vec<PadapathaItem> = Vec::new();
    let re_arr = Regex::new(r"^-\s+(.*?)\s+→\s+\*\*(.*?)\*\*\s+\((.*)\)$").unwrap();
    let re_pl = Regex::new(r"^-\s+([^\s(]+)\s+\((.*)\)$").unwrap();
    for raw_line in pp_body.lines() {
        if !raw_line.starts_with("- ") { continue; }
        let (line, _) = split_padapatha_line_comment(raw_line);
        if let Some(c) = re_arr.captures(&line) {
            let ar = c.get(1).unwrap().as_str().trim().to_string();
            let r = c.get(2).unwrap().as_str().trim().to_string();
            let prov = c.get(3).unwrap().as_str().trim().to_string();
            let solid = is_solid_provenance(&prov) && r != "?";
            items.push(PadapathaItem { ar, r#ref: r, prov, vyat: true, solid });
        } else if let Some(c) = re_pl.captures(&line) {
            let p = c.get(1).unwrap().as_str().trim().to_string();
            let prov = c.get(2).unwrap().as_str().trim().to_string();
            let solid = is_solid_provenance(&prov);
            items.push(PadapathaItem { ar: p.clone(), r#ref: p, prov, vyat: false, solid });
        } else {
            let p = line[2..].split(" (").next().unwrap_or(&line[2..]).trim().to_string();
            if let Some(ref src) = inh_src {
                items.push(PadapathaItem { ar: p.clone(), r#ref: p, prov: format!("from {}", src), vyat: false, solid: true });
            } else {
                items.push(PadapathaItem { ar: p.clone(), r#ref: p, prov: String::new(), vyat: false, solid: false });
            }
        }
    }
    items
}

pub fn format_padapatha_summary(n_vyat: i32, p_total: i32, shAkha_label: Option<&str>) -> String {
    let prefix = if let Some(s) = shAkha_label { format!("पद-पाठः (यान्त्रिकः - {}", s) } else { "पद-पाठः (यान्त्रिकः".to_string() };
    if n_vyat > 0 { format!("{} - {}/{} व्यत्यस्त-स्वराः)", prefix, n_vyat, p_total) } else { format!("{})", prefix) }
}

pub fn format_filled_vp_summary(orig_summary: &str, n_vyat: i32, p_total: i32, mula_has_accents: bool) -> String {
    let base0 = re_vp_summary_tag().replace_all(orig_summary, "").trim().to_string();
    let base = Regex::new(r"\s{2,}").unwrap().replace_all(&base0, " ").trim().to_string();
    let base = if base.is_empty() { "विश्वास-प्रस्तुतिः".to_string() } else { base };
    if !mula_has_accents { return format!("{} (यन्त्र-स्वरः)", base); }
    if n_vyat > 0 && p_total > 0 { return format!("{} ({}/{} व्यत्यस्त-स्वराः)", base, n_vyat, p_total); }
    base
}

pub fn format_suggested_vp_summary(orig_summary: &str, n_vyat: i32, p_total: i32) -> String {
    format_filled_vp_summary(orig_summary, n_vyat, p_total, true)
}

fn same_onset(c1: &str, c2: &str) -> bool {
    if c1 == c2 { return true; }
    if c1.is_empty() || c2.is_empty() { return false; }
    let l1 = c1.chars().last().unwrap();
    let l2 = c2.chars().last().unwrap();
    if l1 == l2 { return true; }
    if same_onset_pairs().contains(&(c1, c2)) { return true; }
    // check last-char pair
    let s1 = l1.to_string();
    let s2 = l2.to_string();
    same_onset_pairs().contains(&(s1.as_str(), s2.as_str()))
}

pub(crate) fn no_punct_between(vp_work: &str, a_end: usize, b_start: usize) -> bool {
    let gap = &vp_work[a_end.min(vp_work.len())..b_start.min(vp_work.len())];
    // remove +++...+++ editorial notes
    let re_note = Regex::new(r"(?s)\+\+\+.*?\+\+\+").unwrap();
    let gap_clean = re_note.replace_all(gap, "");
    !Regex::new(r"[,;।॥?!\|०-९\d]").unwrap().is_match(&gap_clean)
}

pub fn unwrap_stale_suggestions(vp_body: &str, items: &[PadapathaItem], extra_invalid_olds: &HashSet<String>) -> (String, Vec<String>) {
    let mut logs: Vec<String> = Vec::new();
    let re = re_sug_span();
    let mut out = String::new();
    let mut last = 0;
    for caps in re.captures_iter(vp_body) {
        let m = caps.get(0).unwrap();
        out.push_str(&vp_body[last..m.start()]);
        let o = caps.get(1).unwrap().as_str();
        let n = caps.get(2).unwrap().as_str();
        let full = m.as_str();
        let mut replaced = false;
        if has_us_accents(o) && has_us_accents(n) || (has_us_accents(&(o.to_string()+n)) && bare_devanagari(o) == bare_devanagari(n)) {
            let ob = bare_devanagari(o);
            if extra_invalid_olds.contains(o) {
                let still_vyat = items.iter().any(|it| it.vyat && bare_devanagari(&it.ar) == ob && it.r#ref == n);
                if !still_vyat {
                    logs.push(format!("REMOVE_BOGUS_SUG: [[{}|{}]]", o, n));
                    out.push_str(o);
                    replaced = true;
                }
            }
            if !replaced {
                let matching: Vec<&PadapathaItem> = items.iter().filter(|it| bare_devanagari(&it.ar) == ob).collect();
                if matching.len() > 1 && matching.iter().any(|it| !it.vyat) {
                    logs.push(format!("UNWRAP_AMBIG_MULTI_FOR_REALIGN: [[{}|{}]]", o, n));
                    out.push_str(o);
                    replaced = true;
                }
            }
        }
        if !replaced { out.push_str(full); }
        last = m.end();
    }
    out.push_str(&vp_body[last..]);
    (out, logs)
}

#[derive(Clone, Debug)]
pub struct VpPiece {
    pub start: usize,
    pub end: usize,
    pub old: String,
    pub new: String,
    pub is_sug: bool,
    pub bold: bool,
    pub keys: Vec<(String,String)>,
    pub old_mks: Vec<String>,
    pub new_mks: Vec<String>,
    pub avagraha_after: HashSet<usize>,
    pub ends_semi: bool,
    pub prev_yan_onset: Option<String>,
    pub prev_ends_semi: bool,
}

fn is_deva_word_char(c: char) -> bool {
    ('\u{0900}'..='\u{0963}').contains(&c) || c == '\u{0969}' || ('\u{0971}'..='\u{097F}').contains(&c) || ('\u{1CD0}'..='\u{1CFF}').contains(&c) || c == '\u{0951}' || c == '\u{0952}' || c == '-' || c == 'ऽ'
}

pub fn extract_vp_pieces(vp_work: &str) -> Vec<VpPiece> {
    // mask +++...+++ and [[???]] / [[!!!]] 
    let mut chars: Vec<char> = vp_work.chars().collect();
    // build byte-to-char index mapping is hard; work in char indices by reconstructing
    // Easier: work on byte offsets via regex on the original string.
    let mut masked = vp_work.to_string();
    let re_mask = Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\[(?:\?+|!+)\]\]").unwrap();
    masked = re_mask.replace_all(&masked, |caps: &regex::Captures| " ".repeat(caps[0].chars().count())).to_string();
    // But masking by char count into a byte string is wrong if multibyte. Instead build masked by bytes.
    let mut masked_bytes = vp_work.as_bytes().to_vec();
    for caps in re_mask.captures_iter(vp_work) {
        let m = caps.get(0).unwrap();
        for b in &mut masked_bytes[m.start()..m.end()] { *b = b' '; }
    }
    let masked = String::from_utf8_lossy(&masked_bytes).to_string();

    // bold spans
    let re_bold = Regex::new(r"\*\*([^\*\n]+)\*\*").unwrap();
    let bold_spans: Vec<(usize, usize)> = re_bold.captures_iter(vp_work).filter_map(|c| c.get(1).map(|m| (m.start(), m.end()))).collect();

    let mut vp_pieces: Vec<VpPiece> = Vec::new();
    let mut pending_yan: Option<(usize, String)> = None; // (end, c_norm)
    let re_piece = re_piece_pat();
    for caps in re_piece.captures_iter(&masked) {
        let m = caps.get(0).unwrap();
        let s = m.start();
        let e = m.end();
        let (o, n, is_sug) = if let (Some(g1), Some(g2)) = (caps.get(1), caps.get(2)) {
            (g1.as_str().to_string(), g2.as_str().to_string(), true)
        } else {
            (m.as_str().to_string(), m.as_str().to_string(), false)
        };
        if !Regex::new(r"[\u0905-\u0939]").unwrap().is_match(&o) { continue; }
        let (ks, old_mks) = syllables_with_marks(&o);
        let (_, new_mks) = syllables_with_marks(&n);
        if ks.is_empty() {
            if !is_sug && (o.ends_with("य्") || o.ends_with("व्") || o.ends_with("र्") || o.ends_with("ल्")) {
                let cons: String = o.chars().filter(|c| ('\u{0915}'..='\u{0939}').contains(c)).collect();
                let cons_stem = Regex::new(r"[यवरल]$").unwrap().replace(&cons, "").to_string();
                let mut c_norm: String = cons_stem.chars().map(stop_norm).collect();
                // collapse
                let mut collapsed = String::new();
                let mut prev: Option<char> = None;
                for ch in c_norm.chars() { if Some(ch)==prev { continue; } collapsed.push(ch); prev=Some(ch); }
                pending_yan = Some((e, collapsed));
            } else {
                pending_yan = None;
            }
            continue;
        }
        if new_mks.len() != ks.len() { pending_yan = None; continue; }
        let mut prev_yan_onset: Option<String> = None;
        if let Some((py_end, ref py_norm)) = pending_yan.clone() {
            if ks[0].0.is_empty() && no_punct_between(vp_work, py_end, s) {
                prev_yan_onset = Some(py_norm.clone());
            }
        }
        pending_yan = None;
        let mut avagraha_after: HashSet<usize> = HashSet::new();
        let mut let_si: usize = 0;
        for lt in split_vyanjanas_and_svaras(&sanitize_us_accents(&o)) {
            if lt.is_empty() { continue; }
            let first = lt.chars().next().unwrap();
            if is_dev_vowel(first) {
                let_si += 1;
            } else if lt == "ऽ" && let_si > 0 {
                avagraha_after.insert(let_si - 1);
            }
        }
        let prev_ends_semi = if let Some(last) = vp_pieces.last() {
            last.ends_semi && ks[0].0.is_empty() && no_punct_between(vp_work, last.end, s)
        } else { false };
        let ends_semi = o.ends_with("य्") || o.ends_with("व्") || o.ends_with("र्") || o.ends_with("ल्");
        let bold = bold_spans.iter().any(|(ba,bb)| *ba <= s && e <= *bb);
        vp_pieces.push(VpPiece {
            start:s, end:e, old:o, new:n, is_sug, bold,
            keys: ks, old_mks, new_mks, avagraha_after, ends_semi, prev_yan_onset, prev_ends_semi,
        });
    }
    vp_pieces
}

pub fn flatten_pp_syllables(items: &[PadapathaItem]) -> (Vec<(String,String)>, Vec<(usize,usize)>, Vec<String>, Vec<String>) {
    let mut pp_keys: Vec<(String,String)> = Vec::new();
    let mut pp_meta: Vec<(usize,usize)> = Vec::new();
    let mut pp_refs: Vec<String> = Vec::new();
    let mut pp_ars: Vec<String> = Vec::new();
    for (ii, it) in items.iter().enumerate() {
        let use_ref = if it.r#ref == "?" { it.ar.clone() } else { it.r#ref.clone() };
        let (ks_r, mks_r) = syllables_with_marks(&use_ref);
        let (_, mks_a) = syllables_with_marks(&it.ar);
        let mut mks_a2 = mks_a;
        if mks_a2.len() != ks_r.len() { mks_a2 = vec![String::new(); ks_r.len()]; }
        for (si, ((kv, mkr), mka)) in ks_r.into_iter().zip(mks_r.into_iter()).zip(mks_a2.into_iter()).enumerate() {
            pp_keys.push(kv);
            pp_meta.push((ii, si));
            pp_refs.push(mkr);
            pp_ars.push(mka);
        }
    }
    (pp_keys, pp_meta, pp_refs, pp_ars)
}

#[derive(Clone, Debug)]
struct Op { tag: &'static str, i1: usize, i2: usize, j1: usize, j2: usize }

fn get_opcodes(a: &[(String,String)], b: &[(String,String)]) -> Vec<Op> {
    // Simple SequenceMatcher-like opcodes using LCS. Sufficient for small sequences.
    let n = a.len(); let m = b.len();
    // build matching blocks via greedy LCS (like difflib's approach simplified)
    // Use DP table for LCS then backtrack to produce opcodes.
    // For typical sizes (<300) O(n*m) is fine.
    let mut dp = vec![vec![0i32; m+1]; n+1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if a[i] == b[j] { dp[i][j] = dp[i+1][j+1] + 1; }
            else { dp[i][j] = dp[i+1][j].max(dp[i][j+1]); }
        }
    }
    let mut ops: Vec<Op> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let mut cur: Option<Op> = None;
    let mut push = |op: Op, cur: &mut Option<Op>, ops: &mut Vec<Op>| {
        if let Some(c) = cur.as_mut() {
            if c.tag == op.tag && c.i2 == op.i1 && c.j2 == op.j1 {
                c.i2 = op.i2; c.j2 = op.j2; return;
            }
            ops.push(c.clone());
        }
        *cur = Some(op);
    };
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            let op = Op{tag:"equal", i1:i,i2:i+1,j1:j,j2:j+1};
            push(op, &mut cur, &mut ops);
            i+=1; j+=1;
        } else if j < m && (i == n || dp[i][j+1] >= dp[i+1][j]) {
            let op = Op{tag:"insert", i1:i,i2:i,j1:j,j2:j+1};
            push(op, &mut cur, &mut ops);
            j+=1;
        } else if i < n {
            let op = Op{tag:"delete", i1:i,i2:i+1,j1:j,j2:j};
            push(op, &mut cur, &mut ops);
            i+=1;
        }
    }
    if let Some(c) = cur { ops.push(c); }
    // merge adjacent delete+insert into replace
    let mut merged: Vec<Op> = Vec::new();
    let mut k = 0;
    while k < ops.len() {
        if k+1 < ops.len() && ops[k].tag=="delete" && ops[k+1].tag=="insert" && ops[k].i2==ops[k+1].i1 && ops[k].j2==ops[k+1].j1 {
            merged.push(Op{tag:"replace", i1:ops[k].i1,i2:ops[k].i2,j1:ops[k].j1,j2:ops[k+1].j2});
            k+=2;
        } else if k+1 < ops.len() && ops[k].tag=="insert" && ops[k+1].tag=="delete" && ops[k].i2==ops[k+1].i1 && ops[k].j2==ops[k+1].j1 {
            merged.push(Op{tag:"replace", i1:ops[k+1].i1,i2:ops[k+1].i2,j1:ops[k].j1,j2:ops[k].j2});
            k+=2;
        } else {
            merged.push(ops[k].clone()); k+=1;
        }
    }
    merged
}

pub fn pp_member_starts(items: &[PadapathaItem]) -> HashSet<usize> {
    let mut starts: HashSet<usize> = HashSet::new();
    let mut idx: usize = 0;
    for it in items {
        let use_ref = if it.r#ref == "?" { it.ar.clone() } else { it.r#ref.clone() };
        starts.insert(idx);
        if use_ref.contains('-') {
            let mut offset: usize = 0;
            for part in use_ref.split('-') {
                let (ks, _) = syllables_with_marks(part);
                let n_part = ks.len();
                if n_part > 0 { starts.insert(idx + offset); offset += n_part; }
            }
        }
        idx += syllables_with_marks(&use_ref).0.len();
    }
    starts
}

fn refine_opcodes(mut ops: Vec<Op>, pp_keys: &[(String,String)], pp_meta: &[(usize,usize)], vp_keys: &[(String,String)]) -> Vec<Op> {
    // 1. Prevent deleted onsetless word from stealing identical vowel of next word.
    let mut idx = 0isize;
    // work on mutable vec by index
    let mut i = 0usize;
    while i + 2 < ops.len() {
        let (t1,t2,t3) = (ops[i].tag, ops[i+1].tag, ops[i+2].tag);
        if t1=="equal" && t2=="delete" && t3=="equal" {
            let (mut i1o, mut i2o, mut j1o, mut j2o) = (ops[i].i1, ops[i].i2, ops[i].j1, ops[i].j2);
            let (mut d1, mut d2) = (ops[i+1].i1, ops[i+1].i2);
            let (mut e1, e2, mut ej1, ej2) = (ops[i+2].i1, ops[i+2].i2, ops[i+2].j1, ops[i+2].j2);
            if i2o>i1o && d2>d1 && e1==d2 {
                while i2o>i1o && d2>d1 && pp_keys[i2o-1].0.is_empty() && pp_keys[i2o-1]==pp_keys[d2-1] && pp_meta[d2-1].0 == pp_meta[d2].0 {
                    i2o-=1; d2-=1; j2o-=1; e1-=1; ej1-=1;
                }
                ops[i].i2=i2o; ops[i].j2=j2o;
                ops[i+1].i1=i2o; ops[i+1].i2=d2; ops[i+1].j1=j2o; ops[i+1].j2=j2o;
                ops[i+2].i1=e1; ops[i+2].j1=ej1;
            }
        }
        i+=1;
    }

    // 2. Repair yaṇ sandhi emitted as insert(1), equal(k), delete(>=2).
    let mut refined: Vec<Op> = Vec::new();
    let mut k = 0usize;
    while k < ops.len() {
        if k+2 < ops.len() {
            let (o1,o2,o3) = (&ops[k], &ops[k+1], &ops[k+2]);
            if o1.tag=="insert" && o2.tag=="equal" && o3.tag=="delete"
                && (o1.j2-o1.j1)==1 && (o3.i2-o2.i1) >= (o2.i2-o2.i1)+2
                && pp_keys[o3.i2 - (o2.i2-o2.i1) .. o3.i2] == vp_keys[o2.j1 .. o2.j2] {
                let eq_len = o2.i2-o2.i1;
                let mid_p = o3.i2 - eq_len;
                refined.push(Op{tag:"replace", i1:o2.i1, i2:mid_p, j1:o1.j1, j2:o1.j2});
                refined.push(Op{tag:"equal", i1:mid_p, i2:o3.i2, j1:o2.j1, j2:o2.j2});
                k+=3; continue;
            }
        }
        refined.push(ops[k].clone());
        k+=1;
    }

    // 3. coalesce impossible pp<vp ops
    let is_short_pp = |op: &Op, pp_len: usize, vp_len: usize| -> bool {
        if op.tag=="insert" && ((op.i1==0 && op.j1==0) || (op.i2==pp_len && op.j2==vp_len)) { return false; }
        (op.tag=="insert" || op.tag=="replace") && (op.i2 as isize - op.i1 as isize) < (op.j2 as isize - op.j1 as isize)
    };
    let pp_len = pp_keys.len(); let vp_len = vp_keys.len();
    for allow_leftward in [false, true] {
        let mut changed = true;
        while changed {
            changed = false;
            let mut merged: Vec<Op> = Vec::new();
            let mut i2i = 0usize;
            while i2i < refined.len() {
                let r = &refined;
                if i2i+2 < r.len() && is_short_pp(&r[i2i], pp_len, vp_len) && r[i2i+1].tag=="equal" && ["delete","replace","insert"].contains(&r[i2i+2].tag)
                    && (r[i2i+2].i2 as isize - r[i2i].i1 as isize) <= 160 && (r[i2i+2].j2 as isize - r[i2i].j1 as isize) <= 160 {
                    merged.push(Op{tag:"replace", i1:r[i2i].i1, i2:r[i2i+2].i2, j1:r[i2i].j1, j2:r[i2i+2].j2});
                    i2i+=3; changed=true;
                } else if allow_leftward && i2i+2 < r.len() && ["delete","replace"].contains(&r[i2i].tag) && (r[i2i].i2 as isize - r[i2i].i1 as isize) > (r[i2i].j2 as isize - r[i2i].j1 as isize)
                    && r[i2i+1].tag=="equal" && is_short_pp(&r[i2i+2], pp_len, vp_len)
                    && (r[i2i+2].i2 as isize - r[i2i].i1 as isize) <= 160 && (r[i2i+2].j2 as isize - r[i2i].j1 as isize) <= 160 {
                    merged.push(Op{tag:"replace", i1:r[i2i].i1, i2:r[i2i+2].i2, j1:r[i2i].j1, j2:r[i2i+2].j2});
                    i2i+=3; changed=true;
                } else if i2i+1 < r.len() && is_short_pp(&r[i2i], pp_len, vp_len) && ["delete","replace","insert"].contains(&r[i2i+1].tag) {
                    merged.push(Op{tag:"replace", i1:r[i2i].i1, i2:r[i2i+1].i2, j1:r[i2i].j1, j2:r[i2i+1].j2});
                    i2i+=2; changed=true;
                } else if allow_leftward && i2i+1 < r.len() && ["delete","replace"].contains(&r[i2i].tag) && is_short_pp(&r[i2i+1], pp_len, vp_len) {
                    merged.push(Op{tag:"replace", i1:r[i2i].i1, i2:r[i2i+1].i2, j1:r[i2i].j1, j2:r[i2i+1].j2});
                    i2i+=2; changed=true;
                } else if allow_leftward && i2i+2 < r.len()
                    && r[i2i].tag=="replace"
                    && (r[i2i].i2 - r[i2i].i1) >= 2
                    && (r[i2i].i2 - r[i2i].i1) == (r[i2i].j2 - r[i2i].j1)
                    && r[i2i+1].tag=="equal" && (r[i2i+1].i2 - r[i2i+1].i1) == 1
                    && ["delete","replace","insert"].contains(&r[i2i+2].tag)
                    && (r[i2i+2].i2 as isize - r[i2i+2].i1 as isize) != (r[i2i+2].j2 as isize - r[i2i+2].j1 as isize)
                    && (r[i2i+2].i2 - r[i2i].i1) <= 160 && (r[i2i+2].j2 - r[i2i].j1) <= 160
                    && (0..(r[i2i].i2 - r[i2i].i1)).any(|o| !same_onset(&pp_keys[r[i2i].i1 + o].0, &vp_keys[r[i2i].j1 + o].0))
                {
                    merged.push(Op{tag:"replace", i1:r[i2i].i1, i2:r[i2i+2].i2, j1:r[i2i].j1, j2:r[i2i+2].j2});
                    i2i+=3; changed=true;
                } else if allow_leftward && i2i+2 < r.len()
                    && ["delete","replace","insert"].contains(&r[i2i].tag)
                    && (r[i2i].i2 as isize - r[i2i].i1 as isize) != (r[i2i].j2 as isize - r[i2i].j1 as isize)
                    && r[i2i+1].tag=="equal" && (r[i2i+1].i2 - r[i2i+1].i1) == 1
                    && r[i2i+2].tag=="replace"
                    && (r[i2i+2].i2 - r[i2i+2].i1) == (r[i2i+2].j2 - r[i2i+2].j1)
                    && (r[i2i+2].i2 - r[i2i].i1) <= 160 && (r[i2i+2].j2 - r[i2i].j1) <= 160
                    && (
                        ((r[i2i+2].i2 - r[i2i+2].i1) >= 2 && (0..(r[i2i+2].i2 - r[i2i+2].i1)).any(|o| !same_onset(&pp_keys[r[i2i+2].i1 + o].0, &vp_keys[r[i2i+2].j1 + o].0)))
                        || ((r[i2i+2].i2 - r[i2i+2].i1) == 1
                            && r[i2i].tag=="replace" && (r[i2i].i2 - r[i2i].i1) == 2 && (r[i2i].j2 - r[i2i].j1) == 1
                            && ["ai","au"].contains(&pp_keys[r[i2i].i1].1.as_str())
                            && pp_keys[r[i2i].i1 + 1].0.is_empty()
                            && vp_keys[r[i2i+1].j1].0 == if pp_keys[r[i2i].i1].1 == "ai" { "य" } else { "व" }
                            && pp_keys[r[i2i+2].i1].0.is_empty()
                            && !vp_keys[r[i2i+2].j1].0.is_empty())
                    )
                {
                    merged.push(Op{tag:"replace", i1:r[i2i].i1, i2:r[i2i+2].i2, j1:r[i2i].j1, j2:r[i2i+2].j2});
                    i2i+=3; changed=true;
                } else {
                    merged.push(r[i2i].clone()); i2i+=1;
                }
            }
            refined = merged;
        }
    }
    refined
}

pub fn merged_valid_marks(pp_refs: &[String], pp_keys: &[(String,String)], pc: &VpPiece, vsi: usize, s1: usize, s2: usize, next_starts_av: bool, allow_8_2_6_ekadesha_svarita: bool, prefer_8_2_6_svarita: bool, is_pAdAdi_s2: bool, extra_prev: &[usize]) -> (HashSet<String>, String) {
    let mut r1 = pp_refs[s1].clone();
    let r2 = pp_refs[s2].clone();
    if !extra_prev.is_empty() {
        let mut acc_mk = pp_refs[extra_prev[0]].clone();
        let mut acc_v = pp_keys[extra_prev[0]].1.clone();
        let has_semi = pc.keys[vsi].0.chars().any(|c| matches!(c,'य'|'व'|'र'|'ल')) || (vsi==0 && (pc.prev_yan_onset.is_some() || pc.prev_ends_semi));
        let mut seq: Vec<usize> = extra_prev[1..].to_vec();
        seq.push(s1);
        for sn in seq {
            let rn = pp_refs[sn].clone();
            if acc_mk=="U" && rn.is_empty() && ["i","u","r","l"].contains(&acc_v.as_str()) && pp_keys[sn].0.is_empty() && has_semi {
                acc_mk = "S".to_string();
            } else if acc_mk=="U" || rn=="U" { acc_mk="U".to_string(); }
            else if acc_mk=="S" || rn=="S" { acc_mk="S".to_string(); }
            else { acc_mk=String::new(); }
            acc_v = pp_keys[sn].1.clone();
        }
        r1 = acc_mk;
    }
    let is_av_b = pc.avagraha_after.contains(&vsi) || (vsi == pc.keys.len().saturating_sub(1) && next_starts_av);
    let is_abhinihita = is_av_b && ["e","o"].contains(&pc.keys[vsi].1.as_str()) && pp_keys[s2].0.is_empty() && pp_keys[s2].1 == "a";
    let is_yan_merge = ["i","u","r","l"].contains(&pp_keys[s1].1.as_str()) && pp_keys[s2].0.is_empty() && (
        (pc.keys[vsi].0.chars().count() > pp_keys[s1].0.chars().count() && pc.keys[vsi].0.chars().any(|c| matches!(c,'य'|'व'|'र'|'ल')))
        || (vsi==0 && (pc.prev_yan_onset.is_some() || pc.prev_ends_semi))
    );
    if r1=="U" && r2.is_empty() && is_yan_merge { return (["S".to_string()].into_iter().collect(), "S".to_string()); }
    if r1=="U" && r2.is_empty() && is_abhinihita { return (["S".to_string(),"U".to_string()].into_iter().collect(), "S".to_string()); }
    if allow_8_2_6_ekadesha_svarita && r1=="U" && r2.is_empty() && is_pAdAdi_s2 && pp_keys[s2].0.is_empty() {
        let pref = if prefer_8_2_6_svarita {"S"} else {"U"};
        return (["S".to_string(),"U".to_string()].into_iter().collect(), pref.to_string());
    }
    if allow_8_2_6_ekadesha_svarita && is_abhinihita && r1.is_empty() && r2=="U" {
        let pref = if prefer_8_2_6_svarita {"S"} else {"U"};
        return (["S".to_string(),"U".to_string()].into_iter().collect(), pref.to_string());
    }
    if r1=="U" || r2=="U" {
        if r2.is_empty() && is_yan_merge { return (["U".to_string(),"S".to_string()].into_iter().collect(), "U".to_string()); }
        return (["U".to_string()].into_iter().collect(), "U".to_string());
    }
    if r1=="S" || r2=="S" { return (["S".to_string()].into_iter().collect(), "S".to_string()); }
    ( [String::new()].into_iter().collect(), String::new() )
}

pub(crate) fn skip_elided_avagraha_lead(pc: &VpPiece, it: &PadapathaItem, si: usize, vsi: usize) -> bool {
    let old = &pc.old;
    if !(vsi==0 && old.starts_with('ऽ') && si==0) { return false; }
    let chars: Vec<char> = old.chars().collect();
    if chars.len() > 1 && is_dev_vowel(chars[1]) { return false; }
    true
}

fn align_replace_span(
    vp_work: &str,
    vp_pieces: &[VpPiece],
    pp_keys: &[(String, String)],
    pp_meta: &[(usize, usize)],
    vp_keys: &[(String, String)],
    vp_meta: &[(usize, usize)],
    member_starts: &HashSet<usize>,
    i1: usize,
    i2: usize,
    j1: usize,
    j2: usize,
) -> Option<(HashMap<usize, usize>, Vec<Vec<usize>>)> {
    #[derive(Clone)]
    enum Act {
        Map(usize, usize),
        Merge(Vec<usize>),
    }
    let mut memo: HashMap<(usize, usize), Option<(i32, Vec<Act>)>> = HashMap::new();

    fn solve(
        p: usize,
        v: usize,
        vp_work: &str,
        vp_pieces: &[VpPiece],
        pp_keys: &[(String, String)],
        pp_meta: &[(usize, usize)],
        vp_keys: &[(String, String)],
        vp_meta: &[(usize, usize)],
        member_starts: &HashSet<usize>,
        i1: usize,
        i2: usize,
        j1: usize,
        j2: usize,
        memo: &mut HashMap<(usize, usize), Option<(i32, Vec<Act>)>>,
    ) -> Option<(i32, Vec<Act>)> {
        if p == i2 && v == j2 {
            return Some((0, Vec::new()));
        }
        if let Some(cached) = memo.get(&(p, v)) {
            return cached.clone();
        }
        let mut best: Option<(i32, Vec<Act>)> = None;
        let consider = |best: &mut Option<(i32, Vec<Act>)>, delta: i32, act: Act, sub: Option<(i32, Vec<Act>)>| {
            if let Some((sc, mut rest)) = sub {
                let mut acts = vec![act];
                acts.append(&mut rest);
                let cand = (delta + sc, acts);
                if best.as_ref().map_or(true, |b| cand.0 > b.0) {
                    *best = Some(cand);
                }
            }
        };

        // 1. Leading 1->0 or 2->0 left-merge onto j1 - 1
        if p == i1
            && v == j1
            && i1 > 0
            && j1 > 0
            && pp_keys[i1].0.is_empty()
            && (pp_meta[i1].1 == 0 || member_starts.contains(&i1))
            && !((i2 - i1) == 2 && (j2 - j1) == 1 && pp_keys[i1 + 1].0.is_empty() && !vp_keys[j1].0.is_empty())
        {
            let mut ok_gap = true;
            if j1 < vp_meta.len() {
                let pi_prev = vp_meta[j1 - 1].0;
                let pi_cur = vp_meta[j1].0;
                ok_gap = pi_prev == pi_cur || no_punct_between(vp_work, vp_pieces[pi_prev].end, vp_pieces[pi_cur].start);
            }
            if ok_gap {
                let sub1 = solve(p + 1, v, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, memo);
                consider(&mut best, 3, Act::Merge(vec![i1 - 1, i1, j1 - 1]), sub1);
                if i1 + 1 < i2 && pp_keys[i1 + 1].0.is_empty() && (pp_meta[i1 + 1].1 == 0 || member_starts.contains(&(i1 + 1))) {
                    let sub2 = solve(p + 2, v, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, memo);
                    consider(&mut best, 3, Act::Merge(vec![i1 - 1, i1, i1 + 1, j1 - 1]), sub2);
                }
            }
        }

        // 2. Trailing 1->0 right-merge of i2 - 1 with i2 onto j2
        if p + 1 == i2 && v == j2 && j2 < vp_meta.len() && i2 < pp_keys.len() {
            let next_prev_yan = if vp_meta[j2].1 == 0 { vp_pieces[vp_meta[j2].0].prev_yan_onset.as_deref() } else { None };
            if let Some(npy) = next_prev_yan {
                if ["i", "u", "r", "l"].contains(&pp_keys[p].1.as_str())
                    && pp_keys[i2].0.is_empty()
                    && same_onset(&pp_keys[p].0, npy)
                {
                    let sub = solve(i2, j2, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, memo);
                    consider(&mut best, 3, Act::Merge(vec![p, i2, j2]), sub);
                }
            } else if pp_keys[p].0.is_empty() && pp_keys[i2].0.is_empty() && same_onset(&pp_keys[p].0, &vp_keys[j2].0) {
                let sub = solve(i2, j2, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, memo);
                consider(&mut best, 3, Act::Merge(vec![p, i2, j2]), sub);
            }
        }

        // 3. 1->1 syllable correspondence
        if p < i2 && v < j2 {
            let same_on = same_onset(&pp_keys[p].0, &vp_keys[v].0);
            let resyl_ok = v > 0
                && vp_meta[v - 1].0 == vp_meta[v].0
                && !vp_keys[v].0.is_empty()
                && (((pp_meta[p].1 == 0 || member_starts.contains(&p))
                    && ((pp_keys[p].0.is_empty()
                        && (pp_keys[p].1 == vp_keys[v].1 || (pp_keys[p].1 == "a" && ["o", "e"].contains(&vp_keys[v].1.as_str()))))
                        || (!pp_keys[p].0.is_empty()
                            && vp_keys[v].0.ends_with(&pp_keys[p].0)
                            && (pp_keys[p].1 == vp_keys[v].1 || (pp_keys[p].1 == "a" && ["o", "e"].contains(&vp_keys[v].1.as_str()))))))
                    || (p > 0 && pp_keys[p - 1].1 == "r" && vp_keys[v].0 == format!("र{}", pp_keys[p].0) && pp_keys[p].1 == vp_keys[v].1)
                    || (member_starts.contains(&p)
                        && compound_stop_voice_pairs().contains(&(pp_keys[p].0.as_str(), vp_keys[v].0.as_str()))
                        && pp_keys[p].1 == vp_keys[v].1));
            if same_on || resyl_ok {
                let sc = if pp_keys[p] == vp_keys[v] { 4 } else if pp_keys[p].1 == vp_keys[v].1 { 3 } else { 2 };
                let sub = solve(p + 1, v + 1, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, memo);
                consider(&mut best, sc, Act::Map(p, v), sub);
            }
        }

        // 4. 2->1 sandhi coalescence
        let nu_vai_merge = p + 1 < i2 && v < j2 && pp_keys[p].0 == "न" && pp_keys[p].1 == "u" && pp_keys[p + 1].0 == "व" && vp_keys[v].0 == "नव";
        if p + 1 < i2 && v < j2 && (pp_keys[p + 1].0.is_empty() || nu_vai_merge) {
            let same_on = (same_onset(&pp_keys[p].0, &vp_keys[v].0) && !["ai", "au"].contains(&pp_keys[p].1.as_str())) || nu_vai_merge;
            let stripped_vp_on = Regex::new(r"[यवरल]+$").unwrap().replace(&vp_keys[v].0, "").to_string();
            let yan_ok = ["i", "u", "r", "l"].contains(&pp_keys[p].1.as_str())
                && (vp_keys[v].0.contains(&pp_keys[p].0) || same_onset(&pp_keys[p].0, &stripped_vp_on))
                && vp_keys[v].0.chars().any(|c| matches!(c, 'य' | 'व' | 'र' | 'ल'));
            let resyl_merge = pp_keys[p].0.is_empty()
                && (pp_meta[p].1 == 0 || member_starts.contains(&p))
                && v > 0
                && vp_meta[v - 1].0 == vp_meta[v].0
                && !vp_keys[v].0.is_empty();
            let prev_yan = if vp_meta[v].1 == 0 { vp_pieces[vp_meta[v].0].prev_yan_onset.as_deref() } else { None };
            let spaced_yan = prev_yan.map_or(false, |py| ["i", "u", "r", "l"].contains(&pp_keys[p].1.as_str()) && same_onset(&pp_keys[p].0, py));
            if same_on || yan_ok || resyl_merge || spaced_yan {
                let sc_m = if same_on || yan_ok || spaced_yan { 4 } else { 3 };
                let sub = solve(p + 2, v + 1, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, memo);
                consider(&mut best, sc_m, Act::Merge(vec![p, p + 1, v]), sub);
            }
        }

        // 5. 3->1 double coalescence
        if p + 2 < i2 && v < j2 && pp_keys[p + 1].0.is_empty() && pp_keys[p + 2].0.is_empty() {
            let stripped_vp_on = Regex::new(r"[यवरल]+$").unwrap().replace(&vp_keys[v].0, "").to_string();
            let yan3 = ["i", "u", "r", "l"].contains(&pp_keys[p].1.as_str())
                && (vp_keys[v].0.contains(&pp_keys[p].0) || same_onset(&pp_keys[p].0, &stripped_vp_on))
                && vp_keys[v].0.chars().any(|c| matches!(c, 'य' | 'व' | 'र' | 'ल'));
            let vow3 = pp_keys[p].1 == "a"
                && same_onset(&pp_keys[p].0, &vp_keys[v].0)
                && pp_keys[p + 1].1 == "a"
                && (pp_keys[p + 2].1 == "a"
                    || (["i", "e", "ai"].contains(&pp_keys[p + 2].1.as_str()) && ["e", "ai"].contains(&vp_keys[v].1.as_str()))
                    || (["u", "o", "au"].contains(&pp_keys[p + 2].1.as_str()) && ["o", "au"].contains(&vp_keys[v].1.as_str()))
                    || (pp_keys[p + 2].1 == "r" && ["a", "r"].contains(&vp_keys[v].1.as_str())));
            if yan3 || vow3 {
                let sub = solve(p + 3, v + 1, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, memo);
                consider(&mut best, 4, Act::Merge(vec![p, p + 1, p + 2, v]), sub);
            }
        }

        memo.insert((p, v), best.clone());
        best
    }

    let (_, acts) = solve(i1, j1, vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2, &mut memo)?;
    let mut local_map = HashMap::new();
    let mut local_merges = Vec::new();
    for act in acts {
        match act {
            Act::Map(pi, vi) => { local_map.insert(pi, vi); }
            Act::Merge(tup) => { local_merges.push(tup); }
        }
    }
    Some((local_map, local_merges))
}

pub fn map_pp_to_vp_syllables(vp_work: &str, vp_pieces: &[VpPiece], pp_keys: &[(String,String)], pp_meta: &[(usize,usize)], vp_keys: &[(String,String)], vp_meta: &[(usize,usize)], member_starts: &HashSet<usize>) -> Vec<Vec<Vec<Vec<usize>>>> {
    let ops = refine_opcodes(get_opcodes(pp_keys, vp_keys), pp_keys, pp_meta, vp_keys);
    let mut pp_to_vp: HashMap<usize, usize> = HashMap::new();
    let mut merged_pp_pairs: Vec<Vec<usize>> = Vec::new(); // last element is vs index, preceding are pp indices

    for op in &ops {
        let (tag,i1,i2,j1,j2) = (op.tag, op.i1, op.i2, op.j1, op.j2);
        if tag == "equal" {
            for o in 0..(i2-i1) { pp_to_vp.insert(i1+o, j1+o); }
        } else if tag == "replace" {
            let before_cnt = pp_to_vp.len() + merged_pp_pairs.len();
            if (i2-i1) == (j2-j1) {
                for o in 0..(i2-i1) {
                    let p_idx=i1+o; let v_idx=j1+o;
                    let resyl_ok = pp_keys[p_idx].1 == vp_keys[v_idx].1 && v_idx>0 && vp_meta[v_idx-1].0 == vp_meta[v_idx].0 && !vp_keys[v_idx].0.is_empty() && (
                        ((pp_meta[p_idx].1==0 || member_starts.contains(&p_idx)) && (pp_keys[p_idx].0.is_empty() || vp_keys[v_idx].0.ends_with(&pp_keys[p_idx].0)))
                        || (p_idx>0 && pp_keys[p_idx-1].1=="r" && vp_keys[v_idx].0 == format!("र{}", pp_keys[p_idx].0))
                        || (member_starts.contains(&p_idx) && compound_stop_voice_pairs().contains(&(pp_keys[p_idx].0.as_str(), vp_keys[v_idx].0.as_str())))
                    );
                    if same_onset(&pp_keys[p_idx].0, &vp_keys[v_idx].0) || resyl_ok {
                        pp_to_vp.insert(p_idx, v_idx);
                    }
                }
            } else if (i2-i1)==3 && (j2-j1)==1 && i1>0 && j1>0 && pp_keys[i1].0.is_empty() && (pp_meta[i1].1==0 || member_starts.contains(&i1)) && pp_keys[i1+2].0.is_empty() && same_onset(&pp_keys[i1+1].0, &vp_keys[j1].0) {
                merged_pp_pairs.push(vec![i1-1, i1, j1-1]);
                if ["e","o"].contains(&pp_keys[i1+1].1.as_str()) && vp_keys[j1].1=="a" && j1+1 < vp_keys.len() && vp_keys[j1+1].0.is_empty() && i1+3 < pp_keys.len() && pp_keys[i1+3].0.is_empty() {
                    pp_to_vp.insert(i1+1, j1);
                    merged_pp_pairs.push(vec![i1+2, i1+3, j1+1]);
                } else {
                    merged_pp_pairs.push(vec![i1+1, i1+2, j1]);
                }
            } else if (i2-i1)==2 && (j2-j1)==1 {
                let next_prev_yan = if j1+1 < vp_meta.len() && vp_meta[j1+1].1==0 { vp_pieces[vp_meta[j1+1].0].prev_yan_onset.clone() } else { None };
                if let Some(ref ny) = next_prev_yan {
                    if i1+2 < pp_keys.len() && same_onset(&pp_keys[i1].0, &vp_keys[j1].0) && ["i","u","r","l"].contains(&pp_keys[i1+1].1.as_str()) && pp_keys[i1+2].0.is_empty() && same_onset(&pp_keys[i1+1].0, ny) {
                        pp_to_vp.insert(i1, j1);
                        merged_pp_pairs.push(vec![i1+1, i1+2, j1+1]);
                    } else if pp_keys[i1+1].0 != "" {
                        // fallthrough below
                        if pp_keys[i1].0 == "न" && pp_keys[i1].1=="u" && pp_keys[i1+1].0=="व" && vp_keys[j1].0=="नव" {
                            merged_pp_pairs.push(vec![i1, i1+1, j1]);
                        } else if pp_keys[i1].0.is_empty() && same_onset(&pp_keys[i1+1].0, &vp_keys[j1].0) {
                            pp_to_vp.insert(i1+1, j1);
                            if i1>0 && j1>0 && (pp_meta[i1].1==0 || member_starts.contains(&i1)) {
                                let (pi_prev,_) = vp_meta[j1-1]; let (pi_cur,_) = vp_meta[j1];
                                if pi_prev==pi_cur || no_punct_between(vp_work, vp_pieces[pi_prev].end, vp_pieces[pi_cur].start) {
                                    merged_pp_pairs.push(vec![i1-1, i1, j1-1]);
                                }
                            }
                        } else if same_onset(&pp_keys[i1].0, &vp_keys[j1].0) {
                            pp_to_vp.insert(i1, j1);
                        }
                    } else if ["e","o"].contains(&pp_keys[i1].1.as_str()) && vp_keys[j1].1=="a" && same_onset(&pp_keys[i1].0, &vp_keys[j1].0) && j1+1 < vp_keys.len() && vp_keys[j1+1].0.is_empty() {
                        pp_to_vp.insert(i1, j1);
                        if i1+2 < pp_keys.len() && pp_keys[i1+2].0.is_empty() { merged_pp_pairs.push(vec![i1+1, i1+2, j1+1]); }
                    } else if pp_keys[i1+1].0.is_empty() && (same_onset(&pp_keys[i1].0, &vp_keys[j1].0) || (["i","u","r"].contains(&pp_keys[i1].1.as_str()) && (vp_keys[j1].0.contains(&pp_keys[i1].0) || same_onset(&pp_keys[i1].0, &Regex::new(r"[यवरल]+$").unwrap().replace(&vp_keys[j1].0, ""))) && vp_keys[j1].0.chars().any(|c| matches!(c,'य'|'व'|'र')))) {
                        merged_pp_pairs.push(vec![i1, i1+1, j1]);
                    }
                } else if pp_keys[i1+1].0 != "" {
                    if pp_keys[i1].0 == "न" && pp_keys[i1].1=="u" && pp_keys[i1+1].0=="व" && vp_keys[j1].0=="नव" {
                        merged_pp_pairs.push(vec![i1, i1+1, j1]);
                    } else if pp_keys[i1].0.is_empty() && same_onset(&pp_keys[i1+1].0, &vp_keys[j1].0) {
                        pp_to_vp.insert(i1+1, j1);
                        if i1>0 && j1>0 && (pp_meta[i1].1==0 || member_starts.contains(&i1)) {
                            let (pi_prev,_) = vp_meta[j1-1]; let (pi_cur,_) = vp_meta[j1];
                            if pi_prev==pi_cur || no_punct_between(vp_work, vp_pieces[pi_prev].end, vp_pieces[pi_cur].start) {
                                merged_pp_pairs.push(vec![i1-1, i1, j1-1]);
                            }
                        }
                    } else if same_onset(&pp_keys[i1].0, &vp_keys[j1].0) {
                        pp_to_vp.insert(i1, j1);
                    }
                } else if ["e","o"].contains(&pp_keys[i1].1.as_str()) && vp_keys[j1].1=="a" && same_onset(&pp_keys[i1].0, &vp_keys[j1].0) && j1+1 < vp_keys.len() && vp_keys[j1+1].0.is_empty() {
                    pp_to_vp.insert(i1, j1);
                    if i1+2 < pp_keys.len() && pp_keys[i1+2].0.is_empty() { merged_pp_pairs.push(vec![i1+1, i1+2, j1+1]); }
                } else if pp_keys[i1+1].0.is_empty() && (same_onset(&pp_keys[i1].0, &vp_keys[j1].0) || (["i","u","r"].contains(&pp_keys[i1].1.as_str()) && (vp_keys[j1].0.contains(&pp_keys[i1].0) || same_onset(&pp_keys[i1].0, &Regex::new(r"[यवरल]+$").unwrap().replace(&vp_keys[j1].0, ""))) && vp_keys[j1].0.chars().any(|c| matches!(c,'य'|'व'|'र')))) {
                    merged_pp_pairs.push(vec![i1, i1+1, j1]);
                }
            } else if (i2-i1)==3 && (j2-j1)==2 {
                if same_onset(&pp_keys[i1].0, &vp_keys[j1].0) && pp_keys[i1+2].0.is_empty() && same_onset(&pp_keys[i1+1].0, &vp_keys[j1+1].0) {
                    pp_to_vp.insert(i1, j1);
                    merged_pp_pairs.push(vec![i1+1, i1+2, j1+1]);
                } else if pp_keys[i1+1].0.is_empty() && same_onset(&pp_keys[i1].0, &vp_keys[j1].0) && same_onset(&pp_keys[i1+2].0, &vp_keys[j1+1].0) {
                    merged_pp_pairs.push(vec![i1, i1+1, j1]);
                    pp_to_vp.insert(i1+2, j1+1);
                }
            }
            // Full DP fallback mirroring Python `_align_replace_span`.
            if pp_to_vp.len() + merged_pp_pairs.len() == before_cnt {
                if let Some((local_map, local_merges)) = align_replace_span(
                    vp_work, vp_pieces, pp_keys, pp_meta, vp_keys, vp_meta, member_starts, i1, i2, j1, j2
                ) {
                    for (k, v) in local_map { pp_to_vp.insert(k, v); }
                    merged_pp_pairs.extend(local_merges);
                }
            }
        } else if tag=="delete" {
            if (i2-i1)==1 {
                let next_is_av = j1 < vp_meta.len() && vp_pieces[vp_meta[j1].0].old.starts_with('ऽ');
                let prev_yan = if j1 < vp_meta.len() && vp_meta[j1].1==0 { vp_pieces[vp_meta[j1].0].prev_yan_onset.clone() } else { None };
                let can_spaced_yan = prev_yan.is_some() && i1+1 < pp_keys.len() && ["i","u","r","l"].contains(&pp_keys[i1].1.as_str()) && pp_keys[i1+1].0.is_empty() && same_onset(&pp_keys[i1].0, prev_yan.as_ref().unwrap());
                let can_ends_semi_yan = j1>0 && j1 < vp_meta.len() && vp_meta[j1].1==0 && vp_pieces[vp_meta[j1-1].0].ends_semi && no_punct_between(vp_work, vp_pieces[vp_meta[j1-1].0].end, vp_pieces[vp_meta[j1].0].start) && i1+1 < pp_keys.len() && ["i","u","r","l"].contains(&pp_keys[i1].1.as_str()) && pp_keys[i1+1].0.is_empty() && vp_keys[j1].0.is_empty();
                let can_right = j1 < vp_keys.len() && i1+1 < pp_keys.len() && pp_keys[i1].0.is_empty() && pp_keys[i1+1].0.is_empty() && same_onset(&pp_keys[i1].0, &vp_keys[j1].0);
                let mut can_left = j1>0 && (pp_meta[i1].1==0 || member_starts.contains(&i1)) && pp_keys[i1].0.is_empty();
                if can_left && j1 < vp_meta.len() {
                    let (pi_l,_) = vp_meta[j1-1]; let (pi_r,_) = vp_meta[j1];
                    if pi_l != pi_r && !no_punct_between(vp_work, vp_pieces[pi_l].end, vp_pieces[pi_r].start) { can_left=false; }
                }
                let across_vp_space = j1>0 && j1 < vp_meta.len() && vp_meta[j1-1].0 != vp_meta[j1].0;
                if can_spaced_yan || can_ends_semi_yan { merged_pp_pairs.push(vec![i1, i1+1, j1]); }
                else if next_is_av && can_left { merged_pp_pairs.push(vec![i1-1, i1, j1-1]); }
                else if can_right && (across_vp_space || !can_left) { merged_pp_pairs.push(vec![i1, i1+1, j1]); }
                else if can_left { merged_pp_pairs.push(vec![i1-1, i1, j1-1]); }
                else if can_right { merged_pp_pairs.push(vec![i1, i1+1, j1]); }
            } else if (i2-i1) >= 2 {
                let can_right_tail = j1 < vp_keys.len() && i2 < pp_keys.len() && pp_keys[i2-1].0.is_empty() && pp_keys[i2].0.is_empty() && same_onset(&pp_keys[i2-1].0, &vp_keys[j1].0);
                let all_del_vowel_starts = (i1..i2).all(|k| pp_keys[k].0.is_empty() && (pp_meta[k].1==0 || member_starts.contains(&k)));
                let mut did_multi_left = false;
                if !can_right_tail && all_del_vowel_starts && i1>0 && j1>0 {
                    let (prev_pi, prev_vsi) = vp_meta[j1-1];
                    let same_piece = j1 < vp_meta.len() && vp_meta[j1].0 == prev_pi;
                    let prev_has_av = vp_pieces[prev_pi].avagraha_after.contains(&prev_vsi);
                    let next_is_av = j1 < vp_meta.len() && vp_pieces[vp_meta[j1].0].old.starts_with('ऽ') && no_punct_between(vp_work, vp_pieces[prev_pi].end, vp_pieces[vp_meta[j1].0].start);
                    if same_piece || prev_has_av || next_is_av {
                        let mut v = (i1-1..i2).collect::<Vec<usize>>(); v.push(j1-1);
                        merged_pp_pairs.push(v);
                        did_multi_left = true;
                    }
                }
                if !did_multi_left {
                    if pp_keys[i1].0.is_empty() && (pp_meta[i1].1==0 || member_starts.contains(&i1)) && i1>0 && j1>0 {
                        if vp_pieces[vp_meta[j1-1].0].ends_semi {
                            merged_pp_pairs.push(vec![i1-1, i1, j1-1]);
                        }
                    }
                    if can_right_tail {
                        merged_pp_pairs.push(vec![i2-1, i2, j1]);
                    }
                }
            }
        }
    }

    // build sources per vp syllable
    let mut pc_syl_sources: Vec<Vec<Vec<Vec<usize>>>> = vp_pieces.iter().map(|pc| vec![Vec::new(); pc.keys.len()]).collect();
    let mut merged_at_vs: HashSet<usize> = HashSet::new();
    for tup in &merged_pp_pairs {
        if tup.len() < 3 { continue; }
        let vs = *tup.last().unwrap();
        let srcs_p: Vec<usize> = tup[..tup.len()-1].to_vec();
        if srcs_p.iter().all(|s| *s < pp_meta.len()) && vs < vp_meta.len() {
            let (pi, vsi) = vp_meta[vs];
            merged_at_vs.insert(vs);
            pc_syl_sources[pi][vsi].push(srcs_p);
        }
    }
    for (pp_si, vs) in &pp_to_vp {
        if merged_at_vs.contains(vs) { continue; }
        if *vs < vp_meta.len() {
            let (pi, vsi) = vp_meta[*vs];
            pc_syl_sources[pi][vsi].push(vec![*pp_si]);
        }
    }
    pc_syl_sources
}

pub fn normalize_vp_bolding_splits(vp_text: &str) -> (String, Vec<String>) {
    let mut logs: Vec<String> = Vec::new();
    let re = re_comb_after_bold();
    // fancy_regex replace_all with closure is a bit different; do manual loop
    let mut out = String::new();
    let mut last = 0usize;
    let mut it = re.captures_iter(vp_text);
    while let Some(Ok(caps)) = it.next() {
        let m = caps.get(0).unwrap();
        out.push_str(&vp_text[last..m.start()]);
        let inner = caps.get(1).unwrap().as_str();
        let trailing = caps.get(2).unwrap().as_str();
        let rep = if let Some(ms) = re_trailing_sug_in_bold().captures(inner) {
            let prefix = ms.get(1).unwrap().as_str();
            let old_tok = ms.get(2).unwrap().as_str();
            let new_tok = ms.get(3).unwrap().as_str();
            let merged_old = sanitize_us_accents(&(old_tok.to_string() + trailing));
            let rep = if merged_old == sanitize_us_accents(new_tok) {
                format!("**{}{}**", prefix, merged_old)
            } else {
                format!("**{}[[{}|{}]]**", prefix, merged_old, new_tok)
            };
            logs.push(format!("FIX_BOLD_SUG_SPLIT: {} -> {}", m.as_str(), rep));
            rep
        } else {
            let rep = format!("**{}{}**", inner, trailing);
            logs.push(format!("FIX_BOLD_COMB_SPLIT: {} -> {}", m.as_str(), rep));
            rep
        };
        out.push_str(&rep);
        last = m.end();
    }
    out.push_str(&vp_text[last..]);
    (out, logs)
}

pub fn reconcile_vp_suggestions(vp_body: &str, items: &[PadapathaItem], extra_invalid_olds: &HashSet<String>, allow_8_2_6_ekadesha_svarita: bool, prefer_8_2_6_svarita: bool) -> (String, Vec<String>) {
    let mut logs: Vec<String> = Vec::new();
    let (vp_work0, bold_logs) = normalize_vp_bolding_splits(vp_body);
    logs.extend(bold_logs);
    let (mut vp_work, unwrap_logs) = unwrap_stale_suggestions(&vp_work0, items, extra_invalid_olds);
    logs.extend(unwrap_logs);

    let vp_pieces = extract_vp_pieces(&vp_work);
    if vp_pieces.is_empty() || items.is_empty() { return (vp_work, logs); }

    let (pp_keys, pp_meta, pp_refs, pp_ars) = flatten_pp_syllables(items);
    let mut vp_keys: Vec<(String,String)> = Vec::new();
    let mut vp_meta: Vec<(usize,usize)> = Vec::new();
    for (pi, pc) in vp_pieces.iter().enumerate() {
        for si in 0..pc.keys.len() { vp_keys.push(pc.keys[si].clone()); vp_meta.push((pi, si)); }
    }
    let pc_syl_sources = map_pp_to_vp_syllables(&vp_work, &vp_pieces, &pp_keys, &pp_meta, &vp_keys, &vp_meta, &pp_member_starts(items));

    let mut edits: Vec<(usize,usize,String,String,bool,String,String)> = Vec::new(); // start,end,old_span,rep,is_b,kind,rsn
    for (pi, pc) in vp_pieces.iter().enumerate() {
        let next_starts_av = if pi+1 < vp_pieces.len() { vp_pieces[pi+1].old.starts_with('ऽ') && no_punct_between(&vp_work, pc.end, vp_pieces[pi+1].start) } else { false };
        if !pc.is_sug {
            // mapped items check
            let mut mapped_items: HashSet<usize> = HashSet::new();
            for srcs in &pc_syl_sources[pi] { if !srcs.is_empty() { for psi in &srcs[0] { mapped_items.insert(pp_meta[*psi].0); } } }
            if mapped_items.len()==1 && !pc.old.starts_with('ऽ') {
                let ii_only = *mapped_items.iter().next().unwrap();
                let ref_only = if items[ii_only].r#ref == "?" { items[ii_only].ar.clone() } else { items[ii_only].r#ref.clone() };
                let (exp_ks, _) = syllables_with_marks(&ref_only);
                let exp_n = exp_ks.len();
                let cov_n: usize = pc_syl_sources[pi].iter().filter(|s| !s.is_empty()).map(|s| s[0].len()).sum();
                if cov_n < exp_n {
                    let adj_prev = pi>0 && no_punct_between(&vp_work, vp_pieces[pi-1].end, pc.start) && pc_syl_sources[pi-1].iter().any(|srcs| !srcs.is_empty() && srcs[0].iter().any(|psi| pp_meta[*psi].0==ii_only));
                    let adj_next = pi+1 < vp_pieces.len() && no_punct_between(&vp_work, pc.end, vp_pieces[pi+1].start) && pc_syl_sources[pi+1].iter().any(|srcs| !srcs.is_empty() && srcs[0].iter().any(|psi| pp_meta[*psi].0==ii_only));
                    if !(adj_prev || adj_next) { continue; }
                }
            }
            // reconcile plain piece
            let mut target_mks = pc.old_mks.clone();
            let mut reasons: Vec<String> = Vec::new();
            let mut single_item_full = false;
            let mapped_ids: HashSet<usize> = pc_syl_sources[pi].iter().filter(|s| !s.is_empty()).flat_map(|s| s[0].iter().map(|psi| pp_meta[*psi].0)).collect();
            if mapped_ids.len()==1 && pc_syl_sources[pi].iter().all(|s| !s.is_empty()) {
                let only_ii = *mapped_ids.iter().next().unwrap();
                let expected_n = syllables_with_marks(&items[only_ii].r#ref).0.len();
                let sum_n: usize = pc_syl_sources[pi].iter().map(|s| s[0].len()).sum();
                if sum_n == expected_n { single_item_full = true; }
            }
            for (vsi, srcs) in pc_syl_sources[pi].iter().enumerate() {
                if srcs.is_empty() { continue; }
                let vp_mk = pc.old_mks[vsi].clone();
                let src = &srcs[0];
                if src.len()==1 {
                    let pp_si = src[0]; let (ii, si) = pp_meta[pp_si]; let it = &items[ii];
                    if skip_elided_avagraha_lead(pc, it, si, vsi) { continue; }
                    let ok = it.solid && (it.vyat || single_item_full || pc_syl_sources[pi].len() == syllables_with_marks(&it.r#ref).0.len());
                    if !ok { continue; }
                    let ref_mk = &pp_refs[pp_si]; let ar_mk = &pp_ars[pp_si];
                    if vp_mk == *ref_mk || (vp_mk=="S" && ref_mk=="U") { continue; }
                    if !it.vyat {
                        if ar_mk != ref_mk || (!pc.old.starts_with('ऽ') && !single_item_full && pc.keys.len() != syllables_with_marks(&it.r#ref).0.len()) { continue; }
                    }
                    target_mks[vsi] = ref_mk.clone();
                    reasons.push(format!("{}->{} ({})", it.ar, it.r#ref, it.prov));
                } else if src.len()>=2 {
                    let s1 = src[src.len()-2]; let s2 = src[src.len()-1];
                    let (_, si2) = pp_meta[s2];
                    let its: Vec<&PadapathaItem> = src.iter().map(|sx| &items[pp_meta[*sx].0]).collect();
                    let item_ids: HashSet<usize> = src.iter().map(|sx| pp_meta[*sx].0).collect();
                    let intra_ok = single_item_full && item_ids.len()==1 && its[0].solid && src.iter().all(|sx| pp_refs[*sx] == pp_ars[*sx]);
                    if !(intra_ok || its.iter().any(|it| it.vyat && it.solid)) { continue; }
                    if !its.iter().all(|it| it.solid || !it.vyat) { continue; }
                    let extra_prev: Vec<usize> = src[..src.len()-2].to_vec();
                    let (valid_mks, pref_mk) = merged_valid_marks(&pp_refs, &pp_keys, pc, vsi, s1, s2, next_starts_av, allow_8_2_6_ekadesha_svarita, prefer_8_2_6_svarita, si2==0, &extra_prev);
                    if !valid_mks.contains(&vp_mk) {
                        target_mks[vsi] = pref_mk;
                        let vyat_it = its.iter().find(|it| it.vyat).copied().unwrap_or(its[its.len()-1]);
                        reasons.push(format!("MERGE({}->{})", vyat_it.ar, vyat_it.r#ref));
                    }
                }
            }
            if target_mks != pc.old_mks {
                if let Ok(new_tok) = apply_marks_to_token(&pc.old, &target_mks) {
                    if new_tok != pc.old {
                        // dedupe reasons
                        let mut seen: HashSet<String> = HashSet::new();
                        let mut rs: Vec<String> = Vec::new();
                        for r in reasons { if seen.insert(r.clone()) { rs.push(r); } }
                        edits.push((pc.start, pc.end, pc.old.clone(), format!("[[{}|{}]]", pc.old, new_tok), pc.bold, "ADD".to_string(), rs.join("; ")));
                    }
                }
            }
        } else {
            // validate existing suggestion
            let new_mks = pc.new_mks.clone();
            let mut repaired_mks = new_mks.clone();
            let mut reasons: Vec<String> = Vec::new();
            for (vsi, srcs) in pc_syl_sources[pi].iter().enumerate() {
                if srcs.is_empty() { continue; }
                let nmk = new_mks[vsi].clone();
                let src = &srcs[0];
                if src.len()==1 {
                    let pp_si = src[0]; let (ii, si) = pp_meta[pp_si]; let it = &items[ii];
                    if it.r#ref == "?" || skip_elided_avagraha_lead(pc, it, si, vsi) || !it.solid { continue; }
                    let ref_mk = pp_refs[pp_si].clone();
                    let mut valid_mks: HashSet<String> = HashSet::new(); valid_mks.insert(ref_mk.clone()); if ref_mk=="U" { valid_mks.insert("S".to_string()); }
                    if !valid_mks.contains(&nmk) {
                        repaired_mks[vsi] = ref_mk;
                        reasons.push(format!("REVAL({}->{})", it.ar, it.r#ref));
                    }
                } else if src.len()>=2 {
                    let s1=src[src.len()-2]; let s2=src[src.len()-1]; let (_, si2)=pp_meta[s2];
                    let its: Vec<&PadapathaItem> = src.iter().map(|sx| &items[pp_meta[*sx].0]).collect();
                    if its.iter().any(|it| it.r#ref == "?") { continue; }
                    if !its.iter().all(|it| it.solid || !it.vyat) { continue; }
                    let extra_prev: Vec<usize> = src[..src.len()-2].to_vec();
                    let (valid_mks, pref_mk) = merged_valid_marks(&pp_refs, &pp_keys, pc, vsi, s1, s2, next_starts_av, allow_8_2_6_ekadesha_svarita, prefer_8_2_6_svarita, si2==0, &extra_prev);
                    if !valid_mks.contains(&nmk) {
                        repaired_mks[vsi] = pref_mk;
                        let rs = its.iter().map(|it| format!("{}->{}", it.ar, it.r#ref)).collect::<Vec<_>>().join("+");
                        reasons.push(format!("REVAL_MERGE({})", rs));
                    }
                }
            }
            if repaired_mks != new_mks {
                if let Ok(fixed_new) = apply_marks_to_token(&pc.old, &repaired_mks) {
                    let old_span = format!("[[{}|{}]]", pc.old, pc.new);
                    let mut seen: HashSet<String> = HashSet::new();
                    let mut rs: Vec<String> = Vec::new();
                    for r in reasons { if seen.insert(r.clone()) { rs.push(r); } }
                    let rsn = rs.join("; ");
                    if fixed_new == pc.old {
                        edits.push((pc.start, pc.end, old_span, pc.old.clone(), pc.bold, "UNWRAP".to_string(), rsn));
                    } else {
                        edits.push((pc.start, pc.end, old_span, format!("[[{}|{}]]", pc.old, fixed_new), pc.bold, "UPDATE".to_string(), rsn));
                    }
                }
            }
        }
    }

    if edits.is_empty() { return (vp_work, logs); }
    edits.sort_by(|a,b| b.0.cmp(&a.0));
    let mut out = vp_work.clone();
    for (s,e,old_span,rep,is_b,kind,rsn) in edits {
        if s > out.len() || e > out.len() || s>e { continue; }
        out.replace_range(s..e, &rep);
        let btag = if is_b { "BOLD " } else { "" };
        logs.push(format!("{}_{}SUG: {} -> {}  <-- {}", kind, btag, old_span, rep, rsn));
    }
    (out, logs)
}

pub fn fill_vp_accents_from_padapatha(vp_body: &str, items: &[PadapathaItem], allow_8_2_6_ekadesha_svarita: bool, prefer_8_2_6_svarita: bool) -> (String, Vec<(String, usize)>) {
    let (vp_body_norm, _) = normalize_vp_bolding_splits(vp_body);
    let vp_pieces = extract_vp_pieces(&vp_body_norm);
    if vp_pieces.is_empty() || items.is_empty() { return (vp_body_norm, vec![]); }
    let (pp_keys, pp_meta, pp_refs, _pp_ars) = flatten_pp_syllables(items);
    let mut vp_keys: Vec<(String,String)> = Vec::new();
    let mut vp_meta: Vec<(usize,usize)> = Vec::new();
    for (pi, pc) in vp_pieces.iter().enumerate() { for si in 0..pc.keys.len() { vp_keys.push(pc.keys[si].clone()); vp_meta.push((pi, si)); } }
    let pc_syl_sources = map_pp_to_vp_syllables(&vp_body_norm, &vp_pieces, &pp_keys, &pp_meta, &vp_keys, &vp_meta, &pp_member_starts(items));

    let mut unmapped: Vec<(String, usize)> = Vec::new();
    let mut out = vp_body_norm.clone();
    // apply from end
    let mut pieces_rev: Vec<usize> = (0..vp_pieces.len()).collect();
    pieces_rev.reverse();
    for pi in pieces_rev {
        let pc = &vp_pieces[pi];
        if pc.is_sug { continue; }
        let next_starts_av = if pi+1 < vp_pieces.len() { vp_pieces[pi+1].old.starts_with('ऽ') && no_punct_between(&vp_body_norm, pc.end, vp_pieces[pi+1].start) } else { false };
        let mut target_mks = pc.old_mks.clone();
        for (vsi, srcs) in pc_syl_sources[pi].iter().enumerate() {
            if srcs.is_empty() { unmapped.push((pc.old.clone(), vsi)); continue; }
            let src = &srcs[0];
            if src.len()==1 {
                let pp_si = src[0]; let (ii, si) = pp_meta[pp_si];
                if !skip_elided_avagraha_lead(pc, &items[ii], si, vsi) { target_mks[vsi] = pp_refs[pp_si].clone(); }
            } else if src.len()>=2 {
                let s1=src[src.len()-2]; let s2=src[src.len()-1]; let (_, si2)=pp_meta[s2];
                let extra_prev: Vec<usize> = src[..src.len()-2].to_vec();
                let (_valid, pref) = merged_valid_marks(&pp_refs, &pp_keys, pc, vsi, s1, s2, next_starts_av, allow_8_2_6_ekadesha_svarita, prefer_8_2_6_svarita, si2==0, &extra_prev);
                target_mks[vsi] = pref;
            }
        }
        if target_mks != pc.old_mks {
            if let Ok(new_tok) = apply_marks_to_token(&pc.old, &target_mks) {
                if pc.start <= out.len() && pc.end <= out.len() && pc.start <= pc.end {
                    out.replace_range(pc.start..pc.end, &new_tok);
                }
            }
        }
    }
    unmapped.reverse();
    (out, unmapped)
}

pub fn find_js_include_spans(markdown_text: &str) -> Vec<(usize, usize)> {
    md_curation::content_processor::details::common::get_js_include_spans(markdown_text)
}
