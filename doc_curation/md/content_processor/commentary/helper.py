import dataclasses
import logging

import doc_curation.md.library

import regex

from indic_transliteration import sanscript

from doc_curation.md import content_processor
from doc_curation.md.content_processor.details.common import (
  get_detail_int_map,
  get_js_include_spans,
  parse_details,
  parse_top_level_details,
  split_details_and_gaps,
)
from doc_curation.md.content_processor.details.model import Detail
from doc_curation.md.file import MdFile
from doc_curation.md.library import arrangement
from doc_curation.utils import patterns

DEFAULT_AVATARIKA_PATTERNS = (
  r"अवतारिका",
  r"विनियोग(?!सङ्ग्रह|संग्रह)",
  r"प्रस्तावः",
  r"भूमिका",
  r"^विषयः$",
  r"^त्रिभुवनः\s*-\s*Note$",
)

DEFAULT_LEADING_COMPATIBLE_PATTERNS = (
  r"^मूलम्\s*[\(\-]\s*संयुक्तम्",
  r"^संयुक्त-मूलम्$",
  r"विस्तारः",
  r"^विश्वास-टिप्पनी(?:\s*-\s*.*)?$",
)

_MULA_OR_PADA_RE = regex.compile(r"^(?:मूलम्(?:\s*$|\s*-\s*(?!संयुक्तम्))|पद-?पाठः)")
_FRONTMATTER_RE = regex.compile(r"\A(?:\+\+\+.*?^\+\+\+|---.*?^---)\s*", flags=regex.DOTALL | regex.MULTILINE)
_INCLUDE_TITLE_VP_RE = regex.compile(r"title=[\"'][^\"']*विश्वास-प्रस्तुति")


def separate_parts(content, exclusion_pattern, inclusion_pattern=f"[{patterns.DEVANAGARI}]", replacement=r"\1\n\n<details><summary>मूलम्</summary>\n\n\2\n</details>\n\n"):
  content = regex.sub(rf"({exclusion_pattern})\s*({inclusion_pattern}[\s\S]+?)\s*(?={exclusion_pattern})", replacement, content)
  return content


def transliterate_init_ids(content, id_pattern=r"॥ *([०-९]+) *॥", source_script=sanscript.DEVANAGARI, dest_script=sanscript.IAST):
  """
  
  Sometimes, content may contain different but related identically numbered sections (eg. shloka and commentary). For fu
  rther processing, it may be convenient to distinguish them based on which appears first.
  
  :param content: 
  :param id_pattern: 
  :param source_script: 
  :param dest_script: 
  :return: 
  """
  matches = list(regex.finditer(id_pattern, content))
  ids = [x.group(1) for x in matches]
  id_counts = {}
  for id in ids:
    id_counts[id] = id_counts.get(id, 0) + 1

  for id, count in id_counts.items():
    if count != 2:
      logging.warning(f"{id} count is {count}. Skipping.")
    else:
      particular_id_pattern = regex.sub(r"\(.+?\)", id, id_pattern)
      replacement = regex.sub(r"\(.+?\)", sanscript.transliterate(id, source_script, dest_script), id_pattern).replace(" *", "")
      content = regex.sub(particular_id_pattern, replacement, content, count=1)
  
  return content


def _compile_patterns(patterns_seq):
  compiled = []
  for p in (patterns_seq or ()):
    compiled.append(p if hasattr(p, "search") else regex.compile(str(p)))
  return compiled


def _classify_run_for_wrappers(
  run_items,
  left_kind,
  right_kind,
  block_name,
  avatarika_block_name,
  avatarika_res,
  leading_res,
):
  """Assign each item in a contiguous wrappable run to ``avatarika_block_name`` or ``block_name``.

  ``run_items`` is a list of ``(start, end, title)`` tuples.
  """
  if not avatarika_block_name:
    return [block_name] * len(run_items)

  k = len(run_items)
  raw_kinds = []
  for _, _, title in run_items:
    if any(p.search(title) for p in avatarika_res):
      raw_kinds.append("AV")
    elif any(p.search(title) for p in leading_res):
      raw_kinds.append("LEAD")
    else:
      raw_kinds.append("TIKA")

  # Rule A: file-top introductory bhūmikā block(s) sitting alongside an explicit
  # avatārikā/viniyoga immediately before the first VP (provided the run doesn't
  # contain a standalone मूलम् / पद-पाठः pratīka unit).
  if (
    left_kind == "START"
    and right_kind in ("VP", "INC_VP")
    and "AV" in raw_kinds
    and not any(_MULA_OR_PADA_RE.search(t) for _, _, t in run_items)
  ):
    return [avatarika_block_name] * k

  labels = [block_name if rk == "TIKA" else None for rk in raw_kinds]

  # Trailing AV/LEAD suffix directly before VP/INC_VP belongs to the upcoming VP.
  if right_kind in ("VP", "INC_VP"):
    idx = k - 1
    while idx >= 0 and raw_kinds[idx] in ("AV", "LEAD"):
      labels[idx] = avatarika_block_name
      idx -= 1

  # Leading AV/LEAD prefix at the very start of the file belongs to avatārikā.
  if left_kind == "START":
    idx = 0
    while idx < k and raw_kinds[idx] in ("AV", "LEAD"):
      labels[idx] = avatarika_block_name
      idx += 1

  # Any remaining LEAD block immediately followed by an AV block joins it (right-to-left).
  for idx in range(k - 2, -1, -1):
    if labels[idx] is None and labels[idx + 1] == avatarika_block_name:
      labels[idx] = avatarika_block_name

  # Default any remaining undecided AV/LEAD block to block_name (सर्वाष् टीकाः)
  # so mid-run blocks never split a single cluster's सर्वाष् टीकाः wrapper.
  return [lbl if lbl is not None else block_name for lbl in labels]


