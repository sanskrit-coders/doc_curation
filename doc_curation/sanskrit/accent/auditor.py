"""Corpus-wide diagnostic auditor for ``पद-पाठः (यान्त्रिकः)`` and ``विश्वास-प्रस्तुतिः`` Markdown files.

Rust port: core heuristic logic is ported in ``src/sanskrit/accent/auditor.rs`` (with unit tests) and
exposed via ``doc_curation._core`` bindings (``auditor_*``). This shell keeps the full faithful
orchestrator/CLI behavior. Validator/reconciler are Python-glue seams (calling Python shells) per
instructions; the optional VedicCorpusCounter is passed through (Rust provenance port exists).
The Rust heuristic core covers the main checked categories; remaining long-tail heuristics are kept
here as Python-glue seams until promoted to the Rust core (parity-first).

Complements :mod:`doc_curation.sanskrit.accent.validator` (which enforces zero-tolerance structural
and grammatical invariants) with scholarly/editorial heuristics that surface candidate errors across
Vedic corpora (*EK*, *TA*, *TB*, *TS*, *ŚB*, etc.) for adjudication:

- ``validator_issue``: hard integrity errors from :mod:`validator`.
- ``reconciler_diff``: pending ``[[OLD|NEW]]`` or direct-VP updates from :mod:`reconciler`.
- ``commentator_missing_block`` / ``commentator_unstated_svara``: trailing ``— हरदत्तः`` / ``— भास्करः`` /
  ``— सायणः`` stamps where the commentator is absent or does not discuss svara/grammar for that pada.
- ``svarita_824_placement``: ``पा॰ ८.२.४`` citations where ``᳙`` does not sit on a ``यण्`` syllable.
- ``ekadesha_multi_accent_ar``: vyatyasta arrows whose ``ar`` carries ≥ 2 accents (candidate sandhi
  *ekādeśa* ``पा॰ ८.२.५`` boundary misattribution).
- ``non_initial_61198_vocative``: ``पा॰ ६.१.१९८`` vocatives not standing at mantra/pāda start.
- ``possible_missed_vocative``: 0-accent → accented arrows where commentary/VP marks a vocative
  (``हे <stem>`` or ``<stem>!``).
- ``mw_only_arrow``: vyatyasta arrows lacking both counted corpus tags and Pāṇinian/Phiṭ/Uṇādi sūtras.
- ``mula_svarita_misread``: vyatyasta arrows whose ``ar`` has ``᳓`` while ``to_US_accents(मूलम्)``
  shows independent svarita ``᳙`` on that word.
- ``false_compound_candidate``: hyphenated padas split by whitespace in ``विश्वास-प्रस्तुतिः`` or with
  inflected/enclitic first members on arrows.
- ``false_corpus_citation``: bare corpus tags ``*CORPUS*`` on ``OLD → **NEW**`` where ``VedicCorpusCounter``
  shows ``NEW`` has 0 attestations while ``OLD`` is attested (optional ``counter`` check).
- ``weak_rv_av_override``: ``*RV*``/``*AV*``-only non-Pāṇinian arrow overrides against YV-attested ``OLD``
  (or weak ≤2/bare ``*RV*``/``*AV*`` arrows offline).
- ``missing_yv_corpus_counts``: entries citing only unattested corpus tags (0 hits) while Yajurveda corpora
  attest that accented form (optional ``counter`` check).
- ``known_false_svara_antipattern``: ``मा ... हिंसीः᳓`` (``पा॰ ८.१.२८`` finite verb mis-marked),
  ``दीप्य᳓मान`` (``यक् पा॰ ३.१.६७`` instead of ``श्यन् पा॰ ३.१.६९``), ``कन्`` cited with
  ``पा॰ ३.१.३`` (omitting ``पा॰ ६.१.१९७``), false ``पा॰ ८.१.३`` on enclitics or unmatched
  words, relative ``यद्``-clause verbs stripped via ``पा॰ ८.१.२८``, ``लुट्`` forms marked
  ``पा॰ ८.१.२८``, and inverted ``पा॰ ८.१.७०`` / ``पा॰ ८.१.५७`` citations (arrows and non-arrows).
- ``non_arrow_8166_without_yad`` / ``non_tinanta_8128_8166``: direct-bullet ``पा॰ ८.१.६६`` with
  no preceding ``यद्``-word/conjunction in the block, and non-verbal pronouns/participles/nominals
  erroneously citing ``पा॰ ८.१.२८ तिङन्तम्`` or ``पा॰ ८.१.६६``.
- ``vp_includes_tiikaa``: ``vishvAsa-prastutiH/`` files including ``sarvASh_TIkAH/`` or embedding
  ``पद-पाठः (यान्त्रिकः)`` blocks.
- ``redundant_ek_external_padapatha``: ``ekAgnikANDam/sarvASh_TIkAH`` files retaining canonical
  ``पद-पाठः (यान्त्रिकः)`` blocks when the paired VP ``js_include``s an external mantra.
- ``redundant_ek_external_wrapper``: ``ekAgnikANDam/vishvAsa-prastutiH`` files still wrapping
  external mantras via ``js_include`` instead of deleting the wrapper pair.
- ``sandhi_leak_in_padapatha``: external sandhi mutations (e.g. ``टे``/``ट्वा``/``णय*``/``णुद*``/``षीद*``/``छिर*``/``र्ष*``/``र्ते``)
  leaked verbatim into padapāṭha bullets instead of restored to unsandhied padas.
- ``non_vocative_8119``: ``पा॰ ८.१.१९`` anudātta vocative bullets that carry udātta/svarita marks or
  display non-vocative shapes (halanta fragments, finite verb endings, oblique/accusative endings).
- ``unhyphenated_dual_accent_compound``: compound padas carrying ≥ 2 accents without a compound hyphen
  (e.g. ``बृ᳓हस्प᳓तिः`` instead of ``बृ᳓हस्-प᳓तिः``).

CLI usage::

  ~/gitland/python_venv/bin/python -m doc_curation.sanskrit.accent.auditor <dir1> [dir2 ...] [--with-reconciler] [--with-corpus-counter] [--json out.json]
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import dataclasses
import json
import os
import re
from typing import Sequence

from indic_transliteration.sanscript.schemes.brahmic import accent

from md_curation.content_processor.details import common as details_common
from md_curation.content_processor.include import seeker as include_seeker
from doc_curation.sanskrit.accent import reconciler, validator
from doc_curation.sanskrit.accent.provenance import (
  VedicCorpusCounter,
  _TAG_TOKEN_RE,
  find_js_include_spans,
)
from doc_curation.sanskrit.accent.reconciler import US_SVARITA, US_UDATTA, parse_padapatha_items

PP_SUMMARY_RE = re.compile(r"^पद-पाठः\s*\(यान्त्रिकः")
CORPUS_COUNT_TAG_RE = re.compile(r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS)\*-\d+(?:/\d+)?")
SUTRA_REF_RE = re.compile(r"(?:पा[॰०]|फि[॰०]|उणा(?:दि)?[॰०]|वा[॰०])")
SVARA_MARK_RE = re.compile(rf"[{US_UDATTA}{US_SVARITA}]")
_YV_CORPORA: tuple[str, ...] = ("TS", "TB", "TK", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS")
_RV_AV_ONLY_SET: frozenset[str] = frozenset({"RV", "AV"})
DASH_COMM_RE = re.compile(
  r"[—–]\s*(हरदत्त-सायणौ|भास्कर-सायणौ|सायण-भास्करौ|भास्कर-रामानुजौ|भट्टभास्करः|हरदत्तः|भास्करः|सायणः|रङ्गरामानुजः|शङ्करः)(?=\s*(?:[,;)]|$))"
)
STRICT_COMM_SVARA_RE = re.compile(
  r"(?:उदात्त|अनुदात्त|स्वरित|निघात|प्रकृतिस्वर|स्वरव्यत्यय|स्वरान्यत्व|आद्युदात्त|अन्तोदात्त|मध्योदात्त|"
  r"नित्स्वर|चित्स्वर|लित्स्वर|तित्स्वर|प्रत्ययस्वर|परादिश्छन्दसि|समासस्य|यतोऽनाव|अविद्यमानवत्|"
  r"छान्दस|छन्दसि|सुपां सुलुक्|ह एति|नित्त्वात्|चित्त्वात्|लित्त्वात्|पित्त्वात्|प्रत्ययात्|"
  r"स्वरः|स्वरेण|स्वरात्|स्वरं|स्वरत्व|स्वराः)"
)
_INFLECTED_P0_ENDINGS_RE = re.compile(r"(?:(?<!^)ए|आत्|(?<!्)स्य|भिः|भ्यः|एण|एन|अया|एषु|आसु|इषु|उषु)$")
_PARTICLE_P0_SET = frozenset({
  "उत", "इह", "अत्र", "मा", "च", "वा", "हि", "तु", "वै", "उ", "अध", "अथ", "एव", "इति",
})
_SANDHI_LEAK_EXACT = frozenset({
  "टे", "ट्वा", "ट्वया", "टत्", "ट्वम्", "टम्", "टाः", "टा", "टान्", "टः",
  "णः", "ष्मा", "ष्म", "षु", "र्ते", "ष्ठ", "ष्ठात्",
  "ष्वा", "ष्य", "ष्या", "ष्यत", "ष्याम", "ष्यामि", "ष्यतु", "षेदुः", "ष्परत्",
})
_SANDHI_LEAK_PREFIXES: tuple[str, ...] = (
  "णय", "णुद", "षीद", "ष्कभ", "ष्कन्द", "ष्ट्या", "ष्यन्द", "ष्वज",
  "छिर", "छिव", "छची", "छपथ", "छुक्र", "छुक", "छत", "छप्त", "छ्वक",
  "छशी", "छिथ", "छकध", "छुन्ध", "छ्यै", "छिल", "छ्रे", "छरद", "छृत",
  "छ्लि", "छलूल", "छक्न", "छेव", "छिष", "र्ष",
)
_SANDHI_LEAK_SAFE = frozenset({
  "छन्दः", "छन्दसा", "छन्दसि", "छन्दांसि", "छन्दोभिः", "छन्दःसु",
  "छदिः", "छर्दिसः", "छर्दिः", "छविः",
})
_NONVOC_8119_ENDINGS: tuple[str, ...] = (
  "ति", "न्ति", "न्ते", "सि", "मि", "मः", "तु", "न्तु", "ताम्", "मसि",
  "आमि", "आसि", "अत्", "आत्", "ईत्", "उः",
  "अम्", "आम्", "ईम्", "ऊम्", "एभ्यः", "आभ्यः", "एभिः", "आभिः", "आनाम्",
  "स्य", "आयाः", "आनि", "ईनि", "ऊनि", "ऐः",
)
_NONVOC_61198_EXACT = frozenset({
  "सप्त", "अष्टौ", "नैके", "नैक", "धेके", "दिशि", "पुंसु", "अप्सु",
  "अवाक्", "प्रत्यङ्", "व्य", "व", "इ", "पु", "छ्या", "गर्प्", "उद", "उभि", "तट्", "कीर्", "हर्", "अरु",
})
_NONVOC_61198_ENDINGS: tuple[str, ...] = (
  "ति", "न्ति", "न्ते", "सि", "मि", "मः", "तु", "न्तु", "ताम्",
  "ाम्", "ीम्", "ूम्", "ेभ्यः", "ाभ्यः", "ेभिः", "ाभिः", "ानाम्", "ाणाम्",
  "स्य", "ायाः", "ानि", "ाणि", "ीनि", "ीणि", "ूनि", "ूणि", "ेषु", "ासु", "िषु", "ुषु",
)
_AMREDITA_ENCLITIC_SET = frozenset({"ते", "मे", "नः", "वः", "त्वा"})
_YAD_RELATIVE_SET = frozenset({
  "यः", "या", "यत्", "यद्", "यम्", "याम्", "येन", "येना", "यया", "यस्मै", "यस्यै", "यस्मात्",
  "यस्याः", "यस्य", "यस्मिन्", "यस्याम्", "यत्र", "यत्रा", "यदा", "यदि", "यदी", "यथा", "यतः", "यर्हि",
  "ये", "यौ", "याः", "यान्", "यानि", "याभ्याम्", "यैः", "येभिः", "याभिः", "येषाम्", "यासाम्",
  "येभ्यः", "याभ्यः", "ययोः", "येषु", "यासु",
  "यतमः", "यतमम्", "यतमत्", "यतमा", "यतमान्", "यतमाः", "यतरः", "यतरम्", "यतरत्", "यतरान्", "यतमेन",
  "यत्कामः", "यत्कामम्", "यत्कामा", "यत्कामाः", "यथाकामः",
  "यावान्", "यावत्", "यावती", "यावन्तः", "यावन्तम्", "यावतीम्",
  "यति", "यतिथः", "यतिथम्", "यतिथीम्", "यतिथ्याम्", "यावता", "यावद्भिः", "यादृश्", "यादृक्", "यादृशः", "यादृशी", "यादृशम्", "यादृशात्", "यद्वा",
  "यम्यम्", "यथायथा", "यद्यत्", "यत्रयत्र", "योयः",
})
_CLAUSE_BOUNDARY_SET = frozenset({
  "तत्", "तद्", "सः", "सा", "तत्र", "तदा", "तस्मात्", "ततः", "तथा", "अथ", "तेन", "तया", "इति",
  "तम्", "ताम्", "तस्मै", "तस्यै", "तस्मिन्", "तस्य", "तस्याः", "तस्याम्", "ताः", "ते", "तौ", "तानि",
  "तैः", "ताभिः", "तेभ्यः", "ताभ्यः", "तेषाम्", "तासाम्", "तेषु", "तासु",
  "तावान्", "तावत्", "तावता", "तावती", "तावतीम्", "तावतीभिः", "तावन्तः", "तावतः",
})
_FINITE_VERB_PROV_RE = re.compile(
  r"(?:तिङन्त|८\.१\.(?:२[८९]|[३-६][०-९]|७१)|लट्|लिट्|लङ्|लोट्|लुङ्|लृट्|लेट्|विधिलिङ्|आशीर्लिङ्|√)"
)
_AMREDITA_PROV_RE = re.compile(r"८\.१\.३(?!\d)|द्विर्वचने|आम्रेडित")
_KAN_PROV_RE = re.compile(r"(?<![अ-औक-ह])कन्(?![अ-औक-ह])")
_VOWEL_CASE_TAIL_RE = re.compile(r"(?:ाम्|म्|ः|ा|ि|ी|ु|ू|े|ो)$")
_LUT_EXEMPT_FORMS = frozenset({
  "कर्ता", "कर्तारौ", "कर्तारः", "कर्तासि", "कर्तास्मः", "कर्तास्मि",
  "हन्ता", "हन्तारौ", "हन्तारः", "हन्तासि",
  "दाता", "दातारौ", "दातारः",
  "भविता", "भवितारौ", "भवितारः", "भवितासि", "भवितास्मः", "भवितास्मि",
  "वक्ता", "वक्तारौ", "वक्तारः", "भोक्ता", "भोक्तारौ", "भोक्तारः", "द्रष्टा", "स्रष्टा",
  "वेत्ता", "वेत्तासि", "जाता", "जातासि", "जातास्मि", "मातासि", "जनिता", "जनितासि",
})
_LUT_FINITE_RE = re.compile(r"(?:ता|्धा|ोढा|ूढा|ष्टा)(?:सि|स्मि|स्वः|स्मः|स्थः|स्थ)$")
_KIM_INDEF_RE = re.compile(
  r"^(?:कः|किम्|कम्|का|काम्|केन|कया|कस्मै|कस्यै|कस्मात्|कस्याः|कस्य|कस्मिन्|कस्याम्|के|कौ|काः|कानि|कति|कदा|कथम्|कुतः|कुत्र|क्व)$"
)
_NON_TINANTA_CASE_TAIL_RE = re.compile(r"(?:भ्यः|भिः|एषु|आसु|आयै|स्यै|ानाम्|ईनाम्|आनाम्|त्वम्)$")
_UPASARGA_BARE_SET = frozenset({
  "प्र", "परा", "अप", "सम्", "अनु", "अव", "निस्", "निर्", "दुस्", "दुर्",
  "वि", "आ", "नि", "अधि", "अपि", "अति", "सु", "उत्", "उद्", "अभि", "प्रति", "परि", "उप",
})
_PURE_VOC_SG_SET = frozenset({
  "अग्ने", "इन्द्र", "वरुण", "देव", "राजन्", "जातवेदः", "बृहस्पते", "प्रजापते",
  "पृथिवि", "सवितः", "वायो", "विष्णो", "सोम", "मघवन्", "शक्र", "रुद्र",
  "ब्रह्मन्", "भगवन्", "अश्विन्", "पूषन्", "वाचस्पते", "वनस्पते", "गृहपते", "विश्वकर्मन्",
  "देवि", "राज्ञि", "सरस्वति", "ओषधे", "अदिते", "इन्द्राणि", "वरुणानि", "अर्यमन्",
  "पते", "नृपते", "गोपते", "विश्पते", "भूतपते", "पशुपते", "क्षेत्रपते",
  "सखे", "ऋषे", "अद्रिवः", "हरिवः", "शचीवः", "वज्रिन्", "विभावसो",
})
_GATI_VERB_FINITE_RE = re.compile(
  r"(?:मसि|महे|वहे|ध्वे|ध्वम्|स्व|ताम्|न्तु|न्ति|न्ते|यते|यति|यसि|यामः|यामि|याति|यातु|"
  r"पातु|हन्तु|ददातु|दधातु|नयतु|भवतु|करोतु|गच्छतु|तिष्ठतु|जायते|वर्तते|बाधते|"
  r"गच्छति|भवति|करोति|ददाति|दधाति|अजामसि|दध्मसि|नेषम्|मुमुक्तम्|नयताम्|ऋच्छताम्|"
  r"दहा|दधामि|एहि|वेद)$"
)
_GATI_NEXT_NOUN_EXEMPT = frozenset({
  "हविः", "महि", "बर्हि", "अधि", "नहि", "वस्तु", "वास्तु", "केतु", "हेतु", "सेतु",
  "क्रतु", "ऋतु", "धातु", "जन्तु", "तन्तु", "शत्रु", "पशु", "मधु", "मनु", "तनु",
  "धनु", "भानु", "सानु", "सूनु", "धेनु", "वसु", "दस्यु", "आयु", "वायु", "मन्यु",
  "मृत्यु", "इषु", "पृथु", "मृदु", "आशु", "पुरु", "उरु", "गुरु", "लघु", "बहु",
  "द्वे", "स्वे", "ह्वे", "अश्व", "विश्व", "सर्व", "ह्रस्व", "द्वेषांसि", "वासांसि",
  "शिरः", "मनः", "तमः", "नमः", "यशः", "वचः", "तेजः", "ओजः", "सहः", "महः", "रथः",
  "ताम्", "याम्", "माम्", "वाम्", "गाम्", "द्याम्", "स्वाम्", "काम्", "ऊर्ध्वम्", "देवताम्", "जनताम्",
})
_UNAMBIGUOUS_MAIN_CLAUSE_VERBS = frozenset({
  "कृधि", "कृणुहि", "कृणु", "कृणुत", "कृण्मसि", "दध्मसि", "वृहामसि", "नाशयामसि",
  "वदामसि", "चरामसि", "खनामसि", "हरामसि", "ह्वयामसि", "यजामसि", "जयामसि", "अजामसि",
  "जम्भयामसि", "नयामसि", "सुवामसि", "गमामसि", "भरामसि", "सृजामसि", "ददामसि", "पश्यामसि",
  "हुवे", "ईडे", "ईमहे", "हवामहे", "शाशद्महे", "जीगीमहे", "क्षदामहे", "शिशीमहे", "मृज्महे", "हृयामहे",
  "पातु", "हन्तु", "अवतु", "रक्षतु", "दधातु", "ददातु", "भवतु", "नयतु", "करोतु", "गच्छतु", "तिष्ठतु",
  "अस्तु", "सन्तु", "स्याम", "स्यात्", "स्युः", "असि", "अस्मि", "अस्ति", "सन्ति",
  "देहि", "धेहि", "जहि", "एहि", "याहि", "पाहि", "मत्स्व", "जुषस्व", "पवस्व", "मादयस्व",
  "हिंसिषम्", "भिनद्मि", "ह्वयामि", "ब्रवीमि", "वदामि", "ददामि", "दधामि", "करोमि", "कृणोमि",
  "नय", "वह", "भव", "भर", "दह", "सृज", "यच्छ", "रक्ष", "पाताम्", "तपताम्", "शुष्यताम्",
  "कल्पयाति", "जयाति", "नयाति", "शमयाति", "जनयाति", "धारयाति", "वर्धयाति", "यावयाति",
  "नयताम्", "गमन्तु", "आसते", "विशन्ते", "गच्छन्ते", "सुण्वन्ति", "मिनन्ति", "तिरन्ति", "बभूव",
})
_MAIN_VERB_SUBORD_TRIGGERS = _YAD_RELATIVE_SET | frozenset({"हि", "नेत्", "चेत्", "कुवित्", "नहि", "च", "वा"})
_BLOCKED_61182_OBLIQUES = frozenset({
  "गवा", "गवे", "गोभिः", "गोभ्यः", "गोसु", "गोः",
  "शुना", "शुने", "शुनः", "शुनि", "श्वभिः", "श्वभ्यः",
  "येभ्यः", "तेभ्यः", "केभ्यः", "येषु", "तेषु", "केषु", "येषाम्", "तेषाम्", "केषाम्",
  "राज्ञा", "राज्ञे", "राज्ञः", "राज्ञि", "राजभिः", "राजभ्यः", "राजसु",
})
_NAJ_62116_STEMS_RE = re.compile(r"^अ(?:जर|मर|मित्र|मृत)")


_RESUMPTIVE_TAD_BRIDGE_SET = _PARTICLE_P0_SET | frozenset({
  "किल", "खलु", "स्म", "नाम", "नूनम्", "तु",
  "अस्य", "अस्मात्", "अस्मिन्", "अस्मै", "एनम्", "एनाम्", "एतत्",
})
_APPOSITIVE_TAD_SET = frozenset({
  "सः", "सा", "तम्", "ताम्", "ते", "ताः", "तानि", "तेन", "तया",
})


def _same_clause_preceding_words(flat: Sequence[tuple[str, object]], idx_it: int, window: int = 16) -> list[str]:
  """Collect bare forms preceding ``idx_it`` back to the nearest finite verb or correlative boundary."""
  words: list[str] = []
  for k in range(idx_it - 1, max(-1, idx_it - window), -1):
    prev_it = flat[k][1]
    prev_bare = _strip_marks_for_probe(prev_it.ref)
    prev_prov = prev_it.prov or ""
    if prev_bare in _UPASARGA_BARE_SET or prev_bare in ("निः", "दुः"):
      words.append(prev_bare)
      continue
    if prev_bare == "ते" and ("८.१.१८" in prev_prov or not SVARA_MARK_RE.search(prev_it.ref)):
      words.append(prev_bare)
      continue
    if _FINITE_VERB_PROV_RE.search(prev_prov):
      break
    # Finite 3sg perfect `वे᳓द` closes the relative clause even without a verb-sūtra tag.
    if (
      prev_bare == "वेद"
      and SVARA_MARK_RE.search(prev_it.ref)
      and "आमन्त्रित" not in prev_prov
    ):
      break
    if prev_bare in _CLAUSE_BOUNDARY_SET:
      limit = max(0, idx_it - window)
      # Embedded nominal quotation label `य᳓त् X इ᳓ति आख्याय᳓न्ते` (no finite verb inside quote, verb right after इति).
      if prev_bare == "इति" and idx_it - k <= 3:
        m = k - 1
        found_yad = False
        while m >= max(limit, k - 5):
          mb = _strip_marks_for_probe(flat[m][1].ref)
          mp = flat[m][1].prov or ""
          if _FINITE_VERB_PROV_RE.search(mp) or mb in _CLAUSE_BOUNDARY_SET:
            break
          if mb in _YAD_RELATIVE_SET:
            found_yad = True
            break
          m -= 1
        if found_yad:
          words.append(prev_bare)
          continue
      # Locative/pronominal arguments (`तत्र`, `ते`, `तेषु`, etc.) inside an adverbial `यथा`/`यदा`/`यदि`/`यावत्`
      # or non-`यत्र` relative clause (e.g. `यो हैनं तत्र अनुव्याहरेत्`, `यथा ते तत्र वर्तेरन्`, `यथा ते तेषु वर्तेरन्`).
      if prev_bare in ("तत्र", "ते", "तेषु", "तस्मिन्", "तस्याम्"):
        m = k - 1
        found_inner_yad = False
        while m >= limit:
          mb = _strip_marks_for_probe(flat[m][1].ref)
          mp = flat[m][1].prov or ""
          if _FINITE_VERB_PROV_RE.search(mp) or mb in ("इति", "अथ", "तथा", "तदा"):
            break
          if prev_bare == "तत्र" and mb in ("यत्र", "यत्रा"):
            break
          if mb in _YAD_RELATIVE_SET:
            if prev_bare == "तत्र" or mb in ("यथा", "यदा", "यदि", "यावत्"):
              found_inner_yad = True
            break
          if mb in _CLAUSE_BOUNDARY_SET and mb not in ("तत्र", "ते", "तेषु", "तस्मिन्", "तस्याम्"):
            break
          m -= 1
        if found_inner_yad:
          words.append(prev_bare)
          continue
      # Brāhmaṇa resumptive/appositive `तद्` right after a leading `यद्`-word across particles/enclitics
      # (e.g. `य᳓त् वै᳓ त᳓त् न᳓ रस᳓यते`, `सः यः सः प्रजापतिः वि अ᳓स्रंसत`, `तत् यत् तम् आ᳓ह`,
      # `ये ते एतेन रसेन उप आ᳓यन्`, `यानि अस्मात् तानि मिथुनानि उत् अ᳓क्रामन्`);
      # bare adjacent correlatives like `याः᳓ ताः᳓ मुञ्चति` or full-predicate `यत् ब्रह्म तत् वेद` still break.
      if prev_bare in ("तत्", "तद्", "ततः", "तम्") or prev_bare in _APPOSITIVE_TAD_SET:
        m = k - 1
        hops = 0
        while m >= limit and hops < 3 and _strip_marks_for_probe(flat[m][1].ref) in _RESUMPTIVE_TAD_BRIDGE_SET:
          if _FINITE_VERB_PROV_RE.search(flat[m][1].prov or ""):
            break
          m -= 1
          hops += 1
        if m >= limit:
          lead = _strip_marks_for_probe(flat[m][1].ref)
          if lead in _YAD_RELATIVE_SET:
            if (
              (prev_bare == "ततः" and lead != "यतः")
              or (
                prev_bare in ("तत्", "तद्", "तम्")
                and not (m == k - 1 and lead in ("यत्", "यद्") and prev_bare in ("तत्", "तद्"))
              )
              or (prev_bare in _APPOSITIVE_TAD_SET and (m < k - 1 or idx_it - k >= 3))
            ):
              words.append(prev_bare)
              continue
      break
    # Skip indefinite relative phrases like `य᳓त् कि᳓म् चि᳓त्` / `यः᳓ क᳓श् चन᳓` / `य᳓त् कि᳓ञ् च`,
    # unless a correlative `तत्`/`तद्` immediately follows the verb (true `यत्किञ्चित् ... तत्` relative clause).
    has_following_correlative = (
      idx_it + 1 < len(flat)
      and _strip_marks_for_probe(flat[idx_it + 1][1].ref) in ("तत्", "तद्", "सः", "सा")
    )
    if (
      not has_following_correlative
      and prev_bare in _YAD_RELATIVE_SET
      and (
        any(
          _strip_marks_for_probe(flat[m][1].ref) in ("चित्", "चन")
          for m in range(k + 1, min(idx_it, k + 3))
        )
        or (
          k + 2 < idx_it
          and _KIM_INDEF_RE.match(_strip_marks_for_probe(flat[k + 1][1].ref))
          and _strip_marks_for_probe(flat[k + 2][1].ref) == "च"
        )
      )
    ):
      continue
    words.append(prev_bare)
  return words


@dataclasses.dataclass(frozen=True)
class CanonicalPadapathaBlock:
  """One canonical (non-``js_include``) ``पद-पाठः (यान्त्रिकः)`` block with its local context."""

  pp_summary: str
  pp_body: str
  mula: str
  vp: str
  commentaries: dict[str, str]


@dataclasses.dataclass(frozen=True)
class AuditFinding:
  """One diagnostic finding reported by :mod:`auditor`."""

  category: str
  path: str
  line: str
  detail: str = ""


@dataclasses.dataclass
class CorpusAuditReport:
  """Aggregated diagnostic audit results across one or more Markdown files or directory trees."""

  files_scanned: int = 0
  blocks_scanned: int = 0
  findings: list[AuditFinding] = dataclasses.field(default_factory=list)

  def counts(self) -> dict[str, int]:
    return dict(sorted(Counter(f.category for f in self.findings).items()))

  def by_category(self) -> dict[str, list[AuditFinding]]:
    grouped: dict[str, list[AuditFinding]] = defaultdict(list)
    for finding in self.findings:
      grouped[finding.category].append(finding)
    return dict(grouped)

  def to_dict(self) -> dict:
    return {
      "files_scanned": self.files_scanned,
      "blocks_scanned": self.blocks_scanned,
      "counts": self.counts(),
      "findings": [dataclasses.asdict(f) for f in self.findings],
    }

  def format_summary(self, *, max_per_category: int = 10) -> str:
    lines = [
      f"Files scanned: {self.files_scanned} | Canonical padapāṭha blocks: {self.blocks_scanned} | Findings: {len(self.findings)}",
    ]
    counts = self.counts()
    if not counts:
      lines.append("No findings.")
      return "\n".join(lines)
    lines.append("\nCounts by category:")
    for cat, cnt in counts.items():
      lines.append(f"  {cat}: {cnt}")
    if max_per_category > 0:
      grouped = self.by_category()
      for cat, items in sorted(grouped.items()):
        lines.append(f"\n--- {cat} ({len(items)}) ---")
        for it in items[:max_per_category]:
          suffix = f"  [{it.detail}]" if it.detail else ""
          lines.append(f"  {it.path}: {it.line}{suffix}")
        if len(items) > max_per_category:
          lines.append(f"  ... ({len(items) - max_per_category} more)")
    return "\n".join(lines)


def _strip_js_includes(text: str) -> str:
  spans = find_js_include_spans(text)
  if not spans:
    return text
  parts: list[str] = []
  last = 0
  for a, b in sorted(spans):
    if a > last:
      parts.append(text[last:a])
    if b > last:
      last = b
  parts.append(text[last:])
  return "".join(parts)


def _strip_marks_for_probe(s: str) -> str:
  return re.sub(r"[᳓᳙॒᳜॑᳚᳛\-*~\[\]|]", "", s)


def _stem_probes(ar: str, ref: str) -> list[str]:
  probes: set[str] = set()
  for raw in (ar, ref):
    w = _strip_marks_for_probe(raw)
    w = re.sub(r"[ःम्न्]$", "", w)
    if len(w) >= 3:
      probes.add(w[: min(len(w), 5)])
      if len(w) >= 5:
        probes.add(w[:4])
    elif len(w) >= 2:
      probes.add(w)
  return sorted(probes, key=len, reverse=True)


def _commentator_keys_from_title(title: str) -> list[str]:
  keys: list[str] = []
  if "हरदत्त" in title:
    keys.append("हरदत्तः")
  if "भास्कर" in title and "विनियोग" not in title and "अवतारिका" not in title:
    keys.append("भास्करः")
  if "सायण" in title and "विनियोग" not in title:
    keys.append("सायणः")
  if "रङ्ग" in title:
    keys.append("रङ्गरामानुजः")
  if "शङ्कर" in title or "शंकर" in title:
    keys.append("शङ्करः")
  return keys


def _needed_commentators(cited: str) -> list[str]:
  if cited == "हरदत्त-सायणौ":
    return ["हरदत्तः", "सायणः"]
  if cited in ("भास्कर-सायणौ", "सायण-भास्करौ"):
    return ["भास्करः", "सायणः"]
  if cited == "भास्कर-रामानुजौ":
    return ["भास्करः", "रङ्गरामानुजः"]
  if cited == "भट्टभास्करः":
    return ["भास्करः"]
  return [cited]


def extract_canonical_padapatha_blocks(
  markdown_text: str,
  *,
  paired_vp_text: str | None = None,
  summary_include_substring: str | None = None,
) -> list[CanonicalPadapathaBlock]:
  """Extract canonical (non-``js_include``) ``पद-पाठः (यान्त्रिकः)`` blocks with surrounding ``मूलम्``, ``विश्वास-प्रस्तुतिः``, and commentaries."""
  own_txt = _strip_js_includes(markdown_text)
  blocks = details_common.parse_details(own_txt, skip_js_includes=False, leaves_only=True)
  vp_paired_clean: str | None = None
  if paired_vp_text is not None:
    vp_body = re.sub(r"^\+\+\+.*?\+\+\+\s*", "", paired_vp_text, flags=re.S)
    vp_paired_clean = _strip_js_includes(vp_body).strip()

  results: list[CanonicalPadapathaBlock] = []
  for idx, m in enumerate(blocks):
    summ = m.title
    if not PP_SUMMARY_RE.match(summ):
      continue
    if summary_include_substring and summary_include_substring not in summ:
      continue
    pp_body = m.body_raw
    pp_shAkha = reconciler.parse_padapatha_header(summ)[0]
    mula = ""
    mula_fallback = ""
    vp = vp_paired_clean
    seen_prior_pp = False
    lookback = 12 if pp_shAkha is not None else 6
    for j in range(idx - 1, max(-1, idx - lookback), -1):
      if "\n##" in own_txt[blocks[j].end : m.start]:
        break
      ps = blocks[j].title
      if ps.startswith("मूलम्"):
        if not seen_prior_pp:
          if "विस्वर" in ps:
            if not mula_fallback:
              mula_fallback = blocks[j].body
          elif not mula:
            mula = blocks[j].body
      elif "विश्वास-प्रस्तुतिः" in ps and vp is None:
        vp = blocks[j].body
        if seen_prior_pp:
          break
      elif PP_SUMMARY_RE.match(ps):
        if pp_shAkha is not None and vp is None:
          seen_prior_pp = True
          continue
        break
    if not mula:
      mula = mula_fallback

    comms: dict[str, str] = {}
    for j in range(idx + 1, min(len(blocks), idx + 12)):
      ns = blocks[j].title
      if ns.startswith("मूलम्") or "विश्वास-प्रस्तुतिः" in ns or PP_SUMMARY_RE.match(ns):
        break
      body = blocks[j].body
      for ckey in _commentator_keys_from_title(ns):
        comms[ckey] = (comms.get(ckey, "") + "\n" + body).strip()

    results.append(
      CanonicalPadapathaBlock(
        pp_summary=summ,
        pp_body=pp_body,
        mula=mula,
        vp=vp or "",
        commentaries=comms,
      )
    )
  return results


def audit_vp_file_for_tiikaa_includes(vp_text: str, *, path: str = "") -> list[AuditFinding]:
  """Flag ``vishvAsa-prastutiH/`` files that ``js_include`` a ``sarvASh_TIkAH/`` file or embed ``पद-पाठः (यान्त्रिकः)``."""
  findings: list[AuditFinding] = []
  for blk in include_seeker.parse_js_includes(vp_text, recursive=True, require_url=True):
    if "/sarvASh_TIkAH/" in blk.url:
      findings.append(AuditFinding("vp_includes_tiikaa", path, blk.url, "VP file js_includes sarvASh_TIkAH"))
  if not findings and "पद-पाठः (यान्त्रिकः" in vp_text:
    findings.append(AuditFinding("vp_includes_tiikaa", path, "पद-पाठः (यान्त्रिकः)", "VP file contains padapatha block"))
  return findings


def _has_external_ek_vp_include(vp_text: str) -> bool:
  """Return True if ``vp_text`` ``js_include``s a ``vishvAsa-prastutiH`` outside ``ekAgnikANDam/``."""
  for blk in include_seeker.parse_js_includes(vp_text, recursive=True, require_url=True):
    if "/vishvAsa-prastutiH/" in blk.url and "ekAgnikANDam/" not in blk.url:
      return True
  return False


def _check_provenance_guards(
  it,
  ln: str,
  recent_bare_words: Sequence[str],
  path: str,
  counter: VedicCorpusCounter | None,
  *,
  same_clause_bare_words: Sequence[str] | None = None,
  block_preceding_bare_words: Sequence[str] | None = None,
  prev_bare: str = "",
  next_bare: str = "",
  next_accented: bool = False,
) -> list[AuditFinding]:
  """Run known-antipattern, weak RV/AV override, and optional corpus-counter provenance checks."""
  findings: list[AuditFinding] = []
  prov = it.prov or ""
  old_w = it.ar.strip("* ")
  new_w = it.ref.strip("* ")
  new_bare = _strip_marks_for_probe(new_w)

  # Known false-svara antipatterns (work both offline and with counter).
  if new_bare == "हिंसीः" and SVARA_MARK_RE.search(new_w):
    if (
      "*SB-M*-15" in prov
      or "*SB-K*-32" in prov
      or ("मा" in recent_bare_words and ("८.१.६६" in prov or not SUTRA_REF_RE.search(prov)))
    ):
      findings.append(
        AuditFinding(
          "known_false_svara_antipattern",
          path,
          ln,
          "prohibitive मा ... हिंसीः takes पा॰ ८.१.२८ अनुदात्तम् (not *SB-M*-15/*SB-K*-32 or पा॰ ८.१.६६)",
        )
      )
  if new_bare.startswith("दीप्यमान") and (
    re.search(rf"दीप्य{US_UDATTA}मान", new_w) or "३.१.६७" in prov or "यक्" in prov
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "दीप् takes दिवादि श्यन् पा॰ ३.१.६९ (दी᳓प्यमान), not passive यक् पा॰ ३.१.६७",
      )
    )

  if (
    _KAN_PROV_RE.search(prov)
    and "३.१.३" in prov
    and "६.१.१९७" not in prov
    and "न पा॰ ३.१.३" not in prov
    and "आद्युदात्त" not in prov
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "नित् कन् suffix is ādyudātta by पा॰ ६.१.१९७ (or svārthe कः पा॰ ५.३.७० + ३.१.३), not bare कन् + पा॰ ३.१.३",
      )
    )

  if (
    "६.१.१९३" in prov
    and "न पा॰ ६.१.१९३" not in prov
    and re.search(r"(?:रप्रत्यय|अरच्|(?<![अ-औक-ह])कन्(?![अ-औक-ह])|ड्वुन्|घञ्)", prov)
    and not re.search(r"(?:ल्युट्|ल्यप्|ण्वुल्|णमुल्|तसिल्|त्रल्|तल्|थाल्|असिल्|कल्|यत्|व्यत्)", prov)
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "पा॰ ६.१.१९३ लिति applies only to लित् suffixes (ल्युट्/ल्यप्/ण्वुल्/णमुल्/तसिल्/त्रल्/तल्/थाल्), not रप्रत्यय/अरच्/कन्/ड्वुन्/घञ्",
      )
    )

  if not SVARA_MARK_RE.search(new_w) and "न पा॰ ८.१.३" not in prov and _AMREDITA_PROV_RE.search(prov):
    if new_bare in _AMREDITA_ENCLITIC_SET or (new_bare == "मा" and "८.१.१०" not in prov):
      findings.append(
        AuditFinding(
          "known_false_svara_antipattern",
          path,
          ln,
          f"Enclitic '{new_bare}' uses पा॰ ८.१.१८–२३ (or पा॰ ८.१.१० for मा मा), not plain पा॰ ८.१.३ āmreḍita",
        )
      )
    elif (
      "-" not in new_w
      and recent_bare_words
      and recent_bare_words[-1] != new_bare
      and "पूर्वकण्डिकान्त" not in prov
      and "पूर्ववाक्य" not in prov
      and not (len(recent_bare_words) >= 2 and recent_bare_words[-1] == "वा" and recent_bare_words[-2] == new_bare)
      and _VOWEL_CASE_TAIL_RE.sub("", recent_bare_words[-1]) != _VOWEL_CASE_TAIL_RE.sub("", new_bare)
    ):
      findings.append(
        AuditFinding(
          "known_false_svara_antipattern",
          path,
          ln,
          f"पा॰ ८.१.३ āmreḍita requires preceding repeated word, found '{recent_bare_words[-1]}' before '{new_bare}'",
        )
      )

  clause_words = same_clause_bare_words if same_clause_bare_words is not None else recent_bare_words
  if (
    it.vyat
    and "८.१.२८" in prov
    and not SVARA_MARK_RE.search(new_w)
    and "यद्" not in prov
    and "मुख्यवाक्य" not in prov
    and "८.१.६६" not in prov
    and "८.१.६४" not in prov
    and any(w in _YAD_RELATIVE_SET for w in clause_words)
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "Same-clause relative यद् blocks पा॰ ८.१.२८ nighāta (keep accent via पा॰ ८.१.६६ or वै/वाव पा॰ ८.१.६४)",
      )
    )

  if (
    "८.१.२८" in prov
    and not SVARA_MARK_RE.search(new_w)
    and ("लुट्" in prov or new_bare in _LUT_EXEMPT_FORMS or _LUT_FINITE_RE.search(new_bare))
    and "८.१.२९" not in prov
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "लुट् (periphrastic future / -तृ) is exempt from पा॰ ८.१.२८ nighāta by पा॰ ८.१.२९ न लुट्",
      )
    )

  if "८.१.५६" in prov and next_bare not in ("यत्", "यद्", "हि", "तु"):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        f"पा॰ ८.१.५६ यद्धितुपरं छन्दसि requires immediately following यत्/हि/तु (found '{next_bare}')",
      )
    )

  if (
    "८.१.२८" in prov
    and not SVARA_MARK_RE.search(new_w)
    and next_bare in ("चन", "चित्", "इव")
    and not next_accented
    and prev_bare not in _UPASARGA_BARE_SET
    and prev_bare != "निः"
    and "-" not in new_bare
    and "८.१.५७" not in prov
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        f"Verb without preceding गति keeps accent before '{next_bare}' by पा॰ ८.१.५७",
      )
    )
  elif "८.१.५७" in prov and (prev_bare in _UPASARGA_BARE_SET or prev_bare == "निः" or "-" in new_bare):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        f"पा॰ ८.१.५७ applies only without preceding गति (found '{prev_bare}' / '{new_bare}')",
      )
    )

  if _NAJ_62116_STEMS_RE.match(new_bare) and "६.२.१७२" in prov and "६.२.११६" not in prov:
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "नञ् + जर/मर/मित्र/मृत bahuvrīhi takes uttarapada-ādyudātta by पा॰ ६.२.११६, not पा॰ ६.२.१७२",
      )
    )

  if (
    ("६.१.१६८" in prov or "६.१.१७१" in prov)
    and SVARA_MARK_RE.search(new_w)
    and new_bare in _BLOCKED_61182_OBLIQUES
    and "६.१.१८२" not in prov
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        f"'{new_bare}' blocks पा॰ ६.१.१६८/१७१ case-ending shift by पा॰ ६.१.१८२ न गोश्वन्त्साववर्ण...",
      )
    )

  if "६.१.१७४" in prov and any(tok in new_bare for tok in ("बन्ध्व", "भू", "धू")) and "६.१.१७५" not in prov:
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "ऊङ्/root stems block पा॰ ६.१.१७४ by पा॰ ६.१.१७५ नोङ्धात्वोः (taking पा॰ ८.२.४ svarita)",
      )
    )

  if not SVARA_MARK_RE.search(new_w) and "८.१.७२" in prov and "८.१.७३" not in prov:
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "Unaccented co-referential vocative after initial vocative uses पा॰ ८.१.७३ / ८.१.१९, not पा॰ ८.१.७२",
      )
    )

  if SVARA_MARK_RE.search(new_w) and "८.१.७०" in prov and "कर्मप्रवचनीय" not in prov:
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        "पा॰ ८.१.७० गतिर्गतौ de-accents the preceding गति, never restores an accent",
      )
    )

  prov_head_8128 = prov.split(";", 1)[0]
  if (
    SVARA_MARK_RE.search(new_w)
    and "८.१.२८" in prov_head_8128
    and "अनुदात्त" in prov_head_8128
    and not any(neg in prov_head_8128 for neg in ("अप्रवृत्त", "अपवाद", "निषेध", "न पा॰", "अभाव", "शप्"))
  ):
    findings.append(
      AuditFinding(
        "known_false_svara_antipattern",
        path,
        ln,
        f"'{new_w}' carries an accent despite citing तिङन्तम् अनुदात्तम् पा॰ ८.१.२८",
      )
    )

  if "फि॰ १.१" in prov_head_8128:
    phit_syls, phit_mks = reconciler.syllables_with_marks(new_w)
    if "-" not in new_w and (
      new_bare in _UNAMBIGUOUS_MAIN_CLAUSE_VERBS
      or (
        len(phit_syls) >= 3
        and new_bare.endswith(("ामसि", "ीमसि", "ुमसि", "ामहे", "ीमहे", "ुमहे", "द्महे", "स्महे", "ावहे", "ीवहे", "ध्वे", "सिषम्"))
      )
    ):
      findings.append(
        AuditFinding(
          "known_false_svara_antipattern",
          path,
          ln,
          f"फि॰ १.१ (प्रातिपदिकान्तोदात्तः) misapplied to finite verb '{new_w}'",
        )
      )
    else:
      acc_pos = [k for k, mk in enumerate(phit_mks) if mk]
      if len(phit_syls) >= 2 and acc_pos == [0]:
        findings.append(
          AuditFinding(
            "known_false_svara_antipattern",
            path,
            ln,
            f"'{new_w}' is ādyudātta, contradicting फिषोऽन्त उदात्तः फि॰ १.१",
          )
        )

  if (
    ("८.१.६६" in prov or ("८.१.२८" in prov and "तिङन्त" in prov))
    and "न तिङन्त" not in prov
    and (
      new_bare == "अस्यै"
      or (
        new_bare == "अस्य"
        and "८.१.२८" in prov
        and ("२.४.३२" in prov or bool(re.search(r"\*(?:RV|TS|AV|MS|SB-[KM])\*-[1-9]\d{2,}", prov)))
      )
      or _NON_TINANTA_CASE_TAIL_RE.search(new_bare)
      or any(k in prov for k in ("शतृ", "शानच्", "फि॰", "प्रातिपदिक"))
    )
  ):
    findings.append(
      AuditFinding(
        "non_tinanta_8128_8166",
        path,
        ln,
        f"'{new_w}' appears nominal/participle/pronoun rather than a तिङन्तम् for पा॰ ८.१.२८ / ८.१.६६",
      )
    )

  if (
    "८.१.६६" in prov
    and SVARA_MARK_RE.search(new_w)
    and not any(tok in prov for tok in ("८.१.२८", "८.१.५९", "८.१.६४", "मुख्यवाक्य", "अनेकाख्यात", "चवायोग"))
  ):
    if (
      it.vyat
      and not any(w in _YAD_RELATIVE_SET for w in clause_words)
      and "च" not in clause_words
      and "वा" not in clause_words
    ):
      findings.append(
        AuditFinding(
          "known_false_svara_antipattern",
          path,
          ln,
          "पा॰ ८.१.६६ arrow without same-clause यद्-word (preceding finite verb already closed clause)",
        )
      )
    elif (
      not it.vyat
      and block_preceding_bare_words is not None
      and "पादादि" not in prov
      and not any(
        w in _YAD_RELATIVE_SET or w.startswith(("यद", "यद्", "याव")) or w in ("च", "वा")
        for w in block_preceding_bare_words
      )
    ):
      findings.append(
        AuditFinding(
          "non_arrow_8166_without_yad",
          path,
          ln,
          "पा॰ ८.१.६६ cited on direct bullet with no preceding यद्-word or च/वा in this block",
        )
      )

  corpus_mentions = [(m.group(1), m.group(2)) for m in _TAG_TOKEN_RE.finditer(prov)]
  if not corpus_mentions:
    return findings
  mentioned_corpora = {c for c, _ in corpus_mentions}

  if (
    it.vyat
    and mentioned_corpora <= _RV_AV_ONLY_SET
    and not SUTRA_REF_RE.search(prov)
    and not DASH_COMM_RE.search(prov)
    and not any(tok in prov for tok in ("Weber", "श्रीधरादि", "मते"))
  ):
    is_weak = False
    detail = ""
    if counter is not None:
      yv_old = {c: counter.count_with_stem(old_w, c, allow_stem=True)[1] for c in _YV_CORPORA}
      yv_pos = {c: v for c, v in yv_old.items() if v > 0}
      if yv_pos:
        is_weak = True
        detail = f"RV/AV-only non-Paninian override against YV-attested {old_w} ({yv_pos})"
    elif all(cnt is None or int(cnt) <= 2 for _, cnt in corpus_mentions):
      is_weak = True
      detail = f"RV/AV-only weak non-Paninian override on {old_w}"
    if is_weak:
      findings.append(AuditFinding("weak_rv_av_override", path, ln, detail))

  if counter is None:
    return findings

  if it.vyat:
    seen_bare: set[str] = set()
    for corp, cnt in corpus_mentions:
      if cnt is not None or corp in seen_bare:
        continue
      seen_bare.add(corp)
      _, new_stem = counter.count_with_stem(new_w, corp, allow_stem=True)
      old_exact, old_stem = counter.count_with_stem(old_w, corp, allow_stem=True)
      if new_stem == 0 and old_stem > 0:
        findings.append(
          AuditFinding(
            "false_corpus_citation",
            path,
            ln,
            f"*{corp}*: NEW={new_w} unattested (0) while OLD={old_w} attested ({old_exact}/{old_stem})",
          )
        )
  elif (
    not SUTRA_REF_RE.search(prov)
    and "अनाम्नातम्" not in prov
    and "Weber" not in prov
    and "श्रीधरादि" not in prov
    and not re.search(r"-[1-9]|/[1-9]", prov)
    and all(
      counter.count(new_w, corp) == 0 and counter.count_with_stem(new_w, corp, allow_stem=True)[1] == 0
      for corp in mentioned_corpora
    )
  ):
    yv_hits = {c: counter.count(new_w, c) for c in _YV_CORPORA}
    yv_pos = {c: v for c, v in yv_hits.items() if v > 0}
    if yv_pos:
      findings.append(
        AuditFinding(
          "missing_yv_corpus_counts",
          path,
          ln,
          f"cited={sorted(mentioned_corpora)} all 0 for {new_w}, attested in YV={yv_pos}",
        )
      )

  return findings


def audit_padapatha_markdown(
  markdown_text: str,
  *,
  path: str = "",
  paired_vp_text: str | None = None,
  include_validator_issues: bool = True,
  include_reconciler_diffs: bool = False,
  is_ekAgnikANDam: bool | None = None,
  counter: VedicCorpusCounter | None = None,
  summary_include_substring: str | None = None,
) -> tuple[list[AuditFinding], int]:
  """Audit all canonical ``पद-पाठः (यान्त्रिकः)`` blocks in ``markdown_text``.

  Returns ``(findings, blocks_scanned)``.
  """
  findings: list[AuditFinding] = []
  blocks = extract_canonical_padapatha_blocks(
    markdown_text,
    paired_vp_text=paired_vp_text,
    summary_include_substring=summary_include_substring,
  )

  if include_validator_issues:
    if summary_include_substring:
      # Validate only matching recension blocks when summary filtering is active.
      for blk in blocks:
        val_issues = validator.validate_padapatha_block(blk.pp_summary, blk.pp_body, blk.mula)
        for iss in val_issues:
          findings.append(AuditFinding("validator_issue", path, iss.line or iss.kind, f"{iss.kind}: {iss.message}"))
    else:
      if paired_vp_text is not None:
        val_issues = validator.validate_paired_vp_and_tk(paired_vp_text, markdown_text)
      else:
        val_issues = validator.validate_accented_markdown(markdown_text)
      for iss in val_issues:
        findings.append(AuditFinding("validator_issue", path, iss.line or iss.kind, f"{iss.kind}: {iss.message}"))

  if include_reconciler_diffs:
    if paired_vp_text is not None:
      new_vp, logs = reconciler.reconcile_vprastuti_and_tiikaa_texts(paired_vp_text, markdown_text)
      if new_vp != paired_vp_text:
        findings.append(AuditFinding("reconciler_diff", path, f"{len(logs)} VP ops", "; ".join(logs[:3])))
    elif "विश्वास-प्रस्तुतिः" in markdown_text:
      new_md, logs = reconciler.reconcile_markdown_blocks(markdown_text)
      if new_md != markdown_text:
        findings.append(AuditFinding("reconciler_diff", path, f"{len(logs)} inline VP ops", "; ".join(logs[:3])))

  norm_path = path.replace(os.sep, "/")
  check_ek = is_ekAgnikANDam if is_ekAgnikANDam is not None else (
    "/ekAgnikANDam/" in norm_path or norm_path.startswith("ekAgnikANDam/")
  )
  if blocks and paired_vp_text and check_ek and _has_external_ek_vp_include(paired_vp_text):
    for blk in blocks:
      findings.append(
        AuditFinding(
          "redundant_ek_external_padapatha",
          path,
          blk.pp_summary,
          "ekAgnikANDam VP js_includes external mantra; move TIkA to target and remove yAntrika pada-pATha",
        )
      )
  for blk in blocks:
    inh_src = reconciler.get_inherited_padapatha_source(blk.pp_body)
    has_inherited_note = inh_src is not None
    if inh_src is not None and not re.search(r"\d", inh_src):
      findings.append(
        AuditFinding(
          "bare_inherited_padapatha_ref",
          path,
          f"(Non-differing pada-s from the almost identical {inh_src})",
          "Inherited padapāṭha reference must include finer location (e.g. TS-5.6.1, VS-M-12.56, AV-1.7.7), not a bare corpus name",
        )
      )
    pp_lines = [ln.strip() for ln in blk.pp_body.splitlines() if ln.strip().startswith("- ")]
    parsed = [(ln, parse_padapatha_items(ln)) for ln in pp_lines]
    flat = [(ln, its[0]) for ln, its in parsed if its]

    mula_us = accent.to_US_accents(blk.mula, pauses=r"[।॥,;]+") if blk.mula else ""
    mula_acc_chars = f"{US_UDATTA}{US_SVARITA}\u1cd8"
    mula_has_accents = bool(re.search(rf"[{mula_acc_chars}]", mula_us))
    comm_all_text = "\n".join(blk.commentaries.values())
    vp_plain = _strip_marks_for_probe(re.sub(r"\+\+\+.*?\+\+\+", " ", blk.vp))

    for idx_it, (ln, it) in enumerate(flat):
      prov = it.prov
      if has_inherited_note and not prov:
        continue
      ar = it.ar
      ref = it.ref
      is_arrow = it.vyat

      # 1. Commentator attribution checks (skipping explicit quoted remarks / मते comparisons)
      if prov and '"' not in prov and "“" not in prov and "मते" not in prov:
        for dm in DASH_COMM_RE.finditer(prov):
          cited = dm.group(1)
          needed = _needed_commentators(cited)
          present = [c for c in needed if c in blk.commentaries]
          if len(present) < len(needed):
            findings.append(
              AuditFinding("commentator_missing_block", path, ln, f"cited={cited}, local={sorted(blk.commentaries)}")
            )
            continue
          combined = re.sub(r"स्वरू\S*", "", "\n".join(blk.commentaries[c] for c in present))
          probes = _stem_probes(ar, ref)
          sents = re.split(r"[।॥\n]+", combined)
          matched = [s.strip() for s in sents if any(p in s for p in probes)]
          if not any(STRICT_COMM_SVARA_RE.search(s) for s in matched):
            findings.append(
              AuditFinding("commentator_unstated_svara", path, ln, f"cited={cited}, probes={probes[:2]}")
            )

      # 2. पा॰ ८.२.४ svarita ᳙ placement check
      if "८.२.४" in prov and US_SVARITA in ref:
        m_sv = re.search(rf"([^\s{US_UDATTA}{US_SVARITA}\-]*){US_SVARITA}", ref)
        if m_sv:
          seg = m_sv.group(1)
          has_yan = bool(re.search(r"[यवरल][ािीुूृॄेैोौँंः]*$", seg))
          if not has_yan:
            findings.append(AuditFinding("svarita_824_placement", path, ln, f"svarita_seg={seg}"))

      # 3. False dual-udātta / ekādeśa boundary check
      if is_arrow and len(SVARA_MARK_RE.findall(ar)) >= 2:
        cur_bare = _strip_marks_for_probe(ref)
        nxt = flat[idx_it + 1][1] if idx_it + 1 < len(flat) else None
        if nxt is not None and cur_bare and not cur_bare.endswith("्"):
          nxt_bare = _strip_marks_for_probe(nxt.ref)
          if nxt_bare and nxt_bare[0] in "अआइईउऊऋॠएऐओऔ" and not SVARA_MARK_RE.search(nxt.ar):
            findings.append(
              AuditFinding("ekadesha_multi_accent_ar", path, ln, f"next={nxt.ar}->{nxt.ref}")
            )

      # 4a. Non-initial पा॰ ६.१.१९८ vocative candidate (skip when valid पा॰ ८.१.७२ follows initial vocative)
      prev_prov = flat[idx_it - 1][1].prov if idx_it > 0 else ""
      has_8172_after_init_voc = (
        "८.१.७२" in prov and idx_it > 0 and ("६.१.१९८" in prev_prov or "पादादि" in prev_prov)
      )
      at_voc_boundary = idx_it == 0
      if (
        idx_it > 0
        and SVARA_MARK_RE.search(ref)
        and ("६.१.१९८" in prov or re.search(r"(?<!अ)पादादावामन्त्रित", prov) is not None)
        and not has_8172_after_init_voc
      ):
        # Quick check: does bare word start a line or follow a danda in mula or vp?
        bare_w = _strip_marks_for_probe(ref)
        stem = bare_w[:-1] if len(bare_w) >= 4 else bare_w
        src_bare = accent.strip_accents((blk.mula + "\n" + blk.vp).strip())
        stem_probe = stem[: min(len(stem), 4)]
        prev_bare_voc = _strip_marks_for_probe(flat[idx_it - 1][1].ref)
        at_voc_boundary = bool(
          prev_bare_voc in ("आह", "उवाच", "आहुः", "इति")
          or (stem_probe and re.search(rf"(?:^|[।॥\n]\s*){re.escape(stem_probe)}", src_bare))
        )
        if not at_voc_boundary:
          findings.append(AuditFinding("non_initial_61198_vocative", path, ln, f"idx={idx_it}"))

      # 4b. Possible missed vocative (0-accent ar -> accented ref, or non-arrow accented ref when mula/VP has unaccented form,
      #     while commentary has `हे ... <stem>` or VP has `<stem>!`)
      if SVARA_MARK_RE.search(ref):
        bare_w = _strip_marks_for_probe(ref)
        bare_syls, _ = reconciler.syllables_with_marks(bare_w)
        if len(bare_syls) >= 3:
          stem = re.sub(r"(?:ः|म्|न्)$", "", bare_w)
          if stem == bare_w and len(bare_w) > 3:
            stem = bare_w[:-1].rstrip("्")
        else:
          stem = re.sub(r"(?:ः|म्|न्)$", "", bare_w)
        unaccented_in_source = (
          (is_arrow and not SVARA_MARK_RE.search(ar))
          or (
            not is_arrow
            and idx_it > 0
            and bare_w
            and f"[[{bare_w}|{ref.strip('* ')}]]" in blk.vp
          )
          or (
            not is_arrow
            and idx_it > 0
            and mula_has_accents
            and stem
            and bool(re.search(rf"{re.escape(stem)}[^\s{mula_acc_chars}]*(?=\s|[।॥]|$)", mula_us))
            and not bool(re.search(rf"{re.escape(stem)}[^\s]*[{mula_acc_chars}]", mula_us))
          )
        )
        has_voc_prov = any(t in prov for t in ("आमन्त्रित", "६.१.१९८", "८.१.१९"))
        if (
          unaccented_in_source
          and len(bare_syls) >= 2
          and len(stem) >= 2
          and bare_w not in ("स्वाहा", "स्वधा", "वषट्", "नमः", "स्वस्ति")
          and (not has_voc_prov or (is_arrow and not at_voc_boundary))
          and re.search(
            rf"(?:(?:^|[\s\"'‘“(।॥])हे\s+{re.escape(stem[:-1] if len(stem) >= 4 else stem)}|(?:^|[\s\"'‘“(।॥]){re.escape(stem)}[^\s\[\]]*(?<!\[)!(?!\]))",
            comm_all_text + "\n" + blk.vp,
          )
        ):
          findings.append(AuditFinding("possible_missed_vocative", path, ln, f"stem={stem}"))

      # 5. MW-only / weak provenance arrow (neither counted corpus tag nor sūtra)
      if is_arrow and not CORPUS_COUNT_TAG_RE.search(prov) and not SUTRA_REF_RE.search(prov):
        findings.append(AuditFinding("mw_only_arrow", path, ln))

      # 6. Mūla independent svarita ᳙ misread as ᳓ in arrow `ar`
      if is_arrow and US_SVARITA in mula_us and US_UDATTA in ar and US_SVARITA not in ar:
        bare_ar = _strip_marks_for_probe(ar)
        if len(bare_ar) >= 3 and re.search(rf"{re.escape(bare_ar[:3])}[^\s]*{US_SVARITA}", mula_us):
          findings.append(AuditFinding("mula_svarita_misread", path, ln))

      # 7. False compound candidate (spaced in VP or inflected/enclitic first member on arrow)
      if "-" in ref:
        parts = ref.split("-")
        p0_bare = _strip_marks_for_probe(parts[0])
        p1_bare = _strip_marks_for_probe(parts[1]) if len(parts) > 1 else ""
        p1_probe = p1_bare[:-1] if len(p1_bare) >= 4 else p1_bare
        p0_root = re.sub(r"[ःम्न्]$", "", p0_bare)
        p0_tail = p0_root[1:] if len(p0_root) >= 2 and p0_root[0] in "अआइईउऊऋएऐओऔ" else ""
        vp_tokens = vp_plain.split()
        has_concat_tok = bool(
          len(p0_root) >= 2
          and len(p1_probe) >= 2
          and any(
            (
              p0_root in tok
              and p1_probe[: min(len(p1_probe), 4)] in tok[max(0, tok.find(p0_root) + len(p0_root) - 1) :]
            )
            or (
              p0_tail
              and re.search(
                rf"[ािीुूृेैोौ]{re.escape(p0_tail)}.{{0,2}}{re.escape(p1_probe[:3])}",
                tok,
              )
            )
            for tok in vp_tokens
          )
        )
        vp_spaced = bool(
          not has_concat_tok
          and p0_bare
          and p1_probe
          and len(p0_bare) >= 2
          and len(p1_probe) >= 2
          and re.search(rf"(?:^|\s){re.escape(p0_bare)}\s+{re.escape(p1_probe)}", vp_plain)
        )
        suspicious_p0 = bool(is_arrow and (_INFLECTED_P0_ENDINGS_RE.search(p0_bare) or p0_bare in _PARTICLE_P0_SET))
        if vp_spaced or suspicious_p0:
          findings.append(
            AuditFinding("false_compound_candidate", path, ln, f"vp_spaced={vp_spaced}, p0={p0_bare}")
          )

      # 8. Provenance guard checks (known antipatterns, weak RV/AV overrides, bare/missing YV citations)
      recent_bare = [_strip_marks_for_probe(flat[k][1].ref) for k in range(max(0, idx_it - 3), idx_it)]
      block_preceding_bare = [_strip_marks_for_probe(flat[k][1].ref) for k in range(idx_it)]
      clause_bare = _same_clause_preceding_words(flat, idx_it)
      prev_bare = _strip_marks_for_probe(flat[idx_it - 1][1].ref) if idx_it > 0 else ""
      next_ref = flat[idx_it + 1][1].ref if idx_it + 1 < len(flat) else ""
      next_bare = _strip_marks_for_probe(next_ref) if next_ref else ""
      next_accented = bool(next_ref and SVARA_MARK_RE.search(next_ref))
      new_tok = ref.strip("* ")
      prev_prov_gati = (flat[idx_it - 1][1].prov or "") if idx_it > 0 else ""
      if (
        idx_it > 0
        and not SVARA_MARK_RE.search(new_tok)
        and "८.१.७०" in prov
        and prev_bare in _UPASARGA_BARE_SET
        and SVARA_MARK_RE.search(flat[idx_it - 1][1].ref)
        and "कर्मप्रवचनीय" not in prev_prov_gati
        and "कर्मप्रवचनीय" not in prov
      ):
        findings.append(
          AuditFinding(
            "known_false_svara_antipattern",
            path,
            ln,
            f"पा॰ ८.१.७० गतिर्गतौ de-accents preceding गति ('{flat[idx_it - 1][1].ref}'), not '{(ar if is_arrow else ref).strip('* ')}'",
          )
        )
      # 9. External sandhi leaks, non-vocative पा॰ ८.१.१९ shapes, and unhyphenated dual-accent compounds
      bare_ref = _strip_marks_for_probe(new_tok)
      if (
        bare_ref
        and bare_ref not in _SANDHI_LEAK_SAFE
        and not (bare_ref == "छत्" and ("भर्त्सन" in prov or "निपात" in prov))
        and (bare_ref in _SANDHI_LEAK_EXACT or bare_ref.startswith(_SANDHI_LEAK_PREFIXES))
      ):
        findings.append(
          AuditFinding(
            "sandhi_leak_in_padapatha",
            path,
            ln,
            f"external sandhi form '{bare_ref}' leaked into padapāṭha (restore unsandhied pada)",
          )
        )
      prov_primary = prov.split(";", 1)[0]
      if (
        "८.१.१९" in prov_primary
        and "न पा॰ ८.१.१९" not in prov_primary
        and "२.१.२" not in prov_primary
        and bare_ref not in ("सम्राट्", "भगवति", "आङ्गिरसि", "सरस्वति", "भूमि", "शमि", "प्रवत्वति", "अरुन्धति")
      ):
        has_acc_8119 = bool(SVARA_MARK_RE.search(new_tok))
        is_bad_hal = bare_ref.endswith("्") and not bare_ref.endswith(("न्", "त्", "र्"))
        has_nonvoc_tail = bare_ref.endswith(_NONVOC_8119_ENDINGS) and not bare_ref.endswith("ान्ते")
        if has_acc_8119 or is_bad_hal or has_nonvoc_tail:
          findings.append(
            AuditFinding(
              "non_vocative_8119",
              path,
              ln,
              f"'{new_tok}' under पा॰ ८.१.१९ is accented or has non-vocative shape",
            )
          )
      if (
        "६.१.१९८" in prov_primary
        and "न पा॰ ६.१.१९८" not in prov_primary
        and "२.१.२" not in prov_primary
        and "मते" not in prov_primary
      ):
        _, syl_mks_198 = reconciler.syllables_with_marks(new_tok)
        non_initial_acc_198 = bool(syl_mks_198) and syl_mks_198[0] == "" and any(m != "" for m in syl_mks_198[1:])
        has_nonvoc_198_shape = (
          bare_ref in _NONVOC_61198_EXACT
          or (
            bare_ref.endswith(_NONVOC_61198_ENDINGS)
            and not bare_ref.endswith(("वति", "मति", "शमि", "भूमि", "अरुन्धति", "दम्पति", "ान्ते", "कर्मः"))
          )
        )
        if non_initial_acc_198 or has_nonvoc_198_shape:
          findings.append(
            AuditFinding(
              "non_vocative_61198",
              path,
              ln,
              f"'{new_tok}' under पा॰ ६.१.१९८ is not ādyudātta or has non-vocative shape",
            )
          )
      if (
        len(SVARA_MARK_RE.findall(new_tok)) >= 2
        and "-" not in new_tok
        and bare_ref not in ("वाव", "नक्तोषासा")
        and not bare_ref.endswith(("तवै", "टवै", "धवै"))
      ):
        findings.append(
          AuditFinding(
            "unhyphenated_dual_accent_compound",
            path,
            ln,
            f"multi-accent compound '{new_tok}' lacks compound hyphen",
          )
        )

      # 10. De-novo / वाक्यस्वर checks: accented गति + immediately following accented finite verb,
      #     and strictly non-pāda-initial accented unambiguous singular vocatives.
      if (
        (bare_ref in _UPASARGA_BARE_SET or bare_ref in ("निः", "दुः"))
        and SVARA_MARK_RE.search(new_tok)
        and "कर्मप्रवचनीय" not in prov
        and idx_it + 1 < len(flat)
      ):
        nxt_it = flat[idx_it + 1][1]
        nxt_tok = nxt_it.ref.strip("* ")
        nxt_bare_g = _strip_marks_for_probe(nxt_tok)
        nxt_prov_g = nxt_it.prov or ""
        if (
          SVARA_MARK_RE.search(nxt_tok)
          and "-" not in nxt_tok
          and nxt_bare_g not in _GATI_NEXT_NOUN_EXEMPT
          and not nxt_bare_g.endswith(("तिः", "न्तिः", "तः", "ता", "अन्तः", "अम्", "आम्", "आत्", "अस्य", "अतः", "इतः", "स्य", "भिः", "भ्यः", "षु", "सु", "आनि", "ईनि", "ऊनि", "आन्"))
          and (
            (
              _FINITE_VERB_PROV_RE.search(nxt_prov_g)
              and not any(k in nxt_prov_g for k in ("शतृ", "शानच्", "क्त", "कृत्", "प्रातिपदिक", "समास", "ल्युट्", "तिङः पर"))
            )
            or (
              bool(_GATI_VERB_FINITE_RE.search(nxt_bare_g))
              and not any(k in nxt_prov_g for k in ("शतृ", "शानच्", "क्त", "कृत्", "प्रातिपदिक", "समास", "ल्युट्", "आमन्त्रित"))
            )
          )
        ):
          # Ensure no explicit line/daṇḍa boundary separates the गति and verb in mula/vp.
          src_g = accent.strip_accents((blk.mula or blk.vp or "").strip())
          g_probe = bare_ref[:-1] if bare_ref.endswith(("ः", "म्", "त्", "न्")) and len(bare_ref) >= 2 else bare_ref
          n_probe = nxt_bare_g[: min(len(nxt_bare_g), 4)]
          sep_by_break = bool(
            src_g
            and g_probe
            and n_probe
            and re.search(rf"{re.escape(g_probe)}[^\n।॥]{{0,3}}[।॥\n]\s*{re.escape(n_probe)}", src_g)
          )
          if not sep_by_break:
            findings.append(
              AuditFinding(
                "gati_plus_accented_verb",
                path,
                ln,
                f"accented गति '{new_tok}' immediately precedes accented finite verb '{nxt_tok}' (violates पा॰ ८.१.२८ / ८.१.७१)",
              )
            )

      # 10b. Split गतिकृदन्त / prefixed-nominal compound: upasarga → **accented** before accented kṛdanta/nominal
      if (
        is_arrow
        and not SVARA_MARK_RE.search(ar)
        and SVARA_MARK_RE.search(new_tok)
        and bare_ref in _UPASARGA_BARE_SET
        and "कर्मप्रवचनीय" not in prov
        and idx_it + 1 < len(flat)
      ):
        nxt_it_sc = flat[idx_it + 1][1]
        nxt_tok_sc = nxt_it_sc.ref.strip("* ")
        nxt_bare_sc = _strip_marks_for_probe(nxt_tok_sc)
        nxt_prov_sc = nxt_it_sc.prov or ""
        if (
          SVARA_MARK_RE.search(nxt_tok_sc)
          and nxt_bare_sc not in _UPASARGA_BARE_SET
          and "तिङन्त" not in nxt_prov_sc
          and "८.१.२८" not in nxt_prov_sc
          and nxt_bare_sc not in ("एतत्", "यत्", "तत्", "न", "अहम्", "वयम्", "इति", "हि", "इदम्", "अस्मान्", "सर्वे")
        ):
          if any(tag in nxt_prov_sc for tag in ("८.१.६६", "८.१.३०", "८.१.३४", "८.१.५६")):
            findings.append(
              AuditFinding(
                "gati_plus_accented_verb",
                path,
                ln,
                f"upasarga arrow '{ar} → {new_tok}' before accented subordinate verb '{nxt_tok_sc}' violates पा॰ ८.१.७१ तिङि चोदात्तवति",
              )
            )
          else:
            _BOUND_KRDANTA_RE = re.compile(
              r"^(?:वेशन|पारण|तरण|विदान|जिगीवा|आन[ःम्]|वेशया[म्न्]|शीर्य|स्याः|मृत[ःम्ैा]|रराण|स्तृण|छिन्न|उदर्य|वास्य|वादयाम्|रोचयाम्)"
              r"|(?:उप-?विश्य|परि-?इत्य|परा-?मृश्य|विश्य|इत्य|शीर्य|ख्याय|धाय)$"
            )
            is_bound_krdanta = bool(
              _BOUND_KRDANTA_RE.search(nxt_bare_sc)
              or any(k in nxt_prov_sc for k in ("ल्यप्", "आम्-प्रत्यय", "३.१.३५", "क्तः"))
            )
            if not is_bound_krdanta and counter is not None:
              joined_cand = f"{bare_ref}-{nxt_tok_sc}"
              for cp_sc in ("TS", "RV", "TB", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "MS"):
                if counter.count(joined_cand, cp_sc) > 0:
                  is_bound_krdanta = True
                  break
            if is_bound_krdanta:
              findings.append(
                AuditFinding(
                  "split_upasarga_krdanta_compound",
                  path,
                  ln,
                  f"upasarga arrow '{ar} → {new_tok}' before accented '{nxt_tok_sc}' likely splits a single गतिकृदन्त/prefixed compound ('{bare_ref}-{nxt_tok_sc}', पा॰ ६.२.१३९)",
                )
              )

      # 10c. Devanagari ङ्/ड् OCR confusion in padapāṭha bullets (e.g. पष्ठ-ङ्वा᳓ट्, पष्ठवाङ्, तुर्यवाङ्, अनङ्वान्)
      _BAD_NG_FOR_D_RE = re.compile(
        r"(?:पष्ठ-?वाङ्|पष्ठ-?ङ्|दित्य-?वाङ्|तुर्य-?वाङ्|तुरी-?वाङ्|श्वेत-?वाङ्|हव्य-?वाङ्|कव्य-?वाङ्|अनङ्व|वि-?राङ्|सम्-?राङ्|स्व-?राङ्|भ्रात्ङ्व)"
      )
      _OK_NG_STEMS = (
        "प्राङ्", "प्रत्यङ्", "उदङ्", "तिर्यङ्", "अर्वाङ्", "सम्यङ्", "न्यङ्", "अपाङ्", "पराङ्", "अधराङ्",
        "सध्र्यङ्", "सदृङ्", "दध्र्यङ्", "अन्वाङ्", "अभ्याङ्", "अध्याङ्", "सध्रीङ्", "प्रतीङ्", "समीङ्",
        "अवाङ्", "विश्वङ्", "विष्ङ्", "वृङ्धि", "अङ्धि", "युङ्धि", "भङ्धि", "वृङ्ध्व", "अङ्ध्व", "युङ्ध्व",
      )
      if "ङ्" in bare_ref and (
        _BAD_NG_FOR_D_RE.search(bare_ref)
        or (
          re.search(r"ङ्[^कखगघङनमणञ\s]", bare_ref)
          and not any(ok in bare_ref for ok in _OK_NG_STEMS)
        )
      ):
        findings.append(
          AuditFinding(
            "suspicious_ng_for_d_ocr",
            path,
            ln,
            f"suspicious 'ङ्' in '{new_tok}' (likely Devanagari ड्/ङ् OCR confusion)",
          )
        )

      if is_arrow:
        from doc_curation.sanskrit.accent.shatapatha_solver import _is_dual_accent_word
        n_old_acc = sum(1 for ch in ar if ch in ("\u1cd3", "\u1cd9"))
        n_new_acc = sum(1 for ch in new_tok if ch in ("\u1cd3", "\u1cd9"))
        if (
          n_old_acc == 2
          and n_new_acc < 2
          and _is_dual_accent_word(ar)
          and not any(tag in prov for tag in ("आमन्त्रित", "६.१.१९८", "८.१.१९", "समाहारद्वन्द्व"))
          and (
            "अनेकोदात्त" in prov
            or not any(bare_ref.startswith(ex) for ex in ("इन्द्राग्नी", "रायस्पोष", "ओषधिवनस्पत"))
          )
        ):
          findings.append(
            AuditFinding(
              "false_dual_accent_strip",
              path,
              ln,
              f"'{ar} → {new_tok}' strips legal dual-udātta (पा॰ ६.२.१४०–१४१ देवताद्वन्द्व/वनस्पत्यादि)",
            )
          )
        if (
          n_old_acc == 2
          and n_new_acc == 1
          and "-" in ar
          and bare_ref in ("आउत", "आयन्", "सुवर्गताः", "इडस्पदे", "इळस्पदे")
        ):
          findings.append(
            AuditFinding(
              "false_compound_two_padas",
              path,
              ln,
              f"'{ar} → {new_tok}' falsely clubs two separate accented padas into a compound",
            )
          )

      if (
        idx_it > 0
        and bare_ref in _PURE_VOC_SG_SET
        and SVARA_MARK_RE.search(new_tok)
        and "६.१.१९८" not in prov
        and "८.१.७२" not in prov
        and "८.१.१९" not in prov
        and "पादादि" not in prov
        and "वाक्यादि" not in prov
        and prev_bare not in ("आह", "उवाच", "आहुः", "इति")
      ):
        src_v = accent.strip_accents((blk.mula or blk.vp or "").strip())
        v_probe = bare_ref[:-1] if len(bare_ref) >= 4 else bare_ref
        v_probe = v_probe[: min(len(v_probe), 4)]
        init_pat = rf"(?:^|[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?){re.escape(v_probe)}"
        n_init = len(re.findall(init_pat, src_v)) if (src_v and v_probe) else 0
        at_line_start = False
        if n_init > 0:
          n_all = len(re.findall(re.escape(v_probe), src_v))
          if n_init >= n_all:
            at_line_start = True
          else:
            prev_core = re.sub(r"[ःम्न्]$", "", prev_bare)
            prev_tail = prev_core[-2:] if len(prev_core) >= 2 else prev_core
            if prev_tail and re.search(
              rf"{re.escape(prev_tail)}[^\n।॥]{{0,5}}[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?{re.escape(v_probe)}",
              src_v,
            ):
              at_line_start = True
        if not at_line_start:
          findings.append(
            AuditFinding(
              "non_initial_accented_vocative",
              path,
              ln,
              f"non-pāda-initial accented vocative '{new_tok}' (expected anudātta by पा॰ ८.१.१९)",
            )
          )

      if (
        idx_it > 0
        and "-" not in new_tok
        and bare_ref in _UNAMBIGUOUS_MAIN_CLAUSE_VERBS
        and SVARA_MARK_RE.search(new_tok)
        and not any(
          k in prov
          for k in (
            "शतृ", "शानच्", "क्त", "कृत्", "प्रातिपदिक", "समास", "ल्युट्", "आमन्त्रित",
            "८.१.६६", "८.१.३०", "८.१.३१", "८.१.३२", "८.१.३३", "८.१.३४", "८.१.३५", "८.१.३६",
            "८.१.३८", "८.१.४७", "८.१.५१", "८.१.५६", "८.१.५७", "८.१.५८", "८.१.५९",
            "८.१.६३", "८.१.६४", "८.१.६५", "८.१.७२", "८.१.२९",
            "वाक्याद", "पादाद", "तिङः", "अप्रवृत्त", "चवायोग", "प्रश्ने", "नञ्",
          )
        )
        and prev_bare not in _UPASARGA_BARE_SET
        and prev_bare not in ("निः", "दुः")
        and prev_bare not in _PURE_VOC_SG_SET
        and prev_bare not in _UNAMBIGUOUS_MAIN_CLAUSE_VERBS
        and "आमन्त्रित" not in prev_prov_gati
        and "तिङन्त" not in prev_prov_gati
        and next_bare not in ("इव", "चन", "चित्", "यत्", "यद्", "हि", "तु")
        and not any(w in _MAIN_VERB_SUBORD_TRIGGERS for w in clause_bare)
      ):
        src_mv = accent.strip_accents((blk.mula or blk.vp or "").strip())
        mv_probe = bare_ref[: min(len(bare_ref), 4)]
        mv_init_pat = rf"(?:^|[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?){re.escape(mv_probe)}"
        n_mv_init = len(re.findall(mv_init_pat, src_mv)) if (src_mv and mv_probe) else 0
        mv_at_start = False
        if n_mv_init > 0:
          n_mv_all = len(re.findall(re.escape(mv_probe), src_mv))
          if n_mv_init >= n_mv_all:
            mv_at_start = True
          else:
            prev_core_mv = re.sub(r"[ःम्न्]$", "", prev_bare)
            prev_tail_mv = prev_core_mv[-2:] if len(prev_core_mv) >= 2 else prev_core_mv
            if prev_tail_mv and re.search(
              rf"{re.escape(prev_tail_mv)}[^\n।॥]{{0,5}}[।॥\n]\s*[-+]?(?:\+\+\+\([^)]*\)\+\+\+\s*)?{re.escape(mv_probe)}",
              src_mv,
            ):
              mv_at_start = True
        if not mv_at_start:
          findings.append(
            AuditFinding(
              "main_clause_accented_verb",
              path,
              ln,
              f"non-pāda-initial main-clause accented finite verb '{new_tok}' (expected anudātta by पा॰ ८.१.२८)",
            )
          )

      findings.extend(
        _check_provenance_guards(
          it,
          ln,
          recent_bare,
          path,
          counter,
          same_clause_bare_words=clause_bare,
          block_preceding_bare_words=block_preceding_bare,
          prev_bare=prev_bare,
          next_bare=next_bare,
          next_accented=next_accented,
        )
      )

  if "यान्त्रिकः" in markdown_text and ("पद-पाठः" in markdown_text or "पदपाठः" in markdown_text):
    try:
      from doc_curation_projects.veda.dedup import commentary_merger as _cm
    except Exception:
      _cm = None
    if _cm is not None:
      for u_ttl, u_action, u_info in _cm.find_uncompacted_variant_padapathas(
        markdown_text,
        file_path=path,
        summary_include_substring=summary_include_substring,
      ):
        if u_action == "prune":
          detail = (
            f"redundant with sibling canonical padapāṭha (reason={u_info.get('reason')}); "
            "run prune_redundant_mechanical_padapathas"
          )
        else:
          detail = (
            f"near-identical to sibling canonical padapāṭha ({u_info.get('ref')}, "
            f"{u_info.get('copied')}/{u_info.get('total')} matching padas); "
            "run compact_variant_mechanical_padapathas"
          )
        findings.append(AuditFinding("uncompacted_variant_padapatha", path, u_ttl, detail))
      for mm in _cm.find_canon_padapatha_split_mismatches_in_markdown(
        markdown_text,
        summary_include_substring=summary_include_substring,
      ):
        c_str = " | ".join(mm["canon_padas"])  # type: ignore[arg-type]
        y_str = " + ".join(mm["yantrika_padas"])  # type: ignore[arg-type]
        findings.append(
          AuditFinding(
            "canon_padapatha_split_mismatch",
            path,
            f"{mm['title']}: {c_str} ≠ {y_str}",
            f"sibling {mm['canon_title']} (ratio={mm['ratio']}, join_sim={mm['join_sim']}) splits differently; align with canonical padapāṭha",
          )
        )

  return findings, len(blocks)


def _paired_vp_path(tk_path: str) -> str | None:
  if "/sarvASh_TIkAH/" in tk_path:
    vp = tk_path.replace("/sarvASh_TIkAH/", "/vishvAsa-prastutiH/")
    if os.path.exists(vp):
      return vp
  return None


def audit_directory_trees(
  roots: Sequence[str],
  *,
  include_validator_issues: bool = True,
  include_reconciler_diffs: bool = False,
  check_vp_tiikaa_includes: bool = True,
  base_dir: str | None = None,
  counter: VedicCorpusCounter | None = None,
  summary_include_substring: str | None = None,
) -> CorpusAuditReport:
  """Walk ``roots`` and audit all Markdown files containing canonical ``पद-पाठः (यान्त्रिकः)`` blocks."""
  report = CorpusAuditReport()
  seen: set[str] = set()
  for root in roots:
    if not os.path.exists(root):
      continue
    if os.path.isfile(root):
      candidates = [root]
    else:
      candidates = []
      for dp, _, fns in os.walk(root):
        for fn in sorted(fns):
          if fn.endswith(".md"):
            candidates.append(os.path.join(dp, fn))
    for path in candidates:
      ap = os.path.abspath(path)
      if ap in seen:
        continue
      seen.add(ap)
      rel = os.path.relpath(ap, base_dir) if base_dir else ap
      with open(ap, encoding="utf-8", errors="ignore") as f:
        txt = f.read()

      if "/vishvAsa-prastutiH/" in ap:
        if check_vp_tiikaa_includes:
          report.findings.extend(audit_vp_file_for_tiikaa_includes(txt, path=rel))
        norm_ap = ap.replace(os.sep, "/")
        if "/ekAgnikANDam/vishvAsa-prastutiH/" in norm_ap and _has_external_ek_vp_include(txt):
          report.findings.append(
            AuditFinding(
              "redundant_ek_external_wrapper",
              rel,
              "js_include",
              "ekAgnikANDam VP js_includes external mantra; delete wrapper pair and replace host refs",
            )
          )
        continue

      if "पद-पाठः (यान्त्रिकः" not in txt:
        continue

      vp_path = _paired_vp_path(ap)
      vp_txt = open(vp_path, encoding="utf-8", errors="ignore").read() if vp_path else None
      report.files_scanned += 1
      file_findings, n_blocks = audit_padapatha_markdown(
        txt,
        path=rel,
        paired_vp_text=vp_txt,
        include_validator_issues=include_validator_issues,
        include_reconciler_diffs=include_reconciler_diffs,
        is_ekAgnikANDam=("/ekAgnikANDam/" in ap.replace(os.sep, "/")),
        counter=counter,
        summary_include_substring=summary_include_substring,
      )
      report.blocks_scanned += n_blocks
      report.findings.extend(file_findings)
  return report


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(
    description="Audit Vedic padapāṭha (पद-पाठः (यान्त्रिकः)) and विश्वास-प्रस्तुतिः Markdown files."
  )
  parser.add_argument("roots", nargs="+", help="Markdown files or directories to audit")
  parser.add_argument("--base-dir", default=None, help="Base directory for relative paths in report output")
  parser.add_argument("--no-validator", action="store_true", help="Skip validator.py checks")
  parser.add_argument("--with-reconciler", action="store_true", help="Check for pending reconciler VP diffs")
  parser.add_argument(
    "--with-corpus-counter",
    action="store_true",
    help="Load VedicCorpusCounter to check bare corpus tags and YV attestations",
  )
  parser.add_argument("--categories", nargs="*", default=None, help="Filter reported findings to these categories")
  parser.add_argument("--summary-filter", default=None, help="Audit only padapāṭha blocks whose summary contains this substring (e.g. पैप्पलाद)")
  parser.add_argument("--max-per-category", type=int, default=15, help="Max sample findings printed per category")
  parser.add_argument("--json", dest="json_out", default=None, help="Write full JSON audit report to this file")
  args = parser.parse_args(argv)

  counter = VedicCorpusCounter.load_or_build() if args.with_corpus_counter else None
  report = audit_directory_trees(
    args.roots,
    include_validator_issues=not args.no_validator,
    include_reconciler_diffs=args.with_reconciler,
    base_dir=args.base_dir,
    counter=counter,
    summary_include_substring=args.summary_filter,
  )
  if args.categories:
    allowed = set(args.categories)
    report.findings = [f for f in report.findings if f.category in allowed]

  print(report.format_summary(max_per_category=args.max_per_category))
  if args.json_out:
    with open(args.json_out, "w", encoding="utf-8") as f:
      json.dump(report.to_dict(), f, ensure_ascii=False, indent=2)
    print(f"\nWrote JSON report to {args.json_out}")
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
