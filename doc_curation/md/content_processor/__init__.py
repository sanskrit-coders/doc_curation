import logging
from markdown_it import MarkdownIt


import regex
from bs4 import BeautifulSoup, NavigableString
from indic_transliteration import sanscript

# Mute markdown-it core and individual rule loggers (code, fence, blockquote, etc.)
markdown_loggers = [
  "markdown_it", "code", "fence", "blockquote", "hr",
  "list", "reference", "html_block", "heading"
]

for name in markdown_loggers:
  logger = logging.getLogger(name)
  logger.setLevel(logging.WARNING)
  logger.propagate = False

def transliterate(text, source_script=sanscript.IAST, dest_script=sanscript.DEVANAGARI, aksharamukha_pre_options=None, aksharamukha_post_options=None, *args, **kwargs):
  if source_script.lower().startswith("tamil"):
    from indic_transliteration import aksharamukha_helper
    if source_script.lower() == sanscript.TAMIL_SUB:
      text = sanscript.SCHEMES[sanscript.TAMIL].transliterate_subscripted(text=text, _to=dest_script)
    if dest_script in [sanscript.OPTITRANS]:
      c = aksharamukha_helper.transliterate_tamil(text=text, dest_script=sanscript.DEVANAGARI)
      c = sanscript.transliterate(data=c, _from=sanscript.DEVANAGARI, _to=dest_script)
    else:
      dest_script = dest_script.capitalize()
      c = aksharamukha_helper.transliterate_tamil(text=text, dest_script=dest_script)
  else:
    text = regex.sub(r"(?<=\+\+\+\()(.+?)(?=\)\+\+\+)", r"{{\1}}", text)
    # Quotes should not be mistaken for transliteration togglers. 
    text = regex.sub(r"(?<=\n|^)>", r"≫", text)

    if sanscript.SCHEMES[source_script].is_roman:
      from doc_curation.md.content_processor.details.common import replace_detail_blocks
      def _protect_eng_detail(block):
        open_tag = block.raw[:block.open_end - block.start]
        close_tag = block.raw[block.close_start - block.start:]
        return f"{open_tag}<summary>{{{{{block.title_raw}}}}}</summary>{{{{{block.body_raw}}}}}{close_tag}"
      text = replace_detail_blocks(
        text,
        _protect_eng_detail,
        title_pattern=r".*Eng.*",
        skip_js_includes=False,
        recursive=True,
      )
    c = sanscript.transliterate(text, source_script, dest_script, suspend_on=set(("<", "{{")), suspend_off=set((">", "}}")))
    if not sanscript.SCHEMES[dest_script].is_roman:
      c = sanscript.SCHEMES[dest_script].dot_for_numeric_ids(c)
    c = c.replace("{{", "").replace("}}", "")
    c = c.replace("≫", ">")
  if dest_script == sanscript.DEVANAGARI:
    c = regex.sub("(?<=[ँ-ॿ]):", "-", c)
    c = regex.sub(r"\\?[\|।] *\\?[\|।]", "॥", c)
    c = regex.sub(r"\\?[\|।]", "।", c)
  return c


def separate_tamil(text, *args, **kwargs):
  text = regex.sub(r"(?<=[^ஂ-௺\s\*])([ஂ-௺]+ *)+", r" (\g<0>) ", text)
  return text


def replace_texts(md_file, patterns, replacement, flags=0, dry_run=False):
  logging.info("Processing %s", md_file.file_path)
  [metadata, content] = md_file.read()
  for text_pattern in patterns:
    content = regex.sub(text_pattern, replacement, content, flags=flags)
  md_file.replace_content_metadata(new_content=content, dry_run=dry_run)


