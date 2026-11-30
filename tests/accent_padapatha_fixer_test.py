"""Unit tests for :mod:`doc_curation.sanskrit.accent.padapatha_fixer`."""
from __future__ import annotations

import pytest

from doc_curation.sanskrit.accent.shatapatha_solver import vidyut_kosha_available

needs_vidyut_kosha = pytest.mark.skipif(
  not vidyut_kosha_available(),
  reason="vidyut.kosha FST data not installed locally",
)

from doc_curation.sanskrit.accent import (
  PadapathaRepairStats,
  SAFE_UNLIC_VOCATIVES,
  auditor,
  find_mula_accent_on_word,
  padapatha_fixer,
  recover_padapatha_provenance,
  repair_abhinihita_te_svarita,
  repair_amredita_bullets,
  repair_asya_tinanta_misapplied,
  repair_broken_splits_and_dropped_accents,
  repair_non_initial_accented_vocatives,
  repair_padapatha_directories,
  repair_padapatha_document,
  repair_padapatha_markdown,
  repair_spurious_trailing_visarga,
  repair_unlicensed_anudatta_bullets,
  strip_scribal_colophons,
  validator,
)


def test_repair_asya_tinanta_misapplied_preserves_verbal_upasarga_asya():
  md = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- इद᳓म् (*TS*-10)\n"
    "- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-100)\n"
    "- वि᳓ (*TS*-379)\n"
    "- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-3)\n"
    "- एषाम् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-37)\n"
    "</details>\n"
    '<div class="js_include" url="/x.md">\n'
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-100)\n"
    "</details>\n"
    "</div>\n"
  )
  out, cnt = repair_asya_tinanta_misapplied(md)
  assert cnt == 2
  # First अस्य (pronoun) and एषाम् repaired to पा॰ २.४.३२
  assert "- अस्य (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, *TS*-100)" in out
  assert "- एषाम् (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, *TS*-37)" in out
  # Second अस्य after वि᳓ (verbal imperative) preserved
  assert "- वि᳓ (*TS*-379)\n- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-3)" in out
  # Inside js_include untouched
  assert '<div class="js_include" url="/x.md">\n<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- अस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-100)' in out


@needs_vidyut_kosha
def test_repair_unlicensed_anudatta_and_full_pipeline():
  md = (
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "बृ᳓हस्प᳓तिर् नः पातु अग्ने कृधि अस्य ईम् ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - 2/7 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- बृ᳓हस्प᳓तिः (*TS*-70)\n"
    "- नः (*TS*-587)\n"
    "- पातु (*TS*-25)\n"
    "- अ᳓ग्ने (*TS*-157)\n"
    "- कृधि (*RV*-20)\n"
    "- अस्य (*TS*-100)\n"
    "- ईम् (*RV*-120)\n"
    "</details>\n"
  )
  out, stats = repair_padapatha_markdown(
    md,
    path="sample.md",
    fix_non_initial_vocatives=True,
  )
  assert stats["dual_accent_hyphenated"] == 1
  assert stats["unlic_enclitic_tagged"] == 2  # नः, ईम्
  assert stats["unlic_anvadesha_tagged"] == 1  # अस्य
  assert stats["unlic_verb_tagged"] == 2  # पातु (vidyut), कृधि (Vedic allowlist)
  assert stats["voc_deacc_8119"] == 1  # अ᳓ग्ने -> अग्ने
  assert stats["headers_synced"] == 1  # stale 2/7 व्यत्यस्त-स्वराः removed!
  assert "- बृ᳓हस्-प᳓तिः (*TS*-70)" in out
  assert "<summary>पद-पाठः (यान्त्रिकः)</summary>" in out
  assert "- अग्ने (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, *TS*-157)" in out

  # Idempotency + zero validator issues!
  out2, stats2 = repair_padapatha_markdown(out, path="sample.md", fix_non_initial_vocatives=True)
  assert out2 == out and stats2 == {}
  findings, _ = auditor.audit_padapatha_markdown(out, path="sample.md", include_validator_issues=True)
  assert [f for f in findings if f.category in ("validator_issue", "unhyphenated_dual_accent_compound", "non_initial_accented_vocative")] == []


def test_repair_non_initial_vocative_respects_commentator_and_pada_init():
  md = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- अ᳓ग्निम् (*RV*-100)\n"
    "- अ᳓ग्ने (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, *TS*-157)\n"
    "- स᳓रस्वति (*TA*-1 — भास्करः)\n"
    "- इ᳓न्द्र (*TS*-100)\n"
    "</details>\n"
  )
  out, n = repair_non_initial_accented_vocatives(md, path="voc.md")
  assert n == 1
  assert "- अ᳓ग्ने (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८, *TS*-157)" in out
  assert "- स᳓रस्वति (*TA*-1 — भास्करः)" in out
  assert "- इन्द्र (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, *TS*-100)" in out


@needs_vidyut_kosha
def test_repair_unlicensed_does_not_tag_ambiguous_nominal():
  md = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- अग्निः᳓ (*RV*-100)\n"
    "- अश्वाः (*AV*-1)\n"
    "- गछति (*MS*-10)\n"
    "- ऋछतु (*MS*-5)\n"
    "</details>\n"
  )
  out, stats = repair_unlicensed_anudatta_bullets(md, path="nom.md")
  assert "- अश्वाः (*AV*-1)" in out
  assert "- गछति (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *MS*-10)" in out
  assert "- ऋछतु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *MS*-5)" in out
  assert stats == {"unlic_verb_tagged": 2}


def test_repair_sandhi_leaks_and_idempotency():
  md = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- णः (*TS*-4)\n"
    "- टे (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- ट्व᳓म् (*TB*-1)\n"
    "- षु᳓ (*TS*-8)\n"
    "- अस्मिं᳓ल् (मूल-पाठः)\n"
    "- अमु᳓ष्मिंल् (मूल-पाठः)\n"
    "</details>\n"
  )
  out, stats = repair_padapatha_markdown(md, path="sl.md")
  assert stats == {"sandhi_leaks_repaired": 6}
  assert "- नः (अनुदात्तम्, पा॰ ८.१.१८, णत्वम् पा॰ ८.४.२७, *TS*-4)" in out
  assert "- ते (अनुदात्तम्, पा॰ ८.१.१८, ष्टुत्वम् पा॰ ८.४.४१, *TS*-541, *RV*-1280)" in out
  assert "- त्व᳓म् (ष्टुत्वम् पा॰ ८.४.४१, *TB*-1)" in out
  assert "- सु᳓ (षत्वम् पा॰ ८.३.१०७, *TS*-8)" in out
  assert "- अस्मि᳓न् (तोरलि पा॰ ८.४.६०, *TS*-112/965, *RV*-110/1247)" in out
  assert "- अमु᳓ष्मिन् (तोरलि पा॰ ८.४.६०, *TS*-62/211, *SB-M*-55/648)" in out
  out2, stats2 = repair_padapatha_markdown(out, path="sl.md")
  assert out2 == out and stats2 == {}
  findings, _ = auditor.audit_padapatha_markdown(out, path="sl.md", include_validator_issues=True)
  assert [f for f in findings if f.category in ("validator_issue", "sandhi_leak_in_padapatha")] == []


