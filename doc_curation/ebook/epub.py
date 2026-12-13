import logging
import os
import re
import shutil
import tempfile
import zipfile
from typing import Any
from indic_transliteration import sanscript
import regex
import xml.etree.ElementTree as ET

from doc_curation.ebook import calibre_helper

from doc_curation.ebook.pandoc_helper import pandoc_from_md_file


_OPF_NS = "http://www.idpf.org/2007/opf"
_EPUB_NS = {"opf": _OPF_NS, "dc": "http://purl.org/dc/elements/1.1/"}
ET.register_namespace("opf", _OPF_NS)
ET.register_namespace("dc", "http://purl.org/dc/elements/1.1/")


def merge_chapter_files(epub_path, keep_first_n=1, max_files_per_chapter=6):
  """Join linear spine XHTML chapters into fewer, larger flows.

  Pure zip/XML/text logic is delegated to the Rust extension (`doc_curation._core`).
  """
  from doc_curation._core import ebook_epub_merge_chapter_files as _merge
  num_joined, num_removed = _merge(str(epub_path), int(keep_first_n), int(max_files_per_chapter))
  if num_joined < 2:
    logging.info(f"No chapters to join in {epub_path}.")
  else:
    logging.info(f"Joined {num_joined} chapters, removed {num_removed} files in {epub_path}.")
  return (num_joined, num_removed)


def epub_from_md_file(md_path, epub_path, css_path=None, metadata={}, file_split_level=4, toc_depth=6, appendix=None, scripts=[sanscript.ISO], overwrite=".*", chapter_page_breaks=True):
  logging.info("=========EPUB 1========")
  def _make_extra_args(file_split_level, toc_depth=6, css_path=css_path):
    pandoc_extra_args = ["--toc", f"--toc-depth={toc_depth}", f"--split-level={file_split_level}"]
    if css_path is not None:
      pandoc_extra_args.extend([f'--css={css_path}'])
    pandoc_extra_args.extend(["--resource-path", os.path.dirname(md_path)])
    return pandoc_extra_args

  pandoc_extra_args = _make_extra_args(file_split_level=file_split_level, toc_depth=toc_depth)
  source_dir = os.path.dirname(md_path)
  md_path_min = epub_path.replace(".epub", "_min.md")

  if not os.path.exists(epub_path) or regex.match(overwrite, "epub"):
    make_script_epubs(epub_path=epub_path, md_path=md_path, metadata=metadata, pandoc_extra_args=pandoc_extra_args, scripts=scripts)

    epub_path_min = epub_path.replace(".epub", "_min.epub")
    pandoc_extra_args = _make_extra_args(file_split_level=1)
    make_script_epubs(epub_path=epub_path_min, md_path=md_path_min, metadata=metadata, pandoc_extra_args=pandoc_extra_args, scripts=scripts)
    if not chapter_page_breaks:
      for script in [None] + list(scripts):
        _epub_min = epub_path_min if script is None else os.path.join(os.path.dirname(epub_path_min), script, os.path.basename(epub_path_min))
        if os.path.exists(_epub_min):
          merge_chapter_files(epub_path=_epub_min, max_files_per_chapter=1000)

    # Enable downstream artifacts recreation
    overwrite = ".*"


  if regex.match(overwrite, "pdf") or regex.match(overwrite, "missing"):
    pandoc_extra_args = _make_extra_args(file_split_level=1)
    pandoc_extra_args.remove("--toc")
    epub_path_min_notoc = epub_path.replace(".epub", "_min_notoc.epub")
    make_script_epubs(epub_path=epub_path_min_notoc, md_path=md_path_min, metadata=metadata, pandoc_extra_args=pandoc_extra_args, scripts=scripts)
    if not chapter_page_breaks:
      for script in [None] + list(scripts):
        _epub_nt = epub_path_min_notoc if script is None else os.path.join(os.path.dirname(epub_path_min_notoc), script, os.path.basename(epub_path_min_notoc))
        if os.path.exists(_epub_nt):
          merge_chapter_files(epub_path=_epub_nt, max_files_per_chapter=1000)
    if css_path is not None:
      pandoc_extra_args = _make_extra_args(file_split_level=1, css_path=css_path.replace(".css", "_2col.css"))
      epub_path_min_2cols = epub_path.replace(".epub", "_min_notoc_2cols.epub")
      make_script_epubs(epub_path=epub_path_min_2cols, md_path=md_path_min, metadata=metadata, pandoc_extra_args=pandoc_extra_args, scripts=scripts)
      # Calibre's PDF engine emits a full blank page at the end of every
      # chapter file when the stylesheet uses multi-column layout
      # (column-count: 2), while single-column output flows continuously.
      # Join the 2-column chapters into chunked flows so no blank pages
      # appear at chapter ends. Skipped once calibre contains Kovid's fix
      # (https://bugs.launchpad.net/bugs/2170285) - see has_2170285_fix().
      if chapter_page_breaks and calibre_helper.has_2170285_fix():
        logging.info("Skipping 2-column chapter merge, calibre already contains the 2170285 fix.")
      else:
        max_ch = 6 if chapter_page_breaks else 1000
        for script in scripts:
          if script is None:
            _epub_2col = epub_path_min_2cols
          else:
            _epub_2col = os.path.join(os.path.dirname(epub_path_min_2cols), script, os.path.basename(epub_path_min_2cols))
          if os.path.exists(_epub_2col):
            merge_chapter_files(epub_path=_epub_2col, max_files_per_chapter=max_ch)


  make_deprecated = False

  if make_deprecated:  
    if regex.match(overwrite, "kobo"):
      epub_for_kobo(epub_path=epub_path)


    if regex.match(overwrite, "azw"):
      calibre_helper.to_azw3(epub_path=epub_path, metadata=metadata)

  return epub_path


