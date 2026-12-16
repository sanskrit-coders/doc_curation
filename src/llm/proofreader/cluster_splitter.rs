use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::sync::OnceLock;

use md_curation::content_processor::details::common as md_details;
use super::translation_aligner::align_cores_to_formatted_translation;

fn re_f(p:&str)->FRegex{FRegex::new(p).unwrap()}
fn re_r(p:&str)->Regex{Regex::new(p).unwrap()}

pub const DEFAULT_TRANSLATION_TITLE_PATTERN: &str = r"^(?:GPT(?:[- ]\d+(?:\.\d+)?\s+(?:Sol\.?|Th\?))(?:\s*\(हिन्दी\))?|Claude)$";

fn page_only_re() -> &'static Regex { static R: OnceLock<Regex>=OnceLock::new(); R.get_or_init(|| re_r(r"^\[\[P?\d+[a-z]*\]\]$")) }
fn heading_re() -> &'static Regex { static R: OnceLock<Regex>=OnceLock::new(); R.get_or_init(|| re_r(r"^#{1,6}\s+")) }
fn close_quote_start_re() -> &'static Regex { static R: OnceLock<Regex>=OnceLock::new(); R.get_or_init(|| re_r(r#"^(?:["'”’\-\s\\]*)(?:इति\b|इत्य्|इत्याद|इतीद|इत्येत|["'”’]+(?:\s*।)?$)"#)) }
fn open_frame_end_re() -> &'static Regex { static R: OnceLock<Regex>=OnceLock::new(); R.get_or_init(|| re_r(r"(?:—|--|:|यथा|अपि च|किञ्च|देवो\s*ऽपि|तत्र|तथा|उक्तं\s*च|आह|उवाच|अभियुक्तैः|विधीयते|सङ्ग्रहः)\s*[—:\-]*$")) }

fn format_details_block(body:&str, summary_title:&str, open_attr: bool) -> String {
    let tag = if open_attr { "<details open>" } else { "<details>" };
    format!("{}<summary>{}</summary>\n\n{}\n</details>", tag, summary_title, body.trim())
}

fn collapse_inline_page_markers(text:&str) -> String {
    let t = re_f(r"\n{2,}(\[\[P?\d+[a-z]*\]\])\n{2,}").replace_all(text, " $1\n").to_string();
    re_f(r"([^\s।॥.?!])\s*(\[\[P?\d+[a-z]*\]\])\s*\n{2,}").replace_all(&t, "$1 $2 ").to_string()
}

fn dev_len(s:&str) -> usize { re_f(r"[\u0900-\u097F]").find_iter(s).count() }

fn byte_idx(s:&str, char_idx:usize) -> usize {
    if char_idx == 0 { return 0; }
    s.char_indices().nth(char_idx).map(|(b,_)| b).unwrap_or(s.len())
}

fn is_namaskara(s:&str) -> bool { s.contains("नमः") && dev_len(s) < 90 }
fn is_complete_verse(s:&str) -> bool { re_f(r"॥\s*(?:[०-९\d]+\s*॥)?\s*$").is_match(s.trim()).unwrap_or(false) }

fn split_into_danda_segments_simple(text:&str) -> Vec<String> {
    // Minimal faithful-enough splitter: split on danda-ending lines/segments while keeping markers attached.
    // First normalize page markers.
    let cleaned = text.trim().to_string();
    // Split by double newlines into paragraphs, but also split inside on sentence boundaries.
    // A simple approach: split on lines that end with danda and keep following ref markers.
    let mut segs: Vec<String> = Vec::new();
    let mut buf = String::new();
    for line in cleaned.lines() {
        let line_trim_end = line.trim_end();
        if !buf.is_empty() { buf.push('\n'); }
        buf.push_str(line_trim_end);
        // decide if this line ends a segment
        let t = line_trim_end.trim();
        if t.is_empty() { continue; }
        let ends_double = re_f(r"॥").is_match(t).unwrap_or(false);
        let ends_single_numbered = re_f(r"।\s*[०-९\d]+\s*॥?\s*$").is_match(t).unwrap_or(false);
        let ends = ends_double || ends_single_numbered;
        let is_page = page_only_re().is_match(t);
        let is_heading = heading_re().is_match(t);
        if is_heading {
            // flush previous if any
            let btrim = buf.trim().to_string();
            if !btrim.is_empty() {
                // if heading is the only thing in buf, keep as segment; else split before heading
                // handle by splitting: remove heading line from buf
                let mut lines: Vec<&str> = btrim.lines().collect();
                if lines.len() == 1 {
                    segs.push(btrim.clone()); buf.clear(); continue;
                } else {
                    // split off last line as heading segment
                    let head = lines.pop().unwrap().to_string();
                    let prev = lines.join("\n").trim().to_string();
                    if !prev.is_empty() { segs.push(prev); }
                    segs.push(head);
                    buf.clear();
                    continue;
                }
            }
        }
        if is_page {
            // keep as its own segment (will be merged later)
            let btrim = buf.trim().to_string();
            segs.push(btrim);
            buf.clear();
            continue;
        }
        if ends {
            // lookahead not available here; just flush
            let btrim = buf.trim().to_string();
            segs.push(btrim);
            buf.clear();
        }
    }
    let btrim = buf.trim().to_string();
    if !btrim.is_empty() { segs.push(btrim); }
    if segs.is_empty() && !cleaned.is_empty() { segs.push(cleaned); }
    segs
}

fn group_sense_unit_blocks_simple(segs: &[String]) -> Vec<String> {
    // Minimal grouping: keep segments as-is except merge very small fragments; merge verse halves.
    let mut units: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < segs.len() {
        let s = segs[i].trim().to_string();
        if s.is_empty() { i+=1; continue; }
        // merge heading with next
        if heading_re().is_match(&s) && i+1 < segs.len() {
            let mut merged = s.clone(); merged.push_str("\n\n"); merged.push_str(segs[i+1].trim()); units.push(merged); i+=2; continue;
        }
        units.push(s); i+=1;
    }
    if units.is_empty() { return segs.to_vec(); }
    units
}

pub fn split_mula_fine(sa_text:&str) -> Vec<String> {
    let cleaned = collapse_inline_page_markers(sa_text.trim());
    let raw_segs = split_into_danda_segments_simple(&cleaned);
    let units = group_sense_unit_blocks_simple(&raw_segs);
    if units.len() <= 1 { return vec![sa_text.trim().to_string()]; }

    let mut merged: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < units.len() {
        let u = units[i].trim().to_string();
        if u.is_empty() { i+=1; continue; }
        let is_heading_only = !u.contains('\n') && heading_re().is_match(&u);
        if (is_heading_only || open_frame_end_re().is_match(&u) || (dev_len(&u) < 12 && merged.is_empty())) && i+1 < units.len() {
            let mut next = units[i+1].trim().to_string();
            next = format!("{}\n\n{}", u, next);
            // mutate next in place by replacing in a local copy
            let mut new_units = units.clone();
            new_units[i+1] = next;
            // skip u
            // but easier: just handle by pushing later
            // We'll use a different approach
            let mut rest = new_units[i+1..].to_vec();
            // process rest with prefix
            // simpler: rebuild
            // fallthrough hack:
            let mut j = i+1;
            let mut carry = format!("{}\n\n{}", u, units[j].trim());
            // replace units[j]
            let mut units2 = units.clone();
            units2[j] = carry;
            // continue from j
            i = j;
            // but don't push u
            // we need to not double; easier restructure
            // Instead: 
            // handle properly below by not using this branch style
            // quick fix: 
            // just continue loop treating units2 as units
            // (not possible since immutable). We'll do a simpler loop.
            // restart logic:
        }
        // We'll do a simpler second pass approach instead
        merged.push(u);
        i+=1;
    }

    // Re-do properly with mutable vec
    let mut units2: Vec<String> = units.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let mut merged2: Vec<String> = Vec::new();
    let mut i2 = 0usize;
    while i2 < units2.len() {
        let u = units2[i2].clone();
        let is_heading_only = !u.contains('\n') && heading_re().is_match(&u);
        if (is_heading_only || open_frame_end_re().is_match(&u) || (dev_len(&u) < 12 && merged2.is_empty())) && i2+1 < units2.len() {
            units2[i2+1] = format!("{}\n\n{}", u, units2[i2+1].trim());
            i2+=1; continue;
        }
        if page_only_re().is_match(&u) {
            if let Some(last) = merged2.last_mut() { last.push(' '); last.push_str(&u); }
            else if i2+1 < units2.len() { units2[i2+1] = format!("{}\n\n{}", u, units2[i2+1].trim()); }
            i2+=1; continue;
        }
        if !merged2.is_empty() {
            let last = merged2.last().unwrap().clone();
            let should_merge = close_quote_start_re().is_match(&u)
                || (dev_len(&u) < 22 && !is_complete_verse(&u) && !heading_re().is_match(&u));
            if should_merge {
                let sep = if last.trim_end().ends_with('॥') || u.starts_with('”') || u.starts_with('"') || u.starts_with("\\-") { "\n" } else { " " };
                let newlast = format!("{}{}{}", last, sep, u);
                *merged2.last_mut().unwrap() = newlast;
                i2+=1; continue;
            }
            // namaskara merge
            if is_namaskara(&last) && is_namaskara(&u) {
                *merged2.last_mut().unwrap() = format!("{}  \n{}", last, u);
                i2+=1; continue;
            }
            // blockquote continuation
            let last_last_line = last.lines().last().unwrap_or("").trim_start();
            if last_last_line.starts_with('>') && re_f(r"।\s*$").is_match(&last).unwrap_or(false) && !is_complete_verse(&last) && u.trim_start().starts_with('>') {
                *merged2.last_mut().unwrap() = format!("{}\n{}", last, u);
                i2+=1; continue;
            }
        }
        merged2.push(u);
        i2+=1;
    }

    // balance quotes
    let mut balanced: Vec<String> = Vec::new();
    for u in merged2 {
        if let Some(prev) = balanced.last().cloned() {
            let unclosed_curly = prev.matches('“').count() > prev.matches('”').count();
            let unclosed_straight = prev.matches('"').count() % 2 == 1;
            if (unclosed_curly || unclosed_straight) && prev.chars().count() < 900 {
                *balanced.last_mut().unwrap() = format!("{}\n\n{}", prev, u);
                continue;
            }
        }
        balanced.push(u);
    }

    // split long multi-verse blocks
    let mut final_out: Vec<String> = Vec::new();
    for u in balanced {
        let dd_count = re_f(r"॥").find_iter(&u).count();
        if u.chars().count() > 450 && dd_count >= 2 {
            let lines: Vec<&str> = u.lines().collect();
            let mut sub_buf: Vec<String> = Vec::new();
            let mut subs: Vec<String> = Vec::new();
            let mut idx_l = 0usize;
            while idx_l < lines.len() {
                let ln = lines[idx_l].to_string();
                sub_buf.push(ln.clone());
                let trimmed = ln.trim();
                let is_end = re_f(r#"॥\s*(?:[०-९\d]+\s*॥)?\s*[""”’']*\s*$"#).is_match(trimmed).unwrap_or(false);
                let joined_len = sub_buf.join("\n").chars().count();
                if is_end && joined_len >= 60 {
                    if idx_l+1 < lines.len() && re_f(r#"^["'”’\s]+$"#).is_match(lines[idx_l+1].trim()).unwrap_or(false) {
                        idx_l += 1; sub_buf.push(lines[idx_l].to_string());
                    }
                    subs.push(sub_buf.join("\n").trim().to_string());
                    sub_buf.clear();
                }
                idx_l += 1;
            }
            if !sub_buf.is_empty() {
                let rem = sub_buf.join("\n").trim().to_string();
                if !rem.is_empty() {
                    if !subs.is_empty() && (dev_len(&rem) < 50 || close_quote_start_re().is_match(&rem)) {
                        let last = subs.last_mut().unwrap(); last.push('\n'); last.push_str(&rem);
                    } else {
                        subs.push(rem);
                    }
                }
            }
            if subs.len() >= 2 {
                // rebalance quote starts
                let mut subs2 = subs;
                for k_s in 1..subs2.len() {
                    let cur = subs2[k_s].clone();
                    if let Ok(Some(cap)) = re_f(r#"^([\"”’])\s+(.+)$"#).captures(&cur) {
                        let q = cap.get(1).unwrap().as_str().to_string();
                        let rest = cap.get(2).unwrap().as_str().to_string();
                        let prev = &subs2[k_s-1];
                        if !prev.ends_with('"') && !prev.ends_with('”') && !prev.ends_with('’') {
                            subs2[k_s-1] = format!("{}{}", prev, q);
                            subs2[k_s] = rest.trim().to_string();
                        }
                    }
                }
                final_out.extend(subs2);
                continue;
            }
        }
        final_out.push(u);
    }

    if final_out.is_empty() { vec![sa_text.trim().to_string()] } else { final_out }
}

pub struct ResplitStats { pub orig_clusters: usize, pub new_clusters: usize, pub split_clusters: usize }

pub fn resplit_clusters_content(content:&str, min_block_chars: usize, translation_title_pattern:&str, numbered_commentary_split: bool) -> (String, ResplitStats) {
    let tr_re = Regex::new(translation_title_pattern).unwrap();
    let top_blocks = md_details::parse_details(content, None, false, false, false, false).unwrap_or_default();
    let mut edits: Vec<(usize,usize,String)> = Vec::new();
    let mut orig_clusters = 0usize;
    let mut new_clusters = 0usize;
    let mut split_clusters = 0usize;

    let mut i = 0usize;
    while i < top_blocks.len() {
        let b = &top_blocks[i];
        let mut vp_blk: Option<md_details::DetailBlock> = None;
        let mut sv_blk: Option<md_details::DetailBlock> = None;
        if b.title == "विश्वास-प्रस्तुतिः" && i+1 < top_blocks.len() && top_blocks[i+1].title == "सर्वाष् टीकाः" {
            let be = byte_idx(content, b.end).min(content.len());
            let bs2 = byte_idx(content, top_blocks[i+1].start).min(content.len());
            let between = if bs2>=be { &content[be..bs2] } else { "" };
            if between.trim().is_empty() { vp_blk = Some(b.clone()); sv_blk = Some(top_blocks[i+1].clone()); i+=2; } else { i+=1; continue; }
        } else if b.title == "सर्वाष् टीकाः" {
            sv_blk = Some(b.clone()); i+=1;
        } else { i+=1; continue; }

        orig_clusters += 1;
        let sv_blk = sv_blk.unwrap();
        let inner = md_details::parse_details(&sv_blk.body, None, false, false, false, false).unwrap_or_default();
        let mula_blk = inner.iter().find(|x| x.title == "मूलम्").cloned();
        if mula_blk.is_none() { new_clusters += 1; continue; }
        let mula_blk = mula_blk.unwrap();
        let mu_body = mula_blk.body.trim().to_string();
        let multi_verse = re_f(r"॥\s*[०-९\d]+\s*॥").find_iter(&mu_body).count() >= 2;
        if mu_body.chars().count() < min_block_chars && !multi_verse { new_clusters += 1; continue; }

        let sub_mulas = split_mula_fine(&mu_body);
        if sub_mulas.len() <= 1 { new_clusters += 1; continue; }

        let sub_vps: Option<Vec<String>> = if let Some(ref vp) = vp_blk {
            let vp_body = vp.body.trim().to_string();
            if vp_body == mu_body { Some(sub_mulas.clone()) }
            else {
                let cand_vps = split_mula_fine(&vp_body);
                if cand_vps.len() == sub_mulas.len() { Some(cand_vps) }
                else {
                    let sk_vp = re_f(r"[\s*\-_`]+").replace_all(&vp_body, "").to_string();
                    let sk_mu = re_f(r"[\s*\-_`]+").replace_all(&mu_body, "").to_string();
                    if sk_vp != sk_mu { new_clusters += 1; continue; }
                    Some(sub_mulas.clone())
                }
            }
        } else { None };

        let k = sub_mulas.len();
        let mut per_sub_inner: Vec<Vec<(String,String)>> = vec![Vec::new(); k];
        for x in &inner {
            if x.title == "मूलम्" {
                for j in 0..k { per_sub_inner[j].push(("मूलम्".to_string(), sub_mulas[j].clone())); }
            } else if tr_re.is_match(&x.title) {
                let cores: Vec<String> = sub_mulas.clone();
                let pieces = align_cores_to_formatted_translation(&cores, x.body.trim());
                for j in 0..k { if j < pieces.len() && !pieces[j].trim().is_empty() { per_sub_inner[j].push((x.title.clone(), pieces[j].trim().to_string())); } }
            } else {
                let num_split = if numbered_commentary_split { split_numbered_commentary(&x.body, k) } else { None };
                if let Some(numbered) = num_split {
                    for j in 0..k { per_sub_inner[j].push((x.title.clone(), numbered[j].clone())); }
                } else {
                    let num_m1 = if numbered_commentary_split { split_numbered_commentary(&x.body, k.saturating_sub(1)) } else { None };
                    if let Some(num_m1) = num_m1 { if k>=3 {
                        for j in 0..(k-1) { per_sub_inner[j+1].push((x.title.clone(), num_m1[j].clone())); }
                    } else { per_sub_inner[k-1].push((x.title.clone(), x.body.trim().to_string())); } }
                    else { per_sub_inner[k-1].push((x.title.clone(), x.body.trim().to_string())); }
                }
            }
        }

        let mut emitted: Vec<String> = Vec::new();
        for j in 0..k {
            let mut parts_j: Vec<String> = Vec::new();
            let mut vp_j = sub_vps.as_ref().map(|v| v[j].clone());
            let mut mu_j = sub_mulas[j].clone();
            if let Ok(Some(cap)) = re_f(r"(?s)^(#{2,6}\s+[^\n]+)\n+(.+)$").captures(&mu_j) {
                let head = cap.get(1).unwrap().as_str().trim().to_string();
                let rest = cap.get(2).unwrap().as_str().trim().to_string();
                let vp_starts = vp_j.as_ref().map(|v| v.starts_with(&head)).unwrap_or(true);
                if vp_j.is_none() || vp_starts {
                    parts_j.push(head.clone());
                    mu_j = rest;
                    if let Some(vpcur) = vp_j.clone() {
                        let prefix_re = Regex::new(&format!(r"^{}\\n+", regex::escape(&head))).ok();
                        let new_vp = if let Some(re)=prefix_re { re.replace(&vpcur, "").to_string().trim().to_string() } else { vpcur };
                        vp_j = Some(new_vp);
                    }
                }
            }
            if let Some(vpjj) = vp_j { parts_j.push(format_details_block(&vpjj, "विश्वास-प्रस्तुतिः", true)); }
            let inner_md = per_sub_inner[j].iter().map(|(title_t, body_t)| {
                let body_use = if title_t=="मूलम्" { mu_j.clone() } else { body_t.clone() };
                format_details_block(&body_use, title_t, false)
            }).collect::<Vec<_>>().join("\n\n");
            parts_j.push(format_details_block(&inner_md, "सर्वाष् टीकाः", false));
            emitted.push(parts_j.join("\n\n"));
        }

        let span_start = vp_blk.as_ref().map(|v| v.start).unwrap_or(sv_blk.start);
        let span_end = sv_blk.end;
        edits.push((span_start, span_end, emitted.join("\n\n")));
        new_clusters += k;
        split_clusters += 1;
    }

    let stats = ResplitStats { orig_clusters, new_clusters, split_clusters };
    if edits.is_empty() { return (content.to_string(), stats); }
    let mut updated = content.to_string();
    edits.sort_by(|a,b| b.0.cmp(&a.0));
    for (s,e,repl) in edits {
        let bs = byte_idx(&updated, s).min(updated.len());
        let be = byte_idx(&updated, e).min(updated.len());
        if bs>be { continue; }
        updated = format!("{}{}{}", &updated[..bs], repl, &updated[be..]);
    }
    // normalize spacing: simple pass
    updated = re_f(r"</details>\n<details").replace_all(&updated, "</details>\n\n<details").to_string();
    let opens = updated.matches("<details").count();
    let closes = updated.matches("</details>").count();
    if opens != closes {
        // return original rather than corrupt
        return (content.to_string(), stats);
    }
    (updated, stats)
}

fn split_numbered_commentary(comm_text:&str, k:usize) -> Option<Vec<String>> {
    let parts: Vec<&str> = re_f(r"(?m)^(?=\d+\.\s+)").split(comm_text.trim()).filter_map(|x| x.ok()).collect();
    let numbered: Vec<String> = parts.into_iter().map(|p| p.trim().to_string()).filter(|p| re_f(r"^\d+\.\s+").is_match(p).unwrap_or(false)).collect();
    if numbered.len()==k && k>=2 { Some(numbered) } else { None }
}

pub fn resplit_file_finely(
    file_path: &std::path::Path,
    min_block_chars: usize,
    translation_title_pattern: &str,
    dry_run: bool,
) -> Result<ResplitStats, String> {
    let raw = std::fs::read_to_string(file_path).map_err(|e| e.to_string())?;
    let (updated, stats) = resplit_clusters_content(&raw, min_block_chars, translation_title_pattern, true);
    if !dry_run && stats.split_clusters > 0 {
        std::fs::write(file_path, updated).map_err(|e| e.to_string())?;
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_mula_fine_splits_multi_verse_and_preserves_page_markers() {
        let sa = "\
> उपायत्वम् उपेयत्वम् इव व्यासज्य-वृत्तिकम् ।\n\
> ययोर् आहुर् महात्मानौ तौ दम्पती समाश्रये ॥ १ ॥\n\n\
[[P001]]\n\n\
> वेदान्त-द्वय-सारार्थो विदितो यत्-प्रसादतः ।\n\
> परकाल-गुरोस् तस्य पाद-पद्मम् अहं श्रये ॥ २ ॥";
        let parts = split_mula_fine(sa);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].contains("॥ १ ॥"));
        assert!(parts[0].contains("[[P001]]") || parts[1].contains("[[P001]]"));
        assert!(parts[1].contains("॥ २ ॥"));
    }

    #[test]
    fn test_resplit_clusters_parallel_translation_and_numbered_commentary() {
        let md = "\
<details open><summary>विश्वास-प्रस्तुतिः</summary>

### मङ्गलम्

> उपायत्वम् उपेयत्वम् इव व्यासज्य-वृत्तिकम् ।
> ययोर् आहुर् महात्मानौ तौ दम्पती समाश्रये ॥ १ ॥

> वेदान्त-द्वय-सारार्थो विदितो यत्-प्रसादतः ।
> परकाल-गुरोस् तस्य पाद-पद्मम् अहं श्रये ॥ २ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>GPT-6.2 Sol</summary>

1. I take refuge in that divine couple whose being the means, like being the goal, subsists jointly in both.

2. I seek refuge at the lotus feet of that Parakāla teacher by whose grace the essence of both Vedāntas is known.
</details>

<details><summary>मूलम्</summary>

### मङ्गलम्

> उपायत्वम् उपेयत्वम् इव व्यासज्य-वृत्तिकम् ।
> ययोर् आहुर् महात्मानौ तौ दम्पती समाश्रये ॥ १ ॥

> वेदान्त-द्वय-सारार्थो विदितो यत्-प्रसादतः ।
> परकाल-गुरोस् तस्य पाद-पद्मम् अहं श्रये ॥ २ ॥
</details>

<details><summary>लक्ष्मी-कटाक्षम्</summary>

1. முதல் சுலோக உரை.

2. இரண்டாம் சுலோக உரை.
</details>
</details>
";
        let (updated, stats) = resplit_clusters_content(md, 50, r"^(?:GPT|English|Translation)", true);
        assert_eq!(stats.orig_clusters, 1);
        assert_eq!(stats.new_clusters, 2);
        assert_eq!(stats.split_clusters, 1);
        assert_eq!(updated.matches("<details").count(), updated.matches("</details>").count());
        assert!(updated.starts_with("### मङ्गलम्\n"));

        let sarvas = md_curation::content_processor::details::common::parse_details(
            &updated,
            Some(r"^सर्वाष् टीकाः$"),
            false,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(sarvas.len(), 2);

        let inner0 = md_curation::content_processor::details::common::parse_details(
            &sarvas[0].body,
            None,
            false,
            false,
            false,
            false,
        )
        .unwrap();
        let inner1 = md_curation::content_processor::details::common::parse_details(
            &sarvas[1].body,
            None,
            false,
            false,
            false,
            false,
        )
        .unwrap();
        let titles0: Vec<&str> = inner0.iter().map(|b| b.title.as_str()).collect();
        let titles1: Vec<&str> = inner1.iter().map(|b| b.title.as_str()).collect();
        assert_eq!(titles0, vec!["GPT-6.2 Sol", "मूलम्", "लक्ष्मी-कटाक्षम्"]);
        assert_eq!(titles1, vec!["GPT-6.2 Sol", "मूलम्", "लक्ष्मी-कटाक्षम्"]);
        assert!(inner0[0].body.contains("divine couple"));
        assert!(inner1[0].body.contains("Parakāla teacher"));
        assert!(inner0[2].body.contains("முதல் சுலோக உரை"));
        assert!(inner1[2].body.contains("இரண்டாம் சுலோக உரை"));
    }

    #[test]
    fn test_resplit_preserves_custom_vp_edits_when_counts_diverge() {
        let md = "\
<details open><summary>विश्वास-प्रस्तुतिः</summary>

अत्र विशेष-टिप्पणी सहिता प्रस्तुतिः ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>GPT 6 Sol.</summary>

First sentence. Second sentence.
</details>

<details><summary>मूलम्</summary>

अत्र प्रथमं वाक्यम् इदम् अस्ति यत् सर्वैः प्रामाणिकैर् अङ्गीक्रियते ॥ १ ॥
द्वितीयं वाक्यम् अपि तथैव बहु-विस्तरेण प्रतिपाद्यते शास्त्रेषु ॥ २ ॥
</details>
</details>
";
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("sample.md");
        std::fs::write(&p, md).unwrap();
        let stats = resplit_file_finely(&p, 50, r"^(?:GPT|English|Translation)", false).unwrap();
        assert_eq!(stats.split_clusters, 0);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), md);
    }
}
