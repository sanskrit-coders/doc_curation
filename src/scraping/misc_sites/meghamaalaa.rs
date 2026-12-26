use crate::ebook::pandoc_helper::get_md_with_pandoc;
use crate::sanskrit::fixer::{fix_bad_anunaasikas, fix_bad_visargas, fix_bad_vyanjanaantas};
use crate::scraping::html_scraper::souper;
use curation_utils::file_helper::get_storage_name;
use md_curation::content_processor::space_helper;
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::arrangement;
use rayon::prelude::*;
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use std::sync::OnceLock;

fn apply_chunked_ws<F>(text: &str, max_bytes: usize, mut f: F) -> String
where
    F: FnMut(&str) -> String,
{
    if text.len() <= max_bytes {
        return f(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut start = 0usize;
    while start < text.len() {
        let mut end = (start + max_bytes).min(text.len());
        if end < text.len() {
            while end > start && !text.is_char_boundary(end) {
                end -= 1;
            }
            if let Some(rel_ws) = text[start..end].rfind(|c: char| c.is_whitespace()) {
                if rel_ws > 0 {
                    end = start + rel_ws + text[start + rel_ws..].chars().next().map_or(0, char::len_utf8);
                }
            } else {
                // Advance to next whitespace or end of string if a single token > max_bytes.
                while end < text.len() && !text.is_char_boundary(end) {
                    end += 1;
                }
            }
        }
        out.push_str(&f(&text[start..end]));
        start = end;
    }
    out
}

pub fn transliterate_tamil_runs_manipravala(text: &str) -> String {
    static RE_ASCII_ASP_CONS: OnceLock<Regex> = OnceLock::new();
    static RE_ASCII_ASP_MATRA: OnceLock<Regex> = OnceLock::new();
    static RE_SUP_BEFORE_MATRA: OnceLock<Regex> = OnceLock::new();
    let re_ascii_cons = RE_ASCII_ASP_CONS
        .get_or_init(|| Regex::new(r"([\u{0B95}-\u{0BB9}\u{0BCD}])([234])").unwrap());
    let re_ascii_matra = RE_ASCII_ASP_MATRA.get_or_init(|| {
        Regex::new(r"([\u{0B95}-\u{0BB9}][ாிீுூெேைொோௌ])([234])").unwrap()
    });
    let re_sup_matra = RE_SUP_BEFORE_MATRA
        .get_or_init(|| Regex::new(r"([ாிீுூெேைொோௌ])([²³⁴])").unwrap());

    let to_sup = |caps: &regex::Captures| {
        let sup = match &caps[2] {
            "2" => "²",
            "3" => "³",
            "4" => "⁴",
            other => other,
        };
        format!("{}{}", &caps[1], sup)
    };
    let mut s = text
        .replace(['\u{200c}', '\u{200d}'], "")
        .replace('₂', "²")
        .replace('₃', "³")
        .replace('₄', "⁴")
        .replace("ௌ", "ௌ")
        .replace("ௗெ", "ௌ")
        .replace("ஔ", "ஔ")
        .replace('ௗ', "ள");
    s = re_ascii_cons.replace_all(&s, to_sup).into_owned();
    s = re_ascii_matra.replace_all(&s, to_sup).into_owned();
    // Move Tamil superscript aspirate/voice markers before vowel signs so `த⁴ே` / `தே⁴` -> `धे`.
    s = re_sup_matra.replace_all(&s, "$2$1").into_owned();
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    let mut pending_ws = String::new();
    let is_tamil_run_char = |c: char| {
        ('\u{0B80}'..='\u{0BFF}').contains(&c) || matches!(c, '²' | '³' | '⁴' | '¹')
    };
    let flush_run = |run: &mut String, out: &mut String| {
        if !run.is_empty() {
            let tr = apply_chunked_ws(run, 3000, |chunk| {
                sanscript::tamil::transliterate_tamil(chunk, "devanagari")
                    .unwrap_or_else(|_| chunk.to_string())
            });
            out.push_str(&tr);
            run.clear();
        }
    };
    for ch in s.chars() {
        if is_tamil_run_char(ch) {
            if !pending_ws.is_empty() {
                if !run.is_empty() {
                    run.push_str(&pending_ws);
                } else {
                    out.push_str(&pending_ws);
                }
                pending_ws.clear();
            }
            run.push(ch);
        } else if matches!(
            ch,
            ' ' | '\t' | '\n' | ',' | ';' | ':' | '!' | '?' | '-' | '(' | ')' | '"' | '\'' | '.'
        ) {
            pending_ws.push(ch);
        } else {
            flush_run(&mut run, &mut out);
            if !pending_ws.is_empty() {
                out.push_str(&pending_ws);
                pending_ws.clear();
            }
            out.push(ch);
        }
    }
    flush_run(&mut run, &mut out);
    if !pending_ws.is_empty() {
        out.push_str(&pending_ws);
    }
    // Batch Devanāgarī lines up to ~3000 bytes so manipravaalify's regexmini pass stays fast & linear.
    let mut final_out = String::with_capacity(out.len());
    let mut mp_batch = String::new();
    let flush_mp = |batch: &mut String, dst: &mut String| {
        if !batch.is_empty() {
            dst.push_str(&apply_chunked_ws(batch, 3000, sanscript::tamil::manipravaalify));
            batch.clear();
        }
    };
    for (idx, line) in out.split('\n').enumerate() {
        let has_dev = line.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c));
        if has_dev {
            if idx > 0 {
                if !mp_batch.is_empty() {
                    mp_batch.push('\n');
                } else {
                    final_out.push('\n');
                }
            }
            mp_batch.push_str(line);
            if mp_batch.len() >= 3000 {
                flush_mp(&mut mp_batch, &mut final_out);
            }
        } else {
            flush_mp(&mut mp_batch, &mut final_out);
            if idx > 0 {
                final_out.push('\n');
            }
            final_out.push_str(line);
        }
    }
    flush_mp(&mut mp_batch, &mut final_out);
    final_out
}

