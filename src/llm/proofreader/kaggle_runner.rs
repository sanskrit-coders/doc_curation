//! Local Kaggle/Colab staging & result application (`doc_curation.llm.proofreader.kaggle_jobs.kaggle_runner`).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

use super::guards::{enforce_post_guards, mask_protected_blocks, restore_protected_blocks};
use crate::remote_jobs::{self, ColabBatch};
use crate::sanskrit::hyphenator::neural_slp1::default_local_hyphenator_dir;

pub const DEFAULT_ADAPTER_DATASET: &str = "vishvasvasuki/qwen3-14b-sanskrit-proofreader-lora";
pub const DEFAULT_HF_ADAPTER_REPO: &str = "sanskrit-coders/qwen3-14b-sanskrit-lora";
pub const COLAB_DRIVE_DIR: &str = "proofreader";
pub const COLAB_BATCH_ZIP: &str = "proofreader_batch.zip";
pub const COLAB_NOTEBOOK_NAME: &str = "proofreader_colab.ipynb";

pub const NON_SANSKRIT_EN_SYSTEM_PROMPT: &str = r#"You are an expert scholarly book proofreader and Markdown formatter for English Indology/Vedanta texts containing embedded Sanskrit (Devanagari or IAST).

### Rules
1. **Complete Verbatim Fidelity:** CRITICAL — preserve EVERY sentence, clause, citation, and footnote from the very first word of the input to the very last word, even when the chunk begins or ends mid-sentence. Never summarize, skip, add commentary, or repeat lines.
2. **Language & Hyphenation:** NEVER hyphenate English prose. Hyphenate ONLY embedded Sanskrit/IAST compounds (`ūrdhva-puṇḍra`, `śaṅkha-cakra`, `bhagavat-śeṣatva`) while obeying the inline merger-veto rule (never split dīrgha/guṇa/vṛddhi vowel mergers like `Viśiṣṭādvaita`, `mahotsava`, `Vedānta`).
3. **OCR Corrections:** Fix clear OCR spelling/punctuation/diacritic typos inline using `[[wrong|right]]` (e.g. `[[twetyfour|twenty-four]]`, `[[accomapnied|accompanied]]`). NEVER output placeholder text like `[[OLD|NEW]]`, NEVER output identical sides like `[[word|word]]`, and NEVER wrap a normal English word in `[[...]]` without a `|` pipe. Use `…[[??]]` only for genuinely garbled/illegible OCR spans.
4. **Page Markers & Headers:** Strip running page headers/footers and watermark banners (`CC-0`, `Digitized by...`, library stamps). Convert ONLY standalone printed page numbers (an isolated page-break number like `42` alone on its line) into `[[P42]]`. NEVER convert verse numbers (`(5)`, `9.`) or footnote numbers (`1.`, `8.`) into page markers, NEVER invent `[[P1]]` or `[[Pnnn]]`, and NEVER emit markdown links like `[[P1]](...)`.
5. **Markdown Structure:**
   - Join hard-wrapped OCR line breaks within the same prose paragraph and rejoin words split across lines with a trailing hyphen (e.g., `wor-` + `ship` → `worship`, `obeys-` + `ance` → `obeisance`). Separate true paragraphs with a single blank line.
   - Add/preserve clean `##` / `###` topic headings (`>` blockquotes for verse/long quotes, `  ` trailing two spaces for verse lines).
   - Format footnotes as `[^id]: ...` placed near the paragraph referencing `[^id]`.
   - Output ONLY the processed Markdown text with no surrounding code fences or commentary."#;

pub const NON_SANSKRIT_HI_SYSTEM_PROMPT: &str = r#"You are an expert scholarly book proofreader and Markdown formatter for Hindi/Nepali Devanagari texts containing embedded Sanskrit ślokas, sūtras, and technical prose.

