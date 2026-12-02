"""Vaikhānasa Mantra-Saṁhitā US-accent conversion, padapāṭha builder, and accent auditor."""

from __future__ import annotations

import dataclasses
import re
from typing import Sequence

from indic_transliteration.sanscript.schemes.brahmic import accent

from doc_curation.sanskrit.accent import padapatha_fixer
from doc_curation.sanskrit.accent import reconciler as accent_reconciler
from doc_curation.sanskrit.accent import shatapatha_solver
from doc_curation.sanskrit.accent import validator as accent_validator
from doc_curation.sanskrit.accent.provenance import (
  MAJOR_AUTO_CORPORA,
  VedicCorpusCounter,
  normalize_panini_abbreviations,
)
from doc_curation.sanskrit.accent.reconciler import (
  US_SVARITA,
  US_UDATTA,
  format_padapatha_summary,
  has_us_accents,
  syllables_with_marks,
)
from doc_curation.sanskrit.accent.sandhi_check import verify_mantra_sandhi
from doc_curation.sanskrit.accent.shatapatha_solver import (
  ALWAYS_ANUDATTA_ENCLITICS,
  AMBIGUOUS_ENCLITICS,
  ANVADESHA_2432,
  ANVADESHA_2434,
  UPASARGA_DEVA_SET,
  UnifiedVedicLexicon,
  _DEVANAGARI_RE,
  _deva_to_slp,
  _detect_clause_contexts,
  _fast_apply_us_marks,
  _fast_syllable_count,
  _is_dual_accent_word,
  _normalize_lookup_key,
  split_vp_to_padas_with_clauses,
)
from doc_curation.sanskrit.accent.taittiriya_padapatha import (
  _project_us_marks_onto_padas,
  _split_chunk_with_avagraha_and_hints,
  _try_split_multi_accent_pada,
)
from doc_curation_projects.veda.yajuH.ks_ms.padapatha_builder import (
  _VEDIC_VOCATIVE_WORDS,
  _align_parallel_mantra_padas,
  _apply_vp_suggestions_from_vyat,
  _build_provenance_for_pada,
  _project_solved_accents_to_vp,
  _solve_unaccented_padas_viterbi,
  normalize_ks_ms_orthography,
)
from doc_curation_projects.veda.yajuH.ks_ms.reference_index import VedicReferenceIndex

VAIKHAANASA_PROVENANCE_CORPORA: tuple[str, ...] = tuple(MAJOR_AUTO_CORPORA)
VAIKHAANASA_PREFER_SOURCES: tuple[str, ...] = ("TS", "TB", "TK", "RV", "VS-M", "VS-K", "AV", "MS", "KS")

_DEP_ACC_RE = re.compile(r"[\u0951\u0952]")
_US_ACC_RE = re.compile(r"[\u1cd3\u1cd9]")
_TRAILING_NUM_RE = re.compile(r"\s*॥\s*[०-९0-9.]+\s*॥\s*$")
_INLINE_PAREN_NOTE_RE = re.compile(r"\+\+\+.*?\+\+\+", re.S)
_COUNTED_CORPUS_RE = re.compile(
  r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|VS-M|VS-K|VS|KS|MS|ŚB)\*-(?:[1-9]\d*(?:/\d+)?|0/[1-9]\d*)"
)
_YV_CORPORA: tuple[str, ...] = ("TS", "TB", "TK", "VS-M", "VS-K", "SB-M", "SB-K", "MS", "KS")
_RV_AV_ONLY_RE = re.compile(r"\*(?:RV|AV)\*-")
_NON_RV_AV_CORPUS_RE = re.compile(r"\*(?:TS|TB|TK|SB-M|SB-K|VS-M|VS-K|VS|KS|MS|ŚB)\*-")
_SUBORDINATOR_TOKENS: frozenset[str] = frozenset({
  "यः", "या", "यत्", "यद्", "यम्", "याम्", "येन", "यया", "यस्मै", "यस्यै", "यस्मात्", "यस्याः",
  "यस्य", "यस्मिन्", "यस्याम्", "ययोः", "यौ", "ये", "यान्", "याः", "यानि", "यैः", "येभ्यः",
  "येषाम्", "येषु", "याभिः", "याभ्यः", "यासाम्", "यासु", "यत्र", "यदा", "यथा", "यदि", "यतः",
  "यावत्", "यद्वत्", "यर्हि", "यस्मा", "यद्वा", "यत्कामाः", "यत्कामः",
  "हि", "नहि", "वै", "वाव", "चेत्", "नेत्", "कुवित्", "च", "वा",
})
_UNAMBIGUOUS_COPULA_VERBS: frozenset[str] = frozenset({
  "असि", "अस्ति", "अस्तु", "अस्मि", "आसीत्", "भवति", "भवतु", "भवन्ति", "भवन्तु",
  "स्याम", "स्यात्", "स्युः", "जुहुमः", "ब्रूमः", "गच्छति", "ददाति", "दधाति",
})
_TWO_SYL_SUP_ENDINGS: tuple[str, ...] = (
  "स्य", "ेन", "ेण", "ाय", "ात्", "ानि", "ाणि", "ेषु", "ेभ्यः", "ाभिः", "ाभ्यः",
  "ानाम्", "ाणाम्", "ायाः", "ायाम्", "ायै", "योः", "भ्याम्", "भ्यः", "भिः", "षु", "सु",
  "नाम्", "णाम्", "ायि",
)
_KNOWN_COMPOUND_PREFIXES: tuple[str, ...] = (
  "परम", "सर्व", "विश्व", "महा", "सदा", "अन्तर्", "अन्तर", "आत्म", "ब्रह्म", "देव",
  "पुण्य", "सत्", "सत्य", "सत्व", "सत्त्व", "प्राण", "योग", "ज्ञान", "धर्म", "काम",
  "वर", "नारायण", "विष्णु", "लक्ष्मी", "पद्म", "श्री", "चक्र", "शङ्ख", "गदा", "खड्ग",
  "सहस्र", "शत", "दश", "नव", "अष्ट", "सप्त", "पञ्च", "चतुर्", "त्रि", "द्वि", "एक",
  "पुनर्", "स्वयम्", "स्वयं", "स्व", "सु", "दुर्", "दुस्", "निर्", "निस्", "सम्", "सं",
  "प्र", "परा", "अप", "अनु", "अव", "अधि", "अपि", "अति", "अभि", "प्रति", "परि", "उप",
  "उत्", "उद्", "नि", "वि", "आ", "स", "अन्", "अ",
)