pub fn fix_text(text: &str, source_script: &str) -> String {
    static RE_MULTI_DANDA: OnceLock<Regex> = OnceLock::new();
    static RE_BOLD_SUP: OnceLock<Regex> = OnceLock::new();
    static RE_S_AFTER_INDIC: OnceLock<Regex> = OnceLock::new();
    static RE_S_BEFORE_INDIC: OnceLock<Regex> = OnceLock::new();
    static RE_DIV: OnceLock<Regex> = OnceLock::new();
    static RE_BOLD_VISARGA: OnceLock<Regex> = OnceLock::new();
    static RE_BOLD_PARENS_HEADING: OnceLock<Regex> = OnceLock::new();
    static RE_AUDIO_ARCHIVE: OnceLock<Regex> = OnceLock::new();
    static RE_MULTI_NL: OnceLock<Regex> = OnceLock::new();

    let mut s = text.replace("\\|", "।");
    s = RE_MULTI_DANDA
        .get_or_init(|| Regex::new(r"।।+").unwrap())
        .replace_all(&s, "॥")
        .into_owned();
    if source_script == "devanagari" {
        s = s
            .replace('ळ', "ल")
            .replace(':', "ः")
            .replace('s', "ऽ")
            .replace('ॆ', "े")
            .replace('ॊ', "ो");
        s = fix_bad_anunaasikas(&s);
        s = fix_bad_visargas(&s);
        s = fix_bad_vyanjanaantas(&s);
    } else if source_script.starts_with("tamil") {
        s = s.replace("****", "");
        s = RE_BOLD_SUP
            .get_or_init(|| Regex::new(r"(?:\*{1,3}|_{1,2}|</?u>)+([²³⁴₂₃₄])(?:\*{1,3}|_{1,2}|</?u>)+").unwrap())
            .replace_all(&s, "$1")
            .replace("श्रिय:", "श्रियः")
            .replace("&nbsp;", "");
        // Replace avagraha `s`/`S` only when adjacent to Devanagari or Tamil letters (preserve English words like `contrast`).
        s = RE_S_AFTER_INDIC
            .get_or_init(|| Regex::new(r"([\u{0900}-\u{097F}\u{0B80}-\u{0BFF}])[sS]+").unwrap())
            .replace_all(&s, "${1}ऽ")
            .into_owned();
        s = RE_S_BEFORE_INDIC
            .get_or_init(|| Regex::new(r"[sS]+([\u{0900}-\u{097F}\u{0B80}-\u{0BFF}])").unwrap())
            .replace_all(&s, "ऽ${1}")
            .into_owned();
        s = transliterate_tamil_runs_manipravala(&s);
    }
    s = RE_DIV
        .get_or_init(|| Regex::new(r"</?div[^>]*>").unwrap())
        .replace_all(&s, "")
        .into_owned();
    s = RE_BOLD_VISARGA
        .get_or_init(|| Regex::new(r"\*\*ः").unwrap())
        .replace_all(&s, "ः**")
        .into_owned();
    s = RE_BOLD_PARENS_HEADING
        .get_or_init(|| Regex::new(r"(?m)^\*\*\(([^\n]+?)\)\*\*$").unwrap())
        .replace_all(&s, "## $1")
        .into_owned();
    s = space_helper::fix_markup(&s);
    s = RE_AUDIO_ARCHIVE
        .get_or_init(|| Regex::new(r"\n[^\n]+Audio Archive[^\n]+\n").unwrap())
        .replace_all(&s, "")
        .into_owned();
    RE_MULTI_NL
        .get_or_init(|| Regex::new(r"\n{3,}").unwrap())
        .replace_all(&s, "\n\n")
        .into_owned()
}

