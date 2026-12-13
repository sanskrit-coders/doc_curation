"""Vedic corpus occurrence counting and ``पद-पाठः (यान्त्रिकः)`` provenance formatting.

Pure/algorithmic logic is ported to Rust (``doc_curation._core``). This shell preserves the
public Python API.
"""

from __future__ import annotations

import os
import re
from typing import AbstractSet, Sequence

from doc_curation import _core
from md_curation.content_processor import section_helper
from md_curation.content_processor.details import common as details_common
from md_curation.content_processor.include import seeker as include_seeker
from doc_curation.sanskrit.accent.reconciler import (
  US_SVARITA,
  US_UDATTA,
  clean_vs_summary,
  find_js_include_spans,
  has_us_accents,
  is_solid_provenance,
  parse_padapatha_items,
  split_padapatha_line_comment,
)


# Re-export constants from Rust core
CORPUS_TAGS = tuple(_core.CORPUS_TAGS)
CORPUS_TAG_SET = frozenset(CORPUS_TAGS)
MAJOR_AUTO_CORPORA = tuple(_core.MAJOR_AUTO_CORPORA)
FORBIDDEN_CORPUS_TAGS = tuple(_core.FORBIDDEN_CORPUS_TAGS)

_CORPUS_TAG_PAT = "|".join(re.escape(t) for t in CORPUS_TAGS)
_COUNT_OPT_PAT = r"(?:-\d+(?:/\d+)?)?"
_TAG_TOKEN_RE = re.compile(rf"\*({_CORPUS_TAG_PAT})\*(?:-(\d+)(?:/(\d+))?)?")
_FORBIDDEN_TAG_PAT = "|".join(re.escape(t) for t in FORBIDDEN_CORPUS_TAGS)
_FORBIDDEN_SOURCE_RE = re.compile(rf"\*({_FORBIDDEN_TAG_PAT})\*(?:-(\d+)(?:/(\d+))?)?")
_TOK_SCAN_RE = re.compile(r"[\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff\-]+")

DEFAULT_DICT_ROOT = _core.DEFAULT_DICT_ROOT
PROVENANCE_CACHE_VERSION = 15
DEFAULT_PROVENANCE_CACHE_PATH = os.path.expanduser("~/.cache/doc_curation/vedic_corpus_counts_v1.pkl")

DEFAULT_CORPUS_DIRS = {
  "TS": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/saMhitA/sarva-prastutiH",
  "RV": "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH",
  "TB": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/brAhmaNam/sarva-prastutiH",
  "TK": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/kAThakam/sarva-prastutiH",
  "ŚB": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH",
  "SB-M": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH",
  "SB-K": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/sarva-prastutiH",
  "VS-M": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH",
  "VS-K": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/saMhitA",
  "VS": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH",
  "AV": "/home/vvasuki/gitland/vishvAsa/vedAH/content/atharva/shaunakam/rUDha-saMhitA/sarva-prastutiH",
  "KS": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH",
  "MS": "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH",
}


def normalize_panini_abbreviations(text: str) -> str:
  """Replace Devanagari letter + digit-zero ``०`` (``U+0966``) abbreviations with ``॰`` (``U+0970``)."""
  return _core.normalize_panini_abbreviations(text)


def word_to_key_and_marks(word: str):
  """Convert a US-accented, classical-accented, or unaccented Devanagari word to ``(norm_key, marks)``."""
  res = _core.word_to_key_and_marks(word)
  if res is None:
    return None
  key, marks = res
  return key, tuple(marks)


def format_corpus_count(corpus: str, m: int, n: int | None = None) -> str | None:
  """Format ``(exact, all_cases)`` counts as ``*CORPUS*-M/N`` when ``N > M``, else ``*CORPUS*-M``."""
  return _core.format_corpus_count(corpus, m, n)


def is_declinable_nominal(word: str, prov: str = "") -> bool:
  return _core.is_declinable_nominal(word, prov)