_TELUGU_GEMINATE_SIB_RE = re.compile(
  r"(?<=[\u0905-\u094c])([\u1cd3\u1cd9]?)(\s+)([सशष])्\3"
)
# Telugu OCR line-wraps often split before sandhi/internal consonant clusters that NEVER begin a Sanskrit word:
# `र्/ङ्/ञ्/ण्/ल् + C`, `न् + C (excl. य)`, `म् + C (excl. र/ल)`, `त्/द् + C (excl. य/र/व)`.
_TELUGU_LINEWRAP_CLUSTER_RE = re.compile(
  r"(?<=[\u0905-\u094c\u1cd3\u1cd9])\s+"
  r"(?=(?:[रङञणल]्[\u0915-\u0939]|न्[\u0915-\u092e\u0930-\u0939]"
  r"|म्[\u0915-\u092f\u0935-\u0939]|[तद]्[\u0915-\u092e\u0932\u0936-\u0939]))"
)


def _join_telugu_linewrap_clusters(text: str) -> str:
  """Repair Telugu line-wrap spaces inserted right before impossible word-initial consonant clusters."""
  s = _TELUGU_GEMINATE_SIB_RE.sub(r"ः\1\2\3", text)
  s = _TELUGU_LINEWRAP_CLUSTER_RE.sub("", s)
  return s


def normalize_vaikhaanasa_for_us(mula_dep: str) -> str:
  """Convert Vaikhānasa dependent-accented `मूलम् - १९४५` into clean US-accented `विश्वास-प्रस्तुतिः`."""
  s = mula_dep.strip()
  # Normalize spaces immediately before combining marks or ᳵ/ᳶ + ASCII colon misused as visarga
  s = re.sub(r"\s+([\u093e-\u094d\u0901-\u0903\u0951\u0952\u1cd3\u1cd9\u1cf5\u1cf6])", r"\1", s)
  s = re.sub(r"(?<=[\u0900-\u097f\u0951\u0952\u1cd0-\u1cff]):", "ः", s)
  if _DEP_ACC_RE.search(s) and not _US_ACC_RE.search(s):
    s = accent.to_US_accents(s, pauses=r"[।॥,;]+")
  elif _DEP_ACC_RE.search(s):
    s = accent.to_US_accents(s, pauses=r"[।॥,;]+")
  s = _join_telugu_linewrap_clusters(s)
  return s


def normalize_vaikhaanasa_orthography(text: str) -> str:
  """Normalize Vaikhānasa/Telugu orthographic marks for sandhi splitting & corpus lookup."""
  s = text
  # Map upadhmānīya `ᳶ` / jihvāmūlīya `ᳵ` -> visarga `ः` + ASCII colon `:` -> `ः`
  # and Telugu gum-kāra `ग्ं` / `ग्ग्ं` / `ग्गं` / `ग्ꣳ` / `ग्ग्ꣳ` / `ꣳ` -> `ं` BEFORE `normalize_ks_ms_orthography`
  # (which otherwise turns `ꣳ` into `म्`, creating broken `ग्म्` like `वीरग्म्` / `माहिग्ंसत्`!)
  s = s.replace("ᳶ", "ः").replace("ᳵ", "ः")
  s = re.sub(r"(?<=[\u0900-\u097f\u1cd0-\u1cff]):", "ः", s)
  s = re.sub(r"(?:ग्){1,2}([\u1cd3\u1cd9]*)[ंँꣳ]", r"ं\1", s)
  s = re.sub(r"ग्ग([\u1cd3\u1cd9]*)[ंँꣳ]", r"ं\1", s)
  s = s.replace("ꣳ", "ं")
  s = _join_telugu_linewrap_clusters(s)
  s = normalize_ks_ms_orthography(s)
  # Strip stray inline editorial comments +++...+++
  s = _INLINE_PAREN_NOTE_RE.sub("", s)
  # Strip trailing verse/khanda numbers `॥ १.१ ॥` / `॥ १ ॥`
  s = _TRAILING_NUM_RE.sub(" ॥", s)
  return s.strip()


def _normalize_non_jatya_svarita_marks(
  padas_bare: Sequence[str],
  pada_marks: Sequence[tuple[str, ...]],
) -> list[tuple[str, ...]]:
  """Convert sandhi-derived non-jātya `᳙` (`S`) marks in isolated padapāṭha words to udātta `᳓` (`U`).

  Matches `validator.find_multi_udatta_padas`: only genuine lexical (jātya) svaritas on `्[यव]` syllables
  keep `᳙` in `पद-पाठः`.
  """
  out: list[tuple[str, ...]] = []
  for pd, mks in zip(padas_bare, pada_marks):
    if "S" not in mks:
      out.append(mks)
      continue
    us_w = _fast_apply_us_marks(pd, mks)
    syls, _ = syllables_with_marks(pd)
    # Check each `S` position against the actual Devanagari syllable
    if len(syls) == len(mks):
      # Reconstruct syllable surface strings by matching `᳙` in `us_w`
      new_mks = list(mks)
      parts = re.split(r"(\u1cd9)", us_w)
      # Simpler & exact: check each `S` index via `_fast_apply_us_marks` single-mark probe
      for si, mk in enumerate(mks):
        if mk == "S":
          probe = _fast_apply_us_marks(pd, tuple("S" if j == si else "" for j in range(len(mks))))
          m_sv = re.search(r"(.{0,6})\u1cd9", probe)
          if not (m_sv and re.search(r"्[यव][ािीुूृेैोौःंँ]*$", m_sv.group(1))):
            new_mks[si] = "U"
      out.append(tuple(new_mks))
    else:
      out.append(tuple("U" if m == "S" else m for m in mks))
  return out


def _split_for_pada_analysis(
  vp_bare_norm: str,
  lex: UnifiedVedicLexicon,
  *,
  is_litany: bool = False,
) -> tuple[list[str], list[int]]:
  """Split normalized bare text into padas + clause IDs, keeping each litany oblation its own clause."""
  if is_litany:
    parts = [p.strip() for p in re.split(r"[।॥]+", vp_bare_norm) if p.strip()]
    all_padas: list[str] = []
    all_cids: list[int] = []
    cid_offset = 0
    for part in parts:
      pds, cids = split_vp_to_padas_with_clauses(part, lex)
      if not pds:
        continue
      max_c = max(cids) if cids else 0
      all_padas.extend(pds)
      all_cids.extend([c + cid_offset for c in cids])
      cid_offset += max_c + 1
    padas_bare, clause_ids = all_padas, all_cids
  else:
    padas_bare, clause_ids = split_vp_to_padas_with_clauses(vp_bare_norm, lex)

  # Expand any chunk still containing internal `ऽ`
  exp_bare: list[str] = []
  exp_cids: list[int] = []
  for pd, cid in zip(padas_bare, clause_ids):
    if "ऽ" in pd and not pd.startswith("ऽ"):
      sub = _split_chunk_with_avagraha_and_hints(pd, lex)
      exp_bare.extend(sub)
      exp_cids.extend([cid] * len(sub))
    else:
      exp_bare.append(pd)
      exp_cids.append(cid)
  return exp_bare, exp_cids


def _corpus_attestation_strength(
  us_word: str,
  counter: VedicCorpusCounter,
) -> tuple[int, int]:
  """Return `(exact_total, stem_total)` across all authoritative Vedic corpora (never TA/EK)."""
  exact_tot = 0
  stem_tot = 0
  for c in VAIKHAANASA_PROVENANCE_CORPORA:
    m, n = counter.count_with_stem(us_word, c)
    exact_tot += m
    stem_tot += n
  return exact_tot, stem_tot


