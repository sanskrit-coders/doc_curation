"""Interleave Advaita Sharada side-by-side & clean-typed subcommentaries into Brahma-sūtra sarva-prastutiH.

Sources interleaved (all cleanly typed, no OCR errors):
1. उत्तमज्ञयतिः - वक्तव्यकाशिका  (Advaita Sharada /split/panchapadika/1..9/VK/)
2. अमलानन्दः - वेदान्तकल्पतरुः  (Advaita Sharada /read/kalpataru/1..4 + /split/bhamati/1-1..1-2/BMK/)
3. अप्पय्य-दीक्षितः - कल्पतरुपरिमलः  (Advaita Sharada /read/parimala/1..4 + /split/kalpataru/1..4/PML/)
4. पूर्णानन्द-सरस्वती - पूर्णानन्दीया  (Advaita Sharada /read/purnanandi/1..9-2/)
5. भारती-तीर्थः - वैयासिक-न्याय-माला (complete Adhyāya 2 + prose विस्तरः for Adhyāyas 1, 3, 4)
6. विद्यारण्यः - विवरणप्रमेयसङ्ग्रहः  (Advaita Sharada /read/vivaranaprameyasangraha/1..4/)
7. अप्पय्य-दीक्षितः - न्यायरक्षामणिः  (local appayyaH/nyAya-raxA-maNiH/01/01..04.md, Adhyāya 1)
"""

from __future__ import annotations

import json
import math
import os
import re
from collections import Counter, defaultdict
from typing import Dict, List, Optional, Sequence, Tuple

from bs4 import BeautifulSoup
from indic_transliteration import sanscript

from doc_curation.md.content_processor.commentary import sarva_merger
from doc_curation.md.content_processor.details import common as details_common

CACHE_DIR = "/tmp/opencode/advaita_sharada_cache"
SARVA_DIR = (
    "/home/vvasuki/gitland/vishvAsa/AgamaH_brAhmaH/content/shAnkara-darshanam/"
    "tattvam/shankaraH/brahma-sUtrANi/sarva-prastutiH"
)
NYAYARAKSHAMANI_DIR = (
    "/home/vvasuki/gitland/vishvAsa/AgamaH_brAhmaH/content/shAnkara-darshanam/"
    "tattvam/appayyaH/nyAya-raxA-maNiH/01"
)

DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")
PRATIKA_LINE_RE = re.compile(
    r"^[^\n]{2,110}?(?:इति\s*[।॥]?|इत्यादि\s*[।॥]?|इत्याह\s*[—–\-:]?\s*|इति\s*॥\s*[०-९0-9]+\s*॥)\s*$"
)
SUTRA_END_RE = re.compile(r"॥\s*([०-९0-9]+)\s*॥\s*$")


def clean_as_html(html: str, *, line_sep: str = "  \n") -> str:
  """Convert an Advaita Sharada HTML fragment to clean Devanagari Markdown."""
  soup = BeautifulSoup(html, "html.parser")
  for sp in soup.select("span.pratika-head, span.pratika"):
    txt = sp.get_text(" ", strip=True).replace("\u00ad", "").replace("\u00a0", " ")
    if txt:
      sp.replace_with(f"**{txt}**")
  raw = re.sub(r"<br\s*/?>", "\n", str(soup))
  text = BeautifulSoup(raw, "html.parser").get_text()
  text = text.replace("\u00ad", "").replace("\u00a0", " ")
  lines = [re.sub(r"[ \t]+", " ", ln).strip() for ln in text.splitlines()]
  lines = [ln for ln in lines if ln]
  return line_sep.join(lines).strip()


def norm_slp1(text: str) -> str:
  """Normalize Devanagari text to compact SLP1 letters for pratīka / 4-gram matching."""
  text = text.replace("\u00ad", "").replace("-", "").replace("'", "").replace("ऽ", "")
  text = re.sub(r"\*\*|[^\u0900-\u097f\s]", " ", text)
  slp = sanscript.transliterate(text, sanscript.DEVANAGARI, sanscript.SLP1)
  slp = re.sub(r"[^a-zA-Z]", "", slp)
  # Normalize anusvāra / visarga / nasals loosely
  slp = re.sub(r"[MNRn]", "n", slp)
  slp = slp.replace("H", "s")
  return slp


def make_ngrams(s: str, n: int = 4) -> Counter:
  if len(s) < n:
    return Counter([s]) if s else Counter()
  return Counter(s[i : i + n] for i in range(len(s) - n + 1))


def extract_leading_pratika_slp1(text: str) -> str:
  """Extract the leading pratīka (bold or before 'इति') from a commentary segment."""
  first_lines = " ".join(text.splitlines()[:3])
  m = re.search(r"\*\*([^*]{2,90})\*\*", first_lines)
  if m:
    cand = re.sub(r"\s*इत्य्?\s*आदि.*|\s*इति.*", "", m.group(1)).strip()
    s = norm_slp1(cand)
    if len(s) >= 3:
      return s
  m2 = re.search(r"([^\n।॥—–\-]{2,70}?)\s*(?:इति|इत्यादि|इत्याह)", first_lines)
  if m2:
    s = norm_slp1(m2.group(1))
    if len(s) >= 3:
      return s
  return ""


