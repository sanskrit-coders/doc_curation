//! Rust core for `doc_curation.scraping.misc_sites.indike`.
//!
//! Pure URL/path normalization, Markdown & JSON passage parsing, quote-corrupted
//! avagraha repair, and Sanskrit IAST->Devanagari transliteration (including
//! markup-preserving conversion).

use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

pub const BASE_URL: &str = "https://indike.org/pramana";
pub const API_BASE_URL: &str = "https://indike.org/pramana/api/v1";
pub const GEMINI_SUMMARY_TITLE: &str = "Gemini 3.8 Flash";

fn re_passage_hdr() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^###\s+\[([^\]]+)\]\([^\)]+\)\s*$").unwrap())
}
fn re_truncation() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^_First\s+\d+\s+of\s+\d+\s+passages\.").unwrap())
}
fn re_chunk_stop() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"\n---\s*\n|\n##\s+|\n_First\s+\d+\s+of\s+\d+\s+passages\.|\n-\s+\[(?:Previous|Next|Up):",
        )
        .unwrap()
    })
}
fn re_contents_hdr() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^##\s+Contents(?:\s*\([^\)]*\))?\s*$").unwrap())
}
fn re_contents_stop() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\n###\s+|\n##\s+|\n---\s*\n").unwrap())
}
fn re_contents_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?m)^-\s+\[([^\]]+)\]\((https?://[^)\s]+)\)(?:\s*[—-]\s*\d+\s+(?:parts?|passages?))?",
        )
        .unwrap()
    })
}
fn re_contents_counted() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?m)^-\s+\[[^\]]+\]\(https?://[^)\s]+\)\s*[—-]\s*\d+\s+(?:parts?|passages?)\b",
        )
        .unwrap()
    })
}
fn re_next_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)^-\s+\[Next:\s*[^\]]+\]\((https?://[^)\s]+)\)\s*$").unwrap())
}
fn re_sup_digits() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[⁰¹²³⁴⁵⁶⁷⁸⁹\u{A8E0}-\u{A8F1}]+").unwrap())
}

fn percent_quote(s: &str, safe: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        let is_unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if is_unreserved || safe.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn doc_path_from_url(url_or_path: &str) -> String {
    let s = url_or_path
        .trim()
        .split('?')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("");
    let mut path = if s.starts_with("http://") || s.starts_with("https://") {
        // extract URL path after scheme://host
        if let Some(after_scheme) = s.split("://").nth(1) {
            if let Some(slash_idx) = after_scheme.find('/') {
                &after_scheme[slash_idx..]
            } else {
                ""
            }
        } else {
            s
        }
    } else {
        s
    };
    for prefix in ["/pramana/", "pramana/", "/"] {
        if let Some(rest) = path.strip_prefix(prefix) {
            path = rest;
            break;
        }
    }
    path.trim_matches('/').to_string()
}

pub fn passage_md_url(url_or_path: &str) -> String {
    let trimmed = url_or_path.trim();
    let base = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed
            .split('?')
            .next()
            .unwrap_or("")
            .split('#')
            .next()
            .unwrap_or("")
            .to_string()
    } else {
        format!("{}/{}", BASE_URL, doc_path_from_url(url_or_path))
    };
    format!("{base}?format=md")
}

pub fn api_content_url(doc_path_or_url: &str, fmt: &str) -> String {
    let path = doc_path_from_url(doc_path_or_url);
    let quoted = if path.is_empty() {
        "%2F".to_string()
    } else {
        percent_quote(&path, ".*!~@-_")
    };
    format!("{API_BASE_URL}/nodes/{quoted}/content?format={fmt}")
}

pub fn api_segments_url(doc_path_or_url: &str) -> String {
    let path = doc_path_from_url(doc_path_or_url);
    let quoted = if path.is_empty() {
        "%2F".to_string()
    } else {
        percent_quote(&path, ".*!~@-_")
    };
    format!("{BASE_URL}/api/segments/{quoted}")
}

pub fn normalize_passage_id(pid: &str) -> String {
    pid.trim()
        .replace(r"\_", "_")
        .replace(r"\[", "[")
        .replace(r"\]", "]")
}

pub fn clean_indike_en_line(line: &str) -> String {
    line.trim_end()
        .replace(r"\[", "[")
        .replace(r"\]", "]")
        .replace(r"\*", "*")
        .trim()
        .to_string()
}

pub fn format_indike_en_block(lines: &[String], is_english: bool) -> String {
    static RE_SLASH: OnceLock<Regex> = OnceLock::new();
    let re_slash = RE_SLASH.get_or_init(|| Regex::new(r"\s+/\s+").unwrap());
    let mut out_lines: Vec<String> = Vec::new();
    for raw in lines {
        let cleaned = if is_english {
            clean_indike_en_line(raw)
        } else {
            raw.trim().to_string()
        };
        if cleaned.is_empty() {
            continue;
        }
        for part in re_slash.split(&cleaned) {
            let piece = part.trim();
            if !piece.is_empty() {
                out_lines.push(piece.to_string());
            }
        }
    }
    out_lines.join("  \n")
}

pub fn format_translation_details_block(body_text: &str, summary_title: &str) -> String {
    format!(
        "<details><summary>{summary_title}</summary>\n\n{}\n</details>",
        body_text.trim()
    )
}

pub fn is_md_truncated(md_text: &str) -> bool {
    re_truncation().is_match(md_text)
}

pub fn extract_contents_entries(md_text: &str) -> (Vec<(String, String)>, bool) {
    let Some(m_hdr) = re_contents_hdr().find(md_text) else {
        return (Vec::new(), false);
    };
    let tail = &md_text[m_hdr.end()..];
    let section = re_contents_stop().split(tail).next().unwrap_or("");
    let entries = re_contents_link()
        .captures_iter(section)
        .map(|cap| {
            (
                cap[1].trim().to_string(),
                cap[2].trim().to_string(),
            )
        })
        .collect();
    let has_part_counts = re_contents_counted().is_match(section);
    (entries, has_part_counts)
}

pub fn extract_contents_links(md_text: &str) -> (Vec<String>, bool) {
    let (entries, has_part_counts) = extract_contents_entries(md_text);
    (entries.into_iter().map(|(_, u)| u).collect(), has_part_counts)
}

pub fn extract_next_passage_url(md_text: &str) -> Option<String> {
    re_next_link()
        .captures(md_text)
        .map(|cap| cap[1].trim().to_string())
}

pub fn parse_indike_md_passages(
    md_text: &str,
    is_english: bool,
    normalize_ids: bool,
) -> Vec<(String, Vec<String>)> {
    let matches: Vec<_> = re_passage_hdr().captures_iter(md_text).collect();
    let mut out: Vec<(String, Vec<String>)> = Vec::with_capacity(matches.len());
    let mut idx_map: HashMap<String, usize> = HashMap::new();
    for (idx, cap) in matches.iter().enumerate() {
        let full_m = cap.get(0).unwrap();
        let pid_raw = cap.get(1).unwrap().as_str();
        let pid = if normalize_ids {
            normalize_passage_id(pid_raw)
        } else {
            pid_raw.trim().to_string()
        };
        let start = full_m.end();
        let end = if idx + 1 < matches.len() {
            matches[idx + 1].get(0).unwrap().start()
        } else {
            md_text.len()
        };
        let chunk = re_chunk_stop()
            .split(&md_text[start..end])
            .next()
            .unwrap_or("");
        let mut lines = Vec::new();
        for raw_ln in chunk.lines() {
            let stripped = raw_ln.trim();
            if stripped.is_empty() || stripped.starts_with('>') {
                continue;
            }
            lines.push(if is_english {
                clean_indike_en_line(stripped)
            } else {
                stripped.to_string()
            });
        }
        if let Some(&pos) = idx_map.get(&pid) {
            out[pos].1 = lines;
        } else {
            idx_map.insert(pid.clone(), out.len());
            out.push((pid, lines));
        }
    }
    out
}

pub fn parse_doc_json_passages(
    payload: &Value,
    is_english: Option<bool>,
    include_empty: bool,
) -> Vec<(String, Vec<String>)> {
    let is_en = is_english.unwrap_or_else(|| payload.get("lang").and_then(|v| v.as_str()) == Some("en"));
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut idx_map: HashMap<String, usize> = HashMap::new();
    let Some(passages) = payload.get("passages").and_then(|v| v.as_array()) else {
        return out;
    };
    for entry in passages {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let loc_str = match obj.get("loc") {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        if loc_str.is_empty() {
            continue;
        }
        let raw_text = match obj.get("text") {
            Some(Value::String(s)) => Some(s.as_str()),
            Some(Value::Null) | None => None,
            Some(other) => {
                // fallback string repr
                let s = other.to_string();
                let owned_lines: Vec<String> = s
                    .lines()
                    .filter(|ln| !ln.trim().is_empty())
                    .map(|ln| {
                        if is_en {
                            clean_indike_en_line(ln)
                        } else {
                            ln.trim().to_string()
                        }
                    })
                    .collect();
                if !owned_lines.is_empty() || include_empty {
                    if let Some(&pos) = idx_map.get(&loc_str) {
                        out[pos].1 = owned_lines;
                    } else {
                        idx_map.insert(loc_str.clone(), out.len());
                        out.push((loc_str, owned_lines));
                    }
                }
                continue;
            }
        };
        let Some(raw) = raw_text else {
            if include_empty {
                if let Some(&pos) = idx_map.get(&loc_str) {
                    out[pos].1 = Vec::new();
                } else {
                    idx_map.insert(loc_str.clone(), out.len());
                    out.push((loc_str, Vec::new()));
                }
            }
            continue;
        };
        let lines: Vec<String> = raw
            .lines()
            .filter(|ln| !ln.trim().is_empty())
            .map(|ln| {
                if is_en {
                    clean_indike_en_line(ln)
                } else {
                    ln.trim().to_string()
                }
            })
            .collect();
        if !lines.is_empty() || include_empty {
            if let Some(&pos) = idx_map.get(&loc_str) {
                out[pos].1 = lines;
            } else {
                idx_map.insert(loc_str.clone(), out.len());
                out.push((loc_str, lines));
            }
        }
    }
    out
}

pub fn extract_source_attribution(payload: &Value) -> HashMap<String, String> {
    let src0 = payload
        .get("sources")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_object());
    let get_str = |obj: Option<&serde_json::Map<String, Value>>, key: &str| -> String {
        obj.and_then(|m| m.get(key))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let top = payload.as_object();
    let edition = {
        let s = get_str(src0, "edition");
        if s.is_empty() {
            get_str(top, "edition")
        } else {
            s
        }
    };
    let license = {
        let s = get_str(src0, "license");
        if s.is_empty() {
            get_str(top, "license")
        } else {
            s
        }
    };
    let mut out = HashMap::new();
    out.insert("path".to_string(), get_str(top, "path"));
    out.insert("title".to_string(), get_str(top, "title"));
    out.insert("url".to_string(), get_str(top, "url"));
    out.insert("edition".to_string(), edition);
    out.insert("license".to_string(), license);
    out.insert("licence_class".to_string(), get_str(top, "licence_class"));
    out.insert("repo".to_string(), get_str(src0, "repo"));
    out
}

pub fn strip_superscript_digits(text: &str) -> String {
    re_sup_digits().replace_all(text, "").into_owned()
}

fn is_avagraha_quote_open_prev(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\t'
            | '\n'
            | '\r'
            | '('
            | '['
            | '-'
            | '—'
            | '–'
            | ','
            | '“'
            | '"'
            | '‘'
            | '।'
            | '॥'
            | ':'
            | ';'
            | '•'
    )
}

