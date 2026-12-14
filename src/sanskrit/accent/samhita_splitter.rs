//! Port of `doc_curation.sanskrit.accent.samhita_splitter` (core pure logic).
//! Section parsing/rendering/validation and seam resolution used by tests and tools.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

use sanscript::accent as sa;

use super::sandhi_check::{devanagari_to_slp1, slp1_to_devanagari};

pub const DEFAULT_VP_TITLE: &str = "विश्वास-प्रस्तुतिः";
pub const DEFAULT_SARVA_TITLE: &str = "सर्वाष् टीकाः";
pub const DEFAULT_GRIFFITH_TITLE: &str = "Griffith";
pub const DEFAULT_MULA_TITLE: &str = "मूलम्";
pub const DEFAULT_PADA_TITLE: &str = "पदपाठः - दयानन्दादि";

pub const US_UDATTA: char = '\u{1CD3}';
pub const US_SVARITA: char = '\u{1CD9}';

fn re_all_vedic() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u1cd0-\u1cde\u1ce0-\u1cff\u0951\u0952\u1cf2\u1cf3]").unwrap())
}
fn re_strip_combining() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u1cd0-\u1cde\u1ce0-\u1cff\u0951\u0952\u1cf2\u1cf3\u0300-\u036f'’]").unwrap())
}
fn re_deva_strip() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u1cd0-\u1cde\u1ce0-\u1cff\u0951\u0952\u1cf2\u1cf3\s।॥०-९0-9]+").unwrap())
}
fn re_akshara() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[\u0915-\u0939\u0958-\u0961](?:\u094d[\u0915-\u0939\u0958-\u0961])*[\u093e-\u094c\u0901-\u0903\u0951\u0952\u1cd0-\u1cff]*|[\u0905-\u0914][\u0951\u0952\u1cd0-\u1cff]*|[\u0951\u0952\u1cd0-\u1cff]+|\S").unwrap())
}
fn re_inline_ma() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"म्[ \t]+[क-ह]").unwrap()) }
fn re_inline_ta() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"[दजचलन]्[ \t]+[क-ह]").unwrap()) }
fn re_inline_hiatus() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"[अ-औा-ौ][ \t]+[अआइईउऊऋएऐओऔ]").unwrap()) }
fn re_iti() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?:ऽ?(?:इति|इती)|[ेी]ति|[ेी]ती|[क-ह]िति|[क-ह]िती)$").unwrap()) }
fn re_iti_inline() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(.*?(?:ऽ?इति|ऽ?इती|इत्य|[ेी]ति|[ेी]ती|[ेी]त्य|[क-ह]िति|[क-ह]िती|[क-ह]ित्य))(.*)$").unwrap()) }
fn re_digrun() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"^[।॥०-९0-9\s]+$").unwrap()) }
fn re_gloss_iti() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"[िइ]ति").unwrap()) }
fn re_invalid_a_matra() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"अ[ािीुूृॄॢॣेैोौ]").unwrap()) }
fn re_invalid_cons_accent_order() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"[क-ह][᳓᳙॒॑][ािीुूृॄॢॣेैोौ्]").unwrap()) }
fn re_repha_start() -> &'static Regex { static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new(r"^र्[क-ह]").unwrap()) }

fn cons_deva() -> &'static HashSet<char> { static S: OnceLock<HashSet<char>> = OnceLock::new(); S.get_or_init(|| "कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसहळ".chars().collect()) }
fn vow_indep() -> &'static HashSet<char> { static S: OnceLock<HashSet<char>> = OnceLock::new(); S.get_or_init(|| "अआइईउऊऋॠऌॡएऐओऔ".chars().collect()) }
fn matras() -> &'static HashSet<char> { static S: OnceLock<HashSet<char>> = OnceLock::new(); S.get_or_init(|| "ािीुूृॄॢॣेैोौ".chars().collect()) }
fn modifier_marks() -> &'static HashSet<char> { static S: OnceLock<HashSet<char>> = OnceLock::new(); S.get_or_init(|| "ँंः᳓᳙॒᳖॑᳚᳛᳡ऽ".chars().collect()) }
fn bad_seam_start() -> &'static HashSet<char> { static S: OnceLock<HashSet<char>> = OnceLock::new(); S.get_or_init(|| "ािीुूृॄॢॣेैोौ्ंःँ᳓᳙॒᳖॑᳚᳛᳡ऽ".chars().collect()) }

pub fn strip_vedic_accents(text: &str) -> String {
    re_all_vedic().replace_all(text, "").into_owned()
}

pub fn normalize_pada_geminates(word: &str) -> String {
    // Collapse Dayānanda-style doubled consonant after repha (e.g. कर्म्मणे -> कर्मणे)
    let chars: Vec<char> = word.chars().collect();
    let mut out: Vec<char> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == 'र' && i + 4 < chars.len() && chars[i+1] == '्' && cons_deva().contains(&chars[i+2]) && chars[i+3] == '्' && chars[i+4] == chars[i+2] {
            out.push(chars[i]); out.push(chars[i+1]); out.push(chars[i+2]);
            i += 5; // skip र्C्C
            continue;
        }
        out.push(chars[i]); i+=1;
    }
    out.into_iter().collect()
}

pub fn strip_danda_number(text: &str) -> String {
    let s = text.trim();
    let re = Regex::new(r"[।॥]+\s*[०-९0-9]*\s*[।॥]*\s*$").unwrap();
    re.replace(s, "").trim().to_string()
}

pub fn split_aksharas(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut last = 0usize;
    for m in re_akshara().find_iter(text) {
        if let Ok(mat) = m {
            // fancy-regex find_iter yields matches in order
            if mat.start() > last {
                // shouldn't happen, but be safe
            }
            out.push(text[mat.start()..mat.end()].to_string());
            last = mat.end();
        }
    }
    // fallback: if regex failed to progress, return chars
    if out.is_empty() && !text.is_empty() {
        return text.chars().map(|c| c.to_string()).collect();
    }
    out
}

pub fn is_akshara_start(text: &str, idx: usize) -> bool {
    if idx == 0 || idx >= text.len() { return true; }
    let chars: Vec<char> = text.chars().collect();
    // convert byte idx to char idx
    let mut ci = 0usize; let mut bi = 0usize;
    for (j,c) in chars.iter().enumerate() { if bi == idx { ci=j; break; } bi += c.len_utf8(); if bi == idx { ci=j+1; break; } }
    // simpler: work on char boundaries by slicing
    if !text.is_char_boundary(idx) { return false; }
    let ch = text[idx..].chars().next().unwrap();
    if ch == ' ' || ch == '।' || ch == '॥' || ch == 'ऽ' { return true; }
    let prev = text[..idx].chars().last().unwrap();
    if prev == ' ' || prev == '।' || prev == '॥' { return true; }
    if prev == '्' { return false; }
    cons_deva().contains(&ch) || vow_indep().contains(&ch)
}

pub fn normalize_devanagari_for_alignment(text: &str) -> String {
    // fold to lowercase latin-like key (mirrors Python: STRIP_COMBINING_RE,
    // remove ऽ/॥/।, drop digits, IAST transliterate, NFKD + drop combining
    // marks, "~"->"m", lowercase, strip whitespace)
    let cleaned = re_strip_combining().replace_all(text, "");
    let cleaned = cleaned.replace('ऽ', "").replace('॥', "").replace('।', "");
    let cleaned = Regex::new(r"[०-९0-9]+").unwrap().replace_all(&cleaned, "").into_owned();
    let iast = sanscript::transliterate(&cleaned, sanscript::Scheme::Devanagari, sanscript::Scheme::Iast);
    use unicode_normalization::UnicodeNormalization;
    let mut folded = String::new();
    for c in iast.nfkd() {
        let cp = c as u32;
        // Lone virama (per-char alignment probes) passes through the Rust
        // transliterator but is dropped by Python's; IAST full-word output
        // never contains it, so dropping here is a no-op for whole text.
        if cp == 0x094D { continue; }
        let is_combining = (0x0300..=0x036F).contains(&cp)
            || (0x1AB0..=0x1AFF).contains(&cp)
            || (0x1DC0..=0x1DFF).contains(&cp)
            || (0x20D0..=0x20FF).contains(&cp)
            || (0xFE20..=0xFE2F).contains(&cp)
            || (0x1CD0..=0x1CFF).contains(&cp)
            || (0x0951..=0x0954).contains(&cp);
        if is_combining { continue; }
        folded.push(c);
    }
    let folded = folded.replace('~', "m").to_lowercase();
    Regex::new(r"\s+").unwrap().replace_all(&folded, "").into_owned()
}

#[derive(Clone, Debug)]
pub struct SylSpan { pub start: usize, pub end: usize, pub vowel: char, pub us_marks: String }

pub fn syllable_char_spans(word: &str) -> Vec<SylSpan> {
    let chars: Vec<char> = word.chars().collect();
    let mut out: Vec<SylSpan> = Vec::new();
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let ch = chars[i];
        if vow_indep().contains(&ch) {
            let mut j = i + 1;
            let mut acc = String::new();
            while j < n && modifier_marks().contains(&chars[j]) {
                if chars[j] == US_UDATTA || chars[j] == US_SVARITA { acc.push(chars[j]); }
                j += 1;
            }
            out.push(SylSpan { start: i, end: j, vowel: ch, us_marks: acc });
            i = j;
        } else if cons_deva().contains(&ch) {
            if i + 1 < n && chars[i + 1] == '्' {
                i += 2; continue;
            }
            let mut j = i + 1;
            let mut vowel = 'अ';
            if j < n && matras().contains(&chars[j]) { vowel = chars[j]; j += 1; }
            let mut acc = String::new();
            while j < n && modifier_marks().contains(&chars[j]) {
                if chars[j] == US_UDATTA || chars[j] == US_SVARITA { acc.push(chars[j]); }
                j += 1;
            }
            out.push(SylSpan { start: i, end: j, vowel, us_marks: acc });
            i = j;
        } else { i += 1; }
    }
    out
}

fn char_at(s: &str, idx: usize) -> Option<char> { s.chars().nth(idx) }
fn str_from_chars(chars: &[char]) -> String { chars.iter().collect() }
fn slice_chars(s: &str, start: usize, end: usize) -> String {
    s.chars().skip(start).take(end.saturating_sub(start)).collect()
}
fn char_len(s: &str) -> usize { s.chars().count() }

pub fn dependent_to_us_preserving(text: &str, pauses: &str, skip_pattern: &str) -> String {
    if text.contains(US_UDATTA) || text.contains(US_SVARITA) {
        let syl_orig: Vec<String> = syllable_char_spans(text).into_iter().map(|s| s.us_marks).collect();
        let tmp = text.replace(US_SVARITA, "᳖").replace(US_UDATTA, "");
        let has_classical = tmp.chars().any(|c| matches!(c,'॒'|'॑'|'᳖'|'᳚'|'᳛'|'᳡'));
        if !has_classical { return text.to_string(); }
        let params = sa::UsAccentParams {
            udatta: "᳓".to_string(), svarita_new: "᳙".to_string(),
            pauses: pauses.to_string(), skip_pattern: skip_pattern.to_string(),
            sannatara_new: String::new(), dep_svarita_new: String::new(),
        };
        let us = sa::to_us_accents(&tmp, &params);
        let us_syls = syllable_char_spans(&us);
        if us_syls.len() != syl_orig.len() { return us; }
        let us_chars: Vec<char> = us.chars().collect();
        let mut out: Vec<char> = Vec::new();
        let mut prev = 0usize;
        for (syl, orig_acc) in us_syls.iter().zip(syl_orig.iter()) {
            let s = syl.start; let e = syl.end;
            if s > prev { out.extend_from_slice(&us_chars[prev..s]); }
            let mut seg: Vec<char> = us_chars[s..e].to_vec();
            let has_svarita = seg.contains(&US_SVARITA);
            let has_udatta = seg.contains(&US_UDATTA);
            if orig_acc.contains(US_SVARITA) && !has_svarita {
                seg.retain(|c| *c != US_UDATTA);
                seg.push(US_SVARITA);
            } else if orig_acc.contains(US_UDATTA) && !has_udatta {
                seg.retain(|c| *c != US_SVARITA);
                seg.push(US_UDATTA);
            }
            out.extend_from_slice(&seg);
            prev = e;
        }
        if prev < us_chars.len() { out.extend_from_slice(&us_chars[prev..]); }
        return out.into_iter().collect();
    }
    let has_classical = text.chars().any(|c| matches!(c,'॒'|'॑'|'᳖'|'᳚'|'᳛'|'᳡'));
    if has_classical {
        let params = sa::UsAccentParams {
            udatta: "᳓".to_string(), svarita_new: "᳙".to_string(),
            pauses: pauses.to_string(), skip_pattern: skip_pattern.to_string(),
            sannatara_new: String::new(), dep_svarita_new: String::new(),
        };
        return sa::to_us_accents(text, &params);
    }
    text.to_string()
}

