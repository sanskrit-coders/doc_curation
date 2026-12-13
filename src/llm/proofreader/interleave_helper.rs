//! Port of pure parts of `doc_curation.llm.proofreader.interleave_helper`.
//! LLM orchestration (`interleave_source_into_markdown`) and fixer-backed
//! normalization stay in Python glue.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

use md_curation::content_processor::details::common as md_details;
use md_curation::content_processor::section_helper;

use super::interleave_aligner;

fn re_f(p: &str) -> FRegex { FRegex::new(p).unwrap() }
fn re_r(p: &str) -> Regex { Regex::new(p).unwrap() }

pub const VALID_ROLES: &[&str] = &[
    "viniyoga", "avatarika", "translation", "tika", "note", "viniyoga_sangraha", "heading",
];

pub fn split_quote_safe_segments(text: &str) -> Vec<String> {
    if text.trim().is_empty() { return Vec::new(); }
    let mut segments: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut paren_depth: i32 = 0;
    let mut in_dquote = false;
    let mut in_squote = false;
    let mut in_plus = false;
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i: usize = 0;
    while i < n {
        if i + 2 < n && chars[i] == '+' && chars[i+1] == '+' && chars[i+2] == '+' {
            in_plus = !in_plus;
            buf.push_str("+++");
            i += 3;
            continue;
        }
        let ch = chars[i];
        buf.push(ch);
        if !in_plus {
            if ch == '"' && (i == 0 || chars[i-1] != '\\') {
                in_dquote = !in_dquote;
            } else if !in_dquote {
                if ch == '\'' && !(i > 0 && chars[i-1].is_ascii_alphabetic()) {
                    // look ahead up to 140 chars for closing quote
                    let mut found_close = in_squote;
                    if !in_squote {
                        let end = (i+1+140).min(n);
                        for j in (i+1)..end { if chars[j] == '\'' { found_close = true; break; } }
                    }
                    if in_squote || found_close {
                        in_squote = !in_squote;
                    }
                } else if !in_squote {
                    if ch == '(' || ch == '[' || ch == '“' || ch == '‘' { paren_depth += 1; }
                    else if (ch == ')' || ch == ']' || ch == '”' || ch == '’') && paren_depth > 0 { paren_depth -= 1; }
                }
            }
        }

        if !in_plus && !in_dquote && !in_squote && paren_depth == 0 {
            if ch == '\n' && i + 1 < n && chars[i+1] == '\n' {
                let seg = buf.trim().to_string();
                if !seg.is_empty() { segments.push(seg); }
                buf.clear();
                while i + 1 < n && (chars[i+1] == '\n' || chars[i+1] == '\r' || chars[i+1] == ' ') { i += 1; }
            } else if ch == '।' || ch == '॥' || ((ch == '.' || ch == '!' || ch == '?') && i + 1 < n && chars[i+1].is_whitespace()) {
                // consume trailing danda/number markers
                while i + 1 < n {
                    let nc = chars[i+1];
                    if nc == '।' || nc == '॥' || nc == '*' || nc.is_ascii_digit() || ('०'..='९').contains(&nc) { i += 1; buf.push(chars[i]); }
                    else { break; }
                }
                let seg = buf.trim().to_string();
                if !seg.is_empty() { segments.push(seg); }
                buf.clear();
            }
        }
        i += 1;
    }
    let tail = buf.trim().to_string();
    if !tail.is_empty() { segments.push(tail); }
    segments
}

pub fn sanitize_details_footnotes(text: &str) -> String {
    re_f(r"\[\^([^\]]+)\]").replace_all(text, "[$1]").to_string()
}

pub fn join_prose_segments(segments: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    for seg in segments {
        let s = seg.trim();
        if s.is_empty() { continue; }
        if out.is_empty() {
            out.push(s.to_string());
        } else {
            let prev = out.last().unwrap().clone();
            let prev_trim = prev.trim_end();
            let last_char = prev_trim.chars().last().unwrap_or(' ');
            let punct_end = matches!(last_char, '।'|'॥'|'?'|'!'|'\''|'’'|'”'|')');
            if punct_end {
                out.push(format!("  \n{}", s));
            } else {
                out.push(format!(" {}", s));
            }
        }
    }
    // But we built as separate tokens; need to join properly
    // Rebuild
    let mut result = String::new();
    for seg in segments {
        let s = seg.trim();
        if s.is_empty() { continue; }
        if result.is_empty() {
            result.push_str(s);
        } else {
            let last_char = result.trim_end().chars().last().unwrap_or(' ');
            let punct_end = matches!(last_char, '।'|'॥'|'?'|'!'|'\''|'’'|'”'|')');
            if punct_end { result.push_str("  \n"); result.push_str(s); }
            else { result.push(' '); result.push_str(s); }
        }
    }
    result
}

