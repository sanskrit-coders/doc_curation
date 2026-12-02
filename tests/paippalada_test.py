"""Tests for Atharvaveda Paippalāda preparation, cross-corpus dedup helpers, and sandhi/ellipsis cleanup."""
from __future__ import annotations

from pathlib import Path

import pytest

from doc_curation.sanskrit.accent.shatapatha_solver import (
  default_data_available,
  vidyut_kosha_available,
)
from doc_curation_projects.veda.atharva.paippalaadam.dedup import (
  _self_repeat_key,
  run_paippalada_dedup,
)
from doc_curation_projects.veda.atharva.paippalaadam.padapatha_accent import (
  _upsert_local_padapatha,
  run_paippalada_padapatha_and_accent,
  solve_avp_mantra,
)
from doc_curation_projects.veda.atharva.paippalaadam.prepare import (
  clean_gretil_vp_text,
  contract_gretil_line_hyphens,
  expand_paippalada_ellipses,
  prepare_paippalada_corpus,
)
from doc_curation_projects.veda.dedup import cascade
from doc_curation_projects.veda.dedup.commentary_merger import (
  _disambiguate_incoming_entry,
  merge_tika_additions,
  qualify_cross_corpus_sarva_tika,
)
from doc_curation_projects.veda.dedup.matcher import (
  InvertedVedaIndex,
  TargetEntry,
  classify_unit_kind,
)
from doc_curation_projects.veda.dedup.targets import VedaCorpusSpec, load_corpus_specs
from doc_curation_projects.veda.yajuH.vaajasaneyi.dedup.norm import normalize_phonetic

# Solver tests below assert on corpus-derived accents/counts and need the local
# Vedic checkouts (a clean CI checkout has no local Sanskrit data).
needs_local_data = pytest.mark.skipif(
  not (default_data_available() and vidyut_kosha_available()),
  reason="indic-dict padasvara lexica / VS corpus / vidyut.kosha not installed locally",
)


def test_contract_gretil_line_hyphens_and_typos():
  raw = (
    "अभिवृत्तः सपत्ना-  \n"
    "-अभि या नो अरातयः ।\n"
    "+++(PSK 20.1.1)+++प्रथमा-  \n"
    "-इदं नम +ऽस्तु ?विनशः? ॥"
  )
  cleaned = clean_gretil_vp_text(raw)
  assert "सपत्नाभि या नो अरातयः" in cleaned
  assert "प्रथमेदं" in cleaned
  assert "PSK" not in cleaned
  assert "+" not in cleaned
  assert "?" not in cleaned
  assert "विनशः" in cleaned

  assert "दुहानर्तस्य" in contract_gretil_line_hyphens("पयो दुहाना-  \n-र्तस्य नाभिर्")
  assert "तिष्ठतु" in clean_gretil_vp_text("अभि तिष्ट्ःअतु हरसा ॥")
  assert "स्थाग्नयश् च ॥" in clean_gretil_vp_text("परिचित स्थ्- +++(stha)+++  \n-आग्नयश् च ॥ प्रपाठक ॥")
  assert "वाराच् चर" in clean_gretil_vp_text("भ्रूणघ्नोविरिवारा(च्) चर ॥")


def test_expand_paippalada_ellipses_prefixes_and_same_sukta():
  raw = {
    (2, 86, 1): "प्राचीं दिशम् आस्थाम्  \nअग्निर् मावत्व् ओजसे बलाय  \nदिशां प्रियो भूयासम् ।  \nअनमित्रा मे दिशो भवन्तु घृतप्रतीकाः ॥",
    (2, 86, 2): "दक्षिणां दिशम् आस्थाम्  \nइन्द्रो मावत्व् ओजसे बलाय (…) ॥ +++(see 1bcd)+++",
    (4, 8, 1): "अग्नी रक्षोहा तिग्मस् तिग्मशृङ्ग ऋषिर् आर्षेयः ।  \nप्रत्यक् प्रतिहरणेन ॥",
    (4, 8, 2): "इन्द्रो रक्षोहा (…) ॥",
    (1, 84, 1): "यत् ते चतस्रः प्रदिशो  \nमनो जगाम दूरकम् ।  \nतत् त आ वर्तयामसि ॥",
    (1, 84, 2): "यत् ते भूमिम्  \nमनः (…) ॥ +++(see 1bc)+++",
  }
  xml_by_stanza = {
    (2, 86, 1): [
      ("a", "प्राचीं दिशम् आस्थाम्", ""),
      ("b", "अग्निर् मावत्व् ओजसे बलाय", ""),
      ("c", "दिशां प्रियो भूयासम् ।", ""),
      ("d", "अनमित्रा मे दिशो भवन्तु घृतप्रतीकाः ॥", ""),
    ],
    (1, 84, 1): [
      ("a", "यत् ते चतस्रः प्रदिशो", ""),
      ("b", "मनो जगाम दूरकम् ।", ""),
      ("c", "तत् त आ वर्तयामसि ॥", ""),
    ],
  }
  xml_by_id = {(k, s, v, p): (d, n) for (k, s, v), rows in xml_by_stanza.items() for p, d, n in rows}

  exp, _stats, unres = expand_paippalada_ellipses(raw, xml_by_stanza, xml_by_id)
  assert unres == []
  assert "इन्द्रो मावत्व् ओजसे बलाय" in exp[(2, 86, 2)]
  assert "दिशां प्रियो भूयासम् ।  \nअनमित्रा मे दिशो" in exp[(2, 86, 2)]
  assert "इन्द्रो रक्षोहा तिग्मस् तिग्मशृङ्ग" in exp[(4, 8, 2)]
  assert "मनो मनः" not in exp[(1, 84, 2)] and "मनः जगाम दूरकम्" in exp[(1, 84, 2)]
  assert "तत् त आ वर्तयामसि" in exp[(1, 84, 2)]


def test_avp_spec_commentary_disambiguation_and_avagraha_matcher():
  specs = load_corpus_specs()
  assert "AV-P" in specs
  avp = specs["AV-P"]
  rv = specs["RV"]

  assert _disambiguate_incoming_entry(
    "मूलम् (GR)", "शं नः", avp, rv, {"मूलम् - शाकलम्": ["शं॒ नः॑"]}, is_exact_reading=False
  ) == ("मूलम् - पैप्पलादम् (GR)", "शं नः")
  assert _disambiguate_incoming_entry(
    "मूलम् (GR)", "शं नः", avp, rv, {"मूलम् - शाकलम्": ["शं॒ नः॑"]}, is_exact_reading=True
  ) is None

  sarva = "<details><summary>सर्वाष् टीकाः</summary>\n\n<details><summary>मूलम् (GR)</summary>\n\nx\n</details>\n</details>"
  q = qualify_cross_corpus_sarva_tika(
    sarva,
    src_url="/vedAH/atharva/paippalAdam/saMhitA/Rk/sarvASh_TIkAH/01/01.md",
    caller_fp=Path("/home/vvasuki/gitland/vishvAsa/vedAH/content/atharva/shaunakam/rUDha-saMhitA/sarva-prastutiH/01/001.md"),
  )
  assert "<summary>मूलम् - पैप्पलादम् (GR)</summary>" in q

  # Leading avagraha line in chandas metric classification must never raise ValueError.
  kind = classify_unit_kind(
    "मूर्ध्नो देवस्य बृहतो  \nऽंशवः सप्त सप्ततीः ।  \nराज्ञः सोमस्याजायन्त  \nजातस्य पुरुषाद् अधि ॥",
    default_brahmana=True,
  )
  assert kind == "rk"


