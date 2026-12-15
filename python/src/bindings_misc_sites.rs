use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyFrozenSet, PyList, PySet, PyTuple};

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
    if let Ok(t) = v.downcast::<PyTuple>() {
        let mut arr = Vec::new();
        for item in t.iter() { arr.push(py_to_json(&item)?); }
        return Ok(serde_json::Value::Array(arr));
    }
    if let Ok(s) = v.downcast::<PySet>() {
        let mut arr = Vec::new();
        for item in s.iter() { arr.push(py_to_json(&item)?); }
        return Ok(serde_json::Value::Array(arr));
    }
    if let Ok(s) = v.downcast::<PyFrozenSet>() {
        let mut arr = Vec::new();
        for item in s.iter() { arr.push(py_to_json(&item)?); }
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

// ---- indike ----

#[pyfunction]
fn indike_doc_path_from_url(url_or_path: &str) -> String {
    misc_sites::indike::doc_path_from_url(url_or_path)
}

#[pyfunction]
fn indike_passage_md_url(url_or_path: &str) -> String {
    misc_sites::indike::passage_md_url(url_or_path)
}

#[pyfunction]
#[pyo3(signature = (doc_path_or_url, fmt="json"))]
fn indike_api_content_url(doc_path_or_url: &str, fmt: &str) -> String {
    misc_sites::indike::api_content_url(doc_path_or_url, fmt)
}

#[pyfunction]
fn indike_api_segments_url(doc_path_or_url: &str) -> String {
    misc_sites::indike::api_segments_url(doc_path_or_url)
}

#[pyfunction]
fn indike_normalize_passage_id(pid: &str) -> String {
    misc_sites::indike::normalize_passage_id(pid)
}

#[pyfunction]
fn indike_clean_indike_en_line(line: &str) -> String {
    misc_sites::indike::clean_indike_en_line(line)
}

#[pyfunction]
#[pyo3(signature = (lines, is_english=true))]
fn indike_format_indike_en_block(lines: Vec<String>, is_english: bool) -> String {
    misc_sites::indike::format_indike_en_block(&lines, is_english)
}

#[pyfunction]
#[pyo3(signature = (body_text, summary_title=misc_sites::indike::GEMINI_SUMMARY_TITLE))]
fn indike_format_translation_details_block(body_text: &str, summary_title: &str) -> String {
    misc_sites::indike::format_translation_details_block(body_text, summary_title)
}

#[pyfunction]
fn indike_is_md_truncated(md_text: &str) -> bool {
    misc_sites::indike::is_md_truncated(md_text)
}

#[pyfunction]
fn indike_extract_contents_entries(md_text: &str) -> (Vec<(String, String)>, bool) {
    misc_sites::indike::extract_contents_entries(md_text)
}

#[pyfunction]
fn indike_extract_contents_links(md_text: &str) -> (Vec<String>, bool) {
    misc_sites::indike::extract_contents_links(md_text)
}

#[pyfunction]
fn indike_extract_next_passage_url(md_text: &str) -> Option<String> {
    misc_sites::indike::extract_next_passage_url(md_text)
}

#[pyfunction]
#[pyo3(signature = (md_text, is_english=false, normalize_ids=true))]
fn indike_parse_indike_md_passages(py: Python<'_>, md_text: &str, is_english: bool, normalize_ids: bool) -> PyResult<PyObject> {
    let pairs = misc_sites::indike::parse_indike_md_passages(md_text, is_english, normalize_ids);
    let out = PyDict::new(py);
    for (k, v) in pairs {
        out.set_item(k, v)?;
    }
    Ok(out.into())
}

#[pyfunction]
#[pyo3(signature = (payload, is_english=None, include_empty=false))]
fn indike_parse_doc_json_passages(py: Python<'_>, payload: &Bound<'_, PyAny>, is_english: Option<bool>, include_empty: bool) -> PyResult<PyObject> {
    let v = py_to_json(payload)?;
    let pairs = misc_sites::indike::parse_doc_json_passages(&v, is_english, include_empty);
    let out = PyDict::new(py);
    for (k, lines) in pairs {
        out.set_item(k, lines)?;
    }
    Ok(out.into())
}

#[pyfunction]
fn indike_extract_source_attribution(payload: &Bound<'_, PyAny>) -> PyResult<std::collections::HashMap<String, String>> {
    let v = py_to_json(payload)?;
    Ok(misc_sites::indike::extract_source_attribution(&v))
}

#[pyfunction]
fn indike_strip_superscript_digits(text: &str) -> String {
    misc_sites::indike::strip_superscript_digits(text)
}

#[pyfunction]
fn indike_fix_avagraha_quotes_in_devanagari(text: &str) -> String {
    misc_sites::indike::fix_avagraha_quotes_in_devanagari(text)
}

#[pyfunction]
#[pyo3(signature = (text, strip_prefix_re=None))]
fn indike_transliterate_indike_sa_to_devanagari(text: &str, strip_prefix_re: Option<&str>) -> PyResult<String> {
    misc_sites::indike::transliterate_indike_sa_to_devanagari(text, strip_prefix_re).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (text, footnote_prefix="fn", convert_ascii_dandas=true, transliterate_footnotes=false))]