def merge_adjacent_detail_wrappers(content, wrapper_names=("सर्वाष् टीकाः",), skip_js_includes=True):
  """Merge consecutive top-level wrapper blocks with identical summary separated only by whitespace."""
  if not content or "<details" not in content:
    return content
  names = set(wrapper_names)
  changed = True
  while changed:
    changed = False
    det_blocks = parse_details(
      content, skip_js_includes=skip_js_includes, recursive=False, require_summary=False
    )
    inc_spans = get_js_include_spans(content) if skip_js_includes else []
    for i in range(len(det_blocks) - 1):
      b1, b2 = det_blocks[i], det_blocks[i + 1]
      t1, t2 = b1.title.strip(), b2.title.strip()
      if t1 not in names or t1 != t2:
        continue
      gap = content[b1.end:b2.start]
      if gap.strip():
        continue
      # Never merge across an intervening js_include
      if any(b1.end <= s and e <= b2.start for s, e in inc_spans):
        continue
      merged_inner = "\n\n".join(x for x in (b1.body_raw.strip(), b2.body_raw.strip()) if x)
      open_tag = f"<details{b1.attrs}><summary>{b1.title}</summary>"
      merged_blk = f"{open_tag}\n\n{merged_inner}\n</details>"
      content = content[:b1.start] + merged_blk + content[b2.end:]
      changed = True
      break
  return content


