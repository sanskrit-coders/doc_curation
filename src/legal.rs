//! Utilities for searching, retrieving, formatting, and auditing court judgments.
//!
//! Supports Indian Kanoon HTML search & extraction, court PDF-to-Markdown cleanup
//! (`pdftotext -layout` wrapper + footer stripping + prose unwrapping), and
//! citation auditing across Markdown directories.

use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;
use walkdir::WalkDir;

const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IkSearchResult {
    pub doc_id: String,
    pub title: String,
    pub court: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IkDocument {
    pub doc_id: String,
    pub url: String,
    pub court: String,
    pub title: String,
    pub citations: String,
    pub author: String,
    pub bench: String,
    pub markdown_body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationAuditEntry {
    pub citation: String,
    pub kind: String,
    pub matched_files: Vec<String>,
    pub mentioned_in: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationAuditReport {
    pub total_files_scanned: usize,
    pub total_citations: usize,
    pub missing: Vec<CitationAuditEntry>,
    pub present: Vec<CitationAuditEntry>,
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())
}

pub fn extract_ik_doc_id(id_or_url: &str) -> Result<String, String> {
    let s = id_or_url.trim().trim_end_matches('/');
    if s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty() {
        return Ok(s.to_string());
    }
    let re = Regex::new(r"(?:/doc(?:fragment)?/|indiankanoon\.org/doc/)(\d+)").unwrap();
    if let Some(cap) = re.captures(s) {
        return Ok(cap[1].to_string());
    }
    Err(format!("Could not extract Indian Kanoon doc ID from: {id_or_url}"))
}

fn collapse_ws(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\s+").unwrap());
    re.replace_all(s.trim(), " ").into_owned()
}

fn strip_court_footers_from_text(s: &str) -> String {
    static RE_URL: OnceLock<Regex> = OnceLock::new();
    static RE_UPLOADED: OnceLock<Regex> = OnceLock::new();
    static RE_PAGE_OF: OnceLock<Regex> = OnceLock::new();
    static RE_PAGE_COLON: OnceLock<Regex> = OnceLock::new();
    static RE_SLASH_PAGE: OnceLock<Regex> = OnceLock::new();

    let mut out = s.replace('\u{000C}', "\n").replace('\u{00A0}', " ");
    out = RE_URL
        .get_or_init(|| Regex::new(r"https?://www\.mhc\.tn\.gov\.in/judis[^\n]*").unwrap())
        .replace_all(&out, "")
        .into_owned();
    out = RE_UPLOADED
        .get_or_init(|| Regex::new(r"\(\s*Uploaded on:\s*[^)]+\)").unwrap())
        .replace_all(&out, "")
        .into_owned();
    out = RE_PAGE_OF
        .get_or_init(|| Regex::new(r"(?m)^\s*Page\s+\d+\s+of\s+\d+\s*$").unwrap())
        .replace_all(&out, "")
        .into_owned();
    out = RE_PAGE_COLON
        .get_or_init(|| Regex::new(r"(?m)^\s*Page:\s*\d+\s*/\s*\d+\s*$").unwrap())
        .replace_all(&out, "")
        .into_owned();
    out = RE_SLASH_PAGE
        .get_or_init(|| Regex::new(r"(?m)^\s*\d{1,3}\s*/\s*\d{1,3}\s*$").unwrap())
        .replace_all(&out, "")
        .into_owned();
    out
}

pub fn search_indian_kanoon(
    query: &str,
    doctypes: Option<&str>,
    sort_recent: bool,
    limit: usize,
) -> Result<Vec<IkSearchResult>, String> {
    let mut full_q = query.trim().to_string();
    if let Some(dt) = doctypes.filter(|s| !s.trim().is_empty()) {
        full_q.push_str(" doctypes: ");
        full_q.push_str(dt.trim());
    }
    if sort_recent {
        full_q.push_str(" sortby: mostrecent");
    }
    let encoded = utf8_percent_encode(&full_q, NON_ALPHANUMERIC).to_string();
    let url = format!("https://indiankanoon.org/search/?formInput={encoded}");
    let client = http_client()?;
    let html = client
        .get(&url)
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .text()
        .map_err(|e| e.to_string())?;
    parse_ik_search_html(&html, limit)
}

pub fn parse_ik_search_html(html: &str, limit: usize) -> Result<Vec<IkSearchResult>, String> {
    let doc = Html::parse_document(html);
    let art_sel = Selector::parse("article.result, div.result").unwrap();
    let title_sel = Selector::parse("h4.result_title a, div.result_title a").unwrap();
    let src_sel = Selector::parse("span.docsource").unwrap();
    let head_sel = Selector::parse("div.headline").unwrap();
    let full_doc_sel = Selector::parse("a.cite_tag[href*='/doc/']").unwrap();

    let mut results = Vec::new();
    for art in doc.select(&art_sel) {
        let Some(title_a) = art.select(&title_sel).next() else {
            continue;
        };
        let title = collapse_ws(&title_a.text().collect::<Vec<_>>().join(""));
        let href = art
            .select(&full_doc_sel)
            .next()
            .and_then(|a| a.value().attr("href"))
            .or_else(|| title_a.value().attr("href"))
            .unwrap_or("");
        let Ok(doc_id) = extract_ik_doc_id(href) else {
            continue;
        };
        let court = art
            .select(&src_sel)
            .next()
            .map(|e| collapse_ws(&e.text().collect::<Vec<_>>().join("")))
            .unwrap_or_default();
        let snippet = art
            .select(&head_sel)
            .next()
            .map(|e| collapse_ws(&e.text().collect::<Vec<_>>().join(" ")))
            .unwrap_or_default();
        results.push(IkSearchResult {
            url: format!("https://indiankanoon.org/doc/{doc_id}/"),
            doc_id,
            title,
            court,
            snippet,
        });
        if limit > 0 && results.len() >= limit {
            break;
        }
    }
    Ok(results)
}

fn element_has_skip_class(el: ElementRef) -> bool {
    let val = el.value();
    let cls = val.attr("class").unwrap_or("");
    for skip in [
        "ad_doc",
        "expanded_headline",
        "hidden_text",
        "docsource_main",
        "doc_title",
        "doc_citations",
        "doc_author",
        "doc_bench",
        "premium-banner",
    ] {
        if cls.split_whitespace().any(|c| c == skip) {
            return true;
        }
    }
    false
}

fn collect_inline_text(el: ElementRef) -> String {
    let mut buf = String::new();
    for child in el.children() {
        match child.value() {
            Node::Text(t) => buf.push_str(&t.text),
            Node::Element(ch_el) => {
                if let Some(ch_ref) = ElementRef::wrap(child) {
                    if ch_el.name() == "a" {
                        // Preserve anchor text without noisy internal Indian Kanoon /doc/ links
                        buf.push_str(&collect_inline_text(ch_ref));
                    } else if ch_el.name() == "br" {
                        buf.push('\n');
                    } else {
                        buf.push_str(&collect_inline_text(ch_ref));
                    }
                }
            }
            _ => {}
        }
    }
    buf
}

fn clean_para_text(raw: &str) -> String {
    let stripped = strip_court_footers_from_text(raw);
    let collapsed = collapse_ws(&stripped);
    // Clean stray "https://www.mhc.tn.gov.in/judis" left inline after collapse
    static RE_INLINE_JUDIS: OnceLock<Regex> = OnceLock::new();
    let s = RE_INLINE_JUDIS
        .get_or_init(|| {
            Regex::new(r"\s*\d{1,3}/\d{1,3}\s+https?://www\.mhc\.tn\.gov\.in/judis\s*")
                .unwrap()
        })
        .replace_all(&collapsed, " ")
        .into_owned();
    collapse_ws(&s)
}

fn render_judgment_children(el: ElementRef, blocks: &mut Vec<String>) {
    for child in el.children() {
        let Some(ch) = ElementRef::wrap(child) else {
            continue;
        };
        if element_has_skip_class(ch) {
            continue;
        }
        let name = ch.value().name();
        match name {
            "p" => {
                let txt = clean_para_text(&collect_inline_text(ch));
                if !txt.is_empty() {
                    blocks.push(txt);
                }
            }
            "blockquote" => {
                let raw = collect_inline_text(ch);
                let inner_p_sel = Selector::parse("p").unwrap();
                let ps: Vec<String> = ch
                    .select(&inner_p_sel)
                    .map(|p| clean_para_text(&collect_inline_text(p)))
                    .filter(|s| !s.is_empty())
                    .collect();
                let lines = if !ps.is_empty() {
                    ps
                } else {
                    raw.split('\n')
                        .map(clean_para_text)
                        .filter(|s| !s.is_empty())
                        .collect()
                };
                if !lines.is_empty() {
                    let quoted = lines
                        .into_iter()
                        .map(|l| format!("> {l}"))
                        .collect::<Vec<_>>()
                        .join("\n>\n");
                    blocks.push(quoted);
                }
            }
            "pre" => {
                let raw = strip_court_footers_from_text(&collect_inline_text(ch));
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if !trimmed.contains('\n') && trimmed.len() <= 80 {
                    let collapsed = collapse_ws(trimmed);
                    if matches!(
                        collapsed.as_str(),
                        "JUDGMENT" | "ORDER" | "COMMON JUDGMENT" | "JUDGEMENT"
                    ) {
                        blocks.push(format!("## {collapsed}"));
                    } else {
                        blocks.push(collapsed);
                    }
                } else {
                    blocks.push(format!("```text\n{trimmed}\n```"));
                }
            }
            "h1" | "h2" | "h3" | "h4" => {
                let txt = clean_para_text(&collect_inline_text(ch));
                if !txt.is_empty() {
                    let hashes = if name == "h1" || name == "h2" { "##" } else { "###" };
                    blocks.push(format!("{hashes} {txt}"));
                }
            }
            "div" | "span" | "section" => {
                render_judgment_children(ch, blocks);
            }
            _ => {
                let txt = clean_para_text(&collect_inline_text(ch));
                if !txt.is_empty() {
                    blocks.push(txt);
                }
            }
        }
    }
}

pub fn parse_indian_kanoon_html(html: &str, id_or_url: &str) -> Result<IkDocument, String> {
    let doc_id = extract_ik_doc_id(id_or_url)?;
    let url = format!("https://indiankanoon.org/doc/{doc_id}/");
    let doc = Html::parse_document(html);

    let sel_judg = Selector::parse("div.judgments").unwrap();
    let judg = doc
        .select(&sel_judg)
        .next()
        .ok_or_else(|| format!("No div.judgments found in Indian Kanoon doc {doc_id}"))?;

    let text_of = |css: &str| -> String {
        let sel = Selector::parse(css).unwrap();
        judg.select(&sel)
            .next()
            .map(|e| collapse_ws(&e.text().collect::<Vec<_>>().join(" ")))
            .unwrap_or_default()
    };

    let court = text_of("h3.docsource_main");
    let mut title = text_of("h2.doc_title");
    if title.is_empty() {
        let sel_title = Selector::parse("title").unwrap();
        title = doc
            .select(&sel_title)
            .next()
            .map(|e| collapse_ws(&e.text().collect::<Vec<_>>().join(" ")))
            .unwrap_or_else(|| format!("Indian Kanoon {doc_id}"));
    }
    let citations = text_of("h3.doc_citations");
    let author = text_of("h3.doc_author");
    let bench = text_of("h3.doc_bench");

    let mut blocks = Vec::new();
    render_judgment_children(judg, &mut blocks);

    Ok(IkDocument {
        doc_id,
        url,
        court,
        title,
        citations,
        author,
        bench,
        markdown_body: blocks.join("\n\n"),
    })
}

pub fn fetch_indian_kanoon_doc_with_cache(
    id_or_url: &str,
    cache_dir: Option<&Path>,
    delay_ms: u64,
) -> Result<IkDocument, String> {
    let doc_id = extract_ik_doc_id(id_or_url)?;
    if let Some(dir) = cache_dir {
        let cached = dir.join(format!("{doc_id}.html"));
        if cached.is_file() {
            if let Ok(html) = fs::read_to_string(&cached) {
                if html.len() > 500 {
                    return parse_indian_kanoon_html(&html, &doc_id);
                }
            }
        }
    }

    let url = format!("https://indiankanoon.org/doc/{doc_id}/");
    let client = http_client()?;
    let mut last_err = String::new();
    for attempt in 0..4u64 {
        let resp = client.get(&url).send().map_err(|e| e.to_string())?;
        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            let wait_s = 8 * (attempt + 1);
            std::thread::sleep(Duration::from_secs(wait_s));
            last_err = format!("HTTP 429 for doc/{doc_id}");
            continue;
        }
        let html = resp
            .error_for_status()
            .map_err(|e| e.to_string())?
            .text()
            .map_err(|e| e.to_string())?;
        if let Some(dir) = cache_dir {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            fs::write(dir.join(format!("{doc_id}.html")), &html).map_err(|e| e.to_string())?;
        }
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        return parse_indian_kanoon_html(&html, &doc_id);
    }
    Err(if last_err.is_empty() {
        format!("Failed to fetch doc/{doc_id}")
    } else {
        last_err
    })
}

pub fn fetch_indian_kanoon_doc(id_or_url: &str) -> Result<IkDocument, String> {
    fetch_indian_kanoon_doc_with_cache(id_or_url, None, 0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchFetchJob {
    pub doc_id: String,
    pub out_path: PathBuf,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub court_override: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchFetchSummary {
    pub doc_id: String,
    pub out_path: PathBuf,
    pub court: String,
    pub title: String,
    pub citations: String,
    pub body_len: usize,
}

pub fn format_ik_markdown_with_options(
    doc: &IkDocument,
    title_override: Option<&str>,
    court_override: Option<&str>,
    extra_note: Option<&str>,
) -> String {
    let front_title = title_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&doc.title)
        .replace('"', "\\\"");
    let court = court_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&doc.court);
    let mut out = format!("+++\ntitle = \"{front_title}\"\n+++\n\n");
    out.push_str(&format!("Source: [Indian Kanoon]({})\n\n", doc.url));
    if let Some(note) = extra_note.filter(|s| !s.trim().is_empty()) {
        let trimmed = note.trim();
        if trimmed.starts_with('>') {
            out.push_str(&format!("{trimmed}\n\n"));
        } else {
            out.push_str(&format!("> {trimmed}\n\n"));
        }
    }
    if !court.is_empty() {
        out.push_str(&format!("**Court:** {court}  \n"));
    }
    if !doc.title.is_empty() {
        out.push_str(&format!("**Case:** {}  \n", doc.title));
    }
    if !doc.citations.is_empty() {
        out.push_str(&format!("**{}**  \n", doc.citations));
    }
    if !doc.author.is_empty() {
        out.push_str(&format!("**{}**  \n", doc.author));
    }
    if !doc.bench.is_empty() {
        out.push_str(&format!("**{}**  \n", doc.bench));
    }
    out.push_str("\n---\n\n");
    out.push_str(&doc.markdown_body);
    out.push('\n');
    out
}

pub fn format_ik_markdown(
    doc: &IkDocument,
    title_override: Option<&str>,
    extra_note: Option<&str>,
) -> String {
    format_ik_markdown_with_options(doc, title_override, None, extra_note)
}

pub fn batch_fetch_indian_kanoon(
    jobs_json: &Path,
    cache_dir: Option<&Path>,
    delay_ms: u64,
) -> Result<Vec<BatchFetchSummary>, String> {
    let raw = fs::read_to_string(jobs_json).map_err(|e| e.to_string())?;
    let jobs: Vec<BatchFetchJob> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut summary = Vec::with_capacity(jobs.len());
    for job in jobs {
        let doc = fetch_indian_kanoon_doc_with_cache(&job.doc_id, cache_dir, delay_ms)?;
        let md = format_ik_markdown_with_options(
            &doc,
            job.title.as_deref(),
            job.court_override.as_deref(),
            job.notes.as_deref(),
        );
        if let Some(parent) = job.out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&job.out_path, md).map_err(|e| e.to_string())?;
        summary.push(BatchFetchSummary {
            doc_id: doc.doc_id,
            out_path: job.out_path,
            court: job
                .court_override
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(doc.court),
            title: doc.title,
            citations: doc.citations,
            body_len: doc.markdown_body.len(),
        });
    }
    Ok(summary)
}

pub fn clean_court_pdf_text(raw: &str) -> String {
    let norm = raw.replace("\r\n", "\n").replace('\r', "\n");
    let skip_patterns = [
        Regex::new(r"^\s*https?://www\.mhc\.tn\.gov\.in/judis.*$").unwrap(),
        Regex::new(r"^\s*\(\s*Uploaded on:.*\)\s*$").unwrap(),
        Regex::new(r"^\s*\d{1,3}/\d{1,3}\s*$").unwrap(),
        Regex::new(r"^\s*Page\s*\d+\s+of\s+\d+\s*$").unwrap(),
        Regex::new(r"^\s*_{4,}\s*$").unwrap(),
    ];
    let mut cleaned = Vec::new();
    for line in norm.lines() {
        let line = line.replace('\u{000C}', "");
        if skip_patterns.iter().any(|p| p.is_match(&line)) {
            continue;
        }
        cleaned.push(line.trim_end().to_string());
    }
    let joined = cleaned.join("\n");
    static RE_MULTI_NL: OnceLock<Regex> = OnceLock::new();
    RE_MULTI_NL
        .get_or_init(|| Regex::new(r"\n{3,}").unwrap())
        .replace_all(&joined, "\n\n")
        .trim()
        .to_string()
}

pub fn unwrap_layout_prose(text: &str) -> String {
    static PARA_START: OnceLock<Regex> = OnceLock::new();
    static MULTI_SPACE: OnceLock<Regex> = OnceLock::new();
    let para_re = PARA_START.get_or_init(|| {
        Regex::new(r"^\s{25,}|^\s*(?:\d+\.|●|•|\([IVX]+\)\.?|Discussion on Point)").unwrap()
    });
    let space_re = MULTI_SPACE.get_or_init(|| Regex::new(r"\s{2,}").unwrap());

    let mut paras: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    for line in text.lines() {
        let s = space_re.replace_all(line.trim(), " ").into_owned();
        if s.is_empty() {
            continue;
        }
        if para_re.is_match(line) && !cur.is_empty() {
            paras.push(cur.join(" "));
            cur.clear();
        }
        cur.push(s);
    }
    if !cur.is_empty() {
        paras.push(cur.join(" "));
    }
    paras.join("\n\n")
}

pub fn format_court_pdf_markdown(
    raw_layout_text: &str,
    title: &str,
    source_url: Option<&str>,
) -> String {
    let body0 = clean_court_pdf_text(raw_layout_text);
    let body = ["COMMON JUDGMENT", "JUDGMENT", "ORDER"]
        .iter()
        .find_map(|marker| {
            body0.split_once(marker).map(|(head, tail)| {
                let head_block = format!("```text\n{}\n```", head.trim());
                let tail_clean = unwrap_layout_prose(tail);
                format!("{head_block}\n\n## {marker}\n\n{tail_clean}")
            })
        })
        .unwrap_or_else(|| unwrap_layout_prose(&body0));

    let escaped_title = title.replace('"', "\\\"");
    let mut out = format!("+++\ntitle = \"{escaped_title}\"\n+++\n\n");
    if let Some(u) = source_url.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("Source: [{u}]({u})\n\n"));
    }
    out.push_str("---\n\n");
    out.push_str(&body);
    out.push('\n');
    out
}

