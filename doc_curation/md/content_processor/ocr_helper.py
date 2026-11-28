import os
from pathlib import Path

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

_LLM_PROOFREADING_STATE_RE = regex.compile(
  r"<details(?:\s+open)?\s*>\s*<summary>\s*"
  + regex.escape(LLM_PROOFREADING_STATE_SUMMARY)
  + r"\s*</summary>(.*?)</details>",
  flags=regex.DOTALL,
)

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


def strip_llm_proofreading_state(text: str) -> tuple[str, str | None]:
  """Remove an ``LLM proofreading state`` details block from Markdown body text."""
  match = _LLM_PROOFREADING_STATE_RE.search(text)
  if match is None:
    return text, None
  state_text = match.group(1).strip()
  before = text[:match.start()].rstrip()
  after = text[match.end():].lstrip("\n")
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
  block = Detail(title=LLM_PROOFREADING_STATE_SUMMARY, content=state_text.strip()).to_md_html().strip()
  match = _LLM_PROOFREADING_STATE_RE.search(content)
  if match is not None:
    new_content = f"{content[:match.start()]}{block}{content[match.end():]}"
  else:
    body = content.lstrip("\n")
    new_content = f"{block}\n\n{body}" if body else block
  if not dry_run:
    md.dump_to_file(metadata=metadata, content=new_content, dry_run=dry_run)
  return block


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
  """Check ``[[OLD|NEW]]``, ``[[??]]``, nested markers, and unclosed brackets."""
  self_identical_corrections = []
  both_empty_corrections = []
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
          elif "|" in inner:
            old, new = inner.split("|", 1)
            if old == "" and new == "":
              both_empty_corrections.append(token)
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
    "nested_marker_corrections": nested_marker_corrections,
    "unclosed_brackets": unclosed_brackets,
    "illegible_spans": illegible_spans,
  }


_EDITORIAL_OLD_SUGGESTION_PATTERN = regex.compile(
  r"\[\[(?:(?!\[\[|\]\]|\n)[^|])*\|((?:(?!\[\[|\]\]|\n).)*?)\]\]"
)


def _count_effective_asterisks(para: str) -> int:
  """Count unescaped Markdown ``*`` in ``para``, ignoring ``OLD`` in ``[[OLD|NEW]]``, ``[^*...]`` footnotes, and ``***`` rules."""
  if regex.fullmatch(r"\s*(?:\*\s*){3,}", para):
    return 0
  resolved = _EDITORIAL_OLD_SUGGESTION_PATTERN.sub(r"\1", para)
  resolved = regex.sub(r"\[\^\*[^\]\s]*\]", "", resolved)
  return resolved.replace("\\*", "").count("*")


def validate_proofread_markdown(
  text: str,
  *,
  expected_pages=None,
  ignore_html_tags=(),
  check_headings: bool = False,
  ignore_unspaced_page_markers: bool = False,
) -> dict:
  """Validate multi-page scan-proofread Markdown structure and editorial markers.

  Strips any active ``<details><summary>LLM proofreading state</summary>``
  tracker before validating the body. Checks ``[[Pnnn]]`` / ``[[Pi]]`` page
  coverage, ordering, duplicates, spacing, continuity artifacts (``[[CONT*]]``
  / ``[[FN_CONT*]]``), ``[^id]`` footnote pairing and duplicates, ``[[OLD|NEW]]``
  bracket hygiene (ignoring asterisks in ``OLD`` halves), raw HTML tags,
  unbalanced italic asterisks, and collects editorial flags for human review.
  """
  body, state_text = strip_llm_proofreading_state(text)
  page_info = _collect_page_marker_issues(body, expected_pages=expected_pages)
  fn_info = _collect_footnote_issues(body)
  bracket_info = _collect_editorial_bracket_issues(body)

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
    "leftover_tags": leftover_tags,
    "flags": flags,
    "html_tags": html_tags,
    "odd_asterisk_paragraphs": odd_asterisk_paragraphs,
  }
  if check_headings:
    from doc_curation.md.content_processor.section_helper import audit_headings
    report["heading_issues"] = audit_headings(body)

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
  )
  return report


def audit_proofread_dir(
  dir_path,
  *,
  ignore_html_tags=("details", "summary", "img", "br"),
  check_headings: bool = False,
  ignore_unspaced_page_markers: bool = False,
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
    )
    report["proofreaders"] = metadata.get("proofreader", [])
    results[str(md_path.relative_to(root))] = report
  return results
