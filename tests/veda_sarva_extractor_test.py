"""Unit tests for extracting orphaned inline `सर्वाष् टीकाः` blocks into missing static files."""
from __future__ import annotations

import pathlib

import pytest

from doc_curation.md.content_processor.include import seeker as include_seeker
from doc_curation_projects.veda.dedup.sarva_extractor import (
  discover_candidate_host_files,
  extract_missing_sarva_tikas,
)


def _write(path: pathlib.Path, content: str) -> pathlib.Path:
  path.parent.mkdir(parents=True, exist_ok=True)
  path.write_text(content, encoding="utf-8")
  return path


def test_extract_missing_sarva_tikas_dry_run_apply_prefill_and_transitive(tmp_path: pathlib.Path) -> None:
  vp_fp = _write(
    tmp_path / "vedAH_yajuH/static/taittirIyam/AraNyakam/Rk/vishvAsa-prastutiH/06/30_uttame.md",
    '+++\ntitle = "३० उत्तमे \\"शिखरे\\""\n+++\n\nउत्तमे᳓ शि᳓खरे देवि ॥\n',
  )
  sarva_fp = tmp_path / "vedAH_yajuH/static/taittirIyam/AraNyakam/Rk/sarvASh_TIkAH/06/30_uttame.md"

  host_fp = _write(
    tmp_path / "vedAH_yajuH/content/taittirIyam/AraNyakam/sarva-prastutiH/06/_index.md",
    """+++
title = "०६ महान्"
+++

<div class="js_include" newlevelforh1="3" title="विश्वास-प्रस्तुतिः" unfilled url="/vedAH_yajuH/taittirIyam/AraNyakam/Rk/vishvAsa-prastutiH/06/30_uttame.md">
<details open><summary><h3>विश्वास-प्रस्तुतिः …{Loading}…</h3></summary>

उत्तमे᳓ शि᳓खरे देवि ॥
</details>
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>त्रिभुवनः</summary>

Go comfortably as a goddess.
</details>

<details><summary>मूलम्</summary>

उ॒त्तमे॑ शिख॑रे दे॒वी ।
</details>
</details>
""",
  )

  # Transitive container holding an already-prefilled copy of `_index.md`.
  combined_fp = _write(
    tmp_path / "vedAH_yajuH/content/taittirIyam/AraNyakam/sarva-prastutiH/all.md",
    f"""+++
title = "All"
+++

<div class="js_include" newlevelforh1="2" title="०६ महान्" url="/vedAH_yajuH/taittirIyam/AraNyakam/sarva-prastutiH/06/_index.md">
{host_fp.read_text(encoding="utf-8").split("+++", 2)[2].strip()}
</div>
""",
  )

  content_root = tmp_path / "vedAH_yajuH/content"
  dry = extract_missing_sarva_tikas(
    [host_fp],
    hugo_base_dir=str(tmp_path),
    dry_run=True,
    transitive_roots=[content_root],
  )
  assert dry["created_sarva"] == [sarva_fp]
  assert dry["updated_hosts"] == [host_fp]
  assert dry["skipped"] == []
  assert not sarva_fp.exists()
  assert '<details><summary>सर्वाष् टीकाः</summary>' in host_fp.read_text(encoding="utf-8")

  res = extract_missing_sarva_tikas(
    [host_fp],
    hugo_base_dir=str(tmp_path),
    dry_run=False,
    prefill=True,
    transitive_roots=[content_root],
  )
  assert res["created_sarva"] == [sarva_fp]
  assert res["updated_hosts"] == [host_fp]
  assert res["transitive_prefills"] == [combined_fp]
  assert res["skipped"] == []

  sarva_txt = sarva_fp.read_text(encoding="utf-8")
  assert sarva_txt.startswith('+++\ntitle = "३० उत्तमे \\"शिखरे\\""\n\n+++\n')
  assert "<summary>त्रिभुवनः</summary>" in sarva_txt
  assert "<summary>मूलम्</summary>" in sarva_txt
  assert include_seeker.has_balanced_tags(sarva_txt)

  host_txt = host_fp.read_text(encoding="utf-8")
  assert 'newlevelforh1="3"' in host_txt
  assert 'url="/vedAH_yajuH/taittirIyam/AraNyakam/Rk/sarvASh_TIkAH/06/30_uttame.md"' in host_txt
  assert "Go comfortably as a goddess." in host_txt
  assert '<details><summary>सर्वाष् टीकाः</summary>' not in host_txt
  assert include_seeker.has_balanced_tags(host_txt)
  assert vp_fp.exists()

  combined_txt = combined_fp.read_text(encoding="utf-8")
  assert "sarvASh_TIkAH/06/30_uttame.md" in combined_txt
  assert "Go comfortably as a goddess." in combined_txt

  # Re-running is idempotent.
  again = extract_missing_sarva_tikas(
    hugo_base_dir=str(tmp_path),
    dry_run=False,
    transitive_roots=[content_root],
  )
  assert again == {"created_sarva": [], "updated_hosts": [], "transitive_prefills": [], "skipped": []}


