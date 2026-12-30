use curation_utils::file_helper;
use curation_utils::google::drive::DriveClient;
use fancy_regex::Regex as FRegex;
use regex::Regex;
use sanscript::tamil::{transliterate_tamil_with_options, TamilTranscribeMode, TamilTransliterateOptions};
use sanscript::transliterate_named;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use walkdir::WalkDir;

pub const DEFAULT_DRIVE_OAUTH_KEY: &str =
    "/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json";

fn data_image_def_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"(?m)^\[image\d+\]:\s*<data:image/[^>]+>\s*$").unwrap())
}
fn data_image_ref_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"!\[[^\]]*\]\[image\d+\]").unwrap())
}
fn data_image_inline_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"!\[[^\]]*\]\(data:image/[^)]+\)").unwrap())
}
fn drive_md_escape_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r#"\\([\-.\[\]\(\)\*_\|`#&+!<>])"#).unwrap())
}
fn stray_html_tag_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"</?(?!details|summary\b)[A-Za-z][^>\n]{0,40}>").unwrap())
}
fn nl3_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"\n{3,}").unwrap())
}
fn tamil_run_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"[\u0B80-\u0BFF]+(?:\s+[\u0B80-\u0BFF]+)*").unwrap())
}
fn telugu_run_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"[\u0C00-\u0C7F]+(?:\s+[\u0C00-\u0C7F]+)*").unwrap())
}

/// Pure text-cleaning core for Google Drive `text/markdown` OCR export.
pub fn clean_drive_ocr_markdown_pure(
    text: &str,
    watermark_substrings: &[String],
    strip_bold_italic: bool,
) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = data_image_def_re().replace_all(text, "").to_string();
    out = data_image_ref_re().replace_all(&out, "").to_string();
    out = data_image_inline_re().replace_all(&out, "").to_string();
    if strip_bold_italic {
        out = out.replace("**", "").replace("__", "");
    }
    out = drive_md_escape_re().replace_all(&out, "$1").to_string();
    out = stray_html_tag_re().replace_all(&out, "").to_string();
    for wm in watermark_substrings {
        if wm.is_empty() {
            continue;
        }
        let pat = format!("(?i){}", fancy_regex::escape(wm));
        if let Ok(re) = FRegex::new(&pat) {
            out = re.replace_all(&out, "").to_string();
        }
    }
    out = out.replace("\r\n", "\n").replace('\r', "\n").replace('\x0c', "\n\n");
    let lines: Vec<String> = out.split('\n').map(|ln| ln.trim_end().to_string()).collect();
    out = lines.join("\n");
    out = nl3_re().replace_all(&out, "\n\n").to_string();
    out.trim().to_string()
}

/// Full pure Google Drive markdown OCR cleaner including optional Tamil/Telugu -> Devanāgarī transliteration.
pub fn clean_drive_ocr_markdown(
    text: &str,
    transliterate_tamil: bool,
    transliterate_telugu: bool,
    watermark_substrings: &[String],
    strip_bold_italic: bool,
) -> String {
    let mut out = clean_drive_ocr_markdown_pure(text, watermark_substrings, strip_bold_italic);
    if out.is_empty() {
        return out;
    }
    if transliterate_tamil {
        let mut opts = TamilTransliterateOptions::default();
        opts.dest_script = "devanagari".to_string();
        opts.mode = TamilTranscribeMode::Transcribe;
        let replaced = tamil_run_re().replace_all(&out, |caps: &fancy_regex::Captures| {
            let s = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            transliterate_tamil_with_options(s, &opts).unwrap_or_else(|_| s.to_string())
        });
        out = replaced.into_owned();
    }
    if transliterate_telugu {
        let replaced = telugu_run_re().replace_all(&out, |caps: &fancy_regex::Captures| {
            let s = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            transliterate_named(s, "telugu", "devanagari").unwrap_or_else(|| s.to_string())
        });
        out = replaced.into_owned();
    }
    out
}

fn prepare_pdf(detext: bool, pdf_path: &Path) -> Result<PathBuf, String> {
    let s = pdf_path.to_string_lossy();
    if detext {
        let detexted = PathBuf::from(s.replace(".pdf", "_detexted.pdf"));
        if !detexted.exists() {
            crate::pdf::detext_via_jpg(pdf_path, Some(&detexted))?;
        }
        return Ok(detexted);
    }
    let mut altered = PathBuf::from(s.replace(".pdf", "_tiny.pdf"));
    let (dpi, _) = crate::pdf::get_max_dpi(pdf_path, 10)?;
    if dpi > 300.0 && !altered.exists() {
        crate::pdf::compress_with_gs(pdf_path, Some(&altered), "ebook")?;
    } else if !altered.exists() {
        altered = pdf_path.to_path_buf();
    }
    Ok(altered)
}

