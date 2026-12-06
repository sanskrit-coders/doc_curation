"""Multi-source commentary parser, Viterbi DP aligner, reconciler, and merger.

Consolidates multiple commentary / translation editions (hyphenated multi-author
editions, unlabelled interleaved mūla+ṭīkā sources, and English/vernacular
lecture transcripts with class recaps) into a ``विश्वास-प्रस्तुतिः`` host
Markdown tree wrapped in ``सर्वाष् टीकाः`` / ``सर्वा अवतारिकाः``.

Reuses :mod:`doc_curation.md.content_processor.details.common`,
:mod:`doc_curation.md.content_processor.commentary.helper`, and
:mod:`doc_curation.md.content_processor.commentary.lemma_aligner` — no ad-hoc
``<details>`` regexes.
"""

from __future__ import annotations

from collections import Counter, defaultdict
from dataclasses import dataclass, field
import html
import re
from typing import Callable, Dict, Iterable, List, Optional, Sequence, Tuple

import regex
from indic_transliteration import sanscript

from doc_curation.md.content_processor.commentary.helper import (
  DEFAULT_AVATARIKA_PATTERNS,
  wrap_commentaries_in_details,
)
from doc_curation.md.content_processor.commentary.lemma_aligner import (
  _FOOTNOTE_DEF_RE,
  inline_footnotes_for_block,
  parse_footnotes_markdown,
  strip_frontmatter,
)
from doc_curation.md.content_processor.details.common import (
  DetailBlock,
  count_details_tags,
  has_balanced_details,
  parse_details,
  split_details_and_gaps,
)

DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

DEFAULT_CORRUPTION_RE = re.compile(r"\\#|##|अस्पष्टम्")

_DEFAULT_COLOPHON_RE = re.compile(
  r"^[\*\s॥]*(?:इति\s*(?:श्री|श्रि|श्रीमद्|भगवद्|श्री-)|समाप्तं\s+च|समाप्तश्\s*चायं)"
)

_DEFAULT_COMM_CUE_RE = re.compile(
  r"(?:इति|ेति|तीति|वेति|चीति|मीति)\s*[॥।–—-]|"
  r"इत्य्\s*अर्थः|इत्यर्थः|इति\s+शेषः|अथ\s+भगवान्|प्रस्तौति|दर्शयति|आह\s*[-—–]|व्याख्या"
)

_DEFAULT_SPEAKER_TAIL_RE = re.compile(
  r"(?:उवाच|ुवाच|ऊचुः|आह|प्रोवाच|अुवाच)\s*[।\.:\-—–]*\*?$"
)


def dev_int(s: str) -> int:
  """Parse an ASCII or Devanagari integer string."""
  return int(s.translate(DEV_TO_ASCII))


# ---------------------------------------------------------------------------
# Normalization, 4-grams & verse-number / pratīka extractors
# ---------------------------------------------------------------------------


def norm_dev_to_slp1(text: str) -> str:
  """Normalize Devanagari text to a loose SLP1 stream for alignment scoring only."""
  t = re.sub(r"\+\+\+\([^)]*\)\+\+\+", "", text or "")
  t = re.sub(r"[*_`>\[\]()\"'“”‘’.,;:!?।॥0-9०-९\-–—/\\]+", " ", t)
  slp = sanscript.transliterate(t, sanscript.DEVANAGARI, sanscript.SLP1)
  slp = re.sub(r"[^a-zA-Z]", "", slp)
  slp = slp.replace("'", "")
  slp = re.sub(r"[NYRnmM]", "M", slp)
  slp = slp.replace("b", "v")
  slp = slp.replace("S", "s").replace("z", "s")
  slp = slp.replace("H", "")
  slp = re.sub(r"(.)\1+", r"\1", slp)
  return slp.lower()


def norm_roman_to_loose(text: str) -> str:
  """Normalize informal/ITX/HK romanized Sanskrit to a loose comparable string."""
  t = (text or "").lower()
  reps = (
    ("shh", "s"), ("sh", "s"), ("chh", "c"), ("ch", "c"),
    ("th", "t"), ("dh", "d"), ("bh", "v"), ("ph", "p"),
    ("kh", "k"), ("gh", "g"), ("jh", "j"),
    ("aa", "a"), ("ee", "i"), ("ii", "i"), ("oo", "u"), ("uu", "u"),
    ("ou", "o"), ("au", "o"), ("ai", "e"),
    ("jny", "j"), ("jn", "j"), ("gn", "j"), ("ny", "m"),
  )
  for a, b in reps:
    t = t.replace(a, b)
  t = re.sub(r"[^a-z]", "", t)
  t = re.sub(r"[nm]", "m", t)
  t = t.replace("b", "v").replace("w", "v").replace("h", "")
  t = re.sub(r"(.)\1+", r"\1", t)
  return t


def norm_dev_to_loose_roman(text: str) -> str:
  """Map Devanagari to the same loose alphabet as :func:`norm_roman_to_loose`."""
  t = re.sub(r"\+\+\+\([^)]*\)\+\+\+", "", text or "")
  t = re.sub(r"[*_`>\[\]()\"'“”‘’.,;:!?।॥0-9०-९\-–—/\\]+", " ", t)
  slp = sanscript.transliterate(t, sanscript.DEVANAGARI, sanscript.SLP1)
  out: List[str] = []
  for ch in slp:
    if ch in "aA":
      out.append("a")
    elif ch in "iI":
      out.append("i")
    elif ch in "uU":
      out.append("u")
    elif ch in "fFxX":
      out.append("ru")
    elif ch in "eE":
      out.append("e")
    elif ch in "oO":
      out.append("o")
    elif ch in "kK":
      out.append("k")
    elif ch in "gG":
      out.append("g")
    elif ch in "cC":
      out.append("c")
    elif ch in "jJ":
      out.append("j")
    elif ch in "wWtT":
      out.append("t")
    elif ch in "qQdD":
      out.append("d")
    elif ch in "pP":
      out.append("p")
    elif ch in "bBv":
      out.append("v")
    elif ch in "NYRnmM":
      out.append("m")
    elif ch in "Ssz":
      out.append("s")
    elif ch in "yr":
      out.append(ch)
    elif ch in "lL":
      out.append("l")
  s = "".join(out)
  return re.sub(r"(.)\1+", r"\1", s)


def make_4grams(s: str) -> frozenset[str]:
  """Build a frozenset of character 4-grams (or ``{s}`` when shorter than 4)."""
  if len(s) < 4:
    return frozenset({s}) if s else frozenset()
  return frozenset(s[i : i + 4] for i in range(len(s) - 3))


def set_containment(needle: frozenset[str] | set[str], haystack: frozenset[str] | set[str]) -> float:
  """Return fraction of ``needle`` elements present in ``haystack``."""
  if not needle or not haystack:
    return 0.0
  return len(needle & haystack) / len(needle)


def set_dice(a: frozenset[str] | set[str], b: frozenset[str] | set[str]) -> float:
  """Return Dice coefficient between two n-gram sets."""
  if not a or not b:
    return 0.0
  inter = len(a & b)
  return (2.0 * inter) / (len(a) + len(b))


def extract_verse_nums_from_dev(text: str, *, max_range: int = 30) -> List[int]:
  """Extract verse numbers from ``॥ N ॥``, ``॥ a,b.N ॥``, ``॥ N-M ॥``, ``॥** N ॥``."""
  nums: List[int] = []
  for m in re.finditer(r"॥\*?\*?\s*([०-९0-9]+(?:[,.\-–—\s]+[०-९0-9]+)*)\s*॥", text or ""):
    raw = m.group(1).strip()
    m_dot = re.match(r"^[०-९0-9]+,[०-९0-9]+\.([०-९0-9]+)$", raw)
    if m_dot:
      nums.append(dev_int(m_dot.group(1)))
      continue
    m_rng = re.match(r"^([०-९0-9]+)\s*[-–—]\s*([०-९0-9]+)$", raw)
    if m_rng:
      a, b = dev_int(m_rng.group(1)), dev_int(m_rng.group(2))
      if b >= a and b - a <= max_range:
        nums.extend(range(a, b + 1))
      else:
        nums.extend([a, b])
      continue
    parts = [p.strip() for p in re.split(r"[,.\s]+", raw) if p.strip()]
    for p in parts:
      if re.fullmatch(r"[०-९0-9]+", p):
        nums.append(dev_int(p))
  return nums


def extract_trailing_nums(text: str) -> List[int]:
  """Extract verse number(s) from the closing ``॥ N ॥`` of a commentary block."""
  tail = (text or "").strip()[-50:]
  tail = re.sub(r"\+\+\+\([^)]*\)\+\+\+\s*$", "", tail).strip()
  matches = list(re.finditer(r"॥\s*([०-९0-9]+(?:\s*[-–—,]\s*[०-९0-9]+)*)\s*॥", tail))
  if not matches:
    m2 = re.search(r"॥\s*([०-९0-9]+(?:\s*[-–—,]\s*[०-९0-9]+)*)\s*$", tail)
    if m2:
      return extract_verse_nums_from_dev(f"॥{m2.group(1)}॥")
    return []
  return extract_verse_nums_from_dev(matches[-1].group(0))


def extract_pratika_slp1(text: str) -> str:
  """Extract opening pratīka (normalized to loose SLP1) before ``इति``/``इत्य्`` (including sandhi ``ीति``/``ेति``)."""
  head = (text or "").strip()[:160]
  head = re.sub(
    r"^(?:श्रीमते\s+रामानुजाय\s+नमः\s*[।॥\.]?\s*)?(?:अथ\s+[^\n।॥]{0,40}[।॥]\s*)?",
    "",
    head,
  )
  m = re.match(r"^([^।॥\n]{2,70}?)\s*(?:इति|इत्य्|इत्यादि|इत्य्-आदि)", head)
  if not m:
    # Handle savarṇa-dīrgha / guṇa sandhi with इति (e.g. त्वत्तो हीति, यत्प्रमाणानीति, पुलस्त्येति)
    m = re.match(r"^([^।॥\n]{2,70}?)[ीे](?:ति|त्य्|त्यादि|त्य्-आदि)(?:\s|[।॥]|$)", head)
  if m:
    p = m.group(1)
    if any(d in p for d in ("—", "–", " - ")):
      seg = re.split(r"[—–]| - ", p)[-1].strip()
      if len(norm_dev_to_slp1(seg)) >= 4:
        p = seg
    return norm_dev_to_slp1(p)
  mb = re.match(r"^\*\*([^*\n]{3,40})\*\*", head)
  if mb:
    return norm_dev_to_slp1(mb.group(1))
  return ""


def is_full_bold_line(line: str) -> bool:
  """Return True if ``line`` is a full-line bold mūla/speaker line (``**...**``)."""
  s = line.strip()
  if not s.startswith("**") or not s.endswith("**"):
    return False
  s_nofn = re.sub(r"\*\*\s*\[\^[^\]]+\]\s*\*\*", "", s)
  s_nofn = re.sub(r"\[\^[^\]]+\]", "", s_nofn)
  inner = s_nofn[2:-2]
  if "**" in inner:
    parts = re.split(r"\*\*", s_nofn)
    outside = [parts[i].strip() for i in range(2, len(parts) - 1, 2)]
    outside = [o for o in outside if o and not re.fullmatch(r"[०-९0-9]+", o)]
    if outside:
      return False
  return True


# ---------------------------------------------------------------------------
# Core Data Models
# ---------------------------------------------------------------------------


@dataclass
class HostCluster:
  """One ``विश्वास-प्रस्तुतिः`` unit parsed from a host Markdown chapter."""

  idx: int
  vp_raw: str
  vp_body: str
  mula_body: str = ""
  translations: List[Tuple[str, str]] = field(default_factory=list)  # (summary, body)
  footnotes: List[Tuple[str, str]] = field(default_factory=list)  # (summary, body)
  existing_commentaries: Dict[str, List[str]] = field(default_factory=lambda: defaultdict(list))
  existing_tippani: List[Tuple[str, bool]] = field(default_factory=list)  # (body, is_open)
  verse_nums: List[int] = field(default_factory=list)
  mula_slp1: str = ""
  mula_4g: frozenset[str] = field(default_factory=frozenset)
  mula_loose: str = ""
  mula_loose_4g: frozenset[str] = field(default_factory=frozenset)
  line_starts_slp1: List[str] = field(default_factory=list)

  def compute_index(self) -> None:
    """Precompute verse numbers, normalized SLP1/loose strings, and 4-gram sets."""
    src_text = self.mula_body.strip() or self.vp_body.strip()
    # Guard against bloated secondary multi-verse dumps appended after `_____` inside मूलम्
    if "_____" in src_text:
      before_rule, after_rule = src_text.split("_____", 1)
      if (
        before_rule.strip()
        and (
          re.search(r"\(\s*श्लोक\s*[-–—]?\s*[०-९0-9]+\s*\)", after_rule)
          or after_rule.count("॥") >= 2
        )
      ):
        src_text = before_rule.strip()
    self.verse_nums = (
      extract_verse_nums_from_dev(self.vp_body)
      or extract_verse_nums_from_dev(src_text)
    )
    self.mula_slp1 = norm_dev_to_slp1(src_text)
    self.mula_4g = make_4grams(self.mula_slp1)
    self.mula_loose = norm_dev_to_loose_roman(src_text)
    self.mula_loose_4g = make_4grams(self.mula_loose)
    self.line_starts_slp1 = []
    for line in src_text.splitlines():
      ls = norm_dev_to_slp1(line)
      if len(ls) >= 5:
        self.line_starts_slp1.append(ls[:40])


@dataclass
class CommentaryItem:
  """One normalized commentary unit ready for DP alignment & merging."""

  author: str
  text: str
  source: str = ""
  preceding_mula_raw: str = ""
  preceding_mula_slp1: str = ""
  preceding_mula_4g: frozenset[str] = field(default_factory=frozenset)
  preceding_mula_nums: List[int] = field(default_factory=list)
  trailing_nums: List[int] = field(default_factory=list)
  pratika_slp1: str = ""
  roman_mula_loose: str = ""
  roman_mula_4g: frozenset[str] = field(default_factory=frozenset)
  dev_mula_slp1: str = ""
  dev_mula_4g: frozenset[str] = field(default_factory=frozenset)
  extra_blocks: List[Tuple[str, str]] = field(default_factory=list)
  fn_defs: Dict[str, str] = field(default_factory=dict)
  is_roman_lecture: bool = False


@dataclass
class MultiCommentatorParseResult:
  """Output of :func:`parse_bold_mula_multi_commentator`."""

  items_by_author: Dict[str, List[CommentaryItem]]
  colophons: List[Tuple[str, str]]
  unhandled_lines: List[str]
  dedup_counts: Dict[str, int]
  mula_slp1_lines: List[str]


@dataclass
class ReconciliationReport:
  """Diagnostics returned by :func:`reconcile_commentary_sources`."""

  repairs: List[Tuple[int, str, str]] = field(default_factory=list)
  gap_fills: List[Tuple[int, float, str]] = field(default_factory=list)
  low_score_primary: List[Tuple[int, float, str]] = field(default_factory=list)
  low_score_fallback: List[Tuple[int, float, str]] = field(default_factory=list)


@dataclass
class VerificationReport:
  """Structural & coverage audit produced by :func:`verify_merged_markdown`."""

  balanced: bool
  bare_mulam_count: int
  empty_details: List[str]
  non_open_vp_count: int
  stray_html: bool
  vp_stream_ok: bool
  mula_stream_ok: bool
  translation_stream_ok: bool
  missing_commentaries: List[Tuple[str, str]]
  top_level_census: Counter
  all_level_census: Counter

  @property
  def ok(self) -> bool:
    return (
      self.balanced
      and self.bare_mulam_count == 0
      and not self.empty_details
      and self.non_open_vp_count == 0
      and not self.stray_html
      and self.vp_stream_ok
      and self.mula_stream_ok
      and self.translation_stream_ok
      and not self.missing_commentaries
    )


# ---------------------------------------------------------------------------
# 1. Host Chapter Parser
# ---------------------------------------------------------------------------


def parse_host_clusters(
  raw_markdown: str,
  *,
  vp_title: str = "विश्वास-प्रस्तुतिः",
  mula_titles: Sequence[str] = ("मूलम्",),
  translation_titles: Sequence[str] = ("अनुवाद (हिन्दी)",),
  footnote_titles: Sequence[str] = ("पादटिप्पनी",),
  existing_commentary_map: Optional[Dict[str, str]] = None,
  tippani_titles: Sequence[str] = ("विश्वास-टिप्पनी",),
  drop_empty_triplets: bool = True,
) -> Tuple[str, List[Tuple[str, object]], List[HostCluster]]:
  """Parse a host Markdown file into ``(frontmatter, tokens, clusters)``.

  ``tokens`` preserves every gap and non-cluster ``<details>`` block verbatim as
  ``("GAP", str) | ("OTHER_DETAIL", DetailBlock) | ("CLUSTER", HostCluster)``.
  """
  fm, body = strip_frontmatter(raw_markdown)
  pieces = split_details_and_gaps(body, skip_js_includes=False)

  mula_set = set(mula_titles)
  trans_set = set(translation_titles)
  fn_set = set(footnote_titles)
  tip_set = set(tippani_titles)
  existing_map = existing_commentary_map or {}

  tokens: List[Tuple[str, object]] = []
  clusters: List[HostCluster] = []
  cur: Optional[HostCluster] = None

  def _flush() -> None:
    nonlocal cur
    if cur is None:
      return
    has_content = bool(
      cur.vp_body.strip()
      or cur.mula_body.strip()
      or any(b.strip() for _, b in cur.translations)
      or any(cur.existing_commentaries.values())
    )
    if has_content or not drop_empty_triplets:
      cur.idx = len(clusters)
      cur.compute_index()
      clusters.append(cur)
      tokens.append(("CLUSTER", cur))
    cur = None

  for block, seg_text in pieces:
    if block is None:
      if cur is not None:
        if seg_text.strip():
          _flush()
          tokens.append(("GAP", seg_text))
      else:
        tokens.append(("GAP", seg_text))
      continue

    title = block.title.strip()
    is_open = "open" in block.attrs.lower().split()
    if title == vp_title:
      _flush()
      cur = HostCluster(idx=-1, vp_raw=block.raw, vp_body=block.body_raw.strip())
    elif cur is not None and title in mula_set:
      b = block.body_raw.strip()
      if b:
        cur.mula_body = f"{cur.mula_body}\n\n{b}".strip() if cur.mula_body else b
    elif cur is not None and title in trans_set:
      b = block.body_raw.strip()
      if b:
        cur.translations.append((title, b))
    elif cur is not None and title in fn_set:
      b = block.body_raw.strip()
      if b:
        cur.footnotes.append((title, b))
    elif cur is not None and title in existing_map:
      b = block.body_raw.strip()
      if b:
        cur.existing_commentaries[existing_map[title]].append(b)
    elif cur is not None and title in tip_set:
      b = block.body_raw.strip()
      if b:
        cur.existing_tippani.append((b, is_open))
    else:
      _flush()
      tokens.append(("OTHER_DETAIL", block))

  _flush()
  return fm, tokens, clusters


# ---------------------------------------------------------------------------
# 2. General Commentary Source Parsers
# ---------------------------------------------------------------------------


