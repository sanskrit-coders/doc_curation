use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};

use doc_curation::scraping::misc_sites;

fn to_pyerr(msg: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(msg.to_string())
}

fn py_to_json(v: &Bound<'_, PyAny>) -> PyResult<serde_json::Value> {
    if v.is_none() { return Ok(serde_json::Value::Null); }
    if let Ok(b) = v.extract::<bool>() { return Ok(serde_json::Value::Bool(b)); }
    if let Ok(i) = v.extract::<i64>() { return Ok(serde_json::Value::Number(i.into())); }
    if let Ok(f) = v.extract::<f64>() {
        if let Some(n) = serde_json::Number::from_f64(f) { return Ok(serde_json::Value::Number(n)); }
    }
    if let Ok(s) = v.extract::<String>() { return Ok(serde_json::Value::String(s)); }
    if let Ok(d) = v.downcast::<PyDict>() {
        let mut map = serde_json::Map::new();
        for (k, val) in d.iter() {
            let key: String = k.extract()?;
            map.insert(key, py_to_json(&val)?);
        }
        return Ok(serde_json::Value::Object(map));
    }
    if let Ok(l) = v.downcast::<PyList>() {
        let mut arr = Vec::new();
        for item in l.iter() { arr.push(py_to_json(&item)?); }
        return Ok(serde_json::Value::Array(arr));
    }
    Ok(serde_json::Value::String(v.str()?.to_string()))
}

fn json_to_py(py: Python<'_>, v: &serde_json::Value) -> PyResult<PyObject> {
    match v {
        serde_json::Value::Null => Ok(py.None()),
        serde_json::Value::Bool(b) => Ok(b.to_object(py)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() { Ok(i.to_object(py)) }
            else if let Some(f) = n.as_f64() { Ok(f.to_object(py)) }
            else { Ok(py.None()) }
        }
        serde_json::Value::String(s) => Ok(s.to_object(py)),
        serde_json::Value::Array(arr) => {
            let out = PyList::empty(py);
            for item in arr { out.append(json_to_py(py, item)?)?; }
            Ok(out.into())
        }
        serde_json::Value::Object(map) => {
            let out = PyDict::new(py);
            for (k, val) in map { out.set_item(k, json_to_py(py, val)?)?; }
            Ok(out.into())
        }
    }
}

// ---- archive ----

#[pyfunction]
fn archive_identifier_from_url(url_or_id: &str) -> String {
    misc_sites::archive::identifier_from_url(url_or_id)
}

#[pyfunction]
fn archive_leaf_count(py: Python<'_>, metadata: &Bound<'_, PyAny>) -> PyResult<Option<i64>> {
    let v = py_to_json(metadata)?;
    Ok(misc_sites::archive::leaf_count(&v))
}

#[pyfunction]
fn archive_normalize_expires(py: Python<'_>, expires: &Bound<'_, PyAny>) -> PyResult<Option<i64>> {
    let v = py_to_json(expires)?;
    Ok(misc_sites::archive::normalize_expires(&v))
}

#[pyfunction]
fn archive_leaf_path(image_dir: &str, leaf: i64) -> String {
    misc_sites::archive::leaf_path(image_dir, leaf)
}

#[pyfunction]
fn archive_is_jpeg_file(path: &str) -> bool {
    misc_sites::archive::is_jpeg_file(path)
}

#[pyfunction]
fn archive_cookies_from_netscape_file(py: Python<'_>, path: &str) -> PyResult<PyObject> {
    let cookies = misc_sites::archive::cookies_from_netscape_file(path).map_err(to_pyerr)?;
    let out = PyList::empty(py);
    for c in cookies { out.append(json_to_py(py, &c)?)?; }
    Ok(out.into())
}

// ---- svarupa ----

#[pyfunction]
fn svarupa_to_madhyandina_svara(text: &str) -> String {
    misc_sites::svarupa::to_madhyandina_svara(text)
}

#[pyfunction]
#[pyo3(signature = (html_text=None))]
fn svarupa_clean_overview_html(html_text: Option<&str>) -> String {
    misc_sites::svarupa::clean_overview_html(html_text)
}

