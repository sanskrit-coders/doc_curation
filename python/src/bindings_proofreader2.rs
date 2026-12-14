use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};
use std::collections::HashMap;

use doc_curation::llm::proofreader::{block_splitter, cross_recension, interleave_helper, block_auditor, accent_helper, text_normalizer};

// ---- block_splitter ----
#[pyfunction]
fn bs_is_genuine_iti(seg: &str) -> bool { block_splitter::is_genuine_iti(seg) }

#[pyfunction]
fn bs_is_speaker_line(seg: &str) -> bool { block_splitter::is_speaker_line(seg) }

#[pyfunction]
fn bs_akshara_count(text: &str) -> usize { block_splitter::akshara_count(text) }

#[pyfunction]
fn bs_split_into_danda_segments(text: &str) -> Vec<String> { block_splitter::split_into_danda_segments(text) }

#[pyfunction]
fn bs_is_prose_formula_seg(seg: &str) -> bool { block_splitter::is_prose_formula_seg(seg) }

#[pyfunction]
fn bs_is_prose_yajus_pair(seg_a: &str, seg_b: &str) -> bool { block_splitter::is_prose_yajus_pair(seg_a, seg_b) }

#[pyfunction]
fn bs_is_metrical_pair(seg_a: &str, seg_b: &str) -> bool { block_splitter::is_metrical_pair_core(seg_a, seg_b) }

#[pyfunction]
fn bs_re_is_metrical(seg_a: &str, seg_b: &str) -> bool { block_splitter::re_is_metrical(seg_a, seg_b) }

#[pyfunction]
fn bs_verse_chain_length(segments: Vec<String>, start: usize) -> usize { block_splitter::verse_chain_length(&segments, start) }

#[pyfunction]
fn bs_split_structural_lines(chunk: &str) -> Vec<(String, String)> { block_splitter::split_structural_lines(chunk) }

#[pyfunction]
#[pyo3(signature = (segments, hyphenated_segs=None, allow_metrical_merge=true))]
fn bs_group_units_merges(
    segments: Vec<String>,
    hyphenated_segs: Option<Vec<Option<String>>>,
    allow_metrical_merge: bool,
) -> (Vec<bool>, Vec<bool>) {
    block_splitter::group_units_merges(&segments, hyphenated_segs.as_deref(), allow_metrical_merge)
}

#[pyfunction]
#[pyo3(signature = (content, *, wrap_sarvash_tikah=true, open_closed_vp=true, strip_pages_from_vp=true, extra_headings=None, speaker_re=None, colophon_re=None, mangala_re=None))]
fn bs_wrap_bare_verse_gaps_to_clusters(
    py: Python<'_>,
    content: &str,
    wrap_sarvash_tikah: bool,
    open_closed_vp: bool,
    strip_pages_from_vp: bool,
    extra_headings: Option<Vec<String>>,
    speaker_re: Option<String>,
    colophon_re: Option<String>,
    mangala_re: Option<String>,
) -> PyResult<PyObject> {
    let mut opts = block_splitter::BareVerseOptions::default();
    opts.wrap_sarvash_tikah = wrap_sarvash_tikah;
    opts.open_closed_vp = open_closed_vp;
    opts.strip_pages_from_vp = strip_pages_from_vp;
    if let Some(eh) = extra_headings { opts.extra_headings = eh; }
    if let Some(sr) = speaker_re { opts.speaker_re = sr; }
    if let Some(cr) = colophon_re { opts.colophon_re = cr; }
    if let Some(mr) = mangala_re { opts.mangala_re = mr; }
    let (out, stats) = block_splitter::wrap_bare_verse_gaps_to_clusters(content, &opts);
    let d = PyDict::new(py);
    d.set_item("vp_opened", stats.vp_opened)?;
    d.set_item("bare_wrapped", stats.bare_wrapped)?;
    d.set_item("balanced", stats.balanced)?;
    d.set_item("vp_closed", stats.vp_closed)?;
    d.set_item("consec_sarvash_tikah", stats.consec_sarvash_tikah)?;
    d.set_item("remaining_bare_danda_lines", stats.remaining_bare_danda_lines)?;
    let tup = PyTuple::new(py, vec![out.into_pyobject(py)?.into_any().unbind(), d.into_any().unbind()])?;
    Ok(tup.into_any().unbind())
}

