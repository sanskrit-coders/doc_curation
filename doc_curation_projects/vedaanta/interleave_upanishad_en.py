"""Interleave English translations of Śaṅkarabhāṣya across all 9 remaining principal Upaniṣads.

Works interleaved (all Pramāṇa OCR marked `(यान्त्रिक-पाठः)`, placed above `मूलम्`):
1. Aitareya: Gambhirananda
2. Bṛhadāraṇyaka: Madhavananda (all 6 adhyāyas / 47 brāhmaṇas)
3. Īśa: Gambhirananda, Sitarama Sastri, Hiriyanna
4. Kaṭha: Gambhirananda, Sitarama Sastri
5. Taittirīya: Gambhirananda, Mahadeva Sastri (all 3 vallīs + preface in _index.md)
6. Kena (pada): Gambhirananda, Sitarama Sastri
7. Māṇḍūkya: Gambhirananda, Nikhilananda (exact V## / K## key matching)
8. Muṇḍaka: Gambhirananda, Sitarama Sastri
9. Praśna: Gambhirananda, Sitarama Sastri
"""

from __future__ import annotations

import json
import os
import re
from collections import Counter, defaultdict
from typing import Dict, List, Optional, Sequence, Tuple

from doc_curation.md.content_processor.commentary import sarva_merger
from doc_curation.md.content_processor.details import common as details_common
from doc_curation_projects.vedaanta.brahma_suutra.interleave_pramana_tikas import (
    align_en_monotonic_dp,
    non_ws_len,
)

VISHVASA = "/home/vvasuki/gitland/vishvAsa"
CACHE = os.path.expanduser("~/.cache/doc_curation/indike_pramana/json")

UNIT_ID_RE = re.compile(
    r"\?u=([A-Za-z0-9_]+)|display/splitWindow/[^/]+/[^/]+/([A-Za-z0-9_]+)"
)


def load_pramana_passages(node_id: str) -> List[Tuple[str, str]]:
  d = json.load(open(os.path.join(CACHE, f"{node_id}.json")))
  return [
      (p["loc"], (p.get("text") or "").strip())
      for p in d["passages"]
      if (p.get("text") or "").strip()
  ]


def _reorder_sarvash_tikah_en_first(raw_md: str, en_titles: Sequence[str]) -> str:
  en_rank = {t: i for i, t in enumerate(en_titles)}
  fm, body = sarva_merger.strip_frontmatter(raw_md)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)
  out = []
  for blk, seg in pieces:
    if blk is None:
      out.append(seg)
    elif blk.title.strip() == "सर्वाष् टीकाः":
      inners = details_common.split_details_and_gaps(blk.body_raw, skip_js_includes=True)
      blks = [b for b, _ in inners if b is not None]
      loose = [s.strip() for b, s in inners if b is None and s.strip()]
      def key_fn(pair):
        idx, b = pair
        t = b.title.strip()
        if t in en_rank:
          return (0, en_rank[t], idx)
        if t == "मूलम्":
          return (1, 0, idx)
        return (2, 0, idx)
      reord = [b.raw for _, b in sorted(enumerate(blks), key=key_fn)]
      attrs = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
      out.append(f"<details{attrs}><summary>{blk.title}</summary>\n\n" + "\n\n".join(loose + reord) + "\n</details>")
    else:
      out.append(blk.raw)
  return fm + "".join(out)


def _insert_en_above_mulam_in_single_file(
    fp: str,
    unit_insertions: Dict[int, List[Tuple[str, str]]],
    en_titles_to_replace: set[str],
    preface_blocks: Sequence[Tuple[str, str]] = (),
) -> None:
  """Insert English translation blocks directly above each `<details open><summary>मूलम्</summary>` unit."""
  raw = open(fp).read()
  fm, body = sarva_merger.strip_frontmatter(raw)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)

  # Remove any previous run's en_titles_to_replace blocks first (clean idempotency)
  cleaned_pieces = []
  for blk, seg in pieces:
    if blk is not None and blk.title.strip() in en_titles_to_replace:
      continue
    cleaned_pieces.append((blk, seg))

  out = []
  if preface_blocks:
    for t, b in preface_blocks:
      if b.strip():
        out.append(f"\n<details><summary>{t}</summary>\n\n{b.strip()}\n</details>\n")

  mula_idx = -1
  for blk, seg in cleaned_pieces:
    if blk is None:
      out.append(seg)
      continue
    if blk.title.strip() == "मूलम्":
      mula_idx += 1
      for t, b in unit_insertions.get(mula_idx, ()):
        if b.strip():
          out.append(f"<details><summary>{t}</summary>\n\n{b.strip()}\n</details>\n\n")
    out.append(blk.raw)

  final_md = fm + re.sub(r"\n{3,}", "\n\n", "".join(out))
  assert details_common.has_balanced_details(final_md), f"Unbalanced {fp}"
  with open(fp, "w", encoding="utf-8") as f:
    f.write(final_md)


