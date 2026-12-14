"""Validators for US/classical Vedic accent notation, ``पद-पाठः (यान्त्रिकः)`` blocks, and ``विश्वास-प्रस्तुतिः`` integrity.

Rule logic runs in compiled Rust (``doc_curation._core``). The optional
``vidyut.kosha`` simplex-Tiṅanta / homograph checks and private reconciler
sandhi-arrow verification remain thin Python callbacks passed to the Rust core.
"""

from __future__ import annotations

import dataclasses
import functools
import re
from typing import Sequence

from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent

from doc_curation import _core as _accent_core
from doc_curation.sanskrit.accent.reconciler import (
  bare_devanagari,
  has_us_accents,
  parse_padapatha_items,
  syllables_with_marks,
)

SCHEME = sanscript.SCHEMES[sanscript.DEVANAGARI]
LINE_BREAK_PAUSES = r"[।॥,;]+"

VALID_ANUDATTA_RULE_TAGS: tuple[str, ...] = (
  "८.१.२८",
  "८.१.१८",
  "८.१.१९",
  "८.१.२०",
  "८.१.२१",
  "८.१.२२",
  "८.१.२३",
  "८.१.३",
  "८.१.७०",
  "८.१.७१",
  "२.४.३२",
  "२.४.३४",
  "६.१.१९१",
  "सर्वस्य सुपि",
  "सर्वानुदात्त",
  "स्वरव्यत्यय",
)

UPASARGA_PREFIXES: tuple[str, ...] = (
  # Base upasargas
  "परा",
  "अप",
  "सम्",
  "सं",
  "अनु",
  "अव",
  "निस्",
  "निर्",
  "दुस्",
  "दुर्",
  "अधि",
  "अपि",
  "अति",
  "उत्",
  "उद्",
  "अभि",
  "प्रति",
  "परि",
  "उप",
  "प्र",
  "सु",
  "नि",
  "वि",
  "आ",
  # Prevocalic consonant-final upasargas (सम्, उद्, निर्, दुर् + vowel)
  "सम",
  "समा",
  "समि",
  "समी",
  "समु",
  "समू",
  "समृ",
  "समे",
  "समै",
  "समो",
  "उद",
  "उदा",
  "उदि",
  "उदी",
  "उदु",
  "उदे",
  "उदै",
  "निर",
  "निरा",
  "निरि",
  "निरु",
  "निरे",
  "दुर",
  "दुरा",
  "दुरु",
  # Parasavarṇa-assimilated upasargas
  "सँ",
  "सङ्",
  "सञ्",
  "सण्",
  "सन्",
  "सम्ब",
  "सम्भ",
  "सम्म",
  "उच्च",
  "उच्छ",
  "उज्ज",
  "उड्ड",
  "उत्त",
  "उन्न",
  "उल्ल",
  "निष",
  "निश्",
  "निः",
  "दुष",
  "दुश्",
  "दुः",
  # Yaṇ-coalesced upasargas
  "अन्व",
  "अन्वा",
  "अन्वि",
  "अन्वी",
  "अन्वे",
  "अध्य",
  "अध्या",
  "अध्यु",
  "अध्ये",
  "अप्य",
  "अत्य",
  "अत्या",
  "अभ्य",
  "अभ्या",
  "अभ्यु",
  "अभ्ये",
  "प्रत्य",
  "प्रत्या",
  "प्रत्यु",
  "पर्य",
  "पर्या",
  "पर्यु",
  "न्य",
  "न्या",
  "न्यु",
  "व्य",
  "व्या",
  "व्यु",
  "व्यू",
  "व्ये",
  # Guṇa / vṛddhi / savarṇadīrgha coalesced upasargas
  "प्रे",
  "प्रै",
  "प्रो",
  "परे",
  "परै",
  "अपे",
  "अपै",
  "अवे",
  "अवै",
  "उपे",
  "उपै",
  "अधी",
  "अती",
  "अभी",
  "प्रती",
  "परी",
)