// ---- cross_recension ----
#[pyfunction]
fn cr_norm_surface_with_map(raw: &str) -> (String, Vec<usize>) { cross_recension::norm_surface_with_map(raw) }

#[pyfunction]
fn cr_clean_m_norm(text: &str) -> String { cross_recension::clean_m_norm(text) }

#[pyfunction]
fn cr_clean_mahidhara_raw(body: &str) -> String { cross_recension::clean_mahidhara_raw(body) }

#[pyfunction]
fn cr_parse_madhyandina_mahidhara_file(py: Python<'_>, md_text: &str) -> PyResult<PyObject> {
    let entries = cross_recension::parse_madhyandina_mahidhara_file(md_text);
    let out = PyList::empty(py);
    for (heading, mula_raw, mula_norm, mahidhara) in entries {
        let d = PyDict::new(py);
        d.set_item("heading", heading)?;
        d.set_item("mula", mula_raw)?;
        d.set_item("mula_norm", mula_norm)?;
        d.set_item("mahidhara", mahidhara)?;
        out.append(d)?;
    }
    Ok(out.into_any().unbind())
}

#[pyfunction]
fn cr_merge_orphan_ref_segments(segs: Vec<String>) -> Vec<String> { cross_recension::merge_orphan_ref_segments(&segs) }

#[pyfunction]
fn cr_segment_mahidhara_commentary(py: Python<'_>, mahidhara_text: &str) -> PyResult<PyObject> {
    let segs = cross_recension::segment_mahidhara_commentary(mahidhara_text);
    let out = PyList::empty(py);
    for s in segs {
        let d = PyDict::new(py);
        d.set_item("role", s.role)?;
        d.set_item("text", s.text)?;
        out.append(d)?;
    }
    Ok(out.into_any().unbind())
}

#[pyfunction]
fn cr_find_viniyoga_split_offsets(py: Python<'_>, mula_text: &str, segmented_mah: &Bound<'_, PyList>) -> PyResult<PyObject> {
    let mut segs: Vec<cross_recension::MahSeg> = Vec::new();
    for item in segmented_mah.iter() {
        let d = item.downcast::<PyDict>()?;
        let role: String = d.get_item("role")?.unwrap().extract()?;
        let text: String = d.get_item("text")?.unwrap().extract()?;
        segs.push(cross_recension::MahSeg { role, text });
    }
    let anchors = cross_recension::find_viniyoga_split_offsets(mula_text, &segs);
    let out = PyList::empty(py);
    for (a,b) in anchors { out.append(PyTuple::new(py, vec![a.into_pyobject(py)?.into_any().unbind(), b.into_pyobject(py)?.into_any().unbind()])?)?; }
    Ok(out.into_any().unbind())
}

#[pyfunction]
fn cr_word_boundary_norm_starts(py: Python<'_>, raw: &str, pos_map: Vec<usize>) -> PyResult<PyObject> {
    let m = cross_recension::word_boundary_norm_starts(raw, &pos_map);
    let d = PyDict::new(py);
    for (k,v) in m { d.set_item(k, v)?; }
    Ok(d.into_any().unbind())
}

fn cand_entries_from_py(items: &Bound<'_, PyList>) -> PyResult<Vec<cross_recension::CandEntry>> {
    let mut out = Vec::with_capacity(items.len());
    for item in items.iter() {
        let d = item.downcast::<PyDict>()?;
        let mula_norm: String = d.get_item("mula_norm")?.map(|v| v.extract()).transpose()?.unwrap_or_default();
        let mahidhara: String = d.get_item("mahidhara")?.map(|v| v.extract()).transpose()?.unwrap_or_default();
        out.push(cross_recension::CandEntry { mula_norm, mahidhara });
    }
    Ok(out)
}

#[pyfunction]
fn cr_canonical_split_chunks(mula_text: &str, raw_offsets: Vec<usize>) -> Vec<String> {
    cross_recension::canonical_split_chunks(mula_text, &raw_offsets)
}

