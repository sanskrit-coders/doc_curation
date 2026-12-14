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
  m.add_function(wrap_pyfunction!(audit_norm_sanskrit_skeleton, m)?)?;
  m.add_function(wrap_pyfunction!(audit_tokenize_dup_query, m)?)?;
  m.add_function(wrap_pyfunction!(audit_hugo_collisions, m)?)?;
  m.add_function(wrap_pyfunction!(audit_markdown_tree, m)?)?;
  m.add_function(wrap_pyfunction!(audit_duplicate_pramana_urls, m)?)?;
  m.add_function(wrap_pyfunction!(audit_find_vishvasa_duplicates_batch, m)?)?;
  m.add_function(wrap_pyfunction!(audit_find_vishvasa_duplicates, m)?)?;
  m.add_function(wrap_pyfunction!(audit_find_vishvasa_content_duplicates_batch, m)?)?;
  m.add_function(wrap_pyfunction!(audit_catalog_sync, m)?)?;
  m.add_function(wrap_pyfunction!(audit_catalog_site_paths, m)?)?;
  m.add_function(wrap_pyfunction!(md_to_site_path, m)?)?;
  Ok(())
}

use doc_curation::book_data;

use doc_curation::hugo_site::audit as hs_audit;

#[pyfunction]
#[pyo3(signature = (md_path, site_base="https://vishvasa.github.io/"))]
fn md_to_site_path(md_path: &str, site_base: &str) -> String {
  doc_curation::hugo_site::md_to_site_path(md_path, site_base)
}


#[pyfunction]
fn audit_norm_sanskrit_skeleton(text: &str) -> String { hs_audit::norm_sanskrit_skeleton(text) }

#[pyfunction]
#[pyo3(signature = (query_parts, min_token_len=4))]
fn audit_tokenize_dup_query(query_parts: Vec<String>, min_token_len: usize) -> Vec<String> {
  hs_audit::tokenize_dup_query(&query_parts, min_token_len)
}

#[pyfunction]
fn audit_hugo_collisions(roots: Vec<String>) -> Vec<(String, String)> { hs_audit::audit_hugo_collisions(&roots) }

#[pyfunction]
#[pyo3(signature = (roots, check_missing_index=true, check_frontmatter=true, check_details_balance=true))]
fn audit_markdown_tree(py: Python<'_>, roots: Vec<String>, check_missing_index: bool, check_frontmatter: bool, check_details_balance: bool) -> PyResult<PyObject> {
  let r = hs_audit::audit_markdown_tree(&roots, check_missing_index, check_frontmatter, check_details_balance);
  let d = PyDict::new_bound(py);
  // collisions
  let coll = PyList::empty_bound(py);
  for (a,b) in &r.collisions { coll.append((a.clone(), b.clone()))?; }
  d.set_item("collisions", coll)?;
  let mi = PyList::empty_bound(py);
  for x in &r.missing_index { mi.append(x.clone())?; }
  d.set_item("missing_index", mi)?;
  let bf = PyList::empty_bound(py);
  for (p,msg) in &r.bad_frontmatter { bf.append((p.clone(), msg.clone()))?; }
  d.set_item("bad_frontmatter", bf)?;
  let ud = PyList::empty_bound(py);
  for (p,o,c) in &r.unbalanced_details { ud.append((p.clone(), *o, *c))?; }
  d.set_item("unbalanced_details", ud)?;
  let dp = PyDict::new_bound(py);
  for (k,v) in &r.duplicate_pramana {
    let lst = PyList::empty_bound(py);
    for item in v { lst.append(item.clone())?; }
    dp.set_item(k, lst)?;
  }
  d.set_item("duplicate_pramana", dp)?;
  let cn = PyList::empty_bound(py);
  for row in &r.catalog_new {
    let rd = PyDict::new_bound(py);
    for (k,v) in row { rd.set_item(k, v.clone())?; }
    cn.append(rd)?;
  }
  d.set_item("catalog_new", cn)?;
  let cm = PyDict::new_bound(py);
  for (k,(old,newu)) in &r.catalog_moved { cm.set_item(k, (old.clone(), newu.clone()))?; }
  d.set_item("catalog_moved", cm)?;
  let mu = PyList::empty_bound(py);
  for (a,b) in &r.catalog_multi_url { mu.append((a.clone(), b.clone()))?; }
  d.set_item("catalog_multi_url", mu)?;
  let du = PyList::empty_bound(py);
  for (a,b) in &r.catalog_dead_urls { du.append((a.clone(), b.clone()))?; }
  d.set_item("catalog_dead_urls", du)?;
  let cc = PyDict::new_bound(py);
  for (k,v) in &r.catalog_collisions {
    let lst = PyList::empty_bound(py);
    for item in v { lst.append(item.clone())?; }
    cc.set_item(k, lst)?;
  }
  d.set_item("catalog_collisions", cc)?;
  d.set_item("ok", r.ok())?;
  Ok(d.into())
}

