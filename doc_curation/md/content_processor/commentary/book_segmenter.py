"""Generalized book-scale commentary segmentation, cleaning, and redirect auditing.

Provides script-normalized Devanāgarī ``k``-gram helpers (with optional
transliteration from regional scripts such as Kannada, Telugu, or Tamil),
stateful removal of redundant top-band Mūlam/Bhāṣya re-quotes printed above
regional-language commentaries, monotonic Viterbi DP alignment of ordered
commentary segments onto canonical verse numbers (supporting grouped verses,
running-header hints, and chapter verse offsets such as Bhagavad-Gītā Ch. 13
``+1``), and cross-verse redirect auditing.
"""

from __future__ import annotations

import difflib
import re
import unicodedata
from typing import Callable, Iterable, Mapping, Sequence

from indic_transliteration import sanscript


_INDIC_DIGIT_TRANS = str.maketrans(
  "०१२३४५६७८९" "೦೧೨೩೪೫೬೭೮೯" "౦౧౨౩౪౫౬౭౮౯" "௦௧௨௩௪௫௬௭௮௯",
  "0123456789" * 4,
)
_STRIP_PUNCT_RE = re.compile(r"[\s।॥\d०-९೦-೯౦-౯௦-௯.,;:!?\"'“”‘’()\[\]\-\+\*_=~/\\|]+")
_KN_AVAGRAHA_Z_RE = re.compile(r"(?<=[\u0C80-\u0CFF])z(?=[\u0C80-\u0CFF\s])")
_INLINE_VERSE_NUM_RE = re.compile(r"(?:\|\||॥)\s*([0-9०-९೦-೯౦-౯௦-௯]+)\s*(?:\|\||॥)")
_DANDA_SPLIT_PATTERNS = (
  re.compile(r"\|\|\s*[0-9०-९೦-೯\s.,]*\|\|\s*[0-9०-९೦-೯.,\s]*"),
  re.compile(r"॥\s*[0-9०-९೦-೯\s.,]*॥\s*[0-9०-९೦-೯.,\s]*"),
  re.compile(r"\|\|\s*[0-9०-९೦-೯.,\s]*"),
  re.compile(r"॥\s*[0-9०-९೦-೯.,\s]*"),
  re.compile(r"\|\s*"),
  re.compile(r"।\s*"),
)
_HTML_TAG_STRIP_RE = re.compile(r"</?(?:details|summary)\b[^>]*>", re.IGNORECASE)


def _transliterate_to_devanagari(text: str, source_script: str) -> str:
  if not text:
    return ""
  norm_script = source_script.strip().lower()
  if norm_script in ("devanagari", sanscript.DEVANAGARI):
    return text
  if norm_script in ("kannada", sanscript.KANNADA):
    text = _KN_AVAGRAHA_Z_RE.sub("ಽ", text)
    return sanscript.transliterate(text, sanscript.KANNADA, sanscript.DEVANAGARI)
  if norm_script in ("tamil", sanscript.TAMIL):
    try:
      from aksharamukha import transliterate as aksh_trans

      return (
        aksh_trans.process("Tamil", "Devanagari", text)
        .replace("\u200c", "")
        .replace("\u200d", "")
      )
    except ImportError:
      return sanscript.transliterate(text, sanscript.TAMIL, sanscript.DEVANAGARI)
  return sanscript.transliterate(text, source_script, sanscript.DEVANAGARI)


def normalize_devanagari(text: str, source_script: str | None = None) -> str:
  """Normalize Devanāgarī text (optionally transliterating from ``source_script``).

  Strips whitespace, punctuation, digits, dandas, and avagraha, and folds
  common nasal/visarga/v-b/l-ḷ variants (``ॐ``→``ओम्``, class nasals→``ं``,
  ``ळ``→``ल``, ``ब``→``व``) for OCR- and sandhi-tolerant ``k``-gram matching.
  """
  if not text:
    return ""
  s = unicodedata.normalize("NFC", text)
  if source_script:
    s = _transliterate_to_devanagari(s, source_script)
  s = _STRIP_PUNCT_RE.sub("", s)
  s = s.replace("ऽ", "").replace("\u093c", "").replace("ॐ", "ओम्")
  s = s.replace("ँ", "ं")
  for nasal in ("ङ", "ञ", "ण", "न", "म"):
    s = s.replace(nasal + "\u094d", "ं")
  s = s.replace("ळ", "ल").replace("ब", "व")
  return s


def char_kgrams(text: str, k: int = 5) -> set[str]:
  """Return the set of character ``k``-grams in ``text`` (or ``{text}`` if shorter)."""
  if k < 1:
    raise ValueError(f"k must be >= 1, got {k!r}")
  if not text:
    return set()
  if len(text) < k:
    return {text}
  return {text[i : i + k] for i in range(len(text) - k + 1)}


def _has_non_devanagari_indic(text: str) -> bool:
  return any("\u0980" <= ch <= "\u0d7f" for ch in text)


def _split_midline_transition(
  text: str,
  *,
  prose_detector: Callable[[str], bool],
  overlap_fn: Callable[[str], tuple[float, int]],
  overlap_threshold: float,
  k: int,
  allow_short_head: bool,
) -> str | None:
  """Split a line transitioning from a top-band Sanskrit quote into commentary prose."""
  for pat in _DANDA_SPLIT_PATTERNS:
    for m in pat.finditer(text):
      tail = text[m.end() :].strip()
      if not tail or not prose_detector(tail):
        continue
      head = text[: m.start()].strip()
      if head and prose_detector(head):
        continue
      ov, norm_len = overlap_fn(head)
      if (head and ov >= overlap_threshold) or (allow_short_head and norm_len < k):
        return tail

  tokens = text.split()
  for idx in range(1, len(tokens)):
    head = " ".join(tokens[:idx])
    if prose_detector(head):
      break
    starts_here = prose_detector(tokens[idx])
    if not starts_here and idx + 1 < len(tokens):
      win = f"{tokens[idx]} {tokens[idx + 1]}"
      if prose_detector(win) and not prose_detector(tokens[idx + 1]):
        starts_here = True
    if starts_here:
      ov, norm_len = overlap_fn(head)
      if ov >= overlap_threshold or (allow_short_head and idx <= 4 and norm_len < k):
        return " ".join(tokens[idx:]).strip()
  return None


