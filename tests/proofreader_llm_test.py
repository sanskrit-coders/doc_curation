"""Unit tests for ``doc_curation.llm.proofreader``."""
import json
import random

import pytest

from doc_curation.sanskrit.hyphenator.neural_slp1 import is_neural_hyphenator_available
from doc_curation.llm.proofreader import (
  DEFAULT_LOCAL_ADAPTER_DIR,
  INTERLEAVER_SYSTEM_PROMPT,
  PADAPATHA_ACCENT_SYSTEM_PROMPT,
  ProofreaderBackend,
  build_system_prompt,
  canonical_sandhi_skeleton,
  enforce_post_guards,
  mask_protected_blocks,
  rejoin_merger_violations,
  restore_protected_blocks,
  save_adapter_locally,
  wrap_silent_mutations,
)
from doc_curation.llm.proofreader.dataset import clean_prastuti_target, unsplit_sanskrit_to_raw
from doc_curation.llm.proofreader.dataset.text_normalizer import inject_realistic_ocr_typo
from doc_curation.llm.proofreader.interleave_helper import (
  annotate_translation_matcher_prompt,
  assemble_cluster_blocks,
  parse_interleave_json,
  split_quote_safe_segments,
  summary_for_role,
)


def test_prompts_toggle_clause_newlines_and_extra():
  p_off = build_system_prompt(clause_newlines=False, suggest_corrections=True)
  p_on = build_system_prompt(
    clause_newlines=True,
    suggest_corrections=False,
    extra_instructions="Always put each हेतुः phrase on a fresh line.",
  )
  assert "Inline-Only Line Flow" in p_off
  assert "Sentence & Syntactic Phrase / Clause Line Breaks" in p_on
  assert "Do NOT alter source characters" in p_on
  assert "Always put each हेतुः phrase on a fresh line." in p_on


def test_mask_and_restore_mulam_blocks():
  src = (
    "अथ जगत्कारणम्।\n\n"
    "<details><summary>मूलम्</summary>\nजगत्कारणं ब्रह्मेति।\n</details>\n\n"
    "इत्य् उक्तम्।"
  )
  masked, masks = mask_protected_blocks(src)
  assert "<<MULAM_0000>>" in masked
  assert "जगत्कारणं ब्रह्मेति" not in masked
  restored = restore_protected_blocks(masked, masks)
  assert restored == src


def test_mask_and_restore_llm_proofreading_state_blocks():
  src = (
    "<details><summary>LLM proofreading state</summary>\n\n"
    "- Status: in progress (`[[P10]]` done)\n\n"
    "</details>\n\n"
    "<details open><summary>LLM proofreading state</summary>\n\n"
    "- Alternate open block\n\n"
    "</details>\n\n"
    "अथ जगत्कारणम्।"
  )
  masked, masks = mask_protected_blocks(src)
  assert "LLM proofreading state" not in masked
  assert "Alternate open block" not in masked
  assert "अथ जगत्कारणम्" in masked
  restored = restore_protected_blocks(masked, masks)
  assert restored == src


def test_canonical_sandhi_skeleton_equivalence():
  pairs = [
    ("इत्येवम्", "इत्य् एवम्"),
    ("मध्वरिः", "मध्व्-अरिः"),
    ("रामोऽस्ति", "रामो ऽस्ति"),
    ("फलमश्नुते", "फलम् अश्नुते"),
    ("जगत्कारणम्", "जगत्-कारणम्"),
    ("चिदचिद्विलक्षणस्य", "चिद्-अचिद्-विलक्षणस्य"),
    ("देवं सेवितुमेव", "देवं सेवितुम् एव"),
  ]
  for a, b in pairs:
    assert canonical_sandhi_skeleton(a) == canonical_sandhi_skeleton(b), f"{a} vs {b}"


def test_rejoin_merger_violations():
  raw = "धर्मार्थकामाः महोत्सवः स्वप्रकाशाद्वितीयम् मध्वरिः"
  bad_llm = "धर्म-अर्थ-कामाः महा-उत्सवः स्वप्रकाश-अद्वितीयम् मध्व्-अरिः"
  fixed = rejoin_merger_violations(raw, bad_llm)
  assert "धर्मार्थ-कामाः" in fixed
  assert "महोत्सवः" in fixed
  assert "स्वप्रकाशाद्वितीयम्" in fixed
  # Valid separable yaṇ split must remain split!
  assert "मध्व्-अरिः" in fixed


def test_wrap_silent_mutations():
  raw = "जगत्कारणे तषमपि अर्थस्वभावात् क्रियते।"
  # Suppose LLM hyphenated जगत्कारणे and अर्थस्वभावात् cleanly, but SILENTLY changed तषमपि -> तेषाम् अपि
  silent_out = "जगत्-कारणे तेषाम् अपि अर्थ-स्वभावात् क्रियते।"
  guarded = enforce_post_guards(raw, silent_out, allow_suggestions=True)
  assert "जगत्-कारणे" in guarded
  assert "अर्थ-स्वभावात्" in guarded
  assert "[[तषमपि|तेषाम् अपि]]" in guarded

  # With allow_suggestions=False, silent lexical edits revert to original token
  reverted = enforce_post_guards(raw, silent_out, allow_suggestions=False)
  assert "तषमपि" in reverted
  assert "[[" not in reverted


def test_clean_prastuti_and_unsplit_roundtrip():
  curated = (
    "शिलं+++(=पतितधान्यम्)+++ किम् अनलं भवेद्\n"
    "पेटिकाभेद--तत्-सङ्गती [[तषमपि|तेषाम् अपि]] आह।"
  )
  cleaned = clean_prastuti_target(curated)
  assert "+++" not in cleaned
  assert "पेटिकाभेद–तत्-सङ्गती" in cleaned
  raw = unsplit_sanskrit_to_raw(cleaned, random.Random(0), hard_wrap_prob=0.0)
  assert "पेटिकाभेदतत्सङ्गती" in raw
  assert "तषमपि" in raw
  assert "[[" not in raw


def test_interleave_helper_quote_safe_and_assembly():
  comm = 'अत्र "भद्रं कर्णेभिः । स्वस्ति नः" इति मन्त्रद्वयं पठति । ततः शूर्पम् आदत्ते ॥'
  segs = split_quote_safe_segments(comm)
  # Internal danda inside quotes must NOT split the quoted mantra!
  assert len(segs) == 2
  assert '"भद्रं कर्णेभिः । स्वस्ति नः"' in segs[0]

  clusters = [
    {
      "vp": "<details open><summary>विश्वास-प्रस्तुतिः</summary>\nवेषा᳓य त्वा।\n</details>",
      "mula": "<details><summary>मूलम्</summary>\nवेषा॑य त्वा ।\n</details>",
    }
  ]
  plan = parse_interleave_json(
    json.dumps({
      "assignments": [
        {"seg": 0, "core": 0, "role": "viniyoga"},
        {"seg": 1, "core": 0, "role": "tika"},
      ],
      "unmatched_from": 2,
    }),
    num_cores=1,
    num_segments=2,
  )
  md, withheld = assemble_cluster_blocks(
    clusters,
    ["शूर्पम् आदत्ते", "वेषाय त्वेति[^12] ॥"],
    plan,
    author_label="भट्टभास्करः",
    is_sarvash_tikah=False,
  )
  assert summary_for_role("भट्टभास्करः", "viniyoga") == "भास्करोक्त-विनियोगः"
  assert md.index("भास्करोक्त-विनियोगः") < md.index("विश्वास-प्रस्तुतिः") < md.index("मूलम्") < md.index("भट्टभास्कर-टीका")
  assert "[12]" in md and "[^12]" not in md
  assert withheld == []

  # In sarvASh_TIkAH, viniyoga blocks must be withheld for the host file!
  md_st, withheld_st = assemble_cluster_blocks(
    clusters,
    ["शूर्पम् आदत्ते", "वेषाय त्वेति ॥"],
    plan,
    author_label="भट्टभास्करः",
    is_sarvash_tikah=True,
  )
  assert "भास्करोक्त-विनियोगः" not in md_st
  assert len(withheld_st) == 1