fn is_avagraha_quote_close_next(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\t'
            | '\n'
            | '\r'
            | '.'
            | ','
            | ';'
            | '!'
            | '?'
            | '।'
            | '॥'
            | ')'
            | ']'
            | '-'
            | '—'
            | '–'
            | '”'
            | '"'
            | '’'
            | ':'
    )
}

fn is_devanagari_ind_vowel(ch: char) -> bool {
    matches!(
        ch,
        'अ' | 'आ' | 'इ' | 'ई' | 'उ' | 'ऊ' | 'ऋ' | 'ॠ' | 'ऌ' | 'ए' | 'ऐ' | 'ओ' | 'औ'
    )
}

fn is_unpaired_open_certain_prev(ch: char) -> bool {
    matches!(ch, '—' | '–' | '-' | '।' | '॥' | ':' | ';' | '(' | '•')
}

pub fn fix_avagraha_quotes_para(para: &str) -> String {
    if !para.contains('ऽ') {
        return para.to_string();
    }
    // Step 1: balanced double-avagraha quotes ``ऽऽ...ऽऽ`` -> ``“...”``
    let mut c: Vec<String> = para.chars().map(|ch| ch.to_string()).collect();
    let m = c.len();
    let mut i = 0usize;
    let mut dbl_open: Option<usize> = None;
    while i + 1 < m {
        if c[i] == "ऽ" && c[i + 1] == "ऽ" {
            let prev = if i > 0 {
                c[i - 1].chars().next().unwrap_or(' ')
            } else {
                ' '
            };
            let nxt = if i + 2 < m {
                c[i + 2].chars().next().unwrap_or(' ')
            } else {
                ' '
            };
            if let Some(dopen) = dbl_open {
                if is_avagraha_quote_close_next(nxt) || i + 2 == m {
                    c[dopen] = "“".to_string();
                    c[dopen + 1].clear();
                    c[i] = "”".to_string();
                    c[i + 1].clear();
                    dbl_open = None;
                    i += 2;
                    continue;
                }
            }
            if is_avagraha_quote_open_prev(prev) || prev == '्' {
                dbl_open = Some(i);
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    let para1: String = c.concat();
    if !para1.contains('ऽ') {
        return para1;
    }

    // Step 2: balanced single quotes ``ऽ...ऽ`` (and mixed ``‘...ऽ``) -> ``‘...’``
    let chars: Vec<char> = para1.chars().collect();
    let mut c2: Vec<String> = chars.iter().map(|ch| ch.to_string()).collect();
    let m2 = chars.len();
    let mut pending_open: Option<(usize, bool)> = None;
    let mut unmatched_opens: Vec<usize> = Vec::new();
    let mut unmatched_closes: Vec<usize> = Vec::new();

    static RE_ITI: OnceLock<Regex> = OnceLock::new();
    let re_iti = RE_ITI.get_or_init(|| Regex::new(r"^(?:इति|इत्य|इत्या)").unwrap());
    static RE_TI: OnceLock<Regex> = OnceLock::new();
    let re_ti = RE_TI
        .get_or_init(|| Regex::new(r"^(?:ति(?:\s|[.,;।॥]|$)|त्य|त्या|दिति|मिति|रिति)").unwrap());

    for idx in 0..m2 {
        let ch = chars[idx];
        if ch == '‘' {
            pending_open = Some((idx, true));
            continue;
        }
        if ch == '’' {
            if let Some((_, true)) = pending_open {
                pending_open = None;
            }
            continue;
        }
        if ch != 'ऽ' {
            continue;
        }
        let prev = if idx > 0 { chars[idx - 1] } else { ' ' };
        let prev2 = if idx > 1 { chars[idx - 2] } else { ' ' };
        let nxt = if idx + 1 < m2 { chars[idx + 1] } else { ' ' };
        let rest: String = chars[(idx + 1)..m2.min(idx + 7)].iter().collect();

        let is_close = is_avagraha_quote_close_next(nxt)
            || (idx + 1 == m2)
            || (pending_open.is_some() && prev == '-')
            || (pending_open.is_some() && re_iti.is_match(&rest))
            || (pending_open.is_some() && matches!(prev, 'े' | 'ो' | 'ा') && re_ti.is_match(&rest));

        let is_internal_spaced_avagraha = pending_open.is_some()
            && matches!(prev, ' ' | '\t')
            && (matches!(prev2, 'े' | 'ो')
                || (idx >= 4
                    && chars[idx - 3] == '*'
                    && chars[idx - 2] == '*'
                    && matches!(chars[idx - 4], 'े' | 'ो')))
            && !is_devanagari_ind_vowel(nxt)
            && !is_avagraha_quote_close_next(nxt);

        let is_open = !is_close
            && !is_internal_spaced_avagraha
            && !is_avagraha_quote_close_next(nxt)
            && nxt != 'ऽ'
            && (is_avagraha_quote_open_prev(prev)
                || prev == '्'
                || is_devanagari_ind_vowel(nxt));

        if is_close {
            if let Some((oidx, already_curly)) = pending_open {
                if !already_curly {
                    if oidx > 0 && !is_avagraha_quote_open_prev(chars[oidx - 1]) {
                        c2[oidx] = " ‘".to_string();
                    } else {
                        c2[oidx] = "‘".to_string();
                    }
                }
                if prev == '-' && !is_avagraha_quote_close_next(nxt) {
                    c2[idx] = "’ ".to_string();
                } else {
                    c2[idx] = "’".to_string();
                }
                pending_open = None;
            } else {
                unmatched_closes.push(idx);
            }
        } else if is_open {
            if let Some((oidx, false)) = pending_open {
                unmatched_opens.push(oidx);
            }
            pending_open = Some((idx, false));
        }
    }

    if let Some((oidx, false)) = pending_open {
        unmatched_opens.push(oidx);
    }

    for idx in unmatched_closes {
        c2[idx] = "’".to_string();
    }
    for idx in unmatched_opens {
        let prev = if idx > 0 { chars[idx - 1] } else { ' ' };
        let prev_nonsp = if idx > 0 {
            chars[..idx]
                .iter()
                .rev()
                .find(|&&ch| !ch.is_whitespace())
                .copied()
        } else {
            None
        };
        let nxt = if idx + 1 < m2 { chars[idx + 1] } else { ' ' };
        let is_spaced_real_av = matches!(prev, ' ' | '\t')
            && matches!(prev_nonsp, Some('े' | 'ो' | '*'))
            && !is_devanagari_ind_vowel(nxt);
        if !is_spaced_real_av
            && (is_devanagari_ind_vowel(nxt)
                || is_unpaired_open_certain_prev(prev)
                || prev_nonsp.map(is_unpaired_open_certain_prev).unwrap_or(false))
        {
            c2[idx] = "‘".to_string();
        }
    }

    c2.concat()
}

pub fn fix_avagraha_quotes_in_devanagari(text: &str) -> String {
    if text.is_empty() || !text.contains('ऽ') {
        return text.to_string();
    }
    static RE_SPLIT: OnceLock<Regex> = OnceLock::new();
    let re = RE_SPLIT.get_or_init(|| Regex::new(r"\n\n+").unwrap());
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for m in re.find_iter(text) {
        let part = &text[last..m.start()];
        if part.trim().is_empty() {
            out.push_str(part);
        } else {
            out.push_str(&fix_avagraha_quotes_para(part));
        }
        out.push_str(m.as_str());
        last = m.end();
    }
    let tail = &text[last..];
    if tail.trim().is_empty() {
        out.push_str(tail);
    } else {
        out.push_str(&fix_avagraha_quotes_para(tail));
    }
    out
}

pub fn transliterate_indike_sa_to_devanagari(
    text: &str,
    strip_prefix_re: Option<&str>,
) -> Result<String, String> {
    static RE_LEAD: OnceLock<Regex> = OnceLock::new();
    static RE_PARAS: OnceLock<Regex> = OnceLock::new();
    static RE_DEVA: OnceLock<Regex> = OnceLock::new();
    static RE_LATN: OnceLock<Regex> = OnceLock::new();
    static RE_DBL_SLASH: OnceLock<Regex> = OnceLock::new();
    static RE_SINGLE_SLASH: OnceLock<FRegex> = OnceLock::new();
    static RE_SPACES: OnceLock<Regex> = OnceLock::new();
    static RE_DANDA_SPACE: OnceLock<Regex> = OnceLock::new();

    let re_lead = RE_LEAD.get_or_init(|| Regex::new(r"^(?:※\s*)+").unwrap());
    let re_paras = RE_PARAS.get_or_init(|| Regex::new(r"\n\s*\n").unwrap());
    let re_deva = RE_DEVA.get_or_init(|| Regex::new(r"[\u{0900}-\u{097F}]").unwrap());
    let re_latn = RE_LATN.get_or_init(|| Regex::new(r"[a-zA-Zāīūṛṝḷēōṃḥṅñṭḍṇśṣ]").unwrap());
    let re_dbl_slash = RE_DBL_SLASH.get_or_init(|| Regex::new(r"\s*/\s*/\s*").unwrap());
    let re_single_slash =
        RE_SINGLE_SLASH.get_or_init(|| FRegex::new(r"(?<!\S)/(?!\S)|\s+/$").unwrap());
    let re_spaces = RE_SPACES.get_or_init(|| Regex::new(r"[ \t]{2,}").unwrap());
    let re_danda_space = RE_DANDA_SPACE.get_or_init(|| Regex::new(r"\s+([।॥])").unwrap());

    let mut raw = strip_superscript_digits(text.trim());
    if raw.is_empty() {
        return Ok(String::new());
    }
    raw = re_lead.replace(&raw, "").into_owned();
    if let Some(pat) = strip_prefix_re {
        if !pat.is_empty() {
            let rx = Regex::new(pat).map_err(|e| e.to_string())?;
            raw = rx.replace(&raw, "").trim().to_string();
        }
    }
    raw = raw.replace('※', " ");

    let mut out_paras = Vec::new();
    for para in re_paras.split(&raw) {
        let mut lines_out = Vec::new();
        for ln in para.lines() {
            let s = ln.trim();
            if s.is_empty() {
                continue;
            }
            let mut deva = if re_deva.is_match(s) && !re_latn.is_match(s) {
                s.to_string()
            } else {
                let s_norm = re_dbl_slash.replace_all(s, " ॥ ");
                let s_norm = re_single_slash
                    .replace_all(&s_norm, " ।")
                    .into_owned()
                    .replace("||", " ॥ ")
                    .replace('|', " । ")
                    .replace('ṁ', "ṃ");
                sanscript::transliterate(&s_norm, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari)
            };
            deva = strip_superscript_digits(&deva);
            deva = re_spaces.replace_all(&deva, " ").trim().to_string();
            deva = re_danda_space.replace_all(&deva, " $1").into_owned();
            if !deva.is_empty() {
                lines_out.push(deva);
            }
        }
        if !lines_out.is_empty() {
            out_paras.push(fix_avagraha_quotes_para(&lines_out.join("  \n")));
        }
    }
    Ok(out_paras.join("\n\n").trim().to_string())
}

fn encode_pua_token(idx: usize) -> String {
    let mut s = String::from("\u{E100}");
    for ch in idx.to_string().chars() {
        let digit = (ch as u32) - ('0' as u32);
        s.push(char::from_u32(0xE110 + digit).unwrap());
    }
    s.push('\u{E101}');
    s
}

fn extract_brace_footnotes(text: &str, prefix: &str) -> (String, Vec<(String, String)>) {
    if !text.contains("footnote{") {
        return (text.to_string(), Vec::new());
    }
    static RE_FN_START: OnceLock<Regex> = OnceLock::new();
    static RE_WS_NL: OnceLock<Regex> = OnceLock::new();
    static RE_SPACE_FN: OnceLock<Regex> = OnceLock::new();
    let re_fn_start = RE_FN_START.get_or_init(|| Regex::new(r"[ \t]*footnote\{").unwrap());
    let re_ws_nl = RE_WS_NL.get_or_init(|| Regex::new(r"\s*\n+\s*").unwrap());
    let re_space_fn = RE_SPACE_FN.get_or_init(|| Regex::new(r" +(\[\^[^\]]+\])").unwrap());

    let mut notes = Vec::new();
    let mut out = String::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut idx = 0usize;
    while i < text.len() {
        let Some(m) = re_fn_start.find(&text[i..]) else {
            out.push_str(&text[i..]);
            break;
        };
        let start = i + m.start();
        let brace_open = i + m.end() - 1;
        out.push_str(&text[i..start]);
        let mut depth = 1usize;
        let mut j = brace_open + 1;
        while j < bytes.len() && depth > 0 {
            if bytes[j] == b'{' {
                depth += 1;
            } else if bytes[j] == b'}' {
                depth -= 1;
            }
            j += 1;
        }
        if depth == 0 {
            idx += 1;
            let fid = format!("{prefix}_{idx}");
            let inner = text[(brace_open + 1)..(j - 1)].trim();
            let body = re_ws_nl.replace_all(inner, " ").into_owned();
            notes.push((fid.clone(), body));
            out.push_str(&format!("[^{fid}]"));
            i = j;
        } else {
            out.push_str(&text[start..]);
            break;
        }
    }
    let combined = re_space_fn.replace_all(&out, "$1").into_owned();
    (combined, notes)
}

pub fn iast_to_devanagari_preserving_markup(
    text: &str,
    footnote_prefix: &str,
    convert_ascii_dandas: bool,
    transliterate_footnotes: bool,
) -> Result<String, String> {
    if text.is_empty() {
        return Ok(String::new());
    }
    static RE_IAST_DIACR: OnceLock<Regex> = OnceLock::new();
    static RE_EN_ONLY: OnceLock<Regex> = OnceLock::new();
    static RE_EN_ADJ: OnceLock<FRegex> = OnceLock::new();
    static RE_EN_ABBREV: OnceLock<Regex> = OnceLock::new();
    static RE_CODE_FENCE: OnceLock<Regex> = OnceLock::new();
    static RE_INLINE_CODE: OnceLock<Regex> = OnceLock::new();
    static RE_HTML_TAG: OnceLock<Regex> = OnceLock::new();
    static RE_BRACKET_MARK: OnceLock<Regex> = OnceLock::new();
    static RE_MD_LINE_PFX: OnceLock<Regex> = OnceLock::new();
    static RE_FN_DEF: OnceLock<Regex> = OnceLock::new();
    static RE_FN_REF: OnceLock<Regex> = OnceLock::new();
    static RE_MD_LINK: OnceLock<Regex> = OnceLock::new();
    static RE_URL: OnceLock<Regex> = OnceLock::new();
    static RE_PAREN: OnceLock<Regex> = OnceLock::new();
    static RE_SUP: OnceLock<Regex> = OnceLock::new();
    static RE_OPEN_QUOTE: OnceLock<Regex> = OnceLock::new();
    static RE_CLOSE_QUOTE: OnceLock<FRegex> = OnceLock::new();
    static RE_DBL_SLASH: OnceLock<Regex> = OnceLock::new();
    static RE_SINGLE_SLASH: OnceLock<FRegex> = OnceLock::new();
    static RE_DOTS_2: OnceLock<Regex> = OnceLock::new();
    static RE_DOT_DANDA: OnceLock<FRegex> = OnceLock::new();
    static RE_MULTI_SP: OnceLock<FRegex> = OnceLock::new();
    static RE_DANDA_SP: OnceLock<Regex> = OnceLock::new();

    let re_iast_diacr = RE_IAST_DIACR
        .get_or_init(|| Regex::new(r"[āīūṛṝḷḹēōṃṁḥṅñṭḍṇśṣĀĪŪṚṜḶḸĒŌṂṀḤṄÑṬḌṆŚṢ]").unwrap());
    let re_en_only = RE_EN_ONLY.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:[A-Za-z]*[fqwxzFQWXZ][A-Za-z]*|(?:the|and|this|that|chapter|verse|verses|note|notes|see|compare|meaning|translation|commentary|english|literally|page|pages|vol|section|book))\b",
        )
        .unwrap()
    });
    let re_en_adj = RE_EN_ADJ.get_or_init(|| {
        FRegex::new(
            r"(?i)\b(?:in|on|at|to|by|is|be|as|or|an|are|was|were|has|had|have|can|may|not|but|one|two|all|each|such|more|most|some|any|other|into|upon|over|under|here|there|then|than|also|even|only|very|much|many)\b",
        )
        .unwrap()
    });
    let _ = re_en_adj;
    let re_en_abbrev = RE_EN_ABBREV.get_or_init(|| {
        Regex::new(r"(?i)\b(?:cf|viz|ibid|op|ed|tr|trans|vol|pp?|ch|sec|fig|lit|fn|no|nos)\.").unwrap()
    });
    let re_code_fence = RE_CODE_FENCE.get_or_init(|| Regex::new(r"```[\s\S]*?```|~~~[\s\S]*?~~~").unwrap());
    let re_inline_code = RE_INLINE_CODE.get_or_init(|| Regex::new(r"`[^`\n]+`").unwrap());
    let re_html_tag = RE_HTML_TAG.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let re_bracket_mark = RE_BRACKET_MARK.get_or_init(|| Regex::new(r"\[\[[^\]]+\]\]").unwrap());
    let re_md_line_pfx = RE_MD_LINE_PFX
        .get_or_init(|| Regex::new(r"(?m)^[ \t]*(?:#{1,6}[ \t]+|>[ \t]*|[-*+][ \t]+|\d+[.)][ \t]+)").unwrap());
    let re_fn_def = RE_FN_DEF.get_or_init(|| Regex::new(r"(?m)^([ \t]*\[\^[^\]]+\]:[ \t]*)(.*)$").unwrap());
    let re_fn_ref = RE_FN_REF.get_or_init(|| Regex::new(r"\[\^[^\]]+\]").unwrap());
    let re_md_link = RE_MD_LINK
        .get_or_init(|| Regex::new(r#"!?\[([^\]]*)\]\(([^)\s]+(?:\s+"[^"]*")?)\)"#).unwrap());
    let re_url = RE_URL.get_or_init(|| Regex::new(r"https?://[^\s<>\)\]]+").unwrap());
    let re_paren = RE_PAREN.get_or_init(|| Regex::new(r"\([^()\n]+\)").unwrap());
    let re_sup = RE_SUP.get_or_init(|| Regex::new(r"[⁰¹²³⁴⁵⁶⁷⁸⁹]+").unwrap());
    let re_open_quote = RE_OPEN_QUOTE.get_or_init(|| Regex::new(r#"(^|[\s(\["“])([’'])"#).unwrap());
    let re_close_quote = RE_CLOSE_QUOTE
        .get_or_init(|| FRegex::new(r#"[’'](?=[\s.,;:!?|।॥\)"”\]\u{e100}-\u{efff}]|$)"#).unwrap());
    let re_dbl_slash = RE_DBL_SLASH.get_or_init(|| Regex::new(r"\s*//\s*").unwrap());
    let re_single_slash = RE_SINGLE_SLASH.get_or_init(|| FRegex::new(r"(?<!\S)/(?!\S)|\s+/$").unwrap());
    let re_dots_2 = RE_DOTS_2.get_or_init(|| Regex::new(r"\s*\.\.\s*").unwrap());
    let re_dot_danda = RE_DOT_DANDA
        .get_or_init(|| FRegex::new(r"([\u{0900}-\u{0963}\u{0971}-\u{097f}][’”\)\]]?)\.(?=\s|$)").unwrap());
    let re_multi_sp = RE_MULTI_SP.get_or_init(|| FRegex::new(r"[ \t]{2,}(?!\n)").unwrap());
    let re_danda_sp = RE_DANDA_SP.get_or_init(|| Regex::new(r"[ \t]+([।॥])").unwrap());

    static RE_ADJ_AFTER: OnceLock<FRegex> = OnceLock::new();
    static RE_ADJ_BEFORE: OnceLock<FRegex> = OnceLock::new();
    let re_adj_after = RE_ADJ_AFTER.get_or_init(|| {
        FRegex::new(r"(?i)(\u{e101}[ \t]+)(\b(?:in|on|at|to|by|is|be|as|or|an|are|was|were|has|had|have|can|may|not|but|one|two|all|each|such|more|most|some|any|other|into|upon|over|under|here|there|then|than|also|even|only|very|much|many)\b)(?=[ \t]+|\b)").unwrap()
    });
    let re_adj_before = RE_ADJ_BEFORE.get_or_init(|| {
        FRegex::new(r"(?i)(\b(?:in|on|at|to|by|is|be|as|or|an|are|was|were|has|had|have|can|may|not|but|one|two|all|each|such|more|most|some|any|other|into|upon|over|under|here|there|then|than|also|even|only|very|much|many)\b)(?=[ \t]+\u{e100})").unwrap()
    });

    let s_norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let (mut s, mut brace_notes) = extract_brace_footnotes(&s_norm, footnote_prefix);
    if transliterate_footnotes && !brace_notes.is_empty() {
        let mut tr_notes = Vec::with_capacity(brace_notes.len());
        for (fid, body) in brace_notes {
            let tr = iast_to_devanagari_preserving_markup(
                &body,
                &format!("{fid}_sub"),
                convert_ascii_dandas,
                false,
            )?;
            tr_notes.push((fid, tr));
        }
        brace_notes = tr_notes;
    }

    let mut masks: Vec<(String, String)> = Vec::new();
    let mut mask_val = |val: &str| -> String {
        let tok = encode_pua_token(masks.len());
        masks.push((tok.clone(), val.to_string()));
        tok
    };

    // 1. Code blocks, inline code, HTML tags, [[...]] markers, Markdown structural prefixes
    s = re_code_fence
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();
    s = re_inline_code
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();
    s = re_html_tag
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();
    s = re_bracket_mark
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();
    s = re_md_line_pfx
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();

    // 2. Markdown footnote definitions & references
    s = re_fn_def
        .replace_all(&s, |caps: &regex::Captures| {
            let label = &caps[1];
            let body = &caps[2];
            if !re_iast_diacr.is_match(body) {
                mask_val(&caps[0])
            } else {
                format!("{}{}", mask_val(label), body)
            }
        })
        .into_owned();
    s = re_fn_ref
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();

    // 3. Markdown links/images & bare URLs
    s = re_md_link
        .replace_all(&s, |caps: &regex::Captures| {
            let full = &caps[0];
            let label = &caps[1];
            let url_part = &caps[2];
            if !re_iast_diacr.is_match(label) {
                mask_val(full)
            } else {
                let bang = if full.starts_with('!') { "!" } else { "" };
                format!("{}{}{}", mask_val(&format!("{bang}[")), label, mask_val(&format!("]({url_part})")))
            }
        })
        .into_owned();
    s = re_url
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();

    // 4. Parentheticals that are clearly English & unambiguous inline English words/abbreviations
    s = re_paren
        .replace_all(&s, |caps: &regex::Captures| {
            let inner = &caps[0];
            if !re_iast_diacr.is_match(inner)
                && (re_en_only.is_match(inner) || re_en_abbrev.is_match(inner))
            {
                mask_val(inner)
            } else {
                inner.to_string()
            }
        })
        .into_owned();
    s = re_en_abbrev
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();
    s = re_en_only
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();

    loop {
        let nxt1 = re_adj_after
            .replace_all(&s, |caps: &fancy_regex::Captures| {
                format!("{}{}", &caps[1], mask_val(&caps[2]))
            })
            .into_owned();
        let nxt2 = re_adj_before
            .replace_all(&nxt1, |caps: &fancy_regex::Captures| mask_val(&caps[1]))
            .into_owned();
        if nxt2 == s {
            break;
        }
        s = nxt2;
    }

    // 5. Superscripts and word-boundary quote marks
    s = re_sup
        .replace_all(&s, |caps: &regex::Captures| mask_val(&caps[0]))
        .into_owned();
    for q in ["‘", "“", "”"] {
        if s.contains(q) {
            let tok = mask_val(q);
            s = s.replace(q, &tok);
        }
    }
    s = re_open_quote
        .replace_all(&s, |caps: &regex::Captures| format!("{}{}", &caps[1], mask_val(&caps[2])))
        .into_owned();
    s = re_close_quote
        .replace_all(&s, |caps: &fancy_regex::Captures| mask_val(&caps[0]))
        .into_owned();
    s = s.replace('’', "'");

    // 6. Normalize IAST/danda markers and transliterate
    s = s.replace('ṁ', "ṃ");
    s = re_dbl_slash.replace_all(&s, " ॥ ").into_owned();
    s = re_single_slash.replace_all(&s, " ।").into_owned();
    s = s.replace("||", " ॥ ").replace('|', " । ");

    let mut dev = sanscript::transliterate(&s, sanscript::Scheme::Iast, sanscript::Scheme::Devanagari);

    for (tok, val) in masks.iter().rev() {
        dev = dev.replace(tok, val);
    }

    if convert_ascii_dandas {
        dev = re_dots_2.replace_all(&dev, " ॥ ").into_owned();
        dev = re_dot_danda.replace_all(&dev, "$1।").into_owned();
    }

    dev = crate::sanskrit::fixer::fix_misused_devanagari_symbols(&dev, true);
    if dev.contains('ऽ') {
        dev = fix_avagraha_quotes_in_devanagari(&dev);
    }

    dev = re_multi_sp.replace_all(&dev, " ").into_owned();
    dev = re_danda_sp.replace_all(&dev, " $1").into_owned();
    dev = md_curation::content_processor::space_helper::remove_fake_newlines_safe(&dev)
        .trim()
        .to_string();

    if !brace_notes.is_empty() {
        let defs: Vec<String> = brace_notes
            .iter()
            .map(|(fid, body)| format!("[^{fid}]: {body}"))
            .collect();
        let combined = if dev.is_empty() {
            defs.join("\n\n")
        } else {
            format!("{dev}\n\n{}", defs.join("\n\n"))
        };
        dev = md_curation::content_processor::footnote::helper::define_footnotes_near_use(&combined, true)
            .map_err(|e| e.to_string())?
            .trim()
            .to_string();
    }
    Ok(dev)
}

pub fn norm_sanskrit_skeleton(text: &str) -> String {
    static RE_DEVA: OnceLock<Regex> = OnceLock::new();
    static RE_AZ: OnceLock<Regex> = OnceLock::new();
    static RE_MN: OnceLock<Regex> = OnceLock::new();
    static RE_SZH: OnceLock<Regex> = OnceLock::new();

    let slp = if RE_DEVA
        .get_or_init(|| Regex::new(r"[\u{0900}-\u{097F}]").unwrap())
        .is_match(text)
    {
        sanscript::transliterate(text, sanscript::Scheme::Devanagari, sanscript::Scheme::Slp1)
    } else {
        let low = text.to_lowercase().replace('ṁ', "ṃ");
        sanscript::transliterate(&low, sanscript::Scheme::Iast, sanscript::Scheme::Slp1)
    };
    let clean = RE_AZ
        .get_or_init(|| Regex::new(r"[^a-zA-Z]").unwrap())
        .replace_all(&slp, "")
        .to_lowercase();
    let s1 = RE_MN
        .get_or_init(|| Regex::new(r"[mn]").unwrap())
        .replace_all(&clean, "n");
    let s2 = RE_SZH
        .get_or_init(|| Regex::new(r"[szh]").unwrap())
        .replace_all(&s1, "s")
        .replace('b', "v");
    let mut dedup = String::with_capacity(s2.len());
    let mut prev: Option<char> = None;
    for ch in s2.chars() {
        if prev != Some(ch) {
            dedup.push(ch);
            prev = Some(ch);
        }
    }
    dedup
}

pub fn char_ngrams_sk(s: &str, k: usize) -> HashSet<String> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < k {
        let mut set = HashSet::new();
        if !s.is_empty() {
            set.insert(s.to_string());
        }
        return set;
    }
    let mut set = HashSet::with_capacity(chars.len() - k + 1);
    for w in chars.windows(k) {
        set.insert(w.iter().collect());
    }
    set
}

pub fn align_mula_blocks_to_indike_sa(
    local_mulas: &[String],
    indike_sa: &[String],
) -> (Vec<(Vec<usize>, Vec<usize>)>, Vec<usize>, Vec<usize>) {
    let m_len = local_mulas.len();
    let n_len = indike_sa.len();
    if m_len == 0 || n_len == 0 {
        return (Vec::new(), (0..m_len).collect(), (0..n_len).collect());
    }
    let l_grams: Vec<HashSet<String>> = local_mulas
        .iter()
        .map(|mu| char_ngrams_sk(&norm_sanskrit_skeleton(mu), 4))
        .collect();
    let i_grams: Vec<HashSet<String>> = indike_sa
        .iter()
        .map(|sa| char_ngrams_sk(&norm_sanskrit_skeleton(sa), 4))
        .collect();

    let mut cov_l = vec![vec![0.0f64; n_len]; m_len];
    let mut cov_i = vec![vec![0.0f64; n_len]; m_len];
    let mut f1 = vec![vec![0.0f64; n_len]; m_len];
    for i in 0..m_len {
        let lg = &l_grams[i];
        if lg.is_empty() {
            continue;
        }
        for j in 0..n_len {
            let ig = &i_grams[j];
            if ig.is_empty() {
                continue;
            }
            let inter = lg.iter().filter(|g| ig.contains(*g)).count();
            if inter > 0 {
                let cl = inter as f64 / lg.len() as f64;
                let ci = inter as f64 / ig.len() as f64;
                cov_l[i][j] = cl;
                cov_i[i][j] = ci;
                f1[i][j] = 2.0 * cl * ci / (cl + ci);
            }
        }
    }

    let neg = -1e9f64;
    let mut dp = vec![vec![neg; n_len + 1]; m_len + 1];
    // op: 0=none, 1=skip_L, 2=skip_I, 3=match
    let mut back: Vec<Vec<(usize, usize, u8)>> = vec![vec![(0, 0, 0); n_len + 1]; m_len + 1];
    dp[0][0] = 0.0;

    for i in 0..=m_len {
        for j in 0..=n_len {
            let cur = dp[i][j];
            if cur <= neg / 2.0 {
                continue;
            }
            if i < m_len {
                let v = cur - 0.35;
                if v > dp[i + 1][j] {
                    dp[i + 1][j] = v;
                    back[i + 1][j] = (i, j, 1);
                }
            }
            if j < n_len {
                let v = cur - 0.10;
                if v > dp[i][j + 1] {
                    dp[i][j + 1] = v;
                    back[i][j + 1] = (i, j, 2);
                }
            }
            if i < m_len && j < n_len {
                let max_c = cov_l[i][j].max(cov_i[i][j]);
                if max_c >= 0.25 {
                    let sc = 2.0 * f1[i][j] + 0.6 * max_c;
                    let v = cur + sc;
                    if v > dp[i + 1][j + 1] {
                        dp[i + 1][j + 1] = v;
                        back[i + 1][j + 1] = (i, j, 3);
                    }
                }
                if cov_l[i][j] >= 0.30 {
                    let mut acc = cov_l[i][j];
                    let mut cov_i_sum = cov_i[i][j];
                    for m_cnt in 2..(m_len - i + 1).min(96) {
                        let cl = cov_l[i + m_cnt - 1][j];
                        if cl < 0.25 {
                            break;
                        }
                        acc += cl;
                        cov_i_sum += cov_i[i + m_cnt - 1][j];
                        let v = cur + 1.5 * acc + 0.5 * cov_i_sum.min(1.0);
                        if v > dp[i + m_cnt][j + 1] {
                            dp[i + m_cnt][j + 1] = v;
                            back[i + m_cnt][j + 1] = (i, j, 3);
                        }
                    }
                }
                if cov_i[i][j] >= 0.30 {
                    let mut acc = cov_i[i][j];
                    let mut cov_l_sum = cov_l[i][j];
                    for k_cnt in 2..(n_len - j + 1).min(20) {
                        let ci = cov_i[i][j + k_cnt - 1];
                        if ci < 0.25 {
                            break;
                        }
                        acc += ci;
                        cov_l_sum += cov_l[i][j + k_cnt - 1];
                        let v = cur + 1.5 * acc + 0.5 * cov_l_sum.min(1.0);
                        if v > dp[i + 1][j + k_cnt] {
                            dp[i + 1][j + k_cnt] = v;
                            back[i + 1][j + k_cnt] = (i, j, 3);
                        }
                    }
                }
            }
        }
    }

    let mut groups = Vec::new();
    let mut unmatched_l = Vec::new();
    let mut unmatched_i = Vec::new();
    let (mut ci, mut cj) = (m_len, n_len);
    while ci > 0 || cj > 0 {
        let (pi, pj, op) = back[ci][cj];
        match op {
            3 => groups.push(((pi..ci).collect(), (pj..cj).collect())),
            1 => unmatched_l.push(pi),
            2 => unmatched_i.push(pj),
            _ => break,
        }
        ci = pi;
        cj = pj;
    }
    groups.reverse();
    unmatched_l.reverse();
    unmatched_i.reverse();
    (groups, unmatched_l, unmatched_i)
}

fn deva_digits_to_ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '०' => '0', '१' => '1', '२' => '2', '३' => '3', '४' => '4',
            '५' => '5', '६' => '6', '७' => '7', '८' => '8', '९' => '9',
            _ => c,
        })
        .collect()
}

pub fn extract_mula_verse_numbers(local_mulas: &[String]) -> Vec<Option<(usize, usize)>> {
    static RE_VNUM: OnceLock<Regex> = OnceLock::new();
    static RE_DOT: OnceLock<Regex> = OnceLock::new();

    let re_vnum = RE_VNUM.get_or_init(|| {
        Regex::new(r"[॥।|]{1,2}\s*(?:[०-९0-9]+\.)?([०-९0-9]+)(?:\s*[-–—]\s*(?:[०-९0-9]+\.)?([०-९0-9]+))?\s*[॥।|]{1,2}").unwrap()
    });
    let re_dot = RE_DOT.get_or_init(|| {
        Regex::new(r"(?m)(?:^|\s)[०-९0-9]{1,3}\.([०-९0-9]{1,3})\s*$").unwrap()
    });

    let mut out = Vec::with_capacity(local_mulas.len());
    for mu in local_mulas {
        let matches: Vec<_> = re_vnum.captures_iter(mu).collect();
        if !matches.is_empty() {
            let first = &matches[0];
            let last = &matches[matches.len() - 1];
            let a: usize = deva_digits_to_ascii(&first[1]).parse().unwrap_or(0);
            let b_raw = last.get(2).map(|m| m.as_str()).unwrap_or(&last[1]);
            let mut b: usize = deva_digits_to_ascii(b_raw).parse().unwrap_or(a);
            if b < a {
                b = a;
            }
            out.push(Some((a, b)));
            continue;
        }
        let dotted: Vec<_> = re_dot.captures_iter(mu).collect();
        if !dotted.is_empty() {
            let a: usize = deva_digits_to_ascii(&dotted[0][1]).parse().unwrap_or(0);
            let mut b: usize = deva_digits_to_ascii(&dotted[dotted.len() - 1][1]).parse().unwrap_or(a);
            if b < a {
                b = a;
            }
            out.push(Some((a, b)));
            continue;
        }
        out.push(None);
    }
    out
}

const EN_STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "at", "by", "for",
    "with", "from", "into", "unto", "upon", "about", "that", "this", "these", "those",
    "which", "who", "whom", "whose", "what", "when", "where", "while", "then", "thus",
    "therefore", "there", "here", "his", "her", "its", "their", "our", "your", "thy",
    "my", "he", "she", "it", "they", "we", "you", "thou", "thee", "him", "them", "us",
    "me", "is", "are", "was", "were", "be", "been", "being", "am", "art", "hast",
    "hath", "has", "have", "had", "do", "does", "did", "doth", "dost", "shall", "shalt",
    "will", "wilt", "would", "should", "may", "might", "can", "could", "must", "not",
    "no", "nor", "all", "every", "each", "some", "any", "such", "as", "so", "than",
    "too", "very", "also", "even", "now", "again", "after", "before", "over", "under",
    "between", "through", "out", "up", "down", "off", "one", "two", "said", "spoke",
    "replied", "asked", "answered", "addressed", "having", "o", "oh", "ye",
];

