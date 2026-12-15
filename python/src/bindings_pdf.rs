use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};

use doc_curation::pdf;

fn to_pyerr(e: impl std::fmt::Display) -> PyErr {
  PyValueError::new_err(e.to_string())
}

#[pyfunction]
fn pdf_drive_ocr_clean_drive_ocr_markdown_pure(
  text: &str,
  watermark_substrings: Vec<String>,
  strip_bold_italic: bool,
) -> String {
  pdf::drive_ocr::clean_drive_ocr_markdown_pure(text, &watermark_substrings, strip_bold_italic)
}

#[pyfunction]
fn pdf_drive_ocr_clean_drive_ocr_markdown(
  text: &str,
  transliterate_tamil: bool,
  transliterate_telugu: bool,
  watermark_substrings: Vec<String>,
  strip_bold_italic: bool,
) -> String {
  pdf::drive_ocr::clean_drive_ocr_markdown(
    text,
    transliterate_tamil,
    transliterate_telugu,
    &watermark_substrings,
    strip_bold_italic,
  )
}

#[pyfunction]
fn pdf_drive_viewonly_extract_file_id(share_url_or_id: &str) -> PyResult<String> {
  pdf::drive_viewonly::extract_file_id(share_url_or_id).map_err(to_pyerr)
}

#[pyfunction]
fn pdf_compressor_is_likely_monochrome_from_stats(
  max_channel_diff_std: f64,
  spread_p95: f64,
  max_channel_diff_std_limit: f64,
  max_spread_p95_limit: f64,
) -> bool {
  pdf::compressor::is_likely_monochrome_from_stats(max_channel_diff_std, spread_p95, max_channel_diff_std_limit, max_spread_p95_limit)
}

fn detector_check_len(pixels: &[u8], height: usize, width: usize) -> PyResult<()> {
  if pixels.len() < height * width {
    return Err(PyValueError::new_err("pixel buffer smaller than height*width"));
  }
  Ok(())
}

#[pyfunction]
#[pyo3(signature = (pixels, height, width, min_half_content=0.05, min_aspect_ratio=1.05))]
fn pdf_detector_detect_double_page_layout(
  pixels: Vec<u8>,
  height: usize,
  width: usize,
  min_half_content: f64,
  min_aspect_ratio: f64,
) -> PyResult<(bool, i32, f64)> {
  detector_check_len(&pixels, height, width)?;
  let layout = pdf::detector::detect_double_page_layout(
    &pixels,
    height,
    width,
    min_half_content,
    min_aspect_ratio,
  );
  Ok((layout.is_double_page, layout.rotation, layout.gutter))
}

#[pyfunction]
fn pdf_detector_find_page_gutter(
  pixels: Vec<u8>,
  height: usize,
  width: usize,
) -> PyResult<f64> {
  detector_check_len(&pixels, height, width)?;
  Ok(pdf::detector::find_page_gutter(&pixels, height, width))
}

#[pyfunction]
#[pyo3(signature = (pixels, height, width, min_half_content=0.05, min_aspect_ratio=1.05))]
fn pdf_detector_is_double_page_image(
  pixels: Vec<u8>,
  height: usize,
  width: usize,
  min_half_content: f64,
  min_aspect_ratio: f64,
) -> PyResult<bool> {
  detector_check_len(&pixels, height, width)?;
  Ok(pdf::detector::is_double_page_image(
    &pixels,
    height,
    width,
    min_half_content,
    min_aspect_ratio,
  ))
}

#[pyfunction]
#[pyo3(signature = (rects, min_aspect_ratio=1.05))]
fn pdf_splitter_should_scan_rects(rects: Vec<(f64, f64)>, min_aspect_ratio: f64) -> bool {
  pdf::splitter::should_scan_rects(&rects, min_aspect_ratio)
}

#[pyfunction]
#[pyo3(signature = (root, recursive=true, backup_suffix="-double", exclude_dirs=vec![]))]
fn pdf_splitter_collect_candidate_pdfs(
  root: &str,
  recursive: bool,
  backup_suffix: &str,
  exclude_dirs: Vec<String>,
) -> PyResult<Vec<String>> {
  pdf::splitter::collect_candidate_pdfs(std::path::Path::new(root), recursive, backup_suffix, &exclude_dirs)
    .map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (candidates, state_jsonl=None, retry_errors=true))]
