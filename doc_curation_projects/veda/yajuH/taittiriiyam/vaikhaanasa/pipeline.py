"""End-to-end Vaikhānasa Mantra-Saṁhitā (`प्रश्नाष्टकम्`) integration pipeline into `sarva-prastutiH/`."""

from __future__ import annotations

import argparse
import dataclasses
import difflib
import logging
import os
import re
import time
from typing import Sequence

from indic_transliteration.sanscript.schemes.brahmic import accent

from doc_curation.md.content_processor import include
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.sanskrit.accent import auditor, padapatha_fixer, reconciler, validator
from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter
from doc_curation.sanskrit.accent.shatapatha_solver import UnifiedVedicLexicon
from doc_curation_projects.veda.yajuH.ks_ms.reference_index import VedicReferenceIndex
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.canonical_matcher import (
  CanonicalMantraIndex,
  CanonicalMatchResult,
  group_clauses_into_complete_mantras,
  st_url_has_padapatha,
)
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.padapatha_builder import (
  build_vaikhaanasa_padapatha,
  format_vp_summary_with_vyat,
  normalize_vaikhaanasa_for_us,
)
from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.source_parser import (
  DEFAULT_RESNICK_DIR,
  DEFAULT_RESNICK_PDF,
  DEFAULT_SARVA_DIR,
  DEFAULT_TE1945_DIR,
  ResnickKhanda,
  ResnickMantra,
  TeAnuvaka,
  TeKhanda,
  align_resnick_to_te_khandas,
  align_te_stream_to_mantra_targets,
  is_litany_khanda,
  normalize_for_match,
  parse_resnick_part,
  parse_resnick_pdf_footnotes,
  parse_te1945_file,
  split_khanda_into_clauses,
  strip_frontmatter,
  to_deva_num,
)

logger = logging.getLogger(__name__)


def _first_words_label(text: str, max_words: int = 3) -> str:
  """Short clean Devanagari label (accent-stripped, ᳶ/ᳵ -> ः) for `##` / `विश्वास-प्रस्तुतिः - NN ...` titles."""
  s = accent.strip_accents(text).replace("ᳶ", "ः").replace("ᳵ", "ः")
  s = re.sub(r"\[\[[^|\]]*\|([^\]]*)\]\]", r"\1", s)
  s = re.sub(r"[।॥०-९0-9()\[\]{}<>*\"'`+.,:;?!—–-]+", " ", s)
  words = [w for w in s.split() if w and w not in ("ॐ", "ओं", "ओम्", "हरिः")]
  if not words:
    words = [w for w in s.split() if w]
  return " ".join(words[:max_words])[:42].strip()


def _format_resnick_block_body(
  mantras: Sequence[ResnickMantra],
  *,
  include_ref_ids: bool = False,
) -> str:
  """Format one or more `ResnickMantra`s into clean Markdown body + clean English notes."""
  text_lines: list[str] = []
  notes: list[str] = []
  seen_fn: set[int] = set()
  for m in mantras:
    prefix = f"**{m.ref_id}** " if include_ref_ids else ""
    body_lines = [ln.strip() for ln in m.text.splitlines() if ln.strip()]
    if body_lines:
      first = prefix + body_lines[0]
      if len(body_lines) == 1:
        text_lines.append(first + "  ")
      else:
        text_lines.append(first + "  ")
        for bl in body_lines[1:]:
          text_lines.append(bl + "  ")
    for fn_num, fn_txt in m.footnotes:
      if fn_num not in seen_fn and fn_txt:
        seen_fn.add(fn_num)
        notes.append(f"- *Resnick n.{fn_num}:* {fn_txt}")
  if text_lines:
    text_lines[-1] = text_lines[-1].rstrip()
  out = "\n".join(text_lines)
  if notes:
    out += "\n\n" + "\n".join(notes)
  return out.strip()


def _format_mantra_lines_for_display(text: str, *, is_litany: bool = False) -> str:
  """Add clean Markdown line breaks (`  \\n`) at sentence/oblation boundaries without changing syllables."""
  s = text.strip()
  if "\n" in s:
    return s
  if is_litany:
    # Put each `।`-separated oblation on its own line
    parts = re.split(r"([।॥]+(?:\s*[०-९0-9]+\s*॥)?)", s)
    lines: list[str] = []
    i = 0
    while i < len(parts):
      seg = parts[i].strip()
      punc = parts[i + 1].strip() if i + 1 < len(parts) else ""
      if seg:
        lines.append(f"{seg} {punc}".strip() if punc else seg)
      i += 2
    if len(lines) > 1:
      return "  \n".join(lines)
  else:
    # Put a line break after `।` when a verse has two halves
    if s.count("।") in (1, 2) and len(s) > 45:
      parts = re.split(r"(।)", s)
      lines = []
      i = 0
      while i < len(parts):
        seg = parts[i].strip()
        punc = parts[i + 1] if i + 1 < len(parts) else ""
        if seg:
          lines.append(f"{seg} {punc}".strip() if punc else seg)
        i += 2
      if len(lines) > 1:
        return "  \n".join(lines)
  return s


