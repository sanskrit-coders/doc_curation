use pyo3::prelude::*;
use pyo3::types::PyDict;

use doc_curation::sanskrit::accent::{samhita_splitter, svarita_repair};

fn to_pyerr_msg(msg: impl std::fmt::Display) -> pyo3::PyErr {
    pyo3::exceptions::PyValueError::new_err(msg.to_string())
}

// ---- samhita_splitter ----

#[pyfunction]
fn samhita_strip_vedic_accents(text: &str) -> String { samhita_splitter::strip_vedic_accents(text) }

#[pyfunction]
fn samhita_normalize_pada_geminates(word: &str) -> String { samhita_splitter::normalize_pada_geminates(word) }

#[pyfunction]
fn samhita_strip_danda_number(text: &str) -> String { samhita_splitter::strip_danda_number(text) }

#[pyfunction]
fn samhita_split_aksharas(text: &str) -> Vec<String> { samhita_splitter::split_aksharas(text) }

#[pyfunction]
fn samhita_normalize_devanagari_for_alignment(text: &str) -> String { samhita_splitter::normalize_devanagari_for_alignment(text) }

#[pyfunction]
#[pyo3(signature = (text, pauses=r"[।॥,;]+", skip_pattern=r"\+\+\+\((.+?)\)\+\+\+"))]
fn samhita_dependent_to_us_preserving(text: &str, pauses: &str, skip_pattern: &str) -> String {
    samhita_splitter::dependent_to_us_preserving(text, pauses, skip_pattern)
}

#[pyfunction]
fn samhita_resolve_pausa_word_end(word_vp: &str, word_pada_base: &str) -> String {
    samhita_splitter::resolve_pausa_word_end(word_vp, word_pada_base)
}

#[pyfunction]
fn samhita_is_pada_gloss_quote(unit: &str) -> bool { samhita_splitter::is_pada_gloss_quote(unit) }

#[pyfunction]
#[pyo3(signature = (pada_inner, keep_avagraha=false))]
fn samhita_extract_padapatha_words(pada_inner: &str, keep_avagraha: bool) -> Vec<String> {
    samhita_splitter::extract_padapatha_words(pada_inner, keep_avagraha)
}

#[pyfunction]
fn samhita_parse_pada_groups(pada_inner: &str) -> Vec<String> { samhita_splitter::parse_pada_groups(pada_inner) }

#[pyfunction]
fn samhita_count_inline_sandhi(vps: Vec<String>) -> (usize, usize, usize) {
    samhita_splitter::count_inline_sandhi(&vps)
}

// ---- svarita_repair pure helpers ----

#[pyfunction]
fn svarita_bare_no_marks(text: &str) -> String { svarita_repair::bare_no_marks(text) }
#[pyfunction]
fn svarita_norm_match_key(text: &str) -> String { svarita_repair::norm_match_key(text) }
#[pyfunction]
fn svarita_strip_syl1_svarita(word: &str) -> String { svarita_repair::strip_syl1_svarita(word) }
#[pyfunction]
fn svarita_set_udatta_on_syllable(word: &str, target_idx: usize) -> String { svarita_repair::set_udatta_on_syllable(word, target_idx) }
#[pyfunction]
fn svarita_classical_pada_syllables_udatta(pp_word: &str) -> Vec<usize> { svarita_repair::classical_pada_syllables_udatta(pp_word) }



#[pyfunction]
#[pyo3(signature = (source_norm, target_norm, band=32))]
fn samhita_banded_monotonic_align(source_norm: &str, target_norm: &str, band: usize) -> Option<Vec<usize>> {
    samhita_splitter::banded_monotonic_align(source_norm, target_norm, band)
}

#[pyfunction]
fn samhita_trace_align_chars(text: &str) -> (String, Vec<usize>, Vec<usize>) {
    samhita_splitter::trace_align_chars(text)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(samhita_strip_vedic_accents, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_normalize_pada_geminates, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_strip_danda_number, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_split_aksharas, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_normalize_devanagari_for_alignment, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_dependent_to_us_preserving, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_resolve_pausa_word_end, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_is_pada_gloss_quote, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_extract_padapatha_words, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_parse_pada_groups, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_count_inline_sandhi, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_banded_monotonic_align, m)?)?;
    m.add_function(wrap_pyfunction!(samhita_trace_align_chars, m)?)?;
    m.add_function(wrap_pyfunction!(svarita_bare_no_marks, m)?)?;
    m.add_function(wrap_pyfunction!(svarita_norm_match_key, m)?)?;
    m.add_function(wrap_pyfunction!(svarita_strip_syl1_svarita, m)?)?;
    m.add_function(wrap_pyfunction!(svarita_set_udatta_on_syllable, m)?)?;
    m.add_function(wrap_pyfunction!(svarita_classical_pada_syllables_udatta, m)?)?;
    Ok(())
}
