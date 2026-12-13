use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyBytes;

use doc_curation::ebook;
use doc_curation::image;

fn to_pyerr(e: impl std::fmt::Display) -> PyErr {
  PyValueError::new_err(e.to_string())
}

// ---- ebook.epub ----

#[pyfunction]
#[pyo3(signature = (epub_path, keep_first_n=1, max_files_per_chapter=6))]
fn ebook_epub_merge_chapter_files(epub_path: &str, keep_first_n: usize, max_files_per_chapter: usize) -> PyResult<(usize, usize)> {
  ebook::epub::merge_chapter_files(epub_path, keep_first_n, max_files_per_chapter).map_err(to_pyerr)
}

#[pyfunction]
fn ebook_epub_fix_details_in_epub(epub_path: &str) -> PyResult<bool> {
  ebook::epub::fix_details_in_epub(epub_path).map_err(to_pyerr)
}

// ---- ebook.pandoc_helper ----

#[pyfunction]
fn ebook_pandoc_clean_pandoc_md(content: &str) -> String {
  ebook::pandoc_helper::clean_pandoc_md(content)
}

#[pyfunction]
fn ebook_pandoc_inline_comments_to_span(content: &str) -> String {
  ebook::pandoc_helper::inline_comments_to_span(content)
}

// ---- ebook.pdf_book.latex ----

#[pyfunction]
fn ebook_latex_escape_latex(text: &str) -> String {
  ebook::pdf_book::latex::escape_latex(text)
}

#[pyfunction]
fn ebook_latex_md_links_to_latex(content: &str) -> String {
  ebook::pdf_book::latex::md_links_to_latex(content)
}

#[pyfunction]
fn ebook_latex_headings_to_sections(content: &str) -> String {
  ebook::pdf_book::latex::headings_to_sections(content)
}

#[pyfunction]
#[pyo3(signature = (content, appendix=None))]
fn ebook_latex_from_md(content: &str, appendix: Option<&str>) -> PyResult<String> {
  ebook::pdf_book::latex::from_md(content, appendix).map_err(to_pyerr)
}

// ---- ebook.pdf_book.booklet_maker ----

#[pyfunction]
#[pyo3(signature = (ll_x, ll_y, ur_x, ur_y, target_w, target_h, offset_x=0.0, is_right_page=false, gutter=10.0))]
fn ebook_booklet_get_page_transform_values(
  ll_x: f64, ll_y: f64, ur_x: f64, ur_y: f64,
  target_w: f64, target_h: f64, offset_x: f64, is_right_page: bool, gutter: f64,
) -> (f64, f64, f64, f64, f64, f64) {
  let m = ebook::pdf_book::booklet_maker::get_page_transform_values(
    ll_x, ll_y, ur_x, ur_y, target_w, target_h, offset_x, is_right_page, gutter,
  );
  (m[0], m[1], m[2], m[3], m[4], m[5])
}

// ---- ebook.pdf_book.removewatermark ----

#[pyfunction]
fn ebook_removewatermark_get_outfilename(infilename: &str) -> String {
  ebook::pdf_book::removewatermark::get_outfilename(infilename)
}

#[pyfunction]
fn ebook_removewatermark_remove_watermark_objects_bytes(input: &[u8], needle: &[u8]) -> PyResult<Vec<u8>> {
  ebook::pdf_book::removewatermark::remove_watermark_objects_bytes(input, needle).map_err(to_pyerr)
}

// ---- image.coordinate_geometry ----

#[pyfunction]
#[pyo3(signature = (num_points, radius=1.0, start_angle=0.0, center=(0.0, 0.0)))]
fn image_coordinate_geometry_equispaced_points_on_circumference(
  num_points: usize, radius: f64, start_angle: f64, center: (f64, f64),
) -> Vec<(f64, f64)> {
  image::coordinate_geometry::equispaced_points_on_circumference(num_points, radius, start_angle, center)
}

#[pyfunction]
fn image_coordinate_geometry_point_further_than(p1: (f64, f64), p2: (f64, f64), t: f64) -> (f64, f64) {
  image::coordinate_geometry::point_further_than(p1, p2, t)
}

// ---- image.svg_helper ----

#[pyfunction]
#[pyo3(signature = (num_points, radius=1.0, start_angle=0.0, center=(500.0, 500.0)))]
fn image_svg_mark_equispaced_points_on_circumference(
  num_points: usize, radius: f64, start_angle: f64, center: (f64, f64),
) -> Vec<String> {
  image::svg_helper::mark_equispaced_points_on_circumference(num_points, radius, start_angle, center)
}

#[pyfunction]
#[pyo3(signature = (p1, p2, center, end_thickness_factor=0.25))]
fn image_svg_get_quadratic_beizier_petal(p1: (f64, f64), p2: (f64, f64), center: (f64, f64), end_thickness_factor: f64) -> String {
  image::svg_helper::get_quadratic_beizier_petal(p1, p2, center, end_thickness_factor)
}

#[pyfunction]
#[pyo3(signature = (inner_radius, outer_radius, num_petals, start_angle=0.0, center=(500.0, 500.0), end_thickness_factor=0.25))]
fn image_svg_mandala_petals(
  inner_radius: f64, outer_radius: f64, num_petals: usize, start_angle: f64, center: (f64, f64), end_thickness_factor: f64,
) -> Vec<String> {
  image::svg_helper::mandala_petals(inner_radius, outer_radius, num_petals, start_angle, center, end_thickness_factor)
}

// ---- image.tikz ----

#[pyfunction]
fn image_tikz_tikz2tex(tikz: &str) -> String {
  image::tikz::tikz2tex(tikz)
}

#[pyfunction]
fn image_tikz_latex_doc_template() -> &'static str {
  image::tikz::LATEX_DOC_TEMPLATE
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
  m.add_function(wrap_pyfunction!(ebook_epub_merge_chapter_files, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_epub_fix_details_in_epub, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_pandoc_clean_pandoc_md, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_pandoc_inline_comments_to_span, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_latex_escape_latex, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_latex_md_links_to_latex, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_latex_headings_to_sections, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_latex_from_md, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_booklet_get_page_transform_values, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_removewatermark_get_outfilename, m)?)?;
  m.add_function(wrap_pyfunction!(ebook_removewatermark_remove_watermark_objects_bytes, m)?)?;
  m.add_function(wrap_pyfunction!(image_coordinate_geometry_equispaced_points_on_circumference, m)?)?;
  m.add_function(wrap_pyfunction!(image_coordinate_geometry_point_further_than, m)?)?;
  m.add_function(wrap_pyfunction!(image_svg_mark_equispaced_points_on_circumference, m)?)?;
  m.add_function(wrap_pyfunction!(image_svg_get_quadratic_beizier_petal, m)?)?;
  m.add_function(wrap_pyfunction!(image_svg_mandala_petals, m)?)?;
  m.add_function(wrap_pyfunction!(image_tikz_tikz2tex, m)?)?;
  m.add_function(wrap_pyfunction!(image_tikz_latex_doc_template, m)?)?;
  Ok(())
}