SIMPLEX_TINANTA_ALLOWLIST: frozenset[str] = frozenset({
  "विक्थाः",
  "आजन्त",
  "अजनयः",
  "अवाः",
  "विद्युः",
  "विद्रे",
  "विजते",
  "सुवाति",
  "सुवासि",
  "सुवानि",
  "सुवति",
  "सुवन्ति",
  "सुवतु",
  "सुवन्तु",
  "सुवताम्",
  "सुवन्ताम्",
  "अतिरतम्",
  "आनश",
  "विहि",
  "वित्से",
  "ततनः",
  "रिषण्यः",
  "दुवस्य",
  "अभवत्",
  "अभिनत्",
  "अगृभ्णाम्",
  "अपस्पृधेथाम्",
  "अदत्ताम्",
  "अशपत्",
  "अगतम्",
  "अगतः",
  "अजानि",
  "अभूत्",
  "अभुवन्",
  "अब्रुवन्",
  "अवर्तत",
  "अववर्तिन्",
  "अववृत्रन्",
  "अशृणवत्",
  "अपश्यत्",
  "अपृणात्",
  "अप्राः",
  "अवसन्",
  "अवहन्",
  "अवयन्",
  "अवाक्षुः",
  "आशत",
  "अवित्सि",
  "अविन्दन्",
  "अवृणोत्",
  "अवृञ्जन्",
  "असृजत",
  "अजायत",
  "अतिष्ठत्",
  "अतिरम्",
  "असन्",
  "असि",
  "अस्मि",
  "अस्ति",
  "अस्तु",
  "अगात्",
  "अगन्",
  "अद्मि",
  "आद्मि",
  "आदयत",
  "अवधोत्",
  "अपिपत",
  "आशन्",
  "आमते",
  "आर्त",
  "अवतु",
  "अवन्तु",
  "अवतात्",
  "अवमीत्",
  "अहोष्यः",
  "अव्यथन्",
  "आः",
  "आवाः",
  "आसीत्",
  "आसीत",
  "आध्वम्",
  "आसते",
  "आसन्",
  "आस्ते",
  "आसताम्",
  "आहुः",
  "आनशुः",
  "आनट्",
  "आरत्",
  "आप्नोति",
  "आप्नुयात्",
  "आप्नुवन्ति",
  "आपन्",
  "आशयामि",
  "विद्यते",
  "विद्धि",
  "विविदे",
  "विविच्यन्ते",
  "विदध्मसि",
  "विद्म",
  "विद्मः",
  "विद्महे",
  "विद्यात्",
  "विदुः",
  "विन्दते",
  "विन्दस्व",
  "विवेश",
  "विशति",
  "विशते",
  "विशध्वम्",
  "विशन्ति",
  "विशन्तु",
  "विशतात्",
  "विशामि",
  "विशेत्",
  "प्रीणाति",
  "सुव",
  "सुवति",
  "सुवतु",
  "निनीयात्",
  "निन्युः",
  "अवृत्रन्",
  "अवादिषुः",
  "अवीवृतत्",
  "आपाम",
  "आराम",
  "आमयति",
  "आक्षि",
  "अपात्",
  "अपातम्",
  "आरुक्त",
  "आममत्",
  "अविन्दत्",
  "अवथः",
  "वित्सि",
  "विवित्से",
  "वित्स्व",
  "विव्यज्मि",
  "उदेयम्",
  "निक्ष्व",
  "अवदत्",
  "विधेम",
  "विशस्व",
  "विशताम्",
  "विद्ध्यामि",
  "अवादिषम्",
  "आवीत्",
  "आसीः",
  "अपश्यन्",
  "अव्यात्",
  "अपप्तत्",
  "सुवामसि",
  "सुवामि",
  "सुक्रतूयसि",
  "सुक्रतूयसे",
  "सन्तु",
  "सन्ति",
  "स्यन्दन्ते",
  "व्यथते",
  "व्यथः",
  "व्ययन्तु",
  "व्ययस्व",
  "उच्छन्तु",
  "उच्छतु",
  "ऐच्छम्",
  "अनुष्व",
  "वीरयध्वम्",
  "वीहि",
  "नीयते",
  "एति",
  "एधि",
  "सुवः",
  "अवीः",
  "ऐत्",
  "आयन्",
  "आस्यत्",
  "सुषुप्थाः",
  "अविदत्",
  "अविदम्",
  "अविदन्त",
  "विदन्",
  "विशाति",
  "आनृधत्",
  "आवाट्",
  "अपतत्",
  "आपयेत्",
  "आपयति",
  "आपयन्ति",
  "आपयते",
  "आप्नुयाम्",
  "आप्नुयाम",
  "आप्नुहि",
  "आप्नुवते",
  "आशयति",
  "आशति",
  "आह",
  "आहुः",
  "आहतुः",
  "आत्थ",
  "आस",
  "आसुः",
  "आसन्",
  "आसीत्",
  "आसीः",
  "आसम्",
  "आस्थ",
  "आस्म",
  "आस्ताम्",
  "आस्",
  "आस्ते",
  "आसते",
  "आसाते",
  "आप",
  "आपुः",
  "आप्नोति",
  "आप्नुवन्ति",
  "आप्नोत्",
  "आर",
  "आरुः",
  "आन",
  "आट्",
  "आनशुः",
  "आनृचुः",
  "आदत्",
  "आदन्",
  "आर्चत्",
  "आर्ध्नोत्",
  "आर्षीत्",
  "आसतुः",
  "आवम्",
  "अवृणीत",
  "अवृणीध्वम्",
  "सुस्राव",
  "विनक्ति",
  "विनक्तु",
  "विच्यते",
  "प्रथस्व",
  "प्रथताम्",
  "विन्दति",
  "वेद",
  "विदुः",
  "विद्म",
  "विद्मसि",
  "विदथ",
  "विदाथ",
  "विदतुः",
  "विदः",
  "विदत्",
  "विदते",
  "विदन्ते",
  "विदे",
  "विदेत",
  "विदेरन्",
  "विद्यात्",
  "विद्याताम्",
  "विद्युः",
  "विद्याम्",
  "विद्याम",
  "वेत्ति",
  "विदन्ति",
  "विद्धि",
  "वेत्तु",
  "विदन्तु",
  "अवेत्",
  "अविदन्",
  "विशति",
  "विशतः",
  "विशन्ति",
  "विशसि",
  "विशथ",
  "विशामि",
  "विशामः",
  "विशते",
  "विशन्ते",
  "विशतु",
  "विशतात्",
  "विशन्तु",
  "विशस्व",
  "विशन्ताम्",
  "विशेयुः",
  "विशेत",
  "विशेरन्",
  "अविशत्",
  "अविशन्",
  "विवेश",
  "विविशुः",
  "विविशे",
  "विविशिरे",
  "आस्से",
  "आसध्वम्",
  "आसे",
  "आस्महे",
  "आसताम्",
  "आस्व",
  "आसत",
  "आसीरन्",
  "आस्त",
  "आसिथ",
  "आसथुः",
  "आसिम",
  "आप्नुतः",
  "आप्नोषि",
  "आप्नोमि",
  "आप्नुमः",
  "आप्नुवन्",
  "आप्नोतु",
  "आप्नुवन्तु",
  "आप्नुयात्",
  "आप्नुयुः",
  "आपतुः",
  "आप्स्यति",
  "आप्स्यन्ति",
  "अवति",
  "अवतः",
  "अवन्ति",
  "अवसि",
  "अवथ",
  "अवामि",
  "अवामः",
  "अवतात्",
  "अवतु",
  "अवताम्",
  "अवन्तु",
  "अवेयुः",
  "आवत्",
  "आवन्",
  "आव",
  "आवतुः",
  "आवुः",
  "आवीत्",
  "आविषुः",
  "सूते",
  "सूवते",
  "सुवति",
  "सुवतः",
  "सुवन्ते",
  "सुवतु",
  "सुवतात्",
  "सुवन्तु",
  "सुवस्व",
  "सुवताम्",
  "सुवेत्",
  "सूत",
  "सौति",
  "असौषीत्",
  "सोष्यति",
  "सोष्यते",
  "अवधीत्",
  "अवधीः",
  "अवधीम्",
  "अवधिषुः",
  "अवधिष्ट",
  "आद",
  "आदुः",
  "आजत्",
  "आजन्",
  "आजत",
  "आजन्त",
  "आर्चन्",
  "आनर्च",
  "आर्ध्नुवन्",
  "आरतुः",
  "आयम्",
  "ऐताम्",
  "विजते",
  "विजन्ते",
  "विजेत",
  "अतिष्ठत्",
  "अतिष्ठन्",
  "अतिष्ठताम्",
  "अप्रीणात्",
  "अप्रीणन्",
  "आशयात्",
  "अवृज्यत",
  "अपद्यत",
  "निन्ये",
  "अपादयत",
  "अपादयत्",
  "अपादयन्",
  "अवपत्",
  "अवपन्",
  "अवपत",
  "अवपन्त",
  "उद्यते",
  "उद्यन्ते",
  "अप्रथयत्",
  "अप्रथयन्",
  "अप्रथत",
  "अविशन्त",
  "अपादि",
  "व्ययामसि",
  "प्रैषम्",
  "वित्ते",
  "विदते",
  "अपाः",
  "अवात्",
  "अपूयत्",
  "निनाय",
  "विवासन्ति",
  "अवृहन्",
  "वित्तात्",
  "विवेद",
  "विदति",
  "विध्यति",
  "सुनोति",
  "सुन्वन्ति",
  "सुवते",
  "सुवन्ति",
  "प्रथते",
  "प्रथयति",
  "अधिषि",
  "व्यन्तु",
  "अविषः",
  "अव्लीनात्",
  "अपिक्षन्",
  "आवीः",
  "विदेयम्",
  "अक्रुक्षः",
  "अशकः",
  "अविदुः",
  "आप्सीत्",
  "अवृञ्जन्त",
  "सुवान्",
  "सुवध्वम्",
  "सुवान्तै",
  "अपद्महि",
  "आक्षीः",
  "प्राक्षीः",
  "अप्राक्षीः",
  "अदिदीक्षः",
  "अवसाम",
  "सुवात्",
  "रिषः",
  "अरोपयः",
  "अभरः",
  "विदत",
  "व्यथिष्ठाः",
  "विदेम",
  "अरोहः",
  "अदिद्विषः",
  "आनिषुः",
  "अनुदः",
  "अधावयः",
  "अपद्रन्",
  "अवीवरथाः",
  "अरूरुहः",
  "अरुक्षः",
  "अवारीः",
  "दीपयः",
  "सुवामः",
  "त्रायेते",
  "निक्षि",
  "अवाट्",
  "विशासि",
})


