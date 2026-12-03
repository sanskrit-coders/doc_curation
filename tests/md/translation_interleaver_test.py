from doc_curation.md.content_processor.commentary.translation_interleaver import (
  align_monotonic,
  devanagari_consonant_ngrams,
  english_content_tokens,
  extract_sarva_tika_clusters,
  insert_translations_into_sarva_tika,
  parse_sanskrit_hindi_chunks,
  strip_named_details_from_sarva_tika,
  verify_interleaved_translations,
)


SAMPLE_DOC = """+++
title = "०१ उदाहरणम्"
+++

<details open><summary>विश्वास-प्रस्तुतिः</summary>

अथातो ब्रह्म-जिज्ञासा ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>Thibaut</summary>

Then therefore the enquiry into Brahman.
</details>

<details><summary>मूलम्</summary>

अथातो ब्रह्मजिज्ञासा ॥
</details>

<details><summary>श्रुत-प्रकाशिका</summary>

अथ-शब्द आनन्तर्ये भवति ।
</details>
</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

जन्माद्य् अस्य यतः ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>Thibaut</summary>

From which the origin, subsistence, and dissolution of this world proceed.
</details>

<details><summary>मूलम्</summary>

जन्माद्यस्य यतः ॥
</details>
</details>
"""


def test_parse_sanskrit_hindi_chunks_strips_pages_and_pairs_anchors():
  src = """+++
title = "१"
+++
( ३८७ )
अथातो ब्रह्मजिज्ञासा ॥
अब इसके बाद ब्रह्म की जिज्ञासा करनी चाहिए।
( ३८८ )
जन्माद्यस्य यतः ॥
जिससे इस जगत् की उत्पत्ति, स्थिति और प्रलय होता है।
"""
  chunks = parse_sanskrit_hindi_chunks(src)
  assert len(chunks) == 2
  assert "ब्रह्मजिज्ञासा" in chunks[0]["sanskrit_anchor"]
  assert "ब्रह्म की जिज्ञासा" in chunks[0]["hindi"]
  assert "३८७" not in chunks[0]["hindi"]
  assert "जन्माद्यस्य" in chunks[1]["sanskrit_anchor"]
  assert "उत्पत्ति" in chunks[1]["hindi"]


def test_align_monotonic_matches_english_and_sanskrit_clusters():
  clusters = extract_sarva_tika_clusters(SAMPLE_DOC)
  assert len(clusters) == 2

  en_items = [
    english_content_tokens("Therefore the enquiry into Brahman is begun."),
    english_content_tokens("That from which origin and dissolution of the world proceed."),
  ]
  en_targets = [english_content_tokens(c.en_ref) for c in clusters]
  assert align_monotonic(en_items, en_targets) == [0, 1]

  hi_anchors = [
    devanagari_consonant_ngrams("अथातो ब्रह्मजिज्ञासा"),
    devanagari_consonant_ngrams("जन्माद्यस्य यतः"),
  ]
  mula_targets = [devanagari_consonant_ngrams(c.mula) for c in clusters]
  assert align_monotonic(hi_anchors, mula_targets) == [0, 1]


def test_insert_and_strip_roundtrip_is_byte_exact():
  additions = {
    0: [
      ("Ranga-Varadau", "Then, therefore, the enquiry into the Brahman."),
      ("ललित-कृष्णः", "अब इसके बाद ब्रह्म की जिज्ञासा करनी चाहिए।"),
    ],
    1: [
      ("Ranga-Varadau", "That from which proceed the creation, preservation, and destruction of this world."),
      ("ललित-कृष्णः", "जिससे इस जगत् की उत्पत्ति, स्थिति और प्रलय होता है।"),
    ],
  }
  enriched = insert_translations_into_sarva_tika(SAMPLE_DOC, additions)
  assert "<summary>Ranga-Varadau</summary>" in enriched
  assert "<summary>ललित-कृष्णः</summary>" in enriched
  assert "\n\n</details>" not in enriched

  stripped = strip_named_details_from_sarva_tika(enriched, ["Ranga-Varadau", "ललित-कृष्णः"])
  assert stripped == SAMPLE_DOC

  errs, warns, metrics = verify_interleaved_translations(
    enriched,
    new_titles=("Ranga-Varadau", "ललित-कृष्णः"),
    expected_en_source="Then therefore the enquiry into the Brahman. That from which proceed the creation preservation and destruction of this world.",
    en_title="Ranga-Varadau",
    expected_dev_source="अब इसके बाद ब्रह्म की जिज्ञासा करनी चाहिए। जिससे इस जगत् की उत्पत्ति, स्थिति और प्रलय होता है।",
    dev_title="ललित-कृष्णः",
  )
  assert errs == []
  assert warns == []
  assert metrics["en_word_recall"] == 1.0
  assert metrics["dev_word_recall"] == 1.0


def test_verify_flags_misplaced_translation_before_commentary():
  bad = """<details><summary>सर्वाष् टीकाः</summary>

<details><summary>Ranga-Varadau</summary>

English translation before commentary.
</details>

<details><summary>श्रुत-प्रकाशिका</summary>

अथ-शब्द आनन्तर्ये भवति ।
</details>
</details>
"""
  errs, _, _ = verify_interleaved_translations(bad, new_titles=("Ranga-Varadau",))
  assert any("appears before existing commentary" in e for e in errs)