def dedupe_consecutive_items(
  items: Sequence[CommentaryItem],
  *,
  min_norm_len: int = 20,
) -> Tuple[List[CommentaryItem], int]:
  """Drop consecutive copy-paste duplicate commentary items (ignoring trailing ``॥N॥``)."""
  out: List[CommentaryItem] = []
  dups = 0
  for it in items:
    body_no_num = re.sub(r"॥\s*[०-९0-9\-–—,\s]+\s*॥\s*$", "", it.text).strip()
    cur_sig = norm_dev_to_slp1(body_no_num)
    if out and len(cur_sig) >= min_norm_len:
      prev_no_num = re.sub(r"॥\s*[०-९0-9\-–—,\s]+\s*॥\s*$", "", out[-1].text).strip()
      if cur_sig == norm_dev_to_slp1(prev_no_num):
        dups += 1
        continue
    out.append(it)
  return out, dups


def _narrow_preceding_mula_lines(
  mula_lines: List[str],
  trailing_nums: List[int],
  *,
  max_lines: int = 4,
) -> List[str]:
  """Narrow accumulated bold mūla lines so skipped verses don't dilute alignment."""
  if len(mula_lines) <= max_lines:
    return list(mula_lines)
  chunks: List[List[str]] = []
  buf: List[str] = []
  for ml in mula_lines:
    buf.append(ml)
    if extract_verse_nums_from_dev(ml):
      chunks.append(buf)
      buf = []
  if buf:
    chunks.append(buf)
  if trailing_nums:
    t_set = set(trailing_nums)
    matched = [
      ml
      for ch in chunks
      if (set(extract_verse_nums_from_dev(" ".join(ch))) & t_set)
      for ml in ch
    ]
    if matched:
      return matched
    return mula_lines[-max_lines:]
  return [ml for ch in chunks[-2:] for ml in ch]


def parse_bold_mula_multi_commentator(
  raw_markdown: str,
  header_handlers: Sequence[Tuple[re.Pattern, Callable[[re.Match], Tuple[Sequence[str], str]]]],
  *,
  source_label: str = "MULTI",
  colophon_classifier: Optional[Callable[[str], Optional[str]]] = None,
  skip_line_re: Optional[re.Pattern] = None,
  unlabeled_line_hook: Optional[Callable[[str], Optional[Tuple[Sequence[str], str]]]] = None,
  dedupe: bool = True,
) -> MultiCommentatorParseResult:
  """Parse a bold-mūla multi-commentator Markdown chapter with full line accounting.

  ``header_handlers`` is a sequence of ``(compiled_regex, handler)`` pairs where
  ``handler(match)`` returns ``(author_keys, opening_body_text)`` — returning
  multiple author keys handles joint glosses (e.g. ``**A, B :**``).

  Any embedded ``<details>`` blocks (such as editorial ``प्रक्षेपः`` notes) are
  attached to the immediately active or most recent commentary item.
  """
  _, body = strip_frontmatter(raw_markdown)

  # Preserve embedded <details> blocks via placeholders
  det_blocks = parse_details(body, skip_js_includes=False, recursive=False)
  det_map: Dict[str, DetailBlock] = {}
  if det_blocks:
    pieces: List[str] = []
    pos = 0
    for idx, blk in enumerate(det_blocks):
      key = f"__SARVA_MERGER_DETAIL_{idx}__"
      det_map[key] = blk
      pieces.append(body[pos : blk.start])
      pieces.append(f"\n\n{key}\n\n")
      pos = blk.end
    pieces.append(body[pos:])
    body = "".join(pieces)

  local_fns = parse_footnotes_markdown(body)
  # Strip footnote definition lines from body stream
  body_lines: List[str] = []
  for ln in body.splitlines():
    if re.match(r"^\[\^[^\]]+\]:\s*", ln.strip()):
      continue
    body_lines.append(ln)

  items_by_author: Dict[str, List[CommentaryItem]] = defaultdict(list)
  colophons: List[Tuple[str, str]] = []
  unhandled: List[str] = []
  all_mula_slp1: List[str] = []

  cur_mula_lines: List[str] = []
  cur_mula_snap_lines: List[str] = []
  cur_authors: Optional[List[str]] = None
  cur_lines: List[str] = []
  cur_extras: List[Tuple[str, str]] = []
  last_item: Optional[CommentaryItem] = None
  in_unclosed_bold = False

  def _flush() -> None:
    nonlocal cur_authors, cur_lines, cur_extras, last_item
    if not cur_authors:
      return
    text = re.sub(r"\n{3,}", "\n\n", "\n".join(cur_lines).strip())
    if text and re.fullmatch(r"\*?\s*न\s+व्याख्यातम्\s*\*?", text):
      cur_authors = None
      cur_lines = []
      cur_extras = []
      return
    if text or cur_extras:
      used_fns: Dict[str, str] = {}
      for ref in re.findall(r"\[\^([^\]]+)\](?!:)", text):
        if ref in local_fns:
          used_fns[ref] = local_fns[ref]
      t_nums = extract_trailing_nums(text)
      eff_lines = _narrow_preceding_mula_lines(cur_mula_snap_lines, t_nums)
      eff_raw = "  \n".join(eff_lines)
      eff_slp = norm_dev_to_slp1(eff_raw)
      eff_nums = extract_verse_nums_from_dev(eff_raw)
      for idx_a, auth in enumerate(cur_authors):
        item = CommentaryItem(
          author=auth,
          text=text,
          source=source_label,
          preceding_mula_raw=eff_raw,
          preceding_mula_slp1=eff_slp,
          preceding_mula_4g=make_4grams(eff_slp),
          preceding_mula_nums=eff_nums,
          trailing_nums=t_nums,
          pratika_slp1=extract_pratika_slp1(text),
          extra_blocks=list(cur_extras) if idx_a == 0 else [],
          fn_defs=dict(used_fns),
        )
        items_by_author[auth].append(item)
        last_item = item
    cur_authors = None
    cur_lines = []
    cur_extras = []

  def _snapshot_mula() -> None:
    nonlocal cur_mula_snap_lines
    if cur_mula_lines:
      cur_mula_snap_lines = list(cur_mula_lines)

  for raw_line in body_lines:
    s = raw_line.strip()
    if not s:
      if cur_authors is not None and cur_lines and cur_lines[-1] != "":
        cur_lines.append("")
      continue

    if s in det_map:
      blk = det_map[s]
      if cur_authors is not None:
        cur_extras.append((blk.title.strip(), blk.body_raw.strip()))
      elif last_item is not None:
        last_item.extra_blocks.append((blk.title.strip(), blk.body_raw.strip()))
      else:
        unhandled.append(f"ORPHAN_DETAIL:{blk.title}")
      continue

    if in_unclosed_bold:
      cur_mula_lines.append(s)
      slp_m = norm_dev_to_slp1(s)
      if len(slp_m) >= 4:
        all_mula_slp1.append(slp_m)
      if s.endswith("**") or re.search(r"॥[०-९]+॥", s):
        in_unclosed_bold = False
      continue

    if skip_line_re is not None and skip_line_re.match(s):
      _flush()
      continue
    if re.fullmatch(r"[-—–_=*।॥\s०-९0-9]+|—ओ\\?\)०\\?\(ओ—", s):
      continue

    # Match commentator header
    matched = False
    for pat, handler in header_handlers:
      m = pat.match(s)
      if m:
        if cur_authors is None:
          _snapshot_mula()
          cur_mula_lines = []
        else:
          _flush()
        auths, rest = handler(m)
        cur_authors = list(auths)
        cur_lines = [rest] if rest else []
        matched = True
        break
    if matched:
      continue

    if cur_authors is None and unlabeled_line_hook is not None:
      hook_res = unlabeled_line_hook(s)
      if hook_res is not None:
        _snapshot_mula()
        cur_mula_lines = []
        auths, rest = hook_res
        cur_authors = list(auths)
        cur_lines = [rest] if rest else []
        continue

    if _DEFAULT_COLOPHON_RE.match(s) and any(k in s for k in ("ध्याय", "समाप्त", "व्याख्या", "टीका", "विरचित")):
      _flush()
      col_tag = colophon_classifier(s) if colophon_classifier else "mula"
      colophons.append((col_tag or "mula", s))
      continue

    if is_full_bold_line(s):
      if cur_authors is not None:
        _flush()
      cur_mula_lines.append(s)
      slp_m = norm_dev_to_slp1(s)
      if len(slp_m) >= 4:
        all_mula_slp1.append(slp_m)
      continue

    if cur_authors is None and (
      (s.startswith("**") and not s.endswith("**"))
      or (s.endswith("**") and not s.startswith("**"))
      or (len(re.sub(r"[\*।॥\s\-–—:]", "", s)) <= 28 and _DEFAULT_SPEAKER_TAIL_RE.search(s))
    ):
      cur_mula_lines.append(s)
      slp_m = norm_dev_to_slp1(s)
      if len(slp_m) >= 4:
        all_mula_slp1.append(slp_m)
      if s.startswith("**") and not s.endswith("**") and not re.search(r"॥[०-९]+॥", s):
        in_unclosed_bold = True
      continue

    if cur_authors is not None:
      cur_lines.append(raw_line.lstrip("\ufeff"))
    else:
      if colophons and len(s) < 100 and any(k in s for k in ("ध्याय", "टीका", "व्याख्या", "ंशे", "समाप्त", "पुराणे")):
        prev_tag, prev_txt = colophons[-1]
        colophons[-1] = (prev_tag, prev_txt + "  \n" + s)
      else:
        unhandled.append(s[:120])

  _flush()

  dedup_counts: Dict[str, int] = {}
  if dedupe:
    for auth, lst in list(items_by_author.items()):
      deduped, n_dups = dedupe_consecutive_items(lst)
      items_by_author[auth] = deduped
      dedup_counts[auth] = n_dups

  return MultiCommentatorParseResult(
    items_by_author=dict(items_by_author),
    colophons=colophons,
    unhandled_lines=unhandled,
    dedup_counts=dedup_counts,
    mula_slp1_lines=all_mula_slp1,
  )


def clean_scraped_html(raw_markdown: str) -> str:
  """Strip frontmatter, WordPress/SiteOrigin ``<div>`` wrappers, inline HTML tags, and ``****`` bars."""
  _, body = strip_frontmatter(raw_markdown)
  body = re.sub(r"<div\b[^>]*>|</div>", "", body, flags=re.I)
  body = re.sub(r"<p\b[^>]*>|</p>|<br\s*/?>|<span\b[^>]*>|</span>", "", body, flags=re.I)
  body = html.unescape(body)
  body = re.sub(r"(?m)^\*{4,}\s*$", "", body)
  return body


def parse_interleaved_mula_commentary(
  raw_markdown: str,
  host_clusters: Sequence[HostCluster],
  *,
  author: str,
  source_label: str = "INTERLEAVED",
  extra_mula_slp1: Sequence[str] = (),
  header_re: Optional[re.Pattern] = None,
  speaker_re: Optional[re.Pattern] = None,
  comm_cue_re: re.Pattern = _DEFAULT_COMM_CUE_RE,
  drop_predicate: Optional[Callable[[str], bool]] = None,
) -> Tuple[List[CommentaryItem], List[str]]:
  """Parse an unlabelled mūla+commentary Markdown file by classifying paragraphs against host mūlam.

  Passing ``extra_mula_slp1`` (e.g. bold mūla lines from a parallel edition)
  ensures verses omitted by the host edition are still classified as mūla rather
  than leaking into commentary.
  """
  body = clean_scraped_html(raw_markdown)
  gp_slp = [c.mula_slp1 for c in host_clusters]
  gp_4g = [c.mula_4g for c in host_clusters]
  extra_slp = [s for s in extra_mula_slp1 if len(s) >= 4]
  extra_4g = [make_4grams(s) for s in extra_slp]

  # Split blank-line paragraphs; also break mixed bold/non-bold multi-line paragraphs
  paras: List[str] = []
  for rp in re.split(r"\n\s*\n+", body):
    rp = rp.strip()
    if not rp:
      continue
    lines = rp.splitlines()
    if len(lines) > 1 and any(is_full_bold_line(l) for l in lines) and not all(is_full_bold_line(l) for l in lines):
      buf: List[str] = []
      prev_bold: Optional[bool] = None
      for l in lines:
        b = is_full_bold_line(l)
        if prev_bold is not None and b != prev_bold and buf:
          paras.append("\n".join(buf).strip())
          buf = []
        buf.append(l)
        prev_bold = b
      if buf:
        paras.append("\n".join(buf).strip())
    else:
      paras.append(rp)

  items: List[CommentaryItem] = []
  colophons: List[str] = []
  cur_anchor_idx = -1
  cur_mula_slp = ""
  cur_mula_nums: List[int] = []

  def _best_gp_match(para_slp: str, hint_idx: int) -> Tuple[int, float]:
    if len(para_slp) < 4:
      return -1, 0.0
    if len(para_slp) < 16:
      sp = make_4grams(para_slp)
      lo = max(0, hint_idx - 2) if hint_idx >= 0 else 0
      hi = min(len(gp_slp), (hint_idx + 18) if hint_idx >= 0 else len(gp_slp))
      for i in range(lo, hi):
        if para_slp in gp_slp[i] or gp_slp[i] in para_slp or (sp and gp_4g[i] and set_containment(sp, gp_4g[i]) >= 0.70):
          return i, 0.90
      for i, gs in enumerate(gp_slp):
        if para_slp == gs or (sp and gp_4g[i] and set_containment(sp, gp_4g[i]) >= 0.80):
          return i, 0.90
      return -1, 0.0

    sp = make_4grams(para_slp)
    if not sp:
      return -1, 0.0
    best_i, best_s = -1, 0.0
    lo = max(0, hint_idx - 3) if hint_idx >= 0 else 0
    hi = min(len(gp_4g), (hint_idx + 12) if hint_idx >= 0 else len(gp_4g))
    for i in range(lo, hi):
      sg = gp_4g[i]
      if not sg:
        continue
      inter = len(sp & sg)
      if not inter:
        continue
      sc = max(inter / len(sp), inter / len(sg))
      if hint_idx >= 0 and 0 <= i - hint_idx <= 6:
        sc += 0.03
      if sc > best_s:
        best_s, best_i = sc, i
    if best_s >= 0.55:
      return best_i, best_s
    for i, sg in enumerate(gp_4g):
      if lo <= i < hi or not sg:
        continue
      inter = len(sp & sg)
      if not inter:
        continue
      sc = max(inter / len(sp), inter / len(sg))
      if sc > best_s:
        best_s, best_i = sc, i
    return best_i, best_s

  def _matches_extra_mula(para_slp: str) -> bool:
    if not extra_slp or len(para_slp) < 4 or len(para_slp) >= 240:
      return False
    sp = make_4grams(para_slp)
    for sm, sm4 in zip(extra_slp, extra_4g):
      if len(para_slp) < 16 and (para_slp in sm or sm in para_slp):
        return True
      if sp and sm4 and max(set_containment(sp, sm4), set_containment(sm4, sp)) >= 0.65:
        return True
    return False

  for para in paras:
    s = para.strip()
    if not s:
      continue
    if header_re is not None and header_re.match(s):
      continue
    if _DEFAULT_COLOPHON_RE.match(s) and any(k in s for k in ("ध्याय", "समाप्त", "व्याख्या", "टीका", "पुराणे", "ंश")):
      colophons.append(s)
      continue
    if re.fullmatch(r"[\*।॥\s०-९0-9\-–—,]+", s):
      continue
    s_plain = re.sub(r"[\*।॥\s\-–—:]", "", s)
    if len(s_plain) <= 28 and (
      (speaker_re is not None and speaker_re.match(s))
      or _DEFAULT_SPEAKER_TAIL_RE.search(s)
    ):
      continue
    if drop_predicate is not None and drop_predicate(s):
      continue

    pslp = norm_dev_to_slp1(s)
    best_i, best_s = _best_gp_match(pslp, cur_anchor_idx)
    has_comm_cue = bool(comm_cue_re.search(s))
    extra_hit = (not has_comm_cue and best_s < 0.58 and _matches_extra_mula(pslp))

    is_mula = (
      (is_full_bold_line(s) and (best_s >= 0.35 or extra_hit))
      or ((best_s >= 0.58 or extra_hit) and not has_comm_cue)
      or (best_s >= 0.52 and len(pslp) < 220 and not has_comm_cue and bool(re.search(r"॥\s*[०-९0-9]+\s*॥", s)))
    )
    if is_mula:
      if best_i >= 0:
        cur_anchor_idx = best_i
      cur_mula_slp = pslp if not cur_mula_slp else (cur_mula_slp + pslp)[:1200]
      nums = extract_verse_nums_from_dev(s)
      if nums:
        cur_mula_nums = nums
      continue

    # Check if a multi-line paragraph begins with mūla line(s) followed by commentary
    lines = s.splitlines()
    if len(lines) >= 2 and not is_full_bold_line(s):
      mula_prefix_end = 0
      for li, line in enumerate(lines):
        lslp = norm_dev_to_slp1(line)
        if len(lslp) >= 6:
          bi, bs = _best_gp_match(lslp, cur_anchor_idx)
          l_comm = bool(comm_cue_re.search(line))
          if bs >= 0.62 and not l_comm:
            mula_prefix_end = li + 1
            cur_anchor_idx = bi
            cur_mula_slp = lslp
            lnums = extract_verse_nums_from_dev(line)
            if lnums:
              cur_mula_nums = lnums
          else:
            break
      if mula_prefix_end > 0:
        if mula_prefix_end == len(lines):
          continue
        s = "\n".join(lines[mula_prefix_end:]).strip()
        if not s:
          continue

    item = CommentaryItem(
      author=author,
      text=s,
      source=source_label,
      preceding_mula_slp1=cur_mula_slp,
      preceding_mula_4g=make_4grams(cur_mula_slp),
      preceding_mula_nums=list(cur_mula_nums),
      trailing_nums=extract_trailing_nums(s),
      pratika_slp1=extract_pratika_slp1(s),
    )
    if items and cur_mula_slp == "" and not items[-1].trailing_nums and not item.pratika_slp1:
      items[-1].text += "\n\n" + s
      items[-1].trailing_nums = extract_trailing_nums(items[-1].text)
    else:
      items.append(item)
    cur_mula_slp = ""

  return items, colophons


_PDF_COVER_BLOCK_RE = re.compile(
  r"(?:^[ \t]*|[ \t]+)"
  r"(?:[ivx]{1,4}[ \t]+)?"
  r"(?:\*{0,3}www\.sadagopan\.org\*{0,3}[ \t]*)?"
  r"(?:Sri\s+Vishnu\s+Puraana(?:m)?\s*(?:,|–|—|-)\s*Amsha\s+\d+[ \t]*)?"
  r"\*{0,3}Sincere\s+thanks(?:\s|\*)*to:?"
  r".*?"
  r"www\.tirunarayana\.in\*{0,3}"
  r"(?:[ \t]*\*{0,3}Sri\s+Vishnu\s+Purana\s+Class\s+Notes:[^\n]*)?"
  r"(?:\s*(?:\\\*){4,}\*{0,3})?"
  r"(?:\s*\*{0,3}Classes\s+Started\s+on\s*:[^\n]*)?",
  re.I | re.S | re.M,
)

