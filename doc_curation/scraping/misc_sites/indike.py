"""Client, cache, and Markdown/JSON parsers for Pramāṇa (``https://indike.org/pramana/``).

Supports both interfaces exposed by Pramāṇa:

1. **JSON Content API** (``/api/v1/nodes/{path}/content?format=json``): returns the complete
   work in one request without web-page truncation or CommonMark backslash escapes, together
   with provenance metadata (``sources``, ``edition``, ``license``).
2. **Markdown view** (``?format=md``): parses ``### [passage_id](...)`` blocks cleanly (ignoring
   embedded quote excerpts, footers, and trailing navigation/cross-reference headings) and
   recursively follows ``## Contents`` sub-range links and ``- [Next: ...]`` pagination so
   works exceeding indike's per-page passage limit (``_First K of N passages.``) are never
   silently truncated.
"""

from __future__ import annotations

import collections
import dataclasses
import json
import logging
import os
import re
import time
import urllib.parse
from pathlib import Path
from typing import Any, Callable, Sequence

import requests
from indic_transliteration import sanscript

from doc_curation.md.content_processor.footnote import helper as footnote_helper

BASE_URL = "https://indike.org/pramana"
API_BASE_URL = f"{BASE_URL}/api/v1"
DEFAULT_CACHE_DIR = os.path.expanduser("~/.cache/doc_curation/indike_pramana")
GEMINI_SUMMARY_TITLE = "Gemini 3.8 Flash"
DEFAULT_USER_AGENT = "Mozilla/5.0 (doc_curation indike/pramana research)"

_RETRYABLE_STATUS = frozenset({408, 425, 429, 500, 502, 503, 504})
_PASSAGE_HDR_RE = re.compile(r"^###\s+\[([^\]]+)\]\([^\)]+\)\s*$", re.M)
_TRUNCATION_RE = re.compile(r"(?m)^_First\s+\d+\s+of\s+\d+\s+passages\.")
_CHUNK_STOP_RE = re.compile(
  r"\n---\s*\n|\n##\s+|\n_First\s+\d+\s+of\s+\d+\s+passages\.|\n-\s+\[(?:Previous|Next|Up):",
)
_CONTENTS_HDR_RE = re.compile(r"^##\s+Contents(?:\s*\([^\)]*\))?\s*$", re.M)
_CONTENTS_STOP_RE = re.compile(r"\n###\s+|\n##\s+|\n---\s*\n")
_CONTENTS_LINK_RE = re.compile(
  r"^-\s+\[([^\]]+)\]\((https?://[^)\s]+)\)(?:\s*[—-]\s*\d+\s+(?:parts?|passages?))?",
  re.M,
)
_CONTENTS_COUNTED_RE = re.compile(
  r"^-\s+\[[^\]]+\]\(https?://[^)\s]+\)\s*[—-]\s*\d+\s+(?:parts?|passages?)\b",
  re.M,
)
_NEXT_LINK_RE = re.compile(r"^-\s+\[Next:\s*[^\]]+\]\((https?://[^)\s]+)\)\s*$", re.M)


def doc_path_from_url(url_or_path: str) -> str:
  """Extract the canonical Pramāṇa node path (e.g. ``in.niti.dharma.yajnavalkya~en-mt``) from a URL or path."""
  s = url_or_path.strip().split("?", 1)[0].split("#", 1)[0]
  if s.startswith("http://") or s.startswith("https://"):
    parsed = urllib.parse.urlparse(s)
    s = parsed.path
  for prefix in ("/pramana/", "pramana/", "/"):
    if s.startswith(prefix):
      s = s[len(prefix) :]
      break
  return s.strip("/")


def passage_md_url(url_or_path: str) -> str:
  """Normalize a Pramāṇa document path or URL to its ``?format=md`` web URL."""
  if url_or_path.strip().startswith(("http://", "https://")):
    base = url_or_path.strip().split("?", 1)[0].split("#", 1)[0]
  else:
    base = f"{BASE_URL}/{doc_path_from_url(url_or_path)}"
  return f"{base}?format=md"


def api_content_url(doc_path_or_url: str, *, fmt: str = "json") -> str:
  """Return the ``/api/v1/nodes/{path}/content?format={fmt}`` endpoint URL."""
  path = doc_path_from_url(doc_path_or_url)
  quoted = urllib.parse.quote(path, safe=".*!~@-_") if path else "%2F"
  return f"{API_BASE_URL}/nodes/{quoted}/content?format={fmt}"


def api_segments_url(doc_path_or_url: str) -> str:
  """Return the paginated ``/api/segments/{path}`` endpoint URL for large Pramāṇa works."""
  path = doc_path_from_url(doc_path_or_url)
  quoted = urllib.parse.quote(path, safe=".*!~@-_") if path else "%2F"
  return f"{BASE_URL}/api/segments/{quoted}"


def normalize_passage_id(pid: str) -> str:
  """Strip whitespace and CommonMark backslash escapes inside passage IDs (e.g. ``2.1.2\\_2`` -> ``2.1.2_2``)."""
  return pid.strip().replace(r"\_", "_").replace(r"\[", "[").replace(r"\]", "]")


def clean_indike_en_line(line: str) -> str:
  """Clean CommonMark backslash escapes in an indike.org English translation line."""
  s = line.rstrip()
  return s.replace(r"\[", "[").replace(r"\]", "]").replace(r"\*", "*").strip()


def format_indike_en_block(lines: Sequence[str], *, is_english: bool = True) -> str:
  """Join translation lines and expand `` / `` half-verse markers into Markdown hard line breaks."""
  out_lines: list[str] = []
  for raw in lines:
    cleaned = clean_indike_en_line(raw) if is_english else raw.strip()
    if not cleaned:
      continue
    for part in re.split(r"\s+/\s+", cleaned):
      piece = part.strip()
      if piece:
        out_lines.append(piece)
  return "  \n".join(out_lines)


def format_translation_details_block(
  body_text: str,
  *,
  summary_title: str = GEMINI_SUMMARY_TITLE,
) -> str:
  """Wrap formatted translation text in a standard ``<details><summary>...</summary>`` block."""
  return f"<details><summary>{summary_title}</summary>\n\n{body_text.strip()}\n</details>"


def is_md_truncated(md_text: str) -> bool:
  """Return True when a ``?format=md`` Pramāṇa page was truncated with ``_First K of N passages.``."""
  return bool(_TRUNCATION_RE.search(md_text or ""))


def _extract_contents_entries(md_text: str) -> tuple[list[tuple[str, str]], bool]:
  """Return ``([(label, url), ...], has_part_counts)`` from ``## Contents``."""
  m_hdr = _CONTENTS_HDR_RE.search(md_text or "")
  if not m_hdr:
    return [], False
  tail = md_text[m_hdr.end() :]
  section = _CONTENTS_STOP_RE.split(tail, maxsplit=1)[0]
  entries = [(m.group(1).strip(), m.group(2).strip()) for m in _CONTENTS_LINK_RE.finditer(section)]
  has_part_counts = bool(_CONTENTS_COUNTED_RE.search(section))
  return entries, has_part_counts


def extract_contents_links(md_text: str) -> tuple[list[str], bool]:
  """Return ``(child_urls, has_part_counts)`` from a page's ``## Contents`` section."""
  entries, has_part_counts = _extract_contents_entries(md_text)
  return [u for _, u in entries], has_part_counts


def extract_next_passage_url(md_text: str) -> str | None:
  """Return the ``- [Next: ...](url)`` navigation target on a leaf passage page, if present."""
  m = _NEXT_LINK_RE.search(md_text or "")
  return m.group(1).strip() if m else None


def parse_indike_md_passages(
  md_text: str,
  *,
  is_english: bool = False,
  normalize_ids: bool = True,
) -> dict[str, list[str]]:
  """Parse ``### [passage_id](...)`` blocks from one indike.org ``?format=md`` page.

  Stops every chunk before footers (``---``), trailing metadata headings (``## Linked texts``,
  etc.), truncation notices (``_First K of N passages.``), or leaf navigation links, and drops
  embedded blockquote lines (``> ...``).
  """
  matches = list(_PASSAGE_HDR_RE.finditer(md_text or ""))
  out: dict[str, list[str]] = {}
  for idx, m in enumerate(matches):
    pid = normalize_passage_id(m.group(1)) if normalize_ids else m.group(1).strip()
    start = m.end()
    end = matches[idx + 1].start() if idx + 1 < len(matches) else len(md_text)
    chunk = _CHUNK_STOP_RE.split(md_text[start:end], maxsplit=1)[0]
    lines: list[str] = []
    for raw_ln in chunk.splitlines():
      stripped = raw_ln.strip()
      if not stripped or stripped.startswith(">"):
        continue
      lines.append(clean_indike_en_line(stripped) if is_english else stripped)
    out[pid] = lines
  return out


def parse_doc_json_passages(
  payload: dict[str, Any],
  *,
  is_english: bool | None = None,
  include_empty: bool = False,
) -> dict[str, list[str]]:
  """Parse ``passages`` from a Pramāṇa ``/content?format=json`` payload into ``loc -> lines``."""
  if is_english is None:
    is_english = payload.get("lang") == "en"
  out: dict[str, list[str]] = {}
  for entry in payload.get("passages") or []:
    if not isinstance(entry, dict):
      continue
    loc = str(entry.get("loc") or "").strip()
    raw_text = entry.get("text")
    if not loc:
      continue
    if raw_text is None:
      if include_empty:
        out[loc] = []
      continue
    lines = [
      (clean_indike_en_line(ln) if is_english else ln.strip())
      for ln in str(raw_text).splitlines()
      if ln.strip()
    ]
    if lines or include_empty:
      out[loc] = lines
  return out


def extract_source_attribution(payload: dict[str, Any]) -> dict[str, str]:
  """Extract concise attribution fields from a Pramāṇa ``/content?format=json`` payload."""
  sources = payload.get("sources") or []
  src0 = sources[0] if sources and isinstance(sources[0], dict) else {}
  return {
    "path": str(payload.get("path") or ""),
    "title": str(payload.get("title") or ""),
    "url": str(payload.get("url") or ""),
    "edition": str(src0.get("edition") or payload.get("edition") or ""),
    "license": str(src0.get("license") or payload.get("license") or ""),
    "licence_class": str(payload.get("licence_class") or ""),
    "repo": str(src0.get("repo") or ""),
  }


def fetch_with_retries(
  url: str,
  *,
  session: requests.Session | None = None,
  timeout: float = 30.0,
  max_retries: int = 4,
  user_agent: str = DEFAULT_USER_AGENT,
) -> requests.Response:
  """GET ``url`` with polite backoff on HTTP 408/425/429/5xx and transient network errors."""
  sess = session or requests.Session()
  headers = {"User-Agent": user_agent}
  last_exc: Exception | None = None
  for attempt in range(max_retries):
    try:
      resp = sess.get(url, headers=headers, timeout=timeout)
      if resp.status_code in _RETRYABLE_STATUS and attempt < max_retries - 1:
        raw_ra = resp.headers.get("Retry-After") if hasattr(resp, "headers") else None
        try:
          retry_after = int(raw_ra) if raw_ra else 0
        except ValueError:
          retry_after = 0
        time.sleep(min(120, retry_after or 1.5 * (attempt + 1)))
        continue
      resp.raise_for_status()
      return resp
    except requests.RequestException as exc:
      last_exc = exc
      status = getattr(getattr(exc, "response", None), "status_code", None)
      if status is not None and status not in _RETRYABLE_STATUS:
        raise
      if attempt < max_retries - 1:
        time.sleep(1.5 * (attempt + 1))
        continue
      raise
  assert last_exc is not None
  raise last_exc


def fetch_url_cached(
  url: str,
  cache_path: str | Path | None = None,
  *,
  session: requests.Session | None = None,
  force: bool = False,
  delay_s: float = 0.12,
  min_bytes: int = 10,
) -> str:
  """Fetch ``url`` as UTF-8 text, reading/writing ``cache_path`` when supplied."""
  if cache_path is not None and not force:
    cp = Path(cache_path)
    if cp.is_file() and cp.stat().st_size >= min_bytes:
      return cp.read_text(encoding="utf-8")
  resp = fetch_with_retries(url, session=session)
  text = resp.text
  if cache_path is not None:
    cp = Path(cache_path)
    cp.parent.mkdir(parents=True, exist_ok=True)
    cp.write_text(text, encoding="utf-8")
  if delay_s > 0:
    time.sleep(delay_s)
  return text


def fetch_node_info(
  doc_path_or_url: str,
  *,
  session: requests.Session | None = None,
) -> dict[str, Any]:
  """Fetch JSON metadata for one Pramāṇa node from ``/api/v1/nodes/{path}``."""
  path = doc_path_from_url(doc_path_or_url)
  quoted = urllib.parse.quote(path, safe=".*!~@-_") if path else "%2F"
  return fetch_with_retries(f"{API_BASE_URL}/nodes/{quoted}", session=session).json()


def list_node_children(
  doc_path_or_url: str,
  *,
  passages: bool = False,
  limit: int = 1000,
  session: requests.Session | None = None,
) -> list[dict[str, Any]]:
  """List all child nodes of ``doc_path_or_url``, following ``next_cursor`` pagination."""
  path = doc_path_from_url(doc_path_or_url)
  quoted = urllib.parse.quote(path, safe=".*!~@-_") if path else "%2F"
  children: list[dict[str, Any]] = []
  cursor: str | None = None
  while True:
    url = f"{API_BASE_URL}/nodes/{quoted}/children?limit={limit}"
    if passages:
      url += "&passages=1"
    if cursor:
      url += f"&cursor={urllib.parse.quote(cursor, safe='')}"
    payload = fetch_with_retries(url, session=session).json()
    children.extend(payload.get("children") or [])
    cursor = payload.get("next_cursor")
    if not cursor:
      return children


def fetch_doc_segments_paginated(
  doc_path_or_url: str,
  *,
  limit: int = 1000,
  timeout: int = 45,
  delay_s: float = 0.05,
  max_retries: int = 5,
  session: requests.Session | None = None,
  cache_dir: str | Path | None = DEFAULT_CACHE_DIR,
  force: bool = False,
) -> dict[str, Any]:
  """Fetch a large Pramāṇa work via paginated ``/api/segments/{path}`` and return a ``fetch_doc_json``-compatible dict."""
  doc_path = doc_path_from_url(doc_path_or_url)
  safe_name = doc_path.replace("/", "_")
  cache_path = Path(cache_dir) / "json" / f"{safe_name}.json" if cache_dir is not None else None
  if cache_path is not None and not force and cache_path.exists() and cache_path.stat().st_size >= 20:
    return json.loads(cache_path.read_text(encoding="utf-8"))

  sess = session or requests.Session()
  sess.headers.setdefault("User-Agent", DEFAULT_USER_AGENT)
  seg_url = api_segments_url(doc_path)
  all_segs: list[dict[str, Any]] = []
  after: Any = None
  while True:
    params: dict[str, Any] = {"limit": limit}
    if after is not None:
      params["after"] = after
    data: dict[str, Any] = {}
    for attempt in range(max_retries):
      try:
        resp = sess.get(seg_url, params=params, timeout=timeout)
        if resp.status_code == 429:
          time.sleep(3 * (attempt + 1))
          continue
        resp.raise_for_status()
        data = resp.json()
        break
      except Exception:
        if attempt == max_retries - 1:
          raise
        time.sleep(2 * (attempt + 1))
    segs = data.get("segments") or []
    all_segs.extend(segs)
    nxt = data.get("next")
    if nxt is None or not segs:
      break
    after = nxt
    if delay_s:
      time.sleep(delay_s)

  try:
    info = fetch_node_info(doc_path, cache_dir=cache_dir, session=sess)
  except Exception:
    info = {}

  doc: dict[str, Any] = {
    "path": doc_path,
    "title": info.get("title") or "",
    "lang": info.get("lang") or "",
    "edition": info.get("edition") or "",
    "license": info.get("license") or "",
    "sources": info.get("sources") or [],
    "passages": all_segs,
  }
  if cache_path is not None:
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    cache_path.write_text(json.dumps(doc, ensure_ascii=False), encoding="utf-8")
  return doc


def fetch_doc_json(
  doc_path_or_url: str,
  *,
  cache_dir: str | Path | None = DEFAULT_CACHE_DIR,
  force: bool = False,
  delay_s: float = 0.12,
  session: requests.Session | None = None,
  paginated_fallback: bool = True,
) -> dict[str, Any]:
  """Fetch and optionally cache ``/api/v1/nodes/{doc_path}/content?format=json``.

  Automatically falls back to paginated ``/api/segments/{doc_path}`` when the
  monolithic JSON stream times out or truncates (e.g., 40+ MB multi-volume works).
  """
  doc_path = doc_path_from_url(doc_path_or_url)
  safe_name = doc_path.replace("/", "_")
  cache_path = Path(cache_dir) / "json" / f"{safe_name}.json" if cache_dir is not None else None
  try:
    raw = fetch_url_cached(
      api_content_url(doc_path, fmt="json"),
      cache_path=cache_path,
      session=session,
      force=force,
      delay_s=delay_s,
      min_bytes=20,
    )
    return json.loads(raw)
  except (
    requests.exceptions.ChunkedEncodingError,
    requests.exceptions.Timeout,
    requests.exceptions.ConnectionError,
    json.JSONDecodeError,
  ) as exc:
    if not paginated_fallback:
      raise
    logging.warning("Monolithic content JSON failed for %s (%s); falling back to paginated /api/segments.", doc_path, exc)
    return fetch_doc_segments_paginated(
      doc_path,
      cache_dir=cache_dir,
      force=True,
      session=session,
    )


def _infer_is_english(url: str, md_text: str) -> bool:
  return "~en" in url or "- **Language:** English" in (md_text[:1000] if md_text else "")


def _pending_leaf_urls(
  entries: Sequence[tuple[str, str]],
  parent_url: str,
  passages: dict[str, list[str]],
  visited: set[str],
) -> list[str]:
  cur_doc = doc_path_from_url(parent_url)
  pending: list[str] = []
  for label, child_u in entries:
    c_md = passage_md_url(child_u)
    if c_md in visited:
      continue
    label_id = normalize_passage_id(label.split()[0]) if label.split() else ""
    c_path = doc_path_from_url(child_u)
    rel_loc = c_path[len(cur_doc) + 1 :] if c_path.startswith(cur_doc + ".") else c_path.rsplit(".", 1)[-1]
    rel_id = normalize_passage_id(rel_loc)
    if (label_id and label_id in passages) or (rel_id and rel_id in passages):
      continue
    pending.append(c_md)
  return pending


def fetch_md_tree_passages(
  root_urls: str | Sequence[str],
  *,
  is_english: bool | None = None,
  cache_dir: str | Path | None = None,
  force: bool = False,
  delay_s: float = 0.12,
  max_pages: int = 500,
  session: requests.Session | None = None,
) -> dict[str, list[str]]:
  """Recursively fetch ``?format=md`` Pramāṇa pages without 200-passage truncation.

  Follows ``## Contents`` subtree/sub-range links automatically whenever a page has no
  inline passages, carries section/sub-range counts (``— N parts/passages``), or hits
  indike's truncation marker (``_First K of N passages.``). Also follows ``- [Next: ...]``
  navigation links if a page is truncated without a ``## Contents`` breakdown.
  """
  roots = [passage_md_url(root_urls)] if isinstance(root_urls, str) else [passage_md_url(u) for u in root_urls]
  queue: collections.deque[str] = collections.deque(roots)
  visited: set[str] = set()
  passages: dict[str, list[str]] = {}
  sess = session or requests.Session()

  while queue:
    url = queue.popleft()
    if url in visited:
      continue
    if len(visited) >= max_pages:
      logging.warning("Stopping indike ?format=md traversal at max_pages=%d", max_pages)
      break
    visited.add(url)

    doc_slug = doc_path_from_url(url).replace("/", "_")
    cache_fp = Path(cache_dir) / f"{doc_slug}.md" if cache_dir is not None else None
    md_text = fetch_url_cached(url, cache_path=cache_fp, session=sess, force=force, delay_s=delay_s)

    page_en = _infer_is_english(url, md_text) if is_english is None else is_english
    contents_entries, has_part_counts = _extract_contents_entries(md_text)
    contents_urls = [u for _, u in contents_entries]
    inline = parse_indike_md_passages(md_text, is_english=page_en)
    truncated = is_md_truncated(md_text)

    if contents_urls and (has_part_counts or not inline):
      child_md_urls = [passage_md_url(u) for u in contents_urls if passage_md_url(u) not in visited]
      queue.extendleft(reversed(child_md_urls))
      continue

    passages.update(inline)
    if not truncated:
      continue

    if contents_entries:
      pending = _pending_leaf_urls(contents_entries, url, passages, visited)
      queue.extendleft(reversed(pending))
    else:
      nxt = extract_next_passage_url(md_text)
      if nxt:
        nxt_md = passage_md_url(nxt)
        if nxt_md not in visited:
          queue.appendleft(nxt_md)
      else:
        logging.warning("Truncated indike page without Contents or Next link: %s", url)

  return passages


def fetch_doc_passages(
  doc_path_or_url: str,
  *,
  cache_dir: str | Path | None = DEFAULT_CACHE_DIR,
  is_english: bool | None = None,
  force: bool = False,
  delay_s: float = 0.12,
  prefer_api: bool = True,
  session: requests.Session | None = None,
) -> dict[str, list[str]]:
  """Fetch all passages for a Pramāṇa document, preferring the untruncated JSON API with ``?format=md`` fallback."""
  sess = session or requests.Session()
  if prefer_api:
    try:
      payload = fetch_doc_json(
        doc_path_or_url,
        cache_dir=cache_dir,
        force=force,
        delay_s=delay_s,
        session=sess,
      )
      parsed = parse_doc_json_passages(payload, is_english=is_english)
      if parsed:
        return parsed
    except (requests.RequestException, ValueError) as exc:
      logging.info("Falling back to ?format=md tree crawl for %s (%s)", doc_path_or_url, exc)

  md_cache = Path(cache_dir) / "md" if cache_dir is not None else None
  return fetch_md_tree_passages(
    doc_path_or_url,
    is_english=is_english,
    cache_dir=md_cache,
    force=force,
    delay_s=delay_s,
    session=sess,
  )


@dataclasses.dataclass(frozen=True)
class IndikePassage:
  """One Pramāṇa text unit together with its scoped Markdown footnotes."""

  loc: str
  section: str
  kind: str
  prose: str
  notes: tuple[tuple[str, str], ...] = ()
  title: str = ""

  def rendered_markdown(self) -> str:
    """Return formatted Markdown prose with ``define_footnotes_near_use`` defs attached."""
    text = self.prose.strip()
    if not self.notes:
      return text
    defs_txt = "\n\n".join(f"[^{fid}]: {body}" for fid, body in self.notes)
    combined = f"{text}\n\n{defs_txt}" if text else defs_txt
    return footnote_helper.define_footnotes_near_use(combined, preserve_ids=True).strip()


def _sanitize_note_id(raw_id: str) -> str:
  return re.sub(r"[^A-Za-z0-9_]+", "_", raw_id).strip("_")


def clean_sacred_texts_passage(raw_text: str, loc: str, *, work_tag: str = "j") -> tuple[str, list[tuple[str, str]]]:
  """Strip Sacred-Texts page markers and extract inline footnote dumps into scoped footnotes."""
  txt = re.sub(r"\{\s*(?:footnote\s+)?p\.\s*\d+\s*\}", " ", raw_text or "")
  txt = txt.replace("{sic}", "[sic]").replace("Be] fruits", "Bel fruits")
  notes: list[tuple[str, str]] = []

  # Handle known Sacred-Texts unclosed/mid-sentence splice patterns cleanly:
  # 1) Closed inline bracketed footnote blocks (`\n[22, 23. ...]`)
  # 2) Unclosed bracketed chapter-note splices (`\n[20, ...\nLXI. ...` or `\nTaitt. Ârany....]`)
  patterns = [
    re.compile(r"\n\[(?:\d|[LXVI]+[.,])[^\]]*\]"),
    re.compile(r"\n\[20,[^\n]*\nLXI\.[^\n]*"),
    re.compile(r"\nTaitt\.\s+Ârany\.[^\n]*\nXXIX\.[^\n]*\n1\.[^\]]*\]"),
    re.compile(r"\s+laws,\s+which is conducive to happiness,[^\]]*\]"),
  ]
  for pat in patterns:
    def _capture(match: re.Match[str]) -> str:
      note_txt = re.sub(r"\s+", " ", match.group(0).strip().strip("[]")).strip()
      if note_txt:
        nid = _sanitize_note_id(f"{work_tag}_{loc}_fn{len(notes) + 1}")
        notes.append((nid, clean_indike_en_line(note_txt)))
        return " "
      return " "

    txt = pat.sub(_capture, txt)

  # Collapse internal linebreaks created by page/footnote splices cleanly
  lines = [clean_indike_en_line(ln) for ln in txt.splitlines() if ln.strip()]
  joined = " ".join(lines)
  joined = re.sub(r"\s{2,}", " ", joined).strip()
  if notes:
    markers = " ".join(f"[^{nid}]" for nid, _ in notes)
    joined = f"{joined} {markers}".strip()
  return joined, notes


