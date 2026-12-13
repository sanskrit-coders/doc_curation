use std::path::PathBuf;

use pyo3::exceptions::{PyIOError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};

use doc_curation::sanskrit::accent::{sandhi_check, samasa, us_converter};

fn to_pyerr_msg(msg: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(msg.to_string())
}

// ---- sandhi_check ----

#[pyfunction]
fn clean_deva_for_sandhi(text: &str) -> String {
    sandhi_check::clean_deva_for_sandhi(text)
}

#[pyfunction]
fn to_norm_slp(deva_text: &str) -> String {
    sandhi_check::to_norm_slp(deva_text)
}

#[pyfunction]
fn canonical_geminates(slp: &str) -> String {
    sandhi_check::canonical_geminates(slp)
}

#[pyfunction]
fn join_vowels(v1: &str, v2: &str) -> PyResult<Vec<String>> {
    let mut it1 = v1.chars();
    let mut it2 = v2.chars();
    let c1 = it1.next().ok_or_else(|| to_pyerr_msg("empty v1"))?;
    let c2 = it2.next().ok_or_else(|| to_pyerr_msg("empty v2"))?;
    Ok(sandhi_check::join_vowels(c1, c2))
}

#[pyfunction]
fn right_variants(r: &str, after_retro_trigger: bool, after_r_pra_pari: bool) -> Vec<String> {
    sandhi_check::right_variants(r, after_retro_trigger, after_r_pra_pari)
}

#[pyfunction]
#[pyo3(signature = (left, right_raw, is_compound=false, left_word_slp="", allow_vedic_natva=true))]
fn sandhi_step(left: &str, right_raw: &str, is_compound: bool, left_word_slp: &str, allow_vedic_natva: bool) -> std::collections::HashSet<String> {
    sandhi_check::sandhi_step(left, right_raw, is_compound, left_word_slp, allow_vedic_natva)
}

#[pyfunction]
fn word_to_slp_options(pada_deva: &str) -> std::collections::HashSet<String> {
    sandhi_check::word_to_slp_options(pada_deva).into_iter().collect()
}

#[pyfunction]
#[pyo3(signature = (padas_strs, mula_text, pauses=Some(r"[।॥;]+"), allow_vedic_natva=true))]
fn verify_mantra_sandhi(padas_strs: Vec<String>, mula_text: &str, pauses: Option<&str>, allow_vedic_natva: bool) -> (bool, i32, String, String) {
    sandhi_check::verify_mantra_sandhi(&padas_strs, mula_text, pauses, allow_vedic_natva)
}

// ---- samasa ----

struct PyLexicon<'py> {
    obj: Bound<'py, PyAny>,
}

impl<'py> samasa::SamasaLexicon for PyLexicon<'py> {
    fn is_valid_member_slp1(&self, slp_w: &str, is_right: bool) -> bool {
        self.obj.call_method1("is_valid_member_slp1", (slp_w, is_right))
            .and_then(|v| v.extract::<bool>())
            .unwrap_or(false)
    }
    fn restore_left_member_slp1(&self, slp_left: &str) -> Vec<String> {
        self.obj.call_method1("restore_left_member_slp1", (slp_left,))
            .and_then(|v| v.extract::<Vec<String>>())
            .unwrap_or_else(|_| vec![])
    }
    fn split_vowel_merger_slp1(&self, slp_w: &str) -> Vec<(String, String)> {
        self.obj.call_method1("split_vowel_merger_slp1", (slp_w,))
            .and_then(|v| v.extract::<Vec<(String, String)>>())
            .unwrap_or_else(|_| vec![])
    }
    fn stem_base_slp1(&self, slp_w: &str) -> Option<String> {
        self.obj.call_method1("stem_base_slp1", (slp_w,))
            .and_then(|v| v.extract::<Option<String>>())
            .unwrap_or(None)
    }
    fn word_count_slp1(&self, slp_w: &str) -> i64 {
        self.obj.call_method1("word_count_slp1", (slp_w,))
            .and_then(|v| v.extract::<i64>())
            .unwrap_or(0)
    }
    fn hyphenate_word(&self, word: &str) -> String {
        self.obj.call_method1("hyphenate_word", (word,))
            .and_then(|v| v.extract::<String>())
            .unwrap_or_else(|_| word.to_string())
    }
}

