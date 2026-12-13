use std::collections::{HashMap, HashSet};

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};

use doc_curation::sanskrit::accent::provenance as prov;

fn to_pyerr(msg: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(msg.to_string())
}

#[pyfunction]
fn normalize_panini_abbreviations(text: &str) -> String {
    prov::normalize_panini_abbreviations(text)
}

#[pyfunction]
fn word_to_key_and_marks(word: &str) -> Option<(String, Vec<String>)> {
    prov::word_to_key_and_marks(word)
}

#[pyfunction]
fn is_declinable_nominal(word: &str, prov_text: &str) -> bool {
    prov::is_declinable_nominal(word, prov_text)
}

#[pyfunction]
fn format_corpus_count(corpus: &str, m: i64, n: Option<i64>) -> Option<String> {
    prov::format_corpus_count(corpus, m, n)
}

#[pyclass(name = "VedicCorpusCounter")]
#[derive(Clone)]
pub struct PyVedicCorpusCounter {
    inner: prov::VedicCorpusCounter,
}

#[pymethods]
impl PyVedicCorpusCounter {
    #[new]
    fn new() -> Self {
        Self { inner: prov::VedicCorpusCounter::new() }
    }

    #[getter]
    fn exact_counts<'py>(&self, py: Python<'py>) -> PyResult<PyObject> {
        let out = PyDict::new_bound(py);
        for (corpus, table) in self.inner.exact_counts.iter() {
            let d = PyDict::new_bound(py);
            for ((k, marks), freq) in table.iter() {
                let key = PyTuple::new_bound(py, [k.to_object(py), PyTuple::new_bound(py, marks.iter().map(|m| m.to_object(py))).into_any().into()]);
                d.set_item(key, *freq)?;
            }
            out.set_item(corpus, d)?;
        }
        Ok(out.into_any().unbind())
    }

    fn _add(&mut self, corpus: &str, key: &str, marks: Vec<String>, freq: i64) {
        self.inner.add(corpus, key, &marks, freq, "sum");
    }

    fn add(&mut self, corpus: &str, key: &str, marks: Vec<String>, freq: i64, mode: &str) {
        self.inner.add(corpus, key, &marks, freq, mode);
    }

    fn _finalize_secondary_tables(&mut self) {
        self.inner.finalize_secondary_tables();
    }
    fn finalize_secondary_tables(&mut self) {
        self.inner.finalize_secondary_tables();
    }

    fn count(&self, word: &str, corpus: &str) -> i64 {
        self.inner.count(word, corpus)
    }

    #[pyo3(signature = (word, corpus, allow_stem=true))]
    fn count_with_stem(&self, word: &str, corpus: &str, allow_stem: bool) -> (i64, i64) {
        self.inner.count_with_stem(word, corpus, allow_stem)
    }

    fn paradigm_forms<'py>(&self, py: Python<'py>, word: &str) -> PyResult<PyObject> {
        let forms = self.inner.paradigm_forms(word);
        let items: Vec<PyObject> = forms.into_iter().map(|(k, marks)| {
            PyTuple::new_bound(py, [k.to_object(py), PyTuple::new_bound(py, marks.iter().map(|m| m.to_object(py))).into_any().into()]).into_any().unbind()
        }).collect();
        // return a frozenset
        let builtins = py.import_bound("builtins")?;
        let fs = builtins.call_method1("frozenset", (PyList::new_bound(py, items),))?;
        Ok(fs.unbind())
    }

    fn _ingest_babylon(&mut self, path: &str, corpus: &str) {
        self.inner.ingest_babylon(path, corpus);
    }

    #[staticmethod]
    #[pyo3(signature = (cache_path=None, dict_root=None, corpus_dirs=None, force_rebuild=false))]
    fn load_or_build(cache_path: Option<&str>, dict_root: Option<&str>, corpus_dirs: Option<HashMap<String,String>>, force_rebuild: bool) -> Self {
        Self { inner: prov::VedicCorpusCounter::load_or_build(cache_path, dict_root, corpus_dirs, force_rebuild) }
    }

    #[staticmethod]
    #[pyo3(signature = (dict_root=None, corpus_dirs=None))]
    fn build(dict_root: Option<&str>, corpus_dirs: Option<HashMap<String,String>>) -> Self {
        Self { inner: prov::VedicCorpusCounter::build(dict_root, corpus_dirs) }
    }
}