def split_inline_numbered_passages(
  items: Sequence[IndikePassage],
) -> list[IndikePassage]:
  """Split concatenated Sacred-Texts sūtras (e.g. ``60.6`` containing ``7. .. 26.``) monotonically."""
  out: list[IndikePassage] = []
  last_num = 0
  # Fix OCR digit-space like `2 7. ` / `2 1. ` before scanning split points
  spaced_num_re = re.compile(r"(?m)(?:^|(?<=[\s;\n]))(\d)\s+(\d\.\s+)")

  for item in items:
    loc = item.loc
    sec = item.section
    m_num = re.match(rf"^{re.escape(sec)}\.(\d+)(?:\.p(\d+))?$", loc)
    if not m_num:
      out.append(item)
      continue
    cur_num = int(m_num.group(1))
    is_part = m_num.group(2) is not None
    if not is_part and cur_num > last_num:
      last_num = cur_num

    # Strip footnotes temporarily so note citations (`1. Kâthaka`, `3. ...`) don't trigger splits
    text = item.prose
    fn_tail = ""
    m_fn_tail = re.search(r"(\s+(?:\[\^[^\]]+\]\s*)+)$", text)
    if m_fn_tail:
      fn_tail = m_fn_tail.group(1).strip()
      text = text[: m_fn_tail.start()].rstrip()

    text = spaced_num_re.sub(r"\1\2", text)
    # Match numbered boundaries like ` 7. Nor...`, ` 10. Again...`, ` 90. And...` (OCR `20.`)
    # Avoid matching verse citations inside parentheses/cross-references (`Gaut. XII, 1.`)
    cand_re = re.compile(r"(?:^|(?<=[\s;.\":'\)]))(\d{1,3})\.\s+(?=[A-Z('\u2018\u201c])")
    matches = list(cand_re.finditer(text))
    if not matches:
      out.append(item)
      continue

    splits: list[tuple[int, int, int]] = []  # (char_start, match_end, assigned_num)
    expected = last_num
    for m in matches:
      val = int(m.group(1))
      # Recover known Sacred-Texts OCR digit corruptions cleanly in sequence (`10.` -> `16`, `90.` -> `20`)
      if val == 90 and expected == 19:
        val = 20
      elif val == 10 and expected == 15:
        val = 16
      # Allow exact +1..+4 monotonic advance (skipping missing/omitted verse numbers like `9, 10`)
      if m.start() == 0 and is_part:
        splits.append((m.start(), m.end(), val))
        expected = val
      elif val > expected and val - expected <= 4 and m.start() > 0:
        # Guard against short chapter cross-references inside parens
        before_paren = text[: m.start()].count("(") - text[: m.start()].count(")")
        if before_paren == 0:
          splits.append((m.start(), m.end(), val))
          expected = val

    if not splits:
      out.append(item)
      continue

    pieces: list[IndikePassage] = []
    # Leading text before the first inline split belongs to `cur_num` (unless `splits[0]` is at 0)
    if splits[0][0] > 0:
      head = text[: splits[0][0]].strip()
      if head:
        pieces.append(
          IndikePassage(
            loc=f"{sec}.{cur_num}",
            section=sec,
            kind=item.kind,
            prose=head,
            notes=(),
            title=item.title,
          )
        )
    for idx, (_, m_end, anum) in enumerate(splits):
      end_pos = splits[idx + 1][0] if idx + 1 < len(splits) else len(text)
      seg = text[m_end:end_pos].strip()
      if seg:
        pieces.append(
          IndikePassage(
            loc=f"{sec}.{anum}",
            section=sec,
            kind=item.kind,
            prose=seg,
            notes=(),
            title=item.title,
          )
        )
      last_num = max(last_num, anum)

    if pieces:
      if fn_tail and item.notes:
        last_p = pieces[-1]
        pieces[-1] = dataclasses.replace(
          last_p,
          prose=f"{last_p.prose} {fn_tail}".strip(),
          notes=item.notes,
        )
      elif item.notes:
        pieces[0] = dataclasses.replace(pieces[0], notes=item.notes)
      out.extend(pieces)
    else:
      out.append(item)

  return out


def extract_jolly_passages(
  payload: dict[str, Any],
  *,
  work_tag: str = "j",
  clean_sacred_texts_artifacts: bool = True,
) -> dict[str, list[IndikePassage]]:
  """Group Pramāṇa ``/content?format=json`` passages by section with scoped notes attached."""
  raw_entries = payload.get("passages") or []
  by_sec_verses: dict[str, list[IndikePassage]] = collections.OrderedDict()
  chapter_titles: dict[str, str] = {}
  notes_by_parent: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)
  chapter_orphan_notes: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)

  verse_locs = {
    str(e.get("loc") or "").strip()
    for e in raw_entries
    if isinstance(e, dict) and e.get("kind") in ("verse", "prose") and e.get("text")
  }

  for entry in raw_entries:
    if not isinstance(entry, dict):
      continue
    loc = str(entry.get("loc") or "").strip()
    kind = str(entry.get("kind") or "").strip()
    raw_txt = entry.get("text")
    sec = loc.split(".", 1)[0] if loc else ""
    if kind == "chapter":
      chapter_titles[loc] = str(entry.get("title") or "").strip()
      by_sec_verses.setdefault(loc, [])
      continue
    if raw_txt is None:
      continue
    if kind == "note":
      note_txt = " ".join(clean_indike_en_line(ln) for ln in str(raw_txt).splitlines() if ln.strip())
      if not note_txt:
        continue
      nid = _sanitize_note_id(f"{work_tag}_{loc}")
      if ".n" in loc:
        parent_loc = loc.rsplit(".n", 1)[0]
      else:
        parent_loc = loc
      if parent_loc in verse_locs:
        notes_by_parent[parent_loc].append((nid, note_txt))
      else:
        chapter_orphan_notes[sec].append((nid, note_txt))
      continue

    if clean_sacred_texts_artifacts:
      prose, inline_notes = clean_sacred_texts_passage(str(raw_txt), loc, work_tag=work_tag)
    else:
      prose = " ".join(clean_indike_en_line(ln) for ln in str(raw_txt).splitlines() if ln.strip())
      inline_notes = []
    if not prose:
      continue
    by_sec_verses.setdefault(sec, []).append(
      IndikePassage(
        loc=loc,
        section=sec,
        kind=kind,
        prose=prose,
        notes=tuple(inline_notes),
        title=chapter_titles.get(sec, ""),
      )
    )

  # Attach separated `kind == "note"` entries cleanly to their parent verse (or section head)
  out: dict[str, list[IndikePassage]] = collections.OrderedDict()
  for sec, items in by_sec_verses.items():
    enriched: list[IndikePassage] = []
    for idx, item in enumerate(items):
      attached = list(item.notes)
      if idx == 0 and sec in chapter_orphan_notes:
        attached.extend(chapter_orphan_notes[sec])
      if item.loc in notes_by_parent:
        attached.extend(notes_by_parent[item.loc])
      if len(attached) > len(item.notes):
        new_notes = tuple(attached[len(item.notes) :])
        markers = " ".join(f"[^{nid}]" for nid, _ in new_notes)
        prose_with_markers = f"{item.prose} {markers}".strip()
        item = dataclasses.replace(item, prose=prose_with_markers, notes=tuple(attached))
      enriched.append(item)
    if clean_sacred_texts_artifacts and enriched:
      enriched = split_inline_numbered_passages(enriched)
    out[sec] = enriched
  return out


def format_attribution_details(
  payload: dict[str, Any],
  *,
  summary_prefix: str = GEMINI_SUMMARY_TITLE,
  fallback_edition: str = "",
) -> str:
  """Return a collapsible ``<summary_prefix> - विस्तारः (द्रष्टुं नोद्यम्)`` attribution block."""
  attr = extract_source_attribution(payload)
  edition = attr["edition"] or fallback_edition or attr["title"]
  url = attr["url"] or f"{BASE_URL}/{attr['path']}"
  lic = attr["license"] or "Public domain"
  return (
    f"<details><summary>{summary_prefix} - विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n"
    f"{edition} ([Pramāṇa (`{attr['path']}`)]({url}), {lic}).\n"
    "</details>"
  )


def format_jolly_attribution(payload: dict[str, Any], *, fallback_edition: str = "") -> str:
  """Return a collapsible ``Jolly - विस्तारः (द्रष्टुं नोद्यम्)`` Markdown attribution block."""
  return format_attribution_details(
    payload, summary_prefix="Jolly", fallback_edition=fallback_edition
  )


_INDIKE_SA_COLOPHON_RE = re.compile(
  r"^(?:\.\.\s*)?(?:it[iy]\s+[^\n]*(?:adhyāy|aghyāy|mahāpurāṇe|purāṇe|samāpt(?:a[mṃḥā]?|iḥ))|ityanukramaṇikā|samāptam|samāptaṃ)",
  re.I,
)
_SPURIOUS_EN_COLOPHON_RE = re.compile(
  r"(?:\n|\s+/\s+)Thus ends the [^\n]*\bchapter\b[^\n]*$",
  re.I,
)
_DEV_SPEAKER_FIRST_LINE_RE = re.compile(
  r"^(?:॥\s*)?(?:\(\s*)?[\u0900-\u097f\s\-–—]{1,42}"
  r"(?:उवाच|ोवाच|्युवाच|रुवाच|नुवाच|उषाच|ऊचुः|उचुः|्यूचुः|ऊचतुः|वूचतुः)"
  r"(?:\s*\))?\s*[।॥]?\s*$"
)
_EN_TRAILING_SPEAKER_RE = re.compile(
  r"(?:[ \t]*\n)([^\n]{2,55}\b(?:said|spoke|replied|asked):)\s*$",
  re.I,
)


def _chapter_key_for_parts(parts: Sequence[str], chapter_depth: int) -> str:
  if chapter_depth <= 1:
    return parts[0]
  if len(parts) >= chapter_depth and all(not seg.startswith("p") for seg in parts[:chapter_depth]):
    return ".".join(parts[:chapter_depth])
  return parts[0]


def group_indike_bilingual_chapters(
  sa_payload: dict[str, Any],
  en_payload: dict[str, Any],
  *,
  chapter_depth: int = 1,
  chapter_key_fn: Callable[[Sequence[str]], str] | None = None,
  skip_colophons: bool = True,
  skip_notes: bool = True,
  skip_nested_duplicate_chapters: bool = True,
) -> dict[str, list[tuple[str, str, str]]]:
  """Pair Sanskrit and translation ``/content?format=json`` payloads by chapter key.

  Use ``chapter_depth=1`` for flat chaptered works (``ch.verse``, e.g. Varāha/Agni),
  ``chapter_depth=2`` for multi-part/khaṇḍa works (``part.ch.verse``, e.g.
  Kūrma/Vāyu/Brahmāṇḍa/Padma), or pass ``chapter_key_fn(parts)`` for mixed-depth
  hierarchies (e.g. Śiva Purāṇa). Returns ``chapter_key -> [(loc, sa_text, en_text), ...]``,
  dropping colophon entries, apparatus notes (``kind == "note"``), duplicate nested
  sub-chapters (e.g. ``97.98.*`` when ``98`` is its own chapter), and spurious trailing
  ``Thus ends the ... chapter`` lines absent from the Sanskrit source.
  """
  sa_passages = sa_payload.get("passages") or []
  en_passages = en_payload.get("passages") or []
  key_of = (
    chapter_key_fn
    if chapter_key_fn is not None
    else (lambda parts: _chapter_key_for_parts(parts, chapter_depth))
  )
  all_chs = {
    key_of(str(p.get("loc") or "").split("."))
    for p in sa_passages
    if isinstance(p, dict) and p.get("loc")
  }
  en_by_loc = {
    str(p.get("loc") or "").strip(): str(p.get("text") or "")
    for p in en_passages
    if isinstance(p, dict) and p.get("loc") and p.get("text") is not None
  }

  by_ch: dict[str, list[tuple[str, str, str]]] = collections.OrderedDict()
  for p in sa_passages:
    if not isinstance(p, dict):
      continue
    loc = str(p.get("loc") or "").strip()
    raw_sa = p.get("text")
    if not loc or raw_sa is None:
      continue
    if skip_notes and p.get("kind") == "note":
      continue
    parts = loc.split(".")
    ch = key_of(parts)
    if skip_nested_duplicate_chapters and chapter_key_fn is None and len(parts) >= chapter_depth + 2:
      if not parts[chapter_depth + 1].startswith("p"):
        nested_ch = (
          parts[1]
          if chapter_depth == 1
          else ".".join([*parts[: chapter_depth - 1], parts[chapter_depth]])
        )
        if nested_ch in all_chs and nested_ch != ch:
          continue
    sa_txt = str(raw_sa).strip()
    if not sa_txt:
      continue
    if skip_colophons and (p.get("kind") == "colophon" or _INDIKE_SA_COLOPHON_RE.match(sa_txt)):
      continue
    en_txt = en_by_loc.get(loc, "").strip()
    if not en_txt:
      continue
    if "iti " not in sa_txt.lower() and "adhyāya" not in sa_txt.lower():
      en_txt = _SPURIOUS_EN_COLOPHON_RE.sub("", en_txt).strip()
    by_ch.setdefault(ch, []).append((loc, sa_txt, en_txt))
  return by_ch


def _norm_sanskrit_skeleton(text: str) -> str:
  from indic_transliteration import sanscript

  if re.search(r"[\u0900-\u097f]", text):
    slp = sanscript.transliterate(text, sanscript.DEVANAGARI, sanscript.SLP1)
  else:
    slp = sanscript.transliterate(text.lower().replace("ṁ", "ṃ"), sanscript.IAST, sanscript.SLP1)
  slp = re.sub(r"[^a-zA-Z]", "", slp).lower()
  slp = re.sub(r"[mn]", "n", slp)
  slp = re.sub(r"[szh]", "s", slp)
  slp = slp.replace("b", "v")
  return re.sub(r"(.)\1+", r"\1", slp)


def _char_ngrams(s: str, k: int = 4) -> set[str]:
  if len(s) < k:
    return {s} if s else set()
  return {s[idx : idx + k] for idx in range(len(s) - k + 1)}


def align_mula_blocks_to_indike_sa(
  local_mulas: Sequence[str],
  indike_items: Sequence[tuple[str, str, str]],
) -> tuple[list[tuple[list[int], list[int]]], list[int], list[int]]:
  """Monotonically align local ``मूलम्`` blocks against Pramāṇa Sanskrit passages.

  Supports ``1:1``, ``m:1`` (fine local prose/split-verse blocks inside one Pramāṇa
  passage), ``1:k`` (merged multi-verse local block covering multiple Pramāṇa passages),
  and clean skips on either side.

  Returns ``(aligned_groups, unmatched_local_indices, unmatched_indike_indices)``.
  """
  m_len, n_len = len(local_mulas), len(indike_items)
  if m_len == 0 or n_len == 0:
    return [], list(range(m_len)), list(range(n_len))

  l_grams = [_char_ngrams(_norm_sanskrit_skeleton(mu)) for mu in local_mulas]
  i_grams = [_char_ngrams(_norm_sanskrit_skeleton(sa)) for _, sa, _ in indike_items]

  cov_l = [[0.0] * n_len for _ in range(m_len)]
  cov_i = [[0.0] * n_len for _ in range(m_len)]
  f1 = [[0.0] * n_len for _ in range(m_len)]
  for i in range(m_len):
    lg = l_grams[i]
    if not lg:
      continue
    for j in range(n_len):
      ig = i_grams[j]
      if not ig:
        continue
      inter = len(lg & ig)
      if inter:
        cl = inter / len(lg)
        ci = inter / len(ig)
        cov_l[i][j] = cl
        cov_i[i][j] = ci
        f1[i][j] = 2.0 * cl * ci / (cl + ci)

  neg = -1e9
  dp = [[neg] * (n_len + 1) for _ in range(m_len + 1)]
  back: list[list[tuple[int, int, str] | None]] = [[None] * (n_len + 1) for _ in range(m_len + 1)]
  dp[0][0] = 0.0

  for i in range(m_len + 1):
    for j in range(n_len + 1):
      cur = dp[i][j]
      if cur <= neg / 2:
        continue
      if i < m_len:
        v = cur - 0.35
        if v > dp[i + 1][j]:
          dp[i + 1][j] = v
          back[i + 1][j] = (i, j, "skip_L")
      if j < n_len:
        v = cur - 0.10
        if v > dp[i][j + 1]:
          dp[i][j + 1] = v
          back[i][j + 1] = (i, j, "skip_I")
      if i < m_len and j < n_len:
        if max(cov_l[i][j], cov_i[i][j]) >= 0.25:
          sc = 2.0 * f1[i][j] + 0.6 * max(cov_l[i][j], cov_i[i][j])
          v = cur + sc
          if v > dp[i + 1][j + 1]:
            dp[i + 1][j + 1] = v
            back[i + 1][j + 1] = (i, j, "match")
        if cov_l[i][j] >= 0.30:
          acc = cov_l[i][j]
          cov_i_sum = cov_i[i][j]
          for m_cnt in range(2, min(m_len - i + 1, 96)):
            cl = cov_l[i + m_cnt - 1][j]
            if cl < 0.25:
              break
            acc += cl
            cov_i_sum += cov_i[i + m_cnt - 1][j]
            v = cur + 1.5 * acc + 0.5 * min(1.0, cov_i_sum)
            if v > dp[i + m_cnt][j + 1]:
              dp[i + m_cnt][j + 1] = v
              back[i + m_cnt][j + 1] = (i, j, "match")
        if cov_i[i][j] >= 0.30:
          acc = cov_i[i][j]
          cov_l_sum = cov_l[i][j]
          for k_cnt in range(2, min(n_len - j + 1, 20)):
            ci = cov_i[i][j + k_cnt - 1]
            if ci < 0.25:
              break
            acc += ci
            cov_l_sum += cov_l[i][j + k_cnt - 1]
            v = cur + 1.5 * acc + 0.5 * min(1.0, cov_l_sum)
            if v > dp[i + 1][j + k_cnt]:
              dp[i + 1][j + k_cnt] = v
              back[i + 1][j + k_cnt] = (i, j, "match")

  groups: list[tuple[list[int], list[int]]] = []
  unmatched_l: list[int] = []
  unmatched_i: list[int] = []
  ci, cj = m_len, n_len
  while ci > 0 or cj > 0:
    step = back[ci][cj]
    assert step is not None
    pi, pj, op = step
    if op == "match":
      groups.append((list(range(pi, ci)), list(range(pj, cj))))
    elif op == "skip_L":
      unmatched_l.append(pi)
    elif op == "skip_I":
      unmatched_i.append(pj)
    ci, cj = pi, pj
  groups.reverse()
  unmatched_l.reverse()
  unmatched_i.reverse()
  return groups, unmatched_l, unmatched_i


def resolve_translations_for_mula_blocks(
  local_mulas: Sequence[str],
  indike_items: Sequence[tuple[str, str, str]],
  *,
  is_english: bool = True,
) -> tuple[list[str], dict[str, int]]:
  """Resolve one formatted Pramāṇa translation string per local ``मूलम्`` block.

  Uses Sanskrit-to-Sanskrit monotonic DP for ``1:1`` / ``1:k`` / ``m:1`` grouping, then
  splits ``m:1`` English passages across fine local blocks via
  :func:`doc_curation.llm.proofreader.translation_aligner.align_cores_to_formatted_translation`
  with speaker-line (``... said:``) boundary snapping.
  """
  from doc_curation.llm.proofreader.translation_aligner import align_cores_to_formatted_translation

  groups, unmatched_l, unmatched_i = align_mula_blocks_to_indike_sa(local_mulas, indike_items)
  out = [""] * len(local_mulas)
  stats = {
    "local_blocks": len(local_mulas),
    "indike_passages": len(indike_items),
    "matched_1_to_1": 0,
    "matched_m_to_1": 0,
    "matched_1_to_k": 0,
    "unmatched_local": len(unmatched_l),
    "unmatched_indike": len(unmatched_i),
  }

  for l_idxs, i_idxs in groups:
    formatted_parts = [
      format_indike_en_block(indike_items[j][2].splitlines(), is_english=is_english)
      for j in i_idxs
    ]
    combined_en = "\n\n".join(p for p in formatted_parts if p).strip()
    if not combined_en:
      continue
    if len(l_idxs) == 1:
      out[l_idxs[0]] = combined_en
      if len(i_idxs) == 1:
        stats["matched_1_to_1"] += 1
      else:
        stats["matched_1_to_k"] += 1
      continue

    stats["matched_m_to_1"] += 1
    cores = [local_mulas[i] for i in l_idxs]
    pieces = align_cores_to_formatted_translation(cores, combined_en)
    # Snap trailing `... said:` lines onto the start of the next block when that block
    # begins with a Sanskrit speaker introducer (`प्रेता ऊचुः ॥`, `श्रीवराह उवाच ॥`, etc.).
    for k in range(1, len(cores)):
      first_sa_ln = (cores[k].strip().splitlines() or [""])[0].strip()
      if _DEV_SPEAKER_FIRST_LINE_RE.fullmatch(first_sa_ln) and pieces[k - 1]:
        m_spk = _EN_TRAILING_SPEAKER_RE.search(pieces[k - 1])
        if m_spk:
          spk_en = m_spk.group(1).strip()
          pieces[k - 1] = pieces[k - 1][: m_spk.start()].rstrip()
          pieces[k] = f"{spk_en}  \n{pieces[k]}".strip() if pieces[k] else spk_en
    for i_local, piece in zip(l_idxs, pieces):
      out[i_local] = piece.strip()

  return out, stats


def interleave_indike_translation_into_markdown(
  md_text: str,
  indike_items: Sequence[tuple[str, str, str]],
  *,
  summary_title: str = GEMINI_SUMMARY_TITLE,
  wrap_sarvash_tikah: bool = True,
  is_english: bool = True,
) -> tuple[str, dict[str, int]]:
  """Insert or idempotently update Pramāṇa translation blocks above ``मूलम्`` and optionally
  wrap each cluster's post-presentation blocks in ``<details><summary>सर्वाष् टीकाः</summary>``."""
  from doc_curation.md.content_processor.commentary import helper as commentary_helper
  from doc_curation.md.content_processor.details import common as details_common

  mula_blocks = details_common.parse_details(
    md_text,
    title_pattern=r"^मूलम्$",
    skip_js_includes=True,
    recursive=True,
    require_summary=True,
  )
  if not mula_blocks:
    return md_text, {
      "local_blocks": 0,
      "indike_passages": len(indike_items),
      "matched_1_to_1": 0,
      "matched_m_to_1": 0,
      "matched_1_to_k": 0,
      "unmatched_local": 0,
      "unmatched_indike": len(indike_items),
      "inserted": 0,
    }

  local_mulas = [b.body.strip() for b in mula_blocks]
  translations, stats = resolve_translations_for_mula_blocks(
    local_mulas, indike_items, is_english=is_english
  )

  existing_tr = details_common.parse_details(
    md_text,
    title_pattern=rf"^{re.escape(summary_title)}$",
    skip_js_includes=True,
    recursive=True,
    require_summary=True,
  )
  # Map end-offset -> existing translation block sitting immediately before a मूलम् block.
  tr_by_end = {b.end: b for b in existing_tr}

  edits: list[tuple[int, int, str]] = []
  inserted = 0
  for blk, tr_body in zip(mula_blocks, translations):
    if not tr_body:
      continue
    new_block = format_translation_details_block(tr_body, summary_title=summary_title)
    # Check whether an existing block with `summary_title` sits directly before `blk.start`.
    prev_ws_start = blk.start
    while prev_ws_start > 0 and md_text[prev_ws_start - 1] in " \t\r\n":
      prev_ws_start -= 1
    prev_tr = tr_by_end.get(prev_ws_start)
    if prev_tr is not None:
      edits.append((prev_tr.start, prev_tr.end, new_block))
    else:
      edits.append((blk.start, blk.start, f"{new_block}\n\n"))
    inserted += 1

  updated = md_text
  for s, e, repl in sorted(edits, key=lambda x: x[0], reverse=True):
    updated = f"{updated[:s]}{repl}{updated[e:]}"

  if wrap_sarvash_tikah:
    updated = commentary_helper.wrap_vedic_details(updated)

  stats["inserted"] = inserted
  return updated, stats


_FRONTMATTER_RE = re.compile(r"^(?:\+\+\+.*?\n\+\+\+|---.*?\n---)[ \t]*\n?", re.S)


def _split_bare_markdown_to_vipra_mula(md_text: str) -> str:
  from doc_curation.llm.proofreader.block_splitter import text_to_vipra_mula_blocks

  m = _FRONTMATTER_RE.match(md_text)
  fm = m.group(0) if m else ""
  body = md_text[len(fm) :]
  if not body.strip():
    return md_text
  converted = text_to_vipra_mula_blocks(body)
  converted = re.sub(r"(?m)^[ \t]+(?=</?(?:details|summary)\b)", "", converted)
  return f"{fm}{converted}\n" if not converted.endswith("\n") else f"{fm}{converted}"


