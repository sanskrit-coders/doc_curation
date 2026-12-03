import logging
import os
from shutil import copyfile
from indic_transliteration import sanscript
import regex
from doc_curation.md import content_processor
from doc_curation.md.content_processor import details as details_helper, embed_helper
from doc_curation.md.content_processor import section_helper  # noqa: F401  # used in commented code
from doc_curation.md.content_processor.footnote import helper as footnote_helper
from doc_curation.md.file import MdFile
from doc_curation.md.library.combination import make_full_text_md



def title_from_path(dir_path):
  tome_match = regex.match("(.+)/(.+?)/sarva-prastutiH|mUlam/", dir_path)
  if tome_match is not None:
    ref_dir = os.path.join(tome_match.group(1), tome_match.group(2))
    title = MdFile(os.path.join(ref_dir, "_index.md")).get_title(omit_chapter_id=False)
    if not regex.match("sarva-prastutiH|mUlam", os.path.basename(dir_path)):
      title = MdFile(os.path.join(dir_path, "_index.md")).get_title(omit_chapter_id=False, ref_dir_for_ancestral_title=ref_dir)
  else:
    title = MdFile(os.path.join(dir_path, "_index.md")).get_title(omit_chapter_id=False)
  return title


def make_script_mds(md_path, scripts):
  for script in scripts:
    script_dir = os.path.join(os.path.dirname(md_path), script)
    script_md_path = os.path.join(script_dir, os.path.basename(md_path))
    os.makedirs(script_dir, exist_ok=True)
    copyfile(md_path, script_md_path)
    md_file = MdFile(script_md_path)
    md_file.transform(content_transformer=lambda c, *args, **kwargs: content_processor.transliterate(c, source_script=sanscript.DEVANAGARI, dest_script=script), dry_run=False)


def prep_full_md(omit_pattern, md_path, overwrite: bool, source_dir, metadata, base_url, appendix=None, detail_to_footnote=False, scripts=[sanscript.ISO]):
  logging.info("=========MD 1========")
  full_md_path = os.path.join(source_dir, "full.md")

  if not os.path.exists(full_md_path) or regex.match(overwrite, "md"):
    full_md_path = make_full_text_md(source_dir=source_dir, omit_pattern=omit_pattern, overwrite=regex.match(overwrite, "md"))
  # copy full_md_path to out_path
  os.makedirs(os.path.dirname(md_path), exist_ok=True)
  from shutil import copyfile
  os.makedirs(os.path.dirname(md_path), exist_ok=True)
  copyfile(full_md_path, md_path)
  # copy directory images to out_path, if it exists.
  if os.path.exists(os.path.join(source_dir, "images")):
    import shutil
    images_dest = os.path.join(os.path.dirname(md_path), "images")
    shutil.copytree(os.path.join(source_dir, "images"), images_dest, dirs_exist_ok=True)
    logging.info(f"Copied images to {images_dest}")

  md_file = MdFile(file_path=md_path)
  book_title = title_from_path(dir_path=source_dir)
  if book_title is not None:
    md_file.set_title(title=book_title, dry_run=False)
  else:
    logging.warning("No title derivable from %s - leaving title unset.", source_dir)

  def _fix_metadata(c, m):
    m.update(metadata)
    return m

  def _fix_content(content, *args, **kwargs):

    if appendix is not None and os.path.exists(appendix):
      md_file_appendix = MdFile(file_path=appendix)
      metadata, content_appendix = md_file_appendix.read()
      content_appendix = f"# Appendix - {metadata['title']}\n\n{content_appendix}"
      logging.info("Strip appendix figures")
      content_appendix = regex.sub(r"(?:^|\n)!\[.*?\]\(.+?\) *\n(\{.+?\})?\n", "", content_appendix)
      # content_appendix = section_helper.fix_headers(content=content_appendix, h1_level=2)
      content = f"{content}\n\n{content_appendix}"
 
    logging.info(f"Fixing links and metadata")
    content = regex.sub(r'(!?\[.*?\]\()../([^\)\s]+)(\))', r'\1\2)', content)
    content = regex.sub(r'(!?\[.*?\]\()/([^\)\s]+)(\))',
                        fr'\1{base_url}/\2)', content)



    logging.info(f"Fixing open details tags for {md_path}")
    content = details_helper.transform_detail_tags_with_soup(content, transformer=details_helper.open_attribute_fixer, details_css="details")
    content = details_helper.transform_details_with_soup(content, title_transformer=lambda x: regex.sub("^विश्वास-प्रस्तुतिः", "वि॰प्र॰", x), title_pattern="विश्वास-प्रस्तुतिः.*", details_css="details")

    content = embed_helper.remove_embeds(content=content)
    content = regex.sub(r" *\.\.\.\{Loading\}\.\.\.", fr"", content)
    
    # The below messes empty lines within details.
    # content = regex.sub(f"({patterns.DEVANAGARI_BLOCK})"], r'<span class="deva">\1</span>', content)
  
    if detail_to_footnote:
      content = details_helper.add_detail_footnotes(content=content, remove_detail=True)

    logging.info("Fixing footnotes")
    content = footnote_helper.to_plain_footnotes(content=content)
    # min md will have links converted to footnotes. Not here.

    return content

  md_file.transform(
    content_transformer=_fix_content, metadata_transformer=_fix_metadata,
    dry_run=False)

  make_script_mds(md_path=md_path, scripts=scripts)
  return md_file