#[pyfunction]
fn normalize_anusvara_dev(word: &str) -> String {
    samasa::normalize_anusvara_dev(word)
}

/// Decompose a Devanagari word/compound into candidate lexical members for padasvara lookup.
/// `lexicon` must provide: is_valid_member_slp1(slp_w,is_right), restore_left_member_slp1(slp_left),
/// split_vowel_merger_slp1(slp_w), stem_base_slp1(slp_w), word_count_slp1(slp_w), hyphenate_word(word).
#[pyfunction]
fn decompose_samasa_for_padasvara(py: Python<'_>, token: &str, lexicon: PyObject) -> PyResult<Vec<String>> {
    let obj = lexicon.bind(py).clone();
    let lex = PyLexicon { obj };
    Ok(samasa::decompose_samasa_for_padasvara(token, &lex))
}

// ---- us_converter ----

#[pyfunction]
fn split_frontmatter_verbatim(markdown_text: &str) -> (String, String) {
    us_converter::split_frontmatter_verbatim(markdown_text)
}

#[pyfunction]
#[pyo3(signature = (text, pauses=us_converter::DEFAULT_US_PAUSES, skip_pattern=us_converter::DEFAULT_SKIP_PATTERN))]
fn dependent_to_us_preserving(text: &str, pauses: &str, skip_pattern: &str) -> String {
    us_converter::dependent_to_us_preserving(text, pauses, skip_pattern)
}

#[pyfunction]
#[pyo3(signature = (markdown_text, pauses=us_converter::DEFAULT_US_PAUSES, preserve_existing_us=false, skip_pattern=us_converter::DEFAULT_SKIP_PATTERN))]
fn to_us_accents_markdown(markdown_text: &str, pauses: &str, preserve_existing_us: bool, skip_pattern: &str) -> String {
    us_converter::to_us_accents_markdown(markdown_text, pauses, preserve_existing_us, skip_pattern)
}

#[pyfunction]
#[pyo3(signature = (file_path, pauses=us_converter::DEFAULT_US_PAUSES, preserve_existing_us=false, skip_pattern=us_converter::DEFAULT_SKIP_PATTERN, dry_run=false))]
fn convert_file_to_us_accents(file_path: &str, pauses: &str, preserve_existing_us: bool, skip_pattern: &str, dry_run: bool) -> PyResult<bool> {
    us_converter::convert_file_to_us_accents(&PathBuf::from(file_path), pauses, preserve_existing_us, skip_pattern, dry_run)
        .map_err(|e| PyIOError::new_err(e.to_string()))
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // sandhi_check
    m.add_function(wrap_pyfunction!(clean_deva_for_sandhi, m)?)?;
    m.add_function(wrap_pyfunction!(to_norm_slp, m)?)?;
    m.add_function(wrap_pyfunction!(canonical_geminates, m)?)?;
    m.add_function(wrap_pyfunction!(join_vowels, m)?)?;
    m.add_function(wrap_pyfunction!(right_variants, m)?)?;
    m.add_function(wrap_pyfunction!(sandhi_step, m)?)?;
    m.add_function(wrap_pyfunction!(word_to_slp_options, m)?)?;
    m.add_function(wrap_pyfunction!(verify_mantra_sandhi, m)?)?;
    // samasa
    m.add_function(wrap_pyfunction!(normalize_anusvara_dev, m)?)?;
    m.add_function(wrap_pyfunction!(decompose_samasa_for_padasvara, m)?)?;
    // us_converter
    m.add_function(wrap_pyfunction!(split_frontmatter_verbatim, m)?)?;
    m.add_function(wrap_pyfunction!(dependent_to_us_preserving, m)?)?;
    m.add_function(wrap_pyfunction!(to_us_accents_markdown, m)?)?;
    m.add_function(wrap_pyfunction!(convert_file_to_us_accents, m)?)?;
    m.add("DEFAULT_US_PAUSES", us_converter::DEFAULT_US_PAUSES)?;
    m.add("DEFAULT_SKIP_PATTERN", us_converter::DEFAULT_SKIP_PATTERN)?;
    Ok(())
}
