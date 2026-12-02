"""Validation and safe token-map application for Devanāgarī hyphenation/curation."""
from __future__ import annotations

from collections.abc import Iterable, Mapping
from pathlib import Path

import regex
from indic_transliteration import sanscript

from doc_curation.llm.proofreader.guards import (
  canonical_sandhi_skeleton,
  rejoin_merger_violations,
)

_DEV_LETTER_CLASS = r"\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff"
_DEV_COMPOUND_TOKEN_RE = regex.compile(rf"[{_DEV_LETTER_CLASS}]+(?:[-–][{_DEV_LETTER_CLASS}]+)*")
_INVALID_HALANT_HYPHEN_VOWEL_RE = regex.compile(r"\S*म्[-–][आअइईउऊएऐओऔ]\S*")
_DANGLING_MARK_AFTER_SEP_RE = regex.compile(r"[\s\-–]\p{M}")
_FORBIDDEN_OUTPUT_CHARS = ("\n", "\r", "<", ">", "[", "]", "`")


def collect_long_unsplit_devanagari_tokens(
  text: str,
  *,
  min_slp1_chars: int = 20,
) -> list[str]:
  """Return distinct unhyphenated Devanāgarī tokens whose SLP1 form reaches ``min_slp1_chars``."""
  if not text or min_slp1_chars <= 0:
    return []
  seen: set[str] = set()
  long_tokens: list[str] = []
  for tok in _DEV_COMPOUND_TOKEN_RE.findall(text):
    if "-" in tok or "–" in tok or tok in seen:
      continue
    if len(sanscript.transliterate(tok, sanscript.DEVANAGARI, sanscript.SLP1)) >= min_slp1_chars:
      seen.add(tok)
      long_tokens.append(tok)
  return long_tokens


def validate_devanagari_hyphen_edit(
  raw_token: str,
  candidate: str,
) -> tuple[str, str | None]:
  """Validate and normalize a proposed Devanāgarī hyphenation/sandhi split.

  Applies ``rejoin_merger_violations`` to heal erroneous inline vowel-merger splits,
  rejects markup/newline injections and broken halant-hyphen-vowel boundaries, and
  enforces exact ``canonical_sandhi_skeleton`` equivalence against ``raw_token``.

  Returns:
    ``(cleaned_value, None)`` if valid, else ``(raw_or_candidate, rejection_reason)``.
  """
  if not isinstance(candidate, str) or not candidate.strip():
    return str(candidate), "empty_or_non_str"
  cleaned = regex.sub(r"\s+", " ", candidate.strip())
  if any(ch in cleaned for ch in _FORBIDDEN_OUTPUT_CHARS):
    return cleaned, "unsafe_chars"
  if _INVALID_HALANT_HYPHEN_VOWEL_RE.search(cleaned):
    return cleaned, "halant_hyphen_vowel"

  cleaned = rejoin_merger_violations(raw_token, cleaned)
  if _DANGLING_MARK_AFTER_SEP_RE.search(cleaned):
    return cleaned, "dangling_mark"
  if canonical_sandhi_skeleton(raw_token) != canonical_sandhi_skeleton(cleaned):
    return cleaned, "skeleton_mismatch"

  for space_seg in cleaned.split(" "):
    hyphen_parts = regex.split(r"[-–]", space_seg)
    if any(not part or part == "्" for part in hyphen_parts):
      return cleaned, "dangling_part"
  return cleaned, None


def is_valid_devanagari_hyphen_edit(raw_token: str, candidate: str) -> bool:
  """Return True if ``candidate`` is a valid sandhi-preserving split of ``raw_token``."""
  _, reason = validate_devanagari_hyphen_edit(raw_token, candidate)
  return reason is None


def build_validated_hyphenation_map(
  raw_map: Mapping[str, str],
  *,
  excluded_tokens: Iterable[str] = (),
  keep_unchanged: bool = False,
) -> tuple[dict[str, str], list[tuple[str, str, str]]]:
  """Filter a ``{raw_token: split_token}`` dictionary through sandhi and merger-veto checks."""
  excluded = set(excluded_tokens)
  accepted: dict[str, str] = {}
  rejected: list[tuple[str, str, str]] = []
  for raw_tok, cand in raw_map.items():
    if raw_tok in excluded:
      continue
    cleaned, reason = validate_devanagari_hyphen_edit(raw_tok, cand)
    if reason is not None:
      rejected.append((raw_tok, str(cand), reason))
      continue
    if cleaned != raw_tok or keep_unchanged:
      accepted[raw_tok] = cleaned
  return accepted, rejected


def _compile_hyphenation_pattern(
  token_map: Mapping[str, str],
) -> tuple[regex.Pattern | None, dict[str, str]]:
  """Compile a single-pass Devanāgarī token replacement pattern (O(1) lookup for compound tokens)."""
  effective = {k: v for k, v in token_map.items() if k and v != k}
  if not effective:
    return None, {}
  # Fast O(N) path when every key is a single Devanāgarī word/hyphen compound (matches _DEV_COMPOUND_TOKEN_RE):
  if all(_DEV_COMPOUND_TOKEN_RE.fullmatch(k) for k in effective):
    return _DEV_COMPOUND_TOKEN_RE, effective
  # Fallback for multi-word keys containing spaces/punctuation: longest keys first.
  alternation = "|".join(regex.escape(k) for k in sorted(effective, key=len, reverse=True))
  pat = regex.compile(
    rf"(?<![{_DEV_LETTER_CLASS}\-–])(?:{alternation})(?![{_DEV_LETTER_CLASS}]|[\-–][{_DEV_LETTER_CLASS}])"
  )
  return pat, effective


