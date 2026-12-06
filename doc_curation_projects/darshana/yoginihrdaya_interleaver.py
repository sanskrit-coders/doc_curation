"""Interleave André Padoux & Roger-Orphé Jeanty's English translation/commentary
(``en_padoux/`` + all 183 chapter/intro endnotes from ``04_notes_glossary.md``) and
Amṛtānandanātha's Sanskrit *Yoginīhṛdayadīpikā* (``amRtAnanda-dIpikA/``) into
``yoginIhRdayam/sarva-prastutiH/{01,02,03}.md`` using Sanskrit 3-gram Monotonic Viterbi DP.

Conventions (per ``commentary_translation`` skill):
- Every commentary/translation block uses the author name as its prefix:
  - ``Padoux - Jeanty`` (placed above ``मूलम्`` inside ``सर्वाष् टीकाः``)
  - ``अमृतानन्दनाथः - दीपिका`` (placed below ``मूलम्`` inside ``सर्वाष् टीकाः``)
  - ``Padoux - Jeanty - अवतारिका`` & ``अमृतानन्दनाथः - अवतारिका`` (inside ``सर्वा अवतारिकाः``
    above ``विश्वास-प्रस्तुतिः``)
- All endnotes (47 Ch1, 32 Ch2, 63 Ch3, 41 Intro) are converted from Unicode superscripts
  to standard Markdown footnotes ``[^c_n]`` and bound near use inside the owning block.
"""

from __future__ import annotations

import argparse
import os
import re
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple

from indic_transliteration import sanscript
from doc_curation.md.content_processor.details.common import parse_details
from doc_curation.md.content_processor.footnote import helper as footnote_helper

YH_ROOT = (
  "/home/vvasuki/gitland/vishvAsa/AgamaH_shaivaH/content/"
  "sampradAyaH/kaulaH_shAktaH/AgamaH/yoginIhRdayam"
)
SARVA_DIR = os.path.join(YH_ROOT, "sarva-prastutiH")
PADOUX_DIR = os.path.join(YH_ROOT, "en_padoux")
AMRITA_DIR = os.path.join(YH_ROOT, "amRtAnanda-dIpikA")

_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")
_SUP_TO_ASCII = str.maketrans("⁰¹²³⁴⁵⁶⁷⁸⁹", "0123456789")
_SUP_RE = re.compile(r"[⁰¹²³⁴⁵⁶⁷⁸⁹]+")


def _strip_fm(text: str) -> Tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      return "+++" + parts[1] + "+++", parts[2]
  return "", text


def _norm_san(s: str) -> str:
  if sum(1 for c in s if "a" <= c.lower() <= "z") > sum(1 for c in s if 0x0900 <= ord(c) <= 0x097F):
    s = sanscript.transliterate(s.lower(), sanscript.IAST, sanscript.DEVANAGARI)
  s = re.sub(r"[^\u0905-\u0939\u093e-\u094d]", "", s)
  return s


def _trigram_sim(a: str, b: str) -> float:
  if len(a) < 4 or len(b) < 4:
    return 0.0
  sa = {a[i:i + 3] for i in range(len(a) - 2)}
  sb = {b[i:i + 3] for i in range(len(b) - 2)}
  return len(sa & sb) / max(1, min(len(sa), len(sb)))


def _monotonic_dp_align(
  source_norms: List[str],
  host_norms: List[str],
  max_span: int = 3,
) -> Tuple[List[int], List[float]]:
  """Align ``M`` source items monotonically onto ``N`` host units via 3-gram Viterbi DP.

  Allows multiple source items to map to the same host unit only with a small penalty,
  and allows skipping host units (multi-verse source items cover several host verses).
  Returns ``(host_indices, match_scores)``.
  """
  m = len(source_norms)
  n = len(host_norms)
  if m == 0 or n == 0:
    return [], []

  # Precompute local similarity matrix S[i][j] using best of 1..max_span host verses starting at j
  sim = [[0.0] * n for _ in range(m)]
  for i, sn in enumerate(source_norms):
    if not sn:
      continue
    for j in range(n):
      best = 0.0
      for sp in range(1, min(max_span, n - j) + 1):
        h_concat = "".join(host_norms[j:j + sp])
        sc = _trigram_sim(sn, h_concat)
        if sc > best:
          best = sc
      sim[i][j] = best

  NEG_INF = -1e9
  dp = [[NEG_INF] * n for _ in range(m)]
  back = [[0] * n for _ in range(m)]

  for j in range(n):
    # Small preference for starting near the beginning
    dp[0][j] = sim[0][j] - 0.01 * j

  for i in range(1, m):
    for j in range(n):
      best_val = NEG_INF
      best_k = 0
      # Allow k <= j (monotonic non-decreasing); small penalty for same-verse collision or huge jump
      lo_k = max(0, j - 15)
      for k in range(lo_k, j + 1):
        prev = dp[i - 1][k]
        if prev <= NEG_INF / 2:
          continue
        gap = j - k
        pen = 0.08 if gap == 0 else (0.005 * max(0, gap - 3))
        val = prev + sim[i][j] - pen
        if val > best_val:
          best_val = val
          best_k = k
      dp[i][j] = best_val
      back[i][j] = best_k

  end_j = max(range(n), key=lambda j: dp[m - 1][j])
  idxs = [0] * m
  cur = end_j
  for i in range(m - 1, -1, -1):
    idxs[i] = cur
    cur = back[i][cur]
  scores = [sim[i][idxs[i]] for i in range(m)]
  return idxs, scores


