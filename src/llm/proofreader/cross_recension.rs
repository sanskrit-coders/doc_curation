//! Port of pure parts of `doc_curation.llm.proofreader.cross_recension`.
//! Rendering that depends on Python hyphenator stays in Python glue.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;

use md_curation::content_processor::details::common as md_details;
use md_curation::content_processor::section_helper;

use super::interleave_helper::{join_prose_segments, parse_markdown_clusters, split_quote_safe_segments};
use super::interleave_aligner;

fn re_f(p: &str) -> FRegex { FRegex::new(p).unwrap() }
fn re_r(p: &str) -> Regex { Regex::new(p).unwrap() }

fn trailing_ord_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"^(?:प्रथमा|द्वितीया|तृतीया|चतुर्थी|पञ्चमी|षष्ठी|सप्तमी|अष्टमी|नवमी|दशमी|एकादशी|द्वादशी|त्रयोदशी|चतुर्दशी|[अ-ह]+दशी|[अ-ह]+विंशी|[अ-ह]+त्रिंशी|[अ-ह]+चत्वारिंशी|[अ-ह]+पञ्चाशी|[अ-ह]+षष्टी|[अ-ह]+सप्तती|[अ-ह]+शीती|[अ-ह]+नवती|शती)(?:\s*[।॥|\-]+)*$")) }
fn kat_sutra_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"\(\s*का(?:त्या)?[०.]\s*[0-9०-९]|तत्र\s+कात्यायनः|कात्यायनः\s*['‘]")) }
fn not_viniyoga_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"विनियोगो\s+नास्ति|इति\s+श्रुतेः|\(\s*(?:पा|उ|निघ|निरु)[०.]")) }
fn ritual_verb_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"(?:विनियोगः|विनियुज्यते|छिनत्ति|स्थाल्यादानम्|अधिश्रयति|बध्नाति|आस्तृणाति|निदधाति|उत्सृजति|दोग्धि|उन्नयति|अवदधाति|आरोहणम्|अवरोहति|प्रोक्षति|प्रोक्षणम्|आह्वयति|परिगृह्णाति|वीक्षते|स्पृशति|ह्वयति|अभिजुहोति|अभ्यादधाति|उपदधाति|जुहोति|जुहुयात्|जपति|जपेत्|आदत्ते|उपतिष्ठते|गृह्णाति|अभिमन्त्रयते)")) }
fn tika_start_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"(?:^मन्त्रार्थः|अथ\s+मन्त्रार्थः|अथ\s+व्याकरण|(?<![अ-ह])हे\s+[अ-ह]+|देवताका|देवत्यम्|गायत्री|त्रिष्टुप्|जगती|अनुष्टुप्|पङ्क्तिः|बृहती|उष्णिक्)\b")) }
fn avatarika_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"(?:उपोद्घातम्|प्रणम्य|नमस्कृत्य|निरूपितम्|निरूप्यते|वितन्यते|कण्डिकायां|अध्याये|अभिधेयसंबन्ध|कर्मकाण्डं|ज्ञानकाण्डम्|इदानीं\s+ते\s+मन्त्रा\s+व्याख्यायन्ते)")) }
fn strip_trail_num_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"(?:॥\s*[०-९0-9()]+\s*॥?|\([०-९0-9]+\)|[०-९0-9]+)+\s*$")) }
fn quote_span_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"['‘]([^'\n‘’]{3,200})['’]")) }

pub fn norm_surface_with_map(raw: &str) -> (String, Vec<usize>) {
    let mut out_chars: Vec<char> = Vec::new();
    let mut pos_map: Vec<usize> = Vec::new();
    let skip_ch = |ch: char| ch.is_whitespace() || matches!(ch,'।'|'॥'|','|'.'|'('|')'|'-'|'–'|'—'|'\''|'"'|'“'|'”'|'‘'|'’'|'0'..='9'|'०'..='९');
    let is_svara = |ch: char| matches!(ch,'\u{0951}'|'\u{0952}'|'\u{0953}'|'\u{0954}'|'\u{1cd0}'..='\u{1cff}'|'\u{200c}'|'\u{200d}'|'᳓'|'᳙');
    let nasals = ['ङ','ञ','ण','न','म'];
    let chars: Vec<char> = raw.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        if is_svara(ch) || skip_ch(ch) { continue; }
        if ch == 'ऽ' {
            let prev_raw = if idx>0 { chars[idx-1] } else { ' ' };
            if prev_raw==' '||prev_raw=='\t'||prev_raw=='\n'||prev_raw=='।'||prev_raw=='॥'||prev_raw=='ो'||prev_raw=='े'||prev_raw=='ऽ' || idx==0 {
                out_chars.push('अ'); pos_map.push(idx);
            }
            continue;
        }
        if ch == '्' && idx>0 && nasals.contains(&chars[idx-1]) && !out_chars.is_empty() {
            let last = out_chars.len()-1; out_chars[last] = 'ं';
            continue;
        }
        let mut out_ch = ch;
        if ch == 'ँ' { out_ch = 'ं'; }
        else if ch == 'ळ' { out_ch = 'ल'; }
        else if ch == 'ᳵ' || ch == 'ᳶ' { out_ch = 'ः'; }
        out_chars.push(out_ch);
        pos_map.push(idx);
    }
    (out_chars.into_iter().collect(), pos_map)
}

