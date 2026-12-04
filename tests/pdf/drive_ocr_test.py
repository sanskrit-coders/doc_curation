"""Unit tests for Google Drive OCR cleanup, isolated batch runner, and sadagopan interleaver."""

import os

from doc_curation.pdf.drive_ocr import batch_ocr_pdfs, clean_drive_ocr_markdown
from doc_curation_projects.misc.sadagopan import (
  assert_balanced,
  build_host_vp_index,
  interleave_into_wrapped_host,
  join_dropcaps,
)


def test_clean_drive_ocr_markdown_strips_images_jitter_and_escapes():
  raw = (
    "**In Tamil** heritage**, the** Madras\\-600\\.\n\n"
    "![][image1]\n"
    "www.sadagopan.org\n"
    "<span>Keep</span> text with \\| danda and **bold**.\n"
    "శ్రీ విష్ణు సహస్రనామ\n\n"
    "[image1]: <data:image/png;base64,AAAA>\n"
  )
  cleaned = clean_drive_ocr_markdown(
    raw,
    transliterate_telugu=True,
    watermark_substrings=("www.sadagopan.org",),
  )
  assert "data:image" not in cleaned
  assert "sadagopan.org" not in cleaned
  assert "**" not in cleaned
  assert "Madras-600." in cleaned
  assert "Keep text with | danda and bold." in cleaned
  assert "श्री विष्णु सहस्रनाम" in cleaned


def test_batch_ocr_pdfs_with_mock_worker_and_cache(tmp_path):
  pdf_a = tmp_path / "a.pdf"
  pdf_b = tmp_path / "b.pdf"
  pdf_a.write_bytes(b"%PDF-1.4\n")
  pdf_b.write_bytes(b"%PDF-1.4\n")
  out_dir = tmp_path / "out"
  out_dir.mkdir()
  (out_dir / "a.txt").write_text("x" * 200, encoding="utf-8")

  called = []

  def fake_worker(args):
    key, _src, odir, _sp, _det, _gk, skip_existing = args
    target = os.path.join(odir, f"{key}.txt")
    if skip_existing and os.path.exists(target) and os.path.getsize(target) > 100:
      return key, "cached", os.path.getsize(target), None
    called.append(key)
    with open(target, "w", encoding="utf-8") as f:
      f.write("OCR output for " + key)
    return key, "ok", os.path.getsize(target), None

  res = batch_ocr_pdfs(
    {"a": str(pdf_a), "b": str(pdf_b)},
    str(out_dir),
    max_workers=1,
    worker_fn=fake_worker,
  )
  assert called == ["b"]
  assert res["a"]["status"] == "cached"
  assert res["b"]["status"] == "ok"
  assert (out_dir / "b.txt").read_text(encoding="utf-8") == "OCR output for b"


def test_sadagopan_interleave_and_host_vp_index(tmp_path):
  host = tmp_path / "stotra.md"
  host.write_text(
    '+++\ntitle = "Test"\n+++\n\n'
    "<details open><summary>विश्वास-प्रस्तुतिः - १</summary>\n\nदयाशतकम्\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - २</summary>\n\nप्रपद्ये तं गिरिं प्रायः ॥ १ ॥\n</details>\n\n"
    "<details><summary>मूलम् - २</summary>\n\nप्रपद्ये तं गिरिं प्रायः ॥ १ ॥\n</details>\n",
    encoding="utf-8",
  )
  vp_ng, sloka_to_vp = build_host_vp_index(str(host))
  assert len(vp_ng) == 2
  assert sloka_to_vp == {1: 2}

  ins, changed = interleave_into_wrapped_host(
    str(host),
    {sloka_to_vp[1]: "I surrender to that hill."},
    "टीका (En)",
    intro_md="Intro text.",
  )
  assert ins == 1 and changed is True
  txt = host.read_text(encoding="utf-8")
  assert_balanced(txt, str(host))
  assert "<summary>टीका (En) - अवतारिका</summary>" in txt
  assert "<summary>सर्वाष् टीकाः</summary>" in txt
  assert "<summary>टीका (En)</summary>" in txt
  # Idempotent second call inserts 0
  ins2, changed2 = interleave_into_wrapped_host(
    str(host), {sloka_to_vp[1]: "Duplicate"}, "टीका (En)", intro_md="Intro text."
  )
  assert ins2 == 0 and changed2 is False
  assert join_dropcaps(["S", "LOKAM", "12", "P", "AASURAM", "3"]) == ["SLOKAM 12", "PAASURAM 3"]