def _has_yv_attestation(us_word: str, counter: VedicCorpusCounter) -> bool:
  """Return True if `us_word` is attested in any Yajurveda corpus (`TS`/`TB`/`TK`/`VS-M`/`VS-K`/`SB-M`/`SB-K`/`MS`/`KS`)."""
  for c in _YV_CORPORA:
    m, _ = counter.count_with_stem(us_word, c)
    if m > 0:
      return True
  return False


def _has_same_clause_subordinator(
  padas_bare: Sequence[str],
  clause_ids: Sequence[int],
  idx: int,
) -> bool:
  """Return True if the same clause contains a relative `यद्`-form, `हि`, `वै`/`वाव`, `च`/`वा`, or `चेत्`/`यदि`."""
  cid = clause_ids[idx]
  for j, (pd, c_j) in enumerate(zip(padas_bare, clause_ids)):
    if c_j != cid or j == idx:
      continue
    k = _normalize_lookup_key(pd)
    if k in _SUBORDINATOR_TOKENS:
      return True
    if k.startswith(("यत्", "यद्", "याव", "यत्र", "यदा", "यथा", "यदि")):
      return True
  return False


def _is_at_padadi(
  idx: int,
  pada_bare: str,
  prev_bare: str,
  vp_bare_norm: str,
) -> bool:
  """Strict pāda/clause-initial test matching `auditor.py`'s `non_initial_61198_vocative` check."""
  if idx == 0:
    return True
  if prev_bare in ("आह", "उवाच", "आहुः", "इति"):
    return True
  stem_probe = re.sub(r"[ःम्स््]$", "", _normalize_lookup_key(pada_bare))
  if len(stem_probe) >= 3 and re.search(rf"(?:^|[।॥\n]\s*){re.escape(stem_probe)}(?:[\s।॥ःम्स््]|$)", vp_bare_norm):
    return True
  return False


def _is_plausible_vocative_shape(key: str) -> bool:
  """Reject obvious non-vocative shapes (tiny halanta fragments, particles, `-इ`/`-उ` nominals, oblique/plural endings)."""
  if not key or len(key) < 2:
    return False
  if key in ("नमः", "स्वस्ति", "स्वाहा", "स्वधा", "वषट्", "मः", "मस्तु", "अस्तु", "भवतु", "प्रीणातु"):
    return False
  # Short 2-3 char halanta fragments like `रस्`, `दम्`, `कक्`, `निक्`, `सत्`, `भ्यस्`
  if key.endswith("्") and len(key) <= 4 and key not in ("मरुत्", "भगवन्", "राजन्", "आत्मन्", "ब्रह्मन्"):
    return False
  if key.endswith(("म्", "स्य", "ाय", "ात्", "ेन", "ेण", "ेषु", "ासु", "भिः", "भ्यः", "नाम्", "णाम्", "ायाः", "ायाम्", "ायै", "तु", "न्तु", "ति", "न्ति")):
    return False
  # `-इ` final nouns take vocative `-ए` (e.g. `मूर्ते`, `हरे`, `अग्ने`), not `-इ` (except neuter `वारि`/`अक्षि`)
  if key.endswith("ि") and key not in ("अक्षि", "वारि", "दधि", "अस्थि", "सक्थि"):
    return False
  return True


