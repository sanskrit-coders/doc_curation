"""Helpers for resolving Vedic mantras in sūtra/paddhati Markdown to canonical ``js_include`` blocks."""
from __future__ import annotations

from collections.abc import Sequence
import dataclasses
import functools
import pathlib
import re

from curation_utils import file_helper
from doc_curation.md.content_processor import section_helper
from doc_curation.md.content_processor.commentary import helper as commentary_helper
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.include import seeker, transformer
from doc_curation.sanskrit.accent import us_converter
from doc_curation.sanskrit.accent.samhita_splitter import strip_vedic_accents
from indic_transliteration import sanscript

_DEV_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")
_SU_CITE_RE = re.compile(r"\(\s*(?:सू|ऋ|य|तै|आ|बौ|वैख)[^)]*\)")
_SUG_OLD_RE = re.compile(r"\[\[([^\]|]*)\|([^\]]*)\]\]")
_GLOSS_RE = re.compile(r"\+\+\+.*?\+\+\+", flags=re.S)
_TAG_RE = re.compile(r"<[^>]+>")
_NON_SLP1_WORD_RE = re.compile(r"[^a-zA-Z'~]+")
_ABBREV_SPLIT_RE = re.compile(r"[॰\+]+|\.{2,}")
_FORBIDDEN_SEGMENT_RE = re.compile(r"(?:^|/)(?:mUlam|private|bhaTTa-bhAskara-bhAShyam|paippalAdam|vedAH_sAma)(?:/|$)")
_KATHAKA_SEGMENT_RE = re.compile(r"(?:^|/)kAThakam(?:/|$)")
_TAITT_KATHAKA_SEGMENT_RE = re.compile(r"(?:^|/)taittirIyam/sArasvata-vibhAgaH/kAThakam(?:/|$)")
_APASTAMBA_MANTRADI_RE = re.compile(r"(?:^|/)taittirIyam/sUtram/ApastambaH/gRhyam/paddhatiH/mantrAdi(?:/|$)")
_NUMBERED_VP_TITLE_RE = re.compile(
  r"^(विश्वास-प्रस्तुतिः(?:\s*-\s*(?:यजुः|ऋक्|ब्राह्मणम्))?\s*-\s*)([०-९0-9]+(?:\.[०-९0-9]+)?)(?:\s|$)"
)
_VOLATILE_VP_SUFFIX_RE = re.compile(
  r"(?:\s*\((?:यन्त्र-स्वरः|[०-९0-9]+/[०-९0-9]+\s+व्यत्यस्त-स्वराः)\))+\s*$"
)
_JS_REGEX_META_RE = re.compile(r"([.^$*+?{}\[\]\\|()])")


def is_forbidden_canonical_target(file_path: str | pathlib.Path) -> bool:
  """Return True for raw, private, paddhati, or unsupported-śākhā paths.

  Specifically rejects Caraka-Kāṭhaka (``kAThakam/`` and ``kaTha-kapiShTalAH``) while
  allowing Taittirīya's own Sārasvata-vibhāga Kāṭhaka section
  (``taittirIyam/sArasvata-vibhAgaH/kAThakam/``), and rejects ``paddhatiH/`` outside
  Āpastamba's canonical ``mantrAdi/`` mantra index.
  """
  norm = str(file_path or "").replace("\\", "/").strip()
  if not norm:
    return True
  if _FORBIDDEN_SEGMENT_RE.search(norm):
    return True
  if re.search(r"(?:^|/)paddhatiH(?:/|$)", norm) and not _APASTAMBA_MANTRADI_RE.search(norm):
    return True
  if (_KATHAKA_SEGMENT_RE.search(norm) and not _TAITT_KATHAKA_SEGMENT_RE.search(norm)) or "kaTha-kapiShTalAH" in norm:
    return True
  return False


def is_taittiriya_or_shakala_target(file_path: str | pathlib.Path) -> bool:
  """Return True if ``file_path`` is an allowed Taittirīya or Śākala-RV canonical target."""
  if is_forbidden_canonical_target(file_path):
    return False
  norm = str(file_path).replace("\\", "/").strip()
  if re.search(r"(?:^|/)sUtram(?:/|$)", norm) and "taittirIyam/sUtram/" not in norm:
    return False
  return (
    "taittirIyam/" in norm
    or "vedAH_Rk/static/shAkalam/" in norm
    or "vedAH_Rk/content/shAkalam/khilam/" in norm
  )


