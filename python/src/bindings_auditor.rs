use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use doc_curation::sanskrit::accent::auditor as A;

struct PyCounter<'py> {
    obj: Bound<'py, PyAny>,
}
impl<'py> A::CounterLike for PyCounter<'py> {
    fn count(&self, word: &str, corpus: &str) -> i64 {
        self.obj.call_method1("count", (word, corpus)).and_then(|v| v.extract::<i64>()).unwrap_or(0)
    }
    fn count_with_stem(&self, word: &str, corpus: &str) -> (i64, i64) {
        match self.obj.call_method1("count_with_stem", (word, corpus)) {
            Ok(v) => {
                let a: i64 = v.get_item(0).and_then(|x| x.extract()).unwrap_or(0);
                let b: i64 = v.get_item(1).and_then(|x| x.extract()).unwrap_or(0);
                (a,b)
            }
            Err(_) => (0,0)
        }
    }
}

fn finding_to_py(py: Python<'_>, f: &A::AuditFinding) -> PyResult<PyObject> {
    let d = PyDict::new(py);
    d.set_item("category", &f.category)?;
    d.set_item("path", &f.path)?;
    d.set_item("line", &f.line)?;
    d.set_item("detail", &f.detail)?;
    Ok(d.into())
}

#[pyfunction]
#[pyo3(signature = (markdown_text, paired_vp_text=None, summary_include_substring=None))]
fn auditor_extract_canonical_padapatha_blocks(py: Python<'_>, markdown_text: &str, paired_vp_text: Option<&str>, summary_include_substring: Option<&str>) -> PyResult<PyObject> {
    let blocks = A::extract_canonical_padapatha_blocks(markdown_text, paired_vp_text, summary_include_substring);
    let out = PyList::empty(py);
    for b in blocks {
        let d = PyDict::new(py);
        d.set_item("pp_summary", b.pp_summary)?;
        d.set_item("pp_body", b.pp_body)?;
        d.set_item("mula", b.mula)?;
        d.set_item("vp", b.vp)?;
        let comm = PyDict::new(py);
        for (k,v) in b.commentaries.iter() { comm.set_item(k, v)?; }
        d.set_item("commentaries", comm)?;
        out.append(d)?;
    }
    Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (markdown_text, path="", paired_vp_text=None, is_ekagnikandam=None, counter=None, summary_include_substring=None))]
fn auditor_audit_padapatha_heuristics(py: Python<'_>, markdown_text: &str, path: &str, paired_vp_text: Option<&str>, is_ekagnikandam: Option<bool>, counter: Option<Bound<'_, PyAny>>, summary_include_substring: Option<&str>) -> PyResult<PyObject> {
    let counter_wrap = counter.as_ref().map(|c| PyCounter { obj: c.clone() });
    let counter_ref = counter_wrap.as_ref().map(|c| c as &dyn A::CounterLike);
    let (findings, n_blocks) = A::audit_padapatha_markdown(markdown_text, path, paired_vp_text, is_ekagnikandam, counter_ref, summary_include_substring);
    let list = PyList::empty(py);
    for f in &findings { list.append(finding_to_py(py, f)?)?; }
    let tup = (list.into_pyobject(py)?, n_blocks).into_pyobject(py)?;
    Ok(tup.into())
}

#[pyfunction]
#[pyo3(signature = (vp_text, path=""))]
fn auditor_audit_vp_file_for_tiikaa_includes(py: Python<'_>, vp_text: &str, path: &str) -> PyResult<PyObject> {
    let findings = A::audit_vp_file_for_tiikaa_includes(vp_text, path);
    let list = PyList::empty(py);
    for f in &findings { list.append(finding_to_py(py, f)?)?; }
    Ok(list.into())
}

#[pyfunction]
fn auditor_strip_js_includes(text: &str) -> String { A::strip_js_includes(text) }

#[pyfunction]
fn auditor_strip_marks_for_probe(s: &str) -> String { A::strip_marks_for_probe(s) }

#[pyfunction]
#[pyo3(signature = (tika_dir, vp_dir=None, with_corpus_counts=false))]
fn auditor_audit_shaunaka_padapatha_vs_samhita(tika_dir: &str, vp_dir: Option<&str>, with_corpus_counts: bool) -> PyResult<String> {
    let summary = doc_curation::sanskrit::accent::padapatha_samhita_audit::audit_shaunaka_padapatha_vs_samhita(tika_dir, vp_dir, with_corpus_counts)
        .map_err(pyo3::exceptions::PyValueError::new_err)?;
    serde_json::to_string(&summary).map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))
}

#[pyfunction]
#[pyo3(signature = (tika_dir, fixes_json, vp_dir=None, dry_run=false))]
fn auditor_apply_shaunaka_token_fixes(tika_dir: &str, fixes_json: &str, vp_dir: Option<&str>, dry_run: bool) -> PyResult<Vec<String>> {
    let fixes: Vec<doc_curation::sanskrit::accent::padapatha_samhita_audit::TokenFixSpec> =
        serde_json::from_str(fixes_json).map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
    doc_curation::sanskrit::accent::padapatha_samhita_audit::apply_shaunaka_token_fixes(tika_dir, vp_dir, &fixes, dry_run)
        .map_err(pyo3::exceptions::PyValueError::new_err)
}

#[pyfunction]
fn auditor_us_marks_to_classical_pada(pp_raw: &str, us_marks: Vec<String>) -> Option<String> {
    doc_curation::sanskrit::accent::padapatha_samhita_audit::us_marks_to_classical_pada(pp_raw, &us_marks)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(auditor_extract_canonical_padapatha_blocks, m)?)?;
    m.add_function(wrap_pyfunction!(auditor_audit_padapatha_heuristics, m)?)?;
    m.add_function(wrap_pyfunction!(auditor_audit_vp_file_for_tiikaa_includes, m)?)?;
    m.add_function(wrap_pyfunction!(auditor_strip_js_includes, m)?)?;
    m.add_function(wrap_pyfunction!(auditor_strip_marks_for_probe, m)?)?;
    m.add_function(wrap_pyfunction!(auditor_audit_shaunaka_padapatha_vs_samhita, m)?)?;
    m.add_function(wrap_pyfunction!(auditor_apply_shaunaka_token_fixes, m)?)?;
    m.add_function(wrap_pyfunction!(auditor_us_marks_to_classical_pada, m)?)?;
    Ok(())
}