/// Pure portion of normalize_bhashya_prose (no fixer). Python shell can apply fixer first/around.
pub fn normalize_bhashya_prose_core(text: &str, drop_line_pattern: Option<&str>) -> String {
    if text.trim().is_empty() { return String::new(); }
    let s = re_f(r"॥\s*\n+\s*([०-९0-9]+\s*॥)").replace_all(text, "॥ $1").to_string();
    let s = sanitize_details_footnotes(&s);
    let drop_re = drop_line_pattern.map(|p| Regex::new(p).ok()).flatten();

    let mut out_paras: Vec<String> = Vec::new();
    let chunks: Vec<&str> = re_f(r"\n\s*\n+").split(&s).map(|x| x.unwrap_or("")).collect();
    for raw_p in chunks {
        let p = raw_p.trim();
        if p.is_empty() { continue; }
        let mut lines: Vec<String> = p.lines().map(|ln| ln.trim_end().to_string()).filter(|ln| !ln.trim().is_empty()).collect();
        if let Some(ref dr) = drop_re {
            lines = lines.into_iter().filter(|ln| {
                let t = ln.trim_start_matches("> ").to_string();
                !dr.is_match(&t)
            }).collect();
        }
        if lines.is_empty() { continue; }
        let first = lines[0].clone();
        let is_bq = lines.iter().all(|ln| ln.trim_start().starts_with('>'));
        if !out_paras.is_empty() {
            let prev = out_paras.last().unwrap().clone();
            let prev_is_bq = prev.lines().all(|ln| ln.trim_start().starts_with('>'));
            let joined_first = lines.join(" ");
            if re_f(r"^इति\s*[।॥]?\s*$").is_match(&joined_first).unwrap_or(false) {
                if prev_is_bq {
                    out_paras.push(lines.join("  \n"));
                } else {
                    let new_prev = format!("{}  \n{}", prev.trim_end(), lines.join("  \n"));
                    *out_paras.last_mut().unwrap() = new_prev;
                }
                continue;
            }
            let prev_last = prev.lines().last().unwrap_or("").trim_end().to_string();
            let prev_last_ends = prev_last.ends_with('—') || prev_last.ends_with('–') || prev_last.ends_with(':');
            let prev_last_punct = prev_last.ends_with('।') || prev_last.ends_with('॥') || prev_last.ends_with('?') || prev_last.ends_with('!') || prev_last.ends_with('"') || prev_last.ends_with('”') || prev_last.ends_with('’');
            let starts_special = re_f(r"^(?:इति|ततः|तत्र|तथा|अथ|एवं|यथा|किञ्च|अतश्|यस्मात्|तस्मात्|अपि|च)(?=\s|$)").is_match(&first).unwrap_or(false);
            let starts_block = first.starts_with("कल्पः") || first.starts_with("पाठ") || first.starts_with("अथ ") || first.starts_with('>');
            if !is_bq && !prev_is_bq && !prev_last_ends && (!prev_last_punct || starts_special) && !starts_block {
                let sep = if prev_last.ends_with("  ") { "\n" } else { "  \n" };
                let new_prev = format!("{}{}{}", prev, sep, lines.join("  \n"));
                *out_paras.last_mut().unwrap() = new_prev;
                continue;
            }
        }
        out_paras.push(lines.join("  \n"));
    }

    let mut final_paras: Vec<String> = Vec::new();
    for p in out_paras {
        let lines: Vec<String> = p.lines().map(|ln| ln.trim_end().to_string()).filter(|ln| !ln.trim().is_empty()).collect();
        if lines.len() > 1 {
            let mut out = String::new();
            for (i, ln) in lines.iter().enumerate() {
                if i + 1 < lines.len() { out.push_str(ln); out.push_str("  \n"); }
                else { out.push_str(ln); }
            }
            final_paras.push(out);
        } else if lines.len() == 1 {
            final_paras.push(lines[0].clone());
        }
    }
    final_paras.join("\n\n").trim().to_string()
}

