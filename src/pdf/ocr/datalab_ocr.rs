//! Local staging, Kaggle GPU launcher, and result loader for Datalab OCR (`surya-ocr-2` / `chandra-ocr-2`).

use super::kaggle_common::{
    kaggle_workers_dir, render_target_images, split_two_column_rgb, stage_kaggle_kernel,
    upsert_kaggle_dataset, write_dataset_metadata, PdfPageTarget,
};
use image::imageops::FilterType;
use image::{ImageFormat, RgbImage};
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const DEFAULT_DATALAB_MODEL: &str = "datalab-to/surya-ocr-2";
pub const DEFAULT_DATALAB_DATASET_ID: &str = "vishvasvasuki/datalab-ocr-batch";
pub const DEFAULT_DATALAB_KERNEL_ID: &str = "vishvasvasuki/datalab-ocr-infer";
pub const DEFAULT_MAX_PIXELS: usize = 1_800_000;
pub const DEFAULT_MAX_NEW_TOKENS: usize = 3072;
pub const DEFAULT_RESULTS_NAME: &str = "datalab_ocr_results.jsonl";
pub const COLAB_NOTEBOOK_NAME: &str = "datalab_ocr_colab.ipynb";
pub const DEFAULT_COLAB_ZIP_NAME: &str = "datalab_ocr_batch.zip";
pub const COLAB_DRIVE_DIR: &str = "datalab_ocr";

pub fn resolve_model_id(model: &str) -> String {
    match model.trim().to_lowercase().as_str() {
        "" | "surya" | "surya-ocr-2" => "datalab-to/surya-ocr-2".to_string(),
        "surya-2.5" | "surya-ocr-2.5" => "datalab-to/surya-ocr-2.5".to_string(),
        "chandra" | "chandra-ocr-2" => "datalab-to/chandra-ocr-2".to_string(),
        _ => model.to_string(),
    }
}

pub const SURYA_PROMPT: &str =
    "OCR this image to HTML. Each block is a div with data-label and data-bbox (x0 y0 x1 y1, normalized 0-1000).";

pub const CHANDRA_OCR_LAYOUT_PROMPT: &str = r#"OCR this image to HTML, arranged as layout blocks.  Each layout block should be a div with the data-bbox attribute representing the bounding box of the block in x0 y0 x1 y1 format.  Bboxes are normalized 0-1000. The data-label attribute is the label for the block.

Use the following labels:
- Caption
- Footnote
- Equation-Block
- List-Group
- Page-Header
- Page-Footer
- Image
- Section-Header
- Table
- Text
- Complex-Block
- Code-Block
- Form
- Table-Of-Contents
- Figure
- Chemical-Block
- Diagram
- Bibliography
- Blank-Page

Only use these tags ['math', 'br', 'i', 'b', 'u', 'del', 'sup', 'sub', 'table', 'tr', 'td', 'p', 'th', 'div', 'pre', 'h1', 'h2', 'h3', 'h4', 'h5', 'ul', 'ol', 'li', 'input', 'a', 'span', 'img', 'hr', 'tbody', 'small', 'caption', 'strong', 'thead', 'big', 'code', 'chem'], and these attributes ['class', 'colspan', 'rowspan', 'display', 'checked', 'type', 'border', 'value', 'style', 'href', 'alt', 'align', 'data-bbox', 'data-label'].

Guidelines:
* Inline math: Surround math with <math>...</math> tags. Math expressions should be rendered in KaTeX-compatible LaTeX. Use display for block math.
* Tables: Use colspan and rowspan attributes to match table structure.
* Formatting: Maintain consistent formatting with the image, including spacing, indentation, subscripts/superscripts, and special characters.
* Images: Include a description of any images in the alt attribute of an <img> tag. Do not fill out the src property. Describe in detail inside the div tag. Also convert charts to high fidelity data, and convert diagrams to mermaid.
* Forms: Mark checkboxes and radio buttons properly.
* Text: join lines together properly into paragraphs using <p>...</p> tags.  Use <br> tags for line breaks within paragraphs, but only when absolutely necessary to maintain meaning.
* Chemistry: Use <chem>...</chem> tags for chemical formulas with reactive SMILES.
* Lists: Preserve indents and proper list markers.
* Use the simplest possible HTML structure that accurately represents the content of the block.
* Make sure the text is accurate and easy for a human to read and interpret.  Reading order should be correct and natural."#;

