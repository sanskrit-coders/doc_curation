//! Scraper, Colab OCR batch stager, and Markdown exporter for the Adhyātmaprakāśa
//! monthly magazine archive (`http://www.adhyatmaprakasha.org/php/volumes.php`).

use crate::pdf::ocr::chitrapathak_ocr;
use crate::remote_jobs::ColabBatch;
use crate::sanskrit::fixer::kannada_to_devanagari_text;
use md_curation::content_processor::ocr_helper::{clean_raw_ocr_for_ingest, RawOcrIngestCleanOptions};
use rayon::prelude::*;
use regex::Regex;
use reqwest::blocking::Client;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use url::Url;

pub const BASE_PHP_URL: &str = "http://www.adhyatmaprakasha.org/php/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArticleEntry {
    pub title: String,
    pub author: String,
    pub page: String,
    pub page_num: Option<u32>,
    pub year: String,
    pub month: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MagazineIssue {
    pub volume: String,
    pub issue: String,
    pub label: String,
    pub year: String,
    pub month: String,
    pub big_image_url: String,
    pub img_url: String,
    pub imglist: Vec<String>,
    pub page_urls: Vec<String>,
    pub articles: Vec<ArticleEntry>,
    #[serde(default)]
    pub fetch_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MagazineVolume {
    pub volume: String,
    pub label: String,
    pub year_range: String,
    pub issues: Vec<MagazineIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MagazineManifest {
    pub crawled_at: String,
    pub volumes: Vec<MagazineVolume>,
}

#[derive(Debug, Deserialize)]
struct BookReaderJson {
    #[serde(default)]
    imglist: Vec<String>,
    #[serde(default, rename = "bigImageUrl")]
    big_image_url: String,
    #[serde(default)]
    imgurl: String,
}

fn fetch_with_retry(client: &Client, url: &str) -> Result<String, String> {
    let mut last_err = String::new();
    for attempt in 0..4 {
        match client.get(url).send() {
            Ok(resp) if resp.status().is_success() => {
                return resp.text().map_err(|e| e.to_string());
            }
            Ok(resp) => {
                last_err = format!("HTTP {} for {url}", resp.status());
            }
            Err(e) => {
                last_err = format!("{e} for {url}");
            }
        }
        std::thread::sleep(Duration::from_millis(400 * (attempt + 1)));
    }
    Err(last_err)
}

fn query_param(url_str: &str, key: &str) -> Option<String> {
    let base = Url::parse(BASE_PHP_URL).ok()?;
    let full = base.join(url_str).ok()?;
    full.query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

fn clean_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parse `(volume, year_range, label)` tuples from `volumes.php`.
pub fn parse_volumes_html(html: &str) -> Vec<(String, String, String)> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("a[href]").unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for a in doc.select(&sel) {
        let Some(href) = a.value().attr("href") else { continue };
        if !href.contains("issue.php") {
            continue;
        }
        let Some(vol) = query_param(href, "vol") else { continue };
        if !seen.insert(vol.clone()) {
            continue;
        }
        let year = query_param(href, "year").unwrap_or_default();
        let label = clean_ws(&a.text().collect::<String>());
        out.push((vol, year, label));
    }
    out
}

/// Parse `(issue, label)` tuples from `issue.php?vol=...`.
pub fn parse_issue_list_html(html: &str) -> Vec<(String, String)> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("a[href]").unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for a in doc.select(&sel) {
        let Some(href) = a.value().attr("href") else { continue };
        if !href.contains("toc.php") {
            continue;
        }
        let Some(iss) = query_param(href, "issue") else { continue };
        if !seen.insert(iss.clone()) {
            continue;
        }
        let label = clean_ws(&a.text().collect::<String>());
        out.push((iss, label));
    }
    out
}

/// Parse article entries from `toc.php?vol=...&issue=...`.
pub fn parse_toc_html(html: &str) -> Vec<ArticleEntry> {
    let doc = Html::parse_document(html);
    let li_sel = Selector::parse("ul.dot li").unwrap();
    let a_sel = Selector::parse("a[href]").unwrap();
    let mut out = Vec::new();
    for li in doc.select(&li_sel) {
        let mut title = String::new();
        let mut page = String::new();
        let mut year = String::new();
        let mut month = String::new();
        let mut author = String::new();
        for a in li.select(&a_sel) {
            let Some(href) = a.value().attr("href") else { continue };
            let txt = clean_ws(&a.text().collect::<String>());
            if href.contains("magazineReader.php") {
                title = txt;
                page = query_param(href, "page").unwrap_or_default();
                year = query_param(href, "year").unwrap_or_default();
                month = query_param(href, "month").unwrap_or_default();
            } else if href.contains("auth_magazine.php") {
                author = txt;
            }
        }
        if !title.is_empty() {
            let page_num = page.trim_start_matches('0').parse::<u32>().ok().or_else(|| {
                if page == "0000" { Some(0) } else { None }
            });
            out.push(ArticleEntry {
                title,
                author,
                page,
                page_num,
                year,
                month,
            });
        }
    }
    out
}

/// Extract `var book = {...};` JSON metadata from `magazineReader.php`.
pub fn parse_book_reader_json(html: &str) -> Result<(String, String, Vec<String>), String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?s)var\s+book\s*=\s*(\{.*?\})\s*;").unwrap());
    let caps = re
        .captures(html)
        .ok_or_else(|| "Could not find `var book = {...};` in magazineReader.php".to_string())?;
    let raw_json = caps.get(1).unwrap().as_str();
    let parsed: BookReaderJson = serde_json::from_str(raw_json)
        .map_err(|e| format!("Failed parsing book JSON: {e}"))?;
    Ok((parsed.big_image_url, parsed.imgurl, parsed.imglist))
}