#[pyfunction]
fn cr_select_candidate_madhyandina_chapters(kanva_mulas: Vec<String>, madhyandina_by_chapter: HashMap<i64, Vec<String>>, fallback_num: i64) -> Vec<i64> {
    let mut pairs: Vec<(i64, Vec<String>)> = madhyandina_by_chapter.into_iter().collect();
    pairs.sort_by_key(|(mn, _)| *mn);
    cross_recension::select_candidate_madhyandina_chapters(&kanva_mulas, &pairs, fallback_num)
}

#[pyfunction]
fn cr_best_aligned_similarity(k_norm: &str, m_norm: &str) -> f64 {
    cross_recension::best_aligned_similarity(k_norm, m_norm)
}

#[pyfunction]
#[pyo3(signature = (k_norm, cand_entries, cursor, min_similarity=0.85))]
fn cr_find_best_cand_index(k_norm: &str, cand_entries: &Bound<'_, PyList>, cursor: usize, min_similarity: f64) -> PyResult<(isize, f64)> {
    let cands = cand_entries_from_py(cand_entries)?;
    Ok(cross_recension::find_best_cand_index(k_norm, &cands, cursor, min_similarity))
}

#[pyfunction]
#[pyo3(signature = (mula_txt, cand_entries, anchor_idx, min_similarity=0.85))]
fn cr_detect_split_offsets_for_block(mula_txt: &str, cand_entries: &Bound<'_, PyList>, anchor_idx: isize, min_similarity: f64) -> PyResult<Vec<usize>> {
    let cands = cand_entries_from_py(cand_entries)?;
    Ok(cross_recension::detect_split_offsets_for_block(mula_txt, &cands, anchor_idx, min_similarity))
}

#[pyfunction]
#[pyo3(signature = (refined_mulas, cand_entries, min_similarity=0.85))]
fn cr_align_refined_blocks(refined_mulas: Vec<String>, cand_entries: &Bound<'_, PyList>, min_similarity: f64) -> PyResult<Vec<Option<usize>>> {
    let cands = cand_entries_from_py(cand_entries)?;
    Ok(cross_recension::align_refined_blocks(&refined_mulas, &cands, min_similarity))
}

#[pyfunction]
fn cr_format_cluster(pre: &str, avatarika: Vec<String>, viniyoga: Vec<String>, vp: &str, mula: &str, tika: Vec<String>, post: &str) -> String {
    cross_recension::format_cluster(pre, &avatarika, &viniyoga, vp, mula, &tika, post)
}

// ---- interleave_helper ----
#[pyfunction]
fn ih_split_quote_safe_segments(text: &str) -> Vec<String> { interleave_helper::split_quote_safe_segments(text) }

#[pyfunction]
fn ih_sanitize_details_footnotes(text: &str) -> String { interleave_helper::sanitize_details_footnotes(text) }

#[pyfunction]
fn ih_join_prose_segments(segments: Vec<String>) -> String { interleave_helper::join_prose_segments(&segments) }

#[pyfunction]
#[pyo3(signature = (text, drop_line_pattern=None))]
fn ih_normalize_bhashya_prose_core(text: &str, drop_line_pattern: Option<&str>) -> String {
    interleave_helper::normalize_bhashya_prose_core(text, drop_line_pattern)
}

#[pyfunction]
fn ih_parse_interleave_json(py: Python<'_>, raw_reply: &str, num_cores: usize, num_segments: usize) -> PyResult<PyObject> {
    let (assignments, unmatched_from) = interleave_helper::parse_interleave_json(raw_reply, num_cores, num_segments).map_err(|e| pyo3::exceptions::PyValueError::new_err(e))?;
    let d = PyDict::new(py);
    let arr = PyList::empty(py);
    for (seg,core,role) in assignments {
        let it = PyDict::new(py);
        it.set_item("seg", seg)?; it.set_item("core", core)?; it.set_item("role", role)?;
        arr.append(it)?;
    }
    d.set_item("assignments", arr)?;
    d.set_item("unmatched_from", unmatched_from)?;
    Ok(d.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (author_label, role, *, is_sanskrit_commentary=true, role_labels=None))]
fn ih_summary_for_role(author_label: &str, role: &str, is_sanskrit_commentary: bool, role_labels: Option<HashMap<String,String>>) -> String {
    interleave_helper::summary_for_role(author_label, role, is_sanskrit_commentary, role_labels.as_ref())
}

