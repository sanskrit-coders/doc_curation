"""Sequential core↔translation alignment via batched LLM index mapping.

Provider-agnostic core: no baked-in assumptions about the text (no sūtra
numbers, no Devanagari handling).  All provider calls live in
``doc_curation.llm.opencode.translation_matcher`` and
``doc_curation.llm.gemini.translation_matcher``; this module only needs a
``generate_fn(prompt_text) -> str`` callable, so it also works with any
``LlmBackend.generate_content``.

Token-minimal protocol (single sweep, cursor-based):

1. The translation is used UNSPLIT, as plain canonical text (dash-glue
   separated, whitespace kept); footnote-definition blocks (``[^x]:``)
   are excised up front and consulted only for Notes.
2. Core texts are walked in order in batches sized by character budget.
   Each LLM call sends the next unmapped core batch plus the next
   unmapped translation window starting exactly where the last confirmed
   mapping ended — position travels by integer word cursors, never by
   re-sending settled text.  The following batch's cores ride along as
   read-only lookahead so a batch never swallows their content.
 3. The model returns *positions only*: ``{"starts": {core_idx: word_idx},
    "skip": [...], "next_en": int}`` — indices into its own whitespace
    split of the plain window text (verified against the told string
    count), shifted to global by the caller.  Span ends are implied by
    the next start (the last core of a batch ends at ``next_en``), so
    output is a handful of integers instead of copied text (which also
    guarantees the takes stay canonical-text verbatim).  Because spans
    are word ranges, the model splits sentences as it pleases —
    clause-level splits land precisely, with no carry/overlap machinery.
 4. Each reply is validated (exact key set, ints in range, non-decreasing,
    first start == window start, every non-skipped core takes >= 1 word,
    ``next_en`` sane, early stopping always allowed — where the
    translation ends is the model's call, reported, never forced); on
    failure only that
    batch is retried with the error appended.  After ``max_retries`` it
    raises rather than silently misaligning (cf. detail_chunker).
 5. Cores the model explicitly lists in ``"skip"`` (genuinely no English
    words rendering them: colophons, bare interjections, untranslated
    passages) get NO Translation block — only a
    ``<!-- TRANSLATION-SKIPPED -->`` marker — so output never contains
    empty Translation blocks; skips are reported in the Appendix.
 6. Scope bounds (``end_file`` / ``end_after``) truncate the stream when
    the md file's scope ends before the translation directory does, so
    the final batch is never forced to swallow foreign tail material.
    Oversized takes and overshooting final batches are logged as
    warnings (free diagnostics, no extra LLM calls).
"""

import logging
import os
import string

import regex

from doc_curation import _core
from md_curation.content_processor import section_helper
from md_curation.content_processor.details import common as details_common
from md_curation.content_processor.details.maker import (
  translation_details)

def _canon_text(s):
  """Canonical translation text (Rust-backed)."""
  return _core.tm_canon_text(s or "")


def _pos_tag(n):
  """Position-tag text recording ``n`` consumed words in its file (Rust-backed)."""
  return _core.tm_pos_tag(n)


def _strip_pos_tags(body):
  """Remove position tags (legacy and word-count variants)."""
  return _core.tm_strip_pos_tags(body)


def _footnote_defs_from_text(body):
  """``{marker: def text}`` for ``[^x]:`` definition blocks in raw body."""
  return _core.tm_footnote_defs_from_text(body)


def _def_spans(body):
  """Raw ``(start, end)`` spans of ``[^x]:`` definition blocks."""
  return _core.tm_def_spans(body)


def _content_spans(body):
  """Raw ``(start, end)`` spans of content words in canonical ``body``."""
  return _core.tm_content_spans(body)


def _content_words(body):
  """Content-word list (see :func:`_content_spans`); canonicalizes."""
  return _core.tm_content_words(body or "")


def _load_translation_data(translation_paths):
  """``{path: (frontmatter, body, word_spans, defs)}`` fresh from disk.

  ``body`` is the canonical body (:func:`_canon_text`) with position
  tags stripped (footnote defs and paragraph structure intact); ``word_spans`` are raw ``(start, end)`` spans
  of content words (def ranges excluded) so tag moves never touch
  content; ``defs`` maps footnote markers to def text for Notes blocks.
  """
  out = {}
  for path in translation_paths:
    with open(path, encoding="utf-8") as f:
      raw = f.read()
    m = regex.match(r"^(\+\+\+.*?\+\+\+)\n?", raw, flags=regex.DOTALL)
    front = m.group(1) + "\n\n" if m else ""
    body = raw[len(m.group(0)) if m else 0:]
    body = _canon_text(_strip_pos_tags(body))
    defs = _footnote_defs_from_text(body)
    spans = _content_spans(body)
    out[path] = (front, body, spans, defs)
  return out


def _file_words(files_data, path):
  """Content-word list for one loaded file."""
  _, body, spans, _ = files_data[path]
  return [body[s:e] for s, e in spans]


