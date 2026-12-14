//! Fast Rust splitter & interleaver for coarse/giant translation and commentary blocks.
//!
//! Handles:
//! 1. Multi-mūla files with a giant trailing translation/commentary dump that quotes
//!    Sanskrit verses or verse numbers (`bRhad-brahma-saMhitA`, `brahma-purANam`,
//!    `bhAgavatam`, `pancastava_*`, `kaishika-purANam`, `prapannaparijata`, `shrI-bhAShyam`, etc.).
//! 2. Multi-mūla files with a running prose commentary dump having topic/section headings
//!    (`ahirbudhnya-saMhitA` `द्रमिड-व्याख्या`).
//! 3. Single-giant-mūla or bare-Sanskrit files whose Sanskrit has numbered verses/commentary
//!    matching the translation's verse entries (`bhAradvAja-saMhitA`, `saMvit-prakAshaH`,
//!    `rAmAyaNam` Govindarāja Bālakāṇḍa 1–40).

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use fancy_regex::Regex as FRegex;
use regex::Regex;

use md_curation::content_processor::details::common as md_details;

use super::block_splitter::{wrap_bare_verse_gaps_to_clusters, BareVerseOptions};
use super::interleave_aligner::clean_sanskrit_surface;

fn re_r(p: &str) -> Regex {
    Regex::new(p).unwrap()
}

fn re_f(p: &str) -> FRegex {
    FRegex::new(p).unwrap()
}

/// Convert Devanagari/ASCII digits in `s` to ASCII digits, returning `usize` if valid.
pub fn parse_indic_int(s: &str) -> Option<usize> {
    let ascii: String = s
        .trim()
        .chars()
        .map(|c| match c {
            '०'..='९' => char::from_digit((c as u32) - ('०' as u32), 10).unwrap(),
            '0'..='9' => c,
            _ => '\0',
        })
        .filter(|&c| c != '\0')
        .collect();
    if ascii.is_empty() {
        None
    } else {
        ascii.parse::<usize>().ok()
    }
}

/// Normalize Devanagari text into compact bare characters for fuzzy/prefix matching.
pub fn compact_deva(text: &str) -> String {
    let s = clean_sanskrit_surface(text);
    let no_num = re_r(r"[०-९0-9]+").replace_all(&s, "");
    no_num
        .chars()
        .filter(|c| ('\u{0900}'..='\u{097F}').contains(c) && *c != '।' && *c != '॥')
        .collect()
}

/// Character trigram Jaccard/overlap score between two compact Devanagari strings.
pub fn deva_similarity(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.len() < 4 || bc.len() < 4 {
        return if a.contains(b) || b.contains(a) { 1.0 } else { 0.0 };
    }
    let ga: HashSet<[char; 3]> = ac.windows(3).map(|w| [w[0], w[1], w[2]]).collect();
    let gb: HashSet<[char; 3]> = bc.windows(3).map(|w| [w[0], w[1], w[2]]).collect();
    let inter = ga.intersection(&gb).count();
    let denom = ga.len().min(gb.len()).max(1);
    inter as f64 / denom as f64
}

/// Normalize English/IAST prose into lowercase alphanumeric/stem tokens for alignment.
pub fn english_tokens(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut norm = String::with_capacity(lower.len());
    for ch in lower.chars() {
        let c = match ch {
            'ā' => 'a',
            'ī' => 'i',
            'ū' => 'u',
            'ṛ' | 'ṝ' => 'r',
            'ḷ' | 'ḹ' => 'l',
            'ṅ' | 'ñ' | 'ṇ' => 'n',
            'ṭ' => 't',
            'ḍ' => 'd',
            'ś' | 'ṣ' => 's',
            'ṃ' | 'ṁ' => 'm',
            'ḥ' => 'h',
            _ => ch,
        };
        if c.is_ascii_alphanumeric() {
            norm.push(c);
        } else {
            norm.push(' ');
        }
    }
    static STOP: OnceLock<HashSet<&'static str>> = OnceLock::new();
    let stop = STOP.get_or_init(|| {
        [
            "the", "and", "that", "this", "with", "from", "for", "are", "was", "were", "have",
            "has", "had", "not", "but", "who", "whom", "whose", "which", "what", "when", "where",
            "into", "unto", "upon", "they", "them", "their", "his", "her", "its", "one", "all",
            "also", "even", "thus", "then", "there", "here", "such", "being", "been", "will",
            "shall", "would", "should", "could", "may", "might", "can", "through", "about",
            "among", "after", "before", "only", "more", "most", "other", "than", "those", "these",
            "said", "spoke", "replied", "asked", "verse", "sloka", "translation", "commentary",
            "english", "sanskrit", "mula", "mulam", "chapter", "adhyaya", "tamil", "edition",
            "pdf", "printed", "lord", "god", "king", "sage", "great", "supreme", "self", "world",
        ]
        .into_iter()
        .collect()
    });
    norm.split_whitespace()
        .filter(|w| w.len() >= 4 && !stop.contains(w))
        .map(|w| w[..w.len().min(6)].to_string())
        .collect()
}

/// Insert `(layer_title, layer_body)` entries into `sarvASh_TIkAH` (or after `मूलम्` if flat)
/// for each cluster in `host_md`, and remove any `remove_titles` blocks from the file.
///
/// `per_cluster_items` is indexed `0..num_mulas`, each containing `(title, body)` pairs to insert.
/// `trailing_appendix` (optional) is appended at the end if any leftover preamble/colophon exists.
pub fn inject_layers_into_mula_clusters(
    host_md: &str,
    per_cluster_items: &[Vec<(String, String)>],
    remove_titles: &[&str],
    drop_empty_dramida_heading: bool,
    insert_before_mula: bool,
) -> Result<String, String> {
    // First strip any giant blocks matching `remove_titles` (and empty `सर्वाष् टीकाः` wrappers left behind).
    let mut cleaned = strip_detail_blocks_by_title(host_md, remove_titles);
    if drop_empty_dramida_heading {
        cleaned = re_r(r"\n+## द्रमिड-व्याख्या\s*$")
            .replace(&cleaned, "\n")
            .into_owned();
    }

    let top = md_details::parse_details(&cleaned, None, true, false, false, false)
        .map_err(|e| e.to_string())?;

    // Locate each cluster's target insertion point:
    // Case A: top-level `सर्वाष् टीकाः` block containing `मूलम्`
    // Case B: top-level `मूलम्` block (flat file without `सर्वाष् टीकाः`)
    struct MulaTarget {
        top_idx: usize,
        has_sarvash: bool,
        start_b: usize,
        end_b: usize,
        mula_start_in_body: Option<usize>, // relative to top[top_idx].body_raw start
        raw: String,
        body_raw: String,
        attrs: String,
        title: String,
    }

    let char_to_byte = |s: &str| -> Vec<usize> {
        let mut map = Vec::with_capacity(s.chars().count() + 1);
        for (bi, _) in s.char_indices() {
            map.push(bi);
        }
        map.push(s.len());
        map
    };
    let c2b = char_to_byte(&cleaned);

    let mut targets: Vec<MulaTarget> = Vec::new();
    for (ti, blk) in top.iter().enumerate() {
        if blk.title == "सर्वाष् टीकाः" {
            let kids = md_details::parse_details(&blk.body_raw, None, false, false, false, false)
                .unwrap_or_default();
            if let Some(mula_kid) = kids.iter().find(|k| k.title.starts_with("मूलम्")) {
                let kc2b = char_to_byte(&blk.body_raw);
                targets.push(MulaTarget {
                    top_idx: ti,
                    has_sarvash: true,
                    start_b: c2b[blk.start],
                    end_b: c2b[blk.end],
                    mula_start_in_body: Some(kc2b[mula_kid.start]),
                    raw: blk.raw.clone(),
                    body_raw: blk.body_raw.clone(),
                    attrs: blk.attrs.clone(),
                    title: blk.title.clone(),
                });
            }
        } else if blk.title.starts_with("मूलम्") {
            targets.push(MulaTarget {
                top_idx: ti,
                has_sarvash: false,
                start_b: c2b[blk.start],
                end_b: c2b[blk.end],
                mula_start_in_body: None,
                raw: blk.raw.clone(),
                body_raw: blk.body_raw.clone(),
                attrs: blk.attrs.clone(),
                title: blk.title.clone(),
            });
        }
    }

    if targets.len() != per_cluster_items.len() {
        return Err(format!(
            "cluster target count {} != per_cluster_items len {}",
            targets.len(),
            per_cluster_items.len()
        ));
    }

    let mut out = String::with_capacity(cleaned.len() + 4096);
    let mut cursor_b = 0usize;
    for (ci, tgt) in targets.iter().enumerate() {
        out.push_str(&cleaned[cursor_b..tgt.start_b]);
        let items = &per_cluster_items[ci];
        if items.is_empty() {
            out.push_str(&tgt.raw);
        } else {
            let new_blocks: String = items
                .iter()
                .map(|(t, b)| format!("<details><summary>{}</summary>\n\n{}\n</details>", t, b.trim()))
                .collect::<Vec<_>>()
                .join("\n\n");
            if tgt.has_sarvash {
                let mut body = tgt.body_raw.clone();
                if insert_before_mula {
                    if let Some(ms) = tgt.mula_start_in_body {
                        let before = body[..ms].trim_end();
                        let after = body[ms..].trim_start();
                        body = if before.is_empty() {
                            format!("\n\n{new_blocks}\n\n{after}\n")
                        } else {
                            format!("\n\n{before}\n\n{new_blocks}\n\n{after}\n")
                        };
                    } else {
                        body = format!("\n\n{}\n\n{new_blocks}\n", body.trim());
                    }
                } else {
                    body = format!("\n\n{}\n\n{new_blocks}\n", body.trim());
                }
                let attr_part = if tgt.attrs.trim().is_empty() {
                    String::new()
                } else {
                    format!(" {}", tgt.attrs.trim())
                };
                out.push_str(&format!(
                    "<details{attr_part}><summary>{}</summary>{body}</details>",
                    tgt.title
                ));
            } else {
                // Flat `<details><summary>मूलम्</summary>`: wrap `मूलम्` + new blocks inside `सर्वाष् टीकाः`
                out.push_str("<details><summary>सर्वाष् टीकाः</summary>\n\n");
                if insert_before_mula {
                    out.push_str(&new_blocks);
                    out.push_str("\n\n");
                    out.push_str(&tgt.raw);
                } else {
                    out.push_str(&tgt.raw);
                    out.push_str("\n\n");
                    out.push_str(&new_blocks);
                }
                out.push_str("\n\n</details>");
            }
        }
        cursor_b = tgt.end_b;
        let _ = tgt.top_idx;
    }
    out.push_str(&cleaned[cursor_b..]);
    let normalized = format!(
        "{}\n",
        re_r(r"\n{3,}").replace_all(&out, "\n\n").trim_end()
    );
    if !md_details::has_balanced_details(&normalized, false) {
        return Err("unbalanced <details> after inject_layers_into_mula_clusters".to_string());
    }
    Ok(normalized)
}

