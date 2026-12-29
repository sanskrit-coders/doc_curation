//! Scraper, HTML-to-Markdown converter, Kannada->Devanagari transliterator,
//! and commentary/translation interleaver for `nyasabhakti.com` (Ramanuja AI Static Web Reader).

use crate::{DocError, Result};
use md_curation::content_processor::details::common as md_details;
use md_curation::content_processor::include::transformer as md_include_tx;
use md_curation::content_processor::section_helper::replace_standalone_dash_lines_with_underscores;
use regex::Regex;
use reqwest::blocking::Client;
use scraper::{ElementRef, Html, Selector};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const BASE_URL: &str = "https://nyasabhakti.com/book-reader";
pub const DEFAULT_CACHE_DIR: &str = "/tmp/opencode/nyasabhakti_cache";

pub const NSA_GITABHASHYA_SUMMARY: &str = "अनन्तरङ्गाचार्यः (क) (यान्त्रिक-पाठः)";
pub const KRISHNA_TIRUPPAVAI_SUMMARY: &str = "के. एस्. कृष्णताताचार्यः (क) (यान्त्रिक-पाठः)";
pub const KRISHNA_TIRUPPAVAI_AVATARIKA_SUMMARY: &str =
    "के. एस्. कृष्णताताचार्यः (क) (यान्त्रिक-पाठः) - अवतारिका";

#[derive(Debug, Deserialize)]
pub struct Catalogue {
    pub books: Vec<CatalogueBook>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct CatalogueBook {
    pub book_id: String,
    pub book_root_id: String,
    pub display_name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub edition: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub page_count: usize,
    #[serde(default)]
    pub primary_working_copy_id: String,
}

#[derive(Debug, Deserialize)]
pub struct BookJson {
    pub book_id: String,
    pub book_root_id: String,
    pub display_name: String,
    #[serde(default)]
    pub working_copy_id: String,
    #[serde(default)]
    pub page_ids: Vec<String>,
    #[serde(default)]
    pub navigation: Vec<NavNode>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct NavNode {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub node_type: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub page_id: Option<String>,
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub children: Vec<NavNode>,
}

#[derive(Debug, Deserialize)]
pub struct SlokaInventory {
    pub entries: Vec<SlokaEntry>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct SlokaEntry {
    pub adhyaya: usize,
    pub number: usize,
    pub sloka_id: String,
    pub page_id: String,
    #[serde(default)]
    pub text: String,
}

fn kn_avagraha_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"([\u{0C85}-\u{0CF2}])s([\u{0C85}-\u{0CB9}])").unwrap()
    })
}

fn heading_line_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(#{1,6})\s+(.+?)\s*$").unwrap())
}

/// Transliterate Kannada text to Devanagari while preserving Latin/Markdown/numbers,
/// fixing Kannada-OCR ASCII `'s'` avagraha artifacts (`ಓs` -> `ओऽ`) first.
pub fn kannada_to_devanagari(s: &str) -> String {
    let mut fixed = kn_avagraha_re().replace_all(s, "$1\u{0CBD}$2").to_string();
    fixed = kn_avagraha_re()
        .replace_all(&fixed, "$1\u{0CBD}$2")
        .to_string();
    sanscript::transliterate_named(&fixed, "kannada", "devanagari").unwrap_or(fixed)
}

/// Convert `# ...` Markdown headings inside a `<details>` body into bold lines (`**...**`).
fn bold_headings_for_details(md: &str) -> String {
    let mut out = Vec::new();
    for line in md.lines() {
        if let Some(caps) = heading_line_re().captures(line) {
            let title = caps.get(2).map(|m| m.as_str()).unwrap_or("").trim();
            if !title.is_empty() {
                out.push(format!("**{title}**"));
            }
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n").trim().to_string()
}

fn http_client() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(30))
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| DocError::msg(format!("http client build failed: {e}")))
}

fn fetch_with_retry(client: &Client, url: &str) -> Result<String> {
    let mut last_err = String::new();
    for attempt in 1..=5 {
        match client.get(url).send() {
            Ok(resp) if resp.status().is_success() => {
                return resp
                    .text()
                    .map_err(|e| DocError::msg(format!("read body failed for {url}: {e}")));
            }
            Ok(resp) => {
                let code = resp.status().as_u16();
                last_err = format!("HTTP {} for {}", resp.status(), url);
                if code == 403 || code == 429 || code == 503 {
                    std::thread::sleep(Duration::from_secs(5 * attempt as u64));
                    continue;
                }
            }
            Err(e) => {
                last_err = format!("request error for {}: {}", url, e);
            }
        }
        std::thread::sleep(Duration::from_millis(500 * attempt as u64));
    }
    Err(DocError::msg(last_err))
}

fn fetch_cached(client: &Client, url: &str, cache_path: &Path) -> Result<String> {
    if cache_path.exists() {
        return Ok(fs::read_to_string(cache_path)?);
    }
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = fetch_with_retry(client, url)?;
    fs::write(cache_path, &body)?;
    Ok(body)
}

pub fn ensure_book_cached(
    cache_dir: &Path,
    book_root_id: &str,
    workers: usize,
) -> Result<BookJson> {
    let client = http_client()?;
    let bdir = cache_dir.join(book_root_id);
    fs::create_dir_all(&bdir)?;
    let book_url = format!("{BASE_URL}/books/{book_root_id}/book.json");
    let book_text = fetch_cached(&client, &book_url, &bdir.join("book.json"))?;
    let book: BookJson = serde_json::from_str(&book_text)?;

    let missing: Vec<String> = book
        .page_ids
        .iter()
        .filter(|pid| !bdir.join(format!("{pid}.html")).exists())
        .cloned()
        .collect();

    if !missing.is_empty() {
        let workers = workers.max(1).min(missing.len());
        let queue = Arc::new(Mutex::new(missing.into_iter()));
        let err_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let client_ref = &client;
        let bdir_ref = &bdir;
        std::thread::scope(|s| {
            for _ in 0..workers {
                let q = Arc::clone(&queue);
                let es = Arc::clone(&err_slot);
                s.spawn(move || loop {
                    if es.lock().unwrap().is_some() {
                        break;
                    }
                    let pid = { q.lock().unwrap().next() };
                    let Some(pid) = pid else {
                        break;
                    };
                    let url = format!("{BASE_URL}/books/{book_root_id}/pages/{pid}.html");
                    let dest = bdir_ref.join(format!("{pid}.html"));
                    if let Err(e) = fetch_cached(client_ref, &url, &dest) {
                        let mut slot = es.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(format!("{pid}: {e}"));
                        }
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                });
            }
        });
        let err = err_slot.lock().unwrap().take();
        if let Some(e) = err {
            return Err(DocError::msg(format!(
                "Failed fetching pages for {book_root_id}: {e}"
            )));
        }
    }
    Ok(book)
}

pub fn ensure_sloka_inventory(
    cache_dir: &Path,
    book_root_id: &str,
) -> Result<SlokaInventory> {
    let client = http_client()?;
    let bdir = cache_dir.join(book_root_id);
    fs::create_dir_all(&bdir)?;
    let url = format!("{BASE_URL}/books/{book_root_id}/sloka-inventory.json");
    let text = fetch_cached(&client, &url, &bdir.join("sloka-inventory.json"))?;
    Ok(serde_json::from_str(&text)?)
}

fn has_class(el: ElementRef<'_>, cls: &str) -> bool {
    el.value().classes().any(|c| c == cls)
}

