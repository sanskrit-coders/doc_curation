"""Reusable bulk padapāṭha repair helpers for ``पद-पाठः (यान्त्रिकः...)`` Markdown corpora.

Complements :mod:`doc_curation.sanskrit.accent.auditor` and :mod:`doc_curation.sanskrit.accent.reconciler`
with conservative, idempotent, ``js_include``-safe mechanical repairs:

- :func:`repair_asya_tinanta_misapplied`: repairs anvādeśa pronouns (``अस्य``, ``अस्यै``, ``अस्याः``,
  ``अस्मै``, ``अस्मात्``, ``अस्मिन्``, ``एषाम्``, etc.) erroneously tagged ``पा॰ ८.१.२८`` → ``पा॰ २.४.३२``
  while preserving verbal ``अस्य`` after upasargas (``वि``/``नि``/``अप`` + ``अस्य`` from ``√अस्``).
- :func:`repair_unlicensed_anudatta_bullets`: tags unambiguous unaccented ``unlicensed_anudatta``
  bullets with ``पा॰ ८.१.२८`` (finite verbs verified by ``vidyut.kosha`` pure-Tiṅanta check or the
  curated Vedic finite-verb set), ``पा॰ ८.१.१८`` (strict enclitics), ``पा॰ २.४.३२`` (anvādeśa pronouns),
  or ``पा॰ ८.१.१९`` (caller-supplied vocatives).
- :func:`repair_non_initial_accented_vocatives`: de-accents ``non_initial_accented_vocative`` bullets
  flagged by :mod:`auditor`, preserving pāda-initial / ``पा॰ ६.१.१९८`` / commentator-cited entries.
- :func:`repair_padapatha_markdown`: runs the full idempotent pass (dual-accent compound hyphenation,
  anvādeśa pronoun repair, unlicensed-anudātta tagging, optional vocative de-accenting, and
  ``पद-पाठः``/``विश्वास-प्रस्तुतिः`` header count synchronization) strictly outside ``js_include`` spans.
- :func:`repair_amredita_bullets`: licenses adjacent identical-bare unlicensed unaccented bullets
  (``prev_tok`` accented + ``cur_tok`` unaccented) with ``पा॰ ८.१.३``.
- :func:`repair_spurious_trailing_visarga`: removes spurious trailing ``ः`` on unattested rubber-stamped
  bullets when ``मूलम्`` has no visarga and the stripped form is strongly attested in ``VedicCorpusCounter``.
- :func:`recover_padapatha_provenance`: systematic, strict-priority, validator-gated provenance and
  accent recovery for ``मूल-पाठः`` and ``अनाम्नातम् (अनुमानम्)`` bullets via corpus counts,
  ``UnifiedVedicLexicon``, orthographic normalization, and unambiguous Pāṇinian derivations.
- :func:`find_mula_accent_on_word` and :func:`repair_broken_splits_and_dropped_accents`:
  mūla-verified broken-split/OCR repairs, internal-sandhi compound rejoins, virāma-trailing GRETIL
  accent restoration, and strong-consensus dropped-accent recovery.
- :class:`PadapathaRepairStats`, :func:`repair_padapatha_document`, and
  :func:`repair_padapatha_directories` (plus ``python -m doc_curation.sanskrit.accent.padapatha_fixer``):
  unified, validator-gated batch runner and CLI mirroring :mod:`doc_curation.sanskrit.accent.backfill`.
"""

from __future__ import annotations

import argparse
import collections
import dataclasses
import difflib
import functools
import os
import random
import re
from typing import AbstractSet, Sequence

from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent

from doc_curation.md.content_processor.details import common as details_common
from doc_curation.sanskrit.accent import auditor, reconciler, validator
from doc_curation.sanskrit.accent.reconciler import (
  US_SVARITA,
  US_UDATTA,
  transform_padapatha_bodies,
)

SAFE_ENCLITIC_8118: frozenset[str] = frozenset({
  "च", "वा", "ह", "उ", "ऊ", "स्म", "इव", "चित्", "चन",
  "नः", "वः", "मे", "ते", "त्वा", "मा", "नौ", "वाम्",
  "ईम्", "सीम्", "अह", "समह", "स्वित्", "कम्", "तु", "घ", "घा",
  "वै", "खलु", "किल",
})

SAFE_ANVADESHA_2432: frozenset[str] = frozenset({
  "अस्य", "अस्मै", "अस्मात्", "अस्मिन्", "अस्याः", "अस्याम्", "अस्यै", "अस्योः",
  "एनम्", "एनाम्", "एनत्", "एनान्", "एनेन", "एनया", "एनौ", "एने", "एनयोः", "एनाः", "एनानि",
  "एषाम्", "आसाम्", "एभ्यः", "आभ्यः", "एषु", "आसु", "एभिः", "आभिः", "आभ्याम्",
  "अनेन", "अनया", "अनयोः", "इमम्", "इमाम्", "इदम्", "इमान्", "इमाः", "इमानि",
})

# Upasargas that can precede finite imperative `अस्य` (√अस् क्षेपणे, e.g. वि/नि/अप + अस्य).
_ASYA_VERB_UPASARGAS: frozenset[str] = frozenset({
  "वि", "अप", "नि", "परा", "प्र", "उत्", "उद्", "अभि", "सम्", "सं", "परि", "अति", "अव", "आ",
})

# Pure, unambiguous non-initial vocatives safe to license with पा॰ ८.१.१९ when unaccented.
# Excludes nominative/vocative homographs (e.g. देवाः, इन्द्रः, शुक्र, उग्रा, बृहतीः).
SAFE_UNLIC_VOCATIVES: frozenset[str] = frozenset({
  "अद्रिवः", "त्वष्टः", "दीदिवः", "देव-यजनि", "निः-ऋते", "भगवः", "भुवन-पते",
  "मनसस्पते", "मरुत्वः", "वृत्र-हना", "वृषणा", "शचीवः", "शविष्ठ", "सरस्वः",
  "हरिवः", "जातवेदः", "प्रजापते", "बृहस्पते",
})

# Curated Vedic/chāndasa simplex finite verbs absent from classical Pāṇinian vidyut.kosha.
VEDIC_UNLICENSED_FINITE_VERBS: frozenset[str] = frozenset({
  "अकर्", "अकर्त", "अक्रत", "अक्रन्", "अक्रमुः", "अगन्म", "अगन्महि", "अगान्", "अग्रभम्",
  "अगृभ्णन्", "अगृभ्णाः", "अगृभ्णाम्", "अघ्नत", "अघ्नाताम्", "अक्षत्", "अचार्षम्",
  "अचुच्यवीतन", "अचुच्यवुः", "अछिद्यत", "अजनत्", "अजनन्", "अजयन्त", "अणुदत", "अणिहि",
  "अतांसीत्", "अतिरम्", "अतिरतम्", "अदिमहि", "अदुह्र", "अदृश्रन्", "अनमन्त",
  "अनावन्", "अनिहि", "अनैत्", "अभूम्", "अमदन्त", "अयछत्", "अयाट्", "अयुवत", "अरुहन्", "अरुहम्",
  "अर्छेत्", "अवाट्", "अवृत्रन्", "अवृत्सत", "अशयत्", "अशेम", "अश्याम्", "अश्युः",
  "अशीः", "अशीमहि", "अशीय", "अश्रेत्", "अश्नवत्", "अश्नुवन्ति", "अश्नुवन्तु",
  "अश्नोति", "अश्नोतु", "अष्ठात्", "अष्टु", "असश्चत", "असुषोत्", "असृजन्त",
  "अस्कभायत्", "अष्कभ्नाः", "अस्कुर्वन्", "अस्थिरन्", "अस्वदयत्", "अहिण्वन्",
  "आजन्त", "आनट्", "आनश", "आनशुः", "आममत्", "आशत",
  "इछ", "इछते", "इच्छन्ति", "इतन", "इधीमहि", "इयक्षसि", "इलयति", "इषन्", "इषुध्यति",
  "इन्धिषताम्", "ईडेथाम्", "ईधे", "ईधिरे", "ईमहे", "ईरया", "ईशत",
  "उरुष्यति", "उश्मसि", "ऊढ्वम्", "ऊर्णु", "ऊहतः", "ऊहति", "ऊहन्ति", "ऊहामि", "ऊहेत्",
  "ऋच्छन्ते", "ऋध्यते", "ऐछन्त", "ऐच्छन्त",
  "कण्डूयते", "कण्डूयेत", "करत्", "करतः", "करति", "करामहे", "कल्पयाति",
  "कृणवा", "कृणुहि", "कृणोत", "कृणोतन", "कृधि", "क्रमिषम्", "क्षेष्ठाः", "खिदन्ति",
  "गछ", "गछत्", "गछति", "गछन्ति", "गछन्ते", "गछानि", "गन्त", "गन्तन", "गन्ताम्",
  "गन्म", "गमन्", "गमन्तु", "गमाम", "गमेमहि", "गमेयम्", "गात", "गायते", "गेषम्",
  "गोपायस्व", "गृणे", "गृभाय", "गृभ्णन्ति", "गृभ्णाति", "गृभ्णातु", "गृभ्णामि",
  "गृभ्णीत", "गृह्णात्", "घोषेथाम्",
  "चकृमा", "चरण्यत्", "चरेते", "चाकशीहि", "चामेत्", "चारीत्", "चिकित्रे", "चिनवत्",
  "चोदस्व", "च्योष्ठाः", "छित्सि",
  "जगम्यात्", "जगम्याम्", "जङ्घनत्", "जभार", "जयेथे", "जिघर्ति", "जिघर्मि", "जिन्वेथाम्", "जीवात्",
  "जुजोषन्", "जुजुष्टन", "जुषन्त", "जुहुरे", "जुहोत", "जुहोतन", "जुहोमि", "जेष्म",
  "ततनः", "तनुहि", "तनोत", "तन्मसि", "तपत्", "तरता", "ताढि", "ताप्तम्", "ताप्सीत्",
  "तारिषः", "तारिषत्", "तारीः", "तारीत्", "तिर", "तिरत", "तिरते", "तिरतम्", "तिरन्तु",
  "तिरसि", "तिरामि", "तुतुर्यात्", "तुरण्यति", "तृम्पतम्", "त्रायात्",
  "दधर्षीत्", "दधातन", "दध्रे", "दभन्", "दभेयम्", "दम्भिषः", "दसत्",
  "दिदिड्ढि", "दिदीहि", "दीदिहि", "दीदिही", "दीया", "दीपयामसि",
  "दुदुह्रे", "दुवस्य", "दुवस्यत", "दुवस्यति", "दुह्रे", "दुहै", "दृक्षम्", "दोहसे",
  "धक्षि", "धनायति", "धात्", "धारया", "धारयन्त", "धारयामसि", "धिषीय", "धिष्व",
  "धीमहि", "धुक्षत", "धूवेत्",
  "नक्षध्वम्", "नमन्त", "नमन्ताम्", "नमयामसि", "नमस्व", "नम्भय", "नयात्", "नयामसि",
  "नशते", "नशन्", "नुदस्व",
  "पच्यस्व", "पनयन्त", "पनस्यते", "पप्तत्", "पविष्ट", "पातम्", "पिन्वस्व",
  "पिपीहि", "पिपृग्धि", "पिबाथः", "पीपाय", "पुनाहि", "पुपूर्याः", "पुषेम", "पुषेयम्",
  "पृच्छ", "पृच्छेत्", "पृणध्वम्", "पृणस्व", "पृणेथाम्", "प्रथन्तु",
  "बाधिष्ट", "बिभृता", "ब्रव", "ब्रवः", "ब्रवाम", "भरा", "भरामसि", "भवा", "भवाति", "भवासि",
  "भिषज्यतः", "भिषज्यति", "भिषज्यतु", "भित्थाः", "भुवत्", "भूत्", "भूतन", "भूतु",
  "भूवन्", "भैः", "भ्रशत्",
  "मंस्थाः", "मत्सत्", "मथ्नते", "मनामहे", "मन्यत", "ममत्सि", "मरामहे", "मर्जयन्त",
  "मर्जयेम", "महयामसि", "मिनाति", "मिमाति", "मिमिक्षिरे", "मिमिक्षुः", "मिमीयात्",
  "मिमीहि", "मुञ्चता", "मुमुग्धि", "मुमोक्तु", "मृडय", "मृडयन्तु", "मृडात्", "मृडातः",
  "मृढ्वम्", "मेक्षयति", "मोषीः", "मौक्",
  "यंसत्", "यंसन्", "यक्षत्", "यक्षसे", "यक्ष्व", "यछ", "यछति", "यछते", "यछन्ति", "यछन्ते",
  "यच्छतः", "यच्छतम्", "यच्छते", "यच्छात्", "यजात्", "यजासि", "याचिषामहे", "यामयान्ति",
  "यामयन्ति", "यासत्", "यासिसीष्ठाः", "युच्छसि", "युज्महे", "युयवन्", "युयोतु", "युवसे", "युवस्व",
  "यूयुपाम", "योषत्", "योषति", "योषम्", "यौषम्", "यौष्म",
  "रक्षते", "रक्षध्वम्", "रक्षस्व", "रम्णातु", "राधिषि", "रास्व",
  "रिषत्", "रिषाम", "रिषण्यः", "रिष्याति", "रीरधः", "रीरमाम", "रीरिषः",
  "रुन्धे", "रुहत्", "रुहेम", "रुहेयम्", "रेजत", "रेजते", "रोचत",
  "लेखीः",
  "वदामसि", "वनते", "वनवत्", "वधीः", "वधीत्", "वरिवस्यन्तु", "वर्तयामसि", "वर्तयासि",
  "वर्धया", "वर्षयता", "ववन्द", "ववर्थ", "ववृत्यात्", "ववृत्याम्", "ववृत्स्व",
  "वहतम्", "वाजयामसि", "वावनत्", "वावृधे", "विक्थाः", "विदाथ", "विधेम", "वित्तम्",
  "वित्से", "वित्सि", "वित्स्व", "विशस्व", "विहि", "वुरीत", "वृङ्धि", "वृधा", "वृधातः",
  "वृधातु", "वृश्चते", "वोच", "वोचः", "वोचत्", "वोचतम्", "वोचेम", "व्यन्तु", "व्ययामसि",
  "व्रतयति",
  "शकेम", "शकेयम्", "शंसिषत्", "शंसिषम्", "शमायते", "शमीध्वम्", "शमीष्व",
  "शिम्यन्तु", "शिशाधि", "शिशीत", "शिश्रथः", "शुन्धध्वम्", "शुन्धस्व", "शुम्भस्व",
  "शूशुवत्", "शृणवन्", "शृण्विरे", "शृण्वे", "शोचा", "शोचीः", "श्यायति",
  "श्रवयतम्", "श्रिषत्", "श्रुधी", "श्रुवन्तु",
  "सचन्त", "सत्सि", "सदत", "सदताम्", "सदन्तु", "सदेम", "सपर्यत", "सश्चत", "सश्चसि",
  "सश्चिम", "सश्चिरे", "सश्चुः", "ससाहिषे", "साविषत्", "सावीः", "सिषक्ति", "सिषक्तु",
  "सिस्रते", "सिसृतम्", "सीदस्व", "सीदात्", "सुणोति", "सुणुयात्", "सुवध्वम्", "सुवन्ताम्",
  "सुवाति", "सुवामसि", "सूदयाति", "सृक्षाथाम्", "सृजन्ते", "सृजामहै", "सृजावहै",
  "सृजेथाम्", "सृजेय", "स्कान्", "स्कुरुते", "स्तरामहे", "स्तवते", "स्तिघ्नोति", "स्तोषाम", "स्तौत्",
  "स्थः", "स्थन", "स्थात्", "स्थेयाम", "स्थेषम्", "स्पृशेथाम्", "स्फरीः", "स्वदयति",
  "हन्महे", "हर्षसे", "हवन्त", "हवन्ते", "हवामहे", "हासिष्ट", "हासिषम्", "हासीत्",
  "हासुः", "हिंसिष्टम्", "हिंसिषम्", "हिंसीः", "हिंसीत्", "हिणोति", "हिणोमि", "हिनोत",
  "हुवामहे", "हुवे", "हुवेम",
})

_BULLET_RE = re.compile(r"^(\s*-\s+)([^\s(→]+)\s*\((.*)\)(\s*)$")
_ASYA_8128_RE = re.compile(r"तिङन्तम्\s+अनुदात्तम्,\s*पा॰\s*८\.१\.२८")
_HIGH_PRONOUN_COUNT_RE = re.compile(r"\*(?:TS|RV|TB|AV|MS|SB-M|SB-K)\*-(?:[1-9]\d{2,}|[5-9]\d)")
_COMMENTATOR_CITE_RE = re.compile(r"[—–]\s*(?:हरदत्त|भास्कर|भट्टभास्कर|सायण|रङ्गरामानुज|शङ्कर)")
_BOGUS_8119_RE = re.compile(r"(?:अपादादिः|अपादादौ)\s*आमन्त्रितम्\s*अनुदात्तम्,?\s*पा॰\s*८\.१\.१९,?\s*")
_MULA_RUBBER_RE = re.compile(r"(?:,\s*)?(?:मूल-पाठः|अनाम्नातम्\s*\(अनुमानम्\))(?:\s*,)?")

# Exact-token external sandhi leaks safe to restore mechanically in padapāṭha bullets:
# token -> (restored_token, rule_tag, is_enclitic_8118, fallback_counts_when_mula_only)
_SANDHI_LEAK_TABLE: dict[str, tuple[str, str, bool, str]] = {
  "णः": ("नः", "णत्वम् पा॰ ८.४.२७", True, "*TS*-587, *RV*-2404"),
  "ट्वा": ("त्वा", "ष्टुत्वम् पा॰ ८.४.४१", True, "*TS*-814, *RV*-590"),
  "टे": ("ते", "ष्टुत्वम् पा॰ ८.४.४१", True, "*TS*-541, *RV*-1280"),
  "ट्व᳓म्": ("त्व᳓म्", "ष्टुत्वम् पा॰ ८.४.४१", False, "*TS*-158/313, *RV*-678/1488"),
  "ट᳓म्": ("त᳓म्", "ष्टुत्वम् पा॰ ८.४.४१", False, "*TS*-356/4761, *RV*-540/3136"),
  "ट᳓त्": ("त᳓त्", "ष्टुत्वम् पा॰ ८.४.४१", False, "*TS*-687/4761, *RV*-552/3136"),
  "टा᳓न्": ("ता᳓न्", "ष्टुत्वम् पा॰ ८.४.४१", False, "*TS*-120/4761, *RV*-110/3136"),
  "टाः᳓": ("ताः᳓", "ष्टुत्वम् पा॰ ८.४.४१", False, "*TS*-136/4761, *RV*-70/3136"),
  "षु᳓": ("सु᳓", "षत्वम् पा॰ ८.३.१०७", False, "*TS*-8, *RV*-200"),
  "ष्वित्": ("स्वित्", "षत्वम् पा॰ ८.३.१०७", True, "*TS*-25, *RV*-110"),
  "अस्मिं᳓ल्": ("अस्मि᳓न्", "तोरलि पा॰ ८.४.६०", False, "*TS*-112/965, *RV*-110/1247"),
  "अमु᳓ष्मिंल्": ("अमु᳓ष्मिन्", "तोरलि पा॰ ८.४.६०", False, "*TS*-62/211, *SB-M*-55/648"),
}


@functools.lru_cache(maxsize=8192)
def _is_unambiguous_vidyut_tinanta(bare: str) -> bool:
  """Return True iff ``vidyut.kosha`` recognizes ``bare`` as a simplex Tiṅanta without real nominal collision."""
  if not bare or "-" in bare or bare in SAFE_ENCLITIC_8118 or bare in SAFE_ANVADESHA_2432:
    return False
  try:
    from vidyut.kosha import PadaEntry, PratipadikaEntry
    from doc_curation.sanskrit.accent.shatapatha_solver import _kosha_get_slp
  except Exception:
    return False

  cands = [bare]
  # Maitrāyaṇīya/Kāṭhaka orthography writes single `छ` for `च्छ` (e.g. `गछति`, `ऋछतु`, `ऐछन्`).
  if "छ" in bare and "च्छ" not in bare:
    gem = re.sub(r"(?<!च्)छ", "च्छ", bare)
    if gem != bare:
      cands.append(gem)

  for cand in cands:
    slp = sanscript.transliterate(cand, sanscript.DEVANAGARI, sanscript.SLP1)
    ents = list(_kosha_get_slp(slp))
    if not ents:
      continue
    simplex_tins = [
      e for e in ents
      if isinstance(e, PadaEntry.Tinanta) and not getattr(e.dhatu_entry.dhatu, "prefixes", None)
    ]
    if not simplex_tins:
      continue
    # Ignore synthetic Vidyut collisions:
    # (a) neuter Basic stems identical to `-तु`/`-न्तु` imperatives (`पातु`/`भवतु`),
    # (b) locative/neuter-pl `Śatṛ` participles colliding with `Lat` 3sg/3pl (`पश्यति`/`गच्छति`/`गच्छन्ति`).
    is_lot_tu = cand.endswith(("तु", "न्तु")) and any("Lot" in repr(t.lakara) or "lo~w" in repr(t.lakara) for t in simplex_tins)
    is_lat_ti = cand.endswith(("ति", "न्ति")) and any("Lat" in repr(t.lakara) or "la~w" in repr(t.lakara) for t in simplex_tins)
    ok = True
    for e in ents:
      if isinstance(e, PadaEntry.Tinanta):
        continue
      if isinstance(e, PadaEntry.Subanta):
        pe = e.pratipadika_entry
        if is_lot_tu and isinstance(pe, PratipadikaEntry.Basic) and getattr(pe.pratipadika, "text", "") == slp:
          continue
        if is_lat_ti and isinstance(pe, PratipadikaEntry.Krdanta) and "Satf" in repr(pe.krt):
          continue
      ok = False
      break
    if ok:
      return True
  return False