pub fn get_text(url: &str, source_script: &str) -> Result<(String, String), String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let tsel = Selector::parse("h1.elementor-heading-title").unwrap();
    let title = doc
        .select(&tsel)
        .next()
        .map(|e| fix_text(&e.text().collect::<Vec<_>>().join(""), source_script))
        .ok_or_else(|| format!("Can't grok title for {url}"))?;
    let csel = Selector::parse(".elementor-widget-theme-post-content .elementor-widget-container").unwrap();
    let c_html = doc
        .select(&csel)
        .next()
        .map(|e| e.html())
        .unwrap_or_default();
    let md = get_md_with_pandoc(&c_html, Some("html"), None)?;
    Ok((title, fix_text(md.trim(), source_script)))
}

pub fn dump_text(
    url: &str,
    dest_path: &Path,
    source_script: &str,
    overwrite: bool,
    dry_run: bool,
) -> Result<(), String> {
    if dest_path.exists() && !overwrite {
        return Ok(());
    }
    let (title, content) = get_text(url, source_script)?;
    let full_content = format!("Source: [TW]({url})\n\n{content}");
    let mut meta = Metadata::new();
    meta.insert("title".to_string(), Value::String(title));
    let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    mf.dump_to_file(&meta, &full_content, dry_run, false)
        .map_err(|e| e.to_string())
}

pub fn dump_series(
    url: &str,
    dest_path: &Path,
    start_index: Option<usize>,
    end_index: Option<usize>,
    source_script: &str,
    overwrite: bool,
) -> Result<(), String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let sel = Selector::parse(".related-posts-meghamala a").unwrap();
    let starts_num = Regex::new(r"^\d+").unwrap();
    for (idx0, a) in doc.select(&sel).enumerate() {
        let index = idx0 + 1;
        if start_index.is_some_and(|s| index < s) || end_index.is_some_and(|e| index > e) {
            continue;
        }
        let ltxt: String = a.text().collect();
        let mut fname = format!(
            "{}.md",
            get_storage_name(ltxt.trim(), Some(source_script), Some(20), "", false)
                .unwrap_or_else(|_| format!("{index:02}"))
        );
        if !starts_num.is_match(&fname) {
            fname = format!("{index:02}b_{fname}");
        }
        fname = fname.replace("_.", ".");
        if let Some(href) = a.value().attr("href") {
            dump_text(href, &dest_path.join(fname), source_script, overwrite, false)?;
        }
    }
    if let Some(p) = dest_path.parent() {
        let _ = arrangement::fix_index_files(
            &p.to_string_lossy(),
            FrontmatterType::Toml,
            None,
            false,
            false,
        );
    }
    Ok(())
}

#[derive(Deserialize)]
struct WpRendered {
    rendered: String,
}

#[derive(Deserialize)]
struct WpPost {
    id: u64,
    slug: String,
    link: String,
    title: WpRendered,
    categories: Vec<u64>,
    content: WpRendered,
}

#[derive(Deserialize)]
struct WpPostsFile {
    meghamala: Vec<WpPost>,
    #[serde(default)]
    uncategorized: Vec<WpPost>,
}

#[derive(Deserialize)]
struct WpCat {
    id: u64,
    slug: String,
    parent: u64,
}

#[derive(Deserialize)]
struct WpCatFile {
    categories: Vec<WpCat>,
}

