use std::collections::BTreeMap;
use std::path::PathBuf;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use doc_curation::blog;
use doc_curation::mail_stream;

fn to_pyerr(msg: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(msg.to_string())
}

fn pythonize_dict(dict: &Bound<'_, PyDict>) -> PyResult<serde_json::Value> {
    let mut map = serde_json::Map::new();
    for (k, v) in dict.iter() {
        let key: String = k.extract()?;
        map.insert(key, py_to_json(&v)?);
    }
    Ok(serde_json::Value::Object(map))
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
        return pythonize_dict(d);
    }
    if let Ok(l) = v.downcast::<PyList>() {
        let mut arr = Vec::new();
        for item in l.iter() { arr.push(py_to_json(&item)?); }
        return Ok(serde_json::Value::Array(arr));
    }
    // fallback: string repr
    Ok(serde_json::Value::String(v.str()?.to_string()))
}

// ---- blog.rss ----

#[pyfunction]
fn rss_get_rss_url(profile_url: &str) -> String {
    blog::rss::get_rss_url(profile_url)
}

#[pyfunction]
fn rss_normalize_url(url: &str) -> String {
    blog::rss::normalize_url(url)
}

// ---- blog.util ----

#[pyfunction]
fn blog_is_valid_article_date_year(year: i32, current_year: i32) -> bool {
    blog::util::is_valid_article_date_year(year, current_year)
}

#[pyfunction]
fn blog_extract_date_with_regex(text: &str) -> Option<(i32, u32, u32)> {
    blog::util::extract_date_with_regex(text)
}

#[pyfunction]
fn blog_fix_special_markup(content: &str) -> String {
    blog::util::fix_special_markup(content)
}

#[pyfunction]
fn blog_strip_date_prefix(file_name: &str) -> String {
    blog::util::strip_date_prefix(file_name)
}

#[pyfunction]
fn blog_normalize_title(title: &str) -> String {
    blog::util::normalize_title(title)
}

// ---- blog.blogspot ----

#[pyfunction]
fn blogspot_parse_feed_posts(py: Python<'_>, xml: &str) -> PyResult<PyObject> {
    let (posts, total) = blog::blogspot::parse_feed_posts(xml).map_err(to_pyerr)?;
    let out = PyDict::new(py);
    let list = PyList::empty(py);
    for p in posts {
        let d = PyDict::new(py);
        d.set_item("url", p.url)?;
        d.set_item("title", p.title)?;
        d.set_item("pub_date_raw", p.pub_date_raw)?;
        list.append(d)?;
    }
    out.set_item("posts", list)?;
    out.set_item("total_results", total)?;
    Ok(out.into())
}

#[pyfunction]
fn blogspot_title_from_url_slug(url: &str) -> Option<String> {
    blog::blogspot::title_from_url_slug(url)
}

// ---- blog.wordpress ----

#[pyfunction]
fn wordpress_month_str_from_url(url: &str) -> Option<String> {
    blog::wordpress::month_str_from_url(url)
}

// ---- blog.substack ----

#[pyfunction]
fn substack_get_publication_root(url: &str) -> String {
    blog::substack::get_publication_root(url)
}

#[pyfunction]
fn substack_get_slug_from_url(url: &str) -> Option<String> {
    blog::substack::get_slug_from_url(url)
}

#[pyfunction]
fn substack_strip_date_prefix(file_name: &str) -> String {
    blog::substack::strip_date_prefix(file_name)
}

#[pyfunction]
fn substack_normalize_title(title: &str) -> String {
    blog::substack::normalize_title(title)
}

// ---- mail_stream.reconciler ----

#[pyfunction]
fn reconciler_strip_archive_boilerplate(md_text: &str) -> String {
    mail_stream::reconciler::strip_archive_boilerplate(md_text)
}

