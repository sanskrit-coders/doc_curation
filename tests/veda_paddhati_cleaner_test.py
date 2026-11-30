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


def test_strip_tiikaa_includes_in_text_nested_and_excluded():
  src = (
    '+++\ntitle = "Tarpanam"\n+++\n\n'
    '<div class="js_include" url="/vedAH_yajuH/paddhatiH/mantrAdi/A_yantu.md">\n'
    '<details open><summary><h5>आ यन्तु</h5></summary>\n'
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n'
    'आ᳓ यन्तु\n'
    '</details>\n\n'
    '<div class="js_include" url="/vedAH_yajuH/vAjasaneyam/saMhitA/Rk/sarvASh_TIkAH/19/58_A_yantu.md" unfilled> </div>\n'
    '</details>\n'
    '</div>\n\n'
    '<div class="js_include" url="/vedAH_yajuH/taittirIyam/saMhitA/Rk/sarvASh_TIkAH/3/1/35.md">\n'
    '<details open><summary><h4>सर्वाष् टीकाः</h4></summary>\n'
    '<details><summary>मूलम्</summary>\nविष्णो\n</details>\n'
    '</details>\n'
    '</div>\n'
    '<div class="js_include collapsed" url="/vedAH_yajuH/taittirIyam/sUtram/ApastambaH/gRhyam/sUtra-pAThaH/sarvASh_TIkAH/04/07_27.md">\n'
    '<details><summary>सुदर्शनः</summary>भाष्यम्</details>\n'
    '</div>'
  )
  updated, count = paddhati_cleaner.strip_tiikaa_includes_in_text(src)
  assert count == 2
  assert "58_A_yantu.md" not in updated
  assert "sarvASh_TIkAH/3/1/35.md" not in updated
  assert "sUtra-pAThaH/sarvASh_TIkAH/04/07_27.md" in updated
  assert "आ᳓ यन्तु" in updated
  assert paddhati_cleaner.seeker.check_tag_balance(updated) is None


def test_strip_tiikaa_includes_tree_respects_exclusions(tmp_path):
  target = tmp_path / "paddhatiH" / "a.md"
  skipped = tmp_path / "paddhatiH" / "prayoga-ratna-mAlA" / "1_pUrvaH.md"
  target.parent.mkdir(parents=True)
  skipped.parent.mkdir(parents=True)
  body = (
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n'
    'आ᳓ यन्तु\n'
    '</details>\n\n'
    '<div class="js_include" url="/vedAH_yajuH/vAjasaneyam/Rk/sarvASh_TIkAH/19/58.md" unfilled> </div>'
  )
  target.write_text(body, encoding="utf-8")
  skipped.write_text(body, encoding="utf-8")

  dry = paddhati_cleaner.strip_tiikaa_includes_tree(
    [tmp_path / "paddhatiH"],
    exclude_file_suffixes=("prayoga-ratna-mAlA/1_pUrvaH.md",),
    dry_run=True,
  )
  assert dry.includes_updated == 1
  assert "58.md" in target.read_text(encoding="utf-8")

  res = paddhati_cleaner.strip_tiikaa_includes_tree(
    [tmp_path / "paddhatiH"],
    exclude_file_suffixes=("prayoga-ratna-mAlA/1_pUrvaH.md",),
    dry_run=False,
  )
  assert res.invariant_failures == ()
  assert res.includes_updated == 1
  assert target.read_text(encoding="utf-8") == (
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n'
    'आ᳓ यन्तु\n'
    '</details>\n'
  )
  assert "58.md" in skipped.read_text(encoding="utf-8")


def test_filter_sarva_prastuti_tree_include_dual_details(tmp_path):
  hugo_base = tmp_path / "hugo"
  site = hugo_base / "rAmAnujIyam"
  shloka = site / "static" / "vyakti" / "01_shloka.md"
  prose_target = site / "content" / "kriyA" / "essay.md"
  intro_target = site / "static" / "vyakti" / "02_intro.md"
  ritual = site / "content" / "kriyA" / "nityam.md"

  for fp in (shloka, prose_target, intro_target, ritual):
    fp.parent.mkdir(parents=True, exist_ok=True)

  shloka.write_text(
    '+++\ntitle = "Shloka"\n+++\n\n'
    '## खण्डः\n'
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nशुक्ल-अम्बर-धरम्\n</details>\n'
    '<details><summary>मूलम्</summary>\n\nशुक्लाम्बरधरम्\n</details>\n',
    encoding="utf-8",
  )
  prose_target.write_text(
    '+++\ntitle = "Essay"\n+++\n\nअथ विधिक्रमः।\n'
    '<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nअंशः\n</details>\n',
    encoding="utf-8",
  )
  intro_target.write_text(
    '+++\ntitle = "Intro"\n+++\n\n<details><summary>परिचयः</summary>\n\nविवरणम्\n</details>\n',
    encoding="utf-8",
  )
  ritual.write_text(
    '+++\ntitle = "Nityam"\n+++\n\n'
    '<div class="js_include" includetitle="false" newlevelforh1="5" unfilled url="/rAmAnujIyam/vyakti/01_shloka.md"></div>\n'
    '<div class="js_include" includetitle="false" newlevelforh1="5" unfilled url="/rAmAnujIyam/kriyA/essay"></div>\n'
    '<div class="js_include" includetitle="false" newlevelforh1="5" unfilled url="/rAmAnujIyam/vyakti/02_intro.md"></div>\n',
    encoding="utf-8",
  )

  report = paddhati_cleaner.filter_sarva_prastuti_tree(
    [site / "content" / "kriyA"],
    hugo_base_dir=str(hugo_base),
    include_dual_details=True,
  )
  assert report.invariant_failures == ()
  assert report.includes_updated == 1
  text = ritual.read_text(encoding="utf-8")
  assert 'detailsPattern="^विश्वास-प्रस्तुतिः.*" unfilled url="/rAmAnujIyam/vyakti/01_shloka.md"' in text
  assert 'detailsPattern="^विश्वास-प्रस्तुतिः.*" url="/rAmAnujIyam/kriyA/essay"' not in text
  assert 'detailsPattern="^विश्वास-प्रस्तुतिः.*" url="/rAmAnujIyam/vyakti/02_intro.md"' not in text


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