/// Strip top-level or `सर्वाष् टीकाः`-nested detail blocks whose title matches `remove_titles`.
/// Also drops any `सर्वाष् टीकाः` wrapper that becomes empty as a result.
pub fn strip_detail_blocks_by_title(md_text: &str, remove_titles: &[&str]) -> String {
    let want: HashSet<&str> = remove_titles.iter().copied().collect();
    let top = match md_details::parse_details(md_text, None, true, false, false, false) {
        Ok(b) => b,
        Err(_) => return md_text.to_string(),
    };
    let mut c2b: Vec<usize> = md_text.char_indices().map(|(bi, _)| bi).collect();
    c2b.push(md_text.len());

    let mut out = String::with_capacity(md_text.len());
    let mut cursor = 0usize;
    for blk in &top {
        out.push_str(&md_text[cursor..c2b[blk.start]]);
        if want.contains(blk.title.as_str()) {
            // drop completely
        } else if blk.title == "सर्वाष् टीकाः" {
            let kids = md_details::parse_details(&blk.body_raw, None, false, false, false, false)
                .unwrap_or_default();
            let has_target = kids.iter().any(|k| want.contains(k.title.as_str()));
            if !has_target {
                out.push_str(&blk.raw);
            } else {
                let mut kc2b: Vec<usize> = blk.body_raw.char_indices().map(|(bi, _)| bi).collect();
                kc2b.push(blk.body_raw.len());
                let mut new_body = String::new();
                let mut kcur = 0usize;
                for kid in &kids {
                    new_body.push_str(&blk.body_raw[kcur..kc2b[kid.start]]);
                    if !want.contains(kid.title.as_str()) {
                        new_body.push_str(&kid.raw);
                    }
                    kcur = kc2b[kid.end];
                }
                new_body.push_str(&blk.body_raw[kcur..]);
                if !new_body.trim().is_empty() {
                    let attr_part = if blk.attrs.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" {}", blk.attrs.trim())
                    };
                    out.push_str(&format!(
                        "<details{attr_part}><summary>{}</summary>\n\n{}\n</details>",
                        blk.title,
                        new_body.trim()
                    ));
                }
            }
        } else {
            out.push_str(&blk.raw);
        }
        cursor = c2b[blk.end];
    }
    out.push_str(&md_text[cursor..]);
    re_r(r"\n{3,}").replace_all(&out, "\n\n").trim_end().to_string() + "\n"
}

/// Extract leaf `<details>` block bodies for a given exact title.
pub fn extract_detail_bodies(md_text: &str, title: &str) -> Vec<String> {
    md_details::parse_details(md_text, None, true, false, true, true)
        .unwrap_or_default()
        .into_iter()
        .filter(|b| b.title == title)
        .map(|b| b.body)
        .collect()
}

/// Monotonically align `segments` (each with `(sanskrit_probe, body)`) onto `mula_bodies`
/// using Devanagari trigram similarity + local monotonic window search.
/// Multiple consecutive segments that best match the same `mula` (e.g. a split verse or
/// trailing colophon) are merged cleanly in order!
pub fn align_sanskrit_quoted_segments_to_mulas(
    mula_bodies: &[String],
    segments: &[(String, String)],
    attach_preamble_to_first: bool,
    preamble: Option<&str>,
) -> Vec<Vec<String>> {
    let n = mula_bodies.len();
    let mut per_mula: Vec<Vec<String>> = vec![Vec::new(); n];
    if n == 0 {
        return per_mula;
    }
    if attach_preamble_to_first {
        if let Some(pre) = preamble {
            if !pre.trim().is_empty() {
                per_mula[0].push(pre.trim().to_string());
            }
        }
    }
    let m_comp: Vec<String> = mula_bodies.iter().map(|m| compact_deva(m)).collect();
    let mut cursor = 0usize;
    for (si, (probe, body)) in segments.iter().enumerate() {
        let p_comp = compact_deva(probe);
        if p_comp.is_empty() {
            let target = cursor.min(n - 1);
            per_mula[target].push(body.clone());
            continue;
        }
        // Colophon / closing note near the very end goes to last mula
        if si + 1 == segments.len()
            && (probe.contains("इति श्री") || probe.contains("समाप्त") || body.contains("Colophon"))
        {
            per_mula[n - 1].push(body.clone());
            continue;
        }
        // Search in [cursor.saturating_sub(1) .. min(n, cursor + 12)]
        let lo = cursor.saturating_sub(1);
        let hi = (cursor + 15).min(n);
        let mut best_idx = cursor.min(n - 1);
        let mut best_score = -1.0f64;
        for j in lo..hi {
            if m_comp[j].is_empty() {
                continue;
            }
            let sim = deva_similarity(&p_comp, &m_comp[j]);
            // Small proximity tiebreaker preferring advancing near cursor
            let dist_pen = ((j as isize - cursor as isize).abs() as f64) * 0.015;
            let score = sim - dist_pen;
            if score > best_score {
                best_score = score;
                best_idx = j;
            }
        }
        // Fallback: full scan if local window had < 0.25 similarity
        if best_score < 0.25 {
            for j in cursor..n {
                let sim = deva_similarity(&p_comp, &m_comp[j]);
                if sim > best_score + 0.15 {
                    best_score = sim;
                    best_idx = j;
                }
            }
        }
        per_mula[best_idx].push(body.clone());
        if best_idx >= cursor {
            cursor = best_idx;
        }
    }
    per_mula
}

/// Split Bṛhad-brahma-saṃhitā `GPT 6 Sol.` / `द्रमिड-व्याख्या (GPT 6 Sol.)` into
/// `(preamble, Vec<(sanskrit_probe, segment_body)>)` where each verse starts at its
/// Sanskrit verse block (or immediately preceding bold speaker line like `**ब्रह्मोवाच— ...**`).
pub fn split_bRhad_brahma_translation(body: &str) -> (String, Vec<(String, String)>) {
    let paras: Vec<&str> = re_r(r"\n\s*\n+").split(body.trim()).collect();
    let has_deva = |s: &str| s.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c));
    let is_speaker_hdr = |s: &str| {
        let t = s.trim();
        t.starts_with("**") && t.ends_with("**") && (t.contains("उवाच") || t.contains("ऊचुः") || t.contains("said"))
    };
    let is_verse_para = |s: &str| {
        let t = s.trim();
        has_deva(t) && t.contains('॥') && !t.starts_with("**अथ ") && !t.starts_with("**Chapter")
    };

    let mut groups: Vec<(Option<String>, String, Vec<String>)> = Vec::new();
    let mut preamble_parts: Vec<String> = Vec::new();
    let mut pending_speaker: Option<String> = None;

    for raw_p in paras {
        let p = raw_p.trim();
        if p.is_empty() {
            continue;
        }
        if is_speaker_hdr(p) {
            pending_speaker = Some(p.to_string());
            continue;
        }
        if is_verse_para(p) {
            let sp = pending_speaker.take();
            groups.push((sp, p.to_string(), Vec::new()));
        } else if let Some(last) = groups.last_mut() {
            if let Some(sp) = pending_speaker.take() {
                last.2.push(sp);
            }
            last.2.push(p.to_string());
        } else {
            if let Some(sp) = pending_speaker.take() {
                preamble_parts.push(sp);
            }
            preamble_parts.push(p.to_string());
        }
    }
    if let Some(sp) = pending_speaker {
        if let Some(last) = groups.last_mut() {
            last.2.push(sp);
        } else {
            preamble_parts.push(sp);
        }
    }

    let segs = groups
        .into_iter()
        .map(|(sp, skt, rest)| {
            let mut parts: Vec<String> = Vec::new();
            if let Some(s) = sp {
                parts.push(s);
            }
            parts.push(skt.clone());
            parts.extend(rest);
            (skt, parts.join("\n\n"))
        })
        .collect();
    (preamble_parts.join("\n\n"), segs)
}

/// Fix one `bRhad-brahma-saMhitA/4/{06..10}.md` file.
pub fn fix_bRhad_brahma_file(md_text: &str) -> Result<String, String> {
    let g6_list = extract_detail_bodies(md_text, "GPT 6 Sol.");
    let dr_list = extract_detail_bodies(md_text, "द्रमिड-व्याख्या (GPT 6 Sol.)");
    if g6_list.is_empty() && dr_list.is_empty() {
        return Ok(md_text.to_string());
    }
    let clean_host = strip_detail_blocks_by_title(
        md_text,
        &["GPT 6 Sol.", "द्रमिड-व्याख्या (GPT 6 Sol.)"],
    );
    let mula_blocks = md_details::parse_details(&clean_host, None, true, false, true, true)
        .map_err(|e| e.to_string())?;
    let mula_bodies: Vec<String> = mula_blocks
        .into_iter()
        .filter(|b| b.title.starts_with("मूलम्"))
        .map(|b| b.body)
        .collect();
    let n = mula_bodies.len();
    if n == 0 {
        return Err("no मूलम् blocks found".to_string());
    }
    let mut per_cluster: Vec<Vec<(String, String)>> = vec![Vec::new(); n];

    if let Some(g6_raw) = g6_list.first() {
        let (pre, segs) = split_bRhad_brahma_translation(g6_raw);
        let aligned = align_sanskrit_quoted_segments_to_mulas(&mula_bodies, &segs, true, Some(&pre));
        for (i, chunks) in aligned.into_iter().enumerate() {
            if !chunks.is_empty() {
                per_cluster[i].push(("GPT 6 Sol.".to_string(), chunks.join("\n\n")));
            }
        }
    }
    if let Some(dr_raw) = dr_list.first() {
        let (pre, segs) = split_bRhad_brahma_translation(dr_raw);
        let aligned = align_sanskrit_quoted_segments_to_mulas(&mula_bodies, &segs, true, Some(&pre));
        for (i, chunks) in aligned.into_iter().enumerate() {
            if !chunks.is_empty() {
                per_cluster[i].push(("द्रमिड-व्याख्या (GPT 6 Sol.)".to_string(), chunks.join("\n\n")));
            }
        }
    }

    inject_layers_into_mula_clusters(
        &clean_host,
        &per_cluster,
        &[],
        false,
        true,
    )
}