def test_prepare_paippalada_corpus_isolated(tmp_path):
  hugo = tmp_path / "vishvAsa"
  saMhitA_static = hugo / "vedAH" / "static" / "atharva" / "paippalAdam" / "saMhitA"
  saMhitA_content = hugo / "vedAH" / "content" / "atharva" / "paippalAdam" / "saMhitA" / "sarva-prastutiH"
  deva_content = hugo / "devaH" / "content" / "AryaH"

  # 1. Single-caller mantra 01/001/01 (with mUlam + blank sarvASh_TIkAH)
  rel1 = "01/001/01_shaM_no.md"
  for sub, body in [
    ("vishvAsa-prastutiH", "+++\ntitle = \"01\"\n+++\n\nशं नो देवीर् अभिष्टय-  \n-आपो भवन्तु पीतये ।  \nशं योर् अभि स्रवन्तु नः ॥\n"),
    ("mUlam", "+++\ntitle = \"01\"\n+++\n\n<details><summary>मूलम् (GR)</summary>\n\nशं नो देवीर् अभिष्टय-  \n-आपो भवन्तु पीतये ।  \nशं योर् अभि स्रवन्तु नः ॥\n</details>\n"),
    ("sarvASh_TIkAH", "+++\ntitle = \"01\"\n+++\n\n"),
  ]:
    fp = saMhitA_static / sub / rel1
    fp.parent.mkdir(parents=True, exist_ok=True)
    fp.write_text(body, encoding="utf-8")

  # 2. Multi-caller mantra 01/001/02 with manual accent in VP
  rel2 = "01/001/02_manual.md"
  for sub, body in [
    ("vishvAsa-prastutiH", "+++\ntitle = \"02\"\n+++\n\nआपः᳓ पृणीत भेषजम्  \nवरूथं तन्वे मम ॥\n"),
    ("mUlam", "+++\ntitle = \"02\"\n+++\n\n<details><summary>मूलम् (GR)</summary>\n\nआपः पृणीत भेषजम्  \nवरूथं तन्वे मम ॥\n</details>\n"),
    ("sarvASh_TIkAH", "+++\ntitle = \"02\"\n+++\n\n"),
  ]:
    fp = saMhitA_static / sub / rel2
    fp.parent.mkdir(parents=True, exist_ok=True)
    fp.write_text(body, encoding="utf-8")

  sukta_fp = saMhitA_content / "01" / "001.md"
  sukta_fp.parent.mkdir(parents=True, exist_ok=True)
  sukta_fp.write_text(
    '+++\ntitle = "001"\n+++\n\n'
    '<div class="js_include" newlevelforh1="6" title="सर्वाष् टीकाः" unfilled '
    'url="/vedAH/atharva/paippalAdam/saMhitA/sarvASh_TIkAH/01/001/_index.md">\n'
    '<details open><summary><h2>सर्वाष् टीकाः ...{Loading}...</h2></summary>\n</details>\n</div>\n\n'
    '## 01\n'
    '<div class="js_include" newlevelforh1="6" title="विश्वास-प्रस्तुतिः" unfilled '
    'url="/vedAH/atharva/paippalAdam/saMhitA/vishvAsa-prastutiH/01/001/01_shaM_no.md"></div>\n'
    '<div class="js_include collapsed" newlevelforh1="6" title="मूलम्" unfilled '
    'url="/vedAH/atharva/paippalAdam/saMhitA/mUlam/01/001/01_shaM_no.md"></div>\n'
    '<div class="js_include collapsed" newlevelforh1="6" title="सर्वाष् टीकाः" unfilled '
    'url="/vedAH/atharva/paippalAdam/saMhitA/sarvASh_TIkAH/01/001/01_shaM_no.md"></div>\n\n'
    '## 02\n'
    '<div class="js_include" newlevelforh1="6" title="विश्वास-प्रस्तुतिः" unfilled '
    'url="/vedAH/atharva/paippalAdam/saMhitA/vishvAsa-prastutiH/01/001/02_manual.md"></div>\n'
    '<div class="js_include collapsed" newlevelforh1="6" title="मूलम्" unfilled '
    'url="/vedAH/atharva/paippalAdam/saMhitA/mUlam/01/001/02_manual.md"></div>\n'
    '<div class="js_include collapsed" newlevelforh1="6" title="सर्वाष् टीकाः" unfilled '
    'url="/vedAH/atharva/paippalAdam/saMhitA/sarvASh_TIkAH/01/001/02_manual.md"></div>\n',
    encoding="utf-8",
  )

  deva_caller = deva_content / "caller.md"
  deva_caller.parent.mkdir(parents=True, exist_ok=True)
  deva_caller.write_text(
    '+++\ntitle = "caller"\n+++\n\n'
    '<div class="js_include" newlevelforh1="4" title="विश्वास-प्रस्तुतिः" '
    'url="/vedAH/atharva/paippalAdam/saMhitA/vishvAsa-prastutiH/01/001/02_manual.md">\n'
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nstale\n</details>\n</div>\n',
    encoding="utf-8",
  )

  stats = prepare_paippalada_corpus(
    hugo_base_dir=hugo,
    xml_path=tmp_path / "missing.xml",
    wiki_dir=tmp_path / "missing_wiki",
    scan_roots=[saMhitA_content, saMhitA_static, deva_content],
    dry_run=False,
  )
  assert stats["inlined_mantras"] == 1
  assert stats["moved_multi_caller"] == 1
  assert stats["manual_vp_preserved"] == 1

  out_sukta = sukta_fp.read_text(encoding="utf-8")
  assert "01/001/_index.md" not in out_sukta
  assert "अभिष्टयापो" in out_sukta
  assert "</details>\n\n<details><summary>सर्वाष् टीकाः</summary>" in out_sukta
  assert "<details open><summary>विश्वास-प्रस्तुतिः - ऋक्</summary>" in out_sukta
  assert "/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH/01/001/02_manual.md" in out_sukta
  assert not (saMhitA_static / "mUlam").exists()
  assert not (saMhitA_static / "vishvAsa-prastutiH" / rel1).exists()
  assert (saMhitA_static / "Rk" / "vishvAsa-prastutiH" / rel2).is_file()

  out_deva = deva_caller.read_text(encoding="utf-8")
  assert "/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH/01/001/02_manual.md" in out_deva
  assert "आपः᳓ पृणीत भेषजम्" in out_deva


def test_merge_tika_additions_avp_to_av_and_rv():
  specs = load_corpus_specs()
  avp, av, rv = specs["AV-P"], specs["AV"], specs["RV"]
  target_av = (
    "+++\ntitle = \"01\"\n+++\n\n"
    "<details><summary>Whitney</summary>\n\nEnglish text\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nशं नो॒ दे॒वीर॒भिष्ट॑ये\n</details>\n\n"
    "<details><summary>सायण-टीका</summary>\n\ncommentary\n</details>\n"
  )
  merged = merge_tika_additions(
    target_av,
    av,
    [(
      avp,
      False,
      [
        ("मूलम् (GR)", "शं नो देवीर् अभिष्टय"),
        ("पद-पाठः (यान्त्रिकः)", "शम् । नः । देवीः᳙ । अभिष्ट᳓ये ।"),
      ],
      "/tmp/avp.md",
    )],
  )
  assert "<summary>मूलम् - शौनकम्</summary>" in merged
  assert "<summary>मूलम् - पैप्पलादम् (GR)</summary>" in merged
  assert "<summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>" in merged
  assert merged.index("मूलम् - शौनकम्") < merged.index("मूलम् - पैप्पलादम् (GR)")
  assert merged.index("मूलम् - पैप्पलादम् (GR)") < merged.index("पद-पाठः (यान्त्रिकः - पैप्पलादम्)")
  assert merged.index("पद-पाठः (यान्त्रिकः - पैप्पलादम्)") < merged.index("सायण-टीका")

  target_rv = (
    "+++\ntitle = \"05\"\n+++\n\n"
    "<details><summary>Griffith</summary>\n\nEnglish text\n</details>\n\n"
    "<details><summary>मूलम् - शाकलम्</summary>\n\nपु᳓नर् नः पित᳓रो म᳓नो\n</details>\n\n"
    "<details><summary>सायण-टीका</summary>\n\ncommentary\n</details>\n"
  )
  merged_rv = merge_tika_additions(
    target_rv,
    rv,
    [(
      avp,
      False,
      [("पद-पाठः (यान्त्रिकः - पैप्पलादम्)", "- पु᳓नः (*RV*-1)\n- नः (*RV*-1)")],
      "/tmp/avp_19_024_12.md",
    )],
  )
  assert "<summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>" in merged_rv
  assert merged_rv.index("मूलम् - शाकलम्") < merged_rv.index("पद-पाठः (यान्त्रिकः - पैप्पलादम्)")
  assert merged_rv.index("पद-पाठः (यान्त्रिकः - पैप्पलादम्)") < merged_rv.index("सायण-टीका")


def test_matcher_avp_trust_cons():
  rv_vp = "शं नो᳓ देवी᳓र् अभि᳓ष्टय आपो᳓ भवन्तु पीत᳓ये । शं योर् अभि᳓ स्रवन्तु नः ॥"
  rv_pb = normalize_phonetic(rv_vp, include_accents=False, fold_orthography=True)
  rv_ent = TargetEntry(
    corpus="RV",
    kind="rk_2part",
    rel="10/009/04.md",
    vp=rv_vp,
    pb=rv_pb,
    vp_path="/tmp/rv_vp.md",
    sarva_path="/tmp/rv_sv.md",
    vp_url="/vedAH_Rk/shAkalam/saMhitA/Rk/vishvAsa-prastutiH/10/009/04.md",
    sarva_url="/vedAH_Rk/shAkalam/saMhitA/Rk/sarvASh_TIkAH/10/009/04.md",
    is_yantra_svara=False,
  )
  yantra_target = TargetEntry(
    corpus="AV",
    kind="rk_2part",
    rel="01/006/01.md",
    vp=rv_vp,
    pb=rv_pb,
    vp_path="/tmp/av_vp.md",
    sarva_path="/tmp/av_sv.md",
    vp_url="/vedAH/atharva/shaunakam/u/vp.md",
    sarva_url="/vedAH/atharva/shaunakam/u/sv.md",
    is_yantra_svara=True,
  )

  # Unaccented, non-bold AV-P block matches non-yantra RV verbatim on consonant/vowel skeleton.
  idx_rv = InvertedVedaIndex([rv_ent], corpus_priority=("RV", "AV"))
  clean_vp = "शं नो देवीर् अभिष्टय आपो भवन्तु पीतये । शं योर् अभि स्रवन्तु नः ॥"
  res_clean = idx_rv.find_best(clean_vp, src_summary="विश्वास-प्रस्तुतिः - ऋक्", src_corpus="AV-P", src_rel="01/001/01.md")
  assert res_clean is not None and res_clean[2] is True

  # Manual US accents or **bold** emphasis do NOT blindly treat bare equality as exact match.
  bold_vp = "**शं** नो देवीर् अभिष्टय आपो भवन्तु पीतये । शं योर् अभि स्रवन्तु नः ॥"
  res_bold = idx_rv.find_best(bold_vp, src_summary="विश्वास-प्रस्तुतिः - ऋक्", src_corpus="AV-P", src_rel="01/001/01.md")
  assert res_bold is not None and res_bold[2] is False

  # Target marked (यन्त्र-स्वरः) also never promotes unaccented AV-P as an exact accented match.
  idx_yantra = InvertedVedaIndex([yantra_target], corpus_priority=("AV",))
  res_yantra = idx_yantra.find_best(clean_vp, src_summary="विश्वास-प्रस्तुतिः - ऋक्", src_corpus="AV-P", src_rel="01/001/01.md")
  assert res_yantra is not None and res_yantra[2] is False


def _make_inline_mantra(heading: str, vp_text: str, gr_text: str = "") -> str:
  gr = gr_text or vp_text
  return (
    f"## {heading}\n\n"
    f"<details open><summary>विश्वास-प्रस्तुतिः - ऋक्</summary>\n\n{vp_text}\n</details>\n\n"
    f"<details><summary>सर्वाष् टीकाः</summary>\n\n"
    f"<details><summary>मूलम् (GR)</summary>\n\n{gr}\n</details>\n</details>\n"
  )