def strip_top_band_requotes(
  lines: Sequence[str],
  *,
  canonical_texts: Iterable[str],
  top_band_prefix_re: re.Pattern[str] | str,
  prose_detector: Callable[[str], bool],
  source_script: str | None = None,
  k: int = 5,
  overlap_threshold: float = 0.45,
) -> list[str]:
  """Drop redundant top-band Mūlam/Bhāṣya quotes from commentary lines.

  Maintains stateful ``in_top_band`` tracking across multi-line top-band
  headers introduced by ``top_band_prefix_re``, drops lines matching
  ``canonical_texts`` above ``overlap_threshold``, splits mid-line transitions
  where genuine commentary prose (detected by ``prose_detector``) resumes on the
  same line, and never drops genuine commentary prose (even when it contains
  Sanskrit pratīkas or quotes).
  """
  if k < 1:
    raise ValueError(f"k must be >= 1, got {k!r}")
  if not 0.0 <= overlap_threshold <= 1.0:
    raise ValueError(f"overlap_threshold must be in [0, 1], got {overlap_threshold!r}")
  if not lines:
    return []

  prefix_re = re.compile(top_band_prefix_re) if isinstance(top_band_prefix_re, str) else top_band_prefix_re

  canon_grams: set[str] = set()
  for ct in canonical_texts:
    if not ct:
      continue
    src = source_script if (source_script and _has_non_devanagari_indic(ct)) else None
    norm = normalize_devanagari(ct, source_script=src)
    canon_grams.update(char_kgrams(norm, k=k))

  def _overlap(fragment: str) -> tuple[float, int]:
    norm = normalize_devanagari(fragment, source_script=source_script)
    if not norm or not canon_grams:
      return 0.0, len(norm)
    fg = char_kgrams(norm, k=k)
    if not fg:
      return 0.0, len(norm)
    return len(fg & canon_grams) / len(fg), len(norm)

  kept: list[str] = []
  in_top_band = False

  for raw_line in lines:
    s = raw_line.strip()
    if not s:
      if not in_top_band:
        kept.append(raw_line)
      continue

    has_danda_end = ("||" in s) or ("॥" in s)
    m_pref = prefix_re.match(s)
    if m_pref:
      rest = s[m_pref.end() :].strip()
      if not rest:
        in_top_band = True
        continue
      if not prose_detector(rest):
        ov, norm_len = _overlap(rest)
        if not canon_grams or norm_len < k or ov >= overlap_threshold:
          in_top_band = not has_danda_end
          continue
        in_top_band = False
        kept.append(raw_line)
        continue

      tail = _split_midline_transition(
        rest,
        prose_detector=prose_detector,
        overlap_fn=_overlap,
        overlap_threshold=overlap_threshold,
        k=k,
        allow_short_head=True,
      )
      in_top_band = False
      if tail is not None:
        kept.append(tail)
      else:
        kept.append(raw_line)
      continue

    if in_top_band:
      if not prose_detector(s):
        ov, norm_len = _overlap(s)
        if ov >= overlap_threshold or (has_danda_end and norm_len < k):
          in_top_band = not has_danda_end
          continue
        in_top_band = False
        kept.append(raw_line)
        continue

      tail = _split_midline_transition(
        s,
        prose_detector=prose_detector,
        overlap_fn=_overlap,
        overlap_threshold=overlap_threshold,
        k=k,
        allow_short_head=False,
      )
      in_top_band = False
      if tail is not None:
        kept.append(tail)
      else:
        kept.append(raw_line)
      continue

    kept.append(raw_line)

  return kept


def _coerce_hint_set(hint: int | Sequence[int] | set[int] | None, verse_offset: int) -> set[int]:
  if hint is None:
    return set()
  if isinstance(hint, int):
    return {hint + verse_offset}
  return {int(v) + verse_offset for v in hint}