def wrap_commentaries_in_details(
  content,
  block_name="सर्वाष् टीकाः",
  exclude=("विश्वास-प्रस्तुतिः",),
  avatarika_block_name=None,
  avatarika_patterns=DEFAULT_AVATARIKA_PATTERNS,
  leading_compatible_patterns=DEFAULT_LEADING_COMPATIBLE_PATTERNS,
  skip_js_includes=True,
  exclude_open_patterns=(),
  vp_pattern=r"विश्वास-प्रस्तुति",
  merge_adjacent_wrappers=False,
):
  """Wrap runs of non-excluded top-level <details> blocks in named wrapper block(s).

  Consecutive top-level <details> blocks (separated only by whitespace) whose
  summary title matches none of the ``exclude`` regexes nor wrapper names
  themselves are grouped, and each maximal group is wrapped as::

    <details><summary>{block_name}</summary>

    <original blocks joined by blank lines>
    </details>

  When ``avatarika_block_name`` (eg. ``"सर्वा अवतारिकाः"``) is supplied, each
  contiguous run is further partitioned into avatārikā/viniyoga sub-runs
  (wrapped in ``avatarika_block_name``) and commentary/mūlam/padapāṭha/translation
  sub-runs (wrapped in ``block_name``), with context-sensitive handling of
  leading-compatible blocks such as ``मूलम् (संयुक्तम्)`` and ``विस्तारः``.

  :param exclude: regexes (strings, compiled on the fly, or pre-compiled
    patterns with a ``search`` method) matched with ``search`` against the
    stripped summary title. A block is excluded when any regex matches, eg.
    ``exclude=[r"^विश्वास-प्रस्तुतिः"]`` skips ``विश्वास-प्रस्तुतिः`` as well
    as suffixed variants like ``विश्वास-प्रस्तुतिः - DP_१ - ०१``. Anchor with
    ``^...$`` for exact-title matching.
  :param skip_js_includes: When True (default), balanced
    ``<div class="js_include"...>...</div>`` blocks are treated as atomic
    boundaries and never mutated or parsed internally.
  :param exclude_open_patterns: optional regexes matching titles that should be
    left unwrapped only when their opening tag has the ``open`` attribute (eg.
    ``<details open><summary>विश्वास-टिप्पनी</summary>``).

  Excluded blocks (eg. विश्वास-प्रस्तुतिः), ``js_include`` divs, pre-existing
  wrapper blocks and any non-whitespace content (headings, audio embeds, bare
  text) break groups and are left in place. Inner block text is preserved
  byte-for-byte. Idempotent: re-running leaves already-wrapped content untouched.
  """
  if not content or "<details" not in content:
    return content

  exclude_res = _compile_patterns(exclude)
  exclude_open_res = _compile_patterns(exclude_open_patterns)
  avatarika_res = _compile_patterns(avatarika_patterns) if avatarika_block_name else []
  leading_res = _compile_patterns(leading_compatible_patterns) if avatarika_block_name else []
  vp_re = vp_pattern if hasattr(vp_pattern, "search") else regex.compile(str(vp_pattern))

  inc_spans = get_js_include_spans(content) if skip_js_includes else []
  det_blocks = parse_details(
    content, skip_js_includes=skip_js_includes, recursive=False, require_summary=False
  )
  if not det_blocks:
    return content
  det_spans = [(b.start, b.end) for b in det_blocks]

  fm_match = _FRONTMATTER_RE.match(content)
  body_start = fm_match.end() if fm_match else 0

  wrapper_names = {block_name}
  if avatarika_block_name:
    wrapper_names.add(avatarika_block_name)

  # Build a unified sorted list of strictly disjoint top-level items:
  # (start, end, kind, title) where kind in {"DET", "VP", "EXCL", "INC_VP", "INC_OTHER"}.
  # Ignore js_include spans nested inside a top-level <details> block (the outer
  # <details> owns that byte range and preserves it verbatim).
  top_inc_spans = [
    (s, e) for s, e in inc_spans
    if not any(ds <= s and e <= de for ds, de in det_spans)
  ]

  items = []
  for s, e in top_inc_spans:
    gt = content.find(">", s, e)
    open_tag = content[s:gt + 1] if gt != -1 else content[s:e]
    is_vp_inc = (
      bool(vp_re.search(open_tag))
      or "vishvAsa-prastutiH/" in open_tag
      or "sarva-prastutiH/" in open_tag
    )
    items.append((s, e, "INC_VP" if is_vp_inc else "INC_OTHER", ""))

  for blk in det_blocks:
    title = blk.title
    is_open = "open" in blk.attrs.lower().split()
    contains_vp = bool(
      avatarika_block_name
      and (
        any("विश्वास-प्रस्तुति" in child.title for child in parse_details(blk.body_raw, recursive=True, skip_js_includes=False))
        or _INCLUDE_TITLE_VP_RE.search(blk.body_raw)
      )
    )
    is_excluded = (
      title in wrapper_names
      or any(p.search(title) for p in exclude_res)
      or (is_open and any(p.search(title) for p in exclude_open_res))
      or contains_vp
    )
    if is_excluded:
      kind = "VP" if (vp_re.search(title) or contains_vp) else "EXCL"
    else:
      kind = "DET"
    items.append((blk.start, blk.end, kind, title))

  items.sort(key=lambda x: x[0])

  parts = []
  pos = 0
  i = 0
  n = len(items)
  while i < n:
    if items[i][2] != "DET":
      parts.append(content[pos:items[i][1]])
      pos = items[i][1]
      i += 1
      continue

    j = i
    while (
      j + 1 < n
      and items[j + 1][2] == "DET"
      and not content[items[j][1]:items[j + 1][0]].strip()
    ):
      j += 1

    if i == 0:
      left_kind = "START" if not content[body_start:items[i][0]].strip() else "SEP"
    else:
      left_kind = "SEP" if content[items[i - 1][1]:items[i][0]].strip() else items[i - 1][2]

    if j + 1 == n:
      right_kind = "END" if not content[items[j][1]:].strip() else "SEP"
    else:
      right_kind = "SEP" if content[items[j][1]:items[j + 1][0]].strip() else items[j + 1][2]

    run_items = [(items[k][0], items[k][1], items[k][3]) for k in range(i, j + 1)]
    labels = _classify_run_for_wrappers(
      run_items=run_items,
      left_kind=left_kind,
      right_kind=right_kind,
      block_name=block_name,
      avatarika_block_name=avatarika_block_name,
      avatarika_res=avatarika_res,
      leading_res=leading_res,
    )

    # Emit consecutive sub-runs sharing the same wrapper label.
    wrapped_chunks = []
    sub_start = 0
    while sub_start < len(run_items):
      sub_label = labels[sub_start]
      sub_end = sub_start
      while sub_end + 1 < len(run_items) and labels[sub_end + 1] == sub_label:
        sub_end += 1
      inner = "\n\n".join(
        content[run_items[k][0]:run_items[k][1]] for k in range(sub_start, sub_end + 1)
      )
      wrapped_chunks.append(f"<details><summary>{sub_label}</summary>\n\n{inner}\n</details>")
      sub_start = sub_end + 1

    parts.append(content[pos:items[i][0]])
    parts.append("\n\n".join(wrapped_chunks))
    pos = items[j][1]
    i = j + 1

  parts.append(content[pos:])
  result = "".join(parts)
  if merge_adjacent_wrappers:
    result = merge_adjacent_detail_wrappers(
      result,
      wrapper_names=wrapper_names,
      skip_js_includes=skip_js_includes,
    )
  return result