def align_segments_monotonic_dp(
    segments: Sequence[str],
    target_texts: Sequence[str],
    *,
    prior_weight: float = 0.25,
) -> List[int]:
  """Align ordered commentary segments monotonically onto ordered target clusters.

  Returns a list of target indices (len == len(segments)) in non-decreasing order.
  Uses IDF-weighted 4-gram overlap + leading pratīka substring bonus + soft positional prior.
  """
  m = len(segments)
  k = len(target_texts)
  if m == 0 or k == 0:
    return [0] * m
  if k == 1:
    return [0] * m

  t_slp = [norm_slp1(t) for t in target_texts]
  t_grams = [set(make_ngrams(s, 4).keys()) for s in t_slp]
  df = Counter()
  for gset in t_grams:
    for g in gset:
      df[g] += 1
  idf = {g: math.log((k + 1.0) / (c + 0.5)) for g, c in df.items()}

  # Precompute score matrix [m][k]
  scores = [[0.0] * k for _ in range(m)]
  for i, seg in enumerate(segments):
    seg_slp = norm_slp1(seg[:600])  # head carries pratīka & key vocabulary
    seg_grams = set(make_ngrams(seg_slp, 4).keys())
    pratika = extract_leading_pratika_slp1(seg)
    exp_pos = (i / max(m - 1, 1)) * (k - 1) if m > 1 else 0.0
    for j in range(k):
      sc = 0.0
      if seg_grams and t_grams[j]:
        shared = seg_grams & t_grams[j]
        if shared:
          w_sum = sum(idf.get(g, 1.0) for g in shared)
          denom = math.sqrt(len(seg_grams) * len(t_grams[j])) + 5.0
          sc += 6.0 * (w_sum / denom)
      if pratika and len(pratika) >= 4:
        if pratika in t_slp[j]:
          sc += 4.5 + min(len(pratika), 18) * 0.15
        elif len(pratika) >= 7 and pratika[:6] in t_slp[j]:
          sc += 2.2
      # Gentle positional prior to break ties monotonically
      pos_dist = abs(j - exp_pos) / max(k - 1, 1)
      sc -= prior_weight * pos_dist
      scores[i][j] = sc

  # Monotonic DP: dp[i][j] = max score assigning seg 0..i with seg i -> target j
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

  # Backtrack
  res = [0] * m
  best_last = max(range(k), key=lambda j: dp[m - 1][j])
  res[m - 1] = best_last
  for i in range(m - 1, 0, -1):
    res[i - 1] = parent[i][res[i]]
  return res


def split_as_unit_into_pratika_segments(html: str, *, min_chars: int = 120) -> List[str]:
  """Split a large Advaita Sharada adhikaraṇa unit (Kalpataru/Parimala) at pratīka lines."""
  soup = BeautifulSoup(html, "html.parser")
  for sp in soup.select("span.pratika-head, span.pratika"):
    txt = sp.get_text(" ", strip=True).replace("\u00ad", "").replace("\u00a0", " ")
    if txt:
      sp.replace_with(f"**{txt}**")
  raw_lines = re.split(r"<br\s*/?>", str(soup))
  lines = []
  for rl in raw_lines:
    t = BeautifulSoup(rl, "html.parser").get_text().replace("\u00ad", "").replace("\u00a0", " ")
    t = re.sub(r"[ \t]+", " ", t).strip()
    if t:
      lines.append(t)
  if not lines:
    return []

  def is_pratika_start(ln: str) -> bool:
    if ln.startswith("**") and ln.endswith("**") and len(ln) <= 120:
      return True
    if len(ln) <= 85 and re.search(r"(?:इति|इत्यादि)\s*[।॥]?\s*(?:॥\s*[०-९0-9]+\s*॥)?$", ln):
      # Avoid splitting on short closing sentences that aren't pratīkas
      if not ln.startswith(("अतः", "तस्मात्", "एवम्", "इति ")):
        return True
    return False

  segs: List[List[str]] = []
  cur: List[str] = []
  cur_len = 0
  for ln in lines:
    if cur and cur_len >= min_chars and is_pratika_start(ln):
      segs.append(cur)
      cur = [ln]
      cur_len = len(ln)
    else:
      cur.append(ln)
      cur_len += len(ln)
  if cur:
    segs.append(cur)

  # Format each segment cleanly (bolding standalone pratīka lead line if short)
  out = []
  for grp in segs:
    first = grp[0]
    if (
        len(grp) > 1
        and not first.startswith("**")
        and len(first) <= 85
        and re.search(r"(?:इति|इत्यादि)\s*[।॥]?$", first)
    ):
      grp = [f"**{first}**"] + grp[1:]
    out.append("  \n".join(grp))
  return out


