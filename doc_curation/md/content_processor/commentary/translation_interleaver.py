"""Monotonic alignment, lossless insertion, and verification for additional translations
inside ``<details><summary>सर्वाष् टीकाः</summary>`` clusters.

Designed for multi-layer bhāṣya/commentary files that already contain ``विश्वास-प्रस्तुतिः`` +
``<details><summary>सर्वाष् टीकाः</summary>`` (with ``मूलम्``, an optional reference English
translation such as ``Thibaut``, and Sanskrit subcommentaries) and need additional English
or Hindi/regional translations interleaved **after** existing commentaries while preserving
all pre-existing blocks byte-for-byte.
"""

from __future__ import annotations

import dataclasses
import re
from collections import Counter
from typing import Mapping, Sequence

from doc_curation.md.content_processor.details.common import parse_details

_CONS_RE = re.compile(r"[\u0915-\u0939]")
_DEV_RE = re.compile(r"[\u0900-\u097F]")
_DEV_WORD_RE = re.compile(r"[\u0900-\u097F]{2,}")
_EN_WORD_RE = re.compile(r"[a-zA-Z]{3,}")
_FRONTMATTER_RE = re.compile(r"\A(?:\+\+\+\n.*?\n\+\+\+|---\n.*?\n---)\n?", re.S)
_PAGE_MARKER_RE = re.compile(r"^[\(\[\{]?\s*[०-९0-9]+\s*[\)\]\}]?\.?$")
_INLINE_PAGE_MARKER_RE = re.compile(r"\(\s*[०-९0-9]{2,4}\s*\)")

_DIACRITIC_FOLDS = (
  ("ā", "a"), ("ī", "i"), ("ū", "u"), ("ṛ", "r"), ("r̥", "r"),
  ("ṅ", "n"), ("ñ", "n"), ("ṭ", "t"), ("ḍ", "d"), ("ṇ", "n"),
  ("ś", "s"), ("ṣ", "s"), ("ṁ", "m"), ("ṃ", "m"), ("ḥ", "h"),
  ("ä", "a"), ("ö", "o"), ("ü", "u"),
)

_EN_STOP = frozenset({
  "the", "and", "that", "this", "with", "from", "for", "not", "are", "was", "were",
  "which", "have", "has", "had", "its", "their", "they", "them", "been", "being",
  "only", "also", "such", "there", "here", "then", "than", "into", "unto", "upon",
  "would", "could", "should", "shall", "will", "may", "can", "must", "does", "did",
  "who", "whom", "whose", "what", "when", "where", "why", "how", "all", "any", "some",
  "other", "same", "own", "but", "because", "since", "thus", "hence", "therefore",
  "further", "moreover", "however", "though", "although", "while", "whereas", "viz",
  "one", "two", "three", "first", "second", "third", "said", "says", "say", "stated",
})