def test_strip_scribal_colophons_skips_mixed_mantras_and_includes():
  md = (
    "<details open><summary>विश्वास-प्रस्तुतिः - ऋक् (यन्त्र-स्वरः)</summary>\n\n"
    "इ᳓ति श्री-यजु᳓षि काठके चरकशाखायां प्रथ᳓मं स्थानक᳓म् समाप्त᳓म् ॥\n"
    "</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "इति श्रीयजुषि काठके चरकशाखायां प्रथमं स्थानकं समाप्तम् ॥\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- इ᳓ति (*TS*-1796)\n"
    "</details>\n"
    "</details>\n\n"
    # Mixed mantra + colophon must NOT be stripped
    "<details open><summary>विश्वास-प्रस्तुतिः (यन्त्र-स्वरः)</summary>\n\n"
    "अ᳓ग्निम् ईळे । इति प्रथमः प्रपाठकः समाप्तः ॥\n"
    "</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "अग्निम् ईळे । इति प्रथमः प्रपाठकः समाप्तः ॥\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- अग्नि᳓म् (*RV*-100)\n"
    "</details>\n"
    "</details>\n"
  )
  out, st = strip_scribal_colophons(md)
  assert st == {"colophons_stripped": 1, "colophon_vps_cleaned": 1}
  assert "<summary>विश्वास-प्रस्तुतिः</summary>\n\nइति श्रीयजुषि काठके चरकशाखायां प्रथमं स्थानकं समाप्तम् ॥" in out
  assert "- इ᳓ति (*TS*-1796)" not in out
  assert "- अग्नि᳓म् (*RV*-100)" in out
  # Idempotent
  out2, st2 = strip_scribal_colophons(out)
  assert out2 == out and st2 == {}


def test_repair_abhinihita_te_svarita_verbs_and_anvadesha():
  md = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- ते (अनुदात्तम्, पा॰ ८.१.१८, *TS*-541)\n"
    "- अ᳙ब्रुवन् (मूल-पाठः)\n"
    "- ते (अनुदात्तम्, पा॰ ८.१.१८, *TS*-541)\n"
    "- अ᳙स्मै (*TS*-100)\n"
    "</details>\n"
  )
  out, cnt = repair_abhinihita_te_svarita(md)
  assert cnt == 2
  assert "- ते᳓ (*TS*-266/4763" in out
  assert "- अब्रुवन् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-20, *SB-M*-50)" in out
  assert "- अस्मै (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, *TS*-100)" in out
  # Idempotent & 0 validator issues
  out2, cnt2 = repair_abhinihita_te_svarita(out)
  assert out2 == out and cnt2 == 0
  findings, _ = auditor.audit_padapatha_markdown(out, path="abhi.md", include_validator_issues=True)
  assert [f for f in findings if f.category == "validator_issue"] == []


def test_repair_amredita_bullets_and_js_include_safety():
  md = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- रूपे᳓ण (*TS*-20)\n"
    "- रूपेण (मूल-पाठः)\n"
    "- दि᳓वम् (*RV*-50)\n"
    "- पृथिवी᳓म् (*RV*-50)\n"
    "</details>\n"
    '<div class="js_include" url="/x.md">\n'
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- रूपे᳓ण (*TS*-20)\n"
    "- रूपेण (मूल-पाठः)\n"
    "</details>\n"
    "</div>\n"
  )
  out, cnt = repair_amredita_bullets(md)
  assert cnt == 1
  assert "- रूपेण (द्विर्वचने परस्यानुदात्तत्वम्, पा॰ ८.१.३)" in out
  assert '<div class="js_include" url="/x.md">\n<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- रूपे᳓ण (*TS*-20)\n- रूपेण (मूल-पाठः)' in out
  out2, cnt2 = repair_amredita_bullets(out)
  assert out2 == out and cnt2 == 0


def test_repair_spurious_trailing_visarga_and_mula_guard():
  class _StubCounter:
    def count(self, word: str, corpus: str) -> int:
      if word == "इ᳓न्द्राय" and corpus in ("TS", "RV"):
        return 100
      if word == "देवाः᳓" and corpus == "TS":
        return 10
      return 0

  md = (
    "<details><summary>मूलम्</summary>\n\n"
    "इ᳓न्द्राय देवा᳓ः स्वा᳓हा\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- इ᳓न्द्रायः (मूल-पाठः)\n"
    "- देवा᳓ः (मूल-पाठः)\n"
    "</details>\n"
  )
  out, cnt = repair_spurious_trailing_visarga(md, _StubCounter(), exclude_corpus="MS")
  assert cnt == 1
  assert "- इ᳓न्द्राय (*TS*-100, *RV*-100)" in out
  assert "- देवा᳓ः (मूल-पाठः)" in out
  out2, cnt2 = repair_spurious_trailing_visarga(out, _StubCounter(), exclude_corpus="MS")
  assert out2 == out and cnt2 == 0


def test_expanded_vedic_verbs_vocatives_and_shvit_leak():
  md = (
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- सुवन्ताम् (*TS*-4)\n"
    "- विहि (*RV*-2)\n"
    "- दुवस्य (*RV*-3)\n"
    "- दम्भिषः (मूल-पाठः)\n"
    "- वृषणा (*RV*-50)\n"
    "- वृत्र-हना (मूल-पाठः)\n"
    "- ष्वित् (मूल-पाठः)\n"
    "</details>\n"
  )
  out, stats = repair_padapatha_markdown(md, path="vedic_v.md")
  assert stats["sandhi_leaks_repaired"] == 1
  assert stats["unlic_verb_tagged"] == 4
  assert stats["unlic_voc_tagged"] == 2
  assert "- सुवन्ताम् (तिङन्तम् अनुदात्तम्, लोट्, पा॰ ८.१.२८, *TS*-4)" in out
  assert "- विहि (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-2)" in out
  assert "- दुवस्य (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-3)" in out
  assert "- दम्भिषः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)" in out
  assert "- वृषणा (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, *RV*-50)" in out
  assert "- वृत्र-हना (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)" in out
  assert "- स्वित् (अनुदात्तम्, पा॰ ८.१.१८, षत्वम् पा॰ ८.३.१०७, *TS*-25, *RV*-110)" in out
  assert "वृत्र-हना" in SAFE_UNLIC_VOCATIVES
  assert validator.validate_accented_markdown(out) == []


