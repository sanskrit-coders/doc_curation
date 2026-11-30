"""Unit tests for :mod:`doc_curation_projects.veda.paddhati_cleaner`."""

from __future__ import annotations

import pytest

from doc_curation_projects.veda import paddhati_cleaner


def test_filter_sarva_prastuti_includes_in_text_preserves_existing_filters():
  src = (
    '+++\ntitle = "Test"\n+++\n\n'
    '<div class="js_include" includetitle="false" newlevelforh1="5" unfilled '
    'url="/vedAH_yajuH/vAjasaneyam/mAdhyandinam/saMhitA/yajuH/sarva-prastutiH/10/15_somasya_tviShir_asi.md">\n</div>\n\n'
    '<div class="collapsed js_include" title="विश्वास-प्रस्तुतिः" newlevelforh1="4" '
    'url="/vedAH_yajuH/taittirIyam/sarva-prastutiH/01.md">kept</div>\n\n'
    '<div class="js_include" detailspattern="^विश्वास.*" '
    'url="/vedAH_yajuH/taittirIyam/sarva-prastutiH/02.md">kept2</div>\n\n'
    '<div class="js_include" unfilled url="/vedAH_yajuH/other/page.md"></div>\n\n'
    '<details><summary>प्रसङ्गः</summary>\n'
    '<div class="js_include" url=\'/vedAH_yajuH/taittirIyam/sarva-prastutiH/03.md\'>\n'
    '<div class="js_include" url="/vedAH_yajuH/Rk/sarva-prastutiH/nested.md"></div>\n'
    '</div>\n</details>\n'
  )
  updated, count = paddhati_cleaner.filter_sarva_prastuti_includes_in_text(src)
  assert count == 2
  assert 'detailsPattern="^विश्वास-प्रस्तुतिः.*" unfilled url="/vedAH_yajuH/vAjasaneyam/' in updated
  assert 'detailsPattern="^विश्वास-प्रस्तुतिः.*" url=\'/vedAH_yajuH/taittirIyam/sarva-prastutiH/03.md\'' in updated
  # Already filtered or non-sarva-prastutiH or nested include left untouched.
  assert 'title="विश्वास-प्रस्तुतिः"' in updated
  assert 'detailspattern="^विश्वास.*"' in updated
  assert '<div class="js_include" unfilled url="/vedAH_yajuH/other/page.md"></div>' in updated
  assert '<div class="js_include" url="/vedAH_yajuH/Rk/sarva-prastutiH/nested.md"></div>' in updated


def test_filter_sarva_prastuti_tree_prefill_and_transitive_host(tmp_path):
  hugo_base = tmp_path / "hugo"
  site = hugo_base / "vedAH_yajuH"
  src_file = site / "static" / "taittirIyam" / "sarva-prastutiH" / "01_test.md"
  src_file.parent.mkdir(parents=True)
  src_file.write_text(
    '+++\ntitle = "01 Test"\n+++\n\n'
    '<details><summary>विश्वास-प्रस्तुतिः</summary>\n\n'
    'अ᳓ग्निम् ईळे\n\n'
    '</details>\n\n'
    '<details><summary>सर्वाष् टीकाः</summary>\n\n'
    'टीका-भागः\n\n'
    '</details>\n',
    encoding="utf-8",
  )

  paddhati_dir = site / "content" / "taittirIyam" / "sUtram" / "ApastambaH" / "paddhatiH"
  paddhati_dir.mkdir(parents=True)
  leaf = paddhati_dir / "01_leaf.md"
  leaf.write_text(
    '+++\ntitle = "Leaf"\n+++\n\n'
    '[[12]] वाक्यम् [^1]\n\n'
    '<div class="js_include" newlevelforh1="4" url="/vedAH_yajuH/taittirIyam/sarva-prastutiH/01_test.md">\n\n'
    'stale टीका-भागः\n\n'
    '</div>\n\n'
    '<div class="js_include" newlevelforh1="4" unfilled url="/vedAH_yajuH/taittirIyam/sarva-prastutiH/01_test.md"></div>\n\n'
    '[^1]: टिप्पणी\n',
    encoding="utf-8",
  )

  excluded_file = paddhati_dir / "ArSheya-kANDa-vibhAgaH" / "skip.md"
  excluded_file.parent.mkdir(parents=True)
  excluded_file.write_text(
    '<div class="js_include" unfilled url="/vedAH_yajuH/taittirIyam/sarva-prastutiH/01_test.md"></div>\n',
    encoding="utf-8",
  )

  host = paddhati_dir / "full.md"
  host.write_text(
    '+++\ntitle = "Full"\n+++\n\n'
    '<div class="js_include" newlevelforh1="2" url="/vedAH_yajuH/taittirIyam/sUtram/ApastambaH/paddhatiH/01_leaf">\n\n'
    'old snapshot\n\n'
    '</div>\n',
    encoding="utf-8",
  )

  report = paddhati_cleaner.filter_sarva_prastuti_tree(
    [paddhati_dir],
    hugo_base_dir=str(hugo_base),
    refresh_host_dirs=[paddhati_dir],
  )
  assert report.invariant_failures == ()
  assert report.includes_updated == 2
  assert [str(leaf)] == list(report.files_modified)
  assert str(host.resolve()) in report.hosts_refreshed

  leaf_text = leaf.read_text(encoding="utf-8")
  assert leaf_text.count('detailsPattern="^विश्वास-प्रस्तुतिः.*"') == 2
  assert "अ᳓ग्निम् ईळे" in leaf_text
  assert "टीका-भागः" not in leaf_text

  host_text = host.read_text(encoding="utf-8")
  assert "अ᳓ग्निम् ईळे" in host_text
  assert "टीका-भागः" not in host_text

  assert 'detailsPattern' not in excluded_file.read_text(encoding="utf-8")


