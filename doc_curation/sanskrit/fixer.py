import unicodedata

import regex
from indic_transliteration import sanscript, sacred_texts_scheme
from indic_transliteration.sanscript.schemes.brahmic.accent import ACCENTS_PATTERN


def deduce_root(text):
  root = regex.sub(r"([^ा]+)(ः|ं|म्)$", r"\1", text)
  root = regex.sub(r"(.+)(श्रव|मन)ाः$", r"\1\2स्", root)
  root = regex.sub(r"(.+)(त्म|शर्म)ा$", r"\1\2न्", root)
  return root

def fix_bad_anunaasikas(text):
  # Beware of निम्न नृम्ण, गम्यते, तन्मध्य, अस्मिन्काले, मृण्मय, प्राङ्मुखं etc.. - so can't do - r"(?<!्)म्(\**[क-नय-ह])": r"ं\1" etc..
  replacements = {r"[ञणम](्[क-घ])": r"ङ\1", r"[ङनणम](्[च-झ])": r"ञ\1", r"[ञङनम](्[ट-ढ])": r"ण\1", r"म्([श])": r"ं\1",
                  r"ं$": "म्", r"ं(\**\s*[अ-औ।॥])": r"म्\1", r"म्(\**\s+[क-नय-ह])": r"ं\1", "ंल् ": "ल्ँ "}
  output = ""
  for c in regex.split(r"(?<=\n|^)(#.+)(?=\n|$)", text):
    for pattern, replacement in replacements.items():
      c = regex.sub(pattern, replacement, c)
    output += c
  return output

def fix_avagrahas(text):
  replacements = {r"(?<=[ोॆ])’(?=\S)" : "ऽ"}
  for pattern, replacement in replacements.items():
    text = regex.sub(pattern, replacement, text)
  return text

_BRACKET_EDIT_RE = regex.compile(r"\[\[([^|\[\]]*)\|([^\[\]]*)\]\]")
_BRACKET_COMBINED_RE = regex.compile(
  r"(?P<edit>\[\[(?P<old>[^|\[\]]*)\|(?P<new>[^\[\]]*)\]\])"
  r"|(?P<protected>\[\[(?:\s*\?\?\s*|P[^\[\]\n|]*)\]\])"
)


def _fix_lazy_anusvaara_core(text, script=sanscript.DEVANAGARI):
  text = regex.sub("ं+", "ं", text)
  text = regex.sub("ंऽ", "ऽं", text)
  text = regex.sub("ं(?= +[।॥])", "म्", text)
  if not text:
    return text
  # Preserve whitespace exactly: the underlying sanscript routine splits on
  # whitespace and rejoins with single spaces (and doubles whitespace-only
  # strings), so apply it token-by-token to avoid collapsing/duplicating
  # spaces adjacent to [[...]] markers.
  tokens = regex.split(r"(\s+)", text)
  fixed = []
  for tok in tokens:
    if tok == "" or regex.fullmatch(r"\s+", tok):
      fixed.append(tok)
    else:
      fixed.append(sanscript.SCHEMES[script].fix_lazy_anusvaara(tok, ignore_padaanta=True, omit_yrl=True))
  return "".join(fixed)


def fix_lazy_anusvaara(text, script=sanscript.DEVANAGARI, preserve_brackets=False):
  """Convert lazy anusvāra to homorganic nasals while preserving padānta/y-r-l.

  When ``preserve_brackets=True``, inline proofreading annotations of the form
  ``[[OLD|NEW]]`` keep ``OLD`` verbatim while normalizing ``NEW`` and all
  surrounding plain text (and ``[[??]]`` / ``[[Pnnn]]`` markers stay intact).
  """
  if not preserve_brackets or "[[" not in text:
    return _fix_lazy_anusvaara_core(text, script=script)

  parts = []
  last = 0
  for match in _BRACKET_COMBINED_RE.finditer(text):
    if match.start() > last:
      parts.append(_fix_lazy_anusvaara_core(text[last:match.start()], script=script))
    if match.group("edit") is not None:
      old_side, new_side = match.group("old"), match.group("new")
      fixed_new = _fix_lazy_anusvaara_core(new_side, script=script) if new_side.strip() != "??" else new_side
      parts.append(f"[[{old_side}|{fixed_new}]]")
    else:
      # Standalone [[??]] / [[Pnnn]] markers stay verbatim.
      parts.append(match.group("protected"))
    last = match.end()
  if last < len(text):
    parts.append(_fix_lazy_anusvaara_core(text[last:], script=script))
  return "".join(parts)