fn indike_iast_to_devanagari_preserving_markup(
    text: &str,
    footnote_prefix: &str,
    convert_ascii_dandas: bool,
    transliterate_footnotes: bool,
) -> PyResult<String> {
    misc_sites::indike::iast_to_devanagari_preserving_markup(text, footnote_prefix, convert_ascii_dandas, transliterate_footnotes)
        .map_err(to_pyerr)
}

#[pyfunction]
fn indike_norm_sanskrit_skeleton(text: &str) -> String {
    misc_sites::indike::norm_sanskrit_skeleton(text)
}

#[pyfunction]
#[pyo3(signature = (s, k=4))]
fn indike_char_ngrams_sk(s: &str, k: usize) -> std::collections::HashSet<String> {
    misc_sites::indike::char_ngrams_sk(s, k)
}

#[pyfunction]
fn indike_align_mula_blocks_to_indike_sa(
    local_mulas: Vec<String>,
    indike_sa: Vec<String>,
) -> (Vec<(Vec<usize>, Vec<usize>)>, Vec<usize>, Vec<usize>) {
    misc_sites::indike::align_mula_blocks_to_indike_sa(&local_mulas, &indike_sa)
}

#[pyfunction]
fn indike_extract_mula_verse_numbers(local_mulas: Vec<String>) -> Vec<Option<(usize, usize)>> {
    misc_sites::indike::extract_mula_verse_numbers(&local_mulas)
}

#[pyfunction]
fn indike_normalize_indic_english_tokens(text: &str) -> Vec<String> {
    misc_sites::indike::normalize_indic_english_tokens(text)
}

#[pyfunction]
fn indike_english_to_sa4grams(text: &str) -> std::collections::HashSet<String> {
    misc_sites::indike::english_to_sa4grams(text)
}

#[pyfunction]
#[pyo3(signature = (commentary_groups, local_chapters, min_cos=0.055, max_merge=3))]
fn indike_map_commentary_chapters_monotonic(
    commentary_groups: Vec<(String, Vec<(String, String)>)>,
    local_chapters: Vec<(String, String)>,
    min_cos: f64,
    max_merge: usize,
) -> (Vec<(String, Vec<(String, String)>)>, Vec<(String, String, f64)>) {
    misc_sites::indike::map_commentary_chapters_monotonic(&commentary_groups, &local_chapters, min_cos, max_merge)
}

#[pyfunction]
#[pyo3(signature = (local_mulas, commentary_entries, min_score=0.12, strip_prefix_re=None, max_per_mula=4))]
fn indike_align_sanskrit_commentary_to_mula_blocks(
    local_mulas: Vec<String>,
    commentary_entries: Vec<(String, String)>,
    min_score: f64,
    strip_prefix_re: Option<&str>,
    max_per_mula: usize,
) -> PyResult<(Vec<String>, std::collections::HashMap<String, usize>)> {
    misc_sites::indike::align_sanskrit_commentary_to_mula_blocks(
        &local_mulas, &commentary_entries, min_score, strip_prefix_re, max_per_mula,
    ).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (cand_scores, m_len, stay_bonus=0.035, dist_pen=None, unanchored_move_pen=0.005, pos_prior_weight=0.0))]
