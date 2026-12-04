import logging
import os

import regex
from doc_curation.ebook.epub import epub_from_md_file


from doc_curation.ebook import pandoc_helper, md_book
from doc_curation.ebook.pdf_book import pdf_maker


def get_book_path(source_dir, out_path):
  book_name = os.path.basename(source_dir)
  if book_name in ["sarva-prastutiH", "sa-sUtra-prastutiH", "mUlam"]:
    source_dir = os.path.dirname(source_dir)
    book_name = os.path.basename(source_dir)
  book_path = out_path
  if book_name not in book_path or book_name.split("_")[-1] not in book_path:
    book_path = os.path.join(out_path, book_name)
  book_path = os.path.join(book_path, os.path.basename(book_path))
  return book_path


def from_dir(source_dir, out_path, omit_pattern=None, pandoc_extra_args=None, dest_format="html", appendix=None, cleanup=True, overwrite=".*"):

  make_all(source_dir=source_dir, out_path=out_path, omit_pattern=omit_pattern, converter=lambda x,y: pandoc_helper.pandoc_from_md_file(x, y, dest_format=dest_format, pandoc_extra_args=pandoc_extra_args, appendix=appendix), dest_format=dest_format, cleanup=cleanup, overwrite=overwrite)


def make_out_path(author, dir_path, out_path=f"/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/"):
  if author is not None:
    out_path = os.path.join(out_path, author)
  tome_match = regex.match("(.+)/(.+?)/sarva-prastutiH|mUlam/", dir_path)
  if tome_match is not None:
    tome = tome_match.group(2)
    out_path = os.path.join(out_path, tome)
  return out_path


def make_all(source_dir, out_path, omit_pattern=None, css_path=None, metadata=None, file_split_level=4, toc_depth=6,
             overwrite=".*", appendix=None, detail_pattern_to_extract=".*सर्वाष् .*", detail_pattern_to_remove=r"मूलम्.*", details_pattern_to_prefix=r".*",
             scripts=None, booklets=None, cleanup=True, md_filter=None, chapter_page_breaks=True):



  if metadata is None:
    metadata = {}
  if booklets is None:
    booklets = ["a4"]
  if scripts is None:
    scripts = []
  src_full_md_path = os.path.join(source_dir, "full.md")
  epub_path = get_book_path(source_dir, out_path) + ".epub"
  md_path = get_book_path(source_dir, out_path) + ".md"
  md_path_min = md_path.replace(".md", "_min.md")

  if not os.path.exists(md_path) or regex.match(overwrite, "md"):
    md_file = md_book.prep_full_md(omit_pattern=omit_pattern, md_path=md_path, overwrite=overwrite, source_dir=source_dir, metadata=metadata, base_url="https://vishvAsa.github.io", appendix=appendix)
    if cleanup:
      md_book.remove_full_mds(source_dir)
    md_book.make_min_full_md(md_path=md_path, source_dir=source_dir, detail_pattern_to_extract=detail_pattern_to_extract, detail_pattern_to_remove=detail_pattern_to_remove, details_pattern_to_prefix=details_pattern_to_prefix, md_filter=md_filter)
    overwrite = ".*"
  else:
    from doc_curation.md.file import MdFile
    md_file = MdFile(md_path)
    if not os.path.exists(md_path_min) or regex.match(overwrite, "min_md"):
      md_book.make_min_full_md(md_path=md_path, source_dir=source_dir, detail_pattern_to_extract=detail_pattern_to_extract, detail_pattern_to_remove=detail_pattern_to_remove, details_pattern_to_prefix=details_pattern_to_prefix, md_filter=md_filter)
  metadata, _ = md_file.read()



  # Always (re)build the no-TOC/2-column EPUBs when PDFs are requested: the
  # PDF stage converts _min_notoc_2cols.epub, which may be missing or stale
  # even if the main EPUB is fresh.
  if os.path.exists(epub_path) and not regex.match(overwrite, "epub"):
    logging.info(f"Skipping {epub_path} as it already exists.")
  else:
    epub_from_md_file(md_path=md_path, epub_path=epub_path, metadata=metadata, file_split_level=file_split_level, toc_depth=toc_depth, css_path=css_path, scripts=scripts, overwrite=overwrite, chapter_page_breaks=chapter_page_breaks)
    # Enable downstream artifacts recreation when EPUB was built/rebuilt
    overwrite = ".*"

  if regex.match(overwrite, "pdf") or regex.match(overwrite, "missing"):
    pdf_maker.from_epub(epub_path=epub_path, scripts=scripts, booklets=booklets, metadata=metadata, overwrite=overwrite, chapter_page_breaks=chapter_page_breaks)