def align_segments_to_verses_dp(
  segments: Sequence[str],
  verse_mulas: Mapping[int, str],
  *,
  header_hints: Sequence[int | Sequence[int] | set[int] | None] | None = None,
  verse_offset: int = 0,
  k: int = 5,
  skip_penalty: float = 0.5,
  jump_penalty: float = 2.5,
  source_script: str | None = None,
) -> list[int]:
  """Monotonically align ordered commentary segments onto canonical verse numbers.

  Uses Viterbi DP combining character ``k``-gram similarity against
  ``verse_mulas``, optional per-segment running-header hints (``header_hints``),
  inline verse-end markers (``॥ N ॥`` / ``|| N ||``), and a ``verse_offset``
  (e.g. ``1`` for Bhagavad-Gītā Ch. 13 where an edition omits canonical verse 1).
  Supports grouped multi-verse commentaries (skipping intermediate verses at
  moderate ``skip_penalty``) while strongly penalizing large jumps
  (``jump_penalty``) and enforcing monotonicity.
  """
  if k < 1:
    raise ValueError(f"k must be >= 1, got {k!r}")
  if not segments or not verse_mulas:
    return []
  if header_hints is not None and len(header_hints) != len(segments):
    raise ValueError(
      f"header_hints length ({len(header_hints)}) must match segments length ({len(segments)})"
    )

  valid_vs = sorted(verse_mulas.keys())
  n_vs = len(valid_vs)
  n_segs = len(segments)
  max_v = valid_vs[-1]

  mula_kgs: dict[int, set[str]] = {}
  for v in valid_vs:
    m_txt = verse_mulas[v]
    src = source_script if (source_script and _has_non_devanagari_indic(m_txt)) else None
    mula_kgs[v] = char_kgrams(normalize_devanagari(m_txt, source_script=src), k=k)

  scores = [[0.0] * n_vs for _ in range(n_segs)]
  for i, seg in enumerate(segments):
    norm_seg = normalize_devanagari(seg, source_script=source_script)
    seg_kg = char_kgrams(norm_seg, k=k) if len(norm_seg) >= min(k, 4) else set()

    end_nums: set[int] = set()
    for m in _INLINE_VERSE_NUM_RE.finditer(seg):
      val = int(m.group(1).translate(_INDIC_DIGIT_TRANS)) + verse_offset
      if valid_vs[0] <= val <= max_v:
        end_nums.add(val)

    hint_vs = _coerce_hint_set(header_hints[i], verse_offset) if header_hints is not None else set()

    exp_pos = (i / max(1, n_segs - 1)) * (n_vs - 1) if n_segs > 1 else 0.0
    for j, v in enumerate(valid_vs):
      sc = 0.0
      if v in hint_vs:
        sc += 4.5
      if v in end_nums:
        sc += 2.0
      mkg = mula_kgs[v]
      if seg_kg and mkg:
        ov = len(seg_kg & mkg) / max(1, min(len(seg_kg), len(mkg)))
        sc += 8.0 * ov
      sc -= 0.03 * abs(j - exp_pos)
      scores[i][j] = sc

  neg_inf = -1e12
  dp = [[neg_inf] * n_vs for _ in range(n_segs)]
  par = [[-1] * n_vs for _ in range(n_segs)]

  if verse_offset > 0 and 1 in verse_mulas and (1 + verse_offset) in verse_mulas:
    expected_start_j = valid_vs.index(1 + verse_offset)
  else:
    expected_start_j = 0

  for j in range(n_vs):
    dp[0][j] = scores[0][j] - 2.0 * abs(j - expected_start_j)

  for i in range(1, n_segs):
    for j in range(n_vs):
      best_val = neg_inf
      best_prev = -1
      for pj in range(j + 1):
        prev_val = dp[i - 1][pj]
        if prev_val <= neg_inf / 2:
          continue
        step = j - pj
        if step == 0:
          trans = -3.5
        elif step == 1:
          trans = 2.0
        elif step <= 4:
          trans = -skip_penalty * (step - 1) - 0.1 * step
        else:
          trans = -jump_penalty * (step - 1)
        val = prev_val + trans + scores[i][j]
        if val > best_val:
          best_val = val
          best_prev = pj
      dp[i][j] = best_val
      par[i][j] = best_prev

  best_last_j = max(range(n_vs), key=lambda j: dp[n_segs - 1][j] - 0.1 * (n_vs - 1 - j))
  out_idx = [0] * n_segs
  cur_j = best_last_j
  for i in range(n_segs - 1, -1, -1):
    out_idx[i] = cur_j
    cur_j = par[i][cur_j]
    if cur_j < 0 and i > 0:
      cur_j = 0
  return [valid_vs[j] for j in out_idx]


def _extract_redirect_target(
  text: str,
  redirect_re: re.Pattern[str],
) -> int | None:
  stripped = _HTML_TAG_STRIP_RE.sub("", text or "").strip()
  if not stripped or len(stripped) > 250:
    return None
  m = redirect_re.search(stripped)
  if not m:
    return None
  return int(m.group(1).translate(_INDIC_DIGIT_TRANS))


def audit_commentary_redirects(
  chapter_commentaries: dict[int, str],
  verse_mulas: dict[int, str],
  *,
  redirect_pattern: str | re.Pattern[str] = r"\[\[([०-९]+)-तमस्य व्याख्या दृश्या।\]\]",
  k: int = 4,
  improvement_margin: float = 0.15,
  window: int = 4,
) -> list[dict]:
  """Audit cross-verse commentary redirects for structural or semantic errors.

  Flags:
  - ``self_redirect``: redirect pointing to its own verse.
  - ``missing_target_verse``: target verse missing from ``chapter_commentaries``.
  - ``chained_redirect``: target verse is itself a redirect.
  - ``empty_target_commentary``: target verse has empty/whitespace commentary.
  - ``better_sibling_target``: the redirected verse's ``verse_mulas`` ``k``-grams
    match a nearby non-redirect sibling verse (within ``window``) by at least
    ``improvement_margin`` more than the current target.
  """
  if k < 1:
    raise ValueError(f"k must be >= 1, got {k!r}")
  redir_re = re.compile(redirect_pattern) if isinstance(redirect_pattern, str) else redirect_pattern

  targets: dict[int, int | None] = {
    v: _extract_redirect_target(txt, redir_re)
    for v, txt in chapter_commentaries.items()
  }

  comm_kgs: dict[int, set[str]] = {}
  for v, txt in chapter_commentaries.items():
    if targets[v] is not None:
      continue
    norm = normalize_devanagari(_HTML_TAG_STRIP_RE.sub("", txt or ""))
    if norm:
      comm_kgs[v] = char_kgrams(norm, k=k)

  issues: list[dict] = []
  for v in sorted(chapter_commentaries):
    tgt = targets[v]
    if tgt is None:
      continue
    if tgt == v:
      issues.append({"verse": v, "target": tgt, "reason": "self_redirect"})
      continue
    if tgt not in chapter_commentaries:
      issues.append({"verse": v, "target": tgt, "reason": "missing_target_verse"})
      continue
    next_tgt = targets.get(tgt)
    if next_tgt is not None:
      issues.append({
        "verse": v,
        "target": tgt,
        "reason": "chained_redirect",
        "next_target": next_tgt,
      })
      continue
    if tgt not in comm_kgs:
      issues.append({"verse": v, "target": tgt, "reason": "empty_target_commentary"})
      continue

    mula_raw = verse_mulas.get(v, "")
    mula_kg = char_kgrams(normalize_devanagari(mula_raw), k=k)
    if not mula_kg:
      continue

    tgt_score = len(mula_kg & comm_kgs[tgt]) / len(mula_kg)
    best_u: int | None = None
    best_score = tgt_score
    for u, u_kg in comm_kgs.items():
      if u == v or u == tgt:
        continue
      if abs(u - tgt) > window and abs(u - v) > window:
        continue
      sc = len(mula_kg & u_kg) / len(mula_kg)
      if sc > best_score:
        best_score = sc
        best_u = u

    if best_u is not None and (best_score - tgt_score) >= improvement_margin:
      issues.append({
        "verse": v,
        "target": tgt,
        "reason": "better_sibling_target",
        "suggested_target": best_u,
        "target_score": round(tgt_score, 4),
        "suggested_score": round(best_score, 4),
      })

  return issues


