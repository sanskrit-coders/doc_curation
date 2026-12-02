"""Structure Kumbhakonam Mahābhārata like ``goraxapura-pAThaH/sarva-prastutiH``
and merge ``kumbhakoNa-prastutiH`` into ``kumbhakoNam/sarva-prastutiH/``.

Pipeline stages:
1. Build the 18-parva correspondence plan linking each Kumbhakonam chapter
   (``kumbhakoNam/PP/CCC.md``) and curated ``kumbhakoNa-prastutiH`` entry to
   its target path under ``kumbhakoNam/sarva-prastutiH/``:
   - Reuses ``goraxapura-pAThaH/sarva-prastutiH`` parva/upaparva/upākhyāna
     directory names and chapter filename slugs where chapters correspond
     (via the ``कुम्भकोणाध्यायाः`` Google Sheet tab for 01-001..03-020 and via
     monotonic 5-gram DP alignment for 03-021..18-006).
   - Preserves curated splits (``01_anukramaNikAparva`` and ``03_pauShyaparva``),
     edits (``02/098.md``, etc.), and ``02_sabhAparva/mUlam/`` from
     ``kumbhakoNa-prastutiH``.
2. Convert each chapter to ``sarva-prastutiH`` Markdown with TOML frontmatter,
   ``भागसूचना`` / ``विषयः`` / ``नमस्कारः`` header blocks wrapped in
   ``सर्वाष् टीकाः``, sense-unit / verse ``विश्वास-प्रस्तुतिः`` (hyphenated via
   local ``hyphene`` while preserving ``+++(...)+++`` glosses and verse breaks)
   paired with ``सर्वाष् टीकाः`` -> ``मूलम्`` + interleaved Kumbhakonam
   ``P-A-V`` ``टीका`` notes, and closing ``मूलम् (समाप्तिः)`` blocks.
3. Generate missing ``_index.md`` files via ``arrangement.fix_index_files`` and
   verify tag balance, ``js_include`` integrity, and zero dropped text.
"""
from __future__ import annotations

import argparse
import csv
import dataclasses
import logging
import os
import re
import shutil
import urllib.request
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from typing import Iterable

import regex
from curation_utils import file_helper
from doc_curation.llm.proofreader import block_splitter
from doc_curation.md.content_processor import include as include_proc
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.file import MdFile
from doc_curation.md.library import arrangement
from doc_curation.sanskrit.hyphenator import hyphene
from indic_transliteration import sanscript

logger = logging.getLogger(__name__)

VYASA_DIR = Path("/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH")
KM_DIR = VYASA_DIR / "kumbhakoNam"
KP_DIR = VYASA_DIR / "kumbhakoNa-prastutiH"
GP_DIR = VYASA_DIR / "goraxapura-pAThaH/sarva-prastutiH"
TARGET_SARVA_DIR = KM_DIR / "sarva-prastutiH"

SHEET_CSV_URL = (
  "https://docs.google.com/spreadsheets/d/"
  "1sNH1AWhhoa5VATqMdLbF652s7srTG0Raa6K-sCwDR-8/export?format=csv&gid=1175633700"
)

ASCII_TO_DEV = str.maketrans("0123456789", "०१२३४५६७८९")
DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

_FRONTMATTER_RE = regex.compile(r"\A(?:\+\+\+.*?\n\+\+\+|---.*?\n---)[ \t]*\n?", flags=regex.DOTALL)
_ANNO_RE = regex.compile(r"\+\+\+\(.*?\)\+\+\+", flags=regex.DOTALL)

# Mapping from sheet/colophon Sanskrit upaparva names to GP dir names (within a parva)
SHEET_UPAPARVA_TO_GP_DIR: dict[tuple[str, str], str] = {
  # Parva 01
  ("01", "अनुक्रमणिकापर्व"): "01_anukramaNikAparva",
  ("01", "पर्वसङ्ग्रहपर्व"): "02_parvasaMgrahaparva",
  ("01", "पौष्यपर्व"): "03_pauShyaparva",
  ("01", "पौलोमपर्व"): "04_paulomaparva",
  ("01", "आस्तीकपर्व"): "05_AstIkaparva",
  ("01", "अंशावतरणपर्व"): "06_aMshAvataraNaparva",
  ("01", "सम्भवपर्व"): "07_sambhavaparva",
  ("01", "जतुगृह-पर्व"): "08_jatugRhaparva",
  ("01", "हिडिम्ब-पर्व"): "09_hiDimbavadhaparva",
  ("01", "बकवध-पर्व"): "10_bakavadhaparva",
  ("01", "चैत्ररथ-पर्व"): "11_chaitrarathaparva",
  ("01", "स्वयंवर-पर्व"): "12_svayaMvaraparva",
  ("01", "वैवाहिक-पर्व"): "13_vaivAhikaparva",
  ("01", "विदुरागम-राज्यलाभ-पर्व"): "14_vidurAgamanarAjyalambhaparva",
  ("01", "अर्जुन-वनवास-पर्व"): "15_arjunavanavAsaparva",
  ("01", "सुभद्रा-हरण-पर्व"): "16_subhadrAharaNaparva",
  ("01", "हरणाहरण-पर्व"): "17_haraNAharaNaparva",
  ("01", "खाण्डवदाह-पर्व"): "18_khANDavadAhaparva",
  ("01", "मयदर्शन-पर्व"): "19_mayadarshanaparva",
  # Parva 02
  ("02", "सभाक्रियापर्व"): "01_sabhAkriyAparva",
  ("02", "लोकपाल-सभाख्यान-पर्व"): "02_lokapAlasabhAkhyAnaparva",
  ("02", "राजसूयारम्भ-पर्व"): "03_rAjasUyArambhaparva",
  ("02", "जरासन्ध-वध-पर्व"): "04_jarAsaMdhavadhaparva",
  ("02", "दिग्विजय-पर्व"): "05_digvijayaparva",
  ("02", "राजसूय-पर्व"): "06_rAjasUyaparva",
  ("02", "अर्घाभिहरण-पर्व"): "07_arghAbhiharaNaparva",
  ("02", "शिशुपालवध-पर्व"): "08_shishupAlavadhaparva",
  ("02", "द्यूत-पर्व"): "09_dyUtaparva",
  ("02", "अनुद्यूत-पर्व"): "10_anudyUtaparva",
  # Parva 03 (001-020 in sheet)
  ("03", "अरण्यपर्व"): "01_araNyaparva",
  ("03", "किर्मीरवधपर्व"): "02_kirmIravadhaparva",
  ("03", "अर्जुनाभिगमनपर्व"): "03_arjunAbhigamanaparva",
}

SHEET_UPAKHYANA_SLUG_TO_GP: dict[str, tuple[str, str]] = {
  # (dirname_without_num, title_without_num)
  "आस्तीकोद्भवः": ("AstIkodbhavaH", "आस्तीकोद्भवः"),
  "कद्रू-पण-बन्धः": ("kadrU-paNa-bandhaH", "कद्रू-पण-बन्धः"),
  "शाप-प्रतीकारः": ("shApa-pratIkAraH", "शाप-प्रतीकारः"),
  "परीक्षिद्-व्यसनम्": ("parIxid-vyasanam", "परीक्षिद्-व्यसनम्"),
  "आस्तीकोद्भव-विस्तारः": ("AstIkodbhava-vistAraH", "आस्तीकोद्भव-विस्तारः"),
  "सर्प-सत्त्रम्": ("sarpa-sattram", "सर्प-सत्त्रम्"),
  "वंशकीर्तनम्": ("vaMshakIrtanam", "वंशकीर्तनम्"),
  "पूरूद्भवः": ("pUrUdbhavaH", "पूरूद्भवः"),
  "ययाति-स्वर्गतिः": ("yayAti-svargatiH", "ययाति-स्वर्गतिः"),
  "शकुन्तला-कथा": ("shakuntalA-kathA", "शकुन्तला-कथा"),
  "गाङ्गेय-कथा": ("gAngeya-kathA", "गाङ्गेय-कथा"),
  "विचित्रवीर्य-राज्यम्": ("vichitravIrya-rAjyam", "विचित्रवीर्य-राज्यम्"),
  "नियोगः": ("niyogaH", "नियोगः"),
  "पाण्डु-राज्यम्": ("pANDu-rAjyam", "पाण्डु-राज्यम्"),
  "पाण्डव-वर्धनम्": ("pANDava-vardhanam", "पाण्डव-वर्धनम्"),
  "द्रुपद-वैरम्": ("drupada-vairam", "द्रुपद-वैरम्"),
  "द्रौपदीच्छा": ("draupadIchChA", "द्रौपदीच्छा"),
  "चित्ररथ-स्नेहः": ("chitraratha-snehaH", "चित्ररथ-स्नेहः"),
  "तपती-कथा": ("tapatI-kathA", "तपती-कथा"),
  "वसिष्ठ-कथा": ("vasiShTha-kathA", "वसिष्ठ-कथा"),
  "धार्तराष्ट्र-मन्त्रणम्": ("dhArtarAShTra-mantraNam", "धार्तराष्ट्र-मन्त्रणम्"),
  "राज्यलाभः": ("rAjyalAbhaH", "राज्यलाभः"),
  "सुन्दोपसुन्दकथा": ("sundopasundakathA", "सुन्दोपसुन्दकथा"),
  "सङ्कल्पः": ("sankalpaH", "सङ्कल्पः"),
  "जरासन्धचिन्ता": ("jarAsandhachintA", "जरासन्धचिन्ता"),
  "अग्रपूजा": ("agrapUjA", "अग्रपूजा"),
  "अवतारकथा": ("avatArakathA", "अवतारकथा"),
  "कृष्णकथा": ("kRShNa-kathA", "कृष्णकथा"),
  "कौरवेर्ष्या": ("kauraverShyA", "कौरवेर्ष्या"),
  "द्यूतम्": ("dyUtam", "द्यूतम्"),
  "पाण्डवावमानम्": ("pANDavAvamAnam", "पाण्डवावमानम्"),
  "अनुद्यूतम्": ("anudyUtam", "अनुद्यूतम्"),
  "प्रस्थानम्": ("prasthAnam", "प्रस्थानम्"),
  "वनवासारम्भः": ("vanavAsArambhaH", "वनवासारम्भः"),
  "विदुरप्रतिक्रिया": ("vidurapratikriyA", "विदुरप्रतिक्रिया"),
  "ऋष्युपदेशः": ("RShyupadeshaH", "ऋष्युपदेशः"),
  "शाल्वयुद्धम्": ("shAlvayuddham", "शाल्वयुद्धम्"),
}

COLOPHON_UPAPARVA_TYPOS: dict[str, str] = {
  "मार्कण्डेयसमस्यापर्वणि": "मार्कण्डेयसमास्यापर्वणि",
  "ग्रोग्रहणपर्वणि": "गोग्रहणपर्वणि",
  "सेनोद्येगपर्वणि": "सेनोद्योगपर्वणि",
  "सनुत्सुजातपर्वणि": "सनत्सुजातपर्वणि",
  "भगवाद्यानपर्वणि": "भगवद्यानपर्वणि",
  "भगवाद्यनपर्वणि": "भगवद्यानपर्वणि",
  "अम्बोपाख्यनपर्वणि": "अम्बोपाख्यानपर्वणि",
  "ह्रदप्रवशपर्वणि": "ह्रदप्रवेशपर्वणि",
  "दानदर्मपर्वणि": "दानधर्मपर्वणि",
  "दानधर्मिपर्वणि": "दानधर्मपर्वणि",
  "अनुगीतापर्वि": "अनुगीतापर्वणि",
  "आश्रमिवासपर्वणि": "आश्रमवासपर्वणि",
  "स्वार्गारोहणपर्वणि": "स्वर्गारोहणपर्वणि",
  "अनुद्यतपर्वणि": "अनुद्यूतपर्वणि",
  "बकवचपर्वणि": "बकवधपर्वणि",
  "आस्तीपर्वणि": "आस्तीकपर्वणि",
}

