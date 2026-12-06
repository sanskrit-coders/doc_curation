"""Interleave remaining Tiruvāymoḻi anuvāda-s and commentaries into
``23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/sarva-prastutiH/``:

- Fill 10 missing ``Hart`` verses from ``bhAShAntaram/hart/``
- Fill 11 missing ``श्रीरङ्गदेशिक-स्वामी - सहस्रगीतिः (सं)`` verses (and fix shifted 02/10/05)
- ``Satyamurthi Ayyangar (en)`` (100 decade intros, 1,101 translations in ``अनुवादाः``, 673 notes)
- ``वेङ्कटनाथः - द्रमिडोपनिषत्-तात्पर्यरत्नावली`` & ``द्रमिडोपनिषत्-सारः`` (centum & decade ``_index.md``)
- ``कल्कि-नरसिंहः`` (``सहस्रगाथा-रत्नावली (सं) (यान्त्रिक-पाठः)`` in ``अनुवादाः`` + Kannada commentary)
- ``वेङ्कट-शेषः`` (``सङ्गतिमणिमाला``, ``प्रतिबिम्ब-लहरी`` once proofread)
"""

from __future__ import annotations

import argparse
import glob
import os
import re
from typing import Dict, List, Optional, Tuple

from doc_curation.md.content_processor.details.common import parse_details
from doc_curation.md.content_processor.footnote import helper as footnote_helper

TVM_ROOT = (
  "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kAvyam/drAviDam/"
  "4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892"
)
BV_ROOT = os.path.join(TVM_ROOT, "bhagavad-viShayam")
SARVA_ROOT = os.path.join(TVM_ROOT, "sarva-prastutiH")
HART_ROOT = os.path.join(TVM_ROOT, "bhAShAntaram", "hart")
SATYAMURTI_ROOT = os.path.join(TVM_ROOT, "bhAShAntaram", "satyamUrtiH")
DTR_ROOT = os.path.join(BV_ROOT, "venkaTa-nAthAryaH", "dramiDopaniShat-tAtparya-ratnAvalI")
DSARA_PATH = os.path.join(BV_ROOT, "venkaTa-nAthAryaH", "dramiDopaniShat-sAraH.md")
KALKI_ROOT = os.path.join(BV_ROOT, "kalki-narasimhAchArya")
VS_ROOT = os.path.join(BV_ROOT, "venkaTa-sheShaH")

_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

TITLE_ANUVADA = "अनुवादाः"
TITLE_SAHASRAGITI = "श्रीरङ्गदेशिक-स्वामी - सहस्रगीतिः (सं)"
TITLE_VENKATA_SHESHA_PL = "वेङ्कट-शेषः - प्रतिबिम्ब-लहरी"
TITLE_KALKI_SA = "कल्कि-नरसिंहः - सहस्रगाथा-रत्नावली (सं) (यान्त्रिक-पाठः)"
TITLE_KALKI_KN = "कल्कि-नरसिंहः (क) (यान्त्रिक-पाठः)"
TITLE_SM_TR = "Satyamurthi Ayyangar (en)"
TITLE_SM_NOTES = "Satyamurthi Ayyangar - Notes (en)"
TITLE_SM_INTRO = "Satyamurthi Ayyangar - Intro (en)"
TITLE_DTR = "वेङ्कटनाथः - द्रमिडोपनिषत्-तात्पर्यरत्नावली"
TITLE_VS_SANGATI = "वेङ्कट-शेषः - सङ्गतिमणिमाला"
TITLE_VS_INTRO = "वेङ्कट-शेषः - प्रतिबिम्बलहरी (प्रवेशः)"
TITLE_VS_PL = "वेङ्कट-शेषः - प्रतिबिम्ब-लहरी"

_MISSING_SAHASRAGITI: Dict[Tuple[int, int, int], str] = {
  (2, 10, 5): (
    "सन्दोहीभूत-बल-पाप-वृद्धिम् अमोघ-चक्रायुधालयस्य  \n"
    "निर्मलोदार-पर्वत-सरः-परिवृतस्य मालिरुंशोलै-गिरेर् बहिः-पर्वतस्य समाश्रयणाय गमनम् एवोपायः ॥ ५ ॥"
  ),
  (2, 10, 6): (
    "मार्ग इति चिन्तयन्तु नैच्यम् अकृत्वा शिक्य-स्थ-नवनीतादाऽऽलयस्य ।  \n"
    "पोतैः सह हरिणीभिर् आश्रितस्य मालिरुंशोलै-पर्वतस्य मार्ग-लग्नं तच्-चिन्तनम् एव समीचीनम् ॥ ६ ॥"
  ),
  (2, 10, 7): (
    "समीचीनम् इति चिन्तयन्तु नरक-मज्जनम् अकृत्वा भूमिं पूर्वम् उद्धृतवतो दीर्घ-वास-स्थानालयस्य ।  \n"
    "निर्मल-कलानिध्य्-आश्रित-मालिरुंशोलै-गिरेर् दक्षिण-मार्गेण प्राप्याभिगमनम् एव बलम् ॥ ७ ॥"
  ),
  (3, 8, 3): (
    "वाचैव स्तोतुं कृपां कुर्वद्-दिविषन्-नायक ! कालोद्यद्-बाल-चन्द्र-कान्ति-प्रकाश्य-वंश-गृहेषु ।  \n"
    "क्षीर-नवनीते चौर्येण भुक्तवन् ! गो-गोप-मातर् ! इति परामृशतो मम हस्तौ ॥ ३ ॥"
  ),
  (3, 8, 4): (
    "हस्ताभ्यां सम्यक् प्रणम्य प्रणम्य त्वां सर्वदा क्षण-कालम् अपि किञ्चिद् विच्छेदं विना ।  \n"
    "फण-शालि-सर्प आरुह्य शयानं परं त्वां यथार्थतया द्रष्टुम् आद्रियेते मम चक्षुषी ॥ ४ ॥"
  ),
  (3, 8, 8): (
    "अलंकार-तामरस-नयनैकाञ्जन-नील ! स्थित्वा मत्-प्राणं बाधमान-शीलातीत-भविष्यद्-वर्तमान-काल !  \n"
    "त्वां कदा द्रक्ष्यामि ॥ ८ ॥"
  ),
  (3, 8, 9): (
    "प्रतिगृह्णामि महाबले त्रीणि पदानि देहीत्य् उक्तवन् वञ्चक ! कंसं वञ्चयित्वा ।  \n"
    "बाणस्यान्तर्-बल-विनाशायाद्वितीय-सहस्र-भुज-च्छेदिन् ! पक्षि-सक्त ! त्वां कदा पुनः प्राप्स्यामि ॥ ९ ॥"
  ),
  (8, 7, 11): (
    "कान्तिमद्-उरग-शयनम् अस्मत्-परं लक्ष्मी-कान्तं चरण-समाश्रयण-प्रकारेणोदार-कुरुकापुरी-शठकोपेन ।  \n"
    "नाशयितुम् उक्ते सहस्र एतद् दशकं जन्मनो दूरी-भावाय नाशेन रक्षेत् स्व-नेत्रयो रक्तम् ॥ ११ ॥"
  ),
  (8, 8, 1): (
    "नेत्रयो रक्तो महा-वक्त्रो ऽधरे ऽपि रक्तः [[निरर्थेऽतः शुक्कुरद-नप्रकाशमान|??]]-तेजः-कान्तिमान् चञ्चल-मकर-कुण्डलवान् ।  \n"
    "मेघ-वर्णः कान्तिमत्-किरीटश् चतुर्-भुजो नम्र-शार्ङ्ग उज्ज्वल-शङ्ख-गदासि-चक्रवान् एको दासस्य ममान्तः-स्थः ॥ १ ॥"
  ),
  (8, 8, 2): (
    "दासस्य ममान्तः-स्थः शरीर-वर्त्य् अण्डावसथो बहिः-स्थः सदृशम् एवेदम् इति वक्तुं योग्य-प्रकारवान् न भवति परात् परः ।  \n"
    "परिमल-युक्त-गन्धादि-रसेष्व् आनन्दस्य निवृत्तावद्यस्य सारेणाविच्छिन्नानन्द-महिमवाञ् ज्ञानोपरितन एकः ॥ २ ॥"
  ),
  (8, 8, 3): (
    "ज्ञानोपरितनेष्व् एकं तस्य कृपया प्राप्तये मम ज्ञानस्यान्तर् निवेशितवान् अहं तद् अपि तस्य सरस-कृपैव ।  \n"
    "ज्ञानं प्राणश् च शरीरं चान्यद् अनवधिकं सर्वं हेयम् एव भवतीति ज्ञान-लाभार्थं प्रवर्त्य यावद्-अवध्य् आरुह्याहम् अपि स्वयम् एव भूत्वा निर्वृतः ॥ ३ ॥"
  ),
  (8, 8, 4): (
    "अहम् अपि स्वयम् एव भूत्वा निर्वृत यावद् यावतां चादिं स्वयं शिवो ब्रह्मा च भूत्वा विस्तृतमद्वितीय-कारणं ।  \n"
    "मधु-क्षीरेक्ष्व्-अमृतानि भूत्वा मधुरीभूतो मम शरीरे प्राणे ज्ञाने च स्थितम् एकं ज्ञातवान् ॥ ४ ॥"
  ),
}