/// Monotonic DP alignment of English commentary paragraphs (`dramida_body`) onto
/// `(mula_body + gpt6_en_body)` verse clusters, used for `ahirbudhnya-saMhitA` `01..07.md`.
pub fn fix_ahirbudhnya_dramida_file(md_text: &str) -> Result<String, String> {
    let dr_list = extract_detail_bodies(md_text, "द्रमिड-व्याख्या (GPT 5.6 Sol.)");
    if dr_list.is_empty() {
        return Ok(md_text.to_string());
    }
    let dr_raw = &dr_list[0];
    let clean_host = strip_detail_blocks_by_title(md_text, &["द्रमिड-व्याख्या (GPT 5.6 Sol.)"]);
    let clean_host = re_r(r"\n+## द्रमिड-व्याख्या\s*$")
        .replace(&clean_host, "\n")
        .into_owned();

    // Parse clusters (each `सर्वाष् टीकाः` holding `GPT 6 Sol.` + `मूलम्`)
    let top = md_details::parse_details(&clean_host, None, true, false, false, false)
        .map_err(|e| e.to_string())?;
    let mut cluster_tokens: Vec<HashSet<String>> = Vec::new();
    for blk in &top {
        if blk.title == "सर्वाष् टीकाः" {
            let kids = md_details::parse_details(&blk.body_raw, None, false, false, false, false)
                .unwrap_or_default();
            if kids.iter().any(|k| k.title.starts_with("मूलम्")) {
                let mut combined = String::new();
                for k in &kids {
                    combined.push(' ');
                    combined.push_str(&k.body);
                    // Include Sanskrit transliterated to IAST so Sanskrit words match English IAST words!
                    if k.title.starts_with("मूलम्") {
                        let tr = sanscript::transliterate(
                            &clean_sanskrit_surface(&k.body),
                            sanscript::Scheme::Devanagari,
                            sanscript::Scheme::Iast,
                        );
                        combined.push(' ');
                        combined.push_str(&tr);
                    }
                }
                cluster_tokens.push(english_tokens(&combined).into_iter().collect());
            }
        }
    }
    let n = cluster_tokens.len();
    if n == 0 {
        return Err("no clusters found in ahirbudhnya file".to_string());
    }

    // Group dramida paragraphs: attach standalone bold headings/page markers to following paragraph
    let raw_paras: Vec<&str> = re_r(r"\n\s*\n+").split(dr_raw.trim()).collect();
    let mut units: Vec<String> = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    for rp in raw_paras {
        let p = rp.trim();
        if p.is_empty() {
            continue;
        }
        let is_bold_hdr = p.starts_with("**") && p.ends_with("**") && !p[2..p.len() - 2].contains("**") && p.len() < 220;
        if is_bold_hdr {
            pending.push(p.to_string());
        } else {
            if !pending.is_empty() {
                let mut joined = pending.join("\n\n");
                joined.push_str("\n\n");
                joined.push_str(p);
                units.push(joined);
                pending.clear();
            } else {
                units.push(p.to_string());
            }
        }
    }
    if !pending.is_empty() {
        if let Some(last) = units.last_mut() {
            last.push_str("\n\n");
            last.push_str(&pending.join("\n\n"));
        } else {
            units.push(pending.join("\n\n"));
        }
    }

    let m = units.len();
    if m == 0 {
        return Ok(clean_host);
    }

    // Monotonic DP: assign each unit u in 0..m to cluster c in 0..n (non-decreasing).
    // Score = lexical overlap + gentle pacing bonus near expected linear position.
    let unit_toks: Vec<Vec<String>> = units.iter().map(|u| english_tokens(u)).collect();
    let mut dp = vec![vec![f64::NEG_INFINITY; n]; m];
    let mut parent = vec![vec![0usize; n]; m];

    let unit_score = |u: usize, c: usize| -> f64 {
        let overlap = unit_toks[u]
            .iter()
            .filter(|t| cluster_tokens[c].contains(*t))
            .count() as f64;
        let expected_c = (u as f64 / m as f64) * (n.saturating_sub(1) as f64);
        let pace_pen = ((c as f64 - expected_c).abs() / (n.max(1) as f64)) * 1.5;
        overlap * 1.5 - pace_pen
    };

    for c in 0..n {
        dp[0][c] = unit_score(0, c);
    }
    for u in 1..m {
        let mut best_prev = f64::NEG_INFINITY;
        let mut best_pc = 0usize;
        for c in 0..n {
            if dp[u - 1][c] > best_prev {
                best_prev = dp[u - 1][c];
                best_pc = c;
            }
            let sc = unit_score(u, c);
            dp[u][c] = best_prev + sc;
            parent[u][c] = best_pc;
        }
    }
    let mut best_end_c = n - 1;
    let mut best_total = f64::NEG_INFINITY;
    for c in 0..n {
        if dp[m - 1][c] > best_total {
            best_total = dp[m - 1][c];
            best_end_c = c;
        }
    }
    let mut assign = vec![0usize; m];
    let mut cur_c = best_end_c;
    for u in (0..m).rev() {
        assign[u] = cur_c;
        if u > 0 {
            cur_c = parent[u][cur_c];
        }
    }

    let mut per_cluster: Vec<Vec<(String, String)>> = vec![Vec::new(); n];
    let mut buckets: Vec<Vec<String>> = vec![Vec::new(); n];
    for (u, &c) in assign.iter().enumerate() {
        buckets[c].push(units[u].clone());
    }
    for c in 0..n {
        if !buckets[c].is_empty() {
            per_cluster[c].push((
                "द्रमिड-व्याख्या (GPT 5.6 Sol.)".to_string(),
                buckets[c].join("\n\n"),
            ));
        }
    }

    inject_layers_into_mula_clusters(&clean_host, &per_cluster, &[], true, false)
}

/// Split a `brahma-purANam/mUlam/{234..245}.md` file's trailing `GPT 6 Sol.` block into
/// per-verse translations matched to `मूलम्`.
pub fn fix_brahma_purana_file(md_text: &str, ch_num: usize) -> Result<String, String> {
    let g6_list = extract_detail_bodies(md_text, "GPT 6 Sol.");
    if g6_list.is_empty() {
        return Ok(md_text.to_string());
    }
    let g6_raw = &g6_list[0];
    let clean_host = strip_detail_blocks_by_title(md_text, &["GPT 6 Sol."]);
    let mula_blocks = md_details::parse_details(&clean_host, None, true, false, true, true)
        .map_err(|e| e.to_string())?;
    let mula_bodies: Vec<String> = mula_blocks
        .into_iter()
        .filter(|b| b.title.starts_with("मूलम्"))
        .map(|b| b.body)
        .collect();
    if mula_bodies.is_empty() {
        return Err("no मूलम् blocks found".to_string());
    }

    // Parse `**{ch}.{v}**` blocks inside `GPT 6 Sol.`
    let hdr_re = re_r(&format!(r"(?m)^\*\*{}\.(\d+)\*\*\s*$", ch_num));
    let mut matches: Vec<(usize, usize, usize)> = Vec::new(); // (byte_start, byte_end_hdr, vnum)
    for cap in hdr_re.captures_iter(g6_raw) {
        let m0 = cap.get(0).unwrap();
        let vnum = cap.get(1).unwrap().as_str().parse::<usize>().unwrap_or(0);
        matches.push((m0.start(), m0.end(), vnum));
    }
    if matches.is_empty() {
        return Err(format!("no **{ch_num}.N** verse headers in GPT 6 Sol."));
    }

    let preamble = g6_raw[..matches[0].0].trim();
    let mut segs: Vec<(String, String)> = Vec::new();
    for idx in 0..matches.len() {
        let s = matches[idx].0;
        let e = if idx + 1 < matches.len() {
            matches[idx + 1].0
        } else {
            g6_raw.len()
        };
        let chunk = g6_raw[s..e].trim();
        // Extract Sanskrit under **मूल:** if present as probe, else verse number
        let probe = if let Some(cap) = re_f(r"(?s)\*\*मूल:\*\*\s*(.*?)\s*\*\*Translation:\*\*")
            .captures(chunk)
            .ok()
            .flatten()
        {
            cap.get(1).unwrap().as_str().to_string()
        } else {
            format!("॥ {} ॥", matches[idx].2)
        };
        // Keep English translation (plus any colophon/extra note), stripping redundant Sanskrit **मूल:** copy
        let cleaned_chunk = re_f(r"(?s)\*\*मूल:\*\*\s*.*?\*\*Translation:\*\*\s*")
            .replace(chunk, "")
            .into_owned();
        let cleaned_chunk = re_r(&format!(r"^\*\*{}\.\d+\*\*\s*", ch_num))
            .replace(&cleaned_chunk, "")
            .trim()
            .to_string();
        let cleaned_chunk = re_r(r"\n+---\s*$").replace(&cleaned_chunk, "").trim().to_string();
        segs.push((probe, cleaned_chunk));
    }

    // Match each seg by verse number in mula (`॥ N ॥`) or skeleton similarity!
    let mut per_cluster: Vec<Vec<(String, String)>> = vec![Vec::new(); mula_bodies.len()];
    let mula_nums: Vec<Option<usize>> = mula_bodies
        .iter()
        .map(|mb| {
            re_r(r"॥\s*([०-९0-9]+)\s*॥")
                .captures_iter(mb)
                .last()
                .and_then(|c| parse_indic_int(c.get(1).unwrap().as_str()))
        })
        .collect();
    let mula_comp: Vec<String> = mula_bodies.iter().map(|m| compact_deva(m)).collect();

    if !preamble.is_empty() {
        // Put chapter header/preamble on cluster 0
        let clean_pre = re_r(r"^\*\*Chapter.*?\*\*\s*\n+").replace(preamble, "").trim().to_string();
        if !clean_pre.is_empty() {
            per_cluster[0].push(("GPT 6 Sol.".to_string(), clean_pre));
        }
    }
    let mut cursor = 0usize;
    for (idx, (probe, body)) in segs.iter().enumerate() {
        let vnum = matches[idx].2;
        let p_comp = compact_deva(probe);
        let mut chosen: Option<usize> = None;
        for j in cursor..mula_bodies.len() {
            if mula_nums[j] == Some(vnum) {
                chosen = Some(j);
                break;
            }
        }
        if chosen.is_none() && !p_comp.is_empty() {
            let mut best_s = 0.25f64;
            for j in cursor..mula_bodies.len() {
                let s = deva_similarity(&p_comp, &mula_comp[j]);
                if s > best_s {
                    best_s = s;
                    chosen = Some(j);
                }
            }
        }
        let tgt = chosen.unwrap_or_else(|| cursor.min(mula_bodies.len() - 1));
        if let Some(existing) = per_cluster[tgt].first_mut() {
            existing.1.push_str("\n\n");
            existing.1.push_str(body);
        } else {
            per_cluster[tgt].push(("GPT 6 Sol.".to_string(), body.clone()));
        }
        cursor = tgt;
    }

    inject_layers_into_mula_clusters(&clean_host, &per_cluster, &[], false, true)
}