COLOPHON_UPAPARVA_TO_GP: dict[tuple[str, str], tuple[str, str]] = {
  # (parva_2digit, colophon_upaparva) -> (subdir_rel_under_parva, dir_title)
  ("03", "किर्मीरवधपर्व"): ("02_kirmIravadhaparva", "+०२ किर्मीरवधपर्व"),
  ("03", "अर्जुनाभिगमनपर्व"): ("03_arjunAbhigamanaparva", "+०३ अर्जुनाभिगमनपर्व"),
  ("03", "कैरातपर्व"): ("04_kairAtaparva", "+०४ कैरातपर्व"),
  ("03", "इन्द्रलोकाभिगमनपर्व"): ("05_indralokAbhigamanaparva", "+०५ इन्द्रलोकाभिगमनपर्व"),
  ("03", "नलोपाख्यानपर्व"): ("06_nalopAkhyAnaparva", "+०६ नलोपाख्यानपर्व"),
  ("03", "तीर्थयात्रापर्व"): ("07_tIrthayAtrAparva", "+०७ तीर्थयात्रापर्व"),
  ("03", "जटासुरवधपर्व"): ("08_jaTAsuravadhaparva", "+०८ जटासुरवधपर्व"),
  ("03", "यक्षयुद्धपर्व"): ("09_yaxayuddhaparva", "+०९ यक्षयुद्धपर्व"),
  ("03", "निवातकवचयुद्धपर्व"): ("10_nivAtakavachayuddhaparva", "+१० निवातकवचयुद्धपर्व"),
  ("03", "आजगरपर्व"): ("11_Ajagaraparva", "+११ आजगरपर्व"),
  ("03", "मार्कण्डेयसमास्यापर्व"): ("12_mArkaNDeyasamAsyAparva", "+१२ मार्कण्डेयसमास्यापर्व"),
  ("03", "द्रौपदीसत्यभामासंवादपर्व"): ("13_draupadIsatyabhAmAsaMvAdaparva", "+१३ द्रौपदीसत्यभामासंवादपर्व"),
  ("03", "घोषयात्रापर्व"): ("14_ghoShayAtrAparva", "+१४ घोषयात्रापर्व"),
  ("03", "मृगस्वप्नोद्भवपर्व"): ("15_mRgasvapnodbhavaparva", "+१५ मृगस्वप्नोद्भवपर्व"),
  ("03", "व्रीहिद्रौणिकपर्व"): ("16_vrIhidrauNikaparva", "+१६ व्रीहिद्रौणिकपर्व"),
  ("03", "द्रौपदीहरणपर्व"): ("17_draupadIharaNaparva", "+१७ द्रौपदीहरणपर्व"),
  ("04", "पाण्डवप्रवेशपर्व"): ("01_pANDavapraveshaparva", "+०१ पाण्डवप्रवेशपर्व"),
  ("04", "समयपालनपर्व"): ("02_samayapAlanaparva", "+०२ समयपालनपर्व"),
  ("04", "कीचकवधपर्व"): ("03_kIchakavadhaparva", "+०३ कीचकवधपर्व"),
  ("04", "गोग्रहणपर्व"): ("04_goharaNaparva", "+०४ गोग्रहणपर्व"),
  ("04", "वैवाहिकपर्व"): ("05_vaivAhikaparva", "+०५ वैवाहिकपर्व"),
  ("05", "सेनोद्योगपर्व"): ("01_senodyogaparva", "+०१ सेनोद्योगपर्व"),
  ("05", "सञ्जययानपर्व"): ("02_saMjayayAnaparva", "+०२ सञ्जययानपर्व"),
  ("05", "प्रजागरपर्व"): ("03_prajAgaraparva", "+०३ प्रजागरपर्व"),
  ("05", "सनत्सुजातपर्व"): ("04_sanatsujAtaparva", "+०४ सनत्सुजातपर्व"),
  ("05", "यानसन्धिपर्व"): ("05_yAnasaMdhiparva", "+०५ यानसन्धिपर्व"),
  ("05", "भगवद्यानपर्व"): ("06_bhagavadyAnaparva", "+०६ भगवद्यानपर्व"),
  ("05", "सैन्यनिर्याणपर्व"): ("07_sainyaniryANaparva", "+०७ सैन्यनिर्याणपर्व"),
  ("05", "उलूकदूतागमनपर्व"): ("08_ulUkadUtAgamanaparva", "+०८ उलूकदूतागमनपर्व"),
  ("05", "रथातिरथसङ्ख्यानपर्व"): ("09_rathAtirathasaMkhyAnaparva", "+०९ रथातिरथसङ्ख्यानपर्व"),
  ("05", "अम्बोपाख्यानपर्व"): ("10_ambopAkhyAnaparva", "+१० अम्बोपाख्यानपर्व"),
  ("06", "जम्बूखण्डविनिर्माणपर्व"): ("01_jambUkhaNDavinirmANaparva", "+०१ जम्बूखण्डविनिर्माणपर्व"),
  ("06", "भूमिपर्व"): ("02_bhUmiparva", "+०२ भूमिपर्व"),
  ("06", "भगवद्गीतापर्व"): ("03_shrImadbhagavadgItAparva", "+०३ श्रीमद्भगवद्गीतापर्व"),
  ("06", "भीष्मवधपर्व"): ("04_bhIShmavadhaparva", "+०४ भीष्मवधपर्व"),
  ("07", "द्रोणाभिषेकपर्व"): ("01_droNAbhiShekaparva", "+०१ द्रोणाभिषेकपर्व"),
  ("07", "संशप्तकवधपर्व"): ("02_saMshaptakavadhaparva", "+०२ संशप्तकवधपर्व"),
  ("07", "अभिमन्युवधपर्व"): ("03_abhimanyuvadhaparva", "+०३ अभिमन्युवधपर्व"),
  ("07", "प्रतिज्ञापर्व"): ("04_pratijnAparva", "+०४ प्रतिज्ञापर्व"),
  ("07", "जयद्रथवधपर्व"): ("05_jayadrathavadhaparva", "+०५ जयद्रथवधपर्व"),
  ("07", "घटोत्कचवधपर्व"): ("06_ghaTotkachavadhaparva", "+०६ घटोत्कचवधपर्व"),
  ("07", "द्रोणवधपर्व"): ("07_droNavadhaparva", "+०७ द्रोणवधपर्व"),
  ("07", "नारायणास्त्रमोक्षपर्व"): ("08_nArAyaNAstramoxaparva", "+०८ नारायणास्त्रमोक्षपर्व"),
  ("09", "शल्यवधपर्व"): ("", ""),  # 001..027 directly under 09_shalyaparva, matching GP
  ("09", "ह्रदप्रवेशपर्व"): ("28_hradapraveshaparva", "+२८ ह्रदप्रवेशपर्व"),
  ("09", "गदायुद्धपर्व"): ("56_gadAparva", "+५६ गदापर्व"),
  ("10", "सौप्तिकपर्व"): ("", ""),  # 001..009 directly under 10_sauptikaparva, matching GP
  ("10", "ऐषीकपर्व"): ("10_aiShIkaparva", "+१० ऐषीकपर्व"),
  ("11", "जलप्रदानिकपर्व"): ("01_jalapradAnikaparva", "+०१ जलप्रदानिकपर्व"),
  ("11", "स्त्रीविलापपर्व"): ("02_strIvilApaparva", "+०२ स्त्रीविलापपर्व"),
  ("11", "श्राद्धपर्व"): ("03_shrAddhaparva", "+०३ श्राद्धपर्व"),
  ("12", "राजधर्मपर्व"): ("01_rAjadharmAnushAsanaparva", "+०१ राजधर्मानुशासनपर्व"),
  ("12", "आपद्धर्मपर्व"): ("02_Apaddharmaparva", "+०२ आपद्धर्मपर्व"),
  ("12", "मोक्षधर्मपर्व"): ("03_moxadharmaparva", "+०३ मोक्षधर्मपर्व"),
  ("13", "दानधर्मपर्व"): ("01_dAna-dharma-parva", "+०१ दान-धर्म-पर्व"),
  ("13", "भीष्मस्वर्गारोहणपर्व"): ("02_bhIShmasvargArohaNaparva", "+०२ भीष्मस्वर्गारोहणपर्व"),
  ("14", "अश्वमेधपर्व"): ("01_ashvamedhaparva", "+०१ अश्वमेधपर्व"),
  ("14", "अनुगीतापर्व"): ("02_anugItAparva", "+०२ अनुगीतापर्व"),
  ("14", "वैष्णवधर्मपर्व"): ("03_vaiShNavadharmaparva", "+०३ वैष्णवधर्मपर्व"),
  ("15", "आश्रमवासपर्व"): ("01_AshramavAsaparva", "+०१ आश्रमवासपर्व"),
  ("15", "पुत्रदर्शनपर्व"): ("02_putradarshanaparva", "+०२ पुत्रदर्शनपर्व"),
  ("15", "नारदागमनपर्व"): ("03_nAradAgamanaparva", "+०३ नारदागमनपर्व"),
}

PARVA_MAJOR_NAMES: dict[str, str] = {
  "03": "अरण्यपर्व", "04": "विराटपर्व", "05": "उद्योगपर्व", "06": "भीष्मपर्व",
  "07": "द्रोणपर्व", "08": "कर्णपर्व", "09": "शल्यपर्व", "10": "सौप्तिकपर्व",
  "11": "स्त्रीपर्व", "12": "शान्तिपर्व", "13": "अनुशासनपर्व", "14": "अश्वमेधपर्व",
  "15": "आश्रमवासिकपर्व", "16": "मौसलपर्व", "17": "महाप्रस्थानिकपर्व", "18": "स्वर्गारोहणपर्व",
}


def to_dev_digits(num: int | str, width: int = 0) -> str:
  s = f"{int(num):0{width}d}" if width else str(num)
  return s.translate(ASCII_TO_DEV)


def _read_toml_title(path: Path) -> str:
  if not path.is_file():
    return ""
  m = re.search(r'^title\s*=\s*"([^"]+)"', path.read_text(), re.M)
  return m.group(1) if m else ""


def _ngrams(text: str, n: int = 5) -> frozenset[str]:
  s = re.sub(r"[0-9०-९a-zA-Z\s।॥,.\-'\"*()\[\]+]", "", text)
  s = re.sub(r"अध्यायः|इतिश्रीमन्महाभारते\S*", "", s)
  if len(s) < n:
    return frozenset([s]) if s else frozenset()
  return frozenset(s[i:i + n] for i in range(len(s) - n + 1))


def _jaccard_overlap(a: frozenset[str], b: frozenset[str]) -> float:
  if not a or not b:
    return 0.0
  return len(a & b) / max(1, min(len(a), len(b)))


