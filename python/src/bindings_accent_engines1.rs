use std::collections::HashSet;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use doc_curation::sanskrit::accent::{reconciler as rec, validator as val};

fn to_pyerr(msg: impl std::fmt::Display) -> PyErr { PyValueError::new_err(msg.to_string()) }

fn item_to_py(py: Python<'_>, it: &rec::PadapathaItem) -> PyResult<PyObject> {
    // Return a simple namespace-like object via dict? Easier return tuple/dict; but Python code expects attribute access.
    // We'll return a PyObject using a small inline class.
    let d = PyDict::new(py);
    d.set_item("ar", &it.ar)?;
    d.set_item("ref", &it.r#ref)?;
    d.set_item("prov", &it.prov)?;
    d.set_item("vyat", it.vyat)?;
    d.set_item("solid", it.solid)?;
    // also provide attribute access by making a simple object
    let types = py.import("types")?;
    let obj = types.getattr("SimpleNamespace")?.call((), Some(&d))?;
    Ok(obj.into())
}

fn py_to_item(obj: &Bound<'_, PyAny>) -> PyResult<rec::PadapathaItem> {
    Ok(rec::PadapathaItem {
        ar: obj.getattr("ar")?.extract()?,
        r#ref: obj.getattr("ref")?.extract()?,
        prov: obj.getattr("prov")?.extract()?,
        vyat: obj.getattr("vyat")?.extract()?,
        solid: obj.getattr("solid")?.extract()?,
    })
}

fn items_from_py(obj: &Bound<'_, PyAny>) -> PyResult<Vec<rec::PadapathaItem>> {
    let mut out = Vec::new();
    for it in obj.try_iter()? {
        out.push(py_to_item(&it?)?);
    }
    Ok(out)
}

// ---- reconciler ----

#[pyfunction]
fn rec_clean_vs_summary(title: &str) -> String { rec::clean_vs_summary(title) }

#[pyfunction]
fn rec_has_us_accents(text: &str) -> bool { rec::has_us_accents(text) }

#[pyfunction]
fn rec_sanitize_us_accents(text: &str) -> String { rec::sanitize_us_accents(text) }

#[pyfunction]
fn rec_bare_devanagari(text: &str) -> String { rec::bare_devanagari(text) }

#[pyfunction]
fn rec_syllables_with_marks(text: &str) -> (Vec<(String,String)>, Vec<String>) { rec::syllables_with_marks(text) }

#[pyfunction]
fn rec_apply_marks_to_token(tok: &str, new_marks: Vec<String>) -> PyResult<String> {
    rec::apply_marks_to_token(tok, &new_marks).map_err(to_pyerr)
}

#[pyfunction]
fn rec_is_solid_provenance(prov: &str) -> bool { rec::is_solid_provenance(prov) }

#[pyfunction]
fn rec_get_inherited_padapatha_source(pp_body: &str) -> Option<String> { rec::get_inherited_padapatha_source(pp_body) }

#[pyfunction]
fn rec_split_padapatha_line_comment(line: &str) -> (String,String) { rec::split_padapatha_line_comment(line) }

#[pyfunction]
fn rec_parse_padapatha_header(header: &str) -> (Option<String>, i32, Option<i32>) { rec::parse_padapatha_header(header) }

#[pyfunction]
fn rec_parse_padapatha_items(py: Python<'_>, pp_body: &str) -> PyResult<Vec<PyObject>> {
    rec::parse_padapatha_items(pp_body).iter().map(|it| item_to_py(py, it)).collect()
}

#[pyfunction]
#[pyo3(signature = (n_vyat, p_total, shAkha_label=None))]
fn rec_format_padapatha_summary(n_vyat: i32, p_total: i32, shAkha_label: Option<&str>) -> String {
    rec::format_padapatha_summary(n_vyat, p_total, shAkha_label)
}

#[pyfunction]
#[pyo3(signature = (orig_summary, n_vyat, p_total, mula_has_accents=true))]
fn rec_format_filled_vp_summary(orig_summary: &str, n_vyat: i32, p_total: i32, mula_has_accents: bool) -> String {
    rec::format_filled_vp_summary(orig_summary, n_vyat, p_total, mula_has_accents)
}

#[pyfunction]
fn rec_format_suggested_vp_summary(orig_summary: &str, n_vyat: i32, p_total: i32) -> String {
    rec::format_suggested_vp_summary(orig_summary, n_vyat, p_total)
}

#[pyfunction]
#[pyo3(signature = (vp_body, items, extra_invalid_olds=None))]
fn rec_unwrap_stale_suggestions(py: Python<'_>, vp_body: &str, items: &Bound<'_, PyAny>, extra_invalid_olds: Option<Vec<String>>) -> PyResult<(String, Vec<String>)> {
    let items = items_from_py(items)?;
    let extra: HashSet<String> = extra_invalid_olds.unwrap_or_default().into_iter().collect();
    Ok(rec::unwrap_stale_suggestions(vp_body, &items, &extra))
}

#[pyfunction]
fn rec_normalize_vp_bolding_splits(vp_text: &str) -> (String, Vec<String>) { rec::normalize_vp_bolding_splits(vp_text) }

#[pyfunction]
#[pyo3(signature = (vp_body, items, extra_invalid_olds=None, allow_8_2_6_ekadesha_svarita=false, prefer_8_2_6_svarita=false))]
fn rec_reconcile_vp_suggestions(py: Python<'_>, vp_body: &str, items: &Bound<'_, PyAny>, extra_invalid_olds: Option<Vec<String>>, allow_8_2_6_ekadesha_svarita: bool, prefer_8_2_6_svarita: bool) -> PyResult<(String, Vec<String>)> {
    let items = items_from_py(items)?;
    let extra: HashSet<String> = extra_invalid_olds.unwrap_or_default().into_iter().collect();
    Ok(rec::reconcile_vp_suggestions(vp_body, &items, &extra, allow_8_2_6_ekadesha_svarita, prefer_8_2_6_svarita))
}

#[pyfunction]
#[pyo3(signature = (vp_body, items, allow_8_2_6_ekadesha_svarita=false, prefer_8_2_6_svarita=false))]
fn rec_fill_vp_accents_from_padapatha(py: Python<'_>, vp_body: &str, items: &Bound<'_, PyAny>, allow_8_2_6_ekadesha_svarita: bool, prefer_8_2_6_svarita: bool) -> PyResult<(String, Vec<(String, usize)>)> {
    let items = items_from_py(items)?;
    Ok(rec::fill_vp_accents_from_padapatha(vp_body, &items, allow_8_2_6_ekadesha_svarita, prefer_8_2_6_svarita))
}

#[pyfunction]
fn rec_find_js_include_spans(markdown_text: &str) -> Vec<(usize, usize)> { rec::find_js_include_spans(markdown_text) }

#[pyfunction]
fn rec_extract_vp_pieces(py: Python<'_>, vp_work: &str) -> PyResult<Vec<PyObject>> {
    let pieces = rec::extract_vp_pieces(vp_work);
    let mut out = Vec::with_capacity(pieces.len());
    let byte_to_char = |b: usize| vp_work[..b].chars().count();
    for pc in pieces {
        let d = PyDict::new(py);
        d.set_item("start", byte_to_char(pc.start))?;
        d.set_item("end", byte_to_char(pc.end))?;
        d.set_item("old", &pc.old)?;
        d.set_item("new", &pc.new)?;
        d.set_item("is_sug", pc.is_sug)?;
        d.set_item("bold", pc.bold)?;
        d.set_item("keys", &pc.keys)?;
        d.set_item("old_mks", &pc.old_mks)?;
        d.set_item("new_mks", &pc.new_mks)?;
        let av_set = pyo3::types::PySet::new(py, pc.avagraha_after.iter())?;
        d.set_item("avagraha_after", av_set)?;
        d.set_item("ends_semi", pc.ends_semi)?;
        d.set_item("prev_yan_onset", pc.prev_yan_onset.as_deref())?;
        d.set_item("prev_ends_semi", pc.prev_ends_semi)?;
        out.push(d.into());
    }
    Ok(out)
}

#[pyfunction]
#[pyo3(signature = (vp_work, pp_keys, pp_meta, member_starts=None))]
fn rec_map_pp_to_vp_syllables(
    vp_work: &str,
    pp_keys: Vec<(String, String)>,
    pp_meta: Vec<(usize, usize)>,
    member_starts: Option<Vec<usize>>,
) -> Vec<Vec<Vec<Vec<usize>>>> {
    let vp_pieces = rec::extract_vp_pieces(vp_work);
    let mut vp_keys: Vec<(String, String)> = Vec::new();
    let mut vp_meta: Vec<(usize, usize)> = Vec::new();
    for (pi, pc) in vp_pieces.iter().enumerate() {
        for (vsi, kv) in pc.keys.iter().enumerate() {
            vp_keys.push(kv.clone());
            vp_meta.push((pi, vsi));
        }
    }
    let mstarts: HashSet<usize> = member_starts.unwrap_or_default().into_iter().collect();
    rec::map_pp_to_vp_syllables(vp_work, &vp_pieces, &pp_keys, &pp_meta, &vp_keys, &vp_meta, &mstarts)
}

#[pyfunction]
fn rec_flatten_pp_syllables(items: &Bound<'_, PyAny>) -> PyResult<(Vec<(String, String)>, Vec<(usize, usize)>, Vec<String>, Vec<String>)> {
    let items = items_from_py(items)?;
    Ok(rec::flatten_pp_syllables(&items))
}

#[pyfunction]
fn rec_pp_member_starts(items: &Bound<'_, PyAny>) -> PyResult<Vec<usize>> {
    let items = items_from_py(items)?;
    Ok(rec::pp_member_starts(&items).into_iter().collect())
}

#[pyfunction]
#[pyo3(signature = (pp_refs, pp_keys, pc, vsi, s1, s2, next_starts_av, allow_8_2_6_ekadesha_svarita=false, prefer_8_2_6_svarita=false, is_padadi_s2=true, extra_prev=None))]
fn rec_merged_valid_marks(
    pp_refs: Vec<String>,
    pp_keys: Vec<(String, String)>,
    pc: &Bound<'_, PyDict>,
    vsi: usize,
    s1: usize,
    s2: usize,
    next_starts_av: bool,
    allow_8_2_6_ekadesha_svarita: bool,
    prefer_8_2_6_svarita: bool,
    is_padadi_s2: bool,
    extra_prev: Option<Vec<usize>>,
) -> PyResult<(Vec<String>, String)> {
    let keys: Vec<(String, String)> = pc.get_item("keys")?.ok_or_else(|| to_pyerr("missing keys"))?.extract()?;
    let old: String = pc.get_item("old")?.map(|v| v.extract().unwrap_or_default()).unwrap_or_default();
    let new: String = pc.get_item("new")?.map(|v| v.extract().unwrap_or_default()).unwrap_or_default();
    let avagraha_after: HashSet<usize> = match pc.get_item("avagraha_after")? {
        Some(v) => v.try_iter()?.map(|x| x?.extract::<usize>()).collect::<PyResult<HashSet<usize>>>()?,
        None => HashSet::new(),
    };
    let prev_yan_onset: Option<String> = match pc.get_item("prev_yan_onset")? {
        Some(v) if !v.is_none() => Some(v.extract()?),
        _ => None,
    };
    let prev_ends_semi: bool = pc.get_item("prev_ends_semi")?.map(|v| v.extract().unwrap_or(false)).unwrap_or(false);
    let vp_pc = rec::VpPiece {
        start: 0,
        end: 0,
        old,
        new,
        is_sug: false,
        bold: false,
        keys,
        old_mks: Vec::new(),
        new_mks: Vec::new(),
        avagraha_after,
        ends_semi: false,
        prev_yan_onset,
        prev_ends_semi,
    };
    let extra = extra_prev.unwrap_or_default();
    let (set, pref) = rec::merged_valid_marks(
        &pp_refs,
        &pp_keys,
        &vp_pc,
        vsi,
        s1,
        s2,
        next_starts_av,
        allow_8_2_6_ekadesha_svarita,
        prefer_8_2_6_svarita,
        is_padadi_s2,
        &extra,
    );
    Ok((set.into_iter().collect(), pref))
}

// ---- validator ----

fn issue_to_py(py: Python<'_>, iss: &val::AccentValidationIssue) -> PyResult<PyObject> {
    let d = PyDict::new(py);
    d.set_item("kind", &iss.kind)?;
    d.set_item("message", &iss.message)?;
    d.set_item("line", &iss.line)?;
    let types = py.import("types")?;
    let obj = types.getattr("SimpleNamespace")?.call((), Some(&d))?;
    Ok(obj.into())
}

#[pyfunction]
fn val_check_padapatha_header(py: Python<'_>, header: &str, pp_body: &str) -> PyResult<Option<PyObject>> {
    match val::check_padapatha_header(header, pp_body) {
        Some(i) => Ok(Some(issue_to_py(py, &i)?)),
        None => Ok(None),
    }
}

#[pyfunction]
fn val_find_virama_matra_glitches(pp_lines: Vec<String>) -> Vec<String> { val::find_virama_matra_glitches(&pp_lines) }
#[pyfunction]
fn val_find_false_post_udatta_svarita_arrows(pp_lines: Vec<String>, mula_clean: &str) -> Vec<String> { val::find_false_post_udatta_svarita_arrows(&pp_lines, mula_clean) }
#[pyfunction]
#[pyo3(signature = (pp_lines, mula_clean, verified_prakrtibhava_pairs=None))]
fn val_find_unexplained_aa_hiatuses(pp_lines: Vec<String>, mula_clean: &str, verified_prakrtibhava_pairs: Option<Vec<(String,String)>>) -> Vec<(String,String,String)> {
    let set = verified_prakrtibhava_pairs.map(|v| v.into_iter().collect::<HashSet<_>>());
    val::find_unexplained_aa_hiatuses(&pp_lines, mula_clean, set.as_ref())
}
#[pyfunction]
fn val_find_unresolved_question_arrows(pp_lines: Vec<String>) -> Vec<String> { val::find_unresolved_question_arrows(&pp_lines) }
#[pyfunction]
fn val_find_forbidden_accent_sources(pp_lines: Vec<String>) -> Vec<String> { val::find_forbidden_accent_sources(&pp_lines) }
#[pyfunction]
fn val_find_malformed_arrows(pp_lines: Vec<String>) -> Vec<String> { val::find_malformed_arrows(&pp_lines) }
#[pyfunction]
fn val_find_bad_gati_kta_purvapadas(pp_lines: Vec<String>) -> Vec<String> { val::find_bad_gati_kta_purvapadas(&pp_lines) }
#[pyfunction]
#[pyo3(signature = (pp_lines, mula_clean=""))]
fn val_find_false_nighata_arrows(pp_lines: Vec<String>, mula_clean: &str) -> Vec<String> { val::find_false_nighata_arrows(&pp_lines, mula_clean) }
#[pyfunction]
#[pyo3(signature = (pp_lines, allow_bare_inherited=false))]
fn val_find_unlicensed_unaccented_padas(pp_lines: Vec<String>, allow_bare_inherited: bool) -> Vec<String> { val::find_unlicensed_unaccented_padas(&pp_lines, allow_bare_inherited) }
#[pyfunction]
#[pyo3(signature = (pp_lines, forbid_compound_upasarga_tinanta=false, vidyut_simplex_checker=None))]
fn val_find_unsplit_upasarga_tinantas(py: Python<'_>, pp_lines: Vec<String>, forbid_compound_upasarga_tinanta: bool, vidyut_simplex_checker: Option<PyObject>) -> PyResult<Vec<String>> {
    if let Some(cb) = vidyut_simplex_checker {
        let checker = |bare: &str| -> bool {
            Python::with_gil(|py| cb.call1(py, (bare,)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false))
        };
        Ok(val::find_unsplit_upasarga_tinantas(&pp_lines, forbid_compound_upasarga_tinanta, Some(&checker)))
    } else {
        Ok(val::find_unsplit_upasarga_tinantas(&pp_lines, forbid_compound_upasarga_tinanta, None))
    }
}
#[pyfunction]
fn val_find_multi_udatta_padas(pp_lines: Vec<String>) -> Vec<String> { val::find_multi_udatta_padas(&pp_lines) }
#[pyfunction]
#[pyo3(signature = (pp_lines, mula_clean=""))]
fn val_find_suspect_homograph_accents(pp_lines: Vec<String>, mula_clean: &str) -> Vec<String> { val::find_suspect_homograph_accents(&pp_lines, mula_clean) }
#[pyfunction]
#[pyo3(signature = (pp_lines, nominal_homograph_checker=None))]
fn val_find_tinanta_sutra_on_non_tinanta(pp_lines: Vec<String>, nominal_homograph_checker: Option<PyObject>) -> PyResult<Vec<String>> {
    if let Some(cb) = nominal_homograph_checker {
        let checker = |bare: &str, r: &str, prov: &str, prev: &str| -> bool {
            Python::with_gil(|py| cb.call1(py, (bare, r, prov, prev)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false))
        };
        Ok(val::find_tinanta_sutra_on_non_tinanta(&pp_lines, Some(&checker)))
    } else {
        Ok(val::find_tinanta_sutra_on_non_tinanta(&pp_lines, None))
    }
}
#[pyfunction]
fn val_find_missing_aa_upasarga_splits(pp_lines: Vec<String>) -> Vec<String> { val::find_missing_aa_upasarga_splits(&pp_lines) }
#[pyfunction]
#[pyo3(signature = (pp_lines, mula_clean=""))]
fn val_find_fake_sandhi_svara_arrows(pp_lines: Vec<String>, mula_clean: &str) -> Vec<String> {
    val::find_fake_sandhi_svara_arrows(&pp_lines, mula_clean)
}
#[pyfunction]
fn val_find_uncounted_corpus_tags(pp_lines: Vec<String>) -> Vec<String> { val::find_uncounted_corpus_tags(&pp_lines) }
#[pyfunction]
fn val_find_invalid_or_rubberstamp_provenance(pp_lines: Vec<String>) -> Vec<String> { val::find_invalid_or_rubberstamp_provenance(&pp_lines) }
#[pyfunction]
#[pyo3(signature = (pp_lines, available_commentators=None))]
fn val_find_missing_commentator_attributions(pp_lines: Vec<String>, available_commentators: Option<Vec<String>>) -> Vec<String> {
    let set: std::collections::HashSet<String> = available_commentators.unwrap_or_default().into_iter().collect();
    val::find_missing_commentator_attributions(&pp_lines, &set)
}
#[pyfunction]
fn val_find_vp_integrity_issues(vp_body: &str) -> Vec<String> { val::find_vp_integrity_issues(vp_body) }

#[pyfunction]
#[pyo3(signature = (header, pp_body, mula_body="", vp_body="", *, verified_prakrtibhava_pairs=None, check_hiatus=true, check_zero_accent=true, check_unresolved_arrows=true, check_upasarga_tinanta=true, forbid_compound_upasarga_tinanta=false, forbid_zero_abbreviation=true, forbid_dubious_sources=true, forbid_uncounted_corpus_tags=true, forbid_rubberstamp_provenance=true, check_nighata_arrows=true, check_gati_kta=true, check_homographs=true, check_fake_sandhi_arrows=true, vidyut_simplex_checker=None, nominal_homograph_checker=None))]
fn val_validate_padapatha_block(py: Python<'_>, header: &str, pp_body: &str, mula_body: &str, vp_body: &str, verified_prakrtibhava_pairs: Option<Vec<(String,String)>>, check_hiatus: bool, check_zero_accent: bool, check_unresolved_arrows: bool, check_upasarga_tinanta: bool, forbid_compound_upasarga_tinanta: bool, forbid_zero_abbreviation: bool, forbid_dubious_sources: bool, forbid_uncounted_corpus_tags: bool, forbid_rubberstamp_provenance: bool, check_nighata_arrows: bool, check_gati_kta: bool, check_homographs: bool, check_fake_sandhi_arrows: bool, vidyut_simplex_checker: Option<PyObject>, nominal_homograph_checker: Option<PyObject>) -> PyResult<Vec<PyObject>> {
    let vpairs: Option<HashSet<(String,String)>> = verified_prakrtibhava_pairs.map(|v| v.into_iter().collect());
    let vcb = vidyut_simplex_checker;
    let ncb = nominal_homograph_checker;
    let issues = if vcb.is_some() || ncb.is_some() {
        let v_checker = |bare: &str| -> bool {
            if let Some(ref cb) = vcb { Python::with_gil(|py| cb.call1(py, (bare,)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false)) } else { false }
        };
        let n_checker = |bare: &str, r: &str, prov: &str, prev: &str| -> bool {
            if let Some(ref cb) = ncb { Python::with_gil(|py| cb.call1(py, (bare,r,prov,prev)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false)) } else { false }
        };
        val::validate_padapatha_block(header, pp_body, mula_body, vp_body, vpairs.as_ref(), check_hiatus, check_zero_accent, check_unresolved_arrows, check_upasarga_tinanta, forbid_compound_upasarga_tinanta, forbid_zero_abbreviation, forbid_dubious_sources, forbid_uncounted_corpus_tags, forbid_rubberstamp_provenance, check_nighata_arrows, check_gati_kta, check_homographs, check_fake_sandhi_arrows, if vcb.is_some(){Some(&v_checker as &dyn Fn(&str)->bool)} else {None}, if ncb.is_some(){Some(&n_checker as &dyn Fn(&str,&str,&str,&str)->bool)} else {None})
    } else {
        val::validate_padapatha_block(header, pp_body, mula_body, vp_body, vpairs.as_ref(), check_hiatus, check_zero_accent, check_unresolved_arrows, check_upasarga_tinanta, forbid_compound_upasarga_tinanta, forbid_zero_abbreviation, forbid_dubious_sources, forbid_uncounted_corpus_tags, forbid_rubberstamp_provenance, check_nighata_arrows, check_gati_kta, check_homographs, check_fake_sandhi_arrows, None, None)
    };
    issues.iter().map(|i| issue_to_py(py, i)).collect()
}

#[pyfunction]
#[pyo3(signature = (markdown_text, *, verified_prakrtibhava_pairs=None, check_html_balance=true, check_hiatus=true, check_vp=true, forbid_compound_upasarga_tinanta=None, forbid_zero_abbreviation=None, forbid_uncounted_corpus_tags=None, forbid_rubberstamp_provenance=true, check_fake_sandhi_arrows=None, vidyut_simplex_checker=None, nominal_homograph_checker=None))]
fn val_validate_accented_markdown(py: Python<'_>, markdown_text: &str, verified_prakrtibhava_pairs: Option<Vec<(String,String)>>, check_html_balance: bool, check_hiatus: bool, check_vp: bool, forbid_compound_upasarga_tinanta: Option<bool>, forbid_zero_abbreviation: Option<bool>, forbid_uncounted_corpus_tags: Option<bool>, forbid_rubberstamp_provenance: bool, check_fake_sandhi_arrows: Option<bool>, vidyut_simplex_checker: Option<PyObject>, nominal_homograph_checker: Option<PyObject>) -> PyResult<Vec<PyObject>> {
    let vpairs: Option<HashSet<(String,String)>> = verified_prakrtibhava_pairs.map(|v| v.into_iter().collect());
    let vcb = vidyut_simplex_checker; let ncb = nominal_homograph_checker;
    let v_checker = |bare: &str| -> bool { if let Some(ref cb)=vcb { Python::with_gil(|py| cb.call1(py,(bare,)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false)) } else { false } };
    let n_checker = |bare: &str, r: &str, prov: &str, prev: &str| -> bool { if let Some(ref cb)=ncb { Python::with_gil(|py| cb.call1(py,(bare,r,prov,prev)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false)) } else { false } };
    let issues = val::validate_accented_markdown(markdown_text, vpairs.as_ref(), check_html_balance, check_hiatus, check_vp, forbid_compound_upasarga_tinanta, forbid_zero_abbreviation, forbid_uncounted_corpus_tags, forbid_rubberstamp_provenance, check_fake_sandhi_arrows, if vcb.is_some(){Some(&v_checker as &dyn Fn(&str)->bool)} else {None}, if ncb.is_some(){Some(&n_checker as &dyn Fn(&str,&str,&str,&str)->bool)} else {None});
    issues.iter().map(|i| issue_to_py(py, i)).collect()
}

#[pyfunction]
#[pyo3(signature = (vprastuti_text, tiikaa_text, *, verified_prakrtibhava_pairs=None, check_html_balance=true, check_hiatus=true, forbid_zero_abbreviation=None, forbid_uncounted_corpus_tags=true, forbid_rubberstamp_provenance=true, check_fake_sandhi_arrows=None, vidyut_simplex_checker=None, nominal_homograph_checker=None))]
fn val_validate_paired_vp_and_tk(py: Python<'_>, vprastuti_text: &str, tiikaa_text: &str, verified_prakrtibhava_pairs: Option<Vec<(String,String)>>, check_html_balance: bool, check_hiatus: bool, forbid_zero_abbreviation: Option<bool>, forbid_uncounted_corpus_tags: bool, forbid_rubberstamp_provenance: bool, check_fake_sandhi_arrows: Option<bool>, vidyut_simplex_checker: Option<PyObject>, nominal_homograph_checker: Option<PyObject>) -> PyResult<Vec<PyObject>> {
    let vpairs: Option<HashSet<(String,String)>> = verified_prakrtibhava_pairs.map(|v| v.into_iter().collect());
    let vcb = vidyut_simplex_checker; let ncb = nominal_homograph_checker;
    let v_checker = |bare: &str| -> bool { if let Some(ref cb)=vcb { Python::with_gil(|py| cb.call1(py,(bare,)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false)) } else { false } };
    let n_checker = |bare: &str, r: &str, prov: &str, prev: &str| -> bool { if let Some(ref cb)=ncb { Python::with_gil(|py| cb.call1(py,(bare,r,prov,prev)).and_then(|v| v.extract::<bool>(py)).unwrap_or(false)) } else { false } };
    let issues = val::validate_paired_vp_and_tk(vprastuti_text, tiikaa_text, vpairs.as_ref(), check_html_balance, check_hiatus, forbid_zero_abbreviation, forbid_uncounted_corpus_tags, forbid_rubberstamp_provenance, check_fake_sandhi_arrows, if vcb.is_some(){Some(&v_checker as &dyn Fn(&str)->bool)} else {None}, if ncb.is_some(){Some(&n_checker as &dyn Fn(&str,&str,&str,&str)->bool)} else {None});
    issues.iter().map(|i| issue_to_py(py, i)).collect()
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // reconciler
    m.add_function(wrap_pyfunction!(rec_clean_vs_summary, m)?)?;
    m.add_function(wrap_pyfunction!(rec_has_us_accents, m)?)?;
    m.add_function(wrap_pyfunction!(rec_sanitize_us_accents, m)?)?;
    m.add_function(wrap_pyfunction!(rec_bare_devanagari, m)?)?;
    m.add_function(wrap_pyfunction!(rec_syllables_with_marks, m)?)?;
    m.add_function(wrap_pyfunction!(rec_apply_marks_to_token, m)?)?;
    m.add_function(wrap_pyfunction!(rec_is_solid_provenance, m)?)?;
    m.add_function(wrap_pyfunction!(rec_get_inherited_padapatha_source, m)?)?;
    m.add_function(wrap_pyfunction!(rec_split_padapatha_line_comment, m)?)?;
    m.add_function(wrap_pyfunction!(rec_parse_padapatha_header, m)?)?;
    m.add_function(wrap_pyfunction!(rec_parse_padapatha_items, m)?)?;
    m.add_function(wrap_pyfunction!(rec_format_padapatha_summary, m)?)?;
    m.add_function(wrap_pyfunction!(rec_format_filled_vp_summary, m)?)?;
    m.add_function(wrap_pyfunction!(rec_format_suggested_vp_summary, m)?)?;
    m.add_function(wrap_pyfunction!(rec_unwrap_stale_suggestions, m)?)?;
    m.add_function(wrap_pyfunction!(rec_normalize_vp_bolding_splits, m)?)?;
    m.add_function(wrap_pyfunction!(rec_reconcile_vp_suggestions, m)?)?;
    m.add_function(wrap_pyfunction!(rec_fill_vp_accents_from_padapatha, m)?)?;
    m.add_function(wrap_pyfunction!(rec_find_js_include_spans, m)?)?;
    m.add_function(wrap_pyfunction!(rec_extract_vp_pieces, m)?)?;
    m.add_function(wrap_pyfunction!(rec_map_pp_to_vp_syllables, m)?)?;
    m.add_function(wrap_pyfunction!(rec_flatten_pp_syllables, m)?)?;
    m.add_function(wrap_pyfunction!(rec_pp_member_starts, m)?)?;
    m.add_function(wrap_pyfunction!(rec_merged_valid_marks, m)?)?;
    // validator
    m.add_function(wrap_pyfunction!(val_check_padapatha_header, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_virama_matra_glitches, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_false_post_udatta_svarita_arrows, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_unexplained_aa_hiatuses, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_unresolved_question_arrows, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_forbidden_accent_sources, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_malformed_arrows, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_bad_gati_kta_purvapadas, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_false_nighata_arrows, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_unlicensed_unaccented_padas, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_unsplit_upasarga_tinantas, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_multi_udatta_padas, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_suspect_homograph_accents, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_tinanta_sutra_on_non_tinanta, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_missing_aa_upasarga_splits, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_fake_sandhi_svara_arrows, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_uncounted_corpus_tags, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_invalid_or_rubberstamp_provenance, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_missing_commentator_attributions, m)?)?;
    m.add_function(wrap_pyfunction!(val_find_vp_integrity_issues, m)?)?;
    m.add_function(wrap_pyfunction!(val_validate_padapatha_block, m)?)?;
    m.add_function(wrap_pyfunction!(val_validate_accented_markdown, m)?)?;
    m.add_function(wrap_pyfunction!(val_validate_paired_vp_and_tk, m)?)?;
    Ok(())
}