def _derive_vaikhaanasa_paninian_provenance(
  pada_us: str,
  pada_bare: str,
  marks: tuple[str, ...],
  lex: UnifiedVedicLexicon,
) -> tuple[str, str]:
  """Derive a genuine, validator-clean Pāṇinian/Phiṭsūtra rule matching `marks` for late/unique Vaikhānasa words.

  Returns `(display_pada_us, prov_rule)` or `("", "")` if no genuine rule matches `marks`.
  """
  n_acc = sum(1 for m in marks if m)
  n_syl = len(marks)
  if n_acc != 1 or n_syl == 0:
    return "", ""
  key = _normalize_lookup_key(pada_bare)
  if not key or not _DEVANAGARI_RE.search(key):
    return "", ""
  acc_idx = next(i for i, m in enumerate(marks) if m)

  # 1. Existing exact suffix/kṛdanta/compound derivators in `padapatha_fixer` & `shatapatha_solver`
  spec = padapatha_fixer._derive_specific_suffix_accent(key, pada_bare, lex)
  if spec is not None and spec[0] == marks:
    return pada_us, spec[1]

  for cf in (pada_bare, key):
    derivs = shatapatha_solver._derive_paninian_krdanta_and_compound_accents(cf, lex)
    for d_mks, d_rule in derivs:
      if d_mks == marks:
        return pada_us, d_rule

  # 2. Stem-final antodātta position (last syl, or penultimate before 2-syllable `सुप्` case ending)
  is_stem_final = (acc_idx == n_syl - 1) or (
    n_syl >= 3 and acc_idx == n_syl - 2 and key.endswith(_TWO_SYL_SUP_ENDINGS)
  )
  is_initial = acc_idx == 0

  # 3. Genuine Pāṇinian taddhita / kṛdanta suffix rules matching `marks`
  # `-इक` (`ठञ्` ādyudātta पा॰ ६.१.१९७ vs `ठक्` antodātta पा॰ ६.१.१६५)
  if re.search(r"िक(?:ः|म्|स्|ा|ाः|ान्|े|ौ|ाय|ात्|स्य|ेन|ेषु|ेभ्यः|ानाम्|ायाः|ायाम्|ायै)?$", key) and n_syl >= 3:
    if is_initial:
      return pada_us, "ठञ्, ञ्नित्यादिर्नित्यम् पा॰ ६.१.१९७"
    if is_stem_final:
      return pada_us, "ठक्, किति च पा॰ ६.१.१६५"

  # `-इष्ठ` (`इष्ठन् पा॰ ५.३.५५, नित् आद्युदात्तम् पा॰ ६.१.१९७`)
  if re.search(r"िष्ठ(?:ः|म्|ा|ाः|ाय|ात्|स्य|ेन|े|ौ)?$", key) and is_initial and n_syl >= 3:
    return pada_us, "इष्ठन् पा॰ ५.३.५५, नित् पा॰ ६.१.१९७"

  # `-अन`/`-अण` (`ल्युट्, लिति पा॰ ६.१.१९३`)
  # Note: `-अन` fuses its `-अ` onto the stem's final consonant (`पा-ल-नम्`, `द-र्प-णा-य`, `सं-र-क्ष-णा-य`),
  # so the syllable IMMEDIATELY BEFORE `-अन` is `n_syl - n_suffix_syl - 2`!
  # Require `(?<!्)[नण]` so consonant clusters like `-म्ना`/`-त्ना`/`-ग्ना` (`सुशुम्ना`) never match `ल्युट्`.
  m_ana = re.search(r"(?<!्)([नण])(?:ः|म्|स्|ा|ाः|ाय|ात्|स्य|ेन|ेण|े|ौ|ानि|ाणि|ेषु|ेभ्यः|ानाम्|ाणाम्)?$", key)
  if m_ana and n_syl >= 3:
    n_suffix_syl = 2 if key.endswith(_TWO_SYL_SUP_ENDINGS) else 1
    lit_pos = n_syl - n_suffix_syl - 2
    if acc_idx == lit_pos and lit_pos >= 0:
      return pada_us, "ल्युट्, लिति पा॰ ६.१.१९३"

  # `-मय` (`मयट् च पा॰ ४.३.१४३, प्रत्ययस्वरः पा॰ ३.१.३`)
  if re.search(r"मय(?:ः|म्|स्|ा|ाः|ाय|ात्|स्य|ेन|े|ौ|ी|ीम्|्या|्यै|्याः)?$", key) and n_syl >= 3:
    n_suffix_syl = 2 if key.endswith(_TWO_SYL_SUP_ENDINGS) else 1
    if acc_idx == n_syl - n_suffix_syl - 1:
      return pada_us, "मयट् पा॰ ४.३.१४३, प्रत्ययस्वरः पा॰ ३.१.३"

  # Causative `-अयन्`/`-अयति`/`-अयते`/`-अयन्ती` (`णिच् पा॰ ३.१.२६, प्रत्ययस्वरः पा॰ ३.१.३`)
  if re.search(r"य(?:न्|न्तम्|न्तः|न्ती|न्तीम्|ति|न्ति|ते|न्ते|तु|न्तु|सि|थ|मि|मः)$", key) and n_syl >= 3:
    n_end_syl = 2 if re.search(r"(?:न्तम्|न्तः|न्ती|न्तीम्|न्ति|न्ते|न्तु|यति|यते|यतु|यसि|यमि|यमः)$", key) else 1
    if acc_idx in (n_syl - 2, n_syl - n_end_syl - 1) and acc_idx >= 1:
      return pada_us, "णिच् पा॰ ३.१.२६, प्रत्ययस्वरः पा॰ ३.१.३"

  # `-तः` (`तसिल् पा॰ ५.३.७`)
  if key.endswith("तः") and n_syl >= 3 and acc_idx == n_syl - 2:
    return pada_us, "तसिल् पा॰ ५.३.७, प्रत्ययस्वरः पा॰ ३.१.३"

  # `-मत्`/`-वत्` (`मतुप्`)
  if re.search(r"[मव](?:त्|ान्|न्तम्|न्तः|न्तौ|ता|ते|तः|ति|ताम्|ती|तीम्|त्या|त्यै|त्याः|द्भिः|द्भ्यः)$", key) and n_syl >= 3:
    if is_stem_final or acc_idx == n_syl - 2:
      return pada_us, "मतुप्, प्रत्ययस्वरः पा॰ ३.१.३"
    return pada_us, "मतुप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४"

  # `-अक`/`-क` (`कप् पा॰ ५.४.१५४`, `कन् पा॰ ६.१.१९७`, `ण्वुल् पा॰ ६.१.१९३`)
  if re.search(r"क(?:ः|म्|स्|ा|ाः|ाय|ात्|स्य|ेन|े|ौ|ान्|ेषु|ेभ्यः|ानाम्)?$", key) and n_syl >= 3:
    if is_stem_final:
      return pada_us, "कप् पा॰ ५.४.१५४, प्रत्ययस्वरः पा॰ ३.१.३"
    if is_initial:
      return pada_us, "कन्, नित् आद्युदात्तम् पा॰ ६.१.१९७"
    n_suffix_syl = 2 if key.endswith(_TWO_SYL_SUP_ENDINGS) else 1
    if acc_idx == n_syl - n_suffix_syl - 1:
      return pada_us, "ण्वुल्, लिति पा॰ ६.१.१९३"

  # `-अन्त्`/`-अन्ती` (`शतृ`)
  if re.search(r"(?:न्|न्तः|न्तम्|न्तौ|न्ती|न्तीम्|न्त्या|न्त्यै|न्त्याः|न्त्याम्|न्तः|द्भिः|द्भ्यः)$", key) and n_syl >= 2:
    if is_stem_final or acc_idx == n_syl - 1:
      return pada_us, "शतृ, प्रत्ययस्वरः पा॰ ३.१.३"

  # `-आन`/`-मान` (`शानच्, चितः पा॰ ६.१.१६३`)
  if re.search(r"मा?[नण](?:ः|म्|ा|ाः|ाम्|ाय|ात्|स्य|ेन|ेण|े|ौ|ान्)$", key) and n_syl >= 3:
    if is_stem_final:
      return pada_us, "शानच्, चितः पा॰ ६.१.१६३"

  # `-ति` (`क्तिन्`)
  if re.search(r"(?:तिः|तिम्|त्या|त्यै|त्याः|त्याम्|तये|तयः|तीनाम्|तिषु)$", key) and n_syl >= 2:
    if is_initial:
      return pada_us, "क्तिन्, नित् पा॰ ६.१.१९७"
    if is_stem_final or acc_idx == n_syl - 1:
      return pada_us, "क्तिन्, प्रत्ययस्वरः पा॰ ३.१.३"

  # `-त`/`-न`/`-ष्ट`/`-प्त`/`-क्त` (`क्तः`)
  if re.search(r"(?:त|न|ष्ट|प्त|क्त|द्ध|ढ)(?:ः|म्|स्|ा|ाः|ाम्|ाय|ात्|स्य|ेन|े|ौ|ान्|ेषु|ेभ्यः|ानाम्|ायाः|ायाम्|ायै)?$", key) and n_syl >= 2:
    if is_stem_final:
      return pada_us, "क्तः, प्रत्ययस्वरः पा॰ ३.१.३"

  # 4. Compound (समासः) rules — hyphenated OR starts with a known compound prefix and len >= 4
  is_comp = "-" in pada_bare or (
    n_syl >= 3
    and any(key.startswith(pf) and len(key) >= len(pf) + 2 for pf in _KNOWN_COMPOUND_PREFIXES)
  )
  if is_comp:
    if is_stem_final:
      return pada_us, "समासस्य पा॰ ६.१.२२३"
    if is_initial:
      if key.startswith(("अ", "अन्")) and (pada_bare.startswith(("अ-", "अन्-")) or n_syl >= 3):
        return pada_us, "नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२"
      return pada_us, "बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२"
    return pada_us, "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"

  # 5. Simplex nominals
  if is_stem_final:
    return pada_us, "फिषोऽन्त उदात्तः फि॰ १.१"
  # Vṛddhi-initial taddhita (`सा᳓र्व`, `वै᳓खानस`, `दै᳓विक`, `शा᳓रीर`, `भौ᳓तिक`)
  if is_initial and re.match(r"^[क-ह]?[ाैौ]", key) and n_syl >= 2:
    return pada_us, "तद्धितः ञित्/नित् आद्युदात्तम् पा॰ ६.१.१९७"
  return "", ""


