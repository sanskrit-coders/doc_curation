use std::path::PathBuf;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use doc_curation::sanskrit::grammar_lookup as gl;

fn to_pyerr(e: impl std::fmt::Display) -> PyErr {
  PyValueError::new_err(e.to_string())
}

#[pyfunction]
fn grammar_lookup_default_ashtadhyayi_dir() -> String {
  gl::default_ashtadhyayi_dir().to_string_lossy().to_string()
}

#[pyfunction]
fn grammar_lookup_default_dicts_dir() -> String {
  gl::default_dicts_dir().to_string_lossy().to_string()
}

#[pyfunction]
fn grammar_lookup_to_sutra_id(dotted_or_id: &str) -> PyResult<String> {
  gl::to_sutra_id(dotted_or_id).map_err(to_pyerr)
}

#[pyfunction]
fn grammar_lookup_to_dotted_sutra(py: Python<'_>, sutra_row: Bound<'_, PyDict>) -> PyResult<String> {
  // extract a,p,n
  let a: i64 = sutra_row.get_item("a")?.and_then(|v| v.extract().ok()).unwrap_or(0);
  let p: i64 = sutra_row.get_item("p")?.and_then(|v| v.extract().ok()).unwrap_or(0);
  let n: i64 = sutra_row.get_item("n")?.and_then(|v| v.extract().ok()).unwrap_or(0);
  Ok(format!("{}.{}.{}", a, p, n))
}

#[pyfunction]
#[pyo3(signature = (data_dir=None))]
fn grammar_lookup_load_sutras(py: Python<'_>, data_dir: Option<String>) -> PyResult<PyObject> {
  let dir = data_dir.map(PathBuf::from);
  let map = gl::load_sutras(dir.as_deref()).map_err(to_pyerr)?;
  let out = PyDict::new_bound(py);
  for (k, v) in map {
    let json_s = serde_json::to_string(&v).map_err(to_pyerr)?;
    let obj = py.import_bound("json")?.call_method1("loads", (json_s,))?;
    out.set_item(k, obj)?;
  }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (comm, data_dir=None))]
fn grammar_lookup_load_commentary(py: Python<'_>, comm: &str, data_dir: Option<String>) -> PyResult<PyObject> {
  let dir = data_dir.map(PathBuf::from);
  let map = gl::load_commentary(comm, dir.as_deref()).map_err(to_pyerr)?;
  let out = PyDict::new_bound(py);
  for (k, v) in map { out.set_item(k, v)?; }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (sutra_ref, *, comms=None, data_dir=None))]
fn grammar_lookup_lookup_sutra(py: Python<'_>, sutra_ref: &str, comms: Option<Vec<String>>, data_dir: Option<String>) -> PyResult<PyObject> {
  let comms_vec: Vec<String> = comms.unwrap_or_else(|| gl::DEFAULT_COMMS.iter().map(|s| s.to_string()).collect());
  let comm_refs: Vec<&str> = comms_vec.iter().map(|s| s.as_str()).collect();
  let dir = data_dir.map(PathBuf::from);
  let res = gl::lookup_sutra(sutra_ref, &comm_refs, dir.as_deref()).map_err(to_pyerr)?;
  match res {
    None => Ok(py.None()),
    Some(info) => {
      let d = PyDict::new_bound(py);
      d.set_item("id", info.id)?;
      d.set_item("dotted", info.dotted)?;
      d.set_item("sutra", info.sutra)?;
      d.set_item("anuvrtti", info.anuvrtti)?;
      let c = PyDict::new_bound(py);
      for (k, v) in info.commentaries { c.set_item(k, v)?; }
      d.set_item("commentaries", c)?;
      Ok(d.into())
    }
  }
}

#[pyfunction]
#[pyo3(signature = (term, *, data_dir=None, max_results=30))]
fn grammar_lookup_search_sutras(py: Python<'_>, term: &str, data_dir: Option<String>, max_results: usize) -> PyResult<PyObject> {
  let dir = data_dir.map(PathBuf::from);
  let hits = gl::search_sutras(term, dir.as_deref(), max_results).map_err(to_pyerr)?;
  let out = PyList::empty_bound(py);
  for h in hits {
    let d = PyDict::new_bound(py);
    d.set_item("id", h.id)?;
    d.set_item("dotted", h.dotted)?;
    d.set_item("sutra", h.sutra)?;
    d.set_item("anuvrtti", h.anuvrtti)?;
    out.append(d)?;
  }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (text, *, data_dir=None))]