def interleave_indike_work_into_dir(
  sa_doc_path: str,
  en_doc_path: str,
  root_dir: str | Path,
  *,
  chapter_key_fn: Callable[[Path, Path], str | None],
  chapter_depth: int = 1,
  indike_chapter_key_fn: Callable[[Sequence[str]], str] | None = None,
  file_filter: Callable[[Path, Path], bool] | None = None,
  recursive: bool = True,
  skip_colophons: bool = False,
  skip_notes: bool = True,
  khanda_fallback: bool = True,
  fallback_threshold: float = 0.75,
  fallback_min_coverage: float = 0.35,
  fallback_pool_key_fn: Callable[[str], str] | None = None,
  split_bare_files: bool = False,
  add_verse_ids: bool = True,
  summary_title: str = GEMINI_SUMMARY_TITLE,
  attribution_index_path: str | Path | None = None,
  wrap_sarvash_tikah: bool = True,
  is_english: bool = True,
  cache_dir: str | Path | None = DEFAULT_CACHE_DIR,
  sa_payload: dict[str, Any] | None = None,
  en_payload: dict[str, Any] | None = None,
  dry_run: bool = False,
) -> dict[str, Any]:
  """Interleave a Pramāṇa bilingual translation work across a Markdown chapter tree.

  Optionally splits bare Sanskrit chapters via ``text_to_vipra_mula_blocks``, uses
  4-gram Sanskrit overlap fallback within the same khaṇḍa/section whenever a chapter
  key is absent or matches below ``fallback_threshold``, adds verse IDs to
  ``विश्वास-प्रस्तुतिः`` headers, and appends a collapsible attribution block to
  ``attribution_index_path``.
  """
  from doc_curation.md.content_processor.commentary import helper as commentary_helper
  from doc_curation.md.content_processor.details import common as details_common

  sa_json = sa_payload if sa_payload is not None else fetch_doc_json(sa_doc_path, cache_dir=cache_dir)
  en_json = en_payload if en_payload is not None else fetch_doc_json(en_doc_path, cache_dir=cache_dir)
  by_ch = group_indike_bilingual_chapters(
    sa_json,
    en_json,
    chapter_depth=chapter_depth,
    chapter_key_fn=indike_chapter_key_fn,
    skip_colophons=skip_colophons,
    skip_notes=skip_notes,
  )

  def _default_pool_key(ch_key: str) -> str:
    return ch_key.rsplit(".", 1)[0] if "." in ch_key else ""

  pool_key_of = fallback_pool_key_fn or _default_pool_key
  keys_by_pool: dict[str, list[str]] = {}
  ch_grams: dict[str, set[str]] = {}
  if khanda_fallback:
    for ck, items in by_ch.items():
      keys_by_pool.setdefault(pool_key_of(ck), []).append(ck)
      g: set[str] = set()
      for _, sa_txt, _ in items:
        g |= _char_ngrams(_norm_sanskrit_skeleton(sa_txt))
      ch_grams[ck] = g

  root = Path(root_dir)
  candidates = sorted(root.rglob("*.md") if recursive else root.glob("*.md"))
  mds = [
    p
    for p in candidates
    if p.name != "_index.md" and (file_filter is None or file_filter(root, p))
  ]

  stats: dict[str, Any] = {
    "files": 0,
    "split_bare": 0,
    "local_blocks": 0,
    "inserted": 0,
    "matched_1_to_1": 0,
    "matched_m_to_1": 0,
    "matched_1_to_k": 0,
    "unmatched_local": 0,
    "unmatched_indike": 0,
    "fallback_used": 0,
    "skipped_no_mula": 0,
    "low_files": [],
  }

  for f in mds:
    ch_key = chapter_key_fn(root, f)
    if ch_key is None:
      continue
    src = f.read_text(encoding="utf-8")
    was_split = False
    if split_bare_files and "<summary>मूलम्</summary>" not in src:
      src = _split_bare_markdown_to_vipra_mula(src)
      if "<summary>मूलम्</summary>" in src:
        stats["split_bare"] += 1
        was_split = True
    if "<summary>मूलम्</summary>" not in src:
      stats["skipped_no_mula"] += 1
      stats["low_files"].append((str(f.relative_to(root)), ch_key, "NO_MULA"))
      continue

    best_out: str | None = None
    best_st: dict[str, int] | None = None
    if ch_key in by_ch:
      best_out, best_st = interleave_indike_translation_into_markdown(
        src,
        by_ch[ch_key],
        summary_title=summary_title,
        wrap_sarvash_tikah=wrap_sarvash_tikah,
        is_english=is_english,
      )

    needs_fb = khanda_fallback and (
      best_st is None
      or (best_st["local_blocks"] > 0 and best_st["inserted"] / best_st["local_blocks"] < fallback_threshold)
    )
    if needs_fb:
      mula_blks = details_common.parse_details(
        src,
        title_pattern=r"^मूलम्$",
        skip_js_includes=True,
        recursive=True,
        require_summary=True,
      )
      lg: set[str] = set()
      for b in mula_blks:
        lg |= _char_ngrams(_norm_sanskrit_skeleton(b.body.strip()))
      pk = pool_key_of(ch_key)
      cand_keys = keys_by_pool.get(pk) or list(by_ch.keys())
      scored = sorted(
        ((len(lg & ch_grams[ck]), ck) for ck in cand_keys if lg & ch_grams[ck]),
        reverse=True,
      )
      if scored:
        top_keys = [scored[0][1]]
        if len(scored) > 1 and scored[1][0] >= 0.2 * scored[0][0]:
          top_keys.append(scored[1][1])
        order = {ck: idx for idx, ck in enumerate(cand_keys)}
        top_keys.sort(key=lambda ck: order.get(ck, 0))
        pool: list[tuple[str, str, str]] = []
        for tk in top_keys:
          pool.extend(by_ch[tk])
        cand_out, cand_st = interleave_indike_translation_into_markdown(
          src,
          pool,
          summary_title=summary_title,
          wrap_sarvash_tikah=wrap_sarvash_tikah,
          is_english=is_english,
        )
        cand_cov = cand_st["inserted"] / max(1, cand_st["local_blocks"])
        if cand_cov >= fallback_min_coverage and (
          best_st is None or cand_st["inserted"] > best_st["inserted"]
        ):
          best_out, best_st = cand_out, cand_st
          stats["fallback_used"] += 1

    if best_out is None:
      # Still persist split bare file & verse IDs even if Pramāṇa lacks this chapter
      best_out = src
      if wrap_sarvash_tikah:
        best_out = commentary_helper.wrap_vedic_details(best_out)
      mula_cnt = len(
        details_common.parse_details(
          best_out, title_pattern=r"^मूलम्$", skip_js_includes=True, recursive=True, require_summary=True
        )
      )
      best_st = {
        "local_blocks": mula_cnt,
        "indike_passages": 0,
        "matched_1_to_1": 0,
        "matched_m_to_1": 0,
        "matched_1_to_k": 0,
        "unmatched_local": mula_cnt,
        "unmatched_indike": 0,
        "inserted": 0,
      }

    if add_verse_ids:
      best_out = commentary_helper.add_verse_ids_to_prastuti(best_out)

    if not dry_run and (was_split or best_out != f.read_text(encoding="utf-8")):
      f.write_text(best_out, encoding="utf-8")

    stats["files"] += 1
    for fld in (
      "local_blocks",
      "inserted",
      "matched_1_to_1",
      "matched_m_to_1",
      "matched_1_to_k",
      "unmatched_local",
      "unmatched_indike",
    ):
      stats[fld] += best_st[fld]
    if best_st["local_blocks"] > 0 and best_st["inserted"] / best_st["local_blocks"] < 0.85:
      stats["low_files"].append(
        (str(f.relative_to(root)), ch_key, f"{best_st['inserted']}/{best_st['local_blocks']}")
      )

  if attribution_index_path is not None and not dry_run:
    idx_p = Path(attribution_index_path)
    if idx_p.is_file():
      idx_txt = idx_p.read_text(encoding="utf-8")
      marker = f"{summary_title} - विस्तारः"
      if marker not in idx_txt:
        attr_block = format_attribution_details(en_json, summary_prefix=summary_title)
        idx_p.write_text(f"{idx_txt.rstrip()}\n\n{attr_block}\n", encoding="utf-8")

  return stats


# ---------------------------------------------------------------------------
# Human translations (verse-numbered / range-keyed) & Sanskrit commentaries
# ---------------------------------------------------------------------------

_DEVA_TO_ASCII_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
_MULA_VNUM_RE = re.compile(
  r"[॥।|]{1,2}\s*(?:[०-९0-9]+\.)?([०-९0-9]+)(?:\s*[-–—]\s*(?:[०-९0-9]+\.)?([०-९0-9]+))?\s*[॥।|]{1,2}"
)
_LEADING_DETAILS_INDENT_RE = re.compile(r"(?m)^[ \t]+(?=</?(?:details|summary)\b)")


@dataclasses.dataclass(frozen=True)
class NumberedTranslationEntry:
  """One verse- or verse-range-keyed human translation unit."""

  start_v: int
  end_v: int
  text: str
  notes: tuple[tuple[str, str], ...] = ()

  def rendered_markdown(self) -> str:
    body = self.text.strip()
    if not self.notes:
      return body
    defs_txt = "\n\n".join(f"[^{fid}]: {nt}" for fid, nt in self.notes)
    combined = f"{body}\n\n{defs_txt}" if body else defs_txt
    return footnote_helper.define_footnotes_near_use(combined, preserve_ids=True).strip()


_SUPERSCRIPT_FOOTNOTE_DIGITS_RE = re.compile(r"[⁰¹²³⁴⁵⁶⁷⁸⁹\uA8E0-\uA8F1]+")


def strip_superscript_digits(text: str) -> str:
  """Remove Unicode superscript footnote numerals (``¹²³``) and stray Vedic combining digits (``꣠-꣱``).

  Prevents ``indic_transliteration`` from converting IAST footnote superscripts into stray
  Devanagari combining Vedic numerals inside classical Sanskrit commentaries.
  """
  return _SUPERSCRIPT_FOOTNOTE_DIGITS_RE.sub("", text or "")


_AVAGRAHA_QUOTE_OPEN_PREV = frozenset(" \t\n\r([-—–,“\"‘।॥:;,•")
_AVAGRAHA_QUOTE_CLOSE_NEXT = frozenset(" \t\n\r.,;!?।॥)]-—–,”\"’:")
_DEVANAGARI_IND_VOWELS = frozenset("अआइईउऊऋॠऌएऐओऔ")
_UNPAIRED_OPEN_CERTAIN_PREV = frozenset("—–-।॥:;(•")


def _fix_avagraha_quotes_para(para: str) -> str:
  """Fix quote-corrupted ``ऽ...ऽ`` / ``ऽऽ...ऽऽ`` in a single Devanagari paragraph."""
  if "ऽ" not in para:
    return para

  # Step 1: balanced double-avagraha quotes ``ऽऽ...ऽऽ`` -> ``“...”``
  c = list(para)
  m = len(c)
  i = 0
  dbl_open: int | None = None
  while i < m - 1:
    if c[i] == "ऽ" and c[i + 1] == "ऽ":
      prev = c[i - 1] if i > 0 else " "
      nxt = c[i + 2] if i + 2 < m else " "
      if dbl_open is not None and (nxt in _AVAGRAHA_QUOTE_CLOSE_NEXT or i + 2 == m):
        c[dbl_open] = "“"
        c[dbl_open + 1] = ""
        c[i] = "”"
        c[i + 1] = ""
        dbl_open = None
      elif prev in _AVAGRAHA_QUOTE_OPEN_PREV or prev == "्":
        dbl_open = i
      i += 2
    else:
      i += 1
  para = "".join(c)
  if "ऽ" not in para:
    return para

  # Step 2: balanced single quotes ``ऽ...ऽ`` (and mixed ``‘...ऽ``) -> ``‘...’``
  c = list(para)
  m = len(c)
  pending_open: tuple[int, bool] | None = None  # (index, already_curly)
  unmatched_opens: list[int] = []
  unmatched_closes: list[int] = []
  i = 0
  while i < m:
    ch = c[i]
    if ch == "‘":
      pending_open = (i, True)
      i += 1
      continue
    if ch == "’":
      if pending_open is not None and pending_open[1]:
        pending_open = None
      i += 1
      continue
    if ch != "ऽ":
      i += 1
      continue

    prev = c[i - 1] if i > 0 else " "
    prev2 = c[i - 2] if i > 1 else " "
    nxt = c[i + 1] if i + 1 < m else " "
    rest = para[i + 1 : i + 7]

    is_close = (
      (nxt in _AVAGRAHA_QUOTE_CLOSE_NEXT)
      or (i + 1 == m)
      or (pending_open is not None and prev == "-")
      or (pending_open is not None and re.match(r"(?:इति|इत्य|इत्या)", rest) is not None)
      or (
        pending_open is not None
        and prev in "ेोा"
        and re.match(r"(?:ति(?:\s|[.,;।॥]|$)|त्य|त्या|दिति|मिति|रिति)", rest) is not None
      )
    )
    # Inside an already-open quote, spaced ``े ऽX`` / ``ो ऽX`` is a real spaced avagraha.
    is_internal_spaced_avagraha = (
      pending_open is not None
      and prev in " \t"
      and (prev2 in "ेो" or (i >= 4 and para[i - 3 : i - 1] == "**" and para[i - 4] in "ेो"))
      and nxt not in _DEVANAGARI_IND_VOWELS
      and nxt not in _AVAGRAHA_QUOTE_CLOSE_NEXT
    )
    is_open = (
      not is_close
      and not is_internal_spaced_avagraha
      and nxt not in _AVAGRAHA_QUOTE_CLOSE_NEXT
      and nxt != "ऽ"
      and (
        prev in _AVAGRAHA_QUOTE_OPEN_PREV
        or prev == "्"
        or nxt in _DEVANAGARI_IND_VOWELS  # true avagraha never precedes an independent vowel
      )
    )

    if is_close:
      if pending_open is not None:
        oidx, already_curly = pending_open
        if not already_curly:
          c[oidx] = " ‘" if (oidx > 0 and c[oidx - 1] not in _AVAGRAHA_QUOTE_OPEN_PREV) else "‘"
        c[i] = "’ " if (prev == "-" and nxt not in _AVAGRAHA_QUOTE_CLOSE_NEXT) else "’"
        pending_open = None
      else:
        unmatched_closes.append(i)
    elif is_open:
      if pending_open is not None and not pending_open[1]:
        unmatched_opens.append(pending_open[0])
      pending_open = (i, False)
    i += 1

  if pending_open is not None and not pending_open[1]:
    unmatched_opens.append(pending_open[0])

  # Step 3: clean structurally impossible printer-unpaired quote avagrahas
  for idx in unmatched_closes:
    # An avagraha can never appear at word-end before whitespace/punctuation.
    c[idx] = "’"
  for idx in unmatched_opens:
    prev = para[idx - 1] if idx > 0 else " "
    prev_nonsp = para[:idx].rstrip()[-1:] if idx > 0 else ""
    nxt = para[idx + 1] if idx + 1 < m else " "
    # Never touch spaced real avagrahas like "भुकुट्यादयो ऽन्ये" or "**कालो** ऽपि"
    is_spaced_real_av = (
      prev in " \t"
      and prev_nonsp in "ेो*"
      and nxt not in _DEVANAGARI_IND_VOWELS
    )
    if not is_spaced_real_av and (
      nxt in _DEVANAGARI_IND_VOWELS
      or prev in _UNPAIRED_OPEN_CERTAIN_PREV
      or prev_nonsp in _UNPAIRED_OPEN_CERTAIN_PREV
    ):
      c[idx] = "‘"

  return "".join(c)


def fix_avagraha_quotes_in_devanagari(text: str) -> str:
  """Convert quote-corrupted ``ऽ...ऽ`` / ``ऽऽ...ऽऽ`` (from IAST ``'...'`` via sanscript)
  into curly quotes ``‘...’`` / ``“...”`` while preserving genuine Sanskrit avagrahas.
  """
  if not text or "ऽ" not in text:
    return text or ""
  parts = re.split(r"(\n\n+)", text)
  return "".join(part if not part.strip() else _fix_avagraha_quotes_para(part) for part in parts)


def transliterate_indike_sa_to_devanagari(
  text: str,
  *,
  strip_prefix_re: str | None = None,
) -> str:
  """Convert a Pramāṇa IAST Sanskrit commentary passage cleanly to Devanagari."""
  from indic_transliteration import sanscript

  raw = strip_superscript_digits((text or "").strip())
  if not raw:
    return ""
  raw = re.sub(r"^(?:※\s*)+", "", raw)
  if strip_prefix_re:
    raw = re.sub(strip_prefix_re, "", raw).strip()
  raw = raw.replace("※", " ")

  out_paras: list[str] = []
  for para in re.split(r"\n\s*\n", raw):
    lines_out: list[str] = []
    for ln in para.splitlines():
      s = ln.strip()
      if not s:
        continue
      # Preserve already-Devanagari lines; transliterate IAST segments
      if re.search(r"[\u0900-\u097f]", s) and not re.search(r"[a-zA-Zāīūṛṝḷēōṃḥṅñṭḍṇśṣ]", s):
        deva = s
      else:
        s_norm = re.sub(r"\s*/\s*/\s*", " ॥ ", s)
        s_norm = re.sub(r"(?<!\S)/(?!\S)|\s+/$", " ।", s_norm)
        s_norm = s_norm.replace("||", " ॥ ").replace("|", " । ").replace("ṁ", "ṃ")
        deva = sanscript.transliterate(s_norm, sanscript.IAST, sanscript.DEVANAGARI)
      deva = strip_superscript_digits(deva)
      deva = re.sub(r"[ \t]{2,}", " ", deva).strip()
      deva = re.sub(r"\s+([।॥])", r" \1", deva)
      if deva:
        lines_out.append(deva)
    if lines_out:
      out_paras.append(_fix_avagraha_quotes_para("  \n".join(lines_out)))
  return "\n\n".join(out_paras).strip()


_EN_ONLY_WORD_RE = re.compile(
  r"\b(?:"
  r"[A-Za-z]*[fqwxzFQWXZ][A-Za-z]*"
  r"|(?:the|and|this|that|chapter|verse|verses|note|notes|see|compare|meaning|"
  r"translation|commentary|english|literally|page|pages|vol|section|book)"
  r")\b",
  re.I,
)
_EN_ADJACENT_STOP_RE = re.compile(
  r"\b(?:in|on|at|to|by|is|be|as|or|an|are|was|were|has|had|have|can|may|"
  r"not|but|one|two|all|each|such|more|most|some|any|other|into|upon|over|under|"
  r"here|there|then|than|also|even|only|very|much|many)\b",
  re.I,
)
_EN_ABBREV_DOT_RE = re.compile(
  r"\b(?:cf|viz|ibid|op|ed|tr|trans|vol|pp?|ch|sec|fig|lit|fn|no|nos)\.",
  re.I,
)
_MD_LINK_OR_IMG_RE = re.compile(r"!?\[([^\]]*)\]\(([^)\s]+(?:\s+\"[^\"]*\")?)\)")
_IAST_DIACRITIC_RE = re.compile(r"[āīūṛṝḷḹēōṃṁḥṅñṭḍṇśṣĀĪŪṚṜḶḸĒŌṂṀḤṄÑṬḌṆŚṢ]")


def _encode_pua_token(idx: int) -> str:
  return "\ue100" + "".join(chr(0xE110 + int(ch)) for ch in str(idx)) + "\ue101"


def _extract_brace_footnotes(text: str, prefix: str) -> tuple[str, list[tuple[str, str]]]:
  """Convert inline ``footnote{...}`` blocks to ``[^prefix_n]`` references + note tuples."""
  if "footnote{" not in text:
    return text, []
  notes: list[tuple[str, str]] = []
  out: list[str] = []
  i = 0
  n = len(text)
  idx = 0
  while i < n:
    m = re.search(r"[ \t]*footnote\{", text[i:])
    if not m:
      out.append(text[i:])
      break
    start = i + m.start()
    brace_open = i + m.end() - 1
    out.append(text[i:start])
    depth = 1
    j = brace_open + 1
    while j < n and depth > 0:
      if text[j] == "{":
        depth += 1
      elif text[j] == "}":
        depth -= 1
      j += 1
    if depth == 0:
      idx += 1
      fid = f"{prefix}_{idx}"
      body = re.sub(r"\s*\n+\s*", " ", text[brace_open + 1 : j - 1].strip())
      notes.append((fid, body))
      out.append(f"[^{fid}]")
      i = j
    else:
      out.append(text[start:])
      break
  combined = re.sub(r" +(\[\^[^\]]+\])", r"\1", "".join(out))
  return combined, notes


def iast_to_devanagari_preserving_markup(
  text: str,
  *,
  footnote_prefix: str = "fn",
  convert_ascii_dandas: bool = True,
  transliterate_footnotes: bool = False,
) -> str:
  """Transliterate Pramāṇa IAST Sanskrit to Devanāgarī while preserving Markdown markup.

  Preserves Markdown links/URLs, footnote refs/defs, inline code spans, HTML tags,
  ``[[...]]`` markers, superscripts (``¹²³``), word-boundary quotes, and unambiguous
  inline English phrases, and converts LaTeX-style ``footnote{...}`` blocks into scoped
  Markdown footnotes defined near use.
  """
  from doc_curation.md.content_processor import space_helper
  from doc_curation.sanskrit import fixer

  if not text:
    return ""
  s = text.replace("\r\n", "\n").replace("\r", "\n")

  s, brace_notes = _extract_brace_footnotes(s, footnote_prefix)
  if transliterate_footnotes and brace_notes:
    brace_notes = [
      (
        fid,
        iast_to_devanagari_preserving_markup(
          body,
          footnote_prefix=f"{fid}_sub",
          convert_ascii_dandas=convert_ascii_dandas,
          transliterate_footnotes=False,
        ),
      )
      for fid, body in brace_notes
    ]

  masks: dict[str, str] = {}

  def _mask_val(val: str) -> str:
    tok = _encode_pua_token(len(masks))
    masks[tok] = val
    return tok

  def _mask_match(m: re.Match[str]) -> str:
    return _mask_val(m.group(0))

  # 1. Code blocks, inline code, HTML tags, [[...]] markers, Markdown structural prefixes
  s = re.sub(r"```[\s\S]*?```|~~~[\s\S]*?~~~", _mask_match, s)
  s = re.sub(r"`[^`\n]+`", _mask_match, s)
  s = re.sub(r"<[^>]+>", _mask_match, s)
  s = re.sub(r"\[\[[^\]]+\]\]", _mask_match, s)
  s = re.sub(r"(?m)^[ \t]*(?:#{1,6}[ \t]+|>[ \t]*|[-*+][ \t]+|\d+[.)][ \t]+)", _mask_match, s)

  # 2. Markdown footnote definitions & references
  def _mask_fn_def(m: re.Match[str]) -> str:
    label, body = m.group(1), m.group(2)
    if not _IAST_DIACRITIC_RE.search(body):
      return _mask_val(m.group(0))
    return _mask_val(label) + body

  s = re.sub(r"(?m)^([ \t]*\[\^[^\]]+\]:[ \t]*)(.*)$", _mask_fn_def, s)
  s = re.sub(r"\[\^[^\]]+\]", _mask_match, s)

  # 3. Markdown links/images & bare URLs
  def _mask_link(m: re.Match[str]) -> str:
    full = m.group(0)
    label = m.group(1)
    url_part = m.group(2)
    if not _IAST_DIACRITIC_RE.search(label):
      return _mask_val(full)
    bang = "!" if full.startswith("!") else ""
    return _mask_val(f"{bang}[") + label + _mask_val(f"]({url_part})")

  s = _MD_LINK_OR_IMG_RE.sub(_mask_link, s)
  s = re.sub(r"https?://[^\s<>\)\]]+", _mask_match, s)

  # 4. Parentheticals that are clearly English & unambiguous inline English words/abbreviations
  def _mask_en_paren(m: re.Match[str]) -> str:
    inner = m.group(0)
    if not _IAST_DIACRITIC_RE.search(inner) and (
      _EN_ONLY_WORD_RE.search(inner) or _EN_ABBREV_DOT_RE.search(inner)
    ):
      return _mask_val(inner)
    return inner

  s = re.sub(r"\([^()\n]+\)", _mask_en_paren, s)
  s = _EN_ABBREV_DOT_RE.sub(_mask_match, s)
  s = _EN_ONLY_WORD_RE.sub(_mask_match, s)
  # Mask short English function words only when immediately adjacent to a masked English token
  while True:
    nxt = re.sub(
      rf"(\ue101[ \t]+)({_EN_ADJACENT_STOP_RE.pattern})(?=[ \t]+|\b)",
      lambda m: m.group(1) + _mask_val(m.group(2)),
      s,
      flags=re.I,
    )
    nxt = re.sub(
      rf"({_EN_ADJACENT_STOP_RE.pattern})(?=[ \t]+\ue100)",
      lambda m: _mask_val(m.group(1)),
      nxt,
      flags=re.I,
    )
    if nxt == s:
      break
    s = nxt

  # 5. Superscripts and word-boundary quote marks
  s = re.sub(r"[⁰¹²³⁴⁵⁶⁷⁸⁹]+", _mask_match, s)
  s = s.replace("‘", _mask_val("‘")).replace("“", _mask_val("“")).replace("”", _mask_val("”"))
  s = re.sub(r'(^|[\s(\["“])([’\'])', lambda m: m.group(1) + _mask_val(m.group(2)), s)
  s = re.sub(
    r'[’\'](?=[\s.,;:!?|।॥\)"”\]\ue100-\uefff]|$)',
    lambda m: _mask_val(m.group(0)),
    s,
  )
  s = s.replace("’", "'")

  # 6. Normalize IAST/danda markers and transliterate
  s = s.replace("ṁ", "ṃ")
  s = re.sub(r"\s*//\s*", " ॥ ", s)
  s = re.sub(r"(?<!\S)/(?!\S)|\s+/$", " ।", s)
  s = s.replace("||", " ॥ ").replace("|", " । ")

  dev = sanscript.transliterate(s, sanscript.IAST, sanscript.DEVANAGARI)

  # Restore masks (reverse order handles any nested token cleanly)
  for tok in reversed(list(masks)):
    dev = dev.replace(tok, masks[tok])

  if convert_ascii_dandas:
    dev = re.sub(r"\s*\.\.\s*", " ॥ ", dev)
    dev = re.sub(r"([\u0900-\u0963\u0971-\u097f][’”\)\]]?)\.(?=\s|$)", r"\1।", dev)

  dev = fixer.fix_misused_devanagari_symbols(dev, fix_ocr=True)
  if "ऽ" in dev:
    dev = fix_avagraha_quotes_in_devanagari(dev)

  # Collapse multi-spaces without breaking Markdown '  \n' hard breaks
  dev = re.sub(r"[ \t]{2,}(?!\n)", " ", dev)
  dev = re.sub(r"[ \t]+([।॥])", r" \1", dev)
  dev = space_helper.remove_fake_newlines_safe(dev).strip()

  if brace_notes:
    defs = "\n\n".join(f"[^{fid}]: {body}" for fid, body in brace_notes)
    combined = f"{dev}\n\n{defs}" if dev else defs
    dev = footnote_helper.define_footnotes_near_use(combined, preserve_ids=True).strip()
  return dev


_CH13_34_OPENING_RE = re.compile(
  r"इदं\s+शरीर|idam\s+[sś]ar[iī]ra|ida[mṃ]\s+[sś]ar[iī]ra|"
  r"this,?\s+the\s+body|this\s+body\b.*?\b(?:kshetra|kṣetra|field)|क्षेत्रम्\s+इत्य्",
  re.I | re.S,
)
_CH13_35_OPENING_RE = re.compile(
  r"प्रकृतिं\s+पुरुष|पुरुषं\s+प्रकृतिं|prak[rṛ]ti[mṃ]\s+puru[sṣ]|"
  r"\b(?:prak[rṛ]ti|matter|nature)\b.*?\b(?:puru[sṣ]a|spirit|soul)\b",
  re.I | re.S,
)


def _extract_passage_pairs_for_chapter(
  passages: Any,
  chapter: int,
) -> list[tuple[str, str]]:
  """Normalize diverse passage container formats into ``[(loc, text), ...]`` for ``chapter``."""
  raw_items: list[tuple[str, str, str]] = []  # (loc, kind, text)
  if isinstance(passages, dict):
    if isinstance(passages.get("passages"), list):
      for p in passages["passages"]:
        if isinstance(p, dict) and p.get("text"):
          raw_items.append(
            (str(p.get("loc") or "").strip(), str(p.get("kind") or "").strip(), str(p["text"]).strip())
          )
    else:
      for k, v in passages.items():
        txt = "\n".join(v) if isinstance(v, (list, tuple)) else str(v or "")
        if txt.strip():
          raw_items.append((str(k).strip(), "", txt.strip()))
  else:
    for idx, item in enumerate(passages or ()):
      if isinstance(item, dict):
        if item.get("text"):
          raw_items.append(
            (str(item.get("loc") or "").strip(), str(item.get("kind") or "").strip(), str(item["text"]).strip())
          )
      elif isinstance(item, IndikePassage):
        if item.prose.strip():
          raw_items.append((item.loc, item.kind, item.prose.strip()))
      elif isinstance(item, (tuple, list)) and len(item) >= 2:
        txt = "\n".join(item[1]) if isinstance(item[1], (list, tuple)) else str(item[1] or "")
        if txt.strip():
          raw_items.append((str(item[0]).strip(), "", txt.strip()))
      elif isinstance(item, str) and item.strip():
        raw_items.append((f"{chapter}.{idx + 1}", "", item.strip()))

  ch_prefix = f"{chapter}."
  ch_items = [
    (loc, kind, txt)
    for loc, kind, txt in raw_items
    if loc == str(chapter) or loc.startswith(ch_prefix)
  ]
  if not ch_items:
    ch_items = raw_items

  filtered: list[tuple[str, str]] = []
  for loc, kind, txt in ch_items:
    if kind == "colophon" or _INDIKE_SA_COLOPHON_RE.match(txt):
      continue
    if re.match(r"^(?:Here|Thus)\s+ends\s+the\s+", txt, re.I) and len(ch_items) > 1:
      continue
    filtered.append((loc, txt))
  return filtered


