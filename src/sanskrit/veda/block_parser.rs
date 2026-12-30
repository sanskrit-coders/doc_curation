//! Unified section/stream block parser and partial-include helpers across VS, TS, TB, and TK hosts
//! ported from `doc_curation_projects/veda/dedup/block_parser.py` and `vaajasaneyi/dedup/section_parser.py`.

use std::collections::HashSet;
use std::sync::OnceLock;

use md_curation::content_processor::details::common::{parse_top_level_details, slice_chars};
use md_curation::content_processor::include::seeker;
use md_curation::content_processor::section_helper;
use md_curation::charmap::CharMap;
use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostTokenKind {
    Text,
    Details,
    Include,
}

#[derive(Debug, Clone)]
pub struct HostToken {
    pub kind: HostTokenKind,
    pub raw: String,
    pub title: String,
    pub body: String,
    pub url: String,
    pub is_open: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MantraGroup {
    pub av_token_idx: Option<usize>,
    pub vp_token_idx: Option<usize>,
    pub tika_token_indices: Vec<usize>,
    pub vp_summary: String,
    pub vp_text: String,
    pub is_vp_include: bool,
    pub vp_include_url: String,
    pub inline_tika_items: Vec<(String, String)>,
    pub inline_tika_idx: Option<usize>,
    pub inline_tika_indices: Vec<usize>,
    pub sarva_include_url: String,
    pub sarva_include_idx: Option<usize>,
    pub is_combined_include: bool,
}

pub fn format_details_block(summary: &str, body: &str, is_open: bool) -> String {
    let open_attr = if is_open { " open" } else { "" };
    format!("<details{open_attr}><summary>{summary}</summary>\n\n{}\n</details>", body.trim())
}

pub fn render_js_include_stub(
    url: &str,
    title: Option<&str>,
    collapsed: bool,
    includetitle: Option<&str>,
    heading_level: usize,
) -> String {
    let cls = if collapsed {
        "js_include collapsed"
    } else {
        "js_include"
    };
    if let Some(it) = includetitle {
        return format!(
            "<div class=\"{cls}\" includetitle=\"{it}\" newlevelforh1=\"{heading_level}\" unfilled url=\"{url}\">\n</div>"
        );
    }
    let t = title.unwrap_or("सर्वाष् टीकाः");
    let sum_tag = if collapsed { "<details>" } else { "<details open>" };
    format!(
        "<div class=\"{cls}\" newlevelforh1=\"{heading_level}\" title=\"{t}\" unfilled url=\"{url}\">\n\
         {sum_tag}<summary><h3>{t} ...{{Loading}}...</h3></summary>\n</details>\n</div>"
    )
}

pub fn tokenize_markdown_body(body: &str) -> Vec<HostToken> {
    enum SpanData {
        Include(String, String),
        Details(String, String, bool),
    }
    let top_incs = seeker::parse_js_includes(body, false, None, None, false, true).unwrap_or_default();
    let inc_spans: Vec<(usize, usize)> = top_incs.iter().map(|b| (b.start, b.end)).collect();
    let mut spans: Vec<(usize, usize, SpanData)> = Vec::new();
    for blk in &top_incs {
        spans.push((blk.start, blk.end, SpanData::Include(blk.url.clone(), blk.raw.clone())));
    }
    let map = CharMap::new(body);
    for (a, b, ttl, inner) in parse_top_level_details(body, false).unwrap_or_default() {
        if inc_spans
            .iter()
            .any(|(ia, ib)| (*ia <= a && b <= *ib) || (a <= *ia && *ib <= b))
        {
            continue;
        }
        let raw = slice_chars(body, &map, a, b);
        let gt_pos = raw.find('>').unwrap_or(raw.len());
        let is_open = raw[..gt_pos].contains(" open");
        spans.push((
            a,
            b,
            SpanData::Details(ttl.trim().to_string(), inner.trim().to_string(), is_open),
        ));
    }
    spans.sort_by_key(|x| x.0);

    let mut tokens = Vec::new();
    let mut cur = 0usize;
    for (a, b, data) in spans {
        if a > cur {
            let gap = slice_chars(body, &map, cur, a);
            if !gap.is_empty() {
                tokens.push(HostToken {
                    kind: HostTokenKind::Text,
                    raw: gap,
                    title: String::new(),
                    body: String::new(),
                    url: String::new(),
                    is_open: false,
                });
            }
        }
        match data {
            SpanData::Include(url, raw) => tokens.push(HostToken {
                kind: HostTokenKind::Include,
                raw,
                title: String::new(),
                body: String::new(),
                url,
                is_open: false,
            }),
            SpanData::Details(title, dbody, is_open) => tokens.push(HostToken {
                kind: HostTokenKind::Details,
                raw: slice_chars(body, &map, a, b),
                title,
                body: dbody,
                url: String::new(),
                is_open,
            }),
        }
        cur = b;
    }
    let total_chars = map.char_len();
    if cur < total_chars {
        let tail = slice_chars(body, &map, cur, total_chars);
        if !tail.is_empty() {
            tokens.push(HostToken {
                kind: HostTokenKind::Text,
                raw: tail,
                title: String::new(),
                body: String::new(),
                url: String::new(),
                is_open: false,
            });
        }
    }
    tokens
}

fn re_vp_kind_suffix() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s*-\s*(?:ऋक्|यजुः|ब्राह्मणम्)(?:\s|$)").unwrap())
}