class VedicCorpusCounter:
  """Cached exact occurrence counter across Vedic corpora."""

  def __init__(self, exact_counts=None, allograph_counts=None, stem_prefix_counts=None):
    self._inner = _core.VedicCorpusCounter()
    if exact_counts is not None:
      for corpus, table in exact_counts.items():
        for (key, marks), freq in table.items():
          self._inner.add(corpus, key, list(marks), int(freq), "sum")
      self._inner._finalize_secondary_tables()

  @property
  def exact_counts(self):
    raw = self._inner.exact_counts
    out = {}
    for corpus, table in raw.items():
      inner = {}
      for k, v in table.items():
        if isinstance(k, tuple):
          inner[(k[0], tuple(k[1]))] = v
        else:
          inner[k] = v
      out[corpus] = inner
    return out

  def _add(self, corpus: str, key: str, marks, freq: int = 1, mode: str = "sum"):
    self._inner.add(corpus, key, list(marks), int(freq), mode)

  def add(self, corpus: str, key: str, marks, freq: int = 1, mode: str = "sum"):
    self._add(corpus, key, marks, freq=freq, mode=mode)

  def _finalize_secondary_tables(self):
    self._inner._finalize_secondary_tables()

  def finalize_secondary_tables(self):
    self._inner.finalize_secondary_tables()

  def count(self, word: str, corpus: str) -> int:
    return self._inner.count(word, corpus)

  def count_with_stem(self, word: str, corpus: str, *, allow_stem: bool = True):
    return tuple(self._inner.count_with_stem(word, corpus, allow_stem))

  def paradigm_forms(self, word: str):
    return self._inner.paradigm_forms(word)

  def _ingest_babylon(self, path: str, corpus: str) -> None:
    self._inner._ingest_babylon(path, corpus)

  def _ingest_us_samhita_tokens(self, us_txt: str, corpus: str) -> None:
    for tok in re.findall(r"[\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff\-]+", us_txt):
      if "ऽ" in tok or not re.search(r"[\u0900-\u097F]", tok):
        continue
      km = word_to_key_and_marks(tok)
      if km is None:
        continue
      norm_key, marks = km
      # normalize terminal anusvara to म् for stable lookup (matches word_to_key_and_marks on typical forms)
      if norm_key.endswith('ं'):
        norm_key = norm_key[:-1] + 'म्'
      if sum(1 for mk in marks if mk) > 1:
        # allow dual-accent-like? keep simple
        pass
      keys = [norm_key]
      if (norm_key.endswith(('र्','स्','श्','ष्')) and len(norm_key) >= 3):
        vis = norm_key[:-2] + 'ः'
        if vis not in keys: keys.append(vis)
      elif norm_key.endswith('ो') and norm_key not in ('अथो','उतो','मो','नो','आहो','उताहो','ओ','भो','अहो') and len(norm_key) >= 2:
        vis = norm_key[:-1] + 'ः'
        if vis not in keys: keys.append(vis)
      for sk in keys:
        self._add(corpus, sk, list(marks), freq=1, mode="sum")

  def _ingest_us_markdown_corpus(self, root_dir: str, corpus: str) -> None:
    import glob, os, re
    for fp in sorted(glob.glob(os.path.join(root_dir, "**", "*.md"), recursive=True)):
      base = os.path.basename(fp)
      if base in ("_index.md", "file_list.md"):
        continue
      txt = open(fp, encoding="utf-8", errors="ignore").read()
      if corpus not in ("VS-K", "ŚB", "SB-M", "SB-K"):
        inc = find_js_include_spans(txt)
        if inc:
          # strip include spans
          out=[]; last=0
          for a,b in sorted(inc):
            out.append(txt[last:a]); last=b
          out.append(txt[last:])
          txt=''.join(out)
      sections = [s.raw for s in section_helper.split_raw_sections(txt, level=2)]
      if not sections:
        sections = [txt]
      for sec in sections:
        blocks = []
        try:
          for b in details_common.parse_details(sec, skip_js_includes=(corpus in ("ŚB", "SB-M", "SB-K")), leaves_only=True):
            h = clean_vs_summary(b.title) if corpus == "VS-K" else b.title
            blocks.append((h, b.body_raw))
        except Exception:
          # fallback: regex parse
          for m in re.finditer(r'(?s)<details[^>]*><summary[^>]*>\s*(.*?)\s*</summary>(.*?)</details>', sec):
            h = re.sub('<[^>]+>', '', m.group(1)).strip()
            h = clean_vs_summary(h) if corpus == "VS-K" else h
            blocks.append((h, m.group(2)))
        # collect prefilled js_include details even when skipped
        if corpus not in ("ŚB", "SB-M", "SB-K"):
          # also pick up details inside js_include divs that were not stripped (VS-K case keeps them)
          pass
        if not blocks:
          continue
        pp_trad = [b for h, b in blocks if h == "पद-पाठः" and ("\u0951" in b or "\u0952" in b)]
        pp_mech = [b for h, b in blocks if h.startswith("पद-पाठः (यान्त्रिकः")]
        vp_blocks = [b for h, b in blocks if h.startswith("विश्वास-प्रस्तुतिः") and has_us_accents(b)]
        if pp_trad:
          for body in pp_trad:
            for piece in re.split(r"[।॥\s]+", body):
              # classical -> US conversion is complex; try to extract key/marks directly
              km = word_to_key_and_marks(piece)
              if km is not None:
                self._add(corpus, km[0], list(km[1]), freq=1, mode="sum")
        elif pp_mech:
          for body in pp_mech:
            items = parse_padapatha_items(body)
            if items:
              for it in items:
                if "?" in it.ref or not re.search(r"[\u0900-\u097F]", it.ref):
                  continue
                km = word_to_key_and_marks(it.ref)
                if km is not None:
                  self._add(corpus, km[0], list(km[1]), freq=1, mode="sum")
            else:
              for piece in re.split(r"[।॥\s]+", body):
                if not piece or "?" in piece or not re.search(r"[\u0900-\u097F]", piece):
                  continue
                km = word_to_key_and_marks(piece)
                if km is not None:
                  self._add(corpus, km[0], list(km[1]), freq=1, mode="sum")
        elif vp_blocks:
          for body in vp_blocks:
            clean = re.sub(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]", " ", body)
            clean = re.sub(r"\[\[([^|\]]+)\|([^\]]+)\]\]", r"\2", clean)
            self._ingest_us_samhita_tokens(clean, corpus)
        elif corpus == "VS-K":
          mula_blocks = [
            b for h, b in blocks
            if h in ("मूलम्", "मूलम् - काण्वम्", "मूलम् - काण्व-ब्राह्मणम्") and ("\u0951" in b or "\u0952" in b)
          ]
          weber_k_blocks = [b for h, b in blocks if h == "मूलम् - Weber" and "\u1cd8" in b]
          for body in (mula_blocks or weber_k_blocks):
            clean = re.sub(r"(?s)\+\+\+.*?\+\+\+|\[\^[^\]]+\]|<[^>]+>", " ", body)
            try:
              from indic_transliteration.sanscript.schemes.brahmic import accent as accent_mod
              us_txt = accent_mod.to_US_accents(clean, pauses=r"[।॥,;]+")
            except Exception:
              us_txt = clean
            self._ingest_us_samhita_tokens(us_txt, corpus)


  @classmethod
  def load_or_build(cls, *, cache_path: str = DEFAULT_PROVENANCE_CACHE_PATH, dict_root: str = DEFAULT_DICT_ROOT, corpus_dirs=None, force_rebuild: bool = False):
    obj = _core.VedicCorpusCounter.load_or_build(cache_path, dict_root, corpus_dirs, force_rebuild)
    return _VCCWrapper(obj)

  @classmethod
  def build(cls, *, dict_root: str = DEFAULT_DICT_ROOT, corpus_dirs=None):
    obj = _core.VedicCorpusCounter.build(dict_root, corpus_dirs)
    return _VCCWrapper(obj)


