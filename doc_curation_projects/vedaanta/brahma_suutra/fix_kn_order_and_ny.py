"""Devanāgarify Kannada blocks, order Kannada+Tamil directly below मूलम्, and finely re-interleave
आनन्दगिरिः - न्यायनिर्णयः directly from Advaita Sharada `/vyakhya/brahmasutra-bhashya/*.NY.json`
using the exact 555-sūtra map across all 192 Brahma-sūtra sarva-prastutiH files.
"""

from __future__ import annotations

import json
import math
import os
import re
from collections import Counter, defaultdict
from typing import Dict, List, Sequence, Tuple

from indic_transliteration import sanscript

from doc_curation.md.content_processor.commentary import sarva_merger
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.scraping.misc_sites import advaita_shaaradaa
from doc_curation_projects.vedaanta.brahma_suutra.interleave_advaita_sharada import (
    SARVA_DIR,
    find_all_sutra_clusters,
    list_adhikarana_files,
    make_ngrams,
    norm_slp1,
)
from doc_curation_projects.vedaanta.brahma_suutra.interleave_pramana_tikas import (
    non_ws_len,
    reorder_all_wrappers_in_markdown,
)

AS_NY_CACHE = "/tmp/opencode/advaita_sharada_cache/vyakhya/brahmasutra-bhashya"
NY_TITLE = "आनन्दगिरिः - न्यायनिर्णयः"
KN_TITLE = "सच्चिदानन्देन्द्रः (कन्नड)"
KN_SCRIPT_RE = re.compile(r"[\u0C80-\u0CFF]")


def extract_ny_pratika_slp1(item: str) -> List[str]:
  """Extract candidate pratīka SLP1 strings from an आनन्दगिरिः item (bold pratīka + inline '... इति')."""
  cands: List[str] = []
  for m in re.finditer(r"\*\*([^*\n]{2,100})\*\*", item[:400]):
    raw = m.group(1)
    raw = re.sub(r"\s*(?:इत्य्?\s*आदि(?:ना)?|इति)\b.*", "", raw).strip(" ।॥-–—")
    s = norm_slp1(raw)
    if len(s) >= 2 and s not in cands:
      cands.append(s)
  for m2 in re.finditer(r"(?:—|–|--|\n)\s*([^\n।॥—–]{2,70}?)\s*(?:इत्य्?\s*आदि(?:ना)?|इति)\s*[।॥]?", item[:350]):
    raw = m2.group(1).strip(" ।॥-–—*")
    s = norm_slp1(raw)
    if len(s) >= 2 and s not in cands:
      cands.append(s)
  return cands


def sandhi_variants(s: str) -> List[str]:
  out = [s]
  if len(s) >= 4:
    if s[-1] in "aAiIuUeEoOsn":
      out.append(s[:-1])
    if s.endswith(("as", "os", "es", "am", "an")):
      out.append(s[:-2])
  return [x for x in dict.fromkeys(out) if len(x) >= 3]