fn pdf_splitter_pending_paths(
  candidates: Vec<String>,
  state_jsonl: Option<&str>,
  retry_errors: bool,
) -> PyResult<Vec<String>> {
  pdf::splitter::pending_paths_from_state(
    &candidates,
    state_jsonl.map(std::path::Path::new),
    retry_errors,
  )
  .map_err(to_pyerr)
}

#[pyfunction]
fn pdf_splitter_double_paths_from_inventory(inventory_jsonl: &str) -> PyResult<Vec<String>> {
  pdf::splitter::double_paths_from_inventory(std::path::Path::new(inventory_jsonl)).map_err(to_pyerr)
}

#[pyfunction]
fn pdf_splitter_append_jsonl_line(path: &str, json_line: &str) -> PyResult<()> {
  pdf::splitter::append_jsonl_line(std::path::Path::new(path), json_line).map_err(to_pyerr)
}

#[pyfunction]
fn pdf_splitter_summarize_state_jsonl(py: Python<'_>, state_jsonl: &str) -> PyResult<PyObject> {
  let summary = pdf::splitter::summarize_state_jsonl(std::path::Path::new(state_jsonl)).map_err(to_pyerr)?;
  let json_str = serde_json::to_string(&summary).map_err(to_pyerr)?;
  let json_mod = py.import("json")?;
  Ok(json_mod.call_method1("loads", (json_str,))?.into())
}

#[pyfunction]
fn pdf_book_extractor_fix_missing_visarga_space(line: &str) -> String {
  pdf::book_extractor::fix_missing_visarga_space(line)
}

#[pyfunction]
fn pdf_book_extractor_escape_markdown_asterisks(line: &str) -> String {
  pdf::book_extractor::escape_markdown_asterisks(line)
}

#[pyfunction]
#[pyo3(signature = (line, max_len=48))]
fn pdf_book_extractor_is_speaker_line(line: &str, max_len: usize) -> bool {
  // max_len kept for API parity; Rust impl uses 48 like Python default.
  let _ = max_len;
  pdf::book_extractor::is_speaker_line(line)
}

#[pyfunction]
fn pdf_book_extractor_is_colophon_line(line: &str) -> bool {
  pdf::book_extractor::is_colophon_line(line)
}

#[pyfunction]
#[pyo3(signature = (text, normalize_eyelash_ra=true, escape_asterisks=true, add_visarga_spaces=true, normalize_verse_numbers=true))]
fn pdf_book_extractor_normalize_devanagari_verse_line(
  text: &str,
  normalize_eyelash_ra: bool,
  escape_asterisks: bool,
  add_visarga_spaces: bool,
  normalize_verse_numbers: bool,
) -> (String, bool) {
  pdf::book_extractor::normalize_devanagari_verse_line(text, normalize_eyelash_ra, escape_asterisks, add_visarga_spaces, normalize_verse_numbers)
}

#[pyfunction]
fn pdf_book_extractor_join_split_ordinal_suffixes(text: &str) -> String {
  pdf::book_extractor::join_split_ordinal_suffixes(text)
}

#[pyfunction]
fn pdf_book_extractor_relocate_early_footnote_defs(md_text: &str) -> (String, usize) {
  pdf::book_extractor::relocate_early_footnote_defs(md_text)
}

#[pyfunction]
#[pyo3(signature = (chars, x_pad_left=2.0, x_pad_right=2.5, macron_max_dy=-2.0, underdot_min_dy=0.8))]
fn pdf_font_decoder_fold_overprinted_latin_diacritics_chars(
  chars: Vec<(String, (f64, f64, f64, f64))>,
  x_pad_left: f64,
  x_pad_right: f64,
  macron_max_dy: f64,
  underdot_min_dy: f64,
) -> String {
  pdf::font_decoder::fold_overprinted_latin_diacritics_chars(&chars, x_pad_left, x_pad_right, macron_max_dy, underdot_min_dy)
}

#[pyfunction]
fn pdf_font_decoder_normalize_cup_oup_diacritics(text: &str) -> String {
  pdf::font_decoder::normalize_cup_oup_diacritics(text)
}

#[pyfunction]
#[pyo3(signature = (font_name, text, flags=0))]
fn pdf_font_decoder_decode_known_font_span(font_name: &str, text: &str, flags: i32) -> Option<String> {
  pdf::font_decoder::decode_known_font_span(font_name, text, flags)
}

#[pyfunction]
fn pdf_font_decoder_decode_south_asia_roman(text: &str) -> String {
  pdf::font_decoder::decode_south_asia_roman(text)
}

