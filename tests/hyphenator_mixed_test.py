"""Tests for selective Sanskrit-span hyphenation in mixed-language Markdown."""
import pytest

from doc_curation.llm.proofreader.guards import canonical_sandhi_skeleton
from doc_curation.sanskrit.hyphenator import (
  hyphenate_mixed_markdown,
  hyphenate_sanskrit_span,
  is_neural_hyphenator_available,
  is_sanskrit_span,
)


def test_is_sanskrit_span_distinguishes_hindi_english_and_sanskrit():
  assert is_sanskrit_span("विधूय मातृजं कायं ब्राह्मण्यं प्राप्तवान् विभुः")
  assert is_sanskrit_span("मन्त्रपूतेन जलेनाभिषिच्य ऋषिपुत्रीं कृत्वा")
  assert is_sanskrit_span("धर्मशास्त्रविरोधेन")
  assert not is_sanskrit_span("यह श्लोक वायुपुराण में नहीं मिलता है।")
  assert not is_sanskrit_span("Kakshivan attains Brahminhood through tapas.")
  assert not is_sanskrit_span("महाभारत")
  assert not is_sanskrit_span("अविश्वसनीयता")
  assert not is_sanskrit_span("भारतीय संस्कृति")
  assert not is_sanskrit_span("प्रमुख व्यक्ति")


def test_hyphenate_sanskrit_span_preserves_markers_and_skeleton():
  src = "ब्राह्मण्यं प्राप्तवान्[[P12]] धर्मार्थकामानां[^5]"
  out = hyphenate_sanskrit_span(src, hyphenate_fn=lambda s: s.replace("धर्मार्थकामानां", "धर्म-अर्थ-कामानां").replace("ब्राह्मण्यं प्राप्तवान्", "ब्राह्मण्यं प्राप्तवान्"))
  assert "[[P12]]" in out
  assert "[^5]" in out
  # Merger veto rejoins धर्म-अर्थ -> धर्मार्थ even if custom fn tried to split it.
  assert "धर्मार्थ" in out
  assert canonical_sandhi_skeleton(out) == canonical_sandhi_skeleton(src)


def test_hyphenate_sanskrit_span_reverts_on_sandhi_mutation():
  src = "इत्येवम् उक्तम्"
  out = hyphenate_sanskrit_span(src, hyphenate_fn=lambda _: "इत्येवं कथितम्")
  assert out == src


def test_hyphenate_mixed_markdown_preserves_hindi_and_structure():
  md = """+++
title = "परीक्षा"
proofreader = [ "Gemini 4 Hydrogen",]
+++
<details><summary>Gemini 4 Hydrogen - Summary</summary>

Summary text mentioning "ब्राह्मणकन्यायां" should stay untouched.
</details>

[[P1]]

## भाग १ - ब्राह्मणकन्यायां विषय

यह हिंदी वाक्य है जिसमें "महाभारत में नहीं मिलता" और "ब्राह्मणकन्यायां" तथा "तेनैव शुककन्यायां कृत्व्यां" उद्धृत हैं।  
इस हिंदी वाक्य में "मूल ने कहा कि 'फलमश्नुते' प्रसिद्ध है" भी आता है।

> विधूय मातृजं कायं  
> धर्मार्थप्राप्तिर् उच्यते ॥

> यह हिंदी उद्धरण है जो बदला नहीं जाना चाहिए।

```markdown
"फलमश्नुते" inside code fence
```
"""
  diffs: list[tuple[str, str]] = []
  out = hyphenate_mixed_markdown(
    md,
    hyphenate_fn=lambda s: (
      s.replace("ब्राह्मणकन्यायां", "ब्राह्मण-कन्यायां")
      .replace("शुककन्यायां", "शुक-कन्यायां")
      .replace("फलमश्नुते", "फलम् अश्नुते")
      .replace("विधूय मातृजं कायं", "विधूय मातृ-जं कायं")
      .replace("धर्मार्थप्राप्तिर्", "धर्मार्थ-प्राप्तिर्")
    ),
    record_diffs=diffs,
  )
  assert 'title = "परीक्षा"' in out
  assert '<details><summary>Gemini 4 Hydrogen - Summary</summary>\n\nSummary text mentioning "ब्राह्मणकन्यायां" should stay untouched.\n</details>' in out
  assert "## भाग १ - ब्राह्मणकन्यायां विषय" in out
  assert '"महाभारत में नहीं मिलता"' in out
  assert '"ब्राह्मण-कन्यायां"' in out
  assert '"तेनैव शुक-कन्यायां कृत्व्यां"' in out
  assert "मूल ने कहा कि 'फलम् अश्नुते' प्रसिद्ध है" in out
  assert "> विधूय मातृ-जं कायं  \n> धर्मार्थ-प्राप्तिर् उच्यते ॥" in out
  assert "> यह हिंदी उद्धरण है जो बदला नहीं जाना चाहिए।" in out
  assert '"फलमश्नुते" inside code fence' in out
  assert len(diffs) == 5
  assert canonical_sandhi_skeleton(out) == canonical_sandhi_skeleton(md)


@pytest.mark.skipif(
  not is_neural_hyphenator_available(),
  reason="Distilled local ONNX hyphenator model not present.",
)
def test_hyphenate_mixed_markdown_with_local_neural_model():
  md = 'हिंदी वाक्य में "ब्राह्मणकन्यायां" और "पारशवचण्डालौ" उद्धृत हैं, पर "यह नहीं होगा" ज्यों का त्यों रहे।'
  out = hyphenate_mixed_markdown(md)
  assert '"ब्राह्मण-कन्यायां"' in out
  assert '"पारशव-चण्डालौ"' in out
  assert '"यह नहीं होगा"' in out
  assert canonical_sandhi_skeleton(out) == canonical_sandhi_skeleton(md)