@dataclasses.dataclass
class GpChapterRecord:
  pv: str
  ch: str
  rel_path: str
  upaparva_dir: str
  subpath_in_upaparva: str
  slug: str
  title_slug: str
  ngrams: frozenset[str]


@dataclasses.dataclass
class ChapterPlanItem:
  km_id: str  # e.g. "01-004"
  pv: str
  ch: str
  source_path: Path  # KP file if exists, else KM file
  km_raw_path: Path
  dest_rel_path: str  # relative to TARGET_SARVA_DIR
  title: str
  dir_titles: dict[str, str]  # relative dir path -> _index.md title
  gp_match_rel: str = ""
  gp_sim: float = 0.0
  is_curated_split: bool = False


def load_sheet_rows(sheet_csv_path: str | Path | None = None) -> dict[str, dict[str, str]]:
  """Load ``कुम्भकोणाध्यायाः`` rows keyed by ``क्रमाङ्कम्`` (``PP-CCC``)."""
  csv_p = Path(sheet_csv_path) if sheet_csv_path is not None else None
  if csv_p is not None and csv_p.is_file():
    raw_csv = csv_p.read_text(encoding="utf-8")
  else:
    raw_csv = urllib.request.urlopen(SHEET_CSV_URL, timeout=15).read().decode("utf-8")
    if csv_p is not None:
      csv_p.parent.mkdir(parents=True, exist_ok=True)
      csv_p.write_text(raw_csv, encoding="utf-8")
  rows = list(csv.DictReader(raw_csv.splitlines()))
  return {r["क्रमाङ्कम्"].strip(): r for r in rows if r.get("क्रमाङ्कम्", "").strip()}


def index_gp_corpus(gp_dir: Path = GP_DIR) -> tuple[
  dict[str, tuple[str, str]],
  dict[str, dict[str, str]],
  dict[str, list[GpChapterRecord]],
  dict[str, GpChapterRecord],
]:
  """Index parva dirs, dir titles, and chapters in ``goraxapura-pAThaH/sarva-prastutiH``."""
  parva_dirs: dict[str, tuple[str, str]] = {}
  dir_titles_by_rel: dict[str, dict[str, str]] = {}
  by_parva: dict[str, list[GpChapterRecord]] = {}
  by_id: dict[str, GpChapterRecord] = {}

  for pv_dir in sorted(gp_dir.iterdir()):
    if not pv_dir.is_dir():
      continue
    pv = pv_dir.name[:2]
    parva_dirs[pv] = (pv_dir.name, _read_toml_title(pv_dir / "_index.md") or f"+{to_dev_digits(int(pv), 2)}")
    dir_titles: dict[str, str] = {}
    for idx_file in sorted(pv_dir.rglob("_index.md")):
      if any(x in idx_file.parts for x in ("TIkA", "meta", "vishvAsaH", "01_bhUShaNam", "articles", "00", "02_dIdhiti-sheShaH")):
        continue
      rel_dir = idx_file.parent.relative_to(gp_dir)
      t = _read_toml_title(idx_file)
      if t:
        dir_titles[str(rel_dir)] = t if t.startswith("+") else f"+{t}"
    dir_titles_by_rel[pv] = dir_titles

    recs: list[GpChapterRecord] = []
    for p in sorted(pv_dir.rglob("*.md")):
      if p.name == "_index.md":
        continue
      if any(x in p.parts for x in ("TIkA", "meta", "vishvAsaH", "01_bhUShaNam", "articles", "00", "02_dIdhiti-sheShaH")):
        continue
      rel = p.relative_to(pv_dir)
      m = re.match(r"^(\d{3})(?:_(.+))?\.md$", p.name)
      if not m:
        continue
      ch = m.group(1)
      slug = m.group(2) or ""
      title = _read_toml_title(p)
      title_slug = re.sub(r"^[०-९0-9]+\s*", "", title).strip()
      txt = p.read_text(encoding="utf-8")
      mula = "\n".join(re.findall(r"<details[^>]*><summary>मूलम्[^<]*</summary>(.*?)</details>", txt, re.DOTALL))
      up_dir = rel.parts[0] if len(rel.parts) >= 2 else ""
      subpath = "/".join(rel.parts[1:-1]) if len(rel.parts) >= 3 else ""
      rec = GpChapterRecord(
        pv=pv,
        ch=ch,
        rel_path=str(rel),
        upaparva_dir=up_dir,
        subpath_in_upaparva=subpath,
        slug=slug,
        title_slug=title_slug,
        ngrams=_ngrams(mula),
      )
      recs.append(rec)
      key = f"{pv}-vaish-{ch}" if "03_vaiShNavadharmaparva" in str(rel) else f"{pv}-{ch}"
      by_id[key] = rec
    by_parva[pv] = recs
  return parva_dirs, dir_titles_by_rel, by_parva, by_id


def _clean_km_body_for_alignment(path: Path) -> str:
  t = path.read_text(encoding="utf-8")
  m = re.search(r"(?m)^\*?(?:KK)?-?\d+-\d+-", t)
  if m:
    t = t[:m.start()]
  t = re.sub(r"\t\S+", "", t)
  return t


def _detect_km_upaparvas(pv: str, km_files: list[Path]) -> list[str]:
  """Infer each chapter's Kumbhakonam upaparva name from colophons and headers."""
  major = PARVA_MAJOR_NAMES.get(pv, "")
  raw_ups: list[str] = []
  for f in km_files:
    txt = f.read_text(encoding="utf-8")
    m_all = re.findall(r"इति\s+श्रीम[न्न्महाभारतेमाहमे]*महाभारते\s+([^\n॥]+)", txt)
    up = ""
    if m_all:
      ps = re.findall(r"(\S+?पर्व[णि]*)", m_all[-1])
      if len(ps) >= 2:
        cand = COLOPHON_UPAPARVA_TYPOS.get(ps[1], ps[1])
        cand = re.sub(r"पर्वणि$", "पर्व", cand)
        if cand != major and not (pv == "03" and cand == "वनपर्व"):
          up = cand
    if not up:
      hm = re.search(r"^\(?\s*(?:अथ\s+)?(\S+?पर्व)", txt[:300], re.M)
      if hm:
        cand = COLOPHON_UPAPARVA_TYPOS.get(hm.group(1), hm.group(1))
        cand = re.sub(r"पर्वणि$", "पर्व", cand)
        if cand != major and not (pv == "03" and cand == "वनपर्व"):
          up = cand
    # Special case: 14/001..016 has 'अश्वमेधपर्वणि' which matches major_name 'अश्वमेधपर्व'
    if pv == "14" and not up and m_all and "अश्वमेधपर्वणि" in m_all[-1]:
      up = "अश्वमेधपर्व"
    if pv == "10" and not up and m_all and "सौप्तिकपर्वणि" in m_all[-1]:
      up = "सौप्तिकपर्व"
    raw_ups.append(up)

  # Fill blanks from nearest identical/previous non-empty neighbor
  for i in range(len(raw_ups)):
    if not raw_ups[i]:
      prev = raw_ups[i - 1] if i > 0 else ""
      nxt = next((raw_ups[j] for j in range(i + 1, len(raw_ups)) if raw_ups[j]), "")
      raw_ups[i] = prev if (prev == nxt or not nxt) else (prev or nxt)

  # Smooth isolated 1-chapter glitches (e.g., 12/142 'राजधर्मपर्व' inside 'आपद्धर्मपर्व')
  for i in range(1, len(raw_ups) - 1):
    if raw_ups[i - 1] == raw_ups[i + 1] and raw_ups[i] != raw_ups[i - 1]:
      raw_ups[i] = raw_ups[i - 1]
  return raw_ups


def _monotonic_align_chapters(
  km_files: list[Path],
  gp_recs: list[GpChapterRecord],
) -> list[tuple[GpChapterRecord | None, float]]:
  """Monotonic DP alignment of Kumbhakonam chapters to GP chapters within a parva.

  Allows 1:1, k:1 (split chapters in Kumbhakonam), and 0:1 / 1:0 skips so
  Southern-only chapters remain unmatched while matching chapters borrow GP
  metadata strictly in order.
  """
  n = len(km_files)
  m = len(gp_recs)
  if n == 0 or m == 0:
    return [(None, 0.0)] * n

  km_ngs = [_ngrams(_clean_km_body_for_alignment(f)) for f in km_files]
  # Precompute sparse similarity matrix (only pairs > 0.15)
  sim: list[dict[int, float]] = []
  for i in range(n):
    row: dict[int, float] = {}
    if km_ngs[i]:
      for j in range(m):
        sc = _jaccard_overlap(km_ngs[i], gp_recs[j].ngrams)
        if sc >= 0.18:
          row[j] = sc
    sim.append(row)

  # DP[i][j]: max score aligning km[:i] ending at or before gp[j]
  # To stay O(n*m) fast in Python (~375*373 = 140k ops), track prefix max across j
  NEG_INF = -1e9
  dp = [[0.0] * (m + 1) for _ in range(n + 1)]
  prev_j = [[-1] * (m + 1) for _ in range(n + 1)]
  best_match = [[-1] * (m + 1) for _ in range(n + 1)]

  # Bonus threshold: rewarding >= 0.30, mild penalty for skipping when strong match exists
  THRESHOLD = 0.28
  for i in range(1, n + 1):
    # Best prefix of dp[i-1][0..j]
    best_prev_val = dp[i - 1][0]
    best_prev_idx = 0
    dp[i][0] = dp[i - 1][0]
    prev_j[i][0] = 0
    for j in range(1, m + 1):
      if dp[i - 1][j] > best_prev_val:
        best_prev_val = dp[i - 1][j]
        best_prev_idx = j
      sc = sim[i - 1].get(j - 1, 0.0)
      cand_match = best_prev_val + (sc - THRESHOLD if sc >= THRESHOLD else NEG_INF)
      # Also allow same-j continuation (k:1 split)
      cand_same = dp[i - 1][j] + (sc - THRESHOLD - 0.02 if sc >= 0.35 else NEG_INF)
      # Or skip km[i-1]
      cand_skip_km = dp[i - 1][j]
      # Or skip gp[j-1] from dp[i][j-1]
      cand_skip_gp = dp[i][j - 1]

      best_val = cand_skip_km
      p_j = j
      m_j = -1
      if cand_skip_gp > best_val:
        best_val = cand_skip_gp
        p_j = j - 1
        m_j = -2  # came from left
      if cand_match > best_val:
        best_val = cand_match
        p_j = best_prev_idx
        m_j = j - 1
      if cand_same > best_val:
        best_val = cand_same
        p_j = j
        m_j = j - 1

      dp[i][j] = best_val
      prev_j[i][j] = p_j
      best_match[i][j] = m_j

  # Backtrack from best j in last row
  end_j = max(range(m + 1), key=lambda j: dp[n][j])
  out: list[tuple[GpChapterRecord | None, float]] = [(None, 0.0)] * n
  i, j = n, end_j
  while i > 0:
    mj = best_match[i][j]
    pj = prev_j[i][j]
    if mj == -2:
      j = pj
      continue
    if mj >= 0:
      sc = sim[i - 1].get(mj, 0.0)
      if sc >= 0.35:
        out[i - 1] = (gp_recs[mj], sc)
    i -= 1
    j = pj

  # Second pass: for unmatched chapters between high-confidence matches, allow high direct match
  # within monotonic window if DP missed due to slight reordering (e.g. Shanti/Anushasana shifts)
  last_gp_idx = -1
  gp_idx_map = {id(r): idx for idx, r in enumerate(gp_recs)}
  for i in range(n):
    if out[i][0] is not None:
      last_gp_idx = gp_idx_map[id(out[i][0])]
      continue
    if not km_ngs[i]:
      continue
    next_gp_idx = next((gp_idx_map[id(out[k][0])] for k in range(i + 1, n) if out[k][0] is not None), m - 1)
    lo = max(0, last_gp_idx)
    hi = min(m - 1, next_gp_idx)
    if lo <= hi:
      best_j = max(range(lo, hi + 1), key=lambda jj: _jaccard_overlap(km_ngs[i], gp_recs[jj].ngrams))
      sc = _jaccard_overlap(km_ngs[i], gp_recs[best_j].ngrams)
      if sc >= 0.42:
        out[i] = (gp_recs[best_j], sc)
        last_gp_idx = best_j
  return out


