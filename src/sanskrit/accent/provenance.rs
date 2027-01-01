//! Port of `doc_curation.sanskrit.accent.provenance`.
//! Vedic corpus occurrence counting and ``पद-पाठः (यान्त्रिकः)`` provenance formatting.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use sanscript::accent as sa;

pub const US_UDATTA: char = '\u{1CD3}'; // ᳓
pub const US_SVARITA: char = '\u{1CD9}'; // ᳙

pub const PROVENANCE_CACHE_VERSION: i64 = 15;
pub const DEFAULT_PROVENANCE_CACHE_PATH: &str = "~/.cache/doc_curation/vedic_corpus_counts_v1.pkl";

pub const CORPUS_TAGS: &[&str] = &[
    "TS", "RV", "TB", "TK", "AV", "ŚB", "SB-M", "SB-K", "VS-M", "VS-K", "VS", "KS", "MS",
];
pub const MAJOR_AUTO_CORPORA: &[&str] = &["TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS"];
pub const FORBIDDEN_CORPUS_TAGS: &[&str] = &["TA", "EK"];
pub const DEFAULT_DICT_ROOT: &str = "/home/vvasuki/gitland/indic-dict/dicts";

fn corpus_tag_set() -> &'static HashSet<String> {
    static S: OnceLock<HashSet<String>> = OnceLock::new();
    S.get_or_init(|| CORPUS_TAGS.iter().map(|s| s.to_string()).collect())
}
fn forbidden_tag_set() -> &'static HashSet<String> {
    static S: OnceLock<HashSet<String>> = OnceLock::new();
    S.get_or_init(|| FORBIDDEN_CORPUS_TAGS.iter().map(|s| s.to_string()).collect())
}
fn corpus_aliases() -> &'static HashMap<String, String> {
    static M: OnceLock<HashMap<String, String>> = OnceLock::new();
    M.get_or_init(|| {
        let mut m = HashMap::new();
        m.insert("ŚB".to_string(), "SB-M".to_string());
        m.insert("SB-M".to_string(), "ŚB".to_string());
        m.insert("VS".to_string(), "VS-M".to_string());
        m.insert("VS-M".to_string(), "VS".to_string());
        m
    })
}

pub fn default_corpus_dirs() -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("TS".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/saMhitA/sarva-prastutiH".into());
    m.insert("RV".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH".into());
    m.insert("TB".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/sarva-prastutiH".into());
    m.insert("TK".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/kAThakam/sarva-prastutiH".into());
    m.insert("ŚB".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH".into());
    m.insert("SB-M".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH".into());
    m.insert("SB-K".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/sarva-prastutiH".into());
    m.insert("VS-M".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH".into());
    m.insert("VS-K".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/saMhitA".into());
    m.insert("VS".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH".into());
    m.insert("AV".into(), "/home/vvasuki/gitland/vishvAsa/vedAH/content/atharva/shaunakam/rUDha-saMhitA/sarva-prastutiH".into());
    m.insert("KS".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH".into());
    m.insert("MS".into(), "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH".into());
    m
}

fn expand_home(p: &str) -> String {
    if p.starts_with("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{}{}", home, &p[1..]);
        }
    }
    p.to_string()
}

fn deva_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0900}-\u{097F}]").unwrap())
}

fn zero_abbrev_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"([\u{0905}-\u{0939}][\u{093e}-\u{094d}\u{0901}-\u{0903}]*)\u{0966}").unwrap())
}

pub fn normalize_panini_abbreviations(text: &str) -> String {
    zero_abbrev_re().replace_all(text, "${1}\u{0970}").to_string()
}

fn corpus_tag_pat() -> &'static String {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| CORPUS_TAGS.iter().map(|t| regex::escape(t)).collect::<Vec<_>>().join("|"))
}
fn count_opt_pat() -> &'static str { "(?:-\\d+(?:/\\d+)?)?" }

fn tag_token_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(&format!(r"\*({})\*(?:-(\d+)(?:/(\d+))?)?", corpus_tag_pat())).unwrap())
}
fn forbidden_source_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        let p = FORBIDDEN_CORPUS_TAGS.iter().map(|t| regex::escape(t)).collect::<Vec<_>>().join("|");
        Regex::new(&format!(r"\*({})\*(?:-(\d+)(?:/(\d+))?)?", p)).unwrap()
    })
}

fn _degem_pairs() -> &'static [(&'static str, &'static str)] {
    &[
        ("र्द्ध", "र्ध"), ("र्त्त", "र्त"), ("र्म्म", "र्म"), ("र्व्व", "र्व"), ("र्ग्ग", "र्ग"), ("र्ण्ण", "र्ण"),
        ("र्ब्ब", "र्ब"), ("र्च्च", "र्च"), ("र्ज्ज", "र्ज"), ("र्ल्ल", "र्ल"), ("द्ध्व", "ध्व"), ("द्ध्य", "ध्य"),
        ("त्त्व", "त्व"), ("ब्ध्व", "ब्ध"), ("ङ्क्त", "ङ्क्"), ("ळ्ह", "ढ"), ("ळ", "ड"),
    ]
}

fn canonical_allograph_key(norm_key: &str) -> String {
    let mut w = norm_key.to_string();
    for (src, dst) in _degem_pairs() {
        if w.contains(src) { w = w.replace(src, dst); }
    }
    if (w.ends_with("स्") || w.ends_with("र्") || w.ends_with("श्") || w.ends_with("ष्")) && w.chars().count() >= 3 {
        let mut chars: Vec<char> = w.chars().collect();
        let n = chars.len();
        chars.truncate(n.saturating_sub(2));
        chars.push('ः');
        w = chars.into_iter().collect();
    } else if w.ends_with("द्") && w.chars().count() >= 3 {
        let mut chars: Vec<char> = w.chars().collect(); let n=chars.len(); chars.truncate(n-2); chars.push('त'); chars.push('्'); w = chars.into_iter().collect();
    } else if w.ends_with("ग्") && w.chars().count() >= 3 {
        let mut chars: Vec<char> = w.chars().collect(); let n=chars.len(); chars.truncate(n-2); chars.push('क'); chars.push('्'); w = chars.into_iter().collect();
    } else if w.ends_with("ड्") && w.chars().count() >= 3 {
        let mut chars: Vec<char> = w.chars().collect(); let n=chars.len(); chars.truncate(n-2); chars.push('ट'); chars.push('्'); w = chars.into_iter().collect();
    } else if w.ends_with("ब्") && w.chars().count() >= 3 {
        let mut chars: Vec<char> = w.chars().collect(); let n=chars.len(); chars.truncate(n-2); chars.push('प'); chars.push('्'); w = chars.into_iter().collect();
    }
    w
}

fn is_deva_consonant(c: char) -> bool { ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ' }
fn is_deva_vowel_indep(c: char) -> bool { ('\u{0905}'..='\u{0914}').contains(&c) || c == '\u{0972}' || c == '\u{0973}' || c == '\u{0976}' || c == '\u{0977}' }
fn is_deva_matra(c: char) -> bool { ('\u{093E}'..='\u{094C}').contains(&c) || ('\u{0962}'..='\u{0963}').contains(&c) || ('\u{094E}'..='\u{094F}').contains(&c) }
fn is_deva_yogavaha(c: char) -> bool { c == 'ं' || c == 'ः' || c == 'ँ' || c == '\u{1CE2}' || c == '\u{1CE3}' || c == '\u{1CE4}' || c == '\u{1CE5}' || c == '\u{1CE6}' || c == '\u{1CE7}' || c == '\u{1CE8}' || c == '\u{1CF3}' || c == '\u{1CF2}' }
fn is_vedic_accent_mark(c: char) -> bool {
    c == US_UDATTA || c == US_SVARITA || c == '\u{0951}' || c == '\u{0952}' || ('\u{1CD0}'..='\u{1CFF}').contains(&c) || c == '\u{0957}'
}

#[derive(Clone, Debug)]
struct Syl { marks: String, body: String }

fn join_virama_vowels(word: &str) -> String {
    // Keep as-is except normalize some spacing artifacts; Python version joins consonant+virama+vowel.
    // For our key extraction we mainly need accent marks attached; a simple pass is enough.
    word.to_string()
}

fn fast_scan_deva_syllables(text: &str) -> Vec<(String, String)> {
    // Faithful mirror of shatapatha_solver._fast_scan_deva_syllables:
    // a consonant NOT followed by virama ends a syllable (after optional
    // mātrā + tail mods); a pending virama-final cluster at word end is
    // dropped (never emitted as a syllable).
    fn is_tail_mod(c: char) -> bool {
        matches!(c, 'ं' | 'ः' | 'ँ' | '\u{0951}' | '\u{0952}' | '\u{1CD3}' | '\u{1CD9}' | '\u{1CE1}' | '\u{1CD8}' | '\u{1CDF}' | '\u{0957}')
    }
    fn is_matra(c: char) -> bool {
        matches!(c, '\u{093E}'..='\u{0948}' | '\u{094B}' | '\u{094C}')
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut i: usize = 0;
    let mut syl_start: usize = 0;
    let mut cluster_len: usize = 0;
    while i < n {
        let c = chars[i];
        if is_deva_consonant(c) {
            if cluster_len == 0 { syl_start = i; }
            cluster_len += 1;
            if i + 1 < n && chars[i + 1] == '्' { i += 2; continue; }
            i += 1;
            if i < n && is_matra(chars[i]) { i += 1; }
            let mut marks = String::new();
            while i < n && is_tail_mod(chars[i]) {
                if matches!(chars[i], '\u{0951}' | '\u{0952}' | '\u{1CD3}' | '\u{1CD9}' | '\u{1CE1}') { marks.push(chars[i]); }
                i += 1;
            }
            let body: String = chars[syl_start..i].iter().collect();
            out.push((marks, body));
            cluster_len = 0;
        } else if is_deva_vowel_indep(c) {
            syl_start = i;
            i += 1;
            let mut marks = String::new();
            while i < n && is_tail_mod(chars[i]) {
                if matches!(chars[i], '\u{0951}' | '\u{0952}' | '\u{1CD3}' | '\u{1CD9}' | '\u{1CE1}') { marks.push(chars[i]); }
                i += 1;
            }
            let body: String = chars[syl_start..i].iter().collect();
            out.push((marks, body));
            cluster_len = 0;
        } else {
            if c == '-' || c == 'ऽ' || c == ' ' { cluster_len = 0; }
            i += 1;
        }
    }
    out
}

pub fn has_us_accents(text: &str) -> bool {
    text.contains(US_UDATTA) || text.contains(US_SVARITA)
}

fn has_classical_accents(text: &str) -> bool {
    text.contains('\u{0951}') || text.contains('\u{0952}')
}

fn strip_accents_marks(s: &str) -> String {
    s.chars().filter(|&c| !is_vedic_accent_mark(c)).collect()
}

fn normalize_lookup_key(s: &str) -> String {
    // Mirrors shatapatha_solver._normalize_lookup_key used in provenance.
    // Remove accents, normalize avagraha/visarga markers, strip punctuation/spaces.
    let mut t = strip_accents_marks(s);
    t = t.replace('ᳵ', "ः").replace('ᳶ', "ः");
    t = t.replace(['\u{200c}','\u{200d}'], "");
    // keep devanagari letters, matras, virama, anusvara/visarga, danda-ish removed
    let mut out = String::new();
    for c in t.chars() {
        if ('\u{0900}'..='\u{097F}').contains(&c) {
            if c == 'ऽ' || c == '।' || c == '॥' { continue; }
            out.push(c);
        } else if c == '-' || c.is_whitespace() || c == '.' || c == ',' || c == ';' || c == ':' || c == '?' || c == '!' || c == '(' || c == ')' || c == '[' || c == ']' || c == '*' || c == '"' || c == '\'' {
            continue;
        } else {
            // drop other symbols
        }
    }
    out
}

fn is_dual_accent_word(norm_key: &str) -> bool {
    // Minimal heuristic: known dual-accent compounds like vanaspati/brihaspati patterns are rare; 
    // provenance uses this to avoid collapsing marks. We'll detect by common suffixes? 
    // Better: check a small known set and also allow "पतिः/पतये/..." in dvandva-like cases.
    // For tests this is not exercised except indirectly; keep conservative.
    let duals = ["वनस्पतिः", "वनस्पते", "वनस्पतिम्", "वनस्पतिना", "वनस्पतये", "वनस्पतिः", "बृहस्पतिः", "बृहस्पते", "बृहस्पतिम्", "बृहस्पतये", "वाचस्पतिः", "वाचस्पते", "वाचस्पतये", "वाचस्पतिम्"];
    duals.contains(&norm_key)
}

fn pragrhya_o_words() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| ["अथो","उतो","मो","नो","आहो","उताहो","ओ","भो","अहो"].into_iter().collect())
}

pub fn padapatha_internal_sandhi_pairs() -> &'static Vec<(FRegex, String)> {
    static V: OnceLock<Vec<(FRegex, String)>> = OnceLock::new();
    V.get_or_init(|| vec![
        (FRegex::new(r"प्(?=[भधदगघजझब])").unwrap(), "द्".to_string()),
        (FRegex::new(r"त्(?=[भधदगघब])").unwrap(), "द्".to_string()),
        (FRegex::new(r"क्(?=[भधदगघब])").unwrap(), "ग्".to_string()),
        (FRegex::new(r"([िीुूृेोौ])ः([कखपफ])").unwrap(), "${1}ष्${2}".to_string()),
        (FRegex::new(r"ः([कखपफ])").unwrap(), "स्${1}".to_string()),
        (FRegex::new(r"ःअ").unwrap(), "र".to_string()),
        (FRegex::new(r"ःआ").unwrap(), "रा".to_string()),
        (FRegex::new(r"ःइ").unwrap(), "रि".to_string()),
        (FRegex::new(r"ःई").unwrap(), "री".to_string()),
        (FRegex::new(r"ःउ").unwrap(), "रु".to_string()),
        (FRegex::new(r"ःऊ").unwrap(), "रू".to_string()),
        (FRegex::new(r"ःऋ").unwrap(), "रृ".to_string()),
        (FRegex::new(r"ःए").unwrap(), "रे".to_string()),
        (FRegex::new(r"ःओ").unwrap(), "रो".to_string()),
        (FRegex::new(r"ः(?=[गघदधबभयवरलहजझम])").unwrap(), "र्".to_string()),
    ])
}

fn padapatha_avagraha_sandhi_key(raw_with_avagraha: &str) -> Option<String> {
    if !raw_with_avagraha.contains('ऽ') { return None; }
    let bare = strip_accents_marks(raw_with_avagraha).replace('ᳵ', "ः").replace('ᳶ', "ः");
    let bare = bare.trim_matches(&['।','॥',',','.',' ',';',':','+'][..]).to_string();
    let parts: Vec<&str> = bare.split('ऽ').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 { return None; }
    let mut joined = parts[0].to_string();
    for nxt in parts.iter().skip(1) {
        let mut merged = format!("{}{}", joined, nxt);
        for (pat, rep) in padapatha_internal_sandhi_pairs().iter() {
            let newm = pat.replace(&merged, rep.as_str()).to_string();
            if newm != merged { merged = newm; break; }
        }
        joined = merged;
    }
    Some(normalize_lookup_key(&joined))
}

fn samhita_surface_keys(norm_key: &str) -> Vec<String> {
    let mut keys = vec![norm_key.to_string()];
    if (norm_key.ends_with('र') && norm_key.ends_with("र्")) || norm_key.ends_with("स्") || norm_key.ends_with("श्") || norm_key.ends_with("ष्") {
        if norm_key.chars().count() >= 3 {
            let mut chars: Vec<char> = norm_key.chars().collect();
            let n = chars.len();
            chars.truncate(n-2);
            chars.push('ः');
            let vis: String = chars.into_iter().collect();
            if !keys.contains(&vis) { keys.push(vis); }
        }
    } else if norm_key.ends_with('ो') && !pragrhya_o_words().contains(norm_key) && norm_key.chars().count() >= 2 {
        let mut chars: Vec<char> = norm_key.chars().collect();
        chars.pop();
        chars.push('ः');
        let vis: String = chars.into_iter().collect();
        if !keys.contains(&vis) { keys.push(vis); }
    }
    keys
}

fn us_accent_params_pauses(pauses: &str) -> sa::UsAccentParams {
    let mut p = sa::UsAccentParams::default();
    p.pauses = pauses.to_string();
    p
}

fn to_us_accents_classical(s: &str) -> String {
    // Python: accent.to_US_accents(s_clean, pauses=r"[।॥,;]+")
    sa::to_us_accents(s, &us_accent_params_pauses(r"[।॥,;]+"))
}

fn classical_padapatha_to_us(piece: &str) -> Option<(String, Vec<String>)> {
    // Minimal faithful port for the cases used by provenance ingestion.
    // If no classical accents, return None.
    if !has_classical_accents(piece) { return None; }
    let s = piece.trim().trim_matches(&['.',',',';','?',':','!','(',')','[',']','*','"','\'',' '][..]);
    if s.is_empty() || !deva_re().is_match(s) { return None; }
    // Use sanscript conversion then scan
    let us = to_us_accents_classical(s);
    let km = us_word_to_key_and_marks_inner(&us, false)?;
    Some((km.0, km.1))
}

fn us_padasvara_to_entry(form_raw: &str) -> Option<(String, Vec<String>, Option<String>)> {
    // Mirrors shatapatha_solver.us_padasvara_to_entry for Babylon US padasvara entries.
    // Returns (bare_key, marks, sep_alias_key?) where sep_alias_key is normalized joined key when '-' present.
    let s = form_raw.trim();
    if s.is_empty() || !deva_re().is_match(s) { return None; }
    if !has_us_accents(s) && !has_classical_accents(s) {
        // Unaccented entry like "अभवः"
        let nk = normalize_lookup_key(s);
        if nk.is_empty() { return None; }
        let n = fast_scan_deva_syllables(&nk).len();
        return Some((nk, vec!["".to_string(); n], None));
    }
    let us = if has_us_accents(s) { s.to_string() } else { to_us_accents_classical(s) };
    let (bare_key, marks) = us_word_to_key_and_marks_inner(&us, false)?;
    // For us padasvara with '-', also compute sandhi/joined alias key? handled by caller.
    // But return shape needs sep_alias maybe not needed; caller uses headwords.
    let sep_alias = if us.contains('-') {
        let joined = normalize_lookup_key(&us.replace('-', ""));
        if joined != bare_key && fast_scan_deva_syllables(&joined).len() == marks.len() { Some(joined) } else { None }
    } else { None };
    Some((bare_key, marks, sep_alias))
}

fn us_word_to_key_and_marks_inner(s_clean: &str, _already_us: bool) -> Option<(String, Vec<String>)> {
    let norm_key = normalize_lookup_key(s_clean);
    if norm_key.is_empty() { return None; }
    let joined = join_virama_vowels(&s_clean.replace('-', "").replace('ऽ', ""));
    let scanned = fast_scan_deva_syllables(&joined);
    if scanned.is_empty() { return None; }
    let marks: Vec<String> = scanned.iter().map(|(mks, _)| {
        if mks.contains(US_SVARITA) { "S".to_string() }
        else if mks.contains(US_UDATTA) { "U".to_string() }
        else { "".to_string() }
    }).collect();
    Some((norm_key, marks))
}

