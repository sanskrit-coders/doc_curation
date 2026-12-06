"""Cross-verse commentary deduplication, stub stripping, and redirect verification.

Provides balanced ``<details>`` span parsing, pure no-commentary/translation
stub detection and removal, canonical verse redirect formatting/parsing,
chapter-level cross-verse commentary deduplication, and structural verification.
"""

from __future__ import annotations

from collections import defaultdict
import difflib
from typing import Iterable

import regex

from doc_curation.md.content_processor.details import common as dc

ASCII_TO_DEVA = str.maketrans("0123456789", "०१२३४५६७८९")
DEVA_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

DEFAULT_REDIRECT_TEMPLATE = "[[{verse_deva}-तमस्य व्याख्या दृश्या।]]"

_CANONICAL_REDIRECT_RE = regex.compile(
  r"\[\[([०-९0-9]+)-तमस्य व्याख्या दृश्या।\]\]"
)

_PURE_STUB_RE = regex.compile(
  r"^(?:[*_`#\s]*(?:Sanskrit|Hindi|English)\s+(?:Commentary|Translation)\s+By[^\n]*\s+)?"
  r"(?:॥[\d०-९\.\s\-–—]+॥|\[\d+\.\d+(?:[-–—]\d+)?\]|\d+\.\d+(?:\.\s*[-–—]\s*\d+\.\d+)?\.?)?\s*"
  r"[*_`~\s]*"
  r"(?:"
  r"Sri\s+\S+(?:\s+\S+){0,4}\s+did\s+not\s+comment(?:\s+on\s+this\s+(?:sloka|shloka|verse|mantra))?|"
  r"(?:There\s+is\s+)?No\s+(?:such\s+)?(?:commentary|translation)"
  r"(?:\s+(?:is\s+)?(?:available|found|here|given|provided)"
  r"|\s+(?:on|for)\s+this\s+(?:sloka|shloka|verse|mantra))?|"
  r"MISSING|"
  r"Not\s+available|"
  r"N/?A|"
  r"None|"
  r"Nothing|"
  r"(?:Translation|Commentary)\s+starts\s+from\s+[^\n.?!]{1,80}|"
  r"नोथिन्ग्|नोने|नो\s*चोम्मेन्त्|नो\s*कमेण्ट्|नो\s*कॉमेण्ट्|"
  r"नो\s*त्रन्स्लतिओन्|नो\s*ट्रांस्लेशन|"
  r"व्याख्या\s*[-–—:]+"
  r")"
  r"[*_`~\s,\.।॥]*"
  r"(?:॥[\d०-९\.\s\-–—]+॥)?[\s,\.।॥]*$",
  regex.IGNORECASE | regex.DOTALL,
)

_EXPLICIT_REDIRECT_PATTERNS = (
  regex.compile(r"\[\[([०-९0-9]+)-तमस्य\s+(?:व्याख्या|टीका)\s+दृश्या[।.]?\]\]"),
  regex.compile(r"([०-९0-9]+)-तमस्य\s+(?:व्याख्या|टीका)\s+(?:दृश्या|दृश्यताम्)[।.]?"),
  regex.compile(r"([०-९0-9]+)-तमे\s+दृश्यताम्"),
  regex.compile(r"(?:See\s+Com+ent(?:ary)?\s+(?:under\s+)?|(?:under|See)\s+)(?:[०-९0-9]+\.)([०-९0-9]+)", regex.IGNORECASE),
  regex.compile(r"See\s+Com+ent(?:ary)?\s+(?:under\s+)?([०-९0-9]+)(?![\.\d०-९])", regex.IGNORECASE),
  regex.compile(r"(?:[०-९0-9]+)\.([०-९0-9]+)\s+इत्यत्र\s+दृश्यताम्"),
  regex.compile(r"\[\[([०-९0-9]+)\s+इति\s+वीक्षताम्"),
  regex.compile(r"सेए\s*##\s*[०-९0-9]+\।([०-९0-9]+)"),
  regex.compile(r"च्ड्ढड्ढ.*?(?:[०-९0-9]+)\.([०-९0-9]+)"),
)