def _index_kp_files(kp_dir: Path = KP_DIR) -> dict[str, Path]:
  """Map ``PP-CCC`` keys from ``kumbhakoNa-prastutiH`` (excluding split 001/003)."""
  kp_map: dict[str, Path] = {}
  for p in sorted(kp_dir.rglob("*.md")):
    if p.name == "_index.md" or "mUlam" in p.parts:
      continue
    rel = p.relative_to(kp_dir)
    if len(rel.parts) >= 2 and rel.parts[1] in ("001_anukramaNikA-parva", "003_pauSha-parva"):
      continue
    pv = rel.parts[0][:2]
    m = re.match(r"^(\d{3})", p.stem)
    if m:
      kp_map[f"{pv}-{m.group(1)}"] = p
  return kp_map


def build_chapter_plan(
  km_dir: Path = KM_DIR,
  kp_dir: Path = KP_DIR,
  gp_dir: Path = GP_DIR,
  sheet_csv_path: Path | None = None,
) -> list[ChapterPlanItem]:
  """Build full destination plan for all Kumbhakonam chapters and curated splits."""
  parva_dirs, gp_dir_titles, gp_by_parva, gp_by_id = index_gp_corpus(gp_dir)
  sheet_rows = load_sheet_rows(sheet_csv_path)
  kp_map = _index_kp_files(kp_dir)

  plan: list[ChapterPlanItem] = []

  # Track dynamic sequential numbering for upakhyanas in 01..03-020 from sheet_rows
  upakhyana_order: dict[str, list[str]] = {}

  for pv_int in range(1, 19):
    pv = f"{pv_int:02d}"
    pv_dir_name, pv_dir_title = parva_dirs[pv]
    km_files = sorted([p for p in (km_dir / pv).glob("*.md") if p.name != "_index.md"])
    gp_recs = gp_by_parva[pv]
    dp_aligned = _monotonic_align_chapters(km_files, gp_recs)
    km_ups = _detect_km_upaparvas(pv, km_files)

    # First pass for 03-021..270 and 12/03 upakhyana interpolation
    # Collect subpath_in_upaparva from GP matches
    subpaths: list[str] = []
    for idx, km_p in enumerate(km_files):
      ch = km_p.stem
      km_id = f"{pv}-{ch}"
      gp_rec, sc = dp_aligned[idx]
      if gp_rec and sc >= 0.40:
        subpaths.append(gp_rec.subpath_in_upaparva)
      else:
        subpaths.append("")

    # Interpolate empty subpaths within same upaparva between identical neighbor subpaths
    for idx in range(len(km_files)):
      if not subpaths[idx]:
        prev_sp = subpaths[idx - 1] if idx > 0 and km_ups[idx - 1] == km_ups[idx] else ""
        next_sp = next(
          (subpaths[k] for k in range(idx + 1, len(km_files)) if km_ups[k] == km_ups[idx] and subpaths[k]),
          "",
        )
        if prev_sp and prev_sp == next_sp:
          subpaths[idx] = prev_sp

    # Compute contiguous ranges for 12/03 bhRgu-smRtiH and nArAyaNIyam if matched
    bh_indices = [i for i, sp in enumerate(subpaths) if "bhRgu-smRtiH" in sp]
    nar_indices = [i for i, sp in enumerate(subpaths) if "nArAyaNIyam" in sp]
    bh_range_dir = (
      f"{int(km_files[bh_indices[0]].stem):03d}-{int(km_files[bh_indices[-1]].stem):03d}_bhRgu-smRtiH"
      if bh_indices else ""
    )
    nar_range_dir = (
      f"{int(km_files[nar_indices[0]].stem):03d}-{int(km_files[nar_indices[-1]].stem):03d}_nArAyaNIyam"
      if nar_indices else ""
    )

    for idx, km_p in enumerate(km_files):
      ch = km_p.stem
      km_id = f"{pv}-{ch}"
      dev_ch = to_dev_digits(int(ch), 3)
      dir_titles: dict[str, str] = {pv_dir_name: pv_dir_title}

      # Handle 01/001 and 01/003 split chapters from KP directly
      if km_id == "01-001":
        up_rel = f"{pv_dir_name}/01_anukramaNikAparva"
        dir_titles[up_rel] = "+०१ अनुक्रमणिकापर्व"
        for sub_name, sub_title in [
          ("_index.md", "+०१ अनुक्रमणिकापर्व"),
          ("sRShTikathA.md", "सृष्टिकथा"),
          ("dhRtarAShTra-vilApaH.md", "धृतराष्ट्र विलापः"),
        ]:
          kp_sub = kp_dir / "01_Adi-parva/001_anukramaNikA-parva" / sub_name
          plan.append(ChapterPlanItem(
            km_id=f"01-001:{sub_name}",
            pv=pv,
            ch=ch,
            source_path=kp_sub,
            km_raw_path=km_p,
            dest_rel_path=f"{up_rel}/{sub_name}",
            title=sub_title,
            dir_titles=dict(dir_titles),
            gp_match_rel="01_anukramaNikAparva/001_anukramaNikAparva.md",
            gp_sim=1.0,
            is_curated_split=True,
          ))
        continue

      if km_id == "01-002":
        up_rel = f"{pv_dir_name}/02_parvasaMgrahaparva"
        dir_titles[up_rel] = "+०२ पर्वसङ्ग्रहपर्व"
        kp_002 = kp_dir / "01_Adi-parva/002_parvasangraha-parva/_index.md"
        plan.append(ChapterPlanItem(
          km_id=km_id,
          pv=pv,
          ch=ch,
          source_path=kp_002 if kp_002.is_file() else km_p,
          km_raw_path=km_p,
          dest_rel_path=f"{up_rel}/002_parvasangrahaparva.md",
          title="००२ पर्वसङ्ग्रहपर्व",
          dir_titles=dict(dir_titles),
          gp_match_rel="02_parvasaMgrahaparva/002_parvasangrahaparva.md",
          gp_sim=1.0,
        ))
        continue

      if km_id == "01-003":
        up_rel = f"{pv_dir_name}/03_pauShyaparva"
        dir_titles[up_rel] = "+०३ पौष्यपर्व"
        for sub_name, sub_title in [
          ("_index.md", "+०३ पौष्यपर्व"),
          ("01_dhaumya-shixA.md", "०१ धौम्य-शिक्षा"),
          ("02_uttanka-shixA.md", "०२ उत्तङ्क-शिक्षा"),
          ("03_sarpasatrachodanA.md", "०३ सर्पसत्रचोदना"),
        ]:
          kp_sub = kp_dir / "01_Adi-parva/003_pauSha-parva" / sub_name
          plan.append(ChapterPlanItem(
            km_id=f"01-003:{sub_name}",
            pv=pv,
            ch=ch,
            source_path=kp_sub,
            km_raw_path=km_p,
            dest_rel_path=f"{up_rel}/{sub_name}",
            title=sub_title,
            dir_titles=dict(dir_titles),
            gp_match_rel="03_pauShyaparva/003_pauShyaparva.md",
            gp_sim=1.0,
            is_curated_split=True,
          ))
        continue

      if km_id in sheet_rows:
        row = sheet_rows[km_id]
        up_name = row["उपपर्व"].strip()
        upa_name = row["उपाख्यानम्"].strip()
        ch_name = row["अध्यायनाम"].strip()
        gp_raw_id = re.sub(r"^0(\d{2}-)", r"\1", row["गीता-प्रकाशनाध्यायः"].strip())
        gp_rec = gp_by_id.get(gp_raw_id)

        up_dir = SHEET_UPAPARVA_TO_GP_DIR[(pv, up_name)]
        cur_rel_dir = f"{pv_dir_name}/{up_dir}"
        dir_titles[cur_rel_dir] = gp_dir_titles[pv].get(cur_rel_dir, f"+{up_name}")

        if upa_name:
          lst = upakhyana_order.setdefault(up_dir, [])
          if upa_name not in lst:
            lst.append(upa_name)
          ord_idx = lst.index(upa_name) + 1
          slug_part, title_part = SHEET_UPAKHYANA_SLUG_TO_GP.get(
            upa_name,
            (file_helper.get_storage_name(upa_name, source_script=sanscript.DEVANAGARI), upa_name),
          )
          upa_dir_name = f"{ord_idx:02d}_{slug_part}"
          cur_rel_dir = f"{cur_rel_dir}/{upa_dir_name}"
          dir_titles[cur_rel_dir] = f"+{to_dev_digits(ord_idx, 2)} {title_part}"

        if gp_rec and gp_rec.slug:
          fname = f"{ch}_{gp_rec.slug}.md"
          title = f"{dev_ch} {gp_rec.title_slug or ch_name}"
        elif ch_name:
          slug = file_helper.get_storage_name(ch_name, source_script=sanscript.DEVANAGARI)
          fname = f"{ch}_{slug}.md"
          title = f"{dev_ch} {ch_name}"
        else:
          fname = f"{ch}.md"
          title = dev_ch

        plan.append(ChapterPlanItem(
          km_id=km_id,
          pv=pv,
          ch=ch,
          source_path=kp_map.get(km_id, km_p),
          km_raw_path=km_p,
          dest_rel_path=f"{cur_rel_dir}/{fname}",
          title=title,
          dir_titles=dir_titles,
          gp_match_rel=gp_rec.rel_path if gp_rec else "",
          gp_sim=1.0 if gp_rec else 0.0,
        ))
        continue

      # Parva 03 (021+) through Parva 18
      up_name = km_ups[idx]
      gp_rec, sc = dp_aligned[idx]
      up_dir_rel, up_dir_title = COLOPHON_UPAPARVA_TO_GP.get((pv, up_name), ("", ""))
      if up_dir_rel:
        cur_rel_dir = f"{pv_dir_name}/{up_dir_rel}"
        dir_titles[cur_rel_dir] = gp_dir_titles[pv].get(cur_rel_dir, up_dir_title)
      else:
        cur_rel_dir = pv_dir_name

      # Reuse GP subpaths (upakhyanas) inside upaparva for Parva 03 and Parva 12
      sp = subpaths[idx]
      if sp and up_dir_rel:
        if pv == "12" and up_dir_rel == "03_moxadharmaparva":
          sp_parts = sp.split("/")
          if "bhRgu-smRtiH" in sp_parts[0] and bh_range_dir:
            sub_dir = f"{cur_rel_dir}/{bh_range_dir}"
            s_num, e_num = bh_range_dir.split("_")[0].split("-")
            dir_titles[sub_dir] = f"+{to_dev_digits(int(s_num))}-{to_dev_digits(int(e_num))} भृगु-स्मृतिः"
            cur_rel_dir = sub_dir
            if len(sp_parts) > 1:
              cur_rel_dir = f"{cur_rel_dir}/{sp_parts[1]}"
              gp_sub_ref = f"{pv_dir_name}/{up_dir_rel}/182-192_bhRgu-smRtiH/{sp_parts[1]}"
              dir_titles[cur_rel_dir] = gp_dir_titles[pv].get(gp_sub_ref, f"+{sp_parts[1]}")
          elif "nArAyaNIyam" in sp_parts[0] and nar_range_dir:
            sub_dir = f"{cur_rel_dir}/{nar_range_dir}"
            s_num, e_num = nar_range_dir.split("_")[0].split("-")
            dir_titles[sub_dir] = f"+{to_dev_digits(int(s_num))}-{to_dev_digits(int(e_num))} नारायणीयम्"
            cur_rel_dir = sub_dir
        elif pv == "03" and up_dir_rel in (
          "03_arjunAbhigamanaparva",
          "05_indralokAbhigamanaparva",
          "06_nalopAkhyAnaparva",
          "07_tIrthayAtrAparva",
        ):
          # Reuse GP subpath inside the matching upaparva
          accum = cur_rel_dir
          gp_accum = f"{pv_dir_name}/{up_dir_rel}"
          for part in sp.split("/"):
            accum = f"{accum}/{part}"
            gp_accum = f"{gp_accum}/{part}"
            dir_titles[accum] = gp_dir_titles[pv].get(gp_accum, f"+{part}")
          cur_rel_dir = accum

      if km_id == "13-254":
        fname = "254_viShNu-sahasra-nAma-stotram.md"
        title = "२५४ विष्णु-सहस्र-नाम-स्तोत्रम्"
      elif gp_rec and sc >= 0.40 and gp_rec.slug:
        fname = f"{ch}_{gp_rec.slug}.md"
        title = f"{dev_ch} {gp_rec.title_slug}" if gp_rec.title_slug else dev_ch
      else:
        fname = f"{ch}.md"
        title = dev_ch

      plan.append(ChapterPlanItem(
        km_id=km_id,
        pv=pv,
        ch=ch,
        source_path=kp_map.get(km_id, km_p),
        km_raw_path=km_p,
        dest_rel_path=f"{cur_rel_dir}/{fname}",
        title=title,
        dir_titles=dir_titles,
        gp_match_rel=gp_rec.rel_path if gp_rec else "",
        gp_sim=sc,
      ))
  return plan


