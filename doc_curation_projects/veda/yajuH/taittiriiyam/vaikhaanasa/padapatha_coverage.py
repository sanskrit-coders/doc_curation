"""Audit and repair padapāṭha coverage in-place across Vaikhānasa `sarva-prastutiH/` Markdown files.

Handles every cause of missing or sub-optimal padapāṭha coverage without needing the deleted `mUlam/` trees:
1. Merges stray number-only sections (e.g. `२४ ॥`, `) ४७ ॥`) back onto their preceding mantra section.
2. Upgrades local mantras that missed exact static-pair canonical reuse (e.g. RV 1.89.8 `भद्रं कर्णेभिः`)
   to canonical `js_include` VP + `sarvASh_TIkAH` (preserving `मूलम् - १९४५` and `मूलम् - Resnick` verbatim).
3. Resolves cross-śākhā `vp_url -> st_url` mappings (and sibling `sarvASh_TIkAH` includes on inline
   `sarva-prastutiH` reuses) and prefills them inside `सर्वाष् टीकाः`.
4. Copies authentic traditional `पद-पाठः` (or curated `पद-पाठः (यान्त्रिकः...)`, repaired with
   `padapatha_fixer`) from inline canonical hosts (`TS`/`TB`/`TA`/`EK`/`Khila`) that lack static ST files.
5. Generates verified `पद-पाठः (यान्त्रिकः...)` fallbacks when a canonical `sarvASh_TIkAH` or host lacks
   a `पद-पाठः` block altogether.
"""

from __future__ import annotations

import argparse
import dataclasses
import difflib
import glob
import os
import re
import time
from typing import Sequence

from doc_curation.md.content_processor import include
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.sanskrit.accent import padapatha_fixer, reconciler
from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter
from doc_curation.sanskrit.accent.shatapatha_solver import UnifiedVedicLexicon
from doc_curation_projects.veda.yajuH.ks_ms.reference_index import VedicReferenceIndex
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.canonical_matcher import (
  HUGO_BASE_DIR,
  PADAPATHA_SUMMARY_RE,
  CanonicalMantraIndex,
  build_vishvasa_vp_to_st_map,
  canonical_match_norm,
  find_js_include_spans,
  st_url_has_padapatha,
  url_to_vishvasa_path,
)
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.padapatha_builder import (
  build_vaikhaanasa_padapatha,
  normalize_vaikhaanasa_for_us,
)
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.source_parser import (
  DEFAULT_SARVA_DIR,
)

_DEVA_LETTER_RE = re.compile(r"[\u0905-\u0939]")
_MULA_1945_RE = re.compile(r"<details[^>]*>\s*<summary>मूलम् - १९४५</summary>\s*(.*?)\s*</details>", re.S)
_PP_TITLE_RE = re.compile(r"^\s*पद-?पाठः")
_GLOSS_RE = re.compile(r"\+\+\+.*?\+\+\+", re.S)
_SUG_OLD_RE = re.compile(r"\[\[([^|\]]*)\|[^\]]*\]\]")
_HTML_TAG_RE = re.compile(r"<[^>]+>")
_BOLD_RE = re.compile(r"\*\*|\*")
_VYAT_SUFFIX_RE = re.compile(r"\s*\((?:यन्त्र-स्वरः|\d+/\d+\s+व्यत्यस्त-स्वराः)\)\s*$")
_US_ACCENT_RE = re.compile(r"[\u1cd3\u1cd9]")


@dataclasses.dataclass
class CoverageRepairStats:
  files_scanned: int = 0
  files_modified: int = 0
  stray_merged: int = 0
  exact_reuses_upgraded: int = 0
  st_includes_added: int = 0
  host_auth_pp_copied: int = 0
  host_mech_pp_copied: int = 0
  fallback_mech_pp_generated: int = 0
  still_missing: list[tuple[str, str]] = dataclasses.field(default_factory=list)


def split_top_level_sections(text: str) -> tuple[str, list[str]]:
  """Split a Markdown file on `^## ` headings OUTSIDE top-level `<details>` blocks."""
  top_blocks = details_common.parse_details(text, skip_js_includes=False, recursive=False, require_summary=False)
  hdr_starts = [
    m.start()
    for m in re.finditer(r"(?m)^## .*$", text)
    if not any(b.start <= m.start() < b.end for b in top_blocks)
  ]
  if not hdr_starts:
    return text, []
  preamble = text[: hdr_starts[0]]
  sections = [
    text[hdr_starts[i] : (hdr_starts[i + 1] if i + 1 < len(hdr_starts) else len(text))]
    for i in range(len(hdr_starts))
  ]
  return preamble, sections