def _load_batch_prompt_template():
  """Read the batch-prompt template from its sibling md file (fresh each call).

  The prose lives in ``translation_matcher_prompt.md`` next to this
  module so it can be edited without code changes; a leading HTML
  comment documents the ``$placeholders`` and is stripped before use.
  """
  path = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                      "translation_matcher_prompt.md")
  with open(path, encoding="utf-8") as f:
    raw = f.read()
  body = regex.sub(r"\A\s*<!--.*?-->\s*", "", raw, flags=regex.DOTALL)
  return string.Template(body.rstrip("\n"))


def _prompt_for_batch(core_batch, c_start, en_window, e_start,
                      total_core, total_en, prev_text=None, upcoming=None):
  """``upcoming`` is ``(start_idx, [texts])`` for the next batch's cores
  (read-only context), or ``None``/``[]`` on the last batch."""
  core_lines = "\n".join(
    f"core[{c_start + i}]: {s}" for i, s in enumerate(core_batch))
  # Plain canonical text, deliberately NOT pre-numbered: the model splits
  # it by regex \s itself and reports positions into its own split
  # (verified against e_window_count), which keeps prompts small.
  en_text = " ".join(en_window)
  upcoming_block = ""
  if upcoming:
    u_start, u_texts = upcoming
    upcoming_lines = "\n".join(
      f"core[{u_start + i}]: {s}" for i, s in enumerate(u_texts))
    upcoming_block = (
      "\nUPCOMING CORES (context only — place NOTHING here, just do not "
      "swallow their content into this batch's spans):\n"
      f"{upcoming_lines}\n")
  anchor = (f"\nThe translation continues from these trailing words "
            f"(already consumed — do NOT take them again): {prev_text}\n"
            f"Your first span must continue AFTER them.\n"
            if prev_text else "")
  c_end = c_start + len(core_batch)
  pace = round(c_end * total_en / max(total_core, 1))
  pacing = (f"\nPACING: after this batch {c_end} of {total_core} cores will "
            f"be placed; you should then have consumed roughly {pace} of "
            f"{total_en} translation words. If your next_en falls far "
            f"short of that, you are starving later cores — widen spans "
            f"and skip less. (A tight verse cluster may locally consume "
            f"less; do not overcorrect for one.)\n")
  return _load_batch_prompt_template().substitute(
    total_core_m1=total_core - 1, total_core=total_core,
    total_en_m1=total_en - 1, total_en=total_en, c_start=c_start,
    c_last=c_end - 1, e_start=e_start, e_window_count=len(en_window),
    anchor=anchor, pacing=pacing, core_lines=core_lines, en_words=en_text,
    upcoming=upcoming_block)


def _parse_mapping(reply):
  """Extract (starts, skip, next_en) from model output (Rust-backed)."""
  return _core.tm_parse_mapping(reply or "")


def _validate_batch(starts, skip, next_en, c_start, c_end, wlen,
                    remaining):
  """Normalize to ({int: int}, [int], int), or raise ValueError (Rust-backed)."""
  try:
    norm = {int(k): int(v) for k, v in starts.items()}
  except (TypeError, ValueError):
    raise ValueError("starts keys/values must be integers")
  if not isinstance(next_en, int) or isinstance(next_en, bool):
    raise ValueError("next_en must be an integer")
  return _core.tm_validate_batch(norm, list(skip), next_en, c_start, c_end, wlen, remaining)


def seq_match_texts_to_translation(
    texts, translation_text, generate_fn=None,
    batch_core_chars=800, window_en_chars=8000, max_retries=2):
  """Align core texts to translation spans via batched LLM (or local DP) word mapping."""
  if generate_fn is None:
    from doc_curation.llm.proofreader.translation_aligner import local_translation_generate_fn
    generate_fn = local_translation_generate_fn
  texts = [regex.sub(r"\s+", " ", (t or "").strip()) for t in (texts or [])]
  n = len(texts)
  if n == 0:
    return []
  # Footnote definitions are metadata, not sequence positions: excised
  # before word-splitting (look them up by marker for Notes blocks).
  en = _content_words(_strip_pos_tags(translation_text or ""))
  m = len(en)
  if m == 0:
    return ["" for _ in texts]
  if n == 1:
    return [_canon_text(translation_text)]

  # Precompute char lengths for budgeting.
  core_lens = [len(t) for t in texts]
  en_lens = [len(w) + 1 for w in en]

  out_takes = {}  # core idx -> (start, end) with end exclusive
  c, e = 0, 0
  while c < n:
    if e >= m:
      # Translation exhausted: remaining cores map to empty spans,
      # no LLM call needed.
      logging.info("matcher tail cores[%d:%d] exhausted "
                   "(en cursor %d >= %d words): %d skipped, no LLM call",
                   c, n, e, m, n - c)
      for i in range(c, n):
        out_takes[i] = (m, m)
      break
    # Core batch within budget (at least one text).
    c_end = c + 1
    while (c_end < n
           and sum(core_lens[c:c_end + 1]) <= batch_core_chars):
      c_end += 1
    e_end = _plan_window(sum(core_lens[c:c_end]), sum(core_lens[c:]),
                         en_lens, e, m, window_en_chars)
    is_last = (c_end == n)
    if is_last:
      e_end = m  # final batch sees to the stream end (maximal context;
      # stopping early stays allowed — unmatched tail is reported)
    prev = " ".join(en[max(0, e - 25):e]) if e > 0 else None
    upcoming = _peek_batch(texts, core_lens, c_end, n, batch_core_chars)
    norm, _skipped, next_en = _map_batch(
      texts[c:c_end], c, en[e:e_end], e, n, m, generate_fn, max_retries,
      prev_text=prev, upcoming=upcoming)
    for i in range(c, c_end):
      s = norm[i]
      e_next = norm[i + 1] if i + 1 < c_end else next_en
      out_takes[i] = (s, e_next)
    c, e = c_end, next_en

  out = []
  for i in range(n):
    s, e_next = out_takes[i]
    out.append(" ".join(en[s:e_next]))
  return out


