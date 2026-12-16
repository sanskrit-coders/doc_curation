//! Calibre `ebook-convert` helpers (`doc_curation.ebook.calibre_helper`).

use lopdf::Document;
use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub const CALIBRE: &str = "ebook-convert";
pub const CALIBRE_VERSION_WITH_2170285_FIX: (u32, u32, u32) = (9, 17, 0);

static CALIBRE_VER_CACHE: OnceLock<Option<(u32, u32, u32)>> = OnceLock::new();

pub fn calibre_version() -> Option<(u32, u32, u32)> {
    *CALIBRE_VER_CACHE.get_or_init(|| {
        let out = Command::new(CALIBRE).arg("--version").output().ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout);
        let re = Regex::new(r"calibre (\d+)\.(\d+)(?:\.(\d+))?").unwrap();
        let cap = re.captures(&s)?;
        let maj = cap[1].parse().ok()?;
        let min = cap[2].parse().ok()?;
        let pat = cap.get(3).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
        Some((maj, min, pat))
    })
}

pub fn has_2170285_fix() -> bool {
    calibre_version().is_some_and(|v| v >= CALIBRE_VERSION_WITH_2170285_FIX)
}

pub fn is_header_footer_only_text(text: &str) -> bool {
    for line in text.lines() {
        let stripped = line.trim();
        if stripped.is_empty() {
            continue;
        }
        if stripped.contains('«') {
            continue;
        }
        if stripped.starts_with('§') && stripped.ends_with('§') {
            continue;
        }
        return false;
    }
    true
}

pub fn to_azw3(epub_path: &Path) -> Result<PathBuf, String> {
    let azw3_path = PathBuf::from(epub_path.to_string_lossy().replace(".epub", ".azw3"));
    let out = Command::new(CALIBRE)
        .arg(epub_path)
        .arg(&azw3_path)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "ebook-convert azw3 failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(azw3_path)
}

