from doc_curation.md.content_processor.ocr_helper import (
  LLM_PROOFREADING_STATE_SUMMARY,
  audit_proofread_dir,
  complete_llm_proofreading,
  get_llm_proofreading_state,
  get_gemini_flash_mangled_sanskrit_files,
  remove_llm_proofreading_state,
  set_llm_proofreading_state,
  validate_proofread_markdown,
)
from doc_curation.md.file import MdFile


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


def test_validate_proofread_markdown_clean_and_flags():
  doc = (
    "[[P10]] Intro text with [[Prefect*|Perfect]] flag and note.[^10_1]\n\n"
    "[^10_1]: Note citing MBh XII. 142. 364.\\*\n\n"
    "[[P11]] Second *italic* paragraph with [[??]] doubt."
  )
  report = validate_proofread_markdown(doc, expected_pages=[10, 11])
  assert report["ok"] is True
  assert report["missing_pages"] == []
  assert report["duplicate_pages"] == []
  assert report["out_of_order_pages"] == []
  assert report["fn_refs"] == 1
  assert report["fn_defs"] == 1
  assert report["flags"] == ["[[Prefect*|Perfect]]", "[[??]]"]


def test_validate_proofread_markdown_ignores_old_asterisk_but_flags_new():
  doc = (
    "[[P10]] [[*ocr garbage|clean text]] and [[Foo*]|Bar]] with[^*] stay valid.\n\n"
    "[^*]: Asterisk footnote text.\n\n"
    "***\n\n"
    "[[P11]] [[*ocr|*unbalanced]] still flags NEW.\n\n"
    "[[P12]] [[foo|*italic*]] stays valid.\n\n"
    "[[P13]] Named asterisk footnotes[^*a] and[^*c] stay valid.\n\n"
    "[^*a]: First named asterisk footnote.\n\n"
    "[^*c]: Second named asterisk footnote."
  )
  report = validate_proofread_markdown(doc, expected_pages=[10, 11, 12, 13])
  assert report["ok"] is False
  assert report["odd_asterisk_paragraphs"] == [4]


def test_validate_proofread_markdown_detects_all_issue_types():
  bad = (
    "[[P12]] Text[[P12]]: with ([[P13]] and says[^12_1]: and [[CONT_HYPH]] <br> and *unclosed\n\n"
    "[[P11]] Out of order and orphan[^12_2].\n\n"
    "[^12_1]: 1. Duplicated prefix\n\n"
    "[^12_9]: Never referenced\n\n"
    "<details><summary>मूलम्</summary>\ntext\n</details>"
  )
  report = validate_proofread_markdown(bad, expected_pages=[10, 11, 12, 13], ignore_html_tags=("details", "summary"))
  assert report["ok"] is False
  assert report["missing_pages"] == ["10"]
  assert report["duplicate_pages"] == ["12"]
  assert report["out_of_order_pages"] == [11]
  assert report["unspaced_page_markers"] == ["Text[[P12]]:", "([[P13]]"]
  assert report["leftover_tags"] == ["[[CONT_HYPH]]"]
  assert report["missing_defs"] == ["12_2"]
  assert report["orphan_defs"] == ["12_1", "12_9"]
  assert report["duplicate_fn_prefixes"] == ["1"]
  assert report["html_tags"] == ["<br>"]
  assert report["odd_asterisk_paragraphs"] == [1]


def test_validate_proofread_markdown_check_headings_opt_in():
  bad_headings = (
    "## Jump\n\n"
    "[[P10]] First paragraph.\n\n"
    "#### Skipped H3\n\n"
    "Valid paragraph.\n"
  )
  default_report = validate_proofread_markdown(bad_headings, expected_pages=[10])
  assert default_report["ok"] is True
  assert "heading_issues" not in default_report

  strict_report = validate_proofread_markdown(bad_headings, expected_pages=[10], check_headings=True)
  assert strict_report["ok"] is False
  assert any("LEVEL_JUMP" in issue for issue in strict_report["heading_issues"])

  clean_headings = (
    "## Top Section\n\n"
    "[[P10]] First paragraph.\n\n"
    "### Subsection\n\n"
    "Valid paragraph.\n"
  )
  clean_report = validate_proofread_markdown(clean_headings, expected_pages=[10], check_headings=True)
  assert clean_report["ok"] is True
  assert clean_report["heading_issues"] == []