_PDF_ARTIFACT_ATOM_PAT = (
  r"(?:"
  r"(?:(?<![A-Za-z])[ivx]{1,4}[ \t]+)?\*{0,3}www\.sadagopan\.org\*{0,3}"
  r"|www\.[ \t]*(?=\[\[\s*\d+\s*\]\]\s*of\s*\d+)"
  r"|\[\[\s*\d+\s*\]\]\s*of\s*\d+"
  r"|\[\[\s*\d+\s*\]\]"
  r"|Sri\s+Vishnu\s+Puraana(?:m)?\s*(?:,|–|—|-)\s*Amsha\s+\d+(?!\s*[,:\-–—]?\s*(?:Chapter|Shloka))"
  r")"
)

_PDF_ARTIFACT_SPAN_RE = re.compile(
  r"(?P<lstar>\*{2,3})?[ \t]*(?:\*[ \t]+\*[ \t]*)?"
  r"(?P<lsep>(?:[ \t]*\n)*[ \t]*)"
  r"(?P<core>" + _PDF_ARTIFACT_ATOM_PAT + r"(?:(?:[ \t]*\n|[ \t]|\*[ \t]+\*)*" + _PDF_ARTIFACT_ATOM_PAT + r")*)"
  r"(?P<rsep>[ \t]*(?:\n[ \t]*)*)"
  r"(?:[ \t]*\*[ \t]+\*)?[ \t]*(?P<rstar>\*{2,3})?",
  re.I,
)


def _collapse_devanagari_word_per_line_runs(text: str) -> str:
  """Collapse PDF word-per-line Devanagari colophon/verse explosions separated by blank lines."""
  paras = re.split(r"\n[ \t]*\n", text)
  out: List[str] = []
  i = 0
  n = len(paras)
  while i < n:
    j = i
    while j < n:
      p = paras[j].strip()
      if (
        p
        and "\n" not in p
        and len(p.split()) <= 2
        and len(p) <= 30
        and (re.search(r"[\u0900-\u097f।॥]", p) or p in ("**", "*", "||", "|"))
      ):
        j += 1
      else:
        break
    if j - i >= 5:
      joined = " ".join(p.strip() for p in paras[i:j])
      # Clean stray standalone bold/italic splits inside the rejoined Devanagari colophon
      joined = re.sub(r"॥\s*\*\*\s*॥", "॥**\n\n**॥", joined)
      joined = re.sub(r"\s{2,}", " ", joined).strip()
      if joined.startswith("**") and not joined.endswith("**"):
        joined = joined.rstrip("* ").rstrip() + "**"
      out.append(joined)
      i = j
    else:
      out.append(paras[i])
      i += 1
  return "\n\n".join(out)


def clean_lecture_pdf_artifacts(
  text: str,
  *,
  strip_cover_credits: bool = True,
) -> str:
  """Strip PDF page headers, footers, page numbers, repeated cover credits, and layout junk.

  Removes:
  - Bogus ``## N`` auto-split headings and ``_____`` / ``\\_\\_\\_`` / ``\\*\\*\\*`` divider lines.
  - Repeated eBook cover/credit blocks (``Sincere thanks to ... www.tirunarayana.in ...``)
    when ``strip_cover_credits=True`` (set ``False`` on the top-level attribution block).
  - Running PDF headers (``Sri Vishnu Puraana, Amsha N`` / ``Sri Vishnu Puraanam – Amsha N``
    without ``Chapter``/``Shloka``), footers (``www.sadagopan.org``), and page numbers
    (``[[N]] of M``, ``[[N]]``), healing mid-sentence and mid-emphasis breaks cleanly.
  - Detached ``***`` horizontal-rule lines before shloka/commentary headers and word-per-line
    Devanagari/bold PDF explosions.
  """
  t = text or ""
  t = re.sub(r"(?m)^##\s+\d+\s*$", "", t)
  if strip_cover_credits:
    t = _PDF_COVER_BLOCK_RE.sub("\n\n", t)
    t = re.sub(r"(?mi)^[ \t]*\*{0,3}Classes\s+Started\s+on\s*:[^\n]*$", "", t)
    t = re.sub(r"(?m)^[ \t]*\*{0,2}Amsha\s+\d+\*{0,2}[ \t]*$", "", t)
    # Leading Roman numeral page marker before next-Amsha header (e.g. `v ***|| Atha Dviteeya Amshah ||***`)
    t = re.sub(r"(?m)^[ \t]*[ivx]{1,4}[ \t]+(?=\*{2,3}\s*\|\|\s*Atha\b)", "", t)

  # Strip escaped underscore rules (inline or standalone) and escaped-star divider rules (6+ stars)
  t = re.sub(r"[ \t]*\*?[ \t]*(?:\\_){5,}[ \t]*", " ", t)
  t = re.sub(r"\n+_{3,}\n+", "\n", t)
  t = re.sub(r"(?m)^[ \t]*_{3,}[ \t]*$", "", t)
  t = re.sub(r"(?m)^[ \t]*\*{0,3}(?:\\\*){4,}\*{0,3}[ \t]*$", "", t)
  t = re.sub(r"\*{0,3}(?:\\\*){6,}\*{0,3}", "\n\n", t)

  # Strip running headers / footers / page numbers while healing split sentences & split emphasis
  def _replace_artifact_span(m: re.Match) -> str:
    lstar = m.group("lstar") or ""
    rstar = m.group("rstar") or ""
    lsep = m.group("lsep") or ""
    rsep = m.group("rsep") or ""
    before = t[: m.start()]
    after = t[m.end() :]
    before_s = before.rstrip(" \t\r\n")
    after_s = after.lstrip(" \t\r\n")
    prev_ch = before_s[-1] if before_s else ""
    next_ch = after_s[0] if after_s else ""

    # Case 1: Page break split a single bold/italic span (`tu*** [[16]] ***vilomajasya`)
    if lstar and rstar and lstar == rstar:
      return " "

    # Preserve genuine closing/opening stars that were not split across the page break
    has_para_break = (lsep.count("\n") + rsep.count("\n")) >= 2
    has_line_break = ("\n" in lsep) or ("\n" in rsep)

    # Mid-sentence continuation across a PDF page break (e.g. `who have [[193]] of 194\n\nHeader all been`)
    mid_sentence = (
      bool(prev_ch)
      and bool(next_ch)
      and prev_ch not in ".?!:।॥|\"')*"
      and (next_ch.islower() or (not lstar and not rstar and prev_ch == ","))
    )
    if mid_sentence:
      sep = " "
    elif has_para_break and before_s and after_s:
      sep = "\n\n"
    elif has_line_break and before_s and after_s:
      sep = "\n"
    elif before_s and after_s:
      sep = " "
    else:
      sep = ""

    return f"{lstar}{sep}{rstar}"

  t = _PDF_ARTIFACT_SPAN_RE.sub(_replace_artifact_span, t)

  # Reattach detached `***` lines that immediately precede shloka/commentary headings
  t = re.sub(
    r"(?m)^[ \t]*\*{3}[ \t]*\n+(?=(?:Sri\s+Vishnu\s+Puraana|Sri\s+Engal\s+Aalwaan))",
    "***",
    t,
  )
  # Strip remaining stray standalone asterisk / escaped-asterisk junk lines
  t = re.sub(r"(?m)^[ \t]*(?:\*{1,4}|\\\*)[ \t]*$", "", t)
  # Clean empty inline bold artifacts like `****` left next to spaces
  t = re.sub(r"(?m)[ \t]+\*{4}[ \t]+", " ", t)

  # Collapse word-per-line Devanagari colophon/verse explosions
  t = _collapse_devanagari_word_per_line_runs(t)

  lines = t.splitlines()
  out_lines: List[str] = []
  buf: List[str] = []
  for line in lines:
    s = line.strip()
    if s.startswith("**") and len(s) <= 35 and not s.endswith("॥ *") and not re.search(r"Shloka\s+\d", s, re.I):
      buf.append(s)
    else:
      if buf:
        if s and s.startswith("**") and len(s) <= 45:
          buf.append(s)
          out_lines.append(" ".join(buf))
          buf = []
          continue
        out_lines.append(" ".join(buf))
        buf = []
      out_lines.append("" if not line.strip() else line)
  if buf:
    out_lines.append(" ".join(buf))
  t = "\n".join(out_lines)
  return re.sub(r"\n{3,}", "\n\n", t).strip()


def transform_details_bodies_recursive(
  raw_markdown: str,
  title_predicate: Callable[[str], bool],
  transform: Callable[[str, str], str],
) -> str:
  """Apply ``transform(title, body)`` hierarchically to matching ``<details>`` blocks.

  Uses :func:`split_details_and_gaps` so non-matching blocks are preserved byte-for-byte
  and nested ``<details>`` tags remain balanced.
  """
  fm, body = strip_frontmatter(raw_markdown)

  def _walk(text: str) -> str:
    pieces = split_details_and_gaps(text, skip_js_includes=True)
    out: List[str] = []
    for blk, seg in pieces:
      if blk is None:
        out.append(seg)
        continue
      title = blk.title.strip()
      if title_predicate(title):
        new_body = transform(title, blk.body_raw)
        attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
        out.append(f"<details{attrs_str}><summary>{blk.title}</summary>\n\n{new_body.strip()}\n</details>")
      else:
        walked_body = _walk(blk.body_raw)
        if walked_body != blk.body_raw:
          attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
          out.append(f"<details{attrs_str}><summary>{blk.title}</summary>{walked_body}</details>")
        else:
          out.append(blk.raw)
    return "".join(out)

  result = fm + _walk(body)
  assert has_balanced_details(result), "Unbalanced <details> tags after transform_details_bodies_recursive!"
  return result


def _parse_ascii_num_list(raw: str, *, max_range: int = 30) -> List[int]:
  out: List[int] = []
  for part in re.split(r"\s*(?:,|and|&)\s*", raw.strip()):
    part = part.strip()
    mr = re.match(r"^(\d+)\s*(?:-|–|to)\s*(\d+)$", part)
    if mr:
      a, b = int(mr.group(1)), int(mr.group(2))
      if b >= a and b - a <= max_range:
        out.extend(range(a, b + 1))
      else:
        out.extend([a, b])
    elif part.isdigit():
      out.append(int(part))
  return out


def parse_shloka_header_lecture(
  raw_markdown: str,
  header_re: re.Pattern,
  *,
  author: str,
  source_label: str = "LECTURE",
  expected_book: Optional[int] = None,
  expected_chapter: Optional[int] = None,
  clean_pdf_artifacts: bool = True,
) -> Tuple[str, List[CommentaryItem]]:
  """Split a lecture-transcript commentary on genuine shloka headers.

  ``header_re`` should define named group ``nums`` and optionally ``amsha`` /
  ``book`` and ``chap`` / ``chapter`` so cross-references to other chapters are
  ignored automatically.
  """
  _, body = strip_frontmatter(raw_markdown)
  cleaned = clean_lecture_pdf_artifacts(body) if clean_pdf_artifacts else body.strip()

  splits: List[Tuple[int, int, List[int]]] = []
  for m in header_re.finditer(cleaned):
    gd = m.groupdict()
    mb = gd.get("amsha") or gd.get("book")
    mc = gd.get("chap") or gd.get("chapter")
    if expected_book is not None and mb is not None and int(mb) != expected_book:
      continue
    if expected_chapter is not None and mc is not None and int(mc) != expected_chapter:
      continue
    if mb is None and mc is None:
      before = cleaned[max(0, m.start() - 30) : m.start()]
      if not re.search(r"(?:^|\n|\*{2,})\s*$", before):
        continue
    nums = _parse_ascii_num_list(gd["nums"])
    if nums:
      splits.append((m.start(), m.end(), nums))

  if not splits:
    return cleaned, []

  preamble = cleaned[: splits[0][0]].strip()
  items: List[CommentaryItem] = []
  for i, (st, en, nums) in enumerate(splits):
    nxt = splits[i + 1][0] if i + 1 < len(splits) else len(cleaned)
    chunk = cleaned[st:nxt].strip()
    if not chunk:
      continue
    after_hdr = cleaned[en : min(nxt, en + 900)]
    dev_chars = len(re.findall(r"[\u0900-\u097f]", after_hdr[:450]))
    roman_mula = ""
    dev_mula = ""
    if dev_chars >= 20:
      m_dev = re.search(r"^(.*?॥\s*[०-९0-9]+\s*॥)", after_hdr, re.S)
      dev_mula = norm_dev_to_slp1(m_dev.group(1) if m_dev else after_hdr[:300])
    else:
      m_rom = re.search(r"^(.*?\|\|)", after_hdr, re.S)
      roman_mula = norm_roman_to_loose(m_rom.group(1) if m_rom else after_hdr[:300])

    items.append(
      CommentaryItem(
        author=author,
        text=chunk,
        source=source_label,
        preceding_mula_nums=nums,
        trailing_nums=nums,
        roman_mula_loose=roman_mula,
        roman_mula_4g=make_4grams(roman_mula),
        dev_mula_slp1=dev_mula,
        dev_mula_4g=make_4grams(dev_mula),
        is_roman_lecture=True,
      )
    )
  return preamble, items


# ---------------------------------------------------------------------------
# 3. Multi-Signal Monotonic Viterbi DP Aligner
# ---------------------------------------------------------------------------


def score_item_cluster(
  item: CommentaryItem,
  cl: HostCluster,
  *,
  ignore_preceding_mula: bool = False,
) -> float:
  """Compute multi-signal alignment score between a :class:`CommentaryItem` and :class:`HostCluster`."""
  score = 0.0

  # Signal 1: Quoted mūla text similarity (Devanagari or cross-script Roman <-> Devanagari)
  if item.is_roman_lecture:
    if item.dev_mula_4g and cl.mula_4g:
      score += 5.5 * max(
        set_containment(cl.mula_4g, item.dev_mula_4g),
        set_containment(item.dev_mula_4g, cl.mula_4g),
      )
    elif item.roman_mula_4g and cl.mula_loose_4g:
      score += 5.5 * max(
        set_containment(cl.mula_loose_4g, item.roman_mula_4g),
        set_containment(item.roman_mula_4g, cl.mula_loose_4g),
      )
  elif not ignore_preceding_mula and item.preceding_mula_4g and cl.mula_4g:
    score += 4.5 * max(
      set_containment(cl.mula_4g, item.preceding_mula_4g),
      set_containment(item.preceding_mula_4g, cl.mula_4g),
    )

  # Signal 2: Opening pratīka match
  if item.pratika_slp1 and len(item.pratika_slp1) >= 4 and cl.mula_slp1:
    p = item.pratika_slp1
    p_head = p[:12]
    p_4g = make_4grams(p[:18])
    best_start = 0.0
    for ls in cl.line_starts_slp1:
      if p_head[:6] in ls[:18]:
        best_start = 1.0
        break
      ls_4g = make_4grams(ls[:24])
      if p_4g and ls_4g:
        best_start = max(best_start, set_containment(p_4g, ls_4g))
    if best_start >= 0.65:
      score += 4.5 * best_start
    elif p_head[:7] in cl.mula_slp1:
      score += 2.2
    elif p_4g and cl.mula_4g:
      sc = set_containment(p_4g, cl.mula_4g)
      if sc >= 0.6:
        score += 2.0 * sc

  # Signal 3: Verse-number proximity (first verse of trailing range, or last preceding verse)
  if item.trailing_nums:
    nums = item.trailing_nums
    target = min(nums)
  elif item.preceding_mula_nums:
    nums = item.preceding_mula_nums
    target = max(nums)
  else:
    nums = []
    target = -1

  if nums and cl.verse_nums:
    if target in cl.verse_nums:
      score += 2.5
    elif set(nums) & set(cl.verse_nums):
      score += 1.6
    else:
      dist = min(abs(target - vn) for vn in cl.verse_nums)
      if dist == 1:
        score += 0.7
      elif dist == 2:
        score += 0.2
      else:
        score -= 0.08 * min(dist, 25)

  return score


def align_items_dp(
  items: Sequence[CommentaryItem],
  clusters: Sequence[HostCluster],
  *,
  ignore_preceding_mula: bool = False,
  same_cluster_penalty: float = 0.05,
  skip_cluster_penalty: float = 0.002,
) -> Tuple[List[int], List[float]]:
  """Global monotonic ``O(M * N)`` Viterbi DP aligning ``items`` to ``clusters``."""
  M = len(items)
  N = len(clusters)
  if M == 0 or N == 0:
    return [], []

  S = [
    [score_item_cluster(items[i], clusters[j], ignore_preceding_mula=ignore_preceding_mula) for j in range(N)]
    for i in range(M)
  ]

  neg_inf = -1e18
  dp = [[neg_inf] * N for _ in range(M)]
  parent = [[-1] * N for _ in range(M)]

  for j in range(N):
    dp[0][j] = S[0][j] - 0.001 * j

  for i in range(1, M):
    best_lt_val = neg_inf
    best_lt_j = -1
    for j in range(N):
      best_val = dp[i - 1][j] - same_cluster_penalty
      best_pj = j
      if best_lt_j != -1:
        cand = best_lt_val - skip_cluster_penalty * (j - 1)
        if cand > best_val:
          best_val = cand
          best_pj = best_lt_j
      dp[i][j] = S[i][j] + best_val
      parent[i][j] = best_pj

      adj = dp[i - 1][j] + skip_cluster_penalty * j
      if adj > best_lt_val:
        best_lt_val = adj
        best_lt_j = j

  best_end_j = max(range(N), key=lambda j: dp[M - 1][j])
  assignment = [0] * M
  cur_j = best_end_j
  for i in range(M - 1, -1, -1):
    assignment[i] = cur_j
    cur_j = parent[i][cur_j]

  return assignment, [S[i][assignment[i]] for i in range(M)]


def align_lecture_runs_dp(
  items: Sequence[CommentaryItem],
  clusters: Sequence[HostCluster],
) -> Tuple[List[int], List[float]]:
  """Split a lecture commentary into monotonic shloka runs (handling class recaps) and DP-align each."""
  if not items or not clusters:
    return [], []
  runs: List[List[int]] = [[0]]
  for i in range(1, len(items)):
    prev_min = min(items[i - 1].trailing_nums) if items[i - 1].trailing_nums else 0
    cur_min = min(items[i].trailing_nums) if items[i].trailing_nums else prev_min
    if cur_min < prev_min:
      runs.append([i])
    else:
      runs[-1].append(i)

  assignment = [0] * len(items)
  scores = [0.0] * len(items)
  for run in runs:
    sub_items = [items[i] for i in run]
    sub_assign, sub_scores = align_items_dp(sub_items, clusters, same_cluster_penalty=0.0)
    for orig_idx, cj, sc in zip(run, sub_assign, sub_scores):
      assignment[orig_idx] = cj
      scores[orig_idx] = sc
  return assignment, scores



# ---------------------------------------------------------------------------
# 4. Cross-Source Reconciler (Preferred + Fallback Corruption Repair & Gap Fill)
# ---------------------------------------------------------------------------