/// Split a giant single-`मूलम्` / bare Sanskrit text by locating each verse's opening
/// Devanagari probe using virāma/sandhi/anusvāra-normalized SLP1 matching.
pub fn split_sanskrit_by_verse_probes(
    sanskrit_text: &str,
    verse_probes: &[(String, String)], // (label, sanskrit_verse_or_opening)
) -> Result<(String, Vec<(String, String)>), String> {
    // Mask out `+++(...)+++` glosses and `[^...]: ...` footnote definitions so they don't break probe matching!
    let mut masked = sanskrit_text.to_string();
    let gloss_re = re_r(r"\+\+\+[^\n]*?\+\+\+");
    let mut mask_ranges: Vec<(usize, usize)> = Vec::new();
    for m in gloss_re.find_iter(sanskrit_text) {
        mask_ranges.push((m.start(), m.end()));
    }
    let fn_re = re_r(r"(?m)^\[\^[^\]]+\]:.*$");
    for m in fn_re.find_iter(sanskrit_text) {
        mask_ranges.push((m.start(), m.end()));
    }
    // Replace masked spans with spaces of matching byte length? Even simpler: check containment when building lines!
    let _ = &mut masked;
    let in_masked = |bi: usize| -> bool {
        mask_ranges.iter().any(|&(s, e)| s <= bi && bi < e)
    };

    let norm_slp = |s: &str| -> String {
        let bare = clean_sanskrit_surface(s);
        let slp = crate::sanskrit::accent::sandhi_check::devanagari_to_slp1(&bare);
        slp.chars()
            .filter_map(|c| {
                if c.is_ascii_alphabetic() {
                    let lc = match c {
                        'M' | 'N' | 'Y' | 'R' | 'n' | 'm' => 'M',
                        'a' | 'A' => 'a', // tolerate a/A OCR sandhi variance slightly? Keep distinct or normalize? Better keep case except nasals!
                        _ => c,
                    };
                    // Wait: keep vowels distinct except nasal/visarga; only collapse M/N/Y/R/n/m -> M?
                    // Collapsing `n`/`m` would collapse real n/m! Collapse ONLY `M|N|Y|R` (anusvara/velar/palatal/retroflex nasals) -> `M`!
                    let _ = lc;
                    Some(match c {
                        'M' | 'N' | 'Y' | 'R' => 'M',
                        _ => c,
                    })
                } else {
                    None
                }
            })
            .collect()
    };

    // Build normalized SLP1 stream of `sanskrit_text` (excluding masked spans) mapping each SLP1 byte back to raw Devanagari line start!
    let mut slp_chars: Vec<char> = Vec::new();
    let mut slp_raw_byte: Vec<usize> = Vec::new();
    let mut cur_line_start = 0usize;
    for line in sanskrit_text.split_inclusive('\n') {
        let line_len = line.len();
        if !in_masked(cur_line_start) {
            // Collect non-masked parts of line
            let mut clean_line = String::new();
            let mut bi = cur_line_start;
            for ch in line.chars() {
                if !in_masked(bi) {
                    clean_line.push(ch);
                }
                bi += ch.len_utf8();
            }
            let slp_l = norm_slp(&clean_line);
            for sc in slp_l.chars() {
                slp_chars.push(sc);
                slp_raw_byte.push(cur_line_start);
            }
        }
        cur_line_start += line_len;
    }
    let slp_str: String = slp_chars.iter().collect();

    let mut cut_bytes: Vec<(usize, String)> = Vec::new();
    let mut search_idx = 0usize;

    for (label, probe_raw) in verse_probes {
        let full_p = norm_slp(probe_raw);
        let p_chars: Vec<char> = full_p.chars().collect();
        if p_chars.len() < 4 {
            continue;
        }
        let mut found_pos: Option<usize> = None;
        let hay = &slp_str[search_idx..];
        for take_len in [22usize, 14, 9] {
            if p_chars.len() >= take_len {
                let needle: String = p_chars[..take_len].iter().collect();
                if let Some(rel_b) = hay.find(&needle) {
                    if rel_b < 8000 {
                        found_pos = Some(search_idx + rel_b);
                        break;
                    }
                }
            }
        }
        if found_pos.is_none() && p_chars.len() >= 24 {
            let needle: String = p_chars[6..18].iter().collect();
            if let Some(rel_b) = hay.find(&needle) {
                if rel_b < 8000 {
                    found_pos = Some((search_idx + rel_b).saturating_sub(6));
                }
            }
        }
        if found_pos.is_none() && p_chars.len() >= 18 {
            // Second half of verse (first pāda might have been OCR-garbled)
            let mid = p_chars.len() / 2;
            let end_s = (mid + 12).min(p_chars.len());
            if end_s - mid >= 8 {
                let needle: String = p_chars[mid..end_s].iter().collect();
                if let Some(rel_b) = hay.find(&needle) {
                    if rel_b < 8000 {
                        found_pos = Some((search_idx + rel_b).saturating_sub(mid));
                    }
                }
            }
        }
        if let Some(cp) = found_pos {
            let raw_b = slp_raw_byte[cp];
            if cut_bytes.last().map(|(pb, _)| raw_b > *pb).unwrap_or(true) {
                cut_bytes.push((raw_b, label.clone()));
                search_idx = cp + 4;
            }
        }
    }

    if cut_bytes.is_empty() {
        return Err("could not locate any verse probes in sanskrit text".to_string());
    }

    let preamble = sanskrit_text[..cut_bytes[0].0].trim().to_string();
    let mut slices: Vec<(String, String)> = Vec::new();
    for i in 0..cut_bytes.len() {
        let s = cut_bytes[i].0;
        let e = if i + 1 < cut_bytes.len() {
            cut_bytes[i + 1].0
        } else {
            sanskrit_text.len()
        };
        slices.push((cut_bytes[i].1.clone(), sanskrit_text[s..e].trim().to_string()));
    }
    Ok((preamble, slices))
}

/// Split a `bhAradvAja-saMhitA` `GPT 6 Sol.` block into per-chapter sections:
/// `(section_key, chapter_preamble, Vec<(verse_num_str, sloka_probe, full_en_translation)>)`.
pub fn parse_bharadvaja_gpt6_sections(
    g6_raw: &str,
) -> Vec<(String, String, Vec<(String, String, String)>)> {
    let sec_re = re_r(r"(?m)^\*\*(?:Chapter \d+|Pariśiṣṭa — Adhyāya \d+)[^\n]*\*\*");
    let mut sec_spans: Vec<(usize, String)> = Vec::new();
    for m in sec_re.find_iter(g6_raw) {
        let title = m.as_str();
        let key = if title.contains("Chapter 4") {
            "ch4".to_string()
        } else if title.contains("Adhyāya 1") {
            "p1".to_string()
        } else if title.contains("Adhyāya 2") {
            "p2".to_string()
        } else if title.contains("Adhyāya 3") {
            "p3".to_string()
        } else if title.contains("Adhyāya 4") {
            "p4".to_string()
        } else {
            "ch".to_string()
        };
        sec_spans.push((m.start(), key));
    }
    if sec_spans.is_empty() {
        sec_spans.push((0, "ch".to_string()));
    }
    let mut out = Vec::new();
    let verse_re = re_r(r"(?m)^\*\*Verse (\d+[A-Za-z]?)\*\*\s*$");
    for si in 0..sec_spans.len() {
        let s = sec_spans[si].0;
        let e = if si + 1 < sec_spans.len() {
            sec_spans[si + 1].0
        } else {
            g6_raw.len()
        };
        let chunk = &g6_raw[s..e];
        let vmatches: Vec<(usize, String)> = verse_re
            .captures_iter(chunk)
            .map(|c| (c.get(0).unwrap().start(), c.get(1).unwrap().as_str().to_string()))
            .collect();
        if vmatches.is_empty() {
            continue;
        }
        let pre = chunk[..vmatches[0].0].trim().to_string();
        let mut verses = Vec::new();
        for vi in 0..vmatches.len() {
            let vs = vmatches[vi].0;
            let ve = if vi + 1 < vmatches.len() {
                vmatches[vi + 1].0
            } else {
                chunk.len()
            };
            let vchunk = chunk[vs..ve].trim();
            // Extract Devanagari probe between **Śloka — Devanāgarī mūlam** and **Translation
            let probe = re_f(r"(?s)\*\*Śloka[^*]*\*\*\s*(.*?)\s*\*\*Translation")
                .captures(vchunk)
                .ok()
                .flatten()
                .map(|c| c.get(1).unwrap().as_str().trim().to_string())
                .unwrap_or_default();
            // Keep clean translation without re-printing the Devanagari sloka!
            let en_only = re_f(r"(?s)^\*\*Verse [^\n]+\*\*\s*\n+(?:\*\*Śloka[^*]*\*\*\s*.*?\n+(?=\*\*Translation))?")
                .replace(vchunk, "")
                .trim()
                .to_string();
            verses.push((vmatches[vi].1.clone(), probe, en_only));
        }
        out.push((sec_spans[si].1.clone(), pre, verses));
    }
    out
}

/// Transform a `bhAradvAja-saMhitA` chapter (either single-block `विश्वास-प्रस्तुतिः`/`मूलम्` or bare Sanskrit)
/// into per-verse clusters interleaved with `GPT 6 Sol.`!
pub fn build_bharadvaja_chapter_md(
    host_md: &str,
    chap_preamble_en: &str,
    verses: &[(String, String, String)], // (vnum, probe, en_translation)
) -> Result<String, String> {
    let fm = re_r(r"(?s)\A\+\+\+.*?\+\+\+\s*").find(host_md).map(|m| m.as_str()).unwrap_or("");
    let body = &host_md[fm.len()..];

    // Extract original Sanskrit (from `मूलम्` if wrapped, else bare body) and separate any `विश्वास-टिप्पनी` blocks
    let top = md_details::parse_details(body, None, true, false, false, false).unwrap_or_default();
    let mut preserved_notes: Vec<String> = Vec::new();
    for b in &top {
        if b.title.contains("टिप्पनी") {
            preserved_notes.push(b.raw.clone());
        }
    }
    let mulas = extract_detail_bodies(body, "मूलम्");
    let sanskrit_raw = if !mulas.is_empty() {
        mulas[0].clone()
    } else {
        strip_detail_blocks_by_title(body, &["विश्वास-टिप्पनी"])
    };

    // Also inspect `विश्वास-प्रस्तुतिः` if it differs from `मूलम्`
    let vps = extract_detail_bodies(body, "विश्वास-प्रस्तुतिः");
    let vp_raw = if !vps.is_empty() { vps[0].clone() } else { sanskrit_raw.clone() };

    let probes: Vec<(String, String)> = verses
        .iter()
        .map(|(vn, pr, _)| (vn.clone(), pr.clone()))
        .collect();
    let (skt_pre, skt_slices) = split_sanskrit_by_verse_probes(&sanskrit_raw, &probes)?;
    let (_, vp_slices) = if vp_raw == sanskrit_raw {
        (skt_pre.clone(), skt_slices.clone())
    } else {
        split_sanskrit_by_verse_probes(&vp_raw, &probes).unwrap_or_else(|_| (skt_pre.clone(), skt_slices.clone()))
    };

    // Map each slice label back to its verse translation
    let mut en_by_v: HashMap<String, String> = HashMap::new();
    for (vn, _, en) in verses {
        en_by_v.insert(vn.clone(), en.clone());
    }

    let mut out = String::new();
    out.push_str(fm.trim_end());
    out.push_str("\n\n");
    if !preserved_notes.is_empty() {
        out.push_str(&preserved_notes.join("\n\n"));
        out.push_str("\n\n");
    }
    if !skt_pre.trim().is_empty() {
        out.push_str(skt_pre.trim());
        out.push_str("\n\n");
    }
    if !chap_preamble_en.trim().is_empty() {
        out.push_str(&format!(
            "<details><summary>GPT 6 Sol. - अवतारिका</summary>\n\n{}\n</details>\n\n",
            chap_preamble_en.trim()
        ));
    }

    for (idx, ((vn, mu_txt), (_, vp_txt))) in skt_slices.iter().zip(vp_slices.iter()).enumerate() {
        let en_txt = en_by_v.get(vn).cloned().unwrap_or_default();
        // Split śloka from Sanskrit commentary if possible (after first `॥<deva_digits>॥`)
        let (sloka_mu, comm_mu) = split_sloka_and_tika(mu_txt);
        let (sloka_vp, comm_vp) = split_sloka_and_tika(vp_txt);

        // Emit `विश्वास-प्रस्तुतिः` (śloka + commentary if present, or clean śloka)
        // Keeping full VP verse+comm inside विश्वास-प्रस्तुतिः OR śloka in VP+मूलम् and comm in सरयूप्रसादमिश्रः - टीका?
        // Separating śloka into VP+मूलम् and commentary into `सरयूप्रसादमिश्रः - टीका` preserves 100% of original text cleanly!
        let _ = (idx, comm_vp);
        out.push_str(&format!(
            "<details open><summary>विश्वास-प्रस्तुतिः - {vn}</summary>\n\n{}\n</details>\n\n",
            sloka_vp.trim()
        ));
        out.push_str("<details><summary>सर्वाष् टीकाः</summary>\n\n");
        if !en_txt.is_empty() {
            out.push_str(&format!(
                "<details><summary>GPT 6 Sol.</summary>\n\n{}\n</details>\n\n",
                en_txt.trim()
            ));
        }
        out.push_str(&format!(
            "<details><summary>मूलम् - {vn}</summary>\n\n{}\n</details>",
            sloka_mu.trim()
        ));
        if !comm_mu.trim().is_empty() {
            out.push_str(&format!(
                "\n\n<details><summary>सरयूप्रसादमिश्रः - टीका</summary>\n\n{}\n</details>",
                comm_mu.trim()
            ));
        }
        out.push_str("\n\n</details>\n\n");
    }

    let final_md = format!("{}\n", re_r(r"\n{3,}").replace_all(&out, "\n\n").trim_end());
    if !md_details::has_balanced_details(&final_md, false) {
        return Err("unbalanced details in bharadvaja chapter".to_string());
    }
    Ok(final_md)
}