class _VCCWrapper:
  """Wrapper around Rust VedicCorpusCounter preserving Python API."""
  def __init__(self, inner):
    self._inner = inner

  @property
  def exact_counts(self):
    raw = self._inner.exact_counts
    out = {}
    for corpus, table in raw.items():
      inner = {}
      for k, v in table.items():
        if isinstance(k, tuple):
          inner[(k[0], tuple(k[1]))] = v
        else:
          inner[k] = v
      out[corpus] = inner
    return out

  def _add(self, corpus: str, key: str, marks, freq: int = 1, mode: str = "sum"):
    self._inner.add(corpus, key, list(marks), int(freq), mode)

  def add(self, corpus, key, marks, freq=1, mode="sum"):
    self._add(corpus, key, marks, freq=freq, mode=mode)

  def _finalize_secondary_tables(self):
    self._inner._finalize_secondary_tables()

  def finalize_secondary_tables(self):
    self._inner.finalize_secondary_tables()

  def count(self, word: str, corpus: str) -> int:
    return self._inner.count(word, corpus)

  def count_with_stem(self, word: str, corpus: str, *, allow_stem: bool = True):
    return tuple(self._inner.count_with_stem(word, corpus, allow_stem))

  def paradigm_forms(self, word: str):
    return self._inner.paradigm_forms(word)

  def _ingest_babylon(self, path: str, corpus: str) -> None:
    self._inner._ingest_babylon(path, corpus)

  @classmethod
  def load_or_build(cls, *, cache_path: str = DEFAULT_PROVENANCE_CACHE_PATH, dict_root: str = DEFAULT_DICT_ROOT, corpus_dirs=None, force_rebuild: bool = False):
    obj = _core.VedicCorpusCounter.load_or_build(cache_path, dict_root, corpus_dirs, force_rebuild)
    return _VCCWrapper(obj)

  @classmethod
  def build(cls, *, dict_root: str = DEFAULT_DICT_ROOT, corpus_dirs=None):
    obj = _core.VedicCorpusCounter.build(dict_root, corpus_dirs)
    return _VCCWrapper(obj)