def _escape_js_regex_literal(text: str) -> str:
  """Escape only true regex metacharacters so patterns work in JS ``new RegExp(..., 'us')`` too."""
  return _JS_REGEX_META_RE.sub(r"\\\1", text)


def _strip_volatile_vp_suffix(title: str) -> str:
  """Remove mutable svara-audit/machine-accent suffixes such as ``(13/23 व्यत्यस्त-स्वराः)``."""
  return _VOLATILE_VP_SUFFIX_RE.sub("", title or "").strip()


def make_details_pattern(
  titles: Sequence[str],
  all_summary_titles: Sequence[str],
) -> str:
  """Build an unambiguous JS/Python-compatible ``detailsPattern`` matching ``titles``.

  Prefers the minimal stable identifier (verse/ordinal prefix or volatile-tag-stripped
  base + ``.*``) so future svara fixes altering ``(N/P व्यत्यस्त-स्वराः)`` or
  ``(यन्त्र-स्वरः)`` do not break includes, and avoids Python ``re.escape`` identity
  escapes (``\\-``, ``\\ ``) or non-ASCII ``\\b`` that fail in browser JS ``/us`` mode.
  """
  unique_titles = list(dict.fromkeys(titles))
  if not unique_titles:
    raise ValueError("titles must be non-empty")

  target_set = set(unique_titles)

  def _matches_exactly(pat: str) -> bool:
    compiled = re.compile(pat, flags=re.DOTALL)
    hits = [t for t in all_summary_titles if compiled.search(t)]
    return len(hits) == len(unique_titles) and set(hits) == target_set

  prefixes_nums: list[tuple[str, str]] = []
  for title in unique_titles:
    m = _NUMBERED_VP_TITLE_RE.match(title)
    if not m:
      prefixes_nums = []
      break
    prefixes_nums.append((m.group(1), m.group(2)))
  if prefixes_nums:
    prefixes = {p for p, _ in prefixes_nums}
    nums = [n for _, n in prefixes_nums]
    if len(prefixes) == 1 and len(set(nums)) == len(nums):
      prefix = _escape_js_regex_literal(next(iter(prefixes)))
      if len(nums) == 1:
        alt = _escape_js_regex_literal(nums[0])
      else:
        alt = "(?:" + "|".join(_escape_js_regex_literal(n) for n in nums) + ")"
      pat = rf"^{prefix}{alt}(?:\s|$).*"
      if _matches_exactly(pat):
        return pat

  if len(unique_titles) == 1:
    title = unique_titles[0]
    base = _strip_volatile_vp_suffix(title)
    if base:
      esc_base = _escape_js_regex_literal(base)
      for cand in (rf"^{esc_base}(?:\s|$).*", rf"^{esc_base}.*"):
        if _matches_exactly(cand):
          return cand
    escaped = _escape_js_regex_literal(title)
    if _matches_exactly(escaped):
      return escaped
    return f"^{escaped}$"

  inner_parts: list[str] = []
  for title in unique_titles:
    single = make_details_pattern([title], all_summary_titles)
    if single.startswith("^") and single.endswith("$"):
      inner_parts.append(single[1:-1])
    elif single.startswith("^"):
      inner_parts.append(single[1:])
    else:
      inner_parts.append(rf".*{single}.*")
  combined = "^(?:" + "|".join(inner_parts) + ")$"
  if _matches_exactly(combined):
    return combined

  return "^(?:" + "|".join(_escape_js_regex_literal(t) for t in unique_titles) + ")$"


@dataclasses.dataclass(frozen=True)
class CoverageReport:
  """SLP1 content-word coverage summary comparing a raw mantra against candidate included text."""

  coverage: float
  matched_words: int
  total_words: int
  missing_words: tuple[str, ...]
  used_abbrev_mode: bool = False