def test_dedup_paippalada_cross_and_self_repeat_isolated(tmp_path, monkeypatch):
  hugo = tmp_path / "vishvAsa"

  rv_vp = hugo / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "Rk" / "vishvAsa-prastutiH" / "10" / "009" / "04.md"
  rv_sv = hugo / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "Rk" / "sarvASh_TIkAH" / "10" / "009" / "04.md"
  rv_vp.parent.mkdir(parents=True, exist_ok=True)
  rv_sv.parent.mkdir(parents=True, exist_ok=True)
  rv_vp.write_text('+++\ntitle = "04"\n+++\n\nशं नो᳓ देवी᳓र् अभि᳓ष्टय  \nआपो᳓ भवन्तु पीत᳓ये ।  \nशं योर् अभि᳓ स्रवन्तु नः ॥\n', encoding="utf-8")
  rv_sv.write_text('+++\ntitle = "04"\n+++\n\n<details><summary>मूलम् - शाकलम्</summary>\n\nशं नो᳓ देवी᳓र् अभि᳓ष्टय  \nआपो᳓ भवन्तु पीत᳓ये ।  \nशं योर् अभि᳓ स्रवन्तु नः ॥\n</details>\n', encoding="utf-8")

  av_vp = hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "vishvAsa-prastutiH" / "01" / "002" / "01.md"
  av_sv = hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "sarvASh_TIkAH" / "01" / "002" / "01.md"
  av_vp.parent.mkdir(parents=True, exist_ok=True)
  av_sv.parent.mkdir(parents=True, exist_ok=True)
  av_vp.write_text('+++\ntitle = "01"\n+++\n\nविद्मा᳓ श᳓रस्य पित᳓रं  \nपर्ज᳓न्यं भूरि᳓धायसम् ।  \nविद्मो᳓ ष्वस्य मात᳓रम् ॥\n', encoding="utf-8")
  av_sv.write_text('+++\ntitle = "01"\n+++\n\n<details><summary>मूलम्</summary>\n\nविद्मा᳓ श᳓रस्य पित᳓रं  \nपर्ज᳓न्यं भूरि᳓धायसम् ।  \nविद्मो᳓ ष्वस्य मात᳓रम् ॥\n</details>\n', encoding="utf-8")

  avp_content = hugo / "vedAH" / "content" / "atharva" / "paippalAdam" / "saMhitA" / "sarva-prastutiH"
  avp_static = hugo / "vedAH" / "static" / "atharva" / "paippalAdam" / "saMhitA"
  (avp_content / "01").mkdir(parents=True, exist_ok=True)
  (avp_content / "02").mkdir(parents=True, exist_ok=True)

  local_rep = "अग्न आ याहि वीतये  \nगृणानो हव्यदातये ।  \nनि होता सत्सि बर्हिषि ॥"
  manual_rep = "अग्न᳓ आ याहि वीत᳓ये  \nगृणा᳓नो हव्यदा᳓तये ।  \nनि होता᳓ सत्सि बर्हि᳓षि ॥"
  lacuna_rep = "अभि त्वोर्न (…)"

  s1 = avp_content / "01" / "001.md"
  s1.write_text(
    '+++\ntitle = "001"\n+++\n\n'
    + _make_inline_mantra("01 exact RV", "शं नो देवीर् अभिष्टय  \nआपो भवन्तु पीतये ।  \nशं योर् अभि स्रवन्तु नः ॥")
    + "\n"
    + _make_inline_mantra("02 variant AV", "विद्मा शस्य पितरं  \nपर्जन्यं भूरिधायसम् ।  \nविद्मो ष्वस्य मातरम् ॥")
    + "\n"
    + _make_inline_mantra("03 self repeat A", local_rep)
    + "\n"
    + _make_inline_mantra("04 self repeat same file", local_rep)
    + "\n"
    + _make_inline_mantra("05 manual accented", manual_rep)
    + "\n"
    + _make_inline_mantra("06 lacuna", lacuna_rep),
    encoding="utf-8",
  )

  s2 = avp_content / "02" / "001.md"
  s2.write_text(
    '+++\ntitle = "001"\n+++\n\n'
    + _make_inline_mantra("01 self repeat B", local_rep, "अग्न आ याहि वीतये  \nगृणानो हव्यदातये ।  \nनि होता सत्सि बर्हिषि ॥ +++(note)+++")
    + "\n"
    + _make_inline_mantra("02 lacuna 2", lacuna_rep),
    encoding="utf-8",
  )

  mock_specs = {
    "RV": VedaCorpusSpec(
      name="RV", shAkha_label="शाकलम्", pada_label="पद-पाठः", sayana_variant_label="सायणः (शाकलः)",
      has_two_part_rk=True,
      vp_dir=hugo / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "Rk" / "vishvAsa-prastutiH",
      sarva_dir=hugo / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "Rk" / "sarvASh_TIkAH",
      vp_url_prefix="/vedAH_Rk/shAkalam/saMhitA/Rk/vishvAsa-prastutiH",
      sarva_url_prefix="/vedAH_Rk/shAkalam/saMhitA/Rk/sarvASh_TIkAH",
      heading_level=6,
    ),
    "AV": VedaCorpusSpec(
      name="AV", shAkha_label="शौनकम्", pada_label="पदपाठः", sayana_variant_label="सायण-टीका (शौनकीया)",
      has_two_part_rk=True,
      vp_dir=hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "vishvAsa-prastutiH",
      sarva_dir=hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "sarvASh_TIkAH",
      vp_url_prefix="/vedAH/atharva/shaunakam/rUDha-saMhitA/vishvAsa-prastutiH",
      sarva_url_prefix="/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH",
      heading_level=5,
    ),
    "AV-P": VedaCorpusSpec(
      name="AV-P", shAkha_label="पैप्पलादम्", pada_label="पद-पाठः (यान्त्रिकः - पैप्पलादम्)",
      sayana_variant_label="सायण-टीका (पैप्पलादम्)", has_two_part_rk=True,
      content_dir=avp_content,
      vp_dir=avp_static / "Rk" / "vishvAsa-prastutiH",
      sarva_dir=avp_static / "Rk" / "sarvASh_TIkAH",
      vp_url_prefix="/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH",
      sarva_url_prefix="/vedAH/atharva/paippalAdam/saMhitA/Rk/sarvASh_TIkAH",
      yajuh_vp_dir=avp_static / "yajuH" / "vishvAsa-prastutiH",
      yajuh_vp_url="/vedAH/atharva/paippalAdam/saMhitA/yajuH/vishvAsa-prastutiH",
      yajuh_sarva_dir=avp_static / "yajuH" / "sarvASh_TIkAH",
      yajuh_sarva_url="/vedAH/atharva/paippalAdam/saMhitA/yajuH/sarvASh_TIkAH",
      heading_level=6,
    ),
  }
  monkeypatch.setattr(cascade, "load_corpus_specs", lambda: mock_specs)

  roots = [
    hugo / "vedAH_Rk" / "content",
    hugo / "vedAH_Rk" / "static",
    hugo / "vedAH" / "content",
    hugo / "vedAH" / "static",
  ]
  res = run_paippalada_dedup(
    hugo_base_dir=hugo,
    upstream_targets=("RV", "AV"),
    caller_roots=roots,
    specs=mock_specs,
    dry_run=False,
    run_single_caller_cleanup=False,
  )

  assert res["cross_veda"]["content_exact"] == 1
  assert res["cross_veda"]["content_variant"] == 1
  assert res["self_repeat"]["self_repeat_clusters"] == 1
  assert res["self_repeat"]["self_repeat_callers"] == 3

  out_s1 = s1.read_text(encoding="utf-8")
  out_s2 = s2.read_text(encoding="utf-8")
  # Exact RV match links both VP & sarvASh_TIkAH to RV; AV variant keeps local VP and links sarvASh_TIkAH to AV.
  assert "/vedAH_Rk/shAkalam/saMhitA/Rk/vishvAsa-prastutiH/10/009/04.md" in out_s1
  assert "/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/01/002/01.md" in out_s1
  assert "विद्मा शस्य पितरं" in out_s1
  assert "मूलम् - पैप्पलादम् (GR)" in av_sv.read_text(encoding="utf-8")
  # Exact RV reading omits redundant unaccented GR block inside RV sarvASh_TIkAH.
  assert "पैप्पलादम् (GR)" not in rv_sv.read_text(encoding="utf-8")

  # Self-repeat extracted to 01/001/... and linked in both 01/001.md and 02/001.md; manual & lacuna remain inline.
  assert "/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH/01/001/" in out_s1
  assert "/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH/01/001/" in out_s2
  assert manual_rep in out_s1
  assert lacuna_rep in out_s1 and lacuna_rep in out_s2
  assert _self_repeat_key("हिरण्यवर्णा इति चतस्रः ॥") is None


@needs_local_data
def test_solve_avp_mantra_manual_bold_lacuna_and_parallel():
  from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter
  from doc_curation.sanskrit.accent.shatapatha_solver import UnifiedVedicLexicon

  lex = UnifiedVedicLexicon.load_or_build(include_sb_m=True)
  counter = VedicCorpusCounter.load_or_build()

  # 1. Manual US-accented mantra with inline gloss & jihvāmūlīya/upadhmānīya must keep VP verbatim.
  man_vp = "पु᳓नर् नᳶ पित᳓रो +++(तान् अनुगतं)+++ म᳓नो  \nद᳓दातु दै᳓व्यो ज᳓नः  ॥"
  res_man = solve_avp_mantra(man_vp, lex, counter, None, unit_kind="rk")
  assert res_man.was_manual is True
  assert res_man.vp_body == man_vp
  assert "(यन्त्र-स्वरः)" not in res_man.vp_summary
  assert res_man.pp_lines and all(ln.startswith("- ") for ln in res_man.pp_lines)

  # 2. Bold + inline gloss + unaccented Mode B preserves `**bold**` & `+++(...)+++` and adds US accents.
  bold_vp = (
    "अहं **सत्येन** सयुजा **चराम्य्**  \n"
    "**सध्रीचीनं**+++(←सध्र्यङ् = सहचरं)+++ वो **मनो** ऽस्तूग्रम् ॥"
  )
  res_bold = solve_avp_mantra(bold_vp, lex, counter, None, unit_kind="rk")
  assert res_bold.was_manual is False
  assert "(यन्त्र-स्वरः)" in res_bold.vp_summary
  assert "**" in res_bold.vp_body and "+++(←सध्र्यङ् = सहचरं)+++" in res_bold.vp_body
  assert "\u1cd3" in res_bold.vp_body or "\u1cd9" in res_bold.vp_body

  # 3. Unresolved MS lacuna `(…)` does not crash and remains intact.
  lac_vp = "अभि त्वोर्न (…)"
  res_lac = solve_avp_mantra(lac_vp, lex, counter, None, unit_kind="rk")
  assert "(…)" in res_lac.vp_body

  # 4. Parallel linked witness alignment transfers matching accents directly.
  par_us = "विद्मा᳓ श᳓रस्य पित᳓रं  \nपर्ज᳓न्यं भूरि᳓धायसम् ।  \nविद्मो᳓ ष्वस्य मात᳓रम् ॥"
  avp_var = "विद्मा शस्य पितरं  \nपर्जन्यं भूरिधायसम् ।  \nविद्मो ष्वस्य मातरम् ॥"
  res_par = solve_avp_mantra(
    avp_var, lex, counter, None, unit_kind="rk", linked_vp_us=par_us, linked_corpus="AV"
  )
  assert res_par.par_aligned_padas >= 4
  assert "पर्ज᳓न्यं" in res_par.vp_body and "पित᳓रं" in res_par.vp_body

  # 5. Upsert padapāṭha places `पद-पाठः (यान्त्रिकः)` cleanly after `मूलम्*` and before `मानसतरङ्गिणीकृत्`.
  updated_tika = _upsert_local_padapatha(
    [("मूलम् (GR)", "x"), ("मानसतरङ्गिणीकृत्", "y")],
    res_par.pp_markdown,
  )
  assert [t for t, _ in updated_tika] == ["मूलम् (GR)", "पद-पाठः (यान्त्रिकः)", "मानसतरङ्गिणीकृत्"]

  # 6. Audit hardening: no अनाम्नातम्, proper पा॰ ८.१.२८ on Vedic finite verbs, पा॰ ८.२.६ abhinihita,
  # chhatva restoration, and `च इह` splitting.
  from doc_curation.sanskrit.accent import validator

  hard_vp = "पञ्चौदनं निषेचनं नयामसि ये ऽमावास्यां तत् छिरः चेह मा हिंसीः ॥"
  res_hard = solve_avp_mantra(hard_vp, lex, counter, None, unit_kind="rk")
  assert "अनाम्नातम्" not in res_hard.pp_markdown
  assert "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८" in res_hard.pp_markdown
  assert "ये᳙ ऽमावास्यां" in res_hard.vp_body
  assert validator.validate_accented_markdown(
    f"<details open><summary>{res_hard.vp_summary}</summary>\n\n{res_hard.vp_body}\n</details>\n\n"
    f"<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n{res_hard.pp_markdown}\n</details>\n"
  ) == []