def wrap_vedic_details(content, *args, **kwargs):
  """Wrap non-``विश्वास-प्रस्तुतिः`` Vedic details into ``सर्वा अवतारिकाः`` and ``सर्वाष् टीकाः``.

  Compatible with ``MdFile.transform`` (accepts extra ``metadata``/keyword args).
  Leaves ``विश्वास-प्रस्तुतिः*``, ``विनियोगसङ्ग्रहः``, explicitly-open
  ``विश्वास-टिप्पनी``, pre-existing wrapper blocks, and all ``js_include`` divs
  untouched.
  """
  return wrap_commentaries_in_details(
    content,
    block_name="सर्वाष् टीकाः",
    exclude=(r"विश्वास-प्रस्तुति", r"^विनियोगसङ्ग्रहः$", r"^Summary\b"),
    avatarika_block_name="सर्वा अवतारिकाः",
    skip_js_includes=True,
    exclude_open_patterns=(r"^विश्वास-टिप्पनी",),
  )


def collapse_details_to_end(content, title="द्राविडी", title_pattern=None, separator="\n\n"):
  """Merge all matching top-level detail blocks into one block at the end.

  Details whose summary fully matches ``title_pattern`` (default: the literal
  ``title``) are removed and their bodies are joined, in document order, into a
  single ``title`` detail appended at the end of the content. Surrounding blank
  lines are normalized; text inside other details and elsewhere is untouched.
  Idempotent when a single matching block already sits at the end.
  """
  if "<details" not in (content or ""):
    return content
  if title_pattern is None:
    title_pattern = regex.escape(title)
  if isinstance(title_pattern, str):
    title_pattern = regex.compile(title_pattern)

  matched_spans = []
  bodies = []
  for (start, end, detail_title, body) in parse_top_level_details(content):
    if not title_pattern.fullmatch(detail_title):
      continue
    bodies.append(body)
    matched_spans.append((start, end))

  if not matched_spans:
    return content
  if len(matched_spans) == 1 and not content[matched_spans[0][1]:].strip():
    return content

  segments = []
  pos = 0
  for (start, end) in matched_spans:
    segments.append(content[pos:start])
    pos = end
  segments.append(content[pos:])
  segments = [segment.strip("\n") for segment in segments]
  segments = [segment for segment in segments if segment.strip()]

  merged = Detail(title=title, content=separator.join(body for body in bodies if body)).to_md_html()
  new_content = separator.join(segments)
  if new_content.strip():
    return f"{new_content}{separator}{merged}\n"
  return f"{merged}\n"


_DEV_DIGITS_TRANS = str.maketrans("0123456789", "०१२३४५६७८९")


@dataclasses.dataclass(frozen=True)
class PrastutiItem:
  """One top-level ``विश्वास-प्रस्तुतिः`` unit (inline ``<details>`` or external ``js_include``) in document order."""

  kind: str  # "INLINE_VP" or "EXT_VP"
  start: int
  end: int
  title: str
  url: str = ""
  body: str = ""
  inline_idx: int | None = None
  top_idx: int = 0


def extract_prastuti_incipit(
  body: str,
  *,
  num_words: int = 2,
  target_title_length: int = 15,
  strip_svaras: bool = False,
) -> str:
  """Extract a short clean opening incipit from a ``विश्वास-प्रस्तुतिः`` block body."""
  from doc_curation.md.library import metadata_helper

  gloss_re = regex.compile(r"\+\+\+\((?:[^()]|\([^()]*\))*?\)\+\+\+")
  cleaned = gloss_re.sub("", body or "")
  if strip_svaras:
    cleaned = regex.sub(r"\[\[[^\]|]*\|([^\]]*)\]\]", r"\1", cleaned)
    cleaned = regex.sub(r"\+\+\+.*?\+\+\+", "", cleaned, flags=regex.DOTALL)
    cleaned = regex.sub(r"<[^>]+>", " ", cleaned)
    cleaned = sanscript.SCHEMES[sanscript.DEVANAGARI].remove_svaras(cleaned)
    cleaned = regex.sub(r"[\u1CD0-\u1CFF\u0951-\u0954\uA8E0-\uA8FF\u093C]+", "", cleaned)
  incipit = metadata_helper.title_from_text(
    text=cleaned,
    num_words=num_words,
    target_title_length=target_title_length,
  ) or ""
  if strip_svaras:
    incipit = regex.sub(r"[\[\]]", "", incipit).strip()
  return incipit


