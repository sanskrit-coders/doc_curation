"""Canonical Vedic mantra index & matcher for reusing existing Vishvāsa `js_include` mantras in Vaikhānasa."""

from __future__ import annotations

import dataclasses
import difflib
import glob
import hashlib
import os
import pickle
import re
from pathlib import Path
from typing import Sequence

from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.include import seeker as include_seeker
from doc_curation.sanskrit.accent.reconciler import syllables_with_marks
from doc_curation.sanskrit.accent.shatapatha_solver import _join_virama_vowels
from doc_curation_projects.veda import suutra_includer
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.source_parser import (
  normalize_for_match,
)

HUGO_BASE_DIR = "/home/vvasuki/gitland/vishvAsa"
CACHE_PATH = os.path.expanduser("~/.cache/doc_curation/vaikhaanasa_canonical_mantras_v4.pkl")

_STRIP_SUG_NEW_RE = re.compile(r"\[\[[^|\]]*\|([^\]]*)\]\]")
_STRIP_GLOSS_RE = re.compile(r"\+\+\+.*?\+\+\+", re.S)
_STRIP_MD_RE = re.compile(r"[*_`~<>]+")
_STRIP_NUM_TAIL_RE = re.compile(r"\[?\d+\]?")
_JS_INCLUDE_OPEN_RE = re.compile(r'<div\s+class="[^"]*\bjs_include\b[^"]*"[^>]*?>', re.S)
_DIV_TOKEN_RE = re.compile(r"<div\b|</div>")
_URL_ATTR_RE = re.compile(r'url="([^"]+)"')
_DP_ATTR_RE = re.compile(r'detailsPattern="([^"]+)"')
PADAPATHA_SUMMARY_RE = re.compile(r"<summary>\s*पद-?पाठः")


def find_js_include_spans(text: str) -> list[tuple[int, int, str, str, str]]:
  """Return balanced top-level `(start, end, open_tag, url, details_pattern)` tuples for all `js_include` divs."""
  spans: list[tuple[int, int, str, str, str]] = []
  pos = 0
  while True:
    m = _JS_INCLUDE_OPEN_RE.search(text, pos)
    if not m:
      break
    start = m.start()
    open_end = m.end()
    depth = 1
    scan = open_end
    while depth > 0:
      nxt = _DIV_TOKEN_RE.search(text, scan)
      if not nxt:
        scan = len(text)
        break
      depth += -1 if nxt.group(0) == "</div>" else 1
      scan = nxt.end()
    open_tag = m.group(0)
    mu = _URL_ATTR_RE.search(open_tag)
    mdp = _DP_ATTR_RE.search(open_tag)
    spans.append((start, scan, open_tag, mu.group(1) if mu else "", mdp.group(1) if mdp else ""))
    pos = scan
  return spans


def url_to_vishvasa_path(url: str, base_dir: str = HUGO_BASE_DIR) -> str | None:
  """Resolve a Hugo site URL like `/vedAH_Rk/shAkalam/...` to its local file path under `base_dir`."""
  if not url or not url.startswith("/"):
    return None
  parts = url.lstrip("/").split("/", 1)
  if len(parts) < 2:
    return None
  site, rel = parts[0], parts[1].rstrip("/")
  # Static files first (typically `.md`), then content pages (with or without `.md`)
  static_cand = os.path.join(base_dir, site, "static", rel)
  if os.path.isfile(static_cand):
    return static_cand
  for cand in (
    os.path.join(base_dir, site, "content", rel),
    os.path.join(base_dir, site, "content", rel + ".md"),
  ):
    if os.path.isfile(cand):
      return cand
  return None


def st_url_has_padapatha(st_url: str, base_dir: str = HUGO_BASE_DIR) -> bool:
  """Return True iff `st_url` resolves on disk and contains a `<summary>पद-?पाठः` block."""
  fp = url_to_vishvasa_path(st_url, base_dir=base_dir)
  if not fp:
    return False
  try:
    return bool(PADAPATHA_SUMMARY_RE.search(open(fp, encoding="utf-8", errors="ignore").read()))
  except OSError:
    return False


def _host_priority(file_path: str) -> int:
  if "saMhitA" in file_path:
    return 1
  if "brAhmaNam" in file_path:
    return 2
  if "AraNyakam" in file_path:
    return 3
  if "kAThakam" in file_path:
    return 4
  if "khilam" in file_path:
    return 5
  return 9


