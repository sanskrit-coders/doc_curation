use pyo3::prelude::*;
use pyo3::types::{PyDict, PyFrozenSet, PyList, PySet, PyTuple};
use std::collections::{HashMap, HashSet};

use doc_curation::llm::proofreader::{guards, prompts, interleave_aligner, translation_aligner, cluster_splitter};

// ---- guards ----
#[pyfunction]
fn strip_llm_wrappers(text: &str) -> String { guards::strip_llm_wrappers(text) }

#[pyfunction]
#[pyo3(signature = (text, protect_markdown_containers=false, protect_mulam=true))]
fn mask_protected_blocks(py: Python<'_>, text: &str, protect_markdown_containers: bool, protect_mulam: bool) -> PyResult<PyObject> {
    let (masked, masks) = guards::mask_protected_blocks(text, protect_markdown_containers, protect_mulam);
    let dict = PyDict::new(py);
    for (k,v) in masks { dict.set_item(k, v)?; }
    let tup = PyTuple::new(py, vec![masked.into_pyobject(py)?.into_any().unbind(), dict.into_any().unbind()])?;
    Ok(tup.into_any().unbind())
}

#[pyfunction]
fn restore_protected_blocks(text: &str, masks: HashMap<String,String>) -> String {
    let mut items: Vec<(String,String)> = masks.into_iter().collect();
    items.sort_by(|a,b| {
        let ai = a.0.rsplit('_').next().and_then(|x| x.trim_end_matches(">>").parse::<usize>().ok()).unwrap_or(0);
        let bi = b.0.rsplit('_').next().and_then(|x| x.trim_end_matches(">>").parse::<usize>().ok()).unwrap_or(0);
        ai.cmp(&bi)
    });
    guards::restore_protected_blocks(text, &items)
}

#[pyfunction]
fn canonical_sandhi_skeleton(text: &str) -> String { guards::canonical_sandhi_skeleton(text) }

#[pyfunction]
fn forward_fuse_candidates(left: &str, right: &str) -> std::collections::HashSet<String> { guards::forward_fuse_candidates(left, right) }

#[pyfunction]
fn rejoin_merger_violations(raw_input: &str, output_text: &str) -> String { guards::rejoin_merger_violations(raw_input, output_text) }

#[pyfunction]
#[pyo3(signature = (raw_input, output_text, allow_suggestions=true))]
fn wrap_silent_mutations(raw_input: &str, output_text: &str, allow_suggestions: bool) -> String {
    guards::wrap_silent_mutations(raw_input, output_text, allow_suggestions)
}

#[pyfunction]
#[pyo3(signature = (raw_input, model_output, allow_suggestions=true))]
fn enforce_post_guards(raw_input: &str, model_output: &str, allow_suggestions: bool) -> String {
    guards::enforce_post_guards(raw_input, model_output, allow_suggestions)
}

// ---- prompts ----
#[pyfunction]
fn interleaver_system_prompt() -> &'static str { prompts::interleaver_system_prompt() }
#[pyfunction]
fn padapatha_accent_system_prompt() -> &'static str { prompts::padapatha_accent_system_prompt() }

#[pyfunction]
#[pyo3(signature = (*, clause_newlines=true, suggest_corrections=true, markdown_cleanup=true, extra_instructions="", variant=0))]
fn build_system_prompt(clause_newlines: bool, suggest_corrections: bool, markdown_cleanup: bool, extra_instructions: &str, variant: usize) -> String {
    prompts::build_system_prompt(clause_newlines, suggest_corrections, markdown_cleanup, extra_instructions, variant)
}