pub fn format_vp_summary_with_kind(summary: &str, unit_kind: &str) -> String {
    let suffix = match unit_kind {
        "rk" => "ऋक्",
        "yajuh" => "यजुः",
        "brahmana" => "ब्राह्मणम्",
        _ => "",
    };
    let raw = Regex::new(r"\s{2,}")
        .unwrap()
        .replace_all(summary.trim(), " ")
        .into_owned();
    let raw = if raw.is_empty() {
        "विश्वास-प्रस्तुतिः".to_string()
    } else {
        raw
    };
    if suffix.is_empty() {
        return raw;
    }
    let (head, tail) = if let Some(idx) = raw.find('(') {
        (
            raw[..idx].trim_end().to_string(),
            format!(" {}", raw[idx..].trim_start()),
        )
    } else {
        (raw, String::new())
    };
    let head = re_vp_kind_suffix()
        .replace_all(&head, " ")
        .trim()
        .to_string();
    let head = if head.is_empty() {
        "विश्वास-प्रस्तुतिः"
    } else {
        &head
    };
    format!("{head} - {suffix}{tail}")
}

fn is_vp_details(tok: &HostToken) -> bool {
    tok.kind == HostTokenKind::Details && tok.title.starts_with("विश्वास-प्रस्तुतिः")
}

fn is_tika_details(tok: &HostToken) -> bool {
    tok.kind == HostTokenKind::Details && tok.title == "सर्वाष् टीकाः"
}

fn is_av_details(tok: &HostToken) -> bool {
    tok.kind == HostTokenKind::Details && tok.title.contains("अवतारिका")
}

fn is_vp_include(tok: &HostToken) -> bool {
    tok.kind == HostTokenKind::Include && tok.url.contains("/vishvAsa-prastutiH/")
}

fn is_sarva_include(tok: &HostToken) -> bool {
    tok.kind == HostTokenKind::Include && tok.url.contains("/sarvASh_TIkAH/")
}

fn is_combined_include(tok: &HostToken) -> bool {
    tok.kind == HostTokenKind::Include
        && (tok.url.contains("/yajuH/sarva-prastutiH/")
            || tok.url.contains("/brAhmaNam/sarva-prastutiH/"))
}

