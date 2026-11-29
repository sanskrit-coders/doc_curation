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
"""

from __future__ import annotations

import collections
import functools
import re
from typing import AbstractSet

from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent

from doc_curation.sanskrit.accent import auditor, reconciler, validator
from doc_curation.sanskrit.accent.reconciler import US_SVARITA, US_UDATTA

SAFE_ENCLITIC_8118: frozenset[str] = frozenset({
  "च", "वा", "ह", "उ", "ऊ", "स्म", "इव", "चित्", "चन",
  "नः", "वः", "मे", "ते", "त्वा", "मा", "नौ", "वाम्",
  "ईम्", "सीम्", "अह", "समह", "स्वित्", "कम्", "तु", "घ", "घा",
  "वै", "खलु", "किल",
})

SAFE_ANVADESHA_2432: frozenset[str] = frozenset({
  "अस्य", "अस्मै", "अस्मात्", "अस्मिन्", "अस्याः", "अस्याम्", "अस्यै", "अस्योः",
  "एनम्", "एनाम्", "एनत्", "एनान्", "एनेन", "एनया", "एनौ", "एने", "एनयोः", "एनाः", "एनानि",
  "एषाम्", "आसाम्", "एभ्यः", "आभ्यः", "एषु", "आसु", "एभिः", "आभिः",
  "अनेन", "अनया", "अनयोः", "इमम्", "इमाम्", "इदम्", "इमान्", "इमाः", "इमानि",
})

# Upasargas that can precede finite imperative `अस्य` (√अस् क्षेपणे, e.g. वि/नि/अप + अस्य).
_ASYA_VERB_UPASARGAS: frozenset[str] = frozenset({
  "वि", "अप", "नि", "परा", "प्र", "उत्", "उद्", "अभि", "सम्", "सं", "परि", "अति", "अव", "आ",
})

# Pure, unambiguous non-initial vocatives safe to license with पा॰ ८.१.१९ when unaccented.
# Excludes nominative/vocative homographs (e.g. देवाः, इन्द्रः, शुक्र, उग्रा, बृहतीः).
SAFE_UNLIC_VOCATIVES: frozenset[str] = frozenset({
  "अद्रिवः", "त्वष्टः", "दीदिवः", "देव-यजनि", "भगवः", "मनसस्पते", "मरुत्वः",
  "वृत्र-हना", "वृषणा", "शचीवः", "शविष्ठ", "सरस्वः", "हरिवः", "जातवेदः",
  "प्रजापते", "बृहस्पते",
})

# Curated Vedic/chāndasa simplex finite verbs absent from classical Pāṇinian vidyut.kosha.
VEDIC_UNLICENSED_FINITE_VERBS: frozenset[str] = frozenset({
  "अकर्", "अकर्त", "अक्रत", "अक्रन्", "अक्रमुः", "अगन्म", "अगन्महि", "अग्रभम्",
  "अगृभ्णन्", "अगृभ्णाः", "अगृभ्णाम्", "अघ्नत", "अघ्नाताम्", "अक्षत्", "अचार्षम्",
  "अचुच्यवीतन", "अचुच्यवुः", "अछिद्यत", "अजनत्", "अजनन्", "अजयन्त", "अणुदत",
  "अतांसीत्", "अतिरम्", "अतिरतम्", "अदिमहि", "अदुह्र", "अदृश्रन्", "अनमन्त",
  "अनावन्", "अभूम्", "अमदन्त", "अयछत्", "अयाट्", "अयुवत", "अरुहन्", "अरुहम्",
  "अर्छेत्", "अवाट्", "अवृत्रन्", "अवृत्सत", "अशयत्", "अशेम", "अश्याम्", "अश्युः",
  "अशीः", "अशीमहि", "अशीय", "अश्रेत्", "अश्नवत्", "अश्नुवन्ति", "अश्नुवन्तु",
  "अश्नोति", "अश्नोतु", "अष्ठात्", "अष्टु", "असश्चत", "असुषोत्", "असृजन्त",
  "अस्कभायत्", "अस्कुर्वन्", "अस्थिरन्", "अस्वदयत्", "अहिण्वन्",
  "आजन्त", "आनट्", "आनश", "आनशुः", "आममत्", "आशत",
  "इछ", "इछते", "इतन", "इधीमहि", "इयक्षसि", "इलयति", "इषन्", "इषुध्यति",
  "इन्धिषताम्", "ईधे", "ईधिरे", "ईमहे", "ईरया", "ईशत",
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
  "जगम्यात्", "जगम्याम्", "जङ्घनत्", "जभार", "जयेथे", "जिघर्ति", "जिघर्मि", "जीवात्",
  "जुजोषन्", "जुजुष्टन", "जुषन्त", "जुहुरे", "जुहोत", "जुहोतन", "जुहोमि", "जेष्म",
  "ततनः", "तनुहि", "तनोत", "तन्मसि", "तपत्", "तरता", "ताढि", "ताप्तम्", "ताप्सीत्",
  "तारिषः", "तारिषत्", "तारीः", "तारीत्", "तिर", "तिरत", "तिरते", "तिरतम्", "तिरन्तु",
  "तिरसि", "तिरामि", "तुतुर्यात्", "तुरण्यति", "तृम्पतम्", "त्रायात्",
  "दधर्षीत्", "दधातन", "दभन्", "दभेयम्", "दम्भिषः", "दसत्",
  "दिदिड्ढि", "दिदीहि", "दीदिहि", "दीदिही", "दीया", "दीपयामसि",
  "दुदुह्रे", "दुवस्य", "दुवस्यत", "दुवस्यति", "दुह्रे", "दुहै", "दृक्षम्", "दोहसे",
  "धक्षि", "धनायति", "धात्", "धारया", "धारयन्त", "धारयामसि", "धिषीय", "धिष्व",
  "धीमहि", "धुक्षत", "धूवेत्",
  "नक्षध्वम्", "नमन्त", "नमन्ताम्", "नमयामसि", "नमस्व", "नम्भय", "नयात्", "नयामसि",
  "नशते", "नशन्", "नुदस्व",
  "पच्यस्व", "पनयन्त", "पनस्यते", "पप्तत्", "पविष्ट", "पातम्", "पिन्वस्व",
  "पिपीहि", "पिपृग्धि", "पिबाथः", "पीपाय", "पुनाहि", "पुपूर्याः", "पुषेम", "पुषेयम्",
  "पृच्छ", "पृच्छेत्", "पृणध्वम्", "पृणस्व", "पृणेथाम्", "प्रथन्तु",
  "बाधिष्ट", "बिभृता", "ब्रव", "ब्रवः", "भरा", "भरामसि", "भवा", "भवाति", "भवासि",
  "भिषज्यतः", "भिषज्यति", "भिषज्यतु", "भित्थाः", "भुवत्", "भूत्", "भूतन", "भूतु",
  "भूवन्", "भ्रशत्",
  "मंस्थाः", "मत्सत्", "मथ्नते", "मनामहे", "मन्यत", "ममत्सि", "मरामहे", "मर्जयन्त",
  "मर्जयेम", "महयामसि", "मिनाति", "मिमाति", "मिमिक्षिरे", "मिमिक्षुः", "मिमीयात्",
  "मिमीहि", "मुञ्चता", "मुमुग्धि", "मुमोक्तु", "मृडय", "मृडयन्तु", "मृडात्", "मृडातः",
  "मृढ्वम्", "मेक्षयति", "मोषीः", "मौक्",
  "यंसत्", "यंसन्", "यक्षत्", "यक्ष्व", "यछ", "यछति", "यछते", "यछन्ति", "यछन्ते",
  "यच्छतः", "यच्छतम्", "यच्छते", "यच्छात्", "यजात्", "यजासि", "याचिषामहे", "यामयान्ति",
  "यामयन्ति", "यासत्", "यासिसीष्ठाः", "युज्महे", "युयवन्", "युयोतु", "युवसे", "युवस्व",
  "योषत्", "योषति", "योषम्", "यौषम्", "यौष्म",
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
  "सृजेथाम्", "सृजेय", "स्कान्", "स्कुरुते", "स्तरामहे", "स्तवते", "स्तोषाम", "स्तौत्",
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


def _repair_asya_chunk(chunk: str) -> tuple[str, int]:
  changed = 0
  in_pp = False
  prev_bare = ""
  out_lines: list[str] = []
  for ln in chunk.splitlines(keepends=True):
    if "<details" in ln and "पद-पाठः (यान्त्रिकः" in ln:
      in_pp = True
      prev_bare = ""
    elif in_pp and "</details>" in ln:
      in_pp = False
      prev_bare = ""
    if in_pp and ln.lstrip().startswith("- "):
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
  total = 0

  def _fn(seg: str) -> str:
    nonlocal total
    res, c = _repair_asya_chunk(seg)
    total += c
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, total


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
  for m_pp in reconciler.LEAF_DETAILS_RE.finditer(chunk):
    if m_pp.group(1).strip().startswith("पद-पाठः (यान्त्रिकः"):
      has_inh = reconciler.get_inherited_padapatha_source(m_pp.group(2)) is not None
      for ln in m_pp.group(2).splitlines():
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


def _repair_sandhi_leaks_chunk(chunk: str) -> tuple[str, int]:
  changed = 0
  in_pp = False
  out_lines: list[str] = []
  for ln in chunk.splitlines(keepends=True):
    if "<details" in ln and "पद-पाठः (यान्त्रिकः" in ln:
      in_pp = True
    elif in_pp and "</details>" in ln:
      in_pp = False
    if in_pp and ln.lstrip().startswith("- "):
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
  total = 0

  def _fn(seg: str) -> str:
    nonlocal total
    res, c = _repair_sandhi_leaks_chunk(seg)
    total += c
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, total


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
  pp_matches = [
    m for m in reconciler.LEAF_DETAILS_RE.finditer(seg)
    if m.group(1).strip().startswith("पद-पाठः (यान्त्रिकः")
  ]
  if not pp_matches:
    return seg, {}
  mula_matches = [
    m for m in reconciler.LEAF_DETAILS_RE.finditer(seg)
    if m.group(1).strip().startswith("मूलम्")
  ]
  vp_matches = [
    m for m in reconciler.LEAF_DETAILS_RE.finditer(seg)
    if "विश्वास-प्रस्तुतिः" in m.group(1)
  ]
  edits: list[tuple[int, int, str]] = []
  for pm in pp_matches:
    mm = None
    for cand in reversed(mula_matches):
      if cand.end() <= pm.start() and pm.start() - cand.end() < 1500:
        mm = cand
        break
    if mm is None:
      continue
    mula_plain = accent.strip_accents(mm.group(2).strip()).strip()
    if not mula_plain or len(mula_plain) > 260 or not _COLOPHON_KW_RE.search(mula_plain):
      continue
    first_line = mula_plain.splitlines()[0].strip()
    if not _COLOPHON_LEAD_RE.match(first_line):
      continue
    pp_start = pm.start()
    while pp_start > 0 and seg[pp_start - 1] in " \t\n":
      pp_start -= 1
    if pp_start > 0:
      pp_start += 1
    edits.append((pp_start, pm.end(), ""))
    stats["colophons_stripped"] += 1

    vm = None
    for cand in reversed(vp_matches):
      if cand.end() <= mm.start() and mm.start() - cand.end() < 3500:
        vm = cand
        break
    if vm is not None and ("यन्त्र-स्वरः" in vm.group(1) or reconciler.has_us_accents(vm.group(2))):
      new_vp_sum = re.sub(r"\s*\(यन्त्र-स्वरः\)", "", vm.group(1)).strip()
      new_vp_sum = re.sub(r"\s*-\s*ऋक्(?=$|\s)", "", new_vp_sum).strip()
      open_attr = " open" if vm.group(0).startswith("<details open") else ""
      new_vp = f"<details{open_attr}><summary>{new_vp_sum}</summary>\n\n{mula_plain}\n</details>"
      edits.append((vm.start(), vm.end(), new_vp))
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


def _repair_abhinihita_te_chunk(chunk: str, *, use_vidyut: bool = True) -> tuple[str, int]:
  if f"अ{US_SVARITA}" not in chunk:
    return chunk, 0
  changed = 0
  lines = chunk.splitlines(keepends=True)
  out: list[str] = []
  in_pp = False
  i = 0
  while i < len(lines):
    ln = lines[i]
    if "<details" in ln and "पद-पाठः (यान्त्रिकः" in ln:
      in_pp = True
    elif in_pp and "</details>" in ln:
      in_pp = False
    if in_pp and i + 1 < len(lines):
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
  total = 0

  def _fn(seg: str) -> str:
    nonlocal total
    res, c = _repair_abhinihita_te_chunk(seg, use_vidyut=use_vidyut)
    total += c
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, total


_FULL_BULLET_RE = re.compile(r"^(\s*-\s+)([^\s(→]+)(?:\s*→\s*\*\*([^\s*]+)\*\*)?\s*\((.*)\)(\s*)$")
_MAJOR_RECOVERY_CORPORA: tuple[str, ...] = ("TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K")
_ALL_RECOVERY_CORPORA: tuple[str, ...] = ("TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS")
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


def _repair_amredita_chunk(chunk: str) -> tuple[str, int]:
  if "पद-पाठः (यान्त्रिकः" not in chunk:
    return chunk, 0
  changed = 0
  in_pp = False
  prev_tok = ""
  prev_bare = ""
  out_lines: list[str] = []
  for ln in chunk.splitlines(keepends=True):
    if "<details" in ln and "पद-पाठः (यान्त्रिकः" in ln:
      in_pp = True
      prev_tok = prev_bare = ""
    elif in_pp and "</details>" in ln:
      in_pp = False
      prev_tok = prev_bare = ""
    if in_pp and ln.lstrip().startswith("- "):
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
  total = 0

  def _fn(seg: str) -> str:
    nonlocal total
    res, c = _repair_amredita_chunk(seg)
    total += c
    return res

  out = reconciler.transform_outside_includes(markdown_text, _fn) if skip_js_includes else _fn(markdown_text)
  return out, total


def _repair_spurious_visarga_chunk(
  chunk: str,
  counter,
  *,
  exclude_corpus: str = "",
) -> tuple[str, int]:
  if "पद-पाठः (यान्त्रिकः" not in chunk or ("मूल-पाठः" not in chunk and "अनाम्नातम्" not in chunk):
    return chunk, 0
  mulas = [
    (m.start(), m.end(), m.group(2))
    for m in reconciler.LEAF_DETAILS_RE.finditer(chunk)
    if m.group(1).strip().startswith("मूलम्")
  ]
  pps = [
    m
    for m in reconciler.LEAF_DETAILS_RE.finditer(chunk)
    if m.group(1).strip().startswith("पद-पाठः (यान्त्रिकः")
  ]
  if not pps:
    return chunk, 0

  changed = 0
  edits: list[tuple[int, int, str]] = []
  for pm in pps:
    body = pm.group(2)
    if "मूल-पाठः" not in body and "अनाम्नातम्" not in body:
      continue
    mbody = ""
    for _, me, mb in reversed(mulas):
      if me <= pm.start() and pm.start() - me < 2500:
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
          orig_hits = sum(counter.count(tok, c) for c in _ALL_RECOVERY_CORPORA if c != exclude_corpus)
          if orig_hits == 0:
            cand = tok[:-1]
            major_hits = sum(counter.count(cand, c) for c in _MAJOR_RECOVERY_CORPORA if c != exclude_corpus)
            if major_hits >= 2:
              parts = []
              for c in _ALL_RECOVERY_CORPORA:
                if c == exclude_corpus:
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
      edits.append((pm.start(2), pm.end(2), "".join(new_lines)))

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


def _ortho_variants_for_recovery(bare_no_hyph: str) -> list[tuple[str, str]]:
  out: list[tuple[str, str]] = [(bare_no_hyph, "")]
  seen = {bare_no_hyph}

  def _add(v: str, note: str) -> None:
    if v and v not in seen:
      seen.add(v)
      out.append((v, note))

  if "क्लृ" in bare_no_hyph:
    _add(bare_no_hyph.replace("क्लृ", "कॢ"), "")
  if "कॢ" in bare_no_hyph:
    _add(bare_no_hyph.replace("कॢ", "क्लृ"), "")
  if "छ" in bare_no_hyph and "च्छ" not in bare_no_hyph:
    _add(re.sub(r"(?<!च्)छ", "च्छ", bare_no_hyph), "")
  if bare_no_hyph.startswith("च्छ"):
    _add(bare_no_hyph[2:], "")
  if bare_no_hyph.endswith("स्") and len(bare_no_hyph) >= 4:
    _add(bare_no_hyph[:-2] + "ः", "")
  if "क्श" in bare_no_hyph:
    _add(bare_no_hyph.replace("क्श", "ख्य"), "मैत्रायणीये ख्य→क्श")
  if "क्श्" in bare_no_hyph:
    _add(bare_no_hyph.replace("क्श्", "ख्य्"), "मैत्रायणीये ख्य→क्श")
  if "ृृ" in bare_no_hyph:
    _add(bare_no_hyph.replace("ृृ", "ृ"), "")
  return out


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


def _derive_specific_suffix_accent(
  bare: str,
  bare_hyph: str,
  lexicon,
) -> tuple[tuple[str, ...], str] | None:
  s_list, _ = validator.syllables_with_marks(bare)
  n_syl = len(s_list)
  if n_syl < 2:
    return None

  if re.search(r"तव्य(?:ः|स्|म्|े|ौ|ा|ाः|ान्|ै|ैः|ाम्)$", bare) and n_syl >= 3:
    return (tuple("S" if i == n_syl - 1 else "" for i in range(n_syl)), "तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५")
  if re.search(r"तव्य(?:स्य|ेन|ायाः|ायाम्|ाय|ात्|ानि|ेषु|ेभ्यः|ाभिः|ाभ्यः|ानाम्)$", bare) and n_syl >= 4:
    return (tuple("S" if i == n_syl - 2 else "" for i in range(n_syl)), "तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५")
  if re.search(r"[नण]ीय(?:ः|म्|े|ौ|ा|ाः|ान्|ै|ैः|ाम्)$", bare) and n_syl >= 3:
    return (tuple("U" if i == n_syl - 2 else "" for i in range(n_syl)), "अनीयर्, रिति पा॰ ६.१.२१७")
  if re.search(r"[नण]ीय(?:स्य|ेन|ाय|ात्|ानि|ेषु|ेभ्यः|ानाम्)$", bare) and n_syl >= 4:
    return (tuple("U" if i == n_syl - 3 else "" for i in range(n_syl)), "अनीयर्, रिति पा॰ ६.१.२१७")
  if re.search(r"(?:इ|ि)म्न(?:ः|े|ा|ोः)$", bare) and n_syl >= 3:
    return (tuple("U" if i == n_syl - 1 else "" for i in range(n_syl)), "इमनिच् पा॰ ५.१.१२२, विभक्तिस्वरः पा॰ ६.१.१७१")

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
  1. Exact and orthographically normalized ``VedicCorpusCounter`` counts (with optional vyatyasta arrow
     when ``>= 95%`` / ``>= 10``-hit Vedic consensus contradicts an accented ``मूल-पाठः`` and passes
     :func:`validator.find_fake_sandhi_svara_arrows`).
  2. ``UnifiedVedicLexicon`` dictionary citations (``*MW*``, ``*Macdonell*``, ``*Lanman*``, ``*Whitney*``).
  3. Specific unambiguous Pāṇinian suffixes (``तव्यत्``, ``अनीयर्``, ``ल्यप्``, ``क्त्वा``, ``इमनिच्``,
     ``त्व``, ``ईयसुन्``, ``यथा-``, passive ``यक्``) BEFORE generic samāsa rules.
  4. Bare-stem ``counter.count_with_stem`` paradigm recovery for ``अनाम्नातम्`` guesses (requiring
     ``n_syl >= 3`` for stem-only hits).
  5. Guarded Pāṇinian kṛdanta/compound derivations via ``shatapatha_solver`` (skipping ``-ते``
     ``शतृ``/``तिङन्त`` homographs on ``अनाम्नातम्`` guesses).
  """
  if "पद-पाठः (यान्त्रिकः" not in markdown_text or ("मूल-पाठः" not in markdown_text and "अनाम्नातम्" not in markdown_text):
    return markdown_text, {}

  from doc_curation.sanskrit import hyphenator
  from doc_curation.sanskrit.accent import provenance, shatapatha_solver

  totals: collections.Counter[str] = collections.Counter()

  major_acc: dict[str, collections.Counter[tuple[str, ...]]] = collections.defaultdict(collections.Counter)
  major_unacc: collections.Counter[str] = collections.Counter()
  per_corpus: dict[tuple[str, tuple[str, ...]], dict[str, int]] = collections.defaultdict(dict)
  if counter is not None and hasattr(counter, "exact_counts"):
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

  def _fmt_counts(k: str, mks: tuple[str, ...]) -> str:
    cdict = per_corpus.get((k, mks), {})
    parts = [f"*{c}*-{cdict[c]}" for c in _ALL_RECOVERY_CORPORA if c != corpus_tag and cdict.get(c, 0) > 0]
    return ", ".join(parts[:6])

  def _is_attested_member(piece: str) -> bool:
    p = piece.replace("-", "")
    if not p:
      return False
    if p in ("अ", "अन्", "सु", "स", "दुः", "दुर्", "दुस्", "निः", "निर्", "निस्", "प्र", "परा", "अप", "सम्", "सं", "अनु", "अव", "वि", "आ", "नि", "अधि", "अपि", "अति", "उत्", "उद्", "अभि", "प्रति", "परि", "उप"):
      return True
    if len(p) < 2:
      return False
    if lexicon is not None and (lexicon.lookup_stem(p) or lexicon.lookup_form(p)):
      return True
    for suf in ("", "ः", "म्", "ा", "ी"):
      km = provenance.word_to_key_and_marks(p + suf)
      if km and km[0] in major_acc:
        return True
    return False

  def _recover_bullet(ln: str, block_lines: list[str], idx: int, mbody: str) -> str | None:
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
      for v_bare, ortho_note in _ortho_variants_for_recovery(bare):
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
            u_cnt = _fmt_counts(k, tuple("" for _ in range(len(km[1]))))
            tail = f", {u_cnt}" if u_cnt else ""
            cand = f"{pref}{bare_hyph} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८{tail}){trail}"
            if _is_valid_recovered_bullet(cand):
              totals["guess_deacc_verb"] += 1
              return cand
          if tot_acc >= 1 and tot > 0 and (ua / tot) < 0.15:
            top_mks, top_n = acc_c.most_common(1)[0]
            if top_n / tot_acc >= 0.90 and len(top_mks) == n_syl:
              new_tok = _apply_marks_safe(bare_hyph, top_mks)
              cnt_s = _fmt_counts(k, top_mks)
              if new_tok and cnt_s:
                parts = [p for p in (ortho_note, cnt_s) if p]
                cand = f"{pref}{new_tok} ({', '.join(parts)}){trail}"
                if _is_valid_recovered_bullet(cand):
                  totals["guess_corpus"] += 1
                  return cand
        else:
          if len(cur_mks) == len(km[1]):
            cnt_s = _fmt_counts(k, cur_mks)
            if cnt_s:
              parts = [p for p in (ortho_note, cnt_s) if p]
              cand = f"{pref}{tok} ({', '.join(parts)}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["mula_corpus"] += 1
                return cand
          if allow_vyatyasta_consensus and v_bare == bare and tot_acc >= 10 and (ua / tot) < 0.05:
            top_mks, top_n = acc_c.most_common(1)[0]
            if top_mks != cur_mks and top_n / tot_acc >= 0.95 and len(top_mks) == n_syl:
              new_tok = _apply_marks_safe(bare_hyph, top_mks)
              cnt_s = _fmt_counts(k, top_mks)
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
      for v_bare, ortho_note in _ortho_variants_for_recovery(bare):
        lf = lexicon.lookup_form(v_bare)
        if lf:
          dict_cands = [
            (mks, _format_lex_dict_tags(srcs))
            for mks, srcs in lf.items()
            if len(mks) == n_syl and any(mks) and _format_lex_dict_tags(srcs)
          ]
          if is_guess and len(dict_cands) == 1:
            mks, ds = dict_cands[0]
            new_tok = _apply_marks_safe(bare_hyph, mks)
            if new_tok:
              parts = [p for p in (ortho_note, ds) if p]
              cand = f"{pref}{new_tok} ({', '.join(parts)}){trail}"
              if _is_valid_recovered_bullet(cand):
                totals["guess_lex_form"] += 1
                return cand
          elif not is_guess:
            for mks, ds in dict_cands:
              if mks == cur_mks:
                parts = [p for p in (ortho_note, ds) if p]
                cand = f"{pref}{tok} ({', '.join(parts)}){trail}"
                if _is_valid_recovered_bullet(cand):
                  totals["mula_lex_form"] += 1
                  return cand

    if not allow_paninian_derivation:
      return None

    spec = _derive_specific_suffix_accent(bare, bare_hyph, lexicon)
    if spec is not None:
      s_mks, s_rule = spec
      if is_guess:
        disp_base = (bare_hyph[:-2] + "ः") if bare_hyph.endswith("तव्यस्") else bare_hyph
        new_tok = _apply_marks_safe(disp_base, s_mks)
        if new_tok:
          cand = f"{pref}{new_tok} ({s_rule}){trail}"
          if _is_valid_recovered_bullet(cand):
            totals["guess_specific_panini"] += 1
            return cand
      else:
        if s_mks == cur_mks:
          cand = f"{pref}{tok} ({s_rule}){trail}"
          if _is_valid_recovered_bullet(cand):
            totals["mula_specific_panini"] += 1
            return cand
        return None

    if is_guess and counter is not None and hasattr(counter, "count_with_stem") and len(bare) >= 4 and n_syl >= 2:
      morph_g = lexicon.analyze_morph(bare) if lexicon is not None else {"is_tinanta": False, "is_subanta": True}
      if not (morph_g["is_tinanta"] and not morph_g["is_subanta"]):
        search_c = tuple(c for c in _ALL_RECOVERY_CORPORA if c != corpus_tag)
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
    morph = lexicon.analyze_morph(bare)
    if morph["is_tinanta"] and not morph["is_subanta"]:
      return None

    cand_forms = [bare_hyph]
    if "-" not in bare_hyph and len(bare) >= 5:
      h_word = hyphenator.hyphenate_word(bare)
      if h_word and "-" in h_word and " " not in h_word and h_word.replace("-", "") == bare:
        parts_h = h_word.split("-")
        if len(parts_h) >= 2 and all(len(p) >= 2 or p == "अ" for p in parts_h) and _is_attested_member(parts_h[0]) and _is_attested_member(parts_h[-1]):
          cand_forms.append(h_word)
      if not is_guess and cur_mks[0] == "U" and bare.startswith("अ") and len(bare) >= 4:
        rest_a = bare[1:]
        if _is_attested_member(rest_a) and f"अ-{rest_a}" not in cand_forms:
          cand_forms.append(f"अ-{rest_a}")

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
          and not ("६.१.१७३" in rule and morph["is_tinanta"] and bare.endswith("ते"))
        ]
        if len({mks for mks, _ in unamb}) == 1:
          mks, rule = unamb[0]
          if "नञ्तत्पुरुषे" in rule:
            is_kta = any("kta" in k["krt"] for k in morph["krt_entries"]) or bare.endswith(("तः", "तम्", "ता", "ताः", "तान्", "तेन", "ताय", "तस्य", "ते", "नः", "नम्", "ना", "ष्टः", "ष्टम्"))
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
            disp_tok = tok if "-" in tok else (_apply_marks_safe(cf, cur_mks) or tok)
            cand = f"{pref}{disp_tok} ({rule}){trail}"
            if _is_valid_recovered_bullet(cand):
              totals["mula_panini"] += 1
              return cand
    return None

  def _process_seg(seg: str) -> str:
    if "पद-पाठः (यान्त्रिकः" not in seg or ("मूल-पाठः" not in seg and "अनाम्नातम्" not in seg):
      return seg
    mulas = [
      (m.start(), m.end(), m.group(2))
      for m in reconciler.LEAF_DETAILS_RE.finditer(seg)
      if m.group(1).strip().startswith("मूलम्")
    ]
    pps = [
      m
      for m in reconciler.LEAF_DETAILS_RE.finditer(seg)
      if m.group(1).strip().startswith("पद-पाठः (यान्त्रिकः")
    ]
    if not pps:
      return seg
    edits: list[tuple[int, int, str]] = []
    for pm in pps:
      body = pm.group(2)
      if "मूल-पाठः" not in body and "अनाम्नातम्" not in body:
        continue
      mbody = ""
      for _, me, mb in reversed(mulas):
        if me <= pm.start() and pm.start() - me < 2500:
          mbody = mb
          break
      lines = body.splitlines(keepends=True)
      new_lines = list(lines)
      blk_changed = False
      for idx, ln in enumerate(lines):
        if "मूल-पाठः" not in ln and "अनाम्नातम्" not in ln:
          continue
        repl = _recover_bullet(ln, new_lines, idx, mbody)
        if repl and repl != ln:
          new_lines[idx] = repl
          blk_changed = True
      if blk_changed:
        edits.append((pm.start(2), pm.end(2), "".join(new_lines)))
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
