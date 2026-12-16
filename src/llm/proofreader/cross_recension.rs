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
        let m_norm_chars: Vec<char> = m_norm.chars().collect();
        'outer: for pr in &pratikas {
            let pr_chars: Vec<char> = pr.chars().take(10).collect();
            let take_n = pr_chars.len();
            for (&n_off, &raw_off) in boundary_map.iter() {
                if (n_off as isize) <= last_norm_pos { continue; }
                if n_off + take_n <= m_norm_chars.len() && m_norm_chars[n_off..n_off + take_n] == pr_chars[..] {
                    best_norm_off = Some(n_off);
                    anchors.push((idx, raw_off));
                    break 'outer;
                }
            }
            if best_norm_off.is_some() { break; }
        }
        if let Some(n_off) = best_norm_off { last_norm_pos = n_off as isize + 3; }
    }
    anchors
}

#[derive(Clone, Debug)]
pub struct CandEntry {
    pub mula_norm: String,
    pub mahidhara: String,
}

pub fn canonical_split_chunks(mula_text: &str, raw_offsets: &[usize]) -> Vec<String> {
    let chars: Vec<char> = mula_text.chars().collect();
    let n_len = chars.len();
    let mut sorted_offs: Vec<usize> = raw_offsets.to_vec();
    sorted_offs.sort_unstable();
    sorted_offs.dedup();

    let mut clean_offs: Vec<usize> = vec![0];
    let non_deva_re = re_f(r"[^अ-ह]");
    for off in sorted_offs {
        let prev = *clean_offs.last().unwrap();
        if off <= prev || off >= n_len { continue; }
        let left: String = chars[prev..off].iter().collect::<String>().trim().to_string();
        let right: String = chars[off..].iter().collect::<String>().trim().to_string();
        let left_s = sanscript::accent::strip_accents(&left);
        let left_lets = non_deva_re.replace_all(&left_s, "");
        let right_stripped = strip_trail_num_re().replace(&right, "").to_string();
        let right_s = sanscript::accent::strip_accents(&right_stripped);
        let right_lets = non_deva_re.replace_all(&right_s, "");
        if left_lets.chars().count() >= 6 && right_lets.chars().count() >= 6 {
            clean_offs.push(off);
        }
    }
    if clean_offs.len() <= 1 {
        return vec![mula_text.to_string()];
    }
    let mut parts: Vec<String> = Vec::with_capacity(clean_offs.len());
    for k in 0..clean_offs.len() - 1 {
        parts.push(chars[clean_offs[k]..clean_offs[k + 1]].iter().collect::<String>().trim().to_string());
    }
    parts.push(chars[*clean_offs.last().unwrap()..].iter().collect::<String>().trim().to_string());

    let orig_nw: String = mula_text.chars().filter(|c| !c.is_whitespace()).collect();
    let joined_nw: String = parts.iter().flat_map(|p| p.chars()).filter(|c| !c.is_whitespace()).collect();
    if orig_nw == joined_nw {
        parts
    } else {
        vec![mula_text.to_string()]
    }
}

pub fn select_candidate_madhyandina_chapters(
    kanva_mulas: &[String],
    madhyandina_norms_by_chapter: &[(i64, Vec<String>)],
    fallback_num: i64,
) -> Vec<i64> {
    let k_full = clean_m_norm(&kanva_mulas.join(""));
    let mut hits: Vec<(usize, i64)> = Vec::new();
    let mut has_fallback = false;
    for (mn, norms) in madhyandina_norms_by_chapter {
        if *mn == fallback_num { has_fallback = true; }
        let mut h = 0usize;
        for mnorm in norms {
            let char_n = mnorm.chars().count();
            if char_n >= 15 {
                let prefix: String = mnorm.chars().take(15).collect();
                if k_full.contains(&prefix) { h += 1; }
            }
        }
        if h > 0 { hits.push((h, *mn)); }
    }
    if hits.is_empty() {
        return if has_fallback { vec![fallback_num] } else { Vec::new() };
    }
    let top_h = hits.iter().map(|&(h, _)| h).max().unwrap_or(0);
    let thresh = std::cmp::max(5, top_h / 4);
    let mut chosen: Vec<i64> = hits.iter().filter(|&&(h, _)| h >= thresh).map(|&(_, mn)| mn).collect();
    chosen.sort_unstable();
    if chosen.is_empty() {
        if let Some(&(_, mn)) = hits.iter().max() {
            chosen.push(mn);
        }
    }
    chosen
}

