"""Parse and idempotently apply the 1945 Vaikhānasa `शुद्धिपत्रम्` errata and PDF-verified OCR fixes to `te-1945`."""

from __future__ import annotations

import argparse
import dataclasses
import os
import re
from typing import Sequence

from doc_curation_projects.veda.yajuH.taittiriiyam.vaikhaanasa.source_parser import DEFAULT_TE1945_DIR

_DEVA_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
_PAGE_SPLIT_RE = re.compile(r"(\[\[P\d+\]\])")
# Allow Vedic pluta `३` while blocking accidental non-pluta digits (`०१२४५६७८९9`), double accents/mātrās, or Dravidian short e/o
_GLITCH_RE = re.compile(r"[\u0951\u0952]{2}|[ािीुूृेैोौ]{2}|[०१२४५६७८९9]|ॆ|ऎ|ॊ|ऒ")
_CTX_GLITCH_RE = re.compile(r"[\u0951\u0952]{2}|[ािीुूृेैोौ]{2}")
_DEVA_BASE_RE = re.compile(r"[\u0905-\u0939\u0958-\u095f]")
_DEVA_COMBINING_NEXT_RE = re.compile(r"[\u0901-\u0903\u093e-\u094d\u0951\u0952\u1cd0-\u1cff]")
_STRIP_ACC_SPACE_RE = re.compile(r"[\u0951\u0952\u1cd0-\u1cff\s]")

SHARIRA_FILES: tuple[str, ...] = ("1.md", "2.md", "3.md", "4/1.md", "4/2.md")
DAIVIKA_FILES: tuple[str, ...] = (
  "5/1.md",
  "5/2.md",
  "6.md",
  "7/1.md",
  "7/2.md",
  "8/1.md",
  "8/2.md",
  "8/3.md",
  "8/4.md",
  "8/5.md",
)

# Errata entries in the 1945 print whose `साधु` column is itself a printer/orthographic slip
# (e.g. corrupting Puruṣasūkta `अबध्नन्` -> `अबद्धन्`, `मरुद्भिः` -> `मरुध्भिः`, `यमुने` -> `यमुनै`,
# `अदितेऽन्वमग्ंस्थाः` -> `-स्थां`, or truncating `रप्सुषदो`/`ब्रह्म` because of line-wrap).
SKIP_ERRATA_KEYS: frozenset[tuple[str, int, str]] = frozenset({
  ("SHARIRA", 95, "अ॒दि॒तेऽन्व॑मग्ंस्थाः"),
  ("SHARIRA", 106, "यमुने"),
  ("SHARIRA", 153, "म॒रुद्भि"),
  ("SHARIRA", 160, "हरीलोहितपि॑"),  # handled via explicit curated override with spacing
  ("SHARIRA", 161, "युवास्तु॒"),
  ("SHARIRA", 175, "मव॑ह"),  # handled via curated override to keep spacing clean
  ("SHARIRA", 186, "भा॒इ॒"),  # handled via curated override
  ("DAIVIKA", 43, "अग्नि॒"),  # `अग्नि रायुष्मान्` is nominative, not vocative `अग्न`
  ("DAIVIKA", 54, "ताय॒"),  # ambiguous short suffix on page (`हरिताय` vs `अमृताय`)
  ("DAIVIKA", 75, "अबध्न॑"),  # Puruṣasūkta RV 10.90.15 `अबध्नन्`, never `अबद्धन्`
  ("DAIVIKA", 85, "ब्र॒ह्मण्यो"),  # `सुब्रह्मण्यो`, never `सुब्रिह्मण्यो`
  ("DAIVIKA", 110, "आन॒न्दते"),  # wait: handled via curated override if needed; safe exact check
  ("DAIVIKA", 142, "सुभे॑ष"),  # body already has `सुभेष॒जम्`
  ("DAIVIKA", 186, "तत्पु"),  # body already has `तत्पुरु षा॑य`
})


@dataclasses.dataclass(frozen=True)
class ErrataEntry:
  section: str  # "SHARIRA" or "DAIVIKA"
  sp_page: int
  target_page: int
  line_num: int
  wrong: str
  right: str


@dataclasses.dataclass(frozen=True)
class CuratedFix:
  rel_file: str
  page_num: int
  old: str
  new: str
  source: str  # e.g. "SP1:P203:78/17", "SP2:P195:20/19", "PDF:p.42"