// ---- interleave_aligner ----
#[pyfunction]
#[pyo3(signature = (cores, segments, upcoming_cores=None, is_sarvash_tikah=false))]
fn align_commentary_segments(py: Python<'_>, cores: Vec<String>, segments: Vec<String>, upcoming_cores: Option<Vec<String>>, is_sarvash_tikah: bool) -> PyResult<PyObject> {
    let up = upcoming_cores.as_deref();
    let res = interleave_aligner::align_commentary_segments(&cores, &segments, up, is_sarvash_tikah);
    let dict = PyDict::new(py);
    let assigns = PyList::empty(py);
    for a in res.assignments {
        let d = PyDict::new(py);
        d.set_item("seg", a.seg)?;
        d.set_item("core", a.core)?;
        d.set_item("role", a.role)?;
        assigns.append(d)?;
    }
    dict.set_item("assignments", assigns)?;
    dict.set_item("unmatched_from", res.unmatched_from)?;
    let hints = PyList::empty(py);
    for h in res.hints {
        let d = PyDict::new(py);
        d.set_item("seg", h.seg)?;
        d.set_item("best_target", h.best_target)?;
        d.set_item("best_idx", h.best_idx)?;
        d.set_item("score", h.score)?;
        d.set_item("margin", h.margin)?;
        d.set_item("confidence", h.confidence)?;
        d.set_item("witness", h.witness)?;
        d.set_item("role_hint", h.role_hint)?;
        hints.append(d)?;
    }
    dict.set_item("hints", hints)?;
    Ok(dict.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (plan, cores, segments, upcoming_cores=None, is_sarvash_tikah=false))]
fn refine_interleave_plan(py: Python<'_>, plan: &Bound<'_, PyDict>, cores: Vec<String>, segments: Vec<String>, upcoming_cores: Option<Vec<String>>, is_sarvash_tikah: bool) -> PyResult<PyObject> {
    let mut plan_assignments: Vec<(usize,usize,String)> = Vec::new();
    if let Ok(Some(assigns)) = plan.get_item("assignments") {
        for item in assigns.try_iter()? {
            let item = item?;
            let d = item.downcast::<PyDict>()?;
            let seg: usize = d.get_item("seg")?.unwrap().extract()?;
            let core: usize = d.get_item("core")?.unwrap().extract()?;
            let role: String = d.get_item("role")?.unwrap().extract()?;
            plan_assignments.push((seg,core,role));
        }
    }
    let plan_unmatched: usize = plan.get_item("unmatched_from")?.map(|v| v.extract().unwrap_or(segments.len())).unwrap_or(segments.len());
    let up = upcoming_cores.as_deref();
    let res = interleave_aligner::refine_interleave_plan(&plan_assignments, plan_unmatched, &cores, &segments, up, is_sarvash_tikah);
    let dict = PyDict::new(py);
    let assigns = PyList::empty(py);
    for a in res.assignments {
        let d = PyDict::new(py);
        d.set_item("seg", a.seg)?; d.set_item("core", a.core)?; d.set_item("role", a.role)?;
        assigns.append(d)?;
    }
    dict.set_item("assignments", assigns)?;
    dict.set_item("unmatched_from", res.unmatched_from)?;
    Ok(dict.into_any().unbind())
}

#[pyfunction]
fn ia_clean_sanskrit_surface(text: &str) -> String {
    interleave_aligner::clean_sanskrit_surface(text)
}

#[pyfunction]
fn ia_stem_of(word: &str) -> String {
    interleave_aligner::stem_of(word)
}

#[pyfunction]
fn ia_normalize_for_alignment(py: Python<'_>, text: &str) -> PyResult<PyObject> {
    let n = interleave_aligner::normalize_for_alignment(text);
    let d = PyDict::new(py);
    d.set_item("compact", n.compact)?;
    d.set_item("starts", PyFrozenSet::new(py, n.starts.iter())?)?;
    d.set_item("words", n.words)?;
    d.set_item("stems", n.stems)?;
    Ok(d.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (text, start_char, end_char, g1, max_words=3))]
fn ia_iti_candidates_from_match(text: &str, start_char: usize, end_char: usize, g1: &str, max_words: usize) -> Vec<String> {
    interleave_aligner::iti_candidates_from_char_span(text, start_char, end_char, g1, max_words)
}

