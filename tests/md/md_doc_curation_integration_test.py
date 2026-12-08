"""Integration tests verifying md_curation hooks that delegate to doc_curation."""

from md_curation.content_processor.details import common, maker
from md_curation.content_processor.ocr_helper import (
  audit_sanskrit_markdown_hygiene_dir,
  get_gemini_flash_mangled_sanskrit_files,
  scan_sanskrit_markdown_hygiene,
)


def test_generic_sanskrit_vipra_mUla_accents_and_nested_details():
  content = (
    "+++\n"
    "title = \"01\"\n"
    "+++\n\n"
    "<details><summary>पूर्वम्</summary>\n\n"
    "<details><summary>अन्तः</summary>\n\n"
    "रक्ष्यम्\n"
    "</details>\n"
    "</details>\n\n"
    "## 1.1\n\n"
    "आशा॑स्स॒मस्ताः॑ । स्वाहाा॑ ॥\n\n"
    "---\n\n"
    "नमो भगवते ॥\n"
  )
  out = maker.generic_sanskrit_vipra_mUla(
    content,
    split_sentences=False,
    to_us_accents=True,
    unaccented_vishvaasa_title="विश्वास-प्रस्तुतिः (स्वराः पूर्याः)",
    vishvaasa_preprocessor=lambda s: s.replace("ाा", "ा"),
  )
  assert out.startswith("+++\ntitle = \"01\"\n+++\n\n")
  assert "<details><summary>अन्तः</summary>\n\nरक्ष्यम्\n</details>" in out
  assert "\n---\n\n<details open><summary>विश्वास-प्रस्तुतिः (स्वराः पूर्याः)</summary>\n\nनमो भगवते ॥\n</details>" in out
  assert out.count("<summary>मूलम्</summary>") == 2
  assert "स्वाहाा॑ ॥" in out
  parsed = common.parse_top_level_details(out)
  vipra_1 = [b for _, _, t, b in parsed if t == "विश्वास-प्रस्तुतिः"][0]
  assert "।" in vipra_1 and "॥" in vipra_1
  assert "ाा" not in vipra_1
  assert "᳓" in vipra_1 or "᳙" in vipra_1


def test_get_gemini_flash_mangled_sanskrit_files_filters_and_returns_paths(tmp_path):
  matching = tmp_path / "matching.md"
  matching.write_text(
    "धर्म " + " ".join(f"पूर्व-पश्चिम{i}" for i in range(20))
    + " " + " ".join(f"[[ref{i}|text]]" for i in range(5)),
    encoding="utf-8",
  )
  too_few_links = tmp_path / "too-few-links.md"
  too_few_links.write_text(
    "धर्म " + " ".join(f"पूर्व-पश्चिम{i}" for i in range(20))
    + " [[one|link]]",
    encoding="utf-8",
  )
  hindi = tmp_path / "hindi.md"
  hindi.write_text(
    "यह है और वह में नहीं क्या तुम लोग अपनी हैं थी थे होगा"
    + " " + " ".join(f"पूर्व-पश्चिम{i}" for i in range(20))
    + " " + " ".join(f"[[ref{i}|text]]" for i in range(5)),
    encoding="utf-8",
  )

  assert get_gemini_flash_mangled_sanskrit_files(tmp_path) == [str(matching)]


def test_scan_sanskrit_markdown_hygiene_and_dir(tmp_path):
  clean_md = tmp_path / "clean.md"
  clean_md.write_text(
    '+++\ntitle = "श्रीवेङ्कटेशभट्टविरचितबौधायनीयप्रयोगरत्नमाला"\n+++\n\n'
    '<details><summary>मूलम्</summary>\n'
    + "क" * 42
    + "\nಕन्नड\n</details>\n\n"
    '<div class="js_include" url="/x">\n'
    + "ख" * 42
    + "\n</div>\n\n"
    "धर्मार्थ-कामाः सफलाः।\n",
    encoding="utf-8",
  )
  dirty_md = tmp_path / "dirty.md"
  dirty_md.write_text(
    "+++\ntitle = \"Dirty\"\n+++\n\n"
    "Line five clean.\n"
    "Line six has ಕन्नड bleed.\n"
    "Line seven has [[??]] doubt and "
    + ("अ" * 40)
    + ".\n",
    encoding="utf-8",
  )

  clean_rep = scan_sanskrit_markdown_hygiene(clean_md.read_text(encoding="utf-8"))
  assert clean_rep["ok"] is True

  dir_rep = audit_sanskrit_markdown_hygiene_dir(tmp_path)
  assert dir_rep["clean.md"]["ok"] is True
  d_bad = dir_rep["dirty.md"]
  assert d_bad["ok"] is False
  assert d_bad["non_dev_indic"][0]["line"] == 6
  assert d_bad["uncertain_markers"][0]["line"] == 7
  assert d_bad["long_tokens"][0]["line"] == 7