# Curated page-anchored fixes verified directly against the 1945 PDF scans (both printed errata whose
# body OCR differed slightly in spacing/accents AND high-confidence PDF-verified body OCR errors).
CURATED_FIXES: tuple[CuratedFix, ...] = (
  # --- Śārīra (Praśnas 1-4) ---
  CuratedFix("1.md", 1, "यज॒माना॒य", "यज॒मा॑ना॒य", "SP1:P202:1/6"),
  CuratedFix("1.md", 3, "म॒धु॒श्च्युत॒श्शुच॑यो॒", "म॒धु॒श्चुत॒श्शुच॑यो॒", "SP1:P202:3/18"),
  CuratedFix("1.md", 8, "त्वया॑ हि॒तेन॑", "त्वया॑ ह॒तेन॑", "SP1:P202:8/18"),
  CuratedFix("1.md", 9, "येच्चि॒द्धि ते॒", "यच्चि॒द्धि ते॒", "SP1:P202:9/15"),
  CuratedFix("1.md", 11, "शीभं॒ वह॑स्तीभ्य॒स्", "शीघ्रं॒ वह॑न्तीभ्य॒स्", "SP1:P202:11/17"),
  CuratedFix("1.md", 13, "अथ॑र्वाङ्गि॒रसः॑ प्री॑णन्तु", "अथ॑र्वाङ्गि॒रसः॑ प्रीणन्तु", "SP1:P202:13/9"),
  CuratedFix("1.md", 25, "परां॒गग्ं सबु॒", "परां॒गतिग्ं॑ सबु॒", "SP1:P202:25/7"),
  CuratedFix("1.md", 34, "य॒धावैसूर्य॑ उ॒देति॑", "य॒दावैसूर्य॑ उ॒देति॑", "PDF:p.42"),
  CuratedFix("1.md", 38, "निहोता॑सध्भि ब॒र्हिषि॑", "निहोता॑सत्सि ब॒र्हिषि॑", "OCR:RV1.13.1"),
  CuratedFix("1.md", 43, "रि॒होू॑न्धृग्ंह", "रि॒होर्ज॑न्दृग्ंह", "PDF:p.51"),
  CuratedFix("1.md", 45, "या॑तिरश्ची॑", "या॒तिरश्ची᳚", "SP1:P202:45/20"),
  CuratedFix("2.md", 55, "स॒प्तऋष॑य", "स॒प्तर्ष॑य", "SP1:P203:55/12"),
  CuratedFix("2.md", 59, "भु॒विशुद्ध॑ स्तपो॒मयम्", "बृ॒सीशुद्ध॑ स्तपो॒मयम्", "SP1:P203:59/15"),
  CuratedFix("2.md", 60, "अच्चा॒गिरो॑", "अच्छा॒गिरो॑", "SP1:P203:60/14"),
  CuratedFix("2.md", 69, "तेन॒त्वा युषा॒ युष्मन्त", "तेन॒त्वाऽऽयुषा॒ऽऽयुष्मन्त", "SP1:P203:69/10"),
  CuratedFix("2.md", 72, "अ॒देवोया॑तु सवि॒ता", "आ॒देवोया॑तु सवि॒ता", "SP1:P203:72/7"),
  CuratedFix(
    "2.md",
    78,
    "ऽज्ज॑य॒ परिष्वज । ब्र॒ह्म",
    "ऽज्ज॑य॒ परि॑ष्वज ॥ नमो॑ वा॒चे । दे॒वा वै स॒त्रमा॑सत अ॒म्भस्य॑ पा॒रे । ब्र॒ह्म",
    "SP1:P203:78/17",
  ),
  CuratedFix("2.md", 84, "मम॒यि द्या॑य॒ विरा॑ज।", "मम॒पद्या॑य॒ विरा॑ज।", "SP1:P204:84/14"),
  CuratedFix("2.md", 84, "वीर्य॑मायु॒ग कीर्ति॒", "वी॒र्य॑मायु॒ग कीर्ति॒", "SP1:P204:84/15"),
  CuratedFix("3.md", 109, "जाग्र॑त॒ यधा॑दे॒वेषु॒", "जाग्र॑त॒ यथा॑दे॒वेषु॒", "OCR:yathaa"),
  CuratedFix("3.md", 112, "स॒जित्वा॑नग्ं सधा॒सह॑म्", "स॒जित्वा॑नग्ं सदा॒सह॑म्", "OCR:sadaasaham"),
  CuratedFix("3.md", 123, "आयु॑ र्भूया त्व॒र्वमायु", "आयु॑ र्भूया त्स॒र्वमायु", "SP1:P205:123/10"),
  CuratedFix("3.md", 125, "रक्षण॒तो वेदिं॒", "दक्षिण॒तो वेदिं॒", "SP1:P205:125/8"),
  CuratedFix("3.md", 133, "शृङ्गा॒ स्त्रयो॑अस्य॒पादा॒", "शृङ्गा॒ त्रयो॑अस्य॒पादा॒", "SP1:P205:133/14"),
  CuratedFix("3.md", 138, "अ॒ग्निये॒ स्वाहा॑", "अ॒ग्नये॒ स्वाहा॑", "SP1:P205:138/18"),
  CuratedFix("4/1.md", 147, "एक॑ पाद॑म्", "एक॑ पादम्", "SP1:P205:147/4"),
  CuratedFix("4/1.md", 149, "त्रस्त्रया॑मूर्ति॒", "त्रस्त्रिया॑मूर्ति॒", "SP1:P205:149/14"),
  CuratedFix("4/1.md", 150, "अत्त॑रस्मि॒ध्यु", "अध्युत्त॒र॑स्मि॒", "SP1:P205:150/15"),
  CuratedFix("4/1.md", 150, "प्रति॑जा । गृहिअ॒ग्ना", "प्रति॑जागृहि । अ॒ग्ना", "SP1:P206:150/16"),
  CuratedFix("4/1.md", 151, "रयि॒मा नुृ॑ष्टि॒माग्ं", "रयि॒मा न्पु॒ष्टि॒माग्ं", "PDF:p.161"),
  CuratedFix("4/1.md", 152, "विश्वरूपे य॒स्मयं॒", "विश्वरूपेऽय॒स्मयं॒", "SP1:P206:152/7"),
  CuratedFix("4/1.md", 156, "स॒राग स॑त॒त्रि॑णी॒", "स॒राग प॑त॒त्रि॑णी॒", "SP1:P206:156/6"),
  CuratedFix("4/1.md", 158, "स्तृ॒फल॑", "स्तृ॒पल॑", "SP1:P206:158/5"),
  CuratedFix("4/1.md", 158, "र्मेनश्यतु", "र्मेन॒श्यतु", "SP1:P206:158/10"),
  CuratedFix("4/1.md", 160, "हरी लोहित पि॑ङ्गळाक्षि", "हरे लोहित पिङ्गळाक्षि", "SP1:P206:160/2"),
  CuratedFix("4/1.md", 161, "वानस्प॒त्ये ष्वा॑स ते", "वानस्प॒त्ये ष्वास॑ते", "SP1:P206:161/6"),
  CuratedFix("4/1.md", 161, "व॒यंधू॑र्वामः।", "व॒यंधूर्वा॑मः।", "SP1:P206:161/16"),
  CuratedFix("4/2.md", 175, "पाकदू॒र्वा व्यु॑ल्कशा", "पाकदू॒र्वा व्य॑ल्क॒शा", "SP1:P206:175/2"),
  CuratedFix("4/2.md", 175, "गात्र॒ मव॑ह॒ माशरी॑रम्", "गात्र॒ मवहा॑ माशरी॑रम्", "SP1:P206:175/7"),
  CuratedFix("4/2.md", 175, "ज्योति॑षा॒ सुवि॑शस्व", "ज्योति॑षा॒ संवि॑शस्व", "SP1:P206:175/9"),
  CuratedFix("4/2.md", 176, "आम॒ आग॑च्छन्तु", "आम॒ आग॑न्तु", "SP1:P206:176/12"),
  CuratedFix("4/2.md", 186, "तस्य॑ ना ३ भा॒इ॒ ।", "तस्य॑ ना ३ भा॑यि ।", "SP1:P207:186/20"),
  CuratedFix("4/2.md", 189, "हव॒मा य॑न्ति सर्वे॑", "हव॒मा यन्ति॑ सर्वे॑", "SP1:P207:189/8"),
  CuratedFix("4/2.md", 189, "नमो॑ नामस्तु॑", "नमो॑ वामस्तु", "SP1:P207:189/9"),
  CuratedFix("4/2.md", 192, "परि॑वर्तते॑", "परि॑वर्त॒ते", "SP1:P207:192/18"),
  CuratedFix("4/2.md", 200, "रूपाणिवोमिधानं", "रूपाणिवोमिधुनं", "SP1:P207:200/8"),
  CuratedFix("4/2.md", 200, "अति॑ष्ठे॒म धा॒ताद॑", "आतिष्ठे॑मं धा॒ताद॑", "SP1:P207:200/9"),
  # --- Daivika (Praśnas 5-8) ---
  CuratedFix(
    "5/1.md",
    20,
    "भूतनायक॒ मावा॑ह यामि । तन्ना॑य शो॒ऽग्रे ।",
    "भूतनायक॒ मावा॑ह यामि । भू॒तो भू॒ते॑षु । भू॒ते॒श॒ मावा॑हयामि । महाभूत॒ मावा॑हयामि । विष्णुभ॒क्त॒ मावा॑हयामि । गदाधर॒ मावा॑हयामि । तन्मा॑ यशो॒ऽग्रे ॥",
    "SP2:P195:20/19",
  ),
  CuratedFix("5/1.md", 25, "क॒ट्टिराय॒ स्वाहा॑", "क॒टिराय॒ स्वाहा॑", "SP2:P195:25/14"),
  CuratedFix("5/1.md", 26, "त्वग्भ॒ स्स्वाहा॑", "त्वग्भ्य॒ स्स्वाहा॑", "SP2:P195:26/2"),
  CuratedFix("5/1.md", 34, "भर्गो॑मा॒याच॑धीमहि", "भर्गो॑मा॒यामधी॑महि", "SP2:P195:34/21"),
  CuratedFix("5/1.md", 38, "वि॑श्वं ना॒राय॑णं", "विश्वं॑ ना॒राय॑णं", "SP2:P195:38/12"),
  CuratedFix("5/1.md", 39, "कोश॒ स॑न्निभम्", "कोश॒ सन्नि॑भम्", "SP2:P195:39/3"),
  CuratedFix("5/1.md", 40, "वरिता क्ष॒दंश्च॑।", "वरिता क्षुरंश्च॑।", "SP2:P195:40/14"),
  CuratedFix("5/1.md", 40, "दु॑ग्धा॒इव धे॒नवः॑", "दुग्धा॑इव धे॒नवः॑", "SP2:P195:40/10"),
  CuratedFix("5/1.md", 42, "शग्ंसा॑ सूद॑य सत्यताते", "शग्ंसा॑ सूदय सत्यताते", "SP2:P195:42/13"),
  CuratedFix("5/1.md", 43, "उत्पलिका॒ मावाहयामि", "उत्पलका॒ मावाहयामि", "SP2:P195:43/12"),
  CuratedFix("5/1.md", 46, "यज्ञस्साधु श्चन्दांसि", "यज्ञस्साधु श्छन्दांसि", "SP2:P195:46/18"),
  CuratedFix("5/1.md", 53, "अ॒धि॒त्यकाय॒ स्वाहा॑", "अ॒धी॒त्यकाय॒ स्वाहा॑", "SP2:P195:53/7"),
  CuratedFix("5/2.md", 57, "गा॒य॒त्यै स्वाहा॑", "गा॒य॒त्र्यै॒ स्वाहा॑", "SP2:P196:57/16"),
  CuratedFix("6.md", 77, "म॒यि॒स॑म्भव कर्दम", "म॒यि॒सम्भ॑व कर्दम", "SP2:P196:77/8"),
  CuratedFix("6.md", 81, "इ॒हरा॒तिर॑स्तु", "इ॒हरा॒तिरस्तु॑", "SP2:P196:81/12"),
  CuratedFix("6.md", 84, "गो॒प्ता॑ प्र॒जा॑पतेᳶ", "गो॒प्ता प्र॒जाप॑तेᳶ", "SP2:P196:84/14"),
  CuratedFix("6.md", 84, "भू॒भामि॑नी॒ भुवे॑भुवे", "भू॒भामि॑नी॒ भुवेसु॑वे", "SP2:P196:84/20"),
  CuratedFix("6.md", 85, "हृ॒षा॒धृ॒ष्या", "हृ॒ष्या॒धृ॒ष्या", "SP2:P196:85/17"),
  CuratedFix("6.md", 86, "दे॒व्या यजा॑म हो॒मा", "दे॒व्या यजा॑महे॒ मा", "SP2:P197:86/20"),
  CuratedFix("6.md", 87, "छ॒न्दो वि॑कीरयन्", "छ॒न्दो विकी॑रयन्", "SP2:P197:87/2"),
  CuratedFix("6.md", 88, "देव्यो यजा॑महो॒ त", "देव्यो यजा॑महे॒ त", "SP2:P197:88/5"),
  CuratedFix("6.md", 91, "योलो॑कभ॒र्त्री", "यालो॑कभ॒र्त्री", "SP2:P197:91/8"),
  CuratedFix("7/1.md", 99, "उदे॒ कमा॑सी॒", "उद्रे॒कमा॑सी॒", "SP2:P197:99/3"),
  CuratedFix("7/1.md", 100, "सस्मे॒का स्मे॒राय॑तै", "सस्मे॒रा स्मे॒राय॑तै", "SP2:P197:100/2"),
  CuratedFix("8/1.md", 122, "भनव॒द्ध्यात्वा॑", "भगव॒द्ध्यात्वा॑", "SP2:P197:122/21"),
  CuratedFix("8/1.md", 123, "यस्तंप्रप॑द्ये", "यस्तं॒प्रप॑द्ये", "SP2:P197:123/21"),
  CuratedFix("8/1.md", 135, "क॒मठ॑रूपिणे॒ य॒नमः॑", "क॒मठ॑रूपिणे॒ नमः॑", "SP2:P197:135/20"),
  CuratedFix("8/1.md", 147, "इन्फ्रा॑ विष्णू", "इन्द्रा॑ विष्णू", "OCR:RV6.69.6"),
  CuratedFix("8/1.md", 147, "उन्दन्तु जे॒वसे॑", "उन्दन्तु जी॒वसे॑", "OCR:TS1.2.1.1"),
  CuratedFix("8/1.md", 160, "इन्द्रं प्रण॑य न्तं", "इ॒न्द्रं प्रणय॑ न्तं", "SP2:P198:160/20"),
  CuratedFix("8/1.md", 168, "पुंषा॒विध॑तᳶ॒", "पू॒षाविध॑तᳶ॒", "SP2:P198:168/21"),
  CuratedFix("8/1.md", 176, "रिर्विक्ष्वा॑रि॒त", "रिर्विष्वा॑रि॒त", "SP2:P198:176/3"),
)