### Rules
1. **Complete Verbatim Fidelity:** CRITICAL — preserve EVERY sentence, clause, and footnote from the very first word of the input to the very last word, even when the chunk begins or ends mid-sentence. Never summarize, skip, add commentary, or repeat lines.
2. **Language & Hyphenation:** NEVER hyphenate Hindi or Nepali prose. Hyphenate ONLY embedded Sanskrit compounds/separable sandhi (`अर्थ-पञ्चकम्`, `इत्य् एवम्`) while obeying the inline merger-veto rule (never split dīrgha `आ/ई/ऊ/ॠ`, guṇa `ए/ओ`, or vṛddhi `ऐ/औ` mergers).
3. **OCR Corrections:** Fix clear OCR akṣara/mātrā/punctuation errors inline using `[[wrong|right]]` (e.g. `[[प्रधन्ध|प्रबन्ध]]`, `[[परकाम्यति|परकाल-यति]]`). NEVER output placeholder text like `[[OLD|NEW]]`, NEVER output identical sides like `[[शब्द|शब्द]]`, and NEVER wrap a normal word in `[[...]]` without a `|` pipe. Use `…[[??]]` only for genuinely garbled/illegible spans.
4. **Page Markers & Headers:** Strip running page headers/footers and digitization banners (`CC-0`, `Digitized by...`). Convert ONLY standalone printed page numbers (e.g. isolated `४२` or `42` alone on a line) into `[[P42]]`. NEVER convert verse/sūtra numbers or footnote numbers into page markers, and NEVER invent `[[P1]]` or `[[Pnnn]]`.
5. **Markdown Structure:**
   - Join hard-wrapped OCR line breaks within prose paragraphs and rejoin broken line-end hyphens; keep Sanskrit verse pādas in `>` blockquotes ending with two spaces (`  `), and format prose with clean `##` / `###` topic headings and `[^id]:` footnotes near references.
   - Output ONLY the processed Markdown text with no surrounding code fences or commentary."#;

pub fn default_local_adapter_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("doc_curation/data/models/qwen3-14b-sanskrit-lora")
}

fn find_kaggle_bin() -> String {
    if let Ok(kb) = std::env::var("KAGGLE_BIN") {
        if !kb.is_empty() {
            return kb;
        }
    }
    if let Ok(pv) = std::env::var("PATH") {
        for d in std::env::split_paths(&pv) {
            let cand = d.join("kaggle");
            if cand.is_file() {
                return cand.to_string_lossy().into_owned();
            }
        }
    }
    crate::hugo_site::expanduser("~/.local/bin/kaggle")
}

fn kaggle_worker_infer_batch() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data/kaggle_workers/infer_batch.py")
}