# High-precision Hindi function words/auxiliaries that do not occur as Sanskrit prose words.
STRICT_HINDI_WORDS = frozenset({
  "है", "हैं", "था", "थे", "थी", "थीं", "हूँ", "हो",
  "का", "की", "के", "में", "मे", "से", "को", "ने", "कि",
  "नहीं", "नहिं", "और", "यह", "वह", "वे", "ये", "इस", "उस", "इन", "उन",
  "कहा", "कहते", "कहता", "कहना", "होता", "होती", "होते", "होने", "होकर", "हुआ", "हुई", "हुए",
  "जाता", "जाती", "जाते", "जाने", "गया", "गई", "गये", "गए",
  "करता", "करती", "करते", "करने", "करके", "किया", "किये", "किए",
  "दिया", "देता", "देती", "देते", "लिया", "लेता", "लेते",
  "सकता", "सकती", "सकते", "चाहिए", "चाहिये", "द्वारा", "क्योंकि", "इसलिए",
  "इसलिये", "लेकिन", "मगर", "भी", "तो", "जो", "जब", "तब",
  "यहाँ", "वहाँ", "जहाँ", "कहाँ", "कैसे", "कैसा", "कैसी", "क्या", "कौन",
  "अपना", "अपनी", "अपने", "उसका", "उसकी", "उसके", "इसका", "इसकी", "इसके",
  "उनका", "उनकी", "उनके", "इनका", "इनकी", "इनके", "जिसका", "जिसकी", "जिसके",
  "जिसमें", "जिससे", "जिसको", "उसमें", "उससे", "उसको", "इसमें", "इससे", "इसको",
  "दोनों", "सभी", "सब", "कुछ", "बहुत", "बड़ा", "बड़ी", "छोटा", "अलग", "पास", "बाद",
  "पहले", "ऊपर", "नीचे", "अन्दर", "बाहर", "साथ", "बिना", "लिये", "लिए",
  "मानना", "माना", "बताना", "बताया", "दिखाया",
  "पड़ता", "पड़ती", "पड़ते", "रहा", "रही", "रहे", "चुका", "चुकी", "चुके",
  "वाला", "वाली", "वाले", "जैसा", "जैसी", "जैसे", "वैसा", "वैसी", "वैसे",
  "उसी", "इसी", "जिसे", "उसे", "इसे", "उन्हें", "इन्हें", "जिन्हें", "तक",
})

DEFAULT_PRE_TRANSLATION_PREFIXES = (
  "Thibaut", "English", "Translation", "मूलम्",
  "श्रुत-प्रदीपिका", "श्रुत-प्रकाशिका", "वीरराघवः",
)


@dataclasses.dataclass
class SarvaTikaCluster:
  """One ``<details><summary>सर्वाष् टीकाः</summary>`` cluster in a document."""
  cluster_idx: int
  start: int
  end: int
  vp: str
  mula: str
  en_ref: str
  sub_titles: list[str]


def devanagari_consonant_ngrams(text: str, n: int = 4) -> Counter[str]:
  """Return consonant n-gram bag for sandhi/OCR-tolerant Sanskrit anchor matching."""
  cons = "".join(_CONS_RE.findall(text or ""))
  if not cons:
    return Counter()
  if len(cons) < n:
    return Counter([cons])
  return Counter(cons[i:i + n] for i in range(len(cons) - n + 1))


def english_content_tokens(text: str, *, drop_stopwords: bool = True) -> Counter[str]:
  """Return diacritic-folded lowercase English word counts."""
  t = (text or "").lower()
  for src, dst in _DIACRITIC_FOLDS:
    t = t.replace(src, dst)
  words = _EN_WORD_RE.findall(t)
  if drop_stopwords:
    words = [w for w in words if w not in _EN_STOP]
  return Counter(words)


def overlap_similarity(c1: Counter[str], c2: Counter[str]) -> float:
  """Szymkiewicz-Simpson multiset overlap coefficient in ``[0.0, 1.0]``."""
  if not c1 or not c2:
    return 0.0
  common = set(c1) & set(c2)
  if not common:
    return 0.0
  num = sum(min(c1[k], c2[k]) for k in common)
  den = min(sum(c1.values()), sum(c2.values()))
  return num / den if den else 0.0


def word_recall(orig_counts: Counter[str], new_counts: Counter[str]) -> float:
  """Fraction of multiset tokens in ``orig_counts`` retained in ``new_counts``."""
  tot = sum(orig_counts.values())
  if tot == 0:
    return 1.0
  hit = sum(min(orig_counts[w], new_counts[w]) for w in orig_counts)
  return hit / tot