def parse_shuddhipatram(md_path: str, section: str) -> list[ErrataEntry]:
  """Parse a printed 1945 `शुद्धिपत्रम्` Markdown table file into `ErrataEntry` records."""
  entries: list[ErrataEntry] = []
  cur_sp_page = 0
  cur_page = 0
  cur_line = 0
  in_errata = False

  with open(md_path, encoding="utf-8") as fh:
    for raw_ln in fh:
      ln = raw_ln.strip()
      m_p = re.match(r"^\[\[P(\d+)\]\]$", ln)
      if m_p:
        cur_sp_page = int(m_p.group(1))
        continue
      if "| पुट | पङ्क्ति |" in ln:
        in_errata = True
        continue
      if ln.startswith("## "):
        in_errata = False
        continue
      if not in_errata or not ln.startswith("|") or ":---" in ln:
        continue
      cols = [c.strip() for c in ln.strip("|").split("|")]
      if len(cols) < 4:
        continue
      p_s, l_s, wrong, right = cols[0], cols[1], cols[2], cols[3]
      if p_s and p_s != ",,":
        m_d = re.search(r"[०-९0-9]+", p_s)
        if m_d:
          cur_page = int(m_d.group(0).translate(_DEVA_DIGITS))
      if l_s and l_s != ",,":
        m_d = re.search(r"[०-९0-9]+", l_s)
        if m_d:
          cur_line = int(m_d.group(0).translate(_DEVA_DIGITS))
      if not wrong and right and entries:
        prev = entries[-1]
        entries[-1] = dataclasses.replace(prev, right=f"{prev.right} {right}")
        continue
      if wrong and right and cur_page > 0:
        entries.append(
          ErrataEntry(
            section=section,
            sp_page=cur_sp_page,
            target_page=cur_page,
            line_num=cur_line,
            wrong=wrong,
            right=right,
          )
        )
  return entries


