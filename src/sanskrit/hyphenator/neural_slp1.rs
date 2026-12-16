//! ONNX Runtime inference in Rust (`ort`) for the distilled SLP1 Sanskrit hyphenator.

use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::Tensor;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::slp1_codec::{apply_slp1_predictions_to_text, text_to_ids_and_cats};

const MAX_WINDOW: usize = 512;
const OVERLAP: usize = 64;

static SESSION_CACHE: OnceLock<Mutex<HashMap<PathBuf, Session>>> = OnceLock::new();

pub fn default_local_hyphenator_dir() -> PathBuf {
    let manifest_cand = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("doc_curation/data/models/sanskrit-hyphenator-slp1");
    if manifest_cand.is_dir() {
        return manifest_cand;
    }
    PathBuf::from("doc_curation/data/models/sanskrit-hyphenator-slp1")
}

pub fn resolve_onnx_model_path(model_dir: Option<&Path>) -> Option<PathBuf> {
    let base = match model_dir {
        Some(p) => p.to_path_buf(),
        None => {
            if let Ok(env_d) = std::env::var("DOC_CURATION_HYPHENATOR_MODEL_DIR") {
                if !env_d.is_empty() {
                    PathBuf::from(env_d)
                } else {
                    default_local_hyphenator_dir()
                }
            } else {
                default_local_hyphenator_dir()
            }
        }
    };
    for fname in ["hyphenator_slp1.onnx", "hyphenator_slp1_int8.onnx"] {
        let cand = base.join(fname);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

pub fn resolve_ort_dylib_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ORT_DYLIB_PATH") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    for cand in [
        "/usr/lib/libonnxruntime.so",
        "/usr/local/lib/libonnxruntime.so",
        "/usr/lib/x86_64-linux-gnu/libonnxruntime.so",
    ] {
        let pb = PathBuf::from(cand);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let venv_glob = crate::hugo_site::expanduser(
        "~/gitland/python_venv/lib/python*/site-packages/onnxruntime/capi/libonnxruntime.so*",
    );
    if let Ok(paths) = glob::glob(&venv_glob) {
        for p in paths.flatten() {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn ensure_ort_initialized() -> Result<(), String> {
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| {
        let dylib = resolve_ort_dylib_path().ok_or_else(|| {
            "libonnxruntime.so not found (set ORT_DYLIB_PATH or install onnxruntime)".to_string()
        })?;
        let builder = ort::init_from(&dylib)
            .map_err(|e| format!("ort::init_from {}: {e}", dylib.display()))?;
        let _ = builder.commit();
        Ok(())
    })
    .clone()
}

pub fn is_neural_hyphenator_available(model_dir: Option<&Path>) -> bool {
    if std::env::var("DOC_CURATION_HYPHENATOR_BACKEND")
        .map(|v| v.eq_ignore_ascii_case("trie"))
        .unwrap_or(false)
    {
        return false;
    }
    resolve_onnx_model_path(model_dir).is_some() && resolve_ort_dylib_path().is_some()
}

fn load_session(onnx_path: &Path) -> Result<Session, String> {
    ensure_ort_initialized()?;
    Session::builder()
        .map_err(|e| format!("ort SessionBuilder: {e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| format!("ort optimization level: {e}"))?
        .with_intra_threads(2)
        .map_err(|e| format!("ort intra_threads: {e}"))?
        .with_inter_threads(1)
        .map_err(|e| format!("ort inter_threads: {e}"))?
        .commit_from_file(onnx_path)
        .map_err(|e| format!("ort commit_from_file {}: {e}", onnx_path.display()))
}

fn softmax_row(logits: &[f32]) -> Vec<f64> {
    let max_v = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let exps: Vec<f64> = logits.iter().map(|&x| ((x - max_v) as f64).exp()).collect();
    let sum: f64 = exps.iter().sum::<f64>().max(1e-12);
    exps.into_iter().map(|e| e / sum).collect()
}

fn run_window(
    session: &mut Session,
    ids: &[i64],
    cats: &[i64],
) -> Result<(Vec<Vec<f64>>, Vec<i64>), String> {
    let len = ids.len();
    let t_ids = Tensor::from_array(([1usize, len], ids.to_vec())).map_err(|e| e.to_string())?;
    let t_cats = Tensor::from_array(([1usize, len], cats.to_vec())).map_err(|e| e.to_string())?;
    let outputs = session
        .run(ort::inputs![
            "char_ids" => t_ids,
            "phon_cats" => t_cats,
        ])
        .map_err(|e| format!("ort run failed: {e}"))?;

    let (sep_shape, sep_flat) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| e.to_string())?;
    let (cl_shape, cl_flat) = outputs[1]
        .try_extract_tensor::<f32>()
        .map_err(|e| e.to_string())?;

    let num_sep = sep_shape[sep_shape.len() - 1] as usize;
    let num_cl = cl_shape[cl_shape.len() - 1] as usize;

    let mut sep_probs = Vec::with_capacity(len);
    let mut clause_preds = Vec::with_capacity(len);
    for i in 0..len {
        let row_s = &sep_flat[i * num_sep..(i + 1) * num_sep];
        sep_probs.push(softmax_row(row_s));
        let row_c = &cl_flat[i * num_cl..(i + 1) * num_cl];
        let argmax = row_c
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(k, _)| k as i64)
            .unwrap_or(0);
        clause_preds.push(argmax);
    }
    Ok((sep_probs, clause_preds))
}

pub fn predict_slp1_probs(
    slp_str: &str,
    model_dir: Option<&Path>,
) -> Result<(Vec<Vec<f64>>, Vec<i64>), String> {
    if slp_str.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let onnx_path = resolve_onnx_model_path(model_dir)
        .ok_or_else(|| "No ONNX hyphenator model found".to_string())?;
    let cache = SESSION_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().unwrap();
    if !guard.contains_key(&onnx_path) {
        let sess = load_session(&onnx_path)?;
        guard.insert(onnx_path.clone(), sess);
    }
    let session = guard.get_mut(&onnx_path).unwrap();

    let (ids, cats) = text_to_ids_and_cats(slp_str);
    let total = ids.len();
    if total <= MAX_WINDOW {
        return run_window(session, &ids, &cats);
    }

    let mut sep_probs = vec![vec![0.0; 5]; total];
    let mut clause_out = vec![0i64; total];
    let step = MAX_WINDOW - OVERLAP;
    let mut start = 0usize;
    while start < total {
        let end = total.min(start + MAX_WINDOW);
        let (sp, cp) = run_window(session, &ids[start..end], &cats[start..end])?;
        let w_from = if start == 0 { 0 } else { OVERLAP / 2 };
        for k in w_from..(end - start) {
            sep_probs[start + k] = sp[k].clone();
            clause_out[start + k] = cp[k];
        }
        if end == total {
            break;
        }
        start += step;
    }
    Ok((sep_probs, clause_out))
}

pub fn predict_slp1_tags(
    slp_str: &str,
    model_dir: Option<&Path>,
) -> Result<(Vec<i64>, Vec<i64>), String> {
    let (sp, cp) = predict_slp1_probs(slp_str, model_dir)?;
    let tags = sp
        .into_iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(i, _)| i as i64)
                .unwrap_or(0)
        })
        .collect();
    Ok((tags, cp))
}

pub fn neural_hyphene(
    text: &str,
    clause_newlines: bool,
    model_dir: Option<&Path>,
) -> Result<String, String> {
    if text.is_empty() {
        return Ok(String::new());
    }
    Ok(apply_slp1_predictions_to_text(
        text,
        |s| predict_slp1_probs(s, model_dir),
        clause_newlines,
    ))
}