def _sanitize_provenance_for_ctx(
  prov: str,
  pada_us: str,
  pada_bare: str,
  marks: tuple[str, ...],
  at_padadi: bool,
  lex: UnifiedVedicLexicon,
  *,
  has_subord: bool = True,
) -> tuple[str, str]:
  """Clean provenance: strip invalid `पा॰ ६.१.१९८` mid-pāda, invalid `पा॰ ८.१.१९` on non-vocatives,
  invalid `पा॰ ८.१.६६` without `यद्`/verb, and upgrade bare `मूल-पाठः` / `अनाम्नातम् (अनुमानम्)` with verified Pāṇinian derivations."""
  p = normalize_panini_abbreviations(prov)
  key = _normalize_lookup_key(pada_bare)

  # 1. Never allow `पा॰ ६.१.१९८` unless genuinely at pāda/clause start and plausible vocative shape
  if (not at_padadi or not _is_plausible_vocative_shape(key)) and "६.१.१९८" in p:
    p = re.sub(r"(?:पादादिः\s*)?(?:आमन्त्रितम्\s*)?(?:आद्युदात्तम्,?\s*)?पा॰\s*६\.१\.१९८,?\s*", "", p).strip(" ,;")

  # 2. Never allow `पा॰ ८.१.१९` on non-vocative shapes (`रस्`, `दम्`, `कक्`, `निक्`, `मूर्ति`, `नमः`)
  if "८.१.१९" in p and not _is_plausible_vocative_shape(key):
    p = re.sub(r"(?:अपादादिः|अपादादौ)\s*आमन्त्रितम्\s*अनुदात्तम्,?\s*पा॰\s*८\.१\.१९,?\s*", "", p).strip(" ,;")

  # 2b. Never cite `पा॰ ८.१.६६` (तिङ्-adhikāra) on non-tiṅanta words or when no `यद्` subordinator is in clause
  if "८.१.६६" in p and (not has_subord or not lex.analyze_morph(key)["is_tinanta"]):
    p = re.sub(r"यद्वृत्तान्नित्यम्\s*पा॰\s*८\.१\.६६,?\s*", "", p).strip(" ,;")

  # 2b2. Zero-accent non-initial Vedic vocative (`अदिति`, `अग्ने`, `इन्द्र`) needs explicit `पा॰ ८.१.१९`
  if (
    sum(1 for m in marks if m) == 0
    and not at_padadi
    and key in _VEDIC_VOCATIVE_WORDS
    and not any(r in p for r in ("८.१.", "२.४."))
  ):
    p = f"अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, {p}" if p else "अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९"

  # 2c. Periphrastic future (`लुट्`, e.g. `क्षरितासि`) is exempt from `पा॰ ८.१.२८` by `न लुट् पा॰ ८.१.२९`
  if "८.१.२८" in p and re.search(r"ता(?:सि|स्मि|स्मः|स्थ|स्वः|स्थः)$", key):
    p = re.sub(r"तिङन्तम्\s*अनुदात्तम्,?\s*पा॰\s*८\.१\.२८,?\s*", "न लुट् पा॰ ८.१.२९, ", p).strip(" ,;")

  # 2d. Ensure dual-accent compounds carry canonical compound hyphen (e.g. `स᳓दसस्प᳓तिम्` -> `स᳓दसस्-प᳓तिम्`)
  if sum(1 for m in marks if m) == 2 and "-" not in pada_us and _is_dual_accent_word(key):
    for stem_pat, repl in (
      (r"(स[\u1cd3\u1cd9]*द[\u1cd3\u1cd9]*स[\u1cd3\u1cd9]*स्)(प)", r"\1-\2"),
      (r"(बृ[\u1cd3\u1cd9]*ह[\u1cd3\u1cd9]*स्)(प)", r"\1-\2"),
      (r"(ब्र[\u1cd3\u1cd9]*ह्म[\u1cd3\u1cd9]*ण[\u1cd3\u1cd9]*स्)(प)", r"\1-\2"),
      (r"(व[\u1cd3\u1cd9]*न[\u1cd3\u1cd9]*स्)(प)", r"\1-\2"),
      (r"(वा[\u1cd3\u1cd9]*च[\u1cd3\u1cd9]*स्)(प)", r"\1-\2"),
      (r"(ज[\u1cd3\u1cd9]*ग[\u1cd3\u1cd9]*त[\u1cd3\u1cd9]*स्)(प)", r"\1-\2"),
    ):
      new_u = re.sub(stem_pat, repl, pada_us, count=1)
      if new_u != pada_us:
        pada_us = new_u
        break

  # 3. If provenance fell back to `मूल-पाठः` or `अनाम्नातम् (अनुमानम्)` (or became empty), try verified Pāṇinian derivation
  if not p or p in ("मूल-पाठः", "अनाम्नातम् (अनुमानम्)") or "अनाम्नातम्" in p:
    disp, d_rule = _derive_vaikhaanasa_paninian_provenance(pada_us, pada_bare, marks, lex)
    if d_rule:
      if "अनाम्नातम्" in p:
        p = re.sub(r"(?:,\s*)?अनाम्नातम्\s*\(अनुमानम्\)", "", p).strip(" ,;")
        p = f"{p}, {d_rule}" if p else d_rule
      else:
        p = d_rule
      if disp:
        pada_us = disp
  return pada_us, normalize_panini_abbreviations(p)


def _prov_has_strong_authority(prov: str) -> bool:
  """Return True if `prov` has a counted Vedic corpus tag OR a genuine Pāṇinian/Phiṭ/Uṇādi sūtra (not MW-only/rubberstamp)."""
  if not prov or "अनाम्नातम्" in prov or "मूल-पाठः" in prov:
    return False
  if _COUNTED_CORPUS_RE.search(prov):
    return True
  if any(k in prov for k in ("पा॰", "फि॰", "उणादि")):
    return True
  return False


def _is_rv_av_only_prov(prov: str) -> bool:
  """Return True if `prov` cites only `*RV*`/`*AV*` without any Yajurveda corpus or Pāṇinian rule."""
  if any(k in prov for k in ("पा॰", "फि॰", "उणादि")):
    return False
  return bool(_RV_AV_ONLY_RE.search(prov)) and not bool(_NON_RV_AV_CORPUS_RE.search(prov))


@dataclasses.dataclass
class VaikhaanasaPadapathaResult:
  vp_body: str  # US-accented VP with [[OLD|NEW]] suggestions (or yantra-svara if unaccented)
  pp_summary: str  # `पद-पाठः (यान्त्रिकः)` or `पद-पाठः (यान्त्रिकः - N/P व्यत्यस्त-स्वराः)`
  pp_lines: list[str]
  n_vyat: int
  n_padas: int
  is_yantra_svara: bool
  sandhi_ok: bool
  sandhi_detail: str
  parallel_ref_id: str = ""


