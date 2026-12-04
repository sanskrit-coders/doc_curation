"""Tests for parallel fine sense-unit re-splitting of multi-layer <details> clusters."""

from doc_curation.llm.proofreader.cluster_splitter import (
  resplit_clusters_content,
  resplit_file_finely,
  split_mula_fine,
)
from doc_curation.md.content_processor.details import common as details_common


def test_split_mula_fine_splits_multi_verse_and_preserves_page_markers():
  sa = (
    "> उपायत्वम् उपेयत्वम् इव व्यासज्य-वृत्तिकम् ।\n"
    "> ययोर् आहुर् महात्मानौ तौ दम्पती समाश्रये ॥ १ ॥\n\n"
    "[[P001]]\n\n"
    "> वेदान्त-द्वय-सारार्थो विदितो यत्-प्रसादतः ।\n"
    "> परकाल-गुरोस् तस्य पाद-पद्मम् अहं श्रये ॥ २ ॥"
  )
  parts = split_mula_fine(sa)
  assert len(parts) == 2
  assert "॥ १ ॥" in parts[0]
  assert "[[P001]]" in parts[0] or "[[P001]]" in parts[1]
  assert "॥ २ ॥" in parts[1]


def test_resplit_clusters_parallel_translation_and_numbered_commentary():
  md = """\
<details open><summary>विश्वास-प्रस्तुतिः</summary>

### मङ्गलम्

> उपायत्वम् उपेयत्वम् इव व्यासज्य-वृत्तिकम् ।
> ययोर् आहुर् महात्मानौ तौ दम्पती समाश्रये ॥ १ ॥

> वेदान्त-द्वय-सारार्थो विदितो यत्-प्रसादतः ।
> परकाल-गुरोस् तस्य पाद-पद्मम् अहं श्रये ॥ २ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>GPT-6.2 Sol</summary>

1. I take refuge in that divine couple whose being the means, like being the goal, subsists jointly in both.

2. I seek refuge at the lotus feet of that Parakāla teacher by whose grace the essence of both Vedāntas is known.
</details>

<details><summary>मूलम्</summary>

### मङ्गलम्

> उपायत्वम् उपेयत्वम् इव व्यासज्य-वृत्तिकम् ।
> ययोर् आहुर् महात्मानौ तौ दम्पती समाश्रये ॥ १ ॥

> वेदान्त-द्वय-सारार्थो विदितो यत्-प्रसादतः ।
> परकाल-गुरोस् तस्य पाद-पद्मम् अहं श्रये ॥ २ ॥
</details>

<details><summary>लक्ष्मी-कटाक्षम्</summary>

1. முதல் சுலோக உரை.

2. இரண்டாம் சுலோக உரை.
</details>
</details>
"""
  updated, stats = resplit_clusters_content(md, min_block_chars=50)
  assert stats == {"orig_clusters": 1, "new_clusters": 2, "split_clusters": 1}
  assert updated.count("<details") == updated.count("</details>")
  assert updated.startswith("### मङ्गलम्\n")

  sarvas = details_common.parse_details(updated, title_pattern=r"^सर्वाष् टीकाः$", recursive=False)
  assert len(sarvas) == 2

  inner0 = details_common.parse_details(sarvas[0].body, recursive=False)
  inner1 = details_common.parse_details(sarvas[1].body, recursive=False)
  assert [b.title for b in inner0] == ["GPT-6.2 Sol", "मूलम्", "लक्ष्मी-कटाक्षम्"]
  assert [b.title for b in inner1] == ["GPT-6.2 Sol", "मूलम्", "लक्ष्मी-कटाक्षम्"]
  assert "divine couple" in inner0[0].body
  assert "Parakāla teacher" in inner1[0].body
  assert "முதல் சுலோக உரை" in inner0[2].body
  assert "இரண்டாம் சுலோக உரை" in inner1[2].body


def test_resplit_preserves_custom_vp_edits_when_counts_diverge(tmp_path):
  md = """\
<details open><summary>विश्वास-प्रस्तुतिः</summary>

अत्र विशेष-टिप्पणी सहिता प्रस्तुतिः ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>GPT 6 Sol.</summary>

First sentence. Second sentence.
</details>

<details><summary>मूलम्</summary>

अत्र प्रथमं वाक्यम् इदम् अस्ति यत् सर्वैः प्रामाणिकैर् अङ्गीक्रियते ॥ १ ॥
द्वितीयं वाक्यम् अपि तथैव बहु-विस्तरेण प्रतिपाद्यते शास्त्रेषु ॥ २ ॥
</details>
</details>
"""
  p = tmp_path / "sample.md"
  p.write_text(md, encoding="utf-8")
  stats = resplit_file_finely(p, min_block_chars=50, dry_run=False)
  # Custom VP differs in skeleton and count from मूलम्, so cluster must be left intact
  assert stats["split_clusters"] == 0
  assert p.read_text(encoding="utf-8") == md