pub fn pdf_to_markdown(
    pdf_path_or_url: &str,
    out_md: &Path,
    title: Option<&str>,
    source_url: Option<&str>,
) -> Result<PathBuf, String> {
    let tmp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (pdf_path, derived_source) = if pdf_path_or_url.starts_with("http://")
        || pdf_path_or_url.starts_with("https://")
    {
        let dl_path = tmp_dir.path().join("court_order.pdf");
        let client = http_client()?;
        let bytes = client
            .get(pdf_path_or_url)
            .send()
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .bytes()
            .map_err(|e| e.to_string())?;
        fs::write(&dl_path, &bytes).map_err(|e| e.to_string())?;
        (dl_path, source_url.or(Some(pdf_path_or_url)))
    } else {
        (PathBuf::from(pdf_path_or_url), source_url)
    };

    let txt_path = tmp_dir.path().join("court_order.txt");
    let status = Command::new("pdftotext")
        .arg("-layout")
        .arg(&pdf_path)
        .arg(&txt_path)
        .status()
        .map_err(|e| format!("Failed to invoke pdftotext: {e}"))?;
    if !status.success() {
        return Err(format!("pdftotext -layout failed with {status}"));
    }
    let raw = fs::read_to_string(&txt_path).map_err(|e| e.to_string())?;
    let title_str = title
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            out_md
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("court-order")
                .to_string()
        });
    let md = format_court_pdf_markdown(&raw, &title_str, derived_source);
    if let Some(parent) = out_md.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(out_md, md).map_err(|e| e.to_string())?;
    Ok(out_md.to_path_buf())
}