#[allow(clippy::too_many_arguments)]
pub fn stage_batch_dataset_with_options(
    src_dir: &Path,
    staging_dir: &Path,
    dataset_id: &str,
    clause_newlines: bool,
    suggest_corrections: bool,
    extra_instructions: &str,
    base_model: &str,
    use_adapter: bool,
    custom_system_prompt: Option<&str>,
    max_chunk_chars: usize,
    max_new_tokens: usize,
) -> Result<PathBuf, String> {
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(staging_dir).map_err(|e| e.to_string())?;

    let files: Vec<PathBuf> = if src_dir.is_file() {
        vec![src_dir.to_path_buf()]
    } else {
        WalkDir::new(src_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .filter(|p| {
                p.extension().and_then(|s| s.to_str()) == Some("md")
                    && p.file_name().and_then(|s| s.to_str()) != Some("_index.md")
            })
            .collect()
    };

    for p in files {
        let rel = if src_dir.is_file() {
            PathBuf::from(p.file_name().unwrap_or_default())
        } else {
            p.strip_prefix(src_dir)
                .map_err(|e| e.to_string())?
                .to_path_buf()
        };
        let dest = staging_dir.join(rel);
        if let Some(par) = dest.parent() {
            fs::create_dir_all(par).map_err(|e| e.to_string())?;
        }
        fs::copy(&p, &dest).map_err(|e| e.to_string())?;
    }

    let mut cfg = json!({
        "clause_newlines": clause_newlines,
        "suggest_corrections": suggest_corrections,
        "extra_instructions": extra_instructions,
        "base_model": base_model,
        "use_adapter": use_adapter,
        "install_vllm": base_model.contains("AWQ"),
        "max_chunk_chars": max_chunk_chars,
        "max_new_tokens": max_new_tokens,
    });
    if let Some(sp) = custom_system_prompt {
        cfg["custom_system_prompt"] = Value::String(sp.to_string());
    }
    fs::write(
        staging_dir.join("job_config.json"),
        serde_json::to_string_pretty(&cfg).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    let title = dataset_id.rsplit('/').next().unwrap_or(dataset_id);
    fs::write(
        staging_dir.join("dataset-metadata.json"),
        serde_json::to_string_pretty(&json!({
            "title": title,
            "id": dataset_id,
            "licenses": [{"name": "CC0-1.0"}],
        }))
        .unwrap(),
    )
    .map_err(|e| e.to_string())?;

    Ok(staging_dir.to_path_buf())
}

pub fn stage_batch_dataset(
    src_dir: &Path,
    staging_dir: &Path,
    dataset_id: &str,
    clause_newlines: bool,
    suggest_corrections: bool,
    extra_instructions: &str,
    base_model: &str,
) -> Result<PathBuf, String> {
    stage_batch_dataset_with_options(
        src_dir,
        staging_dir,
        dataset_id,
        clause_newlines,
        suggest_corrections,
        extra_instructions,
        base_model,
        true,
        None,
        2200,
        2048,
    )
}

pub fn apply_downloaded_outputs(
    src_dir: &Path,
    downloaded_out_dir: &Path,
    allow_suggestions: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut out_files: Vec<PathBuf> = WalkDir::new(downloaded_out_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
        .collect();
    out_files.sort();

    let mut updated = Vec::new();
    for out_fp in out_files {
        let rel = out_fp
            .strip_prefix(downloaded_out_dir)
            .map_err(|e| e.to_string())?;
        let orig_fp = if src_dir.is_file() {
            src_dir.to_path_buf()
        } else {
            src_dir.join(rel)
        };
        if !orig_fp.is_file() {
            continue;
        }
        let orig_txt = fs::read_to_string(&orig_fp).map_err(|e| e.to_string())?;
        let gen_txt = fs::read_to_string(&out_fp).map_err(|e| e.to_string())?;
        let (masked_orig, masks) = mask_protected_blocks(&orig_txt, true, true);
        let (masked_gen, _) = mask_protected_blocks(&gen_txt, true, true);
        let guarded = enforce_post_guards(&masked_orig, &masked_gen, allow_suggestions);
        let final_txt = restore_protected_blocks(&guarded, &masks);
        fs::write(&orig_fp, final_txt).map_err(|e| e.to_string())?;
        updated.push(orig_fp);
    }
    Ok(updated)
}

pub fn publish_lora_dataset(
    downloaded_kernel_out: &Path,
    dataset_id: &str,
    version_msg: &str,
) -> Result<PathBuf, String> {
    let adapter_dir = downloaded_kernel_out.join("adapter");
    if !adapter_dir.join("adapter_config.json").is_file() {
        return Err(format!("Missing adapter_config.json in {}", adapter_dir.display()));
    }
    let report_src = downloaded_kernel_out.join("eval_report.json");
    if report_src.is_file() {
        fs::copy(&report_src, adapter_dir.join("eval_report.json"))
            .map_err(|e| e.to_string())?;
    }
    let readme_fp = adapter_dir.join("README.md");
    if readme_fp.is_file() {
        fs::rename(&readme_fp, adapter_dir.join("MODEL_CARD.md")).map_err(|e| e.to_string())?;
    }
    let title = dataset_id.rsplit('/').next().unwrap_or(dataset_id);
    fs::write(
        adapter_dir.join("dataset-metadata.json"),
        serde_json::to_string_pretty(&json!({
            "title": title,
            "id": dataset_id,
            "licenses": [{"name": "CC0-1.0"}],
        }))
        .unwrap(),
    )
    .map_err(|e| e.to_string())?;

    let kbin = find_kaggle_bin();
    let chk = Command::new(&kbin)
        .args(["datasets", "status", dataset_id])
        .output()
        .map_err(|e| e.to_string())?;
    let ready = chk.status.success()
        && String::from_utf8_lossy(&chk.stdout)
            .to_lowercase()
            .contains("ready");
    let st = if ready {
        Command::new(&kbin)
            .args(["datasets", "version", "-p"])
            .arg(&adapter_dir)
            .args(["-m", version_msg, "--dir-mode", "zip"])
            .status()
    } else {
        Command::new(&kbin)
            .args(["datasets", "create", "-p"])
            .arg(&adapter_dir)
            .args(["--dir-mode", "zip"])
            .status()
    }
    .map_err(|e| e.to_string())?;
    if !st.success() {
        return Err(format!("kaggle datasets failed with {st}"));
    }
    Ok(adapter_dir)
}

pub fn save_adapter_locally(
    downloaded_kernel_out: &Path,
    dest_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let adapter_src = if downloaded_kernel_out
        .join("adapter/adapter_config.json")
        .is_file()
    {
        downloaded_kernel_out.join("adapter")
    } else {
        downloaded_kernel_out.to_path_buf()
    };
    if !adapter_src.join("adapter_config.json").is_file() {
        return Err(format!("Missing adapter_config.json in {}", adapter_src.display()));
    }
    let dest = dest_dir
        .map(PathBuf::from)
        .unwrap_or_else(default_local_adapter_dir);
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(&adapter_src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if p.is_file() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name == "dataset-metadata.json" {
                continue;
            }
            let target_name = if name == "README.md" { "MODEL_CARD.md" } else { name };
            fs::copy(&p, dest.join(target_name)).map_err(|e| e.to_string())?;
        }
    }
    let rep = downloaded_kernel_out.join("eval_report.json");
    if rep.is_file() {
        fs::copy(&rep, dest.join("eval_report.json")).map_err(|e| e.to_string())?;
    }
    fs::write(dest.join(".gitignore"), "*.safetensors\ntokenizer.json\n")
        .map_err(|e| e.to_string())?;
    Ok(dest)
}

pub fn save_hyphenator_onnx_locally(
    downloaded_kernel_out: &Path,
    dest_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let model_src = if downloaded_kernel_out.join("model").is_dir() {
        downloaded_kernel_out.join("model")
    } else {
        downloaded_kernel_out.to_path_buf()
    };
    let dest = dest_dir
        .map(PathBuf::from)
        .unwrap_or_else(default_local_hyphenator_dir);
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let mut copied = 0usize;
    for entry in fs::read_dir(&model_src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if ext == "onnx" || ext == "json" {
                    fs::copy(&p, dest.join(p.file_name().unwrap())).map_err(|e| e.to_string())?;
                    copied += 1;
                }
            }
        }
    }
    if copied == 0 {
        return Err(format!("No .onnx files found in {}", model_src.display()));
    }
    let rep = downloaded_kernel_out.join("distill_eval_report.json");
    if rep.is_file() {
        fs::copy(&rep, dest.join("distill_eval_report.json")).map_err(|e| e.to_string())?;
    }
    fs::write(dest.join(".gitignore"), "*.onnx\n").map_err(|e| e.to_string())?;
    Ok(dest)
}