def _split_te_khanda_to_units(
  tk: TeKhanda,
  res_khandas: Sequence[ResnickKhanda],
  canon_index: CanonicalMantraIndex | None = None,
) -> list[tuple[str, list[ResnickMantra], bool, CanonicalMatchResult | None]]:
  """Split one `TeKhanda` (+ aligned `ResnickKhanda`s) into complete mantra sense-units with canonical reuse matches.

  Returns `(mula_1945, resnick_mantras, is_litany, canonical_match_or_None)` tuples.
  """
  clauses = split_khanda_into_clauses(tk.text)
  if not clauses:
    return []

  all_res_mantras = [m for rk in res_khandas for m in rk.mantras]

  # Litany khandas (`X-ाय स्वाहा । Y-ाय स्वाहा । ...`): keep as 1 clean block with 1 oblation per line
  if is_litany_khanda(clauses):
    cm = canon_index.match_mantra(tk.text.strip()) if canon_index is not None else None
    return [(tk.text.strip(), all_res_mantras, True, cm)]

  # If Resnick has 2..15 individual mantras for this khanda, align te-1945 clauses onto Resnick's mantras!
  if 2 <= len(all_res_mantras) <= 15 and len(clauses) >= len(all_res_mantras):
    c_norms = [normalize_for_match(c) for c in clauses]
    r_norms = [normalize_for_match(m.text) for m in all_res_mantras]
    assigned_units: list[tuple[str, list[ResnickMantra], bool, CanonicalMatchResult | None]] = []
    ci = 0
    n_c = len(clauses)
    ok = True
    for ri, rm in enumerate(all_res_mantras):
      rn = r_norms[ri]
      if ci >= n_c:
        ok = False
        break
      remaining_res = len(all_res_mantras) - ri - 1
      max_take = max(1, (n_c - ci) - remaining_res)
      best_take = 1
      best_sc = -1.0
      acc = ""
      for take in range(1, min(max_take + 1, 7)):
        acc += c_norms[ci + take - 1]
        sc = difflib.SequenceMatcher(None, acc, rn, autojunk=False).ratio()
        if sc > best_sc:
          best_sc = sc
          best_take = take
        if len(acc) > len(rn) * 1.45 + 15:
          break
      if best_sc < 0.48:
        ok = False
        break
      chunk_text = " ".join(clauses[ci : ci + best_take]).strip()
      cm = canon_index.match_mantra(chunk_text) if canon_index is not None else None
      assigned_units.append((chunk_text, [rm], False, cm))
      ci += best_take

    if ok and ci == n_c and len(assigned_units) == len(all_res_mantras):
      return assigned_units
    if ok and ci < n_c and assigned_units:
      last_txt, last_res, last_lit, _ = assigned_units[-1]
      extra = " ".join(clauses[ci:]).strip()
      merged = f"{last_txt} {extra}".strip()
      cm = canon_index.match_mantra(merged) if canon_index is not None else None
      assigned_units[-1] = (merged, last_res, last_lit, cm)
      return assigned_units

  # Single Resnick mantra for the whole khanda: check if whole khanda matches canonical, else group if multi-Rk
  if all_res_mantras and len(all_res_mantras) == 1:
    whole_txt = tk.text.strip()
    cm_whole = canon_index.match_mantra(whole_txt) if canon_index is not None else None
    return [(whole_txt, all_res_mantras, False, cm_whole)]

  # Group clauses into complete Ṛks / Yajus using CanonicalMantraIndex + Vedic meter pairing!
  grouped = group_clauses_into_complete_mantras(clauses, canon_index)

  if not all_res_mantras:
    return [(txt, [], False, cm) for txt, cm in grouped]

  # Attach any remaining Resnick mantras cleanly to their best matching grouped unit so none are ever dropped
  g_norms = [normalize_for_match(txt) for txt, _ in grouped]
  res_buckets: list[list[ResnickMantra]] = [[] for _ in grouped]
  for rm in all_res_mantras:
    rn = normalize_for_match(rm.text)
    best_gi = 0
    best_sc = -1.0
    for gi, gn in enumerate(g_norms):
      sc = difflib.SequenceMatcher(None, rn[:220], gn[:260], autojunk=False).ratio()
      if sc > best_sc:
        best_sc = sc
        best_gi = gi
    res_buckets[best_gi].append(rm)
  return [(txt, res_buckets[gi], False, cm) for gi, (txt, cm) in enumerate(grouped)]


def _postprocess_markdown(
  md_text: str,
  *,
  counter: VedicCorpusCounter,
  lex: UnifiedVedicLexicon,
) -> str:
  """Run deterministic `padapatha_fixer` + `reconciler` fixed-point pass on rendered Markdown."""
  # 1. Repair padapāṭha bullets (counts, Panini abbrev, sandhi leaks, unlicensed anudāttas, non-initial vocatives)
  repaired, _ = padapatha_fixer.repair_padapatha_document(
    md_text,
    counter=counter,
    lexicon=lex,
    corpus_tag="",
    fix_non_initial_vocatives=True,
  )
  # 2. Reconcile VP [[OLD|NEW]] spans and sync both VP & PP summary counts to fixed point
  reconciled, _ = reconciler.reconcile_and_sync_markdown_blocks(repaired)
  return reconciled