pub fn normalize_indic_english_tokens(text: &str) -> Vec<String> {
    static RE_FN: OnceLock<Regex> = OnceLock::new();
    static RE_TOK: OnceLock<Regex> = OnceLock::new();
    static STOP_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();

    let stop = STOP_SET.get_or_init(|| EN_STOPWORDS.iter().copied().collect());
    let s = RE_FN
        .get_or_init(|| Regex::new(r"\[\^[^\]]+\]").unwrap())
        .replace_all(text, " ")
        .replace('ç', "s")
        .replace('Ç', "s");
    let folded: String = s
        .nfkd()
        .filter(|&c| !unicode_normalization::char::is_combining_mark(c))
        .collect::<String>()
        .to_lowercase();

    let mut tokens = Vec::new();
    for m in RE_TOK
        .get_or_init(|| Regex::new(r"[a-z]{3,}").unwrap())
        .find_iter(&folded)
    {
        let raw = m.as_str();
        if stop.contains(raw) {
            continue;
        }
        let w = raw
            .replace("ksh", "ks")
            .replace('x', "ks")
            .replace("sh", "s")
            .replace("ch", "c")
            .replace("ee", "i")
            .replace("oo", "u")
            .replace('w', "v")
            .replace("ph", "f")
            .replace("bh", "b")
            .replace("dh", "d")
            .replace("gh", "g")
            .replace("jh", "j")
            .replace("kh", "k")
            .replace("th", "t");
        let mut dedup = String::with_capacity(w.len());
        let mut prev: Option<char> = None;
        for ch in w.chars() {
            if prev != Some(ch) {
                dedup.push(ch);
                prev = Some(ch);
            }
        }
        let mut stem = dedup;
        for suf in ["ingly", "ation", "ment", "ness", "ing", "ied", "ed", "es", "ly", "s"] {
            if stem.len() > suf.len() + 3 && stem.ends_with(suf) {
                stem.truncate(stem.len() - suf.len());
                break;
            }
        }
        if stem.len() >= 3 && !stop.contains(stem.as_str()) {
            tokens.push(stem);
        }
    }
    tokens
}