def reconcile_commentary_sources(
  clusters: Sequence[HostCluster],
  primary_items: Sequence[CommentaryItem],
  fallback_items: Sequence[CommentaryItem] = (),
  *,
  author: str,
  existing_key: Optional[str] = None,
  ignore_primary_mula: bool = False,
  corruption_re: re.Pattern = DEFAULT_CORRUPTION_RE,
  pure_placeholder_texts: Sequence[str] = ("अस्पष्टम्", "अस्पष्टम्।", "अस्पष्टम् ।"),
  repair_window: int = 5,
  repair_min_containment: float = 0.45,
  repair_min_dice: float = 0.25,
  gap_fill_min_score: float = 3.5,
  gap_fill_max_primary_overlap: float = 0.30,
  low_score_threshold: float = 1.5,
) -> Tuple[Dict[int, List[CommentaryItem]], ReconciliationReport]:
  """Reconcile a preferred (e.g. hyphenated) source with a fallback source per cluster.

  Precedence per cluster:
  1. Hand-curated ``existing_commentaries[existing_key]`` on the host cluster.
  2. Primary source items — automatically repairing scan-corrupted blocks
     (matching ``corruption_re``) from the best matching unused fallback item.
  3. High-confidence fallback items genuinely absent from the primary source
     (preventing cross-chapter duplicate pastes).
  """
  report = ReconciliationReport()
  result: Dict[int, List[CommentaryItem]] = defaultdict(list)
  n_clusters = len(clusters)

  if not primary_items:
    fb_assign, fb_scores = align_items_dp(fallback_items, clusters)
    for it, cj, sc in zip(fallback_items, fb_assign, fb_scores):
      result[cj].append(it)
      if sc < low_score_threshold:
        report.low_score_fallback.append((cj, sc, it.text[:80]))
    return result, report

  pri_assign, pri_scores = align_items_dp(
    primary_items, clusters, ignore_preceding_mula=ignore_primary_mula
  )
  pri_by_cl: Dict[int, List[Tuple[CommentaryItem, float]]] = defaultdict(list)
  for it, cj, sc in zip(primary_items, pri_assign, pri_scores):
    pri_by_cl[cj].append((it, sc))
    if sc < low_score_threshold:
      report.low_score_primary.append((cj, sc, it.text[:80]))

  fb_by_cl: Dict[int, List[Tuple[CommentaryItem, float]]] = defaultdict(list)
  if fallback_items:
    fb_assign, fb_scores = align_items_dp(fallback_items, clusters)
    for it, cj, sc in zip(fallback_items, fb_assign, fb_scores):
      fb_by_cl[cj].append((it, sc))

  primary_4g = make_4grams("".join(norm_dev_to_slp1(x.text) for x in primary_items))
  placeholder_set = set(pure_placeholder_texts)
  used_fb_ids: set[int] = set()
  search_offsets = [0] + [d for k in range(1, repair_window + 1) for d in (-k, k)]

  for cj in range(n_clusters):
    cl = clusters[cj]
    if existing_key and cl.existing_commentaries.get(existing_key):
      for raw_c in cl.existing_commentaries[existing_key]:
        result[cj].append(CommentaryItem(author=author, text=raw_c, source="EXISTING"))
      continue

    pri_list = pri_by_cl.get(cj, [])
    fb_list = fb_by_cl.get(cj, [])

    if pri_list:
      for it, _ in pri_list:
        if corruption_re.search(it.text):
          is_placeholder = it.text.strip() in placeholder_set
          if is_placeholder:
            cand_exact = [
              fit
              for fit, fsc in fb_by_cl.get(cj, [])
              if id(fit) not in used_fb_ids
              and not corruption_re.search(fit.text)
              and len(fit.text) >= 20
              and fsc >= gap_fill_min_score
            ]
            if cand_exact:
              best_fit = cand_exact[0]
              f_4g = make_4grams(norm_dev_to_slp1(best_fit.text))
              if set_containment(f_4g, primary_4g) < gap_fill_max_primary_overlap:
                used_fb_ids.add(id(best_fit))
                report.repairs.append((cj, it.text[:60], best_fit.text[:60]))
                result[cj].append(
                  CommentaryItem(
                    author=author,
                    text=best_fit.text,
                    source="FALLBACK_REPAIR",
                    extra_blocks=list(it.extra_blocks),
                    fn_defs=dict(it.fn_defs),
                  )
                )
            continue

          it_4g = make_4grams(norm_dev_to_slp1(it.text))
          cands: List[Tuple[float, CommentaryItem]] = []
          for dj in search_offsets:
            for fit, _ in fb_by_cl.get(cj + dj, []):
              if id(fit) in used_fb_ids or corruption_re.search(fit.text) or len(fit.text) < 20:
                continue
              fit_4g = make_4grams(norm_dev_to_slp1(fit.text))
              ov = set_containment(it_4g, fit_4g)
              dice = set_dice(it_4g, fit_4g)
              if ov >= repair_min_containment and dice >= repair_min_dice:
                cands.append((dice + 0.5 * ov - 0.02 * abs(dj), fit))
          if cands:
            cands.sort(key=lambda x: x[0], reverse=True)
            best_fit = cands[0][1]
            used_fb_ids.add(id(best_fit))
            report.repairs.append((cj, it.text[:60], best_fit.text[:60]))
            result[cj].append(
              CommentaryItem(
                author=author,
                text=best_fit.text,
                source="FALLBACK_REPAIR",
                extra_blocks=list(it.extra_blocks),
                fn_defs=dict(it.fn_defs),
              )
            )
            continue
        result[cj].append(it)
    elif fb_list:
      for fit, fsc in fb_list:
        if id(fit) in used_fb_ids:
          continue
        s_slp = norm_dev_to_slp1(fit.text)
        if len(s_slp) < 15:
          continue
        f_4g = make_4grams(s_slp)
        ov_pri = set_containment(f_4g, primary_4g) if primary_4g else 0.0
        if fsc >= gap_fill_min_score and ov_pri < gap_fill_max_primary_overlap:
          used_fb_ids.add(id(fit))
          report.gap_fills.append((cj, fsc, fit.text[:80]))
          result[cj].append(fit)

  return result, report


# ---------------------------------------------------------------------------
# 5. Chapter Assembler & सर्वाष् टीकाः Wrapper
# ---------------------------------------------------------------------------


def format_detail(summary: str, body: str, *, open_attr: bool = False) -> str:
  """Render a standard Markdown ``<details>`` block."""
  op = " open" if open_attr else ""
  return f"<details{op}><summary>{summary}</summary>\n\n{body.strip()}\n</details>"


def assemble_and_wrap_chapter(
  frontmatter: str,
  tokens: Sequence[Tuple[str, object]],
  commentary_layers: Sequence[Tuple[str, Dict[int, List[CommentaryItem]]]],
  *,
  mula_summary: str = "मूलम्",
  chapter_avatarikas: Sequence[Tuple[str, str]] = (),
  pre_cluster_avatarikas: Optional[Dict[int, List[Tuple[str, str]]]] = None,
  closing_colophons: Sequence[Tuple[str, str]] = (),
  text_hook: Optional[Callable[[CommentaryItem], Tuple[str, Dict[str, str]]]] = None,
  wrap_exclude: Sequence[str] = (
    r"विश्वास-प्रस्तुति",
    r"^मूलम् \(वचनम्\)$",
    r"^मूलम् \(समाप्तिः\)$",
    r"^विषय$",
    r"^Misc Detail$",
    r"^विनियोगसङ्ग्रहः$",
  ),
  avatarika_patterns: Sequence[str] = DEFAULT_AVATARIKA_PATTERNS,
  drop_empty_other_details: bool = True,
) -> str:
  """Assemble merged chapter blocks and wrap runs in ``सर्वाष् टीकाः`` / ``सर्वा अवतारिकाः``.

  Each cluster emits:
  ``विश्वास-प्रस्तुतिः`` (verbatim) → translations → footnotes → ``mula_summary`` →
  ``commentary_layers`` (in declared order, with attached ``extra_blocks`` &
  near-use footnotes) → pre-existing ``विश्वास-टिप्पनी``.
  """
  out_parts: List[str] = [frontmatter]
  av_emitted = False
  pre_cl = pre_cluster_avatarikas or {}

  def _emit_chapter_avatarikas() -> None:
    nonlocal av_emitted
    if chapter_avatarikas and not av_emitted:
      for title, body in chapter_avatarikas:
        out_parts.append("\n\n" + format_detail(title, body))
      av_emitted = True

  for kind, obj in tokens:
    if kind == "GAP":
      out_parts.append(str(obj))
    elif kind == "OTHER_DETAIL":
      blk = obj
      assert isinstance(blk, DetailBlock)
      if drop_empty_other_details and not blk.body_raw.strip():
        continue
      if blk.title.strip() == "मूलम् (वचनम्)":
        _emit_chapter_avatarikas()
      out_parts.append(blk.raw)
      if blk.title.strip() in ("विषय", "विषयः"):
        _emit_chapter_avatarikas()
    elif kind == "CLUSTER":
      cl = obj
      assert isinstance(cl, HostCluster)
      _emit_chapter_avatarikas()

      for av_title, av_body in pre_cl.get(cl.idx, ()):
        out_parts.append("\n\n" + format_detail(av_title, av_body) + "\n\n")

      cluster_blocks: List[str] = [cl.vp_raw]
      for tr_title, tr_body in cl.translations:
        cluster_blocks.append(format_detail(tr_title, tr_body))
      for fn_title, fn_body in cl.footnotes:
        cluster_blocks.append(format_detail(fn_title, fn_body))
      if cl.mula_body:
        cluster_blocks.append(format_detail(mula_summary, cl.mula_body))

      for layer_title, by_cl in commentary_layers:
        items = by_cl.get(cl.idx, [])
        if not items:
          continue
        texts: List[str] = []
        fns: Dict[str, str] = {}
        extras: List[Tuple[str, str]] = []
        for it in items:
          if text_hook is not None:
            t_adj, ef = text_hook(it)
          else:
            t_adj, ef = it.text, {}
          if t_adj.strip():
            texts.append(t_adj.strip())
          fns.update(it.fn_defs)
          fns.update(ef)
          extras.extend(it.extra_blocks)
        if texts:
          merged = inline_footnotes_for_block("\n\n".join(texts), fns) if fns else "\n\n".join(texts)
          cluster_blocks.append(format_detail(layer_title, merged))
        for ex_title, ex_body in extras:
          cluster_blocks.append(format_detail(ex_title, ex_body))

      for tip_body, is_open in cl.existing_tippani:
        cluster_blocks.append(format_detail("विश्वास-टिप्पनी", tip_body, open_attr=is_open))

      out_parts.append("\n\n" + "\n\n".join(cluster_blocks) + "\n\n")

  if closing_colophons:
    col_blocks = [format_detail(title, body) for title, body in closing_colophons if body.strip()]
    if col_blocks:
      out_parts.append("\n\n" + "\n\n".join(col_blocks) + "\n")

  raw_merged = re.sub(r"\n{4,}", "\n\n\n", "".join(out_parts))
  wrapped = wrap_commentaries_in_details(
    raw_merged,
    block_name="सर्वाष् टीकाः",
    exclude=tuple(wrap_exclude),
    avatarika_block_name="सर्वा अवतारिकाः",
    avatarika_patterns=tuple(avatarika_patterns),
    skip_js_includes=True,
    exclude_open_patterns=(r"^विश्वास-टिप्पनी",),
  )
  assert has_balanced_details(wrapped), "Unbalanced <details> tags after assemble_and_wrap_chapter!"
  return wrapped


# ---------------------------------------------------------------------------
# 6. Independent Coverage & Structural Verifier
# ---------------------------------------------------------------------------


def _strip_ws(s: str) -> str:
  return re.sub(r"\s+", "", s or "")


def verify_merged_markdown(
  merged_md: str,
  *,
  orig_host_md: Optional[str] = None,
  expected_mula_summary: str = "मूलम् (गोरक्षपुरम्)",
  translation_title: str = "अनुवाद (हिन्दी)",
  expected_commentaries: Optional[Dict[str, Sequence[CommentaryItem]]] = None,
  forbid_bare_mulam: bool = True,
) -> VerificationReport:
  """Verify tag balance, stream conservation, and commentary coverage on a merged file."""
  o_cnt, c_cnt = count_details_tags(merged_md)
  balanced = has_balanced_details(merged_md) and (o_cnt == c_cnt)
  stray_html = bool(re.search(r'claऽऽ|id="pl-|id="panel-', merged_md))

  top_blks = parse_details(merged_md, skip_js_includes=False, recursive=False)
  all_blks = parse_details(merged_md, skip_js_includes=False, recursive=True)

  top_census = Counter(b.title.strip() for b in top_blks)
  all_census = Counter(b.title.strip() for b in all_blks)

  bare_mulam_count = all_census.get("मूलम्", 0) if forbid_bare_mulam else 0
  empty_details = [b.title.strip() for b in all_blks if not b.body_raw.strip()]
  non_open_vp = sum(
    1 for b in all_blks if b.title.strip() == "विश्वास-प्रस्तुतिः" and "open" not in b.attrs.lower().split()
  )

  vp_ok = mula_ok = trans_ok = True
  if orig_host_md is not None:
    orig_blks = parse_details(orig_host_md, skip_js_includes=False, recursive=True)
    orig_vp = _strip_ws("".join(b.body_raw for b in orig_blks if b.title.strip() == "विश्वास-प्रस्तुतिः"))
    new_vp = _strip_ws("".join(b.body_raw for b in all_blks if b.title.strip() == "विश्वास-प्रस्तुतिः"))
    vp_ok = (orig_vp == new_vp)

    orig_mula = _strip_ws("".join(b.body_raw for b in orig_blks if b.title.strip() == "मूलम्"))
    new_mula = _strip_ws("".join(b.body_raw for b in all_blks if b.title.strip() == expected_mula_summary))
    mula_ok = (orig_mula == new_mula)

    orig_tr = _strip_ws("".join(b.body_raw for b in orig_blks if b.title.strip() == translation_title))
    new_tr = _strip_ws("".join(b.body_raw for b in all_blks if b.title.strip() == translation_title))
    trans_ok = (orig_tr == new_tr)

  missing_comms: List[Tuple[str, str]] = []
  if expected_commentaries:
    for summary_sub, items in expected_commentaries.items():
      blob = _strip_ws("".join(b.body_raw for b in all_blks if summary_sub in b.title))
      for it in items:
        probe = _strip_ws(it.text)[:30]
        if probe and probe not in blob:
          missing_comms.append((summary_sub, it.text[:60]))

  return VerificationReport(
    balanced=balanced,
    bare_mulam_count=bare_mulam_count,
    empty_details=empty_details,
    non_open_vp_count=non_open_vp,
    stray_html=stray_html,
    vp_stream_ok=vp_ok,
    mula_stream_ok=mula_ok,
    translation_stream_ok=trans_ok,
    missing_commentaries=missing_comms,
    top_level_census=top_census,
    all_level_census=all_census,
  )


# ---------------------------------------------------------------------------
# 7. Wrapped-Host Parser, Exact मूलम् Renamer, & Non-Destructive Inserter
# ---------------------------------------------------------------------------

_SHLOKA_HEADING_NUM_RE = re.compile(
  r"^#{2,6}\s*\(?\s*(?:श्लोक|मन्त्र|सूत्र)[\s\-–—:]*([०-९0-9]+(?:\s*[-–—,]\s*[०-९0-9]+)*)\s*\)?\s*$",
  re.M,
)

_WRAPPED_VERSE_MARKER_CLEAN_RE = re.compile(
  r"^[।॥\s]*([०-९0-9]+)\.([०-९0-9]+)\.([०-९0-9]+(?:\s*[-–—,]\s*[०-९0-9]+)*)[\s।॥\]\.\-]*$"
)

_VD_HR_RE = re.compile(r"^(?:[\s\-—–_=*+\\।॥\.]+|[\-—–\s]*ओ\)०\(ओ[\-—–\s]*)$")
_VD_CHAP_NUM_RE = re.compile(r"^[\*#\s]*\([०-९0-9]+(?:\.[०-९0-9]+)?\)[\*\s]*$")
_VD_NA_VYAKHYATAM_RE = re.compile(
  r"^[\*_:：\s]*न\s+(?:कतरेण\s+)?व्याख्यातम्[\*_।॥\s\.]*$"
)
_VD_FN_REF_RE = re.compile(r"\[\^([^\]]+)\](?!:)")
_VD_FN_DEF_LINE_RE = re.compile(r"^\[\^([^\]]+)\]:", re.M)
_VD_SPEAKER_ONLY_RE = re.compile(
  r"^[\*\s]*(?:श्री-?)?[^\n।॥]{2,35}(?:उवाच|ुवाच|ऊचुः|आह|प्रोवाच)[\s।॥\.\-—–\*]*$"
)


_SHLOKA_NUM_HEADING_LINE_RE = re.compile(
  r"^[ \t]*#{1,6}[ \t]*\(?[ \t]*(?:श्लोक|गद्य|मन्त्र|सूत्र)[ \t]*[ः\-–—:][ \t]*[०-९0-9]+(?:\s*[-–—,]\s*[०-९0-9]+)*[ \t]*\)?[ \t]*$",
  re.M,
)


def _rename_details_titles_recursive(text: str, rename_map: Dict[str, str]) -> str:
  """Recursively rename exact ``<summary>`` titles using ``details.common``."""
  if not rename_map or not any(k in text for k in rename_map):
    return text
  pieces = split_details_and_gaps(text, skip_js_includes=True)
  out: List[str] = []
  for blk, seg in pieces:
    if blk is None:
      out.append(seg)
      continue
    new_body = _rename_details_titles_recursive(blk.body_raw, rename_map)
    cur_title = blk.title.strip()
    mapped = rename_map.get(cur_title)
    if mapped is not None and mapped != cur_title:
      attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
      out.append(f"<details{attrs_str}><summary>{mapped}</summary>{new_body}</details>")
    elif new_body != blk.body_raw:
      attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
      out.append(f"<details{attrs_str}><summary>{blk.title}</summary>{new_body}</details>")
    else:
      out.append(blk.raw)
  return "".join(out)


def _rename_details_title_recursive(text: str, old_title: str, new_title: str) -> str:
  """Recursively rename exact ``<summary>{old_title}</summary>`` blocks using ``details.common``."""
  return _rename_details_titles_recursive(text, {old_title: new_title})


def rename_details_titles_recursive(raw_markdown: str, rename_map: Dict[str, str]) -> str:
  """Rename exact ``<summary>`` titles across ``raw_markdown`` hierarchically."""
  fm, body = strip_frontmatter(raw_markdown)
  return fm + _rename_details_titles_recursive(body, rename_map)


def rename_mulam_in_markdown(
  raw_markdown: str,
  *,
  old_title: str = "मूलम्",
  new_title: str = "मूलम् (गोरक्षपुरम्)",
) -> str:
  """Rename exact ``<summary>मूलम्</summary>`` blocks hierarchically without touching prose or other titles."""
  return rename_details_titles_recursive(raw_markdown, {old_title: new_title})


def _strip_shloka_headings_in_gap(gap: str, heading_re: re.Pattern = _SHLOKA_NUM_HEADING_LINE_RE) -> str:
  if "#" not in gap:
    return gap
  cleaned = heading_re.sub("", gap)
  if cleaned == gap:
    return gap
  return re.sub(r"\n{3,}", "\n\n", cleaned)