/// Extract lines separated by `<br>` inside an element, cleaning soft hyphens and NBSP.
fn extract_br_lines(el: ElementRef<'_>) -> Vec<String> {
    let inner = el.inner_html();
    let br_re = Regex::new(r"(?i)<br\s*/?>|</?(?:p|div)\b[^>]*>").unwrap();
    let with_nl = br_re.replace_all(&inner, "\n");
    let frag = Html::parse_fragment(&with_nl);
    let text: String = frag.root_element().text().collect::<Vec<_>>().join("");
    text.split('\n')
        .map(|l| {
            l.replace('\u{00ad}', "")
                .replace('\u{00a0}', " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|l| !l.is_empty())
        .collect()
}

fn join_ocr_wrapped_lines(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            out.push_str(line);
            continue;
        }
        let prev = lines[i - 1].trim_end();
        let cur = line.trim_start();
        let keep_break = prev.ends_with("||")
            || prev.ends_with('॥')
            || prev.ends_with('।')
            || prev.ends_with('|')
            || (cur.starts_with('(')
                && cur
                    .chars()
                    .nth(1)
                    .map(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                    .unwrap_or(false))
            || cur.starts_with("- ")
            || cur.starts_with("•");
        if keep_break {
            out.push_str("  \n");
            out.push_str(cur);
        } else if prev.ends_with('-') && !prev.ends_with(" -") && !prev.ends_with("—") {
            out.pop();
            out.push_str(cur);
        } else {
            out.push(' ');
            out.push_str(cur);
        }
    }
    out.trim().to_string()
}

fn format_blockquote(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    lines
        .iter()
        .enumerate()
        .map(|(i, ln)| {
            if i + 1 < lines.len() {
                format!("> {ln}  ")
            } else {
                format!("> {ln}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_table(el: ElementRef<'_>) -> Option<String> {
    let tr_sel = Selector::parse("tr").unwrap();
    let cell_sel = Selector::parse("th, td").unwrap();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for tr in el.select(&tr_sel) {
        let row: Vec<String> = tr
            .select(&cell_sel)
            .map(|c| {
                extract_br_lines(c)
                    .join(" ")
                    .replace('|', "\\|")
                    .trim()
                    .to_string()
            })
            .collect();
        if !row.is_empty() && row.iter().any(|c| !c.is_empty()) {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return None;
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let mut out = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        let mut padded = row.clone();
        while padded.len() < cols {
            padded.push(String::new());
        }
        out.push(format!("| {} |", padded.join(" | ")));
        if idx == 0 {
            let sep = vec!["---"; cols].join(" | ");
            out.push(format!("| {sep} |"));
        }
    }
    Some(out.join("\n"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockRole {
    PageNumber,
    AdhyayaHead,
    AdhikaranaHead,
    SutraHead,
    PadyaHead,
    Sloka,
    Bhashya,
    Anuvada,
    Vivarane,
    SubHeading,
    Other,
}

#[derive(Debug, Clone)]
pub struct RenderedBlock {
    pub anchor: Option<String>,
    pub text: String,
    pub raw_lines: Vec<String>,
    pub role: BlockRole,
    pub is_adhyaya_head: bool,
    pub is_padya_head: bool,
    pub is_vivarane_head: bool,
}

fn make_block(
    anchor: Option<String>,
    text: String,
    raw_lines: Vec<String>,
    role: BlockRole,
) -> RenderedBlock {
    let is_adhyaya_head = role == BlockRole::AdhyayaHead;
    let is_padya_head = role == BlockRole::PadyaHead;
    let is_vivarane_head =
        role == BlockRole::SubHeading && raw_lines.join(" ").trim() == "ವಿವರಣೆಗಳು";
    RenderedBlock {
        anchor,
        text,
        raw_lines,
        role,
        is_adhyaya_head,
        is_padya_head,
        is_vivarane_head,
    }
}

fn render_block_element(el: ElementRef<'_>, out: &mut Vec<RenderedBlock>) {
    let tag = el.value().name();
    let anchor = el.value().id().map(|s| s.to_string());

    // Skip running headers, base64 figures, empty captions (NOTE: do NOT skip `footer` /
    // `book-footer` — nyasabhakti uses those for bottom-of-page sloka numbers, bhashya lines,
    // and chapter colophons!)
    if tag.eq_ignore_ascii_case("header")
        || has_class(el, "book-header")
        || has_class(el, "image-caption")
        || tag.eq_ignore_ascii_case("figure")
    {
        return;
    }

    if has_class(el, "page-number") || has_class(el, "gitabhashya-page-number") {
        let num = extract_br_lines(el).join(" ").trim().to_string();
        if !num.is_empty() {
            out.push(make_block(
                anchor,
                format!("[[P{num}]]"),
                vec![num],
                BlockRole::PageNumber,
            ));
        }
        return;
    }

    if has_class(el, "table") || tag.eq_ignore_ascii_case("table") {
        if let Some(tbl) = format_table(el) {
            out.push(make_block(anchor, tbl, Vec::new(), BlockRole::Other));
        }
        return;
    }

    if has_class(el, "multi-column-row") {
        let col_sel = Selector::parse(":scope > .column-block").unwrap();
        let cols: Vec<ElementRef<'_>> = el.select(&col_sel).collect();
        if cols.iter().any(|c| {
            c.children()
                .filter_map(ElementRef::wrap)
                .any(|ch| has_class(ch, "book-header") || ch.value().name() == "header")
        }) {
            for c in cols {
                for ch in c.children().filter_map(ElementRef::wrap) {
                    render_block_element(ch, out);
                }
            }
            return;
        }
        let sloka_cols: Vec<Vec<String>> = cols
            .iter()
            .filter_map(|c| {
                let txt = extract_br_lines(*c);
                if txt.is_empty() {
                    None
                } else {
                    Some(txt)
                }
            })
            .collect();
        let has_sloka = cols.iter().any(|c| {
            c.children()
                .filter_map(ElementRef::wrap)
                .any(|ch| has_class(ch, "book-sloka"))
        });
        if has_sloka && !sloka_cols.is_empty() {
            let mut merged = sloka_cols[0].clone();
            if sloka_cols.len() >= 2 {
                let tail = sloka_cols[1..]
                    .iter()
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ");
                if let Some(last) = merged.last_mut() {
                    last.push(' ');
                    last.push_str(&tail);
                } else {
                    merged.push(tail);
                }
            }
            let bq = format_blockquote(&merged);
            out.push(make_block(anchor, bq, merged, BlockRole::Sloka));
            return;
        }
        for c in cols {
            for ch in c.children().filter_map(ElementRef::wrap) {
                render_block_element(ch, out);
            }
        }
        return;
    }

    if has_class(el, "page-body-container")
        || has_class(el, "centered-block")
        || (tag.eq_ignore_ascii_case("div") && el.value().classes().next().is_none())
    {
        for ch in el.children().filter_map(ElementRef::wrap) {
            render_block_element(ch, out);
        }
        return;
    }

    let lines = extract_br_lines(el);
    if lines.is_empty() {
        return;
    }

    if has_class(el, "book-adhyaya") {
        let txt = format!("## {}", lines.join(" — "));
        out.push(make_block(anchor, txt, lines, BlockRole::AdhyayaHead));
        return;
    }
    if has_class(el, "book-adhikarana") {
        let txt = format!("### {}", lines.join(" "));
        out.push(make_block(anchor, txt, lines, BlockRole::AdhikaranaHead));
        return;
    }
    if has_class(el, "book-sutra") {
        let txt = format!("#### {}", lines.join(" "));
        out.push(make_block(anchor, txt, lines, BlockRole::SutraHead));
        return;
    }
    if has_class(el, "tp-padya") && has_class(el, "tp-section-heading") {
        let heading = &lines[0];
        let mut md = format!("### {heading}");
        if lines.len() > 1 {
            md.push_str("\n\n");
            md.push_str(&format_blockquote(&lines[1..]));
        }
        out.push(make_block(anchor, md, lines, BlockRole::PadyaHead));
        return;
    }
    if has_class(el, "book-sloka") || has_class(el, "tp-padya") {
        let bq = format_blockquote(&lines);
        out.push(make_block(anchor, bq, lines, BlockRole::Sloka));
        return;
    }
    if has_class(el, "section-title") || tag.eq_ignore_ascii_case("h2") {
        let joined = lines.join(" ");
        let role = if has_class(el, "book-bhashya") {
            BlockRole::Bhashya
        } else if has_class(el, "book-anuvada") {
            BlockRole::Anuvada
        } else if has_class(el, "book-vivarane") {
            BlockRole::Vivarane
        } else {
            BlockRole::SubHeading
        };
        out.push(make_block(anchor, format!("#### {joined}"), lines, role));
        return;
    }
    if has_class(el, "book-bhashya") {
        let joined = join_ocr_wrapped_lines(&lines);
        if !joined.is_empty() {
            out.push(make_block(anchor, joined, lines, BlockRole::Bhashya));
        }
        return;
    }
    if has_class(el, "book-anuvada") {
        let joined = join_ocr_wrapped_lines(&lines);
        if !joined.is_empty() {
            out.push(make_block(anchor, joined, lines, BlockRole::Anuvada));
        }
        return;
    }
    if has_class(el, "book-vivarane") {
        let joined = join_ocr_wrapped_lines(&lines);
        if !joined.is_empty() {
            out.push(make_block(anchor, joined, lines, BlockRole::Vivarane));
        }
        return;
    }
    if has_class(el, "book-sub") {
        let joined = lines.join("  \n");
        let txt = format!("**{}**", joined.replace("  \n", "**  \n**"));
        out.push(make_block(anchor, txt, lines, BlockRole::SubHeading));
        return;
    }

    let joined = join_ocr_wrapped_lines(&lines);
    if !joined.is_empty() {
        out.push(make_block(anchor, joined, lines, BlockRole::Other));
    }
}

pub fn parse_page_blocks(html: &str) -> Vec<RenderedBlock> {
    let doc = Html::parse_fragment(html);
    let container_sel = Selector::parse(".page-body-container").unwrap();
    let mut blocks = Vec::new();
    if let Some(cont) = doc.select(&container_sel).next() {
        render_block_element(cont, &mut blocks);
    } else {
        for ch in doc.root_element().children().filter_map(ElementRef::wrap) {
            render_block_element(ch, &mut blocks);
        }
    }
    blocks
}

fn blocks_to_markdown(blocks: &[RenderedBlock]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for b in blocks {
        let t = b.text.trim();
        if !t.is_empty() {
            parts.push(t.to_string());
        }
    }
    let mut out = parts.join("\n\n");
    if !out.is_empty() {
        out.push('\n');
    }
    let deva = kannada_to_devanagari(&out);
    replace_standalone_dash_lines_with_underscores(&deva)
}

fn write_hugo_md(
    dest: &Path,
    title: &str,
    author: &str,
    source_url: &str,
    extra_todo: &str,
    body_deva: &str,
) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let title_deva = kannada_to_devanagari(title);
    let author_deva = kannada_to_devanagari(author);
    let mut s = String::new();
    s.push_str("+++\n");
    s.push_str(&format!("title = \"{}\"\n", title_deva.replace('"', "\\\"")));
    if !author_deva.is_empty() {
        s.push_str(&format!("author = \"{}\"\n", author_deva.replace('"', "\\\"")));
    }
    s.push_str("unicode_script = \"devanagari\"\n");
    s.push_str("text_extraction_tools = [\"nyasabhakti.com 20261229\"]\n");
    s.push_str("+++\n\n");
    s.push_str(&format!("> **Source**: [{source_url}]({source_url})\n\n"));
    s.push_str("<details><summary>TODO: Pending</summary>\n\n");
    s.push_str("Paid-LLM / human proofreading pending (OCR HTML ingested from nyasabhakti.com, Devanāgarī-transliterated).\n\n");
    if !extra_todo.is_empty() {
        s.push_str(extra_todo);
        s.push_str("\n\n");
    }
    s.push_str("Remove this block only when the pending pass is completed.\n</details>\n\n");
    s.push_str(body_deva);
    fs::write(dest, s)?;
    Ok(())
}

fn page_idx_map(page_ids: &[String]) -> HashMap<String, usize> {
    page_ids
        .iter()
        .enumerate()
        .map(|(i, p)| (p.clone(), i))
        .collect()
}

fn load_page_blocks(cache_dir: &Path, book_root_id: &str, pid: &str) -> Result<Vec<RenderedBlock>> {
    let html = fs::read_to_string(cache_dir.join(book_root_id).join(format!("{pid}.html")))?;
    Ok(parse_page_blocks(&html))
}

pub fn ingest_gitabhashya_nsa_kannada(
    cache_dir: &Path,
    vishvasa_dir: &Path,
    workers: usize,
) -> Result<()> {
    let book_id = "gitabhashya-nsa-kannada";
    let book = ensure_book_cached(cache_dir, book_id, workers)?;
    let idx_map = page_idx_map(&book.page_ids);

    let mut adhyayas: Vec<(usize, String, usize)> = Vec::new();
    for bnode in &book.navigation {
        for ch in &bnode.children {
            if ch.node_type == "adhyaya" {
                if let Some(pid) = &ch.page_id {
                    if let Some(&pidx) = idx_map.get(pid) {
                        let num = adhyayas.len() + 1;
                        adhyayas.push((num, ch.label.clone(), pidx));
                    }
                }
            }
        }
    }
    if adhyayas.len() != 18 {
        return Err(DocError::msg(format!(
            "Expected 18 adhyayas in {book_id}, found {}",
            adhyayas.len()
        )));
    }

    let dest_dir = vishvasa_dir
        .join("mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/TIkA/kn_rAmAnujaH_ananta-rangaH");
    fs::create_dir_all(&dest_dir)?;

    let author = "रामानुजाचार्यः (अनु. डा. एन्. एस्. अनन्तरङ्गाचार्यः)";
    let root_url = format!(
        "https://nyasabhakti.com/book-reader/?book={}&wc={}&page=page-0001",
        book.book_root_id, book.working_copy_id
    );
    write_hugo_md(
        &dest_dir.join("_index.md"),
        "+श्रीमद्भगवद्गीता — श्रीरामानुज-भाष्यम् (डा. एन्. एस्. अनन्तरङ्गाचार्यः, कन्नड)",
        author,
        &root_url,
        "- Source: Nyasabhakti.com 3-volume Kannada OCR HTML (907 pages, 700 ślokas), transliterated to Devanāgarī.",
        &kannada_to_devanagari("ಶ್ರೀ ಭಗವದ್ರಾಮಾನುಜ ಪ್ರಣೀತವಾದ ಶ್ರೀಮದ್ಭಗವದ್ಗೀತಾ ಭಾಷ್ಯ — ಕನ್ನಡ ಅನುವಾದ ಮತ್ತು ವಿವರಣೆ (ವೇದಾಂತ ವಿದ್ವಾನ್ ಡಾ॥ ಎನ್. ಎಸ್. ಅನಂತರಂಗಾಚಾರ್ಯ).\n"),
    )?;

    for i in 0..adhyayas.len() {
        let (num, ref label, start_pidx) = adhyayas[i];
        let end_pidx = if i + 1 < adhyayas.len() {
            adhyayas[i + 1].2
        } else {
            book.page_ids.len()
        };
        let mut all_blocks = Vec::new();
        for pidx in start_pidx..end_pidx {
            let pid = &book.page_ids[pidx];
            all_blocks.extend(load_page_blocks(cache_dir, book_id, pid)?);
        }
        let body = blocks_to_markdown(&all_blocks);
        let page_url = format!(
            "https://nyasabhakti.com/book-reader/?book={}&wc={}&page={}",
            book.book_root_id, book.working_copy_id, book.page_ids[start_pidx]
        );
        let fname = format!("{num:02}_adhyAya_{num:02}.md");
        let title = format!("{num:02} {label}");
        write_hugo_md(&dest_dir.join(fname), &title, author, &page_url, "", &body)?;
    }
    Ok(())
}

pub fn ingest_sribhashya_nsa_kannada(
    cache_dir: &Path,
    vishvasa_dir: &Path,
    workers: usize,
) -> Result<()> {
    let book_id = "sribhashya-nsa-kannada-editor";
    let book = ensure_book_cached(cache_dir, book_id, workers)?;
    let idx_map = page_idx_map(&book.page_ids);

    struct Seg {
        fname: String,
        title: String,
        start: usize,
        end: usize,
    }
    let mut raw_starts: Vec<(String, String, usize)> = Vec::new();
    for (vol_idx, bnode) in book.navigation.iter().enumerate() {
        let vol = vol_idx + 1;
        let vol_start = bnode
            .page_id
            .as_ref()
            .and_then(|p| idx_map.get(p).copied())
            .unwrap_or(0);
        raw_starts.push((
            format!("00_bhUmikA_{vol}.md"),
            format!("00 भूमिकॆ — सम्पुट {vol}"),
            vol_start,
        ));
        let mut backmatter_start: Option<usize> = None;
        for ch in &bnode.children {
            if ch.node_type == "adhyaya" {
                let adhyaya_num = if ch.label.contains("ಪ್ರಥಮ") {
                    1
                } else if ch.label.contains("ದ್ವಿತೀಯ") {
                    2
                } else if ch.label.contains("ತೃತೀಯ") {
                    3
                } else if ch.label.contains("ಚತುರ್ಥ") {
                    4
                } else {
                    0
                };
                for pnode in &ch.children {
                    if pnode.node_type == "pada" {
                        let pada_num = if pnode.label.contains("ಪ್ರಥಮ") {
                            1
                        } else if pnode.label.contains("ದ್ವಿತೀಯ") {
                            2
                        } else if pnode.label.contains("ತೃತೀಯ") {
                            3
                        } else if pnode.label.contains("ಚತುರ್ಥ") {
                            4
                        } else {
                            0
                        };
                        if let Some(pid) = &pnode.page_id {
                            if let Some(&pidx) = idx_map.get(pid) {
                                raw_starts.push((
                                    format!("{adhyaya_num}_{pada_num}.md"),
                                    format!("{adhyaya_num}.{pada_num} {} — {}", ch.label, pnode.label),
                                    pidx,
                                ));
                            }
                        }
                    }
                }
            } else if ch.node_type == "backmatter" {
                if let Some(pid) = &ch.page_id {
                    if let Some(&pidx) = idx_map.get(pid) {
                        backmatter_start = Some(backmatter_start.map_or(pidx, |m| m.min(pidx)));
                    }
                }
            }
        }
        if let Some(bs) = backmatter_start {
            raw_starts.push((
                format!("99_parishiShTam_{vol}.md"),
                format!("99 परिशिष्ट — सम्पुट {vol} (विवरणॆगळु, सारांश, सूचि)"),
                bs,
            ));
        }
    }

    raw_starts.sort_by_key(|x| x.2);
    let mut segs: Vec<Seg> = Vec::new();
    for i in 0..raw_starts.len() {
        let end = if i + 1 < raw_starts.len() {
            raw_starts[i + 1].2
        } else {
            book.page_ids.len()
        };
        if raw_starts[i].2 < end {
            segs.push(Seg {
                fname: raw_starts[i].0.clone(),
                title: raw_starts[i].1.clone(),
                start: raw_starts[i].2,
                end,
            });
        }
    }

    let dest_dir = vishvasa_dir
        .join("rAmAnujIyam/content/tattvam/rAmAnujaH/brahma-sUtrANi/shrI-bhAShyam/kn_ananta-rangaH");
    fs::create_dir_all(&dest_dir)?;

    let author = "रामानुजाचार्यः (अनु. डा. एन्. एस्. अनन्तरङ्गाचार्यः)";
    let root_url = format!(
        "https://nyasabhakti.com/book-reader/?book={}&wc={}&page=page-0001",
        book.book_root_id, book.working_copy_id
    );
    write_hugo_md(
        &dest_dir.join("_index.md"),
        "+श्रीभाष्यम् (डा. एन्. एस्. अनन्तरङ्गाचार्यः, कन्नड)",
        author,
        &root_url,
        "- Source: Nyasabhakti.com 3-volume Kannada OCR HTML (2161 pages, 545 sūtras), transliterated to Devanāgarī.",
        &kannada_to_devanagari("ಶ್ರೀ ಭಗವದ್ರಾಮಾನುಜಾಚಾರ್ಯರು ಅನುಗ್ರಹಿಸಿದ ಶ್ರೀಭಾಷ್ಯ — ಕನ್ನಡ ಅನುವಾದ ಮತ್ತು ವಿವರಣೆ (ಸಂಪುಟ ೧–೩, ವೇದಾಂತ ವಿದ್ವಾನ್ ಡಾ॥ ಎನ್. ಎಸ್. ಅನಂತರಂಗಾಚಾರ್ಯ).\n"),
    )?;

    for seg in segs {
        let mut all_blocks = Vec::new();
        for pidx in seg.start..seg.end {
            let pid = &book.page_ids[pidx];
            all_blocks.extend(load_page_blocks(cache_dir, book_id, pid)?);
        }
        let body = blocks_to_markdown(&all_blocks);
        let page_url = format!(
            "https://nyasabhakti.com/book-reader/?book={}&wc={}&page={}",
            book.book_root_id, book.working_copy_id, book.page_ids[seg.start]
        );
        write_hugo_md(&dest_dir.join(&seg.fname), &seg.title, author, &page_url, "", &body)?;
    }
    Ok(())
}

struct TiruppavaiSections {
    book: BookJson,
    sections: Vec<(String, String, String, Vec<RenderedBlock>)>,
}

fn collect_tiruppavai_sections(
    cache_dir: &Path,
    workers: usize,
) -> Result<TiruppavaiSections> {
    let book_id = "tiruppavai-kannada-single-page";
    let book = ensure_book_cached(cache_dir, book_id, workers)?;
    let labels: Vec<String> = book
        .navigation
        .iter()
        .filter(|n| n.node_type == "verse")
        .map(|n| n.label.clone())
        .collect();

    let mut current_blocks: Vec<RenderedBlock> = Vec::new();
    let mut sections: Vec<(String, String, String, Vec<RenderedBlock>)> = Vec::new();
    let mut cur_fname = "00_bhUmikA.md".to_string();
    let mut cur_title = "00 भूमिकॆ".to_string();
    let mut cur_start_page = book.page_ids.first().cloned().unwrap_or_default();
    let mut padya_counter = 0usize;
    let mut in_apparatus = false;

    for pid in &book.page_ids {
        let blocks = load_page_blocks(cache_dir, book_id, pid)?;
        for b in blocks {
            let starts_padya = b
                .anchor
                .as_deref()
                .map(|a| a.starts_with("tp-v") && a.ends_with("-padya"))
                .unwrap_or(false)
                || b.is_padya_head;
            let starts_nigamana = !in_apparatus
                && padya_counter >= 30
                && pid.as_str() >= "page-0543"
                && b.text.trim_start_matches('#').trim().starts_with("ನಿಗಮನ");

            if starts_padya {
                sections.push((
                    cur_fname.clone(),
                    cur_title.clone(),
                    cur_start_page.clone(),
                    std::mem::take(&mut current_blocks),
                ));
                padya_counter += 1;
                let lbl = labels
                    .get(padya_counter - 1)
                    .cloned()
                    .unwrap_or_else(|| format!("पद्य {padya_counter}"));
                cur_fname = format!("{padya_counter:02}.md");
                cur_title = format!("{padya_counter:02} {lbl}");
                cur_start_page = pid.clone();
            } else if starts_nigamana {
                sections.push((
                    cur_fname.clone(),
                    cur_title.clone(),
                    cur_start_page.clone(),
                    std::mem::take(&mut current_blocks),
                ));
                in_apparatus = true;
                cur_fname = "31_parishiShTam.md".to_string();
                cur_title = "31 निगमन — शुद्धाशुद्ध पट्टि".to_string();
                cur_start_page = pid.clone();
            }
            current_blocks.push(b);
        }
    }
    if !current_blocks.is_empty() {
        sections.push((cur_fname, cur_title, cur_start_page, current_blocks));
    }
    Ok(TiruppavaiSections { book, sections })
}

pub fn ingest_tiruppavai_kannada(
    cache_dir: &Path,
    vishvasa_dir: &Path,
    workers: usize,
) -> Result<()> {
    let parsed = collect_tiruppavai_sections(cache_dir, workers)?;
    let book = &parsed.book;
    let dest_dir = vishvasa_dir.join(
        "rAmAnujIyam/content/kAvyam/drAviDam/4k-divya-prabandha/sarva-prastutiH/02_tirup-pAvai_ANDAL_474-503/TIkA/kn_kRShNatAtAchArya_rasAsvAdinI",
    );
    fs::create_dir_all(&dest_dir)?;

    let author = "कोटि कन्यादानं एस्. कृष्णताताचार्य";
    let root_url = format!(
        "https://nyasabhakti.com/book-reader/?book={}&wc={}&page=page-0001",
        book.book_root_id, book.working_copy_id
    );
    write_hugo_md(
        &dest_dir.join("_index.md"),
        "+तिरुप्पावै रसास्वादिनी (कॆ. एस्. कृष्णताताचार्य)",
        author,
        &root_url,
        "- Source: Nyasabhakti.com single-page OCR HTML (565 pages, 30 pāḍyas), transliterated to Devanāgarī.",
        &kannada_to_devanagari("ಗೋದಾದೇವಿ (ಆಂಡಾಳ್) ಅನುಗ್ರಹಿಸಿದ *ತಿರುಪ್ಪಾವೈ* ಪ್ರಬಂಧಕ್ಕೆ *ತಿರುಪ್ಪಾವೈ ರಸಾಸ್ವಾದಿನೀ* ಕನ್ನಡ ವ್ಯಾಖ್ಯಾನ (ವಿದ್ವನ್ಮಣಿ ಕೋಟಿ ಕನ್ಯಾದಾನಂ ಎಸ್. ಕೃಷ್ಣತಾತಾಚಾರ್ಯ, ಬೆಂಗಳೂರು).\n"),
    )?;

    for (fname, title, start_pid, blocks) in &parsed.sections {
        let body = blocks_to_markdown(blocks);
        let page_url = format!(
            "https://nyasabhakti.com/book-reader/?book={}&wc={}&page={}",
            book.book_root_id, book.working_copy_id, start_pid
        );
        write_hugo_md(&dest_dir.join(fname), title, author, &page_url, "", &body)?;
    }
    Ok(())
}

pub fn ingest_all_missing(
    cache_dir: &Path,
    vishvasa_dir: &Path,
    workers: usize,
) -> Result<()> {
    ingest_gitabhashya_nsa_kannada(cache_dir, vishvasa_dir, workers)?;
    ingest_sribhashya_nsa_kannada(cache_dir, vishvasa_dir, workers)?;
    ingest_tiruppavai_kannada(cache_dir, vishvasa_dir, workers)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Interleaving helpers (shared balanced-<details> char-index utilities)
// ---------------------------------------------------------------------------

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn slice_chars(s: &str, c_start: usize, c_end: usize) -> &str {
    let b0 = char_to_byte(s, c_start);
    let b1 = char_to_byte(s, c_end);
    &s[b0..b1]
}

fn detail_block_md(summary: &str, body: &str) -> String {
    let b = bold_headings_for_details(body);
    format!("<details><summary>{summary}</summary>\n\n{b}\n</details>")
}

/// Replace an existing child `<details><summary>{summary}</summary>...</details>` inside `container`
/// or insert `new_block` right after `after_summary_prefix` (or before closing `</details>` / at end).
fn upsert_child_detail(
    container: &str,
    summary: &str,
    new_block: &str,
    after_summary_prefix: Option<&str>,
    is_details_container: bool,
) -> Result<String> {
    let blocks = md_details::parse_details(container, None, false, false, false, false)
        .map_err(|e| DocError::msg(format!("parse_details failed: {e}")))?;

    if let Some(existing) = blocks.iter().find(|b| b.title.trim() == summary) {
        let b0 = char_to_byte(container, existing.start);
        let b1 = char_to_byte(container, existing.end);
        return Ok(format!(
            "{}{}{}",
            &container[..b0],
            new_block,
            &container[b1..]
        ));
    }

    if let Some(pref) = after_summary_prefix {
        if let Some(anchor) = blocks.iter().find(|b| b.title.trim().starts_with(pref)) {
            let b1 = char_to_byte(container, anchor.end);
            let before = container[..b1].trim_end();
            let after = container[b1..].trim_start_matches('\n');
            return Ok(if after.is_empty() {
                format!("{before}\n\n{new_block}\n")
            } else {
                format!("{before}\n\n{new_block}\n\n{after}")
            });
        }
    }

    if is_details_container {
        if let Some(close_pos) = container.rfind("</details>") {
            let before = container[..close_pos].trim_end();
            let after = &container[close_pos..];
            return Ok(format!("{before}\n\n{new_block}\n{after}"));
        }
    }

    let before = container.trim_end();
    Ok(format!("{before}\n\n{new_block}\n"))
}

// ---------------------------------------------------------------------------
// Tiruppavai interleaving + `-+` faux heading cleanup
// ---------------------------------------------------------------------------

pub fn interleave_tiruppavai_into_sarva(
    cache_dir: &Path,
    vishvasa_dir: &Path,
    workers: usize,
) -> Result<()> {
    let parsed = collect_tiruppavai_sections(cache_dir, workers)?;
    let target_path = vishvasa_dir.join(
        "rAmAnujIyam/content/kAvyam/drAviDam/4k-divya-prabandha/sarva-prastutiH/02_tirup-pAvai_ANDAL_474-503/_index.md",
    );
    let orig = fs::read_to_string(&target_path)?;
    let mut text = replace_standalone_dash_lines_with_underscores(&orig);

    // Build map of 00_bhUmikA, 01..30, and 31_parishiShTam (append nigamana to 30)
    let mut sec_map: HashMap<String, String> = HashMap::new();
    for (fname, _, _, blocks) in &parsed.sections {
        sec_map.insert(fname.clone(), blocks_to_markdown(blocks));
    }

    let nigamana_body = sec_map.get("31_parishiShTam.md").map(|s| {
        // Keep up to errata table (`#### शुद्धाशुद्ध पट्टि` or similar)
        if let Some(idx) = s.find("शुद्धाशुद्ध") {
            let cut = s[..idx].rfind('\n').unwrap_or(idx);
            s[..cut].trim().to_string()
        } else {
            s.trim().to_string()
        }
    });

    // 1. Insert 00_bhUmikA.md into top avatārikā area (before `## व्रत-प्रतिज्ञा`)
    if let Some(intro_md) = sec_map.get("00_bhUmikA.md") {
        let avatarika_blk = detail_block_md(KRISHNA_TIRUPPAVAI_AVATARIKA_SUMMARY, intro_md);
        let top_blocks = md_details::parse_details(&text, None, false, false, false, false)
            .map_err(|e| DocError::msg(format!("parse_details top failed: {e}")))?;
        if let Some(existing) = top_blocks
            .iter()
            .find(|b| b.title.trim() == KRISHNA_TIRUPPAVAI_AVATARIKA_SUMMARY)
        {
            let b0 = char_to_byte(&text, existing.start);
            let b1 = char_to_byte(&text, existing.end);
            text = format!("{}{}{}", &text[..b0], avatarika_blk, &text[b1..]);
        } else if let Some(sec_pos) = text.find("\n## व्रत-प्रतिज्ञा") {
            let before = text[..sec_pos].trim_end();
            let after = &text[sec_pos..];
            text = format!("{before}\n\n{avatarika_blk}\n{after}");
        }
    }

    // 2. Insert 01..30 into each pāsuram's `<details><summary>सर्वाष् टीकाः</summary>`
    let deva_digits = ["०", "१", "२", "३", "४", "५", "६", "७", "८", "९"];
    let to_deva_2 = |n: usize| -> String {
        let s = format!("{n:02}");
        s.chars()
            .map(|c| {
                let d = c.to_digit(10).unwrap() as usize;
                deva_digits[d]
            })
            .collect()
    };

    for n in 1..=30usize {
        let fname = format!("{n:02}.md");
        let Some(mut body_md) = sec_map.get(&fname).cloned() else {
            return Err(DocError::msg(format!("Missing Tiruppavai section {fname}")));
        };
        if n == 30 {
            if let Some(ref nig) = nigamana_body {
                if !nig.is_empty() {
                    body_md = format!("{}\n\n{}", body_md.trim_end(), nig);
                }
            }
        }
        let new_blk = detail_block_md(KRISHNA_TIRUPPAVAI_SUMMARY, &body_md);
        let deva_n = to_deva_2(n);
        let vp_marker = format!("<details open><summary>विश्वास-प्रस्तुतिः - DP_");
        let head_marker = format!("\n### {deva_n}");
        let start_search = text
            .find(&head_marker)
            .ok_or_else(|| DocError::msg(format!("Could not find heading '### {deva_n}' in Tiruppavai _index.md")))?;
        let next_pasuram_start = if n < 30 {
            let next_deva = to_deva_2(n + 1);
            text[start_search + 4..]
                .find(&format!("\n### {next_deva}"))
                .map(|rel| start_search + 4 + rel)
                .unwrap_or(text.len())
        } else {
            text.len()
        };
        let slice = &text[start_search..next_pasuram_start];
        let _ = vp_marker;
        let top_blks = md_details::parse_details(slice, None, false, false, false, false)
            .map_err(|e| DocError::msg(format!("parse_details slice {n} failed: {e}")))?;
        let sarva = top_blks
            .iter()
            .find(|b| b.title.trim() == "सर्वाष् टीकाः")
            .ok_or_else(|| DocError::msg(format!("Missing सर्वाष् टीकाः in Tiruppavai pasuram {n}")))?;
        let sb0 = char_to_byte(slice, sarva.start);
        let sb1 = char_to_byte(slice, sarva.end);
        let updated_sarva = upsert_child_detail(
            &slice[sb0..sb1],
            KRISHNA_TIRUPPAVAI_SUMMARY,
            &new_blk,
            Some("गरणि-विस्तारः"),
            true,
        )?;
        let updated_slice = format!("{}{}{}", &slice[..sb0], updated_sarva, &slice[sb1..]);
        text = format!(
            "{}{}{}",
            &text[..start_search],
            updated_slice,
            &text[next_pasuram_start..]
        );
    }

    if !md_details::has_balanced_details(&text, false) {
        return Err(DocError::msg(
            "Unbalanced <details> tags after interleaving Tiruppavai!",
        ));
    }
    fs::write(&target_path, text)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Gītābhāṣya NSA Kannada -> rAmAnujaH/sarvASh_TIkAH interleaving
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct GbSlokaTrans {
    adhyaya: usize,
    sloka_nums: Vec<usize>,
    anuvada_deva: String,
}

#[derive(Debug, Clone)]
struct GbBhashyaUnit {
    adhyaya: usize,
    sloka_hint: usize,
    bhashya_deva: String,
    anuvada_deva: String,
    vivarane_deva: String,
}

#[derive(Debug, Clone)]
struct GbParsedCorpus {
    mangala_deva: String,
    avatarika_anuvada_deva: String,
    avatarika_vivaranas: Vec<(String, String)>, // (pratika_deva, body_deva)
    sloka_trans: Vec<GbSlokaTrans>,
    bhashya_units: Vec<GbBhashyaUnit>,
}

fn normalize_sanskrit_for_match(s: &str) -> String {
    let stripped_gloss = Regex::new(r"\+\+\+\([^)]*\)\+\+\+")
        .unwrap()
        .replace_all(s, "");
    let stripped_links = Regex::new(r"\[([^\]]+)\]").unwrap().replace_all(&stripped_gloss, "$1");
    let chars: Vec<char> = stripped_links.chars().collect();
    let mut out = String::with_capacity(chars.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        if matches!(ch, 'ङ' | 'ञ' | 'ण' | 'न' | 'म') && next == Some('्') {
            out.push('ं');
            i += 2;
            continue;
        }
        let cp = ch as u32;
        if (0x0905..=0x0939).contains(&cp)
            || (0x093E..=0x094D).contains(&cp)
            || cp == 0x0902
        {
            let norm_ch = match ch {
                'ॆ' => 'े',
                'ॊ' => 'ो',
                'ऎ' => 'ए',
                'ऒ' => 'ओ',
                _ => ch,
            };
            out.push(norm_ch);
        } else if ch == 'ऽ' {
            out.push('अ');
        }
        i += 1;
    }
    out
}

fn char_ngrams(s: &str, n: usize) -> HashSet<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut set = HashSet::new();
    if chars.len() < n {
        if !chars.is_empty() {
            set.insert(chars.into_iter().collect());
        }
        return set;
    }
    for w in chars.windows(n) {
        set.insert(w.iter().collect());
    }
    set
}

fn sanskrit_similarity(a_norm: &str, b_norm: &str) -> f64 {
    if a_norm.is_empty() || b_norm.is_empty() {
        return 0.0;
    }
    let ga = char_ngrams(a_norm, 4);
    let gb = char_ngrams(b_norm, 4);
    if ga.is_empty() || gb.is_empty() {
        return 0.0;
    }
    let inter = ga.intersection(&gb).count() as f64;
    let union = ga.union(&gb).count() as f64;
    let jacc = inter / union;
    // Bonus for matching opening prefix
    let a_pref: String = a_norm.chars().take(18).collect();
    let b_pref: String = b_norm.chars().take(18).collect();
    let pref_bonus = if !a_pref.is_empty() && b_norm.contains(&a_pref[..a_pref.len().min(a_pref.len())]) {
        0.15
    } else if !b_pref.is_empty() && a_norm.contains(&b_pref) {
        0.15
    } else {
        0.0
    };
    jacc + pref_bonus
}

fn parse_gitabhashya_corpus(
    cache_dir: &Path,
    workers: usize,
) -> Result<GbParsedCorpus> {
    let book_id = "gitabhashya-nsa-kannada";
    let book = ensure_book_cached(cache_dir, book_id, workers)?;
    let inv = ensure_sloka_inventory(cache_dir, book_id)?;

    // Map each (page_id) -> ordered SlokaEntries on that page
    let mut page_slokas: HashMap<String, Vec<SlokaEntry>> = HashMap::new();
    for e in &inv.entries {
        page_slokas
            .entry(e.page_id.clone())
            .or_default()
            .push(e.clone());
    }

    // Stream all blocks from all 907 pages with their page_id
    #[derive(Clone)]
    struct PageBlk {
        pid: String,
        blk: RenderedBlock,
    }
    let mut stream: Vec<PageBlk> = Vec::new();
    for pid in &book.page_ids {
        for blk in load_page_blocks(cache_dir, book_id, pid)? {
            if blk.role == BlockRole::PageNumber {
                continue;
            }
            stream.push(PageBlk {
                pid: pid.clone(),
                blk,
            });
        }
    }

    // Split stream at page-0012 (`ದ್ವಿತೀಯ` / `ಶ್ರೀ ಭಗವದ್ಗೀತಾಯಾಂ ಪ್ರಥಮೋಧ್ಯಾಯಃ`) vs pre-1.1 intro
    // Specifically:
    // 1) Mangala: from `ಯತ್ಪದಾಂಭೋರುಹ` up to `ಭಾಷ್ಯಾವತಾರಿಕೆ`
    // 2) Avatarika: from `ಭಾಷ್ಯಾವತಾರಿಕೆ` up to `ತತ್ರ ಪಾಂಡವಾನಾಂ`
    // 3) Pre-1.1 Bhashya units: `ತತ್ರ ಪಾಂಡವಾನಾಂ` and `ಏವಂ ಜ್ಞಾತ್ವಾಪಿ`
    let mut pos = 0usize;
    let mut mangala_parts: Vec<String> = Vec::new();
    while pos < stream.len() {
        let b = &stream[pos].blk;
        if b.role == BlockRole::SubHeading && b.raw_lines.join(" ").contains("ಭಾಷ್ಯಾವತಾರಿಕೆ") {
            pos += 1;
            break;
        }
        if matches!(b.role, BlockRole::Anuvada | BlockRole::Vivarane) {
            mangala_parts.push(kannada_to_devanagari(&b.text));
        }
        pos += 1;
    }

    let mut avatarika_anuvada_parts: Vec<String> = Vec::new();
    let mut avatarika_vivaranas: Vec<(String, String)> = Vec::new();
    let mut cur_pratika: Option<String> = None;
    let mut cur_viv_parts: Vec<String> = Vec::new();
    while pos < stream.len() {
        let b = &stream[pos].blk;
        if b.role == BlockRole::SubHeading && b.raw_lines.join(" ").trim() == "ಭಾಷ್ಯ" {
            break;
        }
        match b.role {
            BlockRole::Anuvada => {
                avatarika_anuvada_parts.push(kannada_to_devanagari(&b.text));
            }
            BlockRole::SubHeading => {
                let lbl = b.raw_lines.join(" ").trim().to_string();
                if lbl != "ಅನುವಾದ" && lbl != "ವಿವರಣೆ" && lbl.starts_with('(') {
                    if let Some(prev_p) = cur_pratika.take() {
                        if !cur_viv_parts.is_empty() {
                            avatarika_vivaranas.push((prev_p, cur_viv_parts.join("\n\n")));
                            cur_viv_parts.clear();
                        }
                    }
                    cur_pratika = Some(kannada_to_devanagari(&lbl));
                }
            }
            BlockRole::Vivarane => {
                let d = kannada_to_devanagari(&b.text);
                if cur_pratika.is_some() {
                    cur_viv_parts.push(d);
                } else {
                    cur_pratika = Some("(प्रस्तावः)".to_string());
                    cur_viv_parts.push(d);
                }
            }
            _ => {}
        }
        pos += 1;
    }
    if let Some(prev_p) = cur_pratika.take() {
        if !cur_viv_parts.is_empty() {
            avatarika_vivaranas.push((prev_p, cur_viv_parts.join("\n\n")));
        }
    }

    // Now parse the remainder of the stream into SlokaTrans and BhashyaUnit items!
    let mut inv_idx = 0usize;
    let mut cur_adhyaya = 1usize;
    let mut cur_sloka = 1usize;

    let mut sloka_trans: Vec<GbSlokaTrans> = Vec::new();
    let mut bhashya_units: Vec<GbBhashyaUnit> = Vec::new();

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        None,
        InSloka,
        InBhashya,
        InAnuvadaAfterSloka,
        InAnuvadaAfterBhashya,
        InVivarane,
    }
    let mut mode = Mode::None;
    let mut pending_sloka_nums: Vec<usize> = Vec::new();
    let mut pending_sloka_anuvada: Vec<String> = Vec::new();
    let mut pending_bhashya_skt: Vec<String> = Vec::new();
    let mut pending_bhashya_anu: Vec<String> = Vec::new();
    let mut pending_bhashya_viv: Vec<String> = Vec::new();
    let mut pending_bhashya_adhyaya = 1usize;
    let mut pending_bhashya_sloka = 1usize;

    let mut pending_speaker: Option<String> = None;

    let flush_sloka = |sloka_trans: &mut Vec<GbSlokaTrans>,
                       nums: &mut Vec<usize>,
                       anu: &mut Vec<String>,
                       adh: usize| {
        if !nums.is_empty() && !anu.is_empty() {
            sloka_trans.push(GbSlokaTrans {
                adhyaya: adh,
                sloka_nums: std::mem::take(nums),
                anuvada_deva: anu.join("\n\n"),
            });
            anu.clear();
        } else {
            nums.clear();
            anu.clear();
        }
    };
    let flush_bhashya = |bhashya_units: &mut Vec<GbBhashyaUnit>,
                         skt: &mut Vec<String>,
                         anu: &mut Vec<String>,
                         viv: &mut Vec<String>,
                         adh: usize,
                         slk: usize| {
        if !skt.is_empty() && (!anu.is_empty() || !viv.is_empty()) {
            bhashya_units.push(GbBhashyaUnit {
                adhyaya: adh,
                sloka_hint: slk,
                bhashya_deva: skt.join("\n\n"),
                anuvada_deva: anu.join("\n\n"),
                vivarane_deva: viv.join("\n\n"),
            });
        }
        skt.clear();
        anu.clear();
        viv.clear();
    };

    let sloka_norms: Vec<String> = inv
        .entries
        .iter()
        .map(|e| normalize_sanskrit_for_match(&kannada_to_devanagari(&e.text)))
        .collect();

    let match_sloka_text = |raw_deva: &str,
                            cur_adhyaya: &mut usize,
                            cur_sloka: &mut usize,
                            pending_sloka_nums: &mut Vec<usize>,
                            inv_idx: &mut usize|
     -> bool {
        let b_norm = normalize_sanskrit_for_match(raw_deva);
        let mut matched_any = false;
        let window_end = (*inv_idx + 15).min(inv.entries.len());
        for j in *inv_idx..window_end {
            let e = &inv.entries[j];
            if e.adhyaya != *cur_adhyaya && e.adhyaya != *cur_adhyaya + 1 {
                continue;
            }
            let en = &sloka_norms[j];
            let head_len = en.chars().take(16).collect::<String>();
            if (!head_len.is_empty() && b_norm.contains(&head_len))
                || sanskrit_similarity(&b_norm, en) >= 0.45
            {
                *cur_adhyaya = e.adhyaya;
                *cur_sloka = e.number;
                if !pending_sloka_nums.contains(&e.number) {
                    pending_sloka_nums.push(e.number);
                }
                *inv_idx = j + 1;
                matched_any = true;
            } else if matched_any {
                break;
            }
        }
        matched_any
    };

    while pos < stream.len() {
        let pid = &stream[pos].pid;
        let b = &stream[pos].blk;

        if b.role == BlockRole::AdhyayaHead {
            // Chapter transition check (longest names first, normalized for anusvara/nasal variants)
            let d_norm = normalize_sanskrit_for_match(&kannada_to_devanagari(&b.text));
            for (k, word) in [
                (18, "अष्टादश"),
                (17, "सप्तदश"),
                (16, "षोडश"),
                (15, "पंचदश"),
                (14, "चतुर्दश"),
                (13, "त्रयोदश"),
                (12, "द्वादश"),
                (11, "एकादश"),
                (10, "दशम"),
                (9, "नवम"),
                (8, "अष्टम"),
                (7, "सप्तम"),
                (6, "षष्ठ"),
                (5, "पंचम"),
                (4, "चतुर्थ"),
                (3, "तृतीय"),
                (2, "द्वितीय"),
                (1, "प्रथम"),
            ] {
                if d_norm.contains(&normalize_sanskrit_for_match(word)) {
                    flush_sloka(&mut sloka_trans, &mut pending_sloka_nums, &mut pending_sloka_anuvada, cur_adhyaya);
                    flush_bhashya(&mut bhashya_units, &mut pending_bhashya_skt, &mut pending_bhashya_anu, &mut pending_bhashya_viv, pending_bhashya_adhyaya, pending_bhashya_sloka);
                    pending_speaker = None;
                    cur_adhyaya = k;
                    cur_sloka = 1;
                    mode = Mode::None;
                    break;
                }
            }
            pos += 1;
            continue;
        }

        match b.role {
            BlockRole::Sloka => {
                if mode != Mode::InSloka {
                    flush_sloka(&mut sloka_trans, &mut pending_sloka_nums, &mut pending_sloka_anuvada, cur_adhyaya);
                    flush_bhashya(&mut bhashya_units, &mut pending_bhashya_skt, &mut pending_bhashya_anu, &mut pending_bhashya_viv, pending_bhashya_adhyaya, pending_bhashya_sloka);
                    mode = Mode::InSloka;
                }
                let b_deva = kannada_to_devanagari(&b.raw_lines.join(" "));
                let matched_any = match_sloka_text(
                    &b_deva,
                    &mut cur_adhyaya,
                    &mut cur_sloka,
                    &mut pending_sloka_nums,
                    &mut inv_idx,
                );
                // Fallback: if page_slokas has entries for this pid
                if !matched_any {
                    if let Some(entries) = page_slokas.get(pid) {
                        for e in entries {
                            if e.adhyaya == cur_adhyaya && !pending_sloka_nums.contains(&e.number) {
                                cur_sloka = e.number;
                                pending_sloka_nums.push(e.number);
                            }
                        }
                    }
                }
            }
            BlockRole::Bhashya => {
                if mode != Mode::InBhashya {
                    flush_sloka(&mut sloka_trans, &mut pending_sloka_nums, &mut pending_sloka_anuvada, cur_adhyaya);
                    flush_bhashya(&mut bhashya_units, &mut pending_bhashya_skt, &mut pending_bhashya_anu, &mut pending_bhashya_viv, pending_bhashya_adhyaya, pending_bhashya_sloka);
                    pending_speaker = None;
                    mode = Mode::InBhashya;
                    pending_bhashya_adhyaya = cur_adhyaya;
                    pending_bhashya_sloka = cur_sloka;
                }
                pending_bhashya_skt.push(kannada_to_devanagari(&b.text));
            }
            BlockRole::Anuvada => {
                // Check if mis-tagged HTML `book-anuvada` lines actually embed upcoming Sanskrit śloka(s)
                if matches!(mode, Mode::InSloka | Mode::InAnuvadaAfterSloka | Mode::None)
                    && !b.raw_lines.is_empty()
                {
                    let mut prose_buf: Vec<String> = Vec::new();
                    let flush_prose_buf = |buf: &mut Vec<String>,
                                           pending_sloka_anuvada: &mut Vec<String>,
                                           pending_speaker: &mut Option<String>,
                                           pending_sloka_nums: &[usize]| {
                        if !buf.is_empty() && !pending_sloka_nums.is_empty() {
                            if let Some(sp) = pending_speaker.take() {
                                pending_sloka_anuvada.push(sp);
                            }
                            let joined = join_ocr_wrapped_lines(buf);
                            if !joined.is_empty() {
                                pending_sloka_anuvada.push(kannada_to_devanagari(&joined));
                            }
                        }
                        buf.clear();
                    };

                    let mut li = 0usize;
                    while li < b.raw_lines.len() {
                        let line_deva = kannada_to_devanagari(&b.raw_lines[li]);
                        let l_norm = normalize_sanskrit_for_match(&line_deva);
                        // Check if this line opens an upcoming sloka in inv_idx..inv_idx+12
                        let window_end = (inv_idx + 12).min(inv.entries.len());
                        let mut hit = false;
                        if l_norm.chars().count() >= 10 && !b.raw_lines[li].trim_start().starts_with('(') {
                            for j in inv_idx..window_end {
                                let e = &inv.entries[j];
                                if e.adhyaya != cur_adhyaya && e.adhyaya != cur_adhyaya + 1 {
                                    continue;
                                }
                                let en = &sloka_norms[j];
                                let head_len = en.chars().take(14).collect::<String>();
                                if !head_len.is_empty() && l_norm.contains(&head_len) {
                                    hit = true;
                                    break;
                                }
                            }
                        }
                        if hit {
                            flush_prose_buf(
                                &mut prose_buf,
                                &mut pending_sloka_anuvada,
                                &mut pending_speaker,
                                &pending_sloka_nums,
                            );
                            if mode != Mode::InSloka {
                                flush_sloka(
                                    &mut sloka_trans,
                                    &mut pending_sloka_nums,
                                    &mut pending_sloka_anuvada,
                                    cur_adhyaya,
                                );
                                mode = Mode::InSloka;
                            }
                            // Consume consecutive Sanskrit lines of this embedded śloka up to end of verse (`||`/`॥`)
                            let mut sloka_chunk = String::new();
                            while li < b.raw_lines.len() {
                                let cur_l = &b.raw_lines[li];
                                if cur_l.trim_start().starts_with('(') && !sloka_chunk.is_empty() {
                                    break;
                                }
                                sloka_chunk.push(' ');
                                sloka_chunk.push_str(cur_l);
                                li += 1;
                                if cur_l.contains("||") || cur_l.contains("॥") {
                                    break;
                                }
                            }
                            let chunk_deva = kannada_to_devanagari(&sloka_chunk);
                            match_sloka_text(
                                &chunk_deva,
                                &mut cur_adhyaya,
                                &mut cur_sloka,
                                &mut pending_sloka_nums,
                                &mut inv_idx,
                            );
                            continue;
                        }
                        prose_buf.push(b.raw_lines[li].clone());
                        li += 1;
                    }
                    if !prose_buf.is_empty() {
                        mode = Mode::InAnuvadaAfterSloka;
                        flush_prose_buf(
                            &mut prose_buf,
                            &mut pending_sloka_anuvada,
                            &mut pending_speaker,
                            &pending_sloka_nums,
                        );
                    }
                } else {
                    let d = kannada_to_devanagari(&b.text);
                    match mode {
                        Mode::InSloka | Mode::InAnuvadaAfterSloka => {
                            mode = Mode::InAnuvadaAfterSloka;
                            if let Some(sp) = pending_speaker.take() {
                                pending_sloka_anuvada.push(sp);
                            }
                            pending_sloka_anuvada.push(d);
                        }
                        Mode::InBhashya | Mode::InAnuvadaAfterBhashya => {
                            mode = Mode::InAnuvadaAfterBhashya;
                            pending_bhashya_anu.push(d);
                        }
                        Mode::InVivarane | Mode::None => {
                            if !pending_bhashya_skt.is_empty() {
                                pending_bhashya_anu.push(d);
                            } else if !pending_sloka_nums.is_empty() {
                                if let Some(sp) = pending_speaker.take() {
                                    pending_sloka_anuvada.push(sp);
                                }
                                pending_sloka_anuvada.push(d);
                            }
                        }
                    }
                }
            }
            BlockRole::Vivarane => {
                let d = kannada_to_devanagari(&b.text);
                if !pending_bhashya_skt.is_empty() {
                    mode = Mode::InVivarane;
                    pending_bhashya_viv.push(d);
                } else if !sloka_trans.is_empty() && bhashya_units.is_empty() {
                    // Ch. 1 pre-bhāṣya vivaraṇe
                    if let Some(last) = bhashya_units.last_mut() {
                        last.vivarane_deva.push_str("\n\n");
                        last.vivarane_deva.push_str(&d);
                    }
                } else if let Some(last) = bhashya_units.last_mut() {
                    last.vivarane_deva.push_str("\n\n");
                    last.vivarane_deva.push_str(&d);
                }
            }
            BlockRole::SubHeading => {
                let lbl = b.raw_lines.join(" ").trim().to_string();
                let d_lbl = kannada_to_devanagari(&lbl);
                if lbl == "ಮೂಲ" {
                    flush_sloka(&mut sloka_trans, &mut pending_sloka_nums, &mut pending_sloka_anuvada, cur_adhyaya);
                    flush_bhashya(&mut bhashya_units, &mut pending_bhashya_skt, &mut pending_bhashya_anu, &mut pending_bhashya_viv, pending_bhashya_adhyaya, pending_bhashya_sloka);
                    pending_speaker = None;
                    mode = Mode::InSloka;
                } else if lbl == "ಭಾಷ್ಯ" || d_lbl == "अवतारिकॆ" || d_lbl.starts_with("भाष्यावतारिक") {
                    flush_sloka(&mut sloka_trans, &mut pending_sloka_nums, &mut pending_sloka_anuvada, cur_adhyaya);
                    flush_bhashya(&mut bhashya_units, &mut pending_bhashya_skt, &mut pending_bhashya_anu, &mut pending_bhashya_viv, pending_bhashya_adhyaya, pending_bhashya_sloka);
                    pending_speaker = None;
                    mode = Mode::InBhashya;
                    pending_bhashya_adhyaya = cur_adhyaya;
                    pending_bhashya_sloka = cur_sloka;
                } else if d_lbl.contains("उवाच") {
                    flush_sloka(&mut sloka_trans, &mut pending_sloka_nums, &mut pending_sloka_anuvada, cur_adhyaya);
                    flush_bhashya(&mut bhashya_units, &mut pending_bhashya_skt, &mut pending_bhashya_anu, &mut pending_bhashya_viv, pending_bhashya_adhyaya, pending_bhashya_sloka);
                    pending_speaker = Some(format!("**{d_lbl}**"));
                    mode = Mode::None;
                } else if lbl == "ಅನುವಾದ" {
                    if mode == Mode::InBhashya {
                        mode = Mode::InAnuvadaAfterBhashya;
                    } else if mode == Mode::InSloka {
                        mode = Mode::InAnuvadaAfterSloka;
                    }
                } else if lbl == "ವಿವರಣೆ" {
                    if !pending_bhashya_skt.is_empty() {
                        mode = Mode::InVivarane;
                    }
                } else if lbl == "ಅಥವಾ" {
                    match mode {
                        Mode::InAnuvadaAfterSloka => pending_sloka_anuvada.push("**अथवा**".to_string()),
                        Mode::InAnuvadaAfterBhashya => pending_bhashya_anu.push("**अथवा**".to_string()),
                        Mode::InVivarane => pending_bhashya_viv.push("**अथवा**".to_string()),
                        _ => {}
                    }
                } else if mode == Mode::InVivarane {
                    pending_bhashya_viv.push(format!("**{d_lbl}**"));
                } else if mode == Mode::InAnuvadaAfterSloka {
                    pending_sloka_anuvada.push(format!("**{d_lbl}**"));
                } else if mode == Mode::InAnuvadaAfterBhashya {
                    pending_bhashya_anu.push(format!("**{d_lbl}**"));
                }
            }
            _ => {}
        }
        pos += 1;
    }
    flush_sloka(&mut sloka_trans, &mut pending_sloka_nums, &mut pending_sloka_anuvada, cur_adhyaya);
    flush_bhashya(&mut bhashya_units, &mut pending_bhashya_skt, &mut pending_bhashya_anu, &mut pending_bhashya_viv, pending_bhashya_adhyaya, pending_bhashya_sloka);

    Ok(GbParsedCorpus {
        mangala_deva: mangala_parts.join("\n\n"),
        avatarika_anuvada_deva: avatarika_anuvada_parts.join("\n\n"),
        avatarika_vivaranas,
        sloka_trans,
        bhashya_units,
    })
}

#[derive(Debug)]
struct SarvaClause {
    sanskrit_norm: String,
    /// Char span of the `<details><summary>सर्वाष् टीकाः</summary>...</details>` block inside `रामानुजः` body
    sarva_start: usize,
    sarva_end: usize,
}

fn extract_ramanuja_clauses(raman_body: &str) -> Result<(Option<(usize, usize)>, Vec<SarvaClause>)> {
    let inner_blks = md_details::parse_details(raman_body, None, false, false, false, false)
        .map_err(|e| DocError::msg(format!("parse_details raman_body failed: {e}")))?;
    let mut top_sarva: Option<(usize, usize)> = None;
    let mut clauses: Vec<SarvaClause> = Vec::new();

    let mut prev_end = 0usize;
    for blk in &inner_blks {
        if blk.title.trim() != "सर्वाष् टीकाः" {
            prev_end = blk.end;
            continue;
        }
        let gap = slice_chars(raman_body, prev_end, blk.start).trim();
        let gap_no_num = Regex::new(r"^॥[\d.]+॥\s*$")
            .unwrap()
            .replace(gap, "")
            .trim()
            .to_string();
        if clauses.is_empty() && top_sarva.is_none() && gap_no_num.is_empty() {
            top_sarva = Some((blk.start, blk.end));
        } else {
            clauses.push(SarvaClause {
                sanskrit_norm: normalize_sanskrit_for_match(&gap_no_num),
                sarva_start: blk.start,
                sarva_end: blk.end,
            });
        }
        prev_end = blk.end;
    }
    Ok((top_sarva, clauses))
}

fn format_bhashya_unit_md(u: &GbBhashyaUnit) -> String {
    let mut parts = Vec::new();
    if !u.anuvada_deva.trim().is_empty() {
        parts.push(u.anuvada_deva.trim().to_string());
    }
    if !u.vivarane_deva.trim().is_empty() {
        parts.push(format!("**विवरणम्**\n\n{}", u.vivarane_deva.trim()));
    }
    parts.join("\n\n")
}

fn strip_detail_blocks_by_summary(text: &str, summary: &str) -> String {
    let mut cur = text.to_string();
    loop {
        let Ok(blks) = md_details::parse_details(&cur, None, false, true, false, false) else {
            break;
        };
        let Some(hit) = blks.into_iter().rev().find(|b| b.title.trim() == summary) else {
            break;
        };
        let b0 = char_to_byte(&cur, hit.start);
        let b1 = char_to_byte(&cur, hit.end);
        let before = cur[..b0].trim_end_matches('\n');
        let after = cur[b1..].trim_start_matches('\n');
        cur = if after.is_empty() {
            format!("{before}\n")
        } else if before.is_empty() {
            after.to_string()
        } else {
            format!("{before}\n\n{after}")
        };
    }
    cur
}

pub fn interleave_gitabhashya_to_sarvash_tikah(
    cache_dir: &Path,
    vishvasa_dir: &Path,
    workers: usize,
) -> Result<()> {
    let corpus = parse_gitabhashya_corpus(cache_dir, workers)?;
    let sarva_root = vishvasa_dir.join(
        "mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/rAmAnujaH/sarvASh_TIkAH",
    );

    // 1. Update sarvASh_TIkAH/_index.md (Maṅgala + Avatārikā + pre-1.1 तत्र पाण्डवानां)
    let index_path = sarva_root.join("_index.md");
    {
        let mut idx_txt = strip_detail_blocks_by_summary(&fs::read_to_string(&index_path)?, NSA_GITABHASHYA_SUMMARY);
        let top_blks = md_details::parse_details(&idx_txt, None, false, false, false, false)
            .map_err(|e| DocError::msg(format!("_index parse failed: {e}")))?;
        if let Some(ram) = top_blks.iter().find(|b| b.title.trim() == "रामानुजः") {
            let mut rbody = slice_chars(&idx_txt, ram.body_start, ram.close_start).to_string();
            let (_top_s, mut clauses) = extract_ramanuja_clauses(&rbody)?;
            // Insert Mangala into clause 0 (`यत्-पदाम्भोरुह...`)
            // Insert Avatarika anuvada into clause 1 (`**अवतारिका**` -> `उपोद्घात-सङ्गतिः`)
            // Match each avatarika_vivarana `(pratika, viv)` to the best-matching clause >= 2!
            let mut clause_additions: BTreeMap<usize, Vec<String>> = BTreeMap::new();
            if !clauses.is_empty() && !corpus.mangala_deva.is_empty() {
                clause_additions
                    .entry(0)
                    .or_default()
                    .push(corpus.mangala_deva.clone());
            }
            if clauses.len() > 1 && !corpus.avatarika_anuvada_deva.is_empty() {
                clause_additions
                    .entry(1)
                    .or_default()
                    .push(corpus.avatarika_anuvada_deva.clone());
            }
            let mut cur_c = 2usize.min(clauses.len().saturating_sub(1));
            for (pratika, viv) in &corpus.avatarika_vivaranas {
                let p_norm = normalize_sanskrit_for_match(pratika);
                let mut best_idx = cur_c;
                let mut best_sc = -1.0f64;
                let end_c = (cur_c + 4).min(clauses.len());
                for ci in cur_c..end_c {
                    let sc = sanskrit_similarity(&p_norm, &clauses[ci].sanskrit_norm);
                    if sc > best_sc {
                        best_sc = sc;
                        best_idx = ci;
                    }
                }
                cur_c = best_idx;
                clause_additions
                    .entry(best_idx)
                    .or_default()
                    .push(format!("**{pratika}**\n\n{viv}"));
            }
            // Attach pre-1.1 तत्र पाण्डवानां unit (normalized: `तत्रपांडवानां`)
            let tatra_key = normalize_sanskrit_for_match("तत्र पाण्डवानां");
            if let Some(first_bh) = corpus.bhashya_units.first() {
                if normalize_sanskrit_for_match(&first_bh.bhashya_deva).contains(&tatra_key)
                    && !clauses.is_empty()
                {
                    clause_additions
                        .entry(clauses.len() - 1)
                        .or_default()
                        .push(format_bhashya_unit_md(first_bh));
                }
            }

            // Apply additions from back to front so char offsets stay valid!
            for (ci, parts) in clause_additions.into_iter().rev() {
                let c = &clauses[ci];
                let cb0 = char_to_byte(&rbody, c.sarva_start);
                let cb1 = char_to_byte(&rbody, c.sarva_end);
                let new_blk = detail_block_md(NSA_GITABHASHYA_SUMMARY, &parts.join("\n\n"));
                let updated = upsert_child_detail(
                    &rbody[cb0..cb1],
                    NSA_GITABHASHYA_SUMMARY,
                    &new_blk,
                    Some("वेङ्कटनाथः"),
                    true,
                )?;
                rbody = format!("{}{}{}", &rbody[..cb0], updated, &rbody[cb1..]);
                let _ = &mut clauses;
            }
            let rb0 = char_to_byte(&idx_txt, ram.body_start);
            let rb1 = char_to_byte(&idx_txt, ram.close_start);
            idx_txt = format!("{}{}{}", &idx_txt[..rb0], rbody, &idx_txt[rb1..]);
        }
        if !md_details::has_balanced_details(&idx_txt, false) {
            return Err(DocError::msg("Unbalanced <details> in sarvASh_TIkAH/_index.md"));
        }
        fs::write(&index_path, idx_txt)?;
    }

    // 2. Discover all chapter dirs (`01_*` .. `18_*`) and map `(adhyaya, sloka_num) -> PathBuf`
    let mut ch_dirs: Vec<PathBuf> = fs::read_dir(&sarva_root)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_dir())
        .collect();
    ch_dirs.sort();

    let mut ch_files: HashMap<usize, Vec<PathBuf>> = HashMap::new();
    for ch_dir in ch_dirs {
        let name = ch_dir.file_name().unwrap().to_string_lossy();
        let Some(ch_num) = name.split('_').next().and_then(|s| s.parse::<usize>().ok()) else {
            continue;
        };
        let mut files: Vec<PathBuf> = fs::read_dir(&ch_dir)?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| {
                p.extension().map(|e| e == "md").unwrap_or(false)
                    && p.file_name().map(|f| f != "_index.md").unwrap_or(false)
            })
            .collect();
        files.sort();
        ch_files.insert(ch_num, files);
    }

    // Map (adhyaya, sloka_num) -> file_idx in ch_files[adhyaya]
    let sloka_to_file_idx = |adh: usize, slk: usize| -> Option<usize> {
        let files = ch_files.get(&adh)?;
        let f_idx = if adh == 13 { slk } else { slk.saturating_sub(1) };
        if f_idx < files.len() {
            Some(f_idx)
        } else {
            None
        }
    };

    // Group sloka translations by target PathBuf
    let mut file_sloka_trans: HashMap<PathBuf, Vec<String>> = HashMap::new();
    for st in &corpus.sloka_trans {
        if st.sloka_nums.is_empty() {
            continue;
        }
        let target_slk = st.sloka_nums[0];
        if let Some(fidx) = sloka_to_file_idx(st.adhyaya, target_slk) {
            let fp = ch_files[&st.adhyaya][fidx].clone();
            let body = if st.sloka_nums.len() > 1 {
                format!(
                    "**श्लोकाः {}.{}–{}**\n\n{}",
                    st.adhyaya,
                    st.sloka_nums.first().unwrap(),
                    st.sloka_nums.last().unwrap(),
                    st.anuvada_deva.trim()
                )
            } else {
                st.anuvada_deva.trim().to_string()
            };
            file_sloka_trans.entry(fp).or_default().push(body);
        }
    }

    // Group BhashyaUnits by chapter and align anchored to `sloka_hint` in `ch_files[adh]`
    let tatra_key = normalize_sanskrit_for_match("तत्र पाण्डवानां");
    let mut file_clause_bhashyas: HashMap<(PathBuf, usize), Vec<String>> = HashMap::new();
    let mut file_top_bhashyas: HashMap<PathBuf, Vec<String>> = HashMap::new();
    for adh in 1..=18usize {
        let Some(files) = ch_files.get(&adh) else {
            continue;
        };
        // Collect per-file metadata (has_top_sarva, clauses) on stripped text
        let mut ch_clauses: Vec<(usize, usize, String)> = Vec::new();
        let mut file_has_top_sarva: Vec<bool> = vec![false; files.len()];
        let mut file_has_any_clauses: Vec<bool> = vec![false; files.len()];
        for (fidx, fp) in files.iter().enumerate() {
            let clean = strip_detail_blocks_by_summary(&fs::read_to_string(fp)?, NSA_GITABHASHYA_SUMMARY);
            let blks = md_details::parse_details(&clean, None, false, false, false, false)
                .map_err(|e| DocError::msg(format!("parse {}: {e}", fp.display())))?;
            if let Some(ram) = blks.iter().find(|b| b.title.trim() == "रामानुजः") {
                let rbody = slice_chars(&clean, ram.body_start, ram.close_start);
                let (top_s, clauses) = extract_ramanuja_clauses(rbody)?;
                file_has_top_sarva[fidx] = top_s.is_some();
                file_has_any_clauses[fidx] = !clauses.is_empty();
                for (cidx, cl) in clauses.iter().enumerate() {
                    ch_clauses.push((fidx, cidx, cl.sanskrit_norm.clone()));
                }
            }
        }
        if ch_clauses.is_empty() {
            continue;
        }

        let ch_units: Vec<&GbBhashyaUnit> = corpus
            .bhashya_units
            .iter()
            .filter(|u| {
                u.adhyaya == adh
                    && !(adh == 1 && normalize_sanskrit_for_match(&u.bhashya_deva).contains(&tatra_key))
            })
            .collect();

        let mut last_fidx_cursor: HashMap<usize, usize> = HashMap::new();
        for u in ch_units {
            let u_norm = normalize_sanskrit_for_match(&u.bhashya_deva);
            let slk_fidx = sloka_to_file_idx(adh, u.sloka_hint).unwrap_or(0);
            let lo_fidx = slk_fidx.saturating_sub(2);
            let hi_fidx = (slk_fidx + 2).min(files.len().saturating_sub(1));

            let mut best_pos: Option<usize> = None;
            let mut best_sc = -1.0f64;
            for (pos_c, (fidx, cidx, c_norm)) in ch_clauses.iter().enumerate() {
                if *fidx < lo_fidx || *fidx > hi_fidx {
                    continue;
                }
                let min_c = last_fidx_cursor.get(fidx).copied().unwrap_or(0);
                let mut sc = sanskrit_similarity(&u_norm, c_norm);
                if *fidx == slk_fidx {
                    sc += 0.04;
                }
                if *cidx >= min_c {
                    sc += 0.01;
                }
                if sc > best_sc {
                    best_sc = sc;
                    best_pos = Some(pos_c);
                }
            }

            if best_sc >= 0.22 {
                if let Some(bp) = best_pos {
                    let (fidx, cidx, _) = ch_clauses[bp];
                    last_fidx_cursor.insert(fidx, cidx);
                    file_clause_bhashyas
                        .entry((files[fidx].clone(), cidx))
                        .or_default()
                        .push(format_bhashya_unit_md(u));
                    continue;
                }
            }

            // If slk_fidx is a redirect stub (`[[N-तमस्य व्याख्या दृश्या।]]` — no top_sarva & no clauses),
            // advance to the next file > slk_fidx that actually has clauses (e.g. Ch.1 1.2..1.18 -> 19).
            if !file_has_top_sarva[slk_fidx] && !file_has_any_clauses[slk_fidx] {
                if let Some(target_fidx) = ((slk_fidx + 1)..files.len()).find(|&fi| file_has_any_clauses[fi]) {
                    let mut best_stub_cidx = 0usize;
                    let mut best_stub_sc = -1.0f64;
                    for (_, cidx, c_norm) in ch_clauses.iter().filter(|(fi, _, _)| *fi == target_fidx) {
                        let sc = sanskrit_similarity(&u_norm, c_norm);
                        if sc > best_stub_sc {
                            best_stub_sc = sc;
                            best_stub_cidx = *cidx;
                        }
                    }
                    last_fidx_cursor.insert(target_fidx, best_stub_cidx);
                    file_clause_bhashyas
                        .entry((files[target_fidx].clone(), best_stub_cidx))
                        .or_default()
                        .push(format_bhashya_unit_md(u));
                    continue;
                }
            }

            // Otherwise, if slk_fidx has top_sarva (e.g. 18.61 avatārikā bhāṣya under `॥18.61॥`),
            // place it inside `top_sarva` on `slk_fidx` instead of jumping to a distant śloka!
            if file_has_top_sarva[slk_fidx] {
                file_top_bhashyas
                    .entry(files[slk_fidx].clone())
                    .or_default()
                    .push(format_bhashya_unit_md(u));
            } else if let Some(bp) = best_pos {
                let (fidx, cidx, _) = ch_clauses[bp];
                last_fidx_cursor.insert(fidx, cidx);
                file_clause_bhashyas
                    .entry((files[fidx].clone(), cidx))
                    .or_default()
                    .push(format_bhashya_unit_md(u));
            }
        }
    }

    // Apply edits to all sarvASh_TIkAH files (stripping stale NSA blocks first for idempotency)
    let mut modified_paths: Vec<String> = Vec::new();
    for adh in 1..=18usize {
        let Some(files) = ch_files.get(&adh) else {
            continue;
        };
        for fp in files {
            let orig = fs::read_to_string(fp)?;
            let mut txt = strip_detail_blocks_by_summary(&orig, NSA_GITABHASHYA_SUMMARY);
            let slk_parts = file_sloka_trans.get(fp);
            let top_bh_parts = file_top_bhashyas.get(fp);
            let has_clause_bh = (0..64).any(|ci| file_clause_bhashyas.contains_key(&(fp.clone(), ci)));

            if slk_parts.is_none() && top_bh_parts.is_none() && !has_clause_bh {
                if txt != orig {
                    fs::write(fp, txt)?;
                    modified_paths.push(fp.to_string_lossy().to_string());
                }
                continue;
            }

            let top_blks = md_details::parse_details(&txt, None, false, false, false, false)
                .map_err(|e| DocError::msg(format!("parse {}: {e}", fp.display())))?;
            let ram_idx = top_blks.iter().position(|b| b.title.trim() == "रामानुजः");
            let has_top_vijaya = top_blks
                .iter()
                .any(|b| b.title.trim().starts_with("विजय-राघवः"));

            let mut handled_sloka_inside_ram = false;
            if let Some(ri) = ram_idx {
                let ram = &top_blks[ri];
                let mut rbody = slice_chars(&txt, ram.body_start, ram.close_start).to_string();
                let (top_sarva, clauses) = extract_ramanuja_clauses(&rbody)?;
                let mut edits: Vec<(usize, usize, String)> = Vec::new();

                if let Some((ts0, ts1)) = top_sarva {
                    let mut combined = Vec::new();
                    if let Some(parts) = slk_parts {
                        combined.extend(parts.clone());
                        handled_sloka_inside_ram = true;
                    }
                    if let Some(bh) = top_bh_parts {
                        combined.extend(bh.clone());
                    }
                    if !combined.is_empty() {
                        let new_blk = detail_block_md(NSA_GITABHASHYA_SUMMARY, &combined.join("\n\n"));
                        let sb0 = char_to_byte(&rbody, ts0);
                        let sb1 = char_to_byte(&rbody, ts1);
                        let updated = upsert_child_detail(
                            &rbody[sb0..sb1],
                            NSA_GITABHASHYA_SUMMARY,
                            &new_blk,
                            Some("विजय-राघवः"),
                            true,
                        )?;
                        edits.push((ts0, ts1, updated));
                    }
                }
                for (cidx, cl) in clauses.iter().enumerate() {
                    let bh_parts = file_clause_bhashyas.get(&(fp.clone(), cidx));
                    let attach_slk_here =
                        !handled_sloka_inside_ram && cidx == 0 && slk_parts.is_some() && !has_top_vijaya;
                    if bh_parts.is_some() || attach_slk_here {
                        let mut combined_parts = Vec::new();
                        if attach_slk_here {
                            if let Some(sp) = slk_parts {
                                combined_parts.extend(sp.clone());
                                handled_sloka_inside_ram = true;
                            }
                        }
                        if let Some(parts) = bh_parts {
                            combined_parts.extend(parts.clone());
                        }
                        let new_blk =
                            detail_block_md(NSA_GITABHASHYA_SUMMARY, &combined_parts.join("\n\n"));
                        let cb0 = char_to_byte(&rbody, cl.sarva_start);
                        let cb1 = char_to_byte(&rbody, cl.sarva_end);
                        let updated = upsert_child_detail(
                            &rbody[cb0..cb1],
                            NSA_GITABHASHYA_SUMMARY,
                            &new_blk,
                            Some("विजय-राघवः"),
                            true,
                        )?;
                        edits.push((cl.sarva_start, cl.sarva_end, updated));
                    }
                }
                edits.sort_by(|a, b| b.0.cmp(&a.0));
                for (s, e, rep) in edits {
                    let b0 = char_to_byte(&rbody, s);
                    let b1 = char_to_byte(&rbody, e);
                    rbody = format!("{}{}{}", &rbody[..b0], rep, &rbody[b1..]);
                }
                let rb0 = char_to_byte(&txt, ram.body_start);
                let rb1 = char_to_byte(&txt, ram.close_start);
                txt = format!("{}{}{}", &txt[..rb0], rbody, &txt[rb1..]);
            }

            // If sloka translation wasn't placed inside `रामानुजः` (e.g. `व्याख्या दृश्या` files),
            // place it at top-level right after `विजय-राघवः`!
            if !handled_sloka_inside_ram {
                if let Some(parts) = slk_parts {
                    let new_blk = detail_block_md(NSA_GITABHASHYA_SUMMARY, &parts.join("\n\n"));
                    txt = upsert_child_detail(
                        &txt,
                        NSA_GITABHASHYA_SUMMARY,
                        &new_blk,
                        Some("विजय-राघवः"),
                        false,
                    )?;
                }
            }

            if !md_details::has_balanced_details(&txt, false) {
                return Err(DocError::msg(format!(
                    "Unbalanced <details> after interleaving {}",
                    fp.display()
                )));
            }
            if txt != orig {
                fs::write(fp, txt)?;
                modified_paths.push(fp.to_string_lossy().to_string());
            }
        }
    }
    modified_paths.push(index_path.to_string_lossy().to_string());

    // 3. Refresh transitive js_include prefills under mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH
    let host_root = vishvasa_dir
        .join("mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH");
    if host_root.is_dir() {
        let _ = md_include_tx::surgical_prefill_transitive(
            &[host_root.to_string_lossy().to_string()],
            &modified_paths,
            &vishvasa_dir.to_string_lossy(),
            &[],
            false,
            true,
            true,
            10,
            false,
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kannada_to_devanagari_and_avagraha() {
        let kn = "ಪ್ರಥಮೋsಧ್ಯಾಯಃ — (1-1-1) ನಮಃ";
        let deva = kannada_to_devanagari(kn);
        assert_eq!(deva, "प्रथमोऽध्यायः — (1-1-1) नमः");
    }

    #[test]
    fn test_replace_standalone_dash_lines() {
        let s = "hello\n---\nworld\n-\n----\n- bullet\n| --- |\n";
        let out = replace_standalone_dash_lines_with_underscores(s);
        assert_eq!(
            out,
            "hello\n_____\nworld\n_____\n_____\n- bullet\n| --- |\n"
        );
    }

    #[test]
    fn test_parse_gitabhashya_page_drops_header_and_keeps_footer_sloka() {
        let html = r#"
<div class="page-body-container">
<p class="page-number gitabhashya-page-number">12</p>
<div class="centered-block"><header class="header book-header">ಮೊದಲನೆಯ ಅಧ್ಯಾಯ</header></div>
<div class="headline book-adhyaya">ಶ್ರೀ ಭಗವದ್ಗೀತಾಯಾಂ ಪ್ರಥಮೋಧ್ಯಾಯಃ<br/>ಮೊದಲನೆಯ ಅಧ್ಯಾಯ</div>
<div class="multi-column-row cols-2"><div class="column-block"><div class="paragraph book-sloka">ಧರ್ಮಕ್ಷೇತ್ರೇ ಕುರುಕ್ಷೇತ್ರೇ ಸಮವೇತಾ ಯುಯುತ್ಸವಃ |<br/>ಮಾಮಕಾಃ ಪಾಂಡವಾಶ್ಚೈವ ಕಿಮಕುರ್ವತ ಸಂಜಯ ||</div></div><div class="column-block"><div class="paragraph book-sloka">॥೧॥</div></div></div>
<div class="paragraph book-anuvada">(ಸಂಜಯ) ಎಲೈ ಸಂಜಯನೇ,<br/>ಏನನ್ನು ಮಾಡಿದರು?</div>
<footer class="footer book-bhashya">ಅಯಮೇವ ಸಾಕ್ಷಾದುಪನಿಷತ್ಸಾರಭೂತೋsರ್ಥ ಇತ್ಯಾಹ -</footer>
</div>
"#;
        let blocks = parse_page_blocks(html);
        let md = blocks_to_markdown(&blocks);
        assert!(md.contains("[[P12]]"));
        assert!(!md.contains("<header"));
        assert!(md.contains("## श्री भगवद्गीतायां प्रथमोध्यायः — मॊदलनॆय अध्याय"));
        assert!(md.contains("> धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः |  \n> मामकाः पांडवाश्चैव किमकुर्वत संजय || ॥१॥"));
        assert!(md.contains("(संजय) ऎलै संजयने, एनन्नु माडिदरु?"));
        assert!(md.contains("अयमेव साक्षादुपनिषत्सारभूतोऽर्थ इत्याह -"));
    }

    #[test]
    fn test_parse_tiruppavai_padya_heading() {
        let html = r#"
<div class="page-body-container"><p class="page-number">24</p>
<p class="paragraph tp-padya tp-section-heading" id="tp-v01-padya">ತಿರುಪ್ಪಾವೈ—ಪದ್ಯ—1,—[ಮಾರ್ಹಳಿತ್ತಂಗಳ್]<br>ಮಾರ್ಕ ಳಿತ್ತಿಙ್ಗಣ್ಮದಿನಿರೈನ್ದ ನನ್ನಾಳಾಲ್ |<br>ಪಾರೋರ್ಪ್ಪುಕಳಪ್ಪಡಿನ್ನೇಲೋರೆಂಪಾವಾಯ್ ||</p>
<figure class="image"><img src="data:image/jpeg;base64,AAAA" alt="skip"></figure>
</div>
"#;
        let blocks = parse_page_blocks(html);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[1].is_padya_head);
        assert_eq!(blocks[1].anchor.as_deref(), Some("tp-v01-padya"));
        let md = blocks_to_markdown(&blocks);
        assert!(md.contains("### तिरुप्पावै—पद्य—1,—[मार्हळित्तंगळ्]"));
        assert!(!md.contains("base64"));
    }
}