def align_monotonic(
  item_vecs: Sequence[Counter[str]],
  target_vecs: Sequence[Counter[str]],
  *,
  max_jump: int = 40,
) -> list[int]:
  """Monotonic DP aligning ``M`` ordered source items onto ``N`` ordered target clusters.

  Returns a non-decreasing list of length ``M`` containing target indices in ``[0, N - 1]``.
  """
  m_len = len(item_vecs)
  n_len = len(target_vecs)
  if m_len == 0 or n_len == 0:
    return [0] * m_len
  sim = [[overlap_similarity(item_vecs[i], target_vecs[j]) for j in range(n_len)] for i in range(m_len)]
  neg = -1e9
  dp = [[neg] * n_len for _ in range(m_len)]
  prev = [[0] * n_len for _ in range(m_len)]
  for j in range(n_len):
    dp[0][j] = sim[0][j] - 0.002 * j
  for i in range(1, m_len):
    for j in range(n_len):
      best_v = neg
      best_k = 0
      lo = max(0, j - max_jump)
      for k in range(lo, j + 1):
        jump = j - k
        pen = 0.001 * jump if jump > 3 else 0.0
        v = dp[i - 1][k] + sim[i][j] - pen
        if v > best_v:
          best_v = v
          best_k = k
      dp[i][j] = best_v
      prev[i][j] = best_k
  best_end = max(range(n_len), key=lambda j: dp[m_len - 1][j] - 0.001 * (n_len - 1 - j))
  assign = [0] * m_len
  cur = best_end
  for i in range(m_len - 1, -1, -1):
    assign[i] = cur
    cur = prev[i][cur]
  return assign


def is_hindi_line(line: str) -> bool | None:
  """Classify a Devanagari line as Hindi prose (``True``), Sanskrit (``False``), or noise (``None``)."""
  words = re.findall(r"[\u0900-\u097F]+", line or "")
  if not words:
    return None
  hi_hits = sum(1 for w in words if w in STRICT_HINDI_WORDS)
  ratio = hi_hits / len(words)
  if hi_hits >= 2 or (len(words) >= 3 and ratio >= 0.14):
    return True
  if hi_hits == 1 and len(words) <= 6:
    return True
  return False


def parse_sanskrit_hindi_chunks(text: str) -> list[dict[str, str]]:
  """Parse an alternating Sanskrit-anchor + Hindi-translation document into aligned pairs.

  Strips frontmatter and standalone/inline page number markers like ``( ११६५ )``.
  Returns a list of ``{"sanskrit_anchor": ..., "hindi": ...}`` dicts.
  """
  raw = _FRONTMATTER_RE.sub("", text or "")
  chunks: list[dict[str, str]] = []
  cur_san: list[str] = []
  cur_hi: list[str] = []
  in_hi = False

  def _flush() -> None:
    nonlocal cur_san, cur_hi
    if cur_san or cur_hi:
      chunks.append({
        "sanskrit_anchor": "\n".join(cur_san).strip(),
        "hindi": "\n".join(cur_hi).strip(),
      })
    cur_san, cur_hi = [], []

  for raw_line in raw.splitlines():
    line = raw_line.strip()
    if not line or _PAGE_MARKER_RE.match(line):
      continue
    clean = _INLINE_PAGE_MARKER_RE.sub("", line).strip()
    if not clean or _PAGE_MARKER_RE.match(clean) or len(_DEV_RE.findall(clean)) < 3:
      continue
    kind = is_hindi_line(clean)
    if kind is None:
      continue
    if kind:
      cur_hi.append(clean)
      in_hi = True
    else:
      if in_hi and cur_hi:
        _flush()
        in_hi = False
      cur_san.append(clean)
  _flush()

  merged: list[dict[str, str]] = []
  pending_san = ""
  for ch in chunks:
    if ch["hindi"]:
      anchor = f"{pending_san}\n{ch['sanskrit_anchor']}".strip() if pending_san else ch["sanskrit_anchor"]
      merged.append({"sanskrit_anchor": anchor, "hindi": ch["hindi"]})
      pending_san = ""
    else:
      pending_san = f"{pending_san}\n{ch['sanskrit_anchor']}".strip()
  if pending_san and merged:
    merged[-1]["sanskrit_anchor"] = f"{merged[-1]['sanskrit_anchor']}\n{pending_san}".strip()
  return merged