def fix_bad_visargas(text):
  replacements = {r"(?<=[ि-ौ])ः(?=\s+[अ-औगघङजझञदधनडढणबभमयलवह])": r"र्",
                  r"(?<=[ा])ः(?=\s+[अ-औगघङजझञदधनडढणबभमयरलवह])": r"", r"(?<=[क-ह])ः(\s+)अ": r"ो\1ऽ",
                  r"ः(?=\s+[चछ])": r"श्", r"ः(?=\s+[टठ])": r"ष्", r"ः(?=\s+[तथ])": r"स्",
                  r"(?<=[क-ह])ः(?=\s+[आ-औ])": r"", r"(?<=[क-ह])ः(?=\s*ऽ)": r"ो", }
  c = text
  for pattern, replacement in replacements.items():
    c = regex.sub(pattern, replacement, c)
  return c

def fix_bad_vyanjanaantas(text):
  replacements = {r"त्(?=\s+[चछ])": r"च्", r"त्(?=\s+[जझ])": r"ज्", r"त्(?=\s+[टठ])": r"ट्", r"त्(?=\s+[डढ])": r"ड्",
                  r"त्(?=\s+[अ-औगघदधबभयरलव])": r"द्", r"त्(?=\s+[मन])": r"न्"}
  c = text
  for pattern, replacement in replacements.items():
    c = regex.sub(pattern, replacement, c)
  return c

def fix_accent_typos(text):
  replacements = {
    r"(॒){2,}": r"॒", r"(॑){2,}": r"॑",
    rf"({ACCENTS_PATTERN})(ः)": r"\2\1",
    rf"({ACCENTS_PATTERN})(ँ)+\1?": r"\2\1",
    rf"(?<![यलव]्)(ँ{ACCENTS_PATTERN}?)([यलव]्)": r"\2\1",
    rf"({ACCENTS_PATTERN})([यलव]्ँ)": r"\2\1",
    r"([यलव]्ँ)(वै|वा अ|य॒?ज्ञ|वाव |लो॒?क)": r"\1 \2",  
    "": "३॒॑", "": "१॒॑", "": "ᳶ", r"[]": r"ँ", "": r"॑",
  }
  c = text
  for pattern, replacement in replacements.items():
    c = regex.sub(pattern, replacement, c)
  return c

def undo_taittirIya_forms(text):
  SP_QUOT = r"[\s\"',;*]*"
  # Bad replacements 
  # पृथग्ग्रहणम् rf"({ACCENTS_PATTERN}?)ग्ग्\1": r"ँ\1",
  
  replacements = {
    r"[᳚᳛]": r"॑", r"२?[ꣲ-ꣷ]": r"ँ", r"ग्ं": r"ँ", rf"({ACCENTS_PATTERN})(ग्)?ग्\1": r"ँ\1", 
    rf"ख्({SP_QUOT}[सष])": r"क्\1", rf"थ्({SP_QUOT}[सष])": r"त्\1", rf"फ्({SP_QUOT}[सष])": r"प्\1",
    fr"({ACCENTS_PATTERN})र्\1": r"\1र्",
    rf"(न्)?न्({ACCENTS_PATTERN})": r"\2न्", rf"न्न्({ACCENTS_PATTERN}?){SP_QUOT}।": r"\1न् ।",
    rf"({ACCENTS_PATTERN})(\S्)\1": r"\1\2", 
  }
  # To test - "(॑|॒)(\S्)+\1": r"\1\2"
  c = text
  for pattern, replacement in replacements.items():
    c = regex.sub(pattern, replacement, c)
  return c


_MADHYANDINA_ACCENTS = r"[\u0951-\u0954\u0957\u1cd0-\u1ce8\u1cdf\u1cf4\u1cf8\u1cf9\ua8e0-\ua8f1]"
_MADHYANDINA_VOWELS = "अआइईउऊऋॠऌॡएऐओऔ"