def parse_single_file_unit_ids(fp: str) -> List[str]:
  """Return the Advaita Sharada unit_id immediately preceding each `<details open><summary>मूलम्</summary>`."""
  raw = open(fp).read()
  _, body = sarva_merger.strip_frontmatter(raw)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)
  unit_ids: List[str] = []
  last_id = ""
  for blk, seg in pieces:
    if blk is None:
      for m in UNIT_ID_RE.finditer(seg):
        last_id = m.group(1) or m.group(2)
    elif blk.title.strip() == "मूलम्":
      unit_ids.append(last_id)
  return unit_ids


def find_unit_index_by_key(unit_ids: Sequence[str], key_patterns: Sequence[str], default_idx: int = 0) -> int:
  for pat in key_patterns:
    for idx, uid in enumerate(unit_ids):
      if re.search(pat, uid):
        return idx
  return default_idx


# ---------------------------------------------------------------------------
# 1. Single-file Advaita Sharada Upaniṣads (Aitareya, Īśa, Kaṭha, Kena, Māṇḍūkya, Muṇḍaka, Praśna)
# ---------------------------------------------------------------------------

def interleave_single_file_upanishad(
    name: str,
    fp: str,
    primary_spec: Tuple[str, str],  # (node_id, title)
    secondary_specs: Sequence[Tuple[str, str, str]],  # [(node_id, title, mode)]
    mapper_fn,  # (loc, unit_ids) -> Optional[int] (None => preface)
) -> Dict[str, Tuple[int, int]]:
  unit_ids = parse_single_file_unit_ids(fp)
  n_units = len(unit_ids)
  assert n_units > 0, f"No मूलम् units in {fp}"

  en_titles = [primary_spec[1]] + [t for _, t, _ in secondary_specs]
  en_title_set = set(en_titles)
  unit_ins: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
  preface_blocks: List[Tuple[str, str]] = []
  stats: Dict[str, Tuple[int, int]] = {}

  # Primary translation (deterministic loc -> unit_idx)
  p_nid, p_title = primary_spec
  p_by_u: Dict[int, List[str]] = defaultdict(list)
  p_pref: List[str] = []
  p_src = 0
  for loc, txt in load_pramana_passages(p_nid):
    p_src += non_ws_len(txt)
    u_idx = mapper_fn(loc, unit_ids)
    if u_idx is None:
      p_pref.append(txt)
    else:
      p_by_u[min(max(u_idx, 0), n_units - 1)].append(txt)

  p_dst = 0
  p_blks = 0
  if p_pref:
    merged = "\n\n".join(p_pref)
    p_dst += non_ws_len(merged)
    preface_blocks.append((f"{p_title.replace(' (यान्त्रिक-पाठः)', '')} - Preface (यान्त्रिक-पाठः)", merged))
    en_title_set.add(preface_blocks[-1][0])
  primary_en_per_unit = [""] * n_units
  for u_idx, segs in sorted(p_by_u.items()):
    merged = "\n\n".join(segs)
    primary_en_per_unit[u_idx] = merged
    unit_ins[u_idx].append((p_title, merged))
    p_dst += non_ws_len(merged)
    p_blks += 1
  assert p_src == p_dst, f"{name} {p_title} char mismatch {p_src} != {p_dst}"
  stats[p_title] = (p_blks, p_dst)

  # Secondary translations
  for s_nid, s_title, mode in secondary_specs:
    s_src = 0
    s_dst = 0
    s_blks = 0
    s_pref: List[str] = []
    s_by_u: Dict[int, List[str]] = defaultdict(list)
    s_dp_paras: List[str] = []
    for loc, txt in load_pramana_passages(s_nid):
      s_src += non_ws_len(txt)
      if mode == "exact":
        u_idx = mapper_fn(loc, unit_ids)
        if u_idx is None:
          s_pref.append(txt)
        else:
          s_by_u[min(max(u_idx, 0), n_units - 1)].append(txt)
      else:
        # 'dp': treat loc starting with '0.1' as preface, align rest monotonically to primary_en_per_unit
        if loc.startswith("0.1"):
          s_pref.append(txt)
        else:
          s_dp_paras.append(txt)

    if s_dp_paras:
      # Align monotonically onto units that have primary English text (or all units)
      active = [i for i, t in enumerate(primary_en_per_unit) if t.strip()] or list(range(n_units))
      targets = [primary_en_per_unit[i] for i in active]
      mapped = align_en_monotonic_dp(s_dp_paras, targets, prior_weight=0.35)
      for seg, pos in zip(s_dp_paras, mapped):
        s_by_u[active[pos]].append(seg)

    if s_pref:
      merged = "\n\n".join(s_pref)
      s_dst += non_ws_len(merged)
      pt = f"{s_title.replace(' (यान्त्रिक-पाठः)', '')} - Preface (यान्त्रिक-पाठः)"
      preface_blocks.append((pt, merged))
      en_title_set.add(pt)
    for u_idx, segs in sorted(s_by_u.items()):
      merged = "\n\n".join(segs)
      unit_ins[u_idx].append((s_title, merged))
      s_dst += non_ws_len(merged)
      s_blks += 1
    assert s_src == s_dst, f"{name} {s_title} char mismatch {s_src} != {s_dst}"
    stats[s_title] = (s_blks, s_dst)

  _insert_en_above_mulam_in_single_file(fp, unit_ins, en_title_set, preface_blocks=preface_blocks)
  print(f"  {name:14s}: {stats}")
  return stats