def make_script_epubs(epub_path, md_path, metadata: dict[Any, Any], pandoc_extra_args: list[str], scripts: list[Any]):
  pandoc_from_md_file(md_path=md_path, dest_path=epub_path, metadata=metadata, pandoc_extra_args=pandoc_extra_args)
  _fix_details_in_epub(epub_path=epub_path)
  for script in scripts:
    script_dir = os.path.join(os.path.dirname(epub_path), script)
    md_path = os.path.join(script_dir, os.path.basename(md_path))
    epub_path = os.path.join(script_dir, os.path.basename(epub_path))
    os.makedirs(script_dir, exist_ok=True)
    pandoc_from_md_file(md_path=md_path, dest_path=epub_path, metadata=metadata, pandoc_extra_args=pandoc_extra_args)
    _fix_details_in_epub(epub_path=epub_path)
    

def make_epubs_recursively(source_dir, out_path, recursion_depth=None, dry_run=False, cleanup=True, *args, **kwargs):
  from doc_curation.ebook import make_all
  if out_path is None:
    out_path = source_dir
  if recursion_depth is not None:
    for subdir in os.listdir(source_dir):
      subdir_path = os.path.join(source_dir, subdir)
      if os.path.isdir(subdir_path):
        if recursion_depth > 0:
          make_epubs_recursively(source_dir=subdir_path, out_path=os.path.join(out_path, subdir), recursion_depth=recursion_depth - 1, dry_run=dry_run, cleanup=False, *args, **kwargs)


  make_all(source_dir=source_dir, out_path=out_path, cleanup=cleanup, *args, **kwargs)


def epub_for_kobo(epub_path: str):

  logging.info("\nStep 2: Converting EPUB to KEPUB with kepubify...")
  kepubify_command = ['/home/vvasuki/go/bin/kepubify', epub_path, "-o", os.path.dirname(epub_path)]

  import subprocess
  result = subprocess.run(kepubify_command, capture_output=True, text=True)

  kepub_path = epub_path.replace(".epub", ".kepub.epub")
  if result.returncode == 0:
    logging.info(f"Successfully created '{kepub_path}'!")
  else:
    logging.error("Error during kepubify conversion:")
    logging.error(result.stderr)


def _fix_details_in_epub(epub_path: str):
  """
  Post-process an EPUB to convert <details ... open> into <details ... open="open">.
  Ensures 'mimetype' stays first and uncompressed as per EPUB spec.

  Pure zip/text logic is delegated to the Rust extension (`doc_curation._core`).
  """
  if not os.path.isfile(epub_path):
    logging.warning(f"EPUB not found for post-process: {epub_path}")
    return
  from doc_curation._core import ebook_epub_fix_details_in_epub as _fix
  changed = _fix(str(epub_path))
  if changed:
    logging.info(f"Normalized <details open> in EPUB: {epub_path}")


def epub_for_kobo(epub_path: str):

  logging.info("\nStep 2: Converting EPUB to KEPUB with kepubify...")
  kepubify_command = ['/home/vvasuki/go/bin/kepubify', epub_path, "-o", os.path.dirname(epub_path)]

  import subprocess
  result = subprocess.run(kepubify_command, capture_output=True, text=True)

  kepub_path = epub_path.replace(".epub", ".kepub.epub")
  if result.returncode == 0:
    logging.info(f"Successfully created '{kepub_path}'!")
  else:
    logging.error("Error during kepubify conversion:")
    logging.error(result.stderr)
