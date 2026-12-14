use std::collections::HashMap;
use std::path::Path;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use doc_curation::sanskrit::mahabhashya::{self, BuildConfig};

fn to_pyerr(e: impl std::fmt::Display) -> PyErr {
  PyValueError::new_err(e.to_string())
}

#[pyfunction]
fn mahabhashya_clean_devanagari_encoding(text: &str) -> String {
  mahabhashya::clean_devanagari_encoding(text)
}

#[pyfunction]
fn mahabhashya_clean_commentary_chunk(text: &str) -> String {
  mahabhashya::clean_commentary_chunk(text)
}

#[pyfunction]
fn mahabhashya_clean_bhashya_mula(text: &str) -> String {
  mahabhashya::clean_bhashya_mula(text)
}

#[pyfunction]
fn mahabhashya_format_bhashya_vp(text: &str, hyphen_map: HashMap<String, String>) -> String {
  mahabhashya::format_bhashya_vp(text, &hyphen_map)
}

#[pyfunction]
fn mahabhashya_clean_subrahmanya_lines(lines: Vec<String>) -> String {
  mahabhashya::clean_subrahmanya_lines(&lines)
}

#[pyfunction]
fn mahabhashya_split_subrahmanya_overview(cleaned_text: &str) -> (String, String) {
  mahabhashya::split_subrahmanya_overview(cleaned_text)
}

#[pyfunction]
fn mahabhashya_clean_charudev_lines(lines: Vec<String>) -> String {
  mahabhashya::clean_charudev_lines(&lines)
}

#[pyfunction]
fn mahabhashya_split_sanskrit_sentences(text: &str) -> Vec<String> {
  mahabhashya::split_sanskrit_sentences(text)
}

#[pyfunction]
fn mahabhashya_split_bhashya_to_indike_sections(
  bhashya_text: &str,
  indike_sa_sections: Vec<String>,
) -> Vec<String> {
  mahabhashya::split_bhashya_to_indike_sections(bhashya_text, &indike_sa_sections)
}

#[pyfunction]
fn mahabhashya_split_subrahmanya_to_sections(
  sub_body: &str,
  dev_sections: Vec<String>,
) -> Vec<String> {
  mahabhashya::split_subrahmanya_to_sections(sub_body, &dev_sections)
}

#[pyfunction]
fn mahabhashya_build_sarva_prastuti_json(config_json: &str) -> PyResult<String> {
  let cfg: BuildConfig = serde_json::from_str(config_json).map_err(to_pyerr)?;
  let rep = mahabhashya::build_sarva_prastuti(&cfg).map_err(to_pyerr)?;
  serde_json::to_string(&rep).map_err(to_pyerr)
}

#[pyfunction]
fn mahabhashya_verify_sarva_prastuti_json(sarva_dir: &str) -> PyResult<String> {
  let (ok, stats, errors) =
    mahabhashya::verify_sarva_prastuti(Path::new(sarva_dir)).map_err(to_pyerr)?;
  let val = serde_json::json!({
    "ok": ok,
    "stats": stats,
    "errors": errors,
  });
  serde_json::to_string(&val).map_err(to_pyerr)
}

#[pyfunction]
fn mahabhashya_upgrade_vol1_from_chitrapathak_json(
  orig_md_path: &str,
  jsonl_path: &str,
  out_md_path: &str,
  printed_offset: i32,
) -> PyResult<String> {
  let rep = mahabhashya::upgrade_subrahmanya_vol1_from_chitrapathak(
    Path::new(orig_md_path),
    Path::new(jsonl_path),
    Path::new(out_md_path),
    printed_offset,
  )
  .map_err(to_pyerr)?;
  serde_json::to_string(&rep).map_err(to_pyerr)
}

#[pyfunction]
fn mahabhashya_upgrade_charudev_from_chitrapathak_json(
  orig_path: &str,
  jsonl_paths: Vec<String>,
  out_path: &str,
) -> PyResult<String> {
  let jps: Vec<std::path::PathBuf> = jsonl_paths.into_iter().map(std::path::PathBuf::from).collect();
  let rep = mahabhashya::upgrade_charudev_from_chitrapathak(
    Path::new(orig_path),
    &jps,
    Path::new(out_path),
  )
  .map_err(to_pyerr)?;
  serde_json::to_string(&rep).map_err(to_pyerr)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
  m.add_function(wrap_pyfunction!(mahabhashya_clean_devanagari_encoding, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_clean_commentary_chunk, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_clean_bhashya_mula, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_format_bhashya_vp, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_clean_subrahmanya_lines, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_split_subrahmanya_overview, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_clean_charudev_lines, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_split_sanskrit_sentences, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_split_bhashya_to_indike_sections, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_split_subrahmanya_to_sections, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_build_sarva_prastuti_json, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_verify_sarva_prastuti_json, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_upgrade_vol1_from_chitrapathak_json, m)?)?;
  m.add_function(wrap_pyfunction!(mahabhashya_upgrade_charudev_from_chitrapathak_json, m)?)?;
  Ok(())
}