pub fn english_to_sa4grams(text: &str) -> HashSet<String> {
    let mut grams = HashSet::new();
    for tok in normalize_indic_english_tokens(text) {
        if tok.chars().count() >= 4 {
            for g in char_ngrams_sk(&tok, 4) {
                grams.insert(g);
            }
        }
    }
    grams
}

pub fn build_idf_grams(texts: &[String], k: usize) -> (Vec<HashSet<String>>, HashMap<String, f64>, Vec<f64>) {
    let gram_sets: Vec<HashSet<String>> = texts
        .iter()
        .map(|t| char_ngrams_sk(&norm_sanskrit_skeleton(t), k))
        .collect();
    let mut df: HashMap<String, usize> = HashMap::new();
    for gs in &gram_sets {
        for g in gs {
            *df.entry(g.clone()).or_insert(0) += 1;
        }
    }
    let n_docs = texts.len().max(1) as f64;
    let idf: HashMap<String, f64> = df
        .into_iter()
        .map(|(g, c)| (g, ((n_docs + 1.0) / (c as f64 + 0.5)).ln()))
        .collect();
    let norms: Vec<f64> = gram_sets
        .iter()
        .map(|gs| {
            let s: f64 = gs.iter().map(|g| idf[g] * idf[g]).sum();
            let rt = s.sqrt();
            if rt == 0.0 { 1.0 } else { rt }
        })
        .collect();
    (gram_sets, idf, norms)
}