pub fn parse_interleave_json(raw_reply: &str, num_cores: usize, num_segments: usize) -> Result<(Vec<(usize,usize,String)>, usize), String> {
    let cleaned = re_f(r"(?s)^\s*<think>.*?</think>\s*").replace(raw_reply, "").to_string();
    let cleaned = re_f(r"^\s*```(?:json)?\s*|\s*```\s*$").replace_all(cleaned.trim(), "").to_string();
    let data: serde_json::Value = serde_json::from_str(&cleaned).map_err(|e| e.to_string())?;
    let unmatched_from = data.get("unmatched_from").and_then(|v| v.as_u64()).unwrap_or(num_segments as u64) as usize;
    if unmatched_from > num_segments { return Err(format!("unmatched_from={} out of [0, {}]", unmatched_from, num_segments)); }
    let mut validated: Vec<(usize,usize,String)> = Vec::new();
    let mut seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
    if let Some(arr) = data.get("assignments").and_then(|v| v.as_array()) {
        for item in arr {
            let seg_idx = item.get("seg").and_then(|v| v.as_u64()).ok_or("seg missing")? as usize;
            let core_idx = item.get("core").and_then(|v| v.as_u64()).ok_or("core missing")? as usize;
            let role = item.get("role").and_then(|v| v.as_str()).ok_or("role missing")?.trim().to_string();
            if seg_idx >= unmatched_from { return Err(format!("seg={} out of [0, {})", seg_idx, unmatched_from)); }
            if seen.contains(&seg_idx) { return Err(format!("duplicate seg={}", seg_idx)); }
            if core_idx >= num_cores { return Err(format!("core={} out of [0, {})", core_idx, num_cores)); }
            if !VALID_ROLES.contains(&role.as_str()) { return Err(format!("invalid role={:?}", role)); }
            seen.insert(seg_idx);
            validated.push((seg_idx, core_idx, role));
        }
    }
    validated.sort_by_key(|x| x.0);
    Ok((validated, unmatched_from))
}

pub fn summary_for_role(author_label: &str, role: &str, is_sanskrit_commentary: bool, role_labels: Option<&HashMap<String,String>>) -> String {
    if let Some(map) = role_labels { if let Some(v) = map.get(role) { return v.clone(); } }
    let base = re_f(r"-(?:टीका|भाष्यम्)$").replace(author_label, "").trim().to_string();
    match role {
        "viniyoga" => {
            if base == "भट्टभास्करः" || base == "भट्टभास्कर" { return "भास्करोक्त-विनियोगः".to_string(); }
            if base == "सायणः" || base == "सायण" { return "सायणोक्त-विनियोगः".to_string(); }
            format!("{} - विनियोगः", base)
        }
        "avatarika" => format!("{} - अवतारिका", base),
        "note" => format!("{} - Note", base),
        "viniyoga_sangraha" => "विनियोगसङ्ग्रहः".to_string(),
        "translation" => base,
        "tika" => {
            let ends = ["टीका","भाष्यम्","प्रस्तुतिः","टिप्पनी","प्रकाशिका","(सं)"];
            if is_sanskrit_commentary && !ends.iter().any(|e| author_label.ends_with(e)) {
                format!("{}-टीका", base.trim_end_matches('ः'))
            } else {
                author_label.to_string()
            }
        }
        _ => author_label.to_string(),
    }
}