def normalize_mAdhyandina(
  text: str,
  *,
  normalize_pre_vowel_avagrahas: bool = True,
  normalize_double_nasal: bool = True,
) -> str:
  """Normalize Vājasaneyi Mādhyandina orthographic and Vedic-accent quirks.

  1. Moves misplaced Vedic accents off halant conjuncts/codas (``त्॒वा`` -> ``त्वा॒``,
     ``द्वि॒ऽपदीम्॑`` -> ``द्वि॒ऽपदी॑म्``).
  2. Moves Vedic accents placed before a yogavāha to canonical post-yogavāha position
     (``बह्वी᳓ः`` -> ``बह्वीः᳓``, ``बु॒ध्न्य᳙ः`` -> ``बु॒ध्न्यः᳙``), collapsing doubled
     nasals ``ंँ`` -> ``ँ`` and repeated identical accent marks.
  3. Replaces Mādhyandina pre-vowel hiatus avagrahas with spaces
     (``प्र᳓त्युष्टाऽअ᳓रातयः`` -> ``प्र᳓त्युष्टा अ᳓रातयः``; ``॥ऽअ`` -> ``॥ अ``)
     while preserving true *pūrvarūpa* elision avagrahas before consonants.
  4. Replaces bad pausa / prevocalic anusvāras with ``म्`` while preserving trailing accents
     on the preceding vowel (``भागं᳓`` -> ``भाग᳓म्``, ``भा॒गं।`` -> ``भा॒गम्।``).
  """
  if not text:
    return text

  masks: dict[str, str] = {}

  def _mask(prefix: str):
    def _repl(m):
      k = f"§§{prefix}{len(masks)}§§"
      masks[k] = m.group(0)
      return k

    return _repl

  s = regex.sub(r"\+\+\+.*?\+\+\+|\[\[[^\]]+\]\]|\[\^[^\]\n]+\]|https?://\S+", _mask("ANN"), text, flags=regex.DOTALL)
  s = regex.sub(r"<[^>]+>", _mask("TAG"), s)

  s = regex.sub(rf"([क-ह]्)({_MADHYANDINA_ACCENTS}+)([क-ह][ािीुूृॄॢॣेैोौ]?)", r"\1\3\2", s)
  s = regex.sub(rf"([क-ह]्)({_MADHYANDINA_ACCENTS}+)(?![क-हअ-औा-ौ])", r"\2\1", s)
  s = regex.sub(rf"({_MADHYANDINA_ACCENTS}+)([ःंँꣳᳫ᳭ᳮ]+)", r"\2\1", s)
  if normalize_double_nasal:
    s = s.replace("ंँ", "ँ")
    s = regex.sub(rf"(?<![ेैोौ])ं({_MADHYANDINA_ACCENTS}*)म्", r"\1म्", s)
  s = regex.sub(rf"({_MADHYANDINA_ACCENTS}+)([ःंँꣳᳫ᳭ᳮ]+)", r"\2\1", s)
  for acc in ("॒", "॑", "᳓", "᳙"):
    s = regex.sub(rf"{acc}{{2,}}", acc, s)

  if normalize_pre_vowel_avagrahas:
    s = regex.sub(rf"(^|\s)ऽ[ \t]*(?={_MADHYANDINA_ACCENTS}*[{_MADHYANDINA_VOWELS}])", r"\1", s, flags=regex.M)
    s = regex.sub(rf"([।॥,;])ऽ[ \t]*(?={_MADHYANDINA_ACCENTS}*[{_MADHYANDINA_VOWELS}])", r"\1 ", s)
    s = regex.sub(rf"ऽ[ \t]*(?={_MADHYANDINA_ACCENTS}*[{_MADHYANDINA_VOWELS}])", " ", s)

  s = regex.sub(
    rf"(?<![ेैोौ])ं({_MADHYANDINA_ACCENTS}*)(?=\s*(?:$|[।॥,;.\)\]]|§§TAG\d+§§|[{_MADHYANDINA_VOWELS}])|[{_MADHYANDINA_VOWELS}])",
    r"\1म्",
    s,
    flags=regex.M,
  )

  for k, v in masks.items():
    s = s.replace(k, v)
  return s


def fix_yaNs(text):
  replacements = {r"[ुू](?=\s+[अ-ईऋ-औ])": r"्व्", r"[िी](?=\s+[अआउ-औ])": r"्य्", r"[ृॄ](?=\s+[अ-ऊऌ-औ])": r"्र्",
                  r"[ॢॣ](?=\s+[अ-ॠए-औ])": r"्ल्", }
  c = text
  for pattern, replacement in replacements.items():
    c = regex.sub(pattern, replacement, c)
  return c

def fix_anunaasikaadi(text, level=0, *args, **kwargs):
  from md_curation.content_processor import ocr_helper
  text = ocr_helper.misc_manipravaala_typos(text)
  text = fix_bad_anunaasikas(text)
  text = fix_lazy_anusvaara(text)
  if level > 0:
    text = fix_yaNs(text)
    text = fix_bad_vyanjanaantas(text)
  return text

def numerify_shloka_numbering(text, encoding="कखगघङचछजझञ"):
  def transformer(match):
    return "॥%s.%d॥" % (match.group(1), encoding.index(match.group(2)) + 1)

  c = regex.sub(r"॥ *(\d+)[ (]*([%s])[ )]*॥" % encoding, transformer, text)
  return c

def undo_gretil_analysis(text):
  """
  Given text like: "अस्मिन्.वै.लोक.उभये.देव.मनुष्या.आसुः  । ते.देवाः.स्वर्गल्ँ.लोकम्.यन्तो.अग्निम्.ऊचुः  । ",  
  produce : "अस्मिन् वै लोक उभये देव मनुष्या आसुः  । ते देवाः स्वर्गल्ँ लोकं यन्तो ऽग्निम् ऊचुः  । ", 
  though, ideally, it ought to be "देव-मनुष्या". 
  
  :param text: 
  :return: 
  """
  text = text.replace("ंल्", "ल्ँ")
  text = regex.sub(r"म्[\. ]+(?=[अ-औ])", "म् ", text)
  return text

