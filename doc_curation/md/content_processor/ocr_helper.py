from collections.abc import Sequence
import math
import os
from pathlib import Path
import statistics
import unicodedata

import pandas
import regex
import tqdm
from doc_curation import sanskrit as sanskrit_helper
from doc_curation.sanskrit.seeker import is_sanskrit_nagari
from indic_transliteration import sanscript


def get_gemini_flash_mangled_sanskrit_files(
    dir_path,
    regex_filter=r"\[\[[^\|]+\|(.+?)\]\]",
    regex_min=5,
    hyphenated_min=20,
):
  """Get Markdown paths with many Gemini OCR markers in Sanskrit Nagari.

  A file must contain at least ``regex_min`` matches of ``regex_filter``,
  at least ``hyphenated_min`` Devanagari hyphenated forms, and pass
  :func:`is_sanskrit_nagari`. Both minimums are inclusive.
  """
  dir_path = Path(dir_path)
  if not dir_path.is_dir():
    raise NotADirectoryError(dir_path)
  if regex_min < 0 or hyphenated_min < 0:
    raise ValueError("Match minimums must be non-negative")
  file_regex = regex.compile(regex_filter)
  hyphenated_sanskrit_regex = regex.compile(r"[\u0900-\u097F]+-[\u0900-\u097F]+")
  matching_files = []
  for file_path in sorted(dir_path.rglob("*.md")):
    if not file_path.is_file():
      continue
    content = file_path.read_text(encoding="utf-8")
    if not is_sanskrit_nagari(content):
      continue
    if len(file_regex.findall(content)) < regex_min:
      continue
    if len(hyphenated_sanskrit_regex.findall(content)) < hyphenated_min:
      continue
    matching_files.append(str(file_path))
  return matching_files


def fix_iast_for_pdfs(text):
  # When Google Drive api is used to extract text from copy-pasteable pdfs, certain replacements are needed to recover proper text.
  from doc_curation.utils import patterns
  text = regex.sub(rf"(n *\. *)(?={patterns.LOWER_CASE_ISO})", "ṇ", text)
  text = regex.sub(rf"( *\˙n)(?=[kg])", "ṇ", text)
  text = regex.sub(rf"(N *\. *)(?={patterns.UPPER_CASE_ISO})", "Ṇ", text)

  text = regex.sub(rf"(c *\. *)(?={patterns.LOWER_CASE_ISO})", "c̣", text)
  text = regex.sub(rf"(C *\. *)(?={patterns.LOWER_CASE_ISO})", "C̣", text)
  text = regex.sub(rf"(d *\. *)(?={patterns.LOWER_CASE_ISO})", "ḍ", text)
  text = regex.sub(rf"(D *\. *)(?={patterns.UPPER_CASE_ISO})", "Ḍ", text)

  text = regex.sub(rf"(t *\. *)(?={patterns.LOWER_CASE_ISO})", "ṭ", text)
  text = regex.sub(rf"(T *\. *)(?={patterns.UPPER_CASE_ISO})", "Ṭ", text)

  text = regex.sub(rf"(s *\. *)(?={patterns.LOWER_CASE_ISO})", "ṣ", text)
  text = regex.sub(rf"(S *\. *)(?={patterns.UPPER_CASE_ISO})", "Ṣ", text)

  text = regex.sub(rf"(l *\. *)(?={patterns.LOWER_CASE_ISO})", "ḷ", text)
  text = regex.sub(rf"(L *\. *)(?={patterns.UPPER_CASE_ISO})", "Ḷ", text)

  text = regex.sub(rf"(r *\. *)(?={patterns.LOWER_CASE_ISO})", "r̥", text)
  text = regex.sub(rf"(R *\. *)(?={patterns.UPPER_CASE_ISO})", "R̥", text)

  text = regex.sub(rf"(h *\. *)(?={patterns.LOWER_CASE_ISO})", "ḥ", text)
  text = regex.sub(rf"(h *\. *)(?=[|:,])", "ḥ", text)
  text = regex.sub(rf"(H *\. *)(?={patterns.UPPER_CASE_ISO})", "Ḥ", text)

  text = regex.sub(rf"(m *\. *)(?={patterns.LOWER_CASE_ISO})", "ṁ", text)
  text = regex.sub(rf"( *˙m)", "ṁ", text)
  # text = regex.sub(rf"(m *\. *)(?=[|:,])", "ṁ", text)
  text = regex.sub(rf"(M *\. *)(?={patterns.UPPER_CASE_ISO})", "Ṁ", text)

  text = regex.sub(rf"(K\.)(?={patterns.LOWER_CASE_ISO})", "Ḳ", text)
  text = regex.sub(rf"(k\.)(?={patterns.LOWER_CASE_ISO})", "ḳ", text)

  text = regex.sub(r"¯\s*a", "ā", text)
  text = regex.sub(r"¯\s*i", "ī", text)
  text = regex.sub(r"¯?ı", "ī", text)
  text = regex.sub(r"¯\s*u", "ū", text)
  text = regex.sub("¯r̥", "r̥̄", text)
  text = regex.sub("¯l̥", "l̥̄", text)
  text = regex.sub(r"¯\s*A", "Ā", text)
  text = regex.sub(r"¯\s*I", "Ī", text)
  text = regex.sub(r"¯\s*U", "Ū", text)
  
  # The below are rarer, so substituted later.
  text = regex.sub(r"¯\s*e", "ē", text)
  text = regex.sub(r"¯\s*o", "ō", text)
  text = regex.sub("l¯", "ḻ", text)
  text = regex.sub("n¯", "ṉ", text)
  text = regex.sub("N¯", "Ṉ", text)
  text = regex.sub("r¯", "ṟ", text)
  text = regex.sub("R¯", "ṟ", text)


  text = regex.sub("¨a", "ä", text)
  text = regex.sub("¨A", "Ä", text)
  text = regex.sub("¨u", "ü", text)
  text = regex.sub("¨U", "Ü", text)

  text = regex.sub("˜n", "ñ", text)
  text = regex.sub("˜N", "Ñ", text)

  return text

def fix_shuunya_ansvaaras(text):
  # ऒ०दॊ०दर → ऒन्दॊन्दर
  text = regex.sub(r"(?<=[ऀ-ॣ])[०o]", "ं", text)
  text = sanskrit_helper.fix_anunaasikaadi(text=text)
  return text

def fix_google_ocr_devanaagarii(text, new_line_substitute="\n\n"):
  text = fix_dandas(text)
  text = regex.sub(r"(?<=\n)[\-=]+ *(?=\n)", "", text)
  text = regex.sub(r"(?<=\n)([०-९\d]+) *(?=\n)", r"[[\1]]", text)
  text = regex.sub("(?<=[ँ-९]):", "ः", text)
  text = regex.sub(r"(?<=\S) ?\n", new_line_substitute, text)
  # text = regex.sub("(?<=[a-zA-Z])- +(?=[a-zA-Z])", "", text)
  text = strip_word_continuation_dashes(text)
  return text

def fix_mid_shloka_empty_lines(text):
  text = regex.sub(r"।\n\n+", "।  \n", text)
  return text

def fix_dandas(text):
  text = regex.sub("ll(?= +\n|$)", "॥", text)
  text = regex.sub("l(?= +\n|$)", "।", text)
  text = regex.sub(r"\|\|", "॥", text)
  # Pipes are used in md tables. So, taking care below.
  lines = text.split("\n")
  lines_out = []
  for line in lines:
    if line.strip().startswith("|") and line.strip().endswith("|"):
      lines_out.append(line)
    else:
      lines_out.append(regex.sub(r"\|", "।", line))
  text = "\n".join(lines_out)
  text = regex.sub(r"।।।+", r"…", text)
  text = regex.sub(r"।।", "॥", text)
  return text


def fix_tables(text):
  # Fix md tables with pipes and colons erroneously transliterated
  lines = text.split("\n")
  lines_out = []
  for line in lines:
    if len(line.strip()) >= 2 and line.strip()[0] in ("|", "।") and line.strip()[-1] in ("|", "।"):
      l = regex.sub(r"।", "|", line)
      l = regex.sub("-ः", "-:", l)
      l = regex.sub("ः-", ":-", l)
      lines_out.append(l)
    else:
      lines_out.append(line)
  return "\n".join(lines_out)

def misc_manipravaala_typos(text):
  text = fix_dandas(text)
  sanskrit_helper.fix_bad_anunaasikas(text)
  # text = regex.sub(":-", "--", text)
  text = regex.sub("(?<=[ँ-ॣ]):", "ः", text)
  text = regex.sub("(?<=[ँ-ॣ])[sS]", "ऽ", text)
  text = regex.sub(r"(?<=[ऀ-ॣ])[०]", "॰", text)
  return text