def add_verse_ids_to_prastuti(
  content,
  *,
  base_title="विश्वास-प्रस्तुतिः",
  num_words=2,
  target_title_length=15,
  include_incipit=True,
  replace_existing=False,
  metadata=None,
  sequential_ids=False,
  strip_svaras=False,
  preserve_paren_pattern=None,
):
  """Suffix ``<details open><summary>विश्वास-प्रस्तुतिः</summary>`` titles with ``- VERSE_ID [incipit]``.

  Extracts the verse identifier from ``॥ ... ॥`` inside each top-level
  ``base_title`` block (skipping ``js_include`` wrappers) and appends short
  opening words via ``metadata_helper.title_from_text`` — e.g.
  ``विश्वास-प्रस्तुतिः - ५.१ श्रुत्वैतान्`` — so individual verses can be
  selectively included via ``js_include`` ``detailsPattern``.

  When ``sequential_ids=True``, assigns zero-padded Devanāgarī ordinal IDs
  (``०१``..``NN``, 3 digits when ``>= 100`` blocks) across all top-level
  ``base_title`` blocks even when blocks lack embedded ``॥ num ॥`` markers.
  When ``strip_svaras=True``, strips Vedic accent marks, ``[[old|new]]``
  annotations, and inline ``+++...+++`` notes before computing the incipit.
  ``preserve_paren_pattern`` preserves matching qualifier tags (e.g.
  ``(1/20 व्यत्यस्त-स्वराः)``) at the end of the summary title.

  Preserves block bodies and existing ``define_footnotes_near_use`` layout
  byte-for-byte; idempotent when blocks already carry ``- VERSE_ID``.
  """
  if not content or base_title not in content:
    return content

  verse_num_re = regex.compile(
    r"(?:॥[ \t]*॥[ \t]*([०-९0-9]+(?:[,।\.][०-९0-9]+)*)(?:च्द्|एफ़|एफ्|एf|cd|ef)[।॥]?|"
    r"॥[ \t]*((?:[\u0905-\u0939]\.[ \t]*)?[०-९0-9](?:[०-९0-9]|[\.:।\- \t]+(?=[०-९0-9]))*[:?]?)(?:[ \t]*-)?[ \t]*(?:॥|।|$|\([^)\n]*\)|\+\+\+|ॐ)|"
    r"(?:[।]|[ \t])[ \t]*([०-९0-9](?:[०-९0-9]|[\.:।\-]+(?=[०-९0-9]))*[:?]?)[ \t]*॥)",
    flags=regex.MULTILINE,
  )
  preserve_re = (
    preserve_paren_pattern
    if (preserve_paren_pattern is None or hasattr(preserve_paren_pattern, "findall"))
    else regex.compile(str(preserve_paren_pattern))
  )
  escaped_base = regex.escape(base_title)
  any_vp_re = regex.compile(rf"^{escaped_base}(?:\s*-\s*.*|\s+\([^)]*\))?$")
  if replace_existing:
    existing_re = any_vp_re
  elif sequential_ids or preserve_re is not None:
    existing_re = regex.compile(rf"^{escaped_base}(?:\s+\([^)]*\))?$")
  else:
    existing_re = regex.compile(rf"^{escaped_base}$")

  spans = parse_details(content, skip_js_includes=True)
  if not spans:
    return content

  matching_indices = [
    idx for idx, blk in enumerate(spans)
    if any_vp_re.fullmatch(blk.title)
  ]
  seq_pos_by_span = {span_idx: ord_idx for ord_idx, span_idx in enumerate(matching_indices)}
  width = 3 if len(matching_indices) >= 100 else 2

  parts = []
  pos = 0
  for span_idx, blk in enumerate(spans):
    start, end, title, body = blk.start, blk.end, blk.title, blk.body
    parts.append(content[pos:start])
    block = blk.raw
    stripped_title = title
    if existing_re.fullmatch(stripped_title):
      vid = None
      if sequential_ids:
        vid = f"{seq_pos_by_span[span_idx] + 1:0{width}d}".translate(_DEV_DIGITS_TRANS)
      else:
        nums = [a or b or c for a, b, c in verse_num_re.findall(body)]
        if nums:
          vid = (
            regex.sub(r"\s+", "", nums[-1])
            .replace("।", ".")
            .replace(",", ".")
            .replace("-", ".")
            .rstrip(".")
            .translate(_DEV_DIGITS_TRANS)
          )
          if vid.endswith(":"):
            vid = vid[:-1] + ".१"
      if vid:
        suffix = vid
        if include_incipit:
          incipit = extract_prastuti_incipit(
            body,
            num_words=num_words,
            target_title_length=target_title_length,
            strip_svaras=strip_svaras,
          )
          if incipit:
            suffix = f"{vid} {incipit}"
        if preserve_re is not None:
          extra = " ".join(preserve_re.findall(stripped_title))
          if extra:
            suffix = f"{suffix} {extra}"
        new_summary = f"{base_title} - {suffix}"
        sum_hdr = content[blk.open_end:blk.body_start]
        gt = sum_hdr.find(">")
        lt = sum_hdr.rfind("</")
        new_hdr = (
          f"{sum_hdr[:gt + 1]}{new_summary}{sum_hdr[lt:]}"
          if (gt != -1 and lt != -1)
          else f"<summary>{new_summary}</summary>"
        )
        block = f"{content[blk.start:blk.open_end]}{new_hdr}{blk.body_raw}{content[blk.close_start:blk.end]}"
    parts.append(block)
    pos = end
  parts.append(content[pos:])
  return "".join(parts)