@functools.lru_cache(maxsize=4096)
def _is_vidyut_simplex_tinanta(bare: str) -> bool:
  """Return True if ``vidyut.kosha`` parses ``bare`` as an unprefixed (simplex) ``Tinanta``."""
  if not bare or "-" in bare or bare == "अविशताम्":
    return False
  try:
    from doc_curation.sanskrit.accent.shatapatha_solver import get_vidyut_kosha

    kosha = get_vidyut_kosha()
    if kosha is None:
      return False
    slp = sanscript.transliterate(bare, sanscript.DEVANAGARI, sanscript.SLP1)
    for ent in kosha.get(slp):
      if type(ent).__name__.endswith("Tinanta"):
        dhatu = getattr(getattr(ent, "dhatu_entry", None), "dhatu", None)
        if dhatu is not None and not getattr(dhatu, "prefixes", None):
          return True
  except Exception:  # noqa: BLE001
    return False
  return False


DEFAULT_VERIFIED_AA_HIATUSES: frozenset[tuple[str, str]] = frozenset({
  ("सप्त", "इमे"),
  ("शता", "अस्य"),
  ("अमुष्य", "ओम्"),
  ("ता", "अतुर्यथुः"),
  ("ता", "अविसृष्टौ"),
  ("भरन्ता", "अस्मयुम्"),
  ("सरमा", "इति"),
  ("च", "उग्रात्"),
  ("वह्नि-शिखा", "अणीयस्-ऊर्ध्वा"),
  ("ऊत", "एकम्"),
  ("इन्द्रियाय", "ऋषिभ्यः"),
  ("सम्मा", "असि"),
  ("उन्मा", "असि"),
  ("विश्व-वार", "उप"),
  ("विश्व-वार", "उपो"),
  ("स्याम", "उपयामगृहीतः"),
  ("स्याम", "उपयाम-गृहीतः"),
  ("स्थ", "अप्सु-क्षितः"),
  ("स्थ", "अप्सुक्षितः"),
  ("विश्वस्य", "अ-रिष्ट्यै"),
  ("विश्वस्य", "अरिष्ट्यै"),
  ("सदना", "अकर्म"),
  ("च", "इन्द्राय"),
  ("घोर", "आसन्"),
  ("विदित", "आ-मन्त्रितः"),
  ("विदित", "आमन्त्रितः"),
  ("राजा", "इति"),
  ("राजा ३", "इति"),
  ("द्रवन्ता", "आ"),
  ("संवत्सर", "आस"),
  ("आसिथ", "उप"),
  ("भव", "आत्मा"),
  ("अधूषत", "अस्तोषत"),
  ("माता", "आभ्याम्"),
  ("होता", "एव"),
  ("पितरा", "अश्विना"),
  ("लोक-ंपृणा", "आत्मना"),
  ("वि-कृत्या", "इतः"),
  ("प्रति-ष्ठा", "अथ"),
  ("नि-चुम्पुण", "अव"),
  ("स्थ", "इति"),
  ("होता", "अन्नम्"),
  ("ऐक्षत", "इमे"),
  ("तव", "उत्"),
  ("यथा", "अश्वत्थस्य"),
  ("भूत्वा", "अस्य"),
  ("उत", "आ-हितः"),
  ("अन्तरिक्ष-प्र", "उरोः"),
  ("अन्तरिक्षप्र", "उरोः"),
  ("उभा", "उपांशु"),
  ("उभा", "उप-अंशु"),
  ("आ", "अन्तरिक्षम्"),
  ("जित्वा", "एव"),
  ("महित्वा", "अदृंहथाः"),
})


