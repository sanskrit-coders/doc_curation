from pathlib import Path

from doc_curation.ebook import md_book
from doc_curation_projects.general_tasks.ebooks import filter_ekAgnikANDam_en


SAMPLE_MD = """---
title: test
---

<details open><summary><h2>०३ सरस्-वतेऽनु मन्यस्व</h2></summary>

स᳓रस्-वते᳓ ऽनु मन्यस्व।

</details>

<details><summary><h3>सर्वाष् टीकाः</h3></summary>
<details><summary>मूलम्</summary>

सर॑स्-वतेऽनु॑ मन्यस्व।
</details>

<details><summary>पद-पाठः (यान्त्रिकः - 1/3 व्यत्यस्त-स्वराः)</summary>

- स᳓रस्-व᳓ते → **स᳓रस्-वते** (पादादावामन्त्रितम् आद्युदात्तम्)
- अ᳓नु (*TS*-471)
- मन्यस्व (तिङन्तम्)
</details>

<details><summary>Griffith</summary>

May Sarasvati approve!
</details>

<details><summary>Geldner</summary>

German text
</details>

<details><summary>हरदत्तः</summary>

Sanskrit commentary
</details>
</details>
"""


def test_make_min_full_md_applies_md_filter(tmp_path: Path):
  src_md = tmp_path / "book.md"
  src_md.write_text(SAMPLE_MD, encoding="utf-8")

  md_book.make_min_full_md(
    md_path=str(src_md),
    source_dir=str(tmp_path),
    detail_pattern_to_remove=None,
    detail_pattern_to_extract=".*सर्वाष् .*",
    details_pattern_to_prefix=r".*",
    scripts=[],
    md_filter=filter_ekAgnikANDam_en,
  )

  min_txt = (tmp_path / "book_min.md").read_text(encoding="utf-8")
  assert "स᳓र॑स्-व॒ते᳓ ऽनु॑ मन्यस्व" in min_txt
  assert "स᳓र॒स्-व᳓ते॑ → **स᳓र॑स्-वते**" in min_txt
  assert "May Sarasvati approve!" in min_txt
  assert "अ᳓नु (*TS*-471)" not in min_txt
  assert "Sanskrit commentary" not in min_txt
  assert "German text" not in min_txt
  assert "सर॑स्-वतेऽनु॑ मन्यस्व" not in min_txt