def test_run_paippalada_padapatha_and_accent_isolated(tmp_path):
  from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter
  from doc_curation.sanskrit.accent.shatapatha_solver import UnifiedVedicLexicon
  from doc_curation_projects.veda.yajuH.ks_ms.reference_index import VedicReferenceIndex

  hugo = tmp_path / "vishvAsa"
  rv_sv = hugo / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "Rk" / "sarvASh_TIkAH" / "10" / "057" / "05.md"
  rv_sv.parent.mkdir(parents=True, exist_ok=True)
  rv_sv.write_text(
    '+++\ntitle = "05"\n+++\n\n<details><summary>मूलम् - शाकलम्</summary>\n\nपु᳓नर् नः पित᳓रो म᳓नो द᳓दातु दै᳓व्यो ज᳓नः\n</details>\n',
    encoding="utf-8",
  )

  av_vp = hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "vishvAsa-prastutiH" / "01" / "002" / "01.md"
  av_sv = hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "sarvASh_TIkAH" / "01" / "002" / "01.md"
  av_vp.parent.mkdir(parents=True, exist_ok=True)
  av_sv.parent.mkdir(parents=True, exist_ok=True)
  av_vp.write_text('+++\ntitle = "01"\n+++\n\nविद्मा᳓ श᳓रस्य पित᳓रं  \nपर्ज᳓न्यं भूरि᳓धायसम् ।\n', encoding="utf-8")
  av_sv.write_text('+++\ntitle = "01"\n+++\n\n<details><summary>मूलम् - शौनकम्</summary>\n\nविद्मा᳓ श᳓रस्य पित᳓रं\n</details>\n', encoding="utf-8")

  avp_static = hugo / "vedAH" / "static" / "atharva" / "paippalAdam" / "saMhitA"
  avp_content = hugo / "vedAH" / "content" / "atharva" / "paippalAdam" / "saMhitA" / "sarva-prastutiH"
  (avp_content / "01").mkdir(parents=True, exist_ok=True)

  # Static unaccented self-repeat 01/001/03
  rep_vp = avp_static / "Rk" / "vishvAsa-prastutiH" / "01" / "001" / "03_agni.md"
  rep_sv = avp_static / "Rk" / "sarvASh_TIkAH" / "01" / "001" / "03_agni.md"
  rep_vp.parent.mkdir(parents=True, exist_ok=True)
  rep_sv.parent.mkdir(parents=True, exist_ok=True)
  rep_vp.write_text('+++\ntitle = "03"\n+++\n\nअग्न आ याहि वीतये  \nगृणानो हव्यदातये ॥\n', encoding="utf-8")
  rep_sv.write_text('+++\ntitle = "03"\n+++\n\n<details><summary>मूलम् (GR)</summary>\n\nअग्न आ याहि वीतये\n</details>\n', encoding="utf-8")

  # Static manual accented 19/024/12 whose sarva merged into RV 10/057/05
  man_vp = avp_static / "Rk" / "vishvAsa-prastutiH" / "19" / "024" / "12_punar.md"
  man_vp.parent.mkdir(parents=True, exist_ok=True)
  man_vp.write_text('+++\ntitle = "12"\n+++\n\nपु᳓नर् नᳶ पित᳓रो म᳓नो  \nद᳓दातु दै᳓व्यो ज᳓नः ॥\n', encoding="utf-8")

  sukta = avp_content / "01" / "001.md"
  sukta.write_text(
    '+++\ntitle = "001"\n+++\n\n'
    + _make_inline_mantra("01 local", "अयं देवानाम् असुरो वि राजति ।")
    + "\n## 02 variant\n\n"
    + '<details open><summary>विश्वास-प्रस्तुतिः - ऋक्</summary>\n\nविद्मा शस्य पितरं  \nपर्जन्यं भूरिधायसम् ।\n</details>\n\n'
    + '<div class="js_include collapsed" newlevelforh1="5" title="सर्वाष् टीकाः" unfilled '
    + 'url="/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/01/002/01.md"></div>\n\n'
    + "## 03 static self repeat\n\n"
    + '<div class="js_include" newlevelforh1="6" title="विश्वास-प्रस्तुतिः" unfilled '
    + 'url="/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH/01/001/03_agni.md"></div>\n'
    + '<div class="js_include collapsed" newlevelforh1="6" title="सर्वाष् टीकाः" unfilled '
    + 'url="/vedAH/atharva/paippalAdam/saMhitA/Rk/sarvASh_TIkAH/01/001/03_agni.md"></div>\n\n'
    + "## 12 manual static -> RV sarva\n\n"
    + '<div class="js_include" newlevelforh1="6" title="विश्वास-प्रस्तुतिः" unfilled '
    + 'url="/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH/19/024/12_punar.md"></div>\n'
    + '<div class="js_include collapsed" newlevelforh1="6" title="सर्वाष् टीकाः" unfilled '
    + 'url="/vedAH_Rk/shAkalam/saMhitA/Rk/sarvASh_TIkAH/10/057/05.md"></div>\n',
    encoding="utf-8",
  )

  mock_specs = {
    "RV": VedaCorpusSpec(
      name="RV", shAkha_label="शाकलम्", pada_label="पद-पाठः", sayana_variant_label="सायणः (शाकलः)",
      has_two_part_rk=True,
      vp_dir=hugo / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "Rk" / "vishvAsa-prastutiH",
      sarva_dir=hugo / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "Rk" / "sarvASh_TIkAH",
      vp_url_prefix="/vedAH_Rk/shAkalam/saMhitA/Rk/vishvAsa-prastutiH",
      sarva_url_prefix="/vedAH_Rk/shAkalam/saMhitA/Rk/sarvASh_TIkAH",
      heading_level=6,
    ),
    "AV": VedaCorpusSpec(
      name="AV", shAkha_label="शौनकम्", pada_label="पदपाठः", sayana_variant_label="सायण-टीका (शौनकीया)",
      has_two_part_rk=True,
      vp_dir=hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "vishvAsa-prastutiH",
      sarva_dir=hugo / "vedAH" / "static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "sarvASh_TIkAH",
      vp_url_prefix="/vedAH/atharva/shaunakam/rUDha-saMhitA/vishvAsa-prastutiH",
      sarva_url_prefix="/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH",
      heading_level=5,
    ),
    "AV-P": VedaCorpusSpec(
      name="AV-P", shAkha_label="पैप्पलादम्", pada_label="पद-पाठः (यान्त्रिकः - पैप्पलादम्)",
      sayana_variant_label="सायण-टीका (पैप्पलादम्)", has_two_part_rk=True,
      content_dir=avp_content,
      vp_dir=avp_static / "Rk" / "vishvAsa-prastutiH",
      sarva_dir=avp_static / "Rk" / "sarvASh_TIkAH",
      vp_url_prefix="/vedAH/atharva/paippalAdam/saMhitA/Rk/vishvAsa-prastutiH",
      sarva_url_prefix="/vedAH/atharva/paippalAdam/saMhitA/Rk/sarvASh_TIkAH",
      heading_level=6,
    ),
  }
  roots = [hugo / "vedAH_Rk" / "static", hugo / "vedAH" / "content", hugo / "vedAH" / "static"]
  lex = UnifiedVedicLexicon.load_or_build(include_sb_m=True)
  cnt = VedicCorpusCounter.load_or_build()
  empty_ref = VedicReferenceIndex([], [], [], [])

  res = run_paippalada_padapatha_and_accent(
    hugo_base_dir=hugo, specs=mock_specs, caller_roots=roots, lex=lex, counter=cnt, ref_idx=empty_ref, dry_run=False,
  )
  assert res["content_local_accented"] == 1
  assert res["content_variant_accented"] == 1
  assert res["static_accented"] == 1
  assert res["static_manual_processed"] == 1
  assert res["upstream_sarva_merged"] == 2

  out_s = sukta.read_text(encoding="utf-8")
  assert "<summary>विश्वास-प्रस्तुतिः - ऋक् (यन्त्र-स्वरः)</summary>" in out_s
  assert "<summary>पद-पाठः (यान्त्रिकः)</summary>" in out_s
  assert "title=\"विश्वास-प्रस्तुतिः - ऋक् (यन्त्र-स्वरः)\"" in out_s
  assert "<summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>" in av_sv.read_text(encoding="utf-8")
  assert "<summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>" in rv_sv.read_text(encoding="utf-8")
  assert "<summary>पद-पाठः (यान्त्रिकः)</summary>" in rep_sv.read_text(encoding="utf-8")
  assert "\u1cd3" in rep_vp.read_text(encoding="utf-8") or "\u1cd9" in rep_vp.read_text(encoding="utf-8")
  # Manual static VP remains untouched verbatim.
  assert "पु᳓नर् नᳶ पित᳓रो म᳓नो" in man_vp.read_text(encoding="utf-8")


