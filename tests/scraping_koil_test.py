import hashlib
import pytest

from doc_curation.scraping.misc_sites import koil
from doc_curation_projects.kaavya.divyaprabandha import koyil_interleaver


def test_clean_koyil_markdown_strips_boilerplate_and_bolds_headings():
  raw = (
    "SrI: SrImathE SatakOpAya nama: SrImathE rAmAnujAya nama: SrImath varavaramunayE nama:\n\n"
    "[Full series](https://divyaprabandham.koyil.org/?page_id=23) >> [First Centum](https://divyaprabandham.koyil.org/?p=1874)\n\n"
    "[![banner](https://divyaprabandham.koyil.org/img.jpg)](https://divyaprabandham.koyil.org/img.jpg)[SrIman nArAyaNan](https://acharyas.koyil.org/2012/divya/) and [nammAzhwAr](https://acharyas.koyil.org/2012/nam/)\n\n"
    "### Highlights from [piLLAn](http://acharyas.koyil.org/pillan/)  \n\n"
    "- In the 1st pAsuram,\n"
    "  [bhagavAn](https://granthams.koyil.org/iswara/)\n"
    "  is praised.\n\n"
    "uyarvu – greatness  \n"
    "aRa – non-existing\n\n"
    "### [Listen](http://yourlisten.com/foo)\n\n"
    "In the next article we will enjoy the next pAsuram.\n\n"
    "adiyen sarathy ramanuja dasan\n"
  )
  cleaned = koil.clean_koyil_markdown(raw)
  assert "SrI:" not in cleaned
  assert "[Full series]" not in cleaned
  assert "banner" not in cleaned
  assert "koyil.org" not in cleaned
  assert "Listen" not in cleaned
  assert "adiyen" not in cleaned
  assert "**Highlights from piLLAn**" in cleaned
  assert "SrIman nArAyaNan and nammAzhwAr" in cleaned
  assert "- In the 1st pAsuram, bhagavAn is praised." in cleaned
  assert "uyarvu – greatness  \naRa – non-existing" in cleaned


def test_strip_nav_bullets_from_centum_or_decad():
  md = (
    "Decad summary prose.\n\n"
    "Audio: [link](https://divyaprabandham.koyil.org/audio/)\n\n"
    "- [pAsuram 1](https://divyaprabandham.koyil.org/p1/)\n"
    "- [pAsuram 2](https://divyaprabandham.koyil.org/p2/)\n"
  )
  res = koil.strip_nav_bullets_from_centum_or_decad(md)
  assert res == "Decad summary prose."


@pytest.mark.needs_pandoc
def test_html_to_clean_koyil_md_unwraps_preformatted():
  html = (
    '<div class="inside-article"><div class="entry-content">'
    '<p>SrI: SrImathE SatakOpAya nama:</p>'
    '<pre class="wp-block-preformatted">Preformatted prose line.</pre>'
    '<p>adiyen sarathy ramanuja dasan</p>'
    '</div></div>'
  )
  md = koil.html_to_clean_koyil_md(html)
  assert "```" not in md
  assert "Preformatted prose line." in md
  assert "adiyen" not in md


@pytest.mark.needs_pandoc
def test_split_pasuram_sections_handles_bold_headers_and_inline_translation():
  html_standard = (
    '<div class="inside-article"><div class="entry-content">'
    '<h3><strong>Introduction for this pAsuram</strong></h3>'
    '<p><strong>Highlights from nanjIyar</strong></p>'
    '<p>Intro detail here.</p>'
    '<h3><strong>pAsuram</strong></h3>'
    '<p><em>uyarvaRa uyarnalam</em></p>'
    '<h3><strong>Word-by-Word meanings (based on <strong><a href="#">vAdhi kEsari</a></strong>)</strong></h3>'
    '<p>uyarvu – greatness</p>'
    '<p><strong>Simple translation (based on vAdhi kEsari)</strong></p>'
    '<p>Inline simple translation.</p>'
    '<h3><strong>vyAkyAnams (commentaries)</strong></h3>'
    '<p>Deep commentary prose.</p>'
    '<p>In the next article we will enjoy the next pAsuram.</p>'
    '</div></div>'
  )
  sec = koil.split_pasuram_sections(html_standard)
  assert "Intro detail here." in sec["intro"]
  assert "uyarvu – greatness" in sec["wbw"]
  assert "Inline simple translation." in sec["trans"]
  assert "Deep commentary prose." in sec["comm"]
  assert "In the next article" not in sec["comm"]

  html_part2 = (
    '<div class="inside-article"><div class="entry-content">'
    '<h3>pAsuram</h3><p><em>agalagillEn</em></p>'
    '<h3>Highlights from nampiLLai ‘s vyAkyAnam (Continuation)</h3>'
    '<p>Continuation prose.</p>'
    '</div></div>'
  )
  sec2 = koil.split_pasuram_sections(html_part2)
  assert "Continuation prose." in sec2["comm"]


