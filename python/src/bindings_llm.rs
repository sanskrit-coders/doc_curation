use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use std::path::Path;

use doc_curation::llm::{configurer, keys, session};

// ---- session ----

#[pyfunction]
fn llm_session_parse_index_spec(spec: &str, max_index: usize) -> PyResult<Vec<usize>> {
  session::parse_index_spec_str(spec, max_index).map_err(PyValueError::new_err)
}

#[pyfunction]
#[pyo3(signature = (session_path, group_by_user=true, prompt_filter=None, turn_ids=None, turns_indices=None, max_preview_chars=120))]
fn llm_session_list_prompts(
  session_path: &str,
  group_by_user: bool,
  prompt_filter: Option<&str>,
  turn_ids: Option<Vec<String>>,
  turns_indices: Option<Vec<usize>>,
  max_preview_chars: usize,
) -> PyResult<String> {
  session::list_airsession_prompts(
    Path::new(session_path),
    group_by_user,
    prompt_filter,
    turn_ids.as_deref(),
    turns_indices.as_deref(),
    max_preview_chars,
  )
  .map_err(PyValueError::new_err)
}

#[pyfunction]
#[pyo3(signature = (session_path, include_user=false, include_tool_calls=false, include_thoughts=true, include_agent=true, group_by_user=false, prompt_filter=None, turn_ids=None, turns_indices=None, turns_filter_desc=None, include_toc=None))]
#[allow(clippy::too_many_arguments)]
fn llm_session_to_transcript(
  session_path: &str,
  include_user: bool,
  include_tool_calls: bool,
  include_thoughts: bool,
  include_agent: bool,
  group_by_user: bool,
  prompt_filter: Option<&str>,
  turn_ids: Option<Vec<String>>,
  turns_indices: Option<Vec<usize>>,
  turns_filter_desc: Option<&str>,
  include_toc: Option<bool>,
) -> PyResult<String> {
  session::airsession_to_transcript(
    Path::new(session_path),
    include_user,
    include_tool_calls,
    include_thoughts,
    include_agent,
    group_by_user,
    prompt_filter,
    turn_ids.as_deref(),
    turns_indices.as_deref(),
    turns_filter_desc,
    include_toc,
  )
  .map_err(PyValueError::new_err)
}

// ---- configurer ----

#[pyfunction]
fn cfg_split_frontmatter(text: &str, source: &str) -> PyResult<(String, String)> {
  configurer::split_frontmatter(text, source).map_err(PyValueError::new_err)
}

#[pyfunction]
fn cfg_frontmatter_value(frontmatter: &str, key: &str) -> Option<String> {
  configurer::frontmatter_value(frontmatter, key)
}

#[pyfunction]
fn cfg_load_agent(source: &str) -> PyResult<(String, String, String, String, String)> {
  let a = configurer::load_agent(Path::new(source)).map_err(PyValueError::new_err)?;
  Ok((a.name, a.description, a.frontmatter, a.body, a.source))
}

#[pyfunction]
fn cfg_load_command(source: &str) -> PyResult<(String, String, String, String, String)> {
  let c = configurer::load_command(Path::new(source)).map_err(PyValueError::new_err)?;
  Ok((c.name, c.description, c.frontmatter, c.body, c.source))
}

#[pyfunction]
fn cfg_to_copilot(name: &str, description: &str, frontmatter: &str, body: &str, source: &str) -> String {
  let a = configurer::Agent {
    name: name.to_string(),
    description: description.to_string(),
    frontmatter: frontmatter.to_string(),
    body: body.to_string(),
    source: source.to_string(),
  };
  configurer::to_copilot(&a)
}

#[pyfunction]
fn cfg_to_antigravity(
  name: &str,
  description: &str,
  frontmatter: &str,
  body: &str,
  source: &str,
  home: &str,
) -> String {
  let a = configurer::Agent {
    name: name.to_string(),
    description: description.to_string(),
    frontmatter: frontmatter.to_string(),
    body: body.to_string(),
    source: source.to_string(),
  };
  configurer::to_antigravity(&a, home)
}

#[pyfunction]
fn cfg_to_kilo(name: &str, description: &str, frontmatter: &str, body: &str, source: &str) -> String {
  let a = configurer::Agent {
    name: name.to_string(),
    description: description.to_string(),
    frontmatter: frontmatter.to_string(),
    body: body.to_string(),
    source: source.to_string(),
  };
  configurer::to_kilo(&a)
}

#[pyfunction]
fn cfg_to_vibe(name: &str, description: &str, frontmatter: &str, body: &str, source: &str) -> String {
  let a = configurer::Agent {
    name: name.to_string(),
    description: description.to_string(),
    frontmatter: frontmatter.to_string(),
    body: body.to_string(),
    source: source.to_string(),
  };
  configurer::to_vibe(&a)
}

#[pyfunction]
fn cfg_to_muse(name: &str, description: &str, frontmatter: &str, body: &str, source: &str) -> String {
  let a = configurer::Agent {
    name: name.to_string(),
    description: description.to_string(),
    frontmatter: frontmatter.to_string(),
    body: body.to_string(),
    source: source.to_string(),
  };
  configurer::to_muse(&a)
}

