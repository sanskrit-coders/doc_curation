"""Sanskrit seeker helpers.

Core logic is implemented in the Rust extension (`doc_curation._core`); this
module is a thin Python shell preserving the public API.
"""
from doc_curation._core import (  # noqa: F401
  is_sanskrit_nagari as _is_sanskrit_nagari,
  split_to_sentences as _split_to_sentences,
  _approx_syllables as _approx_syllables,
  _is_verse_block as _is_verse_block,
)


def is_sanskrit_nagari(text, non_skt_threshold=10):
  """Return whether text is Devanagari with few Hindi or Tamil markers.

  Distinct Hindi vocabulary matches, Tamil-script tokens, and Devanagari
  tokens with Tamil-specific letters are counted once each. Text without
  Devanagari is not Sanskrit in Nagari.
  """
  if non_skt_threshold < 0:
    raise ValueError("non_skt_threshold must be non-negative")
  return _is_sanskrit_nagari(text, non_skt_threshold)


def split_to_sentences(text, respect_verse_blocks=True):
  """Split Sanskrit prose (e.g. bhāṣya) into sentences.

  - Splits on ``।``, ``॥`` (with optional verse numbers like ``॥ १३ ॥``),
    ``?``, ``!`` and ``;`` occurring *outside* protected spans.
  - Does NOT split inside round/square brackets ``(...)``/``[...]``
    (reference numbers like ``(तै. उ. २। ५। १)`` contain ``।``),
    nor inside short quotations ``‘...’``/``'...'``/``“...”``/``"..."``.
  - Does NOT split unquoted verse blocks (e.g. Gītā śloka on two
    lines ending in ``॥``): detected via ``॥``, svara-count equality
    and ``chandas`` meter identification when available.
  - Closing markdown emphasis markers (``**`` / ``__``) sitting right
    after a terminator stay glued to the sentence they close.
  - A short bracketed citation opening a sentence (e.g.
    ``(छां.३.१२.१)``) is appended to the previous sentence.
  - Returns list of stripped non-empty sentences, preserving original
    characters. Trailing fragment without terminator is returned as-is.

  :param text: Sanskrit text (possibly multi-paragraph).
  :return: list of sentences.
  """
  return _split_to_sentences(text, respect_verse_blocks)