pub fn map_commentary_chapters_monotonic(
    commentary_groups: &[(String, Vec<(String, String)>)],
    local_chapters: &[(String, String)],
    min_cos: f64,
    max_merge: usize,
) -> (Vec<(String, Vec<(String, String)>)>, Vec<(String, String, f64)>) {
    let g_len = commentary_groups.len();
    let c_len = local_chapters.len();
    if g_len == 0 || c_len == 0 {
        return (Vec::new(), Vec::new());
    }
    let local_texts: Vec<String> = local_chapters.iter().map(|(_, t)| t.clone()).collect();
    let (local_grams, idf, _) = build_idf_grams(&local_texts, 6);
    let max_df = if c_len >= 30 {
        20usize.max((0.35 * c_len as f64) as usize)
    } else {
        c_len + 1
    };
    let mut df_counts: HashMap<&str, usize> = HashMap::new();
    for gs in &local_grams {
        for g in gs {
            *df_counts.entry(g.as_str()).or_insert(0) += 1;
        }
    }
    let idf_sq: HashMap<String, f64> = idf
        .into_iter()
        .filter(|(k, _)| df_counts.get(k.as_str()).copied().unwrap_or(0) <= max_df)
        .map(|(k, w)| (k, w * w))
        .collect();
    let mut postings: HashMap<&str, Vec<usize>> = HashMap::new();
    for (c_idx, gs) in local_grams.iter().enumerate() {
        for g in gs {
            if idf_sq.contains_key(g.as_str()) {
                postings.entry(g.as_str()).or_default().push(c_idx);
            }
        }
    }
    let filt_norms: Vec<f64> = local_grams
        .iter()
        .map(|gs| {
            let s: f64 = gs
                .iter()
                .filter_map(|x| idf_sq.get(x))
                .sum();
            let rt = s.sqrt();
            if rt == 0.0 { 1.0 } else { rt }
        })
        .collect();

    let group_grams: Vec<HashSet<String>> = commentary_groups
        .iter()
        .map(|(_, entries)| {
            let joined = entries.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ");
            char_ngrams_sk(&norm_sanskrit_skeleton(&joined), 6)
        })
        .collect();

    let cos_all = |gset: &HashSet<String>| -> Vec<f64> {
        if gset.is_empty() {
            return vec![0.0; c_len];
        }
        let mut gn_sq = 0.0f64;
        let mut dots: HashMap<usize, f64> = HashMap::new();
        for tok in gset {
            if let Some(&w2) = idf_sq.get(tok.as_str()) {
                gn_sq += w2;
                if let Some(cs) = postings.get(tok.as_str()) {
                    for &c_idx in cs {
                        *dots.entry(c_idx).or_insert(0.0) += w2;
                    }
                }
            }
        }
        if gn_sq <= 0.0 {
            return vec![0.0; c_len];
        }
        let gn = gn_sq.sqrt();
        let mut row = vec![0.0; c_len];
        for (c_idx, dot) in dots {
            row[c_idx] = dot / (gn * filt_norms[c_idx]);
        }
        row
    };
    let cos_set = |gset: &HashSet<String>, c_idx: usize| -> f64 {
        if gset.is_empty() {
            return 0.0;
        }
        let lg = &local_grams[c_idx];
        let mut dot = 0.0f64;
        let mut gn_sq = 0.0f64;
        for x in gset {
            let w2 = idf_sq.get(x.as_str()).copied().unwrap_or(0.0);
            gn_sq += w2;
            if lg.contains(x) {
                dot += w2;
            }
        }
        if dot == 0.0 {
            return 0.0;
        }
        let gn = if gn_sq == 0.0 { 1.0 } else { gn_sq.sqrt() };
        dot / (gn * filt_norms[c_idx])
    };

    let sim: Vec<Vec<f64>> = group_grams.iter().map(cos_all).collect();
    let row_top: Vec<HashSet<usize>> = (0..g_len)
        .map(|g| {
            let mut ranked: Vec<usize> = (0..c_len).collect();
            ranked.sort_by(|&a, &b| sim[g][b].partial_cmp(&sim[g][a]).unwrap_or(std::cmp::Ordering::Equal));
            ranked.into_iter().take(6).collect()
        })
        .collect();

    let neg = -1e9f64;
    let mut dp = vec![vec![neg; c_len + 1]; g_len + 1];
    // op: 0=none, 1=skip_C, 2=skip_G, 3=match
    let mut back = vec![vec![(0usize, 0usize, 0u8); c_len + 1]; g_len + 1];
    dp[0][0] = 0.0;

    for g in 0..=g_len {
        for c in 0..=c_len {
            let cur = dp[g][c];
            if cur <= neg / 2.0 {
                continue;
            }
            if c < c_len && cur > dp[g][c + 1] {
                dp[g][c + 1] = cur;
                back[g][c + 1] = (g, c, 1);
            }
            if g < g_len {
                let v = cur - min_cos;
                if v > dp[g + 1][c] {
                    dp[g + 1][c] = v;
                    back[g + 1][c] = (g, c, 2);
                }
            }
            if g < g_len && c < c_len {
                let sc1 = sim[g][c];
                if sc1 >= min_cos {
                    let v = cur + sc1;
                    if v > dp[g + 1][c + 1] {
                        dp[g + 1][c + 1] = v;
                        back[g + 1][c + 1] = (g, c, 3);
                    }
                }
                if sc1 >= min_cos * 0.65 && row_top[g].contains(&c) {
                    let mut acc_g = group_grams[g].clone();
                    for m_cnt in 2..=max_merge.min(g_len - g) {
                        let sc_next = sim[g + m_cnt - 1][c];
                        if sc_next < min_cos * 0.55 || !row_top[g + m_cnt - 1].contains(&c) {
                            break;
                        }
                        acc_g.extend(group_grams[g + m_cnt - 1].iter().cloned());
                        let sc_comb = cos_set(&acc_g, c);
                        let v = cur + sc_comb + 0.15 * sc_next;
                        if sc_comb >= min_cos && v > dp[g + m_cnt][c + 1] {
                            dp[g + m_cnt][c + 1] = v;
                            back[g + m_cnt][c + 1] = (g, c, 3);
                        }
                    }
                }
            }
        }
    }

    let mut raw_steps = Vec::new();
    let (mut cg, mut cc) = (g_len, c_len);
    while cg > 0 || cc > 0 {
        let (pg, pc, op) = back[cg][cc];
        if op == 0 {
            break;
        }
        if op == 3 {
            raw_steps.push((pg, cg, pc));
        }
        cg = pg;
        cc = pc;
    }
    raw_steps.reverse();

    let mut mapped = Vec::with_capacity(raw_steps.len());
    let mut trace = Vec::new();
    for (pg, cg, pc) in raw_steps {
        let local_key = local_chapters[pc].0.clone();
        let mut merged_entries = Vec::new();
        for g_idx in pg..cg {
            let (gid, entries) = &commentary_groups[g_idx];
            merged_entries.extend(entries.iter().cloned());
            let r = (sim[g_idx][pc] * 10000.0).round() / 10000.0;
            trace.push((gid.clone(), local_key.clone(), r));
        }
        mapped.push((local_key, merged_entries));
    }
    (mapped, trace)
}