@functools.lru_cache(maxsize=8192)
def _to_slp1_words_tuple(text: str, use_new_reading: bool = True) -> tuple[str, ...]:
  """Cached worker turning Sanskrit/Vedic Devanāgarī text into accent-free SLP1 tokens."""
  cleaned = _SUG_OLD_RE.sub(lambda m: m.group(2) if use_new_reading else m.group(1), text or "")
  cleaned = _GLOSS_RE.sub(" ", cleaned)
  cleaned = _SU_CITE_RE.sub(" ", cleaned)
  cleaned = _TAG_RE.sub(" ", cleaned)
  cleaned = strip_vedic_accents(cleaned)
  cleaned = sanscript.SCHEMES[sanscript.DEVANAGARI].remove_svaras(cleaned)
  cleaned = cleaned.replace("ᳵ", "ः").replace("ᳶ", "ः")
  cleaned = re.sub(r"[\u1CD0-\u1CF4\u1CF7-\u1CFF\u0951-\u0954\uA8E0-\uA8FF\u093C]+", "", cleaned)
  cleaned = re.sub(r"\([^)]*\)", " ", cleaned)
  slp = sanscript.transliterate(cleaned, sanscript.DEVANAGARI, sanscript.SLP1)
  slp = slp.replace("M", "m")
  words = []
  for tok in _NON_SLP1_WORD_RE.split(slp):
    tok = tok.strip("'")
    if tok:
      words.append(tok)
  return tuple(words)


def to_slp1_words(text: str, *, use_new_reading: bool = True) -> list[str]:
  """Convert Sanskrit/Vedic Devanāgarī text into accent-free SLP1 word tokens."""
  return list(_to_slp1_words_tuple(text, use_new_reading))


def audit_slp1_mantra_coverage(
  raw_mantra: str,
  included_text: str,
  *,
  min_word_len: int = 2,
  ignore_pranava: bool = True,
) -> CoverageReport:
  """Measure SLP1 content-word coverage of ``raw_mantra`` inside ``included_text``.

  When ``raw_mantra`` contains pratīka abbreviation markers (``॰`` or ``+``), only the
  opening and closing pratīka fragments are checked against the candidate text.
  Allows sandhi-merged matches in the joined SLP1 character stream (e.g. anusvāra/visarga
  sandhi across word boundaries), truncations immediately preceding ``॰``, and optionally
  ignores liturgical praṇava (``ओम्``/``ॐ``).
  """
  abbreviated = bool(_ABBREV_SPLIT_RE.search(raw_mantra or ""))
  query_items: list[tuple[str, bool]] = []
  if abbreviated:
    parts = [p.strip() for p in _ABBREV_SPLIT_RE.split(raw_mantra or "") if p.strip()]
    for part_idx, part in enumerate(parts):
      ws = [w for w in to_slp1_words(part) if len(w) >= min_word_len]
      for wi, w in enumerate(ws):
        query_items.append((w, wi == len(ws) - 1 and part_idx < len(parts) - 1))
  else:
    for w in to_slp1_words(raw_mantra):
      if len(w) >= min_word_len:
        query_items.append((w, False))
  if ignore_pranava:
    query_items = [(w, b) for w, b in query_items if w not in ("om", "oM")]

  if not query_items:
    return CoverageReport(coverage=1.0, matched_words=0, total_words=0, missing_words=(), used_abbrev_mode=abbreviated)

  tgt_words = to_slp1_words(included_text)
  tgt_set = set(tgt_words)

  def _fold_sandhi_stream(s: str) -> str:
    s = s.replace("'", "").replace("~", "M").replace("M", "m")
    s = re.sub(r"H([sSz])", r"\1\1", s)
    s = re.sub(r"[mnNR](?=[kgcjtdpb])", "m", s)
    return s

  tgt_joined = _fold_sandhi_stream("".join(tgt_words))

  def _norm_sandhi(w: str) -> str:
    w = _fold_sandhi_stream(w)
    return w[:-1] if len(w) > 3 and w[-1] in ("H", "m", "n") else w

  missing: list[str] = []
  matched = 0
  for w, is_abbrev_boundary in query_items:
    w_fold = _fold_sandhi_stream(w)
    if ignore_pranava and w_fold == "svAhA":
      continue
    stem = _norm_sandhi(w)
    trunc = w_fold[:-1] if (is_abbrev_boundary and len(w_fold) >= 4) else ""
    if (
      w in tgt_set
      or w_fold in tgt_joined
      or (len(stem) >= 3 and stem in tgt_joined)
      or (len(trunc) >= 3 and trunc in tgt_joined)
    ):
      matched += 1
    else:
      missing.append(w)

  denom = matched + len(missing)
  cov = matched / denom if denom else 1.0
  return CoverageReport(
    coverage=cov,
    matched_words=matched,
    total_words=denom,
    missing_words=tuple(missing),
    used_abbrev_mode=abbreviated,
  )