#[pyfunction]
fn cfg_command_to_toml(name: &str, description: &str, body: &str) -> String {
  configurer::command_to_toml(name, description, body)
}

#[pyfunction]
#[pyo3(signature = (path, text, dry_run=false))]
fn cfg_write_text(path: &str, text: &str, dry_run: bool) -> PyResult<bool> {
  configurer::write_text_if_changed(Path::new(path), text, dry_run).map_err(PyValueError::new_err)
}

#[pyfunction]
#[pyo3(signature = (source_dir, dest_dir, harness, home, dry_run=false))]
fn cfg_sync_agents_harness(
  source_dir: &str,
  dest_dir: &str,
  harness: &str,
  home: &str,
  dry_run: bool,
) -> PyResult<Vec<String>> {
  configurer::sync_agents_harness(Path::new(source_dir), Path::new(dest_dir), harness, home, dry_run)
    .map_err(PyValueError::new_err)
}

#[pyfunction]
#[pyo3(signature = (commands_dir, dest_dir, dry_run=false))]
fn cfg_sync_gemini_commands(commands_dir: &str, dest_dir: &str, dry_run: bool) -> PyResult<Vec<String>> {
  configurer::sync_gemini_commands(Path::new(commands_dir), Path::new(dest_dir), dry_run)
    .map_err(PyValueError::new_err)
}

#[pyfunction]
#[pyo3(signature = (source_dir, dest_dir, ext_without_dot="md", dry_run=false))]
fn cfg_mirror_files(
  source_dir: &str,
  dest_dir: &str,
  ext_without_dot: &str,
  dry_run: bool,
) -> PyResult<Vec<String>> {
  configurer::mirror_files_ext(Path::new(source_dir), Path::new(dest_dir), ext_without_dot, dry_run)
    .map_err(PyValueError::new_err)
}

// ---- gemini keys ----

#[pyfunction]
fn llm_keys_status_kind(status: &str) -> Option<&'static str> {
  keys::status_kind(status)
}

#[pyfunction]
fn llm_keys_extract_limit_from_error(text: &str) -> Option<i64> {
  keys::extract_limit_from_error(text)
}

#[pyfunction]
#[pyo3(signature = (text, fallback_model=None))]
fn llm_keys_extract_model_from_error(text: &str, fallback_model: Option<&str>) -> Option<String> {
  keys::extract_model_from_error(text, fallback_model)
}

#[pyfunction]
fn llm_keys_effective_cap(limit: Option<i64>, pct: Option<f64>) -> Option<i64> {
  keys::effective_cap(limit, pct)
}

#[pyfunction]
fn llm_keys_extract_retry_delay_from_text(text: &str) -> Option<f64> {
  keys::extract_retry_delay_from_text(text)
}

#[pyfunction]
#[pyo3(signature = (keys_file, tier, limit_name, value, model_id=None))]
fn llm_keys_record_toml_limit(
  keys_file: &str,
  tier: &str,
  limit_name: &str,
  value: i64,
  model_id: Option<&str>,
) -> PyResult<bool> {
  keys::record_toml_limit(Path::new(keys_file), tier, limit_name, value, model_id)
    .map_err(PyValueError::new_err)
}

#[pyfunction]
#[pyo3(signature = (keys_file, table_path, key_name, status, retry_after, ist_now_iso))]
fn llm_keys_mark_key_status(
  keys_file: &str,
  table_path: &str,
  key_name: &str,
  status: Option<&str>,
  retry_after: Option<i64>,
  ist_now_iso: &str,
) -> PyResult<bool> {
  keys::mark_key_status(
    Path::new(keys_file),
    table_path,
    key_name,
    status,
    retry_after,
    ist_now_iso,
  )
  .map_err(PyValueError::new_err)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
  m.add_function(wrap_pyfunction!(llm_session_parse_index_spec, m)?)?;
  m.add_function(wrap_pyfunction!(llm_session_list_prompts, m)?)?;
  m.add_function(wrap_pyfunction!(llm_session_to_transcript, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_split_frontmatter, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_frontmatter_value, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_load_agent, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_load_command, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_to_copilot, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_to_antigravity, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_to_kilo, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_to_vibe, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_to_muse, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_command_to_toml, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_write_text, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_sync_agents_harness, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_sync_gemini_commands, m)?)?;
  m.add_function(wrap_pyfunction!(cfg_mirror_files, m)?)?;
  m.add_function(wrap_pyfunction!(llm_keys_status_kind, m)?)?;
  m.add_function(wrap_pyfunction!(llm_keys_extract_limit_from_error, m)?)?;
  m.add_function(wrap_pyfunction!(llm_keys_extract_model_from_error, m)?)?;
  m.add_function(wrap_pyfunction!(llm_keys_effective_cap, m)?)?;
  m.add_function(wrap_pyfunction!(llm_keys_extract_retry_delay_from_text, m)?)?;
  m.add_function(wrap_pyfunction!(llm_keys_record_toml_limit, m)?)?;
  m.add_function(wrap_pyfunction!(llm_keys_mark_key_status, m)?)?;
  Ok(())
}