def _strip_frontmatter(text: str) -> Tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      return "+++" + parts[1] + "+++", parts[2]
  return "", text


def _build_details(title: str, body: str) -> str:
  return f"<details><summary>{title}</summary>\n\n{body.strip()}\n</details>"


def _extract_fn_defs(text: str, prefix: str = "") -> Tuple[str, Dict[str, str]]:
  lines = text.splitlines()
  fn_defs: Dict[str, str] = {}
  body_lines: List[str] = []
  i = 0
  while i < len(lines):
    m = re.match(r"^\[\^([^\]]+)\]:(.*)$", lines[i])
    if m:
      fid = m.group(1)
      new_id = f"{prefix}{fid}" if prefix else fid
      buf = [f"[^{new_id}]:{m.group(2)}"]
      i += 1
      while i < len(lines) and (
        lines[i].startswith("    ")
        or lines[i].startswith("\t")
        or (
          lines[i].strip() == ""
          and i + 1 < len(lines)
          and (lines[i + 1].startswith("    ") or lines[i + 1].startswith("\t"))
        )
      ):
        buf.append(lines[i])
        i += 1
      fn_defs[new_id] = "\n".join(buf).rstrip()
    else:
      body_lines.append(lines[i])
      i += 1
  body = "\n".join(body_lines)
  if prefix:
    body = re.sub(r"\[\^([^\]]+)\](?!:)", lambda mm: f"[^{prefix}{mm.group(1)}]", body)
  return body, fn_defs


def _bind_local_footnotes(chunk: str, all_fn_defs: Dict[str, str]) -> str:
  refs = list(dict.fromkeys(re.findall(r"\[\^([^\]]+)\](?!:)", chunk)))
  if not refs or not all_fn_defs:
    return chunk.strip()
  defs_to_add = [all_fn_defs[r] for r in refs if r in all_fn_defs and f"[^{r}]:" not in chunk]
  if not defs_to_add:
    return chunk.strip()
  combined = chunk.strip() + "\n\n" + "\n\n".join(defs_to_add)
  try:
    combined = footnote_helper.define_footnotes_near_use(combined, preserve_ids=True)
  except Exception:
    pass
  return combined.strip()


def parse_missing_hart() -> Dict[str, str]:
  """Parse missing Hart translations from ``bhAShAntaram/hart/`` keyed by ``DP_<deva>``."""
  out: Dict[str, str] = {}
  for c in range(1, 11):
    cdir = os.path.join(HART_ROOT, f"{c:02d}")
    if not os.path.isdir(cdir):
      continue
    for fn in sorted(os.listdir(cdir)):
      if not fn.endswith(".md") or fn == "_index.md":
        continue
      txt = open(os.path.join(cdir, fn), encoding="utf-8").read()
      for m in re.finditer(
        r"(?ms)^([२३][०-९]{3})[।.]?\s+([A-Za-z\"“'(].+?)(?=\n(?:[२३][०-९]{3}\s|\s*-{3,}|\s*$))",
        txt,
      ):
        dp = f"DP_{m.group(1)}"
        lines = [l.rstrip() for l in m.group(2).strip().splitlines() if l.strip()]
        if lines:
          out[dp] = "  \n".join(lines)
  return out


