from doc_curation.ebook import calibre_helper
from doc_curation.md.file import MdFile
from indic_transliteration import sanscript
import glob, json, os, regex


def _manifest_released_paths(start_dir: str) -> set[str]:
  """Collect absolute paths of files already recorded in an ancestor books_manifest.json."""
  cur = os.path.abspath(start_dir)
  while True:
    manifest_path = os.path.join(cur, "books_manifest.json")
    if os.path.exists(manifest_path):
      try:
        with open(manifest_path, encoding="utf-8") as f:
          data = json.load(f)
        return {os.path.abspath(os.path.join(cur, rel)) for rel in data.keys()}
      except Exception:
        return set()
    parent = os.path.dirname(cur)
    if parent == cur:
      return set()
    cur = parent


def make_script_pdfs(epub_path, scripts, booklets, metadata, overwrite=".*", chapter_page_breaks=True, *args, **kwargs):
  # Local import: booklet_maker needs extras-only pypdf/reportlab; keep
  # `import doc_curation.ebook` working with a bare `pip install .` (as in CI).
  from doc_curation.ebook.pdf_book import booklet_maker
  overwrite_pdf = bool(regex.match(overwrite, "pdf"))
  released_paths = set() if overwrite_pdf else _manifest_released_paths(os.path.dirname(epub_path))
  for script in scripts:
    if script is None:
      script_dir = os.path.dirname(epub_path)
    else:
      script_dir = os.path.join(os.path.dirname(epub_path), script)
    script_epub_path = os.path.join(script_dir, os.path.basename(epub_path))
    os.makedirs(script_dir, exist_ok=True)
    epub_path_min = script_epub_path.replace(".epub", "_min.epub")
    epub_path_min_notoc = script_epub_path.replace(".epub", "_min_notoc.epub")
    epub_path_min_2cols = script_epub_path.replace(".epub", "_min_notoc_2cols.epub")
    
    # A pdf for online viewing
    online_pdf_path = regex.sub("(_min.*)?.epub", "_a4_online.pdf", epub_path_min)
    if overwrite_pdf or (not os.path.exists(online_pdf_path) and os.path.abspath(online_pdf_path) not in released_paths):
      calibre_helper.to_pdf(epub_path=epub_path_min, paper_size="a4", overwrite=overwrite_pdf, chapter_page_breaks=chapter_page_breaks)

    # Calibre's PDF engine emits a full blank page at the end of every chapter
    # file when the stylesheet uses multi-column layout. Join the 2-column
    # chapters into chunked flows here (also done at EPUB creation time) so
    # this holds even when the EPUBs were built earlier. Skipped once calibre
    # contains Kovid's fix (https://bugs.launchpad.net/bugs/2170285).
    # Local import avoids a circular import via doc_curation.ebook.__init__.
    from doc_curation.ebook.epub import merge_chapter_files
    if os.path.exists(epub_path_min_2cols) and (not chapter_page_breaks or not calibre_helper.has_2170285_fix()):
      merge_chapter_files(epub_path=epub_path_min_2cols, max_files_per_chapter=6 if chapter_page_breaks else 1000)
  
    # Not moving TOC here - https://bugs.launchpad.net/calibre/+bug/2141822
    # Instead setting init_note later.
    a4_path = regex.sub("(_min.*)?.epub", "_a4.pdf", epub_path_min_2cols)
    if overwrite_pdf or (not os.path.exists(a4_path) and os.path.abspath(a4_path) not in released_paths):
      a4_path = calibre_helper.to_pdf(epub_path=epub_path_min_2cols, paper_size="a4", move_toc=True, overwrite=overwrite_pdf, chapter_page_breaks=chapter_page_breaks)
    a5_path = regex.sub("(_min.*)?.epub", "_a5.pdf", epub_path_min_notoc)
    if overwrite_pdf or (not os.path.exists(a5_path) and os.path.abspath(a5_path) not in released_paths):
      a5_path = calibre_helper.to_pdf(epub_path=epub_path_min_notoc, paper_size="a5", move_toc=True, overwrite=overwrite_pdf, chapter_page_breaks=chapter_page_breaks)
  
    for booklet in booklets:
      sig_pages = None
      split_locus = None
      dup = False
      page_size = None
      if isinstance(booklet, dict):
        page_size = booklet.get("page_size")
        sig_pages = booklet.get("sig_pages")
        split_locus = booklet.get("split_locus")
        dup = bool(booklet.get("dup", False)) or "dup" in str(booklet.get("mode", ""))
        if page_size is None:
          for v in booklet.values():
            if isinstance(v, str) and ("a4" in v or "a5" in v):
              page_size = v
              break
        # Allow dict page_size like "a4_91:160" (mirroring the string form).
        if isinstance(page_size, str) and "_" in page_size and sig_pages is None and split_locus is None:
          ps, sig_spec = page_size.split("_", 1)
          page_size = ps.strip()
          sig_spec = sig_spec.strip()
          try:
            if ":" in sig_spec:
              sig_pages = [int(x) for x in sig_spec.split(":") if str(x).strip() != ""]
            else:
              sig_pages = [int(sig_spec)]
          except ValueError:
            split_locus = sig_spec
      else:
        booklet_str = str(booklet)
        dup = "dup" in booklet_str
        if "_" in booklet_str:
          page_size, sig_spec = booklet_str.split("_", 1)
          sig_spec = sig_spec.strip()
          # Numeric sig pages by default; fall back to split_locus.
          try:
            if ":" in sig_spec:
              sig_pages = [int(x) for x in sig_spec.split(":") if str(x).strip() != ""]
            else:
              sig_pages = [int(sig_spec)]
          except ValueError:
            split_locus = sig_spec
            sig_pages = None
        else:
          page_size = booklet_str
      page_size_str = str(page_size) if page_size is not None else str(booklet)

      if "a4" in page_size_str:
        existing_booklets = glob.glob(a4_path.replace(".pdf", "_*booklet.pdf"))
        if overwrite_pdf or (not existing_booklets and os.path.exists(a4_path)):
          booklet_maker.to_booklet(input_pdf_path=a4_path, output_pdf_path=None, sig_pages=sig_pages, split_locus=split_locus, signature_title="Part ", metadata=metadata)
      elif "a5" in page_size_str and dup:
        dup_path = a5_path.replace(".pdf", "_dup_booklet.pdf")
        if overwrite_pdf or (not os.path.exists(dup_path) and os.path.exists(a5_path)):
          booklet_maker.duplicated_booklet(input_pdf_path=a5_path, output_pdf_path=None, metadata=metadata)

    make_deprecated = False
    if make_deprecated:
      from doc_curation.ebook.pdf_book import latex
      a5_latex_path = regex.sub("(_min.*)?.epub", f"_A5.latex", epub_path_min_notoc)
      md_path_min = epub_path_min.replace("_min.epub", "_min.md")
      (metadata, content) = MdFile(md_path_min).read()
      latex_body = latex.from_md(content=content)
      latex.to_pdf(latex_body=latex_body, dest_path=a5_path.replace(".pdf", "_latex_local.pdf"), metadata=metadata)




def from_epub(epub_path, scripts=[sanscript.ISO], overwrite=".*", chapter_page_breaks=True, *args, **kwargs):
  make_script_pdfs(epub_path=epub_path, scripts=[None] + scripts, overwrite=overwrite, chapter_page_breaks=chapter_page_breaks, *args, **kwargs)
