use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};

use doc_curation::sanskrit::accent::{shatapatha, shatapatha_solver};

fn sb_syllable_to_py(py: Python<'_>, s: &shatapatha::SbSyllable) -> PyResult<PyObject> {
    let d = PyDict::new(py);
    d.set_item("key", PyTuple::new(py, [s.key.0.as_str(), s.key.1.as_str()])?)?;
    d.set_item("mark", &s.mark)?;
    d.set_item("before_pause", s.before_pause)?;
    d.set_item("raw", &s.raw)?;
    Ok(d.into())
}

#[pyfunction]
fn sb_strip_weber_footnotes(text: &str) -> String { shatapatha::strip_weber_footnotes(text) }
#[pyfunction]
fn sb_strip_shri_pratika(text: &str) -> String { shatapatha::strip_shri_pratika(text) }
#[pyfunction]
fn sb_normalize_kanva_mula_for_sb(text: &str) -> String { shatapatha::normalize_kanva_mula_for_sb(text) }
#[pyfunction]
fn sb_normalize_sb_orthography(text: &str) -> String { shatapatha::normalize_sb_orthography(text) }

#[pyfunction]
#[pyo3(signature = (text, source="weber"))]
fn sb_extract_sb_syllables(py: Python<'_>, text: &str, source: &str) -> PyResult<PyObject> {
    let syls = shatapatha::extract_sb_syllables(text, source);
    let items: Vec<PyObject> = syls.iter().map(|s| sb_syllable_to_py(py, s)).collect::<PyResult<_>>()?;
    Ok(PyList::new(py, items)?.into())
}

#[pyfunction]
#[pyo3(signature = (us_marks, style="weber", next_first_mark=None))]
fn sb_us_marks_to_sb_marks(us_marks: Vec<String>, style: &str, next_first_mark: Option<&str>) -> Vec<String> {
    shatapatha::us_marks_to_sb_marks(&us_marks, style, next_first_mark)
}

#[pyfunction]
fn sb_format_padapatha_block(items: Vec<(String, String, String, bool, bool)>) -> String {
    // items: (ar, ref, prov, vyat, solid)
    let items: Vec<doc_curation::sanskrit::accent::reconciler::PadapathaItem> = items.into_iter().map(|(ar, r, prov, vyat, solid)| {
        doc_curation::sanskrit::accent::reconciler::PadapathaItem { ar, r#ref: r, prov, vyat, solid }
    }).collect();
    shatapatha::format_padapatha_block(&items)
}

// ---- shatapatha_solver pure helpers ----

#[pyfunction]
fn ss_fast_syllable_count(word: &str) -> usize { shatapatha_solver::fast_syllable_count(word) }

#[pyfunction]
fn ss_fast_apply_us_marks(tok: &str, marks: Vec<String>) -> String { shatapatha_solver::fast_apply_us_marks(tok, &marks) }

#[pyfunction]
fn ss_fast_syllables_with_marks(text: &str) -> (Vec<(String,String)>, Vec<String>) {
    shatapatha_solver::fast_syllables_with_marks(text)
}

#[pyfunction]
#[pyo3(signature = (text, source="weber"))]
fn ss_fast_extract_sb_syllables(py: Python<'_>, text: &str, source: &str) -> PyResult<PyObject> {
    let syls = shatapatha_solver::fast_extract_sb_syllables(text, source);
    let items: Vec<PyObject> = syls.iter().map(|s| sb_syllable_to_py(py, s)).collect::<PyResult<_>>()?;
    Ok(PyList::new(py, items)?.into())
}

#[pyfunction]
fn ss_fast_extract_vp_pieces(py: Python<'_>, vp_work: &str) -> PyResult<PyObject> {
    let pieces = shatapatha_solver::fast_extract_vp_pieces(vp_work);
    let out: Vec<PyObject> = pieces.into_iter().map(|p| {
        let d = PyDict::new(py);
        d.set_item("old", p.old).unwrap();
        d.set_item("start", p.start).unwrap();
        d.set_item("end", p.end).unwrap();
        d.set_item("is_sug", p.is_sug).unwrap();
        d.set_item("keys", PyList::new(py, p.keys.iter().map(|(a,b)| PyTuple::new(py, [a.as_str(), b.as_str()]).unwrap()).collect::<Vec<_>>()).unwrap()).unwrap();
        d.into()
    }).collect();
    Ok(PyList::new(py, out)?.into())
}

#[pyfunction]
fn ss_normalize_lookup_key(word_deva: &str) -> String { shatapatha_solver::normalize_lookup_key(word_deva) }
#[pyfunction]
fn ss_pause_norm_slp(slp: &str) -> String { shatapatha_solver::pause_norm_slp(slp) }
#[pyfunction]
fn ss_deva_to_slp(s: &str) -> String { shatapatha_solver::deva_to_slp(s) }
#[pyfunction]
fn ss_slp_to_deva(s: &str) -> String { shatapatha_solver::slp_to_deva(s) }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(sb_strip_weber_footnotes, m)?)?;
    m.add_function(wrap_pyfunction!(sb_strip_shri_pratika, m)?)?;
    m.add_function(wrap_pyfunction!(sb_normalize_kanva_mula_for_sb, m)?)?;
    m.add_function(wrap_pyfunction!(sb_normalize_sb_orthography, m)?)?;
    m.add_function(wrap_pyfunction!(sb_extract_sb_syllables, m)?)?;
    m.add_function(wrap_pyfunction!(sb_us_marks_to_sb_marks, m)?)?;
    m.add_function(wrap_pyfunction!(sb_format_padapatha_block, m)?)?;
    m.add_function(wrap_pyfunction!(ss_fast_syllable_count, m)?)?;
    m.add_function(wrap_pyfunction!(ss_fast_apply_us_marks, m)?)?;
    m.add_function(wrap_pyfunction!(ss_fast_syllables_with_marks, m)?)?;
    m.add_function(wrap_pyfunction!(ss_fast_extract_sb_syllables, m)?)?;
    m.add_function(wrap_pyfunction!(ss_fast_extract_vp_pieces, m)?)?;
    m.add_function(wrap_pyfunction!(ss_normalize_lookup_key, m)?)?;
    m.add_function(wrap_pyfunction!(ss_pause_norm_slp, m)?)?;
    m.add_function(wrap_pyfunction!(ss_deva_to_slp, m)?)?;
    m.add_function(wrap_pyfunction!(ss_slp_to_deva, m)?)?;
    Ok(())
}
