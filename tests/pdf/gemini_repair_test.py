"""Tests for ``doc_curation.pdf.ocr.gemini_repair``."""
import json

from doc_curation.pdf.ocr.gemini_repair import (
  apply_gemini_repairs_to_markdown,
  extract_page_slices,
  find_garbled_page_targets,
  is_garbled_devanagari_paragraph,
  repair_pages_with_gemini,
  resolve_pdf_page,
)


def test_resolve_pdf_page_and_garbled_detector():
  assert resolve_pdf_page("P142", arabic_offset=28) == 170
  assert resolve_pdf_page("Pxxiv", roman_offset=2, page_map={"Pxxiv": 26}) == 26
  assert resolve_pdf_page("Pxxv", roman_offset=2) == 27

  assert is_garbled_devanagari_paragraph("सामान्यकारणमे - HIHUमे ऎऩ्ऱदुम् तवऱु.")
  assert is_garbled_devanagari_paragraph("6ं । श्रनुकं पिता")
  assert not is_garbled_devanagari_paragraph(
    "(ल.उ.दी) यच् च [[वाधाच्च|बाधाच्च]] [^150_1] +++(टिप्पणी)+++ पट्टम् 22म् ."
  )


def test_find_targets_and_apply_repairs():
  md = (
    "स्वच्छं वाक्यम्।\n\n"
    "[[P141]]\n\n"
    "(ल.उ.दी) अत्र प्रमाणम्।\n\n"
    "इदम् HIHUमे तवऱु.\n\n"
    "अपरम्।[[P142]]\n"
  )
  slices = extract_page_slices(md, page_marker_position="end")
  assert [s[0] for s in slices] == ["P141", "P142"]

  targets = find_garbled_page_targets(md, arabic_offset=28, page_marker_position="end")
  assert len(targets) == 1
  t = targets[0]
  assert t.page_id == "P142"
  assert t.pdf_page == 170
  assert t.garbled_indices == (2,)

  merged, count = apply_gemini_repairs_to_markdown(
    md,
    {"P142": {"repairs": {"2": "इदम् सामान्यकारणमे तवऱु:"}}},
    page_marker_position="end",
  )
  assert count == 1
  assert "(ल.उ.दी) अत्र प्रमाणम्।" in merged
  assert "इदम् सामान्यकारणमे तवऱुः" in merged
  assert "अपरम्। [[P142]]" in merged


def test_repair_pages_with_gemini_resumes_and_uses_rotator(tmp_path, monkeypatch):
  monkeypatch.setenv("GEMINI_USAGE_FILE", str(tmp_path / "usage.json"))
  keys_file = tmp_path / "tokens.toml"
  keys_file.write_text('[gemini]\nk1 = "sec1"\n', encoding="utf-8")

  jsonl = tmp_path / "repairs.jsonl"
  jsonl.write_text(
    json.dumps({"pid": "P1", "pdf_no": 29, "status": "ok", "repairs": {"0": "done"}}) + "\n",
    encoding="utf-8",
  )

  targets = find_garbled_page_targets(
    "पहिला abc\n\n[[P1]]\n\nदूसरा xyz\n\n[[P2]]\n",
    arabic_offset=28,
    page_marker_position="end",
  )
  assert [t.page_id for t in targets] == ["P1", "P2"]
  p2_idx = str(targets[1].garbled_indices[0])

  called = []
  done = repair_pages_with_gemini(
    tmp_path / "dummy.pdf",
    targets,
    jsonl,
    api_key_path="gemini",
    cred_path=str(keys_file),
    render_fn=lambda pdf, pno, dpi: f"img_{pno}",
    generate_fn=lambda kp, cp, im, prompt, m: (
      called.append((kp, im)) or json.dumps({p2_idx: "दूसरा शुद्धः"})
    ),
  )
  assert called == [("gemini.k1", "img_30")]
  assert set(done.keys()) == {"P1", "P2"}
  assert done["P2"]["repairs"] == {p2_idx: "दूसरा शुद्धः"}


def test_repair_pages_unwraps_nested_dict_response(tmp_path, monkeypatch):
  monkeypatch.setenv("GEMINI_USAGE_FILE", str(tmp_path / "usage.json"))
  keys_file = tmp_path / "tokens.toml"
  keys_file.write_text('[gemini]\nk1 = "sec1"\n', encoding="utf-8")

  targets = find_garbled_page_targets(
    "पहिला abc\n\n[[P1]]\n",
    arabic_offset=28,
    page_marker_position="end",
  )
  idx = str(targets[0].garbled_indices[0])
  done = repair_pages_with_gemini(
    tmp_path / "dummy.pdf",
    targets,
    tmp_path / "repairs.jsonl",
    api_key_path="gemini",
    cred_path=str(keys_file),
    render_fn=lambda pdf, pno, dpi: "img",
    generate_fn=lambda kp, cp, im, prompt, m: json.dumps({idx: {idx: "पहिला शुद्धः"}}),
  )
  assert done["P1"]["repairs"] == {idx: "पहिला शुद्धः"}