def _extract_mula_1945(sec: str) -> str:
  m = _MULA_1945_RE.search(sec)
  return m.group(1).strip() if m else ""


def _clean_prefilled_vp_for_padapatha(vp_div_html: str) -> str:
  """Extract clean US-accented Devanagari mantra text from a prefilled `js_include` VP div."""
  # Strip outer <div ...> ... </div>
  inner = re.sub(r"^<div[^>]*>", "", vp_div_html.strip(), count=1)
  inner = re.sub(r"</div>\s*$", "", inner)
  # If wrapped in <details...><summary>...</summary>BODY</details>, unwrap BODY
  blks = details_common.parse_details(inner, skip_js_includes=False, recursive=False, require_summary=True)
  if blks:
    inner = "\n".join(b.body.strip() for b in blks)
  s = _GLOSS_RE.sub(" ", inner)
  s = _SUG_OLD_RE.sub(r"\1", s)
  s = _HTML_TAG_RE.sub(" ", s)
  s = _BOLD_RE.sub("", s)
  # Drop inline footnote markers like `[^1]`
  s = re.sub(r"\[\^[^\]]+\]", "", s)
  # Drop embedded verse numbers like `॥47॥`
  s = re.sub(r"॥\s*[०-९0-9]+\s*॥", "॥", s)
  # Normalize whitespace while preserving line breaks
  lines = [re.sub(r"[ \t]{2,}", " ", ln).strip() for ln in s.splitlines()]
  return "\n".join(ln for ln in lines if ln).strip()


def _sync_pp_block_summary_and_repair(
  pp_html: str,
  *,
  counter: VedicCorpusCounter,
  lex: UnifiedVedicLexicon,
) -> str:
  """Run `padapatha_fixer` on a single mechanical `पद-पाठः` block and sync its `(N/M व्यत्यस्त-स्वराः)` summary."""
  repaired, _ = padapatha_fixer.repair_padapatha_document(
    pp_html,
    counter=counter,
    lexicon=lex,
    corpus_tag="",
    fix_non_initial_vocatives=True,
  )
  blks = details_common.parse_details(repaired, skip_js_includes=False, recursive=False, require_summary=True)
  if not blks:
    return repaired.strip()
  blk = blks[0]
  if "यान्त्रिकः" not in blk.title:
    return repaired.strip()
  bullets = [ln.strip() for ln in blk.body.splitlines() if ln.strip().startswith("- ")]
  n_total = len(bullets)
  n_arrows = sum(1 for ln in bullets if "→" in ln)
  # Preserve any corpus qualifier before ` - N/M व्यत्यस्त-स्वराः` (e.g. `पद-पाठः (यान्त्रिकः)` or `पद-पाठः (यान्त्रिकः - काठकम्)`)
  base_title = re.sub(r"\s*-\s*\d+/\d+\s+व्यत्यस्त-स्वराः\)", ")", blk.title)
  base_title = re.sub(r"\s*\(\d+/\d+\s+व्यत्यस्त-स्वराः\)", "", base_title)
  if n_arrows > 0 and n_total > 0:
    if base_title.endswith(")"):
      new_title = f"{base_title[:-1]} - {n_arrows}/{n_total} व्यत्यस्त-स्वराः)"
    else:
      new_title = f"{base_title} ({n_arrows}/{n_total} व्यत्यस्त-स्वराः)"
  else:
    new_title = base_title
  return f"<details><summary>{new_title}</summary>\n\n{blk.body.strip()}\n</details>"


def _extract_best_pp_from_window(win_text: str) -> tuple[str, bool] | None:
  """Extract the best `<details><summary>पद-?पाठः...</summary>...</details>` from a host `सर्वाष् टीकाः` window.

  Returns `(details_html, is_authentic)` preferring authentic traditional padapāṭhas over mechanical ones.
  """
  # Parse top-level blocks in window; if there is a `सर्वाष् टीकाः` wrapper, descend into it
  blks = details_common.parse_details(win_text, skip_js_includes=True, recursive=False, require_summary=True)
  candidates = []
  for b in blks:
    if _PP_TITLE_RE.match(b.title):
      candidates.append(b)
    elif b.title == "सर्वाष् टीकाः":
      inners = details_common.parse_details(b.body, skip_js_includes=True, recursive=False, require_summary=True)
      for ib in inners:
        if _PP_TITLE_RE.match(ib.title):
          candidates.append(ib)
  if not candidates:
    return None
  # Prefer authentic (non-mechanical) padapāṭha first
  auth = [c for c in candidates if "यान्त्रिकः" not in c.title]
  chosen = auth[0] if auth else candidates[0]
  body = chosen.body.strip()
  if not body:
    return None
  html = f"<details><summary>{chosen.title}</summary>\n\n{body}\n</details>"
  return html, ("यान्त्रिकः" not in chosen.title)