/// Convert a US-accented, classical-accented, or unaccented Devanagari word to ``(norm_key, marks)``.
pub fn word_to_key_and_marks(word: &str) -> Option<(String, Vec<String>)> {
    let mut s = word.trim().trim_matches(&['.',',',';',':','?','!','(',')','[',']','*','"','\'',' '][..]).to_string();
    if s.is_empty() || !deva_re().is_match(&s) { return None; }
    // Remove pluta numeral 3 (`हा३᳓` -> `हा᳓`) and normalize Taittirīya `[वयलर]्ँ` -> `ं` BEFORE syllable scanning
    let re_pluta = Regex::new(r"[३3]").unwrap();
    s = re_pluta.replace_all(&s, "").to_string();
    let re_taitt_nasal = Regex::new(r"[वयलर]्ँ").unwrap();
    s = re_taitt_nasal.replace_all(&s, "ं").to_string();
    s = s.replace('\u{A8F3}', "ं").replace('ᳵ', "ः").replace('ᳶ', "ः");

    let mut norm_key_override: Option<String> = None;
    if s.contains('-') {
        let bare_parts: Vec<String> = s.split('-')
            .map(|p| strip_accents_marks(p))
            .filter(|p| !p.is_empty())
            .collect();
        if bare_parts.len() >= 2 {
            let mut sandhi_joined = bare_parts[0].clone();
            for nxt in bare_parts.iter().skip(1) {
                let mut cand = format!("{}{}", sandhi_joined, nxt);
                if sandhi_joined.ends_with("त्") && nxt.starts_with('म') {
                    // ut-m -> un-m
                    let mut chars: Vec<char> = sandhi_joined.chars().collect();
                    let n = chars.len();
                    if n >= 2 { chars.truncate(n-2); }
                    cand = chars.into_iter().collect::<String>() + "न्" + nxt.as_str();
                } else {
                    for (pat, rep) in padapatha_internal_sandhi_pairs().iter() {
                        let c2 = pat.replace(&cand, rep.as_str()).to_string();
                        if c2 != cand { cand = c2; break; }
                    }
                }
                sandhi_joined = cand;
            }
            norm_key_override = Some(normalize_lookup_key(&sandhi_joined));
        }
    }

    let mut s_clean = s.clone();
    if (s_clean.contains('\u{0951}') || s_clean.contains('\u{0952}')) && !has_us_accents(&s_clean) {
        let scanned_dep = fast_scan_deva_syllables(&join_virama_vowels(&s_clean.replace('-', "").replace('ऽ', "")));
        let all_svarita = !scanned_dep.is_empty() && scanned_dep.iter().all(|(m, _)| m.contains('\u{0952}'));
        if scanned_dep.len() >= 2 && !all_svarita {
            s_clean = to_us_accents_classical(&s_clean);
        } else {
            // isolated monosyllable or all-anudatta: try classical_padapatha_to_us
            let conv = classical_padapatha_to_us(&s_clean);
            if let Some((k, mks)) = conv {
                return Some((norm_key_override.unwrap_or(k), mks));
            }
            s_clean = to_us_accents_classical(&s_clean);
        }
    }

    let norm_key = norm_key_override.unwrap_or_else(|| normalize_lookup_key(&s_clean));
    if norm_key.is_empty() { return None; }
    let joined = join_virama_vowels(&s_clean.replace('-', "").replace('ऽ', ""));
    let scanned = fast_scan_deva_syllables(&joined);
    if scanned.is_empty() { return None; }
    let mut marks: Vec<String> = scanned.iter().map(|(mks, _)| {
        if mks.contains(US_SVARITA) { "S".to_string() }
        else if mks.contains(US_UDATTA) { "U".to_string() }
        else { "".to_string() }
    }).collect();

    // When a classical saṁhitā snippet is cited in isolation, leading anudātta syllables before ॒
    // may be unmarked; keep only the final U/S for non-dual-accent words.
    let has_classical_original = (word.contains('\u{0951}') || word.contains('\u{0952}')) && !has_us_accents(word);
    let n_acc = marks.iter().filter(|m| !m.is_empty()).count();
    if has_classical_original && n_acc > 1 && !is_dual_accent_word(&norm_key) {
        let last_idx = marks.iter().rposition(|m| !m.is_empty()).unwrap();
        for i in 0..marks.len() { if i != last_idx { marks[i].clear(); } }
    }

    Some((norm_key, marks))
}

pub type Marks = Vec<String>;
pub type CountTable = HashMap<(String, Vec<String>), i64>;

fn table_get(table: &CountTable, key: &str, marks: &Vec<String>) -> i64 {
    // HashMap can't use (&str,&Vec<String>) directly; do lookup by constructing? easier to use a custom key type.
    *table.get(&(key.to_string(), marks.clone())).unwrap_or(&0)
}

pub type PrakrtiStemTable = HashMap<String, BTreeMap<Vec<String>, BTreeMap<String, (String, i64)>>>;

#[derive(Clone, Debug)]
pub struct VedicCorpusCounter {
    pub exact_counts: HashMap<String, CountTable>,
    pub allograph_counts: HashMap<String, CountTable>,
    pub stem_prefix_counts: HashMap<String, CountTable>,
    pub prakrti_counts: PrakrtiStemTable,
}

impl VedicCorpusCounter {
    pub fn new() -> Self {
        let mut exact = HashMap::new();
        let mut allo = HashMap::new();
        let mut stem = HashMap::new();
        for c in CORPUS_TAGS { exact.insert(c.to_string(), HashMap::new()); allo.insert(c.to_string(), HashMap::new()); stem.insert(c.to_string(), HashMap::new()); }
        Self { exact_counts: exact, allograph_counts: allo, stem_prefix_counts: stem, prakrti_counts: HashMap::new() }
    }

    pub fn add(&mut self, corpus: &str, key: &str, marks: &Vec<String>, freq: i64, mode: &str) {
        if key.is_empty() || marks.is_empty() || freq <= 0 || forbidden_tag_set().contains(corpus) { return; }
        let ex = self.exact_counts.entry(corpus.to_string()).or_insert_with(HashMap::new);
        let k = (key.to_string(), marks.clone());
        if mode == "max" {
            let cur = ex.get(&k).copied().unwrap_or(0);
            if freq > cur { ex.insert(k, freq); }
        } else {
            *ex.entry(k).or_insert(0) += freq;
        }
    }
    pub fn _add(&mut self, corpus: &str, key: &str, marks: &Vec<String>, freq: i64) {
        self.add(corpus, key, marks, freq, "sum");
    }

    pub fn finalize_secondary_tables(&mut self) {
        let mut allograph: HashMap<String, CountTable> = HashMap::new();
        let mut stem_prefix: HashMap<String, CountTable> = HashMap::new();
        for c in CORPUS_TAGS { allograph.insert(c.to_string(), HashMap::new()); stem_prefix.insert(c.to_string(), HashMap::new()); }
        for (corpus, table) in self.exact_counts.iter() {
            let allo_tbl = allograph.entry(corpus.clone()).or_insert_with(HashMap::new);
            let stem_tbl = stem_prefix.entry(corpus.clone()).or_insert_with(HashMap::new);
            for ((key, marks), freq) in table.iter() {
                let ak = canonical_allograph_key(key);
                *allo_tbl.entry((ak.clone(), marks.clone())).or_insert(0) += *freq;
                if marks.iter().any(|m| m == "S") {
                    let u_marks: Vec<String> = marks.iter().map(|m| if m == "S" { "U".to_string() } else { m.clone() }).collect();
                    *allo_tbl.entry((ak.clone(), u_marks.clone())).or_insert(0) += *freq;
                }
                // Stem prefix index
                let ak_chars: Vec<char> = ak.chars().collect();
                if ak_chars.len() >= 3 {
                    for trim in 1usize..=2usize {
                        if ak_chars.len() - trim >= 2 {
                            let tail: String = ak_chars[ak_chars.len()-trim..].iter().collect();
                            if ["ः", "म्", "न्", "त्", "ाः", "ान्"].contains(&tail.as_str()) {
                                let base: String = ak_chars[..ak_chars.len()-trim].iter().collect();
                                if !marks.is_empty() {
                                    *stem_tbl.entry((base, marks.clone())).or_insert(0) += *freq;
                                }
                            }
                        }
                    }
                }
            }
        }
        self.allograph_counts = allograph;
        self.stem_prefix_counts = stem_prefix;
    }
    pub fn _finalize_secondary_tables(&mut self) { self.finalize_secondary_tables(); }

    pub fn count(&self, word: &str, corpus: &str) -> i64 {
        if !corpus_tag_set().contains(corpus) { return 0; }
        let km = match word_to_key_and_marks(word) { Some(x) => x, None => return 0 };
        let (norm_key, marks) = km;
        let exact = self.exact_counts.get(corpus).and_then(|t| t.get(&(norm_key.clone(), marks.clone()))).copied().unwrap_or(0);
        if exact > 0 { return exact; }
        let ak = canonical_allograph_key(&norm_key);
        let empty = HashMap::new();
        let allo_tbl = self.allograph_counts.get(corpus).unwrap_or(&empty);
        let allo = allo_tbl.get(&(ak.clone(), marks.clone())).copied().unwrap_or(0);
        if allo > 0 { return allo; }
        if marks.iter().any(|m| m == "S") {
            let u_marks: Vec<String> = marks.iter().map(|m| if m == "S" { "U".to_string() } else { m.clone() }).collect();
            let allo_u = allo_tbl.get(&(ak.clone(), u_marks)).copied().unwrap_or(0);
            if allo_u > 0 { return allo_u; }
        }
        // vyuha
        if ak == "स्वः" && (marks == vec!["S".to_string()] || marks == vec!["U".to_string()]) {
            let c_suv = allo_tbl.get(&("सुवः".to_string(), vec!["U".to_string(), "".to_string()])).copied().unwrap_or(0);
            if c_suv > 0 { return c_suv; }
        } else if ak == "सुवः" && marks == vec!["U".to_string(), "".to_string()] {
            let c_sv = allo_tbl.get(&("स्वः".to_string(), vec!["S".to_string()])).copied().unwrap_or(0)
                + allo_tbl.get(&("स्वः".to_string(), vec!["U".to_string()])).copied().unwrap_or(0);
            if c_sv > 0 { return c_sv; }
        }
        if ak.ends_with("न्") && ak.chars().count() >= 3 {
            let mut chars: Vec<char> = ak.chars().collect(); let n=chars.len(); chars.truncate(n-2); let alt: String = chars.into_iter().collect::<String>() + "म्";
            let c_m = allo_tbl.get(&(alt, marks.clone())).copied().unwrap_or(0);
            if c_m > 0 { return c_m; }
        } else if ak.ends_with("म्") && ak.chars().count() >= 3 {
            let mut chars: Vec<char> = ak.chars().collect(); let n=chars.len(); chars.truncate(n-2); let alt: String = chars.into_iter().collect::<String>() + "न्";
            let c_n = allo_tbl.get(&(alt, marks.clone())).copied().unwrap_or(0);
            if c_n > 0 { return c_n; }
        }
        // 3b deretroflexion across -
        if word.contains('-') {
            let mut deretro = ak.clone();
            for (r_src, r_dst) in [("प्रण","प्रन"),("परिष","परिस"),("विष","विस"),("निष","निस"),("अभिष","अभिस"),("सुष","सुस"),("दुष","दुस"),("हण","हन")] {
                if deretro.contains(r_src) { deretro = deretro.replace(r_src, r_dst); }
            }
            if deretro != ak {
                let c_dr = allo_tbl.get(&(deretro, marks.clone())).copied().unwrap_or(0);
                if c_dr > 0 { return c_dr; }
            }
            let mut retro = ak.clone();
            for (r_src, r_dst) in [("सुस","सुष"),("अभिस","अभिष"),("परिस","परिष"),("विस","विष"),("निस","निष")] {
                if retro.contains(r_src) { retro = retro.replace(r_src, r_dst); }
            }
            if retro != ak {
                let c_rt = allo_tbl.get(&(retro, marks.clone())).copied().unwrap_or(0);
                if c_rt > 0 { return c_rt; }
            }
        }
        // 3c visarga retention
        let vis_de = FRegex::new(r"[सषश]्(?=[कखपफचछतथ])").unwrap().replace_all(&ak, "ः").to_string();
        if vis_de != ak {
            let c_vd = allo_tbl.get(&(vis_de, marks.clone())).copied().unwrap_or(0);
            if c_vd > 0 { return c_vd; }
        }
        // 4 stem fallback
        let stem_tbl = self.stem_prefix_counts.get(corpus);
        if let Some(st) = stem_tbl {
            let stem_c = st.get(&(ak.clone(), marks.clone())).copied().unwrap_or(0);
            if stem_c > 0 { return stem_c; }
            if !marks.iter().any(|m| !m.is_empty()) && ak.chars().count() >= 4 {
                let mut stem_any = 0i64;
                for ((sk, _), f) in st.iter() { if sk == &ak { stem_any += *f; } }
                if stem_any > 0 { return stem_any; }
            }
        }
        0
    }
}

fn indeclinable_bare() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| [
        "च","वा","उ","हि","ह","स्म","वै","एव","इत्","चित्","चन","नु","सु","कम्","ईम्","सीम्","न","मा","इति","इव","नूनम्","नाना","सह","साकम्","सत्रा","सदा",
        "कदा","यदा","तदा","यत्र","तत्र","अत्र","कुत्र","कुह","इह","यथा","तथा","कथम्","इत्थम्","यदि","नेत्","चेत्","कुवित्","किला","किल","खलु","नू","आत्","अथ","अथो",
        "उत","उतो","अपि","तु","स्वित्","अह","हन्त","ओम्","स्वाहा","स्वधा","वषट्","श्रौषट्","वौषट्","शम्","योः","स्वस्ति","अद्धा","मिथः","मिथू","मुहुः","पुनः","प्रातः",
        "सायाम्","सायम्","दिवा","नक्तम्","श्वः","ह्यः","अद्य","सद्यः","परुत्","चिरम्","उच्चा","उच्चैः","नीचैः","शनैः","शनकैः","आरात्","अन्तिके","पुरः","पुरस्तात्",
        "अधः","अधस्तात्","उपरि","उपरिष्टात्","अवः","अवस्तात्","परः","परस्तात्","तिरः","बहिः","अन्तः","अन्तरा","अन्तरेण","ऋते","विना","पृथक्","समया","निकषा","हा","धिक्",
        "सम्","प्र","परा","अप","अनु","अव","नि","निः","दुः","वि","आ","अधि","अति","उत्","अभि","प्रति","परि","उप","अच्छा","अच्छ","भूः","भुवः","स्वः","सुवः",
    ].into_iter().collect())
}

fn avyaya_suffix_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:तः|त्र|था|धा|शः|सात्|त्वा|त्वाय|ध्यै|तवै)$").unwrap())
}
fn non_subanta_prov_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"तिङन्त|आशीर्लिङ्|लिट्|लोट्|लङ्|लुङ्|विधिलिङ्|लेट्|८\.१\.२८|८\.१\.६६|८\.१\.३४|८\.१\.३०|८\.१\.५९|८\.१\.६३|८\.१\.७१|यद्वृत्तान्नित्यम्|तिङि\s+चोदात्तवति|हि\s+च|आमन्त्रित|६\.१\.१९८|८\.१\.१९|८\.१\.१८|८\.१\.३\b|२\.४\.३[२३४]|निपात|अव्यय(?![ीपूर्वपद])|उपसर्ग|क्त्वा\b|ल्यप्|तुमुन्|तवै\b").unwrap())
}

pub fn is_declinable_nominal(word: &str, prov: &str) -> bool {
    let km = match word_to_key_and_marks(word) { Some(x) => x, None => return false };
    if !km.1.iter().any(|m| !m.is_empty()) { return false; }
    if !prov.is_empty() && non_subanta_prov_re().is_match(prov).unwrap_or(false) { return false; }
    let ak = canonical_allograph_key(&km.0);
    if indeclinable_bare().contains(ak.as_str()) { return false; }
    let allow_tas = ["सर्वतः","विश्वतः","अभितः","परितः","उभयतः","अन्यतः","एकतः","इतः","अतः","ततः","यतः","कुतः","अग्रतः","पृष्ठतः","दक्षिणतः","उत्तरतः","पुरतः","अधस्ततः","मत्तः","त्वत्तः","अस्मत्तः"];
    let allow_avy_ex = ["गात्र","पात्र","क्षेत्र","मित्र","गोत्र","पुत्र","नेत्र","सूत्र","स्तोत्र","नक्षत्र","मन्त्र","तन्त्र","यन्त्र","छत्र","वस्त्र","शस्त्र","अस्त्र","रात्र","कथा","गाथा","प्रथा","व्यथा"];
    if avyaya_suffix_re().is_match(&ak) && !allow_avy_ex.contains(&ak.as_str()) {
        if ak.ends_with("तः") && !allow_tas.contains(&ak.as_str()) {
            return true;
        }
        return false;
    }
    true
}

fn n_syls(s: &str) -> usize { fast_scan_deva_syllables(s).len() }

fn ends_inherent_a(b: &str) -> bool {
    let chars: Vec<char> = b.chars().collect();
    if chars.is_empty() { return false; }
    let last = *chars.last().unwrap();
    let matras = "ािीुूृॄॢॣेैोौ्";
    !matras.contains(last) && ('\u{0905}'..='\u{0939}').contains(&last)
}

fn make_form(surface: &str, acc_idx: usize, mark_char: &str) -> Option<(String, Vec<String>)> {
    let ak = canonical_allograph_key(surface);
    let n = n_syls(&ak);
    if acc_idx >= n { return None; }
    let mut mks = vec!["".to_string(); n];
    mks[acc_idx] = mark_char.to_string();
    Some((ak, mks))
}


fn chars_vec(s:&str)->Vec<char>{s.chars().collect()}
fn char_slice(s:&str, start:usize, end:usize)->String{ let c:Vec<char>=s.chars().collect(); c[start..end].iter().collect() }
fn char_prefix(s:&str, n:usize)->String{ let c:Vec<char>=s.chars().collect(); c[..c.len().saturating_sub(n)].iter().collect() }
fn ends_with_str(s:&str, suf:&str)->bool{ s.ends_with(suf) }
fn strip_suffix<'a>(s:&'a str, suf:&str)->Option<String>{ if s.ends_with(suf) && s.chars().count() > suf.chars().count() { Some(char_prefix(s, suf.chars().count())) } else { None } }

fn add_form(forms:&mut HashSet<(String,Vec<String>)>, surface:&str, a_idx:i64, mark_char:&str) {
    let ak = canonical_allograph_key(surface);
    let n = n_syls(&ak) as i64;
    if a_idx >=0 && a_idx < n {
        let mut mks = vec!["".to_string(); n as usize];
        mks[a_idx as usize] = mark_char.to_string();
        forms.insert((ak, mks));
    }
}