# ---------------------------------------------------------------------------
# Parse endnotes from en_padoux/04_notes_glossary.md
# ---------------------------------------------------------------------------

def parse_padoux_notes() -> Dict[str, Dict[int, str]]:
  """Return ``{'intro': {1: ...}, '1': {1: ...}, '2': {1: ...}, '3': {1: ...}}``."""
  t4 = open(os.path.join(PADOUX_DIR, "04_notes_glossary.md"), encoding="utf-8").read()
  notes_part = t4.split("## Glossary")[0]
  secs = re.split(r"(?m)^###\s+", notes_part)
  out: Dict[str, Dict[int, str]] = {}
  key_map = {
    "Introduction": "intro",
    "Chapter 1": "1",
    "Chapter 2": "2",
    "Chapter 3": "3",
  }
  for sec in secs[1:]:
    lines = sec.splitlines()
    hdr = lines[0].strip()
    k = key_map.get(hdr)
    if not k:
      continue
    body = "\n".join(lines[1:])
    # Strip page markers inside notes section without eating newlines
    body = re.sub(r"(?m)^\[\[P\d+\]\]\s*$", "", body)
    body = re.sub(r"[ \t]*\[\[P\d+\]\][ \t]*", " ", body)
    ms = list(re.finditer(r"(?m)^(\d+)\.\s+", body))
    sec_notes: Dict[int, str] = {}
    for idx, m in enumerate(ms):
      num = int(m.group(1))
      end = ms[idx + 1].start() if idx + 1 < len(ms) else len(body)
      txt = body[m.end():end].strip()
      # Indent any multi-paragraph continuations by 4 spaces for valid Markdown footnotes
      paras = [p.strip() for p in re.split(r"\n{2,}", txt) if p.strip()]
      if len(paras) > 1:
        txt = paras[0] + "\n\n" + "\n\n".join("    " + p.replace("\n", "\n    ") for p in paras[1:])
      sec_notes[num] = txt
    out[k] = sec_notes
  return out


def convert_superscripts_and_bind_notes(
  text: str,
  prefix: str,
  notes_map: Dict[int, str],
  used_notes: set,
) -> str:
  """Convert superscript endnote markers (``¹``..``⁶³``) to ``[^prefix_n]`` and bind defs near use."""
  refs_found: List[int] = []

  def _repl(m: re.Match) -> str:
    n = int(m.group(0).translate(_SUP_TO_ASCII))
    if n in notes_map:
      if n not in refs_found:
        refs_found.append(n)
      used_notes.add(n)
      return f"[^{prefix}_{n}]"
    return m.group(0)

  converted = _SUP_RE.sub(_repl, text).strip()
  if not refs_found:
    return converted
  defs = [f"[^{prefix}_{n}]: {notes_map[n]}" for n in refs_found]
  combined = converted + "\n\n" + "\n\n".join(defs)
  try:
    combined = footnote_helper.define_footnotes_near_use(combined, preserve_ids=True)
  except Exception:
    pass
  return combined.strip()


# ---------------------------------------------------------------------------
# Parse en_padoux chapter files (01_ch1_cakra.md .. 03_ch3_worship.md)
# ---------------------------------------------------------------------------

@dataclass
class PadouxUnit:
  v_nums: List[int]
  san_norm: str
  heading: Optional[str] = None
  avatarika: str = ""
  body: str = ""  # translation blockquote + following Padoux commentary