#[derive(Serialize)]
pub struct PostMatchInfo {
    pub id: u64,
    pub title: String,
    pub slug: String,
    pub link: String,
    pub text_len: usize,
    pub script: String,
    pub cat_paths: Vec<String>,
    pub matched_file: Option<String>,
    pub match_score: usize,
}

#[derive(Serialize)]
pub struct BucketMatchSummary {
    pub bucket: String,
    pub total: usize,
    pub non_empty: usize,
    pub matched: usize,
    pub top_dirs: Vec<(String, usize)>,
    pub unmatched_posts: Vec<PostMatchInfo>,
    pub matched_posts: Vec<PostMatchInfo>,
}

fn strip_html_fast(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    let mut prev_space = true;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            c if !in_tag => {
                if c.is_whitespace() {
                    if !prev_space {
                        out.push(' ');
                        prev_space = true;
                    }
                } else {
                    out.push(c);
                    prev_space = false;
                }
            }
            _ => {}
        }
    }
    html_escape::decode_html_entities(&out).into_owned()
}

fn extract_indic_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        let is_indic = ('\u{0900}'..='\u{097F}').contains(&ch)
            || ('\u{0B80}'..='\u{0BFF}').contains(&ch);
        if is_indic {
            let norm = match ch {
                'ं' | 'ँ' => 'म',
                'ऱ' => 'र',
                'ऩ' => 'न',
                _ => ch,
            };
            cur.push(norm);
        } else if !cur.is_empty() {
            if cur.chars().count() >= 3 {
                words.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.chars().count() >= 3 {
        words.push(cur);
    }
    words
}

fn detect_script_label(txt: &str) -> String {
    let mut deva = 0usize;
    let mut tamil = 0usize;
    let mut lat = 0usize;
    for ch in txt.chars().take(4000) {
        if ('\u{0900}'..='\u{097F}').contains(&ch) {
            deva += 1;
        } else if ('\u{0B80}'..='\u{0BFF}').contains(&ch) {
            tamil += 1;
        } else if ch.is_ascii_alphabetic() {
            lat += 1;
        }
    }
    if tamil > deva && tamil > lat / 2 {
        "tamil".to_string()
    } else if deva >= lat / 3 {
        "devanagari".to_string()
    } else {
        "english".to_string()
    }
}

fn cat_path(cid: u64, by_id: &HashMap<u64, &WpCat>) -> String {
    let mut parts = Vec::new();
    let mut cur = cid;
    let mut guard = 0;
    while cur != 0 && guard < 20 {
        guard += 1;
        if let Some(c) = by_id.get(&cur) {
            parts.push(c.slug.as_str());
            cur = c.parent;
        } else {
            break;
        }
    }
    parts.reverse();
    parts.join("/")
}

fn work_bucket(cp: &str) -> String {
    let mut parts: Vec<&str> = cp.split('/').collect();
    if parts.first() == Some(&"publications") {
        parts.remove(0);
    }
    if parts.first() == Some(&"meghamala") {
        parts.remove(0);
    }
    if parts.is_empty() {
        return cp.to_string();
    }
    if matches!(
        parts[0],
        "brahma-sutras"
            | "bhagavad-visayam"
            | "puranas"
            | "divya-prabhandham"
            | "srimad-ramayanam"
            | "rahasysa-granthas"
            | "smrithi"
    ) {
        if parts[0] == "divya-prabhandham"
            && parts.len() >= 3
            && matches!(
                parts[1],
                "iyarpa-divya-prabhandham" | "mudalayiram-divya-prabhandham" | "periya-thirumozhi-content"
            )
        {
            return parts[..3].join("/");
        }
        return parts[..2.min(parts.len())].join("/");
    }
    if parts[0] == "stotras" {
        return parts[..3.min(parts.len())].join("/");
    }
    parts[..2.min(parts.len())].join("/")
}

pub fn match_catalog_against_vishvasa(
    catalog_json: &Path,
    posts_json: &Path,
    vishvasa_root: &Path,
) -> Result<Vec<BucketMatchSummary>, String> {
    let cat_raw = fs::read_to_string(catalog_json).map_err(|e| e.to_string())?;
    let cat_file: WpCatFile = serde_json::from_str(&cat_raw).map_err(|e| e.to_string())?;
    let posts_raw = fs::read_to_string(posts_json).map_err(|e| e.to_string())?;
    let posts_file: WpPostsFile = serde_json::from_str(&posts_raw).map_err(|e| e.to_string())?;

    let by_id: HashMap<u64, &WpCat> = cat_file.categories.iter().map(|c| (c.id, c)).collect();

    let repos = [
        "rAmAnujIyam",
        "AgamaH_vaiShNavaH",
        "AgamaH_brAhmaH",
        "purANam_vaiShNavam",
        "rAmAyaNam",
        "mahAbhAratam",
        "vedAH_Rk",
        "vedAH_sAma",
        "vedAH_yajuH",
        "vedAH",
        "kalpAntaram",
        "jyotiSham",
        "kAvyam",
        "mImAMsA",
    ];

    let mut md_paths: Vec<PathBuf> = Vec::new();
    for repo in repos {
        for sub in ["content", "static"] {
            let base = vishvasa_root.join(repo).join(sub);
            if !base.is_dir() {
                continue;
            }
            for entry in WalkDir::new(&base)
                .into_iter()
                .filter_entry(|e| e.file_name().to_str() != Some(".git"))
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_file()
                    && entry.path().extension().and_then(|s| s.to_str()) == Some("md")
                {
                    md_paths.push(entry.into_path());
                }
            }
        }
    }

    let file_shingles: Vec<(String, Vec<(String, String)>)> = md_paths
        .par_iter()
        .filter_map(|p| {
            let rel = p
                .strip_prefix(vishvasa_root)
                .ok()?
                .to_string_lossy()
                .into_owned();
            let bytes = fs::read(p).ok()?;
            let slice = if bytes.len() > 24000 {
                let mut end = 24000;
                while end > 0 && std::str::from_utf8(&bytes[..end]).is_err() {
                    end -= 1;
                }
                &bytes[..end]
            } else {
                &bytes[..]
            };
            let txt = std::str::from_utf8(slice).ok()?;
            let words = extract_indic_words(txt);
            if words.len() < 2 {
                return Some((rel, Vec::new()));
            }
            let step = ((words.len() - 1) / 50).max(1);
            let mut sh = Vec::new();
            for i in (0..words.len() - 1).step_by(step) {
                sh.push((words[i].clone(), words[i + 1].clone()));
            }
            Some((rel, sh))
        })
        .collect();

    let mut inv: HashMap<(String, String), Vec<usize>> = HashMap::new();
    let mut rels: Vec<String> = Vec::with_capacity(file_shingles.len());
    for (idx, (rel, shs)) in file_shingles.into_iter().enumerate() {
        rels.push(rel);
        for sh in shs {
            inv.entry(sh).or_default().push(idx);
        }
    }

    let post_infos: Vec<(String, PostMatchInfo)> = posts_file
        .meghamala
        .par_iter()
        .map(|p| {
            let cpaths: Vec<String> = p
                .categories
                .iter()
                .filter(|cid| by_id.contains_key(cid))
                .map(|cid| cat_path(*cid, &by_id))
                .collect();
            let bucket = cpaths
                .first()
                .map(|cp| work_bucket(cp))
                .unwrap_or_else(|| "unknown".to_string());
            let txt = strip_html_fast(&p.content.rendered);
            let text_len = txt.chars().count();
            let script = detect_script_label(&txt);
            let title = html_escape::decode_html_entities(&p.title.rendered).into_owned();

            let mut matched_file = None;
            let mut match_score = 0usize;
            if text_len > 50 {
                let sample: String = txt.chars().take(6000).collect();
                let mut words = extract_indic_words(&sample);
                if script == "tamil" {
                    let tr = transliterate_tamil_runs_manipravala(&sample);
                    words.extend(extract_indic_words(&tr));
                }
                if words.len() >= 2 {
                    let mut hits: HashMap<usize, usize> = HashMap::new();
                    let step = ((words.len() - 1) / 80).max(1);
                    for i in (0..words.len() - 1).step_by(step) {
                        let sh = (words[i].clone(), words[i + 1].clone());
                        if let Some(fids) = inv.get(&sh) {
                            if fids.len() < 30 {
                                for &fid in fids {
                                    *hits.entry(fid).or_insert(0) += 1;
                                }
                            }
                        }
                    }
                    if let Some((&best_fid, &cnt)) = hits.iter().max_by_key(|&(_, c)| c) {
                        if cnt >= 2 {
                            matched_file = Some(rels[best_fid].clone());
                            match_score = cnt;
                        }
                    }
                }
            }
            (
                bucket,
                PostMatchInfo {
                    id: p.id,
                    title,
                    slug: p.slug.clone(),
                    link: p.link.clone(),
                    text_len,
                    script,
                    cat_paths: cpaths,
                    matched_file,
                    match_score,
                },
            )
        })
        .collect();

    let mut by_bucket: BTreeMap<String, Vec<PostMatchInfo>> = BTreeMap::new();
    for (b, info) in post_infos {
        by_bucket.entry(b).or_default().push(info);
    }

    let mut out = Vec::new();
    for (bucket, posts) in by_bucket {
        let total = posts.len();
        let mut non_empty = 0usize;
        let mut matched = 0usize;
        let mut dir_counts: HashMap<String, usize> = HashMap::new();
        let mut unmatched_posts = Vec::new();
        let mut matched_posts = Vec::new();
        for info in posts {
            if info.text_len > 50 {
                non_empty += 1;
            }
            if let Some(ref mf) = info.matched_file {
                matched += 1;
                let key = if total > 1 {
                    Path::new(mf)
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| mf.clone())
                } else {
                    mf.clone()
                };
                *dir_counts.entry(key).or_insert(0) += 1;
                matched_posts.push(info);
            } else if info.text_len > 50 {
                unmatched_posts.push(info);
            }
        }
        let mut top_dirs: Vec<(String, usize)> = dir_counts.into_iter().collect();
        top_dirs.sort_by(|a, b| b.1.cmp(&a.1));
        top_dirs.truncate(4);
        out.push(BucketMatchSummary {
            bucket,
            total,
            non_empty,
            matched,
            top_dirs,
            unmatched_posts,
            matched_posts,
        });
    }
    Ok(out)
}