def integrate_prashna7(
  *,
  lex: UnifiedVedicLexicon,
  counter: VedicCorpusCounter,
  ref_index: VedicReferenceIndex | None = None,
  fn_map: dict[int, str] | None = None,
  sarva_dir: str = DEFAULT_SARVA_DIR,
  te_dir: str = DEFAULT_TE1945_DIR,
  resnick_dir: str = DEFAULT_RESNICK_DIR,
  dry_run: bool = False,
) -> dict[str, object]:
  """Integrate `te-1945/7/{1,2}` & `resnick/7/{1,2}` + `पद-पाठः (यान्त्रिकः)` into existing `07_pAramAtmikopaniShat/`."""
  fn_map = fn_map if fn_map is not None else parse_resnick_pdf_footnotes()
  _, an71 = parse_te1945_file("7/1.md", te_dir=te_dir, is_paramatmika=True)
  _, an72 = parse_te1945_file("7/2.md", te_dir=te_dir, is_paramatmika=True)
  full71 = "\n".join(k.text for a in an71 for k in (a.khandas + ([a.korvai] if a.korvai else [])))
  full72 = "\n".join(k.text for a in an72 for k in (a.khandas + ([a.korvai] if a.korvai else [])))

  res71_all = [m for rk in parse_resnick_part("7/1", resnick_dir=resnick_dir, fn_map=fn_map) for m in (rk.mantras + rk.korvais)]
  res72_all = [m for rk in parse_resnick_part("7/2", resnick_dir=resnick_dir, fn_map=fn_map) for m in (rk.mantras + rk.korvais)]

  p7_dir = os.path.join(sarva_dir, "07_pAramAtmikopaniShat")

  # Collect ordered mantra slots across all 11 files (116 mantras + 1 closing śloka at end of 11.md)
  file_texts: dict[int, str] = {}
  slot_targets: list[tuple[int, int, str]] = []  # (anuvaka, local_idx, target_text)

  for an in range(1, 12):
    fp = os.path.join(p7_dir, f"{an:02d}.md")
    txt = open(fp, encoding="utf-8").read()
    file_texts[an] = txt
    # Find every top-level cluster: either VP + सर्वाष् टीकाः, OR 3.7 हयग्रीव (missing VP)
    top_blocks = details_common.parse_details(txt, skip_js_includes=True, recursive=False, require_summary=True)
    # Pair VP + ST (note 3.7 has a standalone ST without a preceding VP!)
    local_i = 0
    bi = 0
    while bi < len(top_blocks):
      blk = top_blocks[bi]
      if blk.title.startswith("विश्वास-प्रस्तुतिः"):
        vp_body = blk.body.strip()
        slot_targets.append((an, local_i, vp_body))
        local_i += 1
        if bi + 1 < len(top_blocks) and top_blocks[bi + 1].title == "सर्वाष् टीकाः":
          bi += 2
        else:
          bi += 1
      elif blk.title == "सर्वाष् टीकाः":
        # Missing VP (like 3.7 हयग्रीव)! Extract inner `मूलम् - श्रीनिवास-यज्वा` as target
        inners = details_common.parse_details(blk.body, skip_js_includes=True, recursive=False, require_summary=True)
        mula_fallback = inners[0].body.strip() if inners else ""
        slot_targets.append((an, local_i, mula_fallback))
        local_i += 1
        bi += 1
      else:
        bi += 1

  # Last slot in 11.md is closing verse (`ॐ वैखानसायाच्युत...`), not in 1945/Resnick's 116 mantras
  mantra_targets = [t for _, _, t in slot_targets[:-1]]
  assert len(mantra_targets) == 116, f"Expected 116 Praśna 7 mantras, got {len(mantra_targets)}"
  assert len(res71_all) == 116 and len(res72_all) == 116

  al71 = align_te_stream_to_mantra_targets(full71, mantra_targets)
  al72 = align_te_stream_to_mantra_targets(full72, mantra_targets)

  # Map (an, local_i) -> global index
  slot_to_gidx = {(an, li): gi for gi, (an, li, _) in enumerate(slot_targets[:-1])}

  stats = {"files": 0, "mantras": 0, "vyat": 0, "padas": 0, "low_align": []}

  for an in range(1, 12):
    fp = os.path.join(p7_dir, f"{an:02d}.md")
    txt = file_texts[an]
    top_blocks = details_common.parse_details(txt, skip_js_includes=True, recursive=False, require_summary=True)

    # Rebuild file preserving everything outside modified VP & ST blocks verbatim
    out_parts: list[str] = []
    cursor = 0
    local_i = 0
    bi = 0
    while bi < len(top_blocks):
      blk = top_blocks[bi]
      if blk.title.startswith("विश्वास-प्रस्तुतिः"):
        vp_blk = blk
        st_blk = top_blocks[bi + 1] if (bi + 1 < len(top_blocks) and top_blocks[bi + 1].title == "सर्वाष् टीकाः") else None
        gi = slot_to_gidx.get((an, local_i))
        local_i += 1
        bi += 2 if st_blk is not None else 1

        if gi is None:
          # Closing verse of 11.md — still generate padapāṭha cleanly if no padapāṭha yet
          out_parts.append(txt[cursor : vp_blk.start])
          res_pp = build_vaikhaanasa_padapatha(
            vp_blk.body.strip(),
            "",
            lex,
            counter,
            ref_index,
            is_korvai=False,
          )
          new_vp_sum = format_vp_summary_with_vyat(
            vp_blk.title, res_pp.n_vyat, res_pp.n_padas, is_yantra_svara=res_pp.is_yantra_svara
          )
          out_parts.append(f"<details open><summary>{new_vp_sum}</summary>\n\n{res_pp.vp_body}\n</details>")
          if st_blk is not None:
            between = txt[vp_blk.end : st_blk.start]
            out_parts.append(between)
            new_st = _inject_into_prashna7_st(
              st_blk.body,
              te71="",
              te72="",
              res71=None,
              res72=None,
              pp_summary=res_pp.pp_summary,
              pp_lines=res_pp.pp_lines,
            )
            out_parts.append(f"<details><summary>सर्वाष् टीकाः</summary>\n\n{new_st}\n</details>")
            cursor = st_blk.end
          else:
            cursor = vp_blk.end
          continue

        t71, s71 = al71[gi]
        t72, s72 = al72[gi]
        if s71 < 0.65 or s72 < 0.65:
          stats["low_align"].append((f"{an:02d}.{local_i}", round(s71, 2), round(s72, 2)))
        r71 = res71_all[gi]
        r72 = res72_all[gi]
        is_korv = r71.is_korvai or r72.is_korvai

        # Strip existing [[OLD|NEW]] before recomputing cleanly (idempotent!)
        vp_clean = re.sub(r"\[\[([^|\]]*)\|[^\]]*\]\]", r"\1", vp_blk.body.strip())
        # Fix ASCII colon `:` misused for Devanagari visarga `ः` in pre-existing 07 files (e.g. `वि᳓ष्णो:`)
        vp_clean = re.sub(r"(?<=[\u0900-\u097f\u1cd0-\u1cff]):", "ः", vp_clean)
        # Get existing मूलम् text if present
        mula_src = ""
        if st_blk is not None:
          for ib in details_common.parse_details(st_blk.body, skip_js_includes=True, recursive=False, require_summary=True):
            if ib.title == "मूलम्":
              mula_src = ib.body.strip()
              break

        if is_korv:
          # Korvais are truncated catchword summaries (e.g. `यिष्यसि स्वाहा`) — keep VP & mūla blocks cleanly without padapāṭha!
          new_vp_sum = format_vp_summary_with_vyat(vp_blk.title, 0, 0, is_yantra_svara=False)
          out_parts.append(txt[cursor : vp_blk.start])
          out_parts.append(f"<details open><summary>{new_vp_sum}</summary>\n\n{vp_clean}\n</details>")
          if st_blk is not None:
            out_parts.append(txt[vp_blk.end : st_blk.start])
            new_st = _inject_into_prashna7_st(
              st_blk.body,
              te71=t71,
              te72=t72,
              res71=r71,
              res72=r72,
              pp_summary="",
              pp_lines=[],
            )
            out_parts.append(f"<details><summary>सर्वाष् टीकाः</summary>\n\n{new_st}\n</details>")
            cursor = st_blk.end
          else:
            cursor = vp_blk.end
          continue

        res_pp = build_vaikhaanasa_padapatha(
          vp_clean,
          mula_src or t72 or t71,
          lex,
          counter,
          ref_index,
          is_korvai=False,
        )
        stats["mantras"] += 1
        stats["vyat"] += res_pp.n_vyat
        stats["padas"] += res_pp.n_padas

        new_vp_sum = format_vp_summary_with_vyat(
          vp_blk.title, res_pp.n_vyat, res_pp.n_padas, is_yantra_svara=res_pp.is_yantra_svara
        )
        out_parts.append(txt[cursor : vp_blk.start])
        out_parts.append(f"<details open><summary>{new_vp_sum}</summary>\n\n{res_pp.vp_body}\n</details>")
        if st_blk is not None:
          out_parts.append(txt[vp_blk.end : st_blk.start])
          new_st = _inject_into_prashna7_st(
            st_blk.body,
            te71=t71,
            te72=t72,
            res71=r71,
            res72=r72,
            pp_summary=res_pp.pp_summary,
            pp_lines=res_pp.pp_lines,
          )
          out_parts.append(f"<details><summary>सर्वाष् टीकाः</summary>\n\n{new_st}\n</details>")
          cursor = st_blk.end
        else:
          cursor = vp_blk.end

      elif blk.title == "सर्वाष् टीकाः":
        # Missing VP (3.7 हयग्रीव!) — create VP from te-1945/7/2 (`श्रीनिवासः`) + interleave everything!
        st_blk = blk
        gi = slot_to_gidx.get((an, local_i))
        local_i += 1
        bi += 1
        if gi is None:
          continue
        t71, s71 = al71[gi]
        t72, s72 = al72[gi]
        r71 = res71_all[gi]
        r72 = res72_all[gi]
        vp_us = normalize_vaikhaanasa_for_us(t72 or t71)
        res_pp = build_vaikhaanasa_padapatha(
          vp_us,
          t72 or t71,
          lex,
          counter,
          ref_index,
          is_korvai=False,
        )
        stats["mantras"] += 1
        stats["vyat"] += res_pp.n_vyat
        stats["padas"] += res_pp.n_padas
        new_vp_sum = format_vp_summary_with_vyat(
          "विश्वास-प्रस्तुतिः", res_pp.n_vyat, res_pp.n_padas, is_yantra_svara=res_pp.is_yantra_svara
        )
        out_parts.append(txt[cursor : st_blk.start])
        out_parts.append(f"<details open><summary>{new_vp_sum}</summary>\n\n{res_pp.vp_body}\n</details>\n\n")
        new_st = _inject_into_prashna7_st(
          st_blk.body,
          te71=t71,
          te72=t72,
          res71=r71,
          res72=r72,
          pp_summary=res_pp.pp_summary,
          pp_lines=res_pp.pp_lines,
        )
        out_parts.append(f"<details><summary>सर्वाष् टीकाः</summary>\n\n{new_st}\n</details>")
        cursor = st_blk.end
      else:
        bi += 1

    out_parts.append(txt[cursor:])
    new_md = "".join(out_parts)
    new_md = _postprocess_markdown(new_md, counter=counter, lex=lex)
    if not dry_run:
      with open(fp, "w", encoding="utf-8") as fh:
        fh.write(new_md)
    stats["files"] += 1

  return stats