fn commentary_vnum_hint(loc: &str, text: &str) -> Option<usize> {
    static RE_TRAIL: OnceLock<Regex> = OnceLock::new();
    if let Some(last) = loc.split('.').next_back() {
        if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(v) = last.parse::<usize>() {
                return Some(v);
            }
        }
    }
    let re = RE_TRAIL.get_or_init(|| Regex::new(r"\|\|\s*(\d{1,3})(?:\s*[-–—]\s*\d{1,3})?\s*\|\|").unwrap());
    re.captures(text).and_then(|c| c[1].parse::<usize>().ok())
}

pub fn align_sanskrit_commentary_to_mula_blocks(
    local_mulas: &[String],
    commentary_entries: &[(String, String)],
    min_score: f64,
    strip_prefix_re: Option<&str>,
    max_per_mula: usize,
) -> Result<(Vec<String>, HashMap<String, usize>), String> {
    static RE_LEAD_SPLIT: OnceLock<Regex> = OnceLock::new();
    let re_lead = RE_LEAD_SPLIT.get_or_init(|| Regex::new(r"(?i)\biti\b|\|\||\|").unwrap());
    let strip_rx = match strip_prefix_re {
        Some(p) if !p.is_empty() => Some(Regex::new(p).map_err(|e| e.to_string())?),
        _ => None,
    };

    let m_len = local_mulas.len();
    let n_len = commentary_entries.len();
    if m_len == 0 || n_len == 0 {
        let mut st = HashMap::new();
        st.insert("local_blocks".into(), m_len);
        st.insert("source_entries".into(), n_len);
        st.insert("matched_entries".into(), 0);
        st.insert("unmatched_entries".into(), n_len);
        st.insert("inserted_slots".into(), 0);
        return Ok((vec![String::new(); m_len], st));
    }

    let (mula_g5, idf5, _) = build_idf_grams(local_mulas, 5);
    let (mula_g4, idf4, _) = build_idf_grams(local_mulas, 4);
    let mula_w5: Vec<f64> = mula_g5
        .iter()
        .map(|gs| {
            let s: f64 = gs.iter().map(|g| idf5[g]).sum();
            if s == 0.0 { 1.0 } else { s }
        })
        .collect();
    let mula_vnums = extract_mula_verse_numbers(local_mulas);
    let mula_v: Vec<usize> = mula_vnums
        .iter()
        .enumerate()
        .map(|(i, vr)| vr.map(|(a, _)| a).unwrap_or(i + 1))
        .collect();

    let mut scores = vec![vec![0.0f64; n_len]; m_len];
    for (j, (loc, raw_txt)) in commentary_entries.iter().enumerate() {
        let cleaned_raw = match &strip_rx {
            Some(rx) => rx.replace(raw_txt, "").trim().to_string(),
            None => raw_txt.clone(),
        };
        let skel = norm_sanskrit_skeleton(&cleaned_raw);
        if skel.chars().count() < 4 {
            continue;
        }
        let lead_raw = re_lead.split(&cleaned_raw).next().unwrap_or("");
        let mut lead_skel: String = norm_sanskrit_skeleton(lead_raw).chars().take(75).collect();
        if lead_skel.chars().count() < 6 {
            lead_skel = skel.chars().take(65).collect();
        }
        let lead_g4 = char_ngrams_sk(&lead_skel, 4);
        let lead_w = {
            let s: f64 = lead_g4
                .iter()
                .map(|g| idf4.get(g).copied().unwrap_or(0.3))
                .sum();
            if s == 0.0 { 1.0 } else { s }
        };
        let full_g5 = char_ngrams_sk(&skel, 5);
        let v_hint = commentary_vnum_hint(loc, &cleaned_raw);

        for i in 0..m_len {
            let lead_sum: f64 = lead_g4
                .iter()
                .filter(|g| mula_g4[i].contains(*g))
                .filter_map(|g| idf4.get(g))
                .sum();
            let lead_cov = lead_sum / lead_w;
            let full_sum: f64 = full_g5
                .iter()
                .filter(|g| mula_g5[i].contains(*g))
                .filter_map(|g| idf5.get(g))
                .sum();
            let full_cov = full_sum / mula_w5[i];
            let mut base = 0.55 * lead_cov + 0.45 * full_cov;
            if base >= 0.06 {
                if let Some(vh) = v_hint {
                    let dist = vh.abs_diff(mula_v[i]);
                    if dist <= 6 {
                        base += 0.06 * (1.0 - dist as f64 / 6.0);
                    }
                }
            }
            scores[i][j] = base;
        }
    }

    let neg = -1e9f64;
    let mut dp = vec![vec![neg; n_len + 1]; m_len + 1];
    // op: 0=none, 1=skip_L, 2=skip_C, 3=match
    let mut back = vec![vec![(0usize, 0usize, 0u8); n_len + 1]; m_len + 1];
    dp[0][0] = 0.0;

    for i in 0..=m_len {
        for j in 0..=n_len {
            let cur = dp[i][j];
            if cur <= neg / 2.0 {
                continue;
            }
            if i < m_len && cur > dp[i + 1][j] {
                dp[i + 1][j] = cur;
                back[i + 1][j] = (i, j, 1);
            }
            if j < n_len {
                let v = cur - min_score;
                if v > dp[i][j + 1] {
                    dp[i][j + 1] = v;
                    back[i][j + 1] = (i, j, 2);
                }
            }
            if i < m_len && j < n_len {
                let sc = scores[i][j];
                if sc >= min_score {
                    let v = cur + sc;
                    if v > dp[i + 1][j + 1] {
                        dp[i + 1][j + 1] = v;
                        back[i + 1][j + 1] = (i, j, 3);
                    }
                    let mut acc = sc;
                    for k_cnt in 2..(max_per_mula.max(1) + 1).min(n_len - j + 1) {
                        let sc_k = scores[i][j + k_cnt - 1];
                        if sc_k < min_score * 0.70 {
                            break;
                        }
                        acc += sc_k;
                        let v2 = cur + acc;
                        if v2 > dp[i + 1][j + k_cnt] {
                            dp[i + 1][j + k_cnt] = v2;
                            back[i + 1][j + k_cnt] = (i, j, 3);
                        }
                    }
                }
            }
        }
    }

    let mut raw_matches = Vec::new();
    let (mut ci, mut cj) = (m_len, n_len);
    while ci > 0 || cj > 0 {
        let (pi, pj, op) = back[ci][cj];
        if op == 0 {
            break;
        }
        if op == 3 {
            raw_matches.push((pi, pj, cj));
        }
        ci = pi;
        cj = pj;
    }
    raw_matches.reverse();

    let mut assigned = vec![Vec::new(); m_len];
    let mut matched_entries = 0usize;
    for (l_idx, j_start, j_end) in raw_matches {
        for j in j_start..j_end {
            let deva = transliterate_indike_sa_to_devanagari(&commentary_entries[j].1, strip_prefix_re)?;
            if !deva.is_empty() {
                assigned[l_idx].push(deva);
                matched_entries += 1;
            }
        }
    }
    let out: Vec<String> = assigned
        .into_iter()
        .map(|parts| parts.join("\n\n").trim().to_string())
        .collect();
    let inserted_slots = out.iter().filter(|x| !x.is_empty()).count();
    let mut st = HashMap::new();
    st.insert("local_blocks".into(), m_len);
    st.insert("source_entries".into(), n_len);
    st.insert("matched_entries".into(), matched_entries);
    st.insert("unmatched_entries".into(), n_len.saturating_sub(matched_entries));
    st.insert("inserted_slots".into(), inserted_slots);
    Ok((out, st))
}

