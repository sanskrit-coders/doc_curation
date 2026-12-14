use pyo3::prelude::*;

mod bindings_accent_engines1;
mod bindings_accent_engines2;
mod bindings_accent_pure;
mod bindings_auditor;
mod bindings_ebook_image;
mod bindings_hyphenator;
mod bindings_llm;
mod bindings_mahabhashya;
mod bindings_misc_core;
mod bindings_misc_sites;
mod bindings_padapatha_fixer;
mod bindings_pdf;
mod bindings_proofreader;
mod bindings_proofreader2;
mod bindings_proofread_check;
mod bindings_provenance;
mod bindings_scraping;
mod bindings_seeker_fixer;
mod bindings_shatapatha;
mod bindings_shatapatha_batch;
mod bindings_vyutpatti;

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
  bindings_accent_pure::register(m)?;
  bindings_seeker_fixer::register(m)?;
  bindings_proofreader::register(m)?;
  bindings_proofreader2::register(m)?;
  bindings_proofread_check::register(m)?;
  bindings_hyphenator::register(m)?;
  bindings_misc_core::register(m)?;
  bindings_accent_engines1::register(m)?;
  bindings_accent_engines2::register(m)?;
  bindings_scraping::register(m)?;
  bindings_shatapatha::register(m)?;
  bindings_provenance::register(m)?;
  bindings_auditor::register(m)?;
  bindings_padapatha_fixer::register(m)?;
  bindings_vyutpatti::register(m)?;
  bindings_shatapatha_batch::register(m)?;
  bindings_ebook_image::register(m)?;
  bindings_misc_sites::register(m)?;
  bindings_pdf::register(m)?;
  bindings_mahabhashya::register(m)?;
  bindings_llm::register(m)?;
  Ok(())
}