def misc_sanskrit_typos(text, strict=False, *args, **kwargs):
  text = misc_manipravaala_typos(text=text)
  text = sanskrit_helper.fix_anunaasikaadi(text=text)
  text = sanskrit_helper.fix_accent_typos(text=text)
  if strict:
    text = regex.sub("ळ", "ल", text)
    text = regex.sub("ढ़", "ढ", text)
  text = regex.sub("(?<=[अ-ौ]|[ॎ-ॣ]):", "ः", text)
  # text = regex.sub("(?<=[ँ-ॣ])- +(?=[ँ-ॣ])", "", text)
  return text


def fix_line_end_dashes(text):
  text = regex.sub("(?<=[ँ-ॣ])- +(?=[ँ-ॣ])", "", text)
  return text

def fix_avagraha_quotations(text):
  text = regex.sub(r"(?<=\s)ऽ", "\"", text)
  text = regex.sub(r"ऽ(?=\s)", "\"", text)
  return text


def fix_hyphenation(text):
  text = sanscript.SCHEMES[sanscript.DEVANAGARI].redo_upapada_sandhis(text)
  text = regex.sub(r"-([ा-ौ])", r"\1", text)
  text = regex.sub(r"\*\*(.्) ", r"\1** ", text)
  return text


def fix_gemini_flash_errors(text):
  text = regex.sub(r"-न्त", r"-अन्त", text)
  text = fix_hyphenation(text)
  text = regex.sub(r"त्(?=[ -][चछ])", r"च्", text)
  text = regex.sub(r"(?<=च्[ -])श", r"छ", text)
  text = regex.sub(r"स्(?=[ -][चछश])", r"श्", text)
  text = regex.sub(r"इति इत्य्", r"इत्य्", text)
  text = regex.sub(r"अतैव", r"अत एव", text)
  text = regex.sub(r"्-इ-", r"ि", text)
  text = regex.sub(r"(?<=ा)[अआ]", r"", text)
  text = regex.sub(r"(?<=[ँ-०])b", "ब", text)
  text = regex.sub(r"(?<=[ँ-०])g", "ग", text)
  text = regex.sub(r"\\u0bca", "ॊ", text)
  text = regex.sub(r"\\u0bc5", "ॆ", text)
  text = regex.sub(r"maय", "माय", text)

  return text

def replace_casewise(text, pattern, replacement):
  text = regex.sub(pattern.lower(), replacement.lower(), text)
  text = regex.sub(pattern.upper(), replacement.upper(), text)
  return text


def fix_google_ocr_iast_iso(text):
  text = replace_casewise(text, "ş", "ṣ")
  text = regex.sub("ń(?=[kg])", "ṅ", text)
  text = regex.sub("ń(?=[cj])", "ñ", text)
  text = replace_casewise(text, "ņ", "ṇ")
  text = replace_casewise(text, "Š|Ç", "Ś")
  text = replace_casewise(text, "Ş|ș", "Ṣ")
  text = replace_casewise(text, "ț|ṱ", "ṭ")
  text = replace_casewise(text, "ḑ", "ḍ")
  text = replace_casewise(text, "ä|ă|å|Ã", "ā")
  text = replace_casewise(text, "ü|û", "ū")
  text = replace_casewise(text, "õ", "ō")
  text = replace_casewise(text, "Ï|ī|î", "Ī")
  text = replace_casewise(text, "ě", "ē")
  text = regex.sub(r"(?<=[a-z])- +(?=[a-z])", "", text)
  return text


def strip_word_continuation_dashes(text):
  text = regex.sub(r"(?<=\S)- +(?=\S)", "", text)
  return text

def fix_typos(text):
  import doc_curation
  typos_df = pandas.read_csv(os.path.join(os.path.dirname(doc_curation.__file__), "data/ocr_typos/sa/iast/manual.tsv"), sep="\t")
  typos_df = typos_df.set_index("correct")
  for typo in tqdm.tqdm(typos_df.index):
    ta_words = typos_df.loc[typo, "typo"].split(",")
    for ta_word in ta_words:
      text = text.replace(ta_word, typo)
  return text


def fix_foxit(text):
  text = regex.sub(r"(\S) ᐀्", r"र्\1", text)
  return text

def fix_poppler_ocular(text):
  text = regex.sub(r"([ \-])\�(([क-ह]्)*([क-ह]))(?<![ा-ॏ])", r"\1\2ि", text)
  text = regex.sub(r"(([क-ह]्)*([क-ह][ा-ॏ]?))\�(?=[ \-])", r"र्\1", text)
  return text

def fix_dangling_maatraas(text):
  text = regex.sub(r"(\*+)(\s+)([ऀ-ःऺ-ॏ])", r"\3\1", text)
  return text

def fix_pandoc_md(text):
  text = regex.sub(r" ", r" ", text)
  text = regex.sub(r"\\\*", r"_", text)
  text = regex.sub(r"\\_", r"_", text)
  text = regex.sub("(?<=\n) +", "", text)
  text = regex.sub(r"\*\*\*\*", "", text)
  from doc_curation.md.content_processor import space_helper
  text = space_helper.fix_markup(text=text)
  return text


LLM_PROOFREADING_STATE_SUMMARY = "LLM proofreading state"

_PAGE_ID_CORE_PATTERN = (
  r"[0-9]+[a-zA-Z]?"
  r"|(?=[ivxlcdmIVXLCDM]+\]\])(?i:m{0,4}(?:cm|cd|d?c{0,3})(?:xc|xl|l?x{0,3})(?:ix|iv|v?i{0,3}))"
)
_PAGE_MARKER_PATTERN = rf"\[\[P({_PAGE_ID_CORE_PATTERN})\]\]"
_PAGE_MARKER_RE = regex.compile(_PAGE_MARKER_PATTERN)
_UNSPACED_PAGE_MARKER_RE = regex.compile(rf"\S*({_PAGE_MARKER_PATTERN})\S*")


def _coerce_md_file(md_file):
  from doc_curation.md.file import MdFile
  if isinstance(md_file, MdFile):
    return md_file
  return MdFile(file_path=str(md_file))


def _find_llm_proofreading_state_block(text: str):
  from doc_curation.md.content_processor.details.common import parse_details
  blocks = parse_details(
    text,
    title_pattern=regex.escape(LLM_PROOFREADING_STATE_SUMMARY),
    skip_js_includes=False,
    recursive=True,
  )
  return blocks[0] if blocks else None


def strip_llm_proofreading_state(text: str) -> tuple[str, str | None]:
  """Remove an ``LLM proofreading state`` details block from Markdown body text."""
  block = _find_llm_proofreading_state_block(text)
  if block is None:
    return text, None
  state_text = block.body
  before = text[:block.start].rstrip()
  after = text[block.end:].lstrip("\n")
  if before and after:
    stripped = f"{before}\n\n{after}"
  else:
    stripped = before or after
  return stripped, state_text


def get_llm_proofreading_state(md_file) -> str | None:
  """Read the ``LLM proofreading state`` details block text from ``md_file`` if present."""
  md = _coerce_md_file(md_file)
  if not os.path.exists(md.file_path):
    return None
  _, content = md.read()
  _, state_text = strip_llm_proofreading_state(content)
  return state_text


def set_llm_proofreading_state(md_file, state_text: str, dry_run: bool = False):
  """Insert or update the top ``LLM proofreading state`` details block in ``md_file``."""
  from doc_curation.md.content_processor.details.model import Detail
  md = _coerce_md_file(md_file)
  if os.path.exists(md.file_path):
    metadata, content = md.read()
  else:
    metadata, content = {}, ""
  block_html = Detail(title=LLM_PROOFREADING_STATE_SUMMARY, content=state_text.strip()).to_md_html().strip()
  existing = _find_llm_proofreading_state_block(content)
  if existing is not None:
    new_content = f"{content[:existing.start]}{block_html}{content[existing.end:]}"
  else:
    body = content.lstrip("\n")
    new_content = f"{block_html}\n\n{body}" if body else block_html
  if not dry_run:
    md.dump_to_file(metadata=metadata, content=new_content, dry_run=dry_run)
  return block_html