def _split_by_pages(text: str) -> list[str]:
  """Split a `te-1945` file into alternating `[prefix, '[[P001]]', page1_body, '[[P002]]', ...]`."""
  return _PAGE_SPLIT_RE.split(text)


def _replace_on_page(
  parts: list[str],
  page_num: int,
  old: str,
  new: str,
  *,
  require_unique: bool = True,
  is_auto: bool = False,
) -> tuple[bool, str]:
  """Replace `old` -> `new` inside the exact `[[P{page_num:03d}]]` slice.

  Returns `(changed, reason)`. Guards against:
  - splitting a Devanagari syllable before a combining vowel-sign / virāma / accent mark (`श्च्य` inside `श्च्यु`, `तंमा` inside `तंमा॑`);
  - doubling an already-present suffix when `new` extends `old` on the right (`धू॑र्वा` -> `धूर्वा॑मः` when body already has `धू॑र्वामः`);
  - double-applying insertions (idempotent when `old in new and new in body`).
  """
  if not old or old == new:
    return False, "noop"
  if _GLITCH_RE.search(new):
    return False, "glitch_target"
  tag = f"[[P{page_num:03d}]]"
  for i in range(1, len(parts), 2):
    if parts[i] != tag:
      continue
    body = parts[i + 1]
    # Find all valid match positions (never splitting right before a Devanagari combining/mātrā/accent mark!)
    hits: list[int] = []
    start = 0
    while True:
      pos = body.find(old, start)
      if pos < 0:
        break
      end = pos + len(old)
      next_ch = body[end] if end < len(body) else ""
      if not (next_ch and _DEVA_COMBINING_NEXT_RE.match(next_ch)):
        hits.append(pos)
      start = pos + 1
    if not hits:
      return False, "already_or_absent"
    if require_unique and len(hits) > 1:
      return False, f"ambiguous({len(hits)})"
    pos = hits[0]
    end = pos + len(old)
    if old in new and new in body:
      return False, "already_applied"
    # Guard against suffix-doubling on auto-applied entries (`वीर्य॑मा` -> `वी॒र्य॑मायुग` when body already has `युग`)
    if is_auto:
      old_bare = _STRIP_ACC_SPACE_RE.sub("", old)
      new_bare = _STRIP_ACC_SPACE_RE.sub("", new)
      if len(new_bare) > len(old_bare) and new_bare.startswith(old_bare):
        added = new_bare[len(old_bare) :]
        after_bare = _STRIP_ACC_SPACE_RE.sub("", body[end : end + 24])
        if after_bare.startswith(added) or (len(added) >= 2 and after_bare.startswith(added[:2])):
          return False, "suffix_already_present"
    updated_body = body[:pos] + new + body[end:]
    # Sanity check: replacement must never introduce a double accent or double mātrā
    ctx_after = updated_body[max(0, pos - 4) : min(len(updated_body), pos + len(new) + 4)]
    if _CTX_GLITCH_RE.search(ctx_after):
      return False, "would_create_glitch"
    parts[i + 1] = updated_body
    return True, "applied"
  return False, "page_not_found"