fn split_sloka_and_tika(chunk: &str) -> (String, String) {
    // Find first `॥ <deva/ascii digits> ॥` followed by `\n\n` (where commentary begins)
    if let Some(m) = re_r(r"(?m)॥\s*[०-९0-9]+\s*॥\s*$").find(chunk) {
        let after = chunk[m.end()..].trim();
        if !after.is_empty() {
            return (chunk[..m.end()].trim().to_string(), after.to_string());
        }
    }
    (chunk.trim().to_string(), String::new())
}

/// Split `saMvit-prakAshaH` `GPT 6 Sol.` & `व्याख्या (GPT 6 Sol.)` by prakaraṇa `1..7` and verse `1..N`,
/// redistributing trailing `[^N]: ...` footnote definitions into each referencing verse!
pub fn parse_samvit_entries(raw: &str) -> HashMap<(usize, usize), (String, String)> {
    // Separate trailing footnote definitions block if present (e.g. `[^1]: ...`)
    let mut body_part = raw;
    let mut fn_defs: HashMap<String, String> = HashMap::new();
    if let Some(m_fn) = re_r(r"(?m)^\[\^1\]:\s").find(raw) {
        body_part = raw[..m_fn.start()].trim_end();
        let fn_tail = &raw[m_fn.start()..];
        let def_re = re_r(r"(?m)^(\[\^[^\]]+\]):\s*(.+)$");
        for cap in def_re.captures_iter(fn_tail) {
            fn_defs.insert(
                cap.get(1).unwrap().as_str().to_string(),
                cap.get(2).unwrap().as_str().trim().to_string(),
            );
        }
    }

    let hdr_re = re_r(r"(?m)^\*\*([1-7])\.(\d+)(?:\s*\([^*\n]+\))?\*\*\s*$");
    let matches: Vec<(usize, usize, usize, usize)> = hdr_re
        .captures_iter(body_part)
        .map(|c| {
            let m0 = c.get(0).unwrap();
            let s = c.get(1).unwrap().as_str().parse::<usize>().unwrap();
            let v = c.get(2).unwrap().as_str().parse::<usize>().unwrap();
            (m0.start(), m0.end(), s, v)
        })
        .collect();
    let fn_ref_re = re_r(r"\[\^([^\]]+)\]");
    let mut map = HashMap::new();
    for idx in 0..matches.len() {
        let (_, hdr_end, sec, ver) = matches[idx];
        let next_s = if idx + 1 < matches.len() {
            matches[idx + 1].0
        } else {
            body_part.len()
        };
        let chunk = body_part[hdr_end..next_s].trim();
        let paras: Vec<&str> = re_r(r"\n\s*\n+").split(chunk).collect();
        let mut probe = String::new();
        let mut body_parts: Vec<String> = Vec::new();
        let mut taken_skt = false;
        for p in paras {
            let pt = p.trim();
            if !taken_skt
                && pt.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
                && !pt.starts_with("**")
                && !pt.starts_with("[^")
            {
                probe = pt.to_string();
                taken_skt = true;
            } else if !pt.is_empty() {
                body_parts.push(pt.to_string());
            }
        }
        let mut joined = body_parts.join("\n\n");
        // Attach referenced footnotes directly inside this verse block (with `[N]` instead of `[^N]`)
        let mut local_notes: Vec<String> = Vec::new();
        let mut seen_fn: HashSet<String> = HashSet::new();
        for cap in fn_ref_re.captures_iter(&joined) {
            let tag = format!("[^{}]", cap.get(1).unwrap().as_str());
            if seen_fn.insert(tag.clone()) {
                if let Some(def) = fn_defs.get(&tag) {
                    let num = cap.get(1).unwrap().as_str();
                    local_notes.push(format!("[{num}] {def}"));
                }
            }
        }
        joined = fn_ref_re.replace_all(&joined, "[$1]").into_owned();
        if !local_notes.is_empty() {
            joined.push_str("\n\n");
            joined.push_str(&local_notes.join("  \n"));
        }
        map.insert((sec, ver), (probe, joined));
    }
    map
}

pub fn build_samvit_prakarana_md(
    host_md: &str,
    sec: usize,
    g6_map: &HashMap<(usize, usize), (String, String)>,
    vy_map: &HashMap<(usize, usize), (String, String)>,
) -> Result<String, String> {
    let fm = re_r(r"(?s)\A\+\+\+.*?\+\+\+\s*").find(host_md).map(|m| m.as_str()).unwrap_or("");
    let body = &host_md[fm.len()..];
    let mulas = extract_detail_bodies(body, "मूलम्");
    let sanskrit_raw = if !mulas.is_empty() {
        mulas[0].clone()
    } else {
        body.to_string()
    };
    let vps = extract_detail_bodies(body, "विश्वास-प्रस्तुतिः");
    let vp_raw = if !vps.is_empty() { vps[0].clone() } else { sanskrit_raw.clone() };

    let mut verses: Vec<usize> = g6_map
        .keys()
        .filter(|&&(s, _)| s == sec)
        .map(|&(_, v)| v)
        .collect();
    verses.sort_unstable();
    if verses.is_empty() {
        return Err(format!("no verses found for samvit section {sec}"));
    }
    let probes: Vec<(String, String)> = verses
        .iter()
        .map(|&v| {
            let p = g6_map.get(&(sec, v)).map(|x| x.0.clone()).unwrap_or_default();
            (format!("{sec}.{v}"), p)
        })
        .collect();

    let (skt_pre, skt_slices) = split_sanskrit_by_verse_probes(&sanskrit_raw, &probes)?;
    let (_, vp_slices) = if vp_raw == sanskrit_raw {
        (skt_pre.clone(), skt_slices.clone())
    } else {
        split_sanskrit_by_verse_probes(&vp_raw, &probes).unwrap_or_else(|_| (skt_pre.clone(), skt_slices.clone()))
    };

    let mut out = String::new();
    out.push_str(fm.trim_end());
    out.push_str("\n\n");
    if !skt_pre.trim().is_empty() {
        out.push_str(skt_pre.trim());
        out.push_str("\n\n");
    }

    // Attach any unmatched verse translations (whose probe didn't trigger its own split) to the preceding matched slice so ZERO translation text is lost.
    let mut matched_vers: Vec<usize> = skt_slices
        .iter()
        .filter_map(|(lbl, _)| lbl.split('.').nth(1).and_then(|s| s.parse::<usize>().ok()))
        .collect();
    if matched_vers.is_empty() {
        return Err("no matched verses in samvit".to_string());
    }
    let mut grouped_g6: Vec<Vec<String>> = vec![Vec::new(); skt_slices.len()];
    let mut grouped_vy: Vec<Vec<String>> = vec![Vec::new(); skt_slices.len()];
    let mut m_idx = 0usize;
    for &ver in &verses {
        while m_idx + 1 < matched_vers.len() && matched_vers[m_idx + 1] <= ver {
            m_idx += 1;
        }
        if let Some((_, g6_b)) = g6_map.get(&(sec, ver)) {
            if !g6_b.trim().is_empty() {
                grouped_g6[m_idx].push(g6_b.trim().to_string());
            }
        }
        if let Some((_, vy_b)) = vy_map.get(&(sec, ver)) {
            if !vy_b.trim().is_empty() {
                grouped_vy[m_idx].push(vy_b.trim().to_string());
            }
        }
    }
    let _ = &mut matched_vers;

    for (idx, ((lbl, mu_txt), (_, vp_txt))) in skt_slices.iter().zip(vp_slices.iter()).enumerate() {
        let g6_b = grouped_g6[idx].join("\n\n");
        let vy_b = grouped_vy[idx].join("\n\n");
        out.push_str(&format!(
            "<details open><summary>विश्वास-प्रस्तुतिः - {lbl}</summary>\n\n{}\n</details>\n\n",
            vp_txt.trim()
        ));
        out.push_str("<details><summary>सर्वाष् टीकाः</summary>\n\n");
        if !g6_b.trim().is_empty() {
            out.push_str(&format!(
                "<details><summary>GPT 6 Sol.</summary>\n\n{}\n</details>\n\n",
                g6_b.trim()
            ));
        }
        out.push_str(&format!(
            "<details><summary>मूलम् - {lbl}</summary>\n\n{}\n</details>",
            mu_txt.trim()
        ));
        if !vy_b.trim().is_empty() {
            out.push_str(&format!(
                "\n\n<details><summary>व्याख्या (GPT 6 Sol.)</summary>\n\n{}\n</details>",
                vy_b.trim()
            ));
        }
        out.push_str("\n\n</details>\n\n");
    }

    let final_md = format!("{}\n", re_r(r"\n{3,}").replace_all(&out, "\n\n").trim_end());
    if !md_details::has_balanced_details(&final_md, false) {
        return Err("unbalanced details in samvit prakarana".to_string());
    }
    Ok(final_md)
}