_TERMINAL_SENTENCE_PUNCT_RE = re.compile(r"[.।॥?!:”’\])\"']\s*$")
_NON_JOIN_PARAGRAPH_START_RE = re.compile(r"^(?:#{1,6}\s|<details\b|</details>|---)")
_LEADING_MARK_CONT_RE = re.compile(
  r"^[\u0901-\u0903\u093A-\u094F\u0951-\u0957\u0962\u0963]"
)
_DEFAULT_MID_WORD_CONT_RE = re.compile(
  r"^(?:[\u0901-\u0903\u093A-\u094F\u0951-\u0957\u0962\u0963]"
  r"|णादि|गळ|दरिंद|दिंद|न्नु|वन्नु|यन्नु|क्कॆ|क्के|वागि|यागि|नागि|रागि"
  r"|त्तानॆ|त्तारॆ|त्तदॆ|त्तवॆ|रुत्त|ल्पट्ट|ल्वट्ट|दल्लि|यल्लि|ल्लि"
  r"|निंद|निगॆ|नन्नु|रन्नु|रिगॆ|रिंद|वुदु|वदु|णवु|णां"
  r"|स्य(?:\s|$|[.,;])|त्व[ंम्]|त्वा[त्द्]|तया(?:\s|$|[.,;])"
  r"|सलु(?:\s|$)|दवर|दवु|तक्क|दक्कॆ|दरिं|वल्ल|दिल्ल|गॊळ|कॊंड|बिट्ट|हॊंदि|बहुदु|नागदॆ|वमु)"
)
_DEFAULT_SHORT_FRAG_CONT_RE = re.compile(
  r"^(?:षा|णा|ळु|ळॆ|ळि|वु|वॆ|वि|तॆ|ति|दॆ|दि|नॆ|नि|रॆ|रि|यॆ|यि|षरु)"
)


def rejoin_mid_sentence_paragraphs(
  paragraphs: Sequence[str],
  *,
  continuation_prefixes: Iterable[str] | None = None,
) -> tuple[list[str], dict[str, int]]:
  """Rejoin consecutive paragraphs broken mid-sentence (e.g. across page headers).

  When the previous kept paragraph does not end with terminal sentence
  punctuation (``.``, ``।``, ``॥``, ``?``, ``!``, ``:``, closing quote/bracket),
  rejoins the next paragraph onto it:

  - Without a space if the next paragraph begins with a combining mark/mātrā,
    a consonant continuing a trailing virama, or a mid-word continuation
    suffix/syllable (``continuation_prefixes``, defaulting to common Kannada and
    Sanskrit mid-word fragments such as ``णादि``, ``गळ``, ``दरिंद``).
  - With a single space otherwise.

  Returns ``(rejoined_paragraphs, stats)`` with counts ``rejoin_nospace`` and
  ``rejoin_space``.
  """
  stats = {"rejoin_nospace": 0, "rejoin_space": 0}
  cleaned_inputs = [p.strip() for p in paragraphs if p and p.strip()]
  if not cleaned_inputs:
    return [], stats

  custom_prefixes: tuple[str, ...] | None = None
  if continuation_prefixes is not None:
    custom_prefixes = tuple(p for p in continuation_prefixes if p)

  out: list[str] = [cleaned_inputs[0]]
  for txt in cleaned_inputs[1:]:
    prev_txt = out[-1].rstrip()
    if (
      prev_txt
      and not _TERMINAL_SENTENCE_PUNCT_RE.search(prev_txt)
      and not _NON_JOIN_PARAGRAPH_START_RE.match(txt)
    ):
      join_no_space = False
      if _LEADING_MARK_CONT_RE.match(txt):
        join_no_space = True
      elif custom_prefixes is not None:
        if custom_prefixes and txt.startswith(custom_prefixes):
          join_no_space = True
      else:
        if _DEFAULT_MID_WORD_CONT_RE.match(txt):
          join_no_space = True
        elif (
          _DEFAULT_SHORT_FRAG_CONT_RE.match(txt)
          and len(txt.split()[0]) <= 5
          and not re.search(r"[.।॥]", prev_txt[-3:])
        ):
          join_no_space = True

      if join_no_space:
        out[-1] = prev_txt + txt
        stats["rejoin_nospace"] += 1
      else:
        out[-1] = prev_txt + " " + txt
        stats["rejoin_space"] += 1
    else:
      out.append(txt)

  return out, stats


_DEFAULT_KANNADA_PROSE_MARKERS = (
  "गळ", "न्नु", "दल्लि", "दिंद", "आगि", "ऎंदु", "ऎंब", "रुत्तदॆ",
  "ल्वट्ट", "ल्पट्ट", "बेकु", "माडु", "हेळ", "हॊंद", "ताने", "त्तारॆ", "क्कॆ",
  "ऎंदरॆ", "वुदु", "वदु", "वरु", "दरिंद", "यल्लि", "निंद", "मॊदलाद", "हागॆ",
  "हीगॆ", "इल्ल", "आदरे", "आदरॆ", "आदुद", "तक्कद्दु", "लभिसु", "आगुत्त", "इरुत्त",
  "वॆंदरॆ", "श्लोकद", "अध्यायद", "मॊदलु", "मुंदिन", "हिंदिन", "मेलिन", "इल्लि", "अल्लि",
)
_DEFAULT_NON_SANSKRIT_MARKER_RE = re.compile(
  r"[\u090e\u0912ळऱऴ\u0980-\u0d7f]"
  r"|(?:^|\s)(?:ई|आ|ईग|तन्न|तम्म|नन्न|निन्न|इदु|अदु|याव|यारु)(?=\s|$)"
  r"|(?:" + "|".join(re.escape(m) for m in _DEFAULT_KANNADA_PROSE_MARKERS) + r")"
)
_VOWEL_TO_MATRA = {
  "अ": "", "आ": "ा", "इ": "ि", "ई": "ी", "उ": "ु", "ऊ": "ू",
  "ऋ": "ृ", "ॠ": "ॄ", "ऌ": "ॢ", "ए": "े", "ऐ": "ै", "ओ": "ो", "औ": "ौ",
}
_PRATIKA_NORM_STRIP_RE = re.compile(r"[\s।॥\d०-९.,;:!?\"'“”‘’()\[\]\-\+\*_=~/\\|ऽ\u094d]+")
_PRATIKA_EXACT_STRIP_RE = re.compile(r"[\s।॥\d०-९.,;:!?\"'“”‘’()\[\]\-\+\*_=~/\\|ऽ]+")