def build_vishvasa_vp_to_host_inline_pp_map(
  base_dir: str = HUGO_BASE_DIR,
) -> dict[str, tuple[str, bool]]:
  """Build `vp_url -> (pp_details_html, is_authentic)` for static VPs whose host keeps `पद-पाठः` inline."""
  host_files: list[tuple[int, str]] = []
  for site in ("vedAH_yajuH", "vedAH_Rk", "vedAH", "vedAH_sAma"):
    content_dir = os.path.join(base_dir, site, "content")
    if not os.path.isdir(content_dir):
      continue
    for fp in glob.glob(os.path.join(content_dir, "**", "*.md"), recursive=True):
      if "sarva-prastutiH" not in fp or "vaikhAnasaH/mantra-saMhitA" in fp:
        continue
      prio = (
        1 if "saMhitA" in fp else
        2 if "brAhmaNam" in fp else
        3 if "AraNyakam" in fp else
        4 if "kAThakam" in fp else
        5 if "khilam" in fp else 9
      )
      host_files.append((prio, fp))
  host_files.sort()

  stop_re = re.compile(r"(?m)^## |<summary>विश्वास-प्रस्तुतिः")
  result: dict[str, tuple[int, bool, str]] = {}  # vp_url -> (prio, is_auth, pp_html)

  for prio, fp in host_files:
    try:
      txt = open(fp, encoding="utf-8", errors="ignore").read()
    except OSError:
      continue
    if "/vishvAsa-prastutiH/" not in txt or not PADAPATHA_SUMMARY_RE.search(txt):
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
      between = txt[e_pos:nxt_vp]
      m_stop = stop_re.search(between)
      win = between[: m_stop.start()] if m_stop else between
      if not PADAPATHA_SUMMARY_RE.search(win):
        continue
      extracted = _extract_best_pp_from_window(win)
      if not extracted:
        continue
      pp_html, is_auth = extracted
      prev = result.get(u)
      # Prefer authentic over mechanical, then lower host priority
      if prev is None or (is_auth and not prev[1]) or (is_auth == prev[1] and prio < prev[0]):
        result[u] = (prio, is_auth, pp_html)

  return {u: (html, is_auth) for u, (_, is_auth, html) in result.items()}


def _st_matches_mula(st_url: str, mula_1945: str, base_dir: str = HUGO_BASE_DIR, min_ratio: float = 0.70) -> bool:
  """Sanity-check that a candidate `sarvASh_TIkAH` file actually matches the section's mantra text."""
  if not mula_1945:
    return True
  fp = url_to_vishvasa_path(st_url, base_dir=base_dir)
  if not fp:
    return False
  try:
    st_txt = open(fp, encoding="utf-8", errors="ignore").read()
  except OSError:
    return False
  m = re.search(r"<summary>मूलम्[^<]*</summary>\s*(.*?)\s*</details>", st_txt, re.S)
  if not m:
    m = re.search(r"<summary>पद-?पाठः[^<]*</summary>\s*(.*?)\s*</details>", st_txt, re.S)
  q_norm = canonical_match_norm(mula_1945)
  t_norm = canonical_match_norm(m.group(1) if m else st_txt[:400])
  if not q_norm or not t_norm:
    return True
  return difflib.SequenceMatcher(None, q_norm, t_norm, autojunk=False).ratio() >= min_ratio