def _verse_overlap_score(text_a: str, text_b: str) -> float:
  """Cross-edition similarity between two verse/passage strings (Sanskrit or English)."""
  if not text_a or not text_b:
    return 0.0
  best = 0.0
  sa_a = _norm_sanskrit_skeleton(text_a)
  sa_b = _norm_sanskrit_skeleton(text_b)
  if len(sa_a) >= 6 and len(sa_b) >= 6:
    ga = _char_ngrams(sa_a, k=4)
    gb = _char_ngrams(sa_b, k=4)
    if ga and gb:
      best = max(best, len(ga & gb) / min(len(ga), len(gb)))
  en_a = set(normalize_indic_english_tokens(text_a))
  en_b = set(normalize_indic_english_tokens(text_b))
  if len(en_a) >= 2 and len(en_b) >= 2:
    best = max(best, len(en_a & en_b) / min(len(en_a), len(en_b)))
  return best


def _matches_ch13_34_opening(text: str) -> bool:
  if _CH13_34_OPENING_RE.search(text or ""):
    return True
  dev = sanscript.transliterate((text or "").lower().replace("ṁ", "ṃ"), sanscript.IAST, sanscript.DEVANAGARI)
  return "इदं" in dev and "शरीर" in dev


def _matches_ch13_35_opening(text: str) -> bool:
  if _CH13_35_OPENING_RE.search(text or ""):
    return True
  dev = sanscript.transliterate((text or "").lower().replace("ṁ", "ṃ"), sanscript.IAST, sanscript.DEVANAGARI)
  return "प्रकृतिं" in dev and "पुरुषं" in dev


def detect_chapter_verse_offset(
  passages: Any,
  target_first_verse_text: str | Sequence[str],
  chapter: int = 13,
) -> int:
  """Detect ``+1`` / ``-1`` / ``0`` verse-numbering offset between ``passages`` and a target chapter.

  Handles general sequence matching (when ``target_first_verse_text`` provides target verse
  strings) as well as the classic Bhagavad-gītā Chapter 13 34-verse vs. 35-verse split
  (``इदं शरीरं`` at ``13.1`` vs. ``प्रकृतिं पुरुषं`` at ``13.1`` -> offset ``+1``).
  """
  ch_pairs = _extract_passage_pairs_for_chapter(passages, chapter)
  if not ch_pairs:
    return 0

  if isinstance(target_first_verse_text, str):
    targets = [target_first_verse_text.strip()] if target_first_verse_text.strip() else []
  else:
    targets = [str(t).strip() for t in target_first_verse_text if str(t).strip()]
  if not targets:
    return 0

  # Group passages by verse number within the chapter (preserving order)
  verse_groups: list[tuple[int | None, str]] = []
  by_vnum: dict[int, list[str]] = collections.OrderedDict()
  unnumbered: list[str] = []
  max_vnum = 0
  for loc, txt in ch_pairs:
    parts = loc.split(".")
    vnum: int | None = None
    if len(parts) >= 2 and parts[0] == str(chapter) and parts[1].isdigit():
      vnum = int(parts[1])
      max_vnum = max(max_vnum, vnum)
    if vnum is not None:
      by_vnum.setdefault(vnum, []).append(txt)
    else:
      unnumbered.append(txt)
  for vnum, txts in by_vnum.items():
    verse_groups.append((vnum, "\n".join(txts)))
  for txt in unnumbered:
    verse_groups.append((None, txt))

  if not verse_groups:
    return 0

  first_v_txt = verse_groups[0][1]
  second_v_txt = verse_groups[1][1] if len(verse_groups) > 1 else ""

  # 1. Direct verse-text comparison when target verses are supplied
  s0 = _verse_overlap_score(first_v_txt, targets[0])
  s1 = _verse_overlap_score(first_v_txt, targets[1]) if len(targets) >= 2 else 0.0
  s_sec0 = _verse_overlap_score(second_v_txt, targets[0]) if second_v_txt else 0.0
  if s1 >= 0.35 and s1 > max(s0, s_sec0) + 0.12:
    return 1
  if s_sec0 >= 0.35 and s_sec0 > max(s0, s1) + 0.12:
    return -1
  if s0 >= 0.35:
    return 0

  # 2. Bhagavad-gītā Ch 13 (34 vs 35 verses) semantic/cross-lingual cue
  if chapter == 13:
    t0 = targets[0]
    if _matches_ch13_35_opening(t0):
      if _matches_ch13_34_opening(first_v_txt) and not _matches_ch13_35_opening(first_v_txt):
        return 1
      if max_vnum == 34 and 35 not in by_vnum and not _matches_ch13_35_opening(first_v_txt):
        return 1
    elif _matches_ch13_34_opening(t0):
      if _matches_ch13_35_opening(first_v_txt) and not _matches_ch13_34_opening(first_v_txt):
        return -1

  return 0


_MULA_DOTTED_LINE_VNUM_RE = re.compile(
  r"(?m)(?:^|\s)[०-९0-9]{1,3}\.([०-९0-9]{1,3})\s*$"
)


def extract_mula_verse_numbers(
  local_mulas: Sequence[str],
) -> list[tuple[int, int] | None]:
  """Extract ``(start_v, end_v)`` verse numbers from each local ``मूलम्`` block body."""
  out: list[tuple[int, int] | None] = []
  for mu in local_mulas:
    text = mu or ""
    matches = list(_MULA_VNUM_RE.finditer(text))
    if matches:
      first = matches[0]
      last = matches[-1]
      a = int(first.group(1).translate(_DEVA_TO_ASCII_DIGITS))
      b_raw = last.group(2) or last.group(1)
      b = int(b_raw.translate(_DEVA_TO_ASCII_DIGITS))
      if b < a:
        b = a
      out.append((a, b))
      continue
    dotted = list(_MULA_DOTTED_LINE_VNUM_RE.finditer(text))
    if dotted:
      a = int(dotted[0].group(1).translate(_DEVA_TO_ASCII_DIGITS))
      b = int(dotted[-1].group(1).translate(_DEVA_TO_ASCII_DIGITS))
      if b < a:
        b = a
      out.append((a, b))
      continue
    out.append(None)
  return out


def _join_ocr_paragraphs(prev: str, nxt: str) -> str:
  """Append ``nxt`` to ``prev``, de-hyphenating OCR line/page-break splits like ``re-`` + ``nounced``."""
  p = prev.rstrip()
  n = nxt.lstrip()
  if not p:
    return n
  if not n:
    return p
  if re.search(r"[A-Za-z]-$", p) and re.match(r"^[a-z]", n):
    return p[:-1] + n
  return f"{p} {n}"


_SUBBARAU_VNUM_RE = re.compile(
  r"^(\d{1,3})(?:(?:\s*[.,]\s*|\s+)(?:(?:[-–—]|&|and|to)\s*)?\d{1,3})*\.?\s+(.*)$",
  re.S,
)
_SUBBARAU_HDR_END_RE = re.compile(r"^(\d{1,3}(?:(?:\s*[.,]\s*|\s+)(?:(?:[-–—]|&|and|to)\s*)?\d{1,3})*)\.?\s+(.*)$", re.S)


def _match_subbarau_vnum(text: str) -> tuple[int, int, str] | None:
  """Match leading verse number or list/range like ``1.``, ``3.—4.``, ``1, 2 & 3.``, ``2. to 4.``."""
  m = _SUBBARAU_HDR_END_RE.match(text)
  if not m:
    return None
  hdr, body = m.group(1), m.group(2).strip()
  # Require punctuation (`.` or `,` or dash/`&`/`and`/`to`) in header so bare `"20 years ago"` doesn't match
  if hdr.isdigit() and not text[len(hdr) :].startswith("."):
    return None
  nums = [int(x) for x in re.findall(r"\d+", hdr)]
  if not nums or not body:
    return None
  return nums[0], nums[-1], body
_SUBBARAU_STOP_RE = re.compile(
  r"^(?:\(\s*Vijayadhvaja['’]?s\s+reading\.?\s*\)|\[\s*Vijayadhvaja['’]?s\s+reading\.?\s*\]|II\s+VISISHTA\s*-\s*ADVAITA\.?)",
  re.I,
)
_SUBBARAU_ALT_RE = re.compile(r"^(\d{1,3})\.\s*([VD])\.\s+(.*)$", re.S)


def _split_subbarau_chapter_runs(
  raw_items: Sequence[tuple[str, str]],
) -> list[list[tuple[str, str]]]:
  """Split a Subba Rau chapter stream at clean unbracketed chapter resets (before Vijayadhvaja)."""
  runs: list[list[tuple[str, str]]] = [[]]
  prev_v = 0
  in_bracket_interp = False
  for loc, txt in raw_items:
    t = txt.strip()
    if not t:
      continue
    if _SUBBARAU_STOP_RE.match(t):
      runs[-1].append((loc, t))
      continue
    if re.match(r"^\[\s*\d+", t):
      in_bracket_interp = "]" not in t
      runs[-1].append((loc, t))
      continue
    if in_bracket_interp:
      if "]" in t:
        in_bracket_interp = False
      else:
        mv_chk = _match_subbarau_vnum(t)
        if mv_chk and prev_v > 0 and prev_v < mv_chk[0] <= prev_v + 3:
          in_bracket_interp = False
    if not in_bracket_interp:
      mv = _match_subbarau_vnum(t)
      if mv:
        v, v_end, _ = mv
        if v <= 2 and prev_v >= 15 and not _SUBBARAU_ALT_RE.match(t):
          moved: list[tuple[str, str]] = []
          if runs[-1] and not _match_subbarau_vnum(runs[-1][-1][1]):
            prev_txt = runs[-1][-1][1]
            if len(prev_txt) < 260 and not prev_txt.endswith("-") and not prev_txt.startswith("["):
              moved.append(runs[-1].pop())
          runs.append(moved)
          prev_v = 0
        prev_v = max(prev_v, v_end)
    runs[-1].append((loc, t))
  return [r for r in runs if r]


def _parse_one_subbarau_chapter(
  raw_items: Sequence[tuple[str, str]],
) -> tuple[str, list[NumberedTranslationEntry]]:
  """Parse one canonical Subba Rau chapter into ``(synopsis, entries)``."""
  synopsis_parts: list[str] = []
  entries: list[list[Any]] = []  # [start_v, end_v, text]
  alt_by_v: dict[int, list[tuple[str, str]]] = collections.defaultdict(list)
  in_alt_section = False
  stop_main = False
  in_bracket_interp = False
  pending_pre_v1: list[str] = []

  for _, raw_txt in raw_items:
    t = clean_indike_en_line(raw_txt)
    if not t:
      continue
    if _SUBBARAU_STOP_RE.match(t):
      if "VISISHTA" in t.upper():
        in_alt_section = True
      stop_main = True
      continue
    if stop_main:
      if "Vijayadhvaja" in t and "commentary" in t.lower():
        in_alt_section = True
        continue
      if in_alt_section:
        m_alt = _SUBBARAU_ALT_RE.match(t)
        if m_alt:
          v_alt = int(m_alt.group(1))
          tag = "Viśiṣṭādvaita" if m_alt.group(2) == "V" else "Dvaita (Vijayadhvaja)"
          alt_by_v[v_alt].append((tag, m_alt.group(3).strip()))
      continue

    # Bracketed Vijayadhvaja interpolated verses (`[1. ... 2. ...]` or `[17-1. ...]`)
    if re.match(r"^\[\s*\d+(?:-\d+)?\.", t):
      if entries:
        entries[-1][2] = f"{entries[-1][2]}\n\n{t}"
      in_bracket_interp = "]" not in t
      continue
    if in_bracket_interp:
      # Auto-exit if an OCR-dropped `]` is followed by the next expected canonical verse number
      mv_resume = _match_subbarau_vnum(t)
      last_v = entries[-1][1] if entries else 0
      if mv_resume and entries and last_v < mv_resume[0] <= last_v + 4:
        in_bracket_interp = False
      else:
        if entries:
          entries[-1][2] = f"{entries[-1][2]}\n\n{t}"
        if "]" in t:
          in_bracket_interp = False
        continue

    mv = _match_subbarau_vnum(t)
    is_num = False
    if mv and not re.match(r"^\d{3,4}\s+(?:A\.D|B\.C|years)", t):
      v1, v2, body = mv
      last_v = entries[-1][1] if entries else 0
      # Guard against false numeric leads (e.g., footnote/list item or backwards reset)
      if body and (
        (not entries and v1 <= 3)
        or (entries and v1 >= last_v and v1 <= last_v + 20 and v2 >= v1 and v2 <= v1 + 20)
      ):
        is_num = True
        if not entries and pending_pre_v1:
          if v1 >= 2 and len(pending_pre_v1) >= 2:
            # First paragraph is chapter synopsis; remaining unnumbered paragraph(s) are verse 1
            synopsis_parts.append(pending_pre_v1[0])
            v1_body = ""
            for seg in pending_pre_v1[1:]:
              v1_body = _join_ocr_paragraphs(v1_body, seg)
            entries.append([1, 1, v1_body])
          else:
            synopsis_parts.extend(pending_pre_v1)
          pending_pre_v1.clear()
        if entries and v1 == entries[-1][0] and v2 == entries[-1][1]:
          entries[-1][2] = f"{entries[-1][2]}\n\n{body}"
        else:
          entries.append([v1, v2, body])

    if not is_num:
      if not entries:
        pending_pre_v1.append(t)
      else:
        entries[-1][2] = _join_ocr_paragraphs(entries[-1][2], t)

  if not entries and pending_pre_v1:
    synopsis_parts.extend(pending_pre_v1)

  out_entries: list[NumberedTranslationEntry] = []
  for v1, v2, body in entries:
    full_body = body.strip()
    if v1 in alt_by_v:
      extras = [f"**{lbl}:** {txt}" for lbl, txt in alt_by_v[v1]]
      full_body = f"{full_body}\n\n" + "\n\n".join(extras)
    out_entries.append(NumberedTranslationEntry(start_v=v1, end_v=v2, text=full_body))
  return "\n\n".join(synopsis_parts).strip(), out_entries


def parse_subbarau_chapters(
  payload: dict[str, Any],
  *,
  expected_chapters: set[tuple[int, int]] | None = None,
) -> dict[tuple[int, int], tuple[str, list[NumberedTranslationEntry]]]:
  """Parse Subba Rau's Bhāgavata JSON into ``(skandha, ch) -> (synopsis, entries)``.

  Automatically splits scan-merged chapters (such as 1.4+1.5 and 10.47+10.48+10.49)
  when ``(sk, ch+1)`` is absent in Pramāṇa and present in ``expected_chapters``, and
  cleanly isolates Vijayadhvaja bracketed/appendix readings.
  """
  raw_by_ch: dict[tuple[int, int], list[tuple[str, str]]] = collections.OrderedDict()
  for p in payload.get("passages") or []:
    if not isinstance(p, dict):
      continue
    t = str(p.get("text") or "").strip()
    if not t:
      continue
    parts = str(p.get("loc") or "").split(".")
    if len(parts) >= 2 and parts[0].isdigit() and parts[1].isdigit():
      sk, ch = int(parts[0]), int(parts[1])
      if sk >= 1:
        raw_by_ch.setdefault((sk, ch), []).append((str(p["loc"]), t))

  present = set(raw_by_ch.keys())
  out: dict[tuple[int, int], tuple[str, list[NumberedTranslationEntry]]] = collections.OrderedDict()
  for (sk, ch), items in raw_by_ch.items():
    # Only split multi-run chapters when the following chapter key is genuinely missing
    runs = _split_subbarau_chapter_runs(items)
    if len(runs) > 1 and (sk, ch + 1) not in present and (
      expected_chapters is None or (sk, ch + 1) in expected_chapters
    ):
      for offset, run in enumerate(runs):
        target = (sk, ch + offset)
        if offset > 0 and target in present:
          break
        if offset > 0 and expected_chapters is not None and target not in expected_chapters:
          break
        out[target] = _parse_one_subbarau_chapter(run)
    else:
      out[(sk, ch)] = _parse_one_subbarau_chapter(items)
  return out


_VIJ_COLOPHON_RE = re.compile(
  r"(?im)^(?:Thus\s+ends\s+the\s+[^\n]*\bchapter\b[^\n]*|Here\s+ends\s+the\s+[^\n]*\bChapter\b[^\n]*)\.?\s*$"
)
_VIJ_NOTE_RE = re.compile(r"(?m)^Note\s*:--?\s*(.+)$")


def parse_vijnanananda_chapters(
  payload: dict[str, Any],
) -> dict[tuple[int, int], list[NumberedTranslationEntry]]:
  """Parse Swāmi Vijñānānanda's Devī-bhāgavata JSON into ``(sk, ch) -> entries``."""
  raw_by_ch: dict[tuple[int, int], list[tuple[int, str]]] = collections.OrderedDict()
  for p in payload.get("passages") or []:
    if not isinstance(p, dict):
      continue
    t = str(p.get("text") or "").strip()
    if not t:
      continue
    parts = str(p.get("loc") or "").split(".")
    if len(parts) >= 3 and parts[0].isdigit() and parts[1].isdigit() and parts[2].isdigit():
      raw_by_ch.setdefault((int(parts[0]), int(parts[1])), []).append((int(parts[2]), t))

  out: dict[tuple[int, int], list[NumberedTranslationEntry]] = collections.OrderedDict()
  for key, items in raw_by_ch.items():
    items.sort(key=lambda x: x[0])
    entries: list[NumberedTranslationEntry] = []
    for idx, (sv, raw_t) in enumerate(items):
      cleaned = _VIJ_COLOPHON_RE.sub("", raw_t).strip()
      lines_out: list[str] = []
      for ln in cleaned.splitlines():
        s = clean_indike_en_line(ln)
        if not s:
          continue
        m_n = _VIJ_NOTE_RE.match(s)
        if m_n:
          lines_out.append(f"\n> *Note:* {m_n.group(1).strip()}")
        else:
          lines_out.append(s)
      body = "\n\n".join(x.strip() for x in lines_out if x.strip()).strip()
      if not body:
        continue
      ev = items[idx + 1][0] - 1 if idx + 1 < len(items) and items[idx + 1][0] > sv else sv
      entries.append(NumberedTranslationEntry(start_v=sv, end_v=max(sv, ev), text=body))
    if entries:
      out[key] = entries
  return out


_TALUQDAR_END_VNUM_RE = re.compile(r"[—–-]\s*(\d{1,3})(?:\s*[-–—]\s*(\d{1,3}))?\.?\s*$")
_TALUQDAR_NOTE_RE = re.compile(r"^(?:Note\s*[.—–:-]|Compare\s*[.—–:-])", re.I)


def parse_taluqdar_chapters(
  payload: dict[str, Any],
) -> dict[int, list[NumberedTranslationEntry]]:
  """Parse A Taluqdar of Oudh's Matsya Purāṇa JSON into ``ch -> entries`` with notes folded."""
  raw_by_ch: dict[int, list[str]] = collections.OrderedDict()
  for p in payload.get("passages") or []:
    if not isinstance(p, dict):
      continue
    t = str(p.get("text") or "").strip()
    if not t:
      continue
    ch_str = str(p.get("loc") or "").split(".")[0]
    if ch_str.isdigit():
      raw_by_ch.setdefault(int(ch_str), []).append(t)

  out: dict[int, list[NumberedTranslationEntry]] = collections.OrderedDict()
  for ch, texts in raw_by_ch.items():
    entries: list[list[Any]] = []  # [start_v, end_v, prose, notes_list]
    prev_end = 0
    pending_prose: list[str] = []
    for raw_t in texts:
      t = clean_indike_en_line(raw_t)
      if not t:
        continue
      m_end = _TALUQDAR_END_VNUM_RE.search(t)
      if m_end and not _TALUQDAR_NOTE_RE.match(t):
        n1 = int(m_end.group(1))
        n2 = int(m_end.group(2)) if m_end.group(2) else n1
        end_v = max(n1, n2)
        # Stop cleanly on an obvious chapter reset (merged trailing chapter)
        if end_v <= 2 and prev_end >= 12:
          break
        if m_end.group(2):
          start_v = min(n1, n2)
        elif prev_end < end_v <= prev_end + 30:
          start_v = prev_end + 1
        else:
          start_v = end_v
        body_seg = t[: m_end.start()].rstrip(" —–-")
        if pending_prose:
          body_seg = "\n\n".join([*pending_prose, body_seg]).strip()
          pending_prose.clear()
        if body_seg:
          entries.append([start_v, end_v, body_seg, []])
          prev_end = max(prev_end, end_v)
      elif _TALUQDAR_NOTE_RE.match(t) or (entries and not pending_prose and len(t) < 280 and not t.endswith(":")):
        if entries:
          note_body = re.sub(r"^Note\s*[.—–:-]+\s*", "", t, flags=re.I).strip()
          entries[-1][3].append(note_body)
        else:
          pending_prose.append(t)
      else:
        # Unnumbered prose between verses (either note continuation or multi-paragraph verse)
        if entries and entries[-1][3]:
          entries[-1][3].append(t)
        else:
          pending_prose.append(t)

    built: list[NumberedTranslationEntry] = []
    for sv, ev, prose, nlist in entries:
      full = prose
      if nlist:
        note_md = "\n\n".join(f"> *Note:* {n}" if idx == 0 else f"> {n}" for idx, n in enumerate(nlist))
        full = f"{full}\n\n{note_md}"
      built.append(NumberedTranslationEntry(start_v=sv, end_v=ev, text=full))
    if built:
      out[ch] = built
  return out


def align_numbered_translations_to_mula_blocks(
  local_mulas: Sequence[str],
  entries: Sequence[NumberedTranslationEntry],
  *,
  open_last_range: bool = False,
) -> tuple[list[str], list[str], dict[str, int]]:
  """Align verse-numbered human translation entries to local ``मूलम्`` blocks.

  Returns ``(bodies_per_mula, range_labels_per_mula, stats)`` where ``range_labels[i]``
  is e.g. ``"4–5"`` when the translation on block ``i`` spans multiple local verses.
  """
  m_len = len(local_mulas)
  out_bodies: list[list[str]] = [[] for _ in range(m_len)]
  out_ranges: list[tuple[int, int] | None] = [None] * m_len
  mula_vnums = extract_mula_verse_numbers(local_mulas)
  max_local_v = max((vr[1] for vr in mula_vnums if vr is not None), default=0)

  # Map verse number -> local block index (monotonic first occurrence)
  v_to_idx: dict[int, int] = {}
  for idx, vr in enumerate(mula_vnums):
    if vr is None:
      continue
    for v in range(vr[0], vr[1] + 1):
      v_to_idx.setdefault(v, idx)

  matched_entries = 0
  unmatched_entries = 0
  last_idx = -1

  for e_idx, entry in enumerate(entries):
    sv = entry.start_v
    ev = entry.end_v
    if open_last_range and e_idx == len(entries) - 1 and max_local_v > ev:
      ev = max_local_v
    target_idx = v_to_idx.get(sv)
    if target_idx is None:
      # Try ±1 verse tolerance if strictly monotonic
      for cand_v in (sv + 1, sv - 1):
        cand_i = v_to_idx.get(cand_v)
        if cand_i is not None and cand_i >= last_idx:
          target_idx = cand_i
          break
    if target_idx is None or target_idx < last_idx:
      unmatched_entries += 1
      continue
    last_idx = target_idx
    matched_entries += 1
    out_bodies[target_idx].append(entry.rendered_markdown())
    if out_ranges[target_idx] is None:
      out_ranges[target_idx] = (sv, ev)
    else:
      prev_s, prev_e = out_ranges[target_idx]
      out_ranges[target_idx] = (min(prev_s, sv), max(prev_e, ev))

  final_bodies: list[str] = []
  final_labels: list[str] = []
  for idx in range(m_len):
    if not out_bodies[idx]:
      final_bodies.append("")
      final_labels.append("")
      continue
    final_bodies.append("\n\n".join(out_bodies[idx]).strip())
    vr = mula_vnums[idx]
    rng = out_ranges[idx]
    # Only annotate `(vv. a–b)` when the translation covers a wider range than this single local block
    if rng is not None and rng[1] > rng[0] and (vr is None or rng[1] > vr[1] or rng[0] < vr[0]):
      final_labels.append(f"{rng[0]}–{rng[1]}")
    else:
      final_labels.append("")

  inserted_slots = sum(1 for b in final_bodies if b)
  return final_bodies, final_labels, {
    "local_blocks": m_len,
    "source_entries": len(entries),
    "matched_entries": matched_entries,
    "unmatched_entries": unmatched_entries,
    "inserted_slots": inserted_slots,
  }


def _build_idf_grams(texts: Sequence[str], *, k: int = 6) -> tuple[list[set[str]], dict[str, float], list[float]]:
  import math

  gram_sets = [_char_ngrams(_norm_sanskrit_skeleton(t), k=k) for t in texts]
  df: collections.Counter[str] = collections.Counter()
  for gs in gram_sets:
    for g in gs:
      df[g] += 1
  n_docs = max(1, len(texts))
  idf = {g: math.log((n_docs + 1.0) / (c + 0.5)) for g, c in df.items()}
  norms = [math.sqrt(sum(idf[g] ** 2 for g in gs)) or 1.0 for gs in gram_sets]
  return gram_sets, idf, norms