pub fn resolve_pausa_word_end(word_vp: &str, word_pada_base: &str) -> String {
    if word_pada_base.is_empty() || word_vp.is_empty() { return word_vp.to_string(); }
    let base_vp = strip_vedic_accents(word_vp);
    let wp = normalize_pada_geminates(&strip_vedic_accents(word_pada_base));
    if wp.ends_with("म्") && (word_vp.ends_with('ं') || word_vp.ends_with('ँ')) {
        let mut chars: Vec<char> = word_vp.chars().collect();
        chars.pop(); chars.extend("म्".chars());
        return chars.into_iter().collect();
    }
    if wp.ends_with("म्") {
        // m = re.search(r"([ंँ])([᳓᳙]+)$", word_vp)
        let re = FRegex::new(r"([ंँ])([᳓᳙]+)$").unwrap();
        if let Ok(Some(m)) = re.captures(word_vp) {
            let g2 = m.get(2).unwrap().as_str();
            let prefix = &word_vp[..m.get(0).unwrap().start()];
            return format!("{}{}म्", prefix, g2);
        }
    }
    if wp.ends_with('क') && wp.chars().last() == Some('्') || wp.ends_with("क्") {
        let re = FRegex::new(r"([गघङ]्)([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re.captures(word_vp) {
            let g2 = m.get(2).unwrap().as_str();
            let prefix = &word_vp[..m.get(0).unwrap().start()];
            return format!("{}क्{}", prefix, g2);
        }
    }
    if wp.ends_with("त्") {
        let re = FRegex::new(r"([दजचलन]्)([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re.captures(word_vp) {
            let g2 = m.get(2).unwrap().as_str();
            let prefix = &word_vp[..m.get(0).unwrap().start()];
            return format!("{}त्{}", prefix, g2);
        }
    }
    if wp.ends_with("ट्") {
        let re = FRegex::new(r"([डण]्)([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re.captures(word_vp) {
            let g2 = m.get(2).unwrap().as_str();
            let prefix = &word_vp[..m.get(0).unwrap().start()];
            return format!("{}ट्{}", prefix, g2);
        }
    }
    if wp.ends_with("न्") {
        let re_nt = FRegex::new(r"न्त्([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re_nt.captures(word_vp) {
            let g1 = m.get(1).unwrap().as_str();
            let prefix = &word_vp[..m.get(0).unwrap().start()];
            return format!("{}न्{}", prefix, g1);
        }
        let re = FRegex::new(r"([ँं]?)([᳓᳙]*)([ञशषस]्)([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re.captures(word_vp) {
            let g2 = m.get(2).unwrap().as_str();
            let g4 = m.get(4).unwrap().as_str();
            let prefix = &word_vp[..m.get(0).unwrap().start()];
            return format!("{}{}{}न्", prefix, g2, g4);
        }
    }
    if wp.ends_with('ः') {
        let re_o = FRegex::new(r"ो([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re_o.captures(word_vp) {
            if !wp.ends_with("ोः") {
                let g1 = m.get(1).unwrap().as_str();
                let prefix = &word_vp[..m.get(0).unwrap().start()];
                return format!("{}ः{}", prefix, g1);
            }
        }
        let re_r = FRegex::new(r"र्([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re_r.captures(word_vp) {
            if !wp.ends_with("र्") {
                let g1 = m.get(1).unwrap().as_str();
                let prefix = &word_vp[..m.get(0).unwrap().start()];
                return format!("{}ः{}", prefix, g1);
            }
        }
        let re_s = FRegex::new(r"[सशष]्([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re_s.captures(word_vp) {
            if !wp.ends_with("स्") {
                let g1 = m.get(1).unwrap().as_str();
                let prefix = &word_vp[..m.get(0).unwrap().start()];
                return format!("{}ः{}", prefix, g1);
            }
        }
        if word_vp.ends_with('ऽ') {
            let base_trim = base_vp.trim_end_matches('ऽ');
            let base_norm = normalize_devanagari_for_alignment(base_trim);
            let wp_norm = normalize_devanagari_for_alignment(&wp);
            let wp_stem: String = wp.chars().take(wp.chars().count().saturating_sub(1)).collect();
            let cond = (base_norm.clone() + "h" == wp_norm) || base_trim.ends_with(&wp_stem) || (wp.starts_with('अ') && wp.chars().count() == 3 && base_trim.ends_with(&wp.chars().skip(1).take(wp.chars().count()-2).collect::<String>()));
            if cond {
                let stem_tr = &word_vp[..word_vp.len()-'ऽ'.len_utf8()];
                let re_tr = FRegex::new(r"([᳓᳙]+)$").unwrap();
                if let Ok(Some(m)) = re_tr.captures(stem_tr) {
                    let g1 = m.get(1).unwrap().as_str();
                    let prefix = &stem_tr[..m.get(0).unwrap().start()];
                    return format!("{}ः{}", prefix, g1);
                } else {
                    return format!("{}ः", stem_tr);
                }
            }
        }
        if !word_vp.ends_with('ऽ') && !base_vp.ends_with('ः') {
            let base_norm = normalize_devanagari_for_alignment(&base_vp);
            let wp_norm = normalize_devanagari_for_alignment(&wp);
            let wp_trim = wp.trim_end_matches('ः');
            if (base_norm.clone() + "h" == wp_norm) || wp_trim == base_vp {
                let re_tr = FRegex::new(r"([᳓᳙]+)$").unwrap();
                if let Ok(Some(m)) = re_tr.captures(word_vp) {
                    let g1 = m.get(1).unwrap().as_str();
                    let prefix = &word_vp[..m.get(0).unwrap().start()];
                    return format!("{}ः{}", prefix, g1);
                } else {
                    return format!("{}ः", word_vp);
                }
            }
        }
    } else if word_vp.ends_with('ऽ') {
        let base_trim = base_vp.trim_end_matches('ऽ');
        if base_trim.ends_with(&wp) {
            return word_vp.trim_end_matches('ऽ').to_string();
        }
    }
    if wp.ends_with('ि') && word_vp.ends_with("य्") {
        let chars: Vec<char> = word_vp.chars().collect();
        if chars.len() >= 3 && chars[chars.len()-3] == '्' {
            let mut out = chars[..chars.len()-3].to_vec(); out.push('ि'); return out.into_iter().collect();
        }
    }
    if wp.ends_with('ु') && word_vp.ends_with("व्") {
        let chars: Vec<char> = word_vp.chars().collect();
        if chars.len() >= 3 && chars[chars.len()-3] == '्' {
            let mut out = chars[..chars.len()-3].to_vec(); out.push('ु'); return out.into_iter().collect();
        }
    }
    if wp.ends_with('ौ') {
        let re_v = FRegex::new(r"ाव्([᳓᳙]*)$").unwrap();
        if let Ok(Some(m)) = re_v.captures(word_vp) {
            let g1 = m.get(1).unwrap().as_str();
            let prefix = &word_vp[..m.get(0).unwrap().start()];
            return format!("{}ौ{}", prefix, g1);
        }
        let re2 = FRegex::new(r"ाव[ेैोौ][᳓᳙]*$").unwrap();
        if re2.is_match(word_vp).unwrap_or(false) {
            return re2.replace(word_vp, "ौ").into_owned();
        }
    }
    if wp == "मे" && base_vp.trim_end_matches('ऽ') == "म" {
        let rest = word_vp.chars().skip(1).collect::<String>().replace('ऽ', "");
        return format!("मे{}", rest);
    }
    word_vp.to_string()
}

pub fn is_pada_gloss_quote(unit: &str) -> bool {
    let bare = re_strip_combining().replace_all(unit, "");
    let bare = Regex::new(r"[।\s]+$").unwrap().replace(&bare, "").to_string();
    bare.chars().count() > 3 && FRegex::new(r"[िइ]ति$").unwrap().is_match(&bare).unwrap_or(false)
}