#[pyfunction]
fn pdf_font_decoder_decode_neo_devanagari(text: &str) -> String {
  pdf::font_decoder::decode_neo_devanagari(text)
}

#[pyfunction]
fn pdf_font_decoder_decode_indology_pua_diacritics(text: &str) -> String {
  pdf::font_decoder::decode_indology_pua_diacritics(text)
}

#[pyfunction]
fn pdf_font_decoder_is_anonymous_ps_font(font_name: &str) -> bool {
  pdf::font_decoder::is_anonymous_ps_font(font_name)
}

#[pyfunction]
fn pdf_font_decoder_detect_anonymous_legacy_font(sample_text: &str) -> Option<&'static str> {
  pdf::font_decoder::detect_anonymous_legacy_font(sample_text)
}

#[pyfunction]
fn pdf_font_decoder_decode_utf16be_hex(hex_str: &str) -> String {
  pdf::font_decoder::decode_utf16be_hex(hex_str)
}

#[pyfunction]
fn pdf_font_decoder_parse_tounicode_cmap(tu_str: &str) -> std::collections::HashMap<u32, String> {
  pdf::font_decoder::parse_tounicode_cmap(tu_str)
}

#[pyfunction]
fn pdf_font_decoder_parse_encoding_differences(enc_obj_str: &str) -> std::collections::HashMap<u32, String> {
  pdf::font_decoder::parse_encoding_differences(enc_obj_str)
}

#[pyfunction]
fn pdf_font_decoder_decode_adobe_uni_glyph_name(dn: &str) -> Option<String> {
  pdf::font_decoder::decode_adobe_uni_glyph_name(dn)
}

// ---- gemini_repair ----

#[pyfunction]
fn pdf_ocr_gemini_roman_to_int(roman: &str) -> Option<i64> {
  pdf::ocr::gemini_repair::roman_to_int(roman)
}

#[pyfunction]
#[pyo3(signature = (page_id, arabic_offset=0, roman_offset=0, page_map=None))]
fn pdf_ocr_gemini_resolve_pdf_page(
  page_id: &str,
  arabic_offset: i64,
  roman_offset: i64,
  page_map: Option<std::collections::HashMap<String, i64>>,
) -> Option<i64> {
  pdf::ocr::gemini_repair::resolve_pdf_page(page_id, arabic_offset, roman_offset, page_map.as_ref())
}

#[pyfunction]
fn pdf_ocr_gemini_is_garbled_devanagari_paragraph(para: &str) -> bool {
  pdf::ocr::gemini_repair::is_garbled_devanagari_paragraph(para)
}

#[pyfunction]
#[pyo3(signature = (md_text, page_marker_position="end"))]
fn pdf_ocr_gemini_extract_page_slices(md_text: &str, page_marker_position: &str) -> PyResult<Vec<(String, String)>> {
  pdf::ocr::gemini_repair::extract_page_slices(md_text, page_marker_position).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (md_text, arabic_offset=0, roman_offset=0, page_map=None, skip_page_ids=None, page_marker_position="end"))]
fn pdf_ocr_gemini_find_garbled_page_targets(
  md_text: &str,
  arabic_offset: i64,
  roman_offset: i64,
  page_map: Option<std::collections::HashMap<String, i64>>,
  skip_page_ids: Option<Vec<String>>,
  page_marker_position: &str,
) -> PyResult<Vec<(String, i64, Vec<String>, Vec<usize>)>> {
  let skip: std::collections::HashSet<String> = skip_page_ids.unwrap_or_default().into_iter().collect();
  pdf::ocr::gemini_repair::find_garbled_page_targets(md_text, arabic_offset, roman_offset, page_map.as_ref(), &skip, page_marker_position).map_err(to_pyerr)
}

#[pyfunction]
#[pyo3(signature = (page_id, paragraphs, garbled_indices, extra_rules=""))]
fn pdf_ocr_gemini_build_repair_prompt(page_id: &str, paragraphs: Vec<String>, garbled_indices: Vec<usize>, extra_rules: &str) -> String {
  pdf::ocr::gemini_repair::build_repair_prompt(page_id, &paragraphs, &garbled_indices, extra_rules)
}