def parse_satyamurti() -> Tuple[
  Dict[Tuple[int, int, int], str],
  Dict[Tuple[int, int, int], str],
  Dict[Tuple[int, int], str],
]:
  """Parse Satyamurthi Ayyangar's English translation, notes, and decade intros."""
  tr: Dict[Tuple[int, int, int], str] = {}
  notes: Dict[Tuple[int, int, int], str] = {}
  intros: Dict[Tuple[int, int], str] = {}

  for c in range(1, 11):
    cdirs = glob.glob(os.path.join(SATYAMURTI_ROOT, f"{c:02d}_*"))
    if not cdirs:
      continue
    dfiles = sorted(f for f in os.listdir(cdirs[0]) if f.endswith(".md") and f != "_index.md")
    for d, fn in enumerate(dfiles, 1):
      _, raw_body = _strip_frontmatter(open(os.path.join(cdirs[0], fn), encoding="utf-8").read())
      prefix = f"sm_{c:02d}_{d:02d}_"
      body_no_defs, fn_defs = _extract_fn_defs(raw_body, prefix=prefix)
      ms = list(re.finditer(r"(?m)^##\s+(?:00\s+Intro[^\n]*|(\d+)\.(\d+)\.(\d+))\s*$", body_no_defs))
      for i, m in enumerate(ms):
        end = ms[i + 1].start() if i + 1 < len(ms) else len(body_no_defs)
        chunk = body_no_defs[m.end():end].strip()
        if not chunk:
          continue
        if m.group(1) is None:
          intros[(c, d)] = _bind_local_footnotes(chunk, fn_defs)
          continue
        vnum = int(m.group(3))
        # Deduplicate 9.1.10 (source repeats 9.1.10 verbatim before 9.1.11)
        if (c, d, vnum) in tr:
          continue
        tr_m = re.search(r"\*\*English translation[^*]*\*\*\s*", chunk)
        no_m = re.search(r"(?m)^\*\*Notes?:?\*\*\s*", chunk)
        if tr_m:
          tr_end = no_m.start() if no_m else len(chunk)
          tr_text = chunk[tr_m.end():tr_end].strip()
          if tr_text:
            tr[(c, d, vnum)] = _bind_local_footnotes(tr_text, fn_defs)
        if no_m:
          no_text = chunk[no_m.end():].strip()
          if no_text:
            notes[(c, d, vnum)] = _bind_local_footnotes(no_text, fn_defs)
  return tr, notes, intros


def parse_dtr() -> Tuple[Dict[Tuple[int, int], str], Dict[int, List[str]], List[str]]:
  """Parse Vedānta Deśika's Dramiḍopaniṣat-tātparya-ratnāvalī (decades, centums, avatārikā/summary)."""
  decades: Dict[Tuple[int, int], str] = {}
  centums: Dict[int, List[str]] = {}
  summary_extras: List[str] = []

  for c in range(1, 11):
    fp = os.path.join(DTR_ROOT, f"{c:02d}.md")
    if not os.path.exists(fp):
      continue
    _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
    for b in parse_details(body, require_summary=True):
      if not b.title.strip().startswith("विश्वास-प्रस्तुतिः"):
        continue
      txt = b.body.strip()
      m = re.search(r"\((\d+)-(\d+)\)", txt)
      if m:
        decades[(int(m.group(1)), int(m.group(2)))] = txt
      elif re.search(rf"\({c}\)|^\D*{c}\b", txt[-20:]):
        centums.setdefault(c, []).append(txt)
      else:
        summary_extras.append(txt)
  return decades, centums, summary_extras


def _norm_ta(s: str) -> str:
  return re.sub(r"[^अ-हऴऱऩा-ौ्]+", "", s).replace("ऩ", "न").replace("ऱ", "र").replace("ऴ", "ल")


def _trigrams(s: str) -> set:
  return {s[i:i + 3] for i in range(max(0, len(s) - 2))}


def _load_host_mula_openings() -> Dict[Tuple[int, int, int], str]:
  host_mula: Dict[Tuple[int, int, int], str] = {}
  for c in range(1, 11):
    for d in range(1, 11):
      dd = os.path.join(SARVA_ROOT, f"{c:02d}", f"{d:02d}")
      if not os.path.isdir(dd):
        continue
      for fn in sorted(os.listdir(dd)):
        if not re.match(r"^\d{2}_.*\.md$", fn):
          continue
        v = int(fn[:2])
        txt = open(os.path.join(dd, fn), encoding="utf-8").read()
        for b in parse_details(txt, recursive=True, require_summary=True):
          if b.title.strip().startswith("मूलम् -"):
            lines = [_norm_ta(l) for l in b.body.splitlines() if l.strip()]
            host_mula[(c, d, v)] = "".join(lines)[:28]
            break
  return host_mula


def _clean_kalki_marker_line(s: str) -> str:
  """Normalize bold/page-marker/reconciler wrappers for Kalki marker detection only."""
  s2 = s.strip().strip("*").strip()
  s2 = re.sub(r"\[\[P?\d+\]\]\s*", "", s2).strip()
  s2 = re.sub(r"\[\[[^|\[\]]*\|([^\[\]]*)\]\]", r"\1", s2)
  return s2.strip().strip("*").strip()


def _split_kalki_verse_chunk(chunk_lines: List[str]) -> Tuple[Optional[str], Optional[str]]:
  """Split a single Kalki verse chunk into (sahasra_gatha_sa, kannada_commentary)."""
  cleaned = [_clean_kalki_marker_line(l) for l in chunk_lines]
  pra_idx = next(
    (i for i, cm in enumerate(cleaned) if re.match(r"^\s*\(?प्र(?:ति|[।॥!.\s-]|$)", cm)),
    None,
  )
  ta_idx = next(
    (i for i, cm in enumerate(cleaned) if re.match(r"^\s*\(?ता(?:त्सर|त्पर्य|त्पर्|त्पर|गि)?[।॥!|:)\-\s]+", cm)),
    None,
  )
  sgr_re = re.compile(r"^\s*\((?:[^)\n]{1,28}\)|[^)\n]*(?:स\s*[-–.]?\s*गा|सगार|गा[-–.]?र|x\s*[-–.]?\s*[mn]|2\.\d|3\.\d)[^)\n]*)\s*[~\-—]*\s*$")
  search_start = pra_idx + 1 if pra_idx is not None else 0
  search_end = ta_idx if ta_idx is not None else len(chunk_lines)
  sgr_idx = next((i for i in range(search_start, search_end) if sgr_re.match(cleaned[i])), None)

  # Fallback: if (स-गा-र) marker was OCR-dropped, detect trailing Sanskrit śloka before ता॥
  # (lines without Kannada short vowels ॆ/ॊ and without '=' gloss separators).
  sa_shloka: Optional[str] = None
  sa_start: Optional[int] = None
  if sgr_idx is not None:
    sa_start = sgr_idx + 1
  elif ta_idx is not None and ta_idx > search_start:
    j = ta_idx - 1
    while j >= search_start:
      ls = chunk_lines[j].strip()
      if not ls or re.match(r"^[०-९0-9]+$", ls):
        j -= 1
        continue
      if re.search(r"[ॆॊೞಱ=]", ls) or re.match(r"^(?:प्र|तिरुवाय्|सप्तम|पञ्चम|प्रथम|द्वितीय|तृतीय|चतुर्थ|षष्ठ|अष्टम|नवम|दशम)", ls):
        break
      j -= 1
    cand_lines = [l.strip() for l in chunk_lines[j + 1:ta_idx] if l.strip() and not re.match(r"^[०-९0-9]+$", l.strip())]
    if cand_lines and any("॥" in l or "!" in l or len(l) >= 25 for l in cand_lines):
      sa_start = j + 1

  if sa_start is not None:
    sa_lines = [l.strip() for l in chunk_lines[sa_start:search_end] if l.strip()]
    sa_lines = [l for l in sa_lines if not re.match(r"^[०-९0-9]+$", l)]
    if sa_lines:
      sa_shloka = "  \n".join(sa_lines)

  kn_parts: List[str] = []
  if pra_idx is not None:
    pra_end = sgr_idx if sgr_idx is not None else (sa_start if sa_start is not None else search_end)
    pra_txt = "\n".join(chunk_lines[pra_idx:pra_end]).strip()
    if pra_txt:
      kn_parts.append(pra_txt)
  if ta_idx is not None:
    ta_txt = "\n".join(chunk_lines[ta_idx:]).strip()
    if ta_txt:
      kn_parts.append(ta_txt)
  kn_comm = "\n\n".join(kn_parts).strip() or None
  return sa_shloka, kn_comm