#[pyfunction]
#[pyo3(signature = (cores, segments, *, upcoming_cores=None, author_label="टीका", is_sarvash_tikah=false, include_hints=true))]
fn ih_format_interleave_prompt(cores: Vec<String>, segments: Vec<String>, upcoming_cores: Option<Vec<String>>, author_label: &str, is_sarvash_tikah: bool, include_hints: bool) -> String {
    interleave_helper::format_interleave_prompt(&cores, &segments, upcoming_cores.as_deref(), author_label, is_sarvash_tikah, include_hints)
}

#[pyfunction]
fn ih_annotate_translation_matcher_prompt(prompt_text: &str) -> String { interleave_helper::annotate_translation_matcher_prompt(prompt_text) }

#[pyfunction]
fn ih_parse_markdown_clusters(py: Python<'_>, md_text: &str) -> PyResult<PyObject> {
    let (preamble, clusters, postamble, mula_bodies) = interleave_helper::parse_markdown_clusters(md_text);
    let cls = PyList::empty(py);
    for cl in clusters {
        let d = PyDict::new(py);
        for (k,v) in cl { d.set_item(k,v)?; }
        cls.append(d)?;
    }
    let t = PyTuple::new(py, vec![
        preamble.into_pyobject(py)?.into_any().unbind(),
        cls.into_any().unbind(),
        postamble.into_pyobject(py)?.into_any().unbind(),
        PyList::new(py, &mula_bodies)?.into_any().unbind(),
    ])?;
    Ok(t.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (assembled_md, placed_segments, *, withheld_blocks=None, is_sarvash_tikah=false))]
fn ih_verify_interleaved_markdown(py: Python<'_>, assembled_md: &str, placed_segments: Vec<String>, withheld_blocks: Option<Vec<String>>, is_sarvash_tikah: bool) -> PyResult<PyObject> {
    let withheld = withheld_blocks.unwrap_or_default();
    let (ok, missing, details_balanced, all_vp_open, sarvash_tikah_clean, no_empty_blocks, no_bold_edge_headings) = interleave_helper::verify_interleaved_markdown(assembled_md, &placed_segments, &withheld, is_sarvash_tikah);
    let d = PyDict::new(py);
    d.set_item("ok", ok)?;
    let miss = PyList::empty(py);
    for (seg, head) in missing { let m=PyDict::new(py); m.set_item("seg",seg)?; m.set_item("head",head)?; miss.append(m)?; }
    d.set_item("missing", miss)?;
    d.set_item("details_balanced", details_balanced)?;
    d.set_item("all_vp_open", all_vp_open)?;
    d.set_item("sarvash_tikah_clean", sarvash_tikah_clean)?;
    d.set_item("no_empty_blocks", no_empty_blocks)?;
    d.set_item("no_bold_edge_headings", no_bold_edge_headings)?;
    Ok(d.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (clusters, segments, parsed_plan, *, author_label="टीका", is_sanskrit_commentary=true, is_sarvash_tikah=false, role_labels=None))]
fn ih_assemble_cluster_blocks(py: Python<'_>, clusters: Vec<HashMap<String,String>>, segments: Vec<String>, parsed_plan: &Bound<'_, PyDict>, author_label: &str, is_sanskrit_commentary: bool, is_sarvash_tikah: bool, role_labels: Option<HashMap<String,String>>) -> PyResult<PyObject> {
    let mut assignments: Vec<(usize,usize,String)> = Vec::new();
    if let Some(arr) = parsed_plan.get_item("assignments")? {
        for item in arr.try_iter()? {
            let item = item?;
            let d = item.downcast::<PyDict>()?;
            let seg: usize = d.get_item("seg")?.unwrap().extract()?;
            let core: usize = d.get_item("core")?.unwrap().extract()?;
            let role: String = d.get_item("role")?.unwrap().extract()?;
            assignments.push((seg,core,role));
        }
    }
    let (assembled, withheld) = interleave_helper::assemble_cluster_blocks(&clusters, &segments, &assignments, author_label, is_sanskrit_commentary, is_sarvash_tikah, role_labels.as_ref())
        .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e))?;
    let t = PyTuple::new(py, vec![assembled.into_pyobject(py)?.into_any().unbind(), PyList::new(py, &withheld)?.into_any().unbind()])?;
    Ok(t.into_any().unbind())
}