#[pyfunction]
#[pyo3(signature = (archive_root, author_substring=None))]
fn reconciler_scan_archive_threads(py: Python<'_>, archive_root: &str, author_substring: Option<&str>) -> PyResult<PyObject> {
    let threads = mail_stream::reconciler::scan_archive_threads(&PathBuf::from(archive_root), author_substring);
    let list = PyList::empty(py);
    for t in threads {
        let d = PyDict::new(py);
        d.set_item("rel", t.rel)?;
        d.set_item("date", t.date)?;
        d.set_item("n_local_msgs", t.n_local_msgs)?;
        d.set_item("has_image", t.has_image)?;
        let msgs = PyList::empty(py);
        for m in t.messages {
            let md = PyDict::new(py);
            md.set_item("file", m.file)?;
            md.set_item("snippet", m.snippet)?;
            msgs.append(md)?;
        }
        d.set_item("messages", msgs)?;
        list.append(d)?;
    }
    Ok(list.into())
}

#[pyfunction]
#[pyo3(signature = (local_thread, gmail_threads, max_date_diff_days=14))]
fn reconciler_match_gmail_thread(py: Python<'_>, local_thread: &Bound<'_, PyAny>, gmail_threads: &Bound<'_, PyAny>, max_date_diff_days: i64) -> PyResult<PyObject> {
    // Convert local_thread dict to ScannedThread
    let local_json = py_to_json(local_thread)?;
    let local: mail_stream::reconciler::ScannedThread = serde_json::from_value(local_json).map_err(to_pyerr)?;
    let gmail_json = py_to_json(gmail_threads)?;
    let gmail_arr: Vec<serde_json::Value> = match gmail_json {
        serde_json::Value::Array(a) => a,
        _ => return Err(to_pyerr("gmail_threads must be a list")),
    };
    let matched = mail_stream::reconciler::match_gmail_thread(&local, &gmail_arr, max_date_diff_days);
    match matched {
        Some(v) => {
            let s = serde_json::to_string(&v).map_err(to_pyerr)?;
            // parse back into python via json module to keep types natural
            let json_mod = py.import("json")?;
            let obj = json_mod.call_method1("loads", (s,))?;
            Ok(obj.into())
        }
        None => Ok(py.None()),
    }
}

#[pyfunction]
fn reconciler_make_draft_slug(rel: &str) -> String {
    mail_stream::reconciler::make_draft_slug(rel)
}

#[pyfunction]
fn reconciler_save_manifest(py: Python<'_>, manifest: &Bound<'_, PyAny>, path: &str) -> PyResult<String> {
    let json = py_to_json(manifest)?;
    let out = mail_stream::reconciler::save_manifest(&json, &PathBuf::from(path)).map_err(to_pyerr)?;
    Ok(out.to_string_lossy().to_string())
}

#[pyfunction]
#[pyo3(signature = (manifest, sent_log=None, archive_root=None, title="Mail-Stream Reply Drafts"))]
fn reconciler_render_drafts_markdown(py: Python<'_>, manifest: &Bound<'_, PyAny>, sent_log: Option<&Bound<'_, PyAny>>, archive_root: Option<&str>, title: &str) -> PyResult<String> {
    let manifest_json = py_to_json(manifest)?;
    let sent_map: Option<BTreeMap<String, serde_json::Value>> = match sent_log {
        Some(obj) if !obj.is_none() => {
            let v = py_to_json(obj)?;
            Some(serde_json::from_value(v).map_err(to_pyerr)?)
        }
        _ => None,
    };
    Ok(mail_stream::reconciler::render_drafts_markdown(&manifest_json, sent_map.as_ref(), archive_root, title))
}

// ---- mail_stream.mailman ----

#[pyfunction]
fn mailman_extract_year_month_numeric(url: &str) -> Option<String> {
    mail_stream::mailman::extract_year_month_numeric(url)
}

// ---- mail_stream.google_groups ----