const ADAPTER_DOWNLOAD_CELL: &str = r#"#@title Fetch the Sanskrit proofreader LoRA adapter
from pathlib import Path
from huggingface_hub import snapshot_download

ADAPTER = Path("/content/adapter")
if not (ADAPTER / "adapter_config.json").is_file():
    snapshot_download(repo_id="__ADAPTER_HF_REPO__", local_dir=str(ADAPTER))
print("Adapter:", ADAPTER)
"#;

pub fn prepare_colab_batch(
    staging_dir: &Path,
    batch_name: Option<&str>,
    adapter_dir: Option<&Path>,
    drive_upload: bool,
    drive_key: Option<&Path>,
) -> Result<ColabBatch, String> {
    if !staging_dir.is_dir() {
        return Err(format!("No staging dir at {}", staging_dir.display()));
    }
    if !staging_dir.join("job_config.json").is_file() {
        return Err(format!(
            "No job_config.json in {}; run stage_batch_dataset() first.",
            staging_dir.display()
        ));
    }
    let fallback_name = staging_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("batch");
    let bn = batch_name.unwrap_or(fallback_name);
    let slug = remote_jobs::batch_slug(bn, "remote_batch");

    let cfg_txt = fs::read_to_string(staging_dir.join("job_config.json")).map_err(|e| e.to_string())?;
    let cfg_val: serde_json::Value = serde_json::from_str(&cfg_txt).unwrap_or_else(|_| json!({}));
    let use_adapter = cfg_val.get("use_adapter").and_then(|v| v.as_bool()).unwrap_or(true);
    let base_model = cfg_val
        .get("base_model")
        .and_then(|v| v.as_str())
        .unwrap_or("Qwen/Qwen3-14B");

    let engine = if base_model.contains("AWQ") { "auto" } else { "peft" };
    let (cli_args, extra_dirs, setup_cells, summary) = if !use_adapter {
        (
            vec![
                "--input-dir".into(),
                "{BATCH}".into(),
                "--no-adapter".into(),
                "--resume".into(),
                "--out-dir".into(),
                "{OUT}".into(),
                "--engine".into(),
                engine.into(),
            ],
            BTreeMap::new(),
            Vec::new(),
            format!("model `{base_model}` (base 4-bit, no Sanskrit LoRA) · batch `{slug}`"),
        )
    } else if let Some(ad) = adapter_dir {
        let mut ed = BTreeMap::new();
        ed.insert("adapter".to_string(), ad.to_path_buf());
        (
            vec![
                "--input-dir".into(),
                "{BATCH}".into(),
                "--adapter-dir".into(),
                "{BATCH}/adapter".into(),
                "--resume".into(),
                "--out-dir".into(),
                "{OUT}".into(),
                "--engine".into(),
                "peft".into(),
            ],
            ed,
            Vec::new(),
            format!("model `{base_model}` + LoRA adapter · batch `{slug}`"),
        )
    } else {
        (
            vec![
                "--input-dir".into(),
                "{BATCH}".into(),
                "--adapter-dir".into(),
                "/content/adapter".into(),
                "--resume".into(),
                "--out-dir".into(),
                "{OUT}".into(),
                "--engine".into(),
                "peft".into(),
            ],
            BTreeMap::new(),
            vec![ADAPTER_DOWNLOAD_CELL.replace("__ADAPTER_HF_REPO__", DEFAULT_HF_ADAPTER_REPO)],
            format!("model `{base_model}` + LoRA adapter · batch `{slug}`"),
        )
    };

    let mut extra_files = BTreeMap::new();
    extra_files.insert("infer_batch.py".to_string(), kaggle_worker_infer_batch());

    let batch_zip_name = format!("proofreader_{slug}.zip");
    let notebook_name = format!("proofreader_{slug}.ipynb");

    remote_jobs::prepare_colab_batch(
        staging_dir,
        "infer_batch.py",
        &cli_args,
        "Proofreader batch",
        Some(bn),
        &summary,
        &batch_zip_name,
        &notebook_name,
        &format!("/content/drive/MyDrive/{COLAB_DRIVE_DIR}/{slug}/out_md"),
        Some(&format!("{slug}_results.zip")),
        &setup_cells,
        &[
            "The first run installs `peft`/`accelerate`/`bitsandbytes` and loads the 4-bit base model (~10 GB VRAM, a few minutes).".into(),
            "Each Markdown file is written as soon as it finishes, straight into Drive, so a disconnect loses at most the file in flight.".into(),
            "Private adapter dataset? Add `HF_TOKEN` under **Secrets** (key icon) before running.".into(),
        ],
        &extra_files,
        &extra_dirs,
        &[],
        None,
        &format!("MyDrive/{COLAB_DRIVE_DIR}"),
        drive_upload,
        drive_key,
    )
}