def _parse_kalki_alt_shlokas() -> Dict[Tuple[int, int, int], str]:
  """Parse cleaner Sanskrit Sahasra-gāthā-ratnāvalī verses from ``kalki-narasimhAchArya/alt.md``."""
  fp = os.path.join(KALKI_ROOT, "alt.md")
  if not os.path.exists(fp):
    return {}
  _, alt = _strip_frontmatter(open(fp, encoding="utf-8").read())
  shodh = alt.find("## शोधनपत्रिका")
  if shodh != -1:
    alt = alt[:shodh]
  out: Dict[Tuple[int, int, int], str] = {}
  c_ms = list(re.finditer(r"(?m)^##\s+([०-९]+)\s*$", alt))
  for ci, cm in enumerate(c_ms):
    c_raw = cm.group(1).translate(_DEV_TO_ASCII)
    c = 10 if c_raw == "90" else int(c_raw)
    cend = c_ms[ci + 1].start() if ci + 1 < len(c_ms) else len(alt)
    c_txt = alt[cm.end():cend]
    # Split by ### N or ordinal दशकम् header
    d_ms = list(re.finditer(r"(?m)^###\s+([०-९]+)\s*$", c_txt))
    if len(d_ms) != 10:
      # Fallback: also match decade headers by ordinal word
      ord_pat = (
        r"(?m)^(?:###\s+([०-९]+)\s*$|"
        r"(?:([०-९]+)\.\s*)?(?:प्रथमशतके\s*–\s*)?"
        r"(प्रथम|द्वितीय|तृतीय|चतुर्थ|पञ्चम|पश्वम|षष्ठ|षष्ट|सप्तम|अष्टम|नवम|दशम)\s*दशकम्\b)"
      )
      ord_vals = {
        "प्रथम": 1, "द्वितीय": 2, "तृतीय": 3, "चतुर्थ": 4,
        "पञ्चम": 5, "पश्वम": 5, "षष्ठ": 6, "षष्ट": 6,
        "सप्तम": 7, "अष्टम": 8, "नवम": 9, "दशम": 10,
      }
      raw_ds = []
      for dm in re.finditer(ord_pat, c_txt):
        if dm.group(1):
          dn = int(dm.group(1).translate(_DEV_TO_ASCII))
        else:
          dn = ord_vals[dm.group(3)]
        if not raw_ds or dn > raw_ds[-1][0]:
          raw_ds.append((dn, dm.start(), dm.end()))
      dec_spans = [
        (dn, st, en, raw_ds[idx + 1][1] if idx + 1 < len(raw_ds) else len(c_txt))
        for idx, (dn, st, en) in enumerate(raw_ds)
      ]
    else:
      dec_spans = [
        (
          int(dm.group(1).translate(_DEV_TO_ASCII)),
          dm.start(),
          dm.end(),
          d_ms[idx + 1].start() if idx + 1 < len(d_ms) else len(c_txt),
        )
        for idx, dm in enumerate(d_ms)
      ]
    for d, _, d_start, d_end in dec_spans:
      d_txt = c_txt[d_start:d_end]
      v_ms = list(re.finditer(r"(?m)^([०-९]+)\.\s+", d_txt))
      for vi, vm in enumerate(v_ms):
        v = int(vm.group(1).translate(_DEV_TO_ASCII))
        vend = v_ms[vi + 1].start() if vi + 1 < len(v_ms) else len(d_txt)
        chunk = d_txt[vm.end():vend].strip()
        # Strip leading Tamil incipit line (e.g. `वलवे कुल किन्मुदलाय-`) and trailing decade summary after ॥ N ॥
        clines = [l.rstrip() for l in chunk.splitlines() if l.strip()]
        while clines and re.search(r"[-–—]{1,3}\s*$", clines[0]) and len(clines[0]) < 45 and "॥" not in clines[0]:
          clines.pop(0)
        # Keep up through first verse closing ॥ N ॥ (avoid trailing decade summary śloka on v11)
        trimmed: List[str] = []
        for l in clines:
          trimmed.append(l)
          if re.search(rf"॥\s*(?:{v}|[०-९]+)\s*॥?\s*$", l) and len(trimmed) >= 2:
            break
        chunk = "  \n".join(trimmed).strip()
        if chunk and len(chunk) > 25 and 1 <= d <= 10 and 1 <= v <= 13:
          out[(c, d, v)] = chunk
  return out