# ---------------------------------------------------------------------------
# Stage 2: Parsing Kumbhakonam Chapter Content + Interleaving P-A-V Notes
# ---------------------------------------------------------------------------

_TAG_SUFFIX_RE = re.compile(
  r"\t+\s*(?:\\')?(?:[kK]{2,3}[a-zA-Z0-9\-]+|\d+[a-zA-Z0-9\-]*(?:\s+[a-zA-Z]+)?)'?\\?'?\s*$"
)
_TAG_PREFIX_RE = re.compile(r"^(\d{1,3}[a-zA-Z]{0,2})(?:\s*\t|\s+)(?=\S)")
_COLOPHON_START_RE = re.compile(
  r"^\s*(?:॥\s*)?(?:इति\s+\S*(?:महा|माहा|मेहा|मद्भगवद्गीता|भगवद्गीता|आदि|सभा|अरण्य|वन|विराट|उद्योग|भीष्म|द्रोण|कर्ण|शल्य|सौप्तिक|स्त्री|शान्ति|अनुशासन|अश्वमेध|आश्रमवासिक|मौसल|महाप्रस्थानिक|स्वर्गारोहण)|॥\s*\S+पर्व\s+समाप्तम्)"
)
_NOTES_LINE_RE = re.compile(r"^\s*\*?(?:KK)?-?\d+-\d+-[\d*]+")
_NOTE_SPLIT_RE = re.compile(r"(?:(?<=^)|(?<=॥)|(?<=।))\s*(\*?(?:KK)?-?\d+-\d+-([\d*]+)(?:-\d+)?\s+)")
_SPEAKER_RE = regex.compile(
  r"^(?:\(\s*)?[\u0900-\u097f\s\-–—]{1,45}(?:उवाच|ोवाच|्युवाच|रुवाच|नुवाच|उषाच|ऊचुः|उचुः|्यूचुः|ऊचतुः|वूचतुः|सूतः|ऋषयः)\s*[।॥]?\s*$"
)
_ENDS_VERSE_NUM_RE = re.compile(r"॥\s*[0-9०-९]+\s*॥(?:\s*\+\+\+\(.*?\)\+\+\+)?\s*$")


def _extract_verse_num_from_tag(tag: str) -> int | None:
  tag = tag.strip()
  if m_kk_compact := re.fullmatch(r"(?:\\')?[kK]{2,3}\d*(\d{3})[a-zA-Z]*", tag):
    return int(m_kk_compact.group(1))
  if m_swapped := re.search(r"-(\d+)[a-zA-Z]+(\d+)$", tag):
    return int(m_swapped.group(1) + m_swapped.group(2))
  m = re.search(r"(\d+)[a-zA-Z]*$", tag)
  if m:
    # For KK03-11-229-001a, regex gets 001; for 001a gets 001
    return int(m.group(1))
  return None


def _preclean_lines(raw_text: str) -> list[str]:
  body = _FRONTMATTER_RE.sub("", raw_text)
  body = body.replace("\r\n", "\n").replace("\r", "\n")
  out: list[str] = []
  for ln in body.splitlines():
    # Normalize prefix-tabbed tags: "KK03-02-033-001  \tTEXT", "\t\tKK04-...\tTEXT", or "\t\t058c\tTEXT" -> "TEXT\tTAG"
    m_pre_tab = re.match(
      r"^\s*(?:(?:\\')?[kK]{2,3}[a-zA-Z0-9\-]+|\t+\d+[a-zA-Z0-9\-]*)\s*\t+\s*(.*\S.*)$",
      ln,
    )
    if m_pre_tab and re.search(r"[\u0900-\u097f]", m_pre_tab.group(1)):
      m_split_pre = re.match(
        r"^\s*((?:\\')?[kK]{2,3}[a-zA-Z0-9\-]+|\d+[a-zA-Z0-9\-]*)\s*\t+\s*(.*\S.*)$",
        ln.lstrip("\t "),
      )
      if m_split_pre:
        tag_part = re.sub(r"^\\'", "", m_split_pre.group(1).strip())
        txt_part = re.sub(r"\t+\s*$", "", m_split_pre.group(2).rstrip())
        out.append(f"{txt_part}\t{tag_part}")
        continue
    # Strip leading tabs on note or regular lines
    if ln.startswith("\t") and re.match(r"^\s*\*?(?:KK)?-?\d+-\d+-[\d*]+", ln.lstrip("\t ")):
      ln = ln.lstrip("\t ")
    # Split double lines joined with \tTAG\tTEXT
    m_double = re.match(r"^(.*?\t\s*(?:\\')?(?:[kK]{2,3}[a-zA-Z0-9\-]+|\d+[a-zA-Z0-9\-]*)'?)\t+(.*)$", ln)
    if m_double and re.search(r"[\u0900-\u097f]", m_double.group(2)):
      out.append(m_double.group(1))
      ln2 = m_double.group(2)
      # check if ln2 ends with glued digit tag like '015c  '
      ln2 = re.sub(r"([।॥][^।॥\t]*?)(\d{3}[a-zA-Z]?)\s*$", r"\1\t\2", ln2)
      out.append(ln2)
    else:
      out.append(ln)
  cleaned: list[str] = []
  for ln in out:
    # Drop stray empty incomplete KK line (e.g., 13/039.md '\tkk-13-01-038-0')
    if re.fullmatch(r"\s*kk-\d+-\d+-\d+-\d*\s*", ln):
      continue
    # Strip inline trailing stray kk tag glued to verse end without tab (e.g. '॥kk-13-01-038-0')
    ln = re.sub(r"(?<=[।॥\s])kk-\d+-\d+-\d+-\d*\s*$", "", ln).rstrip()
    # Clean \' artifact around quotes/tags
    ln = re.sub(r"\\'(?=[kK]{2})", "", ln)
    ln = ln.replace("\\'", "'")
    ln = re.sub(r"॥\s+॥(?=\s*(?:\t|$))", "॥", ln)
    cleaned.append(ln)
  return cleaned


def _parse_notes_block(notes_text: str) -> tuple[dict[int, list[str]], list[str], str]:
  """Parse trailing Kumbhakonam commentary notes into per-verse ``टीका`` lists,
  unnumbered/general notes, and optional closing ``टीका (समाप्तिः)``."""
  if not notes_text.strip():
    return {}, [], ""
  # Strip any stray trailing tab-tags on note lines (e.g. 01/222)
  notes_text = "\n".join(_TAG_SUFFIX_RE.sub("", re.sub(r"\t+\s*$", "", ln)).strip()
                         for ln in notes_text.splitlines() if ln.strip())
  # Extract closing इति टिप्पणे ...ध्यायः ॥ N ॥ or trailing ...ऽध्यायः ॥ N ॥
  tika_colophon = ""
  m_tc = re.search(
    r"(?:इति\s+टिप्पणे\s+[^\n]+|(?:(?<=॥)|(?<=।))\s*[^\s॥]+ऽध्यायः\s*(?:\*\))?\s*॥\s*\d+\s*॥)\s*$",
    notes_text.strip(),
  )
  if m_tc:
    tika_colophon = m_tc.group(0).strip()
    notes_text = notes_text[:m_tc.start()].strip()

  # Tokenize entries starting at P-A-V (or *P-A-V / -A-V / KKPP-AA-V)
  entry_pat = re.compile(r"(?:^|(?<=॥)|(?<=।)|(?<=\s))(\*?(?:KK)?-?\d+-\d+-([\d*]+)(?:-\d+)?(?:\s+|(?=[^\d\-\s])))")
  matches = list(entry_pat.finditer(notes_text))
  if not matches:
    return {}, [notes_text.strip()] if notes_text.strip() else [], tika_colophon

  verse_notes: dict[int, list[str]] = {}
  general_notes: list[str] = []
  prefix_txt = notes_text[:matches[0].start()].strip()
  if prefix_txt:
    general_notes.append(prefix_txt)

  for idx, m in enumerate(matches):
    start = m.start()
    end = matches[idx + 1].start() if idx + 1 < len(matches) else len(notes_text)
    chunk = notes_text[start:end].strip()
    v_str = m.group(2)
    if v_str.isdigit():
      v_num = int(v_str)
      verse_notes.setdefault(v_num, []).append(chunk)
    else:
      general_notes.append(chunk)

  return verse_notes, general_notes, tika_colophon


