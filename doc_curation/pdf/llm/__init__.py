from md_curation.content_processor.footnote import helper as footnote_helper
from md_curation.file import MdFile
from md_curation.library import metadata_helper


def pymupdf_to_markdown(pdf_path, md_path):
  import pymupdf4llm

  content = pymupdf4llm.to_markdown(pdf_path)
  content = footnote_helper.fix_sup_footnotes(content)
  md_file = MdFile(file_path=md_path)
  md_file.dump_to_file(content=content, metadata={"title": "UNK"}, dry_run=False)
  metadata_helper.set_title_from_filename(md_file=md_file, dry_run=False)