def parse_kalki() -> Tuple[Dict[Tuple[int, int, int], str], Dict[Tuple[int, int, int], str]]:
  """Parse Kalki Narasimhācārya's Sanskrit Sahasra-gāthā-ratnāvalī and Kannada commentary."""
  host_mula = _load_host_mula_openings()
  alt_sa = _parse_kalki_alt_shlokas()
  sa_out: Dict[Tuple[int, int, int], str] = dict(alt_sa)
  kn_out: Dict[Tuple[int, int, int], str] = {}

  for c in range(1, 11):
    for d in range(1, 11):
      fp = os.path.join(KALKI_ROOT, f"{c:02d}", f"{d:02d}.md")
      if not os.path.exists(fp):
        continue
      _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
      lines = body.splitlines()
      exp = 13 if (c == 2 and d == 7) else 11
      # Note: 06/01.md only contains verses 9..11 in the scanned source
      start_v = 9 if (c == 6 and d == 1) else 1
      v_nums = list(range(start_v, exp + 1))

      cands = []
      for li, l in enumerate(lines):
        s = l.strip()
        if not s or re.match(r"^(?:प्र|ता)[।॥!.\s-]", s) or re.match(r"^\([^)]*(?:गा|x-m|सगा)", s):
          continue
        joined = _norm_ta(" ".join(lines[li:li + 3]))[:28]
        if len(joined) >= 6:
          m_num = re.match(r"^\(\s*([०-९0-9]+)\s*\)", s)
          num_hint = int(m_num.group(1).translate(_DEV_TO_ASCII)) if m_num else None
          cands.append((li, joined, _trigrams(joined), num_hint))

      V = len(v_nums)
      C = len(cands)
      if C < V:
        continue

      NEG = -1e9
      dp = [[NEG] * C for _ in range(V)]
      par = [[-1] * C for _ in range(V)]

      def score_vc(v_num: int, cand) -> float:
        _, _, ctri, nhint = cand
        ktri = _trigrams(host_mula.get((c, d, v_num), "")[:20])
        sc = len(ktri & ctri) / max(1, len(ktri))
        if nhint == v_num:
          sc += 1.0
        elif nhint is not None and nhint != v_num:
          sc -= 0.5
        return sc

      for ci in range(C):
        dp[0][ci] = score_vc(v_nums[0], cands[ci])
      for vi in range(1, V):
        best_prev = NEG
        best_pi = -1
        for ci in range(vi, C):
          if dp[vi - 1][ci - 1] > best_prev:
            best_prev = dp[vi - 1][ci - 1]
            best_pi = ci - 1
          if best_pi != -1:
            dp[vi][ci] = best_prev + score_vc(v_nums[vi], cands[ci])
            par[vi][ci] = best_pi

      best_last = max(range(V - 1, C), key=lambda ci: dp[V - 1][ci])
      chosen = [0] * V
      cur = best_last
      for vi in range(V - 1, -1, -1):
        chosen[vi] = cur
        cur = par[vi][cur]

      for vi, ci in enumerate(chosen):
        v_num = v_nums[vi]
        start_li = cands[ci][0]
        end_li = cands[chosen[vi + 1]][0] if vi + 1 < V else len(lines)
        sa_shl, kn_comm = _split_kalki_verse_chunk(lines[start_li:end_li])
        if sa_shl and (c, d, v_num) not in sa_out:
          sa_out[(c, d, v_num)] = sa_shl
        if kn_comm:
          kn_out[(c, d, v_num)] = kn_comm

  return sa_out, kn_out


def _to_deva_norm(ta_str: str) -> str:
  from indic_transliteration import sanscript
  d = sanscript.transliterate(ta_str, sanscript.TAMIL, sanscript.DEVANAGARI)
  return re.sub(r"[^अ-हऴऱऩा-ौ्]+", "", d).replace("ऩ", "न").replace("ऱ", "र").replace("ऴ", "ल")