def _make_content_from_soup(soup):
  new_content = ""
  for x in soup.select_one("body").contents:
    if isinstance(x, NavigableString):
      x = str(x).replace("<", "&lt;")
    new_content = new_content + str(x)
  new_content = new_content.replace("&amp;", "&").replace("&gt;", ">").replace("open=\"\"", "open")
  new_content = regex.sub("(?<=</(details|div)>)\n?(?=<(details|div))", "\n\n", new_content)
  new_content = regex.sub("\n\n+", "\n\n", new_content)
  return new_content

def _soup_from_content(content, metadata=None):
  strange_lt_sign = regex.search("<(?! *[/dsiahfu!])", content)
  if strange_lt_sign is not None:
    if metadata is None:
      metadata = {}
      metadata['_file_path'] = "UNK"
    logging.warning(f"Not confident about content in {metadata['_file_path']} at {strange_lt_sign.start()}, before {content[strange_lt_sign.start():strange_lt_sign.start()+16]} - returning")
    return None
  soup = BeautifulSoup(f"<body>{content}</body>", features="html.parser")
  return soup


def fix_special_tags(content):
  # Underline
  ## Used for Google docs to markdown plugin outputs.
  content = regex.sub(r"<span style=\"text-decoration:underline;\">([\s\S]+?)</span>", r"<u>\1</u>", content)
  content = regex.sub(r'<p style="text-align: right">([\s\S]+?)</p>', r"\1", content)
  content = regex.sub(r'<strong>([\s\S]+?)</strong>', r"**\1**", content)
  
  return content


def remove_links(content):
  content = regex.sub(r"\[(.+?)\]\(.+?\)", r"\1", content)
  return content


def fix_bold_italics(content):
  def _fix_markup(content, toggler_pattern, uniform_markup):
    content = regex.sub(toggler_pattern, "≼", content)
    content = list(content)
    markup_status = False
    for i in range(0, len(content)):
      if content[i] in ["≼"]:
        if markup_status == False:
          markup_status = True
        else:
          markup_status = False
          content[i] = '≽'
    content = "".join(content)
    content = regex.sub(r"(\s*)≽", rf"{uniform_markup}\1", content)
    content = regex.sub(r"≼(\s*)", rf"\1{uniform_markup}", content)
    return content
  content = _fix_markup(content=content, toggler_pattern=r"\*\*|__", uniform_markup="**")
  
  # Fix lists and italics
  content = regex.sub(r"(?<=^|\n)\* ", "- ", content)
  content = _fix_markup(content=content, toggler_pattern=r"(?<=[^\*_]|^)(\*|_)(?=[^\*_]|$)", uniform_markup="_")
  return content


def fix_private_use_roman(content):
  new_content = ""
  for c in content:
    if ord(c) >= ord("") and ord(c) <= ord("Z") - ord("A") + ord(""):
      new_content += chr(ord(c)- ord("") + ord("A"))
    else:
      new_content += c
  return new_content


def get_quasi_section_int_map(content, pattern, use_ordinal=False):
  """
  
  :param content: 
  :param pattern: Pattern to find with an int id. Common patterns:
      (?<=\\n|^)([\\d०-९೦-೯]+).+\n
  :return: 
  """
  source_matches = list(regex.finditer(pattern, content, flags=regex.DOTALL))
  source_match_map = {}
  for ordinal, source_match in enumerate(source_matches):
    if not use_ordinal:
      index_str = sanscript.transliterate(source_match.groups()[-1], _to=sanscript.IAST)
      if index_str.isnumeric():
        source_match_map[int(index_str)] = source_match
      else:
        logging.warning("Could not get index for: %s", source_match.group())
    else:
      source_match_map[ordinal] = source_match
  logging.info(f"Got {len(source_match_map)} source matches ")
  return source_match_map


def extract_codeblock(text: str, index: int = 0) -> str:
  codeblocks = [
    token.content
    for token in MarkdownIt().parse(text)
    if token.type == "fence"
  ]

  try:
    return codeblocks[index]
  except IndexError:
    raise ValueError(
      f"Only {len(codeblocks)} code block(s) found; index {index} is out of range"
    )