# ---------------------------------------------------------------------------
# 2. Bṛhadāraṇyaka (multi-file 47 brāhmaṇas): Madhavananda (exact ch.br.mantra)
# ---------------------------------------------------------------------------

def interleave_brihadaranyaka_madhavananda() -> None:
  br_root = f"{VISHVASA}/vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/17_bRhadAraNyakopaniShat/shankaraH/sarva-prastutiH"
  title = "Madhavananda (यान्त्रिक-पाठः)"
  by_cbm: Dict[Tuple[int, int, int], List[str]] = defaultdict(list)
  src_ch = 0
  for loc, txt in load_pramana_passages("in.veda.upanisad.mukhya.brhadaranyaka!sankara~en-madhavananda"):
    src_ch += non_ws_len(txt)
    m = re.match(r"^(\d+)\.(\d+)\.(\d+)", loc)
    if m:
      by_cbm[(int(m.group(1)), int(m.group(2)), int(m.group(3)))].append(txt)
    else:
      by_cbm[(1, 1, 1)].append(txt)

  dst_ch = 0
  blks = 0
  # Group by (ch, br)
  by_cb: Dict[Tuple[int, int], Dict[int, List[str]]] = defaultdict(lambda: defaultdict(list))
  for (c, b, mn), paras in by_cbm.items():
    by_cb[(c, b)][mn].extend(paras)

  for (c, b), mn_map in sorted(by_cb.items()):
    fp = os.path.join(br_root, str(c), f"{b:02d}.md" if b >= 10 else f"{b}.md")
    if not os.path.exists(fp):
      fp = os.path.join(br_root, str(c), "1.md")
    raw = open(fp).read()
    fm, tokens, clusters = sarva_merger.parse_wrapped_host_clusters(raw)
    if not clusters:
      continue
    insertions: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
    # Map mantra_num monotonically across clusters (proportionally when a mantra has multiple bhāṣya blocks)
    max_mn = max(mn_map.keys())
    n_cl = len(clusters)
    by_cl: Dict[int, List[str]] = defaultdict(list)
    for mn, paras in sorted(mn_map.items()):
      cidx = int(round(((mn - 1) / max(max_mn - 1, 1)) * (n_cl - 1))) if max_mn > 1 else 0
      cidx = min(max(cidx, 0), n_cl - 1)
      by_cl[cidx].extend(paras)
    for cidx, paras in sorted(by_cl.items()):
      merged = "\n\n".join(paras)
      dst_ch += non_ws_len(merged)
      blks += 1
      insertions[cidx].append((title, merged))
    full_replace = {cl.idx: {title} for cl in clusters}
    updated = sarva_merger.insert_commentaries_into_wrapped_host(
        fm, tokens, insertions, rename_mula_to=None, replace_titles_by_cluster=full_replace,
    )
    updated = _reorder_sarvash_tikah_en_first(updated, [title])
    assert details_common.has_balanced_details(updated), f"Unbalanced {fp}"
    with open(fp, "w", encoding="utf-8") as f:
      f.write(updated)

  assert src_ch == dst_ch, f"Bṛhadāraṇyaka Madhavananda char mismatch {src_ch} != {dst_ch}"
  print(f"  brihadaranyaka: {blks} blocks, {dst_ch:,} non-ws chars (100% coverage)")