def list_adhikarana_files() -> List[Tuple[int, int, int, str]]:
  """Return [(adhyaya, pada, adhikarana_in_pada, path), ...] for all 191 adhikaraṇa files."""
  out = []
  for a in range(1, 5):
    for p in range(1, 5):
      d = os.path.join(SARVA_DIR, f"{a:02d}", f"{p:02d}")
      mds = sorted(f for f in os.listdir(d) if f.endswith(".md") and f != "_index.md")
      for idx, fn in enumerate(mds, 1):
        out.append((a, p, idx, os.path.join(d, fn)))
  assert len(out) == 191, f"Expected 191 adhikarana files, got {len(out)}"
  return out


def extract_cluster_layer_text(
    tokens: Sequence[Tuple[str, ...]],
    titles: Sequence[str],
) -> Dict[int, str]:
  """For each WRAPPED_CLUSTER idx, concatenate inner block bodies whose title is in `titles`."""
  title_set = set(titles)
  out: Dict[int, str] = {}
  for tok in tokens:
    if tok[0] != "WRAPPED_CLUSTER":
      continue
    cl = tok[1]
    post_pieces = tok[2]
    parts = []
    for pblk, _ in post_pieces:
      if pblk is None:
        continue
      if pblk.title.strip() == "सर्वाष् टीकाः":
        for inner in details_common.parse_details(pblk.body_raw, skip_js_includes=True, recursive=True):
          if inner.title.strip() in title_set:
            parts.append(inner.body_raw.strip())
      elif pblk.title.strip() in title_set:
        parts.append(pblk.body_raw.strip())
    out[cl.idx] = "\n\n".join(parts)
  return out


def find_first_sutra_cluster(clusters: Sequence[sarva_merger.HostCluster]) -> int:
  for cl in clusters:
    txt = cl.mula_body.strip()
    if SUTRA_END_RE.search(txt) and len(txt) < 250:
      return cl.idx
  return 0


def find_all_sutra_clusters(clusters: Sequence[sarva_merger.HostCluster]) -> List[Tuple[int, int, str]]:
  """Return [(cluster_idx, sutra_num, mula_text), ...] for sūtra clusters in a file.

  Rejects 2-line Vaiyāsikanyāyamālā kārikās or quoted ślokas by requiring a single-line sūtra
  with exactly one trailing `॥ N ॥` marker (`txt.count("॥") == 2`, no internal newline).
  """
  res = []
  seen_nums = set()
  for cl in clusters:
    txt = cl.mula_body.strip()
    if "\n" in txt or len(txt) >= 180 or txt.count("॥") != 2:
      continue
    m = SUTRA_END_RE.search(txt)
    if m:
      num = int(m.group(1).translate(DEV_TO_ASCII))
      if num not in seen_nums:
        seen_nums.add(num)
        res.append((cl.idx, num, txt))
  return res


# ---------------------------------------------------------------------------
# Source loaders (from Advaita Sharada cache + local Nyāyarakṣāmaṇi)
# ---------------------------------------------------------------------------

def load_vaktavyakashika() -> Dict[str, List[Tuple[str, str]]]:
  """Load उत्तमज्ञयतिः - वक्तव्यकाशिका grouped by target file (Adhyāsa + 1.1.1..1.1.4).

  Uses Advaita Sharada's exact PP -> VK /split/ pairs and PP paragraph texts so each VK group
  is matched to the exact पद्मपादः - पञ्चपादिका cluster!
  Returns {file_path: [(pp_text_for_matching, formatted_vk_markdown), ...]}.
  """
  # Varnaka -> target file mapping
  # Varnaka 1 = Adhyasa; Varnakas 2-4 = 1.1.1; Varnakas 5-6 = 1.1.2; Varnaka 7 = 1.1.3; Varnakas 8-9 = 1.1.4
  varnaka_to_file = {
      1: os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md"),
      2: os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md"),
      3: os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md"),
      4: os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md"),
      5: os.path.join(SARVA_DIR, "01/01/02_janmAdyadhikaraNam.md"),
      6: os.path.join(SARVA_DIR, "01/01/02_janmAdyadhikaraNam.md"),
      7: os.path.join(SARVA_DIR, "01/01/03_shAstrayonitvAdhikaraNam.md"),
      8: os.path.join(SARVA_DIR, "01/01/04_samanvayAdhikaraNam.md"),
      9: os.path.join(SARVA_DIR, "01/01/04_samanvayAdhikaraNam.md"),
  }
  by_file: Dict[str, List[Tuple[str, str]]] = defaultdict(list)
  for ch in range(1, 10):
    read_soup = BeautifulSoup(open(f"{CACHE_DIR}/read/panchapadika/{ch}.html").read(), "html.parser")
    pp_texts = {}
    for u in read_soup.select("p.unit, div.unit"):
      uid = u.get("id")
      if uid:
        pp_texts[uid] = clean_as_html(u.decode_contents(), line_sep=" ")
    vk_json = json.load(open(f"{CACHE_DIR}/vyakhya/panchapadika/{ch}.VK.json"))
    split_soup = BeautifulSoup(open(f"{CACHE_DIR}/split/panchapadika/{ch}.VK.html").read(), "html.parser")
    pairs = json.loads(split_soup.find("div", class_="panes")["data-pairs"])
    target_fp = varnaka_to_file[ch]
    for pair in pairs:
      pp_id = pair["base"]
      items = vk_json.get(pp_id, [])
      if not items:
        continue
      parts = []
      for it in items:
        lemma = (it.get("lemma") or "").replace("\u00ad", "").strip()
        body = clean_as_html(it.get("html", ""), line_sep="  \n")
        if not body:
          continue
        if lemma and not body.startswith(f"**{lemma}"):
          parts.append(f"**{lemma}**  \n{body}")
        else:
          parts.append(body)
      if parts:
        by_file[target_fp].append((pp_texts.get(pp_id, ""), "\n\n".join(parts)))
  return by_file