pub fn clean_m_norm(text: &str) -> String {
    let stripped = strip_trail_num_re().replace(text, "").to_string();
    norm_surface_with_map(&stripped).0
}

pub fn clean_mahidhara_raw(body: &str) -> String {
    let txt = re_f(r"(?m)^\s*म[०॰]\.?\s*").replace_all(body.trim(), "").to_string();
    let mut lines: Vec<String> = txt.lines().map(|s| s.to_string()).collect();
    while lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) { lines.pop(); }
    if lines.last().map(|l| trailing_ord_re().is_match(l.trim()).unwrap_or(false)).unwrap_or(false) { lines.pop(); }
    while lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) { lines.pop(); }
    lines.join("\n").trim().to_string()
}

pub fn parse_madhyandina_mahidhara_file(md_text: &str) -> Vec<(String,String,String,String)> {
    // returns (heading, mula_raw, mula_norm, mahidhara)
    let mut entries = Vec::new();
    let (_pre, sections) = section_helper::split_preamble_and_raw_sections(md_text, 2, None, None, true, false, false, false).unwrap_or((String::new(), Vec::new()));
    for sec in sections {
        let hdr = sec.title.clone();
        let blocks = md_details::parse_details(&sec.body(), None, false, false, false, false).unwrap_or_default();
        let m_mu = blocks.iter().find(|b| { let t = re_f(r"</?h3>").replace_all(&b.title, "").trim().to_string(); t.starts_with("मूलम्") });
        let m_mh = blocks.iter().find(|b| b.title == "महीधरः");
        if let (Some(m_mu), Some(m_mh)) = (m_mu, m_mh) {
            let mula_raw = m_mu.body.clone();
            let mah_clean = clean_mahidhara_raw(&m_mh.body_raw);
            let mula_norm = clean_m_norm(&mula_raw);
            entries.push((hdr, mula_raw, mula_norm, mah_clean));
        }
    }
    entries
}

pub fn merge_orphan_ref_segments(segs: &[String]) -> Vec<String> {
    let mut merged: Vec<String> = Vec::new();
    for s in segs {
        let ss = s.trim();
        if ss.is_empty() { continue; }
        let should_merge = if let Some(last) = merged.last() {
            re_f(r"^(?:\([^)]*\)|इति\s*[।॥]*|इत्यर्थः\s*[।॥]*|[0-9०-९।॥\s]+)$").is_match(ss).unwrap_or(false)
            || (last.matches('\'').count() % 2 == 1 && ss.contains('\'') && ss.chars().count() < 180)
        } else { false };
        if should_merge {
            let last = merged.last_mut().unwrap();
            last.push(' '); last.push_str(ss);
        } else {
            merged.push(ss.to_string());
        }
    }
    merged
}

pub fn classify_mahidhara_seg(seg: &str, seen_tika: bool, seen_vin: bool, prev_role: Option<&str>) -> String {
    let raw = seg.trim();
    if not_viniyoga_re().is_match(raw).unwrap_or(false) && !kat_sutra_re().is_match(raw).unwrap_or(false) {
        return if !seen_tika && !seen_vin && avatarika_re().is_match(raw).unwrap_or(false) { "avatarika".to_string() } else { "tika".to_string() };
    }
    if kat_sutra_re().is_match(raw).unwrap_or(false) { return "viniyoga".to_string(); }
    if !seen_tika && !seen_vin && avatarika_re().is_match(raw).unwrap_or(false) && !tika_start_re().is_match(raw).unwrap_or(false) { return "avatarika".to_string(); }
    if ritual_verb_re().is_match(raw).unwrap_or(false) && !tika_start_re().is_match(raw).unwrap_or(false) { return "viniyoga".to_string(); }
    if prev_role == Some("viniyoga") && re_f(r"^(?:अस्यार्थः|तदर्थ|तथा\s*हि|एवं|पूर्वसूत्रा)").is_match(raw).unwrap_or(false) && !tika_start_re().is_match(raw).unwrap_or(false) { return "viniyoga".to_string(); }
    if prev_role == Some("viniyoga") && (raw.contains("इति सूत्रार्थः") || raw.contains("सूत्रार्थः")) && !tika_start_re().is_match(raw).unwrap_or(false) { return "viniyoga".to_string(); }
    "tika".to_string()
}

#[derive(Clone, Debug)]
pub struct MahSeg { pub role: String, pub text: String }

pub fn segment_mahidhara_commentary(mahidhara_text: &str) -> Vec<MahSeg> {
    let raw_segs = merge_orphan_ref_segments(&split_quote_safe_segments(mahidhara_text));
    let mut out: Vec<MahSeg> = Vec::new();
    let mut seen_tika = false;
    let mut seen_vin = false;
    let mut prev_role: Option<String> = None;
    for seg in raw_segs {
        let role = classify_mahidhara_seg(&seg, seen_tika, seen_vin, prev_role.as_deref());
        if role == "viniyoga" { seen_vin = true; } else if role == "tika" { seen_tika = true; }
        prev_role = Some(role.clone());
        out.push(MahSeg { role, text: seg });
    }
    out
}