pub fn group_mantra_units(tokens: &[HostToken]) -> Vec<MantraGroup> {
    let mut groups = Vec::new();
    let mut pending_av: Option<usize> = None;
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.kind == HostTokenKind::Text {
            if tok.raw.contains("____")
                || !section_helper::find_headings(&tok.raw, 2, 6, false, true, true, false, true)
                    .map(|v| v.is_empty())
                    .unwrap_or(true)
            {
                pending_av = None;
            }
            i += 1;
            continue;
        }
        if is_av_details(tok) {
            pending_av = Some(i);
            i += 1;
            continue;
        }
        if is_combined_include(tok) {
            groups.push(MantraGroup {
                av_token_idx: pending_av,
                vp_token_idx: Some(i),
                is_vp_include: true,
                vp_include_url: tok.url.clone(),
                is_combined_include: true,
                ..Default::default()
            });
            pending_av = None;
            i += 1;
            continue;
        }
        if is_vp_details(tok) || is_vp_include(tok) {
            let mut grp = MantraGroup {
                av_token_idx: pending_av,
                vp_token_idx: Some(i),
                vp_summary: if tok.kind == HostTokenKind::Details {
                    tok.title.clone()
                } else {
                    "विश्वास-प्रस्तुतिः".to_string()
                },
                vp_text: if tok.kind == HostTokenKind::Details {
                    tok.body.clone()
                } else {
                    String::new()
                },
                is_vp_include: tok.kind == HostTokenKind::Include,
                vp_include_url: if tok.kind == HostTokenKind::Include {
                    tok.url.clone()
                } else {
                    String::new()
                },
                ..Default::default()
            };
            pending_av = None;
            let mut j = i + 1;
            while j < tokens.len() {
                let nt = &tokens[j];
                if nt.kind == HostTokenKind::Text {
                    if !nt.raw.trim().is_empty() {
                        break;
                    }
                    j += 1;
                    continue;
                }
                if is_tika_details(nt) {
                    grp.tika_token_indices.push(j);
                    if grp.inline_tika_idx.is_none() {
                        grp.inline_tika_idx = Some(j);
                    }
                    grp.inline_tika_indices.push(j);
                    for (_, _, k, v) in parse_top_level_details(&nt.body, false).unwrap_or_default() {
                        grp.inline_tika_items
                            .push((k.trim().to_string(), v.trim().to_string()));
                    }
                    j += 1;
                    continue;
                }
                if is_sarva_include(nt) {
                    grp.tika_token_indices.push(j);
                    grp.sarva_include_idx = Some(j);
                    grp.sarva_include_url = nt.url.clone();
                    j += 1;
                    continue;
                }
                break;
            }
            groups.push(grp);
            i = j;
            continue;
        }
        pending_av = None;
        i += 1;
    }
    groups
}

pub fn replace_group_tokens(
    tokens: &mut [HostToken],
    grp: &MantraGroup,
    new_vp_raw: Option<&str>,
    new_sarva_stub: Option<&str>,
    drop_inline_tika: bool,
    drop_sarva_include: bool,
) {
    let empty_text = || HostToken {
        kind: HostTokenKind::Text,
        raw: String::new(),
        title: String::new(),
        body: String::new(),
        url: String::new(),
        is_open: false,
    };
    if let (Some(vp), Some(idx)) = (new_vp_raw, grp.vp_token_idx) {
        tokens[idx] = HostToken {
            kind: HostTokenKind::Include,
            raw: vp.to_string(),
            title: String::new(),
            body: String::new(),
            url: String::new(),
            is_open: false,
        };
    }
    let t_idxs: Vec<usize> = if !grp.inline_tika_indices.is_empty() {
        grp.inline_tika_indices.clone()
    } else {
        grp.inline_tika_idx.into_iter().collect()
    };
    let will_reuse_first_tika =
        new_sarva_stub.is_some() && grp.sarva_include_idx.is_none() && grp.inline_tika_idx.is_some();
    if drop_inline_tika && !t_idxs.is_empty() {
        for (pos, &ti) in t_idxs.iter().enumerate() {
            tokens[ti] = empty_text();
            let is_reused_tail = will_reuse_first_tika && pos + 1 == t_idxs.len();
            if !is_reused_tail
                && ti + 1 < tokens.len()
                && tokens[ti + 1].kind == HostTokenKind::Text
                && tokens[ti + 1].raw.trim().is_empty()
            {
                tokens[ti + 1] = empty_text();
            }
        }
    }
    if drop_sarva_include {
        if let Some(si) = grp.sarva_include_idx {
            tokens[si] = empty_text();
        }
    }
    if let Some(stub) = new_sarva_stub {
        if let Some(si) = grp.sarva_include_idx {
            tokens[si] = HostToken {
                kind: HostTokenKind::Include,
                raw: stub.to_string(),
                title: String::new(),
                body: String::new(),
                url: String::new(),
                is_open: false,
            };
        } else if let Some(ii) = grp.inline_tika_idx {
            let raw = if drop_inline_tika {
                format!("\n\n{stub}\n\n")
            } else {
                stub.to_string()
            };
            tokens[ii] = HostToken {
                kind: HostTokenKind::Include,
                raw,
                title: String::new(),
                body: String::new(),
                url: String::new(),
                is_open: false,
            };
        } else if let Some(vi) = grp.vp_token_idx {
            tokens[vi].raw = format!("{}\n\n{stub}\n\n", tokens[vi].raw.trim_end());
        }
    }
}