def iter_prastuti_sequence(
  content: str,
  *,
  base_title: str = "विश्वास-प्रस्तुतिः",
  include_url_substrings: tuple[str, ...] = ("vishvAsa-prastutiH/", "sarva-prastutiH/"),
) -> list[PrastutiItem]:
  """Return top-level ``INLINE_VP`` details blocks and ``EXT_VP`` ``js_include`` divs in document order."""
  if not content:
    return []
  escaped_base = regex.escape(base_title)
  vp_title_re = regex.compile(rf"^{escaped_base}(?:\s*-\s*.*|\s+\([^)]*\))?$")
  title_attr_re = regex.compile(r"""\btitle=(["'])(.*?)\1""", flags=regex.IGNORECASE)
  url_attr_re = regex.compile(r"""\burl=(["'])(.*?)\1""", flags=regex.IGNORECASE)

  det_spans = parse_top_level_details(content, skip_js_includes=True)
  raw_inc_spans = get_js_include_spans(content)
  top_inc_spans = [
    (s, e) for s, e in raw_inc_spans
    if not any(ds <= s and e <= de for ds, de, _, _ in det_spans)
  ]

  raw_items: list[tuple[int, int, str, str, str, str]] = []
  for s, e, title, body in det_spans:
    st = title.strip()
    if vp_title_re.fullmatch(st):
      raw_items.append((s, e, "INLINE_VP", st, "", body))

  for s, e in top_inc_spans:
    gt = content.find(">", s, e)
    open_tag = content[s : gt + 1] if gt != -1 else content[s:e]
    m_t = title_attr_re.search(open_tag)
    m_u = url_attr_re.search(open_tag)
    t_attr = m_t.group(2).strip() if m_t else ""
    u_attr = m_u.group(2).strip() if m_u else ""
    is_tika_or_av = (
      "सर्वाष् टीकाः" in t_attr
      or "सर्वा अवतारिकाः" in t_attr
      or "/sarvASh_TIkAH/" in u_attr
    )
    if is_tika_or_av:
      continue
    if base_title in t_attr or any(sub in u_attr for sub in include_url_substrings):
      raw_items.append((s, e, "EXT_VP", t_attr or base_title, u_attr, ""))

  raw_items.sort(key=lambda x: x[0])
  items: list[PrastutiItem] = []
  inline_idx = 0
  for top_idx, (s, e, kind, title, url, body) in enumerate(raw_items):
    if kind == "INLINE_VP":
      items.append(
        PrastutiItem(kind=kind, start=s, end=e, title=title, url=url, body=body, inline_idx=inline_idx, top_idx=top_idx)
      )
      inline_idx += 1
    else:
      items.append(
        PrastutiItem(kind=kind, start=s, end=e, title=title, url=url, body=body, inline_idx=None, top_idx=top_idx)
      )
  return items


def find_interleaved_includes_in_vp_span(
  content: str,
  start_inline_idx: int,
  end_inline_idx: int,
  *,
  base_title: str = "विश्वास-प्रस्तुतिः",
  include_url_substrings: tuple[str, ...] = ("vishvAsa-prastutiH/", "sarva-prastutiH/"),
) -> list[PrastutiItem]:
  """Return external ``EXT_VP`` ``js_include`` items interleaved strictly between ``start_inline_idx`` and ``end_inline_idx``."""
  if start_inline_idx > end_inline_idx:
    raise ValueError(f"start_inline_idx ({start_inline_idx}) > end_inline_idx ({end_inline_idx})")
  seq = iter_prastuti_sequence(
    content, base_title=base_title, include_url_substrings=include_url_substrings
  )
  inline_items = [it for it in seq if it.kind == "INLINE_VP"]
  if start_inline_idx < 0 or end_inline_idx >= len(inline_items):
    raise IndexError(f"Inline VP range {start_inline_idx}..{end_inline_idx} out of bounds (count={len(inline_items)})")
  lo = inline_items[start_inline_idx].top_idx
  hi = inline_items[end_inline_idx].top_idx
  return [it for it in seq if it.kind == "EXT_VP" and lo < it.top_idx < hi]


def split_vp_span_by_ext_includes(
  content: str,
  start_inline_idx: int,
  end_inline_idx: int,
  *,
  base_title: str = "विश्वास-प्रस्तुतिः",
  include_url_substrings: tuple[str, ...] = ("vishvAsa-prastutiH/", "sarva-prastutiH/"),
) -> list[tuple[str, tuple[int, int] | PrastutiItem]]:
  """Split inline VP span ``start_inline_idx..end_inline_idx`` around any interleaved ``EXT_VP`` includes.

  Returns a document-ordered list of ``("INLINE_RUN", (s_idx, e_idx))`` and ``("EXT_VP", PrastutiItem)`` entries
  so callers emit interspersed external includes instead of omitting them when computing a ``vp=`` range.
  """
  if start_inline_idx > end_inline_idx:
    raise ValueError(f"start_inline_idx ({start_inline_idx}) > end_inline_idx ({end_inline_idx})")
  seq = iter_prastuti_sequence(
    content, base_title=base_title, include_url_substrings=include_url_substrings
  )
  inline_items = [it for it in seq if it.kind == "INLINE_VP"]
  if start_inline_idx < 0 or end_inline_idx >= len(inline_items):
    raise IndexError(f"Inline VP range {start_inline_idx}..{end_inline_idx} out of bounds (count={len(inline_items)})")
  lo = inline_items[start_inline_idx].top_idx
  hi = inline_items[end_inline_idx].top_idx

  segments: list[tuple[str, tuple[int, int] | PrastutiItem]] = []
  run_start: int | None = None
  run_end: int | None = None
  for it in seq[lo : hi + 1]:
    if it.kind == "INLINE_VP":
      assert it.inline_idx is not None
      if run_start is None:
        run_start = it.inline_idx
      run_end = it.inline_idx
    else:
      if run_start is not None and run_end is not None:
        segments.append(("INLINE_RUN", (run_start, run_end)))
        run_start = None
        run_end = None
      segments.append(("EXT_VP", it))
  if run_start is not None and run_end is not None:
    segments.append(("INLINE_RUN", (run_start, run_end)))
  return segments