def seperate_uvaacha(text):
  text = regex.sub(r"वाच॥\s*", r"वाच॥\n\n", text)
  return text

def fix_repha_duplication(text):
  text = regex.sub("र्क्ख", "र्ख", text)
  text = regex.sub("र्ग्घ", "र्घ", text)
  text = regex.sub("र्च्छ", "र्छ", text)
  text = regex.sub("र्ज्झ", "र्झ", text)
  text = regex.sub("र्त्थ", "र्थ", text)
  text = regex.sub("र्द्ध", "र्ध", text)
  text = regex.sub("र्ड्ढ", "र्ढ", text)
  text = regex.sub("र्प्फ", "र्फ", text)
  text = regex.sub("र्ब्भ्", "र्भ्", text)
  text = regex.sub("र्व्व", "र्व", text)
  text = regex.sub("र्य्य", "र्य", text)
  text = regex.sub(r"र्([ङञणनमयवशषसहलकगचजतदपब])्\1", r"र्\1", text)
  return text

def fix_sacred_texts_transliteration(text):
  def italicized_fixer(match):
    return sacred_texts_scheme.decode_italicized_text(match.group(1))

  text = regex.sub("_(..?)_", italicized_fixer, text)
  text = sacred_texts_scheme.decode_nonitalicized(text)
  return text

def fix_intra_word_bolds(content, *args, **kwargs):
  content = regex.sub(r"([ऀ-ॣ\u1cd0-\u1cff]*)(\*+)([ऀ-ॣ\u1cd0-\u1cff]+)\2([ऀ-ॣ\u1cd0-\u1cff]+)", r"\2\1\3\4\2", content)
  return content

def _remove_spaces_and_punctuation(text):
  return "".join(char for char in text if not char.isspace() and unicodedata.category(char)[0] not in "PS")

# OLD and NEW may contain footnote refs (eg. [[names160s|names[^151]]]), but not nested markers or newlines: a naive pattern such as r"\[\[([^\|]+)\|(.+?)\]\]" lets a page marker ([[P12]]) swallow the paragraphs that follow it up to the next "|" and "]]".
SUGGESTION_PATTERN = r"\[\[((?:(?!\[\[|\]\]|\n).)+?)\|((?:(?!\[\[|\n).)+?)\]\]"

def is_minor_roman_change(old, new):
  """
  Check whether the only differences between old and new are IAST/ ISO diacritics, spaces or punctuation (including - and +).

  Eg. "śivaṃ" vs "sivam", "devā-lokaḥ" vs "deva loka", "ṛtam" vs "r̥tam" and "tapaḥ + sva" vs "tapa sva" are minor changes, while "rāma" vs "nāma" is not.

  :param old: original text
  :param new: changed text
  :return: True if the change is minor.
  """
  def fold_diacritics(text):
    # IAST/ ISO diacritics decompose to a base Latin letter + combining marks (eg. ā -> a + macron, r̥ -> r + ring below), while devanagari and other scripts are left untouched.
    folded = []
    for char in unicodedata.normalize("NFD", text):
      if folded and unicodedata.category(char).startswith("M") and folded[-1].isascii() and folded[-1].isalpha():
        continue
      folded.append(char)
    return "".join(folded)

  def normalize(text):
    text = fold_diacritics(text or "")
    return _remove_spaces_and_punctuation(text)

  return normalize(old) == normalize(new)

def is_minor_dev_change(old, new):
  """
  Check whether the only differences between old and new (after conversion to ISO 15919) are in spaces, punctuation, anunāsika/ anusvāra or word-final visarga/ s/ r.

  Eg. "अँगुलिः" vs "अंगुलिः", "देवाः" vs "देवास्", "अग्निः" vs "अग्निर्" and "संस्कृतम् ।" vs "संस्कृतम्।" are minor changes, while "रामः" vs "नामः" is not.

  :param old: original text
  :param new: changed text
  :return: True if the change is minor.
  """
  def normalize(text):
    text = sanscript.transliterate(text or "", sanscript.DEVANAGARI, sanscript.ISO)
    text = text.replace("m̐", "ṁ")  # anunAsika and anusvAra are equivalent.
    # Word-final visarga, s and r are equivalent (eg. devaḥ, devas, devar). Non-final s and r are left intact (eg. rasa vs hasa).
    text = regex.sub(r"[ḥsrḤSR](?![A-Za-z\u00C0-\u024F\u0300-\u036F])", "s", text)
    return _remove_spaces_and_punctuation(text)

  return normalize(old) == normalize(new)

