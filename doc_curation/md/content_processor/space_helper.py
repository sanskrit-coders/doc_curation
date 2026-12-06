import regex
from indic_transliteration import sanscript


def remove_fake_linebreaks(content, *args, **kwargs):
  """ Remove linebreaks which are treated as space within a paragraph when markdown is converted to html
  
  :param content: 
  :param args: 
  :param kwargs: 
  :return: 
  """
  # -* account for lists.
  content = regex.sub(r"(?<=\n|^)([^#\-!<\s\[][^\n]+\S) ?\n(?=[^#\-\s>!<])", r"\1 ", content)
  # Join markdown quotation lines
  content = regex.sub(r"(?<=\n|^)(>[^\n]+\S) ?\n(?=>)", r"\1 ", content)
  return content


_TOML_FRONTMATTER_RE = regex.compile(
  r"\A\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$)",
  flags=regex.DOTALL,
)
_STRUCTURAL_START_RE = regex.compile(
  r"^\s*(?:"
  r"</?[A-Za-z][^>]*>"
  r"|#{1,6}\s"
  r"|>"
  r"|\|"
  r"|[-*+]\s"
  r"|\d+[.)]\s"
  r"|\[\^[^\]]+\]:"
  r"|```|~~~"
  r"|(?P<hr>[-*_])(?:\s*(?P=hr)){2,}\s*$"
  r"|\[\[[^\]]+\]\]\s*$"
  r")"
)
_NO_JOIN_PREV_RE = regex.compile(
  r"^\s*(?:"
  r"</?[A-Za-z][^>]*>"
  r"|#{1,6}\s"
  r"|>"
  r"|\|"
  r"|```|~~~"
  r"|(?P<hr>[-*_])(?:\s*(?P=hr)){2,}\s*$"
  r"|\[\[[^\]]+\]\]\s*$"
  r")"
)
_IND_CONT_RE = regex.compile(r"^[ \t]{2,}\S")
_HYPHEN_WRAP_RE = regex.compile(r"[\u0900-\u097FA-Za-z\u00C0-\u024F\u1E00-\u1EFF]-$")


def remove_fake_newlines_safe(text: str) -> str:
  """Collapse non-rendering single newlines between prose lines safely.

  Preserves TOML frontmatter (``+++...+++``), blank lines, Markdown hard breaks
  (``  \\n`` and ``\\\\\\n``), HTML tags, headings, blockquotes, tables, lists,
  footnote definitions, indented continuations, code fences, horizontal rules,
  and standalone ``[[...]]`` markers; collapses word-hyphen line wraps
  (``सत्-\\nशास्त्र`` -> ``सत्-शास्त्र``, ``battle-\\nfield`` -> ``battle-field``)
  without mangling ``--`` or `` -`` dashes.
  """
  if not text:
    return text
  m_fm = _TOML_FRONTMATTER_RE.match(text)
  fm = m_fm.group(0) if m_fm else ""
  body = text[len(fm):]
  if not body:
    return text

  lines = body.split("\n")
  out: list[str] = []
  in_fence = False

  for raw_ln in lines:
    ln = raw_ln[:-1] if raw_ln.endswith("\r") else raw_ln
    if regex.match(r"^\s*(```|~~~)", ln):
      in_fence = not in_fence
      out.append(ln)
      continue
    if in_fence or not out:
      out.append(ln)
      continue

    prev = out[-1]
    if (
      prev.strip() != ""
      and ln.strip() != ""
      and not prev.endswith("  ")
      and not prev.endswith("\\")
      and not _NO_JOIN_PREV_RE.match(prev)
      and not _STRUCTURAL_START_RE.match(ln)
      and not _IND_CONT_RE.match(ln)
    ):
      p = prev.rstrip(" ")
      nxt = ln.lstrip(" ")
      if (
        _HYPHEN_WRAP_RE.search(p)
        and not p.endswith("--")
        and not p.endswith(" -")
      ):
        out[-1] = p + nxt
      else:
        out[-1] = p + " " + nxt
    else:
      out.append(ln)

  return fm + "\n".join(out)