def remove_llm_proofreading_state(md_file, dry_run: bool = False) -> bool:
  """Remove any ``LLM proofreading state`` details block from ``md_file``."""
  md = _coerce_md_file(md_file)
  if not os.path.exists(md.file_path):
    return False
  metadata, content = md.read()
  new_content, state_text = strip_llm_proofreading_state(content)
  if state_text is None:
    return False
  if not dry_run:
    md.dump_to_file(metadata=metadata, content=new_content, dry_run=dry_run)
  return True


def complete_llm_proofreading(md_file, proofreader_name: str, dry_run: bool = False):
  """Clear ``LLM proofreading state`` from ``md_file`` and record ``proofreader_name`` in metadata."""
  name = "" if proofreader_name is None else str(proofreader_name).strip()
  if not name:
    raise ValueError("proofreader_name must be non-empty")
  md = _coerce_md_file(md_file)
  remove_llm_proofreading_state(md, dry_run=dry_run)
  md.add_to_frontmatter_list("proofreader", name, dry_run=dry_run)


def _roman_to_int(roman: str) -> int:
  values = {"i": 1, "v": 5, "x": 10, "l": 50, "c": 100, "d": 500, "m": 1000}
  total = 0
  prev = 0
  for ch in reversed(roman.lower()):
    val = values[ch]
    total += -val if val < prev else val
    prev = val
  return total


def _collect_page_marker_issues(text, expected_pages=None):
  """Check page-marker completeness, uniqueness, monotonic order, and spacing."""
  found_ids = _PAGE_MARKER_RE.findall(text)
  seen = set()
  duplicate_pages = []
  for pid in found_ids:
    if pid in seen and pid not in duplicate_pages:
      duplicate_pages.append(pid)
    seen.add(pid)

  missing_pages = []
  if expected_pages is not None:
    expected_strs = [str(p) for p in expected_pages]
    missing_pages = [p for p in expected_strs if p not in seen]

  out_of_order_pages = []
  last_arabic = None
  last_roman = None
  for pid in found_ids:
    if pid[0].isdigit():
      num = int(regex.match(r"\d+", pid).group(0))
      if last_arabic is not None and num < last_arabic:
        out_of_order_pages.append(int(pid) if pid.isdigit() else pid)
      last_arabic = num
    else:
      rnum = _roman_to_int(pid)
      if last_arabic is not None or (last_roman is not None and rnum < last_roman):
        out_of_order_pages.append(pid)
      last_roman = rnum

  unspaced_page_markers = [
    m.group(0)
    for m in _UNSPACED_PAGE_MARKER_RE.finditer(text)
    if m.group(0) != m.group(1)
  ]
  return {
    "found_pages": found_ids,
    "missing_pages": missing_pages,
    "duplicate_pages": duplicate_pages,
    "out_of_order_pages": out_of_order_pages,
    "unspaced_page_markers": unspaced_page_markers,
  }


def _collect_footnote_issues(text):
  """Check Markdown footnote ref/definition parity, duplicates, and duplicated number prefixes."""
  refs = regex.findall(r"\[\^([^\]\n]+)\](?!:)", text)
  defs = regex.findall(r"(?m)^\[\^([^\]\n]+)\]:", text)
  ref_set = set(refs)
  seen_defs = set()
  duplicate_defs = []
  for fid in defs:
    if fid in seen_defs and fid not in duplicate_defs:
      duplicate_defs.append(fid)
    seen_defs.add(fid)
  duplicate_fn_prefixes = regex.findall(r"(?m)^\[\^\d+_(\d+)\]:\s*\1\b\.?", text)
  return {
    "fn_refs": len(refs),
    "fn_defs": len(defs),
    "duplicate_defs": duplicate_defs,
    "missing_defs": sorted(ref_set - seen_defs),
    "orphan_defs": sorted(seen_defs - ref_set),
    "duplicate_fn_prefixes": duplicate_fn_prefixes,
  }


def _collect_editorial_bracket_issues(text):
  """Check ``[[OLD|NEW]]``, ``[[??]]``, inner brackets, multi-pipes, empty-right, nested markers, and unclosed brackets."""
  self_identical_corrections = []
  both_empty_corrections = []
  empty_right_corrections = []
  inner_bracket_corrections = []
  multi_pipe_corrections = []
  nested_marker_corrections = []
  unclosed_brackets = []
  illegible_spans = []

  for para in text.split("\n\n"):
    i = 0
    n = len(para)
    depth = 0
    fn_depth = 0
    start = -1
    saw_nested = False
    while i < n:
      if depth == 0:
        if para.startswith("[[", i):
          depth = 1
          fn_depth = 0
          start = i
          saw_nested = False
          i += 2
          continue
        if para.startswith("]]", i):
          unclosed_brackets.append(para[max(0, i - 20):min(n, i + 22)])
          i += 2
          continue
        i += 1
        continue

      if fn_depth > 0 and para[i] == "]":
        fn_depth -= 1
        i += 1
        continue
      if para.startswith("[[", i):
        depth += 1
        saw_nested = True
        i += 2
        continue
      if para.startswith("[^", i):
        fn_depth += 1
        saw_nested = True
        i += 2
        continue
      if para.startswith("]]", i):
        depth -= 1
        if depth == 0:
          token = para[start:i + 2]
          inner = para[start + 2:i]
          if saw_nested:
            nested_marker_corrections.append(token)
          elif inner == "??":
            illegible_spans.append(token)
          else:
            if "[" in inner or "]" in inner:
              inner_bracket_corrections.append(token)
            pipe_count = inner.count("|")
            if pipe_count > 1:
              multi_pipe_corrections.append(token)
            elif pipe_count == 1:
              old, new = inner.split("|", 1)
              if old == "" and new == "":
                both_empty_corrections.append(token)
              elif new.strip() == "":
                empty_right_corrections.append(token)
              elif old == new:
                self_identical_corrections.append(token)
          start = -1
        i += 2
        continue
      i += 1

    if depth > 0 and start >= 0:
      unclosed_brackets.append(para[start:min(n, start + 80)])

  return {
    "self_identical_corrections": self_identical_corrections,
    "both_empty_corrections": both_empty_corrections,
    "empty_right_corrections": empty_right_corrections,
    "inner_bracket_corrections": inner_bracket_corrections,
    "multi_pipe_corrections": multi_pipe_corrections,
    "nested_marker_corrections": nested_marker_corrections,
    "unclosed_brackets": unclosed_brackets,
    "illegible_spans": illegible_spans,
  }


_FENCE_LINE_RE = regex.compile(r"^\s*(?:>\s*)*(`{3,}|~{3,})")
_TABLE_SEP_WITH_BORDER_RE = regex.compile(r"^\|(?:\s*:?-{1,}:?\s*\|)+\s*$")
_TABLE_SEP_RE = regex.compile(r"^\|?(?:\s*:?-{2,}:?\s*\|)+\s*(?:\s*:?-{2,}:?\s*)?\|?$")
_BALANCED_EDITORIAL_TOKEN_RE = regex.compile(r"\[\[(?:(?!\[\[|\]\]).)*\]\]")
_INLINE_CODE_RE = regex.compile(r"(?P<bt>`+)[^\n]*?(?P=bt)")


def _strip_balanced_editorial_tokens(line: str) -> str:
  prev = None
  cleaned = line
  while prev != cleaned:
    prev = cleaned
    cleaned = _BALANCED_EDITORIAL_TOKEN_RE.sub("", cleaned)
  return cleaned


def _is_table_separator_line(line: str) -> bool:
  stripped = regex.sub(r"^(?:\s*>)*\s*", "", line).strip()
  return bool(_TABLE_SEP_WITH_BORDER_RE.match(stripped) or _TABLE_SEP_RE.match(stripped))


def _collect_unbracketed_pipe_issues(text: str) -> list[str]:
  """Return ``L{n}: ...`` strings for stray unescaped ``|`` outside tables, code, HTML tags, and ``[[...]]``."""
  lines = text.splitlines()
  skip = [False] * len(lines)

  fence_char = None
  fence_len = 0
  for idx, line in enumerate(lines):
    m = _FENCE_LINE_RE.match(line)
    if fence_char is None:
      if m:
        fence_char = m.group(1)[0]
        fence_len = len(m.group(1))
        skip[idx] = True
    else:
      skip[idx] = True
      if m and m.group(1)[0] == fence_char and len(m.group(1)) >= fence_len:
        fence_char = None
        fence_len = 0

  for idx, line in enumerate(lines):
    if skip[idx] or not _is_table_separator_line(line):
      continue
    skip[idx] = True
    if idx > 0 and not skip[idx - 1] and "|" in lines[idx - 1].replace("\\|", ""):
      skip[idx - 1] = True
    j = idx + 1
    while j < len(lines) and not skip[j] and lines[j].strip() and "|" in lines[j].replace("\\|", ""):
      skip[j] = True
      j += 1

  hits = []
  for idx, line in enumerate(lines):
    if skip[idx] or "|" not in line:
      continue
    cleaned = _strip_balanced_editorial_tokens(line)
    cleaned = cleaned.replace("\\|", "")
    cleaned = _INLINE_CODE_RE.sub("", cleaned)
    cleaned = regex.sub(r"<[^>]+>", "", cleaned)
    if "|" in cleaned:
      hits.append(f"L{idx + 1}: {line.strip()[:80]}")
  return hits


