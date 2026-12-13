use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use doc_curation::sanskrit::accent::{rebuild_dicts, vyutpatti};

fn to_pyerr(msg: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(msg.to_string())
}

// ---- vyutpatti pure primitives ----

#[pyfunction]
fn vyutpatti_to_deva_num(s: &str) -> String {
    vyutpatti::to_deva_num(s)
}

#[pyfunction]
fn vyutpatti_strip_all_accents(s: &str) -> String {
    vyutpatti::strip_all_accents(s)
}

#[pyfunction]
fn vyutpatti_fix_virama_trailing_accents(s: &str) -> String {
    vyutpatti::fix_virama_trailing_accents(s)
}

#[pyfunction]
fn vyutpatti_strip_iast_accents_preserving_sh(s: &str) -> String {
    vyutpatti::strip_iast_accents_preserving_sh(s)
}

#[pyfunction]
fn vyutpatti_clean_gana_tokens(words_str: &str) -> Vec<String> {
    vyutpatti::clean_gana_tokens(words_str)
}

#[pyfunction]
fn vyutpatti_apply_us_marks_to_hyph(hyph_bare: &str, marks: Vec<String>) -> String {
    vyutpatti::apply_us_marks_to_hyph(hyph_bare, &marks)
}

#[pyfunction]
fn vyutpatti_single_udatta_idx(marks: Vec<String>) -> Option<usize> {
    vyutpatti::single_udatta_idx(&marks)
}

#[pyfunction]
fn vyutpatti_single_svarita_idx(marks: Vec<String>) -> Option<usize> {
    vyutpatti::single_svarita_idx(&marks)
}

// ---- rebuild_dicts pure path-mapping / command planning ----

#[pyfunction]
fn rebuild_normalize_corpus_key(key: &str) -> PyResult<String> {
    rebuild_dicts::normalize_corpus_key(key).map_err(to_pyerr)
}

#[pyfunction]
fn rebuild_detect_corpora_for_path(norm_path: &str, file_text: Option<String>) -> Vec<String> {
    rebuild_dicts::detect_corpora_for_path(norm_path, file_text.as_deref())
}

#[pyfunction]
fn rebuild_detect_corpora_for_paths(py: Python<'_>, paths: Vec<PyObject>) -> PyResult<Vec<String>> {
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    for obj in paths {
        let bound = obj.bind(py);
        // Accept either a string path or a (path, text_or_none) tuple.
        if let Ok(s) = bound.extract::<String>() {
            let norm = s.replace('\\', "/");
            let text = if norm.ends_with(".md") {
                std::fs::read_to_string(&s).ok()
            } else {
                None
            };
            items.push((norm, text));
        } else if let Ok(tup) = bound.downcast::<pyo3::types::PyTuple>() {
            let p: String = tup.get_item(0)?.extract()?;
            let norm = p.replace('\\', "/");
            let text: Option<String> = tup.get_item(1)?.extract()?;
            items.push((norm, text));
        } else {
            return Err(PyValueError::new_err("expected str path or (path, text) tuple"));
        }
    }
    Ok(rebuild_dicts::detect_corpora_for_paths(&items))
}

#[pyfunction]
fn rebuild_build_rebuild_commands(corpora: Vec<String>, python_exe: &str) -> PyResult<Vec<Vec<String>>> {
    rebuild_dicts::build_rebuild_commands(&corpora, python_exe).map_err(to_pyerr)
}

#[pyfunction]
fn rebuild_corpus_spec(py: Python<'_>, key: &str) -> PyResult<Option<PyObject>> {
    let spec = rebuild_dicts::corpus_spec(key);
    match spec {
        None => Ok(None),
        Some(s) => {
            let d = PyDict::new(py);
            d.set_item("key", s.key)?;
            d.set_item("padasvara_module", s.padasvara_module)?;
            d.set_item("padasvara_args", s.padasvara_args)?;
            d.set_item("prakrti_key", s.prakrti_key)?;
            d.set_item("dict_names", s.dict_names)?;
            d.set_item("updates_unified_lexicon", s.updates_unified_lexicon)?;
            Ok(Some(d.into_any().unbind()))
        }
    }
}

#[pyfunction]
fn rebuild_corpora_from_padapatha_header(header: &str) -> Vec<String> {
    rebuild_dicts::corpora_from_padapatha_header(header)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(vyutpatti_to_deva_num, m)?)?;
    m.add_function(wrap_pyfunction!(vyutpatti_strip_all_accents, m)?)?;
    m.add_function(wrap_pyfunction!(vyutpatti_fix_virama_trailing_accents, m)?)?;
    m.add_function(wrap_pyfunction!(vyutpatti_strip_iast_accents_preserving_sh, m)?)?;
    m.add_function(wrap_pyfunction!(vyutpatti_clean_gana_tokens, m)?)?;
    m.add_function(wrap_pyfunction!(vyutpatti_apply_us_marks_to_hyph, m)?)?;
    m.add_function(wrap_pyfunction!(vyutpatti_single_udatta_idx, m)?)?;
    m.add_function(wrap_pyfunction!(vyutpatti_single_svarita_idx, m)?)?;

    m.add_function(wrap_pyfunction!(rebuild_normalize_corpus_key, m)?)?;
    m.add_function(wrap_pyfunction!(rebuild_detect_corpora_for_path, m)?)?;
    m.add_function(wrap_pyfunction!(rebuild_detect_corpora_for_paths, m)?)?;
    m.add_function(wrap_pyfunction!(rebuild_build_rebuild_commands, m)?)?;
    m.add_function(wrap_pyfunction!(rebuild_corpus_spec, m)?)?;
    m.add_function(wrap_pyfunction!(rebuild_corpora_from_padapatha_header, m)?)?;
    Ok(())
}
