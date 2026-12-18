//! Local staging, Kaggle kernel launcher, Colab packager, and result loader for `MuseMesh/sansar-ocr-2b`.

use super::kaggle_common::{
    kaggle_workers_dir, render_target_images, split_two_column_rgb, stage_kaggle_kernel,
    upsert_kaggle_dataset, write_dataset_metadata, PdfPageTarget,
};
use crate::remote_jobs::{
    batch_slug, build_colab_notebook as build_rj_colab_notebook, default_google_key,
    unpack_results, upload_to_drive, zip_batch, ColabBatch,
};
use image::imageops::{crop_imm, resize, FilterType};
use image::{ImageFormat, RgbImage};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_SANSAR_MODEL: &str = "MuseMesh/sansar-ocr-2b";
pub const DEFAULT_SANSAR_REVISION: &str = "v0.1.0";
pub const DEFAULT_SANSAR_DATASET_ID: &str = "vishvasvasuki/sansar-ocr-2b-batch";
pub const DEFAULT_SANSAR_KERNEL_ID: &str = "vishvasvasuki/sansar-ocr-2b-infer";
pub const SANSAR_PROMPT: &str =
    "Transcribe all the text printed on this page exactly as printed, in reading order, line by line. Output only the text.";
pub const DEFAULT_MAX_PIXELS: usize = 1_800_000;
pub const DEFAULT_MAX_NEW_TOKENS: usize = 3072;
pub const COLAB_NOTEBOOK_NAME: &str = "sansar_ocr_colab.ipynb";
pub const DEFAULT_COLAB_ZIP_NAME: &str = "sansar_ocr_batch.zip";
pub const COLAB_DRIVE_DIR: &str = "sansar_ocr";

pub fn trim_page_margins(im: &RgbImage, pad: u32, thr_delta: i32) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let sw = (w / 4).max(1);
    let sh = (h / 4).max(1);
    let gray = image::imageops::grayscale(im);
    let small = resize(&gray, sw, sh, FilterType::Triangle);
    let mut vals: Vec<u8> = small.as_raw().clone();
    vals.sort_unstable();
    let paper = vals[((vals.len().saturating_sub(1)) as f64 * 0.90).round() as usize] as i32;
    let thr = paper - thr_delta;

    let mut rows = Vec::new();
    for y in 0..sh {
        let mut ink = 0usize;
        for x in 0..sw {
            if (small.get_pixel(x, y)[0] as i32) < thr {
                ink += 1;
            }
        }
        if (ink as f64 / sw as f64) > 0.003 {
            rows.push(y);
        }
    }
    let mut cols = Vec::new();
    for x in 0..sw {
        let mut ink = 0usize;
        for y in 0..sh {
            if (small.get_pixel(x, y)[0] as i32) < thr {
                ink += 1;
            }
        }
        if (ink as f64 / sh as f64) > 0.003 {
            cols.push(x);
        }
    }
    if rows.len() < 2 || cols.len() < 2 {
        return im.clone();
    }
    let y0 = rows[0] * 4;
    let y1 = (rows[rows.len() - 1] + 1) * 4;
    let x0 = cols[0] * 4;
    let x1 = (cols[cols.len() - 1] + 1) * 4;
    if ((x1 - x0) as f64 * (y1 - y0) as f64) < 0.15 * (w as f64 * h as f64) {
        return im.clone();
    }
    let cx0 = x0.saturating_sub(pad);
    let cy0 = y0.saturating_sub(pad);
    let cx1 = (x1 + pad).min(w);
    let cy1 = (y1 + pad).min(h);
    crop_imm(im, cx0, cy0, (cx1 - cx0).max(1), (cy1 - cy0).max(1)).to_image()
}

pub fn fit_page_pixels(im: &RgbImage, max_pixels: usize, min_side: u32, mult: u32) -> RgbImage {
    let (w, h) = (im.width(), im.height());
    let s = 1.0f64.min((max_pixels as f64 / (w as f64 * h as f64)).sqrt());
    let nw = (((w as f64 * s) as u32) / mult * mult).max(min_side);
    let nh = (((h as f64 * s) as u32) / mult * mult).max(min_side);
    if (nw, nh) != (w, h) {
        let filt = if s < 1.0 { FilterType::Lanczos3 } else { FilterType::CatmullRom };
        resize(im, nw, nh, filt)
    } else {
        im.clone()
    }
}

pub fn prepare_sansar_page(im: &RgbImage, max_pixels: usize) -> RgbImage {
    let trimmed = trim_page_margins(im, 24, 60);
    fit_page_pixels(&trimmed, max_pixels, 64, 32)
}