#[pyfunction]
#[pyo3(signature = (md_text, repairs_by_pid, page_marker_position="end", normalize_devanagari_colon_visarga=true, transliterate_remaining_tamil=false))]
fn pdf_ocr_gemini_apply_repairs_to_markdown(
  md_text: &str,
  repairs_by_pid: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
  page_marker_position: &str,
  normalize_devanagari_colon_visarga: bool,
  transliterate_remaining_tamil: bool,
) -> PyResult<(String, usize)> {
  pdf::ocr::gemini_repair::apply_gemini_repairs_to_markdown(
    md_text,
    &repairs_by_pid,
    page_marker_position,
    normalize_devanagari_colon_visarga,
    transliterate_remaining_tamil,
  ).map_err(to_pyerr)
}

#[pyfunction]
fn pdf_ocr_chitrapathak_parse_pages_arg(spec: Option<&str>) -> Vec<i64> {
  pdf::ocr::chitrapathak_ocr::parse_pages_arg(spec)
}

#[pyfunction]
fn pdf_ocr_chitrapathak_unwrap_page(text: &str) -> String {
  pdf::ocr::chitrapathak_ocr::unwrap_chitrapathak_page(text)
}

// ---- vedic_accent_cv ----

#[pyfunction]
fn pdf_ocr_vacv_clean_drive_markdown(raw: &str) -> String {
  pdf::ocr::vedic_accent_cv::clean_drive_markdown(raw)
}

fn vacv_token_to_py(py: Python<'_>, t: &pdf::ocr::vedic_accent_cv::Token) -> PyResult<PyObject> {
  let d = PyDict::new(py);
  d.set_item("text", &t.text)?;
  d.set_item("kind", &t.kind)?;
  d.set_item("space_before", t.space_before)?;
  d.set_item("pred_w", t.pred_w)?;
  d.set_item("split_ok", t.split_ok)?;
  Ok(d.into_any().unbind())
}

fn vacv_tokens_from_py(items: &Bound<'_, PyList>) -> PyResult<Vec<pdf::ocr::vedic_accent_cv::Token>> {
  let mut out = Vec::with_capacity(items.len());
  for it in items.iter() {
    let d = it.downcast::<PyDict>()?;
    out.push(pdf::ocr::vedic_accent_cv::Token {
      text: d.get_item("text")?.unwrap().extract()?,
      kind: d.get_item("kind")?.unwrap().extract()?,
      space_before: d.get_item("space_before")?.unwrap().extract()?,
      pred_w: d.get_item("pred_w")?.unwrap().extract()?,
      split_ok: d.get_item("split_ok")?.map(|v| v.extract()).transpose()?.unwrap_or(false),
    });
  }
  Ok(out)
}

fn vacv_units_from_py(items: &Bound<'_, PyList>) -> PyResult<Vec<pdf::ocr::vedic_accent_cv::VisualUnit>> {
  let mut out = Vec::with_capacity(items.len());
  for it in items.iter() {
    let d = it.downcast::<PyDict>()?;
    let mut accent_marks = Vec::new();
    if let Some(accs) = d.get_item("accents")? {
      for acc in accs.try_iter()? {
        let tup = acc?.downcast::<PyTuple>()?.clone();
        let mt: String = tup.get_item(0)?.extract()?;
        accent_marks.push(mt);
      }
    }
    out.push(pdf::ocr::vedic_accent_cv::VisualUnit {
      line: d.get_item("line")?.unwrap().extract()?,
      x0: d.get_item("x0")?.unwrap().extract()?,
      x1: d.get_item("x1")?.unwrap().extract()?,
      w: d.get_item("w")?.unwrap().extract()?,
      gap_before: d.get_item("gap_before")?.unwrap().extract()?,
      space_before: d.get_item("space_before")?.unwrap().extract()?,
      line_start: d.get_item("line_start")?.unwrap().extract()?,
      is_d1: d.get_item("is_d1")?.unwrap().extract()?,
      is_d2: d.get_item("is_d2")?.unwrap().extract()?,
      accent_marks,
    });
  }
  Ok(out)
}

#[pyfunction]
fn pdf_ocr_vacv_tokenize_telugu_aksaras(py: Python<'_>, text: &str) -> PyResult<PyObject> {
  let toks = pdf::ocr::vedic_accent_cv::tokenize_telugu_aksaras(text);
  let out = PyList::empty(py);
  for t in &toks {
    out.append(vacv_token_to_py(py, t)?)?;
  }
  Ok(out.into_any().unbind())
}