def _inject_into_prashna7_st(
  st_body: str,
  *,
  te71: str,
  te72: str,
  res71: ResnickMantra | None,
  res72: ResnickMantra | None,
  pp_summary: str,
  pp_lines: Sequence[str],
) -> str:
  """Idempotently place `मूलम् - १९४५`, `मूलम् - Resnick`, and `पद-पाठः (यान्त्रिकः)` inside `सर्वाष् टीकाः` above `श्रीनिवास-यज्वा`."""
  inners = details_common.parse_details(st_body, skip_js_includes=True, recursive=False, require_summary=True)
  # Filter out any previously injected blocks (idempotent reruns!)
  drop_prefixes = (
    "मूलम् - १९४५",
    "मूलम् - Resnick",
    "पद-पाठः (यान्त्रिकः",
  )
  kept = [b for b in inners if not b.title.startswith(drop_prefixes)]

  mula_blocks = [b for b in kept if b.title.startswith("मूलम्")]
  other_blocks = [b for b in kept if not b.title.startswith("मूलम्")]

  rendered: list[str] = []
  for b in mula_blocks:
    rendered.append(f"<details><summary>{b.title}</summary>\n\n{b.body.strip()}\n</details>")

  if te72:
    rendered.append(f"<details><summary>मूलम् - १९४५ (श्रीनिवास-दीक्षितीयम्)</summary>\n\n{te72.strip()}\n</details>")
  if te71:
    rendered.append(f"<details><summary>मूलम् - १९४५ (भास्करीयम्)</summary>\n\n{te71.strip()}\n</details>")
  if res72 is not None:
    r72_body = _format_resnick_block_body([res72])
    rendered.append(f"<details><summary>मूलम् - Resnick (श्रीनिवास-दीक्षितीयम्)</summary>\n\n{r72_body}\n</details>")
  if res71 is not None:
    r71_body = _format_resnick_block_body([res71])
    rendered.append(f"<details><summary>मूलम् - Resnick (भास्करीयम्)</summary>\n\n{r71_body}\n</details>")
  if pp_lines:
    pp_body = "\n".join(pp_lines)
    rendered.append(f"<details><summary>{pp_summary}</summary>\n\n{pp_body}\n</details>")

  for b in other_blocks:
    rendered.append(f"<details><summary>{b.title}</summary>\n\n{b.body.strip()}\n</details>")

  return "\n\n".join(rendered)