def apply_hyphenation_map(
  text: str,
  token_map: Mapping[str, str],
  *,
  _compiled: tuple[regex.Pattern | None, dict[str, str]] | None = None,
) -> tuple[str, int]:
  """Apply a validated Devanāgarī token map safely at word/trailing-hyphen boundaries."""
  pat, effective = _compile_hyphenation_pattern(token_map) if _compiled is None else _compiled
  if not text or pat is None:
    return text, 0
  if pat is _DEV_COMPOUND_TOKEN_RE:
    n = 0

    def _repl(m: regex.Match) -> str:
      nonlocal n
      tok = m.group(0)
      rep = effective.get(tok)
      if rep is not None:
        n += 1
        return rep
      return tok

    return pat.sub(_repl, text), n
  return pat.subn(lambda m: effective[m.group(0)], text)


def apply_hyphenation_map_to_details_text(
  md_text: str,
  token_map: Mapping[str, str],
  *,
  title_pattern: str = r"विश्वास-प्रस्तुतिः",
  recursive: bool = False,
  verify_skeleton: bool = True,
  _compiled: tuple[regex.Pattern | None, dict[str, str]] | None = None,
) -> tuple[str, int, int]:
  """Apply ``token_map`` only inside matching ``<details>`` blocks cleanly.

  Returns:
    ``(updated_md_text, modified_blocks, token_replacements)``; leaves ``मूलम्*``
    and unmatched blocks untouched, enforces per-block ``canonical_sandhi_skeleton``
    parity, and checks ``has_balanced_details`` when edits occur.
  """
  from doc_curation.md.content_processor.details import common as details_common

  compiled = _compile_hyphenation_pattern(token_map) if _compiled is None else _compiled
  if not md_text or compiled[0] is None:
    return md_text, 0, 0

  modified_blocks = 0
  token_replacements = 0

  def _repl(blk: details_common.DetailBlock) -> str:
    nonlocal modified_blocks, token_replacements
    new_body, n = apply_hyphenation_map(blk.body_raw, token_map, _compiled=compiled)
    if n == 0 or new_body == blk.body_raw:
      return blk.raw
    if verify_skeleton and canonical_sandhi_skeleton(blk.body_raw) != canonical_sandhi_skeleton(new_body):
      return blk.raw
    modified_blocks += 1
    token_replacements += n
    head = blk.raw[: blk.body_start - blk.start]
    tail = blk.raw[blk.close_start - blk.start :]
    return f"{head}{new_body}{tail}"

  new_md = details_common.replace_detail_blocks(
    md_text,
    _repl,
    title_pattern=title_pattern,
    skip_js_includes=True,
    recursive=recursive,
    require_summary=True,
  )
  if modified_blocks > 0 and not details_common.has_balanced_details(new_md):
    return md_text, 0, 0
  return new_md, modified_blocks, token_replacements


def collect_long_tokens_in_details_dir(
  dir_path: str | Path,
  *,
  title_pattern: str = r"विश्वास-प्रस्तुतिः",
  min_slp1_chars: int = 20,
  skip_index: bool = True,
  recursive: bool = False,
) -> dict[str, str]:
  """Collect unique long unsplit Devanāgarī tokens -> sample line inside matching blocks."""
  from doc_curation.md.content_processor.details import common as details_common

  root = Path(dir_path)
  toks: dict[str, str] = {}
  for p in sorted(root.rglob("*.md")):
    if skip_index and p.name == "_index.md":
      continue
    txt = p.read_text(encoding="utf-8")
    for blk in details_common.parse_details(txt, title_pattern=title_pattern, recursive=recursive):
      for w in collect_long_unsplit_devanagari_tokens(blk.body, min_slp1_chars=min_slp1_chars):
        if w not in toks:
          toks[w] = next((ln.strip() for ln in blk.body.splitlines() if w in ln), blk.body[:120])
  return toks


def apply_hyphenation_map_to_details_dir(
  dir_path: str | Path,
  token_map: Mapping[str, str],
  *,
  title_pattern: str = r"विश्वास-प्रस्तुतिः",
  recursive: bool = False,
  skip_index: bool = True,
  validate: bool = True,
  apply: bool = True,
) -> dict[str, int]:
  """Batch-apply a (validated) Devanāgarī token map to matching ``<details>`` blocks in ``dir_path``."""
  if validate:
    vetted, rejected = build_validated_hyphenation_map(token_map)
  else:
    vetted = {k: v for k, v in token_map.items() if k and v != k}
    rejected = []

  compiled = _compile_hyphenation_pattern(vetted)
  files_checked = 0
  files_modified = 0
  blocks_modified = 0
  token_replacements = 0
  root = Path(dir_path)

  for p in sorted(root.rglob("*.md")):
    if skip_index and p.name == "_index.md":
      continue
    files_checked += 1
    if compiled[0] is None:
      continue
    txt = p.read_text(encoding="utf-8")
    new_txt, n_blk, n_tok = apply_hyphenation_map_to_details_text(
      txt,
      vetted,
      title_pattern=title_pattern,
      recursive=recursive,
      _compiled=compiled,
    )
    if n_blk > 0:
      if apply:
        p.write_text(new_txt, encoding="utf-8")
      files_modified += 1
      blocks_modified += n_blk
      token_replacements += n_tok

  return {
    "accepted_keys": len(vetted),
    "rejected_keys": len(rejected),
    "files_checked": files_checked,
    "files_modified": files_modified,
    "blocks_modified": blocks_modified,
    "token_replacements": token_replacements,
  }