@dataclasses.dataclass(frozen=True)
class AccentValidationIssue:
  """One integrity failure detected inside an accented Markdown block or file."""

  kind: str
  message: str
  line: str = ""


def has_post_udatta_svarita_in_mula(
  mula_clean: str,
  target_word_bare: str,
  *,
  pauses: str = LINE_BREAK_PAUSES,
) -> bool:
  """Return True if classical ``॑`` directly follows an udātta on ``target_word_bare`` (ambiguous dependent/independent svarita)."""
  pauses_re = re.compile(pauses)
  us = accent.to_US_accents(mula_clean, pauses=pauses)
  raw_syls = SCHEME.split_vyanjanas_and_svaras(mula_clean, skip_pattern=r"\+\+\+(?:.+?)\+\+\+")
  us_syls = SCHEME.split_vyanjanas_and_svaras(us, skip_pattern=r"\+\+\+(?:.+?)\+\+\+")
  if len(raw_syls) != len(us_syls):
    return False
  for idx, syl in enumerate(raw_syls):
    if "\u0951" in syl and "\u0952" not in syl and "᳙" not in syl:
      prev_i = SCHEME.get_adjacent_syllable_index(idx, raw_syls, -1, pauses_pattern=pauses_re)
      if prev_i is not None and "᳓" in us_syls[prev_i] and "᳙" not in us_syls[idx]:
        ws = idx
        while ws > 0 and not raw_syls[ws - 1].isspace() and not pauses_re.fullmatch(raw_syls[ws - 1]):
          ws -= 1
        we = idx + 1
        while we < len(raw_syls) and not raw_syls[we].isspace() and not pauses_re.fullmatch(raw_syls[we]):
          we += 1
        w_bare = accent.strip_accents(SCHEME.join_strings(raw_syls[ws:we]))
        if target_word_bare in w_bare:
          return True
  return False