def _infer_include_level(text: str, pos: int, *, default: str = "4") -> str:
  hs = section_helper.find_headings(text[:pos], min_level=2, max_level=2, skip_frontmatter=False)
  sec_start = hs[-1].start if hs else 0
  lvls_sec = [b.h1_level for b in seeker.parse_js_includes(text[sec_start:pos], recursive=True) if b.h1_level and b.h1_level.isdigit()]
  if lvls_sec:
    return lvls_sec[-1]
  lvls_all = [b.h1_level for b in seeker.parse_js_includes(text, recursive=True) if b.h1_level and b.h1_level.isdigit()]
  return lvls_all[-1] if lvls_all else default


def extract_rk_vps_to_static(
  canon_file_path: str | pathlib.Path,
  rk_inline_indices: set[int] | list[int] | tuple[int, ...],
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  dry_run: bool = False,
) -> dict:
  """Extract referenced inline ``विश्वास-प्रस्तुतिः - ऋक्`` blocks from a canonical file to static files.

  Uses :func:`doc_curation.md.content_processor.commentary.helper.iter_prastuti_sequence`
  for top-level VP & ``EXT_VP`` enumeration so ``01``..``NN`` naming respects pre-existing
  extracted includes. Preserves ``<details>``/``<div>`` tag balance and writes paired
  ``vishvAsa-prastutiH`` / ``sarvASh_TIkAH`` static files for ``sArasvata-vibhAgaH``
  canonical pages.
  """
  canon_p = pathlib.Path(canon_file_path)
  orig_text = canon_p.read_text(encoding="utf-8")
  canon_str = str(canon_p)
  if "/sArasvata-vibhAgaH/" not in canon_str or "/sarva-prastutiH/" not in canon_str:
    raise ValueError(f"Unsupported canonical path layout for Stage 1A extraction: {canon_p}")

  repo_root = pathlib.Path(hugo_base_dir) / "vedAH_yajuH"
  rel = canon_str.split("/sArasvata-vibhAgaH/", 1)[1]
  part0, rest = rel.split("/sarva-prastutiH/", 1)
  stem = rest[:-3] if rest.endswith(".md") else rest

  static_vp_dir = repo_root / f"static/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/vishvAsa-prastutiH/{stem}"
  static_st_dir = repo_root / f"static/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/sarvASh_TIkAH/{stem}"
  vp_url_dir = f"/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/vishvAsa-prastutiH/{stem}"
  st_url_dir = f"/vedAH_yajuH/taittirIyam/sArasvata-vibhAgaH/{part0}/Rk/sarvASh_TIkAH/{stem}"
  own_st_prefix = st_url_dir + "/"

  items = commentary_helper.iter_prastuti_sequence(orig_text)
  inline_items = [it for it in items if it.kind == "INLINE_VP"]
  target_set = set(rk_inline_indices)

  edits: list[tuple[int, int, str, dict]] = []
  seen_fnames: set[str] = set()

  for orig_idx in sorted(target_set):
    if orig_idx < 0 or orig_idx >= len(inline_items):
      raise IndexError(f"inline_idx {orig_idx} out of range (len={len(inline_items)}) in {canon_p}")
    item = inline_items[orig_idx]
    if "ऋक्" not in item.title:
      raise ValueError(f"Expected 'ऋक्' in summary for {canon_p}:{orig_idx}, got {item.title!r}")

    tot_ord = item.top_idx + 1
    vp_body = item.body
    incipit = commentary_helper.extract_prastuti_incipit(
      vp_body, num_words=3, target_title_length=22, strip_svaras=True
    )
    slug_src = incipit.replace("ᳶ", "ः").replace("ᳵ", "ः")
    slug = file_helper.get_storage_name(slug_src, source_script=sanscript.DEVANAGARI)
    if not slug or len(slug) < 2:
      raise ValueError(f"Failed to compute Devanagari slug for {canon_p}:{orig_idx}: {incipit!r}")

    j = item.end
    while j < len(orig_text) and orig_text[j] in " \t\r\n":
      j += 1

    st_kind = "NONE"
    st_url = None
    st_body = ""
    st_end = None
    st_lvl = None

    if orig_text.startswith("<details", j):
      inline_blocks = details_common.parse_details(
        orig_text[j:], skip_js_includes=False, recursive=False, require_summary=True
      )
      if inline_blocks and inline_blocks[0].start == 0:
        if "सर्वाष् टीकाः" in inline_blocks[0].title:
          st_kind = "INLINE_ST"
          st_end = j + inline_blocks[0].end
          st_body = inline_blocks[0].body
      else:
        sum_end = orig_text.find("</summary>", j, j + 200)
        if sum_end != -1 and "सर्वाष् टीकाः" in orig_text[j:sum_end]:
          raise ValueError(f"Unclosed ST details at {canon_p}:{orig_idx}")
    elif orig_text.startswith("<div", j):
      inc_blocks = seeker.parse_js_includes(orig_text[j:], recursive=False)
      if inc_blocks and inc_blocks[0].start == 0 and "सर्वाष् टीकाः" in inc_blocks[0].open_tag:
        st_kind = "EXISTING_INC"
        st_url = inc_blocks[0].url or None
        st_lvl = inc_blocks[0].h1_level if (inc_blocks[0].h1_level and inc_blocks[0].h1_level.isdigit()) else None

    if st_kind == "NONE":
      raise RuntimeError(f"Missing paired सर्वाष् टीकाः block/include after Rk VP {canon_p}:{orig_idx}")

    fname = st_url[len(own_st_prefix) :] if (st_kind == "EXISTING_INC" and st_url and st_url.startswith(own_st_prefix)) else f"{tot_ord:02d}_{slug}.md"
    if "/" in fname or fname in seen_fnames:
      raise ValueError(f"Invalid or duplicate static filename {fname!r} in {canon_p}")
    seen_fnames.add(fname)

    dev_num = f"{tot_ord:02d}".translate(_DEV_DIGITS)
    fm_title = f"{dev_num} {incipit}".strip()
    lvl = st_lvl or _infer_include_level(orig_text, item.start)

    vp_target_path = static_vp_dir / fname
    vp_url = f"{vp_url_dir}/{fname}"
    if vp_target_path.exists():
      raise FileExistsError(f"VP static file already exists: {vp_target_path}")
    vp_file_content = f'+++\ntitle = "{fm_title}"\nunicode_script = "devanagari"\n+++\n\n{vp_body}\n'

    st_target_path = None
    st_file_content = None
    out_st_url = st_url
    if st_kind == "INLINE_ST":
      st_target_path = static_st_dir / fname
      out_st_url = f"{st_url_dir}/{fname}"
      if st_target_path.exists():
        raise FileExistsError(f"ST static file already exists: {st_target_path}")
      st_file_content = f'+++\ntitle = "{fm_title}"\nunicode_script = "devanagari"\n+++\n\n{st_body}\n'
      rep_end = st_end
      replacement = (
        f'<div class="js_include" newlevelforh1="{lvl}" title="विश्वास-प्रस्तुतिः" unfilled url="{vp_url}">\n'
        f"</div>\n\n"
        f'<div class="js_include collapsed" newlevelforh1="{lvl}" title="सर्वाष् टीकाः" unfilled url="{out_st_url}">\n'
        f"</div>"
      )
    else:
      rep_end = item.end
      replacement = (
        f'<div class="js_include" newlevelforh1="{lvl}" title="विश्वास-प्रस्तुतिः" unfilled url="{vp_url}">\n'
        f"</div>"
      )

    edits.append(
      (
        item.start,
        rep_end,
        replacement,
        {
          "orig_idx": orig_idx,
          "tot_ord": tot_ord,
          "fname": fname,
          "fm_title": fm_title,
          "lvl": lvl,
          "vp_url": vp_url,
          "st_url": out_st_url,
          "st_kind": st_kind,
          "vp_target_path": vp_target_path,
          "vp_file_content": vp_file_content,
          "st_target_path": st_target_path,
          "st_file_content": st_file_content,
        },
      )
    )

  new_text = orig_text
  for s_pos, e_pos, rep, _ in sorted(edits, key=lambda x: x[0], reverse=True):
    new_text = new_text[:s_pos] + rep + new_text[e_pos:]

  issue = seeker.check_tag_balance(new_text, file_path=canon_str)
  if issue is not None:
    raise ValueError(f"Tag balance error after Stage 1A extraction in {canon_p}: {issue}")

  kept_orig_top = [it.inline_idx for it in inline_items if it.inline_idx not in target_set]
  new_inline = [it for it in commentary_helper.iter_prastuti_sequence(new_text) if it.kind == "INLINE_VP"]
  if len(kept_orig_top) != len(new_inline):
    raise AssertionError(f"Post-extraction inline VP count mismatch in {canon_p}: {len(kept_orig_top)} != {len(new_inline)}")

  if not dry_run:
    for _, _, _, meta in edits:
      meta["vp_target_path"].parent.mkdir(parents=True, exist_ok=True)
      meta["vp_target_path"].write_text(meta["vp_file_content"], encoding="utf-8")
      if meta["st_target_path"] is not None:
        meta["st_target_path"].parent.mkdir(parents=True, exist_ok=True)
        meta["st_target_path"].write_text(meta["st_file_content"], encoding="utf-8")
    canon_p.write_text(new_text, encoding="utf-8")

  return {
    "canon_path": canon_str,
    "extracted": {
      meta["orig_idx"]: {
        "vp_url": meta["vp_url"],
        "st_url": meta["st_url"],
        "fname": meta["fname"],
        "fm_title": meta["fm_title"],
        "tot_ord": meta["tot_ord"],
        "lvl": meta["lvl"],
      }
      for _, _, _, meta in edits
    },
    "orig_idx_to_new_top_idx": {oi: ni for ni, oi in enumerate(kept_orig_top)},
  }