def parse_padoux_chapter(ch: int) -> List[PadouxUnit]:
  fn_map = {
    1: "01_ch1_cakra.md",
    2: "02_ch2_mantra.md",
    3: "03_ch3_worship.md",
  }
  _, body = _strip_fm(open(os.path.join(PADOUX_DIR, fn_map[ch]), encoding="utf-8").read())
  # Strip chapter top H2 heading (`## Chapter ...`) and standalone [[P...]] markers for clean interleaving
  body = re.sub(r"(?m)^##\s+Chapter\s+.*$", "", body)
  body = re.sub(r"(?m)^\[\[P\d+\]\]\s*$", "", body)
  body = re.sub(r"[ \t]*\[\[P\d+\]\][ \t]*", " ", body)

  # Locate every verse blockquote (contiguous `>` lines containing `॥\d+`)
  bqs = [
    m for m in re.finditer(r"(?m)(?:^>.*\n?)+", body)
    if re.search(r"॥\s*\d+[a-z]*\s*॥", m.group(0))
  ]
  units: List[PadouxUnit] = []
  prev_end = 0

  for bi, m in enumerate(bqs):
    blk_text = m.group(0).strip()
    v_nums = [int(x) for x in re.findall(r"॥\s*(\d+)[a-z]*\s*॥", blk_text)]
    # Extract Sanskrit IAST half of blockquote for alignment
    parts = re.split(r"(?m)^>\s*$", blk_text)
    san_part = parts[-1] if len(parts) > 1 else blk_text
    san_norm = _norm_san(san_part)

    between = body[prev_end:m.start()].strip()
    next_start = bqs[bi + 1].start() if bi + 1 < len(bqs) else len(body)
    after = body[m.end():next_start].strip()

    # Split `between` into: (a) commentary belonging to PREVIOUS unit vs (b) heading + intro for THIS unit
    # Look for a `###` or `####` heading inside `between` (or speaker lead-in like `The Goddess said` / `Bhairava said`)
    heading: Optional[str] = None
    avatarika = ""
    if bi == 0:
      # Everything before first verse is Ch intro/heading + speaker lead-in
      hm = re.search(r"(?m)^###+\s+(.+)$", between)
      if hm:
        heading = hm.group(1).strip()
        pre_h = between[:hm.start()].strip()
        post_h = between[hm.end():].strip()
        avatarika = "\n\n".join(x for x in (pre_h, post_h) if x).strip()
      else:
        avatarika = between
    else:
      # Check if previous unit's `after` already absorbed `between`? We only slice `between` ONCE!
      pass

    # For `after` (text between bqs[bi] and bqs[bi+1]), split at the first `###` heading (if any):
    # text before `###` is commentary on THIS unit; `###` + text after is heading/avatārikā for NEXT unit!
    hm_next = re.search(r"(?m)^###+\s+(.+)$", after)
    if hm_next:
      this_comm = after[:hm_next.start()].strip()
      next_pre = after[hm_next.start():].strip()
    else:
      # Check for trailing standalone speaker lead-in line right before next verse (e.g. "Bhairava said:")
      paras = [p.strip() for p in re.split(r"\n{2,}", after) if p.strip()]
      if paras and bi + 1 < len(bqs) and re.match(r"^(?:The Goddess|Bhairava|Śiva|Devī)\s+said", paras[-1]) and len(paras[-1]) < 120:
        this_comm = "\n\n".join(paras[:-1]).strip()
        next_pre = paras[-1]
      else:
        this_comm = after
        next_pre = ""

    # Demote any internal `###` inside commentary to bold
    full_body = (blk_text + ("\n\n" + this_comm if this_comm else "")).strip()
    u = PadouxUnit(v_nums=v_nums, san_norm=san_norm, heading=heading, avatarika=avatarika, body=full_body)
    units.append(u)
    prev_end = m.end() + (hm_next.start() if hm_next else (len(after) - len(next_pre)))

  # Second pass: assign `next_pre` headings/avatārikās cleanly to units[1:]
  prev_end = 0
  for bi, m in enumerate(bqs):
    if bi == 0:
      continue
    between = body[bqs[bi - 1].end():m.start()].strip()
    hm = re.search(r"(?m)^###+\s+(.+)$", between)
    if hm:
      units[bi].heading = hm.group(1).strip()
      units[bi].avatarika = between[hm.end():].strip()
    else:
      paras = [p.strip() for p in re.split(r"\n{2,}", between) if p.strip()]
      if paras and re.match(r"^(?:The Goddess|Bhairava|Śiva|Devī)\s+said", paras[-1]) and len(paras[-1]) < 120:
        units[bi].avatarika = paras[-1]

  return units