def accept_minor_changes(text, suggestion_pattern=SUGGESTION_PATTERN, *args, **kwargs):
  """
  Accept minor suggestions of the form [[OLD|NEW]] (as emitted by LLM proofreading) by replacing them with NEW, while leaving non-minor suggestions intact for manual review.

  A change is minor if it only involves spaces, punctuation, IAST/ ISO diacritics or (for Devanagari) anunāsika/ anusvāra/ visarga variations - see :func:`is_minor_dev_change` and :func:`is_minor_roman_change`.

  Eg. "[[tejaḥ sva|tejaḥsva]]" and "[[रामः|रामस्]]" are accepted, while "[[prarabvaṁ|prārabdhaṁ]]", "[[मातुलंगकैः|मातुलुङ्गकैः]]" and "[[tejaḥ|tejaḥ sva]]" are left intact.

  :param text: text containing [[OLD|NEW]] suggestions.
  :param suggestion_pattern: pattern matching a suggestion, with OLD in group 1 and NEW in group 2. It should not let OLD or NEW span nested markers or lines (see :const:`SUGGESTION_PATTERN`).
  :return: text with minor suggestions applied. Extra args (eg. metadata passed by :meth:`md_curation.file.MdFile.transform`) are ignored.
  """
  def replacer(match):
    old, new = match.group(1), match.group(2)
    if regex.search(r"[\u0900-\u097F]", old + new):
      is_minor = is_minor_dev_change(old, new)
    else:
      is_minor = is_minor_roman_change(old, new)
    return new if is_minor else match.group(0)

  return regex.sub(suggestion_pattern, replacer, text or "")


_STRAY_INDIC_RANGES: tuple[tuple[int, int, str], ...] = (
  (0x0980, 0x09FF, sanscript.BENGALI),
  (0x0A00, 0x0A7F, sanscript.GURMUKHI),
  (0x0A80, 0x0AFF, sanscript.GUJARATI),
  (0x0B00, 0x0B7F, sanscript.ORIYA),
  (0x0B80, 0x0BFF, sanscript.TAMIL),
  (0x0C00, 0x0C7F, sanscript.TELUGU),
  (0x0C80, 0x0CFF, sanscript.KANNADA),
  (0x0D00, 0x0D7F, sanscript.MALAYALAM),
)
_NON_DEVA_VIRAMAS = frozenset({
  "\u09cd", "\u0a4d", "\u0acd", "\u0b4d", "\u0bcd", "\u0c4d", "\u0ccd", "\u0d4d",
})


def fix_stray_indic_scripts(text: str) -> str:
  """Transliterate accidental non-Devanāgarī Indic-script OCR runs back into Devanāgarī.

  Acts only when ``text`` contains Devanāgarī characters so pure non-Devanāgarī
  texts (Telugu, Bengali, Tamil, etc.) are left untouched. Preserves attached
  dependent vowel signs (mātrās) cleanly across runs.
  """
  if not text or not any("\u0900" <= ch <= "\u097f" for ch in text):
    return text or ""
  out: list[str] = []
  i = 0
  n = len(text)
  while i < n:
    cp = ord(text[i])
    hit = next(((lo, hi, sc) for lo, hi, sc in _STRAY_INDIC_RANGES if lo <= cp <= hi), None)
    if hit is None:
      out.append(text[i])
      i += 1
      continue
    lo, hi, sc = hit
    j = i
    while j < n and lo <= ord(text[j]) <= hi:
      j += 1
    chunk = text[i:j]
    if unicodedata.category(chunk[0]).startswith("M"):
      pref = sanscript.transliterate("k", sanscript.HK, sc)
      res = sanscript.transliterate(pref + chunk, sc, sanscript.DEVANAGARI)[1:]
      if res.startswith("्") and chunk[0] not in _NON_DEVA_VIRAMAS:
        res = res[1:]
    else:
      res = sanscript.transliterate(chunk, sc, sanscript.DEVANAGARI)
    out.append(regex.sub(r"्{2,}", "्", res))
    i = j
  return "".join(out)


def resolve_suggestions(text: str, *, strip_page_markers: bool = True) -> str:
  """Resolve ``[[OLD|NEW]]`` proofreading suggestions to clean publishable text.

  Unwraps nested ``[[OLD|[[??]]]]`` markers, picks the primary reading when an
  editorial ``A / B`` slash note leaked into ``NEW``, removes empty deletion
  markers ``[[OLD|]]``, and optionally strips page markers ``[[P123]]``.
  """
  if not text:
    return ""
  s = regex.sub(r"\[\[[^|\n\]]+\|\[\[\?\?\]\]\]\]", "[[??]]", text)
  s = regex.sub(r"(?m)^\s*\[\[\?\?\]\]\s*\n?", "", s)
  if strip_page_markers:
    s = regex.sub(r"(?m)^[ \t]*\[\[P[^|\n\]]*\]\][ \t]*", "", s)
    s = regex.sub(r"[ \t]*\[\[P[^|\n\]]*\]\]", "", s)
  s = regex.sub(r"\[\[[^\n|]+\|\s*\]\][ \t]*", "", s)

  def _pick(m: regex.Match) -> str:
    rep = m.group(2).strip()
    if " / " in rep:
      rep = rep.split(" / ", 1)[0].strip()
    return rep if rep and rep != "??" else m.group(1)

  return regex.sub(SUGGESTION_PATTERN, _pick, s)


