//! Port of `doc_curation.translation`.

pub mod bilingual_interleaver;
pub mod classifier;
pub mod plain_interleaver;

use fancy_regex::Regex as FRegex;
use md_curation::content_processor::details::{common as details_common, model::Detail, transformer as details_tx};
use regex::Regex;
use reqwest::blocking::Client;
use serde_json::Value;
use std::sync::OnceLock;

fn non_punct_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\d\s*&%\^$#@!~`';:\[\]{}\-]").unwrap())
}

fn header_sep_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"((?<=\n|^)[#\-<!]+[^\n]+(?=\n|$))").unwrap())
}

fn header_only_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[#\-<! ]+$").unwrap())
}

/// Translate text using Google Translate's free JSON endpoint.
pub fn translate(text: &str, source_language: &str, dest_language: &str) -> Result<String, String> {
    if !non_punct_re().is_match(text) {
        return Ok(text.to_string());
    }
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get("https://translate.googleapis.com/translate_a/single")
        .query(&[
            ("client", "gtx"),
            ("sl", source_language),
            ("tl", dest_language),
            ("dt", "t"),
            ("q", text),
        ])
        .send()
        .map_err(|e| format!("Translation request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Translation HTTP {}", resp.status()));
    }
    let val: Value = resp.json().map_err(|e| e.to_string())?;
    let mut out = String::new();
    if let Some(arr) = val.get(0).and_then(|v| v.as_array()) {
        for seg in arr {
            if let Some(s) = seg.get(0).and_then(|v| v.as_str()) {
                out.push_str(s);
            }
        }
    }
    if out.is_empty() {
        Ok(text.to_string())
    } else {
        Ok(out)
    }
}

pub fn translate_partwise_with<F>(
    text: &str,
    part_pattern: &str,
    result_template: &str,
    mut tr_fn: F,
) -> Result<String, String>
where
    F: FnMut(&str) -> Result<String, String>,
{
    let re = FRegex::new(part_pattern).map_err(|e| e.to_string())?;
    let mut result = String::new();
    let mut last = 0usize;
    let mut parts = Vec::new();
    for m in re.find_iter(text).flatten() {
        parts.push(&text[last..m.start()]);
        last = m.end();
    }
    parts.push(&text[last..]);

    for part in parts {
        if !non_punct_re().is_match(part) {
            result.push_str(part);
            result.push('\n');
        } else {
            let tr = tr_fn(part)?;
            let formatted = result_template.replacen("%s", part, 1).replacen("%s", &tr, 1);
            result.push_str(&formatted);
        }
    }
    Ok(result)
}

pub fn translate_partwise(
    text: &str,
    part_pattern: &str,
    result_template: &str,
    source_language: &str,
    dest_language: &str,
) -> Result<String, String> {
    translate_partwise_with(text, part_pattern, result_template, |p| {
        translate(p, source_language, dest_language)
    })
}