# --- Python seams kept for Rust aggregator callbacks (vidyut / private-reconciler-mapping) ---

def _nominal_tin_homograph_py(bare_w: str, ref_w: str, prov: str, prev_bare: str = "") -> bool:
  """Vidyut-backed nominal/participle homograph check (Python seam for Rust aggregator)."""
  if has_us_accents(ref_w) or "-" in ref_w or not bare_w.endswith(("ताम्", "तः", "ये")):
    return False
  verb_explicit_re = re.compile(r"(?:√|लट्|लोट्|लिङ्|लङ्|लुङ्|लिट्|लेट्|लृट्|लृङ्|आशीर्लिङ्)")
  pos_corpus_re = re.compile(r"\*(?:RV|TS|TB|TK|AV|SB-M|SB-K|VS-M|VS-K|VS|KS|MS|Whitney|Lanman)\*-(?!0(?:/|,|\)))[1-9]")
  zero_slash_pos_re = re.compile(r"\*[A-Z-]+\*-0/[1-9]")
  if verb_explicit_re.search(prov) or pos_corpus_re.search(prov):
    return False
  try:
    from vidyut.kosha import PadaEntry, PratipadikaEntry
    from doc_curation.sanskrit.accent.shatapatha_solver import _kosha_get_slp
  except Exception:
    return False
  slp = sanscript.transliterate(bare_w, sanscript.DEVANAGARI, sanscript.SLP1)
  ents = list(_kosha_get_slp(slp))
  subs = [e for e in ents if isinstance(e, PadaEntry.Subanta)]
  tins = [e for e in ents if isinstance(e, PadaEntry.Tinanta)]
  if not subs or not tins:
    return False
  if prev_bare in UPASARGA_PREFIXES and bare_w.startswith("अ") and any(str(t.lakara) in ("la~N", "lu~N") for t in tins):
    return False
  has_non_krt = any(not isinstance(e.pratipadika_entry, PratipadikaEntry.Krdanta) for e in subs)
  if not (has_non_krt or zero_slash_pos_re.search(prov)):
    return False
  for t in tins:
    if getattr(t.dhatu_entry.dhatu, "prefixes", None):
      return False
    lak = str(t.lakara)
    pur = str(t.purusha)
    vac = str(t.vacana)
    if not (
      (pur in ("praTama", "maDyama") and vac == "dvi")
      or lak == "lu~w"
      or (bare_w.endswith("ताम्") and lak == "lo~w" and pur == "praTama" and vac in ("eka", "dvi"))
      or (bare_w.endswith("ये") and pur == "uttama" and vac == "eka")
    ):
      return False
  return True


