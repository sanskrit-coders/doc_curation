import logging
import os
import shlex
import subprocess

import regex

# NOTE: pypdf is extras-only (see extras.txt); it stays a function-level
# import in to_pdf() so that `import doc_curation.ebook` keeps working with a
# bare `pip install .` (as in CI).

from doc_curation import pdf

from doc_curation.ebook import pdf_book


CALIBRE = 'ebook-convert'

# First calibre release containing Kovid's fix for the 2-column
# chapter-end blank pages (https://bugs.launchpad.net/bugs/2170285,
# commit 28b8f41 "Fix #2170285", in master after 9.16.0). The chapter-merge
# workaround below is skipped on versions that already contain the fix.
CALIBRE_VERSION_WITH_2170285_FIX = (9, 17)

_calibre_version_cache = None


def calibre_version():
  """Installed calibre version as an (major, minor, patch) int tuple.

  Parsed from ``ebook-convert --version`` ("ebook-convert (calibre 9.16.0)").
  Returns None if the version cannot be determined (callers then keep the
  workarounds enabled).
  """
  global _calibre_version_cache
  if _calibre_version_cache is None:
    try:
      out = subprocess.run([CALIBRE, "--version"], capture_output=True, text=True, check=True).stdout
      match = regex.search(r"calibre (\d+)\.(\d+)(?:\.(\d+))?", out)
      _calibre_version_cache = tuple(int(g) if g is not None else 0 for g in match.groups()) if match else None
    except Exception as e:
      logging.warning(f"Could not determine calibre version, keeping workarounds enabled: {e}")
      _calibre_version_cache = None
  return _calibre_version_cache


def has_2170285_fix():
  """True if the installed calibre already fixes the 2-column blank pages.

  Kovid's fix (separate column-spanning page-breaker from the anchors div so
  the anchors page is correctly deleted) is in master after 9.16.0 and slated
  for the next release. Verify after upgrading: convert an UNMERGED
  multi-chapter 2-column EPUB and confirm no header/footer-only pages.
  """
  version = calibre_version()
  return version is not None and version >= CALIBRE_VERSION_WITH_2170285_FIX


def _is_header_footer_only_page(page):
  """True if a PDF page holds no content lines beyond the calibre
  header (``§...§``) and footer (``«num / total»``) templates.

  Used to drop the blank trailing page calibre leaves at the end of
  multi-column chapter flow. Returns False on any extraction error
  (never drop a page we cannot read).
  """
  try:
    text = page.extract_text() or ""
  except Exception as e:
    logging.warning(f"Could not extract text for blank check: {e}")
    return False
  for line in text.splitlines():
    stripped = line.strip()
    if not stripped:
      continue
    if "«" in stripped:
      continue
    if stripped.startswith("§") and stripped.endswith("§"):
      continue
    return False
  return True


def print_version():
  # Print calibre version
  version_output = subprocess.run(
    ["ebook-convert", "--version"],
    capture_output=True,
    text=True,
    check=True
  )
  logging.info("Calibre version: %s", version_output.stdout.strip())


def metadata_to_calibre_args(metadata):
  args = []
  for key, value in metadata.items():
    if key.startswith("_"):
      continue
    args.append('--%s' % key)
    args.append(value)
  return args


def to_azw3(epub_path: str, metadata={}):
  logging.info("\nStep 3: Converting EPUB to AZW3...")
  # Construct the command for ebook-convert
  # The command is: ebook-convert "input_path.epub" "output_path.azw3"
  azw3_path = epub_path.replace(".epub", ".azw3")
  command = [CALIBRE, epub_path, azw3_path]
  # options = metadata_to_calibre_args(metadata=metadata)
  # command.extend(options)

  logging.info(f"Converting {os.path.basename(epub_path)} to AZW3...")

  # Execute the command
  result = subprocess.run(command, check=True, capture_output=True, text=True)

  logging.info("Conversion successful!")
  return azw3_path