pub fn format_interleave_prompt(cores: &[String], segments: &[String], upcoming_cores: Option<&[String]>, author_label: &str, is_sarvash_tikah: bool, include_hints: bool) -> String {
    let core_lines = cores.iter().enumerate().map(|(idx,c)| format!("[CORE {}] {}", idx, re_f(r"\s+").replace_all(c.trim(), " "))).collect::<Vec<_>>().join("\n");
    let upcoming = upcoming_cores.unwrap_or(&[]);
    let mut up_block = String::new();
    if !upcoming.is_empty() {
        let up_lines = upcoming.iter().enumerate().map(|(idx,c)| format!("[UPCOMING {}] {}", idx, re_f(r"\s+").replace_all(c.trim(), " "))).collect::<Vec<_>>().join("\n");
        up_block = format!("UPCOMING CORES (read-only lookahead — set unmatched_from at the first segment belonging to these):\n{}\n\n", up_lines);
    }
    let mut hints_by_seg: HashMap<usize,String> = HashMap::new();
    if include_hints && !cores.is_empty() && !segments.is_empty() {
        let dp = interleave_aligner::align_commentary_segments(cores, segments, if upcoming.is_empty(){None}else{Some(upcoming)}, is_sarvash_tikah);
        for h in dp.hints {
            let tag = if h.score >= 3.0 && !h.witness.is_empty() {
                let w: String = h.witness.chars().take(24).collect();
                format!("{{cue: {} via '{}', role={}}} ", h.best_target, w, h.role_hint)
            } else {
                format!("{{cue: cont, role={}}} ", h.role_hint)
            };
            hints_by_seg.insert(h.seg, tag);
        }
    }
    let seg_lines = segments.iter().enumerate().map(|(idx,s)| format!("[SEG {}] {}{}", idx, hints_by_seg.get(&idx).cloned().unwrap_or_default(), s)).collect::<Vec<_>>().join("\n");
    let ctx = if is_sarvash_tikah { "sarvASh_TIkAH (intrinsic mantra-only file: no viniyoga blocks allowed inside)" } else { "sarva-prastutiH" };
    format!(
        "AUTHOR / SOURCE LABEL: {}\nTARGET FILE TYPE: {}\nTOTAL CORES: {} (indices 0..{})\nTOTAL SEGMENTS: {} (indices 0..{})\n\nCORE MULA BLOCKS:\n{}\n\n{}SOURCE SEGMENTS:\n{}",
        author_label, ctx, cores.len(), if cores.is_empty(){0}else{cores.len()-1}, segments.len(), if segments.is_empty(){0}else{segments.len()-1}, core_lines, up_block, seg_lines
    )
}

pub fn annotate_translation_matcher_prompt(prompt_text: &str) -> String {
    if !prompt_text.contains("TRANSLATION WORDS:\n") || prompt_text.contains("TRANSLATION WORDS (pre-indexed") { return prompt_text.to_string(); }
    let mut updated = re_f(r"The translation is one unsplit text — split it yourself by regex \\s[^\n]*")
        .replace(prompt_text, "Each translation word below is ALREADY pre-indexed with its exact 0-based tag [0], [1], ... — do NOT re-split or recount; copy the exact [i] integer standing immediately before the first word of each core's English rendering.")
        .to_string();
    let parsed = super::translation_aligner::parse_translation_matcher_prompt(&updated);
    let re = re_f(r"(?s)(TRANSLATION WORDS:\n)(.*?)(\n\n(?:UPCOMING CORES|Reply with ONLY this JSON))");
    let caps = re.captures(&updated).ok().flatten();
    if let Some(caps) = caps {
        let words: Vec<String> = caps.get(2).unwrap().as_str().split_whitespace().map(|s| s.to_string()).collect();
        let n = words.len();
        let mut parts: Vec<String> = Vec::new();
        let conj_starts = ["or","and","nor","but","yet","for","so","where","when","which","who","that","as"];
        let mut cands: HashMap<usize,f64> = HashMap::new();
        cands.insert(0,3.0); cands.insert(n,2.5);
        for i in 1..n {
            let prev = &words[i-1];
            let cur = &words[i];
            let cur_low = cur.trim_start_matches(|c| c=='('||c=='\''||c=='"'||c=='“'||c=='‘'||c=='-'||c=='–'||c=='—').to_lowercase();
            let prev_end = |suf: &str| prev.ends_with(suf);
            if cur.starts_with("--") || cur.starts_with('—') || cur.starts_with('–') { cands.insert(i,3.2); }
            else if [".", "?", "!", ".'", "\".", "'.", "\".", ").", "?'", "?\"", "'?", "\"?"].iter().any(|s| prev_end(s)) { cands.insert(i,2.6); }
            else if [";", ":", ";'", ":'", "';", "\";", "':", "\":"].iter().any(|s| prev_end(s)) { cands.insert(i,1.8); }
            else if prev.to_lowercase()=="&c." || prev.to_lowercase()=="etc." || prev.to_lowercase()=="&c.," { cands.insert(i,2.0); }
            else if [",", ",'", ",\"", "',", "\",", "),"].iter().any(|s| prev_end(s)) || cur.starts_with('\'') || cur.starts_with('"') || cur.starts_with('‘') || cur.starts_with('“') || cur.starts_with('(') { cands.insert(i,0.8); }
            else if conj_starts.contains(&cur_low.as_str()) { cands.insert(i,0.6); }
        }
        for (idx,w) in words.iter().enumerate() {
            let sep = if idx>0 && *cands.get(&idx).unwrap_or(&0.0) >= 1.8 { "\n" } else if idx>0 { " " } else { "" };
            parts.push(format!("{}[{}] {}", sep, idx, w));
        }
        let mut hint_block = String::new();
        if let Some((c_start, cores, en_words, upcoming)) = parsed {
            if !cores.is_empty() {
                let dp = super::translation_aligner::align_cores_to_translation_dp(&cores, &en_words, c_start, Some(&upcoming));
                let dp_json = serde_json::to_string(&dp).unwrap_or_else(|_| "{}".to_string());
                hint_block = format!("\n\nBILINGUAL ANCHOR PRIOR (heuristic starting estimate — refine semantically where needed):\n{}", dp_json);
            }
        }
        let hdr = "TRANSLATION WORDS (pre-indexed 0-based [i] tags — use these [i] integers directly in \"starts\" and \"next_en\"):\n";
        let replacement = format!("{}{}{}{}", hdr, parts.join(""), hint_block, caps.get(3).unwrap().as_str());
        updated = format!("{}{}{}", &updated[..caps.get(0).unwrap().start()], replacement, &updated[caps.get(0).unwrap().end()..]);
    }
    updated
}