def _split_km_sections(lines: list[str]) -> tuple[list[str], list[str], list[str], list[str], list[str], str]:
  """Partition lines into (pre_links, bhagasuchana, vishaya, body_lines, colophon_lines, notes_text)."""
  # Find start of notes / colophon
  note_start_idx = len(lines)
  colophon_start_idx = len(lines)
  for idx, ln in enumerate(lines):
    s = ln.strip()
    if not s:
      continue
    if idx > 2 and _NOTES_LINE_RE.match(s):
      note_start_idx = idx
      break
  # Scan backwards or from top for first colophon line
  for idx in range(len(lines) - 1, -1, -1):
    if idx >= note_start_idx:
      continue
    s = lines[idx].strip()
    if _COLOPHON_START_RE.match(s):
      colophon_start_idx = idx
    elif colophon_start_idx < len(lines) and idx < colophon_start_idx:
      # Keep scanning up only across contiguous colophon lines (e.g. Gita double colophon)
      if s == "":
        continue
      break

  # Handle special post-colophon notes that precede note_start_idx or exist without P-A-V
  body_end = min(colophon_start_idx, note_start_idx)
  colophon_lines: list[str] = []
  notes_lines: list[str] = []
  if colophon_start_idx < note_start_idx:
    for idx in range(colophon_start_idx, note_start_idx):
      s = lines[idx].strip()
      if not s:
        continue
      if (
        _COLOPHON_START_RE.match(s)
        or "भविष्यति" in s
        or "तस्यायमाद्यः" in s
        or re.match(r"^॥\s*\S+पर्व\s+समाप्तम्", s)
        or (colophon_lines and any("भविष्यति" in x or "तस्यायमाद्यः" in x for x in colophon_lines))
      ):
        s_clean = re.sub(r"\t+[^\n]*$", "", s).rstrip()
        colophon_lines.append(s_clean)
      else:
        notes_lines.append(s)
  if note_start_idx < len(lines):
    notes_lines.extend(l.strip() for l in lines[note_start_idx:] if l.strip())

  # Partition top header lines before body
  pre_links: list[str] = []
  bhagasuchana: list[str] = []
  vishaya: list[str] = []
  namaskara: list[str] = []

  i = 0
  while i < body_end:
    s = lines[i].strip()
    if not s:
      i += 1
      continue
    if s.startswith("- [") or re.match(r"^-\s+\S+पाठे\s+", s):
      pre_links.append(s)
      i += 1
      continue
    if "\t" in lines[i] or _TAG_PREFIX_RE.match(s) or _SPEAKER_RE.match(s) or s.startswith(("##", "<div")):
      break
    # Check if this is a verse line (even in no-tab chapters)
    if re.search(r"^(?:नारायणं नमस्कृत्य|ओं नमो भगवते|लोमहर्षणपुत्र|किंशीलः|धृतराष्ट्र|ततो )", s):
      break
    if "वेदव्यासाय नमः" in s or "परमात्मने नमः" in s or "गणेशाय नमः" in s or re.fullmatch(r"(?:॥\s*)?(?:श्रीः|ॐ|शुभमस्तु)(?:\s*॥)?", s):
      namaskara.append(s)
      i += 1
      continue
    if re.match(r"^(?:अध्यायः|\(?\s*अथ\s+\S+पर्व|\(?\S+?पर्व|शान्तिपर्व|अरण्यपर्व|विराटपर्व|उद्योगपर्व|भीष्मपर्व|द्रोणपर्व|कर्णपर्व|शल्यपर्व|सौप्तिकपर्व|स्त्रीपर्व|अनुशासनपर्व|अश्वमेधपर्व|आश्रमवासिकपर्व|मौसलपर्व|महाप्रस्थानिकपर्व|स्वर्गारोहणपर्व|\S+ोऽध्यायः)", s):
      bhagasuchana.append(s)
      i += 1
      continue
    # Subject summary line (anukramanika of chapter, usually ends with ॥ N ॥)
    if not vishaya and len(bhagasuchana) >= 1 and (
      "॥" in s or s.startswith("*") or "प्रति" in s or "कथनम्" in s or "वर्णनम्" in s or "प्रस्तावः" in s
    ):
      vishaya.append(s)
      i += 1
      continue
    # Continuation of vishaya (rare multi-line summary before first verse)
    if vishaya and not _SPEAKER_RE.match(s) and ("॥ 2" in s or "॥ 3" in s or s.endswith("॥")):
      if len(s) > 40 and not s.endswith(("।", "॥")):
        break
      if re.search(r"॥\s*[1-9]\s*॥", s):
        vishaya.append(s)
        i += 1
        continue
    break

  # Stash namaskara inside bhagasuchana tuple? Keep separate via return value or prepend special marker
  if namaskara:
    bhagasuchana.extend(f"__NAMASKARA__:{x}" for x in namaskara)
  return pre_links, bhagasuchana, vishaya, lines[i:body_end], colophon_lines, "\n".join(notes_lines)


def _strip_line_tag(ln: str) -> tuple[str, int | None]:
  """Strip trailing or leading verse-ID tag from a single body line."""
  m_suf = _TAG_SUFFIX_RE.search(ln)
  if m_suf:
    v = _extract_verse_num_from_tag(m_suf.group(0))
    txt = ln[:m_suf.start()].rstrip()
    return txt, v
  # Strip stray empty trailing tab
  ln = re.sub(r"\t+\s*$", "", ln)
  # Check prefix tag '001a\ttext' or '001a text' or '001 ॥ जनमेजय उवाच ।'
  m_pre = re.match(r"^(\d{1,3}[a-zA-Z]{0,2})(?:\s*\t+\s*|\s+(?:॥\s*)?)(?=\S)", ln.lstrip())
  if m_pre:
    v = _extract_verse_num_from_tag(m_pre.group(1))
    txt = ln.lstrip()[m_pre.end():].rstrip()
    return txt, v
  # Replace mid-line tabs with single space
  ln = re.sub(r"\t+", " ", ln).rstrip()
  return ln, None


def _is_metrical_subrun(lines: list[str]) -> bool:
  """Return True if an even-length list of `॥`-ended lines forms metrical couplets."""
  if len(lines) < 2 or len(lines) % 2 != 0:
    return False
  for ln in lines:
    s = ln.strip().strip('"').strip("'")
    if not s.endswith("॥") or "।" in s or _SPEAKER_RE.match(s):
      return False
  for k in range(0, len(lines), 2):
    a = lines[k].strip().strip('"').strip("'")
    b = lines[k + 1].strip().strip('"').strip("'")
    va = block_splitter._akshara_count(a)
    vb = block_splitter._akshara_count(b)
    if min(va, vb) < 14 or abs(va - vb) > 4:
      return False
    if not block_splitter._is_metrical_pair(a, b):
      return False
  return True


def _split_untagged_chunk(
  chunk_lines: list[str],
  *,
  is_split_subfile: bool,
  seq_counter: int,
) -> tuple[list[tuple[str, object]], int]:
  """Split an untagged prose/metrical chunk per blank-line paragraph."""
  items: list[tuple[str, object]] = []
  # Split cleanly at blank-line boundaries so prose stanzas/paragraphs never merge across them
  paras: list[list[str]] = []
  cur_p: list[str] = []
  for ln in chunk_lines:
    s = ln.strip()
    if not s:
      if cur_p:
        paras.append(cur_p)
        cur_p = []
    else:
      cur_p.append(s)
  if cur_p:
    paras.append(cur_p)

  def _emit_block_splitter(sub_lines: list[str]) -> None:
    nonlocal seq_counter
    if not sub_lines:
      return
    segs = block_splitter.split_into_danda_segments("\n".join(sub_lines))
    units = block_splitter._group_units_with_flags(segs, use_local_hyphenator=False)
    for unit_txt, is_verse in units:
      unit_txt = unit_txt.strip()
      if not unit_txt:
        continue
      m_vn = re.search(r"॥\s*([0-9०-९]+)\s*॥\s*$", unit_txt)
      if m_vn:
        v_num: int | None = int(m_vn.group(1).translate(DEV_TO_ASCII))
      elif is_split_subfile:
        v_num = None
      else:
        v_num = seq_counter
        seq_counter += 1
      items.append(("unit", (v_num, unit_txt, is_verse)))

  def _emit_metrical_pairs(pair_lines: list[str]) -> None:
    nonlocal seq_counter
    for k in range(0, len(pair_lines), 2):
      unit_txt = f"{pair_lines[k]}  \n{pair_lines[k + 1]}"
      m_vn = re.search(r"॥\s*([0-9०-९]+)\s*॥\s*$", unit_txt)
      if m_vn:
        v_num: int | None = int(m_vn.group(1).translate(DEV_TO_ASCII))
      elif is_split_subfile:
        v_num = None
      else:
        v_num = seq_counter
        seq_counter += 1
      items.append(("unit", (v_num, unit_txt, True)))

  for p_lines in paras:
    if _is_metrical_subrun(p_lines):
      _emit_metrical_pairs(p_lines)
      continue
    # Check for an even-length metrical tail of >= 4 lines (e.g. quoted Triṣṭubh stuti after prose intro)
    metrical_tail_start: int | None = None
    if len(p_lines) >= 5:
      for start_idx in range(1, len(p_lines) - 3):
        if _is_metrical_subrun(p_lines[start_idx:]):
          metrical_tail_start = start_idx
          break
    if metrical_tail_start is not None:
      _emit_block_splitter(p_lines[:metrical_tail_start])
      _emit_metrical_pairs(p_lines[metrical_tail_start:])
    else:
      _emit_block_splitter(p_lines)

  return items, seq_counter