def test_recover_padapatha_provenance_overwrites_ks_guesses_and_guards_kshiyate():
  class _StubCounter:
    exact_counts = {
      "TS": {
        ("पुनः", ("U", "")): 111,
        ("भ्रातृव्यः", ("U", "", "")): 32,
        ("विआख्याय", ("", "", "U", "")): 2,
      },
      "RV": {
        ("पुनः", ("U", "")): 93,
      },
    }

  md = (
    "<details><summary>मूलम्</summary>\n\n"
    "पुनः᳓ हातव्या द्रढिम्नः शिथिलत्वायाभिचरणीयाम् उपहूय᳓मानायाम्\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- पुनः᳓ (मूल-पाठः)\n"
    "- हा᳓तव्या (अनाम्नातम् (अनुमानम्))\n"
    "- द्र᳓ढिम्नः (अनाम्नातम् (अनुमानम्))\n"
    "- शि᳓थिलत्वाय (अनाम्नातम् (अनुमानम्))\n"
    "- अ᳓भिचरणीयाम् (अनाम्नातम् (अनुमानम्))\n"
    "- उप-हूय᳓मानायाम् (मूल-पाठः)\n"
    "</details>\n"
  )
  out, stats = recover_padapatha_provenance(md, counter=_StubCounter(), lexicon=None, corpus_tag="KS")
  assert stats["mula_vyat_consensus"] == 1
  assert stats["guess_specific_panini"] == 4
  assert stats["mula_specific_panini"] == 1
  assert stats["headers_synced"] == 1
  assert "- पुनः᳓ → **पु᳓नः** (स्वर-व्यत्ययः, *TS*-111, *RV*-93)" in out
  assert "- हातव्या᳙ (तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५)" in out
  assert "- द्रढिम्नः᳓ (इमनिच् पा॰ ५.१.१२२, विभक्तिस्वरः पा॰ ६.१.१७१)" in out
  assert "- शिथिलत्वा᳓य (त्व, प्रत्ययस्वरः पा॰ ३.१.३)" in out
  assert "- अभिचरणी᳓याम् (अनीयर्, रिति पा॰ ६.१.२१७)" in out
  assert "- उप-हूय᳓मानायाम् (यक् पा॰ ३.१.६७, पा॰ ३.१.३)" in out
  assert "<summary>पद-पाठः (यान्त्रिकः - 1/6 व्यत्यस्त-स्वराः)</summary>" in out
  assert validator.validate_accented_markdown(out) == []
  # Idempotent
  out2, stats2 = recover_padapatha_provenance(out, counter=_StubCounter(), lexicon=None, corpus_tag="KS")
  assert out2 == out and stats2 == {}


def test_repair_broken_splits_and_upgraded_provenance_recovery():
  assert find_mula_accent_on_word("अग्निम्", "सः᳓ अ᳙ग्निम्᳓ ईळे") == "अग्नि᳓म्"
  assert find_mula_accent_on_word("भागम्", "भागं᳓ देवाः᳓") == "भाग᳓म्"

  class _StubCounter:
    exact_counts = {
      "TS": {
        ("अग्निम्", ("", "U")): 90,
        ("इति", ("U", "")): 1796,
        ("उक्तम्", ("", "U")): 4,
        ("अव", ("U", "")): 497,
        ("अवरुद्ध्यै", ("U", "", "", "")): 43,
        ("पक्षसम्मिताम्", ("", "U", "", "", "")): 1,
        ("नाम", ("U", "")): 83,
        ("आसीत्", ("U", "")): 120,
        ("गृहः", ("", "U")): 14,
        ("पशुः", ("", "U")): 44,
        ("द्रविणम्", ("U", "", "")): 8,
      },
      "RV": {
        ("अग्निम्", ("", "U")): 200,
      },
      "MS": {
        ("गोमूत्रस्य", ("", "U", "", "")): 2,
      },
    }

  md_splits = (
    "<details><summary>मूलम्</summary>\n\n"
    "दशारत्निः पक्षसंमितां अ᳓विनष्टान् अ᳓परिषिञ्चन् अवरुद्धयै ना᳓मानुक्शात्याः ऽवरून्द्धे इत्युक्तम् आ᳓सीञ् दध्रा आ᳓पो अ᳙ग्निम्᳓\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- द᳓श (*TS*-35)\n"
    "- अ-रत्निः (मूल-पाठः)\n"
    "- पक्ष᳓ (*TS*-1/3)\n"
    "- सम्-मिताम् (मूल-पाठः)\n"
    "- अ᳓वि (*TS*-1/19)\n"
    "- नष्टान् (मूल-पाठः)\n"
    "- अ᳓प (*TS*-136)\n"
    "- रिषिम् (मूल-पाठः)\n"
    "- चन् (मूल-पाठः)\n"
    "- अ᳓व (*TS*-497)\n"
    "- रुद्धयै (मूल-पाठः)\n"
    "- ना᳓म (*TS*-83)\n"
    "- नु᳓क् (अनाम्नातम् (अनुमानम्))\n"
    "- शात्याः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- अ᳓वरून्द्धे (अनाम्नातम् (अनुमानम्))\n"
    "- इ᳓त्युक्तम् (अनाम्नातम् (अनुमानम्))\n"
    "- आ᳓ (*TS*-1105)\n"
    "- सीन् (*RV*-52)\n"
    "- दध् (मूल-पाठः)\n"
    "- राः (मूल-पाठः)\n"
    "- अग्निम् (मूल-पाठः)\n"
    "</details>\n"
  )
  out_s, st_s = repair_broken_splits_and_dropped_accents(md_splits, counter=_StubCounter(), corpus_tag="MS")
  assert "- द᳓श-अरत्निः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)" in out_s
  assert "- पक्ष᳓-सम्-मिताम् (*TS*-1)" in out_s
  assert "- अ᳓-विनष्टान् (नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२)" in out_s
  assert "- अ᳓-परि-सिञ्चन् (नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२)" in out_s
  assert "- अ᳓व-रुद्ध्यै (*TS*-43)" in out_s
  assert "- अ᳓नु-ख्यात्याः (तत्पुरुषे तुल्यार्थ... पा॰ ६.२.२, मैत्रायणीये ख्य→क्श, *TS*-16, *TB*-6)" in out_s
  assert "- अ᳓व (*TS*-497)\n- रुन्धे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)" in out_s
  assert "- इ᳓ति (*TS*-1796)\n- उक्त᳓म् (*TS*-4)" in out_s
  assert "- आ᳓सीत् (*TS*-120)" in out_s
  assert "- दध्रे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, लोपः शाकल्यस्य पा॰ ८.३.१९)" in out_s
  assert "- अग्नि᳓म् (*TS*-90, *RV*-200)" in out_s
  assert validator.validate_accented_markdown(out_s) == []
  assert st_s["mula_present_accent_restored"] == 1
  # Idempotent
  out_s2, st_s2 = repair_broken_splits_and_dropped_accents(out_s, counter=_StubCounter(), corpus_tag="MS")
  assert out_s2 == out_s and st_s2 == {}

  # Upgraded recover_padapatha_provenance: टव्य, multi-upasarga ल्यप्, णिनिः, मतुप्, sister MS, आभ्याम्/निः-ऋते/भैः
  md_rec = (
    "<details><summary>मूलम्</summary>\n\n"
    "व्रष्टव्यस् अन्ववेत्य अभिप्रयायी गृहवान् पशुमान् द्र᳓विणवन्तम् गोमूत्रस्य । आभ्याम् निः-ऋते भैः\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- व्र᳓ष्टव्यस् (अनाम्नातम् (अनुमानम्))\n"
    "- अ᳓नु-अव-इत्य (अनाम्नातम् (अनुमानम्))\n"
    "- अ᳓भिप्रयायी (अनाम्नातम् (अनुमानम्))\n"
    "- गृ᳓हवान् (अनाम्नातम् (अनुमानम्))\n"
    "- प᳓शुमान् (अनाम्नातम् (अनुमानम्))\n"
    "- द्र᳓विणवन्तम् (मूल-पाठः)\n"
    "- गो᳓मूत्रस्य (अनाम्नातम् (अनुमानम्))\n"
    "- आभ्याम् (मूल-पाठः)\n"
    "- निः-ऋते (मूल-पाठः)\n"
    "- भैः (मूल-पाठः)\n"
    "</details>\n"
  )
  out_r, st_r = recover_padapatha_provenance(md_rec, counter=_StubCounter(), lexicon=None, corpus_tag="KS")
  out_r, _ = repair_padapatha_markdown(out_r, use_vidyut=False)
  assert "- व्रष्टव्यः᳙ (तव्यत्, तितः स्वरितम् पा॰ ६.१.१८५)" in out_r
  assert "- अनु-अव-इ᳓त्य (ल्यप्, लिति पा॰ ६.१.१९३)" in out_r
  assert "- अभिप्रयायी᳓ (णिनिः पा॰ ३.१.३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९)" in out_r
  assert "- गृह᳓वान् (मतुप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४)" in out_r
  assert "- पशुमा᳓न् (ह्रस्वनुड्भ्यां मतुप् पा॰ ६.१.१७६)" in out_r
  assert "- द्र᳓विणवन्तम् (मतुप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४)" in out_r
  assert "- गोमू᳓त्रस्य (*MS*-2)" in out_r
  assert "- आभ्याम् (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२)" in out_r
  assert "- निः-ऋते (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)" in out_r
  assert "- भैः (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)" in out_r
  assert validator.validate_accented_markdown(out_r) == []
  assert st_r["guess_sister_ms"] == 1