#[pyfunction]
fn ia_extract_segment_cues(py: Python<'_>, segment: &str) -> PyResult<PyObject> {
    let c = interleave_aligner::extract_segment_cues(segment);
    let d = PyDict::new(py);
    d.set_item("explicit_pratikas", c.explicit_pratikas)?;
    d.set_item("has_end_pratika", c.has_end_pratika)?;
    d.set_item("bold_count", c.bold_count)?;
    d.set_item("headwords", c.headwords)?;
    d.set_item("lead_num", c.lead_num)?;
    d.set_item("is_heading_only", c.is_heading_only)?;
    d.set_item("is_colophon", c.is_colophon)?;
    d.set_item("is_nigada_siddha", c.is_nigada_siddha)?;
    d.set_item("is_sutra_continuation", c.is_sutra_continuation)?;
    Ok(d.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (segment, prev_role=None, seen_tika_on_core=false))]
fn ia_classify_segment_role(segment: &str, prev_role: Option<&str>, seen_tika_on_core: bool) -> String {
    interleave_aligner::classify_segment_role(segment, None, prev_role, seen_tika_on_core)
}

fn core_norm_from_py(d: &Bound<'_, PyDict>) -> PyResult<interleave_aligner::CoreNorm> {
    let compact: String = d.get_item("compact")?.unwrap().extract()?;
    let starts_obj = d.get_item("starts")?.unwrap();
    let mut starts: HashSet<usize> = HashSet::new();
    for item in starts_obj.try_iter()? {
        starts.insert(item?.extract::<usize>()?);
    }
    let words: Vec<String> = d.get_item("words")?.unwrap().extract()?;
    let stems: Vec<String> = d.get_item("stems")?.unwrap().extract()?;
    Ok(interleave_aligner::CoreNorm { compact, starts, words, stems })
}

#[pyfunction]
fn ia_score_segment_against_cores(
    py: Python<'_>,
    cues: &Bound<'_, PyDict>,
    seg_norm: &Bound<'_, PyDict>,
    core_norms: &Bound<'_, PyList>,
    stem_idf: HashMap<String, f64>,
) -> PyResult<PyObject> {
    let cues_rs = interleave_aligner::SegmentCues {
        explicit_pratikas: cues.get_item("explicit_pratikas")?.unwrap().extract()?,
        has_end_pratika: cues.get_item("has_end_pratika")?.unwrap().extract()?,
        bold_count: cues.get_item("bold_count")?.unwrap().extract()?,
        headwords: cues.get_item("headwords")?.unwrap().extract()?,
        lead_num: cues.get_item("lead_num")?.map(|v| v.extract()).transpose()?.flatten(),
        is_heading_only: cues.get_item("is_heading_only")?.unwrap().extract()?,
        is_colophon: cues.get_item("is_colophon")?.unwrap().extract()?,
        is_nigada_siddha: cues.get_item("is_nigada_siddha")?.unwrap().extract()?,
        is_sutra_continuation: cues.get_item("is_sutra_continuation")?.unwrap().extract()?,
    };
    let seg_norm_rs = core_norm_from_py(seg_norm)?;
    let mut cores_rs = Vec::new();
    for item in core_norms.iter() {
        cores_rs.push(core_norm_from_py(item.downcast::<PyDict>()?)?);
    }
    let (scores, witness) = interleave_aligner::score_segment_against_cores(&cues_rs, &seg_norm_rs, &cores_rs, &stem_idf);
    let wit_d = PyDict::new(py);
    for (k, v) in witness {
        wit_d.set_item(k, v)?;
    }
    let tup = PyTuple::new(py, vec![
        scores.into_pyobject(py)?.into_any().unbind(),
        wit_d.into_any().unbind(),
    ])?;
    Ok(tup.into_any().unbind())
}