#[pyfunction]
fn google_groups_get_thread_id_from_url(url: &str) -> String {
    mail_stream::google_groups::get_thread_id_from_url(url)
}

#[pyfunction]
fn google_groups_scan_archive(py: Python<'_>, dest_dir: &str) -> PyResult<PyObject> {
    let (counts, dates) = mail_stream::google_groups::scan_archive(&PathBuf::from(dest_dir));
    let out = PyDict::new(py);
    let counts_d = PyDict::new(py);
    for (k,v) in counts { counts_d.set_item(k, v)?; }
    out.set_item("counts", counts_d)?;
    out.set_item("dates", dates)?;
    Ok(out.into())
}

#[pyfunction]
fn google_groups_find_oldest_gap(dates: Vec<String>, gap_days: i64) -> Option<(String, String)> {
    mail_stream::google_groups::find_oldest_gap(&dates, gap_days)
}

#[pyfunction]
#[pyo3(signature = (aria_disabled=None, disabled=None))]
fn google_groups_is_next_page_disabled_attr(aria_disabled: Option<&str>, disabled: Option<&str>) -> bool {
    mail_stream::google_groups::is_next_page_disabled_attr(aria_disabled, disabled)
}

#[pyfunction]
fn google_groups_parse_listed_activity_date_from_text(text: &str, today_iso: &str) -> Option<String> {
    mail_stream::google_groups::parse_listed_activity_date_from_text(text, today_iso)
}

// ---- mail_stream.gmail_groups ----

#[pyfunction]
fn gmail_groups_scan_archive_index(py: Python<'_>, dest_dir: &str) -> PyResult<PyObject> {
    let idx = mail_stream::gmail_groups::scan_archive_index(&PathBuf::from(dest_dir));
    let out = PyDict::new(py);
    let rfc: Vec<String> = idx.rfc_message_ids.into_iter().collect();
    let gids: Vec<String> = idx.gmail_ids.into_iter().collect();
    let banners = PyDict::new(py);
    for (k, v) in idx.legacy_banner_counts {
        banners.set_item(k, v)?;
    }
    out.set_item("rfc_message_ids", rfc)?;
    out.set_item("gmail_ids", gids)?;
    out.set_item("legacy_banner_counts", banners)?;
    Ok(out.into())
}

#[pyfunction]
fn gmail_groups_parse_from_header(from_hdr: &str) -> (String, String) {
    mail_stream::gmail_groups::parse_from_header(from_hdr)
}

#[pyfunction]
fn gmail_groups_clean_subject_for_dir(subject: &str) -> String {
    mail_stream::gmail_groups::clean_subject_for_dir(subject)
}