fn longest_common_block(a: &[char], a_lo: usize, a_hi: usize, b: &[char], b_lo: usize, b_hi: usize) -> (usize, usize, usize) {
    let mut best_i = a_lo;
    let mut best_j = b_lo;
    let mut best_size = 0usize;
    let len_b = b_hi - b_lo;
    let mut prev = vec![0usize; len_b + 1];
    let mut curr = vec![0usize; len_b + 1];
    for i in a_lo..a_hi {
        curr.fill(0);
        for (jb, j) in (b_lo..b_hi).enumerate() {
            if a[i] == b[j] {
                let k = prev[jb] + 1;
                curr[jb + 1] = k;
                if k > best_size {
                    best_size = k;
                    best_i = i + 1 - k;
                    best_j = j + 1 - k;
                }
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    (best_i, best_j, best_size)
}

fn collect_matching_blocks(a: &[char], b: &[char]) -> Vec<(usize, usize, usize)> {
    let mut queue: Vec<(usize, usize, usize, usize)> = vec![(0, a.len(), 0, b.len())];
    let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest_common_block(a, alo, ahi, b, blo, bhi);
        if k > 0 {
            blocks.push((i, j, k));
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    blocks.sort_unstable();
    blocks
}

fn seq_ratio(a: &[char], b: &[char]) -> f64 {
    let total = a.len() + b.len();
    if total == 0 { return 1.0; }
    let matches: usize = collect_matching_blocks(a, b).iter().map(|&(_, _, k)| k).sum();
    (2.0 * matches as f64) / (total as f64)
}

pub fn best_aligned_similarity(k_norm: &str, m_norm: &str) -> f64 {
    if k_norm.is_empty() || m_norm.is_empty() { return 0.0; }
    if m_norm.contains(k_norm) { return 1.0; }
    let a: Vec<char> = k_norm.chars().collect();
    let b: Vec<char> = m_norm.chars().collect();
    let blocks = collect_matching_blocks(&a, &b);
    if blocks.is_empty() { return 0.0; }
    let matches: usize = blocks.iter().map(|&(_, _, k)| k).sum();
    let total = a.len() + b.len();
    let full_ratio = (2.0 * matches as f64) / (total as f64);
    let b_start = blocks.first().unwrap().1;
    let last = blocks.last().unwrap();
    let b_end = last.1 + last.2;
    let span_len = b_end - b_start;
    if (span_len as f64) < (a.len() as f64) * 0.65 {
        return full_ratio;
    }
    seq_ratio(&a, &b[b_start..b_end])
}

pub fn find_best_cand_index(k_norm: &str, cand_entries: &[CandEntry], cursor: usize, min_similarity: f64) -> (isize, f64) {
    if k_norm.is_empty() || cand_entries.is_empty() { return (-1, 0.0); }
    let lo = cursor.saturating_sub(2);
    let hi = (cursor + 8).min(cand_entries.len());
    let mut best_i: isize = -1;
    let mut best_s: f64 = 0.0;
    for idx in lo..hi {
        let sc = best_aligned_similarity(k_norm, &cand_entries[idx].mula_norm);
        if sc > best_s { best_s = sc; best_i = idx as isize; }
    }
    if best_s >= min_similarity {
        return (best_i, best_s);
    }
    for (idx, e) in cand_entries.iter().enumerate() {
        let sc = best_aligned_similarity(k_norm, &e.mula_norm);
        if sc > best_s { best_s = sc; best_i = idx as isize; }
    }
    (best_i, best_s)
}

pub fn detect_split_offsets_for_block(
    mula_txt: &str,
    cand_entries: &[CandEntry],
    anchor_idx: isize,
    min_similarity: f64,
) -> Vec<usize> {
    let stripped = strip_trail_num_re().replace(mula_txt, "").to_string();
    let (k_norm, pos_map) = norm_surface_with_map(&stripped);
    let k_chars: Vec<char> = k_norm.chars().collect();
    if k_chars.len() < 16 || anchor_idx < 0 || (anchor_idx as usize) >= cand_entries.len() {
        return Vec::new();
    }
    let aidx = anchor_idx as usize;
    let boundary_map = word_boundary_norm_starts(mula_txt, &pos_map);
    let m_cur = &cand_entries[aidx];
    let cur_sim = best_aligned_similarity(&k_norm, &m_cur.mula_norm);
    if cur_sim < min_similarity && aidx + 1 < cand_entries.len() {
        let m_nxt = &cand_entries[aidx + 1];
        let mut best_off: Option<usize> = None;
        let mut best_score: f64 = 0.0;
        for (&n_off, &raw_off) in &boundary_map {
            if n_off < 6 || k_chars.len().saturating_sub(n_off) < 6 { continue; }
            let left: String = k_chars[..n_off].iter().collect();
            let right: String = k_chars[n_off..].iter().collect();
            let s1 = best_aligned_similarity(&left, &m_cur.mula_norm);
            let s2 = best_aligned_similarity(&right, &m_nxt.mula_norm);
            if s1 >= min_similarity && s2 >= min_similarity && (s1 + s2) > best_score {
                best_score = s1 + s2;
                best_off = Some(raw_off);
            }
        }
        if let Some(off) = best_off {
            return vec![off];
        }
    }
    if cur_sim >= min_similarity {
        let segs = segment_mahidhara_commentary(&m_cur.mahidhara);
        let anchors = find_viniyoga_split_offsets(mula_txt, &segs);
        let distinct_offs: Vec<usize> = anchors.into_iter().map(|(_, o)| o).filter(|&o| o > 0).collect();
        if !distinct_offs.is_empty() {
            return distinct_offs;
        }
    }
    Vec::new()
}

pub fn align_refined_blocks(refined_mulas: &[String], cand_entries: &[CandEntry], min_similarity: f64) -> Vec<Option<usize>> {
    let mut matches: Vec<Option<usize>> = Vec::with_capacity(refined_mulas.len());
    let mut m_cursor = 0usize;
    for mu in refined_mulas {
        let kn = clean_m_norm(&strip_trail_num_re().replace(mu, ""));
        let kn_len = kn.chars().count();
        if kn_len < 8 {
            matches.push(None);
            continue;
        }
        let (best_i, best_s) = if kn_len < 12 {
            let end = cand_entries.len().min(m_cursor + 3);
            let mut bi: isize = -1;
            let mut bs: f64 = 0.0;
            for i in m_cursor..end {
                let sc = best_aligned_similarity(&kn, &cand_entries[i].mula_norm);
                if sc > bs { bs = sc; bi = i as isize; }
            }
            (bi, bs)
        } else {
            find_best_cand_index(&kn, cand_entries, m_cursor, min_similarity)
        };
        if best_i >= 0 && best_s >= min_similarity {
            let ui = best_i as usize;
            matches.push(Some(ui));
            m_cursor = ui;
        } else {
            matches.push(None);
        }
    }
    matches
}

pub fn format_cluster(
    pre: &str,
    avatarika: &[String],
    viniyoga: &[String],
    vp: &str,
    mula: &str,
    tika: &[String],
    post: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !pre.trim().is_empty() {
        parts.push(pre.trim().to_string());
    }
    if !avatarika.is_empty() {
        parts.push(format!(
            "<details><summary>महीधरः - अवतारिका</summary>\n\n{}\n</details>",
            join_prose_segments(avatarika)
        ));
    }
    if !viniyoga.is_empty() {
        parts.push(format!(
            "<details><summary>महीधरः - विनियोगः</summary>\n\n{}\n</details>",
            join_prose_segments(viniyoga)
        ));
    }
    parts.push(format!(
        "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{}\n</details>",
        vp.trim()
    ));
    parts.push(format!(
        "<details><summary>मूलम्</summary>\n\n{}\n</details>",
        mula.trim()
    ));
    if !post.trim().is_empty() {
        parts.push(post.trim().to_string());
    }
    if !tika.is_empty() {
        parts.push(format!(
            "<details><summary>महीधरः - टीका</summary>\n\n{}\n</details>",
            join_prose_segments(tika)
        ));
    }
    parts.join("\n\n")
}

pub fn apply_mahidhara_to_kanva_markdown(
    kanva_md: &str,
    cand_entries: &[CandEntry],
    min_similarity: f64,
    clause_newlines: bool,
) -> serde_json::Value {
    let (preamble, clusters, postamble, mula_bodies) = parse_markdown_clusters(kanva_md);
    if clusters.is_empty() || cand_entries.is_empty() {
        return serde_json::json!({"markdown": kanva_md, "splits_added": 0, "matched_clusters": 0});
    }

    let strip_num_re = Regex::new(r"(?:॥\s*[०-९0-9()]+\s*॥?|\([०-९0-9]+\)|[०-९0-9]+)+\s*$").unwrap();
    let mut refined: Vec<(String, String, String, String)> = Vec::new(); // (pre, vp, mula, post)
    let mut splits_added = 0usize;
    let mut m_cursor = 0usize;

    let render_pair = |mula_part: &str| -> (String, String) {
        let anno_re = Regex::new(r"(?s)\+\+\+\(.*?\)\+\+\+").unwrap();
        let mula_clean = Regex::new(r"[ \t]{2,}")
            .unwrap()
            .replace_all(&anno_re.replace_all(mula_part, ""), " ")
            .trim()
            .to_string();
        let mut vp_txt = mula_part.trim().to_string();
        if vp_txt.contains(['\u{0951}', '\u{0952}']) {
            let us_params = sanscript::accent::UsAccentParams {
                pauses: r"[।॥,;]+".to_string(),
                ..sanscript::accent::UsAccentParams::default()
            };
            vp_txt = sanscript::accent::to_us_accents(&vp_txt, &us_params);
        }
        let segs = super::block_splitter::split_into_danda_segments(&vp_txt);
        let is_verse = segs.len() >= 2
            && segs[..segs.len() - 1].iter().any(|s| s.trim().ends_with('।'))
            && Regex::new(r"॥[०-९0-9\s()]*\s*$")
                .unwrap()
                .is_match(segs.last().unwrap().trim());
        vp_txt = crate::sanskrit::hyphenator::hyphene(&vp_txt, clause_newlines && !is_verse);
        (vp_txt, mula_clean)
    };

    for (cl, mu) in clusters.iter().zip(mula_bodies.iter()) {
        let k_norm = clean_m_norm(&strip_num_re.replace(mu, ""));
        let (best_i, best_s) = find_best_cand_index(&k_norm, cand_entries, m_cursor, min_similarity);
        let anchor_i = if best_i >= 0 {
            best_i as usize
        } else {
            m_cursor.min(cand_entries.len() - 1)
        };
        let split_offs = detect_split_offsets_for_block(mu, cand_entries, anchor_i as isize, min_similarity);
        let chunks = if !split_offs.is_empty() {
            canonical_split_chunks(mu, &split_offs)
        } else {
            vec![mu.clone()]
        };
        let cl_vp = cl.get("vp").map(String::as_str).unwrap_or("");
        let cl_pre = cl.get("pre").cloned().unwrap_or_default();
        let cl_post = cl.get("post").cloned().unwrap_or_default();
        let orig_vp = md_curation::content_processor::details::common::parse_details(
            cl_vp,
            Some(r"विश्वास-प्रस्तुतिः.*"),
            false,
            false,
            false,
            false,
        )
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|b| b.body)
        .unwrap_or_default();

        if chunks.len() > 1 {
            splits_added += chunks.len() - 1;
            for (ci, ch) in chunks.iter().enumerate() {
                let (vp_sub, mu_sub) = render_pair(ch);
                refined.push((
                    if ci == 0 { cl_pre.clone() } else { String::new() },
                    vp_sub,
                    mu_sub,
                    if ci + 1 == chunks.len() { cl_post.clone() } else { String::new() },
                ));
            }
        } else {
            refined.push((cl_pre, orig_vp, mu.trim().to_string(), cl_post));
        }
        if best_i >= 0 && best_s >= min_similarity {
            m_cursor = best_i as usize;
        }
    }

    let refined_mulas: Vec<String> = refined.iter().map(|r| r.2.clone()).collect();
    let matches = align_refined_blocks(&refined_mulas, cand_entries, min_similarity);
    let mut ava_by_k: Vec<Vec<String>> = vec![Vec::new(); refined.len()];
    let mut vin_by_k: Vec<Vec<String>> = vec![Vec::new(); refined.len()];
    let mut tik_by_k: Vec<Vec<String>> = vec![Vec::new(); refined.len()];

    let mut k_i = 0usize;
    let mut matched_clusters = 0usize;
    while k_i < refined.len() {
        let Some(mi) = matches[k_i] else {
            k_i += 1;
            continue;
        };
        let mut k_end = k_i;
        while k_end + 1 < refined.len() && matches[k_end + 1] == Some(mi) {
            k_end += 1;
        }
        let run_indices: Vec<usize> = (k_i..=k_end).collect();
        matched_clusters += run_indices.len();
        let segs = segment_mahidhara_commentary(&cand_entries[mi].mahidhara);
        let avas: Vec<String> = segs.iter().filter(|s| s.role == "avatarika").map(|s| s.text.clone()).collect();
        let non_avas: Vec<&MahSeg> = segs.iter().filter(|s| s.role != "avatarika").collect();
        ava_by_k[run_indices[0]].extend(avas);
        if !non_avas.is_empty() {
            if run_indices.len() == 1 {
                let k0 = run_indices[0];
                for s in non_avas {
                    if s.role == "viniyoga" {
                        vin_by_k[k0].push(s.text.clone());
                    } else {
                        tik_by_k[k0].push(s.text.clone());
                    }
                }
            } else {
                let run_mulas: Vec<String> = run_indices.iter().map(|&idx| refined[idx].2.clone()).collect();
                let seg_texts: Vec<String> = non_avas.iter().map(|s| s.text.clone()).collect();
                let plan = super::interleave_aligner::align_commentary_segments(&run_mulas, &seg_texts, Some(&[]), false);
                let mut assigned: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
                for a in &plan.assignments {
                    assigned.insert(a.seg, a.core);
                }
                let mut last_core = 0usize;
                for (s_idx, item) in non_avas.iter().enumerate() {
                    let core_rel = *assigned.get(&s_idx).unwrap_or(&last_core);
                    last_core = core_rel;
                    let dest_idx = run_indices[core_rel];
                    if item.role == "viniyoga" {
                        vin_by_k[dest_idx].push(item.text.clone());
                    } else {
                        tik_by_k[dest_idx].push(item.text.clone());
                    }
                }
            }
        }
        k_i = k_end + 1;
    }

    let rendered: Vec<String> = refined
        .iter()
        .enumerate()
        .map(|(idx, (pre, vp, mu, post))| {
            format_cluster(pre, &ava_by_k[idx], &vin_by_k[idx], vp, mu, &tik_by_k[idx], post)
        })
        .collect();
    let body = rendered.join("\n\n");
    let pre_part = if preamble.trim().is_empty() {
        preamble
    } else {
        format!("{}\n\n", preamble.trim_end())
    };
    let post_part = if postamble.trim().is_empty() {
        "\n".to_string()
    } else {
        format!("\n\n{}", postamble.trim_start())
    };
    serde_json::json!({
        "markdown": format!("{pre_part}{body}{post_part}"),
        "splits_added": splits_added,
        "matched_clusters": matched_clusters,
    })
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