def test_pass3_internal_sandhi_surface_normalization_svarita_and_nan():
  from doc_curation.sanskrit.accent import provenance

  class _StubCounter3:
    def __init__(self):
      entries = [
        ("TS", "पशु᳓भ्यः", 12),
        ("TS", "देवा᳓न्", 40),
        ("TS", "ज᳓नम्", 15),
        ("TS", "आ᳓", 1105),
        ("TS", "उत्-अयनी᳓यः", 3),
        ("TS", "श᳓त्रून्", 11),
        ("RV", "श᳓त्रून्", 43),
        ("AV", "ब्राह्मणे᳓भ्यः", 4),
        ("TS", "द᳓क्षिणा", 69),
        ("TS", "आ᳓यूंषि", 8),
        ("VS-M", "कवष्यः᳙", 3),
        ("TS", "अ᳓न्तात्", 5),
        ("TS", "एव᳓", 500),
        ("TS", "अ᳓न्तम्", 12),
        ("TS", "पूत᳓म्", 6),
        ("TS", "धृष्णुव᳓न्", 4),
        ("TS", "गायत्री᳓", 25),
        ("TS", "ब्रह्मवर्चसी᳓", 15),
      ]
      self.exact_counts = {}
      for c, w, n in entries:
        km = provenance.word_to_key_and_marks(w)
        self.exact_counts.setdefault(c, {})[km] = n

  class _StubLexicon3:
    def lookup_form(self, w):
      return {}

    def lookup_stem(self, st):
      if st in ("पूतम्", "धृष्णुवन्"):
        return {("", "U"): {"MW": 1}}
      if st == "गायत्री":
        return {("", "", "U"): {"MW": 1}}
      return {}

    def analyze_morph(self, bare):
      return {"slp": bare, "krt_entries": [], "is_tinanta": False, "is_subanta": bare in ("पूतम्", "धृष्णुवन्")}

  vc = _StubCounter3()
  lex = _StubLexicon3()

  md_splits = (
    "<details><summary>मूलम्</summary>\n\n"
    "ए᳓कविँशत्यरत्निः ऊ᳓र्णम्रदँ च᳓तुर्व्रतस् त्र᳓योदशकपालं न᳓मस्कृतं अ᳓परिश्रित्य "
    "भुवनस्पते पश्रु᳓भ्यो देवाञ्जनमगन्यज्ञः अ᳓बलीयसीँ सं᳓भृततमेना᳓यक्षसे प्र᳓मेतोस् "
    "आ᳓पो देवीर् बृहतीर् कवष्यो᳙ उदयणी᳓यस् ऽन्तादेवान्तमालभते\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- ए᳓कविंशति (*TS*-6)\n"
    "- अ-रत्निः (*TB*-1)\n"
    "- ऊ᳓र्ण (*RV*-1)\n"
    "- म्रदम् (मूल-पाठः)\n"
    "- च᳓तुः (*TS*-2)\n"
    "- व्रतः (मूल-पाठः)\n"
    "- त्र᳓यः (*TS*-81)\n"
    "- दश-कपालम् (*TS*-1)\n"
    "- न᳓मः (*TS*-291)\n"
    "- कृतम् (*RV*-9)\n"
    "- अ᳓परि (*SB-M*-1)\n"
    "- श्रित्य (मूल-पाठः)\n"
    "- भुवनः (मूल-पाठः)\n"
    "- पते (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- पश् (मूल-पाठः)\n"
    "- रु᳓भ्यः (*RV*-0/1)\n"
    "- दे᳓वाञ्जनम् (अनाम्नातम् (अनुमानम्))\n"
    "- अ᳓ब (मूल-पाठः)\n"
    "- लीय (मूल-पाठः)\n"
    "- सीन् (*RV*-52)\n"
    "- सं᳓भृततमे (पादादिः आमन्त्रितम् आद्युदात्तम्, पा॰ ६.१.१९८)\n"
    "- अना᳓ (*TS*-0/34)\n"
    "- यक्ष् (मूल-पाठः)\n"
    "- असे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- प्र᳓ (*TS*-780)\n"
    "- मेतोः (*TB*-2)\n"
    "- देवीः (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, *TS*-13)\n"
    "- बृहतीः (*TS*-2)\n"
    "- कवष् (*TB*-4)\n"
    "- यः᳓ (*TS*-6)\n"
    "- उ (अनुदात्तम्, पा॰ ८.१.१८)\n"
    "- दइ (मूल-पाठः)\n"
    "- अणी᳓यः (अनीयर्, रिति पा॰ ६.१.२१७)\n"
    "- अ᳓न्ता (*TS*-2)\n"
    "- दे᳓वान्तम् (अनाम्नातम् (अनुमानम्))\n"
    "</details>\n"
  )
  out_s, _ = repair_broken_splits_and_dropped_accents(md_splits, counter=vc, corpus_tag="MS")
  assert "- ए᳓कविंशति-अरत्निः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)" in out_s
  assert "- ऊ᳓र्ण-म्रदम् (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)" in out_s
  assert "- च᳓तुर्-व्रतः (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)" in out_s
  assert "- त्र᳓यो-दश-कपालम् (बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१)" in out_s
  assert "- न᳓मस्-कृतम् (गतिरनन्तरः पा॰ ६.२.४९)" in out_s
  assert "- अ᳓-परि-श्रित्य (नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२)" in out_s
  assert "- भुवनस्-पते (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)" in out_s
  assert "- पशु᳓भ्यः (*TS*-12)" in out_s
  assert "- देवा᳓न् (*TS*-40)\n- ज᳓नम् (*TS*-15)" in out_s
  assert "- अ᳓-बलीयसीम् (नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२)" in out_s
  assert "- सं᳓भृततमेन (तमप्, अनुदात्तौ सुप्पितौ पा॰ ३.१.४)\n- आ᳓ (*TS*-1105)\n- यक्षसे (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)" in out_s
  assert "- प्र᳓-मेतोः (तादौ च निति कृत्यतौ पा॰ ६.२.५०)" in out_s
  assert "- बृहतीः (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९, *TS*-2)" in out_s
  assert "- कवष्यः᳙ (*VS-M*-3)" in out_s
  assert "- उत्-अयनी᳓यः (अनीयर्, रिति पा॰ ६.१.२१७, *TS*-3)" in out_s
  assert "- अ᳓न्तात् (*TS*-5)\n- एव᳓ (*TS*-500)\n- अ᳓न्तम् (*TS*-12)" in out_s
  assert validator.validate_accented_markdown(out_s) == []

  md_rec = (
    "<details><summary>मूलम्</summary>\n\n"
    "श᳓त्रूँर् ब्राहमणे᳓भ्यो द᳓क्सिणा आ᳓युँषि संक᳓ष्य ब्रह्मवर्चस्य᳙म् गायत्र्यौ᳙ व्यृ᳙त् अ᳓नुत्पूतम् अ᳓नभिधृष्णुवन्न्\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- श᳓त्रूंर् (मूल-पाठः)\n"
    "- ब्राहमणे᳓भ्यो (मूल-पाठः)\n"
    "- द᳓क्सिणा (मूल-पाठः)\n"
    "- आ᳓युंषि (मूल-पाठः)\n"
    "- संक᳓ष्य (मूल-पाठः)\n"
    "- ब्रह्मवर्चस्य᳙म् (मूल-पाठः)\n"
    "- ब्रह्मवर्चस्याः᳙ (मूल-पाठः)\n"
    "- गायत्र्यौ᳙ (मूल-पाठः)\n"
    "- व्यृ᳙त् (मूल-पाठः)\n"
    "- अ᳓नुत्पूतम् (मूल-पाठः)\n"
    "- अ᳓नभिधृष्णुवन्न् (मूल-पाठः)\n"
    "</details>\n"
  )
  out_r, _ = recover_padapatha_provenance(md_rec, counter=vc, lexicon=lex, corpus_tag="MS")
  assert "- श᳓त्रून् (दीर्घादटि समानपादे पा॰ ८.३.९, *TS*-11, *RV*-43)" in out_r
  assert "- ब्राह्मणे᳓भ्यः (हशि च पा॰ ६.१.११४, *AV*-4)" in out_r
  assert "- द᳓क्षिणा (*TS*-69)" in out_r
  assert "- आ᳓यूंषि (*TS*-8)" in out_r
  assert "- संक᳓ष्य (ल्यप्, लिति पा॰ ६.१.१९३)" in out_r
  assert "- ब्रह्मवर्चस्य᳙म् (तितः स्वरितम् पा॰ ६.१.१८५)" in out_r
  assert "- ब्रह्मवर्चस्याः᳙ (तितः स्वरितम् पा॰ ६.१.१८५)" in out_r
  assert "- गायत्र्यौ᳙ (उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४)" in out_r
  assert "- व्यृ᳙त् (उदात्तस्वरितयोर्यणः स्वरितोऽनुदात्तस्य पा॰ ८.२.४)" in out_r
  assert "- अ᳓न्-उत्पूतम् (नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२)" in out_r
  assert "- अ᳓न्-अभिधृष्णुवन् (ङमो ह्रस्वादचि पा॰ ८.३.३२, नञ्तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.२)" in out_r
  assert validator.validate_accented_markdown(out_r) == []

  # Negative guards caught by corpus dry-run spot-checking:
  # 1. `वि᳓मृधाय` (dative of विमृध) must NOT be misclassified as `ल्यप्` (`-धाय`)
  # 2. `प्र-यच्छते᳓` (upasarga + tiṅanta) must NOT get `समासस्य पा॰ ६.१.२२३`
  # 3. `आ᳓-अकृतासु` (splitter artifact) must NOT get `पा॰ ६.२.१–२`
  # 4. `प᳓श् + रु᳓ष्` maps cleanly to `पशुः᳓` with corpus counts, never empty `()`
  class _GuardCounter:
    def __init__(self):
      self.exact_counts = {
        "TS": {provenance.word_to_key_and_marks("पशुः᳓"): 37},
        "VS-K": {provenance.word_to_key_and_marks("श्लेषः᳙"): 4},
      }

  class _GuardLex:
    def lookup_form(self, w):
      return {}

    def lookup_stem(self, st):
      return {("", "U"): {"MW": 1}} if st in ("यच्छते", "अकृतासु") else {}

    def project_stem_accents(self, w):
      return []

    def analyze_morph(self, bare):
      return {
        "slp": bare,
        "krt_entries": [],
        "is_tinanta": False,
        "is_subanta": True,
      }

  md_guard = (
    "<details><summary>मूलम्</summary>\n\n"
    "विमृधाय प्रयच्छते᳓ आ᳓कृतासु पश्रु᳓ष् श्लेषः\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- वि᳓मृधाय (अनाम्नातम् (अनुमानम्))\n"
    "- प्र-यच्छते᳓ (मूल-पाठः)\n"
    "- आ᳓-अकृतासु (मूल-पाठः)\n"
    "- प᳓श् (*MW*)\n"
    "- रु᳓ष् (*RV*-0/1)\n"
    "- श्ले᳓षः (अनाम्नातम् (अनुमानम्))\n"
    "</details>\n"
  )
  out_g, _ = repair_broken_splits_and_dropped_accents(md_guard, counter=_GuardCounter(), corpus_tag="KS")
  out_g, _ = recover_padapatha_provenance(out_g, counter=_GuardCounter(), lexicon=_GuardLex(), corpus_tag="KS")
  assert "- वि᳓मृधाय (अनाम्नातम् (अनुमानम्))" in out_g
  assert "- प्र-यच्छते᳓ (मूल-पाठः)" in out_g
  assert "- आ᳓-अकृतासु (मूल-पाठः)" in out_g
  assert "- पशुः᳓ (*TS*-37)" in out_g
  assert "()" not in out_g
  assert "- श्ले᳓षः (अनाम्नातम् (अनुमानम्))" in out_g

  # `gati_vashat_8171` must be idempotent (never duplicate `तिङि चोदात्तवति पा॰ ८.१.७१`)
  md_vashat = (
    "<details><summary>मूलम्</summary>\n\nछम्बट् करो᳓ति\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- छम्बट् (तिङि चोदात्तवति पा॰ ८.१.७१)\n"
    "- करो᳓ति (*TS*-10)\n"
    "</details>\n"
  )
  out_v, st_v = repair_broken_splits_and_dropped_accents(md_vashat, counter=_GuardCounter(), corpus_tag="MS")
  assert out_v == md_vashat and st_v == {}