def _split_top_level_semicolons(prov: str) -> list[str]:
  """Split ``prov`` on ``;`` only at parenthesis depth 0."""
  parts: list[str] = []
  depth = 0
  start = 0
  for idx, ch in enumerate(prov):
    if ch == "(":
      depth += 1
    elif ch == ")" and depth > 0:
      depth -= 1
    elif ch == ";" and depth == 0:
      parts.append(prov[start:idx])
      start = idx + 1
  parts.append(prov[start:])
  return parts


def prune_unverified_bare_corpus_tags(prov: str, *, skip_tags: frozenset[str] = frozenset(), require_solid: bool = True, fallback_provenance: str | None = None) -> str:
  """Remove uncounted bare standalone ``*CORPUS*`` comma-segments from provenance ``prov``.

  When ``require_solid=True`` (default), returns the pruned string only if it remains solid per
  :func:`is_solid_provenance`. When ``require_solid=False``, returns the pruned string whenever non-empty,
  or ``fallback_provenance`` (if provided) when pruning would leave ``prov`` empty.
  """
  bare_seg_re = re.compile(rf"^\*({_CORPUS_TAG_PAT})\*$")
  clauses = _split_top_level_semicolons(prov)
  pruned_clauses: list[str] = []
  for cl in clauses:
    segs: list[str] = []
    depth = 0
    cur: list[str] = []
    for ch in cl:
      if ch == "(":
        depth += 1
      elif ch == ")" and depth > 0:
        depth -= 1
      if ch == "," and depth == 0:
        segs.append("".join(cur).strip())
        cur = []
      else:
        cur.append(ch)
    segs.append("".join(cur).strip())
    kept = []
    for s in segs:
      if not s:
        continue
      m_b = bare_seg_re.fullmatch(s)
      if m_b and m_b.group(1) not in skip_tags:
        continue
      kept.append(s)
    if kept:
      pruned_clauses.append(", ".join(kept))
    elif require_solid and cl.strip():
      pruned_clauses.append(cl.strip())
  cand = "; ".join(pruned_clauses)
  if require_solid:
    if cand and is_solid_provenance(cand):
      return cand
    return prov
  if cand:
    return cand
  if fallback_provenance is not None:
    return fallback_provenance
  return prov
def annotate_padapatha_line_counts(line: str, counter, *, prune_unverified_standalone_tags: bool = False, prune_require_solid: bool = True, fallback_provenance=None, enrich_major_corpora: bool = True, major_corpora=MAJOR_AUTO_CORPORA, skip_tags=frozenset()):
  inner = counter._inner if hasattr(counter, '_inner') else counter
  res = _core.annotate_padapatha_line_counts(line, inner, prune_unverified_standalone_tags=prune_unverified_standalone_tags, prune_require_solid=prune_require_solid, fallback_provenance=fallback_provenance, enrich_major_corpora=enrich_major_corpora, major_corpora=list(major_corpora), skip_tags=list(skip_tags))
  return res[0], [tuple(x) for x in res[1]]


def annotate_padapatha_markdown_counts(markdown_text: str, counter, *, skip_js_includes: bool = True, prune_unverified_standalone_tags: bool = False, prune_require_solid: bool = True, fallback_provenance=None, enrich_major_corpora: bool = True, major_corpora=MAJOR_AUTO_CORPORA, skip_tags=frozenset()):
  inner = counter._inner if hasattr(counter, '_inner') else counter
  res = _core.annotate_padapatha_markdown_counts(markdown_text, inner, skip_js_includes=skip_js_includes, prune_unverified_standalone_tags=prune_unverified_standalone_tags, prune_require_solid=prune_require_solid, fallback_provenance=fallback_provenance, enrich_major_corpora=enrich_major_corpora, major_corpora=list(major_corpora), skip_tags=list(skip_tags))
  return res[0], [tuple(x) for x in res[1]]


def backfill_corpora_in_padapatha_line(line: str, counter, corpora=("SB-K", "VS-K"), *, populate_bare_padas: bool = False) -> str:
  inner = counter._inner if hasattr(counter, '_inner') else counter
  return _core.backfill_corpora_in_padapatha_line(line, inner, list(corpora), populate_bare_padas=populate_bare_padas)


