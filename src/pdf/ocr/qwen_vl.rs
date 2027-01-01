//! Local staging, Kaggle kernel launcher, Colab packager, and result loader for Qwen3-VL OCR/QA.

use super::kaggle_common::{
    kaggle_workers_dir, render_target_images, stage_kaggle_kernel, upsert_kaggle_dataset,
    write_dataset_metadata, PdfPageTarget,
};
use crate::remote_jobs::{
    batch_slug, build_colab_notebook as build_rj_colab_notebook, default_google_key,
    unpack_results, upload_to_drive, zip_batch, ColabBatch,
};
use image::imageops::crop_imm;
use image::ImageFormat;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_QWEN_VL_DATASET_ID: &str = "vishvasvasuki/qwen-vl-ocr-batch";
pub const DEFAULT_QWEN_VL_KERNEL_ID: &str = "vishvasvasuki/qwen-vl-ocr-infer";
pub const DEFAULT_QWEN_GGUF_REPO: &str = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF";
pub const DEFAULT_QWEN_GGUF_FILE: &str = "Qwen3-VL-30B-A3B-Instruct-Q4_K_M.gguf";
pub const DEFAULT_QWEN_MMPROJ_REPO: &str = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF";
pub const DEFAULT_QWEN_MMPROJ_FILE: &str = "mmproj-F16.gguf";
pub const COLAB_NOTEBOOK_NAME: &str = "qwen_vl_colab.ipynb";
pub const DEFAULT_COLAB_ZIP_NAME: &str = "qwen_vl_batch.zip";
pub const COLAB_DRIVE_DIR: &str = "qwen_vl";
pub const DEFAULT_OCR_PROMPT: &str =
    "Transcribe all printed text (including headers, folio marks, superscripts, and footnotes) accurately in reading order, preserving exact script and punctuation.";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QwenVlTask {
    pub task_id: String,
    pub source_path: PathBuf,
    #[serde(default)]
    pub pages: Vec<usize>,
    pub prompt: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub json_mode: bool,
    #[serde(default)]
    pub include_horizontal_halves: bool,
}

