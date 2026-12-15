use pyo3::prelude::*;
use pyo3::types::PyDict;

use doc_curation::sanskrit::proofread_check::{self, ProofreadIssue};

fn to_pylist(py: Python<'_>, issues: Vec<ProofreadIssue>) -> PyResult<PyObject> {
    let list = pyo3::types::PyList::empty(py);
    for it in issues {
        let d = PyDict::new(py);
        d.set_item("kind", it.kind)?;
        d.set_item("line", it.line)?;
        d.set_item("message", it.message)?;
        list.append(d)?;
    }
    Ok(list.into_any().unbind())
}

#[pyfunction]
fn check_footnotes(py: Python<'_>, text: &str) -> PyResult<PyObject> {
    to_pylist(py, proofread_check::check_footnotes(text))
}

#[pyfunction]
fn check_page_markers(py: Python<'_>, text: &str) -> PyResult<PyObject> {
    to_pylist(py, proofread_check::check_page_markers(text))
}

#[pyfunction]
fn find_unresolved_suggestions(py: Python<'_>, text: &str) -> PyResult<PyObject> {
    to_pylist(py, proofread_check::find_unresolved_suggestions(text))
}

#[pyfunction]
fn find_junk_lines(py: Python<'_>, text: &str) -> PyResult<PyObject> {
    to_pylist(py, proofread_check::find_junk_lines(text))
}

#[pyfunction]
fn find_js_include_edits(py: Python<'_>, text: &str, changed_lines: Vec<usize>) -> PyResult<PyObject> {
    to_pylist(py, proofread_check::find_js_include_edits(text, &changed_lines))
}

#[pyfunction]
fn check_markdown(py: Python<'_>, text: &str) -> PyResult<PyObject> {
    to_pylist(py, proofread_check::check_markdown(text))
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(check_footnotes, m)?)?;
    m.add_function(wrap_pyfunction!(check_page_markers, m)?)?;
    m.add_function(wrap_pyfunction!(find_unresolved_suggestions, m)?)?;
    m.add_function(wrap_pyfunction!(find_junk_lines, m)?)?;
    m.add_function(wrap_pyfunction!(find_js_include_edits, m)?)?;
    m.add_function(wrap_pyfunction!(check_markdown, m)?)?;
    Ok(())
}