def _insert_into_sarvash_tiikaah(
  sec: str,
  snippet: str,
  *,
  position: str = "before_st_include",
) -> str:
  """Insert `snippet` cleanly inside the section's top-level `<details><summary>सर्वाष् टीकाः</summary>...</details>`.

  `position="end"` places it right before the closing `</details>` of `सर्वाष् टीकाः` (for adding a `sarvASh_TIkAH` js_include).
  `position="before_st_include"` places it right before the first `js_include` inside `सर्वाष् टीकाः` (or at end if none),
  so local `पद-पाठः` sits right below `मूलम् - १९४५` (+ `मूलम् - Resnick`) and above any `sarvASh_TIkAH` include.
  """
  top_blocks = details_common.parse_details(sec, skip_js_includes=True, recursive=False, require_summary=True)
  st_blk = next((b for b in top_blocks if b.title == "सर्वाष् टीकाः"), None)
  if st_blk is None:
    return sec.rstrip() + f"\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n{snippet.strip()}\n</details>\n"

  body = st_blk.body
  if position == "before_st_include":
    spans = find_js_include_spans(body)
    if spans:
      ins_at = spans[0][0]
      new_body = body[:ins_at].rstrip() + "\n\n" + snippet.strip() + "\n\n" + body[ins_at:].lstrip()
    else:
      new_body = body.rstrip() + "\n\n" + snippet.strip()
  else:
    new_body = body.rstrip() + "\n\n" + snippet.strip()

  rebuilt_st = f"<details><summary>सर्वाष् टीकाः</summary>\n\n{new_body.strip()}\n</details>"
  return sec[: st_blk.start] + rebuilt_st + sec[st_blk.end :]


def _upgrade_local_section_to_canonical(
  sec: str,
  ent,
) -> str:
  """Replace a local VP + mechanical PP section with canonical static `js_include` VP + `sarvASh_TIkAH`, keeping `मूलम्`."""
  lines = sec.splitlines()
  hdr = lines[0]
  top_blocks = details_common.parse_details(sec, skip_js_includes=True, recursive=False, require_summary=True)
  vp_blk = next((b for b in top_blocks if b.title.startswith("विश्वास-प्रस्तुतिः")), None)
  st_blk = next((b for b in top_blocks if b.title == "सर्वाष् टीकाः"), None)
  if vp_blk is None or st_blk is None:
    return sec

  vp_base = _VYAT_SUFFIX_RE.sub("", vp_blk.title).strip()
  vp_div = (
    f'<div class="js_include" newlevelforh1="3" title="{vp_base}" unfilled url="{ent.vp_url}">\n'
    f"</div>"
  )

  # Keep `मूलम् - १९४५`, `मूलम् - Resnick`, and any non-mechanical-PP commentaries inside `सर्वाष् टीकाः`
  inners = details_common.parse_details(st_blk.body, skip_js_includes=True, recursive=False, require_summary=True)
  kept_parts: list[str] = []
  for ib in inners:
    if ib.title.startswith("पद-पाठः (यान्त्रिकः"):
      continue
    kept_parts.append(f"<details><summary>{ib.title}</summary>\n\n{ib.body.strip()}\n</details>")
  if ent.st_url:
    kept_parts.append(
      f'<div class="js_include" includetitle="false" newlevelforh1="4" unfilled url="{ent.st_url}">\n'
      f"</div>"
    )

  trailing_ws = "\n\n" if sec.endswith("\n\n") else "\n"
  return (
    f"{hdr}\n\n"
    f"{vp_div}\n\n"
    f"<details><summary>सर्वाष् टीकाः</summary>\n\n"
    + "\n\n".join(kept_parts)
    + f"\n</details>{trailing_ws}"
  )


def _merge_stray_into_prev_section(prev_sec: str, stray_marker: str) -> str:
  """Attach a stray trailing verse/khanda marker like `) ४७ ॥` or `८५ ॥` cleanly onto `prev_sec`."""
  marker = stray_marker.strip()
  if not marker:
    return prev_sec

  def _append_marker(body: str) -> str:
    b = body.rstrip()
    if b.endswith(marker):
      return b
    # Avoid duplicating `॥` if prev ends with `॥` and marker starts with `)`
    return f"{b} {marker}".strip()

  # Update `मूलम् - १९४५`
  def _repl_mula(m: re.Match[str]) -> str:
    return f"<details><summary>मूलम् - १९४५</summary>\n\n{_append_marker(m.group(1))}\n</details>"

  out = _MULA_1945_RE.sub(_repl_mula, prev_sec, count=1)

  # Also update local VP block if present (outside js_include)
  top_blocks = details_common.parse_details(out, skip_js_includes=True, recursive=False, require_summary=True)
  vp_blk = next((b for b in top_blocks if b.title.startswith("विश्वास-प्रस्तुतिः")), None)
  if vp_blk is not None:
    new_vp = f"<details open><summary>{vp_blk.title}</summary>\n\n{_append_marker(vp_blk.body)}\n</details>"
    out = out[: vp_blk.start] + new_vp + out[vp_blk.end :]
  return out