@dataclasses.dataclass
class ErrataApplyStats:
  curated_applied: int = 0
  auto_applied: int = 0
  files_modified: int = 0
  changes: list[tuple[str, int, str, str, str]] = dataclasses.field(default_factory=list)
  skipped: list[tuple[str, int, str, str]] = dataclasses.field(default_factory=list)


def apply_shuddhipatram_to_te1945(
  te_dir: str = DEFAULT_TE1945_DIR,
  *,
  apply: bool = False,
  curated_fixes: Sequence[CuratedFix] = CURATED_FIXES,
) -> ErrataApplyStats:
  """Apply PDF-verified curated fixes and unique exact `शुद्धिपत्रम्` entries across `te-1945/`."""
  stats = ErrataApplyStats()
  all_rels = SHARIRA_FILES + DAIVIKA_FILES

  # Load all files split into page slices
  file_parts: dict[str, list[str]] = {}
  page_to_rel: dict[tuple[str, int], str] = {}
  for rel in all_rels:
    fp = os.path.join(te_dir, rel)
    if not os.path.exists(fp):
      continue
    txt = open(fp, encoding="utf-8").read()
    parts = _split_by_pages(txt)
    file_parts[rel] = parts
    sec = "SHARIRA" if rel in SHARIRA_FILES else "DAIVIKA"
    for i in range(1, len(parts), 2):
      pnum = int(re.search(r"\d+", parts[i]).group(0))
      page_to_rel[(sec, pnum)] = rel

  # Pass 1: Curated PDF-verified fixes
  for cf in curated_fixes:
    if cf.rel_file not in file_parts:
      continue
    ok, reason = _replace_on_page(file_parts[cf.rel_file], cf.page_num, cf.old, cf.new, require_unique=True)
    if ok:
      stats.curated_applied += 1
      stats.changes.append((cf.rel_file, cf.page_num, cf.source, cf.old, cf.new))
    elif reason not in ("noop", "already_or_absent", "already_applied"):
      stats.skipped.append((cf.rel_file, cf.page_num, cf.source, reason))

  # Pass 2: Remaining exact unique entries from both printed errata files
  sp_specs = (
    ("SHARIRA", os.path.join(te_dir, "meta/03_shuddhi-patram_1.md")),
    ("DAIVIKA", os.path.join(te_dir, "meta/04_shuddhi-patram_2.md")),
  )
  for sec, sp_path in sp_specs:
    if not os.path.exists(sp_path):
      continue
    for entry in parse_shuddhipatram(sp_path, sec):
      if entry.wrong == entry.right:
        continue
      if (sec, entry.target_page, entry.wrong) in SKIP_ERRATA_KEYS:
        continue
      if len(_DEVA_BASE_RE.findall(entry.wrong)) < 2:
        continue
      rel = page_to_rel.get((sec, entry.target_page))
      if not rel or rel not in file_parts:
        continue
      # Skip if `wrong` is a short substring of `right` AND `right` already appears in that page
      ok, reason = _replace_on_page(
        file_parts[rel], entry.target_page, entry.wrong, entry.right, require_unique=True, is_auto=True
      )
      if ok:
        stats.auto_applied += 1
        src = f"{sec[:2]}:P{entry.sp_page}:{entry.target_page}/{entry.line_num}"
        stats.changes.append((rel, entry.target_page, src, entry.wrong, entry.right))
      elif reason.startswith("ambiguous"):
        stats.skipped.append((rel, entry.target_page, f"{entry.wrong}->{entry.right}", reason))

  # Write modified files if apply=True
  for rel, parts in file_parts.items():
    fp = os.path.join(te_dir, rel)
    orig = open(fp, encoding="utf-8").read()
    updated = "".join(parts)
    if updated != orig:
      stats.files_modified += 1
      if apply:
        with open(fp, "w", encoding="utf-8") as fh:
          fh.write(updated)

  return stats


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(description="Apply 1945 Vaikhānasa शुद्धिपत्रम् errata to te-1945.")
  parser.add_argument("--te-dir", default=DEFAULT_TE1945_DIR)
  parser.add_argument("--apply", action="store_true", help="Write changes to disk (default is dry-run).")
  args = parser.parse_args(argv)

  stats = apply_shuddhipatram_to_te1945(args.te_dir, apply=args.apply)
  mode = "APPLIED" if args.apply else "DRY-RUN"
  print(
    f"[{mode}] files_modified={stats.files_modified} curated={stats.curated_applied} "
    f"auto={stats.auto_applied} total={stats.curated_applied + stats.auto_applied}"
  )
  for rel, pg, src, old, new in stats.changes:
    print(f"  {rel:8s} P{pg:03d} [{src:16s}]: {old}  ==>  {new}")
  if stats.skipped:
    print(f"Skipped ({len(stats.skipped)}):")
    for rel, pg, src, reason in stats.skipped:
      print(f"  SKIP {rel:8s} P{pg:03d} {src}: {reason}")
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