/// Parse host Markdown into (preamble, clusters, postamble, core_mula_bodies).
pub fn parse_markdown_clusters(md_text: &str) -> (String, Vec<HashMap<String,String>>, String, Vec<String>) {
    let matches = md_details::parse_details(md_text, None, false, false, false, false).unwrap_or_default();
    let mula_indices: Vec<usize> = matches.iter().enumerate().filter(|(_,m)| m.title.starts_with("मूलम्")).map(|(i,_)| i).collect();
    if mula_indices.is_empty() { return (md_text.to_string(), Vec::new(), String::new(), Vec::new()); }
    let first_start = matches[0].start;
    let chars: Vec<char> = md_text.chars().collect();
    let slice = |s:usize,e:usize| -> String { chars.get(s.min(chars.len())..e.min(chars.len())).unwrap_or(&[]).iter().collect() };
    let preamble = slice(0, first_start);
    let mut clusters: Vec<HashMap<String,String>> = Vec::new();
    let mut mula_bodies: Vec<String> = Vec::new();

    fn is_upper_layer(title:&str) -> bool {
        let t = title.trim();
        t.starts_with("विश्वास-प्रस्तुतिः") || t.ends_with("विनियोगः") || t.ends_with("अवतारिका") || t.ends_with("- Note")
            || !["टीका","भाष्य","प्रकाशिका","पद-पाठः","विनियोगसङ्ग्रहः"].iter().any(|k| t.contains(k))
    }

    let mut group_starts: Vec<usize> = vec![0];
    for k in 0..(mula_indices.len().saturating_sub(1)) {
        let mi = mula_indices[k];
        let nxt_mi = mula_indices[k+1];
        let mut split_at = nxt_mi;
        for j in (mi+1)..nxt_mi {
            let be = matches[j-1].end;
            let bs = matches[j].start;
            let between_txt = slice(be, bs);
            let has_heading = section_helper::find_headings(&between_txt, 1, 6, false, false, false, false, true).map(|v| !v.is_empty()).unwrap_or(false);
            if has_heading || is_upper_layer(&matches[j].title) { split_at = j; break; }
        }
        group_starts.push(split_at);
    }
    group_starts.push(matches.len());

    for (k, &mi) in mula_indices.iter().enumerate() {
        let g0 = group_starts[k];
        let g1 = group_starts[k+1];
        let pre_lead = if g0>0 { slice(matches[g0-1].end, matches[g0].start).trim().to_string() } else { String::new() };
        let vp_idx = (g0..mi).find(|&j| matches[j].title.starts_with("विश्वास-प्रस्तुतिः"));
        let (pre_part, vp_and_mid) = if let Some(vp_idx) = vp_idx {
            let pre_end = matches[vp_idx].start;
            let pre_part = if vp_idx > g0 {
                let mid = slice(matches[g0].start, pre_end).trim().to_string();
                if pre_lead.is_empty() { mid } else { format!("{}\n\n{}", pre_lead, mid) }
            } else { pre_lead };
            let vp_and_mid = slice(matches[vp_idx].start, matches[mi].start).trim().to_string();
            (pre_part, vp_and_mid)
        } else {
            let pre_part = if mi > g0 {
                let mid = slice(matches[g0].start, matches[mi].start).trim().to_string();
                if pre_lead.is_empty() { mid } else { format!("{}\n\n{}", pre_lead, mid) }
            } else { pre_lead };
            (pre_part, String::new())
        };
        let mula_raw = matches[mi].raw.clone();
        let post_part = if g1-1 > mi { slice(matches[mi].end, matches[g1-1].end).trim().to_string() } else { String::new() };
        let mut cl: HashMap<String,String> = HashMap::new();
        cl.insert("pre".to_string(), pre_part);
        cl.insert("vp".to_string(), vp_and_mid);
        cl.insert("mula".to_string(), mula_raw);
        cl.insert("post".to_string(), post_part);
        clusters.push(cl);
        mula_bodies.push(matches[mi].body.clone());
    }
    let postamble = slice(matches.last().unwrap().end, chars.len());
    (preamble, clusters, postamble, mula_bodies)
}