def test_backend_monkeypatched_with_guards(monkeypatch):
  b = ProofreaderBackend(base_url="http://mock.local/v1")

  def fake_chat(messages, model_id=None):
    # Echo user text with one valid split, one bad dīrgha split, and one silent mutation
    return "<think>reasoning</think>\nधर्म-अर्थ जगत्-कारणे तेषाम् अपि <<MULAM_0000>>", {"total_tokens": 20}

  monkeypatch.setattr(b, "_chat_completion", fake_chat)
  inp = "धर्मार्थ जगत्कारणे तषमपि <details><summary>मूलम्</summary>जगत्कारणे</details>"
  chat = b.new_chat(build_system_prompt())
  out = chat.send_text(inp)
  assert "<think>" not in out
  assert "धर्मार्थ" in out  # merger veto restored!
  assert "जगत्-कारणे" in out  # valid samāsa split kept!
  assert "[[तषमपि|तेषाम् अपि]]" in out  # silent edit wrapped!
  assert "<details><summary>मूलम्</summary>जगत्कारणे</details>" in out  # मूलम् intact!


def test_us_accent_and_detail_split_preservation():
  raw = (
    "<!-- Proofreader-DETAIL-SPLIT 0001 -->\n"
    "विश्व᳓कर्मणः समवर्तता᳓धि । नान्यः᳓ प᳓न्था विद्यते᳓ऽयनाय ।"
  )
  hyp_out = (
    "<!-- Proofreader-DETAIL-SPLIT 0001 -->\n"
    "विश्व᳓-कर्मणः समवर्तता᳓धि । नान्यः᳓ प᳓न्था विद्यते᳓ ऽयनाय ।"
  )
  guarded = enforce_post_guards(raw, hyp_out, allow_suggestions=True)
  assert guarded == hyp_out


def test_cross_newline_sandhi_reversion_and_missing_danda_allowed():
  """Updated proofreader-hyphenator skill: reverting dīrgha/guṇa/vṛddhi/visarga
  sandhi across phrase/clause/quote newlines AND inserting missing sentence dandas
  must NOT be flagged as silent lexical mutations, while inline mergers stay joined."""
  raw = (
    "पित्रा सवित्रा निश्चिते सतीक्षणादयः प्रधानस्याचेतनस्यैवंरूपो "
    "पृष्टो मृत्युस्तस्यार्थस्य धर्म-अर्थ परमात्मेति सन्दिह्यते।"
  )
  raw_merged = raw.replace("धर्म-अर्थ", "धर्मार्थ")
  llm_out = (
    "पित्रा सवित्रा।  \n"
    "निश्चिते सति  \n"
    "ईक्षणादयः प्रधानस्याचेतनस्य  \n"
    "एवं-रूपो पृष्टो मृत्युः  \n"
    "तस्यार्थस्य धर्म-अर्थ परमात्मा\n\n"
    "इति सन्दिह्यते।"
  )
  guarded = enforce_post_guards(raw_merged, llm_out, allow_suggestions=True)
  # Inline dīrgha merger violation धर्म-अर्थ must snap back to धर्मार्थ:
  assert "धर्मार्थ" in guarded
  # Cross-newline dīrgha/vṛddhi/guṇa/visarga splits + inserted danda must stay clean (zero [[...|...]]):
  assert "[[" not in guarded
  assert "पित्रा सवित्रा।  \n" in guarded
  assert "निश्चिते सति  \nईक्षणादयः" in guarded
  assert "प्रधानस्याचेतनस्य  \nएवं-रूपो" in guarded
  assert "पृष्टो मृत्युः  \nतस्यार्थस्य" in guarded
  assert "परमात्मा\n\nइति" in guarded


def test_word_indexed_translation_matcher_and_multiline_typos(tmp_path):
  raw_tm = (
    "Match 2 Sanskrit cores to English words.\n\n"
    "TRANSLATION WORDS:\n"
    "Now therefore the inquiry into Brahman.\n\n"
    "Reply with ONLY this JSON: {}"
  )
  indexed = annotate_translation_matcher_prompt(raw_tm)
  assert "[0] Now [1] therefore [2] the [3] inquiry [4] into [5] Brahman." in indexed
  # Idempotent when called twice
  assert annotate_translation_matcher_prompt(indexed) == indexed

  multiline_curated = (
    "तत्र धर्मार्थ-कामानां कारण-विशेषे निश्चिते सति  \n"
    "ईक्षणादयः प्रवर्तन्ते  \n"
    "इति प्रारब्धं जगत्-कारणम्।"
  )
  res = inject_realistic_ocr_typo(multiline_curated, random.Random(7), max_typos=2)
  assert res is not None
  raw_in, target_out = res
  assert "  \n" in target_out
  assert "[[" in target_out and "|" in target_out
  assert all("\n" not in m for m in target_out.split("[[")[1:] if "]]" in m.split("]]")[0])
  assert "  \n" not in raw_in

  # Verify save_adapter_locally copies adapter + eval_report and writes .gitignore
  fake_kout = tmp_path / "kout"
  (fake_kout / "adapter").mkdir(parents=True)
  (fake_kout / "adapter" / "adapter_config.json").write_text('{"r": 16}', encoding="utf-8")
  (fake_kout / "adapter" / "README.md").write_text("# PEFT card", encoding="utf-8")
  (fake_kout / "eval_report.json").write_text('{"ok": true}', encoding="utf-8")
  dest = save_adapter_locally(str(fake_kout), str(tmp_path / "saved_lora"))
  assert (dest / "adapter_config.json").is_file()
  assert (dest / "MODEL_CARD.md").is_file()
  assert (dest / "eval_report.json").is_file()
  assert "*.safetensors" in (dest / ".gitignore").read_text(encoding="utf-8")
  assert DEFAULT_LOCAL_ADAPTER_DIR.endswith("qwen3-14b-sanskrit-lora")