#[pyfunction]
#[pyo3(signature = (line, counter, *, prune_unverified_standalone_tags=false, prune_require_solid=true, fallback_provenance=None, enrich_major_corpora=true, major_corpora=None, skip_tags=None))]
fn annotate_padapatha_line_counts(
    line: &str,
    counter: &PyVedicCorpusCounter,
    prune_unverified_standalone_tags: bool,
    prune_require_solid: bool,
    fallback_provenance: Option<&str>,
    enrich_major_corpora: bool,
    major_corpora: Option<Vec<String>>,
    skip_tags: Option<Vec<String>>,
) -> (String, Vec<(String,String)>) {
    let major = major_corpora.unwrap_or_else(|| prov::MAJOR_AUTO_CORPORA.iter().map(|s| s.to_string()).collect());
    let skip: HashSet<String> = skip_tags.unwrap_or_default().into_iter().collect();
    prov::annotate_padapatha_line_counts(line, &counter.inner, prune_unverified_standalone_tags, prune_require_solid, fallback_provenance, enrich_major_corpora, &major, &skip)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, counter, *, skip_js_includes=true, prune_unverified_standalone_tags=false, prune_require_solid=true, fallback_provenance=None, enrich_major_corpora=true, major_corpora=None, skip_tags=None))]
fn annotate_padapatha_markdown_counts(
    markdown_text: &str,
    counter: &PyVedicCorpusCounter,
    skip_js_includes: bool,
    prune_unverified_standalone_tags: bool,
    prune_require_solid: bool,
    fallback_provenance: Option<&str>,
    enrich_major_corpora: bool,
    major_corpora: Option<Vec<String>>,
    skip_tags: Option<Vec<String>>,
) -> (String, Vec<(String,String,String)>) {
    let major = major_corpora.unwrap_or_else(|| prov::MAJOR_AUTO_CORPORA.iter().map(|s| s.to_string()).collect());
    let skip: HashSet<String> = skip_tags.unwrap_or_default().into_iter().collect();
    prov::annotate_padapatha_markdown_counts(markdown_text, &counter.inner, skip_js_includes, prune_unverified_standalone_tags, prune_require_solid, fallback_provenance, enrich_major_corpora, &major, &skip)
}

#[pyfunction]
#[pyo3(signature = (line, counter, corpora=None, populate_bare_padas=false))]
fn backfill_corpora_in_padapatha_line(line: &str, counter: &PyVedicCorpusCounter, corpora: Option<Vec<String>>, populate_bare_padas: bool) -> String {
    let corpora = corpora.unwrap_or_else(|| vec!["SB-K".to_string(), "VS-K".to_string()]);
    prov::backfill_corpora_in_padapatha_line(line, &counter.inner, &corpora, populate_bare_padas)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, counter, corpora=None, skip_js_includes=true, populate_bare_padas=false))]
fn backfill_corpora_in_padapatha_markdown(markdown_text: &str, counter: &PyVedicCorpusCounter, corpora: Option<Vec<String>>, skip_js_includes: bool, populate_bare_padas: bool) -> String {
    let corpora = corpora.unwrap_or_else(|| vec!["SB-K".to_string(), "VS-K".to_string()]);
    prov::backfill_corpora_in_padapatha_markdown(markdown_text, &counter.inner, &corpora, skip_js_includes, populate_bare_padas)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(normalize_panini_abbreviations, m)?)?;
    m.add_function(wrap_pyfunction!(word_to_key_and_marks, m)?)?;
    m.add_function(wrap_pyfunction!(is_declinable_nominal, m)?)?;
    m.add_function(wrap_pyfunction!(format_corpus_count, m)?)?;
    m.add_function(wrap_pyfunction!(annotate_padapatha_line_counts, m)?)?;
    m.add_function(wrap_pyfunction!(annotate_padapatha_markdown_counts, m)?)?;
    m.add_function(wrap_pyfunction!(backfill_corpora_in_padapatha_line, m)?)?;
    m.add_function(wrap_pyfunction!(backfill_corpora_in_padapatha_markdown, m)?)?;
    m.add_class::<PyVedicCorpusCounter>()?;
    m.add("CORPUS_TAGS", prov::CORPUS_TAGS.to_vec())?;
    m.add("MAJOR_AUTO_CORPORA", prov::MAJOR_AUTO_CORPORA.to_vec())?;
    m.add("FORBIDDEN_CORPUS_TAGS", prov::FORBIDDEN_CORPUS_TAGS.to_vec())?;
    m.add("DEFAULT_DICT_ROOT", prov::DEFAULT_DICT_ROOT)?;
    Ok(())
}
