"""Sanskrit fixer helpers.

Core logic is implemented in the Rust extension (`doc_curation._core`); this
module is a thin Python shell preserving the public API.
"""
from indic_transliteration import sanscript

from doc_curation._core import (
  deduce_root as _deduce_root,
  fix_bad_anunaasikas as _fix_bad_anunaasikas,
  fix_avagrahas as _fix_avagrahas,
  fix_lazy_anusvaara as _fix_lazy_anusvaara,
  fix_bad_visargas as _fix_bad_visargas,
  fix_bad_vyanjanaantas as _fix_bad_vyanjanaantas,
  fix_accent_typos as _fix_accent_typos,
  undo_taittirIya_forms as _undo_taittirIya_forms,
  normalize_mAdhyandina as _normalize_mAdhyandina,
  fix_yaNs as _fix_yaNs,
  fix_anunaasikaadi as _fix_anunaasikaadi,
  numerify_shloka_numbering as _numerify_shloka_numbering,
  undo_gretil_analysis as _undo_gretil_analysis,
  seperate_uvaacha as _seperate_uvaacha,
  fix_repha_duplication as _fix_repha_duplication,
  fix_sacred_texts_transliteration as _fix_sacred_texts_transliteration,
  fix_intra_word_bolds as _fix_intra_word_bolds,
  is_minor_roman_change as _is_minor_roman_change,
  is_minor_dev_change as _is_minor_dev_change,
  accept_minor_changes as _accept_minor_changes,
  fix_stray_indic_scripts as _fix_stray_indic_scripts,
  resolve_suggestions as _resolve_suggestions,
  fix_grantha_spaces as _fix_grantha_spaces,
  normalize_south_indian_devanagari as _normalize_south_indian_devanagari,
  fix_devanagari_ocr_artifacts as _fix_devanagari_ocr_artifacts,
  fix_misused_devanagari_symbols as _fix_misused_devanagari_symbols,
  fix_tamil_ocr_midword_spaces as _fix_tamil_ocr_midword_spaces,
  rejoin_devanagari_linewrap_hyphens as _rejoin_devanagari_linewrap_hyphens,
  fix_kannada_ocr_devanagari as _fix_kannada_ocr_devanagari,
)

# Keep for API compatibility (used by accept_minor_changes callers).
SUGGESTION_PATTERN = r"\[\[((?:(?!\[\[|\]\]|\n).)+?)\|((?:(?!\[\[|\n).)+?)\]\]"


def deduce_root(text):
  return _deduce_root(text)

def fix_bad_anunaasikas(text):
  return _fix_bad_anunaasikas(text)

def fix_avagrahas(text):
  return _fix_avagrahas(text)

def fix_lazy_anusvaara(text, script=sanscript.DEVANAGARI, preserve_brackets=False):
  """Convert lazy anusvāra to homorganic nasals while preserving padānta/y-r-l.

  When ``preserve_brackets=True``, inline proofreading annotations of the form
  ``[[OLD|NEW]]`` keep ``OLD`` verbatim while normalizing ``NEW`` and all
  surrounding plain text (and ``[[??]]`` / ``[[Pnnn]]`` markers stay intact).
  """
  return _fix_lazy_anusvaara(text, script, preserve_brackets)

def fix_bad_visargas(text):
  return _fix_bad_visargas(text)

def fix_bad_vyanjanaantas(text):
  return _fix_bad_vyanjanaantas(text)

def fix_accent_typos(text):
  return _fix_accent_typos(text)

def undo_taittirIya_forms(text):
  return _undo_taittirIya_forms(text)

def normalize_mAdhyandina(text, *, normalize_pre_vowel_avagrahas=True, normalize_double_nasal=True):
  """Normalize Vājasaneyi Mādhyandina orthographic and Vedic-accent quirks."""
  return _normalize_mAdhyandina(text, normalize_pre_vowel_avagrahas=normalize_pre_vowel_avagrahas, normalize_double_nasal=normalize_double_nasal)

def fix_yaNs(text):
  return _fix_yaNs(text)

def fix_anunaasikaadi(text, level=0, *args, **kwargs):
  return _fix_anunaasikaadi(text, level)

def numerify_shloka_numbering(text, encoding="कखगघङचछजझञ"):
  return _numerify_shloka_numbering(text, encoding)

def undo_gretil_analysis(text):
  return _undo_gretil_analysis(text)

def seperate_uvaacha(text):
  return _seperate_uvaacha(text)

def fix_repha_duplication(text):
  return _fix_repha_duplication(text)

def fix_sacred_texts_transliteration(text):
  return _fix_sacred_texts_transliteration(text)

def fix_intra_word_bolds(content, *args, **kwargs):
  return _fix_intra_word_bolds(content)

def is_minor_roman_change(old, new):
  return _is_minor_roman_change(old, new)

def is_minor_dev_change(old, new):
  return _is_minor_dev_change(old, new)

def accept_minor_changes(text, suggestion_pattern=SUGGESTION_PATTERN, *args, **kwargs):
  """Accept minor suggestions of the form [[OLD|NEW]] by replacing them with NEW."""
  return _accept_minor_changes(text)

def fix_stray_indic_scripts(text):
  return _fix_stray_indic_scripts(text)

def resolve_suggestions(text, *, strip_page_markers=True):
  return _resolve_suggestions(text, strip_page_markers=strip_page_markers)

def fix_grantha_spaces(text):
  return _fix_grantha_spaces(text)

def normalize_south_indian_devanagari(text, *, normalize_lla=True, fix_grantha_coda_spaces=True, normalize_repha_duplication=True):
  return _normalize_south_indian_devanagari(text, normalize_lla=normalize_lla, fix_grantha_coda_spaces=fix_grantha_coda_spaces, normalize_repha_duplication=normalize_repha_duplication)

def fix_devanagari_ocr_artifacts(text):
  return _fix_devanagari_ocr_artifacts(text)

def fix_misused_devanagari_symbols(text, *, fix_ocr=False):
  return _fix_misused_devanagari_symbols(text, fix_ocr=fix_ocr)

def fix_tamil_ocr_midword_spaces(text):
  return _fix_tamil_ocr_midword_spaces(text)

def rejoin_devanagari_linewrap_hyphens(text):
  return _rejoin_devanagari_linewrap_hyphens(text)

def fix_kannada_ocr_devanagari(text, *, rejoin_linewrap_hyphens=False):
  return _fix_kannada_ocr_devanagari(text, rejoin_linewrap_hyphens=rejoin_linewrap_hyphens)