_RELATIVE_REDIRECT_RE = regex.compile(
  r"(?:\[\[अग्रे व्याख्यातम्\]\]|अग्रिमे टीका|अग्रिमम् ईक्षताम्|प्राक्तनं दृश्यताम्|पूर्वतने व्याख्यातम्)",
  regex.IGNORECASE,
)

_LAST_VERSE_REDIRECT_RE = regex.compile(r"अन्तिमश्लोक(?:व्याख्या)?\s*(?:दृश्या|दृश्यताम्)?")

_DEFAULT_NON_COMMENTARY_PREFIXES = ("मूलम् -", "विश्वास-प्रस्तुतिः")


def _to_deva(n: int) -> str:
  return str(n).translate(ASCII_TO_DEVA)


def _to_int(num_str: str) -> int:
  return int(num_str.translate(DEVA_TO_ASCII))


def _make_details_block(title: str, body: str, attrs: str = "") -> str:
  attr_s = f" {attrs.strip()}" if attrs.strip() else ""
  return f"<details{attr_s}><summary>{title}</summary>\n\n{body.strip()}\n</details>"


def _is_skipped_title(title: str, exclude_set: set[str]) -> bool:
  if title in exclude_set or title == "मूलम्":
    return True
  return any(title.startswith(p) for p in _DEFAULT_NON_COMMENTARY_PREFIXES)


def _norm_for_cmp(s: str) -> str:
  """Normalize commentary text for cross-verse duplicate comparison."""
  s = regex.sub(r"^\s*॥[\d०-९\.\s\-–—]+॥\s*(?:--[, ]*)?", "", s)
  s = regex.sub(r"^\s*\d+\.\d+(?:\.\s*[-–—]\s*\d+\.\d+)?\.?\s*", "", s)
  s = regex.sub(
    r"^\s*\*\*(?:Sanskrit|Hindi|English)\s+(?:Commentary|Translation)\s+By\s+[^*\n]+\*\*\s*",
    "",
    s,
    flags=regex.IGNORECASE,
  )
  s = regex.sub(r"^\s*\[\d+\.\d+[-–—]\d+\]\s*", "", s)
  s = regex.sub(r"\s*॥\s*[०-९0-9.\-–—,\s]+\s*॥\s*$", "", s)
  s = regex.sub(r'[*\"“”\'‘’`\[\]()।॥.,;:?!\-–—\s]+', "", s)
  return s


def parse_details_spans(text: str) -> list[tuple[int, str, int, int]]:
  """Parse balanced ``<details>`` blocks using a stack-based scanner.

  Returns a list of ``(depth, summary, start, end)`` tuples sorted by
  ``start`` offset, where ``depth == 0`` indicates top-level blocks and
  ``summary`` is the stripped ``<summary>`` title (or ``""`` if absent).
  """
  if not text or "<details" not in text.lower():
    return []
  blocks = dc.parse_details(
    text,
    skip_js_includes=False,
    recursive=True,
    require_summary=False,
  )
  return [(b.depth, b.title, b.start, b.end) for b in blocks]


def is_no_commentary_stub(body: str) -> bool:
  """Return True iff ``body`` is a pure no-commentary / no-translation / MISSING stub.

  Never matches real prose that happens to contain words like ``missing`` or
  ``no commentary`` within a larger sentence or explanation.
  """
  b = (body or "").strip()
  if not b:
    return False
  return bool(_PURE_STUB_RE.match(b))


def format_verse_redirect(
  verse_num: int,
  template: str = DEFAULT_REDIRECT_TEMPLATE,
) -> str:
  """Format a canonical cross-verse redirect body for ``verse_num``."""
  return template.format(verse_deva=_to_deva(verse_num), verse_num=verse_num)