fn indike_solve_zero_drop_monotonic_dp(
    cand_scores: Vec<std::collections::HashMap<usize, f64>>,
    m_len: usize,
    stay_bonus: f64,
    dist_pen: Option<f64>,
    unanchored_move_pen: f64,
    pos_prior_weight: f64,
) -> Vec<usize> {
    misc_sites::indike::solve_zero_drop_monotonic_dp(
        &cand_scores, m_len, stay_bonus, dist_pen, unanchored_move_pen, pos_prior_weight,
    )
}

#[pyfunction]
#[pyo3(signature = (host_mulas, commentary_entries, host_ids=None, use_exact_ids=true, stay_bonus=0.035, dist_pen=None, strip_prefix_re=None))]
fn indike_align_sanskrit_commentary_zero_drop(
    host_mulas: Vec<String>,
    commentary_entries: Vec<(String, String)>,
    host_ids: Option<Vec<Option<String>>>,
    use_exact_ids: bool,
    stay_bonus: f64,
    dist_pen: Option<f64>,
    strip_prefix_re: Option<&str>,
) -> PyResult<(Vec<String>, std::collections::HashMap<String, usize>)> {
    misc_sites::indike::align_sanskrit_commentary_zero_drop(
        &host_mulas, &commentary_entries, host_ids.as_deref(), use_exact_ids, stay_bonus, dist_pen, strip_prefix_re,
    ).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (host_mulas, translation_entries, host_ids=None, use_exact_ids=true, stay_bonus=0.025, dist_pen=None, pos_prior_weight=0.06))]
fn indike_align_prose_translation_zero_drop(
    host_mulas: Vec<String>,
    translation_entries: Vec<(String, Vec<String>)>,
    host_ids: Option<Vec<Option<String>>>,
    use_exact_ids: bool,
    stay_bonus: f64,
    dist_pen: Option<f64>,
    pos_prior_weight: f64,
) -> (Vec<String>, std::collections::HashMap<String, usize>) {
    misc_sites::indike::align_prose_translation_zero_drop(
        &host_mulas, &translation_entries, host_ids.as_deref(), use_exact_ids, stay_bonus, dist_pen, pos_prior_weight,
    )
}

// ---- indike_builder ----

#[pyfunction]
fn indike_builder_to_deva_num(s: &str) -> String {
    misc_sites::indike_builder::to_deva_num(s)
}

#[pyfunction]
fn indike_builder_strip_sup(text: &str) -> String {
    misc_sites::indike_builder::strip_sup(text)
}

#[pyfunction]
fn indike_builder_sa_deva(text: &str) -> PyResult<String> {
    misc_sites::indike_builder::sa_deva(text).map_err(to_pyerr)
}

#[pyfunction]
fn indike_builder_clean_sa_deva(text: &str) -> PyResult<String> {
    misc_sites::indike_builder::clean_sa_deva(text).map_err(to_pyerr)
}

#[pyfunction]
fn indike_builder_fmt_verse_deva(text: &str) -> PyResult<String> {
    misc_sites::indike_builder::fmt_verse_deva(text).map_err(to_pyerr)
}

#[pyfunction]
fn indike_builder_prakrit_deva(text: &str) -> PyResult<String> {
    misc_sites::indike_builder::prakrit_deva(text).map_err(to_pyerr)
}

#[pyfunction]
fn indike_builder_clean_en(text: &str) -> String {
    misc_sites::indike_builder::clean_en(text)
}

#[pyfunction]
fn indike_builder_clean_native(text: &str) -> String {
    misc_sites::indike_builder::clean_native(text)
}

#[pyfunction]
fn indike_builder_norm_sa(text: &str) -> String {
    misc_sites::indike_builder::norm_sa(text)
}

#[pyfunction]
fn indike_builder_norm_sa_ascii(text: &str) -> String {
    misc_sites::indike_builder::norm_sa_ascii(text)
}

#[pyfunction]
#[pyo3(signature = (text, n=4))]
fn indike_builder_char_ngrams(text: &str, n: usize) -> std::collections::HashSet<String> {
    misc_sites::indike_builder::char_ngrams(text, n)
}

#[pyfunction]
fn indike_builder_base_loc(loc: &str) -> String {
    misc_sites::indike_builder::base_loc(loc)
}