def parse_venkata_shesha() -> Tuple[
  Dict[Tuple[int, int, int], str],
  Dict[Tuple[int, int], str],
  Dict[Tuple[int, int], str],
]:
  """Parse proofread ``venkaTa-sheShaH/`` + ``sangati-maNi-mAlA.md`` + ``pratibimba-laharI-sangrahaH.md``.

  Returns ``(verses_pl, decade_sangati, decade_intro)``.
  """
  host_mula = _load_host_mula_openings()
  verses: Dict[Tuple[int, int, int], str] = {}
  sangati: Dict[Tuple[int, int], str] = {}
  intros: Dict[Tuple[int, int], str] = {}

  # 1. Preload Pratibimba-lahari-sangraha (1.1..1.10 v11, 3.1..3.7 v11)
  pls_fp = os.path.join(VS_ROOT, "pratibimba-laharI-sangrahaH.md")
  if os.path.exists(pls_fp):
    _, pls = _strip_frontmatter(open(pls_fp, encoding="utf-8").read())
    p_ms = list(re.finditer(r"(?m)^##\s+([०-९]+)\s*$", pls))
    for i, cm in enumerate(p_ms):
      c_num = int(cm.group(1).translate(_DEV_TO_ASCII))
      end = p_ms[i + 1].start() if i + 1 < len(p_ms) else len(pls)
      ct = pls[cm.end():end]
      ms = list(re.finditer(r"॥\s*([०-९]+)\s*$", ct, re.M))
      prev = 0
      for m in ms:
        d_num = int(m.group(1).translate(_DEV_TO_ASCII))
        chunk = ct[prev:m.end()].strip()
        if chunk:
          verses[(c_num, d_num, 11)] = chunk
        prev = m.end()

  # 2. Preload Sangati-manimala.md (1.1..3.7)
  smm_fp = os.path.join(VS_ROOT, "sangati-maNi-mAlA.md")
  if os.path.exists(smm_fp):
    _, smm = _strip_frontmatter(open(smm_fp, encoding="utf-8").read())
    c_ms = list(re.finditer(r"(?m)^##\s+([०-९]+)\s*$", smm))
    for i, cm in enumerate(c_ms):
      c_num = int(cm.group(1).translate(_DEV_TO_ASCII))
      if c_num == 0:
        continue
      end = c_ms[i + 1].start() if i + 1 < len(c_ms) else len(smm)
      ct = smm[cm.end():end]
      ms = list(re.finditer(r"॥\s*([०-९]+)\s*$", ct, re.M))
      prev = 0
      for m in ms:
        d_num = int(m.group(1).translate(_DEV_TO_ASCII))
        chunk = ct[prev:m.end()].strip()
        chunk = re.sub(r"^\(\s*[^)]+\s*\)\s*", "", chunk).strip()
        if chunk:
          sangati[(c_num, d_num)] = chunk
        prev = m.end()

  # 3. Parse all 100 decade files under venkaTa-sheShaH/{01..10}/
  for c in range(1, 11):
    cd = os.path.join(VS_ROOT, f"{c:02d}")
    if not os.path.isdir(cd):
      continue
    fns = sorted(f for f in os.listdir(cd) if f.endswith(".md") and f != "_index.md")
    for d, fn in enumerate(fns, 1):
      fp = os.path.join(cd, fn)
      _, body = _strip_frontmatter(open(fp, encoding="utf-8").read())
      lines = body.splitlines()
      exp = 13 if (c == 2 and d == 7) else 11

      # Collect Tamil verse chunks (excluding footer lines)
      ta_chunks = []
      i = 0
      while i < len(lines):
        s = lines[i].strip()
        ta_cnt = len(re.findall(r"[\u0B80-\u0BFF]", s))
        if ta_cnt >= 10 and not any(
          w in s
          for w in [
            "திருவாய்மொழி", "இத்திருவாய்மொழியில்", "இத் திருவாய்மொழியில்",
            "இருவாய்மொழி", "மஹாதேசிகஸ்வாமி", "பாவகை", "மொழிபெயர்ப்பாக",
          ]
        ):
          start = i
          buf = [s]
          i += 1
          while i < len(lines):
            ns = lines[i].strip()
            if not ns:
              if (
                i + 1 < len(lines)
                and len(re.findall(r"[\u0B80-\u0BFF]", lines[i + 1])) >= 8
                and "திருவாய்மொழி" not in lines[i + 1]
              ):
                i += 1
                continue
              break
            if len(re.findall(r"[\u0B80-\u0BFF]", ns)) >= 6:
              if any(w in ns for w in ["திருவாய்மொழி", "இத்திருவாய்மொழியில்", "इத் திருவாய்மொழியில்", "பாவகை"]):
                break
              buf.append(ns)
              i += 1
            else:
              break
          ta_chunks.append((start, i, _to_deva_norm(" ".join(buf))[:40]))
        else:
          i += 1

      if not ta_chunks:
        continue

      # Extract top-of-file संगति-मणि-माला and intro notes before first Tamil verse
      top_lines = lines[:ta_chunks[0][0]]
      top_clean = [
        l.rstrip()
        for l in top_lines
        if l.strip()
        and not re.match(r"^\[\[P\d+\]\]$", l.strip())
        and not re.match(r"^[*\s(\[॥]*सङ्गति", l.strip())
      ]
      if (c, d) not in sangati and top_clean:
        # Only take top block if it contains a Sanskrit śloka
        top_txt = "\n".join(top_clean).strip()
        if len(re.findall(r"[\u0900-\u097F]", top_txt)) >= 30 and "प्रतिपाद्य" not in top_txt:
          sangati[(c, d)] = top_txt

      # Align Tamil chunks to canonical verses 1..exp via monotonic DP
      if len(ta_chunks) >= exp:
        V, K = exp, len(ta_chunks)
        NEG = -1e9
        dp = [[NEG] * K for _ in range(V)]
        par = [[-1] * K for _ in range(V)]

        def sc(vi: int, ki: int) -> float:
          kt = _trigrams(host_mula.get((c, d, vi + 1), "")[:25])
          ct = _trigrams(ta_chunks[ki][2][:30])
          return len(kt & ct) / max(1, len(kt))

        for ki in range(K):
          dp[0][ki] = sc(0, ki)
        for vi in range(1, V):
          bp, bki = NEG, -1
          for ki in range(vi, K):
            if dp[vi - 1][ki - 1] > bp:
              bp, bki = dp[vi - 1][ki - 1], ki - 1
            if bki != -1:
              dp[vi][ki] = bp + sc(vi, ki)
              par[vi][ki] = bki
        cur = max(range(V - 1, K), key=lambda ki: dp[V - 1][ki])
        chosen = [0] * V
        for vi in range(V - 1, -1, -1):
          chosen[vi] = cur
          cur = par[vi][cur]
        matched = [(vi + 1, ta_chunks[ci][0], ta_chunks[ci][1]) for vi, ci in enumerate(chosen)]
      else:
        K, V = len(ta_chunks), exp
        NEG = -1e9
        dp = [[NEG] * V for _ in range(K)]
        par = [[-1] * V for _ in range(K)]

        def sc2(ki: int, vi: int) -> float:
          kt = _trigrams(host_mula.get((c, d, vi + 1), "")[:25])
          ct = _trigrams(ta_chunks[ki][2][:30])
          return len(kt & ct) / max(1, len(kt))

        for vi in range(V):
          dp[0][vi] = sc2(0, vi)
        for ki in range(1, K):
          bp, bvi = NEG, -1
          for vi in range(ki, V):
            if dp[ki - 1][vi - 1] > bp:
              bp, bvi = dp[ki - 1][vi - 1], vi - 1
            if bvi != -1:
              dp[ki][vi] = bp + sc2(ki, vi)
              par[ki][vi] = bvi
        cur = max(range(K - 1, V), key=lambda vi: dp[K - 1][vi])
        chosen = [0] * K
        for ki in range(K - 1, -1, -1):
          chosen[ki] = cur
          cur = par[ki][cur]
        matched = [(vi + 1, ta_chunks[ki][0], ta_chunks[ki][1]) for ki, vi in enumerate(chosen)]

      # Extract Sanskrit śloka for each matched verse
      for idx, (vnum, t_start, t_end) in enumerate(matched):
        next_t = matched[idx + 1][1] if idx + 1 < len(matched) else len(lines)
        seg = lines[t_end:next_t]
        out_lines: List[str] = []
        skip_mode = False
        for l in seg:
          s = l.strip()
          if not s:
            if out_lines and out_lines[-1] != "":
              out_lines.append("")
            continue
          if re.match(r"^\[\[P\d+\]\]$", s):
            continue
          if re.match(r"^[*\s(\[॥]*प्रतिबिम्ब[- ]*लहरी(?:[- ]*श्लोकः?)?[*\s)\]:॥]*$", s) and "वृत्त" not in s:
            skip_mode = False
            continue
          if (
            re.match(r"^[*\s(\[॥]*(?:तात्पर्य|सङ्गति|निगमनम्)", s)
            or re.match(r"^(?:॥\s*इति|॥\s*श्रीमते|प्रतिबिम्ब-?लहरी-?वृत्त|एतद्-?दशक|इत्य्?\s*अ?ब्रूत|इति\s|अथ\s+)", s)
            or "श्रीमद्-वेङ्कट-शेषार्य" in s
          ):
            skip_mode = True
            continue
          if any(w in s for w in ["திருவாய்மொழி", "இத்திருவாய்மொழியில்", "பாவகை", "மஹாதேசிக", "இத் திருவாய்மொழி"]):
            skip_mode = True
            continue
          if skip_mode:
            continue
          if re.search(r"[\u0900-\u097F]", s) or "??" in s:
            out_lines.append(l.rstrip())
        v_body = re.sub(r"\n{3,}", "\n\n", "\n".join(out_lines).strip())
        # Do not overwrite Pratibimba-lahari-sangraha v11 if file's v11 slot is empty
        if v_body and (c, d, vnum) not in verses:
          verses[(c, d, vnum)] = v_body

      # Extract decade intro metadata (प्रतिबिम्बलहरी-वृत्तम्, गुणविशेषः, etc.)
      # and trailing next-decade सङ्गति-मणि-माला (e.g. in Centum 6)
      intro_bits: List[str] = []
      for l in lines[:ta_chunks[0][0]] + lines[matched[-1][2]:]:
        s = l.strip()
        if "प्रतिबिम्ब-लहरी-वृत्त" in s or "प्रतिबिम्बलहरी-वृत्त" in s or "एतद्-दशक-प्रतिपाद्य" in s:
          intro_bits.append(s)
      if intro_bits:
        intros[(c, d)] = "  \n".join(dict.fromkeys(intro_bits))

      if d < 10 and (c, d + 1) not in sangati:
        tail_lines = lines[matched[-1][2]:]
        sm_idx = next((ti for ti, tl in enumerate(tail_lines) if "श्रीमद्-वेङ्कट-शेषार्य-महा-देशिकानुग्रहाद्" in tl or re.match(r"^[*\s(\[॥]*सङ्गति", tl.strip())), None)
        if sm_idx is not None:
          buf_sm = []
          for tl in tail_lines[sm_idx + 1:]:
            ts = tl.strip()
            if not ts:
              continue
            if any(w in ts for w in ["திருவாய்மொழி", "இத்திருவாய்மொழியில்", "பாவகை", "மஹாதேசிக", "ஸ்ரீவில்லூர்"]):
              break
            if re.search(r"[\u0900-\u097F]", ts) and "प्रतिबिम्ब" not in ts and "शतकम्" not in ts:
              buf_sm.append(tl.rstrip())
          if len(buf_sm) >= 2:
            sangati[(c, d + 1)] = "\n".join(buf_sm).strip()

  return verses, sangati, intros