@needs_local_data
def test_avp_step4_repairs_ote_enclitics_verbs_and_par_map():
  from doc_curation.sanskrit.accent import validator
  from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter
  from doc_curation.sanskrit.accent.shatapatha_solver import UnifiedVedicLexicon
  from doc_curation_projects.veda.atharva.paippalaadam.padapatha_accent import (
    _is_valid_par_map_entry,
    solve_avp_mantra,
  )

  lex = UnifiedVedicLexicon.load_or_build(include_sb_m=True)
  counter = VedicCorpusCounter.load_or_build()

  # 1. Manual VP `ओ᳓त᳓ आ᳓हितः` splits to `आ᳓` + `उत᳓`, preserving manual VP verbatim.
  ote_vp = "दिवो᳓ मू᳓लम् अ᳓वततम्  \nपृथिव्या᳓म् ओ᳓त᳓ आ᳓हितः ।  \nप᳓रि णः पातु विश्व᳓तः ॥"
  res_ote = solve_avp_mantra(ote_vp, lex, counter, None, unit_kind="rk")
  assert res_ote.was_manual is True
  assert res_ote.vp_body == ote_vp
  assert any("आ᳓" in ln for ln in res_ote.pp_lines) and any("उत᳓" in ln for ln in res_ote.pp_lines)
  assert not any("ओ᳓ते᳓" in ln for ln in res_ote.pp_lines)
  assert any("- णः (अनुदात्तम्, पा॰ ८.१.१८" in ln for ln in res_ote.pp_lines)

  # 2. Enclitic समह, missing finite verbs (रिषम्, अक्रन्), सु-sandhi ष्व्, and nominal homographs (अजानाम्, प्रजायै).
  mixed_vp = "मा रिषं समह प्रजायै अजानाम् मो ष्व् अक्रन् ॥"
  res_mix = solve_avp_mantra(mixed_vp, lex, counter, None, unit_kind="rk")
  assert "मूल-पाठः" not in res_mix.pp_markdown
  assert "- समह (अनुदात्तम्, पा॰ ८.१.१८" in res_mix.pp_markdown
  assert "- रिषम् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८" in res_mix.pp_markdown
  assert "- अक्रन् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८" in res_mix.pp_markdown
  assert any(ln.startswith("- सु᳓ ") or ln.startswith("- सु ") for ln in res_mix.pp_lines)
  assert not any(ln.startswith("- ष्व् ") for ln in res_mix.pp_lines)
  assert validator.validate_accented_markdown(
    f"<details open><summary>{res_mix.vp_summary}</summary>\n\n{res_mix.vp_body}\n</details>\n\n"
    f"<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n{res_mix.pp_markdown}\n</details>\n"
  ) == []

  # 3. GRETIL typo त्रायैते -> त्रायेते without tinanta_sutra_misapplied on nominal.
  tr_vp = "याव् इमं त्रायैते अस्माद् आमयतः त्रायेतां स्वाहा ॥"
  res_tr = solve_avp_mantra(tr_vp, lex, counter, None, unit_kind="rk")
  assert "त्रा᳓येते" in res_tr.vp_body and "त्रायै" not in res_tr.pp_markdown
  assert validator.find_tinanta_sutra_on_non_tinanta(res_tr.pp_lines) == []

  # 4. Reject unlicensed 0-accent nominals from parallel alignment while keeping verbs/enclitics/non-init vocatives.
  assert _is_valid_par_map_entry("हस्तम्", ("", ""), lex, is_clause_start=False) is False
  assert _is_valid_par_map_entry("नः", ("",), lex, is_clause_start=False) is True
  assert _is_valid_par_map_entry("रिषम्", ("", ""), lex, is_clause_start=False) is True
  assert _is_valid_par_map_entry("अरुन्धति", ("", "", "", ""), lex, is_clause_start=False) is True
  assert _is_valid_par_map_entry("अरुन्धति", ("", "", "", ""), lex, is_clause_start=True) is False

  # 5. `मा यवम्` in manual VP gets पा॰ ८.१.२८, `भूत्वा अस्यावत` -> `अस्य + अवत`, and `विदेयम्` drops stale ᳙.
  yav_res = solve_avp_mantra("त᳓स्मान् मा᳓ यवम् ॥", lex, counter, None, unit_kind="rk")
  assert any("- यवम् (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८" in ln for ln in yav_res.pp_lines)
  bhu_res = solve_avp_mantra("भूत्वा अस्यावत वीर्यम् ॥", lex, counter, None, unit_kind="rk")
  assert any("अस्य᳓" in ln or ln.startswith("- अस्य ") for ln in bhu_res.pp_lines)
  assert validator.find_unexplained_aa_hiatuses(bhu_res.pp_lines, "भूत्वा अस्यावत वीर्यम्") == []
  vid_res = solve_avp_mantra("वेत्तासि विदेयम् ॥", lex, counter, None, unit_kind="yajuh")
  assert not any("वि᳙देयम्" in ln for ln in vid_res.pp_lines)

  # 6. Normalized-key OOV fragment joins (अम्बरीष्यम्, दृषद्-रथाम्, सुषूदिम, अद्वेष्य-प्रतीकाशः).
  oov_vp = "कर्णा दृषद्रथामहम् उरुकीं केशिनीं क्रकुम् खडुरीम् अम्बरीष्यं नाशयामः ॥"
  oov_res = solve_avp_mantra(oov_vp, lex, counter, None, unit_kind="rk")
  assert "अम्बरीष्य" in oov_res.pp_markdown and "अ᳓म्प्" not in oov_res.pp_markdown
  assert "दृषद्-रथा" in oov_res.pp_markdown and "क्रकु" in oov_res.pp_markdown
  su_res = solve_avp_mantra("गावो न हव्या सुषूदिम ॥", lex, counter, None, unit_kind="rk")
  assert "सु-षू" not in su_res.pp_markdown and "- सुषूदिम (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८" in su_res.pp_markdown
  adv_res = solve_avp_mantra("अद्वेष्यप्रतीकाशो जिगीवाँ अपराजितः ॥", lex, counter, None, unit_kind="rk")
  assert "अद्वेष्य-प्रतीकाश" in adv_res.pp_markdown and "अ᳓द्व " not in adv_res.pp_markdown


def test_redundant_mechanical_padapatha_suppression_and_pruning():
  from doc_curation_projects.veda.dedup.commentary_merger import (
    is_redundant_mechanical_padapatha,
    prune_redundant_mechanical_padapathas,
  )

  specs = load_corpus_specs()
  av, avp, rv, ks = specs["AV"], specs["AV-P"], specs["RV"], specs["KS"]

  # 1. Exact/orthographic identical AV-P (only +++(...)+++ note / spacing) next to canonical AV padapāṭha -> suppressed!
  av_target = (
    '+++\ntitle = "02"\n+++\n\n'
    "<details><summary>मूलम् - शौनकम्</summary>\n\n"
    "आज्य॑स्य परमेष्ठि॒ञ्जात॑वेद॒स्तनू॑वशिन्।\n"
    "अग्ने॑ तौ॒लस्य॒ प्राशा॑न यातु॒धाना॒न्वि ला॑पय ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम् - पैप्पलादम् (GR)</summary>\n\n"
    "आज्यस्य परमेष्ठिञ्\nजातवेदस् तनूवशिन् ।\n"
    "अग्ने तौलस्य प्राशान +++(Bhatt. prāśān)+++\nयातुधानान् वि लापय ॥\n"
    "</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\n"
    "आज्य॑स्य। प॒र॒मे॒स्थि॒न्। जात॑वेदः। तनू॑वशिन्। अग्ने॑। तौ॒लस्य॑। प्र। अ॒शा॒न॒। या॒तु॒धाना॑न्। वि। ला॒प॒य॒।\n"
    "</details>\n"
  )
  merged_exact = merge_tika_additions(
    av_target,
    av,
    [(avp, False, [("पद-पाठः (यान्त्रिकः - पैप्पलादम्)", "- आ᳓ज्यस्य (*AV*-1)\n- लापय (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)")], "/tmp/avp.md")],
  )
  assert "पद-पाठः (यान्त्रिकः - पैप्पलादम्)" not in merged_exact

  # 2. Genuine 1-word variant (`वह` vs `नय`) -> kept!
  av_variant_target = (
    '+++\ntitle = "07"\n+++\n\n'
    "<details><summary>मूलम् - शौनकम्</summary>\n\n"
    "त्वम॑ग्ने यातु॒धाना॒नुप॑बद्धाँ इ॒हा व॑ह।\n"
    "</details>\n\n"
    "<details><summary>मूलम् - पैप्पलादम् (GR)</summary>\n\n"
    "त्वम् अग्ने यातुधानान् उपबद्धान् इहा नय ।\n"
    "</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\n"
    "त्वम्। अ॒ग्ने॒। या॒तु॒ऽधाना॑न्। उप॑ऽबध्दान्। इ॒ह। आ। व॒ह॒।\n"
    "</details>\n"
  )
  merged_var = merge_tika_additions(
    av_variant_target,
    av,
    [(avp, False, [("पद-पाठः (यान्त्रिकः - पैप्पलादम्)", "- त्व᳓म् (*AV*-1)\n- अग्ने (पा॰ ८.१.१९)\n- यातु-धा᳓नान् (*AV*-1)\n- उ᳓प-बद्धान् (*MW*)\n- इह᳓ (*AV*-1)\n- आ᳓ (*AV*-1)\n- नय (पा॰ ८.१.२८)")], "/tmp/avp7.md")],
  )
  assert "<summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>" in merged_var

  # 3. Accented KS identical to RV modulo ळ/ड, no vyatyasta -> suppressed; WITH vyatyasta -> kept!
  rv_target = (
    '+++\ntitle = "01"\n+++\n\n'
    "<details><summary>मूलम् - शाकलम्</summary>\n\nअ॒ग्निमी॑ळे पु॒रोहि॑तम् ॥\n</details>\n\n"
    "<details><summary>मूलम् - काठकम्</summary>\n\nअग्नि᳓म् ईडे पुरो᳓हितम् ॥\n</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\nअ॒ग्निम् । ई॒ळे॒ । पु॒रःऽहि॑तम् ॥\n</details>\n"
  )
  merged_ks_clean = merge_tika_additions(
    rv_target,
    rv,
    [(ks, False, [("पद-पाठः (यान्त्रिकः - काठकम्)", "- अग्नि᳓म् (*RV*-1)\n- ईडे (पा॰ ८.१.२८)\n- पुरः-हि᳓तम् (*RV*-1)")], "/tmp/ks.md")],
  )
  assert "पद-पाठः (यान्त्रिकः - काठकम्)" not in merged_ks_clean

  merged_ks_vyat = merge_tika_additions(
    rv_target,
    rv,
    [(ks, False, [("पद-पाठः (यान्त्रिकः - काठकम् - 1/3 व्यत्यस्त-स्वराः)", "- अग्निम् → **अग्नि᳓म्** (स्वर-लोपः, *RV*-1)\n- ईडे (पा॰ ८.१.२८)\n- पुरः-हि᳓तम् (*RV*-1)")], "/tmp/ks.md")],
  )
  assert "पद-पाठः (यान्त्रिकः - काठकम् - 1/3 व्यत्यस्त-स्वराः)" in merged_ks_vyat

  # 4. Pruner handles ellipsis-expanded same_canon_padas, keeps ŚB & non-canonical variants untouched.
  doc = (
    '+++\ntitle = "01"\n+++\n\n'
    "<details><summary>मूलम् - शाकलम्</summary>\n\nयत्ते॑ य॒मम् ॥\n</details>\n\n"
    "<details><summary>मूलम् - पैप्पलादम् (GR)</summary>\n\nयत् ते (…) ॥ +++(see 1bcd)+++\n</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\nयत् । ते॒ । य॒मम् ॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>\n\n- य᳓त् (*RV*-1)\n- ते (पा॰ ८.१.१८)\n- यम᳓म् (*RV*-1)\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - माध्यन्दिन-ब्राह्मणम्)</summary>\n\n- य᳓त् (*RV*-1)\n- ते (पा॰ ८.१.१८)\n- यम᳓म् (*RV*-1)\n</details>\n"
  )
  pruned, removed = prune_redundant_mechanical_padapathas(doc, host_shAkha="शाकलम्")
  assert removed == [("पद-पाठः (यान्त्रिकः - पैप्पलादम्)", "same_canon_padas")]
  assert "पद-पाठः (यान्त्रिकः - पैप्पलादम्)" not in pruned
  assert "पद-पाठः (यान्त्रिकः - माध्यन्दिन-ब्राह्मणम्)" in pruned

  # 5. Two non-canonical variants matching each other (not the canonical śākhā) must NOT prune each other!
  two_vars = [
    ("मूलम् - शौनकम्", "यां त्वा रात्र्युपास्महे"),
    ("मूलम् - काठकम्", "ये त्वा रात्र्युपासते"),
    ("मूलम् - पैप्पलादम् (GR)", "ये त्वा रात्र्य् उपासते"),
    ("पदपाठः", "याम्। त्वा। रात्रि। उपऽआस्महे।"),
  ]
  assert is_redundant_mechanical_padapatha(
    "पद-पाठः (यान्त्रिकः - पैप्पलादम्)", "- ये᳓ (*AV*-1)\n- त्वा (पा॰ ८.१.१८)\n- रात्रि (पा॰ ८.१.१९)\n- उप (*AV*-1)\n- आ᳓सते (*AV*-1)",
    two_vars, host_shAkha="शौनकम्",
  ) is None


