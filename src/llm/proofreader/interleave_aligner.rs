use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use toml::Value;

fn rules() -> &'static Value {
    static R: OnceLock<Value> = OnceLock::new();
    R.get_or_init(|| {
        let s = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/doc_curation/llm/proofreader/data/interleave_rules.toml"
        ));
        s.parse::<Value>().expect("interleave_rules.toml")
    })
}

fn str_list(key: &str) -> Vec<String> {
    rules().get(key).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default()
}
fn str_set(key: &str) -> HashSet<String> { str_list(key).into_iter().collect() }
fn str_map(key: &str) -> HashMap<String, String> {
    rules().get(key).and_then(|v| v.as_table()).map(|t| t.iter().filter_map(|(k,v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect()).unwrap_or_default()
}

fn re_f(p: &str) -> FRegex { FRegex::new(p).unwrap() }
fn re_r(p: &str) -> Regex { Regex::new(p).unwrap() }

fn byte_idx(s:&str, char_idx:usize) -> usize {
    s.char_indices().nth(char_idx).map(|(b,_)| b).unwrap_or(s.len())
}


fn iti_conts() -> &'static Vec<String> { static V: OnceLock<Vec<String>> = OnceLock::new(); V.get_or_init(|| { let mut v = str_list("iti_continuations"); v.sort_by(|a,b| b.len().cmp(&a.len())); v }) }
fn meta_verbs() -> &'static HashSet<String> { static V: OnceLock<HashSet<String>> = OnceLock::new(); V.get_or_init(|| str_set("meta_verbs")) }
fn aaha_fused() -> &'static HashMap<String,String> { static V: OnceLock<HashMap<String,String>> = OnceLock::new(); V.get_or_init(|| str_map("aaha_fused")) }
fn stopwords() -> &'static HashSet<String> { static V: OnceLock<HashSet<String>> = OnceLock::new(); V.get_or_init(|| str_set("stopwords")) }
fn viniyoga_skt() -> &'static Vec<String> { static V: OnceLock<Vec<String>> = OnceLock::new(); V.get_or_init(|| str_list("viniyoga_sanskrit_cues")) }
fn viniyoga_en() -> &'static Vec<String> { static V: OnceLock<Vec<String>> = OnceLock::new(); V.get_or_init(|| str_list("viniyoga_english_cues")) }
fn multi_rk_ava() -> &'static Vec<String> { static V: OnceLock<Vec<String>> = OnceLock::new(); V.get_or_init(|| str_list("multi_rk_avatarika_cues")) }
fn stuti_ava() -> &'static Vec<String> { static V: OnceLock<Vec<String>> = OnceLock::new(); V.get_or_init(|| str_list("stuti_avatarika_cues")) }
fn editorial_en() -> &'static Vec<String> { static V: OnceLock<Vec<String>> = OnceLock::new(); V.get_or_init(|| str_list("editorial_english_cues")) }
fn grammar_cont() -> &'static Vec<String> { static V: OnceLock<Vec<String>> = OnceLock::new(); V.get_or_init(|| str_list("grammar_continuation_cues")) }

fn yan_restore(ch: char) -> Option<char> { match ch { 'व' => Some('ु'), 'य' => Some('ि'), 'र' => Some('ृ'), 'ल' => Some('ि'), _ => None } }

fn iti_re() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"([िइेी])त(ि|्य)")) }
fn svara_re() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"[\u0951-\u0954\u1cd0-\u1cf4\u1cf7-\u1cff\u200c\u200d᳓᳙]")) }
fn plus_gloss_re() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"(?s)\+\+\+.*?\+\+\+")) }
fn bracket_num_re() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| re_f(r"\[\^?[0-9०-९P.]+\]")) }
fn sutra_quote_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r#"(?:'[^'\n]{2,100}'|‘[^’\n]{2,100}’|"[^"]+"\s*\([^)\n]*[॰.][^)\n]*\))\s*(?:इत[ि्य]\S*)"#))
}
fn colophon_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"^\s*इति\s+[^।॥\n]{2,90}(?:अनुवाकः|नुवाकः|प्रपाठकः|अध्यायः|काण्डम्|सूक्तम्|समाप्तम्)\s*॥"))
}