_GRANTHA_REPHA_SPACE_RE = regex.compile(
  r"(?<=[\u0905-\u094c\u0902\u093d]) र्(?=[\u0915-\u0939])"
)
_GRANTHA_CLUSTER_SPACE_RE = regex.compile(
  r"(?<=[\u0905-\u094c\u0902\u093d]) "
  r"(च्(?=च|छ)|ज्(?=ज)|ट्(?=ट)|ड्(?=ड)|"
  r"त्(?=त|थ|क|प|त्व|स्म|स्व|स(?!रु))|"
  r"द्(?=द|ध|ब|भ|ग|घ|म)|न्(?=न|म|त|द|ल)|"
  r"प्(?=प)|ब्(?=ब)|म्(?=म|प|ब)|ल्(?=ल)|क्(?=क)|ग्(?=ग)|"
  r"श्(?=च(?![ो]|्यो))|स्(?=स)|ङ्(?=क|ग|म)|ञ्(?=च|ज)|ण्(?=ट|ड|म))"
)
_SOUTH_INDIAN_PROTECT_RE = regex.compile(
  r"\+\+\+.*?\+\+\+|\[\[[^|\n\]]+\||\[\[P[^\]]+\]\]|\[\^[^\]\n]+\]|https?://\S+|<[^>]+>",
  flags=regex.DOTALL,
)


def fix_grantha_spaces(text: str) -> str:
  """Shift Grantha/Telugu-style spaces placed before a sandhi coda back to the word boundary.

  In South-Indian (Grantha/Telugu/Malayalam) Devanāgarī editions, a word-final
  consonant assimilated onto the next word's onset is often printed after the space
  (e.g. ``अभिरता श्चातुर्वर्ण्य``, ``लालिताङ्घ्रि र्मम``, ``सेवका स्सेवया``).
  Preserves ``+++(...)+++``, ``[[OLD|`` suggestion prefixes, ``[[Pnnn]]``, footnotes,
  URLs, and HTML tags verbatim.
  """
  if not text:
    return text
  masks: dict[str, str] = {}

  def _mask(m: regex.Match) -> str:
    k = f"§§SI{len(masks)}§§"
    masks[k] = m.group(0)
    return k

  s = _SOUTH_INDIAN_PROTECT_RE.sub(_mask, text)
  s = _GRANTHA_REPHA_SPACE_RE.sub("र् ", s)
  s = _GRANTHA_CLUSTER_SPACE_RE.sub(r"\1 ", s)
  for k, v in masks.items():
    s = s.replace(k, v)
  return s


def normalize_south_indian_devanagari(
  text: str,
  *,
  normalize_lla: bool = True,
  fix_grantha_coda_spaces: bool = True,
  normalize_repha_duplication: bool = True,
) -> str:
  """Normalize South-Indian Devanāgarī orthographic conventions in classical Sanskrit.

  1. Converts classical South-Indian ``ळ`` to ``ल`` (set ``normalize_lla=False`` for
     Ṛgvedic texts where intervocalic ``ळ`` is phonological).
  2. Fixes Grantha-style spaces placed before a sandhi coda (via :func:`fix_grantha_spaces`).
  3. Simplifies doubled consonants after repha (e.g. ``र्द्ध`` -> ``र्ध``, ``सर्व्व`` -> ``सर्व``).

  Preserves ``+++(...)+++``, ``[[OLD|`` prefixes, ``[[Pnnn]]``, footnotes, URLs,
  and HTML tags verbatim.
  """
  if not text:
    return text
  masks: dict[str, str] = {}

  def _mask(m: regex.Match) -> str:
    k = f"§§SI{len(masks)}§§"
    masks[k] = m.group(0)
    return k

  s = _SOUTH_INDIAN_PROTECT_RE.sub(_mask, text)
  if normalize_lla:
    s = s.replace("ळ", "ल")
  if normalize_repha_duplication:
    s = fix_repha_duplication(s)
  if fix_grantha_coda_spaces:
    s = _GRANTHA_REPHA_SPACE_RE.sub("र् ", s)
    s = _GRANTHA_CLUSTER_SPACE_RE.sub(r"\1 ", s)
  for k, v in masks.items():
    s = s.replace(k, v)
  return s


_DEVA_CONJUNCT_I_RE = regex.compile(r"([\u0915-\u0939])\u093f\u094d([\u0915-\u0939])")
_DEVA_NG_NO_VIRAMA_RE = regex.compile(r"ङ(?=[कखगघ])")
_DEVA_VOWEL_NUKTA_RE = regex.compile(r"([\u0905-\u0914\u093e-\u094c])\u093c")