#[allow(clippy::too_many_arguments)]
pub fn stage_sansar_ocr_dataset(
    targets: &[PdfPageTarget],
    staging_dir: &Path,
    dataset_id: &str,
    dpi: u32,
    pretrim: bool,
    split_two_column: bool,
    model_id: &str,
    revision: &str,
    max_new_tokens: usize,
    dtype: &str,
    push: bool,
    version_msg: &str,
) -> Result<PathBuf, String> {
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(staging_dir.join("pages")).map_err(|e| e.to_string())?;

    let mut items = Vec::new();
    let mut save_prepared = |rgb: RgbImage, page_id: &str, doc_id: &str, pno: Option<usize>, side: &str| -> Result<(), String> {
        let prepared = if pretrim {
            prepare_sansar_page(&rgb, DEFAULT_MAX_PIXELS)
        } else {
            rgb
        };
        let rel = format!("pages/{page_id}.jpg");
        prepared
            .save_with_format(staging_dir.join(&rel), ImageFormat::Jpeg)
            .map_err(|e| e.to_string())?;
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
            save_prepared(l, &format!("{base_id}_L"), &doc_id, pno, "left")?;
            save_prepared(r, &format!("{base_id}_R"), &doc_id, pno, "right")?;
        } else {
            save_prepared(rgb, &base_id, &doc_id, pno, "full")?;
        }
    }

    let manifest = json!({
        "model_id": model_id,
        "revision": revision,
        "max_new_tokens": max_new_tokens,
        "dtype": dtype,
        "prompt": SANSAR_PROMPT,
        "items": items,
    });
    fs::write(
        staging_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    write_dataset_metadata(staging_dir, dataset_id, "CC0-1.0")?;
    if push {
        upsert_kaggle_dataset(staging_dir, dataset_id, version_msg, true, 180)?;
    }
    Ok(staging_dir.to_path_buf())
}

pub fn push_sansar_kernel(
    kernel_stage_dir: &Path,
    dataset_id: &str,
    kernel_id: &str,
    machine_shape: &str,
    push: bool,
) -> Result<PathBuf, String> {
    let dir = kaggle_workers_dir();
    stage_kaggle_kernel(
        kernel_stage_dir,
        &dir.join("infer_sansar_ocr.py"),
        &dir.join("sansar-ocr-kernel-metadata.json"),
        dataset_id,
        kernel_id,
        machine_shape,
        push,
    )
}

pub fn zip_staged_dataset(staging_dir: &Path, zip_path: Option<&Path>) -> Result<PathBuf, String> {
    let mut extra = BTreeMap::new();
    extra.insert(
        "infer_sansar_ocr.py".to_string(),
        kaggle_workers_dir().join("infer_sansar_ocr.py"),
    );
    zip_batch(
        staging_dir,
        zip_path,
        DEFAULT_COLAB_ZIP_NAME,
        &extra,
        &BTreeMap::new(),
        &[".zip", ".ipynb"],
        &["infer_sansar_ocr.py"],
    )
}

pub fn build_colab_notebook(
    dest_path: &Path,
    batch_name: &str,
    zip_name: &str,
    n_pages: usize,
    model_id: &str,
    revision: &str,
) -> Result<PathBuf, String> {
    let slug = batch_slug(batch_name, "sansar_ocr_batch");
    let args = vec![
        "--input-dir".into(),
        "{BATCH}".into(),
        "--out-dir".into(),
        "{OUT}".into(),
        "--resume".into(),
    ];
    let summary = format!("`{n_pages}` page(s) · model `{model_id}@{revision}` · archive `{zip_name}`");
    let out_dir = format!("/content/drive/MyDrive/{COLAB_DRIVE_DIR}/{slug}");
    let results_zip = format!("{slug}_results.zip");
    let drive_dir = format!("MyDrive/{COLAB_DRIVE_DIR}");
    build_rj_colab_notebook(
        dest_path,
        &format!("Sansar OCR 2B — `{batch_name}`"),
        "infer_sansar_ocr.py",
        &args,
        Some(batch_name),
        &summary,
        zip_name,
        &out_dir,
        Some(&results_zip),
        &[],
        &[],
        &drive_dir,
    )
}