#[derive(Deserialize)]
pub struct BatchDumpTarget {
    pub post_id: u64,
    pub dest: PathBuf,
    pub source_script: String,
    #[serde(default)]
    pub overwrite: bool,
    pub title_override: Option<String>,
}

pub fn dump_from_posts_json(
    posts_json: &Path,
    spec_json: &Path,
    dry_run: bool,
) -> Result<usize, String> {
    let posts_raw = fs::read_to_string(posts_json).map_err(|e| e.to_string())?;
    let posts_file: WpPostsFile = serde_json::from_str(&posts_raw).map_err(|e| e.to_string())?;
    let spec_raw = fs::read_to_string(spec_json).map_err(|e| e.to_string())?;
    let targets: Vec<BatchDumpTarget> = serde_json::from_str(&spec_raw).map_err(|e| e.to_string())?;

    let mut by_id: HashMap<u64, &WpPost> = HashMap::new();
    for p in posts_file.meghamala.iter().chain(posts_file.uncategorized.iter()) {
        by_id.insert(p.id, p);
    }

    let results: Vec<Result<Option<PathBuf>, String>> = targets
        .par_iter()
        .map(|t| {
            if t.dest.exists() && !t.overwrite {
                return Ok(None);
            }
            let p = by_id
                .get(&t.post_id)
                .ok_or_else(|| format!("Post id {} not found in {}", t.post_id, posts_json.display()))?;
            let raw_title = html_escape::decode_html_entities(&p.title.rendered).into_owned();
            let title = match &t.title_override {
                Some(ov) => ov.clone(),
                None => fix_text(&raw_title, &t.source_script),
            };
            let md = get_md_with_pandoc(&p.content.rendered, Some("html"), None)?;
            let fixed = fix_text(md.trim(), &t.source_script);
            let full_content = format!("Source: [TW]({})\n\n{}", p.link, fixed);
            if let Some(parent) = t.dest.parent() {
                if !dry_run {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let mut meta = Metadata::new();
            meta.insert("title".to_string(), Value::String(title));
            let mut mf = MdFile::new(t.dest.to_string_lossy().into_owned(), None);
            mf.dump_to_file(&meta, &full_content, dry_run, false)
                .map_err(|e| e.to_string())?;
            Ok(t.dest.parent().map(|pp| pp.to_path_buf()))
        })
        .collect();

    let mut parents: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    let mut dumped = 0usize;
    for r in results {
        if let Some(p) = r? {
            dumped += 1;
            parents.insert(p);
        }
    }
    if !dry_run {
        for p in parents {
            let _ = arrangement::fix_index_files(
                &p.to_string_lossy(),
                FrontmatterType::Toml,
                None,
                false,
                false,
            );
        }
    }
    Ok(dumped)
}

pub fn devanagarify_tamil_markdown_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut ta_batch = String::new();
    let flush_ta = |batch: &mut String, dst: &mut String| {
        if !batch.is_empty() {
            dst.push_str(&transliterate_tamil_runs_manipravala(batch));
            batch.clear();
        }
    };
    for (idx, line) in raw.split('\n').enumerate() {
        if line.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)) {
            if idx > 0 {
                if !ta_batch.is_empty() {
                    ta_batch.push('\n');
                } else {
                    out.push('\n');
                }
            }
            ta_batch.push_str(line);
            if ta_batch.len() >= 3000 {
                flush_ta(&mut ta_batch, &mut out);
            }
        } else {
            flush_ta(&mut ta_batch, &mut out);
            if idx > 0 {
                out.push('\n');
            }
            out.push_str(line);
        }
    }
    flush_ta(&mut ta_batch, &mut out);
    out
}