pub fn clean_sanskrit_surface(text: &str) -> String {
    let s = plus_gloss_re().replace_all(text, " ").to_string();
    let s = re_f(r"(?s)<!--.*?-->").replace_all(&s, " ").to_string();
    let s = re_f(r"\[\[([^|\]]+)\|([^\]]+)\]\]").replace_all(&s, "$1 $2").to_string();
    let s = bracket_num_re().replace_all(&s, " ").to_string();
    let s = svara_re().replace_all(&s, "").to_string();
    let s = s.replace('ᳵ', "ः").replace('ᳶ', "ः").replace('ळ', "ल");
    let s = re_f(r"[यवल]्ँ").replace_all(&s, "ं").to_string();
    let s = re_f(r"[ङञणनम]्").replace_all(&s, "ं").to_string();
    let s = s.replace('ँ', "ं");
    let s = re_f(r"(^|[\s,।॥\-–—ोे])ऽ").replace_all(&s, "${1} अ").to_string();
    let s = s.replace('ऽ', "");
    let s = s.replace("त्त्र", "त्र").replace("द्ध्व", "ध्व");
    let s = re_f(r"([अ-हइ-औि-ौ])[शषस]्(?=(?:\s+|[-–—]|$))").replace_all(&s, "${1}ः ").to_string();
    let s = re_f(r"([अ-हइ-औि-ौ])स्(?=स्[क-ह])").replace_all(&s, "${1}ः ").to_string();
    let s = re_f(r"([अ-हइ-औि-ौ])श्(?=श[क-हअ-औि-ौ])").replace_all(&s, "${1}ः ").to_string();
    let s = re_f(r"थ्(?=\s+स)").replace_all(&s, "त्").to_string();
    re_f(r"[*_+#>]").replace_all(&s, " ").to_string()
}

pub fn stem_of(word: &str) -> String {
    let mut w = word.trim_end_matches(|c| c=='ः'||c=='ं'||c=='म').to_string();
    if w.ends_with('्') { w = w.chars().take(w.chars().count()-1).collect(); }
    // also handle original trim of 'म्' (म + virama) which was intended
    w = word.trim_matches(|c| c=='ः'||c=='ं').to_string();
    if w.ends_with("म्") { w = w.chars().take(w.chars().count().saturating_sub(2)).collect(); }
    let suffixes = [
        "यिष्यते","िष्यते","ष्यते","मानाय","मानाः","माना","मानम्",
        "यन्ते","यते","न्ते","न्ति","ेभ्यः","ेभ्यस्","ेभ्य","ीभ्यः","ीभ्य","ोभ्यः","ोभ्य",
        "ाभ्याम्","भ्यः","भ्य","ायै","ायाः","ाय","स्य","स्मिन्","ेषु","ासु","ानाम्","ीनाम्",
        "त्वम्","त्वात्","णम्","नम्","नः","नाः","ेन","ेण","ते","ति",
    ];
    for suf in suffixes {
        let wchars = w.chars().count();
        let sc = suf.chars().count();
        if wchars >= sc + 3 && w.ends_with(suf) {
            w = w.chars().take(wchars - sc).collect();
            break;
        }
    }
    w = w.replace("ग्रही","ग्रह");
    // canonicalize vṛddhi/guṇa in first 3 chars: replace first 'ै' with 'े'
    let mut chars: Vec<char> = w.chars().collect();
    if chars.len() >= 3 {
        for i in 0..3.min(chars.len()) {
            if chars[i] == 'ै' { chars[i] = 'े'; break; }
        }
    }
    w = chars.into_iter().collect();
    let res = w.trim_end_matches(|c| c=='ः'||c=='ं'||c=='्'||c=='ो'||c=='े'||c=='ा'||c=='ि'||c=='ी').to_string();
    if res.chars().count() >= 2 { res } else { word.chars().take(3).collect() }
}

#[derive(Clone, Debug)]
pub struct CoreNorm {
    pub compact: String,
    pub starts: HashSet<usize>, // char indices in compact
    pub words: Vec<String>,
    pub stems: Vec<String>,
}

fn is_sep_char(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '-'|'\u{2013}'|'\u{2014}'|'('|')'|'['|']'|'।'|'॥'|','|';'|':'|'.'|'"'|'\''|'“'|'”'|'‘'|'’'|'0'..='9'|'०'..='९'|'/')
}

pub fn normalize_for_alignment(text: &str) -> CoreNorm {
    let s = clean_sanskrit_surface(text);
    let mut out_chars: Vec<char> = Vec::new();
    let mut starts: HashSet<usize> = HashSet::new();
    let mut at_start = true;
    for ch in s.chars() {
        if is_sep_char(ch) { at_start = true; continue; }
        if at_start { starts.insert(out_chars.len()); at_start = false; }
        out_chars.push(ch);
    }
    let word_re = re_f(r"[ऀ-ॿ]{2,}");
    let mut raw_words: Vec<String> = Vec::new();
    for m in word_re.find_iter(&s) {
        if let Ok(m) = m {
            let w = m.as_str().to_string();
            if re_f(r"[अ-ह]").is_match(&w).unwrap_or(false) {
                let trimmed = if w.chars().count() > 3 { w.trim_end_matches(|c| c=='ः'||c=='स'||c=='्'||c=='श'||c=='ष').to_string() } else { w };
                raw_words.push(trimmed);
            }
        }
    }
    let content_words: Vec<String> = raw_words.into_iter().filter(|w| !stopwords().contains(w) && w.chars().count() >= 3).collect();
    let stems: Vec<String> = content_words.iter().map(|w| stem_of(w)).collect();
    CoreNorm { compact: out_chars.into_iter().collect(), starts, words: content_words, stems }
}

