use pyo3::prelude::*;

mod bindings_accent_pure;
mod bindings_hyphenator;
mod bindings_proofreader;
mod bindings_seeker_fixer;

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
  bindings_accent_pure::register(m)?;
  bindings_seeker_fixer::register(m)?;
  bindings_proofreader::register(m)?;
  bindings_hyphenator::register(m)?;
  Ok(())
}