/// True when `path` exists, is non-empty, and does not contain a cached `OCR_TIMEOUT` sentinel.
pub fn is_valid_ocr_segment_txt(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }
    match fs::read_to_string(path) {
        Ok(txt) => !txt.contains("OCR_TIMEOUT"),
        Err(_) => false,
    }
}

fn ocr_file_with_retry(
    client: &DriveClient,
    src: &Path,
    dest: &Path,
) -> Result<(), String> {
    if dest.exists() && !is_valid_ocr_segment_txt(dest) {
        let _ = fs::remove_file(dest);
    }
    let mut last_err = String::new();
    for attempt in 0..4 {
        match client.ocr_file(src, Some(dest)) {
            Ok(_) => {
                if is_valid_ocr_segment_txt(dest) {
                    return Ok(());
                }
                let _ = fs::remove_file(dest);
                last_err = format!("Empty or OCR_TIMEOUT output for {}", src.display());
            }
            Err(e) => {
                last_err = e.to_string();
                let transient = last_err.contains("status: 500")
                    || last_err.contains("status: 502")
                    || last_err.contains("status: 503")
                    || last_err.contains("status: 429")
                    || last_err.contains("timed out");
                if !transient || attempt == 3 {
                    break;
                }
                std::thread::sleep(Duration::from_secs(2u64.pow(attempt + 1)));
            }
        }
    }
    Err(last_err)
}

