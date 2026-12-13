"""Validation and safe token-map application for Devanāgarī hyphenation/curation."""
from __future__ import annotations

import argparse
import json
from collections.abc import Callable, Iterable, Mapping
from pathlib import Path

import regex
from indic_transliteration import sanscript

try:
  from doc_curation import _core as _rust_core
except Exception:
  _rust_core = None

from doc_curation.llm.proofreader.guards import (
  canonical_sandhi_skeleton,
  rejoin_merger_violations,
)

_DEV_LETTER_CLASS = r"\u0900-\u0963\u0971-\u097f\u1cd0-\u1cff"
_DEV_COMPOUND_TOKEN_RE = regex.compile(rf"[{_DEV_LETTER_CLASS}]+(?:[-–][{_DEV_LETTER_CLASS}]+)*")
_INVALID_HALANT_HYPHEN_VOWEL_RE = regex.compile(r"\S*म्[-–][आअइईउऊएऐओऔ]\S*")
_HALANT_HYPHEN_RECOVER_RE = regex.compile(r"([म्त्न्]्)[-–]([आअइईउऊएऐओऔ])")
_DANGLING_MARK_AFTER_SEP_RE = regex.compile(r"[\s\-–]\p{M}")
_FORBIDDEN_OUTPUT_CHARS = ("\n", "\r", "<", ">", "[", "]", "`")
_SAFE_BRIDGE_TAILS = (
  "vat", "vAn", "vatt", "maya", "mat", "mAn", "varR", "vajr", "vAh", "vAs",
  "darp", "dIp", "darS", "dAn", "nAy", "nAT", "mAr", "mUr", "mUl",
)
_SANDHI_VOWEL_RIGHT_PREFIXES = (
  "Ahus", "AhUya", "Ahut", "AsIt", "AsId", "AsIn", "eva", "evam", "iti", "api",
  "abrav", "uvAc", "anAs", "akzay", "arjun", "antik", "apaty", "Arjav", "AjYA",
  "AnIy", "Atm", "fzay", "fzI",
)
_SAFE_SHORT_STEMS = frozenset({
  "tva", "sma", "hA", "vA", "cA", "nara", "sura", "gaja", "ratha", "vara",
  "para", "sama", "jana", "vana", "mana", "dana", "pAna", "bANa", "kAma",
  "nAma", "rAma", "sAma", "yAma", "yama", "dama", "Sama", "tama", "hima",
  "sImA", "mahA", "sadA", "yadA", "tadA", "kadA", "ekA", "umA", "ramA",
  "raTA", "kila", "deva", "bahu", "mita", "hita", "jita", "gata", "hata",
  "nava", "Siva", "yuga", "pada", "mada", "suta", "dAna", "pAda", "vAda",
})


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


def has_suspicious_consonant_bridge_split(split_token: str) -> bool:
  """Return True if a hyphenated Devanāgarī split looks like a broken akṣara or clipped stem.

  Catches two ``neural_hyphene`` artifacts:
  1. Moving a word-final consonant across a hyphen onto an initial vowel
     (e.g. ``एक-माहुस्तदा`` for ``एकम् आहुस् तदा``, ``एतान्य-पत्यस्य`` for ``एतान्य् अपत्यस्य``).
  2. Clipping a non-lexicon short ``a/Ā`` stem fragment before a hyphen
     (e.g. ``वड-वामुख``, ``भुज-गेन्द्र``, ``उग्रश्र-वासम्``).
  """
  if not split_token or ("-" not in split_token and "–" not in split_token):
    return False
  from doc_curation.sanskrit.hyphenator.lexicon import word_count_slp1

  for seg in split_token.split(" "):
    parts = regex.split(r"[-–]", seg)
    if len(parts) <= 1:
      continue
    for i, part in enumerate(parts[:-1]):
      ls = sanscript.transliterate(part, sanscript.DEVANAGARI, sanscript.SLP1)
      rs = sanscript.transliterate(parts[i + 1], sanscript.DEVANAGARI, sanscript.SLP1)
      if not ls or not rs:
        continue
      if (
        len(rs) >= 4
        and rs[0] in "mnydv"
        and rs[1] in "aAiIuUfFeEoO"
        and ls[-1] in "aAiIuU"
        and word_count_slp1(rs) == 0
        and not rs.startswith(_SAFE_BRIDGE_TAILS)
        and (word_count_slp1(rs[1:]) >= 2 or rs[1:].startswith(_SANDHI_VOWEL_RIGHT_PREFIXES))
      ):
        return True
      if (
        not part.startswith("्")
        and word_count_slp1(ls) == 0
        and ls.endswith(("a", "A"))
        and 2 <= len(ls) <= 6
        and ls not in _SAFE_SHORT_STEMS
      ):
        return True
  return False