# ---------------------------------------------------------------------------
# Parse Amṛtānandanātha's Yoginīhṛdayadīpikā (amRtAnanda-dIpikA/01..05.md)
# ---------------------------------------------------------------------------

@dataclass
class AmritaUnit:
  ch: int
  v_label: str
  san_norm: str
  commentary: str


def parse_amritananda_dipika() -> Tuple[str, Dict[int, List[AmritaUnit]]]:
  """Parse Amṛtānanda Dīpikā into ``(opening_avatarika, {1: [...], 2: [...], 3: [...]})``."""
  chunks = []
  for i in range(1, 6):
    raw = open(os.path.join(AMRITA_DIR, f"{i:02d}.md"), encoding="utf-8").read()
    _, body = _strip_fm(raw)
    # Unwrap outer `<details open><summary>अमृतानन्दनाथः ...</summary>...</details>`
    blks = parse_details(body, require_summary=True)
    chunks.append(blks[0].body.strip() if blks else body.strip())
  full = "\n\n".join(chunks)

  # Split off the 10 introductory maṅgala ślokas + श्रीदेव्युवाच commentary before root verse 1.1
  # Root verse 1.1 is `देवदेव महादेव ... ॥ १/१ ॥`
  m_v1 = re.search(r"देवदेव\s+महादेव", full)
  assert m_v1, "Could not locate root verse 1.1 in amRtAnanda-dIpikA"
  opening_av = full[:m_v1.start()].strip()
  rest = full[m_v1.start():].strip()

  # Split chapters at `मन्त्रसंकेतः द्वितीयः` / `इति ... प्रथमः संकेत` and `पूजासंकेतः तृतीयः` / `इति ... द्वितीयः संकेत`
  m_ch2 = re.search(r"(?m)^(?:मन्त्रस[ंङ्]केतः|॥\s*२/१\s*॥)", rest)
  # Better: locate chapter colophons `इति श्रीमदमृतानन्दनाथ...`
  colos = list(re.finditer(r"इति\s+श्रीमदमृतानन्द[^\n]*", rest))
  if len(colos) >= 2:
    ch_texts = {
      1: rest[:colos[0].end()].strip(),
      2: rest[colos[0].end():colos[1].end()].strip(),
      3: rest[colos[1].end():].strip(),
    }
  else:
    # Fallback: split at first `॥ २/१ ॥` and `॥ ३/१ ॥`
    p2 = re.search(r"॥\s*२/१\s*॥", rest)
    p3 = re.search(r"॥\s*३/१\s*॥", rest)
    # Back up to start of paragraph before ॥ २/१ ॥
    s2 = rest.rfind("\n\n", 0, p2.start()) if p2 else len(rest)
    s3 = rest.rfind("\n\n", 0, p3.start()) if p3 else len(rest)
    ch_texts = {
      1: rest[:s2].strip(),
      2: rest[s2:s3].strip(),
      3: rest[s3:].strip(),
    }

  dev_ch = {1: "१", 2: "२", 3: "३"}
  by_ch: Dict[int, List[AmritaUnit]] = {1: [], 2: [], 3: []}

  for ch in (1, 2, 3):
    ct = ch_texts[ch]
    # Split commentary into verse-commentary segments at each closing `॥ (?:ch/)?V ॥`
    # Pattern: each verse consists of (root verse ending in `॥ ch/V ॥` or `॥ V ॥`) + (commentary ending in `॥ ch/V ॥` or `॥ V ॥`).
    # Even simpler & 100% zero-drop: find all `॥ (?:[१-३]/)?([०-९]+) ॥` tokens whose number is monotonically advancing!
    dch = dev_ch[ch]
    all_tags = list(re.finditer(rf"॥\s*(?:{dch}/)?([०-९]+)\s*॥", ct))
    # Group consecutive tags with the SAME verse number (first = root verse end, last = commentary end)
    # Only accept a tag as a verse marker if it advances monotonically (prev_v <= v <= prev_v + 12)
    groups: List[Tuple[int, int, int]] = []  # (vnum, first_tag_end, last_tag_end)
    last_v = 0
    for m in all_tags:
      vn = int(m.group(1).translate(_DEV_TO_ASCII))
      if vn == last_v and groups:
        # Extend same verse group's commentary end
        prev_vn, f_end, _ = groups[-1]
        groups[-1] = (prev_vn, f_end, m.end())
      elif last_v < vn <= last_v + 12:
        groups.append((vn, m.end(), m.end()))
        last_v = vn

    prev_pos = 0
    for gi, (vn, f_end, l_end) in enumerate(groups):
      # Next verse starts right after l_end (or if last group, extend to end of chapter text!)
      seg_end = len(ct) if gi == len(groups) - 1 else l_end
      seg = ct[prev_pos:seg_end].strip()
      # The root verse text is inside ct[prev_pos:f_end] (used for Sanskrit 3-gram alignment)
      verse_head = ct[prev_pos:f_end].strip()
      if seg:
        by_ch[ch].append(AmritaUnit(ch=ch, v_label=f"{ch}.{vn}", san_norm=_norm_san(verse_head), commentary=seg))
      prev_pos = seg_end

  return opening_av, by_ch