/// Transform a `rAmAyaNam` Govindarāja Bālakāṇḍa sarga file (`001..040.md`) into per-verse
/// clusters (`विश्वास-प्रस्तुतिः - 1.S.V`, `सर्वाष् टीकाः` -> `गोविन्दराजः (GPT 5.6 Sol.)`, `मूलम् - 1.S.V`, `गोविन्दराजः - टीका`).
pub fn fix_ramayana_govindaraja_file(md_text: &str) -> Result<String, String> {
    let g_list = extract_detail_bodies(md_text, "गोविन्दराजः (GPT 5.6 Sol.)");
    if g_list.is_empty() {
        return Ok(md_text.to_string());
    }
    let g_raw = &g_list[0];
    let fm = re_r(r"(?s)\A\+\+\+.*?\+\+\+\s*").find(md_text).map(|m| m.as_str()).unwrap_or("");
    let body = &md_text[fm.len()..];

    let clean_body = strip_detail_blocks_by_title(body, &["गोविन्दराजः (GPT 5.6 Sol.)"]);
    let mulas = extract_detail_bodies(&clean_body, "मूलम्");
    let vps = extract_detail_bodies(&clean_body, "विश्वास-प्रस्तुतिः");
    let sanskrit_raw = if !mulas.is_empty() {
        mulas[0].clone()
    } else {
        clean_body.clone()
    };
    let vp_raw = if !vps.is_empty() {
        vps[0].clone()
    } else {
        sanskrit_raw.clone()
    };

    // Parse `**1.S.V**` (or `**1.S.V–W**`) verse sections in `गोविन्दराजः (GPT 5.6 Sol.)`
    let hdr_re = re_r(r"(?m)^\*\*(1\.\d+\.\d+(?:[-–]\d+)?)\*\*\s*$");
    let matches: Vec<(usize, usize, String)> = hdr_re
        .captures_iter(g_raw)
        .map(|c| {
            let m0 = c.get(0).unwrap();
            (m0.start(), m0.end(), c.get(1).unwrap().as_str().to_string())
        })
        .collect();
    if matches.is_empty() {
        return Err("no **1.S.V** headers in गोविन्दराजः (GPT 5.6 Sol.)".to_string());
    }
    let en_pre = g_raw[..matches[0].0].trim().to_string();
    let mut en_by_v: Vec<(String, String, String)> = Vec::new(); // (vref, probe, en_body)
    for idx in 0..matches.len() {
        let (_, he, vref) = &matches[idx];
        let nxt = if idx + 1 < matches.len() {
            matches[idx + 1].0
        } else {
            g_raw.len()
        };
        let chunk = g_raw[*he..nxt].trim();
        // Extract Sanskrit under `**Sanskrit / Mūla**` if present
        let probe = re_f(r"(?s)\*\*Sanskrit[^*]*\*\*\s*(.*?)\s*\*\*(?:Translation|Govindar)")
            .captures(chunk)
            .ok()
            .flatten()
            .map(|c| c.get(1).unwrap().as_str().trim().to_string())
            .unwrap_or_default();
        let en_only = re_f(r"(?s)^\*\*Sanskrit[^*]*\*\*\s*.*?(?=\*\*(?:Translation|Govindar))")
            .replace(chunk, "")
            .trim()
            .to_string();
        en_by_v.push((vref.clone(), probe, en_only));
    }

    // Split Sanskrit by `॥ 1.S.V ॥` (the commentary-end marker for each verse, or first/only `॥ 1.S.V ॥`)!
    // Look at `001` and `009`: each verse has `śloka ... ॥ 1.S.V ॥` followed by `commentary ... ॥ 1.S.V ॥`.
    let split_ram_sanskrit = |txt: &str| -> (String, Vec<(String, String)>) {
        // Find all `॥ <1.S.V> ॥` occurrences in strictly non-decreasing verse order
        let num_re = re_r(r"॥\s*(1\.(\d+)\.(\d+))\s*॥");
        let mut by_v: Vec<(String, usize, usize, usize)> = Vec::new(); // (vref, vnum, start, end)
        let mut max_v = 0usize;
        for cap in num_re.captures_iter(txt) {
            let m0 = cap.get(0).unwrap();
            let vref = cap.get(1).unwrap().as_str().to_string();
            let vnum = cap.get(3).unwrap().as_str().parse::<usize>().unwrap_or(0);
            if vnum == 0 {
                continue;
            }
            if let Some(last) = by_v.last_mut() {
                if vnum == last.1 {
                    last.3 = m0.end();
                    continue;
                }
            }
            if vnum > max_v && vnum <= max_v + 20 {
                max_v = vnum;
                by_v.push((vref, vnum, m0.start(), m0.end()));
            }
        }
        if by_v.is_empty() {
            return (txt.to_string(), Vec::new());
        }
        let mut out_slices = Vec::new();
        let mut prev_end = 0usize;
        for (vref, _, _, end_b) in &by_v {
            let slice_txt = txt[prev_end..*end_b].trim().to_string();
            out_slices.push((vref.clone(), slice_txt));
            prev_end = *end_b;
        }
        let trailing = txt[prev_end..].trim();
        if !trailing.is_empty() {
            if let Some(last) = out_slices.last_mut() {
                last.1.push_str("\n\n");
                last.1.push_str(trailing);
            }
        }
        (String::new(), out_slices)
    };

    let (_, mu_slices) = split_ram_sanskrit(&sanskrit_raw);
    let (_, vp_slices) = if vp_raw == sanskrit_raw {
        (String::new(), mu_slices.clone())
    } else {
        split_ram_sanskrit(&vp_raw)
    };
    if mu_slices.is_empty() {
        return Err("could not find ॥ 1.S.V ॥ markers in rAmAyaNam Sanskrit".to_string());
    }

    // Separate śloka vs commentary at the FIRST `॥ 1.S.V ॥` inside each verse slice!
    let split_ram_sloka_comm = |slice_txt: &str, vref: &str| -> (String, String) {
        let pat = re_r(&format!(r"॥\s*{}\s*॥", regex::escape(vref)));
        let mut it = pat.find_iter(slice_txt);
        if let Some(first) = it.next() {
            let after = slice_txt[first.end()..].trim();
            if !after.is_empty() {
                return (slice_txt[..first.end()].trim().to_string(), after.to_string());
            }
        }
        (slice_txt.trim().to_string(), String::new())
    };

    // Map English translations onto `mu_slices` by exact vref (handling ranges like `1.2.10-11` -> attach to `1.2.10`)
    let mut en_map: HashMap<String, String> = HashMap::new();
    for (vref, _, en_b) in &en_by_v {
        let base = vref.split(&['-', '–'][..]).next().unwrap_or(vref).to_string();
        en_map
            .entry(base)
            .and_modify(|s| {
                s.push_str("\n\n");
                s.push_str(en_b);
            })
            .or_insert_with(|| en_b.clone());
    }

    let mut out = String::new();
    out.push_str(fm.trim_end());
    out.push_str("\n\n");
    if !en_pre.is_empty() && en_pre != "**Sarga 1**" && !re_r(r"^\*\*Sarga \d+\*\*$").is_match(&en_pre) {
        out.push_str(&format!(
            "<details><summary>गोविन्दराजः - अवतारिका (GPT 5.6 Sol.)</summary>\n\n{en_pre}\n</details>\n\n"
        ));
    }

    for (idx, (vref, mu_txt)) in mu_slices.iter().enumerate() {
        let vp_txt = vp_slices.get(idx).map(|x| x.1.as_str()).unwrap_or(mu_txt.as_str());
        let (sloka_mu, comm_mu) = split_ram_sloka_comm(mu_txt, vref);
        let (sloka_vp, _comm_vp) = split_ram_sloka_comm(vp_txt, vref);
        let en_txt = en_map.get(vref).cloned().unwrap_or_default();

        out.push_str(&format!(
            "<details open><summary>विश्वास-प्रस्तुतिः - {vref}</summary>\n\n{sloka_vp}\n</details>\n\n"
        ));
        out.push_str("<details><summary>सर्वाष् टीकाः</summary>\n\n");
        if !en_txt.is_empty() {
            out.push_str(&format!(
                "<details><summary>गोविन्दराजः (GPT 5.6 Sol.)</summary>\n\n{}\n</details>\n\n",
                en_txt.trim()
            ));
        }
        out.push_str(&format!(
            "<details><summary>मूलम् - {vref}</summary>\n\n{sloka_mu}\n</details>"
        ));
        if !comm_mu.is_empty() {
            out.push_str(&format!(
                "\n\n<details><summary>गोविन्दराजः - टीका</summary>\n\n{comm_mu}\n</details>"
            ));
        }
        out.push_str("\n\n</details>\n\n");
    }

    let final_md = format!("{}\n", re_r(r"\n{3,}").replace_all(&out, "\n\n").trim_end());
    if !md_details::has_balanced_details(&final_md, false) {
        return Err("unbalanced details in rAmAyaNam sarga".to_string());
    }
    Ok(final_md)
}

/// Extract verse number `v` from a `मूलम्` body or sibling `विश्वास-प्रस्तुतिः` title.
fn extract_mula_vnum(mula_body: &str, vp_title: Option<&str>) -> Option<usize> {
    if let Some(cap) = re_r(r"॥\s*(?:[०-९0-9]+\.)*([०-९0-9]+)\s*॥").captures_iter(mula_body).last() {
        if let Some(v) = parse_indic_int(cap.get(1).unwrap().as_str()) {
            return Some(v);
        }
    }
    if let Some(vt) = vp_title {
        if let Some(cap) = re_r(r"(?:[0-9०-९]+\.)*([0-9०-९]+)").captures_iter(vt).last() {
            if let Some(v) = parse_indic_int(cap.get(1).unwrap().as_str()) {
                return Some(v);
            }
        }
    }
    None
}