def build_vaikhaanasa_padapatha(
  vp_us_text: str,
  mula_dep_text: str,
  lex: UnifiedVedicLexicon,
  counter: VedicCorpusCounter,
  ref_index: VedicReferenceIndex | None = None,
  *,
  is_litany: bool = False,
  is_korvai: bool = False,
) -> VaikhaanasaPadapathaResult:
  """Generate bulleted `पद-पाठः (यान्त्रिकः...)` and `[[OLD|NEW]]` suggestions for one Vaikhānasa mantra."""
  vp_raw = vp_us_text.strip()
  vp_norm = normalize_vaikhaanasa_orthography(vp_raw)
  vp_bare_norm = accent.strip_accents(vp_norm)

  if not vp_bare_norm or not _DEVANAGARI_RE.search(vp_bare_norm):
    return VaikhaanasaPadapathaResult(
      vp_body=vp_raw,
      pp_summary="पद-पाठः (यान्त्रिकः)",
      pp_lines=[],
      n_vyat=0,
      n_padas=0,
      is_yantra_svara=False,
      sandhi_ok=True,
      sandhi_detail="",
    )

  # Check if source actually had accents
  n_us_marks = len(_US_ACC_RE.findall(vp_norm))
  n_words = max(1, len(vp_bare_norm.split()))
  mula_had_accents = n_us_marks > 0 and not (n_words >= 8 and n_us_marks / n_words < 0.12)

  padas_bare, clause_ids = _split_for_pada_analysis(vp_bare_norm, lex, is_litany=is_litany)
  if not padas_bare:
    return VaikhaanasaPadapathaResult(
      vp_body=vp_raw,
      pp_summary="पद-पाठः (यान्त्रिकः)",
      pp_lines=[],
      n_vyat=0,
      n_padas=0,
      is_yantra_svara=not mula_had_accents,
      sandhi_ok=True,
      sandhi_detail="",
    )

  clause_starts = {0} | {i for i in range(1, len(clause_ids)) if clause_ids[i] != clause_ids[i - 1]}

  # Parallel mantra lookup in RV/TS/TB/TK/AV/VS-M/VS-K/MS/KS
  par_map: dict[int, tuple[tuple[str, ...], str]] = {}
  par_ref_id = ""
  if ref_index is not None and not is_litany and not is_korvai and len(padas_bare) >= 4:
    hit = ref_index.find_best_parallel_mantra(vp_bare_norm, prefer_sources=VAIKHAANASA_PREFER_SOURCES)
    if hit is not None:
      par, _ov = hit
      if has_us_accents(par.vp_us):
        par_map = _align_parallel_mantra_padas(padas_bare, par.vp_us, par.source, lex)
        par_ref_id = f"{par.source}:{par.ref_id}"

  # Mode B: completely unaccented source -> de-novo यन्त्र-स्वरः
  if not mula_had_accents:
    ctxs = _detect_clause_contexts(padas_bare, vp_bare_norm, lex, clause_ids=clause_ids)
    for i, pd in enumerate(padas_bare):
      prev_b = _normalize_lookup_key(padas_bare[i - 1]) if i > 0 else ""
      if ctxs[i].get("is_clause_start") and not _is_at_padadi(i, pd, prev_b, vp_bare_norm):
        ctxs[i] = dict(ctxs[i], is_clause_start=False)
    solved = _solve_unaccented_padas_viterbi(
      padas_bare, ctxs, lex, counter, VAIKHAANASA_PROVENANCE_CORPORA, par_map, sister_corpus="TS"
    )
    solved_marks = _normalize_non_jatya_svarita_marks(padas_bare, [m for m, _ in solved])
    pp_lines: list[str] = []
    for i, (pd, mks, (_, reason)) in enumerate(zip(padas_bare, solved_marks, solved)):
      us_w = _fast_apply_us_marks(pd, mks)
      nxt_pd = padas_bare[i + 1] if i + 1 < len(padas_bare) else ""
      prev_b = _normalize_lookup_key(padas_bare[i - 1]) if i > 0 else ""
      at_padadi = _is_at_padadi(i, pd, prev_b, vp_bare_norm)
      prov = _build_provenance_for_pada(
        us_w, pd, mks, ctxs[i], nxt_pd, lex, counter, VAIKHAANASA_PROVENANCE_CORPORA,
        rule_hint=reason, from_mula=False,
      )
      us_w, prov = _sanitize_provenance_for_ctx(prov, us_w, pd, mks, at_padadi, lex)
      pp_lines.append(f"- {us_w} ({prov})" if prov else f"- {us_w}")
    vp_filled = _project_solved_accents_to_vp(accent.strip_accents(vp_raw), padas_bare, solved_marks)
    s_ok, _s_idx, s_det, _ = verify_mantra_sandhi(padas_bare, vp_bare_norm)
    return VaikhaanasaPadapathaResult(
      vp_body=vp_filled,
      pp_summary="पद-पाठः (यान्त्रिकः)",
      pp_lines=pp_lines,
      n_vyat=0,
      n_padas=len(pp_lines),
      is_yantra_svara=True,
      sandhi_ok=s_ok,
      sandhi_detail=s_det,
      parallel_ref_id=par_ref_id,
    )

  # Mode A: accented source (`मूलम् - १९४५` or existing `07_pAramAtmikopaniShat`)
  pada_marks, _ = _project_us_marks_onto_padas(
    padas_bare, vp_norm, set(), lex, clause_starts=clause_starts
  )

  # Refine fused unattested multi-accent non-dual tokens (e.g. `म᳓नस्त्व᳓म्` -> `मनः` + `त्वम्`, `प᳓रिता᳓` -> `परि` + `ता`),
  # while NEVER chopping attested single words like `पुरुषाय` into `पुरु` + `षाय`!
  refined_bare: list[str] = []
  refined_cids: list[int] = []
  did_refine = False
  for pd, cid, mks in zip(padas_bare, clause_ids, pada_marks):
    pd_key = _normalize_lookup_key(pd)
    fh = lex.lookup_form(pd_key)
    is_known_word = bool(fh) and pd_key != "परिता"
    if (
      sum(1 for m in mks if m) > 1
      and not _is_dual_accent_word(pd_key)
      and not is_known_word
      and len(pd_key) >= 4
    ):
      sub = _try_split_multi_accent_pada(pd, mks, lex)
      if (
        sub
        and len(sub) >= 2
        and all(
          bool(lex.lookup_form(_normalize_lookup_key(sp)))
          and not (sp.endswith("्") and len(sp) <= 2)
          for sp in sub
        )
      ):
        refined_bare.extend(sub)
        refined_cids.extend([cid] * len(sub))
        did_refine = True
        continue
    refined_bare.append(pd)
    refined_cids.append(cid)

  if did_refine:
    padas_bare = refined_bare
    clause_ids = refined_cids
    clause_starts = {0} | {i for i in range(1, len(clause_ids)) if clause_ids[i] != clause_ids[i - 1]}
    pada_marks, _ = _project_us_marks_onto_padas(
      padas_bare, vp_norm, set(), lex, clause_starts=clause_starts
    )
    if par_ref_id and ref_index is not None:
      hit = ref_index.find_best_parallel_mantra(vp_bare_norm, prefer_sources=VAIKHAANASA_PREFER_SOURCES)
      if hit is not None and has_us_accents(hit[0].vp_us):
        par_map = _align_parallel_mantra_padas(padas_bare, hit[0].vp_us, hit[0].source, lex)

  # Preserve raw projected marks (`raw_pada_marks`) so arrow `ar` reflects actual `to_US_accents(मूलम्)` `᳙`
  # (preventing `mula_svarita_misread`), while normalizing non-jātya `᳙` -> `᳓` on non-arrow targets (`pada_marks`)!
  raw_pada_marks = list(pada_marks)
  pada_marks = _normalize_non_jatya_svarita_marks(padas_bare, pada_marks)

  ctxs = _detect_clause_contexts(padas_bare, vp_bare_norm, lex, clause_ids=clause_ids)
  # Enforce strict pāda/clause-start for `पा॰ ६.१.१९८` matching `auditor.py`
  for i, pd in enumerate(padas_bare):
    prev_b = _normalize_lookup_key(padas_bare[i - 1]) if i > 0 else ""
    if ctxs[i].get("is_clause_start") and not _is_at_padadi(i, pd, prev_b, vp_bare_norm):
      ctxs[i] = dict(ctxs[i], is_clause_start=False)
    if _has_same_clause_subordinator(padas_bare, clause_ids, i):
      ctxs[i] = dict(ctxs[i], in_subordinate=True)

  # Pre-solve expected Vedic accents with Viterbi + parallel map for audit comparison
  solved_viterbi = _solve_unaccented_padas_viterbi(
    padas_bare, ctxs, lex, counter, VAIKHAANASA_PROVENANCE_CORPORA, par_map, sister_corpus="TS"
  )

  fixed_marks: list[tuple[str, ...]] = list(pada_marks)
  pp_lines = []
  n_vyat = 0

  for i, (pd, mks) in enumerate(zip(padas_bare, pada_marks)):
    key = _normalize_lookup_key(pd)
    nxt = padas_bare[i + 1] if i + 1 < len(padas_bare) else ""
    prev_b = _normalize_lookup_key(padas_bare[i - 1]) if i > 0 else ""
    at_padadi = _is_at_padadi(i, pd, prev_b, vp_bare_norm)
    n_acc = sum(1 for m in mks if m)
    ar_us = _fast_apply_us_marks(pd, mks)

    cand_mks, cand_reason = solved_viterbi[i]
    cand_mks = _normalize_non_jatya_svarita_marks([pd], [cand_mks])[0]
    # Guard sense-sensitive homographs (`वेदः` Śruti -> ādyudātta `वे᳓दः`, `धर्मः` -> `ध᳓र्मः`, `अन्तकः` -> `अ᳓न्तकः`)
    if key in ("वेदः", "वेदम्", "वेदाः", "वेदेन", "वेदात्", "वेदस्य", "वेदे") and cand_mks == ("", "U"):
      if not any(kw in vp_bare_norm for kw in ("दर्भ", "बर्हि", "मुष्टि", "कुश", "शिखा")):
        cand_mks = ("U", "")
        cand_reason = "पा॰ ६.१.२०३"
    elif key in ("धर्मः", "धर्मम्", "धर्मात्", "धर्माम्", "धर्माय", "धर्मे") and cand_mks == ("", "U"):
      cand_mks = ("U", "")
      cand_reason = "पा॰ ६.१.१९७"
    elif key in ("अन्तकः", "अन्तकम्", "अन्तकाय", "अन्तकात्") and cand_mks == ("", "", "U"):
      cand_mks = ("U", "", "")
    cand_us = _fast_apply_us_marks(pd, cand_mks)

    ar_ex, ar_st = _corpus_attestation_strength(ar_us, counter)
    cand_ex, cand_st = _corpus_attestation_strength(cand_us, counter)
    cand_n_acc = sum(1 for m in cand_mks if m)
    has_subord = bool(ctxs[i].get("in_subordinate") or _has_same_clause_subordinator(padas_bare, clause_ids, i))

    err_kind = ""
    if n_acc > 2 or (n_acc > 1 and not _is_dual_accent_word(key)):
      err_kind = "अनेकोदात्त-दोषः पा॰ ६.१.१५८"
    elif n_acc > 0 and key in ALWAYS_ANUDATTA_ENCLITICS:
      err_kind = "अनुदात्तम्, पा॰ ८.१.१८"
    elif (
      n_acc > 0
      and key in UPASARGA_DEVA_SET
      and nxt
      and i + 1 < len(pada_marks)
      and sum(1 for m in solved_viterbi[i + 1][0] if m) > 0
      and sum(1 for m in pada_marks[i + 1] if m) > 0
      and (nxt_m := lex.analyze_morph(_normalize_lookup_key(nxt)))["is_tinanta"]
      and not nxt_m.get("has_non_krt_subanta")
    ):
      # Accented gati immediately preceding an accented finite verb violates `तिङि चोदात्तवति पा॰ ८.१.७१`!
      cand_mks = tuple("" for _ in mks)
      cand_us = _fast_apply_us_marks(pd, cand_mks)
      cand_reason = "तिङि चोदात्तवति पा॰ ८.१.७१"
      err_kind = "तिङि चोदात्तवति पा॰ ८.१.७१"
    elif (
      n_acc == 0
      and key not in ALWAYS_ANUDATTA_ENCLITICS
      and key not in AMBIGUOUS_ENCLITICS
      and (key not in UPASARGA_DEVA_SET or (key == "सु" and not (nxt and lex.analyze_morph(_normalize_lookup_key(nxt))["is_tinanta"])))
      and key not in ANVADESHA_2432
      and key not in ANVADESHA_2434
      and key not in _VEDIC_VOCATIVE_WORDS
      and not ctxs[i].get("is_amredita")
    ):
      morph = lex.analyze_morph(key)
      is_verb_or_voc = morph["is_tinanta"] or (
        morph["voc_possible"] and not at_padadi and _is_plausible_vocative_shape(key)
      )
      if not is_verb_or_voc and cand_n_acc > 0:
        # Non-enclitic, non-verb, non-vocative word CANNOT be zero-accent (`पा॰ ६.१.१५८`)!
        # Do not let stray unaccented corpus hits (e.g. `पराय` 5 vs `परा᳓य` 100+, `त्वम्` 12 vs `त्व᳓म्` 3000+) block repair,
        # while still respecting YV-only overrides when `cand` lacks YV attestation.
        if ar_ex == 0 or cand_ex >= max(2, 2 * ar_ex) or (cand_st >= 10 and cand_st > 3 * ar_ex):
          err_kind = "स्वर-लोपः"
    elif cand_mks != mks and not is_korvai:
      # Check misaccented `ल्यप्` (final `-य` udātta violates `लिति पा॰ ६.१.१९३`!)
      spec_deriv = padapatha_fixer._derive_specific_suffix_accent(key, pd, lex)
      if (
        spec_deriv is not None
        and "ल्यप्" in spec_deriv[1]
        and mks
        and mks[-1]
        and spec_deriv[0] != mks
      ):
        cand_mks = spec_deriv[0]
        cand_us = _fast_apply_us_marks(pd, cand_mks)
        cand_reason = spec_deriv[1]
        err_kind = spec_deriv[1]
      # Case A: Strong parallel Vedic mantra agrees with cand_mks and ar is unattested
      elif i in par_map and par_map[i][0] == cand_mks and ar_ex == 0 and (cand_ex > 0 or cand_n_acc == 0):
        err_kind = f"समानमन्त्र-स्वरः ({par_map[i][1]})"
      # Case B: Unambiguous corpus attestation proves ar_us wrong
      elif (
        n_acc > 0
        and ar_ex == 0
        and ar_st == 0
        and cand_n_acc > 0
        and (cand_ex >= 2 or cand_st >= 10)
        and not _has_yv_attestation(ar_us, counter)
      ):
        err_kind = "प्रामाणिक-वेद-स्वरः"
      # Case C: Main-clause finite verb erroneously accented (`पा॰ ८.१.२८`)
      elif (
        n_acc > 0
        and cand_n_acc == 0
        and ("पा॰ ८.१.२८" in cand_reason or key in _UNAMBIGUOUS_COPULA_VERBS)
        and not at_padadi
        and not has_subord
        and (ar_ex == 0 or key in _UNAMBIGUOUS_COPULA_VERBS)
      ):
        morph = lex.analyze_morph(key)
        if morph["is_tinanta"] and not morph.get("has_non_krt_subanta") and not morph.get("is_avyaya"):
          err_kind = "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८"

    # Guard against `पा॰ ८.१.६६` cited on a verb whose clause has no preceding `यद्`-word
    if "८.१.६६" in cand_reason and not has_subord:
      cand_reason = re.sub(r"यद्वृत्तान्नित्यम्\s*पा॰\s*८\.१\.६६,?\s*", "", cand_reason).strip(" ,;")

    # Build candidate provenance BEFORE committing arrow so we block MW-only / weak RV-AV / rubberstamp arrows!
    emit_arrow = False
    full_prov = ""
    if err_kind and cand_mks != mks:
      prov = _build_provenance_for_pada(
        cand_us, pd, cand_mks, ctxs[i], nxt, lex, counter, VAIKHAANASA_PROVENANCE_CORPORA,
        rule_hint=cand_reason, from_mula=False,
      )
      cand_us, prov = _sanitize_provenance_for_ctx(prov, cand_us, pd, cand_mks, at_padadi, lex, has_subord=has_subord)
      if err_kind and err_kind not in prov and not (err_kind == "स्वर-लोपः" and prov):
        if err_kind == "प्रामाणिक-वेद-स्वरः":
          full_prov = prov
        else:
          full_prov = f"{err_kind}, {prov}" if prov else err_kind
      else:
        full_prov = prov
      full_prov = normalize_panini_abbreviations(full_prov)
      # Strip trailing `अनाम्नातम् (अनुमानम्)` if a genuine Pāṇinian rule (e.g. पा॰ ६.१.१५८) is already present
      if "अनाम्नातम्" in full_prov and any(k in full_prov for k in ("पा॰", "फि॰", "उणादि")):
        full_prov = re.sub(r"(?:,\s*)?अनाम्नातम्\s*\(अनुमानम्\)", "", full_prov).strip(" ,;")

      is_hard_err = err_kind in (
        "अनेकोदात्त-दोषः पा॰ ६.१.१५८",
        "अनुदात्तम्, पा॰ ८.१.१८",
        "तिङि चोदात्तवति पा॰ ८.१.७१",
      )
      is_weak_rv_av = _has_yv_attestation(ar_us, counter) and _is_rv_av_only_prov(full_prov)
      # Never strip a legal dual-accent (`ब्रह्मणस्पते`, `द्यावा`) with `n_acc == 2` -> `1`
      is_false_dual_strip = (n_acc == 2 and cand_n_acc == 1 and _is_dual_accent_word(key))
      if not is_false_dual_strip and (is_hard_err or (_prov_has_strong_authority(full_prov) and not is_weak_rv_av)):
        emit_arrow = True

    if emit_arrow:
      fixed_marks[i] = cand_mks
      n_vyat += 1
      # Use `raw_pada_marks[i]` on arrow LHS so `᳙` present in `to_US_accents(मूलम्)` isn't misreported as `᳓`!
      ar_lhs = _fast_apply_us_marks(pd, raw_pada_marks[i]) if raw_pada_marks[i] != cand_mks else ar_us
      pp_lines.append(f"- {ar_lhs} → **{cand_us}** ({full_prov})" if full_prov else f"- {ar_lhs} → **{cand_us}**")
    else:
      prov = _build_provenance_for_pada(
        ar_us, pd, mks, ctxs[i], nxt, lex, counter, VAIKHAANASA_PROVENANCE_CORPORA,
        from_mula=True,
      )
      ar_disp, prov = _sanitize_provenance_for_ctx(prov, ar_us, pd, mks, at_padadi, lex, has_subord=has_subord)
      pp_lines.append(f"- {ar_disp} ({prov})" if prov else f"- {ar_disp}")

  vp_with_sugs = _apply_vp_suggestions_from_vyat(vp_raw, padas_bare, pada_marks, fixed_marks)
  pp_summary = format_padapatha_summary(n_vyat, len(pp_lines))
  s_ok, _s_idx, s_det, _ = verify_mantra_sandhi(padas_bare, vp_bare_norm)

  return VaikhaanasaPadapathaResult(
    vp_body=vp_with_sugs,
    pp_summary=pp_summary,
    pp_lines=pp_lines,
    n_vyat=n_vyat,
    n_padas=len(pp_lines),
    is_yantra_svara=False,
    sandhi_ok=s_ok,
    sandhi_detail=s_det,
    parallel_ref_id=par_ref_id,
  )


def format_vp_summary_with_vyat(
  base_summary: str,
  n_vyat: int,
  n_padas: int,
  *,
  is_yantra_svara: bool = False,
) -> str:
  """Format `विश्वास-प्रस्तुतिः ...` summary appending `(यन्त्र-स्वरः)` or `(N/P व्यत्यस्त-स्वराः)` cleanly."""
  # Strip any existing trailing `(यन्त्र-स्वरः)` or `(N/P व्यत्यस्त-स्वराः)` tag first
  clean = re.sub(
    r"\s*\((?:यन्त्र-स्वरः|\d+/\d+\s+व्यत्यस्त-स्वराः)\)\s*$",
    "",
    base_summary.strip(),
  )
  if is_yantra_svara:
    return f"{clean} (यन्त्र-स्वरः)"
  if n_vyat > 0 and n_padas > 0:
    return f"{clean} ({n_vyat}/{n_padas} व्यत्यस्त-स्वराः)"
  return clean