_EDITORIAL_OLD_SUGGESTION_PATTERN = regex.compile(
  r"\[\[(?:(?!\[\[|\]\]|\n)[^|])*\|((?:(?!\[\[|\]\]|\n).)*?)\]\]"
)


def _count_effective_asterisks(para: str) -> int:
  """Count unescaped Markdown ``*`` in ``para``, ignoring ``OLD`` in ``[[OLD|NEW]]``, ``[^*...]`` footnotes, inline code, HTML tags, and ``***`` rules."""
  if regex.fullmatch(r"\s*(?:\*\s*){3,}", para):
    return 0
  resolved = _EDITORIAL_OLD_SUGGESTION_PATTERN.sub(r"\1", para)
  resolved = regex.sub(r"\[\^\*[^\]\s]*\]", "", resolved)
  resolved = _INLINE_CODE_RE.sub("", resolved)
  resolved = regex.sub(r"<[^>]+>", "", resolved)
  return resolved.replace("\\*", "").count("*")


def validate_proofread_markdown(
  text: str,
  *,
  expected_pages=None,
  ignore_html_tags=(),
  check_headings: bool = False,
  ignore_unspaced_page_markers: bool = False,
  strict_markers: bool = False,
) -> dict:
  """Validate multi-page scan-proofread Markdown structure and editorial markers.

  Strips any active ``<details><summary>LLM proofreading state</summary>``
  tracker before validating the body. Checks ``[[Pnnn]]`` / ``[[Pi]]`` page
  coverage, ordering, duplicates, spacing, continuity artifacts (``[[CONT*]]``
  / ``[[FN_CONT*]]``), ``[^id]`` footnote pairing and duplicates, ``[[OLD|NEW]]``
  bracket hygiene (ignoring asterisks in ``OLD`` halves), raw HTML tags,
  unbalanced italic asterisks, and collects editorial flags for human review.

  When ``strict_markers`` is True, literal ``[``/``]`` inside ``[[...]]``,
  multi-pipe ``[[...|...|...]]`` tokens, empty-right ``[[OLD|]]`` markers, and
  unbracketed non-table ``|`` characters also fail ``report["ok"]``.
  """
  body, state_text = strip_llm_proofreading_state(text)
  page_info = _collect_page_marker_issues(body, expected_pages=expected_pages)
  fn_info = _collect_footnote_issues(body)
  bracket_info = _collect_editorial_bracket_issues(body)
  unbracketed_pipes = _collect_unbracketed_pipe_issues(body)

  leftover_tags = regex.findall(r"\[\[(?:CONT|CONT_HYPH|FN_CONT)[^\]]*\]\]", body)
  flags = regex.findall(rf"\[\[(?!(?:P(?:{_PAGE_ID_CORE_PATTERN})\]\]|(?:CONT|CONT_HYPH|FN_CONT)\b))[^\]]+\]\]", body)
  ignored_tag_names = {t.lower() for t in ignore_html_tags}
  html_tags = [
    tag for tag in regex.findall(r"<[^>]+>", body)
    if (m := regex.match(r"^</?\s*([A-Za-z0-9_-]+)", tag)) is None or m.group(1).lower() not in ignored_tag_names
  ]
  odd_asterisk_paragraphs = [
    idx for idx, para in enumerate(body.split("\n\n"), 1)
    if _count_effective_asterisks(para) % 2 != 0
  ]

  report = {
    "chars": len(text),
    "has_llm_proofreading_state": state_text is not None,
    **page_info,
    **fn_info,
    **bracket_info,
    "unbracketed_pipes": unbracketed_pipes,
    "leftover_tags": leftover_tags,
    "flags": flags,
    "html_tags": html_tags,
    "odd_asterisk_paragraphs": odd_asterisk_paragraphs,
  }
  if check_headings:
    from doc_curation.md.content_processor.section_helper import audit_headings
    report["heading_issues"] = audit_headings(body)

  strict_failures = (
    report["inner_bracket_corrections"]
    or report["multi_pipe_corrections"]
    or report["empty_right_corrections"]
    or report["unbracketed_pipes"]
  )
  report["ok"] = not (
    report["missing_pages"]
    or report["duplicate_pages"]
    or report["out_of_order_pages"]
    or (not ignore_unspaced_page_markers and report["unspaced_page_markers"])
    or report["leftover_tags"]
    or report["duplicate_defs"]
    or report["missing_defs"]
    or report["orphan_defs"]
    or report["duplicate_fn_prefixes"]
    or report["self_identical_corrections"]
    or report["both_empty_corrections"]
    or report["nested_marker_corrections"]
    or report["unclosed_brackets"]
    or report["html_tags"]
    or report["odd_asterisk_paragraphs"]
    or report.get("heading_issues")
    or (strict_markers and strict_failures)
  )
  return report


def audit_proofread_dir(
  dir_path,
  *,
  ignore_html_tags=("details", "summary", "img", "br"),
  check_headings: bool = False,
  ignore_unspaced_page_markers: bool = False,
  strict_markers: bool = False,
  include_index_files: bool = False,
  skip_dir_names=("local",),
) -> dict[str, dict]:
  """Audit every Markdown file under ``dir_path`` using :func:`validate_proofread_markdown`."""
  from doc_curation.md.file import MdFile
  root = Path(dir_path)
  if not root.is_dir():
    raise NotADirectoryError(root)
  skip_dirs = set(skip_dir_names)
  results = {}
  for md_path in sorted(root.rglob("*.md")):
    rel_parts = md_path.relative_to(root).parts
    if any(part in skip_dirs for part in rel_parts[:-1]):
      continue
    if not include_index_files and md_path.name == "_index.md":
      continue
    md_file = MdFile(file_path=str(md_path))
    metadata, content = md_file.read()
    report = validate_proofread_markdown(
      content,
      ignore_html_tags=ignore_html_tags,
      check_headings=check_headings,
      ignore_unspaced_page_markers=ignore_unspaced_page_markers,
      strict_markers=strict_markers,
    )
    report["proofreaders"] = metadata.get("proofreader", [])
    results[str(md_path.relative_to(root))] = report
  return results


def audit_cross_file_pages(
  dir_path,
  *,
  expected_start: int | None = None,
  expected_end: int | None = None,
  include_index_files: bool = False,
  skip_dir_names=("local",),
) -> dict:
  """Verify numeric ``[[P<n>]]`` page continuity across all Markdown files in ``dir_path``.

  Per-file audits in :func:`audit_proofread_dir` cannot detect a dropped first or last page
  marker at a chapter boundary (e.g. ``17.md`` ending at P294 while ``18.md`` starts at P296).
  This companion check collects every numeric ``[[P<n>]]`` marker across sorted files and flags:
  - ``missing_pages``: integers missing between ``expected_start``..``expected_end`` (defaulting to min..max seen),
  - ``duplicate_pages``: mapping of page number -> list of files/occurrences where it appeared >1 time,
  - ``out_of_order_files``: files whose first numeric page is less than the previous file's last numeric page.
  """
  from doc_curation.md.file import MdFile

  root = Path(dir_path)
  if not root.is_dir():
    raise NotADirectoryError(root)
  skip_dirs = set(skip_dir_names)
  seen: dict[int, list[str]] = {}
  file_ranges: dict[str, tuple[int, int] | None] = {}
  out_of_order_files: list[str] = []
  prev_last: int | None = None

  for md_path in sorted(root.rglob("*.md")):
    rel_parts = md_path.relative_to(root).parts
    if any(part in skip_dirs for part in rel_parts[:-1]):
      continue
    if not include_index_files and md_path.name == "_index.md":
      continue
    rel = str(md_path.relative_to(root))
    _, content = MdFile(file_path=str(md_path)).read()
    nums = [int(m) for m in regex.findall(r"\[\[P(\d+)\]\]", content)]
    if nums:
      file_ranges[rel] = (nums[0], nums[-1])
      if prev_last is not None and nums[0] < prev_last:
        out_of_order_files.append(rel)
      prev_last = nums[-1]
      for n in nums:
        seen.setdefault(n, []).append(rel)
    else:
      file_ranges[rel] = None

  if seen:
    lo = expected_start if expected_start is not None else min(seen)
    hi = expected_end if expected_end is not None else max(seen)
    missing_pages = sorted(set(range(lo, hi + 1)) - set(seen))
  else:
    lo, hi = expected_start, expected_end
    missing_pages = list(range(lo, hi + 1)) if (lo is not None and hi is not None) else []

  duplicate_pages = {p: files for p, files in sorted(seen.items()) if len(files) > 1}
  return {
    "ok": not missing_pages and not duplicate_pages and not out_of_order_files,
    "first_page": lo,
    "last_page": hi,
    "total_pages": len(seen),
    "missing_pages": missing_pages,
    "duplicate_pages": duplicate_pages,
    "out_of_order_files": out_of_order_files,
    "file_ranges": file_ranges,
  }