def _group_body_units(
  body_lines: list[str],
  *,
  is_split_subfile: bool = False,
) -> list[tuple[str, object]]:
  """Group body lines into ``('heading'|'include'|'unit', payload)`` items.

  Handles overwhelmingly-tagged chapters, unnumbered `।`/`॥` chapters,
  mixed tagged+untagged split subfiles (e.g. `02_uttanka-shixA.md`), and prose.
  For ``'unit'``, payload is ``(v_num: int | None, text: str, is_verse: bool)``.
  """
  parsed_lines = [_strip_line_tag(ln) for ln in body_lines]
  non_ctrl = [txt.strip() for txt, _ in parsed_lines if txt.strip() and not txt.strip().startswith(("#", "<div"))]
  tagged_cnt = sum(1 for txt, v in parsed_lines if v is not None and txt.strip())
  mostly_tagged = tagged_cnt >= 2 and tagged_cnt >= 0.45 * max(1, len(non_ctrl))

  items: list[tuple[str, object]] = []

  if mostly_tagged:
    pending_speakers: list[str] = []
    cur_v: int | None = None
    cur_lines: list[str] = []

    def _flush(next_v: int | None = None):
      nonlocal cur_v, cur_lines
      if not cur_lines:
        return
      dd_in_block = sum(1 for x in cur_lines[:-1] if x.endswith("॥") and not _SPEAKER_RE.match(x))
      if len(cur_lines) >= 6 and dd_in_block >= 2:
        sub_buf: list[str] = []
        sub_v = cur_v or 1
        for x in cur_lines:
          sub_buf.append(x)
          if x.endswith("॥") and not _SPEAKER_RE.match(x):
            items.append(("unit", (sub_v, "  \n".join(sub_buf), len(sub_buf) >= 2)))
            sub_buf.clear()
            sub_v += 1
        if sub_buf:
          if next_v is not None and not _SPEAKER_RE.match(sub_buf[0]):
            pending_speakers.extend(sub_buf)
          else:
            items.append(("unit", (sub_v, "  \n".join(sub_buf), len(sub_buf) >= 2)))
        cur_v = None
        cur_lines = []
        return
      joined = "  \n".join(cur_lines)
      is_verse = len(cur_lines) >= 2 and any("।" in x or "॥" in x for x in cur_lines)
      items.append(("unit", (cur_v, joined, is_verse)))
      cur_v = None
      cur_lines = []

    for txt, v in parsed_lines:
      s = txt.strip()
      if not s:
        continue
      if s.startswith("#"):
        _flush()
        if pending_speakers:
          items.append(("unit", (None, "  \n".join(pending_speakers), False)))
          pending_speakers.clear()
        items.append(("heading", s))
        continue
      if s.startswith("<div"):
        _flush()
        if pending_speakers:
          items.append(("unit", (None, "  \n".join(pending_speakers), False)))
          pending_speakers.clear()
        items.append(("include", s))
        continue
      if v is None and _SPEAKER_RE.match(s) and not cur_lines:
        pending_speakers.append(s)
        continue
      if v is not None and cur_v is not None and v != cur_v:
        _flush(next_v=v)
      if pending_speakers:
        cur_lines.extend(pending_speakers)
        pending_speakers.clear()
      if cur_v is None:
        cur_v = v
      cur_lines.append(s)

    _flush()
    if pending_speakers:
      items.append(("unit", (None, "  \n".join(pending_speakers), False)))
    return items

  # Check if unnumbered verse chapter uses alternating । / ॥ (e.g. 05/164, 06/061..122, 13/217)
  sd_cnt = sum(1 for x in non_ctrl if x.endswith("।") and not _SPEAKER_RE.match(x))
  dd_cnt = sum(1 for x in non_ctrl if x.endswith("॥"))
  if not is_split_subfile and tagged_cnt == 0 and sd_cnt >= 3 and dd_cnt >= 3:
    seq_counter = 1
    buf_lines: list[str] = []

    def _flush_dd():
      nonlocal seq_counter
      if not buf_lines:
        return
      joined = "  \n".join(buf_lines)
      buf_lines.clear()
      m_vn = re.search(r"॥\s*([0-9०-९]+)\s*॥\s*$", joined)
      v_num = int(m_vn.group(1).translate(DEV_TO_ASCII)) if m_vn else seq_counter
      seq_counter += 1
      items.append(("unit", (v_num, joined, True)))

    for txt, _ in parsed_lines:
      s = txt.strip()
      if not s:
        continue
      if s.startswith("#"):
        _flush_dd()
        items.append(("heading", s))
        continue
      if s.startswith("<div"):
        _flush_dd()
        items.append(("include", s))
        continue
      buf_lines.append(s)
      if s.endswith("॥") and not _SPEAKER_RE.match(s):
        _flush_dd()
    _flush_dd()
    return items

  # Mixed tagged/untagged & untagged prose/verse handling (e.g. 01/003 split files)
  untagged_buf: list[str] = []
  seq_counter = 1

  def _flush_untagged():
    nonlocal untagged_buf, seq_counter
    if not untagged_buf:
      return
    sub_items, seq_counter = _split_untagged_chunk(
      untagged_buf, is_split_subfile=is_split_subfile, seq_counter=seq_counter
    )
    items.extend(sub_items)
    untagged_buf = []

  idx = 0
  n_lines = len(parsed_lines)
  while idx < n_lines:
    txt, v = parsed_lines[idx]
    s = txt.strip()
    if not s:
      if untagged_buf:
        untagged_buf.append("")
      idx += 1
      continue
    if s.startswith("#"):
      _flush_untagged()
      items.append(("heading", s))
      idx += 1
      continue
    if s.startswith("<div"):
      _flush_untagged()
      items.append(("include", s))
      idx += 1
      continue
    if v is not None:
      # Check if an immediately preceding untagged speaker line belongs to this tagged verse
      speaker_prefix: list[str] = []
      if untagged_buf and not untagged_buf[-1].strip() and len(untagged_buf) >= 2 and _SPEAKER_RE.match(untagged_buf[-2].strip()):
        untagged_buf.pop()
        speaker_prefix.append(untagged_buf.pop().strip())
      elif untagged_buf and _SPEAKER_RE.match(untagged_buf[-1].strip()):
        speaker_prefix.append(untagged_buf.pop().strip())
      _flush_untagged()
      cur_v = v
      t_lines = speaker_prefix + [s]
      idx += 1
      while idx < n_lines:
        nxt_txt, nxt_v = parsed_lines[idx]
        nxt_s = nxt_txt.strip()
        if not nxt_s:
          idx += 1
          continue
        if nxt_v == cur_v:
          t_lines.append(nxt_s)
          idx += 1
        else:
          break
      is_verse = len(t_lines) >= 2 and any("।" in x or "॥" in x for x in t_lines)
      items.append(("unit", (cur_v, "  \n".join(t_lines), is_verse)))
      continue
    untagged_buf.append(s)
    idx += 1

  _flush_untagged()
  return items


def _match_split_notes_by_raw_verses(
  items: list[tuple[str, object]],
  km_raw_text: str,
  verse_notes: dict[int, list[str]],
  *,
  already_used_vs: set[int] | None = None,
) -> tuple[dict[int, list[str]], set[int]]:
  """Map unplaced ``verse_notes`` onto unnumbered (``v_num is None``) split subfile
  blocks (e.g. ``01/003`` subfiles) by normalized Devanagari overlap."""
  used = already_used_vs or set()
  raw_lines = _preclean_lines(km_raw_text)
  _, _, _, raw_body, _, _ = _split_km_sections(raw_lines)
  raw_items = _group_body_units(raw_body, is_split_subfile=False)
  km_verse_ng: dict[int, frozenset[str]] = {}
  for kind, payload in raw_items:
    if kind == "unit":
      vn, txt, _ = payload  # type: ignore[misc]
      if vn is not None:
        km_verse_ng[vn] = _ngrams(txt, n=5)

  block_ngs: list[tuple[int, frozenset[str]]] = []
  for item_idx, (kind, payload) in enumerate(items):
    if kind == "unit":
      vn, txt, _ = payload  # type: ignore[misc]
      if vn is None:
        block_ngs.append((item_idx, _ngrams(txt, n=5)))

  notes_by_item_idx: dict[int, list[str]] = {}
  matched_vs: set[int] = set()
  for vn, n_list in verse_notes.items():
    if vn in used:
      continue
    v_ng = km_verse_ng.get(vn)
    if not v_ng or not block_ngs:
      continue
    best_idx, best_sc = max(
      ((b_idx, _jaccard_overlap(v_ng, b_ng)) for b_idx, b_ng in block_ngs),
      key=lambda x: x[1],
    )
    if best_sc >= 0.45:
      notes_by_item_idx.setdefault(best_idx, []).extend(n_list)
      matched_vs.add(vn)
  return notes_by_item_idx, matched_vs


def _ensure_verse_number(text: str, v_num: int | None) -> str:
  if v_num is None or _ENDS_VERSE_NUM_RE.search(text):
    return text
  dev_n = to_dev_digits(v_num)
  stripped = text.rstrip()
  if stripped.endswith("॥"):
    return f"{stripped[:-1].rstrip()} ॥ {dev_n} ॥"
  if stripped.endswith("।"):
    return f"{stripped} ॥ {dev_n} ॥"
  return f"{stripped} ॥ {dev_n} ॥"


def _norm_sanskrit_no_hyphen(text: str) -> str:
  """Normalize Sanskrit text via SLP1 ignoring whitespace, hyphens, annotations, and nasals."""
  cleaned = _ANNO_RE.sub("", text)
  slp = sanscript.transliterate(cleaned, sanscript.DEVANAGARI, sanscript.SLP1)
  slp = re.sub(r"[\s\-।॥|.]+", "", slp)
  return re.sub(r"[MNnYm]", "M", slp)


def _extract_km_raw_unit_map(km_raw_text: str) -> dict[int, str]:
  """Extract raw unhyphenated verse/unit text keyed by verse number from ``km_raw_text``."""
  if not km_raw_text:
    return {}
  raw_lines = _preclean_lines(km_raw_text)
  _, _, _, raw_body, _, _ = _split_km_sections(raw_lines)
  raw_items = _group_body_units(raw_body, is_split_subfile=False)
  out: dict[int, str] = {}
  for kind, payload in raw_items:
    if kind == "unit":
      vn, txt, _ = payload  # type: ignore[misc]
      if vn is not None and vn not in out:
        out[vn] = txt
  return out