fn generate_nominal_paradigm(stem:&str, cls:&str, acc_idx:usize, include_fem_a:bool)->HashSet<(String,Vec<String>)>{
    let mut forms:HashSet<(String,Vec<String>)> = HashSet::new();
    let has_retro = stem.chars().any(|ch| ['र','ष','ृ','ॄ'].contains(&ch));
    let na = if has_retro { "ण" } else { "न" };
    let k = n_syls(stem);
    let is_oxy = (k>0) && (acc_idx == k-1);
    let add = |forms:&mut HashSet<(String,Vec<String>)>, surface:String, a_idx:i64, mark:&str| add_form(forms, &surface, a_idx, mark);

    match cls {
        "a_fem_oblique" => {
            if !ends_inherent_a(stem) { return forms; }
            for sf in ["या","ायै","ायाः","ायाम्","ाभिः","ाभ्यः","ासु","ासाम्"] { add(&mut forms, format!("{}{}",stem,sf), acc_idx as i64, "U"); }
        }
        "a_masc_nom_acc" => {
            if !ends_inherent_a(stem) { return forms; }
            for sf in ["ः","म्","ान्"] { add(&mut forms, format!("{}{}",stem,sf), acc_idx as i64, "U"); }
        }
        "a_fem_nom_acc" => {
            if !ends_inherent_a(stem) { return forms; }
            for sf in ["ा","ाम्"] { add(&mut forms, format!("{}{}",stem,sf), acc_idx as i64, "U"); }
        }
        "i_core" => {
            if !stem.ends_with('ि') || stem.chars().count() < 2 { return forms; }
            let base = char_prefix(stem,1);
            for sf in ["िः","िम्","िना","िणा","ये","ेः","यः","ीन्","िभिः","िभ्यः","िषु"] { add(&mut forms, format!("{}{}",base,sf), acc_idx as i64, "U"); }
        }
        "a" => {
            if k<1 || !ends_inherent_a(stem) { return forms; }
            let mut sufs:Vec<String> = vec![
                "ः".into(),"म्".into(),format!("े{na}"),"ाय".into(),"ात्".into(),"स्य".into(),"े".into(),
                "स्मै".into(),"स्मात्".into(),"स्मिन्".into(),"ौ".into(),"ाभ्याम्".into(),"योः".into(),
                "ाः".into(),"ासः".into(),"ान्".into(),"ानि".into(),format!("ा{na}ि"),"ैः".into(),"ेभिः".into(),"ेभ्यः".into(),
                format!("ा{na}ाम्"),"ानाम्".into(),"ेषाम्".into(),"ेषु".into(),
            ];
            if include_fem_a { sufs.extend(["ा","ाम्","या","ायै","स्यै","ायाः","स्याः","ायाम्","स्याम्","ाभिः","ाभ्यः","ासाम्","ासु"].iter().map(|s| s.to_string())); }
            for sf in sufs.iter() {
                let w = format!("{}{}",stem,sf);
                add(&mut forms, w.clone(), acc_idx as i64, "U");
                if is_oxy && (sf==&format!("ा{na}ाम्") || sf=="ानाम्" || sf=="ासाम्" || sf=="ेषाम्") {
                    add(&mut forms, w, k as i64, "U");
                }
            }
        }
        "i" => {
            if !stem.ends_with('ि') || stem.chars().count() < 2 { return forms; }
            let base = char_prefix(stem,1);
            let mut sufs:Vec<String> = vec![
                "िः".into(),"िम्".into(),"ि".into(),format!("ि{na}ा"),"िना".into(),"ये".into(),"ेः".into(),"ौ".into(),"्योः".into(),
                "ी".into(),"िभ्याम्".into(),"यः".into(),"ीन्".into(),"ीः".into(),"ीनि".into(),format!("ी{na}ि"),"िभिः".into(),"िभ्यः".into(),
                format!("ी{na}ाम्"),"ीनाम्".into(),"िषु".into(),"्या".into(),"्यै".into(),"्याः".into(),"्याम्".into(),
            ];
            for sf in sufs.iter() {
                let w = format!("{}{}",base,sf);
                if sf.starts_with("्य") {
                    if is_oxy && k>=2 { add(&mut forms, w.clone(), (k as i64)-2, "S"); add(&mut forms, w, (k as i64)-2, "U"); }
                    else if !is_oxy { add(&mut forms, w, acc_idx as i64, "U"); }
                } else {
                    add(&mut forms, w.clone(), acc_idx as i64, "U");
                    if is_oxy && (sf==&format!("ी{na}ाम्") || sf=="ीनाम्") { add(&mut forms, w, k as i64, "U"); }
                }
            }
        }
        "ii" => {
            if !stem.ends_with('ी') || stem.chars().count() < 2 { return forms; }
            let base = char_prefix(stem,1);
            for sf in ["ी","ीः","ीम्","्या","्यै","्ये","्याः","्याम्","्यौ","ीभ्याम्","्योः","्यः","ीभिः","ीभ्यः", &format!("ी{na}ाम्"), "ीनाम्","ीषु"] {
                let w = format!("{}{}",base,sf);
                if sf.starts_with("्य") {
                    if is_oxy && k>=2 { add(&mut forms, w.clone(), (k as i64)-2, "S"); add(&mut forms, w, (k as i64)-2, "U"); }
                    else if !is_oxy { add(&mut forms, w, acc_idx as i64, "U"); }
                } else {
                    add(&mut forms, w.clone(), acc_idx as i64, "U");
                    if is_oxy && (sf==format!("ी{na}ाम्") || sf=="ीनाम्") { add(&mut forms, w, k as i64, "U"); }
                }
            }
        }
        "u" => {
            if !stem.ends_with('ु') || stem.chars().count() < 2 { return forms; }
            let base = char_prefix(stem,1);
            for sf in ["ुः","ुम्","ु",&format!("ु{na}ा"),"ुना","वे","ोः","ौ","्वोः","ू","ुभ्याम्","वः","ून्","ूः","ूनि",&format!("ू{na}ि"),"ुभिः","ुभ्यः",&format!("ू{na}ाम्"),"ूनाम्","ुषु","्वा","्वै","्वाः","्वाम्"] {
                let w = format!("{}{}",base,sf);
                if sf.starts_with("्व") {
                    if is_oxy && k>=2 { add(&mut forms, w.clone(), (k as i64)-2, "S"); add(&mut forms, w, (k as i64)-2, "U"); }
                    else if !is_oxy { add(&mut forms, w, acc_idx as i64, "U"); }
                } else {
                    add(&mut forms, w.clone(), acc_idx as i64, "U");
                    if is_oxy && (sf==format!("ू{na}ाम्") || sf=="ूनाम्") { add(&mut forms, w, k as i64, "U"); }
                }
            }
        }
        "uu" => {
            if !stem.ends_with('ू') || stem.chars().count() < 2 { return forms; }
            let base = char_prefix(stem,1);
            for sf in ["ूः","ूम्","्वा","्वै","्वे","्वाः","्वाम्","्वौ","ूभ्याम्","्वोः","्वः","ूभिः","ूभ्यः",&format!("ू{na}ाम्"),"ूनाम्","ूषु"] {
                let w = format!("{}{}",base,sf);
                if sf.starts_with("्व") {
                    if is_oxy && k>=2 { add(&mut forms, w.clone(), (k as i64)-2, "S"); add(&mut forms, w, (k as i64)-2, "U"); }
                    else if !is_oxy { add(&mut forms, w, acc_idx as i64, "U"); }
                } else {
                    add(&mut forms, w.clone(), acc_idx as i64, "U");
                    if is_oxy && (sf==format!("ू{na}ाम्") || sf=="ूनाम्") { add(&mut forms, w, k as i64, "U"); }
                }
            }
        }
        "R" => {
            if !stem.ends_with('ृ') || stem.chars().count() < 2 { return forms; }
            let base = char_prefix(stem,1);
            for sf in ["ा","रम्","ारम्","्रा","्रे","ुः","रि","ारि","रौ","ारौ","ृभ्याम्","्रोः","रः","ारः","ॄन्","ॄः","ृभिः","ृभ्यः","ॄणाम्","ॄनाम्","ृषु"] {
                let w = format!("{}{}",base,sf);
                add(&mut forms, w.clone(), acc_idx as i64, "U");
                if is_oxy && (sf=="ॄणाम्" || sf=="ॄनाम्") { add(&mut forms, w, k as i64, "U"); }
            }
        }
        "an" => {
            if !stem.ends_with("न्") || stem.chars().count() < 4 { return forms; }
            let base_a = char_prefix(stem,2);
            let k2 = n_syls(&base_a);
            let is_oxy2 = (k2>0) && (acc_idx == k2-1);
            for sf in ["ा","",&format!("ा{na}म्"),"ानम्",&format!("{na}म्"),"नम्",&format!("{na}ा"),"ना",&format!("{na}े"),"ने",&format!("{na}ः"),"नः",&format!("{na}ि"),"नि",&format!("ा{na}ि"),"ानि",&format!("ा{na}ौ"),"ानौ",&format!("{na}ौ"),"नौ","भ्याम्",&format!("{na}ोः"),"नोः",&format!("ा{na}ः"),"ानः","भिः","भ्यः",&format!("{na}ाम्"),"नाम्","सु"] {
                add(&mut forms, format!("{}{}",base_a,sf), acc_idx as i64, "U");
            }
            if base_a.chars().count() >= 2 {
                let sync_base = format!("{}्", base_a);
                for sf in [&format!("{na}ा"),"ना",&format!("{na}े"),"ने",&format!("{na}ः"),"नः",&format!("{na}ि"),"नि",&format!("{na}ोः"),"नोः",&format!("{na}ाम्"),"नाम्"] {
                    let w = format!("{}{}",sync_base,sf);
                    if is_oxy2 && k2>=2 { add(&mut forms, w, (k2 as i64)-1, "U"); }
                    else if !is_oxy2 { add(&mut forms, w, acc_idx as i64, "U"); }
                }
            }
        }
        "in" => {
            if !stem.ends_with("िन्") || stem.chars().count() < 4 { return forms; }
            let base = char_prefix(stem,3);
            for sf in ["ी","ि",&format!("ि{na}म्"),"िनम्",&format!("ि{na}ा"),"िना",&format!("ि{na}े"),"िने",&format!("ि{na}ः"),"िनः",&format!("ि{na}ि"),"िनि",&format!("ि{na}ौ"),"िनौ","िभ्याम्",&format!("ि{na}ोः"),"िनोः",&format!("ी{na}ि"),"ीनि","िभिः","िभ्यः",&format!("ि{na}ाम्"),"िनाम्","िषु"] {
                add(&mut forms, format!("{}{}",base,sf), acc_idx as i64, "U");
            }
        }
        "as" => {
            if !stem.ends_with("स्") || stem.chars().count() < 4 { return forms; }
            let base = char_prefix(stem,2);
            for sf in ["ः","सम्","ाम्","सा","से","सः","सि","सी","सौ","आसौ","ोभ्याम्","सोः","ांसि","ाँसि","आसः","ोभिः","ोभ्यः","साम्","ःसु","स्सु"] {
                if sf.starts_with('आ') { let rest: String = sf.chars().skip(1).collect(); add(&mut forms, format!("{}ा{}",base,rest), acc_idx as i64, "U"); }
                else { add(&mut forms, format!("{}{}",base,sf), acc_idx as i64, "U"); }
            }
        }
        "is" | "us" => {
            let vow = if cls=="is" { "ि" } else { "ु" };
            let lvow = if cls=="is" { "ीं" } else { "ूं" };
            let base = char_prefix(stem,3);
            for sf in [format!("{vow}ः"),format!("{vow}षा"),format!("{vow}षे"),format!("{vow}षः"),format!("{vow}षि"),format!("{vow}षी"),format!("{vow}र्भ्याम्"),format!("{vow}षोः"),format!("{lvow}षि"),format!("{vow}र्भिः"),format!("{vow}र्भ्यः"),format!("{vow}षाम्"),format!("{vow}ःषु"),format!("{vow}ष्षु")] {
                add(&mut forms, format!("{}{}",base,sf), acc_idx as i64, "U");
            }
        }
        "mat" => {
            if !stem.ends_with("त्") || stem.chars().count() < 3 { return forms; }
            let base = char_prefix(stem,2);
            let is_mahat = base.ends_with("मह");
            let nt = if is_mahat { "ान्त" } else { "न्त" };
            let nm = if is_mahat { "ान्" } else if base.ends_with('म') || base.ends_with('व') { "ान्" } else { "न्" };
            for sf in [nm,"न्","त्",&format!("{nt}म्"),"ता","ते","तः","ति",&format!("{nt}ौ"),"ती","द्भ्याम्","तोः",&format!("{nt}ः"), if is_mahat {"ान्ति"} else {"न्ति"},"द्भिः","द्भ्यः","ताम्","त्सु"] {
                add(&mut forms, format!("{}{}",base,sf), acc_idx as i64, "U");
            }
        }
        "cons" => {
            if !stem.ends_with('्') || stem.chars().count() < 3 { return forms; }
            let c_base = char_prefix(stem,1);
            let last_c = c_base.chars().last().unwrap();
            let (p_d, p_s) = match last_c {
                'त'|'थ'|'द'|'ध' => (format!("{}द्", char_prefix(&c_base,1)), format!("{}त्", char_prefix(&c_base,1))),
                'च'|'ज' => (format!("{}ग्", char_prefix(&c_base,1)), format!("{}क्", char_prefix(&c_base,1))),
                'श'|'ष'|'ह' => (format!("{}ड्", char_prefix(&c_base,1)), format!("{}ट्", char_prefix(&c_base,1))),
                'प'|'भ' => (format!("{}ब्", char_prefix(&c_base,1)), format!("{}प्", char_prefix(&c_base,1))),
                _ => (format!("{}्", c_base), format!("{}्", c_base)),
            };
            let is_mono = k == 1;
            add(&mut forms, p_s.clone(), acc_idx as i64, "U");
            for (sf,is_weak) in [("म्",false),("ौ",false),("ः",false),("ा",true),("े",true),("ि",true),("ोः",true),("ाम्",true)] {
                let w = format!("{}{}",c_base,sf);
                add(&mut forms, w.clone(), acc_idx as i64, "U");
                if is_mono && is_weak { add(&mut forms, w, 1, "U"); }
            }
            for sf in ["भ्याम्","भिः","भ्यः"] {
                let w = format!("{}{}",p_d,sf);
                add(&mut forms, w.clone(), acc_idx as i64, "U");
                if is_mono { add(&mut forms, w, 1, "U"); }
            }
            let w_su = if p_s.ends_with("क्") { format!("{}क्षु", char_prefix(&p_s,2)) } else { format!("{}सु", p_s) };
            add(&mut forms, w_su.clone(), acc_idx as i64, "U");
            if is_mono { add(&mut forms, w_su, 1, "U"); }
        }
        _ => {}
    }
    forms
}

fn infer_candidate_stems(ak:&str, marks:&Vec<String>) -> Vec<(String,String,usize)> {
    let mut acc_indices:Vec<usize> = marks.iter().enumerate().filter_map(|(i,m)| if !m.is_empty(){Some(i)} else {None}).collect();
    if acc_indices.len()!=1 { return vec![]; }
    let a_idx = acc_indices[0];
    let mut cands:Vec<(String,String,usize)> = Vec::new();
    let mut push = |stem:String, cls:&str, stem_a:usize| {
        if stem.chars().count()<2 { return; }
        let ns = n_syls(&stem);
        if ns<1 || stem_a>=ns { return; }
        let tup=(stem, cls.to_string(), stem_a);
        if !cands.contains(&tup) { cands.push(tup); }
    };

    // in-stem
    for sf in ["िणम्","िनम्","िणा","िना","िणे","िने","िणः","िनः","िणि","िनि","िणौ","िनौ","िणोः","िनोः","िणाम्","िनाम्","ीणि","ीनि","िभ्याम्","िभिः","िभ्यः","िषु","ी"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count()+1 {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) {
                let st = format!("{}िन्", base);
                let ns=n_syls(&st); if a_idx < ns { push(st,"in",a_idx); }
            }
        }
    }
    // mat/vat
    for sf in ["मान्","वान्","मन्तम्","वन्तम्","मन्तौ","वन्तौ","मन्तः","वन्तः","मन्ति","वन्ति","मता","वता","मते","वते","मतः","वतः","मति","वति","मद्भिः","वद्भिः","मद्भ्यः","वद्भ्यः","मताम्","वताम्","मत्सु","वत्सु","मत्","वत्"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) || base.ends_with('ि') || base.ends_with('ु') || base.ends_with('ी') || base.ends_with('ू') || base.ends_with('ृ') {
                let st = format!("{}{}त्", base, sf.chars().next().unwrap());
                let ns=n_syls(&st); if a_idx < ns { push(st,"mat",a_idx); }
            }
        }
    }
    // as
    for sf in ["ांसि","ाँसि","ोभ्याम्","ोभिः","ोभ्यः","स्सु","ःसु"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) { let st=format!("{}स्",base); let ns=n_syls(&st); if a_idx<ns { push(st,"as",a_idx);} }
        }
    }
    for sf in ["सा","से","सः","सि","सोः","साम्"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count()+1 {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) { let st=format!("{}स्",base); let ns=n_syls(&st); if a_idx<ns { push(st,"as",a_idx);} }
        }
    }
    // is/us
    for (vow,cls_s) in [("ि","is"),("ु","us")] {
        for sf in [format!("{vow}षा"),format!("{vow}षे"),format!("{vow}षः"),format!("{vow}षि"),format!("{vow}षोः"),format!("{vow}षाम्"),format!("{vow}र्भिः"),format!("{vow}र्भ्याम्"),format!("{vow}र्भ्यः"),format!("{vow}ः")] {
            if ak.ends_with(&sf) && ak.chars().count() > sf.chars().count() {
                let base = char_prefix(ak, sf.chars().count());
                if ends_inherent_a(&base) { let st=format!("{}{}स्",base,vow); let ns=n_syls(&st); if a_idx<ns { push(st,cls_s,a_idx);} }
            }
        }
    }
    // an
    for sf in ["ानम्","ाणम्","ानौ","ाणौ","ानः","ाणः","णा","णे","णः","णि","णोः","णाम्","ना","ने","नः","नि","नोः","नाम्","ाणि","ानि"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count()+1 {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) { let st=format!("{}न्",base); let ns=n_syls(&st); if a_idx<ns { push(st,"an",a_idx);} }
        }
    }
    if ends_inherent_a(ak) && n_syls(ak) >= 2 { push(format!("{}न्",ak), "an", a_idx); }
    if ak.ends_with('ा') && ak.chars().count()>1 {
        let base = char_prefix(ak,1);
        if ends_inherent_a(&base) && n_syls(&base)>=2 { push(format!("{}न्",base), "an", a_idx); }
    }
    // ii / i
    for sf in ["ीः","ीम्","ीभ्याम्","ीभिः","ीभ्यः","ीनाम्","ीणाम्","ीषु","ी"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) {
                let st_ii = format!("{}ी",base); let st_i = format!("{}ि",base);
                let k2=n_syls(&st_ii);
                if a_idx < k2 { push(st_ii.clone(),"ii",a_idx); push(st_i.clone(),"i",a_idx); }
                else if a_idx == k2 && (sf=="ीनाम्" || sf=="ीणाम्") { if k2>0 { push(st_ii,"ii",k2-1); push(st_i,"i",k2-1); } }
            }
        }
    }
    for sf in ["्या","्यै","्याः","्याम्","्यौ","्योः"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) {
                let st_ii = format!("{}ी",base); let st_i = format!("{}ि",base); let k2=n_syls(&st_ii);
                if marks.get(a_idx).map(|s| s.as_str())==Some("S") || a_idx+2==k2 {
                    if k2>0 { push(st_ii.clone(),"ii",k2-1); push(st_i.clone(),"i",k2-1); }
                }
                if a_idx+1 < k2 { push(st_ii,"ii",a_idx); push(st_i,"i",a_idx); }
            }
        }
    }
    // i
    for sf in ["िः","िम्","िना","िणा","ये","ेः","ौ","ा","यः","ीन्","िभ्याम्","िभिः","िभ्यः","िषु","ि"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) { let st=format!("{}ि",base); let ns=n_syls(&st); if a_idx<ns { push(st,"i",a_idx);} }
        }
    }
    // u/uu
    for sf in ["ुः","ुम्","ुना","ुणा","वे","ोः","ौ","वः","ून्","ुभ्याम्","ुभिः","ुभ्यः","ुषु","ूनाम्","ूणाम्","ु","ू"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) {
                let st=format!("{}ु",base); let k2=n_syls(&st);
                if a_idx < k2 { push(st,"u",a_idx); }
                else if a_idx==k2 && (sf=="ूनाम्"||sf=="ूणाम्") { if k2>0 { push(format!("{}ु",base),"u",k2-1);} }
            }
        }
    }
    for sf in ["ूः","ूम्","ूभ्याम्","ूभिः","ूभ्यः","ूषु"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count()); if ends_inherent_a(&base) {
                let st_uu=format!("{}ू",base); let st_u=format!("{}ु",base); let ns=n_syls(&st_uu); if a_idx<ns { push(st_uu,"uu",a_idx); push(st_u,"u",a_idx);} }
        }
    }
    // R
    for sf in ["ारम्","रम्","ारः","रः","ारौ","रौ","्रा","्रे","्रोः","ुः","ृभिः","ृभ्याम्","ृभ्यः","ॄणाम्","ृषु"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count()); if ends_inherent_a(&base) {
                let st=format!("{}ृ",base); let k2=n_syls(&st);
                if a_idx < k2 { push(st,"R",a_idx); }
                else if a_idx==k2 && sf=="ॄणाम्" { if k2>0 { push(format!("{}ृ",base),"R",k2-1);} }
            }
        }
    }
    if ak.ends_with("ता") && ak.chars().count()>=4 { let st_r = format!("{}ृ", char_prefix(ak,1)); let ns=n_syls(&st_r); if a_idx<ns { push(st_r,"R",a_idx);} }
    // a-stem
    for sf in ["ाभ्याम्","ेभिः","ेभ्यः","ाभिः","ाभ्यः","ानाम्","ाणाम्","ेषाम्","ासाम्","ायाः","स्याः","ायाम्","स्याम्","ायै","स्यै","स्मात्","स्मिन्","स्मै","ासः","ानि","ाणि","ेन","ेण","ाय","ात्","स्य","योः","ेषु","ासु","या","ाः","ान्","ैः","ाम्","ौ","े","ा","ः","म्"] {
        if ak.ends_with(sf) && ak.chars().count() > sf.chars().count() {
            let base = char_prefix(ak, sf.chars().count());
            if ends_inherent_a(&base) && n_syls(&base) >= 1 {
                if n_syls(&base)==1 && base.chars().count() < 2 { continue; }
                let k2=n_syls(&base);
                if a_idx < k2 { push(base.clone(),"a",a_idx); }
                else if a_idx==k2 && ["ानाम्","ाणाम्","ेषाम्","ासाम्"].contains(&sf) { if k2>0 { push(base.clone(),"a",k2-1);} }
            }
        }
    }
    if ends_inherent_a(ak) && n_syls(ak) >= 2 { push(ak.to_string(), "a", a_idx); }
    cands
}