def load_kalpataru(adh_files: Sequence[Tuple[int, int, int, str]]) -> Tuple[List[str], Dict[str, str]]:
  """Load अमलानन्दः - वेदान्तकल्पतरुः: (adhyasa_units_html, {file_path: unit_html})."""
  adhyasa_units: List[str] = []
  by_file: Dict[str, str] = {}
  # Build index: (a, p) -> list of file paths
  files_by_ap: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  for a, p, _, fp in adh_files:
    files_by_ap[(a, p)].append(fp)

  seen_per_ap: Dict[Tuple[int, int], int] = defaultdict(int)
  for ch in ["1", "2", "3", "4"]:
    soup = BeautifulSoup(open(f"{CACHE_DIR}/read/kalpataru/{ch}.html").read(), "html.parser")
    for u in soup.select("p.unit, div.unit"):
      uid = u.get("id") or ""
      m = re.match(r"BMK_C(\d+)_S(\d+)_A(\d+)$", uid)
      if m:
        ap = (int(m.group(1)), int(m.group(2)))
        idx = seen_per_ap[ap]
        seen_per_ap[ap] += 1
        fp = files_by_ap[ap][idx]
        by_file[fp] = u.decode_contents()
      else:
        adhyasa_units.append(u.decode_contents())
  assert len(by_file) == 191, f"Expected 191 Kalpataru adhikaranas, got {len(by_file)}"
  return adhyasa_units, by_file


def load_parimala(adh_files: Sequence[Tuple[int, int, int, str]]) -> Tuple[str, Dict[str, str]]:
  """Load अप्पय्य-दीक्षितः - कल्पतरुपरिमलः: (adhyasa_html, {file_path: html})."""
  # Map BMK _A### global index (1..191) directly to adh_files[0..190]!
  a_num_to_file = {i + 1: fp for i, (_, _, _, fp) in enumerate(adh_files)}
  adhyasa_html = ""
  by_file: Dict[str, str] = {}
  for ch in ["1", "2", "3", "4"]:
    soup = BeautifulSoup(open(f"{CACHE_DIR}/read/parimala/{ch}.html").read(), "html.parser")
    for u in soup.select("p.unit, div.unit"):
      uid = u.get("id") or ""
      m = re.match(r"PML_C(\d+)_S(\d+)_A(\d+)$", uid)
      if not m:
        continue
      a_num = int(m.group(3))
      fp = a_num_to_file[a_num]
      raw_html = u.decode_contents()
      if uid == "PML_C01_S01_A001":
        # Split cleanly at 'वृत्तिव्यक्तेति ।' (boundary between Adhyāsa and 1.1.1)
        parts = re.split(r"<br\s*/?>", raw_html)
        split_idx = None
        for idx, part in enumerate(parts):
          txt = BeautifulSoup(part, "html.parser").get_text().replace("\u00ad", "").strip()
          if txt.startswith("वृत्तिव्यक्तेति"):
            split_idx = idx
            break
        assert split_idx is not None, "Could not find वृत्तिव्यक्तेति split point in PML_C01_S01_A001"
        adhyasa_html = "<br/>".join(parts[:split_idx])
        by_file[fp] = "<br/>".join(parts[split_idx:])
      else:
        by_file[fp] = raw_html
  assert len(by_file) == 189, f"Expected 189 Parimala adhikaranas, got {len(by_file)}"
  return adhyasa_html, by_file