// ---- block_auditor ----
#[pyfunction]
fn ba_extract_vipra_mula_pairs(py: Python<'_>, md_text: &str) -> PyResult<PyObject> {
    let pairs = block_auditor::extract_vipra_mula_pairs(md_text);
    let out = PyList::empty(py);
    for (a,b) in pairs { out.append(PyTuple::new(py, vec![a.into_pyobject(py)?.into_any().unbind(), b.into_pyobject(py)?.into_any().unbind()])?)?; }
    Ok(out.into_any().unbind())
}

#[pyfunction]
#[pyo3(signature = (rendered_md, source_md, *, heading_prefix_re=None, strip_source_glosses=true))]
fn ba_check_source_roundtrip(rendered_md: &str, source_md: &str, heading_prefix_re: Option<&str>, strip_source_glosses: bool) -> Option<(usize,usize)> {
    block_auditor::check_source_roundtrip(rendered_md, source_md, heading_prefix_re, strip_source_glosses)
}

#[pyfunction]
#[pyo3(signature = (rendered_md, *, source_md=None, colophon_patterns=None, max_vp_chars=500, max_mula_dandas=6))]
fn ba_audit_vipra_mula_blocks(py: Python<'_>, rendered_md: &str, source_md: Option<&str>, colophon_patterns: Option<Vec<String>>, max_vp_chars: usize, max_mula_dandas: usize) -> PyResult<PyObject> {
    let patterns = colophon_patterns.unwrap_or_else(|| block_auditor::DEFAULT_COLOPHON_PATTERNS.iter().map(|s| s.to_string()).collect());
    let rep = block_auditor::audit_vipra_mula_blocks(rendered_md, source_md, &patterns, max_vp_chars, max_mula_dandas);
    let d = PyDict::new(py);
    d.set_item("total_blocks", rep.total_blocks)?;
    d.set_item("tag_unbalanced", rep.tag_unbalanced)?;
    // validator issues as simple tuples (line,msg)
    let vis = PyList::empty(py);
    for (line, msg) in &rep.validator_issues { let t=PyTuple::new(py, vec![(*line).into_pyobject(py)?.into_any().unbind(), msg.clone().into_pyobject(py)?.into_any().unbind()])?; vis.append(t)?; }
    d.set_item("validator_issues", vis)?;
    let vpi = PyList::empty(py);
    for (bi, errs) in &rep.vp_integrity_issues { let t=PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), PyList::new(py, errs)?.into_any().unbind()])?; vpi.append(t)?; }
    d.set_item("vp_integrity_issues", vpi)?;
    d.set_item("source_diff", rep.source_diff)?;
    let col = PyList::empty(py);
    for (bi,s) in &rep.colophons_inside_blocks { col.append(PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), s.into_pyobject(py)?.into_any().unbind()])?)?; }
    d.set_item("colophons_inside_blocks", col)?;
    let orphan = PyList::empty(py);
    for (bi,s) in &rep.orphan_danda_starts { orphan.append(PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), s.into_pyobject(py)?.into_any().unbind()])?)?; }
    d.set_item("orphan_danda_starts", orphan)?;
    let av = PyList::empty(py);
    for (bi,a,b,s) in &rep.avagraha_diffs { av.append(PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), (*a).into_pyobject(py)?.into_any().unbind(), (*b).into_pyobject(py)?.into_any().unbind(), s.into_pyobject(py)?.into_any().unbind()])?)?; }
    d.set_item("avagraha_diffs", av)?;
    let sk = PyList::empty(py);
    for (bi,a,b) in &rep.skeleton_diffs { sk.append(PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), a.into_pyobject(py)?.into_any().unbind(), b.into_pyobject(py)?.into_any().unbind()])?)?; }
    d.set_item("skeleton_diffs", sk)?;
    let hh = PyList::empty(py);
    for (bi,s) in &rep.halant_hyph_vowels { hh.append(PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), s.into_pyobject(py)?.into_any().unbind()])?)?; }
    d.set_item("halant_hyph_vowels", hh)?;
    let sm = PyList::empty(py);
    for (bi,li,ln,vp) in &rep.short_multiline_vp_lines { sm.append(PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), (*li).into_pyobject(py)?.into_any().unbind(), ln.into_pyobject(py)?.into_any().unbind(), vp.into_pyobject(py)?.into_any().unbind()])?)?; }
    d.set_item("short_multiline_vp_lines", sm)?;
    let gb = PyList::empty(py);
    for (bi,vc,dc,mu) in &rep.giant_blocks { gb.append(PyTuple::new(py, vec![(*bi).into_pyobject(py)?.into_any().unbind(), (*vc).into_pyobject(py)?.into_any().unbind(), (*dc).into_pyobject(py)?.into_any().unbind(), mu.into_pyobject(py)?.into_any().unbind()])?)?; }
    d.set_item("giant_blocks", gb)?;
    d.set_item("ok", rep.ok())?;
    Ok(d.into_any().unbind())
}

