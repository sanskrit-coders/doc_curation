from pathlib import Path

from doc_curation.sanskrit.accent import auditor


def test_us_marks_to_classical_pada_cases():
  assert auditor.us_marks_to_classical_pada("अ॒स्तु", ["", ""]) == "अ॒स्तु॒"
  assert auditor.us_marks_to_classical_pada("द॒ध्मः", ["", ""]) == "द॒ध्मः॒"
  assert auditor.us_marks_to_classical_pada("ई॒शा॑नः", ["U", "", ""]) == "ईशा॑नः"
  assert auditor.us_marks_to_classical_pada("अभिऽदास॑ति", ["", "", "U", "", ""]) == "अ॒भि॒ऽदास॑ति"
  assert auditor.us_marks_to_classical_pada("वी॒र्याणि", ["", "S", ""]) == "वी॒र्या॑णि"
  assert auditor.us_marks_to_classical_pada("भे॒ष॒ज॒म्", ["", "", "U"]) == "भे॒ष॒जम्"
  assert auditor.us_marks_to_classical_pada("ते", [""]) == "ते॒"
  assert auditor.us_marks_to_classical_pada("ते॒", ["U"]) == "ते"
  # Dual-accent words are intentionally skipped (returns None)
  assert auditor.us_marks_to_classical_pada("बृ॒ह॒स्पतिः॑", ["U", "", "U", ""]) is None


def test_audit_and_apply_mula_vp_and_pp_fixes(tmp_path: Path):
  tika_dir = tmp_path / "sarvASh_TIkAH"
  vp_dir = tmp_path / "vishvAsa-prastutiH"
  (tika_dir / "01").mkdir(parents=True)
  (vp_dir / "01").mkdir(parents=True)

  rel = "01/03_yAsAM_devA.md"
  tika_file = tika_dir / rel
  vp_file = vp_dir / rel

  tika_file.write_text(
    "+++\ntitle = \"03\"\n+++\n\n"
    "<details><summary>मूलम् - शौनकम् (Roth & Whitney; Orlandi, Petr & Vavroušek)</summary>\n\n"
    "या᳓सां देवा᳓ दिवि᳓ कृण्व᳓न्ति भक्षं᳓ या᳓ अन्त᳓रिक्षे बहुधा᳓ भवन्ति ।  \n"
    "या᳓ अग्निं᳓ ग᳓र्भं दधिरे᳓ सुव᳓र्णास् ता᳓ न आ᳓पः शं᳓ स्योना᳓ भवन्तु ॥\n"
    "</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\n"
    "यासा॑म्। दे॒वाः। दि॒वि। कृ॒ण्वन्ति॑। भ॒क्षम्। याः। अ॒न्तरि॑क्षे। ब॒हु॒ऽधा। भव॑न्ति। "
    "याः। अ॒ग्निम्। गर्भ॑म्। द॒धि॒रे। सु॒ऽवर्णाः॑। ताः। नः॒। आपः॑। शम्। स्यो॒नाः। भ॒व॒न्तु।\n"
    "</details>\n",
    encoding="utf-8",
  )
  vp_file.write_text(
    "+++\ntitle = \"03\"\n+++\n"
    "या᳓सां देवा᳓ दिवि᳓ कृण्व᳓न्ति भक्षं᳓ या᳓ अन्त᳓रिक्षे बहुधा᳓ भवन्ति।  \n"
    "या᳓ अग्निं᳓ ग᳓र्भं दधिरे᳓ सुव᳓र्णास्ता᳓ न आ᳓पः शं᳓ स्योना᳓ भवन्तु ॥\n",
    encoding="utf-8",
  )

  # Audit detects both the genuine Samhita omission (भवन्ति vs भ᳓वन्ति)
  # and the dropped final anudatta in Padapatha (भ॒व॒न्तु vs भ॒व॒न्तु॒).
  report = auditor.audit_shaunaka_padapatha_vs_samhita(str(tika_dir), str(vp_dir), with_corpus_counts=False)
  assert report["files_scanned"] == 1
  assert report["files_with_pp_and_mula"] == 1
  by_pp_raw = {f["pp_raw"]: f for f in report["findings"]}
  assert "भव॑न्ति" in by_pp_raw
  assert by_pp_raw["भव॑न्ति"]["category"] == "pp_vs_both_missing_in_samhita"
  assert by_pp_raw["भव॑न्ति"]["mula_expected"] == "भ᳓वन्ति"
  assert by_pp_raw["भव॑न्ति"]["vp_expected"] == "भ᳓वन्ति"
  assert "भ॒व॒न्तु" in by_pp_raw
  assert by_pp_raw["भ॒व॒न्तु"]["pp_possible_dropped_final_anudatta"] is True

  # Apply both the Samhita fix (target="both") and the Padapatha OCR repair (target="pp")
  changed = auditor.apply_shaunaka_token_fixes(
    str(tika_dir),
    [
      {"rel_path": rel, "target": "both", "old_word": "भवन्ति", "new_word": "भ᳓वन्ति"},
      {"rel_path": rel, "target": "pp", "old_word": "भ॒व॒न्तु", "new_word": "भ॒व॒न्तु॒"},
    ],
    vp_dir=str(vp_dir),
    dry_run=False,
  )
  assert len(changed) == 2

  # Re-audit should now be completely clean!
  after = auditor.audit_shaunaka_padapatha_vs_samhita(str(tika_dir), str(vp_dir), with_corpus_counts=False)
  assert after["findings"] == []