def _plan_window(batch_chars, rem_core_chars, en_lens, e, m,
                 window_en_chars):
  """End index (exclusive) of the EN window for a batch (Rust-backed)."""
  return _core.tm_plan_window(batch_chars, rem_core_chars, list(en_lens), e, m, window_en_chars)


def _peek_batch(texts, lens, start, total, budget):
  """``(start, [texts])`` of the batch beginning at ``start`` (Rust-backed)."""
  return _core.tm_peek_batch(list(texts), list(lens), start, total, budget)


def _map_batch(core_batch, c, en_window, e, n, m, generate_fn, max_retries,
               prev_text=None, upcoming=None):
  """Map one batch; returns (norm {core: word_start}, skipped, next_en).

  Retries narrowly.  ``prev_text`` (trailing already-consumed words
  just before this window, if any) is shown to the model as a
  continuity anchor; those words are never re-taken.  ``upcoming`` is
  ``(start_idx, [texts])`` for the next batch's cores (read-only
  context against cross-batch gobbling).
  """
  prompt = _prompt_for_batch(core_batch, c, en_window, e, n, m,
                             prev_text=prev_text, upcoming=upcoming)
  reply, err = None, None
  for _ in range(max_retries + 1):
    try:
      reply = generate_fn(prompt if err is None else prompt + (
        f"\n\nYour previous reply was invalid: {err} "
        "Reply again with ONLY the corrected JSON."))
      starts, skip, next_en = _parse_mapping(reply)
      # Validated in the model's window-relative indices, then shifted
      # to global: everything downstream (takes, cursors, markers, tags)
      # is global, while retry errors stay in the model's own language.
      norm, skipped, next_en = _validate_batch(
        starts, skip, next_en, c, c + len(core_batch),
        len(en_window), m - e)
      norm = {k: v + e for k, v in norm.items()}
      next_en += e
      # Free diagnostics (no extra LLM calls): flag pile-ups while the
      # cursors still tell where they happened.
      widths = [((norm[c + k + 1] if k + 1 < len(core_batch) else next_en)
                 - norm[c + k]) for k in range(len(core_batch))]
      widest = max(widths) if widths else 0
      if widest > 200:
        k = widths.index(widest)
        logging.warning(
          "matcher batch core[%d:%d]: core %d takes %d words "
          "(en[%d:%d]) — possible pile-up/overshoot, verify placement",
          c, c + len(core_batch), c + k, widest, norm[c + k],
          norm[c + k] + widest)
      if c + len(core_batch) < n:
        # Starvation check against the paced share: systematic
        # under-consumption piles up into a forced blob at the end
        # (the final batch must consume everything left).  Verse
        # clusters legitimately run lean, so this is only a warning.
        paced = (len(core_batch) / max(n - c, 1)) * (m - e)
        if paced >= 10 and next_en - e < paced / 3:
          logging.warning(
            "matcher batch core[%d:%d] consumes %d of %d remaining "
            "words (paced share ~%d) — later cores may starve, or the "
            "stream overshoots the file's scope (consider "
            "end_file/end_after)", c, c + len(core_batch), next_en - e,
            m - e, round(paced))
      logging.info("matcher batch core[%d:%d] -> en[%d:%d] (%d skipped)",
                   c, c + len(core_batch), e, next_en, len(skipped))
      return norm, skipped, next_en
    except ValueError as ex:
      err = str(ex)
      logging.warning("matcher batch [%d,%d) invalid (%s), retrying",
                      c, c + len(core_batch), err)
  raise RuntimeError(
    f"matcher batch core[{c}:{c + len(core_batch)}] failed validation "
    f"{max_retries + 1}x; last error: {err}")