def test_extract_missing_sarva_tikas_shared_missing_existing_and_discovery(tmp_path: pathlib.Path) -> None:
  _write(
    tmp_path / "vedAH_yajuH/static/ts/Rk/vishvAsa-prastutiH/01/01_agni.md",
    '+++\ntitle = "०१ अग्निः"\n+++\n\nअग्नि᳓म् ईळे ।\n',
  )
  existing_vp = _write(
    tmp_path / "vedAH_yajuH/static/ts/Rk/vishvAsa-prastutiH/01/02_existing.md",
    '+++\ntitle = "०२ विद्यमानः"\n+++\n\nइषे᳓ त्वा ।\n',
  )
  assert existing_vp.exists()
  _write(
    tmp_path / "vedAH_yajuH/static/ts/Rk/sarvASh_TIkAH/01/02_existing.md",
    '+++\ntitle = "०२ विद्यमानः"\n+++\n\n<details><summary>सायणः</summary>\n\nExisting.\n</details>\n',
  )

  # Repeated VP URL across the same host with identical commentary, plus an existing target to skip.
  host_a = _write(
    tmp_path / "vedAH_yajuH/content/ts/sarva-prastutiH/a.md",
    """+++
title = "A"
+++

<div class="js_include" newlevelforh1="4" title="विश्वास-प्रस्तुतिः" unfilled url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/01/01_agni.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>भट्टभास्कर-टीका</summary>

भास्करः १।
</details>
</details>

<div class="js_include" newlevelforh1="4" title="विश्वास-प्रस्तुतिः" unfilled url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/01/01_agni.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>भट्टभास्कर-टीका</summary>

भास्करः १।
</details>
</details>

<div class="js_include" newlevelforh1="4" title="विश्वास-प्रस्तुतिः" unfilled url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/01/02_existing.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>सायणः</summary>

Should be skipped because sarvASh_TIkAH already exists.
</details>
</details>
""",
  )

  # Second host referencing the same newly-created sarvASh_TIkAH: one extra commentator + one conflicting title.
  host_b = _write(
    tmp_path / "vedAH_yajuH/content/ts/sarva-prastutiH/b.md",
    """+++
title = "B"
+++

<div class="js_include" newlevelforh1="2" title="विश्वास-प्रस्तुतिः" unfilled url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/01/01_agni.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>सायण-टीका</summary>

सायणः २।
</details>
</details>

<div class="js_include" newlevelforh1="2" title="विश्वास-प्रस्तुतिः" unfilled url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/01/01_agni.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>भट्टभास्कर-टीका</summary>

Conflicting body!
</details>
</details>
""",
  )

  excluded_ek = _write(
    tmp_path / "vedAH_yajuH/content/ts/ekAgnikANDam/skip.md",
    host_a.read_text(encoding="utf-8"),
  )
  _write(
    tmp_path / "vedAH_yajuH/static/ts/ekAgnikANDam/vishvAsa-prastutiH/01_ek.md",
    '+++\ntitle = "०१ एक"\n+++\n\nएकम्।\n',
  )
  cross_excluded_host = _write(
    tmp_path / "vedAH_yajuH/content/ts/sarva-prastutiH/c_ek_ref.md",
    """+++
title = "C"
+++

<div class="js_include" url="/vedAH_yajuH/ts/ekAgnikANDam/vishvAsa-prastutiH/01_ek.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>टीका</summary>

Should not touch excluded ekAgnikANDam target.
</details>
</details>
""",
  )
  _write(tmp_path / "vedAH_yajuH/content/ts/sarva-prastutiH/file_list.md", host_a.read_text(encoding="utf-8"))

  discovered = discover_candidate_host_files(
    hugo_base_dir=str(tmp_path),
    exclude_path_substrings=("/ekAgnikANDam/",),
  )
  assert discovered == [host_a, host_b, cross_excluded_host]
  assert excluded_ek not in discovered

  res = extract_missing_sarva_tikas(
    hugo_base_dir=str(tmp_path),
    dry_run=False,
    prefill=True,
    exclude_path_substrings=("/ekAgnikANDam/",),
  )
  assert not (tmp_path / "vedAH_yajuH/static/ts/ekAgnikANDam/sarvASh_TIkAH/01_ek.md").exists()
  sarva_agni = tmp_path / "vedAH_yajuH/static/ts/Rk/sarvASh_TIkAH/01/01_agni.md"
  assert res["created_sarva"] == [sarva_agni]
  assert res["updated_hosts"] == [host_a, host_b]
  assert any("sarva already exists" in s for s in res["skipped"])
  assert any("conflicting duplicate title" in s for s in res["skipped"])

  agni_txt = sarva_agni.read_text(encoding="utf-8")
  assert agni_txt.count("<summary>भट्टभास्कर-टीका</summary>") == 1
  assert "भास्करः १।" in agni_txt
  assert "सायणः २।" in agni_txt

  host_a_txt = host_a.read_text(encoding="utf-8")
  assert host_a_txt.count('sarvASh_TIkAH/01/01_agni.md') == 2
  assert "Should be skipped because sarvASh_TIkAH already exists." in host_a_txt
  assert "Conflicting body!" in host_b.read_text(encoding="utf-8")