def strip_shloka_number_headings(
  raw_markdown: str,
  *,
  heading_re: re.Pattern = _SHLOKA_NUM_HEADING_LINE_RE,
) -> str:
  """Remove standalone shloka/gadya-number Markdown headings outside ``<details>`` blocks."""
  fm, body = strip_frontmatter(raw_markdown)
  pieces = split_details_and_gaps(body, skip_js_includes=True)
  out: List[str] = []
  for blk, seg in pieces:
    if blk is None:
      out.append(_strip_shloka_headings_in_gap(seg, heading_re))
    else:
      out.append(blk.raw)
  return fm + re.sub(r"\n{3,}", "\n\n", "".join(out))


def _extract_heading_verse_nums(gap_text: str) -> List[int]:
  matches = list(_SHLOKA_HEADING_NUM_RE.finditer(gap_text or ""))
  if not matches:
    return []
  return extract_verse_nums_from_dev(f"॥{matches[-1].group(1)}॥")


def parse_wrapped_host_clusters(
  raw_markdown: str,
  *,
  vp_title: str = "विश्वास-प्रस्तुतिः",
  wrapper_title: str = "सर्वाष् टीकाः",
  mula_titles: Sequence[str] = ("मूलम्", "मूलम् (गोरक्षपुरम्)"),
  boundary_titles: Sequence[str] = ("मूलम् (वचनम्)", "मूलम् (वाचनम्)", "मूलम् (समाप्तिः)"),
  avatarika_titles: Sequence[str] = ("सर्वा अवतारिकाः", "विस्तारः (द्रष्टुं नोद्यम्)", "विनियोगसङ्ग्रहः"),
) -> Tuple[str, List[Tuple[str, object]], List[HostCluster]]:
  """Parse an already-wrapped (or mixed wrapped/unwrapped) ``सर्वाष् टीकाः`` host Markdown file.

  Returns ``(frontmatter, tokens, clusters)`` where each token is one of:
  - ``("GAP", str)``
  - ``("OTHER_DETAIL", DetailBlock)``
  - ``("WRAPPED_CLUSTER", HostCluster, List[Tuple[Optional[DetailBlock], str]])``
    preserving every raw gap and inner ``<details>`` block byte-for-byte.
  """
  fm, body = strip_frontmatter(raw_markdown)
  pieces = split_details_and_gaps(body, skip_js_includes=True)

  mula_set = set(mula_titles)
  boundary_set = set(boundary_titles)
  pre_cluster_set = set(avatarika_titles)

  tokens: List[Tuple[str, object]] = []
  clusters: List[HostCluster] = []
  last_heading_nums: List[int] = []

  def _is_vp_title(title: str) -> bool:
    t = title.strip()
    return t == vp_title or t.startswith((vp_title + " -", vp_title + " ("))

  def _is_stop_block(blk_obj: DetailBlock, has_post_block: bool) -> bool:
    bt = blk_obj.title.strip()
    if _is_vp_title(bt) or bt in boundary_set or bt in pre_cluster_set:
      return True
    if has_post_block and "open" in blk_obj.attrs.lower().split():
      return True
    return False

  i = 0
  n = len(pieces)
  while i < n:
    blk, seg = pieces[i]
    if blk is None:
      h_nums = _extract_heading_verse_nums(seg)
      if h_nums:
        last_heading_nums = h_nums
      tokens.append(("GAP", seg))
      i += 1
      continue

    if not _is_vp_title(blk.title):
      tokens.append(("OTHER_DETAIL", blk))
      i += 1
      continue

    # Check if this VP block is a speaker-only utterance immediately followed by a speaker boundary
    # (e.g. श्रीशुक उवाच in VP followed by मूलम् (वचनम्) with no सर्वाष् टीकाः / मूलम्).
    next_blk_idx = i + 1
    while next_blk_idx < n and pieces[next_blk_idx][0] is None and not pieces[next_blk_idx][1].strip():
      next_blk_idx += 1
    next_blk = pieces[next_blk_idx][0] if next_blk_idx < n else None
    if (
      _VD_SPEAKER_ONLY_RE.match(blk.body_raw.strip())
      and (next_blk is None or next_blk.title.strip() in boundary_set)
    ):
      tokens.append(("OTHER_DETAIL", blk))
      i += 1
      continue

    # Collect all contiguous post-VP blocks (wrapped or unwrapped, including split wrappers)
    # up to the next VP, speaker/colophon boundary, next-cluster avatārikā, or non-whitespace gap.
    post_pieces: List[Tuple[Optional[DetailBlock], str]] = []
    j = i + 1
    while j < n:
      pblk, pseg = pieces[j]
      has_post_blk = any(pb is not None for pb, _ in post_pieces)
      if pblk is None:
        if pseg.strip():
          break
        k = j + 1
        while k < n and pieces[k][0] is None and not pieces[k][1].strip():
          k += 1
        if (
          k < n
          and pieces[k][0] is not None
          and not _is_stop_block(pieces[k][0], has_post_blk)
        ):
          post_pieces.append(pieces[j])
          j += 1
          continue
        break
      if _is_stop_block(pblk, has_post_blk):
        break
      post_pieces.append(pieces[j])
      j += 1

    # Extract mula_body from inside wrapper_title or unwrapped siblings
    mula_body = ""
    for pblk, _ in post_pieces:
      if pblk is None:
        continue
      if pblk.title.strip() == wrapper_title:
        for inner in parse_details(pblk.body_raw, skip_js_includes=True, recursive=False):
          if inner.title.strip() in mula_set:
            mula_body = inner.body_raw.strip()
            break
      elif pblk.title.strip() in mula_set:
        mula_body = pblk.body_raw.strip()
      if mula_body:
        break

    cl = HostCluster(idx=len(clusters), vp_raw=blk.raw, vp_body=blk.body_raw, mula_body=mula_body)
    cl.compute_index()
    if not cl.verse_nums and last_heading_nums:
      cl.verse_nums = list(last_heading_nums)
    last_heading_nums = []
    clusters.append(cl)
    tokens.append(("WRAPPED_CLUSTER", cl, post_pieces))
    i = j

  return fm, tokens, clusters


def group_details_in_wrapper_body(
  wrapper_body: str,
  classify_group: Callable[[str], Optional[str]],
  group_order: Sequence[str],
  *,
  tippani_titles: Sequence[str] = ("विश्वास-टिप्पनी",),
  pre_leading_predicate: Optional[Callable[[str], bool]] = None,
  leading_predicate: Optional[Callable[[str], bool]] = None,
  wrappers_after_leading: bool = False,
) -> str:
  """Group direct child ``<details>`` blocks inside a wrapper body into named sub-wrappers.

  Idempotent: any existing child block whose title is already in ``group_order`` is unpacked
  before regrouping so repeated runs produce identical output without double-nesting.
  When ``pre_leading_predicate`` is provided, matching blocks (e.g. ``Subba Rau``) are placed
  at the very top before ``leading_predicate`` blocks (e.g. ``मूलम्`` and variants); if
  ``wrappers_after_leading=True``, the sub-wrappers in ``group_order`` immediately follow the
  leading blocks before any remaining ungrouped blocks, and ``tippani_titles`` stay at the end.
  """
  group_set = set(group_order)
  tip_set = set(tippani_titles)

  pieces = split_details_and_gaps(wrapper_body, skip_js_includes=True)
  leaf_blocks: List[DetailBlock] = []
  loose_text: List[str] = []

  for blk, seg in pieces:
    if blk is None:
      if seg.strip():
        loose_text.append(seg.strip())
      continue
    if blk.title.strip() in group_set:
      for child in parse_details(blk.body_raw, skip_js_includes=True, recursive=False):
        leaf_blocks.append(child)
    else:
      leaf_blocks.append(blk)

  pre_leading: List[str] = []
  leading_primary: List[str] = []
  leading_other: List[str] = []
  ungrouped: List[str] = []
  grouped: Dict[str, List[str]] = {g: [] for g in group_order}
  trailing_tippani: List[str] = []

  for blk in leaf_blocks:
    title = blk.title.strip()
    if title in tip_set:
      trailing_tippani.append(blk.raw)
      continue
    if pre_leading_predicate is not None and pre_leading_predicate(title):
      pre_leading.append(blk.raw)
      continue
    if leading_predicate is not None and leading_predicate(title):
      if title == "मूलम्":
        leading_primary.append(blk.raw)
      else:
        leading_other.append(blk.raw)
      continue
    grp = classify_group(title)
    if grp is not None and grp in grouped:
      grouped[grp].append(blk.raw)
    else:
      ungrouped.append(blk.raw)

  out_blocks: List[str] = []
  if loose_text:
    out_blocks.extend(loose_text)
  out_blocks.extend(pre_leading)
  out_blocks.extend(leading_primary)
  out_blocks.extend(leading_other)
  if wrappers_after_leading:
    for g in group_order:
      if grouped[g]:
        out_blocks.append(format_detail(g, "\n\n".join(grouped[g])))
    out_blocks.extend(ungrouped)
  else:
    out_blocks.extend(ungrouped)
    for g in group_order:
      if grouped[g]:
        out_blocks.append(format_detail(g, "\n\n".join(grouped[g])))
  out_blocks.extend(trailing_tippani)
  return "\n\n".join(out_blocks)


def insert_commentaries_into_wrapped_host(
  frontmatter: str,
  tokens: Sequence[Tuple[str, ...]],
  insertions_by_cluster: Dict[int, Sequence[Tuple[str, str]]],
  *,
  rename_mula_to: Optional[str] = "मूलम् (गोरक्षपुरम्)",
  rename_titles: Optional[Dict[str, str]] = None,
  wrapper_title: str = "सर्वाष् टीकाः",
  chapter_top_blocks: Sequence[Tuple[str, str]] = (),
  chapter_closing_blocks: Sequence[Tuple[str, str]] = (),
  tippani_titles: Sequence[str] = ("विश्वास-टिप्पनी",),
  drop_empty_inner: bool = True,
  subgroup_classifier: Optional[Callable[[str], Optional[str]]] = None,
  subgroup_order: Sequence[str] = (),
  pre_leading_predicate: Optional[Callable[[str], bool]] = None,
  leading_predicate: Optional[Callable[[str], bool]] = None,
  wrappers_after_leading: bool = False,
  strip_shloka_headings: bool = False,
  replace_titles_by_cluster: Optional[Dict[int, set[str]]] = None,
) -> str:
  """Insert aligned commentary blocks inside each cluster's ``सर्वाष् टीकाः`` non-destructively.

  Preserves every existing gap, heading, separator, and inner ``<details>`` block verbatim,
  applies ``rename_titles`` (or ``rename_mula_to``), optionally strips standalone shloka-number
  headings from gap segments, wraps any unwrapped cluster blocks into ``सर्वाष् टीकाः``, and
  optionally groups inner blocks into ordered sub-wrappers via ``subgroup_classifier`` &
  ``subgroup_order``.
  """
  tip_set = set(tippani_titles)
  eff_rename: Dict[str, str] = {}
  if rename_mula_to and rename_mula_to != "मूलम्":
    eff_rename["मूलम्"] = rename_mula_to
  if rename_titles:
    eff_rename.update(rename_titles)

  def _maybe_rename(s: str) -> str:
    if eff_rename:
      return _rename_details_titles_recursive(s, eff_rename)
    return s

  def _drop_replaced_titles(body: str, drop_set: set[str]) -> str:
    if not drop_set:
      return body
    pieces = split_details_and_gaps(body, skip_js_includes=True)
    out: List[str] = []
    for b, seg in pieces:
      if b is None:
        out.append(seg)
        continue
      bt = b.title.strip()
      if bt in drop_set:
        continue
      sub = _drop_replaced_titles(b.body_raw, drop_set)
      if sub != b.body_raw:
        if not sub.strip():
          continue
        attrs_str = f" {b.attrs.strip()}" if b.attrs.strip() else ""
        out.append(f"<details{attrs_str}><summary>{b.title}</summary>{sub}</details>")
      else:
        out.append(b.raw)
    return "".join(out)

  def _prune_empty_inner_blocks(body: str) -> str:
    if not drop_empty_inner:
      return body
    pieces = split_details_and_gaps(body, skip_js_includes=True)
    if not any(b is not None and not b.body_raw.strip() for b, _ in pieces):
      return body
    kept: List[str] = []
    for b, seg in pieces:
      if b is not None and not b.body_raw.strip():
        continue
      kept.append(b.raw if b is not None else seg)
    return re.sub(r"\n{3,}", "\n\n", "".join(kept))

  def _finalize_wrapper_body(inner_body: str) -> str:
    if subgroup_classifier is not None and subgroup_order:
      return group_details_in_wrapper_body(
        inner_body,
        subgroup_classifier,
        subgroup_order,
        tippani_titles=tippani_titles,
        pre_leading_predicate=pre_leading_predicate,
        leading_predicate=leading_predicate,
        wrappers_after_leading=wrappers_after_leading,
      )
    return inner_body.strip()

  def _inject_into_wrapper(
    st_blk: DetailBlock,
    new_blocks: Sequence[Tuple[str, str]],
    *,
    drop_titles: Optional[set[str]] = None,
  ) -> str:
    renamed_body = _maybe_rename(st_blk.body_raw)
    if drop_titles:
      renamed_body = _drop_replaced_titles(renamed_body, drop_titles)
    renamed_body = _prune_empty_inner_blocks(renamed_body)
    rendered_new = [format_detail(t, b) for t, b in new_blocks if b.strip()]
    if not rendered_new and subgroup_classifier is None:
      attrs_str = f" {st_blk.attrs.strip()}" if st_blk.attrs.strip() else ""
      return f"<details{attrs_str}><summary>{st_blk.title}</summary>{renamed_body}</details>"

    inner_pieces = split_details_and_gaps(renamed_body, skip_js_includes=True)
    # Insert right before any trailing विश्वास-टिप्पनी block, or at the end of inner_pieces.
    insert_idx = len(inner_pieces)
    for k in range(len(inner_pieces) - 1, -1, -1):
      iblk, iseg = inner_pieces[k]
      if iblk is None:
        if iseg.strip():
          break
        continue
      if iblk.title.strip() in tip_set:
        insert_idx = k
        continue
      break

    prefix_txt = "".join(
      iblk.raw if iblk is not None else iseg for iblk, iseg in inner_pieces[:insert_idx]
    ).strip()
    suffix_txt = "".join(
      iblk.raw if iblk is not None else iseg for iblk, iseg in inner_pieces[insert_idx:]
    ).strip()

    parts = []
    if prefix_txt:
      parts.append(prefix_txt)
    parts.extend(rendered_new)
    if suffix_txt:
      parts.append(suffix_txt)
    joined_inner = _finalize_wrapper_body("\n\n".join(parts))
    attrs_str = f" {st_blk.attrs.strip()}" if st_blk.attrs.strip() else ""
    return f"<details{attrs_str}><summary>{st_blk.title}</summary>\n\n{joined_inner}\n</details>"

  out_parts: List[str] = [frontmatter]
  top_emitted = not bool(chapter_top_blocks)

  # Find whether an existing chapter-top wrapper_title block appears before the first WRAPPED_CLUSTER
  first_cluster_pos = next(
    (idx for idx, tok in enumerate(tokens) if tok[0] == "WRAPPED_CLUSTER"),
    len(tokens),
  )
  top_wrapper_idx: Optional[int] = None
  if not top_emitted:
    for idx in range(first_cluster_pos):
      if tokens[idx][0] == "OTHER_DETAIL":
        blk = tokens[idx][1]
        assert isinstance(blk, DetailBlock)
        if blk.title.strip() == wrapper_title:
          top_wrapper_idx = idx
          break

  for idx, tok in enumerate(tokens):
    kind = tok[0]
    if kind == "GAP":
      gap_str = str(tok[1])
      if strip_shloka_headings:
        gap_str = _strip_shloka_headings_in_gap(gap_str)
      out_parts.append(gap_str)
    elif kind == "OTHER_DETAIL":
      blk = tok[1]
      assert isinstance(blk, DetailBlock)
      if idx == top_wrapper_idx and not top_emitted:
        out_parts.append(_inject_into_wrapper(blk, chapter_top_blocks))
        top_emitted = True
      elif blk.title.strip() == wrapper_title and subgroup_classifier is not None:
        out_parts.append(_inject_into_wrapper(blk, ()))
      else:
        out_parts.append(_maybe_rename(blk.raw))
    elif kind == "WRAPPED_CLUSTER":
      if not top_emitted:
        top_rendered = "\n\n".join(
          format_detail(t, b) for t, b in chapter_top_blocks if b.strip()
        )
        if top_rendered:
          top_final = _finalize_wrapper_body(top_rendered)
          out_parts.append(f"\n\n<details><summary>{wrapper_title}</summary>\n\n{top_final}\n</details>\n\n")
        top_emitted = True

      cl = tok[1]
      post_pieces = tok[2]
      assert isinstance(cl, HostCluster)
      new_blocks = list(insertions_by_cluster.get(cl.idx, ()))
      drop_set = (replace_titles_by_cluster or {}).get(cl.idx)

      out_parts.append(cl.vp_raw)
      # Preserve any leading explicitly-open blocks (e.g. <details open><summary>विश्वास-टिप्पनी</summary>)
      # verbatim outside सर्वाष् टीकाः before processing the remaining post-VP blocks.
      rem_start = 0
      while rem_start < len(post_pieces):
        pblk0, pseg0 = post_pieces[rem_start]
        if pblk0 is None:
          # Only emit whitespace gap if an explicitly-open block follows it
          k_open = rem_start + 1
          while k_open < len(post_pieces) and post_pieces[k_open][0] is None:
            k_open += 1
          if (
            k_open < len(post_pieces)
            and post_pieces[k_open][0] is not None
            and "open" in post_pieces[k_open][0].attrs.lower().split()
          ):
            out_parts.append(pseg0)
            rem_start += 1
            continue
          break
        if "open" in pblk0.attrs.lower().split():
          out_parts.append(pblk0.raw)
          rem_start += 1
          continue
        break
      rem_pieces = post_pieces[rem_start:]
      post_blks = [pblk for pblk, _ in rem_pieces if pblk is not None]
      if len(post_blks) == 1 and post_blks[0].title.strip() == wrapper_title:
        for pblk, pseg in rem_pieces:
          if pblk is None:
            out_parts.append(pseg)
          else:
            out_parts.append(_inject_into_wrapper(pblk, new_blocks, drop_titles=drop_set))
      else:
        # Unwrapped, split-wrapper, or empty post-VP cluster: flatten any inner wrapper_title
        # blocks and wrap all existing inner blocks + new blocks into one wrapper_title block.
        inner_rendered: List[str] = []
        for pblk, _ in rem_pieces:
          if pblk is None:
            continue
          if pblk.title.strip() == wrapper_title:
            flat_body = _maybe_rename(pblk.body_raw)
            if drop_set:
              flat_body = _drop_replaced_titles(flat_body, drop_set)
            flat_body = _prune_empty_inner_blocks(flat_body).strip()
            if flat_body:
              inner_rendered.append(flat_body)
          else:
            if drop_empty_inner and not pblk.body_raw.strip():
              continue
            blk_ren = _maybe_rename(pblk.raw)
            if drop_set and pblk.title.strip() in drop_set:
              continue
            inner_rendered.append(blk_ren)
        for t, b in new_blocks:
          if b.strip():
            inner_rendered.append(format_detail(t, b))
        if inner_rendered:
          joined_unwrapped = _finalize_wrapper_body("\n\n".join(inner_rendered))
          out_parts.append(
            f"\n\n<details><summary>{wrapper_title}</summary>\n\n"
            + joined_unwrapped
            + "\n</details>"
          )

  if chapter_closing_blocks:
    closing_rendered = "\n\n".join(
      format_detail(t, b) for t, b in chapter_closing_blocks if b.strip()
    )
    if closing_rendered:
      closing_final = _finalize_wrapper_body(closing_rendered)
      out_parts.append(
        f"\n\n<details><summary>{wrapper_title}</summary>\n\n"
        + closing_final
        + "\n</details>\n"
      )

  result = "".join(out_parts)
  if strip_shloka_headings:
    result = re.sub(r"\n{3,}", "\n\n", result)
  assert has_balanced_details(result), "Unbalanced <details> tags after insert_commentaries_into_wrapped_host!"
  return result