def _match_end_anchor(words, end_after):
  """Exclusive end word-count of the stream for an ``end_after`` anchor (Rust-backed)."""
  return _core.tm_match_end_anchor(list(words), end_after or "")


def _translation_files_sorted(translation_path, start_file=None,
                              end_file=None):
  """Ordered translation file paths from a dir or a single file.

  :param translation_path: directory of translation ``*.md`` files, or a
    single ``*.md`` file path.
  :param start_file: basename to start from (e.g. ``"12.md"``); ``None``
    starts with the first file.  Uses
    :func:`md_curation.library.get_md_files_from_path` (skips
    dotfiles and ``_``-prefixed files) by default, but an explicitly
    requested ``start_file`` that exists on disk (e.g. ``"_index.md"``,
    the pāda preface) is honoured and placed first, followed by the
    numbered files.
  :param end_file: basename to stop at (inclusive); ``None`` runs to the
    last file.  Bounds the translation stream when the md file's scope
    ends before the directory does (e.g. an adhikaraṇa file ending at
    sūtra 22 while the directory runs on to later sūtras) — without it
    the final batch would be forced to swallow foreign tail material.
  :return: list of absolute file paths, this file and later siblings.
  """
  from md_curation.library import get_md_files_from_path

  if os.path.isfile(translation_path):
    paths = [os.path.abspath(translation_path)]
  else:
    md_files = get_md_files_from_path(
      dir_path=translation_path,
      file_name_filter=lambda x: not os.path.basename(str(x)).startswith((".", "_")))
    paths = sorted(
      {os.path.abspath(str(mf.file_path)) for mf in md_files},
      key=lambda s: [int(p) if p.isdigit() else p
                     for p in regex.split(r"(\d+)", s)])
  if start_file is not None:
    names = [os.path.basename(p) for p in paths]
    if start_file not in names:
      # An explicitly requested file that exists on disk but is excluded
      # by the default filter (notably ``_index.md``) still anchors the
      # run: include it first, then the numbered siblings.
      start_path = os.path.join(os.path.abspath(translation_path),
                                start_file)
      if os.path.isdir(translation_path) and os.path.isfile(start_path):
        paths = [os.path.abspath(start_path)] + paths
        names = [os.path.basename(p) for p in paths]
      else:
        raise ValueError(
          f"start_file {start_file!r} not found in {translation_path}; "
          f"available: {names}")
    paths = paths[names.index(start_file):]
  if end_file is not None:
    names = [os.path.basename(p) for p in paths]
    if end_file not in names:
      raise ValueError(
        f"end_file {end_file!r} not found in {translation_path}; "
        f"available: {names}")
    paths = paths[:names.index(end_file) + 1]
  return paths


def _continue_marker(done_core, total_core, next_en, total_en,
                     total_paras, files):
  return _core.tm_continue_marker(
    done_core, total_core, next_en, total_en, total_paras, list(files)
  )


def _parse_continue_marker(text):
  """(done_core, next_en, total_core, total_en, total_paras, files) or None."""
  return _core.tm_parse_continue_marker(text)


def _todo_tokens(cur_todo):
  """[(kind, text)] with kind in details/sep/bare, details never chopped."""
  return _core.tm_todo_tokens(cur_todo)


def _split_header_rest(text):
  """(header, rest): header runs through the last वैयासिक line."""
  return _core.tm_split_header_rest(text)


def _bare_paras(rest):
  """[(seg_index, para_text)] bare paragraphs outside <details> blocks (Rust-backed)."""
  return _core.tm_bare_paras(rest)


def _has_bare_devanagari(rest):
  return _core.tm_has_bare_devanagari(rest)


def _has_unmapped_mula(text, valid_titles=("Translation", "Translation - Notes")):
  """True if some मूलम् block lacks a Translation block directly above (Rust-backed)."""
  return _core.tm_has_unmapped_mula(text, list(valid_titles))


def _split_leading_mapped(text, valid_titles=("Translation", "Translation - Notes")):
  """(done_head, todo_tail): cut after the leading run of mapped मूलम् blocks (Rust-backed)."""
  return _core.tm_split_leading_mapped(text, list(valid_titles))