@pytest.mark.needs_pandoc
def test_split_simple_decade_page_multilingual():
  # English with 'pAsruam' typo
  en_html = (
    '<div class="inside-article"><div class="entry-content">'
    '<p>Decad intro.</p>'
    '<p>First pAsuram. One.</p>'
    '<p>Second pAsuram. Two.</p>'
    '<p>Third pAsuram. Three.</p>'
    '<p>Fourth pAsuram. Four.</p>'
    '<p>Fifth pAsuram. Five.</p>'
    '<p>Sixth pAsruam. Six.</p>'
    '<p>Seventh pAsuram. Seven.</p>'
    '<p>Eighth pAsuram. Eight.</p>'
    '<p>Ninth pAsuram. Nine.</p>'
    '<p>Tenth pAsuram. Ten.</p>'
    '<p>Eleventh pAsuram. Eleven.</p>'
    '</div></div>'
  )
  intro, verses = koil.split_simple_decade_page(en_html, "en")
  assert intro == "Decad intro."
  assert len(verses) == 11
  assert "Six." in verses[6]

  # Tamil transliteration check (handles pulli \u0bcd properly)
  pytest.importorskip("aksharamukha")
  ta_html = (
    '<div class="inside-article"><div class="entry-content">'
    '<p>முன்னுரை.</p>'
    '<p>முதல் பாசுரம். ஒன்று.</p>'
    '<p>இரண்டாம் பாசுரம். இரண்டு.</p>'
    '<p>மூன்றாம் பாசுரம். மூன்று.</p>'
    '<p>நான்காம் பாசுரம். நான்கு.</p>'
    '<p>ஐந்தாம் பாசுரம். ஐந்து.</p>'
    '<p>ஆறாம் பாசுரம். ஆறு.</p>'
    '<p>ஏழாம் பாசுரம். ஏழு.</p>'
    '<p>எட்டாம் பாசுரம். எட்டு.</p>'
    '<p>ஒன்பதாம் பாசுரம். ஒன்பது.</p>'
    '<p>பத்தாம் பாசுரம். பத்து.</p>'
    '<p>பதினொன்றாம் பாசுரம். பதினொன்று.</p>'
    '</div></div>'
  )
  ta_intro, ta_verses = koil.split_simple_decade_page(ta_html, "ta")
  assert "मुदल्" in ta_verses[1]
  assert len(ta_verses) == 11