def align_ny_items_fine_dp(
    items: Sequence[str],
    mula_texts: Sequence[str],
) -> List[int]:
  """Finely align individual NY pratīka items monotonically onto sentence-level मूलम् clusters."""
  m = len(items)
  k = len(mula_texts)
  if m == 0 or k <= 1:
    return [0] * m

  t_slp = [norm_slp1(t) for t in mula_texts]
  t_grams = [set(make_ngrams(s, 4).keys()) for s in t_slp]
  df = Counter()
  for gset in t_grams:
    for g in gset:
      df[g] += 1
  idf = {g: math.log((k + 1.0) / (c + 0.5)) for g, c in df.items()}
  item_pratikas = [extract_ny_pratika_slp1(it) for it in items]

  scores = [[0.0] * k for _ in range(m)]
  for i, it in enumerate(items):
    it_slp = norm_slp1(it[:500])
    it_grams = set(make_ngrams(it_slp, 4).keys())
    prats = item_pratikas[i]
    exp_pos = (i / max(m - 1, 1)) * (k - 1) if m > 1 else 0.0

    primary_matches = []
    if prats:
      p0_vars = sandhi_variants(prats[0])
      for j in range(k):
        if any(v in t_slp[j] for v in p0_vars):
          primary_matches.append(j)
    rarity = math.log((k + 1.0) / (len(primary_matches) + 0.5)) if primary_matches else 0.0

    for j in range(k):
      sc = 0.0
      best_p_bonus = 0.0
      for p_idx, p in enumerate(prats):
        p_vars = sandhi_variants(p)
        if p in t_slp[j]:
          bonus = (5.0 + min(len(p), 20) * 0.25) * (1.0 + 0.35 * rarity)
          if p_idx > 0:
            bonus *= 0.75
          best_p_bonus = max(best_p_bonus, bonus)
        elif any(v in t_slp[j] for v in p_vars):
          bonus = (3.5 + min(len(p), 16) * 0.18) * (1.0 + 0.25 * rarity)
          if p_idx > 0:
            bonus *= 0.75
          best_p_bonus = max(best_p_bonus, bonus)
        elif len(p) >= 6 and p[:5] in t_slp[j]:
          best_p_bonus = max(best_p_bonus, 2.0)
      sc += best_p_bonus

      if it_grams and t_grams[j]:
        shared = it_grams & t_grams[j]
        if shared:
          w_sum = sum(idf.get(g, 1.0) for g in shared)
          denom = math.sqrt(len(it_grams) * len(t_grams[j])) + 4.0
          sc += 5.0 * (w_sum / denom)

      pos_dist = abs(j - exp_pos) / max(k - 1, 1)
      sc -= 0.18 * pos_dist
      scores[i][j] = sc

  neg_inf = -1e18
  dp = [[neg_inf] * k for _ in range(m)]
  parent = [[0] * k for _ in range(m)]
  for j in range(k):
    dp[0][j] = scores[0][j]
  for i in range(1, m):
    best_val = neg_inf
    best_prev = 0
    for j in range(k):
      if dp[i - 1][j] > best_val:
        best_val = dp[i - 1][j]
        best_prev = j
      dp[i][j] = best_val + scores[i][j]
      parent[i][j] = best_prev

  res = [0] * m
  res[m - 1] = max(range(k), key=lambda j: dp[m - 1][j])
  for i in range(m - 1, 0, -1):
    res[i - 1] = parent[i][res[i]]
  return res


def devanagarify_kannada_in_details(text: str) -> Tuple[str, int]:
  if not KN_SCRIPT_RE.search(text):
    return text, 0
  pieces = details_common.split_details_and_gaps(text, skip_js_includes=True)
  out = []
  cnt = 0
  for blk, seg in pieces:
    if blk is None:
      out.append(seg)
      continue
    if blk.title.strip() == KN_TITLE and KN_SCRIPT_RE.search(blk.body_raw):
      new_body = sanscript.transliterate(blk.body_raw, sanscript.KANNADA, sanscript.DEVANAGARI)
      attrs = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
      out.append(f"<details{attrs}><summary>{blk.title}</summary>{new_body}</details>")
      cnt += 1
    else:
      sub, sc = devanagarify_kannada_in_details(blk.body_raw)
      cnt += sc
      if sub != blk.body_raw:
        attrs = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
        out.append(f"<details{attrs}><summary>{blk.title}</summary>{sub}</details>")
      else:
        out.append(blk.raw)
  return "".join(out), cnt