pub fn solve_zero_drop_monotonic_dp(
    cand_scores: &[HashMap<usize, f64>],
    m_len: usize,
    stay_bonus: f64,
    dist_pen: Option<f64>,
    unanchored_move_pen: f64,
    pos_prior_weight: f64,
) -> Vec<usize> {
    let n_len = cand_scores.len();
    if m_len == 0 || n_len == 0 {
        return Vec::new();
    }
    let step_pen = dist_pen.unwrap_or(if m_len > 50 { 0.00015 } else { 0.0005 });
    let denom_m = (m_len.saturating_sub(1)).max(1) as f64;
    let denom_n = (n_len.saturating_sub(1)).max(1) as f64;

    let mut dp = vec![0.0f64; m_len];
    if pos_prior_weight > 0.0 {
        for (i, d) in dp.iter_mut().enumerate() {
            *d += pos_prior_weight * (1.0 - i as f64 / denom_m);
        }
    }
    for (&i, &sc) in &cand_scores[0] {
        if i < m_len {
            dp[i] += sc;
        }
    }
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(n_len);
    back.push((0..m_len).collect());

    for j in 1..n_len {
        let mut new_dp = vec![0.0f64; m_len];
        let mut b_row = vec![0usize; m_len];
        let mut best_shifted = dp[0];
        let mut best_k = 0usize;
        let frac_j = j as f64 / denom_n;
        let p0 = if pos_prior_weight > 0.0 {
            pos_prior_weight * (1.0 - frac_j)
        } else {
            0.0
        };
        new_dp[0] = dp[0] + stay_bonus + cand_scores[j].get(&0).copied().unwrap_or(0.0) + p0;
        b_row[0] = 0;

        for i in 1..m_len {
            let sc_i = cand_scores[j].get(&i).copied().unwrap_or(0.0);
            let pi = if pos_prior_weight > 0.0 {
                pos_prior_weight * (1.0 - (i as f64 / denom_m - frac_j).abs())
            } else {
                0.0
            };
            let anch_pen = if cand_scores[j].contains_key(&i) {
                0.0
            } else {
                unanchored_move_pen
            };
            let move_v = best_shifted - step_pen * (i as f64) - anch_pen;
            let stay_v = dp[i] + stay_bonus;
            if stay_v >= move_v {
                new_dp[i] = stay_v + sc_i + pi;
                b_row[i] = i;
            } else {
                new_dp[i] = move_v + sc_i + pi;
                b_row[i] = best_k;
            }
            let sh = dp[i] + step_pen * (i as f64);
            if sh > best_shifted {
                best_shifted = sh;
                best_k = i;
            }
        }
        dp = new_dp;
        back.push(b_row);
    }

    let mut cur_i = 0usize;
    let mut best_v = f64::NEG_INFINITY;
    for (i, &v) in dp.iter().enumerate() {
        if v > best_v {
            best_v = v;
            cur_i = i;
        }
    }
    let mut path = vec![0usize; n_len];
    for j in (0..n_len).rev() {
        path[j] = cur_i;
        cur_i = back[j][cur_i];
    }
    path
}

fn zero_drop_id_candidates(loc: &str) -> Vec<String> {
    let mut out = vec![loc.to_string()];
    let parts: Vec<&str> = loc.split('.').collect();
    if parts.len() >= 3 {
        out.push(parts[..parts.len() - 1].join("."));
    }
    out
}

pub fn align_sanskrit_commentary_zero_drop(
    host_mulas: &[String],
    commentary_entries: &[(String, String)],
    host_ids: Option<&[Option<String>]>,
    use_exact_ids: bool,
    stay_bonus: f64,
    dist_pen: Option<f64>,
    strip_prefix_re: Option<&str>,
) -> Result<(Vec<String>, HashMap<String, usize>), String> {
    static RE_LEAD: OnceLock<Regex> = OnceLock::new();
    let re_lead = RE_LEAD.get_or_init(|| Regex::new(r"(?i)\biti\b|\|\||\|").unwrap());
    let strip_rx = match strip_prefix_re {
        Some(p) if !p.is_empty() => Some(Regex::new(p).map_err(|e| e.to_string())?),
        _ => None,
    };

    let m_len = host_mulas.len();
    let n_len = commentary_entries.len();
    if m_len == 0 || n_len == 0 {
        let mut st = HashMap::new();
        st.insert("local_blocks".into(), m_len);
        st.insert("source_entries".into(), n_len);
        st.insert("exact_id_hits".into(), 0);
        st.insert("scored_entries".into(), 0);
        st.insert("inserted_slots".into(), 0);
        return Ok((vec![String::new(); m_len], st));
    }

    let mut id_to_idx: HashMap<String, usize> = HashMap::new();
    let mut range_prefix_to_idx: HashMap<String, usize> = HashMap::new();
    if use_exact_ids {
        if let Some(ids) = host_ids {
            for (idx, maybe_vid) in ids.iter().enumerate() {
                if let Some(vid) = maybe_vid.as_deref().filter(|s| !s.is_empty()) {
                    id_to_idx.entry(vid.to_string()).or_insert(idx);
                    if let Some((pfx, _)) = vid.split_once('-') {
                        range_prefix_to_idx.entry(pfx.to_string()).or_insert(idx);
                    }
                }
            }
        }
    }

    let (mula_g4, idf4, _) = build_idf_grams(host_mulas, 4);
    let (mula_g5, idf5, _) = build_idf_grams(host_mulas, 5);
    let mula_w5: Vec<f64> = mula_g5
        .iter()
        .map(|gs| {
            let s: f64 = gs.iter().map(|g| idf5[g]).sum();
            if s == 0.0 { 1.0 } else { s }
        })
        .collect();
    let mut inv4: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut inv5: HashMap<&str, Vec<usize>> = HashMap::new();
    for i in 0..m_len {
        for g in &mula_g4[i] {
            inv4.entry(g.as_str()).or_default().push(i);
        }
        for g in &mula_g5[i] {
            inv5.entry(g.as_str()).or_default().push(i);
        }
    }

    let mut cand_scores: Vec<HashMap<usize, f64>> = Vec::with_capacity(n_len);
    let mut exact_hits = 0usize;
    for (loc, raw_txt) in commentary_entries {
        let mut cs: HashMap<usize, f64> = HashMap::new();
        if !id_to_idx.is_empty() || !range_prefix_to_idx.is_empty() {
            for cand_loc in zero_drop_id_candidates(loc) {
                if let Some(&idx) = id_to_idx.get(&cand_loc) {
                    cs.insert(idx, 5.0);
                    exact_hits += 1;
                    break;
                }
                if let Some(&idx) = range_prefix_to_idx.get(&cand_loc) {
                    cs.insert(idx, 5.0);
                    exact_hits += 1;
                    break;
                }
            }
        }
        let cleaned_raw = match &strip_rx {
            Some(rx) => rx.replace(raw_txt, "").trim().to_string(),
            None => raw_txt.clone(),
        };
        let skel = norm_sanskrit_skeleton(&cleaned_raw);
        if skel.chars().count() >= 4 {
            let lead_raw = re_lead.split(&cleaned_raw).next().unwrap_or("");
            let mut lead_skel: String = norm_sanskrit_skeleton(lead_raw).chars().take(75).collect();
            if lead_skel.chars().count() < 6 {
                lead_skel = skel.chars().take(65).collect();
            }
            let lead_g4 = char_ngrams_sk(&lead_skel, 4);
            let lead_w = {
                let s: f64 = lead_g4
                    .iter()
                    .map(|g| idf4.get(g).copied().unwrap_or(0.3))
                    .sum();
                if s == 0.0 { 1.0 } else { s }
            };
            let full_g5 = char_ngrams_sk(&skel, 5);
            let mut lead_acc: HashMap<usize, f64> = HashMap::new();
            for g in &lead_g4 {
                if let Some(&w) = idf4.get(g) {
                    if w > 0.0 {
                        if let Some(idxs) = inv4.get(g.as_str()) {
                            for &i in idxs {
                                *lead_acc.entry(i).or_insert(0.0) += w;
                            }
                        }
                    }
                }
            }
            let mut full_acc: HashMap<usize, f64> = HashMap::new();
            for g in &full_g5 {
                if let Some(&w) = idf5.get(g) {
                    if w > 0.0 {
                        if let Some(idxs) = inv5.get(g.as_str()) {
                            for &i in idxs {
                                *full_acc.entry(i).or_insert(0.0) += w;
                            }
                        }
                    }
                }
            }
            let mut cands: HashSet<usize> = lead_acc.keys().copied().collect();
            cands.extend(full_acc.keys().copied());
            for i in cands {
                let lc = lead_acc.get(&i).copied().unwrap_or(0.0) / lead_w;
                let fc = full_acc.get(&i).copied().unwrap_or(0.0) / mula_w5[i];
                let sc = 0.55 * lc + 0.45 * fc;
                if sc >= 0.04 {
                    let cur = cs.get(&i).copied().unwrap_or(0.0);
                    if sc > cur {
                        cs.insert(i, sc);
                    }
                }
            }
        }
        cand_scores.push(cs);
    }

    let path = solve_zero_drop_monotonic_dp(&cand_scores, m_len, stay_bonus, dist_pen, 0.005, 0.0);
    let mut assigned = vec![Vec::new(); m_len];
    let mut scored = 0usize;
    for (j, i) in path.into_iter().enumerate() {
        if cand_scores[j].get(&i).copied().unwrap_or(0.0) > 0.0 {
            scored += 1;
        }
        let deva = transliterate_indike_sa_to_devanagari(&commentary_entries[j].1, strip_prefix_re)?
            .trim()
            .to_string();
        if !deva.is_empty() {
            assigned[i].push(deva);
        }
    }
    let out: Vec<String> = assigned
        .into_iter()
        .map(|parts| parts.join("\n\n").trim().to_string())
        .collect();
    let inserted = out.iter().filter(|x| !x.is_empty()).count();
    let mut st = HashMap::new();
    st.insert("local_blocks".into(), m_len);
    st.insert("source_entries".into(), n_len);
    st.insert("exact_id_hits".into(), exact_hits);
    st.insert("scored_entries".into(), scored);
    st.insert("inserted_slots".into(), inserted);
    Ok((out, st))
}

