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
fn colophon_line_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"^(?:॥\s*)?(?:इति\s+[^\u0951\u0952\u1cd3\u1cd9।॥]{2,120}(?:संहिता|दशकः|अध्यायः|ऽ\s*ध्यायः|ोध्यायः|ऽध्याय\b|समाप्ता|समाप्तम्|समाप्तः)\s*[।॥\d०-९\s]*$|इत्यनुक्रमणिका[^\u0951\u0952\u1cd3\u1cd9]*(?:अध्यायः|ऽ\s*ध्यायः|ोध्यायः)|समाप्त(?:मिदं|ं\s+)[^\u0951\u0952\u1cd3\u1cd9]*(?:पुराणम्|पुराणं|महापुराणम्|महापुराणं))")) }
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

fn wiki_or_page_bracket_re() -> &'static FRegex { static R: OnceLock<FRegex>=OnceLock::new(); R.get_or_init(|| re_f(r"(?s)\[\[.*?\]\]|\[\^[^\]\n]+\]")) }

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
            let k = format!("§ANNO{}§", masks.len());
            masks.push((k.clone(), m.as_str().to_string()));
            out.push_str(&k);
            last = m.end();
        }
    }
    out.push_str(&masked[last..]); masked = out;

    // mask [[...]] (reconciler [[OLD|NEW]], page markers [[P...]], [[486]]) and [^...] footnote refs
    let mut brk_masks: Vec<(String,String)> = Vec::new();
    let mut out_brk = String::new();
    let mut last_brk = 0usize;
    for cap in wiki_or_page_bracket_re().captures_iter(&masked.clone()) {
        if let Ok(cap) = cap {
            let m = cap.get(0).unwrap();
            out_brk.push_str(&masked[last_brk..m.start()]);
            let k = format!("§BRK{}§", brk_masks.len());
            brk_masks.push((k.clone(), m.as_str().to_string()));
            out_brk.push_str(&k);
            last_brk = m.end();
        }
    }
    out_brk.push_str(&masked[last_brk..]); masked = out_brk;

    // mask GRETIL pada tags
    let mut padas: Vec<(String,String)> = Vec::new();
    let mut out2 = String::new();
    let mut last2 = 0usize;
    for cap in gretil_pada_tag_re().captures_iter(&masked.clone()) {
        if let Ok(cap) = cap {
            let m = cap.get(0).unwrap();
            out2.push_str(&masked[last2..m.start()]);
            let k = format!("§GPADA{}§", padas.len());
            padas.push((k.clone(), m.as_str().to_string()));
            out2.push_str(&k);
            last2 = m.end();
        }
    }
    out2.push_str(&masked[last2..]); masked = out2;

    masked = re_f(r"(?m)(^[ \t]*)॥(?=[ \t]*[\u0905-\u0939])").replace_all(&masked, "${1}§OPEN_DD§").to_string();
    // mask giant paren
    masked = re_f(r"\([^()]*\)").replace_all(&masked, |caps: &fancy_regex::Captures| {
        let span = caps.get(0).unwrap().as_str();
        if re_f(r"॥\s*[०-९0-9]+(?:\.[०-९0-9]+)?\s*॥").find_iter(span).count() >= 2 {
            format!("§OPEN_PAREN§{}§CLOSE_PAREN§", &span[1..span.len()-1])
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
            // check if we just ended a GPADA tag or paren closure
            if chars_it[i] == '§' || chars_it[i] == ')' {
                let tail: String = cur.chars().rev().take(12).collect::<String>().chars().rev().collect();
                let is_gpada = tail.contains("§GPADA") && cur.ends_with('§');
                let mut should_break = is_gpada;
                if !should_break && chars_it[i] == ')' {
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
        s = s.replace("§OPEN_DD§", "॥").replace("§OPEN_PAREN§", "(").replace("§CLOSE_PAREN§", ")");
        for (k,v) in &padas { s = s.replace(k, v); }
        for (k,v) in &brk_masks { s = s.replace(k, v); }
        for (k,v) in &masks { s = s.replace(k, v); }
        restored.push(s);
    }

    // glue logic
    let mut merged: Vec<String> = Vec::new();
    let mut pending_prefix = String::new();
    for mut seg in restored {
        if re_f(r"^(?:\*+|§BRK\d+§|\[\[[^\]]+\]\]|\[\^[^\]\n]+\])$").is_match(seg.trim()).unwrap_or(false) {
            if let Some(last) = merged.last_mut() {
                if seg.trim() == "*" || seg.trim() == "**" {
                    *last = format!("{}{}", last.trim_end(), seg.trim());
                } else {
                    *last = format!("{} {}", last.trim_end(), seg.trim());
                }
                continue;
            }
        }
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
            while j < chars.len() {
                let c = chars[j];
                if c=='।' || c=='॥' || c==' ' || c=='\t' || c.is_ascii_digit() || ('०'..='९').contains(&c) || c=='(' || c==')' || c=='[' || c==']' || c=='.' || c=='-' || c=='–' || c=='—' || c=='ॐ' || c=='*' {
                    buf.push(c); j += 1; continue;
                }
                if (c=='"' || c=='”' || c=='’' || c=='\'') && (j+1 >= chars.len() || chars[j+1].is_whitespace() || chars[j+1]=='*' || chars[j+1]=='§') {
                    buf.push(c); j += 1; continue;
                }
                if c=='§' {
                    // Consume trailing §BRK...§ / §FN...§ if rest of line has no prose (only spaces, *, quotes, or more §...§)
                    let mut k = j + 1;
                    while k < chars.len() && chars[k] != '§' && chars[k] != '\n' { k += 1; }
                    if k < chars.len() && chars[k] == '§' {
                        let mut p = k + 1;
                        let mut line_clean = true;
                        while p < chars.len() && chars[p] != '\n' {
                            let pc = chars[p];
                            if !(pc==' ' || pc=='\t' || pc=='*' || pc=='"' || pc=='”' || pc=='’' || pc=='\'' || pc=='§' || pc.is_ascii_alphanumeric()) {
                                line_clean = false; break;
                            }
                            p += 1;
                        }
                        if line_clean {
                            for idx in j..=k { buf.push(chars[idx]); }
                            j = k + 1; continue;
                        }
                    }
                    break;
                }
                if c=='\n' {
                    if j+1 < chars.len() && chars[j+1]=='\n' { break; }
                    buf.push(c); j += 1; continue;
                }
                break;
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

const YAD_FORMS_SLP: &[&str] = &[
    "yaH","yo","yas","yaS","yaz","yar","yO","ye","yam","yaM","yAn",
    "yena","yAByAm","yEH","yasmE","yeByaH","yasmAt","yasmAd","yasya",
    "yasmin","yezu","yat","yad","yAni","yA","yAm","yAM","yayA",
    "yasyE","yasyAH","yasyAm","yatra","yadA","yaTA","yadi","yAvat","yAvad",
];
const TAD_CORREL_SLP: &[&str] = &[
    "sa","saH","so","tO","te","tam","taM","tAn","tena","tasmE","teByaH",
    "tasmAt","tasmAd","tasya","tasmin","tezu","tat","tad","tAni","sA",
    "tAm","tAM","tayA","tasyE","tasyAH","tasyAm","tAH","tatra","tadA",
    "taTA","tarhi","tAvat","tato","tataH","tadvat","tadvad",
    "etad","etat","eza","ezaH","ezA","ete","etAni","etam","etasya","etasmin",
];
const YATHA_ADVERB_PREFIXES_SLP: &[&str] = &[
    "yaToddeS","yaTAvat","yaTAvad","yaTAviD","yaTASakt","yaTAkram",
    "yaTAkAl","yaTAsTAn","yaTApUrv","yaTAnyAy","yaTAsuK","yaTAyog",
    "yaTAlaB","yaTArT","yaTAsv","yaTAyogy","yaTAgat",
];
const QUOTE_OPENERS_SLP: &[&str] = &[
    "abravIt","ZbravIt","bravIt","uvAca","Aha","AhuH","vadati","vadanti",
    "brUyAt","apfcCat","prcCati",
];
const FINITE_VERB_EXACT_SLP: &[&str] = &[
    "asi","asmi","sTa","sTu","astu","santu","staH","stha","smasi","masi",
    "Bava","Bavatu","Bavantu","pAhi","muYca","gacCa","datta","yaja",
    "vada","brUhi","dehi","DeHi","SfRu","dfha","jahi","seDa","vaha",
    "syAt","syuH","AsIt","aBUt","acazwa","ajAnAt","vyajAnAt","karat",
    "akarat","agamat","stAt","mOk","dadAtu","dadAti","dadati","kurute",
    "vidma","vidmahe","cakruH","dadDuH","viDema","dASema","syAma","Bavema",
    "daDmaH","smaH","imaH","BavAmaH","yajAmaH",
];
const FINITE_VERB_ENDINGS_SLP: &[&str] = &[
    "mi","si","ti","te","anti","ante","mahe","Dve","Dvam",
    "ntu","sva","Ita","eta","uH","Imahi","Asam",
    "ntAm","yatAm","yAtAm","DatAm","etAm","ItAm","ema",
];

pub fn clean_slp_words(seg: &str) -> Vec<String> {
    let no_anno = anno_re().replace_all(seg, " ").to_string();
    let bare = sa::strip_accents(&no_anno).replace('_', " ");
    let slp = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(&bare);
    let cleaned = re_r(r"[^a-zA-Z'Z\-–\s]").replace_all(&slp, " ").to_string();
    re_r(r"[\s\-–]+")
        .split(&cleaned)
        .map(|w| w.trim_matches(|c| c == '-' || c == '–' || c == '\'' || c == 'Z').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

pub fn norm_correl_slp(word: &str) -> String {
    if YAD_FORMS_SLP.contains(&word) || TAD_CORREL_SLP.contains(&word) {
        return word.to_string();
    }
    let chars: Vec<char> = word.chars().collect();
    if chars.len() >= 3 {
        if let Some(&last) = chars.last() {
            if matches!(last, 's' | 'S' | 'z' | 'r') {
                let mut stem: String = chars[..chars.len() - 1].iter().collect();
                stem.push('H');
                return stem;
            }
        }
    }
    word.to_string()
}

pub fn is_finite_verb_word(word: &str) -> bool {
    let w = if let Some(stem) = word.strip_suffix('M') {
        format!("{stem}m")
    } else {
        word.to_string()
    };
    if FINITE_VERB_EXACT_SLP.contains(&w.as_str()) {
        return true;
    }
    w.len() >= 4
        && !matches!(w.as_str(), "kzemA" | "kzema" | "prema" | "nema")
        && FINITE_VERB_ENDINGS_SLP.iter().any(|e| w.ends_with(e))
}

fn is_self_contained_yad(seg: &str, words: &[String]) -> bool {
    let yad_idx = words.iter().take(2).position(|w| YAD_FORMS_SLP.contains(&norm_correl_slp(w).as_str()));
    let Some(yidx) = yad_idx else { return false; };
    if seg.contains(',') || seg.contains(';') {
        let after = if let Some((_, r)) = seg.split_once(',') { r } else { seg.split_once(';').map(|x| x.1).unwrap_or("") };
        let aw = clean_slp_words(after);
        if aw.iter().take(3).any(|w| TAD_CORREL_SLP.contains(&norm_correl_slp(w).as_str()) || w == "aTa") {
            return true;
        }
    }
    words.iter().skip(yidx + 2).any(|w| {
        TAD_CORREL_SLP.contains(&norm_correl_slp(w).as_str())
            || (w.len() >= 6 && (w.starts_with("tamez") || w.starts_with("tasmin")))
    })
}

pub fn is_prose_formula_seg(seg: &str) -> bool {
    let s = sa::strip_accents(seg.trim_start());
    if ["उपयामगृहीतो", "उपयाम-गृहीतो", "स्वाहा", "नमोऽस्तु रुद्रेभ्यो", "नमो ऽस्तु रुद्रेभ्यो", "तेभ्यो नमो"]
        .iter()
        .any(|op| s.starts_with(op))
    {
        return true;
    }
    s.starts_with("अथ ") && akshara_count(&s) <= 13
}

pub fn is_prose_yajus_pair(seg_a: &str, seg_b: &str) -> bool {
    if is_prose_formula_seg(seg_a) || is_prose_formula_seg(seg_b) {
        return true;
    }
    let va = akshara_count(seg_a);
    let vb = akshara_count(seg_b);
    if (21..=26).contains(&va) && (21..=26).contains(&vb) && va.abs_diff(vb) <= 2 {
        return false;
    }
    let sa = sa::strip_accents(seg_a.trim());
    let sb = sa::strip_accents(seg_b.trim());
    let wa: Vec<&str> = sa.split_whitespace().take(2).collect();
    let wb: Vec<&str> = sb.split_whitespace().take(2).collect();
    if !wa.is_empty() && wa == wb && wa.iter().map(|w| w.chars().count()).sum::<usize>() >= 5 {
        let combined = format!("{seg_a}{seg_b}");
        let has_accents = re_r(r"[\u0951\u0952\u1cd3\u1cd9]").is_match(&combined);
        if has_accents || sa.contains("स्वाहा") || sb.contains("स्वाहा") || !numbered_double_danda_re().is_match(seg_b.trim_end()).unwrap_or(false) {
            return true;
        }
    }
    false
}

fn strip_markup_for_metre(text: &str) -> String {
    let s = re_f(r"\[\[[^|\]]*\|([^\]]*)\]\]").replace_all(text, "$1").to_string();
    re_f(r"\[\[[^\]]*\]\]|\[\^[^\]]+\]|\*").replace_all(&s, "").to_string()
}

pub fn is_metrical_pair_core(seg_a: &str, seg_b: &str) -> bool {
    if is_speaker_line(seg_a) || is_speaker_line(seg_b) || is_prose_yajus_pair(seg_a, seg_b) {
        return false;
    }
    let clean_a = strip_markup_for_metre(seg_a);
    let clean_b = strip_markup_for_metre(seg_b);
    let va = akshara_count(&clean_a);
    let vb = akshara_count(&clean_b);
    if (14..=27).contains(&va) && (14..=27).contains(&vb) && va.abs_diff(vb) <= 4 {
        return true;
    }
    if (27..=46).contains(&va) && (27..=46).contains(&vb) && va.abs_diff(vb) <= 4 {
        if (seg_a.contains('\n') || seg_b.contains('\n') || numbered_double_danda_re().is_match(seg_b.trim_end()).unwrap_or(false))
            && !clean_a.contains(',') && !clean_a.contains(';') && !clean_b.contains(',') && !clean_b.contains(';')
        {
            return true;
        }
    }
    if ((14..=17).contains(&va) && (7..=9).contains(&vb)) || ((7..=9).contains(&va) && (14..=17).contains(&vb)) {
        return true;
    }
    if ((14..=17).contains(&va) && (10..=13).contains(&vb)) || ((10..=13).contains(&va) && (14..=17).contains(&vb)) {
        return true;
    }
    if ((13..=17).contains(&va) && (18..=25).contains(&vb)) || ((18..=25).contains(&va) && (13..=17).contains(&vb)) {
        return true;
    }
    false
}

pub fn re_is_metrical(seg_a: &str, seg_b: &str) -> bool {
    let va = akshara_count(seg_a);
    let vb = akshara_count(seg_b);
    (14..=26).contains(&va) && va.abs_diff(vb) <= 3
}

pub fn verse_chain_length(segments: &[String], start: usize) -> usize {
    let n = segments.len();
    if start + 2 >= n {
        return 0;
    }
    let mut counts: Vec<usize> = Vec::new();
    let mut j = start;
    while j < n && (j - start) < 4 {
        let seg = segments[j].trim();
        if is_speaker_line(seg) || is_prose_formula_seg(seg) || (j > start && is_prose_yajus_pair(&segments[j - 1], seg)) {
            return 0;
        }
        let c = akshara_count(seg);
        if !(6..=13).contains(&c) {
            return 0;
        }
        counts.push(c);
        if ends_double_danda_re().is_match(seg).unwrap_or(false) || (j + 1 < n && is_prose_formula_seg(&segments[j + 1])) {
            let sum_c: usize = counts.iter().sum();
            let min_c = counts.iter().copied().min().unwrap_or(1).max(1);
            let max_c = counts.iter().copied().max().unwrap_or(0);
            if counts.len() >= 3 && (20..=56).contains(&sum_c) && ((max_c as f64) / (min_c as f64)) <= 1.7 {
                return counts.len();
            }
            return 0;
        }
        if !seg.ends_with('।') {
            return 0;
        }
        j += 1;
    }
    0
}

#[derive(Clone, Debug)]
struct SegFeats {
    words: Vec<String>,
    is_speaker_line: bool,
    opens_yad: bool,
    opens_tad: bool,
    has_tad_any: bool,
    has_quote_open: bool,
    has_iti: bool,
    ends_absolutive: bool,
    has_finite_verb: bool,
    bare_purpose_or_atha: bool,
    ends_double_danda: bool,
    ends_numbered_double_danda: bool,
    ends_unnumbered_double_danda: bool,
    ends_single_danda: bool,
}

fn compute_seg_features(seg: &str, hyphenated_opt: Option<&str>) -> SegFeats {
    let is_speaker = is_speaker_line(seg);
    let words = if !is_speaker {
        if let Some(hyp) = hyphenated_opt {
            clean_slp_words(hyp)
        } else {
            clean_slp_words(seg)
        }
    } else {
        clean_slp_words(seg)
    };
    let norm_words: Vec<String> = words.iter().map(|w| norm_correl_slp(w)).collect();
    let mut has_supplied_verb = false;
    for cap in anno_re().captures_iter(seg) {
        if let Ok(cap) = cap {
            let body = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            for w in clean_slp_words(body) {
                if ["ti","te","ta","t","uH","ati","ate"].iter().any(|s| w.ends_with(s)) {
                    has_supplied_verb = true;
                    break;
                }
            }
        }
        if has_supplied_verb { break; }
    }
    let is_tadyatha = norm_words.len() >= 2
        && (norm_words[0] == "tad" || norm_words[0] == "tat")
        && norm_words[1] == "yaTA";
    let opens_yad_head = !norm_words.is_empty() && !is_tadyatha && (
        YAD_FORMS_SLP.contains(&norm_words[0].as_str())
        || (norm_words.len() > 1 && matches!(norm_words[0].as_str(), "sa"|"so"|"aTa"|"tad") && YAD_FORMS_SLP.contains(&norm_words[1].as_str()))
    );
    let has_yad_any = !is_tadyatha && words.iter().zip(norm_words.iter()).take(2).enumerate().any(|(idx, (w, nw))| {
        (YAD_FORMS_SLP.contains(&nw.as_str()) && !(idx == 1 && matches!(norm_words[0].as_str(), "tad"|"tat") && nw == "yaTA"))
        || (!YATHA_ADVERB_PREFIXES_SLP.iter().any(|p| w.starts_with(p))
            && ["yat","yad","yaTE","yadA","yatr","yas"].iter().any(|yp| w.starts_with(yp) && w.len() > yp.len() + 2))
    });
    let self_yad = is_self_contained_yad(seg, &words);
    let opens_tad = !norm_words.is_empty() && (
        TAD_CORREL_SLP.contains(&norm_words[0].as_str())
        || (norm_words.len() > 1 && norm_words[0] == "aTa" && TAD_CORREL_SLP.contains(&norm_words[1].as_str()))
    );
    let has_tad_any = norm_words.iter().any(|nw| TAD_CORREL_SLP.contains(&nw.as_str()));
    let has_quote_open = !is_speaker && words.iter().any(|w| QUOTE_OPENERS_SLP.iter().any(|qo| w.ends_with(qo) || w == qo));
    let has_iti = if is_speaker {
        false
    } else if is_genuine_iti(seg) {
        true
    } else {
        // Check precomputed hyphenated words if any
        hyphenated_opt.is_some() && words.iter().any(|w| w == "iti")
    };
    let ends_absolutive = words.last().map(|lw| {
        lw.len() >= 5 && lw != "tvA" && (lw.ends_with("tvA") || lw.ends_with("wA") || lw.ends_with("QvA")) && !has_supplied_verb
    }).unwrap_or(false);
    let has_finite_verb = has_supplied_verb || words.iter().any(|w| {
        is_finite_verb_word(w)
            || ((w.ends_with("At") || w.ends_with("Ad") || w.ends_with("It") || w.ends_with("Id"))
                && !matches!(w.as_str(), "tasmAt"|"yasmAt"|"asmAt"|"kasmAt"|"sAkzAt"|"paScAt"))
    });
    let bare_purpose_or_atha = !has_finite_verb
        && !words.iter().any(|w| w == "eva")
        && words.len() <= 4
        && !words.is_empty()
        && (words.last().map(|lw| lw.ends_with("yE") || lw.ends_with("tyE") || lw.ends_with("zwye") || lw.ends_with("zwyE")).unwrap_or(false)
            || words[0] == "aTa");
    let seg_s = seg.trim_end();
    let is_gretil_half = gretil_pada_half_re().is_match(seg_s).unwrap_or(false);
    let ends_dd = !is_gretil_half && ends_double_danda_re().is_match(seg_s).unwrap_or(false);
    let ends_num_dd = !is_gretil_half && numbered_double_danda_re().is_match(seg_s).unwrap_or(false);
    SegFeats {
        words,
        is_speaker_line: is_speaker,
        opens_yad: (opens_yad_head || has_yad_any) && !self_yad,
        opens_tad,
        has_tad_any,
        has_quote_open,
        has_iti,
        ends_absolutive,
        has_finite_verb,
        bare_purpose_or_atha,
        ends_double_danda: ends_dd,
        ends_numbered_double_danda: ends_num_dd,
        ends_unnumbered_double_danda: ends_dd && !ends_num_dd,
        ends_single_danda: is_gretil_half || seg_s.ends_with('।'),
    }
}

fn closes_cond_apodosis(feats: &[SegFeats], i: usize, segments: &[String]) -> bool {
    let n = feats.len();
    let (cur, nxt) = (&feats[i], &feats[i + 1]);
    if cur.has_finite_verb && !cur.opens_yad && nxt.opens_yad {
        return true;
    }
    if cur.has_finite_verb && !nxt.opens_tad && i > 0 && is_metrical_pair_core(&segments[i - 1], &segments[i]) {
        return true;
    }
    if !((nxt.opens_tad || nxt.has_tad_any) && nxt.has_finite_verb && !nxt.opens_yad) {
        return false;
    }
    if i + 2 < n && !feats[i + 2].opens_yad {
        if let Some(fw) = feats[i + 2].words.first() {
            if matches!(fw.as_str(), "sa" | "so" | "prA" | "pra") && !nxt.ends_numbered_double_danda {
                return false;
            }
        }
    }
    if i + 2 < n && nxt.ends_double_danda && !nxt.ends_numbered_double_danda && feats[i + 2].ends_double_danda && !feats[i + 2].opens_yad {
        return false;
    }
    true
}

fn apply_test1_metrical(
    segments: &[String],
    feats: &[SegFeats],
    merge_after: &mut [bool],
    verse_merge: &mut [bool],
    i: usize,
    uses_dd_halfverse: bool,
) -> Option<usize> {
    let n = segments.len();
    let nxt = &feats[i + 1];
    let is_half_delim = |f: &SegFeats| f.ends_single_danda || (uses_dd_halfverse && f.ends_unnumbered_double_danda);
    if nxt.is_speaker_line {
        return None;
    }
    let chain_len = if nxt.ends_single_danda { verse_chain_length(segments, i) } else { 0 };
    if chain_len >= 3 {
        for k in i..i + chain_len - 1 {
            merge_after[k] = true;
            verse_merge[k] = true;
        }
        return Some(i + chain_len - 1);
    }
    if !is_metrical_pair_core(&segments[i], &segments[i + 1]) {
        return None;
    }
    if nxt.ends_numbered_double_danda || (nxt.ends_double_danda && !uses_dd_halfverse) {
        merge_after[i] = true;
        verse_merge[i] = true;
        return Some(i + 1);
    }
    if is_half_delim(nxt) {
        if i + 2 >= n || feats[i + 2].is_speaker_line || is_prose_formula_seg(&segments[i + 2]) || !is_metrical_pair_core(&segments[i + 1], &segments[i + 2]) {
            merge_after[i] = true;
            verse_merge[i] = true;
            return Some(i + 1);
        }
        let mut j = i + 1;
        while j + 1 < n
            && is_half_delim(&feats[j])
            && !feats[j + 1].is_speaker_line
            && !is_prose_formula_seg(&segments[j + 1])
            && is_metrical_pair_core(&segments[j], &segments[j + 1])
        {
            j += 1;
            if j - i > 24 { break; }
        }
        let run_len = j - i + 1;
        let run_closed = feats[j].ends_numbered_double_danda
            || (feats[j].ends_double_danda && !uses_dd_halfverse)
            || (j + 1 < n && (feats[j + 1].is_speaker_line || is_prose_formula_seg(&segments[j + 1])))
            || (uses_dd_halfverse && j + 1 >= n)
            || (uses_dd_halfverse && j + 1 < n && !is_metrical_pair_core(&segments[j], &segments[j + 1]));
        if run_len == 3 && feats[j].ends_numbered_double_danda {
            merge_after[i] = true; verse_merge[i] = true;
            merge_after[i + 1] = true; verse_merge[i + 1] = true;
            return Some(i + 2);
        }
        if run_len == 4
            && feats[j].ends_numbered_double_danda
            && (i..i + 3).all(|k| feats[k].ends_single_danda && !feats[k].ends_double_danda)
            && !(i..i + 4).any(|k| re_r(r"[\u0951-\u0954\u1cd0-\u1cff]").is_match(&segments[k]) || segments[k].contains("स्वाहा"))
        {
            let ak4: Vec<usize> = (i..i + 4).map(|k| akshara_count(&segments[k])).collect();
            let min_ak = *ak4.iter().min().unwrap_or(&0);
            let max_ak = *ak4.iter().max().unwrap_or(&0);
            if max_ak - min_ak <= 3 && (min_ak >= 17 || (n == 4 && (11..=15).contains(&min_ak))) {
                for k in i..i + 3 {
                    merge_after[k] = true;
                    verse_merge[k] = true;
                }
                return Some(i + 3);
            }
        }
        if run_closed && (run_len % 2 == 0 || (run_len >= 5 && feats[j].ends_numbered_double_danda)) {
            merge_after[i] = true;
            verse_merge[i] = true;
            return Some(i + 1);
        }
    }
    None
}

pub fn group_units_merges(
    segments: &[String],
    hyphenated_segs: Option<&[Option<String>]>,
    allow_metrical_merge: bool,
) -> (Vec<bool>, Vec<bool>) {
    let n = segments.len();
    if n <= 1 {
        return (Vec::new(), Vec::new());
    }
    let accent_re = re_r(r"[\u0951-\u0954\u1cd0-\u1cff]");
    if allow_metrical_merge && n == 2
        && !accent_re.is_match(&format!("{}{}", segments[0], segments[1]))
        && !is_speaker_line(&segments[0]) && !is_speaker_line(&segments[1])
        && !numbered_double_danda_re().is_match(segments[0].trim_end()).unwrap_or(false)
        && numbered_double_danda_re().is_match(segments[1].trim_end()).unwrap_or(false)
        && (segments[0].trim_end().ends_with('।') || gretil_pada_half_re().is_match(segments[0].trim_end()).unwrap_or(false) || ends_double_danda_re().is_match(segments[0].trim_end()).unwrap_or(false))
        && is_metrical_pair_core(&segments[0], &segments[1])
    {
        return (vec![true], vec![true]);
    }

    let feats: Vec<SegFeats> = segments.iter().enumerate().map(|(idx, s)| {
        let hyp = hyphenated_segs.and_then(|h| h.get(idx).and_then(|o| o.as_deref()));
        compute_seg_features(s, hyp)
    }).collect();

    let mut merge_after = vec![false; n - 1];
    let mut verse_merge = vec![false; n - 1];

    let uses_dd_halfverse = allow_metrical_merge && (0..n - 1).any(|k| {
        feats[k].ends_unnumbered_double_danda
            && !feats[k].is_speaker_line
            && feats[k + 1].ends_numbered_double_danda
            && is_metrical_pair_core(&segments[k], &segments[k + 1])
    });

    let mut open_cond = false;
    let mut open_quote = false;
    let mut i = 0usize;
    while i < n - 1 {
        let cur = &feats[i];
        let nxt = &feats[i + 1];
        if cur.ends_numbered_double_danda {
            open_cond = false;
            open_quote = false;
            i += 1;
            continue;
        }
        if nxt.is_speaker_line {
            open_cond = false;
            open_quote = false;
            i += 1;
            continue;
        }
        if cur.is_speaker_line {
            merge_after[i] = true;
            verse_merge[i] = true;
            open_cond = false;
            open_quote = false;
            i += 1;
            continue;
        }
        let cur_half_delim = cur.ends_single_danda || (uses_dd_halfverse && cur.ends_unnumbered_double_danda);
        let already_verse_closed = i > 0 && verse_merge[i - 1] && !feats[i - 1].is_speaker_line;
        if allow_metrical_merge && cur_half_delim && !already_verse_closed && !open_cond && !open_quote {
            if let Some(next_i) = apply_test1_metrical(segments, &feats, &mut merge_after, &mut verse_merge, i, uses_dd_halfverse) {
                if (cur.opens_yad || feats[next_i].opens_yad) && !feats[next_i].has_finite_verb && !feats[next_i].ends_numbered_double_danda {
                    open_cond = true;
                }
                i = next_i;
                continue;
            }
        }
        if cur.opens_yad { open_cond = true; }
        if cur.has_quote_open && !cur.has_iti {
            open_quote = true;
        } else if cur.has_iti && !(cur.opens_yad && cur.has_quote_open) {
            open_quote = false;
        }
        let mut closed_cond_here = false;
        if open_cond {
            if cur.has_finite_verb && !cur.opens_yad && nxt.opens_yad {
                open_cond = false;
                closed_cond_here = true;
            } else if cur.has_finite_verb && !nxt.opens_tad && i > 0 && merge_after[i - 1] && is_metrical_pair_core(&segments[i - 1], &segments[i]) {
                verse_merge[i - 1] = true;
                open_cond = false;
                closed_cond_here = true;
            } else {
                merge_after[i] = true;
                if closes_cond_apodosis(&feats, i, segments) {
                    open_cond = false;
                }
                i += 1;
                continue;
            }
        }
        let already_yad_block = i > 0 && merge_after[i - 1] && feats[i - 1].opens_yad;
        let idx2 = (i + 2).min(n - 1);
        if !closed_cond_here && !already_yad_block
            && cur.words.last().map(|s| s.as_str()) != Some("svAhA")
            && nxt.opens_yad
            && (!nxt.has_finite_verb || cur.has_tad_any)
            && (i + 1 == n - 1 || !feats[idx2].opens_tad)
        {
            if !(cur_half_delim
                && (nxt.ends_single_danda || (uses_dd_halfverse && nxt.ends_unnumbered_double_danda))
                && is_metrical_pair_core(&segments[i], &segments[i + 1])
                && nxt.has_finite_verb)
            {
                merge_after[i] = true;
                i += 1;
                continue;
            }
        }
        if open_quote {
            merge_after[i] = true;
            if nxt.has_iti { open_quote = false; }
            i += 1;
            continue;
        }
        if cur.has_iti && nxt.has_quote_open && nxt.has_iti && nxt.words.len() <= 5 {
            merge_after[i] = true;
            i += 1;
            continue;
        }
        if cur.ends_absolutive || nxt.bare_purpose_or_atha {
            merge_after[i] = true;
        }
        i += 1;
    }

    (merge_after, verse_merge)
}

pub fn group_sense_unit_blocks(segments: &[String]) -> Vec<String> {
    if segments.is_empty() {
        return Vec::new();
    }
    let (merge_after, verse_merge) = group_units_merges(segments, None, true);
    let mut blocks = Vec::new();
    let mut cur = segments[0].clone();
    for i in 0..segments.len().saturating_sub(1) {
        if merge_after[i] {
            let sep = if verse_merge[i] { "\n" } else { " " };
            cur.push_str(sep);
            cur.push_str(&segments[i + 1]);
        } else {
            blocks.push(cur);
            cur = segments[i + 1].clone();
        }
    }
    blocks.push(cur);
    blocks
}

pub fn split_structural_lines(chunk: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut buf: Vec<String> = Vec::new();
    let flush = |buf: &mut Vec<String>, out: &mut Vec<(String, String)>| {
        if !buf.is_empty() {
            out.push(("text".to_string(), buf.join("\n")));
            buf.clear();
        }
    };
    let deva_re = re_r(r"[\u0900-\u097f]");
    let latin_re = re_r(r"[A-Za-z]");
    for raw_ln in chunk.split('\n') {
        let raw_ln = raw_ln.trim_end_matches('\r');
        let s = raw_ln.trim();
        if !s.is_empty() && s.starts_with('#') {
            flush(&mut buf, &mut out);
            out.push(("heading".to_string(), raw_ln.trim_end().to_string()));
        } else if !s.is_empty() && heading_line_re().is_match(s).unwrap_or(false) {
            flush(&mut buf, &mut out);
            let h_txt = s.trim_start_matches('#').trim();
            out.push(("heading".to_string(), format!("## {h_txt}")));
        } else if !s.is_empty() && (colophon_line_re().is_match(s).unwrap_or(false) || topic_heading_line_re().is_match(s).unwrap_or(false)) {
            flush(&mut buf, &mut out);
            out.push(("colophon".to_string(), s.to_string()));
        } else if !s.is_empty() && !deva_re.is_match(s) && latin_re.is_match(s) {
            flush(&mut buf, &mut out);
            out.push(("colophon".to_string(), s.to_string()));
        } else {
            buf.push(raw_ln.to_string());
        }
    }
    flush(&mut buf, &mut out);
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
    #[test]
    fn test_split_preserves_wiki_brackets_and_colophon_trailers() {
        let s1 = "कथम् [[त [तन्निवर्तनाभावः]|तन्-निवर्तनाभावः । यद् उक्तम्]] सर्वम् ।";
        let segs1 = split_into_danda_segments(s1);
        assert_eq!(segs1.len(), 1, "must not split on danda inside [[...|...]]: {:?}", segs1);
        let s2 = "**इति दुरूहशिक्षायां प्रथमाधिकार-भङ्गः ॥ १ ॥ [[P19]]** [^2_2]";
        let segs2 = split_into_danda_segments(s2);
        assert_eq!(segs2, vec![s2], "must keep trailing [[P19]]** [^2_2] attached: {:?}", segs2);
        let s3 = "वेदैः समं ॥ ११ ॥ +++(5)+++";
        let segs3 = split_into_danda_segments(s3);
        assert_eq!(segs3, vec![s3], "must keep trailing +++(5)+++ attached: {:?}", segs3);
    }

    #[test]
    fn test_wrap_bare_verse_gaps_to_clusters() {
        let src = "\
+++
title = \"०१\"
+++

## मङ्गलाचरणम्

नारदः---
[[P11]]
धर्मं वद महाभाग ।
[[P12]]
अथ सर्वं वदामि ते ॥ 1.1 ॥

इति श्रीपञ्चरात्रे प्रथमोऽध्यायः ॥
";
        let (out, stats) = wrap_bare_verse_gaps_to_clusters(src, &BareVerseOptions::default());
        assert_eq!(stats.bare_wrapped, 1);
        assert!(stats.balanced);
        assert_eq!(stats.vp_closed, 0);
        assert_eq!(stats.consec_sarvash_tikah, 0);
        assert!(stats.remaining_bare_danda_lines.is_empty(), "unexpected rem: {:?}", stats.remaining_bare_danda_lines);
        assert!(out.contains("[[P11]]"));
        assert!(out.contains("<details open><summary>विश्वास-प्रस्तुतिः - 1.1</summary>"));
        assert!(out.contains("<details><summary>सर्वाष् टीकाः</summary>"));
        assert!(out.contains("<details><summary>मूलम् - 1.1</summary>\n\nधर्मं वद महाभाग ।  \n[[P12]]"));
        let vp_part = out.split("<details><summary>सर्वाष् टीकाः</summary>").next().unwrap();
        assert!(!vp_part.contains("[[P12]]"));
        assert!(out.contains("## मङ्गलाचरणम्"));
        assert!(out.contains("नारदः---"));
        assert!(out.contains("इति श्रीपञ्चरात्रे प्रथमोऽध्यायः ॥"));
    }
}

#[derive(Clone, Debug)]
pub struct BareVerseOptions {
    pub speaker_re: String,
    pub colophon_re: String,
    pub mangala_re: String,
    pub extra_headings: Vec<String>,
    pub wrap_sarvash_tikah: bool,
    pub open_closed_vp: bool,
    pub strip_pages_from_vp: bool,
}

impl Default for BareVerseOptions {
    fn default() -> Self {
        Self {
            speaker_re: r"^(?:अहिर्बुध्न्यः|अहिर्बुधन्यः|नारदः|दुर्वासाः|भरद्वाजः|व्यास\s+उवाच|श्रीभगवानुवाच|भगवानुवाच|श्रीशिव\s+उवाच|ब्रह्मोवाच|मुनय\s+ऊचुः|इन्द्रः|ऋषयः|[\u0900-\u097f]{2,20}(?:\s+उवाच|\s+ऊचुः)?)\s*[-–—:]*$".to_string(),
            colophon_re: r"^(?:इति\s*श्री|इत्यहिर्बुध्न्य|आदितः\s*श्लोकाः|समाप्ता\s*चेयम|समाप्तोऽयं)".to_string(),
            mangala_re: r"^(?:ध्यातं\s+सकृ|सुदर्शनाख्यं\s+तद्|पायादपायात्|शुक्लाम्बरधरं)".to_string(),
            extra_headings: Vec::new(),
            wrap_sarvash_tikah: true,
            open_closed_vp: true,
            strip_pages_from_vp: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BareVerseStats {
    pub vp_opened: usize,
    pub bare_wrapped: usize,
    pub balanced: bool,
    pub vp_closed: usize,
    pub consec_sarvash_tikah: usize,
    pub remaining_bare_danda_lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum GapTokenKind {
    Blank,
    FnBlock,
    FnDef,
    Page,
    Raw,
    VerseLine,
}

fn bv_page_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| re_r(r"^\[\[[^\]]+\]\]$|^प्।\s*[०-९\d]+\)$"))
}
fn bv_sep_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| re_r(r"^[-_*.\s]{3,}$"))
}
fn bv_fn_def_re() -> &'static FRegex {
    static R: OnceLock<FRegex> = OnceLock::new();
    R.get_or_init(|| re_f(r"^\[\^[^\]]+\](?::|\.)|^\[\^[^\]]+\].*(?:\b[A-FJ]\b|All MSS|MSS|पुस्तके|omits|Omits)"))
}
fn bv_verse_num_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| re_r(r"॥\s*([0-9०-९]+(?:[-.][0-9०-९]+)?)\s*॥\s*$"))
}
fn bv_heading_end_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| re_r(
        r"(?:निरूपणम्|वर्णनम्|कथनम्|प्रदर्शनम्|प्रतिपादनम्|पपादनम्|प्रपञ्चनम्|सूचनम्|प्रकाशनम्|समर्थनम्|बोधनम्|परिगणनम्|निर्वचनम्|सङ्कीर्तनम्|कीर्तनम्|विवरणम्|विवेचनम्|व्याख्यानम्|अनुशासनम्|निवेदनम्|परिपालनम्|प्रशासनम्|अभिषेणनम्|वशीकरणम्|प्रसादनम्|अन्वेषणम्|प्रत्यानयनम्|अभ्यर्हणम्|विष्करणम्|विमोचनम्|सन्निधानम्|निराकरणम्|खण्डनम्|मण्डनम्|अधिष्ठानम्|संस्करणम्|निर्वर्तनम्|त्पत्तिः|सृष्टिः|लयः|परत्वम्|रूपत्वम्|स्वरूपम्|त्वम्|त्वं|त्वा|त्वे|ता|ताः|लक्षणम्|विभागः|प्रकारः|विधिः|निषेधः|प्रश्नः|उत्तरम्|फलम्|हेतुः|आदिः|नामानि|पर्यायाः|शब्दाः|भेदाः|चक्राणि|संज्ञा|स्थितिः|विवेकः|सङ्क्षेपः|संक्षेपः|उपोद्धातः|संशयः|दयः|आरम्भः|अप्ययः|द्भवः|सर्गः|द्वयम्|त्रयम्|चतुष्टयम्|पञ्चकम्|षट्कम्|अष्टकम्|भावः|प्राप्तिः|सिद्धिः|लाभः|निरासः|व्युदासः|प्रवृत्तिः|निवृत्तिः|अवस्थानम्|प्रवेशः|निर्गमनम्|गमनम्|आनयनम्|प्रदानम्|स्थापनम्|कल्पना|विनियोगः|ध्यानम्|स्मरणम्|पदेशः|प्रार्थना|स्तुतिः|संवादः|माहात्म्यम्|प्रभावः|परिमाणम्|निगमनम्|पसंहारः|समापनम्|अधिकारः|प्रतिज्ञा|परिहारः|संहारः|उद्धरणम्|प्रणयः|सन्धिः|महिमा|निर्माणम्|निर्णयः|स्थानम्|संख्या|अध्ययनम्|प्रकरणम्)(?:ः|म्|ं|ः\s*च|म्\s*च|ं\s*च|\s*च|।)?$"
    ))
}

fn bv_count_syllables(line: &str) -> usize {
    let cleaned = re_r(r"\[\^?\d+\]|\[\[\d+\]\]|\(\d+\)|[।॥\-–—,\.;:'\x22`\[\]\(\)]").replace_all(line, "");
    let slp = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(&cleaned);
    slp.bytes().filter(|b| matches!(b, b'a'|b'A'|b'i'|b'I'|b'u'|b'U'|b'f'|b'F'|b'x'|b'X'|b'e'|b'E'|b'o'|b'O')).count()
}

fn bv_is_topic_heading(ls: &str, is_top_gap: bool, speaker_re: &Regex, extra_headings: &[String]) -> bool {
    if ls.is_empty() { return false; }
    if extra_headings.iter().any(|h| h == ls) { return true; }
    if ls.starts_with('#') || speaker_re.is_match(ls) { return true; }
    if re_r(r"^[०-९\d]+\s*-\s*\S+").is_match(ls) { return true; }
    if is_top_gap && (ls.contains("ध्यायः") || ls.contains("संहिता") || ls.ends_with("परिशिष्टम्") || ls.starts_with("(१) सुदर्शन")) {
        return true;
    }
    if ls.contains('।') || ls.contains('॥') {
        return false;
    }
    let cleaned = re_r(r"\s*\([०-९\d]+\)\s*$").replace(ls, "").trim().to_string();
    if bv_heading_end_re().is_match(&cleaned) {
        return true;
    }
    if re_r(r"(?:च|एव|कार्यम्|अपि)$").is_match(&cleaned) && cleaned.split_whitespace().count() <= 6 {
        if ["त्वम्","वर्णन","कथन","निरूपण","प्रतिपादन","प्रदर्शन","उत्पत्ति","दर्शन","विधान","विभाग","अर्ह","अधिकार","कारि","प्रभाव"]
            .iter().any(|k| cleaned.contains(k))
        {
            return true;
        }
    }
    false
}

fn bv_make_cluster(lines: &[String], mangala_re: &Regex, opts: &BareVerseOptions) -> String {
    let mula_lines: Vec<String> = lines.iter().map(|l| l.trim_end().to_string()).collect();
    let vp_lines: Vec<String> = if opts.strip_pages_from_vp {
        lines.iter().filter(|l| !bv_page_re().is_match(l.trim())).map(|l| l.trim_end().to_string()).collect()
    } else {
        mula_lines.clone()
    };
    let fmt_lines = |ls_list: &[String]| -> String {
        let mut out = Vec::with_capacity(ls_list.len());
        for (idx, item) in ls_list.iter().enumerate() {
            let s = item.trim_end();
            if idx + 1 < ls_list.len() && !bv_page_re().is_match(s.trim()) && !s.trim().starts_with("[^") {
                out.push(format!("{s}  "));
            } else {
                out.push(s.to_string());
            }
        }
        out.join("\n")
    };
    let suffix = if vp_lines.first().map(|s| mangala_re.is_match(s.trim())).unwrap_or(false) {
        " - मङ्गलम्".to_string()
    } else if let Some(last_line) = vp_lines.last() {
        if let Some(caps) = bv_verse_num_re().captures(last_line.trim()) {
            format!(" - {}", caps.get(1).unwrap().as_str())
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let vp_body = fmt_lines(&vp_lines);
    let mula_body = fmt_lines(&mula_lines);
    if opts.wrap_sarvash_tikah {
        format!(
            "<details open><summary>विश्वास-प्रस्तुतिः{suffix}</summary>\n\n{vp_body}\n</details>\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n<details><summary>मूलम्{suffix}</summary>\n\n{mula_body}\n</details>\n\n</details>"
        )
    } else {
        format!(
            "<details open><summary>विश्वास-प्रस्तुतिः{suffix}</summary>\n\n{vp_body}\n</details>\n\n<details><summary>मूलम्{suffix}</summary>\n\n{mula_body}\n</details>"
        )
    }
}

fn bv_process_gap(gap_text: &str, is_top_gap: bool, is_first_gap: bool, opts: &BareVerseOptions) -> (String, usize) {
    let mut frontmatter = String::new();
    let mut body = gap_text;
    if is_first_gap && body.starts_with("+++") {
        if let Some(m) = re_r(r"(?s)\A\+\+\+.*?\+\+\+\n?").find(body) {
            frontmatter = m.as_str().to_string();
            body = &body[m.end()..];
        }
    }
    let speaker_re = re_r(&opts.speaker_re);
    let colophon_re = re_r(&opts.colophon_re);
    let mangala_re = re_r(&opts.mangala_re);
    let underscore_re = re_r(r"^_{4,}$");
    let raw_lines: Vec<String> = body.lines().map(|l| l.to_string()).collect();
    let mut tokens: Vec<(GapTokenKind, Vec<String>)> = Vec::new();
    let mut i = 0usize;
    let n = raw_lines.len();
    let mut in_colophon = false;

    while i < n {
        let line = &raw_lines[i];
        let ls = line.trim();
        if ls.is_empty() {
            tokens.push((GapTokenKind::Blank, vec![String::new()]));
            i += 1;
            continue;
        }
        if underscore_re.is_match(ls) {
            let mut fn_lines = vec![line.clone()];
            i += 1;
            while i < n && !underscore_re.is_match(raw_lines[i].trim()) {
                fn_lines.push(raw_lines[i].clone());
                i += 1;
            }
            if i < n {
                fn_lines.push(raw_lines[i].clone());
                i += 1;
            }
            tokens.push((GapTokenKind::FnBlock, fn_lines));
            continue;
        }
        if bv_fn_def_re().is_match(ls).unwrap_or(false) {
            tokens.push((GapTokenKind::FnDef, vec![line.clone()]));
            i += 1;
            continue;
        }
        if bv_page_re().is_match(ls) {
            tokens.push((GapTokenKind::Page, vec![ls.to_string()]));
            i += 1;
            continue;
        }
        if bv_sep_re().is_match(ls) {
            tokens.push((GapTokenKind::Raw, vec![line.clone()]));
            i += 1;
            continue;
        }
        if colophon_re.is_match(ls) {
            in_colophon = true;
            tokens.push((GapTokenKind::Raw, vec![line.clone()]));
            i += 1;
            continue;
        }
        if in_colophon {
            if ls.contains("ध्यायः") || ls.contains("सम्पूर्णम्") || ls.contains("समाप्तम्")
                || ls.contains("आदितः") || ls.contains("विषयविवेचनं") || ls.contains("नाम")
                || ls.ends_with('-') || ls.chars().count() > 80
                || ["प्रोक्त","वर्णन","निरूपण","प्रतिपिपादयिषया"].iter().any(|x| ls.contains(x))
            {
                tokens.push((GapTokenKind::Raw, vec![line.clone()]));
                i += 1;
                continue;
            }
            in_colophon = false;
        }
        if is_top_gap && tokens.len() < 8 && !mangala_re.is_match(ls)
            && (ls.contains("ध्यायः") || ls.contains("ध्यायो") || ls.contains("संहिता") || ls.ends_with("परिशिष्टम्"))
        {
            tokens.push((GapTokenKind::Raw, vec![line.clone()]));
            i += 1;
            continue;
        }
        if bv_is_topic_heading(ls, is_top_gap, &speaker_re, &opts.extra_headings) {
            tokens.push((GapTokenKind::Raw, vec![line.clone()]));
            i += 1;
            continue;
        }
        if !ls.contains('।') && !ls.contains('॥') {
            let mut p_start = i;
            while p_start > 0 {
                let ps = raw_lines[p_start - 1].trim();
                if ps.is_empty() || bv_page_re().is_match(ps) || speaker_re.is_match(ps) || ps.starts_with('#') {
                    break;
                }
                p_start -= 1;
            }
            let mut p_end = i;
            while p_end + 1 < n {
                let ns = raw_lines[p_end + 1].trim();
                if ns.is_empty() || bv_page_re().is_match(ns) || speaker_re.is_match(ns) || ns.starts_with('#') || underscore_re.is_match(ns) {
                    break;
                }
                p_end += 1;
            }
            if !(p_start..=p_end).any(|k| {
                let s = raw_lines[k].trim();
                s.contains('।') || s.contains('॥')
            }) {
                tokens.push((GapTokenKind::Raw, vec![line.clone()]));
                i += 1;
                continue;
            }
        }
        tokens.push((GapTokenKind::VerseLine, vec![ls.to_string()]));
        i += 1;
    }

    let mut out_chunks: Vec<String> = Vec::new();
    let mut wrapped_count = 0usize;
    let mut idx = 0usize;
    let nt = tokens.len();

    while idx < nt {
        if tokens[idx].0 != GapTokenKind::VerseLine {
            out_chunks.push(tokens[idx].1.join("\n"));
            idx += 1;
            continue;
        }
        let mut run_items: Vec<(GapTokenKind, Vec<String>)> = Vec::new();
        while idx < nt {
            let k = tokens[idx].0.clone();
            match k {
                GapTokenKind::VerseLine => {
                    run_items.push((GapTokenKind::VerseLine, tokens[idx].1.clone()));
                    idx += 1;
                }
                GapTokenKind::Blank => {
                    let mut j = idx;
                    while j < nt && tokens[j].0 == GapTokenKind::Blank { j += 1; }
                    if j < nt && tokens[j].0 == GapTokenKind::VerseLine {
                        let last_v = run_items.iter().rev().find(|x| x.0 == GapTokenKind::VerseLine).and_then(|x| x.1.last()).map(|s| s.trim()).unwrap_or("");
                        if last_v.contains('॥') { break; }
                        run_items.push((GapTokenKind::Blank, vec![String::new()]));
                        idx += 1;
                    } else if j < nt && matches!(tokens[j].0, GapTokenKind::Page | GapTokenKind::FnBlock | GapTokenKind::FnDef) {
                        let mut j2 = j;
                        while j2 < nt && matches!(tokens[j2].0, GapTokenKind::Page | GapTokenKind::FnBlock | GapTokenKind::FnDef | GapTokenKind::Blank) {
                            j2 += 1;
                        }
                        let last_v = run_items.iter().rev().find(|x| x.0 == GapTokenKind::VerseLine).and_then(|x| x.1.last()).map(|s| s.trim()).unwrap_or("");
                        if !last_v.contains('॥') && j2 < nt && tokens[j2].0 == GapTokenKind::VerseLine {
                            while idx < j2 {
                                run_items.push(tokens[idx].clone());
                                idx += 1;
                            }
                            continue;
                        }
                        break;
                    } else {
                        break;
                    }
                }
                GapTokenKind::Page | GapTokenKind::FnBlock | GapTokenKind::FnDef => {
                    let mut j2 = idx;
                    while j2 < nt && matches!(tokens[j2].0, GapTokenKind::Page | GapTokenKind::FnBlock | GapTokenKind::FnDef | GapTokenKind::Blank) {
                        j2 += 1;
                    }
                    let last_v = run_items.iter().rev().find(|x| x.0 == GapTokenKind::VerseLine).and_then(|x| x.1.last()).map(|s| s.trim()).unwrap_or("");
                    if !last_v.contains('॥') && j2 < nt && tokens[j2].0 == GapTokenKind::VerseLine {
                        while idx < j2 {
                            run_items.push(tokens[idx].clone());
                            idx += 1;
                        }
                        continue;
                    }
                    break;
                }
                GapTokenKind::Raw => break,
            }
        }

        let flat: Vec<(GapTokenKind, Vec<String>)> = run_items.into_iter().filter(|x| x.0 != GapTokenKind::Blank).collect();
        let mut stanzas: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        let mut cur_v: Vec<String> = Vec::new();
        let mut cur_notes: Vec<String> = Vec::new();
        let nf = flat.len();
        let mut fi = 0usize;
        while fi < nf {
            let (ref fk, ref fl) = flat[fi];
            match fk {
                GapTokenKind::VerseLine => {
                    cur_v.extend(fl.iter().cloned());
                    let ls = fl.last().map(|s| s.trim()).unwrap_or("");
                    if ls.contains('॥') {
                        if cur_v.len() == 1 {
                            let mut nxt_i = fi + 1;
                            while nxt_i < nf && flat[nxt_i].0 != GapTokenKind::VerseLine { nxt_i += 1; }
                            if nxt_i < nf {
                                let nl = flat[nxt_i].1.last().map(|s| s.trim()).unwrap_or("");
                                if !nl.contains('॥') && nl.contains('।') {
                                    let mut nxt2_i = nxt_i + 1;
                                    while nxt2_i < nf && flat[nxt2_i].0 != GapTokenKind::VerseLine { nxt2_i += 1; }
                                    if nxt2_i >= nf || !flat[nxt2_i].1.last().map(|s| s.trim()).unwrap_or("").contains('॥') {
                                        fi += 1;
                                        continue;
                                    }
                                }
                            }
                        }
                        stanzas.push((std::mem::take(&mut cur_v), std::mem::take(&mut cur_notes)));
                    } else if ls.contains('।') {
                        if ls.contains('ॐ') || bv_count_syllables(ls) > 25 || (cur_v.len() == 1 && cur_v[0].contains("अथ दिग्बन्धः")) {
                            stanzas.push((std::mem::take(&mut cur_v), std::mem::take(&mut cur_notes)));
                        } else if cur_v.len() >= 2 && cur_v[..cur_v.len() - 1].iter().any(|x| x.contains('॥')) {
                            stanzas.push((std::mem::take(&mut cur_v), std::mem::take(&mut cur_notes)));
                        }
                    } else if ls.contains("अथ दिग्बन्धः") && cur_v.len() > 1 {
                        let last_added = cur_v.pop().unwrap();
                        stanzas.push((std::mem::take(&mut cur_v), std::mem::take(&mut cur_notes)));
                        cur_v.push(last_added);
                    }
                }
                GapTokenKind::Page => {
                    if !cur_v.is_empty() {
                        cur_v.extend(fl.iter().cloned());
                    } else {
                        out_chunks.push(fl.join("\n"));
                    }
                }
                GapTokenKind::FnBlock | GapTokenKind::FnDef => {
                    if !cur_v.is_empty() {
                        cur_notes.push(fl.join("\n"));
                    } else {
                        out_chunks.push(fl.join("\n"));
                    }
                }
                _ => {}
            }
            fi += 1;
        }
        if !cur_v.is_empty() {
            stanzas.push((cur_v, cur_notes));
        }
        for (s_lines, s_notes) in stanzas {
            let has_danda = s_lines.iter().any(|x| x.contains('।') || x.contains('॥'));
            if !has_danda {
                out_chunks.extend(s_lines);
            } else {
                out_chunks.push(format!("\n{}\n", bv_make_cluster(&s_lines, &mangala_re, opts)));
                wrapped_count += 1;
            }
            for n_txt in s_notes {
                out_chunks.push(format!("\n{n_txt}\n"));
            }
        }
    }

    let assembled = re_r(r"\n{3,}").replace_all(&out_chunks.join("\n"), "\n\n").into_owned();
    (format!("{frontmatter}{assembled}"), wrapped_count)
}

/// Rustified core of `/tmp/opencode/fix_ahirbudhnya.py`:
/// wraps bare verse gaps into `विश्वास-प्रस्तुतिः` + (`सर्वाष् टीकाः` / `मूलम्`) clusters,
/// optionally opens closed `विश्वास-प्रस्तुतिः` blocks, and runs structural integrity audits.
pub fn wrap_bare_verse_gaps_to_clusters(content: &str, opts: &BareVerseOptions) -> (String, BareVerseStats) {
    let mut stats = BareVerseStats::default();
    let parts = md_curation::content_processor::details::common::split_details_and_gaps(content, true, false).unwrap_or_default();
    let mut new_parts: Vec<String> = Vec::new();
    let open_det_re = re_r(r"^<details\b([^>]*)>");

    for (pi, (blk_opt, chunk)) in parts.iter().enumerate() {
        if let Some(blk) = blk_opt {
            if opts.open_closed_vp && blk.title.contains("विश्वास-प्रस्तुति") && !blk.attrs.to_lowercase().contains("open") {
                stats.vp_opened += 1;
                let fixed = open_det_re.replace(&blk.raw, "<details open$1>").into_owned();
                new_parts.push(fixed);
            } else {
                new_parts.push(blk.raw.clone());
            }
        } else {
            let (new_gap, wcount) = bv_process_gap(chunk, pi == 0, pi == 0, opts);
            stats.bare_wrapped += wcount;
            new_parts.push(new_gap);
        }
    }

    let joined = new_parts.iter().map(|p| p.trim_matches('\n')).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n");
    let result = format!("{}\n", re_r(r"\n{3,}").replace_all(&joined, "\n\n").trim_end());

    stats.balanced = md_curation::content_processor::details::common::has_balanced_details(&result, false);
    let top = md_curation::content_processor::details::common::parse_details(&result, None, true, false, false, false).unwrap_or_default();
    stats.vp_closed = top.iter().filter(|d| d.title.contains("विश्वास-प्रस्तुति") && !d.attrs.to_lowercase().contains("open")).count();
    stats.consec_sarvash_tikah = top.windows(2).filter(|w| w[0].title == "सर्वाष् टीकाः" && w[1].title == "सर्वाष् टीकाः").count();

    let colophon_re = re_r(&opts.colophon_re);
    let underscore_re = re_r(r"^_{4,}$");
    let parts_after = md_curation::content_processor::details::common::split_details_and_gaps(&result, true, false).unwrap_or_default();
    for (gi, (blk_opt, chunk)) in parts_after.iter().enumerate() {
        if blk_opt.is_some() { continue; }
        let mut s = chunk.as_str();
        if gi == 0 && s.starts_with("+++") {
            if let Some(m) = re_r(r"(?s)\A\+\+\+.*?\+\+\+\n?").find(s) {
                s = &s[m.end()..];
            }
        }
        let mut in_fn = false;
        for ln in s.lines() {
            let ls = ln.trim();
            if underscore_re.is_match(ls) { in_fn = !in_fn; continue; }
            if in_fn || ls.is_empty() || ls.starts_with('#') || bv_fn_def_re().is_match(ls).unwrap_or(false) || bv_page_re().is_match(ls) {
                continue;
            }
            if colophon_re.is_match(ls) || ls.contains("ध्यायः") || ls.contains("सम्पूर्णम्") || ls.contains("समाप्तम्") {
                continue;
            }
            if (ls.contains('।') || ls.contains('॥')) && !opts.extra_headings.iter().any(|h| h == ls) {
                stats.remaining_bare_danda_lines.push(ls.to_string());
            }
        }
    }

    (result, stats)
}
