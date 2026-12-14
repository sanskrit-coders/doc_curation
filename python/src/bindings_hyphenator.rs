use std::collections::{HashMap, HashSet};

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};

use doc_curation::sanskrit::hyphenator::{slp1_codec, token_map, mixed, iast, lexicon};

fn to_pyerr(e: impl std::fmt::Display) -> PyErr {
    pyo3::exceptions::PyValueError::new_err(e.to_string())
}

// --- slp1_codec ---

#[pyfunction]
fn to_codec_slp1(text: &str, from_scheme: &str) -> String {
    slp1_codec::to_codec_slp1(text, from_scheme)
}

#[pyfunction]
fn from_codec_slp1(slp: &str, to_scheme: &str) -> String {
    slp1_codec::from_codec_slp1(slp, to_scheme)
}

#[pyfunction]
fn text_to_ids_and_cats(slp_str: &str) -> (Vec<i64>, Vec<i64>) {
    slp1_codec::text_to_ids_and_cats(slp_str)
}

#[pyfunction]
fn strip_accents_tracking(slp_with_accents: &str) -> PyResult<(String, PyObject)> {
    let (clean, accents) = slp1_codec::strip_accents_tracking(slp_with_accents);
    Python::with_gil(|py| {
        let d = PyDict::new(py);
        for (k, v) in accents {
            d.set_item(k, v)?;
        }
        Ok((clean, d.into()))
    })
}

// --- lexicon adapter ---

struct PyHyphenLexicon<'py> {
    obj: Bound<'py, PyAny>,
}