def load_purnanandi() -> Dict[str, List[str]]:
  """Load पूर्णानन्द-सरस्वती - पूर्णानन्दीया grouped by target file (Adhyāsa + 1.1.1..1.1.4)."""
  chunk_to_file = {
      "1": os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md"),
      "2": os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md"),
      "3": os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md"),
      "4": os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md"),
      "5": os.path.join(SARVA_DIR, "01/01/02_janmAdyadhikaraNam.md"),
      "6": os.path.join(SARVA_DIR, "01/01/02_janmAdyadhikaraNam.md"),
      "7": os.path.join(SARVA_DIR, "01/01/03_shAstrayonitvAdhikaraNam.md"),
      "8": os.path.join(SARVA_DIR, "01/01/04_samanvayAdhikaraNam.md"),
      "9-1": os.path.join(SARVA_DIR, "01/01/04_samanvayAdhikaraNam.md"),
      "9-2": os.path.join(SARVA_DIR, "01/01/04_samanvayAdhikaraNam.md"),
  }
  by_file: Dict[str, List[str]] = defaultdict(list)
  for ch, fp in chunk_to_file.items():
    soup = BeautifulSoup(open(f"{CACHE_DIR}/read/purnanandi/{ch}.html").read(), "html.parser")
    for u in soup.select("p.unit, div.unit"):
      txt = clean_as_html(u.decode_contents(), line_sep="  \n")
      if txt:
        by_file[fp].append(txt)
  return by_file


def load_vaiyasika_nyayamala(adh_files: Sequence[Tuple[int, int, int, str]]) -> Dict[str, str]:
  """Load complete भारती-तीर्थः - वैयासिक-न्याय-माला (all 191 adhikaraṇas with verses + prose)."""
  files_by_ap: Dict[Tuple[int, int], List[str]] = defaultdict(list)
  for a, p, _, fp in adh_files:
    files_by_ap[(a, p)].append(fp)

  units_by_ap: Dict[Tuple[int, int], List[Tuple[str, str]]] = defaultdict(list)
  for ch in ["1", "2", "3", "4"]:
    soup = BeautifulSoup(open(f"{CACHE_DIR}/read/vaiyasika-nyayamala/{ch}.html").read(), "html.parser")
    for u in soup.select("p.unit, div.unit"):
      uid = u.get("id") or ""
      m = re.match(r"VN_C(\d+)_S(\d+)_P(\d+)$", uid)
      if m:
        ap = (int(m.group(1)), int(m.group(2)))
        units_by_ap[ap].append((uid, clean_as_html(u.decode_contents(), line_sep="  \n")))

  by_file: Dict[str, str] = {}
  for ap, fps in files_by_ap.items():
    us = units_by_ap[ap]
    if ap == (1, 1):
      # VN_C01_S01_P0001 is intro/mangala -> merge with P0002 (jijnasadhikaranam)
      assert len(us) == len(fps) + 1
      merged = [(us[0][0], us[0][1] + "\n\n" + us[1][1])] + us[2:]
      us = merged
    elif ap == (1, 3):
      # P0024 (dahara) + P0025 (prajapatividya) both belong to 05_daharAdhikaraNam.md (index 4)
      assert len(us) == len(fps) + 1
      merged = us[:4] + [(us[4][0], us[4][1] + "\n\n" + us[5][1])] + us[6:]
      us = merged
    assert len(us) == len(fps), f"VN mismatch at {ap}: {len(us)} vs {len(fps)}"
    for fp, (_, txt) in zip(fps, us):
      by_file[fp] = txt
  return by_file