def _coerce_issue(r):
  if isinstance(r, AccentValidationIssue):
    return r
  return AccentValidationIssue(kind=r.kind, message=r.message, line=getattr(r, "line", ""))


# Delegates directly to Rust validator core (`doc_curation._core`).
# Python seams retained:
# - _is_vidyut_simplex_tinanta: vidyut.kosha lookup (optional dep) passed as callback.
# - _nominal_tin_homograph_py: vidyut-based homograph check passed as callback.
def check_padapatha_header(header: str, pp_body: str):
    r = _accent_core.val_check_padapatha_header(header, pp_body)
    if r is None:
        return None
    return AccentValidationIssue(kind=r.kind, message=r.message, line=getattr(r, 'line', ''))

def find_virama_matra_glitches(pp_lines):
    return _accent_core.val_find_virama_matra_glitches(list(pp_lines))

def find_false_post_udatta_svarita_arrows(pp_lines, mula_clean: str, *, pauses: str = LINE_BREAK_PAUSES):
    return _accent_core.val_find_false_post_udatta_svarita_arrows(list(pp_lines), mula_clean)

def find_unexplained_aa_hiatuses(pp_lines, mula_clean: str, *, verified_prakrtibhava_pairs=None):
    pairs = list(verified_prakrtibhava_pairs) if verified_prakrtibhava_pairs is not None else None
    return _accent_core.val_find_unexplained_aa_hiatuses(list(pp_lines), mula_clean, pairs)