fn split_sentences_simple(text: &str) -> Vec<String> {
    let re = Regex::new(r"(?<=[.!?।॥])\s+|\n+").unwrap_or_else(|_| Regex::new(r"[.!?]+\s+").unwrap());
    let mut out = Vec::new();
    let mut start = 0usize;
    let bytes = text.as_bytes();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (idx, &(pos, ch)) in chars.iter().enumerate() {
        if matches!(ch, '.' | '!' | '?' | '।' | '॥') {
            let next_pos = pos + ch.len_utf8();
            let at_boundary = idx + 1 >= chars.len()
                || chars[idx + 1].1.is_whitespace()
                || chars[idx + 1].1 == '"'
                || chars[idx + 1].1 == '\u{201d}';
            if at_boundary && next_pos <= bytes.len() {
                let seg = text[start..next_pos].trim();
                if !seg.is_empty() {
                    out.push(seg.to_string());
                }
                start = next_pos;
            }
        }
    }
    let _ = re;
    let tail = text[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

pub fn sentences_to_translated_details_with<F>(
    content: &str,
    source_language: &str,
    dest_language: &str,
    mut tr_fn: F,
) -> Result<String, String>
where
    F: FnMut(&str) -> Result<String, String>,
{
    if content.contains(&format!("<details><summary>{dest_language}</summary>")) {
        return Ok(content.to_string());
    }
    let mut subcontents = Vec::new();
    let mut last = 0usize;
    for m in header_sep_re().find_iter(content).flatten() {
        if m.start() > last {
            subcontents.push(&content[last..m.start()]);
        }
        subcontents.push(&content[m.start()..m.end()]);
        last = m.end();
    }
    if last < content.len() {
        subcontents.push(&content[last..]);
    }

    let mut content_out = String::new();
    for sub in subcontents {
        if header_only_re().is_match(sub) {
            let tr = tr_fn(sub)?;
            content_out.push_str(&format!("{sub}  \n  {{{tr}}}\n"));
            continue;
        }
        let segments = details_common::split_details_and_gaps(sub, false, true)
            .map_err(|e| e.to_string())?;
        for (block_opt, gap) in segments {
            match block_opt {
                None => {
                    let trimmed = gap.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    for sent in split_sentences_simple(trimmed) {
                        let d_src = Detail::new(Some(source_language.to_string()), sent.clone());
                        let tr = tr_fn(&sent)?;
                        let d_dst = Detail::new(Some(dest_language.to_string()), tr);
                        content_out.push_str(&d_src.to_md_html(Some("open")).map_err(|e| e.to_string())?);
                        content_out.push_str("\n\n");
                        content_out.push_str(&d_dst.to_md_html(Some("")).map_err(|e| e.to_string())?);
                        content_out.push_str("\n\n");
                    }
                }
                Some(block) => {
                    content_out.push_str(&block.raw);
                    content_out.push_str("\n\n");
                }
            }
        }
    }
    Ok(details_common::normalize_details_spacing(&content_out))
}

pub fn sentences_to_translated_details(
    content: &str,
    source_language: &str,
    dest_language: &str,
) -> Result<String, String> {
    sentences_to_translated_details_with(content, source_language, dest_language, |t| {
        translate(t, source_language, dest_language)
    })
}

fn title_for_dest(src_title: &str, dest_language: &str) -> String {
    if src_title == "English" {
        "Español".to_string()
    } else {
        format!("{src_title} {dest_language}")
    }
}

pub fn add_translation_detail_with<F>(
    content: &str,
    src_detail_pattern: &str,
    dest_language: &str,
    mut tr_fn: F,
) -> Result<String, String>
where
    F: FnMut(&str) -> Result<String, String>,
{
    let src_re = FRegex::new(src_detail_pattern).map_err(|e| e.to_string())?;
    let segments = details_common::split_details_and_gaps(content, false, true)
        .map_err(|e| e.to_string())?;
    let mut matching_titles = Vec::new();
    let mut all_titles = Vec::new();
    for (block_opt, _) in &segments {
        if let Some(b) = block_opt {
            if let Some(d) = details_tx::detail_from_block(b) {
                let t = d.title.clone().unwrap_or_default();
                all_titles.push(t.clone());
                if src_re.is_match(&t).unwrap_or(false) {
                    matching_titles.push(t);
                }
            }
        }
    }
    if matching_titles.is_empty() {
        return Ok(content.to_string());
    }
    let expected_dest = title_for_dest(&matching_titles[0], dest_language);
    if all_titles.iter().any(|t| t == &expected_dest) {
        return Ok(content.to_string());
    }

    let fn_ref_re = Regex::new(r"\[\^").unwrap();
    let lead_space_re = Regex::new(r"(?m)^ (\[\^.+?\]:|>)").unwrap();
    let mut out = String::new();
    let mut modified = false;
    for (block_opt, gap) in segments {
        match block_opt {
            None => out.push_str(&gap),
            Some(b) => {
                out.push_str(&b.raw);
                if let Some(d) = details_tx::detail_from_block(&b) {
                    let t = d.title.unwrap_or_default();
                    if src_re.is_match(&t).unwrap_or(false) {
                        let title = title_for_dest(&t, dest_language);
                        let mut tr = tr_fn(&d.content)?;
                        tr = fn_ref_re
                            .replace_all(&tr, format!("[^{dest_language}").as_str())
                            .into_owned();
                        tr = lead_space_re.replace_all(&tr, "$1").into_owned();
                        let d_trans = Detail::new(Some(title), tr)
                            .to_md_html(Some(""))
                            .map_err(|e| e.to_string())?;
                        out.push_str("\n\n");
                        out.push_str(&d_trans);
                        modified = true;
                    }
                }
            }
        }
    }
    if modified {
        Ok(details_common::normalize_details_spacing(&out))
    } else {
        Ok(content.to_string())
    }
}

pub fn add_translation_detail(
    content: &str,
    src_detail_pattern: &str,
    source_language: &str,
    dest_language: &str,
) -> Result<String, String> {
    add_translation_detail_with(content, src_detail_pattern, dest_language, |t| {
        translate(t, source_language, dest_language)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_translate_partwise_with_mock() {
        let out = translate_partwise_with("Hello\n123\nWorld", r"\n", "%s  \n{%s}\n", |s| {
            Ok(format!("TR({s})"))
        })
        .unwrap();
        assert!(out.contains("Hello  \n{TR(Hello)}\n"));
        assert!(out.contains("123\n"));
        assert!(out.contains("World  \n{TR(World)}\n"));
    }

    #[test]
    fn test_add_translation_detail_with_mock() {
        let src = "<details><summary>English</summary>\n\nHello[^1] world.\n</details>";
        let out = add_translation_detail_with(src, "English", "es", |s| {
            Ok(format!("Hola {}", s.trim()))
        })
        .unwrap();
        assert!(out.contains("<summary>Español</summary>"));
        assert!(out.contains("[^es1]"));
        // Idempotent on second call
        let out2 = add_translation_detail_with(&out, "English", "es", |_| {
            panic!("should skip existing dest detail")
        })
        .unwrap();
        assert_eq!(out, out2);
    }

    #[test]
    fn test_sentences_to_translated_details_with_mock() {
        let src = "First sentence. Second sentence!";
        let out = sentences_to_translated_details_with(src, "en", "es", |s| Ok(format!("ES:{s}"))).unwrap();
        assert!(out.contains("<summary>en</summary>"));
        assert!(out.contains("<summary>es</summary>"));
        assert!(out.contains("ES:First sentence."));
        assert!(out.contains("ES:Second sentence!"));
    }
}