def load_vivaranaprameyasangraha() -> Dict[str, List[str]]:
  """Load विद्यारण्यः - विवरणप्रमेयसङ्ग्रहः grouped by Adhyāsa + 1.1.1..1.1.4."""
  by_file: Dict[str, List[str]] = defaultdict(list)
  # Chunk 1 has Varnaka 1 (Adhyasa) + Varnakas 2-4 (1.1.1). Let's find Varnaka 2 heading!
  s1 = BeautifulSoup(open(f"{CACHE_DIR}/read/vivaranaprameyasangraha/1.html").read(), "html.parser")
  u1 = [clean_as_html(u.decode_contents(), line_sep="  \n") for u in s1.select("p.unit, div.unit")]
  u1 = [t for t in u1 if t]
  split_v2 = None
  for idx, t in enumerate(u1):
    if re.search(r"द्वितीयं?\s*वर्णक", t) and idx > 10:
      split_v2 = idx
      break
  if split_v2 is not None:
    by_file[os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md")].extend(u1[:split_v2])
    by_file[os.path.join(SARVA_DIR, "01/01/01_jijnAsAdhikaraNam.md")].extend(u1[split_v2:])
  else:
    by_file[os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md")].extend(u1)

  for ch, rel in [
      ("2", "01/01/02_janmAdyadhikaraNam.md"),
      ("3", "01/01/03_shAstrayonitvAdhikaraNam.md"),
      ("4", "01/01/04_samanvayAdhikaraNam.md"),
  ]:
    s = BeautifulSoup(open(f"{CACHE_DIR}/read/vivaranaprameyasangraha/{ch}.html").read(), "html.parser")
    us = [clean_as_html(u.decode_contents(), line_sep="  \n") for u in s.select("p.unit, div.unit")]
    by_file[os.path.join(SARVA_DIR, rel)].extend(t for t in us if t)
  return by_file


def load_nyayarakshamani(adh_files: Sequence[Tuple[int, int, int, str]]) -> Dict[str, List[Tuple[Optional[int], str]]]:
  """Load अप्पय्य-दीक्षितः - न्यायरक्षामणिः (Adhyāya 1, all 4 pādas) mapped by sūtra number to files."""
  files_by_pada: Dict[int, List[str]] = defaultdict(list)
  for a, p, _, fp in adh_files:
    if a == 1:
      files_by_pada[p].append(fp)

  # Map each (pada, sutra_num) -> file_path by reading local sarva-prastutiH sūtras!
  sutra_to_file: Dict[Tuple[int, int], str] = {}
  for p in range(1, 5):
    for fp in files_by_pada[p]:
      _, _, clusters = sarva_merger.parse_wrapped_host_clusters(open(fp).read())
      for _, snum, _ in find_all_sutra_clusters(clusters):
        sutra_to_file[(p, snum)] = fp

  # Regex to detect sūtra header paragraphs in appayyaH/nyAya-raxA-maNiH/01/01..04.md
  # e.g. 'आनुमानिकमप्येकेषामिति चेन्न शरीररूपकविन्यस्तगृहीतेर्दर्शयति च ॥१॥'
  # or 'अथातो ब्रह्मजिज्ञासा ॥१॥' or '॥ १-१-१ ॥'
  sutra_hdr_re = re.compile(r"(?:॥|।)\s*(?:[१1]\s*[-–.]\s*[१-४1-4]\s*[-–.]\s*)?([०-९0-9]+)\s*(?:॥|।)\s*$")

  by_file: Dict[str, List[Tuple[Optional[int], str]]] = defaultdict(list)
  for p in range(1, 5):
    fp_src = os.path.join(NYAYARAKSHAMANI_DIR, f"{p:02d}.md")
    _, body = sarva_merger.strip_frontmatter(open(fp_src).read())
    paras = [pr.strip() for pr in re.split(r"\n\s*\n", body) if pr.strip()]
    max_sutra = max(sn for (pp, sn) in sutra_to_file if pp == p)

    # Identify monotonic sūtra header positions
    cur_sutra = 1
    chunks: List[Tuple[int, List[str]]] = []
    cur_buf: List[str] = []
    for pr in paras:
      flat = re.sub(r"\s+", " ", pr)
      m = sutra_hdr_re.search(flat)
      is_hdr = False
      if m and len(flat) < 180 and not flat.startswith("इति"):
        cand = int(m.group(1).translate(DEV_TO_ASCII))
        # Also confirm against actual sūtra text if cand is in valid monotonic range
        if cur_sutra <= cand <= min(cur_sutra + 3, max_sutra) and (p, cand) in sutra_to_file:
          # Avoid matching verse numbers like १ ॥ in mangala verses (check if cand == 1 & already at start)
          if cand > cur_sutra or (cand == 1 and not chunks and len(cur_buf) <= 6):
            is_hdr = True
            if cur_buf:
              chunks.append((cur_sutra, cur_buf))
            cur_sutra = cand
            cur_buf = [pr]
      if not is_hdr:
        cur_buf.append(pr)
    if cur_buf:
      chunks.append((cur_sutra, cur_buf))

    for snum, buf in chunks:
      target_fp = sutra_to_file[(p, snum)]
      by_file[target_fp].append((snum, "\n\n".join(buf)))
  return by_file


# ---------------------------------------------------------------------------
# Main Stage A driver
# ---------------------------------------------------------------------------

def run_stage_a() -> None:
  adh_files = list_adhikarana_files()
  adhyasa_fp = os.path.join(SARVA_DIR, "0_adhyAsa-bhAShyam.md")
  all_files = [adhyasa_fp] + [fp for _, _, _, fp in adh_files]

  print("Loading Advaita Sharada & Nyāyarakṣāmaṇi sources...")
  vk_by_file = load_vaktavyakashika()
  k_adhyasa_htmls, k_by_file = load_kalpataru(adh_files)
  p_adhyasa_html, p_by_file = load_parimala(adh_files)
  pn_by_file = load_purnanandi()
  vn_by_file = load_vaiyasika_nyayamala(adh_files)
  vps_by_file = load_vivaranaprameyasangraha()
  nrm_by_file = load_nyayarakshamani(adh_files)

  stats = Counter()
  src_chars = Counter()
  dst_chars = Counter()

  for fp in all_files:
    raw = open(fp).read()
    fm, tokens, clusters = sarva_merger.parse_wrapped_host_clusters(raw)
    if not clusters:
      continue

    mula_texts = [cl.mula_body for cl in clusters]
    pp_map = extract_cluster_layer_text(tokens, ["पद्मपादः - पञ्चपादिका"])
    bm_map = extract_cluster_layer_text(tokens, ["वाचस्पति-मिश्रः - भामती"])
    rp_map = extract_cluster_layer_text(tokens, ["गोविन्दानन्दः - रत्नप्रभा"])
    vn_existing = extract_cluster_layer_text(tokens, ["भारती-तीर्थः - वैयासिक-न्याय-माला"])

    insertions: Dict[int, List[Tuple[str, str]]] = defaultdict(list)
    replace_titles: Dict[int, set] = defaultdict(set)
    first_sutra_idx = find_first_sutra_cluster(clusters)
    sutra_clusters = find_all_sutra_clusters(clusters)
    sutra_num_to_idx = {sn: idx for idx, sn, _ in sutra_clusters}

    # --- 1. भारती-तीर्थः - वैयासिक-न्याय-माला ---
    if fp in vn_by_file:
      vn_txt = vn_by_file[fp]
      src_chars["VN"] += len(re.sub(r"\s+", "", vn_txt))
      has_existing_vn = any(v.strip() for v in vn_existing.values())
      title = (
          "भारती-तीर्थः - वैयासिक-न्याय-माला (विस्तरः)"
          if has_existing_vn
          else "भारती-तीर्थः - वैयासिक-न्याय-माला"
      )
      insertions[first_sutra_idx].append((title, vn_txt))
      replace_titles[first_sutra_idx].add(title)
      stats["VN"] += 1
      dst_chars["VN"] += len(re.sub(r"\s+", "", vn_txt))

    # --- 2. अप्पय्य-दीक्षितः - न्यायरक्षामणिः (Adhyāya 1) ---
    if fp in nrm_by_file:
      nrm_title = "अप्पय्य-दीक्षितः - न्यायरक्षामणिः"
      for snum, txt in nrm_by_file[fp]:
        src_chars["NRM"] += len(re.sub(r"\s+", "", txt))
        t_idx = sutra_num_to_idx.get(snum, first_sutra_idx)
        insertions[t_idx].append((nrm_title, txt))
        replace_titles[t_idx].add(nrm_title)
        stats["NRM"] += 1
        dst_chars["NRM"] += len(re.sub(r"\s+", "", txt))

    # --- 3. उत्तमज्ञयतिः - वक्तव्यकाशिका (aligned to पद्मपादः - पञ्चपादिका clusters) ---
    if fp in vk_by_file:
      vk_title = "उत्तमज्ञयतिः - वक्तव्यकाशिका"
      pp_indices = [cl.idx for cl in clusters if pp_map.get(cl.idx, "").strip()]
      if not pp_indices:
        pp_indices = [cl.idx for cl in clusters]
      pp_targets = [pp_map.get(i, "") or mula_texts[i] for i in pp_indices]
      vk_entries = vk_by_file[fp]
      match_queries = [q if q.strip() else body[:300] for q, body in vk_entries]
      mapped = align_segments_monotonic_dp(match_queries, pp_targets, prior_weight=0.3)
      grouped_vk: Dict[int, List[str]] = defaultdict(list)
      for (_, body), pos in zip(vk_entries, mapped):
        src_chars["VK"] += len(re.sub(r"\s+", "", body))
        grouped_vk[pp_indices[pos]].append(body)
      for cidx, bodies in grouped_vk.items():
        merged = "\n\n".join(bodies)
        insertions[cidx].append((vk_title, merged))
        replace_titles[cidx].add(vk_title)
        stats["VK"] += 1
        dst_chars["VK"] += len(re.sub(r"\s+", "", merged))

    # --- 4. विद्यारण्यः - विवरणप्रमेयसङ्ग्रहः ---
    if fp in vps_by_file:
      vps_title = "विद्यारण्यः - विवरणप्रमेयसङ्ग्रहः"
      vps_units = vps_by_file[fp]
      pp_indices = [cl.idx for cl in clusters if pp_map.get(cl.idx, "").strip()]
      if len(pp_indices) < 2:
        pp_indices = [cl.idx for cl in clusters]
      targets = [(pp_map.get(i, "") + "\n" + mula_texts[i]) for i in pp_indices]
      mapped = align_segments_monotonic_dp(vps_units, targets, prior_weight=0.35)
      grouped_vps: Dict[int, List[str]] = defaultdict(list)
      for seg, pos in zip(vps_units, mapped):
        src_chars["VPS"] += len(re.sub(r"\s+", "", seg))
        grouped_vps[pp_indices[pos]].append(seg)
      for cidx, bodies in grouped_vps.items():
        merged = "\n\n".join(bodies)
        insertions[cidx].append((vps_title, merged))
        replace_titles[cidx].add(vps_title)
        stats["VPS"] += 1
        dst_chars["VPS"] += len(re.sub(r"\s+", "", merged))

    # --- 5. अमलानन्दः - वेदान्तकल्पतरुः (aligned to वाचस्पति-मिश्रः - भामती clusters) ---
    kalpataru_by_cluster: Dict[int, str] = {}
    k_title = "अमलानन्दः - वेदान्तकल्पतरुः"
    k_segs: List[str] = []
    if fp == adhyasa_fp:
      k_segs = [clean_as_html(h, line_sep="  \n") for h in k_adhyasa_htmls]
      k_segs = [s for s in k_segs if s]
    elif fp in k_by_file:
      k_segs = split_as_unit_into_pratika_segments(k_by_file[fp], min_chars=150)

    if k_segs:
      bm_indices = [cl.idx for cl in clusters if bm_map.get(cl.idx, "").strip()]
      if not bm_indices:
        bm_indices = [cl.idx for cl in clusters]
      bm_targets = [(bm_map.get(i, "") + "\n" + mula_texts[i]) for i in bm_indices]
      mapped = align_segments_monotonic_dp(k_segs, bm_targets, prior_weight=0.3)
      grouped_k: Dict[int, List[str]] = defaultdict(list)
      for seg, pos in zip(k_segs, mapped):
        src_chars["BMK"] += len(re.sub(r"\s+", "", seg))
        grouped_k[bm_indices[pos]].append(seg)
      for cidx, bodies in grouped_k.items():
        merged = "\n\n".join(bodies)
        kalpataru_by_cluster[cidx] = merged
        insertions[cidx].append((k_title, merged))
        replace_titles[cidx].add(k_title)
        stats["BMK"] += 1
        dst_chars["BMK"] += len(re.sub(r"\s+", "", merged))

    # --- 6. अप्पय्य-दीक्षितः - कल्पतरुपरिमलः (aligned to Kalpataru + Bhāmatī clusters) ---
    p_title = "अप्पय्य-दीक्षितः - कल्पतरुपरिमलः"
    p_html = p_adhyasa_html if fp == adhyasa_fp else p_by_file.get(fp, "")
    if p_html:
      p_segs = split_as_unit_into_pratika_segments(p_html, min_chars=200)
      if p_segs:
        k_indices = sorted(kalpataru_by_cluster.keys())
        if not k_indices:
          k_indices = [cl.idx for cl in clusters if bm_map.get(cl.idx, "").strip()] or [cl.idx for cl in clusters]
        k_targets = [
            (kalpataru_by_cluster.get(i, "") + "\n" + bm_map.get(i, "") + "\n" + mula_texts[i])
            for i in k_indices
        ]
        mapped = align_segments_monotonic_dp(p_segs, k_targets, prior_weight=0.3)
        grouped_p: Dict[int, List[str]] = defaultdict(list)
        for seg, pos in zip(p_segs, mapped):
          src_chars["PML"] += len(re.sub(r"\s+", "", seg))
          grouped_p[k_indices[pos]].append(seg)
        for cidx, bodies in grouped_p.items():
          merged = "\n\n".join(bodies)
          insertions[cidx].append((p_title, merged))
          replace_titles[cidx].add(p_title)
          stats["PML"] += 1
          dst_chars["PML"] += len(re.sub(r"\s+", "", merged))

    # --- 7. पूर्णानन्द-सरस्वती - पूर्णानन्दीया (aligned to गोविन्दानन्दः - रत्नप्रभा clusters) ---
    if fp in pn_by_file:
      pn_title = "पूर्णानन्द-सरस्वती - पूर्णानन्दीया"
      pn_segs = pn_by_file[fp]
      rp_indices = [cl.idx for cl in clusters if rp_map.get(cl.idx, "").strip()]
      if not rp_indices:
        rp_indices = [cl.idx for cl in clusters]
      rp_targets = [(rp_map.get(i, "") + "\n" + mula_texts[i]) for i in rp_indices]
      mapped = align_segments_monotonic_dp(pn_segs, rp_targets, prior_weight=0.3)
      grouped_pn: Dict[int, List[str]] = defaultdict(list)
      for seg, pos in zip(pn_segs, mapped):
        src_chars["PN"] += len(re.sub(r"\s+", "", seg))
        grouped_pn[rp_indices[pos]].append(seg)
      for cidx, bodies in grouped_pn.items():
        merged = "\n\n".join(bodies)
        insertions[cidx].append((pn_title, merged))
        replace_titles[cidx].add(pn_title)
        stats["PN"] += 1
        dst_chars["PN"] += len(re.sub(r"\s+", "", merged))

    if not insertions:
      continue

    updated = sarva_merger.insert_commentaries_into_wrapped_host(
        fm,
        tokens,
        insertions,
        rename_mula_to=None,
        replace_titles_by_cluster=replace_titles,
    )
    assert details_common.has_balanced_details(updated), f"Unbalanced details in {fp}"
    with open(fp, "w") as out_f:
      out_f.write(updated)

  print("\n=== Stage A Interleaving Complete ===")
  for k in ["VN", "NRM", "VK", "VPS", "BMK", "PML", "PN"]:
    assert src_chars[k] == dst_chars[k], f"Char mismatch for {k}: {src_chars[k]} != {dst_chars[k]}"
    print(f"  {k:5s}: {stats[k]:5d} blocks inserted | {dst_chars[k]:9,d} non-ws chars (100% coverage)")


if __name__ == "__main__":
  run_stage_a()