def test_compact_variant_mechanical_padapatha_copies_authoritative_padas():
  from doc_curation.sanskrit.accent import auditor, reconciler, validator
  from doc_curation_projects.veda.dedup.commentary_merger import (
    compact_variant_mechanical_padapathas,
    infer_canonical_mantra_ref,
  )

  # 1. Reference inference across AV, RV, VS-M, TS, and sibling canonical padapāṭhas.
  assert (
    infer_canonical_mantra_ref(
      "/home/vvasuki/gitland/vishvAsa/vedAH/static/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/01/007_yAtudhAnanAshanam/07_tvamagne.md",
      "पदपाठः",
    )
    == "AV-1.7.7"
  )
  assert (
    infer_canonical_mantra_ref(
      "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH/01/003/09_vishve_devAso.md",
      "पद-पाठः",
    )
    == "RV-1.3.9"
  )
  assert (
    infer_canonical_mantra_ref(
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/saMhitA/Rk/sarvASh_TIkAH/17/04_samudrasya.md",
      "पदपाठः - दयानन्दादि",
    )
    == "VS-M-17.4"
  )
  assert (
    infer_canonical_mantra_ref(
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/saMhitA/Rk/sarvASh_TIkAH/1/1_darshapUrNamAsAdi/05_haviHproxaNAdiH/devo_vas.md",
      "पद-पाठः",
    )
    == "TS-1.1.5"
  )
  assert (
    infer_canonical_mantra_ref(
      "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH/01/003/09_vishve_devAso.md",
      "पदपाठः - तैत्तिरीयः",
    )
    == "TS"
  )

  # 2. AV 1.7.7 with 1 differing verb (`नय` vs `वह`), `बध्दान्` typo in canonical, and dropped final `॒` on `वृ॒श्च॒तु`.
  av_1_7_7 = (
    '+++\ntitle = "०७ त्वमग्ने"\n+++\n\n'
    "<details><summary>मूलम् - शौनकम्</summary>\n\n"
    "त्वम॑ग्ने यातु॒धाना॒नुप॑बद्धाँ इ॒हा व॑ह।  \n"
    "अथै॑षा॒मिन्द्रो॒ वज्रे॒णापि॑ शी॒र्षाणि॑ वृश्चतु ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम् - पैप्पलादम् (GR)</summary>\n\n"
    "त्वम् अग्ने यातुधानान् उपबद्धान् इहा नय ।  \n"
    "अथैषाम् इन्द्रो वज्रेण-अपि शीर्षाणि वृश्चतु ॥\n"
    "</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\n"
    "त्वम्। अ॒ग्ने॒। या॒तु॒ऽधाना॑न्। उप॑ऽबध्दान्। इ॒ह। आ। व॒ह॒। अथ॑। ए॒षा॒म्। इन्द्रः॑। वज्रे॑ण। अपि॑। शी॒र्षाणि॑। वृ॒श्च॒तु।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>\n\n"
    "- त्व᳓म् (*AV*-336/628)\n"
    "- अग्ने (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- यातु-धा᳓नान् (*AV*-21/42)\n"
    "- उ᳓प-बद्धान् (*MW* ŚBr.)\n"
    "- इह᳓ (*AV*-262)\n"
    "- आ᳓ (*AV*-1040)\n"
    "- नय (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-3)\n"
    "- अ᳓थ (*AV*-68)\n"
    "- एषाम् (अन्वादेशे अनुदात्तम्, पा॰ २.४.३२, *AV*-65)\n"
    "- इ᳓न्द्रः (*AV*-306/606)\n"
    "- व᳓ज्रेण (*AV*-18/54)\n"
    "- अ᳓पि (*AV*-94)\n"
    "- शीर्षा᳓णि (*AV*-5/17)\n"
    "- वृश्चतु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n"
  )
  fp_av = "/home/vvasuki/gitland/vishvAsa/vedAH/static/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/01/007_yAtudhAnanAshanam/07_tvamagne.md"
  out_av, infos = compact_variant_mechanical_padapathas(av_1_7_7, file_path=fp_av, host_shAkha="शौनकम्")
  assert len(infos) == 1
  assert infos[0][1]["ref"] == "AV-1.7.7"
  assert infos[0][1]["copied"] == 13
  assert infos[0][1]["differing"] == 1
  assert "(Non-differing pada-s from the almost identical AV-1.7.7)" in out_av
  assert "\n- उ᳓प-बद्धान्\n" in out_av  # preserves clean द्ध spelling instead of canonical OCR ध्द
  assert "\n- वृश्चतु\n" in out_av  # handles dropped trailing ॒ on वृ॒श्च॒तु without adding fake udātta
  assert "\n- नय (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-3)\n" in out_av  # keeps differing pada provenance
  # Idempotent on re-run
  out_av2, infos2 = compact_variant_mechanical_padapathas(out_av, file_path=fp_av, host_shAkha="शौनकम्")
  assert out_av2 == out_av and infos2 == []
  # Validator, auditor, and reconciler all accept bare copied bullets cleanly!
  assert validator.validate_accented_markdown(out_av) == []
  findings, n_blks = auditor.audit_padapatha_markdown(out_av, path=fp_av, include_validator_issues=True)
  assert n_blks == 1 and findings == []
  pp_body = out_av.split("<summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>")[1].split("</details>")[0]
  parsed_its = reconciler.parse_padapatha_items(pp_body)
  assert len(parsed_its) == 14
  assert parsed_its[0].ref == "त्व᳓म्" and parsed_its[0].solid and parsed_its[0].prov == "from AV-1.7.7"
  assert parsed_its[6].ref == "नय" and "८.१.२८" in parsed_its[6].prov

  # 3. Accented MS keeps genuine svara difference (`ए᳓व` vs canonical `एव᳓`) as a differing pada!
  ms_doc = (
    '+++\ntitle = "03"\n+++\n\n'
    "<details><summary>मूलम् - शौनकम्</summary>\n\nइ॒हैवाग्ने॒ अधि॑ धारया र॒यिम् ॥\n</details>\n\n"
    "<details><summary>मूलम् - मैत्रायणीयम्</summary>\n\nइहै᳓वाग्ने᳓ अ᳓धि धारया रयि᳓म् ॥\n</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\nइ॒ह। ए॒व। अ॒ग्ने॒। अधि॑। धा॒र॒य॒। र॒यिम्।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - मैत्रायणीयम्)</summary>\n\n"
    "- इह᳓ (*TS*-100)\n"
    "- ए᳓व (*RV*-31)\n"
    "- अग्ने (अपादादौ आमन्त्रितम् अनुदात्तम्, पा॰ ८.१.१९)\n"
    "- अ᳓धि (*TS*-300)\n"
    "- धारय (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *TS*-10)\n"
    "- रयि᳓म् (*RV*-100)\n"
    "</details>\n"
  )
  out_ms, infos_ms = compact_variant_mechanical_padapathas(ms_doc, host_shAkha="शौनकम्")
  assert len(infos_ms) == 1
  assert "\n- ए᳓व (*RV*-31)\n" in out_ms  # genuine MS accent variant NOT overwritten
  assert "\n- इह᳓\n" in out_ms and "\n- अ᳓धि\n" in out_ms

  # 4. Unaccented AVP fixes wrong mechanical vocative accent (`मरु᳓तः` -> `- मरुतः`) from authoritative AV padapāṭha.
  avp_voc = (
    '+++\ntitle = "01"\n+++\n\n'
    "<details><summary>मूलम् - शौनकम्</summary>\n\nअ॒स्मिन् य॒ज्ञे म॑रुतो मृडता नः ॥\n</details>\n\n"
    "<details><summary>मूलम् - पैप्पलादम् (GR)</summary>\n\nअस्मिन् यज्ञे मरुतो मृडत नः ॥\n</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\nअ॒स्मिन्। य॒ज्ञे। म॒रु॒तः॒। मृ॒डत॑। नः॒।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>\n\n"
    "- अस्मि᳓न् (*TS*-50)\n"
    "- यज्ञे᳓ (*TS*-50)\n"
    "- मरु᳓तः (*TS*-46/82)\n"
    "- मृडत (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-5)\n"
    "- नः (अनुदात्तम्, पा॰ ८.१.१८, *TS*-587)\n"
    "</details>\n"
  )
  out_voc, infos_voc = compact_variant_mechanical_padapathas(avp_voc, file_path=fp_av, host_shAkha="शौनकम्")
  assert len(infos_voc) == 1
  assert "\n- मरुतः\n" in out_voc
  assert infos_voc[0][1]["accent_overrides"] == [("मरु᳓तः", "मरुतः")]
  assert validator.validate_accented_markdown(out_voc) == []
  assert auditor.audit_padapatha_markdown(out_voc, include_validator_issues=True)[0] == []
  # Bare corpus-only inherited ref is flagged by auditor.
  bare_voc = out_voc.replace("AV-1.7.7", "AV")
  bare_findings = auditor.audit_padapatha_markdown(bare_voc, include_validator_issues=True)[0]
  assert any(f.category == "bare_inherited_padapatha_ref" for f in bare_findings)

  # 5. EK canonical padapāṭha is NEVER used as an authoritative accent source.
  ek_only = (
    '+++\ntitle = "01"\n+++\n\n'
    "<details><summary>मूलम् - काठकम्</summary>\n\nदेवो᳓ वः सविता᳓ पुनातु ॥\n</details>\n\n"
    "<details><summary>पद-पाठः (एकाग्निकाण्डम्)</summary>\n\nदे॒वः । वः॒ । स॒वि॒ता । पु॒ना॒तु॒ ।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>\n\n"
    "- देवः᳓ (*TS*-66)\n- वः (अनुदात्तम्, पा॰ ८.१.१८)\n- सविता᳓ (*TS*-50)\n- पुनातु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n"
  )
  out_ek, infos_ek = compact_variant_mechanical_padapathas(ek_only, host_shAkha="एकाग्निकाण्डम्")
  assert out_ek == ek_only and infos_ek == []

  # 6. Standalone TS parigraha `उदिति॑` resolves to `उ᳓त्` cleanly.
  ts_parigraha = (
    '+++\ntitle = "देवो वस् सविता"\n+++\n\n'
    "<details><summary>मूलम् - तैत्तिरीयम्</summary>\n\nदे॒वो व॑स्सवि॒तोत्पु॑नातु ॥\n</details>\n\n"
    "<details><summary>मूलम् - काठकम्</summary>\n\nदेवो वस्सवितोत्पुनातु ॥\n</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\nदे॒वः । वः॒ । स॒वि॒ता । उदिति॑ । पु॒ना॒तु॒ । वसोः॑ ।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>\n\n"
    "- देवः᳓ (*TS*-66)\n- वः (अनुदात्तम्, पा॰ ८.१.१८)\n- सविता᳓ (*TS*-50)\n- उ᳓त् (*TS*-274)\n- पुनातु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n"
  )
  fp_ts = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/saMhitA/Rk/sarvASh_TIkAH/1/1_darshapUrNamAsAdi/05_haviHproxaNAdiH/devo_vas.md"
  out_ts, infos_ts = compact_variant_mechanical_padapathas(ts_parigraha, file_path=fp_ts, host_shAkha="तैत्तिरीयम्")
  assert len(infos_ts) == 1 and infos_ts[0][1]["copied"] == 5 and infos_ts[0][1]["differing"] == 0
  assert "(Non-differing pada-s from the almost identical TS-1.1.5)" in out_ts
  assert "\n- उ᳓त्\n" in out_ts