pub fn render_tokens(fm: &str, tokens: &[HostToken]) -> String {
    let mut body: String = tokens.iter().map(|t| t.raw.as_str()).collect();
    body = Regex::new(r"(</div>)(<(?:details|div)\b|##)")
        .unwrap()
        .replace_all(&body, "$1\n\n$2")
        .into_owned();
    body = Regex::new(r"\n{3,}")
        .unwrap()
        .replace_all(&body, "\n\n")
        .trim()
        .to_string();
    if fm.is_empty() {
        format!("{body}\n")
    } else {
        format!("{}\n\n{body}\n", fm.trim_end())
    }
}

pub fn render_host_include_pair(
    exact_reading: bool,
    local_vp_text: &str,
    local_vp_summary: &str,
    vp_url: &str,
    sarva_url: &str,
    combined_url: &str,
    heading_level: usize,
) -> (Option<String>, Option<String>) {
    if exact_reading && !combined_url.is_empty() {
        return (
            Some(format!(
                "<div class=\"js_include\" includetitle=\"false\" newlevelforh1=\"{heading_level}\" unfilled url=\"{combined_url}\"></div>"
            )),
            None,
        );
    }
    let tk_stub = render_js_include_stub(sarva_url, Some("सर्वाष् टीकाः"), true, None, heading_level);
    if exact_reading && !vp_url.is_empty() {
        let vp_stub = render_js_include_stub(vp_url, Some("विश्वास-प्रस्तुतिः"), false, None, heading_level);
        return (Some(vp_stub), Some(tk_stub));
    }
    let vp_local = format_details_block(local_vp_summary, local_vp_text, true);
    (Some(vp_local), Some(tk_stub))
}

pub fn unique_titles_ordered(items: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for s in items {
        if seen.insert(s.clone()) {
            out.push(s.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_formats_vp_summary_kind() {
        assert_eq!(
            format_vp_summary_with_kind("विश्वास-प्रस्तुतिः (1/13 व्यत्यस्त-स्वराः)", "brahmana"),
            "विश्वास-प्रस्तुतिः - ब्राह्मणम् (1/13 व्यत्यस्त-स्वराः)"
        );
        let body = "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nअग्निः\n</details>\n\n\
                    <details><summary>सर्वाष् टीकाः</summary>\n\n<details><summary>मूलम्</summary>\n\nअग्निः\n</details>\n</details>\n";
        let toks = tokenize_markdown_body(body);
        let grps = group_mantra_units(&toks);
        assert_eq!(grps.len(), 1);
        assert_eq!(grps[0].inline_tika_items.len(), 1);
    }
}