fn grammar_lookup_verify_sutra_citations(py: Python<'_>, text: &str, data_dir: Option<String>) -> PyResult<PyObject> {
  let dir = data_dir.map(PathBuf::from);
  let findings = gl::verify_sutra_citations(text, dir.as_deref()).map_err(to_pyerr)?;
  let out = PyList::empty_bound(py);
  for f in findings {
    let d = PyDict::new_bound(py);
    d.set_item("kind", f.kind)?;
    d.set_item("dotted", f.dotted)?;
    match f.actual { Some(a) => d.set_item("actual", a)?, None => d.set_item("actual", py.None())? };
    d.set_item("context", f.context)?;
    out.append(d)?;
  }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (word, babylon_paths, *, max_per_dict=4, max_chars=260))]
fn grammar_lookup_lookup_babylon(py: Python<'_>, word: &str, babylon_paths: Vec<String>, max_per_dict: usize, max_chars: usize) -> PyResult<PyObject> {
  let paths: Vec<PathBuf> = babylon_paths.into_iter().map(PathBuf::from).collect();
  let res = gl::lookup_babylon(word, &paths, max_per_dict, max_chars);
  let out = PyDict::new_bound(py);
  for (k, v) in res {
    let lst = PyList::empty_bound(py);
    for item in v { lst.append(item)?; }
    out.set_item(k, lst)?;
  }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (word, *, dicts_dir=None, max_per_dict=4))]
fn grammar_lookup_lookup_svara(py: Python<'_>, word: &str, dicts_dir: Option<String>, max_per_dict: usize) -> PyResult<PyObject> {
  let dir = dicts_dir.map(PathBuf::from);
  let res = gl::lookup_svara(word, dir.as_deref(), max_per_dict);
  let out = PyDict::new_bound(py);
  let mut keys: Vec<_> = res.keys().cloned().collect();
  keys.sort();
  for k in keys {
    let lst = PyList::empty_bound(py);
    for item in &res[&k] { lst.append(item)?; }
    out.set_item(k, lst)?;
  }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (word, *, dicts_dir=None, max_entries=6))]
fn grammar_lookup_lookup_mw(py: Python<'_>, word: &str, dicts_dir: Option<String>, max_entries: usize) -> PyResult<PyObject> {
  let dir = dicts_dir.map(PathBuf::from);
  let res = gl::lookup_mw(word, dir.as_deref(), max_entries);
  let out = PyList::empty_bound(py);
  for item in res { out.append(item)?; }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (argv=None))]
fn grammar_lookup_main(argv: Option<Vec<String>>) -> i32 {
  let args = argv.unwrap_or_default();
  gl::main(&args)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
  m.add_function(wrap_pyfunction!(grammar_lookup_default_ashtadhyayi_dir, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_default_dicts_dir, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_to_sutra_id, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_to_dotted_sutra, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_load_sutras, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_load_commentary, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_lookup_sutra, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_search_sutras, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_verify_sutra_citations, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_lookup_babylon, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_lookup_svara, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_lookup_mw, m)?)?;
  m.add_function(wrap_pyfunction!(grammar_lookup_main, m)?)?;
  m.add_function(wrap_pyfunction!(book_data_get_subunit_data, m)?)?;
  m.add_function(wrap_pyfunction!(book_data_get_subunit_list, m)?)?;
  m.add_function(wrap_pyfunction!(book_data_get_subunit_path_list, m)?)?;
  m.add_function(wrap_pyfunction!(book_data_dump_structure, m)?)?;
  m.add_function(wrap_pyfunction!(translation_score_paragraph, m)?)?;
  m.add_function(wrap_pyfunction!(translation_classify_paragraph, m)?)?;
  // llm::chunker
  m.add_function(wrap_pyfunction!(llm_provider_tag, m)?)?;
  m.add_function(wrap_pyfunction!(llm_split_resume_body, m)?)?;
  m.add_function(wrap_pyfunction!(llm_split_oversized_para, m)?)?;
  m.add_function(wrap_pyfunction!(llm_split_text_into_chunks, m)?)?;
  m.add_function(wrap_pyfunction!(llm_parse_batches_ledger, m)?)?;
  m.add_function(wrap_pyfunction!(llm_split_detail_batch, m)?)?;
  // llm::translation_matcher
  m.add_function(wrap_pyfunction!(tm_canon_text, m)?)?;
  m.add_function(wrap_pyfunction!(tm_strip_pos_tags, m)?)?;
  m.add_function(wrap_pyfunction!(tm_def_spans, m)?)?;
  m.add_function(wrap_pyfunction!(tm_footnote_defs_from_text, m)?)?;
  m.add_function(wrap_pyfunction!(tm_content_spans, m)?)?;
  m.add_function(wrap_pyfunction!(tm_content_words, m)?)?;
  m.add_function(wrap_pyfunction!(tm_parse_mapping, m)?)?;
  m.add_function(wrap_pyfunction!(tm_validate_batch, m)?)?;
  m.add_function(wrap_pyfunction!(tm_plan_window, m)?)?;
  m.add_function(wrap_pyfunction!(tm_match_end_anchor, m)?)?;
  m.add_function(wrap_pyfunction!(tm_parse_continue_marker, m)?)?;
  m.add_function(wrap_pyfunction!(tm_split_header_rest, m)?)?;
  m.add_function(wrap_pyfunction!(tm_has_bare_devanagari, m)?)?;
  m.add_function(wrap_pyfunction!(tm_count_translation_blocks, m)?)?;
  m.add_function(wrap_pyfunction!(tm_mula_entries_with_spans, m)?)?;
  m.add_function(wrap_pyfunction!(tm_todo_tokens, m)?)?;
  m.add_function(wrap_pyfunction!(tm_pos_tag, m)?)?;
  m.add_function(wrap_pyfunction!(tm_continue_marker, m)?)?;
  m.add_function(wrap_pyfunction!(tm_peek_batch, m)?)?;
  m.add_function(wrap_pyfunction!(tm_bare_paras, m)?)?;
  m.add_function(wrap_pyfunction!(tm_has_unmapped_mula, m)?)?;
  m.add_function(wrap_pyfunction!(tm_split_leading_mapped, m)?)?;
  m.add_function(wrap_pyfunction!(tm_appendix_text, m)?)?;
  Ok(())
}