def build_vishvasa_vp_to_st_map(base_dir: str = HUGO_BASE_DIR) -> dict[str, str]:
  """Build a cross-śākhā `vp_url -> st_url` map from host `sarva-prastutiH/` files across Vishvāsa repos.

  Many Taittirīya static `vishvAsa-prastutiH/` files pair with a cross-śākhā `RV`/`AV`/`VS` `sarvASh_TIkAH/`
  file rather than a sibling static path. Scanning host `sarva-prastutiH/` files with balanced `js_include`
  spans recovers exact 1-to-1 pairings even when host files have no `##` headings between mantras.
  """
  host_files: list[tuple[int, str]] = []
  for site in ("vedAH_yajuH", "vedAH_Rk", "vedAH", "vedAH_sAma"):
    content_dir = os.path.join(base_dir, site, "content")
    if not os.path.isdir(content_dir):
      continue
    for fp in glob.glob(os.path.join(content_dir, "**", "*.md"), recursive=True):
      if "sarva-prastutiH" not in fp or "vaikhAnasaH/mantra-saMhitA" in fp:
        continue
      host_files.append((_host_priority(fp), fp))
  host_files.sort()

  vp_to_st: dict[str, tuple[int, str]] = {}
  stop_re = re.compile(r"(?m)^## |<summary>विश्वास-प्रस्तुतिः")

  for prio, fp in host_files:
    try:
      txt = open(fp, encoding="utf-8", errors="ignore").read()
    except OSError:
      continue
    if "/vishvAsa-prastutiH/" not in txt:
      continue
    spans = find_js_include_spans(txt)
    for i, (_, e_pos, _, u, _) in enumerate(spans):
      if "/vishvAsa-prastutiH/" not in u:
        continue
      nxt_vp = len(txt)
      for j in range(i + 1, len(spans)):
        if "/vishvAsa-prastutiH/" in spans[j][3] or "/sarva-prastutiH/" in spans[j][3]:
          nxt_vp = spans[j][0]
          break
      for j in range(i + 1, len(spans)):
        if spans[j][0] >= nxt_vp:
          break
        if "/sarvASh_TIkAH/" in spans[j][3]:
          between = txt[e_pos : spans[j][0]]
          if not stop_re.search(between):
            prev = vp_to_st.get(u)
            if prev is None or prio < prev[0]:
              vp_to_st[u] = (prio, spans[j][3])
          break

  return {vp: st for vp, (_, st) in vp_to_st.items()}


def canonical_match_norm(text: str) -> str:
  """Aggressive accent/gloss/markup-free Devanagari stream for cross-śākhā mantra matching."""
  s = _STRIP_SUG_NEW_RE.sub(r"\1", text or "")
  s = _STRIP_GLOSS_RE.sub(" ", s)
  s = re.sub(r"<[^>]+>", " ", s)
  s = _STRIP_MD_RE.sub("", s)
  s = _STRIP_NUM_TAIL_RE.sub("", s)
  # Map Vedic Śākala `ळ` -> `ड` BEFORE `normalize_for_match` (which maps `ळ` -> `ल`)!
  s = s.replace("ळ", "ड")
  s = normalize_for_match(s)
  # Join `् + vowel` produced when spaces between `देवानाम् उदगाद् अनीकम्` are stripped!
  s = _join_virama_vowels(s)
  # Normalize common phonetic/orthographic variants across Vedic recensions:
  s = s.replace("च्छ", "छ").replace("ँ", "ं").replace("ऽ", "")
  s = re.sub(r"[ङ्ञ्ण्नम्]्(?=[क-ह]|$)", "ं", s)
  return s


def _extract_ngrams(norm: str, n: int = 6, stride: int = 2) -> set[str]:
  if len(norm) < n:
    return {norm} if norm else set()
  return {norm[i : i + n] for i in range(0, len(norm) - n + 1, stride)}


@dataclasses.dataclass(frozen=True)
class CanonicalMantraEntry:
  """One reusable canonical mantra from `vedAH_yajuH`, `vedAH_Rk`, or `vedAH`."""

  source_tag: str  # e.g. "TS", "TB", "TA", "TK", "EK", "RV", "AV", "VS-M", "Khila"
  priority: int  # Lower = preferred (TS/TB/TA/TK static < EK static < RV static < inline TS/TB/TA < AV < VS)
  is_static_pair: bool  # True if standalone `vishvAsa-prastutiH/...md` (+ paired `sarvASh_TIkAH/...md`)
  vp_url: str  # Hugo URL for `js_include` (with `.md` for static files, without `.md` for content pages)
  st_url: str  # Paired `sarvASh_TIkAH` URL (empty if inline `sarva-prastutiH` without separate static ST)
  details_pattern: str  # Non-empty only for inline `sarva-prastutiH` targets (`make_details_pattern`)
  title_hint: str
  norm: str  # `canonical_match_norm` of full mantra text
  n_chars: int