def parse_verse_redirect(
  body: str,
  *,
  max_verse: int | None = None,
) -> int | None:
  """Parse a canonical or legacy cross-verse redirect body into a target verse number.

  Supports ``[[<V_DEVA>-तमस्य व्याख्या दृश्या।]]``, ``<V>-तमस्य टीका दृश्या।``,
  ``See Comment under c.v``, ``अन्तिमश्लोकव्याख्या दृश्या।`` (returns ``max_verse``
  when provided, else ``-1``), and other legacy redirect phrasings. Returns
  ``None`` if ``body`` is not a verse-numbered redirect.
  """
  b = (body or "").strip()
  if not b or len(b) > 250:
    return None
  for pat in _EXPLICIT_REDIRECT_PATTERNS:
    m = pat.search(b)
    if m:
      return _to_int(m.group(1))
  if _LAST_VERSE_REDIRECT_RE.search(b):
    return max_verse if max_verse is not None else -1
  return None


def is_redirect_body(body: str) -> bool:
  """Return True iff ``body`` is a cross-verse redirect (explicit or relative)."""
  b = (body or "").strip()
  if not b or len(b) > 250:
    return False
  if parse_verse_redirect(b) is not None:
    return True
  return bool(_RELATIVE_REDIRECT_RE.search(b))


def _collapse_empty_wrappers(
  text: str,
  empty_wrapper_titles: set[str],
) -> tuple[str, bool]:
  """Recursively remove wrapper blocks whose titles are in ``empty_wrapper_titles`` when empty."""
  if not empty_wrapper_titles or not text or "<details" not in text.lower():
    return text, False

  changed = False

  def _clean(blk: dc.DetailBlock) -> str:
    nonlocal changed
    body = blk.body_raw
    if blk.has_children:
      body = dc.replace_detail_blocks(
        body,
        _clean,
        skip_js_includes=False,
        recursive=False,
        require_summary=False,
      )
    if blk.title in empty_wrapper_titles:
      rem = dc.remove_details(
        body,
        skip_js_includes=False,
        recursive=False,
        clean_newlines=True,
      )
      has_child = bool(dc.parse_details(body, recursive=False, require_summary=False))
      if not has_child and not rem.strip():
        changed = True
        return ""
    if body != blk.body_raw:
      changed = True
      prefix = blk.raw[: blk.body_start - blk.start]
      close = blk.raw[blk.close_start - blk.start :]
      cleaned_body = regex.sub(r"\n{3,}", "\n\n", body)
      return prefix + cleaned_body + close
    return blk.raw

  updated = dc.replace_detail_blocks(
    text,
    _clean,
    skip_js_includes=False,
    recursive=False,
    require_summary=False,
  )
  if not changed:
    return text, False
  updated = regex.sub(r"\n{3,}", "\n\n", updated).strip()
  return (updated + "\n") if updated else "", True


def _finalize_markdown(text: str, orig_text: str) -> str:
  cleaned = regex.sub(r"\n{3,}", "\n\n", text).strip()
  if not cleaned:
    return ""
  if not dc.has_balanced_details(cleaned):
    raise ValueError("Imbalanced <details> tags produced during processing!")
  if orig_text.endswith("\n") or cleaned:
    return cleaned + "\n"
  return cleaned


def strip_no_commentary_stubs(
  text: str,
  *,
  empty_wrapper_titles: Iterable[str] = ("सर्वाष् टीकाः",),
  exclude_titles: Iterable[str] = ("विश्वास-टिप्पनी",),
) -> tuple[str, int]:
  """Remove pure no-commentary stub leaf ``<details>`` blocks and empty wrappers.

  Preserves frontmatter and balanced ``<details>`` nesting. Returns
  ``(updated_text, removed_stub_count)``.
  """
  if not text or "<details" not in text.lower():
    return text, 0

  exclude_set = set(exclude_titles)
  wrapper_set = set(empty_wrapper_titles)
  removed = 0

  def _strip_leaf(blk: dc.DetailBlock) -> str:
    nonlocal removed
    if blk.has_children or _is_skipped_title(blk.title, exclude_set):
      return blk.raw
    if is_no_commentary_stub(blk.body):
      removed += 1
      return ""
    return blk.raw

  updated = dc.replace_detail_blocks(
    text,
    _strip_leaf,
    skip_js_includes=False,
    recursive=True,
    require_summary=True,
  )
  updated, wrapper_collapsed = _collapse_empty_wrappers(updated, wrapper_set)
  if removed == 0 and not wrapper_collapsed:
    return text, 0
  return _finalize_markdown(updated, text), removed