_NON_DEV_INDIC_RE = regex.compile(r"[\u0980-\u0DFF]")
_HYGIENE_STRIP_RE = regex.compile(r"<[^>]+>|\[[^\]]*\]\([^)\n]*\)|\[\^[^\]\s]+\]:?")


def scan_sanskrit_markdown_hygiene(
  text: str,
  *,
  skip_mulam: bool = True,
  min_long_word_len: int = 38,
) -> dict:
  """Scan Devanagari Sanskrit Markdown for residual OCR artifacts outside protected containers.

  Reuses :func:`doc_curation.llm.proofreader.guards.mask_protected_blocks` so
  frontmatter, ``js_include`` divs, fenced code, shortcodes, comments, and optionally
  ``मूलम्`` / ``LLM proofreading state`` blocks are skipped accurately while keeping
  line numbers anchored to ``text``.
  """
  from doc_curation.llm.proofreader.guards import mask_protected_blocks

  masked, masks = mask_protected_blocks(
    text,
    protect_markdown_containers=True,
    protect_mulam=skip_mulam,
  )
  # Preserve original line count across masked multi-line blocks for accurate line reporting.
  expanded = masked
  for key, orig in reversed(list(masks.items())):
    expanded = expanded.replace(key, "\n" * orig.count("\n"))

  long_word_re = regex.compile(rf"[\u0900-\u097F]{{{int(min_long_word_len)},}}")
  uncertain_re = regex.compile(r"\[\[\?\?\]\]|\[\[[^|\[\]\n]+\|\?\?\]\]")

  non_dev_indic = []
  uncertain_markers = []
  long_tokens = []

  for ln_no, raw_ln in enumerate(expanded.splitlines(), 1):
    cleaned = _HYGIENE_STRIP_RE.sub("", raw_ln).strip()
    if not cleaned or cleaned.startswith("Source:"):
      continue
    for m_ind in _NON_DEV_INDIC_RE.finditer(cleaned):
      non_dev_indic.append({
        "line": ln_no,
        "char": m_ind.group(0),
        "context": cleaned[max(0, m_ind.start() - 12):m_ind.end() + 12],
      })
    for m_q in uncertain_re.finditer(cleaned):
      uncertain_markers.append({
        "line": ln_no,
        "marker": m_q.group(0),
        "context": cleaned[max(0, m_q.start() - 25):m_q.end() + 25],
      })
    for m_lw in long_word_re.finditer(cleaned):
      long_tokens.append({"line": ln_no, "token": m_lw.group(0)})

  return {
    "non_dev_indic": non_dev_indic,
    "uncertain_markers": uncertain_markers,
    "long_tokens": long_tokens,
    "ok": not (non_dev_indic or uncertain_markers or long_tokens),
  }


def audit_sanskrit_markdown_hygiene_dir(
  dir_path,
  *,
  skip_mulam: bool = True,
  min_long_word_len: int = 38,
  include_index_files: bool = False,
  skip_dir_names=("local",),
) -> dict[str, dict]:
  """Run :func:`scan_sanskrit_markdown_hygiene` across every Markdown file under ``dir_path``."""
  root = Path(dir_path)
  if not root.is_dir():
    raise NotADirectoryError(root)
  skip_dirs = set(skip_dir_names)
  results = {}
  for md_path in sorted(root.rglob("*.md")):
    rel_parts = md_path.relative_to(root).parts
    if any(part in skip_dirs for part in rel_parts[:-1]):
      continue
    if not include_index_files and md_path.name == "_index.md":
      continue
    rep = scan_sanskrit_markdown_hygiene(
      md_path.read_text(encoding="utf-8"),
      skip_mulam=skip_mulam,
      min_long_word_len=min_long_word_len,
    )
    results[str(md_path.relative_to(root))] = rep
  return results


