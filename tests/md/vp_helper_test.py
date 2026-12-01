"""Unit tests for doc_curation.md.content_processor.vp_helper."""

import json
import pytest

from doc_curation.md.content_processor import vp_helper


SAMPLE_MD = """+++
title = "०१ प्रथमः सर्गः"
+++

[[P1]]
<details open><summary>विश्वास-प्रस्तुतिः - 1.1</summary>

सीतारामयशोमञ्जु  
रामभद्रं नमाम्यहम् ॥ १ ॥

</details>

<details><summary>मूलम्</summary>

सीतारामयशोमञ्जु  
रामभद्रं नमाम्यहम् ॥ १ ॥

</details>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

गद्यम् एकम्।

गद्यं द्वितीयम्।

</details>

<details><summary>मूलम्</summary>

गद्यम् एकम्।

</details>
"""


def test_snapshot_dump_apply_roundtrip(tmp_path):
  md_file = tmp_path / "01_sarga.md"
  md_file.write_text(SAMPLE_MD, encoding="utf-8")
  snap_file = tmp_path / "mulam_snap.json"
  dump_file = tmp_path / "01_sarga.vp.txt"

  snap = vp_helper.snapshot_mulam(tmp_path, snap_file)
  assert snap_file.exists()
  assert len(snap["01_sarga.md"]) == 2

  dumped = vp_helper.dump_vp_blocks(md_file, dump_file)
  assert "=== 000 | 1.1 ===" in dumped
  assert "=== 001 | 2 ===" in dumped

  edited = dumped.replace(
    "सीतारामयशोमञ्जु  \nरामभद्रं नमाम्यहम् ॥ १ ॥",
    "सीता-राम-यशो-मञ्जु\nराम-भद्रं नमाम्य् अहम् ॥ १ ॥",
  ).replace(
    "गद्यम् एकम्।\n\nगद्यं द्वितीयम्।",
    "गद्यम् [[एकम|एकम्]]।\n\nगद्यं द्वितीयम्।",
  )
  dump_file.write_text(edited, encoding="utf-8")

  res = vp_helper.apply_vp_blocks(
    md_file,
    dump_file,
    proofreader="Gemini 4 Hydrogen",
    snapshot_path=snap_file,
  )
  assert res["ok"] is True
  assert res["blocks"] == 2
  assert res["mulams_verified"] == 2

  updated = md_file.read_text(encoding="utf-8")
  assert 'proofreader = ["Gemini 4 Hydrogen"]' in updated
  assert "सीता-राम-यशो-मञ्जु  \nराम-भद्रं नमाम्य् अहम् ॥ १ ॥" in updated
  # Blank line inside multi-paragraph VP block stays clean (no stray trailing spaces)
  assert "गद्यम् [[एकम|एकम्]]।\n\nगद्यं द्वितीयम्।" in updated
  # मूलम् remains verbatim untouched
  assert "सीतारामयशोमञ्जु  \nरामभद्रं नमाम्यहम् ॥ १ ॥" in updated
  assert vp_helper.verify_mulam_invariance(md_file, snapshot_path=snap_file) == 2


def test_apply_rejects_mulam_tampering_against_snapshot(tmp_path):
  md_file = tmp_path / "01.md"
  md_file.write_text(SAMPLE_MD, encoding="utf-8")
  snap_file = tmp_path / "snap.json"
  dump_file = tmp_path / "01.vp.txt"

  vp_helper.snapshot_mulam(md_file, snap_file)
  vp_helper.dump_vp_blocks(md_file, dump_file)

  # Tamper with मूलम् in the file after snapshot
  tampered = SAMPLE_MD.replace(
    "<details><summary>मूलम्</summary>\n\nगद्यम् एकम्।",
    "<details><summary>मूलम्</summary>\n\nगद्यं परिवर्तितम्।",
  )
  md_file.write_text(tampered, encoding="utf-8")

  with pytest.raises(AssertionError, match="मूलम् mismatch.*block 1"):
    vp_helper.apply_vp_blocks(md_file, dump_file, snapshot_path=snap_file)


def test_apply_rejects_block_count_mismatch_and_invalid_markers(tmp_path):
  md_file = tmp_path / "01.md"
  md_file.write_text(SAMPLE_MD, encoding="utf-8")
  dump_file = tmp_path / "01.vp.txt"

  dump_file.write_text("=== 000 | 1.1 ===\nकेवलम् एकम्।\n", encoding="utf-8")
  with pytest.raises(ValueError, match="Block count mismatch"):
    vp_helper.apply_vp_blocks(md_file, dump_file)

  # Invalid unclosed [[ marker should fail validation and NOT overwrite file
  bad_dump = (
    "=== 000 | 1.1 ===\nसीता [[अपूर्णम्\n\n"
    "=== 001 | 2 ===\nगद्यम् एकम्।\n"
  )
  dump_file.write_text(bad_dump, encoding="utf-8")
  with pytest.raises(AssertionError, match="Validation failed"):
    vp_helper.apply_vp_blocks(md_file, dump_file)
  assert md_file.read_text(encoding="utf-8") == SAMPLE_MD


def test_existing_proofreader_appends_without_duplication(tmp_path):
  md_text = SAMPLE_MD.replace(
    'title = "०१ प्रथमः सर्गः"',
    'title = "०१ प्रथमः सर्गः"\nproofreader = ["Human Editor"]',
  )
  md_file = tmp_path / "01.md"
  md_file.write_text(md_text, encoding="utf-8")
  dump_file = tmp_path / "01.vp.txt"
  vp_helper.dump_vp_blocks(md_file, dump_file)

  vp_helper.apply_vp_blocks(md_file, dump_file, proofreader="Gemini 4 Hydrogen")
  out = md_file.read_text(encoding="utf-8")
  assert 'proofreader = ["Human Editor", "Gemini 4 Hydrogen"]' in out

  # Applying again does not duplicate the same proofreader
  vp_helper.apply_vp_blocks(md_file, dump_file, proofreader="Gemini 4 Hydrogen")
  out2 = md_file.read_text(encoding="utf-8")
  assert out2.count("Gemini 4 Hydrogen") == 1


def test_cli_workflow(tmp_path):
  md_file = tmp_path / "01.md"
  md_file.write_text(SAMPLE_MD, encoding="utf-8")
  snap_file = tmp_path / "snap.json"
  dump_file = tmp_path / "01.vp.txt"

  assert vp_helper.main(["snapshot", str(tmp_path), str(snap_file)]) == 0
  assert vp_helper.main(["dump", str(md_file), str(dump_file)]) == 0
  assert vp_helper.main(["apply", str(md_file), str(dump_file), "--snapshot", str(snap_file)]) == 0
  assert vp_helper.main(["verify", str(tmp_path), str(snap_file)]) == 0
  assert json.loads(snap_file.read_text(encoding="utf-8"))["01.md"][0].startswith("सीतारामयशोमञ्जु")