pub fn default_prompt_for_model(model_id: &str) -> String {
    if model_id.to_lowercase().contains("chandra") {
        CHANDRA_OCR_LAYOUT_PROMPT.to_string()
    } else {
        SURYA_PROMPT.to_string()
    }
}

fn parse_surya_special_tokens(raw_html: &str) -> Option<(Vec<Value>, bool)> {
    static TOK_RE: OnceLock<Regex> = OnceLock::new();
    static WS_RE: OnceLock<Regex> = OnceLock::new();
    let tok_re = TOK_RE.get_or_init(|| {
        Regex::new(r"<\|([^|>]+)\|><\|(\d+)\|><\|(\d+)\|><\|(\d+)\|><\|(\d+)\|>").unwrap()
    });
    let ws_re = WS_RE.get_or_init(|| Regex::new(r"\s+").unwrap());

    let matches: Vec<_> = tok_re.find_iter(raw_html).collect();
    if matches.is_empty() {
        return None;
    }

    let mut parsed_spans: Vec<(String, i64, i64, i64, i64, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut max_y0: i64 = -1;
    let mut repeats: usize = 0;
    let mut wrapped = false;

    for (idx, m) in matches.iter().enumerate() {
        let caps = tok_re.captures(m.as_str()).unwrap();
        let label = caps.get(1).unwrap().as_str().trim().to_string();
        let x0: i64 = caps.get(2).unwrap().as_str().parse().unwrap_or(0);
        let y0: i64 = caps.get(3).unwrap().as_str().parse().unwrap_or(0);
        let x1: i64 = caps.get(4).unwrap().as_str().parse().unwrap_or(0);
        let y1: i64 = caps.get(5).unwrap().as_str().parse().unwrap_or(0);
        let body_start = m.end();
        let body_end = matches.get(idx + 1).map_or(raw_html.len(), |nm| nm.start());
        let body_html = &raw_html[body_start..body_end];
        let frag = Html::parse_fragment(body_html);
        let raw_txt: String = frag.root_element().text().collect::<Vec<_>>().join(" ");
        let text = ws_re.replace_all(&raw_txt, " ").trim().to_string();
        if text.is_empty() {
            continue;
        }

        if max_y0 > 650 && y0 < 250 && parsed_spans.len() >= 3 {
            wrapped = true;
            break;
        }
        if y0 > max_y0 {
            max_y0 = y0;
        }
        if text.chars().count() >= 15 && !seen.insert(text.clone()) {
            repeats += 1;
            if repeats >= 3 {
                wrapped = true;
                break;
            }
            continue;
        }
        parsed_spans.push((label, x0, y0, x1, y1, text));
    }

    // Sort by (y0, x0) and merge horizontally-aligned tokens on the same line (|dy| <= 20)
    parsed_spans.sort_by_key(|s| (s.2, s.1));
    let mut rows: Vec<Vec<(String, i64, i64, i64, i64, String)>> = Vec::new();
    for sp in parsed_spans {
        if let Some(last_row) = rows.last_mut() {
            let row_y0 = last_row[0].2;
            if (sp.2 - row_y0).abs() <= 20 {
                last_row.push(sp);
                continue;
            }
        }
        rows.push(vec![sp]);
    }

    let mut blocks = Vec::new();
    let mut last_line = String::new();
    for mut row in rows {
        row.sort_by_key(|s| s.1);
        let joined = row
            .iter()
            .map(|s| s.5.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if joined.is_empty() || joined == last_line {
            continue;
        }
        last_line = joined.clone();
        let all_hf = row.iter().all(|s| {
            let l = s.0.to_lowercase();
            l.contains("header") || l.contains("footer")
        });
        let label = if all_hf {
            row[0].0.clone()
        } else {
            row.iter()
                .find(|s| {
                    let l = s.0.to_lowercase();
                    !l.contains("header") && !l.contains("footer")
                })
                .map_or_else(|| "Text".to_string(), |s| s.0.clone())
        };
        let min_x0 = row.iter().map(|s| s.1).min().unwrap_or(0);
        let min_y0 = row.iter().map(|s| s.2).min().unwrap_or(0);
        let max_x1 = row.iter().map(|s| s.3).max().unwrap_or(0);
        let max_y1 = row.iter().map(|s| s.4).max().unwrap_or(0);
        blocks.push(json!({
            "label": label,
            "bbox": [min_x0, min_y0, max_x1, max_y1],
            "text": joined,
        }));
    }
    Some((blocks, wrapped))
}

pub fn parse_datalab_html(raw_html: &str) -> (Vec<Value>, bool) {
    if let Some(res) = parse_surya_special_tokens(raw_html) {
        return res;
    }
    let doc = Html::parse_fragment(raw_html);
    let div_sel = Selector::parse("div[data-label], div[data-bbox]").unwrap();
    let divs: Vec<_> = doc.select(&div_sel).collect();
    let els: Vec<_> = if !divs.is_empty() {
        divs
    } else {
        let fallback_sel = Selector::parse("div, p, h1, h2, h3, h4, li").unwrap();
        doc.select(&fallback_sel).collect()
    };
    let mut blocks = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut repeats = 0usize;
    for el in els {
        let label = el
            .value()
            .attr("data-label")
            .unwrap_or_else(|| el.value().name())
            .to_string();
        let text: String = el.text().collect::<Vec<_>>().join("").trim().to_string();
        if text.is_empty() {
            continue;
        }
        if !seen.insert(text.clone()) && text.chars().count() >= 15 {
            repeats += 1;
            continue;
        }
        blocks.push(json!({"label": label, "text": text}));
    }
    (blocks, repeats >= 1)
}

pub fn blocks_to_text(blocks: &[Value], skip_headers_footers: bool) -> String {
    let mut out = Vec::new();
    for b in blocks {
        let lbl = b["label"].as_str().unwrap_or("").to_lowercase();
        if skip_headers_footers && (lbl.contains("header") || lbl.contains("footer")) {
            continue;
        }
        if let Some(t) = b["text"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            out.push(t.to_string());
        }
    }
    out.join("\n\n")
}

pub fn stage_datalab_ocr_dataset(
    targets: &[PdfPageTarget],
    staging_dir: &Path,
    dataset_id: &str,
    model: &str,
    backend: &str,
    dpi: u32,
    split_two_column: bool,
    max_pixels: usize,
    max_new_tokens: usize,
    max_model_len: usize,
    push: bool,
    wait_ready: bool,
    version_msg: &str,
) -> Result<PathBuf, String> {
    let model_id = resolve_model_id(model);
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(staging_dir.join("pages")).map_err(|e| e.to_string())?;

    let mut items = Vec::new();
    let mut save_page = |mut im: RgbImage, page_id: &str, doc_id: &str, pno: Option<usize>, side: &str| -> Result<(), String> {
        let (w, h) = (im.width() as usize, im.height() as usize);
        if w * h > max_pixels {
            let sc = (max_pixels as f64 / (w * h) as f64).sqrt();
            let nw = (((w as f64 * sc) / 32.0).round() as u32 * 32).max(32);
            let nh = (((h as f64 * sc) / 32.0).round() as u32 * 32).max(32);
            im = image::imageops::resize(&im, nw, nh, FilterType::Lanczos3);
        }
        let rel = format!("pages/{page_id}.jpg");
        let dest = staging_dir.join(&rel);
        im.save_with_format(&dest, ImageFormat::Jpeg).map_err(|e| e.to_string())?;
        items.push(json!({
            "page_id": page_id,
            "doc_id": doc_id,
            "page": pno,
            "side": side,
            "image_rel": rel,
        }));
        Ok(())
    };

    for (base_id, doc_id, pno, rgb) in render_target_images(targets, dpi)? {
        if split_two_column {
            let (l, r) = split_two_column_rgb(rgb);
            save_page(l, &format!("{base_id}_L"), &doc_id, pno, "left")?;
            save_page(r, &format!("{base_id}_R"), &doc_id, pno, "right")?;
        } else {
            save_page(rgb, &base_id, &doc_id, pno, "full")?;
        }
    }

    let manifest = json!({
        "model_id": model_id,
        "backend": backend,
        "max_pixels": max_pixels,
        "max_new_tokens": max_new_tokens,
        "max_model_len": max_model_len,
        "prompt": default_prompt_for_model(&model_id),
        "items": items,
    });
    fs::write(
        staging_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    write_dataset_metadata(staging_dir, dataset_id, "CC0-1.0")?;
    if push {
        upsert_kaggle_dataset(staging_dir, dataset_id, version_msg, wait_ready, 180)?;
    }
    Ok(staging_dir.to_path_buf())
}

pub fn push_datalab_kernel(
    kernel_stage_dir: &Path,
    dataset_id: &str,
    kernel_id: &str,
    machine_shape: &str,
    push: bool,
) -> Result<PathBuf, String> {
    let dir = kaggle_workers_dir();
    stage_kaggle_kernel(
        kernel_stage_dir,
        &dir.join("infer_datalab_ocr.py"),
        &dir.join("datalab-ocr-kernel-metadata.json"),
        dataset_id,
        kernel_id,
        machine_shape,
        push,
    )
}

pub fn load_datalab_ocr_results(
    results_jsonl_path: &Path,
    skip_headers_footers: bool,
) -> Result<Vec<Value>, String> {
    let raw = fs::read_to_string(results_jsonl_path).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut rec: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        if rec["status"].as_str() == Some("ok") {
            let needs_reparse = rec.get("blocks").and_then(|v| v.as_array()).is_none_or(|a| {
                a.is_empty()
                    || (a.len() == 1
                        && rec["raw_html"].as_str().is_some_and(|h| h.contains("<|")))
            });
            if needs_reparse {
                if let Some(html) = rec["raw_html"].as_str() {
                    let (blocks, wrapped) = parse_datalab_html(html);
                    rec["blocks"] = Value::Array(blocks);
                    rec["wrapped_loop"] = Value::Bool(wrapped);
                }
            }
            let clean = if let Some(blocks) = rec["blocks"].as_array() {
                blocks_to_text(blocks, skip_headers_footers)
            } else {
                rec["text"].as_str().unwrap_or("").trim().to_string()
            };
            rec["clean_text"] = Value::String(clean);
        }
        rows.push(rec);
    }
    Ok(rows)
}

pub fn export_results_to_markdown(
    results_jsonl_path: &Path,
    dest_md: &Path,
    title: Option<&str>,
    skip_headers_footers: bool,
    include_page_markers: bool,
) -> Result<PathBuf, String> {
    let rows = load_datalab_ocr_results(results_jsonl_path, skip_headers_footers)?;
    let mut parts = Vec::new();
    if let Some(t) = title {
        parts.push(format!("+++\ntitle = \"{t}\"\n+++"));
    }
    for r in rows {
        if r["status"].as_str() != Some("ok") {
            continue;
        }
        if include_page_markers {
            if let Some(pno) = r["page"].as_u64() {
                parts.push(format!("[[P{pno:03}]]"));
            }
        }
        let txt = r["clean_text"].as_str().unwrap_or("").trim();
        if !txt.is_empty() {
            parts.push(txt.to_string());
        }
    }
    if let Some(parent) = dest_md.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(dest_md, format!("{}\n", parts.join("\n\n"))).map_err(|e| e.to_string())?;
    Ok(dest_md.to_path_buf())
}

pub fn zip_staged_dataset(staging_dir: &Path, zip_path: Option<&Path>) -> Result<PathBuf, String> {
    let mut extra = std::collections::BTreeMap::new();
    extra.insert(
        "infer_datalab_ocr.py".to_string(),
        kaggle_workers_dir().join("infer_datalab_ocr.py"),
    );
    crate::remote_jobs::zip_batch(
        staging_dir,
        zip_path,
        DEFAULT_COLAB_ZIP_NAME,
        &extra,
        &std::collections::BTreeMap::new(),
        &[".zip", ".ipynb"],
        &["infer_datalab_ocr.py"],
    )
}

pub fn build_colab_notebook(
    dest_path: &Path,
    batch_name: &str,
    zip_name: &str,
    n_pages: usize,
    model_id: &str,
) -> Result<PathBuf, String> {
    let slug = crate::remote_jobs::batch_slug(batch_name, "datalab_ocr_batch");
    let args = vec![
        "{BATCH}/manifest.json".into(),
        "--out-dir".into(),
        "{OUT}".into(),
        "--resume".into(),
    ];
    let summary = format!("`{n_pages}` page(s) · model `{model_id}` · archive `{zip_name}`");
    let out_dir = format!("/content/drive/MyDrive/{COLAB_DRIVE_DIR}/{slug}");
    let results_zip = format!("{slug}_results.zip");
    let drive_dir = format!("MyDrive/{COLAB_DRIVE_DIR}");
    let mut notes = vec![
        "Each page is flushed immediately to Drive (`datalab_ocr_results.jsonl`) and resumed via `--resume`.".into(),
    ];
    if model_id.to_lowercase().contains("chandra") {
        notes.push("Warning: `chandra-ocr-2` (~5.3B) is tuned for Kaggle 2xT4; prefer `surya-ocr-2` or `mitra-sanskrit-ocr` on a single Colab T4.".into());
    }
    crate::remote_jobs::build_colab_notebook(
        dest_path,
        &format!("Datalab OCR — `{batch_name}`"),
        "infer_datalab_ocr.py",
        &args,
        Some(batch_name),
        &summary,
        zip_name,
        &out_dir,
        Some(&results_zip),
        &[],
        &notes,
        &drive_dir,
    )
}

pub fn prepare_colab_batch(
    staging_dir: &Path,
    batch_name: Option<&str>,
    drive_upload: bool,
    drive_key: Option<&str>,
) -> Result<crate::remote_jobs::ColabBatch, String> {
    if !staging_dir.is_dir() {
        return Err(format!("Missing staging dir {}", staging_dir.display()));
    }
    let manifest_fp = staging_dir.join("manifest.json");
    let manifest = if manifest_fp.is_file() {
        fs::read_to_string(&manifest_fp)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap_or_else(|| json!({}))
    } else {
        json!({})
    };
    let n_pages = manifest["items"].as_array().map(|a| a.len()).unwrap_or(0);
    let model_id = manifest["model_id"].as_str().unwrap_or(DEFAULT_DATALAB_MODEL);
    let bname = batch_name
        .map(str::to_string)
        .unwrap_or_else(|| {
            staging_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("datalab-ocr-batch")
                .to_string()
        });
    let zip_name = match batch_name {
        Some(bn) => format!("{}_batch.zip", crate::remote_jobs::batch_slug(bn, "datalab_ocr")),
        None => DEFAULT_COLAB_ZIP_NAME.to_string(),
    };
    let zp = zip_staged_dataset(staging_dir, Some(&staging_dir.join(&zip_name)))?;
    let nb = build_colab_notebook(
        &staging_dir.join(COLAB_NOTEBOOK_NAME),
        &bname,
        zp.file_name().and_then(|s| s.to_str()).unwrap_or(DEFAULT_COLAB_ZIP_NAME),
        n_pages,
        model_id,
    )?;
    let drive_file_ids = if drive_upload {
        let key = drive_key
            .map(str::to_string)
            .unwrap_or_else(crate::remote_jobs::default_google_key);
        crate::remote_jobs::upload_to_drive(&[zp.clone(), nb.clone()], Some(Path::new(&key)))?
    } else {
        Vec::new()
    };
    Ok(crate::remote_jobs::ColabBatch {
        staging_dir: staging_dir.to_path_buf(),
        zip_path: zp,
        notebook_path: nb,
        drive_file_ids,
    })
}

pub fn load_colab_results_zip(
    zip_path: &Path,
    dest_dir: Option<&Path>,
    skip_headers_footers: bool,
) -> Result<Vec<Value>, String> {
    let out_dir = crate::remote_jobs::unpack_results(zip_path, dest_dir)?;
    load_datalab_ocr_results(&out_dir.join(DEFAULT_RESULTS_NAME), skip_headers_footers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_and_parse_datalab_html() {
        assert_eq!(resolve_model_id("surya"), "datalab-to/surya-ocr-2");
        assert_eq!(resolve_model_id("chandra"), "datalab-to/chandra-ocr-2");
        assert_eq!(resolve_model_id("custom/repo"), "custom/repo");

        let raw = r#"
<div data-bbox="200 40 700 80" data-label="Page-Header"><p>PASPASĀHNIKA</p></div>
<div data-bbox="100 120 880 300" data-label="Text"><p>First paragraph of Mahābhāṣya commentary.</p></div>
<div data-bbox="100 350 880 600" data-label="Text"><p>अथ शब्दानुशासनम् । अथेत्ययं शब्दोऽधिकारार्थः ।</p></div>
<div data-bbox="100 720 880 860" data-label="Footnote"><p>1. Cf. Kaiyaṭa Pradīpa.</p></div>
<div data-bbox="450 900 520 940" data-label="Page-Footer"><p>9</p></div>
<div data-bbox="100 120 880 300" data-label="Text"><p>First paragraph of Mahābhāṣya commentary.</p></div>"#;
        let (blocks, wrapped) = parse_datalab_html(raw);
        assert!(wrapped);
        assert_eq!(blocks.len(), 5);
        let full = blocks_to_text(&blocks, false);
        assert!(full.contains("PASPASĀHNIKA"));
        let clean = blocks_to_text(&blocks, true);
        assert!(!clean.contains("PASPASĀHNIKA"));
        assert!(clean.contains("Cf. Kaiyaṭa Pradīpa"));
    }

    #[test]
    fn test_parse_surya_25_special_tokens_row_merge_and_dedup() {
        assert_eq!(resolve_model_id("surya-2.5"), "datalab-to/surya-ocr-2.5");
        let raw = r#"
<|Page-Header|><|100|><|71|><|683|><|100|><p>ಸೂತ್ರಂ - ಇರುವರೈಯುಂ ತಿರುತ್ತುವದುಮುಪದೇಶತ್ತಾಲೇ</p>
<|Page-Header|><|850|><|71|><|933|><|97|><p>|| ೧೧ ||</p>
<|Text|><|100|><|160|><|933|><|245|><p>ತಾತ್ಪರ್ಯ - ಜಗನ್ಮಾತೆಯಾದ ಲಕ್ಷ್ಮಿಯು ಸ್ವತಂತ್ರನಾದ ತನ್ನ ಪತಿಯನ್ನೂ ಉಪದೇಶದಿಂದ ಸ್ವಾಧೀನಪಡಿಸಿಕೊಳ್ಳುವಳು.</p>
<|Text|><|100|><|162|><|933|><|245|><p>ತಾತ್ಪರ್ಯ - ಜಗನ್ಮಾತೆಯಾದ ಲಕ್ಷ್ಮಿಯು ಸ್ವತಂತ್ರನಾದ ತನ್ನ ಪತಿಯನ್ನೂ ಉಪದೇಶದಿಂದ ಸ್ವಾಧೀನಪಡಿಸಿಕೊಳ್ಳುವಳು.</p>
<|Text|><|100|><|700|><|900|><|750|><p>ಶ್ಲೋಕಃ - * ಉಪದೇಶೇನ ಸಾ ಲಕ್ಷ್ಮೀಃ</p>
<|Text|><|100|><|100|><|500|><|130|><p>wrapped header repeated</p>
"#;
        let (blocks, wrapped) = parse_datalab_html(raw);
        assert!(wrapped);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0]["label"], "Page-Header");
        assert_eq!(
            blocks[0]["text"],
            "ಸೂತ್ರಂ - ಇರುವರೈಯುಂ ತಿರುತ್ತುವದುಮುಪದೇಶತ್ತಾಲೇ || ೧೧ ||"
        );
        assert_eq!(blocks[0]["bbox"], json!([100, 71, 933, 100]));
        assert_eq!(blocks[2]["text"], "ಶ್ಲೋಕಃ - * ಉಪದೇಶೇನ ಸಾ ಲಕ್ಷ್ಮೀಃ");

        let tmp = tempfile::tempdir().unwrap();
        let jp = tmp.path().join("res.jsonl");
        fs::write(
            &jp,
            serde_json::to_string(&json!({
                "page_id": "p1",
                "status": "ok",
                "blocks": [{"label": "Text", "text": raw}],
                "raw_html": raw,
            }))
            .unwrap()
                + "\n",
        )
        .unwrap();
        let loaded = load_datalab_ocr_results(&jp, false).unwrap();
        assert_eq!(loaded[0]["blocks"].as_array().unwrap().len(), 3);
        assert!(loaded[0]["clean_text"]
            .as_str()
            .unwrap()
            .contains("|| ೧೧ ||"));
    }

    #[test]
    fn test_stage_push_and_export_datalab() {
        let tmp = tempfile::tempdir().unwrap();
        let kdir = push_datalab_kernel(
            &tmp.path().join("k"),
            "vishvasvasuki/test-datalab-batch",
            "vishvasvasuki/test-datalab-infer",
            "NvidiaTeslaT4",
            false,
        )
        .unwrap();
        assert!(kdir.join("infer_datalab_ocr.py").is_file());
        let src_img = tmp.path().join("sample.png");
        image::RgbImage::from_pixel(2400, 1800, image::Rgb([255, 255, 255]))
            .save(&src_img)
            .unwrap();
        let st = stage_datalab_ocr_dataset(
            &[PdfPageTarget {
                doc_id: "sample".into(),
                source_path: src_img,
                pages: vec![],
            }],
            &tmp.path().join("stage"),
            "vishvasvasuki/test-datalab",
            "chandra",
            "vllm",
            220,
            false,
            DEFAULT_MAX_PIXELS,
            DEFAULT_MAX_NEW_TOKENS,
            8192,
            false,
            false,
            "msg",
        )
        .unwrap();
        let manifest: Value = serde_json::from_str(&fs::read_to_string(st.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["model_id"], "datalab-to/chandra-ocr-2");
        assert!(manifest["prompt"].as_str().unwrap().contains("OCR this image to HTML, arranged as layout blocks"));
        let batch = prepare_colab_batch(&st, Some("datalab p1"), false, None).unwrap();
        assert!(batch.zip_path.is_file());
        assert_eq!(batch.notebook_path.file_name().unwrap(), COLAB_NOTEBOOK_NAME);
    }
}