def _items_similar(
  vi: int,
  ni: str,
  vj: int,
  nj: str,
) -> bool:
  if ni == nj:
    return True
  short, long_ = (ni, nj) if len(ni) <= len(nj) else (nj, ni)
  if abs(vi - vj) <= 3 and len(short) >= 80 and long_.startswith(short):
    return True
  if min(len(ni), len(nj)) / max(len(ni), len(nj)) >= 0.75:
    if ni[:40] == nj[:40] or ni[-40:] == nj[-40:]:
      sim = difflib.SequenceMatcher(None, ni[:1500], nj[:1500]).ratio()
      if sim >= 0.90:
        return True
  return False


def _select_canonical_item(
  c_items: list[tuple[int, str, str]],
  strategy: str,
  *,
  chapter_files: dict[int, str],
  author_title: str,
  wrapper_title: str | None = None,
) -> tuple[int, str, str]:
  """Choose canonical ``(verse_num, body, norm_body)`` according to ``strategy``."""
  if strategy == "first":
    return min(c_items, key=lambda x: x[0])
  if strategy == "last":
    return max(c_items, key=lambda x: x[0])
  if strategy == "richest":
    return max(c_items, key=lambda x: (len(x[2]), -x[0]))
  if strategy == "verse_hint":
    cand_verses = {x[0] for x in c_items}
    max_v = max(chapter_files) if chapter_files else None
    pointed_counts: dict[int, int] = defaultdict(int)
    for _, content in chapter_files.items():
      if wrapper_title is None:
        blocks = dc.parse_details(content, recursive=False, require_summary=True)
      else:
        blocks = []
        for top in dc.parse_details(content, recursive=False, require_summary=True):
          if top.has_children and top.title == wrapper_title:
            blocks.extend(dc.parse_details(top.body_raw, recursive=False, require_summary=True))
      for blk in blocks:
        if blk.title == author_title and not blk.has_children:
          tgt = parse_verse_redirect(blk.body, max_verse=max_v)
          if tgt in cand_verses:
            pointed_counts[tgt] += 1
    if pointed_counts:
      return max(
        c_items,
        key=lambda x: (pointed_counts.get(x[0], 0), len(x[2]), -x[0]),
      )
    return max(c_items, key=lambda x: (len(x[2]), -x[0]))
  raise ValueError(f"Unsupported canonical_strategy: {strategy!r}")


def _cluster_items(
  items: list[tuple[int, str, str]],
) -> list[list[tuple[int, str, str]]]:
  items_sorted = sorted(items, key=lambda x: x[0])
  n = len(items_sorted)
  if n < 2:
    return []
  visited = [False] * n
  clusters: list[list[tuple[int, str, str]]] = []
  for i in range(n):
    if visited[i]:
      continue
    cluster_idx = [i]
    visited[i] = True
    changed = True
    while changed:
      changed = False
      for j in range(n):
        if visited[j]:
          continue
        vj, _, nj = items_sorted[j]
        if any(_items_similar(items_sorted[ci][0], items_sorted[ci][2], vj, nj) for ci in cluster_idx):
          cluster_idx.append(j)
          visited[j] = True
          changed = True
    if len(cluster_idx) > 1:
      clusters.append([items_sorted[k] for k in cluster_idx])
  return clusters


def _collect_nested_norms(
  chapter_files: dict[int, str],
  target_titles: set[str],
) -> dict[str, list[str]]:
  """Collect normalized leaf bodies for ``target_titles`` nested inside composite blocks."""
  nested: dict[str, list[str]] = defaultdict(list)
  if not target_titles:
    return nested
  for _, content in sorted(chapter_files.items()):
    for top in dc.parse_details(content, recursive=False, require_summary=True):
      if not top.has_children:
        continue
      for leaf in dc.parse_details(top.body_raw, leaves_only=True, require_summary=True):
        if leaf.title in target_titles and not is_redirect_body(leaf.body) and not is_no_commentary_stub(leaf.body):
          ln = _norm_for_cmp(leaf.body)
          if ln:
            nested[leaf.title].append(ln)
  return nested