# ---------------------------------------------------------------------------
# Interleave into sarva-prastutiH/{01,02,03}.md
# ---------------------------------------------------------------------------

def _build_details(title: str, body: str) -> str:
  return f"<details><summary>{title}</summary>\n\n{body.strip()}\n</details>"


def run(*, dry_run: bool = False):
  notes_all = parse_padoux_notes()
  opening_av_am, amrita_by_ch = parse_amritananda_dipika()

  print("=== YOGINĪHṚDAYA ALIGNMENT & COVERAGE REPORT ===")
  for ch in (1, 2, 3):
    host_path = os.path.join(SARVA_DIR, f"{ch:02d}.md")
    host_raw = open(host_path, encoding="utf-8").read()
    fm, host_body = _strip_fm(host_raw)

    # Parse host verse blocks (`## १.१` + `<details open><summary>विश्वास-प्रस्तुतिः - 1.1</summary>` + `<details><summary>मूलम्</summary>`)
    # Extract existing VP + Mula per verse (idempotent: strip any previous सर्वा अवतारिकाः / सर्वाष् टीकाः)
    top_blks = parse_details(host_body, require_summary=True)
    host_verses: List[Tuple[str, str, str, str]] = []  # (vid, heading_line, vp_raw, mula_raw)
    # Find each VP block and its paired मूलम् (either top-level or inside सर्वाष् टीकाः)
    h_heads = list(re.finditer(r"(?m)^##\s+([^\n]+)$", host_body))
    for hi, hm in enumerate(h_heads):
      end_h = h_heads[hi + 1].start() if hi + 1 < len(h_heads) else len(host_body)
      seg = host_body[hm.end():end_h]
      s_blks = parse_details(seg, require_summary=True)
      vp_blk = next((b for b in s_blks if "विश्वास-प्रस्तुतिः" in b.title), None)
      if vp_blk is None:
        continue
      m_id = re.search(r"(\d+\.\d+)", vp_blk.title)
      vid = m_id.group(1) if m_id else f"{ch}.{hi+1}"
      vp_raw = seg[vp_blk.start:vp_blk.end].strip()
      mula_blk = next((b for b in s_blks if b.title.strip().startswith("मूलम्")), None)
      if mula_blk is None:
        st_blk = next((b for b in s_blks if b.title.strip() == "सर्वाष् टीकाः"), None)
        if st_blk:
          inner = parse_details(st_blk.body, require_summary=True)
          mb = next((b for b in inner if b.title.strip().startswith("मूलम्")), None)
          mula_raw = st_blk.body[mb.start:mb.end].strip() if mb else ""
        else:
          mula_raw = ""
      else:
        mula_raw = seg[mula_blk.start:mula_blk.end].strip()
      host_verses.append((vid, hm.group(0).strip(), vp_raw, mula_raw))

    host_norms = [_norm_san(vp_raw) for _, _, vp_raw, _ in host_verses]

    # Align Padoux units
    p_units = parse_padoux_chapter(ch)
    p_idxs, p_scores = _monotonic_dp_align([u.san_norm for u in p_units], host_norms, max_span=4)
    p_low = [(p_units[i].v_nums, host_verses[p_idxs[i]][0], round(p_scores[i], 2)) for i in range(len(p_units)) if p_scores[i] < 0.45]

    # Align Amṛtānanda Dīpikā units
    a_units = amrita_by_ch[ch]
    a_idxs, a_scores = _monotonic_dp_align([u.san_norm for u in a_units], host_norms, max_span=3)
    a_low = [(a_units[i].v_label, host_verses[a_idxs[i]][0], round(a_scores[i], 2)) for i in range(len(a_units)) if a_scores[i] < 0.45]

    p_med = sorted(p_scores)[len(p_scores) // 2] if p_scores else 0.0
    a_med = sorted(a_scores)[len(a_scores) // 2] if a_scores else 0.0
    print(f"Ch{ch} (host={len(host_verses)}):")
    print(f"  Padoux:     {len(p_units):>3} blocks, median_sim={p_med:.2f}, min={min(p_scores):.2f}, low(<0.45)={len(p_low)} {p_low[:5]}")
    print(f"  Amritananda:{len(a_units):>3} blocks, median_sim={a_med:.2f}, min={min(a_scores):.2f}, low(<0.45)={len(a_low)} {a_low[:5]}")

    if dry_run:
      continue

    # Assemble interleaved chapter markdown
    p_by_host: Dict[int, List[PadouxUnit]] = {}
    for ui, hj in enumerate(p_idxs):
      p_by_host.setdefault(hj, []).append(p_units[ui])

    a_by_host: Dict[int, List[AmritaUnit]] = {}
    for ui, hj in enumerate(a_idxs):
      a_by_host.setdefault(hj, []).append(a_units[ui])

    used_notes: set = set()
    ch_notes = notes_all.get(str(ch), {})
    out_chunks: List[str] = []

    for hj, (vid, h_line, vp_raw, mula_raw) in enumerate(host_verses):
      p_list = p_by_host.get(hj, [])
      a_list = a_by_host.get(hj, [])

      out_chunks.append(h_line)

      # 1. Hoisted Padoux thematic section heading (if any) under verse ## heading, before avatārikā/VP
      for pu in p_list:
        if pu.heading:
          out_chunks.append(f"### {pu.heading}")

      # 2. Pre-VP अवतारिका blocks wrapped in सर्वा अवतारिकाः
      av_blks: List[str] = []
      if ch == 1 and hj == 0 and opening_av_am:
        av_blks.append(_build_details("अमृतानन्दनाथः - अवतारिका", opening_av_am))
      for pu in p_list:
        if pu.avatarika:
          av_txt = convert_superscripts_and_bind_notes(pu.avatarika, f"p{ch}", ch_notes, used_notes)
          av_blks.append(_build_details("Padoux - Jeanty - अवतारिका", av_txt))
      if av_blks:
        out_chunks.append(_build_details("सर्वा अवतारिकाः", "\n\n".join(av_blks)))

      # 3. विश्वास-प्रस्तुतिः
      out_chunks.append(vp_raw)

      # 4. Post-VP blocks inside सर्वाष् टीकाः (Padoux above मूलम्, Amṛtānanda below मूलम्)
      tika_blks: List[str] = []
      for pu in p_list:
        p_txt = convert_superscripts_and_bind_notes(pu.body, f"p{ch}", ch_notes, used_notes)
        if len(pu.v_nums) > 1:
          lbl = f"Padoux - Jeanty (vv. {ch}.{pu.v_nums[0]}–{pu.v_nums[-1]})"
        else:
          lbl = "Padoux - Jeanty"
        tika_blks.append(_build_details(lbl, p_txt))

      if mula_raw:
        tika_blks.append(mula_raw)

      if a_list:
        if len(a_list) == 1:
          tika_blks.append(_build_details("अमृतानन्दनाथः - दीपिका", a_list[0].commentary))
        else:
          combined_a = "\n\n".join(au.commentary for au in a_list)
          lbl_a = f"अमृतानन्दनाथः - दीपिका ({a_list[0].v_label}–{a_list[-1].v_label})"
          tika_blks.append(_build_details(lbl_a, combined_a))

      out_chunks.append(_build_details("सर्वाष् टीकाः", "\n\n".join(tika_blks)))

    new_md = (fm + "\n\n" if fm else "") + "\n\n".join(out_chunks) + "\n"
    assert new_md.count("<details") == new_md.count("</details>"), f"Tag mismatch in Ch{ch}"
    open(host_path, "w", encoding="utf-8").write(new_md)
    missing_notes = sorted(set(ch_notes.keys()) - used_notes)
    print(f"  -> Wrote sarva-prastutiH/{ch:02d}.md ({len(new_md):,} chars), notes_bound={len(used_notes)}/{len(ch_notes)}, missing_notes={missing_notes}")

  if not dry_run:
    # Bind the 41 Introduction endnotes directly into en_padoux/00_intro.md
    intro_p = os.path.join(PADOUX_DIR, "00_intro.md")
    if os.path.exists(intro_p):
      fm_i, body_i = _strip_fm(open(intro_p, encoding="utf-8").read())
      used_i: set = set()
      new_body_i = convert_superscripts_and_bind_notes(body_i, "intro", notes_all.get("intro", {}), used_i)
      open(intro_p, "w", encoding="utf-8").write((fm_i + "\n\n" if fm_i else "") + new_body_i + "\n")
      print(f"  -> Bound Intro notes into 00_intro.md: {len(used_i)}/{len(notes_all.get('intro', {}))}")


BHASKARA_DIR = os.path.join(YH_ROOT, "bhAskararAya-setubandhaH")
TITLE_BHASKARA = "भास्कररायः - सेतुबन्धः"


def _extract_bhaskara_stems(seg: str) -> List[str]:
  first = seg[:220]
  stems: List[str] = []
  for m in re.finditer(r"(?:\(\s*([^()]{2,50}?)\s*\)|[—-]\s*([^\n।,]{3,45}?)(?:इत्यादि|इति))", first):
    g = (m.group(1) or m.group(2) or "").strip()
    if g in ("से०", "") or len(g) < 2:
      continue
    g2 = re.sub(r"(?:इत्यादि|इति|त्यादि|ति)$", "", g).strip()
    g2 = re.sub(r"[\u0947\u093f\u0940\u0941\u0942\u094b\u094d]+$", "", g2)
    ns = _norm_san(g2)
    if len(ns) >= 3:
      stems.append(ns)
  return stems


def _score_bhaskara_seg(seg: str, stems: List[str], host_norm: str) -> float:
  sc = 0.0
  head = host_norm[:55]
  for st in stems:
    if st in head:
      pos = head.find(st)
      sc = max(sc, 2.5 if pos < 12 else 1.8)
    elif len(st) >= 4 and st[:4] in head:
      sc = max(sc, 1.4)
    elif st in host_norm:
      sc = max(sc, 1.1)
  seg_n = _norm_san(seg)
  if len(host_norm) >= 8 and len(seg_n) >= 8:
    h4 = {host_norm[i:i + 4] for i in range(len(host_norm) - 3)}
    s4 = {seg_n[i:i + 4] for i in range(len(seg_n) - 3)}
    sc += 1.5 * (len(h4 & s4) / max(1, len(h4)))
  return sc


def interleave_bhaskararaya(*, dry_run: bool = False):
  """Non-destructively interleave Bhāskararāya's *Setubandhaḥ* into existing ``sarva-prastutiH/{01,02,03}.md``."""
  src_fp = os.path.join(BHASKARA_DIR, "01.md")
  if not os.path.exists(src_fp):
    print("bhAskararAya-setubandhaH/01.md not found (already removed)")
    return
  raw = open(src_fp, encoding="utf-8").read()
  body = parse_details(raw, require_summary=True)[0].body.strip()
  # Rejoin running page-header `से० ` mid-sentence breaks while preserving `(से०)` section starts
  body = re.sub(r"\n+से०\s+", " ", body)

  c1_end = re.search(r"इति\s+श्रीभास्करोन्नीते[^\n]*षष्ठ[^\n]*", body)
  c2_end = re.search(r"इति\s+श्रीभास्करोन्नीते[^\n]*सप्तम[^\n]*", body)
  assert c1_end and c2_end
  chs = {
    1: body[:c1_end.end()].strip(),
    2: body[c1_end.end():c2_end.end()].strip(),
    3: body[c2_end.end():].strip(),
  }

  for ch in (1, 2, 3):
    ct = chs[ch]
    ms = list(re.finditer(r"(?m)^\(से०\)", ct))
    segs: List[str] = []
    if ms and ms[0].start() > 0:
      segs.append(ct[:ms[0].start()].strip())
    for i, m in enumerate(ms):
      e = ms[i + 1].start() if i + 1 < len(ms) else len(ct)
      segs.append(ct[m.start():e].strip())

    host_path = os.path.join(SARVA_DIR, f"{ch:02d}.md")
    host_raw = open(host_path, encoding="utf-8").read()
    fm, h_body = _strip_fm(host_raw)

    # Locate each `## ...` verse section and its VP + सर्वाष् टीकाः block
    h_heads = list(re.finditer(r"(?m)^##\s+([^\n]+)$", h_body))
    host_items: List[Tuple[int, int, str, str]] = []  # (sec_start, sec_end, vid, vp_norm)
    for hi, hm in enumerate(h_heads):
      sec_e = h_heads[hi + 1].start() if hi + 1 < len(h_heads) else len(h_body)
      seg_h = h_body[hm.start():sec_e]
      s_blks = parse_details(seg_h, require_summary=True)
      vp_blk = next((b for b in s_blks if "विश्वास-प्रस्तुतिः" in b.title), None)
      if vp_blk is None:
        continue
      m_id = re.search(r"(\d+\.\d+)", vp_blk.title)
      vid = m_id.group(1) if m_id else f"{ch}.{hi + 1}"
      host_items.append((hm.start(), sec_e, vid, _norm_san(vp_blk.body)))

    n = len(host_items)
    m_cnt = len(segs)
    stems_list = [_extract_bhaskara_stems(s) for s in segs]
    sim = [[_score_bhaskara_seg(segs[i], stems_list[i], host_items[j][3]) for j in range(n)] for i in range(m_cnt)]

    NEG = -1e9
    dp = [[NEG] * n for _ in range(m_cnt)]
    back = [[0] * n for _ in range(m_cnt)]
    dp[0][0] = sim[0][0] + 2.0
    for j in range(1, min(4, n)):
      dp[0][j] = sim[0][j]
    for i in range(1, m_cnt):
      for j in range(n):
        best_v, best_k = NEG, 0
        for k in range(max(0, j - 18), j + 1):
          if dp[i - 1][k] <= NEG / 2:
            continue
          gap = j - k
          pen = 0.25 if gap == 0 else (0.01 * max(0, gap - 6))
          v = dp[i - 1][k] + sim[i][j] - pen
          if v > best_v:
            best_v, best_k = v, k
        dp[i][j] = best_v
        back[i][j] = best_k
    end_j = max(range(max(0, n - 10), n), key=lambda j: dp[m_cnt - 1][j])
    idxs = [0] * m_cnt
    cur = end_j
    for i in range(m_cnt - 1, -1, -1):
      idxs[i] = cur
      cur = back[i][cur]

    by_host: Dict[int, List[str]] = {}
    for ui, hj in enumerate(idxs):
      by_host.setdefault(hj, []).append(segs[ui])

    print(f"Bhāskararāya Ch{ch}: {m_cnt} segs -> {len(by_host)} host verses (total chars={len(ct):,})")
    if dry_run:
      continue

    # Non-destructively insert/update भास्कररायः - सेतुबन्धः inside each target verse's सर्वाष् टीकाः
    out_parts: List[str] = []
    cursor = 0
    for hj, (sec_s, sec_e, vid, _) in enumerate(host_items):
      out_parts.append(h_body[cursor:sec_s])
      sec_txt = h_body[sec_s:sec_e]
      b_segs = by_host.get(hj)
      if b_segs:
        s_blks = parse_details(sec_txt, require_summary=True)
        st_blk = next((b for b in s_blks if b.title.strip() == "सर्वाष् टीकाः"), None)
        if st_blk is not None:
          inner_blks = parse_details(st_blk.body, require_summary=True)
          kept = [
            st_blk.body[ib.start:ib.end].strip()
            for ib in inner_blks
            if not ib.title.strip().startswith(TITLE_BHASKARA)
          ]
          kept.append(_build_details(TITLE_BHASKARA, "\n\n".join(b_segs)))
          new_st = _build_details("सर्वाष् टीकाः", "\n\n".join(kept))
          sec_txt = sec_txt[:st_blk.start] + new_st + sec_txt[st_blk.end:]
      out_parts.append(sec_txt)
      cursor = sec_e
    out_parts.append(h_body[cursor:])
    new_md = (fm + "\n\n" if fm else "") + "".join(out_parts).lstrip("\n")
    assert new_md.count("<details") == new_md.count("</details>"), f"Tag mismatch in Ch{ch}"
    open(host_path, "w", encoding="utf-8").write(new_md)
    print(f"  -> Updated sarva-prastutiH/{ch:02d}.md ({len(new_md):,} chars)")


if __name__ == "__main__":
  ap = argparse.ArgumentParser()
  ap.add_argument("--dry-run", action="store_true")
  ap.add_argument("--bhaskara-only", action="store_true")
  args = ap.parse_args()
  if args.bhaskara_only:
    interleave_bhaskararaya(dry_run=args.dry_run)
  else:
    run(dry_run=args.dry_run)
    interleave_bhaskararaya(dry_run=args.dry_run)