def test_repair_padapatha_document_directories_and_cli(tmp_path, monkeypatch, capsys):
  from doc_curation.sanskrit.accent import provenance, shatapatha_solver

  class _MiniCounter:
    def __init__(self):
      self.exact_counts = {
        "TS": {
          provenance.word_to_key_and_marks("अग्नि᳓म्"): 90,
          provenance.word_to_key_and_marks("श᳓त्रून्"): 11,
        }
      }

    def count(self, word, corpus):
      km = provenance.word_to_key_and_marks(word)
      return self.exact_counts.get(corpus, {}).get(km, 0) if km else 0

  md = (
    "<details><summary>मूलम्</summary>\n\n"
    "अग्नि᳓म् श᳓त्रूँर्\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- अग्निम् (मूल-पाठः)\n"
    "- श᳓त्रूंर् (मूल-पाठः)\n"
    "- च (मूल-पाठः)\n"
    "</details>\n"
    '<div class="js_include" url="/keep.md">\n'
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- श᳓त्रूंर् (मूल-पाठः)\n"
    "</details>\n"
    "</div>\n"
  )
  fp = tmp_path / "mantra.md"
  fp.write_text(md, encoding="utf-8")

  # Document-level pipeline
  doc_out, ops = repair_padapatha_document(md, counter=_MiniCounter(), lexicon=None, corpus_tag="MS", use_vidyut=False)
  assert "- अग्नि᳓म् (*TS*-90)" in doc_out
  assert "- श᳓त्रून् (दीर्घादटि समानपादे पा॰ ८.३.९, *TS*-11)" in doc_out
  assert "- च (अनुदात्तम्, पा॰ ८.१.१८)" in doc_out
  assert '<div class="js_include" url="/keep.md">\n<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- श᳓त्रूंर् (मूल-पाठः)' in doc_out
  assert ops.get("mula_present_accent_restored") == 1
  assert ops.get("mula_corpus") == 1
  assert ops.get("unlic_enclitic_tagged") == 1

  # Batch runner dry-run preserves file on disk and captures unified diff samples
  dry_stats = repair_padapatha_directories(
    [str(tmp_path)],
    corpus_tag="MS",
    counter=_MiniCounter(),
    lexicon=None,
    recover_provenance=True,
    dry_run=True,
    max_diff_samples=5,
    use_vidyut=False,
  )
  assert isinstance(dry_stats, PadapathaRepairStats)
  assert dry_stats.scanned == 1
  assert dry_stats.modified == 1
  assert dry_stats.rejected == 0
  assert dry_stats.before_hard == 0 and dry_stats.after_hard == 0
  assert dry_stats.before_soft > dry_stats.after_soft == 0
  assert len(dry_stats.diff_samples) >= 1
  assert fp.read_text(encoding="utf-8") == md

  # CLI dry-run smoke test (monkeypatched loaders for hermetic speed)
  monkeypatch.setattr(provenance.VedicCorpusCounter, "load_or_build", classmethod(lambda cls: _MiniCounter()))
  monkeypatch.setattr(shatapatha_solver.UnifiedVedicLexicon, "load_or_build", classmethod(lambda cls: None))
  rc = padapatha_fixer.main(["--dir", str(tmp_path), "--corpus-tag", "MS", "--dry-run", "--sample-diffs", "3", "--no-vidyut"])
  assert rc == 0
  out_cli = capsys.readouterr().out
  assert "[DRY-RUN] scanned=1 modified=1 rejected=0" in out_cli
  assert "Sampled diff hunks" in out_cli

  # Batch runner apply writes updated file and is idempotent on second pass
  app_stats = repair_padapatha_directories(
    [str(tmp_path)],
    corpus_tag="MS",
    counter=_MiniCounter(),
    lexicon=None,
    dry_run=False,
    use_vidyut=False,
  )
  assert app_stats.modified == 1 and app_stats.after_hard == 0 and app_stats.after_soft == 0
  assert fp.read_text(encoding="utf-8") == doc_out

  idem_stats = repair_padapatha_directories(
    [str(tmp_path)],
    corpus_tag="MS",
    counter=_MiniCounter(),
    lexicon=None,
    dry_run=False,
    use_vidyut=False,
  )
  assert idem_stats.modified == 0 and idem_stats.after_hard == 0 and idem_stats.after_soft == 0