#[pyfunction]
fn svarupa_extract_mantra_view_summary(py: Python<'_>, view_json: &Bound<'_, PyAny>) -> PyResult<PyObject> {
    let v = py_to_json(view_json)?;
    match misc_sites::svarupa::extract_mantra_view_summary(&v) {
        Some(out) => json_to_py(py, &out),
        None => Ok(py.None()),
    }
}

#[pyfunction]
#[pyo3(signature = (view_summary, *, language="English", preferred_mahatma=None))]
fn svarupa_extract_commentary_blocks(py: Python<'_>, view_summary: &Bound<'_, PyAny>, language: &str, preferred_mahatma: Option<&str>) -> PyResult<PyObject> {
    let v = py_to_json(view_summary)?;
    let blocks = misc_sites::svarupa::extract_commentary_blocks(&v, language, preferred_mahatma);
    let out = PyList::empty(py);
    for (name, text) in blocks {
        out.append(PyTuple::new(py, [name.to_object(py), text.to_object(py)])?)?;
    }
    Ok(out.into())
}

// ---- advaita_shaaradaa ----

#[pyfunction]
#[pyo3(signature = (html, line_separator="\n"))]
fn advaita_shaaradaa_html_to_text(html: &str, line_separator: &str) -> String {
    misc_sites::advaita_shaaradaa::html_to_text(html, line_separator)
}

#[pyfunction]
#[pyo3(signature = (text, max_length=100))]
fn advaita_shaaradaa_first_sentence(text: &str, max_length: usize) -> String {
    misc_sites::advaita_shaaradaa::first_sentence(text, max_length)
}

#[pyfunction]
#[pyo3(signature = (html, line_sep="  \n"))]
fn advaita_shaaradaa_clean_split_html(html: &str, line_sep: &str) -> String {
    misc_sites::advaita_shaaradaa::clean_split_html(html, line_sep)
}

#[pyfunction]
fn advaita_shaaradaa_format_vyakhya_items(py: Python<'_>, items: &Bound<'_, PyAny>) -> PyResult<String> {
    let v = py_to_json(items)?;
    Ok(misc_sites::advaita_shaaradaa::format_vyakhya_items(&v))
}

#[pyfunction]
fn advaita_shaaradaa_render_multitika_cluster(py: Python<'_>, mula_text: &str, tika_blocks: &Bound<'_, PyAny>) -> PyResult<String> {
    let mut blocks: Vec<(String, String)> = Vec::new();
    for item in tika_blocks.iter()? {
        let item = item?;
        let tup = item.downcast::<PyTuple>()?;
        let title: String = tup.get_item(0)?.extract()?;
        let body: String = tup.get_item(1)?.extract()?;
        blocks.push((title, body));
    }
    Ok(misc_sites::advaita_shaaradaa::render_multitika_cluster(mula_text, &blocks))
}

// ---- koil ----

#[pyfunction]
fn koil_unwrap_koyil_links_and_fake_newlines(text: &str) -> String {
    misc_sites::koil::unwrap_koyil_links_and_fake_newlines(text)
}

#[pyfunction]
#[pyo3(signature = (md, convert_headings_to_bold=true))]
fn koil_clean_koyil_markdown(md: &str, convert_headings_to_bold: bool) -> String {
    misc_sites::koil::clean_koyil_markdown(md, convert_headings_to_bold)
}

#[pyfunction]
fn koil_strip_nav_bullets_from_centum_or_decad(md: &str) -> String {
    misc_sites::koil::strip_nav_bullets_from_centum_or_decad(md)
}

// ---- titus ----

#[pyfunction]
fn titus_to_devanagari(raw: &str) -> String {
    misc_sites::titus::titus_to_devanagari(raw)
}

#[pyfunction]
fn titus_parse_av_hymn_html(html: &str) -> Option<(u32, u32, Vec<Vec<String>>)> {
    misc_sites::titus::parse_titus_av_hymn_html(html)
}

#[pyfunction]
fn titus_split_by_double_danda(verses_h5: Vec<Vec<String>>) -> Vec<Vec<String>> {
    misc_sites::titus::split_titus_by_double_danda(&verses_h5)
}