def test_mask_and_scan_accent_and_sandhi_issues():
  doc = (
    '+++\ntitle = "Mangled देवॅसवितः"\n+++\n\n'
    'देवॅसवितः, प्रसुव\n'
    'अ॒ग्नये॑ स्वाहा॑\n'
    'सिँहे हँसः सँस्रावः पाँ᳓सु᳓रे ओँ᳓ शुद्धम् कथम्? प्रक्षा०\n'
    'निध९वि दोषः\n'
    'आनीँदोषः\n'
    '<details><summary>मूलम्</summary>\n'
    'अ॒ग्नये॑ देवॅसवितः\n'
    '</details>\n'
    '<details><summary>पद-पाठः</summary>\n'
    'देवः॑, सवितः॑\n'
    '</details>\n'
    '<div class="js_include" url="/foo/bar">\n'
    'अ॒ग्नये॑ देवॅसवितः\n'
    '</div>\n'
  )
  masked = paddhati_cleaner.mask_excluded_regions(doc)
  assert masked.count("\n") == doc.count("\n")
  assert "अ॒ग्नये॑ देवॅसवितः" not in masked

  summary = paddhati_cleaner.scan_accent_and_sandhi_issues(doc, file_path="demo.md")
  assert summary.mangled_count == 2  # line 5 (देवॅसवितः) + line 8 (निध९वि)
  assert summary.dependent_count == 1  # line 6 only (मूलम् & js_include ignored)
  assert summary.comma_padapatha_count == 1  # line 5 only (पद-पाठः ignored)
  assert summary.suspect_candrabindu_count == 1  # आनीँदोषः only (सिँहे/हँसः/सँस्रावः/पाँ॒सु॒रे accepted)
  kinds_lines = {(f.kind, f.line_no) for f in summary.findings}
  assert ("mangled", 5) in kinds_lines
  assert ("comma_padapatha", 5) in kinds_lines
  assert ("dependent", 6) in kinds_lines
  assert ("mangled", 8) in kinds_lines
  assert ("suspect_candrabindu", 9) in kinds_lines


def test_convert_unmasked_to_us_accents_preserves_excluded_blocks():
  doc = (
    '+++\ntitle = "अ॒ग्निः"\n+++\n\n'
    'अ॒ग्निमी॑ळे पु॒रोहि॑तम् ।\n\n'
    '<details><summary>मूलम्</summary>\n\n'
    'अ॒ग्निमी॑ळे पु॒रोहि॑तम् ।\n\n'
    '</details>\n\n'
    '<div class="js_include" url="/x/y">\n\n'
    'अ॒ग्निमी॑ळे पु॒रोहि॑तम् ।\n\n'
    '</div>\n'
  )
  converted = paddhati_cleaner.convert_unmasked_to_us_accents(doc)
  lines = converted.splitlines()
  assert 'title = "अ॒ग्निः"' in lines[1]
  # Unmasked line converted to US accents.
  assert "᳓" in lines[4] or "᳙" in lines[4]
  assert "॒" not in lines[4] and "॑" not in lines[4]
  # Excluded मूलम् and js_include lines preserved verbatim.
  assert lines[8] == "अ॒ग्निमी॑ळे पु॒रोहि॑तम् ।"
  assert lines[14] == "अ॒ग्निमी॑ळे पु॒रोहि॑तम् ।"


def test_apply_text_replacements_and_invariant_guard():
  doc = (
    "[[4]] वाक्यम् [^1] देवॅसवितः\n"
    "<details><summary>मूलम्</summary>\n"
    "देवॅसवितः\n"
    "</details>\n\n"
    "[^1]: टीका\n"
  )
  updated, n = paddhati_cleaner.apply_text_replacements(
    doc,
    [("देवॅसवितः", "दे᳓व सवितः")],
    file_path="p.md",
  )
  assert n == 1
  assert updated.startswith("[[4]] वाक्यम् [^1] दे᳓व सवितः")
  # मूलम् untouched
  assert "<details><summary>मूलम्</summary>\nदेवॅसवितः\n</details>" in updated

  with pytest.raises(ValueError, match="invariant"):
    paddhati_cleaner.apply_text_replacements(
      doc,
      [("[[4]] ", "")],
      file_path="p.md",
    )

  with pytest.raises(ValueError, match="invariant"):
    paddhati_cleaner.apply_text_replacements(
      doc,
      [("[^1]", "")],
      file_path="p.md",
    )
