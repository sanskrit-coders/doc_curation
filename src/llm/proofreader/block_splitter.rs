//! Port of deterministic core of `doc_curation.llm.proofreader.block_splitter`.
//! LLM refinement hook and hyphenation/proofreading calls stay in Python glue.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;
use sanscript::accent as sa;

fn re_f(p: &str) -> FRegex { FRegex::new(p).unwrap() }
fn re_r(p: &str) -> Regex { Regex::new(p).unwrap() }

fn anno_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"(?s)\+\+\+\((.*?)\)\+\+\+")) }
fn pure_ref_re() -> &'static Regex { static R: OnceLock<Regex>=OnceLock::new(); R.get_or_init(|| re_r(r"^(?:[\u0905-\u0939]\.\s*)?[\s०-९0-9।॥.\-–—()\[\],]+$")) }
fn trail_num_ref_re() -> &'static Regex { static R: OnceLock<Regex>=OnceLock::new(); R.get_or_init(|| re_r(r"^[\(\[][०-९0-9.\-\s]+[\)\]]$")) }
fn gretil_pada_half_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"॥\s*॥\s*[०-९0-9,।\.]+(?:अब्|ab)[।॥]?\s*$")) }
fn gretil_pada_tag_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"॥\s*॥\s*[०-९0-9,।\.]+(?:अब्|च्द्|एफ़|एफ्|एf|ab|cd|ef)[।॥]?")) }
fn ends_double_danda_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r#"(?:॥[\s०-९0-9()\[\].।॥\-–—ॐ]*(?:[\u0905-\u0939]\.\s*[०-९0-9]+[\s।॥]*)?|[०-९0-9]+॥(?:\s*ॐ\s*॥)?|॥\s*॥\s*[०-९0-9,।\.]+(?:च्द्|एफ़|एफ्|एf|cd|ef)[।॥]?)(?:\s*\([^()\n]{1,40}\))?\s*$"#)) }
fn numbered_double_danda_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r#"(?:॥[\s०-९0-9()\[\].।॥\-–—]*(?:[\u0905-\u0939]\.\s*)?[०-९0-9][\s०-९0-9()\[\].।॥\-–—ॐ]*|[।॥][\s०-९0-9()\[\].\-–—]*(?:[\u0905-\u0939]\.\s*)?[०-९0-9][\s०-९0-9()\[\].\-–—]*॥(?:\s*ॐ\s*॥)?|[०-९0-9]+॥(?:\s*ॐ\s*॥)?|॥\s*॥\s*[०-९0-9,।\.]+(?:च्द्|एफ़|एफ्|एf|cd|ef)[।॥]?)(?:\s*\([^()\n]{1,40}\))?\s*$"#)) }
fn heading_line_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"^(?:##\s*)?(?:॥\s*)?(?:अथ(?:\s+|ै)[^\u0951\u0952\u1cd3\u1cd9]*(?:दशकः|अध्यायः|ऽध्यायः|ध्यायः)|[^\s\u0951\u0952\u1cd3\u1cd9]*(?:विंशो|त्रिंशो)ऽ?ध्यायः|अध्यायः\s*[०-९0-9]+)\s*[।॥०-९0-9()\[\]]*$")) }
fn topic_heading_line_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"^(?:॥\s*)?अथ(?:ो|\s+)[^\u0951\u0952\u1cd3\u1cd9॥]{2,95}(?:माहात्म्यम्|माहात्म्यारम्भः|विधिः|वर्णनम्|निरूपणम्|प्रकरणम्|व्रतम्|आख्यानम्|ख्यानम्|उपाख्यानम्|पाख्यानम्|प्रायश्चित्तम्|प्रायश्चित्तानि|स्तोत्रम्|स्तुतिः|अवतारः|वतारः|उत्पत्तिः|प्रशंसाः?|सूत्रम्|चक्रम्|दीक्षा|युद्धम्|अपराधाः|उपस्थानम्|पस्थानम्|अभावः|भावः|उपस्करम्|पस्करम्|दर्पणम्|प्रदानम्|कीर्तनम्|अनुकीर्तनम्|सङ्ग्रहः|कथनम्|विवरणम्|प्रभावः|रहस्यम्|संवादः|नियमः|कल्पः|लक्षणम्|माहात्म्)\s*[।॥]?\s*$")) }
fn colophon_line_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"^(?:॥\s*)?(?:इति\s+[^\u0951\u0952\u1cd3\u1cd9]*(?:संहिता|दशकः|अध्यायः|ऽ\s*ध्यायः|ोध्यायः|ऽध्याय\b|समाप्ता|समाप्तम्|समाप्तः)|इत्यनुक्रमणिका[^\u0951\u0952\u1cd3\u1cd9]*(?:अध्यायः|ऽ\s*ध्यायः|ोध्यायः)|समाप्त(?:मिदं|ं\s+)[^\u0951\u0952\u1cd3\u1cd9]*(?:पुराणम्|पुराणं|महापुराणम्|महापुराणं))")) }
fn speaker_line_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"^(?:॥\s*)?(?:\(\s*)?[\u0900-\u097f\s\-–—]{1,42}(?:उवाच|ोवाच|्युवाच|रुवाच|नुवाच|उषाच|ऊचुः|उचुः|्यूचुः|ऊचतुः|वूचतुः)(?:\s*\))?\s*[।॥]?\s*$")) }
fn speaker_line_reject_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"(?:इति|इत्य|एवम्|एवमु|वाक्यं|वचनं|पुनर|ततो|तदा|ह\s*[।॥]?\s*$)")) }