def test_infer_finer_canonical_mantra_refs_and_upgrade(tmp_path):
  from doc_curation_projects.veda.dedup.commentary_merger import (
    build_reverse_canonical_ref_index,
    compact_variant_mechanical_padapathas,
    infer_canonical_mantra_ref,
    upgrade_bare_inherited_padapatha_refs,
  )

  # 1. Deep TS static paths and native TS content paths never fall back to bare "TS".
  assert (
    infer_canonical_mantra_ref(
      "/x/vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/saMhitA/Rk/sarvASh_TIkAH/1/5_punarAdheyAdi/03_punar-AdhAna-mantrAH/02_AhavanIyam/03_yat_tvA.md",
      "पद-पाठः",
    )
    == "TS-1.5.3"
  )
  assert (
    infer_canonical_mantra_ref(
      "/x/vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/saMhitA/Rk/sarvASh_TIkAH/7/1/11_ashvamedhaH/11_ashvamedhamantreShu/04_abhidhA.md",
      "पद-पाठः",
    )
    == "TS-7.1.11.4"
  )
  assert (
    infer_canonical_mantra_ref(
      "/x/vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/saMhitA/sarva-prastutiH/4/6/03_agnipraNayanam.md",
      "पद-पाठः",
    )
    == "TS-4.6.3"
  )

  # 2. Cross-śākhā canonical padapāṭhas inside RV/AV static files resolve via reverse js_include index
  #    and disambiguate multi-occurrence VS-M/VS-K refs using the trailing kaṇḍikā number.
  ts_c = tmp_path / "vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/saMhitA/sarva-prastutiH/5/6/01_kumbheShTakA.md"
  ts_c.parent.mkdir(parents=True)
  ts_c.write_text(
    '<div class="js_include collapsed" url="/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/03/013_ApaH/03_apakAmaM.md">\n</div>\n',
    encoding="utf-8",
  )
  vsm_c1 = tmp_path / "vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH/12.md"
  vsm_c1.parent.mkdir(parents=True)
  vsm_c1.write_text(
    "## ५६ इन्द्रं विश्वा\n"
    '<div class="js_include collapsed" url="/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/01/011/01_indraM.md"></div>\n',
    encoding="utf-8",
  )
  vsm_c2 = tmp_path / "vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH/15.md"
  vsm_c2.write_text(
    "## ६१ इन्द्रं विश्वा\n"
    '<div class="js_include collapsed" url="/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/01/011/01_indraM.md"></div>\n',
    encoding="utf-8",
  )
  vsk_c = tmp_path / "vedAH_yajuH/content/vAjasaneyam/kANvam/saMhitA/sarva-prastutiH/04.md"
  vsk_c.parent.mkdir(parents=True)
  vsk_c.write_text(
    "## ३४ अभि त्यम्\n"
    '<div class="js_include collapsed" url="/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/07/014_savitA/02_urdhvA.md"></div>\n',
    encoding="utf-8",
  )
  build_reverse_canonical_ref_index.cache_clear()

  av_fp = str(tmp_path / "vedAH/static/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/03/013_ApaH/03_apakAmaM.md")
  rv_fp = str(tmp_path / "vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH/01/011/01_indraM.md")
  av7_fp = str(tmp_path / "vedAH/static/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/07/014_savitA/02_urdhvA.md")

  assert infer_canonical_mantra_ref(av_fp, "पदपाठः - तैत्तिरीयः") == "TS-5.6.1"
  assert infer_canonical_mantra_ref(av7_fp, "पदपाठः - काण्वः") == "VS-K-4.34"
  assert infer_canonical_mantra_ref(rv_fp, "पदपाठः - दयानन्दादि", canon_pp_body="इन्द्र॑म्। पति॑म्। ६१।") == "VS-M-15.61"
  assert infer_canonical_mantra_ref(rv_fp, "पदपाठः - दयानन्दादि", canon_pp_body="इन्द्र॑म्। पति॑म्। ५६।") == "VS-M-12.56"

  # 3. upgrade_bare_inherited_padapatha_refs rewrites bare TS/VS-M/VS-K outside js_include only.
  doc = (
    '+++\ntitle = "01"\n+++\n\n'
    "<details><summary>पदपाठः - दयानन्दादि</summary>\n\nइन्द्र॑म्। पति॑म्। ५६।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>\n\n"
    "(Non-differing pada-s from the almost identical VS-M)\n\n"
    "- इ᳓न्द्रम्\n- प᳓तिम्\n</details>\n\n"
    '<div class="js_include" url="/x.md">\n'
    "(Non-differing pada-s from the almost identical TS)\n"
    "</div>\n"
  )
  upgraded, changes = upgrade_bare_inherited_padapatha_refs(doc, file_path=rv_fp, host_shAkha="शाकलम्")
  assert changes == [("VS-M", "VS-M-12.56")]
  assert "(Non-differing pada-s from the almost identical VS-M-12.56)" in upgraded
  assert "(Non-differing pada-s from the almost identical TS)" in upgraded  # inside js_include untouched

  # 4. Explicit ref_by_corpus overrides bare fallback during compaction.
  ts_in_av = (
    "<details><summary>मूलम् - तैत्तिरीयम्</summary>\n\nदे॒वो वः॑ सवि॒ता पु॑नातु ॥\n</details>\n\n"
    "<details><summary>मूलम् - काठकम्</summary>\n\nदेवो वः सविता पुनातु ॥\n</details>\n\n"
    "<details><summary>पदपाठः - तैत्तिरीयः</summary>\n\nदे॒वः । वः॒ । स॒वि॒ता । पु॒ना॒तु॒ ।\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>\n\n"
    "- देवः᳓ (*TS*-66)\n- वः (अनुदात्तम्, पा॰ ८.१.१८)\n- सविता᳓ (*TS*-50)\n- पुनातु (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "</details>\n"
  )
  out_c, infos_c = compact_variant_mechanical_padapathas(ts_in_av, ref_by_corpus={"TS": "TS-1.1.5"})
  assert len(infos_c) == 1 and infos_c[0][1]["ref"] == "TS-1.1.5"
  assert "(Non-differing pada-s from the almost identical TS-1.1.5)" in out_c