def move_detail_to_matching_file(dest_dir, source_file, dest_id_maker=None, dest_pattern=None, dest_title_pattern="मूलम्", source_pattern=r"(?<=\n|^)([\d०-९೦-೯]+).+\n", overwrite_pattern=None, overwrite_mode=None, dry_run=False, source_title_id_pattern=None, dest_body_pattern=r"॥ *[०-९]+ *॥"):
  source_md = MdFile(file_path=source_file)
  (_, source_content) = source_md.read()
  if source_title_id_pattern is not None:
    source_match_map = get_detail_int_map(source_content, source_title_id_pattern)
  else:
    source_match_map = content_processor.get_quasi_section_int_map(source_content, source_pattern)

  dest_md_files = doc_curation.md.library.get_md_files_from_path(dir_path=dest_dir)  
  if dest_id_maker is None:
    def dest_id_maker(x): 
      return arrangement.get_sub_path_id(x.file_path.replace(dest_dir, ""))
  for md_file in dest_md_files:
    index_str = dest_id_maker(md_file)
    if not index_str.isnumeric():
      logging.warning(f"Could not get index for: {index_str} in file {md_file.file_path}")
      continue
    index = int(index_str)
    if index not in source_match_map:
      logging.warning(f"Could not get commentary for: {index} in file {md_file.file_path}")
      continue
    inserted_html = source_match_map[index].group()
    (dest_metadata, dest_content) = md_file.read()
    if overwrite_pattern is not None:
      overwrite_matches = list(regex.finditer(overwrite_pattern, dest_content))
      if len(overwrite_matches) > 0:
        logging.warning(f"detail already exists: {index} in file {md_file.file_path}")
        overwrite_match = overwrite_matches[0]
        if overwrite_mode is None:
          continue
        elif overwrite_mode == "overwrite":
          dest_content = dest_content.replace(overwrite_match.group(), inserted_html)
        elif overwrite_mode == "append":
          dest_content = dest_content.replace(overwrite_match.group(), "%s\n\n%s" % (overwrite_match.group(), inserted_html))
    elif dest_pattern is None:
      anchor_blocks = [
        b for b in parse_details(dest_content, title_pattern=dest_title_pattern, leaves_only=True)
        if dest_body_pattern is None or regex.search(dest_body_pattern, b.body)
      ]
      if not anchor_blocks:
        logging.warning(f"Could not get insertion point for: {index} in file {md_file.file_path}")
        continue
      anchor = anchor_blocks[-1]
      dest_content = f"{dest_content[:anchor.end]}\n\n{inserted_html}{dest_content[anchor.end:]}"
    else:
      dest_matches = list(regex.finditer(dest_pattern, dest_content))
      if len(dest_matches) == 0:
        logging.warning(f"Could not get insertion point for: {index} in file {md_file.file_path}")
        continue
      dest_match = dest_matches[-1]
      dest_content = dest_content.replace(dest_match.group(), "%s\n\n%s" % (dest_match.group(), inserted_html))
    md_file.replace_content_metadata(new_content=dest_content, dry_run=dry_run)
    source_content = source_content.replace(source_match_map[index].group(), "")
  source_md.replace_content_metadata(new_content=source_content, dry_run=dry_run)

  pass


