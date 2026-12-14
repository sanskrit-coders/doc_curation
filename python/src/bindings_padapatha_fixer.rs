use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use doc_curation::sanskrit::accent::padapatha_fixer as P;
use doc_curation::sanskrit::accent::auditor as A;
use doc_curation::sanskrit::accent::validator as V;
use doc_curation::sanskrit::accent::reconciler as R;

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_asya_tinanta_misapplied(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_asya_tinanta_misapplied(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_sandhi_leaks(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_sandhi_leaks(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_amredita_bullets(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_amredita_bullets(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true, use_vidyut=false))]
fn padapatha_fixer_repair_abhinihita_te_svarita(markdown_text: &str, skip_js_includes: bool, use_vidyut: bool) -> (String, i32) {
    // vidyut seam: when use_vidyut is requested from Python, the shell should pass a callable-based path.
    // This Rust binding uses only the built-in verb sets (use_vidyut=false behavior for unknown verbs).
    let _ = use_vidyut;
    let no_verb = |_s: &str| false;
    P::repair_abhinihita_te_svarita(markdown_text, skip_js_includes, &no_verb)
}

#[pyfunction]
fn padapatha_fixer_find_mula_accent_on_word(bare: &str, mula_body: &str) -> Option<String> {
    P::find_mula_accent_on_word(bare, mula_body)
}

#[pyfunction]
fn padapatha_fixer_strip_us(s: &str) -> String { P::strip_us(s) }

/// A body-level repair for asya (exposed for shell composition).
#[pyfunction]
fn padapatha_fixer_repair_asya_body(body: &str) -> (String, i32) { P::repair_asya_body(body) }

#[pyfunction]
fn padapatha_fixer_repair_sandhi_leaks_body(body: &str) -> (String, i32) { P::repair_sandhi_leaks_body(body) }

#[pyfunction]
fn padapatha_fixer_repair_amredita_body(body: &str) -> (String, i32) { P::repair_amredita_body(body) }

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_resnick_split_compounds(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_resnick_split_compounds(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_avahayami_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_avahayami_misplits(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_ya_svaha_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_ya_svaha_misplits(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_vaikhanasa_sandhi_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_vaikhanasa_sandhi_misplits(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_bhyas_misplits(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_bhyas_misplits(markdown_text, skip_js_includes)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, skip_js_includes=true))]
fn padapatha_fixer_repair_accusative_8119_before_avahayami(markdown_text: &str, skip_js_includes: bool) -> (String, i32) {
    P::repair_accusative_8119_before_avahayami(markdown_text, skip_js_includes)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_asya_tinanta_misapplied, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_sandhi_leaks, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_amredita_bullets, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_abhinihita_te_svarita, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_find_mula_accent_on_word, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_strip_us, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_asya_body, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_sandhi_leaks_body, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_amredita_body, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_resnick_split_compounds, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_avahayami_misplits, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_ya_svaha_misplits, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_vaikhanasa_sandhi_misplits, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_bhyas_misplits, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_fixer_repair_accusative_8119_before_avahayami, m)?)?;
    Ok(())
}