#[pyfunction]
#[pyo3(signature = (payload_a, payload_b, sample_n=5))]
fn indike_builder_is_duplicate_payload(payload_a: &Bound<'_, PyAny>, payload_b: &Bound<'_, PyAny>, sample_n: usize) -> PyResult<bool> {
    let va = py_to_json(payload_a)?;
    let vb = py_to_json(payload_b)?;
    Ok(misc_sites::indike_builder::is_duplicate_payload(&va, &vb, sample_n))
}

#[pyfunction]
#[pyo3(signature = (r_keys, c_locs, is_en=false))]
fn indike_builder_is_reliable_exact(r_keys: Vec<String>, c_locs: Vec<String>, is_en: bool) -> bool {
    misc_sites::indike_builder::is_reliable_exact(&r_keys, &c_locs, is_en)
}

#[pyfunction]
fn indike_builder_align_exact_en(
    payload: &Bound<'_, PyAny>,
    r_key_set: std::collections::HashSet<String>,
) -> PyResult<(std::collections::HashMap<String, String>, usize)> {
    let v = py_to_json(payload)?;
    Ok(misc_sites::indike_builder::align_exact_en(&v, &r_key_set))
}

#[pyfunction]
#[pyo3(signature = (payload, r_units, min_ratio=0.45, min_window=120, max_window=280))]
fn indike_builder_align_sa_comm(
    payload: &Bound<'_, PyAny>,
    r_units: Vec<(String, String)>,
    min_ratio: f64,
    min_window: usize,
    max_window: usize,
) -> PyResult<(std::collections::HashMap<String, String>, Vec<String>, usize, String)> {
    let v = py_to_json(payload)?;
    misc_sites::indike_builder::align_sa_comm(&v, &r_units, min_ratio, min_window, max_window).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (r_units, c_entries, ngram_n=4, min_score=0.30, head_chars=180, monotonic_window=12, monotonic_bonus=0.03, pratika_long_len=8, pratika_long_bonus=0.35, pratika_short_len=6, pratika_short_bonus=0.20, search_window=None, convert_deva=false))]
#[allow(clippy::too_many_arguments)]
fn indike_builder_align_comm_entries_by_content(
    r_units: Vec<(String, String)>,
    c_entries: Vec<(String, String)>,
    ngram_n: usize,
    min_score: f64,
    head_chars: usize,
    monotonic_window: usize,
    monotonic_bonus: f64,
    pratika_long_len: usize,
    pratika_long_bonus: f64,
    pratika_short_len: usize,
    pratika_short_bonus: f64,
    search_window: Option<usize>,
    convert_deva: bool,
) -> PyResult<(std::collections::HashMap<String, Vec<String>>, Vec<(String, String)>, Vec<(String, String, f64)>)> {
    let res = misc_sites::indike_builder::align_comm_entries_by_content(
        &r_units, &c_entries, ngram_n, min_score, head_chars, monotonic_window, monotonic_bonus,
        pratika_long_len, pratika_long_bonus, pratika_short_len, pratika_short_bonus, search_window, convert_deva,
    ).map_err(to_pyerr)?;
    Ok((res.aligned, res.unmatched, res.matches))
}

#[pyfunction]
#[pyo3(signature = (passages, section_depth=1))]
fn indike_builder_group_comm_passages(
    passages: &Bound<'_, PyAny>,
    section_depth: usize,
) -> PyResult<(std::collections::HashMap<String, Vec<(String, String)>>, std::collections::HashMap<String, Vec<String>>)> {
    let v = py_to_json(passages)?;
    let arr = v.as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    Ok(misc_sites::indike_builder::group_comm_passages(arr, section_depth))
}

#[pyfunction]
#[pyo3(signature = (r_units, c_by_loc, sample_size=30, ngram_n=4, neighbor_radius=3, min_score=0.25, min_confirm_rate=0.50))]
fn indike_builder_verify_exact_loc_content(
    r_units: Vec<(String, String)>,
    c_by_loc: std::collections::HashMap<String, String>,
    sample_size: usize,
    ngram_n: usize,
    neighbor_radius: usize,
    min_score: f64,
    min_confirm_rate: f64,
) -> (bool, f64) {
    misc_sites::indike_builder::verify_exact_loc_content(
        &r_units, &c_by_loc, sample_size, ngram_n, neighbor_radius, min_score, min_confirm_rate,
    )
}