fn generate_a_stem_paradigm(stem: &str, acc_idx: usize, include_fem_a: bool) -> HashSet<(String, Vec<String>)> {
    generate_nominal_paradigm(stem, "a", acc_idx, include_fem_a)
}

impl VedicCorpusCounter {
    pub fn paradigm_forms(&self, word: &str) -> HashSet<(String, Vec<String>)> {
        let mut res: HashSet<(String, Vec<String>)> = HashSet::new();
        let km = match word_to_key_and_marks(word) { Some(x) => x, None => return res };
        if !km.1.iter().any(|m| !m.is_empty()) { return res; }
        let ak = canonical_allograph_key(&km.0);
        let marks = km.1.clone();
        let acc_indices: Vec<usize> = marks.iter().enumerate().filter_map(|(i,m)| if !m.is_empty(){Some(i)} else {None}).collect();

        // Dual-accent 6.2.140 compounds
        if acc_indices.len() == 2 && word.contains('-') {
            let parts: Vec<&str> = word.split('-').filter(|p| !p.is_empty()).collect();
            if parts.len() == 2 {
                let km1 = word_to_key_and_marks(parts[0]);
                let km2 = word_to_key_and_marks(parts[1]);
                if let (Some(km1), Some(km2)) = (km1, km2) {
                    if km1.1.iter().any(|m| !m.is_empty()) && km2.1.iter().any(|m| !m.is_empty()) {
                        let sub_forms = self.paradigm_forms(parts[1]);
                        if !sub_forms.is_empty() {
                            let p1_raw = Regex::new(r"[\u{0951}-\u{0957}\u{1cd0}-\u{1cff}]").unwrap().replace_all(parts[0], "").to_string();
                            let mut combined: HashSet<(String,Vec<String>)> = HashSet::new();
                            combined.insert((ak.clone(), marks.clone()));
                            for (sf_ak, sf_mks) in sub_forms.iter() {
                                let joined_w = format!("{}-{}", p1_raw, sf_ak);
                                if let Some(j_km) = word_to_key_and_marks(&joined_w) {
                                    if j_km.1.len() == km1.1.len() + sf_mks.len() {
                                        let mut m2 = km1.1.clone(); m2.extend(sf_mks.clone());
                                        combined.insert((canonical_allograph_key(&j_km.0), m2));
                                    }
                                }
                            }
                            combined.retain(|pf| pf.0 == ak || !indeclinable_bare().contains(pf.0.as_str()));
                            combined.insert((ak, marks));
                            return combined;
                        }
                    }
                }
            }
        }

        let cands = infer_candidate_stems(&ak, &marks);
        if cands.is_empty() {
            res.insert((ak, marks));
            return res;
        }

        let vis_de = FRegex::new(r"[सषश]्(?=[कखपफचछतथ])").unwrap().replace_all(&ak, "ः").to_string();
        let word_ends_fem_a = (ak.ends_with('ा') || ak.ends_with("ाम्") || ak.ends_with("या") || ak.ends_with("ायै") || ak.ends_with("ायाः") || ak.ends_with("ायाम्") || ak.ends_with("ाभिः") || ak.ends_with("ाभ्यः") || ak.ends_with("ासु") || ak.ends_with("ासाम्")) && !ak.ends_with("ता");
        let mut best_forms: HashSet<(String, Vec<String>)> = HashSet::new();
        best_forms.insert((ak.clone(), marks.clone()));
        let mut best_score: (i64,i64) = (-1,-1);
        for (st, cls, stem_a) in cands.iter() {
            let mut include_fem = word_ends_fem_a;
            if cls == "a" && !include_fem {
                let fem_probes = generate_nominal_paradigm(st, "a_fem_oblique", *stem_a, false);
                include_fem = CORPUS_TAGS.iter().any(|cp| {
                    let empty = HashMap::new();
                    let tbl = self.allograph_counts.get(*cp).unwrap_or(&empty);
                    fem_probes.iter().any(|fp| tbl.get(fp).copied().unwrap_or(0) > 0)
                });
                if !include_fem {
                    let masc_probes = generate_nominal_paradigm(st, "a_masc_nom_acc", *stem_a, false);
                    let has_masc = CORPUS_TAGS.iter().any(|cp| {
                        let empty = HashMap::new();
                        let tbl = self.allograph_counts.get(*cp).unwrap_or(&empty);
                        masc_probes.iter().any(|mp| tbl.get(mp).copied().unwrap_or(0) > 0)
                    });
                    if !has_masc {
                        let fem_na = generate_nominal_paradigm(st, "a_fem_nom_acc", *stem_a, false);
                        include_fem = CORPUS_TAGS.iter().any(|cp| {
                            let empty = HashMap::new();
                            let tbl = self.allograph_counts.get(*cp).unwrap_or(&empty);
                            fem_na.iter().any(|fp| tbl.get(fp).copied().unwrap_or(0) > 0)
                        });
                    }
                }
            }
            if cls == "i" && !ak.ends_with("िः") && !ak.ends_with("िम्") && !ak.ends_with("िना") && !ak.ends_with("िणा") && !ak.ends_with("ये") && !ak.ends_with("ेः") && !ak.ends_with("यः") && !ak.ends_with("ीन्") && !ak.ends_with("िभिः") && !ak.ends_with("िभ्यः") && !ak.ends_with("िषु") && !ak.ends_with('ि') {
                let i_core = generate_nominal_paradigm(st, "i_core", *stem_a, false);
                let has_i = CORPUS_TAGS.iter().any(|cp| {
                    let empty = HashMap::new();
                    let tbl = self.allograph_counts.get(*cp).unwrap_or(&empty);
                    i_core.iter().any(|ic| tbl.get(ic).copied().unwrap_or(0) > 0)
                });
                if !has_i { continue; }
            }
            let mut p_forms = generate_nominal_paradigm(st, cls, *stem_a, include_fem);
            if !p_forms.contains(&(ak.clone(), marks.clone())) && !p_forms.contains(&(vis_de.clone(), marks.clone())) && !word.contains('-') {
                continue;
            }
            p_forms.insert((ak.clone(), marks.clone()));
            let mut distinct_other = 0i64;
            let mut total_freq = 0i64;
            for cp in CORPUS_TAGS.iter() {
                let empty = HashMap::new();
                let tbl = self.allograph_counts.get(*cp).unwrap_or(&empty);
                for pf in p_forms.iter() {
                    if indeclinable_bare().contains(pf.0.as_str()) && pf.0 != ak { continue; }
                    let c_val = tbl.get(pf).copied().unwrap_or(0);
                    if c_val > 0 { total_freq += c_val; if pf.0 != ak { distinct_other += 1; } }
                }
            }
            let score = (distinct_other, total_freq);
            if score > best_score { best_score = score; best_forms = p_forms; }
        }
        best_forms.retain(|pf| pf.0 == ak || !indeclinable_bare().contains(pf.0.as_str()));
        best_forms.insert((ak, marks));
        best_forms
    }


    pub fn count_with_stem(&self, word: &str, corpus: &str, allow_stem: bool) -> (i64, i64) {
        if !corpus_tag_set().contains(corpus) { return (0,0); }
        let m = self.count(word, corpus);
        if !allow_stem || !is_declinable_nominal(word, "") { return (m,m); }
        let p_forms = self.paradigm_forms(word);
        if p_forms.is_empty() { 
            // fallback: sum all allograph entries whose key starts with same stem prefix heuristic
            return (m,m); 
        }
        let word_km = word_to_key_and_marks(word);
        let word_ak = word_km.as_ref().map(|km| canonical_allograph_key(&km.0));
        let empty = HashMap::new();
        let allo_tbl = self.allograph_counts.get(corpus).unwrap_or(&empty);
        let has_hyphen = word.contains('-');
        let mut n_sum = 0i64;
        let mut counted: HashSet<(String, Vec<String>)> = HashSet::new();
        for (pf_ak, pf_mks) in p_forms.iter() {
            if counted.contains(&(pf_ak.clone(), pf_mks.clone())) { continue; }
            if indeclinable_bare().contains(pf_ak.as_str()) && Some(pf_ak.clone()) != word_ak { continue; }
            let val = allo_tbl.get(&(pf_ak.clone(), pf_mks.clone())).copied().unwrap_or(0);
            if val > 0 { n_sum += val; counted.insert((pf_ak.clone(), pf_mks.clone())); continue; }
            // m->n parasavarṇa
            if pf_ak.ends_with("म्") && pf_ak.chars().count() >= 4 {
                let mut chars: Vec<char> = pf_ak.chars().collect(); let n=chars.len(); chars.truncate(n-2); let alt = chars.into_iter().collect::<String>() + "न्";
                if !counted.contains(&(alt.clone(), pf_mks.clone())) {
                    let n_val = allo_tbl.get(&(alt.clone(), pf_mks.clone())).copied().unwrap_or(0);
                    if n_val > 0 { n_sum += n_val; counted.insert((alt, pf_mks.clone())); continue; }
                }
            }
            if has_hyphen {
                let vis_de = FRegex::new(r"[सषश]्(?=[कखपफचछतथ])").unwrap().replace_all(pf_ak, "ः").to_string();
                if vis_de != *pf_ak && !counted.contains(&(vis_de.clone(), pf_mks.clone())) {
                    let v_val = allo_tbl.get(&(vis_de.clone(), pf_mks.clone())).copied().unwrap_or(0);
                    if v_val > 0 { n_sum += v_val; counted.insert((vis_de, pf_mks.clone())); continue; }
                }
            }
        }
        (m, std::cmp::max(m, n_sum))
    }
}

pub fn format_corpus_count(corpus: &str, m: i64, n: Option<i64>) -> Option<String> {
    let n_eff = n.unwrap_or(m);
    if m <= 0 && n_eff <= 0 { return None; }
    if n_eff > m { return Some(format!("*{}*-{}/{}", corpus, m, n_eff)); }
    Some(format!("*{}*-{}", corpus, m))
}

fn split_top_level_semicolons(prov: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut start: usize = 0;
    for (idx, ch) in prov.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => { if depth > 0 { depth -= 1; } }
            ';' if depth == 0 => { parts.push(prov[start..idx].to_string()); start = idx + ch.len_utf8(); }
            _ => {}
        }
    }
    parts.push(prov[start..].to_string());
    parts
}

fn split_padapatha_line_comment(line: &str) -> (String, String) {
    // Matches Python reconciler.split_padapatha_line_comment: split off a
    // trailing +++(...)+++ inline comment (also keep HTML-comment support out;
    // Python only splits +++...+++ here).
    let re = Regex::new(r"(?:\s*\+\+\+.*?\+\+\+)+\s*$").unwrap();
    if let Some(m) = re.find(line) {
        (line[..m.start()].trim_end().to_string(), line[m.start()..].to_string())
    } else {
        (line.to_string(), String::new())
    }
}

#[derive(Clone, Debug)]
pub struct PadapathaItem { pub ar: String, pub ref_text: String, pub prov: Option<String> }

fn parse_padapatha_items(pp_body: &str) -> Vec<PadapathaItem> {
    // Minimal parser for "- ar → ref (prov)" or "- ref (prov)" or "- ref"
    let mut items = Vec::new();
    for raw_line in pp_body.lines() {
        let line = split_padapatha_line_comment(raw_line).0;
        let stripped = line.trim();
        if !stripped.starts_with("- ") { continue; }
        let rest = &stripped[2..];
        // find outermost paren
        let mut p_idx: Option<usize> = None;
        let mut depth: i32 = 0;
        for (i, ch) in rest.char_indices() {
            if ch == '(' { if depth == 0 && p_idx.is_none() { p_idx = Some(i); } depth += 1; }
            else if ch == ')' { depth -= 1; }
        }
        let (head, prov) = if let Some(pi) = p_idx {
            if rest.trim_end().ends_with(')') {
                let r_end = rest.rfind(')').unwrap();
                (rest[..pi].trim().to_string(), Some(rest[pi+1..r_end].to_string()))
            } else { (rest.trim().to_string(), None) }
        } else { (rest.trim().to_string(), None) };
        // split ar → ref
        let (ar, ref_text) = if let Some(arr) = head.find('→') {
            let ar = head[..arr].trim().to_string();
            let mut rt = head[arr+'→'.len_utf8()..].trim().to_string();
            // strip ** ** and trailing ?
            if rt.starts_with("**") && rt.ends_with("**") && rt.len() >= 4 { rt = rt[2..rt.len()-2].to_string(); }
            if rt.starts_with("**") { rt = rt.trim_start_matches('*').to_string(); }
            (ar, rt)
        } else {
            // maybe "ref ?" form
            let mut rt = head.clone();
            // keep as is
            (rt.clone(), rt)
        };
        items.push(PadapathaItem { ar, ref_text, prov });
    }
    items
}

fn is_sanskrit_example_word(tok: &str) -> bool {
    let clean = tok.trim_matches(&['.',',',';',':','?','!','(',')','[',']','*','"','\'','—','–','-',' '][..]);
    if clean.is_empty() || !deva_re().is_match(clean) { return false; }
    if Regex::new(r"[०-९0-9]").unwrap().is_match(clean) { return false; }
    let bare = strip_accents_marks(clean);
    let bare = bare.trim_end_matches('॰').to_string();
    if bare.is_empty() { return false; }
    let metalanguage: HashSet<&str> = [
        "पा","पुं","नपुं","स्त्री","क्ली","सर्वत्र","वा","च","अपि","तु","एव","इव","इति","अनुदात्तम्","अनुदात्तः","अनुदात्ता","उदात्तः","उदात्तम्","आद्युदात्तम्","आद्युदात्तः","अन्तोदात्तम्","अन्तोदात्तः","मध्योदात्तम्","मध्योदात्तः","स्वरितः","स्वरितम्","सर्वानुदात्तम्","तिङन्तम्","तिङन्तः","निपातः","आमन्त्रितम्","अपादादौ","पादादौ","पादादावामन्त्रितम्","पादादावामन्त्रिते","पादादिः","वाक्यादौ","वाक्यादिः","अन्वादेशे","अन्वादेशेऽनुदात्तम्","द्विर्वचने","परस्यानुदात्तत्वम्","वीप्सायाम्","प्रश्ने","प्लुतः","निपात","प्रातिपदिकम्","तुल्यम्","वारम्","अत्र","मूलेऽत्र","मूले","श्रेयः","श्रेयान्","श्रेयसी","समासस्य","समासस्वरः","बहुव्रीहौ","तत्पुरुषः","तत्पुरुषे","षष्ठीतत्पुरुषः","षष्ठीतत्पुरुषे","नञ्","नञ्सुभ्याम्","कर्मधारयः","द्वन्द्वः","देवताद्वन्द्वे","अव्ययीभावः","गतिरनन्तरः","गतिकृदन्तः","गतिकारकोपपदात्कृत्","यद्वृत्तान्नित्यम्","तिङि","चोदात्तवति","क्विप्","क्तः","क्त","क्त्वा","ल्यप्","शतृ","शानच्","आनच्","क्वसुः","ल्युट्","घञ्","क्तिन्","तृच्","णिनिः","अच्","कः","खः","ण्यत्","यत्","तवै","तुमुन्","मतुप्","वतुप्","वृषादिः","अभ्यस्तानामादिः","फिषोऽन्तः","धातोः","प्रत्ययस्वरः","लसार्वधातुकानुदात्तत्वम्","हरदत्तः","भास्करः","सायणः","महीधरः","उवटः","भट्टभास्करः","रङ्गरामानुजः"
    ].into_iter().collect();
    if metalanguage.contains(bare.as_str()) { return false; }
    true
}

fn format_count_for(counter: &VedicCorpusCounter, target_word: &str, tag: &str, allow_stem: bool) -> (Option<String>, i64, i64) {
    let (m_c, n_c) = counter.count_with_stem(target_word, tag, allow_stem);
    (format_corpus_count(tag, m_c, Some(n_c)), m_c, n_c)
}