def test_discover_koyil_prabandham_tree_from_cache(tmp_path):
  idx_url = "https://divyaprabandham.koyil.org/index.php/thiruvaimozhi/"
  c1_url = "https://divyaprabandham.koyil.org/index.php/2025/06/periyazhwar-thirumozhi-1/"
  d1_url = "https://divyaprabandham.koyil.org/index.php/2025/06/decad-1-1/"
  p1_url = "https://divyaprabandham.koyil.org/index.php/2025/06/p-1-1-1/"
  p10_1_url = "https://divyaprabandham.koyil.org/index.php/2025/06/p-6-10-10-part-1/"
  p10_2_url = "https://divyaprabandham.koyil.org/index.php/2025/06/p-6-10-10-part-2/"

  pages = {
    idx_url: f'<div class="inside-article"><div class="entry-content"><a href="{c1_url}">mudhal paththu (1 st centum)</a></div></div>',
    c1_url: f'<div class="inside-article"><div class="entry-content"><a href="{d1_url}">First decad</a></div></div>',
    d1_url: (
      f'<div class="inside-article"><div class="entry-content">'
      f'<a href="{p1_url}">pAsuram 1</a>'
      f'<a href="{p10_1_url}">Part 1</a>'
      f'<a href="{p10_2_url}">Part 2</a>'
      f'</div></div>'
    ),
    p1_url: '<div class="inside-article"><div class="entry-content"><h3>pAsuram</h3></div></div>',
    p10_1_url: '<div class="inside-article"><div class="entry-content"><h3>pAsuram</h3></div></div>',
    p10_2_url: '<div class="inside-article"><div class="entry-content"><h3>pAsuram</h3></div></div>',
  }
  for url, html in pages.items():
    key = hashlib.sha256(url.encode("utf-8")).hexdigest()[:24] + ".html"
    (tmp_path / key).write_text(html, encoding="utf-8")

  tree = koil.discover_koyil_prabandham_tree(idx_url, cache_dir=tmp_path, max_workers=1)
  assert tree["centums"] == [(1, c1_url)]
  assert tree["decades"] == {"1.1": d1_url}
  assert tree["pasurams"] == {"1.1.1": [p1_url]}


def test_upsert_sarathi_in_sarvash_tikah_idempotent_and_multi_cluster():
  sarathi = koyil_interleaver.format_pasuram_sarathi_block(
    {"intro": "I", "wbw": "W", "trans": "T", "comm": "C"},
    simple_by_lang={"en": "SE", "ta": "ST"},
  )
  assert "<summary>तोताद्रि-सारथिः</summary>" in sarathi
  assert "<summary>तोताद्रि-सारथिः - शब्दार्थः (en)</summary>" in sarathi
  assert "<summary>तोताद्रि-सारथिः - सरलम् (ता)</summary>" in sarathi

  host_multi = (
    '+++\ntitle = "०१"\n+++\n\n'
    '<details open><summary>विश्वास-प्रस्तुतिः - DP_१ - ०१</summary>\n\nv1\n</details>\n\n'
    '<details><summary>सर्वाष् टीकाः</summary>\n\n'
    '<details><summary>मूलम् - ०१</summary>\n\nm1\n</details>\n'
    '</details>\n\n'
    '<details open><summary>विश्वास-प्रस्तुतिः - DP_२ - ०२</summary>\n\nv2\n</details>\n\n'
    '<details><summary>सर्वाष् टीकाः</summary>\n\n'
    '<details><summary>मूलम् - ०२</summary>\n\nm2\n</details>\n'
    '</details>\n'
  )
  updated = koyil_interleaver.upsert_sarathi_in_sarvash_tikah(host_multi, sarathi, cluster_verse_num=2)
  assert updated.count("<details") == updated.count("</details>")
  assert updated.count("<summary>तोताद्रि-सारथिः</summary>") == 1
  # Idempotent re-application
  updated2 = koyil_interleaver.upsert_sarathi_in_sarvash_tikah(updated, sarathi, cluster_verse_num=2)
  assert updated2 == updated

  # Centum wrap_if_missing
  centum_raw = '+++\ntitle = "+०३"\n+++\n\n<details><summary>DTR</summary>\n\nx\n</details>\n'
  wrapped = koyil_interleaver.upsert_sarathi_in_sarvash_tikah(
    centum_raw, '<details><summary>तोताद्रि-सारथिः (en)</summary>\n\nbody\n</details>', wrap_if_missing=True
  )
  assert "<summary>सर्वाष् टीकाः</summary>" in wrapped
  assert wrapped.count("<details") == wrapped.count("</details>")

  # _upsert_sarathi_by_dp_id
  updated_dp, ok = koyil_interleaver._upsert_sarathi_by_dp_id(host_multi, 2, sarathi)
  assert ok
  assert updated_dp == updated