def _norm_skt_pratika(s: str) -> str:
  s = _PRATIKA_NORM_STRIP_RE.sub("", s)
  s = s.replace("\u0946", "\u0947").replace("\u094a", "\u094b")
  return s.replace("ँ", "ं").replace("ॐ", "ओम्").replace("ळ", "ल")


def _norm_skt_pratika_exact(s: str) -> str:
  s = _PRATIKA_EXACT_STRIP_RE.sub("", s)
  return s.replace("ँ", "ं").replace("ॐ", "ओम्").replace("ळ", "ल")


def _join_sandhi_tokens(parts: Sequence[str], seps: Sequence[str]) -> str:
  if not parts:
    return ""
  res = parts[0]
  for sep, nxt in zip(seps, parts[1:]):
    if sep == "-":
      if res.endswith("\u094d") and nxt and nxt[0] in _VOWEL_TO_MATRA:
        res = res[:-1] + _VOWEL_TO_MATRA[nxt[0]] + nxt[1:]
      else:
        res = res + nxt
    else:
      res = res + " " + nxt
  return res


def _build_canon_windows(
  canon_text: str,
  max_subtoks: int = 14,
) -> list[tuple[int, int, str, str, str]]:
  ct = re.sub(r"\*\*", "", canon_text)
  ct = re.sub(r"\[[^\]]*\]", " ", ct)
  ct = re.sub(r"(?:॥|\|\|)\s*[0-9०-९.\-\s]*(?:॥|\|\|)?", " ", ct)
  ct = ct.replace("+", "")
  tokens: list[str] = []
  seps: list[str] = []
  for m in re.finditer(r"([^\s\-–—।॥,;:.!?\"'“”()\[\]]+)([\s\-]*)", ct):
    tok = m.group(1)
    if not re.search(r"[\u0900-\u097f]", tok):
      continue
    sep = "-" if "-" in m.group(2) and " " not in m.group(2) else " "
    tokens.append(tok)
    seps.append(sep)
  windows: list[tuple[int, int, str, str, str]] = []
  n = len(tokens)
  for i in range(n):
    for length in range(1, min(max_subtoks, n - i) + 1):
      sub_parts = tokens[i : i + length]
      sub_seps = seps[i : i + length - 1]
      joined = _join_sandhi_tokens(sub_parts, sub_seps)
      nj = _norm_skt_pratika(joined)
      if len(nj) >= 6:
        windows.append((i, i + length, nj, _norm_skt_pratika_exact(joined), joined))
  return windows


def _best_window_match(
  match_core: str,
  windows: Sequence[tuple[int, int, str, str, str]],
  *,
  min_norm_len: int,
  min_similarity: float,
) -> tuple[float, str, str, str] | None:
  nc = _norm_skt_pratika(match_core)
  nce = _norm_skt_pratika_exact(match_core)
  if len(nce) < min_norm_len or not nc:
    return None

  quick_floor = max(0.0, min_similarity - 0.02)
  cands: list[tuple[float, int, int, str, str, str]] = []
  for st, en, nw, nwe, jw in windows:
    lr = len(nc) / len(nw)
    if not (0.65 <= lr <= 1.45):
      continue
    if len(nc) < 14 and not (0.78 <= lr <= 1.25):
      continue
    sm = difflib.SequenceMatcher(None, nc, nw, autojunk=False)
    if sm.quick_ratio() < quick_floor:
      continue
    sim = sm.ratio()
    if len(nc) < 14 and nc[0] != nw[0] and (nc[1:] == nw or nw[1:] == nc or sim < 0.85):
      continue
    if sim >= min_similarity:
      cands.append((sim, st, en, nw, nwe, jw))

  if not cands:
    return None
  cands.sort(key=lambda x: x[0], reverse=True)
  best_sim, bst, ben, bnw, bnwe, bjw = cands[0]
  if len(nc) < 14 and best_sim < max(min_similarity, 0.78):
    return None
  for sim, st, en, nw, _, _ in cands[1:]:
    if nw != bnw and (en <= bst or st >= ben):
      if (best_sim - sim) < 0.03:
        return None
      break
  return best_sim, bnwe, bjw, nce