def _render_anuvaka_file(
  title: str,
  anuvaka: TeAnuvaka,
  aligned_khandas: Sequence[tuple[TeKhanda, list[ResnickKhanda], float]],
  *,
  lex: UnifiedVedicLexicon,
  counter: VedicCorpusCounter,
  ref_index: VedicReferenceIndex | None,
  canon_index: CanonicalMantraIndex | None = None,
  out_file_path: str = "",
  header_note: str = "",
) -> tuple[str, dict[str, int]]:
  """Render one complete Anuvāka Markdown file, reusing existing canonical Vedic mantras via `js_include`."""
  parts: list[str] = [f'+++\ntitle = "{title}"\n+++\n']
  if header_note:
    parts.append(f"<details><summary>परिचयः</summary>\n\n{header_note}\n</details>\n")

  st = {"units": 0, "reused": 0, "variant_ref": 0, "vyat": 0, "padas": 0, "sandhi_fail": 0}
  unit_idx = 0

  for tk, res_khandas, _ in aligned_khandas:
    units = _split_te_khanda_to_units(tk, res_khandas, canon_index=canon_index)
    for mula_1945, res_mantras, is_lit, cm in units:
      unit_idx += 1
      mula_disp = _format_mantra_lines_for_display(mula_1945, is_litany=is_lit)
      u_deva = to_deva_num(unit_idx, 2)
      snippet = _first_words_label(mula_disp)
      heading = f"## {u_deva} {snippet}".strip()
      vp_base = f"विश्वास-प्रस्तुतिः - {u_deva} {snippet}".strip()
      st["units"] += 1

      # Case 1: Exact canonical Vedic mantra match -> REUSE via js_include (do NOT repeat!)
      if cm is not None and cm.is_exact:
        st["reused"] += 1
        ent = cm.entry
        if ent.is_static_pair:
          vp_block = (
            f'<div class="js_include" newlevelforh1="3" title="{vp_base}" unfilled url="{ent.vp_url}">\n'
            f"</div>"
          )
        else:
          vp_block = (
            f'<div class="js_include" includetitle="false" newlevelforh1="3" unfilled '
            f'detailsPattern="{ent.details_pattern}" url="{ent.vp_url}">\n'
            f"</div>"
          )

        st_blocks: list[str] = [
          f"<details><summary>मूलम् - १९४५</summary>\n\n{mula_disp}\n</details>"
        ]
        if res_mantras:
          res_body = _format_resnick_block_body(res_mantras, include_ref_ids=(len(res_mantras) > 1))
          if res_body:
            st_blocks.append(f"<details><summary>मूलम् - Resnick</summary>\n\n{res_body}\n</details>")
        # Ensure 100% padapāṭha coverage: if canonical ST is absent or lacks `<summary>पद-?पाठः`,
        # generate a local mechanical padapāṭha right below `मूलम्` (above any ST include).
        if not (ent.st_url and st_url_has_padapatha(ent.st_url)):
          vp_us = normalize_vaikhaanasa_for_us(mula_disp)
          res_pp_fb = build_vaikhaanasa_padapatha(
            vp_us,
            mula_1945,
            lex,
            counter,
            ref_index,
            is_litany=is_lit,
            is_korvai=False,
          )
          if res_pp_fb.pp_lines:
            st_blocks.append(
              f"<details><summary>{res_pp_fb.pp_summary}</summary>\n\n"
              + "\n".join(res_pp_fb.pp_lines)
              + "\n</details>"
            )
        if ent.st_url:
          st_blocks.append(
            f'<div class="js_include" includetitle="false" newlevelforh1="4" unfilled url="{ent.st_url}">\n'
            f"</div>"
          )

        block_md = (
          f"{heading}\n\n"
          f"{vp_block}\n\n"
          f"<details><summary>सर्वाष् टीकाः</summary>\n\n"
          + "\n\n".join(st_blocks)
          + "\n</details>\n"
        )
        parts.append(block_md)
        continue

      # Case 2 & 3: Local Vaikhānasa mantra (or minor pāṭha-bheda / `स्वाहा`-suffixed Ṛk)
      vp_us = normalize_vaikhaanasa_for_us(mula_disp)
      res_pp = build_vaikhaanasa_padapatha(
        vp_us,
        mula_1945,
        lex,
        counter,
        ref_index,
        is_litany=is_lit,
        is_korvai=False,
      )
      st["vyat"] += res_pp.n_vyat
      st["padas"] += res_pp.n_padas
      if not res_pp.sandhi_ok:
        st["sandhi_fail"] += 1

      vp_sum = format_vp_summary_with_vyat(
        vp_base, res_pp.n_vyat, res_pp.n_padas, is_yantra_svara=res_pp.is_yantra_svara
      )

      st_blocks = [
        f"<details><summary>मूलम् - १९४५</summary>\n\n{mula_disp}\n</details>"
      ]
      if res_mantras:
        res_body = _format_resnick_block_body(res_mantras, include_ref_ids=(len(res_mantras) > 1))
        if res_body:
          st_blocks.append(f"<details><summary>मूलम् - Resnick</summary>\n\n{res_body}\n</details>")
        seen_c: set[tuple[str, str]] = set()
        for rm in res_mantras:
          for ct, cb in rm.extra_commentaries:
            if (ct, cb) not in seen_c and cb:
              seen_c.add((ct, cb))
              st_blocks.append(f"<details><summary>{ct}</summary>\n\n{cb}\n</details>")
      if res_pp.pp_lines:
        pp_body = "\n".join(res_pp.pp_lines)
        st_blocks.append(f"<details><summary>{res_pp.pp_summary}</summary>\n\n{pp_body}\n</details>")
      if cm is not None and cm.entry.st_url:
        st["variant_ref"] += 1
        st_blocks.append(
          f'<div class="js_include collapsed" newlevelforh1="4" title="समान-मन्त्र-टीकाः ({cm.entry.source_tag})" unfilled url="{cm.entry.st_url}">\n'
          f"</div>"
        )

      block_md = (
        f"{heading}\n\n"
        f"<details open><summary>{vp_sum}</summary>\n\n{res_pp.vp_body}\n</details>\n\n"
        f"<details><summary>सर्वाष् टीकाः</summary>\n\n"
        + "\n\n".join(st_blocks)
        + "\n</details>\n"
      )
      parts.append(block_md)

  # Append korvai cleanly at end of anuvāka if present
  if anuvaka.korvai is not None:
    kv_mula = anuvaka.korvai.text.strip()
    kv_us = normalize_vaikhaanasa_for_us(kv_mula)
    res_korvais = [m for _, rks, _ in aligned_khandas for rk in rks for m in rk.korvais]
    kv_st = [f"<details><summary>मूलम् - १९४५</summary>\n\n{kv_mula}\n</details>"]
    if res_korvais:
      rb = _format_resnick_block_body(res_korvais)
      if rb:
        kv_st.append(f"<details><summary>मूलम् - Resnick</summary>\n\n{rb}\n</details>")
    parts.append(
      "## कोर्वै\n\n"
      f"<details open><summary>विश्वास-प्रस्तुतिः - कोर्वै</summary>\n\n{kv_us}\n</details>\n\n"
      "<details><summary>सर्वाष् टीकाः</summary>\n\n"
      + "\n\n".join(kv_st)
      + "\n</details>\n"
    )

  raw_md = "\n".join(parts)
  final_md = _postprocess_markdown(raw_md, counter=counter, lex=lex)
  # Prefill canonical `js_include` blocks AFTER local padapāṭha postprocessing so included files are never touched!
  if '<div class="js_include"' in final_md and out_file_path:
    final_md, _ = include.surgical_prefill_content(final_md, container_file_path=out_file_path)
  return final_md, st