pub fn align_prose_translation_zero_drop(
    host_mulas: &[String],
    translation_entries: &[(String, Vec<String>)],
    host_ids: Option<&[Option<String>]>,
    use_exact_ids: bool,
    stay_bonus: f64,
    dist_pen: Option<f64>,
    pos_prior_weight: f64,
) -> (Vec<String>, HashMap<String, usize>) {
    let m_len = host_mulas.len();
    let n_len = translation_entries.len();
    if m_len == 0 || n_len == 0 {
        let mut st = HashMap::new();
        st.insert("local_blocks".into(), m_len);
        st.insert("source_entries".into(), n_len);
        st.insert("exact_id_hits".into(), 0);
        st.insert("scored_entries".into(), 0);
        st.insert("inserted_slots".into(), 0);
        return (vec![String::new(); m_len], st);
    }

    let mut id_to_idx: HashMap<String, usize> = HashMap::new();
    if use_exact_ids {
        if let Some(ids) = host_ids {
            for (idx, maybe_vid) in ids.iter().enumerate() {
                if let Some(vid) = maybe_vid.as_deref().filter(|s| !s.is_empty()) {
                    id_to_idx.entry(vid.to_string()).or_insert(idx);
                }
            }
        }
    }

    let (mula_g4, idf4, _) = build_idf_grams(host_mulas, 4);
    let mula_w4: Vec<f64> = mula_g4
        .iter()
        .map(|gs| {
            let s: f64 = gs.iter().map(|g| idf4[g]).sum();
            if s == 0.0 { 1.0 } else { s }
        })
        .collect();
    let mut inv4: HashMap<&str, Vec<usize>> = HashMap::new();
    for i in 0..m_len {
        for g in &mula_g4[i] {
            inv4.entry(g.as_str()).or_default().push(i);
        }
    }

    let mut cand_scores: Vec<HashMap<usize, f64>> = Vec::with_capacity(n_len);
    let mut formatted_texts = Vec::with_capacity(n_len);
    let mut exact_hits = 0usize;
    for (loc, lines) in translation_entries {
        let fmt = format_indike_en_block(lines, true).trim().to_string();
        let mut cs: HashMap<usize, f64> = HashMap::new();
        if !id_to_idx.is_empty() {
            for cand_loc in zero_drop_id_candidates(loc) {
                if let Some(&idx) = id_to_idx.get(&cand_loc) {
                    cs.insert(idx, 5.0);
                    exact_hits += 1;
                    break;
                }
            }
        }
        let en_g4 = english_to_sa4grams(&fmt);
        if !en_g4.is_empty() {
            let en_w = {
                let s: f64 = en_g4
                    .iter()
                    .map(|g| idf4.get(g).copied().unwrap_or(0.3))
                    .sum();
                if s == 0.0 { 1.0 } else { s }
            };
            let mut acc: HashMap<usize, f64> = HashMap::new();
            for g in &en_g4 {
                if let Some(&w) = idf4.get(g) {
                    if w > 0.0 {
                        if let Some(idxs) = inv4.get(g.as_str()) {
                            for &i in idxs {
                                *acc.entry(i).or_insert(0.0) += w;
                            }
                        }
                    }
                }
            }
            for (i, w_sum) in acc {
                let sc = 0.5 * (w_sum / en_w) + 0.5 * (w_sum / mula_w4[i]);
                if sc >= 0.03 {
                    let cur = cs.get(&i).copied().unwrap_or(0.0);
                    if sc > cur {
                        cs.insert(i, sc);
                    }
                }
            }
        }
        formatted_texts.push(fmt);
        cand_scores.push(cs);
    }

    let path = solve_zero_drop_monotonic_dp(
        &cand_scores,
        m_len,
        stay_bonus,
        dist_pen,
        0.004,
        pos_prior_weight,
    );
    let mut assigned = vec![Vec::new(); m_len];
    let mut scored = 0usize;
    for (j, i) in path.into_iter().enumerate() {
        if cand_scores[j].get(&i).copied().unwrap_or(0.0) > 0.0 {
            scored += 1;
        }
        if !formatted_texts[j].is_empty() {
            assigned[i].push(formatted_texts[j].clone());
        }
    }
    let out: Vec<String> = assigned
        .into_iter()
        .map(|parts| parts.join("\n\n").trim().to_string())
        .collect();
    let inserted = out.iter().filter(|x| !x.is_empty()).count();
    let mut st = HashMap::new();
    st.insert("local_blocks".into(), m_len);
    st.insert("source_entries".into(), n_len);
    st.insert("exact_id_hits".into(), exact_hits);
    st.insert("scored_entries".into(), scored);
    st.insert("inserted_slots".into(), inserted);
    (out, st)
}

pub fn fetch_url_cached(
    url: &str,
    cache_path: Option<&std::path::Path>,
    force: bool,
    delay_s: f64,
    min_bytes: usize,
) -> Result<String, String> {
    if let Some(cp) = cache_path {
        if !force && cp.is_file() && std::fs::metadata(cp).map(|m| m.len() as usize).unwrap_or(0) >= min_bytes {
            return std::fs::read_to_string(cp).map_err(|e| e.to_string());
        }
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (doc_curation indike/pramana research)")
        .build()
        .map_err(|e| e.to_string())?;
    let mut last_err = String::new();
    for attempt in 0..4usize {
        match client.get(url).send() {
            Ok(resp) => {
                if matches!(resp.status().as_u16(), 408 | 425 | 429 | 500 | 502 | 503 | 504) && attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_secs_f64(1.5 * (attempt + 1) as f64));
                    continue;
                }
                if !resp.status().is_success() {
                    return Err(format!("HTTP {} for {url}", resp.status()));
                }
                let text = resp.text().map_err(|e| e.to_string())?;
                if let Some(cp) = cache_path {
                    if let Some(p) = cp.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    let _ = std::fs::write(cp, &text);
                }
                if delay_s > 0.0 {
                    std::thread::sleep(std::time::Duration::from_secs_f64(delay_s));
                }
                return Ok(text);
            }
            Err(e) => {
                last_err = e.to_string();
                if attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_secs_f64(1.5 * (attempt + 1) as f64));
                }
            }
        }
    }
    Err(last_err)
}

pub fn list_node_children(doc_path_or_url: &str) -> Result<Vec<Value>, String> {
    let path = doc_path_from_url(doc_path_or_url);
    let quoted = if path.is_empty() {
        "%2F".to_string()
    } else {
        percent_encoding::utf8_percent_encode(&path, percent_encoding::NON_ALPHANUMERIC)
            .to_string()
            .replace("%2E", ".")
            .replace("%2A", "*")
            .replace("%21", "!")
            .replace("%7E", "~")
            .replace("%40", "@")
            .replace("%2D", "-")
            .replace("%5F", "_")
    };
    let mut children = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut url = format!("https://indike.org/pramana/api/v1/nodes/{quoted}/children?limit=1000");
        if let Some(ref c) = cursor {
            let qc = percent_encoding::utf8_percent_encode(c, percent_encoding::NON_ALPHANUMERIC).to_string();
            url.push_str(&format!("&cursor={qc}"));
        }
        let raw = fetch_url_cached(&url, None, true, 0.0, 2)?;
        let payload: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if let Some(arr) = payload.get("children").and_then(|v| v.as_array()) {
            children.extend(arr.iter().cloned());
        }
        cursor = payload
            .get("next_cursor")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if cursor.is_none() {
            return Ok(children);
        }
    }
}

pub fn fetch_doc_json(doc_path_or_url: &str) -> Result<Value, String> {
    let doc_path = doc_path_from_url(doc_path_or_url);
    let cache_dir = crate::hugo_site::expanduser("~/.cache/doc_curation/indike_pramana");
    let cp = std::path::PathBuf::from(cache_dir)
        .join("json")
        .join(format!("{}.json", doc_path.replace('/', "_")));
    let url = api_content_url(&doc_path, "json");
    let raw = fetch_url_cached(&url, Some(&cp), false, 0.12, 20)?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_urls_and_md_passages() {
        let doc = "in.niti.dharma.yajnavalkya~en-mt";
        assert_eq!(doc_path_from_url(&format!("https://indike.org/pramana/{doc}.1?format=md#p")), format!("{doc}.1"));
        assert_eq!(doc_path_from_url(&format!("/pramana/{doc}")), doc);
        assert_eq!(passage_md_url(doc), format!("https://indike.org/pramana/{doc}?format=md"));
        assert_eq!(normalize_passage_id(r"2.1.2\_2"), "2.1.2_2");
        assert_eq!(clean_indike_en_line(r"For sap \[I cut\] you; \*note\*"), "For sap [I cut] you; *note*");
    }

    #[test]
    fn test_avagraha_and_iast_preserving() {
        let out = transliterate_indike_sa_to_devanagari("dhvaniriti . 'apekṣate’ .. 1 .. ‘ayam pitā'", None).unwrap();
        assert!(out.contains("अपेक्षते’") || out.contains("‘अपेक्षते’"), "{out}");
        let m = iast_to_devanagari_preserving_markup(
            "See [note](https://example.com) (see Chapter 1) footnote{vīraḥ} and dharmaḥ.",
            "t",
            true,
            true,
        )
        .unwrap();
        assert!(m.contains("https://example.com"), "{m}");
        assert!(m.contains("[^t_1]: वीरः"), "{m}");
        assert!(m.contains("धर्मः।"), "{m}");
    }
}