/// Resolve `big_image_url` (or `img_url`) + `imglist` into absolute page image URLs.
pub fn resolve_page_image_urls(
    big_image_url: &str,
    img_url: &str,
    imglist: &[String],
) -> Result<Vec<String>, String> {
    let base = Url::parse(BASE_PHP_URL).map_err(|e| e.to_string())?;
    let rel_dir = if !big_image_url.trim().is_empty() {
        big_image_url.trim()
    } else {
        img_url.trim()
    };
    let dir_slash = if rel_dir.ends_with('/') {
        rel_dir.to_string()
    } else {
        format!("{rel_dir}/")
    };
    let dir_url = base.join(&dir_slash).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(imglist.len());
    for img in imglist {
        let u = dir_url.join(img.trim()).map_err(|e| e.to_string())?;
        out.push(u.to_string());
    }
    Ok(out)
}

/// Parse volume range spec like `"1-5,10"` into a set of numeric volume IDs.
pub fn parse_volume_filter(spec: Option<&str>) -> Vec<u32> {
    crate::pdf::ocr::chitrapathak_ocr::parse_pages_arg(spec)
        .into_iter()
        .filter(|&v| v > 0)
        .map(|v| v as u32)
        .collect()
}

/// Crawl `volumes.php` -> `issue.php` -> `toc.php` + `magazineReader.php` into a JSON manifest.
pub fn crawl_manifest(
    out_path: &Path,
    vol_start: Option<u32>,
    vol_end: Option<u32>,
    workers: usize,
) -> Result<MagazineManifest, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("doc-curation/0.1")
        .build()
        .map_err(|e| e.to_string())?;

    let mut manifest: MagazineManifest = if out_path.is_file() {
        let raw = fs::read_to_string(out_path).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        MagazineManifest::default()
    };

    let existing_vols: BTreeMap<String, MagazineVolume> = manifest
        .volumes
        .iter()
        .map(|v| (v.volume.clone(), v.clone()))
        .collect();

    let volumes_html = fetch_with_retry(&client, &format!("{BASE_PHP_URL}volumes.php"))?;
    let all_vols = parse_volumes_html(&volumes_html);
    let mut vol_map = existing_vols;

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers.clamp(1, 8))
        .build()
        .map_err(|e| e.to_string())?;

    for (vol_id, year_range, vol_label) in all_vols {
        let vnum = vol_id.trim_start_matches('0').parse::<u32>().unwrap_or(0);
        if let Some(lo) = vol_start {
            if vnum < lo {
                continue;
            }
        }
        if let Some(hi) = vol_end {
            if vnum > hi {
                continue;
            }
        }
        if let Some(existing) = vol_map.get(&vol_id) {
            if !existing.issues.is_empty()
                && existing
                    .issues
                    .iter()
                    .all(|i| !i.page_urls.is_empty() || i.fetch_error.is_some())
            {
                continue;
            }
        }

        let issue_url = format!("{BASE_PHP_URL}issue.php?vol={vol_id}&year={year_range}");
        let issue_html = fetch_with_retry(&client, &issue_url)?;
        let issue_list = parse_issue_list_html(&issue_html);

        let fetched_issues: Result<Vec<MagazineIssue>, String> = pool.install(|| {
            issue_list
                .into_par_iter()
                .map(|(iss_id, iss_label)| {
                    let toc_url = format!("{BASE_PHP_URL}toc.php?vol={vol_id}&issue={iss_id}");
                    let mr_url = format!(
                        "{BASE_PHP_URL}magazineReader.php?volume={vol_id}&issue={iss_id}"
                    );
                    let toc_html = fetch_with_retry(&client, &toc_url)?;
                    let articles = parse_toc_html(&toc_html);
                    let year = articles.first().map(|a| a.year.clone()).unwrap_or_default();
                    let month = articles.first().map(|a| a.month.clone()).unwrap_or_default();
                    match fetch_with_retry(&client, &mr_url)
                        .and_then(|mr_html| parse_book_reader_json(&mr_html))
                        .and_then(|(big_img_url, img_url, imglist)| {
                            let page_urls =
                                resolve_page_image_urls(&big_img_url, &img_url, &imglist)?;
                            Ok((big_img_url, img_url, imglist, page_urls))
                        }) {
                        Ok((big_img_url, img_url, imglist, page_urls)) => Ok(MagazineIssue {
                            volume: vol_id.clone(),
                            issue: iss_id,
                            label: iss_label,
                            year,
                            month,
                            big_image_url: big_img_url,
                            img_url,
                            imglist,
                            page_urls,
                            articles,
                            fetch_error: None,
                        }),
                        Err(e) => {
                            eprintln!(
                                "[adhyatmaprakasha] WARN skipping reader for vol {vol_id} issue {iss_id}: {e}"
                            );
                            Ok(MagazineIssue {
                                volume: vol_id.clone(),
                                issue: iss_id,
                                label: iss_label,
                                year,
                                month,
                                big_image_url: String::new(),
                                img_url: String::new(),
                                imglist: Vec::new(),
                                page_urls: Vec::new(),
                                articles,
                                fetch_error: Some(e),
                            })
                        }
                    }
                })
                .collect()
        });

        let issues = fetched_issues?;
        eprintln!(
            "[adhyatmaprakasha] crawled vol {vol_id} ({year_range}): {} issues",
            issues.len()
        );
        vol_map.insert(
            vol_id.clone(),
            MagazineVolume {
                volume: vol_id,
                label: vol_label,
                year_range,
                issues,
            },
        );

        // Save incrementally per volume so long crawls are resumable.
        manifest.crawled_at = chrono::Utc::now().to_rfc3339();
        manifest.volumes = vol_map.values().cloned().collect();
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = out_path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&manifest).unwrap())
            .map_err(|e| e.to_string())?;
        fs::rename(&tmp, out_path).map_err(|e| e.to_string())?;
    }

    Ok(manifest)
}

