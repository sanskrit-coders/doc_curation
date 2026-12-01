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


def fetch_doc_json(
  doc_path_or_url: str,
  *,
  cache_dir: str | Path | None = DEFAULT_CACHE_DIR,
  force: bool = False,
  delay_s: float = 0.12,
  session: requests.Session | None = None,
) -> dict[str, Any]:
  """Fetch and optionally cache ``/api/v1/nodes/{doc_path}/content?format=json``."""
  doc_path = doc_path_from_url(doc_path_or_url)
  safe_name = doc_path.replace("/", "_")
  cache_path = Path(cache_dir) / "json" / f"{safe_name}.json" if cache_dir is not None else None
  raw = fetch_url_cached(
    api_content_url(doc_path, fmt="json"),
    cache_path=cache_path,
    session=session,
    force=force,
    delay_s=delay_s,
    min_bytes=20,
  )
  return json.loads(raw)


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