_JS_BAD_ESCAPE_RE = re.compile(r"\\[- ,:;!@/#~]")
_NON_ASCII_WORD_BOUNDARY_RE = re.compile(r"[^\x00-\x7f]\\b|\\b[^\x00-\x7f]")
_ESCAPED_VOLATILE_RE = re.compile(r"(?:\\ )?\\\([^)]*(?:व्यत्यस्त|यन्त्र)[^)]*\\\)")


def is_fragile_details_pattern(pattern: str | None) -> bool:
  """Return True if ``pattern`` has JS-invalid escapes, non-ASCII ``\\b``, or volatile svara tags."""
  if not pattern:
    return False
  return bool(
    _JS_BAD_ESCAPE_RE.search(pattern)
    or _NON_ASCII_WORD_BOUNDARY_RE.search(pattern)
    or "व्यत्यस्त" in pattern
    or "यन्त्र" in pattern
  )


def _extract_target_summary_titles(
  target_path: pathlib.Path,
  cache: dict[str, tuple[list[str], list[str]]] | None = None,
) -> tuple[list[str], list[str]]:
  key = str(target_path)
  if cache is not None and key in cache:
    return cache[key]
  raw = target_path.read_text(encoding="utf-8")
  _, body = us_converter.split_frontmatter_verbatim(raw)
  top_titles = [b.title for b in details_common.parse_details(body, recursive=False, require_summary=False)]
  rec_titles = [b.title for b in details_common.parse_details(body, recursive=True, require_summary=False)]
  pair = (top_titles, rec_titles)
  if cache is not None:
    cache[key] = pair
  return pair