fn compact_str(s: &str) -> String { normalize_for_alignment(s).compact }

pub fn iti_candidates_from_char_span(text: &str, start_char: usize, end_char: usize, g1: &str, max_words: usize) -> Vec<String> {
    let ms = byte_idx(text, start_char);
    let me = byte_idx(text, end_char);
    iti_candidates_from_match(text, ms, me, g1, max_words)
}

pub fn iti_candidates_from_match(text: &str, m_start: usize, m_end: usize, m_g1: &str, max_words: usize) -> Vec<String> {
    let after = &text[m_end..];
    // Check continuation conditions
    if after.starts_with('\u{094D}') {
        let rem = after['\u{094D}'.len_utf8()..].trim_start_matches(|c| c==' '||c=='-');
        if let Some(ch) = rem.chars().next() {
            let is_dev = ('\u{0900}'..='\u{097F}').contains(&ch);
            let starts_bad = ["अनेन","आह","अत्र","अर्थ","उक्त","आदि","एव","एत"].iter().any(|p| rem.starts_with(p));
            if is_dev && !starts_bad {
                // still valid spaced इत्य् <word> - do not return empty
            } else {
                // fall through to normal checks
            }
        }
    } else if let Some(ch) = after.chars().next() {
        let is_dev = ('\u{0900}'..='\u{097F}').contains(&ch);
        if is_dev && !iti_conts().iter().any(|p| after.starts_with(p.as_str())) {
            return Vec::new();
        }
    }

    let before = &text[..m_start];
    // split by separators
    let seg = re_f(r#"(?:\s+[-–—]\s*|[-–—]\s+|[–—।॥:;\n'‘’"“”()])+"#).split(before).map(|x| x.unwrap_or("")).last().unwrap_or("");
    // collapse samāsa hyphens inside compound words
    let seg = re_f(r"(?<=[ऀ-ॿ])-(?=[ऀ-ॿ])").replace_all(seg, "").to_string();
    let word_re = re_f(r"[ऀ-ॿ]+");
    let mut words: Vec<String> = Vec::new();
    for mm in word_re.find_iter(&seg) {
        if let Ok(mm) = mm { let w = mm.as_str().to_string(); if re_f(r"[अ-ह]").is_match(&w).unwrap_or(false) { words.push(w); } }
    }
    if words.is_empty() { return Vec::new(); }
    let abut = m_start > 0 && !text[..m_start].chars().last().unwrap_or(' ').is_whitespace();
    let vtag = m_g1;
    let mut variants: Vec<Vec<String>> = vec![words.clone()];
    let last = words.last().unwrap().clone();
    if abut && aaha_fused().contains_key(&last) {
        let mut v = words[..words.len()-1].to_vec(); v.push(aaha_fused()[&last].clone()); variants = vec![v];
    } else if abut && vtag == "े" && last.ends_with("त्व") {
        let mut v = words[..words.len()-1].to_vec(); let stem: String = last.chars().take(last.chars().count()-2).collect(); v.push(format!("{}त्वा", stem)); variants.insert(0, v);
    } else if abut && vtag == "ि" {
        // check y/ v/ r/ l halant pattern
        let chars: Vec<char> = last.chars().collect();
        if chars.len() >= 3 && chars[chars.len()-2] == '्' {
            if let Some(rest_v) = yan_restore(chars[chars.len()-1]) {
                let mut v = words[..words.len()-1].to_vec();
                let base: String = chars[..chars.len()-2].iter().collect();
                v.push(format!("{}{}", base, rest_v)); variants.insert(0, v);
            }
        }
    } else if abut && vtag == "ी" {
        let mut v1 = words[..words.len()-1].to_vec(); v1.push(format!("{}ि", last)); variants.insert(0, v1);
        let mut v2 = words[..words.len()-1].to_vec(); v2.push(format!("{}ी", last)); variants.push(v2);
    } else if abut && vtag == "े" {
        let mut v = words[..words.len()-1].to_vec(); v.push(format!("{}ा", last)); variants.push(v);
    } else if !abut && vtag == "इ" {
        let last_chars: Vec<char> = last.chars().collect();
        if let Some(&lc) = last_chars.last() {
            if ('\u{0915}'..='\u{0939}').contains(&lc) {
                let mut v = words[..words.len()-1].to_vec(); v.push(format!("{}े", last)); variants.insert(0, v);
            }
        }
    }

    let mut cands: Vec<String> = Vec::new();
    for wl in &variants {
        let mut cut = 0usize;
        for k in 0..wl.len().saturating_sub(1) {
            let w = &wl[k];
            if meta_verbs().contains(w) || aaha_fused().contains_key(w) || (w.ends_with("माह") && w.chars().count() > 3) { cut = k + 1; }
        }
        let mut candidates_to_try: Vec<String> = Vec::new();
        if let Some(lastw) = wl.last() { candidates_to_try.push(lastw.clone()); }
        let tail: Vec<String> = wl[cut..].iter().rev().take(max_words).cloned().collect::<Vec<_>>().into_iter().rev().collect();
        if !tail.is_empty() { candidates_to_try.push(tail.join(" ")); }
        let tail2: Vec<String> = wl.iter().rev().take(max_words).cloned().collect::<Vec<_>>().into_iter().rev().collect();
        if !tail2.is_empty() { candidates_to_try.push(tail2.join(" ")); }
        for p in candidates_to_try {
            let n = normalize_for_alignment(&p).compact;
            if n.chars().count() >= 2 && !stopwords().contains(&p) && !cands.contains(&n) {
                cands.push(n);
            }
        }
    }
    cands
}

#[derive(Clone, Debug)]
pub struct SegmentCues {
    pub explicit_pratikas: Vec<String>,
    pub has_end_pratika: bool,
    pub bold_count: usize,
    pub headwords: Vec<String>,
    pub lead_num: Option<i64>,
    pub is_heading_only: bool,
    pub is_colophon: bool,
    pub is_nigada_siddha: bool,
    pub is_sutra_continuation: bool,
}

pub fn extract_segment_cues(segment: &str) -> SegmentCues {
    let raw = segment.trim().to_string();
    let is_heading_only = (!raw.is_empty() && !raw.contains('\n') && md_has_heading(&raw))
        || re_f(r"^\*\*[^*\n]+॥\*\*\s*$").is_match(&raw).unwrap_or(false);
    let mut explicit: Vec<String> = Vec::new();
    let mut bold_count = 0usize;
    if !is_heading_only {
        for cap in re_f(r"\*\*([^*।॥\n]{2,60})\*\*").captures_iter(&raw) {
            if let Ok(cap) = cap {
                let inner = cap.get(1).unwrap().as_str();
                let n = normalize_for_alignment(inner).compact;
                if n.chars().count() >= 2 && !stopwords().contains(inner.trim()) {
                    bold_count += 1;
                    if !explicit.contains(&n) { explicit.push(n); }
                }
            }
        }
    }
    let masked = sutra_quote_re().replace_all(&raw, " ").to_string();
    let iti_matches: Vec<(usize,usize,String)> = {
        let mut v = Vec::new();
        for cap in iti_re().captures_iter(&masked) {
            if let Ok(cap) = cap { let m = cap.get(0).unwrap(); let g1 = cap.get(1).unwrap().as_str().to_string(); v.push((m.start(), m.end(), g1)); }
        }
        v
    };
    let mut end_cands: Vec<String> = Vec::new();
    if bold_count == 0 && !iti_matches.is_empty() {
        let (ms, me, mg1) = iti_matches.last().unwrap().clone();
        let tail_after = &masked[me..];
        let tail_clean = re_f(r"^\u094d").replace(tail_after, "").to_string();
        if !re_f(r"[अ-ह]").is_match(&tail_clean).unwrap_or(false) {
            end_cands = iti_candidates_from_match(&masked, ms, me, &mg1, 3);
        }
    }
    let has_end_pratika = !end_cands.is_empty();
    if !end_cands.is_empty() {
        for n in end_cands { if !explicit.contains(&n) { explicit.push(n.clone()); } }
    } else {
        for (ms,me,mg1) in &iti_matches {
            for n in iti_candidates_from_match(&masked, *ms, *me, mg1, 3) {
                if !explicit.contains(&n) { explicit.push(n); }
            }
        }
    }
    // Double-quoted mula quotes
    for cap in re_f(r#"(?:"([^"\n]{3,80})"|“([^”\n]{3,80})”)(?!\s*\([^)\n]*[॰.])"#).captures_iter(&raw) {
        if let Ok(cap) = cap {
            let qtxt = cap.get(1).or_else(|| cap.get(2)).unwrap().as_str();
            let n = normalize_for_alignment(qtxt).compact;
            if n.chars().count() >= 4 && !explicit.contains(&n) { explicit.push(n); }
        }
    }
    let lead_num_m = re_f(r"^\s*([0-9०-९]{1,3})(?:-[0-9०-९]{1,3})?\s*[ऀ-ॿA-Za-z*]").captures(&raw).ok().flatten();
    let lead_num = lead_num_m.and_then(|cap| {
        let s = cap.get(1).unwrap().as_str();
        let ascii: String = s.chars().map(|c| match c { '०'..='९' => char::from_digit((c as u32) - ('०' as u32), 10).unwrap(), _ => c }).collect();
        ascii.parse::<i64>().ok()
    });
    let stripped_head = re_f(r"^\s*[0-9०-९]+(?:-[0-9०-९]+)?\s*(?:[ऀ-ॿ]{3,10}\s*[-–—]\s*)?").replace(&masked, "").to_string();
    let mut head_words: Vec<String> = Vec::new();
    for cap in re_f(r"[ऀ-ॿ]{3,}").captures_iter(&clean_sanskrit_surface(&stripped_head)) {
        if let Ok(cap) = cap {
            let w = cap.get(0).unwrap().as_str().to_string();
            if !stopwords().contains(&w) { head_words.push(w); if head_words.len() >= 2 { break; } }
        }
    }
    let has_sutra_quote = sutra_quote_re().is_match(&raw).unwrap_or(false);
    let has_grammar_cue = has_sutra_quote || grammar_cont().iter().any(|g| raw.contains(g.as_str()));
    let is_sutra_continuation = has_grammar_cue && bold_count == 0 && explicit.is_empty();

    SegmentCues {
        explicit_pratikas: explicit,
        has_end_pratika,
        bold_count,
        headwords: head_words,
        lead_num,
        is_heading_only,
        is_colophon: colophon_re().is_match(&raw).unwrap_or(false),
        is_nigada_siddha: raw.contains("निगदसिद्ध") || raw.contains("निगदव्याख्यात"),
        is_sutra_continuation,
    }
}

fn md_has_heading(raw: &str) -> bool {
    // minimal check: line starts with #
    raw.lines().next().map(|l| l.starts_with('#')).unwrap_or(false)
}

pub fn classify_segment_role(segment: &str, cues: Option<&SegmentCues>, prev_role: Option<&str>, seen_tika_on_core: bool) -> String {
    let raw = segment.trim().to_string();
    let local_cues;
    let cues = match cues { Some(c) => c, None => { local_cues = extract_segment_cues(&raw); &local_cues } };
    if cues.is_heading_only { return "heading".to_string(); }
    if raw.contains("विनियोगसङ्ग्रहः") { return "viniyoga_sangraha".to_string(); }
    if re_f(r"^(?:\[\^?\d+\]:|>\s*\*?Note\b)").is_match(&raw).unwrap_or(false) && raw.chars().count() >= 120 { return "note".to_string(); }
    let deva_n = re_f(r"[ऀ-ॿ]").find_iter(&raw).count();
    let latin_n = re_f(r"[A-Za-z]").find_iter(&raw).count();
    if (latin_n as f64) > (deva_n as f64) * 2.0 && latin_n >= 4 {
        let low = raw.to_lowercase();
        if editorial_en().iter().any(|k| low.contains(k.as_str())) { return "avatarika".to_string(); }
        if re_f(r"^\*\((?:Mantra|Kaṇḍikā|Kandika|Anuvāka)").is_match(&raw).unwrap_or(false) || (raw.starts_with("*(") && viniyoga_en().iter().any(|k| low.contains(k.as_str()))) {
            return "viniyoga".to_string();
        }
        return "translation".to_string();
    }
    if cues.bold_count >= 1 { return "tika".to_string(); }
    if multi_rk_ava().iter().any(|k| raw.contains(k.as_str())) { return "avatarika".to_string(); }
    if viniyoga_skt().iter().any(|k| raw.contains(k.as_str())) || re_f(r"\(सं॰\s*का॰").is_match(&raw).unwrap_or(false) { return "viniyoga".to_string(); }
    if prev_role == Some("viniyoga") && !seen_tika_on_core {
        if re_f(r"(?:माह\s*[-–—]?\s*$|स्कन्नमाज्य|निगडितः|अवरुद्धः)").is_match(&raw).unwrap_or(false) { return "viniyoga".to_string(); }
    }
    if !seen_tika_on_core && stuti_ava().iter().any(|k| raw.contains(k.as_str())) && re_f(r"[-–—]\s*\S+.*इति\s*॥?\s*$").is_match(&raw).unwrap_or(false) {
        return "avatarika".to_string();
    }
    "tika".to_string()
}

#[derive(Clone, Debug)]
pub struct Assignment { pub seg: usize, pub core: usize, pub role: String }
#[derive(Clone, Debug)]
pub struct Hint { pub seg: usize, pub best_target: String, pub best_idx: usize, pub score: f64, pub margin: f64, pub confidence: String, pub witness: String, pub role_hint: String }
#[derive(Clone, Debug)]
pub struct AlignResult { pub assignments: Vec<Assignment>, pub unmatched_from: usize, pub hints: Vec<Hint> }

fn anchored_match(needle: &str, cm: &str, starts: &HashSet<usize>) -> bool {
    let nlen = needle.chars().count();
    let clen = cm.chars().count();
    if nlen < 2 || clen < 2 { return false; }
    let need = if nlen < 5 { nlen } else { std::cmp::min((4*nlen + 4)/5, 12) };
    let sub: String = needle.chars().take(need).collect();
    let cm_chars: Vec<char> = cm.chars().collect();
    for &o in starts {
        if o + sub.chars().count() <= cm_chars.len() {
            let seg: String = cm_chars[o..o+sub.chars().count()].iter().collect();
            if seg == sub { return true; }
        }
    }
    if nlen >= 5 {
        for &o in starts {
            if o + need <= cm_chars.len() {
                let seg: Vec<char> = cm_chars[o..o+need].iter().cloned().collect();
                let subc: Vec<char> = sub.chars().collect();
                if seg.len() == subc.len() {
                    let diff = seg.iter().zip(subc.iter()).filter(|(a,b)| a!=b).count();
                    if diff <= 1 { return true; }
                }
            }
        }
    }
    false
}

pub fn score_segment_against_cores(cues: &SegmentCues, seg_norm: &CoreNorm, core_norms: &[CoreNorm], stem_idf: &HashMap<String,f64>) -> (Vec<f64>, HashMap<usize,String>) {
    let n_cores = core_norms.len();
    let mut scores = vec![0.0f64; n_cores];
    let mut witness: HashMap<usize,String> = HashMap::new();
    let max_t1_hits = std::cmp::max(4, n_cores/5);
    for pr in &cues.explicit_pratikas {
        let hits: Vec<usize> = (0..n_cores).filter(|&j| anchored_match(pr, &core_norms[j].compact, &core_norms[j].starts)).collect();
        if !hits.is_empty() && (hits.len() <= max_t1_hits || pr.chars().count() >= 7) {
            let mut bonus = if hits.len()==1 { 18.0 } else { 8.5 / (hits.len() as f64).sqrt() };
            if pr.chars().count() >= 5 { bonus += 2.5; }
            for &j in &hits {
                let cm = &core_norms[j].compact;
                let st = &core_norms[j].starts;
                let mut extra = if st.contains(&0) && cm.starts_with(pr) { 2.5 } else { 0.0 };
                // exact start check
                let starts_at0 = st.iter().any(|&o| cm[byte_idx(cm,o)..].starts_with(pr));
                if !starts_at0 { extra = 0.0; }
                if st.contains(&0) && anchored_match(pr, cm, &HashSet::from([0usize])) { extra += if cues.has_end_pratika { 4.5 } else { 2.0 }; }
                scores[j] += bonus + extra;
                witness.entry(j).or_insert(pr.clone());
            }
        }
    }
    if cues.has_end_pratika && scores.iter().filter(|&&v| v >= 15.0).count() == 1 { return (scores, witness); }
    let max_t2_hits = std::cmp::max(3, n_cores/6);
    for (idx_h, hw) in cues.headwords.iter().take(2).enumerate() {
        let hw_norm = normalize_for_alignment(hw).compact;
        let hw_stem = stem_of(hw);
        let weight = if idx_h==0 { 1.0 } else { 0.55 };
        let mut hits: Vec<usize> = Vec::new();
        for j in 0..n_cores {
            let cm = &core_norms[j].compact; let st = &core_norms[j].starts;
            let ok = anchored_match(&hw_norm, cm, st) || (hw_stem.chars().count()>=3 && st.iter().any(|&o| cm[byte_idx(cm,o)..].starts_with(&hw_stem)));
            if ok { hits.push(j); }
        }
        if !hits.is_empty() && hits.len() <= max_t2_hits {
            let bonus = (if hits.len()==1 { 12.0 } else { 5.0 }) * weight;
            for j in hits { scores[j] += bonus; witness.entry(j).or_insert(hw.clone()); }
        }
    }
    let seg_compact = &seg_norm.compact;
    let seg_stems: HashSet<&String> = seg_norm.stems.iter().collect();
    for j in 0..n_cores {
        let mut ov = 0.0f64;
        for (w, st) in core_norms[j].words.iter().zip(core_norms[j].stems.iter()) {
            let idf = *stem_idf.get(st).unwrap_or(&1.0);
            if seg_stems.contains(st) || (w.chars().count()>=4 && seg_compact.contains(w.as_str())) {
                ov += 2.2 * idf;
                witness.entry(j).or_insert(w.clone());
            }
        }
        scores[j] += ov.min(9.0);
    }
    (scores, witness)
}

pub fn align_commentary_segments(cores: &[String], segments: &[String], upcoming_cores: Option<&[String]>, _is_sarvash_tikah: bool) -> AlignResult {
    let num_cores = cores.len();
    let num_segs = segments.len();
    if num_cores == 0 || num_segs == 0 { return AlignResult { assignments: vec![], unmatched_from: 0, hints: vec![] }; }
    let mut all_cores: Vec<String> = cores.to_vec();
    if let Some(up) = upcoming_cores { all_cores.extend(up.iter().cloned()); }
    let total_c = all_cores.len();
    let core_norms: Vec<CoreNorm> = all_cores.iter().map(|c| normalize_for_alignment(c)).collect();
    let seg_norms: Vec<CoreNorm> = segments.iter().map(|s| normalize_for_alignment(&sutra_quote_re().replace_all(s, " ").to_string())).collect();
    let seg_cues: Vec<SegmentCues> = segments.iter().map(|s| extract_segment_cues(s)).collect();

    let mut df: HashMap<String, usize> = HashMap::new();
    for cn in &core_norms { let mut seen: HashSet<String> = HashSet::new(); for st in &cn.stems { if seen.insert(st.clone()) { *df.entry(st.clone()).or_insert(0) += 1; } } }
    let mut stem_idf: HashMap<String,f64> = HashMap::new();
    for (st,cnt) in &df { stem_idf.insert(st.clone(), ((total_c as f64 + 1.0) / (*cnt as f64 + 0.5)).ln() + 0.5); }

    let mut score_mat: Vec<Vec<f64>> = Vec::new();
    let mut wit_mat: Vec<HashMap<usize,String>> = Vec::new();
    let mut prelim_roles: Vec<String> = Vec::new();
    let mut prev_r: Option<String> = None;
    let mut seen_tika = false;
    for s_idx in 0..num_segs {
        let (sc, wit) = score_segment_against_cores(&seg_cues[s_idx], &seg_norms[s_idx], &core_norms, &stem_idf);
        let best_s = sc.iter().cloned().fold(0.0f64, f64::max);
        let role = classify_segment_role(&segments[s_idx], Some(&seg_cues[s_idx]), prev_r.as_deref(), seen_tika && best_s < 6.0);
        prelim_roles.push(role.clone());
        seen_tika = if role == "tika" { true } else if role=="viniyoga" || role=="avatarika" || role=="heading" { false } else { seen_tika };
        prev_r = Some(role);
        score_mat.push(sc);
        wit_mat.push(wit);
    }

    // Viterbi
    let neg_inf = -1e9f64;
    let mut dp = vec![vec![neg_inf; total_c]; num_segs];
    let mut back = vec![vec![0usize; total_c]; num_segs];
    for c in 0..total_c { dp[0][c] = score_mat[0][c] - 1.6*(c as f64); }
    let mut last_seen_num = seg_cues[0].lead_num;
    for i in 1..num_segs {
        let cues_i = &seg_cues[i];
        let role_i = &prelim_roles[i];
        let max_sig = score_mat[i].iter().cloned().fold(0.0f64, f64::max);
        let prev_nigada = seg_cues[i-1].is_nigada_siddha;
        let cur_num = cues_i.lead_num;
        let new_mantra_num = cur_num.is_some() && (last_seen_num.is_none() || cur_num.unwrap() > last_seen_num.unwrap());
        if cur_num.is_some() { last_seen_num = cur_num; }
        for c in 0..total_c {
            let mut emit = score_mat[i][c];
            if cues_i.is_colophon && c == num_cores.saturating_sub(1) { emit += 6.0; }
            let mut best_prev = neg_inf; let mut best_p = 0usize;
            for p in 0..=c {
                let mut trans = 0.0f64;
                if p == c {
                    if new_mantra_num { trans -= 7.0; }
                    else if cues_i.is_sutra_continuation || max_sig < 3.0 { trans += 2.2; }
                    if (prelim_roles[i-1]=="viniyoga" || prelim_roles[i-1]=="avatarika" || prelim_roles[i-1]=="heading") && role_i=="tika" && !prev_nigada && !new_mantra_num { trans += 4.0; }
                    if (role_i=="viniyoga" || role_i=="avatarika" || role_i=="heading") && prelim_roles[i-1]=="tika" { trans -= 4.5; }
                    if prev_nigada && role_i=="tika" { trans -= 3.5; }
                } else {
                    let jump = c-p;
                    trans -= if jump <= 2 { 1.25*(jump as f64) } else { 2.5 + 3.2*((jump-2) as f64) };
                    if p < num_cores && c >= num_cores {
                        let best_active = score_mat[i][..num_cores].iter().cloned().fold(0.0f64, f64::max);
                        let strong_upcoming = emit >= 9.0 && (emit - best_active) >= 2.5;
                        if !(strong_upcoming || new_mantra_num || ((role_i=="viniyoga"||role_i=="avatarika"||role_i=="heading") && prelim_roles[i-1]=="tika")) { trans -= 12.0; }
                    }
                    if new_mantra_num && jump == 1 { trans += 5.5; }
                    else if cues_i.is_sutra_continuation { trans -= 6.0; }
                    else if max_sig < 2.8 && role_i=="tika" && !cues_i.is_colophon && !prev_nigada && !new_mantra_num { trans -= 2.4; }
                    if (role_i=="viniyoga" || role_i=="avatarika" || role_i=="heading") && prelim_roles[i-1]=="tika" && jump==1 { trans += 3.5; }
                }
                let cand_v = dp[i-1][p] + trans + emit;
                if cand_v > best_prev { best_prev = cand_v; best_p = p; }
            }
            dp[i][c] = best_prev; back[i][c] = best_p;
        }
    }
    let mut best_end = 0usize; let mut best_val = neg_inf;
    for c in 0..total_c { if dp[num_segs-1][c] > best_val { best_val = dp[num_segs-1][c]; best_end = c; } }
    let mut path = vec![0usize; num_segs];
    path[num_segs-1] = best_end;
    for i in (1..num_segs).rev() { path[i-1] = back[i][path[i]]; }

    let unmatched_from = path.iter().position(|&c| c >= num_cores).unwrap_or(num_segs);
    let mut assignments: Vec<Assignment> = Vec::new();
    let mut prev_role_on_core: HashMap<usize,String> = HashMap::new();
    let mut seen_tika_core: HashSet<usize> = HashSet::new();
    for i in 0..unmatched_from {
        let c = path[i];
        let role = classify_segment_role(&segments[i], Some(&seg_cues[i]), prev_role_on_core.get(&c).map(|s| s.as_str()), seen_tika_core.contains(&c));
        if role=="tika" { seen_tika_core.insert(c); }
        prev_role_on_core.insert(c, role.clone());
        assignments.push(Assignment { seg:i, core:c, role });
    }
    // intra-core ordering invariant
    let mut last_vin_by_core: HashMap<usize, usize> = HashMap::new();
    for a in &assignments { if a.role=="viniyoga" { last_vin_by_core.insert(a.core, a.seg); } }
    for a in &mut assignments {
        let last_v = *last_vin_by_core.get(&a.core).unwrap_or(&usize::MAX);
        if last_v != usize::MAX && a.seg < last_v && a.role=="tika" && seg_cues[a.seg].bold_count == 0 { a.role = "viniyoga".to_string(); }
    }

    let mut hints: Vec<Hint> = Vec::new();
    for i in 0..num_segs {
        let sc = &score_mat[i];
        let mut best_c = 0usize; let mut best_s = -1e18f64;
        for c in 0..total_c { if sc[c] > best_s { best_s = sc[c]; best_c = c; } }
        let mut second_s = -1e18f64;
        for c in 0..total_c { if c!=best_c && sc[c] > second_s { second_s = sc[c]; } }
        if second_s < -1e17 { second_s = 0.0; }
        let lbl = if best_c < num_cores { format!("CORE {}", best_c) } else { format!("UPCOMING {}", best_c-num_cores) };
        let hit = wit_mat[i].get(&best_c).cloned().unwrap_or_default();
        let conf = if best_s >= 9.0 && (best_s-second_s) >= 4.0 { "strong" } else if best_s >= 3.0 { "weak" } else { "cont" };
        hints.push(Hint { seg:i, best_target: lbl, best_idx: best_c, score: (best_s*100.0).round()/100.0, margin: ((best_s-second_s)*100.0).round()/100.0, confidence: conf.to_string(), witness: hit, role_hint: prelim_roles[i].clone() });
    }
    AlignResult { assignments, unmatched_from, hints }
}

pub fn refine_interleave_plan(plan_assignments: &[(usize,usize,String)], plan_unmatched_from: usize, cores: &[String], segments: &[String], upcoming_cores: Option<&[String]>, is_sarvash_tikah: bool) -> AlignResult {
    let dp_plan = align_commentary_segments(cores, segments, upcoming_cores, is_sarvash_tikah);
    let hints = &dp_plan.hints;
    let num_cores = cores.len();
    let mut unmatched = plan_unmatched_from;
    for h in hints { if h.confidence=="strong" && h.best_idx >= num_cores { unmatched = std::cmp::min(unmatched, h.seg); break; } }
    let mut by_seg: HashMap<usize,(usize,String)> = HashMap::new();
    for (seg,core,role) in plan_assignments { if *seg < unmatched { by_seg.insert(*seg, (*core, role.clone())); } }
    let mut dp_by_seg: HashMap<usize, Assignment> = HashMap::new();
    for a in &dp_plan.assignments { dp_by_seg.insert(a.seg, a.clone()); }
    let mut repaired: Vec<Assignment> = Vec::new();
    let mut floor_core: usize = 0;
    for i in 0..unmatched {
        let (mut c, mut role) = if let Some((c,r)) = by_seg.get(&i) { (*c, r.clone()) } else if let Some(a) = dp_by_seg.get(&i) { (a.core, a.role.clone()) } else { (floor_core, hints.get(i).map(|h| h.role_hint.clone()).unwrap_or_else(|| "tika".to_string())) };
        let h = &hints[i];
        if h.confidence=="strong" && h.best_idx < num_cores && h.best_idx >= floor_core { c = h.best_idx; }
        if num_cores>0 { c = std::cmp::min(num_cores-1, std::cmp::max(floor_core, c)); }
        floor_core = c;
        if multi_rk_ava().iter().any(|k| segments[i].contains(k.as_str())) { role = "avatarika".to_string(); }
        else if extract_segment_cues(&segments[i]).bold_count >= 1 && (role=="avatarika" || role=="viniyoga") { role = "tika".to_string(); }
        repaired.push(Assignment { seg:i, core:c, role });
    }
    AlignResult { assignments: repaired, unmatched_from: unmatched, hints: dp_plan.hints }
}