const ETI_ROOT_VERBS: &[&str] = &["eti","upEti","paryeti","aveti","samaveti","prEti","aByeti","anveti","atyeti","vyeti","sameti","punareti","antareti","apeti","apyeti","udeti","pratyeti","aDyeti","Ayureti"];

pub fn is_speaker_line(seg: &str) -> bool {
    let s = seg.trim();
    if s.is_empty() || s.contains('\n') { return false; }
    if re_f(r"[\u0951-\u0954\u1cd0-\u1cff]").is_match(s).unwrap_or(false) { return false; }
    if numbered_double_danda_re().is_match(s).unwrap_or(false) { return false; }
    if !speaker_line_re().is_match(s).unwrap_or(false) { return false; }
    if speaker_line_reject_re().is_match(s).unwrap_or(false) { return false; }
    s.split_whitespace().count() <= 5 && akshara_count(s) <= 16
}

pub fn akshara_count(text: &str) -> usize {
    let stripped = sa::strip_accents(text);
    let chars: Vec<char> = stripped.chars().collect();
    let mut count = 0usize;
    for (i, &ch) in chars.iter().enumerate() {
        if ('\u{0905}'..='\u{0914}').contains(&ch) || ('\u{093E}'..='\u{094C}').contains(&ch) { count += 1; }
        else if ('\u{0915}'..='\u{0939}').contains(&ch) {
            let next = chars.get(i+1).copied();
            let has_matra = next.map(|n| ('\u{093E}'..='\u{094D}').contains(&n)).unwrap_or(false);
            if !has_matra { count += 1; } // inherent a
        }
    }
    // fallback to python-like approximation
    if count == 0 { re_f(r"[\u0905-\u0914\u093e-\u094c]|(?<=[\u0915-\u0939])(?![\u093e-\u094d])").find_iter(&stripped).count() } else { count }
}