def fix_devanagari_ocr_artifacts(text: str) -> str:
  """Repair high-precision Devanāgarī OCR/encoding artifacts without altering valid orthography.

  1. Removes stray OCR nukta ``\\u093c`` placed after Devanāgarī vowels or mātrās
     (``कि़ञ्चेति`` -> ``किञ्चेति``, ``जन्माभावे़ऽपि`` -> ``जन्माभावेऽपि``), leaving
     valid nukta consonants (``क़``, ``ख़``, ``ग़``, ``ज़``, ``ड़``, ``ढ़``, ``फ़``) untouched.
  2. Reorders misplaced ``ि्`` inside consonant conjuncts so ``ि`` moves after
     the conjunct (``रज्जि्वति`` -> ``रज्ज्विति``, ``तत्ति्रविधं`` -> ``तत्त्रिविधं``,
     ``त्कि्रया`` -> ``त्क्रिया``).
  3. Restores missing virama on ``ङ`` before velar stops ``क, ख, ग, घ``
     (``शङकते`` -> ``शङ्कते``), leaving already-halant ``वाङ्मय`` / ``सङ्ख्या`` intact.
  """
  if not text:
    return text
  s = _DEVA_VOWEL_NUKTA_RE.sub(r"\1", text)
  while True:
    nxt = _DEVA_CONJUNCT_I_RE.sub(r"\1\u094d\2\u093f", s)
    if nxt == s:
      break
    s = nxt
  s = _DEVA_NG_NO_VIRAMA_RE.sub("ङ्", s)
  return s


_TOML_FRONTMATTER_RE = regex.compile(
  r"\A\+\+\+\r?\n(?:.*?\r?\n)?\+\+\+[ \t]*(?:\r?\n|$)",
  flags=regex.DOTALL,
)
_DEVA_ABBR_DEVA0_RE = regex.compile(r"(?<=[\u0905-\u0963\u0971-\u097F])\u0966")
_DEVA_ABBR_ASCII0_RE = regex.compile(r"(?<=[\u0905-\u0963\u0971-\u097F])0(?!\d)")
_DEVA_EXACT_DOUBLE_DANDA_RE = regex.compile(r"(?<!।)।।(?!।)")


def fix_misused_devanagari_symbols(text: str, *, fix_ocr: bool = False) -> str:
  """Repair misused Devanāgarī abbreviation, daṇḍa, and oṃkāra symbols in prose/body.

  Skips leading TOML frontmatter (``+++...+++``) verbatim. Repairs:
  1. Subscript zero ``₀`` (U+2080) -> Devanāgarī abbreviation sign ``॰`` (U+0970).
  2. Devanāgarī digit ``०`` (U+0966) immediately after a Devanāgarī letter/mark -> ``॰``.
  3. ASCII ``0`` immediately after a Devanāgarī letter/mark (not followed by a digit) -> ``॰``.
  4. Exact pair of single daṇḍas ``।।`` -> ``॥`` (preserving 3+ decorative daṇḍas).
  5. Garbled oṃkāra ``\\u0901\\u093c`` (``ँ़``) -> ``ॐ``.

  Set ``fix_ocr=True`` to also apply :func:`fix_devanagari_ocr_artifacts`.
  """
  if not text:
    return text or ""
  m_fm = _TOML_FRONTMATTER_RE.match(text)
  fm = m_fm.group(0) if m_fm else ""
  s = text[len(fm):]
  if not s:
    return text

  s = s.replace("\u2080", "\u0970")
  s = _DEVA_ABBR_DEVA0_RE.sub("\u0970", s)
  s = _DEVA_ABBR_ASCII0_RE.sub("\u0970", s)
  s = _DEVA_EXACT_DOUBLE_DANDA_RE.sub("॥", s)
  s = s.replace("\u0901\u093c", "ॐ")
  if fix_ocr:
    s = fix_devanagari_ocr_artifacts(s)
  return fm + s


_TAMIL_PREV_CHAR = r"[\u0B82\u0B83\u0B85-\u0BB9\u0BBE-\u0BCD\u0BD7]"
_TAMIL_NON_INITIAL_RE = regex.compile(
  rf"(?<={_TAMIL_PREV_CHAR})[ \t]+(?=[\u0BA3\u0BA9\u0BB1\u0BB3\u0BB4])"
)
_TAMIL_TA_SUFFIX_RE = regex.compile(
  rf"(?<={_TAMIL_PREV_CHAR})[ \t]+(?=\u0B9F[\u0BBE-\u0BCD\u0BD7])"
)
_TAMIL_KSHI_GEMINATE_RE = regex.compile(
  r"(?<=\u0B95\u0BCD\u0BB7\u0BBF)[ \t]+(?=([\u0B95-\u0BB9])\u0BCD\1)"
)