/// OCR a single segment, falling back to 1-page sub-PDFs if a multi-page PDF segment
/// fails after retries (recording `[[?? OCR_TIMEOUT <name>]]` for any stuck single page).
pub fn ocr_segment_with_fallback(
    client: &DriveClient,
    seg: &Path,
    txt_path: &Path,
) -> Result<(), String> {
    if is_valid_ocr_segment_txt(txt_path) {
        return Ok(());
    }
    if txt_path.exists() {
        let _ = fs::remove_file(txt_path);
    }
    if let Ok(()) = ocr_file_with_retry(client, seg, txt_path) {
        return Ok(());
    }
    let is_pdf = seg
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let pages = if is_pdf {
        crate::pdf::get_pdf_page_count(seg).unwrap_or(1)
    } else {
        1
    };
    if !is_pdf || pages <= 1 {
        let name = seg.file_name().and_then(|s| s.to_str()).unwrap_or("segment");
        fs::write(txt_path, format!("\n[[?? OCR_TIMEOUT {name}]]\n")).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let stem = seg.file_stem().and_then(|s| s.to_str()).unwrap_or("seg");
    let sub_dir = seg
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{stem}_1p"));
    let sub_segs = crate::pdf::split_into_small_pdfs(seg, Some(&sub_dir), 1, None, 1)?;
    let mut sub_txts = Vec::with_capacity(sub_segs.len());
    for ss in &sub_segs {
        let st = PathBuf::from(format!("{}.txt", ss.display()));
        if !is_valid_ocr_segment_txt(&st) {
            if st.exists() {
                let _ = fs::remove_file(&st);
            }
            if let Err(e) = ocr_file_with_retry(client, ss, &st) {
                let name = ss.file_name().and_then(|s| s.to_str()).unwrap_or("page");
                eprintln!("ERR 1p {name}: {e}");
                fs::write(&st, format!("\n[[?? OCR_TIMEOUT {name}]]\n")).map_err(|ioe| ioe.to_string())?;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let _ = fs::remove_file(ss);
        sub_txts.push(st);
    }
    file_helper::concatenate_files(&sub_txts, txt_path, false).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&sub_dir);
    Ok(())
}

pub fn ocr_pdf_segments_with_options(
    google_key: &Path,
    pdf_segments: &[PathBuf],
    keep_splits: bool,
) -> Result<Vec<PathBuf>, String> {
    let client = DriveClient::new(Some(google_key), None).map_err(|e| e.to_string())?;
    let mut sorted_segs = pdf_segments.to_vec();
    sorted_segs.sort();
    let mut ocr_segments = Vec::with_capacity(sorted_segs.len());
    for seg in &sorted_segs {
        let txt_path = PathBuf::from(format!("{}.txt", seg.display()));
        if !is_valid_ocr_segment_txt(&txt_path) {
            ocr_segment_with_fallback(&client, seg, &txt_path)?;
            std::thread::sleep(Duration::from_millis(500));
        }
        if !keep_splits {
            let _ = fs::remove_file(seg);
        }
        ocr_segments.push(txt_path);
    }
    Ok(ocr_segments)
}

fn ocr_pdf_segments(google_key: &Path, pdf_segments: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    ocr_pdf_segments_with_options(google_key, pdf_segments, false)
}

pub fn expand_segment_paths(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for inp in inputs {
        if inp.is_dir() {
            let mut entries: Vec<PathBuf> = fs::read_dir(inp)
                .map_err(|e| format!("Failed reading {}: {e}", inp.display()))?
                .filter_map(|e| e.ok().map(|x| x.path()))
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|s| s.to_str())
                            .is_some_and(|ext| {
                                matches!(ext.to_ascii_lowercase().as_str(), "pdf" | "jpg" | "jpeg" | "png")
                            })
                })
                .collect();
            entries.sort();
            out.extend(entries);
        } else if inp.is_file() {
            out.push(inp.clone());
        } else {
            return Err(format!("Segment path not found: {}", inp.display()));
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

pub fn ocr_segment_paths(
    google_key: &Path,
    inputs: &[PathBuf],
    keep_splits: bool,
    concat_out: Option<&Path>,
) -> Result<Vec<PathBuf>, String> {
    let segs = expand_segment_paths(inputs)?;
    let ocr_segments = ocr_pdf_segments_with_options(google_key, &segs, keep_splits)?;
    if let Some(out) = concat_out {
        file_helper::concatenate_files(&ocr_segments, out, false).map_err(|e| e.to_string())?;
        file_helper::clear_bad_chars_in_file(out, false).map_err(|e| e.to_string())?;
    }
    Ok(ocr_segments)
}

pub fn split_and_ocr_on_drive_with_options(
    pdf_path: &Path,
    google_key: &Path,
    small_pdf_pages: usize,
    start_page: usize,
    end_page: Option<usize>,
    detext: bool,
    keep_splits: bool,
    assemble: bool,
) -> Result<Vec<PathBuf>, String> {
    let final_ocr = PathBuf::from(format!("{}.txt", pdf_path.display()));
    if assemble && final_ocr.exists() {
        return Ok(vec![final_ocr]);
    }
    let altered = prepare_pdf(detext, pdf_path)?;
    let pdf_segments = crate::pdf::split_into_small_pdfs(&altered, None, start_page, end_page, small_pdf_pages)?;
    let ocr_segments = ocr_pdf_segments_with_options(google_key, &pdf_segments, keep_splits)?;
    if assemble {
        file_helper::concatenate_files(&ocr_segments, &final_ocr, false).map_err(|e| e.to_string())?;
        file_helper::clear_bad_chars_in_file(&final_ocr, false).map_err(|e| e.to_string())?;
    }
    Ok(ocr_segments)
}

pub fn split_and_ocr_on_drive(
    pdf_path: &Path,
    google_key: &Path,
    small_pdf_pages: usize,
    start_page: usize,
    end_page: Option<usize>,
    detext: bool,
) -> Result<(), String> {
    split_and_ocr_on_drive_with_options(
        pdf_path,
        google_key,
        small_pdf_pages,
        start_page,
        end_page,
        detext,
        false,
        true,
    )?;
    Ok(())
}

pub fn split_to_images_and_ocr(pdf_path: &Path, google_key: &Path) -> Result<(), String> {
    let final_ocr = PathBuf::from(format!("{}.txt", pdf_path.display()));
    if final_ocr.exists() {
        return Ok(());
    }
    let img_dir = crate::pdf::get_ocr_dir(pdf_path, Some(1));
    if !img_dir.exists() {
        crate::pdf::dump_images(pdf_path, &img_dir)?;
    }
    let mut imgs: Vec<PathBuf> = fs::read_dir(&img_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("jpg"))
        .collect();
    imgs.sort();
    let client = DriveClient::new(Some(google_key), None).map_err(|e| e.to_string())?;
    let mut ocr_segments = Vec::with_capacity(imgs.len());
    for img in &imgs {
        let txt_path = PathBuf::from(format!("{}.txt", img.display()));
        if !is_valid_ocr_segment_txt(&txt_path) {
            ocr_segment_with_fallback(&client, img, &txt_path)?;
            std::thread::sleep(Duration::from_millis(500));
        }
        ocr_segments.push(txt_path);
    }
    file_helper::concatenate_files(&ocr_segments, &final_ocr, false).map_err(|e| e.to_string())?;
    file_helper::clear_bad_chars_in_file(&final_ocr, false).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn ocr_all(dir_path: &Path, google_key: &Path) -> Result<(), String> {
    let client = DriveClient::new(Some(google_key), None).map_err(|e| e.to_string())?;
    let mut files: Vec<PathBuf> = fs::read_dir(dir_path)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) != Some("txt"))
        .collect();
    files.sort();
    for p in files {
        let txt_path = PathBuf::from(format!("{}.txt", p.display()));
        if !is_valid_ocr_segment_txt(&txt_path) {
            ocr_segment_with_fallback(&client, &p, &txt_path)?;
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    Ok(())
}

pub fn clear_tmp_files(base_dir: &Path) -> Result<(), String> {
    for e in WalkDir::new(base_dir).into_iter().filter_map(|x| x.ok()) {
        let p = e.path();
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            if p.is_dir() && name.ends_with("_splits") {
                let _ = fs::remove_dir_all(p);
            } else if p.is_file() && name.ends_with("_detexted.pdf") {
                let _ = fs::remove_file(p);
            }
        }
    }
    Ok(())
}

pub fn split_and_ocr_all(
    dir_path: &Path,
    small_pdf_pages: usize,
    file_pattern: &str,
    detext: bool,
    google_key: &Path,
) -> Result<(), String> {
    let re = Regex::new(&format!("^(?:{file_pattern})$")).map_err(|e| e.to_string())?;
    let mut file_paths: Vec<PathBuf> = if dir_path.is_file() {
        vec![dir_path.to_path_buf()]
    } else {
        let mut fps: Vec<PathBuf> = fs::read_dir(dir_path)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|n| re.is_match(n))
            })
            .collect();
        fps.sort();
        fps
    };
    file_paths.retain(|f| {
        let s = f.to_string_lossy();
        !(s.ends_with("_detexted.pdf") || s.ends_with("_tiny.pdf"))
    });
    for fp in file_paths {
        if small_pdf_pages == 1 {
            split_to_images_and_ocr(&fp, google_key)?;
        } else {
            split_and_ocr_on_drive(&fp, google_key, small_pdf_pages, 1, None, detext)?;
        }
    }
    if dir_path.to_string_lossy().starts_with("/media/vvasuki/vData/text/granthasangrahaH/") {
        clear_tmp_files(Path::new("/media/vvasuki/vData/text/granthasangrahaH/"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_drive_ocr_markdown_pure() {
        let raw = "Hello **world** \\[1\\]\n<span>keep</span>\n\n[image1]: <data:image/png;base64,AAA>\n![][image1]";
        let cleaned = clean_drive_ocr_markdown_pure(raw, &[], true);
        assert_eq!(cleaned, "Hello world [1]\nkeep");
    }

    #[test]
    fn test_clean_drive_ocr_markdown_translit_tamil() {
        let raw = "नमस्ते தமிழ்";
        let out = clean_drive_ocr_markdown(raw, true, false, &[], true);
        assert!(out.starts_with("नमस्ते"));
    }

    #[test]
    fn test_expand_segment_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        fs::write(d.join("seg_0011-0020.pdf"), b"%PDF").unwrap();
        fs::write(d.join("seg_0001-0010.pdf"), b"%PDF").unwrap();
        fs::write(d.join("seg_0001-0010.pdf.txt"), b"done").unwrap();
        let segs = expand_segment_paths(&[d.to_path_buf(), d.join("seg_0001-0010.pdf")]).unwrap();
        assert_eq!(segs, vec![d.join("seg_0001-0010.pdf"), d.join("seg_0011-0020.pdf")]);
    }

    #[test]
    fn test_is_valid_ocr_segment_txt() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing.txt");
        assert!(!is_valid_ocr_segment_txt(&missing));
        let empty = tmp.path().join("empty.txt");
        fs::write(&empty, "").unwrap();
        assert!(!is_valid_ocr_segment_txt(&empty));
        let poisoned = tmp.path().join("poisoned.txt");
        fs::write(&poisoned, "text\n[[?? OCR_TIMEOUT seg_001.pdf]]\n").unwrap();
        assert!(!is_valid_ocr_segment_txt(&poisoned));
        let good = tmp.path().join("good.txt");
        fs::write(&good, "Valid OCR output.").unwrap();
        assert!(is_valid_ocr_segment_txt(&good));
    }
}