def _match_titles_for_fragile_pattern(pattern: str, titles: Sequence[str]) -> list[str]:
  """Match ``pattern`` against ``titles``, retrying without volatile suffix if broken by svara edits."""
  try:
    comp = re.compile(pattern, flags=re.DOTALL)
    hits = [t for t in titles if comp.search(t)]
    if hits:
      return hits
  except re.error:
    pass

  stripped = _ESCAPED_VOLATILE_RE.sub("", pattern)
  stripped = _strip_volatile_vp_suffix(stripped)
  stripped = _JS_BAD_ESCAPE_RE.sub(lambda m: m.group(0)[1:], stripped).strip()
  if not stripped:
    return []
  try:
    comp2 = re.compile(stripped, flags=re.DOTALL)
    hits = [t for t in titles if comp2.search(t)]
    if hits:
      return hits
  except re.error:
    pass
  esc = _escape_js_regex_literal(stripped)
  return [t for t in titles if re.search(esc, t)]


def upgrade_fragile_details_patterns_in_text(
  text: str,
  file_path: str | pathlib.Path,
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  prefill: bool = True,
  target_cache: dict[str, tuple[list[str], list[str]]] | None = None,
) -> tuple[str, list[dict]]:
  """Upgrade fragile ``detailsPattern`` attributes on top-level ``js_include`` blocks in ``text``."""
  blocks = seeker.parse_js_includes(text, recursive=False)
  edits: list[tuple[seeker.JsIncludeBlock, str, str, list[str]]] = []
  for blk in blocks:
    attrs = blk.attrs_dict()
    old_dp = attrs.get("detailspattern")
    if not is_fragile_details_pattern(old_dp) or not blk.url:
      continue
    tgt_str = seeker.resolve_include_file_path(blk.url, hugo_base_dir, str(file_path))
    if not tgt_str or not pathlib.Path(tgt_str).is_file():
      continue
    top_titles, rec_titles = _extract_target_summary_titles(pathlib.Path(tgt_str), cache=target_cache)
    pool = top_titles or rec_titles
    matched = _match_titles_for_fragile_pattern(old_dp, pool)
    if not matched and pool is not rec_titles:
      matched = _match_titles_for_fragile_pattern(old_dp, rec_titles)
      if matched:
        pool = rec_titles
    if not matched:
      continue
    new_dp = make_details_pattern(matched, pool)
    if new_dp != old_dp:
      edits.append((blk, old_dp, new_dp, matched))

  if not edits:
    return text, []

  updated = text
  updated_urls: set[str] = set()
  changes: list[dict] = []
  for blk, old_dp, new_dp, matched in sorted(edits, key=lambda x: x[0].start, reverse=True):
    parsed_attrs = seeker.parse_open_tag_attrs(blk.open_tag)
    new_attrs = seeker.set_tag_attr(parsed_attrs, "detailsPattern", new_dp)
    new_open = seeker.format_open_tag(new_attrs)
    updated = updated[: blk.start] + new_open + updated[blk.open_end :]
    if blk.url:
      updated_urls.add(blk.url)
    changes.append({"url": blk.url, "old": old_dp, "new": new_dp, "matched": matched})

  if prefill and updated_urls:
    updated, _ = transformer.surgical_prefill_content(
      updated,
      str(file_path),
      url_filter=lambda u: u in updated_urls,
      hugo_base_dir=hugo_base_dir,
      only_if_prefilled=True,
    )

  issue = seeker.check_tag_balance(updated, file_path=str(file_path))
  if issue is not None:
    raise ValueError(f"Tag balance error upgrading detailsPattern in {file_path}: {issue}")
  return updated, changes