# ---------------------------------------------------------------------------
# 3. Taittirīya (3 vallīs): Gambhirananda + Mahadeva Sastri
# ---------------------------------------------------------------------------

def interleave_taittiriya_en() -> None:
  tt_root = f"{VISHVASA}/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/AraNyakam/TIkA/05_taittirIyopaniShat/shankaraH/sarva-prastutiH"
  valli_files = {
      1: os.path.join(tt_root, "01_shIxA-vallI.md"),
      2: os.path.join(tt_root, "02_brahmAnanda-vallI.md"),
      3: os.path.join(tt_root, "03_bhRgu-vallI.md"),
  }
  gamb_t = "Gambhirananda (यान्त्रिक-पाठः)"
  maha_t = "Mahadeva Sastri (यान्त्रिक-पाठः)"

  g_by_va: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  g_src = 0
  for loc, txt in load_pramana_passages("in.veda.upanisad.mukhya.taittiriya!sankara~en-gambhirananda"):
    g_src += non_ws_len(txt)
    m = re.match(r"^(\d+)\.(\d+)", loc)
    if m:
      g_by_va[(int(m.group(1)), int(m.group(2)))].append(txt)
    else:
      g_by_va[(1, 1)].append(txt)

  m_pref: List[str] = []
  m_by_v: Dict[int, List[str]] = defaultdict(list)
  m_src = 0
  for loc, txt in load_pramana_passages("in.veda.upanisad.mukhya.taittiriya!sankara~en-mahadevasastri"):
    m_src += non_ws_len(txt)
    top = int(loc.split(".")[0])
    if top == 0:
      m_pref.append(txt)
    else:
      m_by_v[min(max(top, 1), 3)].append(txt)

  g_dst = 0
  g_blks = 0
  m_dst = 0
  m_blks = 0

  for v_num in (1, 2, 3):
    fp = valli_files[v_num]
    raw = open(fp).read()
    fm, tokens, clusters = sarva_merger.parse_wrapped_host_clusters(raw)
    # Map each cluster to its 1-based anuvāka number (counting `## ...` headings in GAP tokens)
    cl_anuvaka: Dict[int, int] = {}
    cur_anu = 0
    for tok in tokens:
      if tok[0] == "GAP":
        cur_anu += len(re.findall(r"(?m)^## ", str(tok[1])))
      elif tok[0] == "WRAPPED_CLUSTER":
        cl_anuvaka[tok[1].idx] = max(cur_anu, 1)

    anu_to_clusters: Dict[int, List[int]] = defaultdict(list)
    for cidx, anu in cl_anuvaka.items():
      anu_to_clusters[anu].append(cidx)
    max_anu = max(anu_to_clusters.keys())

    # Place Gambhirananda passages per anuvāka (spread evenly across clusters of that anuvāka)
    insertions: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
    gamb_en_by_cl = [""] * len(clusters)
    for (vv, aa), paras in sorted(g_by_va.items()):
      if vv != v_num:
        continue
      c_list = anu_to_clusters.get(aa) or anu_to_clusters[min(aa, max_anu)]
      by_c: Dict[int, List[str]] = defaultdict(list)
      for idx, p in enumerate(paras):
        pos = int((idx * len(c_list)) / max(len(paras), 1))
        by_c[c_list[min(pos, len(c_list) - 1)]].append(p)
      for cidx, segs in sorted(by_c.items()):
        merged = "\n\n".join(segs)
        g_dst += non_ws_len(merged)
        g_blks += 1
        gamb_en_by_cl[cidx] = merged
        insertions[cidx].append((gamb_t, merged))

    # Align Mahadeva Sastri monotonically onto clusters using Gambhirananda English text!
    m_paras = m_by_v.get(v_num, [])
    if m_paras:
      # Group Mahadeva Sastri into ~60-paragraph chunks if huge (4506 passages) so DP is fast (<1s)
      batch_size = max(1, len(m_paras) // max(len(clusters) * 3, 1))
      m_chunks = ["\n\n".join(m_paras[i : i + batch_size]) for i in range(0, len(m_paras), batch_size)]
      mapped = align_en_monotonic_dp(m_chunks, gamb_en_by_cl, prior_weight=0.30)
      m_grp: Dict[int, List[str]] = defaultdict(list)
      for ch_txt, pos in zip(m_chunks, mapped):
        m_grp[pos].append(ch_txt)
      for cidx, parts in sorted(m_grp.items()):
        merged = "\n\n".join(parts)
        m_dst += non_ws_len(merged)
        m_blks += 1
        insertions[cidx].append((maha_t, merged))

    full_replace = {cl.idx: {gamb_t, maha_t} for cl in clusters}
    updated = sarva_merger.insert_commentaries_into_wrapped_host(
        fm, tokens, insertions, rename_mula_to=None, replace_titles_by_cluster=full_replace,
    )
    updated = _reorder_sarvash_tikah_en_first(updated, [gamb_t, maha_t])
    assert details_common.has_balanced_details(updated), f"Unbalanced {fp}"
    with open(fp, "w", encoding="utf-8") as f:
      f.write(updated)

  # Append Mahadeva Sastri preface to Taittirīya _index.md
  idx_fp = os.path.join(tt_root, "_index.md")
  pref_txt = "\n\n".join(m_pref)
  m_dst += non_ws_len(pref_txt)
  idx_md = (
      '+++\ntitle = "+सर्व-प्रस्तुतिः"\n+++\n\n'
      "<details><summary>Sources</summary>\n\n"
      "- **Advaita Sharada (Sringeri):** "
      "[तैत्तिरीयोपनिषद्भाष्यम्](https://advaitasharada.sringeri.net/read/taittiriya-bhashya/1/), "
      "[आनन्दगिरिः - टीका](https://advaitasharada.sringeri.net/split/taittiriya-bhashya/1/AT/), "
      "[सुरेश्वरः - तैत्तिरीयोपनिषद्भाष्यवार्तिकम्](https://advaitasharada.sringeri.net/split/taittiriya-bhashya/1/TV/), "
      "[अच्युतकृष्णानन्द-तीर्थः - वनमाला](https://advaitasharada.sringeri.net/split/taittiriya-bhashya/1/TVN/)\n"
      "- **Pramāṇa (`https://indike.org/pramana/`, unreviewed OCR marked `(यान्त्रिक-पाठः)`):**\n"
      "  - [Swami Gambhirananda (tr.)](https://indike.org/pramana/in.veda.upanisad.mukhya.taittiriya!sankara~en-gambhirananda)\n"
      "  - [A. Mahadeva Sastri (tr., Śaṅkara + Vārttika + Vanamālā)](https://indike.org/pramana/in.veda.upanisad.mukhya.taittiriya!sankara~en-mahadevasastri)\n"
      "  - Superseded by Advaita Sharada above: [आनन्दगिरिः](https://indike.org/pramana/in.veda.upanisad.mukhya.taittiriya!sankara!anandagiri)\n"
      "</details>\n\n"
      f"<details><summary>Mahadeva Sastri - Introduction (यान्त्रिक-पाठः)</summary>\n\n{pref_txt}\n</details>\n"
  )
  assert details_common.has_balanced_details(idx_md)
  with open(idx_fp, "w", encoding="utf-8") as f:
    f.write(idx_md)

  assert g_src == g_dst, f"Taittirīya Gambhirananda mismatch {g_src} != {g_dst}"
  assert m_src == m_dst, f"Taittirīya Mahadeva Sastri mismatch {m_src} != {m_dst}"
  print(f"  taittiriya    : Gambhirananda={g_blks} ({g_dst:,} ch) | Mahadeva Sastri={m_blks} ({m_dst:,} ch) (100% coverage)")


# ---------------------------------------------------------------------------
# Mappers for the 7 single-file Upaniṣads
# ---------------------------------------------------------------------------

def map_aitareya(loc: str, unit_ids: Sequence[str]) -> Optional[int]:
  if loc.startswith("0."):
    return 0
  m = re.match(r"^(\d+)\.(\d+)\.(\d+)", loc)
  if m:
    c, s, v = int(m.group(1)), int(m.group(2)), int(m.group(3))
    return find_unit_index_by_key(unit_ids, [rf"_C{c:02d}_S{s:02d}_V{v:02d}"], 0)
  return 0


def map_isha(loc: str, unit_ids: Sequence[str]) -> Optional[int]:
  if loc.startswith("0."):
    return 0
  m = re.match(r"^(\d+)", loc)
  if m:
    v = int(m.group(1))
    return find_unit_index_by_key(unit_ids, [rf"_V{v:02d}_B01", rf"_V{v:02d}"], 0)
  return 0


def map_katha(loc: str, unit_ids: Sequence[str]) -> Optional[int]:
  if loc.startswith("0."):
    return 0
  m3 = re.match(r"^(\d+)\.(\d+)\.(\d+)", loc)
  if m3:
    c, s, v = int(m3.group(1)), int(m3.group(2)), int(m3.group(3))
    return find_unit_index_by_key(unit_ids, [rf"_C{c:02d}_S{s:02d}_V{v:02d}"], 0)
  m2 = re.match(r"^(\d+)\.(\d+)", loc)
  if m2:
    valli, v = int(m2.group(1)), int(m2.group(2))
    c = 1 if valli <= 3 else 2
    s = valli if valli <= 3 else valli - 3
    return find_unit_index_by_key(unit_ids, [rf"_C{c:02d}_S{s:02d}_V{v:02d}"], 0)
  return 0


def map_kena(loc: str, unit_ids: Sequence[str]) -> Optional[int]:
  if loc.startswith("0."):
    return 0
  m = re.match(r"^(\d+)\.(\d+)", loc)
  if m:
    c, v = int(m.group(1)), int(m.group(2))
    return find_unit_index_by_key(unit_ids, [rf"_C{c:02d}_V{v:02d}"], 0)
  return 0


def map_mandukya(loc: str, unit_ids: Sequence[str]) -> Optional[int]:
  if loc.startswith("0."):
    return 0
  mk = re.match(r"^k(\d+)\.(\d+)", loc, re.I)
  if mk:
    c, k = int(mk.group(1)), int(mk.group(2))
    return find_unit_index_by_key(unit_ids, [rf"_C{c:02d}_K{k:02d}", rf"_C{c:02d}_K0*{k}_"], 0)
  mv = re.match(r"^(\d+)", loc)
  if mv:
    v = int(mv.group(1))
    return find_unit_index_by_key(unit_ids, [rf"_C01_V{v:02d}"], 0)
  return 0


def map_mundaka(loc: str, unit_ids: Sequence[str]) -> Optional[int]:
  if loc.startswith("0."):
    return 0
  m = re.match(r"^(\d+)\.(\d+)\.(\d+)", loc)
  if m:
    c, s, v = int(m.group(1)), int(m.group(2)), int(m.group(3))
    return find_unit_index_by_key(unit_ids, [rf"_C{c:02d}_S{s:02d}_V{v:02d}"], 0)
  return 0


def map_prashna(loc: str, unit_ids: Sequence[str]) -> Optional[int]:
  if loc.startswith("0."):
    return 0
  m = re.match(r"^(\d+)\.(\d+)", loc)
  if m:
    c, v = int(m.group(1)), int(m.group(2))
    return find_unit_index_by_key(unit_ids, [rf"_C{c:02d}_V{v:02d}"], 0)
  return 0


def run_all() -> None:
  print("=== Interleaving English translations across all 9 principal Upaniṣads ===")
  interleave_single_file_upanishad(
      "aitareya",
      f"{VISHVASA}/vedAH_Rk/content/shAkalam/aitareya-brAhmaNam/upaniShat/shankaraH/shankaraH/sarva-prastutiH.md",
      ("in.veda.upanisad.mukhya.aitreya!sankara~en-gambhirananda", "Gambhirananda (यान्त्रिक-पाठः)"),
      [],
      map_aitareya,
  )
  interleave_brihadaranyaka_madhavananda()
  interleave_single_file_upanishad(
      "isha",
      f"{VISHVASA}/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/IshAvAsyopaniShat/shAnkarAH/sarva-prastutiH.md",
      ("in.veda.upanisad.mukhya.isa!sankara~en-gambhirananda", "Gambhirananda (यान्त्रिक-पाठः)"),
      [
          ("in.veda.upanisad.mukhya.isa!sankara~en-sitaramasastri", "Sitarama Sastri (यान्त्रिक-पाठः)", "exact"),
          ("in.veda.upanisad.mukhya.isa!sankara~en-hiriyanna", "Hiriyanna (यान्त्रिक-पाठः)", "dp"),
      ],
      map_isha,
  )
  interleave_single_file_upanishad(
      "katha",
      f"{VISHVASA}/vedAH_yajuH/content/kAThakam/AraNyakam/kaThopaniShat/shankaraH/sarva-prastutiH.md",
      ("in.veda.upanisad.mukhya.katha!sankara~en-gambhirananda", "Gambhirananda (यान्त्रिक-पाठः)"),
      [
          ("in.veda.upanisad.mukhya.katha!sankara~en-sitaramasastri", "Sitarama Sastri (यान्त्रिक-पाठः)", "exact"),
      ],
      map_katha,
  )
  interleave_taittiriya_en()
  interleave_single_file_upanishad(
      "kena",
      f"{VISHVASA}/vedAH_sAma/content/jaiminIyam/AraNyakam/upaniShad-brAhmaNam/04/10_kenopaniShat/shankaraH/pada-bhAShyam/sarva-prastutiH.md",
      ("in.veda.upanisad.mukhya.kena!sankara~en-gambhirananda", "Gambhirananda (यान्त्रिक-पाठः)"),
      [
          ("in.veda.upanisad.mukhya.kena!sankara~en-sitaramasastri", "Sitarama Sastri (यान्त्रिक-पाठः)", "dp"),
      ],
      map_kena,
  )
  interleave_single_file_upanishad(
      "mandukya",
      f"{VISHVASA}/vedAH/content/atharva/mANDukyopaniShat/shankaraH/sarva-prastutiH.md",
      ("in.veda.upanisad.mukhya.mandukya!sankara~en-gambhirananda", "Gambhirananda (यान्त्रिक-पाठः)"),
      [
          ("in.veda.upanisad.mukhya.mandukya!sankara~en-nikhilananda", "Nikhilananda (यान्त्रिक-पाठः)", "exact"),
      ],
      map_mandukya,
  )
  interleave_single_file_upanishad(
      "mundaka",
      f"{VISHVASA}/vedAH/content/atharva/paippalAdam/muNDakopaniShat/shankaraH/sarva-prastutiH.md",
      ("in.veda.upanisad.mukhya.mundaka!sankara~en-gambhirananda", "Gambhirananda (यान्त्रिक-पाठः)"),
      [
          ("in.veda.upanisad.mukhya.mundaka!sankara~en-sitaramasastri", "Sitarama Sastri (यान्त्रिक-पाठः)", "exact"),
      ],
      map_mundaka,
  )
  interleave_single_file_upanishad(
      "prashna",
      f"{VISHVASA}/vedAH/content/atharva/paippalAdam/prashnopaniShat/shankaraH/sarva-prastutiH.md",
      ("in.veda.upanisad.mukhya.prasna!sankara~en-gambhirananda", "Gambhirananda (यान्त्रिक-पाठः)"),
      [
          ("in.veda.upanisad.mukhya.prasna!sankara~en-sitaramasastri", "Sitarama Sastri (यान्त्रिक-पाठः)", "exact"),
      ],
      map_prashna,
  )
  print("ALL 9 Upaniṣads interleaved with 100% character coverage!")


if __name__ == "__main__":
  run_all()
