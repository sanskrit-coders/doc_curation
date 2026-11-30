"""Tests for ``doc_curation.sanskrit.accent.rebuild_dicts``."""

from __future__ import annotations

from pathlib import Path
import pytest

from doc_curation.sanskrit.accent import rebuild_dicts


def test_detect_corpora_for_paths_and_embedded_padapatha(tmp_path: Path):
  # Native corpus paths
  assert rebuild_dicts.detect_corpora_for_paths([
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH/1_iThimikA/02_adhvaram/10.md",
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/3/11/02.md",
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/kANvam/shatapatha-brAhmaNam/sarva-prastutiH/04_adhvarakANDam/08/4.md",
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/brAhmaNam/sarvASh_TIkAH/12/02/3/17.md",
  ]) == ["ms", "ks", "sb-m", "sb-k"]

  # TA, EK, and Paippalāda (even with prefilled js_include from RV/KS/MS) map to NO attested svara dict
  paip = tmp_path / "vedAH" / "content" / "atharva" / "paippalAdam" / "saMhitA" / "sarva-prastutiH" / "19" / "045.md"
  paip.parent.mkdir(parents=True)
  paip.write_text(
      '<div class="js_include" url="/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/10/189/01.md" includedLoaded="true">\n'
      "<details><summary>पद-पाठः (यान्त्रिकः - काठकम्)</summary>\n- आ᳓\n</details>\n"
      "</div>\n",
      encoding="utf-8",
  )
  assert rebuild_dicts.detect_corpora_for_paths([
      tmp_path / "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/AraNyakam/Rk/sarvASh_TIkAH/06/01/01.md",
      tmp_path / "vedAH_yajuH/static/taittirIyam/sArasvata-vibhAgaH/ekAgnikANDam/sarvASh_TIkAH/1_11/04.md",
      paip,
  ]) == []

  # Cross-śākhā hosted RV static file embedding KS, MS, TB, TA, and Paippalāda blocks
  hosted = tmp_path / "vedAH_Rk" / "static" / "shAkalam" / "saMhitA" / "sarvASh_TIkAH" / "10" / "189" / "01.md"
  hosted.parent.mkdir(parents=True)
  hosted.write_text(
      "<details><summary>पद-पाठः (यान्त्रिकः - काठकम् - 0/10 व्यत्यस्त-स्वराः)</summary>\n- आ᳓\n</details>\n"
      "<details><summary>पद-पाठः (यान्त्रिकः - मैत्रायणीयम्)</summary>\n- आ᳓\n</details>\n"
      "<details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीय-ब्राह्मणम्)</summary>\n- आ᳓\n</details>\n"
      "<details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम्)</summary>\n- आ᳓\n</details>\n"
      "<details><summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>\n- आ᳓\n</details>\n",
      encoding="utf-8",
  )
  assert rebuild_dicts.detect_corpora_for_paths([hosted]) == ["tb", "ms", "ks", "rv"]


def test_build_rebuild_commands_groups_pairs_and_batches_prakrti():
  cmds = rebuild_dicts.build_rebuild_commands(["ks", "ms", "sb", "sb-k", "tb"], python_exe="/venv/bin/python")
  assert cmds == [
      ["/venv/bin/python", "-m", "dict_curation_projects.conversion.babylon.dict_specific.veda.krishna_yajur_ks_ms", "--corpus", "all"],
      ["/venv/bin/python", "-m", "dict_curation_projects.conversion.babylon.dict_specific.veda.shatapatha", "--recension", "all"],
      ["/venv/bin/python", "-m", "dict_curation_projects.conversion.babylon.dict_specific.veda.taittiriya_brahmana", "--corpus", "tb"],
      ["/venv/bin/python", "-m", "dict_curation_projects.conversion.babylon.dict_specific.veda.prakrti_svara", "tb", "ms", "ks", "sb", "sb-k"],
  ]

  with pytest.raises(ValueError):
    rebuild_dicts.normalize_corpus_key("unknown-corpus")


def test_dry_run_returns_planned_commands_without_running(monkeypatch):
  called = []
  monkeypatch.setattr(rebuild_dicts.subprocess, "run", lambda *a, **kw: called.append((a, kw)))
  res = rebuild_dicts.rebuild_svara_dicts_and_caches(
      corpora=["sb-k", "ks"],
      python_exe="/venv/bin/python",
      dry_run=True,
  )
  assert res.dry_run is True
  assert res.corpora == ["ks", "sb-k"]
  assert len(res.commands) == 3
  assert called == []