def extract_sarva_tika_clusters(
  text: str,
  *,
  wrapper_title: str = "सर्वाष् टीकाः",
  en_ref_prefixes: Sequence[str] = ("Thibaut", "English"),
) -> list[SarvaTikaCluster]:
  """Extract all top-level ``सर्वाष् टीकाः`` clusters with their ``मूलम्`` and English reference text."""
  top_blocks = parse_details(text, recursive=False, require_summary=True)
  clusters: list[SarvaTikaCluster] = []
  cur_vp = ""
  for blk in top_blocks:
    if blk.title.startswith("विश्वास-प्रस्तुति"):
      cur_vp = blk.body_raw.strip()
    elif blk.title == wrapper_title:
      subs = parse_details(blk.body_raw, recursive=False, require_summary=True)
      mula = "\n".join(b.body_raw.strip() for b in subs if b.title == "मूलम्")
      en_ref = "\n".join(
        b.body_raw.strip() for b in subs if any(b.title.startswith(p) for p in en_ref_prefixes)
      )
      clusters.append(SarvaTikaCluster(
        cluster_idx=len(clusters),
        start=blk.start,
        end=blk.end,
        vp=cur_vp,
        mula=mula,
        en_ref=en_ref,
        sub_titles=[b.title for b in subs],
      ))
      cur_vp = ""
  return clusters


def insert_translations_into_sarva_tika(
  text: str,
  cluster_additions: Mapping[int, Sequence[tuple[str, str]]],
  *,
  wrapper_title: str = "सर्वाष् टीकाः",
) -> str:
  """Insert ``(summary_title, body_text)`` blocks at the bottom of matching ``सर्वाष् टीकाः`` clusters.

  Preserves all pre-existing text outside and inside every cluster byte-for-byte.
  Empty ``body_text`` entries are skipped.
  """
  clusters = extract_sarva_tika_clusters(text, wrapper_title=wrapper_title)
  if not clusters or not cluster_additions:
    return text

  parts: list[str] = []
  pos = 0
  closing_tag = "</details>"
  for cl in clusters:
    additions = [
      (title.strip(), body.strip())
      for title, body in cluster_additions.get(cl.cluster_idx, ())
      if title.strip() and body.strip()
    ]
    if not additions:
      continue
    close_start = cl.end - len(closing_tag)
    if text[close_start:cl.end] != closing_tag:
      raise ValueError(f"Cluster {cl.cluster_idx} does not end with {closing_tag!r}")
    formatted = "".join(
      f"\n<details><summary>{title}</summary>\n\n{body}\n</details>\n"
      for title, body in additions
    )
    parts.append(text[pos:close_start])
    parts.append(formatted)
    parts.append(closing_tag)
    pos = cl.end
  parts.append(text[pos:])
  return "".join(parts)


def strip_named_details_from_sarva_tika(
  text: str,
  titles: Sequence[str],
  *,
  wrapper_title: str = "सर्वाष् टीकाः",
) -> str:
  """Remove top-level child ``<details>`` blocks matching ``titles`` inside ``सर्वाष् टीकाः``.

  Useful as a round-trip invariant check: stripping newly inserted translation blocks from the
  edited document must reproduce the pre-edit snapshot byte-for-byte.
  """
  drop_set = {t.strip() for t in titles}
  if not drop_set:
    return text
  top_blocks = parse_details(text, recursive=False, require_summary=True)
  parts: list[str] = []
  pos = 0
  for blk in top_blocks:
    if blk.title != wrapper_title:
      continue
    subs = parse_details(blk.body_raw, recursive=False, require_summary=True)
    to_remove = [s for s in subs if s.title in drop_set]
    if not to_remove:
      continue
    inner = blk.body_raw
    # Rebuild inner without the removed blocks and their preceding blank separator line.
    rebuilt: list[str] = []
    ipos = 0
    for s in to_remove:
      chunk_before = inner[ipos:s.start]
      if chunk_before.endswith("\n\n"):
        chunk_before = chunk_before[:-1]
      elif ipos > 0 and chunk_before == "\n":
        chunk_before = ""
      rebuilt.append(chunk_before)
      ipos = s.end
      if inner[ipos:ipos + 1] == "\n":
        ipos += 1
    rebuilt.append(inner[ipos:])
    new_inner = "".join(rebuilt)
    body_end = blk.body_start + len(blk.body_raw)
    new_block = text[blk.start:blk.body_start] + new_inner + text[body_end:blk.end]
    parts.append(text[pos:blk.start])
    parts.append(new_block)
    pos = blk.end
  parts.append(text[pos:])
  return "".join(parts)