use doc_curation::book_data;


#[pyfunction]
#[pyo3(signature = (file_path, unit_path_list))]
fn book_data_get_subunit_data(py: Python<'_>, file_path: &str, unit_path_list: Vec<String>) -> PyResult<PyObject> {
  let res = book_data::get_subunit_data(std::path::Path::new(file_path), &unit_path_list).map_err(to_pyerr)?;
  match res {
    None => Ok(py.None()),
    Some(v) => {
      let json_s = serde_json::to_string(&v).map_err(to_pyerr)?;
      let obj = py.import_bound("json")?.call_method1("loads", (json_s,))?;
      Ok(obj.into())
    }
  }
}

#[pyfunction]
#[pyo3(signature = (file_path, unit_path_list, length_fields=None))]
fn book_data_get_subunit_list(file_path: &str, unit_path_list: Vec<String>, length_fields: Option<Vec<String>>) -> PyResult<Vec<i64>> {
  let fields = length_fields.unwrap_or_else(|| vec!["length".to_string()]);
  book_data::get_subunit_list(std::path::Path::new(file_path), &unit_path_list, &fields).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (file_path, unit_path_list))]
fn book_data_get_subunit_path_list(file_path: &str, unit_path_list: Vec<String>) -> PyResult<Vec<Vec<i64>>> {
  book_data::get_subunit_path_list(std::path::Path::new(file_path), &unit_path_list).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (dir_path, output_file))]
fn book_data_dump_structure(dir_path: &str, output_file: &str) -> PyResult<()> {
  book_data::dump_structure(std::path::Path::new(dir_path), std::path::Path::new(output_file)).map_err(to_pyerr)
}

#[pyfunction]
fn translation_score_paragraph(text: &str) -> (usize, usize) {
  doc_curation::translation::classifier::score_paragraph(text)
}

#[pyfunction]
fn translation_classify_paragraph(text: &str) -> &'static str {
  doc_curation::translation::classifier::classify_paragraph(text)
}

// ---- llm::chunker ----

use std::collections::{BTreeMap, HashMap};
use doc_curation::llm::{chunker as llm_chunker, translation_matcher as tm};

#[pyfunction]
fn llm_provider_tag(provider_name: &str, model: &str) -> String {
  llm_chunker::provider_tag(provider_name, model)
}

#[pyfunction]
fn llm_split_resume_body(body: &str) -> Option<(String, String, usize, Option<usize>)> {
  llm_chunker::split_resume_body(body)
}

#[pyfunction]
fn llm_split_oversized_para(para: &str, max_chunk_chars: usize) -> Vec<String> {
  llm_chunker::split_oversized_para(para, max_chunk_chars)
}

#[pyfunction]
#[pyo3(signature = (text, max_chunk_chars=12000))]
fn llm_split_text_into_chunks(text: &str, max_chunk_chars: usize) -> Vec<String> {
  llm_chunker::split_text_into_chunks(text, max_chunk_chars)
}

#[pyfunction]
fn llm_parse_batches_ledger(entries: Vec<String>) -> Option<Vec<(usize, usize)>> {
  llm_chunker::parse_batches_ledger(&entries)
}

#[pyfunction]
fn llm_split_detail_batch(processed_batch: &str, expected: Vec<usize>) -> PyResult<HashMap<usize, String>> {
  let pairs = llm_chunker::split_detail_batch(processed_batch, &expected)
    .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e))?;
  Ok(pairs.into_iter().collect())
}

// ---- llm::translation_matcher ----

