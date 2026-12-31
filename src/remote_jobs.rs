//! Port of `doc_curation.remote_jobs` — packaging and unattended execution on Kaggle / Colab.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use curation_utils::google::drive::DriveClient;
use futures_util::{SinkExt, StreamExt};
use regex::Regex;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const DEFAULT_COLAB_DRIVE_DIR: &str = "MyDrive/remote_jobs";

pub fn default_google_key() -> String {
    std::env::var("REMOTE_JOBS_DRIVE_KEY")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("SANSAR_DRIVE_KEY").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| {
            crate::hugo_site::expanduser(
                "~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json",
            )
        })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ColabBatch {
    pub staging_dir: PathBuf,
    pub zip_path: PathBuf,
    pub notebook_path: PathBuf,
    pub drive_file_ids: Vec<String>,
}

pub fn batch_slug(name: &str, fallback: &str) -> String {
    let re = Regex::new(r"[^0-9A-Za-z_-]+").unwrap();
    let slug = re
        .replace_all(name, "_")
        .trim_matches('_')
        .to_string();
    if slug.is_empty() {
        fallback.to_string()
    } else {
        slug
    }
}

pub fn zip_batch(
    staging_dir: &Path,
    zip_path: Option<&Path>,
    zip_name: &str,
    extra_files: &BTreeMap<String, PathBuf>,
    extra_dirs: &BTreeMap<String, PathBuf>,
    skip_suffixes: &[&str],
    skip_names: &[&str],
) -> Result<PathBuf, String> {
    if !staging_dir.is_dir() {
        return Err(format!("No staging dir at {}", staging_dir.display()));
    }
    let zp = zip_path
        .map(PathBuf::from)
        .unwrap_or_else(|| staging_dir.join(zip_name));
    if let Some(parent) = zp.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let zp_canon = fs::canonicalize(&zp).ok();

    let f = fs::File::create(&zp).map_err(|e| e.to_string())?;
    let mut zw = ZipWriter::new(f);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut stage_files: Vec<PathBuf> = WalkDir::new(staging_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .collect();
    stage_files.sort();

    for p in stage_files {
        if let Some(ref zc) = zp_canon {
            if fs::canonicalize(&p).ok().as_ref() == Some(zc) {
                continue;
            }
        }
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| format!(".{}", s.to_lowercase()))
            .unwrap_or_default();
        if skip_suffixes.iter().any(|s| s.eq_ignore_ascii_case(&ext)) {
            continue;
        }
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if skip_names.contains(&fname) {
            continue;
        }
        let rel = p
            .strip_prefix(staging_dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        zw.start_file(&rel, opts).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        fs::File::open(&p)
            .and_then(|mut fh| fh.read_to_end(&mut buf))
            .map_err(|e| e.to_string())?;
        zw.write_all(&buf).map_err(|e| e.to_string())?;
    }

    for (rel, src) in extra_files {
        if !src.is_file() {
            return Err(format!("Missing extra file: {}", src.display()));
        }
        zw.start_file(rel, opts).map_err(|e| e.to_string())?;
        let bytes = fs::read(src).map_err(|e| e.to_string())?;
        zw.write_all(&bytes).map_err(|e| e.to_string())?;
    }

    for (rel_root, src_dir) in extra_dirs {
        if !src_dir.is_dir() {
            return Err(format!("Missing extra dir: {}", src_dir.display()));
        }
        let mut files: Vec<PathBuf> = WalkDir::new(src_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .collect();
        files.sort();
        for p in files {
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| format!(".{}", s.to_lowercase()))
                .unwrap_or_default();
            if skip_suffixes.iter().any(|s| s.eq_ignore_ascii_case(&ext)) {
                continue;
            }
            let rel = p
                .strip_prefix(src_dir)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let entry_name = format!("{}/{rel}", rel_root.trim_end_matches('/'));
            zw.start_file(&entry_name, opts).map_err(|e| e.to_string())?;
            let bytes = fs::read(&p).map_err(|e| e.to_string())?;
            zw.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }

    zw.finish().map_err(|e| e.to_string())?;
    Ok(zp)
}

const HEADER_TMPL: &str = r#"# __TITLE__

__SUMMARY__

1. **Runtime → Change runtime type → T4 GPU.** A free `T4` is enough; CPU is unusably slow and TPU will not work.
2. Make `__ZIP__` available — drag it into the **Files** pane on the left, or keep it in Drive as `MyDrive/__ZIP__` and let cell 3 find it.
3. **Runtime → Run all.** Work is flushed as it is produced, so after a disconnect run all again to continue.
4. The last cell copies `__RESULTS__` to `__DRIVE_PATH__` (when Drive is mounted) and downloads it.
__NOTES__
To rebuild the batch or fetch the runner script again, use the local `doc_curation` CLI documented in the job's README.
"#;

const GPU_CHECK_CELL: &str = r#"#@title 1. Check the runtime is a GPU
!nvidia-smi
import torch

assert torch.cuda.is_available(), (
    "No GPU: Runtime > Change runtime type > T4 GPU, then Runtime > Run all again."
)
print("GPU ready:", torch.cuda.get_device_name(0))
"#;

const MOUNT_DRIVE_CELL: &str = r#"#@title 2. Mount Drive (only needed when the batch zip lives on Drive)
from pathlib import Path

if not Path("/content/drive/MyDrive").is_dir():
    try:
        from google.colab import drive

        drive.mount("/content/drive")
    except Exception as e:
        print("Drive not mounted:", e)
print("Drive available:", Path("/content/drive/MyDrive").is_dir())
"#;

const UNPACK_TMPL: &str = r#"#@title 3. Locate and unpack the batch
import shutil
import zipfile
from pathlib import Path

ZIP_NAME = "__ZIP__"
BATCH = Path("/content/__SLUG__")
DRIVE = Path("/content/drive/MyDrive")

src = next(
    (
        p
        for p in (
            Path("/content") / ZIP_NAME,
            DRIVE / ZIP_NAME,
            DRIVE / "artha अर्थ" / "ocr-test" / ZIP_NAME,
            DRIVE / "proofreader" / ZIP_NAME,
        )
        if p.is_file()
    ),
    None,
)
if src is None and DRIVE.is_dir():
    src = next(iter(sorted(DRIVE.rglob(ZIP_NAME))[:1]), None)
assert src is not None, f"Upload {ZIP_NAME} to /content (left Files pane) and rerun this cell."

if BATCH.exists():
    shutil.rmtree(BATCH)
with zipfile.ZipFile(src) as zf:
    zf.extractall(BATCH)
print("Batch:", src, "->", BATCH)
"#;

const RUN_TMPL: &str = r#"#@title __TITLE_N__ Run __ENTRYPOINT__
import os
import subprocess
import sys
from pathlib import Path

OUT = Path("__OUT_DIR__")
OUT.mkdir(parents=True, exist_ok=True)
ARGS = [a.format(BATCH=str(BATCH), OUT=str(OUT)) for a in __ARGS__]
cmd = [sys.executable, "-u", str(BATCH / "__ENTRYPOINT__"), *ARGS]
print(" ".join(cmd), flush=True)
env = os.environ.copy()
env["PYTHONUNBUFFERED"] = "1"
proc = subprocess.Popen(
    cmd,
    stdout=subprocess.PIPE,
    stderr=subprocess.STDOUT,
    text=True,
    bufsize=1,
    env=env,
)
assert proc.stdout is not None
for line in proc.stdout:
    print(line, end="", flush=True)
rc = proc.wait()
assert rc == 0, f"Remote job failed with exit code {rc}"
"#;

const COLLECT_TMPL: &str = r#"#@title __TITLE_N__ Hand the results back
import shutil
import zipfile
from pathlib import Path

OUT = Path("__OUT_DIR__")
assert OUT.is_dir(), "No results yet — run the previous cell first."
archive = Path("/content/__RESULTS__")
with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for p in sorted(OUT.rglob("*")):
        if p.is_file() and p.suffix != ".zip":
            zf.write(p, p.relative_to(OUT))
print("Results:", archive, f"({archive.stat().st_size / 1e6:.1f} MB)")

dest_dir = Path("/content/drive/MyDrive/__DRIVE_SUBDIR__")
if Path("/content/drive/MyDrive").is_dir():
    dest_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy(archive, dest_dir / archive.name)
    print("Copied to", dest_dir / archive.name)
else:
    print("Drive not mounted; download the zip below.")

try:
    from google.colab import files

    files.download(str(archive))
except Exception as e:
    print(f"Download the file manually: {archive} ({e})")
"#;

fn make_cell(source: &str, kind: &str) -> Value {
    let lines: Vec<Value> = if source.is_empty() {
        vec![Value::String(String::new())]
    } else {
        source
            .split_inclusive('\n')
            .map(|l| Value::String(l.to_string()))
            .collect()
    };
    if kind == "code" {
        json!({
            "cell_type": "code",
            "metadata": {},
            "source": lines,
            "execution_count": Value::Null,
            "outputs": [],
        })
    } else {
        json!({
            "cell_type": kind,
            "metadata": {},
            "source": lines,
        })
    }
}

fn py_repr_str_list(args: &[String]) -> String {
    let parts: Vec<String> = args
        .iter()
        .map(|s| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", parts.join(", "))
}

#[allow(clippy::too_many_arguments)]
pub fn build_colab_notebook(
    notebook_path: &Path,
    title: &str,
    entrypoint: &str,
    args: &[String],
    batch_name: Option<&str>,
    summary: &str,
    zip_name: &str,
    out_dir: &str,
    results_zip: Option<&str>,
    setup_cells: &[String],
    notes: &[String],
    drive_dir: &str,
) -> Result<PathBuf, String> {
    let slug = batch_slug(batch_name.unwrap_or(title), "remote_batch");
    let results = results_zip
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{slug}_results.zip"));
    let drive_sub = drive_dir
        .split("MyDrive/")
        .nth(1)
        .unwrap_or(drive_dir)
        .trim_end_matches('/');
    let drive_path = if drive_sub.is_empty() {
        "MyDrive".to_string()
    } else {
        format!("MyDrive/{drive_sub}")
    };
    let note_lines: String = notes.iter().map(|n| format!("- {n}\n")).collect();
    let summary_line = match batch_name {
        Some(bn) if !title.contains(bn) => {
            if summary.is_empty() {
                format!("batch `{bn}`")
            } else {
                format!("{summary} · batch `{bn}`")
            }
        }
        _ => summary.to_string(),
    };
    let notes_block = if note_lines.is_empty() {
        String::new()
    } else {
        format!("\n{note_lines}")
    };
    let args_repr = py_repr_str_list(args);

    let sub = |tmpl: &str, extra: &[(&str, &str)]| -> String {
        let mut s = tmpl
            .replace("__TITLE__", title)
            .replace("__SUMMARY__", &summary_line)
            .replace("__ZIP__", zip_name)
            .replace("__SLUG__", &slug)
            .replace("__RESULTS__", &results)
            .replace("__DRIVE_PATH__", &drive_path)
            .replace("__DRIVE_SUBDIR__", drive_sub)
            .replace("__OUT_DIR__", out_dir)
            .replace("__ENTRYPOINT__", entrypoint)
            .replace("__ARGS__", &args_repr)
            .replace("__NOTES__", &notes_block);
        for (k, v) in extra {
            s = s.replace(k, v);
        }
        s
    };

    let run_n = 3 + setup_cells.len() + 1;
    let collect_n = run_n + 1;
    let mut cells = vec![
        make_cell(&sub(HEADER_TMPL, &[]), "markdown"),
        make_cell(GPU_CHECK_CELL, "code"),
        make_cell(MOUNT_DRIVE_CELL, "code"),
        make_cell(&sub(UNPACK_TMPL, &[]), "code"),
    ];
    for sc in setup_cells {
        cells.push(make_cell(sc, "code"));
    }
    let run_tn = format!("{run_n}.");
    let col_tn = format!("{collect_n}.");
    cells.push(make_cell(&sub(RUN_TMPL, &[("__TITLE_N__", &run_tn)]), "code"));
    cells.push(make_cell(
        &sub(COLLECT_TMPL, &[("__TITLE_N__", &col_tn)]),
        "code",
    ));

    let notebook = json!({
        "cells": cells,
        "metadata": {
            "accelerator": "GPU",
            "colab": {"provenance": [], "gpuType": "T4", "toc_visible": true},
            "kernelspec": {"display_name": "Python 3", "name": "python3"},
            "language_info": {"name": "python"},
        },
        "nbformat": 4,
        "nbformat_minor": 5,
    });
    if let Some(parent) = notebook_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let txt = serde_json::to_string_pretty(&notebook).map_err(|e| e.to_string())?;
    fs::write(notebook_path, format!("{txt}\n")).map_err(|e| e.to_string())?;
    Ok(notebook_path.to_path_buf())
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
        .as_deref()
    {
        Some("zip") => "application/zip",
        Some("ipynb") => "application/json",
        _ => "application/octet-stream",
    }
}

pub fn upload_to_drive(paths: &[PathBuf], google_key: Option<&Path>) -> Result<Vec<String>, String> {
    let key_owned = default_google_key();
    let key_p = google_key.unwrap_or_else(|| Path::new(&key_owned));
    let client = DriveClient::new(Some(key_p), None).map_err(|e| e.to_string())?;
    let mut ids = Vec::new();
    for p in paths {
        let mime = mime_for(p);
        let res = match client.upload(p, mime, 3) {
            Ok(v) => v,
            Err(_) if mime != "application/octet-stream" => {
                client
                    .upload(p, "application/octet-stream", 3)
                    .map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        };
        ids.push(
            res.get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        );
    }
    Ok(ids)
}

#[allow(clippy::too_many_arguments)]
pub fn prepare_colab_batch(
    staging_dir: &Path,
    entrypoint: &str,
    args: &[String],
    title: &str,
    batch_name: Option<&str>,
    summary: &str,
    zip_name: &str,
    notebook_name: &str,
    out_dir: &str,
    results_zip: Option<&str>,
    setup_cells: &[String],
    notes: &[String],
    extra_files: &BTreeMap<String, PathBuf>,
    extra_dirs: &BTreeMap<String, PathBuf>,
    skip_names: &[&str],
    notebook_path: Option<&Path>,
    drive_dir: &str,
    drive_upload: bool,
    google_key: Option<&Path>,
) -> Result<ColabBatch, String> {
    if !staging_dir.is_dir() {
        return Err(format!("No staging dir at {}", staging_dir.display()));
    }
    let zp = zip_batch(
        staging_dir,
        Some(&staging_dir.join(zip_name)),
        zip_name,
        extra_files,
        extra_dirs,
        &[".zip", ".ipynb"],
        skip_names,
    )?;
    let nb_dest = notebook_path
        .map(PathBuf::from)
        .unwrap_or_else(|| staging_dir.join(notebook_name));
    let nb_path = build_colab_notebook(
        &nb_dest,
        title,
        entrypoint,
        args,
        batch_name,
        summary,
        zp.file_name().and_then(|s| s.to_str()).unwrap_or(zip_name),
        out_dir,
        results_zip,
        setup_cells,
        notes,
        drive_dir,
    )?;
    let drive_file_ids = if drive_upload {
        upload_to_drive(&[zp.clone(), nb_path.clone()], google_key)?
    } else {
        Vec::new()
    };
    Ok(ColabBatch {
        staging_dir: staging_dir.to_path_buf(),
        zip_path: zp,
        notebook_path: nb_path,
        drive_file_ids,
    })
}

pub fn unpack_results(zip_path: &Path, dest_dir: Option<&Path>) -> Result<PathBuf, String> {
    let dest = dest_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| zip_path.with_extension(""));
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let f = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut za = ZipArchive::new(f).map_err(|e| e.to_string())?;
    za.extract(&dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KaggleInteractiveSession {
    pub slug: String,
    pub session_id: i64,
    pub jupyter_url: String,
    pub kernel_id: String,
}

pub(crate) fn find_kaggle_python() -> String {
    let cand = crate::hugo_site::expanduser("~/.local/bin/kaggle");
    if Path::new(&cand).is_file() {
        if let Ok(txt) = fs::read_to_string(&cand) {
            if let Some(first) = txt.lines().next() {
                if let Some(shebang) = first.strip_prefix("#!") {
                    if let Some(py) = shebang.trim().split_whitespace().next() {
                        if Path::new(py).is_file() {
                            return py.to_string();
                        }
                    }
                }
            }
        }
    }
    "python3".to_string()
}

fn run_kaggle_sdk_json(code: &str, timeout_s: u64) -> Result<Value, String> {
    let py = find_kaggle_python();
    let mut cmd = Command::new(&py);
    cmd.args(["-c", code]);
    crate::kaggle_accounts::apply_kaggle_auth(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to invoke {py}: {e}"))?;
    let _ = timeout_s;
    if !out.status.success() {
        let err_txt = String::from_utf8_lossy(&out.stderr);
        let std_txt = String::from_utf8_lossy(&out.stdout);
        return Err(format!(
            "kaggle sdk call failed ({}): {}",
            out.status,
            if err_txt.is_empty() { &std_txt } else { &err_txt }
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines().rev() {
        let t = line.trim();
        if t.starts_with('{') && t.ends_with('}') {
            return serde_json::from_str(t).map_err(|e| e.to_string());
        }
    }
    Err(format!("kaggle sdk call returned no JSON: {stdout}"))
}

pub fn build_start_kaggle_session_py(
    slug: &str,
    machine_shape: &str,
    kernel_type: &str,
    language: &str,
    enable_internet: bool,
    wait_timeout_s: u64,
) -> String {
    let inet = if enable_internet { "True" } else { "False" };
    [
        "import json, time, kaggle".to_string(),
        "from kagglesdk.kernels.types.kernels_api_service import ApiCreateKernelSessionRequest".to_string(),
        "from kagglesdk.common.types.operations_service import GetOperationRequest".to_string(),
        "a = kaggle.api; a.authenticate()".to_string(),
        "with a.build_kaggle_client() as c:".to_string(),
        "  req = ApiCreateKernelSessionRequest()".to_string(),
        format!("  req.slug = {slug:?}; req.language = {language:?}; req.kernel_type = {kernel_type:?}"),
        format!("  req.machine_shape = {machine_shape:?}; req.enable_internet = {inet}"),
        "  op = c.kernels.kernels_api_client.create_kernel_session(req)".to_string(),
        "  meta = op.metadata or {}".to_string(),
        "  sid = int(meta.get('kernelSessionId') or str(op.name).rsplit('/', 1)[-1])".to_string(),
        format!("  deadline = time.monotonic() + {wait_timeout_s}"),
        "  while not op.done and time.monotonic() < deadline:".to_string(),
        "    time.sleep(4); g = GetOperationRequest(); g.name = op.name".to_string(),
        "    op = c.common.operations_client.get_operation(g)".to_string(),
        "  if not op.done: raise RuntimeError(f'Timed out waiting for Kaggle session {sid}')".to_string(),
        "  if op.error: raise RuntimeError(f'Kaggle session {sid} error: {op.error}')".to_string(),
        "  resp = op.response or {}".to_string(),
        "  print(json.dumps({'session_id': sid, 'jupyter_url': resp.get('jupyterUrl', '')}))".to_string(),
    ]
    .join("\n")
}

pub fn build_cancel_kaggle_session_py(session_id: i64) -> String {
    [
        "import json, kaggle".to_string(),
        "from kagglesdk.kernels.types.kernels_api_service import ApiCancelKernelSessionRequest".to_string(),
        "a = kaggle.api; a.authenticate()".to_string(),
        "with a.build_kaggle_client() as c:".to_string(),
        format!("  req = ApiCancelKernelSessionRequest(); req.kernel_session_id = {session_id}"),
        "  c.kernels.kernels_api_client.cancel_kernel_session(req)".to_string(),
        format!("  print(json.dumps({{'cancelled': True, 'session_id': {session_id}}}))"),
    ]
    .join("\n")
}

pub fn build_probe_pid_py(done_marker: &str, parsed_pid: i64) -> String {
    [
        "import os".to_string(),
        format!("if os.path.exists({done_marker:?}): print('DONE')"),
        format!("elif not os.path.exists('/proc/{parsed_pid}/stat'): print('DONE')"),
        "else:".to_string(),
        format!("  st = open('/proc/{parsed_pid}/stat').read().split(') ')[-1].split()[0]"),
        "  print('DONE' if st == 'Z' else 'ALIVE')".to_string(),
    ]
    .join("\n")
}

pub fn start_kaggle_session(
    slug: &str,
    machine_shape: &str,
    kernel_type: &str,
    language: &str,
    enable_internet: bool,
    wait_timeout_s: u64,
) -> Result<KaggleInteractiveSession, String> {
    curation_utils::google::api_helper::ensure_crypto_provider();
    let code = build_start_kaggle_session_py(
        slug,
        machine_shape,
        kernel_type,
        language,
        enable_internet,
        wait_timeout_s,
    );
    let info = run_kaggle_sdk_json(&code, wait_timeout_s + 60)?;
    let jurl = info
        .get("jupyter_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();
    let sid = info
        .get("session_id")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "Missing session_id".to_string())?;
    if jurl.is_empty() {
        return Err(format!("Kaggle session {sid} returned empty jupyterUrl"));
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let ks: Value = client
        .get(format!("{jurl}/api/kernels"))
        .send()
        .and_then(|r| r.json())
        .map_err(|e| e.to_string())?;
    let kid = if let Some(first_id) = ks
        .as_array()
        .and_then(|a| a.first())
        .and_then(|k| k.get("id"))
        .and_then(|v| v.as_str())
    {
        first_id.to_string()
    } else {
        let created: Value = client
            .post(format!("{jurl}/api/kernels"))
            .json(&json!({"name": "python3"}))
            .send()
            .and_then(|r| r.json())
            .map_err(|e| e.to_string())?;
        created
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Failed to start Jupyter kernel".to_string())?
            .to_string()
    };

    Ok(KaggleInteractiveSession {
        slug: slug.to_string(),
        session_id: sid,
        jupyter_url: jurl,
        kernel_id: kid,
    })
}

pub fn cancel_kaggle_session(session_id: i64) -> Result<Value, String> {
    let code = build_cancel_kaggle_session_py(session_id);
    run_kaggle_sdk_json(&code, 60)
}

pub fn jupyter_upload_file(
    session: &KaggleInteractiveSession,
    local_path: &Path,
    remote_path: Option<&str>,
) -> Result<String, String> {
    if !local_path.is_file() {
        return Err(format!("Missing local file: {}", local_path.display()));
    }
    let default_name = local_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file.bin");
    let rpath = remote_path.unwrap_or(default_name).trim_start_matches('/');
    let raw = fs::read(local_path).map_err(|e| e.to_string())?;
    let payload = match String::from_utf8(raw.clone()) {
        Ok(text) => json!({"type": "file", "format": "text", "content": text}),
        Err(_) => json!({"type": "file", "format": "base64", "content": B64.encode(&raw)}),
    };
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .put(format!("{}/api/contents/{rpath}", session.jupyter_url))
        .json(&payload)
        .send()
        .map_err(|e| e.to_string())?;
    if !matches!(resp.status().as_u16(), 200 | 201) {
        let st = resp.status();
        let txt = resp.text().unwrap_or_default();
        return Err(format!("Jupyter upload {rpath} failed ({st}): {txt}"));
    }
    Ok(rpath.to_string())
}

pub fn jupyter_download_file(
    session: &KaggleInteractiveSession,
    remote_path: &str,
    local_path: &Path,
) -> Result<Option<PathBuf>, String> {
    let rpath = remote_path.trim_start_matches('/');
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(format!("{}/api/contents/{rpath}", session.jupyter_url))
        .send()
        .map_err(|e| e.to_string())?;
    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if resp.status().as_u16() == 400 {
        resp = client
            .get(format!("{}/api/contents/{rpath}?type=file&format=base64", session.jupyter_url))
            .send()
            .map_err(|e| e.to_string())?;
    }
    if !resp.status().is_success() {
        let raw_resp = client
            .get(format!("{}/files/{rpath}", session.jupyter_url))
            .send()
            .map_err(|e| e.to_string())?;
        if raw_resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if raw_resp.status().is_success() {
            let bytes = raw_resp.bytes().map_err(|e| e.to_string())?;
            if let Some(p) = local_path.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::write(local_path, &bytes).map_err(|e| e.to_string())?;
            return Ok(Some(local_path.to_path_buf()));
        }
        let st = resp.status();
        let txt = resp.text().unwrap_or_default();
        return Err(format!("Jupyter download {rpath} failed ({st}): {txt}"));
    }
    let data: Value = resp.json().map_err(|e| e.to_string())?;
    let fmt = data.get("format").and_then(|v| v.as_str()).unwrap_or("text");
    let content = data.get("content").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(p) = local_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    if fmt == "base64" {
        let cleaned: String = content.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        let bytes = B64.decode(&cleaned).map_err(|e| e.to_string())?;
        fs::write(local_path, bytes).map_err(|e| e.to_string())?;
    } else {
        fs::write(local_path, content).map_err(|e| e.to_string())?;
    }
    Ok(Some(local_path.to_path_buf()))
}

fn rand_hex_id() -> String {
    let r: u128 = rand::random();
    format!("{r:032x}")
}

pub fn jupyter_exec(
    session: &KaggleInteractiveSession,
    code: &str,
    timeout_s: u64,
) -> Result<String, String> {
    let ws_base = session
        .jupyter_url
        .replace("https://", "wss://")
        .replace("http://", "ws://");
    let ws_url = format!("{ws_base}/api/kernels/{}/channels", session.kernel_id);
    let msg_id = rand_hex_id();
    let sess_id = rand_hex_id();
    let req_payload = json!({
        "header": {
            "msg_id": msg_id,
            "username": "doc_curation",
            "session": sess_id,
            "msg_type": "execute_request",
            "version": "5.3",
        },
        "parent_header": {},
        "metadata": {},
        "content": {
            "code": code,
            "silent": false,
            "store_history": false,
            "user_expressions": {},
            "allow_stdin": false,
        },
    });

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        let (mut ws, _) = tokio::time::timeout(
            Duration::from_secs(timeout_s),
            tokio_tungstenite::connect_async(&ws_url),
        )
        .await
        .map_err(|_| "WebSocket connect timeout".to_string())?
        .map_err(|e| e.to_string())?;

        ws.send(WsMessage::Text(req_payload.to_string().into()))
            .await
            .map_err(|e| e.to_string())?;

        let mut chunks = Vec::new();
        while let Some(frame) = tokio::time::timeout(Duration::from_secs(timeout_s), ws.next())
            .await
            .map_err(|_| "Jupyter execution timed out".to_string())?
        {
            let msg = frame.map_err(|e| e.to_string())?;
            if let WsMessage::Text(txt) = msg {
                let Ok(v) = serde_json::from_str::<Value>(&txt) else {
                    continue;
                };
                if v.pointer("/parent_header/msg_id").and_then(|x| x.as_str()) != Some(&msg_id) {
                    continue;
                }
                match v.get("msg_type").and_then(|x| x.as_str()) {
                    Some("stream") => {
                        if let Some(t) = v.pointer("/content/text").and_then(|x| x.as_str()) {
                            chunks.push(t.to_string());
                        }
                    }
                    Some("error") => {
                        let ename = v.pointer("/content/ename").and_then(|x| x.as_str()).unwrap_or("");
                        let evalue = v.pointer("/content/evalue").and_then(|x| x.as_str()).unwrap_or("");
                        return Err(format!("Jupyter execution error: {ename}: {evalue}"));
                    }
                    Some("status")
                        if v.pointer("/content/execution_state").and_then(|x| x.as_str())
                            == Some("idle") =>
                    {
                        break;
                    }
                    _ => {}
                }
            }
        }
        let _ = ws.close(None).await;
        Ok(chunks.concat())
    })
}

#[allow(clippy::too_many_arguments)]
pub fn run_on_kaggle_interactive(
    slug: &str,
    script_path: &Path,
    out_dir: &Path,
    output_files: &[String],
    extra_uploads: &BTreeMap<String, PathBuf>,
    machine_shape: &str,
    log_name: &str,
    poll_interval_s: f64,
    max_wait_s: f64,
    auto_cancel: bool,
) -> Result<Value, String> {
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let session = start_kaggle_session(slug, machine_shape, "script", "python", true, 180)?;
    eprintln!("[kaggle-run] session_id={} kernel_id={}", session.session_id, session.kernel_id);
    let mut downloaded: BTreeMap<String, String> = BTreeMap::new();
    let mut pid: Option<i64> = None;
    let mut completed = false;

    let res = (|| -> Result<(), String> {
        let remote_script = jupyter_upload_file(&session, script_path, None)?;
        for (rel, src) in extra_uploads {
            jupyter_upload_file(&session, src, Some(rel))?;
        }
        let stem = Path::new(&remote_script)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("job");
        let done_marker = format!("/kaggle/working/.{stem}.done");
        let launch_code = format!(
            "import os, subprocess\n\
            if os.path.exists({done_marker:?}): os.remove({done_marker:?})\n\
            cmd = ['bash', '-lc', 'python3 -u /kaggle/working/{remote_script} > /kaggle/working/{log_name} 2>&1; rc=$?; echo $rc > {done_marker}']\n\
            p = subprocess.Popen(cmd, start_new_session=True)\n\
            print(f'PID={{p.pid}}')\n"
        );
        let launch_out = jupyter_exec(&session, &launch_code, 120)?;
        let pid_re = Regex::new(r"PID=(\d+)").unwrap();
        let cap = pid_re
            .captures(&launch_out)
            .ok_or_else(|| format!("Failed to parse PID from: {launch_out}"))?;
        let parsed_pid: i64 = cap[1].parse().map_err(|_| "Bad PID".to_string())?;
        pid = Some(parsed_pid);

        let t0 = Instant::now();
        let mut consec_err = 0usize;
        while t0.elapsed().as_secs_f64() < max_wait_s {
            let probe_code = build_probe_pid_py(&done_marker, parsed_pid);
            let alive = match jupyter_exec(&session, &probe_code, 30) {
                Ok(st) => {
                    consec_err = 0;
                    st.contains("ALIVE") && !st.contains("DONE")
                }
                Err(_) => {
                    consec_err += 1;
                    if consec_err >= 5 {
                        break;
                    }
                    true
                }
            };
            let mut to_dl = vec![log_name.to_string()];
            to_dl.extend(output_files.iter().cloned());
            for rfile in to_dl {
                let name = Path::new(&rfile)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&rfile);
                match jupyter_download_file(&session, &rfile, &out_dir.join(name)) {
                    Ok(Some(lp)) => {
                        downloaded.insert(rfile, lp.to_string_lossy().into_owned());
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("[kaggle-run] download warning ({rfile}): {e}"),
                }
            }
            if !alive {
                completed = true;
                break;
            }
            std::thread::sleep(Duration::from_secs_f64(poll_interval_s.max(0.5)));
        }

        let mut to_dl = vec![log_name.to_string()];
        to_dl.extend(output_files.iter().cloned());
        for rfile in to_dl {
            let name = Path::new(&rfile)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&rfile);
            match jupyter_download_file(&session, &rfile, &out_dir.join(name)) {
                Ok(Some(lp)) => {
                    downloaded.insert(rfile, lp.to_string_lossy().into_owned());
                }
                Ok(None) => {}
                Err(e) => eprintln!("[kaggle-run] final download warning ({rfile}): {e}"),
            }
        }
        Ok(())
    })();

    if auto_cancel {
        let _ = cancel_kaggle_session(session.session_id);
    }
    res?;
    Ok(json!({
        "slug": slug,
        "session_id": session.session_id,
        "pid": pid,
        "completed": completed,
        "downloaded": downloaded,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_batch_slug() {
        assert_eq!(batch_slug("my book / 2", "remote_batch"), "my_book_2");
        assert_eq!(batch_slug("", "remote_batch"), "remote_batch");
        assert_eq!(batch_slug("", "x"), "x");
    }

    #[test]
    fn test_zip_batch_extra_files_dirs_and_skips() {
        let tmp = tempfile::tempdir().unwrap();
        let st = tmp.path().join("stage");
        fs::create_dir_all(st.join("pages")).unwrap();
        fs::write(st.join("pages/p1.jpg"), b"x").unwrap();
        fs::write(st.join("manifest.json"), "{}").unwrap();
        fs::write(st.join("old.zip"), b"z").unwrap();
        fs::write(st.join("old.ipynb"), "{}").unwrap();
        fs::write(st.join("runner.py"), "# stale\n").unwrap();
        let runner = tmp.path().join("real_runner.py");
        fs::write(&runner, "# real\n").unwrap();
        let adapter = tmp.path().join("adapter");
        fs::create_dir_all(&adapter).unwrap();
        fs::write(adapter.join("adapter_config.json"), "{}").unwrap();

        let mut extra_f = BTreeMap::new();
        extra_f.insert("runner.py".into(), runner);
        let mut extra_d = BTreeMap::new();
        extra_d.insert("adapter".into(), adapter);

        let zp = zip_batch(
            &st,
            None,
            "batch.zip",
            &extra_f,
            &extra_d,
            &[".zip", ".ipynb"],
            &["runner.py"],
        )
        .unwrap();

        let mut za = ZipArchive::new(fs::File::open(&zp).unwrap()).unwrap();
        let mut names = Vec::new();
        for i in 0..za.len() {
            names.push(za.by_index(i).unwrap().name().to_string());
        }
        assert!(names.contains(&"manifest.json".to_string()));
        assert!(names.contains(&"pages/p1.jpg".to_string()));
        assert!(names.contains(&"runner.py".to_string()));
        assert!(names.contains(&"adapter/adapter_config.json".to_string()));
        assert!(!names.iter().any(|n| n.ends_with(".zip") || n.ends_with(".ipynb")));
    }

    #[test]
    fn test_build_colab_notebook_and_unpack() {
        let tmp = tempfile::tempdir().unwrap();
        let setup = "#@title Install something\nprint('setup')\n".to_string();
        let nb_path = build_colab_notebook(
            &tmp.path().join("nb.ipynb"),
            "Demo job",
            "run_me.py",
            &["--input-dir".into(), "{BATCH}".into(), "--out-dir".into(), "{OUT}".into()],
            Some("demo batch"),
            "1 item",
            "demo.zip",
            "/content/out",
            Some("demo_results.zip"),
            &[setup],
            &["note one".into()],
            DEFAULT_COLAB_DRIVE_DIR,
        )
        .unwrap();
        let nb: Value = serde_json::from_str(&fs::read_to_string(&nb_path).unwrap()).unwrap();
        assert_eq!(nb["nbformat"], 4);
        assert_eq!(nb["metadata"]["accelerator"], "GPU");
        let cells = nb["cells"].as_array().unwrap();
        assert_eq!(cells.len(), 7);

        let results = tmp.path().join("results.zip");
        {
            let mut zw = ZipWriter::new(fs::File::create(&results).unwrap());
            zw.start_file("out/one.md", SimpleFileOptions::default()).unwrap();
            zw.write_all(b"x").unwrap();
            zw.finish().unwrap();
        }
        let out_dir = unpack_results(&results, Some(&tmp.path().join("unpacked"))).unwrap();
        assert_eq!(fs::read_to_string(out_dir.join("out/one.md")).unwrap(), "x");
    }

    #[test]
    fn test_kaggle_sdk_python_indentation() {
        let start_py = build_start_kaggle_session_py("u/s", "NvidiaTeslaT4", "script", "python", true, 120);
        assert!(start_py.contains("\n  req = ApiCreateKernelSessionRequest()\n"));
        assert!(start_py.contains("\n    time.sleep(4);"));

        let cancel_py = build_cancel_kaggle_session_py(42);
        assert!(cancel_py.contains("\n  req = ApiCancelKernelSessionRequest();"));

        let probe_py = build_probe_pid_py("/kaggle/working/.job.done", 123);
        assert!(probe_py.contains("\n  st = open("));

        for script in [&start_py, &cancel_py, &probe_py] {
            let st = Command::new("python3")
                .arg("-c")
                .arg("import ast, sys; ast.parse(sys.stdin.read())")
                .stdin(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut c| {
                    use std::io::Write;
                    c.stdin.as_mut().unwrap().write_all(script.as_bytes()).unwrap();
                    c.wait()
                });
            if let Ok(status) = st {
                assert!(status.success(), "Python syntax error in:\n{script}");
            }
        }
    }
}
