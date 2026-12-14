"""Cross-recension viniyoga-guided splitting and Mahīdhara commentary interleaver.

Pure parsing, similarity, split-detection, alignment, and formatting logic
are ported to Rust (``doc_curation._core``). Local hyphenator rendering stays
as Python glue.
"""
from __future__ import annotations

import regex
from indic_transliteration.sanscript.schemes.brahmic import accent

from doc_curation import _core
from md_curation.content_processor.details import common as details_common
from .block_splitter import _ANNO_RE, _is_metrical_pair, _verse_chain_length, split_into_danda_segments
from .interleave_aligner import align_commentary_segments
from .interleave_helper import parse_markdown_clusters

_STRIP_TRAIL_NUM_RE = regex.compile(r"(?:॥\s*[०-९0-9()]+\s*॥?|\([०-९0-9]+\)|[०-९0-9]+)+\s*$")


def _norm_surface_with_map(raw: str) -> tuple[str, list[int]]:
  s, pos_map = _core.cr_norm_surface_with_map(raw)
  return s, list(pos_map)


def _clean_m_norm(text: str) -> str:
  return _core.cr_clean_m_norm(text or "")


def clean_mahidhara_raw(body: str) -> str:
  return _core.cr_clean_mahidhara_raw(body or "")


def parse_madhyandina_mahidhara_file(md_text: str) -> list[dict]:
  return list(_core.cr_parse_madhyandina_mahidhara_file(md_text or ""))


def _merge_orphan_ref_segments(segs: list[str]) -> list[str]:
  return list(_core.cr_merge_orphan_ref_segments(list(segs)))


def segment_mahidhara_commentary(mahidhara_text: str) -> list[dict]:
  return list(_core.cr_segment_mahidhara_commentary(mahidhara_text or ""))


def _word_boundary_norm_starts(raw: str, pos_map: list[int]) -> dict[int, int]:
  return dict(_core.cr_word_boundary_norm_starts(raw, list(pos_map)))


def find_viniyoga_split_offsets(mula_text: str, segmented_mah: list[dict]) -> list[tuple[int, int]]:
  return [tuple(x) for x in _core.cr_find_viniyoga_split_offsets(mula_text, list(segmented_mah))]


def _canonical_split_chunks(mula_text: str, raw_offsets: list[int]) -> list[str]:
  return list(_core.cr_canonical_split_chunks(mula_text, list(raw_offsets)))


def _render_vp_mula_pair(mula_part: str, *, clause_newlines: bool = True) -> tuple[str, str]:
  """Generate ``(vp, mula)`` bodies for a split Kāṇva mantra slice via the local hyphenator."""
  from doc_curation.sanskrit.hyphenator import hyphene

  mula_clean = regex.sub(r"[ \t]{2,}", " ", _ANNO_RE.sub("", mula_part)).strip()
  vp_txt = mula_part.strip()
  segs = split_into_danda_segments(vp_txt)
  is_verse = False
  if len(segs) >= 2 and any(s.strip().endswith("।") for s in segs[:-1]) and regex.search(r"॥[०-९0-9\s()]*\s*$", segs[-1].strip()):
    is_verse = _is_metrical_pair(segs[0], segs[1]) if len(segs) == 2 else _verse_chain_length(segs, 0) == len(segs)
  if regex.search(r"[\u0951\u0952]", vp_txt):
    vp_txt = accent.to_US_accents(vp_txt, pauses=r"[।॥,;]+")
  vp_txt = hyphene(vp_txt, clause_newlines=(clause_newlines and not is_verse))
  return vp_txt, mula_clean


def select_candidate_madhyandina_chapters(
  kanva_mulas: list[str],
  madhyandina_by_chapter: dict[int, list[dict]],
  fallback_num: int,
) -> list[int]:
  norms_by_ch = {
    int(mn): [e["mula_norm"] for e in entries]
    for mn, entries in madhyandina_by_chapter.items()
  }
  return list(_core.cr_select_candidate_madhyandina_chapters(list(kanva_mulas), norms_by_ch, fallback_num))


def _best_aligned_similarity(k_norm: str, m_norm: str) -> float:
  return _core.cr_best_aligned_similarity(k_norm, m_norm)


def _detect_split_offsets_for_block(
  mula_txt: str,
  cand_entries: list[dict],
  anchor_idx: int,
  *,
  min_similarity: float = 0.85,
) -> list[int]:
  return list(_core.cr_detect_split_offsets_for_block(mula_txt, list(cand_entries), anchor_idx, min_similarity))


def _find_best_cand_index(
  k_norm: str,
  cand_entries: list[dict],
  cursor: int,
  *,
  min_similarity: float = 0.85,
) -> tuple[int, float]:
  return tuple(_core.cr_find_best_cand_index(k_norm, list(cand_entries), cursor, min_similarity))


def _format_cluster(
  *,
  pre: str,
  avatarika: list[str],
  viniyoga: list[str],
  vp: str,
  mula: str,
  tika: list[str],
  post: str,
) -> str:
  return _core.cr_format_cluster(pre, list(avatarika), list(viniyoga), vp, mula, list(tika), post)