def test_slp1_codec_roundtrip_accents_avagraha_and_clause_breaks():
  from doc_curation.sanskrit.hyphenator.slp1_codec import (
    apply_slp1_predictions_to_text,
    encode_curated_sentence,
  )

  # 1.Curated encoding -> oracle decoding round-trip with lost avagraha & samāsa
  curated = "रामो ऽर्थः मध्व्-अरिः विश्व᳓-कर्मणः"
  enc = encode_curated_sentence("रामो ऽर्थः मध्व्-अरिः विश्व-कर्मणः", random.Random(1))
  assert enc is not None

  # 2. Oracle predictor test on accented Vedic + lost avagraha + merger veto
  def mock_oracle(slp_s: str):
    # "rAmorTaH viSvakarmaRaH DarmArTa"
    sep = [0] * len(slp_s)
    cl = [0] * len(slp_s)
    if "rAmorTaH" in slp_s:
      idx = slp_s.index("rAmorTaH")
      sep[idx + 3] = 4  # 'o' -> SPACE_AVAGRAHA (" Z")
    if "viSvakarmaRaH" in slp_s:
      idx = slp_s.index("viSvakarmaRaH")
      sep[idx + 4] = 1  # 'a' -> HYPHEN
    if "DarmArTa" in slp_s:
      # Deliberately try illegal split inside dīrgha merger A -> must be vetoed!
      idx = slp_s.index("DarmArTa")
      sep[idx + 4] = 1
    return sep, cl

  out = apply_slp1_predictions_to_text("रामोर्थः विश्व᳓कर्मणः धर्मार्थ", mock_oracle)
  assert out == "रामो ऽर्थः विश्व᳓-कर्मणः धर्मार्थ"


def test_text_to_blocks_skill_both_local_and_14b_backend(monkeypatch):
  from doc_curation.llm.proofreader import (
    group_sense_unit_blocks,
    has_genuine_iti,
    split_into_danda_segments,
    text_to_vipra_mula_blocks,
  )

  # Test 4 √i ("eti") vs genuine "iti" discriminator
  for v_eti in ("उपैति", "पर्येति", "समवेति", "पुनरेति", "अध्येति", "आयुरेति"):
    assert not has_genuine_iti(f"स एतम् {v_eti} ।"), f"{v_eti} falsely matched iti"
  for real_iti in ("उपैतीति", "भिषज्यतमेति", "दानकामा मे प्रजाः स्युरिति", "प्रजापतिर् इति"):
    assert has_genuine_iti(real_iti), f"{real_iti} missed genuine iti"

  # Test 2(a): Protasis -> Apodosis
  t2a = split_into_danda_segments("यः का॒मये॑त॒ दान॑कामा मे प्र॒जाः स्यु॒रिति॑ । स पूर्व॑योः॒ फल्गु॑न्योर॒ग्निमाद॑धीत ॥")
  assert len(group_sense_unit_blocks(t2a)) == 1

  # Test 2(b): Main statement -> Explanatory yad
  t2b = split_into_danda_segments("अ॒र्य॒म्णो वा ए॒तन्नक्ष॑त्रम् । यत्पूर्वे॒ फल्गु॑नी ।")
  assert len(group_sense_unit_blocks(t2b)) == 1

  # Test 2 exception: Self-contained yad...tad sentence must NOT force-merge next sentence
  t2_self = split_into_danda_segments(
    "यदा ह्येवैष प्रतिष्ठां विन्दते, अथ सोऽभयं गतो भवति । तदेष श्लोको भवति ।"
  )
  assert len(group_sense_unit_blocks(t2_self)) == 2

  # Test 3: Quotation embedded inside conditional
  t3 = split_into_danda_segments(
    "स᳓ य᳓द् ब्रूया᳓त् ॥ क᳓स् ता᳓नि नि᳓रमिमी᳓त_इ᳓ति ॥ प्रजा᳓पतिर् इ᳓ति ब्रूयात् ॥"
  )
  assert len(group_sense_unit_blocks(t3)) == 1

  # Test 4: Multi-sentence quotation with sandhi-fused -meti + reference numbers kept attached
  t4 = split_into_danda_segments(
    "१। ५। ११। २॥ ५६ सो॑ऽब्रवीत् । स॒प्त॒द॒शेन॑ ह्रि॒यमा॑णो॒ व्य॑लेशिषि । भि॒षज्य॑त॒मेति॑ ।"
  )
  b4 = group_sense_unit_blocks(t4)
  assert len(b4) == 1 and b4[0].startswith("१। ५। ११।")

  # Test 5: Sequential -tvA absolutive with (33) ref + editorial gloss supplied verb vs bare atha/dative
  t5 = split_into_danda_segments("स तप॑स्त॒प्त्वा । (33) अन्नं॒ ब्रह्मेति॒ व्य॑जानात् ।")
  assert len(group_sense_unit_blocks(t5)) == 1

  t5_bare = split_into_danda_segments("केशान् प्रवपति । अथ श्मश्रूणि । रक्षसाम् अपहत्यै ।")
  assert len(group_sense_unit_blocks(t5_bare)) == 1

  t5_glossed = split_into_danda_segments("केशान् प्रवपति । अथ श्मश्रूणि +++(प्रवपति)+++ ।")
  assert len(group_sense_unit_blocks(t5_glossed)) == 2

  # End-to-end vipra + mula block generation: (A) Local hyphenator path
  bare_vedic = "सो॑ऽब्रवीत् । भि॒षज्य॑त॒मेति॑ +++(अवदत्)+++ ।"
  blocks_local = text_to_vipra_mula_blocks(bare_vedic, use_local_hyphenator=True)
  assert blocks_local.count("<summary>विश्वास-प्रस्तुतिः</summary>") == 1
  assert "+++(अवदत्)+++" in blocks_local.split("<summary>मूलम्</summary>")[0]
  assert "+++" not in blocks_local.split("<summary>मूलम्</summary>")[1]
  assert "\u1cd3" in blocks_local.split("<summary>मूलम्</summary>")[0]  # US accent ᳓ in VP
  assert "सो॑ऽब्रवीत्" in blocks_local.split("<summary>मूलम्</summary>")[1]  # original ॑ in मूलम्

  # Vedic kANvam regressions: long mantra numbers, Rk + yajus separation, sticky open_cond reset,
  # unaccented headings/colophons, orphan । ॥N॥ numbers, +++ frontmatter with internal blank line,
  # tvA pronoun vs -tvA absolutive, -M/-It/-yatAm/-ema finite verbs, and no tiny clause-newline splits.
  kanva_sample = (
    "+++\ntitle = \"२१\"\n\n+++\n"
    "## ॥ अथ तृतीयो दशकः॥३॥\n\n"
    "एकविंशोध्यायः\n\n"
    "उदु॑ त्वा॒ विश्वे॑ दे॒वा अग्ने॑ भरन्तु॒ चित्ति॑भिः ।\n"
    "स नो॑ भव शि॒वस्त्वँ सु॒प्रती॑को वि॒भाव॑सुः ॥५॥ (१०) ५०\n\n"
    "अ॒यं ते॒ योनि॑रृ॒त्वियो॒ यतो॑ जा॒तो अरो॑चथाः ।\n"
    "तं जा॒नन्न॑ग्न॒ आसी॑दाथा नो वर्धया र॒यिम् ॥१॥ (१)\n"
    "उ॒प॒या॒मगृ॑हीतोऽसि॒ मध॑वे त्वोपया॒मगृ॑हीतोऽसि॒ माध॑वाय त्वा ।\n"
    "उ॒प॒या॒मगृ॑हीतोऽसि शु॒क्राय॑ त्वोपया॒मगृ॑हीतोऽसि॒ शुच॑ये त्वा ॥२॥\n\n"
    "या ते॑ अग्ने यःश॒या त॒नूर्वर्षि॑ष्ठा गह्वरे॒ष्ठा ।\n"
    "उ॒ग्रं वचो॒ अपा॑वधीत्त्वे॒षं वचो॒ अपा॑वधी॒त् स्वाहा॑ ।\n"
    "या ते॑ अग्ने रजःश॒या त॒नूर्वर्षि॑ष्ठा गह्वरे॒ष्ठा ।\n"
    "उ॒ग्रं वचो॒ अपा॑वधीत्त्वे॒षं वचो॒ अपा॑वधी॒त् स्वाहा॑ ॥३॥\n\n"
    "विश्वो॑ रा॒य इ॑षुध्यति द्यु॒म्नं वृ॑णीत पु॒ष्यसे॒ स्वाहा॑ । ॥२॥ ६८\n"
    "मा सु भि॑त्था॒ मा सु रि॒षोऽम्ब॑ धृ॒ष्णु वी॒रय॑स्व॒ सु ।\n"
    "अ॒ग्निश्चे॒दं क॑रिष्यथः ॥३॥ ६९\n\n"
    "प्र॒जाप॑तेर्भा॒गो॒स्यूर्ज॑स्वा॒न् पय॑स्वान्॥७॥ २५\n\n"
    "इति शुक्लयजुःकाण्वसंहितायां एकोनत्रिंशोऽध्यायः॥२९॥\n"
  )
  rendered_kanva = text_to_vipra_mula_blocks(kanva_sample, use_local_hyphenator=True, clause_newlines=True)
  assert rendered_kanva.startswith("+++\ntitle = \"२१\"\n\n+++\n")
  assert "## एकविंशोध्यायः" in rendered_kanva
  assert "इति शुक्लयजुःकाण्वसंहितायां एकोनत्रिंशोऽध्यायः॥२९॥" in rendered_kanva
  assert rendered_kanva.count("<summary>मूलम्</summary>") == rendered_kanva.count("<summary>विश्वास-प्रस्तुतिः</summary>")
  mula_bodies = [
    m.group(1).strip()
    for m in __import__("re").finditer(r"<details><summary>मूलम्</summary>\s*(.*?)\s*</details>", rendered_kanva, flags=__import__("re").S)
  ]
  assert len(mula_bodies) == 9
  assert "उदु॑ त्वा" in mula_bodies[0] and "॥५॥ (१०) ५०" in mula_bodies[0]
  assert "उ॒प॒या॒मगृ॑हीतोऽसि॒ मध॑वे" in mula_bodies[2] and "शु॒चये त्वा" not in mula_bodies[2]
  assert "या ते॑ अग्ने यःश॒या" in mula_bodies[4] and "रजःश॒या" not in mula_bodies[4]
  assert "पु॒ष्यसे॒ स्वाहा॑ । ॥२॥ ६८" in mula_bodies[6]
  assert "प्रजा᳓पतेर्" in rendered_kanva and "\nइर् " not in rendered_kanva

  # Self-contained `te yaM ... tam ezAm dadhmaH` (17.81) & parallel `makhAya tvA` yajus (37.25)
  kanva_yajus = (
    "ते यं द्वि॒ष्मो यश्च॑ नो॒ द्वेष्टि॒ तमे॑षां॒ जम्भे॑ दध्मः ।\n"
    "नमो॑ऽस्तु रु॒द्रेभ्यो॒ ये॒ऽन्तरि॑क्षे॒ येषां॒ वात॒ इष॑वः ।\n"
    "तेभ्यो॒ दश॒ प्राची॒र्दश॑ दक्षि॒णा दश॑ प्र॒तीची॒र्दशोदी॑ची॒र्दशो॒र्ध्वाः ॥१॥\n\n"
    "ऋ॒जवे॑ त्वा सा॒धवे॑ त्वा सुक्षि॒त्यै त्वा॑ ।\n"
    "म॒खाय॑ त्वा म॒खस्य॑ त्वा शी॒र्ष्णे ।\n"
    "म॒खाय॑ त्वा म॒खस्य॑ त्वा शी॒र्ष्णे ।\n"
    "म॒खाय॑ त्वा म॒खस्य॑ त्वा शी॒र्ष्णे ॥१०॥\n"
  )
  yajus_blocks = group_sense_unit_blocks(split_into_danda_segments(kanva_yajus))
  assert len(yajus_blocks) >= 6

  # End-to-end vipra + mula + translation-guided merge: (B) 14B ProofreaderBackend path
  b_llm = ProofreaderBackend(base_url="http://mock.local/v1")

  def fake_chat(messages, model_id=None):
    u = messages[-1]["content"]
    if "merge_after" in u:
      return '{"merge_after": [0]}', {}
    return u.replace("जगत्कारणम्", "जगत्-कारणम्"), {}

  monkeypatch.setattr(b_llm, "_chat_completion", fake_chat)
  segs_tr = split_into_danda_segments("अग्निर् ज्योतिः । इन्द्रो ज्योतिः ।")
  merged_tr = group_sense_unit_blocks(
    segs_tr, backend=b_llm, translation_hint="Agni is light and Indra is light (single invocation)."
  )
  assert len(merged_tr) == 1
  blocks_14b = text_to_vipra_mula_blocks("अथ जगत्कारणम् ।", backend=b_llm)
  assert "जगत्-कारणम्" in blocks_14b.split("<summary>मूलम्</summary>")[0]
  assert "जगत्कारणम्" in blocks_14b.split("<summary>मूलम्</summary>")[1]