def backfill_corpora_in_padapatha_markdown(markdown_text: str, counter, corpora=("SB-K", "VS-K"), *, skip_js_includes: bool = True, populate_bare_padas: bool = False) -> str:
  inner = counter._inner if hasattr(counter, '_inner') else counter
  return _core.backfill_corpora_in_padapatha_markdown(markdown_text, inner, list(corpora), skip_js_includes=skip_js_includes, populate_bare_padas=populate_bare_padas)


def extract_js_include_url(tag_html: str):
  url = include_seeker.extract_include_url(tag_html)
  return url if (url and url.startswith("/")) else None


def resolve_veda_static_path(url: str, hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa"):
  clean = url.strip().split("#", 1)[0].split("?", 1)[0]
  if not clean.startswith("/"):
    return None
  parts = clean.lstrip("/").split("/", 1)
  if len(parts) != 2:
    return None
  repo, rel = parts
  for sub in ("static", "content"):
    cand = os.path.join(hugo_base_dir, repo, sub, rel)
    if os.path.isfile(cand):
      return cand
    if os.path.isfile(cand + ".md"):
      return cand + ".md"
  return None


def _strip_frontmatter_for_include(text: str) -> str:
  if text.startswith("+++"):
    idx = text.find("\n+++", 3)
    if idx != -1:
      return text[idx + 4 :]
  elif text.startswith("---"):
    idx = text.find("\n---", 3)
    if idx != -1:
      return text[idx + 4 :]
  return text


def _collect_include_leaf_blocks(url: str, *, hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa", _depth: int = 0):
  if _depth > 2:
    return []
  fp = resolve_veda_static_path(url, hugo_base_dir=hugo_base_dir)
  if not fp:
    return []
  try:
    raw = open(fp, encoding="utf-8", errors="ignore").read()
  except OSError:
    return []
  body = _strip_frontmatter_for_include(raw)
  inc_spans = find_js_include_spans(body)
  out = []
  leafs = details_common.parse_details(body, skip_js_includes=True, leaves_only=True)
  if leafs:
    for m in leafs:
      out.append((m.title, m.body_raw, url))
  elif not inc_spans and "/vishvAsa-prastutiH/" in url:
    clean = re.sub(r"</?(?:div|details|summary)[^>]*>", "", body).strip()
    if clean:
      out.append(("विश्वास-प्रस्तुतिः", clean, url))
  for a, b in inc_spans:
    u = extract_js_include_url(body[a : body.find(">", a) + 1])
    if u:
      out.extend(_collect_include_leaf_blocks(u, hugo_base_dir=hugo_base_dir, _depth=_depth + 1))
  return out


def is_unqualified_sb_pp_header(pp_hdr: str) -> bool:
  if not pp_hdr.startswith("पद-पाठः (यान्त्रिकः"):
    return False
  suffix = pp_hdr[len("पद-पाठः (यान्त्रिकः") :].rstrip(")").strip()
  return bool(re.fullmatch(r"(?:\s*-\s*(?:\d+/\d+\s*व्यत्यस्त-स्वराः|यन्त्र-स्वरः))*", suffix))


def _include_block_matches_corpus(hdr: str, src_url: str, corpus: str) -> bool:
  if hdr.startswith("विश्वास-प्रस्तुतिः"):
    return "/sarvASh_TIkAH/" not in src_url
  if hdr.startswith("पद-पाठः (यान्त्रिकः"):
    if corpus in ("ŚB", "SB-M"):
      return "माध्यन्दिन" in hdr or ("/shatapatha-brAhmaNam/" in src_url and "/kANvam/" not in src_url and is_unqualified_sb_pp_header(hdr))
    if corpus == "SB-K":
      return "काण्व" in hdr or ("/kANvam/" in src_url and "माध्यन्दिन" not in hdr and is_unqualified_sb_pp_header(hdr))
    return corpus in hdr
  if hdr.startswith("मूलम्"):
    if corpus in ("ŚB", "SB-M"):
      return hdr in ("मूलम् - Weber", "मूलम् - श्रीधरादि", "मूलम् - माध्यन्दिन-ब्राह्मणम्", "मूलम् - माध्यन्दिनम्")
    if corpus == "SB-K":
      return hdr in ("मूलम् - काण्व-ब्राह्मणम्", "मूलम् - काण्वम्") or ("/shatapatha-brAhmaNam/" in src_url and hdr in ("मूलम्", "मूलम् - Weber"))
  return False