#[pyfunction]
fn indike_builder_fmt_attribution(payload: &Bound<'_, PyAny>, node: &str, label: &str) -> PyResult<String> {
    let v = py_to_json(payload)?;
    Ok(misc_sites::indike_builder::fmt_attribution(&v, node, label))
}

#[pyfunction]
fn indike_builder_insert_after_frontmatter(text: &str, block: &str) -> String {
    misc_sites::indike_builder::insert_after_frontmatter(text, block)
}

#[pyfunction]
#[pyo3(signature = (payload, sample_n=25))]
fn indike_builder_is_clean_payload(payload: &Bound<'_, PyAny>, sample_n: usize) -> PyResult<bool> {
    let v = py_to_json(payload)?;
    Ok(misc_sites::indike_builder::is_clean_payload(&v, sample_n))
}

#[pyfunction]
#[pyo3(signature = (target_dir, allow_math_sup=false))]
fn indike_builder_audit_markdown_tree(target_dir: &str, allow_math_sup: bool) -> PyResult<(usize, usize, usize, usize, usize, usize, usize, usize)> {
    let rep = misc_sites::indike_builder::audit_markdown_tree(std::path::Path::new(target_dir), allow_math_sup)
        .map_err(to_pyerr)?;
    Ok((rep.files, rep.blocks, rep.unbal, rep.indent, rep.empty, rep.sup, rep.bad, rep.qrem))
}

#[pyfunction]
#[pyo3(signature = (vid, mula_deva, vp_deva, en_blocks, sa_comms, heading=None))]
fn indike_builder_render_unit_core(
    vid: &str,
    mula_deva: &str,
    vp_deva: &str,
    en_blocks: Vec<(String, String)>,
    sa_comms: Vec<(String, String)>,
    heading: Option<&str>,
) -> String {
    misc_sites::indike_builder::render_unit_core(vid, mula_deva, vp_deva, &en_blocks, &sa_comms, heading)
}

#[pyfunction]
#[pyo3(signature = (target_dir, attributions, title="+सर्व-प्रस्तुतिः"))]
fn indike_builder_write_root_index(
    target_dir: &str,
    attributions: &Bound<'_, PyList>,
    title: &str,
) -> PyResult<String> {
    let mut vec = Vec::with_capacity(attributions.len());
    for item in attributions.iter() {
        let tup = item.downcast::<PyTuple>()?;
        let node: String = tup.get_item(0)?.extract()?;
        let label: String = tup.get_item(1)?.extract()?;
        let payload = py_to_json(&tup.get_item(2)?)?;
        vec.push((node, label, payload));
    }
    let p = misc_sites::indike_builder::write_root_index(std::path::Path::new(target_dir), &vec, title)
        .map_err(to_pyerr)?;
    Ok(p.to_string_lossy().into_owned())
}

#[pyfunction]
#[pyo3(signature = (out_dir, node, title, label, payload, chunk_size=200, is_en=false))]
fn indike_builder_write_chunked_comm_dir(
    out_dir: &str,
    node: &str,
    title: &str,
    label: &str,
    payload: &Bound<'_, PyAny>,
    chunk_size: usize,
    is_en: bool,
) -> PyResult<String> {
    let v = py_to_json(payload)?;
    let p = misc_sites::indike_builder::write_chunked_comm_dir(
        std::path::Path::new(out_dir), node, title, label, &v, chunk_size, is_en,
    ).map_err(to_pyerr)?;
    Ok(p.to_string_lossy().into_owned())
}

#[pyfunction]
#[pyo3(signature = (out_dir, node, title, label, payload, unicode_script="devanagari", chunk_size=350))]
fn indike_builder_write_native_dir(
    out_dir: &str,
    node: &str,
    title: &str,
    label: &str,
    payload: &Bound<'_, PyAny>,
    unicode_script: &str,
    chunk_size: usize,
) -> PyResult<String> {
    let v = py_to_json(payload)?;
    let p = misc_sites::indike_builder::write_native_dir(
        std::path::Path::new(out_dir), node, title, label, &v, unicode_script, chunk_size,
    ).map_err(to_pyerr)?;
    Ok(p.to_string_lossy().into_owned())
}

// ---- indike_epigraphy ----

#[pyfunction]
fn indike_epig_clean_markup(text: &str) -> String {
    misc_sites::indike_epigraphy::clean_epig_markup(text)
}