def test_interleave_aligner_sandhi_roles_upcoming_and_end_to_end(monkeypatch):
  from doc_curation.llm.proofreader import (
    align_commentary_segments,
    interleave_source_into_markdown,
    refine_interleave_plan,
  )

  # 1. Prefix-sensitive derivative headwords + upcoming_cores cutoff
  cores_rain = ["वर्ष॑ते॒ स्वाहा॑ ।", "अ॒भि॒वर्ष॑ते॒ स्वाहा॑ ।", "प॒रि॒वर्ष॑ते॒ स्वाहा॑ ।"]
  segs_rain = [
    "वर्षणं धारापातनम् ।",
    "अभिवर्षणं उपर्युपरि वर्षणम् ।",
    "परिवर्षणं सर्वतो वर्षणम् ।",
    "संवर्षणं सङ्गतपटलवर्षणम् ।",
  ]
  plan_rain = align_commentary_segments(cores_rain, segs_rain, upcoming_cores=["सं॒वर्ष॑ते॒ स्वाहा॑ ।"])
  assert plan_rain["unmatched_from"] == 3
  assert [a["core"] for a in plan_rain["assignments"]] == [0, 1, 2]

  # 2. Multi-rk vs single-rk chandas + viniyoga kalpa continuation + sutra quote masking
  cores_ved = [
    "धा॒ता द॑दातु नो र॒यिम् ईशा॑नो॒ जग॑त॒स्पतिः॑ । स नः॑ पू॒र्णेन॑ वावनत् ।",
    "धा॒ता प्र॒जाया॑ उ॒त रा॒य ई॑शे धा॒ता पु॒त्रं यज॑मानाय॒ दाता॑ ।",
  ]
  segs_ved = [
    "तिस्रस्त्रिष्टुभः ॥",  # multi-rk chandas -> avatarika
    "सीमन्तोन्नयने होममन्त्राः - धाता ददात्विति ॥",  # -> viniyoga
    "तत्र पुरोनुवाक्यामाह-",  # kalpa continuation -> viniyoga
    "प्रथमा त्रिष्टुप् । धाता विश्वस्य धारयिता नो धनं ददातु ।",  # single-rk chandas + gloss -> tika (core 0)
    "'षष्ठ्याः पतिपुत्र' इति सत्वम् । स देवोस्मान् पूर्णेन वावनत् ॥",  # sutra quote 'पतिपुत्र' must NOT jump to core 1!
    "धाता प्रजायाः पुत्रादेः ईशे ईष्टे । धातेव पुत्रं यजमानाय दाता ॥",  # -> tika (core 1)
  ]
  plan_ved = align_commentary_segments(cores_ved, segs_ved)
  assert plan_ved["assignments"] == [
    {"seg": 0, "core": 0, "role": "avatarika"},
    {"seg": 1, "core": 0, "role": "viniyoga"},
    {"seg": 2, "core": 0, "role": "viniyoga"},
    {"seg": 3, "core": 0, "role": "tika"},
    {"seg": 4, "core": 0, "role": "tika"},
    {"seg": 5, "core": 1, "role": "tika"},
  ]

  # 3. Hyphenated samāsa pratīkas (`तत्-स्वरूप-...`), savarṇadīrgha (`सत्यपीति`), & end-pratīka dominance
  cores_sp = [
    "सत्यपि दीपे ज्ञानेन विना विषयप्रकाशाभावात्।",
    "प्रतिपन्नश्चेत्; तत्स्वरूपज्ञाननिवर्त्यं तदज्ञानं कथमिव तिष्ठति।",
  ]
  segs_sp = [
    "कथं प्रकाशकत्वम् इति शङ्कायां तद् उपपादयति - सत्यपीति ।",
    "विषयप्रकाशाभावाद् इत्य् उक्त्वा इदानीम् उत्तरं शङ्कते - तत्-स्वरूप-ज्ञान-निवर्त्यम् इति ।",
  ]
  plan_sp = align_commentary_segments(cores_sp, segs_sp)
  assert [a["core"] for a in plan_sp["assignments"]] == [0, 1]

  # 4. End-to-end interleave_source_into_markdown (local + post-guarded LLM + sarvASh_TIkAH withholding)
  host_md = (
    "+++\ntitle = \"test\"\n+++\n\n"
    "## अनुवाकः १\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nवेषा᳓य त्वा।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nवेषा॑य त्वा ।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nमे॒घाय॒ स्वाहा᳓।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nमे॒घाय॒ स्वाहा॑ ।\n</details>\n"
  )
  src_comm = (
    "**प्रथमः खण्डः॥**\n\n"
    "शूर्पम् आदत्ते - वेषाय त्वेति ॥\n\n"
    "**वेषाय** वेवेष्टि व्याप्नोतीति वेषः कामः, तस्मै **त्वा** ।\n\n"
    "मेघाय वर्षहेतवे[^5] ॥"
  )
  res_local = interleave_source_into_markdown(
    host_md, src_comm, author_label="भट्टभास्करः", is_sarvash_tikah=False, backend=None
  )
  assert res_local["verification"]["ok"], res_local["verification"]
  md_out = res_local["markdown"]
  assert "### प्रथमः खण्डः" in md_out
  assert md_out.index("भास्करोक्त-विनियोगः") < md_out.index("विश्वास-प्रस्तुतिः")
  assert "[5]" in md_out and "[^5]" not in md_out

  res_st = interleave_source_into_markdown(
    host_md, src_comm, author_label="भट्टभास्करः", is_sarvash_tikah=True, backend=None
  )
  assert res_st["verification"]["ok"]
  assert "विनियोगः" not in res_st["markdown"]
  assert len(res_st["withheld_viniyogas"]) == 1

  # refine_interleave_plan snaps broken LLM core assignment back onto unique strong pratīka anchor
  bad_llm_plan = {
    "assignments": [
      {"seg": 0, "core": 0, "role": "tika"},
      {"seg": 1, "core": 0, "role": "tika"},  # Wrong: तत्-स्वरूप-ज्ञान-निवर्त्यम् uniquely anchors CORE 1!
    ],
    "unmatched_from": 2,
  }
  repaired = refine_interleave_plan(bad_llm_plan, cores_sp, segs_sp)
  assert [a["core"] for a in repaired["assignments"]] == [0, 1]