def find_unresolved_question_arrows(pp_lines):
    return _accent_core.val_find_unresolved_question_arrows(list(pp_lines))

def find_forbidden_accent_sources(pp_lines):
    return _accent_core.val_find_forbidden_accent_sources(list(pp_lines))

def find_malformed_arrows(pp_lines):
    return _accent_core.val_find_malformed_arrows(list(pp_lines))

def find_bad_gati_kta_purvapadas(pp_lines):
    return _accent_core.val_find_bad_gati_kta_purvapadas(list(pp_lines))

def find_false_nighata_arrows(pp_lines, mula_clean: str = ""):
    return _accent_core.val_find_false_nighata_arrows(list(pp_lines), mula_clean)

def find_unlicensed_unaccented_padas(pp_lines, *, allow_bare_inherited: bool = False):
    return _accent_core.val_find_unlicensed_unaccented_padas(list(pp_lines), allow_bare_inherited)

def find_unsplit_upasarga_tinantas(pp_lines, *, forbid_compound_upasarga_tinanta: bool = False):
    return _accent_core.val_find_unsplit_upasarga_tinantas(list(pp_lines), forbid_compound_upasarga_tinanta, _is_vidyut_simplex_tinanta)

def find_multi_udatta_padas(pp_lines):
    return _accent_core.val_find_multi_udatta_padas(list(pp_lines))

def find_suspect_homograph_accents(pp_lines, mula_clean: str = ""):
    return _accent_core.val_find_suspect_homograph_accents(list(pp_lines), mula_clean)

def find_tinanta_sutra_on_non_tinanta(pp_lines):
    return _accent_core.val_find_tinanta_sutra_on_non_tinanta(list(pp_lines), _nominal_tin_homograph_py)

def find_missing_aa_upasarga_splits(pp_lines):
    return _accent_core.val_find_missing_aa_upasarga_splits(list(pp_lines))

def find_fake_sandhi_svara_arrows(pp_lines, mula_clean: str):
    return _accent_core.val_find_fake_sandhi_svara_arrows(list(pp_lines), mula_clean)

def find_uncounted_corpus_tags(pp_lines):
    return _accent_core.val_find_uncounted_corpus_tags(list(pp_lines))

def find_invalid_or_rubberstamp_provenance(pp_lines):
    return _accent_core.val_find_invalid_or_rubberstamp_provenance(list(pp_lines))

def find_missing_commentator_attributions(pp_lines, available_commentators=()):
    return _accent_core.val_find_missing_commentator_attributions(list(pp_lines), list(available_commentators))

def find_vp_integrity_issues(vp_body: str):
    return _accent_core.val_find_vp_integrity_issues(vp_body)