pub fn is_genuine_iti(seg: &str) -> bool {
    let no_anno = anno_re().replace_all(seg, " ").to_string();
    let bare = sa::strip_accents(&no_anno).replace('_', " ");
    let raw_slp = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(&bare);
    let raw_tokens: Vec<String> = re_f(r"[a-zA-Z'Z]+").find_iter(&raw_slp).filter_map(|m| m.ok().map(|x| x.as_str().trim_matches(|c| c=='Z'||c=='\'').to_string())).filter(|w| !w.is_empty()).collect();
    let non_eti: Vec<String> = raw_tokens.iter().filter(|w| !ETI_ROOT_VERBS.contains(&w.as_str())).cloned().collect();
    for tok in &non_eti {
        if tok == "iti" { return true; }
        if ["Iti","yiti","viti","riti","diti","titi","miti"].iter().any(|suf| tok.ends_with(suf)) { return true; }
        if tok.ends_with("eti") && tok.len() >= 4 { return true; }
    }
    false
}

pub fn split_into_danda_segments(text: &str) -> Vec<String> {
    let mut masks: Vec<(String,String)> = Vec::new();
    let mut masked = text.to_string();
    // mask +++(...)+++
    let mut out = String::new();
    let mut last = 0usize;
    for cap in anno_re().captures_iter(&masked.clone()) {
        if let Ok(cap) = cap {
            let m = cap.get(0).unwrap();
            out.push_str(&masked[last..m.start()]);
            let k = format!("[ANNO_{}]", masks.len());
            masks.push((k.clone(), m.as_str().to_string()));
            out.push_str(&k);
            last = m.end();
        }
    }
    out.push_str(&masked[last..]); masked = out;

    // mask GRETIL pada tags
    let mut padas: Vec<(String,String)> = Vec::new();
    let mut out2 = String::new();
    let mut last2 = 0usize;
    for cap in gretil_pada_tag_re().captures_iter(&masked.clone()) {
        if let Ok(cap) = cap {
            let m = cap.get(0).unwrap();
            out2.push_str(&masked[last2..m.start()]);
            let k = format!("[GPADA_{}]", padas.len());
            padas.push((k.clone(), m.as_str().to_string()));
            out2.push_str(&k);
            last2 = m.end();
        }
    }
    out2.push_str(&masked[last2..]); masked = out2;

    masked = re_f(r"(?m)(^[ \t]*)॥(?=[ \t]*[\u0905-\u0939])").replace_all(&masked, "${1}[OPEN_DD]").to_string();
    // mask giant paren
    masked = re_f(r"\([^()]*\)").replace_all(&masked, |caps: &fancy_regex::Captures| {
        let span = caps.get(0).unwrap().as_str();
        if re_f(r"॥\s*[०-९0-9]+(?:\.[०-९0-9]+)?\s*॥").find_iter(span).count() >= 2 {
            format!("[OPEN_PAREN]{}[CLOSE_PAREN]", &span[1..span.len()-1])
        } else { span.to_string() }
    }).to_string();

    // break after (N) N patterns: insert danda before newline (best-effort, no variable lookbehind)
    masked = re_f(r"(\([०-९0-9]+\)\s*[०-९0-9]+)[ \t]*\n").replace_all(&masked, "$1 ॥ \n").to_string();
    // break after paren closures / gpada tags
    let mut sub_chunks: Vec<String> = Vec::new();
    {
        let mut cur = String::new();
        let mut chars_it: Vec<char> = masked.chars().collect();
        let mut i = 0usize;
        while i < chars_it.len() {
            cur.push(chars_it[i]);
            // check if we just ended a GPADA tag
            if chars_it[i] == ']' {
                // see if this looks like end of [GPADA_n]
                let tail: String = cur.chars().rev().take(12).collect::<String>().chars().rev().collect();
                let is_gpada = tail.contains("[GPADA_");
                // or ended with )) like ॥ 8.43 (१))
                let ends_paren_close = cur.ends_with("))") || cur.ends_with(") ");
                let mut should_break = false;
                if is_gpada && cur.ends_with(']') { should_break = true; }
                if !should_break && chars_it[i] == ')' {
                    // heuristic: preceding contains ॥ and digits
                    let lookback: String = cur.chars().rev().take(40).collect::<String>();
                    if lookback.contains('॥') { should_break = true; }
                }
                if should_break {
                    // consume following spaces/tabs/newlines
                    let mut j = i+1;
                    let mut saw_nl = false;
                    while j < chars_it.len() && (chars_it[j]==' ' || chars_it[j]=='\t' || chars_it[j]=='\n') { if chars_it[j]=='\n' { saw_nl=true; } j+=1; }
                    if saw_nl {
                        sub_chunks.push(cur.clone()); cur.clear(); i=j; continue;
                    }
                }
            }
            i += 1;
        }
        if !cur.is_empty() { sub_chunks.push(cur); }
        if sub_chunks.is_empty() { sub_chunks.push(masked.clone()); }
    }

    let mut raw_segs: Vec<String> = Vec::new();
    for sc in sub_chunks {
        if sc.trim().is_empty() { continue; }
        for s in split_to_sentences_simple(&sc) {
            let st = s.trim().to_string();
            if !st.is_empty() { raw_segs.push(st); }
        }
    }

    let mut restored: Vec<String> = Vec::new();
    for mut s in raw_segs {
        s = s.replace("[OPEN_DD]", "॥").replace("[OPEN_PAREN]", "(").replace("[CLOSE_PAREN]", ")");
        for (k,v) in &padas { s = s.replace(k, v); }
        for (k,v) in &masks { s = s.replace(k, v); }
        restored.push(s);
    }

    // glue logic
    let mut merged: Vec<String> = Vec::new();
    let mut pending_prefix = String::new();
    for mut seg in restored {
        if let Some(last) = merged.last() {
            if re_f(r"[\u0905-\u0939]").is_match(last).unwrap_or(false) {
                // trailing ref attach
                if let Ok(Some(cap)) = re_f(r"(?s)^([।॥]*\s*[०-९0-9()\[\] \t.।॥\-–—]+)\n+(.+)$").captures(&seg) {
                    let lead = cap.get(1).unwrap().as_str();
                    let rest = cap.get(2).unwrap().as_str();
                    if ends_double_danda_re().is_match(last).unwrap_or(false) || lead.trim_start().starts_with('॥') {
                        let new_last = format!("{} {}", last.trim_end(), lead.trim());
                        *merged.last_mut().unwrap() = new_last;
                        seg = rest.trim().to_string();
                    }
                }
                let last2 = merged.last().cloned().unwrap_or_default();
                if ends_double_danda_re().is_match(&last2).unwrap_or(false) {
                    if let Ok(Some(cap)) = re_f(r"(?s)^(\+\+\+\([^)]*\)\+\+\+)[ \t]*\n+(.+)$").captures(&seg) {
                        let anno = cap.get(1).unwrap().as_str().to_string();
                        let rest = cap.get(2).unwrap().as_str().to_string();
                        *merged.last_mut().unwrap() = format!("{} {}", last2.trim_end(), anno.trim());
                        seg = rest.trim().to_string();
                    }
                }
                let last3 = merged.last().cloned().unwrap_or_default();
                if numbered_double_danda_re().is_match(&last3).unwrap_or(false) {
                    if let Ok(Some(cap)) = re_f(r"(?s)^(\([^()\n।॥]{1,28}\))[ \t]*\n+(.+)$").captures(&seg) {
                        let rubric = cap.get(1).unwrap().as_str().to_string();
                        let rest = cap.get(2).unwrap().as_str().to_string();
                        *merged.last_mut().unwrap() = format!("{} {}", last3.trim_end(), rubric.trim());
                        seg = rest.trim().to_string();
                    }
                }
            }
        }
        if anno_re().is_match(&seg).unwrap_or(false) && {
            let t = anno_re().replace_all(&seg, "").trim().to_string();
            t.is_empty()
        } && merged.last().map(|l| ends_double_danda_re().is_match(l).unwrap_or(false)).unwrap_or(false) {
            let last = merged.last_mut().unwrap(); last.push(' '); last.push_str(seg.trim()); continue;
        }
        if re_f(r"^(?:इति|ॐ)\s*[।॥]+$").is_match(seg.trim()).unwrap_or(false) && merged.last().map(|l| ends_double_danda_re().is_match(l).unwrap_or(false)).unwrap_or(false) {
            let last = merged.last_mut().unwrap(); last.push(' '); last.push_str(seg.trim()); continue;
        }
        if re_f(r"^\([^()\n।॥]{1,28}\)$").is_match(seg.trim()).unwrap_or(false) && merged.last().map(|l| numbered_double_danda_re().is_match(l).unwrap_or(false)).unwrap_or(false) {
            let last = merged.last_mut().unwrap(); last.push(' '); last.push_str(seg.trim()); continue;
        }
        if trail_num_ref_re().is_match(seg.trim()) && !merged.is_empty() {
            let last = merged.last_mut().unwrap(); last.push(' '); last.push_str(seg.trim()); continue;
        }
        if pure_ref_re().is_match(seg.trim()) {
            if let Some(last) = merged.last() {
                let has_dev = re_f(r"[\u0905-\u0939]").is_match(last).unwrap_or(false);
                if has_dev && pending_prefix.is_empty() && (ends_double_danda_re().is_match(last).unwrap_or(false) || seg.trim_start().starts_with('॥') || seg.trim_end().ends_with('॥')) {
                    let new_last = format!("{} {}", last.trim_end(), seg.trim());
                    *merged.last_mut().unwrap() = new_last; continue;
                }
            }
            if pending_prefix.is_empty() { pending_prefix = seg.trim().to_string(); } else { pending_prefix = format!("{} {}", pending_prefix, seg.trim()); }
            continue;
        }
        if !pending_prefix.is_empty() { seg = format!("{} {}", pending_prefix, seg); pending_prefix.clear(); }
        merged.push(seg);
    }
    if !pending_prefix.is_empty() {
        if let Some(last) = merged.last_mut() { last.push(' '); last.push_str(&pending_prefix); }
        else { merged.push(pending_prefix); }
    }
    merged
}