def test_translation_interleaving_c0_bug_bilingual_dp_and_custom_title(tmp_path):
  from doc_curation.llm import translation_matcher
  from doc_curation.llm.proofreader import (
    align_cores_to_translation_dp,
    refine_translation_mapping,
  )

  # 1. Regression for c_start == 0 (`[0]` in CORE TEXTS must NOT suppress word indexing!)
  raw_c0 = translation_matcher._prompt_for_batch(
    ["एवं च सति ब्रह्मशब्दो मुख्यः।", "तत्र सन्देहः – किमिह प्रत्यगात्मा;", "किं युक्तम्?"],
    c_start=0,
    en_window=(
      "This being so, the word Brahman is primary. "
      "--Here a doubt arises whether it is the individual soul. "
      "--The Purvapakshin replies."
    ).split(),
    e_start=0,
    total_core=4,
    total_en=21,
    upcoming=(3, ["क्षेत्रज्ञ इति।"]),
  )
  # Even with `[0]` in legacy style, annotate_translation_matcher_prompt must still index words
  legacy_c0 = raw_c0.replace("core[0]:", "[0]")
  ann = annotate_translation_matcher_prompt(legacy_c0)
  assert "TRANSLATION WORDS (pre-indexed" in ann
  assert "[0] This" in ann
  assert "split it yourself by regex" not in ann
  assert "BILINGUAL ANCHOR PRIOR" in ann

  # 2. Local bilingual DP aligns pivots (`This being so`, `--Here a doubt`), skips `किं युक्तम्?`,
  #    and stops at `next_en=18` before `--The Purvapakshin replies.`!
  en_w = (
    "This being so, the word Brahman is primary. "
    "--Here a doubt arises whether it is the individual soul. "
    "--The Purvapakshin replies."
  ).split()
  dp_res = align_cores_to_translation_dp(
    ["एवं च सति ब्रह्मशब्दो मुख्यः।", "तत्र सन्देहः – किमिह प्रत्यगात्मा;", "किं युक्तम्?"],
    en_w,
    c_start=0,
    upcoming_cores=["क्षेत्रज्ञ इति।"],
  )
  assert dp_res == {"starts": {"0": 0, "1": 8, "2": 18}, "skip": [2], "next_en": 18}

  # 3. refine_translation_mapping repairs 2x-doubled indices & snaps ±1 off-by-one onto sentence break
  doubled_reply = json.dumps({"starts": {"0": 0, "1": 16, "2": 36}, "skip": [2], "next_en": 36})
  fixed_doubled = json.loads(refine_translation_mapping(doubled_reply, ann))
  assert fixed_doubled == {"starts": {"0": 0, "1": 8, "2": 18}, "skip": [2], "next_en": 18}

  off_by_one = json.dumps({"starts": {"0": 0, "1": 7, "2": 18}, "skip": [], "next_en": 18})
  snapped = json.loads(refine_translation_mapping(off_by_one, ann))
  assert snapped["starts"]["1"] == 8 and snapped["skip"] == [2]

  # 4. End-to-end insert_translation_details with generate_fn=None (local DP) & custom translation_title
  md_file = tmp_path / "host.md"
  tr_file = tmp_path / "01.md"
  md_file.write_text(
    "+++\ntitle = \"test\"\n+++\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nएवं च सति ब्रह्म-शब्दो मुख्यः।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nएवं च सति ब्रह्मशब्दो मुख्यः।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nतत्र सन्देहः – किम् इह प्रत्यगात्मा।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nतत्र सन्देहः – किमिह प्रत्यगात्मा।\n</details>\n",
    encoding="utf-8",
  )
  tr_file.write_text(
    "This being so, the word Brahman is primary.[^1]\n\n"
    "--Here a doubt arises whether it is the individual soul.\n\n"
    "[^1]: Primary sense note.\n",
    encoding="utf-8",
  )
  summary = translation_matcher.insert_translation_details(
    str(md_file), str(tr_file), generate_fn=None, translation_title="Thibaut"
  )
  assert summary["status"] == "done" and summary["sentences"] == 2 and summary["notes"] == 1
  final_md = md_file.read_text(encoding="utf-8")
  assert final_md.count("<summary>Thibaut</summary>") == 2
  assert "<summary>Thibaut - Note</summary>" in final_md