def test_repair_padapatha_directories_validate_modified_only(tmp_path, monkeypatch):
  from doc_curation.sanskrit.accent import provenance, shatapatha_solver

  class _MiniCounter:
    def __init__(self):
      self.exact_counts = {
        "TS": {
          provenance.word_to_key_and_marks("अग्नि᳓म्"): 10,
          provenance.word_to_key_and_marks("देवाः᳓"): 5,
        }
      }

    def count(self, word, corpus):
      km = provenance.word_to_key_and_marks(word)
      return self.exact_counts.get(corpus, {}).get(km, 0) if km else 0

  unchanged_md = (
    "<details><summary>मूलम्</summary>\n\n"
    "देवाः᳓\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- देवाः᳓ (*TS*-5)\n"
    "</details>\n"
  )
  modified_md = (
    "<details><summary>मूलम्</summary>\n\n"
    "अग्नि᳓म्\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- अग्निम् (मूल-पाठः)\n"
    "</details>\n"
  )
  (tmp_path / "01_unchanged.md").write_text(unchanged_md, encoding="utf-8")
  mod_fp = tmp_path / "02_modified.md"
  mod_fp.write_text(modified_md, encoding="utf-8")

  seen_texts: list[str] = []
  orig_counter = padapatha_fixer._count_padapatha_issues

  def _spy_count(md_text: str) -> tuple[int, int]:
    seen_texts.append(md_text)
    return orig_counter(md_text)

  monkeypatch.setattr(padapatha_fixer, "_count_padapatha_issues", _spy_count)

  stats = repair_padapatha_directories(
    [str(tmp_path)],
    corpus_tag="MS",
    counter=_MiniCounter(),
    lexicon=None,
    validate_gate=True,
    validate_modified_only=True,
    dry_run=True,
    use_vidyut=False,
  )
  assert stats.scanned == 2
  assert stats.modified == 1
  assert stats.rejected == 0
  assert stats.before_hard == 0 and stats.after_hard == 0
  assert stats.before_soft == 2 and stats.after_soft == 0
  # Unchanged file never passed to _count_padapatha_issues; modified file checked before + after.
  assert len(seen_texts) == 2
  assert all(unchanged_md != t for t in seen_texts)
  assert seen_texts[0] == modified_md
  assert "- अग्नि᳓म् (*TS*-10)" in seen_texts[1]
  assert mod_fp.read_text(encoding="utf-8") == modified_md

  # Non-regression gate is still enforced on modified files (hard regression & unbalanced details).
  seen_texts.clear()
  reg_dir = tmp_path / "reg"
  reg_dir.mkdir()
  (reg_dir / "01_unchanged.md").write_text(unchanged_md, encoding="utf-8")
  reg_fp = reg_dir / "02_regressed.md"
  reg_fp.write_text(unchanged_md, encoding="utf-8")

  def _bad_repair(md_text: str, **kwargs):
    if "- देवाः᳓ (*TS*-5)" in md_text and kwargs.get("path", "").endswith("02_regressed.md"):
      # Inject an unaccented noun (hard validator failure)
      return md_text.replace("- देवाः᳓ (*TS*-5)", "- देवाः (*TS*-5)"), {"mock_reg": 1}
    return md_text, {}

  monkeypatch.setattr(padapatha_fixer, "repair_padapatha_document", _bad_repair)
  reg_stats = repair_padapatha_directories(
    [str(reg_dir)],
    corpus_tag="MS",
    counter=_MiniCounter(),
    lexicon=None,
    validate_gate=True,
    validate_modified_only=True,
    dry_run=False,
    use_vidyut=False,
  )
  assert reg_stats.scanned == 2
  assert reg_stats.modified == 0
  assert reg_stats.rejected == 1
  assert reg_stats.before_hard == 0 and reg_stats.after_hard == 0
  assert len(seen_texts) == 2
  assert any(w.startswith("REGRESSION ") for w in reg_stats.warnings)
  assert reg_fp.read_text(encoding="utf-8") == unchanged_md

  # Unbalanced <details> guard is also preserved when validate_modified_only=True.
  seen_texts.clear()
  unbal_dir = tmp_path / "unbal"
  unbal_dir.mkdir()
  (unbal_dir / "01_unchanged.md").write_text(unchanged_md, encoding="utf-8")
  unbal_fp = unbal_dir / "02_unbal.md"
  unbal_fp.write_text(unchanged_md, encoding="utf-8")

  def _unbal_repair(md_text: str, **kwargs):
    if kwargs.get("path", "").endswith("02_unbal.md"):
      return md_text + "\n</details>\n", {"mock_unbal": 1}
    return md_text, {}

  monkeypatch.setattr(padapatha_fixer, "repair_padapatha_document", _unbal_repair)
  unbal_stats = repair_padapatha_directories(
    [str(unbal_dir)],
    corpus_tag="MS",
    counter=_MiniCounter(),
    lexicon=None,
    validate_gate=True,
    validate_modified_only=True,
    dry_run=False,
    use_vidyut=False,
  )
  assert unbal_stats.scanned == 2
  assert unbal_stats.modified == 0
  assert unbal_stats.rejected == 1
  assert unbal_stats.unbalanced_hits == 1
  assert len(seen_texts) == 1  # before-count computed once for 02_unbal.md; after-count skipped on UNBALANCED
  assert any(w.startswith("UNBALANCED ") for w in unbal_stats.warnings)
  assert unbal_fp.read_text(encoding="utf-8") == unchanged_md

  # CLI --validate-modified-only wires through to repair_padapatha_directories.
  captured_kwargs: dict[str, object] = {}

  def _stub_dirs(dirs, **kwargs):
    captured_kwargs.update(kwargs)
    return PadapathaRepairStats()

  monkeypatch.setattr(provenance.VedicCorpusCounter, "load_or_build", classmethod(lambda cls: _MiniCounter()))
  monkeypatch.setattr(shatapatha_solver.UnifiedVedicLexicon, "load_or_build", classmethod(lambda cls: None))
  monkeypatch.setattr(padapatha_fixer, "repair_padapatha_directories", _stub_dirs)
  rc = padapatha_fixer.main(["--dir", str(tmp_path), "--validate-modified-only", "--dry-run"])
  assert rc == 0
  assert captured_kwargs["validate_gate"] is True
  assert captured_kwargs["validate_modified_only"] is True