def find_column_split_fraction(
  image_or_path,
  *,
  search_range: tuple[float, float] = (0.42, 0.58),
  y_range: tuple[float, float] = (0.12, 0.90),
) -> float:
  """Estimate the bright whitespace column gutter fraction of a two-column page image."""
  from PIL import Image

  opened = False
  if isinstance(image_or_path, (str, Path)):
    im = Image.open(image_or_path)
    opened = True
  else:
    im = image_or_path
  try:
    w, h = im.size
    if w <= 2 or h <= 2:
      return 0.5
    x0 = max(0, min(w - 1, int(w * search_range[0])))
    x1 = max(x0 + 1, min(w, int(w * search_range[1])))
    y0 = max(0, min(h - 1, int(h * y_range[0])))
    y1 = max(y0 + 1, min(h, int(h * y_range[1])))
    strip = im.crop((x0, y0, x1, y1)).convert("L")
    resampling = getattr(Image, "Resampling", Image)
    profile_im = strip.resize((strip.width, 1), resample=resampling.BOX)
    cols = list(profile_im.getdata())
    if not cols or max(cols) == min(cols):
      return 0.5
    win = max(3, len(cols) // 16)
    half = win // 2
    best_idx = max(
      range(len(cols)),
      key=lambda i: sum(cols[max(0, i - half):min(len(cols), i + half + 1)])
      / max(1, min(len(cols), i + half + 1) - max(0, i - half)),
    )
    return (x0 + best_idx + 0.5) / w
  finally:
    if opened:
      im.close()


def split_two_column_image(
  image_path,
  output_dir: str | Path | None = None,
  *,
  gutter: float | None = None,
  overlap: float = 0.02,
  margin_x: float = 0.02,
  y_crop: tuple[float, float] = (0.0, 1.0),
  suffix_format: str = "_c{col}.png",
):
  """Crop a two-column page scan (path or PIL Image) into left/right overlapping strips around the detected whitespace gutter."""
  from PIL import Image

  opened = isinstance(image_path, (str, Path))
  src = Path(image_path) if opened else Path("page")
  im = Image.open(src) if opened else image_path
  try:
    w, h = im.size
    split = find_column_split_fraction(im) if gutter is None else float(gutter)
    y0 = max(0, min(h - 1, int(h * y_crop[0])))
    y1 = max(y0 + 1, min(h, int(h * y_crop[1])))
    left_box = (
      max(0, int(w * margin_x)),
      y0,
      min(w, int(w * min(1.0, split + overlap))),
      y1,
    )
    right_box = (
      max(0, int(w * max(0.0, split - overlap))),
      y0,
      max(1, min(w, int(w * (1.0 - margin_x)))),
      y1,
    )
    left_img = im.crop(left_box).copy()
    right_img = im.crop(right_box).copy()
  finally:
    if opened:
      im.close()

  if output_dir is None:
    return left_img, right_img

  out_root = Path(output_dir)
  out_root.mkdir(parents=True, exist_ok=True)
  left_path = out_root / f"{src.stem}{suffix_format.format(col=1)}"
  right_path = out_root / f"{src.stem}{suffix_format.format(col=2)}"
  left_img.save(left_path)
  right_img.save(right_path)
  return left_path, right_path


def split_two_column_images(
  image_paths_or_dir: str | Path | Sequence[str | Path],
  output_dir: str | Path,
  *,
  extensions: tuple[str, ...] = (".png", ".jpg", ".jpeg", ".tif", ".tiff", ".webp"),
  **kwargs,
) -> list[tuple[Path, Path]]:
  """Split a directory or sequence of two-column page images into ordered ``(left, right)`` column crops."""
  if isinstance(image_paths_or_dir, (str, Path)):
    src_dir = Path(image_paths_or_dir)
    ext_set = {e.lower() for e in extensions}
    paths = sorted(p for p in src_dir.iterdir() if p.is_file() and p.suffix.lower() in ext_set)
  else:
    paths = [Path(p) for p in image_paths_or_dir]
  return [split_two_column_image(p, output_dir=output_dir, **kwargs) for p in paths]


def extract_page_segments(text: str) -> tuple[str, list[tuple[str, str]]]:
  """Split ``text`` into ``(prelude, [(page_id, body_slice), ...])`` across ``[[P...]]`` markers."""
  matches = list(_PAGE_MARKER_RE.finditer(text or ""))
  if not matches:
    return text or "", []
  prelude = text[:matches[0].start()]
  segments: list[tuple[str, str]] = []
  for idx, m in enumerate(matches):
    end = matches[idx + 1].start() if idx + 1 < len(matches) else len(text)
    segments.append((m.group(1), text[m.end():end]))
  return prelude, segments


def _protected_token_spans(line: str) -> list[tuple[int, int]]:
  return [(m.start(), m.end()) for m in regex.finditer(r"\[\[(?:(?!\[\[|\]\]).)*\]\]", line)]


def _in_spans(idx: int, spans: list[tuple[int, int]]) -> bool:
  return any(start <= idx < end for start, end in spans)


def _split_column_row(
  line: str,
  *,
  min_gap_spaces: int,
  column_pipe: bool,
  split_col: int | None,
):
  spans = _protected_token_spans(line)
  if column_pipe:
    for m in regex.finditer(r"(?<!\\)\|", line):
      if not _in_spans(m.start(), spans):
        return line[:m.start()].strip(), line[m.end():].strip(), m.end()

  gap_re = regex.compile(rf"(?<=\S)(?:\t| {{{min_gap_spaces},}})(?=\S)")
  gaps = [m for m in gap_re.finditer(line) if not _in_spans(m.start(), spans)]
  if not gaps:
    return None
  if len(gaps) == 1 or split_col is None:
    chosen = max(gaps, key=lambda m: (m.end() - m.start(), m.end()))
  else:
    chosen = min(gaps, key=lambda m: (abs(m.end() - split_col), -(m.end() - m.start())))
  return line[:chosen.start()].strip(), line[chosen.end():].strip(), chosen.end()


def _clean_column_lines(lines: list[str], *, unwrap_latin_hyphens: bool) -> list[str]:
  trimmed = list(lines)
  while trimmed and not trimmed[0]:
    trimmed.pop(0)
  while trimmed and not trimmed[-1]:
    trimmed.pop()
  collapsed: list[str] = []
  for ln in trimmed:
    if not ln and (not collapsed or not collapsed[-1]):
      continue
    collapsed.append(ln)
  if unwrap_latin_hyphens and collapsed:
    joined = "\n".join(collapsed)
    joined = regex.sub(r"([A-Za-z])- *\n([A-Za-z])", r"\1\2", joined)
    collapsed = joined.splitlines()
  return collapsed


def decolumnize_two_column_page(
  text: str,
  *,
  split_col: int | None = None,
  min_gap_spaces: int = 4,
  column_pipe: bool = True,
  unwrap_latin_hyphens: bool = False,
) -> str:
  """Reorder a single page's side-by-side two-column OCR text into left column followed by right column."""
  raw_lines = (text or "").splitlines()
  inferred_starts: list[int] = []
  for ln in raw_lines:
    if not ln.strip():
      continue
    split = _split_column_row(ln, min_gap_spaces=min_gap_spaces, column_pipe=column_pipe, split_col=split_col)
    if split is not None and split[0] and split[1]:
      inferred_starts.append(split[2])

  target_col = split_col if split_col is not None else (
    int(statistics.median(inferred_starts)) if inferred_starts else None
  )
  if split_col is not None:
    indent_thresh = max(min_gap_spaces, int(split_col * 0.65))
  elif target_col is not None and target_col >= 15:
    indent_thresh = max(12, int(target_col * 0.65))
  else:
    indent_thresh = None

  left_col: list[str] = []
  right_col: list[str] = []
  for ln in raw_lines:
    stripped = ln.strip()
    if not stripped:
      left_col.append("")
      right_col.append("")
      continue
    split = _split_column_row(ln, min_gap_spaces=min_gap_spaces, column_pipe=column_pipe, split_col=target_col)
    if split is not None:
      lpart, rpart, _ = split
      if lpart:
        left_col.append(lpart)
      if rpart:
        right_col.append(rpart)
      continue
    leading = len(ln) - len(ln.lstrip(" \t"))
    if indent_thresh is not None and leading >= indent_thresh:
      right_col.append(stripped)
    else:
      left_col.append(stripped)

  left_clean = _clean_column_lines(left_col, unwrap_latin_hyphens=unwrap_latin_hyphens)
  right_clean = _clean_column_lines(right_col, unwrap_latin_hyphens=unwrap_latin_hyphens)
  if left_clean and right_clean:
    return "\n".join(left_clean) + "\n\n" + "\n".join(right_clean)
  return "\n".join(left_clean or right_clean)


def decolumnize_two_column_markdown(text: str, **kwargs) -> str:
  """Apply :func:`decolumnize_two_column_page` independently inside each ``[[P...]]`` page segment."""
  prelude, segments = extract_page_segments(text)
  if not segments:
    return decolumnize_two_column_page(text, **kwargs)

  out_parts: list[str] = []
  if prelude.strip():
    out_parts.append(decolumnize_two_column_page(prelude, **kwargs))
  for pid, body in segments:
    decol = decolumnize_two_column_page(body, **kwargs)
    if decol:
      sep = "\n\n" if body.startswith("\n\n") else ("\n" if body.startswith("\n") else " ")
      out_parts.append(f"[[P{pid}]]{sep}{decol}")
    else:
      out_parts.append(f"[[P{pid}]]")
  return "\n\n".join(part for part in out_parts if part)


def segment_reference_entries(
  text: str,
  *,
  unwrap_latin_hyphens: bool = False,
) -> list[str]:
  """Split blank-line-separated reference/index entries and unwrap wrapped physical lines cleanly."""
  entries: list[str] = []
  for raw_block in regex.split(r"\n\s*\n", (text or "").strip()):
    lines = [ln.strip() for ln in raw_block.splitlines() if ln.strip()]
    if not lines:
      continue
    if unwrap_latin_hyphens:
      joined = "\n".join(lines)
      joined = regex.sub(r"([A-Za-z])- *\n([A-Za-z])", r"\1\2", joined)
      lines = [ln.strip() for ln in joined.splitlines() if ln.strip()]
    merged = regex.sub(r"\s+", " ", " ".join(lines)).strip()
    if merged:
      entries.append(merged)
  return entries


def _normalize_alignment_surface(text: str) -> str:
  """Normalize OCR/witness text for script-aware alignment (resolved edits, folded Latin diacritics)."""
  s = _EDITORIAL_OLD_SUGGESTION_PATTERN.sub(r"\1", text or "")
  s = regex.sub(r"\[\^[^\]\n]+\]:?", " ", s)
  s = _PAGE_MARKER_RE.sub(" ", s)
  s = s.replace("[[??]]", " ")
  s = unicodedata.normalize("NFD", s)
  out_chars: list[str] = []
  for ch in s:
    if out_chars and unicodedata.category(ch).startswith("M") and out_chars[-1].isascii() and out_chars[-1].isalpha():
      continue
    out_chars.append(ch)
  s = unicodedata.normalize("NFC", "".join(out_chars)).lower()
  s = s.replace("ँ", "ं").replace("।", " ").replace("॥", " ")
  return regex.sub(r"[^\p{L}\p{N}]+", " ", s).strip()


def _alignment_features(text: str) -> tuple[str, list[str], set[str], set[str]]:
  norm = _normalize_alignment_surface(text)
  tokens = [tok for tok in norm.split() if len(tok) >= 2]
  if not tokens and norm:
    tokens = norm.split()
  trigrams: set[str] = set()
  for tok in tokens:
    if len(tok) < 3:
      trigrams.add(tok)
    else:
      trigrams.update(tok[i:i + 3] for i in range(len(tok) - 2))
  return norm, tokens, set(tokens), trigrams


def _score_entry_against_page(entry_feats, page_feats) -> float:
  _, e_tokens, e_word_set, e_trigrams = entry_feats
  _, _, p_word_set, p_trigrams = page_feats
  if not e_tokens or not (p_word_set or p_trigrams):
    return 0.0
  head = e_tokens[0]
  if head in p_word_set:
    head_score = 1.0
  elif len(head) >= 3:
    h_tris = {head[i:i + 3] for i in range(len(head) - 2)}
    head_score = len(h_tris & p_trigrams) / len(h_tris) if h_tris else 0.0
  else:
    head_score = 0.0
  word_hits = len(e_word_set & p_word_set) / len(e_word_set) if e_word_set else 0.0
  tri_recall = len(e_trigrams & p_trigrams) / len(e_trigrams) if e_trigrams else 0.0
  return 0.45 * head_score + 0.30 * word_hits + 0.25 * tri_recall


def _score_entry_pair(a_feats, b_feats) -> float:
  _, a_tokens, a_words, a_tris = a_feats
  _, b_tokens, b_words, b_tris = b_feats
  if not a_tokens or not b_tokens:
    return 0.0
  ha, hb = a_tokens[0], b_tokens[0]
  if ha == hb:
    head_score = 1.0
  else:
    ta = {ha[i:i + 3] for i in range(max(1, len(ha) - 2))} if len(ha) >= 3 else {ha}
    tb = {hb[i:i + 3] for i in range(max(1, len(hb) - 2))} if len(hb) >= 3 else {hb}
    head_score = (2.0 * len(ta & tb)) / (len(ta) + len(tb))
  word_jacc = len(a_words & b_words) / len(a_words | b_words) if (a_words or b_words) else 0.0
  tri_dice = (2.0 * len(a_tris & b_tris)) / (len(a_tris) + len(b_tris)) if (a_tris or b_tris) else 0.0
  return 0.45 * head_score + 0.30 * word_jacc + 0.25 * tri_dice


def align_entries_to_pages(
  entries: Sequence[str],
  ocr_text: str,
  *,
  step_cost: float = 0.01,
  skip_penalty: float = 0.08,
  min_score: float = 0.35,
) -> list[dict]:
  """Monotonically align ordered witness ``entries`` to ``[[P...]]`` pages in ``ocr_text`` via Viterbi DP."""
  entry_list = list(entries)
  if not entry_list:
    return []
  _, segments = extract_page_segments(ocr_text)
  if not segments:
    raise ValueError("ocr_text must contain at least one [[Pnnn]] page marker")

  page_ids = [pid for pid, _ in segments]
  page_feats = [_alignment_features(body) for _, body in segments]
  entry_feats = [_alignment_features(entry) for entry in entry_list]
  n_entries = len(entry_list)
  n_pages = len(page_ids)

  scores = [
    [_score_entry_against_page(entry_feats[i], page_feats[p]) for p in range(n_pages)]
    for i in range(n_entries)
  ]
  dp = [[0.0] * n_pages for _ in range(n_entries)]
  back = [[0] * n_pages for _ in range(n_entries)]

  for p in range(n_pages):
    extra_skip = skip_penalty if p > 1 else 0.0
    dp[0][p] = scores[0][p] - step_cost * p - extra_skip

  for i in range(1, n_entries):
    best_skip_val = float("-inf")
    best_skip_idx = 0
    for q in range(n_pages):
      best_prev_val = dp[i - 1][q]
      best_prev_idx = q
      if q >= 1:
        next_cand = dp[i - 1][q - 1] - step_cost
        if next_cand > best_prev_val:
          best_prev_val = next_cand
          best_prev_idx = q - 1
      if q >= 2:
        skip_enter = dp[i - 1][q - 2] - 2 * step_cost - skip_penalty
        shifted_skip = best_skip_val - step_cost
        if skip_enter >= shifted_skip:
          best_skip_val = skip_enter
          best_skip_idx = q - 2
        else:
          best_skip_val = shifted_skip
        if best_skip_val > best_prev_val:
          best_prev_val = best_skip_val
          best_prev_idx = best_skip_idx
      dp[i][q] = best_prev_val + scores[i][q]
      back[i][q] = best_prev_idx

  last_p = max(range(n_pages), key=lambda p: dp[n_entries - 1][p])
  chosen = [0] * n_entries
  chosen[n_entries - 1] = last_p
  for i in range(n_entries - 1, 0, -1):
    chosen[i - 1] = back[i][chosen[i]]

  return [
    {
      "entry": entry_list[i],
      "page_id": page_ids[chosen[i]],
      "page_index": chosen[i],
      "score": round(scores[i][chosen[i]], 4),
      "low_confidence": scores[i][chosen[i]] < min_score,
    }
    for i in range(n_entries)
  ]


def insert_page_markers_from_witness(
  entries: Sequence[str],
  ocr_text: str,
  **kwargs,
) -> tuple[str, dict]:
  """Prepend ``[[P...]]`` markers to witness ``entries`` using monotonic page alignment."""
  _, segments = extract_page_segments(ocr_text)
  page_ids = [pid for pid, _ in segments]
  alignments = align_entries_to_pages(entries, ocr_text, **kwargs)
  if not alignments:
    return "", {
      "alignments": [],
      "assigned_pages": [],
      "skipped_pages": page_ids,
      "low_confidence_entries": [],
    }

  out_entries: list[str] = []
  assigned_pages: list[str] = []
  seen_pages: set[str] = set()
  for rec in alignments:
    pid = rec["page_id"]
    entry = rec["entry"].strip()
    if pid not in seen_pages:
      seen_pages.add(pid)
      assigned_pages.append(pid)
      out_entries.append(f"[[P{pid}]] {entry}")
    else:
      out_entries.append(entry)

  skipped_pages = [pid for pid in page_ids if pid not in seen_pages]
  low_conf = [idx for idx, rec in enumerate(alignments) if rec["low_confidence"]]
  summary = {
    "alignments": alignments,
    "assigned_pages": assigned_pages,
    "skipped_pages": skipped_pages,
    "low_confidence_entries": low_conf,
  }
  return "\n\n".join(out_entries), summary


def reorder_page_entries_by_witness(
  ocr_blocks: Sequence[str],
  witness_entries: Sequence[str],
  *,
  min_score: float = 0.25,
) -> dict:
  """Reorder column-scrambled ``ocr_blocks`` to match the true order of ``witness_entries``."""
  ocr_list = list(ocr_blocks)
  witness_list = list(witness_entries)
  o_feats = [_alignment_features(b) for b in ocr_list]
  w_feats = [_alignment_features(w) for w in witness_list]

  candidates = [
    (_score_entry_pair(o_feats[oi], w_feats[wi]), wi, oi)
    for wi in range(len(witness_list))
    for oi in range(len(ocr_list))
  ]
  candidates.sort(key=lambda item: (-item[0], item[1], item[2]))

  matched_o: set[int] = set()
  matched_w: dict[int, tuple[int, float]] = {}
  for score, wi, oi in candidates:
    if score < min_score:
      break
    if wi in matched_w or oi in matched_o:
      continue
    matched_w[wi] = (oi, score)
    matched_o.add(oi)

  pairs: list[dict] = []
  ordered_ocr: list[str] = []
  unmatched_witness: list[int] = []
  for wi in range(len(witness_list)):
    if wi in matched_w:
      oi, score = matched_w[wi]
      pairs.append({
        "witness_index": wi,
        "witness": witness_list[wi],
        "ocr_index": oi,
        "ocr": ocr_list[oi],
        "score": round(score, 4),
      })
      ordered_ocr.append(ocr_list[oi])
    else:
      unmatched_witness.append(wi)

  unmatched_ocr = [i for i in range(len(ocr_list)) if i not in matched_o]
  return {
    "pairs": pairs,
    "ordered_ocr_blocks": ordered_ocr,
    "unmatched_ocr": unmatched_ocr,
    "unmatched_witness": unmatched_witness,
  }


_STUTTER_FM_RE = regex.compile(r"^\+\+\+\n.*?\n\+\+\+[ \t]*\n?", regex.S)
_STUTTER_PUNCT_RE = regex.compile(r"([:;,\u0964\u0965])(?:[ \t]*\n?[ \t]*\1){2,}")
_STUTTER_3X_TOKEN_RE = regex.compile(
  r"(?<![A-Za-z0-9\u0900-\u097F])"
  r"([A-Za-z\u0900-\u097F][A-Za-z0-9'\u0900-\u097F-]*)"
  r"(?:[ \t]*\n?[ \t]*\1){2,}"
  r"(?![A-Za-z0-9\u0900-\u097F])"
)
_STUTTER_2X_NEWLINE_TOKEN_RE = regex.compile(
  r"(?<![A-Za-z0-9\u0900-\u097F])"
  r"([A-Za-z\u0900-\u097F][A-Za-z0-9'\u0900-\u097F-]{2,})"
  r"[ \t]*\n[ \t]*\1"
  r"(?![A-Za-z0-9\u0900-\u097F])"
)
_STUTTER_PHRASE_RE = regex.compile(
  r"((?:[A-Za-z\u0900-\u097F(\[][A-Za-z0-9'\u0900-\u097F()\[\],;:\-]*[ \t]+){2,}"
  r"[A-Za-z\u0900-\u097F(\[][A-Za-z0-9'\u0900-\u097F()\[\],;:\-]*)"
  r"(?:[ \t]*\n?[ \t]*\1){1,}"
)
_BROKEN_DEVA_CONJUNCT_WRAP_RE = regex.compile(
  r"(?<=[\u0915-\u0939]\u094d)[ \t]*\n(?![ \t]*\n)[ \t]*(?=[\u0915-\u0939][\u093e-\u094c\u0902\u0903]?(?![\u0900-\u097F]))"
)
_BROKEN_DEVA_MATRA_WRAP_RE = regex.compile(
  r"(?<=[\u0900-\u097F])[ \t]*\n(?![ \t]*\n)[ \t]*(?=[\u093e-\u094d\u0902\u0903])"
)
_SANSKRIT_VIPSA_TOKENS = frozenset({
  "यदा", "तदा", "यत्र", "तत्र", "यथा", "तथा", "ये", "ते", "यं", "तं", "या", "सा",
  "यद्", "तद्", "यत्", "तत्", "यो", "स", "पुनः", "पुनर्", "सर्वं", "सर्व", "एकं",
  "किं", "कथं", "क्व", "प्रत्येकं", "मुहुः", "शनैः", "नित्यं", "सदा",
})


def detect_faux_bold_stuttering(text: str) -> dict:
  """Detect PDF faux-bold / overprint stuttering and broken Devanāgarī wraps in extracted text.

  Catches repeated punctuation (``: : : :``), 3×+ consecutive identical tokens
  (same line or across line breaks), 2× multi-char tokens repeated across a
  newline, 2×+ consecutive 3+-word phrase stutters, and Devanāgarī conjunct /
  mātrā line-wrap splits (``कर्तव्यस्\\nय``, ``मुह्य\\nामि``). Genuine single-line
  2× Sanskrit *vīpsā* (``यदा यदा``, ``तत्र तत्र``) is not flagged.
  """
  m_fm = _STUTTER_FM_RE.match(text)
  body = text[m_fm.end():] if m_fm else text

  punct_repeats = [m.group(0) for m in _STUTTER_PUNCT_RE.finditer(body)]
  token_repeats = [m.group(0) for m in _STUTTER_3X_TOKEN_RE.finditer(body)]
  for m in _STUTTER_2X_NEWLINE_TOKEN_RE.finditer(body):
    if m.group(1) not in _SANSKRIT_VIPSA_TOKENS:
      token_repeats.append(m.group(0))
  phrase_repeats = [m.group(0)[:120] for m in _STUTTER_PHRASE_RE.finditer(body)]
  broken_deva_wraps = [
    body[max(0, m.start() - 10):min(len(body), m.end() + 10)]
    for m in list(_BROKEN_DEVA_CONJUNCT_WRAP_RE.finditer(body))
    + list(_BROKEN_DEVA_MATRA_WRAP_RE.finditer(body))
  ]

  has_stuttering = bool(punct_repeats or token_repeats or phrase_repeats or broken_deva_wraps)
  return {
    "has_stuttering": has_stuttering,
    "punct_repeats": punct_repeats,
    "token_repeats": token_repeats,
    "phrase_repeats": phrase_repeats,
    "broken_deva_wraps": broken_deva_wraps,
  }


def clean_faux_bold_stuttering(text: str, *, fix_deva_wraps: bool = True) -> str:
  """Repair PDF faux-bold / overprint stuttering in already-extracted text.

  Preserves TOML frontmatter (``+++...+++``) and genuine single-line 2× Sanskrit
  *vīpsā* (e.g. ``यदा यदा हि धर्मस्य``, ``तत्र तत्र``, ``पुनः पुनः``). When the
  source PDF is still available, prefer geometric deduplication during extraction
  (``PdfFontExtractor`` / ``dedupe_overlapping_spans`` or
  ``PdfContentStreamExtractor(..., dedup_fake_bold=True)``) over text-level cleanup.
  """
  if not text:
    return text
  m_fm = _STUTTER_FM_RE.match(text)
  fm = m_fm.group(0) if m_fm else ""
  body = text[len(fm):]

  if fix_deva_wraps:
    body = _BROKEN_DEVA_CONJUNCT_WRAP_RE.sub("", body)
    body = _BROKEN_DEVA_MATRA_WRAP_RE.sub("", body)

  # Iteratively collapse faux-bold punctuation, multi-word phrase repeats, and token repeats.
  prev = None
  while prev != body:
    prev = body
    body = _STUTTER_PUNCT_RE.sub(r"\1", body)
    body = _STUTTER_PHRASE_RE.sub(r"\1", body)
    body = _STUTTER_3X_TOKEN_RE.sub(r"\1", body)
    body = _STUTTER_2X_NEWLINE_TOKEN_RE.sub(
      lambda m: m.group(0) if m.group(1) in _SANSKRIT_VIPSA_TOKENS else m.group(1),
      body,
    )

  return fm + body


_STRAY_OCR_SCRIPT_RE = regex.compile(
  r"[\u0600-\u06FF\u0400-\u04FF\u4E00-\u9FFF\u3040-\u30FF\uAC00-\uD7AF\uFFFD]"
)
_DOUBTFUL_OCR_SPAN_RE = regex.compile(r"\[\[(?:[^\[\]|]+\|)?\?\?\]\]|\.\.\.\[\[\?\?\]\]")


def assess_ocr_quality(
  text: str,
  *,
  min_chars_per_page: int = 80,
  allow_cjk_or_arabic: bool = False,
  max_stray_script_chars: int = 3,
  soft_cap_ratio: float = 0.20,
) -> dict:
  """Assess extracted/OCR'd page-marked text (``[[P1]]..[[PN]]``) and compute the 1-in-5 vision cap.

  Flags pages that look blank/truncated, carry dense ``[[??]]`` / ``[[...|??]]`` spans,
  contain replacement or stray-script artifacts (CJK/Arabic/Cyrillic/U+FFFD on non-CJK scans),
  or show faux-bold overprint stuttering. Returns a summary dict with ``local_vision_soft_cap``
  (``max(1, ceil(total_pages * soft_cap_ratio))``, defaulting to 1 page per 5) and
  ``recommendation`` (``"ok"``, ``"spot_check_within_cap"``, or
  ``"escalate_kaggle_or_confirm_paid_vision"``).
  """
  _, segments = extract_page_segments(text or "")
  if not segments:
    segments = [("1", text or "")]

  flagged_pages: list[dict] = []
  for pid, slice_text in segments:
    stripped = slice_text.strip()
    reasons: list[str] = []
    if len(stripped) < min_chars_per_page:
      reasons.append(f"short_or_empty({len(stripped)} chars)")
    doubtful_count = len(_DOUBTFUL_OCR_SPAN_RE.findall(stripped))
    if doubtful_count >= 2:
      reasons.append(f"doubtful_spans({doubtful_count})")
    if not allow_cjk_or_arabic:
      stray_hits = _STRAY_OCR_SCRIPT_RE.findall(stripped)
      if len(stray_hits) > max_stray_script_chars:
        reasons.append(f"stray_script_chars({len(stray_hits)})")
    stutter = detect_faux_bold_stuttering(stripped)
    if stutter["has_stuttering"]:
      reasons.append("faux_bold_stuttering")
    if reasons:
      flagged_pages.append({"page": pid, "reasons": reasons})

  total_pages = len(segments)
  soft_cap = max(1, math.ceil(total_pages * soft_cap_ratio))
  flagged_count = len(flagged_pages)
  exceeds_soft_cap = flagged_count > soft_cap
  if flagged_count == 0:
    recommendation = "ok"
  elif exceeds_soft_cap:
    recommendation = "escalate_kaggle_or_confirm_paid_vision"
  else:
    recommendation = "spot_check_within_cap"

  return {
    "total_pages": total_pages,
    "flagged_pages": flagged_pages,
    "flagged_count": flagged_count,
    "flagged_ratio": round(flagged_count / total_pages, 4),
    "local_vision_soft_cap": soft_cap,
    "exceeds_soft_cap": exceeds_soft_cap,
    "recommendation": recommendation,
  }