def _update_pos_tags(files_data, used_paths, next_en):
  """Advance position tags to the global ``next_en`` word cursor.

  Returns basenames of files whose tag moved.  Files fully before the
  cursor get the tag at end, the file holding it after its consumed
  words, later files at start (tag at 0 is written explicitly so the
  next input position is unambiguous everywhere).  Only the tag line
  moves — bodies (defs, formatting, bytes) are otherwise preserved.
  Tags are write-only breadcrumbs for humans; the md progress marker
  holds the true cursors.
  """
  bounds, start = {}, 0
  for path in used_paths:
    _, _, spans, _ = files_data[path]
    bounds[path] = (start, start + len(spans))
    start += len(spans)
  changed = []
  for path in used_paths:
    front, body, spans, _ = files_data[path]
    s, e = bounds[path]
    new_pos = min(max(next_en - s, 0), e - s)
    tag = _pos_tag(new_pos)
    if new_pos <= 0:
      new_body = tag + "\n\n" + body.lstrip("\n") if body.strip() else tag + "\n"
    elif new_pos >= len(spans):
      new_body = body.rstrip("\n") + "\n\n" + tag + "\n"
    else:
      off = spans[new_pos - 1][1]
      new_body = (body[:off].rstrip() + "\n\n" + tag + "\n\n"
                  + body[off:].lstrip())
    if new_body != body:
      tmp = path + ".tmp"
      with open(tmp, "w", encoding="utf-8") as f:
        f.write(front + new_body)
      os.replace(tmp, path)
      changed.append(os.path.basename(path))
  return changed


def _count_translation_blocks(text, translation_title, notes_title):
  """Return ``(notes_count, empty_translation_count)`` using balanced ``details`` parsing."""
  return _core.tm_count_translation_blocks(text, translation_title, notes_title)


def _appendix_text(total_core, total_paras, used_files, done_text, tagged,
                   scope=None, unmatched=0, translation_title="Translation",
                   notes_title="Translation - Notes"):
  """Appendix block; counts Notes/skipped blocks in done_text (Rust-backed)."""
  return _core.tm_appendix_text(
    total_core, total_paras, list(used_files), done_text, list(tagged),
    scope=scope, unmatched=unmatched,
    translation_title=translation_title, notes_title=notes_title,
  )


def _atomic_write(path, content):
  tmp = path + ".tmp"
  with open(tmp, "w", encoding="utf-8") as f:
    f.write(content)
  os.replace(tmp, path)


def _mula_blocks(rest):
  """[(block_text, sentence)] for each <details>..मूलम्..</details>, in order."""
  return [(tag, s) for tag, s, _ in _mula_entries(rest)]


#: Skip marker written directly above a मूलम् block whose core the model
#: explicitly skipped (genuinely no English counterpart).  Skipped blocks
#: count as done (never get Translation blocks, never re-enter the todo),
#: and are reported in the Appendix.  ASCII-only, so bare-Sanskrit guards
#: ignore it.
TRANSLATION_SKIPPED_TAG = "<!-- TRANSLATION-SKIPPED -->"


def _mula_entries_with_spans(text, valid_titles=("Translation", "Translation - Notes")):
  """[(start, end, block_text, sentence, mapped)] for each मूलम् block, in order."""
  return _core.tm_mula_entries_with_spans(text, list(valid_titles))


def _mula_entries(text, valid_titles=("Translation", "Translation - Notes")):
  """[(block_text, sentence, mapped)] for each मूलम् block, in order."""
  return [
    (raw, body, mapped)
    for _, _, raw, body, mapped in _mula_entries_with_spans(text, valid_titles=valid_titles)
  ]


def _finalize_appendix(md_path, total_core, total_paras, used_files,
                       tagged, translation_title="Translation",
                       notes_title="Translation - Notes"):
  """Strip any marker, verify fully mapped, append Appendix. Returns summary."""
  valid_titles = (translation_title, notes_title)
  with open(md_path, encoding="utf-8") as f:
    cur_text = f.read()
  cur_header, cur_rest = _split_header_rest(cur_text)
  cur_rest_nomarker = regex.sub(
    r"<!--\s*TRANSLATION-MATCH-CONTINUE.*?-->", "", cur_rest,
    flags=regex.DOTALL)
  if _has_unmapped_mula(cur_rest_nomarker, valid_titles=valid_titles):
    raise RuntimeError(f"{md_path}: unmapped मूलम् remains at finalize.")
  body_nodetails = details_common.remove_details(
    cur_rest_nomarker, skip_js_includes=False, clean_newlines=False
  )
  body_nodetails = regex.sub(r"\[\[[^\]]*\]\]", "", body_nodetails)
  if regex.search(r"[\u0900-\u097F]{2,}", body_nodetails):
    raise RuntimeError(f"{md_path}: bare Sanskrit remains at finalize.")
  notes, empty = _count_translation_blocks(cur_rest_nomarker, translation_title, notes_title)
  skipped = cur_rest_nomarker.count(TRANSLATION_SKIPPED_TAG)
  paras_txt = total_paras if total_paras is not None else "?"
  appendix = (
    "<details><summary>Appendix</summary>\n\n"
    f"- {total_core} sentences from {paras_txt} paragraphs interleaved "
    f"with translations from [{', '.join(used_files)}].\n"
    f"- {notes} Translation - Notes blocks; {skipped} skipped "
    "(no counterpart found).\n"
    + (f"- WARNING: {empty} empty Translation blocks (unexpected).\n"
       if empty else "")
    + ("position tags advanced in: " + ", ".join(tagged) + ".\n"
       if tagged else "") +
    "</details>\n")
  _atomic_write(md_path, cur_header + cur_rest_nomarker.rstrip()
                + "\n\n" + appendix)
  return {"status": "done", "sentences": total_core,
          "paragraphs": total_paras, "notes": notes, "empty": empty,
          "skipped": skipped, "files": used_files, "tagged": tagged}