def repair_file_padapatha_coverage(
  file_path: str,
  *,
  vp_to_st: dict[str, str],
  vp_to_host_pp: dict[str, tuple[str, bool]],
  canon_index: CanonicalMantraIndex | None,
  lex: UnifiedVedicLexicon,
  counter: VedicCorpusCounter,
  ref_index: VedicReferenceIndex | None,
  src_cache: dict[str, str],
  st_pp_cache: dict[str, bool],
  stats: CoverageRepairStats,
  base_dir: str = HUGO_BASE_DIR,
  upgrade_missed_exact_reuses: bool = True,
  exact_upgrade_min_score: float = 0.95,
  dry_run: bool = False,
) -> bool:
  """Audit and repair padapāṭha coverage in one `sarva-prastutiH` file. Returns True if modified."""
  stats.files_scanned += 1
  orig_txt = open(file_path, encoding="utf-8").read()
  preamble, sections = split_top_level_sections(orig_txt)
  if not sections:
    return False

  def _has_st_pp(st_u: str) -> bool:
    if not st_u:
      return False
    if st_u not in st_pp_cache:
      st_pp_cache[st_u] = st_url_has_padapatha(st_u, base_dir=base_dir)
    return st_pp_cache[st_u]

  # Pass 1: Merge stray number-only non-letter sections into the preceding section
  merged_sections: list[str] = []
  for sec in sections:
    hdr = sec.splitlines()[0].strip()
    if (
      hdr != "## कोर्वै"
      and not PADAPATHA_SUMMARY_RE.search(sec)
      and "<div class=" not in sec
      and merged_sections
    ):
      m1945 = _extract_mula_1945(sec)
      if m1945 and not _DEVA_LETTER_RE.search(m1945):
        merged_sections[-1] = _merge_stray_into_prev_section(merged_sections[-1], m1945)
        stats.stray_merged += 1
        continue
    merged_sections.append(sec)

  # Pass 2 & 3: Upgrade missed exact static-pair reuses + fill all missing padapāṭhas
  rebuilt_sections: list[str] = []
  needs_prefill = False
  modified = len(merged_sections) != len(sections) or merged_sections != sections

  for sec in merged_sections:
    hdr = sec.splitlines()[0].strip()
    if hdr == "## कोर्वै":
      rebuilt_sections.append(sec)
      continue

    spans = find_js_include_spans(sec)
    mula_1945 = _extract_mula_1945(sec)

    # Pass 2: Upgrade local (non-reused) mantras that match a canonical static pair (e.g. RV 1.89.8!)
    if upgrade_missed_exact_reuses and canon_index is not None and not spans and mula_1945:
      res = canon_index.match_mantra(
        mula_1945,
        min_score=exact_upgrade_min_score,
        exact_threshold=exact_upgrade_min_score,
      )
      if (
        res is not None
        and res.is_exact
        and not res.has_extra_svaha
        and res.entry.is_static_pair
        and _has_st_pp(res.entry.st_url)
        and canonical_match_norm(mula_1945).endswith("स्वाहा") == res.entry.norm.endswith("स्वाहा")
      ):
        new_sec = _upgrade_local_section_to_canonical(sec, res.entry)
        if new_sec != sec:
          rebuilt_sections.append(new_sec)
          stats.exact_reuses_upgraded += 1
          needs_prefill = True
          modified = True
          continue

    # Already has padapāṭha? Leave untouched!
    if PADAPATHA_SUMMARY_RE.search(sec):
      rebuilt_sections.append(sec)
      continue

    vp_spans = [sp for sp in spans if "/vishvAsa-prastutiH/" in sp[3]]
    st_spans = [sp for sp in spans if "/sarvASh_TIkAH/" in sp[3]]
    sp_spans = [sp for sp in spans if "/sarva-prastutiH/" in sp[3]]

    # Priority 1a (A1): Static VP with cross-śākhā static ST having PP
    if vp_spans and not st_spans:
      vp_url = vp_spans[0][3]
      cand_st = vp_to_st.get(vp_url, "")
      if cand_st and _has_st_pp(cand_st) and _st_matches_mula(cand_st, mula_1945, base_dir=base_dir):
        st_div = (
          f'<div class="js_include" includetitle="false" newlevelforh1="4" unfilled url="{cand_st}">\n'
          f"</div>"
        )
        rebuilt_sections.append(_insert_into_sarvash_tiikaah(sec, st_div, position="end"))
        stats.st_includes_added += 1
        needs_prefill = True
        modified = True
        continue

      # Priority 2a (A3): Static VP whose canonical host keeps `पद-पाठः` inline
      host_pp = vp_to_host_pp.get(vp_url)
      if host_pp is not None:
        pp_html, is_auth = host_pp
        if not is_auth:
          pp_html = _sync_pp_block_summary_and_repair(pp_html, counter=counter, lex=lex)
          stats.host_mech_pp_copied += 1
        else:
          stats.host_auth_pp_copied += 1
        rebuilt_sections.append(_insert_into_sarvash_tiikaah(sec, pp_html, position="before_st_include"))
        modified = True
        continue

    # Priority 1b / 2b (B1 / B3): Inline `sarva-prastutiH` reuse via `detailsPattern`
    if sp_spans and not st_spans:
      src_url, dp = sp_spans[0][3], sp_spans[0][4]
      src_fp = url_to_vishvasa_path(src_url, base_dir=base_dir)
      if src_fp:
        if src_fp not in src_cache:
          src_cache[src_fp] = open(src_fp, encoding="utf-8", errors="ignore").read()
        src_txt = src_cache[src_fp]
        blks = details_common.parse_details(src_txt, skip_js_includes=True, recursive=False, require_summary=True)
        dp_re = re.compile(dp) if dp else None
        matched_i = next((bi for bi, b in enumerate(blks) if dp_re and dp_re.search(b.title)), None)
        if matched_i is not None:
          blk = blks[matched_i]
          if matched_i + 1 < len(blks) and blks[matched_i + 1].title == "सर्वाष् टीकाः":
            win = src_txt[blk.end : blks[matched_i + 1].end]
          else:
            win = src_txt[blk.end : (blks[matched_i + 1].start if matched_i + 1 < len(blks) else len(src_txt))]

          # B1: Sibling static `sarvASh_TIkAH` js_include with PP
          sib_sts = [u2 for _, _, _, u2, _ in find_js_include_spans(win) if "/sarvASh_TIkAH/" in u2]
          if sib_sts and _has_st_pp(sib_sts[0]) and _st_matches_mula(sib_sts[0], mula_1945, base_dir=base_dir):
            st_div = (
              f'<div class="js_include" includetitle="false" newlevelforh1="4" unfilled url="{sib_sts[0]}">\n'
              f"</div>"
            )
            rebuilt_sections.append(_insert_into_sarvash_tiikaah(sec, st_div, position="end"))
            stats.st_includes_added += 1
            needs_prefill = True
            modified = True
            continue

          # B3: Inline `पद-पाठः` inside source's sibling `सर्वाष् टीकाः`
          extracted = _extract_best_pp_from_window(win)
          if extracted is not None:
            pp_html, is_auth = extracted
            if not is_auth:
              pp_html = _sync_pp_block_summary_and_repair(pp_html, counter=counter, lex=lex)
              stats.host_mech_pp_copied += 1
            else:
              stats.host_auth_pp_copied += 1
            rebuilt_sections.append(_insert_into_sarvash_tiikaah(sec, pp_html, position="before_st_include"))
            modified = True
            continue

    # Priority 3 (C / B4 / A4): Generate clean mechanical `पद-पाठः (यान्त्रिकः...)` from prefilled VP (or 1945 mūla)
    vp_us = ""
    if vp_spans:
      vp_s, vp_e = vp_spans[0][0], vp_spans[0][1]
      vp_us = _clean_prefilled_vp_for_padapatha(sec[vp_s:vp_e])
    elif sp_spans:
      sp_s, sp_e = sp_spans[0][0], sp_spans[0][1]
      vp_us = _clean_prefilled_vp_for_padapatha(sec[sp_s:sp_e])
    if not vp_us or not _US_ACCENT_RE.search(vp_us):
      vp_us = normalize_vaikhaanasa_for_us(mula_1945) if mula_1945 else vp_us

    if vp_us:
      res_pp = build_vaikhaanasa_padapatha(
        vp_us,
        mula_1945,
        lex,
        counter,
        ref_index,
        is_korvai=False,
      )
      if res_pp.pp_lines:
        raw_pp = f"<details><summary>{res_pp.pp_summary}</summary>\n\n" + "\n".join(res_pp.pp_lines) + "\n</details>"
        clean_pp = _sync_pp_block_summary_and_repair(raw_pp, counter=counter, lex=lex)
        rebuilt_sections.append(_insert_into_sarvash_tiikaah(sec, clean_pp, position="before_st_include"))
        stats.fallback_mech_pp_generated += 1
        modified = True
        continue

    stats.still_missing.append((file_path, hdr))
    rebuilt_sections.append(sec)

  if not modified:
    return False

  new_txt = preamble + "".join(rebuilt_sections)
  if needs_prefill:
    new_txt, _ = include.surgical_prefill_content(new_txt, container_file_path=file_path)

  # Post-check: ensure every non-korvai section in the resulting file has padapāṭha
  _, final_secs = split_top_level_sections(new_txt)
  for sec in final_secs:
    hdr = sec.splitlines()[0].strip()
    if hdr != "## कोर्वै" and not PADAPATHA_SUMMARY_RE.search(sec):
      stats.still_missing.append((file_path, hdr))

  if not dry_run:
    with open(file_path, "w", encoding="utf-8") as fh:
      fh.write(new_txt)
  stats.files_modified += 1
  return True