def validate_padapatha_block(header, pp_body, mula_body="", vp_body="", *, verified_prakrtibhava_pairs=None, check_hiatus=True, check_zero_accent=True, check_unresolved_arrows=True, check_upasarga_tinanta=True, forbid_compound_upasarga_tinanta=False, forbid_zero_abbreviation=True, forbid_dubious_sources=True, forbid_uncounted_corpus_tags=True, forbid_rubberstamp_provenance=True, check_nighata_arrows=True, check_gati_kta=True, check_homographs=True, check_fake_sandhi_arrows=True):
    pairs = list(verified_prakrtibhava_pairs) if verified_prakrtibhava_pairs is not None else None
    res = _accent_core.val_validate_padapatha_block(header, pp_body, mula_body, vp_body, verified_prakrtibhava_pairs=pairs, check_hiatus=check_hiatus, check_zero_accent=check_zero_accent, check_unresolved_arrows=check_unresolved_arrows, check_upasarga_tinanta=check_upasarga_tinanta, forbid_compound_upasarga_tinanta=forbid_compound_upasarga_tinanta, forbid_zero_abbreviation=forbid_zero_abbreviation, forbid_dubious_sources=forbid_dubious_sources, forbid_uncounted_corpus_tags=forbid_uncounted_corpus_tags, forbid_rubberstamp_provenance=forbid_rubberstamp_provenance, check_nighata_arrows=check_nighata_arrows, check_gati_kta=check_gati_kta, check_homographs=check_homographs, check_fake_sandhi_arrows=check_fake_sandhi_arrows, vidyut_simplex_checker=_is_vidyut_simplex_tinanta, nominal_homograph_checker=_nominal_tin_homograph_py)
    return [_coerce_issue(r) for r in res]

def validate_accented_markdown(text, *, verified_prakrtibhava_pairs=None, check_html_balance=True, check_hiatus=True, check_vp=True, forbid_compound_upasarga_tinanta=None, forbid_zero_abbreviation=None, forbid_uncounted_corpus_tags=None, forbid_rubberstamp_provenance=True, check_fake_sandhi_arrows=None):
    pairs = list(verified_prakrtibhava_pairs) if verified_prakrtibhava_pairs is not None else None
    res = _accent_core.val_validate_accented_markdown(text, verified_prakrtibhava_pairs=pairs, check_html_balance=check_html_balance, check_hiatus=check_hiatus, check_vp=check_vp, forbid_compound_upasarga_tinanta=forbid_compound_upasarga_tinanta, forbid_zero_abbreviation=forbid_zero_abbreviation, forbid_uncounted_corpus_tags=forbid_uncounted_corpus_tags, forbid_rubberstamp_provenance=forbid_rubberstamp_provenance, check_fake_sandhi_arrows=check_fake_sandhi_arrows, vidyut_simplex_checker=_is_vidyut_simplex_tinanta, nominal_homograph_checker=_nominal_tin_homograph_py)
    return [_coerce_issue(r) for r in res]

def validate_paired_vp_and_tk(vp_text, tk_text, *, verified_prakrtibhava_pairs=None, check_html_balance=True, check_hiatus=True, forbid_zero_abbreviation=None, forbid_uncounted_corpus_tags=True, forbid_rubberstamp_provenance=True, check_fake_sandhi_arrows=None):
    pairs = list(verified_prakrtibhava_pairs) if verified_prakrtibhava_pairs is not None else None
    res = _accent_core.val_validate_paired_vp_and_tk(vp_text, tk_text, verified_prakrtibhava_pairs=pairs, check_html_balance=check_html_balance, check_hiatus=check_hiatus, forbid_zero_abbreviation=forbid_zero_abbreviation, forbid_uncounted_corpus_tags=forbid_uncounted_corpus_tags, forbid_rubberstamp_provenance=forbid_rubberstamp_provenance, check_fake_sandhi_arrows=check_fake_sandhi_arrows, vidyut_simplex_checker=_is_vidyut_simplex_tinanta, nominal_homograph_checker=_nominal_tin_homograph_py)
    return [_coerce_issue(r) for r in res]