#[pyfunction]
fn pdf_ocr_vacv_align_tokens_to_units(
  tokens: &Bound<'_, PyList>,
  units: &Bound<'_, PyList>,
) -> PyResult<(f64, Vec<(usize, usize, usize, usize, String)>)> {
  let toks = vacv_tokens_from_py(tokens)?;
  let us = vacv_units_from_py(units)?;
  pdf::ocr::vedic_accent_cv::align_tokens_to_units(&toks, &us).map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e))
}

#[pyfunction]
#[pyo3(signature = (tokens, units, ops, n_lines, replace_dirgha_svarita=true))]
fn pdf_ocr_vacv_render_accented_lines(
  py: Python<'_>,
  tokens: &Bound<'_, PyList>,
  units: &Bound<'_, PyList>,
  ops: Vec<(usize, usize, usize, usize, String)>,
  n_lines: usize,
  replace_dirgha_svarita: bool,
) -> PyResult<PyObject> {
  let toks = vacv_tokens_from_py(tokens)?;
  let us = vacv_units_from_py(units)?;
  let res = pdf::ocr::vedic_accent_cv::render_accented_lines(&toks, &us, &ops, n_lines, replace_dirgha_svarita);

  let out_lines = PyList::empty(py);
  for (ln, te, deva) in res.out_lines {
    let d = PyDict::new(py);
    d.set_item("line", ln)?;
    d.set_item("te", te)?;
    d.set_item("deva", deva)?;
    out_lines.append(d)?;
  }
  let flags = PyList::empty(py);
  for (ln, rs) in res.flags {
    let d = PyDict::new(py);
    d.set_item("line", ln)?;
    d.set_item("reasons", rs)?;
    flags.append(d)?;
  }
  let tup = PyTuple::new(
    py,
    vec![
      out_lines.into_any().unbind(),
      res.skipped_token_indices.into_pyobject(py)?.into_any().unbind(),
      res.skipped_unit_indices.into_pyobject(py)?.into_any().unbind(),
      flags.into_any().unbind(),
    ],
  )?;
  Ok(tup.into_any().unbind())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
  m.add_function(wrap_pyfunction!(pdf_drive_ocr_clean_drive_ocr_markdown_pure, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_drive_ocr_clean_drive_ocr_markdown, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_drive_viewonly_extract_file_id, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_compressor_is_likely_monochrome_from_stats, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_detector_detect_double_page_layout, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_detector_find_page_gutter, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_detector_is_double_page_image, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_splitter_should_scan_rects, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_splitter_collect_candidate_pdfs, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_splitter_pending_paths, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_splitter_double_paths_from_inventory, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_splitter_append_jsonl_line, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_splitter_summarize_state_jsonl, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_book_extractor_fix_missing_visarga_space, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_book_extractor_escape_markdown_asterisks, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_book_extractor_is_speaker_line, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_book_extractor_is_colophon_line, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_book_extractor_normalize_devanagari_verse_line, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_book_extractor_join_split_ordinal_suffixes, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_book_extractor_relocate_early_footnote_defs, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_fold_overprinted_latin_diacritics_chars, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_normalize_cup_oup_diacritics, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_decode_south_asia_roman, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_decode_neo_devanagari, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_decode_indology_pua_diacritics, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_is_anonymous_ps_font, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_detect_anonymous_legacy_font, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_decode_utf16be_hex, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_parse_tounicode_cmap, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_parse_encoding_differences, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_decode_adobe_uni_glyph_name, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_decode_known_font_span, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_gemini_roman_to_int, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_gemini_resolve_pdf_page, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_gemini_is_garbled_devanagari_paragraph, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_gemini_extract_page_slices, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_gemini_find_garbled_page_targets, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_gemini_build_repair_prompt, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_gemini_apply_repairs_to_markdown, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_chitrapathak_parse_pages_arg, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_chitrapathak_unwrap_page, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_vacv_clean_drive_markdown, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_vacv_tokenize_telugu_aksaras, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_vacv_align_tokens_to_units, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_ocr_vacv_render_accented_lines, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_merge_same_y_lines_data, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_dedupe_overlapping_spans_data, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_merge_orphan_superscript_lines_data, m)?)?;
  m.add_function(wrap_pyfunction!(pdf_font_decoder_unwrap_two_up_lines_data, m)?)?;
  Ok(())
}

