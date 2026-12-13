"""Markdown-to-LaTeX helpers.

Pure text transforms are implemented in the Rust extension (`doc_curation._core`);
`to_pdf` (xelatex subprocess + tempdir) remains Python glue.
"""
import os
import regex  # noqa: F401 (kept for import compatibility)
import subprocess, tempfile
from curation_utils import file_helper
from md_curation.content_processor import quote_helper, details as details_helper  # noqa: F401
from md_curation.content_processor.footnote import helper as footnote_helper  # noqa: F401

from doc_curation._core import (  # noqa: F401
  ebook_latex_escape_latex as _escape_latex,
  ebook_latex_from_md as _from_md,
  ebook_latex_headings_to_sections as _headings_to_sections,
  ebook_latex_md_links_to_latex as _md_links_to_latex,
)


def md_links_to_latex(content: str) -> str:
  r"""Convert Markdown links [text](url) into LaTeX \href{url}{text}."""
  return _md_links_to_latex(content)


def escape_latex(text: str) -> str:
  """Escape LaTeX special characters in text."""
  return _escape_latex(text)


def from_md(content, appendix=None) -> str:
  """Convert custom Markdown with <details><summary>...</summary>...</details>
  into LaTeX with tcolorbox environments and proper heading mapping.
  """
  return _from_md(content, appendix)


def headings_to_sections(content: str) -> str:
  return _headings_to_sections(content)


def to_pdf(latex_body, dest_path, metadata, paper_size="a5", **kwargs):
  """Wrap LaTeX body into a full book-style document and compile to PDF."""

  template_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'data/template.tex')

  paper_geometry = f"\\usepackage[{paper_size}paper,left=16mm,right=16mm,top=16mm,bottom=10mm]{{geometry}}"

  with tempfile.TemporaryDirectory() as tmpdir:
    tex_path = os.path.join(tmpdir, "doc.tex")
    with open(tex_path, "w", encoding="utf-8") as f, open(template_path, "r", encoding="utf-8") as template:
      content = template.read()
      content = content.replace("__PAPER_GEOMETRY__", paper_geometry)
      metadata_str = f"\\title{{{metadata['title']}}}"
      if "author" in metadata:
        metadata_str = f"{metadata_str}\n\\author{{{metadata['author']}}}"
      if "date" in metadata:
        metadata_str = f"{metadata_str}\n\\date{{{metadata['date']}}}"
      content = content.replace("__METADATA__", metadata_str)
      content = content.replace("__LATEX_BODY__", latex_body)
      f.write(content)

    subprocess.run(["xelatex", "-interaction=nonstopmode", tex_path], cwd=tmpdir)
    subprocess.run(["xelatex", "-interaction=nonstopmode", tex_path], cwd=tmpdir)

    pdf_path = os.path.join(tmpdir, "doc.pdf")
    # At this point pdf_path points to something like /tmp/.../doc.pdf
    # and dest_path is the final location.
    file_helper.move_file_cross_device_safe(tex_path, dest_path.replace(".pdf", ".tex"))
    file_helper.move_file_cross_device_safe(os.path.join(tmpdir, "doc.log"), dest_path.replace(".pdf", ".log"))
    file_helper.move_file_cross_device_safe(pdf_path, dest_path)

    # At this point pdf_path points to something like /tmp/.../doc.pdf
    # and dest_path is the final location.
    if os.path.exists(dest_path):
      pass
      # os.replace(pdf_path, dest_path)
      # logging.info(f"PDF generated: {dest_path}")
    else:
      raise RuntimeError("PDF generation failed")