pub fn devanagarify_tamil_markdown_file(
    path: &Path,
    only_if_devanagari: bool,
    require_extraction_tools: bool,
    dry_run: bool,
) -> Result<bool, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let head: String = raw.chars().take(800).collect();
    if only_if_devanagari && !head.contains("unicode_script = \"devanagari\"") {
        return Ok(false);
    }
    if require_extraction_tools && !head.contains("text_extraction_tools =") {
        return Ok(false);
    }
    if !raw.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)) {
        return Ok(false);
    }
    let conv = devanagarify_tamil_markdown_text(&raw);
    if conv == raw {
        return Ok(false);
    }
    if !dry_run {
        fs::write(path, conv).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(true)
}

pub fn devanagarify_tamil_paths(
    paths: &[PathBuf],
    only_if_devanagari: bool,
    require_extraction_tools: bool,
    dry_run: bool,
) -> Result<(usize, usize), String> {
    let mut files = Vec::new();
    for p in paths {
        if p.is_file() {
            files.push(p.clone());
        } else if p.is_dir() {
            for ent in WalkDir::new(p)
                .into_iter()
                .filter_entry(|e| e.file_name().to_str() != Some(".git"))
                .filter_map(|e| e.ok())
            {
                if ent.file_type().is_file()
                    && ent.path().extension().and_then(|s| s.to_str()) == Some("md")
                {
                    files.push(ent.path().to_path_buf());
                }
            }
        } else {
            return Err(format!("Path not found: {}", p.display()));
        }
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .map_err(|e| e.to_string())?;
    let changed_flags: Vec<Result<bool, String>> = pool.install(|| {
        files
            .par_iter()
            .map(|f| {
                devanagarify_tamil_markdown_file(
                    f,
                    only_if_devanagari,
                    require_extraction_tools,
                    dry_run,
                )
            })
            .collect()
    });
    let mut changed = 0usize;
    for r in changed_flags {
        if r? {
            changed += 1;
        }
    }
    Ok((files.len(), changed))
}

#[cfg(test)]
mod devanagarify_tests {
    use super::*;

    #[test]
    fn test_devanagarify_tamil_markdown_text_preserves_sanskrit_and_toml() {
        let src = concat!(
            "+++\n",
            "title = \"திருவல்லிக்கேணி உபந்யாஸ மாலை (1962)\"\n",
            "author = \"பிரதிவாதிபயங்கரம் அண்ணங்கராசாரியர்\"\n",
            "unicode_script = \"devanagari\"\n",
            "text_extraction_tools = [\"drive 20261226\"]\n",
            "+++\n\n",
            "> **Source**: `vv-pdfs:a/b.pdf`.\n\n",
            "[[P1]]\n\n",
            "श्रीमते रामानुजाय नमः।\n",
            "திருப்பாவையும் திவ்ய தேசங்களும் பரிமௗம்.\n",
        );
        let out = devanagarify_tamil_markdown_text(src);
        assert!(out.contains("unicode_script = \"devanagari\""));
        assert!(out.contains("text_extraction_tools = [\"drive 20261226\"]"));
        assert!(out.contains("> **Source**: `vv-pdfs:a/b.pdf`."));
        assert!(out.contains("[[P1]]"));
        assert!(out.contains("श्रीमते रामानुजाय नमः।"));
        assert!(!out.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c)));
    }
}