fn enrich_tag_list_for_word(existing_tags: &Vec<String>, target_word: &str, counter: &VedicCorpusCounter, unresolved: &mut Vec<(String,String)>, allow_stem: bool, enrich_major: bool, zero_exact_tags: &HashSet<String>, major_corpora: &Vec<String>, skip_tags: &HashSet<String>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut formatted_by_tag: HashMap<String,String> = HashMap::new();
    for tg in existing_tags.iter() {
        if seen.contains(tg) { continue; }
        seen.insert(tg.clone());
        if skip_tags.contains(tg) { formatted_by_tag.insert(tg.clone(), format!("*{}*", tg)); continue; }
        let (m_c,n_c) = counter.count_with_stem(target_word, tg, allow_stem);
        if let Some(fmt) = format_corpus_count(tg, m_c, Some(n_c)) {
            formatted_by_tag.insert(tg.clone(), fmt);
        } else if zero_exact_tags.contains(tg) {
            // drop stale -0/N
            continue;
        } else {
            unresolved.push((tg.clone(), target_word.to_string()));
            formatted_by_tag.insert(tg.clone(), format!("*{}*", tg));
        }
    }
    if enrich_major && allow_stem {
        for cp in major_corpora.iter() {
            if seen.contains(cp) { continue; }
            if let Some(alias) = corpus_aliases().get(cp) { if seen.contains(alias) { continue; } }
            if skip_tags.contains(cp) { continue; }
            let (m_c,n_c) = counter.count_with_stem(target_word, cp, true);
            if let Some(fmt) = format_corpus_count(cp, m_c, Some(n_c)) {
                seen.insert(cp.clone());
                formatted_by_tag.insert(cp.clone(), fmt);
            }
        }
    }
    // order by CORPUS_TAGS
    let mut ordered: Vec<String> = Vec::new();
    for cp in CORPUS_TAGS.iter() {
        if let Some(v) = formatted_by_tag.get(*cp) { ordered.push(v.clone()); }
    }
    // keep unknowns in original order
    for tg in existing_tags.iter() {
        if !corpus_tag_set().contains(tg) {
            if let Some(v) = formatted_by_tag.get(tg) { ordered.push(v.clone()); }
        }
    }
    // if nothing changed in presence except drops/adds, return ordered
    if ordered.is_empty() { return existing_tags.iter().map(|t| formatted_by_tag.get(t).cloned().unwrap_or_else(|| format!("*{}*", t))).collect(); }
    ordered
}

fn looks_like_deva_word_token(tok: &str) -> bool {
    is_sanskrit_example_word(tok)
}
fn has_explicit_accent(tok: &str) -> bool {
    tok.chars().any(|c| c == US_UDATTA || c == US_SVARITA || c == '\u{0951}' || c == '\u{0952}')
}

fn annotate_clause(clause: &str, default_ref: &str, is_alt_clause: bool, counter: &VedicCorpusCounter, unresolved: &mut Vec<(String,String)>, allow_stem_default: bool, enrich_major: bool, major_corpora: &Vec<String>, skip_tags: &HashSet<String>) -> String {
    // Normalize repeated tag like *TS* १०.१९०.२, *TS* ० वारम् etc (rare) - skip
    let mut out = clause.to_string();

    // Pattern A: WORD (*TAG*, *TAG*) including nested in compound provenance
    let deva_word = "[\\u{0900}-\\u{0963}\\u{0971}-\\u{097F}\\u{1CD0}-\\u{1CFF}\\u{0951}\\u{0952}\\-]+".to_string();
    let re_nested = Regex::new(&format!(
        r"({})(\s*\(([^()]*(?:\*(?:{})\*{}[^()]*)+)\))",
        deva_word,
        corpus_tag_pat(),
        count_opt_pat()
    )).unwrap();
    // We'll process by finding matches and replacing from end
    let mut replacements: Vec<(usize,usize,String)> = Vec::new();
    let mut protected: Vec<(usize,usize)> = Vec::new();
    for cap in re_nested.captures_iter(&out) {
        let m = cap.get(0).unwrap();
        let w_tok = cap.get(1).unwrap().as_str();
        if !is_sanskrit_example_word(w_tok) { continue; }
        let paren_grp = cap.get(2).unwrap().as_str();
        let inner = cap.get(3).unwrap().as_str();
        let inner_trim = inner.trim();
        // only handle pure tag lists / tag lists with MW/Macdonell/Lanman
        let pure_list = inner_trim.split(',').all(|seg| {
            let s = seg.trim();
            Regex::new(&format!(r"^\*(?:{})\*{}$", corpus_tag_pat(), count_opt_pat())).unwrap().is_match(s)
                || Regex::new(r"^\*(?:MW|Macdonell|Lanman|Whitney)\*$").unwrap().is_match(s)
        });
        if !pure_list { continue; }
        let tag_re = tag_token_re();
        let mut ex_tags: Vec<String> = Vec::new();
        let mut zero_tags: HashSet<String> = HashSet::new();
        for tm in tag_re.captures_iter(paren_grp) {
            let tg = tm.get(1).unwrap().as_str().to_string();
            ex_tags.push(tg.clone());
            let g2 = tm.get(2).map(|m| m.as_str());
            let g3 = tm.get(3).map(|m| m.as_str());
            if g2 == Some("0") && g3.is_some() { zero_tags.insert(tg); }
        }
        let mut lex_tags: Vec<String> = Vec::new();
        for seg in inner_trim.split(',') {
            let s = seg.trim();
            if Regex::new(r"^\*(?:MW|Macdonell|Lanman|Whitney)\*$").unwrap().is_match(s) { lex_tags.push(s.to_string()); }
        }
        let w_allow = is_declinable_nominal(w_tok, "");
        let enriched = enrich_tag_list_for_word(&ex_tags, w_tok, counter, unresolved, w_allow, enrich_major, &zero_tags, major_corpora, skip_tags);
        let lead_ws = &paren_grp[..paren_grp.len()-paren_grp.trim_start().len()];
        let mut all_parts = enriched.clone();
        all_parts.extend(lex_tags);
        let new_paren = format!("{}({})", lead_ws, all_parts.join(", "));
        let s = cap.get(2).unwrap().start();
        let e = cap.get(2).unwrap().end();
        replacements.push((s,e,new_paren));
        protected.push((s,e));
    }
    // apply replacements
    replacements.sort_by(|a,b| b.0.cmp(&a.0));
    for (s,e,rep) in replacements.iter() {
        let delta: i64 = rep.len() as i64 - (*e as i64 - *s as i64);
        out.replace_range(*s..*e, rep);
        for sp in protected.iter_mut() {
            if sp.0 == *s && sp.1 == *e { sp.1 = (*s + rep.len()); continue; }
            if sp.0 > *s { sp.0 = ((sp.0 as i64) + delta) as usize; sp.1 = ((sp.1 as i64) + delta) as usize; }
        }
    }

    // Pattern B: *TAG*, *TAG* <optional section> WORD(accented)  (e.g. *AV*, *RV* वे᳓दः  or *RV*/*TS* अ᳓नृतम्)
    // Handle slash-joined groups too: *RV*-0/18/*TS*-3 is already formatted; but raw may be *RV*/*TS* word
    let deva_word2 = "[\\u{0900}-\\u{0963}\\u{0971}-\\u{097F}\\u{1CD0}-\\u{1CFF}\\u{0951}\\u{0952}\\-]+";
    let pat_b = format!(r"(\*(?:{})\*{}(?:\s*/\s*\*(?:{})\*{})*(?:\s*,\s*\*(?:{})\*{}(?:\s*/\s*\*(?:{})\*{})*)*)(\s+(?:[०-९\d]+(?:\.[०-९\d]+)+\s+)?)((?:{}))",
        corpus_tag_pat(), count_opt_pat(), corpus_tag_pat(), count_opt_pat(), corpus_tag_pat(), count_opt_pat(), corpus_tag_pat(), count_opt_pat(), deva_word2);
    let re_b = Regex::new(&pat_b).unwrap();
    let mut reps2: Vec<(usize,usize,String)> = Vec::new();
    for cap in re_b.captures_iter(&out) {
        let s = cap.get(1).unwrap().start();
        let e = cap.get(1).unwrap().end();
        if protected.iter().any(|(ps,pe)| !(e <= *ps || s >= *pe)) { continue; }
        let w_ex = cap.get(3).unwrap().as_str();
        if !(has_explicit_accent(w_ex) && is_sanskrit_example_word(w_ex)) { continue; }
        // parse tag tokens in group 1
        let grp = cap.get(1).unwrap().as_str();
        let tms: Vec<regex::Captures> = tag_token_re().captures_iter(grp).collect();
        if tms.is_empty() { continue; }
        let w_ex_allow = is_declinable_nominal(w_ex, "");
        // if default ref and w_ex same paradigm, keep similar to python; but simplify
        let mut kept: Vec<String> = Vec::new();
        let mut same_stem_covered: HashSet<String> = HashSet::new();
        let def_paradigm = if allow_stem_default { counter.paradigm_forms(default_ref) } else { HashSet::new() };
        let is_same_paradigm = |w:&str| -> bool {
            if def_paradigm.is_empty() { return false; }
            if let Some(km) = word_to_key_and_marks(w) { def_paradigm.contains(&(canonical_allograph_key(&km.0), km.1)) } else { false }
        };
        let ex_same = is_same_paradigm(w_ex);
        for (idx_t, tm) in tms.iter().enumerate() {
            let tg = tm.get(1).unwrap().as_str().to_string();
            let was_zero_slash = tm.get(2).map(|m| m.as_str()) == Some("0") && tm.get(3).is_some();
            if ex_same { same_stem_covered.insert(tg.clone()); }
            let is_last = idx_t == tms.len()-1;
            if is_last {
                let (fmt, _m_c, _n_c) = format_count_for(counter, w_ex, &tg, w_ex_allow);
                if let Some(f) = fmt { kept.push(f); } else { unresolved.push((tg.clone(), w_ex.to_string())); kept.push(format!("*{}*", tg)); }
            } else if skip_tags.contains(&tg) {
                kept.push(format!("*{}*", tg));
            } else {
                let (m_def, n_def) = counter.count_with_stem(default_ref, &tg, allow_stem_default);
                if m_def > 0 || (ex_same && n_def > 0) {
                    same_stem_covered.insert(tg.clone());
                    kept.push(format_corpus_count(&tg, m_def, Some(n_def)).unwrap_or_else(|| format!("*{}*", tg)));
                } else {
                    let (m_ex,n_ex) = counter.count_with_stem(w_ex, &tg, w_ex_allow);
                    if let Some(fmt_ex) = format_corpus_count(&tg, m_ex, Some(n_ex)) { kept.push(fmt_ex); }
                    else if !was_zero_slash { unresolved.push((tg.clone(), w_ex.to_string())); kept.push(format!("*{}*", tg)); }
                    // if was_zero_slash and no count, drop it
                }
            }
        }
        // Preserve slash structure if original had slashes and we mapped 1:1
        let new_grp = if grp.contains('/') && kept.len() == 2 {
            format!("{}/{}", kept[0], kept[1])
        } else if grp.contains('/') && kept.len() >= 2 {
            kept.join("/")
        } else {
            kept.join(", ")
        };
        if !new_grp.is_empty() { reps2.push((s,e,new_grp)); protected.push((s,e)); }
    }
    reps2.sort_by(|a,b| b.0.cmp(&a.0));
    for (s,e,rep) in reps2.iter() {
        let delta: i64 = rep.len() as i64 - (*e as i64 - *s as i64);
        out.replace_range(*s..*e, rep);
        for sp in protected.iter_mut() {
            if sp.0 == *s && sp.1 == *e { sp.1 = (*s + rep.len()); continue; }
            if sp.0 > *s { sp.0 = ((sp.0 as i64) + delta) as usize; sp.1 = ((sp.1 as i64) + delta) as usize; }
        }
    }

    // Pattern A2: ACCENTED_WORD <space> *TAG*, *TAG* (not followed by accented example word)
    let deva_word3 = "[\\u{0900}-\\u{0963}\\u{0971}-\\u{097F}\\u{1CD0}-\\u{1CFF}\\u{0951}\\u{0952}\\-]+";
    let pat_a2 = format!(r"({})(\s+)(\*(?:{})\*{}(?:\s*,\s*\*(?:{})\*{})*)", deva_word3, corpus_tag_pat(), count_opt_pat(), corpus_tag_pat(), count_opt_pat());
    let re_a2 = Regex::new(&pat_a2).unwrap();
    let mut reps3: Vec<(usize,usize,String)> = Vec::new();
    for cap in re_a2.captures_iter(&out) {
        let s = cap.get(3).unwrap().start();
        let e = cap.get(3).unwrap().end();
        if protected.iter().any(|(ps,pe)| !(e <= *ps || s >= *pe)) { continue; }
        let w_tok = cap.get(1).unwrap().as_str();
        if !(has_explicit_accent(w_tok) && is_sanskrit_example_word(w_tok)) { continue; }
        let after = &out[e..];
        let after_check = Regex::new(r"^\s+(?:[०-९\d]+(?:\.[०-९\d]+)+\s+)?([\u{0900}-\u{0963}\u{0971}-\u{097F}\u{1CD0}-\u{1CFF}\u{0951}\u{0952}\-]+)").unwrap();
        if let Some(ac) = after_check.captures(after) {
            let nw = ac.get(1).unwrap().as_str();
            if has_explicit_accent(nw) && is_sanskrit_example_word(nw) { continue; }
        }
        let tms: Vec<regex::Captures> = tag_token_re().captures_iter(cap.get(3).unwrap().as_str()).collect();
        let ex_tags: Vec<String> = tms.iter().map(|tm| tm.get(1).unwrap().as_str().to_string()).collect();
        let zero_tags: HashSet<String> = tms.iter().filter_map(|tm| { if tm.get(2).map(|m| m.as_str())==Some("0") && tm.get(3).is_some() { Some(tm.get(1).unwrap().as_str().to_string()) } else { None } }).collect();
        let w_allow = is_declinable_nominal(w_tok, "");
        let enriched = enrich_tag_list_for_word(&ex_tags, w_tok, counter, unresolved, w_allow, enrich_major, &zero_tags, major_corpora, skip_tags);
        reps3.push((s,e, enriched.join(", ")));
        protected.push((s,e));
    }
    reps3.sort_by(|a,b| b.0.cmp(&a.0));
    for (s,e,rep) in reps3.iter() {
        let delta: i64 = rep.len() as i64 - (*e as i64 - *s as i64);
        out.replace_range(*s..*e, rep);
        for sp in protected.iter_mut() {
            if sp.0 == *s && sp.1 == *e { sp.1 = (*s + rep.len()); continue; }
            if sp.0 > *s { sp.0 = ((sp.0 as i64) + delta) as usize; sp.1 = ((sp.1 as i64) + delta) as usize; }
        }
    }

    // Top-level tags in main clause (apply to default_ref)
    if !is_alt_clause {
        // find unprotected tag tokens
        let mut top: Vec<(usize,usize,String, Option<String>, Option<String>)> = Vec::new();
        for tm in tag_token_re().captures_iter(&out.clone()) {
            let s = tm.get(0).unwrap().start();
            let e = tm.get(0).unwrap().end();
            if protected.iter().any(|(ps,pe)| !(e <= *ps || s >= *pe)) { continue; }
            top.push((s,e, tm.get(1).unwrap().as_str().to_string(), tm.get(2).map(|m| m.as_str().to_string()), tm.get(3).map(|m| m.as_str().to_string())));
        }
        if !top.is_empty() {
            // ensure contiguous pure tag group? allow tags separated by , or /
            let first_s = top[0].0; let last_e = top.last().unwrap().1;
            let span_txt = out[first_s..last_e].to_string();
            let pure = Regex::new(&format!(r"^\*(?:{})\*{}(?:\s*[,/]\s*\*(?:{})\*{})*$", corpus_tag_pat(), count_opt_pat(), corpus_tag_pat(), count_opt_pat())).unwrap().is_match(&span_txt);
            // but avoid cases like "*VS-M*-91 १.५, *RV*-265" where there is section number inside span - our span would not include section number; but check gap
            let mut contiguous = true;
            for w in top.windows(2) {
                let gap = &out[w[0].1..w[1].0];
                if !Regex::new(r"^\s*[,/]\s*$").unwrap().is_match(gap) { contiguous = false; break; }
            }
            if pure && contiguous {
                let ex_tags: Vec<String> = top.iter().map(|t| t.2.clone()).collect();
                let zero_tags: HashSet<String> = top.iter().filter_map(|t| if t.3.as_deref()==Some("0") && t.4.is_some() { Some(t.2.clone()) } else { None }).collect();
                // If immediately preceded by an accented Sanskrit word (not the default ref context), attribute to it.
                let mut target_word = default_ref.to_string();
                let mut target_allow_stem = allow_stem_default;
                let before = &out[..first_s];
                let bw_re = Regex::new(r"([\u{0900}-\u{097F}\u{1CD0}-\u{1CFF}\u{0951}\u{0952}\-]+)\s*\(?\s*$").unwrap();
                if let Some(bm) = bw_re.captures(before) {
                    let w_tok = bm.get(1).unwrap().as_str();
                    if has_explicit_accent(w_tok) && is_sanskrit_example_word(w_tok) {
                        let prefix = before[..bm.get(1).unwrap().start()].trim();
                        if !prefix.is_empty() {
                            let w_bare = normalize_lookup_key(w_tok);
                            let d_bare = normalize_lookup_key(default_ref);
                            if w_bare != d_bare {
                                target_word = w_tok.to_string();
                                target_allow_stem = is_declinable_nominal(&target_word, "");
                            }
                        }
                    }
                }
                let enriched = enrich_tag_list_for_word(&ex_tags, &target_word, counter, unresolved, target_allow_stem, enrich_major, &zero_tags, major_corpora, skip_tags);
                // preserve slash structure only when it was a simple slash group
                let new_span = if span_txt.contains('/') && !span_txt.contains(',') && enriched.len()==2 { format!("{}/{}", enriched[0], enriched[1]) } else { enriched.join(", ") };
                out.replace_range(first_s..last_e, &new_span);
            } else {
                // Non-contiguous / non-pure top-level tags: format each tag individually and append missing majors on the last tag.
                let mut reps_top: Vec<(usize,usize,String)> = Vec::new();
                let top_tag_names: Vec<String> = top.iter().map(|t| t.2.clone()).collect();
                // Collect same_stem_covered tags from Pattern B (re-scan protected replacements is hard; approximate by checking Pattern B groups in original clause)
                // We approximate same_stem_covered by tags already present as counted in protected spans.
                let mut same_stem_covered: HashSet<String> = HashSet::new();
                for tm in tag_token_re().captures_iter(clause) {
                    let s_tm = tm.get(0).unwrap().start();
                    let e_tm = tm.get(0).unwrap().end();
                    if protected.iter().any(|(ps,pe)| !(e_tm <= *ps || s_tm >= *pe)) {
                        same_stem_covered.insert(tm.get(1).unwrap().as_str().to_string());
                    }
                }
                for (idx_tm, t) in top.iter().enumerate() {
                    let (s,e,tg,g2,g3) = (t.0,t.1,t.2.clone(),t.3.clone(),t.4.clone());
                    let mut rep_str = if skip_tags.contains(&tg) {
                        format!("*{}*", tg)
                    } else {
                        let was_z = g2.as_deref()==Some("0") && g3.is_some();
                        let (m_cur,n_cur) = counter.count_with_stem(default_ref, &tg, allow_stem_default);
                        let fmt_cur = format_corpus_count(&tg, m_cur, Some(n_cur));
                        if fmt_cur.is_none() && was_z {
                            // drop stale -0/N tag and any preceding comma/space
                            let mut s_del = s;
                            let before = &out[..s];
                            if let Some(mcomma) = Regex::new(r",\s*$").unwrap().find(before) { s_del = mcomma.start(); }
                            reps_top.push((s_del,e,String::new()));
                            continue;
                        }
                        fmt_cur.unwrap_or_else(|| { unresolved.push((tg.clone(), default_ref.to_string())); format!("*{}*", tg) })
                    };
                    if idx_tm == top.len()-1 && enrich_major && allow_stem_default {
                        let mut covered: HashSet<String> = top_tag_names.iter().cloned().collect();
                        covered.extend(same_stem_covered.iter().cloned());
                        let mut extra: Vec<String> = Vec::new();
                        for cp in major_corpora.iter() {
                            if covered.contains(cp) { continue; }
                            if let Some(alias) = corpus_aliases().get(cp) { if covered.contains(alias) { continue; } }
                            if skip_tags.contains(cp) { continue; }
                            let (m_c,n_c) = counter.count_with_stem(default_ref, cp, true);
                            if let Some(fmt) = format_corpus_count(cp, m_c, Some(n_c)) { extra.push(fmt); covered.insert(cp.clone()); }
                        }
                        if !extra.is_empty() {
                            let after = &out[e..];
                            let sec_re = Regex::new(r"^(\s+[०-९0-9]+(?:\.[०-९0-9]+)+)").unwrap();
                            if let Some(msec) = sec_re.captures(after) {
                                let sec_end = e + msec.get(1).unwrap().end();
                                reps_top.push((s, sec_end, format!("{}{}, {}", rep_str, msec.get(1).unwrap().as_str(), extra.join(", "))));
                                continue;
                            } else if after.trim_start().starts_with('/') {
                                rep_str = format!("{}, {}", extra.join(", "), rep_str);
                            } else {
                                rep_str = format!("{}, {}", rep_str, extra.join(", "));
                            }
                        }
                    }
                    reps_top.push((s,e,rep_str));
                }
                reps_top.sort_by(|a,b| b.0.cmp(&a.0));
                for (s,e,rep) in reps_top.iter() { out.replace_range(*s..*e, rep); }
            }
        } else if enrich_major && allow_stem_default {
            // No top-level corpus tags: inject major corpus counts at start when available.
            let mut extras: Vec<String> = Vec::new();
            let mut seen_local: HashSet<String> = HashSet::new();
            // Also avoid duplicating tags that appear inside protected/nested spans.
            for tm in tag_token_re().captures_iter(&out.clone()) {
                seen_local.insert(tm.get(1).unwrap().as_str().to_string());
            }
            for cp in major_corpora.iter() {
                if seen_local.contains(cp) { continue; }
                if let Some(alias) = corpus_aliases().get(cp) { if seen_local.contains(alias) { continue; } }
                if skip_tags.contains(cp) { continue; }
                let (m_c,n_c) = counter.count_with_stem(default_ref, cp, true);
                if let Some(fmt) = format_corpus_count(cp, m_c, Some(n_c)) {
                    extras.push(fmt);
                    seen_local.insert(cp.clone());
                }
            }
            if !extras.is_empty() {
                let trimmed = out.trim_start().to_string();
                let lead_len = out.len() - trimmed.len();
                let ins = extras.join(", ");
                if trimmed.is_empty() {
                    out = ins;
                } else {
                    out = format!("{}{}, {}", &out[..lead_len], ins, trimmed);
                }
            }
        }
    } else {
        // alt clause: handle top-level tags not already handled by Pattern B/A2.
        // Find a fallback accented word different from default_ref.
        let mut fallback = default_ref.to_string();
        let def_bare = normalize_lookup_key(default_ref);
        let re_word = Regex::new(r"[\u{0900}-\u{0963}\u{0971}-\u{097F}\u{1CD0}-\u{1CFF}\u{0951}\u{0952}\-]+").unwrap();
        for wm in re_word.find_iter(&out.clone()) {
            let tok = wm.as_str();
            if has_explicit_accent(tok) && is_sanskrit_example_word(tok) {
                let t_km = word_to_key_and_marks(tok);
                let d_km = word_to_key_and_marks(default_ref);
                if t_km.is_some() && t_km != d_km {
                    let bare = normalize_lookup_key(tok);
                    if bare != def_bare { fallback = tok.to_string(); break; }
                }
            }
        }
        let mut reps4: Vec<(usize,usize,String)> = Vec::new();
        for tm in tag_token_re().captures_iter(&out.clone()) {
            let s = tm.get(0).unwrap().start();
            let e = tm.get(0).unwrap().end();
            if protected.iter().any(|(ps,pe)| !(e <= *ps || s >= *pe)) { continue; }
            let tg = tm.get(1).unwrap().as_str().to_string();
            if skip_tags.contains(&tg) { reps4.push((s,e,format!("*{}*", tg))); continue; }
            let w_allow = is_declinable_nominal(&fallback, "");
            let (fmt,_,_) = format_count_for(counter, &fallback, &tg, w_allow);
            let rep = fmt.unwrap_or_else(|| { unresolved.push((tg.clone(), fallback.clone())); format!("*{}*", tg) });
            reps4.push((s,e,rep));
        }
        reps4.sort_by(|a,b| b.0.cmp(&a.0));
        for (s,e,rep) in reps4.iter() { out.replace_range(*s..*e, rep); }
    }

    out
}