pub fn verify_interleaved_markdown(assembled_md: &str, placed_segments: &[String], withheld_blocks: &[String], is_sarvash_tikah: bool) -> (bool, Vec<(usize,String)>, bool, bool, bool, bool, bool) {
    let norm = |s:&str| -> String {
        let s = sanitize_details_footnotes(s);
        re_f(r"[\s>*#]+").replace_all(&s, "").to_string()
    };
    let mut whole = assembled_md.to_string();
    for w in withheld_blocks { whole.push('\n'); whole.push_str(w); }
    let norm_page = norm(&whole);
    let mut missing: Vec<(usize,String)> = Vec::new();
    for (idx,seg) in placed_segments.iter().enumerate() {
        let probe = re_f(r"\[P[0-9.]*\]").replace_all(seg, "").to_string();
        let probe_n = re_f(r"[॥।*]+$").replace_all(&norm(&probe), "").to_string();
        if !probe_n.is_empty() && !norm_page.contains(&probe_n) { missing.push((idx, seg.chars().take(80).collect())); }
    }
    let details_balanced = md_details::has_balanced_details(assembled_md, false);
    let all_blocks = md_details::parse_details(assembled_md, None, false, false, true, false).unwrap_or_default();
    let closed_vp = all_blocks.iter().any(|b| b.title.starts_with("विश्वास-प्रस्तुतिः") && !b.attrs.to_lowercase().split_whitespace().any(|x| x=="open"));
    let illegal_viniyoga = is_sarvash_tikah && all_blocks.iter().any(|b| b.title.ends_with("विनियोगः"));
    let empty_blocks = all_blocks.iter().any(|b| b.has_summary && b.body.trim().is_empty() && !b.has_children);
    let mut bold_edge = false;
    for b in &all_blocks {
        if b.has_children { continue; }
        if ["टीका","भाष्य","प्रकाशिका"].iter().any(|k| b.title.contains(k)) {
            let body = b.body.trim();
            if re_f(r"^\*\*[^*\n]+॥\*\*").is_match(body).unwrap_or(false) || re_f(r"\*\*[^*\n]+॥\*\*\s*$").is_match(body).unwrap_or(false) { bold_edge = true; }
        }
    }
    let ok = missing.is_empty() && details_balanced && !closed_vp && !illegal_viniyoga && !empty_blocks && !bold_edge;
    (ok, missing, details_balanced, !closed_vp, !illegal_viniyoga, !empty_blocks, !bold_edge)
}