def test_extract_missing_sarva_tikas_rejects_viniyoga_stray_text_and_combines_adjacent_inline(tmp_path: pathlib.Path) -> None:
  _write(
    tmp_path / "vedAH_yajuH/static/ts/Rk/vishvAsa-prastutiH/02/01_ok.md",
    '+++\ntitle = "०१ साधु"\n+++\n\nमन्त्रः।\n',
  )
  _write(
    tmp_path / "vedAH_yajuH/static/ts/Rk/vishvAsa-prastutiH/02/02_bad.md",
    '+++\ntitle = "०२ अयुक्तम्"\n+++\n\nद्वितीयः।\n',
  )

  valid_multi_host = _write(
    tmp_path / "vedAH_yajuH/content/ts/01_multi.md",
    """+++
title = "Multi"
+++

<div class="js_include" newlevelforh1="4" title="विश्वास-प्रस्तुतिः" url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/02/01_ok.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>टीका १</summary>

One.
</details>
</details>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>टीका २</summary>

Two.
</details>
</details>
""",
  )

  viniyoga_host = _write(
    tmp_path / "vedAH_yajuH/content/ts/02_viniyoga.md",
    """+++
title = "Bad Viniyoga"
+++

<div class="js_include" url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/02/02_bad.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

<details><summary>भास्करोक्त-विनियोगः</summary>

Host-specific!
</details>
</details>
""",
  )

  with pytest.raises(ValueError, match="host-specific"):
    extract_missing_sarva_tikas([valid_multi_host, viniyoga_host], hugo_base_dir=str(tmp_path), dry_run=False)

  # Staged validation aborts atomically before writing earlier valid hosts.
  ok_sarva = tmp_path / "vedAH_yajuH/static/ts/Rk/sarvASh_TIkAH/02/01_ok.md"
  assert not ok_sarva.exists()

  stray_host = _write(
    tmp_path / "vedAH_yajuH/content/ts/03_stray.md",
    """+++
title = "Stray Text"
+++

<div class="js_include" url="/vedAH_yajuH/ts/Rk/vishvAsa-prastutiH/02/02_bad.md">
</div>

<details><summary>सर्वाष् टीकाः</summary>

Stray bare line outside details.

<details><summary>टीका</summary>

Body.
</details>
</details>
""",
  )
  with pytest.raises(ValueError, match="non-details content"):
    extract_missing_sarva_tikas([stray_host], hugo_base_dir=str(tmp_path), dry_run=True)

  res = extract_missing_sarva_tikas([valid_multi_host], hugo_base_dir=str(tmp_path), dry_run=False)
  assert res["created_sarva"] == [ok_sarva]
  ok_txt = ok_sarva.read_text(encoding="utf-8")
  assert "<summary>टीका १</summary>" in ok_txt
  assert "<summary>टीका २</summary>" in ok_txt
  multi_txt = valid_multi_host.read_text(encoding="utf-8")
  assert multi_txt.count("sarvASh_TIkAH/02/01_ok.md") == 1
  assert "One." in multi_txt and "Two." in multi_txt
  assert '<details><summary>सर्वाष् टीकाः</summary>' not in multi_txt