def test_compact_vyatyasta_variant_padapatha_and_tb_danda_pruning():
  from doc_curation.sanskrit.accent import auditor, reconciler, validator
  from doc_curation_projects.veda.dedup.commentary_merger import (
    compact_variant_mechanical_padapathas,
    prune_redundant_mechanical_padapathas,
  )

  # 1. Near-identical व्यत्यस्त-स्वराः block (AV 6.110.1 / TA style) MUST compact non-differing padas
  #    while preserving `→` arrow lines and genuinely differing padas with full provenance.
  fp_av = "/home/vvasuki/gitland/vishvAsa/vedAH/static/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/06/110_dIrghAyuH_prAptiH/01_pratno_hi.md"
  doc = (
    '+++\ntitle = "०१ प्रत्नो हि"\n+++\n\n'
    "<details><summary>मूलम् - शौनकम्</summary>\n\n"
    "प्र॒त्नो हि कमीड्यो॑ अध्व॒रेषु॑ स॒नाच्च॒ होता॒ नव्य॑श्च॒ सत्सि॑।\n"
    "</details>\n\n"
    "<details><summary>मूलम् - तैत्तिरीयारण्यकम्</summary>\n\n"
    "प्र॒त्नोषि॑ क॒म् ईड्यो॑ अध्व॒रेषु॑ स॒नाच् च॒ होता॒ नव्य॑श् च॒ सत्सि॑।\n"
    "</details>\n\n"
    "<details><summary>पदपाठः</summary>\n\n"
    "प्र॒त्नः। हि। कम्। ईड्यः॑। अ॒ध्व॒रेषु॑। स॒नात्। च॒। होता॑। नव्यः॑। च॒। स॒त्सि॒।\n"
    "</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम् - 3/11 व्यत्यस्त-स्वराः)</summary>\n\n"
    "- प्र → **प्र᳓** (*TS*-780)\n"
    "- त्नोषि᳓ → **त्नोषि** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
    "- कम् (अनुदात्तम्, पा॰ ८.१.१८, *RV*-22)\n"
    "- ई᳓ड्यः (*TS*-6, *RV*-23/39)\n"
    "- अध्वरे᳓षु (*TS*-4/27, *RV*-27/196)\n"
    "- सना᳓त् (*RV*-21)\n"
    "- च (अनुदात्तम्, पा॰ ८.१.१८, *TS*-1411)\n"
    "- हो᳓ता (*TS*-43/63, *RV*-150/244)\n"
    "- न᳓व्यः (*TS*-1/3, *RV*-12/46)\n"
    "- च (अनुदात्तम्, पा॰ ८.१.१८, *TS*-1411)\n"
    "- स᳓त्सि → **सत्सि** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-10)\n"
    "</details>\n"
  )
  # Auditor flags uncompacted variant block before compaction.
  pre_findings, _ = auditor.audit_padapatha_markdown(doc, path=fp_av, include_validator_issues=False)
  assert any(f.category == "uncompacted_variant_padapatha" for f in pre_findings)

  out, infos = compact_variant_mechanical_padapathas(doc, file_path=fp_av, host_shAkha="शौनकम्")
  assert len(infos) == 1
  assert infos[0][1]["ref"] == "AV-6.110.1"
  assert infos[0][1]["copied"] == 7
  assert "(Non-differing pada-s from the almost identical AV-6.110.1)" in out
  assert "\n- ई᳓ड्यः\n" in out and "\n- हो᳓ता\n" in out
  # Arrows & differing accent (`कम्` vs AV `क᳓म्`) kept intact with full provenance.
  assert "\n- प्र → **प्र᳓** (*TS*-780)\n" in out
  assert "\n- स᳓त्सि → **सत्सि** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८, *RV*-10)\n" in out
  assert "\n- कम् (अनुदात्तम्, पा॰ ८.१.१८, *RV*-22)\n" in out
  # Idempotent & passes validator + auditor + reconciler cleanly.
  assert compact_variant_mechanical_padapathas(out, file_path=fp_av, host_shAkha="शौनकम्") == (out, [])
  assert validator.validate_accented_markdown(out) == []
  post_findings, _ = auditor.audit_padapatha_markdown(out, path=fp_av, include_validator_issues=True)
  assert not [f for f in post_findings if f.category == "uncompacted_variant_padapatha"]
  pp_body = out.split("<summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम् - 3/11 व्यत्यस्त-स्वराः)</summary>")[1].split("</details>")[0]
  its = reconciler.parse_padapatha_items(pp_body)
  assert len(its) == 11 and sum(1 for it in its if it.vyat) == 3

  # 2. 100%-identical `।`-separated TB block is pruned by prune_redundant_mechanical_padapathas.
  tb_doc = (
    "<details><summary>मूलम् - शाकलम्</summary>\n\nइन्द्रं॑ व॒यं म॑हाध॒न इन्द्र॒मर्भे॑ हवामहे ॥\n</details>\n\n"
    "<details><summary>मूलम् - तैत्तिरीय-ब्राह्मणम्</summary>\n\nइन्द्रव्ँ॑व॒यम्म॑हाध॒ने । इन्द्र॒मर्भे॑ हवामहे ॥\n</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\nइन्द्र॑म् । व॒यम् । म॒हा॒ऽध॒ने । इन्द्र॑म् । अर्भे॑ । ह॒वा॒म॒हे॒ ॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीय-ब्राह्मणम्)</summary>\n\n"
    "इ᳓न्द्रम् । वय᳓म् । महा-धने᳓ । इ᳓न्द्रम् । अ᳓र्भे । हवामहे ।\n</details>\n"
  )
  pruned, rem = prune_redundant_mechanical_padapathas(tb_doc, host_shAkha="शाकलम्")
  assert len(rem) == 1 and rem[0][1] == "same_canon_padas"
  assert "यान्त्रिकः - तैत्तिरीय-ब्राह्मणम्" not in pruned

  # 3. Missing `मूलम् - <Śākhā>` must NOT prune a variant padapāṭha whose padas genuinely differ from canonical.
  no_mula_var = (
    "<details><summary>मूलम् - शाकलम्</summary>\n\nय आ॑त्म॒दा ब॑ल॒दा यस्य॑ दे॒वाः ।\n</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\nयः । आ॒त्म॒ऽदाः । ब॒ल॒ऽदाः । यस्य॑ । दे॒वाः ॥\n</details>\n\n"
    "<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>\n\n"
    "- यः᳓ (*RV*-1)\n- ओजः-दाः᳓ (*RV*-1)\n- बल-दाः᳓ (*RV*-1)\n- य᳓स्य (*RV*-1)\n- देवाः᳓ (*RV*-1)\n</details>\n"
  )
  pruned_nm, rem_nm = prune_redundant_mechanical_padapathas(no_mula_var, host_shAkha="शाकलम्")
  assert rem_nm == []
  assert "ओजः-दाः᳓" in pruned_nm


def test_av_to_rv_merge_preserves_shaunaka_and_carried_downstream_padapatha():
  from doc_curation_projects.veda.dedup.commentary_merger import merge_tika_additions
  from doc_curation_projects.veda.dedup.cascade import load_corpus_specs

  specs = load_corpus_specs()
  rv, av = specs["RV"], specs["AV"]
  assert av.pada_label == "पदपाठः - शौनकः"
  assert av.content_dir is not None

  rv_target = (
    '+++\ntitle = "010"\n+++\n\n'
    "<details><summary>मूलम् - शाकलम्</summary>\n\nप्र॒त्नो हि क॒मीड्यो॑ अध्व॒रेषु॑ ॥\n</details>\n\n"
    "<details><summary>पद-पाठः</summary>\n\nप्र॒त्नः । हि । क॒म् । ईड्यः॑ । अ॒ध्व॒रेषु॑ ॥\n</details>\n\n"
    "<details><summary>Griffith</summary>\n\nRV Griffith text.\n</details>\n\n"
    "<details><summary>अधिमन्त्रम् (VC)</summary>\n\n- अग्निः\n- वत्सः काण्वः\n</details>\n"
  )
  av_items = [
    ("Griffith", "AV Griffith distinct translation."),
    ("मूलम् - शौनकम्", "प्र॒त्नो हि कमीड्यो॑ अध्व॒रेषु॑ ॥"),
    ("मूलम् - तैत्तिरीयारण्यकम्", "प्र॒त्नोषि॑ क॒म् ईड्यो॑ अध्व॒रेषु॑ ।"),
    ("पदपाठः", "प्र॒त्नः। हि। कम्। ईड्यः॑। अ॒ध्व॒रेषु॑। ११०.१।"),
    (
      "पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम् - 1/5 व्यत्यस्त-स्वराः)",
      "(Non-differing pada-s from the almost identical AV-6.110.1)\n\n"
      "- प्रत्नः᳓\n"
      "- असि → **असि** (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"
      "- कम् (अनुदात्तम्, पा॰ ८.१.१८)\n"
      "- ई᳓ड्यः\n"
      "- अध्वरे᳓षु\n",
    ),
    ("अधिमन्त्रम् (VC)", "- अग्निः\n- अथर्वा\n- दीर्घायु सूक्त\n"),
  ]
  merged = merge_tika_additions(
    rv_target,
    rv,
    [(av, False, av_items, "/tmp/06/110_dIrghAyuH_prAptiH/01_pratno_hi.md")],
    target_path="/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH/08/011/10_pratno_hi.md",
  )
  assert "<summary>पदपाठः - शौनकः</summary>" in merged
  assert "<summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम् - 1/5 व्यत्यस्त-स्वराः)</summary>" in merged
  assert "यान्त्रिकः - शौनकम्" not in merged
  assert "(Non-differing pada-s from the almost identical RV-8.11.10)" in merged
  assert "\n- कम्\n" in merged  # re-compacted against RV-8.11.10 where कम् is anudātta
  assert "<summary>अधिमन्त्रम् (VC - शौनकम्)</summary>" in merged
  assert "<summary>Griffith (शौनकम्)</summary>" in merged