def map_commentary_chapters_monotonic(
  commentary_groups: Sequence[tuple[str, Sequence[tuple[str, str]]]],
  local_chapters: Sequence[tuple[Any, str]],
  *,
  min_cos: float = 0.055,
  max_merge: int = 3,
) -> tuple[dict[Any, list[tuple[str, str]]], list[tuple[str, Any, float]]]:
  """Monotonically align Pramāṇa commentary chapter groups to ordered local chapters via IDF 6-gram cosine.

  Allows ``1:1`` matches, ``m:1`` merges of consecutive OCR-split commentary chapters
  (up to ``max_merge``), and clean skips of noise/frontmatter groups below ``min_cos``.
  """
  import math

  g_len = len(commentary_groups)
  c_len = len(local_chapters)
  if g_len == 0 or c_len == 0:
    return {}, []

  local_grams, idf, local_norms = _build_idf_grams([txt for _, txt in local_chapters], k=6)
  max_df = max(20, int(0.35 * c_len)) if c_len >= 30 else c_len + 1
  df_counts: collections.Counter[str] = collections.Counter()
  for gs in local_grams:
    for g_tok in gs:
      df_counts[g_tok] += 1
  idf_sq = {x: w * w for x, w in idf.items() if df_counts[x] <= max_df}
  postings: dict[str, list[int]] = collections.defaultdict(list)
  for c_idx, gs in enumerate(local_grams):
    for g_tok in gs:
      if g_tok in idf_sq:
        postings[g_tok].append(c_idx)
  # Recompute filtered local norms
  filt_norms = [
    math.sqrt(sum(idf_sq[x] for x in gs if x in idf_sq)) or 1.0 for gs in local_grams
  ]

  group_grams = [
    _char_ngrams(_norm_sanskrit_skeleton(" ".join(t for _, t in entries)), k=6)
    for _, entries in commentary_groups
  ]

  def _cos_all(gset: set[str]) -> list[float]:
    if not gset:
      return [0.0] * c_len
    gn_sq = 0.0
    dots: dict[int, float] = collections.defaultdict(float)
    for tok in gset:
      w2 = idf_sq.get(tok)
      if w2 is None:
        continue
      gn_sq += w2
      for c_idx in postings[tok]:
        dots[c_idx] += w2
    if gn_sq <= 0.0:
      return [0.0] * c_len
    gn = math.sqrt(gn_sq)
    row = [0.0] * c_len
    for c_idx, dot in dots.items():
      row[c_idx] = dot / (gn * filt_norms[c_idx])
    return row

  def _cos(gset: set[str], c_idx: int) -> float:
    if not gset:
      return 0.0
    inter = gset & local_grams[c_idx]
    if not inter:
      return 0.0
    gn = math.sqrt(sum(idf_sq.get(x, 0.0) for x in gset)) or 1.0
    dot = sum(idf_sq.get(x, 0.0) for x in inter)
    return dot / (gn * filt_norms[c_idx])

  sim = [_cos_all(group_grams[g]) for g in range(g_len)]
  # Only allow multi-group merges on the top candidate chapters per group (prevents O(G*C*|grams|) blowup)
  row_top: list[set[int]] = []
  for g in range(g_len):
    ranked = sorted(range(c_len), key=lambda c: sim[g][c], reverse=True)
    row_top.append(set(ranked[:6]))

  neg = -1e9
  dp = [[neg] * (c_len + 1) for _ in range(g_len + 1)]
  back: list[list[tuple[int, int, str] | None]] = [[None] * (c_len + 1) for _ in range(g_len + 1)]
  dp[0][0] = 0.0

  for g in range(g_len + 1):
    for c in range(c_len + 1):
      cur = dp[g][c]
      if cur <= neg / 2:
        continue
      # Skip local chapter for free (essential for subset commentaries covering 1 Skandha)
      if c < c_len and cur > dp[g][c + 1]:
        dp[g][c + 1] = cur
        back[g][c + 1] = (g, c, "skip_C")
      # Skip Pramāṇa group at cost `min_cos` so noise/frontmatter groups are rejected
      if g < g_len:
        v = cur - min_cos
        if v > dp[g + 1][c]:
          dp[g + 1][c] = v
          back[g + 1][c] = (g, c, "skip_G")
      # Match 1..max_merge consecutive Pramāṇa groups to local chapter `c`
      if g < g_len and c < c_len:
        sc1 = sim[g][c]
        if sc1 >= min_cos:
          v = cur + sc1
          if v > dp[g + 1][c + 1]:
            dp[g + 1][c + 1] = v
            back[g + 1][c + 1] = (g, c, "match")
        if sc1 >= min_cos * 0.65 and c in row_top[g]:
          acc_g = set(group_grams[g])
          for m_cnt in range(2, min(max_merge, g_len - g) + 1):
            sc_next = sim[g + m_cnt - 1][c]
            if sc_next < min_cos * 0.55 or c not in row_top[g + m_cnt - 1]:
              break
            acc_g |= group_grams[g + m_cnt - 1]
            sc_comb = _cos(acc_g, c)
            # Reward slightly better than skipping individual fragments when combined fits well
            v = cur + sc_comb + 0.15 * sc_next
            if sc_comb >= min_cos and v > dp[g + m_cnt][c + 1]:
              dp[g + m_cnt][c + 1] = v
              back[g + m_cnt][c + 1] = (g, c, "match")

  mapped: dict[Any, list[tuple[str, str]]] = collections.OrderedDict()
  trace: list[tuple[str, Any, float]] = []
  cg, cc = g_len, c_len
  raw_steps: list[tuple[int, int, int]] = []
  while cg > 0 or cc > 0:
    step = back[cg][cc]
    assert step is not None
    pg, pc, op = step
    if op == "match":
      raw_steps.append((pg, cg, pc))
    cg, cc = pg, pc
  raw_steps.reverse()

  for pg, cg, pc in raw_steps:
    local_key = local_chapters[pc][0]
    merged_entries: list[tuple[str, str]] = []
    for g_idx in range(pg, cg):
      gid, entries = commentary_groups[g_idx]
      merged_entries.extend(entries)
      trace.append((gid, local_key, round(sim[g_idx][pc], 4)))
    mapped[local_key] = merged_entries

  return mapped, trace


_COMM_LEAD_SPLIT_RE = re.compile(r"\biti\b|\|\||\|", re.I)
_COMM_TRAILING_VNUM_RE = re.compile(r"\|\|\s*(\d{1,3})(?:\s*[-–—]\s*\d{1,3})?\s*\|\|")


def _commentary_vnum_hint(loc: str, text: str) -> int | None:
  parts = loc.split(".")
  if parts and parts[-1].isdigit():
    return int(parts[-1])
  m = _COMM_TRAILING_VNUM_RE.search(text)
  if m:
    return int(m.group(1))
  return None


def align_sanskrit_commentary_to_mula_blocks(
  local_mulas: Sequence[str],
  commentary_entries: Sequence[tuple[str, str]],
  *,
  min_score: float = 0.12,
  strip_prefix_re: str | None = None,
  max_per_mula: int = 4,
) -> tuple[list[str], dict[str, int]]:
  """Align Pramāṇa IAST Sanskrit commentary entries to local ``मूलम्`` blocks via pratīka + IDF monotonic DP.

  Combines opening-pratīka overlap (high weight), full-entry IDF 5-gram coverage of the
  target ``मूलम्`` block, and a gentle verse-number proximity tie-breaker (only active when
  genuine Sanskrit overlap is present). Returns ``(devanagari_bodies_per_mula, stats)``.
  """
  m_len = len(local_mulas)
  n_len = len(commentary_entries)
  if m_len == 0 or n_len == 0:
    return [""] * m_len, {
      "local_blocks": m_len,
      "source_entries": n_len,
      "matched_entries": 0,
      "unmatched_entries": n_len,
      "inserted_slots": 0,
    }

  mula_g5, idf5, _ = _build_idf_grams(local_mulas, k=5)
  mula_g4, idf4, _ = _build_idf_grams(local_mulas, k=4)
  mula_w5 = [sum(idf5[g] for g in gs) or 1.0 for gs in mula_g5]
  mula_vnums = extract_mula_verse_numbers(local_mulas)
  mula_v = [vr[0] if vr is not None else (i + 1) for i, vr in enumerate(mula_vnums)]

  scores = [[0.0] * n_len for _ in range(m_len)]
  for j, (loc, raw_txt) in enumerate(commentary_entries):
    cleaned_raw = re.sub(strip_prefix_re, "", raw_txt).strip() if strip_prefix_re else raw_txt
    skel = _norm_sanskrit_skeleton(cleaned_raw)
    if len(skel) < 4:
      continue
    # Opening pratīka: text before first `iti` / `|` / `||`, capped to 75 normalized chars
    lead_raw = _COMM_LEAD_SPLIT_RE.split(cleaned_raw, maxsplit=1)[0]
    lead_skel = _norm_sanskrit_skeleton(lead_raw)[:75]
    if len(lead_skel) < 6:
      lead_skel = skel[:65]
    lead_g4 = _char_ngrams(lead_skel, k=4)
    lead_w = sum(idf4.get(g, 0.3) for g in lead_g4) or 1.0
    full_g5 = _char_ngrams(skel, k=5)
    v_hint = _commentary_vnum_hint(loc, cleaned_raw)

    for i in range(m_len):
      inter_lead = lead_g4 & mula_g4[i]
      lead_cov = sum(idf4[g] for g in inter_lead) / lead_w if inter_lead else 0.0
      inter_full = full_g5 & mula_g5[i]
      full_cov = sum(idf5[g] for g in inter_full) / mula_w5[i] if inter_full else 0.0
      base = 0.55 * lead_cov + 0.45 * full_cov
      if base >= 0.06 and v_hint is not None:
        dist = abs(v_hint - mula_v[i])
        if dist <= 6:
          base += 0.06 * (1.0 - dist / 6.0)
      scores[i][j] = base

  neg = -1e9
  dp = [[neg] * (n_len + 1) for _ in range(m_len + 1)]
  back: list[list[tuple[int, int, str] | None]] = [[None] * (n_len + 1) for _ in range(m_len + 1)]
  dp[0][0] = 0.0

  for i in range(m_len + 1):
    for j in range(n_len + 1):
      cur = dp[i][j]
      if cur <= neg / 2:
        continue
      # Skip uncommented local verse for free
      if i < m_len and cur > dp[i + 1][j]:
        dp[i + 1][j] = cur
        back[i + 1][j] = (i, j, "skip_L")
      # Skip unmatched commentary entry at cost `min_score`
      if j < n_len:
        v = cur - min_score
        if v > dp[i][j + 1]:
          dp[i][j + 1] = v
          back[i][j + 1] = (i, j, "skip_C")
      # Match 1..4 consecutive commentary entries onto local verse `i`
      if i < m_len and j < n_len:
        sc = scores[i][j]
        if sc >= min_score:
          v = cur + sc
          if v > dp[i + 1][j + 1]:
            dp[i + 1][j + 1] = v
            back[i + 1][j + 1] = (i, j, "match")
          acc = sc
          for k_cnt in range(2, min(max(1, max_per_mula) + 1, n_len - j + 1)):
            sc_k = scores[i][j + k_cnt - 1]
            if sc_k < min_score * 0.70:
              break
            acc += sc_k
            v = cur + acc
            if v > dp[i + 1][j + k_cnt]:
              dp[i + 1][j + k_cnt] = v
              back[i + 1][j + k_cnt] = (i, j, "match")

  assigned: list[list[str]] = [[] for _ in range(m_len)]
  matched_entries = 0
  ci, cj = m_len, n_len
  raw_matches: list[tuple[int, int, int]] = []
  while ci > 0 or cj > 0:
    step = back[ci][cj]
    assert step is not None
    pi, pj, op = step
    if op == "match":
      raw_matches.append((pi, pj, cj))
    ci, cj = pi, pj
  raw_matches.reverse()

  for l_idx, j_start, j_end in raw_matches:
    for j in range(j_start, j_end):
      deva = transliterate_indike_sa_to_devanagari(
        commentary_entries[j][1], strip_prefix_re=strip_prefix_re
      )
      if deva:
        assigned[l_idx].append(deva)
        matched_entries += 1

  out = ["\n\n".join(parts).strip() if parts else "" for parts in assigned]
  inserted_slots = sum(1 for x in out if x)
  return out, {
    "local_blocks": m_len,
    "source_entries": n_len,
    "matched_entries": matched_entries,
    "unmatched_entries": n_len - matched_entries,
    "inserted_slots": inserted_slots,
  }


def insert_commentary_or_translation_blocks(
  md_text: str,
  block_bodies: Sequence[str],
  *,
  summary_title: str,
  position: str = "above_mula",
  mula_title_pattern: str = r"^मूलम्$",
  range_labels: Sequence[str] | None = None,
  prefer_before_summary: str | None = GEMINI_SUMMARY_TITLE,
  wrap_sarvash_tikah: bool = True,
) -> tuple[str, int]:
  """Idempotently insert/update translation or commentary blocks relative to ``मूलम्``.

  - ``position="above_mula"`` inserts directly above ``मूलम्`` (or before
    ``prefer_before_summary`` when that block sits immediately above ``मूलम्``).
  - ``position="below_mula"`` inserts at the end of the enclosing ``सर्वाष् टीकाः``
    block (or directly below ``मूलम्`` if unwrapped).
  """
  from doc_curation.md.content_processor.commentary import helper as commentary_helper
  from doc_curation.md.content_processor.details import common as details_common

  mula_blocks = details_common.parse_details(
    md_text,
    title_pattern=mula_title_pattern,
    skip_js_includes=True,
    recursive=True,
    require_summary=True,
  )
  if not mula_blocks:
    return md_text, 0

  sarva_blocks = details_common.parse_details(
    md_text,
    title_pattern=r"^सर्वाष् टीकाः$",
    skip_js_includes=True,
    recursive=False,
    require_summary=True,
  )
  existing_same = details_common.parse_details(
    md_text,
    title_pattern=rf"^{re.escape(summary_title)}(?:\s*\(vv\.\s*[^)]+\))?$",
    skip_js_includes=True,
    recursive=True,
    require_summary=True,
  )
  prefer_blocks = (
    details_common.parse_details(
      md_text,
      title_pattern=rf"^{re.escape(prefer_before_summary)}$",
      skip_js_includes=True,
      recursive=True,
      require_summary=True,
    )
    if prefer_before_summary and position == "above_mula"
    else []
  )
  prefer_by_end = {b.end: b for b in prefer_blocks}

  def _owning_sarva(blk: Any) -> Any | None:
    for sb in sarva_blocks:
      if sb.start < blk.start and blk.end < sb.end:
        return sb
    return None

  edits: list[tuple[int, int, str]] = []
  inserted = 0
  any_unwrapped = False
  n_pairs = min(len(mula_blocks), len(block_bodies))
  for idx in range(n_pairs):
    body = (block_bodies[idx] or "").strip()
    if not body:
      continue
    mula_blk = mula_blocks[idx]
    rlabel = range_labels[idx] if (range_labels and idx < len(range_labels)) else ""
    full_title = f"{summary_title} (vv. {rlabel})" if rlabel else summary_title
    new_block = format_translation_details_block(body, summary_title=full_title)
    owner = _owning_sarva(mula_blk)
    if owner is None:
      any_unwrapped = True

    # Idempotent update if a matching block already exists in this cluster
    existing_hit = None
    if owner is not None:
      for eb in existing_same:
        if owner.start < eb.start and eb.end < owner.end:
          existing_hit = eb
          break
    else:
      # Check immediately before or after mula_blk
      prev_ws = mula_blk.start
      while prev_ws > 0 and md_text[prev_ws - 1] in " \t\r\n":
        prev_ws -= 1
      next_ws = mula_blk.end
      while next_ws < len(md_text) and md_text[next_ws] in " \t\r\n":
        next_ws += 1
      for eb in existing_same:
        if eb.end == prev_ws or eb.start == next_ws:
          existing_hit = eb
          break

    if existing_hit is not None:
      edits.append((existing_hit.start, existing_hit.end, new_block))
      inserted += 1
      continue

    if position == "above_mula":
      anchor = mula_blk.start
      # Place human translation ahead of machine translation (`Gemini 3.8 Flash`) if directly above
      prev_ws = anchor
      while prev_ws > 0 and md_text[prev_ws - 1] in " \t\r\n":
        prev_ws -= 1
      prev_pref = prefer_by_end.get(prev_ws)
      if prev_pref is not None and (owner is None or prev_pref.start > owner.start):
        anchor = prev_pref.start
      edits.append((anchor, anchor, f"{new_block}\n\n"))
      inserted += 1
    elif position == "below_mula":
      if owner is not None:
        close_tag = "</details>"
        close_pos = owner.end - len(close_tag)
        trim_pos = close_pos
        while trim_pos > owner.start and md_text[trim_pos - 1] in " \t\r\n":
          trim_pos -= 1
        edits.append((trim_pos, close_pos, f"\n\n{new_block}\n"))
      else:
        edits.append((mula_blk.end, mula_blk.end, f"\n\n{new_block}"))
      inserted += 1
    else:
      raise ValueError(f"Unsupported position: {position!r}")

  if not edits:
    return md_text, 0

  updated = md_text
  for s, e, repl in sorted(edits, key=lambda x: x[0], reverse=True):
    updated = f"{updated[:s]}{repl}{updated[e:]}"

  if wrap_sarvash_tikah and any_unwrapped:
    updated = commentary_helper.wrap_vedic_details(updated)

  updated = _LEADING_DETAILS_INDENT_RE.sub("", updated)
  return updated, inserted


def append_attribution_to_index(
  index_path: str | Path,
  payload: dict[str, Any],
  *,
  summary_prefix: str,
  fallback_edition: str = "",
) -> bool:
  """Idempotently append a collapsible Pramāṇa attribution block to ``_index.md``."""
  idx_p = Path(index_path)
  if not idx_p.is_file():
    return False
  idx_txt = idx_p.read_text(encoding="utf-8")
  marker = f"{summary_prefix} - विस्तारः"
  if marker in idx_txt:
    return False
  attr_block = format_attribution_details(
    payload, summary_prefix=summary_prefix, fallback_edition=fallback_edition
  )
  idx_p.write_text(f"{idx_txt.rstrip()}\n\n{attr_block}\n", encoding="utf-8")
  return True


# ---------------------------------------------------------------------------
# Unnumbered English prose translations -> verse alignment (English+Sanskrit DP)
# ---------------------------------------------------------------------------

_EN_STOPWORDS = frozenset({
  "a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "at", "by", "for",
  "with", "from", "into", "unto", "upon", "about", "that", "this", "these", "those",
  "which", "who", "whom", "whose", "what", "when", "where", "while", "then", "thus",
  "therefore", "there", "here", "his", "her", "its", "their", "our", "your", "thy",
  "my", "he", "she", "it", "they", "we", "you", "thou", "thee", "him", "them", "us",
  "me", "is", "are", "was", "were", "be", "been", "being", "am", "art", "hast",
  "hath", "has", "have", "had", "do", "does", "did", "doth", "dost", "shall", "shalt",
  "will", "wilt", "would", "should", "may", "might", "can", "could", "must", "not",
  "no", "nor", "all", "every", "each", "some", "any", "such", "as", "so", "than",
  "too", "very", "also", "even", "now", "again", "after", "before", "over", "under",
  "between", "through", "out", "up", "down", "off", "one", "two", "said", "spoke",
  "replied", "asked", "answered", "addressed", "having", "o", "oh", "ye",
})

_SENT_ABBREV_RE = re.compile(
  r"(?:\b(?:Dr|Prof|Mr|Mrs|Ms|Rev|St|Vol|Chap|Ch|Sec|No|Nos|vs|vv|v|pp|p|cf|etc|viz|i\.e|e\.g|A\.D|B\.C|Bk|Pt|Ed|tr|trans|fn|Note|Lit|Fig)|(?:\b[A-Z]))\.$"
)
_EN_SPEAKER_LEAD_RE = re.compile(
  r"^\s*(?:\(\s*)?([A-Za-zÀ-ỹāīūṛṝḷēōṃḥṅñṭḍṇśṣç'\-\s]{2,42}?)\s+"
  r"(?:said|spoke|replied|asked|exclaimed|continued|answered|addressed|observed)\s*[:.,—–\-\)\"“]+",
  re.I,
)
_SA_SPEAKER_LEAD_RE = re.compile(
  r"^\s*(?:॥\s*)?(?:\(\s*)?([^\n।॥]{2,45}?)\s*"
  r"(?:उवाच|ोवाच|्युवाच|रुवाच|नुवाच|उषाच|ऊचुः|उचुः|्यूचुः|ऊचतुः|वूचतुः)",
)


def normalize_indic_english_tokens(text: str) -> list[str]:
  """Normalize English + Indological transliteration tokens for cross-edition matching.

  Folds 19th-century orthography (``Puńd́aríkáksha``, ``Pāraçara``, ``Vishńu``, ``Víswabhávana``)
  and modern IAST/English (``Puṇḍarīkākṣa``, ``Parāśara``, ``Viṣṇu``, ``Viśvabhāvana``) to
  identical stems.
  """
  import unicodedata

  # Strip Markdown footnote refs/defs before tokenizing; map 19th-c. `ç` (= ś) before NFKD
  s = re.sub(r"\[\^[^\]]+\]", " ", text or "").replace("ç", "s").replace("Ç", "s")
  s = unicodedata.normalize("NFKD", s)
  s = "".join(ch for ch in s if not unicodedata.combining(ch)).lower()
  tokens: list[str] = []
  for raw in re.findall(r"[a-z]{3,}", s):
    if raw in _EN_STOPWORDS:
      continue
    w = raw
    # Fold Indological consonant/vowel spelling variants
    w = w.replace("ksh", "ks").replace("x", "ks").replace("sh", "s").replace("ch", "c")
    w = w.replace("ee", "i").replace("oo", "u").replace("w", "v").replace("ph", "f")
    w = w.replace("bh", "b").replace("dh", "d").replace("gh", "g").replace("jh", "j")
    w = w.replace("kh", "k").replace("th", "t")
    w = re.sub(r"(.)\1+", r"\1", w)
    # Light English suffix stripping
    for suf in ("ingly", "ation", "ment", "ness", "ing", "ied", "ed", "es", "ly", "s"):
      if len(w) > len(suf) + 3 and w.endswith(suf):
        w = w[: -len(suf)]
        break
    if len(w) >= 3 and w not in _EN_STOPWORDS:
      tokens.append(w)
  return tokens


def _extract_speaker_stem(text: str, *, is_sanskrit: bool) -> str:
  if is_sanskrit:
    m = _SA_SPEAKER_LEAD_RE.search((text or "").splitlines()[0] if (text or "").splitlines() else "")
    if not m:
      return ""
    raw = m.group(1).strip()
    skel = _norm_sanskrit_skeleton(raw)
    # Drop common honorific prefixes like `sri`, `bhagavan`
    for pref in ("sri", "vagavan", "vragavan", "deva", "muni"):
      if skel.startswith(pref) and len(skel) > len(pref) + 3:
        skel = skel[len(pref) :]
    return skel[-10:] if len(skel) > 10 else skel
  m = _EN_SPEAKER_LEAD_RE.match(text or "")
  if not m:
    return ""
  toks = normalize_indic_english_tokens(m.group(1))
  toks = [t for t in toks if t not in {"sri", "lord", "sage", "muni", "rishi", "risi", "king", "divine", "great", "blessed", "holy", "glorious"}]
  return toks[-1] if toks else ""


def split_english_prose_sentences(text: str) -> list[str]:
  """Split English prose into sentences without breaking abbreviations, speaker headers, or footnotes."""
  s = re.sub(r"[ \t]+", " ", (text or "").strip())
  if not s:
    return []
  # Split on sentence-ending punctuation (+ optional closing quote + optional `[^fn]` markers)
  # followed by whitespace and a likely sentence start.
  parts: list[str] = []
  start = 0
  pat = re.compile(
    r'([.!?]+(?:["”’\'\)\]]*)(?:\s*\[\^[^\]]+\])*)\s+(?=(?:["“‘\'\(\[]*[A-Z]|\[?\^))'
  )
  for m in pat.finditer(s):
    cand = s[start : m.end(1)].strip()
    # Don't split after known abbreviations (`Dr.`, `Vol.`, `etc.`, `F.`)
    base_before_fn = re.sub(r'(?:["”’\'\)\]]|\s*\[\^[^\]]+\])+$', "", cand)
    if _SENT_ABBREV_RE.search(base_before_fn):
      continue
    # Don't strand a tiny speaker lead (`(Jaimini spoke.)`) alone
    if len(cand) < 42 and _EN_SPEAKER_LEAD_RE.match(cand) and not re.search(r'["“]', cand):
      continue
    parts.append(cand)
    start = m.end()
  tail = s[start:].strip()
  if tail:
    parts.append(tail)
  # Merge any accidentally tiny trailing fragment (`<15` chars without verb) onto previous
  merged: list[str] = []
  for p in parts:
    if merged and len(p) < 18 and not re.search(r"[A-Za-z]{4,}", p):
      merged[-1] = f"{merged[-1]} {p}"
    else:
      merged.append(p)
  return merged or [s]


def split_verse_translation_to_couplets(
  passage: IndikePassage,
  *,
  lines_per_unit: int = 2,
) -> list[IndikePassage]:
  """Split a metrical English translation passage (e.g. Griffith) into rhyming-couplet units.

  Preserves Markdown hard line breaks (``  \\n``) inside each couplet, folds a trailing single
  line into the preceding couplet when ``len(lines) > lines_per_unit >= 2``, and binds each
  scoped footnote from ``passage.notes`` exclusively to the couplet referencing ``[^nid]``
  (attaching any unreferenced passage-level note to the final couplet).
  """
  lines = [ln.strip() for ln in (passage.prose or "").splitlines() if ln.strip()]
  if not lines:
    return []
  if lines_per_unit <= 0 or len(lines) <= lines_per_unit:
    return [
      IndikePassage(
        loc=passage.loc,
        section=passage.section,
        kind="verse",
        prose="  \n".join(lines),
        notes=passage.notes,
      )
    ]

  chunks: list[list[str]] = [
    lines[i : i + lines_per_unit] for i in range(0, len(lines), lines_per_unit)
  ]
  if lines_per_unit >= 2 and len(chunks) >= 2 and len(chunks[-1]) == 1:
    chunks[-2].extend(chunks.pop())

  note_lookup = dict(passage.notes)
  used_nids: set[str] = set()
  chunk_notes: list[list[tuple[str, str]]] = []
  chunk_texts: list[str] = []
  for ch in chunks:
    txt = "  \n".join(ch)
    chunk_texts.append(txt)
    refs = re.findall(r"\[\^([^\]]+)\]", txt)
    seen_here: set[str] = set()
    cn: list[tuple[str, str]] = []
    for nid in refs:
      if nid in note_lookup and nid not in seen_here:
        seen_here.add(nid)
        used_nids.add(nid)
        cn.append((nid, note_lookup[nid]))
    chunk_notes.append(cn)

  for nid, nbody in passage.notes:
    if nid not in used_nids:
      chunk_notes[-1].append((nid, nbody))

  return [
    IndikePassage(
      loc=f"{passage.loc}_c{idx + 1}",
      section=passage.section,
      kind="verse",
      prose=txt,
      notes=tuple(cn),
    )
    for idx, (txt, cn) in enumerate(zip(chunk_texts, chunk_notes))
  ]


_PAIRED_NOTE_HDR_RE = re.compile(r"^\[(\d+)\]\s*:?\s*$")
_INLINE_BRACKET_NOTE_RE = re.compile(r"\[(\d{1,3})\]")