/// Split a giant block `target_title` by `marker_re_str` (capturing verse integer in group 1)
/// and interleave monotonically onto the file's `मूलम्` clusters!
pub fn split_and_align_by_verse_markers(
    md_text: &str,
    target_title: &str,
    marker_re_str: &str,
    keep_preamble_on_first: bool,
    insert_before_mula: bool,
    extra_strip_re: Option<&str>,
) -> Result<String, String> {
    let bodies = extract_detail_bodies(md_text, target_title);
    if bodies.is_empty() {
        return Ok(md_text.to_string());
    }
    let raw = bodies.iter().max_by_key(|s| s.len()).unwrap();
    if bodies.len() > 3 && raw.len() < 8000 {
        return Ok(md_text.to_string());
    }
    let clean_host = strip_detail_blocks_by_title(md_text, &[target_title]);

    // Collect clusters (`मूलम्` + optional preceding `विश्वास-प्रस्तुतिः` title)
    let top = md_details::parse_details(&clean_host, None, true, false, false, false)
        .map_err(|e| e.to_string())?;
    let mut mula_bodies: Vec<String> = Vec::new();
    let mut vp_titles: Vec<Option<String>> = Vec::new();
    let mut last_vp: Option<String> = None;
    for blk in &top {
        if blk.title.starts_with("विश्वास-प्रस्तुतिः") {
            last_vp = Some(blk.title.clone());
        } else if blk.title == "सर्वाष् टीकाः" {
            let kids = md_details::parse_details(&blk.body_raw, None, false, false, false, false)
                .unwrap_or_default();
            if let Some(mk) = kids.iter().find(|k| k.title.starts_with("मूलम्")) {
                mula_bodies.push(mk.body.clone());
                vp_titles.push(last_vp.take());
            }
        } else if blk.title.starts_with("मूलम्") {
            mula_bodies.push(blk.body.clone());
            vp_titles.push(last_vp.take());
        }
    }
    let n = mula_bodies.len();
    if n == 0 {
        return Err(format!("no मूलम् clusters in file for {target_title}"));
    }

    let marker_re = re_r(marker_re_str);
    let matches: Vec<(usize, usize)> = marker_re
        .captures_iter(raw)
        .filter_map(|c| {
            let m0 = c.get(0)?;
            let v = c.get(1).and_then(|g| parse_indic_int(g.as_str()))?;
            Some((m0.start(), v))
        })
        .collect();
    if matches.is_empty() {
        return Err(format!("no verse markers matched {marker_re_str:?} in {target_title}"));
    }

    let mula_nums: Vec<Option<usize>> = mula_bodies
        .iter()
        .enumerate()
        .map(|(i, mb)| extract_mula_vnum(mb, vp_titles[i].as_deref()))
        .collect();
    let mula_comp: Vec<String> = mula_bodies.iter().map(|m| compact_deva(m)).collect();

    let strip_re = extra_strip_re.map(re_r);
    let mut per_cluster: Vec<Vec<(String, String)>> = vec![Vec::new(); n];
    let preamble = raw[..matches[0].0].trim();
    if keep_preamble_on_first && !preamble.is_empty() {
        per_cluster[0].push((target_title.to_string(), preamble.to_string()));
    }

    let mut cursor = 0usize;
    for i in 0..matches.len() {
        let s = matches[i].0;
        let vnum = matches[i].1;
        let e = if i + 1 < matches.len() { matches[i + 1].0 } else { raw.len() };
        let mut chunk = raw[s..e].trim().to_string();
        if let Some(ref sr) = strip_re {
            chunk = sr.replace_all(&chunk, "").trim().to_string();
        }
        // Try matching verse number monotonically first
        let mut chosen: Option<usize> = None;
        for j in cursor..n {
            if mula_nums[j] == Some(vnum) {
                chosen = Some(j);
                break;
            }
        }
        // Fallback: Devanagari similarity if chunk contains Devanagari
        if chosen.is_none() {
            let p_comp = compact_deva(&chunk);
            if p_comp.chars().count() >= 10 {
                let mut best_s = 0.25f64;
                for j in cursor..(cursor + 12).min(n) {
                    let sc = deva_similarity(&p_comp, &mula_comp[j]);
                    if sc > best_s {
                        best_s = sc;
                        chosen = Some(j);
                    }
                }
            }
        }
        // Fallback: proportional position if verse number missing from mula
        if chosen.is_none() {
            let approx = ((i as f64 / matches.len() as f64) * (n.saturating_sub(1) as f64)).round() as usize;
            chosen = Some(approx.max(cursor).min(n - 1));
        }
        let tgt = chosen.unwrap();
        if !chunk.is_empty() {
            if let Some(existing) = per_cluster[tgt].first_mut() {
                existing.1.push_str("\n\n");
                existing.1.push_str(&chunk);
            } else {
                per_cluster[tgt].push((target_title.to_string(), chunk));
            }
        }
        cursor = tgt;
    }

    inject_layers_into_mula_clusters(&clean_host, &per_cluster, &[], false, insert_before_mula)
}

fn fast_deva_strip_for_iast(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ('\u{0900}'..='\u{094F}').contains(&ch) || ('\u{0958}'..='\u{097F}').contains(&ch) {
            out.push(ch);
        } else if ch.is_whitespace() || ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            out.push(' ');
        }
    }
    out
}

/// Extract IDF-ready Latin/IAST token sets for every cluster (fast: no fancy_regex!).
fn build_cluster_token_sets(clean_host: &str, focus_title: Option<&str>) -> Result<Vec<HashSet<String>>, String> {
    let focus_stem: Option<&str> = focus_title.and_then(|t| {
        t.split(&[' ', '(', '-'][..]).next().filter(|s| s.chars().count() >= 3)
    });
    let top = md_details::parse_details(clean_host, None, true, false, false, false)
        .map_err(|e| e.to_string())?;
    let mut sets = Vec::new();
    for blk in &top {
        if blk.title == "सर्वाष् टीकाः" {
            let kids = md_details::parse_details(&blk.body_raw, None, false, false, false, false)
                .unwrap_or_default();
            if kids.iter().any(|k| k.title.starts_with("मूलम्")) {
                let mut combined = String::new();
                for k in &kids {
                    let is_relevant = k.title.starts_with("मूलम्")
                        || k.title == "English"
                        || k.title.starts_with("GPT")
                        || focus_stem.map(|st| k.title.contains(st)).unwrap_or(false);
                    if !is_relevant {
                        continue;
                    }
                    let slice: String = k.body.chars().take(3000).collect();
                    combined.push(' ');
                    combined.push_str(&slice);
                    if slice.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
                        let tr = sanscript::transliterate(
                            &fast_deva_strip_for_iast(&slice),
                            sanscript::Scheme::Devanagari,
                            sanscript::Scheme::Iast,
                        );
                        combined.push(' ');
                        combined.push_str(&tr);
                    }
                }
                sets.push(english_tokens(&combined).into_iter().collect());
            }
        } else if blk.title.starts_with("मूलम्") {
            let slice: String = blk.body.chars().take(3000).collect();
            let tr = sanscript::transliterate(
                &fast_deva_strip_for_iast(&slice),
                sanscript::Scheme::Devanagari,
                sanscript::Scheme::Iast,
            );
            sets.push(english_tokens(&tr).into_iter().collect());
        }
    }
    Ok(sets)
}

/// Split `body` into units for DP alignment.
pub fn split_for_dp_align(body: &str, mode: &str) -> Vec<String> {
    if mode == "mulam" {
        let re = re_r(r"(?m)^\*\*Mūlam\*\*\s*$");
        let ms: Vec<usize> = re.find_iter(body).map(|m| m.start()).collect();
        if ms.len() >= 3 {
            let mut out = Vec::new();
            let pre = body[..ms[0]].trim();
            if !pre.is_empty() {
                out.push(pre.to_string());
            }
            for i in 0..ms.len() {
                let e = if i + 1 < ms.len() { ms[i + 1] } else { body.len() };
                let s = body[ms[i]..e].trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
            }
            return out;
        }
    }
    if mode == "sutra" {
        let re = re_r(r"(?m)^\*\*\d+\.\d+\.\d+(?:\.\d+)?\*\*\s*$");
        let ms: Vec<usize> = re.find_iter(body).map(|m| m.start()).collect();
        if ms.len() >= 3 {
            let mut out = Vec::new();
            let pre = body[..ms[0]].trim();
            if !pre.is_empty() {
                out.push(pre.to_string());
            }
            for i in 0..ms.len() {
                let e = if i + 1 < ms.len() { ms[i + 1] } else { body.len() };
                let s = body[ms[i]..e].trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
            }
            return out;
        }
    }
    let raw_paras: Vec<&str> = re_r(r"\n\s*\n+").split(body.trim()).collect();
    let mut units: Vec<String> = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    for rp in raw_paras {
        let p = rp.trim();
        if p.is_empty() {
            continue;
        }
        let is_hdr = p.starts_with("**") && p.ends_with("**") && p.len() < 240 && !p[2..p.len() - 2].contains("**");
        if is_hdr {
            pending.push(p.to_string());
        } else if !pending.is_empty() {
            units.push(format!("{}\n\n{p}", pending.join("\n\n")));
            pending.clear();
        } else {
            units.push(p.to_string());
        }
    }
    if !pending.is_empty() {
        if let Some(last) = units.last_mut() {
            last.push_str("\n\n");
            last.push_str(&pending.join("\n\n"));
        } else {
            units.push(pending.join("\n\n"));
        }
    }
    units
}

/// Fast IDF-weighted, capacity-balanced monotonic DP alignment onto the file's `मूलम्` clusters!
pub fn dp_align_block_to_clusters(
    md_text: &str,
    target_title: &str,
    split_mode: &str,
    insert_before_mula: bool,
) -> Result<String, String> {
    let bodies = extract_detail_bodies(md_text, target_title);
    if bodies.is_empty() {
        return Ok(md_text.to_string());
    }
    let raw = bodies.iter().max_by_key(|s| s.len()).unwrap();
    if bodies.len() > 3 && raw.len() < 8000 {
        return Ok(md_text.to_string());
    }
    let clean_host = strip_detail_blocks_by_title(md_text, &[target_title]);
    let cluster_tokens = build_cluster_token_sets(&clean_host, Some(target_title))?;
    let n = cluster_tokens.len();
    if n == 0 {
        return Err(format!("no clusters found for {target_title}"));
    }
    let units = split_for_dp_align(raw, split_mode);
    let m = units.len();
    if m == 0 {
        return Ok(clean_host);
    }

    // Compute IDF over cluster token sets
    let mut df: HashMap<&str, usize> = HashMap::new();
    for set in &cluster_tokens {
        for tok in set {
            *df.entry(tok.as_str()).or_insert(0) += 1;
        }
    }
    let c_norms: Vec<f64> = cluster_tokens
        .iter()
        .map(|s| (1.0 + s.len() as f64).sqrt())
        .collect();

    let unit_toks: Vec<Vec<String>> = units
        .iter()
        .map(|u| {
            let mut combined = u.clone();
            if u.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
                let tr = sanscript::transliterate(
                    &fast_deva_strip_for_iast(u),
                    sanscript::Scheme::Devanagari,
                    sanscript::Scheme::Iast,
                );
                combined.push(' ');
                combined.push_str(&tr);
            }
            english_tokens(&combined)
        })
        .collect();

    let band = (n / 4).max(12);
    let mut dp = vec![vec![f64::NEG_INFINITY; n]; m];
    let mut parent = vec![vec![0usize; n]; m];

    let unit_score = |u: usize, c: usize| -> f64 {
        let mut idf_sum = 0.0f64;
        for t in &unit_toks[u] {
            if cluster_tokens[c].contains(t) {
                let d = *df.get(t.as_str()).unwrap_or(&n);
                let idf = ((n as f64) / (1.0 + d as f64)).ln().max(0.1);
                idf_sum += idf;
            }
        }
        let sim = (idf_sum / c_norms[c]) * 3.0;
        let expected_c = (u as f64 / m.max(1) as f64) * (n.saturating_sub(1) as f64);
        let pace_pen = ((c as f64 - expected_c).abs() / (n.max(1) as f64)) * 6.0;
        sim - pace_pen
    };

    let lo0 = 0usize;
    let hi0 = (band + 1).min(n);
    for c in lo0..hi0 {
        dp[0][c] = unit_score(0, c);
    }
    let stay_pen = if m > n * 2 { 0.35 } else if m > n { 0.55 } else { 0.85 };
    for u in 1..m {
        let exp_c = ((u as f64 / m.max(1) as f64) * (n.saturating_sub(1) as f64)).round() as usize;
        let lo = exp_c.saturating_sub(band);
        let hi = (exp_c + band + 1).min(n);
        let mut best_prev = f64::NEG_INFINITY;
        let mut best_pc = 0usize;
        for c in 0..hi {
            if dp[u - 1][c] > best_prev {
                best_prev = dp[u - 1][c];
                best_pc = c;
            }
            if c >= lo && best_prev.is_finite() {
                let same_c_val = if dp[u - 1][c].is_finite() {
                    dp[u - 1][c] - stay_pen
                } else {
                    f64::NEG_INFINITY
                };
                let (chosen_prev, chosen_pc) = if same_c_val >= best_prev && best_pc < c {
                    (same_c_val, c)
                } else {
                    (best_prev, best_pc)
                };
                dp[u][c] = chosen_prev + unit_score(u, c);
                parent[u][c] = chosen_pc;
            }
        }
    }

    let mut best_end_c = n - 1;
    let mut best_total = f64::NEG_INFINITY;
    for c in n.saturating_sub(band + 1)..n {
        if dp[m - 1][c] > best_total {
            best_total = dp[m - 1][c];
            best_end_c = c;
        }
    }
    let mut assign = vec![0usize; m];
    let mut cur_c = best_end_c;
    for u in (0..m).rev() {
        assign[u] = cur_c;
        if u > 0 {
            cur_c = parent[u][cur_c];
        }
    }

    let mut buckets: Vec<Vec<String>> = vec![Vec::new(); n];
    for (u, &c) in assign.iter().enumerate() {
        buckets[c].push(units[u].clone());
    }
    let mut per_cluster: Vec<Vec<(String, String)>> = vec![Vec::new(); n];
    for c in 0..n {
        if !buckets[c].is_empty() {
            per_cluster[c].push((target_title.to_string(), buckets[c].join("\n\n")));
        }
    }
    inject_layers_into_mula_clusters(&clean_host, &per_cluster, &[], false, insert_before_mula)
}

