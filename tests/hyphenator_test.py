import os
import re
import tomllib

import pytest

from doc_curation.sanskrit.hyphenator import DATA_DIR, hyphene, is_neural_hyphenator_available

pytestmark = pytest.mark.skipif(
    not is_neural_hyphenator_available(),
    reason="Distilled local ONNX hyphenator model not yet present in doc_curation/data/models/sanskrit-hyphenator-slp1.")

_DATA_PATH = os.path.join(DATA_DIR, "hyphenations.toml")
with open(_DATA_PATH, "rb") as f:
  _HYPHENATIONS = tomllib.load(f)


def _segments(text):
  return [p for p in re.split(r"[ \-\u2013\u2014]+", text) if p]


def _cases(section):
  return _HYPHENATIONS[section]["cases"]


@pytest.mark.parametrize("case", _cases("non_separable_mergers"),
                         ids=lambda c: c["input"])
def test_non_separable_mergers(case):
  # dIrgha / guNa / vRddhi mergers must never be split (absolute veto).
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("yan_sandhi"),
                         ids=lambda c: c["input"])
def test_yan_sandhi(case):
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("visarga_sandhi"),
                         ids=lambda c: c["input"])
def test_visarga_sandhi(case):
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("avagraha"),
                         ids=lambda c: c["input"])
def test_avagraha(case):
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("final_m_sandhi"),
                         ids=lambda c: c["input"])
def test_final_m_sandhi(case):
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("consonant_assimilation"),
                         ids=lambda c: c["input"])
def test_consonant_assimilation(case):
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("samasa_and_inflected_words"),
                         ids=lambda c: c["input"])
def test_samasa_and_inflected_words(case):
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("bad_split_regressions"),
                         ids=lambda c: c["input"])
def test_bad_split_regressions(case):
  assert hyphene(case["input"]) == case["expected"]


@pytest.mark.parametrize("case", _cases("reference_sentences"),
                         ids=lambda c: c["name"])
def test_reference_sentences(case):
  if case.get("mode") == "exact":
    assert hyphene(case["text"]) == case["expected"]
  else:
    assert _segments(hyphene(case["text"])) == _segments(case["expected"])


@pytest.mark.parametrize("text", _HYPHENATIONS["idempotence"]["texts"])
def test_idempotent(text):
  assert hyphene(text) == text


def test_preserves_correction_old_side():
  inp = "इति [[बृहद्बृह्मसंहितायां|बृहद्ब्रह्मसंहितायां]] कथितम्।"
  out = hyphene(inp)
  assert "[[बृहद्बृह्मसंहितायां|" in out
  assert out.endswith("कथितम्।")


def test_hyphene_protects_markdown_structure_and_containers():
  src = (
    '+++\ntitle = "महाभारतम्"\n+++\n\n'
    '<div class="js_include" url="/foo">\nधर्मक्षेत्रे कुरुक्षेत्रे\n</div>\n\n'
    '<details><summary>मूलम्</summary>\nजगत्कारणम्\n</details>\n\n'
    '## महोत्सवः\n\n'
    'धर्मार्थकामाः[^1] [[दोदान|गोदान]] [लिङ्क्](url)\n\n'
    '[^1]: टिप्पणी फलमश्नुते\n\n'
    '```\nफलमश्नुते\n```\n'
  )
  out = hyphene(src)
  assert 'title = "महाभारतम्"' in out
  assert '<div class="js_include" url="/foo">\nधर्मक्षेत्रे कुरुक्षेत्रे\n</div>' in out
  assert '<details><summary>मूलम्</summary>\nजगत्कारणम्\n</details>' in out
  assert '## महोत्सवः' in out
  assert '[लिङ्क्](url)' in out
  assert '[^1]: टिप्पणी फलम् अश्नुते' in out
  assert '```\nफलमश्नुते\n```' in out
  assert 'धर्मार्थ-कामाः[^1]' in out


@pytest.mark.parametrize(
  "inp,forbidden",
  [
    ("भ्रमरूपत्वात्", "भ्रम् अरूप"),
    ("नियमसिद्धिः", "नियम् असिद्धि"),
    ("भक्तिरसत्ववादः", "भक्तिर् असत्व"),
    ("इति श्रीमद्यदुपतितनयश्रीपीताम्बरविरचितो भक्तिरसत्ववादः सम्पूर्णः", "भक्तिर् असत्व"),
    ("शुक्तिरजतभ्रमस्थले परिणामवादः", "शुक्तिर् अजत"),
    ("शुक्तिरजतभ्रमस्थले परिणामवादः", "भ्रम् अस्थले"),
    ("अविकृतपरिणामवादः प्रकृतिपरिणामवादो जगत्तादात्म्यवाचकत्वं दोषतादवस्थ्यात्", "परिणाम् अवाद"),
    ("अविकृतपरिणामवादः प्रकृतिपरिणामवादो जगत्तादात्म्यवाचकत्वं दोषतादवस्थ्यात्", "ताद् आत्म्य"),
    ("अविकृतपरिणामवादः प्रकृतिपरिणामवादो जगत्तादात्म्यवाचकत्वं दोषतादवस्थ्यात्", "ताद् अवस्थ्य"),
    ("परस्परसहावस्थानं", "परस्-पर"),
    ("गौरवम्", "गौर् अवम्"),
    ("एतं विज्ञानमयमात्मानम्", "विज्ञानम् अयम्"),
    ("आनन्दमयम्", "आनन्दम् अयम्"),
    ("वस्तुजातं", "वस् तुजातं"),
    ("वस्तुविशेषस्य", "वस् तुविशेषस्य"),
    ("परमपुरुषाराधनम्", "परम् अपुरुष"),
    ("नियमदर्शनाच्च", "नियम् अदर्शना"),
    ("उपक्रमस्थगङ्गापदम्", "उपक्रम स्थ-"),
  ],
)
def test_no_slp1_compound_stem_false_splits(inp, forbidden):
  out = hyphene(inp)
  assert forbidden not in out, f"Unexpected false split {forbidden!r} in {out!r}"