def convert_chapter_text(
  source_text: str,
  *,
  title: str,
  extra_notes_raw: str = "",
  km_raw_text: str = "",
  suppress_top_headers: bool = False,
  exclude_note_vs: set[int] | None = None,
) -> str:
  """Convert a single Kumbhakonam chapter (or curated split) to ``sarva-prastutiH`` format."""
  lines = _preclean_lines(source_text)
  pre_links, bhagasuchana_raw, vishaya, body_lines, colophon_lines, notes_text = _split_km_sections(lines)
  if extra_notes_raw and not notes_text:
    notes_text = extra_notes_raw

  verse_notes, general_notes, tika_colophon = _parse_notes_block(notes_text)
  bhagasuchana = [x for x in bhagasuchana_raw if not x.startswith("__NAMASKARA__:")]
  namaskara = [x.split(":", 1)[1] for x in bhagasuchana_raw if x.startswith("__NAMASKARA__:")]

  items = _group_body_units(body_lines, is_split_subfile=suppress_top_headers)

  # Collect present verse IDs so unplaced notes from split files aren't dropped on _index/subfiles
  present_v_nums = {
    payload[0] for kind, payload in items if kind == "unit" and payload[0] is not None
  }
  unnumbered_split_notes: dict[int, list[str]] = {}
  if suppress_top_headers and km_raw_text and verse_notes:
    has_untagged_units = any(kind == "unit" and payload[0] is None for kind, payload in items)
    if has_untagged_units:
      unnumbered_split_notes, _ = _match_split_notes_by_raw_verses(
        items, km_raw_text, verse_notes, already_used_vs=present_v_nums
      )

  raw_mula_map = (
    _extract_km_raw_unit_map(km_raw_text)
    if (km_raw_text and not suppress_top_headers)
    else {}
  )

  out_parts: list[str] = [f'+++\ntitle = "{title}"\nunicode_script = "devanagari"\n+++\n']

  if pre_links:
    out_parts.append("\n".join(pre_links))

  if not suppress_top_headers and (bhagasuchana or vishaya or namaskara):
    top_blocks: list[str] = []
    if namaskara:
      top_blocks.append("<details><summary>नमस्कारः</summary>\n\n" + "  \n".join(namaskara) + "\n</details>")
    if bhagasuchana:
      top_blocks.append("<details><summary>भागसूचना</summary>\n\n" + "  \n".join(bhagasuchana) + "\n</details>")
    if vishaya:
      top_blocks.append("<details><summary>विषयः</summary>\n\n" + "  \n".join(vishaya) + "\n</details>")
    out_parts.append("<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(top_blocks) + "\n</details>")

  used_note_vs: set[int] = set()
  excluded_vs = exclude_note_vs or set()
  for item_idx, (kind, payload) in enumerate(items):
    if kind == "heading":
      out_parts.append(str(payload))
    elif kind == "include":
      inc = str(payload)
      # Fix broken hyphenated URLs in 003_pauSha-parva/_index.md
      inc = (
        inc.replace('url="01-dhaumya-shixA/"', 'url="01_dhaumya-shixA/"')
        .replace('url="02-uttanka-shixA/"', 'url="02_uttanka-shixA/"')
        .replace('url="03-sarpasatrachodanA/"', 'url="03_sarpasatrachodanA/"')
      )
      out_parts.append(inc)
    elif kind == "unit":
      v_num, unit_txt, is_verse = payload  # type: ignore[misc]
      if not regex.search(r"[\u0900-\u097f]", unit_txt):
        continue
      unit_numbered = _ensure_verse_number(unit_txt, v_num)
      mula_source = unit_numbered
      if (
        v_num is not None
        and v_num in raw_mula_map
        and ("-" in unit_txt or "+++(" in unit_txt)
        and _norm_sanskrit_no_hyphen(raw_mula_map[v_num]) == _norm_sanskrit_no_hyphen(unit_txt)
      ):
        mula_source = _ensure_verse_number(raw_mula_map[v_num], v_num)
      mula_txt = regex.sub(r"[ \t]{2,}(?=\S)", " ", _ANNO_RE.sub("", mula_source))
      mula_txt = "\n".join(ln.rstrip() + "  " if idx < len(mula_txt.splitlines()) - 1 else ln.rstrip()
                           for idx, ln in enumerate(mula_txt.splitlines()))
      vp_txt = hyphene(unit_numbered, clause_newlines=(not is_verse))
      vp_txt = "\n".join(ln.rstrip() + "  " if idx < len(vp_txt.splitlines()) - 1 else ln.rstrip()
                         for idx, ln in enumerate(vp_txt.splitlines()))

      inner_tika: list[str] = [f"<details><summary>मूलम्</summary>\n\n{mula_txt}\n</details>"]
      matched_notes: list[str] = []
      if v_num is not None and v_num in verse_notes and v_num not in used_note_vs:
        used_note_vs.add(v_num)
        matched_notes = verse_notes[v_num]
      elif item_idx in unnumbered_split_notes:
        matched_notes = unnumbered_split_notes[item_idx]

      if matched_notes:
        tika_body = "\n\n".join(matched_notes)
        inner_tika.append(f"<details><summary>टीका</summary>\n\n{tika_body}\n</details>")

      cluster = (
        f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp_txt}\n</details>\n\n"
        f"<details><summary>सर्वाष् टीकाः</summary>\n\n"
        + "\n\n".join(inner_tika)
        + "\n</details>"
      )
      out_parts.append(cluster)

  # Closing colophon + remaining unattached notes (only on full chapter or split _index.md)
  end_blocks: list[str] = []
  if colophon_lines:
    end_blocks.append("<details><summary>मूलम् (समाप्तिः)</summary>\n\n" + "  \n".join(colophon_lines) + "\n</details>")
  if not suppress_top_headers:
    leftover_notes = []
    for vn in sorted(verse_notes):
      if vn not in used_note_vs and vn not in excluded_vs and (not present_v_nums or vn not in present_v_nums):
        leftover_notes.extend(verse_notes[vn])
    leftover_notes.extend(general_notes)
    if leftover_notes:
      end_blocks.append("<details><summary>टीका</summary>\n\n" + "\n\n".join(leftover_notes) + "\n</details>")
    if tika_colophon:
      end_blocks.append("<details><summary>टीका (समाप्तिः)</summary>\n\n" + tika_colophon + "\n</details>")
  if end_blocks:
    out_parts.append("<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(end_blocks) + "\n</details>")

  # Handle empty chapters cleanly
  if len(out_parts) == 1:
    out_parts.append("<details><summary>विश्वास-टिप्पनी</summary>\n\nमूलपाठः कुम्भकोण-अङ्कीकृत-प्रतौ रिक्तः ।\n</details>")

  return "\n\n".join(out_parts).rstrip() + "\n"


def _extract_raw_pav_notes_from_km(km_path: Path) -> str:
  lines = _preclean_lines(km_path.read_text(encoding="utf-8"))
  _, _, _, _, _, notes_text = _split_km_sections(lines)
  return notes_text


def _collect_split_sibling_used_vs(plan: list[ChapterPlanItem]) -> dict[str, list[int]]:
  """Collect verse numbers placed in sibling curated split subfiles so the parent split
  ``_index.md`` does not duplicate them in leftover notes."""
  sub_items_by_group: dict[str, list[ChapterPlanItem]] = {}
  idx_dest_by_group: dict[str, str] = {}
  for item in plan:
    if not item.is_curated_split:
      continue
    grp = f"{item.pv}-{item.ch}"
    if item.dest_rel_path.endswith("_index.md"):
      idx_dest_by_group[grp] = item.dest_rel_path
    else:
      sub_items_by_group.setdefault(grp, []).append(item)

  excluded_by_dest: dict[str, list[int]] = {}
  for grp, idx_dest in idx_dest_by_group.items():
    used_vs: set[int] = set()
    siblings = sub_items_by_group.get(grp, [])
    if not siblings:
      continue
    km_raw_txt = siblings[0].km_raw_path.read_text(encoding="utf-8")
    verse_notes, _, _ = _parse_notes_block(_extract_raw_pav_notes_from_km(siblings[0].km_raw_path))
    for sib in siblings:
      src_txt = sib.source_path.read_text(encoding="utf-8")
      _, _, _, body_lines, _, _ = _split_km_sections(_preclean_lines(src_txt))
      items = _group_body_units(body_lines, is_split_subfile=True)
      present = {payload[0] for kind, payload in items if kind == "unit" and payload[0] is not None}
      used_vs.update(present)
      if verse_notes:
        _, matched_vs = _match_split_notes_by_raw_verses(
          items, km_raw_txt, verse_notes, already_used_vs=present
        )
        used_vs.update(matched_vs)
    excluded_by_dest[idx_dest] = sorted(used_vs)
  return excluded_by_dest


def _convert_worker(task: tuple[str, str, str, str, bool, tuple[int, ...]]) -> tuple[str, bool]:
  src_path_s, km_raw_s, dest_path_s, title, is_split_sub, excluded_tup = task
  src_p = Path(src_path_s)
  km_raw_p = Path(km_raw_s)
  dest_p = Path(dest_path_s)

  src_txt = src_p.read_text(encoding="utf-8") if src_p.is_file() else ""
  extra_notes = ""
  km_raw_txt = ""
  if src_p != km_raw_p:
    km_raw_txt = km_raw_p.read_text(encoding="utf-8")
    extra_notes = _extract_raw_pav_notes_from_km(km_raw_p)

  out_txt = convert_chapter_text(
    src_txt,
    title=title,
    extra_notes_raw=extra_notes,
    km_raw_text=km_raw_txt,
    suppress_top_headers=is_split_sub,
    exclude_note_vs=set(excluded_tup) if excluded_tup else None,
  )
  dest_p.parent.mkdir(parents=True, exist_ok=True)
  dest_p.write_text(out_txt, encoding="utf-8")
  return dest_path_s, details_common.has_balanced_details(out_txt)


def run_pipeline(
  *,
  target_dir: Path = TARGET_SARVA_DIR,
  sheet_csv_path: str | Path | None = None,
  max_workers: int = 8,
  dry_run: bool = False,
  cleanup_old: bool = False,
  limit: int | None = None,
) -> dict[str, int]:
  """Execute the full conversion & merge into ``kumbhakoNam/sarva-prastutiH/``."""
  plan = build_chapter_plan(sheet_csv_path=sheet_csv_path)
  if limit is not None:
    plan = plan[:limit]

  dest_paths = [p.dest_rel_path for p in plan]
  assert len(dest_paths) == len(set(dest_paths)), "Destination path collision detected!"

  if dry_run:
    logger.info("Dry run: %d files planned under %s", len(plan), target_dir)
    return {"planned": len(plan), "written": 0, "unbalanced": 0}

  target_dir = Path(target_dir)
  target_dir.mkdir(parents=True, exist_ok=True)
  # Create sarva-prastutiH/_index.md
  root_idx = target_dir / "_index.md"
  root_idx.write_text('+++\ntitle = "+सर्व-प्रस्तुतिः"\nunicode_script = "devanagari"\n+++\n', encoding="utf-8")

  # Write explicit directory _index.md titles from plan
  written_dirs: set[str] = set()
  for item in plan:
    for rel_dir, d_title in item.dir_titles.items():
      if rel_dir not in written_dirs:
        written_dirs.add(rel_dir)
        idx_p = target_dir / rel_dir / "_index.md"
        idx_p.parent.mkdir(parents=True, exist_ok=True)
        if not idx_p.exists() and not any(
          p.dest_rel_path == f"{rel_dir}/_index.md" for p in plan
        ):
          idx_p.write_text(f'+++\ntitle = "{d_title}"\n+++\n', encoding="utf-8")

  excluded_by_dest = _collect_split_sibling_used_vs(plan)
  tasks = [
    (
      str(item.source_path),
      str(item.km_raw_path),
      str(target_dir / item.dest_rel_path),
      item.title,
      item.is_curated_split and not item.dest_rel_path.endswith("_index.md"),
      tuple(excluded_by_dest.get(item.dest_rel_path, ())),
    )
    for item in plan
  ]

  unbalanced = 0
  written = 0
  with ProcessPoolExecutor(max_workers=max_workers) as ex:
    for dest_s, ok in ex.map(_convert_worker, tasks, chunksize=16):
      written += 1
      if not ok:
        unbalanced += 1
        logger.error("Unbalanced <details> in %s", dest_s)

  # Copy sabha/mUlam from kumbhakoNa-prastutiH if present
  kp_mula = KP_DIR / "02_sabhA-parva/mUlam"
  if kp_mula.is_dir():
    dest_mula = target_dir / "02_sabhAparva/mUlam"
    shutil.copytree(kp_mula, dest_mula, dirs_exist_ok=True)

  # Fill any intermediate missing _index.md files cleanly via doc_curation arrangement
  arrangement.fix_index_files(dir_path=str(target_dir), transliteration_target=sanscript.DEVANAGARI, dry_run=False)

  # Update kumbhakoNam/_index.md spelling cleanly when writing to production target
  if target_dir == TARGET_SARVA_DIR:
    km_idx = KM_DIR / "_index.md"
    if km_idx.exists():
      km_idx.write_text('+++\ntitle = "+कुम्भकोणम्"\nunicode_script = "devanagari"\n+++\n', encoding="utf-8")

  if cleanup_old and unbalanced == 0:
    for pv_int in range(1, 19):
      old_pv = KM_DIR / f"{pv_int:02d}"
      if old_pv.is_dir():
        shutil.rmtree(old_pv)
    if KP_DIR.is_dir():
      shutil.rmtree(KP_DIR)

  return {"planned": len(plan), "written": written, "unbalanced": unbalanced}


def main():
  parser = argparse.ArgumentParser(description="Convert Kumbhakonam Mahābhārata to sarva-prastutiH")
  parser.add_argument("--sheet-csv", type=Path, default=None)
  parser.add_argument("--plan-only", action="store_true")
  parser.add_argument("--target-dir", type=Path, default=TARGET_SARVA_DIR)
  parser.add_argument("--workers", type=int, default=6)
  parser.add_argument("--limit", type=int, default=None)
  parser.add_argument("--cleanup-old", action="store_true")
  args = parser.parse_args()

  logging.basicConfig(level=logging.INFO, format="%(levelname)s:%(message)s")
  res = run_pipeline(
    target_dir=args.target_dir,
    sheet_csv_path=args.sheet_csv,
    max_workers=args.workers,
    dry_run=args.plan_only,
    cleanup_old=args.cleanup_old,
    limit=args.limit,
  )
  print("Result:", res)


if __name__ == "__main__":
  main()