#[pyfunction]
#[pyo3(signature = (vishvasa_dir, repos=None))]
fn audit_duplicate_pramana_urls(py: Python<'_>, vishvasa_dir: &str, repos: Option<Vec<String>>) -> PyResult<PyObject> {
  let r = hs_audit::audit_duplicate_pramana_urls(vishvasa_dir, repos.as_deref());
  let d = PyDict::new_bound(py);
  let mut keys: Vec<String> = r.keys().cloned().collect();
  keys.sort();
  for k in keys {
    let lst = PyList::empty_bound(py);
    for item in r.get(&k).unwrap() { lst.append(item.clone())?; }
    d.set_item(k, lst)?;
  }
  Ok(d.into())
}

#[pyfunction]
#[pyo3(signature = (queries, vishvasa_dir="~/gitland/vishvAsa", min_token_len=4, limit=30))]
fn audit_find_vishvasa_duplicates_batch(py: Python<'_>, queries: Vec<Vec<String>>, vishvasa_dir: &str, min_token_len: usize, limit: usize) -> PyResult<PyObject> {
  let res = hs_audit::find_vishvasa_duplicates_batch(&queries, vishvasa_dir, min_token_len, limit);
  let out = PyList::empty_bound(py);
  for group in res {
    let lst = PyList::empty_bound(py);
    for (rel, title, url) in group { lst.append((rel, title, url))?; }
    out.append(lst)?;
  }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (query_parts, vishvasa_dir="~/gitland/vishvAsa", min_token_len=4, limit=30))]
fn audit_find_vishvasa_duplicates(py: Python<'_>, query_parts: Vec<String>, vishvasa_dir: &str, min_token_len: usize, limit: usize) -> PyResult<PyObject> {
  let res = hs_audit::find_vishvasa_duplicates(&query_parts, vishvasa_dir, min_token_len, limit);
  let out = PyList::empty_bound(py);
  for (rel, title, url) in res { out.append((rel, title, url))?; }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (queries, vishvasa_dir="~/gitland/vishvAsa", repos=None, min_token_len=5, max_query_tokens=48, limit=20))]
fn audit_find_vishvasa_content_duplicates_batch(
  py: Python<'_>,
  queries: Vec<String>,
  vishvasa_dir: &str,
  repos: Option<Vec<String>>,
  min_token_len: usize,
  max_query_tokens: usize,
  limit: usize,
) -> PyResult<PyObject> {
  let res = hs_audit::find_vishvasa_content_duplicates_batch(
    &queries,
    vishvasa_dir,
    repos.as_deref(),
    min_token_len,
    max_query_tokens,
    limit,
  );
  let out = PyList::empty_bound(py);
  for group in res {
    let lst = PyList::empty_bound(py);
    for (rel, title, url, score, total) in group {
      lst.append((rel, title, url, score, total))?;
    }
    out.append(lst)?;
  }
  Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (vishvasa_dir, tsv_path=None))]
fn audit_catalog_sync(py: Python<'_>, vishvasa_dir: &str, tsv_path: Option<String>) -> PyResult<PyObject> {
  let (new_rows, moved) = hs_audit::audit_catalog_sync(vishvasa_dir, tsv_path.as_deref());
  let nr = PyList::empty_bound(py);
  for row in new_rows {
    let d = PyDict::new_bound(py);
    for (k,v) in row { d.set_item(k,v)?; }
    nr.append(d)?;
  }
  let mv = PyDict::new_bound(py);
  for (k,(old,newu)) in moved { mv.set_item(k, (old,newu))?; }
  Ok(pyo3::types::PyTuple::new_bound(py, [nr.into_any(), mv.into_any()]).into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (vishvasa_dir, tsv_path=None, source_prefix=None, collision_threshold=4))]
fn audit_catalog_site_paths(py: Python<'_>, vishvasa_dir: &str, tsv_path: Option<String>, source_prefix: Option<String>, collision_threshold: usize) -> PyResult<PyObject> {
  let (multi, dead, collisions) = hs_audit::audit_catalog_site_paths(vishvasa_dir, tsv_path.as_deref(), source_prefix.as_deref(), collision_threshold);
  let mu = PyList::empty_bound(py);
  for (a,b) in multi { mu.append((a,b))?; }
  let du = PyList::empty_bound(py);
  for (a,b) in dead { du.append((a,b))?; }
  let cc = PyDict::new_bound(py);
  let mut keys: Vec<String> = collisions.keys().cloned().collect();
  keys.sort();
  for k in keys {
    let lst = PyList::empty_bound(py);
    for item in collisions.get(&k).unwrap() { lst.append(item.clone())?; }
    cc.set_item(k, lst)?;
  }
  Ok(pyo3::types::PyTuple::new_bound(py, [mu.into_any(), du.into_any(), cc.into_any()]).into_any().unbind())
}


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