#[pyfunction]
fn indike_epig_fix_deva_hygiene(text: &str) -> String {
    misc_sites::indike_epigraphy::fix_deva_hygiene(text)
}

#[pyfunction]
fn indike_epig_transliterate_native_spans(text: &str) -> String {
    misc_sites::indike_epigraphy::transliterate_native_spans(text)
}

#[pyfunction]
#[pyo3(signature = (text, dravidian=false))]
fn indike_epig_latin_indic_to_deva(text: &str, dravidian: bool) -> String {
    misc_sites::indike_epigraphy::latin_indic_to_deva(text, dravidian)
}

#[pyfunction]
fn indike_epig_convert_inscription_text(text: &str, lang: &str, script: &str) -> (String, bool) {
    misc_sites::indike_epigraphy::convert_inscription_text(text, lang, script)
}

#[pyfunction]
fn indike_epig_extract_metadata(title: &str, body_sample: &str, default_region: &str, corpus_label: &str) -> std::collections::HashMap<String, Vec<String>> {
    misc_sites::indike_epigraphy::extract_metadata(title, body_sample, default_region, corpus_label)
}

#[pyfunction]
fn indike_epig_split_corpus_volume_passages(passages: &Bound<'_, PyAny>, vol_title: &str) -> PyResult<Vec<(Option<String>, String, String)>> {
    let v = py_to_json(passages)?;
    let arr = v.as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    Ok(misc_sites::indike_epigraphy::split_corpus_volume_passages(arr, vol_title))
}

#[pyfunction]
fn indike_epig_proper_noun_tokens(text: &str) -> std::collections::HashSet<String> {
    misc_sites::indike_epigraphy::proper_noun_tokens(text)
}

#[pyfunction]
fn indike_epig_parse_corpus_citation(blob: &str) -> Vec<(String, i64, String)> {
    misc_sites::indike_epigraphy::parse_corpus_citation(blob)
}

#[pyfunction]
fn indike_epig_match_regional_to_corpus(
    py: Python<'_>,
    rtitle: &str,
    rbody: &str,
    cite_blob: &str,
    by_key: &Bound<'_, PyDict>,
    by_vol: &Bound<'_, PyDict>,
) -> PyResult<PyObject> {
    let mut rust_by_key = std::collections::HashMap::new();
    for (k, v) in by_key.iter() {
        let key: (String, i64, String) = k.extract()?;
        rust_by_key.insert(key, py_to_json(&v)?);
    }
    let mut rust_by_vol = std::collections::HashMap::new();
    for (k, v) in by_vol.iter() {
        let key: (String, i64) = k.extract()?;
        let val = py_to_json(&v)?;
        let arr = val.as_array().cloned().unwrap_or_default();
        rust_by_vol.insert(key, arr);
    }
    match misc_sites::indike_epigraphy::match_regional_to_corpus(rtitle, rbody, cite_blob, &rust_by_key, &rust_by_vol) {
        Some(hit) => json_to_py(py, &hit),
        None => Ok(py.None()),
    }
}

#[pyfunction]
fn indike_epig_convert_coin_legend(text: &str, lang: &str, script: &str) -> (String, bool) {
    misc_sites::indike_epigraphy::convert_coin_legend(text, lang, script)
}

#[pyfunction]
fn indike_epig_extract_inscription_body(md_text: &str) -> String {
    misc_sites::indike_epigraphy::extract_inscription_body(md_text)
}

