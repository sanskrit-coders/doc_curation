"""Unit tests for :mod:`doc_curation.sanskrit.accent.padapatha_fixer`."""
from __future__ import annotations

from doc_curation.sanskrit.accent import (
  SAFE_UNLIC_VOCATIVES,
  auditor,
  find_mula_accent_on_word,
  recover_padapatha_provenance,
  repair_abhinihita_te_svarita,
  repair_amredita_bullets,
  repair_asya_tinanta_misapplied,
  repair_broken_splits_and_dropped_accents,
  repair_non_initial_accented_vocatives,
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