def test_validate_proofread_markdown_roman_duplicate_defs_and_brackets():
  roman_doc = (
    "[[Pi]] Preface start.\n\n"
    "[[Piv]] Continued preface with [[|inserted]] and [[noise|]] and [[??]]."
  )
  roman_report = validate_proofread_markdown(roman_doc, expected_pages=["i", "iv"])
  assert roman_report["ok"] is True
  assert roman_report["found_pages"] == ["i", "iv"]
  assert roman_report["illegible_spans"] == ["[[??]]"]

  bad_roman = "[[Piv]] Page four.\n\n[[Piii]] Out of order."
  bad_roman_report = validate_proofread_markdown(bad_roman)
  assert bad_roman_report["ok"] is False
  assert bad_roman_report["out_of_order_pages"] == ["iii"]

  bad_doc = (
    "[[P10]]Text with [[same|same]] and [[|]] and [[a|b[^10_1]]] "
    "and [[outer [[inner|y]]|z]] and [[unclosed.\n\n"
    "[^10_1]: First def.\n\n"
    "[^10_1]: Duplicate def."
  )
  bad_report = validate_proofread_markdown(bad_doc)
  assert bad_report["ok"] is False
  assert bad_report["unspaced_page_markers"] == ["[[P10]]Text"]
  assert bad_report["duplicate_defs"] == ["10_1"]
  assert bad_report["self_identical_corrections"] == ["[[same|same]]"]
  assert bad_report["both_empty_corrections"] == ["[[|]]"]
  assert bad_report["nested_marker_corrections"] == ["[[a|b[^10_1]]]", "[[outer [[inner|y]]|z]]"]
  assert len(bad_report["unclosed_brackets"]) == 1

  ignored_spacing = validate_proofread_markdown("[[P10]]Text.", ignore_unspaced_page_markers=True)
  assert ignored_spacing["ok"] is True
  assert ignored_spacing["unspaced_page_markers"] == ["[[P10]]Text."]


def test_llm_proofreading_state_and_proofreader_metadata_lifecycle(tmp_path):
  toml_path = tmp_path / "chapter.md"
  MdFile(file_path=str(toml_path), frontmatter_type=MdFile.TOML).dump_to_file(
    metadata={"title": "Chapter 18", "proofreader": "Existing Model"},
    content="[[P641]] Body text.\n",
    dry_run=False,
  )

  set_llm_proofreading_state(toml_path, "- Status: in progress (`[[P641]]` done)", dry_run=False)
  assert LLM_PROOFREADING_STATE_SUMMARY in toml_path.read_text(encoding="utf-8")
  assert get_llm_proofreading_state(toml_path) == "- Status: in progress (`[[P641]]` done)"

  # Active LLM proofreading state block must not trigger raw-HTML or bracket false positives.
  _, raw_content = MdFile(file_path=str(toml_path)).read()
  report = validate_proofread_markdown(raw_content, expected_pages=[641])
  assert report["ok"] is True
  assert report["has_llm_proofreading_state"] is True
  assert report["duplicate_pages"] == []

  # Updating state replaces in place without removing body.
  set_llm_proofreading_state(toml_path, "- Status: p. 650 next", dry_run=False)
  assert get_llm_proofreading_state(toml_path) == "- Status: p. 650 next"
  assert toml_path.read_text(encoding="utf-8").count(LLM_PROOFREADING_STATE_SUMMARY) == 1

  # Completion removes state and deduplicates scalar/list proofreader metadata.
  complete_llm_proofreading(toml_path, "Gemini 4 Hydrogen", dry_run=False)
  complete_llm_proofreading(toml_path, "Gemini 4 Hydrogen", dry_run=False)
  assert get_llm_proofreading_state(toml_path) is None
  meta, body = MdFile(file_path=str(toml_path)).read()
  assert meta["proofreader"] == ["Existing Model", "Gemini 4 Hydrogen"]
  assert body.strip() == "[[P641]] Body text."
  assert remove_llm_proofreading_state(toml_path, dry_run=False) is False

  # YAML frontmatter file should work equally cleanly.
  yaml_path = tmp_path / "yaml_doc.md"
  MdFile(file_path=str(yaml_path), frontmatter_type=MdFile.YAML).dump_to_file(
    metadata={"title": "Yaml Doc"},
    content="[[Pi]] Frontmatter.",
    dry_run=False,
  )
  set_llm_proofreading_state(yaml_path, "- Step 1", dry_run=False)
  complete_llm_proofreading(yaml_path, "Claude Sonnet 4", dry_run=False)
  ymeta, _ = MdFile(file_path=str(yaml_path)).read()
  assert ymeta["proofreader"] == ["Claude Sonnet 4"]


def test_audit_proofread_dir_skips_local_and_tracks_state(tmp_path):
  (tmp_path / "_index.md").write_text("+++\ntitle = \"Vol\"\n+++\n", encoding="utf-8")
  (tmp_path / "local").mkdir()
  (tmp_path / "local" / "notes.md").write_text("<bad>", encoding="utf-8")

  clean = tmp_path / "01_clean.md"
  MdFile(file_path=str(clean), frontmatter_type=MdFile.TOML).dump_to_file(
    metadata={"title": "01", "proofreader": ["Model A"]},
    content="<details><summary>LLM proofreading state</summary>\n\n- Resume at [[P2]]\n\n</details>\n\n[[P1]] Clean.",
    dry_run=False,
  )
  bad = tmp_path / "02_bad.md"
  MdFile(file_path=str(bad), frontmatter_type=MdFile.TOML).dump_to_file(
    metadata={"title": "02"},
    content="[[P2]] Unclosed [[oops",
    dry_run=False,
  )

  audit = audit_proofread_dir(tmp_path)
  assert sorted(audit.keys()) == ["01_clean.md", "02_bad.md"]
  assert audit["01_clean.md"]["ok"] is True
  assert audit["01_clean.md"]["has_llm_proofreading_state"] is True
  assert audit["01_clean.md"]["proofreaders"] == ["Model A"]
  assert audit["02_bad.md"]["ok"] is False
  assert len(audit["02_bad.md"]["unclosed_brackets"]) == 1

  with_index = audit_proofread_dir(tmp_path, include_index_files=True)
  assert "_index.md" in with_index
