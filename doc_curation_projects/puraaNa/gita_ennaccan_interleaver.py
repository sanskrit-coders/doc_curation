#!/usr/bin/env python3
"""Idempotent extractor, cleaner, and monotonic interleaver for
Ennāccān Dāsa's Sanskrit *Gītābhāṣya-rahasyārtha-saṅgrahaḥ*
(Melkote Sanskrit Research Academy Series #73) into
``mahAbhAratam/static/.../rAmAnujaH/sarvASh_TIkAH/``.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import os
from pathlib import Path
import sys
from typing import Dict, List, Optional, Tuple

if __name__ == "__main__" and os.environ.get("PYTHONHASHSEED") != "0":
  os.environ["PYTHONHASHSEED"] = "0"
  os.execv(sys.executable, [sys.executable] + sys.argv)

import numpy as np
import regex as re

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor import space_helper
from doc_curation.md.content_processor.commentary import bilingual_aligner as ba
from doc_curation.md.content_processor.commentary import book_segmenter as bs
from doc_curation.md.content_processor.commentary import cross_verse_dedup as cvd
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.sanskrit import fixer
from indic_transliteration import sanscript

SRC_TXT = Path(
  "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/ennAchchAn-dAsaH_gItAbhAShya-rahasyArtha-sangrahaH.pdf.txt"
)
STATIC_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/rAmAnujaH/sarvASh_TIkAH"
)
MULA_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/mUlam"
)

TITLE_BASE = "एन्नाच्चान्-दासः - गीताभाष्यरहस्यार्थसङ्ग्रहः (यान्त्रिक-पाठः)"
TITLE_UPODGHATA = f"{TITLE_BASE} - उपोद्घातः"
TITLE_AVATARIKA = f"{TITLE_BASE} - अवतारिका"
SOURCE_NOTE = (
  "Source: Ennāccān Dāsa, Gītābhāṣyarahasyārthasaṅgrahaḥ, "
  "Melkote SRS #73, Google Drive OCR"
)

CH_BOUNDS: List[Tuple[int, int, int]] = [
  (1, 514, 900),
  (2, 902, 1569),
  (3, 1573, 2012),
  (4, 2014, 2443),
  (5, 2445, 2770),
  (6, 2772, 3207),
  (7, 3209, 3535),
  (8, 3537, 3815),
  (9, 3817, 4115),
  (10, 4116, 4512),
  (11, 4514, 5025),
  (12, 5026, 5192),
  (13, 5194, 5497),
  (14, 5497, 5754),
  (15, 5756, 5977),
  (16, 5979, 6246),
  (17, 6248, 6494),
  (18, 6496, 7168),
]

_DEVA_CONS_TRANS = str.maketrans({
  "K": "k", "g": "k", "G": "k",
  "C": "c", "j": "c", "J": "c", "S": "c", "z": "c", "s": "c",
  "W": "w", "q": "w", "Q": "w",
  "T": "t", "d": "t", "D": "t",
  "P": "p", "b": "p", "B": "p",
  "M": "n", "m": "n", "N": "n", "Y": "n", "R": "n",
  "a": "", "A": "", "i": "", "I": "", "u": "", "U": "",
  "f": "", "F": "", "x": "", "X": "", "e": "", "E": "", "o": "", "O": "",
  "H": "", "h": "",
})


def _cons_skel(s: str) -> str:
  slp = sanscript.transliterate(s, sanscript.DEVANAGARI, sanscript.SLP1)
  out = [
    ch.translate(_DEVA_CONS_TRANS).lower()
    for ch in slp
    if ("a" <= ch <= "z") or ("A" <= ch <= "Z")
  ]
  return re.sub(r"(.)\1+", r"\1", "".join(c for c in out if c))


def _kgrams(s: str, k: int = 4) -> set[str]:
  return {s[i : i + k] for i in range(max(0, len(s) - k + 1))}


_HEADER_CHAP_RE = (
  r"(?:प्रथमा|द्वितीया|तृतीया|वृतीया|चतुर्था|पञ्चमा|षष्ठा|सप्तमा|अष्टमा|"
  r"नवमा|दशमा|एकादशा|द्वादशा|त्रयोदशा|चतुर्दशा|पञ्चदशा|षोडशा|सप्तदशा|"
  r"अष्टादशा?)[ऽ'ःो]*ध्याय[ः:]?"
)
_RUNNING_BOOK_HDR_RE = r"गीताभाष्यरहस्यार्थ\s*स(?:ङ्|ं)्?ग्रह[ः:]?"


def _strip_ocr_jitter(s: str) -> str:
  for a, b in (
    ("\\*", ""), ("\\-", "-"), ("\\.", "."), ("\\!", "!"), ("\\[", "["),
    ("\\]", "]"), ("\\,", ","), ("\\?", "?"), ("\\:", ":"),
    ("\\+", "+"), ("\\>", ">"), ("\\|", "|"),
  ):
    s = s.replace(a, b)
  s = s.replace("**", "").replace("*", "")
  s = re.sub(r"(?m)^#{1,6}\s+", "", s.strip())
  return s


def _clean_noise_line(raw: str) -> str:
  s = _strip_ocr_jitter(raw)
  if not s:
    return ""
  s = re.sub(r"^(?:>\s*)+", "", s).strip()
  s = re.sub(rf"\s*[।.]?\s*{_HEADER_CHAP_RE}\s*$", "", s).strip()
  s = re.sub(rf"\s*{_RUNNING_BOOK_HDR_RE}\s*$", "", s).strip()
  if re.match(rf"^[।\-.\s\d०-९>]*{_HEADER_CHAP_RE}$", s):
    return ""
  if re.match(rf"^[।\-.\s\d०-९>]*{_RUNNING_BOOK_HDR_RE}$", s):
    return ""
  if re.match(r"^[।\-.,!|·>•=\s\d०-९A-Za-z\[\]:;→]+$", s):
    return ""
  if len(re.findall(r"[\u0905-\u0963]", s)) == 0:
    return ""
  return s


def _clean_sanskrit_text(text: str) -> str:
  if not text.strip():
    return ""
  s = text
  s = re.sub(r"(?m)^#{1,6}\s+", "", s)
  s = fixer.rejoin_devanagari_linewrap_hyphens(s)
  s = fixer.fix_misused_devanagari_symbols(s, fix_ocr=True)
  s = fixer.fix_lazy_anusvaara(s, preserve_brackets=True)
  s = space_helper.remove_fake_newlines_safe(s)
  s = s.replace("||", "॥")
  s = re.sub(r"[ \t]{2,}", " ", s)
  s = re.sub(r"(?m)^#{1,6}\s+", "", s)
  s = re.sub(r"\n{3,}", "\n\n", s)
  return s.strip()


def _split_sentences_and_mula(lines_list: List[str]) -> List[str]:
  out: List[str] = []
  for s in lines_list:
    if not s:
      continue
    parts = re.split(
      r"(?<=(?:।।|॥|।)\s*[०-९\d]+\s*(?:।।|॥|।))\s+(?=.{4,})",
      s,
    )
    for p in parts:
      p = p.strip()
      if not p:
        continue
      if len(p) > 75:
        segs: List[str] = []
        cur: List[str] = []
        in_sq = False
        tokens = re.split(r"(\s+)", p)
        for ti, tok in enumerate(tokens):
          cur.append(tok)
          sq_cnt = tok.count("'") + tok.count("‘") + tok.count("’")
          if sq_cnt % 2 == 1 and not re.search(r"[\u0905-\u0963]'[\u0905-\u0963]", tok):
            in_sq = not in_sq
          if not in_sq and re.search(r"[।॥]$", tok):
            nxt_non_ws = ""
            for tk2 in tokens[ti + 1 :]:
              if tk2.strip():
                nxt_non_ws = tk2.strip()
                break
            if re.match(r"^[०-९\d]+(?:[।॥]+)?$", nxt_non_ws):
              continue
            joined = "".join(cur).strip()
            if joined:
              segs.append(joined)
            cur = []
        rem = "".join(cur).strip()
        if rem:
          segs.append(rem)
        out.extend(segs)
      else:
        out.append(p)
  return out


def _split_inline_mula_prefix(line: str, mula_first_line: str) -> Optional[Tuple[str, str]]:
  if len(line) <= 95:
    return None
  words = [w for w in re.split(r"\s+", re.sub(r"[।॥.,\-']", "", mula_first_line)) if w]
  if len(words) < 2:
    return None
  first_w = re.escape(words[0][:4])
  second_w = re.escape(words[1][:4])
  m = re.search(rf"\s+({first_w}\S*\s+{second_w})", line)
  if m and m.start() >= 12:
    return line[: m.start()].strip(), line[m.start() :].strip()
  return None


_AVATARIKA_TAIL_VERB_RE = re.compile(
  r"(?:आह|इत्यत्राह|इत्यत\s*आह|प्रपञ्चयति|उच्यते|दर्शयति|(?:उवाच|नुवाच|आह)\s+इत्यर्थः|"
  r"पृच्छति\s+इत्यर्थः|सम्बोधयति|उपसंहरति|प्रशंसति|निगमयति|स्तुवति|वदति|"
  r"अनुशास्ति|प्रतिजानीते|उद्घोषयति|विवृणोति|निन्दति|उन्मूलयति|स्थापयति|"
  r"प्रार्थयति|परिहरति|आरभते|विवेचयति|विविनक्ति|अपोद्यते|प्रदर्शयति|"
  r"अनुवदति|आशङ्कायाह|इत्याशङ्क्य|तदेवाह)\s*[।॥\-–—]*$"
)
_SPEAKER_LEAD_RE = re.compile(
  r"^(?:अर्जुन\s*उवाच|(?:श्री\s*)?भगवा(?:न्\s*|नु)वाच|सञ्जय\s*उवाच|संजय\s*उवाच|धृतराष्ट्र\s*उवाच|अथ\s+अष्टमे)\b"
)
_SPEAKER_ONLY_RE = re.compile(
  r"^(?:अर्जुन\s*उवाच|(?:श्री\s*)?भगवा(?:न्\s*|नु)वाच|सञ्जय\s*उवाच|संजय\s*उवाच|धृतराष्ट्र\s*उवाच)(?:\s+इति)?\s*[।॥\-–—]*$"
)


def _split_trailing_avatarika(
  sents: List[str],
  *,
  allow_all: bool = False,
  include_preceding_verb: bool = True,
) -> Tuple[List[str], str]:
  """Split a trailing lead-in sentence introducing the next verse."""
  min_len = 1 if allow_all else 2
  if len(sents) < min_len:
    return sents, ""
  last = sents[-1].strip()
  if len(last) > 320:
    return sents, ""
  if _AVATARIKA_TAIL_VERB_RE.search(last) or _SPEAKER_LEAD_RE.match(last):
    take = 1
    # Check if preceded by broken mid-sentence fragment ending in र्थम् । (like 18.66 -> 18.67)
    if (
      len(sents) >= min_len + 1
      and len(last) < 60
      and len(sents[-2]) < 200
      and re.search(r"(?:र्थम्|सिद्धये|व्याजेन)\s*[।॥]*$", sents[-2].strip())
    ):
      take = 2
    # Check if preceded by bare speaker label (e.g. "सञ्जय उवाच" + "तत्र ... इत्यर्थः ।")
    if (
      len(sents) >= min_len + take
      and _SPEAKER_ONLY_RE.match(sents[-1 - take].strip())
    ):
      take += 1
    # Check if preceded by intro verb + speaker label
    if (
      include_preceding_verb
      and len(sents) >= min_len + take
      and _SPEAKER_LEAD_RE.match(sents[-take].strip())
      and len(sents[-1 - take]) < 240
      and _AVATARIKA_TAIL_VERB_RE.search(sents[-1 - take].strip())
    ):
      take += 1
    if len(sents) - take >= (0 if allow_all else 1):
      joined = " ".join(x.strip() for x in sents[-take:])
      return sents[:-take], joined
  return sents, ""


@dataclass
class VerseContent:
  chapter: int
  verse: int
  avatarika: str
  prose_paras: List[str]
  trailing_colophon: str = ""
  redirect_to: Optional[int] = None


def parse_ennaccan_source() -> Tuple[str, Dict[int, str], Dict[Tuple[int, int], VerseContent]]:
  raw_lines = SRC_TXT.read_text(encoding="utf-8").splitlines()

  # 1. Root frontmatter: Sanskrit प्रस्तावना (L214..332) + work Maṅgala/अवतारिका (L503..513)
  prastavana_paras: List[str] = []
  cur: List[str] = []
  for i in range(213, 332):
    raw = raw_lines[i]
    s = _clean_noise_line(raw)
    if not s:
      if cur and not raw.strip() and re.search(r"[।॥:\-]$", cur[-1]):
        prastavana_paras.append("\n".join(cur))
        cur = []
      continue
    if s == "प्रस्तावना":
      prastavana_paras.append("**प्रस्तावना**")
      continue
    cur.append(s)
  if cur:
    prastavana_paras.append("\n".join(cur))

  opening_lines = [_clean_noise_line(raw_lines[i]) for i in range(502, 513)]
  opening_lines = [x for x in opening_lines if x]
  opening_cleaned_parts: List[str] = []
  for x in opening_lines:
    if re.match(r"^\[?\s*अवतारिका\s*\]?$", x):
      opening_cleaned_parts.append("**अवतारिका**")
    else:
      opening_cleaned_parts.append(x)

  root_body_raw = "\n\n".join(prastavana_paras + opening_cleaned_parts)
  root_deva = f"{SOURCE_NOTE}\n\n{_clean_sanskrit_text(root_body_raw)}"

  mula_ch_dirs = {
    int(d.name[:2]): d
    for d in sorted(MULA_ROOT.iterdir())
    if d.is_dir() and re.match(r"^\d{2}_", d.name)
  }

  ch_intros: Dict[int, str] = {}
  verse_map: Dict[Tuple[int, int], VerseContent] = {}

  for ch, l_start, l_end in CH_BOUNDS:
    ch_raw_slice = list(raw_lines[l_start - 1 : l_end])
    if ch == 13 and ch_raw_slice:
      ch_raw_slice[-1] = re.sub(r"चतुर्दशाऽध्यायः.*$", "", ch_raw_slice[-1])
    elif ch == 14 and ch_raw_slice:
      ch_raw_slice[0] = re.sub(r"^.*?वृत्तः\s*।।\s*", "", ch_raw_slice[0])

    cleaned_lines = [_clean_noise_line(ln) for ln in ch_raw_slice]
    exp = _split_sentences_and_mula(cleaned_lines)

    cdir = mula_ch_dirs[ch]
    vfiles = sorted([f for f in cdir.iterdir() if f.is_file() and f.name != "_index.md"])
    if ch == 13:
      vfiles = [f for f in vfiles if not f.name.startswith("01_")]

    vmeta = []
    for vf in vfiles:
      vn = int(vf.name[:2])
      pdf_vn = (vn - 1) if ch == 13 else vn
      txt = vf.read_text(encoding="utf-8").split("+++", 2)[2]
      blks = details_common.parse_details(txt)
      mula_raw = blks[0].body if blks else txt
      mula_clean = re.sub(
        r"^(?:अर्जुन\s*उवाच|श्री\s*भगवानुवाच|सञ्जय\s*उवाच|संजय\s*उवाच|धृतराष्ट्र\s*उवाच)\s*",
        "",
        mula_raw.strip(),
      )
      mlines = [l.strip() for l in mula_clean.splitlines() if l.strip()]
      # In 1.28, mUlam has "कृपया परयाऽऽविष्टो विषीदन्निदमब्रवीत् । दृष्ट्वेमं स्वजनं..."
      # Ennaccan comments on 1.28a at the end of 1.26-27 and on 1.28b + 1.29 + 1.30 together;
      # anchoring 1.28 to line 2 ("दृष्ट्वेमं...") keeps 1.28 grouped with 1.29-30 (0 redirect issues).
      anchor_line = mlines[1] if (ch == 1 and vn == 28 and len(mlines) > 1) else mlines[0]
      vmeta.append((
        vn,
        pdf_vn,
        _kgrams(_cons_skel(anchor_line), 4),
        _kgrams(_cons_skel(mula_clean), 4),
        anchor_line,
      ))

    cands = [
      (idx, s, _kgrams(_cons_skel(s), 4), _kgrams(_cons_skel(" ".join(exp[idx : idx + 3])), 4))
      for idx, s in enumerate(exp)
      if len(re.findall(r"[\u0905-\u0963]", s)) >= 10
    ]

    V, C = len(vmeta), len(cands)
    scores = np.zeros((V, C), dtype=np.float32)
    for i, (vn, pdf_vn, h1, fg, _) in enumerate(vmeta):
      vn_deva = sanscript.transliterate(str(pdf_vn), sanscript.IAST, sanscript.DEVANAGARI)
      num_re = re.compile(rf"(?:।।|॥|।)\s*(?:{pdf_vn}|{vn_deva})\s*(?:।।|॥|।|$)")
      d1, df = max(1, len(h1)), max(1, len(fg))
      for j, (_, s, sk1, skw) in enumerate(cands):
        h1_ov = len(h1 & sk1) / d1
        fg_ov = len(fg & skw) / df
        sc = 0.60 * h1_ov + 0.40 * fg_ov - (0.40 if h1_ov < 0.25 else 0.0)
        if num_re.search(s):
          sc += 0.15
        if len(s) > 150 and not re.search(r"(?:।।|॥|।)\s*[०-९\d]+\s*(?:।।|॥|।)\s*$", s):
          sc -= 0.30
        scores[i, j] = sc

    dp = np.full((V, C), -1e9, dtype=np.float64)
    ptr = np.zeros((V, C), dtype=np.int32)
    dp[0] = scores[0]
    for i in range(1, V):
      bp, bk = -1e9, -1
      for j in range(C):
        if j > 0 and dp[i - 1, j - 1] > bp:
          bp, bk = dp[i - 1, j - 1], j - 1
        if bk >= 0:
          dp[i, j] = bp + scores[i, j]
          ptr[i, j] = bk

    j = int(np.argmax(dp[V - 1]))
    path = [0] * V
    for i in range(V - 1, -1, -1):
      path[i] = j
      j = int(ptr[i, j])

    split_inserts: Dict[int, Tuple[str, str]] = {}
    for i, (vn, pdf_vn, h1, fg, m0) in enumerate(vmeta):
      idx = cands[path[i]][0]
      res_split = _split_inline_mula_prefix(exp[idx], m0)
      if res_split:
        split_inserts[idx] = res_split

    if split_inserts:
      new_exp: List[str] = []
      idx_remap: Dict[int, int] = {}
      for old_idx, line in enumerate(exp):
        if old_idx in split_inserts:
          pre, post = split_inserts[old_idx]
          new_exp.append(pre)
          idx_remap[old_idx] = len(new_exp)
          new_exp.append(post)
        else:
          idx_remap[old_idx] = len(new_exp)
          new_exp.append(line)
      exp = new_exp
      anchor_indices = [idx_remap[cands[path[i]][0]] for i in range(V)]
    else:
      anchor_indices = [cands[path[i]][0] for i in range(V)]

    groups = []
    for i, (vn, pdf_vn, h1, fg, m0) in enumerate(vmeta):
      idx = anchor_indices[i]
      vn_deva = sanscript.transliterate(str(pdf_vn), sanscript.IAST, sanscript.DEVANAGARI)
      num_re = re.compile(rf"(?:।।|॥|।)\s*(?:{pdf_vn}|{vn_deva})\s*(?:।।|॥|।|$)")
      sh_end = idx
      for k in range(idx, min(len(exp), idx + 5)):
        s = exp[k]
        if k > idx and num_re.search(exp[k - 1]):
          break
        sk = _kgrams(_cons_skel(s), 4)
        ov = len(sk & fg)
        if (
          k == idx
          or num_re.search(s)
          or (ov >= 4 and len(s) < 120 and not re.search(r"इत्यर्थः|इति भावः|तथा च| - ", s))
        ):
          sh_end = k
        else:
          break
      if groups:
        prev = groups[-1]
        between = exp[prev["sh_end"] + 1 : idx]
        # Strip trailing 1.28a from between 1.27 and 1.28b (L730 was 1.28a before L734)
        if not between:
          prev["vns"].append(vn)
          prev["pdf_vns"].append(pdf_vn)
          prev["sh_end"] = sh_end
          prev["fg"] = prev["fg"] | fg
          continue
      groups.append({
        "vns": [vn],
        "pdf_vns": [pdf_vn],
        "start_idx": idx,
        "sh_end": sh_end,
        "fg": set(fg),
      })

    # Pre-verse-1 lines -> chapter intro + v1_av
    pre_raw = exp[: groups[0]["start_idx"]]
    pre_lines: List[str] = []
    for s in pre_raw:
      s_clean = s.strip()
      if not s_clean:
        continue
      # Remove chapter heading / bracketed chapter name prefix
      s_clean = re.sub(
        r"^(?:[।\-.\s]*)(?:।।\s*श्रीकृष्णाय\s*नमः\s*।।\s*)?" + _HEADER_CHAP_RE + r"(?:\s*\[.*?\])?\s*",
        "",
        s_clean,
      ).strip()
      s_clean = re.sub(r"^\[.*?योग[ः:]?\s*\]\s*", "", s_clean).strip()
      if not s_clean or s_clean in ("।। शुभमस्तु ।।", "सुखरूपं ब्रह्म"):
        continue
      pre_lines.append(s_clean)

    # Join wrapped pre_lines before sentence splitting so mid-sentence line-wraps stay whole
    pre_sents = _split_sentences_and_mula([" ".join(pre_lines)]) if pre_lines else []

    v1_av = ""
    if ch == 1:
      v1_av = _clean_sanskrit_text(" ".join(pre_sents))
    elif ch == 2:
      v1_av = _clean_sanskrit_text(" ".join(pre_sents))
    elif ch == 11:
      # Ch 11: sentences ending "... द्रष्टुकामोऽर्जुन उवाच इत्यर्थः ।" are chapter intro;
      # "तत्रादौ त्रिभिः श्लोकैः ..." is 11.1 avatarika
      if len(pre_sents) >= 3:
        ch_intros[ch] = _clean_sanskrit_text(" ".join(pre_sents[:-1]))
        v1_av = _clean_sanskrit_text(pre_sents[-1])
      elif pre_sents:
        ch_intros[ch] = _clean_sanskrit_text(" ".join(pre_sents))
    elif ch == 6:
      # Ch 6 has a single chapter+v1 intro sentence without speaker label
      ch_intros[ch] = _clean_sanskrit_text(" ".join(pre_sents))
    else:
      rem_intro, v1_lead = _split_trailing_avatarika(pre_sents, allow_all=False, include_preceding_verb=False)
      if v1_lead:
        v1_av = _clean_sanskrit_text(v1_lead)
      if rem_intro:
        ch_intros[ch] = _clean_sanskrit_text(" ".join(rem_intro))

    cur_avat = v1_av
    for gi, g in enumerate(groups):
      nxt_start = groups[gi + 1]["start_idx"] if gi + 1 < len(groups) else len(exp)
      post_slice = exp[g["sh_end"] + 1 : nxt_start]

      num_res = [
        re.compile(rf"(?:।।|॥|।)\s*(?:{pvn}|{sanscript.transliterate(str(pvn), sanscript.IAST, sanscript.DEVANAGARI)})\s*(?:।।|॥|।|$)")
        for pvn in g["pdf_vns"]
      ]
      filtered_sents: List[str] = []
      for s in post_slice:
        s_st = s.strip()
        if not s_st:
          continue
        # For Ch 1 v27, strip the half-verse 1.28a quote "कृपया परयाऽऽविष्टो विषीदन्निदमब्रवीत् ।"
        if ch == 1 and 27 in g["vns"] and "कृपया परयाऽऽविष्टो" in s_st:
          continue
        sk = _kgrams(_cons_skel(s_st), 4)
        ov_ratio = len(sk & g["fg"]) / max(1, len(sk))
        is_comm_marker = bool(
          re.search(r"इत्यर्थः|इति भावः|इति हृदयम्|तथा च|स्मृतम्|श्रुतम्|\s-\s|'", s_st)
        )
        is_end_num = any(nr.search(s_st) for nr in num_res)
        if (
          not is_comm_marker
          and len(s_st) < 120
          and (
            (is_end_num and ov_ratio >= 0.35)
            or (ov_ratio >= 0.60 and len(sk) >= 8)
          )
        ):
          continue
        filtered_sents.append(s_st)

      joined_pre = " ".join(filtered_sents)
      pre_parts = re.split(r"(?<=मा\s+शुचः)\s+(?=एवं\s+स्वोपदेशेन)", joined_pre)
      filtered_sents = _split_sentences_and_mula(pre_parts) if joined_pre.strip() else []

      tail_avat = ""
      if gi + 1 < len(groups) and filtered_sents:
        filtered_sents, tail_avat = _split_trailing_avatarika(filtered_sents)

      trailing_colophon = ""
      if ch == 18 and gi + 1 == len(groups):
        # Keep 18.78 commentary clean and attach colophon+closing verse at the very end
        col_idx = next(
          (idx_c for idx_c, x in enumerate(filtered_sents) if "श्रीशैलबुक्कपट्टण" in x),
          None,
        )
        if col_idx is not None:
          trailing_colophon = _clean_sanskrit_text(" ".join(filtered_sents[col_idx:]))
          filtered_sents = filtered_sents[:col_idx]

      prose_raw = " ".join(filtered_sents)
      prose_clean = _clean_sanskrit_text(prose_raw) if prose_raw.strip() else ""
      prose_paras = [prose_clean] if prose_clean else []

      av_clean = cur_avat.strip()
      cur_avat = _clean_sanskrit_text(tail_avat) if tail_avat.strip() else ""

      vns = g["vns"]
      canon_vn = vns[0]
      if len(vns) > 1:
        ch_sdir = sorted(STATIC_ROOT.glob(f"{ch:02d}_*"))[0]
        non_redir = []
        for v_cand in vns:
          vf_hits = sorted(ch_sdir.glob(f"{v_cand:02d}_*.md"))
          if vf_hits:
            b_txt = vf_hits[0].read_text(encoding="utf-8").split("+++", 2)[2]
            r_blks = [b for b in details_common.parse_details(b_txt) if b.title == "रामानुजः"]
            if r_blks and not ("दृश्या।]]" in r_blks[0].body and len(r_blks[0].body.strip()) < 100):
              non_redir.append(v_cand)
        if len(non_redir) == 1:
          canon_vn = non_redir[0]

      if av_clean or prose_paras:
        verse_map[(ch, canon_vn)] = VerseContent(
          chapter=ch,
          verse=canon_vn,
          avatarika=av_clean,
          prose_paras=prose_paras,
          trailing_colophon=trailing_colophon,
          redirect_to=None,
        )
        for v_sib in vns:
          if v_sib != canon_vn:
            verse_map[(ch, v_sib)] = VerseContent(
              chapter=ch,
              verse=v_sib,
              avatarika="",
              prose_paras=[],
              redirect_to=canon_vn,
            )

  return root_deva, ch_intros, verse_map


# --- Safe block insertion helpers (0-byte mutation of existing blocks) ---

def _remove_existing_ennaccan_blocks(container_raw: str) -> str:
  blocks = details_common.parse_details(container_raw)
  to_remove = [b for b in blocks if b.title.startswith(TITLE_BASE)]
  if not to_remove:
    return container_raw
  out = container_raw
  for b in reversed(to_remove):
    left = out[: b.start].rstrip("\n")
    right = out[b.end :].lstrip("\n")
    if left and right:
      out = left + "\n\n" + right
    else:
      out = left + right
  return out


def _insert_block_in_container(container_raw: str, title: str, body_md: str) -> str:
  cleaned = _remove_existing_ennaccan_blocks(container_raw)
  blocks = details_common.parse_details(cleaned)

  tippani_idx = next(
    (i for i, b in enumerate(blocks) if b.title.startswith("विश्वास-टिप्पनी")),
    len(blocks),
  )
  search_slice = blocks[:tippani_idx]

  ins_after_idx: Optional[int] = None
  for pat in (r"उत्तमूरु-वीरराघवः - रसास्वादः", r"^वेङ्कटनाथः", r"^आदिदेवानन्दः"):
    hits = [i for i, b in enumerate(search_slice) if re.search(pat, b.title)]
    if hits:
      ins_after_idx = hits[-1]
      break

  new_block = f"<details><summary>{title}</summary>\n\n{body_md.strip()}\n</details>"

  if ins_after_idx is not None:
    pos = blocks[ins_after_idx].end
    left = cleaned[:pos].rstrip("\n")
    right = cleaned[pos:].lstrip("\n")
    return left + "\n\n" + new_block + ("\n\n" + right if right else "\n")
  elif tippani_idx < len(blocks):
    pos = blocks[tippani_idx].start
    left = cleaned[:pos].rstrip("\n")
    right = cleaned[pos:].lstrip("\n")
    return (left + "\n\n" if left else "") + new_block + "\n\n" + right
  else:
    base = cleaned.rstrip("\n")
    return (base + "\n\n" if base else "") + new_block + "\n"


def _insert_into_sarvash_tikah_unit(st_raw: str, title: str, body_md: str) -> str:
  blocks = details_common.parse_details(st_raw)
  assert len(blocks) == 1 and blocks[0].title == "सर्वाष् टीकाः"
  st = blocks[0]
  new_inner = _insert_block_in_container(st.body_raw, title, body_md)
  return st_raw[: st.body_start] + "\n\n" + new_inner.strip("\n") + "\n" + st_raw[st.close_start :]


def _split_sentences_for_units(paras: List[str]) -> List[Tuple[int, str]]:
  out: List[Tuple[int, str]] = []
  for pi, p in enumerate(paras):
    sents = [s.strip() for s in re.split(r"(?<=[।॥?!])\s+", p) if s.strip()]
    if not sents:
      sents = [p.strip()]
    for s in sents:
      out.append((pi, s))
  return out


def _join_aligned_frags(items: List[Tuple[int, str]]) -> str:
  by_p: Dict[int, List[str]] = {}
  order_p: List[int] = []
  for pi, s in items:
    if pi not in by_p:
      by_p[pi] = []
      order_p.append(pi)
    by_p[pi].append(s)
  return "\n\n".join(" ".join(by_p[pi]) for pi in order_p)


def apply_to_file_content(orig_txt: str, vc: VerseContent) -> str:
  m_fm = re.match(r"\A(\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$))", orig_txt, flags=re.S)
  fm = m_fm.group(1) if m_fm else ""
  body = orig_txt[len(fm) :]

  if vc.redirect_to is not None:
    v_deva = sanscript.transliterate(str(vc.redirect_to), sanscript.IAST, sanscript.DEVANAGARI)
    redir_body = f"[[{v_deva}-तमस्य व्याख्या दृश्या।]]"
    top_blocks = details_common.parse_details(body)
    ram_blks = [b for b in top_blocks if b.title == "रामानुजः"]
    if ram_blks and not ("दृश्या।]]" in ram_blks[0].body and len(ram_blks[0].body.strip()) < 100):
      ram = ram_blks[0]
      segs = details_common.split_details_and_gaps(ram.body_raw)
      first_st_done = False
      new_ram_parts: List[str] = []
      for blk, raw in segs:
        if blk is not None and blk.title == "सर्वाष् टीकाः" and not first_st_done:
          new_ram_parts.append(_insert_into_sarvash_tikah_unit(raw, TITLE_BASE, redir_body))
          first_st_done = True
        elif blk is not None and blk.title == "सर्वाष् टीकाः":
          b0 = details_common.parse_details(raw)[0]
          cleaned_in = _remove_existing_ennaccan_blocks(b0.body_raw)
          if cleaned_in != b0.body_raw:
            new_ram_parts.append(
              raw[: b0.body_start] + "\n\n" + cleaned_in.strip("\n") + "\n" + raw[b0.close_start :]
            )
          else:
            new_ram_parts.append(raw)
        else:
          new_ram_parts.append(raw)
      new_ram_body = "".join(new_ram_parts)
      new_body = body[: ram.body_start] + new_ram_body + body[ram.close_start :]
      new_body = _remove_existing_ennaccan_blocks(new_body)
      return fm + new_body
    else:
      new_body = _insert_block_in_container(body, TITLE_BASE, redir_body)
      return fm + new_body

  full_md_parts: List[str] = []
  if vc.avatarika:
    full_md_parts.append(vc.avatarika)
  full_md_parts.extend(vc.prose_paras)
  if vc.trailing_colophon:
    full_md_parts.append(vc.trailing_colophon)
  full_md = "\n\n".join(p for p in full_md_parts if p.strip())

  top_blocks = details_common.parse_details(body)
  ram_blks = [b for b in top_blocks if b.title == "रामानुजः"]
  if not ram_blks or ("दृश्या।]]" in ram_blks[0].body and len(ram_blks[0].body.strip()) < 100):
    new_body = _insert_block_in_container(body, TITLE_BASE, full_md)
    return fm + new_body

  ram = ram_blks[0]
  segs = details_common.split_details_and_gaps(ram.body_raw)
  unit_texts: List[str] = []
  st_indices: List[int] = []
  cur_gap = ""
  for si, (blk, raw) in enumerate(segs):
    if blk is None:
      cur_gap += raw
    elif blk.title == "सर्वाष् टीकाः":
      unit_texts.append(cur_gap.strip())
      st_indices.append(si)
      cur_gap = ""

  if not st_indices:
    new_body = _insert_block_in_container(body, TITLE_BASE, full_md)
    return fm + new_body

  per_unit_items: Dict[int, List[Tuple[int, str]]] = {u: [] for u in range(len(st_indices))}
  if len(st_indices) == 1:
    per_unit_items[0] = [(i, p) for i, p in enumerate(full_md_parts)]
  else:
    u0_clean = re.sub(r"॥[\d.]+॥", "", unit_texts[0]).strip()
    u0_is_pre = (
      len(re.findall(r"[\u0905-\u0963]", u0_clean)) < 15
      or (
        bool(vc.avatarika)
        and len(u0_clean) < 150
        and bool(re.search(r"(?:आह|उवाच|पप्रच्छ|पृच्छति|उच्यते|दर्शयति)\s*[-–—।]*$", u0_clean))
      )
    )

    next_p_idx = 0
    if vc.avatarika and u0_is_pre:
      per_unit_items[0].append((0, vc.avatarika))
      next_p_idx = 1

    if u0_is_pre:
      target_units = unit_texts[1:]
      unit_offset = 1
      paras_to_align = vc.prose_paras
    else:
      target_units = unit_texts
      unit_offset = 0
      paras_to_align = ([vc.avatarika] if vc.avatarika else []) + vc.prose_paras

    if paras_to_align:
      sent_items = _split_sentences_for_units(paras_to_align)
      sent_items = [(pi + next_p_idx, s) for pi, s in sent_items]
      frags = [s for _, s in sent_items]
      aligned = ba.align_fragments_to_units(
        frags, target_units, kind="sa", w_lin=1.0, w_quad=10.0
      )
      for item, u in zip(sent_items, aligned):
        per_unit_items[u + unit_offset].append(item)

    if vc.trailing_colophon:
      last_u = len(st_indices) - 1
      col_pi = next_p_idx + len(paras_to_align)
      per_unit_items[last_u].append((col_pi, vc.trailing_colophon))

  new_ram_parts: List[str] = []
  st_pos = 0
  for si, (blk, raw) in enumerate(segs):
    if blk is not None and blk.title == "सर्वाष् टीकाः":
      items = per_unit_items.get(st_pos, [])
      if items:
        chunk_md = _join_aligned_frags(items)
        new_ram_parts.append(_insert_into_sarvash_tikah_unit(raw, TITLE_BASE, chunk_md))
      else:
        b0 = details_common.parse_details(raw)[0]
        cleaned_in = _remove_existing_ennaccan_blocks(b0.body_raw)
        if cleaned_in != b0.body_raw:
          new_ram_parts.append(
            raw[: b0.body_start] + "\n\n" + cleaned_in.strip("\n") + "\n" + raw[b0.close_start :]
          )
        else:
          new_ram_parts.append(raw)
      st_pos += 1
    else:
      new_ram_parts.append(raw)

  new_ram_body = "".join(new_ram_parts)
  new_body = body[: ram.body_start] + new_ram_body + body[ram.close_start :]
  new_body = _remove_existing_ennaccan_blocks(new_body)
  return fm + new_body


def apply_to_index_content(orig_txt: str, title: str, content_md: str, *, allow_inside_ram: bool) -> str:
  m_fm = re.match(r"\A(\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$))", orig_txt, flags=re.S)
  fm = m_fm.group(1) if m_fm else ""
  body = orig_txt[len(fm) :]
  if allow_inside_ram:
    top_blocks = details_common.parse_details(body)
    ram_blks = [b for b in top_blocks if b.title == "रामानुजः"]
    if ram_blks:
      ram = ram_blks[0]
      segs = details_common.split_details_and_gaps(ram.body_raw)
      done = False
      new_parts: List[str] = []
      for blk, raw in segs:
        if blk is not None and blk.title == "सर्वाष् टीकाः" and not done:
          new_parts.append(_insert_into_sarvash_tikah_unit(raw, title, content_md))
          done = True
        else:
          new_parts.append(raw)
      if done:
        new_body = body[: ram.body_start] + "".join(new_parts) + body[ram.close_start :]
        new_body = _remove_existing_ennaccan_blocks(new_body)
        return fm + new_body
  new_body = _insert_block_in_container(body, title, content_md)
  return fm + new_body


def audit_redirects(verse_map: Dict[Tuple[int, int], VerseContent]) -> List[dict]:
  all_issues: List[dict] = []
  mula_ch_dirs = {
    int(d.name[:2]): d
    for d in sorted(MULA_ROOT.iterdir())
    if d.is_dir() and re.match(r"^\d{2}_", d.name)
  }
  for ch in range(1, 19):
    ch_comm: Dict[int, str] = {}
    for (c, v), vc in verse_map.items():
      if c == ch:
        if vc.redirect_to is not None:
          v_deva = sanscript.transliterate(str(vc.redirect_to), sanscript.IAST, sanscript.DEVANAGARI)
          ch_comm[v] = f"[[{v_deva}-तमस्य व्याख्या दृश्या।]]"
        else:
          ch_comm[v] = "\n\n".join(
            ([vc.avatarika] if vc.avatarika else [])
            + vc.prose_paras
            + ([vc.trailing_colophon] if vc.trailing_colophon else [])
          )
    ch_mula: Dict[int, str] = {}
    for vf in sorted(mula_ch_dirs[ch].iterdir()):
      if vf.is_file() and vf.name != "_index.md":
        vn = int(vf.name[:2])
        txt = vf.read_text(encoding="utf-8").split("+++", 2)[2]
        blks = details_common.parse_details(txt)
        ch_mula[vn] = blks[0].body if blks else txt
    issues = bs.audit_commentary_redirects(ch_comm, ch_mula)
    for iss in issues:
      iss["chapter"] = ch
      all_issues.append(iss)
  return all_issues


def run_interleave(*, dry_run: bool = True) -> Dict[str, object]:
  root_deva, ch_intros, verse_map = parse_ennaccan_source()
  redir_issues = audit_redirects(verse_map)

  changed_paths: List[str] = []
  bytes_added_by_ch: Dict[int, int] = {ch: 0 for ch in range(1, 19)}
  direct_by_ch: Dict[int, int] = {ch: 0 for ch in range(1, 19)}
  redir_by_ch: Dict[int, int] = {ch: 0 for ch in range(1, 19)}

  # 1. Root _index.md
  root_idx = STATIC_ROOT / "_index.md"
  orig_root = root_idx.read_text(encoding="utf-8")
  new_root = apply_to_index_content(orig_root, TITLE_UPODGHATA, root_deva, allow_inside_ram=False)
  assert details_common.has_balanced_details(new_root), f"Unbalanced details in {root_idx}"
  assert not cvd.find_intra_detail_headings(new_root), f"Intra-detail heading in {root_idx}"
  if new_root != orig_root:
    changed_paths.append(str(root_idx))
    if not dry_run:
      root_idx.write_text(new_root, encoding="utf-8")

  # 2. Chapter _index.md files
  ch_dirs = {
    int(d.name[:2]): d
    for d in sorted(STATIC_ROOT.iterdir())
    if d.is_dir() and re.match(r"^\d{2}_", d.name)
  }
  ch_intro_written = 0
  for ch, intro_md in sorted(ch_intros.items()):
    idx_p = ch_dirs[ch] / "_index.md"
    orig = idx_p.read_text(encoding="utf-8")
    has_ram = any(b.title == "रामानुजः" for b in details_common.parse_details(orig.split("+++", 2)[2]))
    t_idx = TITLE_BASE if has_ram else TITLE_AVATARIKA
    new_txt = apply_to_index_content(orig, t_idx, intro_md, allow_inside_ram=has_ram)
    assert details_common.has_balanced_details(new_txt), f"Unbalanced details in {idx_p}"
    assert not cvd.find_intra_detail_headings(new_txt), f"Intra-detail heading in {idx_p}"
    if new_txt != orig:
      ch_intro_written += 1
      bytes_added_by_ch[ch] += max(0, len(new_txt.encode("utf-8")) - len(orig.encode("utf-8")))
      changed_paths.append(str(idx_p))
      if not dry_run:
        idx_p.write_text(new_txt, encoding="utf-8")

  # 3. Verse files
  for (ch, vn), vc in sorted(verse_map.items()):
    cdir = ch_dirs[ch]
    hits = sorted(cdir.glob(f"{vn:02d}_*.md"))
    assert hits, f"Missing target file for {ch:02d}.{vn:02d}"
    fp = hits[0]
    orig = fp.read_text(encoding="utf-8")
    new_txt = apply_to_file_content(orig, vc)
    assert details_common.has_balanced_details(new_txt), f"Unbalanced details in {fp}"
    assert not cvd.find_intra_detail_headings(new_txt), f"Intra-detail heading in {fp}"
    if vc.redirect_to is not None:
      redir_by_ch[ch] += 1
    else:
      direct_by_ch[ch] += 1
    if new_txt != orig:
      bytes_added_by_ch[ch] += max(0, len(new_txt.encode("utf-8")) - len(orig.encode("utf-8")))
      changed_paths.append(str(fp))
      if not dry_run:
        fp.write_text(new_txt, encoding="utf-8")

  stats = {
    "ch_intros": sorted(ch_intros.keys()),
    "ch_intro_changed": ch_intro_written,
    "direct_verses": sum(direct_by_ch.values()),
    "redirect_verses": sum(redir_by_ch.values()),
    "total_verses": sum(direct_by_ch.values()) + sum(redir_by_ch.values()),
    "files_changed": len(changed_paths),
    "redirect_issues": len(redir_issues),
    "direct_by_ch": direct_by_ch,
    "redir_by_ch": redir_by_ch,
    "bytes_added_by_ch": bytes_added_by_ch,
    "root_bytes": len(root_deva.encode("utf-8")),
  }
  print(f"Ennaccan Dasa interleave (dry_run={dry_run}):")
  print(f"  root_bytes={stats['root_bytes']} ch_intros={stats['ch_intros']}")
  print(f"  total_verses={stats['total_verses']} (direct={stats['direct_verses']}, redir={stats['redirect_verses']})")
  print(f"  files_changed={stats['files_changed']} redirect_issues={stats['redirect_issues']}")
  if redir_issues:
    for iss in redir_issues:
      print("  REDIR_ISSUE:", iss)
  return stats


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--apply", action="store_true", help="Write changes (default dry-run)")
  args = ap.parse_args()
  run_interleave(dry_run=not args.apply)


if __name__ == "__main__":
  main()