@dataclasses.dataclass(frozen=True)
class CanonicalMatchResult:
  entry: CanonicalMantraEntry
  score: float
  is_exact: bool  # True -> reuse VP + ST via js_include; False -> local VP + reference canonical ST
  has_extra_svaha: bool = False  # True if Vaikhānasa text == canonical mantra + trailing स्वाहा


def _strip_frontmatter_body(text: str) -> tuple[str, str]:
  m = re.match(r"^\+\+\+\s*(.*?)\s*\+\+\+\s*", text, re.S)
  if not m:
    return "", text
  fm = m.group(1)
  tm = re.search(r'^title\s*=\s*"([^"]*)"', fm, re.M)
  return (tm.group(1) if tm else ""), text[m.end() :]


def _static_path_to_url(file_path: str, base_dir: str = HUGO_BASE_DIR) -> str:
  rel = os.path.relpath(file_path, base_dir).replace(os.sep, "/")
  # e.g. `vedAH_Rk/static/shAkalam/...` -> `/vedAH_Rk/shAkalam/...`
  parts = rel.split("/")
  if len(parts) >= 3 and parts[1] == "static":
    return "/" + parts[0] + "/" + "/".join(parts[2:])
  if len(parts) >= 3 and parts[1] == "content":
    url = "/" + parts[0] + "/" + "/".join(parts[2:])
    return url[:-3] if url.endswith(".md") else url
  return "/" + rel