#[pyfunction]
#[pyo3(signature = (dest_dir, messages, thread_subdir, message_file_stems, index_dict, dry_run=false))]
fn gmail_groups_write_thread(
    py: Python<'_>,
    dest_dir: &str,
    messages: &Bound<'_, PyAny>,
    thread_subdir: &str,
    message_file_stems: Vec<String>,
    index_dict: &Bound<'_, PyDict>,
    dry_run: bool,
) -> PyResult<PyObject> {
    let msgs_json = py_to_json(messages)?;
    let msgs: Vec<mail_stream::gmail_groups::GmailArchiveMessage> =
        serde_json::from_value(msgs_json).map_err(to_pyerr)?;
    let mut index = mail_stream::gmail_groups::ArchiveIndex::default();
    if let Some(v) = index_dict.get_item("rfc_message_ids")? {
        index.rfc_message_ids = v.extract::<Vec<String>>()?.into_iter().collect();
    }
    if let Some(v) = index_dict.get_item("gmail_ids")? {
        index.gmail_ids = v.extract::<Vec<String>>()?.into_iter().collect();
    }
    if let Some(v) = index_dict.get_item("legacy_banner_counts")? {
        index.legacy_banner_counts = v.extract::<BTreeMap<String, usize>>()?;
    }
    let report = mail_stream::gmail_groups::write_gmail_thread(
        &PathBuf::from(dest_dir),
        &msgs,
        thread_subdir,
        &message_file_stems,
        &mut index,
        dry_run,
    )
    .map_err(to_pyerr)?;
    // Update caller's index dict in place so multi-thread runs stay deduplicated.
    index_dict.set_item("rfc_message_ids", index.rfc_message_ids.into_iter().collect::<Vec<_>>())?;
    index_dict.set_item("gmail_ids", index.gmail_ids.into_iter().collect::<Vec<_>>())?;
    let banners = PyDict::new(py);
    for (k, v) in index.legacy_banner_counts {
        banners.set_item(k, v)?;
    }
    index_dict.set_item("legacy_banner_counts", banners)?;
    let out = PyDict::new(py);
    out.set_item("written", report.written)?;
    out.set_item("skipped", report.skipped)?;
    out.set_item("paths", report.paths)?;
    Ok(out.into())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // blog
    m.add_function(wrap_pyfunction!(rss_get_rss_url, m)?)?;
    m.add_function(wrap_pyfunction!(rss_normalize_url, m)?)?;
    m.add_function(wrap_pyfunction!(blog_is_valid_article_date_year, m)?)?;
    m.add_function(wrap_pyfunction!(blog_extract_date_with_regex, m)?)?;
    m.add_function(wrap_pyfunction!(blog_fix_special_markup, m)?)?;
    m.add_function(wrap_pyfunction!(blog_strip_date_prefix, m)?)?;
    m.add_function(wrap_pyfunction!(blog_normalize_title, m)?)?;
    m.add_function(wrap_pyfunction!(blogspot_parse_feed_posts, m)?)?;
    m.add_function(wrap_pyfunction!(blogspot_title_from_url_slug, m)?)?;
    m.add_function(wrap_pyfunction!(wordpress_month_str_from_url, m)?)?;
    m.add_function(wrap_pyfunction!(substack_get_publication_root, m)?)?;
    m.add_function(wrap_pyfunction!(substack_get_slug_from_url, m)?)?;
    m.add_function(wrap_pyfunction!(substack_strip_date_prefix, m)?)?;
    m.add_function(wrap_pyfunction!(substack_normalize_title, m)?)?;
    // mail_stream
    m.add_function(wrap_pyfunction!(reconciler_strip_archive_boilerplate, m)?)?;
    m.add_function(wrap_pyfunction!(reconciler_scan_archive_threads, m)?)?;
    m.add_function(wrap_pyfunction!(reconciler_match_gmail_thread, m)?)?;
    m.add_function(wrap_pyfunction!(reconciler_make_draft_slug, m)?)?;
    m.add_function(wrap_pyfunction!(reconciler_save_manifest, m)?)?;
    m.add_function(wrap_pyfunction!(reconciler_render_drafts_markdown, m)?)?;
    m.add_function(wrap_pyfunction!(mailman_extract_year_month_numeric, m)?)?;
    m.add_function(wrap_pyfunction!(google_groups_get_thread_id_from_url, m)?)?;
    m.add_function(wrap_pyfunction!(google_groups_scan_archive, m)?)?;
    m.add_function(wrap_pyfunction!(google_groups_find_oldest_gap, m)?)?;
    m.add_function(wrap_pyfunction!(google_groups_is_next_page_disabled_attr, m)?)?;
    m.add_function(wrap_pyfunction!(google_groups_parse_listed_activity_date_from_text, m)?)?;
    m.add_function(wrap_pyfunction!(gmail_groups_scan_archive_index, m)?)?;
    m.add_function(wrap_pyfunction!(gmail_groups_parse_from_header, m)?)?;
    m.add_function(wrap_pyfunction!(gmail_groups_clean_subject_for_dir, m)?)?;
    m.add_function(wrap_pyfunction!(gmail_groups_write_thread, m)?)?;
    Ok(())
}
