"""Tests for Rust-backed TITUS HTML parsing, transliteration, alignment, and Śaunaka mūla replacement."""

from doc_curation.scraping.misc_sites import titus


def test_titus_to_devanagari():
  out = titus.titus_to_devanagari(
    "gʰr̥taścútaḥ śúcayo yā́ḥ pāvakā́s tā́ na ā́paḥ śáṃ syonā́ bʰavantu //4//"
  )
  assert out == "घृतश्चु᳓तः शु᳓चयो याः᳓ पावका᳓स् ता᳓ न आ᳓पः शं᳓ स्योना᳓ भवन्तु ॥"
  assert titus.titus_to_devanagari("pitr\u0301\u0304\u0325n //1// [2]") == "पितॄ᳓न् ॥"


def test_parse_av_hymn_html_and_split():
  html = """
<span id=h4><!Level 4>Hymn: 33<A NAME="AV_ShS_1_33">&nbsp;</A></sPAN>
<span id=h5>Verse: 4</sPAN>
<span id=h6>Halfverse: a</sPAN><span id=iovmla16><a id=iovmla16 href="x">śivéna</a> mā /</span>
<span id=h6>Halfverse: c</sPAN><span id=iovmla16>gʰr̥taścútaḥ //4//</span>
"""
  parsed = titus.parse_av_hymn_html(html)
  assert parsed == (1, 33, [["śivéna mā /", "gʰr̥taścútaḥ //4//"]])


def test_replace_and_align_prose(tmp_path):
  md = "+++\ntitle = \"01\"\n+++\n\n<details><summary>मूलम् - शौनकम्</summary>\n\nघृ॑तः ॥\n</details>\n"
  updated = titus.replace_shaunaka_mulam_block(md, "घृतश्चु᳓तः ॥")
  assert updated is not None
  assert titus.DEFAULT_SHAUNAKA_SUMMARY in updated
  assert "घृतश्चु᳓तः ॥" in updated

  aligned = titus.align_prose_hymn(
    15,
    5,
    ["शर्व एनम् ।", "नास्य पशून् ॥"],
    ["शर्व᳓ एनम् नै᳓नं ना᳓स्य पशू᳓न् ॥५॥"],
  )
  assert len(aligned) == 2
  assert aligned[1].endswith("॥")

  # End-to-end import_shaunaka_mulam on a mini fixture directory
  titus_dir = tmp_path / "titus"
  titus_dir.mkdir()
  (titus_dir / "avs033.htm").write_text(
    '<span id=h4><A NAME="AV_ShS_1_33">&nbsp;</A></span>'
    '<span id=h5>Verse: 1</span>'
    '<span id=h6>Halfverse: a</span><span id=iovmla16>śivéna mā /</span>'
    '<span id=h6>Halfverse: c</span><span id=iovmla16>gʰr̥taścútaḥ //1//</span>',
    encoding="utf-8",
  )
  sp_dir = tmp_path / "sp" / "01"
  sp_dir.mkdir(parents=True)
  (sp_dir / "033_ApaH.md").write_text(
    '<div class="js_include" url="/vedAH/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/01/033_ApaH/01.md"></div>\n',
    encoding="utf-8",
  )
  st_file = tmp_path / "vedah_static" / "atharva" / "shaunakam" / "rUDha-saMhitA" / "sarvASh_TIkAH" / "01" / "033_ApaH" / "01.md"
  st_file.parent.mkdir(parents=True)
  st_file.write_text(
    "+++\ntitle = \"01\"\n+++\n\n<details><summary>मूलम् - शौनकम्</summary>\n\nशिवेन मा घृतश्चुतः ॥\n</details>\n",
    encoding="utf-8",
  )
  changed, _ = titus.import_shaunaka_mulam(
    titus_dir,
    sp_base=str(tmp_path / "sp"),
    vedah_static=str(tmp_path / "vedah_static"),
    vedah_rk_static=str(tmp_path / "vedah_rk_static"),
    dry_run=False,
  )
  assert changed == [str(st_file)]
  out_text = st_file.read_text(encoding="utf-8")
  assert "शिवे᳓न मा ।  \nघृतश्चु᳓तः ॥" in out_text