def test_block_splitter_kanvam_regressions():
  from doc_curation.llm.proofreader.block_splitter import text_to_vipra_mula_blocks

  # 38.397: 3 parallel ya te gharma ... svaha yajus must stay 3 separate blocks
  s38 = (
    "या ते॑ घर्म दि॒व्या शुग्या गा॑य॒त्र्याँ ह॑वि॒र्धाने॑ । सा त॒ आ प्या॑यतां॒ निष्ट्या॑यतां॒ तस्यै॑ ते॒ स्वाहा॑ ।\n"
    "या ते॑ घर्मा॒न्तरि॑क्षे॒ शुग्या त्रि॒ष्टुभ्याग्नी॑ध्रे । सा त॒ आ प्या॑यतां॒ निष्ट्या॑यतां॒ तस्यै॑ ते॒ स्वाहा॑ ।\n"
    "या ते॑ घर्म पृथि॒व्याँ शुग्या जग॑त्याँ सद॒स्या॑ ।\n"
    "सा त॒ आ प्या॑यतां॒ निष्ट्या॑यतां॒ तस्यै॑ ते॒ स्वाहा॑ ॥१॥ १८"
  )
  out38 = text_to_vipra_mula_blocks(s38, use_local_hyphenator=True, clause_newlines=True)
  assert out38.count("<summary>मूलम्</summary>") == 3

  # 25.904: yadi... tesu... Tristubh stanza must stay 1 block
  s25 = (
    "पृ॒च्छामि॑ त्वा चि॒तये॑ देवसख॒ यदि॒ त्वमत्र॒ मन॑सा ज॒गन्थ॑ ।\n"
    "येषु॒ विष्णु॑स्त्रि॒षु प॒देष्वेष्ट॒स्तेषु॒ विश्वं॒ भुव॑न॒मा वि॑वेशा३ ॥५॥ ५१"
  )
  assert text_to_vipra_mula_blocks(s25, use_local_hyphenator=True, clause_newlines=True).count("<summary>मूलम्</summary>") == 1

  # 12.576: 2-line Rg stanza with danda must stay 1 block
  s12 = (
    "उदु॑ तिष्ठ स्वध्व॒रावा॑ नो दे॒व्या धि॒या ।\n"
    "दृ॒शे च॑ भा॒सा बृ॑ह॒ता शु॑शु॒क्वनि॒राग्ने॑ याहि सुश॒स्तिभिः॑ ॥४॥ ४१ (५८९)"
  )
  assert text_to_vipra_mula_blocks(s12, use_local_hyphenator=True, clause_newlines=True).count("<summary>मूलम्</summary>") == 1

  # 17.55: 16+24 Pankti stanza must stay 1 block
  s17 = (
    "असौ॒ यस्ता॒म्रो अ॑रु॒ण उ॒त ब॒भ्रुः सु॑म॒ङ्गलः॑ ।\n"
    "ये चै॑नँ रु॒द्रा अ॒भितो॑ दि॒क्षु श्रि॒ताः स॑हस्र॒शोऽवै॑षाँ॒ हेळ॑ ईमहे ॥६॥ ६"
  )
  assert text_to_vipra_mula_blocks(s17, use_local_hyphenator=True, clause_newlines=True).count("<summary>मूलम्</summary>") == 1

  # 18.17: missing danda after (2) 17 must split before next mantra
  s18 = (
    "स आ॒शिषा॒ द्रवि॑णमि॒च्छमा॑नः प्रथम॒च्छदव॑राँ॒३ आवि॑वेश (२) १७\n"
    "किँस्वि॑दासीदधि॒ष्ठान॑मा॒रम्भ॑णं कत॒मत्स्वि॑त्क॒थासी॑त् ।"
  )
  assert text_to_vipra_mula_blocks(s18, use_local_hyphenator=True, clause_newlines=True).count("<summary>मूलम्</summary>") == 2

  # 31.md heading: unaccented athai... adhyayah emitted bare outside details
  s31 = (
    "अथैकत्रिंशोऽध्यायः।\n"
    "समि॑द्धो अ॒ञ्जन्कृद॑रं मती॒नां घृ॒तम॑ग्ने॒ मधु॑म॒त्पिन्व॑मानः ।"
  )
  out31 = text_to_vipra_mula_blocks(s31, use_local_hyphenator=True, clause_newlines=True)
  assert "## अथैकत्रिंशोऽध्यायः।" in out31
  assert out31.count("<summary>मूलम्</summary>") == 1


# The distilled ONNX model is git-ignored and only exists on machines that
# trained/fetched it (a clean CI checkout has no local model file).
needs_hyphenator_model = pytest.mark.skipif(
  not is_neural_hyphenator_available(),
  reason="local ONNX hyphenator model / onnxruntime not installed",
)


@needs_hyphenator_model
def test_clause_newline_guards_kanvam():
  from doc_curation.sanskrit.hyphenator.neural_slp1 import predict_slp1_probs
  from doc_curation.sanskrit.hyphenator.slp1_codec import apply_slp1_predictions_to_paragraph

  # 04.md:508: must not break line immediately after mutated halant stop (ब्रूताच्)
  s04 = "ए॒ष ते॒ जाग॑तो भा॒ग इति॑ मे॒ सोमा॑य ब्रूताच्छन्दोमा॒नानाँ॒ साम्रा॑ज्यं ग॒च्छता॒दिति॑ मे॒ सोमा॑य ब्रूतात् ॥१॥ ३२"
  out04 = apply_slp1_predictions_to_paragraph(s04, predict_slp1_probs, clause_newlines=True)
  assert "ब्रूताच्  \n" not in out04 and "ब्रूताच् \n" not in out04
  assert "ब्रूताच् छन्दोमा" in out04

  # Must not emit mid-clause newline immediately after 1-letter token (e.g. च/म)
  s_short = "सप्त॑विँशतिश्च म॒ अष्टा॑विँशतिश्च म॒ एको॑नत्रिँशच्च म एकत्रिँशच्च मे ।\n"
  out_short = apply_slp1_predictions_to_paragraph(s_short, predict_slp1_probs, clause_newlines=True)
  assert "म॒  \n" not in out_short and " म  \n" not in out_short


