"""Hindi-vs-Sanskrit paragraph classifier for mixed-language texts.

Used e.g. by the divyaprabandha sa_hi splitter to group consecutive
same-language sentences into their own details blocks.
"""
from doc_curation import _core


def score_paragraph(text: str) -> tuple[int, int]:
  """Return (hindi_hits, sanskrit_hits) for a paragraph."""
  return _core.translation_score_paragraph(text)


def classify_paragraph(text: str) -> str:
  """Classify a paragraph as hindi / sanskrit / unknown."""
  return _core.translation_classify_paragraph(text)