def _unchain_chapter_redirects(
  files: dict[int, str],
  *,
  redirect_template: str,
) -> int:
  """Resolve chained redirects ``A -> B -> C`` directly to ``A -> C``."""
  if not files:
    return 0
  max_v = max(files)
  fixed = 0

  def _find_author_redirect_target(verse: int, author: str) -> int | None:
    content = files.get(verse)
    if content is None:
      return None
    for blk in dc.parse_details(content, recursive=True, require_summary=True):
      if blk.has_children or blk.title != author:
        continue
      tgt = parse_verse_redirect(blk.body, max_verse=max_v)
      if tgt is not None:
        return tgt
    return None

  for v in sorted(files):
    content = files[v]
    changed = False

    def _unchain(blk: dc.DetailBlock) -> str:
      nonlocal changed, fixed
      if blk.has_children:
        return blk.raw
      orig_tgt = parse_verse_redirect(blk.body, max_verse=max_v)
      if orig_tgt is None:
        return blk.raw
      tgt = orig_tgt
      seen = {v}
      while tgt not in seen and tgt in files:
        seen.add(tgt)
        nxt = _find_author_redirect_target(tgt, blk.title)
        if nxt is None:
          break
        tgt = nxt
      if tgt != orig_tgt and tgt != v:
        changed = True
        fixed += 1
        return _make_details_block(
          blk.title,
          format_verse_redirect(tgt, template=redirect_template),
          blk.attrs,
        )
      return blk.raw

    new_c = dc.replace_detail_blocks(
      content,
      _unchain,
      skip_js_includes=False,
      recursive=True,
      require_summary=True,
    )
    if changed:
      files[v] = _finalize_markdown(new_c, content)
  return fixed