def verify_interleaved_translations(
  text: str,
  *,
  new_titles: Sequence[str],
  pre_prefixes: Sequence[str] = DEFAULT_PRE_TRANSLATION_PREFIXES,
  wrapper_title: str = "सर्वाष् टीकाः",
  expected_en_source: str | None = None,
  en_title: str | None = None,
  min_en_recall: float = 0.88,
  expected_dev_source: str | None = None,
  dev_title: str | None = None,
  min_dev_recall: float = 0.85,
) -> tuple[list[str], list[str], dict[str, float]]:
  """Validate structural integrity, canonical ordering, and optional word recall.

  Returns ``(errors, warnings, metrics)``.
  """
  errors: list[str] = []
  warnings: list[str] = []
  metrics: dict[str, float] = {}

  open_cnt = len(re.findall(r"<details\b", text))
  close_cnt = len(re.findall(r"</details>", text))
  if open_cnt != close_cnt:
    errors.append(f"Unbalanced <details>: open={open_cnt}, close={close_cnt}")

  new_order = {t: idx for idx, t in enumerate(new_titles)}
  collected: dict[str, list[str]] = {t: [] for t in new_titles}

  for blk in parse_details(text, recursive=False, require_summary=True):
    if blk.title != wrapper_title:
      continue
    subs = parse_details(blk.body_raw, recursive=False, require_summary=True)
    last_pre = -1
    seen_new: list[tuple[int, int, str]] = []
    for idx, sub in enumerate(subs):
      body = sub.body_raw.strip()
      if not body:
        errors.append(f"Empty <details><summary>{sub.title}</summary>")
      if sub.title in new_order:
        seen_new.append((idx, new_order[sub.title], sub.title))
        collected[sub.title].append(body)
        if re.search(r"\n\n$", sub.body_raw):
          warnings.append(f"Blank line before </details> in {sub.title}")
      elif any(sub.title.startswith(p) for p in pre_prefixes):
        last_pre = idx
    for idx, _, nm in seen_new:
      if idx < last_pre:
        errors.append(f"{nm} appears before existing commentary/mūlam in cluster")
    ranks = [r for _, r, _ in seen_new]
    if ranks != sorted(ranks):
      warnings.append(f"New translations out of canonical order: {[nm for _, _, nm in seen_new]}")

  if expected_en_source is not None and en_title:
    en_rec = word_recall(
      english_content_tokens(expected_en_source, drop_stopwords=False),
      english_content_tokens("\n\n".join(collected.get(en_title, [])), drop_stopwords=False),
    )
    metrics["en_word_recall"] = en_rec
    if en_rec < min_en_recall:
      errors.append(f"{en_title} word recall {en_rec:.4f} < {min_en_recall:.2f}")

  if expected_dev_source is not None and dev_title:
    dev_rec = word_recall(
      Counter(_DEV_WORD_RE.findall(expected_dev_source)),
      Counter(_DEV_WORD_RE.findall("\n\n".join(collected.get(dev_title, [])))),
    )
    metrics["dev_word_recall"] = dev_rec
    if dev_rec < min_dev_recall:
      errors.append(f"{dev_title} word recall {dev_rec:.4f} < {min_dev_recall:.2f}")

  return errors, warnings, metrics
