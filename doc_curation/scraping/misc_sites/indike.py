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
from typing import Any, Sequence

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


def format_jolly_attribution(payload: dict[str, Any], *, fallback_edition: str = "") -> str:
  """Return a collapsible ``Jolly - विस्तारः (द्रष्टुं नोद्यम्)`` Markdown attribution block."""
  attr = extract_source_attribution(payload)
  edition = attr["edition"] or fallback_edition or attr["title"]
  url = attr["url"] or f"{BASE_URL}/{attr['path']}"
  lic = attr["license"] or "Public domain"
  return (
    "<details><summary>Jolly - विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n"
    f"{edition} ([Pramāṇa (`{attr['path']}`)]({url}), {lic}).\n"
    "</details>"
  )