def fix_tamil_ocr_midword_spaces(text: str) -> str:
  """Collapse phonotactically impossible OCR mid-word horizontal spaces in Tamil runs.

  Joins horizontal whitespace inside Tamil words before:
  1. Consonants that cannot begin a Tamil word (``ற``, ``ள``, ``ழ``, ``ன``, ``ண``).
  2. Retroflex ``ட`` followed by a dependent vowel sign or pulli (``ட்டு``, ``ட்டில்``, ``ட்டாள்``, ``ட்``).
  3. Geminate clusters immediately following ``க்ஷி`` (e.g. ``ரக்ஷி க்க`` -> ``ரக்ஷிக்க``,
     ``ரக்ஷி த்து`` -> ``ரக்ஷித்து``).
  """
  if not text or not any("\u0b80" <= ch <= "\u0bff" for ch in text):
    return text or ""
  s = _TAMIL_NON_INITIAL_RE.sub("", text)
  s = _TAMIL_TA_SUFFIX_RE.sub("", s)
  s = _TAMIL_KSHI_GEMINATE_RE.sub("", s)
  return s


_DEVA_LINEWRAP_HYPHEN_RE = regex.compile(
  r"(?<=[\u0901-\u0963\u0971-\u097F])-\s+(?=[\u0905-\u0963\u0971-\u097F])"
)
_KN_OCR_ANUSVARA_MID_RE = regex.compile(r"(?<=[\u0905-\u0963])॰(?=[\u0905-\u0963])")
_KN_OCR_ANUSVARA_END_RE = regex.compile(r"(?<=[\u0905-\u0963]{2})॰(?![\u0905-\u0963.,])")
_KN_OCR_VISARGA8_TIGHT_RE = regex.compile(r"(?<=[\u0905-\u0963])8(?!\s*नॆय|[\d०-९.])")
_KN_OCR_VISARGA8_SPACED_RE = regex.compile(
  r"(?<!श्लोक)(?<!अध्याय)(?<!पुट)(?<!पृष्ठ)(?<=[\u0905-\u0963])['\"‘’ \t]+8"
  r"(?=\s*[-–—.,;:!?।\u0900-\u097f”\"]|$)(?!\s*नॆय)"
)
_KN_LENGTH_MARKS_SPACED_RE = regex.compile(r"(?<= )[\u0cd5\u0cd6]+ ")
_KN_LENGTH_MARKS_RE = regex.compile(r"[\u0cd5\u0cd6]+")


def rejoin_devanagari_linewrap_hyphens(text: str) -> str:
  """Rejoin Devanāgarī words split across a line-wrap hyphen and whitespace.

  Preserves intentional single-line hyphenated compounds (no whitespace after
  ``-``) and dash separators (whitespace before ``-``).
  """
  if not text:
    return text or ""
  return _DEVA_LINEWRAP_HYPHEN_RE.sub("", text)


def fix_kannada_ocr_devanagari(
  text: str,
  *,
  rejoin_linewrap_hyphens: bool = False,
) -> str:
  """Repair Devanāgarī transliterated from Kannada letterpress OCR.

  Skips leading TOML frontmatter (``+++...+++``) verbatim. Repairs:
  1. Mid-word and non-abbreviation word-final ``॰`` (from Kannada zero ``೦``) -> ``ं``,
     preserving abbreviations like ``(छा॰,``.
  2. Kannada OCR visarga ``8`` after Devanāgarī letters -> ``ः``, while preserving
     genuine numbers and ordinals like ``(8)``, ``18``, ``8नॆय``, ``श्लोक 8``.
  3. Stray Kannada length marks (``\\u0cd5``, ``\\u0cd6``) left untransliterated.

  Set ``rejoin_linewrap_hyphens=True`` to also rejoin Devanāgarī line-wrap hyphens
  via :func:`rejoin_devanagari_linewrap_hyphens`.
  """
  if not text:
    return text or ""
  m_fm = _TOML_FRONTMATTER_RE.match(text)
  fm = m_fm.group(0) if m_fm else ""
  s = text[len(fm):]
  if not s:
    return text

  s = _KN_OCR_ANUSVARA_MID_RE.sub("ं", s)
  s = _KN_OCR_ANUSVARA_END_RE.sub("ं", s)
  s = _KN_OCR_VISARGA8_TIGHT_RE.sub("ः", s)
  s = _KN_OCR_VISARGA8_SPACED_RE.sub("ः", s)
  s = _KN_LENGTH_MARKS_SPACED_RE.sub("", s)
  s = _KN_LENGTH_MARKS_RE.sub("", s)
  if rejoin_linewrap_hyphens:
    s = rejoin_devanagari_linewrap_hyphens(s)
  return fm + s