fn iti_re_local() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"([िइेी])त(ि|्य)")) }

fn extract_quote_pratikas(seg_text: &str) -> Vec<String> {
    let mut cands: Vec<String> = Vec::new();
    for cap in quote_span_re().captures_iter(seg_text) {
        let Ok(cap) = cap else { continue; };
        let inner = cap.get(1).unwrap().as_str().trim();
        // 1. ... इति inside quote - use simple heuristic: take up to 3 words before इति
        for iti_m in iti_re_local().captures_iter(inner) {
            if let Ok(iti_m) = iti_m {
                let before = &inner[..iti_m.get(0).unwrap().start()];
                let cleaned = interleave_aligner::clean_sanskrit_surface(before);
                let words: Vec<String> = re_f(r"[ऀ-ॿ]+").find_iter(&cleaned).filter_map(|m| m.ok().map(|x| x.as_str().to_string())).filter(|w| re_f(r"[अ-ह]").is_match(w).unwrap_or(false)).collect();
                if let Some(lastw) = words.last() {
                    let nc = clean_m_norm(lastw);
                    if nc.chars().count() >= 2 && !cands.contains(&nc) { cands.push(nc); }
                }
                let tail: Vec<String> = words.iter().rev().take(3).cloned().collect::<Vec<_>>().into_iter().rev().collect();
                let nc = clean_m_norm(&tail.join(" "));
                if nc.chars().count() >= 4 && !cands.contains(&nc) { cands.push(nc); }
            }
        }
        // 2. fallback words
        let cleaned = interleave_aligner::clean_sanskrit_surface(inner);
        let words: Vec<String> = re_f(r"[ऀ-ॿ]+").find_iter(&cleaned).filter_map(|m| m.ok().map(|x| x.as_str().to_string())).filter(|w| re_f(r"[अ-ह]").is_match(w).unwrap_or(false)).collect();
        if !words.is_empty() {
            let start_w = if words.len() >= 2 && ritual_verb_re().is_match(&words[0]).unwrap_or(false) { 1 } else { 0 };
            let spans: Vec<Vec<String>> = vec![words.iter().skip(start_w).take(3).cloned().collect(), words.iter().rev().take(2).cloned().collect::<Vec<_>>().into_iter().rev().collect()];
            for span in spans {
                let nc = clean_m_norm(&span.join(""));
                if nc.chars().count() >= 4 && !cands.contains(&nc) { cands.push(nc); }
            }
        }
    }
    cands
}

pub fn word_boundary_norm_starts(raw: &str, pos_map: &[usize]) -> std::collections::BTreeMap<usize, usize> {
    let mut starts = std::collections::BTreeMap::new();
    let chars: Vec<char> = raw.chars().collect();
    for (ni, &r_idx) in pos_map.iter().enumerate() {
        if r_idx == 0 { starts.insert(ni, 0); continue; }
        let prev = chars.get(r_idx-1).copied().unwrap_or(' ');
        if prev.is_whitespace() || prev=='।' || prev=='॥' { starts.insert(ni, r_idx); }
    }
    starts
}

pub fn find_viniyoga_split_offsets(mula_text: &str, segmented_mah: &[MahSeg]) -> Vec<(usize, usize)> {
    let (m_norm, pos_map) = norm_surface_with_map(mula_text);
    if m_norm.is_empty() { return Vec::new(); }
    let boundary_map = word_boundary_norm_starts(mula_text, &pos_map);
    let mut anchors: Vec<(usize, usize)> = Vec::new();
    let mut last_norm_pos: isize = -1;
    for (idx, item) in segmented_mah.iter().enumerate() {
        if item.role != "viniyoga" { continue; }
        if idx>0 && segmented_mah[idx-1].role=="viniyoga" && !kat_sutra_re().is_match(&item.text).unwrap_or(false) { continue; }
        let pratikas = extract_quote_pratikas(&item.text);
        let mut best_norm_off: Option<usize> = None;
        'outer: for pr in &pratikas {
            let take_n = pr.chars().count().min(10);
            let probe: String = pr.chars().take(take_n).collect();
            for (&n_off, &raw_off) in boundary_map.iter() {
                if (n_off as isize) <= last_norm_pos { continue; }
                if m_norm[n_off..].starts_with(&probe) { best_norm_off = Some(n_off); anchors.push((idx, raw_off)); break 'outer; }
            }
            if best_norm_off.is_some() { break; }
        }
        if let Some(n_off) = best_norm_off { last_norm_pos = n_off as isize + 3; }
    }
    anchors
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_clean_mahidhara_raw() {
        let out = clean_mahidhara_raw("म० हे देव।\nप्रथमा॥");
        assert!(out.contains("हे देव"));
        assert!(!out.contains("प्रथमा"));
    }
}