def parse_prose_chapters_with_notes(
  payload: dict[str, Any],
  *,
  chapter_key_fn: Callable[[str], Any | None],
  work_tag: str = "en",
  synopsis_first_para: bool = False,
) -> dict[Any, tuple[str, list[IndikePassage]]]:
  """Group Pramāṇa unnumbered English prose passages + notes by chapter key.

  Supports BOTH parent-keyed footnotes (e.g. Wilson ``1.1.3.n1`` → ``1.1.3``) and
  chapter-grouped numbered note pairs (e.g. Pargiter / Garuḍa Dutt ``[1]:`` + note body
  referenced via inline ``[1]`` markers). Returns ``ch_key -> (synopsis, passages)``.
  """
  raw_entries = payload.get("passages") or []
  prose_by_ch: dict[Any, list[tuple[str, str, str]]] = collections.OrderedDict()
  parent_notes: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)
  paired_notes_by_ch: dict[Any, dict[str, str]] = collections.defaultdict(dict)
  pending_note_num: dict[Any, str | None] = collections.defaultdict(lambda: None)

  prose_locs: set[str] = set()
  for entry in raw_entries:
    if not isinstance(entry, dict):
      continue
    loc = str(entry.get("loc") or "").strip()
    kind = str(entry.get("kind") or "").strip()
    txt = str(entry.get("text") or "").strip()
    if not loc or not txt:
      continue
    ck = chapter_key_fn(loc)
    if ck is None:
      continue
    if kind == "note":
      # Check paired `[K]:` header + following note body (Pargiter / Garuda Dutt style)
      m_hdr = _PAIRED_NOTE_HDR_RE.match(txt)
      if m_hdr:
        pending_note_num[ck] = m_hdr.group(1)
        continue
      if pending_note_num[ck] is not None:
        n_num = pending_note_num[ck]
        pending_note_num[ck] = None
        cleaned_n = " ".join(clean_indike_en_line(ln) for ln in txt.splitlines() if ln.strip())
        if cleaned_n:
          paired_notes_by_ch[ck][n_num] = cleaned_n
        continue
      # Otherwise parent-keyed note (`1.1.3.n1` -> parent `1.1.3`, Wilson style)
      cleaned_n = " ".join(clean_indike_en_line(ln) for ln in txt.splitlines() if ln.strip())
      if cleaned_n and ".n" in loc:
        parent_loc = loc.rsplit(".n", 1)[0]
        nid = _sanitize_note_id(f"{work_tag}_{loc}")
        parent_notes[parent_loc].append((nid, cleaned_n))
      continue
    if kind in ("chapter", "section"):
      continue
    if re.match(r"^(?:\d{1,4}|[IVXLCDM]{1,8})\.?$", txt):
      continue
    prose_locs.add(loc)
    cleaned_p = "\n".join(clean_indike_en_line(ln) for ln in txt.splitlines() if ln.strip())
    if cleaned_p:
      prose_by_ch.setdefault(ck, []).append((loc, kind or "prose", cleaned_p))

  out: dict[Any, tuple[str, list[IndikePassage]]] = collections.OrderedDict()
  for ck, items in prose_by_ch.items():
    ch_tag = _sanitize_note_id(str(ck))
    note_map = paired_notes_by_ch.get(ck, {})
    synopsis = ""
    start_idx = 0
    if synopsis_first_para and len(items) >= 2:
      # Treat short unquoted first paragraph before the opening invocation/speech as synopsis
      cand = items[0][2]
      if len(cand) < 900 and "“" not in cand and not _EN_SPEAKER_LEAD_RE.match(cand):
        synopsis = cand
        start_idx = 1

    built: list[IndikePassage] = []
    for loc, kind, raw_p in items[start_idx:]:
      attached: list[tuple[str, str]] = []
      seen_ids: set[str] = set()

      def _sub_inline(match: re.Match[str]) -> str:
        num = match.group(1)
        if num in note_map:
          nid = _sanitize_note_id(f"{work_tag}_{ch_tag}_n{num}")
          if nid not in seen_ids:
            seen_ids.add(nid)
            attached.append((nid, note_map[num]))
          return f"[^{nid}]"
        return match.group(0)

      prose_txt = _INLINE_BRACKET_NOTE_RE.sub(_sub_inline, raw_p) if note_map else raw_p
      if loc in parent_notes:
        p_notes = parent_notes[loc]
        markers = " ".join(f"[^{nid}]" for nid, _ in p_notes)
        prose_txt = f"{prose_txt} {markers}".strip()
        attached.extend(p_notes)

      built.append(
        IndikePassage(
          loc=loc,
          section=str(ck),
          kind=kind,
          prose=prose_txt,
          notes=tuple(attached),
        )
      )
    if built or synopsis:
      out[ck] = (synopsis, built)
  return out


def map_english_chapters_monotonic(
  prose_chapters: Sequence[tuple[Any, str]],
  local_ref_chapters: Sequence[tuple[Any, str]],
  *,
  min_cos: float = 0.06,
  max_merge: int = 3,
) -> tuple[dict[Any, list[Any]], list[tuple[Any, Any, float]]]:
  """Monotonically align English prose chapters to local English-reference chapters via IDF cosine.

  Returns ``(local_key -> [source_ch_keys], trace)`` supporting ``1:1``, ``m:1`` merges,
  and skips when chapter numbering diverges across recensions (e.g. Garuḍa Dutt 248 chs
  vs. Mādhva Ācāra-kāṇḍa 240 chs).
  """
  import math

  g_len = len(prose_chapters)
  c_len = len(local_ref_chapters)
  if g_len == 0 or c_len == 0:
    return {}, []

  local_toks = [set(normalize_indic_english_tokens(txt)) for _, txt in local_ref_chapters]
  df: collections.Counter[str] = collections.Counter()
  for ts in local_toks:
    for t in ts:
      df[t] += 1
  max_df = max(15, int(0.45 * c_len)) if c_len >= 25 else c_len + 1
  idf_sq = {
    t: math.log((c_len + 1.0) / (cnt + 0.5)) ** 2
    for t, cnt in df.items()
    if cnt <= max_df
  }
  postings: dict[str, list[int]] = collections.defaultdict(list)
  for c_idx, ts in enumerate(local_toks):
    for t in ts:
      if t in idf_sq:
        postings[t].append(c_idx)
  local_norms = [math.sqrt(sum(idf_sq[t] for t in ts if t in idf_sq)) or 1.0 for ts in local_toks]

  group_toks = [set(normalize_indic_english_tokens(txt)) for _, txt in prose_chapters]

  def _cos_all(tset: set[str]) -> list[float]:
    if not tset:
      return [0.0] * c_len
    gn_sq = 0.0
    dots: dict[int, float] = collections.defaultdict(float)
    for tok in tset:
      w2 = idf_sq.get(tok)
      if w2 is None:
        continue
      gn_sq += w2
      for c_idx in postings[tok]:
        dots[c_idx] += w2
    if gn_sq <= 0.0:
      return [0.0] * c_len
    gn = math.sqrt(gn_sq)
    row = [0.0] * c_len
    for c_idx, dot in dots.items():
      row[c_idx] = dot / (gn * local_norms[c_idx])
    return row

  def _cos(tset: set[str], c_idx: int) -> float:
    inter = tset & local_toks[c_idx]
    if not inter:
      return 0.0
    gn = math.sqrt(sum(idf_sq.get(x, 0.0) for x in tset)) or 1.0
    dot = sum(idf_sq.get(x, 0.0) for x in inter)
    return dot / (gn * local_norms[c_idx])

  sim = [_cos_all(group_toks[g]) for g in range(g_len)]
  row_top = [set(sorted(range(c_len), key=lambda c: sim[g][c], reverse=True)[:6]) for g in range(g_len)]

  neg = -1e9
  dp = [[neg] * (c_len + 1) for _ in range(g_len + 1)]
  back: list[list[tuple[int, int, str] | None]] = [[None] * (c_len + 1) for _ in range(g_len + 1)]
  dp[0][0] = 0.0

  for g in range(g_len + 1):
    for c in range(c_len + 1):
      cur = dp[g][c]
      if cur <= neg / 2:
        continue
      if c < c_len and cur > dp[g][c + 1]:
        dp[g][c + 1] = cur
        back[g][c + 1] = (g, c, "skip_C")
      if g < g_len:
        v = cur - min_cos
        if v > dp[g + 1][c]:
          dp[g + 1][c] = v
          back[g + 1][c] = (g, c, "skip_G")
      if g < g_len and c < c_len:
        sc1 = sim[g][c]
        if sc1 >= min_cos:
          v = cur + sc1
          if v > dp[g + 1][c + 1]:
            dp[g + 1][c + 1] = v
            back[g + 1][c + 1] = (g, c, "match")
        if sc1 >= min_cos * 0.65 and c in row_top[g]:
          acc = set(group_toks[g])
          for m_cnt in range(2, min(max_merge, g_len - g) + 1):
            sc_next = sim[g + m_cnt - 1][c]
            if sc_next < min_cos * 0.55 or c not in row_top[g + m_cnt - 1]:
              break
            acc |= group_toks[g + m_cnt - 1]
            sc_comb = _cos(acc, c)
            v = cur + sc_comb + 0.15 * sc_next
            if sc_comb >= min_cos and v > dp[g + m_cnt][c + 1]:
              dp[g + m_cnt][c + 1] = v
              back[g + m_cnt][c + 1] = (g, c, "match")

  mapped: dict[Any, list[Any]] = collections.OrderedDict()
  trace: list[tuple[Any, Any, float]] = []
  cg, cc = g_len, c_len
  steps: list[tuple[int, int, int]] = []
  while cg > 0 or cc > 0:
    step = back[cg][cc]
    assert step is not None
    pg, pc, op = step
    if op == "match":
      steps.append((pg, cg, pc))
    cg, cc = pg, pc
  steps.reverse()

  for pg, cg, pc in steps:
    lk = local_ref_chapters[pc][0]
    src_keys: list[Any] = []
    for g_idx in range(pg, cg):
      sk = prose_chapters[g_idx][0]
      src_keys.append(sk)
      trace.append((sk, lk, round(sim[g_idx][pc], 4)))
    mapped[lk] = src_keys
  return mapped, trace


def align_prose_translation_to_verses(
  local_mulas: Sequence[str],
  prose_passages: Sequence[IndikePassage],
  *,
  local_ref_en: Sequence[str] | None = None,
  split_couplets: bool = False,
  lines_per_couplet: int = 2,
) -> tuple[list[str], list[str], dict[str, int]]:
  """Verse-align unnumbered English prose or metrical-couplet passages to local ``मूलम्`` blocks.

  Combines chapter-IDF English overlap against existing per-verse English reference
  (``Gemini 3.8 Flash`` / ``AN Narasimhan``) when available, direct Sanskrit proper-noun /
  stem anchors against ``local_mulas``, speaker-introducer anchors, and monotonic flow.
  When ``split_couplets=True``, splits multi-line metrical passages via
  :func:`split_verse_translation_to_couplets` and preserves line breaks inside each couplet.
  Preserves 100% of prose sentences / couplets and binds scoped footnotes near use inside each
  owning verse block. Annotates ``range_labels`` (``a–b``) when condensed prose spans
  multiple local verses.
  """
  import math

  v_len = len(local_mulas)
  if v_len == 0 or not prose_passages:
    return [""] * v_len, [""] * v_len, {
      "local_blocks": v_len,
      "sentences": 0,
      "inserted_slots": 0,
      "notes_bound": 0,
    }

  # 1. Split passages into ordered sentence (or couplet) units carrying their scoped note definitions
  units: list[tuple[int, str, list[tuple[str, str]]]] = []  # (para_idx, unit_text, notes)
  if split_couplets:
    unit_idx = 0
    for pas in prose_passages:
      for cp in split_verse_translation_to_couplets(pas, lines_per_unit=lines_per_couplet):
        units.append((unit_idx, cp.prose, list(cp.notes)))
        unit_idx += 1
  else:
    for p_idx, pas in enumerate(prose_passages):
      sents = split_english_prose_sentences(pas.prose)
      if not sents:
        continue
      note_lookup = dict(pas.notes)
      used_nids: set[str] = set()
      sent_notes_list: list[list[tuple[str, str]]] = []
      for st in sents:
        refs = re.findall(r"\[\^([^\]]+)\]", st)
        sn = [(nid, note_lookup[nid]) for nid in refs if nid in note_lookup]
        for nid, _ in sn:
          used_nids.add(nid)
        sent_notes_list.append(sn)
      # Attach any unreferenced passage-level notes cleanly onto the last sentence of the paragraph
      for nid, nbody in pas.notes:
        if nid not in used_nids:
          sent_notes_list[-1].append((nid, nbody))
      for st, sn in zip(sents, sent_notes_list):
        units.append((p_idx, st, sn))

  s_len = len(units)
  if s_len == 0:
    return [""] * v_len, [""] * v_len, {
      "local_blocks": v_len,
      "sentences": 0,
      "inserted_slots": 0,
      "notes_bound": 0,
    }

  # 2. Build chapter-IDF features for local verses (English ref + Sanskrit skeleton + speaker)
  ref_en = list(local_ref_en) if local_ref_en is not None else [""] * v_len
  if len(ref_en) < v_len:
    ref_en.extend([""] * (v_len - len(ref_en)))

  v_en_toks = [set(normalize_indic_english_tokens(r)) for r in ref_en]
  en_df: collections.Counter[str] = collections.Counter()
  for ts in v_en_toks:
    for t in ts:
      en_df[t] += 1
  en_idf = {t: math.log((v_len + 1.0) / (c + 0.5)) for t, c in en_df.items()}
  v_en_norm = [math.sqrt(sum(en_idf[t] ** 2 for t in ts)) or 1.0 for ts in v_en_toks]

  v_sa_grams = [_char_ngrams(_norm_sanskrit_skeleton(mu), k=4) for mu in local_mulas]
  v_speakers = [
    _extract_speaker_stem(mu, is_sanskrit=True) or _extract_speaker_stem(ref_en[i], is_sanskrit=False)
    for i, mu in enumerate(local_mulas)
  ]

  # Cumulative character fractions for gentle monotonic position prior
  total_chars = sum(len(u[1]) for u in units) or 1
  cum = 0
  sent_pos: list[float] = []
  for _, st, _ in units:
    sent_pos.append((cum + 0.5 * len(st)) / total_chars)
    cum += len(st)

  # 3. Compute sentence-to-verse similarity matrix `score[s][v]` (and pure lexical signal `lex[s][v]`)
  score = [[0.0] * v_len for _ in range(s_len)]
  lex_score = [[0.0] * v_len for _ in range(s_len)]
  for s_idx, (_, st, _) in enumerate(units):
    s_toks = set(normalize_indic_english_tokens(st))
    s_en_norm = math.sqrt(sum(en_idf.get(t, 0.5) ** 2 for t in s_toks)) or 1.0
    # Indic proper-noun / stem 4-grams from sentence for direct Sanskrit fallback
    s_sa_grams: set[str] = set()
    for t in s_toks:
      if len(t) >= 4:
        s_sa_grams |= _char_ngrams(t, k=4)
    s_spk = _extract_speaker_stem(st, is_sanskrit=False)
    s_frac = sent_pos[s_idx]

    for v_idx in range(v_len):
      # (a) English reference IDF cosine
      en_cos = 0.0
      if s_toks and v_en_toks[v_idx]:
        inter = s_toks & v_en_toks[v_idx]
        if inter:
          dot = sum(en_idf[t] ** 2 for t in inter)
          en_cos = dot / (s_en_norm * v_en_norm[v_idx])
      # (b) Direct Sanskrit 4-gram anchor
      sa_sim = 0.0
      if s_sa_grams and v_sa_grams[v_idx]:
        inter_sa = len(s_sa_grams & v_sa_grams[v_idx])
        if inter_sa:
          sa_sim = inter_sa / max(1, len(s_sa_grams))
      # (c) Speaker match bonus / mismatch penalty
      spk_adj = 0.0
      if s_spk and v_speakers[v_idx]:
        if s_spk[:4] in v_speakers[v_idx] or v_speakers[v_idx][:4] in s_spk:
          spk_adj = 0.35
        else:
          spk_adj = -0.12
      # (d) Gentle monotonic position prior (small tie-breaker; never overrides a lexical anchor)
      v_frac = (v_idx + 0.5) / v_len
      pos_prior = 0.04 * max(0.0, 1.0 - abs(v_frac - s_frac) / 0.25)

      has_ref = bool(v_en_toks[v_idx])
      lex = (2.0 * en_cos + 0.6 * sa_sim) if has_ref else (2.0 * sa_sim)
      lex_score[s_idx][v_idx] = lex
      score[s_idx][v_idx] = lex + spk_adj + pos_prior

  # 4. Monotonic Viterbi DP assigning every sentence `s` to verse `v(s)` (`v(0) <= ... <= v(S-1)`)
  neg = -1e9
  dp = [[neg] * v_len for _ in range(s_len)]
  back = [[-1] * v_len for _ in range(s_len)]
  for v in range(v_len):
    # Encourage starting near the beginning of the chapter
    dp[0][v] = score[0][v] - 0.025 * v

  # Allow staying on same verse, stepping +1 freely when supported by lexical match, or skipping smoothly
  ratio = v_len / max(1, s_len)
  skip_pen = 0.012 if ratio > 1.4 else 0.022
  stay_pen = 0.008 if ratio >= 0.85 else 0.004

  for s_idx in range(1, s_len):
    for v in range(v_len):
      best_val = neg
      best_prev = -1
      # Only need to inspect `pv` within reasonable jump window (up to max(28, 5*ratio))
      min_pv = max(0, v - max(28, int(5 * ratio)))
      for pv in range(min_pv, v + 1):
        prev_val = dp[s_idx - 1][pv]
        if prev_val <= neg / 2:
          continue
        if pv == v:
          trans = -stay_pen
        elif v == pv + 1:
          # Avoid drifting forward blindly through extra preface/invocation sentences with zero lexical overlap
          trans = -0.018 if lex_score[s_idx][v] < 0.02 else 0.0
        else:
          trans = -skip_pen * (v - pv - 1)
        cand = prev_val + trans
        if cand > best_val:
          best_val = cand
          best_prev = pv
      dp[s_idx][v] = best_val + score[s_idx][v]
      back[s_idx][v] = best_prev

  # Backtrack from best ending verse (with gentle preference for reaching near the chapter end)
  best_end_v = max(range(v_len), key=lambda v: dp[s_len - 1][v] - 0.008 * (v_len - 1 - v))
  assign = [0] * s_len
  cur_v = best_end_v
  for s_idx in range(s_len - 1, -1, -1):
    assign[s_idx] = cur_v
    cur_v = back[s_idx][cur_v]

  # 5. Reassemble per-verse prose + bind scoped footnotes near use + annotate multi-verse ranges
  grouped: list[list[tuple[int, str, list[tuple[str, str]]]]] = [[] for _ in range(v_len)]
  for s_idx, v_idx in enumerate(assign):
    grouped[v_idx].append(units[s_idx])

  mula_vnums = extract_mula_verse_numbers(local_mulas)
  assigned_vs = [v for v in range(v_len) if grouped[v]]
  next_assigned: dict[int, int] = {}
  for idx_a, v in enumerate(assigned_vs):
    next_assigned[v] = assigned_vs[idx_a + 1] if idx_a + 1 < len(assigned_vs) else v_len

  bodies = [""] * v_len
  labels = [""] * v_len
  notes_bound = 0
  for v in assigned_vs:
    items = grouped[v]
    # Rejoin sentences from same original paragraph with space, different paragraphs with `\n\n`
    paras: list[str] = []
    cur_para_id: int | None = None
    cur_sents: list[str] = []
    notes_seen: set[str] = set()
    v_notes: list[tuple[str, str]] = []
    for p_id, st, sn in items:
      if cur_para_id is not None and p_id != cur_para_id:
        paras.append(" ".join(cur_sents))
        cur_sents = [st]
      else:
        cur_sents.append(st)
      cur_para_id = p_id
      for nid, nbody in sn:
        if nid not in notes_seen:
          notes_seen.add(nid)
          v_notes.append((nid, nbody))
    if cur_sents:
      paras.append(" ".join(cur_sents))
    prose_md = "\n\n".join(paras).strip()
    if v_notes:
      defs_txt = "\n\n".join(f"[^{nid}]: {nb}" for nid, nb in v_notes)
      prose_md = footnote_helper.define_footnotes_near_use(
        f"{prose_md}\n\n{defs_txt}", preserve_ids=True
      ).strip()
      notes_bound += len(v_notes)
    bodies[v] = prose_md

    # Annotate `(vv. a–b)` when condensed prose spans beyond verse `v` to `next_v - 1`
    nxt_v = next_assigned[v]
    if nxt_v > v + 1 and ratio > 1.25:
      start_vn = mula_vnums[v][0] if mula_vnums[v] is not None else (v + 1)
      end_blk = nxt_v - 1
      end_vn = mula_vnums[end_blk][1] if mula_vnums[end_blk] is not None else (end_blk + 1)
      if end_vn > start_vn:
        labels[v] = f"{start_vn}–{end_vn}"

  return bodies, labels, {
    "local_blocks": v_len,
    "sentences": s_len,
    "inserted_slots": len(assigned_vs),
    "notes_bound": notes_bound,
  }


def _english_to_sa4grams(text: str) -> set[str]:
  grams: set[str] = set()
  for tok in normalize_indic_english_tokens(text):
    if len(tok) >= 4:
      grams |= _char_ngrams(tok, k=4)
  return grams