def test_normalize_bhashya_prose_joins_fake_breaks_and_preserves_quotes():
  from doc_curation.llm.proofreader.interleave_helper import normalize_bhashya_prose

  raw = (
    "अत्रायम् अर्थः\n\n"
    "स्पष्टः कथितः ।  \n"
    "॥\n"
    "१ ॥\n\n"
    "ततः परं मन्त्रः —\n\n"
    "> अग्नये स्वाहा\n\n"
    "इति ।"
  )
  cleaned = normalize_bhashya_prose(raw)
  assert "अत्रायम् अर्थः  \nस्पष्टः कथितः ।  \n॥ १ ॥" in cleaned
  assert "> अग्नये स्वाहा\n\nइति ।" in cleaned


def test_align_cores_to_formatted_translation_preserves_newlines():
  from doc_curation.llm.proofreader.translation_aligner import align_cores_to_formatted_translation

  cores = ["अग्निम् ईळे पुरोहितम्", "स देवाँ एह वक्षति"]
  formatted_en = "I praise Agni,\nthe household priest.\n\nMay he bring the gods hither."
  chunks = align_cores_to_formatted_translation(cores, formatted_en)
  assert len(chunks) == 2
  assert "Agni,\nthe household priest." in chunks[0]
  assert "bring the gods" in chunks[1]


def test_block_splitter_purana_regressions():
  import re
  from doc_curation.llm.proofreader.block_splitter import text_to_vipra_mula_blocks
  from doc_curation.llm.proofreader.block_auditor import audit_vipra_mula_blocks

  def _mulas(md: str) -> list[str]:
    return [
      m.group(1).strip()
      for m in re.finditer(r"<details><summary>मूलम्</summary>\s*(.*?)\s*</details>", md, flags=re.S)
    ]

  # 1. Long metre (Śārdūlavikrīḍita 38+38) + 3-line śloka + speaker lines + Markdown `  \n` in मूलम्
  sample_mixed = (
    "---\ntitle: ००१\n\n---\n"
    "दंष्ट्राग्रेणोद्धृता गौरुदधिपरिवृता पर्वतैर्निम्नगाभिः  \n"
    "साकं मृत्पिण्डवत् प्राग्बृहदुरुवपुषाऽनन्तरूपेण येन।  \n"
    "सोऽयं कंसासुरारिर्मुरनरकदशास्यान्तकृत्सर्वसंस्थः  \n"
    "कृष्णो विष्णुः सुरेशो नुदतु मम रिपूनादिदेवो वराहः॥ १.२ ॥  \n"
    "राजोवाच ।  \n"
    "भगवन् कथितं पूर्वं त्वया ऋषिवरोत्तम ।  \n"
    "द्वादश्याश्वयुजे मासि विधानं तत् कृतं मया ।  \n"
    "इदानीं कार्तिके मासि यत् स्यात् पुण्यं वदस्व मे ॥ ५०.३ ॥  \n"
    "अथ कालेन महता सा कन्याऽर्जुनकी शुभा ।  \n"
    "तपः कृत्वा चिरं कालं विष्णुं प्राप सनातनम् ॥ ८.१४ ॥  \n"
    "इति श्रीवराहपुराणे भगवच्छास्त्रे प्रथमोऽध्यायः ॥ १ ॥\n"
  )
  out_mixed = text_to_vipra_mula_blocks(sample_mixed, use_local_hyphenator=False, clause_newlines=True)
  mulas = _mulas(out_mixed)
  assert len(mulas) == 3
  assert "दंष्ट्राग्रेणोद्धृता" in mulas[0] and "॥ १.२ ॥" in mulas[0]
  assert "  \n" in mulas[0]  # Markdown hard line break preserved in मूलम्
  assert mulas[1].startswith("राजोवाच ।  \nभगवन्") and "॥ ५०.३ ॥" in mulas[1]
  assert mulas[2].startswith("अथ कालेन महता") and "॥ ८.१४ ॥" in mulas[2]
  assert "इति श्रीवराहपुराणे" in out_mixed and "इति श्रीवराहपुराणे" not in "".join(mulas)
  rep = audit_vipra_mula_blocks(out_mixed, source_md=sample_mixed, colophon_patterns=("इति श्रीवराहपुराणे",))
  assert rep.ok, rep

  # 2. Unnumbered `॥` half-verses + topic heading + decorative `॥ Speaker ॥` + non-Devanagari line + speaker shift
  sample_dd = (
    "---\ntitle: २१६\n\n---\n"
    "अथ श्रीवराहावतारः ॥  \n"
    "॥ ब्रह्मोवाच ॥  \n"
    "तस्मात्स्थानादपक्रान्ते त्र्यम्बके मृगरूपिणि ॥  \n"
    "अन्योऽन्यं मन्त्रयित्वा तु मया सह सुरोत्तमाः ॥ १ ॥  \n"
    "Gokarna Atmalinga  \n"
    "एकस्थानात्सदा यूयं प्रस्थिताः कुत्र वा सदा ॥  \n"
    "प्रेता ऊचुः ॥  \n"
    "क्षुत्पिपासातुरा नित्यं बहुदुःखसमन्विताः ॥ १३ ॥  \n"
    "तीर्थान्यूचुः ॥  \n"
    "शृणु राजन् महाबाहो यदुक्तं पूर्वजन्मनि ॥  \n"
    "तत्सर्वं कथयिष्यामि शृणुष्वैकमना नृप ॥ १४ ॥  \n"
    "समाप्तमिदं वराहमहापुराणम् ॥\n"
  )
  out_dd = text_to_vipra_mula_blocks(sample_dd, use_local_hyphenator=False, clause_newlines=True)
  mulas_dd = _mulas(out_dd)
  assert len(mulas_dd) == 4
  assert mulas_dd[0].startswith("॥ ब्रह्मोवाच ॥  \nतस्मात्स्थानादपक्रान्ते") and "॥ १ ॥" in mulas_dd[0]
  assert mulas_dd[1] == "एकस्थानात्सदा यूयं प्रस्थिताः कुत्र वा सदा ॥"
  assert mulas_dd[2].startswith("प्रेता ऊचुः ॥  \nक्षुत्पिपासातुरा")
  assert mulas_dd[3].startswith("तीर्थान्यूचुः ॥  \nशृणु राजन्") and "॥ १४ ॥" in mulas_dd[3]
  assert "अथ श्रीवराहावतारः ॥" in out_dd and "अथ श्रीवराहावतारः" not in "".join(mulas_dd)
  assert "Gokarna Atmalinga" in out_dd and "Gokarna Atmalinga" not in "".join(mulas_dd)
  assert audit_vipra_mula_blocks(out_dd, source_md=sample_dd, colophon_patterns=("समाप्तमिदं",)).ok

  # 3. Existing `<details>` blocks with internal blank lines are preserved verbatim
  existing_det = (
    "---\ntitle: ०९६\n\n---\n"
    "रुद्र उवाच ॥\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "**जयस्व** देवि **चामुण्डे** ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "जयस्व देवि चामुण्डे ॥\n"
    "</details>\n\n"
    "तस्या अनुचरा देव्यो बह्व्योऽसङ्ख्यातकोटयः ॥  \n"
    "तास्तां देवीं महाभागां परिवार्य व्यवस्थिताः ॥ ३४ ॥\n"
  )
  out_det = text_to_vipra_mula_blocks(existing_det, use_local_hyphenator=False, clause_newlines=True)
  assert out_det.count("<details open><summary>विश्वास-प्रस्तुतिः</summary>") == 2
  assert "**जयस्व** देवि **चामुण्डे** ॥" in out_det
  assert out_det.count("<details>") == 2
  assert "रुद्र उवाच ॥\n\n<details open>" in out_det

  # 4. Prose chapter with speaker opener, `यथोद्देशम्`, `तद् यथा`, and `यथा ... तद्वत्` must NOT swallow sentences
  prose_sample = (
    "रुद्र उवाच ।  \n"
    "अथ नदीनामवतारं श्रृणुत ।  \n"
    "यथोद्देशं सा चानेकशतसहस्त्रपर्वतानां दारयन्ती गां गतेति गङ्गेत्युच्यते । "
    "तत्र केतुमालाः सर्वे जनपदाः । कृष्णवर्णाः पुरुषा महाबलिनः । "
    "शाल्मलं यथा सुरोदेनावृतं तद्वत् सुरोदोऽपि तद्विगुणेन गोमेदेनावृतः । "
    "तत्र च प्रधानपर्वतौ द्वावेव ।\n"
  )
  out_prose = text_to_vipra_mula_blocks(prose_sample, use_local_hyphenator=False, clause_newlines=True)
  assert len(_mulas(out_prose)) == 6

  # 5. GRETIL pāda-tagged Śiva Purāṇa lines (`॥ ॥१,१।१अब्।` / `॥ ॥१,१।१च्द्।`) + 4-pāda Śārdūlavikrīḍita
  siva_and_sardula = (
    "यस्मात् सर्वम् इदं प्रपञ्चरचितं मायाजगज् जायते ।  \n"
    "यस्मिंस् तिष्ठति याति चान्तसमये कल्पानुकल्पे पुनः ।  \n"
    "यं ध्यात्वा मुनयः प्रपञ्चरहितं विन्दन्ति मोक्षं ध्रुवं ।  \n"
    "तं वन्दे पुरुषोत्तमाख्यम् अमलं नित्यं विभुं निश्चलम् ॥ १ ॥\n\n"
    "व्यास उवाच  \n"
    "धर्मक्षेत्रे महाक्षेत्रे गङ्गाकालिन्दिसङ्गमे ॥ ॥१,१।१अब्।  \n"
    "प्रयागे परमे पुण्ये ब्रह्मलोकस्य वर्त्मनि ॥ ॥१,१।१च्द्।  \n"
    "मुनयः शंसितात्मनस्सत्यव्रतपरायणाः ॥ ॥१,१।२अब्।  \n"
    "महौजसो महाभागा महासत्रं वितेनिरे ॥ ॥१,१।२च्द्।\n"
  )
  out_siva = text_to_vipra_mula_blocks(siva_and_sardula, use_local_hyphenator=False, clause_newlines=True)
  mulas_siva = _mulas(out_siva)
  assert len(mulas_siva) == 3
  assert "यस्मात् सर्वम्" in mulas_siva[0] and "॥ १ ॥" in mulas_siva[0]
  assert "व्यास उवाच" in mulas_siva[1] and "१,१।१च्द्।" in mulas_siva[1]
  assert "मुनयः शंसितात्मन" in mulas_siva[2] and "१,१।२च्द्।" in mulas_siva[2]