pub fn extract_padapatha_words(pada_inner: &str, keep_avagraha: bool) -> Vec<String> {
    // Split on (?<=।)
    let mut units: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in pada_inner.trim().chars() {
        cur.push(ch);
        if ch == '।' {
            let t = cur.trim().to_string();
            if !t.is_empty() { units.push(t); }
            cur.clear();
        }
    }
    let t = cur.trim().to_string();
    if !t.is_empty() { units.push(t); }

    let finish = |w: String| -> String { if keep_avagraha { w } else { w.replace('ऽ', "") } };
    let mut out: Vec<String> = Vec::new();

    for unit in units {
        if is_pada_gloss_quote(&unit) { continue; }
        let toks: Vec<String> = unit.split_whitespace()
            .map(|t| Regex::new(r"[।॥०-९0-9]+").unwrap().replace_all(t, "").trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        if toks.is_empty() { continue; }
        let mut iti_idx: Option<usize> = None;
        for (idx, tok) in toks.iter().enumerate() {
            let tb = strip_vedic_accents(tok);
            if re_iti().is_match(&tb).unwrap_or(false) || FRegex::new(r"(?:^इत्य|ऽइति|ऽइती|इति|इती|[ेी]त्य)").unwrap().is_match(&tb).unwrap_or(false) {
                iti_idx = Some(idx); break;
            }
            // m_cy
            if let Ok(Some(m)) = FRegex::new(r"^(.*?(?:[क-ह]ित्य|[ेी]ती|[क-ह]िती))(.+)$").unwrap().captures(&tb) {
                let g1 = m.get(1).unwrap().as_str();
                let g2 = m.get(2).unwrap().as_str();
                let rest_has_ava = toks.iter().skip(idx+1).any(|t| t.contains('ऽ'));
                let cond = tb.contains('ऽ') || rest_has_ava || (!FRegex::new(r"(?:दित्य|क्षित्य|चित्य)").unwrap().is_match(&tb).unwrap_or(false) && g2.chars().count() >= 2 && g1.contains("त्य"));
                if cond { iti_idx = Some(idx); break; }
            }
        }
        let Some(ii) = iti_idx else {
            for tok in toks { let w = finish(tok); if !w.is_empty() { out.push(w); } }
            continue;
        };

        let pre_toks = toks[..ii].to_vec();
        let tb_iti = strip_vedic_accents(&toks[ii]);
        let mut after_toks = toks[ii+1..].to_vec();
        let mut inline_pre_ref: Option<String> = None;
        if let Ok(Some(m)) = re_iti_inline().captures(&tb_iti) {
            let g1 = m.get(1).unwrap().as_str().to_string();
            let g2 = m.get(2).unwrap().as_str().to_string();
            if pre_toks.is_empty() {
                inline_pre_ref = Some(FRegex::new(r"(?:ऽ?इति|ऽ?इती|इत्य|[ेी]ति|[ेी]ती|[ेी]त्य|ित[िय]|िती|ित्य)$").unwrap().replace(&g1, "").into_owned());
            }
            if !g2.is_empty() && after_toks.is_empty() {
                let mut aft = g2;
                if (g1.ends_with("त्य") || g1.ends_with("त्य्")) && !aft.is_empty() {
                    let first = aft.chars().next().unwrap();
                    let matra_to_indep: std::collections::HashMap<char,char> = [('ा','आ'),('ि','इ'),('ी','ई'),('ु','उ'),('ू','ऊ'),('ृ','ऋ'),('ॄ','ॠ'),('ॢ','ऌ'),('ॣ','ॡ'),('े','ए'),('ै','ऐ'),('ो','ओ'),('ौ','औ')].into_iter().collect();
                    if let Some(ind) = matra_to_indep.get(&first) {
                        let rest: String = aft.chars().skip(1).collect();
                        aft = format!("{}{}", ind, rest);
                    } else if !vow_indep().contains(&first) {
                        aft = format!("अ{}", aft);
                    }
                } else if (g1.ends_with("ती") || g1.ends_with("ती्")) && !aft.is_empty() {
                    let first = aft.chars().next().unwrap();
                    if !vow_indep().contains(&first) && !matras().contains(&first) {
                        aft = format!("इ{}", aft);
                    }
                }
                after_toks = vec![aft];
            }
        }

        if pre_toks.is_empty() && !after_toks.is_empty() {
            for (ai, atok) in after_toks.iter().enumerate() {
                let cand_word = if ai == 0 {
                    if let Some(ref ipr) = inline_pre_ref {
                        if !keep_avagraha || FRegex::new(r"ऽ[अआइईउऊऋएऐओऔ]").unwrap().is_match(&strip_vedic_accents(atok)).unwrap_or(false) {
                            _coalesce_avagraha_to_match(atok, ipr)
                        } else { atok.clone() }
                    } else { finish(atok.clone()) }
                } else { finish(atok.clone()) };
                if ai == 0 && !out.is_empty() {
                    let last = out.last().unwrap();
                    if _coarse_phonetic_fold(&normalize_devanagari_for_alignment(last)) == _coarse_phonetic_fold(&normalize_devanagari_for_alignment(&cand_word)) {
                        continue;
                    }
                }
                if !cand_word.is_empty() { out.push(cand_word); }
            }
            continue;
        }

        if pre_toks.len() == 1 && !out.is_empty() {
            let last = out.last().unwrap();
            if _coarse_phonetic_fold(&normalize_devanagari_for_alignment(last)) == _coarse_phonetic_fold(&normalize_devanagari_for_alignment(&pre_toks[0])) {
                continue;
            }
        }

        if !pre_toks.is_empty() && !after_toks.is_empty() {
            if pre_toks.len() == 1 {
                let cand_word = if !keep_avagraha || FRegex::new(r"ऽ[अआइईउऊऋएऐओऔ]").unwrap().is_match(&strip_vedic_accents(&after_toks[0])).unwrap_or(false) {
                    _coalesce_avagraha_to_match(&after_toks[0], &pre_toks[0])
                } else { after_toks[0].clone() };
                let skip = if !out.is_empty() {
                    let last = out.last().unwrap();
                    _coarse_phonetic_fold(&normalize_devanagari_for_alignment(last)) == _coarse_phonetic_fold(&normalize_devanagari_for_alignment(&cand_word))
                } else { false };
                if !skip && !cand_word.is_empty() { out.push(cand_word); }
                for extra in after_toks.iter().skip(1) { let ew = finish(extra.clone()); if !ew.is_empty() { out.push(ew); } }
            } else {
                for w in pre_toks { let w2 = finish(w); if !w2.is_empty() { out.push(w2); } }
            }
        } else if !pre_toks.is_empty() {
            for w in pre_toks { let w2 = finish(w); if !w2.is_empty() { out.push(w2); } }
        } else {
            for atok in after_toks { let cw = finish(atok); if !cw.is_empty() { out.push(cw); } }
        }
    }
    out
}

pub fn parse_pada_groups(pada_inner: &str) -> Vec<String> {
    let mut units: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in pada_inner.chars() {
        cur.push(ch);
        if ch == '।' { let t = cur.trim().to_string(); if !t.is_empty() { units.push(t); } cur.clear(); }
    }
    let t = cur.trim().to_string(); if !t.is_empty() { units.push(t); }

    let mut groups: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < units.len() {
        let u = units[i].clone();
        if is_pada_gloss_quote(&u) && i + 1 < units.len() {
            groups.push(format!("{} {}", u, units[i+1])); i += 2; continue;
        }
        groups.push(u); i += 1;
    }

    let mut merged: Vec<String> = Vec::new();
    for g in groups {
        if let Some(last) = merged.last() {
            let g_has_iti = re_gloss_iti().is_match(&g);
            let g_has_space = g.trim().contains(' ');
            let last_has_iti = re_gloss_iti().is_match(last);
            if g_has_iti && g_has_space && !last_has_iti {
                let bare_last = Regex::new(r"[।\s]+$").unwrap().replace(&re_strip_combining().replace_all(last, ""), "").to_string();
                let first_tok = g.split_whitespace().next().unwrap_or("");
                let first = Regex::new(r"[।\s]+$").unwrap().replace(&re_strip_combining().replace_all(first_tok, ""), "").to_string();
                let head = FRegex::new(r"ऽ.*$").unwrap().replace(&first, "").into_owned();
                if !bare_last.is_empty() && !head.is_empty() {
                    let ratio = seq_ratio(&normalize_devanagari_for_alignment(&bare_last), &normalize_devanagari_for_alignment(&head));
                    if head.contains(&bare_last) || bare_last.contains(&head) || ratio > 0.6 {
                        let new_last = format!("{} {}", last, g);
                        *merged.last_mut().unwrap() = new_last;
                        continue;
                    }
                }
            }
        }
        merged.push(g);
    }
    merged
}

fn _coarse_phonetic_fold(s: &str) -> String {
    let mut out = s.to_string();
    for c in ["dh","th","d","t","ṭh","ṭ","ḍ","ḍh"] { out = out.replace(c, "t"); }
    for c in ["gh","kh","g","k"] { out = out.replace(c, "k"); }
    for c in ["bh","ph","b","p"] { out = out.replace(c, "p"); }
    for c in ["jh","ch","j","c"] { out = out.replace(c, "c"); }
    out = Regex::new(r"[sśṣ]").unwrap().replace_all(&out, "s").into_owned();
    out = Regex::new(r"[ṅñṇ]").unwrap().replace_all(&out, "n").into_owned();
    out.replace('h', "s")
}

fn seq_ratio(a: &str, b: &str) -> f64 {
    // Simple SequenceMatcher-like ratio using LCS length approximation via difflib-like DP is expensive;
    // use a quick ratio: 2*M / T
    let aa: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    if aa.is_empty() && bb.is_empty() { return 1.0; }
    if aa.is_empty() || bb.is_empty() { return 0.0; }
    // compute LCS length (small strings)
    let n = aa.len(); let m = bb.len();
    // use standard DP but cap size
    let mut dp = vec![0u16; m+1];
    for i in 0..n {
        let mut prev = 0u16;
        for j in 0..m {
            let tmp = dp[j+1];
            if aa[i] == bb[j] { dp[j+1] = prev + 1; } else { dp[j+1] = dp[j+1].max(dp[j]); }
            prev = tmp;
        }
    }
    let matches = dp[m] as f64;
    2.0 * matches / ((n+m) as f64)
}

fn _collapse_runs(s: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() { if Some(c) != prev { out.push(c); prev = Some(c); } }
    out
}

pub fn count_inline_sandhi(vps: &[String]) -> (usize, usize, usize) {
    let mut ma=0usize; let mut ta=0usize; let mut hi=0usize;
    for vp in vps {
        ma += re_inline_ma().find_iter(vp).count();
        ta += re_inline_ta().find_iter(vp).count();
        hi += re_inline_hiatus().find_iter(vp).count();
    }
    (ma, ta, hi)
}


fn _coalesce_avagraha_to_match(cand_word: &str, pre_ref: &str) -> String {
    if !cand_word.contains('ऽ') || pre_ref.is_empty() {
        return cand_word.replace('ऽ', "");
    }
    let pb = normalize_pada_geminates(&strip_vedic_accents(pre_ref));
    let cb = strip_vedic_accents(cand_word);
    if Regex::new(r"ऽ[अआइईउऊऋएऐओऔ]").unwrap().is_match(&cb) {
        let pairs: &[(&str, &str)] = &[
            (r"([क-ह])ऽ[अआ]", "$1ा"),
            (r"ाऽ[अआ]", "ा"),
            (r"([क-ह])ऽ[इई]", "$1े"),
            (r"([क-ह])ऽ[उऊ]", "$1ो"),
            (r"िऽ[इई]", "ी"),
            (r"िऽआ", "्या"),
            (r"िऽअ", "्य"),
            (r"िऽउ", "्यु"),
            (r"िऽऊ", "्यू"),
            (r"ुऽ[उऊ]", "ू"),
        ];
        let mut collapsed = cb.clone();
        for (pat, rep) in pairs {
            collapsed = Regex::new(pat).unwrap().replace_all(&collapsed, *rep).into_owned();
        }
        collapsed = collapsed.replace('ऽ', "");
        let pb_stripped = pb.trim_end_matches('्');
        let col_stripped = collapsed.trim_end_matches('्');
        let pb_norm = _coarse_phonetic_fold(&normalize_devanagari_for_alignment(pb_stripped));
        let col_norm = _coarse_phonetic_fold(&normalize_devanagari_for_alignment(col_stripped));
        if col_norm == pb_norm {
            if pb.ends_with('्') && collapsed.ends_with('्') {
                return pb;
            }
            return if collapsed.ends_with('्') { format!("{pb}्") } else { pb };
        }
    }
    cand_word.replace('ऽ', "")
}

pub fn us_to_dependent_word(words_us: &[String], take_idx: i32) -> String {
    let joined = words_us.join(" ");
    // Python: accent.add_dependent_accents(" ".join(words_us), UDATTA_NEW="", DEP_SVARITA="॑")
    let dep = sa::add_dependent_accents(
        &joined,
        &sa::DependentAccentParams {
            udatta_new: Some(String::new()),
            dep_svarita: "॑".to_string(),
            ..Default::default()
        },
    );
    let parts: Vec<&str> = dep.split(' ').collect();
    let n = parts.len() as i32;
    let idx = if take_idx < 0 { n + take_idx } else { take_idx };
    if parts.len() == words_us.len() && idx >= 0 && (idx as usize) < parts.len() {
        return parts[idx as usize].to_string();
    }
    dep
}
pub fn banded_monotonic_align(source_norm: &str, target_norm: &str, band: usize) -> Option<Vec<usize>> {
    let src: Vec<char> = source_norm.chars().collect();
    let tgt: Vec<char> = target_norm.chars().collect();
    let na = src.len();
    let nb = tgt.len();
    if na == 0 || nb == 0 { return None; }
    let eff_band = std::cmp::max(band, (na as isize - nb as isize).unsigned_abs() + 24);
    let neg: i32 = -10_000_000;
    use std::collections::HashMap;
    let mut dp: HashMap<(usize,usize), i32> = HashMap::new();
    let mut bt: HashMap<(usize,usize), i32> = HashMap::new();
    dp.insert((0,0), 0);
    let jmax = std::cmp::min(nb, eff_band);
    for j in 1..=jmax {
        dp.insert((0,j), -(j as i32));
        bt.insert((0,j), 2);
    }
    for i in 1..=na {
        let center = (i * nb) as isize / (na as isize);
        let j_lo_signed = std::cmp::max(0isize, center - eff_band as isize);
        let j_hi = std::cmp::min(nb, (center + eff_band as isize) as usize);
        let j_lo = j_lo_signed as usize;
        if j_lo == 0 {
            dp.insert((i,0), -(i as i32));
            bt.insert((i,0), 1);
        }
        let ai = src[i-1];
        let jl = if j_lo == 0 { 1 } else { j_lo };
        for j in jl..=j_hi {
            let mut best = neg;
            let mut op: i32 = 0;
            if let Some(&v) = dp.get(&(i-1,j-1)) {
                let sc = v + if ai == tgt[j-1] { 2 } else { -1 };
                if sc > best { best = sc; op = 0; }
            }
            if let Some(&v) = dp.get(&(i-1,j)) {
                if v - 1 > best { best = v - 1; op = 1; }
            }
            if let Some(&v) = dp.get(&(i,j-1)) {
                if v - 1 > best { best = v - 1; op = 2; }
            }
            dp.insert((i,j), best);
            bt.insert((i,j), op);
        }
    }
    if !dp.contains_key(&(na,nb)) { return None; }
    let mut j_to_i = vec![0usize; nb+1];
    let mut i = na as isize;
    let mut j = nb as isize;
    while i > 0 || j > 0 {
        j_to_i[j as usize] = i as usize;
        let op = bt.get(&(i as usize, j as usize)).copied().unwrap_or(2);
        if op == 0 { i -= 1; j -= 1; }
        else if op == 1 { i -= 1; }
        else { j -= 1; }
    }
    j_to_i[0] = 0;
    Some(j_to_i)
}

fn iast_to_devanagari_clean(iast_word: &str) -> String {
    // Protect ś/Ś from NFKD decomposing into s + combining acute
    let s = iast_word.replace('ś', "\u{E001}").replace('Ś', "\u{E002}");
    use unicode_normalization::UnicodeNormalization;
    let nfkd: String = s.nfkd().collect();
    let filtered: String = nfkd.chars().filter(|c| !matches!(*c, '\u{0301}'|'\u{0300}'|'\u{0302}')).collect();
    let nfc: String = filtered.nfc().collect();
    let nfc = nfc.replace('\u{E001}', "ś").replace('\u{E002}', "Ś");
    let nfc = nfc.replace("m̐", "ँ").replace("M̐", "ँ");
    sanscript::transliterate(&nfc, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari)
}

fn add_us_udatta_first_syl(word_deva: &str) -> String {
    let syls = syllable_char_spans(word_deva);
    if syls.is_empty() { return word_deva.to_string(); }
    let e0 = syls[0].end;
    let acc0 = &syls[0].us_marks;
    if acc0.contains(US_UDATTA) || acc0.contains(US_SVARITA) { return word_deva.to_string(); }
    let chars: Vec<char> = word_deva.chars().collect();
    let mut out: Vec<char> = chars[..e0].to_vec();
    out.push(US_UDATTA);
    out.extend_from_slice(&chars[e0..]);
    out.into_iter().collect()
}

fn drop_us_udatta_last_syl(word_deva: &str) -> String {
    let syls = syllable_char_spans(word_deva);
    if syls.is_empty() { return word_deva.to_string(); }
    let last = syls.last().unwrap();
    if !last.us_marks.contains(US_UDATTA) { return word_deva.to_string(); }
    let chars: Vec<char> = word_deva.chars().collect();
    let mut out: Vec<char> = chars[..last.start].to_vec();
    for c in &chars[last.start..last.end] { if *c != US_UDATTA { out.push(*c); } }
    out.extend_from_slice(&chars[last.end..]);
    out.into_iter().collect()
}

pub fn extract_iast_words(iast_text: &str) -> Vec<(String,String)> {
    let mut out = Vec::new();
    for tok in Regex::new(r"[\s|+]+").unwrap().split(iast_text.trim()) {
        if tok.is_empty() { continue; }
        if Regex::new(r"^[\d.\-]+$").unwrap().is_match(tok) { continue; }
        let cleaned = tok.replace('-', "");
        if cleaned.is_empty() { continue; }
        let norm = normalize_devanagari_for_alignment(&iast_to_devanagari_clean(&cleaned));
        out.push((cleaned, norm));
    }
    out
}

pub fn iast_word_udattas(word: &str) -> Vec<bool> {
    use unicode_normalization::UnicodeNormalization;
    let s0: String = word.nfd().collect();
    let s = Regex::new(r"[|.\d\-\s'’+]+").unwrap().replace_all(&s0, "").to_string();
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    let n = chars.len();
    let base_vowels: HashSet<char> = "aiuṛḷeo".chars().collect();
    let is_comb = |c: char| {
        let cp = c as u32;
        (0x0300..=0x036F).contains(&cp) || (0x1AB0..=0x1AFF).contains(&cp) || (0x1DC0..=0x1DFF).contains(&cp) || (0x20D0..=0x20FF).contains(&cp) || (0xFE20..=0xFE2F).contains(&cp)
    };
    while i < n {
        let ch = chars[i].to_lowercase().next().unwrap_or(chars[i]);
        if (ch == 'r' || ch == 'l') && i + 1 < n && (chars[i+1] == '\u{0323}' || chars[i+1] == '\u{0325}') {
            let mut j = i + 2;
            let mut acc = false;
            while j < n && is_comb(chars[j]) { if chars[j] == '\u{0301}' { acc = true; } j += 1; }
            out.push(acc);
            i = j;
            continue;
        }
        if base_vowels.contains(&ch) {
            let mut j = i + 1;
            let mut acc = false;
            let mut has_macron = false;
            while j < n && is_comb(chars[j]) {
                if chars[j] == '\u{0301}' { acc = true; }
                if chars[j] == '\u{0304}' { has_macron = true; }
                j += 1;
            }
            if ch == 'a' && !has_macron && !acc && j < n && (chars[j].to_lowercase().next().unwrap_or(' ') == 'i' || chars[j].to_lowercase().next().unwrap_or(' ') == 'u') {
                let mut k = j + 1;
                while k < n && is_comb(chars[k]) { if chars[k] == '\u{0301}' { acc = true; } k += 1; }
                out.push(acc);
                i = k;
                continue;
            }
            out.push(acc);
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

// --- simple SequenceMatcher opcodes (enough for short Devanagari alignment) ---
#[derive(Clone, Debug)]
pub struct OpCode { pub tag: &'static str, pub i1: usize, pub i2: usize, pub j1: usize, pub j2: usize }

pub fn sequence_opcodes(a: &str, b: &str) -> Vec<OpCode> {
    let aa: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let (n,m) = (aa.len(), bb.len());
    // Build matching blocks via greedy LCS on ranges (Ratcliff-Obershelp-like)
    fn find_longest_match(aa:&[char], bb:&[char], alo:usize, ahi:usize, blo:usize, bhi:usize) -> (usize,usize,usize) {
        let mut besti=alo; let mut bestj=blo; let mut bestsize=0usize;
        // length table for suffixes in this range
        let mut j2len: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for i in alo..ahi {
            let mut newj2len: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
            for j in blo..bhi {
                if aa[i] == bb[j] {
                    let k = j2len.get(&(j.wrapping_sub(1))).copied().unwrap_or(0) + 1;
                    newj2len.insert(j, k);
                    if k > bestsize { besti = i+1-k; bestj = j+1-k; bestsize = k; }
                }
            }
            j2len = newj2len;
        }
        // extend (already maximal by construction)
        (besti, bestj, bestsize)
    }
    fn matching_blocks(aa:&[char], bb:&[char], alo:usize, ahi:usize, blo:usize, bhi:usize, out:&mut Vec<(usize,usize,usize)>) {
        let (i,j,k) = find_longest_match(aa,bb,alo,ahi,blo,bhi);
        if k > 0 {
            if alo < i && blo < j { matching_blocks(aa,bb,alo,i,blo,j,out); }
            out.push((i,j,k));
            if i+k < ahi && j+k < bhi { matching_blocks(aa,bb,i+k,ahi,j+k,bhi,out); }
        }
    }
    let mut blocks: Vec<(usize,usize,usize)> = Vec::new();
    matching_blocks(&aa,&bb,0,n,0,m,&mut blocks);
    blocks.push((n,m,0));
    let mut ops: Vec<OpCode> = Vec::new();
    let (mut i, mut j) = (0usize,0usize);
    for (ai,bj,size) in blocks {
        let mut tag: Option<&'static str> = None;
        if i < ai && j < bj { tag = Some("replace"); }
        else if i < ai { tag = Some("delete"); }
        else if j < bj { tag = Some("insert"); }
        if let Some(t) = tag { ops.push(OpCode{tag:t,i1:i,i2:ai,j1:j,j2:bj}); }
        i = ai + size; j = bj + size;
        if size > 0 { ops.push(OpCode{tag:"equal",i1:ai,i2:ai+size,j1:bj,j2:bj+size}); }
    }
    ops
}

fn deva_strip_with_map(text: &str) -> (Vec<char>, Vec<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::new();
    let mut pos_map: Vec<usize> = vec![0];
    for (i, ch) in chars.iter().enumerate() {
        let cs = ch.to_string();
        if re_deva_strip().is_match(&cs) { continue; }
        out.push(*ch);
        pos_map.push(i+1);
    }
    (out, pos_map)
}

fn opcodes_on_chars(a: &[char], b: &[char]) -> Vec<OpCode> {
    let as_: String = a.iter().collect();
    let bs: String = b.iter().collect();
    sequence_opcodes(&as_, &bs)
}

pub fn cut_text_to_slices(full_text: &str, target_clauses: &[String]) -> (Vec<String>, Vec<usize>, Vec<String>) {
    if target_clauses.len() <= 1 {
        return (vec![full_text.to_string()], vec![], vec![]);
    }
    let (dh, h_map) = deva_strip_with_map(full_text);
    let t_clean: Vec<String> = target_clauses.iter().map(|v| strip_danda_number(v)).collect();
    let t_strips: Vec<Vec<char>> = t_clean.iter().map(|v| re_deva_strip().replace_all(v, "").chars().collect()).collect();
    let mut dt: Vec<char> = Vec::new();
    for ts in &t_strips { dt.extend_from_slice(ts); }

    let opcodes = opcodes_on_chars(&dt, &dh);
    let map_t_to_h = |tx: usize| -> usize {
        for op in &opcodes {
            if op.i1 <= tx && tx <= op.i2 {
                if op.tag == "equal" { return op.j1 + (tx - op.i1); }
                if op.i2 > op.i1 {
                    if op.i2 - tx <= 1 && op.j2.saturating_sub(op.j1) <= 3 { return op.j2; }
                    return op.j1 + ((tx - op.i1) * (op.j2 - op.j1) + (op.i2-op.i1)/2) / (op.i2 - op.i1);
                }
                return (op.j1 + op.j2) / 2;
            }
        }
        dh.len()
    };

    let full_chars: Vec<char> = full_text.chars().collect();
    let mut raw_cuts: Vec<usize> = vec![0];
    let mut acc_t: usize = 0;
    for k in 0..(t_clean.len()-1) {
        acc_t += t_strips[k].len();
        let hj = map_t_to_h(acc_t).min(dh.len());
        let mut ri = raw_cuts.last().copied().unwrap().max(*h_map.get(hj).unwrap_or(&full_chars.len()));
        while ri < full_chars.len() && matches!(full_chars[ri], '᳓'|'᳙'|'ं'|'ः'|'ँ'|'॑'|'॒') { ri += 1; }
        let mut best_ri = ri;
        while best_ri < full_chars.len() && matches!(full_chars[best_ri], ' '|'।') { best_ri += 1; }
        let is_exact_hal_seam = ri > 0 && ri < full_chars.len() && full_chars[ri-1] == '्' && cons_deva().contains(&full_chars[ri]) && (
            t_strips[k].last().copied() == Some('्')
            || normalize_devanagari_for_alignment(&t_clean[k+1].chars().take(1).collect::<String>()) == normalize_devanagari_for_alignment(&full_chars[ri].to_string())
            || (t_strips[k+1].first().copied() == Some('श') && full_chars[ri] == 'छ')
        );
        let mut snapped = false;
        if is_exact_hal_seam {
            best_ri = ri; snapped = true;
        } else {
            let start_p = (raw_cuts.last().copied().unwrap()+1).max(ri.saturating_sub(6));
            let end_p = (full_chars.len()).min(ri+7);
            let mut p = start_p;
            while p < end_p {
                if p > 0 && full_chars[p-1] == ' ' {
                    let nxt_t: String = t_clean[k+1].chars().take(10).collect();
                    let nxt_tn = normalize_devanagari_for_alignment(&nxt_t);
                    let nxt_h: String = full_chars[p..].iter().take(10).collect();
                    let nxt_hn = normalize_devanagari_for_alignment(&nxt_h);
                    let t3: String = nxt_tn.chars().take(3).collect();
                    let h3: String = nxt_hn.chars().take(3).collect();
                    let t4: String = nxt_tn.chars().take(4).collect();
                    let h4: String = nxt_hn.chars().take(4).collect();
                    if t3 == h3 && (nxt_tn.chars().count() < 4 || t4 == h4) {
                        best_ri = p; snapped = true; break;
                    }
                }
                p += 1;
            }
        }
        if !snapped && !is_akshara_start_char(&full_chars, best_ri) {
            'outer: for delta in [1i32,-1,2,-2,3,-3] {
                let cand = best_ri as i32 + delta;
                if cand > raw_cuts.last().copied().unwrap() as i32 && (cand as usize) < full_chars.len() {
                    let c = cand as usize;
                    if is_akshara_start_char(&full_chars, c) { best_ri = c; break 'outer; }
                }
            }
        }
        raw_cuts.push(best_ri);
    }
    raw_cuts.push(full_chars.len());
    let mut slices: Vec<String> = Vec::new();
    for w in raw_cuts.windows(2) {
        let s: String = full_chars[w[0]..w[1]].iter().collect();
        slices.push(s.trim().to_string());
    }
    let cut_pos = if raw_cuts.len() > 2 { raw_cuts[1..raw_cuts.len()-1].to_vec() } else { vec![] };
    (slices, cut_pos, vec![])
}

fn is_akshara_start_char(chars: &[char], idx: usize) -> bool {
    if idx == 0 || idx >= chars.len() { return true; }
    let ch = chars[idx];
    if ch == ' ' || ch == '।' || ch == '॥' || ch == 'ऽ' { return true; }
    let prev = chars[idx-1];
    if prev == ' ' || prev == '।' || prev == '॥' { return true; }
    if prev == '्' { return false; }
    cons_deva().contains(&ch) || vow_indep().contains(&ch)
}

struct CutLookup {
    full_text: String,
    nh: String,
    // pada
    p_words: Vec<(String,String)>,
    p_bounds: Vec<usize>,
    p_jtoi: Option<Vec<usize>>,
    p_ops: Option<Vec<OpCode>>,
    // iast
    i_words: Vec<(String,String)>,
    i_bounds: Vec<usize>,
    i_jtoi: Option<Vec<usize>>,
    i_ops: Option<Vec<OpCode>>,
}

fn prepare_word_norms(word_norms: Vec<(String,String)>, nh: &str) -> (Vec<(String,String)>, Vec<usize>, Option<Vec<usize>>, Option<Vec<OpCode>>) {
    if word_norms.is_empty() { return (word_norms, vec![0], None, None); }
    let joined: String = word_norms.iter().map(|(_,n)| n.as_str()).collect();
    let mut bounds: Vec<usize> = vec![0];
    let mut acc = 0usize;
    for (_, n) in &word_norms { acc += n.chars().count(); bounds.push(acc); }
    let j_to_i = banded_monotonic_align(nh, &joined, 32);
    if let Some(jtoi) = j_to_i {
        let i_bounds = bounds.iter().map(|b| *jtoi.get(*b).unwrap_or(&nh.chars().count())).collect();
        return (word_norms, bounds, Some(i_bounds), None);
    }
    let ops = sequence_opcodes(nh, &joined);
    (word_norms, bounds, None, Some(ops))
}

impl CutLookup {
    fn new(full_text: &str, pada_inner: &str, iast_text: &str, ocr_fix: &std::collections::HashMap<String,String>) -> Self {
        let raw_p = extract_padapatha_words(pada_inner, false);
        let mut pwords: Vec<(String,String)> = Vec::new();
        for w in raw_p {
            let bare = strip_vedic_accents(&w);
            let w2 = ocr_fix.get(&bare).cloned().unwrap_or(w.clone());
            let n = normalize_devanagari_for_alignment(&w2);
            pwords.push((w2, n));
        }
        let iwords_raw = if iast_text.is_empty() { vec![] } else { extract_iast_words(iast_text) };
        let iwords: Vec<(String,String)> = iwords_raw;
        let nh = normalize_devanagari_for_alignment(full_text);
        let (p_words,p_bounds,p_jtoi,p_ops) = prepare_word_norms(pwords, &nh);
        let (i_words,i_bounds,i_jtoi,i_ops) = prepare_word_norms(iwords, &nh);
        CutLookup { full_text: full_text.to_string(), nh, p_words, p_bounds, p_jtoi, p_ops, i_words, i_bounds, i_jtoi, i_ops }
    }

    fn lookup(&self, n_pos: usize, words: &[(String,String)], bounds: &[usize], i_bounds_opt: &Option<Vec<usize>>, ops_opt: &Option<Vec<OpCode>>) -> (String,String,i32) {
        if words.is_empty() { return (String::new(), String::new(), 999); }
        let (best_idx, best_dist) = if let Some(i_bounds) = i_bounds_opt {
            let mut bi = 0usize; let mut bd = i32::MAX;
            for (idx, ib) in i_bounds.iter().enumerate() { let d = (*ib as i32 - n_pos as i32).abs(); if d < bd { bd = d; bi = idx; } }
            (bi, bd)
        } else if let Some(ops) = ops_opt {
            let mut target_j: usize = 0;
            for op in ops {
                if op.i1 <= n_pos && n_pos <= op.i2 {
                    if op.tag == "equal" { target_j = op.j1 + (n_pos - op.i1); }
                    else if op.i2 > op.i1 { target_j = op.j1 + ((n_pos - op.i1) * (op.j2 - op.j1) + (op.i2-op.i1)/2) / (op.i2 - op.i1); }
                    else { target_j = (op.j1 + op.j2)/2; }
                    break;
                }
                target_j = op.j2;
            }
            let mut bi = 0usize; let mut bd = i32::MAX;
            for (idx, b) in bounds.iter().enumerate() { let d = (*b as i32 - target_j as i32).abs(); if d < bd { bd = d; bi = idx; } }
            (bi, bd)
        } else { (0usize, 999i32) };
        let w_l = if best_idx > 0 { words[best_idx-1].0.clone() } else { String::new() };
        let w_r = if best_idx < words.len() { words[best_idx].0.clone() } else { String::new() };
        (w_l, w_r, best_dist)
    }

    fn get_at(&self, cut_ri_char: usize) -> (String,String,String,String) {
        let prefix: String = self.full_text.chars().take(cut_ri_char).collect();
        let n_pos = normalize_devanagari_for_alignment(&prefix).chars().count();
        let (p_l,p_r,pdist) = self.lookup(n_pos, &self.p_words, &self.p_bounds, &self.p_jtoi, &self.p_ops);
        let (i_l,i_r,_idist) = self.lookup(n_pos, &self.i_words, &self.i_bounds, &self.i_jtoi, &self.i_ops);
        if pdist > 6 { (String::new(), String::new(), i_l, i_r) } else { (p_l,p_r,i_l,i_r) }
    }
}

fn default_ocr_fix() -> std::collections::HashMap<String,String> {
    let mut m = std::collections::HashMap::new();
    for (k,v) in [("अशानिम्","अशनिम्"),("उपायामगृहीतः","उपयामगृहीतः"),("उपायामगृहीत","उपयामगृहीत"),("तृणवध्मम्","तूणवध्मम्"),("उत्यतः","उद्यतः"),("उत्यासाय","उद्यासाय")] {
        m.insert(k.to_string(), v.to_string());
    }
    m
}

fn can_trust_iast_left(cand_base_word: &str, i_l: &str, ia_l: &[bool]) -> bool {
    if ia_l.is_empty() || i_l.is_empty() { return false; }
    let il_n = normalize_devanagari_for_alignment(&iast_to_devanagari_clean(i_l));
    let w_n = normalize_devanagari_for_alignment(cand_base_word);
    if (il_n.chars().count() as i32 - w_n.chars().count() as i32).abs() > 1 { return false; }
    if il_n == w_n { return true; }
    let ilc: Vec<char> = il_n.chars().collect();
    let wc: Vec<char> = w_n.chars().collect();
    if ilc.len() >= 3 && wc.len() >= 3 {
        let il3s: String = ilc[..3].iter().collect();
        let w3s: String = wc[..3].iter().collect();
        let il3e: String = ilc[ilc.len()-3..].iter().collect();
        let w3e: String = wc[wc.len()-3..].iter().collect();
        return il3s == w3s || il3e == w3e;
    }
    false
}

fn matra_to_indep(ch: char) -> Option<char> {
    match ch { 'ा'=>Some('आ'),'ि'=>Some('इ'),'ी'=>Some('ई'),'ु'=>Some('उ'),'ू'=>Some('ऊ'),'ृ'=>Some('ऋ'),'ॄ'=>Some('ॠ'),'ॢ'=>Some('ऌ'),'ॣ'=>Some('ॡ'),'े'=>Some('ए'),'ै'=>Some('ऐ'),'ो'=>Some('ओ'),'ौ'=>Some('औ'), _=>None }
}
fn vow_to_matra(ch: char) -> Option<char> {
    match ch { 'आ'=>Some('ा'),'इ'=>Some('ि'),'ई'=>Some('ी'),'उ'=>Some('ु'),'ऊ'=>Some('ू'),'ऋ'=>Some('ृ'),'ॠ'=>Some('ॄ'),'ऌ'=>Some('ॢ'),'ॡ'=>Some('ॣ'),'ए'=>Some('े'),'ऐ'=>Some('ै'),'ओ'=>Some('ो'),'औ'=>Some('ौ'), _=>None }
}
fn voice_to_voiceless(ch: char) -> Option<char> { match ch { 'द'=>Some('त'),'ग'=>Some('क'),'ड'=>Some('ट'),'ब'=>Some('प'),'ज'=>Some('च'), _=>None } }

fn resolve_fused_right(r_frag: &str, l_frag: &str, w_r_base: &str, i_r: &str, ia_r: &[bool], can_trust_ia_r: bool) -> String {
    if w_r_base.is_empty() { return r_frag.to_string(); }
    let r_chars: Vec<char> = r_frag.chars().collect();
    // trailing punct
    let mut tail_start = r_chars.len();
    while tail_start > 0 {
        let c = r_chars[tail_start-1];
        if c=='।'||c=='॥'||('०'..='९').contains(&c)||('0'..='9').contains(&c)||c.is_whitespace() { tail_start-=1; } else { break; }
    }
    let r_punct: String = r_chars[tail_start..].iter().collect();
    let r_core: String = r_chars[..tail_start].iter().collect();
    let rb_core = strip_vedic_accents(&r_core);

    let w_r_base_chars: Vec<char> = w_r_base.chars().collect();
    let rb_core_chars: Vec<char> = rb_core.chars().collect();
    let prefix_rb: String = rb_core_chars.iter().take(w_r_base_chars.len()).collect();
    if normalize_devanagari_for_alignment(&prefix_rb) == normalize_devanagari_for_alignment(w_r_base) {
        let rc: Vec<char> = r_core.chars().collect();
        if rc.first() == Some(&'ऽ') && rc.len() > 1 && vow_indep().contains(&rc[1]) {
            return format!("{}{}", rc[1..].iter().collect::<String>(), r_punct);
        }
        return r_frag.to_string();
    }
    let rc: Vec<char> = r_core.chars().collect();
    if rc.first() == Some(&'ऽ') && rc.len() > 1 && vow_indep().contains(&rc[1]) {
        return format!("{}{}", rc[1..].iter().collect::<String>(), r_punct);
    }
    if rc.first() == Some(&'ऽ') {
        let mut rest_r = format!("अ{}", rc[1..].iter().collect::<String>());
        if can_trust_ia_r && ia_r.get(0).copied().unwrap_or(false) {
            rest_r = add_us_udatta_first_syl(&rest_r);
        } else if !can_trust_ia_r && w_r_base.starts_with('अ') && l_frag.matches(US_UDATTA).count() >= 2 && l_frag.ends_with(US_UDATTA) {
            rest_r = add_us_udatta_first_syl(&rest_r);
        }
        return format!("{}{}", rest_r, r_punct);
    }
    if rb_core.starts_with('छ') && w_r_base.starts_with('श') && w_r_base.chars().count() >= 3 {
        let wprefix: String = w_r_base.chars().skip(1).take(3.min(w_r_base.chars().count()-1)).collect();
        let rprefix: String = rb_core.chars().skip(1).take(wprefix.chars().count()).collect();
        if rprefix == wprefix {
            let mut out = String::from("श");
            out.push_str(&rc[1..].iter().collect::<String>());
            out.push_str(&r_punct);
            return out;
        }
    }

    let mut w_r_cands: Vec<String> = vec![w_r_base.to_string()];
    let i_r_deva = if i_r.is_empty() { String::new() } else { normalize_pada_geminates(&strip_vedic_accents(&iast_to_devanagari_clean(i_r))) };
    if !i_r_deva.is_empty() && i_r_deva != w_r_base { w_r_cands.push(i_r_deva.clone()); }
    let extra: Vec<String> = w_r_cands.iter().filter_map(|b| {
        let bc: Vec<char> = b.chars().collect();
        if bc.len() >= 3 {
            let last = *bc.last().unwrap();
            if last == 'उ' || last == 'ऊ' { let mut v = bc[..bc.len()-1].to_vec(); v.push('्'); v.push('व'); return Some(v.into_iter().collect()); }
            if last == 'इ' || last == 'ई' { let mut v = bc[..bc.len()-1].to_vec(); v.push('्'); v.push('य'); return Some(v.into_iter().collect()); }
        }
        None
    }).collect();
    w_r_cands.extend(extra);

    let rb_chars: Vec<char> = rb_core.chars().collect();
    let rcore_chars: Vec<char> = r_core.chars().collect();
    let max_skip = 6.min(rb_chars.len());
    for i_skip in 0..max_skip {
        let rem_rb: String = rb_chars[i_skip..].iter().collect();
        let rem_rb_noava: Option<String> = if i_skip == 0 && rb_core.contains('ऽ') { Some(rem_rb.replace('ऽ', "")) } else { None };
        for wr_b in &w_r_cands {
            let wr_chars: Vec<char> = wr_b.chars().collect();
            // sh -> ch special
            if rem_rb.starts_with('छ') && wr_b.starts_with('श') && wr_chars.len() >= 3 {
                let wpre: String = wr_chars[1..(4.min(wr_chars.len()))].iter().collect();
                let rpre: String = rem_rb.chars().skip(1).take(wpre.chars().count()).collect();
                if rpre == wpre {
                    // find raw index
                    let mut raw_i = 0usize; let mut seen = 0usize;
                    while raw_i < rcore_chars.len() && seen < i_skip { let c = rcore_chars[raw_i]; if !re_all_vedic().is_match(&c.to_string()) { seen+=1; } raw_i+=1; }
                    while raw_i < rcore_chars.len() && (re_all_vedic().is_match(&rcore_chars[raw_i].to_string()) || rcore_chars[raw_i]=='्') { raw_i+=1; }
                    if raw_i < rcore_chars.len() && rcore_chars[raw_i]=='छ' {
                        let mut out = String::from("श");
                        out.extend(rcore_chars[raw_i+1..].iter());
                        out.push_str(&r_punct);
                        return out;
                    }
                }
            }

            let max_woff = if !wr_chars.is_empty() && vow_indep().contains(&wr_chars[0]) { 2usize.min(wr_chars.len()) } else { 1usize.min(wr_chars.len()) };
            for w_off in 0..max_woff {
                let w_suf: String = wr_chars[w_off..].iter().collect();
                if w_suf.is_empty() { continue; }
                let w_suf_chars: Vec<char> = w_suf.chars().collect();
                let mut w_lens: Vec<usize> = vec![w_suf_chars.len(), w_suf_chars.len().saturating_sub(1)];
                if w_suf.ends_with("म्") || w_suf.ends_with("ः") || w_suf.ends_with("त्") || w_suf.ends_with("न्") { w_lens.push(w_suf_chars.len().saturating_sub(2)); }
                if w_off==1 && w_suf_chars.len() >= 5 { w_lens.push(4); w_lens.push(3); }
                for w_len in w_lens {
                    let allow_vow_c = i_skip <= 2 && w_off==1 && !wr_chars.is_empty() && vow_indep().contains(&wr_chars[0]) && wr_chars.len() <= 4 && w_len==1 && wr_chars.len()>1 && cons_deva().contains(&wr_chars[1]);
                    if w_len < 2.min(wr_chars.len()) && !allow_vow_c { continue; }
                    let sub: String = w_suf_chars.iter().take(w_len).collect();
                    if sub.chars().count()==2 && sub.ends_with('्') && !allow_vow_c && wr_chars.len()>3 { continue; }
                    let ava_hit = rem_rb_noava.as_ref().map(|s| s.starts_with(&sub) && sub.chars().count()>=2).unwrap_or(false);
                    if !(rem_rb.starts_with(&sub) || ava_hit) { continue; }
                    // compute raw_i
                    let mut raw_i = 0usize; let mut seen = 0usize;
                    while raw_i < rcore_chars.len() && seen < i_skip {
                        if !re_all_vedic().is_match(&rcore_chars[raw_i].to_string()) { seen+=1; }
                        raw_i+=1;
                    }
                    while raw_i < rcore_chars.len() && re_all_vedic().is_match(&rcore_chars[raw_i].to_string()) { raw_i+=1; }
                    let skipped_piece: String = rcore_chars[..raw_i].iter().collect();
                    let tail_piece: String = rcore_chars[raw_i..].iter().collect();
                    let tchars: Vec<char> = tail_piece.chars().collect();
                    if !tchars.is_empty() {
                        let c0 = tchars[0];
                        if matras().contains(&c0) || c0=='्' || c0=='᳓'||c0=='᳙'||c0=='ं'||c0=='ः'||c0=='ँ' { continue; }
                    }
                    let new_prefix: String = wr_chars[..w_off].iter().collect();
                    if new_prefix.is_empty() && i_skip==0 { return format!("{}{}", r_core, r_punct); }
                    let mut cand_p = format!("{}{}", new_prefix, tail_piece);
                    if (can_trust_ia_r && ia_r.get(0).copied().unwrap_or(false)) || (!can_trust_ia_r && i_skip>0 && skipped_piece.contains(US_UDATTA)) {
                        cand_p = add_us_udatta_first_syl(&cand_p);
                    }
                    return format!("{}{}", cand_p, r_punct);
                }
            }
        }
    }
    r_frag.to_string()
}

fn try_left_match(l_frag: &str, cand_base_word: &str, i_l: &str, ia_l: &[bool]) -> Option<String> {
    let lb_core = strip_vedic_accents(l_frag);
    let trust_ia_l = can_trust_iast_left(cand_base_word, i_l, ia_l);
    if lb_core.ends_with(cand_base_word) {
        let mut res = resolve_pausa_word_end(l_frag, cand_base_word);
        if trust_ia_l && !ia_l.last().copied().unwrap_or(true) {
            res = drop_us_udatta_last_syl(&res);
        } else if !trust_ia_l && cand_base_word == "स्वाहा" && res.matches(US_UDATTA).count() >= 2 && res.ends_with(&format!("हा{}", US_UDATTA)) {
            res = drop_us_udatta_last_syl(&res);
        }
        return Some(res);
    }
    let mut tail_variants: Vec<String> = vec![cand_base_word.to_string()];
    if cand_base_word.chars().count() > 1 {
        let inner: String = cand_base_word.chars().take(cand_base_word.chars().count()-1).skip(0).collect();
        if inner.contains('ः') {
            let tail_sub = cand_base_word.rsplit('ः').next().unwrap_or("").to_string();
            if tail_sub.chars().count() >= 3 { tail_variants.push(tail_sub); }
        }
    }
    let mut base_cands: Vec<String> = vec![lb_core.clone()];
    if lb_core.ends_with('ऽ') { base_cands.insert(0, lb_core.trim_end_matches('ऽ').to_string()); }
    let extra1: Vec<String> = base_cands.iter().filter_map(|c_init| {
        let chs: Vec<char> = c_init.chars().collect();
        if chs.len() >= 2 && matras().contains(chs.last().unwrap()) { Some(chs[..chs.len()-1].iter().collect()) } else { None }
    }).collect();
    base_cands.extend(extra1);
    let mut extra2: Vec<String> = Vec::new();
    for c_init in &base_cands {
        let chs: Vec<char> = c_init.chars().collect();
        if chs.last() == Some(&'र') && cand_base_word.ends_with('ः') && chs.len() >= 2 { extra2.push(chs[..chs.len()-1].iter().collect()); }
        else if chs.len() >= 2 && chs[chs.len()-2]=='्' && chs[chs.len()-1]=='य' && (cand_base_word.ends_with('ि') || cand_base_word.ends_with('ी')) && chs.len() >= 3 { extra2.push(chs[..chs.len()-2].iter().collect()); }
        else if chs.len() >= 2 && chs[chs.len()-2]=='्' && chs[chs.len()-1]=='व' && (cand_base_word.ends_with('ु') || cand_base_word.ends_with('ू')) && chs.len() >= 3 { extra2.push(chs[..chs.len()-2].iter().collect()); }
    }
    base_cands.extend(extra2);

    let mut pref_list: Vec<(String,String,bool)> = Vec::new();
    for tv in &tail_variants {
        let tvc: Vec<char> = tv.chars().collect();
        let min_plen = 2.max(tvc.len() as i32 - 4) as usize;
        let mut p_len = tvc.len() as i32;
        while p_len >= min_plen as i32 {
            let pl = p_len as usize;
            let pref: String = tvc[..pl].iter().collect();
            let rem: String = tvc[pl..].iter().collect();
            pref_list.push((pref, rem, false));
            p_len -= 1;
        }
        if !tvc.is_empty() && tvc[0]=='अ' && tvc.len() >= 3 {
            let min2 = 2.max(tvc.len() as i32 - 3) as usize;
            let mut p_len = tvc.len() as i32;
            while p_len >= min2 as i32 {
                let pl = p_len as usize;
                let pref: String = tvc[1..pl].iter().collect();
                let rem: String = tvc[pl..].iter().collect();
                pref_list.push((pref, rem, true));
                p_len -= 1;
            }
        } else if !tvc.is_empty() && vow_indep().contains(&tvc[0]) && tvc.len() >= 3 {
            if let Some(m0) = vow_to_matra(tvc[0]) {
                let min2 = 2.max(tvc.len() as i32 - 3) as usize;
                let mut p_len = tvc.len() as i32;
                while p_len >= min2 as i32 {
                    let pl = p_len as usize;
                    let mut pref = String::new(); pref.push(m0); pref.extend(tvc[1..pl].iter());
                    let rem: String = tvc[pl..].iter().collect();
                    pref_list.push((pref, rem, false));
                    p_len -= 1;
                }
            }
        }
        if !tvc.is_empty() && vow_indep().contains(&tvc[0]) && tvc.len() >= 3 {
            let needle = format!("ऽ{}", tvc[0]);
            if lb_core.ends_with(&needle) {
                let pref = tvc[0].to_string();
                let rem: String = tvc[1..].iter().collect();
                pref_list.push((pref, rem, false));
            }
        }
    }

    for (pref, rem_base, need_cons_before) in &pref_list {
        let pref_chars: Vec<char> = pref.chars().collect();
        let allow_short_vow_ava = pref_chars.len()==1 && vow_indep().contains(&pref_chars[0]) && lb_core.ends_with(&format!("ऽ{}", pref));
        let allow_short_ah_c = *need_cons_before && pref_chars.len()==1 && (
            ((rem_base == "ः" || rem_base=="म्" || rem_base=="त्" || rem_base=="न्") && (lb_core.ends_with(&format!("{}ऽ", pref)) || lb_core.ends_with(&format!("{}ो", pref))))
            || ((rem_base=="ि" || rem_base=="ी") && lb_core.ends_with(&format!("{}्य", pref)))
        );
        if (pref_chars.len() < 2 && !allow_short_ah_c && !allow_short_vow_ava) || (pref_chars.len() < 3 && pref.ends_with('्')) { continue; }
        for cand_t in &base_cands {
            let mut cand_norm = cand_t.clone();
            let mut voiced_fix = false;
            if !cand_t.ends_with(pref) {
                let ctchars: Vec<char> = cand_t.chars().collect();
                if let Some(&last) = ctchars.last() {
                    if let Some(vl) = voice_to_voiceless(last) {
                        let mut alt = ctchars[..ctchars.len()-1].to_vec(); alt.push(vl);
                        let alt_s: String = alt.into_iter().collect();
                        if alt_s.ends_with(pref) { cand_norm = alt_s; voiced_fix = true; }
                    }
                }
            }
            if !cand_norm.ends_with(pref) && pref.starts_with('श') && cand_t.chars().count() >= pref.chars().count() {
                let ctchars: Vec<char> = cand_t.chars().collect();
                let pc = pref.chars().count();
                let pos_c = ctchars.len() - pc;
                if ctchars.get(pos_c) == Some(&'छ') {
                    let tail: String = ctchars[pos_c+1..].iter().collect();
                    let pref_tail: String = pref.chars().skip(1).collect();
                    if tail == pref_tail {
                        let mut nn: Vec<char> = ctchars[..pos_c].to_vec(); nn.push('श'); nn.extend(ctchars[pos_c+1..].iter());
                        cand_norm = nn.into_iter().collect();
                    }
                }
            }
            if !cand_norm.ends_with(pref) { continue; }
            if *need_cons_before {
                let ctchars: Vec<char> = cand_t.chars().collect();
                let b_idx = ctchars.len() - pref.chars().count();
                if b_idx == 0 { continue; }
                let prev = ctchars[b_idx-1];
                if !cons_deva().contains(&prev) && !matras().contains(&prev) && prev != 'ऽ' { continue; }
            }
            let target_b = cand_t.chars().count();
            let lfrag_chars: Vec<char> = l_frag.chars().collect();
            let mut end_raw = 0usize; let mut seen = 0usize;
            while end_raw < lfrag_chars.len() && seen < target_b {
                let c = lfrag_chars[end_raw];
                if !re_all_vedic().is_match(&c.to_string()) { seen += 1; }
                end_raw += 1;
            }
            while end_raw < lfrag_chars.len() && matches!(lfrag_chars[end_raw], '᳓'|'᳙'|'ं'|'ः'|'ँ') { end_raw += 1; }
            let mut prefix_kept: String = lfrag_chars[..end_raw].iter().collect();
            let mut dropped_acc = String::new();
            if !rem_base.is_empty() {
                let rfirst = rem_base.chars().next().unwrap();
                if rfirst == '्' || matras().contains(&rfirst) {
                    if let Ok(Some(m)) = FRegex::new(r"([᳓᳙॒॑]+)$").unwrap().captures(&prefix_kept) {
                        let g1 = m.get(1).unwrap().as_str().to_string();
                        if matras().contains(&rfirst) { dropped_acc = g1.clone(); }
                        prefix_kept = prefix_kept[..m.get(0).unwrap().start()].to_string();
                    }
                }
            }
            if rem_base == "म्" && (prefix_kept.ends_with('ं') || prefix_kept.ends_with('ँ')) {
                prefix_kept.pop();
            }
            if voiced_fix && rem_base == "्" {
                let mut pc: Vec<char> = prefix_kept.chars().collect();
                if let Some(last) = pc.last_mut() { if let Some(vl)=voice_to_voiceless(*last) { *last = vl; } }
                prefix_kept = pc.into_iter().collect();
            }
            let mut cand_l = resolve_pausa_word_end(&format!("{}{}{}", prefix_kept, rem_base, dropped_acc), cand_base_word);
            if trust_ia_l {
                if !ia_l.last().copied().unwrap_or(true) {
                    cand_l = drop_us_udatta_last_syl(&cand_l);
                } else {
                    let syls = syllable_char_spans(&cand_l);
                    if let Some(last) = syls.last() {
                        if !last.us_marks.contains(US_UDATTA) {
                            let chars: Vec<char> = cand_l.chars().collect();
                            let mut out: Vec<char> = chars[..last.end].to_vec();
                            out.push(US_UDATTA);
                            out.extend_from_slice(&chars[last.end..]);
                            cand_l = out.into_iter().collect();
                        }
                    }
                }
            } else if cand_base_word == "स्वाहा" && cand_l.matches(US_UDATTA).count() >= 2 && cand_l.ends_with(&format!("हा{}", US_UDATTA)) {
                cand_l = drop_us_udatta_last_syl(&cand_l);
            }
            return Some(cand_l);
        }
    }
    None
}

fn resolve_fused_seam(l_frag: &str, r_frag: &str, p_l: &str, p_r: &str, i_l: &str, i_r: &str) -> (String,String) {
    let mut pl = p_l.to_string();
    let mut pr = p_r.to_string();
    if pl.is_empty() && !i_l.is_empty() { pl = iast_to_devanagari_clean(i_l); }
    if pr.is_empty() && !i_r.is_empty() { pr = iast_to_devanagari_clean(i_r); }
    let w_l_base = if pl.is_empty() { String::new() } else { normalize_pada_geminates(&strip_vedic_accents(&pl)) };
    let w_r_base = if pr.is_empty() { String::new() } else { normalize_pada_geminates(&strip_vedic_accents(&pr)) };
    let ia_l = if i_l.is_empty() { vec![] } else { iast_word_udattas(i_l) };
    let ia_r = if i_r.is_empty() { vec![] } else { iast_word_udattas(i_r) };
    let w_r_n = normalize_devanagari_for_alignment(&w_r_base);
    let i_r_n = if i_r.is_empty() { String::new() } else { normalize_devanagari_for_alignment(&iast_to_devanagari_clean(i_r)) };
    let can_trust_ia_r = !ia_r.is_empty() && !i_r_n.is_empty() && !w_r_n.is_empty() && i_r_n.starts_with(&w_r_n.chars().take(3.min(w_r_n.chars().count())).collect::<String>());

    let new_r = resolve_fused_right(r_frag, l_frag, &w_r_base, i_r, &ia_r, can_trust_ia_r);

    let mut new_l = l_frag.to_string();
    if strip_vedic_accents(l_frag) == "मऽ" && (w_l_base=="मे" || w_l_base=="च" || i_l=="ma") {
        new_l = FRegex::new(r"^म([᳓᳙]*)ऽ$").unwrap().replace(l_frag, "मे${1}").into_owned();
    } else if !w_l_base.is_empty() {
        let mut got_l = try_left_match(l_frag, &w_l_base, i_l, &ia_l);
        if got_l.is_none() {
            let pausa_l = resolve_pausa_word_end(l_frag, &w_l_base);
            if pausa_l != l_frag { got_l = Some(pausa_l); }
        }
        if got_l.is_none() && !i_l.is_empty() {
            let i_l_deva = normalize_pada_geminates(&strip_vedic_accents(&iast_to_devanagari_clean(i_l)));
            let w_l_base_n2: String = normalize_devanagari_for_alignment(&w_l_base).chars().take(2).collect();
            let lfrag_n = normalize_devanagari_for_alignment(l_frag);
            let pl_wrong = w_l_base.is_empty() || !lfrag_n.contains(&w_l_base_n2);
            let i_l_n = normalize_devanagari_for_alignment(&i_l_deva);
            let w_l_n = normalize_devanagari_for_alignment(&w_l_base);
            if !i_l_deva.is_empty() && i_l_deva != w_l_base && (pl_wrong || i_l_n.chars().count() <= w_l_n.chars().count()+1) {
                got_l = try_left_match(l_frag, &i_l_deva, i_l, &ia_l);
            }
        }
        new_l = resolve_pausa_word_end(got_l.as_deref().unwrap_or(l_frag), &w_l_base);
    }
    if !w_l_base.ends_with('ः') && r_frag.starts_with('ऽ') && FRegex::new(r"ो([᳓᳙]*)$").unwrap().is_match(&new_l).unwrap_or(false) && !i_l.is_empty() {
        let i_l_n = normalize_devanagari_for_alignment(&iast_to_devanagari_clean(i_l));
        if i_l_n.ends_with('h') {
            new_l = FRegex::new(r"ो([᳓᳙]*)$").unwrap().replace(&new_l, "ः$1").into_owned();
            if !ia_l.is_empty() && !ia_l.last().copied().unwrap_or(true) {
                new_l = drop_us_udatta_last_syl(&new_l);
            }
        }
    }
    (new_l, new_r)
}

fn resolve_space_seam_edges(w_l: &str, w_r: &str, p_l: &str, p_r: &str, i_l: &str, i_r: &str, adjust_left_udatta: bool) -> (String,String) {
    let mut new_l = w_l.to_string();
    let mut new_r = w_r.to_string();
    let ia_l = if i_l.is_empty() { vec![] } else { iast_word_udattas(i_l) };
    let ia_r = if i_r.is_empty() { vec![] } else { iast_word_udattas(i_r) };
    let can_trust_ia_l = adjust_left_udatta && !ia_l.is_empty() && !p_l.is_empty() && !i_l.is_empty() && normalize_devanagari_for_alignment(i_l).chars().count() <= normalize_devanagari_for_alignment(p_l).chars().count() + 2;
    if new_r.starts_with('ऽ') {
        let rc: Vec<char> = new_r.chars().collect();
        if rc.len() > 1 && vow_indep().contains(&rc[1]) {
            new_r = rc[1..].iter().collect();
        } else {
            let mut rest_r = format!("अ{}", rc[1..].iter().collect::<String>());
            let can_accent_r = !adjust_left_udatta && !ia_r.is_empty() && ia_r[0] && !i_r.is_empty() && !p_r.is_empty() && normalize_devanagari_for_alignment(&iast_to_devanagari_clean(i_r)).starts_with(&normalize_devanagari_for_alignment(&strip_vedic_accents(p_r)).chars().take(3).collect::<String>());
            if (adjust_left_udatta && !ia_r.is_empty() && ia_r[0]) || can_accent_r {
                rest_r = add_us_udatta_first_syl(&rest_r);
            }
            new_r = rest_r;
            if can_trust_ia_l && !ia_l.last().copied().unwrap_or(true) { new_l = drop_us_udatta_last_syl(&new_l); }
        }
    } else if !p_r.is_empty() {
        let pr_b = normalize_pada_geminates(&strip_vedic_accents(p_r));
        let wr_b = strip_vedic_accents(&new_r);
        if wr_b.starts_with('छ') && pr_b.starts_with('श') && pr_b.chars().count() >= 3 {
            let pr_pref: String = pr_b.chars().skip(1).take(3.min(pr_b.chars().count()-1)).collect();
            let wr_pref: String = wr_b.chars().skip(1).take(pr_pref.chars().count()).collect();
            if wr_pref == pr_pref {
                let mut out = String::from("श");
                out.extend(new_r.chars().skip(1));
                new_r = out;
            }
        }
    }
    if !p_l.is_empty() {
        let pl_stripped = strip_vedic_accents(p_l);
        new_l = resolve_pausa_word_end(&new_l, if adjust_left_udatta { p_l } else { &pl_stripped });
        if can_trust_ia_l && !ia_l.last().copied().unwrap_or(true) && w_r.starts_with('ऽ') && !new_r.starts_with('ऽ') {
            new_l = drop_us_udatta_last_syl(&new_l);
        }
    }
    (new_l, new_r)
}

pub fn resolve_seam_boundaries(slices: &[String], full_text: &str, cut_positions: &[usize], pada_inner: &str, iast_text: &str) -> (Vec<String>, Vec<(String,String,String)>) {
    if slices.len() <= 1 { return (slices.to_vec(), vec![]); }
    let mut out = slices.to_vec();
    let mut logs: Vec<(String,String,String)> = Vec::new();
    let lookup = CutLookup::new(full_text, pada_inner, iast_text, &default_ocr_fix());
    let full_chars: Vec<char> = full_text.chars().collect();
    for (k, &ri) in cut_positions.iter().enumerate() {
        let tok_fused = ri > 0 && ri < full_chars.len() && full_chars[ri-1] != ' ' && full_chars[ri-1] != '।' && full_chars[ri] != ' ';
        let (p_l,p_r,i_l,i_r) = lookup.get_at(ri);
        // match left
        let left = out[k].clone();
        let right = out[k+1].clone();
        let (pref_l, w_l, punct_l) = split_left_word(&left);
        let (w_r, suf_r) = split_right_word(&right);
        if w_l.is_empty() || w_r.is_empty() { continue; }
        let old_pair = format!("{}{} | {}", w_l, punct_l, w_r);
        let (new_w_l, new_w_r) = if tok_fused {
            resolve_fused_seam(&w_l, &w_r, &p_l, &p_r, &i_l, &i_r)
        } else {
            resolve_space_seam_edges(&w_l, &w_r, &p_l, &p_r, &i_l, &i_r, true)
        };
        out[k] = format!("{}{}{}", pref_l, new_w_l, punct_l);
        out[k+1] = format!("{}{}", new_w_r, suf_r);
        let new_w_l_disp = out[k].split_whitespace().last().unwrap_or("").to_string();
        let new_w_r_disp = out[k+1].split_whitespace().next().unwrap_or("").to_string();
        let new_pair = format!("{} | {}", new_w_l_disp, new_w_r_disp);
        if old_pair != new_pair || tok_fused {
            logs.push((old_pair, new_pair, if tok_fused {"FUSED".to_string()} else {"SPACE".to_string()}));
        }
    }
    (out, logs)
}

fn split_left_word(s: &str) -> (String,String,String) {
    // ^(.*?)(\S+?)([।]*)$
    let chars: Vec<char> = s.chars().collect();
    // strip trailing danda
    let mut end = chars.len();
    while end > 0 && chars[end-1] == '।' { end -= 1; }
    let punct: String = chars[end..].iter().collect();
    // find last space before end
    let mut ws = end;
    while ws > 0 && !chars[ws-1].is_whitespace() { ws -= 1; }
    let pref: String = chars[..ws].iter().collect();
    let word: String = chars[ws..end].iter().collect();
    if word.is_empty() { return (s.to_string(), String::new(), String::new()); }
    (pref, word, punct)
}
fn split_right_word(s: &str) -> (String,String) {
    let chars: Vec<char> = s.chars().collect();
    let mut end = 0usize;
    while end < chars.len() && !chars[end].is_whitespace() { end += 1; }
    let word: String = chars[..end].iter().collect();
    let suf: String = chars[end..].iter().collect();
    (word, suf)
}

fn toks_norm_spans(toks: &[String]) -> (Vec<(usize,usize,usize,String,String)>, usize) {
    let mut spans = Vec::new();
    let mut acc: usize = 0;
    for (idx, tk) in toks.iter().enumerate() {
        let nt = normalize_devanagari_for_alignment(tk);
        let nlen = nt.chars().count();
        spans.push((idx, acc, acc+nlen, tk.clone(), nt));
        acc += nlen;
    }
    (spans, acc)
}

fn compute_mula_ak_cuts(toks: &[String], vps: &[String]) -> (Vec<(usize,i32)>, Vec<String>) {
    let (spans, total_m) = toks_norm_spans(toks);
    let m_norm: String = spans.iter().map(|s| s.4.as_str()).collect();
    let vn: Vec<String> = vps.iter().map(|v| normalize_devanagari_for_alignment(&strip_danda_number(v))).collect();
    let v_norm: String = vn.concat();
    let opcodes = sequence_opcodes(&v_norm, &m_norm);
    let map_v_to_m = |vx: usize| -> usize {
        for op in &opcodes {
            if op.i1 <= vx && vx <= op.i2 {
                if op.tag == "equal" { return op.j1 + (vx - op.i1); }
                if op.i2 > op.i1 { return op.j1 + ((vx - op.i1) * (op.j2 - op.j1) + (op.i2-op.i1)/2) / (op.i2-op.i1); }
                return (op.j1 + op.j2)/2;
            }
        }
        m_norm.chars().count()
    };
    let mut cut_m_coords: Vec<usize> = Vec::new();
    let mut acc_v: usize = 0;
    for k in 0..(vps.len()-1) {
        acc_v += vn[k].chars().count();
        let mut mc = map_v_to_m(acc_v).min(total_m);
        if let Some(&last) = cut_m_coords.last() { if mc < last { mc = last; } }
        cut_m_coords.push(mc);
    }
    let mut resolved_cuts: Vec<(usize,i32)> = Vec::new();
    for (k, &mc) in cut_m_coords.iter().enumerate() {
        let mut snapped_edge: Option<(usize,i32)> = None;
        for (idx, m1, _m2, _tk, nt) in &spans {
            if (*m1 as i32 - mc as i32).abs() <= 2 {
                let nxt_v: String = vn.get(k+1).map(|s| s.chars().take(4).collect()).unwrap_or_default();
                let prv_v: String = vn.get(k).map(|s| { let c: Vec<char>=s.chars().collect(); c[c.len().saturating_sub(4)..].iter().collect() }).unwrap_or_default();
                let nt_start: String = nt.chars().take(2).collect();
                let nxt_start: String = nxt_v.chars().take(2).collect();
                let prev_end: String = if *idx > 0 { let pc: Vec<char>=spans[*idx-1].4.chars().collect(); pc[pc.len().saturating_sub(2)..].iter().collect() } else { String::new() };
                let prv_end2: String = { let c: Vec<char>=prv_v.chars().collect(); c[c.len().saturating_sub(2)..].iter().collect() };
                if (!nxt_v.is_empty() && nt_start == nxt_start) || (*idx>0 && !prv_v.is_empty() && prev_end == prv_end2) {
                    snapped_edge = Some((*idx, 0)); break;
                }
            }
        }
        if snapped_edge.is_none() && (total_m as i32 - mc as i32).abs() <= 2 {
            snapped_edge = Some((toks.len(), 0));
        }
        if let Some(se) = snapped_edge {
            let mut se2 = se;
            if let Some(&last) = resolved_cuts.last() { if se2.0 < last.0 || (se2.0==last.0 && se2.1 < last.1) { se2 = last; } }
            resolved_cuts.push(se2);
        } else {
            let mut t_hit: Option<usize> = None;
            for (idx,m1,m2,_,_) in &spans { if *m1 < mc && mc < *m2 { t_hit = Some(*idx); break; } }
            if let Some(th) = t_hit { resolved_cuts.push((th, -((mc - spans[th].1) as i32))); }
            else {
                let mut best_t = 0usize; let mut best_d = i32::MAX;
                for i in 0..=spans.len() { let b = if i < spans.len() { spans[i].1 } else { total_m }; let d=(b as i32 - mc as i32).abs(); if d < best_d { best_d=d; best_t=i; } }
                resolved_cuts.push((best_t, 0));
            }
        }
    }
    // group by tok for sub-token cuts
    use std::collections::BTreeMap;
    let mut by_tok: BTreeMap<usize, Vec<(usize, i32)>> = BTreeMap::new();
    for (k,(ti,off)) in resolved_cuts.iter().enumerate() { if *off < 0 { by_tok.entry(*ti).or_default().push((k, -*off)); } }
    let mut ak_cuts: Vec<(usize, i32)> = resolved_cuts.iter().map(|(ti,co)| (*ti, if *co==0 {0} else {-1})).collect();
    let mut flags: Vec<String> = Vec::new();
    for (ti, items) in by_tok {
        let tk = &toks[ti];
        let ak = split_aksharas(tk);
        let mut pieces_norm: Vec<usize> = Vec::new();
        for a_i in 0..=ak.len() {
            let joined: String = ak[..a_i].concat();
            pieces_norm.push(normalize_devanagari_for_alignment(&joined).chars().count());
        }
        let mut last_edge: usize = 0;
        for (k, rel_m) in items {
            let mut best_a = last_edge; let mut best_score = (i32::MAX, 1i32);
            for a_i in last_edge..=ak.len() {
                let score = ((pieces_norm[a_i] as i32 - rel_m).abs(), if a_i==0 || a_i==ak.len() {1} else {0});
                if score < best_score { best_score=score; best_a=a_i; }
            }
            let char_off: usize = ak[..best_a].iter().map(|s| s.chars().count()).sum();
            ak_cuts[k] = (ti, best_a as i32);
            last_edge = best_a;
            let left: String = tk.chars().take(char_off).collect();
            let right: String = tk.chars().skip(char_off).collect();
            flags.push(format!("mul_cut:{}|{}", left, right));
        }
    }
    (ak_cuts, flags)
}

fn slice_from_ak_cuts(toks: &[String], ak_cuts: &[(usize,i32)]) -> (Vec<String>, Vec<(usize,usize)>) {
    let mut char_cuts: Vec<(usize,usize)> = Vec::new();
    for &(ti, ai) in ak_cuts {
        if ai <= 0 || ti >= toks.len() { char_cuts.push((ti,0)); }
        else {
            let ak = split_aksharas(&toks[ti]);
            let aii = (ai as usize).min(ak.len());
            let char_off: usize = ak[..aii].iter().map(|s| s.chars().count()).sum();
            char_cuts.push((ti, char_off));
        }
    }
    let mut pts: Vec<(usize,usize)> = vec![(0,0)];
    pts.extend(char_cuts.iter().cloned());
    pts.push((toks.len(),0));
    let mut out: Vec<String> = Vec::new();
    for w in pts.windows(2) {
        let (t1,c1)=w[0]; let (t2,c2)=w[1];
        if (t1,c1)==(t2,c2) { out.push(String::new()); continue; }
        if t1==t2 {
            let s: String = toks[t1].chars().skip(c1).take(c2.saturating_sub(c1)).collect();
            out.push(s);
        } else {
            let mut parts: Vec<String> = Vec::new();
            let t1chars: Vec<char> = toks[t1].chars().collect();
            if c1 < t1chars.len() { parts.push(t1chars[c1..].iter().collect()); }
            for mid in (t1+1)..t2 { parts.push(toks[mid].clone()); }
            if t2 < toks.len() && c2 > 0 { parts.push(toks[t2].chars().take(c2).collect()); }
            out.push(parts.join(" "));
        }
    }
    (out, char_cuts)
}

pub fn slice_mula_verbatim(hmul: &str, raw_slices: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let toks: Vec<String> = Regex::new(r"\S+").unwrap().find_iter(hmul).map(|m| m.as_str().to_string()).collect();
    if raw_slices.len() <= 1 {
        let joined = if toks.is_empty() { hmul.to_string() } else { toks.join(" ") };
        return Ok((vec![joined], vec![]));
    }
    let (ak_cuts, flags) = compute_mula_ak_cuts(&toks, raw_slices);
    let (out_slices, _char_cuts) = slice_from_ak_cuts(&toks, &ak_cuts);
    let a: String = out_slices.concat().split_whitespace().collect();
    let b: String = toks.concat().split_whitespace().collect();
    if a != b { return Err("Verbatim मूलम् slice concatenation mismatch".to_string()); }
    Ok((out_slices, flags))
}

pub fn resolve_mula_seams(hmul: &str, raw_slices: &[String], resolved_vps: &[String], pada_inner: &str, iast_text: &str) -> Result<Vec<String>, String> {
    let toks: Vec<String> = Regex::new(r"\S+").unwrap().find_iter(hmul).map(|m| m.as_str().to_string()).collect();
    let hm_norm_sp = toks.join(" ");
    if raw_slices.len() <= 1 {
        return Ok(vec![if toks.is_empty() { hmul.to_string() } else { hm_norm_sp }]);
    }
    let hm_us = dependent_to_us_preserving(&hm_norm_sp, r"[।॥,;]+", r"\+\+\+\((.+?)\)\+\+\+");
    let toks_us: Vec<String> = hm_us.split(' ').map(|s| s.to_string()).collect();
    let (ak_cuts, _flags) = compute_mula_ak_cuts(&toks, raw_slices);
    let (dep_slices, _char_cuts_dep) = slice_from_ak_cuts(&toks, &ak_cuts);
    let a: String = dep_slices.concat().split_whitespace().collect();
    let b: String = toks.concat().split_whitespace().collect();
    if a != b { return Err("मूलम् slice concatenation mismatch before seam fix".to_string()); }
    if toks_us.len() != toks.len() { return Ok(dep_slices); }

    // adjust ak cuts for us tokens
    let mut ak_cuts_u: Vec<(usize,i32)> = Vec::new();
    for &(ti, ai) in &ak_cuts {
        if ai > 0 && ti < toks.len() && split_aksharas(&toks[ti]).len() != split_aksharas(&toks_us[ti]).len() {
            let ak_t = split_aksharas(&toks[ti]);
            let rel_m = normalize_devanagari_for_alignment(&ak_t[..(ai as usize).min(ak_t.len())].concat()).chars().count();
            let aku = split_aksharas(&toks_us[ti]);
            let mut pu: Vec<usize> = Vec::new();
            for j in 0..=aku.len() { pu.push(normalize_devanagari_for_alignment(&aku[..j].concat()).chars().count()); }
            let mut best_j = 0usize; let mut best_d = i32::MAX;
            for j in 0..=aku.len() { let d=(pu[j] as i32 - rel_m as i32).abs(); if d < best_d { best_d=d; best_j=j; } }
            ak_cuts_u.push((ti, best_j as i32));
        } else {
            ak_cuts_u.push((ti, ai));
        }
    }
    let (us_slices, char_cuts_u) = slice_from_ak_cuts(&toks_us, &ak_cuts_u);
    // token starts in us
    let mut tok_starts_us: Vec<usize> = Vec::new();
    let mut pos: usize = 0;
    for tok in &toks_us { tok_starts_us.push(pos); pos += tok.chars().count() + 1; }
    let mut cuts_us: Vec<usize> = Vec::new();
    for &(ti, co) in &char_cuts_u {
        let v = if ti < toks_us.len() { tok_starts_us[ti] + co } else { hm_us.chars().count() };
        cuts_us.push(v);
    }
    let lookup = CutLookup::new(&hm_us, pada_inner, iast_text, &default_ocr_fix());
    let hm_us_chars: Vec<char> = hm_us.chars().collect();

    let mut out_dep = dep_slices;
    let mut out_us = us_slices;
    for (k, &ri) in cuts_us.iter().enumerate() {
        let tok_fused = ri > 0 && ri < hm_us_chars.len() && hm_us_chars[ri-1] != ' ' && hm_us_chars[ri-1] != '।' && hm_us_chars[ri] != ' ';
        let (pref_l, w_l_u, punc_l) = split_left_word(&out_us[k]);
        let (w_r_u, suf_r) = split_right_word(&out_us[k+1]);
        let (pref_ld, _wld, punc_ld) = split_left_word(&out_dep[k]);
        let (_wrd, suf_rd) = split_right_word(&out_dep[k+1]);
        if w_l_u.is_empty() || w_r_u.is_empty() { continue; }
        let (p_l,p_r,i_l,i_r) = lookup.get_at(ri);
        let vp_w_l = resolved_vps.get(k).and_then(|s| s.split_whitespace().last()).map(|w| normalize_pada_geminates(&strip_vedic_accents(&w.trim_end_matches('।').to_string()))).unwrap_or_default();
        let vp_w_r = resolved_vps.get(k+1).and_then(|s| s.split_whitespace().next()).map(|w| normalize_pada_geminates(&strip_vedic_accents(w))).unwrap_or_default();

        let (mut new_w_l_u, mut new_w_r_u) = if tok_fused {
            let (nl,nr) = resolve_fused_seam(&w_l_u, &w_r_u, &p_l, &p_r, &i_l, &i_r);
            let mut nl2 = nl; let mut nr2 = nr;
            let w_r_b = strip_vedic_accents(&nr2);
            let _nr_start: String = w_r_b.chars().take(2).collect();
            let vpr_start: String = normalize_devanagari_for_alignment(&vp_w_r).chars().take(2).collect();
            let need_retry = w_r_b.starts_with("र्") || w_r_b.starts_with("ञ्") || w_r_b.starts_with("न्त्") || w_r_b.starts_with("न्न")
                || (!vp_w_r.is_empty() && normalize_devanagari_for_alignment(&w_r_b).chars().take(2).collect::<String>() != vpr_start && !normalize_devanagari_for_alignment(&w_r_b).starts_with("छ"))
                || (nl2 == w_l_u && !vp_w_l.is_empty() && {
                    let wlun: Vec<char> = normalize_devanagari_for_alignment(&w_l_u).chars().collect();
                    let vpln: Vec<char> = normalize_devanagari_for_alignment(&vp_w_l).chars().collect();
                    let a: String = wlun[wlun.len().saturating_sub(2)..].iter().collect();
                    let b: String = vpln[vpln.len().saturating_sub(2)..].iter().collect();
                    a != b
                });
            if need_retry && (!vp_w_l.is_empty() || !vp_w_r.is_empty()) {
                let alt_pl = if vp_w_l.is_empty() { p_l.clone() } else { vp_w_l.clone() };
                let alt_pr = if vp_w_r.is_empty() { p_r.clone() } else { vp_w_r.clone() };
                let (alt_l, alt_r) = resolve_fused_seam(&w_l_u, &w_r_u, &alt_pl, &alt_pr, &i_l, &i_r);
                if alt_r != nr2 || nr2 == w_r_u { nr2 = alt_r; }
                if alt_l != nl2 || nl2 == w_l_u { nl2 = alt_l; }
            }
            (nl2, nr2)
        } else {
            let pl_use = if p_l.is_empty() { vp_w_l.clone() } else { p_l.clone() };
            let pr_use = if p_r.is_empty() { vp_w_r.clone() } else { p_r.clone() };
            resolve_space_seam_edges(&w_l_u, &w_r_u, &pl_use, &pr_use, &i_l, &i_r, false)
        };

        if new_w_l_u != w_l_u {
            let mut ctx: Vec<String> = pref_l.trim().split_whitespace().map(|s| s.to_string()).collect();
            // take last word of pref_l as context (Python: pref_l.strip().split()[-1:] + [new_w_l_u])
            let last = ctx.last().cloned();
            let words_us = if let Some(lw) = last { vec![lw, new_w_l_u.clone()] } else { vec![new_w_l_u.clone()] };
            let take_idx = if words_us.len()==2 { -1i32 } else { 0i32 };
            let new_w_l_d = us_to_dependent_word(&words_us, take_idx);
            out_us[k] = format!("{}{}{}", pref_l, new_w_l_u, punc_l);
            out_dep[k] = format!("{}{}{}", pref_ld, new_w_l_d, punc_ld);
        }
        if new_w_r_u != w_r_u {
            let suf_first: Vec<String> = suf_r.trim().split_whitespace().take(1).map(|s| s.to_string()).collect();
            let mut words_us = vec![new_w_r_u.clone()];
            words_us.extend(suf_first);
            let new_w_r_d = us_to_dependent_word(&words_us, 0);
            out_us[k+1] = format!("{}{}", new_w_r_u, suf_r);
            out_dep[k+1] = format!("{}{}", new_w_r_d, suf_rd);
        }
    }
    Ok(out_dep)
}

pub fn partition_padapatha_dp(pada_inner: &str, clauses: &[String]) -> (Option<Vec<String>>, Vec<String>) {
    let raw_groups = parse_pada_groups(pada_inner);
    if raw_groups.is_empty() { return (None, vec!["pada-empty".to_string()]); }
    let mut groups: Vec<String> = Vec::new();
    for g in &raw_groups {
        let gtrim = g.trim();
        if !g.contains("इति") && !g.contains('ऽ') && gtrim.contains(' ') && !re_digrun().is_match(g) {
            let parts_g: Vec<String> = gtrim.split_whitespace().map(|s| s.to_string()).collect();
            if parts_g.len() >= 2 && !parts_g[..parts_g.len()-1].iter().any(|p| re_digrun().is_match(p)) {
                groups.extend(parts_g);
                continue;
            }
        }
        groups.push(g.clone());
    }
    fn degloss(g: &str) -> String {
        let mut units: Vec<String> = Vec::new();
        let mut cur = String::new();
        for ch in g.chars() { cur.push(ch); if ch=='।' { let t=cur.trim().to_string(); if !t.is_empty(){units.push(t);} cur.clear(); } }
        let t=cur.trim().to_string(); if !t.is_empty(){units.push(t);}
        if units.len() <= 1 { return g.to_string(); }
        let kept: Vec<String> = units.into_iter().filter(|u| !is_pada_gloss_quote(u)).collect();
        if kept.is_empty() { g.to_string() } else { kept.join(" ") }
    }
    let g_deglossed: Vec<String> = groups.iter().map(|g| degloss(g)).collect();
    let gn: Vec<String> = g_deglossed.iter().map(|gd| _collapse_runs(&normalize_devanagari_for_alignment(gd))).collect();
    let mut g0_fz: Vec<String> = Vec::new();
    let mut g_l_fz: Vec<String> = Vec::new();
    let mut g_dig: Vec<bool> = Vec::new();
    for (g,gd) in groups.iter().zip(g_deglossed.iter()) {
        g_dig.push(re_digrun().is_match(g));
        let t0: Vec<&str> = gd.split_whitespace().collect();
        g0_fz.push(if t0.is_empty() { String::new() } else { _coarse_phonetic_fold(&normalize_devanagari_for_alignment(t0[0])) });
        let t_l: Vec<&str> = t0.iter().copied().filter(|t| !re_digrun().is_match(t)).collect();
        g_l_fz.push(if t_l.is_empty() { String::new() } else {
            let n = normalize_devanagari_for_alignment(t_l.last().unwrap());
            let nc: Vec<char> = n.chars().collect();
            let tail: String = nc[nc.len().saturating_sub(4)..].iter().collect();
            _coarse_phonetic_fold(&tail)
        });
    }
    let vn: Vec<String> = clauses.iter().map(|v| _collapse_runs(&normalize_devanagari_for_alignment(v))).collect();
    let mut v0_fz: Vec<String> = Vec::new();
    let mut v_l_fz: Vec<String> = Vec::new();
    for v in clauses {
        let mut vw: Vec<String> = v.split_whitespace().map(|w| Regex::new(r"[।॥०-९0-9]+").unwrap().replace_all(w, "").to_string()).collect();
        vw.retain(|w| !w.is_empty());
        v0_fz.push(if vw.is_empty() { String::new() } else { _coarse_phonetic_fold(&normalize_devanagari_for_alignment(&vw[0])) });
        v_l_fz.push(if vw.is_empty() { String::new() } else {
            let n = normalize_devanagari_for_alignment(vw.last().unwrap());
            let nc: Vec<char> = n.chars().collect();
            let tail: String = nc[nc.len().saturating_sub(4)..].iter().collect();
            _coarse_phonetic_fold(&tail)
        });
    }
    let n = clauses.len(); let m = groups.len();
    let neg = -1e9f64;
    // prefix sums of lengths
    let mut psum: Vec<usize> = vec![0];
    for g in &gn { psum.push(psum.last().copied().unwrap() + g.chars().count()); }

    let score = |i: usize, a: usize, b: usize| -> f64 {
        if a >= b { return 0.0; }
        if vn[i].is_empty() {
            return if (a..b).all(|k| g_dig[k]) { 1e-6 } else { -1e8 };
        }
        let vw0 = &v0_fz[i]; let g0 = &g0_fz[a];
        if !vw0.is_empty() && !g0.is_empty() {
            let vw0_pref: String = vw0.chars().take(g0.chars().count()+3.max(5)).collect();
            if !vw0.contains(g0) && !g0.contains(vw0) && seq_ratio(&vw0_pref, g0) < 0.35 && seq_ratio(vw0, g0) < 0.35 {
                return -1e8;
            }
        }
        let rt: String = gn[a..b].concat();
        if rt.is_empty() { return -1e8; }
        let r = seq_ratio(&vn[i], &rt);
        let m_score = r * ((vn[i].chars().count() + rt.chars().count()) as f64) / 2.0;
        let min_ok = 1.5f64.min(1.0f64.max(0.25 * vn[i].chars().count() as f64));
        if m_score < min_ok { return -1e8; }
        let mut bonus = 0.0f64;
        let vw_l = &v_l_fz[i]; let g_l = &g_l_fz[b-1];
        if !vw_l.is_empty() && !g_l.is_empty() {
            if vw_l.contains(g_l) || g_l.contains(vw_l) || seq_ratio(vw_l, g_l) >= 0.6 { bonus += 1.5; } else { bonus -= 0.8; }
        }
        let excess_pen = 0.12 * (rt.chars().count() as i32 - vn[i].chars().count() as i32).max(0) as f64 + 0.02 * ((rt.chars().count() as i32 - vn[i].chars().count() as i32).abs() as f64);
        m_score + bonus - excess_pen
    };

    let mut dp = vec![vec![neg; m+1]; n+1];
    let mut bt: Vec<Vec<Option<usize>>> = vec![vec![None; m+1]; n+1];
    dp[0][0] = 0.0;
    let mut valid_ks: Vec<usize> = vec![0];
    for i in 1..=n {
        let max_span = (1.8 * vn[i-1].chars().count() as f64 + 100.0) as usize;
        let mut next_valid: Vec<usize> = Vec::new();
        for j in 0..=m {
            let mut best = neg; let mut bk: Option<usize> = None;
            for &k in &valid_ks {
                if k > j { break; }
                if psum[j] - psum[k] > max_span { continue; }
                let cand_s = dp[i-1][k] + score(i-1,k,j);
                if cand_s > best { best = cand_s; bk = Some(k); }
            }
            dp[i][j] = best; bt[i][j] = bk;
            if best > neg/2.0 { next_valid.push(j); }
        }
        valid_ks = next_valid;
    }
    if dp[n][m] <= neg/2.0 { return (None, vec!["pada-dp-fail".to_string()]); }
    let mut bounds: Vec<usize> = Vec::new();
    let mut j = m;
    for i in (1..=n).rev() {
        let k = bt[i][j].unwrap_or(0);
        bounds.push(j);
        j = k;
    }
    bounds.reverse();
    let mut out: Vec<String> = Vec::new();
    let mut prev = 0usize;
    for bnd in bounds {
        let seg = groups[prev..bnd].join(" ").trim().to_string();
        out.push(seg);
        prev = bnd;
    }
    (Some(out), vec![])
}
pub fn trace_align_chars(text: &str) -> (String, Vec<usize>, Vec<usize>) {
    let mut chars_out: Vec<char> = Vec::new();
    let mut starts: Vec<usize> = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let ch_s = ch.to_string();
        let folded = normalize_devanagari_for_alignment(&ch_s);
        for nc in folded.chars() {
            chars_out.push(nc);
            starts.push(i);
            ends.push(i + 1);
        }
    }
    (chars_out.into_iter().collect(), starts, ends)
}

#[cfg(test)]
mod tests_banded {
    use super::*;
    #[test]
    fn test_banded_align_basic() {
        let res = banded_monotonic_align("abc", "abc", 8);
        assert!(res.is_some());
        let v = res.unwrap();
        assert_eq!(v.len(), 4); // nb+1
    }
}