def upgrade_fragile_details_patterns(
  roots: Sequence[str | pathlib.Path] | str | pathlib.Path,
  *,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  prefill: bool = True,
  dry_run: bool = False,
) -> dict:
  """Rewrite fragile ``detailsPattern`` regexes across Markdown trees to invariant JS-safe forms."""
  root_list = [roots] if isinstance(roots, (str, pathlib.Path)) else list(roots)
  target_cache: dict[str, tuple[list[str], list[str]]] = {}
  files_modified: list[str] = []
  all_changes: list[dict] = []
  for root in root_list:
    root_p = pathlib.Path(root)
    md_paths = [root_p] if root_p.is_file() else sorted(root_p.rglob("*.md"))
    for md in md_paths:
      if not md.is_file():
        continue
      orig = md.read_text(encoding="utf-8")
      if "detailsPattern=" not in orig:
        continue
      updated, changes = upgrade_fragile_details_patterns_in_text(
        orig,
        md,
        hugo_base_dir=hugo_base_dir,
        prefill=prefill,
        target_cache=target_cache,
      )
      if changes and updated != orig:
        files_modified.append(str(md))
        for c in changes:
          all_changes.append({"file": str(md), **c})
        if not dry_run:
          md.write_text(updated, encoding="utf-8")
  return {"files_modified": files_modified, "changes": all_changes}