def repair_tree_padapatha_coverage(
  sarva_dir: str = DEFAULT_SARVA_DIR,
  *,
  base_dir: str = HUGO_BASE_DIR,
  upgrade_missed_exact_reuses: bool = True,
  exact_upgrade_min_score: float = 0.95,
  use_ref_index: bool = True,
  dry_run: bool = False,
) -> CoverageRepairStats:
  """Audit and repair padapāṭha coverage across all Markdown files under `sarva_dir`."""
  t0 = time.time()
  counter = VedicCorpusCounter.load_or_build()
  lex = UnifiedVedicLexicon.load_or_build(include_sb_m=True)
  ref_index = VedicReferenceIndex.load_or_build() if use_ref_index else None
  canon_index = CanonicalMantraIndex.load_or_build() if upgrade_missed_exact_reuses else None
  vp_to_st = build_vishvasa_vp_to_st_map(base_dir=base_dir)
  vp_to_host_pp = build_vishvasa_vp_to_host_inline_pp_map(base_dir=base_dir)
  print(
    f"Loaded resources in {time.time() - t0:.1f}s "
    f"(vp_to_st={len(vp_to_st)}, vp_to_host_pp={len(vp_to_host_pp)}, "
    f"canon={len(canon_index.entries) if canon_index else 0})",
    flush=True,
  )

  stats = CoverageRepairStats()
  src_cache: dict[str, str] = {}
  st_pp_cache: dict[str, bool] = {}

  md_files = sorted(
    fp
    for fp in glob.glob(os.path.join(sarva_dir, "**", "*.md"), recursive=True)
    if os.path.basename(fp) != "_index.md"
  )
  for fp in md_files:
    repair_file_padapatha_coverage(
      fp,
      vp_to_st=vp_to_st,
      vp_to_host_pp=vp_to_host_pp,
      canon_index=canon_index,
      lex=lex,
      counter=counter,
      ref_index=ref_index,
      src_cache=src_cache,
      st_pp_cache=st_pp_cache,
      stats=stats,
      base_dir=base_dir,
      upgrade_missed_exact_reuses=upgrade_missed_exact_reuses,
      exact_upgrade_min_score=exact_upgrade_min_score,
      dry_run=dry_run,
    )
  return stats


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(description="Audit and repair padapāṭha coverage in Vaikhānasa sarva-prastutiH.")
  parser.add_argument("--sarva-dir", default=DEFAULT_SARVA_DIR)
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--no-upgrade", action="store_true", help="Skip upgrading missed exact static-pair reuses.")
  parser.add_argument("--no-ref-index", action="store_true")
  args = parser.parse_args(argv)

  t0 = time.time()
  stats = repair_tree_padapatha_coverage(
    sarva_dir=args.sarva_dir,
    upgrade_missed_exact_reuses=not args.no_upgrade,
    use_ref_index=not args.no_ref_index,
    dry_run=args.dry_run,
  )
  print(f"Done in {time.time() - t0:.1f}s: {stats}", flush=True)
  return 0 if not stats.still_missing else 1


if __name__ == "__main__":
  raise SystemExit(main())
