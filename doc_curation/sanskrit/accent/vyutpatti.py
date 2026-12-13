"""Pāṇinian, Uṇādi, and Phiṭ svara derivation engine for traditional Vedic padapāṭha blocks.

Generates concise, rule-verified ``<details><summary>स्वर-व्युत्पत्तिः</summary>`` blocks
immediately after traditional padapāṭha blocks (``पद-पाठः`` / ``पदपाठः`` across Śākala,
Śaunaka, Taittirīya, Vājasaneyi Mādhyandina, and Vājasaneyi Kāṇva), skipping
*avyutpanna* padas for which no verified grammatical rule predicts the attested accent.

Every emitted derivation is strictly verified against the pada's attested US accent
syllable marks ``('U' | 'S' | '')`` before being accepted.
"""

from __future__ import annotations

from collections import OrderedDict
import dataclasses
import functools
import json
import os
from pathlib import Path
import re
from typing import Iterable, Sequence

from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent
import regex

from md_curation.content_processor.details import common as details_common
from md_curation.content_processor.include import seeker as include_seeker
from doc_curation.sanskrit.accent import shatapatha_solver as ss
from doc_curation.sanskrit.accent.reconciler import US_SVARITA, US_UDATTA

try:
  from doc_curation import _core as _rust_core
except Exception:  # pragma: no cover
  _rust_core = None

# Pure primitives (accent stripping, mark mapping, number/token helpers) are
# ported to Rust (src/sanskrit/accent/vyutpatti.rs, bindings_vyutpatti.rs).
# This module delegates those primitives to Rust when available.
# The derivation engine/orchestrator (vidyut.kosha lookups, grammar-table
# loading from local ASHTADHYAYI data, lexicon-driven compound/kṛdanta/taddhita
# resolution, Vedaweb morph parsing, and mantra/block orchestration) remains
# Python-primary glue over local data and vidyut FST/lexicon objects.

ASHTADHYAYI_DATA_DIR = (
  "/home/vvasuki/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data"
)

_CL_SVARITA = "\u0951"
_CL_ANUDATTA = "\u0952"
_ALL_ACCENTS_RE = regex.compile(r"[\u0951\u0952\u1cd0-\u1cff]")
_DEVA_LETTER_RE = re.compile(r"[\u0905-\u0939\u0960\u0961]")

# Traditional padapāṭha summaries (excludes mechanical `पद-पाठः (यान्त्रिकः...)`).
TRAD_PP_SUMMARY_RE = re.compile(
  r"^पद-?पाठः(?:\s*-\s*(?P<qual>[^()\n]+?))?\s*$"
)
VYUTPATTI_SUMMARY_RE = re.compile(
  r"^स्वर-व्युत्पत्तिः(?:\s*-\s*(?P<qual>[^()\n]+?))?\s*$"
)

# ---------------------------------------------------------------------------
# Verified Pāṇinian / Phiṭ closed lexical rule tables (checked against
# aShTAdhyAyI-com-data/sutraani/data.txt and fit/data.txt).
# ---------------------------------------------------------------------------

# पा॰ ८.१.१८ / फि॰ ४.१६: enclitic particles (unaccented).
ENCLITIC_8118_SET: frozenset[str] = frozenset({
  "च", "वा", "ह", "उ", "इव", "स्म", "घ", "स्वित्", "ष्वित्",
  "कम्", "ईम्", "सीम्", "अह", "चित्", "चिद्",
})

# पा॰ ८.१.२०–२३: enclitic pronoun replacements (unaccented).
ENCLITIC_PRONOUN_RULE: dict[str, str] = {
  "वाम्": "अनुदात्तम्, पा॰ ८.१.२०",
  "नौ": "अनुदात्तम्, पा॰ ८.१.२०",
  "वः": "अनुदात्तम्, पा॰ ८.१.२१",
  "नः": "अनुदात्तम्, पा॰ ८.१.२१",
  "ते": "अनुदात्तम्, पा॰ ८.१.२२",
  "मे": "अनुदात्तम्, पा॰ ८.१.२२",
  "त्वा": "अनुदात्तम्, पा॰ ८.१.२३",
  "मा": "अनुदात्तम्, पा॰ ८.१.२३",
}

# पा॰ २.४.३२ / २.४.३४: anvādeśa anudātta forms of इदम् / एन.
ANVADESHA_2432_SET: frozenset[str] = frozenset({
  "अस्य", "अस्मै", "अस्मात्", "अस्मिन्", "अस्यै", "अस्याः", "अस्याम्",
  "अनेन", "अनया", "अनयोः", "अयोः", "आभ्याम्", "आभिः", "आभ्यः",
  "आसाम्", "आसु", "एभिः", "एभ्यः", "एषाम्", "एषु",
})
ANVADESHA_2434_SET: frozenset[str] = frozenset({
  "एनम्", "एनाम्", "एनत्", "एनौ", "एने", "एनान्", "एनाः", "एनानि",
  "एनेन", "एनया", "एनयोः",
})

# फि॰ ४.१० त्वत्त्वसमसिमेत्यनुच्चानि (unaccented).
PHIT_410_SET: frozenset[str] = frozenset({
  "त्वत्", "त्वः", "त्वम्", "त्वे", "त्वस्मै", "समः", "समम्", "समे", "समस्मै",
  "सिमः", "सिमम्", "सिमे", "सिमस्मै",
})

# फि॰ ४.१३ उपसर्गाश्चाभिवर्जम्.
UPASARGA_ADYUDATTA: frozenset[str] = frozenset({
  "प्र", "परा", "अप", "सम्", "सं", "अनु", "अव", "निः", "निर्", "निस्",
  "दुः", "दुर्", "दुस्", "वि", "आ", "नि", "अधि", "अपि", "अति", "सु",
  "उत्", "उद्", "प्रति", "परि", "उप",
})

# फि॰ ४.१२ निपाता आद्युदात्ताः (verified accented indeclinables; checked against att_marks[0] == 'U').
PHIT_412_NIPATAS: frozenset[str] = frozenset({
  "स्वाहा", "उत", "अथ", "अथो", "अथा", "इति", "न", "मा", "हि", "नु", "नू",
  "वै", "तु", "इत्", "इह", "अत्र", "तत्र", "यत्र", "कुत्र", "अध",
  "कथा", "यथा", "तथा", "इत्था", "सदा", "यदा", "तदा", "कदा", "अद्य",
  "सद्यः", "पुनः", "अन्तः", "बहिः", "अधः", "हन्त", "किल", "खलु", "आत्",
  "अद्धा", "ननु", "वाव", "श्वः", "ह्यः", "प्रातः", "सायम्", "मृषा", "ऋते",
  "शश्वत्", "युगपत्", "सकृत्", "सत्रा", "विना", "नाना", "मिथः", "मुहुः",
  "वषट्", "स्वधा", "वौषट्", "श्रौषट्", "अरे", "बत", "बट्", "यदि", "चेत्",
  "नेत्", "कुवित्", "कच्चित्", "जातु", "मक्षु", "आशु", "तूर्णि", "भूयः",
  "सपदि", "साकम्", "सार्धम्", "तूष्णीम्", "पृथक्", "ईषत्", "मनाक्",
  "कथम्", "कुतः", "ततः", "यतः", "अतः", "इतः", "चिरम्", "दिवा", "नक्तम्",
})

# फि॰ ४.१४ एवादीनामन्तः (verified antodātta indeclinables).
PHIT_414_ANTODATTA: frozenset[str] = frozenset({
  "एव", "एवा", "एवम्", "सह", "अधा", "सचा", "उता", "नूनम्",
})

# पा॰ ५.३.३९ पूर्वाधरावराणामसि पुरधवश्चैषाम् (antodātta by प्रत्ययस्वरः पा॰ ३.१.३).
PANINI_5339_ASI: frozenset[str] = frozenset({"पुरः", "अधः", "अवः"})

# पा॰ ५.३.२७–४० -अस्ताति / -अस्तात् directional adverbs (प्रत्ययस्वरः पा॰ ३.१.३).
ASTATI_ADVERBS: frozenset[str] = frozenset({
  "पुरस्तात्", "अधस्तात्", "अवस्तात्", "उपरिष्टात्", "पश्चात्", "परस्तात्",
})

# फि॰ ३.१८ उशीरदाशेरकपालपलालशैवालश्यामाकशारीरशरावहृदयहिरण्यारण्यापत्यदेवराणाम्.
PHIT_318_STEMS: frozenset[str] = frozenset({
  "उशीर", "दाशेर", "कपाल", "पलाल", "शैवाल", "श्यामाक", "शारीर",
  "शरीर", "शराव", "हृदय", "हिरण्य", "अरण्य", "अपत्य", "देवर",
})

# फि॰ ४.८ & ४.९ अंत-स्वरित stems (verified against final syllable mark == 'S').
PHIT_48_STEMS: frozenset[str] = frozenset({
  "तिल्य", "शिक्य", "मत्य", "कार्ष्मर्य", "धान्य", "कन्या", "राजन्य", "मनुष्य",
})
PHIT_49_STEMS: frozenset[str] = frozenset({"बिल्व", "भक्ष्य", "वीर्य"})

# फि॰ २.६ स्वाङ्गशिटामदन्तानाम् (a-stem sarvanāmans & canonical svāṅgas; checked for marks[0] == 'U').
PHIT_26_STEMS: frozenset[str] = frozenset({
  "विश्व", "सर्व", "अन्य", "अन्यतर", "इतर", "उभय", "उभ", "नेम",
  "पूर्व", "पर", "अवर", "दक्षिण", "उत्तर", "अधर", "अन्तर", "एक", "स्व",
  "कर्ण", "ओष्ठ", "अंस", "कण्ठ", "पृष्ठ",
})

# फि॰ २.९ उनर्वन्नन्तानाम्, फि॰ २.१० वर्णानां..., फि॰ २.१५ ग्रामादीनाम्.
PHIT_29_STEMS: frozenset[str] = frozenset({"वरुण", "अर्जुन", "स्वसृ", "पीवन्", "धन्वन्", "पर्वन्"})
PHIT_210_STEMS: frozenset[str] = frozenset({"एत", "हरिण", "शिति", "पृश्नि", "हरित्"})
PHIT_215_STEMS: frozenset[str] = frozenset({"ग्राम", "याम", "काम", "श्याम", "धाम"})

# पा॰ ६.१.१६८ / ६.१.१७१ monosyllabic / irregular stems shifting accent to weak vibhakti.
PANINI_61171_STEMS: frozenset[str] = frozenset({
  "इदम्", "पद्", "दत्", "नस्", "मास्", "हृद्", "निश्", "अस्", "यूष्",
  "दोषन्", "यकन्", "शकन्", "उदन्", "आसन्", "अप्", "पुंस्", "रै", "दिव्", "द्यौ",
})
PANINI_61168_STEMS: frozenset[str] = frozenset({
  "वाच्", "दिश्", "दृश्", "विश्", "त्वच्", "रुच्", "शुच्", "युध्", "क्षुध्",
  "मुद्", "निज्", "स्रज्", "क्षम्", "गम्", "दम्", "जम्", "धी", "भी", "श्री",
  "भू", "नू", "गो", "नौ", "प्सु", "ऋच्", "ऊर्ज्", "इष्", "त्विष्", "द्विष्",
  "नभ्", "रप्श्", "स्पश्", "सद्", "क्षुप्", "स्तुभ्", "छुभ्", "द्य्", "ख",
  "व्रज्", "व्राज्", "प्राच्", "मृध्", "ध्रुव्", "सुव्", "गिर", "गिर्", "पुर्", "धुर्",
})

# पा॰ ३.२.५९ ऋत्विग्दधृक्स्रग्दिगुष्णिगञ्चुयुजिक्रुञ्चां च.
PANINI_3259_STEMS: frozenset[str] = frozenset({
  "ऋत्विज्", "दधृज्", "दधृष्", "स्रज्", "दिश्", "उष्णिह्",
})

# पा॰ ६.१.२१४ ईडवन्दवृशंसदुहां ण्यतः.
PANINI_61214_STEMS: frozenset[str] = frozenset({
  "ईड्य", "वन्द्य", "वर्य", "शंस्य", "दोह्य", "दुह्य",
})

# पा॰ ६.२.१४० उभे वनस्पत्यादिषु युगपत्.
VANASPATYADI_PREFIXES: tuple[str, ...] = (
  "वनस्पत", "वनस्-पत", "वन-स्पत", "बृहस्पत", "बृहस्-पत", "बृह-स्पत",
  "शचीपत", "शची-पत", "तनूनपा", "तनू-नपा", "तनूनप्त", "तनू-नप्त", "नराशंस", "नरा-शंस", "नराशँस", "नरा-शँस",
  "शुनःशेप", "शुनः-शेप", "तन्वा", "सदसस्पत", "सदसस्-पत", "सदस-स्पत",
  "नभानेदिष्ठ", "नभा-नेदिष्ठ", "अपान्नपा", "अपां-नपा",
)

# पा॰ ६.२.१४१ देवताद्वन्द्वे च.
DEVATA_DVANDVA_PREFIXES: tuple[str, ...] = (
  "इन्द्रावरुण", "इन्द्रा-वरुण", "इन्द्राविष्ण", "इन्द्रा-विष्ण",
  "इन्द्रवायु", "इन्द्र-वायु", "इन्द्राग्नी", "इन्द्रा-ग्नी", "इन्द्रा-अग्नी",
  "इन्द्रासोम", "इन्द्रा-सोम", "इन्द्राबृहस्पत", "इन्द्रा-बृहस्पत",
  "इन्द्रापूष", "इन्द्रा-पूष", "इन्द्रापर्जन्य", "इन्द्रा-पर्जन्य",
  "मित्रावरुण", "मित्रा-वरुण", "मित्रवरुण", "मित्र-वरुण",
  "द्यावापृथिव", "द्यावा-पृथिव", "द्यावाक्षाम", "द्यावा-क्षाम",
  "द्यावाभूम", "द्यावा-भूम", "उषसानक्त", "उषासानक्त", "उषसा-नक्त", "उषासा-नक्त",
  "नक्तोषास", "नक्तो-षास", "नक्तोषस", "नक्तो-षस", "सोमारुद्र", "सोमा-रुद्र", "सोमापूष", "सोमा-पूष",
  "अग्नीषोम", "अग्नी-षोम", "अग्नी-सोम", "अग्नीवरुण", "अग्नी-वरुण",
  "अग्नाविष्ण", "अग्ना-विष्ण", "सूर्याचन्द्रम", "सूर्या-चन्द्रम",
  "वातापर्जन्य", "वाता-पर्जन्य", "शण्डामर्क", "शण्डा-मर्क",
  "शुक्रामन्थ", "शुक्रा-मन्थ", "होतापोतार", "होता-पोतार",
  "मातापितर", "मातरापितर", "माता-पितर", "मातरा-पितर",
  "पर्जन्यवात", "पर्जन्य-वात", "अहोरात्र", "अहो-रात्र",
  "इध्माबर्हि", "इध्मा-बर्हि", "अङ्गापरू", "अङ्गा-परू",
)

# Padapāṭha trailing `ऽ`-marked sup / taddhita / enclitic suffixes (NOT samāsas).
_PP_SUP_SUFFIXES: frozenset[str] = frozenset({"भिः", "भ्यः", "भ्याम्", "सु", "षु"})
_PP_TAMAP_PREFIXES: tuple[str, ...] = ("तम", "तर")
_PP_MATUP_PREFIXES: tuple[str, ...] = ("मत्", "मन्त्", "मान्", "मन्त", "मत", "मद्", "वत्", "वन्त्", "वान्", "वन्त", "वत", "वद्")