def _write_index(dir_path: str, title: str, body: str = "") -> None:
  os.makedirs(dir_path, exist_ok=True)
  fp = os.path.join(dir_path, "_index.md")
  content = f'+++\ntitle = "{title}"\n+++\n'
  if body:
    content += f"\n{body.strip()}\n"
  with open(fp, "w", encoding="utf-8") as fh:
    fh.write(content)


# Specification of all Praśna parts (excluding Praśna 7 which uses `integrate_prashna7`)
@dataclasses.dataclass(frozen=True)
class PrashnaPartSpec:
  te_rel: str
  res_rel: str | None
  out_rel_dir: str  # relative to sarva-prastutiH/
  index_title: str
  single_file_name: str | None = None  # if set, write one file inside out_rel_dir instead of per-anuvāka files
  group_khandas_by: int = 0  # if > 0 (e.g. 10 for 5/2), group khandas into chunks of N per file


PRASHNA_PART_SPECS: tuple[PrashnaPartSpec, ...] = (
  PrashnaPartSpec("1.md", None, "01", "+०१ शारीरः प्रथमः प्रश्नः"),
  PrashnaPartSpec("2.md", None, "02", "+०२ शारीरो द्वितीयः प्रश्नः"),
  PrashnaPartSpec("3.md", None, "03", "+०३ शारीरस् तृतीयः प्रश्नः"),
  PrashnaPartSpec("4/1.md", None, "04", "+०४ शारीरश् चतुर्थः प्रश्नः", single_file_name="01_nibandhana-granthakArair-uddhRtAH.md"),
  PrashnaPartSpec("4/2.md", None, "04/02", "+०२ चतुर्थः प्रश्नः"),
  PrashnaPartSpec("5/1.md", "5/1", "05/01", "+०१ दैविकः पञ्चमः प्रश्नः (प्रथमः भागः)"),
  PrashnaPartSpec("5/2.md", "5/2", "05/02", "+०२ दैविकः पञ्चमः प्रश्नः (द्वितीयः भागः)", group_khandas_by=10),
  PrashnaPartSpec("6.md", "6/1", "06", "+०६ दैविकः षष्ठः प्रश्नः"),
  PrashnaPartSpec("8/1.md", "8/1", "08/01", "+०१ दैविकः अष्टमः प्रश्नः (प्रथमः भागः)"),
  PrashnaPartSpec("8/2.md", "8/2", "08", "+०८ दैविकः अष्टमः प्रश्नः", single_file_name="02_bhagavach-ChatAShTakam.md"),
  PrashnaPartSpec("8/3.md", "8/3", "08", "+०८ दैविकः अष्टमः प्रश्नः", single_file_name="03_shrI-shatAShTakam.md"),
  PrashnaPartSpec("8/4.md", "8/4", "08", "+०८ दैविकः अष्टमः प्रश्नः", single_file_name="04_mahI-shatAShTakam.md"),
  PrashnaPartSpec("8/5.md", None, "08", "+०८ दैविकः अष्टमः प्रश्नः", single_file_name="05_parishiShTa-mantrAH.md"),
)