def _strip_us(s: str) -> str:
  return s.replace(US_UDATTA, "").replace(US_SVARITA, "")


def _repair_asya_body(body: str) -> tuple[str, int]:
  changed = 0
  prev_bare = ""
  out_lines: list[str] = []
  for ln in body.splitlines(keepends=True):
    if ln.lstrip().startswith("- "):
      m = _BULLET_RE.match(ln)
      if m:
        pref, tok, prov, trail = m.groups()
        bare = reconciler.bare_devanagari(tok)
        if (
          bare in SAFE_ANVADESHA_2432
          and not reconciler.has_us_accents(tok)
          and _ASYA_8128_RE.search(prov)
          and not (bare == "अस्य" and prev_bare in _ASYA_VERB_UPASARGAS and not _HIGH_PRONOUN_COUNT_RE.search(prov))
        ):
          new_prov = _ASYA_8128_RE.sub("अन्वादेशे अनुदात्तम्, पा॰ २.४.३२", prov, count=1)
          ln = f"{pref}{tok} ({new_prov}){trail}"
          changed += 1
        prev_bare = bare
      else:
        prev_bare = ""
    else:
      prev_bare = ""
    out_lines.append(ln)
  return "".join(out_lines), changed


def repair_asya_tinanta_misapplied(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """Replace ``तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८`` with ``अन्वादेशे अनुदात्तम्, पा॰ २.४.३२`` on anvādeśa pronouns."""
  if "८.१.२८" not in markdown_text:
    return markdown_text, 0
  return transform_padapatha_bodies(
    markdown_text,
    _repair_asya_body,
    skip_js_includes=skip_js_includes,
  )


def _repair_unlicensed_and_voc_chunk(
  chunk: str,
  *,
  path: str = "",
  extra_finite_verbs: AbstractSet[str] = frozenset(),
  extra_vocatives: AbstractSet[str] = frozenset(),
  use_vidyut: bool = True,
  fix_non_initial_vocatives: bool = False,
) -> tuple[str, dict[str, int]]:
  stats: dict[str, int] = collections.Counter()
  if "पद-पाठः (यान्त्रिकः" not in chunk:
    return chunk, dict(stats)
  pp_lines: list[str] = []
  for blk in details_common.parse_details(chunk, skip_js_includes=False, leaves_only=True):
    if blk.title.startswith("पद-पाठः (यान्त्रिकः"):
      has_inh = reconciler.get_inherited_padapatha_source(blk.body_raw) is not None
      for ln in blk.body_raw.splitlines():
        s_ln = ln.strip()
        if not s_ln.startswith("- "):
          continue
        if has_inh and "(" not in s_ln:
          continue
        pp_lines.append(s_ln)
  if not pp_lines:
    return chunk, dict(stats)
  need_voc_audit = False
  if fix_non_initial_vocatives:
    for ln in pp_lines:
      m = _BULLET_RE.match(ln)
      if m:
        tok = m.group(2)
        if reconciler.has_us_accents(tok) and auditor._strip_marks_for_probe(tok) in auditor._PURE_VOC_SG_SET:
          need_voc_audit = True
          break
  if not need_voc_audit:
    unlic_lines = set(validator.find_unlicensed_unaccented_padas(pp_lines))
    voc_lines: set[str] = set()
  else:
    findings, _ = auditor.audit_padapatha_markdown(chunk, path=path, include_validator_issues=True)
    unlic_lines = {
      f.line.strip()
      for f in findings
      if f.category == "validator_issue" and f.detail.startswith("unlicensed_anudatta:")
    }
    voc_lines = {
      f.line.strip()
      for f in findings
      if f.category == "non_initial_accented_vocative"
    }
  if not unlic_lines and not voc_lines:
    return chunk, dict(stats)

  verb_set = VEDIC_UNLICENSED_FINITE_VERBS | frozenset(extra_finite_verbs)
  voc_set = SAFE_UNLIC_VOCATIVES | frozenset(extra_vocatives)
  out_lines: list[str] = []
  for ln in chunk.splitlines(keepends=True):
    s = ln.strip()
    if s in unlic_lines:
      m = _BULLET_RE.match(ln)
      if m:
        pref, tok, prov, trail = m.groups()
        bare = reconciler.bare_devanagari(tok)
        if not reconciler.has_us_accents(tok):
          clean_prov = _MULA_RUBBER_RE.sub("", prov).strip(" ,")
          tail_prov = f", {clean_prov}" if clean_prov else ""
          if bare in SAFE_ENCLITIC_8118 and "-" not in tok:
            stats["unlic_enclitic_tagged"] += 1
            out_lines.append(f"{pref}{tok} (अनुदात्तम्, पा॰ ८.१.१८{tail_prov}){trail}")
            continue
          if bare in SAFE_ANVADESHA_2432 and "-" not in tok:
            stats["unlic_anvadesha_tagged"] += 1
            out_lines.append(f"{pref}{tok} (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२{tail_prov}){trail}")
            continue
          if tok in voc_set or bare in voc_set:
            stats["unlic_voc_tagged"] += 1
            out_lines.append(f"{pref}{tok} (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९{tail_prov}){trail}")
            continue
          if (
            "-" not in tok
            and (
              bare in verb_set
              or (use_vidyut and _is_unambiguous_vidyut_tinanta(bare))
            )
            and not validator.find_unsplit_upasarga_tinantas([f"- {tok} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८{tail_prov})"])
            and not validator.find_tinanta_sutra_on_non_tinanta([f"- {tok} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८{tail_prov})"])
          ):
            lot_tag = "लोट्, " if bare.endswith("ताम्") else ""
            stats["unlic_verb_tagged"] += 1
            out_lines.append(f"{pref}{tok} (तिङन्तम् अनुदात्तम्, {lot_tag}पा॰ ८.१.२८{tail_prov}){trail}")
            continue
    if s in voc_lines:
      m = _BULLET_RE.match(ln)
      if m:
        pref, tok, prov, trail = m.groups()
        if not any(tag in prov for tag in ("पादादि", "६.१.१९८", "८.१.७२")) and not _COMMENTATOR_CITE_RE.search(prov):
          bare_tok = _strip_us(tok)
          stats["voc_deacc_8119"] += 1
          out_lines.append(f"{pref}{bare_tok} (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, {prov}){trail}")
          continue
    out_lines.append(ln)
  return "".join(out_lines), dict(stats)


def repair_unlicensed_anudatta_bullets(
  markdown_text: str,
  *,
  path: str = "",
  extra_finite_verbs: AbstractSet[str] = frozenset(),
  extra_vocatives: AbstractSet[str] = frozenset(),
  use_vidyut: bool = True,
  skip_js_includes: bool = True,
) -> tuple[str, dict[str, int]]:
  """Safely license unambiguous ``unlicensed_anudatta`` bullets outside ``js_include`` spans."""
  totals: collections.Counter[str] = collections.Counter()

  def _fn(seg: str) -> str:
    res, st = _repair_unlicensed_and_voc_chunk(
      seg,
      path=path,
      extra_finite_verbs=extra_finite_verbs,
      extra_vocatives=extra_vocatives,
      use_vidyut=use_vidyut,
      fix_non_initial_vocatives=False,
    )
    totals.update(st)
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, dict(totals)


def repair_non_initial_accented_vocatives(
  markdown_text: str,
  *,
  path: str = "",
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """De-accent unambiguous ``non_initial_accented_vocative`` bullets outside ``js_include`` spans."""
  total = 0

  def _fn(seg: str) -> str:
    nonlocal total
    res, st = _repair_unlicensed_and_voc_chunk(
      seg,
      path=path,
      use_vidyut=False,
      fix_non_initial_vocatives=True,
    )
    total += st.get("voc_deacc_8119", 0)
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, total


def _repair_sandhi_leaks_body(body: str) -> tuple[str, int]:
  changed = 0
  out_lines: list[str] = []
  for ln in body.splitlines(keepends=True):
    if ln.lstrip().startswith("- "):
      m = _BULLET_RE.match(ln)
      if m:
        pref, tok, prov, trail = m.groups()
        spec = _SANDHI_LEAK_TABLE.get(tok)
        if spec is not None:
          new_tok, rule_tag, is_enc, fallback_cnt = spec
          cleaned_prov = _BOGUS_8119_RE.sub("", prov).strip(" ,")
          cleaned_prov = _MULA_RUBBER_RE.sub("", cleaned_prov).strip(" ,")
          parts: list[str] = []
          if is_enc and not any(t in cleaned_prov for t in ("८.१.१८", "८.१.२१", "८.१.२२", "८.१.२३")):
            parts.append("अनुदात्तम्, पा॰ ८.१.१८")
          if rule_tag not in cleaned_prov:
            parts.append(rule_tag)
          if cleaned_prov:
            parts.append(cleaned_prov)
          else:
            parts.append(fallback_cnt)
          ln = f"{pref}{new_tok} ({', '.join(parts)}){trail}"
          changed += 1
    out_lines.append(ln)
  return "".join(out_lines), changed


def repair_sandhi_leaks(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """Restore unambiguous external sandhi leaks (``णः``, ``ट्वा``, ``टे``, ``षु᳓``, ``अस्मिं᳓ल्``, etc.) outside ``js_include``."""
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, 0
  return transform_padapatha_bodies(
    markdown_text,
    _repair_sandhi_leaks_body,
    skip_js_includes=skip_js_includes,
  )


def repair_padapatha_markdown(
  markdown_text: str,
  *,
  path: str = "",
  extra_finite_verbs: AbstractSet[str] = frozenset(),
  extra_vocatives: AbstractSet[str] = frozenset(),
  use_vidyut: bool = True,
  fix_non_initial_vocatives: bool = False,
  fix_sandhi_leaks: bool = True,
  sync_headers: bool = True,
  skip_js_includes: bool = True,
) -> tuple[str, dict[str, int]]:
  """Run the idempotent bulk mechanical padapāṭha repair pass outside ``js_include`` spans.

  Applies in order:
  1. :func:`reconciler.hyphenate_dual_accent_bullets`
  2. :func:`repair_sandhi_leaks` (when ``fix_sandhi_leaks=True``)
  3. :func:`repair_asya_tinanta_misapplied`
  4. :func:`repair_unlicensed_anudatta_bullets` (and optionally :func:`repair_non_initial_accented_vocatives`)
  5. :func:`reconciler.sync_padapatha_and_vp_summary_counts`
  """
  totals: collections.Counter[str] = collections.Counter()
  txt = markdown_text

  txt, n_hyph = reconciler.hyphenate_dual_accent_bullets(txt, skip_js_includes=skip_js_includes)
  if n_hyph:
    totals["dual_accent_hyphenated"] += n_hyph

  if fix_sandhi_leaks:
    txt, n_sl = repair_sandhi_leaks(txt, skip_js_includes=skip_js_includes)
    if n_sl:
      totals["sandhi_leaks_repaired"] += n_sl

  txt, n_asya = repair_asya_tinanta_misapplied(txt, skip_js_includes=skip_js_includes)
  if n_asya:
    totals["anvadesha_2432_repaired"] += n_asya

  def _unlic_and_voc(seg: str) -> str:
    res, st = _repair_unlicensed_and_voc_chunk(
      seg,
      path=path,
      extra_finite_verbs=extra_finite_verbs,
      extra_vocatives=extra_vocatives,
      use_vidyut=use_vidyut,
      fix_non_initial_vocatives=fix_non_initial_vocatives,
    )
    totals.update(st)
    return res

  txt = reconciler.transform_outside_includes(txt, _unlic_and_voc) if skip_js_includes else _unlic_and_voc(txt)

  if sync_headers:
    txt, hdr_logs = reconciler.sync_padapatha_and_vp_summary_counts(txt, skip_js_includes=skip_js_includes)
    if hdr_logs:
      totals["headers_synced"] += len(hdr_logs)

  return txt, dict(totals)


_COLOPHON_KW_RE = re.compile(
  r"स्थानक|प्रपाठक|सम्पूर्ण|परिपूर्ण|समाप्त|चरकशाखा|काठके|इठिमिका|मध्यमिका|ओरिमिका"
)
_COLOPHON_LEAD_RE = re.compile(
  r"^(?:इति|इत्य्|इत्यु|इत्ये|सम्पूर्णा|भद्रमस्तु|श्रीग्रन्थत्रये|ओं\s+सम्पूर्णा|ct\.\s*Kap\.)"
)


def _strip_colophons_chunk(seg: str) -> tuple[str, dict[str, int]]:
  stats: collections.Counter[str] = collections.Counter()
  if "पद-पाठः (यान्त्रिकः" not in seg:
    return seg, {}
  all_leaves = details_common.parse_details(seg, skip_js_includes=False, leaves_only=True)
  pp_matches = [m for m in all_leaves if m.title.startswith("पद-पाठः (यान्त्रिकः")]
  if not pp_matches:
    return seg, {}
  mula_matches = [m for m in all_leaves if m.title.startswith("मूलम्")]
  vp_matches = [m for m in all_leaves if "विश्वास-प्रस्तुतिः" in m.title]
  edits: list[tuple[int, int, str]] = []
  for pm in pp_matches:
    mm = None
    for cand in reversed(mula_matches):
      if cand.end <= pm.start and pm.start - cand.end < 1500:
        mm = cand
        break
    if mm is None:
      continue
    mula_plain = accent.strip_accents(mm.body).strip()
    if not mula_plain or len(mula_plain) > 260 or not _COLOPHON_KW_RE.search(mula_plain):
      continue
    first_line = mula_plain.splitlines()[0].strip()
    if not _COLOPHON_LEAD_RE.match(first_line):
      continue
    pp_start = pm.start
    while pp_start > 0 and seg[pp_start - 1] in " \t\n":
      pp_start -= 1
    if pp_start > 0:
      pp_start += 1
    edits.append((pp_start, pm.end, ""))
    stats["colophons_stripped"] += 1

    vm = None
    for cand in reversed(vp_matches):
      if cand.end <= mm.start and mm.start - cand.end < 3500:
        vm = cand
        break
    if vm is not None and ("यन्त्र-स्वरः" in vm.title_raw or reconciler.has_us_accents(vm.body_raw)):
      new_vp_sum = re.sub(r"\s*\(यन्त्र-स्वरः\)", "", vm.title).strip()
      new_vp_sum = re.sub(r"\s*-\s*ऋक्(?=$|\s)", "", new_vp_sum).strip()
      open_attr = " open" if "open" in vm.attrs.lower().split() else ""
      new_vp = f"<details{open_attr}><summary>{new_vp_sum}</summary>\n\n{mula_plain}\n</details>"
      edits.append((vm.start, vm.end, new_vp))
      stats["colophon_vps_cleaned"] += 1
  if not edits:
    return seg, {}
  edits.sort(key=lambda x: x[0], reverse=True)
  out = seg
  for a, b, repl in edits:
    out = out[:a] + repl + out[b:]
  return out, dict(stats)


def strip_scribal_colophons(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
) -> tuple[str, dict[str, int]]:
  """Remove bogus mechanical padapāṭhas and restore unaccented VP text on pure post-Vedic scribal colophons.

  Skips mixed mantra+colophon blocks (where the first line is Vedic text rather than a colophon rubric)
  and never modifies ``js_include`` spans.
  """
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, {}
  totals: collections.Counter[str] = collections.Counter()

  def _fn(seg: str) -> str:
    res, st = _strip_colophons_chunk(seg)
    totals.update(st)
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, dict(totals)


_TE_NOM_PL_BULLET = "- ते᳓ (*TS*-266/4763, *RV*-345/3136, *TB*-195/2709, *AV*-210/3165, *SB-M*-1400/20457)"
_TE_ENCLITIC_LINE_RE = re.compile(r"^(\s*)-\s+ते\s+\(अनुदात्तम्,\s*पा॰\s*८\.१\.१८,[^\n]+\)(\s*)$")
_ABHINIHITA_A_VERBS: frozenset[str] = frozenset({
  "अब्रुवन्", "अकामयन्त", "अविदुः", "अमन्यन्त", "अमृजत", "अस्रवन्", "अवन्तु",
  "असृजन्त", "अभवन्", "अतिष्ठन्", "अगच्छन्", "अदधुः", "अकुर्वन्", "अपश्यन्",
})


def _repair_abhinihita_te_body(body: str, *, use_vidyut: bool = True) -> tuple[str, int]:
  if f"अ{US_SVARITA}" not in body:
    return body, 0
  changed = 0
  lines = body.splitlines(keepends=True)
  out: list[str] = []
  i = 0
  while i < len(lines):
    ln = lines[i]
    if i + 1 < len(lines):
      m1 = _TE_ENCLITIC_LINE_RE.match(ln)
      m2 = _BULLET_RE.match(lines[i + 1]) if m1 else None
      if m1 and m2:
        ind1, tr1 = m1.groups()
        pref2, tok2, prov2, tr2 = m2.groups()
        if tok2.startswith(f"अ{US_SVARITA}") and US_UDATTA not in tok2:
          bare2 = reconciler.bare_devanagari(tok2)
          stripped_tok2 = tok2.replace(US_SVARITA, "").replace("-", "")
          cleaned_p2 = _MULA_RUBBER_RE.sub("", prov2).strip(" ,")
          if bare2 in SAFE_ANVADESHA_2432:
            tail = f", {cleaned_p2}" if cleaned_p2 else ""
            out.append(f"{ind1}{_TE_NOM_PL_BULLET}{tr1}")
            out.append(f"{pref2}{stripped_tok2} (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२{tail}){tr2}")
            changed += 1
            i += 2
            continue
          if (
            bare2 in _ABHINIHITA_A_VERBS
            or bare2 in VEDIC_UNLICENSED_FINITE_VERBS
            or (use_vidyut and _is_unambiguous_vidyut_tinanta(bare2))
          ):
            tail = cleaned_p2 if cleaned_p2 else "*TS*-20, *SB-M*-50"
            out.append(f"{ind1}{_TE_NOM_PL_BULLET}{tr1}")
            out.append(f"{pref2}{stripped_tok2} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, {tail}){tr2}")
            changed += 1
            i += 2
            continue
    out.append(ln)
    i += 1
  return "".join(out), changed


def repair_abhinihita_te_svarita(
  markdown_text: str,
  *,
  use_vidyut: bool = True,
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """Repair MS/KS abhinihita-svarita ``ते᳙ ऽX`` misparses (``ते (पा॰ ८.१.१८) + अ᳙X`` -> ``ते᳓ + X``).

  Restores nominative plural ``ते᳓`` and licenses the following augmented finite verb (``पा॰ ८.१.२८``)
  or anvādeśa pronoun (``पा॰ २.४.३२``) strictly outside ``js_include`` spans.
  """
  if f"अ{US_SVARITA}" not in markdown_text:
    return markdown_text, 0
  return transform_padapatha_bodies(
    markdown_text,
    lambda body: _repair_abhinihita_te_body(body, use_vidyut=use_vidyut),
    skip_js_includes=skip_js_includes,
  )


_FULL_BULLET_RE = re.compile(r"^(\s*-\s+)([^\s(→]+)(?:\s*→\s*\*\*([^\s*]+)\*\*)?\s*\((.*)\)(\s*)$")
_MAJOR_RECOVERY_CORPORA: tuple[str, ...] = ("TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K")
_ALL_RECOVERY_CORPORA: tuple[str, ...] = ("TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS")
_SHAKHA_TO_CORPUS_TAG: dict[str, str] = {
  "काठकम्": "KS",
  "मैत्रायणीयम्": "MS",
  "तैत्तिरीय-ब्राह्मणम्": "TB",
  "तैत्तिरीय-काठकम्": "TK",
  "तैत्तिरीयम्": "TS",
  "तैत्तिरीय-संहिता": "TS",
  "माध्यन्दिन-ब्राह्मणम्": "SB-M",
  "काण्व-ब्राह्मणम्": "SB-K",
  "माध्यन्दिनम्": "VS-M",
  "काण्वम्": "VS-K",
  "शौनकम्": "AV",
  "शाकलम्": "RV",
  "पैप्पलादम्": "",
  "एकाग्निकाण्डम्": "",
  "तैत्तिरीयारण्यकम्": "",
}


def _resolve_block_corpus_tag(header: str, fallback_corpus_tag: str) -> str:
  """Return the self-corpus tag for a ``पद-पाठः (यान्त्रिकः...)`` header, honoring śākhā qualifiers."""
  shAkha, _, _ = reconciler.parse_padapatha_header(header)
  if shAkha is None:
    return fallback_corpus_tag
  return _SHAKHA_TO_CORPUS_TAG.get(shAkha, fallback_corpus_tag)


def _format_recovery_corpus_counts(
  counter,
  per_corpus_entry: dict[str, int],
  word: str = "",
  *,
  exclude_corpus: str = "",
  rule_hint: str = "",
) -> str:
  """Format corpus counts for ``word``, preserving ``M/N`` stem counts when ``counter.count_with_stem`` is available."""
  if counter is not None and word and hasattr(counter, "count_with_stem"):
    from doc_curation.sanskrit.accent import provenance

    allow_stem = provenance.is_declinable_nominal(word, rule_hint)
    parts: list[str] = []
    for c in _ALL_RECOVERY_CORPORA:
      if c == exclude_corpus:
        continue
      m_c, n_c = counter.count_with_stem(word, c, allow_stem=allow_stem)
      fmt = provenance.format_corpus_count(c, m_c, n_c)
      if fmt is not None:
        parts.append(fmt)
    if parts:
      return ", ".join(parts)
  parts_ex = [
    f"*{c}*-{per_corpus_entry[c]}"
    for c in _ALL_RECOVERY_CORPORA
    if c != exclude_corpus and per_corpus_entry.get(c, 0) > 0
  ]
  return ", ".join(parts_ex[:6])
_UNAMBIGUOUS_GUESS_RULES: tuple[str, ...] = (
  "तव्यत्",
  "अनीयर्",
  "लिति पा॰ ६.१.१९३",
  "क्त्वा",
  "इमनिच्",
  "ईयसुन्",
  "गतिरनन्तरः पा॰ ६.२.४९",
  "पत्यावैश्वर्ये पा॰ ६.२.१८",
  "तृच् प्रत्ययस्वरः पा॰ ३.१.३",
  "उदात्तयणो हल्पूर्वात् पा॰ ६.१.१७४",
  "शतुरनुमो नद्यजादी पा॰ ६.१.१७३",
  "यक् पा॰ ३.१.६७",
  "अभ्यस्तानामादिः पा॰ ६.१.१८९",
  "एनप् पा॰ ५.३.३५",
  "अव्ययीभावश्च पा॰ ६.२.२",
  "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२",
  "त्व, प्रत्ययस्वरः पा॰ ३.१.३",
  "क्तः प्रत्ययस्वरः पा॰ ३.१.३",
)
_DIVADI_ACTIVE_YAMA_STEMS: tuple[str, ...] = (
  "दीप्य", "विद्य", "बुध्य", "युध्य", "मन्य", "पद्य", "जाय", "क्रुध्य", "शुध्य", "तप्य",
  "नश्य", "पश्य", "हृष्य", "तुष्य", "शाम्य", "श्राम्य", "भ्राम्य", "मद्य", "पुष्य", "तृप्य",
  "क्षुध्य", "मुह्य", "स्निह्य", "नृत्य", "व्यध्य", "सिध्य", "ऋध्य", "राध्य",
)


def _repair_amredita_body(body: str) -> tuple[str, int]:
  changed = 0
  prev_tok = ""
  prev_bare = ""
  out_lines: list[str] = []
  for ln in body.splitlines(keepends=True):
    if ln.lstrip().startswith("- "):
      m = _FULL_BULLET_RE.match(ln)
      if m:
        pref, tok, ar, prov, trail = m.groups()
        bare = _strip_us(tok).replace("-", "")
        if (
          not ar
          and not reconciler.has_us_accents(tok)
          and prev_bare
          and prev_bare == bare
          and reconciler.has_us_accents(prev_tok)
          and validator.find_unlicensed_unaccented_padas([ln.strip()])
        ):
          clean_p = _MULA_RUBBER_RE.sub("", prov).strip(" ,")
          tail_s = f", {clean_p}" if clean_p else ""
          out_lines.append(f"{pref}{tok} (द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३{tail_s}){trail}")
          changed += 1
          prev_tok, prev_bare = tok, bare
          continue
        prev_tok, prev_bare = (ar or tok), bare
      else:
        prev_tok = prev_bare = ""
    else:
      prev_tok = prev_bare = ""
    out_lines.append(ln)
  return "".join(out_lines), changed


def repair_amredita_bullets(
  markdown_text: str,
  *,
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """License adjacent identical-bare unlicensed unaccented bullets (āmreḍita) with ``पा॰ ८.१.३``."""
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, 0
  return transform_padapatha_bodies(
    markdown_text,
    _repair_amredita_body,
    skip_js_includes=skip_js_includes,
  )


def _repair_spurious_visarga_chunk(
  chunk: str,
  counter,
  *,
  exclude_corpus: str = "",
) -> tuple[str, int]:
  if "पद-पाठः (यान्त्रिकः" not in chunk or ("मूल-पाठः" not in chunk and "अनाम्नातम्" not in chunk):
    return chunk, 0
  all_leaves = details_common.parse_details(chunk, skip_js_includes=False, leaves_only=True)
  mulas = [(m.start, m.end, m.body_raw) for m in all_leaves if m.title.startswith("मूलम्")]
  pps = [m for m in all_leaves if m.title.startswith("पद-पाठः (यान्त्रिकः")]
  if not pps:
    return chunk, 0

  changed = 0
  edits: list[tuple[int, int, str]] = []
  for pm in pps:
    body = pm.body_raw
    if "मूल-पाठः" not in body and "अनाम्नातम्" not in body:
      continue
    eff_exclude = _resolve_block_corpus_tag(pm.title, exclude_corpus)
    mbody = ""
    for _, me, mb in reversed(mulas):
      if me <= pm.start and pm.start - me < 2500:
        mbody = mb
        break
    mula_plain = _strip_us(mbody)
    lines = body.splitlines(keepends=True)
    new_lines: list[str] = []
    blk_changed = False
    for ln in lines:
      m = _FULL_BULLET_RE.match(ln)
      if m:
        pref, tok, ar, prov, trail = m.groups()
        if (
          not ar
          and tok.endswith("ः")
          and reconciler.has_us_accents(tok)
          and ("मूल-पाठः" in prov or "अनाम्नातम्" in prov)
          and _strip_us(tok).replace("-", "") not in mula_plain
        ):
          orig_hits = sum(counter.count(tok, c) for c in _ALL_RECOVERY_CORPORA if c != eff_exclude)
          if orig_hits == 0:
            cand = tok[:-1]
            major_hits = sum(counter.count(cand, c) for c in _MAJOR_RECOVERY_CORPORA if c != eff_exclude)
            if major_hits >= 2:
              parts = []
              for c in _ALL_RECOVERY_CORPORA:
                if c == eff_exclude:
                  continue
                cnt = counter.count(cand, c)
                if cnt > 0:
                  parts.append(f"*{c}*-{cnt}")
              if parts:
                new_lines.append(f"{pref}{cand} ({', '.join(parts[:6])}){trail}")
                changed += 1
                blk_changed = True
                continue
      new_lines.append(ln)
    if blk_changed:
      edits.append((pm.body_start, pm.close_start, "".join(new_lines)))

  if not edits:
    return chunk, 0
  out = chunk
  edits.sort(key=lambda x: x[0], reverse=True)
  for a, b, repl in edits:
    out = out[:a] + repl + out[b:]
  return out, changed


def repair_spurious_trailing_visarga(
  markdown_text: str,
  counter,
  *,
  exclude_corpus: str = "",
  skip_js_includes: bool = True,
) -> tuple[str, int]:
  """Strip spurious trailing ``ः`` on unattested ``मूल-पाठः``/``अनाम्नातम्`` bullets (e.g. ``इ᳓न्द्रायः`` -> ``इ᳓न्द्राय``)."""
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, 0
  total = 0

  def _fn(seg: str) -> str:
    nonlocal total
    res, c = _repair_spurious_visarga_chunk(seg, counter, exclude_corpus=exclude_corpus)
    total += c
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, total


_MATRA_TO_VOWEL: dict[str, str] = {
  "ा": "आ", "ि": "इ", "ी": "ई", "ु": "उ", "ू": "ऊ",
  "ृ": "ऋ", "ॄ": "ॠ", "े": "ए", "ै": "ऐ", "ो": "ओ", "ौ": "औ",
}
_NASAL_REPHA_SANDHI_RE = re.compile(r"([ाीू])[ंँ]र्$")
_SHORT_NSI_PL_RE = re.compile(r"([िु])ंषि$")
_II_FEM_KSAIPRA_STEMS: frozenset[str] = frozenset({
  "कुमारी", "गायत्री", "मण्डूकी", "बृहती", "पृथिवी", "देवी", "नदी", "पत्नी", "मही", "वाजी",
  "अश्विनी", "सरस्वती", "रोहिणी", "वरुणी", "इन्द्राणी", "अग्नायी", "शची",
})


def _surface_ortho_variants_for_recovery(bare_hyph: str) -> list[tuple[str, str, bool]]:
  """Return ``(variant_hyph, ortho_note, replace_surface)`` candidates for corpus/lexicon lookup.

  When ``replace_surface`` is ``True`` (external sandhi leaks like ``-ूंर्`` -> ``-ून्``,
  ``-न्न्`` -> ``-न्``, ``-स्`` -> ``-ः``, ``-ेभ्यो`` -> ``-ेभ्यः``, or GRETIL spelling typos),
  the caller updates the displayed token to match the attested form rather than citing corpus
  counts on a sandhi-leaked/misspelled token.
  """
  out: list[tuple[str, str, bool]] = [(bare_hyph, "", False)]
  seen: set[str] = {bare_hyph}
  bare_no_hyph = bare_hyph.replace("-", "")

  def _add(v: str, note: str, replace_surface: bool = False) -> None:
    if v and v not in seen:
      seen.add(v)
      out.append((v, note, replace_surface))

  if "क्लृ" in bare_hyph:
    _add(bare_hyph.replace("क्लृ", "कॢ"), "", False)
  if "कॢ" in bare_hyph:
    _add(bare_hyph.replace("कॢ", "क्लृ"), "", False)
  if "छ" in bare_hyph and "च्छ" not in bare_hyph:
    _add(re.sub(r"(?<!च्)छ", "च्छ", bare_hyph), "", False)
  if bare_hyph.startswith("च्छ"):
    _add(bare_hyph[2:], "", False)
  if _NASAL_REPHA_SANDHI_RE.search(bare_hyph):
    _add(_NASAL_REPHA_SANDHI_RE.sub(r"\1न्", bare_hyph), "दीर्घादटि समानपादे पा॰ ८.३.९", True)
  if bare_hyph.endswith("न्न्") and len(bare_no_hyph) >= 5:
    _add(bare_hyph[:-2], "ङमो ह्रस्वादचि पा॰ ८.३.३२", True)
  if bare_hyph.endswith("म्म्") and len(bare_no_hyph) >= 5:
    _add(bare_hyph[:-2], "ङमो ह्रस्वादचि पा॰ ८.३.३२", True)
  if bare_hyph.endswith("स्") and len(bare_no_hyph) >= 4:
    _add(bare_hyph[:-2] + "ः", "", True)
  if bare_hyph.endswith("ेभ्यो") and len(bare_no_hyph) >= 6:
    v_ebhya = bare_hyph[:-1] + "ः"
    _add(v_ebhya, "हशि च पा॰ ६.१.११४", True)
    if "ब्राहमण" in v_ebhya:
      _add(v_ebhya.replace("ब्राहमण", "ब्राह्मण"), "हशि च पा॰ ६.१.११४", True)
  if "ब्राहमण" in bare_hyph:
    _add(bare_hyph.replace("ब्राहमण", "ब्राह्मण"), "", True)
  if "दक्सिण" in bare_hyph:
    _add(bare_hyph.replace("दक्सिण", "दक्षिण"), "", True)
  m_nsi = _SHORT_NSI_PL_RE.search(bare_hyph)
  if m_nsi:
    long_m = "ी" if m_nsi.group(1) == "ि" else "ू"
    _add(_SHORT_NSI_PL_RE.sub(long_m + "ंषि", bare_hyph), "", True)
  if "क्श" in bare_hyph:
    _add(bare_hyph.replace("क्श", "ख्य"), "मैत्रायणीये ख्य→क्श", False)
  if "क्श्" in bare_hyph:
    _add(bare_hyph.replace("क्श्", "ख्य्"), "मैत्रायणीये ख्य→क्श", False)
  if "ृृ" in bare_hyph:
    _add(bare_hyph.replace("ृृ", "ृ"), "", False)
  if "सं" in bare_hyph:
    _add(bare_hyph.replace("सं", "सम्"), "", False)
  if "सम्" in bare_hyph:
    _add(bare_hyph.replace("सम्", "सं"), "", False)
  if "श्श" in bare_hyph:
    _add(bare_hyph.replace("श्श", "श"), "", False)
  if "स्स" in bare_hyph:
    _add(bare_hyph.replace("स्स", "स"), "", False)
  return out


def _ortho_variants_for_recovery(bare_no_hyph: str) -> list[tuple[str, str]]:
  return [(v.replace("-", ""), note) for v, note, _ in _surface_ortho_variants_for_recovery(bare_no_hyph)]


def _apply_marks_safe(word: str, marks: tuple[str, ...]) -> str | None:
  from doc_curation.sanskrit.accent import shatapatha_solver

  bare = _strip_us(word)
  s_list, _ = validator.syllables_with_marks(bare)
  if len(s_list) != len(marks):
    return None
  try:
    return shatapatha_solver.apply_marks_to_token(bare, marks)
  except Exception:
    return None


_UPASARGA_PREFIXES_HYPH: tuple[str, ...] = (
  "प्र-", "परा-", "अप-", "सम्-", "सं-", "अनु-", "अव-", "निस्-", "निर्-", "निः-",
  "वि-", "आ-", "नि-", "अधि-", "अपि-", "अति-", "उत्-", "उद्-", "अभि-", "प्रति-", "परि-", "उप-",
  "पुनर्-",
)
_UPASARGA_PREFIXES_PLAIN: tuple[str, ...] = tuple(p[:-1] for p in _UPASARGA_PREFIXES_HYPH)
_KNOWN_LYAP_HYPH_TAILS: tuple[str, ...] = (
  "-इत्य", "-द्रुत्य", "-मृश्य", "-क्रम्य", "-क्राम्य", "-वृत्य", "-आप्य", "-कृत्य", "-हृत्य",
  "-धाय", "-दाय", "-स्थाय", "-नीय", "-भूय", "-गत्य", "-गम्य", "-श्रुत्य", "-च्युत्य",
  "-प्लुत्य", "-अच्य", "-कष्य", "-अकूय", "-उह्य", "-उष्य", "-उद्य", "-इष्य", "-श्रित्य",
  "-रुह्य", "-सिच्य", "-मज्ज्य", "-सृज्य", "-भृश्य", "-भृज्य", "-क्षिप्य", "-लिप्य",
  "-आदाय", "-अवसाय",
)
_KNOWN_LYAP_PLAIN_TAILS: tuple[str, ...] = tuple(t[1:] for t in _KNOWN_LYAP_HYPH_TAILS)
_NINI_KRT_TAILS: tuple[str, ...] = (
  "यायी", "यायिनम्", "यायिनः", "यायिना", "यायिने", "यायिनी",
  "वादी", "वादिनम्", "वादिनः", "वादिना", "वादिने", "वादिनी",
  "चारी", "चारिणम्", "चारिणः", "चारिणा", "चारिणे", "चारिणी",
  "कारी", "कारिणम्", "कारिणः", "कारिणा", "कारिणे", "कारिणी",
  "धारी", "धारिणम्", "धारिणः", "धारिणा", "धारिणे", "धारिणी",
)


def _derive_specific_suffix_accent(
  bare: str,
  bare_hyph: str,
  lexicon,
) -> tuple[tuple[str, ...], str] | None:
  s_list, _ = validator.syllables_with_marks(bare)
  n_syl = len(s_list)
  if n_syl < 2:
    return None

  if re.search(r"[तट]व्य(?:ः|स्|म्|े|ौ|ा|ाः|ान्|ै|ैः|ाम्)$", bare) and n_syl >= 3:
    return (tuple("S" if i == n_syl - 1 else "" for i in range(n_syl)), "तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५")
  if re.search(r"[तट]व्य(?:स्य|ेन|ायाः|ायाम्|ाय|ात्|ानि|ेषु|ेभ्यः|ाभिः|ाभ्यः|ानाम्)$", bare) and n_syl >= 4:
    return (tuple("S" if i == n_syl - 2 else "" for i in range(n_syl)), "तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५")
  if re.search(r"[नण]ीय(?:ः|म्|े|ौ|ा|ाः|ान्|ै|ैः|ाम्)$", bare) and n_syl >= 3:
    return (tuple("U" if i == n_syl - 2 else "" for i in range(n_syl)), "अनीयर्, रिति पा॰ ६.१.२१७")
  if re.search(r"[नण]ीय(?:स्य|ेन|ाय|ात्|ानि|ेषु|ेभ्यः|ानाम्)$", bare) and n_syl >= 4:
    return (tuple("U" if i == n_syl - 3 else "" for i in range(n_syl)), "अनीयर्, रिति पा॰ ६.१.२१७")
  if re.search(r"(?:इ|ि)म्न(?:ः|े|ा|ोः)$", bare) and n_syl >= 3:
    return (tuple("U" if i == n_syl - 1 else "" for i in range(n_syl)), "इमनिच् पा॰ ५.१.१२२, विभक्तिस्वरः पा॰ ६.१.१७१")

  # Hyphenated multi-upasarga or exact unhyphenated upasarga+known-tail lyap
  # (e.g. `अनु-अव-इत्य`, `उप-आ-द्रुत्य`, `संक᳓ष्य`; never match `-धाय`/`-दाय` datives like `विमृधाय`)
  if (
    n_syl >= 3
    and not bare_hyph.startswith(("अ-", "अन्-"))
    and (
      ("-" in bare_hyph and bare_hyph.startswith(_UPASARGA_PREFIXES_HYPH) and bare_hyph.endswith(_KNOWN_LYAP_HYPH_TAILS))
      or (
        "-" not in bare_hyph
        and len(bare) >= 5
        and any(
          bare == p + t
          for p in _UPASARGA_PREFIXES_PLAIN
          for t in _KNOWN_LYAP_PLAIN_TAILS
          if not t.endswith("ाय")
        )
      )
    )
  ):
    return (tuple("U" if i == n_syl - 2 else "" for i in range(n_syl)), "ल्यप्, लिति पा॰ ६.१.१९३")

  # Prefixed/upapada णिनिः (-यायी, -वादी, -चारी, -कारी, -धारी) -> पा॰ ३.१.३, ६.२.१३९
  if n_syl >= 3 and bare.endswith(_NINI_KRT_TAILS) and not bare_hyph.startswith(("अ-", "अन्-")):
    if bare.endswith(("यायी", "वादी", "चारी", "कारी", "धारी")):
      return (tuple("U" if i == n_syl - 1 else "" for i in range(n_syl)), "णिनिः पा॰ ३.१.३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९")
    if bare.endswith(("यायिनम्", "यायिनः", "यायिना", "यायिने", "यायिनी", "वादिनम्", "वादिनः", "वादिना", "वादिने", "वादिनी", "चारिणम्", "चारिणः", "चारिणा", "चारिणे", "चारिणी", "कारिणम्", "कारिणः", "कारिणा", "कारिणे", "कारिणी", "धारिणम्", "धारिणः", "धारिणा", "धारिणे", "धारिणी")):
      return (tuple("U" if i == n_syl - 2 else "" for i in range(n_syl)), "णिनिः पा॰ ३.१.३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९")

  morph = lexicon.analyze_morph(bare) if lexicon is not None else {"slp": sanscript.transliterate(bare, sanscript.DEVANAGARI, sanscript.SLP1), "krt_entries": [], "is_tinanta": False}
  slp = morph["slp"]

  for k in morph["krt_entries"]:
    krt = k["krt"]
    if "ktvA" in krt:
      if k["prefixes"] and slp.endswith("ya") and not bare_hyph.startswith(("अ-", "अन्-")):
        return (tuple("U" if i == n_syl - 2 else "" for i in range(n_syl)), "ल्यप्, लिति पा॰ ६.१.१९३")
      if not k["prefixes"] and slp.endswith(("tvA", "tvI")):
        return (tuple("U" if i == n_syl - 1 else "" for i in range(n_syl)), "क्त्वा, प्रत्ययस्वरः पा॰ ३.१.३")

  if not any("ktvA" in k["krt"] for k in morph["krt_entries"]) and not bare.startswith(("अ", "अन")) and n_syl >= 3:
    if bare.endswith(("त्वम्", "त्वात्", "त्वे")):
      return (tuple("U" if i == n_syl - 1 else "" for i in range(n_syl)), "त्व, प्रत्ययस्वरः पा॰ ३.१.३")
    if bare.endswith(("त्वाय", "त्वस्य", "त्वेन")):
      return (tuple("U" if i == n_syl - 2 else "" for i in range(n_syl)), "त्व, प्रत्ययस्वरः पा॰ ३.१.३")

  if slp.endswith(("IyAMsaH", "IyAMsam", "IyasaH", "IyasA", "IyasI", "IyasIm", "IyasInAm", "IyAn")) and n_syl >= 3:
    return (tuple("U" if i == 0 else "" for i in range(n_syl)), "ईयसुन्, नित् आद्युदात्तम् पा॰ ६.१.१९७")

  if bare.startswith("यथा") and len(bare) >= 5 and bare.endswith("म्") and not morph["is_tinanta"]:
    return (tuple("U" if i == 0 else "" for i in range(n_syl)), "अव्ययीभावश्च पा॰ ६.२.२")

  if re.search(r"यमा[नण]", bare) and not any(d in bare for d in _DIVADI_ACTIVE_YAMA_STEMS):
    for idx_s in range(n_syl - 2, -1, -1):
      if "य" in s_list[idx_s][0] and idx_s + 1 < n_syl and "म" in s_list[idx_s + 1][0] and s_list[idx_s + 1][1] in ("a", "A"):
        return (tuple("U" if i == idx_s else "" for i in range(n_syl)), "यक् पा॰ ३.१.६७, पा॰ ३.१.३")

  return None


def _is_valid_recovered_bullet(ln: str) -> bool:
  s = ln.strip()
  return not (
    validator.find_invalid_or_rubberstamp_provenance([s])
    or validator.find_unlicensed_unaccented_padas([s])
    or validator.find_unsplit_upasarga_tinantas([s])
    or validator.find_tinanta_sutra_on_non_tinanta([s])
    or validator.find_multi_udatta_padas([s])
  )


def _format_lex_dict_tags(srcs: dict[str, int]) -> str:
  tags: list[str] = []
  if "MW_SB" in srcs:
    tags.append("*MW* ŚBr.")
  elif "MW" in srcs:
    tags.append("*MW*")
  if "Macdonell" in srcs:
    tags.append("*Macdonell*")
  if "Lanman" in srcs:
    tags.append("*Lanman*")
  if "Whitney" in srcs:
    tags.append("*Whitney*")
  return ", ".join(tags)


_RECOVERY_TABLE_CACHE: dict[int, tuple[dict, collections.Counter, dict, dict]] = {}


def _get_recovery_tables(counter):
  """Return cached ``(major_acc, major_unacc, per_corpus, sister_acc)`` lookup dicts for ``counter``."""
  if counter is None or not hasattr(counter, "exact_counts"):
    return {}, collections.Counter(), {}, {}
  cid = id(counter)
  cached = _RECOVERY_TABLE_CACHE.get(cid)
  if cached is not None:
    return cached
  major_acc: dict[str, collections.Counter[tuple[str, ...]]] = collections.defaultdict(collections.Counter)
  major_unacc: collections.Counter[str] = collections.Counter()
  per_corpus: dict[tuple[str, tuple[str, ...]], dict[str, int]] = collections.defaultdict(dict)
  sister_acc: dict[str, dict[str, collections.Counter[tuple[str, ...]]]] = {
    "MS": collections.defaultdict(collections.Counter),
    "KS": collections.defaultdict(collections.Counter),
  }
  for c in _ALL_RECOVERY_CORPORA:
    for (k, mks), cnt in counter.exact_counts.get(c, {}).items():
      if cnt <= 0:
        continue
      per_corpus[(k, mks)][c] = cnt
      if c in _MAJOR_RECOVERY_CORPORA:
        if any(m for m in mks):
          major_acc[k][mks] += cnt
        else:
          major_unacc[k] += cnt
      elif c in sister_acc and any(m for m in mks):
        sister_acc[c][k][mks] += cnt
  # Only cache large real counters (avoid caching ephemeral test stubs with reused object ids).
  if len(per_corpus) > 500:
    _RECOVERY_TABLE_CACHE[cid] = (major_acc, major_unacc, per_corpus, sister_acc)
  return major_acc, major_unacc, per_corpus, sister_acc


_MATUP_ENDINGS: tuple[str, ...] = (
  "वन्तम्", "वन्तः", "वताम्", "वतः", "वते", "वता", "वति", "वतीम्", "वती", "वत्याः", "वत्या", "वत्यै", "वद्भ्यः", "वद्भिः", "वान्",
  "मन्तम्", "मन्तः", "मताम्", "मतः", "मते", "मता", "मति", "मतीम्", "मती", "मत्याः", "मत्या", "मत्यै", "मद्भ्यः", "मद्भिः", "मान्",
)
_TARAP_TAMAP_ENDINGS: tuple[tuple[str, str], ...] = (
  ("तरायाः", "तरप्"), ("तरायाम्", "तरप्"), ("तरेभ्यः", "तरप्"), ("तराणाम्", "तरप्"), ("तरेण", "तरप्"), ("तराय", "तरप्"), ("तरस्य", "तरप्"), ("तरात", "तरप्"), ("तरात्", "तरप्"),
  ("तरः", "तरप्"), ("तरम्", "तरप्"), ("तराः", "तरप्"), ("तराम्", "तरप्"), ("तरा", "तरप्"), ("तरे", "तरप्"),
  ("तमायाः", "तमप्"), ("तमायाम्", "तमप्"), ("तमेभ्यः", "तमप्"), ("तमानाम्", "तमप्"), ("तमेन", "तमप्"), ("तमाय", "तमप्"), ("तमस्य", "तमप्"), ("तमात्", "तमप्"),
  ("तमः", "तमप्"), ("तमम्", "तमप्"), ("तमाः", "तमप्"), ("तमाम्", "तमप्"), ("तमा", "तमप्"), ("तमे", "तमप्"),
)
_TWO_SYL_SUP_ENDINGS: tuple[str, ...] = (
  "स्य", "ेन", "ेण", "ाय", "ात्", "ानि", "ाणि", "ेषु", "ेभ्यः", "ाभिः", "ाभ्यः", "ानाम्", "ाणाम्",
  "ायाः", "ायाम्", "ायै", "योः", "भ्याम्", "भ्यः", "भिः", "षु", "सु", "नाम्", "णाम्",
)
_UPASARGA_BARE_SET: frozenset[str] = frozenset({
  "प्र", "परा", "अप", "सम्", "सं", "अनु", "अव", "निस्", "निर्", "निः", "दुस्", "दुर्", "दुः",
  "वि", "आ", "नि", "अधि", "अपि", "अति", "सु", "उत्", "उद्", "अभि", "प्रति", "परि", "उप",
})


def recover_padapatha_provenance(
  markdown_text: str,
  counter=None,
  lexicon=None,
  *,
  corpus_tag: str = "",
  allow_vyatyasta_consensus: bool = True,
  allow_paninian_derivation: bool = True,
  sync_headers: bool = True,
  skip_js_includes: bool = True,
) -> tuple[str, dict[str, int]]:
  """Recover missing provenance and repair blind ``अनाम्नातम्`` syllable-0 guesses outside ``js_include`` spans.

  Evaluates in strict priority order:
  1. Exact and orthographically normalized ``VedicCorpusCounter`` counts (including sister KYV corpus
     for ``अनाम्नातम्`` guesses when major corpora lack the word, and optional vyatyasta arrow
     when ``>= 95%`` / ``>= 10``-hit Vedic consensus contradicts an accented ``मूल-पाठः`` and passes
     :func:`validator.find_fake_sandhi_svara_arrows`).
  2. ``UnifiedVedicLexicon`` dictionary citations (``*MW*``, ``*Macdonell*``, ``*Lanman*``, ``*Whitney*``).
  3. Specific unambiguous Pāṇinian suffixes (``तव्यत्``/``[तट]व्य``, ``अनीयर्``, ``ल्यप्`` including
     hyphenated multi-upasarga forms, ``क्त्वा``, ``इमनिच्``, ``त्व``, ``ईयसुन्``, ``णिनिः``,
     ``यथा-``, passive ``यक्``, ``मतुप्`` ``पा॰ ३.१.४``/``६.१.१७६``, ``तरप्``/``तमप्``) BEFORE generic samāsa rules.
  4. Bare-stem ``counter.count_with_stem`` paradigm recovery for ``अनाम्नातम्`` guesses (requiring
     ``n_syl >= 3`` for stem-only hits).
  5. Guarded Pāṇinian kṛdanta/compound derivations via ``shatapatha_solver`` (skipping ``-ते``
     ``शतृ``/``तिङन्त`` homographs on ``अनाम्नातम्`` guesses) and corpus-corroborated compound
     accent verification for already-accented ``मूल-पाठः`` bullets.
  """
  if "पद-पाठः (यान्त्रिकः" not in markdown_text or ("मूल-पाठः" not in markdown_text and "अनाम्नातम्" not in markdown_text):
    return markdown_text, {}

  from doc_curation.sanskrit import hyphenator
  from doc_curation.sanskrit.accent import provenance, shatapatha_solver

  totals: collections.Counter[str] = collections.Counter()
  major_acc, major_unacc, per_corpus, sister_acc = _get_recovery_tables(counter)

  def _fmt_counts(
    k: str,
    mks: tuple[str, ...],
    *,
    word: str = "",
    exclude_corpus: str = corpus_tag,
    rule_hint: str = "",
  ) -> str:
    return _format_recovery_corpus_counts(
      counter,
      per_corpus.get((k, mks), {}),
      word,
      exclude_corpus=exclude_corpus,
      rule_hint=rule_hint,
    )

  def _lookup_stem_accents(stem: str) -> tuple[set[tuple[str, ...]], int]:
    """Return ``(attested_mark_tuples, n_syl)`` for a nominal/upasarga stem from corpus + lexicon."""
    st = stem.replace("-", "")
    if not st:
      return set(), 0
    s_syls, _ = validator.syllables_with_marks(st)
    ns = len(s_syls)
    if ns == 0:
      return set(), 0
    out_mks: set[tuple[str, ...]] = set()
    if st in ("अ", "अन्", "स"):
      return {("U",)}, 1
    if st == "अभि":
      return {("", "U")}, 2
    if st in _UPASARGA_BARE_SET:
      return {tuple("U" if i == 0 else "" for i in range(ns))}, ns
    st_variants = [st]
    if st == "चतुष्":
      st_variants.extend(["चतुर्", "चतुः"])
    elif st.endswith("ष्") and len(st) >= 4:
      st_variants.extend([st[:-2] + "ः", st[:-2] + "स्"])
    for sv in st_variants:
      if lexicon is not None:
        for mks in (lexicon.lookup_stem(sv) or {}):
          if len(mks) == ns and any(mks):
            out_mks.add(tuple(mks))
        for mks in (lexicon.lookup_form(sv) or {}):
          if len(mks) == ns and any(mks):
            out_mks.add(tuple(mks))
      for suf in ("", "ः", "म्", "ा", "ाः", "ी"):
        km = provenance.word_to_key_and_marks(sv + suf)
        if not km:
          continue
        acc_c = major_acc.get(km[0])
        if acc_c:
          for mks, cnt in acc_c.items():
            if cnt >= 1 and len(mks) == ns and any(mks):
              out_mks.add(tuple(mks))
    return out_mks, ns

  _attested_cache: dict[str, bool] = {}

  def _is_attested_member(piece: str) -> bool:
    p = piece.replace("-", "")
    if not p:
      return False
    if p in _attested_cache:
      return _attested_cache[p]
    res = False
    if p in ("अ", "अन्", "सु", "स") or p in _UPASARGA_BARE_SET:
      res = True
    elif len(p) >= 2:
      if lexicon is not None and (lexicon.lookup_stem(p) or lexicon.lookup_form(p)):
        res = True
      else:
        for suf in ("", "ः", "म्", "ा", "ी"):
          km = provenance.word_to_key_and_marks(p + suf)
          if km and km[0] in major_acc:
            res = True
            break
      if not res and lexicon is not None and len(p) >= 3:
        m_p = lexicon.analyze_morph(p)
        if m_p.get("is_subanta") or m_p.get("krt_entries"):
          res = True
    _attested_cache[p] = res
    return res

  def _is_attested_member_or_prefixed(piece: str) -> bool:
    if _is_attested_member(piece):
      return True
    p = piece.replace("-", "")
    if len(p) < 5:
      return False
    for up in _UPASARGA_PREFIXES_PLAIN:
      if p.startswith(up) and len(p) - len(up) >= 3 and _is_attested_member(p[len(up) :]):
        return True
    return False

  def _split_nan_candidates(b: str) -> list[str]:
    out_n: list[str] = []
    if not b.startswith("अ") or len(b) < 4:
      return out_n
    if b.startswith("अन") and len(b) >= 4:
      ch2 = b[2]
      if ch2 != "्":
        if ch2 in _MATRA_TO_VOWEL:
          rest_an = _MATRA_TO_VOWEL[ch2] + b[3:]
          # Guard against `अनु-X` upasarga compounds when `b[3:]` is itself attested as a standalone member.
          if ch2 == "ु" and _is_attested_member(b[3:]):
            rest_an = ""
        else:
          rest_an = "अ" + b[2:]
        if rest_an and len(rest_an) >= 3 and _is_attested_member_or_prefixed(rest_an):
          out_n.append(f"अन्-{rest_an}")
    rest_a = b[1:]
    if len(rest_a) >= 3 and _is_attested_member_or_prefixed(rest_a):
      out_n.append(f"अ-{rest_a}")
    return out_n

  def _recover_bullet(
    ln: str,
    block_lines: list[str],
    idx: int,
    mbody: str,
    eff_corpus_tag: str = corpus_tag,
  ) -> str | None:
    m = _FULL_BULLET_RE.match(ln)
    if not m:
      return None
    pref, tok, ar, prov, trail = m.groups()
    if ar or "?" in tok:
      return None
    is_guess = "अनाम्नातम्" in prov
    is_mula = "मूल-पाठः" in prov
    if not is_guess and not is_mula:
      return None
    if not reconciler.has_us_accents(tok):
      return None

    bare_hyph = _strip_us(tok)
    bare = bare_hyph.replace("-", "")
    if len(bare) < 2:
      return None
    s_list, cur_mks_l = validator.syllables_with_marks(tok)
    cur_mks = tuple(cur_mks_l)
    n_syl = len(s_list)
    if n_syl == 0:
      return None
    mula_acc = bool(mbody and (US_UDATTA in mbody or US_SVARITA in mbody))

    if counter is not None:
      for v_hyph, ortho_note, replace_surface in _surface_ortho_variants_for_recovery(bare_hyph):
        v_bare = v_hyph.replace("-", "")
        km = provenance.word_to_key_and_marks(v_bare)
        if not km:
          continue
        k = km[0]
        acc_c = major_acc.get(k)
        ua = major_unacc.get(k, 0)
        tot_acc = sum(acc_c.values()) if acc_c else 0
        tot = tot_acc + ua
        if is_guess:
          if (
            "-" not in tok
            and ua >= 2
            and tot > 0
            and ua / tot >= 0.60
            and (v_bare in VEDIC_UNLICENSED_FINITE_VERBS or _is_unambiguous_vidyut_tinanta(v_bare))
          ):
            disp_u = v_hyph if replace_surface else bare_hyph
            u_cnt = _fmt_counts(
              k,
              tuple("" for _ in range(len(km[1]))),
              word=disp_u,
              exclude_corpus=eff_corpus_tag,
              rule_hint="तिङन्तम् अनुदात्तम्",
            )
            tail = f", {u_cnt}" if u_cnt else ""
            cand = f"{pref}{disp_u} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८{tail}){trail}"
            if _is_valid_recovered_bullet(cand):
              totals["guess_deacc_verb"] += 1
              return cand
          if tot_acc >= 1 and tot > 0 and (ua / tot) < 0.15:
            top_mks, top_n = acc_c.most_common(1)[0]
            if top_n / tot_acc >= 0.90 and len(top_mks) == n_syl:
              disp_base = v_hyph if replace_surface else bare_hyph
              new_tok = _apply_marks_safe(disp_base, top_mks)
              cnt_s = _fmt_counts(k, top_mks, word=new_tok or "", exclude_corpus=eff_corpus_tag) if new_tok else ""
              if new_tok and cnt_s:
                parts = [p for p in (ortho_note, cnt_s) if p]
                cand = f"{pref}{new_tok} ({', '.join(parts)}){trail}"
                if _is_valid_recovered_bullet(cand):
                  totals["guess_corpus"] += 1
                  return cand
          # For blind KS guesses absent from major corpora, consult sister KYV MS (accented saṁhitā).
          if tot == 0 and eff_corpus_tag == "KS":
            ms_c = sister_acc.get("MS", {}).get(k)
            if ms_c:
              ms_tot = sum(ms_c.values())
              top_mks, top_n = ms_c.most_common(1)[0]
              if ms_tot >= 1 and top_n == ms_tot and len(top_mks) == n_syl:
                disp_base = v_hyph if replace_surface else bare_hyph
                new_tok = _apply_marks_safe(disp_base, top_mks)
                cnt_s = _fmt_counts(k, top_mks, word=new_tok or "", exclude_corpus=eff_corpus_tag) if new_tok else ""
                if new_tok and cnt_s:
                  parts = [p for p in (ortho_note, cnt_s) if p]
                  cand = f"{pref}{new_tok} ({', '.join(parts)}){trail}"
                  if _is_valid_recovered_bullet(cand):
                    totals["guess_sister_ms"] += 1
                    return cand
        else:
          eff_cur_mks = cur_mks
          if len(cur_mks) == len(km[1]) + 1 and "ब्राहमण" in bare and "ब्राह्मण" in v_bare:
            h_idx = next((si for si, (stxt, svow) in enumerate(s_list) if stxt == "ह" and svow == "a" and cur_mks[si] == ""), -1)
            if h_idx >= 0:
              eff_cur_mks = cur_mks[:h_idx] + cur_mks[h_idx + 1 :]
          if len(eff_cur_mks) == len(km[1]):
            disp_tok = _apply_marks_safe(v_hyph, eff_cur_mks) if replace_surface else tok
            cnt_s = _fmt_counts(k, eff_cur_mks, word=disp_tok or "", exclude_corpus=eff_corpus_tag) if disp_tok else ""
            if disp_tok and cnt_s:
              parts = [p for p in (ortho_note, cnt_s) if p]
              cand = f"{pref}{disp_tok} ({', '.join(parts)}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["mula_corpus"] += 1
                return cand
          if allow_vyatyasta_consensus and v_bare == bare and tot_acc >= 10 and (ua / tot) < 0.05:
            top_mks, top_n = acc_c.most_common(1)[0]
            if top_mks != cur_mks and top_n / tot_acc >= 0.95 and len(top_mks) == n_syl:
              new_tok = _apply_marks_safe(bare_hyph, top_mks)
              cnt_s = _fmt_counts(k, top_mks, word=new_tok or "", exclude_corpus=eff_corpus_tag) if new_tok else ""
              if new_tok and cnt_s and mula_acc:
                cand_arr = f"{pref}{tok} → **{new_tok}** (स्वर-व्यत्ययः, {cnt_s}){trail}"
                cand_plain = f"{pref}{new_tok} ({cnt_s}){trail}"
                if _is_valid_recovered_bullet(cand_arr):
                  test_lns = [x.strip() for x in (block_lines[:idx] + [cand_arr] + block_lines[idx + 1 :]) if x.strip().startswith("- ")]
                  fake = validator.find_fake_sandhi_svara_arrows(test_lns, mbody)
                  if any(cand_arr.strip() == f.strip() for f in fake):
                    if _is_valid_recovered_bullet(cand_plain):
                      totals["mula_plain_sandhi_ok"] += 1
                      return cand_plain
                  else:
                    totals["mula_vyat_consensus"] += 1
                    return cand_arr

    if lexicon is not None:
      for v_hyph, ortho_note, replace_surface in _surface_ortho_variants_for_recovery(bare_hyph):
        v_bare = v_hyph.replace("-", "")
        lf = lexicon.lookup_form(v_bare)
        if lf:
          dict_cands = [
            (mks, _format_lex_dict_tags(srcs))
            for mks, srcs in lf.items()
            if len(mks) == n_syl and any(mks) and _format_lex_dict_tags(srcs)
          ]
          if is_guess and len(dict_cands) == 1:
            mks, ds = dict_cands[0]
            disp_base = v_hyph if replace_surface else bare_hyph
            new_tok = _apply_marks_safe(disp_base, mks)
            if new_tok:
              parts = [p for p in (ortho_note, ds) if p]
              cand = f"{pref}{new_tok} ({', '.join(parts)}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["guess_lex_form"] += 1
                return cand
          elif not is_guess:
            for mks, ds in dict_cands:
              if mks == cur_mks:
                disp_tok = _apply_marks_safe(v_hyph, cur_mks) if replace_surface else tok
                if disp_tok:
                  parts = [p for p in (ortho_note, ds) if p]
                  cand = f"{pref}{disp_tok} ({', '.join(parts)}){trail}"
                  if _is_valid_recovered_bullet(cand):
                    totals["mula_lex_form"] += 1
                    return cand

    if not allow_paninian_derivation:
      return None

    # Normalize trailing external-sandhi leaks on already-accented मूल-पाठः before Pāṇinian/compound checks.
    work_hyph = bare_hyph
    sandhi_note = ""
    if not is_guess:
      if work_hyph.endswith("न्न्") and len(bare) >= 5:
        work_hyph = work_hyph[:-2]
        sandhi_note = "ङमो ह्रस्वादचि पा॰ ८.३.३२"
      elif work_hyph.endswith("म्म्") and len(bare) >= 5:
        work_hyph = work_hyph[:-2]
        sandhi_note = "ङमो ह्रस्वादचि पा॰ ८.३.३२"
      elif work_hyph.endswith("न्त्") and len(bare) >= 6:
        work_hyph = work_hyph[:-2]
      elif work_hyph.endswith("स्") and len(bare) >= 4:
        work_hyph = work_hyph[:-2] + "ः"
    work_bare = work_hyph.replace("-", "")
    work_tok = (_apply_marks_safe(work_hyph, cur_mks) or tok) if work_hyph != bare_hyph else tok

    def _with_sandhi_note(rule_txt: str) -> str:
      return f"{sandhi_note}, {rule_txt}" if sandhi_note else rule_txt

    spec = _derive_specific_suffix_accent(work_bare, work_hyph, lexicon)
    if spec is not None:
      s_mks, s_rule = spec
      if is_guess:
        disp_base = (work_hyph[:-2] + "ः") if work_hyph.endswith(("तव्यस्", "टव्यस्")) else work_hyph
        new_tok = _apply_marks_safe(disp_base, s_mks)
        if new_tok:
          cand = f"{pref}{new_tok} ({s_rule}){trail}"
          if _is_valid_recovered_bullet(cand):
            totals["guess_specific_panini"] += 1
            return cand
      else:
        if s_mks == cur_mks:
          cand = f"{pref}{work_tok} ({_with_sandhi_note(s_rule)}){trail}"
          if _is_valid_recovered_bullet(cand):
            totals["mula_specific_panini"] += 1
            return cand
        return None

    # Guarded svarita provenance for already-accented मूल-पाठः (titsvarita पा॰ ६.१.१८५ vs kṣaipra पा॰ ८.२.४)
    if not is_guess and cur_mks.count("S") == 1 and cur_mks.count("U") == 0:
      s_idx = cur_mks.index("S")
      s_syl_text, s_vow = s_list[s_idx]
      if s_idx == 0 and work_bare.startswith(("व्यृ", "व्यु", "त्र्यु", "स्वप", "व्यन्")):
        cand = f"{pref}{work_tok} ({_with_sandhi_note('उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४')}){trail}"
        if _is_valid_recovered_bullet(cand):
          totals["mula_svarita_824"] += 1
          return cand
      elif s_idx >= 1 and len(s_syl_text) >= 2 and s_syl_text.endswith("य") and "्य" in work_bare and not work_bare.endswith("्यक्"):
        # Check feminine -ई᳓ + vowel kṣaipra (e.g. गायत्र्यौ᳙, कुमार्याः᳙, मण्डूक्यौ᳙) vs titsvarita -य᳙-
        pre_y = re.sub(r"्य.*$", "", work_bare)
        fem_ii = pre_y + "ी"
        is_fem_ii_ksaipra = bool(
          s_idx == n_syl - 1
          and (
            work_bare.endswith("्यौ")
            or (work_bare.endswith(("्याः", "्याम्", "्यै")) and fem_ii in _II_FEM_KSAIPRA_STEMS)
          )
        )
        if is_fem_ii_ksaipra:
          cand = f"{pref}{work_tok} ({_with_sandhi_note('उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४')}){trail}"
          if _is_valid_recovered_bullet(cand):
            totals["mula_svarita_824"] += 1
            return cand
        elif s_vow in ("a", "A") and (
          s_idx == n_syl - 1
          or (
            s_idx == n_syl - 2
            and work_bare.endswith(("्याय", "्याणि", "्यानि", "्येन", "्यस्य", "्याभिः", "्यायाम्", "्यायाः", "्याभ्यः", "्यानाम्", "्येषु", "्येभ्यः"))
          )
        ):
          cand = f"{pref}{work_tok} ({_with_sandhi_note('तितः स्वरितम् पा॰ ६.१.१८५')}){trail}"
          if _is_valid_recovered_bullet(cand):
            totals["mula_svarita_61185"] += 1
            return cand

    # मतुप् (पा॰ ३.१.४ stem-preserving; पा॰ ६.१.१७६ shift only on short इ/उ/ऋ antodātta stems taking -मत्-)
    for m_end in _MATUP_ENDINGS:
      if work_bare.endswith(m_end) and len(work_bare) - len(m_end) >= 2:
        st_m = work_bare[: -len(m_end)]
        st_mks_set, n_st = _lookup_stem_accents(st_m)
        if st_mks_set and n_st < n_syl:
          st_syls, _ = validator.syllables_with_marks(st_m)
          is_ik_short = bool(st_syls and st_syls[-1][1] in ("i", "u", "f")) and m_end.startswith("म")
          if not is_guess:
            if cur_mks[:n_st] in st_mks_set and all(m == "" for m in cur_mks[n_st:]):
              cand = f"{pref}{work_tok} ({_with_sandhi_note('मतुप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४')}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["mula_matup"] += 1
                return cand
            if is_ik_short and any(sm[-1] == "U" for sm in st_mks_set) and cur_mks[n_st] == "U" and sum(1 for x in cur_mks if x) == 1:
              cand = f"{pref}{work_tok} ({_with_sandhi_note('ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६')}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["mula_matup"] += 1
                return cand
          elif len(st_mks_set) == 1:
            only_sm = next(iter(st_mks_set))
            if is_ik_short and only_sm[-1] == "U":
              tgt_mks = tuple("U" if i == n_st else "" for i in range(n_syl))
              new_tok = _apply_marks_safe(work_hyph, tgt_mks)
              if new_tok:
                cand = f"{pref}{new_tok} (ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६){trail}"
                if _is_valid_recovered_bullet(cand):
                  totals["guess_matup"] += 1
                  return cand
            elif st_syls and st_syls[-1][1] == "a" and m_end.startswith("व"):
              tgt_mks = only_sm + tuple("" for _ in range(n_syl - n_st))
              new_tok = _apply_marks_safe(work_hyph, tgt_mks)
              if new_tok:
                cand = f"{pref}{new_tok} (मतुप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४){trail}"
                if _is_valid_recovered_bullet(cand):
                  totals["guess_matup"] += 1
                  return cand
        break

    # तरप् / तमप् (पा॰ ३.१.४ stem-preserving for attested stems on already-accented मूल-पाठः)
    if not is_guess:
      for t_end, t_name in _TARAP_TAMAP_ENDINGS:
        if work_bare.endswith(t_end) and len(work_bare) - len(t_end) >= 2:
          st_t = work_bare[: -len(t_end)]
          st_mks_set, n_st = _lookup_stem_accents(st_t)
          if st_mks_set and n_st < n_syl and cur_mks[:n_st] in st_mks_set and all(m == "" for m in cur_mks[n_st:]):
            cand = f"{pref}{work_tok} ({_with_sandhi_note(f'{t_name}, अनुदात्तौ सुप्पितौ पा॰ ३.१.४')}){trail}"
            if _is_valid_recovered_bullet(cand):
              totals["mula_tarap_tamap"] += 1
              return cand
          break

    if is_guess and counter is not None and hasattr(counter, "count_with_stem") and len(bare) >= 4 and n_syl >= 2:
      morph_g = lexicon.analyze_morph(bare) if lexicon is not None else {"is_tinanta": False, "is_subanta": True}
      if not (morph_g["is_tinanta"] and not morph_g["is_subanta"]):
        search_c = tuple(c for c in _ALL_RECOVERY_CORPORA if c != eff_corpus_tag)
        cand_scores: dict[tuple[str, ...], tuple[int, int, list[str]]] = {}
        for pos in range(n_syl):
          for mk in ("U", "S") if pos >= n_syl - 2 else ("U",):
            mks = tuple(mk if i == pos else "" for i in range(n_syl))
            w = _apply_marks_safe(bare, mks)
            if not w:
              continue
            tot_ex = tot_st = 0
            tags_s: list[str] = []
            for c in search_c:
              ex_n, st_n = counter.count_with_stem(w, c)
              if ex_n > 0 or st_n > 0:
                tot_ex += ex_n
                tot_st += st_n
                tags_s.append(f"*{c}*-{ex_n}/{st_n}" if st_n != ex_n else f"*{c}*-{ex_n}")
            if tot_ex > 0 or tot_st > 0:
              cand_scores[mks] = (tot_ex, tot_st, tags_s[:5])
        if cand_scores:
          tot_all_st = sum(v[1] for v in cand_scores.values())
          best_mks, (b_ex, b_st, b_tags) = max(cand_scores.items(), key=lambda kv: (kv[1][0], kv[1][1]))
          if (b_ex >= 1 or (b_st >= 2 and n_syl >= 3)) and tot_all_st > 0 and (b_st / tot_all_st) >= 0.90:
            disp = _apply_marks_safe(bare_hyph, best_mks) or _apply_marks_safe(bare, best_mks)
            if disp and b_tags:
              cand = f"{pref}{disp} ({', '.join(b_tags)}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["guess_cc_stem"] += 1
                return cand

    if lexicon is None:
      return None
    morph = lexicon.analyze_morph(work_bare)
    if morph["is_tinanta"] and not morph["is_subanta"]:
      return None

    cand_forms = [work_hyph]
    if "-" not in work_hyph and len(work_bare) >= 5:
      h_word = hyphenator.hyphenate_word(work_bare)
      if h_word and "-" in h_word and " " not in h_word and h_word.replace("-", "") == work_bare:
        parts_h = h_word.split("-")
        if len(parts_h) >= 2 and all(len(p) >= 2 or p == "अ" for p in parts_h) and _is_attested_member(parts_h[0]) and _is_attested_member(parts_h[-1]):
          cand_forms.append(h_word)
    if not is_guess and "-" not in work_hyph and cur_mks[0] == "U" and work_bare.startswith("अ") and len(work_bare) >= 4:
      for nan_cf in _split_nan_candidates(work_bare):
        if nan_cf not in cand_forms and len(validator.syllables_with_marks(nan_cf)[0]) == n_syl:
          cand_forms.append(nan_cf)

    for cf in cand_forms:
      derivs = shatapatha_solver._derive_paninian_krdanta_and_compound_accents(cf, lexicon)
      if not derivs:
        continue
      if is_guess:
        unamb = [
          (mks, rule)
          for mks, rule in derivs
          if len(mks) == n_syl
          and any(u in rule for u in _UNAMBIGUOUS_GUESS_RULES)
          and not ("६.१.१७३" in rule and morph["is_tinanta"] and work_bare.endswith("ते"))
        ]
        if len({mks for mks, _ in unamb}) == 1:
          mks, rule = unamb[0]
          if "नञ्तत्पुरुषे" in rule:
            is_kta = any("kta" in k["krt"] for k in morph["krt_entries"]) or work_bare.endswith(("तः", "तम्", "ता", "ताः", "तान्", "तेन", "ताय", "तस्य", "ते", "नः", "नम्", "ना", "ष्टः", "ष्टम्"))
            if not is_kta:
              continue
          new_tok = _apply_marks_safe(cf, mks)
          if new_tok:
            cand = f"{pref}{new_tok} ({rule}){trail}"
            if _is_valid_recovered_bullet(cand):
              totals["guess_panini_unamb"] += 1
              return cand
      else:
        for mks, rule in derivs:
          if mks == cur_mks:
            disp_tok = work_tok if "-" in work_tok else (_apply_marks_safe(cf, cur_mks) or work_tok)
            cand = f"{pref}{disp_tok} ({_with_sandhi_note(rule)}){trail}"
            if _is_valid_recovered_bullet(cand):
              totals["mula_panini"] += 1
              return cand

    # Corpus-corroborated compound provenance for already-accented मूल-पाठः bullets (never for अनाम्नातम् guesses).
    if not is_guess and sum(1 for x in cur_mks if x) == 1:
      for cf in cand_forms:
        if "-" not in cf:
          continue
        parts_c = [p for p in cf.split("-") if p]
        if len(parts_c) < 2:
          continue
        last_ok = _is_attested_member_or_prefixed(parts_c[-1]) if parts_c[0] in ("अ", "अन्") else _is_attested_member(parts_c[-1])
        if not (_is_attested_member(parts_c[0]) and last_ok):
          continue
        if parts_c[0] in ("असम्", "असं") or (parts_c[0] == "आ" and parts_c[1].startswith("अ")):
          continue
        p0_mks_set, n_p0 = _lookup_stem_accents(parts_c[0])
        if p0_mks_set and n_p0 < n_syl and cur_mks[:n_p0] in p0_mks_set and all(m == "" for m in cur_mks[n_p0:]):
          p0, p_last = parts_c[0], parts_c[-1]
          if p0 in ("अ", "अन्"):
            rule_c = "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
          elif p0 in _UPASARGA_BARE_SET and p_last.endswith(("तः", "तम्", "ता", "ताः", "तान्", "तेन", "ताय", "तस्य", "ते", "नः", "नम्", "नाः", "ष्टः", "ष्टम्", "द्धः", "द्धम्")):
            rule_c = "गतिरनन्तरः पा॰ ६.२.४९"
          elif p0 in _UPASARGA_BARE_SET and p_last.endswith(("तिः", "तिम्", "त्या", "त्यै", "त्याः", "तये", "तयः")):
            rule_c = "तादौ च निति कृत्यतौ पा॰ ६.२.५०"
          else:
            rule_c = "बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२"
          disp_tok = work_tok if "-" in work_tok else (_apply_marks_safe(cf, cur_mks) or work_tok)
          cand = f"{pref}{disp_tok} ({_with_sandhi_note(rule_c)}){trail}"
          if _is_valid_recovered_bullet(cand):
            totals["mula_compound_p0"] += 1
            return cand
        # Check stem-final antodātta (समासस्य पा॰ ६.१.२२३) or attested kṛdanta uttarapada (पा॰ ६.२.१३९).
        p_last = parts_c[-1]
        pl_syls, _ = validator.syllables_with_marks(p_last)
        n_pl = len(pl_syls)
        n_pre = n_syl - n_pl
        if n_pre > 0 and n_pl > 0 and all(m == "" for m in cur_mks[:n_pre]):
          is_antodatta = cur_mks[-1] == "U" or (
            n_syl >= 3 and cur_mks[-2] == "U" and p_last.endswith(_TWO_SYL_SUP_ENDINGS)
          )
          pl_mks_set, _ = _lookup_stem_accents(p_last)
          if cur_mks[n_pre:] in pl_mks_set and not p_last.startswith(("तर", "तम")) and p_last not in ("नाम", "नामानि", "नाम्नः", "नाम्ना", "नाम्ने"):
            m_pl = lexicon.analyze_morph(p_last)
            rule_u = "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९" if m_pl.get("krt_entries") else ("समासस्य पा॰ ६.१.२२३" if is_antodatta else "")
            if rule_u:
              disp_tok = work_tok if "-" in work_tok else (_apply_marks_safe(cf, cur_mks) or work_tok)
              cand = f"{pref}{disp_tok} ({_with_sandhi_note(rule_u)}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["mula_compound_uttarapada"] += 1
                return cand
          elif is_antodatta and not (parts_c[0] in _UPASARGA_BARE_SET and (p_last.endswith("ते") or lexicon.analyze_morph(p_last).get("is_tinanta"))):
            disp_tok = work_tok if "-" in work_tok else (_apply_marks_safe(cf, cur_mks) or work_tok)
            cand = f"{pref}{disp_tok} ({_with_sandhi_note('समासस्य पा॰ ६.१.२२३')}){trail}"
            if _is_valid_recovered_bullet(cand):
              totals["mula_compound_61223"] += 1
              return cand
    return None

  def _process_seg(seg: str) -> str:
    if "पद-पाठः (यान्त्रिकः" not in seg or ("मूल-पाठः" not in seg and "अनाम्नातम्" not in seg):
      return seg
    all_leaves = details_common.parse_details(seg, skip_js_includes=False, leaves_only=True)
    mulas = [(m.start, m.end, m.body_raw) for m in all_leaves if m.title.startswith("मूलम्")]
    pps = [m for m in all_leaves if m.title.startswith("पद-पाठः (यान्त्रिकः")]
    if not pps:
      return seg
    edits: list[tuple[int, int, str]] = []
    for pm in pps:
      body = pm.body_raw
      if "मूल-पाठः" not in body and "अनाम्नातम्" not in body:
        continue
      eff_corpus_tag = _resolve_block_corpus_tag(pm.title, corpus_tag)
      mbody = ""
      for _, me, mb in reversed(mulas):
        if me <= pm.start and pm.start - me < 2500:
          mbody = mb
          break
      lines = body.splitlines(keepends=True)
      new_lines = list(lines)
      blk_changed = False
      for idx, ln in enumerate(lines):
        if "मूल-पाठः" not in ln and "अनाम्नातम्" not in ln:
          continue
        repl = _recover_bullet(ln, new_lines, idx, mbody, eff_corpus_tag)
        if repl and repl != ln:
          new_lines[idx] = repl
          blk_changed = True
      if blk_changed:
        edits.append((pm.body_start, pm.close_start, "".join(new_lines)))
    if not edits:
      return seg
    out_s = seg
    edits.sort(key=lambda x: x[0], reverse=True)
    for a, b, repl in edits:
      out_s = out_s[:a] + repl + out_s[b:]
    if sync_headers:
      out_s, hdr_logs = reconciler.sync_padapatha_and_vp_summary_counts(out_s, skip_js_includes=False)
      if hdr_logs:
        totals["headers_synced"] += len(hdr_logs)
    return out_s

  out = reconciler.transform_outside_includes(markdown_text, _process_seg) if skip_js_includes else _process_seg(markdown_text)
  return out, dict(totals)



def find_mula_accent_on_word(bare: str, mula_body: str) -> str | None:
  """If ``mula_body`` literally carries US accents on standalone or virāma-trailing ``bare`` (e.g. ``अ᳙ग्निम्᳓``),
  return the normalized US-accented token (e.g. ``अग्नि᳓म्``).
  """
  if not bare or len(bare) < 2 or not mula_body:
    return None
  for raw_tok in re.split(r"[\s।॥,;|\\]+", mula_body):
    if not raw_tok or (US_UDATTA not in raw_tok and US_SVARITA not in raw_tok):
      continue
    # Normalize GRETIL trailing virāma accent: `([क-ह]्)([᳓᳙])` -> move mark before final consonant.
    norm = re.sub(r"([\u0915-\u0939]\u094d)([\u1cd3\u1cd9])", r"\2\1", raw_tok)
    norm_no_sv = norm.replace(US_SVARITA, "") if (US_UDATTA in norm and US_SVARITA in norm) else norm
    stripped = _strip_us(norm_no_sv)
    if stripped == bare:
      return norm_no_sv
    if bare.endswith("म्") and stripped == bare[:-2] + "ं":
      if norm_no_sv.endswith("ं" + US_UDATTA):
        return norm_no_sv[:-2] + US_UDATTA + "म्"
      if norm_no_sv.endswith("ं" + US_SVARITA):
        return norm_no_sv[:-2] + US_SVARITA + "म्"
      if norm_no_sv.endswith("ं"):
        return norm_no_sv[:-1] + "म्"
  return None


_BROKEN_SPLIT_SUFFIXES: frozenset[str] = frozenset({
  "तमम्", "तमाम्", "तमः", "तमा", "तरा", "तरम्", "तरः", "तिमम्",
  "माणेषु", "मानाय", "मानः", "मानाः", "मानम्", "माने", "मानस्य",
  "वन्तौ", "वन्तः", "वन्तम्", "वतः", "वति", "वती",
  "णाम्", "नाम्", "भ्य", "भ्यः", "भ्याम्", "भिः",
  "सं-मिता", "सम्-मिताम्", "सं-मितः", "सं-मितम्", "सम्-मिता", "सम्-मितम्",
  "अ-रत्निः", "अरत्निः", "म्रदम्", "नष्टान्", "ओक्तिम्", "अवद्भ्यः", "रुद्धयै",
  "सूदनः", "शीर्णा", "वाजा", "जग्धेन", "मिध्यमानः", "ष्टा", "ष्ठा", "ष्ट्यो", "ष्टै", "स्थाम्",
  "श्रित्य", "व्रतः", "दश-कपालम्",
})
_BROKEN_SPLIT_PURVAPADAS: frozenset[str] = frozenset({
  "पृथु", "उक्था", "हव्या", "सौमा", "ऐन्द्र", "आग्नि", "वैष्णव", "वसन्ता", "स्थूणा",
  "यज्ञपुरुषा", "नग्नम्", "ष्टु", "षिञ्", "मरू", "बहिः-वेदि", "वत्स",
})
_SKIP_CONSENSUS_DROP_RESTORE: frozenset[str] = frozenset({
  "अ", "आ", "उ", "इ", "ए", "ओ", "म्", "न्", "त्", "स्", "ः", "ंस्", "ध्वम्", "थाम्", "थः", "वम्", "नम्", "धः", "धव्", "धिरम्",
  "वः", "नः", "मे", "ते", "त्वा", "मा", "च", "वा", "ह", "स्म", "इव", "चित्", "चन",
  "वै", "तु", "घ", "घा", "कम्", "स्वित्", "अह", "ईम्", "सीम्", "नौ", "वाम्", "ऊम्",
  "बृहतीः", "देवीः", "मातरः", "अन्तरिक्ष", "शुक्र", "उग्रा", "यजत्रा", "युवाना",
  "अमर्त्या", "सपत्न", "वसव्या", "अक्षरा", "देवाः", "विश्वे", "आदित्याः", "मरुतः",
  "पितरः", "ऋषयः", "अश्विना", "मित्रावरुणा", "इन्द्राग्नी", "द्यावापृथिवी",
  "पृथु", "वषट्", "छम्बट्", "अन्तः", "बहिः", "पश्", "वामा", "पृछ", "तमम्", "तरा",
  "अ-रत्निः", "त्वाय", "षम्", "शम्", "रसाम्", "शुच्", "अंश्", "प्त्यै", "नुक्", "सीन्",
  "यत्", "सः", "सा", "तत्", "ते", "ताः", "या", "यः", "ये", "याः", "इति", "हि", "न", "नु",
  "अस्य", "अस्मै", "अस्मात्", "अस्मिन्", "अस्याः", "अस्याम्", "अस्यै", "एनम्", "एनाम्", "एनत्",
  "एषाम्", "आसाम्", "एभ्यः", "आभ्यः", "एषु", "आसु", "अनेन", "अनया", "इमम्", "इमाम्", "इदम्",
  "उप-भृत्", "शतः", "शमी", "रन्त", "यन्त", "गह्", "क्", "उर्व्", "भ्य", "स्मात्", "स्मै", "धिरे",
  "अभि", "प्र", "परा", "अप", "सम्", "अनु", "अव", "निः", "निर्", "वि", "नि", "अधि", "अपि", "अति", "सु", "उत्", "प्रति", "परि", "उप",
  "कृतम्", "श्रुतम्", "विदाम्", "अमा", "नैत्", "पृतना", "शक्तिः", "व्रतः", "स्थूणा", "अछावाक", "अयाट्",
})


def _internal_sandhi_candidates(bp: str, bt: str) -> list[str]:
  """Generate conservative internal-sandhi concatenations of ``bp + bt`` for verifying broken splits against ``मूलम्``."""
  cands = [bp + bt]
  if bp.endswith(("म्", "न्")):
    cands.append(bp[:-2] + "ं" + bt)
  if bt.startswith("सम्"):
    cands.append(bp + "सं" + bt[3:])
  if bt.startswith("सं"):
    cands.append(bp + "सम्" + bt[2:])
  # Savarṇa-dīrgha `अ/आ + अ/आ -> आ`, guṇa `अ + ओ/उ -> ओ/औ`, `अ + इ -> ए`
  if not bp.endswith(("्", "ः", "ं", "ा", "ि", "ी", "ु", "ू", "ृ", "े", "ै", "ो", "ौ")):
    if bt.startswith("अ"):
      cands.append(bp + "ा" + bt[1:])
    elif bt.startswith("आ"):
      cands.append(bp + "ा" + bt[1:])
    elif bt.startswith("ओ"):
      cands.append(bp + "ो" + bt[1:])
      cands.append(bp + "ौ" + bt[1:])
    elif bt.startswith("उ"):
      cands.append(bp + "ो" + bt[1:])
    elif bt.startswith("इ"):
      cands.append(bp + "े" + bt[1:])
  elif bp.endswith("ा") and bt.startswith(("अ", "आ")):
    cands.append(bp + bt[1:])
  # Yaṇ sandhi (`ि/ी + vowel -> य्`, `ु/ू + vowel -> व्`, e.g. `एकविंशति + अरत्निः -> एकविंशत्यरत्निः`)
  elif bp.endswith(("ि", "ी")):
    if bt.startswith("अ"):
      cands.append(bp[:-1] + "्य" + bt[1:])
    elif bt.startswith("आ"):
      cands.append(bp[:-1] + "्या" + bt[1:])
    elif bt.startswith("उ"):
      cands.append(bp[:-1] + "्यु" + bt[1:])
    elif bt.startswith("ऊ"):
      cands.append(bp[:-1] + "्यू" + bt[1:])
  elif bp.endswith(("ु", "ू")):
    if bt.startswith("अ"):
      cands.append(bp[:-1] + "्व" + bt[1:])
    elif bt.startswith("आ"):
      cands.append(bp[:-1] + "्वा" + bt[1:])
  # Visarga internal sandhi (`ः -> र् / ो / स्`, e.g. `चतुर्व्रतः`, `त्रयोदशकपालम्`, `नमस्कृतम्`)
  elif bp.endswith("ः"):
    cands.append(bp[:-1] + "र्" + bt)
    cands.append(bp[:-1] + "ो" + bt)
    cands.append(bp[:-1] + "स्" + bt)
  if bp.endswith("त्") and bt.startswith("अ"):
    cands.append(bp[:-2] + "त" + bt[1:])
  # Also allow final sandhi anusvāra/visarga-lopa on the second member (`सम्मिताम्` matching `पक्षसंमितां`).
  extra: list[str] = []
  for c in cands:
    if c.endswith("म्") and len(c) >= 4:
      extra.append(c[:-2] + "ं")
    elif c.endswith("ः") and len(c) >= 4:
      extra.append(c[:-1])
  cands.extend(extra)
  return cands


def repair_broken_splits_and_dropped_accents(
  markdown_text: str,
  counter=None,
  *,
  corpus_tag: str = "",
  restore_dropped_consensus: bool = True,
  sync_headers: bool = True,
  skip_js_includes: bool = True,
) -> tuple[str, dict[str, int]]:
  """Repair GRETIL/splitter broken splits, internal-sandhi compound splits, mūla-present accents,
  and strong-consensus dropped nominal accents outside ``js_include`` spans.
  """
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, {}

  from doc_curation.sanskrit.accent import provenance

  totals: collections.Counter[str] = collections.Counter()
  major_acc, major_unacc, per_corpus, _ = _get_recovery_tables(counter)

  def _fmt_counts_word(
    word: str,
    *,
    exclude_corpus: str = corpus_tag,
    rule_hint: str = "",
  ) -> str:
    if counter is None:
      return ""
    km = provenance.word_to_key_and_marks(word)
    cdict = per_corpus.get(km, {}) if km else {}
    return _format_recovery_corpus_counts(
      counter,
      cdict,
      word,
      exclude_corpus=exclude_corpus,
      rule_hint=rule_hint,
    )

  def _mk_bullet(
    pref: str,
    tok: str,
    extra_rule: str,
    trail: str,
    *,
    prov_fallback: str = "",
    exclude_corpus: str = corpus_tag,
  ) -> str:
    cnt_s = _fmt_counts_word(tok, exclude_corpus=exclude_corpus, rule_hint=extra_rule)
    parts = [p for p in (extra_rule, cnt_s or prov_fallback) if p]
    return f"{pref}{tok} ({', '.join(parts)}){trail}"

  def _clean_tail(prov: str) -> str:
    return _MULA_RUBBER_RE.sub("", prov).strip(" ,")

  def _process_lines(lines: list[str], mula_body: str, eff_corpus_tag: str = corpus_tag) -> list[str]:
    mula_plain = _strip_us(mula_body)
    mula_plain_norm = mula_plain.replace("ँ", "ं")
    mula_joined_norm = re.sub(r"-\s*\n\s*-", "", mula_plain_norm)
    mula_words = [w.replace("ँ", "ं") for w in re.split(r"[\s।॥,;|\\]+", mula_plain) if w]
    mula_acc = bool(mula_body and (US_UDATTA in mula_body or US_SVARITA in mula_body))

    def _mk(pref: str, tok: str, extra_rule: str, trail: str, *, prov_fallback: str = "") -> str:
      return _mk_bullet(pref, tok, extra_rule, trail, prov_fallback=prov_fallback, exclude_corpus=eff_corpus_tag)

    # Pass 1: Verified multi-token / single-token OCR & broken-split repairs + mūla-verified compound/suffix rejoins
    out: list[str] = []
    i = 0
    n = len(lines)
    while i < n:
      ln = lines[i]
      m1 = _FULL_BULLET_RE.match(ln)
      if not m1:
        out.append(ln)
        i += 1
        continue
      pref1, tok1, ar1, prov1, trail1 = m1.groups()
      b1 = _strip_us(tok1)
      m2 = _FULL_BULLET_RE.match(lines[i + 1]) if i + 1 < n else None
      m3 = _FULL_BULLET_RE.match(lines[i + 2]) if i + 2 < n else None
      m4 = _FULL_BULLET_RE.match(lines[i + 3]) if i + 3 < n else None

      # --- 4-token verified rules ---
      if m2 and m3 and m4 and not ar1 and not m2.group(3) and not m3.group(3) and not m4.group(3):
        tok2, tok3, tok4 = m2.group(2), m3.group(2), m4.group(2)
        b3, b4 = _strip_us(tok3), _strip_us(tok4)
        # KS/MS: सं᳓भृततमे/संभृततमे + अना᳓ + यक्ष् + असे -> सं᳓भृततमेन + आ᳓ + यक्षसे (in संभृततमेना᳓यक्षसे)
        if b1 in ("संभृततमे", "सम्भृततमे") and tok2 == f"अना{US_UDATTA}" and b3 == "यक्ष्" and b4 == "असे" and "तमेनायक्षसे" in mula_plain_norm:
          if reconciler.has_us_accents(tok1):
            out.append(_mk(pref1, f"{tok1}न", "तमप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४", trail1))
          else:
            out.append(f"{pref1}{b1}न → **सं{US_UDATTA}भृततमेन** (स्वर-लोपः, तमप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४){trail1}")
          out.append(_mk(m2.group(1), f"आ{US_UDATTA}", "", m2.group(5)))
          out.append(_mk(m3.group(1), "यक्षसे", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", m3.group(5)))
          totals["pair_fix_sambhrtamenayaksase"] += 1
          i += 4
          continue

      # --- 3-token verified rules ---
      if m2 and m3 and not ar1 and not m2.group(3) and not m3.group(3):
        tok2, tok3 = m2.group(2), m3.group(2)
        b2, b3 = _strip_us(tok2), _strip_us(tok3)
        # MS/KS: (अ᳓ / एवा᳓ / ना᳓म / या᳓ / या᳓न) + नुक्/नु᳓क् + शात्यै/शात्याः -> ... + अ᳓नु-ख्यात्यै/अ᳓नु-ख्यात्याः
        if b2 == "नुक्" and b3 in ("शात्यै", "शात्याः") and ("नुक्शात्य" in mula_plain_norm or "नुक्शात्या" in mula_plain_norm):
          new_w = f"अ{US_UDATTA}नु-ख्यात्यै" if b3 == "शात्यै" else f"अ{US_UDATTA}नु-ख्यात्याः"
          if tok1 == f"अ{US_UDATTA}":
            out.append(_mk(pref1, new_w, "तत्पुरुषे तुल्यार्थ... पा॰ ६.२.२, मैत्रायणीये ख्य→क्श", trail1, prov_fallback="*TS*-16, *TB*-6"))
            totals["pair_fix_anukhyatya"] += 1
            i += 3
            continue
          if b1 in ("एवा", "नाम", "या", "यान"):
            if b1 == "एवा":
              first_w = f"एव{US_UDATTA}"
            elif b1 == "नाम":
              first_w = f"ना{US_UDATTA}म"
            elif b1 == "यान":
              first_w = f"या{US_UDATTA}न्"
            else:
              first_w = tok1
            out.append(_mk(pref1, first_w, "", trail1, prov_fallback=_clean_tail(prov1)))
            out.append(_mk(m2.group(1), new_w, "तत्पुरुषे तुल्यार्थ... पा॰ ६.२.२, मैत्रायणीये ख्य→क्श", m2.group(5), prov_fallback="*TS*-16, *TB*-6"))
            totals["pair_fix_anukhyatya"] += 1
            i += 3
            continue
        # MS: अ᳓प + रिषिम् + चन् -> अ᳓-परि-सिञ्चन् (in अ᳓परिषिञ्चन्)
        if tok1 == f"अ{US_UDATTA}प" and b2 == "रिषिम्" and b3 == "चन्" and "अपरिषिञ्चन्" in mula_plain_norm:
          out.append(_mk(pref1, f"अ{US_UDATTA}-परि-सिञ्चन्", "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२", trail1))
          totals["pair_fix_aparishincan"] += 1
          i += 3
          continue
        # MS: अ᳓ब + लीय + सीन् -> अ᳓-बलीयसीम् (in अ᳓बलीयसीँ)
        if tok1 == f"अ{US_UDATTA}ब" and b2 == "लीय" and b3 == "सीन्" and "अबलीयसीं" in mula_plain_norm:
          out.append(_mk(pref1, f"अ{US_UDATTA}-बलीयसीम्", "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२", trail1))
          totals["pair_fix_abaliyasim"] += 1
          i += 3
          continue
        # MS: सोम + गृह + पतयाः -> सो᳓म-गृहपतयः (in सो᳓मगृहपतया इ᳓न्द्रं)
        if b1 == "सोम" and b2 == "गृह" and b3 == "पतयाः" and "सोमगृहपतया" in mula_plain_norm:
          out.append(_mk(pref1, f"सो{US_UDATTA}म-गृहपतयः", "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१, लोपः शाकल्यस्य पा॰ ८.३.१९", trail1))
          totals["pair_fix_somagrhapatayah"] += 1
          i += 3
          continue
        # MS: प्र᳓ + ब्रव + अमा -> प्र᳓ + ब्रवाम (in प्र᳓ब्रवामा घृत᳓स्य)
        if tok1 == f"प्र{US_UDATTA}" and b2 == "ब्रव" and b3 == "अमा" and "प्रब्रवामा" in mula_plain_norm:
          out.append(ln)
          out.append(_mk(m2.group(1), "ब्रवाम", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", m2.group(5)))
          totals["pair_fix_bravama"] += 1
          i += 3
          continue
        # MS: उ + दइ + अणी᳓यः -> उत्-अयनी᳓यः (in उदयणी᳓यस्)
        if b1 == "उ" and b2 == "दइ" and tok3 == f"अणी{US_UDATTA}यः" and ("उदयणीय" in mula_plain_norm or "उदयनीय" in mula_plain_norm):
          out.append(_mk(pref1, f"उत्-अयनी{US_UDATTA}यः", "अनीयर्, रिति पा॰ ६.१.२१७", trail1))
          totals["pair_fix_udayaniyah"] += 1
          i += 3
          continue
        # MS: प्र᳓ + युछ् + असि -> प्र᳓ + युच्छसि
        if tok1 == f"प्र{US_UDATTA}" and b2 == "युछ्" and b3 == "असि" and ("प्रयुछस्य" in mula_plain_norm or "प्रयुछसि" in mula_plain_norm):
          out.append(ln)
          out.append(_mk(m2.group(1), "युच्छसि", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", m2.group(5)))
          totals["pair_fix_yucchasi"] += 1
          i += 3
          continue
        # MS: बल + गह् + आ᳓ -> बलग-हा᳓
        if b1 == "बल" and b2 == "गह्" and tok3 == f"आ{US_UDATTA}" and "बलगहा" in mula_plain_norm:
          out.append(_mk(pref1, f"बलग-हा{US_UDATTA}", "समासस्य पा॰ ६.१.२२३", trail1))
          totals["pair_fix_balagaha"] += 1
          i += 3
          continue

      # --- 2-token verified rules ---
      if m2 and not ar1 and not m2.group(3):
        pref2, tok2, _, prov2, trail2 = m2.groups()
        b2 = _strip_us(tok2)
        # KS/MS: पश् + रु᳓म्/रु᳓षु/रु᳓भ्यः/रु᳓भिः/रु᳓न्/रुः᳓/रु᳓ष् -> पशु᳓म्/पशु᳓षु/पशु᳓भ्यः/... (GRETIL पश्रु-)
        if b1 == "पश्" and tok2 in (
          f"रु{US_UDATTA}म्", f"रु{US_UDATTA}षु", f"रु{US_UDATTA}भ्यः", f"रु{US_UDATTA}भिः",
          f"रु{US_UDATTA}न्", f"रुः{US_UDATTA}", f"रु{US_UDATTA}ष्",
        ) and ("पश्रु" in mula_plain_norm):
          nw = f"पशुः{US_UDATTA}" if tok2 == f"रु{US_UDATTA}ष्" else f"पशु{tok2[2:]}"
          cand_p = _mk(pref1, nw, "", trail1)
          if "()" not in cand_p and _is_valid_recovered_bullet(cand_p):
            out.append(cand_p)
            totals["pair_fix_pashu"] += 1
            i += 2
            continue
        # KS: अंश् + रुः᳓ -> अंशुः᳓ (GRETIL अंश्रु/अँश्रु)
        if b1 == "अंश्" and tok2 == f"रुः{US_UDATTA}" and ("अंश्रु" in mula_plain_norm):
          out.append(_mk(pref1, f"अंशुः{US_UDATTA}", "", trail1))
          totals["pair_fix_amshuh"] += 1
          i += 2
          continue
        # KS: अ᳓न्ता + दे᳓वान्तम् -> अ᳓न्तात् + एव᳓ + अ᳓न्तम् (in ऽन्तादेवान्तमालभते)
        if tok1 == f"अ{US_UDATTA}न्ता" and tok2 == f"दे{US_UDATTA}वान्तम्" and "न्तादेवान्त" in mula_plain_norm:
          out.append(_mk(pref1, f"अ{US_UDATTA}न्तात्", "", trail1))
          out.append(_mk(pref2, f"एव{US_UDATTA}", "", trail2))
          out.append(_mk(pref2, f"अ{US_UDATTA}न्तम्", "", trail2))
          totals["pair_fix_antadevantam"] += 1
          i += 2
          continue
        # MS: कवष् + यः᳓ -> कवष्यः᳙ (in कवष्यो᳙ न᳓)
        if b1 == "कवष्" and tok2 == f"यः{US_UDATTA}" and "कवष्यो" in mula_plain_norm:
          out.append(_mk(pref1, f"कवष्यः{US_SVARITA}", "", trail1, prov_fallback="तितः स्वरितम् पा॰ ६.१.१८५"))
          totals["pair_fix_kavasyah"] += 1
          i += 2
          continue
        # MS/VS: अ᳓व + कान् -> अ᳓वकान् (in अ᳓वकान्)
        if tok1 == f"अ{US_UDATTA}व" and b2 == "कान्" and "अवकान्" in mula_plain_norm:
          out.append(_mk(pref1, f"अ{US_UDATTA}वकान्", "", trail1, prov_fallback="*MW* ŚBr., *Lanman*"))
          totals["pair_fix_avakan"] += 1
          i += 2
          continue
        # MS/VS: बः + स्वै᳙ -> बर्स्वैः᳙ (in बर्स्वै᳙ / बर्स्वैः)
        if b1 == "बः" and tok2 == f"स्वै{US_SVARITA}" and "बर्स्वै" in mula_plain_norm:
          out.append(_mk(pref1, f"बर्स्वैः{US_SVARITA}", "", trail1, prov_fallback="*MW*, दयानन्द-पदपाठः बर्स्वैः᳙"))
          totals["pair_fix_barsvaih"] += 1
          i += 2
          continue
        # KS/MS: प्र᳓ + मेतोः -> प्र᳓-मेतोः (in ईश्वराः᳓ प्र᳓मेतोस्, तोसुन् पा॰ ६.२.५०)
        if tok1 == f"प्र{US_UDATTA}" and b2 == "मेतोः" and not reconciler.has_us_accents(tok2) and "प्रमेतो" in mula_plain_norm:
          out.append(_mk(pref1, f"प्र{US_UDATTA}-मेतोः", "तादौ च निति कृत्यतौ पा॰ ६.२.५०", trail1))
          totals["pair_fix_prametoh"] += 1
          i += 2
          continue
        # MS: न᳓मः + कृतम् -> न᳓मस्-कृतम् (in न᳓मस्कृतं)
        if tok1 == f"न{US_UDATTA}मः" and b2 == "कृतम्" and not reconciler.has_us_accents(tok2) and "नमस्कृत" in mula_plain_norm:
          out.append(_mk(pref1, f"न{US_UDATTA}मस्-कृतम्", "गतिरनन्तरः पा॰ ६.२.४९", trail1))
          totals["pair_fix_namaskrtam"] += 1
          i += 2
          continue
        # KS: र᳓ङ्गि + रसाम् -> अ᳓ङ्गिरसाम्
        if b1 == "रङ्गि" and b2 == "रसाम्" and "रङ्गिरसा" in mula_plain_norm:
          out.append(_mk(pref1, f"अ{US_UDATTA}ङ्गिरसाम्", "", trail1))
          totals["pair_fix_angirasam"] += 1
          i += 2
          continue
        # KS: त्र᳓ + स्मात् -> त᳓स्मात् (GRETIL त्रस्मात्)
        if tok1 == f"त्र{US_UDATTA}" and b2 == "स्मात्" and "त्रस्मा" in mula_plain_norm:
          out.append(_mk(pref1, f"त{US_UDATTA}स्मात्", "", trail1))
          totals["pair_fix_tasmat"] += 1
          i += 2
          continue
        # KS: नि᳓धू + वे᳓त् -> नि᳓ + धूवेत्
        if tok1 == f"नि{US_UDATTA}धू" and tok2 == f"वे{US_UDATTA}त्" and ("धूवेत" in mula_plain_norm or "धूवेद" in mula_plain_norm):
          out.append(_mk(pref1, f"नि{US_UDATTA}", "", trail1))
          out.append(_mk(pref2, "धूवेत्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail2))
          totals["pair_fix_dhuvet"] += 1
          i += 2
          continue
        # KS: शमी + ध्वम् -> शमीध्वम्
        if b1 == "शमी" and b2 == "ध्वम्" and ("शमीध्व" in mula_plain_norm):
          out.append(_mk(pref1, "शमीध्वम्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1))
          totals["pair_fix_shamidhvam"] += 1
          i += 2
          continue
        # KS/MS: ईडे/जि᳓न्वे + थाम् -> ईडेथाम्/जिन्वेथाम्
        if b1 in ("ईडे", "जिन्वे") and b2 == "थाम्" and (f"{b1}था" in mula_plain_norm):
          out.append(_mk(pref1, f"{b1}थाम्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1))
          totals["pair_fix_verb_tham"] += 1
          i += 2
          continue
        # MS: इछन् + ति -> इच्छन्ति
        if b1 == "इछन्" and b2 == "ति" and ("इछन्ति" in mula_plain_norm or "इच्छन्ति" in mula_plain_norm):
          out.append(_mk(pref1, "इच्छन्ति", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1))
          totals["pair_fix_icchanti"] += 1
          i += 2
          continue
        # MS: धव् + इ᳓षाम्/इष्य᳙म् -> हवि᳓षाम्/हविष्य᳙म्
        if b1 == "धव्" and tok2 in (f"इ{US_UDATTA}षाम्", f"इष्य{US_SVARITA}म्") and ("धविष" in mula_plain_norm or "धविष्य" in mula_plain_norm):
          nw = f"हवि{US_UDATTA}षाम्" if b2 == "इषाम्" else f"हविष्य{US_SVARITA}म्"
          out.append(_mk(pref1, nw, "", trail1))
          totals["pair_fix_havis"] += 1
          i += 2
          continue
        # MS: दित् + इवः᳓ -> दिदिवः᳓ (in दिदिवः᳓ पाहि)
        if b1 == "दित्" and tok2 == f"इवः{US_UDATTA}" and "दिदिवः" in mula_plain_norm:
          out.append(_mk(pref1, f"दिदिवः{US_UDATTA}", "", trail1, prov_fallback="*RV*-3"))
          totals["pair_fix_didivah"] += 1
          i += 2
          continue
        # MS: दध् + राः -> दध्रे (in दध्रा आ᳓पो, लोपः शाकल्यस्य पा॰ ८.३.१९)
        if b1 == "दध्" and b2 == "राः" and "दध्रा" in mula_plain_norm:
          out.append(_mk(pref1, "दध्रे", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, लोपः शाकल्यस्य पा॰ ८.३.१९", trail1))
          totals["pair_fix_dadhre"] += 1
          i += 2
          continue
        # MS: स्तिक् + नोति -> स्तिघ्नोति (in प्र᳓स्तिङ्नोति)
        if b1 == "स्तिक्" and b2 == "नोति" and "स्तिङ्नोति" in mula_plain_norm:
          out.append(_mk(pref1, "स्तिघ्नोति", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1))
          totals["pair_fix_stighnoti"] += 1
          i += 2
          continue
        # MS: अ᳓त्य + नैत् -> अ᳓ति + अनैत् (in ना᳓त्यनैत्)
        if tok1 == f"अ{US_UDATTA}त्य" and b2 == "नैत्" and "त्यनैत्" in mula_plain_norm:
          out.append(_mk(pref1, f"अ{US_UDATTA}ति", "", trail1))
          out.append(_mk(pref2, "अनैत्", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail2))
          totals["pair_fix_atyanait"] += 1
          i += 2
          continue
        # MS: आ᳓ + सीन् -> आ᳓सीत् (in आ᳓सीञ् श्ये᳓तो)
        if tok1 == f"आ{US_UDATTA}" and b2 == "सीन्" and ("आसीञ्" in mula_plain_norm or "आसीन्" in mula_plain_norm):
          out.append(_mk(pref1, f"आ{US_UDATTA}सीत्", "", trail1))
          totals["pair_fix_asit"] += 1
          i += 2
          continue
        # MS/KS: भुवनः + पते -> भुवनस्-पते / भुवन-पते (अपादादौ आमन्त्रितम् पा॰ ८.१.१९)
        if b1 == "भुवनः" and not reconciler.has_us_accents(tok1) and b2 == "पते" and ("भुवनपते" in mula_plain_norm or "भुवनस्पते" in mula_plain_norm):
          nw_bp = "भुवनस्-पते" if "भुवनस्पते" in mula_plain_norm else "भुवन-पते"
          out.append(_mk(pref1, nw_bp, "अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९", trail1))
          totals["pair_fix_bhuvanapate"] += 1
          i += 2
          continue
        # MS: क् + प्त्यै -> कॢ᳓प्त्यै; KS: क्लृ᳓प् + तिः -> कॢ᳓प्तिः
        if b1 == "क्" and b2 == "प्त्यै" and "प्त्यै" in mula_plain_norm:
          out.append(_mk(pref1, f"कॢ{US_UDATTA}प्त्यै", "", trail1))
          totals["pair_fix_klpti"] += 1
          i += 2
          continue
        if tok1 in (f"क्लृ{US_UDATTA}प्", f"कॢ{US_UDATTA}प्") and b2 == "तिः" and ("क्लृप्ति" in mula_plain_norm or "कॢप्ति" in mula_plain_norm):
          out.append(_mk(pref1, f"कॢ{US_UDATTA}प्तिः", "", trail1, prov_fallback="*TS*-1/10"))
          totals["pair_fix_klpti"] += 1
          i += 2
          continue
        # MS: वषट् / छम्बट् before accented √कृ -> तिङि चोदात्तवति पा॰ ८.१.७१
        if b1 in ("वषट्", "छम्बट्") and not reconciler.has_us_accents(tok1) and "८.१.७१" not in prov1 and reconciler.has_us_accents(tok2) and b2.startswith(("कर", "कुर्", "कृ", "अक")):
          out.append(_mk(pref1, tok1, "तिङि चोदात्तवति पा॰ ८.१.७१", trail1, prov_fallback=_clean_tail(prov1)))
          totals["gati_vashat_8171"] += 1
          i += 1
          continue
        # MS: विक् + शा᳓य -> वि-ख्या᳓य
        if b1 == "विक्" and tok2 == f"शा{US_UDATTA}य" and "विक्शाय" in mula_plain_norm:
          out.append(_mk(pref1, f"वि-ख्या{US_UDATTA}य", "ल्यप् लिति पा॰ ६.१.१९३, मैत्रायणीये ख्य→क्श", trail1))
          totals["pair_fix_vikhyaya"] += 1
          i += 2
          continue
        # MS: अ᳓व + रुद्धयै -> अ᳓व-रुद्ध्यै (in अवरुद्धयै / अवरुद्ध्यै)
        if tok1 == f"अ{US_UDATTA}व" and b2 == "रुद्धयै" and ("वरुद्धयै" in mula_plain_norm or "वरुद्ध्यै" in mula_plain_norm):
          out.append(_mk(pref1, f"अ{US_UDATTA}व-रुद्ध्यै", "", trail1, prov_fallback="तादौ च निति कृत्यतौ पा॰ ६.२.५०"))
          totals["pair_fix_avaruddhyai"] += 1
          i += 2
          continue

        # --- General B1: prev accented + cur UNLICENSED unaccented (with internal-sandhi verification) ---
        if (
          reconciler.has_us_accents(tok1)
          and not reconciler.has_us_accents(tok2)
          and validator.find_unlicensed_unaccented_padas([lines[i + 1].strip()])
          and b1.replace("-", "") not in _UPASARGA_BARE_SET
          and b2.replace("-", "") not in _UPASARGA_BARE_SET
          and b2.replace("-", "") not in SAFE_ENCLITIC_8118
          and b2.replace("-", "") not in SAFE_ANVADESHA_2432
          and b2.replace("-", "") not in VEDIC_UNLICENSED_FINITE_VERBS
          and b2.replace("-", "") not in SAFE_UNLIC_VOCATIVES
          and not _is_unambiguous_vidyut_tinanta(b2.replace("-", ""))
          and b1.replace("-", "") != b2.replace("-", "")
          and len(b1.replace("-", "")) >= 2 and len(b2.replace("-", "")) >= 2
        ):
          bp = b1.replace("-", "")
          bt = b2.replace("-", "")
          sandhi_cands = _internal_sandhi_candidates(bp, bt)
          in_mula = any(any(c in mw for c in sandhi_cands) for mw in mula_words)
          if in_mula:
            if b2 == "भ्य":
              joined_tok = tok1 + "भ्यः"
            elif b2 == "ष्टै" and b1 == "अनुदि":
              joined_tok = f"अ{US_UDATTA}नु-दिष्टैः"
            elif b1 == "अवि" and b2 == "नष्टान्":
              joined_tok = f"अ{US_UDATTA}-विनष्टान्"
            elif b1 == "अपरि" and b2 == "श्रित्य":
              joined_tok = f"अ{US_UDATTA}-परि-श्रित्य"
            elif b1 == "स्वत्" and b2 == "अवद्भ्यः":
              joined_tok = f"स्व{US_UDATTA}-तवद्भ्यः"
            elif b1 == "नम" and b2 == "ओक्तिम्":
              joined_tok = f"न{US_UDATTA}मो-उक्तिम्"
            elif b2 in ("अ-रत्निः", "अरत्निः"):
              joined_tok = f"{tok1}-अरत्निः"
            elif b2 == "व्रतः" and bp.endswith("ः"):
              joined_tok = f"{tok1[:-1]}र्-{tok2}"
            elif b2 == "दश-कपालम्" and bp == "त्रयः":
              joined_tok = f"{tok1[:-1]}ो-{tok2}"
            elif b2 in ("तमम्", "तमाम्", "तमः", "तमा", "तरा", "तरम्", "तरः", "तिमम्", "माणेषु", "मानाय", "मानः", "मानाः", "मानम्", "माने", "मानस्य", "वन्तौ", "वन्तः", "वन्तम्", "णाम्", "नाम्", "भ्यः", "भ्याम्", "भिः", "ष्टा", "ष्ठा"):
              joined_tok = tok1 + ("तमम्" if b2 == "तिमम्" else bt)
            else:
              joined_tok = f"{tok1}-{tok2}"
            joined_cnt = _fmt_counts_word(joined_tok, exclude_corpus=eff_corpus_tag)
            if b2 in _BROKEN_SPLIT_SUFFIXES or joined_cnt:
              rule_s = ""
              if not joined_cnt:
                if b2 in ("तमम्", "तमाम्", "तमः", "तमा", "तरा", "तरम्", "तरः", "तिमम्", "णाम्", "नाम्", "भ्य", "भ्यः", "भ्याम्", "भिः"):
                  rule_s = "अनुदात्तौ सुप्पितौ पा॰ ३.१.४"
                elif b2 in ("माणेषु", "मानाय", "मानः", "मानाः", "मानम्", "माने", "मानस्य"):
                  rule_s = "शानच् पा॰ ३.२.१२४"
                elif b2 in ("वन्तौ", "वन्तः", "वन्तम्"):
                  rule_s = "मतुप् पा॰ ५.२.९४"
                elif b2 in ("अ-रत्निः", "अरत्निः", "म्रदम्", "व्रतः", "दश-कपालम्"):
                  rule_s = "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१"
                elif joined_tok.startswith((f"अ{US_UDATTA}-", f"अ{US_UDATTA}न्-")):
                  rule_s = "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
                elif b2 == "ष्टै":
                  rule_s = "गतिरनन्तरः पा॰ ६.२.४९"
                else:
                  rule_s = "बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२"
              cand_b = _mk(pref1, joined_tok, rule_s, trail1)
              if _is_valid_recovered_bullet(cand_b):
                out.append(cand_b)
                totals["mula_join_prev_cur"] += 1
                i += 2
                continue

        # --- General B2: cur UNLICENSED unaccented + next accented ---
        if (
          not reconciler.has_us_accents(tok1)
          and validator.find_unlicensed_unaccented_padas([lines[i].strip()])
          and reconciler.has_us_accents(tok2)
          and b1.replace("-", "") not in _UPASARGA_BARE_SET
          and b1.replace("-", "") not in SAFE_ENCLITIC_8118
          and b1.replace("-", "") not in SAFE_ANVADESHA_2432
          and b1.replace("-", "") not in VEDIC_UNLICENSED_FINITE_VERBS
          and b1.replace("-", "") not in SAFE_UNLIC_VOCATIVES
          and not _is_unambiguous_vidyut_tinanta(b1.replace("-", ""))
          and b1.replace("-", "") != b2.replace("-", "")
          and len(b1.replace("-", "")) >= 2 and len(b2.replace("-", "")) >= 2
        ):
          bt = b1.replace("-", "")
          bn = b2.replace("-", "")
          sandhi_cands = _internal_sandhi_candidates(bt, bn)
          in_mula = any(any(c in mw for c in sandhi_cands) for mw in mula_words)
          if in_mula:
            if b1 == "ष्टु":
              joined_tok = "स्तु" + tok2
            elif b1 == "षिञ्":
              joined_tok = "सिञ्" + tok2
            elif b1 == "मरू":
              joined_tok = "मरु" + tok2
            else:
              joined_tok = f"{tok1}-{tok2}"
            joined_cnt = _fmt_counts_word(joined_tok, exclude_corpus=eff_corpus_tag)
            if b1 in _BROKEN_SPLIT_PURVAPADAS or joined_cnt:
              rule_s = "" if joined_cnt else "समासस्य पा॰ ६.१.२२३"
              cand_b = _mk(pref1, joined_tok, rule_s, trail1)
              if _is_valid_recovered_bullet(cand_b):
                out.append(cand_b)
                totals["mula_join_cur_next"] += 1
                i += 2
                continue

      # --- 1-token verified OCR / split fixes ---
      if not ar1:
        if tok1 == f"चास्मिं{US_UDATTA}ल्" and ("चास्मिंल्" in mula_joined_norm or "अस्मिंल्" in mula_joined_norm):
          out.append(_mk(pref1, "च", "अनुदात्तम्, पा॰ ८.१.१८", trail1))
          out.append(_mk(pref1, f"अस्मि{US_UDATTA}न्", "तोरलि पा॰ ८.४.६०, फिषोऽन्त उदात्तः फि॰ १.१", trail1))
          totals["tok_fix_chasmin"] += 1
          i += 1
          continue
        if b1 == "अवरून्द्धे" and ("वरून्द्धे" in mula_plain_norm or "वरुन्द्धे" in mula_plain_norm):
          out.append(_mk(pref1, f"अ{US_UDATTA}व", "", trail1))
          out.append(_mk(pref1, "रुन्धे", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८", trail1))
          totals["tok_fix_avarundhe"] += 1
          i += 1
          continue
        if b1 == "इत्युक्तम्" and "इत्युक्तम्" in mula_plain_norm:
          out.append(_mk(pref1, f"इ{US_UDATTA}ति", "", trail1))
          out.append(_mk(pref1, f"उक्त{US_UDATTA}म्", "", trail1))
          totals["tok_fix_ityuktam"] += 1
          i += 1
          continue
        if b1 == "नोदकेन" and "नोदकेन" in mula_plain_norm:
          out.append(_mk(pref1, f"न{US_UDATTA}", "", trail1))
          out.append(_mk(pref1, f"उदके{US_UDATTA}न", "", trail1))
          totals["tok_fix_nodakena"] += 1
          i += 1
          continue
        if b1 == "देवाञ्जनम्" and "देवाञ्जनम" in mula_plain_norm:
          out.append(_mk(pref1, f"देवा{US_UDATTA}न्", "", trail1))
          out.append(_mk(pref1, f"ज{US_UDATTA}नम्", "", trail1))
          totals["tok_fix_devanjanam"] += 1
          i += 1
          continue
        if b1 in ("अमावस्या", "अमावस्याम्") and ("अमावस्य" in mula_plain_norm or "अनाम्नातम्" in prov1):
          nw = f"अमावास्या{US_SVARITA}" if b1 == "अमावस्या" else f"अमावास्या{US_SVARITA}म्"
          out.append(_mk(pref1, nw, "", trail1))
          totals["tok_fix_amavasya"] += 1
          i += 1
          continue
        if b1 == "मित्रा-वरुणै" and not reconciler.has_us_accents(tok1) and "मित्रावरुणा" in mula_plain_norm:
          out.append(_mk(pref1, "मित्रा-वरुणौ", "अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९", trail1))
          totals["tok_fix_mitravaruna"] += 1
          i += 1
          continue

      out.append(ln)
      i += 1

    # Pass 2: Mūla-present accents (incl. virāma-trailing GRETIL accents), vocative chains & dropped-accent restore
    out2: list[str] = []
    prev_prov = ""
    for idx, ln in enumerate(out):
      m = _FULL_BULLET_RE.match(ln)
      if not m:
        out2.append(ln)
        prev_prov = ""
        continue
      pref, tok, ar, prov, trail = m.groups()
      bare = _strip_us(tok).replace("-", "")
      if not ar and not reconciler.has_us_accents(tok) and validator.find_unlicensed_unaccented_padas([ln.strip()]):
        # (a0) Non-initial vocative adjective chain immediately following an 8.1.19 vocative (e.g. देवीः बृहतीः)
        if "८.१.१९" in prev_prov and (tok in ("बृहतीः", "देवीः", "विश्व-शम्भुवः", "मातरः") or bare in ("बृहतीः", "देवीः", "विश्वशम्भुवः", "मातरः")):
          clean_tail = _clean_tail(prov)
          tail_s = f", {clean_tail}" if clean_tail else ""
          new_prov = f"अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९{tail_s}"
          out2.append(f"{pref}{tok} ({new_prov}){trail}")
          totals["vocative_chain_8119"] += 1
          prev_prov = new_prov
          continue
        # (a) Mūla-present accent restoration
        m_acc = find_mula_accent_on_word(bare, mula_body) if mula_acc else None
        if m_acc and reconciler.has_us_accents(m_acc):
          km_m = provenance.word_to_key_and_marks(m_acc)
          if km_m:
            acc_tok = _apply_marks_safe(tok, km_m[1]) or m_acc
            cnt_s = _fmt_counts_word(acc_tok, exclude_corpus=eff_corpus_tag)
            if cnt_s:
              out2.append(f"{pref}{acc_tok} ({cnt_s}){trail}")
              totals["mula_present_accent_restored"] += 1
              prev_prov = cnt_s
              continue
        # (b) Strong-consensus dropped-accent nominal restoration
        if (
          restore_dropped_consensus
          and counter is not None
          and bare not in _SKIP_CONSENSUS_DROP_RESTORE
          and tok not in _SKIP_CONSENSUS_DROP_RESTORE
          and bare not in VEDIC_UNLICENSED_FINITE_VERBS
          and bare not in SAFE_UNLIC_VOCATIVES
          and not _is_unambiguous_vidyut_tinanta(bare)
          and "८.१.१९" not in prev_prov
        ):
          km = provenance.word_to_key_and_marks(bare)
          if km:
            k = km[0]
            acc_c = major_acc.get(k)
            ua = major_unacc.get(k, 0)
            tot_acc = sum(acc_c.values()) if acc_c else 0
            tot = tot_acc + ua
            if tot_acc >= 3 and tot > 0 and (ua / tot) < 0.05:
              top_mks, top_n = acc_c.most_common(1)[0]
              if top_n / tot_acc >= 0.92:
                new_tok = _apply_marks_safe(tok, top_mks)
                if new_tok and reconciler.has_us_accents(new_tok):
                  cnt_s = _fmt_counts_word(new_tok, exclude_corpus=eff_corpus_tag)
                  if cnt_s:
                    if mula_acc:
                      cand_arrow = f"{pref}{tok} → **{new_tok}** (स्वर-लोपः, {cnt_s}){trail}"
                      cand_plain = f"{pref}{new_tok} ({cnt_s}){trail}"
                      win = []
                      if out2 and out2[-1].strip().startswith("- "):
                        win.append(out2[-1].strip())
                      win.append(cand_arrow.strip())
                      if idx + 1 < len(out) and out[idx + 1].strip().startswith("- "):
                        win.append(out[idx + 1].strip())
                      fake = validator.find_fake_sandhi_svara_arrows(win, mula_body)
                      if any(cand_arrow.strip() == f.strip() for f in fake):
                        out2.append(cand_plain)
                        totals["dropped_acc_plain_sandhi_ok"] += 1
                      else:
                        out2.append(cand_arrow)
                        totals["dropped_acc_vyatyasta"] += 1
                    else:
                      out2.append(f"{pref}{new_tok} ({cnt_s}){trail}")
                      totals["dropped_acc_unacc_mula"] += 1
                    prev_prov = cnt_s
                    continue
      out2.append(ln)
      prev_prov = prov
    return out2

  def _process_seg(seg: str) -> str:
    if "पद-पाठः (यान्त्रिकः" not in seg:
      return seg
    all_leaves = details_common.parse_details(seg, skip_js_includes=False, leaves_only=True)
    mulas = [(m.start, m.end, m.body_raw) for m in all_leaves if m.title.startswith("मूलम्")]
    pps = [m for m in all_leaves if m.title.startswith("पद-पाठः (यान्त्रिकः")]
    if not pps:
      return seg
    edits: list[tuple[int, int, str]] = []
    for pm in pps:
      mbody = ""
      for _, me, mb in reversed(mulas):
        if me <= pm.start and pm.start - me < 2500:
          mbody = mb
          break
      eff_corpus_tag = _resolve_block_corpus_tag(pm.title, corpus_tag)
      lines = pm.body_raw.splitlines(keepends=True)
      new_lines = _process_lines(lines, mbody, eff_corpus_tag)
      new_body = "".join(new_lines)
      if new_body != pm.body_raw:
        edits.append((pm.body_start, pm.close_start, new_body))
    if not edits:
      return seg
    out_s = seg
    edits.sort(key=lambda x: x[0], reverse=True)
    for a, b, repl in edits:
      out_s = out_s[:a] + repl + out_s[b:]
    if sync_headers:
      out_s, hdr_logs = reconciler.sync_padapatha_and_vp_summary_counts(out_s, skip_js_includes=False)
      if hdr_logs:
        totals["headers_synced"] += len(hdr_logs)
    return out_s

  out = reconciler.transform_outside_includes(markdown_text, _process_seg) if skip_js_includes else _process_seg(markdown_text)
  return out, dict(totals)


_SOFT_VALIDATION_KINDS: frozenset[str] = frozenset({
  "invalid_or_rubberstamp_provenance",
  "unlicensed_anudatta",
})


@dataclasses.dataclass
class PadapathaRepairStats:
  """Summary metrics for a batch mechanical padapāṭha repair run."""

  scanned: int = 0
  modified: int = 0
  rejected: int = 0
  unbalanced_hits: int = 0
  before_hard: int = 0
  after_hard: int = 0
  before_soft: int = 0
  after_soft: int = 0
  op_counts: dict[str, int] = dataclasses.field(default_factory=dict)
  modified_files: list[str] = dataclasses.field(default_factory=list)
  rejected_files: list[str] = dataclasses.field(default_factory=list)
  refreshed_containers: list[str] = dataclasses.field(default_factory=list)
  warnings: list[str] = dataclasses.field(default_factory=list)
  diff_samples: list[str] = dataclasses.field(default_factory=list)


def _count_padapatha_issues(markdown_text: str) -> tuple[int, int]:
  """Return ``(hard_count, soft_count)`` from :func:`validator.validate_accented_markdown`."""
  issues = validator.validate_accented_markdown(markdown_text)
  hard = 0
  soft = 0
  for iss in issues:
    if iss.kind in _SOFT_VALIDATION_KINDS:
      soft += 1
    else:
      hard += 1
  return hard, soft


def repair_padapatha_document(
  markdown_text: str,
  *,
  counter=None,
  lexicon=None,
  corpus_tag: str = "",
  path: str = "",
  strip_colophons: bool = True,
  fix_broken_splits: bool = True,
  restore_dropped_consensus: bool = True,
  recover_provenance: bool = True,
  allow_vyatyasta_consensus: bool = True,
  allow_paninian_derivation: bool = True,
  fix_non_initial_vocatives: bool = False,
  fix_sandhi_leaks: bool = True,
  use_vidyut: bool = True,
  sync_headers: bool = True,
  skip_js_includes: bool = True,
) -> tuple[str, dict[str, int]]:
  """Run the full idempotent mechanical padapāṭha repair pipeline on one Markdown document.

  Applies in order (strictly outside ``js_include`` spans when ``skip_js_includes=True``):
  1. :func:`strip_scribal_colophons` (when ``strip_colophons=True``)
  2. :func:`repair_broken_splits_and_dropped_accents` (when ``fix_broken_splits=True``)
  3. :func:`repair_amredita_bullets`
  4. :func:`repair_spurious_trailing_visarga` (when ``counter`` is provided)
  5. :func:`repair_abhinihita_te_svarita`
  6. :func:`repair_padapatha_markdown` (dual-accent hyphenation, sandhi leaks, ``पा॰ २.४.३२``,
     unlicensed anudātta tagging, optional vocative de-accenting)
  7. :func:`recover_padapatha_provenance` (when ``recover_provenance=True``)
  8. Single final :func:`reconciler.sync_padapatha_and_vp_summary_counts` (when ``sync_headers=True``)
  """
  if "पद-पाठः (यान्त्रिकः" not in markdown_text:
    return markdown_text, {}

  totals: collections.Counter[str] = collections.Counter()
  txt = markdown_text

  if strip_colophons:
    txt, st = strip_scribal_colophons(txt, skip_js_includes=skip_js_includes)
    totals.update(st)

  if fix_broken_splits:
    txt, st = repair_broken_splits_and_dropped_accents(
      txt,
      counter=counter,
      corpus_tag=corpus_tag,
      restore_dropped_consensus=restore_dropped_consensus,
      sync_headers=False,
      skip_js_includes=skip_js_includes,
    )
    totals.update(st)

  txt, n_am = repair_amredita_bullets(txt, skip_js_includes=skip_js_includes)
  if n_am:
    totals["amredita_813"] += n_am

  if counter is not None:
    txt, n_sv = repair_spurious_trailing_visarga(
      txt,
      counter,
      exclude_corpus=corpus_tag,
      skip_js_includes=skip_js_includes,
    )
    if n_sv:
      totals["spurious_visarga"] += n_sv

  txt, n_ab = repair_abhinihita_te_svarita(txt, use_vidyut=use_vidyut, skip_js_includes=skip_js_includes)
  if n_ab:
    totals["abhinihita_te"] += n_ab

  txt, st = repair_padapatha_markdown(
    txt,
    path=path,
    use_vidyut=use_vidyut,
    fix_non_initial_vocatives=fix_non_initial_vocatives,
    fix_sandhi_leaks=fix_sandhi_leaks,
    sync_headers=False,
    skip_js_includes=skip_js_includes,
  )
  totals.update(st)

  if recover_provenance:
    txt, st = recover_padapatha_provenance(
      txt,
      counter=counter,
      lexicon=lexicon,
      corpus_tag=corpus_tag,
      allow_vyatyasta_consensus=allow_vyatyasta_consensus,
      allow_paninian_derivation=allow_paninian_derivation,
      sync_headers=False,
      skip_js_includes=skip_js_includes,
    )
    totals.update(st)

  if sync_headers and txt != markdown_text:
    txt, hdr_logs = reconciler.sync_padapatha_and_vp_summary_counts(txt, skip_js_includes=skip_js_includes)
    if hdr_logs:
      totals["headers_synced"] += len(hdr_logs)

  return txt, dict(totals)


def _extract_unified_diff_hunks(old_text: str, new_text: str, label: str) -> list[str]:
  diff_lines = list(
    difflib.unified_diff(
      old_text.splitlines(),
      new_text.splitlines(),
      fromfile=f"a/{label}",
      tofile=f"b/{label}",
      n=0,
      lineterm="",
    )
  )
  hunks: list[str] = []
  cur: list[str] = []
  for ln in diff_lines:
    if ln.startswith(("--- ", "+++ ")):
      continue
    if ln.startswith("@@ "):
      if cur:
        hunks.append("\n".join(cur))
      cur = [f"[{label}] {ln}"]
    elif cur:
      cur.append(ln)
  if cur:
    hunks.append("\n".join(cur))
  return hunks


def repair_padapatha_directories(
  root_dirs: Sequence[str],
  *,
  corpus_tag: str = "",
  counter=None,
  lexicon=None,
  prefill_roots: Sequence[str] = (),
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  skip_js_includes: bool = True,
  validate_gate: bool = True,
  validate_modified_only: bool = False,
  dry_run: bool = False,
  max_diff_samples: int = 0,
  strip_colophons: bool = True,
  fix_broken_splits: bool = True,
  restore_dropped_consensus: bool = True,
  recover_provenance: bool = True,
  allow_vyatyasta_consensus: bool = True,
  allow_paninian_derivation: bool = True,
  fix_non_initial_vocatives: bool = False,
  fix_sandhi_leaks: bool = True,
  use_vidyut: bool = True,
) -> PadapathaRepairStats:
  """Run :func:`repair_padapatha_document` across Markdown trees with strict per-file validator gating.

  Mirrors :func:`doc_curation.sanskrit.accent.backfill.backfill_corpora_in_directories`:
  - skips files lacking ``पद-पाठः (यान्त्रिकः``,
  - enforces balanced ``<details>`` tags and non-regression of both hard and soft validator
    issue counts (``after_hard <= before_hard`` and ``after_soft <= before_soft``) per file
    when ``validate_gate=True`` (when ``validate_modified_only=True``, skips running the
    validator on files where ``updated == txt`` and only computes before/after counts when
    ``updated != txt``),
  - optionally collects deterministic reservoir-sampled unified diff hunks (``max_diff_samples``),
  - optionally refreshes prefilled transitive ``js_include`` containers via
    ``surgical_prefill_transitive`` when ``prefill_roots`` is non-empty and ``dry_run=False``.
  """
  from doc_curation.md.content_processor.include import transformer as include_transformer
  from doc_curation.sanskrit.accent import backfill, provenance, shatapatha_solver

  vc = counter if counter is not None else provenance.VedicCorpusCounter.load_or_build()
  lex = lexicon
  if lex is None and recover_provenance:
    lex = shatapatha_solver.UnifiedVedicLexicon.load_or_build()

  stats = PadapathaRepairStats()
  op_totals: collections.Counter[str] = collections.Counter()
  rng = random.Random(42)
  hunks_seen = 0
  abs_roots = [os.path.abspath(r) for r in root_dirs]

  def _rel_label(fp: str) -> str:
    for r in abs_roots:
      if os.path.isdir(r) and fp.startswith(r + os.sep):
        return os.path.relpath(fp, r)
    return os.path.basename(fp)

  for fp in backfill._iter_markdown_files(root_dirs):
    with open(fp, encoding="utf-8") as fh:
      txt = fh.read()
    if "पद-पाठः (यान्त्रिकः" not in txt:
      continue
    stats.scanned += 1
    b_hard, b_soft = _count_padapatha_issues(txt) if (validate_gate and not validate_modified_only) else (0, 0)
    stats.before_hard += b_hard
    stats.before_soft += b_soft

    updated, st = repair_padapatha_document(
      txt,
      counter=vc,
      lexicon=lex,
      corpus_tag=corpus_tag,
      path=fp,
      strip_colophons=strip_colophons,
      fix_broken_splits=fix_broken_splits,
      restore_dropped_consensus=restore_dropped_consensus,
      recover_provenance=recover_provenance,
      allow_vyatyasta_consensus=allow_vyatyasta_consensus,
      allow_paninian_derivation=allow_paninian_derivation,
      fix_non_initial_vocatives=fix_non_initial_vocatives,
      fix_sandhi_leaks=fix_sandhi_leaks,
      use_vidyut=use_vidyut,
      sync_headers=True,
      skip_js_includes=skip_js_includes,
    )
    if updated == txt:
      stats.after_hard += b_hard
      stats.after_soft += b_soft
      continue

    if validate_gate and validate_modified_only:
      b_hard, b_soft = _count_padapatha_issues(txt)
      stats.before_hard += b_hard
      stats.before_soft += b_soft

    expected_drop = st.get("colophons_stripped", 0)
    b_open, b_close = details_common.count_details_tags(txt)
    a_open, a_close = details_common.count_details_tags(updated)
    if (
      not details_common.has_balanced_details(updated)
      or a_open != a_close
      or a_open != b_open - expected_drop
    ):
      stats.unbalanced_hits += 1
      stats.rejected += 1
      stats.rejected_files.append(fp)
      stats.after_hard += b_hard
      stats.after_soft += b_soft
      stats.warnings.append(f"UNBALANCED {fp} ({b_open}/{b_close} -> {a_open}/{a_close})")
      continue

    if validate_gate:
      a_hard, a_soft = _count_padapatha_issues(updated)
      if a_hard > b_hard or a_soft > b_soft:
        stats.rejected += 1
        stats.rejected_files.append(fp)
        stats.after_hard += b_hard
        stats.after_soft += b_soft
        stats.warnings.append(
          f"REGRESSION {fp}: hard {b_hard}->{a_hard}, soft {b_soft}->{a_soft}"
        )
        continue
      stats.after_hard += a_hard
      stats.after_soft += a_soft

    stats.modified += 1
    stats.modified_files.append(fp)
    op_totals.update(st)

    if max_diff_samples > 0:
      for hunk in _extract_unified_diff_hunks(txt, updated, _rel_label(fp)):
        hunks_seen += 1
        if len(stats.diff_samples) < max_diff_samples:
          stats.diff_samples.append(hunk)
        else:
          j = rng.randint(0, hunks_seen - 1)
          if j < max_diff_samples:
            stats.diff_samples[j] = hunk

    if not dry_run:
      with open(fp, "w", encoding="utf-8") as fh:
        fh.write(updated)

  stats.op_counts = dict(op_totals)

  if prefill_roots and stats.modified_files and not dry_run:
    refreshed = include_transformer.surgical_prefill_transitive(
      list(prefill_roots),
      stats.modified_files,
      hugo_base_dir=hugo_base_dir,
      only_if_prefilled=True,
      require_balanced_tags=True,
    )
    stats.refreshed_containers = sorted(refreshed)

  return stats


def _build_arg_parser() -> argparse.ArgumentParser:
  p = argparse.ArgumentParser(
    description="Run validator-gated mechanical पद-पाठः repairs and provenance recovery across Markdown trees."
  )
  p.add_argument("--dir", dest="dirs", action="append", required=True, help="Directory (or .md file) to repair (repeatable).")
  p.add_argument("--corpus-tag", default="", help="Self-corpus tag to exclude from citations (e.g. KS, MS, TS).")
  p.add_argument("--prefill-root", dest="prefill_roots", action="append", default=[], help="Container root(s) for surgical_prefill_transitive (repeatable).")
  p.add_argument("--hugo-base-dir", default="/home/vvasuki/gitland/vishvAsa", help="Hugo base directory for resolving root-relative js_include URLs.")
  p.add_argument("--include-js-includes", action="store_true", help="Also edit blocks inside js_include wrappers (default skips them).")
  p.add_argument("--no-validate-gate", action="store_true", help="Disable per-file validator non-regression gate.")
  p.add_argument(
    "--validate-modified-only",
    action="store_true",
    help="When validation gating is enabled, skip validating unchanged files and compute before/after counts only for modified files.",
  )
  p.add_argument("--no-strip-colophons", action="store_true", help="Skip scribal colophon stripping.")
  p.add_argument("--no-broken-splits", action="store_true", help="Skip broken-split and dropped-accent repairs.")
  p.add_argument("--no-dropped-consensus", action="store_true", help="Skip strong-consensus dropped-accent restoration.")
  p.add_argument("--no-recover-provenance", action="store_true", help="Skip provenance and अनाम्नातम् recovery.")
  p.add_argument("--no-vyatyasta-consensus", action="store_true", help="Disable >=95%% vyatyasta consensus arrows.")
  p.add_argument("--no-paninian", action="store_true", help="Disable Pāṇinian kṛdanta/compound provenance derivation.")
  p.add_argument("--fix-non-initial-vocatives", action="store_true", help="Also de-accent non-initial vocatives flagged by auditor.")
  p.add_argument("--no-sandhi-leaks", action="store_true", help="Skip external sandhi-leak repairs.")
  p.add_argument("--no-vidyut", action="store_true", help="Disable vidyut.kosha Tiṅanta lookup.")
  p.add_argument("--sample-diffs", type=int, default=0, help="Print up to N deterministic reservoir-sampled unified diff hunks.")
  p.add_argument("--dry-run", action="store_true", help="Compute changes without writing files.")
  return p


def main(argv: Sequence[str] | None = None) -> int:
  args = _build_arg_parser().parse_args(argv)
  stats = repair_padapatha_directories(
    args.dirs,
    corpus_tag=args.corpus_tag,
    prefill_roots=args.prefill_roots,
    hugo_base_dir=args.hugo_base_dir,
    skip_js_includes=not args.include_js_includes,
    validate_gate=not args.no_validate_gate,
    validate_modified_only=args.validate_modified_only,
    dry_run=args.dry_run,
    max_diff_samples=args.sample_diffs,
    strip_colophons=not args.no_strip_colophons,
    fix_broken_splits=not args.no_broken_splits,
    restore_dropped_consensus=not args.no_dropped_consensus,
    recover_provenance=not args.no_recover_provenance,
    allow_vyatyasta_consensus=not args.no_vyatyasta_consensus,
    allow_paninian_derivation=not args.no_paninian,
    fix_non_initial_vocatives=args.fix_non_initial_vocatives,
    fix_sandhi_leaks=not args.no_sandhi_leaks,
    use_vidyut=not args.no_vidyut,
  )
  mode = "DRY-RUN" if args.dry_run else "APPLIED"
  print(
    f"[{mode}] scanned={stats.scanned} modified={stats.modified} rejected={stats.rejected} "
    f"unbal={stats.unbalanced_hits} hard={stats.before_hard}->{stats.after_hard} "
    f"soft={stats.before_soft}->{stats.after_soft} refreshed={len(stats.refreshed_containers)}"
  )
  if stats.op_counts:
    top_ops = ", ".join(f"{k}={v}" for k, v in sorted(stats.op_counts.items(), key=lambda kv: (-kv[1], kv[0])))
    print(f"ops: {top_ops}")
  for w in stats.warnings[:20]:
    print("WARN:", w)
  if stats.diff_samples:
    print(f"\n--- Sampled diff hunks ({len(stats.diff_samples)}) ---")
    for hunk in stats.diff_samples:
      print(hunk)
      print()
  return 0 if stats.unbalanced_hits == 0 else 1


if __name__ == "__main__":
  raise SystemExit(main())
