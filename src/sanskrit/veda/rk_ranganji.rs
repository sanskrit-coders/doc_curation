//! Zero-OCR extractor for WEBOLIM Dr. Ranganji's Ṛgveda Śākala commentary PDFs
//! ported from `doc_curation_projects/veda/rk_ranganji_extractor.py`.

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use rayon::prelude::*;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::pdf::font_decoder::{decode_pdf_span_text, PdfContentStreamExtractor};

pub const DEFAULT_RANGANJI_PDF_ROOT: &str =
    "/media/vvasuki/vData/text/granthasangrahaH/vedAH/shAkalam/rangan";
pub const DEFAULT_RANGANJI_OUT_ROOT: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/saMhitA/ranganji";

fn is_s99(font_name: &str) -> bool {
    let fl = font_name.to_lowercase().replace(' ', "");
    fl.contains("sanskrit99") || fl.contains("sanskrit98")
}

fn re_repha_fix() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| {
        fancy_regex::Regex::new(
            r"([\u{0915}-\u{0939}](?:\u{094d}[\u{0915}-\u{0939}])*[\u{093e}-\u{094c}\u{0951}-\u{0954}]*)\u{0930}\u{094d}(?![\u{0915}-\u{0939}])",
        )
        .unwrap()
    })
}

fn re_digits_only() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\d{1,3}$").unwrap())
}

pub fn extract_rangan_pdf(pdf_path: &Path) -> Result<(String, usize), String> {
    let mut c_ext = PdfContentStreamExtractor::new(pdf_path, &[], &[], 4.0, true);
    let pages = c_ext.extract_pages(1, None)?;
    let total_pages = pages.len();
    let mut out_pages = Vec::with_capacity(total_pages);

    for (pnum, lines) in pages {
        let mut page_lines = Vec::new();
        for ln in lines {
            let mut parts = Vec::new();
            let mut buf = String::new();
            let mut buf_s99 = false;
            let mut buf_fn = String::new();

            let flush = |parts: &mut Vec<String>, buf: &mut String, s99: bool, fnm: &str| {
                if buf.is_empty() {
                    return;
                }
                if s99 {
                    parts.push(decode_pdf_span_text(fnm, buf, 0));
                } else {
                    let raw = buf.replace('\u{e000}', "\u{0930}\u{094d}");
                    parts.push(decode_pdf_span_text(fnm, &raw, 0));
                }
                buf.clear();
            };

            for sp in ln.spans {
                if sp.text.is_empty() {
                    continue;
                }
                let is99 = is_s99(&sp.font_name);
                if !buf.is_empty() && is99 != buf_s99 {
                    flush(&mut parts, &mut buf, buf_s99, &buf_fn);
                }
                buf_s99 = is99;
                buf_fn = sp.font_name;
                buf.push_str(&sp.text);
            }
            flush(&mut parts, &mut buf, buf_s99, &buf_fn);

            let joined: String = parts.concat().nfc().collect();
            let s = joined.replace('\u{00a0}', " ").trim().to_string();
            let s = re_repha_fix()
                .replace_all(&s, "\u{0930}\u{094d}$1")
                .into_owned();
            let s = s.replace("कœ", "क्").replace('œ', "्");
            if matches!(s.as_str(), "WEBOLIM" | "Dr. Ranganji" | "WEBOLIM Dr. Ranganji")
                || re_digits_only().is_match(&s)
                || s.is_empty()
            {
                continue;
            }
            page_lines.push(s);
        }
        out_pages.push(format!("[[P{pnum}]]\n{}", page_lines.join("\n")));
    }

    Ok((out_pages.join("\n\n"), total_pages))
}

pub fn run_ranganji_batch(
    pdf_root: &Path,
    out_root: &Path,
    limit: usize,
) -> Result<Vec<(String, usize, usize)>, String> {
    fs::create_dir_all(out_root).map_err(|e| e.to_string())?;
    fs::write(
        out_root.join("_index.md"),
        "+++\ntitle = \"+रङ्गञ्जी-भाष्यम् (WEBOLIM)\"\n+++\n\nDr. Ranganji (WEBOLIM), Ṛgveda Śākala Saṃhitā Sanskrit Commentary.\n",
    )
    .map_err(|e| e.to_string())?;

    let mut tasks: Vec<(std::path::PathBuf, std::path::PathBuf, String)> = Vec::new();
    for m in 1..=10usize {
        let mdir = pdf_root.join(format!("m{m:02}"));
        if !mdir.is_dir() {
            continue;
        }
        let mut pdfs: Vec<std::path::PathBuf> = fs::read_dir(&mdir)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("pdf"))
            .collect();
        pdfs.sort();
        for p in pdfs {
            let bn = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            tasks.push((
                p,
                out_root.join(format!("m{m:02}")).join(format!("{bn}.md")),
                bn,
            ));
        }
    }
    if limit > 0 {
        tasks.truncate(limit);
    }

    let results: Vec<Result<(String, usize, usize), String>> = tasks
        .par_iter()
        .map(|(pdf, md, title)| {
            let (body, npg) = extract_rangan_pdf(pdf)?;
            if let Some(p) = md.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let md_text = format!("+++\ntitle = \"{title}\"\n+++\n\n{body}\n");
            let chars = body.len();
            fs::write(md, md_text).map_err(|e| e.to_string())?;
            Ok((md.to_string_lossy().into_owned(), npg, chars))
        })
        .collect();

    results.into_iter().collect()
}
