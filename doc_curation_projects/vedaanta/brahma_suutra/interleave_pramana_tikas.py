"""Interleave Pramāṇa English translations & Sanskrit commentaries/subcommentaries into Brahma-sūtra sarva-prastutiH.

Uses cached Pramāṇa JSONs (~/.cache/doc_curation/indike_pramana/json/) and canonical block ordering
inside each <details><summary>सर्वाष् टीकाः</summary> wrapper.

Works interleaved (all unreviewed OCR marked with '(यान्त्रिक-पाठः)'):
- English translations (above मूलम्):
  1. Gambhirananda (यान्त्रिक-पाठः)
  2. Vireswarananda (यान्त्रिक-पाठः)
- Direct Brahmasūtra Advaita commentaries:
  3. चित्सुखः - अधिकरणमञ्जरी (यान्त्रिक-पाठः)
  4. अमलानन्दः - शास्त्रदर्पणम् (यान्त्रिक-पाठः)
  5. सदाशिवेन्द्र-सरस्वती - ब्रह्मसूत्रवृत्तिः (यान्त्रिक-पाठः)
  6. ब्रह्मानन्द-सरस्वती - वेदान्तसूत्रमुक्तावली (यान्त्रिक-पाठः)
- Direct Śaṅkarabhāṣya commentaries:
  7. अद्वैतानन्दः - ब्रह्मविद्याभरणम् (यान्त्रिक-पाठः)
  8. अनुभूतिस्वरूपाचार्यः - प्रकटार्थविवरणम् (यान्त्रिक-पाठः)
  9. त्र्यम्बक-शास्त्री - भाष्यभानुप्रभा (यान्त्रिक-पाठः)
- Catuḥsūtrī sub-subcommentaries:
  10. प्रकाशात्मयतिः - पञ्चपादिकाविवरणम् (यान्त्रिक-पाठः)
  11. अल्लालासूरिः - भामतीतिलकम् (यान्त्रिक-पाठः)
  12. लक्ष्मीनाथ-झा - प्रकाशः (यान्त्रिक-पाठः)
  13. रामानन्द-सरस्वती - विवरणोपन्यासः (यान्त्रिक-पाठः)
"""

from __future__ import annotations

import json
import math
import os
import re
from collections import Counter, defaultdict
from typing import Dict, List, Optional, Sequence, Tuple

from indic_transliteration import sanscript

from md_curation.content_processor.commentary import sarva_merger
from md_curation.content_processor.details import common as details_common
from doc_curation_projects.vedaanta.brahma_suutra.interleave_advaita_sharada import (
    SARVA_DIR,
    align_segments_monotonic_dp,
    extract_cluster_layer_text,
    find_all_sutra_clusters,
    find_first_sutra_cluster,
    list_adhikarana_files,
)

PRAMANA_CACHE = os.path.expanduser("~/.cache/doc_curation/indike_pramana/json")

CANONICAL_ORDER = [
    # Above मूलम्: English translations
    "Thibaut",
    "Thibaut - Note",
    "Gambhirananda (यान्त्रिक-पाठः)",
    "Vireswarananda (यान्त्रिक-पाठः)",
    # Core text
    "मूलम्",
    # Vernacular translations/expositions directly below मूलम् (Kannada -> Tamil)
    "सच्चिदानन्देन्द्रः (कन्नड)",
    "ज्ञानानन्द-भारती - द्राविडी",
    # Sūtra / Adhikaraṇa summaries & vṛttis
    "भारती-तीर्थः - वैयासिक-न्याय-माला",
    "भारती-तीर्थः - वैयासिक-न्याय-माला (विस्तरः)",
    "चित्सुखः - अधिकरणमञ्जरी (यान्त्रिक-पाठः)",
    "अमलानन्दः - शास्त्रदर्पणम् (यान्त्रिक-पाठः)",
    "सदाशिवेन्द्र-सरस्वती - ब्रह्मसूत्रवृत्तिः (यान्त्रिक-पाठः)",
    "ब्रह्मानन्द-सरस्वती - वेदान्तसूत्रमुक्तावली (यान्त्रिक-पाठः)",
    "अप्पय्य-दीक्षितः - न्यायरक्षामणिः",
    # Pañcapādikā / Vivaraṇa lineage
    "पद्मपादः - पञ्चपादिका",
    "उत्तमज्ञयतिः - वक्तव्यकाशिका",
    "प्रकाशात्मयतिः - पञ्चपादिकाविवरणम् (यान्त्रिक-पाठः)",
    "अखण्डानन्द-मुनिः - विवरणतत्त्वदीपनम् (यान्त्रिक-पाठः)",
    "विष्णुभट्टः - ऋजुविवरणम् (यान्त्रिक-पाठः)",
    "विद्यारण्यः - विवरणप्रमेयसङ्ग्रहः",
    "रामानन्द-सरस्वती - विवरणोपन्यासः (यान्त्रिक-पाठः)",
    # Bhāmatī / Kalpataru / Parimala lineage
    "वाचस्पति-मिश्रः - भामती",
    "अखण्डानन्द-सरस्वती - ऋजुप्रकाशिका (यान्त्रिक-पाठः)",
    "अमलानन्दः - वेदान्तकल्पतरुः",
    "अप्पय्य-दीक्षितः - कल्पतरुपरिमलः",
    "अल्लालासूरिः - भामतीतिलकम् (यान्त्रिक-पाठः)",
    "लक्ष्मीनाथ-झा - प्रकाशः (यान्त्रिक-पाठः)",
    # Ratnaprabhā lineage
    "गोविन्दानन्दः - रत्नप्रभा",
    "पूर्णानन्द-सरस्वती - पूर्णानन्दीया",
    # Other direct Śaṅkarabhāṣya commentaries
    "आनन्दगिरिः - न्यायनिर्णयः",
    "चित्सुखः - भाष्यभावप्रकाशिका (यान्त्रिक-पाठः)",
    "प्रदीपः (यान्त्रिक-पाठः)",
    "शारीरकमीमांसाभाष्यवार्तिकम् (यान्त्रिक-पाठः)",
    "अद्वैतानन्दः - ब्रह्मविद्याभरणम् (यान्त्रिक-पाठः)",
    "अनुभूतिस्वरूपाचार्यः - प्रकटार्थविवरणम् (यान्त्रिक-पाठः)",
    "त्र्यम्बक-शास्त्री - भाष्यभानुप्रभा (यान्त्रिक-पाठः)",
    "सच्चिदानन्देन्द्रः - सुगमा - प्रस्तावना",
    "सच्चिदानन्देन्द्रः - सुगमा",
    # Editorial notes
    "विश्वास-टिप्पनी",
    "Appendix",
]
ORDER_RANK = {t: i for i, t in enumerate(CANONICAL_ORDER)}