/// Fix `narasiMha-mantra-rAja-pada-stotram.md`: move the 290KB Tamil discourse (which covers
/// the Opening exposition + Verse 1) onto Verse 1's `सर्वाष् टीकाः` split cleanly into ~30KB parts
/// at bold headings so no single giant block remains at the end of the file.
pub fn fix_narasimha_mantra_file(md_text: &str) -> Result<String, String> {
    let title = "मुक्कुर् लक्ष्मीनृसिंहाचार्यः - प्रवचनम् (GPT 6 Sol.)";
    let bodies = extract_detail_bodies(md_text, title);
    if bodies.is_empty() {
        return Ok(md_text.to_string());
    }
    let raw = bodies.iter().max_by_key(|s| s.len()).unwrap();
    if raw.len() < 40_000 {
        return Ok(md_text.to_string());
    }
    let clean_host = strip_detail_blocks_by_title(md_text, &[title]);

    let chunks = chunk_by_bold_headings(raw, 30_000);
    let total = chunks.len();
    let mut per_cluster: Vec<Vec<(String, String)>> = vec![Vec::new(); 12];
    for (ci, ch) in chunks.into_iter().enumerate() {
        let lbl = if total == 1 {
            title.to_string()
        } else {
            format!(
                "मुक्कुर् लक्ष्मीनृसिंहाचार्यः - प्रवचनम् (भागः {}/{total}) (GPT 6 Sol.)",
                ci + 1
            )
        };
        per_cluster[0].push((lbl, ch));
    }
    inject_layers_into_mula_clusters(&clean_host, &per_cluster, &[], false, false)
}

fn chunk_by_bold_headings(text: &str, max_chars: usize) -> Vec<String> {
    let paras: Vec<&str> = re_r(r"\n\s*\n+").split(text.trim()).collect();
    let mut chunks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for p in paras {
        let pt = p.trim();
        if pt.is_empty() {
            continue;
        }
        let is_hdr = pt.starts_with("**") && pt.ends_with("**") && pt.len() < 180;
        if is_hdr && !cur.is_empty() && cur.len() >= max_chars {
            chunks.push(cur.trim().to_string());
            cur.clear();
        }
        if !cur.is_empty() {
            cur.push_str("\n\n");
        }
        cur.push_str(pt);
    }
    if !cur.trim().is_empty() {
        chunks.push(cur.trim().to_string());
    }
    chunks
}

/// Fix `karika_kapardikarika/sarva-prastutiH/01.md`:
/// interleave `PDF Page 1..15` onto the 14 `p2..p15` clusters, and split `PDF Page 16..84`
/// into manageable continuation blocks at the end.
pub fn fix_kapardikarika_file(md_text: &str) -> Result<String, String> {
    let title = "GPT 5.6 Sol.";
    let bodies = extract_detail_bodies(md_text, title);
    if bodies.is_empty() {
        return Ok(md_text.to_string());
    }
    let raw = &bodies[0];
    let clean_host = strip_detail_blocks_by_title(md_text, &[title]);

    let page_re = re_r(r"(?m)^\*\*PDF Page (\d+)\*\*\s*$");
    let ms: Vec<(usize, usize)> = page_re
        .captures_iter(raw)
        .filter_map(|c| Some((c.get(0)?.start(), c.get(1)?.as_str().parse::<usize>().ok()?)))
        .collect();
    if ms.is_empty() {
        return Err("no **PDF Page N** markers in kapardikarika".to_string());
    }
    let preamble = raw[..ms[0].0].trim();
    let mut by_page: Vec<(usize, String)> = Vec::new();
    for i in 0..ms.len() {
        let s = ms[i].0;
        let e = if i + 1 < ms.len() { ms[i + 1].0 } else { raw.len() };
        by_page.push((ms[i].1, raw[s..e].trim().to_string()));
    }

    let mula_blocks = md_details::parse_details(&clean_host, None, true, false, true, true)
        .map_err(|e| e.to_string())?;
    let n_mulas = mula_blocks.iter().filter(|b| b.title.starts_with("मूलम्")).count();
    if n_mulas != 14 {
        return Err(format!("expected 14 मूलम् blocks in kapardikarika, got {n_mulas}"));
    }

    let mut per_cluster: Vec<Vec<(String, String)>> = vec![Vec::new(); 14];
    let mut cont_pages: Vec<(usize, String)> = Vec::new();
    for (pnum, pbody) in by_page {
        if pnum <= 2 {
            let mut txt = if pnum == 1 && !preamble.is_empty() {
                format!("{preamble}\n\n{pbody}")
            } else {
                pbody
            };
            if let Some(ex) = per_cluster[0].first_mut() {
                ex.1.push_str("\n\n");
                ex.1.push_str(&txt);
            } else {
                per_cluster[0].push((title.to_string(), std::mem::take(&mut txt)));
            }
        } else if pnum <= 15 {
            per_cluster[pnum - 2].push((title.to_string(), pbody));
        } else {
            cont_pages.push((pnum, pbody));
        }
    }

    let mut updated = inject_layers_into_mula_clusters(&clean_host, &per_cluster, &[], false, true)?;
    if !cont_pages.is_empty() {
        // Group continuation pages in ~15-page chunks
        for chunk in cont_pages.chunks(15) {
            let p_start = chunk.first().unwrap().0;
            let p_end = chunk.last().unwrap().0;
            let body = chunk.iter().map(|(_, b)| b.as_str()).collect::<Vec<_>>().join("\n\n");
            updated.push_str(&format!(
                "\n<details><summary>GPT 5.6 Sol. (पृ. {p_start}–{p_end})</summary>\n\n{body}\n</details>\n"
            ));
        }
    }
    Ok(re_r(r"\n{3,}").replace_all(&updated, "\n\n").trim_end().to_string() + "\n")
}

/// Also keep `wrap_bare_verse_gaps_to_clusters` re-exported for callers.
pub fn wrap_bare_verses(md_text: &str) -> (String, usize) {
    let (out, st) = wrap_bare_verse_gaps_to_clusters(md_text, &BareVerseOptions::default());
    (out, st.bare_wrapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fix_bRhad_brahma_file_splits_both() {
        let src = "\
+++
title = \"06\"
+++

<details open><summary>विश्वास-प्रस्तुतिः - 001</summary>

भगवन् रुद्रगीतेन भद्रबाहुश्च गौतमः ।  
कथं भागवतौ भूत्वा गतिं भागवतीं गतौ ॥ १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

भगवन् रुद्रगीतेन भद्रबाहुश्च गौतमः ।  
कथं भागवतौ भूत्वा गतिं भागवतीं गतौ ॥ १ ॥
</details>

</details>

<details open><summary>विश्वास-प्रस्तुतिः - 002</summary>

किं तत्त्वं वासुदेवस्य रुद्रेणोक्तं पुरातनम् ।  
कुतश्चाद्यागमज्ञानं पादोदकशिराः शिवः ॥ २ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

किं तत्त्वं वासुदेवस्य रुद्रेणोक्तं पुरातनम् ।  
कुतश्चाद्यागमज्ञानं पादोदकशिराः शिवः ॥ २ ॥
</details>

</details>

<details><summary>GPT 6 Sol.</summary>

**मुनय ऊचुः— The sages said**

भगवन् रुद्रगीतेन भद्रबाहुश्च गौतमः ।  
कथं भागवतौ भूत्वा गतिं भागवतीं गतौ ॥

O Lord, how did Bhadrabāhu and Gautama become devotees?

किं तत्त्वं वासुदेवस्य रुद्रेणोक्तं पुरातनम् ।  
कुतश्चाद्यागमज्ञानं पादोदकशिराः शिवः ॥

What ancient truth about Vāsudeva did Rudra teach?
</details>
";
        let out = fix_bRhad_brahma_file(src).unwrap();
        assert_eq!(out.matches("<summary>GPT 6 Sol.</summary>").count(), 2);
        assert!(out.contains("O Lord, how did Bhadrabāhu"));
        assert!(out.contains("What ancient truth about Vāsudeva"));
        assert!(md_details::has_balanced_details(&out, false));
    }

    #[test]
    fn test_fix_brahma_purana_file_splits() {
        let src = "\
+++
title = \"234\"
+++

<details open><summary>विश्वास-प्रस्तुतिः - १</summary>

आध्यात्मिकादि भो विप्रा ज्ञात्वा तापत्रयं बुधः ।  
उत्पन्नज्ञानवैराग्यः प्राप्नोत्यात्यन्तिकं लयम् ॥ १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

आध्यात्मिकादि भो विप्रा ज्ञात्वा तापत्रयं बुधः ।  
उत्पन्नज्ञानवैराग्यः प्राप्नोत्यात्यन्तिकं लयम् ॥ १ ॥
</details>

</details>

<details open><summary>विश्वास-प्रस्तुतिः - २</summary>

आध्यात्मिकोऽपि द्विविधः शारीरो मानसस्तथा ।  
शारीरो बहुभिर्भेदैर्भिद्यते श्रूयतां च सः ॥ २ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

आध्यात्मिकोऽपि द्विविधः शारीरो मानसस्तथा ।  
शारीरो बहुभिर्भेदैर्भिद्यते श्रूयतां च सः ॥ २ ॥
</details>

<details><summary>GPT 6 Sol.</summary>

**234.1**

**मूल:**

आध्यात्मिकादि... ॥ २३४.१ ॥

**Translation:** Having understood the threefold suffering.

**234.2**

**मूल:**

आध्यात्मिकोऽपि... ॥ २३४.२ ॥

**Translation:** The self-caused is also twofold.
</details>

</details>
";
        let out = fix_brahma_purana_file(src, 234).unwrap();
        assert_eq!(out.matches("<summary>GPT 6 Sol.</summary>").count(), 2);
        assert!(out.contains("Having understood the threefold suffering."));
        assert!(out.contains("The self-caused is also twofold."));
        assert!(md_details::has_balanced_details(&out, false));
    }
}