def make_min_full_md(md_path: str, source_dir, detail_pattern_to_remove, detail_pattern_to_extract=".*सर्वाष्", details_pattern_to_prefix=None, scripts=[sanscript.ISO], md_filter=None):
  """ This is used to make pdfs (via epubs) for printing.
  
  :param md_path: 
  :param source_dir: 
  :param detail_pattern_to_remove: 
  :param detail_pattern_to_extract: 
  :param details_pattern_to_prefix: 
  :param md_filter: Optional callable(content: str) -> str applied before detail extraction/formatting.
  :return: 
  """
  logging.info("=========MD 2========")
  md_path_min = md_path.replace(".md", "_min.md")
  copyfile(md_path, md_path_min)
  md_file_min = MdFile(file_path=md_path_min)

  def _fix_content(content, *args, **kwargs):
    if md_filter is not None:
      content = md_filter(content)

    if detail_pattern_to_remove:
      content = details_helper.detail_remover(content=content,title_pattern=detail_pattern_to_remove,details_css="details")
      logging.info(f"Removed <details> {detail_pattern_to_remove} tags from {md_path_min}")

    if detail_pattern_to_extract:
      content = details_helper.dedetailsify(content, title_maker=lambda x: "", title_pattern=detail_pattern_to_extract)
    if details_pattern_to_prefix is not None:
      content = details_helper.dedetailsify(content, title_pattern=details_pattern_to_prefix)
    # Open all details.
    content = regex.sub(r"<details>", r"<details open=\"\">", content, flags=regex.MULTILINE)
    content = content.replace("विस्तारः (द्रष्टुं नोद्यम्)", "विस्तारः")

    content = footnote_helper.add_for_links(content=content)
    logging.info(f"Added link-footnotes for {md_path_min}")
    logging.info("Fixing footnotes")
    content = footnote_helper.to_plain_footnotes(content=content)
    return content
  md_file_min.transform(
    content_transformer=_fix_content,
    dry_run=False)
  make_script_mds(md_path=md_path_min, scripts=scripts)


def remove_full_mds(source_dir):
  for dirpath, dirnames, filenames in os.walk(source_dir):
    if "full.md" in filenames:
      os.remove(os.path.join(dirpath, "full.md"))
  logging.info(f"Removed {os.path.join(dirpath, 'full.md')} etc..")