// ---- translation_aligner ----
#[pyfunction]
fn ta_candidate_word_starts(en_words: Vec<String>) -> HashMap<usize, f64> {
    translation_aligner::candidate_word_starts(&en_words)
}
#[pyfunction]
fn is_skippable_core(core_text: &str) -> bool { translation_aligner::is_skippable_core(core_text) }

#[pyfunction]
fn align_cores_to_formatted_translation(cores: Vec<String>, en_text: &str) -> Vec<String> {
    translation_aligner::align_cores_to_formatted_translation(&cores, en_text)
}

#[pyfunction]
#[pyo3(signature = (cores, en_words, c_start=0, upcoming_cores=None))]
fn align_cores_to_translation_dp(py: Python<'_>, cores: Vec<String>, en_words: Vec<String>, c_start: usize, upcoming_cores: Option<Vec<String>>) -> PyResult<PyObject> {
    let (starts, skips, next_en) = translation_aligner::align_cores_to_translation_dp(&cores, &en_words, c_start, upcoming_cores.as_deref());
    let dict = PyDict::new(py);
    let starts_d = PyDict::new(py);
    for i in 0..cores.len() { let k = (c_start+i).to_string(); let v = *starts.get(&k).unwrap_or(&0); starts_d.set_item(k, v)?; }
    dict.set_item("starts", starts_d)?;
    dict.set_item("skip", skips)?;
    dict.set_item("next_en", next_en)?;
    Ok(dict.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (core_text, en_words, iast_stems=None))]
fn find_core_anchor_hits(
    py: Python<'_>,
    core_text: &str,
    en_words: Vec<String>,
    iast_stems: Option<Vec<(usize, String)>>,
) -> PyResult<PyObject> {
    let info = translation_aligner::find_core_anchor_hits(core_text, &en_words, iast_stems.as_deref());
    let dict = PyDict::new(py);
    dict.set_item("opening_hits", &info.opening_hits)?;
    dict.set_item("opening_set", PySet::new(py, info.opening_set.iter())?)?;
    dict.set_item("hard_num_set", PySet::new(py, info.hard_num_set.iter())?)?;
    dict.set_item("word_hits", &info.word_hits)?;
    dict.set_item("has_quote", info.has_quote)?;
    dict.set_item("is_sruti_citation", info.is_sruti_citation)?;
    dict.set_item("skt_chars", info.skt_chars)?;
    dict.set_item("skippable", info.skippable)?;
    Ok(dict.into_any().unbind())
}

#[pyfunction]
fn iast_slp1_tokens(en_words: Vec<String>) -> Vec<(usize, String)> {
    translation_aligner::iast_slp1_tokens(&en_words)
}

#[pyfunction]
fn local_translation_generate_fn(prompt_text: &str) -> String { translation_aligner::local_translation_generate_fn(prompt_text) }

#[pyfunction]
fn refine_translation_mapping(raw_reply: &str, prompt_text: &str) -> String { translation_aligner::refine_translation_mapping(raw_reply, prompt_text) }

#[pyfunction]
fn parse_translation_matcher_prompt(py: Python<'_>, prompt_text: &str) -> PyResult<PyObject> {
    match translation_aligner::parse_translation_matcher_prompt(prompt_text) {
        None => Ok(py.None()),
        Some((c_start, cores, en_words, upcoming)) => {
            let d = PyDict::new(py);
            d.set_item("c_start", c_start)?;
            d.set_item("cores", cores)?;
            d.set_item("en_words", en_words)?;
            d.set_item("upcoming_cores", upcoming)?;
            Ok(d.into_any().unbind())
        }
    }
}

// ---- cluster_splitter ----
#[pyfunction]
fn split_mula_fine(sa_text: &str) -> Vec<String> { cluster_splitter::split_mula_fine(sa_text) }