def validate_devanagari_hyphen_edit(
  raw_token: str,
  candidate: str,
  *,
  reject_consonant_bridge: bool = False,
) -> tuple[str, str | None]:
  """Validate and normalize a proposed Devanāgarī hyphenation/sandhi split.

  Applies ``rejoin_merger_violations`` to heal erroneous inline vowel-merger splits,
  rejects markup/newline injections, broken halant-hyphen-vowel boundaries, and
  orphan combining marks, and enforces exact ``canonical_sandhi_skeleton`` equivalence
  against ``raw_token``.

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
  if reject_consonant_bridge and has_suspicious_consonant_bridge_split(cleaned):
    return cleaned, "consonant_bridge"
  return cleaned, None


def is_valid_devanagari_hyphen_edit(
  raw_token: str,
  candidate: str,
  *,
  reject_consonant_bridge: bool = False,
) -> bool:
  """Return True if ``candidate`` is a valid sandhi-preserving split of ``raw_token``."""
  _, reason = validate_devanagari_hyphen_edit(
    raw_token, candidate, reject_consonant_bridge=reject_consonant_bridge
  )
  return reason is None


def build_validated_hyphenation_map(
  raw_map: Mapping[str, str],
  *,
  excluded_tokens: Iterable[str] = (),
  keep_unchanged: bool = False,
  reject_consonant_bridge: bool = False,
) -> tuple[dict[str, str], list[tuple[str, str, str]]]:
  """Filter a ``{raw_token: split_token}`` dictionary through sandhi and merger-veto checks."""
  excluded = set(excluded_tokens)
  accepted: dict[str, str] = {}
  rejected: list[tuple[str, str, str]] = []
  for raw_tok, cand in raw_map.items():
    if raw_tok in excluded:
      continue
    cleaned, reason = validate_devanagari_hyphen_edit(
      raw_tok, cand, reject_consonant_bridge=reject_consonant_bridge
    )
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
  from md_curation.content_processor.details import common as details_common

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
  from md_curation.content_processor.details import common as details_common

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


def _has_suspicious_single_char_space_seg(text: str) -> bool:
  return any(len(seg) == 1 and seg not in {"स", "च", "न"} for seg in text.split(" "))


def partition_tokens_with_hyphene(
  token_contexts: Mapping[str, str],
  *,
  batch_size: int = 1000,
  reject_consonant_bridge: bool = True,
) -> tuple[dict[str, str], dict[str, str]]:
  """Split candidate Devanāgarī tokens via deterministic ``hyphene`` before LLM curation.

  Recovers clean halant-hyphen-vowel boundaries (`[म्त्न्]्-[आअइईउऊएऐओऔ]` -> space),
  enforces ``validate_devanagari_hyphen_edit``, and optionally filters ``neural_hyphene``
  consonant-bridge/clipped-stem artifacts so only high-confidence splits leave residual tokens.

  Returns:
    ``(vetted_splits, residual_token_contexts)``.
  """
  from doc_curation.sanskrit import hyphenator

  keys_list = list(token_contexts)
  vetted: dict[str, str] = {}
  residual: dict[str, str] = {}

  for i in range(0, len(keys_list), batch_size):
    batch = keys_list[i : i + batch_size]
    out_lines = hyphenator.hyphene("\n".join(batch)).splitlines()
    if len(out_lines) != len(batch):
      out_lines = [hyphenator.hyphene(tok) for tok in batch]
    for raw_tok, cand in zip(batch, out_lines):
      norm = _HALANT_HYPHEN_RECOVER_RE.sub(r"\1 \2", cand.strip())
      cleaned, reason = validate_devanagari_hyphen_edit(
        raw_tok,
        norm,
        reject_consonant_bridge=reject_consonant_bridge,
      )
      if reason is None and cleaned != raw_tok and not _has_suspicious_single_char_space_seg(cleaned):
        vetted[raw_tok] = cleaned
      else:
        residual[raw_tok] = token_contexts[raw_tok]
  return vetted, residual


_RESIDUAL_PROMPT_HEADER = (
  "You are an expert Sanskrit sandhi and samāsa segmenter. Given a JSON object `{token: verse_line}`, "
  "segment EVERY `token` ONLY by inserting spaces (` `) at separable *pada* boundaries and hyphens (`-`) inside *samāsa* compounds, "
  "WITHOUT changing, adding, or deleting ANY Devanāgarī character, vowel sign, virāma, visarga, anusvāra, or avagraha.\n"
  "Strict rules:\n"
  "1. NEVER undo fused vowel sandhi (`अ+अ=आ`, `अ+इ=ए`, `अ+उ=ओ`, `आ+उ=औ`, etc.) or start a part with a vowel mātrā (`ा/ि/ी/ु/ू/ृ/े/ै/ो/ौ`).\n"
  "2. Keep doubled consonants exact (`न्न्`, `ल्ल्`, `च्च`) and split yaṇ (`्य् `, `्व् `), final `म् `, `र् `, `त्/द् `, and visarga `स्/श्/ष्` cleanly.\n"
  "3. Leave `token` unchanged if it has no non-destructive split.\n"
  "4. Output ONLY a single flat JSON object `{token: segmented_token}` containing every input key.\n\n"
)


def _parse_json_map(raw_txt: str) -> dict[str, str]:
  stripped = raw_txt.strip()
  s_obj, s_arr = stripped.find("{"), stripped.find("[")
  if s_arr != -1 and (s_obj == -1 or s_arr < s_obj):
    e_arr = stripped.rfind("]")
    if e_arr < s_arr:
      return {}
    obj = json.loads(stripped[s_arr : e_arr + 1])
    out: dict[str, str] = {}
    for item in obj:
      if isinstance(item, dict):
        if "token" in item and "segmented_token" in item:
          out[item["token"]] = item["segmented_token"]
        else:
          out.update(item)
    return out
  e_obj = stripped.rfind("}")
  if s_obj == -1 or e_obj < s_obj:
    return {}
  return json.loads(stripped[s_obj : e_obj + 1])


def _default_gemini_json_caller(
  *,
  api_key_path: str,
  model: str,
  thinking_budget: int,
) -> Callable[[str], str | None]:
  from google.genai import types

  from doc_curation.llm.gemini import keys, rotator

  def _invoke(prompt: str) -> str | None:
    def _call(cur_api_key_path: str, cred_path: str | None) -> str:
      client = keys.get_client(api_key_path=cur_api_key_path, cred_path=cred_path)
      cfg = types.GenerateContentConfig(
        response_mime_type="application/json",
        thinking_config=types.ThinkingConfig(thinking_budget=thinking_budget),
      )
      resp = client.models.generate_content(model=model, contents=prompt, config=cfg)
      return resp.text or ""

    try:
      return rotator._call_with_keys(_call, api_key_path=api_key_path)
    except rotator.AllQuotaExhaustedError:
      return None

  return _invoke


def _invoke_json_map(
  caller: Callable[[str], str | None],
  prompt: str,
) -> dict[str, str] | None:
  """Call ``caller`` cleanly; return ``None`` on quota stop, ``{}`` on malformed output."""
  try:
    raw = caller(prompt)
  except (TimeoutError, OSError, RuntimeError) as exc:
    if type(exc).__name__ == "AllQuotaExhaustedError":
      return None
    return {}
  if raw is None:
    return None
  try:
    return _parse_json_map(raw)
  except (json.JSONDecodeError, ValueError, TypeError):
    return {}


def _write_json_checkpoint(path: Path | None, payload: object) -> None:
  if path is not None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")


def curate_residual_tokens_with_llm(
  token_contexts: Mapping[str, str],
  *,
  checkpoint_path: str | Path | None = None,
  rejected_path: str | Path | None = None,
  batch_size: int = 240,
  repair_batch_size: int = 180,
  api_key_path: str = "gemini_friends",
  model: str = "gemini-3-flash-preview",
  thinking_budget: int = 256,
  repair_rejected: bool = True,
  llm_json_fn: Callable[[str], str | None] | None = None,
) -> tuple[dict[str, str], dict[str, list[str]]]:
  """Resumably curate residual unsplit Devanāgarī tokens with batched JSON LLM calls and deferred repair.

  Uses lazy ``doc_curation.llm.gemini`` / ``google.genai`` imports unless ``llm_json_fn`` is injected,
  validates every candidate via ``build_validated_hyphenation_map(..., keep_unchanged=True)``, and
  stops cleanly on quota exhaustion without discarding saved checkpoint entries.
  """
  ckpt_p = Path(checkpoint_path) if checkpoint_path else None
  rej_p = Path(rejected_path) if rejected_path else None
  curated: dict[str, str] = json.loads(ckpt_p.read_text(encoding="utf-8")) if ckpt_p and ckpt_p.exists() else {}
  rejected: dict[str, list[str]] = json.loads(rej_p.read_text(encoding="utf-8")) if rej_p and rej_p.exists() else {}

  caller = llm_json_fn or _default_gemini_json_caller(
    api_key_path=api_key_path, model=model, thinking_budget=thinking_budget
  )
  todo = sorted(
    (k for k in token_contexts if k not in curated and k not in rejected),
    key=lambda tok: (-len(sanscript.transliterate(tok, sanscript.DEVANAGARI, sanscript.SLP1)), tok),
  )

  for i in range(0, len(todo), batch_size):
    b_keys = todo[i : i + batch_size]
    prompt = _RESIDUAL_PROMPT_HEADER + json.dumps({k: token_contexts[k] for k in b_keys}, ensure_ascii=False)
    prop = _invoke_json_map(caller, prompt)
    if prop is None:
      break
    if not prop:
      continue
    acc, rej = build_validated_hyphenation_map(prop, keep_unchanged=True)
    rej_map = {rk: [token_contexts[rk], bc] for rk, bc, _ in rej if rk in token_contexts}
    for k in b_keys:
      if k in acc and not _has_suspicious_single_char_space_seg(acc[k]):
        curated[k] = acc[k]
      elif k in rej_map:
        rejected[k] = rej_map[k]
      elif k not in curated:
        curated[k] = k
    _write_json_checkpoint(ckpt_p, curated)
    if rej_map:
      _write_json_checkpoint(rej_p, rejected)

  if repair_rejected and rejected:
    rep_keys = list(rejected)
    for i in range(0, len(rep_keys), repair_batch_size):
      b_keys = rep_keys[i : i + repair_batch_size]
      rep_prompt = (
        "These Sanskrit token splits failed our sandhi-skeleton or combining-mark checker. "
        "Fix each entry `{raw_token: [verse_line, bad_split]}` by inserting ONLY spaces/hyphens while preserving "
        "EVERY vowel merger and doubled consonant and never starting a part with a vowel mātrā. Return ONLY `{raw_token: fixed_split}`.\n\n"
        + json.dumps({k: rejected[k] for k in b_keys}, ensure_ascii=False)
      )
      rep_prop = _invoke_json_map(caller, rep_prompt)
      if rep_prop is None:
        break
      if not rep_prop:
        continue
      rep_acc, _ = build_validated_hyphenation_map(rep_prop, keep_unchanged=True)
      for k in b_keys:
        cand = rep_acc.get(k, k)
        curated[k] = cand if not _has_suspicious_single_char_space_seg(cand) else k
        rejected.pop(k, None)
      _write_json_checkpoint(ckpt_p, curated)
      _write_json_checkpoint(rej_p, rejected)

  return curated, rejected


def curate_details_dir(
  dir_path: str | Path,
  *,
  title_pattern: str = r"विश्वास-प्रस्तुतिः",
  min_slp1_chars: int = 20,
  use_llm: bool = False,
  checkpoint_path: str | Path | None = None,
  api_key_path: str = "gemini_friends",
  model: str = "gemini-3-flash-preview",
  apply: bool = False,
) -> dict[str, int]:
  """End-to-end collect -> ``hyphene`` shrink -> optional LLM residual curation -> safe apply."""
  token_contexts = collect_long_tokens_in_details_dir(
    dir_path,
    title_pattern=title_pattern,
    min_slp1_chars=min_slp1_chars,
  )
  vetted, residual = partition_tokens_with_hyphene(token_contexts)
  merged: dict[str, str] = dict(vetted)
  if use_llm and residual:
    llm_curated, _ = curate_residual_tokens_with_llm(
      residual,
      checkpoint_path=checkpoint_path,
      api_key_path=api_key_path,
      model=model,
    )
    for k, v in llm_curated.items():
      if v != k:
        merged[k] = v
  stats = apply_hyphenation_map_to_details_dir(
    dir_path,
    merged,
    title_pattern=title_pattern,
    validate=True,
    apply=apply,
  )
  stats["long_tokens_found"] = len(token_contexts)
  stats["hyphene_vetted"] = len(vetted)
  stats["residual_after_hyphene"] = len(residual)
  return stats


def _main(argv: list[str] | None = None) -> None:
  ap = argparse.ArgumentParser(description="Curate long unsplit Devanāgarī tokens in <details> Markdown trees.")
  ap.add_argument("dir_path", help="Directory containing Markdown files")
  ap.add_argument("--title-pattern", default=r"विश्वास-प्रस्तुतिः")
  ap.add_argument("--min-slp1-chars", type=int, default=20)
  ap.add_argument("--use-llm", action="store_true", help="Curate residual tokens after deterministic hyphene pass")
  ap.add_argument("--checkpoint", default=None, help="Optional JSON checkpoint file for LLM curation")
  ap.add_argument("--api-key-path", default="gemini_friends")
  ap.add_argument("--model", default="gemini-3-flash-preview")
  ap.add_argument("--apply", action="store_true", help="Write changes to disk (default is dry-run)")
  args = ap.parse_args(argv)
  stats = curate_details_dir(
    args.dir_path,
    title_pattern=args.title_pattern,
    min_slp1_chars=args.min_slp1_chars,
    use_llm=args.use_llm,
    checkpoint_path=args.checkpoint,
    api_key_path=args.api_key_path,
    model=args.model,
    apply=args.apply,
  )
  print(json.dumps(stats, ensure_ascii=False, indent=2))


if __name__ == "__main__":
  _main()


# --- Rust core delegation (shell prefers _core when available) ---
if _rust_core is not None:
  _py_collect_long_unsplit_devanagari_tokens = collect_long_unsplit_devanagari_tokens
  def collect_long_unsplit_devanagari_tokens(text: str, *, min_slp1_chars: int = 20) -> list[str]:
    return _rust_core.collect_long_unsplit_devanagari_tokens(text, min_slp1_chars=min_slp1_chars)

  _py_has_suspicious_consonant_bridge_split = has_suspicious_consonant_bridge_split
  def has_suspicious_consonant_bridge_split(split_token: str) -> bool:
    try:
      from doc_curation.sanskrit.hyphenator.lexicon import get_adapter
      return _rust_core.has_suspicious_consonant_bridge_split(split_token, lexicon=get_adapter())
    except Exception:
      return _py_has_suspicious_consonant_bridge_split(split_token)

  _py_validate_devanagari_hyphen_edit = validate_devanagari_hyphen_edit
  def validate_devanagari_hyphen_edit(raw_token: str, candidate: str, *, reject_consonant_bridge: bool = False):
    try:
      from doc_curation.sanskrit.hyphenator.lexicon import get_adapter
      lex = get_adapter() if reject_consonant_bridge else None
      cleaned, reason = _rust_core.validate_devanagari_hyphen_edit(raw_token, candidate, reject_consonant_bridge=reject_consonant_bridge, lexicon=lex)
      return cleaned, reason
    except Exception:
      return _py_validate_devanagari_hyphen_edit(raw_token, candidate, reject_consonant_bridge=reject_consonant_bridge)

  def is_valid_devanagari_hyphen_edit(raw_token: str, candidate: str, *, reject_consonant_bridge: bool = False) -> bool:
    _, reason = validate_devanagari_hyphen_edit(raw_token, candidate, reject_consonant_bridge=reject_consonant_bridge)
    return reason is None

  _py_build_validated_hyphenation_map = build_validated_hyphenation_map
  def build_validated_hyphenation_map(raw_map, *, excluded_tokens=(), keep_unchanged=False, reject_consonant_bridge=False):
    try:
      from doc_curation.sanskrit.hyphenator.lexicon import get_adapter
      lex = get_adapter() if reject_consonant_bridge else None
      accepted, rejected = _rust_core.build_validated_hyphenation_map(dict(raw_map), excluded_tokens=list(excluded_tokens), keep_unchanged=keep_unchanged, reject_consonant_bridge=reject_consonant_bridge, lexicon=lex)
      return accepted, rejected
    except Exception:
      return _py_build_validated_hyphenation_map(raw_map, excluded_tokens=excluded_tokens, keep_unchanged=keep_unchanged, reject_consonant_bridge=reject_consonant_bridge)

  _py_apply_hyphenation_map = apply_hyphenation_map
  def apply_hyphenation_map(text: str, token_map, *, _compiled=None):
    if _compiled is not None:
      return _py_apply_hyphenation_map(text, token_map, _compiled=_compiled)
    try:
      return _rust_core.apply_hyphenation_map(text, dict(token_map))
    except Exception:
      return _py_apply_hyphenation_map(text, token_map)
