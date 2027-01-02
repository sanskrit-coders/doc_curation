//! Reusable end-to-end deterministic OCR-to-Hugo-site ingest pipeline:
//! clean OCR text -> TOML frontmatter + source/TODO block -> optional Tamil/Kannada
//! Devanagarification -> `proofread_check` validation -> archive PDF/txt ->
//! Hugo audit + git commit/push + `map.tsv` catalog update & verification.

use crate::hugo_site::audit::{audit_catalog_site_paths, audit_markdown_tree};
use crate::hugo_site::catalog_tsv::TsvRow;
use crate::hugo_site::repo_ops::push_with_retry;
use crate::hugo_site::tsv_store;
use crate::hugo_site::{expanduser, SITE_BASE, VISHVASA_DIR};
use crate::llm::proofreader::guards::{clean_non_sanskrit_markdown, NonSanskritCleanConfig};
use crate::pdf::get_pdf_page_count;
use crate::sanskrit::fixer::{devanagarify_kannada_markdown_text, devanagarify_telugu_markdown_text};
use crate::sanskrit::proofread_check::check_markdown;
use crate::scraping::misc_sites::meghamaalaa::devanagarify_tamil_markdown_text;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_VV_ROOT: &str = "/media/vvasuki/vData/text/granthasangrahaH";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IngestBookSpec {
    #[serde(default)]
    pub ao_id: String,
    pub src_txt: PathBuf,
    #[serde(default)]
    pub src_pdf: Option<PathBuf>,
    pub vv_rel: String,
    pub site_rel: String,
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub pages: Option<usize>,
    #[serde(default)]
    pub script: Option<String>,
    #[serde(default)]
    pub extra_drop_regex: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct IngestOptions {
    pub repo_dir: PathBuf,
    pub vv_root: PathBuf,
    pub no_archive: bool,
    pub commit_label: String,
    pub pending_note: String,
    pub no_pending: bool,
    pub author_default: String,
    pub index_rel: Option<String>,
    pub index_title: Option<String>,
    pub index_author: Option<String>,
    pub devanagarify_tamil: bool,
    pub devanagarify_kannada: bool,
    pub devanagarify_telugu: bool,
    pub map_source: String,
    pub extraction_tool: String,
    pub extra_drop_regex: Option<String>,
    pub tsv_path: Option<PathBuf>,
    pub vishvasa_dir: String,
    pub push: bool,
    pub dry_run: bool,
}

impl Default for IngestOptions {
    fn default() -> Self {
        Self {
            repo_dir: PathBuf::new(),
            vv_root: PathBuf::from(DEFAULT_VV_ROOT),
            no_archive: false,
            commit_label: "ingest".to_string(),
            pending_note: "OCR proofreading pending.".to_string(),
            no_pending: false,
            author_default: String::new(),
            index_rel: None,
            index_title: None,
            index_author: None,
            devanagarify_tamil: false,
            devanagarify_kannada: false,
            devanagarify_telugu: false,
            map_source: "drive-ocr".to_string(),
            extraction_tool: "drive-ocr".to_string(),
            extra_drop_regex: None,
            tsv_path: None,
            vishvasa_dir: VISHVASA_DIR.to_string(),
            push: false,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestRenderedBook {
    pub ao_id: String,
    pub source_url: String,
    pub vv_rel: String,
    pub site_rel: String,
    pub pages: usize,
    pub chars: usize,
    pub tamil_chars_left: usize,
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestBookStatus {
    pub ao_id: String,
    pub site_rel: String,
    pub pages: usize,
    pub chars: usize,
    pub tamil_chars_left: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestBatchSummary {
    pub books: Vec<IngestBookStatus>,
    pub archived_pdfs: usize,
    pub content_commit: Option<String>,
    pub parent_commit: Option<String>,
    pub map_commit: Option<String>,
    pub dry_run: bool,
}

pub fn escape_toml_basic_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn render_ingested_markdown(
    raw_ocr: &str,
    spec: &IngestBookSpec,
    pages: usize,
    opts: &IngestOptions,
) -> Result<IngestRenderedBook, String> {
    let cfg = NonSanskritCleanConfig {
        skip_pages: true,
        strip_drive_ocr_artifacts: true,
        max_page: pages,
        extra_drop_regex: spec
            .extra_drop_regex
            .clone()
            .or_else(|| opts.extra_drop_regex.clone()),
        ..Default::default()
    };
    let cleaned = clean_non_sanskrit_markdown(raw_ocr, None, &cfg)?;
    let vv_key = format!("vv-pdfs:{}", spec.vv_rel);
    let ao_id = spec.ao_id.trim().to_string();
    let explicit_url = spec.source_url.as_deref().unwrap_or("").trim().to_string();
    let resolved_url = if !explicit_url.is_empty() {
        explicit_url
    } else if !ao_id.is_empty() {
        format!("https://archive.org/details/{ao_id}")
    } else {
        String::new()
    };

    let src_line = if !ao_id.is_empty() && resolved_url == format!("https://archive.org/details/{ao_id}") {
        format!(
            "> **Source**: `{vv_key}` ([archive.org `{ao_id}`]({resolved_url})).\n\n"
        )
    } else if !resolved_url.is_empty() {
        format!("> **Source**: `{vv_key}` (<{resolved_url}>).\n\n")
    } else {
        format!("> **Source**: `{vv_key}`.\n\n")
    };

    let pend = if opts.no_pending {
        String::new()
    } else {
        let ao_part = if !ao_id.is_empty() && resolved_url == format!("https://archive.org/details/{ao_id}") {
            format!("; [archive.org `{ao_id}`]({resolved_url})")
        } else if !resolved_url.is_empty() {
            format!("; <{resolved_url}>")
        } else {
            String::new()
        };
        let dev_note = if opts.devanagarify_tamil {
            " + Tamil->Devanāgarī transliteration"
        } else if opts.devanagarify_kannada {
            " + Kannada->Devanāgarī transliteration"
        } else if opts.devanagarify_telugu {
            " + Telugu->Devanāgarī transliteration"
        } else {
            ""
        };
        format!(
            "<details><summary>TODO: Pending</summary>\n\n\
            Paid-LLM proofreading pending (do not treat as fully proofread).\n\n\
            - Source: `{vv_key}` (`{pages}` pages{ao_part}).\n\
            - Done: OCR (`{tool}`) + deterministic cleanup{dev_note} (no paid proofreader stamp).\n\
            - Pending (paid/human): {note}\n\n\
            Remove this block only when the pending pass is completed.\n\
            </details>\n\n",
            tool = opts.extraction_tool,
            note = opts.pending_note,
        )
    };

    let translit_field = |s: &str| -> String {
        if opts.devanagarify_tamil {
            devanagarify_tamil_markdown_text(s)
        } else if opts.devanagarify_kannada {
            devanagarify_kannada_markdown_text(s).0
        } else if opts.devanagarify_telugu {
            devanagarify_telugu_markdown_text(s).0
        } else {
            s.to_string()
        }
    };

    let author_raw = spec
        .author
        .as_deref()
        .unwrap_or(&opts.author_default)
        .trim();
    let title_final = translit_field(&spec.title);
    let author_final = translit_field(author_raw);
    let script = spec.script.as_deref().unwrap_or_else(|| {
        if opts.devanagarify_tamil || opts.devanagarify_kannada || opts.devanagarify_telugu {
            "devanagari"
        } else {
            "latin"
        }
    });

    let mut fm = String::new();
    fm.push_str("+++\n");
    fm.push_str(&format!(
        "title = \"{}\"\n",
        escape_toml_basic_string(&title_final)
    ));
    if !author_final.is_empty() {
        fm.push_str(&format!(
            "author = \"{}\"\n",
            escape_toml_basic_string(&author_final)
        ));
    }
    fm.push_str(&format!(
        "unicode_script = \"{}\"\n",
        escape_toml_basic_string(script)
    ));
    if !opts.extraction_tool.trim().is_empty() {
        fm.push_str(&format!(
            "text_extraction_tools = [\"{}\"]\n",
            escape_toml_basic_string(opts.extraction_tool.trim())
        ));
    }
    fm.push_str("+++\n\n");

    let body_raw = format!("{src_line}{pend}{}", cleaned.text);
    let body_final = if opts.devanagarify_tamil {
        devanagarify_tamil_markdown_text(&body_raw)
    } else if opts.devanagarify_kannada {
        devanagarify_kannada_markdown_text(&body_raw).0
    } else if opts.devanagarify_telugu {
        devanagarify_telugu_markdown_text(&body_raw).0
    } else {
        body_raw
    };
    let final_md = format!("{fm}{body_final}");

    let tamil_chars_left = if opts.devanagarify_tamil {
        final_md
            .chars()
            .filter(|c| ('\u{0B80}'..='\u{0BFF}').contains(c))
            .count()
    } else {
        0
    };
    if tamil_chars_left > 0 {
        return Err(format!(
            "{}: {} Tamil characters remain after devanagarify_tamil",
            spec.site_rel, tamil_chars_left
        ));
    }
    if opts.devanagarify_telugu {
        let telugu_chars_left = final_md
            .chars()
            .filter(|c| ('\u{0C00}'..='\u{0C7F}').contains(c))
            .count();
        if telugu_chars_left > 0 {
            return Err(format!(
                "{}: {} Telugu characters remain after devanagarify_telugu",
                spec.site_rel, telugu_chars_left
            ));
        }
    }

    let issues = check_markdown(&final_md);
    if !issues.is_empty() {
        let preview = issues
            .iter()
            .take(5)
            .map(|i| format!("line {} [{}] {}", i.line, i.kind, i.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!(
            "{}: proofread-check found {} issue(s): {}",
            spec.site_rel,
            issues.len(),
            preview
        ));
    }

    Ok(IngestRenderedBook {
        ao_id,
        source_url: resolved_url,
        vv_rel: spec.vv_rel.clone(),
        site_rel: spec.site_rel.clone(),
        pages,
        chars: final_md.chars().count(),
        tamil_chars_left,
        markdown: final_md,
    })
}

fn run_git_checked(repo_dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(args)
        .output()
        .map_err(|e| format!("git {} in {} failed: {e}", args.join(" "), repo_dir.display()))?;
    if !out.status.success() {
        return Err(format!(
            "git {} in {} failed ({:?}): {}",
            args.join(" "),
            repo_dir.display(),
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn sync_ff_only(repo_dir: &Path, branch: &str) -> Result<(), String> {
    run_git_checked(repo_dir, &["fetch", "origin", branch, "-q"])?;
    let behind_ref = format!("HEAD..origin/{branch}");
    let behind = run_git_checked(repo_dir, &["rev-list", "--count", &behind_ref])?;
    if behind != "0" {
        let target = format!("origin/{branch}");
        run_git_checked(repo_dir, &["merge", "--ff-only", &target])?;
    }
    Ok(())
}

fn same_existing_file(src: &Path, dst: &Path) -> bool {
    if !dst.exists() {
        return false;
    }
    match (fs::canonicalize(src), fs::canonicalize(dst)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub fn ingest_ocr_books(
    specs: &[IngestBookSpec],
    opts: &IngestOptions,
) -> Result<IngestBatchSummary, String> {
    if specs.is_empty() {
        return Err("No books in ingest manifest".to_string());
    }

    let mut rendered_books = Vec::with_capacity(specs.len());
    for spec in specs {
        let raw_ocr = fs::read_to_string(&spec.src_txt)
            .map_err(|e| format!("Failed reading {}: {e}", spec.src_txt.display()))?;
        let pages = match spec.pages {
            Some(p) => p,
            None => match &spec.src_pdf {
                Some(pdf) => get_pdf_page_count(pdf)?,
                None => 0,
            },
        };
        let rendered = render_ingested_markdown(&raw_ocr, spec, pages, opts)?;
        rendered_books.push((spec, rendered));
    }

    let statuses: Vec<IngestBookStatus> = rendered_books
        .iter()
        .map(|(_, r)| IngestBookStatus {
            ao_id: r.ao_id.clone(),
            site_rel: r.site_rel.clone(),
            pages: r.pages,
            chars: r.chars,
            tamil_chars_left: r.tamil_chars_left,
        })
        .collect();

    if opts.dry_run {
        return Ok(IngestBatchSummary {
            books: statuses,
            archived_pdfs: 0,
            content_commit: None,
            parent_commit: None,
            map_commit: None,
            dry_run: true,
        });
    }

    let repo_dir = PathBuf::from(expanduser(&opts.repo_dir.to_string_lossy()));
    let vv_root = PathBuf::from(expanduser(&opts.vv_root.to_string_lossy()));

    if !repo_dir.is_dir() {
        return Err(format!("repo_dir does not exist: {}", repo_dir.display()));
    }
    let c_dir = repo_dir.join("content");
    if !c_dir.is_dir() {
        return Err(format!("content dir does not exist: {}", c_dir.display()));
    }

    let mut archived_pdfs = 0usize;
    if !opts.no_archive {
        for (spec, _) in &rendered_books {
            let dst_pdf = vv_root.join(&spec.vv_rel);
            if let Some(parent) = dst_pdf.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
            }
            if let Some(src_pdf) = &spec.src_pdf {
                if !same_existing_file(src_pdf, &dst_pdf) {
                    fs::copy(src_pdf, &dst_pdf).map_err(|e| {
                        format!("copy {} -> {}: {e}", src_pdf.display(), dst_pdf.display())
                    })?;
                    archived_pdfs += 1;
                }
            }
            let dst_txt = PathBuf::from(format!("{}.txt", dst_pdf.display()));
            if !same_existing_file(&spec.src_txt, &dst_txt) {
                fs::copy(&spec.src_txt, &dst_txt).map_err(|e| {
                    format!("copy {} -> {}: {e}", spec.src_txt.display(), dst_txt.display())
                })?;
            }
        }
    }

    sync_ff_only(&c_dir, "content")?;
    sync_ff_only(&repo_dir, "master")?;

    let mut rels = Vec::with_capacity(rendered_books.len() + 1);
    if let Some(ref idx_rel) = opts.index_rel {
        let idx_path = c_dir.join(idx_rel);
        if !idx_path.exists() {
            if let Some(parent) = idx_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
            }
            let idx_title_raw = opts.index_title.as_deref().unwrap_or("+Index");
            let idx_author_raw = opts
                .index_author
                .as_deref()
                .unwrap_or(&opts.author_default)
                .trim();
            let (idx_title, idx_author) = if opts.devanagarify_tamil {
                (
                    devanagarify_tamil_markdown_text(idx_title_raw),
                    devanagarify_tamil_markdown_text(idx_author_raw),
                )
            } else if opts.devanagarify_kannada {
                (
                    devanagarify_kannada_markdown_text(idx_title_raw).0,
                    devanagarify_kannada_markdown_text(idx_author_raw).0,
                )
            } else if opts.devanagarify_telugu {
                (
                    devanagarify_telugu_markdown_text(idx_title_raw).0,
                    devanagarify_telugu_markdown_text(idx_author_raw).0,
                )
            } else {
                (idx_title_raw.to_string(), idx_author_raw.to_string())
            };
            let mut idx_fm = format!(
                "+++\ntitle = \"{}\"\n",
                escape_toml_basic_string(&idx_title)
            );
            if !idx_author.trim().is_empty() {
                idx_fm.push_str(&format!(
                    "author = \"{}\"\n",
                    escape_toml_basic_string(idx_author.trim())
                ));
            }
            if opts.devanagarify_tamil || opts.devanagarify_kannada || opts.devanagarify_telugu {
                idx_fm.push_str("unicode_script = \"devanagari\"\n");
            }
            idx_fm.push_str("+++\n");
            fs::write(&idx_path, idx_fm)
                .map_err(|e| format!("write {}: {e}", idx_path.display()))?;
            rels.push(idx_rel.clone());
        }
    }

    for (_, rendered) in &rendered_books {
        let dst = c_dir.join(&rendered.site_rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
        }
        fs::write(&dst, &rendered.markdown)
            .map_err(|e| format!("write {}: {e}", dst.display()))?;
        rels.push(rendered.site_rel.clone());
    }

    let c_dir_str = c_dir.to_string_lossy().to_string();
    let audit_rep = audit_markdown_tree(&[c_dir_str], true, true, true);
    for r in &rels {
        let full = c_dir.join(r).to_string_lossy().to_string();
        if let Some((d, f)) = audit_rep
            .collisions
            .iter()
            .find(|(d, f)| d == &full || f == &full)
        {
            return Err(format!("hugo-site audit collision on {r}: {d} vs {f}"));
        }
        if let Some((_, bad_msg)) = audit_rep.bad_frontmatter.iter().find(|(p, _)| p == &full) {
            return Err(format!("hugo-site audit bad_frontmatter on {r}: {bad_msg}"));
        }
        if audit_rep
            .unbalanced_details
            .iter()
            .any(|(p, _, _)| p == &full)
        {
            return Err(format!("hugo-site audit unbalanced_details on {r}"));
        }
    }
    if !audit_rep.missing_index.is_empty() {
        for r in &rels {
            if let Some(parent) = Path::new(r).parent() {
                let p_str = c_dir.join(parent).to_string_lossy().to_string();
                if audit_rep.missing_index.contains(&p_str) {
                    return Err(format!("hugo-site audit missing_index for {r}"));
                }
            }
        }
    }

    if !opts.push {
        return Ok(IngestBatchSummary {
            books: statuses,
            archived_pdfs,
            content_commit: None,
            parent_commit: None,
            map_commit: None,
            dry_run: false,
        });
    }

    let mut add_args = vec!["add", "--"];
    let rel_strs: Vec<&str> = rels.iter().map(String::as_str).collect();
    add_args.extend(rel_strs.iter().copied());
    run_git_checked(&c_dir, &add_args)?;

    let ao_summary = rendered_books
        .iter()
        .map(|(_, r)| {
            if r.ao_id.is_empty() {
                r.site_rel.clone()
            } else {
                r.ao_id.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let c_msg = format!("Add {} ({})", opts.commit_label, ao_summary);
    let mut commit_args = vec!["commit", "--only"];
    commit_args.extend(rel_strs.iter().copied());
    commit_args.extend(["-m", &c_msg]);
    run_git_checked(&c_dir, &commit_args)?;
    push_with_retry(&c_dir, "HEAD:content", "origin", 3, 2.0)?;
    let content_commit = run_git_checked(&c_dir, &["rev-parse", "HEAD"])?;

    run_git_checked(&repo_dir, &["add", "content"])?;
    let p_msg = format!("Bump content: {} ({})", opts.commit_label, ao_summary);
    run_git_checked(
        &repo_dir,
        &["commit", "--only", "content", "-m", &p_msg],
    )?;
    push_with_retry(&repo_dir, "HEAD:master", "origin", 3, 2.0)?;
    let parent_commit = run_git_checked(&repo_dir, &["rev-parse", "HEAD"])?;

    let repo_name = repo_dir
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("Invalid repo_dir name: {}", repo_dir.display()))?;

    let tsv_resolved = tsv_store::default_tsv_path(opts.tsv_path.as_deref());
    let gh_dir = tsv_resolved
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            format!(
                "Could not locate vishvAsa.github.io repo root from {}",
                tsv_resolved.display()
            )
        })?;
    sync_ff_only(&gh_dir, "master")?;

    let rows: Vec<TsvRow> = rendered_books
        .iter()
        .map(|(_, r)| {
            let mut row = HashMap::new();
            row.insert("source_path".to_string(), format!("vv-pdfs:{}", r.vv_rel));
            row.insert("archive_urls".to_string(), r.source_url.clone());
            let stem_rel = r.site_rel.strip_suffix(".md").unwrap_or(&r.site_rel);
            row.insert(
                "site_path".to_string(),
                format!("{SITE_BASE}{repo_name}/{stem_rel}/"),
            );
            row.insert("map_source".to_string(), opts.map_source.clone());
            row
        })
        .collect();

    let append_res = tsv_store::append_rows(&rows, Some(&tsv_resolved), "add", false)?;
    if append_res.skipped > 0 {
        let updates: HashMap<String, String> = rows
            .iter()
            .filter_map(|r| {
                Some((
                    r.get("source_path")?.clone(),
                    r.get("site_path")?.clone(),
                ))
            })
            .collect();
        tsv_store::update_site_paths(&updates, Some(&tsv_resolved), false)?;
    }
    let tsv_str = tsv_resolved.to_string_lossy().to_string();
    let new_sps: std::collections::HashSet<String> = rows
        .iter()
        .filter_map(|r| r.get("source_path").cloned())
        .collect();
    let new_urls: std::collections::HashSet<String> = rows
        .iter()
        .filter_map(|r| r.get("site_path").cloned())
        .collect();
    let (multi_url, dead_urls, collisions) =
        audit_catalog_site_paths(&opts.vishvasa_dir, Some(&tsv_str), None, 4);
    let own_dead: Vec<_> = dead_urls
        .iter()
        .filter(|(sp, _)| new_sps.contains(sp))
        .collect();
    let own_multi: Vec<_> = multi_url
        .iter()
        .filter(|(sp, _)| new_sps.contains(sp))
        .collect();
    let own_coll: Vec<_> = collisions
        .iter()
        .filter(|(u, _)| new_urls.contains(*u))
        .collect();
    if !own_dead.is_empty() || !own_coll.is_empty() || !own_multi.is_empty() {
        return Err(format!(
            "Catalog audit failed on newly added rows: dead_urls={:?}, collisions={:?}, multi_url={:?}",
            own_dead, own_coll, own_multi
        ));
    }
    if !dead_urls.is_empty() || !collisions.is_empty() || !multi_url.is_empty() {
        eprintln!(
            "Note: pre-existing repo-wide map.tsv audit warnings: dead_urls={}, collisions={}, multi_url={}",
            dead_urls.len(),
            collisions.len(),
            multi_url.len()
        );
    }

    let tsv_rel = tsv_resolved
        .strip_prefix(&gh_dir)
        .map_err(|e| format!("strip_prefix {}: {e}", tsv_resolved.display()))?
        .to_string_lossy()
        .to_string();
    let dirty_tsv = run_git_checked(&gh_dir, &["status", "--porcelain", "--", &tsv_rel])?;
    let map_commit = if dirty_tsv.is_empty() {
        None
    } else {
        run_git_checked(&gh_dir, &["add", &tsv_rel])?;
        let m_msg = format!(
            "map.tsv: add {} ({} vols)",
            opts.commit_label,
            rendered_books.len()
        );
        run_git_checked(&gh_dir, &["commit", "--only", &tsv_rel, "-m", &m_msg])?;
        push_with_retry(&gh_dir, "HEAD:master", "origin", 3, 2.0)?;
        Some(run_git_checked(&gh_dir, &["rev-parse", "HEAD"])?)
    };

    Ok(IngestBatchSummary {
        books: statuses,
        archived_pdfs,
        content_commit: Some(content_commit),
        parent_commit: Some(parent_commit),
        map_commit,
        dry_run: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_ingested_markdown_tamil_devanagarify_and_toml_escape() {
        let spec = IngestBookSpec {
            ao_id: "g0547-mag-ao".to_string(),
            src_txt: PathBuf::from("/tmp/dummy.txt"),
            src_pdf: None,
            vv_rel: "AgamaH/test/547.pdf".to_string(),
            site_rel: "paramparA/547.md".to_string(),
            title: "கீதாசார்யன் \"547\"".to_string(),
            author: Some("M. A. வேங்கடகிருஷ்ணன்".to_string()),
            pages: Some(32),
            script: None,
            extra_drop_regex: None,
            source_url: None,
        };
        let opts = IngestOptions {
            devanagarify_tamil: true,
            extraction_tool: "drive 20261229".to_string(),
            pending_note: "Test proofreading.".to_string(),
            ..Default::default()
        };
        let raw_ocr = "ஆழ்வார்\\: **திருவடிகளே** சரணம்.\n\n\"\"\n\n[[noise]]\n\n2\n";
        let res = render_ingested_markdown(raw_ocr, &spec, 32, &opts).unwrap();
        assert_eq!(res.tamil_chars_left, 0);
        assert!(res.markdown.contains("unicode_script = \"devanagari\""));
        assert!(res.markdown.contains(r#"title = "गीदासार्यऩ् \"547\"""#) || res.markdown.contains("\\\"547\\\""));
        assert!(res.markdown.contains("<details><summary>TODO: Pending</summary>"));
        assert!(res.markdown.contains("[archive.org `g0547-mag-ao`]"));
        assert!(!res.markdown.contains("**तिरुवडिगळे**"));
        let body_part = res.markdown.split("</details>").nth(1).unwrap();
        assert!(!body_part.contains("**"));
        assert!(!body_part.contains("\"\""));
        assert!(!res.markdown.contains("[["));
        // Verify TOML frontmatter parses cleanly
        let fm_body = res.markdown.strip_prefix("+++\n").unwrap().split("\n+++").next().unwrap();
        let parsed: toml::Value = fm_body.parse().unwrap();
        assert_eq!(parsed.get("unicode_script").and_then(|v| v.as_str()), Some("devanagari"));
    }

    #[test]
    fn test_render_ingested_markdown_no_pending_kannada() {
        let spec = IngestBookSpec {
            ao_id: String::new(),
            src_txt: PathBuf::from("/tmp/dummy.txt"),
            src_pdf: None,
            vv_rel: "test/kn.pdf".to_string(),
            site_rel: "tattvam/kn.md".to_string(),
            title: "ರಾಮಾನುಜ ದರ್ಶನ".to_string(),
            author: None,
            pages: Some(10),
            script: None,
            extra_drop_regex: None,
            source_url: Some("http://acharya.org/bk/test.pdf".to_string()),
        };
        let opts = IngestOptions {
            devanagarify_kannada: true,
            no_pending: true,
            author_default: "ಅನಂತರಂಗಾಚಾರ್ಯ".to_string(),
            ..Default::default()
        };
        let res = render_ingested_markdown("ಶ್ರೀಮತೇ ರಾಮಾನುಜಾಯ ನಮಃ.\n", &spec, 10, &opts).unwrap();
        assert!(!res.markdown.contains("TODO: Pending"));
        assert!(res.markdown.contains("unicode_script = \"devanagari\""));
        assert!(res.markdown.contains("रामानुज"));
        assert!(res.markdown.contains("<http://acharya.org/bk/test.pdf>"));
        assert_eq!(res.source_url, "http://acharya.org/bk/test.pdf");
    }

    #[test]
    fn test_render_ingested_markdown_telugu_devanagarify() {
        let spec = IngestBookSpec {
            ao_id: String::new(),
            src_txt: PathBuf::from("/tmp/dummy.txt"),
            src_pdf: None,
            vv_rel: "test/te.pdf".to_string(),
            site_rel: "kAvyam/te.md".to_string(),
            title: "భగవద్విషయమ్".to_string(),
            author: Some("నమ్మాఴ్వార్".to_string()),
            pages: Some(12),
            script: None,
            extra_drop_regex: None,
            source_url: None,
        };
        let opts = IngestOptions {
            devanagarify_telugu: true,
            extraction_tool: "drive 20270102".to_string(),
            pending_note: "Test Telugu.".to_string(),
            ..Default::default()
        };
        let res = render_ingested_markdown("శ్రీమతే రామానుజాయ నమః.\n", &spec, 12, &opts).unwrap();
        assert!(res.markdown.contains("unicode_script = \"devanagari\""));
        assert!(res.markdown.contains("title = \"भगवद्विषयम्\""));
        assert!(res.markdown.contains("author = \"नम्माळ्वार्\"") || res.markdown.contains("नम्माऴ्वार्"));
        assert!(res.markdown.contains("श्रीमतॆ रामानुजाय नमः") || res.markdown.contains("श्रीमते रामानुजाय नमः"));
        assert!(res.markdown.contains("Telugu->Devanāgarī transliteration"));
        assert!(!res.markdown.chars().any(|c| ('\u{0C00}'..='\u{0C7F}').contains(&c)));
    }
}