def test_translation_classifier_rust_parity():
  from doc_curation.translation.classifier import classify_paragraph, score_paragraph

  assert classify_paragraph("यह एक अच्छी पुस्तक है ।") == "hindi"
  assert classify_paragraph("गोविन्दः अमृतम् इत्युक्तम् ।") == "sanskrit"
  assert classify_paragraph("अथ त-\nथा हि") == "sanskrit"
  assert classify_paragraph("को") == "unknown"
  assert classify_paragraph("है") == "hindi"
  h, s = score_paragraph("अस्य अर्थः स्पष्टः है")
  assert h == 1 and s >= 3


def test_block_splitter_empty_mula_guard_and_inline_anno():
  from doc_curation.llm.proofreader.block_splitter import text_to_vipra_mula_blocks

  # Standalone annotation-only text must not emit an empty <summary>मूलम्</summary> block
  raw = "+++(only editorial note)+++\n\nधर्मः परमो जयति ॥\n"
  out = text_to_vipra_mula_blocks(raw, use_local_hyphenator=False, clause_newlines=True)
  assert "<details><summary>मूलम्</summary>\n\n</details>" not in out
  assert "धर्मः परमो जयति ॥" in out


def test_translation_matcher_ignores_bracket_markers_and_aligner_tabs(tmp_path):
  from doc_curation import _core
  from doc_curation.llm.translation_matcher import _has_bare_devanagari, insert_translation_details

  # [[...]] page/note markers with Devanagari inside must not block matching as bare Devanagari
  assert not _has_bare_devanagari("[[पृष्ठम् १२]]\n\n<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nरामः।\n</details>")

  # Align prompt parser handles tab/space runs around headers
  prompt = (
    "CORE TEXTS:\n"
    "core[0]:\tरामः गच्छति।\n"
    "core[1]:   सीता पश्यति।\n\n"
    "TRANSLATION WORDS:\n"
    "Rama goes. Sita sees.\n"
  )
  parsed = _core.parse_translation_matcher_prompt(prompt)
  assert parsed["c_start"] == 0
  assert parsed["cores"] == ["रामः गच्छति।", "सीता पश्यति।"]
  assert parsed["en_words"] == ["Rama", "goes.", "Sita", "sees."]
  assert parsed["upcoming_cores"] == []

  md = tmp_path / "01.md"
  tr = tmp_path / "tr.md"
  md.write_text(
    "+++\ntitle = \"01\"\n+++\n"
    "[[पृष्ठम् १२]]\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nरामः वनं गच्छति।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nरामः वनं गच्छति।\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nसीता वनं पश्यति।\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nसीता वनं पश्यति।\n</details>\n",
    encoding="utf-8",
  )
  tr.write_text("+++\ntitle = \"tr\"\n+++\nRama goes to the forest. Sita sees the forest.\n", encoding="utf-8")

  def _gen(p):
    return '{"starts": {"0": 0, "1": 5}, "skip": [], "next_en": 9}'

  res = insert_translation_details(str(md), str(tr), generate_fn=_gen)
  assert res["status"] == "done"
  updated = md.read_text(encoding="utf-8")
  assert updated.count("<summary>Translation</summary>") == 2
  assert "Rama goes to the forest." in updated
  assert "Sita sees the forest." in updated