fn page_text_pdftotext(pdf_path: &Path, page_1based: usize) -> String {
    let p = page_1based.to_string();
    Command::new("pdftotext")
        .args(["-f", &p, "-l", &p])
        .arg(pdf_path)
        .arg("-")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn reorder_and_drop_blank_pages(pdf_path: &Path, new_order_0based: &[usize]) -> Result<(), String> {
    let mut doc = Document::load(pdf_path).map_err(|e| e.to_string())?;
    let pages: BTreeMap<u32, lopdf::ObjectId> = doc.get_pages();
    let total = pages.len();
    let keep_set: std::collections::HashSet<usize> = new_order_0based.iter().copied().collect();
    let to_delete: Vec<u32> = (0..total)
        .filter(|i| !keep_set.contains(i))
        .map(|i| (i + 1) as u32)
        .collect();
    if !to_delete.is_empty() {
        doc.delete_pages(&to_delete);
    }
    // Reorder /Pages /Kids if order differs from ascending
    let mut sorted = new_order_0based.to_vec();
    sorted.sort_unstable();
    if sorted != new_order_0based {
        let mut orig_ids = Vec::with_capacity(total);
        for i in 1..=total {
            if let Some(&pid) = pages.get(&(i as u32)) {
                orig_ids.push(pid);
            }
        }
        let ordered_kids: Vec<lopdf::Object> = new_order_0based
            .iter()
            .filter_map(|&idx| orig_ids.get(idx).map(|&id| lopdf::Object::Reference(id)))
            .collect();
        if let Ok(cat_id) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) {
            if let Ok(lopdf::Object::Dictionary(ref cat)) = doc.get_object(cat_id) {
                if let Ok(pages_id) = cat.get(b"Pages").and_then(|o| o.as_reference()) {
                    if let Ok(lopdf::Object::Dictionary(ref mut pdict)) = doc.get_object_mut(pages_id) {
                        pdict.set("Count", ordered_kids.len() as i64);
                        pdict.set("Kids", lopdf::Object::Array(ordered_kids));
                    }
                }
            }
        }
    }
    let tmp = pdf_path.with_extension("calibre_tmp.pdf");
    doc.save(&tmp).map_err(|e| e.to_string())?;
    fs::rename(&tmp, pdf_path).map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
pub fn to_pdf(
    epub_path: &Path,
    dest_path: Option<&Path>,
    paper_size: &str,
    margins: Option<[&str; 4]>,
    move_toc: bool,
    overwrite: bool,
    chapter_page_breaks: bool,
) -> Result<PathBuf, String> {
    let epub_str = epub_path.to_string_lossy();
    let re = Regex::new(r"(_min.*)?\.epub$").unwrap();
    let dest = match dest_path {
        Some(p) => p.to_path_buf(),
        None => {
            let suf = if epub_str.contains("_notoc") {
                format!("_{paper_size}.pdf")
            } else {
                format!("_{paper_size}_online.pdf")
            };
            PathBuf::from(re.replace(&epub_str, suf.as_str()).into_owned())
        }
    };
    if !overwrite && dest.exists() {
        return Ok(dest);
    }
    let [ml, mr, mt, mb] = margins.unwrap_or(["40.7", "40", "39.7", "39.7"]);
    let mut cmd = Command::new(CALIBRE);
    cmd.arg(epub_path)
        .arg(&dest)
        .args(["--output-profile", "default"])
        .args(["--paper-size", paper_size])
        .args(["--pdf-serif-family", "Noto Serif Devanagari"])
        .args(["--pdf-sans-family", "Tiro Devanagari Sanskrit"])
        .args(["--pdf-mono-family", "Nimbus Mono PS [urw]"])
        .args(["--pdf-standard-font", "sans"])
        .args(["--pdf-default-font-size", "17"])
        .args(["--pdf-mono-font-size", "17"])
        .args(["--pdf-page-margin-left", ml])
        .args(["--pdf-page-margin-right", mr])
        .args(["--pdf-page-margin-top", mt])
        .args(["--pdf-page-margin-bottom", mb])
        .args(["--chapter-mark", if chapter_page_breaks { "rule" } else { "none" }])
        .arg("--pdf-add-toc")
        .arg("--pdf-page-numbers")
        .args([
            "--pdf-header-template",
            "<u style='width:100%; justify-content:center; font-size: 15;'>§_TITLE_ / _TOP_LEVEL_SECTION_ / _SECTION_§</u>",
        ])
        .args([
            "--pdf-footer-template",
            "<div style='width:100%; justify-content:center; font-size: 15; text-decoration-line: overline;'>«_PAGENUM_ / _TOTAL_PAGES_»</div>",
        ]);
    if !chapter_page_breaks {
        cmd.args([
            "--chapter",
            "/",
            "--page-breaks-before",
            "/",
            "--extra-css",
            "h1 { page-break-before: auto !important; break-before: auto !important; margin-top: 1.5em !important; }",
        ]);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "ebook-convert pdf failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    if move_toc {
        let _ = crate::ebook::pdf_book::trim_pdf_until_text(&dest, r".*ॐ\s*①", None, 1, false);
        let toc_idx = crate::ebook::pdf_book::get_page_index_with_pattern(
            r".*T\s*a\s*b\s*l\s*e\s*o\s*f\s*C\s*o\s*n\s*t\s*e\s*n\s*t\s*s",
            &dest,
            0,
            Some("reverse"),
        )?;
        let n_pages = crate::pdf::get_pdf_page_count(&dest)?;
        if toc_idx > 0 && (toc_idx as usize) < n_pages {
            let split = toc_idx as usize;
            let mut order = Vec::with_capacity(n_pages);
            order.push(0);
            order.extend(split..n_pages);
            order.extend(1..split);
            let filtered: Vec<usize> = order
                .into_iter()
                .filter(|&i| !is_header_footer_only_text(&page_text_pdftotext(&dest, i + 1)))
                .collect();
            reorder_and_drop_blank_pages(&dest, &filtered)?;
        }
    }

    let _ = crate::pdf::sample_pdf_margins(&dest, 10, "all", "a5");
    let _ = crate::pdf::sample_pdf_margins(&dest, 10, "odd", "a5");
    let _ = crate::pdf::sample_pdf_margins(&dest, 10, "even", "a5");
    Ok(dest)
}