class CanonicalMantraIndex:
  """Fast 6-gram inverted index over all canonical Vishvāsa Vedic mantras."""

  def __init__(self, entries: list[CanonicalMantraEntry]):
    self.entries = entries
    self.by_ngram: dict[str, list[int]] = {}
    self.by_prefix: dict[str, list[int]] = {}
    for idx, ent in enumerate(entries):
      if len(ent.norm) < 12:
        continue
      p12 = ent.norm[:12]
      self.by_prefix.setdefault(p12, []).append(idx)
      for ng in _extract_ngrams(ent.norm, 6):
        self.by_ngram.setdefault(ng, []).append(idx)

  @classmethod
  def build_from_vishvasa(cls, base_dir: str = HUGO_BASE_DIR) -> "CanonicalMantraIndex":
    entries: list[CanonicalMantraEntry] = []
    vp_to_st = build_vishvasa_vp_to_st_map(base_dir=base_dir)

    # 1. Static two-part `vishvAsa-prastutiH/` + `sarvASh_TIkAH/` trees (highest quality & cleanest includes!)
    static_specs: list[tuple[str, int, str]] = [
      ("TS", 1, "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/saMhitA/Rk/vishvAsa-prastutiH"),
      ("TS", 1, "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/saMhitA/yajuH/vishvAsa-prastutiH"),
      ("TB", 2, "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/Rk/vishvAsa-prastutiH"),
      ("TB", 2, "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/yajuH/vishvAsa-prastutiH"),
      ("TA", 3, "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/AraNyakam/Rk/vishvAsa-prastutiH"),
      ("TA", 3, "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/AraNyakam/yajuH/vishvAsa-prastutiH"),
      ("TK", 3, "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/kAThakam/Rk/vishvAsa-prastutiH"),
      ("EK", 4, "vedAH_yajuH/static/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/vishvAsa-prastutiH"),
      ("RV", 5, "vedAH_Rk/static/shAkalam/saMhitA/vishvAsa-prastutiH"),
      ("AV", 8, "vedAH/static/atharva/shaunakam/rUDha-saMhitA/vishvAsa-prastutiH"),
      ("VS-M", 9, "vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/saMhitA/Rk/vishvAsa-prastutiH"),
      ("VS-M", 9, "vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/saMhitA/yajuH/vishvAsa-prastutiH"),
    ]

    for tag, prio, rel_dir in static_specs:
      full_dir = os.path.join(base_dir, rel_dir)
      if not os.path.isdir(full_dir):
        continue
      for fp in sorted(glob.glob(os.path.join(full_dir, "**", "*.md"), recursive=True)):
        if os.path.basename(fp).startswith("_"):
          continue
        try:
          raw = open(fp, encoding="utf-8").read()
        except OSError:
          continue
        title, body = _strip_frontmatter_body(raw)
        # Skip wrapper files that merely js_include another file
        if '<div class="js_include"' in body:
          continue
        norm = canonical_match_norm(body)
        if len(norm) < 14:
          continue
        vp_url = _static_path_to_url(fp, base_dir)
        st_fp = fp.replace("/vishvAsa-prastutiH/", "/sarvASh_TIkAH/")
        st_url = _static_path_to_url(st_fp, base_dir) if os.path.exists(st_fp) else vp_to_st.get(vp_url, "")
        entries.append(
          CanonicalMantraEntry(
            source_tag=tag,
            priority=prio,
            is_static_pair=True,
            vp_url=vp_url,
            st_url=st_url,
            details_pattern="",
            title_hint=title,
            norm=norm,
            n_chars=len(norm),
          )
        )

    # 2. Inline `sarva-prastutiH/` mantras in Taittirīya Saṁhitā / Brāhmaṇa / Āraṇyaka / Kāṭhaka / Khila
    # (for Taittirīya yajus & Ṛks not yet split into static files; included via `detailsPattern`!)
    inline_specs: list[tuple[str, int, str]] = [
      ("TS", 6, "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/saMhitA/sarva-prastutiH"),
      ("TB", 6, "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/sarva-prastutiH"),
      ("TA", 7, "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/AraNyakam/sarva-prastutiH"),
      ("TK", 7, "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/kAThakam/sarva-prastutiH"),
      ("Khila", 7, "vedAH_Rk/content/shAkalam/khilam/sarva-prastutiH"),
    ]
    for tag, prio, rel_dir in inline_specs:
      full_dir = os.path.join(base_dir, rel_dir)
      if not os.path.isdir(full_dir):
        continue
      for fp in sorted(glob.glob(os.path.join(full_dir, "**", "*.md"), recursive=True)):
        if os.path.basename(fp).startswith("_"):
          continue
        try:
          raw = open(fp, encoding="utf-8").read()
        except OSError:
          continue
        # Only index top-level inline `विश्वास-प्रस्तुतिः` blocks OUTSIDE `js_include`
        blocks = details_common.parse_details(raw, skip_js_includes=True, recursive=False, require_summary=True)
        if not blocks:
          continue
        all_titles = [b.title for b in blocks]
        page_url = _static_path_to_url(fp, base_dir)
        for bi, blk in enumerate(blocks):
          if not blk.title.startswith("विश्वास-प्रस्तुतिः"):
            continue
          if '<div class="js_include"' in blk.body:
            continue
          norm = canonical_match_norm(blk.body)
          if len(norm) < 16:
            continue
          # Only index blocks with a uniquely addressable title (e.g. `विश्वास-प्रस्तुतिः - ०१ ...`)
          if all_titles.count(blk.title) != 1:
            continue
          try:
            pat = suutra_includer.make_details_pattern([blk.title], all_titles)
          except Exception:
            continue
          # Check if the immediately following sibling block has a static `sarvASh_TIkAH/` js_include
          sib_end = (
            blocks[bi + 1].end
            if (bi + 1 < len(blocks) and blocks[bi + 1].title == "सर्वाष् टीकाः")
            else (blocks[bi + 1].start if bi + 1 < len(blocks) else len(raw))
          )
          sib_st_urls = [u for _, _, _, u, _ in find_js_include_spans(raw[blk.end : sib_end]) if "/sarvASh_TIkAH/" in u]
          entries.append(
            CanonicalMantraEntry(
              source_tag=tag,
              priority=prio,
              is_static_pair=False,
              vp_url=page_url,
              st_url=sib_st_urls[0] if sib_st_urls else "",
              details_pattern=pat,
              title_hint=blk.title,
              norm=norm,
              n_chars=len(norm),
            )
          )

    return cls(entries)

  @classmethod
  def load_or_build(cls, cache_path: str = CACHE_PATH, force_rebuild: bool = False) -> "CanonicalMantraIndex":
    if not force_rebuild and os.path.exists(cache_path):
      try:
        with open(cache_path, "rb") as fh:
          entries = pickle.load(fh)
        if isinstance(entries, list) and entries:
          return cls(entries)
      except Exception:
        pass
    idx = cls.build_from_vishvasa()
    os.makedirs(os.path.dirname(cache_path), exist_ok=True)
    with open(cache_path, "wb") as fh:
      pickle.dump(idx.entries, fh, protocol=pickle.HIGHEST_PROTOCOL)
    return idx

  def match_mantra(
    self,
    raw_text: str,
    *,
    min_score: float = 0.80,
    exact_threshold: float = 0.92,
    min_norm_len: int = 22,
  ) -> CanonicalMatchResult | None:
    """Find the best full-mantra canonical match for `raw_text`.

    Rejects half-verse vs full-verse mismatches via strict length ratio `[0.78, 1.28]`.
    Also checks stripping a trailing ritual `स्वाहा` when Vaikhānasa turns a Ṛk into a homa-mantra.
    """
    q_full = canonical_match_norm(raw_text)
    if len(q_full) < min_norm_len:
      return None

    # Check both verbatim query and query without trailing ritual `स्वाहा`
    queries: list[tuple[str, bool]] = [(q_full, False)]
    if q_full.endswith("स्वाहा") and len(q_full) - 5 >= min_norm_len:
      queries.append((q_full[:-5], True))

    best_res: CanonicalMatchResult | None = None
    best_rank: tuple[int, int, int, float] = (-1, -1, -999, -1.0)

    for q_norm, stripped_svaha in queries:
      q_len = len(q_norm)
      # Use stride=1 on queries against stride=2 index so a 1-char insertion/deletion (e.g. dropped visarga)
      # never flips index parity and misses every subsequent 6-gram!
      q_ngs = _extract_ngrams(q_norm, 6, stride=1)
      if not q_ngs:
        continue

      # Candidate voting via 6-grams + prefix boost
      votes: dict[int, int] = {}
      for ng in q_ngs:
        for ei in self.by_ngram.get(ng, ()):
          votes[ei] = votes.get(ei, 0) + 1
      for ei in self.by_prefix.get(q_norm[:12], ()):
        votes[ei] = votes.get(ei, 0) + 6

      if not votes:
        continue

      # Evaluate top 35 candidates by ngram overlap that satisfy length bounds
      # (divide by 2 since index stores stride-2 6-grams)
      min_votes = max(2, int((len(q_ngs) / 2) * 0.25))
      cands = sorted(
        ((v, ei) for ei, v in votes.items() if v >= min_votes),
        reverse=True,
      )[:35]

      for _, ei in cands:
        ent = self.entries[ei]
        ratio_len = q_len / max(1, ent.n_chars)
        if not (0.78 <= ratio_len <= 1.28):
          continue
        sc = difflib.SequenceMatcher(None, q_norm, ent.norm, autojunk=False).ratio()
        if sc < min_score:
          continue
        is_exact = (sc >= exact_threshold) and (not stripped_svaha)
        # Strict Taittirīya/Śākala precedence among exact matches (never pick AV 20 over RV / TS!)
        if is_exact:
          rank = (2, 1 if ent.is_static_pair else 0, -ent.priority, sc)
        else:
          # Variant match: bucket score by 0.03 so strong static TS/TB/RV beats noisy inline
          rank = (1 if not stripped_svaha else 0, int(sc / 0.03), -ent.priority, sc)
        if rank > best_rank:
          best_rank = rank
          best_res = CanonicalMatchResult(
            entry=ent,
            score=sc,
            is_exact=is_exact,
            has_extra_svaha=stripped_svaha,
          )

    return best_res


