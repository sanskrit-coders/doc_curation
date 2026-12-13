use pyo3::prelude::*;
use pyo3::exceptions::PyValueError;

use ::doc_curation::sanskrit::{seeker, fixer};

fn to_pyerr(e: impl std::fmt::Display) -> PyErr {
  PyValueError::new_err(e.to_string())
}

// ---------- seeker ----------

#[pyfunction]
#[pyo3(signature = (text, non_skt_threshold=10))]
fn is_sanskrit_nagari(text: &str, non_skt_threshold: i32) -> PyResult<bool> {
  if non_skt_threshold < 0 {
    return Err(to_pyerr("non_skt_threshold must be non-negative"));
  }
  Ok(seeker::is_sanskrit_nagari(text, non_skt_threshold))
}

#[pyfunction]
#[pyo3(signature = (text, respect_verse_blocks=true))]
fn split_to_sentences(text: &str, respect_verse_blocks: bool) -> Vec<String> {
  seeker::split_to_sentences(text, respect_verse_blocks)
}

#[pyfunction]
fn _approx_syllables(line: &str) -> usize {
  seeker::approx_syllables(line)
}

#[pyfunction]
fn _is_verse_block(para: &str) -> bool {
  seeker::is_verse_block(para)
}

// ---------- fixer ----------

#[pyfunction]
fn deduce_root(text: &str) -> String { fixer::deduce_root(text) }

#[pyfunction]
fn fix_bad_anunaasikas(text: &str) -> String { fixer::fix_bad_anunaasikas(text) }

#[pyfunction]
fn fix_avagrahas(text: &str) -> String { fixer::fix_avagrahas(text) }

#[pyfunction]
#[pyo3(signature = (text, script="devanagari", preserve_brackets=false))]
fn fix_lazy_anusvaara(text: &str, script: &str, preserve_brackets: bool) -> String {
  fixer::fix_lazy_anusvaara(text, script, preserve_brackets)
}

#[pyfunction]
fn fix_bad_visargas(text: &str) -> String { fixer::fix_bad_visargas(text) }

#[pyfunction]
fn fix_bad_vyanjanaantas(text: &str) -> String { fixer::fix_bad_vyanjanaantas(text) }

#[pyfunction]
fn fix_accent_typos(text: &str) -> String { fixer::fix_accent_typos(text) }

#[pyfunction]
fn undo_taittirIya_forms(text: &str) -> String { fixer::undo_taittirIya_forms(text) }

#[pyfunction]
#[pyo3(signature = (text, *, normalize_pre_vowel_avagrahas=true, normalize_double_nasal=true))]
fn normalize_mAdhyandina(text: &str, normalize_pre_vowel_avagrahas: bool, normalize_double_nasal: bool) -> String {
  fixer::normalize_mAdhyandina(text, normalize_pre_vowel_avagrahas, normalize_double_nasal)
}

#[pyfunction]
fn fix_yaNs(text: &str) -> String { fixer::fix_yaNs(text) }

#[pyfunction]
#[pyo3(signature = (text, level=0))]
fn fix_anunaasikaadi(text: &str, level: i32) -> String { fixer::fix_anunaasikaadi(text, level) }

#[pyfunction]
#[pyo3(signature = (text, encoding="कखगघङचछजझञ"))]
fn numerify_shloka_numbering(text: &str, encoding: &str) -> String {
  fixer::numerify_shloka_numbering(text, encoding)
}

#[pyfunction]
fn undo_gretil_analysis(text: &str) -> String { fixer::undo_gretil_analysis(text) }

#[pyfunction]
fn seperate_uvaacha(text: &str) -> String { fixer::seperate_uvaacha(text) }

#[pyfunction]
fn fix_repha_duplication(text: &str) -> String { fixer::fix_repha_duplication(text) }

#[pyfunction]
fn fix_sacred_texts_transliteration(text: &str) -> String { fixer::fix_sacred_texts_transliteration(text) }

#[pyfunction]
fn fix_intra_word_bolds(content: &str) -> String { fixer::fix_intra_word_bolds(content) }

#[pyfunction]
fn is_minor_roman_change(old: &str, new: &str) -> bool { fixer::is_minor_roman_change(old, new) }

#[pyfunction]
fn is_minor_dev_change(old: &str, new: &str) -> bool { fixer::is_minor_dev_change(old, new) }

#[pyfunction]
fn accept_minor_changes(text: &str) -> String { fixer::accept_minor_changes(text) }

#[pyfunction]
fn fix_stray_indic_scripts(text: &str) -> String { fixer::fix_stray_indic_scripts(text) }

#[pyfunction]
#[pyo3(signature = (text, *, strip_page_markers=true))]
fn resolve_suggestions(text: &str, strip_page_markers: bool) -> String {
  fixer::resolve_suggestions(text, strip_page_markers)
}