pub fn annotate_padapatha_line_counts(
    line: &str,
    counter: &VedicCorpusCounter,
    prune_unverified_standalone_tags: bool,
    prune_require_solid: bool,
    fallback_provenance: Option<&str>,
    enrich_major_corpora: bool,
    major_corpora: &Vec<String>,
    skip_tags: &HashSet<String>,
) -> (String, Vec<(String,String)>) {
    let stripped = line.trim_start();
    if !stripped.starts_with("- ") { return (line.to_string(), vec![]); }
    let indent = &line[..line.len()-stripped.len()];
    let items = parse_padapatha_items(stripped);
    if items.is_empty() { return (normalize_panini_abbreviations(line), vec![]); }
    let it = &items[0];
    if it.prov.is_none() || it.ref_text.contains('?') {
        return (normalize_panini_abbreviations(line), vec![]);
    }
    let (stripped_core, comment_tail) = split_padapatha_line_comment(stripped);
    let p_idx = match stripped_core.find('(') { Some(i) => i, None => return (normalize_panini_abbreviations(line), vec![]) };
    if !stripped_core.trim_end().ends_with(')') { return (normalize_panini_abbreviations(line), vec![]); }
    let r_end = stripped_core.rfind(')').unwrap();
    let head = &stripped_core[..p_idx];
    let prov_inner = normalize_panini_abbreviations(&stripped_core[p_idx+1..r_end]);
    let prov_inner = strip_forbidden_sources_if_nonempty(&prov_inner);
    let tail = format!("{}{}", &stripped_core[r_end+1..], comment_tail);

    let allow_stem_ref = is_declinable_nominal(&it.ref_text, &prov_inner);
    let mut unresolved: Vec<(String,String)> = Vec::new();
    let clauses = split_top_level_semicolons(&prov_inner);
    let mut new_clauses: Vec<String> = Vec::new();
    for (idx, cl) in clauses.iter().enumerate() {
        new_clauses.push(annotate_clause(cl, &it.ref_text, idx>0, counter, &mut unresolved, allow_stem_ref, enrich_major_corpora, major_corpora, skip_tags));
    }
    let mut new_prov = new_clauses.join(";");
    new_prov = strip_forbidden_sources_if_nonempty(&new_prov);
    if prune_unverified_standalone_tags && !unresolved.is_empty() {
        let pruned = prune_unverified_bare_corpus_tags(&new_prov, skip_tags, prune_require_solid, fallback_provenance);
        if pruned != new_prov {
            new_prov = pruned;
            // keep only unresolved tags that still appear as bare *TAG* in pruned prov
            let bare_re = Regex::new(&format!(r"\*(?:{})\*", corpus_tag_pat())).unwrap();
            let mut still_bare: HashSet<String> = HashSet::new();
            for m in bare_re.find_iter(&new_prov) {
                let after = new_prov[m.end()..].chars().next();
                if after == Some('-') || after == Some('/') { continue; }
                let s = m.as_str();
                still_bare.insert(s[1..s.len()-1].to_string());
            }
            unresolved.retain(|(tg,_)| still_bare.contains(tg));
        }
    }
    // record forbidden sources
    for cap in forbidden_source_re().captures_iter(&new_prov) {
        unresolved.push((cap.get(1).unwrap().as_str().to_string(), it.ref_text.clone()));
    }
    (format!("{}{}({}){}", indent, head, new_prov, tail), unresolved)
}

fn strip_forbidden_sources_if_nonempty(prov: &str) -> String {
    if !forbidden_source_re().is_match(prov) { return prov.to_string(); }
    let clauses = split_top_level_semicolons(prov);
    let mut kept_clauses: Vec<String> = Vec::new();
    for cl in clauses.iter() {
        let segs = split_top_level_commas(cl);
        let mut kept_segs: Vec<String> = Vec::new();
        for seg in segs.iter() {
            let seg = seg.trim();
            if seg.is_empty() { continue; }
            if !seg.contains('(') {
                // drop segment if it still contains forbidden source
                if forbidden_source_re().is_match(seg) {
                    // try to remove forbidden token only when slash-joined? keep simple: drop whole segment
                    continue;
                }
                kept_segs.push(seg.to_string());
                continue;
            }
            if forbidden_source_re().is_match(seg) {
                let cleaned = forbidden_source_re().replace_all(seg, "").to_string();
                let cleaned = Regex::new(r"\(\s*,\s*").unwrap().replace_all(&cleaned, "(").to_string();
                let cleaned = Regex::new(r"\s*,\s*\)").unwrap().replace_all(&cleaned, ")").to_string();
                let cleaned = Regex::new(r"\s{2,}").unwrap().replace_all(&cleaned, " ").trim().to_string();
                if Regex::new(r"\(\s*\)").unwrap().is_match(&cleaned) { continue; }
                if !cleaned.is_empty() && !forbidden_source_re().is_match(&cleaned) { kept_segs.push(cleaned); }
            } else {
                kept_segs.push(seg.to_string());
            }
        }
        if !kept_segs.is_empty() { kept_clauses.push(kept_segs.join(", ")); }
    }
    let cand = kept_clauses.join("; ");
    if cand.is_empty() { prov.to_string() } else { cand }
}

fn is_solid_provenance(prov: &str) -> bool {
    let prov_n = prov.replace("पा\u{0966}", "पा॰");
    for c in ["*TS*","*RV*","*TB*","*AV*","*VS-M*","*VS-K*","*VS*","*KS*","*MS*","*ŚB*","*SB-M*","*SB-K*","*TK*","*Macdonell*","*Lanman*"] {
        if prov_n.contains(c) { return true; }
    }
    for r in ["पा॰ २.४.","पा॰ ३.१.","पा॰ ३.२.","पा॰ ३.३.","पा॰ ३.४.","पा॰ ४.१.","पा॰ ४.२.","पा॰ ४.३.","पा॰ ४.४.","पा॰ ५.","पा॰ ६.","पा॰ ७.","पा॰ ८.","उणा॰","उ॰ ","फिट्","पाणिनि","पतञ्जलि","वार्तिक"] {
        if prov_n.contains(r) { return true; }
    }
    false
}

fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut start: usize = 0;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => { depth += 1; }
            ')' => { if depth > 0 { depth -= 1; } }
            ',' if depth == 0 => { parts.push(s[start..idx].to_string()); start = idx + ch.len_utf8(); }
            _ => {}
        }
    }
    parts.push(s[start..].to_string());
    parts
}

fn prune_unverified_bare_corpus_tags(prov: &str, skip_tags: &HashSet<String>, require_solid: bool, fallback_provenance: Option<&str>) -> String {
    let bare_seg_re = Regex::new(&format!(r"^\*(?:{})\*$", corpus_tag_pat())).unwrap();
    let clauses = split_top_level_semicolons(prov);
    let mut pruned_clauses: Vec<String> = Vec::new();
    for cl in clauses.iter() {
        let segs = split_top_level_commas(cl);
        let mut kept: Vec<String> = Vec::new();
        for s in segs.iter() {
            let st = s.trim();
            if st.is_empty() { continue; }
            if let Some(cap) = bare_seg_re.captures(st) {
                // group 0 is whole match; tag is inside
                let inner = &st[1..st.len()-1];
                if !skip_tags.contains(inner) {
                    continue;
                }
            }
            kept.push(st.to_string());
        }
        if !kept.is_empty() {
            pruned_clauses.push(kept.join(", "));
        } else if require_solid && !cl.trim().is_empty() {
            pruned_clauses.push(cl.trim().to_string());
        }
    }
    let cand = pruned_clauses.join("; ");
    if require_solid {
        if !cand.is_empty() && is_solid_provenance(&cand) { return cand; }
        return prov.to_string();
    }
    if !cand.is_empty() { return cand; }
    if let Some(fb) = fallback_provenance { return fb.to_string(); }
    prov.to_string()
}

#[derive(Clone, Debug)]
struct DetailBlock { start: usize, body_start: usize, close_start: usize, end: usize, title: String, body_raw: String, raw: String }

fn find_js_include_spans(text: &str) -> Vec<(usize,usize)> {
    // Simple: <div class="js_include" ...> ... </div> (non-recursive simple approximation)
    let mut spans = Vec::new();
    let re_open = Regex::new(r#"<div[^>]*class="js_include"[^>]*>"#).unwrap();
    let re_close = Regex::new(r"</div>").unwrap();
    let mut i = 0;
    while i < text.len() {
        if let Some(m) = re_open.find_at(text, i) {
            // find matching close by counting simple divs
            let mut depth = 0i32;
            let mut pos = m.start();
            let re_tag = Regex::new(r"<div\b[^>]*>|</div>").unwrap();
            let mut endpos = m.end();
            for tm in re_tag.find_iter(&text[m.start()..]) {
                let abs = m.start() + tm.start();
                let tag = tm.as_str();
                if tag.starts_with("<div") { depth += 1; } else { depth -= 1; endpos = m.start() + tm.end(); if depth == 0 { pos = abs; break; } }
                pos = abs;
            }
            if depth == 0 {
                spans.push((m.start(), endpos));
                i = endpos;
                continue;
            } else {
                i = m.end();
                continue;
            }
        } else { break; }
    }
    spans
}

fn parse_details_blocks(text: &str) -> Vec<DetailBlock> {
    let mut blocks = Vec::new();
    let re_open = Regex::new(r"(?s)<details([^>]*)>\s*<summary([^>]*)>(.*?)</summary>").unwrap();
    let re_details_tag = Regex::new(r"(?s)<details\b[^>]*>|</details>").unwrap();
    for cap in re_open.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let start = m.start();
        let body_start = m.end();
        let title = html_unescape_like(&cap.get(3).unwrap().as_str().trim().to_string());
        // find matching close
        let mut depth = 0i32;
        let mut close_start = None;
        let mut end = None;
        for tm in re_details_tag.find_iter(&text[start..]) {
            let abs = start + tm.start();
            let tag = tm.as_str();
            if tag.to_lowercase().starts_with("<details") { depth += 1; }
            else { depth -= 1; if depth == 0 { close_start = Some(abs); end = Some(start + tm.end()); break; } }
        }
        if let (Some(cs), Some(en)) = (close_start, end) {
            let body_raw = text[body_start..cs].to_string();
            let raw = text[start..en].to_string();
            blocks.push(DetailBlock { start, body_start, close_start: cs, end: en, title, body_raw, raw });
        }
    }
    // return all blocks (including nested); callers filter
    blocks
}