#[pyfunction]
fn tm_canon_text(s: &str) -> String { tm::canon_text(s) }
#[pyfunction]
fn tm_strip_pos_tags(body: &str) -> String { tm::strip_pos_tags(body) }
#[pyfunction]
fn tm_def_spans(body: &str) -> Vec<(usize, usize)> { tm::def_spans_chars(body) }
#[pyfunction]
fn tm_footnote_defs_from_text(body: &str) -> HashMap<String, String> { tm::footnote_defs_from_text(body) }
#[pyfunction]
fn tm_content_spans(body: &str) -> Vec<(usize, usize)> { tm::content_spans_chars(body) }
#[pyfunction]
fn tm_content_words(body: &str) -> Vec<String> { tm::content_words(body) }
#[pyfunction]
fn tm_parse_mapping(reply: &str) -> PyResult<(BTreeMap<i64, i64>, Vec<i64>, i64)> {
  tm::parse_mapping(reply).map_err(to_pyerr)
}
#[pyfunction]
fn tm_validate_batch(starts: BTreeMap<i64, i64>, skip: Vec<i64>, next_en: i64, c_start: i64, c_end: i64, wlen: i64, remaining: i64) -> PyResult<(BTreeMap<i64, i64>, Vec<i64>, i64)> {
  tm::validate_batch(&starts, &skip, next_en, c_start, c_end, wlen, remaining).map_err(to_pyerr)
}
#[pyfunction]
fn tm_plan_window(batch_chars: usize, rem_core_chars: usize, en_lens: Vec<usize>, e: usize, m: usize, window_en_chars: usize) -> usize {
  tm::plan_window(batch_chars, rem_core_chars, &en_lens, e, m, window_en_chars)
}
#[pyfunction]
fn tm_match_end_anchor(words: Vec<String>, end_after: &str) -> PyResult<usize> {
  tm::match_end_anchor(&words, end_after).map_err(to_pyerr)
}
#[pyfunction]
fn tm_parse_continue_marker(text: &str) -> Option<(usize, usize, usize, usize, Option<usize>, Vec<String>)> {
  tm::parse_continue_marker(text)
}
#[pyfunction]
fn tm_split_header_rest(text: &str) -> (String, String) { tm::split_header_rest(text) }
#[pyfunction]
fn tm_has_bare_devanagari(rest: &str) -> bool { tm::has_bare_devanagari(rest) }
#[pyfunction]
fn tm_count_translation_blocks(text: &str, translation_title: &str, notes_title: &str) -> (usize, usize) {
  tm::count_translation_blocks(text, translation_title, notes_title)
}
#[pyfunction]
fn tm_mula_entries_with_spans(text: &str, valid_titles: Vec<String>) -> Vec<(usize, usize, String, String, bool)> {
  tm::mula_entries_with_spans(text, &valid_titles)
}
#[pyfunction]
fn tm_todo_tokens(cur_todo: &str) -> Vec<(String, String)> { tm::todo_tokens(cur_todo) }
#[pyfunction]
fn tm_pos_tag(n: usize) -> String { tm::pos_tag(n) }
#[pyfunction]
#[pyo3(signature = (done_core, total_core, next_en, total_en, total_paras, files))]
fn tm_continue_marker(done_core: usize, total_core: usize, next_en: usize, total_en: usize, total_paras: Option<usize>, files: Vec<String>) -> String {
  tm::continue_marker(done_core, total_core, next_en, total_en, total_paras, &files)
}
#[pyfunction]
fn tm_peek_batch(texts: Vec<String>, lens: Vec<usize>, start: usize, total: usize, budget: usize) -> Option<(usize, Vec<String>)> {
  tm::peek_batch(&texts, &lens, start, total, budget)
}
#[pyfunction]
fn tm_bare_paras(rest: &str) -> (Vec<String>, Vec<(usize, String)>) { tm::bare_paras(rest) }
#[pyfunction]
fn tm_has_unmapped_mula(text: &str, valid_titles: Vec<String>) -> bool { tm::has_unmapped_mula(text, &valid_titles) }
#[pyfunction]
fn tm_split_leading_mapped(text: &str, valid_titles: Vec<String>) -> (String, String) { tm::split_leading_mapped(text, &valid_titles) }
#[pyfunction]
#[pyo3(signature = (total_core, total_paras, used_files, done_text, tagged, scope=None, unmatched=0, translation_title="Translation", notes_title="Translation - Notes"))]
#[allow(clippy::too_many_arguments)]
fn tm_appendix_text(
  total_core: usize,
  total_paras: Option<usize>,
  used_files: Vec<String>,
  done_text: &str,
  tagged: Vec<String>,
  scope: Option<&str>,
  unmatched: usize,
  translation_title: &str,
  notes_title: &str,
) -> String {
  tm::appendix_text(total_core, total_paras, &used_files, done_text, &tagged, scope, unmatched, translation_title, notes_title)
}