def deduplicate_chapter_commentaries(
  chapter_files: dict[int, str],
  *,
  exclude_titles: Iterable[str] = ("विश्वास-टिप्पनी",),
  non_top_level_titles: Iterable[str] = (),
  min_body_len: int = 40,
  redirect_template: str = DEFAULT_REDIRECT_TEMPLATE,
  canonical_strategy: str = "first",
) -> tuple[dict[int, str], dict]:
  """Deduplicate repeated commentary blocks for the same author across a chapter.

  Keeps the full commentary once on the canonical verse ``V`` (selected via
  ``canonical_strategy`` in ``("first", "last", "richest", "verse_hint")``)
  and replaces duplicate leaf blocks on other verses with
  ``<details><summary><Author></summary>\\n\\n[[<V_DEVA>-तमस्य व्याख्या दृश्या।]]\\n</details>``
  — or deletes them outright without adding a redirect for titles in
  ``non_top_level_titles``. Composite nested ``<details>`` blocks (such as
  author blocks containing sub-commentaries) and ``exclude_titles`` are
  preserved balanced and intact. Leaf blocks directly inside top-level
  ``सर्वाष् टीकाः`` wrappers are also deduplicated cleanly.

  Returns ``(updated_chapter_files, stats)`` without mutating ``chapter_files``.
  """
  if canonical_strategy not in ("first", "last", "richest", "verse_hint"):
    raise ValueError(f"Unsupported canonical_strategy: {canonical_strategy!r}")

  updated = dict(chapter_files)
  exclude_set = set(exclude_titles)
  non_top_set = set(non_top_level_titles)

  stats: dict = {
    "files_modified": 0,
    "duplicates_redirected": 0,
    "non_top_level_removed": 0,
    "chained_redirects_fixed": 0,
    "clusters": [],
  }

  # 1. Remove top-level non_top_level_titles that duplicate nested sub-commentaries
  if non_top_set:
    nested_norms = _collect_nested_norms(updated, non_top_set)
    for v in sorted(updated):
      content = updated[v]
      changed = False

      def _strip_nested_dup(blk: dc.DetailBlock) -> str:
        nonlocal changed
        if blk.has_children or blk.title not in non_top_set or _is_skipped_title(blk.title, exclude_set):
          return blk.raw
        bn = _norm_for_cmp(blk.body)
        if not bn:
          return blk.raw
        inorms = nested_norms.get(blk.title, [])
        if any(
          inorm == bn or (len(inorm) > 30 and (inorm[:50] in bn or bn[:50] in inorm))
          for inorm in inorms
        ):
          changed = True
          stats["non_top_level_removed"] += 1
          return ""
        return blk.raw

      new_c = dc.replace_detail_blocks(
        content,
        _strip_nested_dup,
        skip_js_includes=False,
        recursive=False,
        require_summary=True,
      )
      if changed:
        updated[v] = _finalize_markdown(new_c, content)

  # 2. Deduplicate top-level leaf commentary blocks by author title
  top_groups: dict[str, list[tuple[int, str, str]]] = defaultdict(list)
  for v, content in sorted(updated.items()):
    for blk in dc.parse_details(content, recursive=False, require_summary=True):
      if blk.has_children or _is_skipped_title(blk.title, exclude_set):
        continue
      body = blk.body.strip()
      if len(body) < min_body_len or is_no_commentary_stub(body) or is_redirect_body(body):
        continue
      norm = _norm_for_cmp(body)
      if norm:
        top_groups[blk.title].append((v, body, norm))

  for title, items in sorted(top_groups.items()):
    for c_items in _cluster_items(items):
      canon = _select_canonical_item(
        c_items,
        canonical_strategy,
        chapter_files=updated,
        author_title=title,
        wrapper_title=None,
      )
      canon_v = canon[0]
      dup_verses = []
      is_non_top = title in non_top_set
      for v, _, _ in c_items:
        if v == canon_v:
          continue
        dup_verses.append(v)
        content = updated[v]
        changed = False

        def _replace_top(blk: dc.DetailBlock) -> str:
          nonlocal changed
          if blk.has_children or blk.title != title:
            return blk.raw
          changed = True
          if is_non_top:
            stats["non_top_level_removed"] += 1
            return ""
          stats["duplicates_redirected"] += 1
          return _make_details_block(
            blk.title,
            format_verse_redirect(canon_v, template=redirect_template),
            blk.attrs,
          )

        new_c = dc.replace_detail_blocks(
          content,
          _replace_top,
          skip_js_includes=False,
          recursive=False,
          require_summary=True,
        )
        if changed:
          updated[v] = _finalize_markdown(new_c, content)
      if dup_verses:
        stats["clusters"].append({
          "author": title,
          "canonical_verse": canon_v,
          "duplicate_verses": sorted(dup_verses),
        })

  # 3. Deduplicate leaf blocks inside top-level सर्वाष् टीकाः wrappers
  sarva_title = "सर्वाष् टीकाः"
  wrapped_groups: dict[str, list[tuple[int, str, str]]] = defaultdict(list)
  for v, content in sorted(updated.items()):
    for top in dc.parse_details(content, recursive=False, require_summary=True):
      if not (top.has_children and top.title == sarva_title):
        continue
      for leaf in dc.parse_details(top.body_raw, recursive=False, require_summary=True):
        if leaf.has_children or _is_skipped_title(leaf.title, exclude_set):
          continue
        body = leaf.body.strip()
        if len(body) < min_body_len or is_no_commentary_stub(body) or is_redirect_body(body):
          continue
        norm = _norm_for_cmp(body)
        if norm:
          wrapped_groups[leaf.title].append((v, body, norm))

  for title, items in sorted(wrapped_groups.items()):
    for c_items in _cluster_items(items):
      canon = _select_canonical_item(
        c_items,
        canonical_strategy,
        chapter_files=updated,
        author_title=title,
        wrapper_title=sarva_title,
      )
      canon_v = canon[0]
      dup_verses = []
      is_non_top = title in non_top_set
      for v, _, _ in c_items:
        if v == canon_v:
          continue
        dup_verses.append(v)
        content = updated[v]
        changed = False

        def _replace_in_sarva(blk: dc.DetailBlock) -> str:
          nonlocal changed
          if not (blk.has_children and blk.title == sarva_title):
            return blk.raw

          def _replace_child(child: dc.DetailBlock) -> str:
            nonlocal changed
            if child.has_children or child.title != title:
              return child.raw
            changed = True
            if is_non_top:
              stats["non_top_level_removed"] += 1
              return ""
            stats["duplicates_redirected"] += 1
            return _make_details_block(
              child.title,
              format_verse_redirect(canon_v, template=redirect_template),
              child.attrs,
            )

          new_body_raw = dc.replace_detail_blocks(
            blk.body_raw,
            _replace_child,
            skip_js_includes=False,
            recursive=False,
            require_summary=True,
          )
          if new_body_raw == blk.body_raw:
            return blk.raw
          prefix = blk.raw[: blk.body_start - blk.start]
          close = blk.raw[blk.close_start - blk.start :]
          return prefix + regex.sub(r"\n{3,}", "\n\n", new_body_raw) + close

        new_c = dc.replace_detail_blocks(
          content,
          _replace_in_sarva,
          skip_js_includes=False,
          recursive=False,
          require_summary=True,
        )
        if changed:
          new_c, _ = _collapse_empty_wrappers(new_c, {sarva_title})
          updated[v] = _finalize_markdown(new_c, content)
      if dup_verses:
        stats["clusters"].append({
          "author": title,
          "wrapper": sarva_title,
          "canonical_verse": canon_v,
          "duplicate_verses": sorted(dup_verses),
        })

  # 4. Re-resolve any chained redirects
  stats["chained_redirects_fixed"] = _unchain_chapter_redirects(
    updated,
    redirect_template=redirect_template,
  )

  stats["files_modified"] = sum(
    1 for v in updated if updated[v] != chapter_files.get(v)
  )
  return updated, stats


