"""Tests for the Rust-backed Mahābhāṣya sarva-prastutiH core."""

from __future__ import annotations

import json
from pathlib import Path

from doc_curation.sanskrit import mahabhashya as mb


def test_clean_devanagari_encoding_and_mula():
  out = mb.clean_devanagari_encoding("पतञ्ञ्जलिः [[1.1.1]] <<वृद्धिरादैच्>> <v>सूत्रम्</v>")
  assert out == "पतञ्जलिः (१.१.१) ‘वृद्धिरादैच्’ **सूत्रम्**"
  assert mb.clean_devanagari_encoding("गम्भीराञ्ञ्ञ्ञ्यः") == "गम्भीराञ्ञ्यः"


def test_subrahmanya_cleaning_and_overview_split():
  lines = [
    "LECTURES ON PATAÑJALI'S MAHĀBHĀṢYA",
    "PASPAS'AHNIKA",
    "Six topics are dealt with here. They are (1) one (2) two.",
    "(3) three.",
    "I",
    "अथ शब्दानुशासनम् ।",
  ]
  cleaned = mb.clean_subrahmanya_lines(lines)
  assert "LECTURES ON" not in cleaned
  ov, body = mb.split_subrahmanya_overview(cleaned)
  assert "Six topics" in ov and "(3) three." in ov
  assert "**I.**" in body and "अथ शब्दानुशासनम्" in body


def test_charudev_cleaning_drops_gutter_and_headers():
  lines = [
    "अब शब्दानुशासन का प्रारम्भ होता है ।",
    "क", "ख", "ग", "घ", "ङ", "च",
    "प्रथम आह्निक",
    "४२",
    "दूसरा वाक्य ।नवम आह्निक",
  ]
  cleaned = mb.clean_charudev_lines(lines)
  assert "अब शब्दानुशासन" in cleaned
  assert "दूसरा वाक्य ।" in cleaned
  assert "प्रथम आह्निक" not in cleaned
  assert "नवम आह्निक" not in cleaned


def test_upgrade_vol1_from_chitrapathak_preserves_preface_and_suffix(tmp_path: Path):
  orig_lines = ["+++", 'title = "1"', "+++"] + [f"Intro line {i}" for i in range(110)]
  orig_lines += [
    "पस्पशाह्निकम्",
    "Old intro",
    "I",
    "अथ शब्दानुशासनम् ।",
  ] + [f"Pas line {i}" for i in range(55)]
  orig_lines += [
    "प्रत्याहाराह्निकम्",
    "Old prat",
    "I",
    "अकारस्य विवृतोपदेशः",
  ] + [f"Prat line {i}" for i in range(55)]
  orig_lines += [
    "वृद्ध्याह्निकम्",
    "वृद्धिरादैच् (1-1-1)",
  ] + [f"Vrd line {i}" for i in range(55)]
  orig_lines += [
    "Vṛddhyāhnika ends.",
    "INDEX OF WORDS",
    "Backmatter line",
  ]
  orig_md = tmp_path / "1.md"
  orig_md.write_text("\n".join(orig_lines) + "\n", encoding="utf-8")

  jsonl = tmp_path / "out.jsonl"
  rows = [
    {"page": 79, "status": "ok", "text": "पस्पशाह्निकम्\n\nNew intro\n\nI\n\nअथ शब्दानुशासनम् ।", "repeat_loop": False},
    {"page": 309, "status": "ok", "text": "Vṛddhyāhnika ends.", "repeat_loop": False},
  ]
  jsonl.write_text("\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n", encoding="utf-8")

  out_md = tmp_path / "1_out.md"
  rep = mb.upgrade_vol1_from_chitrapathak(orig_md, jsonl, out_md, printed_offset=73)
  assert rep["pages_loaded"] == 2
  assert rep["min_pdf_page"] == 79
  assert rep["max_pdf_page"] == 309
  merged = out_md.read_text(encoding="utf-8")
  assert "Intro line 0" in merged
  assert "[[6]]" in merged
  assert "[[236]]" in merged
  assert "New intro" in merged
  assert "Old intro" not in merged
  assert "INDEX OF WORDS" in merged


def test_verify_sarva_prastuti_minimal(tmp_path: Path):
  (tmp_path / "_index.md").write_text("+++\ntitle = \"test\"\n+++\n", encoding="utf-8")
  (tmp_path / "01.md").write_text(
    "+++\ntitle = \"01\"\n+++\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - 1.1.1 वृद्धिरादैच्</summary>\n\n"
    "वृद्धिरादैच् ।\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>Subrahmanya Sastri</summary>\n\nEnglish text.\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nवृद्धिरादैच् ।\n</details>\n"
    "</details>\n",
    encoding="utf-8",
  )
  rep = mb.verify_sarva_prastuti(tmp_path)
  assert rep["ok"] is True
  assert rep["errors"] == []
  assert rep["stats"]["clusters"] == 1


def test_upgrade_charudev_from_chitrapathak_merges_batches(tmp_path: Path):
  orig = tmp_path / "charu.txt"
  orig.write_text("Preface line\n\nअथ शब्दानुशासनम्\nOld body\n", encoding="utf-8")
  b1 = tmp_path / "b1.jsonl"
  b2 = tmp_path / "b2.jsonl"
  b1.write_text(json.dumps({"page": 6, "status": "ok", "text": "अथ शब्दानुशासनम्\nनया भाग १"}, ensure_ascii=False) + "\n", encoding="utf-8")
  b2.write_text(json.dumps({"page": 758, "status": "ok", "text": "नवाह्निक महाभाष्य सम्पूर्ण हुआ ।"}, ensure_ascii=False) + "\n", encoding="utf-8")
  out = tmp_path / "charu_out.txt"
  rep = mb.upgrade_charudev_from_chitrapathak(orig, [b1, b2], out)
  assert rep["pages_loaded"] == 2
  assert rep["min_pdf_page"] == 6
  assert rep["max_pdf_page"] == 758
  txt = out.read_text(encoding="utf-8")
  assert "Preface line" in txt
  assert "[[P006]]" in txt and "[[P758]]" in txt
  assert "नया भाग १" in txt
  assert "Old body" not in txt