def _update_pasuram_file(
  md_text: str,
  *,
  dp_id: Optional[str],
  missing_hart_text: Optional[str],
  missing_sahasragiti_text: Optional[str],
  fix_02_10_05: bool,
  vs_pl_text: Optional[str],
  sm_tr_text: Optional[str],
  sm_notes_text: Optional[str],
  kalki_sa_text: Optional[str],
  kalki_kn_text: Optional[str],
) -> str:
  fm, body = _strip_frontmatter(md_text)
  top_blocks = parse_details(body, require_summary=True)
  sarva = next((b for b in top_blocks if b.title.strip() == "सर्वाष् टीकाः"), None)
  if sarva is None:
    return md_text

  inner_blocks = parse_details(sarva.body, require_summary=True)
  new_inner_chunks: List[str] = []

  for ib in inner_blocks:
    t = ib.title.strip()
    raw = sarva.body[ib.start:ib.end].strip()

    # Preserve already-proofread single-verse Kalki block in 01/01/01 if present
    if re.match(r"^कल्कि-नरसिंहः\s*-\s*[०-९]+$", t):
      if kalki_sa_text is None:
        kalki_sa_text = ib.body.strip()
      continue

    # Migrate legacy single-verse Venkata-shesha block in 01/01/01 into अनुवादाः
    if re.match(r"^वेङ्कट-शेषः\s*-\s*[०-९]+$", t):
      if vs_pl_text is None:
        vs_pl_text = ib.body.strip()
      continue

    # Replace existing Satyamurthi Notes cleanly on re-runs
    if t == TITLE_SM_NOTES or t == TITLE_KALKI_KN:
      continue

    if t == TITLE_ANUVADA:
      sub_blocks = parse_details(ib.body, require_summary=True)
      kept_subs: List[str] = []
      has_hart = False
      has_sahasragiti = False
      for sb in sub_blocks:
        st = sb.title.strip()
        sraw = ib.body[sb.start:sb.end].strip()
        if st in (TITLE_SM_TR, TITLE_KALKI_SA, TITLE_VS_PL):
          continue
        if st.startswith("Hart"):
          has_hart = True
        if st == TITLE_SAHASRAGITI:
          if fix_02_10_05 and missing_sahasragiti_text:
            kept_subs.append(_build_details(TITLE_SAHASRAGITI, missing_sahasragiti_text))
            has_sahasragiti = True
            continue
          has_sahasragiti = True
        kept_subs.append(sraw)

      if not has_sahasragiti and missing_sahasragiti_text:
        kept_subs.insert(0, _build_details(TITLE_SAHASRAGITI, missing_sahasragiti_text))
      if not has_hart and missing_hart_text:
        hart_title = f"Hart - {dp_id}" if dp_id else "Hart"
        kept_subs.append(_build_details(hart_title, missing_hart_text))
      if vs_pl_text:
        kept_subs.append(_build_details(TITLE_VS_PL, vs_pl_text))
      if kalki_sa_text:
        kept_subs.append(_build_details(TITLE_KALKI_SA, kalki_sa_text))
      if sm_tr_text:
        kept_subs.append(_build_details(TITLE_SM_TR, sm_tr_text))

      new_inner_chunks.append(_build_details(TITLE_ANUVADA, "\n\n".join(kept_subs)))
      continue

    new_inner_chunks.append(raw)

  if kalki_kn_text:
    new_inner_chunks.append(_build_details(TITLE_KALKI_KN, kalki_kn_text))
  if sm_notes_text:
    new_inner_chunks.append(_build_details(TITLE_SM_NOTES, sm_notes_text))

  new_sarva = _build_details("सर्वाष् टीकाः", "\n\n".join(new_inner_chunks))
  new_body = body[:sarva.start] + new_sarva + body[sarva.end:]
  new_body = re.sub(r"\n{3,}", "\n\n", new_body).strip() + "\n"
  return (fm + "\n\n" if fm else "") + new_body.lstrip("\n")