// ---- accent_helper ----
#[pyfunction]
#[pyo3(signature = (dict_root=accent_helper::DEFAULT_DICT_ROOT))]
fn ah_padasvara_data_available(dict_root: &str) -> bool { accent_helper::padasvara_data_available(dict_root) }

#[pyfunction]
fn ah_lookup_query(q: &str, dict_root: &str) -> Option<String> { accent_helper::lookup_query(q, dict_root) }

#[pyfunction]
fn ah_stem_fallbacks(clean_tok: &str) -> Vec<String> { accent_helper::stem_fallbacks(clean_tok) }

#[pyfunction]
#[pyo3(signature = (mula_text, dict_root, member_candidates_by_token))]
fn ah_retrieve_accent_candidates_from_members(mula_text: &str, dict_root: &str, member_candidates_by_token: HashMap<String, Vec<String>>) -> Vec<String> {
    accent_helper::retrieve_accent_candidates_from_members(mula_text, dict_root, &member_candidates_by_token)
}

#[pyfunction]
#[pyo3(signature = (mula_text, us_proj, *, commentary_text="", translation_text="", lexicon_hits=None))]
fn ah_format_padapatha_user_prompt(mula_text: &str, us_proj: &str, commentary_text: &str, translation_text: &str, lexicon_hits: Option<Vec<String>>) -> String {
    accent_helper::format_padapatha_user_prompt(mula_text, us_proj, commentary_text, translation_text, lexicon_hits.as_deref().unwrap_or(&[]))
}

#[pyfunction]
fn ah_clear_dict_cache() { accent_helper::clear_dict_cache(); }