#[pyfunction]
#[pyo3(signature = (epig_root, max_body_bytes=300, skip_top_dirs=vec!["corpora".into(), "archaeology".into(), "studies".into(), "coins".into()]))]
fn indike_epig_collate_short_inscriptions(
    py: Python<'_>,
    epig_root: &str,
    max_body_bytes: usize,
    skip_top_dirs: Vec<String>,
) -> PyResult<PyObject> {
    let map = misc_sites::indike_epigraphy::collate_short_inscriptions(
        std::path::Path::new(epig_root),
        max_body_bytes,
        &skip_top_dirs,
    ).map_err(to_pyerr)?;
    json_to_py(py, &serde_json::Value::Object(map))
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

    m.add_function(wrap_pyfunction!(indike_doc_path_from_url, m)?)?;
    m.add_function(wrap_pyfunction!(indike_passage_md_url, m)?)?;
    m.add_function(wrap_pyfunction!(indike_api_content_url, m)?)?;
    m.add_function(wrap_pyfunction!(indike_api_segments_url, m)?)?;
    m.add_function(wrap_pyfunction!(indike_normalize_passage_id, m)?)?;
    m.add_function(wrap_pyfunction!(indike_clean_indike_en_line, m)?)?;
    m.add_function(wrap_pyfunction!(indike_format_indike_en_block, m)?)?;
    m.add_function(wrap_pyfunction!(indike_format_translation_details_block, m)?)?;
    m.add_function(wrap_pyfunction!(indike_is_md_truncated, m)?)?;
    m.add_function(wrap_pyfunction!(indike_extract_contents_entries, m)?)?;
    m.add_function(wrap_pyfunction!(indike_extract_contents_links, m)?)?;
    m.add_function(wrap_pyfunction!(indike_extract_next_passage_url, m)?)?;
    m.add_function(wrap_pyfunction!(indike_parse_indike_md_passages, m)?)?;
    m.add_function(wrap_pyfunction!(indike_parse_doc_json_passages, m)?)?;
    m.add_function(wrap_pyfunction!(indike_extract_source_attribution, m)?)?;
    m.add_function(wrap_pyfunction!(indike_strip_superscript_digits, m)?)?;
    m.add_function(wrap_pyfunction!(indike_fix_avagraha_quotes_in_devanagari, m)?)?;
    m.add_function(wrap_pyfunction!(indike_transliterate_indike_sa_to_devanagari, m)?)?;
    m.add_function(wrap_pyfunction!(indike_iast_to_devanagari_preserving_markup, m)?)?;
    m.add_function(wrap_pyfunction!(indike_norm_sanskrit_skeleton, m)?)?;
    m.add_function(wrap_pyfunction!(indike_char_ngrams_sk, m)?)?;
    m.add_function(wrap_pyfunction!(indike_align_mula_blocks_to_indike_sa, m)?)?;
    m.add_function(wrap_pyfunction!(indike_extract_mula_verse_numbers, m)?)?;
    m.add_function(wrap_pyfunction!(indike_normalize_indic_english_tokens, m)?)?;
    m.add_function(wrap_pyfunction!(indike_english_to_sa4grams, m)?)?;
    m.add_function(wrap_pyfunction!(indike_map_commentary_chapters_monotonic, m)?)?;
    m.add_function(wrap_pyfunction!(indike_align_sanskrit_commentary_to_mula_blocks, m)?)?;
    m.add_function(wrap_pyfunction!(indike_solve_zero_drop_monotonic_dp, m)?)?;
    m.add_function(wrap_pyfunction!(indike_align_sanskrit_commentary_zero_drop, m)?)?;
    m.add_function(wrap_pyfunction!(indike_align_prose_translation_zero_drop, m)?)?;

    m.add_function(wrap_pyfunction!(indike_builder_to_deva_num, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_strip_sup, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_sa_deva, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_clean_sa_deva, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_fmt_verse_deva, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_prakrit_deva, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_clean_en, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_clean_native, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_norm_sa, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_norm_sa_ascii, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_char_ngrams, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_base_loc, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_is_duplicate_payload, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_is_reliable_exact, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_align_exact_en, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_align_sa_comm, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_align_comm_entries_by_content, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_group_comm_passages, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_verify_exact_loc_content, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_fmt_attribution, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_insert_after_frontmatter, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_is_clean_payload, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_audit_markdown_tree, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_render_unit_core, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_write_root_index, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_write_chunked_comm_dir, m)?)?;
    m.add_function(wrap_pyfunction!(indike_builder_write_native_dir, m)?)?;

    m.add_function(wrap_pyfunction!(indike_epig_clean_markup, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_fix_deva_hygiene, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_transliterate_native_spans, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_latin_indic_to_deva, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_convert_inscription_text, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_extract_metadata, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_split_corpus_volume_passages, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_proper_noun_tokens, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_parse_corpus_citation, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_match_regional_to_corpus, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_convert_coin_legend, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_extract_inscription_body, m)?)?;
    m.add_function(wrap_pyfunction!(indike_epig_collate_short_inscriptions, m)?)?;
    Ok(())
}