def test_block_shAkha_exclusion_avakan_barsvaih_chasmin_and_stem_counts():
  from doc_curation.sanskrit.accent import provenance

  class _StemCounter:
    def __init__(self):
      self.exact_counts = {
        "TS": {
          provenance.word_to_key_and_marks("अ᳓वकान्"): 2,
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 12,
          provenance.word_to_key_and_marks("च"): 1411,
          provenance.word_to_key_and_marks("अस्मि᳓न्"): 74,
        },
        "RV": {
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 3,
          provenance.word_to_key_and_marks("च"): 1096,
          provenance.word_to_key_and_marks("अस्मि᳓न्"): 76,
        },
        "TB": {
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 0,
        },
        "AV": {
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 13,
        },
        "SB-M": {
          provenance.word_to_key_and_marks("अ᳓वकान्"): 1,
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 10,
        },
        "SB-K": {
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 10,
        },
        "VS-M": {
          provenance.word_to_key_and_marks("कवष्यः᳙"): 3,
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 6,
        },
        "VS-K": {
          provenance.word_to_key_and_marks("कवष्यः᳙"): 3,
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 6,
        },
        "KS": {
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 4,
        },
        "MS": {
          provenance.word_to_key_and_marks("स्वै᳙"): 1,
          provenance.word_to_key_and_marks("अप्सर᳓सः"): 5,
        },
      }
      self._stem_totals = {
        ("अ᳓वकान्", "TS"): (2, 6),
        ("अ᳓वकान्", "SB-M"): (1, 17),
        ("अप्सर᳓सः", "TS"): (12, 19),
        ("अप्सर᳓सः", "RV"): (3, 4),
        ("अप्सर᳓सः", "TB"): (0, 1),
        ("अप्सर᳓सः", "AV"): (13, 20),
        ("अप्सर᳓सः", "SB-M"): (10, 21),
        ("अप्सर᳓सः", "SB-K"): (10, 21),
        ("अप्सर᳓सः", "VS-M"): (6, 12),
        ("अप्सर᳓सः", "VS-K"): (6, 6),
        ("अप्सर᳓सः", "KS"): (4, 4),
        ("अप्सर᳓सः", "MS"): (5, 10),
        ("अस्मि᳓न्", "TS"): (74, 965),
        ("अस्मि᳓न्", "RV"): (76, 1247),
      }

    def count(self, word, corpus):
      km = provenance.word_to_key_and_marks(word)
      return self.exact_counts.get(corpus, {}).get(km, 0) if km else 0

    def count_with_stem(self, word, corpus, *, allow_stem=True):
      if allow_stem and (word, corpus) in self._stem_totals:
        return self._stem_totals[(word, corpus)]
      m = self.count(word, corpus)
      return m, m

  # 1. Qualified block headers exclude their own śākhā (मैत्रायणीयम् -> MS, काठकम् -> KS),
  #    while fixing अ᳓व + कान् -> अ᳓वकान्, बः + स्वै᳙ -> बर्स्वैः᳙, and कवष् + यः᳓ -> कवष्यः᳙.
  md_vs = (
    "<details><summary>मूलम् - मैत्रायणीयम्</summary>\n\n"
    "अ᳓वकान् मृ᳓दं बर्स्वै᳙ * स्तेगा᳓न्\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - मैत्रायणीयम्)</summary>\n\n"
    "- अ᳓व (*TS*-497)\n"
    "- कान् (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- बः (अपादादिः आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- स्वै᳙ (मूल-पाठः)\n"
    "</details>\n\n"
    "<details><summary>मूलम् - काठकम्</summary>\n\n"
    "कवष्यो न\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>\n\n"
    "- कव᳓ष् (*MW*)\n"
    "- यः᳓ (*TS*-687)\n"
    "</details>\n"
  )
  out_vs, st_vs = repair_padapatha_document(
    md_vs, counter=_StemCounter(), lexicon=None, corpus_tag="VS-M", use_vidyut=False
  )
  assert "- अ᳓वकान् (*TS*-2/6, *SB-M*-1/17)" in out_vs
  assert "- बर्स्वैः᳙ (*MW*, दयानन्द-पदपाठः बर्स्वैः᳙)" in out_vs
  assert "*MS*-1" not in out_vs  # मैत्रायणीयम् block must not self-cite *MS*
  assert "- कवष्यः᳙ (*VS-M*-3, *VS-K*-3)" in out_vs  # काठकम् block excludes KS, not VS-M
  assert st_vs["pair_fix_avakan"] == 1
  assert st_vs["pair_fix_barsvaih"] == 1
  assert st_vs["pair_fix_kavasyah"] == 1
  assert validator.validate_accented_markdown(out_vs) == []
  assert repair_padapatha_document(out_vs, counter=_StemCounter(), lexicon=None, corpus_tag="VS-M", use_vidyut=False)[0] == out_vs

  # 2. चास्मिं᳓ल् splits cleanly across line-wrapped hyphen in मूलम्, and dropped_acc_unacc_mula preserves M/N stem counts.
  md_psk = (
    "<details><summary>मूलम् (GR)</summary>\n\n"
    "जीवाश् च-  \n"
    "-अस्मिंल् लोके अप्सरसः ।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n"
    "- चास्मिं᳓ल् (फिषोऽन्त उदात्तः फि॰ १.१, *MS*-2)\n"
    "- अप्सरसः (*TS*-12/19, *RV*-3/4, *TB*-0/1, *AV*-13/20, *SB-M*-10/21, *SB-K*-10/21, *VS-M*-6/12, *VS-K*-6, *KS*-4, *MS*-5/10)\n"
    "</details>\n"
  )
  out_psk, st_psk = repair_padapatha_document(
    md_psk, counter=_StemCounter(), lexicon=None, corpus_tag="", use_vidyut=False
  )
  assert "- च (अनुदात्तम्, पा॰ ८.१.१८, *TS*-1411, *RV*-1096)" in out_psk
  assert "- अस्मि᳓न् (तोरलि पा॰ ८.४.६०, फिषोऽन्त उदात्तः फि॰ १.१, *TS*-74/965, *RV*-76/1247)" in out_psk
  assert "- अप्सर᳓सः (*TS*-12/19, *RV*-3/4, *TB*-0/1, *AV*-13/20, *SB-M*-10/21, *SB-K*-10/21, *VS-M*-6/12, *VS-K*-6, *KS*-4, *MS*-5/10)" in out_psk
  assert st_psk["tok_fix_chasmin"] == 1
  assert st_psk["dropped_acc_unacc_mula"] == 1
  assert validator.validate_accented_markdown(out_psk) == []
  assert repair_padapatha_document(out_psk, counter=_StemCounter(), lexicon=None, corpus_tag="", use_vidyut=False)[0] == out_psk