#[pyfunction]
fn titus_align_prose_hymn(
    book: u32,
    hymn: u32,
    local_mulas: Vec<String>,
    titus_lines_dev: Vec<String>,
) -> Vec<String> {
    misc_sites::titus::align_titus_prose_hymn(book, hymn, &local_mulas, &titus_lines_dev)
}

#[pyfunction]
#[pyo3(signature = (content, new_body, summary=None))]
fn titus_replace_shaunaka_mulam_block(
    content: &str,
    new_body: &str,
    summary: Option<&str>,
) -> Option<String> {
    let sum = summary.unwrap_or(misc_sites::titus::DEFAULT_SHAUNAKA_SUMMARY);
    misc_sites::titus::replace_shaunaka_mulam_block(content, new_body, sum)
}

#[pyfunction]
#[pyo3(signature = (titus_dir, sp_base, vedah_static, vedah_rk_static, summary=None, dry_run=false))]
fn titus_import_shaunaka_mulam_from_html_dir(
    titus_dir: &str,
    sp_base: &str,
    vedah_static: &str,
    vedah_rk_static: &str,
    summary: Option<&str>,
    dry_run: bool,
) -> PyResult<Vec<String>> {
    let sum = summary.unwrap_or(misc_sites::titus::DEFAULT_SHAUNAKA_SUMMARY);
    misc_sites::titus::import_shaunaka_mulam_from_html_dir(
        titus_dir,
        sp_base,
        vedah_static,
        vedah_rk_static,
        sum,
        dry_run,
    )
    .map_err(to_pyerr)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(archive_identifier_from_url, m)?)?;
    m.add_function(wrap_pyfunction!(archive_leaf_count, m)?)?;
    m.add_function(wrap_pyfunction!(archive_normalize_expires, m)?)?;
    m.add_function(wrap_pyfunction!(archive_leaf_path, m)?)?;
    m.add_function(wrap_pyfunction!(archive_is_jpeg_file, m)?)?;
    m.add_function(wrap_pyfunction!(archive_cookies_from_netscape_file, m)?)?;

    m.add_function(wrap_pyfunction!(svarupa_to_madhyandina_svara, m)?)?;
    m.add_function(wrap_pyfunction!(svarupa_clean_overview_html, m)?)?;
    m.add_function(wrap_pyfunction!(svarupa_extract_mantra_view_summary, m)?)?;
    m.add_function(wrap_pyfunction!(svarupa_extract_commentary_blocks, m)?)?;

    m.add_function(wrap_pyfunction!(advaita_shaaradaa_html_to_text, m)?)?;
    m.add_function(wrap_pyfunction!(advaita_shaaradaa_first_sentence, m)?)?;
    m.add_function(wrap_pyfunction!(advaita_shaaradaa_clean_split_html, m)?)?;
    m.add_function(wrap_pyfunction!(advaita_shaaradaa_format_vyakhya_items, m)?)?;
    m.add_function(wrap_pyfunction!(advaita_shaaradaa_render_multitika_cluster, m)?)?;

    m.add_function(wrap_pyfunction!(koil_unwrap_koyil_links_and_fake_newlines, m)?)?;
    m.add_function(wrap_pyfunction!(koil_clean_koyil_markdown, m)?)?;
    m.add_function(wrap_pyfunction!(koil_strip_nav_bullets_from_centum_or_decad, m)?)?;

    m.add_function(wrap_pyfunction!(titus_to_devanagari, m)?)?;
    m.add_function(wrap_pyfunction!(titus_parse_av_hymn_html, m)?)?;
    m.add_function(wrap_pyfunction!(titus_split_by_double_danda, m)?)?;
    m.add_function(wrap_pyfunction!(titus_align_prose_hymn, m)?)?;
    m.add_function(wrap_pyfunction!(titus_replace_shaunaka_mulam_block, m)?)?;
    m.add_function(wrap_pyfunction!(titus_import_shaunaka_mulam_from_html_dir, m)?)?;
    Ok(())
}
