//! Shared Kaggle staging, dataset upload, kernel push, and PDF image helpers (`doc_curation.pdf.ocr.kaggle_common`).

use image::RgbImage;
use md_curation::content_processor::ocr_helper::{split_two_column_image_in_memory, SplitColumnOptions};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub fn kaggle_bin() -> String {
    if let Ok(v) = std::env::var("KAGGLE_BIN") {
        if !v.is_empty() {
            return v;
        }
    }
    if let Ok(out) = Command::new("which").arg("kaggle").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    crate::hugo_site::expanduser("~/.local/bin/kaggle")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfPageTarget {
    pub doc_id: String,
    pub source_path: PathBuf,
    #[serde(default)]
    pub pages: Vec<usize>,
}

pub fn wait_for_dataset_ready(dataset_id: &str, timeout_s: u64, poll_s: f64) -> bool {
    let kb = kaggle_bin();
    let deadline = Instant::now() + Duration::from_secs(timeout_s);
    while Instant::now() < deadline {
        let mut cmd = Command::new(&kb);
        cmd.args(["datasets", "status", dataset_id]);
        crate::kaggle_accounts::apply_kaggle_auth(&mut cmd);
        if let Ok(out) = cmd.output() {
            if out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .to_lowercase()
                    .contains("ready")
            {
                return true;
            }
        }
        std::thread::sleep(Duration::from_secs_f64(poll_s));
    }
    false
}

pub fn upsert_kaggle_dataset(
    staging_dir: &Path,
    dataset_id: &str,
    version_msg: &str,
    wait_ready: bool,
    wait_timeout_s: u64,
) -> Result<(), String> {
    let kb = kaggle_bin();
    let mut chk_cmd = Command::new(&kb);
    chk_cmd.args(["datasets", "status", dataset_id]);
    crate::kaggle_accounts::apply_kaggle_auth(&mut chk_cmd);
    let chk = chk_cmd.output().map_err(|e| e.to_string())?;
    let ready = chk.status.success()
        && String::from_utf8_lossy(&chk.stdout)
            .to_lowercase()
            .contains("ready");
    let st_str = staging_dir.to_string_lossy().into_owned();
    let mut cmd = Command::new(&kb);
    if ready {
        cmd.args(["datasets", "version", "-p", &st_str, "-m", version_msg, "--dir-mode", "zip"]);
    } else {
        cmd.args(["datasets", "create", "-p", &st_str, "--dir-mode", "zip"]);
    }
    crate::kaggle_accounts::apply_kaggle_auth(&mut cmd);
    let status = cmd.status().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("kaggle dataset push failed with status {:?}", status.code()));
    }
    if wait_ready {
        wait_for_dataset_ready(dataset_id, wait_timeout_s, 5.0);
    }
    Ok(())
}

pub fn write_dataset_metadata(
    staging_dir: &Path,
    dataset_id: &str,
    license_name: &str,
) -> Result<(), String> {
    let title = dataset_id.split('/').next_back().unwrap_or(dataset_id);
    let body = json!({
        "title": title,
        "id": dataset_id,
        "licenses": [{"name": license_name}],
    });
    fs::write(
        staging_dir.join("dataset-metadata.json"),
        serde_json::to_string_pretty(&body).unwrap(),
    )
    .map_err(|e| e.to_string())
}

pub fn render_target_images(
    targets: &[PdfPageTarget],
    dpi: u32,
) -> Result<Vec<(String, String, Option<usize>, RgbImage)>, String> {
    let mut out = Vec::new();
    for tgt in targets {
        if !tgt.source_path.is_file() {
            return Err(format!("Missing target source: {}", tgt.source_path.display()));
        }
        let is_pdf = tgt
            .source_path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf"));
        if is_pdf {
            let total = crate::pdf::get_pdf_page_count(&tgt.source_path)?;
            let page_nums: Vec<usize> = if tgt.pages.is_empty() {
                (1..=total).collect()
            } else {
                tgt.pages.clone()
            };
            for pno in page_nums {
                if pno == 0 || pno > total {
                    return Err(format!(
                        "Page {pno} out of range for {} ({total} pages)",
                        tgt.source_path.display()
                    ));
                }
                let rgb = crate::pdf::render_pdf_page_rgb(&tgt.source_path, pno, dpi, None)?;
                out.push((
                    format!("{}_p{pno:04}", tgt.doc_id),
                    tgt.doc_id.clone(),
                    Some(pno),
                    rgb,
                ));
            }
        } else {
            let dyn_im = image::open(&tgt.source_path).map_err(|e| e.to_string())?;
            let stem = tgt
                .source_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("img");
            out.push((
                format!("{}_{stem}", tgt.doc_id),
                tgt.doc_id.clone(),
                None,
                dyn_im.to_rgb8(),
            ));
        }
    }
    Ok(out)
}

pub fn split_two_column_rgb(rgb: RgbImage) -> (RgbImage, RgbImage) {
    let dyn_im = image::DynamicImage::ImageRgb8(rgb);
    let (l, r) = split_two_column_image_in_memory(&dyn_im, &SplitColumnOptions::default());
    (l.to_rgb8(), r.to_rgb8())
}

pub fn stage_kaggle_kernel(
    kernel_stage_dir: &Path,
    code_src: &Path,
    metadata_template: &Path,
    dataset_id: &str,
    kernel_id: &str,
    machine_shape: &str,
    push: bool,
) -> Result<PathBuf, String> {
    fs::create_dir_all(kernel_stage_dir).map_err(|e| e.to_string())?;
    let code_name = code_src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid code_src")?;
    fs::copy(code_src, kernel_stage_dir.join(code_name)).map_err(|e| e.to_string())?;

    let raw_meta = fs::read_to_string(metadata_template).map_err(|e| e.to_string())?;
    let mut meta: serde_json::Value = serde_json::from_str(&raw_meta).map_err(|e| e.to_string())?;
    meta["id"] = json!(kernel_id);
    meta["title"] = json!(kernel_id.split('/').next_back().unwrap_or(kernel_id));
    meta["code_file"] = json!(code_name);
    meta["dataset_sources"] = json!([dataset_id]);
    meta["machine_shape"] = json!(machine_shape);
    fs::write(
        kernel_stage_dir.join("kernel-metadata.json"),
        serde_json::to_string_pretty(&meta).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    if push {
        let kb = kaggle_bin();
        let mut cmd = Command::new(&kb);
        cmd.args(["kernels", "push", "-p", &kernel_stage_dir.to_string_lossy()]);
        crate::kaggle_accounts::apply_kaggle_auth(&mut cmd);
        let status = cmd.status().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!("kaggle kernels push failed with {:?}", status.code()));
        }
    }
    Ok(kernel_stage_dir.to_path_buf())
}

pub fn kaggle_workers_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data/kaggle_workers")
}
