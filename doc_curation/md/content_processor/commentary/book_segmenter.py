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