def realign_as_bhashya_tikas(
    tika_specs: Sequence[Tuple[str, str]] = (
        ("BM", "वाचस्पति-मिश्रः - भामती"),
        ("RP", "गोविन्दानन्दः - रत्नप्रभा"),
        ("NY", "आनन्दगिरिः - न्यायनिर्णयः"),
    ),
) -> None:
  adhyasa_fp = os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md")
  adh_files = list_adhikarana_files()
  file_data = {}
  sutra_to_file: Dict[Tuple[int, int, int], str] = {}
  pada_first_file: Dict[Tuple[int, int], str] = {}

  def load_host(fp: str):
    raw = open(fp, encoding="utf-8").read()
    fm, tokens, clusters = sarva_merger.parse_wrapped_host_clusters(raw)
    s_list = find_all_sutra_clusters(clusters)
    spans = {}
    for idx, (cidx, sn, _) in enumerate(s_list):
      start = 0 if idx == 0 else cidx
      end = s_list[idx + 1][0] if idx + 1 < len(s_list) else len(clusters)
      spans[sn] = (start, end)
    file_data[fp] = (fm, tokens, clusters, spans)
    return s_list

  load_host(adhyasa_fp)
  for a, p, idx, fp in adh_files:
    if (a, p) not in pada_first_file:
      pada_first_file[(a, p)] = fp
    for _, sn, _ in load_host(fp):
      assert (a, p, sn) not in sutra_to_file, f"Duplicate sutra key {(a, p, sn)}"
      sutra_to_file[(a, p, sn)] = fp
  assert len(sutra_to_file) == 555, f"Expected 555 sutras, got {len(sutra_to_file)}"

  # Load all requested Advaita Sharada vyākhyā JSONs grouped deterministically by (code, fp, snum)
  items_by_code_fs: Dict[str, Dict[Tuple[str, int | None], List[str]]] = defaultdict(lambda: defaultdict(list))
  src_chars = Counter()
  total_items = Counter()

  for code, _ in tika_specs:
    for ch in ["1", "2", "3-1", "3-2", "4"]:
      vj = json.load(open(f"{AS_NY_CACHE}/{ch}.{code}.json"))
      for uid, items in vj.items():
        m_v = re.match(r"BS_C(\d+)_S(\d+)_V(\d+)", uid)
        m_i = re.match(r"BS_C(\d+)_S(\d+)_I(\d+)", uid)
        if m_v:
          a, p, s = int(m_v.group(1)), int(m_v.group(2)), int(m_v.group(3))
          fp = sutra_to_file[(a, p, s)]
          target_key = (fp, s)
        elif m_i:
          a, p = int(m_i.group(1)), int(m_i.group(2))
          if (a, p) == (1, 1):
            target_key = (adhyasa_fp, None)
          else:
            target_key = (pada_first_file[(a, p)], 1)
        else:
          target_key = (adhyasa_fp, None)

        for it in items:
          fmt = advaita_shaaradaa.format_vyakhya_items([it])
          if not fmt:
            continue
          total_items[code] += 1
          src_chars[code] += non_ws_len(fmt)
          items_by_code_fs[code][target_key].append(fmt)

  dst_chars = Counter()
  total_blocks = Counter()
  max_items = Counter()
  max_where: Dict[str, str] = {}
  kn_translit_blks = 0
  replace_set = {title for _, title in tika_specs}

  for fp, (fm, tokens, clusters, spans) in file_data.items():
    if not clusters:
      continue
    mula_texts = [cl.mula_body for cl in clusters]
    insertions: Dict[int, List[Tuple[str, str]]] = defaultdict(list)

    for code, title in tika_specs:
      fs_map = items_by_code_fs[code]
      snums = sorted(
          [sn for (f0, sn) in fs_map if f0 == fp],
          key=lambda x: -1 if x is None else x,
      )
      by_cluster: Dict[int, List[str]] = defaultdict(list)
      for snum in snums:
        segs = fs_map[(fp, snum)]
        if snum is None or snum not in spans:
          start, end = 0, len(clusters)
        else:
          start, end = spans[snum]
        mapped = align_ny_items_fine_dp(segs, mula_texts[start:end])
        for seg, pos in zip(segs, mapped):
          by_cluster[start + pos].append(seg)
      for cidx, segs in sorted(by_cluster.items()):
        merged = "\n\n".join(segs)
        dst_chars[code] += non_ws_len(merged)
        total_blocks[code] += 1
        if len(segs) > max_items[code]:
          max_items[code] = len(segs)
          max_where[code] = f"{os.path.relpath(fp, SARVA_DIR)} cl={cidx}"
        insertions[cidx].append((title, merged))

    replace_titles = {cl.idx: replace_set for cl in clusters}
    updated = sarva_merger.insert_commentaries_into_wrapped_host(
        fm, tokens, insertions, rename_mula_to=None, replace_titles_by_cluster=replace_titles,
    )
    u_fm, u_body = sarva_merger.strip_frontmatter(updated)
    u_body, kn_cnt = devanagarify_kannada_in_details(u_body)
    kn_translit_blks += kn_cnt
    updated = reorder_all_wrappers_in_markdown(u_fm + u_body)

    assert details_common.has_balanced_details(updated), f"Unbalanced {fp}"
    assert not KN_SCRIPT_RE.search(updated), f"Remaining Kannada script in {fp}"
    with open(fp, "w", encoding="utf-8") as out_f:
      out_f.write(updated)

  print("=== Exact 555-Sūtra Fine Re-interleaving Complete ===")
  for code, title in tika_specs:
    assert src_chars[code] == dst_chars[code], f"{code} char mismatch: {src_chars[code]} != {dst_chars[code]}"
    print(f"  {code} ({title}): {total_items[code]:,} items -> {total_blocks[code]:,} blocks ({dst_chars[code]:,} non-ws chars, 100% coverage) | max={max_items[code]} ({max_where.get(code)})")
  print(f"  KN blocks Devanāgarified: {kn_translit_blks} (0 Kannada script chars remaining)")


def run_all() -> None:
  realign_as_bhashya_tikas()


if __name__ == "__main__":
  run_all()