pub fn prepare_colab_batch(
    staging_dir: &Path,
    batch_name: Option<&str>,
    drive_upload: bool,
    drive_key: Option<&str>,
) -> Result<ColabBatch, String> {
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
    let model_id = manifest["model_id"].as_str().unwrap_or(DEFAULT_SANSAR_MODEL);
    let revision = manifest["revision"].as_str().unwrap_or(DEFAULT_SANSAR_REVISION);
    let bname = batch_name
        .map(str::to_string)
        .unwrap_or_else(|| {
            staging_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("sansar-ocr-batch")
                .to_string()
        });
    let zip_name = match batch_name {
        Some(bn) => format!("{}_batch.zip", batch_slug(bn, "sansar_ocr")),
        None => DEFAULT_COLAB_ZIP_NAME.to_string(),
    };
    let zp = zip_staged_dataset(staging_dir, Some(&staging_dir.join(&zip_name)))?;
    let nb = build_colab_notebook(
        &staging_dir.join(COLAB_NOTEBOOK_NAME),
        &bname,
        zp.file_name().and_then(|s| s.to_str()).unwrap_or(DEFAULT_COLAB_ZIP_NAME),
        n_pages,
        model_id,
        revision,
    )?;
    let drive_file_ids = if drive_upload {
        let key = drive_key.map(str::to_string).unwrap_or_else(default_google_key);
        upload_to_drive(&[zp.clone(), nb.clone()], Some(Path::new(&key)))?
    } else {
        Vec::new()
    };
    Ok(ColabBatch {
        staging_dir: staging_dir.to_path_buf(),
        zip_path: zp,
        notebook_path: nb,
        drive_file_ids,
    })
}

pub fn detect_repeat_loop(text: &str, min_repeats: usize) -> bool {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| l.chars().count() >= 12)
        .collect();
    if lines.len() < min_repeats {
        return false;
    }
    let mut run = 1usize;
    for i in 1..lines.len() {
        if lines[i] == lines[i - 1] {
            run += 1;
            if run >= min_repeats {
                return true;
            }
        } else {
            run = 1;
        }
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let start = lines.len().saturating_sub(min_repeats * 2);
    for &ln in &lines[start..] {
        let c = counts.entry(ln).or_insert(0);
        *c += 1;
        if *c >= min_repeats {
            return true;
        }
    }
    false
}

pub fn load_sansar_ocr_results(results_jsonl_path: &Path) -> Result<Vec<Value>, String> {
    let raw = fs::read_to_string(results_jsonl_path).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    for ln in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut rec: Value = serde_json::from_str(ln).map_err(|e| e.to_string())?;
        let rep = detect_repeat_loop(rec["text"].as_str().unwrap_or(""), 4);
        rec["has_repeat_loop"] = Value::Bool(rep);
        rows.push(rec);
    }
    Ok(rows)
}

pub fn load_colab_results_zip(zip_path: &Path, dest_dir: Option<&Path>) -> Result<Vec<Value>, String> {
    let out_dir = unpack_results(zip_path, dest_dir)?;
    load_sansar_ocr_results(&out_dir.join("sansar_ocr_results.jsonl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sansar_repeat_loop_and_stage() {
        let clean = (0..6)
            .map(|i| format!("पंक्तिः {i} धर्मस्य तत्त्वं निगूढम्।"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!detect_repeat_loop(&clean, 4));
        let loop_txt = format!("आदिः वाक्यम्।\n{}", "तदेतत् सततं पठ्यमानं वाक्यम्।\n".repeat(4));
        assert!(detect_repeat_loop(&loop_txt, 4));

        let tmp = tempfile::tempdir().unwrap();
        let kdir = push_sansar_kernel(
            &tmp.path().join("k"),
            "vishvasvasuki/custom-sansar-batch",
            "vishvasvasuki/custom-sansar-infer",
            "NvidiaTeslaP100",
            false,
        )
        .unwrap();
        assert!(kdir.join("infer_sansar_ocr.py").is_file());

        let mut im = image::RgbImage::from_pixel(2600, 1600, image::Rgb([255, 255, 255]));
        for y in 100..1500 {
            if y % 60 < 20 {
                for x in 200..1100 {
                    im.put_pixel(x, y, image::Rgb([20, 20, 20]));
                }
                for x in 1500..2400 {
                    im.put_pixel(x, y, image::Rgb([20, 20, 20]));
                }
            }
        }
        let img_p = tmp.path().join("spread.png");
        im.save(&img_p).unwrap();
        let st = stage_sansar_ocr_dataset(
            &[PdfPageTarget {
                doc_id: "sample".into(),
                source_path: img_p,
                pages: vec![],
            }],
            &tmp.path().join("stage_split"),
            DEFAULT_SANSAR_DATASET_ID,
            250,
            true,
            true,
            DEFAULT_SANSAR_MODEL,
            DEFAULT_SANSAR_REVISION,
            DEFAULT_MAX_NEW_TOKENS,
            "auto",
            false,
            "msg",
        )
        .unwrap();
        let manifest: Value = serde_json::from_str(&fs::read_to_string(st.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["items"].as_array().unwrap().len(), 2);
    }
}