fn split_to_sentences_simple(text: &str) -> Vec<String> {
    // Use a simple rule: split on danda boundaries followed by whitespace/newline or end.
    // This approximates split_to_sentences for our use.
    let mut out: Vec<String> = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        buf.push(chars[i]);
        let ch = chars[i];
        if ch == '।' || ch == '॥' {
            // consume following danda/number/space markers that belong to same sentence
            let mut j = i+1;
            while j < chars.len() && (chars[j]=='।' || chars[j]=='॥' || chars[j]==' ' || chars[j]=='\t' || chars[j].is_ascii_digit() || ('०'..='९').contains(&chars[j]) || chars[j]=='(' || chars[j]==')' || chars[j]=='[' || chars[j]==']' || chars[j]=='.' || chars[j]=='-' || chars[j]=='–' || chars[j]=='—' || chars[j]=='ॐ' || chars[j]=='\n') {
                // but stop at newline+newline
                if chars[j]=='\n' {
                    // peek if double newline
                    if j+1 < chars.len() && chars[j+1]=='\n' { break; }
                }
                buf.push(chars[j]); j+=1;
            }
            let seg = buf.trim().to_string();
            if !seg.is_empty() { out.push(seg); }
            buf.clear();
            i = j;
            continue;
        }
        i += 1;
    }
    let tail = buf.trim().to_string();
    if !tail.is_empty() { out.push(tail); }
    if out.is_empty() && !text.trim().is_empty() { out.push(text.trim().to_string()); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_split_into_danda_segments_basic() {
        let segs = split_into_danda_segments("धर्मः अस्ति । अर्थः अस्ति ॥");
        assert!(segs.len() >= 2);
    }
    #[test]
    fn test_is_genuine_iti() {
        assert!(is_genuine_iti("इति उवाच"));
        assert!(!is_genuine_iti("उपैति"));
    }
}