// ---- text_normalizer ----
#[pyfunction]
fn tn_extract_detail_title_body_pairs(text: &str) -> Vec<(String, String)> { text_normalizer::extract_detail_title_body_pairs(text) }
#[pyfunction]
fn tn_clean_prastuti_target(text: &str) -> String { text_normalizer::clean_prastuti_target(text) }
#[pyfunction]
fn tn_fuse_across_newline_seam(left_word: &str, right_word: &str) -> Option<String> { text_normalizer::fuse_across_newline_seam(left_word, right_word) }
#[pyfunction]
fn tn_is_verse_block(text: &str) -> bool { text_normalizer::is_verse_block(text) }
#[pyfunction]
fn tn_has_meaningful_prose_clause_breaks(text: &str) -> bool { text_normalizer::has_meaningful_prose_clause_breaks(text) }
#[pyfunction]
fn tn_skeleton_old_side(text: &str) -> String { text_normalizer::skeleton_old_side(text) }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // block_splitter
    m.add_function(wrap_pyfunction!(bs_is_genuine_iti, m)?)?;
    m.add_function(wrap_pyfunction!(bs_is_speaker_line, m)?)?;
    m.add_function(wrap_pyfunction!(bs_akshara_count, m)?)?;
    m.add_function(wrap_pyfunction!(bs_split_into_danda_segments, m)?)?;
    m.add_function(wrap_pyfunction!(bs_is_prose_formula_seg, m)?)?;
    m.add_function(wrap_pyfunction!(bs_is_prose_yajus_pair, m)?)?;
    m.add_function(wrap_pyfunction!(bs_is_metrical_pair, m)?)?;
    m.add_function(wrap_pyfunction!(bs_re_is_metrical, m)?)?;
    m.add_function(wrap_pyfunction!(bs_verse_chain_length, m)?)?;
    m.add_function(wrap_pyfunction!(bs_split_structural_lines, m)?)?;
    m.add_function(wrap_pyfunction!(bs_group_units_merges, m)?)?;
    m.add_function(wrap_pyfunction!(bs_wrap_bare_verse_gaps_to_clusters, m)?)?;
    // cross_recension
    m.add_function(wrap_pyfunction!(cr_norm_surface_with_map, m)?)?;
    m.add_function(wrap_pyfunction!(cr_clean_m_norm, m)?)?;
    m.add_function(wrap_pyfunction!(cr_clean_mahidhara_raw, m)?)?;
    m.add_function(wrap_pyfunction!(cr_parse_madhyandina_mahidhara_file, m)?)?;
    m.add_function(wrap_pyfunction!(cr_merge_orphan_ref_segments, m)?)?;
    m.add_function(wrap_pyfunction!(cr_segment_mahidhara_commentary, m)?)?;
    m.add_function(wrap_pyfunction!(cr_find_viniyoga_split_offsets, m)?)?;
    m.add_function(wrap_pyfunction!(cr_word_boundary_norm_starts, m)?)?;
    m.add_function(wrap_pyfunction!(cr_canonical_split_chunks, m)?)?;
    m.add_function(wrap_pyfunction!(cr_select_candidate_madhyandina_chapters, m)?)?;
    m.add_function(wrap_pyfunction!(cr_best_aligned_similarity, m)?)?;
    m.add_function(wrap_pyfunction!(cr_find_best_cand_index, m)?)?;
    m.add_function(wrap_pyfunction!(cr_detect_split_offsets_for_block, m)?)?;
    m.add_function(wrap_pyfunction!(cr_align_refined_blocks, m)?)?;
    m.add_function(wrap_pyfunction!(cr_format_cluster, m)?)?;
    // interleave_helper
    m.add_function(wrap_pyfunction!(ih_split_quote_safe_segments, m)?)?;
    m.add_function(wrap_pyfunction!(ih_sanitize_details_footnotes, m)?)?;
    m.add_function(wrap_pyfunction!(ih_join_prose_segments, m)?)?;
    m.add_function(wrap_pyfunction!(ih_normalize_bhashya_prose_core, m)?)?;
    m.add_function(wrap_pyfunction!(ih_parse_interleave_json, m)?)?;
    m.add_function(wrap_pyfunction!(ih_summary_for_role, m)?)?;
    m.add_function(wrap_pyfunction!(ih_format_interleave_prompt, m)?)?;
    m.add_function(wrap_pyfunction!(ih_annotate_translation_matcher_prompt, m)?)?;
    m.add_function(wrap_pyfunction!(ih_parse_markdown_clusters, m)?)?;
    m.add_function(wrap_pyfunction!(ih_verify_interleaved_markdown, m)?)?;
    m.add_function(wrap_pyfunction!(ih_assemble_cluster_blocks, m)?)?;
    // block_auditor
    m.add_function(wrap_pyfunction!(ba_extract_vipra_mula_pairs, m)?)?;
    m.add_function(wrap_pyfunction!(ba_check_source_roundtrip, m)?)?;
    m.add_function(wrap_pyfunction!(ba_audit_vipra_mula_blocks, m)?)?;
    // accent_helper
    m.add_function(wrap_pyfunction!(ah_padasvara_data_available, m)?)?;
    m.add_function(wrap_pyfunction!(ah_lookup_query, m)?)?;
    m.add_function(wrap_pyfunction!(ah_stem_fallbacks, m)?)?;
    m.add_function(wrap_pyfunction!(ah_retrieve_accent_candidates_from_members, m)?)?;
    m.add_function(wrap_pyfunction!(ah_format_padapatha_user_prompt, m)?)?;
    m.add_function(wrap_pyfunction!(ah_clear_dict_cache, m)?)?;
    // text_normalizer
    m.add_function(wrap_pyfunction!(tn_extract_detail_title_body_pairs, m)?)?;
    m.add_function(wrap_pyfunction!(tn_clean_prastuti_target, m)?)?;
    m.add_function(wrap_pyfunction!(tn_fuse_across_newline_seam, m)?)?;
    m.add_function(wrap_pyfunction!(tn_is_verse_block, m)?)?;
    m.add_function(wrap_pyfunction!(tn_has_meaningful_prose_clause_breaks, m)?)?;
    m.add_function(wrap_pyfunction!(tn_skeleton_old_side, m)?)?;
    Ok(())
}