def _match_canon_span(
  cand_raw: str,
  windows: Sequence[tuple[int, int, str, str, str]],
  *,
  marker_re: re.Pattern[str],
  min_norm_len: int,
  min_similarity: float,
  allow_aadi_suffix: bool = False,
) -> str | None:
  m = re.match(r"^([\"'“‘(\s]*)(.*?)([\"'”’)\s,.;:!?]*)$", cand_raw, re.S)
  if not m:
    return None
  lead, core, tail = m.groups()
  if not core or marker_re.search(core) or re.search(r"[\d०-९A-Za-z]", core):
    return None

  aadi_suf = ""
  match_core = core
  if allow_aadi_suffix and core.endswith("ादि") and len(core) > 8:
    match_core = core[:-3]
    aadi_suf = "ादि"

  full_hit = _best_window_match(
    match_core,
    windows,
    min_norm_len=min_norm_len,
    min_similarity=min_similarity,
  )
  if full_hit is None:
    return None
  best_sim, bnwe, bjw, nce = full_hit

  prefix_keep = ""
  if not aadi_suf:
    words = match_core.split()
    if len(words) >= 2:
      for wi in range(1, len(words)):
        sub = " ".join(words[wi:])
        sub_hit = _best_window_match(
          sub,
          windows,
          min_norm_len=min_norm_len,
          min_similarity=min_similarity,
        )
        if sub_hit is not None:
          sub_sim, sub_bnwe, sub_bjw, sub_nce = sub_hit
          if sub_sim >= 0.95 and sub_sim >= best_sim + 0.05:
            prefix_keep = " ".join(words[:wi]) + " "
            match_core = sub
            bnwe, bjw, nce = sub_bnwe, sub_bjw, sub_nce
            break

  if nce == bnwe and " " not in match_core:
    return None

  rep = bjw
  if aadi_suf:
    if rep.endswith("म्") or rep.endswith("र्"):
      rep = rep[:-2]
    elif rep.endswith("ः"):
      rep = rep[:-1]
    if not rep.endswith("ादि"):
      rep = rep + aadi_suf
  elif match_core.endswith("ः") and len(rep) > 2 and (rep.endswith("र्") or rep.endswith("स्")):
    rep = rep[:-2] + "ः"

  new_core = prefix_keep + rep
  if new_core == core:
    return None
  return lead + new_core + tail


def repair_pratikas_from_canon(
  text: str,
  canon_text: str,
  *,
  non_sanskrit_marker_re: re.Pattern[str] | str | None = None,
  min_norm_len: int = 8,
  min_similarity: float = 0.72,
) -> tuple[str, list[tuple[str, str]]]:
  """Conservatively repair OCR-degraded Sanskrit pratīka spans from canonical text.

  Matches quoted spans and spans immediately before gloss dashes (or regional
  citation postpositions) against contiguous word-boundary windows of
  ``canon_text`` (joining hyphen-separated sandhi compounds). Any candidate
  span containing regional-language prose markers (``non_sanskrit_marker_re``)
  or digits/ASCII is skipped untouched.

  Returns ``(repaired_text, replacements)`` where ``replacements`` lists
  ``(original_span, repaired_span)`` pairs.
  """
  if min_norm_len < 1:
    raise ValueError(f"min_norm_len must be >= 1, got {min_norm_len!r}")
  if not 0.0 <= min_similarity <= 1.0:
    raise ValueError(f"min_similarity must be in [0, 1], got {min_similarity!r}")
  if not text or not canon_text:
    return text, []

  if non_sanskrit_marker_re is None:
    marker_re = _DEFAULT_NON_SANSKRIT_MARKER_RE
  elif isinstance(non_sanskrit_marker_re, str):
    marker_re = re.compile(non_sanskrit_marker_re)
  else:
    marker_re = non_sanskrit_marker_re

  windows = _build_canon_windows(canon_text)
  if not windows:
    return text, []

  replacements: list[tuple[str, str]] = []
  min_raw = max(4, min_norm_len)
  out = text

  def _try_match(cand: str, *, allow_aadi: bool = False) -> str | None:
    return _match_canon_span(
      cand,
      windows,
      marker_re=marker_re,
      min_norm_len=min_norm_len,
      min_similarity=min_similarity,
      allow_aadi_suffix=allow_aadi,
    )

  def _repl_quote(m: re.Match[str]) -> str:
    q1, inner, q2 = m.group(1), m.group(2), m.group(3)
    rep = _try_match(inner)
    if rep and rep != inner:
      replacements.append((inner, rep))
      return q1 + rep + q2
    return m.group(0)

  out = re.sub(rf'([“"])([^“”"\n]{{{min_raw},140}})([”"])', _repl_quote, out)

  sep_pat = re.compile(
    r'(^|[,.;:!?।॥\n\-–—]|\(\d+\)|\([०-९]{1,2}\)|ऎंदरॆ|ऎंबल्लि)'
    rf'(\s*)([^\n,.;:!?।॥()\[\]“”"\-–—]{{{min_raw},140}}?)'
    r'(\s+[-–—]\s+|\s+-(?=\S)|(?<=[\u0900-\u097f”"])\s*[-–—]\s+)'
  )

  def _repl_sep(m: re.Match[str]) -> str:
    bnd, sp, cand, sep = m.group(1), m.group(2), m.group(3), m.group(4)
    rep = _try_match(cand)
    if rep and rep != cand:
      replacements.append((cand, rep))
      return bnd + sp + rep + sep
    return m.group(0)

  out = sep_pat.sub(_repl_sep, out)

  ctx_pat = re.compile(
    r'(^|[,.;:!?।॥\n\-–—]|ऎंदरॆ|ऎंबल्लि)'
    rf'(\s*)([^\n,.;:!?।॥()\[\]“”"\-–—]{{{min_raw},140}}?)'
    r'(\s+(?:ऎंबल्लि|ऎंबुदक्कॆ|ऎंबुदर)(?=\s|$|[.,;]))'
  )

  def _repl_ctx(m: re.Match[str]) -> str:
    bnd, sp, cand, suf = m.group(1), m.group(2), m.group(3), m.group(4)
    rep = _try_match(cand)
    if rep and rep != cand:
      replacements.append((cand, rep))
      return bnd + sp + rep + suf
    return m.group(0)

  out = ctx_pat.sub(_repl_ctx, out)

  after_pat = re.compile(
    rf'(ऎंदरॆ|ऎंबल्लि)(\s+)([^\n,.;:!?।॥()\[\]“”"\-–—]{{{min_raw},70}}?)'
    r'(?=\s*(?:[,.;:!?।॥\-–—]|व्रतगळ|मॊदलाद|ऎंदु|ऎंब|\n|$))'
  )

  def _repl_after(m: re.Match[str]) -> str:
    kw, sp, cand = m.group(1), m.group(2), m.group(3)
    rep = _try_match(cand, allow_aadi=True)
    if rep and rep != cand:
      replacements.append((cand, rep))
      return kw + sp + rep
    return m.group(0)

  out = after_pat.sub(_repl_after, out)

  return out, replacements