def fix_indented_quotations(content, *args, **kwargs):
  from doc_curation.md.content_processor.footnote import helper as footnote_helper
  # Footnote definitions use indentations - so better to extract those beforehand.
  content, definitions = footnote_helper.extract_definitions(content=content)
  content = regex.sub(r"(?<=\n|^)[ \t]+", r"> ", content)
  # Join the quotation lines
  content = regex.sub(r"(?<=\n|^)(>[^\n]+)\s*\n\n+(?=>)", r"\1  \n", content)
  content = footnote_helper.insert_definitions_near_use(content=content, definitions=definitions)
  return content


def markdownify_newlines(text):
  text = regex.sub(r"(?<=\S)\n(?=\S)", r"  \n", text)
  return text


def dehyphenate_interline_words_devanAgarI(text):
  text = regex.sub("(ाह)-", r"\1 - ", text)
  text = regex.sub(r"(?<=[ँ-९])\- (?=[क-९])", "", text)
  return text


def make_md_verse_lines(text):
  """
  
  खगकूजितजृम्भणैः शनैः तनुजाड्यं जहतीव तन्द्रिलाः ।\n\n\nनगरोपवनस्थपादपाः प्रथमार्कारुणरश्मिचुम्बिताः ॥ १ ॥ 
  to 
  खगकूजितजृम्भणैः शनैः तनुजाड्यं जहतीव तन्द्रिलाः ।  \nनगरोपवनस्थपादपाः प्रथमार्कारुणरश्मिचुम्बिताः ॥ १ ॥
  
  :param text: 
  :return: 
  """
  text = regex.sub(r"(?<=\n|^)([^#-*!<\[>\s][^\n]+\S) *\n+(?=[^#-*\s>!<\[>])", r"\1  \n", text)
  
  # An empty line separating each verse. (But don't mess with quotations)
  text = regex.sub(r"॥ *(?=\n[^>]|$)", r"॥\n", text)
  text = regex.sub("\n\n\n+", "\n\n", text) ## Be careful not to mess with two new lines after detail tag opening.
  return text

def fix_danda_spaces(text):
  from doc_curation.md.content_processor import ocr_helper
  text = ocr_helper.fix_dandas(text)
  text = regex.sub(r"([०-९।॥\.\d]*)॥\s*", r"\1॥\n\n", text)
  text = regex.sub(r"([०-९।\.\d]*)।(?=\S)", r"\1। ", text)
  text = regex.sub(r"। *(?=\n)", r"।  ", text)
  return text


def make_lines_end_with_pattern(content, full_line_pattern):
  lines = content.split("\n")
  lines_out = []
  last_line_complete = True
  for line in lines:
    line = line.rstrip()
    if line == "":
      if last_line_complete:
        lines_out.append(line)
        continue
      else:
        continue
    if line.startswith("#") or regex.match(" *<", line):
      last_line_complete = True
      current_line_complete = True
    else:
      current_line_complete = regex.fullmatch(full_line_pattern, line)
    if not last_line_complete:
      lines_out[-1] = f"{lines_out[-1]} {line}"
    else:
      lines_out.append(line)
    last_line_complete = current_line_complete
  content = "  \n".join(lines_out)
  content = regex.sub(f" *({full_line_pattern})", r"\1  \n", content)
  return content