def load_pramana(node_id: str) -> dict:
  return json.load(open(os.path.join(PRAMANA_CACHE, f"{node_id}.json")))


def iast_to_dev(text: str) -> str:
  """Transliterate IAST Sanskrit from Pramāṇa JSON cleanly to Devanagari."""
  if not text:
    return ""
  # Normalize Wikisource double-dot dandas (e.g. '..1..' or '..') before transliteration
  text = re.sub(r"\.\.(\s*\d+\s*)\.\.", r" || \1 ||", text)
  text = re.sub(r"\.\.(?!\.)", " || ", text)
  dev = sanscript.transliterate(text, sanscript.IAST, sanscript.DEVANAGARI)
  dev = dev.replace("||", "॥").replace("|", "।")
  dev = re.sub(r"[ \t]+([।॥])", r" \1", dev)
  dev = re.sub(r"[ \t]+\n", "\n", dev)
  dev = re.sub(r"\n{3,}", "\n\n", dev)
  return dev.strip()


def norm_en_words(text: str) -> set[str]:
  words = re.findall(r"[a-z]{3,}", text.lower())
  stop = {
      "the", "and", "that", "for", "with", "from", "this", "not", "are", "which",
      "have", "its", "their", "they", "there", "been", "being", "into", "also",
      "only", "then", "thus", "therefore", "because", "since", "hence", "here",
      "from", "does", "cannot", "would", "should", "could", "what", "when", "where",
  }
  return {w for w in words if w not in stop}


def align_en_monotonic_dp(
    src_paras: Sequence[str],
    target_en: Sequence[str],
    *,
    prior_weight: float = 0.25,
) -> List[int]:
  """Align ordered English paragraphs monotonically onto ordered English target clusters (Thibaut)."""
  m = len(src_paras)
  k = len(target_en)
  if m == 0 or k <= 1:
    return [0] * m
  t_words = [norm_en_words(t) for t in target_en]
  df = Counter()
  for ws in t_words:
    for w in ws:
      df[w] += 1
  idf = {w: math.log((k + 1.0) / (c + 0.5)) for w, c in df.items()}

  scores = [[0.0] * k for _ in range(m)]
  for i, p in enumerate(src_paras):
    pw = norm_en_words(p)
    exp_pos = (i / max(m - 1, 1)) * (k - 1) if m > 1 else 0.0
    for j in range(k):
      sc = 0.0
      if pw and t_words[j]:
        shared = pw & t_words[j]
        if shared:
          w_sum = sum(idf.get(w, 1.0) for w in shared)
          denom = math.sqrt(len(pw) * len(t_words[j])) + 3.0
          sc += 6.0 * (w_sum / denom)
      pos_dist = abs(j - exp_pos) / max(k - 1, 1)
      sc -= prior_weight * pos_dist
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


def reorder_wrapper_body(wrapper_body: str) -> str:
  """Sort direct child <details> blocks inside a सर्वाष् टीकाः wrapper into CANONICAL_ORDER (stable)."""
  pieces = details_common.split_details_and_gaps(wrapper_body, skip_js_includes=True)
  blocks: List[details_common.DetailBlock] = []
  loose: List[str] = []
  for blk, seg in pieces:
    if blk is None:
      if seg.strip():
        loose.append(seg.strip())
    else:
      blocks.append(blk)
  # Preserve relative order of identical titles (e.g. interleaved वैयासिक-न्याय-माला + द्राविडी pairs
  # in header-only सङ्गतिः wrappers that have no मूलम्!)
  has_mula = any(b.title.strip() == "मूलम्" for b in blocks)
  if not has_mula:
    return wrapper_body.strip()

  indexed = list(enumerate(blocks))
  indexed.sort(key=lambda pair: (ORDER_RANK.get(pair[1].title.strip(), 900), pair[0]))
  out = list(loose) + [b.raw for _, b in indexed]
  return "\n\n".join(out)


def reorder_all_wrappers_in_markdown(raw_md: str) -> str:
  fm, body = sarva_merger.strip_frontmatter(raw_md)
  pieces = details_common.split_details_and_gaps(body, skip_js_includes=True)
  out = []
  for blk, seg in pieces:
    if blk is None:
      out.append(seg)
      continue
    if blk.title.strip() == "सर्वाष् टीकाः":
      reordered = reorder_wrapper_body(blk.body_raw)
      attrs_str = f" {blk.attrs.strip()}" if blk.attrs.strip() else ""
      out.append(f"<details{attrs_str}><summary>{blk.title}</summary>\n\n{reordered}\n</details>")
    else:
      out.append(blk.raw)
  return fm + "".join(out)


# ---------------------------------------------------------------------------
# Host corpus index (all 192 files, clusters, sūtra spans, layer texts)
# ---------------------------------------------------------------------------

class HostFileInfo:
  def __init__(self, fp: str, adhyaya: int, pada: int, adh_idx: int):
    self.fp = fp
    self.adhyaya = adhyaya
    self.pada = pada
    self.adh_idx = adh_idx
    self.raw = open(fp).read()
    self.fm, self.tokens, self.clusters = sarva_merger.parse_wrapped_host_clusters(self.raw)
    self.mula_texts = [cl.mula_body for cl in self.clusters]
    self.thibaut_map = extract_cluster_layer_text(self.tokens, ["Thibaut"])
    self.pp_map = extract_cluster_layer_text(self.tokens, ["पद्मपादः - पञ्चपादिका"])
    self.viv_map = extract_cluster_layer_text(self.tokens, ["प्रकाशात्मयतिः - पञ्चपादिकाविवरणम् (यान्त्रिक-पाठः)"])
    self.bm_map = extract_cluster_layer_text(self.tokens, ["वाचस्पति-मिश्रः - भामती"])
    self.rp_map = extract_cluster_layer_text(self.tokens, ["गोविन्दानन्दः - रत्नप्रभा"])
    self.first_sutra_idx = find_first_sutra_cluster(self.clusters)
    self.sutra_clusters = find_all_sutra_clusters(self.clusters)  # [(cidx, snum, mula_txt), ...]
    self.insertions: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
    self.replace_titles: Dict[int, set] = defaultdict(set)

  def add(self, cidx: int, title: str, body: str) -> None:
    if not body.strip():
      return
    self.insertions[cidx].append((title, body.strip()))
    self.replace_titles[cidx].add(title)

  def sutra_cluster_span(self, snum: int) -> Tuple[int, int]:
    """Return [start_cidx, end_cidx) covering sūtra `snum` inside this adhikaraṇa file."""
    for idx, (cidx, sn, _) in enumerate(self.sutra_clusters):
      if sn == snum:
        end = self.sutra_clusters[idx + 1][0] if idx + 1 < len(self.sutra_clusters) else len(self.clusters)
        return cidx, end
    return 0, len(self.clusters)