#[pyfunction]
#[pyo3(signature = (content, min_block_chars=500, translation_title_pattern=cluster_splitter::DEFAULT_TRANSLATION_TITLE_PATTERN, numbered_commentary_split=true))]
fn resplit_clusters_content(py: Python<'_>, content: &str, min_block_chars: usize, translation_title_pattern: &str, numbered_commentary_split: bool) -> PyResult<PyObject> {
    let (updated, stats) = cluster_splitter::resplit_clusters_content(content, min_block_chars, translation_title_pattern, numbered_commentary_split);
    let d = PyDict::new(py);
    d.set_item("orig_clusters", stats.orig_clusters)?;
    d.set_item("new_clusters", stats.new_clusters)?;
    d.set_item("split_clusters", stats.split_clusters)?;
    let tup = PyTuple::new(py, vec![updated.into_pyobject(py)?.into_any().unbind(), d.into_any().unbind()])?;
    Ok(tup.into_any().unbind())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // guards
    m.add_function(wrap_pyfunction!(strip_llm_wrappers, m)?)?;
    m.add_function(wrap_pyfunction!(mask_protected_blocks, m)?)?;
    m.add_function(wrap_pyfunction!(restore_protected_blocks, m)?)?;
    m.add_function(wrap_pyfunction!(canonical_sandhi_skeleton, m)?)?;
    m.add_function(wrap_pyfunction!(forward_fuse_candidates, m)?)?;
    m.add_function(wrap_pyfunction!(rejoin_merger_violations, m)?)?;
    m.add_function(wrap_pyfunction!(wrap_silent_mutations, m)?)?;
    m.add_function(wrap_pyfunction!(enforce_post_guards, m)?)?;
    // prompts
    m.add_function(wrap_pyfunction!(interleaver_system_prompt, m)?)?;
    m.add_function(wrap_pyfunction!(padapatha_accent_system_prompt, m)?)?;
    m.add_function(wrap_pyfunction!(build_system_prompt, m)?)?;
    // interleave_aligner
    m.add_function(wrap_pyfunction!(align_commentary_segments, m)?)?;
    m.add_function(wrap_pyfunction!(refine_interleave_plan, m)?)?;
    m.add_function(wrap_pyfunction!(ia_clean_sanskrit_surface, m)?)?;
    m.add_function(wrap_pyfunction!(ia_stem_of, m)?)?;
    m.add_function(wrap_pyfunction!(ia_normalize_for_alignment, m)?)?;
    m.add_function(wrap_pyfunction!(ia_iti_candidates_from_match, m)?)?;
    m.add_function(wrap_pyfunction!(ia_extract_segment_cues, m)?)?;
    m.add_function(wrap_pyfunction!(ia_classify_segment_role, m)?)?;
    m.add_function(wrap_pyfunction!(ia_score_segment_against_cores, m)?)?;
    // translation_aligner
    m.add_function(wrap_pyfunction!(ta_candidate_word_starts, m)?)?;
    m.add_function(wrap_pyfunction!(is_skippable_core, m)?)?;
    m.add_function(wrap_pyfunction!(align_cores_to_formatted_translation, m)?)?;
    m.add_function(wrap_pyfunction!(align_cores_to_translation_dp, m)?)?;
    m.add_function(wrap_pyfunction!(find_core_anchor_hits, m)?)?;
    m.add_function(wrap_pyfunction!(iast_slp1_tokens, m)?)?;
    m.add_function(wrap_pyfunction!(local_translation_generate_fn, m)?)?;
    m.add_function(wrap_pyfunction!(refine_translation_mapping, m)?)?;
    m.add_function(wrap_pyfunction!(parse_translation_matcher_prompt, m)?)?;
    // cluster_splitter
    m.add_function(wrap_pyfunction!(split_mula_fine, m)?)?;
    m.add_function(wrap_pyfunction!(resplit_clusters_content, m)?)?;
    m.add("DEFAULT_TRANSLATION_TITLE_PATTERN", cluster_splitter::DEFAULT_TRANSLATION_TITLE_PATTERN)?;
    Ok(())
}
