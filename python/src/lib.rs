use pyo3::prelude::*;

mod bindings_accent_engines1;
mod bindings_accent_engines2;
mod bindings_accent_pure;
mod bindings_hyphenator;
mod bindings_misc_core;
mod bindings_proofreader;
mod bindings_proofreader2;
mod bindings_scraping;
mod bindings_seeker_fixer;

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
  bindings_accent_pure::register(m)?;
  bindings_seeker_fixer::register(m)?;
  bindings_proofreader::register(m)?;
  bindings_proofreader2::register(m)?;
  bindings_hyphenator::register(m)?;
  bindings_misc_core::register(m)?;
  bindings_accent_engines1::register(m)?;
  bindings_accent_engines2::register(m)?;
  bindings_scraping::register(m)?;
  Ok(())
}