def upsert_detail_before_anchor(
  md_text: str,
  summary_title: str,
  body_text: str,
  *,
  anchor_title: str = "मूलम्",
  fallback_position: str = "start",
) -> str:
  """Insert, replace, or remove a top-level ``<details><summary>{summary_title}</summary>`` block.

  Preserves leading YAML/TOML frontmatter and preserves all unrelated top-level blocks
  (including attributes such as ``<details open>``) verbatim. When ``body_text`` has non-whitespace
  content, places the block immediately before the first block matching ``anchor_title``
  (or at ``fallback_position`` in ``("start", "end")`` if no anchor block exists); when
  ``body_text`` is empty, strips any existing block matching ``summary_title``.
  """
  if fallback_position not in ("start", "end"):
    raise ValueError(f"Unsupported fallback_position: {fallback_position!r}")

  fm_match = _FRONTMATTER_RE.match(md_text or "")
  fm = md_text[: fm_match.end()] if fm_match else ""
  body = md_text[fm_match.end() :] if fm_match else (md_text or "")

  # Strip any pre-existing block with the same summary title for idempotence.
  kept_parts: list[str] = []
  pos = 0
  for b_start, b_end, b_title, _ in parse_top_level_details(body):
    kept_parts.append(body[pos:b_start])
    if b_title.strip() == summary_title:
      trail = b_end
      while trail < len(body) and body[trail] in (" ", "\t", "\n", "\r"):
        trail += 1
      pos = trail
    else:
      kept_parts.append(body[b_start:b_end])
      pos = b_end
  kept_parts.append(body[pos:])
  cleaned_body = "".join(kept_parts).strip("\n")

  body_s = (body_text or "").strip()
  if not body_s:
    new_body = cleaned_body
  else:
    new_blk = f"<details><summary>{summary_title}</summary>\n\n{body_s}\n</details>"
    blocks_after = parse_top_level_details(cleaned_body)
    anchor_pos = next((s for s, _, t, _ in blocks_after if t.strip() == anchor_title), None)
    if anchor_pos is not None:
      prefix = cleaned_body[:anchor_pos]
      suffix = cleaned_body[anchor_pos:]
      new_body = (prefix.rstrip("\n") + "\n\n" if prefix.strip() else "") + new_blk + "\n\n" + suffix.lstrip("\n")
    elif fallback_position == "start":
      if blocks_after:
        first_s = blocks_after[0][0]
        prefix = cleaned_body[:first_s]
        suffix = cleaned_body[first_s:]
        new_body = (prefix.rstrip("\n") + "\n\n" if prefix.strip() else "") + new_blk + "\n\n" + suffix.lstrip("\n")
      elif cleaned_body.strip():
        new_body = new_blk + "\n\n" + cleaned_body.lstrip("\n")
      else:
        new_body = new_blk
    else:
      new_body = (cleaned_body.rstrip("\n") + "\n\n" + new_blk) if cleaned_body.strip() else new_blk

  if fm:
    if new_body.strip():
      return fm.rstrip() + "\n\n" + new_body.strip() + "\n"
    return fm.rstrip() + "\n"
  if not new_body.strip():
    return ""
  return new_body.strip() + ("\n" if (md_text or "").endswith("\n") else "")


def reorder_cluster_details_before_anchor(
  body_text: str,
  *,
  titles_before: tuple[str, ...] = ("English",),
  anchor_title: str = "मूलम्",
  cluster_boundary_prefix: str = "विश्वास-प्रस्तुतिः",
  wrapper_title: str = "सर्वाष् टीकाः",
) -> str:
  """Move matching translation blocks before ``anchor_title`` within each unit cluster.

  Operates purely at the ``<details>`` string-offset level (without BeautifulSoup
  rewrites, preserving inner Markdown verbatim). Works both on unwrapped runs
  delimited by ``cluster_boundary_prefix`` / non-whitespace gaps AND on already
  wrapped ``wrapper_title`` blocks. Idempotent.
  """
  move_set = set(titles_before)

  def _reorder_sequence(seq_items: list[tuple[str, str]]) -> str:
    anchor_idx = next((idx for idx, (t, _) in enumerate(seq_items) if t == anchor_title), None)
    if anchor_idx is None:
      return "\n\n".join(raw for _, raw in seq_items)
    moved = [raw for idx, (t, raw) in enumerate(seq_items) if t in move_set and idx > anchor_idx]
    if not moved:
      return "\n\n".join(raw for _, raw in seq_items)
    rebuilt: list[str] = []
    for idx, (t, raw) in enumerate(seq_items):
      if t in move_set and idx > anchor_idx:
        continue
      if idx == anchor_idx:
        rebuilt.extend(moved)
      rebuilt.append(raw)
    return "\n\n".join(rebuilt)

  def _reorder_wrapped(blk) -> str:
    inner_items = split_details_and_gaps(blk.body, skip_js_includes=False)
    if any(b is None and seg.strip() for b, seg in inner_items):
      return blk.raw.strip()
    child_seq = [(b.title, b.raw.strip()) for b, _ in inner_items if b is not None]
    rebuilt_body = _reorder_sequence(child_seq)
    if rebuilt_body == blk.body.strip():
      return blk.raw.strip()
    header = blk.raw[: blk.body_start - blk.start]
    return f"{header}\n\n{rebuilt_body}\n</details>"

  items = split_details_and_gaps(body_text, skip_js_includes=False)
  out: list[str] = []
  cluster: list[tuple[str, str]] = []

  def _flush_cluster():
    if not cluster:
      return
    out.append(_reorder_sequence(cluster))
    cluster.clear()

  for blk, seg in items:
    if blk is None:
      if seg.strip():
        _flush_cluster()
        out.append(seg.strip())
      continue
    if blk.title.startswith(cluster_boundary_prefix):
      _flush_cluster()
      out.append(blk.raw.strip())
    elif blk.title == wrapper_title:
      _flush_cluster()
      out.append(_reorder_wrapped(blk))
    else:
      cluster.append((blk.title, blk.raw.strip()))
  _flush_cluster()
  return "\n\n".join(x for x in out if x.strip())