def insert_translation_details(md_path, translation_dir_path, start_file=None,
                               end_file=None, end_after=None, generate_fn=None,
                               batch_core_chars=800, window_en_chars=8000,
                               max_retries=2, dry_run=False,
                               translation_title="Translation",
                               notes_title=None):
  """Map translations onto pre-made मूलम् sentences and insert them."""
  if generate_fn is None:
    from doc_curation.llm.proofreader.translation_aligner import local_translation_generate_fn
    generate_fn = local_translation_generate_fn
  if notes_title is None:
    notes_title = "Translation - Notes" if translation_title == "Translation" else f"{translation_title} - Note"
  valid_titles = (translation_title, notes_title)
  used_paths = _translation_files_sorted(translation_dir_path, start_file,
                                           end_file)
  used_files = [os.path.basename(p) for p in used_paths]

  with open(md_path, encoding="utf-8") as f:
    text = f.read()
  header, rest = _split_header_rest(text)
  marker = _parse_continue_marker(rest)

  if marker is None:
    if _has_bare_devanagari(rest):
      raise RuntimeError(
        f"{md_path} still has bare Sanskrit outside details; run "
        "generic_sanskrit_vipra_mUla first, then insert translations.")
    blocks = _mula_blocks(rest)
    if not blocks:
      if "<summary>Appendix</summary>" in rest:
        return {"status": "already-done", "sentences": 0,
                "paragraphs": 0, "notes": 0, "empty": 0,
                "files": used_files}
      app = ("<details><summary>Appendix</summary>\n\n"
             "No mismatches or anomalies detected.\n</details>\n")
      if not dry_run:
        _atomic_write(md_path, text if text.endswith("\n") else text + "\n"
                      + ("" if rest.endswith("\n\n") else "\n") + app)
      return {"status": "appendix-only", "sentences": 0,
              "paragraphs": 0, "notes": 0, "empty": 0,
              "files": used_files}
    total_core = len(blocks)
    total_paras = total_core  # 1:1 sentences↔blocks from here on
    if not _has_unmapped_mula(rest, valid_titles=valid_titles):
      if "<summary>Appendix</summary>" in rest:
        return {"status": "already-done",
                "sentences": total_core, "paragraphs": total_paras,
                "notes": 0, "empty": 0, "files": used_files}
      if dry_run:
        return {"status": "done", "sentences": total_core,
                "paragraphs": total_paras, "notes": 0, "empty": 0,
                "files": used_files, "tagged": []}
      return _finalize_appendix(md_path, total_core, total_paras,
                                used_files, [], translation_title=translation_title,
                                notes_title=notes_title)
    done_core, next_en = 0, 0
    if not dry_run:
      # Fresh md run: stale position tags would mislead the next input,
      # so reset them to 0 before mapping anything.
      files_data = _load_translation_data(used_paths)
      _update_pos_tags(files_data, used_paths, 0)
  else:
    (done_core, next_en, total_core, _total_en_marked, _paras_marked,
     marked_files) = marker
    if marked_files and marked_files != used_files:
      logging.warning("translation file set changed since marker %s; "
                      "resuming by cursors anyway", marked_files)
    total_paras = _paras_marked

  # ---- checkpointed batch loop ----
  # Invariants: sentences [0, done_core) already carry Translation blocks
  # in the file's done region; the todo region holds the remaining bare
  # मूलम् blocks; next_en indexes the freshly rebuilt EN stream, whose
  # per-file position tags mirror it on disk.
  tagged = []
  finalized = False
  final_notes = final_empty = 0
  mem_todo = None  # dry-run only: remaining todo text carried in memory
  while True:
    if dry_run and mem_todo is not None:
      cur_todo = mem_todo
      cur_done_core, cur_next_en = done_core, next_en
    else:
      # Reread everything before each call (concurrent-edit safe).
      with open(md_path, encoding="utf-8") as f:
        cur_text = f.read()
      cur_header, cur_rest = _split_header_rest(cur_text)
      cur_marker = _parse_continue_marker(cur_rest)
      if cur_marker is None:
        if done_core or next_en:
          raise RuntimeError(
            f"{md_path}: progress marker vanished; refusing to continue.")
        cur_todo = cur_rest
        cur_done_core, cur_next_en = 0, 0
      else:
        if (cur_marker[0], cur_marker[1]) != (done_core, next_en):
          # Another process advanced the file; adopt the file's cursors.
          done_core, next_en = cur_marker[0], cur_marker[1]
          logging.info("adopting on-disk cursors done_core=%d next_en=%d",
                       done_core, next_en)
        pieces = regex.split(r"<!--\s*TRANSLATION-MATCH-CONTINUE.*?-->",
                             cur_rest, maxsplit=1, flags=regex.DOTALL)
        cur_todo = pieces[1] if len(pieces) > 1 else ""
        cur_done_core, cur_next_en = done_core, next_en
        if cur_marker[2] != total_core:
          raise RuntimeError(
            f"{md_path}: marker total_core changed; refusing to continue.")
      if dry_run:
        mem_todo = cur_todo

    # Translation word stream rebuilt from disk every batch (honors
    # tags and any external edits; unmatched tail words continue into the
    # window).  Footnote defs come from the FULL files (a take may cite
    # a def defined past the scope anchor); mappable words stop at it.
    files_data = _load_translation_data(used_paths)
    words_all = [w for p in used_paths for w in _file_words(files_data, p)]
    footnote_defs = {}
    for p in used_paths:
      footnote_defs.update(files_data[p][3])
    full_m = len(words_all)
    if end_after is not None:
      words_all = words_all[:_match_end_anchor(words_all, end_after)]
    en = words_all
    m = len(en)
    en_lens = [len(w) + 1 for w in en]

    # Todo मूलम् sentences from the todo text (source of truth).
    # A leading run of already-mapped blocks may linger here (older
    # checkpoints left them in place); skip it so the batch always
    # starts at the first unmapped sentence.  Those skipped sentences
    # are already counted in done_core, so g0 stays cur_done_core.
    # A mapped block after an unmapped one means corruption → raise.
    todo_entries_spans = _mula_entries_with_spans(cur_todo, valid_titles=valid_titles)
    skipped = 0
    while skipped < len(todo_entries_spans) and todo_entries_spans[skipped][4]:
      skipped += 1
    if any(mapped for _, _, _, _, mapped in todo_entries_spans[skipped:]):
      raise RuntimeError(
        f"{md_path}: mapped मूलम् block after unmapped ones; "
        "file changed incompatibly.")
    todo_texts = [s for _, _, _, s, _ in todo_entries_spans[skipped:]]
    if cur_done_core + len(todo_texts) != total_core:
      raise RuntimeError(
        f"{md_path}: expected {total_core - cur_done_core} remaining "
        f"मूलम् sentences, todo has {len(todo_texts)}; "
        "file changed incompatibly.")

    if not todo_texts:
      break  # done: finalize below

    # Batch = leading todo sentences within budget (≥1).
    n_sent = 1
    while (n_sent < len(todo_texts)
           and sum(len(t) for t in todo_texts[:n_sent + 1]) <= batch_core_chars):
      n_sent += 1
    batch_texts = todo_texts[:n_sent]
    g0, g1 = cur_done_core, cur_done_core + n_sent

    e = cur_next_en
    if e >= m:
      translations = [""] * len(batch_texts)  # exhausted: no LLM call
      skipped_flags = [True] * len(batch_texts)
      next_en_new = m
      logging.info("matcher tail cores[%d:%d] exhausted "
                   "(en cursor %d >= %d words): %d skipped, no LLM call",
                   g0, g1, e, m, len(batch_texts))
    else:
      e_end = _plan_window(sum(len(t) for t in batch_texts),
                           sum(len(t) for t in todo_texts),
                           en_lens, e, m, window_en_chars)
      if g1 == total_core:
        e_end = m  # final batch sees to the stream end (maximal context;
        # stopping early stays allowed — unmatched tail is reported)
      prev = " ".join(en[max(0, e - 25):e]) if e > 0 else None
      todo_lens = [len(t) for t in todo_texts]
      peek = _peek_batch(todo_texts, todo_lens, n_sent, len(todo_texts),
                         batch_core_chars)
      upcoming = (g1, peek[1]) if peek is not None else None
      norm, skipped_batch, next_en_new = _map_batch(
        batch_texts, g0, en[e:e_end], e, total_core, m,
        generate_fn, max_retries, prev_text=prev, upcoming=upcoming)
      skip_set = set(skipped_batch)
      skipped_flags = [(g0 + k) in skip_set for k in range(len(batch_texts))]
      translations = []
      for k in range(len(batch_texts)):
        s = norm[g0 + k]
        e_next = norm[g0 + k + 1] if k + 1 < len(batch_texts) else next_en_new
        translations.append("" if skipped_flags[k]
                            else " ".join(en[s:e_next]))

    if dry_run:
      # Memory-only: mapping already validated above; carry remainder.
      last_end = todo_entries_spans[skipped + n_sent - 1][1]
      mem_todo = mem_todo[last_end:]
      done_core, next_en = g1, next_en_new
      continue

    # Surgery (fresh read below does the real splice): IDs only here.
    # NOTE: translations list above aligns 1:1 with batch_texts.
    done_core, next_en = g1, next_en_new

    # Checkpoint: reread done region (concurrent-edit safe), then write
    # the md checkpoint FIRST, then advance the translation-file tags
    # (a crash between them resumes from the md marker; stale tags are
    # recomputed from it on the next batch).
    with open(md_path, encoding="utf-8") as f:
      check_text = f.read()
    _, check_rest = _split_header_rest(check_text)
    check_marker = _parse_continue_marker(check_rest)
    if check_marker is None:
      # First batch: nothing done yet on disk.
      done_body_prev = ""
    else:
      done_body_prev = regex.split(
        r"<!--\s*TRANSLATION-MATCH-CONTINUE.*?-->", check_rest, maxsplit=1,
        flags=regex.DOTALL)[0]
    # Re-derive the just-mapped region from the fresh read and splice
    # the new Translation blocks in (never trust stale in-memory text).
    _, fresh_todo_parsed = _split_header_rest(check_text)
    if check_marker is not None:
      fresh_todo_parsed = regex.split(
        r"<!--\s*TRANSLATION-MATCH-CONTINUE.*?-->", fresh_todo_parsed,
        maxsplit=1, flags=regex.DOTALL)[1]
    fresh_entries = _mula_entries_with_spans(fresh_todo_parsed, valid_titles=valid_titles)
    fresh_skip = 0
    while (fresh_skip < len(fresh_entries) and fresh_entries[fresh_skip][4]):
      fresh_skip += 1
    fresh_texts = [s for _, _, _, s, _ in fresh_entries[fresh_skip:]]
    if fresh_texts[:len(batch_texts)] != batch_texts:
      raise RuntimeError(
        f"{md_path}: todo changed incompatibly before checkpoint.")
    splice_parts = []
    cursor = 0
    for (b_start, b_end, tag, _, _), tr, was_skipped in zip(
        fresh_entries[fresh_skip:fresh_skip + len(batch_texts)],
        translations, skipped_flags):
      splice_parts.append(fresh_todo_parsed[cursor:b_start])
      if was_skipped:
        # No counterpart: leave the mūlam bare, marked done via comment.
        splice_parts.append(TRANSLATION_SKIPPED_TAG + "\n\n" + tag)
      else:
        markers = [mk for mk in dict.fromkeys(
          regex.findall(r"\[\^[^\]]+\]", tr or ""))
          if mk in footnote_defs]
        notes = "\n".join(footnote_defs[mk] for mk in markers) or None
        splice_parts.append(
          translation_details(tr, notes, translation_title=translation_title, notes_title=notes_title) + "\n\n" + tag
        )
      cursor = b_end
    splice_parts.append(fresh_todo_parsed[cursor:])
    new_todo2 = "".join(splice_parts)
    new_done_core = cur_done_core + len(batch_texts)
    done_add, todo_new_raw = _split_leading_mapped(new_todo2, valid_titles=valid_titles)
    parts = [p for p in (done_body_prev.strip(), done_add.strip()) if p]
    done_combined = "\n\n".join(parts)
    todo_new = todo_new_raw.strip()
    if _has_unmapped_mula(todo_new, valid_titles=valid_titles):
      marker_txt = _continue_marker(
        new_done_core, total_core, next_en_new, m, total_paras, used_files)
      _atomic_write(md_path, cur_header + done_combined
                    + "\n\n" + marker_txt + "\n\n" + todo_new + "\n")
      for b in _update_pos_tags(files_data, used_paths, next_en_new):
        if b not in tagged:
          tagged.append(b)
    else:
      todo_tail = ("\n\n" + todo_new) if todo_new else ""
      scope = None
      if end_after is not None:
        scope = (f"translation stream scoped by end_after {end_after!r} "
                 f"to words [0,{m}) of {full_m}")
      appendix = _appendix_text(
        total_core, total_paras, used_files, done_combined + todo_tail,
        tagged, scope, unmatched=m - next_en_new,
        translation_title=translation_title, notes_title=notes_title)
      _atomic_write(md_path, cur_header + done_combined + todo_tail + "\n\n"
                    + appendix + "\n")
      for b in _update_pos_tags(files_data, used_paths, next_en_new):
        if b not in tagged:
          tagged.append(b)
      done_core, next_en = new_done_core, next_en_new
      finalized = True
      final_notes, final_empty = _count_translation_blocks(
        done_combined + todo_tail, translation_title, notes_title
      )
      final_skipped = (done_combined + todo_tail).count(
        TRANSLATION_SKIPPED_TAG)
      break

  if dry_run:
    return {"status": "done", "sentences": total_core,
            "paragraphs": total_paras, "notes": 0, "empty": 0,
            "files": used_files, "tagged": tagged}
  if finalized:
    return {"status": "done", "sentences": total_core,
            "paragraphs": total_paras, "notes": final_notes,
            "empty": final_empty, "skipped": final_skipped,
            "files": used_files, "tagged": tagged}
  return _finalize_appendix(md_path, total_core, total_paras, used_files,
                            tagged, translation_title=translation_title,
                            notes_title=notes_title)