# Classical Pāṇinian kṛt suffixes mapped from vidyut `Krt` name -> (devanagari_label, accent_mode, sutra).
# accent_mode:
#   "init"       -> पा॰ ६.१.१९७ (ञित्/नित्) on syllable 0
#   "pre_suffix" -> पा॰ ६.१.१९३ (लित्) on syllable immediately before suffix
#   "stem_final" -> पा॰ ६.१.१६३ (चित्) or पा॰ ३.१.३ (प्रत्ययस्वरः) on stem-final syllable
#   "svarita"    -> पा॰ ६.१.१८५ (तित्स्वरितम्)
#   "penult"     -> पा॰ ६.१.२१७ (रित्)
#   "yat_2"      -> पा॰ ६.१.२१३ (यतोऽनावः) on disyllabic stem
_VIDYUT_KRT_RULES: dict[str, tuple[str, str, str]] = {
  # लित् (पा॰ ६.१.१९३) — STRICTLY true लित् suffixes only!
  "lyuw": ("ल्युट्", "pre_suffix", "लिति पा॰ ६.१.१९३"),
  "Rvul": ("ण्वुल्", "pre_suffix", "लिति पा॰ ६.१.१९३"),
  "Ramul": ("णमुल्", "pre_suffix", "लिति पा॰ ६.१.१९३"),
  "Kal": ("खल्", "pre_suffix", "लिति पा॰ ६.१.१९३"),
  # ञित् / नित् (पा॰ ६.१.१९७)
  "ktin": ("क्तिन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "tfn": ("तृन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "tumun": ("तुमुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "GaY": ("घञ्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "ztran": ("ष्ट्रन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "manin": ("मनिन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "asun": ("असुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "kyun": ("क्युन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "ukaY": ("उकञ्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "vun": ("वुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "zvun": ("ष्वुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "Rvin": ("ण्विन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "kvin": ("क्विन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "nan": ("नन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "taven": ("तवेन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "tosun": ("तोसुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  "kasun": ("कसुन्", "init", "ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"),
  # चित् (पा॰ ६.१.१६३) — exclude noisy bare `ac` (over-generated by vidyut on non-derived nouns);
  # verified `पचाद्यच्` stems (e.g. `देव` पा॰ ३.१.१३४) are handled explicitly below.
  "kAnac": ("कानच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "yuc": ("युच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "Gurac": ("घुरच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "varac": ("वरच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "izRuc": ("इष्णुच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "Aluc": ("आलुच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "kurac": ("कुरच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "ktic": ("क्तिच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "aTuc": ("अथुच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "Kac": ("खच्", "stem_final", "चितः पा॰ ६.१.१६३"),
  "tfc": ("तृच्", "stem_final", "तृच् प्रत्ययस्वरः पा॰ ३.१.३"),
  # तित् (पा॰ ६.१.१८५) & यत् (पा॰ ६.१.२१३)
  "tavyat": ("तव्यत्", "svarita", "तित्स्वरितम् पा॰ ६.१.१८५"),
  "Ryat": ("ण्यत्", "svarita", "तित्स्वरितम् पा॰ ६.१.१८५"),
  "yat": ("यत्", "yat_or_svarita", "यतोऽनावः पा॰ ६.१.२१३"),
  # रित् (पा॰ ६.१.२१७)
  "anIyar": ("अनीयर्", "penult", "उपोत्तमं रिति पा॰ ६.१.२१७"),
  "kelimar": ("केलिमर्", "penult", "उपोत्तमं रिति पा॰ ६.१.२१७"),
  # प्रत्ययस्वरः (पा॰ ३.१.३) — omit over-generated bare `a`/`aN`/`ka`/`u`/`ra`/`ru`
  "kta": ("क्त", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"),
  "ktavatu": ("क्तवतु", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"),
  "ktvA": ("क्त्वा", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"),
  "naN": ("नङ्", "stem_final", "यजयाचयतविच्छप्रच्छरक्षो नङ् पा॰ ३.३.९०, प्रत्ययस्वरः पा॰ ३.१.३"),
  "tavya": ("तव्य", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"),
  "in": ("इनि", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"),
  "Rini": ("णिनि", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"),
  "kvasu": ("क्वसु", "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"),
}

# Verified canonical पचाद्यच् (पा॰ ३.१.१३४) stems (`चितः पा॰ ६.१.१६३`, antodātta).
PACADYAC_31134_STEMS: frozenset[str] = frozenset({
  "देव", "भव", "नद", "चोर", "जर", "मर", "वर", "सर", "कर", "हर", "चर", "धर",
  "प्लव", "जव", "स्तव", "हव", "नय", "जय", "क्षय", "चय", "लय", "क्रय", "त्रय",
})

# Pronouns & non-यत् words excluded from `यत् तित्स्वरितम्` suffix heuristic.
_NON_YAT_STEMS: frozenset[str] = frozenset({
  "अन्य", "स्य", "त्य", "तस्य", "यस्य", "अस्य", "कस्य", "मर्त्य", "सत्य", "नित्य",
})

# Clear unambiguous finite-verb endings (never colliding with dative-sg `-ए` like `इषे`/`ऊर्जे`).
_CLEAR_TINANTA_ENDINGS_SLP: tuple[str, ...] = (
  "ti", "te", "nti", "nte", "si", "se", "zi", "ze", "mi", "maH", "vaH", "masi",
  "tu", "tAm", "ntu", "ntAm", "sva", "zva", "Dvam", "Dve", "hi", "Di", "ta", "Ta",
  "tana", "Tana", "mahe", "vahe", "yAt", "yAtAm", "yAma", "yAH", "eyuH", "eran",
  "at", "an", "anta", "ata", "It", "Ita", "ItAm", "uH", "ire", "At", "An",
)

# Spurious denominal `णिच्` dhātus in vidyut.kosha that create false homograph parses.
_SPURIOUS_KOSHA_DHATUS: frozenset[str] = frozenset({
  "stomi", "karti", "devi", "Iqi", "agni", "somi", "homi", "devI", "pati",
  "mati", "gati", "ravi", "kavi", "mani", "hari", "muni", "rAti",
})

# Devanagari numeral mapping for Uṇādi sūtra formatting.
_ASCII_TO_DEVA_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")


def _to_deva_num(s: str) -> str:
  if _rust_core is not None and hasattr(_rust_core, "vyutpatti_to_deva_num"):
    return _rust_core.vyutpatti_to_deva_num(s)
  return s.translate(_ASCII_TO_DEVA_DIGITS)


# ---------------------------------------------------------------------------
# Lazy-loaded Ashtadhyayi / Unaadi / Ganapatha grammar tables
# ---------------------------------------------------------------------------

@dataclasses.dataclass(frozen=True)
class UnaadiEntry:
  sutra_num: str  # e.g. "४.५०"
  pratyay: str    # e.g. "नि"
  mode: str       # "init" | "stem_final" | "cit"
  sutra_rule: str # e.g. "उणा॰ ४.५० नि, प्रत्ययस्वरः पा॰ ३.१.३"


@dataclasses.dataclass(frozen=True)
class GrammarTables:
  vrsadi: frozenset[str]
  unchadi: frozenset[str]
  kurugarhapatadi: frozenset[str]
  kratvadi: frozenset[str]
  unaadi_by_stem: dict[str, tuple[UnaadiEntry, ...]]


def _clean_gana_tokens(words_str: str) -> frozenset[str]:
  """Extract clean Devanagari nominal stems from a ``ganapath/data.txt`` entry."""
  txt = re.sub(r"<[^>]+>", " ", words_str)
  txt = re.sub(r"<<[^>>]+>>", " ", txt)
  out: set[str] = set()
  for piece in re.split(r"[।॥,\s;]+", txt):
    tok = piece.strip()
    if not tok or not _DEVA_LETTER_RE.search(tok):
      continue
    if tok.endswith("ः"):
      tok = tok[:-1]
    elif tok.endswith("म्") and len(tok) >= 3:
      tok = tok[:-2]
    if len(tok) >= 2:
      out.add(tok)
  return frozenset(out)


def _unaadi_pratyay_accent_mode(pratyay: str) -> tuple[str, str] | None:
  """Return ``(mode, rule_suffix)`` for an Uṇādi pratyaya, or ``None`` if non-predictive."""
  p = pratyay.strip()
  if not p:
    return None
  # ञित् / नित् -> पा॰ ६.१.१९७ आद्युदात्त
  if p.endswith(("न्", "ञ्")):
    return "init", "नित् आद्युदात्तम् पा॰ ६.१.१९७" if p.endswith("न्") else "ञित् आद्युदात्तम् पा॰ ६.१.१९७"
  # चित् -> पा॰ ६.१.१६३ अन्तोदात्त
  if p.endswith("च्"):
    return "stem_final", "चितः पा॰ ६.१.१६३"
  # तित् -> पा॰ ६.१.१८५ स्वरित
  if p.endswith("त्"):
    return "svarita", "तित्स्वरितम् पा॰ ६.१.१८५"
  # Plain suffix without blocking पित्/ङित्/णित्-override -> पा॰ ३.१.३ प्रत्ययस्वरः
  if not p.endswith(("प्", "ङ्", "क्", "ल्", "र्", "ट्", "ड्", "ष्", "श्")):
    return "stem_final", "प्रत्ययस्वरः पा॰ ३.१.३"
  return None


def _unaadi_stem_matches_pratyay(stem: str, pratyay: str) -> bool:
  """Verify that an extracted stem phonologically matches its Uṇādi pratyaya ending."""
  slp = sanscript.transliterate(stem, sanscript.DEVANAGARI, sanscript.SLP1)
  p = pratyay.strip()
  # Expected stem-ending regex (in SLP1) for major Uṇādi suffixes.
  checks: tuple[tuple[tuple[str, ...], tuple[str, ...]], ...] = (
    (("मनिन्", "मनिण्"), ("man", "ma")),
    (("कनिन्",), ("an", "van", "a")),
    (("असुन्",), ("as",)),
    (("इसि", "इसिन्"), ("is", "i")),
    (("उसि", "उसिन्"), ("us", "u")),
    (("त्रन्", "अत्रन्", "ष्ट्रन्"), ("tra", "trA", "zwa", "zwra")),
    (("मन्",), ("ma", "mA")),
    (("क्वन्", "वन्"), ("va", "vA")),
    (("रन्", "र"), ("ra", "rA", "la", "lA")),
    (("नि",), ("ni",)),
    (("उति",), ("ut", "uti")),
    (("ति",), ("ti",)),
    (("उण्", "उन्", "उ"), ("u", "U")),
    (("तुन्", "तु"), ("tu",)),
    (("तन्", "त"), ("ta", "tA")),
    (("कन्", "क"), ("ka", "kA")),
    (("इमनिच्",), ("iman", "imA")),
  )
  for plist, ends in checks:
    if p in plist:
      return slp.endswith(ends)
  return False


# Curated high-frequency Uṇādi Vedic stems verified verbatim against `unaadi/data.txt`.
_CURATED_UNAADI: dict[str, UnaadiEntry] = {
  "अग्नि": UnaadiEntry("४.५०", "नि", "stem_final", "उणा॰ ४.५० नि, प्रत्ययस्वरः पा॰ ३.१.३"),
  "मरुत्": UnaadiEntry("१.९४", "उति", "stem_final", "उणा॰ १.९४ उति, प्रत्ययस्वरः पा॰ ३.१.३"),
  "स्तोम": UnaadiEntry("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "सोम": UnaadiEntry("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "होम": UnaadiEntry("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "धर्म": UnaadiEntry("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "भाम": UnaadiEntry("१.१३७", "मन्", "init", "उणा॰ १.१३७ मन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "अश्व": UnaadiEntry("१.१४९", "क्वन्", "init", "उणा॰ १.१४९ क्वन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "राजन्": UnaadiEntry("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "युवन्": UnaadiEntry("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "वृषन्": UnaadiEntry("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "तक्षन्": UnaadiEntry("१.१५४", "कनिन्", "init", "उणा॰ १.१५४ कनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "इन्द्र": UnaadiEntry("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "वज्र": UnaadiEntry("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "अग्र": UnaadiEntry("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "विप्र": UnaadiEntry("२.२९", "रन्", "init", "उणा॰ २.२९ रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "ज्योतिस्": UnaadiEntry("२.११०", "इसिन्", "init", "उणा॰ २.११० इसिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "ब्रह्मन्": UnaadiEntry("४.१४५", "मनिन्", "init", "उणा॰ ४.१४५ मनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "सामन्": UnaadiEntry("४.१५२", "मनिन्", "init", "उणा॰ ४.१५२ मनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "आत्मन्": UnaadiEntry("४.१५२", "मनिण्", "stem_final", "उणा॰ ४.१५२ मनिण्, प्रत्ययस्वरः पा॰ ३.१.३"),
  "होत्र": UnaadiEntry("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "यात्रा": UnaadiEntry("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "मात्रा": UnaadiEntry("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "श्रोत्र": UnaadiEntry("४.१६७", "त्रन्", "init", "उणा॰ ४.१६७ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "यशस्": UnaadiEntry("४.१९०", "असुन्", "init", "उणा॰ ४.१९० असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "ओजस्": UnaadiEntry("४.१९१", "असुन्", "init", "उणा॰ ४.१९१ असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "रेपस्": UnaadiEntry("४.१८९", "असुन्", "init", "उणा॰ ४.१८९ असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "मन्त्र": UnaadiEntry("४.१५९", "ष्ट्रन्", "init", "उणा॰ ४.१५९ ष्ट्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "नेत्र": UnaadiEntry("४.१५९", "ष्ट्रन्", "init", "उणा॰ ४.१५९ ष्ट्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "स्तोत्र": UnaadiEntry("४.१५९", "ष्ट्रन्", "init", "उणा॰ ४.१५९ ष्ट्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "क्षत्र": UnaadiEntry("४.१६६", "त्रन्", "init", "उणा॰ ४.१६६ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
  "मित्र": UnaadiEntry("४.१६६", "त्रन्", "init", "उणा॰ ४.१६६ त्रन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"),
}


@functools.lru_cache(maxsize=1)
def load_grammar_tables(data_dir: str = ASHTADHYAYI_DATA_DIR) -> GrammarTables:
  """Load verified Gaṇapāṭha and Uṇādi tables from ``aShTAdhyAyI-com-data``."""
  vrsadi: frozenset[str] = frozenset()
  unchadi: frozenset[str] = frozenset()
  kurugarhapatadi: frozenset[str] = frozenset()
  kratvadi: frozenset[str] = frozenset()
  unaadi_map: dict[str, list[UnaadiEntry]] = {k: [v] for k, v in _CURATED_UNAADI.items()}

  gp_path = Path(data_dir) / "ganapath" / "data.txt"
  if gp_path.is_file():
    gp = json.loads(gp_path.read_text(encoding="utf-8")).get("data", [])
    for g in gp:
      su = str(g.get("sutra", "")).strip()
      if su == "6.1.203":
        vrsadi = _clean_gana_tokens(g.get("words", ""))
      elif su == "6.1.160":
        unchadi = _clean_gana_tokens(g.get("words", ""))
      elif su == "6.2.42":
        kurugarhapatadi = _clean_gana_tokens(g.get("words", ""))
      elif su == "6.2.118":
        kratvadi = _clean_gana_tokens(g.get("words", ""))

  un_path = Path(data_dir) / "unaadi" / "data.txt"
  if un_path.is_file():
    un_list = json.loads(un_path.read_text(encoding="utf-8")).get("data", [])
    for x in un_list:
      ii = str(x.get("i", ""))
      if len(ii) < 2 or not ii.isdigit():
        continue
      sutra_num = _to_deva_num(f"{ii[0]}.{int(ii[1:])}")
      pr_raw = str(x.get("pratyay", "")).strip()
      # Skip multi-pratyaya compound specs (handled in curated dict if needed)
      if "," in pr_raw or not pr_raw:
        continue
      mode_info = _unaadi_pratyay_accent_mode(pr_raw)
      if mode_info is None:
        continue
      mode, rule_suffix = mode_info
      sk = str(x.get("sk", ""))
      # Extract only explicit clause-leading examples followed by `।` or gloss.
      for clause in re.split(r"[।॥]+", sk):
        c = re.sub(r"\[\[[^\]]*\]\]|<<[^>>]*>>", " ", clause).strip()
        if not c:
          continue
        toks = c.split()
        if not toks:
          continue
        cand = toks[0].strip(",;:() ")
        if "इति" in cand and len(toks) >= 2:
          cand = toks[1].strip(",;:() ")
        if not cand or not _DEVA_LETTER_RE.search(cand):
          continue
        # Normalize nominative singular ending -> stem
        stem = cand
        if cand.endswith("ः") and len(cand) >= 3:
          stem = cand[:-1]
        elif cand.endswith("म्") and len(cand) >= 4:
          stem = cand[:-2]
        elif cand.endswith("ा") and pr_raw in ("मनिन्", "मनिण्", "कनिन्"):
          stem = cand[:-1] + "न्"
        if len(stem) < 2 or not _unaadi_stem_matches_pratyay(stem, pr_raw):
          continue
        if stem in _CURATED_UNAADI:
          continue
        entry = UnaadiEntry(sutra_num, pr_raw, mode, f"उणा॰ {sutra_num} {pr_raw}, {rule_suffix}")
        lst = unaadi_map.setdefault(stem, [])
        if all(e.sutra_num != entry.sutra_num for e in lst):
          lst.append(entry)

  return GrammarTables(
    vrsadi=vrsadi,
    unchadi=unchadi,
    kurugarhapatadi=kurugarhapatadi,
    kratvadi=kratvadi,
    unaadi_by_stem={k: tuple(v) for k, v in unaadi_map.items()},
  )


# ---------------------------------------------------------------------------
# Traditional padapāṭha tokenizer -> US-accented padas with pāda-start flags
# ---------------------------------------------------------------------------

@dataclasses.dataclass(frozen=True)
class TradPada:
  """One normalized pada from a traditional padapāṭha block."""

  us_form: str           # e.g. "पुरः᳓-हितम्"
  hyph_bare: str         # e.g. "पुरः-हितम्"
  clean_bare: str        # e.g. "पुरःहितम्" (no hyphens/accents/pluta)
  marks: tuple[str, ...] # per-syllable ('U'|'S'|'')
  is_pada_start: bool    # True at mantra start or after line break / ॥
  has_pluta: bool = False


_ITI_MATRA_TO_VOWEL: dict[str, str] = {
  "ा": "आ", "ि": "इ", "ी": "ई", "ु": "उ", "ू": "ऊ",
  "ृ": "ऋ", "ॄ": "ॠ", "े": "ए", "ै": "ऐ", "ो": "ओ", "ौ": "औ",
}
_ITI_INIT_VOWELS = ("अ", "आ", "इ", "ई", "उ", "ऊ", "ऋ", "ॠ", "ए", "ऐ", "ओ", "औ")

# Closed set of TS standalone upasarga+iti markers (`प्रेति॑` -> `प्र᳓`, etc.)
_TS_UPASARGA_ITI: dict[str, str] = {
  "प्रेति": f"प्र{US_UDATTA}",
  "उपेति": f"उ{US_UDATTA}प",
  "समिति": f"स{US_UDATTA}म्",
  "अवेति": f"अ{US_UDATTA}व",
  "वीति": f"वि{US_UDATTA}",
  "अन्विति": f"अ{US_UDATTA}नु",
  "प्रतीति": f"प्र{US_UDATTA}ति",
  "निरिति": f"निः{US_UDATTA}",
  "अभीति": f"अभि{US_UDATTA}",
  "उदिति": f"उ{US_UDATTA}त्",
  "परीति": f"प{US_UDATTA}रि",
  "अपेति": f"अ{US_UDATTA}प",
  "नीति": f"नि{US_UDATTA}",
  "अधीति": f"अ{US_UDATTA}धि",
  "अपीति": f"अ{US_UDATTA}पि",
  "परेति": f"प{US_UDATTA}रा",
  "अतीति": f"अ{US_UDATTA}ति",
  "स्विति": f"सु{US_UDATTA}",
  "एति": f"आ{US_UDATTA}",
}


_ITI_TYV_VOWEL_MAP: dict[str, str] = {
  "": "अ", "ा": "आ", "ु": "उ", "ू": "ऊ", "ृ": "ऋ", "ॄ": "ॠ",
  "े": "ए", "ै": "ऐ", "ो": "ओ", "ौ": "औ",
}
_VIRAMA_TRAIL_ACC_RE = regex.compile(r"((?:[क-ह]्)+)([\u0951\u0952]+)(?=$|[\s\-ऽ।॥])")


def _strip_all_accents(s: str) -> str:
  if _rust_core is not None and hasattr(_rust_core, "vyutpatti_strip_all_accents"):
    return _rust_core.vyutpatti_strip_all_accents(s)
  return _ALL_ACCENTS_RE.sub("", s)


def _fix_virama_trailing_accents(s: str) -> str:
  """Move classical accent marks placed after a virāma-consonant (`यमान्॑`) onto the preceding vowel (`यमा॑न्`)."""
  return _VIRAMA_TRAIL_ACC_RE.sub(r"\2\1", s)


def _preclean_trad_pp_token(raw_tok: str) -> str:
  tok = regex.sub(r"\[[^\]]*\]", "", raw_tok)
  tok = tok.replace("\u200d", "").replace("\u200c", "")
  tok = tok.replace("᳡", _CL_SVARITA).replace("\u1cd6", _CL_SVARITA)
  tok = tok.replace("ᳫँ", "ँ").replace("ᳫं", "ं")
  # Repair OCR duplicate matra typo `इति॑ि` -> `इति॑`
  tok = regex.sub(r"(ति[\u0951\u0952]+)ि", r"\1", tok)
  # Repair ASCII colon `:` immediately after Devanagari -> visarga `ः`
  tok = regex.sub(r"([\u0900-\u097f]):", r"\1ः", tok)
  tok = regex.sub(r"\s+", " ", tok).strip()
  tok = re.sub(r"^[०-९0-9]+\s+", "", tok)
  tok = re.sub(r"\s+[०-९0-9]+$", "", tok)
  return tok


def _classical_word_to_us_marks(
  raw_word: str,
  *,
  start_in_pracaya: bool = False,
  allow_non_jatya_svarita_after_l: bool = False,
) -> tuple[str, ...] | None:
  """Convert one classical-accented padapāṭha segment to US syllable marks.

  When ``start_in_pracaya=True`` (e.g. immediately following ``इति॑``), leading unmarked
  syllables are *pracaya* (anudātta ``""``) until reset by ``॒`` (sannatara).
  """
  s = _fix_virama_trailing_accents(raw_word.strip()).replace("ऽ", "").replace("-", "")
  if not s or not _DEVA_LETTER_RE.search(s):
    return None
  scanned = ss._fast_scan_deva_syllables(s)
  n_syl = len(scanned)
  if n_syl == 0:
    return None

  raw_marks: list[str] = []
  for mks, _ in scanned:
    has_l = _CL_ANUDATTA in mks
    has_s = _CL_SVARITA in mks
    raw_marks.append("LS" if (has_l and has_s) else ("L" if has_l else ("S" if has_s else "")))

  if n_syl == 1:
    m0 = raw_marks[0]
    if m0 == "L":
      return ("",)
    if m0 in ("S", "LS"):
      return ("S",) if scanned[0][1] else ("U",)
    return ("",) if start_in_pracaya else ("U",)

  if all(m == "L" for m in raw_marks):
    return tuple("" for _ in range(n_syl))

  us_list: list[str] = []
  in_pracaya = start_in_pracaya
  for idx, mk in enumerate(raw_marks):
    if mk == "L":
      us_list.append("")
      in_pracaya = False
    elif mk in ("S", "LS"):
      if idx > 0 and us_list[idx - 1] == "U":
        us_list.append("")
      else:
        if scanned[idx][1]:
          us_list.append("S")
        elif allow_non_jatya_svarita_after_l and idx > 0 and raw_marks[idx - 1] == "L":
          us_list.append("U")
        else:
          return None
      in_pracaya = True
    else:
      us_list.append("" if in_pracaya else "U")
  return tuple(us_list)


def _iti_left_right_compatible(left_pre: str, right: str, *, fused_both: bool = False) -> bool:
  """Verify that `<LEFT>` and `<RIGHT>` around an `इति` marker represent the same pada."""
  lb = regex.sub(r"[\u0951\u0952\u1cd0-\u1cffऽ\-०-९0-9\s:ःँं]", "", left_pre)
  rb = regex.sub(r"[\u0951\u0952\u1cd0-\u1cffऽ\-०-९0-9\s:ःँं]", "", right)
  if not lb or not rb:
    return False
  # Guard against ordinary words like `आदित्यः` / `आदित्याः` / `आदित्येभ्यः` / `समितीः`
  if fused_both:
    if len(rb) < 2 or ss._fast_syllable_count(rb) < 2:
      return False
    if len(lb) == 1 and len(rb) >= 3:
      return False
    if "-" not in right and "ऽ" not in right:
      # Require ordered consonant/character overlap when right has no avagraha/hyphen
      it = iter(rb)
      shared = sum(1 for ch in lb if ch in it)
      if shared < max(2, min(len(lb), len(rb)) // 2):
        return False
  elif len(lb) == 1 and len(rb) >= 3:
    return False

  if lb[0] == rb[0]:
    return True
  vowels = "अआइईउऊऋॠएऐओऔ"
  if lb[0] in vowels and rb[0] in vowels:
    if len(lb) >= 2 and len(rb) >= 2 and (lb[1] == rb[1] or (len(rb) >= 3 and lb[1] == rb[2])):
      return True
    if len(lb) == 1 and len(rb) <= 2:
      # Require same vowel quality for monosyllabic vowel pragṛhyas (`ऊँ`/`उँ` vs `ऊँ`, not `आ` vs `अ`)
      same_v = (
        (lb[0] in "अआ" and rb[0] in "अआ" and lb[0] == rb[0])
        or (lb[0] in "इई" and rb[0] in "इई")
        or (lb[0] in "उऊ" and rb[0] in "उऊ")
      )
      return same_v
    if lb[0] in "ओऔएऐ" and rb[0] in "अआ":
      return True
    return False
  if (lb[0] == "व" and rb[0] in "उऊओ") or (lb[0] == "य" and rb[0] in "इईए"):
    return True
  if len(lb) >= 2 and len(rb) >= 2 and lb[:2] == rb[:2]:
    return True
  return False


def _parse_iti_right_gloss(
  right_str: str,
  *,
  start_in_pracaya: bool,
  left_part: str,
  is_space_iti: bool,
) -> str | None:
  """Convert the `<RIGHT>` gloss of `<LEFT> <ITI> <RIGHT>` to US-accented form.

  Handles both:
  - Taittirīya avagraha (`-`): `P1` inherits ``start_in_pracaya`` from `इति॑`, while each
    subsequent avagraha-separated member (`P2`, ...) starts fresh (`start_in_pracaya=False`).
  - Śākala / Śaunaka (`ऽ` or unsplit): continuous accent contour starting with ``start_in_pracaya``.
  """
  has_pluta = bool(re.search(r"[३3]|\([०-९0-9]+\)", right_str))
  r = re.sub(r"\([०-९0-9]+\)", "", right_str)
  r = re.sub(r"[०-९0-9\[\];,.]+", "", r).replace("।", "").replace("॥", "").strip()
  r = _fix_virama_trailing_accents(r)
  if not r or not _DEVA_LETTER_RE.search(r):
    return None

  # Already carries US accents (e.g. `स्व॒रिति॒ स्वः᳙`) -> preserve directly!
  if US_UDATTA in r or US_SVARITA in r:
    return r.replace("ऽ", "-")

  if "-" in r:
    parts = [p for p in r.split("-") if p]
    if not parts:
      return None
    part_marks: list[tuple[str, ...]] | None = []
    for i, p in enumerate(parts):
      m_p = _classical_word_to_us_marks(
        p, start_in_pracaya=(start_in_pracaya if i == 0 else False), allow_non_jatya_svarita_after_l=True
      )
      if m_p is None and i == 0 and start_in_pracaya:
        m_p = _classical_word_to_us_marks(p, start_in_pracaya=False, allow_non_jatya_svarita_after_l=True)
      if m_p is None:
        part_marks = None
        break
      part_marks.append(m_p)
    if part_marks is not None:
      marks = tuple(m for pm in part_marks for m in pm)
      hyph_bare = _strip_all_accents(r)
      clean_bare = hyph_bare.replace("-", "")
      n_acc = sum(1 for m in marks if m)
      # TS pattern (`प्रोक्षि॑त॒ इति॒ प्र-उक्षि॑तः`, `सो॒मा॒रौ॒द्रमिति॒ सोमा-रौ॒द्रम्`):
      # P1 has ZERO classical marks (got spurious U from `इति॒`), while P2 carries explicit marks & accent.
      if n_acc >= 2 and not has_pluta and not _is_valid_dual_accent(hyph_bare, clean_bare, marks):
        p0_has_cl = bool(regex.search(r"[\u0951\u0952]", parts[0]))
        p1_has_cl = any(regex.search(r"[\u0951\u0952]", p) for p in parts[1:])
        p0_acc = sum(1 for m in part_marks[0] if m)
        rest_acc = sum(1 for pm in part_marks[1:] for m in pm if m)
        if (not p0_has_cl) and p0_acc >= 1 and p1_has_cl and rest_acc == 1:
          part_marks[0] = tuple("" for _ in part_marks[0])
          marks = tuple(m for pm in part_marks for m in pm)
          n_acc = 1
      if n_acc <= 1 or (n_acc == 2 and (has_pluta or _is_valid_dual_accent(hyph_bare, clean_bare, marks))):
        # Guard for unfused `<LEFT> इति॑ <P1>-<mono_P2>` with zero marks on right when `<LEFT>` is all-anudātta.
        if not regex.search(r"[\u0951\u0952]", r) and n_acc == 1 and is_space_iti:
          lu = accent.to_US_accents(left_part)
          if US_UDATTA not in lu and US_SVARITA not in lu and _CL_ANUDATTA in left_part:
            marks = tuple("" for _ in marks)
        return _apply_us_marks_to_hyph(hyph_bare, marks)
    # Fallback: continuous accent contour across `-` (e.g. `सम्-अ॑ष्ट्यै`, `प्राङ्-इ॑व`, `प्रजा-प॑तिः`, `अव॑-अरुन्द्ध`).

  marks_c = _classical_word_to_us_marks(
    r, start_in_pracaya=start_in_pracaya, allow_non_jatya_svarita_after_l=True
  )
  # Fallback when source wrote typo `इति॑` instead of `इति॒` before an ādyudātta right (`महि॑ऽव्रते`, `सुऽकृ॑ताः`)
  if marks_c is None and start_in_pracaya:
    marks_c = _classical_word_to_us_marks(r, start_in_pracaya=False, allow_non_jatya_svarita_after_l=True)
  if marks_c is None:
    return None
  hyph_bare = _strip_all_accents(r.replace("ऽ", "-"))
  clean_bare = hyph_bare.replace("-", "")
  n_acc = sum(1 for m in marks_c if m)
  if n_acc > 2 or (n_acc == 2 and not has_pluta and not _is_valid_dual_accent(hyph_bare, clean_bare, marks_c)):
    return None
  return _apply_us_marks_to_hyph(hyph_bare, marks_c)


def _resolve_trad_iti_gloss(raw_tok: str) -> tuple[str, bool]:
  """Resolve padapāṭha ``X इति Y`` / ``Xरिति`` / pragṛhya ``X इति`` markers.

  Returns ``(resolved_token, already_us)``. When ``already_us=True``, the returned string is
  already in US accent notation (so zero US marks unambiguously means an all-anudātta pada,
  never an unaccented source word).
  """
  tok = _preclean_trad_pp_token(raw_tok)
  if not tok:
    return "", False
  bare = _strip_all_accents(tok)
  if bare == "इति":
    return tok, False
  if bare in _TS_UPASARGA_ITI and regex.search(r"[\u0951\u0952\u1cd0-\u1cff]", tok):
    # Preserve unaccented `प्रेति` only if actually all-anudātta (`प्रे॒ति॒`).
    us_check = accent.to_US_accents(tok)
    if US_UDATTA not in us_check and US_SVARITA not in us_check and _CL_ANUDATTA in tok:
      return _strip_all_accents(_TS_UPASARGA_ITI[bare]), True
    return _TS_UPASARGA_ITI[bare], True

  # Case 1: "<left> (space/ऽ + इति | ेति | ीति | Cिति)<acc> <right>"
  m1 = regex.match(
    r"^(.+)(?:([\sऽ]+)इ[\u0951\u0952]*ति([\u0951\u0952]*)|([ेी])[\u0951\u0952]*ति([\u0951\u0952]*)|([क-ह])ि[\u0951\u0952]*ति([\u0951\u0952]*))\s+(\S+)$",
    tok,
  )
  if m1:
    left_pre = m1.group(1)
    is_space_iti = m1.group(2) is not None
    is_fused_v = m1.group(4) is not None
    iti_acc = m1.group(3) if is_space_iti else (m1.group(5) if is_fused_v else m1.group(7))
    right = m1.group(8)
    if _iti_left_right_compatible(left_pre, right, fused_both=False):
      # If `इति` has `॒` (even alongside `॑`, e.g. `इति॒॑`), the following syllable is udātta (not pracaya).
      start_prac = (_CL_SVARITA in (iti_acc or "")) and (_CL_ANUDATTA not in (iti_acc or ""))
      us_right = _parse_iti_right_gloss(
        right, start_in_pracaya=start_prac, left_part=left_pre, is_space_iti=is_space_iti
      )
      if us_right is not None:
        return us_right, True

  # Case 2: vowel-fused right "<left>(space/ऽ+इ | े | ी | Cि)<pre_acc>(त्य<matra><nasal> | ती<nasal>)<acc2><right_tail>"
  # Use non-accent start for right_tail (or empty tail for monosyllabic pragṛhyas like `ऊँ॒ऽइत्यूँ॑`)
  # so `acc2` never backtracks a trailing `॑`/`॒` into `right_tail`.
  m2 = regex.match(
    r"^(.+)(?:([\sऽ]*)इ|[ेी]|[क-ह]ि)([\u0951\u0952]*)(?:त्य([ाुूृॄेैोौ]?)|ती)([ँं]?)([\u0951\u0952]*)(?:([^\s\u0951\u0952]\S*))?$",
    tok,
  )
  if m2:
    left_pre, sp_sep, pre_acc, matra, nasal, acc2, right_tail = (
      m2.group(1),
      m2.group(2),
      m2.group(3) or "",
      m2.group(4),
      m2.group(5) or "",
      m2.group(6) or "",
      m2.group(7) or "",
    )
    if matra is None:
      lb = _strip_all_accents(left_pre)
      init_v = ("ई" if lb.startswith("ई") else "इ") + nasal
    else:
      init_v = _ITI_TYV_VOWEL_MAP[matra] + nasal
    if _CL_ANUDATTA in acc2:
      right = init_v + _CL_ANUDATTA + right_tail
      start_prac = False
    elif _CL_SVARITA in acc2 or (_CL_SVARITA in pre_acc and not acc2):
      right = init_v + right_tail
      start_prac = True
    else:
      right = init_v + right_tail
      start_prac = False
    if _iti_left_right_compatible(left_pre, right, fused_both=(sp_sep is None)):
      us_right = _parse_iti_right_gloss(
        right, start_in_pracaya=start_prac, left_part=left_pre, is_space_iti=False
      )
      if us_right is not None:
        return us_right, True

  # Case 3: trailing pragṛhya "<pada> इति" or "<pada>ऽइति"
  if regex.search(r"(?:\s+|ऽ)इ[\u0951\u0952]*ति[\u0951\u0952]*$", tok):
    if regex.search(r"[\u0951\u0952\u1cd0-\u1cff]", tok):
      us = accent.to_US_accents(tok)
      cleaned = regex.sub(r"(?:\s+|ऽ)इ[\u1cd3\u1cd9]?ति[\u1cd3\u1cd9]?$", "", us).strip()
      return cleaned, True
    return regex.sub(r"(?:\s+|ऽ)इति$", "", tok).strip(), False

  # Case 4: standalone "<stem>रिति" without gloss -> "<stem>ः"
  if regex.search(r"रि[\u0951\u0952]*ति[\u0951\u0952]*$", tok) and " " not in tok:
    if regex.search(r"[\u0951\u0952\u1cd0-\u1cff]", tok):
      us = accent.to_US_accents(tok)
      cleaned = regex.sub(r"रि[\u1cd3\u1cd9]?ति[\u1cd3\u1cd9]?$", "ः", us)
      return cleaned, True
    return regex.sub(r"रिति$", "ः", tok), False

  return tok, False


def _apply_us_marks_to_hyph(hyph_bare: str, marks: Sequence[str]) -> str:
  if not marks or all(m == "" for m in marks):
    return hyph_bare
  parts = [p for p in hyph_bare.split("-") if p]
  rendered: list[str] = []
  idx = 0
  for p in parts:
    k = ss._fast_syllable_count(p)
    sub = marks[idx : idx + k]
    idx += k
    rendered.append(ss._fast_apply_us_marks(p, sub))
  return "-".join(rendered)


def normalize_trad_pp_token(raw_tok: str, *, is_pada_start: bool = False) -> TradPada | None:
  """Normalize one ``।``-delimited traditional padapāṭha token to a :class:`TradPada`."""
  has_pluta = bool(re.search(r"[३3]|\(३\)|\(3\)", raw_tok))
  tok, already_us = _resolve_trad_iti_gloss(raw_tok)
  if not tok:
    return None
  tok = tok.replace("\u200d", "").replace("\u200c", "")
  tok = tok.replace("᳡", _CL_SVARITA).replace("\u1cd6", _CL_SVARITA)
  tok = tok.replace("ᳫँ", "ँ").replace("ᳫं", "ं")
  has_pluta = has_pluta or bool(re.search(r"[३3]|\(३\)|\(3\)", tok))
  tok = re.sub(r"\([०-९0-9]+\)", "", tok)
  tok = re.sub(r"[०-९0-9\[\]:;,.]+", "", tok)
  tok = tok.replace("।", "").replace("॥", "").strip()
  tok = tok.replace("ऽ", "-")
  tok = re.sub(r"-{2,}", "-", tok).strip("-")
  if not tok or not _DEVA_LETTER_RE.search(tok):
    return None

  hyph_bare = _strip_all_accents(tok)
  clean_bare = hyph_bare.replace("-", "")
  if not clean_bare or not _DEVA_LETTER_RE.search(clean_bare):
    return None

  n_syl = ss._fast_syllable_count(clean_bare)
  if n_syl == 0:
    return None

  # Already US-accented (from `इति` gloss, pragṛhya/r-stem, or TS upasarga+iti)?
  if already_us or US_UDATTA in tok or US_SVARITA in tok:
    syls = ss._fast_scan_deva_syllables(tok.replace("-", ""))
    if len(syls) != n_syl:
      return None
    marks = tuple(
      "U" if US_UDATTA in mks else ("S" if US_SVARITA in mks else "")
      for mks, _ in syls
    )
    us_form = _apply_us_marks_to_hyph(hyph_bare, marks)
    return TradPada(us_form, hyph_bare, clean_bare, marks, is_pada_start, has_pluta)

  tok = _fix_virama_trailing_accents(tok)

  # Pure classical dependent accents -> convert via shatapatha_solver.classical_padapatha_to_us
  has_classical = (_CL_ANUDATTA in tok) or (_CL_SVARITA in tok)
  if not has_classical:
    # Unmarked monosyllable: pure enclitics (`च`, `वा`, `मे`, `नः`, `वः`, `त्वा`, `नौ`, `कम्`, ...)
    # are anudātta; ambiguous monosyllables (`मा` = prohibitive `मा᳓` vs enclitic `मा॒`; `ते` = `ते᳓` vs `ते॒`;
    # `वाम्` = `वा᳓म्` vs `वा॒म्`) carry explicit `॒` when enclitic, so unmarked = udātta!
    _UNAMBIGUOUS_ENCLITICS = ENCLITIC_8118_SET | {"मे", "नः", "वः", "त्वा", "नौ"}
    if n_syl == 1:
      if clean_bare in _UNAMBIGUOUS_ENCLITICS:
        marks = ("",)
      else:
        marks = ("U",)
      return TradPada(_apply_us_marks_to_hyph(hyph_bare, marks), hyph_bare, clean_bare, marks, is_pada_start, has_pluta)
    # Multi-syllable with ZERO classical marks: unaccented/unmarked source (skip — do not guess!)
    return None

  parsed = ss.classical_padapatha_to_us(tok.replace("-", "ऽ"))
  if parsed is not None:
    _, marks, _ = parsed
    if len(marks) == n_syl:
      # Guard against non-jātya svarita from classical OCR glitches
      syls = ss._fast_scan_deva_syllables(clean_bare)
      fixed = list(marks)
      for i, m in enumerate(fixed):
        if m == "S" and i < len(syls) and not syls[i][1]:
          fixed[i] = "U"
      marks_t = tuple(fixed)
      us_form = _apply_us_marks_to_hyph(hyph_bare, marks_t)
      return TradPada(us_form, hyph_bare, clean_bare, marks_t, is_pada_start, has_pluta)

  # Fallback: accent.to_US_accents
  us_try = accent.to_US_accents(tok)
  syls = ss._fast_scan_deva_syllables(us_try.replace("-", ""))
  if len(syls) != n_syl:
    return None
  marks_f = tuple(
    "U" if US_UDATTA in mks else ("S" if (US_SVARITA in mks and is_j) else ("U" if US_SVARITA in mks else ""))
    for mks, is_j in syls
  )
  # Reject corrupted multi-accent unless dual-accent compound / -तवै / pluta
  n_acc = sum(1 for m in marks_f if m)
  if n_acc > 2:
    return None
  if n_acc == 2 and not has_pluta and not _is_valid_dual_accent(hyph_bare, clean_bare, marks_f):
    return None
  return TradPada(_apply_us_marks_to_hyph(hyph_bare, marks_f), hyph_bare, clean_bare, marks_f, is_pada_start, has_pluta)


def _is_valid_dual_accent(hyph_bare: str, clean_bare: str, marks: Sequence[str]) -> bool:
  if sum(1 for m in marks if m) != 2:
    return False
  norm_c = clean_bare.replace("ँ", "ं")
  if ss._is_dual_accent_word(ss._normalize_lookup_key(norm_c)):
    return True
  if any(norm_c.startswith(p) or hyph_bare.startswith(p) for p in DEVATA_DVANDVA_PREFIXES + VANASPATYADI_PREFIXES):
    return True
  if norm_c.endswith(("तवै", "तवा")) and marks[0] and marks[-1]:
    return True
  return False


_STRAY_ITI_CONT_RE = regex.compile(
  r"^इ[\u0951\u0952]*(?:ति[\u0951\u0952]*\s+\S+|(?:त्य[ाुूृॄेैोौ]?|ती)[ँं]?[\u0951\u0952]*\S+)$"
)


def parse_trad_padapatha(pp_body: str) -> list[TradPada]:
  """Parse a traditional padapāṭha Markdown body into normalized :class:`TradPada` items."""
  out: list[TradPada] = []
  # Split lines first to track pāda-initial tokens cleanly.
  lines = [ln.strip() for ln in pp_body.splitlines() if ln.strip()]
  for line_idx, line in enumerate(lines):
    # Split on `।` or `॥`, preserving delimiter to detect `॥` boundaries.
    chunks = regex.split(r"([।॥]+)", line)
    # Rejoin stray single-daṇḍa-split `इति` glosses like `उ॒प॒मा । इत्यु॑प॒माः` -> `उ॒प॒मा इत्यु॑प॒माः`.
    merged: list[tuple[str, bool]] = []  # (chunk_text, is_pada_start)
    next_is_start = True  # Every line in traditional padapāṭha starts a pāda/hemistich.
    had_double_danda = False
    for ch in chunks:
      if not ch or not ch.strip():
        continue
      ch_s = ch.strip()
      if regex.fullmatch(r"[।॥]+", ch_s):
        if "॥" in ch_s:
          next_is_start = True
          had_double_danda = True
        continue
      # Skip pure verse numbers like `११०.१` or `१`
      if not _DEVA_LETTER_RE.search(ch_s):
        continue
      ch_pre = _preclean_trad_pp_token(ch_s)
      if merged and not had_double_danda and _STRAY_ITI_CONT_RE.match(ch_pre):
        prev_ch, prev_start = merged[-1]
        cand_merged = prev_ch + " " + ch_s
        _, cand_is_us = _resolve_trad_iti_gloss(cand_merged)
        if cand_is_us:
          merged[-1] = (cand_merged, prev_start)
          continue
      merged.append((ch_s, next_is_start))
      next_is_start = False
      had_double_danda = False

    for ch_s, is_start in merged:
      tp = normalize_trad_pp_token(ch_s, is_pada_start=is_start)
      if tp is not None:
        out.append(tp)
  return out


# ---------------------------------------------------------------------------
# Vedaweb Morph parser (embedded in RV files)
# ---------------------------------------------------------------------------

@dataclasses.dataclass(frozen=True)
class VedawebMorphInfo:
  lemma_deva: str
  is_verb: bool
  is_vocative: bool
  is_neuter: bool
  case: str
  tense: str
  mood: str
  voice: str
  raw_feats: str


_VW_MORPH_BLOCK_RE = re.compile(r"\*\*Morph\*\*\s*(.*?)(?:\n_________|</details>|\Z)", re.S)
_VW_ENTRY_RE = re.compile(
  r"^\s*([^\s←]+)\s*←\s*([^\n(]+?)\s*\(([^)]+)\)\s*\n\s*\{([^}]*)\}",
  re.M,
)


def _strip_iast_accents_preserving_sh(s: str) -> str:
  """Strip acute/grave accents from IAST vowels while preserving ``ś``/``Ś`` (U+015B/U+015A)."""
  import unicodedata
  # Guard precomposed ś/Ś before NFD decomposition (since ś = s + \u0301!).
  guarded = s.replace("ś", "\ue001").replace("Ś", "\ue002")
  nfd = unicodedata.normalize("NFD", guarded)
  stripped = "".join(c for c in nfd if c not in ("\u0301", "\u0300"))
  nfc = unicodedata.normalize("NFC", stripped)
  nfc = nfc.replace("\ue001", "ś").replace("\ue002", "Ś")
  return nfc.replace("r̥̄", "ṝ").replace("r̥", "ṛ").replace("l̥", "ḷ")


def parse_vedaweb_morph(file_text: str) -> dict[str, list[VedawebMorphInfo]]:
  """Parse ``**Morph**`` entries from an RV ``Vedaweb annotation`` block.

  Returns a mapping ``bare_deva_key -> list[VedawebMorphInfo]``.
  """
  if "**Morph**" not in file_text:
    return {}
  m_blk = _VW_MORPH_BLOCK_RE.search(file_text)
  if not m_blk:
    return {}
  out: dict[str, list[VedawebMorphInfo]] = {}
  for m in _VW_ENTRY_RE.finditer(m_blk.group(1)):
    form_clean = _strip_iast_accents_preserving_sh(m.group(1).strip())
    lemma_raw = m.group(2).strip().split("~")[0].strip().lstrip("√").rstrip("-")
    lemma_raw = re.sub(r"\s*-\s*[0-9०-९]+\s*$", "", lemma_raw)
    lemma_clean = _strip_iast_accents_preserving_sh(lemma_raw)
    kind = m.group(3).strip().lower()
    feats = m.group(4).strip()

    form_deva = sanscript.transliterate(form_clean.lower(), sanscript.IAST, sanscript.DEVANAGARI)
    form_deva = form_deva.replace("ळ्ह", "ढ").replace("ळ", "ड")
    lemma_deva = sanscript.transliterate(lemma_clean.lower(), sanscript.IAST, sanscript.DEVANAGARI)
    lemma_deva = lemma_deva.replace("ळ्ह", "ढ").replace("ळ", "ड")

    feat_map: dict[str, str] = {}
    for kv in feats.split(","):
      if ":" in kv:
        fk, fv = kv.split(":", 1)
        feat_map[fk.strip().lower()] = fv.strip().upper()
    case = feat_map.get("case", "")
    tense = feat_map.get("tense", "")
    mood = feat_map.get("mood", "")
    voice = feat_map.get("voice", "")
    is_verb = bool(mood or ("root" in kind and not case and (tense or "person" in feat_map)))
    is_voc = case == "VOC"
    is_neut = feat_map.get("gender", "") == "N"
    info = VedawebMorphInfo(lemma_deva, is_verb, is_voc, is_neut, case, tense, mood, voice, feats)
    key = ss._normalize_lookup_key(form_deva)
    out.setdefault(key, []).append(info)
    # Also register anusvāra / compound-sandhi-unfolded alias so `गंगे` matches `गङ्गे` and `मरुद्वृधे` matches `मरुत्वृधे`
    alias = re.sub(r"ङ्(?=[कखगघ])|ञ्(?=[चछजझ])|ण्(?=[टठडढ])|न्(?=[तथदध])|म्(?=[पफबभ])", "ं", key)
    if alias != key:
      out.setdefault(alias, []).append(info)
  return out


def _stem_final_idx_for_stem(bare_deva: str, n_syl: int, stem_deva: str = "") -> int:
  """Compute stem-final syllable index, accounting for consonant-stem (हलन्त) vowel endings."""
  if stem_deva:
    st_syl = ss._fast_syllable_count(stem_deva)
    if stem_deva.endswith("्") and 1 <= st_syl < n_syl:
      return st_syl - 1
    if 1 <= st_syl <= n_syl:
      return st_syl - 1
  return ss._stem_final_syl_idx(bare_deva, n_syl)


# ---------------------------------------------------------------------------
# Core rule-verified derivation engine
# ---------------------------------------------------------------------------

_KANVA_POST_R_GEMINATE_RE = re.compile(r"र्([क-ह])्\1")


def _norm_for_kosha(word_deva: str) -> str:
  """Normalize Vedic ळ/ळ्ह, Kāṇva post-r gemination (ऊर्ज्जे -> ऊर्जे), and candrabindu."""
  s = ss._normalize_lookup_key(word_deva).replace("ळ्ह", "ढ").replace("ळ", "ड")
  return _KANVA_POST_R_GEMINATE_RE.sub(r"र्\1", s)


def _kosha_get_deva(bare_deva: str) -> tuple:
  """Query vidyut.kosha with both anusvāra and homorganic-nasal spellings (fixes इन्द्र/मन्त्र/बृहन्त)."""
  norm = _norm_for_kosha(bare_deva)
  slp = ss._deva_to_slp(norm)
  ents = ss._kosha_get_slp(slp)
  if not ents:
    slp_hom = ss._slp_anusvara_to_homorganic(slp)
    if slp_hom != slp:
      ents = ss._kosha_get_slp(slp_hom)
  if not ents and slp.endswith("H"):
    slp_s = slp[:-1] + "s"
    ents = ss._kosha_get_slp(slp_s) or ss._kosha_get_slp(ss._slp_anusvara_to_homorganic(slp_s))
  return ents


def _single_udatta_idx(marks: Sequence[str]) -> int | None:
  idxs = [i for i, m in enumerate(marks) if m == "U"]
  if len(idxs) == 1 and all(m != "S" for m in marks):
    return idxs[0]
  return None


def _single_svarita_idx(marks: Sequence[str]) -> int | None:
  idxs = [i for i, m in enumerate(marks) if m == "S"]
  if len(idxs) == 1 and all(m != "U" for m in marks):
    return idxs[0]
  return None


def _kosha_subanta_info(bare_deva: str) -> tuple[list[tuple[str, str, str, str]], bool, bool, bool]:
  """Query vidyut.kosha for nominal/kṛdanta parses of ``bare_deva``.

  Returns ``(krt_list, can_be_voc, only_voc, is_neuter_only)`` where each item in
  ``krt_list`` is ``(dhatu_slp, krt_name, stem_deva, vibhakti_name)``.
  """
  ents = _kosha_get_deva(bare_deva)
  krt_list: list[tuple[str, str, str, str]] = []
  has_voc = False
  has_non_voc = False
  lingas: set[str] = set()
  for e in ents:
    pe = getattr(e, "pratipadika_entry", None)
    if pe is None:
      continue
    vib = str(getattr(e, "vibhakti", ""))
    lin = str(getattr(e, "linga", ""))
    if lin:
      lingas.add(lin)
    if "Sambodhana" in vib:
      has_voc = True
    else:
      has_non_voc = True
    if hasattr(pe, "krt"):
      dh_slp = pe.dhatu_entry.clean_text
      if dh_slp in _SPURIOUS_KOSHA_DHATUS:
        continue
      krt_name = str(pe.krt).split(".")[-1]
      pr_obj = getattr(pe, "pratipadika", None)
      st_slp = getattr(pr_obj, "text", "") if pr_obj is not None else ""
      st_deva = ss._slp_to_deva(st_slp) if st_slp else ""
      krt_list.append((dh_slp, krt_name, st_deva, vib))
  is_neuter_only = bool(lingas) and all("Napumsaka" in x for x in lingas)
  return krt_list, has_voc, (has_voc and not has_non_voc), is_neuter_only


def _kosha_stems(bare_deva: str) -> list[str]:
  """Return distinct nominal prātipadika stems (Devanagari) from vidyut.kosha."""
  ents = _kosha_get_deva(bare_deva)
  stems: list[str] = []
  seen: set[str] = set()
  for e in ents:
    pe = getattr(e, "pratipadika_entry", None)
    if pe is None:
      continue
    pr_obj = getattr(pe, "pratipadika", None)
    st_slp = getattr(pr_obj, "text", "") if pr_obj is not None else ""
    if not st_slp:
      continue
    st_deva = ss._slp_to_deva(st_slp)
    if st_deva and st_deva not in seen:
      seen.add(st_deva)
      stems.append(st_deva)
  return stems


def _looks_vedic_tinanta_bare(bare_deva: str) -> bool:
  """Conservative check for Vedic finite verbs missed by classical vidyut (e.g. ``शृणुहि``, ``सत्सि``, ``ईशत``)."""
  norm = _norm_for_kosha(bare_deva)
  slp = ss._deva_to_slp(norm)
  if slp.endswith((
    "Ruhi", "nuhi", "Rota", "Rotu", "Roti", "Romi", "RumaH", "Rute", "Rvate",
    "masi", "tana", "Tana", "aTa", "anti", "ante", "anta", "antu", "antAm",
    "azva", "asva", "izva", "uzva", "sva", "Dve", "Dvam", "mahe", "vahe",
    "yAt", "yAtAm", "yAma", "yAH", "eyuH", "eran", "Ita", "ItAm", "tsi", "ata",
  )):
    return True
  return False


def _derive_vibhakti_shift(
  bare_deva: str,
  marks: tuple[str, ...],
  stems: Sequence[str],
  vw_infos: Sequence[VedawebMorphInfo],
) -> str | None:
  """Check Pāṇinian vibhakti accent-shift rules (६.१.१६८, १७०, १७१, १७३, १७४, १७७, २११–२१२)."""
  u_idx = _single_udatta_idx(marks)
  n_syl = len(marks)
  if u_idx is None or n_syl < 2:
    return None
  norm = _norm_for_kosha(bare_deva)
  slp = ss._deva_to_slp(norm)

  # पा॰ ६.१.२११ युष्मदस्मदोर्ङसि / पा॰ ६.१.२१२ ङयि च
  if u_idx == 0:
    if norm in ("मम", "तव"):
      return "युष्मदस्मदोर्ङसि पा॰ ६.१.२११"
    if norm in ("मह्यम्", "तुभ्यम्"):
      return "ङयि च पा॰ ६.१.२१२"

  # पा॰ ६.१.१७७ नामन्यतरस्याम् (`देवाना᳓म्`, `अग्नीना᳓म्`, `पितृ̄णा᳓म्`)
  if u_idx == n_syl - 1 and slp.endswith(("AnAm", "InAm", "UnAm", "FnAm", "ARAm", "IRAm", "URAm", "FRAm")):
    return "नामन्यतरस्याम् पा॰ ६.१.१७७"

  # पा॰ ६.१.१७० अञ्चेश्छन्दस्यसर्वनामस्थानम् (`प्रतीचः᳓`, `समीची᳓`, `उदीचः᳓`, `अवाचः᳓`)
  if u_idx == n_syl - 1 and re.search(r"(?:प्रती|समी|उदी|अवा|परा|दधी|तिरश्च|सध्री|विश्वी|न्या)च(?:ा|े|ः|ि|ी|ीम्|्या|्यै|्याः|्याम्|ोः|ाम्)$", norm):
    return "अञ्चेश्छन्दस्यसर्वनामस्थानम् पा॰ ६.१.१७०"

  # पा॰ ६.१.१७३ शतुरनुमो नद्यजादी (`बृहते᳓`, `महते᳓`, `तुदतः᳓`, `सतः᳓`)
  if u_idx == n_syl - 1 and re.fullmatch(r"(?:बृह|मह)(?:ता|ते|तः|ति|ती|तीम्|त्या|त्यै|त्याः|त्याम्|ताम्|तोः)", norm):
    return "शतुरनुमो नद्यजादी पा॰ ६.१.१७३"

  # Collect candidate stems (from Vedaweb + vidyut)
  all_stems = list(stems) + [v.lemma_deva for v in vw_infos if v.lemma_deva]
  is_weak_vib = slp.endswith((
    "A", "e", "aH", "i", "oH", "Am", "BiH", "ByaH", "ByAm", "su", "zu", "sAm", "zAm", "nAm", "RAm",
  ))
  # पा॰ ६.१.१७१ ऊडिदम्पदाद्यप्पुम्रैद्युभ्यः
  if is_weak_vib and u_idx == n_syl - 1:
    if any(st in PANINI_61171_STEMS for st in all_stems) or norm in (
      "आभ्याम्", "एभिः", "एभ्यः", "एषाम्", "एषु", "आभिः", "आभ्यः", "आसाम्", "आसु", "अयोः",
      "पदा", "पदे", "पदः", "पदि", "पद्भिः", "पद्भ्यः", "पत्सु",
      "अद्भिः", "अद्भ्यः", "अप्सु", "अपाम्", "राया", "राये", "रायः",
      "दिवा", "दिवे", "दिवः", "दिवि", "द्युभिः", "द्युभ्यः", "द्युषु",
      "हृदा", "हृदे", "हृदः", "हृदि", "दता", "दतः", "मासा", "मासः", "पुंसा", "पुंसः",
    ):
      return "ऊडिदम्पदाद्यप्पुम्रैद्युभ्यः पा॰ ६.१.१७१"
    if any(st in PANINI_61168_STEMS for st in all_stems) or norm in (
      "वाचा", "वाचे", "वाचः", "वाचि", "वाग्भिः", "वाक्षु", "वाचाम्",
      "दिशा", "दिशे", "दिशः", "दिशि", "दिक्षु", "विशा", "विशे", "विशः", "विशि", "विक्षु",
      "धिया", "धिये", "धियः", "धियि", "धीभिः", "धीषु", "गवा", "गवे", "गवि", "गवाम्",
      "नावा", "नावे", "नावः", "नावि", "गिरा", "गिरे", "गिरः", "गिरि", "गीर्भिः",
      "पुरा", "पुरे", "पुरः", "पुरि", "पूर्भिः", "धूः", "धुरा", "धुरि",
      "ऋचा", "ऋचे", "ऋचः", "ऋचि", "ऋग्भिः", "ऊर्जा", "ऊर्जे", "ऊर्जः", "इषा", "इषे", "इषः",
    ):
      return "सावेकाचस्तृतीयादिर्विभक्तिः पा॰ ६.१.१६८"

  # पा॰ ६.१.१७४ उदात्तयणो हल्पूर्वात् (`पित्रा᳓`, `मात्रा᳓`, `कर्त्रा᳓`, `तन्वा᳓`, `तन्वे᳓`, `तन्वः᳓`)
  if u_idx == n_syl - 1 and re.search(r"[क-ह]्[रवय](?:ा|े|ः|ि|ी|ै|ाम्|ोः)$", norm):
    if any(st.endswith(("तृ", "सृ", "नु", "धू", "भू", "रु")) for st in all_stems) or norm.endswith((
      "त्रा", "त्रे", "त्राः", "त्री", "तन्वा", "तन्वे", "तन्वः", "तन्वि", "तन्वाम्", "धेन्वा", "धेन्वै",
    )):
      return "उदात्तयणो हल्पूर्वात् पा॰ ६.१.१७४"

  return None


def _derive_compound_svara(
  tp: TradPada,
  lex: ss.UnifiedVedicLexicon,
  tables: GrammarTables,
  vw_infos: Sequence[VedawebMorphInfo],
  *,
  in_subordinate: bool = False,
  sub_rule: str = "",
) -> str | None:
  """Derive accent of a hyphenated (``ऽ``/``-``) padapāṭha word, verified against ``tp.marks``."""
  parts = [p for p in tp.hyph_bare.split("-") if p]
  if len(parts) < 2:
    return None

  n_syl = len(tp.marks)
  n_acc = sum(1 for m in tp.marks if m)
  norm_clean = tp.clean_bare.replace("ँ", "ं")

  # 0. Padapāṭha `ऽ`-marked trailing `सुप्` / `तद्धित` / `इव` (NOT a compound!)
  last_p = parts[-1]
  if last_p == "इव" and len(parts) == 2:
    # `इव` is enclitic (पा॰ ८.१.१८); accent stays on first member.
    n0 = ss._fast_syllable_count(parts[0])
    if n_acc == 1 and any(tp.marks[:n0]):
      return "इव अनुदात्तम् पा॰ ८.१.१८"
    return None

  if last_p in _PP_SUP_SUFFIXES:
    # Check if accent shifted onto the sup suffix (e.g. `अप्-सु᳓`, `पद्-भिः᳓`, `वाग्-भिः᳓`)
    u_idx = _single_udatta_idx(tp.marks)
    if u_idx is not None and u_idx == n_syl - 1:
      vib_r = _derive_vibhakti_shift(tp.clean_bare, tp.marks, _kosha_stems(tp.clean_bare), vw_infos)
      if vib_r:
        return vib_r
    # If left itself has compound `-` (e.g. `देव-हिते-भिः`), analyze left compound!
    if len(parts) >= 3:
      left_hyph = "-".join(parts[:-1])
      left_n = ss._fast_syllable_count(left_hyph.replace("-", ""))
      if left_n < n_syl and not any(tp.marks[left_n:]):
        sub_tp = TradPada(
          _apply_us_marks_to_hyph(left_hyph, tp.marks[:left_n]),
          left_hyph,
          left_hyph.replace("-", ""),
          tp.marks[:left_n],
          tp.is_pada_start,
          tp.has_pluta,
        )
        return _derive_compound_svara(sub_tp, lex, tables, vw_infos)
    return None

  if any(last_p.startswith(px) for px in _PP_TAMAP_PREFIXES) and len(last_p) <= 6:
    n_pre = n_syl - ss._fast_syllable_count(last_p)
    if n_acc == 1 and any(tp.marks[:n_pre]):
      suff = "तमप्" if last_p.startswith("तम") else "तरप्"
      # Also derive the base stem if it is itself a compound (`रत्न-धा᳓-तमम्`)
      if len(parts) >= 3:
        left_hyph = "-".join(parts[:-1])
        sub_tp = TradPada(
          _apply_us_marks_to_hyph(left_hyph, tp.marks[:n_pre]),
          left_hyph,
          left_hyph.replace("-", ""),
          tp.marks[:n_pre],
          tp.is_pada_start,
        )
        base_r = _derive_compound_svara(sub_tp, lex, tables, vw_infos)
        if base_r:
          return f"{base_r}; {suff} पित् अनुदात्तः पा॰ ३.१.४"
      return f"{suff} पित् अनुदात्तः पा॰ ३.१.४"

  if any(last_p.startswith(px) for px in _PP_MATUP_PREFIXES) and len(last_p) <= 7:
    n_pre = n_syl - ss._fast_syllable_count(last_p)
    u_idx = _single_udatta_idx(tp.marks)
    if u_idx is not None:
      if u_idx >= n_pre:
        # Accent on मतुप्: पा॰ ६.१.१७६ ह्रस्वनुड्भ्यां मतुप् vs प्रत्ययस्वरः पा॰ ३.१.३
        left_slp = ss._deva_to_slp(parts[-2])
        if left_slp and left_slp[-1] in ("a", "i", "u", "f", "n", "t", "s", "H"):
          return "ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६"
        return "मतुप् प्रत्ययस्वरः पा॰ ३.१.३"
      return "मतुप् पित् अनुदात्तः पा॰ ३.१.४"

  if last_p.startswith(("ताति", "तातय", "ताते", "तातौ")) or last_p in ("ता", "ताम्", "तया", "तायै", "तायाः", "तायाम्"):
    n_pre = n_syl - ss._fast_syllable_count(last_p)
    u_idx = _single_udatta_idx(tp.marks)
    if u_idx is not None and u_idx == n_pre - 1:
      lbl = "तातिल्" if last_p.startswith("तात") else "तल्"
      return f"{lbl} लिति पा॰ ६.१.१९३"

  if last_p.startswith("त्व") and len(last_p) <= 5:
    n_pre = n_syl - ss._fast_syllable_count(last_p)
    u_idx = _single_udatta_idx(tp.marks)
    if u_idx is not None and u_idx == n_pre:
      return "त्व प्रत्ययस्वरः पा॰ ३.१.३"

  # 1. Dual-accent compounds (`U + U`)
  if n_acc == 2:
    if any(norm_clean.startswith(p) or tp.hyph_bare.startswith(p) for p in VANASPATYADI_PREFIXES):
      return "उभे वनस्पत्यादिषु युगपत् पा॰ ६.२.१४०"
    if any(norm_clean.startswith(p) or tp.hyph_bare.startswith(p) for p in DEVATA_DVANDVA_PREFIXES):
      return "देवताद्वन्द्वे च पा॰ ६.२.१४१"
    if norm_clean.endswith(("तवै", "तवा")) and tp.marks[0] and tp.marks[-1]:
      return "अन्तश्च तवै युगपत् पा॰ ६.१.२००"
    return None

  if n_acc != 1:
    return None

  u_idx = _single_udatta_idx(tp.marks)
  s_idx = _single_svarita_idx(tp.marks)
  p0 = parts[0]
  p_rest = "-".join(parts[1:])
  p_rest_clean = p_rest.replace("-", "")
  n0 = ss._fast_syllable_count(p0)
  end_idx = ss._stem_final_syl_idx(tp.clean_bare, n_syl)

  # 1b. Prefixed finite verb in padapāṭha (e.g. AV `परि-य᳓न्ति`): check before nominal compound!
  if p0 in UPASARGA_ADYUDATTA or p0 == "अभि":
    rest_norm = _norm_for_kosha(p_rest_clean)
    rest_slp = ss._deva_to_slp(rest_norm)
    rest_morph = lex.analyze_morph(rest_norm)
    is_vw_verb = any(v.is_verb for v in vw_infos)
    is_clear_verb = (
      is_vw_verb
      or (rest_morph["is_tinanta"] and (not rest_morph["is_subanta"] or rest_slp.endswith(_CLEAR_TINANTA_ENDINGS_SLP)))
      or _looks_vedic_tinanta_bare(rest_norm)
    )
    if is_clear_verb and u_idx is not None and u_idx >= n0:
      inner_marks = tp.marks[n0:]
      tin_cands = ss._derive_paninian_tinanta_accent(p_rest_clean, rest_morph, sub_rule="")
      for cand_m, cand_r in tin_cands:
        if cand_m == inner_marks and cand_r:
          prefix = f"{sub_rule}; " if sub_rule else ""
          return f"{prefix}तिङि चोदात्तवति पा॰ ८.१.७१, {cand_r.lstrip(', ')}"
      return f"{sub_rule}; तिङि चोदात्तवति पा॰ ८.१.७१" if sub_rule else "तिङि चोदात्तवति पा॰ ८.१.७१"

  # 1c. Compound with unhyphenated `-तम*` / `-तर*` on uttarapada (e.g. `रत्न-धा᳓तमम्`)
  m_sup_tail = re.search(r"(तम|तर)(?:ः|म्|े|ा|ाम्|ाः|ान्|स्य|ेन|ाय|ात्|ेषु|ानि)?$", p_rest_clean)
  if m_sup_tail and m_sup_tail.start() >= 1:
    base_rest = p_rest_clean[: m_sup_tail.start()]
    base_hyph = f"{p0}-{base_rest}"
    base_n = ss._fast_syllable_count(base_hyph.replace("-", ""))
    if 1 <= base_n < n_syl and any(tp.marks[:base_n]) and not any(tp.marks[base_n:]):
      suff = "तमप्" if m_sup_tail.group(1) == "तम" else "तरप्"
      sub_tp = TradPada(
        _apply_us_marks_to_hyph(base_hyph, tp.marks[:base_n]),
        base_hyph,
        base_hyph.replace("-", ""),
        tp.marks[:base_n],
        tp.is_pada_start,
      )
      base_r = _derive_compound_svara(sub_tp, lex, tables, vw_infos)
      if base_r:
        return f"{base_r}; {suff} पित् अनुदात्तः पा॰ ३.१.४"
      return f"{suff} पित् अनुदात्तः पा॰ ३.१.४"

  # 2. Specific Pāṇinian compound sūtras
  # (a) कुरुगार्हपतादि पा॰ ६.२.४२
  if u_idx == 0 and any(norm_clean.startswith(st) for st in tables.kurugarhapatadi if len(st) >= 4):
    return "कुरुगार्हपतादिः पा॰ ६.२.४२"

  # (b) नञ् compound (`अ-` / `अन्-`)
  if p0 in ("अ", "अन्"):
    if u_idx == 0:
      return "नञ्-तत्पुरुषः पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
    if p0 == "अ" and p_rest_clean.startswith(("जर", "मर", "मित्र", "मृत")) and u_idx == n0:
      return "नञो जरमरमित्रमृताः पा॰ ६.२.११६"
    if u_idx == end_idx:
      return "नञ्सुभ्याम् पा॰ ६.२.१७२"

  # (c) सु- compound
  if p0 == "सु":
    if p_rest_clean.startswith("मन") and u_idx == n0:
      return "सोर्मनसी अलोमोषसी पा॰ ६.२.११७"
    if u_idx == n0 and any(p_rest_clean.startswith(k) for k in tables.kratvadi if len(k) >= 3):
      return "क्रत्वादयश्च पा॰ ६.२.११८"
    if u_idx == n0:
      # Check पा॰ ६.२.११९ आद्युदात्तं द्व्यच् छन्दसि: uttarapada stem is disyllabic ādyudātta
      rest_stems = _kosha_stems(p_rest_clean) or [p_rest_clean]
      for rst in rest_stems:
        if ss._fast_syllable_count(rst) == 2:
          r_hits = lex.lookup_stem(rst) or lex.lookup_form(rst)
          if any(len(m) == 2 and m[0] == "U" for m in r_hits):
            return "आद्युदात्तं द्व्यच् छन्दसि पा॰ ६.२.११९"
    if u_idx == end_idx:
      return "नञ्सुभ्याम् पा॰ ६.२.१७२"

  # (d) विश्व- compound (पा॰ ६.२.१०६ बहुव्रीहौ विश्वं संज्ञायाम्)
  if p0 == "विश्व" and u_idx == 1:
    return "बहुव्रीहौ विश्वं संज्ञायाम् पा॰ ६.२.१०६"

  # (e) स- (`सहस्य सः` पा॰ ६.३.८२ + `बहुव्रीहौ प्रकृत्या पूर्वपदम्` पा॰ ६.२.१)
  if p0 == "स" and u_idx == 0:
    return "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१, सहस्य सः पा॰ ६.३.८२"

  # (f) पत्यावैश्वर्ये पा॰ ६.२.१८ (`प्रजा᳓-पतिः`, `व्रत᳓-पतिः`)
  if p_rest_clean.startswith(("पति", "पते", "पत्य", "पतौ", "पती")) and u_idx is not None and u_idx < n0:
    p0_hits = lex.lookup_stem(p0) or lex.lookup_form(p0)
    if any(len(m) == n0 and m == tp.marks[:n0] for m in p0_hits):
      return "पत्यावैश्वर्ये पा॰ ६.२.१८"

  # (g) गति (`उपसर्ग` / `पुरः` / `तिरः` / `अस्तम्` / `नमः` / `अन्तः` / `आविः` / `प्रादुः`) + `क्त` -> गतिरनन्तरः पा॰ ६.२.४९
  gati_set = UPASARGA_ADYUDATTA | {"अभि", "पुरः", "तिरः", "अस्तम्", "नमः", "अन्तः", "आविः", "प्रादुः"}
  if p0 in gati_set:
    krt_list, _, _, _ = _kosha_subanta_info(p_rest_clean)
    is_kta = any(k == "kta" for _, k, _, _ in krt_list) or (
      re.search(r"(?:त|न|ण|ढ|ष्ट|प्त|क्त|ग्ध)(?:ः|म्|े|ौ|ाः|ान्|ै|ा|ाम्|स्य|ेन|ेण|ाय|ात्|ेषु|ेभ्यः|ानाम्)?$", p_rest_clean) is not None
      and not any(x in p_rest_clean for x in ("मान", "माण", "ष्यन्", "यन्त"))
    )
    if is_kta and u_idx is not None and u_idx < n0:
      expected_gati = (1 if p0 in ("अभि", "पुरः", "तिरः", "अस्तम्") else 0)
      if u_idx == expected_gati:
        return "गतिरनन्तरः पा॰ ६.२.४९"

  # (h) गतिकारकोपपदात् कृत् पा॰ ६.२.१३९ (uttarapada is a verified kṛdanta & keeps its kṛdanta accent!)
  rest_marks = tp.marks[n0:]
  if any(rest_marks):
    krt_r = _derive_krdanta_svara(p_rest_clean, rest_marks, lex, allow_kvip_uttarapada=True)
    if krt_r is not None:
      return f"गतिकारकोपपदात् कृत् पा॰ ६.२.१३९ ({krt_r})"
    # Also check shatapatha_solver's battle-tested kṛdanta+compound rules!
    ss_cands = ss._derive_paninian_krdanta_and_compound_accents(tp.hyph_bare, lex)
    for cand_m, cand_r in ss_cands:
      if cand_m == tp.marks and cand_r:
        if "६.२.१३९" in cand_r or "६.२.४९" in cand_r or "६.२.१८" in cand_r:
          return cand_r

  # (i) पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१ / ६.२.२ (accent inside p0 matches p0's attested stem prakṛtisvara!)
  if u_idx is not None and u_idx < n0:
    p0_hits = lex.lookup_stem(p0) or lex.lookup_form(p0)
    if not p0_hits and p0.endswith("े") and len(p0) >= 2:
      p0_hits = lex.lookup_stem(p0[:-1]) or lex.lookup_form(p0[:-1])
    if p0_hits:
      top_p0 = max(p0_hits.items(), key=lambda kv: sum(kv[1].values()))[0]
      if len(top_p0) == n0 and top_p0 == tp.marks[:n0]:
        if p0 in gati_set or p0 in PHIT_412_NIPATAS:
          return "पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
        return "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१"

  # (j) Vibhakti shift on compound uttarapada (e.g. `-ना᳓म्` पा॰ ६.१.१७७)
  if u_idx == n_syl - 1:
    vib_r = _derive_vibhakti_shift(p_rest_clean, rest_marks, _kosha_stems(p_rest_clean), vw_infos)
    if vib_r and "६.१.१७७" in vib_r:
      return vib_r

  # (k) समासस्य पा॰ ६.१.२२३ (antodātta on uttarapada stem-final syllable)
  if u_idx == end_idx:
    return "समासस्य पा॰ ६.१.२२३"

  # (l) Independent svarita on uttarapada `-य` (`तित्स्वरितम् पा॰ ६.१.१८५` inside `६.२.१३९`)
  if s_idx is not None and s_idx >= n0:
    krt_r = _derive_krdanta_svara(p_rest_clean, rest_marks, lex, allow_kvip_uttarapada=True)
    if krt_r is not None:
      return f"गतिकारकोपपदात् कृत् पा॰ ६.२.१३९ ({krt_r})"

  return None


def _derive_krdanta_svara(
  bare_deva: str,
  marks: tuple[str, ...],
  lex: ss.UnifiedVedicLexicon,
  *,
  allow_kvip_uttarapada: bool = False,
) -> str | None:
  """Derive accent of a simplex kṛdanta using vidyut.kosha + verified it-letter rules."""
  n_syl = len(marks)
  u_idx = _single_udatta_idx(marks)
  s_idx = _single_svarita_idx(marks)
  norm = _norm_for_kosha(bare_deva)
  slp = ss._deva_to_slp(norm)

  # Special Pāṇinian kṛdanta rules first
  # 1. पा॰ ६.१.२०० अन्तश्च तवै युगपत्
  if sum(1 for m in marks if m) == 2 and norm.endswith(("तवै", "तवा")) and marks[0] and marks[-1]:
    return "अन्तश्च तवै युगपत् पा॰ ६.१.२००"

  # 2. पा॰ ६.१.२१४ ईडवन्दवृशंसदुहां ण्यतः
  if u_idx == 0 and any(norm.startswith(st) for st in PANINI_61214_STEMS):
    return "ईडवन्दवृशंसदुहां ण्यतः पा॰ ६.१.२१४"

  # 3. पा॰ ३.२.५९ ऋत्विग्दधृक्... (handles halanta stem-final syllable properly!)
  stems = _kosha_stems(norm)
  end_idx = ss._stem_final_syl_idx(norm, n_syl)
  for st in stems:
    st_end = _stem_final_idx_for_stem(norm, n_syl, st)
    if st in PANINI_3259_STEMS and u_idx == st_end:
      if st == "ऋत्विज्":
        return "पा॰ ३.२.५९, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"
      return "पा॰ ३.२.५९, प्रत्ययस्वरः पा॰ ३.१.३"
    if st in PACADYAC_31134_STEMS and u_idx == st_end and n_syl >= 2:
      return "पचाद्यच् पा॰ ३.१.१३४, चितः पा॰ ६.१.१६३"

  # 4. पा॰ ६.१.२०९ जुष्टार्पिते च छन्दसि
  if u_idx == 0 and (norm.startswith("जुष्ट") or norm.startswith("अर्पित")):
    return "जुष्टार्पिते च छन्दसि पा॰ ६.१.२०९"

  # 5. Root-noun / क्विप् uttarapada inside compound (e.g. `रत्न-धा᳓`, `जीव-सूः᳓`, `अग्नि-चि᳓त्`, `सत्य-वि᳓त्`)
  if allow_kvip_uttarapada and u_idx is not None and n_syl <= 2 and u_idx == end_idx:
    if re.search(r"(?:धा|दा|स्था|पा|गा|जा|या|भू|सू|नी|कृत्|जित्|विद्|वित्|सद्|हन्|घ्न|घ्नी|दः|दाः|दम्|जः|जम्|स्थः|स्थम्|गः|गम्|इत्|इज्|वाह्|वहः|वहम्|याज्|यज्|साह्|सहः|चक्ष्|दृश्|भृत्|श्रुत्|हुत्|स्तुत्|स्पृश्|मुच्|युज्|भुज्|रुध्|क्षिप्|तप्|दह्|वह्)", norm):
      return "क्विप् / धातोः पा॰ ६.१.१६२"

  # 6. `shatapatha_solver._derive_paninian_krdanta_and_compound_accents` (ल्यप्, क्त्वा, तुमुन्, क्त, तृन्, तृच्, शतृ, शानच्, यक्, सन्, ईयसुन्, एनप्)
  ss_cands = ss._derive_paninian_krdanta_and_compound_accents(norm, lex)
  for cand_m, cand_r in ss_cands:
    if cand_m == marks and cand_r:
      return cand_r

  # 6b. Reduplicated जुहोत्यादि present participle (`बि᳓भ्रतः`, `द᳓दतः`, `द᳓धतः`, `जु᳓ह्वतः`, `जा᳓ग्रतः`) -> अभ्यस्तानामादिः पा॰ ६.१.१८९
  if u_idx == 0 and n_syl >= 2:
    ents = _kosha_get_deva(norm)
    for e in ents:
      pe = getattr(e, "pratipadika_entry", None)
      if pe is not None and hasattr(pe, "krt") and "Satf" in str(pe.krt):
        if "Juhotyadi" in str(pe.dhatu_entry.dhatu.gana):
          return "अभ्यस्तानामादिः पा॰ ६.१.१८९"
  # 7. vidyut.kosha Krt parses verified against exact it-letter prediction!
  krt_list, _, _, _ = _kosha_subanta_info(norm)
  if not krt_list:
    return None

  # Prefer more specific suffixes (avoid generic `ac`/`a`/`ka` when a specific kṛt also matches)
  def _krt_priority(item: tuple[str, str, str, str]) -> int:
    k = item[1]
    if k in ("lyuw", "Rvul", "tfn", "tfc", "ktin", "tumun", "naN", "anIyar", "tavyat", "Ryat", "yat", "ktvA", "kta", "ktavatu", "manin", "asun", "ztran", "kvasu"):
      return 0
    if k in ("GaY", "kAnac", "yuc", "izRuc", "Aluc", "varac", "Gurac"):
      return 1
    return 2

  for dh_slp, krt_name, st_deva, _vib in sorted(krt_list, key=_krt_priority):
    rule = _VIDYUT_KRT_RULES.get(krt_name)
    if rule is None:
      continue
    krt_deva, mode, sutra = rule
    if mode == "init":
      if u_idx == 0 and n_syl >= 2:
        return f"{krt_deva} {sutra}"
    elif mode == "pre_suffix":
      # लित् पा॰ ६.१.१९३: udātta strictly on the syllable immediately BEFORE the लित् suffix!
      if u_idx is not None and n_syl >= 2:
        # `-अन` (ल्युट्) -> syl before `-अन`, `-अक` (ण्वुल्) -> syl before `-अक`, `-अम्` (णमुल्) -> syl before `-अम्`
        st_syl = ss._fast_syllable_count(st_deva) if st_deva else n_syl
        if krt_name == "lyuw" and re.search(r"[नण](?:म्|ः|े|ात्|स्य|ेन|ेण|ाय|ेषु|ानि)?$", norm) and u_idx == max(0, st_syl - 2):
          return f"{krt_deva} {sutra}"
        if krt_name == "Rvul" and re.search(r"क(?:ः|म्|े|ाः|ान्|स्य|ेन|ाय|ात्|ेषु)?$", norm) and u_idx == max(0, st_syl - 2):
          return f"{krt_deva} {sutra}"
        if krt_name == "Ramul" and norm.endswith("म्") and u_idx == n_syl - 2:
          return f"{krt_deva} {sutra}"
    elif mode == "stem_final":
      st_end = _stem_final_idx_for_stem(norm, n_syl, st_deva)
      if u_idx == st_end and n_syl >= 2:
        return f"{krt_deva} {sutra}"
    elif mode == "svarita":
      if s_idx == end_idx:
        return f"{krt_deva} {sutra}"
      # Also allow `यतोऽनावः` / `तव्यत्` udātta on `-तव्य`
      if krt_name == "tavyat" and u_idx == max(0, end_idx - 1):
        return "तव्य प्रत्ययस्वरः पा॰ ३.१.३"
    elif mode == "yat_or_svarita":
      st_syl = ss._fast_syllable_count(st_deva) if st_deva else n_syl
      if s_idx == end_idx:
        return "यत् तित्स्वरितम् पा॰ ६.१.१८५"
      if u_idx == 0 and st_syl == 2 and norm.find("य") > 0:
        return "यत् यतोऽनावः पा॰ ६.१.२१३"
    elif mode == "penult":
      st_syl = ss._fast_syllable_count(st_deva) if st_deva else n_syl
      if u_idx == max(0, st_syl - 2) and "नीय" in norm or "णीय" in norm:
        return f"{krt_deva} {sutra}"

  return None


def _derive_taddhita_svara(bare_deva: str, marks: tuple[str, ...]) -> str | None:
  """Derive high-confidence Pāṇinian taddhita accents verified against ``marks``."""
  n_syl = len(marks)
  u_idx = _single_udatta_idx(marks)
  s_idx = _single_svarita_idx(marks)
  if n_syl < 2:
    return None
  norm = _norm_for_kosha(bare_deva)
  slp = ss._deva_to_slp(norm)
  end_idx = ss._stem_final_syl_idx(norm, n_syl)

  # 1. एनप् पा॰ ५.३.३५ (`दक्षिणे᳓न`, `उत्तरे᳓ण`, `पूर्वे᳓ण`, `अपरे᳓ण`, `अधरे᳓ण`, `अन्तरे᳓ण`)
  if norm in ("दक्षिणेन", "उत्तरेण", "पूर्वेण", "अपरेण", "अधरेण", "अन्तरेण") and u_idx == n_syl - 2:
    return "एनप् पा॰ ५.३.३५, प्रत्ययस्वरः पा॰ ३.१.३"

  # 2. पा॰ ५.३.३९ असि (`पुरः᳓`, `अधः᳓`, `अवः᳓`)
  if norm in PANINI_5339_ASI and u_idx == n_syl - 1:
    return "असि पा॰ ५.३.३९, प्रत्ययस्वरः पा॰ ३.१.३"

  # 3. अस्ताति (`पुरस्ता᳓त्`, `अधस्ता᳓त्`, `उपरिष्टा᳓त्`, `पश्चा᳓त्`, `अवस्ता᳓त्`, `परस्ता᳓त्`)
  if norm in ASTATI_ADVERBS and u_idx == n_syl - 1:
    return "अस्ताति प्रत्ययस्वरः पा॰ ३.१.३"

  # 4. तसिल् / त्रल् / थाल् (लित् पा॰ ६.१.१९३ — udātta on syllable immediately before `-तः`/`-त्र`/`-था`)
  if u_idx == n_syl - 2:
    if slp.endswith("taH") and norm in (
      "अग्रतः", "पृष्ठतः", "दक्षिणतः", "उत्तरतः", "अभितः", "परितः", "उभयतः", "सर्वतः",
      "विश्वतः", "मध्यतः", "अन्ततः", "पार्श्वतः", "मूलतः", "मुखतः", "शिरस्तः", "हृदतः",
    ):
      return "तसिल् लिति पा॰ ६.१.१९३"
    if slp.endswith("tra") and norm in (
      "विश्वत्र", "अन्यत्र", "सर्वत्र", "एकत्र", "उभयत्र", "देवत्रा", "मर्त्यत्रा", "पुरुषत्रा",
    ):
      return "त्रल् लिति पा॰ ६.१.१९३"
    if slp.endswith("TA") and norm in ("सर्वथा", "अन्यथा", "उभयथा", "विश्वथा", "प्रत्नथा", "पूर्वथा", "ऋतुथा"):
      return "थाल् लिति पा॰ ६.१.१९३"

  # 5. ईयसुन् / इष्ठन् (नित् पा॰ ६.१.१९७ — ādyudātta!)
  if u_idx == 0:
    if slp.endswith(("IyAn", "IyAMsam", "IyAMsaH", "IyasA", "Iyase", "IyasaH", "Iyasi", "IyasI", "IyaH")) and n_syl >= 3:
      return "ईयसुन् नित् आद्युदात्तम् पा॰ ६.१.१९७"
    if re.search(r"इष्ठ(?:ः|म्|े|ाः|ान्|स्य|ेन|ाय|ात्|ेषु|ा|ाम्)?$|एष्ठ(?:ः|म्|े|ाः|ान्|स्य|ेन|ाय|ात्|ेषु|ा|ाम्)?$", norm) and n_syl >= 2:
      return "इष्ठन् नित् आद्युदात्तम् पा॰ ६.१.१९७"

  # 6. त्व (पा॰ ५.१.११९, प्रत्ययस्वरः पा॰ ३.१.३) on `-त्व`
  if u_idx == end_idx and n_syl >= 3 and re.search(r"त्व(?:म्|ाय|स्य|ेन|े|ात्)$", norm):
    return "त्व पा॰ ५.१.११९, प्रत्ययस्वरः पा॰ ३.१.३"

  # 7. मयट् (प्रत्ययस्वरः पा॰ ३.१.३ on `-म᳓य`)
  if u_idx is not None and n_syl >= 3 and re.search(r"मय(?:ः|म्|ी|ीम्|ेन|ाय|स्य|े|ाः|ान्|ानि)?$", norm):
    if u_idx == max(0, end_idx - 1):
      return "मयट् प्रत्ययस्वरः पा॰ ३.१.३"

  # 8. तमप् / तरप् (`अनुदात्तौ सुप्पितौ पा॰ ३.१.४`) on unhyphenated superlatives/comparatives
  if u_idx is not None and n_syl >= 3:
    m_sup = re.search(r"(तम|तर)(?:ः|म्|े|ा|ाम्|ाः|ान्|स्य|ेन|ाय|ात्|ेषु|ानि)?$", norm)
    if m_sup and u_idx < n_syl - 2:
      suff = "तमप्" if m_sup.group(1) == "तम" else "तरप्"
      return f"{suff} पित् अनुदात्तः पा॰ ३.१.४"

  # 9. मतुप् (`-मन्त्`/`-वन्त्`) unhyphenated
  if u_idx is not None and n_syl >= 3:
    m_mat = re.search(r"(?:वन्त|मन्त|वान्|मान्|वतः|मतः|वते|मते|वता|मता|वतीः|मतीः|वतीम्|मतीम्|वती|मती|वत्सु|मत्सु|वद्भिः|मद्भिः|वद्भ्यः|मद्भ्यः|वत्|मत्)$", norm)
    if m_mat:
      if u_idx >= n_syl - 2 and slp.endswith(("vAn", "mAn", "vantaH", "mantaH", "vantam", "mantam", "vatA", "matA", "vate", "mate", "vataH", "mataH", "vatI", "matI", "vatIH", "matIH", "vatIm", "matIm", "vat", "mat")):
        return "ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६" if u_idx == end_idx else "मतुप् प्रत्ययस्वरः पा॰ ३.१.३"
      if u_idx < n_syl - 2:
        return "मतुप् पित् अनुदात्तः पा॰ ३.१.४"

  # 10. तल् (`-ता`) unhyphenated with `लिति पा॰ ६.१.१९३` (`देव᳓ता`, `जन᳓ता`, `पुरु᳓षता`)
  if u_idx == n_syl - 2 and n_syl >= 3 and norm.endswith(("ता", "ताम्", "तया", "तायै", "तायाः", "तायाम्")) and norm not in ("होता", "दाता", "कर्ता", "नेता", "पोता", "सविता", "पिता", "माता", "भ्राता", "दुहिता", "स्वसा"):
    if norm.startswith(("देवता", "जनता", "बन्धुता", "मित्रता", "पुरुता", "वसुता", "अमृतता", "वीरता", "पुरुषता")):
      return "तल् लिति पा॰ ६.१.१९३"

  # 11. यत् taddhita (`तित्स्वरितम् पा॰ ६.१.१८५`), excluding pronouns (`अन्य`, `स्य`, `त्य`) and `-स्य` genitives
  if (
    s_idx == end_idx
    and not slp.endswith("sya")
    and slp.endswith(("yaH", "yam", "yA", "ye", "yAH", "yAn", "yena", "yAya", "yAt", "yezu", "yAni"))
    and not any(norm.startswith(st) for st in _NON_YAT_STEMS)
  ):
    return "यत् तित्स्वरितम् पा॰ ६.१.१८५"

  return None


def derive_mantra_svara_vyutpatti(
  padas: Sequence[TradPada],
  *,
  lex: ss.UnifiedVedicLexicon | None = None,
  tables: GrammarTables | None = None,
  vedaweb_morph: dict[str, list[VedawebMorphInfo]] | None = None,
  context_text: str = "",
  include_avyutpanna: bool = True,
) -> list[tuple[str, str | None]]:
  """Derive concise, verified Pāṇinian/Uṇādi/Phiṭ accent rules for every pada in order.

  When ``include_avyutpanna=True`` (default), returns one ``(us_pada, rule_or_None)``
  tuple per pada in mantra order, with ``None`` for *avyutpanna* padas (rendered as
  bare ``- <us_pada>`` without comment). When ``include_avyutpanna=False``, skips
  *avyutpanna* padas.
  """
  if not padas:
    return []
  if lex is None:
    lex = ss.UnifiedVedicLexicon.load_or_build()
  if tables is None:
    tables = load_grammar_tables()
  vw_map = vedaweb_morph or {}

  # Compute clause contexts for subordinate-verb detection (यद् / हि / यदि / आम्रेडित)
  bare_seq = [p.clean_bare for p in padas]
  clause_ids: list[int] = []
  cid = 0
  for i, p in enumerate(padas):
    if i > 0 and p.is_pada_start:
      cid += 1
    clause_ids.append(cid)
  clause_ctx = ss._detect_clause_contexts(
    bare_seq, context_text or " ".join(bare_seq), lex, clause_ids=clause_ids
  )

  # Pre-check which tokens are finite verbs (for `गति` `पा॰ ८.१.७१` lookahead)
  def _is_finite_verb(idx: int) -> bool:
    p = padas[idx]
    b = _norm_for_kosha(p.clean_bare)
    if b in ENCLITIC_8118_SET or b in ENCLITIC_PRONOUN_RULE or b in UPASARGA_ADYUDATTA or b == "अभि":
      return False
    vw = vw_map.get(b, ())
    if vw:
      return any(v.is_verb for v in vw)
    m = lex.analyze_morph(b)
    if m["is_tinanta"] and (not m["is_subanta"] or ss._deva_to_slp(b).endswith(_CLEAR_TINANTA_ENDINGS_SLP)):
      return True
    return _looks_vedic_tinanta_bare(b)

  results: list[tuple[str, str | None]] = []
  for i, tp in enumerate(padas):
    deriv = _derive_single_pada(
      i, tp, padas, clause_ctx[i], lex, tables, vw_map, _is_finite_verb
    )
    if deriv or include_avyutpanna:
      results.append((tp.us_form, deriv))
  return results


def _derive_single_pada(
  idx: int,
  tp: TradPada,
  padas: Sequence[TradPada],
  cctx: dict,
  lex: ss.UnifiedVedicLexicon,
  tables: GrammarTables,
  vw_map: dict[str, list[VedawebMorphInfo]],
  is_finite_verb_fn,
) -> str | None:
  """Derive a single pada's accent, strictly verified against ``tp.marks``."""
  marks = tp.marks
  n_syl = len(marks)
  n_acc = sum(1 for m in marks if m)
  norm = _norm_for_kosha(tp.clean_bare)
  vw_infos = vw_map.get(norm, ())
  is_unaccented = n_acc == 0

  # =========================================================================
  # TIER 1: Unaccented (सर्वानुदात्त) padas — वाक्य-स्वरः
  # =========================================================================
  if is_unaccented:
    # 1a. Enclitic pronoun replacements (पा॰ ८.१.२०–२३)
    if norm in ENCLITIC_PRONOUN_RULE:
      return ENCLITIC_PRONOUN_RULE[norm]
    # 1b. Always-anudātta enclitics (पा॰ ८.१.१८)
    if norm in ENCLITIC_8118_SET:
      return "अनुदात्तम्, पा॰ ८.१.१८"
    # 1c. Anvādeśa इदम् / एन (पा॰ २.४.३२ / २.४.३४)
    if norm in ANVADESHA_2432_SET:
      return "अन्वादेशे अनुदात्तम्, पा॰ २.४.३२"
    if norm in ANVADESHA_2434_SET:
      return "अन्वादेशे अनुदात्तम्, पा॰ २.४.३४"
    # 1d. फि॰ ४.१० त्वत्त्वसमसिमेत्यनुच्चानि
    if norm in PHIT_410_SET:
      return "अनुदात्तम्, फि॰ ४.१०"
    # 1e. फि॰ ४.१७ यथेति पादान्ते
    if norm == "यथा" and (idx == len(padas) - 1 or padas[idx + 1].is_pada_start):
      return "यथेति पादान्ते अनुदात्तम्, फि॰ ४.१७"
    # 1f. आम्रेडित (पा॰ ८.१.३)
    if idx > 0 and not tp.is_pada_start and _norm_for_kosha(padas[idx - 1].clean_bare) == norm and any(padas[idx - 1].marks):
      return "आम्रेडितम् अनुदात्तम्, पा॰ ८.१.३"
    # 1g. Unaccented गति / उपसर्ग (पा॰ ८.१.७० गतिर्गतौ / पा॰ ८.१.७१ तिङि चोदात्तवति)
    if norm in UPASARGA_ADYUDATTA or norm == "अभि":
      if idx + 1 < len(padas):
        nxt_b = _norm_for_kosha(padas[idx + 1].clean_bare)
        if nxt_b in UPASARGA_ADYUDATTA or nxt_b == "अभि":
          return "गतिर्गतौ अनुदात्तम्, पा॰ ८.१.७०"
      # Scan forward in same clause for an accented finite verb
      for j in range(idx + 1, min(len(padas), idx + 6)):
        if padas[j].is_pada_start:
          break
        if any(padas[j].marks) and is_finite_verb_fn(j):
          return "तिङि चोदात्तवति अनुदात्तम्, पा॰ ८.१.७१"
      return "तिङि चोदात्तवति अनुदात्तम्, पा॰ ८.१.७१"

    # 1h. Non-initial vocative (पा॰ ८.१.१९) vs finite verb (पा॰ ८.१.२८)
    if vw_infos:
      if any(v.is_vocative for v in vw_infos):
        return "आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
      if any(v.is_verb for v in vw_infos):
        return "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८"
    krt_list, can_be_voc, only_voc, _ = _kosha_subanta_info(norm)
    morph = lex.analyze_morph(norm)
    # Compound vocatives (e.g. `मरुत्-वृधे`, `शत-क्रतो`, `जात-वेदः`)
    if "-" in tp.hyph_bare and not morph["is_tinanta"]:
      last_part = tp.hyph_bare.split("-")[-1]
      _, last_voc, _, _ = _kosha_subanta_info(last_part)
      if last_voc or last_part.endswith(("े", "ो", "ि", "ु", "न्", "ः", "र", "त", "न", "स", "द", "प", "म", "य", "व")):
        return "आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
    if only_voc:
      return "आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
    if morph["is_tinanta"] or _looks_vedic_tinanta_bare(norm):
      # Guard against vocative-only homographs (e.g. `अग्ने`, `वायवे`? no `वायो`, `सखे`)
      if can_be_voc and not morph["is_tinanta"]:
        return "आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
      return "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८"
    if can_be_voc:
      return "आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"
    return None

  # =========================================================================
  # TIER 2: Pluta dual udātta (`३` with 2 udāttas)
  # =========================================================================
  if tp.has_pluta and n_acc == 2:
    return "वाक्यस्य टेः प्लुत उदात्तः पा॰ ८.२.८२, पूर्वत्रासिद्धम् पा॰ ८.२.१"

  # =========================================================================
  # TIER 3: Pāda-initial / accented vocatives (पा॰ ६.१.१९८ आमन्त्रितस्य च)
  # =========================================================================
  u_idx = _single_udatta_idx(marks)
  if u_idx == 0 and n_syl >= 2:
    if vw_infos and any(v.is_vocative for v in vw_infos):
      return "आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८"
    if not vw_infos:
      _, can_be_voc, only_voc, _ = _kosha_subanta_info(norm)
      if only_voc:
        return "आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८"
      if tp.is_pada_start and "-" in tp.hyph_bare:
        # Pāda-initial compound vocative (`दे᳓व-बर्हिः`, `श᳓त-क्रतो`) where pūrvapada is non-ādyudātta
        cparts = [p for p in tp.hyph_bare.split("-") if p]
        if len(cparts) >= 2:
          p0_hits = lex.lookup_stem(cparts[0]) or lex.lookup_form(cparts[0])
          p0_non_init = bool(p0_hits) and all(len(m) >= 2 and not m[0] and any(m[1:]) for m in p0_hits)
          _, last_voc, _, _ = _kosha_subanta_info(cparts[-1])
          if p0_non_init and last_voc:
            return "आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८"
      if tp.is_pada_start and can_be_voc:
        # Verify the non-vocative stem accent in the corpus is NOT already ādyudātta (avoid false `६.१.१९८` on nom/acc!)
        stems = _kosha_stems(norm)
        non_init_stem = any(
          any(len(m) >= 2 and not m[0] and any(m[1:]) for m in (lex.lookup_stem(st) or ()))
          for st in stems
        )
        if non_init_stem:
          return "आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८"

  # =========================================================================
  # TIER 4: Hyphenated compounds & padapāṭha `ऽ`-suffixes
  # =========================================================================
  if "-" in tp.hyph_bare:
    comp_r = _derive_compound_svara(
      tp, lex, tables, vw_infos,
      in_subordinate=bool(cctx.get("in_subordinate")),
      sub_rule=str(cctx.get("sub_rule", "")),
    )
    if comp_r is not None:
      return comp_r

  # =========================================================================
  # TIER 5: Subanta vibhakti accent shifts (६.१.१६८, १७०, १७१, १७३, १७४, १७७, २११–२१२)
  # Checked before kosha-only verb fallback so `इषे᳓` / `ऊर्जे᳓` are never misparsed as verbs!
  # =========================================================================
  stems = _kosha_stems(norm)
  if not (vw_infos and any(v.is_verb for v in vw_infos)):
    vib_r = _derive_vibhakti_shift(norm, marks, stems, vw_infos)
    if vib_r is not None:
      return vib_r

  # =========================================================================
  # TIER 6: Accented finite verbs (तिङन्तम्)
  # =========================================================================
  morph = lex.analyze_morph(norm)
  norm_slp = ss._deva_to_slp(norm)
  is_verb_vw = bool(vw_infos) and any(v.is_verb for v in vw_infos)
  is_verb_kosha = (
    (not vw_infos)
    and (
      (morph["is_tinanta"] and (not morph["is_subanta"] or norm_slp.endswith(_CLEAR_TINANTA_ENDINGS_SLP)))
      or _looks_vedic_tinanta_bare(norm)
    )
  )
  if (is_verb_vw or is_verb_kosha) and n_acc == 1:
    syn_tag = ""
    if cctx.get("in_subordinate") and cctx.get("sub_rule"):
      syn_tag = str(cctx["sub_rule"])
    elif tp.is_pada_start:
      syn_tag = "पादादावनिघातः पा॰ ८.१.२८"
    else:
      # Check पा॰ ८.१.५९ चवायोगे प्रथमा (first of two clauses linked by `च ... च` / `वा ... वा`)
      has_ch_before = any(_norm_for_kosha(padas[j].clean_bare) in ("च", "वा") for j in range(max(0, idx - 5), idx))
      has_ch_after = any(_norm_for_kosha(padas[j].clean_bare) in ("च", "वा") for j in range(idx + 1, min(len(padas), idx + 5)))
      if has_ch_before and has_ch_after:
        syn_tag = "चवायोगे प्रथमा पा॰ ८.१.५९"
    tin_cands = ss._derive_paninian_tinanta_accent(norm, morph, sub_rule="")
    for cand_m, cand_r in tin_cands:
      if cand_m == marks and cand_r:
        cr = cand_r.lstrip(", ")
        return f"{syn_tag}; {cr}" if syn_tag else cr
    # Fallback for Vedic augmented forms (e.g. `अ᳓भवत्`, `अ᳓करोत्`, `ऐ᳓रयत्`) & स्वादि `शृणुहि᳓` missed by vidyut
    if u_idx == 0 and norm[0] in ("अ", "आ", "ऐ", "औ") and any(v.tense in ("IMPF", "AOR") for v in vw_infos):
      aug_r = "आडजादीनाम् पा॰ ६.४.७२" if norm[0] in ("आ", "ऐ", "औ") else "लुङ्लङ्लृङ्क्ष्वडुदात्तः पा॰ ६.४.७१"
      return f"{syn_tag}; {aug_r}" if syn_tag else aug_r
    if u_idx == n_syl - 1 and norm_slp.endswith(("Ruhi", "nuhi")):
      r_hi = "तिङ् अपित् प्रत्ययस्वरः पा॰ ३.१.३"
      return f"{syn_tag}; {r_hi}" if syn_tag else r_hi
    if syn_tag and (is_verb_vw or _looks_vedic_tinanta_bare(norm)):
      return syn_tag

  # =========================================================================
  # TIER 7: Kṛdanta & Taddhita suffixes (verified against marks!)
  # =========================================================================
  krt_r = _derive_krdanta_svara(norm, marks, lex)
  if krt_r is not None:
    return krt_r

  tad_r = _derive_taddhita_svara(norm, marks)
  if tad_r is not None:
    return tad_r

  # =========================================================================
  # TIER 8: Pāṇinian Gaṇas, Explicit Uṇādi, and Specific Phiṭ sūtras
  # (NEVER emit default `फिषोऽन्तः फि॰ १.१`!)
  # =========================================================================
  # 8a. उपसर्गाश्चाभिवर्जम् फि॰ ४.१३
  if norm in UPASARGA_ADYUDATTA and u_idx == 0:
    return "उपसर्गाश्चाभिवर्जम् फि॰ ४.१३"
  if norm == "अभि" and u_idx == 1:
    return "अभिः अन्तोदात्तः फि॰ ४.१३"

  # 8b. एवादीनामन्तः फि॰ ४.१४ / निपाता आद्युदात्ताः फि॰ ४.१२
  if norm in PHIT_414_ANTODATTA and u_idx == n_syl - 1:
    return "एवादीनामन्तः फि॰ ४.१४"
  if norm in PHIT_412_NIPATAS and u_idx == 0:
    return "निपाता आद्युदात्ताः फि॰ ४.१२"

  # 8c. न्यङ्स्वरौ स्वरितौ फि॰ ४.६
  s_idx = _single_svarita_idx(marks)
  if s_idx is not None:
    if norm in ("स्वः", "स्वर्", "न्यङ्", "न्यङ्ङ्"):
      return "न्यङ्स्वरौ स्वरितौ फि॰ ४.६"
    all_stems = list(stems) + [v.lemma_deva for v in vw_infos if v.lemma_deva]
    end_idx = ss._stem_final_syl_idx(norm, n_syl)
    if s_idx == end_idx:
      if any(st in PHIT_48_STEMS for st in all_stems):
        return "तिल्यशिक्य...मनुष्याणामन्तः फि॰ ४.८"
      if any(st in PHIT_49_STEMS for st in all_stems):
        return "बिल्वभक्ष्यवीर्याणि छन्दसि फि॰ ४.९"

  # Collect candidate nominal stems (Vedaweb lemma + vidyut stems)
  cand_stems: list[str] = []
  for v in vw_infos:
    if v.lemma_deva and not v.is_verb and v.lemma_deva not in cand_stems:
      cand_stems.append(v.lemma_deva)
  for st in stems:
    if st not in cand_stems:
      cand_stems.append(st)

  end_idx = ss._stem_final_syl_idx(norm, n_syl)

  # 8d. Pāṇinian Gaṇas: वृषादिः (६.१.२०३), उञ्छादिः (६.१.१६०)
  for st in cand_stems:
    st_end = _stem_final_idx_for_stem(norm, n_syl, st)
    if u_idx == 0 and n_syl >= 2 and st in tables.vrsadi:
      return "वृषादीनां च पा॰ ६.१.२०३"
    if u_idx == st_end and n_syl >= 2 and st in tables.unchadi:
      return "उञ्छादीनां च पा॰ ६.१.१६०"

  # 8e. Explicit Uṇādi table (`unaadi/data.txt`)
  for st in cand_stems:
    u_entries = tables.unaadi_by_stem.get(st)
    if not u_entries:
      continue
    st_end = _stem_final_idx_for_stem(norm, n_syl, st)
    for ue in u_entries:
      if ue.mode == "init" and u_idx == 0 and n_syl >= 2:
        return ue.sutra_rule
      if ue.mode == "stem_final" and u_idx == st_end and n_syl >= 2:
        return ue.sutra_rule
      if ue.mode == "svarita" and s_idx == st_end:
        return ue.sutra_rule

  # 8f. Productive Uṇādi neuter `-अस्` (`उणा॰ ४.१८८ असुन्`) & `-मन्` (`उणा॰ ४.१४४ मनिन्`)
  _, _, _, is_neut_kosha = _kosha_subanta_info(norm)
  is_neuter = (any(v.is_neuter for v in vw_infos) if vw_infos else is_neut_kosha)
  if u_idx == 0 and n_syl >= 2 and is_neuter:
    for st in cand_stems:
      if st.endswith("अस्") or (len(st) >= 3 and ss._deva_to_slp(st).endswith("as")):
        return "उणा॰ ४.१८८ असुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"
      if st.endswith("मन्"):
        return "उणा॰ ४.१४४ मनिन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"

  # 8g. Specific Phiṭ sūtras (फि॰ ३.१८, २.५, २.६, २.९, २.१०, २.१५, २.३)
  if u_idx == 0 and n_syl >= 2:
    for st in cand_stems:
      if st in PHIT_318_STEMS:
        return "उशीरादिः आद्युदात्तः फि॰ ३.१८"
      if st in PHIT_26_STEMS:
        return "स्वाङ्गशिटामदन्तानाम् फि॰ २.६"
      if st in PHIT_29_STEMS:
        return "उनर्वन्नन्तानाम् फि॰ २.९"
      if st in PHIT_210_STEMS:
        return "वर्णानां तणतिनितान्तानाम् फि॰ २.१०"
      if st in PHIT_215_STEMS:
        return "ग्रामादीनां च फि॰ २.१५"
    if norm.startswith(("पञ्च", "चत्वार", "चतुर")):
      return "न्रः सङ्ख्यायाः फि॰ २.५"
    if is_neuter and not any(ss._deva_to_slp(st).endswith("is") for st in cand_stems if st):
      return "नब्विषयस्यानिसन्तस्य फि॰ २.३"

  # Otherwise: avyutpanna pada (or no verified grammatical rule predicts att_marks) -> SKIP!
  return None


# ---------------------------------------------------------------------------
# Markdown block formatter & idempotent inserter/updater
# ---------------------------------------------------------------------------

def format_vyutpatti_block(
  entries: Sequence[tuple[str, str | None]],
  *,
  summary: str = "स्वर-व्युत्पत्तिः",
) -> str:
  """Render ``<details><summary>स्वर-व्युत्पत्तिः</summary>`` from ``(us_pada, rule_or_None)`` pairs.

  Derivable padas are emitted as ``- <us_pada> (<rule>)``; *avyutpanna* padas are
  listed bare as ``- <us_pada>`` with no comment.
  """
  lines = [f"- {pada} ({rule})" if rule else f"- {pada}" for pada, rule in entries]
  body = "\n".join(lines)
  return f"<details><summary>{summary}</summary>\n\n{body}\n</details>"


def insert_svara_vyutpatti_in_text(
  text: str,
  *,
  lex: ss.UnifiedVedicLexicon | None = None,
  tables: GrammarTables | None = None,
) -> tuple[str, dict[str, int]]:
  """Insert or update ``<details><summary>स्वर-व्युत्पत्तिः...</summary>`` under traditional padapāṭha blocks.

  Skips ``js_include`` bodies completely. Within each container (file body or ``सर्वाष् टीकाः``
  wrapper), emits ``स्वर-व्युत्पत्तिः`` after the primary traditional padapāṭha block (listing
  every pada in order, with derivation if verified and bare pada otherwise), and for any
  secondary śākhā traditional padapāṭha (e.g. ``पदपाठः - तैत्तिरीयः`` in an RV file) emits
  ``स्वर-व्युत्पत्तिः - <Śākhā>`` only when it has padas whose accented US form differs from
  the primary padapāṭha in that container.
  """
  if "पद-पाठः" not in text and "पदपाठः" not in text:
    return text, {"blocks_written": 0, "padas_total": 0, "padas_derived": 0}

  if lex is None:
    lex = ss.UnifiedVedicLexicon.load_or_build()
  if tables is None:
    tables = load_grammar_tables()

  vw_morph = parse_vedaweb_morph(text)
  inc_spans = include_seeker.get_js_include_spans(text)

  def _in_include(pos: int) -> bool:
    return any(a <= pos < b for a, b in inc_spans)

  all_details = details_common.parse_details(
    text, skip_js_includes=False, recursive=True, require_summary=True
  )
  live_blocks = [b for b in all_details if not _in_include(b.start)]

  parent_of: dict[int, int | None] = {}
  for b in live_blocks:
    enclosing = [p for p in live_blocks if p.start < b.start and b.end <= p.end]
    parent_of[b.start] = max(enclosing, key=lambda p: p.start).start if enclosing else None

  by_parent: dict[int | None, list[details_common.DetailBlock]] = {}
  for b in live_blocks:
    by_parent.setdefault(parent_of[b.start], []).append(b)
  for lst in by_parent.values():
    lst.sort(key=lambda b: b.start)

  edits: list[tuple[int, int, str]] = []
  blocks_written = 0
  padas_total = 0
  padas_derived = 0

  for parent_key, siblings in by_parent.items():
    primary_us_forms: set[str] | None = None
    primary_qual: str | None = None
    for idx_s, blk in enumerate(siblings):
      m_pp = TRAD_PP_SUMMARY_RE.match(blk.title.strip())
      if not m_pp:
        continue
      qual = (m_pp.group("qual") or "").strip()
      padas = parse_trad_padapatha(blk.body)
      if not padas:
        continue

      # Treat a repeated same-qual traditional padapāṭha in a flat file as a NEW primary mantra!
      is_primary = (primary_us_forms is None) or (qual == primary_qual)
      use_vw = vw_morph
      entries = derive_mantra_svara_vyutpatti(
        padas, lex=lex, tables=tables, vedaweb_morph=use_vw, context_text=blk.body, include_avyutpanna=True
      )

      if is_primary:
        primary_us_forms = {p.us_form.replace("ळ्ह", "ढ").replace("ळ", "ड") for p in padas}
        primary_qual = qual
        target_summary = "स्वर-व्युत्पत्तिः"
      else:
        entries = [
          (u, r) for (u, r) in entries
          if u.replace("ळ्ह", "ढ").replace("ळ", "ड") not in primary_us_forms
        ]
        target_summary = f"स्वर-व्युत्पत्तिः - {qual}" if qual else "स्वर-व्युत्पत्तिः"

      next_blk = siblings[idx_s + 1] if idx_s + 1 < len(siblings) else None
      has_existing_vyut = (
        next_blk is not None
        and VYUTPATTI_SUMMARY_RE.match(next_blk.title.strip()) is not None
        and not text[blk.end : next_blk.start].strip()
      )

      if not entries:
        if has_existing_vyut and next_blk is not None:
          edits.append((blk.end, next_blk.end, ""))
        continue

      new_block = format_vyutpatti_block(entries, summary=target_summary)
      blocks_written += 1
      padas_total += len(entries)
      padas_derived += sum(1 for _, r in entries if r)
      if has_existing_vyut and next_blk is not None:
        if text[next_blk.start : next_blk.end] != new_block:
          edits.append((next_blk.start, next_blk.end, new_block))
      else:
        edits.append((blk.end, blk.end, "\n\n" + new_block))

  if not edits:
    return text, {"blocks_written": blocks_written, "padas_total": padas_total, "padas_derived": padas_derived}

  out = text
  for s, e, rep in sorted(edits, key=lambda x: (x[0], x[1]), reverse=True):
    out = out[:s] + rep + out[e:]

  if not include_seeker.has_balanced_tags(out):
    raise ValueError("Tag imbalance after inserting स्वर-व्युत्पत्तिः blocks")
  return out, {"blocks_written": blocks_written, "padas_total": padas_total, "padas_derived": padas_derived}