#[pyfunction]
fn fix_grantha_spaces(text: &str) -> String { fixer::fix_grantha_spaces(text) }

#[pyfunction]
#[pyo3(signature = (text, *, normalize_lla=true, fix_grantha_coda_spaces=true, normalize_repha_duplication=true))]
fn normalize_south_indian_devanagari(text: &str, normalize_lla: bool, fix_grantha_coda_spaces: bool, normalize_repha_duplication: bool) -> String {
  fixer::normalize_south_indian_devanagari(text, normalize_lla, fix_grantha_coda_spaces, normalize_repha_duplication)
}

#[pyfunction]
fn fix_devanagari_ocr_artifacts(text: &str) -> String { fixer::fix_devanagari_ocr_artifacts(text) }

#[pyfunction]
#[pyo3(signature = (text, *, fix_ocr=false))]
fn fix_misused_devanagari_symbols(text: &str, fix_ocr: bool) -> String {
  fixer::fix_misused_devanagari_symbols(text, fix_ocr)
}

#[pyfunction]
fn fix_tamil_ocr_midword_spaces(text: &str) -> String { fixer::fix_tamil_ocr_midword_spaces(text) }

#[pyfunction]
fn rejoin_devanagari_linewrap_hyphens(text: &str) -> String { fixer::rejoin_devanagari_linewrap_hyphens(text) }

#[pyfunction]
#[pyo3(signature = (text, *, rejoin_linewrap_hyphens=false))]
fn fix_kannada_ocr_devanagari(text: &str, rejoin_linewrap_hyphens: bool) -> String {
  fixer::fix_kannada_ocr_devanagari(text, rejoin_linewrap_hyphens)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
  m.add_function(wrap_pyfunction!(is_sanskrit_nagari, m)?)?;
  m.add_function(wrap_pyfunction!(split_to_sentences, m)?)?;
  m.add_function(wrap_pyfunction!(_approx_syllables, m)?)?;
  m.add_function(wrap_pyfunction!(_is_verse_block, m)?)?;
  m.add_function(wrap_pyfunction!(deduce_root, m)?)?;
  m.add_function(wrap_pyfunction!(fix_bad_anunaasikas, m)?)?;
  m.add_function(wrap_pyfunction!(fix_avagrahas, m)?)?;
  m.add_function(wrap_pyfunction!(fix_lazy_anusvaara, m)?)?;
  m.add_function(wrap_pyfunction!(fix_bad_visargas, m)?)?;
  m.add_function(wrap_pyfunction!(fix_bad_vyanjanaantas, m)?)?;
  m.add_function(wrap_pyfunction!(fix_accent_typos, m)?)?;
  m.add_function(wrap_pyfunction!(undo_taittirIya_forms, m)?)?;
  m.add_function(wrap_pyfunction!(normalize_mAdhyandina, m)?)?;
  m.add_function(wrap_pyfunction!(fix_yaNs, m)?)?;
  m.add_function(wrap_pyfunction!(fix_anunaasikaadi, m)?)?;
  m.add_function(wrap_pyfunction!(numerify_shloka_numbering, m)?)?;
  m.add_function(wrap_pyfunction!(undo_gretil_analysis, m)?)?;
  m.add_function(wrap_pyfunction!(seperate_uvaacha, m)?)?;
  m.add_function(wrap_pyfunction!(fix_repha_duplication, m)?)?;
  m.add_function(wrap_pyfunction!(fix_sacred_texts_transliteration, m)?)?;
  m.add_function(wrap_pyfunction!(fix_intra_word_bolds, m)?)?;
  m.add_function(wrap_pyfunction!(is_minor_roman_change, m)?)?;
  m.add_function(wrap_pyfunction!(is_minor_dev_change, m)?)?;
  m.add_function(wrap_pyfunction!(accept_minor_changes, m)?)?;
  m.add_function(wrap_pyfunction!(fix_stray_indic_scripts, m)?)?;
  m.add_function(wrap_pyfunction!(resolve_suggestions, m)?)?;
  m.add_function(wrap_pyfunction!(fix_grantha_spaces, m)?)?;
  m.add_function(wrap_pyfunction!(normalize_south_indian_devanagari, m)?)?;
  m.add_function(wrap_pyfunction!(fix_devanagari_ocr_artifacts, m)?)?;
  m.add_function(wrap_pyfunction!(fix_misused_devanagari_symbols, m)?)?;
  m.add_function(wrap_pyfunction!(fix_tamil_ocr_midword_spaces, m)?)?;
  m.add_function(wrap_pyfunction!(rejoin_devanagari_linewrap_hyphens, m)?)?;
  m.add_function(wrap_pyfunction!(fix_kannada_ocr_devanagari, m)?)?;
  Ok(())
}