# ---------------------------------------------------------------------------
# 8. Verse-Delimited Multi-Commentator Parser (॥ SK.CH.V ॥ + **Author :** ...)
# ---------------------------------------------------------------------------


@dataclass
class VerseCommentaries:
  """One verse-group parsed from a verse-delimited multi-commentator file."""

  skandha: int
  chapter: int
  verse_nums: List[int]
  mula_raw: str
  commentaries: List[CommentaryItem] = field(default_factory=list)
  mula_footnotes: Dict[str, str] = field(default_factory=dict)
  source_file: str = ""


@dataclass
class VerseDelimitedParseResult:
  """Output of :func:`parse_verse_delimited_multi_commentator`."""

  verses_by_chapter: Dict[Tuple[int, int], List[VerseCommentaries]]
  chapter_subjects: Dict[Tuple[int, int], List[str]]
  chapter_closing_notes: Dict[Tuple[int, int], List[str]]
  unhandled_lines: List[str]
  stub_count: int = 0


def parse_verse_marker_line(
  line: str,
  *,
  max_skandha: int = 18,
  max_chapter: int = 200,
) -> Optional[Tuple[int, int, List[int], List[str]]]:
  """Parse a ``॥ SK.CH.V ॥`` (or ``॥ SK.CH.V1-V2 ॥``) verse delimiter line.

  Tolerates markdown emphasis/escaping quirks (e.g. ``**॥ १०.८०.१ ॥**``, ``।**। १.१५.४९ ॥ **``,
  ``**॥ १२.१.१ ॥**[^१]``) and returns ``(skandha, chapter, verse_nums, fn_refs)`` or ``None``.
  """
  s = line.strip()
  if not s or len(s) > 85:
    return None
  if any(
    tok in s
    for tok in ("इति", "भा।", "गीता", "पु।", "द्रष्टव्य", "पाणिनि", "उपनिषद्", "चोम्मेन्तर्य्", "सेए")
  ):
    return None
  s_nofn = re.sub(r"\[\^[^\]]+\]", "", s)
  if "[" in s_nofn and "]।" not in s_nofn:
    return None
  cleaned = re.sub(r"[\*_\\+#]", "", s_nofn).strip()
  # Require at least one danda (॥ or ।) so bare cross-references like `१.२.२८१\]` never match
  if "॥" not in cleaned and "।" not in cleaned:
    return None
  m = _WRAPPED_VERSE_MARKER_CLEAN_RE.match(cleaned)
  if not m:
    return None
  sk, ch = dev_int(m.group(1)), dev_int(m.group(2))
  if not (1 <= sk <= max_skandha and 1 <= ch <= max_chapter):
    return None
  vnums: List[int] = []
  for seg in re.split(r"[,]", m.group(3)):
    seg = seg.strip()
    mr = re.match(r"^([०-९0-9]+)\s*[-–—]\s*([०-९0-9]+)$", seg)
    if mr:
      a, b = dev_int(mr.group(1)), dev_int(mr.group(2))
      if b >= a and b - a <= 30:
        vnums.extend(range(a, b + 1))
      else:
        vnums.extend([a, b])
    elif re.fullmatch(r"[०-९0-9]+", seg):
      vnums.append(dev_int(seg))
  if not vnums:
    return None
  return sk, ch, vnums, _VD_FN_REF_RE.findall(s)


def match_bold_commentator_header(
  line: str,
  is_known_header: Callable[[str], bool],
  *,
  stub_re: re.Pattern = _VD_NA_VYAKHYATAM_RE,
) -> Optional[Tuple[str, str, bool]]:
  """Match a bold/inline/split-bold/joint/dash/non-bold commentator header line.

  Returns ``(raw_header, rest_of_line, is_empty_stub)`` or ``None``.
  Handles:
  - ``**Author (Work) :** text`` / ``**Author (Work) :**``
  - ``**Author (Work) : Pratīka** text`` (header and bold pratīka inside one ``**...**``)
  - ``**Author1**, **Author2 :** text`` (multi-span joint bold header)
  - ``**Author**[^fn]**:** text`` (footnote attached to header)
  - ``**Author- **text`` (dash separator)
  - ``[**Author :** text`` / ``\\[**Author**\\]: text``
  - ``Author : text`` (unbolded known header)
  """
  s = line.strip()
  if not s:
    return None

  prefix_bracket = ""
  if s.startswith("[**"):
    prefix_bracket = "["
    s = s[1:]
  elif s.startswith(r"\[**"):
    # e.g. \[**वैष्णव-तोषणी**\]: text
    m_eb = re.match(r"^\\\[\*\*([^*]{2,160}?)\*\*\\\]\s*[:：]\s*(.*)$", s)
    if m_eb and is_known_header(m_eb.group(1)):
      rest = m_eb.group(2).strip()
      return m_eb.group(1).strip(), rest, bool(rest and stub_re.match(rest))

  if s.startswith("**"):
    # Footnote on header: **मध्वः**[^३३]**:** rest
    m_fn = re.match(
      r"^\*\*([^*]{2,220}?)\*\*(\[\^[^\]]+\])\s*\*{0,2}\s*[:：\-—–]\s*\*{0,2}\s*(.*)$",
      s,
    )
    if m_fn and is_known_header(m_fn.group(1)):
      hdr = m_fn.group(1).strip()
      rest_tail = m_fn.group(3).strip()
      rest = (m_fn.group(2) + " " + rest_tail).strip()
      return hdr, prefix_bracket + rest, bool(rest_tail and stub_re.match(rest_tail))

    # Multi-span bold header before first colon, e.g. **A**, **B :** rest  or  **A** **(B) :** rest
    colon_pos = -1
    for m_col in re.finditer(r"[:：]", s):
      if m_col.start() <= 260:
        colon_pos = m_col.start()
        break
    if colon_pos != -1:
      before_col = s[:colon_pos]
      after_col = s[colon_pos + 1:]
      # Candidate header = before_col with bold markers stripped
      cand = re.sub(r"\*\*", "", before_col).strip()
      # Ensure we did not span across regular unbolded prose (outside of `, ` / ` ` / parens / brackets)
      # Check how many `**` appear in before_col
      star_cnt = before_col.count("**")
      if is_known_header(cand) and "।" not in cand and "॥" not in cand:
        # Case A: even number of ** in before_col -> colon is outside bold (e.g. **A** : rest or **A**, **B** : rest)
        if star_cnt % 2 == 0:
          rest = after_col.strip()
          if rest.startswith("**") and rest.count("**") == 1:
            rest = rest[2:].strip()
          is_stub = bool(rest and stub_re.match(rest))
          return cand, prefix_bracket + rest, is_stub
        # Case B: odd number of ** in before_col -> colon is inside an open bold span!
        # Find the matching closing ** in after_col.
        close_rel = after_col.find("**")
        if close_rel != -1:
          inside_after = after_col[:close_rel].strip()
          outside_after = after_col[close_rel + 2:].strip()
          if not inside_after:
            # Standard **Header :** rest
            is_stub = bool(outside_after and stub_re.match(outside_after))
            return cand, prefix_bracket + outside_after, is_stub
          if stub_re.match(inside_after) and not outside_after:
            # **Header : _न व्याख्यातम्।_**
            return cand, inside_after, True
          # Split-bold **Header : pratīka** rest
          rest = f"**{inside_after}** {outside_after}".strip() if outside_after else f"**{inside_after}**"
          return cand, prefix_bracket + rest, False

    # Dash separator inside bold (only when no colon header matched): **मध्वः- **rest
    close_idx = s.find("**", 2)
    if close_idx != -1:
      bold_inner = s[2:close_idx]
      after_bold = s[close_idx + 2:].strip()
      m_dash = re.match(r"^(.{2,160}?)\s*[-–—]\s*$", bold_inner)
      if (
        m_dash
        and after_bold
        and is_known_header(m_dash.group(1))
        and "उवाच" not in m_dash.group(1)
        and "ऊचु" not in m_dash.group(1)
      ):
        return m_dash.group(1).strip(), prefix_bracket + after_bold, False

  # Non-bold known commentator header at start of line (never allow ** inside candidate!)
  m_nb = re.match(r"^([^\n:：\*]{2,120}?)\s*[:：]\s*(.*)$", s)
  if m_nb:
    cand = m_nb.group(1).strip()
    if (
      is_known_header(cand)
      and not cand.startswith(">")
      and "।" not in cand
      and "॥" not in cand
      and len(cand.split()) <= 6
    ):
      rest = m_nb.group(2).strip()
      return cand, rest, bool(rest and stub_re.match(rest))

  return None


def parse_verse_delimited_multi_commentator(
  raw_markdown: str,
  *,
  is_known_header: Callable[[str], bool],
  normalize_header: Callable[[str], str],
  source_label: str = "VD",
  source_file: str = "",
  stub_re: re.Pattern = _VD_NA_VYAKHYATAM_RE,
  extract_details_subjects: Sequence[str] = ("विषयः", "विस्तारः (द्रष्टुं नोद्यम्)"),
  allowed_skandhas: Optional[Sequence[int]] = None,
  allowed_chapters: Optional[Sequence[int]] = None,
) -> VerseDelimitedParseResult:
  """Parse a ``॥ SK.CH.V ॥`` verse-delimited multi-commentator Markdown file (single or multi-chapter).

  Handles:
  - Multi-chapter source files grouped automatically by ``(skandha, chapter)``.
  - Chapter-level subject headings (``<details><summary>विषयः</summary>`` and ``## ...``).
  - Self-contained near-use footnotes inside commentary blocks plus cross-block footnote resolution
    and separate preservation of mūla-level footnotes.
  - Skipping empty ``*न व्याख्यातम्।*`` stubs and decorative horizontal dividers.
  """
  _, body = strip_frontmatter(raw_markdown)

  # Extract file-level footnote dictionary for cross-block resolution (keeping original keys)
  file_fns: Dict[str, str] = {}
  for m in _FOOTNOTE_DEF_RE.finditer(body):
    fid = m.group("id").strip()
    raw_lines = m.group("content").splitlines()
    cleaned_lines = [raw_lines[0].strip()] if raw_lines else []
    for ln in raw_lines[1:]:
      cleaned_lines.append(regex.sub(r"^(?:\t| {1,5})", "", ln.rstrip()))
    file_fns[fid] = "\n".join(cleaned_lines).strip()

  # Extract top-level subject details blocks cleanly via details.common
  subj_titles = set(extract_details_subjects)
  pending_subjects: List[str] = []
  pieces = split_details_and_gaps(body, skip_js_includes=True)
  stripped_parts: List[str] = []
  for blk, seg in pieces:
    if blk is not None and blk.title.strip() in subj_titles:
      subj_txt = blk.body_raw.strip()
      if subj_txt:
        pending_subjects.append(subj_txt)
    else:
      stripped_parts.append(blk.raw if blk is not None else seg)
  body_clean = "".join(stripped_parts)

  verses_by_chapter: Dict[Tuple[int, int], List[VerseCommentaries]] = defaultdict(list)
  chapter_subjects: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  chapter_closing_notes: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  unhandled_lines: List[str] = []
  stub_count = 0

  lines = body_clean.splitlines()
  cur_verse: Optional[dict] = None
  cur_comm: Optional[dict] = None
  last_ch_key: Optional[Tuple[int, int]] = None

  # Trailing chapter-transition lines that may sit at the tail of a commentary right before a
  # new chapter's ॥ SK.CH+1.1 ॥ marker in multi-chapter files.
  _CHAP_TRANSITION_RE = re.compile(
    r"^(?:\*\*\([०-९0-9]+\.[०-९0-9]+\)\*\*|#{2,3}\s+.+|\*\*[^\n।॥]{2,45}(?:ऽध्यायः?|अध्यायः?|ऽध्ययः?)\s*[।॥]?\*\*)$"
  )

  def _flush_comm() -> None:
    nonlocal cur_comm, stub_count
    if cur_comm is None or cur_verse is None:
      cur_comm = None
      return
    # Strip trailing blank lines and decorative rules
    clines = list(cur_comm["lines"])
    while clines and (not clines[-1].strip() or _VD_HR_RE.match(clines[-1].strip())):
      clines.pop()
    txt = "\n".join(clines).strip()
    if not txt or stub_re.match(txt):
      stub_count += 1
      cur_comm = None
      return

    # Strip any stray footnote definitions that belong to another block (not referenced in txt),
    # and resolve any footnote references in txt whose definitions live elsewhere in the file.
    refs_set = set(_VD_FN_REF_RE.findall(txt))
    if _VD_FN_DEF_LINE_RE.search(txt):
      def _keep_or_drop_fn(m: re.Match) -> str:
        fid = m.group("id").strip()
        return m.group(0) if fid in refs_set else ""
      txt = _FOOTNOTE_DEF_RE.sub(_keep_or_drop_fn, txt).strip()

    local_defs = set(_VD_FN_DEF_LINE_RE.findall(txt))
    missing_fns = {r: file_fns[r] for r in refs_set if r not in local_defs and r in file_fns}
    if missing_fns:
      txt = inline_footnotes_for_block(txt + "\n", missing_fns).strip()

    author = normalize_header(cur_comm["hdr"])
    mula_raw = cur_verse["mula_raw"]
    mula_slp1 = cur_verse["mula_slp1"]
    mula_4g = cur_verse["mula_4g"]
    it = CommentaryItem(
      author=author,
      text=txt,
      source=source_label,
      preceding_mula_raw=mula_raw,
      preceding_mula_slp1=mula_slp1,
      preceding_mula_4g=mula_4g,
      preceding_mula_nums=list(cur_verse["vnums"]),
      trailing_nums=extract_trailing_nums(txt) or list(cur_verse["vnums"]),
      pratika_slp1=extract_pratika_slp1(txt),
    )
    cur_verse["comms"].append(it)
    cur_comm = None

  def _finalize_mula_cache() -> None:
    if cur_verse is None or cur_verse.get("mula_finalized"):
      return
    m_lines = cur_verse["mula_lines"]
    raw_mula = "\n".join(m_lines).strip()
    # Collect footnotes referenced in verse marker or mūla lines
    m_refs = list(cur_verse["v_fn_refs"]) + _VD_FN_REF_RE.findall(raw_mula)
    m_fns: Dict[str, str] = {}
    for r in m_refs:
      if r in file_fns:
        m_fns[r] = file_fns[r]
    # Remove inline footnote definitions from mūla text before SLP1 indexing
    mula_no_fn = _FOOTNOTE_DEF_RE.sub("", raw_mula).strip()
    mula_slp1 = norm_dev_to_slp1(mula_no_fn)
    cur_verse["mula_raw"] = mula_no_fn
    cur_verse["mula_slp1"] = mula_slp1
    cur_verse["mula_4g"] = make_4grams(mula_slp1)
    cur_verse["mula_footnotes"] = m_fns
    cur_verse["mula_finalized"] = True

  def _flush_verse(next_ch_key: Optional[Tuple[int, int]] = None) -> None:
    nonlocal cur_verse, last_ch_key, pending_subjects
    if cur_verse is None:
      return
    # If transitioning to a different chapter inside a multi-chapter file, peel any trailing
    # chapter-intro lines (e.g. **(३.२५)**, **अथ पञ्चविंशोऽध्यायः**, **विषय...**, ## ...)
    # off the end of cur_comm before flushing!
    peeled_subjects: List[str] = []
    if next_ch_key is not None and next_ch_key != (cur_verse["sk"], cur_verse["ch"]):
      target_lines = cur_comm["lines"] if cur_comm is not None else cur_verse["mula_lines"]
      while target_lines:
        tail = target_lines[-1].strip()
        if not tail or _VD_HR_RE.match(tail):
          target_lines.pop()
          continue
        if _CHAP_TRANSITION_RE.match(tail):
          popped = target_lines.pop().strip()
          if popped.startswith("#"):
            peeled_subjects.append(re.sub(r"^#+\s*", "", popped).strip())
          continue
        # Bold subject line immediately before next chapter's verse 1 (e.g. **देवहूतिकपिलसंवादः...**)
        if (
          tail.startswith("**")
          and tail.endswith("**")
          and "इति" not in tail
          and "॥" not in tail
          and len(tail) <= 200
          and len(target_lines) >= 2
          and _CHAP_TRANSITION_RE.match(
            next((x.strip() for x in reversed(target_lines[:-1]) if x.strip()), "")
          )
        ):
          popped = target_lines.pop().strip()
          peeled_subjects.append(popped.strip("*").strip())
          continue
        break
      peeled_subjects.reverse()

    _finalize_mula_cache()
    _flush_comm()
    # Avoid duplicating a footnote already attached to a commentary block of this verse
    comm_fn_ids: set[str] = set()
    for c in cur_verse["comms"]:
      comm_fn_ids.update(_VD_FN_DEF_LINE_RE.findall(c.text))
    mula_fns = {k: v for k, v in cur_verse["mula_footnotes"].items() if k not in comm_fn_ids}
    ch_key = (cur_verse["sk"], cur_verse["ch"])
    vc = VerseCommentaries(
      skandha=cur_verse["sk"],
      chapter=cur_verse["ch"],
      verse_nums=list(cur_verse["vnums"]),
      mula_raw=cur_verse["mula_raw"],
      commentaries=list(cur_verse["comms"]),
      mula_footnotes=mula_fns,
      source_file=source_file,
    )
    verses_by_chapter[ch_key].append(vc)
    last_ch_key = ch_key
    cur_verse = None
    if peeled_subjects:
      pending_subjects.extend(peeled_subjects)

  i = 0
  n = len(lines)
  while i < n:
    line = lines[i]
    s = line.strip()
    i += 1
    if not s or _VD_HR_RE.match(s):
      if cur_comm is not None and not s:
        cur_comm["lines"].append("")
      continue

    # Check wrapped bold header across 2 lines
    if s.startswith("**") and s.count("**") == 1 and i < n:
      nxt_s = lines[i].strip()
      if nxt_s and not parse_verse_marker_line(nxt_s):
        comb = s + " " + nxt_s
        if match_bold_commentator_header(comb, is_known_header, stub_re=stub_re):
          s = comb
          line = comb
          i += 1

    # Verse delimiter ॥ SK.CH.V ॥
    vm = parse_verse_marker_line(s)
    if vm is not None:
      sk, ch, vnums, vfns = vm
      if (allowed_skandhas is not None and sk not in allowed_skandhas) or (
        allowed_chapters is not None and ch not in allowed_chapters
      ):
        vm = None
    if vm is not None:
      sk, ch, vnums, vfns = vm
      _flush_verse(next_ch_key=(sk, ch))
      if pending_subjects:
        chapter_subjects[(sk, ch)].extend(pending_subjects)
        pending_subjects = []
      cur_verse = {
        "sk": sk,
        "ch": ch,
        "vnums": vnums,
        "v_fn_refs": vfns,
        "mula_lines": [],
        "comms": [],
        "mula_finalized": False,
      }
      continue

    # Heading / chapter-number lines BEFORE first verse (or ## chapter subject lines)
    if cur_verse is None:
      if s.startswith("#"):
        h_txt = re.sub(r"^#+\s*", "", s).strip()
        if h_txt and not re.match(r"^अथ\s+.*(?:ऽध्याय|अध्याय|ऽध्यय)", h_txt):
          pending_subjects.append(h_txt)
        continue
      if _VD_CHAP_NUM_RE.match(s) or re.match(r"^[\*\s]*अथ\s+.*(?:ऽध्याय|अध्याय|ऽध्यय)", s):
        continue
      if re.match(r"^[\*_\s]*ॐ\s+नमो\s+भगवते", s):
        continue
      # Ignore bold chapter-ordinal titles like **प्रथमोऽध्यायः**
      if re.match(r"^\*\*[^\n।॥]{2,40}(?:ऽध्यायः?|अध्यायः?)\s*[।॥]?\*\*$", s):
        continue
      unhandled_lines.append(s)
      continue

    # Inside an active verse: check for commentator header
    hm = match_bold_commentator_header(s, is_known_header, stub_re=stub_re)
    if hm is not None:
      hdr, rest, is_stub = hm
      _finalize_mula_cache()
      _flush_comm()
      if is_stub:
        stub_count += 1
      else:
        cur_comm = {"hdr": hdr, "lines": [rest] if rest else []}
      continue

    # Handle chapter-end standalone footnote reference like ॥ ६.१५ ॥[^१८]
    if cur_comm is not None:
      cur_comm["lines"].append(line)
    else:
      cur_verse["mula_lines"].append(line)

  _flush_verse()

  # Check if any chapter-end footnote (like 06/15 [^१८]) was referenced in the last verse/colophon
  # and captured inside file_fns but never inside any commentary or mula_footnotes!
  used_fn_ids: set[str] = set()
  for vcs in verses_by_chapter.values():
    for vc in vcs:
      used_fn_ids.update(vc.mula_footnotes.keys())
      for c in vc.commentaries:
        used_fn_ids.update(_VD_FN_REF_RE.findall(c.text))
  if last_ch_key is not None:
    for fid, fbody in file_fns.items():
      if fid not in used_fn_ids and fbody.strip():
        chapter_closing_notes[last_ch_key].append(f"[^{fid}]: {fbody}")

  return VerseDelimitedParseResult(
    verses_by_chapter=dict(verses_by_chapter),
    chapter_subjects=dict(chapter_subjects),
    chapter_closing_notes=dict(chapter_closing_notes),
    unhandled_lines=unhandled_lines,
    stub_count=stub_count,
  )