def map_english_chapters_to_sanskrit_monotonic(
  prose_chapters: Sequence[tuple[Any, str]],
  local_sanskrit_chapters: Sequence[tuple[Any, str]],
  *,
  min_sim: float = 0.025,
  max_merge: int = 3,
  max_split: int = 4,
  band_width: int | None = None,
  opening_weight: float = 0.0,
  prose_openings: Sequence[str] | None = None,
  local_openings: Sequence[str] | None = None,
  prose_speakers: Sequence[str] | None = None,
  local_speakers: Sequence[str] | None = None,
) -> tuple[list[tuple[list[Any], list[Any], float]], list[tuple[Any, Any, float]]]:
  """Cross-lingual monotonic chapter mapper aligning English prose chapters to Sanskrit chapters.

  Matches Indic proper-noun / stem 4-grams extracted from English translations against
  normalized Sanskrit 4-grams using IDF-weighted cosine similarity. Supports ``1:1``,
  ``m:1`` merges (multiple source sections in 1 local chapter), and ``1:k`` splits
  (1 source section spanning ``k`` consecutive local chapters, e.g. Mahābhārata
  Śānti/Anuśāsana Parva Ganguli sections vs. Gorakhpur chapters).

  Optional enhancements proven on near-1:1 recensions (e.g. Mahābhārata Parvas 1–3 & 5–7):

  - ``band_width``: restrict candidate alignments to ``|g - c * (G / C)| <= band_width``,
    preventing off-diagonal drift while still permitting local merges/splits.
  - ``opening_weight``: blend in opening-verse IDF similarity (using ``prose_openings`` /
    ``local_openings`` or auto-sliced leading excerpts) plus opening speaker-cue agreement
    (``prose_speakers`` / ``local_speakers`` or auto-extracted leading speaker stems).

  Returns ``(aligned_groups, trace)`` where ``aligned_groups`` is an ordered list of
  ``(src_keys, local_keys, score)`` tuples.
  """
  import math

  g_len = len(prose_chapters)
  c_len = len(local_sanskrit_chapters)
  if g_len == 0 or c_len == 0:
    return [], []

  local_grams = [_char_ngrams(_norm_sanskrit_skeleton(txt), k=4) for _, txt in local_sanskrit_chapters]
  df: collections.Counter[str] = collections.Counter()
  for gs in local_grams:
    for g_tok in gs:
      df[g_tok] += 1
  max_df = max(18, int(0.45 * c_len)) if c_len >= 25 else c_len + 1
  idf_sq = {
    tok: math.log((c_len + 1.0) / (cnt + 0.5)) ** 2
    for tok, cnt in df.items()
    if cnt <= max_df
  }
  postings: dict[str, list[int]] = collections.defaultdict(list)
  for c_idx, gs in enumerate(local_grams):
    for tok in gs:
      if tok in idf_sq:
        postings[tok].append(c_idx)
  local_norms = [math.sqrt(sum(idf_sq[t] for t in gs if t in idf_sq)) or 1.0 for gs in local_grams]

  src_grams = [_english_to_sa4grams(txt) for _, txt in prose_chapters]

  def _cos_all(gset: set[str]) -> list[float]:
    if not gset:
      return [0.0] * c_len
    gn_sq = 0.0
    dots: dict[int, float] = collections.defaultdict(float)
    for tok in gset:
      w2 = idf_sq.get(tok)
      if w2 is None:
        continue
      gn_sq += w2
      for c_idx in postings[tok]:
        dots[c_idx] += w2
    if gn_sq <= 0.0:
      return [0.0] * c_len
    gn = math.sqrt(gn_sq)
    row = [0.0] * c_len
    for c_idx, dot in dots.items():
      row[c_idx] = dot / (gn * local_norms[c_idx])
    return row

  def _cos_sets(a: set[str], b: set[str]) -> float:
    inter = a & b
    if not inter:
      return 0.0
    na = math.sqrt(sum(idf_sq.get(t, 0.0) for t in a)) or 1.0
    nb = math.sqrt(sum(idf_sq.get(t, 0.0) for t in b)) or 1.0
    dot = sum(idf_sq.get(t, 0.0) for t in inter)
    return dot / (na * nb)

  # Optional opening-verse + speaker-cue signals for crisp chapter-boundary locking
  use_opening = opening_weight > 0.0 or prose_openings is not None or local_openings is not None
  open_w = opening_weight if opening_weight > 0.0 else (0.5 if use_opening else 0.0)
  open_sim: list[list[float]] | None = None
  if use_opening and open_w > 0.0:
    p_opens = (
      list(prose_openings)
      if prose_openings is not None
      else [txt[:450] for _, txt in prose_chapters]
    )
    l_opens = (
      list(local_openings)
      if local_openings is not None
      else [txt[:450] for _, txt in local_sanskrit_chapters]
    )
    p_open_grams = [_english_to_sa4grams(t) for t in p_opens]
    l_open_grams = [_char_ngrams(_norm_sanskrit_skeleton(t), k=4) for t in l_opens]
    open_sim = [
      [_cos_sets(p_open_grams[g], l_open_grams[c]) for c in range(c_len)]
      for g in range(g_len)
    ]

  use_speakers = (
    prose_speakers is not None
    or local_speakers is not None
    or (opening_weight > 0.0)
  )
  p_spks: list[str] = []
  l_spks: list[str] = []
  if use_speakers:
    p_spks = (
      [s or "" for s in prose_speakers]
      if prose_speakers is not None
      else [_extract_speaker_stem(txt, is_sanskrit=False) for _, txt in prose_chapters]
    )
    l_spks = (
      [s or "" for s in local_speakers]
      if local_speakers is not None
      else [_extract_speaker_stem(txt, is_sanskrit=True) for _, txt in local_sanskrit_chapters]
    )

  def _in_band(g_idx: int, c_idx: int) -> bool:
    if band_width is None:
      return True
    expected_g = c_idx * (g_len / max(1, c_len))
    return abs(g_idx - expected_g) <= band_width

  # Gentle positional prior keeps sparse/short chapters aligned monotonically along the diagonal
  sim = [[0.0] * c_len for _ in range(g_len)]
  raw_sim = [_cos_all(src_grams[g]) for g in range(g_len)]
  for g in range(g_len):
    g_frac = (g + 0.5) / g_len
    for c in range(c_len):
      c_frac = (c + 0.5) / c_len
      diag = 0.015 * max(0.0, 1.0 - abs(g_frac - c_frac) / 0.12)
      sc = raw_sim[g][c] + diag
      if open_sim is not None:
        sc += open_w * open_sim[g][c]
      if use_speakers and g < len(p_spks) and c < len(l_spks):
        ps, ls = p_spks[g], l_spks[c]
        if ps and ls:
          if ps[:4] in ls or ls[:4] in ps:
            sc += 0.08
          else:
            sc -= 0.04
      sim[g][c] = sc

  row_top = [set(sorted(range(c_len), key=lambda c: sim[g][c], reverse=True)[:8]) for g in range(g_len)]
  col_top = [set(sorted(range(g_len), key=lambda g: sim[g][c], reverse=True)[:8]) for c in range(c_len)]

  neg = -1e9
  dp = [[neg] * (c_len + 1) for _ in range(g_len + 1)]
  back: list[list[tuple[int, int, str] | None]] = [[None] * (c_len + 1) for _ in range(g_len + 1)]
  dp[0][0] = 0.0

  skip_c_pen = min_sim * 0.65
  skip_g_pen = min_sim * 1.10

  for g in range(g_len + 1):
    for c in range(c_len + 1):
      cur = dp[g][c]
      if cur <= neg / 2:
        continue
      if c < c_len:
        v = cur - skip_c_pen
        if v > dp[g][c + 1]:
          dp[g][c + 1] = v
          back[g][c + 1] = (g, c, "skip_C")
      if g < g_len:
        v = cur - skip_g_pen
        if v > dp[g + 1][c]:
          dp[g + 1][c] = v
          back[g + 1][c] = (g, c, "skip_G")
      if g < g_len and c < c_len and _in_band(g, c):
        sc1 = sim[g][c]
        if sc1 >= min_sim:
          v = cur + sc1
          if v > dp[g + 1][c + 1]:
            dp[g + 1][c + 1] = v
            back[g + 1][c + 1] = (g, c, "match")
        # m:1 merge (multiple consecutive source chapters -> 1 local chapter)
        if max_merge >= 2 and sc1 >= min_sim * 0.65 and c in row_top[g]:
          acc_g = set(src_grams[g])
          for m_cnt in range(2, min(max_merge, g_len - g) + 1):
            if not _in_band(g + m_cnt - 1, c):
              break
            sc_next = sim[g + m_cnt - 1][c]
            if sc_next < min_sim * 0.50:
              break
            acc_g |= src_grams[g + m_cnt - 1]
            sc_comb = _cos_sets(acc_g, local_grams[c]) + 0.015
            if open_sim is not None:
              sc_comb += open_w * open_sim[g][c]
            v = cur + sc_comb + 0.25 * sc_next
            if sc_comb >= min_sim and v > dp[g + m_cnt][c + 1]:
              dp[g + m_cnt][c + 1] = v
              back[g + m_cnt][c + 1] = (g, c, "match")
        # 1:k split (1 source chapter -> k consecutive local chapters)
        if max_split >= 2 and sc1 >= min_sim * 0.65 and g in col_top[c]:
          acc_c = set(local_grams[c])
          for k_cnt in range(2, min(max_split, c_len - c) + 1):
            if not _in_band(g, c + k_cnt - 1):
              break
            sc_next = sim[g][c + k_cnt - 1]
            if sc_next < min_sim * 0.50:
              break
            acc_c |= local_grams[c + k_cnt - 1]
            sc_comb = _cos_sets(src_grams[g], acc_c) + 0.015
            if open_sim is not None:
              sc_comb += open_w * open_sim[g][c]
            v = cur + sc_comb + 0.25 * sc_next
            if sc_comb >= min_sim and v > dp[g + 1][c + k_cnt]:
              dp[g + 1][c + k_cnt] = v
              back[g + 1][c + k_cnt] = (g, c, "match")

  steps: list[tuple[int, int, int, int]] = []
  cg, cc = g_len, c_len
  while cg > 0 or cc > 0:
    step = back[cg][cc]
    assert step is not None
    pg, pc, op = step
    if op == "match":
      steps.append((pg, cg, pc, cc))
    cg, cc = pg, pc
  steps.reverse()

  aligned: list[tuple[list[Any], list[Any], float]] = []
  trace: list[tuple[Any, Any, float]] = []
  for pg, cg, pc, cc in steps:
    s_keys = [prose_chapters[i][0] for i in range(pg, cg)]
    l_keys = [local_sanskrit_chapters[j][0] for j in range(pc, cc)]
    best_sc = max(raw_sim[i][j] for i in range(pg, cg) for j in range(pc, cc))
    aligned.append((s_keys, l_keys, round(best_sc, 4)))
    for i in range(pg, cg):
      for j in range(pc, cc):
        trace.append((prose_chapters[i][0], local_sanskrit_chapters[j][0], round(raw_sim[i][j], 4)))
  return aligned, trace


def group_indike_commentary_chapters(
  payload: dict[str, Any],
  *,
  chapter_depth: int = 1,
  split_resets: bool = False,
) -> list[tuple[str, list[tuple[str, str]]]]:
  """Group a Pramāṇa Sanskrit commentary JSON (``!...``) into ordered chapter groups.

  When ``split_resets=True``, splits merged Pramāṇa chapter/sarga buckets whenever a ``_2``/``_3``
  suffix changes on the leaf index or verse numbering resets sharply (``prev_vnum > 25`` dropping
  to ``<= 3``), so shifted/merged commentary editions (e.g. Śiśupālavadha Mallinātha,
  Naiṣadhīyacarita Premacandra, Bhaṭṭikāvya Jayamaṅgala) align monotonically via
  :func:`map_commentary_chapters_monotonic`.
  """
  if not split_resets:
    groups: dict[str, list[tuple[str, str]]] = collections.OrderedDict()
    for entry in payload.get("passages") or []:
      if not isinstance(entry, dict):
        continue
      loc = str(entry.get("loc") or "").strip()
      kind = str(entry.get("kind") or "").strip()
      txt = strip_superscript_digits(str(entry.get("text") or "").strip())
      if not loc or not txt or kind in ("chapter", "section", "note"):
        continue
      parts = loc.split(".")
      if len(parts) < chapter_depth:
        continue
      ch_key = ".".join(parts[:chapter_depth])
      groups.setdefault(ch_key, []).append((loc, txt))
    return list(groups.items())

  out: list[tuple[str, list[tuple[str, str]]]] = []
  cur_key: str | None = None
  cur_items: list[tuple[str, str]] = []
  prev_ch: str | None = None
  prev_suf = ""
  prev_vnum = 0
  for entry in payload.get("passages") or []:
    if not isinstance(entry, dict):
      continue
    loc = str(entry.get("loc") or "").strip()
    kind = str(entry.get("kind") or "").strip()
    txt = strip_superscript_digits(str(entry.get("text") or "").strip())
    if not loc or not txt or kind in ("chapter", "section", "note"):
      continue
    parts = loc.split(".")
    if len(parts) < chapter_depth:
      continue
    ch_key = ".".join(parts[:chapter_depth])
    suf = ""
    vnum: int | None = None
    if len(parts) > chapter_depth:
      m_v = re.match(r"^(\d+)(_\d+)?$", parts[chapter_depth])
      if m_v:
        vnum = int(m_v.group(1))
        suf = m_v.group(2) or ""
    need_split = (
      cur_key is None
      or ch_key != prev_ch
      or suf != prev_suf
      or (vnum is not None and prev_vnum > 25 and vnum <= 3)
    )
    if need_split:
      if cur_items and cur_key is not None:
        out.append((cur_key, cur_items))
      cur_key = f"{ch_key}{suf}#{len(out)}"
      cur_items = []
      prev_vnum = 0
    cur_items.append((loc, txt))
    prev_ch = ch_key
    prev_suf = suf
    if vnum is not None:
      prev_vnum = vnum
  if cur_items and cur_key is not None:
    out.append((cur_key, cur_items))
  return out


def _extract_mula_blocks_from_md(md_text: str, mula_title_pattern: str = r"^मूलम्$") -> list[str]:
  from doc_curation.md.content_processor.details import common as details_common

  blks = details_common.parse_details(
    md_text,
    title_pattern=mula_title_pattern,
    skip_js_includes=True,
    recursive=True,
    require_summary=True,
  )
  return [b.body.strip() for b in blks]


def _extract_ref_en_per_mula(
  md_text: str,
  *,
  mula_title_pattern: str = r"^मूलम्$",
  ref_summary_pattern: str = r"^(?:Gemini 3\.8 Flash|AN Narasimhan|Narasimhan|English)$",
) -> list[str]:
  from doc_curation.md.content_processor.details import common as details_common

  mula_blocks = details_common.parse_details(
    md_text,
    title_pattern=mula_title_pattern,
    skip_js_includes=True,
    recursive=True,
    require_summary=True,
  )
  if not mula_blocks:
    return []
  sarva_blocks = details_common.parse_details(
    md_text,
    title_pattern=r"^सर्वाष् टीकाः$",
    skip_js_includes=True,
    recursive=False,
    require_summary=True,
  )
  ref_blocks = details_common.parse_details(
    md_text,
    title_pattern=ref_summary_pattern,
    skip_js_includes=True,
    recursive=True,
    require_summary=True,
  )
  refs = [""] * len(mula_blocks)
  for idx, mb in enumerate(mula_blocks):
    owner = None
    for sb in sarva_blocks:
      if sb.start < mb.start and mb.end < sb.end:
        owner = sb
        break
    if owner is None:
      continue
    for rb in ref_blocks:
      if owner.start < rb.start and rb.end < owner.end:
        refs[idx] = rb.body.strip()
        break
  return refs


def _ordered_md_files(
  root_dir: Path,
  *,
  file_filter: Callable[[Path, Path], bool] | None = None,
) -> list[Path]:
  files = sorted(
    p
    for p in root_dir.rglob("*.md")
    if p.name != "_index.md" and (file_filter is None or file_filter(root_dir, p))
  )
  return files


def interleave_human_commentary_into_dir(
  commentary_slug: str,
  target_dir: str | Path,
  *,
  summary_title: str,
  chapter_depth: int = 1,
  split_resets: bool = False,
  mula_title_pattern: str = r"^मूलम्$",
  min_cos: float = 0.055,
  min_score: float = 0.10,
  max_merge: int = 3,
  max_per_mula: int = 4,
  strip_prefix_re: str | None = None,
  file_filter: Callable[[Path, Path], bool] | None = None,
  attribution_index_path: str | Path | None = None,
  payload: dict[str, Any] | None = None,
  wrap_sarvash_tikah: bool = True,
  dry_run: bool = False,
) -> dict[str, Any]:
  """Interleave a Pramāṇa Sanskrit human commentary (``!...``) into a local Markdown directory."""
  root = Path(target_dir)
  if payload is None:
    payload = fetch_doc_json(commentary_slug)
  comm_groups = group_indike_commentary_chapters(
    payload, chapter_depth=chapter_depth, split_resets=split_resets
  )
  files = _ordered_md_files(root, file_filter=file_filter)

  local_chapters: list[tuple[Path, str]] = []
  mulas_by_file: dict[Path, list[str]] = {}
  md_by_file: dict[Path, str] = {}
  for f in files:
    txt = f.read_text(encoding="utf-8")
    mulas = _extract_mula_blocks_from_md(txt, mula_title_pattern=mula_title_pattern)
    if not mulas:
      continue
    md_by_file[f] = txt
    mulas_by_file[f] = mulas
    local_chapters.append((f, "\n".join(mulas)))

  mapped, trace = map_commentary_chapters_monotonic(
    comm_groups, local_chapters, min_cos=min_cos, max_merge=max_merge
  )

  stats: dict[str, Any] = {
    "slug": commentary_slug,
    "files_scanned": len(local_chapters),
    "source_groups": len(comm_groups),
    "mapped_groups": len(trace),
    "mapped_files": len(mapped),
    "files_updated": 0,
    "source_entries": sum(len(v) for _, v in comm_groups),
    "matched_entries": 0,
    "inserted_slots": 0,
  }
  for f, entries in mapped.items():
    bodies, st = align_sanskrit_commentary_to_mula_blocks(
      mulas_by_file[f],
      entries,
      min_score=min_score,
      strip_prefix_re=strip_prefix_re,
      max_per_mula=max_per_mula,
    )
    stats["matched_entries"] += st["matched_entries"]
    if not any(bodies):
      continue
    updated, ins = insert_commentary_or_translation_blocks(
      md_by_file[f],
      bodies,
      summary_title=summary_title,
      position="below_mula",
      mula_title_pattern=mula_title_pattern,
      wrap_sarvash_tikah=wrap_sarvash_tikah,
    )
    if ins > 0:
      stats["files_updated"] += 1
      stats["inserted_slots"] += ins
      if not dry_run and updated != md_by_file[f]:
        f.write_text(updated, encoding="utf-8")

  if attribution_index_path and not dry_run and stats["files_updated"] > 0:
    append_attribution_to_index(attribution_index_path, payload, summary_prefix=summary_title)
  return stats


def _zero_drop_id_candidates(loc: str) -> list[str]:
  out = [loc]
  parts = loc.split(".")
  if len(parts) >= 3:
    out.append(".".join(parts[:-1]))
  return out


def align_sanskrit_commentary_zero_drop(
  host_mulas: Sequence[str],
  commentary_entries: Sequence[tuple[str, str]],
  *,
  host_ids: Sequence[str | None] | None = None,
  use_exact_ids: bool = True,
  stay_bonus: float = 0.035,
  dist_pen: float | None = None,
  strip_prefix_re: str | None = None,
) -> tuple[list[str], dict[str, int]]:
  """Zero-drop hybrid exact-ID + monotonic pratīka/IDF Viterbi DP aligner for Sanskrit commentaries.

  Every entry in ``commentary_entries`` is monotonically assigned to a ``मूलम्`` block
  in ``host_mulas`` (``0`` entries dropped, exact source order preserved). Uses an
  inverted n-gram index + exact ``O(N * M)`` prefix-max DP with linear distance penalty
  (using ``numpy`` when available, with a pure-Python fallback).
  """
  m_len = len(host_mulas)
  n_len = len(commentary_entries)
  if m_len == 0 or n_len == 0:
    return [""] * m_len, {
      "local_blocks": m_len,
      "source_entries": n_len,
      "exact_id_hits": 0,
      "scored_entries": 0,
      "inserted_slots": 0,
    }

  id_to_idx: dict[str, int] = {}
  range_prefix_to_idx: dict[str, int] = {}
  if use_exact_ids and host_ids is not None:
    for idx, vid in enumerate(host_ids):
      if not vid:
        continue
      id_to_idx.setdefault(vid, idx)
      if "-" in vid:
        range_prefix_to_idx.setdefault(vid.split("-")[0], idx)

  mula_g4, idf4, _ = _build_idf_grams(host_mulas, k=4)
  mula_g5, idf5, _ = _build_idf_grams(host_mulas, k=5)
  mula_w5 = [sum(idf5[g] for g in gs) or 1.0 for gs in mula_g5]

  inv4: dict[str, list[int]] = {}
  inv5: dict[str, list[int]] = {}
  for i in range(m_len):
    for g in mula_g4[i]:
      inv4.setdefault(g, []).append(i)
    for g in mula_g5[i]:
      inv5.setdefault(g, []).append(i)

  cand_scores: list[dict[int, float]] = []
  exact_hits = 0
  for loc, raw_txt in commentary_entries:
    cs: dict[int, float] = {}
    if id_to_idx or range_prefix_to_idx:
      for cand_loc in _zero_drop_id_candidates(loc):
        if cand_loc in id_to_idx:
          cs[id_to_idx[cand_loc]] = 5.0
          exact_hits += 1
          break
        if cand_loc in range_prefix_to_idx:
          cs[range_prefix_to_idx[cand_loc]] = 5.0
          exact_hits += 1
          break

    cleaned_raw = re.sub(strip_prefix_re, "", raw_txt).strip() if strip_prefix_re else raw_txt
    skel = _norm_sanskrit_skeleton(cleaned_raw)
    if len(skel) >= 4:
      lead_raw = _COMM_LEAD_SPLIT_RE.split(cleaned_raw, maxsplit=1)[0]
      lead_skel = _norm_sanskrit_skeleton(lead_raw)[:75]
      if len(lead_skel) < 6:
        lead_skel = skel[:65]
      lead_g4 = _char_ngrams(lead_skel, k=4)
      lead_w = sum(idf4.get(g, 0.3) for g in lead_g4) or 1.0
      full_g5 = _char_ngrams(skel, k=5)

      lead_acc: dict[int, float] = {}
      for g in lead_g4:
        w = idf4.get(g, 0.0)
        if w > 0.0:
          for i in inv4.get(g, ()):
            lead_acc[i] = lead_acc.get(i, 0.0) + w

      full_acc: dict[int, float] = {}
      for g in full_g5:
        w = idf5.get(g, 0.0)
        if w > 0.0:
          for i in inv5.get(g, ()):
            full_acc[i] = full_acc.get(i, 0.0) + w

      for i in set(lead_acc) | set(full_acc):
        sc = 0.55 * (lead_acc.get(i, 0.0) / lead_w) + 0.45 * (full_acc.get(i, 0.0) / mula_w5[i])
        if sc >= 0.04:
          cs[i] = max(cs.get(i, 0.0), sc)
    cand_scores.append(cs)

  step_pen = dist_pen if dist_pen is not None else (0.00015 if m_len > 50 else 0.0005)
  try:
    import numpy as np  # lazy optional import

    dp = np.zeros(m_len, dtype=np.float64)
    for i, sc in cand_scores[0].items():
      dp[i] = sc
    back = np.empty((n_len, m_len), dtype=np.int32)
    back[0, :] = np.arange(m_len, dtype=np.int32)
    idx_arr = np.arange(m_len, dtype=np.int32)
    lin_pen = step_pen * idx_arr

    for j in range(1, n_len):
      shifted = dp + lin_pen
      pmax_val = np.maximum.accumulate(shifted)
      is_new_max = np.empty(m_len, dtype=bool)
      is_new_max[0] = True
      is_new_max[1:] = shifted[1:] > pmax_val[:-1]
      pmax_idx = np.maximum.accumulate(np.where(is_new_max, idx_arr, 0))

      move_val = np.empty(m_len, dtype=np.float64)
      move_val[0] = -1e18
      move_val[1:] = pmax_val[:-1] - lin_pen[1:]
      move_idx = np.empty(m_len, dtype=np.int32)
      move_idx[0] = 0
      move_idx[1:] = pmax_idx[:-1]

      stay_val = dp + stay_bonus
      # Discourage jumping to an unanchored future block (keeps continuation paragraphs on current block)
      unanchored_move_pen = np.full(m_len, 0.005, dtype=np.float64)
      for i in cand_scores[j]:
        unanchored_move_pen[i] = 0.0
      adj_move_val = move_val - unanchored_move_pen
      choose_stay = stay_val >= adj_move_val
      new_dp = np.where(choose_stay, stay_val, adj_move_val)
      back[j] = np.where(choose_stay, idx_arr, move_idx)
      for i, sc in cand_scores[j].items():
        new_dp[i] += sc
      dp = new_dp

    cur_i = int(np.argmax(dp))
    path = [0] * n_len
    for j in range(n_len - 1, -1, -1):
      path[j] = cur_i
      cur_i = int(back[j, cur_i])
  except ImportError:
    dp_py = [0.0] * m_len
    for i, sc in cand_scores[0].items():
      dp_py[i] = sc
    back_py: list[list[int]] = [list(range(m_len))]
    for j in range(1, n_len):
      new_dp_py = [0.0] * m_len
      b_row = [0] * m_len
      best_shifted = dp_py[0]
      best_k = 0
      new_dp_py[0] = dp_py[0] + stay_bonus + cand_scores[j].get(0, 0.0)
      b_row[0] = 0
      for i in range(1, m_len):
        sc_i = cand_scores[j].get(i, 0.0)
        move_v = best_shifted - step_pen * i - (0.0 if sc_i > 0.0 else 0.005)
        stay_v = dp_py[i] + stay_bonus
        if stay_v >= move_v:
          new_dp_py[i] = stay_v + sc_i
          b_row[i] = i
        else:
          new_dp_py[i] = move_v + sc_i
          b_row[i] = best_k
        sh = dp_py[i] + step_pen * i
        if sh > best_shifted:
          best_shifted = sh
          best_k = i
      dp_py = new_dp_py
      back_py.append(b_row)
    cur_i = max(range(m_len), key=lambda i: dp_py[i])
    path = [0] * n_len
    for j in range(n_len - 1, -1, -1):
      path[j] = cur_i
      cur_i = back_py[j][cur_i]

  assigned: list[list[str]] = [[] for _ in range(m_len)]
  scored = 0
  for j, i in enumerate(path):
    if cand_scores[j].get(i, 0.0) > 0.0:
      scored += 1
    deva = transliterate_indike_sa_to_devanagari(
      commentary_entries[j][1], strip_prefix_re=strip_prefix_re
    ).strip()
    if deva:
      assigned[i].append(deva)

  out = ["\n\n".join(parts).strip() if parts else "" for parts in assigned]
  return out, {
    "local_blocks": m_len,
    "source_entries": n_len,
    "exact_id_hits": exact_hits,
    "scored_entries": scored,
    "inserted_slots": sum(1 for x in out if x),
  }


def interleave_human_commentary_zero_drop(
  commentary_slug: str,
  target_dir: str | Path,
  *,
  summary_title: str,
  mula_title_pattern: str = r"^मूलम्$",
  use_exact_ids: bool = True,
  stay_bonus: float = 0.035,
  strip_prefix_re: str | None = None,
  entry_slice: tuple[int, int | None] | None = None,
  file_filter: Callable[[Path, Path], bool] | None = None,
  attribution_index_path: str | Path | None = None,
  payload: dict[str, Any] | None = None,
  wrap_sarvash_tikah: bool = True,
  dry_run: bool = False,
) -> dict[str, Any]:
  """Interleave a Pramāṇa Sanskrit commentary across ``target_dir`` with zero dropped passages."""
  root = Path(target_dir)
  if payload is None:
    payload = fetch_doc_json(commentary_slug)
  raw_passages = parse_doc_json_passages(payload, is_english=False)
  entries = [(loc, "\n".join(lines)) for loc, lines in raw_passages.items()]
  if entry_slice is not None:
    entries = entries[entry_slice[0] : entry_slice[1]]

  files = _ordered_md_files(root, file_filter=file_filter)
  md_texts: list[str] = []
  mula_counts: list[int] = []
  blocks: list[tuple[int, int, str | None, str]] = []
  for f_idx, f in enumerate(files):
    txt = f.read_text(encoding="utf-8")
    md_texts.append(txt)
    mulas = _extract_mula_blocks_from_md(txt, mula_title_pattern=mula_title_pattern)
    mula_counts.append(len(mulas))
    vp_ids = re.findall(r"<summary>विश्वास-प्रस्तुतिः(?:\s*-\s*([^\s<]+))?</summary>", txt)
    for m_idx, m_txt in enumerate(mulas):
      vid = vp_ids[m_idx] if len(vp_ids) == len(mulas) else None
      blocks.append((f_idx, m_idx, vid, m_txt))

  bodies_flat, st = align_sanskrit_commentary_zero_drop(
    [b[3] for b in blocks],
    entries,
    host_ids=[b[2] for b in blocks],
    use_exact_ids=use_exact_ids,
    stay_bonus=stay_bonus,
    strip_prefix_re=strip_prefix_re,
  )

  per_file: list[list[str]] = [[""] * cnt for cnt in mula_counts]
  for g_idx, body in enumerate(bodies_flat):
    if body:
      f_idx, m_idx, _, _ = blocks[g_idx]
      per_file[f_idx][m_idx] = body

  files_updated = 0
  inserted_slots = 0
  for f_idx, f in enumerate(files):
    bodies = per_file[f_idx]
    if not any(bodies):
      continue
    updated, ins = insert_commentary_or_translation_blocks(
      md_texts[f_idx],
      bodies,
      summary_title=summary_title,
      position="below_mula",
      mula_title_pattern=mula_title_pattern,
      wrap_sarvash_tikah=wrap_sarvash_tikah,
    )
    if ins > 0:
      files_updated += 1
      inserted_slots += ins
      if not dry_run and updated != md_texts[f_idx]:
        f.write_text(updated, encoding="utf-8")

  if attribution_index_path and not dry_run and files_updated > 0:
    append_attribution_to_index(attribution_index_path, payload, summary_prefix=summary_title)
  return {
    "slug": commentary_slug,
    "files_scanned": len(files),
    "files_updated": files_updated,
    "inserted_slots": inserted_slots,
    **st,
  }