def verify_chapter_commentaries(
  chapter_files: dict[int, str],
  *,
  exclude_titles: Iterable[str] = ("विश्वास-टिप्पनी",),
  min_body_len: int = 40,
) -> dict:
  """Verify structural integrity, stub absence, deduplication, and redirects.

  Checks:
  1. Balanced ``<details>`` tags on every file in ``chapter_files``.
  2. Zero remaining pure no-commentary stubs.
  3. Zero remaining duplicate commentary blocks across verses.
  4. Every cross-verse redirect points to a verse ``V`` in ``chapter_files``
     (not self) that contains real (non-stub, non-redirect) commentary for the
     same author.

  Returns ``{"ok", "unbalanced", "stubs", "duplicates", "broken_redirects"}``.
  """
  exclude_set = set(exclude_titles)
  max_v = max(chapter_files) if chapter_files else None

  unbalanced: list[int] = []
  stubs: list[dict] = []
  duplicates: list[dict] = []
  broken_redirects: list[dict] = []
  intra_detail_headings: list[dict] = []

  # verse -> author -> set of real (non-stub, non-redirect) bodies
  real_author_bodies: dict[int, dict[str, set[str]]] = defaultdict(lambda: defaultdict(set))
  # (chain, title) -> list[(verse, body, norm)]
  leaf_buckets: dict[tuple[tuple[str, ...], str], list[tuple[int, str, str]]] = defaultdict(list)
  # (verse, title, body)
  redirect_entries: list[tuple[int, str, str]] = []

  for v, content in sorted(chapter_files.items()):
    if not dc.has_balanced_details(content):
      unbalanced.append(v)
    for h_title, h_line in find_intra_detail_headings(content):
      intra_detail_headings.append({
        "verse": v,
        "detail_title": h_title,
        "heading": h_line,
      })

    def _walk(text: str, chain: tuple[str, ...] = ()) -> None:
      for blk in dc.parse_details(text, recursive=False, require_summary=True):
        if blk.has_children:
          if not _is_skipped_title(blk.title, exclude_set) and blk.title != "सर्वाष् टीकाः":
            body = blk.body.strip()
            if body and not is_no_commentary_stub(body) and not is_redirect_body(body):
              real_author_bodies[v][blk.title].add(body)
          _walk(blk.body_raw, chain + (blk.title,))
          continue

        if _is_skipped_title(blk.title, exclude_set):
          continue

        body = blk.body.strip()
        if is_no_commentary_stub(body):
          stubs.append({
            "verse": v,
            "author": blk.title,
            "chain": chain,
            "body": body,
          })
          continue

        is_canon_redir = bool(_CANONICAL_REDIRECT_RE.fullmatch(body))
        redir_tgt = parse_verse_redirect(body, max_verse=max_v)
        if is_canon_redir or redir_tgt is not None:
          redirect_entries.append((v, blk.title, body))
          continue

        if is_redirect_body(body):
          continue

        if body:
          real_author_bodies[v][blk.title].add(body)
          if chain == () or chain == ("सर्वाष् टीकाः",):
            if len(body) >= min_body_len:
              norm = _norm_for_cmp(body)
              if norm:
                leaf_buckets[(chain, blk.title)].append((v, body, norm))

    _walk(content)

  # Check duplicate leaf blocks across verses
  for (chain, title), items in sorted(leaf_buckets.items()):
    by_norm: dict[str, list[tuple[int, str]]] = defaultdict(list)
    for v, body, norm in items:
      by_norm[norm].append((v, body))
    for _, occs in by_norm.items():
      if len(occs) > 1:
        duplicates.append({
          "author": title,
          "chain": chain,
          "verses": [o[0] for o in occs],
          "sample": occs[0][1][:80],
        })

  # Check redirects point to valid verse with real commentary for same author
  for v, title, body in redirect_entries:
    tgt = parse_verse_redirect(body, max_verse=max_v)
    if tgt is None:
      broken_redirects.append({
        "verse": v,
        "author": title,
        "target": None,
        "reason": "unparseable_redirect",
      })
    elif tgt == v:
      broken_redirects.append({
        "verse": v,
        "author": title,
        "target": tgt,
        "reason": "self_redirect",
      })
    elif tgt not in chapter_files:
      broken_redirects.append({
        "verse": v,
        "author": title,
        "target": tgt,
        "reason": "missing_target_verse",
      })
    elif not real_author_bodies[tgt].get(title):
      broken_redirects.append({
        "verse": v,
        "author": title,
        "target": tgt,
        "reason": "no_real_author_commentary",
      })

  ok = not (unbalanced or stubs or duplicates or broken_redirects or intra_detail_headings)
  return {
    "ok": ok,
    "unbalanced": unbalanced,
    "stubs": stubs,
    "duplicates": duplicates,
    "broken_redirects": broken_redirects,
    "intra_detail_headings": intra_detail_headings,
  }


_MD_HEADING_LINE_RE = regex.compile(r"^[ \t]*(#{1,6})[ \t]+(.+?)[ \t]*$")


def find_intra_detail_headings(text: str) -> list[tuple[str, str]]:
  """Return ``[(detail_title, heading_line), ...]`` for Markdown `#` headings inside ``<details>``."""
  hits: list[tuple[str, str]] = []
  for blk in dc.parse_details(text, recursive=True, skip_js_includes=False, require_summary=True):
    # Scan only direct non-child regions of blk.body_raw so nested headings aren't double-counted.
    body = blk.body_raw
    if blk.has_children:
      child_spans = [(c.start, c.end) for c in dc.parse_details(body, recursive=False, require_summary=False)]
      parts = []
      pos = 0
      for cs, ce in child_spans:
        parts.append(body[pos:cs])
        pos = ce
      parts.append(body[pos:])
      scan_text = "\n".join(parts)
    else:
      scan_text = body
    in_fence = False
    for line in scan_text.splitlines():
      if regex.match(r"^[ \t]*(?:```|~~~)", line):
        in_fence = not in_fence
        continue
      if not in_fence and _MD_HEADING_LINE_RE.match(line):
        hits.append((blk.title, line.strip()))
  return hits