# ---------------------------------------------------------------------------
# 9. BBT / Vedabase-style Verse Parser (## Text N / ### Synonyms / Translation / Purport)
# ---------------------------------------------------------------------------

_BBT_TEXT_H2_RE = re.compile(
  r"^##\s+(?:Texts?\s+([0-9]+(?:\s*[-–—,]\s*[0-9]+)*)|Invocation)\s*$",
  re.M | re.I,
)
_BBT_SEC_H3_RE = re.compile(
  r"^###\s+(Devanagari|Verse text|Synonyms|Translation|Purport)\s*$",
  re.M | re.I,
)


@dataclass
class BbtVerseEntry:
  """One verse-group parsed from a BBT/Vedabase-style Markdown chapter."""

  verse_nums: List[int]
  devanagari: str
  blocks: List[Tuple[str, str]]  # (summary_title, body)


def parse_bbt_verse_markdown(
  raw_markdown: str,
  *,
  author_prefix: str = "अभय-चरणः",
) -> Tuple[List[Tuple[str, str]], List[BbtVerseEntry]]:
  """Parse a Vedabase/BBT chapter (``## Text N`` + ``### Devanagari/Synonyms/Translation/Purport``).

  Returns ``(chapter_top_blocks, verse_entries)`` where:
  - ``chapter_top_blocks`` holds any chapter summary preceding ``## Text 1`` plus any
    ``## Invocation`` blocks (Synonyms / Translation / Purport).
  - ``verse_entries`` holds each ``## Text(s) N`` verse-group with its Devanagari text (for
    alignment) and up to 3 ``<details>`` blocks: ``<author_prefix> - Synonyms``,
    ``<author_prefix> - Translation``, and ``<author_prefix> - Purport``.
  """
  _, body = strip_frontmatter(raw_markdown)
  matches = list(_BBT_TEXT_H2_RE.finditer(body))
  if not matches:
    return [], []

  chapter_top_blocks: List[Tuple[str, str]] = []
  pre_raw = body[:matches[0].start()].strip()
  pre_lines = [
    ln for ln in pre_raw.splitlines()
    if not re.match(r"^\s*CHAPTER\s+", ln, re.I)
  ]
  pre_txt = "\n".join(pre_lines).strip()
  if pre_txt:
    chapter_top_blocks.append((f"{author_prefix} - Chapter Summary", pre_txt))

  verse_entries: List[BbtVerseEntry] = []
  for idx, m in enumerate(matches):
    end = matches[idx + 1].start() if idx + 1 < len(matches) else len(body)
    sec_body = body[m.end():end]
    h3s = list(_BBT_SEC_H3_RE.finditer(sec_body))
    secs: Dict[str, str] = {}
    for k, hm in enumerate(h3s):
      hend = h3s[k + 1].start() if k + 1 < len(h3s) else len(sec_body)
      secs[hm.group(1).lower()] = sec_body[hm.end():hend].strip()

    is_invocation = m.group(1) is None
    blocks: List[Tuple[str, str]] = []
    for key, label in (("synonyms", "Synonyms"), ("translation", "Translation"), ("purport", "Purport")):
      val = secs.get(key, "").strip()
      if val:
        title = f"{author_prefix} - Invocation ({label})" if is_invocation else f"{author_prefix} - {label}"
        blocks.append((title, val))

    if is_invocation:
      chapter_top_blocks.extend(blocks)
      continue

    vnums = extract_verse_nums_from_dev(f"॥{m.group(1)}॥")
    dev = secs.get("devanagari", "").strip()
    if blocks:
      verse_entries.append(BbtVerseEntry(verse_nums=vnums, devanagari=dev, blocks=blocks))

  return chapter_top_blocks, verse_entries


# ---------------------------------------------------------------------------
# 10. <details>मूलम् + ##/### Multi-Commentator Parser & Sparse Skandha Aligner
# ---------------------------------------------------------------------------


@dataclass
class DetailsMulaVerseGroup:
  """One verse-group parsed from a ``<details><summary>मूलम्</summary>`` + ``##/###`` file."""

  mula_raw: str
  verse_nums: List[int]
  commentaries: List[Tuple[str, str]]  # (canonical_author_title, body)
  source_file: str = ""


def parse_details_mula_multi_commentator(
  raw_markdown: str,
  *,
  match_header: Callable[[str], Optional[Tuple[str, str]]],
  is_author_intro_line: Optional[Callable[[str], bool]] = None,
  mula_titles: Sequence[str] = ("मूलम्",),
  postprocess_body: Optional[Callable[[str, str], str]] = None,
  source_file: str = "",
) -> Tuple[List[DetailsMulaVerseGroup], List[str]]:
  """Parse a file structured as ``<details><summary>मूलम्</summary>...</details>`` + commentator sections.

  Handles:
  - Standard ``<details open><summary>मूलम्</summary>`` followed by ``##``/``###``/inline headers.
  - Files whose first verse lacks the ``<details>`` wrapper (bold/plain mūla preceding the first
    commentary heading).
  - Peeling standalone author-intro lines (e.g. ``**श्रीमद्विजयध्वजतीर्थविरचिता**``) that sit
    right above the next ``###`` commentary heading rather than attaching them to the previous
    commentator's tail.
  - Stray ``### <prose>`` lines (not matching ``match_header``) merged into the active commentary
    after stripping the stray ``###`` prefix.
  """
  _, body = strip_frontmatter(raw_markdown)
  pieces = split_details_and_gaps(body, skip_js_includes=True)
  mula_set = set(mula_titles)

  verse_groups: List[DetailsMulaVerseGroup] = []
  unhandled: List[str] = []

  def _parse_comm_gap(gap_text: str, mula_raw: str, *, allow_pre_mula: bool = False) -> None:
    lines = gap_text.splitlines()
    comms: List[Tuple[str, str]] = []
    cur_auth: Optional[str] = None
    cur_lines: List[str] = []
    pre_mula_lines: List[str] = []

    def _flush_comm() -> None:
      nonlocal cur_auth, cur_lines
      if cur_auth is None:
        return
      # Peel trailing blank lines and trailing author-intro lines belonging to the NEXT heading
      while cur_lines:
        tail = cur_lines[-1].strip()
        if not tail:
          cur_lines.pop()
          continue
        if is_author_intro_line is not None and is_author_intro_line(tail):
          cur_lines.pop()
          continue
        break
      body_txt = re.sub(r"\n{3,}", "\n\n", "\n".join(cur_lines).strip())
      if body_txt:
        if postprocess_body is not None:
          body_txt = postprocess_body(cur_auth, body_txt)
        if body_txt:
          comms.append((cur_auth, body_txt))
      cur_auth = None
      cur_lines = []

    for raw_ln in lines:
      s = raw_ln.strip()
      if not s:
        if cur_auth is not None and cur_lines and cur_lines[-1] != "":
          cur_lines.append("")
        continue

      hm = match_header(s)
      if hm is not None:
        _flush_comm()
        auth, inline_rest = hm
        cur_auth = auth
        cur_lines = [inline_rest] if inline_rest else []
        continue

      if cur_auth is None:
        if is_author_intro_line is not None and is_author_intro_line(s):
          continue
        if allow_pre_mula:
          if not s.startswith("## "):
            pre_mula_lines.append(s)
          continue
        # Ignore standalone decorative/chapter header lines before first commentator
        if s.startswith("## ") or re.fullmatch(r"[\*।॥\s\-—–_=०-९0-9]+", s):
          continue
        unhandled.append(f"{source_file}: {s[:120]}")
      else:
        # Handle malformed stray `### <prose>` lines inside an active commentary
        if s.startswith("### "):
          cur_lines.append(s[4:].strip())
        else:
          cur_lines.append(raw_ln.rstrip())

    _flush_comm()
    eff_mula = mula_raw if mula_raw else "\n".join(pre_mula_lines).strip()
    if comms or (eff_mula and not allow_pre_mula):
      verse_groups.append(
        DetailsMulaVerseGroup(
          mula_raw=eff_mula,
          verse_nums=extract_verse_nums_from_dev(eff_mula),
          commentaries=comms,
          source_file=source_file,
        )
      )

  # Walk pieces: optional pre-first-details gap (only emitted if it contains commentaries),
  # then each <details><summary>मूलम्</summary> paired with its immediately following gap.
  i = 0
  n = len(pieces)
  if n > 0 and pieces[0][0] is None:
    pre_gap = pieces[0][1]
    if any(match_header(ln.strip()) is not None for ln in pre_gap.splitlines() if ln.strip()):
      _parse_comm_gap(pre_gap, "", allow_pre_mula=True)
    i = 1

  while i < n:
    blk, seg = pieces[i]
    if blk is None:
      i += 1
      continue
    if blk.title.strip() in mula_set:
      mula_raw = blk.body_raw.strip()
      gap_text = ""
      if i + 1 < n and pieces[i + 1][0] is None:
        gap_text = pieces[i + 1][1]
        i += 2
      else:
        i += 1
      _parse_comm_gap(gap_text, mula_raw, allow_pre_mula=False)
    else:
      unhandled.append(f"{source_file}: UNEXPECTED_DETAIL:{blk.title.strip()}")
      i += 1

  return verse_groups, unhandled


def build_cluster_4gram_index(clusters: Sequence[HostCluster]) -> Dict[str, List[int]]:
  """Build a 4-gram inverted index over ``clusters`` for reuse across per-file sparse alignments."""
  inv: Dict[str, List[int]] = defaultdict(list)
  for j, cl in enumerate(clusters):
    for g in cl.mula_4g:
      inv[g].append(j)
  return dict(inv)


def align_items_sparse_dp(
  items: Sequence[CommentaryItem],
  clusters: Sequence[HostCluster],
  *,
  inv_index: Optional[Dict[str, List[int]]] = None,
  anchor_min_containment: float = 0.62,
  anchor_min_margin: float = 0.12,
  same_cluster_penalty: float = 0.05,
  skip_cluster_penalty: float = 0.002,
) -> Tuple[List[int], List[float]]:
  """Fast global monotonic aligner for whole-skandha / per-file sequences against a large host tree.

  Stage 1: Use a 4-gram inverted index over ``clusters`` to find high-confidence unique anchor
  matches ``(i, j)`` and extract their globally monotonic weighted Longest Increasing Subsequence.
  Stage 2: Solve every inter-anchor interval ``items[i_a+1 : i_b]`` vs ``clusters[j_a : j_b+1]``
  (and tightly bounded leading/trailing tails around ``anchors[0]`` and ``anchors[-1]``) with
  exact :func:`align_items_dp`.
  """
  M = len(items)
  N = len(clusters)
  if M == 0 or N == 0:
    return [], []
  if N <= 300 and M * N <= 60_000:
    return align_items_dp(
      items,
      clusters,
      same_cluster_penalty=same_cluster_penalty,
      skip_cluster_penalty=skip_cluster_penalty,
    )

  inv = inv_index if inv_index is not None else build_cluster_4gram_index(clusters)
  max_df = max(25, int(0.04 * N))

  raw_anchors: List[Tuple[int, int, float]] = []
  for i, it in enumerate(items):
    gset = it.preceding_mula_4g
    if len(gset) < 10:
      continue
    counts: Dict[int, int] = defaultdict(int)
    for g in gset:
      postings = inv.get(g)
      if postings and len(postings) <= max_df:
        for j in postings:
          counts[j] += 1
    if not counts:
      continue
    # Evaluate top 8 candidates by raw hit count
    top_js = sorted(counts.keys(), key=counts.__getitem__, reverse=True)[:8]
    scored: List[Tuple[float, int]] = []
    for j in top_js:
      c4 = clusters[j].mula_4g
      if not c4:
        continue
      # Guard against bloated clusters (e.g. a 2,000-gram block) stealing false containment hits
      if set_dice(gset, c4) < 0.35:
        continue
      sc = max(set_containment(gset, c4), set_containment(c4, gset))
      scored.append((sc, j))
    scored.sort(reverse=True)
    if not scored or scored[0][0] < anchor_min_containment:
      continue
    best_sc, best_j = scored[0]
    second_sc = scored[1][0] if len(scored) > 1 else 0.0
    if best_sc - second_sc >= anchor_min_margin:
      raw_anchors.append((i, best_j, best_sc))

  # Extract weighted strictly-increasing (in j) monotonic LIS of anchors
  # Using O(K log K) Fenwick / binary-search on j for speed and exactness
  anchors: List[Tuple[int, int, float]] = []
  if raw_anchors:
    K = len(raw_anchors)
    # Standard O(K log K) unweighted LIS on best_j is already optimal when anchors are dense;
    # use weighted LIS with Fenwick tree over j ∈ [0, N-1]
    bit_val = [0.0] * (N + 2)
    bit_idx = [-1] * (N + 2)
    parent = [-1] * K
    dp_w = [0.0] * K

    def _query(pos: int) -> Tuple[float, int]:
      bv, bi = 0.0, -1
      p = pos + 1
      while p > 0:
        if bit_val[p] > bv:
          bv = bit_val[p]
          bi = bit_idx[p]
        p -= p & -p
      return bv, bi

    def _update(pos: int, val: float, idx_k: int) -> None:
      p = pos + 1
      while p <= N + 1:
        if val > bit_val[p]:
          bit_val[p] = val
          bit_idx[p] = idx_k
        p += p & -p

    best_k = 0
    for k, (ai, aj, asc) in enumerate(raw_anchors):
      # Allow non-decreasing j (multiple source verses can map to one merged host cluster)
      prev_v, prev_k = _query(aj)
      dp_w[k] = prev_v + asc
      parent[k] = prev_k
      _update(aj, dp_w[k], k)
      if dp_w[k] > dp_w[best_k]:
        best_k = k

    cur = best_k
    while cur != -1:
      anchors.append(raw_anchors[cur])
      cur = parent[cur]
    anchors.reverse()

  assignment = [0] * M
  scores = [0.0] * M
  if not anchors:
    # Fallback to banded proportional alignment if no unique anchors exist
    for i in range(M):
      est = min(N - 1, int(i * N / max(1, M)))
      lo, hi = max(0, est - 40), min(N, est + 41)
      best_j = max(range(lo, hi), key=lambda j: score_item_cluster(items[i], clusters[j]))
      assignment[i] = best_j
      scores[i] = score_item_cluster(items[i], clusters[best_j])
    return assignment, scores


  # Fill exact anchor pins
  for ai, aj, _ in anchors:
    assignment[ai] = aj
    scores[ai] = score_item_cluster(items[ai], clusters[aj])

  # Solve every interval between consecutive anchors (plus tightly bounded leading and trailing tails)
  intervals: List[Tuple[int, int, int, int]] = []
  first_i, first_j, _ = anchors[0]
  if first_i > 0:
    lead_j_lo = max(0, first_j - first_i - 10)
    intervals.append((0, first_i, lead_j_lo, first_j + 1))
  for idx_a in range(len(anchors) - 1):
    i1, j1, _ = anchors[idx_a]
    i2, j2, _ = anchors[idx_a + 1]
    if i2 > i1 + 1:
      intervals.append((i1 + 1, i2, j1, j2 + 1))
  last_i, last_j, _ = anchors[-1]
  if last_i + 1 < M:
    trail_j_hi = min(N, last_j + (M - last_i) + 10)
    intervals.append((last_i + 1, M, last_j, trail_j_hi))

  for i_lo, i_hi, j_lo, j_hi in intervals:
    sub_items = items[i_lo:i_hi]
    sub_clusters = clusters[j_lo:j_hi]
    if not sub_clusters:
      j_clamp = min(N - 1, max(0, j_lo))
      for ii in range(i_lo, i_hi):
        assignment[ii] = j_clamp
        scores[ii] = score_item_cluster(items[ii], clusters[j_clamp])
      continue
    # Guard against huge unanchored gaps (rare)
    if len(sub_items) * len(sub_clusters) <= 250_000:
      sub_assign, sub_scores = align_items_dp(
        sub_items,
        sub_clusters,
        same_cluster_penalty=same_cluster_penalty,
        skip_cluster_penalty=skip_cluster_penalty,
      )
      for off, (rel_j, sc) in enumerate(zip(sub_assign, sub_scores)):
        assignment[i_lo + off] = j_lo + rel_j
        scores[i_lo + off] = sc
    else:
      for off, it in enumerate(sub_items):
        est = j_lo + int(off * len(sub_clusters) / max(1, len(sub_items)))
        w_lo = max(j_lo, est - 60)
        w_hi = min(j_hi, est + 61)
        best_j = max(range(w_lo, w_hi), key=lambda j: score_item_cluster(it, clusters[j]))
        assignment[i_lo + off] = best_j
        scores[i_lo + off] = score_item_cluster(it, clusters[best_j])

  return assignment, scores


