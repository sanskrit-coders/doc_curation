import codecs
import itertools
import logging
import os
import unicodedata
from typing import Tuple, Dict

import regex
import toml
import yamldown

# Remove all handlers associated with the root logger object.
from curation_utils import file_helper
from indic_transliteration import sanscript

for handler in logging.root.handlers[:]:
  logging.root.removeHandler(handler)
logging.basicConfig(
  level=logging.DEBUG,
  format="%(levelname)s:%(asctime)s:%(module)s:%(lineno)d %(message)s")

CHUNK_SIZE = 2000

from collections import OrderedDict


def order_metadata(metadata):
  # Create an OrderedDict with "title" first if it exists
  ordered_metadata = OrderedDict()
  if "title" in metadata:
    ordered_metadata["title"] = metadata.pop("title")

  # Add remaining items in the original order
  ordered_metadata.update(metadata)

  return ordered_metadata


class MdFile(object):
  YAML = "yaml"
  TOML = "toml"

  def __init__(self, file_path: object, frontmatter_type: object = None) -> object:
    self.file_path = str(file_path)
    self.frontmatter_type = frontmatter_type

  def __repr__(self):
    return str(self.file_path)

  def _read_yml_md_file(self) -> Tuple[Dict, str]:
    metadata = {}
    content = ""
    if os.path.exists(self.file_path):
      with codecs.open(self.file_path, "r", 'utf-8') as file:
        if file.readline().strip() == "---":
          file.seek(0)
          full_content = file.read()
          full_content = regex.sub("^--- *\n", "---\n", full_content)
          full_content = regex.sub("\n--- *\n", "\n---\n", full_content)
          try:
            import io
            (metadata, content) = yamldown.load(io.StringIO(full_content))
          except Exception as e:
            logging.fatal("Error in %s: %s" % (self.file_path, str(e)))
        else:
          file.seek(0)
          content = file.read()
        # logging.info((metadata, content))
        if metadata is None: metadata = {}
    metadata['_file_path'] = self.file_path
    return (metadata, content)

  def _read_toml_md_file(self) -> Tuple[Dict, str]:
    metadata = {}
    content = ""
    if os.path.exists(self.file_path):
      with codecs.open(self.file_path, "r", 'utf-8') as file:
        first_line = file_helper.clear_bad_chars(file.readline()).strip()
        if first_line == "+++":
          file.seek(0)
          lines = file.readlines()
          lines = [file_helper.clear_bad_chars(line) for line in lines]
          toml_lines = itertools.takewhile(lambda x: x.strip() != "+++", lines[1:])
          from toml import TomlDecodeError
          try:
            metadata = toml.loads("".join(toml_lines))
          except TomlDecodeError as e:
            logging.fatal("Error in %s: %s" % (self.file_path, str(e)))
          content_lines = list(itertools.dropwhile(lambda x: x.strip() != "+++", lines[1:]))
          content = "".join(content_lines[1:])
          # logging.info((toml, content))
          if metadata is None: metadata = {}
        else:
          logging.warning("No front-matter found.")
          file.seek(0)
          content = file.read()
    metadata['_file_path'] = self.file_path 
    return (metadata, content)

  def get_frontmatter_type(self):
    with open(self.file_path, 'r') as fin:
      first_line = fin.readline().strip()
      if first_line.strip() == "---":
        return MdFile.YAML
      elif first_line.strip() == "+++":
        return MdFile.TOML
      else:
        return None

  def read(self) -> Tuple[Dict, str]:
    # Clean bad chars in memory and write back ONLY on actual change:
    # a plain read must not rewrite the file (mtime churn on every touch).
    try:
      with open(self.file_path, "r", encoding="utf-8") as _text_file:
        _raw_text = _text_file.read()
    except Exception:
      # Undecodable bytes etc: fall back to legacy in-place cleanup.
      file_helper.clear_bad_chars_in_file(file_path=self.file_path, dry_run=False)
    else:
      _clean_text = file_helper.clear_bad_chars(s=_raw_text)
      if _clean_text != _raw_text:
        with open(self.file_path, "w", encoding="utf-8") as _text_file:
          _text_file.write(_clean_text)
    actual_frontmatter_type = self.get_frontmatter_type()
    if self.frontmatter_type is None:
      self.frontmatter_type = actual_frontmatter_type
    elif self.frontmatter_type != actual_frontmatter_type:
      logging.info(
        "Frontmatter type mismatch: field value %s vs actual %s. Using the latter, but not updating field value.",
        self.frontmatter_type, actual_frontmatter_type)
    if actual_frontmatter_type == MdFile.YAML:
      return self._read_yml_md_file()
    elif actual_frontmatter_type == MdFile.TOML:
      return self._read_toml_md_file()
    elif actual_frontmatter_type == None:
      self.frontmatter_type = MdFile.TOML
      with open(self.file_path, 'r') as fin:
        content = fin.read()
      return ({}, content)

  def get_title(self, omit_chapter_id=False, omit_plus=True, ref_dir_for_ancestral_title=None):
    (metadata, content) = self.read()
    if not isinstance(metadata, dict):
      logging.fatal(f"Crazy metadata - {self.file_path}")
    title = metadata.get("title", None)
    if title is None:
      # Do NOT stringify to "None" - callers must be able to tell a missing
      # title apart from a literal one.
      return None
    title = str(title)  # Might be mistakenly numeric!
    if ref_dir_for_ancestral_title is not None:
      while ref_dir_for_ancestral_title.endswith("/"):
        ref_dir_for_ancestral_title = ref_dir_for_ancestral_title[:-1]
      from doc_curation.md.library import arrangement
      parent_md = arrangement.get_parent_md(md_file=self)
      if parent_md is not None:
        parent_dir = os.path.dirname(parent_md.file_path)
        if parent_dir != ref_dir_for_ancestral_title:
          parent_title = parent_md.get_title(omit_chapter_id=omit_chapter_id,
                                             ref_dir_for_ancestral_title=ref_dir_for_ancestral_title)
          if parent_title is not None:
            title = "%s - %s" % (parent_title, title)
            title = regex.sub(r"(?:^| )\+", "", title)

    if omit_plus and title.startswith("+"):
      title = title[1:]

    if omit_chapter_id and title is not None:
      title = regex.sub(r"^[+०-९\d]+ *", "", title)
    return title

  def has_title(self):
    """True when frontmatter declares a non-empty title.

    Cheap pre-check for bulk runs, without the string-postprocessing in
    :meth:`get_title`.
    """
    (metadata, content) = self.read()
    if not isinstance(metadata, dict):
      return False
    title = metadata.get("title", None)
    return title is not None and str(title).strip() != ""

  def get_index_basename(self, index_position=0):
    base_name = os.path.basename(self.file_path)
    try:
      index = int(base_name.replace(".md", "").split("_")[index_position])
      name_list = base_name.split("_")
      del name_list[index_position]
      base_name = "_".join(name_list)
      return (index, base_name)
    except ValueError:
      logging.warning(f"Skipping file with irregular index- {self.file_path}")
      return (None, base_name)

  def dump_mediawiki(self, outpath=None, dry_run=False):
    (metadata, content) = self.read()
    import pypandoc
    output = pypandoc.convert_text(content, 'mediawiki', format='md')
    if outpath is None:
      outpath = self.file_path.replace(".md", ".wiki")
    if not dry_run:
      with codecs.open(outpath, "w", 'utf-8') as out_file_obj:
        chunks = [output[i:i + CHUNK_SIZE] for i in range(0, len(output), CHUNK_SIZE)]
        for chunk in chunks:
          out_file_obj.write(chunk)
    else:
      logging.info(output)

  def _dump_to_file_yamlmd(self, metadata, content, dry_run):
    logging.info(self.file_path)
    if not dry_run:
      os.makedirs(os.path.dirname(self.file_path), exist_ok=True)
      with codecs.open(self.file_path, "w", 'utf-8') as out_file_obj:
        import yaml
        if len(metadata) == 0:
          yamlout = ""
        else:
          import json
          json_str = json.dumps(metadata, indent=2)
          regular_dict = json.loads(json_str)
          yamlout = yaml.dump(regular_dict, default_flow_style=False, indent=2, allow_unicode=True, width=1000)
        dump = "---\n{metadata}\n---\n{markdown}".format(metadata=yamlout, markdown=content)
        chunks = [dump[i:i + CHUNK_SIZE] for i in range(0, len(dump), CHUNK_SIZE)]
        for chunk in chunks:
          out_file_obj.write(chunk)
        # out_file_obj.write(yamldown.dump(metadata, content)) has a bug - https://github.com/dougli1sqrd/yamldown/issues/5
    else:
      logging.info(metadata)
      # logging.info(content)

  def _dump_to_file_tomlmd(self, metadata, content, dry_run):
    # logging.info(self.file_path)
    if not dry_run:
      os.makedirs(os.path.dirname(self.file_path), exist_ok=True)
      with codecs.open(self.file_path, "w", 'utf-8', errors='strict') as out_file_obj:
        import toml
        tomlout = toml.dumps(metadata)
        markdown = content if isinstance(content, str) else str(content)
        dump = f"+++\n{tomlout}+++\n{markdown}"
        # Normalize to canonical composed form to avoid inconsistent encodings of the same graphemes
        dump = unicodedata.normalize("NFC", dump)
        if not dump.endswith("\n"):
          dump += "\n"
        chunks = [dump[i:i + CHUNK_SIZE] for i in range(0, len(dump), CHUNK_SIZE)]
        for chunk in chunks:
          out_file_obj.write(chunk)
    else:
      logging.info(metadata)
      # logging.info(content)

  def dump_to_file(self, metadata, content, dry_run, silent=False):
    if not silent:
      logging.info("Writing %s", self.file_path)
    content = file_helper.clear_bad_chars(content)
    if len(metadata) > 0:
      metadata = order_metadata(metadata=metadata)
      if "_file_path" in metadata:
        del metadata["_file_path"]
      if self.frontmatter_type is None:
        self.frontmatter_type = MdFile.TOML  # Default
      if self.frontmatter_type == MdFile.YAML:
        self._dump_to_file_yamlmd(metadata, content, dry_run)
      elif self.frontmatter_type == MdFile.TOML:
        self._dump_to_file_tomlmd(metadata, content, dry_run)
    else:
      if not dry_run:
        os.makedirs(os.path.dirname(self.file_path), exist_ok=True)
        with codecs.open(self.file_path, "w", 'utf-8') as out_file_obj:
          chunks = [content[i:i + CHUNK_SIZE] for i in range(0, len(content), CHUNK_SIZE)]
          for chunk in chunks:
            out_file_obj.write(chunk)

  def set_title(self, title, overwrite=True, dry_run=False):
    if self.file_path.endswith("_index.md") and not title.startswith("+"):
      title = f"+{title}"
    self.set_frontmatter_field_value(field_name="title", value=title, overwrite=overwrite, dry_run=dry_run)

  def set_frontmatter_field_value(self, field_name, value, overwrite=True, dry_run=False):
    if not os.path.exists(self.file_path):
      if not dry_run:
        self.dump_to_file(metadata={field_name: value}, content="", dry_run=dry_run)
      else:
        logging.info(f"Setting {field_name}: {value} of {self.file_path}" )
      return
    metadata, content = self.read()
    if field_name in metadata:
      if metadata[field_name] == value:
        return
      current_value = metadata[field_name]
      if field_name == "title":
        current_value = regex.sub(r"^\+?[\d ०-९೦-೯]", "", current_value)
      elif current_value != "" and not overwrite:
        return
    logging.info(f"Setting %s: %s (← %s) of {self.file_path}", field_name, value, metadata.get(field_name, "None"))
    if not dry_run:
      metadata[field_name] = value
      os.makedirs(os.path.dirname(self.file_path), exist_ok=True)
      self.dump_to_file(metadata=metadata, content=content, dry_run=dry_run)

  def add_to_frontmatter_list(self, field_name, value, dry_run=False):
    """Append a unique value to a frontmatter list attribute."""
    if not os.path.exists(self.file_path):
      logging.info(f"Adding {value} to {field_name} of {self.file_path}")
      if not dry_run:
        self.dump_to_file(metadata={field_name: [value]}, content="", dry_run=dry_run)
      return
    metadata, content = self.read()
    current = metadata.get(field_name)
    if current is None or current == "":
      new_list = [value]
    elif isinstance(current, (list, tuple)):
      new_list = list(current)
      if value not in new_list:
        new_list.append(value)
    else:
      new_list = [current] if current == value else [current, value]
    if new_list == current:
      return
    logging.info(f"Updating %s: %s (← %s) of {self.file_path}", field_name, new_list, current)
    if not dry_run:
      metadata[field_name] = new_list
      parent_dir = os.path.dirname(self.file_path)
      if parent_dir:
        os.makedirs(parent_dir, exist_ok=True)
      self.dump_to_file(metadata=metadata, content=content, dry_run=dry_run)

  def replace_content_metadata(self, new_content=None, new_metadata=None, dry_run=False, silent=False):
    (metadata, content) = ({"title": ""}, "")
    if os.path.exists(self.file_path):
      (metadata, content) = self.read()
    if new_metadata is None:
      new_metadata = metadata
    if new_content is None:
      new_content = content
    if metadata == new_metadata and content == new_content:
      return
    if callable(new_content):
      new_content = new_content(content)
    self.dump_to_file(metadata=new_metadata, content=new_content, dry_run=dry_run, silent=silent)

  def split_to_bits(
      self, source_script=sanscript.DEVANAGARI,
      mixed_languages_in_titles=True,
      bits_dir_url=None,
      maybe_use_dravidian_variant="yes",
      target_frontmantter_type=TOML,
      add_short_title=False,
      deromanize=False,
      start_index=1,
      dry_run=False, max_length=40,
      max_depth=1,
      split_sections_filter=None):
    """Splits this md file into separate files - one for each section.

    When ``max_depth`` is greater than 1 (or ``None`` for unlimited depth) and ``dry_run`` is ``False``,
    each created child file is recursively split further unless ``split_sections_filter(sections, md_file)`` returns ``False``.

    Implementation notes: md parsers oft convert to html or json. Processing that output would be more complicated than what we need here.
    :return:
    """
    from doc_curation.md.content_processor.section_helper import get_lines_till_section, reduce_section_depth, \
      split_to_sections

    # TODO: Fix links upon splitting.
    logging.debug("Processing file: %s", self.file_path)
    if os.path.basename(self.file_path) == "_index.md":
      out_dir = os.path.dirname(self.file_path)
    else:
      out_dir = os.path.join(os.path.dirname(self.file_path), os.path.basename(self.file_path).replace(".md", ""))

    (metadata, content) = self.read()
    lines = content.splitlines(keepends=False)
    (lines_till_section, remaining) = get_lines_till_section(lines)
    sections = split_to_sections(remaining)
    if len(sections) == 0:
      return
    if split_sections_filter is not None and not split_sections_filter(sections, self):
      return

    title_index_pattern = f"%0{len(str(len(sections)))}d"
    section_md_urls = []
    created_paths = set()
    created_children = []
    for section_index, section in enumerate(sections):
      title = section.title
      if title == None:
        title = ""
      if start_index is not None:
        title_index = title_index_pattern % (section_index + start_index)
        if source_script is not None:
          ## Transliterate the number
          title_index = sanscript.transliterate(title_index, sanscript.OPTITRANS, source_script)
        title = "%s %s" % (title_index, title)
      else:
        if deromanize:
          def deromanizer(match):
            import roman
            return str(roman.fromRoman(match.group(1)))

          title = regex.sub(r"^([IVX]+)\.?", deromanizer, title)

      title = title.strip()

      from doc_curation.utils import text_utils
      short_title = text_utils.title_from_text(text=title, num_words=6, target_title_length=24)
      title_in_file_name = title[:max_length]
      if source_script is not None:
        # Fold unicode dashes before sanitizing: older curation_utils releases drop them
        # entirely, turning `१३–१४` into `1314` rather than the expected `13-14`.
        title_for_file_name = regex.sub(r"[–—−‑]", "-", title)
        title_in_file_name = file_helper.get_storage_name(text=title_for_file_name, source_script=source_script,
                                                          maybe_use_dravidian_variant=maybe_use_dravidian_variant,
                                                          mixed_languages_in_titles=mixed_languages_in_titles,
                                                          max_length=max_length)
        # Symbols such as `§` are dropped by clean_file_path, leaving boundary separators
        # (`_1_Die_Handschriften`); strip them so names do not depend on the installed version.
        title_in_file_name = regex.sub(r"^[ _]+|[ _]+$", "", title_in_file_name)
      if title_in_file_name == "":
        raise ValueError(f"title: {title_in_file_name}")
      file_name = file_helper.clean_file_path("%s.md" % title_in_file_name)
      file_path = os.path.join(out_dir, file_name)
      if file_path in created_paths:
        # Disambiguate colliding sanitized/truncated sibling titles instead of overwriting.
        stem, ext = os.path.splitext(file_name)
        suffix_idx = 2
        while os.path.join(out_dir, f"{stem}__{suffix_idx}{ext}") in created_paths:
          suffix_idx += 1
        file_name = f"{stem}__{suffix_idx}{ext}"
        file_path = os.path.join(out_dir, file_name)
      created_paths.add(file_path)
      if bits_dir_url is not None:
        section_md_urls.append(os.path.join(bits_dir_url, file_name.replace(".md", "")))
      section_metadata = {"title": title}
      hashes_to_reduce = section.header_prefix.strip()[:-1]
      section_md = "\n".join(reduce_section_depth(section.lines, hashes_to_reduce=hashes_to_reduce))
      if short_title != title and add_short_title:
        section_metadata["short_title"] = short_title
        section_md = "%s\n\n%s" % (title, section_md)
      md_file = MdFile(file_path=file_path, frontmatter_type=target_frontmantter_type)
      md_file.dump_to_file(metadata=section_metadata, content=section_md, dry_run=dry_run)
      created_children.append((md_file, file_name))

    if bits_dir_url is not None:
      remainder_file_path = self.file_path
    else:
      remainder_file_path = os.path.join(out_dir, "_index.md")
    content = "\n".join(lines_till_section)
    if len(section_md_urls) > 0:
      from doc_curation.md.content_processor.include.model import Include
      section_md_includes = [
        Include(url=url, h1_level=2, include_title=False).to_html_str()
        for url in section_md_urls
      ]
      content = content + "\n" + "\n".join(section_md_includes)
    logging.debug(metadata)
    if "title" not in metadata:
      metadata["title"] = "UNK"
    if not metadata["title"].startswith("+"):
      metadata["title"] = "+" + metadata["title"]
    MdFile(file_path=remainder_file_path, frontmatter_type=target_frontmantter_type).dump_to_file(metadata=metadata,
                                                                                                  content=content,
                                                                                                  dry_run=dry_run)
    if str(self.file_path) != str(remainder_file_path):
      logging.info("Removing %s as %s is different ", self.file_path, remainder_file_path)
      if not dry_run and remainder_file_path != self.file_path:
        os.remove(path=self.file_path)

    if not dry_run and (max_depth is None or max_depth > 1):
      next_depth = None if max_depth is None else max_depth - 1
      for child_md, file_name in created_children:
        next_bits_dir_url = None if bits_dir_url is None else os.path.join(bits_dir_url, file_name.replace(".md", ""))
        child_md.split_to_bits(
          source_script=source_script,
          mixed_languages_in_titles=mixed_languages_in_titles,
          bits_dir_url=next_bits_dir_url,
          maybe_use_dravidian_variant=maybe_use_dravidian_variant,
          target_frontmantter_type=target_frontmantter_type,
          add_short_title=add_short_title,
          deromanize=deromanize,
          start_index=start_index,
          dry_run=dry_run,
          max_length=max_length,
          max_depth=next_depth,
          split_sections_filter=split_sections_filter,
        )

  def transform(self, content_transformer=None, metadata_transformer=None, dry_run=False, *args, **kwargs):
    [metadata, content] = self.read()
    metadata["_file_path"] = self.file_path
    update_needed = False
    if content_transformer is not None:
      content_new = content_transformer(content, metadata=metadata, *args, **kwargs)
      if content_new is None:
        return 
      update_needed |= content.strip() != content_new.strip()
      content = content_new
    if metadata_transformer is not None:
      metadata_new = metadata_transformer(content, metadata.copy(), *args, **kwargs)
      update_needed |= metadata != metadata_new
      metadata = metadata_new
    del metadata["_file_path"]
    if update_needed:
      self.dump_to_file(metadata=metadata, content=content, dry_run=dry_run)

  def append_content_from_mds(self, source_mds, title_format="## %s\n", dry_run=False):
    from doc_curation.md.content_processor import section_helper
    dest_content = ""
    if os.path.exists(self.file_path):
      (_, dest_content) = self.read()
    new_content = dest_content
    for source_md in source_mds:
      (metadata, source_content) = source_md.read()
      source_content = section_helper.fix_headers(source_content, 2)
      title = title_format % metadata["title"]
      new_content += f"\n\n{title}{source_content}"
    if new_content != dest_content:
      self.replace_content_metadata(new_content=new_content, dry_run=dry_run)