def _assign_matched_run(
  cand_entry: dict,
  refined: list[dict],
  run_indices: list[int],
  ava_by_k: dict[int, list[str]],
  vin_by_k: dict[int, list[str]],
  tik_by_k: dict[int, list[str]],
) -> None:
  segs = segment_mahidhara_commentary(cand_entry["mahidhara"])
  avas = [s["text"] for s in segs if s["role"] == "avatarika"]
  non_avas = [s for s in segs if s["role"] != "avatarika"]
  if avas:
    ava_by_k[run_indices[0]].extend(avas)
  if not non_avas:
    return
  if len(run_indices) == 1:
    k0 = run_indices[0]
    for s in non_avas:
      (vin_by_k if s["role"] == "viniyoga" else tik_by_k)[k0].append(s["text"])
    return
  run_mulas = [refined[idx]["mula"] for idx in run_indices]
  plan = align_commentary_segments(run_mulas, [s["text"] for s in non_avas], is_sarvash_tikah=False)
  assigned = {a["seg"]: a["core"] for a in plan["assignments"]}
  last_core = 0
  for s_idx, item in enumerate(non_avas):
    core_rel = assigned.get(s_idx, last_core)
    last_core = core_rel
    dest = vin_by_k if item["role"] == "viniyoga" else tik_by_k
    dest[run_indices[core_rel]].append(item["text"])


def _align_refined_blocks(refined: list[dict], cand_entries: list[dict], min_similarity: float) -> list[int | None]:
  return list(_core.cr_align_refined_blocks([cl["mula"] for cl in refined], list(cand_entries), min_similarity))


def apply_mahidhara_to_kanva_markdown(
  kanva_md: str,
  cand_entries: list[dict],
  *,
  min_similarity: float = 0.85,
  clause_newlines: bool = True,
) -> dict:
  """Split multi-viniyoga Kāṇva blocks and interleave Mahīdhara blocks for near-identical text."""
  preamble, clusters, postamble, mula_bodies = parse_markdown_clusters(kanva_md)
  if not clusters or not cand_entries:
    return {"markdown": kanva_md, "splits_added": 0, "matched_clusters": 0}

  refined: list[dict] = []
  splits_added = 0
  m_cursor = 0
  for cl, mu in zip(clusters, mula_bodies):
    k_norm = _clean_m_norm(_STRIP_TRAIL_NUM_RE.sub("", mu))
    best_i, best_s = _find_best_cand_index(k_norm, cand_entries, m_cursor, min_similarity=min_similarity)
    anchor_i = best_i if best_i >= 0 else min(m_cursor, len(cand_entries) - 1)
    split_offs = _detect_split_offsets_for_block(mu, cand_entries, anchor_i, min_similarity=min_similarity)
    chunks = _canonical_split_chunks(mu, split_offs) if split_offs else [mu]
    vp_blocks = details_common.parse_details(
      cl["vp"], title_pattern=r"विश्वास-प्रस्तुतिः.*", recursive=False
    )
    orig_vp = vp_blocks[0].body if vp_blocks else ""
    if len(chunks) > 1:
      splits_added += len(chunks) - 1
      for ci, ch in enumerate(chunks):
        vp_sub, mu_sub = _render_vp_mula_pair(ch, clause_newlines=clause_newlines)
        refined.append({
          "pre": cl["pre"] if ci == 0 else "",
          "vp": vp_sub,
          "mula": mu_sub,
          "post": cl["post"] if ci == len(chunks) - 1 else "",
        })
    else:
      refined.append({"pre": cl["pre"], "vp": orig_vp, "mula": mu.strip(), "post": cl["post"]})
    if best_i >= 0 and best_s >= min_similarity:
      m_cursor = best_i

  matches = _align_refined_blocks(refined, cand_entries, min_similarity)
  ava_by_k: dict[int, list[str]] = {i: [] for i in range(len(refined))}
  vin_by_k: dict[int, list[str]] = {i: [] for i in range(len(refined))}
  tik_by_k: dict[int, list[str]] = {i: [] for i in range(len(refined))}

  k_i, matched_clusters = 0, 0
  while k_i < len(refined):
    mi = matches[k_i]
    if mi is None:
      k_i += 1
      continue
    k_end = k_i
    while k_end + 1 < len(refined) and matches[k_end + 1] == mi:
      k_end += 1
    run_indices = list(range(k_i, k_end + 1))
    matched_clusters += len(run_indices)
    _assign_matched_run(cand_entries[mi], refined, run_indices, ava_by_k, vin_by_k, tik_by_k)
    k_i = k_end + 1

  rendered = [
    _format_cluster(
      pre=cl["pre"],
      avatarika=ava_by_k[idx],
      viniyoga=vin_by_k[idx],
      vp=cl["vp"],
      mula=cl["mula"],
      tika=tik_by_k[idx],
      post=cl["post"],
    )
    for idx, cl in enumerate(refined)
  ]
  body = "\n\n".join(rendered)
  full_md = (preamble.rstrip() + "\n\n" if preamble.strip() else preamble) + body + (
    "\n\n" + postamble.lstrip() if postamble.strip() else "\n"
  )
  return {"markdown": full_md, "splits_added": splits_added, "matched_clusters": matched_clusters}