# ---------------------------------------------------------------------------
# 11. Pothi Interleaved Mūla-Box + Commentary Parser (e.g. Ebharati scans)
# ---------------------------------------------------------------------------

_POTHI_VERSE_END_RE = re.compile(r"॥\s*([०-९0-9]+(?:\s*[-–—,]\s*[०-९0-9]+)*)\s*॥")
_POTHI_SPEAKER_ONLY_RE = re.compile(
  r"^[\*।॥\s]*(?:श्री)?[^\n।॥]{2,28}(?:उवाच|ऊचुः|आह|प्रोवाच)[\*।॥\s]*$"
)


def _select_monotonic_verse_splits(
  chapter_text: str,
  max_verse: int,
  *,
  colophon_start: Optional[int] = None,
) -> List[Tuple[int, int, List[int]]]:
  """Select longest monotonically increasing sequence of ``॥ N ॥`` verse-end markers in ``chapter_text``.

  Automatically skips chapter-opening maṅgala ślokas (before verse 1's commentary) and internal
  quoted verse numbers (whose number is ``<=`` the previous verse or out of sequence) as well as
  colophon verse numbers (``>= colophon_start``).
  """
  limit = colophon_start if colophon_start is not None else len(chapter_text)
  candidates: List[Tuple[int, int, List[int], int]] = []  # (start, end, nums, primary_v)
  for m in _POTHI_VERSE_END_RE.finditer(chapter_text, 0, limit):
    nums = extract_verse_nums_from_dev(m.group(0))
    if not nums:
      continue
    primary = max(nums)
    if 1 <= primary <= max_verse + 5:
      # Ignore ॥N॥ immediately inside quoted prose like `...इति श्रुतेः`? Only keep if plausible
      candidates.append((m.start(), m.end(), nums, primary))

  if not candidates:
    return []

  # Weighted LIS on primary_v (strictly increasing) with small preference for later position on verse 1
  # (so chapter-opening maṅgala ślokas numbered ॥१॥ ॥२॥ ॥३॥ ॥४॥ before the true verse 1 prose
  # don't steal the start of the sequence — wait: check if candidate ends commentary prose vs verse!)
  # Heuristic: a genuine commentary verse-end has commentary prose cues or length >= 30 chars,
  # whereas a maṅgala śloka at the very start of the chapter repeats ॥१॥..॥४॥ before resetting to ॥१॥!
  # Standard DP with tie-break preferring LAST occurrence of any repeated verse number in a run:
  K = len(candidates)
  dp = [0.0] * K
  parent = [-1] * K
  for i in range(K):
    st_i, en_i, nums_i, v_i = candidates[i]
    # Small bonus if text preceding this marker has prose commentary markers (not just pure verse)
    ctx_before = chapter_text[max(0, st_i - 90) : st_i]
    prose_bonus = 0.25 if re.search(r"इत्यन्वयः|इत्यर्थः|इति\s*(?:भावः|शेषः|अर्थः)|आह\s*[—–\-]|इति\s*[।॥]|इति$", ctx_before) else 0.0
    # Slight preference for later start on v == 1 so introductory mangala ॥1॥..॥4॥ don't beat real ॥1॥
    w_i = 1.0 + prose_bonus + (0.0001 * i if v_i == 1 else 0.0)
    dp[i] = w_i
    for j in range(i - 1, -1, -1):
      v_j = candidates[j][3]
      if v_j < v_i:
        # Penalize huge backward/forward jumps slightly less than missing a real verse
        cand_val = dp[j] + w_i
        if cand_val > dp[i]:
          dp[i] = cand_val
          parent[i] = j

  best_i = max(range(K), key=lambda idx: (dp[idx], idx))
  chosen: List[Tuple[int, int, List[int]]] = []
  cur = best_i
  while cur != -1:
    st_c, en_c, nums_c, _ = candidates[cur]
    chosen.append((st_c, en_c, nums_c))
    cur = parent[cur]
  chosen.reverse()
  return chosen


def parse_pothi_commentary_chapters(
  raw_markdown: str,
  host_clusters_by_chapter: Dict[int, Sequence[HostCluster]],
  chapter_order: Sequence[int],
  *,
  author: str,
  colophon_re: re.Pattern,
  comm_cue_re: re.Pattern,
  source_label: str = "POTHI",
  skip_hr_bottom_band: bool = True,
) -> Dict[int, List[CommentaryItem]]:
  """Parse a pothi-OCR commentary Markdown file (with embedded bold/unbolded mūla boxes) into per-chapter items.

  Pipeline:
  1. Build a 4-gram inverted index over all ``host_clusters_by_chapter`` to classify and strip
     embedded pothi mūla boxes (whether bold or unbolded), metadata, tables, and optional
     horizontal-rule bottom-margin extracts.
  2. Collect ``[^N]:`` footnote definitions with paragraph positions for nearest-position inlining.
  3. Rejoin hyphenated and mid-sentence breaks across removed mūla boxes.
  4. Split the reconstructed commentary stream into chapters on ``colophon_re`` (mapping 1-to-1
     to ``chapter_order``) and within each chapter split along monotonically increasing ``॥ N ॥``
     verse boundaries, attaching nearest-position footnotes near-use.
  """
  _, body = strip_frontmatter(raw_markdown)

  inv: Dict[str, List[int]] = defaultdict(list)
  mula_4gs: List[frozenset[str]] = []
  for ch in chapter_order:
    for cl in host_clusters_by_chapter.get(ch, ()):
      idx = len(mula_4gs)
      mula_4gs.append(cl.mula_4g)
      for g in cl.mula_4g:
        inv[g].append(idx)
  max_df = max(25, int(0.05 * max(1, len(mula_4gs))))

  def _seg_best_cont(seg: str) -> float:
    slp = norm_dev_to_slp1(seg)
    if len(slp) < 12:
      return 0.0
    g4 = make_4grams(slp)
    counts: Dict[int, int] = defaultdict(int)
    for g in g4:
      ps = inv.get(g)
      if ps and len(ps) <= max_df:
        for idx in ps:
          counts[idx] += 1
    if not counts:
      return 0.0
    best_idx = max(counts, key=counts.__getitem__)
    c4 = mula_4gs[best_idx]
    return len(g4 & c4) / len(g4) if g4 else 0.0

  paras = [p.strip() for p in re.split(r"\n\s*\n+", body) if p.strip()]
  fn_defs_by_id: Dict[str, List[Tuple[int, str]]] = defaultdict(list)
  comm_chunks: List[Tuple[int, str, bool]] = []
  skip_next_hr = False
  was_interrupted = False

  for i, p in enumerate(paras):
    m_fn = re.match(r"^\[\^([^\]]+)\]:\s*(.*)$", p, re.S)
    if m_fn:
      fn_defs_by_id[m_fn.group(1).strip()].append((i, m_fn.group(2).strip()))
      continue
    if re.fullmatch(r"[—–\-_=]{4,}", p):
      if skip_hr_bottom_band:
        skip_next_hr = True
      was_interrupted = True
      continue
    if skip_next_hr:
      skip_next_hr = False
      continue
    if (
      p.startswith("|")
      or p.startswith("<MISSING_FIG")
      or p.startswith("[[")
      or p in ("\\[", "\\]", "[TABLE]", "\\", "॥ छ॥", "॥छ॥", "॥पूर्वार्ध समाप्तिमगमत्॥", "॥ इति द्वादशस्कन्ध समाप्तः॥")
      or re.match(r"^द्वादशस्कंध\s*-", p)
    ):
      was_interrupted = True
      continue
    if _POTHI_SPEAKER_ONLY_RE.match(p):
      was_interrupted = True
      continue

    segs = [s.strip() for s in regex.split(r"(?<=॥\s*[०-९0-9]+\s*॥)", p) if s.strip()]
    non_col = [s for s in segs if not re.match(r"^[।॥\s\*]*इति\s+श्री(?:मद्भा|भागवते)", s)]
    if not non_col:
      was_interrupted = True
      continue

    is_bold = p.startswith("**") and p.endswith("**")
    has_cue = bool(comm_cue_re.search(p))
    slp_len = len(norm_dev_to_slp1(p))
    scores = [_seg_best_cont(s) for s in non_col]
    w_avg = sum(sc * len(s) for sc, s in zip(scores, non_col)) / max(1, sum(len(s) for s in non_col))
    is_mula = (
      (is_bold and w_avg >= 0.35 and not has_cue)
      or (slp_len >= 22 and w_avg >= 0.50 and not has_cue)
      or (slp_len >= 40 and w_avg >= 0.45 and not has_cue and bool(re.search(r"॥\s*[०-९0-9]+\s*॥\s*$", p)))
    )
    if is_mula:
      was_interrupted = True
      continue

    comm_chunks.append((i, p, was_interrupted))
    was_interrupted = False

  # Rejoin broken commentary paragraphs across removed mūla boxes, keeping track of source para_idx
  merged_parts: List[Tuple[int, str]] = []
  for pidx, text, interrupted in comm_chunks:
    if not merged_parts:
      merged_parts.append((pidx, text))
      continue
    prev_pidx, prev = merged_parts[-1]
    if prev.endswith("-") and not prev.endswith("—") and not prev.endswith(" -"):
      merged_parts[-1] = (prev_pidx, prev[:-1] + text)
    elif interrupted and not re.search(r"(?:॥\s*[०-९0-9]+\s*॥|॥|।|:)\s*$", prev):
      merged_parts[-1] = (prev_pidx, prev + " " + text)
    elif re.search(r"इति\s*श्रीवल्लभ[^\n]*$", prev) and "बालप्रबोधिनी" not in prev[-120:]:
      merged_parts[-1] = (prev_pidx, prev + " " + text)
    else:
      merged_parts.append((pidx, text))

  # Concatenate with char-offset -> para_idx map for nearest-position footnote resolution
  full_pieces: List[str] = []
  char_to_pidx: List[Tuple[int, int]] = []
  pos = 0
  for pidx, txt_part in merged_parts:
    if full_pieces:
      full_pieces.append("\n\n")
      pos += 2
    char_to_pidx.append((pos, pidx))
    full_pieces.append(txt_part)
    pos += len(txt_part)
  full_stream = "".join(full_pieces)

  def _pidx_at_char(char_pos: int) -> int:
    lo, hi = 0, len(char_to_pidx) - 1
    ans = char_to_pidx[0][1] if char_to_pidx else 0
    while lo <= hi:
      mid = (lo + hi) // 2
      if char_to_pidx[mid][0] <= char_pos:
        ans = char_to_pidx[mid][1]
        lo = mid + 1
      else:
        hi = mid - 1
    return ans

  def _resolve_nearest_fns(chunk_txt: str, char_pos: int) -> str:
    refs = _VD_FN_REF_RE.findall(chunk_txt)
    if not refs:
      return chunk_txt
    ref_pidx = _pidx_at_char(char_pos)
    local_fns: Dict[str, str] = {}
    for fid in dict.fromkeys(refs):
      cands = fn_defs_by_id.get(fid)
      if not cands:
        continue
      # Prefer nearest definition at or after ref_pidx (within 25 paras), else closest overall
      after = [c for c in cands if c[0] >= ref_pidx]
      best = min(after, key=lambda c: c[0] - ref_pidx) if after and (after[0][0] - ref_pidx <= 30) else min(cands, key=lambda c: abs(c[0] - ref_pidx))
      local_fns[fid] = best[1]
    if not local_fns:
      return chunk_txt
    return inline_footnotes_for_block(chunk_txt + "\n", local_fns).strip()

  # Split full_stream into chapters on colophon_re
  col_matches = list(colophon_re.finditer(full_stream))
  items_by_ch: Dict[int, List[CommentaryItem]] = {}
  if len(col_matches) != len(chapter_order):
    raise ValueError(
      f"Expected {len(chapter_order)} chapter colophons in pothi file, found {len(col_matches)}"
    )

  prev_end = 0
  for ch_idx, (ch_num, col_m) in enumerate(zip(chapter_order, col_matches)):
    # On the final chapter, extend to end of stream so closing benediction verses are preserved
    ch_end = len(full_stream) if ch_idx == len(chapter_order) - 1 else col_m.end()
    ch_raw = full_stream[prev_end:ch_end].strip()
    ch_base_pos = prev_end + (len(full_stream[prev_end:ch_end]) - len(full_stream[prev_end:ch_end].lstrip()))
    # Strip leading printer ornaments `॥छ॥` left after previous chapter's colophon
    lead_m = re.match(r"^(?:[।॥\s]*छ[।॥\s]*)+", ch_raw)
    if lead_m:
      ch_base_pos += lead_m.end()
      ch_raw = ch_raw[lead_m.end() :].strip()
    prev_end = col_m.end()

    # Locate colophon inside ch_raw so monotonic verse splitter ignores colophon's ॥१॥२॥३॥
    rel_col_start = col_m.start() - ch_base_pos
    if rel_col_start < 0 or rel_col_start > len(ch_raw):
      rel_col_start = len(ch_raw)
    col_tail = ch_raw[rel_col_start:].strip()
    ch_clusters = host_clusters_by_chapter.get(ch_num, ())
    max_v = max((max(cl.verse_nums) for cl in ch_clusters if cl.verse_nums), default=len(ch_clusters))

    splits = _select_monotonic_verse_splits(ch_raw, max_v, colophon_start=rel_col_start)
    ch_items: List[CommentaryItem] = []
    if not splits:
      cleaned = _resolve_nearest_fns(ch_raw, ch_base_pos)
      if cleaned:
        ch_items.append(
          CommentaryItem(
            author=author,
            text=cleaned,
            source=source_label,
            trailing_nums=[1],
            pratika_slp1=extract_pratika_slp1(cleaned),
          )
        )
    else:
      seg_start = 0
      for k, (st_m, en_m, vnums) in enumerate(splits):
        seg_txt = ch_raw[seg_start:en_m].strip()
        seg_char_pos = ch_base_pos + seg_start
        seg_start = en_m
        # Append any remaining prose + chapter colophon to the last verse item
        if k == len(splits) - 1:
          rem = ch_raw[en_m:rel_col_start].strip()
          tail_parts = [p for p in (seg_txt, rem, col_tail) if p]
          seg_txt = "\n\n".join(tail_parts)
        seg_txt = _resolve_nearest_fns(seg_txt, seg_char_pos)
        if seg_txt:
          ch_items.append(
            CommentaryItem(
              author=author,
              text=seg_txt,
              source=source_label,
              preceding_mula_nums=list(vnums),
              trailing_nums=list(vnums),
              pratika_slp1=extract_pratika_slp1(seg_txt),
            )
          )
    items_by_ch[ch_num] = ch_items

  return items_by_ch


_STANDALONE_SPEAKER_LINE_RE = re.compile(
  r"^(?:श्री\s*)?(?:शुक|सूत|ऋषय|मुनय|राज|बादरायणि|भगवान्|श्रीभगवान्|मैत्रेय|विदुर|उद्धव|नारद|ब्रह्म|बलि|प्रह्लाद|व्यास|युधिष्ठिर|अर्जुन|भीम|कृष्ण|बलराम|देव|गोप्य|ब्राह्मण|पितर|देवा|पत्नी|रुक्मिणी|सत्या|इन्द्र)[^\n।॥]{0,35}(?:उवाच|ोवाच|नुवाच|रुवाच|ऊचुः|आह|प्राह)\s*[—–\-:।॥]*$"
)


def _unbold_outer_line(line: str) -> str:
  s = line.strip()
  if s.startswith("**") and s.endswith("**") and s.count("**") == 2 and len(s) > 4:
    return s[2:-2].strip()
  return s


def render_standalone_commentary_chapter(
  title: str,
  verse_groups: Sequence[DetailsMulaVerseGroup],
  *,
  subgroup_title: str = "माध्व-टीकाः",
  upstream_url: Optional[str] = None,
  chapter_label: Optional[str] = None,
  author_order: Optional[Sequence[str]] = None,
) -> str:
  """Render an extra-recension chapter as a standalone ``sarva-prastutiH`` Markdown file.

  Useful when a commentary recension (e.g. Vijayadhvaja's Southern Bhāgavatam recension)
  contains entire chapters absent from the host recension so they are preserved intact
  rather than sprayed across unrelated chapters.
  """
  author_rank = {a: idx for idx, a in enumerate(author_order or ())}
  fm_lines = ["+++", f'title = "{title}"']
  if upstream_url:
    fm_lines.append(f'upstream_url = "{upstream_url}"')
  fm_lines.append("+++")
  out_parts: List[str] = ["\n".join(fm_lines)]
  if chapter_label:
    out_parts.append(chapter_label.strip())

  for vg in verse_groups:
    raw_lines = [_unbold_outer_line(ln) for ln in (vg.mula_raw or "").splitlines() if ln.strip()]
    speaker_lines: List[str] = []
    verse_lines: List[str] = []
    for ln in raw_lines:
      if not verse_lines and _STANDALONE_SPEAKER_LINE_RE.match(ln):
        speaker_lines.append(ln.rstrip("—–-: ").strip())
      else:
        verse_lines.append(ln)
    if speaker_lines:
      out_parts.append(format_detail("मूलम् (वचनम्)", "\n".join(speaker_lines), open_attr=True))
    verse_body = "  \n".join(verse_lines) if verse_lines else "  \n".join(raw_lines)
    if not verse_body.strip():
      continue
    out_parts.append(format_detail("विश्वास-प्रस्तुतिः", verse_body, open_attr=True))

    inner_blocks: List[str] = [format_detail("मूलम्", verse_body)]
    if vg.commentaries:
      by_auth: Dict[str, List[str]] = defaultdict(list)
      for auth, ctext in vg.commentaries:
        if ctext.strip():
          by_auth[auth].append(ctext.strip())
      ordered_auths = sorted(by_auth.keys(), key=lambda a: (author_rank.get(a, 999), a))
      comm_blocks = [
        format_detail(auth, "\n\n".join(by_auth[auth]))
        for auth in ordered_auths
        if by_auth[auth]
      ]
      if comm_blocks:
        inner_blocks.append(format_detail(subgroup_title, "\n\n".join(comm_blocks)))
    out_parts.append(format_detail("सर्वाष् टीकाः", "\n\n".join(inner_blocks)))

  rendered = "\n\n".join(out_parts) + "\n"
  assert has_balanced_details(rendered), "Unbalanced <details> tags in render_standalone_commentary_chapter!"
  return rendered