/// Stage a URL-backed Chitrapathak-2 Colab batch (`image_url` items — zero local image downloads).
pub fn stage_colab_batch(
    manifest_path: &Path,
    volumes_spec: Option<&str>,
    issues_spec: Option<&str>,
    staging_dir: &Path,
    batch_name: Option<&str>,
    drive_upload: bool,
    google_key: Option<&str>,
) -> Result<ColabBatch, String> {
    let raw = fs::read_to_string(manifest_path).map_err(|e| e.to_string())?;
    let manifest: MagazineManifest = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let wanted_vols: std::collections::HashSet<u32> =
        parse_volume_filter(volumes_spec).into_iter().collect();
    let wanted_issues: std::collections::HashSet<u32> =
        parse_volume_filter(issues_spec).into_iter().collect();

    let mut items = Vec::new();
    for vol in &manifest.volumes {
        let vnum = vol.volume.trim_start_matches('0').parse::<u32>().unwrap_or(0);
        if !wanted_vols.is_empty() && !wanted_vols.contains(&vnum) {
            continue;
        }
        for iss in &vol.issues {
            let inum = iss.issue.trim_start_matches('0').parse::<u32>().unwrap_or(0);
            if !wanted_issues.is_empty() && !wanted_issues.contains(&inum) {
                continue;
            }
            for (idx, (fname, url)) in iss.imglist.iter().zip(iss.page_urls.iter()).enumerate() {
                let stem = fname.trim_end_matches(".jpg").trim_end_matches(".JPG");
                let page_no: u32 = stem
                    .trim_start_matches('0')
                    .parse::<u32>()
                    .unwrap_or(idx as u32 + 1);
                let page_id = format!("v{}_i{}_p{stem}", vol.volume, iss.issue);
                items.push(serde_json::json!({
                    "page_id": page_id,
                    "doc_id": format!("v{}_i{}", vol.volume, iss.issue),
                    "volume": vol.volume,
                    "issue": iss.issue,
                    "page": page_no,
                    "filename": fname,
                    "image_url": url,
                }));
            }
        }
    }

    if items.is_empty() {
        return Err("No pages matched the requested volume selection".to_string());
    }

    fs::create_dir_all(staging_dir).map_err(|e| e.to_string())?;
    let ocr_manifest = serde_json::json!({
        "model_id": chitrapathak_ocr::DEFAULT_CHITRAPATHAK_MODEL,
        "prompt": chitrapathak_ocr::DEFAULT_PROMPT,
        "max_pixels": chitrapathak_ocr::DEFAULT_MAX_PIXELS,
        "max_new_tokens": chitrapathak_ocr::DEFAULT_MAX_NEW_TOKENS,
        "items": items,
    });
    fs::write(
        staging_dir.join("manifest.json"),
        serde_json::to_string_pretty(&ocr_manifest).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    chitrapathak_ocr::prepare_colab_batch(staging_dir, batch_name, drive_upload, google_key)
}

fn build_issue_markdown(
    vol: &MagazineVolume,
    iss: &MagazineIssue,
    pages: &[(u32, String, String)],
) -> String {
    let title_kn = if iss.year.is_empty() {
        format!("ಸಂಪುಟ {} — {}", vol.volume, iss.label)
    } else {
        format!("ಸಂಪುಟ {} — {} ({} {})", vol.volume, iss.label, iss.month, iss.year)
    };
    let title_deva = kannada_to_devanagari_text(&title_kn);

    // Map page_num -> articles starting on that page.
    let mut toc_by_page: BTreeMap<u32, Vec<&ArticleEntry>> = BTreeMap::new();
    for art in &iss.articles {
        if let Some(pno) = art.page_num {
            toc_by_page.entry(pno).or_default().push(art);
        }
    }

    let mut body_parts = Vec::new();
    if !iss.articles.is_empty() {
        let mut toc_lines = vec!["## विषयानुक्रमणिका".to_string()];
        for art in &iss.articles {
            let t_deva = kannada_to_devanagari_text(&art.title);
            let a_deva = if art.author.is_empty() {
                String::new()
            } else {
                format!(" — {}", kannada_to_devanagari_text(&art.author))
            };
            let p_tag = if art.page.is_empty() {
                String::new()
            } else {
                format!(" (पृ. {})", art.page)
            };
            toc_lines.push(format!("- {t_deva}{a_deva}{p_tag}"));
        }
        body_parts.push(toc_lines.join("\n"));
    }

    let clean_opts = RawOcrIngestCleanOptions::default();
    for (pno, raw_stem, raw_text) in pages {
        if let Some(arts) = toc_by_page.get(pno) {
            for art in arts {
                let h = kannada_to_devanagari_text(&art.title);
                if art.author.is_empty() {
                    body_parts.push(format!("## {h}"));
                } else {
                    let au = kannada_to_devanagari_text(&art.author);
                    body_parts.push(format!("## {h}\n\n*{au}*"));
                }
            }
        }
        let deva = kannada_to_devanagari_text(raw_text);
        let cleaned = clean_raw_ocr_for_ingest(&deva, &clean_opts);
        let trimmed = cleaned.trim();
        if !trimmed.is_empty() {
            body_parts.push(format!("[[P{raw_stem}]]\n\n{trimmed}"));
        }
    }

    let src_url = format!(
        "{BASE_PHP_URL}toc.php?vol={}&issue={}",
        vol.volume, iss.issue
    );
    format!(
        "+++\ntitle = \"{}\"\nunicode_script = \"devanagari\"\n+++\n> **Source**: [Adhyātmaprakāśa Patrikā (Vol. {}, Issue {})]({src_url})\n\n<details><summary>TODO: Pending</summary>\n\nPaid-LLM proofreading pending (do not treat as fully proofread).\n\n- Done: Remote Chitrapathak-2 VLM OCR + Kannada→Devanāgarī transliteration + deterministic cleanup only (unhyphenated; no proofreader stamp).\n- Pending (paid/human): Kannada+Sanskrit proofread and article boundary refinements.\n\nRemove this block only when the pending pass is completed.\n</details>\n\n{}\n",
        title_deva.replace('"', "\\\""),
        vol.volume,
        iss.issue,
        body_parts.join("\n\n")
    )
}

/// Export Chitrapathak-2 OCR results (`.jsonl` or `_results.zip`) to Hugo Markdown tree.
pub fn export_markdown(
    manifest_path: &Path,
    results_path: &Path,
    dest_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let raw_mf = fs::read_to_string(manifest_path).map_err(|e| e.to_string())?;
    let manifest: MagazineManifest = serde_json::from_str(&raw_mf).map_err(|e| e.to_string())?;

    let rows = if results_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
    {
        chitrapathak_ocr::load_colab_results_zip(results_path, None)?
    } else {
        chitrapathak_ocr::load_chitrapathak_ocr_results(results_path)?
    };

    // Group by (vol, issue) -> Vec<(page_num, raw_stem, clean_text)>
    static PID_RE: OnceLock<Regex> = OnceLock::new();
    let pid_re = PID_RE.get_or_init(|| Regex::new(r"^v([^_]+)_i([^_]+)_p(.+)$").unwrap());
    let mut grouped: HashMap<(String, String), Vec<(u32, String, String)>> = HashMap::new();
    for r in rows {
        if r["status"].as_str() != Some("ok") {
            continue;
        }
        let Some(pid) = r["page_id"].as_str() else { continue };
        let Some(caps) = pid_re.captures(pid) else { continue };
        let vol = caps[1].to_string();
        let iss = caps[2].to_string();
        let stem = caps[3].to_string();
        let pno = r["page"]
            .as_u64()
            .map(|n| n as u32)
            .unwrap_or_else(|| stem.trim_start_matches('0').parse().unwrap_or(0));
        let txt = r["clean_text"]
            .as_str()
            .or_else(|| r["text"].as_str())
            .unwrap_or("")
            .to_string();
        grouped.entry((vol, iss)).or_default().push((pno, stem, txt));
    }

    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let root_idx = dest_dir.join("_index.md");
    if !root_idx.exists() {
        fs::write(
            &root_idx,
            "+++\ntitle = \"+अध्यात्मप्रकाश-पत्रिका\"\nunicode_script = \"devanagari\"\n+++\n",
        )
        .map_err(|e| e.to_string())?;
    }

    let mut written = Vec::new();
    for vol in &manifest.volumes {
        let mut vol_written = false;
        let vol_dir = dest_dir.join(&vol.volume);
        for iss in &vol.issues {
            let Some(pages) = grouped.get_mut(&(vol.volume.clone(), iss.issue.clone())) else {
                continue;
            };
            pages.sort_by_key(|(pno, stem, _)| (*pno, stem.clone()));
            fs::create_dir_all(&vol_dir).map_err(|e| e.to_string())?;
            let md = build_issue_markdown(vol, iss, pages);
            let out_fp = vol_dir.join(format!("{}.md", iss.issue));
            fs::write(&out_fp, md).map_err(|e| e.to_string())?;
            written.push(out_fp);
            vol_written = true;
        }
        if vol_written {
            let v_idx = vol_dir.join("_index.md");
            if !v_idx.exists() {
                let v_title = kannada_to_devanagari_text(&format!("+{}", vol.label));
                fs::write(
                    &v_idx,
                    format!(
                        "+++\ntitle = \"{}\"\nunicode_script = \"devanagari\"\n+++\n",
                        v_title.replace('"', "\\\"")
                    ),
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }

    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_volumes_and_issues_and_toc() {
        let vol_html = r#"
        <a href="issue.php?vol=001&year=1923-24">ಸಂಪುಟ 1 (1923-24)</a>
        <a href="issue.php?vol=092&year=2022-23">ಸಂಪುಟ 92 (2022-23)</a>
        "#;
        let vols = parse_volumes_html(vol_html);
        assert_eq!(vols.len(), 2);
        assert_eq!(vols[0].0, "001");
        assert_eq!(vols[0].1, "1923-24");

        let iss_html = r#"
        <a href="toc.php?vol=092&issue=01">ಸಂಚಿಕೆ 1 (ಸೆಪ್ಟೆಂಬರ್)pp. 3-34</a>
        "#;
        let iss = parse_issue_list_html(iss_html);
        assert_eq!(iss, vec![("01".to_string(), "ಸಂಚಿಕೆ 1 (ಸೆಪ್ಟೆಂಬರ್)pp. 3-34".to_string())]);

        let toc_html = r#"
        <ul class="dot">
          <li><span class="sub_titlespan"><a href="magazineReader.php?volume=092&amp;issue=01&amp;page=0003&amp;year=2022&amp;month=ಸೆಪ್ಟೆಂಬರ್">ಪ್ರಾರ್ಥನೆ</a></span></li>
          <li><span class="sub_titlespan"><a href="magazineReader.php?volume=092&amp;issue=01&amp;page=0006&amp;year=2022&amp;month=ಸೆಪ್ಟೆಂಬರ್">ಬಾಹ್ಯಶೌಚ</a></span>
              <span class="magazine_author"><a href="auth_magazine.php?authid=11243">ಶ್ರೀ ಸಚ್ಚಿದಾನಂದೇಂದ್ರರು</a></span></li>
        </ul>"#;
        let arts = parse_toc_html(toc_html);
        assert_eq!(arts.len(), 2);
        assert_eq!(arts[0].page_num, Some(3));
        assert_eq!(arts[1].author, "ಶ್ರೀ ಸಚ್ಚಿದಾನಂದೇಂದ್ರರು");
    }

    #[test]
    fn test_parse_book_reader_and_resolve_urls() {
        let mr = r#"<script>var book = {"imglist":["0001.jpg","0002.jpg"],"Title":"Test","imgurl":"..\/..\/..\/Volumes\/magazine\/092\/01\/jpg\/2\/","bigImageUrl":"..\/..\/..\/Volumes\/magazine\/092\/01\/jpg\/1"};</script>"#;
        let (big, small, imgs) = parse_book_reader_json(mr).unwrap();
        assert_eq!(imgs, vec!["0001.jpg", "0002.jpg"]);
        let urls = resolve_page_image_urls(&big, &small, &imgs).unwrap();
        assert_eq!(
            urls,
            vec![
                "http://www.adhyatmaprakasha.org/Volumes/magazine/092/01/jpg/1/0001.jpg",
                "http://www.adhyatmaprakasha.org/Volumes/magazine/092/01/jpg/1/0002.jpg",
            ]
        );
    }

    #[test]
    fn test_build_issue_markdown() {
        let vol = MagazineVolume {
            volume: "092".into(),
            label: "ಸಂಪುಟ 92".into(),
            year_range: "2022-23".into(),
            issues: vec![],
        };
        let iss = MagazineIssue {
            volume: "092".into(),
            issue: "01".into(),
            label: "ಸಂಚಿಕೆ 1".into(),
            year: "2022".into(),
            month: "ಸೆಪ್ಟೆಂಬರ್".into(),
            big_image_url: "".into(),
            img_url: "".into(),
            imglist: vec!["0003.jpg".into()],
            page_urls: vec![],
            articles: vec![ArticleEntry {
                title: "ಪ್ರಾರ್ಥನೆ".into(),
                author: "".into(),
                page: "0003".into(),
                page_num: Some(3),
                year: "2022".into(),
                month: "ಸೆಪ್ಟೆಂಬರ್".into(),
            }],
            fetch_error: None,
        };
        let md = build_issue_markdown(&vol, &iss, &[(3, "0003".into(), "ಕನ್ನಡ ಪಠ್ಯ".into())]);
        assert!(md.contains("[[P0003]]"));
        assert!(md.contains("## प्रार्थनॆ"));
        assert!(md.contains("कन्नड पठ्य"));
        assert!(md.contains("TODO: Pending"));
    }
}