def build_corpus_index() -> Tuple[HostFileInfo, List[HostFileInfo], Dict[Tuple[int, int], List[HostFileInfo]], Dict[Tuple[int, int, int], Tuple[HostFileInfo, int]]]:
  adhyasa_fp = os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md")
  adhyasa = HostFileInfo(adhyasa_fp, 0, 0, 0)
  adh_list: List[HostFileInfo] = []
  by_pada: Dict[Tuple[int, int], List[HostFileInfo]] = defaultdict(list)
  by_sutra: Dict[Tuple[int, int, int], Tuple[HostFileInfo, int]] = {}
  for a, p, idx, fp in list_adhikarana_files():
    info = HostFileInfo(fp, a, p, idx)
    adh_list.append(info)
    by_pada[(a, p)].append(info)
    for cidx, sn, _ in info.sutra_clusters:
      by_sutra[(a, p, sn)] = (info, cidx)
  return adhyasa, adh_list, by_pada, by_sutra


def non_ws_len(s: str) -> int:
  return len(re.sub(r"\s+", "", s))


# ---------------------------------------------------------------------------
# Alignment routines for each Pramāṇa work
# ---------------------------------------------------------------------------

def align_gambhirananda(adhyasa: HostFileInfo, by_sutra: Dict, stats: Counter, src_ch: Counter, dst_ch: Counter) -> None:
  title = "Gambhirananda (यान्त्रिक-पाठः)"
  d = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara~en-gambhirananda")
  by_key: Dict[Tuple[int, int, int], List[str]] = defaultdict(list)
  adhyasa_paras: List[str] = []
  in_adhyasa = True
  for p in d["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    loc = p["loc"]
    m = re.match(r"^(\d+)\.(\d+)\.(\d+)", loc)
    if not m:
      continue
    a, pa, su = int(m.group(1)), int(m.group(2)), int(m.group(3))
    if (a, pa, su) == (1, 1, 1) and in_adhyasa:
      if loc == "1.1.1.p9" or "first aphorism" in txt.lower():
        in_adhyasa = False
      else:
        adhyasa_paras.append(txt)
        continue
    by_key[(a, pa, su)].append(txt)

  # Align Adhyāsa
  if adhyasa_paras:
    targets = [adhyasa.thibaut_map.get(cl.idx, "") for cl in adhyasa.clusters]
    mapped = align_en_monotonic_dp(adhyasa_paras, targets, prior_weight=0.25)
    grp: Dict[int, List[str]] = defaultdict(list)
    for seg, pos in zip(adhyasa_paras, mapped):
      src_ch["GAMB"] += non_ws_len(seg)
      grp[pos].append(seg)
    for cidx, segs in grp.items():
      merged = "\n\n".join(segs)
      adhyasa.add(cidx, title, merged)
      stats["GAMB"] += 1
      dst_ch["GAMB"] += non_ws_len(merged)

  # Align every sūtra (a, p, s)
  last_valid_key = None
  for (a, pa, su), paras in sorted(by_key.items()):
    if (a, pa, su) in by_sutra:
      info, _ = by_sutra[(a, pa, su)]
      start, end = info.sutra_cluster_span(su)
      last_valid_key = (info, start, end)
    elif last_valid_key is not None:
      info, start, end = last_valid_key
    else:
      continue
    span_indices = list(range(start, end))
    targets = [info.thibaut_map.get(i, "") for i in span_indices]
    mapped = align_en_monotonic_dp(paras, targets, prior_weight=0.25)
    grp = defaultdict(list)
    for seg, pos in zip(paras, mapped):
      src_ch["GAMB"] += non_ws_len(seg)
      grp[span_indices[pos]].append(seg)
    for cidx, segs in grp.items():
      merged = "\n\n".join(segs)
      info.add(cidx, title, merged)
      stats["GAMB"] += 1
      dst_ch["GAMB"] += non_ws_len(merged)


def align_vireswarananda(by_sutra: Dict, stats: Counter, src_ch: Counter, dst_ch: Counter) -> None:
  title = "Vireswarananda (यान्त्रिक-पाठः)"
  d = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra~en-vireswarananda")
  by_key: Dict[Tuple[int, int, int], List[str]] = defaultdict(list)
  for p in d["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    m = re.match(r"^(\d+)\.(\d+)\.(\d+)", p["loc"])
    if not m:
      continue
    by_key[(int(m.group(1)), int(m.group(2)), int(m.group(3)))].append(txt)

  last_target = None
  for key, paras in sorted(by_key.items()):
    if key in by_sutra:
      last_target = by_sutra[key]
    if last_target is None:
      continue
    info, cidx = last_target
    merged = "\n\n".join(paras)
    src_ch["VIR"] += non_ws_len(merged)
    info.add(cidx, title, merged)
    stats["VIR"] += 1
    dst_ch["VIR"] += non_ws_len(merged)


def align_adhikarana_level_by_pada(
    node_id: str,
    title: str,
    stat_key: str,
    by_pada: Dict[Tuple[int, int], List[HostFileInfo]],
    stats: Counter,
    src_ch: Counter,
    dst_ch: Counter,
) -> None:
  """Align a 16-pāda adhikaraṇa-wise commentary (Adhikaraṇamañjarī, Śāstradarpaṇa) to adhikaraṇas."""
  d = load_pramana(node_id)
  padas_order = [(a, p) for a in range(1, 5) for p in range(1, 5)]
  segs_by_top: Dict[int, List[str]] = defaultdict(list)
  for p in d["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    top = int(p["loc"].split(".")[0])
    segs_by_top[top].append(iast_to_dev(txt))

  for top_idx, ap in enumerate(padas_order, 1):
    segs = segs_by_top.get(top_idx, [])
    if not segs:
      continue
    adh_infos = by_pada[ap]
    # Target text for each adhikaraṇa: its sūtras + first 2000 chars of mūlam
    targets = [
        "\n".join(m for _, _, m in info.sutra_clusters) + "\n" + "\n".join(info.mula_texts[:4])
        for info in adh_infos
    ]
    mapped = align_segments_monotonic_dp(segs, targets, prior_weight=0.45)
    grp: Dict[int, List[str]] = defaultdict(list)
    for seg, pos in zip(segs, mapped):
      src_ch[stat_key] += non_ws_len(seg)
      grp[pos].append(seg)
    for pos, parts in grp.items():
      info = adh_infos[pos]
      merged = "\n\n".join(parts)
      info.add(info.first_sutra_idx, title, merged)
      stats[stat_key] += 1
      dst_ch[stat_key] += non_ws_len(merged)


def align_sutra_level_by_pada_groups(
    node_id: str,
    title: str,
    stat_key: str,
    pada_top_groups: Sequence[Tuple[Tuple[int, int], Sequence[int]]],
    by_pada: Dict[Tuple[int, int], List[HostFileInfo]],
    stats: Counter,
    src_ch: Counter,
    dst_ch: Counter,
    prior_weight: float = 0.25,
) -> None:
  """Align sūtra-wise Advaita commentaries (Sadāśivendra, Brahmānanda) onto sūtra clusters per pāda."""
  d = load_pramana(node_id)
  segs_by_top: Dict[int, List[str]] = defaultdict(list)
  for p in d["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    top = int(p["loc"].split(".")[0])
    segs_by_top[top].append(iast_to_dev(txt))

  for ap, tops in pada_top_groups:
    segs: List[str] = []
    for t in tops:
      segs.extend(segs_by_top.get(t, []))
    if not segs:
      continue
    # Flatten all sūtra clusters in this pāda
    sutra_slots: List[Tuple[HostFileInfo, int, str]] = []
    for info in by_pada[ap]:
      for cidx, sn, mtxt in info.sutra_clusters:
        start, end = info.sutra_cluster_span(sn)
        ctx = mtxt + "\n" + "\n".join(info.mula_texts[start : min(end, start + 3)])
        sutra_slots.append((info, cidx, ctx))
    targets = [ctx for _, _, ctx in sutra_slots]
    mapped = align_segments_monotonic_dp(segs, targets, prior_weight=prior_weight)
    grp: Dict[int, List[str]] = defaultdict(list)
    for seg, pos in zip(segs, mapped):
      src_ch[stat_key] += non_ws_len(seg)
      grp[pos].append(seg)
    for pos, parts in grp.items():
      info, cidx, _ = sutra_slots[pos]
      merged = "\n\n".join(parts)
      info.add(cidx, title, merged)
      stats[stat_key] += 1
      dst_ch[stat_key] += non_ws_len(merged)


def align_bhashya_tika_across_files(
    segs: Sequence[str],
    file_infos: Sequence[HostFileInfo],
    title: str,
    stat_key: str,
    layer_mode: str,
    stats: Counter,
    src_ch: Counter,
    dst_ch: Counter,
    prior_weight: float = 0.30,
) -> None:
  """Align ordered commentary segments across all clusters of one or more HostFileInfo files."""
  if not segs or not file_infos:
    return
  slots: List[Tuple[HostFileInfo, int, str]] = []
  for info in file_infos:
    for cl in info.clusters:
      if layer_mode == "pp":
        t = info.pp_map.get(cl.idx, "")
        if not t.strip():
          continue
        ctx = t + "\n" + info.mula_texts[cl.idx]
      elif layer_mode == "viv":
        t = info.viv_map.get(cl.idx, "")
        if not t.strip():
          continue
        ctx = t + "\n" + info.pp_map.get(cl.idx, "") + "\n" + info.mula_texts[cl.idx]
      elif layer_mode == "bm":
        t = info.bm_map.get(cl.idx, "")
        if not t.strip():
          continue
        ctx = t + "\n" + info.mula_texts[cl.idx]
      else:
        ctx = info.mula_texts[cl.idx]
      slots.append((info, cl.idx, ctx))
  if not slots:
    for info in file_infos:
      for cl in info.clusters:
        slots.append((info, cl.idx, info.mula_texts[cl.idx]))

  targets = [ctx for _, _, ctx in slots]
  mapped = align_segments_monotonic_dp(segs, targets, prior_weight=prior_weight)
  grp: Dict[int, List[str]] = defaultdict(list)
  for seg, pos in zip(segs, mapped):
    src_ch[stat_key] += non_ws_len(seg)
    grp[pos].append(seg)
  for pos, parts in grp.items():
    info, cidx, _ = slots[pos]
    merged = "\n\n".join(parts)
    info.add(cidx, title, merged)
    stats[stat_key] += 1
    dst_ch[stat_key] += non_ws_len(merged)


def align_advaitananda(adhyasa: HostFileInfo, by_pada: Dict, stats: Counter, src_ch: Counter, dst_ch: Counter) -> None:
  title = "अद्वैतानन्दः - ब्रह्मविद्याभरणम् (यान्त्रिक-पाठः)"
  d = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!advaitananda-tirtha")

  # Partition passages into 16 pādas using exact top-section & colophon boundaries verified earlier
  padas_segs: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  cur_pada = (1, 1)
  top_to_pada = {
      1: (1, 1), 2: (1, 1), 3: (1, 1),
      4: (1, 2), 5: (1, 2), 6: (1, 2),
      7: (1, 3), 8: (1, 3), 9: (1, 3), 10: (1, 3), 11: (1, 3),
      12: (1, 4),
      13: (2, 1),
      14: (2, 2), 15: (2, 2), 16: (2, 2),
      17: (2, 3), 18: (2, 3), 19: (2, 3), 20: (2, 3),
      21: (2, 4), 22: (2, 4), 23: (2, 4),
      24: (3, 1), 25: (3, 1), 26: (3, 1),
      27: (3, 2), 28: (3, 2), 29: (3, 2), 30: (3, 2), 31: (3, 2),
      32: (3, 3), 33: (3, 3), 34: (3, 3), 35: (3, 3), 36: (3, 3), 37: (3, 3),
      39: (3, 4), 40: (3, 4),
      41: (4, 1), 42: (4, 1), 43: (4, 1),
      44: (4, 2), 45: (4, 2), 46: (4, 2), 47: (4, 2),
      48: (4, 3), 49: (4, 3),
      50: (4, 4),
  }
  in_34 = False
  for p in d["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    loc = p["loc"]
    top = int(loc.split(".")[0])
    if top == 38:
      # 38 crosses from 3.3 (ends at 38.65 / tṛtīyaḥ pādaḥ) into 3.4
      if not in_34:
        padas_segs[(3, 3)].append(iast_to_dev(txt))
        if "tṛtīyaḥ pādaḥ" in txt.lower() or loc.startswith("38.65") or loc.startswith("38.66"):
          in_34 = True
      else:
        padas_segs[(3, 4)].append(iast_to_dev(txt))
    else:
      ap = top_to_pada.get(top, cur_pada)
      cur_pada = ap
      padas_segs[ap].append(iast_to_dev(txt))

  for ap, segs in sorted(padas_segs.items()):
    files = ([adhyasa] + by_pada[(1, 1)]) if ap == (1, 1) else by_pada[ap]
    align_bhashya_tika_across_files(segs, files, title, "ADV", "mula", stats, src_ch, dst_ch, prior_weight=0.35)


def align_anubhuti(by_pada: Dict, stats: Counter, src_ch: Counter, dst_ch: Counter) -> None:
  title = "अनुभूतिस्वरूपाचार्यः - प्रकटार्थविवरणम् (यान्त्रिक-पाठः)"
  d = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!anubhuti-svarupacarya")
  padas_segs: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  for p in d["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    loc = p["loc"]
    parts = loc.split(".")
    top = int(parts[0])
    pnum = int(re.sub(r"\D", "", parts[1])) if len(parts) > 1 and re.search(r"\d", parts[1]) else 0
    if top == 1:
      ap = (2, 3)
    elif top == 2:
      ap = (2, 4)
    elif top == 3:
      ap = (3, 1)
    elif top == 4:
      ap = (3, 2)
    elif top == 5:
      ap = (3, 3)
    elif top == 6 or (top == 7 and pnum <= 3):
      ap = (3, 4)
    elif top == 7 or (top == 8 and pnum <= 11):
      ap = (4, 1)
    elif top == 8:
      ap = (4, 2)
    elif top == 9 and pnum <= 54:
      ap = (4, 3)
    else:
      ap = (4, 4)
    padas_segs[ap].append(iast_to_dev(txt))

  for ap, segs in sorted(padas_segs.items()):
    align_bhashya_tika_across_files(segs, by_pada[ap], title, "PV", "mula", stats, src_ch, dst_ch, prior_weight=0.35)


def align_catussutri_works(adhyasa: HostFileInfo, by_pada: Dict, stats: Counter, src_ch: Counter, dst_ch: Counter) -> None:
  f111, f112, f113, f114 = by_pada[(1, 1)][:4]

  def _pnum(loc: str) -> int:
    parts = loc.split(".")
    if len(parts) > 1:
      m = re.search(r"\d+", parts[1])
      if m:
        return int(m.group(0))
    return 0

  # 1. त्र्यम्बक-शास्त्री - भाष्यभानुप्रभा (exact colophon splits: 1.p1..8=Adhyāsa, 1.p9..2.p11=1.1.1, 2.p12..=1.1.2..4)
  d = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!tryambaka-sastrin")
  bbp_ad, bbp_111, bbp_rest = [], [], []
  for p in d["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    loc = p["loc"]
    top = int(loc.split(".")[0])
    pn = _pnum(loc)
    dev = iast_to_dev(txt)
    if top == 1 and pn <= 8:
      bbp_ad.append(dev)
    elif top == 1 or (top == 2 and pn <= 11):
      bbp_111.append(dev)
    else:
      bbp_rest.append(dev)
  for segs, flist in [(bbp_ad, [adhyasa]), (bbp_111, [f111]), (bbp_rest, [f112, f113, f114])]:
    align_bhashya_tika_across_files(
        segs, flist, "त्र्यम्बक-शास्त्री - भाष्यभानुप्रभा (यान्त्रिक-पाठः)", "BBP", "mula", stats, src_ch, dst_ch, prior_weight=0.30
    )

  # 2. प्रकाशात्मयतिः - पञ्चपादिकाविवरणम् (exact varṇakas 1..9!)
  d_viv = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!pancapadika!vivarana")
  viv_by_top: Dict[int, List[str]] = defaultdict(list)
  for p in d_viv["passages"]:
    txt = (p.get("text") or "").strip()
    if txt:
      viv_by_top[int(p["loc"].split(".")[0])].append(iast_to_dev(txt))
  viv_plan = [
      ([1], [adhyasa]),
      ([2, 10, 4], [f111]),   # Varṇakas 2, 3 (loc 10), 4 -> 1.1.1
      ([5], [f112]),          # Varṇaka 5 -> 1.1.2
      ([6, 7], [f113]),       # Varṇakas 6-7 -> 1.1.3
      ([8, 9], [f114]),       # Varṇakas 8-9 -> 1.1.4
  ]
  for tops, target_files in viv_plan:
    v_segs = []
    for t in tops:
      v_segs.extend(viv_by_top.get(t, []))
    if v_segs:
      align_bhashya_tika_across_files(
          v_segs, target_files, "प्रकाशात्मयतिः - पञ्चपादिकाविवरणम् (यान्त्रिक-पाठः)", "VIV", "pp", stats, src_ch, dst_ch, prior_weight=0.35
      )

  # 3. अल्लालासूरिः - भामतीतिलकम् (exact colophon splits: 1.p1..71=Adhyāsa, 1.p72..137=1.1.1, 2.*=1.1.2)
  d_bt = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!bhamati!bhamatitilaka")
  bt_ad, bt_111, bt_112 = [], [], []
  for p in d_bt["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    loc = p["loc"]
    top = int(loc.split(".")[0])
    pn = _pnum(loc)
    dev = iast_to_dev(txt)
    if top == 1 and pn <= 71:
      bt_ad.append(dev)
    elif top == 1:
      bt_111.append(dev)
    else:
      bt_112.append(dev)
  for segs, flist in [(bt_ad, [adhyasa]), (bt_111, [f111]), (bt_112, [f112])]:
    align_bhashya_tika_across_files(
        segs, flist, "अल्लालासूरिः - भामतीतिलकम् (यान्त्रिक-पाठः)", "BT", "bm", stats, src_ch, dst_ch, prior_weight=0.30
    )

  # 4. लक्ष्मीनाथ-झा - प्रकाशः (exact colophon splits: 1.p33..286=Adhyāsa+1.1.1, 1.p287..298=1.1.2, 1.p299=1.1.3, 2.*=1.1.4)
  d_lk = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!bhamati!laksminatha")
  lk_ad111, lk_112, lk_113, lk_114 = [], [], [], []
  for p in d_lk["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    loc = p["loc"]
    top = int(loc.split(".")[0])
    pn = _pnum(loc)
    dev = iast_to_dev(txt)
    if top == 1 and pn <= 286:
      lk_ad111.append(dev)
    elif top == 1 and pn <= 298:
      lk_112.append(dev)
    elif top == 1:
      lk_113.append(dev)
    else:
      lk_114.append(dev)
  for segs, flist in [(lk_ad111, [adhyasa, f111]), (lk_112, [f112]), (lk_113, [f113]), (lk_114, [f114])]:
    align_bhashya_tika_across_files(
        segs, flist, "लक्ष्मीनाथ-झा - प्रकाशः (यान्त्रिक-पाठः)", "LK", "bm", stats, src_ch, dst_ch, prior_weight=0.30
    )

  # 5. रामानन्द-सरस्वती - विवरणोपन्यासः (exact split at 2.p96 = śāstrayonitvāt)
  d_vu = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!ramananda-sarasvati-yati")
  vu_a, vu_b = [], []
  for p in d_vu["passages"]:
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    loc = p["loc"]
    top = int(loc.split(".")[0])
    pn = _pnum(loc)
    dev = iast_to_dev(txt)
    if top == 1 or (top == 2 and pn <= 95):
      vu_a.append(dev)
    else:
      vu_b.append(dev)
  for segs, flist in [(vu_a, [adhyasa, f111, f112]), (vu_b, [f113, f114])]:
    align_bhashya_tika_across_files(
        segs, flist, "रामानन्द-सरस्वती - विवरणोपन्यासः (यान्त्रिक-पाठः)", "VU", "pp", stats, src_ch, dst_ch, prior_weight=0.30
    )


def align_tattvadipana_and_akhandananda(
    adhyasa: HostFileInfo,
    by_pada: Dict,
    stats: Counter,
    src_ch: Counter,
    dst_ch: Counter,
) -> None:
  """Align अखण्डानन्द-मुनिः - विवरणतत्त्वदीपनम् (Adhyāsa + 1.1.1-4) and the 4 new Catuḥsūtrī works
  extracted from the composite 1933 Madras edition (`bhamati!akhandananda-sarasvati`)."""
  f111, f112, f113, f114 = by_pada[(1, 1)][:4]

  # 6. अखण्डानन्द-मुनिः - विवरणतत्त्वदीपनम् (Varṇakas 1-9 across Adhyāsa + 1.1.1..1.1.4)
  d_td = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!pancapadika!vivarana!tattvadipana")
  passages_td = d_td["passages"]

  def clean_td_dev(txt: str) -> str:
    dev = iast_to_dev(txt)
    for old, new in [
        ("प्रयोजनस्यैवोFolderपस", "[[प्रयोजनस्यैवोFolderपस|प्रयोजनस्यैवोपस]]"),
        ("माLocationर्थक्ये", "[[माLocationर्थक्ये|म् अनर्थक्ये]]"),
        ("तदर्थप्रमितिHorizonशेष", "[[तदर्थप्रमितिHorizonशेष|तदर्थप्रमिति-शेष]]"),
        ("तत्प्रमितिHorizonशेष", "[[तत्प्रमितिHorizonशेष|तत्प्रमिति-शेष]]"),
    ]:
      dev = dev.replace(old, new)
    return dev

  # Reorder tail at loc=49: 49.14 (idx=1015, navamavarṇakaṃ ca samāptam) belongs after 49.24 (idx=1023)
  ordered_td = []
  for idx, p in enumerate(passages_td):
    if idx == 1015:
      continue
    ordered_td.append((idx, p["loc"], (p.get("text") or "").strip()))
  ordered_td.append((1015, passages_td[1015]["loc"], (passages_td[1015].get("text") or "").strip()))

  td_ad, td_111, td_112, td_113, td_114 = [], [], [], [], []
  for orig_idx, loc, txt in ordered_td:
    if not txt:
      continue
    if orig_idx <= 396:
      td_ad.append(clean_td_dev(txt))
    elif orig_idx < 794:
      td_111.append(clean_td_dev(txt))
    elif orig_idx == 794:
      marker = "prathamasūtraṃ ca samāptam |"
      pos = txt.find(marker)
      assert pos != -1, "Missing 1.1.1 colophon split in Tattvadīpana idx=794"
      cut = pos + len(marker)
      part1, part2 = txt[:cut].strip(), txt[cut:].strip()
      if part1:
        td_111.append(clean_td_dev(part1))
      if part2:
        td_112.append(clean_td_dev(part2))
    elif orig_idx <= 845:
      td_112.append(clean_td_dev(txt))
    elif orig_idx <= 868:
      td_113.append(clean_td_dev(txt))
    else:
      td_114.append(clean_td_dev(txt))

  for segs, flist in [
      (td_ad, [adhyasa]),
      (td_111, [f111]),
      (td_112, [f112]),
      (td_113, [f113]),
      (td_114, [f114]),
  ]:
    align_bhashya_tika_across_files(
        segs,
        flist,
        "अखण्डानन्द-मुनिः - विवरणतत्त्वदीपनम् (यान्त्रिक-पाठः)",
        "TD",
        "viv",
        stats,
        src_ch,
        dst_ch,
        prior_weight=0.35,
    )

  # 7. Composite 1933 Madras Catuḥsūtrī edition (bhamati!akhandananda-sarasvati):
  # Extract the 4 new works (skipping PP/VIV/RV/TD already present in full and 3 stray English editorial lines)
  d_ak = load_pramana("in.darsana.vedanta.brahmasutra-works.brahmasutra!sankara!bhamati!akhandananda-sarasvati")
  prefix_pat = re.compile(
      r"^[•'\"‘“\.\s]*(ṛjupakāśikā|ṛjuprāśikā|ṛjuprakāśikā|"
      r"bhāṣyabhāvaprakāśikā|bhāgyabhāvaprakāśikā|"
      r"pradīpaḥ|vārtikam|pañcapādikāvivaraṇam|pañcapādikā|"
      r"tattvadīpanam|ṛjuvivaraṇam|ṛjupavivaraṇam|ṛjukavivaraṇam)\b\s*",
      re.I,
  )
  norm_key = {
      "ṛjupakāśikā": "RP_AK",
      "ṛjuprāśikā": "RP_AK",
      "ṛjuprakāśikā": "RP_AK",
      "bhāṣyabhāvaprakāśikā": "BBP_CIT",
      "bhāgyabhāvaprakāśikā": "BBP_CIT",
      "pradīpaḥ": "PRAD",
      "vārtikam": "VART",
      "pañcapādikā": "PP",
      "pañcapādikāvivaraṇam": "VIV",
      "tattvadīpanam": "TD",
      "ṛjuvivaraṇam": "RV",
      "ṛjupavivaraṇam": "RV",
      "ṛjukavivaraṇam": "RV",
  }
  top_to_file = {1: f111, 2: f112, 3: f113, 6: f113, 7: f114, 8: f114}
  work_segs: Dict[Tuple[str, HostFileInfo], List[str]] = defaultdict(list)
  cur_work = None
  for idx, p in enumerate(d_ak["passages"]):
    txt = (p.get("text") or "").strip()
    if not txt:
      continue
    if idx in (1597, 1610, 1612) or txt.startswith(("Main text:", "In pañcapādikā", "In tattvadīpanam")):
      continue
    top = int(p["loc"].split(".")[0])
    m = prefix_pat.match(txt)
    if m:
      cur_work = norm_key[m.group(1).lower()]
      body = txt[m.end():].strip()
    else:
      body = txt
      tl = txt.lower()
      if "bhāṣyabhāvaprakāśikā" in tl:
        cur_work = "BBP_CIT"
      elif "ṛjupakāśikā" in tl or "ṛjuprāśikā" in tl or "ṛjuprakāśikā" in tl:
        cur_work = "RP_AK"
      elif "pradīp" in tl and ("samāpt" in tl or "saṃpūrṇ" in tl):
        cur_work = "PRAD"
      elif "bhāṣyavārtike" in tl:
        cur_work = "VART"
      elif "tattvadīpane" in tl:
        cur_work = "TD"
      elif "pañcapādikā" in tl or "vivaraṇe" in tl or "śāṅkarabhāṣye" in tl:
        cur_work = "SKIP"
    if cur_work in ("RP_AK", "BBP_CIT", "PRAD", "VART") and body:
      tl = body.lower()
      if "jijñāsādhikaraṇaṃ" in tl and ("samāpt" in tl or "saṃpūrṇ" in tl):
        target_f = f111
      elif "janmādyadhikaraṇaṃ" in tl and ("samāpt" in tl or "saṃpūrṇ" in tl):
        target_f = f112
      else:
        target_f = top_to_file[top]
      work_segs[(cur_work, target_f)].append(iast_to_dev(body))

  work_specs = [
      ("RP_AK", "अखण्डानन्द-सरस्वती - ऋजुप्रकाशिका (यान्त्रिक-पाठः)", "bm"),
      ("BBP_CIT", "चित्सुखः - भाष्यभावप्रकाशिका (यान्त्रिक-पाठः)", "mula"),
      ("PRAD", "प्रदीपः (यान्त्रिक-पाठः)", "mula"),
      ("VART", "शारीरकमीमांसाभाष्यवार्तिकम् (यान्त्रिक-पाठः)", "mula"),
  ]
  for key, title, lmode in work_specs:
    for tf in (f111, f112, f113, f114):
      segs = work_segs.get((key, tf), [])
      if segs:
        align_bhashya_tika_across_files(segs, [tf], title, key, lmode, stats, src_ch, dst_ch, prior_weight=0.30)


def run_stages_bcd() -> None:
  print("Indexing all 192 sarva-prastutiH files...")
  adhyasa, adh_list, by_pada, by_sutra = build_corpus_index()
  all_infos = [adhyasa] + adh_list

  stats = Counter()
  src_ch = Counter()
  dst_ch = Counter()

  print("1/9 Aligning Gambhirananda (English)...")
  align_gambhirananda(adhyasa, by_sutra, stats, src_ch, dst_ch)

  print("2/9 Aligning Vireswarananda (English)...")
  align_vireswarananda(by_sutra, stats, src_ch, dst_ch)

  print("3/9 Aligning चित्सुखः - अधिकरणमञ्जरी...")
  align_adhikarana_level_by_pada(
      "in.darsana.advaita.sastra.adhikarana.adhikaranamanjari",
      "चित्सुखः - अधिकरणमञ्जरी (यान्त्रिक-पाठः)",
      "AMJ",
      by_pada,
      stats,
      src_ch,
      dst_ch,
  )

  print("4/9 Aligning अमलानन्दः - शास्त्रदर्पणम्...")
  align_adhikarana_level_by_pada(
      "in.darsana.vedanta.brahmasutra-works.brahmasutra!amalananda",
      "अमलानन्दः - शास्त्रदर्पणम् (यान्त्रिक-पाठः)",
      "SD",
      by_pada,
      stats,
      src_ch,
      dst_ch,
  )

  print("5/9 Aligning सदाशिवेन्द्र-सरस्वती - ब्रह्मसूत्रवृत्तिः...")
  sada_groups = [((1, 1), [1, 2])] + [
      ((a, p), [2 + (a - 1) * 4 + (p - 1)])
      for a in range(1, 5)
      for p in range(1, 5)
      if (a, p) != (1, 1)
  ]
  align_sutra_level_by_pada_groups(
      "in.darsana.vedanta.brahmasutra-works.brahmasutra!sadasivendra-sarasvati",
      "सदाशिवेन्द्र-सरस्वती - ब्रह्मसूत्रवृत्तिः (यान्त्रिक-पाठः)",
      "SADA",
      sada_groups,
      by_pada,
      stats,
      src_ch,
      dst_ch,
  )

  print("6/9 Aligning ब्रह्मानन्द-सरस्वती - वेदान्तसूत्रमुक्तावली...")
  brah_groups = [
      ((1, 1), [1, 2, 3]), ((1, 2), [4, 5]), ((1, 3), [6, 7]), ((1, 4), [8, 9]),
      ((2, 1), [10, 11, 12]), ((2, 2), [13]), ((2, 3), [14]), ((2, 4), [15]),
      ((3, 1), [16]), ((3, 2), [17]), ((3, 3), [18]), ((3, 4), [19]),
      ((4, 1), [20]), ((4, 2), [21]), ((4, 3), [22]), ((4, 4), [23]),
  ]
  align_sutra_level_by_pada_groups(
      "in.darsana.vedanta.brahmasutra-works.brahmasutra!brahmananda-sarasvati",
      "ब्रह्मानन्द-सरस्वती - वेदान्तसूत्रमुक्तावली (यान्त्रिक-पाठः)",
      "VSM",
      brah_groups,
      by_pada,
      stats,
      src_ch,
      dst_ch,
      prior_weight=0.15,
  )

  print("7/9 Aligning अद्वैतानन्दः - ब्रह्मविद्याभरणम्...")
  align_advaitananda(adhyasa, by_pada, stats, src_ch, dst_ch)

  print("8/9 Aligning अनुभूतिस्वरूपाचार्यः - प्रकटार्थविवरणम्...")
  align_anubhuti(by_pada, stats, src_ch, dst_ch)

  print("9/10 Aligning Catuḥsūtrī subcommentaries (भाष्यभानुप्रभा, विवरणम्, भामतीतिलकम्, प्रकाशः, विवरणोपन्यासः)...")
  align_catussutri_works(adhyasa, by_pada, stats, src_ch, dst_ch)

  print("10/10 Aligning विवरणतत्त्वदीपनम् + ऋजुप्रकाशिका / भाष्यभावप्रकाशिका / प्रदीपः / भाष्यवार्तिकम्...")
  align_tattvadipana_and_akhandananda(adhyasa, by_pada, stats, src_ch, dst_ch)

  PRAMANA_TITLES = {
      "Gambhirananda (यान्त्रिक-पाठः)",
      "Vireswarananda (यान्त्रिक-पाठः)",
      "चित्सुखः - अधिकरणमञ्जरी (यान्त्रिक-पाठः)",
      "अमलानन्दः - शास्त्रदर्पणम् (यान्त्रिक-पाठः)",
      "सदाशिवेन्द्र-सरस्वती - ब्रह्मसूत्रवृत्तिः (यान्त्रिक-पाठः)",
      "ब्रह्मानन्द-सरस्वती - वेदान्तसूत्रमुक्तावली (यान्त्रिक-पाठः)",
      "अद्वैतानन्दः - ब्रह्मविद्याभरणम् (यान्त्रिक-पाठः)",
      "अनुभूतिस्वरूपाचार्यः - प्रकटार्थविवरणम् (यान्त्रिक-पाठः)",
      "त्र्यम्बक-शास्त्री - भाष्यभानुप्रभा (यान्त्रिक-पाठः)",
      "प्रकाशात्मयतिः - पञ्चपादिकाविवरणम् (यान्त्रिक-पाठः)",
      "अखण्डानन्द-मुनिः - विवरणतत्त्वदीपनम् (यान्त्रिक-पाठः)",
      "अल्लालासूरिः - भामतीतिलकम् (यान्त्रिक-पाठः)",
      "लक्ष्मीनाथ-झा - प्रकाशः (यान्त्रिक-पाठः)",
      "अखण्डानन्द-सरस्वती - ऋजुप्रकाशिका (यान्त्रिक-पाठः)",
      "चित्सुखः - भाष्यभावप्रकाशिका (यान्त्रिक-पाठः)",
      "प्रदीपः (यान्त्रिक-पाठः)",
      "शारीरकमीमांसाभाष्यवार्तिकम् (यान्त्रिक-पाठः)",
      "रामानन्द-सरस्वती - विवरणोपन्यासः (यान्त्रिक-पाठः)",
  }

  print("Writing & canonically ordering all 192 files...")
  written = 0
  for info in all_infos:
    full_replace = {cl.idx: PRAMANA_TITLES for cl in info.clusters}
    updated = sarva_merger.insert_commentaries_into_wrapped_host(
        info.fm,
        info.tokens,
        info.insertions,
        rename_mula_to=None,
        replace_titles_by_cluster=full_replace,
    )
    updated = reorder_all_wrappers_in_markdown(updated)
    assert details_common.has_balanced_details(updated), f"Unbalanced details in {info.fp}"
    if updated != info.raw:
      with open(info.fp, "w") as out_f:
        out_f.write(updated)
      written += 1

  print(f"\n=== Stages B+C+D+E Complete (updated {written} files) ===")
  for k in ["GAMB", "VIR", "AMJ", "SD", "SADA", "VSM", "ADV", "PV", "BBP", "VIV", "TD", "BT", "LK", "RP_AK", "BBP_CIT", "PRAD", "VART", "VU"]:
    assert src_ch[k] == dst_ch[k], f"Char mismatch for {k}: {src_ch[k]} != {dst_ch[k]}"
    print(f"  {k:8s}: {stats[k]:5d} blocks inserted | {dst_ch[k]:9,d} non-ws chars (100% coverage)")


def run_catussutri_extra_only() -> None:
  """Interleave only विवरणतत्त्वदीपनम् + the 4 new works from bhamati!akhandananda-sarasvati
  into the 5 Catuḥsūtrī host files without touching the rest of the corpus."""
  adhyasa = HostFileInfo(os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md"), 0, 0, 0)
  f111 = HostFileInfo(os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md"), 1, 1, 1)
  f112 = HostFileInfo(os.path.join(SARVA_DIR, "01/01/02_janmAdyadhikaraNam.md"), 1, 1, 2)
  f113 = HostFileInfo(os.path.join(SARVA_DIR, "01/01/03_shAstrayonitvAdhikaraNam.md"), 1, 1, 3)
  f114 = HostFileInfo(os.path.join(SARVA_DIR, "01/01/04_samanvayAdhikaraNam.md"), 1, 1, 4)
  by_pada = {(1, 1): [f111, f112, f113, f114]}
  target_infos = [adhyasa, f111, f112, f113, f114]

  stats = Counter()
  src_ch = Counter()
  dst_ch = Counter()
  align_tattvadipana_and_akhandananda(adhyasa, by_pada, stats, src_ch, dst_ch)

  EXTRA_TITLES = {
      "अखण्डानन्द-मुनिः - विवरणतत्त्वदीपनम् (यान्त्रिक-पाठः)",
      "अखण्डानन्द-सरस्वती - ऋजुप्रकाशिका (यान्त्रिक-पाठः)",
      "चित्सुखः - भाष्यभावप्रकाशिका (यान्त्रिक-पाठः)",
      "प्रदीपः (यान्त्रिक-पाठः)",
      "शारीरकमीमांसाभाष्यवार्तिकम् (यान्त्रिक-पाठः)",
  }

  written = 0
  for info in target_infos:
    full_replace = {cl.idx: EXTRA_TITLES for cl in info.clusters}
    updated = sarva_merger.insert_commentaries_into_wrapped_host(
        info.fm,
        info.tokens,
        info.insertions,
        rename_mula_to=None,
        replace_titles_by_cluster=full_replace,
    )
    updated = reorder_all_wrappers_in_markdown(updated)
    assert details_common.has_balanced_details(updated), f"Unbalanced details in {info.fp}"
    if updated != info.raw:
      with open(info.fp, "w") as out_f:
        out_f.write(updated)
      written += 1

  print(f"\n=== Catuḥsūtrī Extra Interleaving Complete (updated {written} files) ===")
  for k in ["TD", "RP_AK", "BBP_CIT", "PRAD", "VART"]:
    assert src_ch[k] == dst_ch[k], f"Char mismatch for {k}: {src_ch[k]} != {dst_ch[k]}"
    print(f"  {k:8s}: {stats[k]:5d} blocks inserted | {dst_ch[k]:9,d} non-ws chars (100% coverage)")


if __name__ == "__main__":
  import sys
  if "--extra-only" in sys.argv:
    run_catussutri_extra_only()
  else:
    run_stages_bcd()