def integrate_part(
  spec: PrashnaPartSpec,
  *,
  lex: UnifiedVedicLexicon,
  counter: VedicCorpusCounter,
  ref_index: VedicReferenceIndex | None,
  fn_map: dict[int, str],
  canon_index: CanonicalMantraIndex | None = None,
  sarva_dir: str = DEFAULT_SARVA_DIR,
  te_dir: str = DEFAULT_TE1945_DIR,
  resnick_dir: str = DEFAULT_RESNICK_DIR,
  dry_run: bool = False,
) -> dict[str, int]:
  """Build and write `sarva-prastutiH/` files for one `PrashnaPartSpec`."""
  hdr, anuvakas = parse_te1945_file(spec.te_rel, te_dir=te_dir)
  all_tk = [k for a in anuvakas for k in a.khandas]
  res_khandas = parse_resnick_part(spec.res_rel, resnick_dir=resnick_dir, fn_map=fn_map) if spec.res_rel else []
  aligned_all = align_resnick_to_te_khandas(all_tk, res_khandas)

  # Map TeKhanda id() -> aligned tuple
  aligned_by_id = {id(tk): tup for tk, tup in zip(all_tk, aligned_all)}

  out_dir = os.path.join(sarva_dir, spec.out_rel_dir)
  if not dry_run:
    os.makedirs(out_dir, exist_ok=True)
    # Write parent _index.md for nested dirs like 04/02, 05/01, 08/01
    parent_titles = {
      "04": "+०४ शारीरश् चतुर्थः प्रश्नः",
      "05": "+०५ दैविकः पञ्चमः प्रश्नः",
      "08": "+०८ दैविकः अष्टमः प्रश्नः",
    }
    top_part = spec.out_rel_dir.split("/")[0]
    if top_part in parent_titles:
      _write_index(os.path.join(sarva_dir, top_part), parent_titles[top_part])
    if spec.single_file_name is None:
      _write_index(out_dir, spec.index_title)

  totals = {"files": 0, "units": 0, "reused": 0, "variant_ref": 0, "vyat": 0, "padas": 0, "sandhi_fail": 0}

  if spec.single_file_name is not None:
    title_map = {
      "01_nibandhana-granthakArair-uddhRtAH.md": "०१ निबन्धनग्रन्थकारैर् उद्धृताः",
      "02_bhagavach-ChatAShTakam.md": "०२ भगवच्छताष्टकम्",
      "03_shrI-shatAShTakam.md": "०३ श्रीशताष्टकम्",
      "04_mahI-shatAShTakam.md": "०४ महीशताष्टकम्",
      "05_parishiShTa-mantrAH.md": "०५ परिशिष्टमन्त्राः",
    }
    last_korv = next((a.korvai for a in reversed(anuvakas) if a.korvai), None)
    combined_an = TeAnuvaka(anuvaka_num=1, heading_hint="1", khandas=all_tk, korvai=last_korv)
    out_fp = os.path.join(out_dir, spec.single_file_name)
    md_text, st = _render_anuvaka_file(
      title_map.get(spec.single_file_name, spec.single_file_name),
      combined_an,
      aligned_all,
      lex=lex,
      counter=counter,
      ref_index=ref_index,
      canon_index=canon_index,
      out_file_path=out_fp,
      header_note=hdr,
    )
    if not dry_run:
      with open(out_fp, "w", encoding="utf-8") as fh:
        fh.write(md_text)
    totals["files"] += 1
    for k in ("units", "reused", "variant_ref", "vyat", "padas", "sandhi_fail"):
      totals[k] += st[k]
    return totals

  if spec.group_khandas_by > 0:
    step = spec.group_khandas_by
    for gi in range(0, len(aligned_all), step):
      chunk = aligned_all[gi : gi + step]
      f_idx = gi // step + 1
      k_start = gi + 1
      k_end = gi + len(chunk)
      virtual_an = TeAnuvaka(anuvaka_num=f_idx, heading_hint=str(f_idx), khandas=[x[0] for x in chunk], korvai=None)
      title = f"{to_deva_num(f_idx, 2)} (खण्डाः {to_deva_num(k_start, 2)}–{to_deva_num(k_end, 2)})"
      out_fp = os.path.join(out_dir, f"{f_idx:02d}.md")
      md_text, st = _render_anuvaka_file(
        title,
        virtual_an,
        chunk,
        lex=lex,
        counter=counter,
        ref_index=ref_index,
        canon_index=canon_index,
        out_file_path=out_fp,
        header_note=hdr if f_idx == 1 else "",
      )
      if not dry_run:
        with open(out_fp, "w", encoding="utf-8") as fh:
          fh.write(md_text)
      totals["files"] += 1
      for k in ("units", "reused", "variant_ref", "vyat", "padas", "sandhi_fail"):
        totals[k] += st[k]
    return totals

  # Standard per-anuvāka files (`01.md`, `02.md`, ...)
  for an in anuvakas:
    an_aligned = [aligned_by_id[id(k)] for k in an.khandas]
    if not an_aligned and an.korvai is None:
      continue
    an_num = an.anuvaka_num
    first_snip = _first_words_label(an.khandas[0].text) if an.khandas else "कोर्वै"
    title = f"{to_deva_num(an_num, 2)} {first_snip}".strip()
    out_fp = os.path.join(out_dir, f"{an_num:02d}.md")
    md_text, st = _render_anuvaka_file(
      title,
      an,
      an_aligned,
      lex=lex,
      counter=counter,
      ref_index=ref_index,
      canon_index=canon_index,
      out_file_path=out_fp,
      header_note=hdr if an_num == 1 else "",
    )
    if not dry_run:
      with open(out_fp, "w", encoding="utf-8") as fh:
        fh.write(md_text)
    totals["files"] += 1
    for k in ("units", "reused", "variant_ref", "vyat", "padas", "sandhi_fail"):
      totals[k] += st[k]

  return totals


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(description="Integrate Vaikhānasa Mantra-Saṁhitā te-1945 & Resnick into sarva-prastutiH.")
  parser.add_argument("--parts", nargs="*", default=None, help="Filter parts (e.g. 7, 1.md, 5/1.md, all). Default: all.")
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--no-ref-index", action="store_true", help="Skip loading VedicReferenceIndex for fast dry testing.")
  parser.add_argument("--no-reuse", action="store_true", help="Disable canonical Vedic mantra js_include reuse.")
  args = parser.parse_args(argv)

  t0 = time.time()
  counter = VedicCorpusCounter.load_or_build()
  lex = UnifiedVedicLexicon.load_or_build(include_sb_m=True)
  ref_index = None if args.no_ref_index else VedicReferenceIndex.load_or_build()
  canon_index = None if args.no_reuse else CanonicalMantraIndex.load_or_build()
  fn_map = parse_resnick_pdf_footnotes()
  print(
    f"Loaded resources in {time.time()-t0:.1f}s (resnick_fns={len(fn_map)}, canon_mantras={len(canon_index.entries) if canon_index else 0})",
    flush=True,
  )

  wanted = set(args.parts) if args.parts else {"all"}
  if "all" in wanted or "7" in wanted or "07" in wanted:
    t1 = time.time()
    st7 = integrate_prashna7(lex=lex, counter=counter, ref_index=ref_index, fn_map=fn_map, dry_run=args.dry_run)
    print(f"Praśna 7 done in {time.time()-t1:.1f}s: {st7}", flush=True)

  for spec in PRASHNA_PART_SPECS:
    prashna_num = spec.te_rel.split("/")[0].replace(".md", "")
    if "all" in wanted or spec.te_rel in wanted or prashna_num in wanted or spec.out_rel_dir in wanted:
      t1 = time.time()
      st = integrate_part(
        spec,
        lex=lex,
        counter=counter,
        ref_index=ref_index,
        fn_map=fn_map,
        canon_index=canon_index,
        dry_run=args.dry_run,
      )
      print(f"Part {spec.te_rel:6s} -> {spec.out_rel_dir:12s} done in {time.time()-t1:.1f}s: {st}", flush=True)

  return 0


if __name__ == "__main__":
  raise SystemExit(main())