fn normalize_citation_key(s: &str) -> String {
    collapse_ws(s)
        .replace('.', "")
        .replace(',', "")
        .to_ascii_lowercase()
}

pub fn audit_citations(dir: &Path) -> Result<CitationAuditReport, String> {
    let re_reporter = Regex::new(
        r"(?:\(\d{4}\)\s*)?(?:ILR\s+\d+\s+Mad\.?\s+\d+|\d+\s+(?:Mad\.?\s*L\.?J\.?|MLJ|MWN(?:\s*\(Civil\))?|Mad\.?\s*L\.?W\.?|LW)\s+\d+|AIR\s+\d{4}\s+(?:Mad|PC|SC)\s+\d+|\d{4}:MHC:\d+|\d{4}\s+INSC\s+\d+)",
    )
    .unwrap();
    let re_case_no = Regex::new(
        r"(?:A\.S\.|S\.A\.|O\.S\.|W\.P\.|W\.A\.|C\.A\.|O\.A\.|Cont\.P\.|SLP\(C\)|Appeal\s+Suit)\s*Nos?\.?\s*\d+\s+of\s+\d{4}",
    )
    .unwrap();

    let mut md_files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file()
            && entry.path().extension().and_then(|s| s.to_str()) == Some("md")
        {
            md_files.push(entry.path().to_path_buf());
        }
    }
    md_files.sort();

    // Index dedicated judgment/order files (in articles/ folders whose filename or header looks like a court judgment)
    let mut judgment_files: Vec<(String, String)> = Vec::new();
    let mut cited: BTreeMap<String, (String, String, BTreeSet<String>)> = BTreeMap::new();

    for path in &md_files {
        let rel = path
            .strip_prefix(dir)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let lower_head: String = content.chars().take(4000).collect::<String>().to_ascii_lowercase();
        let is_judgment_doc = (rel.contains("articles/")
            && (rel.contains("judgement")
                || rel.contains("judgment")
                || rel.contains("order")
                || rel.contains("scheme")
                || rel.contains("bashyakar")
                || rel.contains("elephant")
                || lower_head.contains("high court of judicature")
                || lower_head.contains("equivalent citations:")))
            || lower_head.contains("common judgment");
        if is_judgment_doc {
            judgment_files.push((rel.clone(), normalize_citation_key(&lower_head)));
        }

        for m in re_reporter.find_iter(&content) {
            let raw = collapse_ws(m.as_str());
            let key = normalize_citation_key(&raw);
            let entry = cited
                .entry(key)
                .or_insert_with(|| (raw, "reporter".to_string(), BTreeSet::new()));
            entry.2.insert(rel.clone());
        }
        for m in re_case_no.find_iter(&content) {
            let raw = collapse_ws(m.as_str());
            let key = normalize_citation_key(&raw);
            let entry = cited
                .entry(key)
                .or_insert_with(|| (raw, "case_no".to_string(), BTreeSet::new()));
            entry.2.insert(rel.clone());
        }
    }

    let mut missing = Vec::new();
    let mut present = Vec::new();
    for (norm_key, (raw, kind, files)) in cited {
        let matched: Vec<String> = judgment_files
            .iter()
            .filter(|(_, head_norm)| head_norm.contains(&norm_key))
            .map(|(rel, _)| rel.clone())
            .collect();
        let item = CitationAuditEntry {
            citation: raw,
            kind,
            matched_files: matched.clone(),
            mentioned_in: files.into_iter().collect(),
        };
        if matched.is_empty() {
            missing.push(item);
        } else {
            present.push(item);
        }
    }

    Ok(CitationAuditReport {
        total_files_scanned: md_files.len(),
        total_citations: missing.len() + present.len(),
        missing,
        present,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WaybackSaveRow {
    pub status: String,
    pub url: String,
    pub archive_url: String,
}

/// Extract unique `http://` / `https://` URLs from free text (preserving first-seen order).
pub fn extract_urls_from_text(text: &str) -> Vec<String> {
    let re = Regex::new(r"https?://[^\s<>()\[\]]+").unwrap();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for m in re.find_iter(text) {
        let u = m.as_str().trim_end_matches(&[',', '.', ';', ':', ')', '"', '\''][..]);
        if !u.is_empty() && seen.insert(u.to_string()) {
            out.push(u.to_string());
        }
    }
    out
}

pub fn format_wayback_tsv(rows: &[WaybackSaveRow]) -> String {
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        lines.push(format!("{}\t{}\t{}", r.status, r.url, r.archive_url));
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    }
}

/// Submit URLs politely to Wayback Machine (`https://web.archive.org/save/<url>`),
/// recording HTTP status / snapshot URL into an optional TSV file.
pub fn submit_wayback_urls(
    urls: &[String],
    out_tsv: Option<&Path>,
    delay_ms: u64,
) -> Result<Vec<WaybackSaveRow>, String> {
    let client = http_client()?;
    let mut rows = Vec::with_capacity(urls.len());
    for (idx, raw_url) in urls.iter().enumerate() {
        let save_endpoint = format!("https://web.archive.org/save/{raw_url}");
        let row = match client.get(&save_endpoint).send() {
            Ok(resp) => {
                let code = resp.status();
                let final_url = resp.url().to_string();
                let status = if code.is_success() {
                    code.as_u16().to_string()
                } else {
                    format!("HTTP_{}", code.as_u16())
                };
                WaybackSaveRow {
                    status,
                    url: raw_url.clone(),
                    archive_url: final_url,
                }
            }
            Err(e) => WaybackSaveRow {
                status: "ERR".to_string(),
                url: raw_url.clone(),
                archive_url: e.to_string(),
            },
        };
        eprintln!("[{}/{}] {} -> {}", idx + 1, urls.len(), row.status, row.url);
        rows.push(row);
        if delay_ms > 0 && idx + 1 < urls.len() {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
    }
    if let Some(p) = out_tsv {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(p, format_wayback_tsv(&rows)).map_err(|e| e.to_string())?;
    }
    Ok(rows)
}

/// Write a deterministic `sha256sum -c`-compatible `SHA256SUMS.txt` manifest
/// over all regular files under `dir` (excluding the manifest itself).
pub fn write_sha256_manifest(dir: &Path, out_path: Option<&Path>) -> Result<Vec<String>, String> {
    use sha2::{Digest, Sha256};

    let manifest_path = out_path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| dir.join("SHA256SUMS.txt"));
    let manifest_canon = manifest_path.file_name().and_then(|s| s.to_str());

    let mut files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            if entry.path() == manifest_path
                || (out_path.is_none()
                    && entry.path().parent() == Some(dir)
                    && entry.path().file_name().and_then(|s| s.to_str()) == manifest_canon)
            {
                continue;
            }
            files.push(entry.path().to_path_buf());
        }
    }
    files.sort();

    let mut lines = Vec::with_capacity(files.len());
    for p in files {
        let data = fs::read(&p).map_err(|e| format!("Failed reading {}: {e}", p.display()))?;
        let digest = Sha256::digest(&data);
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let rel = p
            .strip_prefix(dir)
            .unwrap_or(&p)
            .to_string_lossy()
            .to_string();
        lines.push(format!("{hex}  {rel}"));
    }

    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    fs::write(&manifest_path, body).map_err(|e| e.to_string())?;
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_ik_doc_id() {
        assert_eq!(extract_ik_doc_id("1858081").unwrap(), "1858081");
        assert_eq!(
            extract_ik_doc_id("https://indiankanoon.org/doc/177436507/").unwrap(),
            "177436507"
        );
        assert_eq!(
            extract_ik_doc_id("/docfragment/204756/?formInput=foo").unwrap(),
            "204756"
        );
        assert!(extract_ik_doc_id("not-a-doc").is_err());
    }

    #[test]
    fn test_parse_ik_search_and_doc_html() {
        let search_html = r#"
        <html><body><article class="result">
          <h4 class="result_title"><a href="/docfragment/204756/?formInput=foo">Ayya Raghunatha vs Thiruvengadachariar on 24 September, 1915</a></h4>
          <div class="headline">Equivalent citations: AIR 1916 Mad 686</div>
          <div class="hlbottom"><span class="docsource">Madras High Court</span><a class="cite_tag" href="/doc/204756/">Full Document</a></div>
        </article></body></html>"#;
        let res = parse_ik_search_html(search_html, 10).unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].doc_id, "204756");
        assert_eq!(res[0].court, "Madras High Court");

        let doc_html = r#"
        <html><body><div class="judgments">
          <div class="ad_doc">PRISM AI AD</div>
          <h3 class="docsource_main">Madras High Court</h3>
          <h2 class="doc_title">Test v. State on 1 May, 1882</h2>
          <h3 class="doc_citations">Equivalent citations: (1882) ILR 5 Mad 313</h3>
          <pre id="pre_1">JUDGMENT</pre>
          <p id="p_1">1. First paragraph.
          https://www.mhc.tn.gov.in/judis ( Uploaded on: 01/12/2025 06:21:32 pm )</p>
          <blockquote><p>Quoted holding.</p></blockquote>
        </div></body></html>"#;
        let parsed = parse_indian_kanoon_html(doc_html, "1858081").unwrap();
        assert_eq!(parsed.court, "Madras High Court");
        assert!(parsed.markdown_body.contains("## JUDGMENT"));
        assert!(parsed.markdown_body.contains("1. First paragraph."));
        assert!(!parsed.markdown_body.contains("PRISM AI AD"));
        assert!(!parsed.markdown_body.contains("mhc.tn.gov.in"));
        assert!(parsed.markdown_body.contains("> Quoted holding."));
    }

    #[test]
    fn test_format_court_pdf_markdown() {
        let raw = "IN THE HIGH COURT OF JUDICATURE AT MADRAS\nW.P. No. 1 of 2025\nhttps://www.mhc.tn.gov.in/judis ( Uploaded on: 01/12/2025 06:21:32 pm )\n1/10\nORDER\n                          1. First line\ncontinues here.\n                          2. Second para.";
        let md = format_court_pdf_markdown(raw, "Test Order", Some("https://example.org/order.pdf"));
        assert!(md.contains("title = \"Test Order\""));
        assert!(md.contains("## ORDER"));
        assert!(md.contains("1. First line continues here."));
        assert!(md.contains("2. Second para."));
        assert!(!md.contains("mhc.tn.gov.in"));
    }

    #[test]
    fn test_court_override_and_batch_fetch_from_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        fs::create_dir_all(&cache).unwrap();
        let html = r#"<html><body><div class="judgments">
          <h3 class="docsource_main">Bombay High Court</h3>
          <h2 class="doc_title">Sadagopa Chariar vs A. Rama Rao on 21 March, 1907</h2>
          <h3 class="doc_citations">Equivalent citations: (1907)9BOMLR663</h3>
          <pre>JUDGMENT</pre>
          <p>1. Privy Council appeal holding.</p>
        </div></body></html>"#.repeat(3);
        fs::write(cache.join("107574.html"), html).unwrap();

        let out_md = tmp.path().join("out/1907-03-21_sadagopa.md");
        let jobs_path = tmp.path().join("jobs.json");
        let jobs = serde_json::json!([
            {
                "doc_id": "107574",
                "out_path": out_md,
                "title": "1907-03-21 Sadagopa Chariar v. A. Rama Rao",
                "court_override": "Privy Council",
                "notes": "**Status note:** Affirmed."
            }
        ]);
        fs::write(&jobs_path, serde_json::to_string(&jobs).unwrap()).unwrap();

        let summary = batch_fetch_indian_kanoon(&jobs_path, Some(&cache), 0).unwrap();
        assert_eq!(summary.len(), 1);
        assert_eq!(summary[0].court, "Privy Council");
        let written = fs::read_to_string(&out_md).unwrap();
        assert!(written.contains("title = \"1907-03-21 Sadagopa Chariar v. A. Rama Rao\""));
        assert!(written.contains("**Court:** Privy Council"));
        assert!(written.contains("> **Status note:** Affirmed."));
        assert!(written.contains("1. Privy Council appeal holding."));
    }

    #[test]
    fn test_extract_urls_and_sha256_manifest() {
        let txt = "Check https://example.org/a, (https://example.org/b) and https://example.org/a.";
        let urls = extract_urls_from_text(txt);
        assert_eq!(
            urls,
            vec![
                "https://example.org/a".to_string(),
                "https://example.org/b".to_string()
            ]
        );

        let rows = vec![WaybackSaveRow {
            status: "200".to_string(),
            url: "https://example.org/a".to_string(),
            archive_url: "https://web.archive.org/web/20261221/https://example.org/a".to_string(),
        }];
        assert_eq!(
            format_wayback_tsv(&rows),
            "200\thttps://example.org/a\thttps://web.archive.org/web/20261221/https://example.org/a\n"
        );

        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("sub")).unwrap();
        fs::write(tmp.path().join("a.txt"), b"hello").unwrap();
        fs::write(tmp.path().join("sub/b.txt"), b"world").unwrap();
        let lines = write_sha256_manifest(tmp.path(), None).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("  a.txt"));
        assert!(lines[1].ends_with("  sub/b.txt"));
        let lines2 = write_sha256_manifest(tmp.path(), None).unwrap();
        assert_eq!(lines, lines2);
    }
}