pub fn assemble_cluster_blocks(
    clusters: &[HashMap<String,String>],
    segments: &[String],
    assignments: &[(usize,usize,String)], // (seg, core, role)
    author_label: &str,
    is_sanskrit_commentary: bool,
    is_sarvash_tikah: bool,
    role_labels: Option<&HashMap<String,String>>,
) -> Result<(String, Vec<String>), String> {
    let mut by_core: Vec<HashMap<String, Vec<String>>> = Vec::new();
    for _ in 0..clusters.len() {
        let mut m: HashMap<String, Vec<String>> = HashMap::new();
        for r in VALID_ROLES { m.insert(r.to_string(), Vec::new()); }
        by_core.push(m);
    }
    for (seg, core, role) in assignments {
        if *core >= clusters.len() || *seg >= segments.len() { continue; }
        let mut seg_text = sanitize_details_footnotes(&segments[*seg]);
        let mut role = role.clone();
        if role != "heading" {
            // Hoist opening **name॥** line
            if let Ok(Some(cap)) = re_f(r"(?s)^\*\*([^*\n।]+॥)\*\*\s*\n+(.+)$").captures(&seg_text) {
                let h = cap.get(1).unwrap().as_str().to_string();
                let rest = cap.get(2).unwrap().as_str().trim().to_string();
                by_core[*core].get_mut("heading").unwrap().push(h);
                seg_text = rest;
            }
        }
        if role == "translation" && !by_core[*core].get("viniyoga").unwrap().is_empty() {
            seg_text = re_f(r"\s*\[P[0-9.]*\]").replace_all(&seg_text, "").to_string();
        }
        by_core[*core].get_mut(&role).unwrap().push(seg_text);
    }

    let mut out_clusters: Vec<String> = Vec::new();
    let mut withheld: Vec<String> = Vec::new();
    for (idx, cl) in clusters.iter().enumerate() {
        let bucket = &by_core[idx];
        let mut parts: Vec<String> = Vec::new();
        if let Some(pre) = cl.get("pre") { let t=pre.trim(); if !t.is_empty() { parts.push(t.to_string()); } }
        for h in bucket.get("heading").unwrap() {
            let h_clean = re_f(r"^[#*>\s]+|[॥।\s*]+$").replace_all(h, "").trim().to_string();
            if !h_clean.is_empty() { parts.push(format!("### {}", h_clean)); }
        }
        for role_top in ["viniyoga","avatarika"] {
            let items = bucket.get(role_top).unwrap();
            if !items.is_empty() {
                let lbl = summary_for_role(author_label, role_top, is_sanskrit_commentary, role_labels);
                let blk = format!("<details><summary>{}</summary>\n\n{}\n</details>", lbl, items.join("\n\n"));
                if is_sarvash_tikah && role_top == "viniyoga" { withheld.push(blk); } else { parts.push(blk); }
            }
        }
        if let Some(vp) = cl.get("vp") {
            let vp_str = vp.trim().to_string();
            if !vp_str.is_empty() {
                if !bucket.get("heading").unwrap().is_empty() && parts.last().map(|p| p.starts_with("### ")).unwrap_or(false) {
                    let last = parts.pop().unwrap();
                    parts.push(format!("{}\n{}", last, vp_str));
                } else {
                    parts.push(vp_str);
                }
            }
        }
        for role_mid in ["translation","note"] {
            let items = bucket.get(role_mid).unwrap();
            if !items.is_empty() {
                let lbl = summary_for_role(author_label, role_mid, false, role_labels);
                parts.push(format!("<details><summary>{}</summary>\n\n{}\n</details>", lbl, items.join("\n\n")));
            }
        }
        if let Some(mula) = cl.get("mula") { let t=mula.trim(); if !t.is_empty() { parts.push(t.to_string()); } }
        if let Some(post) = cl.get("post") { let t=post.trim(); if !t.is_empty() { parts.push(t.to_string()); } }
        for role_bot in ["tika","viniyoga_sangraha"] {
            let items = bucket.get(role_bot).unwrap();
            if !items.is_empty() {
                let lbl = summary_for_role(author_label, role_bot, is_sanskrit_commentary, role_labels);
                parts.push(format!("<details><summary>{}</summary>\n\n{}\n</details>", lbl, items.join("\n\n")));
            }
        }
        let cluster = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n");
        out_clusters.push(cluster);
    }
    let assembled = out_clusters.join("\n\n");
    if !md_details::has_balanced_details(&assembled, false) {
        return Err("Unbalanced <details> tags after interleaving assembly".to_string());
    }
    Ok((assembled, withheld))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_split_quote_safe_segments() {
        let segs = split_quote_safe_segments("अत्र \"भद्रं कर्णेभिः । स्वस्ति नः\" इति मन्त्रद्वयं पठति । ततः शूर्पम् आदत्ते ॥");
        assert_eq!(segs.len(), 2);
    }
    #[test]
    fn test_summary_for_role() {
        assert_eq!(summary_for_role("भट्टभास्करः", "viniyoga", true, None), "भास्करोक्त-विनियोगः");
    }
}