def dehyphenate_sanskrit_verse_line_endings(content, script=sanscript.DEVANAGARI):
  """
  Fix text like - यस्येमां गां विक्रममेकमाहु-  
  स्तदा नाशंसे विजयाय संजय ॥
  
  
  :param content: 
  :param script: 
  :return: 
  """
  text = sanscript.transliterate(content, _from=script, _to=sanscript.DEVANAGARI)
  dev_scheme = sanscript.SCHEMES[sanscript.DEVANAGARI]
  def nn_replacer(match):
    letters = dev_scheme.split_vyanjanas_and_svaras(match.group(2))
    return "न्" + letters[0] + match.group(1) + dev_scheme.join_strings(letters[1:])
  text = regex.sub("-( *\n *)न्(न.)", nn_replacer, text)
  text = regex.sub("-( *\n *)स्(?=[तथस])", r"स्\1", text)
  text = regex.sub("-( *\n *)श्(?=[चछश])", r"श्\1", text)
  text = regex.sub("-( *\n *)ष्(?=[टठष])", r"ष्\1", text)
  text = regex.sub("(?<=[ि-ौ])-( *\n *)र्(?=[गघङजझञदधनडढणबभमयलवह])", r"र्\1", text)
  def generic_replacer(match):
    letters = dev_scheme.split_vyanjanas_and_svaras(match.group(2))
    return letters[0] + match.group(1) + dev_scheme.join_strings(letters[1:])
  text = regex.sub("-( *\n *)(म.)", generic_replacer, text)
  text = regex.sub("-( *\n *)(र[ि-ौ]?)", generic_replacer, text)
  return sanscript.transliterate(text, _from=sanscript.DEVANAGARI, _to=script)


def make_paras(content, *args, **kwargs):
  lines = content.splitlines(keepends=False)
  lines_out = [""]
  for line in lines:
    line = line.rstrip()
    previous_line = lines_out[-1]
    if line == "":
      lines_out.append(line)
    elif regex.fullmatch(r"^[#>\-\+\*].+",  line):
      if not regex.fullmatch(r"^[#>\-\*].+",  previous_line):
        lines_out.append("")
      lines_out.append(line)
    else:
      if regex.fullmatch(r".+[\.।॥]",  previous_line):
        lines_out.append("")
        lines_out.append(line)
      else:
        if not regex.fullmatch(r"^[#>\-\*].+",  previous_line) and not regex.fullmatch(r".+[.।॥] *", previous_line) and previous_line.strip() != "":
          lines_out[-1] = "%s %s" % (previous_line, line)
          lines_out[-1] = lines_out[-1].strip()
        else:
          lines_out.append(line)
  return "\n".join(lines_out)


def fix_markup(text):
  text = text.replace("****", "")
  text = regex.sub(r"\*\*([ \t\.–,;\-\(\)]+)\*\*", r"\1", text)
  # At this point, we can safely deal with italics.
  text = regex.sub(r"\*([ \t\.–,;\-\(\)]+)\*", r"\1", text)
  # The below can produce certain faults
  # text = regex.sub(r"\*\*([^*\n]+?) *\*\*", r"**\1** ", text)
  return text


def fix_ut_dharmashaastra_markup(c):
  c = regex.sub(r"‘", "ऽ", c)
  c = regex.sub(r"\n\t+", "\n> ", c)
  c = regex.sub(r"\<span style\=\"text\-decoration\:underline\;\"\>(.+?)</span>", r"<u>\1</u>", c)
  
  c = regex.sub(r"\n\*\*(\s+)", "\n\\1**", c)
  c = regex.sub(r"\*\* *(\n+)\*\*(?=.+\*\*\n)", "  \n", c)
  c = regex.sub(r"(?<=[^:])\n+[\t	 ]+", "\n> ", c)
  for x in range(1, 20):
    c = regex.sub("\n(>.+)\n\n+>", "\n\\1  \n>", c)
  return c

def empty_line_around_quotes(content, after_too=False):
  """
  
  :param content: 
  :param after_too: Boolean. Valid markdown quote para lines (non-initial) may not start with >.
  :return: 
  """
  content = regex.sub("((\n|^)[^^>\n].+\n)>", "\\1\n\n>", content)
  if after_too:
    content = regex.sub("(>.+\n)(?=[^^>\n])", "\\1\n\n", content)
  return content

def remove_excess_newlines(content):
  return regex.sub("\n *\n *\n+", "\n\n", content)