# TODO: footnotes not appearing the bottom of the page.
def to_pdf(epub_path: str, dest_path=None, paper_size="a5", margins=None, move_toc=False, overwrite: bool = True, chapter_page_breaks: bool = True):
  from pypdf import PdfReader, PdfWriter
  logging.info(f"=========PDF {paper_size}========")

  if dest_path is None:
    if "_notoc" not in epub_path:
      dest_path = regex.sub("(_min.*)?.epub", f"_{paper_size}_online.pdf", epub_path)
    else:
      dest_path = regex.sub("(_min.*)?.epub", f"_{paper_size}.pdf", epub_path)

  if not overwrite and os.path.exists(dest_path):
    logging.info(f"Skipping existing PDF: {dest_path}")
    return dest_path

  # Actual results -  
  # left 36 - 14.5mm, left 39.7 - 15.87mm, right 36 - 16.6mm, top 24 - 9.31mm, bottom 24 - 1.75 mm to the page number, bottom 60.94 - 8.36 to page number.
  # theoretical - 1pt = 0.3528mm, 36 pt = 12.7 mm. 24 pt = 8.5 mm
  if margins is None:
    # For 39.7 is 14 mm theoretical; 60.95 is 21.5mm
    margins = {"left": "40.7", "right": "40", "top": "39.7", "bottom": "39.7"}
  command = [
    CALIBRE,
    epub_path,
    dest_path,
    # generic_eink below ruins devanAgarI.
    '--output-profile', 'default',
    '--paper-size', f'{paper_size}',
    '--pdf-serif-family', 'Noto Serif Devanagari',
    '--pdf-sans-family', 'Tiro Devanagari Sanskrit',
    '--pdf-mono-family', 'Nimbus Mono PS [urw]',
    '--pdf-standard-font', 'sans',
    '--pdf-default-font-size', '17', # For 0.6cm font
    '--pdf-mono-font-size', '17',
    # "--extra-css", "p { margin: 0 0 0 0 !important; padding: 0 !important; }",
    '--pdf-page-margin-left', margins["left"],
    '--pdf-page-margin-right', margins["right"],
    '--pdf-page-margin-top', margins["top"],
    '--pdf-page-margin-bottom', margins["bottom"],
    '--chapter-mark', 'rule' if chapter_page_breaks else 'none',
    '--pdf-add-toc',
    '--pdf-page-numbers',
    # The below fail.
    '--pdf-header-template', "<u style='width:100%; justify-content:center; font-size: 15;'>§_TITLE_ / _TOP_LEVEL_SECTION_ / _SECTION_§</u>",
    '--pdf-footer-template', "<div style='width:100%; justify-content:center; font-size: 15; text-decoration-line: overline;'>«_PAGENUM_ / _TOTAL_PAGES_»</div>"
  ]

  if not chapter_page_breaks:
    command.extend([
      '--chapter', '/',
      '--page-breaks-before', '/',
      '--extra-css', 'h1 { page-break-before: auto !important; break-before: auto !important; margin-top: 1.5em !important; }',
    ])


  if paper_size == "a4":
    pass
    # command.extend(["--extra-css", "body { column-count: 2; column-gap: 10px; column-rule-style: solid; column-rule-width:1px;}"])

  def _get_non_toc_page_length(command, dest_path):
    command = command.copy()
    command.remove("--pdf-add-toc")
    dest_path = dest_path.replace(".pdf", "_tmp.pdf")
    command[2] = dest_path
    logging.debug(" ".join(command))
    result = subprocess.run(command, check=True, capture_output=True, text=True)
    if result.returncode != 0:
      logging.debug(result)
      raise Exception(result.stderr)
    reader = PdfReader(dest_path)
    total_pages = len(reader.pages)
    os.remove(dest_path)
    logging.info(f"Total pages without TOC: {total_pages}")
    return total_pages


  # Below Doesn't work with unicode metadata.
  # options = metadata_to_calibre_args(metadata=metadata)
  # command.extend(options)
  # Execute the command
  print_version()
  logging.debug(" ".join(shlex.quote(arg) for arg in command))
  result = subprocess.run(command, check=True, capture_output=True, text=True)

  if move_toc:
    # https://bugs.launchpad.net/calibre/+bug/2141822
    # non_toc_page_length = _get_non_toc_page_length(command=command, dest_path=dest_path)
    pdf_book.trim_pdf_until_text(input_pdf_path=dest_path, start_index=1, target_pattern=r".*ॐ\s*①")
    non_toc_page_length = pdf_book.get_page_index_with_pattern(pdf_path=dest_path, start_index=0, target_pattern=r".*T\s*a\s*b\s*l\s*e\s*o\s*f\s*C\s*o\s*n\s*t\s*e\s*n\s*t\s*s", search_direction="reverse")

    writer = PdfWriter()
    with PdfReader(dest_path) as reader:
      # Add cover page
      writer.add_page(reader.pages[0])
      # Add TOC pages (which are at the end of the original PDF)
      for page in reader.pages[non_toc_page_length:]:
        writer.add_page(page)
      # Add content pages (from page 1 up to the start of TOC)
      for page in reader.pages[1:non_toc_page_length]:
        writer.add_page(page)

    # Calibre emits a full blank page at the end of multi-column chapter flow:
    # one per chapter-file boundary plus a trailing one. Drop all
    # content-empty pages (only the §...§ header / «num / total» footer
    # lines). Note: baked «PAGENUM / TOTAL» footers then overcount by the
    # number dropped - accepted, blank-free output takes priority.
    kept = [p for p in writer.pages if not _is_header_footer_only_page(p)]
    dropped = len(writer.pages) - len(kept)
    if dropped:
      writer2 = PdfWriter()
      for p in kept:
        writer2.add_page(p)
      writer = writer2
      logging.info(f"Dropped {dropped} blank page(s).")

    # Safely overwrite the original file now that the reader is closed
    with open(dest_path, "wb") as f:
      writer.write(f)
    logging.info(f"Successfully created final PDF with TOC at front: {dest_path}")


  logging.info(f"Made {os.path.basename(dest_path)} at {dest_path}")
  # The below only complesses slightly (8%), and removes all devanAgarI fonts!
  # pdf.compress_with_gs(input_file_path=dest_path, output_file_path=dest_path)

  pdf.sample_pdf_margins(dest_path, page_size="a5", page_type="all")
  pdf.sample_pdf_margins(dest_path, page_size="a5", page_type="odd")
  pdf.sample_pdf_margins(dest_path, page_size="a5", page_type="even")

  return dest_path