fn span_from_py(obj: &Bound<'_, PyAny>) -> PyResult<pdf::font_decoder::SpanData> {
  let bbox = obj.getattr("bbox")?;
  let bbox_t: (f64,f64,f64,f64) = bbox.extract()?;
  Ok(pdf::font_decoder::SpanData {
    font: obj.getattr("font")?.extract()?,
    size: obj.getattr("size")?.extract()?,
    flags: obj.getattr("flags")?.extract()?,
    text: obj.getattr("text")?.extract()?,
    bbox: bbox_t,
  })
}
fn span_to_py(py: Python<'_>, sp: &pdf::font_decoder::SpanData) -> PyResult<PyObject> {
  let d = PyDict::new(py);
  d.set_item("font", &sp.font)?;
  d.set_item("size", sp.size)?;
  d.set_item("flags", sp.flags)?;
  d.set_item("text", &sp.text)?;
  d.set_item("bbox", sp.bbox)?;
  Ok(d.into())
}
fn line_from_py(obj: &Bound<'_, PyAny>) -> PyResult<pdf::font_decoder::LineData> {
  let bbox: (f64,f64,f64,f64) = obj.getattr("bbox")?.extract()?;
  let spans_any = obj.getattr("spans")?;
  let mut spans = Vec::new();
  for item in spans_any.try_iter()? {
    spans.push(span_from_py(&item?)?);
  }
  Ok(pdf::font_decoder::LineData {
    text: obj.getattr("text")?.extract()?,
    bbox,
    spans,
  })
}
fn line_to_py(py: Python<'_>, ln: &pdf::font_decoder::LineData) -> PyResult<PyObject> {
  let d = PyDict::new(py);
  d.set_item("text", &ln.text)?;
  d.set_item("bbox", ln.bbox)?;
  let spans = PyList::empty(py);
  for sp in &ln.spans { spans.append(span_to_py(py, sp)?)?; }
  d.set_item("spans", spans)?;
  Ok(d.into())
}

#[pyfunction]
#[pyo3(signature = (lines, y_tolerance=3.0))]
fn pdf_font_decoder_merge_same_y_lines_data(py: Python<'_>, lines: Vec<PyObject>, y_tolerance: f64) -> PyResult<Vec<PyObject>> {
  let mut in_lines = Vec::with_capacity(lines.len());
  for obj in &lines { in_lines.push(line_from_py(obj.bind(py))?); }
  let out = pdf::font_decoder::merge_same_y_lines_data(&in_lines, y_tolerance);
  out.iter().map(|l| line_to_py(py, l)).collect()
}

#[pyfunction]
#[pyo3(signature = (lines, coord_bucket=4.0))]
fn pdf_font_decoder_dedupe_overlapping_spans_data(py: Python<'_>, lines: Vec<PyObject>, coord_bucket: f64) -> PyResult<Vec<PyObject>> {
  let mut in_lines = Vec::with_capacity(lines.len());
  for obj in &lines { in_lines.push(line_from_py(obj.bind(py))?); }
  let out = pdf::font_decoder::dedupe_overlapping_spans_data(&in_lines, coord_bucket);
  out.iter().map(|l| line_to_py(py, l)).collect()
}

#[pyfunction]
#[pyo3(signature = (lines, max_sup_size=13.5, min_body_size=16.5, max_y_gap=9.0))]
fn pdf_font_decoder_merge_orphan_superscript_lines_data(py: Python<'_>, lines: Vec<PyObject>, max_sup_size: f64, min_body_size: f64, max_y_gap: f64) -> PyResult<Vec<PyObject>> {
  let mut in_lines = Vec::with_capacity(lines.len());
  for obj in &lines { in_lines.push(line_from_py(obj.bind(py))?); }
  let out = pdf::font_decoder::merge_orphan_superscript_lines_data(&in_lines, max_sup_size, min_body_size, max_y_gap);
  out.iter().map(|l| line_to_py(py, l)).collect()
}

#[pyfunction]
fn pdf_font_decoder_unwrap_two_up_lines_data(py: Python<'_>, lines: Vec<PyObject>, split_x: f64) -> PyResult<(Vec<PyObject>, Vec<PyObject>)> {
  let mut in_lines = Vec::with_capacity(lines.len());
  for obj in &lines { in_lines.push(line_from_py(obj.bind(py))?); }
  let (left, right) = pdf::font_decoder::unwrap_two_up_lines_data(&in_lines, split_x);
  let left_out: PyResult<Vec<PyObject>> = left.iter().map(|l| line_to_py(py, l)).collect();
  let right_out: PyResult<Vec<PyObject>> = right.iter().map(|l| line_to_py(py, l)).collect();
  Ok((left_out?, right_out?))
}