_DEFAULT_FOOTNOTE_START_RE = re.compile(
  r"^(?:"
  r"\d+(?:\.\d+)?\.?\s+"
  r"|[०-९]+(?:\.[०-९]+)?\.?\s+"
  r"|\([0-9०-९]{1,3}\)?\.?\s+"
  r"|[।:|;•iI!\-]+\s+"
  r"|\|(?!\|)\s*"
  r"|(?<!\*)\*(?!\*)\s*"
  r"|[†‡§¶]\s*"
  r"|(?:टि०|टि\.)\s*[-—–]?\s*"
  r"|[0-9०-९]{1,3}\s*[-—–]\s*[0-9०-९]{1,3}\s+"
  r")"
)
_DEFAULT_HEADER_NOISE_RE = re.compile(
  r"^(?:"
  r"\+\+\+"
  r'|title\s*=\s*"[^"]*"'
  r"|[\d०-९\s.,;:\-|+=_*'\"/\(\)\[\]{}]+"
  r"|(?:[\d०-९]+\.\s*)?(?:श्री(?:म(?:द्|त्))?\s*)?(?:भगवद्गीता(?:भाष्यम्?)?|गीताभाष्यम्?|तात्पर्यचन्द्रिका|चन्द्रिकासहित[ाः]?)(?:\s*[—\-–.,:\d०-९]*)"
  r"|(?:अ\.|पृ\.)\s*[\d०-९]+(?:\s*[—\-–.,:\d०-९]*)?"
  r")$"
)
_APPARATUS_ABBR_RE = re.compile(
  r"(?:अ\.|गी\.|भा\.|वि\.|रा\.|छा\.|बृ\.|क\.|श्वे\.|तै\.|मु\.|मनु\.|सं\.|पु\.|श्लो\.|अष्टा\.|म\.|उ\.|सु\.|आ\.|कि\.|प्र\.|ध\.|सा\.|वे\.|ना\.|वृ\.|वा\.|पा\.|नारा\.|मा\.|मो\.|स\.|उद्यो\.|पू\.|मी\.|दश\.|हरि\.|यजु\.|ऋ\.|मै\.|कौ\.|प्रश्\.|मां\.|ऐ\.|गो\.|या\.|स्मृ\.|र\.|बा\.)\s*$"
)
_INLINE_FN_MARKER_RE = re.compile(
  r"\s+(?:([1-9०-९]{1,2}(?:\.[1-9०-९]{1,2})?\.?)\s+([\u0900-\u097F\"'“\(])|(टि०\s*[-—]?)|(\|\s+[\u0900-\u097F]))"
)


def _split_sentences_for_apparatus(line: str, *, allow_inline: bool = True) -> list[str]:
  depth_p = 0
  in_dq = False
  splits = [0]
  n = len(line)
  i = 0
  while i < n:
    c = line[i]
    if c == '"':
      in_dq = not in_dq
    elif c == "“":
      in_dq = True
    elif c == "”":
      in_dq = False
    elif c in "([":
      depth_p += 1
    elif c in ")]" and depth_p > 0:
      depth_p -= 1
    elif depth_p == 0 and not in_dq:
      if c in "।॥?!|" and i > 1 and i + 1 < n and line[i + 1].isspace():
        j = i + 1
        while j < n and line[j].isspace():
          j += 1
        if j < n:
          splits.append(j)
      elif c == "-" and i > 1 and line[i - 1] != " " and i + 1 < n and line[i + 1].isspace():
        j = i + 1
        while j < n and line[j].isspace():
          j += 1
        if j < n and re.match(r"(?:[1-9०-९]{1,2}[.\s]|टि०)", line[j : j + 6]):
          splits.append(j)
    i += 1
  splits.append(n)
  sents = [line[splits[idx] : splits[idx + 1]].strip() for idx in range(len(splits) - 1)]
  sents = [s for s in sents if s]
  if not allow_inline:
    return sents

  out: list[str] = []
  for sent in sents:
    depth_p = 0
    in_dq = False
    last = 0
    i = 0
    ns = len(sent)
    while i < ns:
      c = sent[i]
      if c == '"':
        in_dq = not in_dq
      elif c == "“":
        in_dq = True
      elif c == "”":
        in_dq = False
      elif c in "([":
        depth_p += 1
      elif c in ")]" and depth_p > 0:
        depth_p -= 1
      if depth_p == 0 and not in_dq and i > last and sent[i].isspace():
        m = _INLINE_FN_MARKER_RE.match(sent[i:])
        if m:
          prev_sub = sent[last:i].rstrip()
          prev_word = prev_sub.split()[-1] if prev_sub else ""
          if m.group(3) or m.group(4):
            out.append(sent[last:i].strip())
            last = i + 1
          elif (
            not _APPARATUS_ABBR_RE.search(prev_word)
            and not prev_word.endswith("॥")
            and not re.search(r"\d+\.$", prev_sub)
            and not re.search(r"[॥।]\s*[\d०-९]+$", prev_sub)
          ):
            if re.search(r"[।॥|?!\-—'”\)\]]$", prev_sub) or len(normalize_devanagari(sent[last:i])) > 40:
              out.append(sent[last:i].strip())
              last = i + 1
      i += 1
    tail = sent[last:].strip()
    if tail:
      out.append(tail)
  return out


def _apparatus_kgram_overlap(text: str, canon_grams: set[str], k: int) -> tuple[float, int]:
  norm = normalize_devanagari(text)
  if len(norm) < k or not canon_grams:
    return 0.0, len(norm)
  fg = char_kgrams(norm, k=k)
  if not fg:
    return 0.0, len(norm)
  return len(fg & canon_grams) / len(fg), len(norm)