pub fn split_qwen_vl_tasks_per_page(tasks: &[QwenVlTask]) -> Vec<QwenVlTask> {
    let mut out = Vec::new();
    for t in tasks {
        if t.pages.len() > 1 {
            for &p in &t.pages {
                let mut sub = t.clone();
                sub.task_id = format!("{}_p{:04}", t.task_id, p);
                sub.pages = vec![p];
                out.push(sub);
            }
        } else {
            out.push(t.clone());
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn stage_qwen_vl_dataset(
    tasks: &[QwenVlTask],
    staging_dir: &Path,
    dataset_id: &str,
    dpi: u32,
    gguf_repo: &str,
    gguf_file: &str,
    mmproj_repo: &str,
    mmproj_file: &str,
    max_image_dim: usize,
    max_tokens: usize,
    tensor_split: &str,
    push: bool,
    version_msg: &str,
) -> Result<PathBuf, String> {
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(staging_dir.join("images")).map_err(|e| e.to_string())?;

    let expanded = split_qwen_vl_tasks_per_page(tasks);
    let mut staged_tasks = Vec::new();
    for t in &expanded {
        let mut img_rels = Vec::new();
        let imgs = render_target_images(
            &[PdfPageTarget {
                doc_id: t.task_id.clone(),
                source_path: t.source_path.clone(),
                pages: t.pages.clone(),
            }],
            dpi,
        )?;
        for (base_id, _, _, rgb) in imgs {
            let full_rel = format!("images/{base_id}_full.jpg");
            rgb.save_with_format(staging_dir.join(&full_rel), ImageFormat::Jpeg)
                .map_err(|e| e.to_string())?;
            img_rels.push(full_rel);
            if t.include_horizontal_halves {
                let (w, h) = (rgb.width(), rgb.height());
                let top_h = ((h as f64) * 0.58) as u32;
                let bot_y = ((h as f64) * 0.42) as u32;
                for (tag, y0, ch) in [("top", 0u32, top_h), ("bot", bot_y, h.saturating_sub(bot_y))] {
                    let crop_rel = format!("images/{base_id}_{tag}.jpg");
                    let sub = crop_imm(&rgb, 0, y0, w, ch.max(1)).to_image();
                    sub.save_with_format(staging_dir.join(&crop_rel), ImageFormat::Jpeg)
                        .map_err(|e| e.to_string())?;
                    img_rels.push(crop_rel);
                }
            }
        }
        staged_tasks.push(json!({
            "task_id": t.task_id,
            "pages": t.pages,
            "image_rels": img_rels,
            "prompt": t.prompt,
            "system_prompt": t.system_prompt,
            "json_mode": t.json_mode,
        }));
    }

    let manifest = json!({
        "gguf_repo": gguf_repo,
        "gguf_file": gguf_file,
        "mmproj_repo": mmproj_repo,
        "mmproj_file": mmproj_file,
        "max_image_dim": max_image_dim,
        "max_tokens": max_tokens,
        "tensor_split": tensor_split,
        "tasks": staged_tasks,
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

pub fn push_qwen_vl_kernel(
    kernel_stage_dir: &Path,
    dataset_id: &str,
    kernel_id: &str,
    machine_shape: &str,
    push: bool,
) -> Result<PathBuf, String> {
    let dir = kaggle_workers_dir();
    stage_kaggle_kernel(
        kernel_stage_dir,
        &dir.join("infer_qwen_vl.py"),
        &dir.join("qwen-vl-kernel-metadata.json"),
        dataset_id,
        kernel_id,
        machine_shape,
        push,
    )
}

pub fn zip_staged_dataset(staging_dir: &Path, zip_path: Option<&Path>) -> Result<PathBuf, String> {
    let mut extra = BTreeMap::new();
    extra.insert(
        "infer_qwen_vl.py".to_string(),
        kaggle_workers_dir().join("infer_qwen_vl.py"),
    );
    zip_batch(
        staging_dir,
        zip_path,
        DEFAULT_COLAB_ZIP_NAME,
        &extra,
        &BTreeMap::new(),
        &[".zip", ".ipynb"],
        &["infer_qwen_vl.py"],
    )
}

pub fn build_colab_notebook(
    dest_path: &Path,
    batch_name: &str,
    zip_name: &str,
    n_tasks: usize,
) -> Result<PathBuf, String> {
    let slug = batch_slug(batch_name, "qwen_vl_batch");
    let args = vec!["--out-dir".into(), "{OUT}".into(), "--resume".into()];
    let summary = format!(
        "`{n_tasks}` task(s) · `Qwen3-VL-30B-A3B-Q4_K_M` on 2×T4, auto-switching to `Qwen3-VL-8B-Q4_K_M` on a single Colab T4 · archive `{zip_name}`"
    );
    let out_dir = format!("/content/drive/MyDrive/{COLAB_DRIVE_DIR}/{slug}");
    let results_zip = format!("{slug}_results.zip");
    let drive_dir = format!("MyDrive/{COLAB_DRIVE_DIR}");
    let notes = vec![
        "The first run downloads the GGUF weights + prebuilt `llama.cpp` binaries (several minutes) into `/tmp`, which is wiped between sessions.".into(),
        "llama.cpp is built/downloaded per session, so prefer one larger batch per session over many small ones.".into(),
    ];
    build_rj_colab_notebook(
        dest_path,
        &format!("Qwen3-VL OCR/QA — `{batch_name}`"),
        "infer_qwen_vl.py",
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
) -> Result<ColabBatch, String> {
    if !staging_dir.is_dir() {
        return Err(format!("Missing staging dir {}", staging_dir.display()));
    }
    let manifest_fp = staging_dir.join("manifest.json");
    let n_tasks = if manifest_fp.is_file() {
        fs::read_to_string(&manifest_fp)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v["tasks"].as_array().map(|a| a.len()))
            .unwrap_or(0)
    } else {
        0
    };
    let bname = batch_name
        .map(str::to_string)
        .unwrap_or_else(|| {
            staging_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("qwen-vl-batch")
                .to_string()
        });
    let zip_name = match batch_name {
        Some(bn) => format!("{}_batch.zip", batch_slug(bn, "qwen_vl")),
        None => DEFAULT_COLAB_ZIP_NAME.to_string(),
    };
    let zp = zip_staged_dataset(staging_dir, Some(&staging_dir.join(&zip_name)))?;
    let nb = build_colab_notebook(
        &staging_dir.join(COLAB_NOTEBOOK_NAME),
        &bname,
        zp.file_name().and_then(|s| s.to_str()).unwrap_or(DEFAULT_COLAB_ZIP_NAME),
        n_tasks,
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

pub fn load_qwen_vl_results(results_jsonl_path: &Path) -> Result<Vec<Value>, String> {
    let raw = fs::read_to_string(results_jsonl_path).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    for ln in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        rows.push(serde_json::from_str(ln).map_err(|e| e.to_string())?);
    }
    Ok(rows)
}

pub fn load_colab_results_zip(zip_path: &Path, dest_dir: Option<&Path>) -> Result<Vec<Value>, String> {
    let out_dir = unpack_results(zip_path, dest_dir)?;
    load_qwen_vl_results(&out_dir.join("qwen_vl_results.jsonl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_push_stage_and_colab_qwen_vl() {
        let tmp = tempfile::tempdir().unwrap();
        let kdir = push_qwen_vl_kernel(
            &tmp.path().join("qk"),
            "vishvasvasuki/custom-qwen-batch",
            "vishvasvasuki/custom-qwen-infer",
            "NvidiaTeslaT4",
            false,
        )
        .unwrap();
        assert!(kdir.join("infer_qwen_vl.py").is_file());
        let img_fp = tmp.path().join("pothi.png");
        image::RgbImage::from_pixel(1200, 600, image::Rgb([240, 240, 240]))
            .save(&img_fp)
            .unwrap();
        let st = stage_qwen_vl_dataset(
            &[QwenVlTask {
                task_id: "bks_p841".into(),
                source_path: img_fp,
                pages: vec![],
                prompt: "Verify markers.".into(),
                system_prompt: String::new(),
                json_mode: true,
                include_horizontal_halves: true,
            }],
            &tmp.path().join("stage"),
            DEFAULT_QWEN_VL_DATASET_ID,
            300,
            DEFAULT_QWEN_GGUF_REPO,
            DEFAULT_QWEN_GGUF_FILE,
            DEFAULT_QWEN_MMPROJ_REPO,
            DEFAULT_QWEN_MMPROJ_FILE,
            2400,
            3072,
            "42,58",
            false,
            "msg",
        )
        .unwrap();
        let manifest: Value = serde_json::from_str(&fs::read_to_string(st.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["tasks"][0]["image_rels"].as_array().unwrap().len(), 3);
        let batch = prepare_colab_batch(&st, Some("bks p1"), false, None).unwrap();
        assert!(batch.zip_path.is_file());
        assert_eq!(batch.notebook_path.file_name().unwrap(), COLAB_NOTEBOOK_NAME);
    }

    #[test]
    fn test_split_qwen_vl_tasks_per_page() {
        let tasks = vec![
            QwenVlTask {
                task_id: "doc".into(),
                source_path: PathBuf::from("a.pdf"),
                pages: vec![1, 2, 12],
                prompt: "p".into(),
                system_prompt: String::new(),
                json_mode: false,
                include_horizontal_halves: false,
            },
            QwenVlTask {
                task_id: "single".into(),
                source_path: PathBuf::from("b.png"),
                pages: vec![],
                prompt: "p".into(),
                system_prompt: String::new(),
                json_mode: false,
                include_horizontal_halves: false,
            },
        ];
        let split = split_qwen_vl_tasks_per_page(&tasks);
        assert_eq!(split.len(), 4);
        assert_eq!(split[0].task_id, "doc_p0001");
        assert_eq!(split[0].pages, vec![1]);
        assert_eq!(split[2].task_id, "doc_p0012");
        assert_eq!(split[2].pages, vec![12]);
        assert_eq!(split[3].task_id, "single");
        assert!(split[3].pages.is_empty());
    }
}