impl<'py> lexicon::HyphenLexicon for PyHyphenLexicon<'py> {
    fn word_count_slp1(&self, slp_w: &str) -> i64 {
        self.obj.call_method1("word_count_slp1", (slp_w,)).and_then(|v| v.extract::<i64>()).unwrap_or(0)
    }
    fn is_valid_member_slp1(&self, slp_w: &str, is_right: bool) -> bool {
        self.obj.call_method1("is_valid_member_slp1", (slp_w, is_right)).and_then(|v| v.extract::<bool>()).unwrap_or(false)
    }
    fn restore_left_member_slp1(&self, slp_left: &str) -> Vec<String> {
        self.obj.call_method1("restore_left_member_slp1", (slp_left,)).and_then(|v| v.extract::<Vec<String>>()).unwrap_or_default()
    }
    fn split_vowel_merger_slp1(&self, slp_w: &str) -> Vec<(String, String)> {
        self.obj.call_method1("split_vowel_merger_slp1", (slp_w,)).and_then(|v| v.extract::<Vec<(String,String)>>()).unwrap_or_default()
    }
    fn stem_base_slp1(&self, slp_w: &str) -> Option<String> {
        self.obj.call_method1("stem_base_slp1", (slp_w,)).and_then(|v| v.extract::<Option<String>>()).unwrap_or(None)
    }
    fn is_merger_veto_slp1(&self, slp_tok: &str, pos: usize) -> bool {
        self.obj.call_method1("is_merger_veto_slp1", (slp_tok, pos)).and_then(|v| v.extract::<bool>()).unwrap_or(false)
    }
    fn closed_sets(&self) -> lexicon::ClosedSets {
        // Try to get from python object attribute/method; fallback to defaults.
        let mut cs = lexicon::default_closed_sets();
        if let Ok(v) = self.obj.call_method0("load_closed_sets") {
            if let Ok(d) = v.downcast::<PyDict>() {
                for (name, field) in [("upasargas","u"),("pronouns","p"),("particles","q")] {
                    if let Some(val) = d.get_item(name).ok().flatten() {
                        if let Ok(items) = val.extract::<Vec<String>>() {
                            let hs: HashSet<String> = items.into_iter().collect();
                            match name {
                                "upasargas" => cs.upasargas = hs,
                                "pronouns" => cs.pronouns = hs,
                                "particles" => cs.particles = hs,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        cs
    }
}

#[pyfunction]
#[pyo3(signature = (slp_tok, raw_sep_preds, is_prob_matrix=false, sep_probs=None, lexicon=None))]
fn refine_token_cuts_with_lexicon(py: Python<'_>, slp_tok: &str, raw_sep_preds: Vec<i64>, is_prob_matrix: bool, sep_probs: Option<Vec<Vec<f64>>>, lexicon: Option<PyObject>) -> PyResult<Vec<i64>> {
    // If lexicon not provided, we can't do much; return raw.
    let Some(lex_obj) = lexicon else {
        return Ok(raw_sep_preds);
    };
    let obj = lex_obj.bind(py).clone();
    let lex = PyHyphenLexicon { obj };
    let probs_ref = sep_probs.as_ref().map(|v| v.as_slice());
    Ok(slp1_codec::refine_token_cuts_with_lexicon(slp_tok, &raw_sep_preds, is_prob_matrix, probs_ref, &lex))
}

// --- token_map ---

#[pyfunction]
#[pyo3(signature = (text, min_slp1_chars=20))]
fn collect_long_unsplit_devanagari_tokens(text: &str, min_slp1_chars: usize) -> Vec<String> {
    token_map::collect_long_unsplit_devanagari_tokens(text, min_slp1_chars)
}

struct PyWordCount<'py> { obj: Bound<'py, PyAny> }
impl<'py> token_map::WordCount for PyWordCount<'py> {
    fn word_count_slp1(&self, slp_w: &str) -> i64 {
        self.obj.call_method1("word_count_slp1", (slp_w,)).and_then(|v| v.extract::<i64>()).unwrap_or(0)
    }
}

#[pyfunction]
#[pyo3(signature = (split_token, lexicon=None))]
fn has_suspicious_consonant_bridge_split(py: Python<'_>, split_token: &str, lexicon: Option<PyObject>) -> PyResult<bool> {
    // If no lexicon provided, use a null lexicon that returns 0.
    struct NullLex;
    impl token_map::WordCount for NullLex { fn word_count_slp1(&self, _slp_w: &str) -> i64 { 0 } }
    if let Some(lex_obj) = lexicon {
        let obj = lex_obj.bind(py).clone();
        let lex = PyWordCount { obj };
        return Ok(token_map::has_suspicious_consonant_bridge_split(split_token, &lex));
    }
    Ok(token_map::has_suspicious_consonant_bridge_split(split_token, &NullLex))
}

#[pyfunction]
#[pyo3(signature = (raw_token, candidate, reject_consonant_bridge=false, lexicon=None))]
fn validate_devanagari_hyphen_edit(py: Python<'_>, raw_token: &str, candidate: &str, reject_consonant_bridge: bool, lexicon: Option<PyObject>) -> PyResult<(String, Option<String>)> {
    struct NullLex;
    impl token_map::WordCount for NullLex { fn word_count_slp1(&self, _slp_w: &str) -> i64 { 0 } }
    let res = if let Some(lex_obj) = lexicon {
        let obj = lex_obj.bind(py).clone();
        let lex = PyWordCount { obj };
        token_map::validate_devanagari_hyphen_edit(raw_token, candidate, reject_consonant_bridge, Some(&lex))
    } else {
        token_map::validate_devanagari_hyphen_edit(raw_token, candidate, reject_consonant_bridge, None)
    };
    Ok((res.cleaned, res.reason))
}

#[pyfunction]
#[pyo3(signature = (raw_token, candidate, reject_consonant_bridge=false, lexicon=None))]
fn is_valid_devanagari_hyphen_edit(py: Python<'_>, raw_token: &str, candidate: &str, reject_consonant_bridge: bool, lexicon: Option<PyObject>) -> PyResult<bool> {
    let ( _cleaned, reason) = validate_devanagari_hyphen_edit(py, raw_token, candidate, reject_consonant_bridge, lexicon)?;
    Ok(reason.is_none())
}

#[pyfunction]
#[pyo3(signature = (raw_map, excluded_tokens=None, keep_unchanged=false, reject_consonant_bridge=false, lexicon=None))]
fn build_validated_hyphenation_map(py: Python<'_>, raw_map: HashMap<String,String>, excluded_tokens: Option<Vec<String>>, keep_unchanged: bool, reject_consonant_bridge: bool, lexicon: Option<PyObject>) -> PyResult<(HashMap<String,String>, Vec<(String,String,String)>)> {
    let excl: HashSet<String> = excluded_tokens.unwrap_or_default().into_iter().collect();
    struct NullLex;
    impl token_map::WordCount for NullLex { fn word_count_slp1(&self, _slp_w: &str) -> i64 { 0 } }
    let (accepted, rejected) = if let Some(lex_obj) = lexicon {
        let obj = lex_obj.bind(py).clone();
        let lex = PyWordCount { obj };
        token_map::build_validated_hyphenation_map(&raw_map, &excl, keep_unchanged, reject_consonant_bridge, Some(&lex))
    } else {
        token_map::build_validated_hyphenation_map(&raw_map, &excl, keep_unchanged, reject_consonant_bridge, None)
    };
    Ok((accepted, rejected))
}

#[pyfunction]
fn apply_hyphenation_map(text: &str, token_map: HashMap<String,String>) -> (String, usize) {
    token_map::apply_hyphenation_map(text, &token_map)
}

// --- iast ---

#[pyfunction]
fn iast_to_devanagari(text: &str) -> String {
    iast::iast_to_devanagari(text)
}

#[pyfunction]
#[pyo3(signature = (text, sentinel_prefix="§§P", sentinel_suffix="§§"))]
fn mask_iast_protected_spans_regex(text: &str, sentinel_prefix: &str, sentinel_suffix: &str) -> (String, HashMap<String,String>) {
    iast::mask_iast_protected_spans_regex(text, sentinel_prefix, sentinel_suffix)
}

#[pyfunction]
fn restore_iast_protected_spans(text: &str, masks: HashMap<String,String>) -> String {
    iast::restore_iast_protected_spans(text, &masks)
}

#[pyfunction]
fn split_edge_punctuation(token: &str) -> Option<(String,String,String)> {
    iast::split_edge_punctuation(token)
}

#[pyfunction]
fn has_iast_merger_violation(unsplit_iast: &str, split_iast: &str) -> bool {
    iast::has_iast_merger_violation(unsplit_iast, split_iast)
}

#[pyfunction]
#[pyo3(signature = (text, sentinel_prefix="§§P", sentinel_suffix="§§"))]
fn mask_iast_protected_spans(text: &str, sentinel_prefix: &str, sentinel_suffix: &str) -> (String, HashMap<String, String>) {
    iast::mask_iast_protected_spans(text, sentinel_prefix, sentinel_suffix)
}

#[pyfunction]
#[pyo3(signature = (old_span, new_span, require_iast_diacritic=true))]
fn is_valid_iast_hyphen_edit(old_span: &str, new_span: &str, require_iast_diacritic: bool) -> bool {
    iast::is_valid_iast_hyphen_edit(old_span, new_span, require_iast_diacritic)
}

#[pyfunction]
#[pyo3(signature = (raw_map, excluded_tokens=None, expand_case_variants=true, require_iast_diacritic=false))]
fn build_validated_iast_map(raw_map: HashMap<String, String>, excluded_tokens: Option<Vec<String>>, expand_case_variants: bool, require_iast_diacritic: bool) -> HashMap<String, String> {
    let excl: HashSet<String> = excluded_tokens.unwrap_or_default().into_iter().collect();
    iast::build_validated_iast_map(&raw_map, &excl, expand_case_variants, require_iast_diacritic)
}

#[pyfunction]
fn apply_iast_hyphenation_map(text: &str, hyphen_map: HashMap<String, String>) -> (String, Vec<(String, String)>) {
    iast::apply_iast_hyphenation_map(text, &hyphen_map)
}

#[pyfunction]
fn reconcile_iast_hyphenation(orig_text: &str, cand_text: &str) -> (String, Vec<(String, String)>) {
    iast::reconcile_iast_hyphenation(orig_text, cand_text)
}

#[pyfunction]
#[pyo3(signature = (text, raw_text=None, require_iast_or_italic=true, excluded_hybrid_suffixes=None))]
fn find_iast_merger_violations(text: &str, raw_text: Option<&str>, require_iast_or_italic: bool, excluded_hybrid_suffixes: Option<Vec<String>>) -> Vec<(String, String)> {
    let suffixes = excluded_hybrid_suffixes.unwrap_or_else(|| iast::DEFAULT_HYBRID_ENGLISH_SUFFIXES.iter().map(|s| s.to_string()).collect());
    iast::find_iast_merger_violations(text, raw_text, require_iast_or_italic, &suffixes)
}

// --- mixed ---

#[pyfunction]
fn mixed_default_non_sanskrit_words() -> Vec<String> {
    mixed::default_non_sanskrit_words().into_iter().collect()
}

#[pyfunction]
fn mixed_default_unsplit_words() -> Vec<String> {
    mixed::default_unsplit_words().into_iter().collect()
}

#[pyfunction]
#[pyo3(signature = (span, non_sanskrit_words=None, unsplit_words=None))]
fn is_sanskrit_span(span: &str, non_sanskrit_words: Option<Vec<String>>, unsplit_words: Option<Vec<String>>) -> bool {
    let ns: HashSet<String> = non_sanskrit_words.map(|v| v.into_iter().collect()).unwrap_or_else(mixed::default_non_sanskrit_words);
    let us: HashSet<String> = unsplit_words.map(|v| v.into_iter().collect()).unwrap_or_else(mixed::default_unsplit_words);
    mixed::is_sanskrit_span(span, &ns, &us)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // slp1_codec
    m.add_function(wrap_pyfunction!(to_codec_slp1, m)?)?;
    m.add_function(wrap_pyfunction!(from_codec_slp1, m)?)?;
    m.add_function(wrap_pyfunction!(text_to_ids_and_cats, m)?)?;
    m.add_function(wrap_pyfunction!(strip_accents_tracking, m)?)?;
    m.add_function(wrap_pyfunction!(refine_token_cuts_with_lexicon, m)?)?;
    // token_map
    m.add_function(wrap_pyfunction!(collect_long_unsplit_devanagari_tokens, m)?)?;
    m.add_function(wrap_pyfunction!(has_suspicious_consonant_bridge_split, m)?)?;
    m.add_function(wrap_pyfunction!(validate_devanagari_hyphen_edit, m)?)?;
    m.add_function(wrap_pyfunction!(is_valid_devanagari_hyphen_edit, m)?)?;
    m.add_function(wrap_pyfunction!(build_validated_hyphenation_map, m)?)?;
    m.add_function(wrap_pyfunction!(apply_hyphenation_map, m)?)?;
    // iast
    m.add_function(wrap_pyfunction!(iast_to_devanagari, m)?)?;
    m.add_function(wrap_pyfunction!(mask_iast_protected_spans_regex, m)?)?;
    m.add_function(wrap_pyfunction!(mask_iast_protected_spans, m)?)?;
    m.add_function(wrap_pyfunction!(restore_iast_protected_spans, m)?)?;
    m.add_function(wrap_pyfunction!(split_edge_punctuation, m)?)?;
    m.add_function(wrap_pyfunction!(has_iast_merger_violation, m)?)?;
    m.add_function(wrap_pyfunction!(is_valid_iast_hyphen_edit, m)?)?;
    m.add_function(wrap_pyfunction!(build_validated_iast_map, m)?)?;
    m.add_function(wrap_pyfunction!(apply_iast_hyphenation_map, m)?)?;
    m.add_function(wrap_pyfunction!(reconcile_iast_hyphenation, m)?)?;
    m.add_function(wrap_pyfunction!(find_iast_merger_violations, m)?)?;
    // mixed
    m.add_function(wrap_pyfunction!(is_sanskrit_span, m)?)?;
    m.add_function(wrap_pyfunction!(mixed_default_non_sanskrit_words, m)?)?;
    m.add_function(wrap_pyfunction!(mixed_default_unsplit_words, m)?)?;
    Ok(())
}