def extract_unique_apparatus_segments(
  lines: Sequence[str],
  canon_texts: Iterable[str],
  *,
  footnote_start_re: re.Pattern[str] | str | None = None,
  header_noise_re: re.Pattern[str] | str | None = None,
  k: int = 10,
  max_overlap: float = 0.22,
) -> list[str]:
  """Extract unique critical-edition footnotes/apparatus from mixed edition lines.

  Separates apparatus notes (including multi-line continuations and OCR-corrupted
  leading markers) from surrounding canonical Mūlam/Bhāṣya/Ṭīkā text and
  running headers using hyphen-stripped Devanāgarī character ``k``-gram overlap
  against ``canon_texts``.
  """
  if k < 1:
    raise ValueError(f"k must be >= 1, got {k!r}")
  if not 0.0 <= max_overlap <= 1.0:
    raise ValueError(f"max_overlap must be in [0, 1], got {max_overlap!r}")
  if not lines:
    return []

  fn_re = (
    re.compile(footnote_start_re)
    if isinstance(footnote_start_re, str)
    else (footnote_start_re or _DEFAULT_FOOTNOTE_START_RE)
  )
  hdr_re = (
    re.compile(header_noise_re)
    if isinstance(header_noise_re, str)
    else (header_noise_re or _DEFAULT_HEADER_NOISE_RE)
  )

  canon_grams: set[str] = set()
  for ct in canon_texts:
    if not ct:
      continue
    norm = normalize_devanagari(ct)
    if len(norm) >= k:
      canon_grams.update(char_kgrams(norm, k=k))

  # Group lines into pages separated by running-header lines, pre-joining
  # consecutive Devanāgarī line-wrap hyphens within a page.
  pages: list[list[str]] = [[]]
  for raw in lines:
    s = raw.strip()
    if not s:
      if pages[-1] and pages[-1][-1] != "":
        pages[-1].append("")
      continue
    if hdr_re.match(s) and not (header_noise_re is None and re.fullmatch(r"[1-9०-९]", s)):
      if pages[-1]:
        pages.append([])
      continue
    if (
      pages[-1]
      and pages[-1][-1]
      and pages[-1][-1].endswith("-")
      and not pages[-1][-1].endswith("--")
      and not pages[-1][-1].endswith(" -")
      and not fn_re.match(s)
      and re.match(r"^[\u0905-\u0963\u0971-\u097F]", s)
    ):
      pages[-1][-1] = pages[-1][-1][:-1] + s
    else:
      pages[-1].append(s)

  extracted: list[str] = []
  cur_note: str | None = None
  last_incomplete_note: str | None = None
  prev_page_incomplete = False

  def _flush(preserve_incomplete: bool = False) -> None:
    nonlocal cur_note, last_incomplete_note
    if cur_note and normalize_devanagari(cur_note):
      if preserve_incomplete:
        last_incomplete_note = cur_note
      else:
        extracted.append(cur_note)
    cur_note = None

  def _append(seg: str, *, new_note: bool, stitch_incomplete: bool = False) -> None:
    nonlocal cur_note, last_incomplete_note
    if stitch_incomplete and last_incomplete_note is not None:
      cur_note = last_incomplete_note
      last_incomplete_note = None
      new_note = False
    if new_note or cur_note is None:
      _flush(preserve_incomplete=False)
      if last_incomplete_note is not None:
        extracted.append(last_incomplete_note)
        last_incomplete_note = None
      cur_note = seg
    else:
      if (
        cur_note.endswith("-")
        and not cur_note.endswith("--")
        and not cur_note.endswith(" -")
        and re.match(r"^[\u0905-\u0963\u0971-\u097F]", seg)
      ):
        cur_note = cur_note[:-1] + seg
      else:
        cur_note = cur_note + " " + seg

  allow_inline = footnote_start_re is None

  for page in pages:
    in_fn = False
    last_fn_seg = ""
    pending_digit: str | None = None

    for s in page:
      if not s:
        _flush(preserve_incomplete=False)
        in_fn = False
        pending_digit = None
        continue

      if re.fullmatch(r"[1-9०-९]", s):
        pending_digit = s
        continue

      if pending_digit is not None:
        ov_pending, _ = _apparatus_kgram_overlap(s, canon_grams, k)
        if not fn_re.match(s) and ov_pending <= max_overlap:
          s = f"{pending_digit} {s}"
        pending_digit = None

      segs = _split_sentences_for_apparatus(s, allow_inline=allow_inline)
      for seg in segs:
        has_mark = bool(fn_re.match(seg))
        body = fn_re.sub("", seg, count=1) if has_mark else seg
        if len(normalize_devanagari(body)) < 2:
          continue

        ov_body, _ = _apparatus_kgram_overlap(body, canon_grams, k)
        ov_seg, nd_len = _apparatus_kgram_overlap(seg, canon_grams, k)

        is_fn = False
        new_note = False
        stitch_inc = False

        if has_mark:
          if ov_body <= max_overlap:
            is_fn = True
            new_note = True
            in_fn = True
          else:
            is_fn = False
            in_fn = False
            prev_page_incomplete = False
        elif in_fn:
          if nd_len >= k and ov_seg > max_overlap and not seg.startswith(('"', "'", "“")):
            is_fn = False
            in_fn = False
          else:
            is_fn = True
            new_note = False
        elif prev_page_incomplete and ov_seg <= max_overlap and len(normalize_devanagari(seg)) >= 3:
          is_fn = True
          in_fn = True
          stitch_inc = True
          prev_page_incomplete = False
        else:
          prev_page_incomplete = False

        if is_fn:
          _append(seg, new_note=new_note, stitch_incomplete=stitch_inc)
          last_fn_seg = seg
        else:
          _flush(preserve_incomplete=False)

    prev_page_incomplete = bool(
      in_fn
      and last_fn_seg
      and not re.search(r"[।॥|?!.]\s*[\"”'’\)\]]*\s*$", last_fn_seg.strip())
    )
    _flush(preserve_incomplete=prev_page_incomplete)

  _flush(preserve_incomplete=False)
  if last_incomplete_note is not None:
    extracted.append(last_incomplete_note)

  return [note for note in extracted if note.strip()]