def _update_decade_index(
  md_text: str,
  *,
  dtr_text: Optional[str],
  sm_intro_text: Optional[str],
  vs_sangati_text: Optional[str],
  vs_intro_text: Optional[str],
) -> str:
  if not any([dtr_text, sm_intro_text, vs_sangati_text, vs_intro_text]):
    return md_text
  fm, body = _strip_frontmatter(md_text)
  top_blocks = parse_details(body, require_summary=True)
  sarva = next((b for b in top_blocks if b.title.strip() == "सर्वाष् टीकाः"), None)
  if sarva is None:
    return md_text

  inner = parse_details(sarva.body, require_summary=True)
  kept: List[str] = []
  inserted_dtr = False
  for ib in inner:
    t = ib.title.strip()
    if t in (TITLE_DTR, TITLE_SM_INTRO, TITLE_VS_SANGATI, TITLE_VS_INTRO):
      continue
    if t == "सङ्गतिमणिमाला" and vs_sangati_text:
      continue
    if t == "वेङ्कट-शेषः" and vs_intro_text:
      continue
    if dtr_text and not inserted_dtr and t == "वादिकेसरि-जीयर् - द्रमिडोपनिषत्-सङ्गतिः":
      kept.append(_build_details(TITLE_DTR, dtr_text))
      inserted_dtr = True
    kept.append(sarva.body[ib.start:ib.end].strip())
  if vs_intro_text:
    kept.insert(0, _build_details(TITLE_VS_INTRO, vs_intro_text))
  if vs_sangati_text:
    kept.insert(0, _build_details(TITLE_VS_SANGATI, vs_sangati_text))
  if dtr_text and not inserted_dtr:
    kept.insert(0, _build_details(TITLE_DTR, dtr_text))
  if sm_intro_text:
    kept.append(_build_details(TITLE_SM_INTRO, sm_intro_text))

  new_sarva = _build_details("सर्वाष् टीकाः", "\n\n".join(kept))
  new_body = body[:sarva.start] + new_sarva + body[sarva.end:]
  return (fm + "\n\n" if fm else "") + new_body.lstrip("\n")


def _update_centum_index(md_text: str, centum_dtr_list: List[str]) -> str:
  if not centum_dtr_list:
    return md_text
  fm, body = _strip_frontmatter(md_text)
  title = f"{TITLE_DTR} (शतक-सङ्ग्रहः)"
  top = parse_details(body, require_summary=True)
  kept = [body[b.start:b.end].strip() for b in top if b.title.strip() != title]
  kept.insert(0, _build_details(title, "\n\n".join(centum_dtr_list)))
  return (fm + "\n\n" if fm else "") + "\n\n".join(kept) + "\n"


def run(*, dry_run: bool = False):
  hart_map = parse_missing_hart()
  sm_tr, sm_notes, sm_intros = parse_satyamurti()
  dtr_decades, dtr_centums, _ = parse_dtr()
  kalki_sa, kalki_kn = parse_kalki()
  vs_pl, vs_sangati, vs_intros = parse_venkata_shesha()

  print("=== EXTRAS PARSER COVERAGE REPORT ===")
  print(f"  Hart parsed total:        {len(hart_map)}")
  print(f"  Missing Sahasragīti fix:  {len(_MISSING_SAHASRAGITI)} verses (incl. 02/10/05 shift)")
  print(f"  Satyamurthi Ayyangar:     intros={len(sm_intros)}/100, tr={len(sm_tr)}/1102, notes={len(sm_notes)}")
  print(f"  Dramiḍopaniṣat-tātparya:  decades={len(dtr_decades)}/100, centums={len(dtr_centums)}/10")
  print(f"  Kalki Narasiṃhācārya:     sa={len(kalki_sa)}/1102, kn={len(kalki_kn)}/1102")
  print(f"  Veṅkaṭa Śeṣa (PBL):       verses={len(vs_pl)}/1102, sangati={len(vs_sangati)}/100, intros={len(vs_intros)}/100")

  if dry_run:
    return

  upd_centums = 0
  upd_decades = 0
  upd_verses = 0
  tag_errors = 0

  for c in range(1, 11):
    c_idx = os.path.join(SARVA_ROOT, f"{c:02d}", "_index.md")
    if os.path.exists(c_idx) and c in dtr_centums:
      orig = open(c_idx, encoding="utf-8").read()
      new_md = _update_centum_index(orig, dtr_centums[c])
      if new_md.count("<details") != new_md.count("</details>"):
        tag_errors += 1
      elif new_md != orig:
        open(c_idx, "w", encoding="utf-8").write(new_md)
        upd_centums += 1

    for d in range(1, 11):
      dd = os.path.join(SARVA_ROOT, f"{c:02d}", f"{d:02d}")
      if not os.path.isdir(dd):
        continue
      d_idx = os.path.join(dd, "_index.md")
      if os.path.exists(d_idx):
        orig = open(d_idx, encoding="utf-8").read()
        new_md = _update_decade_index(
          orig,
          dtr_text=dtr_decades.get((c, d)),
          sm_intro_text=sm_intros.get((c, d)),
          vs_sangati_text=vs_sangati.get((c, d)),
          vs_intro_text=vs_intros.get((c, d)),
        )
        if new_md.count("<details") != new_md.count("</details>"):
          tag_errors += 1
          print("TAG ERR:", d_idx)
        elif new_md != orig:
          open(d_idx, "w", encoding="utf-8").write(new_md)
          upd_decades += 1

      for fn in sorted(os.listdir(dd)):
        if not re.match(r"^\d{2}_.*\.md$", fn):
          continue
        v = int(fn[:2])
        fp = os.path.join(dd, fn)
        orig = open(fp, encoding="utf-8").read()
        m_dp = re.search(r"विश्वास-प्रस्तुतिः\s*-\s*(DP_[०-९]+)", orig)
        dp_id = m_dp.group(1) if m_dp else None
        key = (c, d, v)
        new_md = _update_pasuram_file(
          orig,
          dp_id=dp_id,
          missing_hart_text=hart_map.get(dp_id) if dp_id else None,
          missing_sahasragiti_text=_MISSING_SAHASRAGITI.get(key),
          fix_02_10_05=(key == (2, 10, 5)),
          vs_pl_text=vs_pl.get(key),
          sm_tr_text=sm_tr.get(key),
          sm_notes_text=sm_notes.get(key),
          kalki_sa_text=kalki_sa.get(key),
          kalki_kn_text=kalki_kn.get(key),
        )
        if new_md.count("<details") != new_md.count("</details>"):
          tag_errors += 1
          print("TAG ERR:", fp)
        elif new_md != orig:
          open(fp, "w", encoding="utf-8").write(new_md)
          upd_verses += 1

  print(
    f"=== EXTRAS INTERLEAVE COMPLETE: centums={upd_centums}, "
    f"decades={upd_decades}, verses={upd_verses}, tag_errors={tag_errors} ==="
  )


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--dry-run", action="store_true")
  args = ap.parse_args()
  run(dry_run=args.dry_run)


if __name__ == "__main__":
  main()