pub fn apply_colab_results(
    results_zip: &Path,
    src_dir: &Path,
    allow_suggestions: bool,
) -> Result<Vec<PathBuf>, String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let unpacked = remote_jobs::unpack_results(results_zip, Some(&tmp.path().join("out")))?;
    apply_downloaded_outputs(src_dir, &unpacked, allow_suggestions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn stage_sample(tmp: &Path) -> PathBuf {
        let src = tmp.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("chapter.md"), "धर्मो रक्षति रक्षितः।\n").unwrap();
        src
    }

    #[test]
    fn test_proofreader_colab_batch_and_apply_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let src = stage_sample(tmp.path());
        let st = stage_batch_dataset(
            &src,
            &tmp.path().join("stage"),
            "vishvasvasuki/test-ds",
            true,
            true,
            "",
            "Qwen/Qwen3-14B",
        )
        .unwrap();
        let batch = prepare_colab_batch(&st, Some("my book"), None, false, None).unwrap();
        assert!(batch.zip_path.is_file());
        assert!(batch.notebook_path.is_file());
        let nb_txt = fs::read_to_string(&batch.notebook_path).unwrap();
        assert!(nb_txt.contains("snapshot_download"));
        assert!(nb_txt.contains("infer_batch.py"));

        // With local adapter bundled
        let adapter = tmp.path().join("adapter");
        fs::create_dir_all(&adapter).unwrap();
        fs::write(adapter.join("adapter_config.json"), "{}").unwrap();
        fs::write(adapter.join("adapter_model.safetensors"), b"w").unwrap();
        let batch2 = prepare_colab_batch(&st, None, Some(&adapter), false, None).unwrap();
        let za = zip::ZipArchive::new(fs::File::open(&batch2.zip_path).unwrap()).unwrap();
        assert!(za.file_names().any(|n| n == "adapter/adapter_config.json"));

        // Apply colab results zip
        let res_zip = tmp.path().join("results.zip");
        {
            let mut zw = ZipWriter::new(fs::File::create(&res_zip).unwrap());
            zw.start_file("chapter.md", SimpleFileOptions::default()).unwrap();
            zw.write_all("धर्मो रक्षति रक्षितः।\n".as_bytes()).unwrap();
            zw.finish().unwrap();
        }
        let updated = apply_colab_results(&res_zip, &src, true).unwrap();
        assert_eq!(updated, vec![src.join("chapter.md")]);
    }
}