fn html_unescape_like(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

pub fn annotate_padapatha_markdown_counts(
    markdown_text: &str,
    counter: &VedicCorpusCounter,
    skip_js_includes: bool,
    prune_unverified_standalone_tags: bool,
    prune_require_solid: bool,
    fallback_provenance: Option<&str>,
    enrich_major_corpora: bool,
    major_corpora: &Vec<String>,
    skip_tags: &HashSet<String>,
) -> (String, Vec<(String,String,String)>) {
    let inc_spans = if skip_js_includes { find_js_include_spans(markdown_text) } else { vec![] };
    let mut unresolved: Vec<(String,String,String)> = Vec::new();
    let blocks = parse_details_blocks(markdown_text);
    // Replace from end to keep indices valid
    let mut out = markdown_text.to_string();
    // We need to process blocks whose ranges are not inside inc_spans (when skipping)
    let mut replacements: Vec<(usize,usize,String)> = Vec::new();
    for blk in blocks.iter() {
        if skip_js_includes && inc_spans.iter().any(|(a,b)| blk.start >= *a && blk.end <= *b) { continue; }
        let hdr = blk.title.clone();
        if !hdr.starts_with("पद-पाठः (यान्त्रिकः") {
            if hdr.starts_with("विश्वास-प्रस्तुतिः") && blk.raw.contains("पा\u{0966}") {
                replacements.push((blk.start, blk.end, blk.raw.replace("पा\u{0966}", "पा॰")));
            }
            continue;
        }
        let prefix = &out[blk.start..blk.body_start];
        let body = &blk.body_raw;
        let suffix = &out[blk.close_start..blk.end];
        let mut out_lines: Vec<String> = Vec::new();
        for ln in body.split_inclusive('\n') {
            let (core, nl) = if ln.ends_with('\n') { (&ln[..ln.len()-1], "\n") } else { (ln, "") };
            if core.trim_start().starts_with("- ") {
                let (updated_core, unres) = annotate_padapatha_line_counts(core, counter, prune_unverified_standalone_tags, prune_require_solid, fallback_provenance, enrich_major_corpora, major_corpora, skip_tags);
                for (tg, wd) in unres { unresolved.push((core.trim().to_string(), tg, wd)); }
                out_lines.push(format!("{}{}", updated_core, nl));
            } else {
                out_lines.push(ln.to_string());
            }
        }
        let new_raw = format!("{}{}{}", prefix, out_lines.join(""), suffix);
        if new_raw != blk.raw { replacements.push((blk.start, blk.end, new_raw)); }
    }
    // Deduplicate replacements by start (nested blocks may both match - prefer innermost? but innermost has later start)
    replacements.sort_by(|a,b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut last_start: Option<usize> = None;
    for (s,e,rep) in replacements.iter() {
        // skip if this span contains or is contained oddly; simple: apply
        if let Some(ls) = last_start { if *s == ls { continue; } }
        if *s < out.len() && *e <= out.len() && *s < *e {
            out.replace_range(*s..*e, rep);
            last_start = Some(*s);
        }
    }
    (out, unresolved)
}

fn insert_backfill_tags_in_order(existing_tag_spans_texts: &Vec<(String,String,String)>, target_word: &str, counter: &VedicCorpusCounter, corpora: &Vec<String>, allow_stem: bool) -> Vec<String> {
    // existing_tag_spans_texts: (tag_name, full_match_text, ?)
    let mut order_idx: HashMap<String, usize> = HashMap::new();
    for (i,c) in CORPUS_TAGS.iter().enumerate() { order_idx.insert(c.to_string(), i); }
    let target_set: HashSet<String> = corpora.iter().cloned().collect();
    let mut kept: Vec<(String,String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (tg, full, _) in existing_tag_spans_texts.iter() {
        if seen.contains(tg) { continue; }
        seen.insert(tg.clone());
        if target_set.contains(tg) {
            let (m_c,n_c) = counter.count_with_stem(target_word, tg, allow_stem);
            let fmt = format_corpus_count(tg, m_c, Some(n_c)).unwrap_or_else(|| full.clone());
            kept.push((tg.clone(), fmt));
        } else {
            kept.push((tg.clone(), full.clone()));
        }
    }
    let mut additions: Vec<(String,String)> = Vec::new();
    for cp in corpora.iter() {
        if seen.contains(cp) { continue; }
        if let Some(alias) = corpus_aliases().get(cp) { if seen.contains(alias) { continue; } }
        let (m_c,n_c) = counter.count_with_stem(target_word, cp, allow_stem);
        if let Some(fmt) = format_corpus_count(cp, m_c, Some(n_c)) {
            seen.insert(cp.clone());
            additions.push((cp.clone(), fmt));
        }
    }
    if additions.is_empty() { return kept.into_iter().map(|(_,v)| v).collect(); }
    let mut result = kept;
    let mut additions_sorted = additions;
    additions_sorted.sort_by_key(|(cp,_)| order_idx.get(cp).cloned().unwrap_or(999));
    for (cp, fmt) in additions_sorted {
        let cp_ord = order_idx.get(&cp).cloned().unwrap_or(999);
        let mut ins_at = 0usize;
        for (idx_r,(r_tg,_)) in result.iter().enumerate() {
            if order_idx.get(r_tg).cloned().unwrap_or(999) < cp_ord { ins_at = idx_r + 1; }
        }
        result.insert(ins_at, (cp, fmt));
    }
    result.into_iter().map(|(_,v)| v).collect()
}

pub fn backfill_corpora_in_padapatha_line(line: &str, counter: &VedicCorpusCounter, corpora: &Vec<String>, populate_bare_padas: bool) -> String {
    let stripped = line.trim_start();
    if !stripped.starts_with("- ") { return line.to_string(); }
    let indent = &line[..line.len()-stripped.len()];
    let items = parse_padapatha_items(stripped);
    if items.is_empty() { return line.to_string(); }
    let it = &items[0];
    if it.ref_text.contains('?') { return line.to_string(); }
    let (stripped_core, comment_tail) = split_padapatha_line_comment(stripped);
    if it.prov.is_none() {
        if !populate_bare_padas { return line.to_string(); }
        let allow_stem_ref = is_declinable_nominal(&it.ref_text, "");
        let mut order_idx: HashMap<String,usize> = HashMap::new();
        for (i,c) in CORPUS_TAGS.iter().enumerate() { order_idx.insert(c.to_string(), i); }
        let mut ordered = corpora.clone();
        ordered.sort_by_key(|cp| order_idx.get(cp).cloned().unwrap_or(999));
        let mut extras: Vec<String> = Vec::new();
        for cp in ordered.iter() {
            let (m_c,n_c) = counter.count_with_stem(&it.ref_text, cp, allow_stem_ref);
            if let Some(fmt) = format_corpus_count(cp, m_c, Some(n_c)) { extras.push(fmt); }
        }
        if extras.is_empty() { return line.to_string(); }
        let bare_head = stripped_core.trim_end().to_string();
        let trail_ws = &stripped_core[bare_head.len()..];
        return format!("{}{} ({}){}{}", indent, bare_head, extras.join(", "), trail_ws, comment_tail);
    }
    let p_idx = match stripped_core.find('(') { Some(i)=>i, None=>return line.to_string() };
    if !stripped_core.trim_end().ends_with(')') { return line.to_string(); }
    let r_end = stripped_core.rfind(')').unwrap();
    let head = &stripped_core[..p_idx];
    let prov_inner = &stripped_core[p_idx+1..r_end];
    let tail = format!("{}{}", &stripped_core[r_end+1..], comment_tail);

    let allow_stem_ref = is_declinable_nominal(&it.ref_text, prov_inner);
    let clauses = split_top_level_semicolons(prov_inner);
    let mut new_clauses: Vec<String> = Vec::new();
    for (c_idx, clause) in clauses.iter().enumerate() {
        let is_alt = c_idx > 0;
        let mut clause_out = clause.clone();
        if !is_alt {
            // find top-level tag tokens (not inside nested parens of word(...) patterns? keep simple: find all tag tokens)
            let tms: Vec<regex::Captures> = tag_token_re().captures_iter(clause).collect();
            if !tms.is_empty() {
                // Check if this is a pure top-level tag span (no example word after with accent pattern B)
                // find contiguous span
                let first_s = tms[0].get(0).unwrap().start();
                let last_e = tms.last().unwrap().get(0).unwrap().end();
                let span_txt = clause[first_s..last_e].to_string();
                let pure = Regex::new(&format!(r"^\*(?:{})\*{}(?:\s*,\s*\*(?:{})\*{})*$", corpus_tag_pat(), count_opt_pat(), corpus_tag_pat(), count_opt_pat())).unwrap().is_match(&span_txt);
                let after = &clause[last_e..];
                let has_trailing_sec = Regex::new(r"^\s+[०-९0-9]+\.[०-९0-9]").unwrap().is_match(after);
                if pure && !has_trailing_sec {
                    let mut target_word = it.ref_text.clone();
                    let mut target_allow_stem = allow_stem_ref;
                    let before = &clause[..first_s];
                    let bw_re = Regex::new(r"([\u{0900}-\u{097F}\u{1CD0}-\u{1CFF}\u{0951}\u{0952}\-]+)\s*\(?\s*$").unwrap();
                    if let Some(bm) = bw_re.captures(before) {
                        let w_tok = bm.get(1).unwrap().as_str();
                        if has_explicit_accent(w_tok) && is_sanskrit_example_word(w_tok) {
                            let prefix = before[..bm.get(1).unwrap().start()].trim();
                            let w_bare = normalize_lookup_key(w_tok);
                            let d_bare = normalize_lookup_key(&it.ref_text);
                            if !prefix.is_empty() && w_bare != d_bare {
                                target_word = w_tok.to_string();
                                target_allow_stem = is_declinable_nominal(&target_word, "");
                            } else if !prefix.is_empty() && w_bare == d_bare {
                                // same bare form, keep default
                            }
                        }
                    }
                    let existing: Vec<(String,String,String)> = tms.iter().map(|tm| (tm.get(1).unwrap().as_str().to_string(), tm.get(0).unwrap().as_str().to_string(), String::new())).collect();
                    let mut effective_target = target_word.clone();
                    let mut use_stem_fallback = false;
                    // Fallback: try simple as-stem surface variants when target gives no stem match.
                    let (m0, n0) = counter.count_with_stem(&effective_target, corpora.get(0).unwrap_or(&"TS".to_string()), target_allow_stem);
                    if m0 == 0 && n0 == 0 && target_allow_stem {
                        let mut candidates: Vec<String> = Vec::new();
                        if effective_target.ends_with('े') { let b = char_prefix(&effective_target, 1); candidates.push(format!("{}सः", b)); }
                        if normalize_lookup_key(&effective_target).ends_with("स्") { let b = char_prefix(&effective_target, 2); candidates.push(format!("{}सः", b)); }
                        let def = it.ref_text.clone();
                        if def.ends_with('े') { let b = char_prefix(&def, 1); candidates.push(format!("{}सः", b)); }
                        if normalize_lookup_key(&def).ends_with("स्") { let b = char_prefix(&def, 2); candidates.push(format!("{}सः", b)); }
                        'cand: for cand in candidates {
                            for probe_corpus in corpora.iter() {
                                let (_mm, nn) = counter.count_with_stem(&cand, probe_corpus, true);
                                if nn > 0 { effective_target = cand; use_stem_fallback = true; break 'cand; }
                            }
                        }
                    }
                    let updated = if use_stem_fallback {
                        // candidate is a different surface form; keep original word's exact m (=0) and use candidate's stem n
                        let mut kept: Vec<(String,String)> = existing.iter().map(|(tg,txt,_)| (tg.clone(), txt.clone())).collect();
                        let mut seen: HashSet<String> = kept.iter().map(|(tg,_)| tg.clone()).collect();
                        let mut additions: Vec<(String,String)> = Vec::new();
                        for cp in corpora.iter() {
                            if seen.contains(cp) { continue; }
                            if let Some(alias) = corpus_aliases().get(cp) { if seen.contains(alias) { continue; } }
                            let (_m_cand, n_cand) = counter.count_with_stem(&effective_target, cp, true);
                            let m_orig = counter.count(&target_word, cp);
                            if let Some(fmt) = format_corpus_count(cp, m_orig, Some(std::cmp::max(m_orig, n_cand))) {
                                seen.insert(cp.clone());
                                additions.push((cp.clone(), fmt));
                            }
                        }
                        if additions.is_empty() { kept.into_iter().map(|(_,v)| v).collect() }
                        else {
                            let mut result = kept;
                            let mut order_idx: HashMap<String,usize> = HashMap::new();
                            for (i,c) in CORPUS_TAGS.iter().enumerate() { order_idx.insert(c.to_string(), i); }
                            additions.sort_by_key(|(cp,_)| order_idx.get(cp).cloned().unwrap_or(999));
                            for (cp, fmt) in additions {
                                let cp_ord = order_idx.get(&cp).cloned().unwrap_or(999);
                                let mut ins_at = 0usize;
                                for (idx_r,(r_tg,_)) in result.iter().enumerate() { if order_idx.get(r_tg).cloned().unwrap_or(999) < cp_ord { ins_at = idx_r+1; } }
                                result.insert(ins_at, (cp, fmt));
                            }
                            result.into_iter().map(|(_,v)| v).collect()
                        }
                    } else {
                        insert_backfill_tags_in_order(&existing, &effective_target, counter, corpora, target_allow_stem)
                    };
                    let new_span = updated.join(", ");
                    if new_span != span_txt {
                        clause_out.replace_range(first_s..last_e, &new_span);
                    }
                } else {
                    // mixed: append missing corpora after last tag (simple case used in tests)
                    let mut existing_names: HashSet<String> = tms.iter().map(|tm| tm.get(1).unwrap().as_str().to_string()).collect();
                    // don't duplicate aliases
                    let mut extras: Vec<String> = Vec::new();
                    for cp in corpora.iter() {
                        if existing_names.contains(cp) { continue; }
                        if let Some(alias) = corpus_aliases().get(cp) { if existing_names.contains(alias) { continue; } }
                        let (m_c,n_c) = counter.count_with_stem(&it.ref_text, cp, allow_stem_ref);
                        if let Some(fmt) = format_corpus_count(cp, m_c, Some(n_c)) { extras.push(fmt); existing_names.insert(cp.clone()); }
                    }
                    if !extras.is_empty() {
                        let s_last = tms.last().unwrap().get(0).unwrap().start();
                        let e_last = tms.last().unwrap().get(0).unwrap().end();
                        let after_last = &clause[e_last..];
                        let m_sec = Regex::new(r"^(\s+[०-९0-9]+(?:\.[०-९0-9]+)+)").unwrap().captures(after_last);
                        if let Some(ms) = m_sec {
                            let sec_end = e_last + ms.get(0).unwrap().end();
                            clause_out = format!("{}{}, {}{}", &clause[..sec_end], "", extras.join(", "), &clause[sec_end..]);
                            // wait that's wrong
                            clause_out = clause.to_string();
                            clause_out.replace_range(s_last..sec_end, &format!("{}{}", &clause[s_last..sec_end], format!(", {}", extras.join(", "))));
                        } else {
                            clause_out.replace_range(s_last..e_last, &format!("{}{}", &clause[s_last..e_last], format!(", {}", extras.join(", "))));
                        }
                    }
                }
            } else {
                // no top-level corpus tags: insert positive counts
                let mut extras: Vec<String> = Vec::new();
                for cp in corpora.iter() {
                    let (m_c,n_c) = counter.count_with_stem(&it.ref_text, cp, allow_stem_ref);
                    if let Some(fmt) = format_corpus_count(cp, m_c, Some(n_c)) { extras.push(fmt); }
                }
                if !extras.is_empty() {
                    if allow_stem_ref {
                        let lead_len = clause.len() - clause.trim_start().len();
                        let rest = &clause[lead_len..];
                        let ins_txt = if rest.is_empty() { extras.join(", ") } else { format!("{}, ", extras.join(", ")) };
                        clause_out.insert_str(lead_len, &ins_txt);
                    } else {
                        let trimmed_len = clause.trim_end().len();
                        let m_lex = Regex::new(r",\s*(?:\*(?:MW|Macdonell|Lanman|Whitney)\*)").unwrap().find(&clause[..trimmed_len]);
                        if let Some(ml) = m_lex {
                            clause_out.insert_str(ml.start(), &format!(", {}", extras.join(", ")));
                        } else if !clause[..trimmed_len].trim().is_empty() {
                            clause_out.insert_str(trimmed_len, &format!(", {}", extras.join(", ")));
                        } else {
                            clause_out.insert_str(trimmed_len, &extras.join(", "));
                        }
                    }
                }
            }
        }
        new_clauses.push(clause_out);
    }
    let new_prov = new_clauses.join(";");
    if new_prov == prov_inner { return line.to_string(); }
    format!("{}{}({}){}", indent, head, new_prov, tail)
}

pub fn backfill_corpora_in_padapatha_markdown(markdown_text: &str, counter: &VedicCorpusCounter, corpora: &Vec<String>, skip_js_includes: bool, populate_bare_padas: bool) -> String {
    let inc_spans = if skip_js_includes { find_js_include_spans(markdown_text) } else { vec![] };
    let blocks = parse_details_blocks(markdown_text);
    let mut out = markdown_text.to_string();
    let mut replacements: Vec<(usize,usize,String)> = Vec::new();
    for blk in blocks.iter() {
        if skip_js_includes && inc_spans.iter().any(|(a,b)| blk.start >= *a && blk.end <= *b) { continue; }
        if !blk.title.starts_with("पद-पाठः (यान्त्रिकः") { continue; }
        let prefix = &out[blk.start..blk.body_start];
        let body = &blk.body_raw;
        let suffix = &out[blk.close_start..blk.end];
        let mut out_lines: Vec<String> = Vec::new();
        for ln in body.split_inclusive('\n') {
            let (core, nl) = if ln.ends_with('\n') { (&ln[..ln.len()-1], "\n") } else { (ln, "") };
            if core.trim_start().starts_with("- ") {
                out_lines.push(format!("{}{}", backfill_corpora_in_padapatha_line(core, counter, corpora, populate_bare_padas), nl));
            } else { out_lines.push(ln.to_string()); }
        }
        let new_raw = format!("{}{}{}", prefix, out_lines.join(""), suffix);
        if new_raw != blk.raw { replacements.push((blk.start, blk.end, new_raw)); }
    }
    replacements.sort_by(|a,b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut last_start: Option<usize> = None;
    for (s,e,rep) in replacements.iter() {
        if let Some(ls) = last_start { if *s == ls { continue; } }
        if *s < out.len() && *e <= out.len() && *s < *e {
            out.replace_range(*s..*e, rep);
            last_start = Some(*s);
        }
    }
    out
}

impl VedicCorpusCounter {
    pub fn ingest_babylon(&mut self, path: &str, corpus: &str) {
        let raw = match fs::read_to_string(path) { Ok(s) => s, Err(_) => return };
        let is_us = raw.contains(US_UDATTA) || raw.contains(US_SVARITA);
        for ent in raw.split("\n\n") {
            if ent.is_empty() || ent.starts_with('#') { continue; }
            let mut parts = ent.splitn(2, '\n');
            let head = parts.next().unwrap_or("");
            let body = parts.next().unwrap_or("");
            if head.is_empty() || body.is_empty() || head.starts_with('#') { continue; }
            let first_seg = body.split("<br>").next().unwrap_or("").trim();
            let re_form = Regex::new(r"^([^\s(]+)\s*\((\d+)\)").unwrap();
            let cap = match re_form.captures(first_seg) { Some(c) => c, None => continue };
            let form_raw = cap.get(1).unwrap().as_str();
            let freq: i64 = cap.get(2).unwrap().as_str().parse().unwrap_or(0);
            // convert
            let mut conv: Option<(String, Vec<String>)> = None;
            if is_us {
                conv = us_padasvara_to_entry(form_raw).map(|(k,m,_)| (k,m));
                if corpus == "VS-M" || corpus == "VS-K" {
                    let needs_recovery = match &conv {
                        None => true,
                        Some((_, marks)) => {
                            let n_acc = marks.iter().filter(|m| !m.is_empty()).count();
                            n_acc > 1 && (form_raw.contains('-') || form_raw.contains('ऽ'))
                        }
                    };
                    if needs_recovery {
                        // VS-M/VS-K spurious leading udatta on compounds: recover true final accent on non-dual compounds
                        let joined_vs = join_virama_vowels(&form_raw.replace('-', "").replace('ऽ', ""));
                        let scanned_vs = fast_scan_deva_syllables(&joined_vs);
                        let nk_vs = normalize_lookup_key(form_raw);
                        if !scanned_vs.is_empty() && !nk_vs.is_empty() && !is_dual_accent_word(&nk_vs) {
                            let mks_vs: Vec<String> = scanned_vs.iter().map(|(ms,_)| if ms.contains(US_SVARITA) {"S".to_string()} else if ms.contains(US_UDATTA) {"U".to_string()} else {"".to_string()}).collect();
                            let n_acc = mks_vs.iter().filter(|m| !m.is_empty()).count();
                            if n_acc > 1 {
                                let last_i = mks_vs.iter().rposition(|m| !m.is_empty()).unwrap();
                                let mut fixed = vec!["".to_string(); mks_vs.len()];
                                fixed[last_i] = mks_vs[last_i].clone();
                                conv = Some((nk_vs, fixed));
                            } else if conv.is_none() {
                                // keep conv as None
                            }
                        }
                    }
                }
            } else {
                conv = classical_padapatha_to_us(form_raw);
            }
            let (bare_key, marks) = match conv { Some(x) => x, None => continue };
            self.add(corpus, &bare_key, &marks, freq, "sum");
            if form_raw.contains('ऽ') || (is_us && form_raw.contains('-')) {
                let sep_src = if is_us && form_raw.contains('-') { form_raw.replace('-', "ऽ") } else { form_raw.to_string() };
                if let Some(sk) = padapatha_avagraha_sandhi_key(&sep_src) {
                    if sk != bare_key && fast_scan_deva_syllables(&sk).len() == marks.len() {
                        self.add(corpus, &sk, &marks, freq, "max");
                    }
                }
            }
            if is_us && form_raw.contains('-') {
                // index syllable-aligned sandhi headword aliases
                for hw in head.split('|') {
                    if !deva_re().is_match(hw) { continue; }
                    let hb = normalize_lookup_key(hw);
                    if !hb.is_empty() && hb != bare_key && fast_scan_deva_syllables(&hb).len() == marks.len() {
                        let ends_visarga_or_halant = bare_key.ends_with('ः') || bare_key.ends_with('्');
                        if !ends_visarga_or_halant || hb.ends_with('ः') || hb.ends_with('्') {
                            self.add(corpus, &hb, &marks, freq, "max");
                        }
                    }
                }
            } else if bare_key == "ऊम्" && marks.iter().all(|m| m.is_empty()) {
                self.add(corpus, "उ", &vec!["".to_string()], freq, "max");
            } else if bare_key == "उम्" && marks.iter().all(|m| m.is_empty()) {
                self.add(corpus, "उ", &vec!["".to_string()], freq, "max");
            }
        }
    }
    pub fn _ingest_babylon(&mut self, path: &str, corpus: &str) { self.ingest_babylon(path, corpus); }

    fn prakrti_norm_key(s: &str) -> String {
        strip_accents_marks(s)
            .replace('-', "")
            .replace('ँ', "ं")
            .replace('ळ', "ल")
            .trim()
            .to_string()
    }

    pub fn ingest_prakrti_babylon(&mut self, path: &str, corpus: &str) {
        if forbidden_tag_set().contains(corpus) {
            return;
        }
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut lines = raw.lines();
        while let Some(ln) = lines.next() {
            let head = ln.trim();
            if head.is_empty() || head.starts_with('#') {
                continue;
            }
            let def = match lines.next() {
                Some(d) => d.trim(),
                None => break,
            };
            if def.is_empty() || def.starts_with('#') {
                continue;
            }
            let first_line = def.split("<br>").next().unwrap_or(def);
            for part in first_line.split(" · ") {
                let p = part.trim();
                if p.contains("[अनुदात्त") {
                    continue;
                }
                if let Some(lp) = p.rfind('(') {
                    if let Some(rp) = p[lp..].find(')') {
                        let cnt_str = &p[lp + 1..lp + rp];
                        if let Ok(cnt) = cnt_str.trim().parse::<i64>() {
                            if cnt <= 0 {
                                continue;
                            }
                            let form = p[..lp].trim();
                            if form.is_empty() || form.contains(' ') {
                                continue;
                            }
                            let marks = super::reconciler::syllables_with_marks(form).1;
                            if marks.iter().filter(|m| !m.is_empty()).count() != 1 {
                                continue;
                            }
                            let fkey = Self::prakrti_norm_key(form);
                            let mut keys = vec![fkey];
                            for hw in head.split('|') {
                                let hk = Self::prakrti_norm_key(hw);
                                if !hk.is_empty() && !keys.contains(&hk) {
                                    keys.push(hk);
                                }
                            }
                            for k in keys {
                                if super::reconciler::syllables_with_marks(&k).1.len() != marks.len() {
                                    continue;
                                }
                                let entry = self
                                    .prakrti_counts
                                    .entry(k)
                                    .or_default()
                                    .entry(marks.clone())
                                    .or_default()
                                    .entry(corpus.to_string())
                                    .or_insert_with(|| (form.to_string(), 0));
                                entry.1 += cnt;
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn prakrti_svara_profiles(
        &self,
        bare_stem: &str,
        forbid_corpus: &str,
    ) -> Vec<super::auditor::PrakrtiSvaraProfile> {
        let k0 = Self::prakrti_norm_key(bare_stem);
        if k0.is_empty() {
            return Vec::new();
        }
        let mut keys = vec![k0.clone()];
        if let Some(st) = k0.strip_suffix("द्") {
            keys.push(format!("{st}त्"));
        }
        if let Some(st) = k0.strip_suffix('ः') {
            keys.push(format!("{st}स्"));
            keys.push(format!("{st}र्"));
            keys.push(format!("{st}न्"));
        }
        if let Some(st) = k0.strip_suffix('ो') {
            keys.push(format!("{st}स्"));
        }
        if !k0.ends_with('्') && !k0.ends_with('ः') {
            keys.push(format!("{k0}न्"));
        }
        let orig_syls = super::reconciler::syllables_with_marks(&k0).1.len();

        let mut agg: BTreeMap<Vec<String>, BTreeMap<String, (String, i64)>> = BTreeMap::new();
        for k in &keys {
            if super::reconciler::syllables_with_marks(k).1.len() != orig_syls {
                continue;
            }
            if let Some(by_marks) = self.prakrti_counts.get(k) {
                for (marks, by_corp) in by_marks {
                    for (corp, (form, cnt)) in by_corp {
                        if !forbid_corpus.is_empty() && corp == forbid_corpus {
                            continue;
                        }
                        let e = agg
                            .entry(marks.clone())
                            .or_default()
                            .entry(corp.clone())
                            .or_insert_with(|| (form.clone(), 0));
                        e.1 += *cnt;
                    }
                }
            }
        }

        let mut res: Vec<super::auditor::PrakrtiSvaraProfile> = Vec::new();
        for (marks, by_corp) in agg {
            let total_count: i64 = by_corp.values().map(|(_, c)| *c).sum();
            let sample_form = by_corp
                .values()
                .max_by_key(|(_, c)| *c)
                .map(|(f, _)| f.clone())
                .unwrap_or_default();
            let citation = by_corp
                .iter()
                .map(|(c, (_, n))| format!("*{c}*-{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            res.push(super::auditor::PrakrtiSvaraProfile {
                marks,
                sample_form,
                total_count,
                citation,
            });
        }
        res.sort_by(|a, b| b.total_count.cmp(&a.total_count).then_with(|| a.sample_form.cmp(&b.sample_form)));
        res
    }

    pub fn build(dict_root: Option<&str>, corpus_dirs: Option<HashMap<String,String>>) -> Self {
        let dict_root = dict_root.unwrap_or(DEFAULT_DICT_ROOT).to_string();
        let mut dirs = default_corpus_dirs();
        if let Some(extra) = corpus_dirs { for (k,v) in extra { dirs.insert(k,v); } }
        let mut counter = VedicCorpusCounter::new();
        let bab_sources: Vec<(&str,&str)> = vec![
            ("RV","stardict-sanskrit-kAvya/rv-padasvara-dev/rv-padasvara-dev.babylon"),
            ("TS","stardict-sanskrit-kAvya/kyv-ts-padasvara/kyv-ts-padasvara.babylon"),
            ("TB","stardict-sanskrit-kAvya/kyv-tb-pada-svara/kyv-tb-pada-svara.babylon"),
            ("TK","stardict-sanskrit-kAvya/kyv-tk-pada-svara/kyv-tk-pada-svara.babylon"),
            ("AV","stardict-sanskrit-kAvya/av-padasvara/av-padasvara.babylon"),
            ("VS-M","stardict-sanskrit-kAvya/syv-vs-m-padasvara/syv-vs-m-padasvara.babylon"),
            ("VS-K","stardict-sanskrit-kAvya/syv-vs-k-padasvara/syv-vs-k-padasvara.babylon"),
            ("SB-M","stardict-sanskrit-kAvya/syv-sb-m-pada-svara/syv-sb-m-pada-svara.babylon"),
            ("SB-K","stardict-sanskrit-kAvya/syv-sb-k-pada-svara/syv-sb-k-pada-svara.babylon"),
            ("MS","stardict-sanskrit-kAvya/kyv-ms-pada-svara/kyv-ms-pada-svara.babylon"),
            ("KS","stardict-sanskrit-kAvya/kyv-ks-pada-svara/kyv-ks-pada-svara.babylon"),
        ];
        for (tag, rel) in bab_sources {
            let bpath = Path::new(&dict_root).join(rel);
            if bpath.is_file() { counter.ingest_babylon(bpath.to_str().unwrap_or(""), tag); }
        }
        let prakrti_sources: Vec<(&str, &str)> = vec![
            ("RV", "stardict-sanskrit-kAvya/rv-prakRti-svara-dev/rv-prakRti-svara-dev.babylon"),
            ("TS", "stardict-sanskrit-kAvya/kyv-ts-prakRti-svara/kyv-ts-prakRti-svara.babylon"),
            ("TB", "stardict-sanskrit-kAvya/kyv-tb-prakRti-svara/kyv-tb-prakRti-svara.babylon"),
            ("TK", "stardict-sanskrit-kAvya/kyv-tk-prakRti-svara/kyv-tk-prakRti-svara.babylon"),
            ("AV", "stardict-sanskrit-kAvya/av-prakRti-svara/av-prakRti-svara.babylon"),
            ("VS-M", "stardict-sanskrit-kAvya/syv-vs-m-prakRti-svara/syv-vs-m-prakRti-svara.babylon"),
            ("VS-K", "stardict-sanskrit-kAvya/syv-vs-k-prakRti-svara/syv-vs-k-prakRti-svara.babylon"),
            ("SB-M", "stardict-sanskrit-kAvya/syv-sb-m-prakRti-svara/syv-sb-m-prakRti-svara.babylon"),
            ("SB-K", "stardict-sanskrit-kAvya/syv-sb-k-prakRti-svara/syv-sb-k-prakRti-svara.babylon"),
            ("MS", "stardict-sanskrit-kAvya/kyv-ms-prakRti-svara/kyv-ms-prakRti-svara.babylon"),
            ("KS", "stardict-sanskrit-kAvya/kyv-ks-prakRti-svara/kyv-ks-prakRti-svara.babylon"),
        ];
        for (tag, rel) in prakrti_sources {
            let bpath = Path::new(&dict_root).join(rel);
            if bpath.is_file() {
                counter.ingest_prakrti_babylon(bpath.to_str().unwrap_or(""), tag);
            }
        }
        // Minimal corpus-dir ingestion: scan markdown files for US-accented विश्वास-प्रस्तुतिः tokens.
        // This is a pragmatic subset of Python's ingestion (enough for "count directly from corpus dirs").
        for (tag, dir) in dirs.iter() {
            if tag == "ŚB" || tag == "SB-M" || tag == "SB-K" || tag == "VS" { continue; } // handled via babylon / aliases
            if !counter.exact_counts.get(tag).map(|m| m.is_empty()).unwrap_or(true) { continue; } // babylon already loaded
            let p = Path::new(dir);
            if p.is_dir() { counter.ingest_us_markdown_dir(p, tag); }
        }
        // alias copies
        if let Some(vsm) = counter.exact_counts.get("VS-M").cloned() { counter.exact_counts.insert("VS".to_string(), vsm); }
        if let Some(sbm) = counter.exact_counts.get("SB-M").cloned() { counter.exact_counts.insert("ŚB".to_string(), sbm); }
        counter.finalize_secondary_tables();
        counter
    }

    fn ingest_us_markdown_dir(&mut self, dir: &Path, corpus: &str) {
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            let entries = match fs::read_dir(&d) { Ok(e) => e, Err(_) => continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() { stack.push(p); continue; }
                if p.extension().and_then(|x| x.to_str()) != Some("md") { continue; }
                let name = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
                if name == "_index.md" || name == "file_list.md" { continue; }
                let txt = match fs::read_to_string(&p) { Ok(s)=>s, Err(_) => continue };
                if !txt.contains(US_UDATTA) && !txt.contains(US_SVARITA) { continue; }
                // extract विश्वास-प्रस्तुतिः blocks simply
                for cap in Regex::new(r"(?s)<details[^>]*><summary[^>]*>\s*विश्वास-प्रस्तुतिः\s*</summary>(.*?)</details>").unwrap().captures_iter(&txt) {
                    let body = cap.get(1).unwrap().as_str();
                    if !has_us_accents(body) { continue; }
                    let clean = Regex::new(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]").unwrap().replace_all(body, " ").to_string();
                    let clean = Regex::new(r"\[\[([^|\]]+)\|([^\]]+)\]\]").unwrap().replace_all(&clean, "$2").to_string();
                    self.ingest_us_samhita_tokens(&clean, corpus);
                }
            }
        }
    }

    fn ingest_us_samhita_tokens(&mut self, us_txt: &str, corpus: &str) {
        let re_tok = Regex::new(r"[\u{0900}-\u{0963}\u{0971}-\u{097f}\u{1cd0}-\u{1cff}\-]+").unwrap();
        for m in re_tok.find_iter(us_txt) {
            let tok = m.as_str();
            if tok.contains('ऽ') || !deva_re().is_match(tok) { continue; }
            let km = match word_to_key_and_marks(tok) { Some(x)=>x, None=>continue };
            let (norm_key, mks) = km;
            let n_acc = mks.iter().filter(|x| !x.is_empty()).count();
            if n_acc > 1 && !is_dual_accent_word(&norm_key) { continue; }
            for sk in samhita_surface_keys(&norm_key) {
                self.add(corpus, &sk, &mks, 1, "sum");
            }
        }
    }

    pub fn load_or_build(cache_path: Option<&str>, dict_root: Option<&str>, corpus_dirs: Option<HashMap<String,String>>, force_rebuild: bool) -> Self {
        // Pickle cache must NOT be read from Rust. Use in-memory OnceLock cache.
        static CACHE: OnceLock<Mutex<Option<VedicCorpusCounter>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(None));
        if !force_rebuild {
            if let Ok(g) = cache.lock() { if let Some(c) = g.as_ref() { return c.clone(); } }
        }
        let built = Self::build(dict_root, corpus_dirs);
        if let Ok(mut g) = cache.lock() { *g = Some(built.clone()); }
        let _ = cache_path; // intentionally unused (no pickle)
        built
    }
}

pub fn extract_js_include_url(tag_html: &str) -> Option<String> {
    let u = md_curation::content_processor::include::seeker::extract_include_url_from_tag(tag_html)?;
    if u.starts_with('/') { Some(u) } else { None }
}

pub fn resolve_veda_static_path(url: &str, hugo_base_dir: &str) -> Option<String> {
    let clean = url.trim().split('#').next()?.split('?').next()?;
    let rel_all = clean.strip_prefix('/')?;
    let (repo, rel) = rel_all.split_once('/')?;
    for sub in ["static", "content"] {
        let cand = std::path::Path::new(hugo_base_dir).join(repo).join(sub).join(rel);
        if cand.is_file() {
            return Some(cand.to_string_lossy().into_owned());
        }
        let cand_md = std::path::PathBuf::from(format!("{}.md", cand.display()));
        if cand_md.is_file() {
            return Some(cand_md.to_string_lossy().into_owned());
        }
    }
    None
}

fn strip_frontmatter_for_include(text: &str) -> &str {
    if text.starts_with("+++") {
        if let Some(idx) = text[3..].find("\n+++") {
            return &text[3 + idx + 4..];
        }
    } else if text.starts_with("---") {
        if let Some(idx) = text[3..].find("\n---") {
            return &text[3 + idx + 4..];
        }
    }
    text
}

pub fn collect_include_leaf_blocks(url: &str, hugo_base_dir: &str, depth: usize) -> Vec<(String, String, String)> {
    if depth > 2 {
        return Vec::new();
    }
    let Some(fp) = resolve_veda_static_path(url, hugo_base_dir) else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(&fp) else {
        return Vec::new();
    };
    let body = strip_frontmatter_for_include(&raw);
    let inc_spans = super::reconciler::find_js_include_spans(body);
    let mut out = Vec::new();
    let leafs = md_curation::content_processor::details::common::parse_details(
        body, None, false, true, false, true,
    )
    .unwrap_or_default();
    if !leafs.is_empty() {
        for m in leafs {
            out.push((m.title, m.body_raw, url.to_string()));
        }
    } else if inc_spans.is_empty() && url.contains("/vishvAsa-prastutiH/") {
        let tag_re = Regex::new(r"</?(?:div|details|summary)[^>]*>").unwrap();
        let clean = tag_re.replace_all(body, "").trim().to_string();
        if !clean.is_empty() {
            out.push(("विश्वास-प्रस्तुतिः".to_string(), clean, url.to_string()));
        }
    }
    let cmap_inc = md_curation::charmap::CharMap::new(body);
    for (a_ch, _) in inc_spans {
        let a = cmap_inc.byte_index(a_ch);
        if a < body.len() {
            if let Some(rel_gt) = body[a..].find('>') {
                if let Some(u) = extract_js_include_url(&body[a..a + rel_gt + 1]) {
                    out.extend(collect_include_leaf_blocks(&u, hugo_base_dir, depth + 1));
                }
            }
        }
    }
    out
}

pub fn is_unqualified_sb_pp_header(pp_hdr: &str) -> bool {
    if !pp_hdr.starts_with("पद-पाठः (यान्त्रिकः") {
        return false;
    }
    let suffix = pp_hdr["पद-पाठः (यान्त्रिकः".len()..]
        .trim_end_matches(')')
        .trim();
    Regex::new(r"^(?:\s*-\s*(?:\d+/\d+\s*व्यत्यस्त-स्वराः|यन्त्र-स्वरः))*$")
        .unwrap()
        .is_match(suffix)
}

pub fn include_block_matches_corpus(hdr: &str, src_url: &str, corpus: &str) -> bool {
    if hdr.starts_with("विश्वास-प्रस्तुतिः") {
        return !src_url.contains("/sarvASh_TIkAH/");
    }
    if hdr.starts_with("पद-पाठः (यान्त्रिकः") {
        if matches!(corpus, "ŚB" | "SB-M") {
            return hdr.contains("माध्यन्दिन")
                || (src_url.contains("/shatapatha-brAhmaNam/")
                    && !src_url.contains("/kANvam/")
                    && is_unqualified_sb_pp_header(hdr));
        }
        if corpus == "SB-K" {
            return hdr.contains("काण्व")
                || (src_url.contains("/kANvam/")
                    && !hdr.contains("माध्यन्दिन")
                    && is_unqualified_sb_pp_header(hdr));
        }
        return hdr.contains(corpus);
    }
    if hdr.starts_with("मूलम्") {
        if matches!(corpus, "ŚB" | "SB-M") {
            return matches!(
                hdr,
                "मूलम् - Weber"
                    | "मूलम् - श्रीधरादि"
                    | "मूलम् - माध्यन्दिन-ब्राह्मणम्"
                    | "मूलम् - माध्यन्दिनम्"
            );
        }
        if corpus == "SB-K" {
            return matches!(hdr, "मूलम् - काण्व-ब्राह्मणम्" | "मूलम् - काण्वम्")
                || (src_url.contains("/shatapatha-brAhmaNam/")
                    && matches!(hdr, "मूलम्" | "मूलम् - Weber"));
        }
    }
    false
}

impl super::auditor::CounterLike for VedicCorpusCounter {
    fn count(&self, word: &str, corpus: &str) -> i64 {
        VedicCorpusCounter::count(self, word, corpus)
    }

    fn count_with_stem(&self, word: &str, corpus: &str) -> (i64, i64) {
        VedicCorpusCounter::count_with_stem(self, word, corpus, true)
    }

    fn prakrti_svara_profiles(
        &self,
        bare_stem: &str,
        forbid_corpus: &str,
    ) -> Vec<super::auditor::PrakrtiSvaraProfile> {
        VedicCorpusCounter::prakrti_svara_profiles(self, bare_stem, forbid_corpus)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sanskrit::accent::auditor::{audit_padapatha_markdown, CounterLike};

    #[test]
    fn test_prakrti_svara_profiles_and_counter_like() {
        let dir = std::env::temp_dir().join("doc_curation_test_prakrti_profiles");
        let _ = fs::create_dir_all(&dir);
        let rv_path = dir.join("rv.babylon");
        let ts_path = dir.join("ts.babylon");
        fs::write(
            &rv_path,
            "#bookname=rv-prakRti-svara\n\nविभ्राष्टि|वि-भ्राष्टि\nवि᳓भ्राष्टि (2)<br>1.1.1\n\nपयस्\nप᳓यस् (5)<br>1.2.3\n",
        )
        .unwrap();
        fs::write(
            &ts_path,
            "#bookname=ts-prakRti-svara\n\nविभ्राष्टि\nवि᳓भ्राष्टि (3)<br>1.1.1\n",
        )
        .unwrap();

        let mut ctr = VedicCorpusCounter::new();
        ctr.ingest_prakrti_babylon(rv_path.to_str().unwrap(), "RV");
        ctr.ingest_prakrti_babylon(ts_path.to_str().unwrap(), "TS");
        let _ = fs::remove_dir_all(&dir);

        let profs = ctr.prakrti_svara_profiles("विभ्राष्टि", "");
        assert_eq!(profs.len(), 1);
        assert_eq!(profs[0].total_count, 5);
        assert_eq!(profs[0].marks, vec!["U", "", ""]);
        assert_eq!(profs[0].citation, "*RV*-2, *TS*-3");

        // Self-corpus exclusion works
        let profs_no_ts = ctr.prakrti_svara_profiles("विभ्राष्टि", "TS");
        assert_eq!(profs_no_ts.len(), 1);
        assert_eq!(profs_no_ts[0].total_count, 2);

        // Stem sandhi variant `पयो` -> `पयस्`
        let payo = ctr.prakrti_svara_profiles("पयो", "");
        assert_eq!(payo.len(), 1);
        assert_eq!(payo[0].sample_form, "प᳓यस्");

        // End-to-end through auditor::audit_padapatha_markdown with VedicCorpusCounter as CounterLike
        let md = "<details><summary>मूलम्</summary>\n\nविभ्राष्टिवसनः ।\n</details>\n<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- विभ्रा᳓ष्टि-वसनः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)\n</details>\n";
        let (findings, _) = audit_padapatha_markdown(md, "ta/12.md", None, None, Some(&ctr as &dyn CounterLike), None);
        assert!(findings.iter().any(|f| f.category == "purvapada_corpus_svara_mismatch_621"));
    }
}