def interleave_human_prose_into_dir(
  translation_slug: str,
  target_dir: str | Path,
  *,
  summary_title: str,
  chapter_key_fn: Callable[[str], Any | None] | None = None,
  local_chapter_key_fn: Callable[[Path, Path], Any | None] | None = None,
  chapter_depth: int = 1,
  work_tag: str = "en",
  mula_title_pattern: str = r"^मूलम्$",
  synopsis_first_para: bool = False,
  min_sim: float = 0.025,
  max_merge: int = 3,
  max_split: int = 4,
  band_width: int | None = None,
  opening_weight: float = 0.0,
  split_couplets: bool = False,
  lines_per_couplet: int = 2,
  file_filter: Callable[[Path, Path], bool] | None = None,
  attribution_index_path: str | Path | None = None,
  payload: dict[str, Any] | None = None,
  wrap_sarvash_tikah: bool = True,
  dry_run: bool = False,
) -> dict[str, Any]:
  """Interleave a Pramāṇa human English prose or metrical translation (``~en-<author>``) into a local directory.

  Maps chapters directly when ``local_chapter_key_fn`` is provided and keys match, otherwise
  uses ``map_english_chapters_monotonic`` (if local English reference exists) or cross-lingual
  ``map_english_chapters_to_sanskrit_monotonic`` (handling ``1:1``, ``m:1``, and ``1:k`` splits,
  with optional ``band_width`` and ``opening_weight`` boundary locking). Pass ``split_couplets=True``
  for rhyming-couplet verse translations (e.g. Griffith).
  """
  root = Path(target_dir)
  if payload is None:
    payload = fetch_doc_json(translation_slug)

  if chapter_key_fn is None:
    def _default_ck(loc: str) -> str | None:
      parts = loc.split(".")
      if len(parts) < chapter_depth:
        return None
      return ".".join(parts[:chapter_depth])
    chapter_key_fn = _default_ck

  parsed_chs = parse_prose_chapters_with_notes(
    payload,
    chapter_key_fn=chapter_key_fn,
    work_tag=work_tag,
    synopsis_first_para=synopsis_first_para,
  )
  files = _ordered_md_files(root, file_filter=file_filter)

  local_files: list[Path] = []
  md_by_file: dict[Path, str] = {}
  mulas_by_file: dict[Path, list[str]] = {}
  refs_by_file: dict[Path, list[str]] = {}
  for f in files:
    txt = f.read_text(encoding="utf-8")
    mulas = _extract_mula_blocks_from_md(txt, mula_title_pattern=mula_title_pattern)
    if not mulas:
      continue
    local_files.append(f)
    md_by_file[f] = txt
    mulas_by_file[f] = mulas
    refs_by_file[f] = _extract_ref_en_per_mula(txt, mula_title_pattern=mula_title_pattern)

  aligned_groups: list[tuple[list[Any], list[Path], float]] = []
  if local_chapter_key_fn is not None:
    files_by_key: dict[Any, list[Path]] = collections.OrderedDict()
    for f in local_files:
      lk = local_chapter_key_fn(root, f)
      if lk is not None:
        files_by_key.setdefault(lk, []).append(f)
    for lk, flist in files_by_key.items():
      if lk in parsed_chs:
        aligned_groups.append(([lk], flist, 1.0))
  else:
    prose_texts = [
      (ck, "\n".join([syn] + [p.prose for p in ps])) for ck, (syn, ps) in parsed_chs.items()
    ]
    has_ref_en = sum(1 for f in local_files if any(refs_by_file[f])) >= max(1, len(local_files) // 2)
    if has_ref_en:
      local_refs = [(f, "\n".join(refs_by_file[f])) for f in local_files]
      mapped_en, _ = map_english_chapters_monotonic(
        prose_texts, local_refs, min_cos=max(min_sim, 0.05), max_merge=max_merge
      )
      for f, src_keys in mapped_en.items():
        aligned_groups.append((src_keys, [f], 1.0))
    else:
      local_sa = [(f, "\n".join(mulas_by_file[f])) for f in local_files]
      p_opens = (
        ["\n".join(p.prose for p in ps[:2])[:450] for _, (_syn, ps) in parsed_chs.items()]
        if opening_weight > 0.0
        else None
      )
      l_opens = (
        ["\n".join(mulas_by_file[f][:3])[:450] for f in local_files]
        if opening_weight > 0.0
        else None
      )
      aligned_groups, _ = map_english_chapters_to_sanskrit_monotonic(
        prose_texts,
        local_sa,
        min_sim=min_sim,
        max_merge=max_merge,
        max_split=max_split,
        band_width=band_width,
        opening_weight=opening_weight,
        prose_openings=p_opens,
        local_openings=l_opens,
      )

  stats: dict[str, Any] = {
    "slug": translation_slug,
    "files_scanned": len(local_files),
    "source_chapters": len(parsed_chs),
    "aligned_groups": len(aligned_groups),
    "files_updated": 0,
    "inserted_slots": 0,
    "notes_bound": 0,
  }
  for src_keys, flist, _sc in aligned_groups:
    passages: list[IndikePassage] = []
    for sk in src_keys:
      syn, ps = parsed_chs[sk]
      if syn and ps:
        passages.append(
          IndikePassage(
            loc=f"{sk}.syn",
            section=str(sk),
            kind="prose",
            prose=syn,
            notes=(),
          )
        )
      passages.extend(ps)
    if not passages:
      continue

    concat_mulas: list[str] = []
    concat_refs: list[str] = []
    slices: list[tuple[Path, int, int]] = []
    for f in flist:
      s0 = len(concat_mulas)
      concat_mulas.extend(mulas_by_file[f])
      concat_refs.extend(refs_by_file[f])
      slices.append((f, s0, len(concat_mulas)))

    use_refs = concat_refs if any(concat_refs) else None
    bodies, labels, st = align_prose_translation_to_verses(
      concat_mulas,
      passages,
      local_ref_en=use_refs,
      split_couplets=split_couplets,
      lines_per_couplet=lines_per_couplet,
    )
    stats["notes_bound"] += st["notes_bound"]

    for f, s0, s1 in slices:
      fb = bodies[s0:s1]
      fl = labels[s0:s1]
      if not any(fb):
        continue
      updated, ins = insert_commentary_or_translation_blocks(
        md_by_file[f],
        fb,
        summary_title=summary_title,
        position="above_mula",
        mula_title_pattern=mula_title_pattern,
        range_labels=fl,
        wrap_sarvash_tikah=wrap_sarvash_tikah,
      )
      if ins > 0:
        stats["files_updated"] += 1
        stats["inserted_slots"] += ins
        md_by_file[f] = updated
        if not dry_run:
          f.write_text(updated, encoding="utf-8")

  if attribution_index_path and not dry_run and stats["files_updated"] > 0:
    append_attribution_to_index(attribution_index_path, payload, summary_prefix=summary_title)
  return stats


def _solve_zero_drop_monotonic_dp(
  cand_scores: Sequence[dict[int, float]],
  m_len: int,
  *,
  stay_bonus: float = 0.035,
  dist_pen: float | None = None,
  unanchored_move_pen: float = 0.005,
  pos_prior_weight: float = 0.0,
) -> list[int]:
  """Exact ``O(N * M)`` zero-drop monotonic prefix-max Viterbi DP (numpy with pure-Python fallback)."""
  n_len = len(cand_scores)
  if m_len == 0 or n_len == 0:
    return []
  step_pen = dist_pen if dist_pen is not None else (0.00015 if m_len > 50 else 0.0005)
  try:
    import numpy as np  # lazy optional import

    idx_arr = np.arange(m_len, dtype=np.int32)
    lin_pen = step_pen * idx_arr
    frac_i = idx_arr.astype(np.float64) / max(1, m_len - 1)

    dp = np.zeros(m_len, dtype=np.float64)
    if pos_prior_weight > 0.0:
      dp += pos_prior_weight * (1.0 - frac_i)
    for i, sc in cand_scores[0].items():
      dp[i] += sc
    back = np.empty((n_len, m_len), dtype=np.int32)
    back[0, :] = idx_arr

    for j in range(1, n_len):
      shifted = dp + lin_pen
      pmax_val = np.maximum.accumulate(shifted)
      is_new_max = np.empty(m_len, dtype=bool)
      is_new_max[0] = True
      is_new_max[1:] = shifted[1:] > pmax_val[:-1]
      pmax_idx = np.maximum.accumulate(np.where(is_new_max, idx_arr, 0))

      move_val = np.empty(m_len, dtype=np.float64)
      move_val[0] = -1e18
      move_val[1:] = pmax_val[:-1] - lin_pen[1:]
      move_idx = np.empty(m_len, dtype=np.int32)
      move_idx[0] = 0
      move_idx[1:] = pmax_idx[:-1]

      stay_val = dp + stay_bonus
      unanch = np.full(m_len, unanchored_move_pen, dtype=np.float64)
      for i in cand_scores[j]:
        unanch[i] = 0.0
      adj_move_val = move_val - unanch
      choose_stay = stay_val >= adj_move_val
      new_dp = np.where(choose_stay, stay_val, adj_move_val)
      back[j] = np.where(choose_stay, idx_arr, move_idx)
      if pos_prior_weight > 0.0:
        frac_j = j / max(1, n_len - 1)
        new_dp += pos_prior_weight * (1.0 - np.abs(frac_i - frac_j))
      for i, sc in cand_scores[j].items():
        new_dp[i] += sc
      dp = new_dp

    cur_i = int(np.argmax(dp))
    path = [0] * n_len
    for j in range(n_len - 1, -1, -1):
      path[j] = cur_i
      cur_i = int(back[j, cur_i])
    return path
  except ImportError:
    dp_py = [0.0] * m_len
    if pos_prior_weight > 0.0:
      for i in range(m_len):
        dp_py[i] += pos_prior_weight * (1.0 - i / max(1, m_len - 1))
    for i, sc in cand_scores[0].items():
      dp_py[i] += sc
    back_py: list[list[int]] = [list(range(m_len))]
    for j in range(1, n_len):
      new_dp_py = [0.0] * m_len
      b_row = [0] * m_len
      best_shifted = dp_py[0]
      best_k = 0
      frac_j = j / max(1, n_len - 1)
      p0 = pos_prior_weight * (1.0 - frac_j) if pos_prior_weight > 0.0 else 0.0
      new_dp_py[0] = dp_py[0] + stay_bonus + cand_scores[j].get(0, 0.0) + p0
      b_row[0] = 0
      for i in range(1, m_len):
        sc_i = cand_scores[j].get(i, 0.0)
        pi = pos_prior_weight * (1.0 - abs(i / max(1, m_len - 1) - frac_j)) if pos_prior_weight > 0.0 else 0.0
        move_v = best_shifted - step_pen * i - (0.0 if sc_i > 0.0 else unanchored_move_pen)
        stay_v = dp_py[i] + stay_bonus
        if stay_v >= move_v:
          new_dp_py[i] = stay_v + sc_i + pi
          b_row[i] = i
        else:
          new_dp_py[i] = move_v + sc_i + pi
          b_row[i] = best_k
        sh = dp_py[i] + step_pen * i
        if sh > best_shifted:
          best_shifted = sh
          best_k = i
      dp_py = new_dp_py
      back_py.append(b_row)
    cur_i = max(range(m_len), key=lambda i: dp_py[i])
    path = [0] * n_len
    for j in range(n_len - 1, -1, -1):
      path[j] = cur_i
      cur_i = back_py[j][cur_i]
    return path


def align_prose_translation_zero_drop(
  host_mulas: Sequence[str],
  translation_entries: Sequence[tuple[str, Sequence[str]]],
  *,
  host_ids: Sequence[str | None] | None = None,
  use_exact_ids: bool = True,
  stay_bonus: float = 0.025,
  dist_pen: float | None = None,
  pos_prior_weight: float = 0.06,
) -> tuple[list[str], dict[str, int]]:
  """Zero-drop cross-lingual monotonic DP aligner for Pramāṇa English prose translations.

  Preserves 100% of English passages in exact source order, combining exact-ID matches
  (when present), cross-lingual Sanskrit 4-gram IDF overlap (``_english_to_sa4grams``),
  and a gentle proportional position prior for sparsely-anchored English prose.
  """
  m_len = len(host_mulas)
  n_len = len(translation_entries)
  if m_len == 0 or n_len == 0:
    return [""] * m_len, {
      "local_blocks": m_len,
      "source_entries": n_len,
      "exact_id_hits": 0,
      "scored_entries": 0,
      "inserted_slots": 0,
    }

  id_to_idx: dict[str, int] = {}
  if use_exact_ids and host_ids is not None:
    for idx, vid in enumerate(host_ids):
      if vid:
        id_to_idx.setdefault(vid, idx)

  mula_g4, idf4, _ = _build_idf_grams(host_mulas, k=4)
  mula_w4 = [sum(idf4[g] for g in gs) or 1.0 for gs in mula_g4]
  inv4: dict[str, list[int]] = {}
  for i in range(m_len):
    for g in mula_g4[i]:
      inv4.setdefault(g, []).append(i)

  cand_scores: list[dict[int, float]] = []
  formatted_texts: list[str] = []
  exact_hits = 0
  for loc, lines in translation_entries:
    fmt = format_indike_en_block(lines, is_english=True).strip()
    formatted_texts.append(fmt)
    cs: dict[int, float] = {}
    if id_to_idx:
      for cand_loc in _zero_drop_id_candidates(loc):
        if cand_loc in id_to_idx:
          cs[id_to_idx[cand_loc]] = 5.0
          exact_hits += 1
          break
    en_g4 = _english_to_sa4grams(fmt)
    if en_g4:
      acc: dict[int, float] = {}
      en_w = sum(idf4.get(g, 0.3) for g in en_g4) or 1.0
      for g in en_g4:
        w = idf4.get(g, 0.0)
        if w > 0.0:
          for i in inv4.get(g, ()):
            acc[i] = acc.get(i, 0.0) + w
      for i, w_sum in acc.items():
        sc = 0.5 * (w_sum / en_w) + 0.5 * (w_sum / mula_w4[i])
        if sc >= 0.03:
          cs[i] = max(cs.get(i, 0.0), sc)
    cand_scores.append(cs)

  path = _solve_zero_drop_monotonic_dp(
    cand_scores,
    m_len,
    stay_bonus=stay_bonus,
    dist_pen=dist_pen,
    unanchored_move_pen=0.004,
    pos_prior_weight=pos_prior_weight,
  )

  assigned: list[list[str]] = [[] for _ in range(m_len)]
  scored = 0
  for j, i in enumerate(path):
    if cand_scores[j].get(i, 0.0) > 0.0:
      scored += 1
    if formatted_texts[j]:
      assigned[i].append(formatted_texts[j])

  out = ["\n\n".join(parts).strip() if parts else "" for parts in assigned]
  return out, {
    "local_blocks": m_len,
    "source_entries": n_len,
    "exact_id_hits": exact_hits,
    "scored_entries": scored,
    "inserted_slots": sum(1 for x in out if x),
  }


def interleave_human_prose_zero_drop(
  translation_slug: str,
  target_dir: str | Path,
  *,
  summary_title: str,
  mula_title_pattern: str = r"^मूलम्$",
  use_exact_ids: bool = True,
  stay_bonus: float = 0.025,
  pos_prior_weight: float = 0.06,
  file_filter: Callable[[Path, Path], bool] | None = None,
  attribution_index_path: str | Path | None = None,
  payload: dict[str, Any] | None = None,
  wrap_sarvash_tikah: bool = True,
  dry_run: bool = False,
) -> dict[str, Any]:
  """Interleave a Pramāṇa human English translation across ``target_dir`` with zero dropped passages."""
  root = Path(target_dir)
  if payload is None:
    payload = fetch_doc_json(translation_slug)
  raw_passages = parse_doc_json_passages(payload, is_english=True)
  entries = list(raw_passages.items())

  files = _ordered_md_files(root, file_filter=file_filter)
  md_texts: list[str] = []
  mula_counts: list[int] = []
  blocks: list[tuple[int, int, str | None, str]] = []
  for f_idx, f in enumerate(files):
    txt = f.read_text(encoding="utf-8")
    md_texts.append(txt)
    mulas = _extract_mula_blocks_from_md(txt, mula_title_pattern=mula_title_pattern)
    mula_counts.append(len(mulas))
    vp_ids = re.findall(r"<summary>विश्वास-प्रस्तुतिः(?:\s*-\s*([^\s<]+))?</summary>", txt)
    for m_idx, m_txt in enumerate(mulas):
      vid = vp_ids[m_idx] if len(vp_ids) == len(mulas) else None
      blocks.append((f_idx, m_idx, vid, m_txt))

  bodies_flat, st = align_prose_translation_zero_drop(
    [b[3] for b in blocks],
    entries,
    host_ids=[b[2] for b in blocks],
    use_exact_ids=use_exact_ids,
    stay_bonus=stay_bonus,
    pos_prior_weight=pos_prior_weight,
  )

  per_file: list[list[str]] = [[""] * cnt for cnt in mula_counts]
  for g_idx, body in enumerate(bodies_flat):
    if body:
      f_idx, m_idx, _, _ = blocks[g_idx]
      per_file[f_idx][m_idx] = body

  files_updated = 0
  inserted_slots = 0
  for f_idx, f in enumerate(files):
    bodies = per_file[f_idx]
    if not any(bodies):
      continue
    updated, ins = insert_commentary_or_translation_blocks(
      md_texts[f_idx],
      bodies,
      summary_title=summary_title,
      position="above_mula",
      mula_title_pattern=mula_title_pattern,
      wrap_sarvash_tikah=wrap_sarvash_tikah,
    )
    if ins > 0:
      files_updated += 1
      inserted_slots += ins
      if not dry_run and updated != md_texts[f_idx]:
        f.write_text(updated, encoding="utf-8")

  if attribution_index_path and not dry_run and files_updated > 0:
    append_attribution_to_index(attribution_index_path, payload, summary_prefix=summary_title)
  return {
    "slug": translation_slug,
    "files_scanned": len(files),
    "files_updated": files_updated,
    "inserted_slots": inserted_slots,
    **st,
  }


_GARBLED_PRAMANA_TITLE_RE = re.compile(r"(चोम्मेन्तर्य्|ओन् थे|ओफ़्|वित्|एन् |ओन् |अन्द् |फ़्रोम् )")


def interleave_pramana_dir(
  pramana_dir: str | Path,
  *,
  git_repo: str | Path | None = None,
  include_english: bool = True,
  skip_keys: Sequence[str] = (),
  sync_catalog: bool = False,
  map_source: str = "LLM-gemini-4-neon",
  dry_run: bool = False,
) -> dict[str, Any]:
  """Interleave all standalone commentaries/translations beside ``sarva-prastutiH/`` in a ``pramANa-sankalanam`` dir."""
  import subprocess

  pd = Path(pramana_dir)
  repo = Path(git_repo) if git_repo is not None else None
  skip_set = set(skip_keys)
  results: list[dict[str, Any]] = []

  for w in sorted(pd.iterdir()):
    if not w.is_dir():
      continue
    sp = w / "sarva-prastutiH"
    if not sp.is_dir():
      continue
    others = [s for s in sorted(w.iterdir()) if s.is_dir() and s.name != "sarva-prastutiH"]
    if not others:
      continue
    used_titles: set[str] = set()
    for sub in others:
      key = f"{w.name}/{sub.name}"
      if key in skip_set:
        continue
      idx = sub / "_index.md"
      if not idx.exists():
        continue
      txt = idx.read_text(encoding="utf-8", errors="ignore")
      m_url = re.search(r"indike\.org/pramana/([^\s\)]+)", txt)
      if not m_url:
        continue
      slug = m_url.group(1).rstrip(").,;:]")
      is_en = sub.name.startswith("en_") or "~en" in slug
      if is_en and not include_english:
        continue
      if "~en-mt" in slug:
        continue
      m_t = re.search(r'^title\s*=\s*"([^"]*)"', txt, re.M)
      raw_t = m_t.group(1).lstrip("+").strip() if m_t else ""
      if is_en:
        author = sub.name[3:] if sub.name.startswith("en_") else slug.split("~en-")[-1]
        title = author.replace("-", " ").replace("_", " ").title()
      elif not raw_t or _GARBLED_PRAMANA_TITLE_RE.search(raw_t):
        comm_part = re.sub(r"-\d+$", "", slug.split("!")[-1] if "!" in slug else sub.name)
        title = sanscript.transliterate(comm_part.replace("-", " ").replace("_", " "), sanscript.IAST, sanscript.DEVANAGARI)
      else:
        title = raw_t
      if title in used_titles:
        title = f"{title} ({sub.name})"
      used_titles.add(title)

      payload = fetch_doc_json(slug)
      passages = parse_doc_json_passages(payload, is_english=is_en)
      if not passages:
        continue
      comm_ids = set(passages.keys())
      host_ids: set[str] = set()
      for f in sp.glob("*.md"):
        if f.name == "_index.md":
          continue
        host_ids.update(
          re.findall(r"<summary>विश्वास-प्रस्तुतिः\s*-\s*([^\s<]+)", f.read_text(encoding="utf-8", errors="ignore"))
        )
      use_exact = (len(comm_ids & host_ids) / len(comm_ids)) >= 0.45

      if is_en:
        st = interleave_human_prose_zero_drop(
          slug, sp, summary_title=title, use_exact_ids=use_exact,
          attribution_index_path=sp / "_index.md", payload=payload,
          wrap_sarvash_tikah=True, dry_run=dry_run,
        )
      else:
        st = interleave_human_commentary_zero_drop(
          slug, sp, summary_title=title, use_exact_ids=use_exact,
          attribution_index_path=sp / "_index.md", payload=payload,
          wrap_sarvash_tikah=True, dry_run=dry_run,
        )
      st["key"] = key
      st["summary_title"] = title
      results.append(st)
      if not dry_run and st.get("files_updated", 0) > 0 and repo is not None:
        subprocess.run(["git", "-C", str(repo), "rm", "-rf", "--quiet", str(sub.relative_to(repo))], check=True)

  summary: dict[str, Any] = {
    "pramana_dir": str(pd),
    "processed": len(results),
    "items": results,
    "dry_run": dry_run,
  }
  if sync_catalog and not dry_run and results:
    from doc_curation.hugo_site.catalog import indike_library
    summary["catalog_sync"] = indike_library.sync_indike_to_sheet(
      update_moved=True, use_direct_sheets=True, map_source=map_source, dry_run=False
    )
  return summary


def main(argv: Sequence[str] | None = None) -> int:
  """CLI driver for interleaving Pramāṇa human commentaries and prose translations."""
  import argparse

  ap = argparse.ArgumentParser(
    prog="indike",
    description="Interleave Pramāṇa (indike.org) human Sanskrit commentaries or English prose translations.",
  )
  ap.add_argument(
    "--mode",
    required=True,
    choices=("commentary", "prose", "commentary-zero-drop", "prose-zero-drop", "pramana-dir"),
  )
  ap.add_argument("--slug", default="", help="Pramāṇa node slug (required unless --mode pramana-dir)")
  ap.add_argument("--dir", required=True, help="Target local Markdown directory (or pramANa-sankalanam dir)")
  ap.add_argument("--summary", default="", help="Target <summary> block title (required unless --mode pramana-dir)")
  ap.add_argument("--git-repo", default=None, help="Git repo root for git rm of consumed subdirs (--mode pramana-dir)")
  ap.add_argument("--sync-catalog", action="store_true", help="Sync moved catalog rows in map.tsv (--mode pramana-dir)")
  ap.add_argument("--map-source", default="LLM-gemini-4-neon", help="Model label for catalog sync")
  ap.add_argument("--no-exact-ids", action="store_true", help="Disable exact-ID matching in zero-drop modes")
  ap.add_argument("--mula-pattern", default=r"^मूलम्$", help="Regex matching <summary> of local मूलम् blocks")
  ap.add_argument("--chapter-depth", type=int, default=1, help="Dot-depth of chapter keys in Pramāṇa loc")
  ap.add_argument("--split-resets", action="store_true", help="Split merged commentary chapters on `_2` suffixes or verse resets")
  ap.add_argument("--min-cos", type=float, default=0.055, help="Minimum chapter cosine (commentary mode)")
  ap.add_argument("--min-sim", type=float, default=0.025, help="Minimum chapter similarity (prose mode)")
  ap.add_argument("--min-score", type=float, default=0.10, help="Minimum verse alignment score (commentary mode)")
  ap.add_argument("--max-merge", type=int, default=3, help="Max consecutive source chapters merged into 1 local chapter")
  ap.add_argument("--max-split", type=int, default=4, help="Max consecutive local chapters split from 1 prose chapter")
  ap.add_argument("--band-width", type=int, default=None, help="Diagonal band width for cross-lingual chapter DP (prose mode)")
  ap.add_argument("--opening-weight", type=float, default=0.0, help="Opening-verse + speaker weight for cross-lingual chapter DP")
  ap.add_argument("--split-couplets", action="store_true", help="Split metrical translations into rhyming-couplet units (prose mode)")
  ap.add_argument("--lines-per-couplet", type=int, default=2, help="Lines per couplet when --split-couplets is enabled")
  ap.add_argument("--max-per-mula", type=int, default=4, help="Max commentary entries per मूलम् block")
  ap.add_argument("--work-tag", default="en", help="Short prefix for generated footnote IDs (prose mode)")
  ap.add_argument("--index", default=None, help="Path to _index.md for attribution block")
  ap.add_argument("--dry-run", action="store_true", help="Compute alignment stats without writing files")
  ap.add_argument("--allow-mt", action="store_true", help="Allow machine-translation (~en-mt) slugs")
  args = ap.parse_args(argv)

  if args.mode == "pramana-dir":
    stats = interleave_pramana_dir(
      args.dir,
      git_repo=args.git_repo,
      sync_catalog=args.sync_catalog,
      map_source=args.map_source,
      dry_run=args.dry_run,
    )
    print(json.dumps(stats, ensure_ascii=False, indent=2))
    return 0

  if not args.slug or not args.summary:
    ap.error("--slug and --summary are required for single-work modes.")

  if "~en-mt" in args.slug and not args.allow_mt:
    ap.error("Refusing ~en-mt machine translation slug without --allow-mt (human sources only by default).")

  if args.mode == "commentary-zero-drop":
    stats = interleave_human_commentary_zero_drop(
      args.slug,
      args.dir,
      summary_title=args.summary,
      mula_title_pattern=args.mula_pattern,
      use_exact_ids=not args.no_exact_ids,
      attribution_index_path=args.index,
      dry_run=args.dry_run,
    )
  elif args.mode == "prose-zero-drop":
    stats = interleave_human_prose_zero_drop(
      args.slug,
      args.dir,
      summary_title=args.summary,
      mula_title_pattern=args.mula_pattern,
      use_exact_ids=not args.no_exact_ids,
      attribution_index_path=args.index,
      dry_run=args.dry_run,
    )
  elif args.mode == "commentary":
    stats = interleave_human_commentary_into_dir(
      args.slug,
      args.dir,
      summary_title=args.summary,
      chapter_depth=args.chapter_depth,
      split_resets=args.split_resets,
      mula_title_pattern=args.mula_pattern,
      min_cos=args.min_cos,
      min_score=args.min_score,
      max_merge=args.max_merge,
      max_per_mula=args.max_per_mula,
      attribution_index_path=args.index,
      dry_run=args.dry_run,
    )
  else:
    stats = interleave_human_prose_into_dir(
      args.slug,
      args.dir,
      summary_title=args.summary,
      chapter_depth=args.chapter_depth,
      work_tag=args.work_tag,
      mula_title_pattern=args.mula_pattern,
      min_sim=args.min_sim,
      max_merge=args.max_merge,
      max_split=args.max_split,
      band_width=args.band_width,
      opening_weight=args.opening_weight,
      split_couplets=args.split_couplets,
      lines_per_couplet=args.lines_per_couplet,
      attribution_index_path=args.index,
      dry_run=args.dry_run,
    )
  print(json.dumps(stats, ensure_ascii=False, indent=2))
  return 0


if __name__ == "__main__":
  raise SystemExit(main())



