"""Unit and end-to-end fixture tests for ``daxinatya_merger``."""
from __future__ import annotations

from pathlib import Path

from doc_curation.md.content_processor.details import common as details_common
from doc_curation_projects.puraaNa.mahaabhaarata import daxinatya_merger as dm


def _make_km_chapter(
  *,
  title: str = "००१",
  vishaya: str = "अनुक्रमणम्",
  clusters: list[tuple[str, str, str]] | None = None,
  colophon: str = "इति श्रीमन्महाभारते आदिपर्वणि प्रथमोऽध्यायः ॥ १ ॥",
  tika_colophon: str = "इति टिप्पणे प्रथमोऽध्यायः ॥ १ ॥",
  extra_top: list[tuple[str, str]] | None = None,
  tippani: str = "",
) -> str:
  parts = [f'+++\ntitle = "{title}"\nunicode_script = "devanagari"\n+++\n']
  top_blocks: list[tuple[str, str]] = list(extra_top or [])
  if vishaya:
    top_blocks.append(("विषयः", vishaya))
  if top_blocks:
    inner = "\n\n".join(f"<details><summary>{t}</summary>\n\n{b}\n</details>" for t, b in top_blocks)
    parts.append(f"<details><summary>सर्वाष् टीकाः</summary>\n\n{inner}\n</details>")

  for vp, mula, tika in clusters or []:
    inner = [f"<details><summary>मूलम्</summary>\n\n{mula}\n</details>"]
    if tika:
      inner.append(f"<details><summary>टीका</summary>\n\n{tika}\n</details>")
    if tippani:
      inner.append(f"<details open><summary>विश्वास-टिप्पनी</summary>\n\n{tippani}\n</details>")
    parts.append(
      f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp}\n</details>\n\n"
      f"<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(inner) + "\n</details>"
    )

  end_inner = []
  if colophon:
    end_inner.append(f"<details><summary>मूलम् (समाप्तिः)</summary>\n\n{colophon}\n</details>")
  if tika_colophon:
    end_inner.append(f"<details><summary>टीका (समाप्तिः)</summary>\n\n{tika_colophon}\n</details>")
  if end_inner:
    parts.append("<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(end_inner) + "\n</details>")

  return "\n\n".join(parts) + "\n"


def test_parse_pm_strips_missing_notes_and_extracts_unwrapped_madhva():
  pm_md = """+++
title = "०४२"
+++
<details><summary>विषयः</summary>

सनत्सुजातेन धृतराष्ट्रं प्रति उपदेशः ।
</details>

वैशम्पायनः
ततो राजा धृतराष्ट्रो मनीषी
सम्पूज्य तं धर्मभृतां वरिष्ठम्[^missing] ।
सनत्कुमारं रहिते महात्मा
पप्रच्छ बुद्धिं परमां बुभूषन् (सर्व)॥१॥

<details><summary>लक्षालङ्कारः</summary>

सनत्कुमारं रहित इत्यत्र रहिते जनरहिते स्थले[^१] ।
</details>

पुरुषश्चाप्रमेयात्मा इत्यत्र ऋषयः इति भावः ।

श्रीवादिराजभगवत्पादविरचितसनत्सुजातीयवाक्यार्थः
मुद्रापुस्तकशङ्खाक्षविद्योतितकराम्बुज ।
हृद्यवेष हयग्रीव मद्ध्यानविषयो भव ॥१॥
ॐ ॥ ‘मृत्युर्नास्तीति भारत ॥’ इति विदुरवाक्यात् ।
(भा.श्री.) अनुक्तं यदि ते किञ्चित् । इह भावः ।
धृतराष्ट्रः
सनत्सुजात यदिमं शृणोमि
मृत्युर्हि नास्तीति तवोपदेशम्[^missing] ॥२॥

॥ इति श्रीमन्महाभारते उद्योगपर्वणि द्विचत्वारिंशोऽध्यायः ॥४२॥

<details><summary>लक्षालङ्कारः</summary>

यत् यस्मात् मृत्युर्नास्तीति तवोपदेशं शृणोमि ॥
</details>

श्रीमन्महाभारततात्पर्यनिर्णयः
(अध्यायः २४)
तमोनिहत्यै महाभारततात्पर्यनिर्णयःनिजबोधविग्रहम् ॥
(!! इल्लि तात्पर्यनिर्णयवु बिट्टुहोगिदेये? नोडबेकु)

[^१]: एकान्ते स्थले ।
[^missing]: Footnote missing.
"""
  ch = dm.parse_pm_chapter(pm_md)
  assert ch.vishaya == "सनत्सुजातेन धृतराष्ट्रं प्रति उपदेशः ।"
  assert len(ch.units) == 2
  assert ch.units[0].speaker == "वैशम्पायनः"
  assert "[^missing]" not in ch.units[0].full_mula
  assert "[^१]: एकान्ते स्थले ।" in ch.units[0].laxalankara
  assert "पुरुषश्चाप्रमेयात्मा इत्यत्र" in ch.units[0].laxalankara
  assert "मुद्रापुस्तकशङ्खाक्ष" in ch.units[0].vadiraja
  assert "अनुक्तं यदि ते किञ्चित्" in ch.units[0].bharata_shri
  # Post-colophon लक्षालङ्कारः attaches to verse 2 (not swallowed by colophon!)
  assert "यत् यस्मात् मृत्युर्नास्तीति" in ch.units[1].laxalankara
  assert "द्विचत्वारिंशोऽध्यायः" in ch.colophon
  assert "निजबोधविग्रहम्" in ch.tatparyanirnaya
  assert "महाभारततात्पर्यनिर्णयःनिज" not in ch.tatparyanirnaya
  assert "बिट्टुहोगिदेये" not in ch.tatparyanirnaya


def test_speaker_equivalence_and_trivial_diff_suppression():
  km_md = _make_km_chapter(
    extra_top=[("नमस्कारः", "श्रीवेदव्यासाय नमः"), ("भागसूचना", "आदिपर्व")],
    clusters=[
      (
        "धृत-राष्ट्र उवाच धर्मेण वर्तताम् ॥ १ ॥",
        "वैशम्पायन उवाच\nधृतराष्ट्रो महात्माऽथ धर्मं पप्रच्छ वै मुनिम् ॥ १ ॥",
        "1-1-1 महात्मेति विशेषणम् ।",
      ),
      (
        "सत्त्वं रजः तमः चेति गुणाः प्रोक्ताः ॥ २ ॥",
        "सौतिरुवाच\nसत्त्वं रजस्तमश्चेति त्रयो देहे व्यवस्थिताः ॥ २ ॥",
        "",
      ),
      (
        "अन्यः पाठः अत्र पठ्यते ॥ ३ ॥",
        "अर्जुन उवाच\nअहं युद्धं करिष्यामि न भयं विद्यते मम ॥ ३ ॥",
        "",
      ),
    ],
    tippani="प्रमाद-संशोधनम्",
  )
  pm_md = """+++
title = "००१"
+++
<details><summary>विषयः</summary>

(??)
</details>

वैशम्पायनः
धृतराष्ट्रोमहात्माथ धर्मं पप्रच्छ वै मुनिम् (सर्व)[^missing] ॥१॥

<details><summary>लक्षालङ्कारः</summary>

मुनिं सनत्सुजातम् ।
</details>

सूतः
सत्त्वं रजस्तमश्चेति त्रयो देहे व्यवस्थिताः॥२॥

युधिष्ठिरः
अहं युद्धं न यास्यामि भयं मे महदस्ति हि॥३॥

एषोऽधिकः पालिमारुश्लोकः पठ्यते प्रसंगतः ॥४॥

॥ इति श्रीमन्महाभारते आदिपर्वणि प्रथमोऽध्यायः ॥१॥
महाभारततात्पर्यनिर्णयः (अ.१/श्लो.५)
नारायणाय नमः ॥

[^missing]: Footnote missing.
"""
  merged_list, stats = dm.merge_pm_chapters_into_km_files([km_md], [pm_md])
  merged = merged_list[0]
  assert details_common.has_balanced_details(merged)
  # Trivial space/avagraha/speaker/(सर्व) differences in v1 & v2 do NOT trigger मूलम् (पालिमारु-पाठः)
  assert stats.get("skipped_identical_pm_mula") == 2
  # Only v3 + extra v4 have PM mula
  assert merged.count(f"<summary>{dm.PM_MULA_TITLE}</summary>") == 2
  assert "अहं युद्धं न यास्यामि" in merged
  assert f"<summary>{dm.VP_EXTRA_PM_TITLE}</summary>" in merged
  # KM titles suffixed cleanly, non-KM titles preserved verbatim
  assert f"<summary>{dm.KM_MULA_TITLE}</summary>" in merged
  assert f"<summary>{dm.KM_MULA_CLOSING_TITLE}</summary>" in merged
  assert f"<summary>{dm.KM_VISHAYA_TITLE}</summary>" in merged
  assert "<summary>नमस्कारः</summary>" in merged
  assert "<summary>भागसूचना</summary>" in merged
  assert "<summary>टीका</summary>" in merged
  assert "<summary>टीका (समाप्तिः)</summary>" in merged
  assert "<summary>विश्वास-टिप्पनी</summary>" in merged
  assert "<summary>मूलम्</summary>" not in merged
  # Non-Devanagari PM (??) visaya discarded
  assert dm.PM_VISHAYA_TITLE not in merged
  # माध्वम् wrapper wraps लक्षालङ्कारः and श्रीमन्महाभारततात्पर्यनिर्णयः
  assert f"<summary>{dm.MADHVA_SUBGROUP}</summary>" in merged
  assert f"<summary>{dm.LAXALANKARA_TITLE}</summary>" in merged
  assert f"<summary>{dm.TATPARAYA_TITLE}</summary>" in merged
  # Verify TN sits inside माध्वम् inside closing सर्वाष् टीकाः
  closing_pos = merged.rfind("<summary>सर्वाष् टीकाः</summary>")
  madhva_closing_pos = merged.rfind(f"<summary>{dm.MADHVA_SUBGROUP}</summary>")
  tp_pos = merged.rfind(f"<summary>{dm.TATPARAYA_TITLE}</summary>")
  assert closing_pos < madhva_closing_pos < tp_pos
  assert "[^missing]" not in merged


def test_split_km_1_to_N_with_js_include_and_m_to_1_merge():
  km_idx = """+++
title = "+अनुक्रमणिका"
+++
<details open><summary>विश्वास-प्रस्तुतिः</summary>

नारायणं नमस्कृत्य ॥ १ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

नारायणं नमस्कृत्य नरं चैव नरोत्तमम् ॥ १ ॥
</details>
</details>

<div class="js_include" includetitle="true" url="sRShTikathA/"></div>

<details open><summary>विश्वास-प्रस्तुतिः</summary>

तपो न कल्कः ॥ ३ ॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम्</summary>

तपो न कल्कोऽध्ययनं न कल्कः ॥ ३ ॥
</details>
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>मूलम् (समाप्तिः)</summary>

इति अनुक्रमणिकापर्वणि प्रथमोऽध्यायः ॥ १ ॥
</details>
</details>
"""
  km_sub = _make_km_chapter(
    title="सृष्टिकथा",
    vishaya="",
    clusters=[("ब्रह्मा सृजति विश्वम् ॥ २ ॥", "ब्रह्मा देवादीन् सृजति ततः ॥ २ ॥", "")],
    colophon="",
    tika_colophon="",
  )
  pm_one = """+++
title = "००१"
+++
नारायणं नमस्कृत्य नरं चैव नरोत्तमम् ॥१॥

<details><summary>लक्षालङ्कारः</summary>

नरः अर्जुनः ।
</details>

ब्रह्मा देवादीन् सृजति ततः ॥२॥

<details><summary>लक्षालङ्कारः</summary>

सृष्टिप्रकारमाह ।
</details>

तपो न कल्कोऽध्ययनं न कल्कः ॥३॥

<details><summary>लक्षालङ्कारः</summary>

कल्कः पापम् ।
</details>
"""
  merged_list, _ = dm.merge_pm_chapters_into_km_files([km_idx, km_sub], [pm_one])
  assert len(merged_list) == 2
  out_idx, out_sub = merged_list
  assert details_common.has_balanced_details(out_idx)
  assert details_common.has_balanced_details(out_sub)
  assert "नरः अर्जुनः ।" in out_idx
  assert "कल्कः पापम् ।" in out_idx
  assert "सृष्टिप्रकारमाह ।" in out_sub
  assert '<div class="js_include" includetitle="true" url="sRShTikathA/"></div>' in out_idx
  # Conflicting speaker alone on same body still triggers PM mula
  assert not dm.is_same_mula_pm_km(
    "अर्जुन उवाच\nअहं युद्धं करिष्यामि ॥ १ ॥",
    [dm.PmUnit(idx=0, speaker="युधिष्ठिरः", body="अहं युद्धं करिष्यामि ॥ १ ॥")],
  )


def test_standalone_pm_chapter_and_index_tatparya(tmp_path: Path):
  pm_only = """+++
title = "२५८"
+++
<details><summary>विषयः</summary>

जयद्रथपराजयः ।
</details>

वैशम्पायनः
ततो घोरतरः शब्दो वने समभवत् तदा ॥१॥

<details><summary>लक्षालङ्कारः</summary>

घोरतर इति विशेषः ।
</details>

॥ इति श्रीमन्महाभारते वनपर्वणि अष्टपञ्चाशदधिकद्विशततमोऽध्यायः ॥२५८॥
महाभारततात्पर्यनिर्णयः (अ.२२)
ततो भीमार्जुनौ क्रुद्धौ जघ्नतुस्तस्य सैनिकान् ॥
"""
  converted = dm.convert_standalone_pm_chapter(pm_only, title="२५८")
  assert details_common.has_balanced_details(converted)
  assert f"<summary>{dm.PM_VISHAYA_TITLE}</summary>" in converted
  assert f"<summary>{dm.VP_EXTRA_PM_TITLE}</summary>" in converted
  assert f"<summary>{dm.PM_MULA_TITLE}</summary>" in converted
  assert f"<summary>{dm.LAXALANKARA_TITLE}</summary>" in converted
  assert f"<summary>{dm.TATPARAYA_TITLE}</summary>" in converted
  assert converted.count(f"<summary>{dm.MADHVA_SUBGROUP}</summary>") == 2

  idx_raw = '+++\ntitle = "+वनपर्व"\n+++\n'
  updated_idx = dm.merge_tatparya_into_index_markdown(idx_raw, "(अ.२२)\nश्लोकः ॥")
  assert f"<summary>{dm.MADHVA_SUBGROUP}</summary>" in updated_idx
  assert f"<summary>{dm.TATPARAYA_TITLE}</summary>" in updated_idx
  # Idempotent second call
  assert dm.merge_tatparya_into_index_markdown(updated_idx, "(अ.२२)\nश्लोकः ॥") == updated_idx
  # Transposed verse across recensions attaches rather than duplicating
  km_t = _make_km_chapter(
    clusters=[
      ("आद्यः ॥ १ ॥", "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥ १ ॥", ""),
      ("द्वितीयः ॥ २ ॥", "भीष्मद्रोणप्रमुखतः सर्वेषां च महीक्षिताम् ॥ २ ॥", ""),
      ("तृतीयः ॥ ३ ॥", "दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा ॥ ३ ॥", ""),
    ]
  )
  pm_t = """+++
title = "००१"
+++
धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥१॥
दृष्ट्वा तु पाण्डवानीकं व्यूढं दुर्योधनस्तदा ॥२॥
भीष्मद्रोणप्रमुखतः सर्वेषां च महीक्षिताम् ॥३॥
"""
  merged_t, st_t = dm.merge_pm_chapters_into_km_files([km_t], [pm_t])
  assert st_t.get("extra_pm_units", 0) == 0
  assert dm.VP_EXTRA_PM_TITLE not in merged_t[0]
  # Multi-line sub-parva colophons & samapta lines stay in colophon (never extra_pm_units)
  pm_col = """+++
title = "३००"
+++
श्लोकार्धं प्रथमं प्रोक्तं द्वितीयं शृणु भारत ॥१॥
इति श्रीमन्महाभारते वनपर्वणि त्रिशततमोऽध्यायः ॥३००॥
आरणेयपर्वणि मृगान्वेषणे प्रथमोऽध्यायः ॥१॥
॥ समाप्तम् आरणेयपर्व ॥
"""
  ch_col = dm.parse_pm_chapter(pm_col)
  assert len(ch_col.units) == 1
  assert "आरणेयपर्वणि मृगान्वेषणे" in ch_col.colophon
  assert "समाप्तम् आरणेयपर्व" in ch_col.colophon
  # Post-merge cleanup folds any leaked sub-colophon cluster into closing मूलम् (समाप्तिः)
  leaked_md = f"""+++
title = "३००"
+++
<details open><summary>{dm.VP_EXTRA_PM_TITLE}</summary>

आरणेयपर्वणि मृगान्वेषणे प्रथमो ऽध्यायः ॥१॥
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>{dm.PM_MULA_TITLE}</summary>

आरणेयपर्वणि मृगान्वेषणे प्रथमोऽध्यायः ॥१॥
</details>
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>{dm.PM_MULA_CLOSING_TITLE}</summary>

इति श्रीमन्महाभारते वनपर्वणि त्रिशततमोऽध्यायः ॥३००॥
</details>
</details>
"""
  folded_md, n_folded = dm.fold_leaked_colophon_clusters_in_text(leaked_md)
  assert n_folded == 1
  assert dm.VP_EXTRA_PM_TITLE not in folded_md
  assert "आरणेयपर्वणि मृगान्वेषणे" in folded_md
  assert details_common.has_balanced_details(folded_md)
  # Spacing + merger-veto safety in _hyphenate_pm_text
  hy = dm._hyphenate_pm_text("धर्मार्थकामाः पाण्डवाः॥१८॥")
  assert " ॥ १८ ॥" in hy
  assert "धर्म-अर्थ" not in hy
  p_sarva = tmp_path / "sarva_tag.md"
  p_sarva.write_text(
    f"+++\ntitle = 'test'\n+++\n\n<details open><summary>{dm.VP_EXTRA_PM_TITLE}</summary>\n\n"
    f"तं(सर्व)॥८४॥\n</details>\n\n<details><summary>सर्वाष् टीकाः</summary>\n"
    f"<details><summary>{dm.PM_MULA_TITLE}</summary>\n\nतं (सर्व)॥८४॥\n</details>\n</details>\n",
    encoding="utf-8",
  )
  assert dm._refine_extra_pm_worker(str(p_sarva)) == (str(p_sarva), 1, True)
  assert "तं ॥ ८४ ॥" in p_sarva.read_text(encoding="utf-8")

  # Guarded token-map collection and batch curation on PM extra blocks
  sarva_tok = tmp_path / "sarva_tok"
  sarva_tok.mkdir()
  tok_file = sarva_tok / "001.md"
  tok_file.write_text(
    f"+++\ntitle = '001'\n+++\n\n<details open><summary>{dm.VP_EXTRA_PM_TITLE}</summary>\n\n"
    f"सुपुण्यगन्धाभिरलङ्कृताभि-  \nएवमृग्भिश्चान्यैरस्तुवत् ॥ १ ॥\n</details>\n\n"
    f"<details><summary>सर्वाष् टीकाः</summary>\n"
    f"<details><summary>{dm.PM_MULA_TITLE}</summary>\n\n"
    f"सुपुण्यगन्धाभिरलङ्कृताभि-  \nएवमृग्भिश्चान्यैरस्तुवत् ॥१॥\n</details>\n</details>\n",
    encoding="utf-8",
  )
  collected = dm.collect_long_tokens_in_extra_pm_blocks(sarva_tok, min_slp1_chars=20)
  assert "सुपुण्यगन्धाभिरलङ्कृताभि" in collected
  assert "एवमृग्भिश्चान्यैरस्तुवत्" in collected
  raw_toks = {
    "सुपुण्यगन्धाभिरलङ्कृताभि": "सुपुण्य-गन्धाभिर् अलङ्कृताभि",
    "एवमृग्भिश्चान्यैरस्तुवत्": "एवम् ऋग्भिश् चान्यैर् अस्तुवत्",
    "प्रत्यजानन्नरिन्दम": "प्रत्यजानन् अरिन्दम",  # rejected bad edit
  }
  dry_stats = dm.apply_token_map_to_extra_pm_blocks(sarva_tok, raw_toks, apply=False)
  assert dry_stats["accepted_keys"] == 2 and dry_stats["rejected_keys"] == 1
  assert dry_stats["files_modified"] == 1 and dry_stats["token_replacements"] == 2
  assert "सुपुण्य-गन्धाभिर्" not in tok_file.read_text(encoding="utf-8")

  live_stats = dm.apply_token_map_to_extra_pm_blocks(sarva_tok, raw_toks, apply=True)
  assert live_stats["files_modified"] == 1 and live_stats["unbalanced"] == 0
  updated_tok_txt = tok_file.read_text(encoding="utf-8")
  assert "सुपुण्य-गन्धाभिर् अलङ्कृताभि-" in updated_tok_txt
  assert "एवम् ऋग्भिश् चान्यैर् अस्तुवत् ॥ १ ॥" in updated_tok_txt


def test_end_to_end_run_pipeline(tmp_path: Path):
  km_root = tmp_path / "kumbhakoNam"
  pm_root = tmp_path / "pAlimAru-saMskaraNam"
  target_root = tmp_path / "dAxinAtya-pAThaH"

  (km_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva").mkdir(parents=True)
  (km_root / "_index.md").write_text('+++\ntitle = "+कुम्भकोणम्"\n+++\n', encoding="utf-8")
  (km_root / "sarva-prastutiH/_index.md").write_text('+++\ntitle = "+सर्व-प्रस्तुतिः"\n+++\n', encoding="utf-8")
  (km_root / "sarva-prastutiH/01_Adiparva/_index.md").write_text('+++\ntitle = "+०१ आदिपर्व"\n+++\n', encoding="utf-8")
  (km_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva/_index.md").write_text(
    '+++\ntitle = "+०१ अनुक्रमणिका"\n+++\n', encoding="utf-8"
  )
  (km_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva/001.md").write_text(
    _make_km_chapter(
      title="००१",
      clusters=[
        (
          "धर्म-क्षेत्रे कुरु-क्षेत्रे ॥ १ ॥",
          "धृतराष्ट्र उवाच\nधर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥ १ ॥",
          "1-1-1 धर्मक्षेत्रे कुरुक्षेत्रे ।",
        ),
        (
          "जयं तु पाण्डवाः प्राप्ताः ॥ २ ॥",
          "सञ्जय उवाच\nजयं तु पाण्डवाः प्राप्ता धर्मशीला महाबलाः ॥ २ ॥",
          "",
        ),
      ],
    ),
    encoding="utf-8",
  )
  (km_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva/002.md").write_text(
    _make_km_chapter(
      title="००२",
      clusters=[("केवलं कुम्भकोण-श्लोकः ॥ १ ॥", "कौन्तेयो युद्धमातिष्ठत् सर्वशत्रुनिवारणः ॥ १ ॥", "")],
    ),
    encoding="utf-8",
  )

  (pm_root / "laxAlankAraH/01_Adiparva/01_anukramaNikAparva").mkdir(parents=True)
  (pm_root / "parichayaH.md").write_text('+++\ntitle = "परिचयः"\n+++\nपरिचयः\n', encoding="utf-8")
  (pm_root / "footnotes.txt").write_text("[^1]: test\n", encoding="utf-8")
  (pm_root / "tAtparyanirNaya.txt").write_text("तात्पर्यनिर्णयः\n", encoding="utf-8")
  (pm_root / "laxAlankAraH/01_Adiparva/_index.md").write_text(
    '+++\ntitle = "०१"\n+++\nमहाभारततात्पर्यनिर्णयः (अ.१)\nश्लोकसारः ॥\n',
    encoding="utf-8",
  )
  (pm_root / "laxAlankAraH/01_Adiparva/01_anukramaNikAparva/001.md").write_text(
    """+++
title = "००१"
+++
धृतराष्ट्रः
धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥१॥

<details><summary>लक्षालङ्कारः</summary>

धर्मक्षेत्रे पुण्यभूमिः ।
</details>

सञ्जयः
जयं तु पाण्डवाः प्राप्ता धर्मशीला महाबलाः ॥२॥
""",
    encoding="utf-8",
  )
  (pm_root / "laxAlankAraH/01_Adiparva/01_anukramaNikAparva/003.md").write_text(
    """+++
title = "००३"
+++
वैशम्पायनः
पृथिव्यां सर्वभूतानां पालिमारुविशेषतः ॥१॥
""",
    encoding="utf-8",
  )

  res = dm.run_pipeline(
    km_root=km_root,
    pm_root=pm_root,
    target_root=target_root,
    max_workers=1,
    cleanup_pm=True,
  )
  assert res["failures"] == 0
  assert res.get("pm_deleted") == 1
  assert not pm_root.exists()
  assert not km_root.exists()
  assert 'title = "+दाक्षिणात्य-पाठः"' in (target_root / "_index.md").read_text(encoding="utf-8")
  assert (target_root / "meta/parichayaH.md").exists()
  assert (target_root / "meta/footnotes.txt").exists()
  assert (target_root / "meta/tAtparyanirNaya.txt").exists()
  assert (target_root / "meta/_index.md").exists()
  merged_001 = (target_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva/001.md").read_text(
    encoding="utf-8"
  )
  assert dm.KM_MULA_TITLE in merged_001
  assert dm.LAXALANKARA_TITLE in merged_001
  assert dm.MADHVA_SUBGROUP in merged_001
  assert dm.PM_MULA_TITLE not in merged_001
  # KM-only 002 renamed cleanly
  km_only_002 = (target_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva/002.md").read_text(
    encoding="utf-8"
  )
  assert dm.KM_MULA_TITLE in km_only_002
  # Index TN attached
  pv_idx = (target_root / "sarva-prastutiH/01_Adiparva/_index.md").read_text(encoding="utf-8")
  assert dm.TATPARAYA_TITLE in pv_idx
  # Standalone PM 003 added cleanly
  pm_003 = list((target_root / "sarva-prastutiH/01_Adiparva/01_anukramaNikAparva").glob("*_003.md"))
  assert len(pm_003) == 1
  assert details_common.has_balanced_details(pm_003[0].read_text(encoding="utf-8"))
