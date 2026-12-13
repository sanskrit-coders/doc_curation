use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use std::collections::HashMap;

use doc_curation::sanskrit::accent::shatapatha_batch as sb;

#[pyfunction]
fn sb_batch_normalize_kanda_token(val: &str) -> String {
    sb::normalize_kanda_token(val)
}

#[pyfunction]
fn sb_batch_kanda_tag_for_rel(rel_posix: &str) -> String {
    sb::kanda_tag_for_rel(rel_posix)
}

#[pyfunction]
fn sb_batch_reason_bucket(reason: &str) -> String {
    sb::reason_bucket(reason)
}

#[pyfunction]
fn sb_batch_first_us_mark(vp_text: &str) -> Option<String> {
    sb::first_us_mark(vp_text)
}

#[pyfunction]
fn sb_batch_vp_body_to_clean_for_audit(vp_body: &str) -> String {
    sb::vp_body_to_clean_for_audit(vp_body)
}

#[pyfunction]
#[pyo3(signature = (just, counts, corpus_tags))]
fn sb_batch_enrich_provenance_with_counts(
    just: &str,
    counts: HashMap<String, i64>,
    corpus_tags: Vec<String>,
) -> (String, Vec<String>) {
    sb::enrich_provenance_with_counts(just, &counts, &corpus_tags)
}

#[pyfunction]
#[pyo3(signature = (sb_root, kandas=None))]
fn sb_batch_discover_sb_content_files(sb_root: &str, kandas: Option<Vec<String>>) -> Vec<String> {
    sb::discover_sb_content_files(sb_root, kandas.as_deref())
}

#[pyfunction]
fn sb_batch_has_sb_marks(s: &str) -> bool { sb::has_sb_marks(s) }
#[pyfunction]
fn sb_batch_has_forbidden_ta(s: &str) -> bool { sb::has_forbidden_ta(s) }
#[pyfunction]
fn sb_batch_has_forbidden_ek(s: &str) -> bool { sb::has_forbidden_ek(s) }
#[pyfunction]
fn sb_batch_has_weak_placeholder_provenance(s: &str) -> bool { sb::has_weak_placeholder_provenance(s) }
#[pyfunction]
fn sb_batch_has_zero_corpus_count(s: &str) -> bool { sb::has_zero_corpus_count(s) }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(sb_batch_normalize_kanda_token, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_kanda_tag_for_rel, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_reason_bucket, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_first_us_mark, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_vp_body_to_clean_for_audit, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_enrich_provenance_with_counts, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_discover_sb_content_files, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_has_sb_marks, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_has_forbidden_ta, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_has_forbidden_ek, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_has_weak_placeholder_provenance, m)?)?;
    m.add_function(wrap_pyfunction!(sb_batch_has_zero_corpus_count, m)?)?;
    Ok(())
}