def _clause_syllable_count(text: str) -> int:
  """Count Devanagari syllables in a clause (ignoring trailing numbers/punctuation)."""
  s = re.sub(r"॥\s*[०-९0-9]+\s*॥\s*$", "", text).strip()
  syls, _ = syllables_with_marks(s)
  return len(syls)


def group_clauses_into_complete_mantras(
  clauses: Sequence[str],
  canon_index: CanonicalMantraIndex | None,
) -> list[tuple[str, CanonicalMatchResult | None]]:
  """Group `।`/`॥`-separated clauses of a non-litany khanda into complete Ṛks/Yajus units.

  Stage 1: Greedily match contiguous windows `clauses[i:i+k]` (`k=1..5`) against `canon_index`
           so every Ṛk already present in TS/TB/TA/TK/EK/RV/AV/VS is kept 100% intact (never split at hemistich!).
  Stage 2: For remaining Vaikhānasa-unique clauses, pair incomplete verse halves using Vedic meter
           syllable counts (Gāyatrī 16+8 / 8+8+8, Anuṣṭubh 16+16 / 8+8+8+8, Triṣṭubh 22+22 / 11x4, Jagatī 24+24)
           and standard `।` + `॥` stanzas.
  """
  n = len(clauses)
  if n == 0:
    return []

  syl_counts = [_clause_syllable_count(c) for c in clauses]
  out: list[tuple[str, CanonicalMatchResult | None]] = []
  i = 0

  while i < n:
    # Stage 1: Try canonical multi-clause match (prefer longest high-scoring complete mantra match!)
    best_win: tuple[int, CanonicalMatchResult] | None = None
    if canon_index is not None:
      for k in range(1, min(6, n - i + 1)):
        joined = " ".join(clauses[i : i + k]).strip()
        if len(joined) > 480:
          break
        m = canon_index.match_mantra(joined, min_score=0.82, exact_threshold=0.92)
        if m is not None:
          # Prefer exact match, or higher score, or longer complete mantra (avoid grabbing half if full matches!)
          if best_win is None:
            best_win = (k, m)
          else:
            prev_k, prev_m = best_win
            # If the longer window is at least as good (within 0.03), prefer the full mantra!
            if (m.is_exact and not prev_m.is_exact) or (m.score >= prev_m.score - 0.03 and k > prev_k):
              best_win = (k, m)
        # Don't span across a double-danda `॥` if we already found a strong match
        if best_win is not None and clauses[i + k - 1].endswith("॥"):
          break

    if best_win is not None:
      k, m = best_win
      out.append((" ".join(clauses[i : i + k]).strip(), m))
      i += k
      continue

    # Stage 2: Meter-aware grouping for Vaikhānasa-unique clauses
    cur = clauses[i]
    cur_ends_single = cur.endswith("।") and not cur.endswith("॥")
    s0 = syl_counts[i]

    # Case 2a: 4-pāda verse written with 4 single-danda pādas (8x4=32, 11x4=44, 12x4=48)
    if (
      cur_ends_single
      and i + 3 < n
      and clauses[i + 1].endswith("।") and not clauses[i + 1].endswith("॥")
      and clauses[i + 2].endswith("।") and not clauses[i + 2].endswith("॥")
      and all(7 <= syl_counts[i + d] <= 13 for d in range(4))
      and max(syl_counts[i : i + 4]) - min(syl_counts[i : i + 4]) <= 3
      and (canon_index is None or canon_index.match_mantra(" ".join(clauses[i + 2 : i + 4]), min_score=0.85) is None)
    ):
      out.append((" ".join(clauses[i : i + 4]).strip(), None))
      i += 4
      continue

    # Case 2b: 3-pāda Gāyatrī written with 3 single-danda 8-syllable pādas (`8 + 8 + 8`)
    if (
      cur_ends_single
      and i + 2 < n
      and clauses[i + 1].endswith("।") and not clauses[i + 1].endswith("॥")
      and all(6 <= syl_counts[i + d] <= 10 for d in range(3))
      and (canon_index is None or canon_index.match_mantra(" ".join(clauses[i + 1 : i + 3]), min_score=0.85) is None)
    ):
      out.append((" ".join(clauses[i : i + 3]).strip(), None))
      i += 3
      continue

    # Case 2c: 2-clause Gāyatrī (`16 + 8`) or 2-hemistich Ṛk (`16+16` Anuṣṭubh, `22+22` Triṣṭubh, `24+24` Jagatī,
    #          `16+20` Bṛhatī, `20+16` Satobṛhatī) OR standard `।` + `॥` couplet!
    if cur_ends_single and i + 1 < n:
      s1 = syl_counts[i + 1]
      nxt = clauses[i + 1]
      nxt_is_double = "॥" in nxt[-12:]
      is_gayatri_pair = (14 <= s0 <= 18) and (6 <= s1 <= 10)
      is_hemistich_pair = (13 <= s0 <= 27) and (13 <= s1 <= 27) and abs(s0 - s1) <= 5
      is_standard_couplet = nxt_is_double and (len(cur) + len(nxt) < 280)
      if is_gayatri_pair or is_hemistich_pair or is_standard_couplet:
        # Make sure clauses[i+1] doesn't start a new canonical mantra with clauses[i+2]
        nxt_starts_canon = (
          not nxt_is_double
          and canon_index is not None
          and i + 2 < n
          and canon_index.match_mantra(" ".join(clauses[i + 1 : i + 3]), min_score=0.88) is not None
        )
        if not nxt_starts_canon:
          out.append((f"{cur} {nxt}".strip(), None))
          i += 2
          continue

    out.append((cur, None))
    i += 1

  return out
