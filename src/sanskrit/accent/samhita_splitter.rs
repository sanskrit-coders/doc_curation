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
