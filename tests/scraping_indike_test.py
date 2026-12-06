"""Unit tests for :mod:`doc_curation.scraping.misc_sites.indike`."""

from __future__ import annotations

import json
from unittest import mock

import pytest
import requests

from doc_curation.scraping.misc_sites import indike


class _FakeResponse:
  def __init__(self, status_code: int, *, payload: dict | None = None, text: str = "", headers: dict | None = None):
    self.status_code = status_code
    self._payload = payload
    self.text = json.dumps(payload) if payload is not None and not text else text
    self.headers = headers or {}
    self.ok = 200 <= status_code < 300

  def json(self):
    if self._payload is not None:
      return self._payload
    return json.loads(self.text)

  def raise_for_status(self):
    if self.status_code >= 400:
      err = requests.HTTPError(f"HTTP {self.status_code}")
      err.response = self
      raise err


def test_url_id_and_text_helpers():
  doc = "in.niti.dharma.yajnavalkya~en-mt"
  assert indike.doc_path_from_url(f"https://indike.org/pramana/{doc}.1?format=md#p") == f"{doc}.1"
  assert indike.doc_path_from_url(f"/pramana/{doc}") == doc
  assert indike.passage_md_url(doc) == f"https://indike.org/pramana/{doc}?format=md"
  assert indike.api_content_url(doc) == f"https://indike.org/pramana/api/v1/nodes/{doc}/content?format=json"

  assert indike.normalize_passage_id(r"2.1.2\_2") == "2.1.2_2"
  assert indike.clean_indike_en_line(r"For sap \[I cut\] you; \*note\*") == "For sap [I cut] you; *note*"
  assert indike.format_indike_en_block([r"Line one \[a\] / Line two"]) == "Line one [a]  \nLine two"
  blk = indike.format_translation_details_block("Hello.")
  assert blk == "<details><summary>Gemini 3.8 Flash</summary>\n\nHello.\n</details>"


def test_parse_indike_md_passages_stops_before_metadata_and_quotes():
  sa_md = """### [1.1](https://indike.org/pramana/in.veda.samhita.krsnayajur*kathaka.1.1)

om //
iṣé tvā |

> a For food thee!
> — Keith

### [1.12](https://indike.org/pramana/in.veda.samhita.krsnayajur*kathaka.1.12)

agnér vrātapate

## Linked texts (1)

- [KS](https://example.org/ks)
"""
  sa = indike.parse_indike_md_passages(sa_md, is_english=False)
  assert sa["1.1"] == ["om //", "iṣé tvā |"]
  assert sa["1.12"] == ["agnér vrātapate"]

  ms_en_md = """### [2.1.2\\_2](https://indike.org/pramana/in.veda.samhita.krsnayajur*maitrayani~en-mt.2.1.2_2)

First \\[supplied\\] line.

- [Next: 2.1.3](https://indike.org/pramana/x)
"""
  en = indike.parse_indike_md_passages(ms_en_md, is_english=True)
  assert list(en.keys()) == ["2.1.2_2"]
  assert en["2.1.2_2"] == ["First [supplied] line."]


def test_parse_doc_json_passages_and_attribution():
  payload = {
    "path": "in.niti.dharma.yajnavalkya~en-mt",
    "title": "English (machine translation)",
    "lang": "en",
    "licence_class": "mt-closed",
    "url": "https://indike.org/pramana/in.niti.dharma.yajnavalkya~en-mt",
    "sources": [
      {
        "repo": "pramana-mt",
        "edition": "Machine translation by Gemini 3.8 Flash (2026-10-06)",
        "license": "CC0 1.0",
      }
    ],
    "passages": [
      {"loc": "1", "text": None},
      {"loc": "1.1", "text": "Line 1  \nLine 2"},
    ],
  }
  parsed = indike.parse_doc_json_passages(payload)
  assert parsed == {"1.1": ["Line 1", "Line 2"]}
  with_empty = indike.parse_doc_json_passages(payload, include_empty=True)
  assert with_empty["1"] == []
  attr = indike.extract_source_attribution(payload)
  assert attr["edition"] == "Machine translation by Gemini 3.8 Flash (2026-10-06)"
  assert attr["repo"] == "pramana-mt"


def test_fetch_with_retries_and_list_children():
  session = mock.MagicMock(spec=requests.Session)
  session.get.side_effect = [
    _FakeResponse(429, headers={"Retry-After": "1"}),
    _FakeResponse(503),
    _FakeResponse(200, payload={"children": [{"path": "a"}], "next_cursor": "c2"}),
    _FakeResponse(200, payload={"children": [{"path": "b"}], "next_cursor": None}),
  ]
  with mock.patch.object(indike.time, "sleep"):
    children = indike.list_node_children("in.niti.dharma", session=session)
  assert [c["path"] for c in children] == ["a", "b"]
  assert session.get.call_count == 4

  session.reset_mock()
  session.get.side_effect = None
  session.get.return_value = _FakeResponse(404)
  with pytest.raises(requests.HTTPError):
    indike.fetch_with_retries("https://indike.org/pramana/missing", session=session, max_retries=3)
  assert session.get.call_count == 1


def test_fetch_md_tree_follows_subranges_and_caches(tmp_path):
  work_root = "https://indike.org/pramana/in.test.work~en-mt"
  pages = {
    f"{work_root}?format=md": (
      "# Work\n\n## Contents\n\n"
      f"- [1]({work_root}.1) — 205 parts\n"
    ),
    f"{work_root}.1?format=md": (
      "# Ch 1\n\n## Contents (205)\n\n"
      f"- [1–100]({work_root}.1.1-100) — 100 passages\n"
      f"- [101–205]({work_root}.1.101-205) — 105 passages\n\n"
      f"### [1.1]({work_root}.1.1)\n\nTruncated copy.\n\n"
      f"_First 200 of 205 passages. [Read on]({work_root}.1)_\n"
    ),
    f"{work_root}.1.1-100?format=md": (
      "# Range 1\n\n## Contents (2)\n\n"
      f"- [1.1]({work_root}.1.1)\n"
      f"- [1.2]({work_root}.1.2)\n\n"
      f"### [1.1]({work_root}.1.1)\n\nFull first.\n\n"
      f"### [1.2]({work_root}.1.2)\n\nFull second.\n"
    ),
    f"{work_root}.1.101-205?format=md": (
      "# Range 2\n\n## Contents (1)\n\n"
      f"- [1.205]({work_root}.1.205)\n\n"
      f"### [1.205]({work_root}.1.205)\n\nTail passage.\n"
    ),
  }

  session = mock.MagicMock(spec=requests.Session)
  session.get.side_effect = lambda url, headers=None, timeout=None: _FakeResponse(200, text=pages[url])

  res = indike.fetch_md_tree_passages(work_root, cache_dir=tmp_path, delay_s=0.0, session=session)
  assert res == {"1.1": ["Full first."], "1.2": ["Full second."], "1.205": ["Tail passage."]}
  # Must NEVER fetch individual leaf `.1.1`, `.1.2`, `.1.205` pages when sub-ranges are complete.
  called_urls = [c.args[0] for c in session.get.call_args_list]
  assert called_urls == [
    f"{work_root}?format=md",
    f"{work_root}.1?format=md",
    f"{work_root}.1.1-100?format=md",
    f"{work_root}.1.101-205?format=md",
  ]

  # Second run hits disk cache without any HTTP calls
  session.reset_mock()
  res_cached = indike.fetch_md_tree_passages(work_root, cache_dir=tmp_path, delay_s=0.0, session=session)
  assert res_cached == res
  assert session.get.call_count == 0


def test_fetch_md_tree_next_pagination_when_truncated_without_contents():
  sec = "https://indike.org/pramana/in.test.ms.4.14"
  pages = {
    f"{sec}?format=md": (
      f"### [4.14.1]({sec}.1)\n\nmantra 1\n\n"
      "_First 1 of 2 passages._\n\n"
      f"- [Next: 4.14.2]({sec}.2)\n"
    ),
    f"{sec}.2?format=md": (
      f"### [4.14.2]({sec}.2)\n\nmantra 2\n\n"
      f"- [Previous: 4.14.1]({sec}.1)\n"
    ),
  }
  session = mock.MagicMock(spec=requests.Session)
  session.get.side_effect = lambda url, headers=None, timeout=None: _FakeResponse(200, text=pages[url])
  res = indike.fetch_md_tree_passages(sec, is_english=False, delay_s=0.0, session=session)
  assert res == {"4.14.1": ["mantra 1"], "4.14.2": ["mantra 2"]}


def test_fetch_md_tree_truncated_with_leaf_contents():
  sec = "https://indike.org/pramana/in.test.work.1"
  pages = {
    f"{sec}?format=md": (
      "## Contents (2)\n\n"
      f"- [1.1]({sec}.1)\n"
      f"- [1.2]({sec}.2)\n\n"
      f"### [1.1]({sec}.1)\n\nVerse 1\n\n"
      "_First 1 of 2 passages._\n"
    ),
    f"{sec}.2?format=md": f"### [1.2]({sec}.2)\n\nVerse 2\n",
  }
  session = mock.MagicMock(spec=requests.Session)
  session.get.side_effect = lambda url, headers=None, timeout=None: _FakeResponse(200, text=pages[url])
  res = indike.fetch_md_tree_passages(sec, is_english=True, delay_s=0.0, session=session)
  assert res == {"1.1": ["Verse 1"], "1.2": ["Verse 2"]}
  # Only fetches sec and the missing leaf .2 (skips .1 since 1.1 is already parsed)
  assert [c.args[0] for c in session.get.call_args_list] == [f"{sec}?format=md", f"{sec}.2?format=md"]


def test_fetch_doc_passages_prefers_api_and_falls_back_to_md(tmp_path):
  doc = "in.test.work~en-mt"
  api_url = indike.api_content_url(doc, fmt="json")
  session = mock.MagicMock(spec=requests.Session)
  session.get.return_value = _FakeResponse(
    200,
    payload={"path": doc, "lang": "en", "passages": [{"loc": "1.1", "text": "Api line"}]},
  )
  out = indike.fetch_doc_passages(doc, cache_dir=tmp_path, delay_s=0.0, session=session)
  assert out == {"1.1": ["Api line"]}
  assert session.get.call_args.args[0] == api_url
  assert (tmp_path / "json" / f"{doc}.json").is_file()

  # Offline cache hit with no HTTP calls
  session.reset_mock()
  assert indike.fetch_doc_passages(doc, cache_dir=tmp_path, delay_s=0.0, session=session) == {"1.1": ["Api line"]}
  assert session.get.call_count == 0

  # Fallback to ?format=md if API returns empty or 404
  md_url = indike.passage_md_url(doc)
  session.get.side_effect = [
    _FakeResponse(404),
    _FakeResponse(200, text=f"### [1.1](https://indike.org/pramana/{doc}.1.1)\n\nMd fallback \\[ok\\]\n"),
  ]
  fallback_cache = tmp_path / "fb"
  out_fb = indike.fetch_doc_passages(doc, cache_dir=fallback_cache, delay_s=0.0, session=session)
  assert out_fb == {"1.1": ["Md fallback [ok]"]}
  assert session.get.call_args_list[1].args[0] == md_url


def test_extract_jolly_passages_binds_notes_and_splits_sacred_texts():
  # 1. `kind='note'` + orphan chapter note binding (Nārada / Bṛhaspati pattern)
  narada_like = {
    "path": "in.niti.dharma.narada~en-jolly",
    "url": "https://indike.org/pramana/in.niti.dharma.narada~en-jolly",
    "sources": [{"edition": "J. Jolly, SBE vol. 33, 1889", "license": "Public domain"}],
    "passages": [
      {"loc": "app", "kind": "chapter", "title": "Appendix: Theft", "text": None},
      {"loc": "app.n1", "kind": "note", "text": "Nepalese MS only."},
      {"loc": "app.1", "kind": "verse", "text": "Two kinds of robbers."},
      {"loc": "app.1.n1", "kind": "note", "text": "See Manu IX, 256."},
    ],
  }
  extracted = indike.extract_jolly_passages(narada_like, work_tag="jn")
  assert list(extracted.keys()) == ["app"]
  assert len(extracted["app"]) == 1
  md = extracted["app"][0].rendered_markdown()
  assert "Two kinds of robbers. [^jn_app_n1] [^jn_app_1_n1]" in md
  assert "[^jn_app_n1]: Nepalese MS only." in md
  assert "[^jn_app_1_n1]: See Manu IX, 256." in md

  attr = indike.format_jolly_attribution(narada_like)
  assert "<details><summary>Jolly - विस्तारः (द्रष्टुं नोद्यम्)</summary>" in attr
  assert "in.niti.dharma.narada~en-jolly" in attr

  # 2. Sacred-Texts inline artifacts + multi-item concatenation split (Viṣṇu pattern)
  visnu_like = {
    "path": "in.niti.dharma.visnu~en-jolly",
    "passages": [
      {"loc": "6", "kind": "chapter", "title": "VI", "text": None},
      {
        "loc": "6.39",
        "kind": "verse",
        "text": "And (so must he pay) which was\n[38, 39. See Jolly, p. 309.] contracted for the family.",
      },
      {"loc": "60", "kind": "chapter", "title": "LX", "text": None},
      {"loc": "60.5", "kind": "verse", "text": "Nor in the shade of a tree;"},
      {
        "loc": "60.6",
        "kind": "verse",
        "text": "Nor on barren soil; 7. Nor on fresh grass; 8. Nor where there are worms.\n{p. 195}",
      },
    ],
  }
  v_ext = indike.extract_jolly_passages(visnu_like, work_tag="jv")
  assert "contracted for the family. [^jv_6_39_fn1]" in v_ext["6"][0].rendered_markdown()
  assert "[^jv_6_39_fn1]: 38, 39. See Jolly, p. 309." in v_ext["6"][0].rendered_markdown()
  assert [p.loc for p in v_ext["60"]] == ["60.5", "60.6", "60.7", "60.8"]
  assert v_ext["60"][2].prose == "Nor on fresh grass;"
  assert v_ext["60"][3].prose == "Nor where there are worms."


def test_interleave_indike_translation_bilingual_dp_and_wrap():
  sa_payload = {
    "path": "in.purana.varaha",
    "passages": [
      {"loc": "1.p1", "kind": "verse", "text": "atha śrīvarāhapurāṇam"},
      {"loc": "1.1", "kind": "verse", "text": "khuramadhyagato yasya meruḥ khaṇakhaṇāyate .. 1.1 .."},
      {
        "loc": "1.2",
        "kind": "verse",
        "text": "ekasthānātsadā yūyaṃ prasthitāḥ kutra vā sadā ..\npretā ūcuḥ ..\nkṣutpipāsāturā nityaṃ bahuduḥkhasamanvitāḥ .. 2 ..",
      },
      {"loc": "1.3", "kind": "verse", "text": "jayasva devi cāmuṇḍe jaya bhūtāpahāriṇi .. 3 .."},
      {"loc": "1.4", "kind": "verse", "text": "viśvamūrte śubhe śuddhe virūpākṣi trilocane .. 4 .."},
      {"loc": "1.5", "kind": "colophon", "text": "iti śrīvarāhapurāṇe prathamo'dhyāyaḥ .. 1 .."},
      {"loc": "1.2.1", "kind": "verse", "text": "nested duplicate chapter item"},
      {"loc": "2.1", "kind": "verse", "text": "chapter two verse one"},
    ],
  }
  en_payload = {
    "path": "in.purana.varaha~en-mt",
    "url": "https://indike.org/pramana/in.purana.varaha~en-mt",
    "sources": [{"edition": "Machine translation by Gemini 3.8 Flash", "license": "CC0 1.0"}],
    "passages": [
      {"loc": "1.p1", "kind": "verse", "text": "Now begins the Varāhapurāṇa."},
      {
        "loc": "1.1",
        "kind": "verse",
        "text": "Inside whose hoof Meru rattles like a pebble.\nThus ends the first chapter in the Varāha Purāṇa.",
      },
      {
        "loc": "1.2",
        "kind": "verse",
        "text": 'Having departed from a single place, where are you always going?"\nThe ghosts said:\n"Constantly afflicted by hunger and thirst, accompanied by much suffering,',
      },
      {"loc": "1.3", "kind": "verse", "text": "Victory to you, O goddess Cāmuṇḍā, destroyer of spirits."},
      {"loc": "1.4", "kind": "verse", "text": "O universe-formed, auspicious, pure, three-eyed one."},
      {"loc": "1.5", "kind": "colophon", "text": "Thus ends chapter 1."},
      {"loc": "1.2.1", "kind": "verse", "text": "nested duplicate chapter translation"},
      {"loc": "2.1", "kind": "verse", "text": "Chapter two verse one translation."},
    ],
  }

  by_ch = indike.group_indike_bilingual_chapters(sa_payload, en_payload)
  assert [loc for loc, _, _ in by_ch["1"]] == ["1.p1", "1.1", "1.2", "1.3", "1.4"]
  assert "Thus ends the first chapter" not in by_ch["1"][1][2]  # spurious trailing colophon stripped

  local_md = (
    "---\ntitle: ००१\n\n---\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "खुरमध्य-गतो यस्य मेरुः खणखणायते ॥ १.१ ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "खुरमध्यगतो यस्य मेरुः खणखणायते ॥ १.१ ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "एकस्थानात् सदा यूयं प्रस्थिताः कुत्र वा सदा ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "एकस्थानात्सदा यूयं प्रस्थिताः कुत्र वा सदा ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "प्रेता ऊचुः ॥  \nक्षुत्पिपासातुरा नित्यं बहुदुःखसमन्विताः ॥ २ ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "प्रेता ऊचुः ॥  \nक्षुत्पिपासातुरा नित्यं बहुदुःखसमन्विताः ॥ २ ॥\n"
    "</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "जयस्व देवि चामुण्डे जय भूतापहारिणि ॥ ३ ॥  \nविश्वमूर्ते शुभे शुद्धे विरूपाक्षि त्रिलोचने ॥ ४ ॥\n"
    "</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "जयस्व देवि चामुण्डे जय भूतापहारिणि ॥ ३ ॥  \nविश्वमूर्ते शुभे शुद्धे विरूपाक्षि त्रिलोचने ॥ ४ ॥\n"
    "</details>\n"
  )

  out_md, stats = indike.interleave_indike_translation_into_markdown(local_md, by_ch["1"])
  assert stats["inserted"] == 4
  assert stats["matched_1_to_1"] == 1
  assert stats["matched_m_to_1"] == 1
  assert stats["matched_1_to_k"] == 1
  assert stats["unmatched_local"] == 0
  assert out_md.count("<details><summary>सर्वाष् टीकाः</summary>") == 4
  assert out_md.count("<details><summary>Gemini 3.8 Flash</summary>") == 4
  assert out_md.count("<details>") + out_md.count("<details open>") == out_md.count("</details>")
  # Speaker line snapped onto the block starting with प्रेता ऊचुः ॥
  assert "The ghosts said:  \n\"Constantly afflicted" in out_md
  assert 'going?"\n</details>' in out_md
  # 1:k multi-verse block got both verse translations
  assert "Victory to you, O goddess Cāmuṇḍā" in out_md and "three-eyed one." in out_md
  # Idempotent re-run produces identical output
  out_md2, _ = indike.interleave_indike_translation_into_markdown(out_md, by_ch["1"])
  assert out_md2 == out_md

  attr = indike.format_attribution_details(en_payload, summary_prefix=indike.GEMINI_SUMMARY_TITLE)
  assert "<details><summary>Gemini 3.8 Flash - विस्तारः (द्रष्टुं नोद्यम्)</summary>" in attr
  assert "in.purana.varaha~en-mt" in attr


def test_group_indike_bilingual_chapters_multipart_and_notes():
  # 1. Multi-part (chapter_depth=2): `1.2.1` must not be mistaken for a nested duplicate chapter,
  #    while real verses containing `purāṇasya` or `samāptiṣu` stay kept and colophons are dropped.
  sa_multi = {
    "passages": [
      {"loc": "1.1.1", "kind": "verse", "text": "iti kṛtyasamuddeśaḥ purāṇasyopavarṇitaḥ"},
      {"loc": "1.1.2.p1", "kind": "prose", "text": "iti śrīkūrmapurāṇe pūrvavibhāge prathamo'dhyāyaḥ"},
      {"loc": "1.2.1", "kind": "verse", "text": "namaskṛtyāprameyāya viṣṇave kūrmarūpiṇe"},
      {"loc": "2.1.1", "kind": "verse", "text": "uttare bhāge prathamo mantraḥ"},
    ]
  }
  en_multi = {
    "passages": [
      {"loc": "1.1.1", "kind": "verse", "text": "Thus the summary of the Purana is described."},
      {"loc": "1.1.2.p1", "kind": "prose", "text": "Thus ends chapter 1."},
      {"loc": "1.2.1", "kind": "verse", "text": "Bowing to Visnu in tortoise form."},
      {"loc": "2.1.1", "kind": "verse", "text": "First verse of part two."},
    ]
  }
  grouped = indike.group_indike_bilingual_chapters(sa_multi, en_multi, chapter_depth=2)
  assert list(grouped.keys()) == ["1.1", "1.2", "2.1"]
  assert [loc for loc, _, _ in grouped["1.1"]] == ["1.1.1"]
  assert [loc for loc, _, _ in grouped["1.2"]] == ["1.2.1"]

  # 2. Flat (chapter_depth=1): apparatus `note` skipped, `p`-subpart prose kept, real verse with `samāptiṣu` kept.
  sa_flat = {
    "passages": [
      {"loc": "1.1", "kind": "verse", "text": "iti hetau prakaraṇe prakāśādisamāptiṣu"},
      {"loc": "1.2.p1", "kind": "prose", "text": "prose sub-passage inside chapter 1 verse 2"},
      {"loc": "1.2.p2", "kind": "note", "text": "1 lakṣmīmiti gha pāṭhaḥ"},
      {"loc": "2.1", "kind": "verse", "text": "chapter two verse one"},
    ]
  }
  en_flat = {
    "passages": [
      {"loc": "1.1", "kind": "verse", "text": "Thus in cause, topic, and completions."},
      {"loc": "1.2.p1", "kind": "prose", "text": "Prose sub-passage translation."},
      {"loc": "1.2.p2", "kind": "note", "text": "Variant reading note."},
      {"loc": "2.1", "kind": "verse", "text": "Chapter two verse one translation."},
    ]
  }
  flat = indike.group_indike_bilingual_chapters(sa_flat, en_flat, chapter_depth=1)
  assert [loc for loc, _, _ in flat["1"]] == ["1.1", "1.2.p1"]


def test_interleave_indike_work_into_dir_with_bare_split_and_fallback(tmp_path):
  import re
  work_dir = tmp_path / "purana"
  (work_dir / "01").mkdir(parents=True)
  idx_file = work_dir / "_index.md"
  idx_file.write_text('+++\ntitle = "+Test"\n+++\n', encoding="utf-8")
  # Chapter 01/01.md is bare Sanskrit; chapter 01/02.md has a shifted key ("1.2" absent in Pramāṇa,
  # merged inside "1.1" so khanda 4-gram fallback must recover it!)
  (work_dir / "01" / "01.md").write_text(
    "---\ntitle: 01\n\n---\n                 सूत उवाच ।  \n"
    "नमस्कृत्वाप्रमेयाय विष्णवे कूर्मरूपिणे ।  \n"
    "पुराणं सम्प्रवक्ष्यामि यदुक्तं विश्वयोनिना ॥ १ ॥\n",
    encoding="utf-8",
  )
  (work_dir / "01" / "02.md").write_text(
    "---\ntitle: 02\n---\n"
    "सत्रान्ते सूतमनघं नैमिषीया महर्षयः ।  \n"
    "पुराणसंहितां पुण्यां पप्रच्छू रोमहर्षणम् ॥ १ ॥\n",
    encoding="utf-8",
  )

  sa_payload = {
    "path": "in.purana.test",
    "passages": [
      {
        "loc": "1.1.1",
        "kind": "verse",
        "text": "namaskṛtyāprameyāya viṣṇave kūrmarūpiṇe /\npurāṇaṃ sampravakṣyāmi yaduktaṃ viśvayoninā",
      },
      {
        "loc": "1.1.2",
        "kind": "verse",
        "text": "satrānte sūtamanaghaṃ naimiṣīyā maharṣayaḥ /\npurāṇasaṃhitāṃ puṇyāṃ papracchū romaharṣaṇam",
      },
    ],
  }
  en_payload = {
    "path": "in.purana.test~en-mt",
    "url": "https://indike.org/pramana/in.purana.test~en-mt",
    "sources": [{"edition": "Machine translation by Gemini 3.8 Flash", "license": "CC0 1.0"}],
    "passages": [
      {"loc": "1.1.1", "kind": "verse", "text": "Having bowed to Viṣṇu in tortoise form, I proclaim the Purāṇa."},
      {"loc": "1.1.2", "kind": "verse", "text": "At the end of the session, the sages asked Sūta Romaharṣaṇa."},
    ],
  }

  stats = indike.interleave_indike_work_into_dir(
    "in.purana.test",
    "in.purana.test~en-mt",
    work_dir,
    chapter_key_fn=lambda root, f: f"{int(f.relative_to(root).parts[0])}.{int(f.stem)}",
    chapter_depth=2,
    split_bare_files=True,
    add_verse_ids=True,
    attribution_index_path=idx_file,
    sa_payload=sa_payload,
    en_payload=en_payload,
  )
  assert stats["files"] == 2
  assert stats["split_bare"] == 2
  assert stats["inserted"] == 2
  assert stats["fallback_used"] == 1
  ch1 = (work_dir / "01" / "01.md").read_text(encoding="utf-8")
  ch2 = (work_dir / "01" / "02.md").read_text(encoding="utf-8")
  assert "<summary>विश्वास-प्रस्तुतिः - १ " in ch1
  assert not re.search(r"(?m)^[ \t]+<details", ch1)
  assert "Having bowed to Viṣṇu in tortoise form" in ch1
  assert "<summary>सर्वाष् टीकाः</summary>" in ch2
  assert "the sages asked Sūta Romaharṣaṇa." in ch2
  assert "Gemini 3.8 Flash - विस्तारः" in idx_file.read_text(encoding="utf-8")

  # Verify fallback_min_coverage rejects spurious cliché matches on absent chapters
  (work_dir / "01" / "03.md").write_text(
    "---\ntitle: 03\n\n---\n"
    "नमस्कृत्वाप्रमेयाय विष्णवे कूर्मरूपिणे ।  \n"
    "पुराणं सम्प्रवक्ष्यामि यदुक्तं विश्वयोनिना ॥ १ ॥\n\n"
    "भिन्नं प्रकरणं सर्वम् अत्र नोक्तं क्वचित् पुरा ।  \n"
    "तस्माद् अन्यत् प्रयोक्तव्यं वचनं मुनिपुङ्गवैः ॥ २ ॥\n\n"
    "तृतीयोऽयं विशेषो हि नास्ति प्रमाणपुस्तके ।  \n"
    "अतस्तस्य न दातव्यं भाषान्तरम् असंगतम् ॥ ३ ॥\n\n"
    "चतुर्थोऽपि तथा ज्ञेयः पृथग्भावसमन्वितः ।  \n"
    "न हि श्लोकाः समाः सन्ति पुराणान्तरवर्तिनः ॥ ४ ॥\n",
    encoding="utf-8",
  )
  stats_absent = indike.interleave_indike_work_into_dir(
    "in.purana.test",
    "in.purana.test~en-mt",
    work_dir,
    chapter_key_fn=lambda root, f: f"{int(f.relative_to(root).parts[0])}.{int(f.stem)}",
    chapter_depth=2,
    file_filter=lambda root, f: f.name == "03.md",
    split_bare_files=True,
    fallback_min_coverage=0.35,
    sa_payload=sa_payload,
    en_payload=en_payload,
  )
  assert stats_absent["fallback_used"] == 0
  assert stats_absent["inserted"] == 0
  assert "<summary>Gemini 3.8 Flash</summary>" not in (work_dir / "01" / "03.md").read_text(encoding="utf-8")


def test_human_translation_parsers_and_inserter():
  # 1. Subba Rau: synopsis + unnumbered v1 + OCR hyphenation + bracketed interpolation + merged ch 1.5 + 10.87 V/D
  sr_payload = {
    "path": "in.purana.bhagavata~en-subbarau",
    "passages": [
      {"loc": "1.4.p1", "text": "Synopsis of ch 4."},
      {"loc": "1.4.p2", "text": "1. Suta said: First verse of ch 4 re-"},
      {"loc": "1.4.p3", "text": "nounced the world."},
      {"loc": "1.4.p4", "text": "[1. Interpolated Vijayadhvaja verse.]"},
      {"loc": "1.4.p5", "text": "15. Fifteenth verse of ch 4."},
      {"loc": "1.4.p6", "text": "Synopsis of ch 5."},
      {"loc": "1.4.p7", "text": "1. Suta said: First verse of ch 5."},
      {"loc": "10.87.p1", "text": "Sruti Gita."},
      {"loc": "10.87.p2", "text": "Parikshit said: Unnumbered verse one."},
      {"loc": "10.87.p3", "text": "2. Second verse."},
      {"loc": "10.87.p4", "text": "II VISISHTA - ADVAITA."},
      {"loc": "10.87.p5", "text": "1. V. Visishtadvaita reading of verse one."},
      {"loc": "10.87.p6", "text": "(Vijayadhvaja’s commentary.)"},
      {"loc": "10.87.p7", "text": "1. D. Dvaita reading of verse one."},
    ],
  }
  sr = indike.parse_subbarau_chapters(sr_payload, expected_chapters={(1, 4), (1, 5), (10, 87)})
  assert (1, 4) in sr and (1, 5) in sr and (10, 87) in sr
  syn4, e4 = sr[(1, 4)]
  assert syn4 == "Synopsis of ch 4."
  assert len(e4) == 2 and e4[0].start_v == 1 and "renounced the world." in e4[0].text
  assert "[1. Interpolated Vijayadhvaja verse.]" in e4[0].text
  syn5, e5 = sr[(1, 5)]
  assert syn5 == "Synopsis of ch 5." and len(e5) == 1 and e5[0].start_v == 1
  syn87, e87 = sr[(10, 87)]
  assert syn87 == "Sruti Gita." and len(e87) == 2
  assert "**Viśiṣṭādvaita:** Visishtadvaita reading" in e87[0].text
  assert "**Dvaita (Vijayadhvaja):** Dvaita reading" in e87[0].text

  # 2. Vijñānānanda: multi-verse ranges + Note + colophon strip
  vij_payload = {
    "passages": [
      {"loc": "1.1.1", "text": "Verse one.\nNote:-- First note."},
      {"loc": "1.1.2", "text": "Verses two and three.\nThus ends the first chapter of the first Skandha."},
    ]
  }
  vij = indike.parse_vijnanananda_chapters(vij_payload)
  mulas = ["श्लोक एकः ॥ १ ॥", "श्लोक द्वौ ॥ २ ॥", "श्लोक त्रयः ॥ ३ ॥"]
  bodies, labels, st = indike.align_numbered_translations_to_mula_blocks(
    mulas, vij[(1, 1)], open_last_range=True
  )
  assert st["matched_entries"] == 2
  assert "> *Note:* First note." in bodies[0] and labels[0] == ""
  assert "Thus ends" not in bodies[1] and labels[1] == "2–3"
  assert bodies[2] == ""

  # 3. Taluqdar: trailing —N. + Note.— folding + placement ahead of Gemini 3.8 Flash
  tal_payload = {
    "passages": [
      {"loc": "1.p1", "text": "May the feet of Bhava disperse obstacles.—1."},
      {"loc": "1.p2", "text": "Note.—Bhava is Śiva."},
      {"loc": "1.p3", "text": "Verses two and three translated.—2–3."},
    ]
  }
  tal = indike.parse_taluqdar_chapters(tal_payload)
  tbodies, tlabels, tst = indike.align_numbered_translations_to_mula_blocks(mulas, tal[1])
  assert tst["matched_entries"] == 2
  assert "> *Note:* Bhava is Śiva." in tbodies[0]
  assert tlabels[1] == "2–3"

  host = (
    "<details open><summary>विश्वास-प्रस्तुतिः - १</summary>\n\nश्लोक एकः ॥ १ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>Gemini 3.8 Flash</summary>\n\nMT verse 1.\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nश्लोक एकः ॥ १ ॥\n</details>\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - २</summary>\n\nश्लोक द्वौ ॥ २ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>Gemini 3.8 Flash</summary>\n\nMT verse 2.\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\nश्लोक द्वौ ॥ २ ॥\n</details>\n</details>\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - ३</summary>\n\nश्लोक त्रयः ॥ ३ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\nश्लोक त्रयः ॥ ३ ॥\n</details>\n</details>\n"
  )
  out, ins = indike.insert_commentary_or_translation_blocks(
    host, tbodies, summary_title="Taluqdar", position="above_mula", range_labels=tlabels
  )
  assert ins == 2
  # Human translation sits BEFORE Gemini 3.8 Flash
  assert out.index("<summary>Taluqdar</summary>") < out.index("<summary>Gemini 3.8 Flash</summary>")
  assert "<summary>Taluqdar (vv. 2–3)</summary>" in out
  # Idempotent re-run
  out2, ins2 = indike.insert_commentary_or_translation_blocks(
    out, tbodies, summary_title="Taluqdar", position="above_mula", range_labels=tlabels
  )
  assert ins2 == 2 and out2 == out


def test_sanskrit_commentary_chapter_and_verse_alignment():
  assert "ॐ नमो भगवते वासुदेवाय ॥" in indike.transliterate_indike_sa_to_devanagari(
    "※ || oṃ namo bhagavate vāsudevāya ||"
  )

  # Chapter mapping: two OCR-split groups map to ch 1, noise skipped, ch 2 mapped
  local_chs = [
    (1, "सूत उवाच । नमस्कृत्वाप्रमेयाय विष्णवे कूर्मरूपिणे । पुराणं सम्प्रवक्ष्यामि यदुक्तं विश्वयोनिना ॥ १ ॥"),
    (2, "गीतेन सरहस्येन कलकण्ठीकलेन हि ॥ १३ ॥ सुतालेन सुरङ्गेण धातुमात्राकलावता ॥ १४ ॥"),
  ]
  comm_groups = [
    ("0", [("0.1", "prastāvanā mudraṇālaye kalikātāyām")]),
    ("1a", [("1a.1", "namaskṛtyāprameyāya viṣṇave kūrmarūpiṇe iti ||")]),
    ("1b", [("1b.1", "purāṇaṃ sampravakṣyāmi yaduktaṃ viśvayoninā ||")]),
    ("2", [
      ("2.12", "sarahasyena gopyasahitena | kalakaṇṭhīkalena kokilasvaramanohareṇa ||"),
      ("2.13", "sutālena śobhanatālena suraṅgeṇa dhātumātrākalāvatā ||"),
    ]),
  ]
  mapped, trace = indike.map_commentary_chapters_monotonic(comm_groups, local_chs, min_cos=0.05)
  assert list(mapped.keys()) == [1, 2]
  assert len(mapped[1]) == 2  # merged 1a + 1b

  # Verse alignment with +1 verse offset (loc 2.12 -> verse 13, loc 2.13 -> verse 14) + noise skip
  local_mulas = [
    "कुम्भोद्भूत तदाश्चर्यं विलोक्य जगदम्बिका ॥ १ ॥",
    "गीतेन सरहस्येन कलकण्ठीकलेन हि ॥ १३ ॥",
    "सुतालेन सुरङ्गेण धातुमात्राकलावता ॥ १४ ॥",
  ]
  entries = [
    ("80.12", "sarahasyena gopyasahitena | kalakaṇṭhīkalena kokilasvaramanohareṇa ||"),
    ("80.13", "sutālena śobhanatālena suraṅgeṇa dhātumātrākalāvatā ||"),
    ("80.99", "asambaddham apāṭhitaṃ vākyaṃ nāsti atra ||"),
  ]
  bodies, st = indike.align_sanskrit_commentary_to_mula_blocks(local_mulas, entries, min_score=0.12)
  assert st["matched_entries"] == 2
  assert bodies[0] == ""
  assert "सरहस्येन गोप्यसहितेन" in bodies[1]
  assert "सुतालेन शोभनतालेन" in bodies[2]

  # Insertion below मूलम् into unwrapped markdown wraps into सर्वाष् टीकाः & is idempotent
  unwrapped = (
    "<details open><summary>विश्वास-प्रस्तुतिः - १३</summary>\n\n"
    "गीतेन सरहस्येन कलकण्ठीकलेन हि ॥ १३ ॥\n</details>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "गीतेन सरहस्येन कलकण्ठीकलेन हि ॥ १३ ॥\n</details>\n"
  )
  out, ins = indike.insert_commentary_or_translation_blocks(
    unwrapped, [bodies[1]], summary_title="रामानन्दः", position="below_mula"
  )
  assert ins == 1
  assert "<summary>सर्वाष् टीकाः</summary>" in out
  assert out.index("<summary>मूलम्</summary>") < out.index("<summary>रामानन्दः</summary>")
  out2, ins2 = indike.insert_commentary_or_translation_blocks(
    out, [bodies[1]], summary_title="रामानन्दः", position="below_mula"
  )
  assert ins2 == 1 and out2 == out


def test_prose_verse_aligner_and_note_binding():
  # 1. Cross-edition Indological token normalization (19th-c. Wilson/Dutt vs modern IAST)
  t_old = indike.normalize_indic_english_tokens("Puńd́aríkáksha Víswabhávana Pāraçara Vishńu")
  t_new = indike.normalize_indic_english_tokens("Puṇḍarīkākṣa Viśvabhāvana Parāśara Viṣṇu")
  assert t_old == t_new

  # 2. Paired note parsing (Pargiter/Dutt style `[1]:` + body) + synopsis extraction
  parg_payload = {
    "passages": [
      {"loc": "1.p1", "kind": "prose", "text": "Jaimini questions Markandeya about the Mahabharata."},
      {"loc": "1.p2", "kind": "prose", "text": "Having adored Narayana and Sarasvati, let him utter victory."},
      {
        "loc": "1.p3",
        "kind": "prose",
        "text": "Jaimini spoke: Sir, the high-souled Vyasa related the Mahabharata. Markandeya, devoid of eighteen[1] defects, spoke.",
      },
      {"loc": "1.p4", "kind": "prose", "text": "Markandeya spoke: The time for my religious rites has arrived."},
      {"loc": "1.p4.n1", "kind": "note", "text": "[1]:"},
      {"loc": "1.p4.n2", "kind": "note", "text": "The eighteen defects are palpitation, fear, etc."},
    ]
  }
  parsed = indike.parse_prose_chapters_with_notes(
    parg_payload,
    chapter_key_fn=lambda loc: int(loc.split(".")[0]) if loc.split(".")[0].isdigit() else None,
    work_tag="parg",
    synopsis_first_para=True,
  )
  syn, passages = parsed[1]
  assert "Jaimini questions Markandeya" in syn
  assert len(passages) == 3
  assert "[^parg_1_n1]" in passages[1].prose

  # 3. Verse alignment against reference English + Sanskrit मूलम् (with footnote bound to exact verse!)
  local_mulas = [
    "नारायणं नमस्कृत्य नरं चैव नरोत्तमम् । देवीं सरस्वतीं व्यासं ततो जयमुदीरयेत् ॥ १ ॥",
    "जैमिनिरुवाच । भगवन् व्यासेन कथितं महाभारतमाख्यानम् ॥ २ ॥",
    "अष्टादशदोषरहितो मार्कण्डेयो महामुनिः ॥ ३ ॥",
    "मार्कण्डेय उवाच । प्राप्ता मे धर्मक्रियावेला ॥ ४ ॥",
  ]
  local_ref_en = [
    "Having bowed to Nārāyaṇa, Nara, Sarasvatī, and Vyāsa, let one utter victory.",
    "Jaimini said: Lord, Vyāsa narrated the Mahābhārata.",
    "Mārkaṇḍeya, the great sage devoid of the eighteen defects,",
    "Mārkaṇḍeya said: The time for my religious duties has come.",
  ]
  bodies, labels, st = indike.align_prose_translation_to_verses(
    local_mulas, passages, local_ref_en=local_ref_en
  )
  assert st["inserted_slots"] == 4
  assert st["notes_bound"] == 1
  assert "Narayana and Sarasvati" in bodies[0]
  assert "Jaimini spoke:" in bodies[1] and "Mahabharata" in bodies[1]
  assert "eighteen[^parg_1_n1] defects" in bodies[2]
  assert "[^parg_1_n1]: The eighteen defects are palpitation, fear, etc." in bodies[2]
  assert "Markandeya spoke:" in bodies[3] and "religious rites" in bodies[3]

  # 4. Parent-keyed notes (Wilson style `1.1.2.n1`) + condensed prose range label `(vv. 1–2)`
  wil_payload = {
    "passages": [
      {"loc": "1.1.1", "kind": "prose", "text": "Glory to Puńd́aríkáksha and Víswabhávana."},
      {"loc": "1.1.1.n1", "kind": "note", "text": "Appellations of Vishnu."},
      {"loc": "1.1.2", "kind": "prose", "text": "Maitreya bowed to Parāśara and asked about creation."},
    ]
  }
  wil_parsed = indike.parse_prose_chapters_with_notes(
    wil_payload,
    chapter_key_fn=lambda loc: ".".join(loc.split(".")[:2]),
    work_tag="wil",
  )
  w_mulas = [
    "जय पुण्डरीकाक्ष ॥ १ ॥",
    "विश्वभावन नमस्ते ॥ २ ॥",
    "सृष्टिविषये मैत्रेयः पराशरमपृच्छत् ॥ ३ ॥",
  ]
  w_refs = [
    "Victory to Puṇḍarīkākṣa.",
    "Salutation to Viśvabhāvana.",
    "Maitreya asked Parāśara concerning creation.",
  ]
  wb, wl, wst = indike.align_prose_translation_to_verses(
    w_mulas, wil_parsed["1.1"][1], local_ref_en=w_refs
  )
  assert wst["notes_bound"] == 1
  assert "[^wil_1_1_1_n1]: Appellations of Vishnu." in wb[0]
  assert wl[0] == "1–2"
  assert "Maitreya bowed" in wb[2]


def test_fetch_doc_segments_paginated_and_fallback(tmp_path, monkeypatch):
  import requests

  assert indike.api_segments_url("in.darkages.maratha.daftar.peshwa-daftar") == (
    "https://indike.org/pramana/api/segments/in.darkages.maratha.daftar.peshwa-daftar"
  )

  pages = {
    None: {"segments": [{"loc": "1.1", "text": "letter one"}], "next": 1},
    1: {"segments": [{"loc": "1.2", "text": "letter two"}], "next": None},
  }

  class _FakeResp:
    status_code = 200
    def __init__(self, payload):
      self._payload = payload
    def raise_for_status(self):
      pass
    def json(self):
      return self._payload

  class _FakeSess:
    headers = {}
    def get(self, url, params=None, timeout=None):
      return _FakeResp(pages[(params or {}).get("after")])

  monkeypatch.setattr(
    indike,
    "fetch_url_cached",
    lambda *a, **kw: (_ for _ in ()).throw(requests.exceptions.ChunkedEncodingError("truncated")),
  )
  monkeypatch.setattr(
    indike,
    "fetch_node_info",
    lambda *a, **kw: {"title": "Peshwa Daftar", "lang": "mr", "edition": "Sardesai", "license": "PD", "sources": []},
  )
  doc = indike.fetch_doc_json(
    "in.darkages.maratha.daftar.peshwa-daftar",
    cache_dir=tmp_path,
    session=_FakeSess(),
  )
  assert doc["title"] == "Peshwa Daftar"
  assert [p["loc"] for p in doc["passages"]] == ["1.1", "1.2"]
  # Cached JSON file is written and reusable without network
  assert (tmp_path / "json" / "in.darkages.maratha.daftar.peshwa-daftar.json").exists()


  # 5. Monotonic English chapter mapper (handles shifted numbering cleanly)
  mapped, _ = indike.map_english_chapters_monotonic(
    [
      (1, "Garuda invoked Vishnu and Rishis questioned Suta about cosmology."),
      (2, "Extra apocryphal chapter absent locally about astronomy charts."),
      (3, "Worship of Narayana with lotus flowers and sacred mantras."),
    ],
    [
      (1, "Suta answered the sages on Garuda and Vishnu cosmology."),
      (2, "Rules for worshipping Narayana with sacred mantras and lotus flowers."),
    ],
    min_cos=0.05,
  )
  assert mapped == {1: [1], 2: [3]}


def test_cross_lingual_chapter_mapper_and_human_dir_drivers(tmp_path):
  import pytest

  # 1. Cross-lingual English-to-Sanskrit monotonic mapper with 1:2 split (1 Ganguli sec -> 2 local chs)
  prose_chs = [
    ("1", "Yudhishthira questioned Bhishma on Kurukshetra about royal duties and rajadharma. Janamejaya listened to Vaisampayana."),
    ("2", "Arjuna drew Gandiva and Krishna spoke about Arjuna's devotion at Hastinapura."),
  ]
  local_sa = [
    ("ch1", "युधिष्ठिर उवाच । भीष्मं कुरुक्षेत्रे राजधर्मं पप्रच्छ ।"),
    ("ch2", "जनमेजय उवाच । वैशम्पायनः राजधर्मकथां जगाद ।"),
    ("ch3", "अर्जुनः गाण्डीवं धनुः कृष्णश्च हस्तिनापुरे ॥"),
  ]
  groups, _ = indike.map_english_chapters_to_sanskrit_monotonic(prose_chs, local_sa, min_sim=0.02)
  assert len(groups) == 2
  assert groups[0][0] == ["1"] and groups[0][1] == ["ch1", "ch2"]
  assert groups[1][0] == ["2"] and groups[1][1] == ["ch3"]

  # 2. End-to-end human commentary & human prose directory drivers
  work_dir = tmp_path / "epic"
  work_dir.mkdir()
  idx_p = work_dir / "_index.md"
  idx_p.write_text("---\ntitle: Epic\n---\n", encoding="utf-8")
  (work_dir / "01.md").write_text(
    "---\ntitle: 01\n---\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - १</summary>\n\n"
    "युधिष्ठिर उवाच । भीष्मं कुरुक्षेत्रे राजधर्मं पप्रच्छ ॥ १ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम् (गोरक्षपुर-पाठः)</summary>\n\n"
    "युधिष्ठिर उवाच । भीष्मं कुरुक्षेत्रे राजधर्मं पप्रच्छ ॥ १ ॥\n</details>\n</details>\n",
    encoding="utf-8",
  )
  (work_dir / "02.md").write_text(
    "---\ntitle: 02\n---\n"
    "<details open><summary>विश्वास-प्रस्तुतिः - १</summary>\n\n"
    "अर्जुनः गाण्डीवं धनुः कृष्णश्च हस्तिनापुरे ॥ १ ॥\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम् (गोरक्षपुर-पाठः)</summary>\n\n"
    "अर्जुनः गाण्डीवं धनुः कृष्णश्च हस्तिनापुरे ॥ १ ॥\n</details>\n</details>\n",
    encoding="utf-8",
  )

  prose_payload = {
    "path": "in.lit.test~en-ganguli",
    "url": "https://indike.org/pramana/in.lit.test~en-ganguli",
    "sources": [{"edition": "K. M. Ganguli, 1883-1896", "license": "Public domain"}],
    "passages": [
      {"loc": "1.1", "kind": "prose", "text": "Yudhishthira said: O Bhishma on Kurukshetra, tell me of rajadharma."},
      {"loc": "2.1", "kind": "prose", "text": "Arjuna took Gandiva with Krishna in Hastinapura."},
    ],
  }
  comm_payload = {
    "path": "in.lit.test!vadiraja",
    "url": "https://indike.org/pramana/in.lit.test!vadiraja",
    "sources": [{"edition": "Lakṣaślokālaṅkāra", "license": "Public domain"}],
    "passages": [
      {"loc": "1.1", "kind": "prose", "text": "yudhiṣṭhira uvāca | bhīṣmaṃ kurukṣetre rājadharmaṃ papraccha iti ||"},
      {"loc": "2.1", "kind": "prose", "text": "arjunaḥ gāṇḍīvaṃ dhanuḥ kṛṣṇaśca hastināpure iti ||"},
    ],
  }
  st_p = indike.interleave_human_prose_into_dir(
    "in.lit.test~en-ganguli",
    work_dir,
    summary_title="Ganguli",
    mula_title_pattern=r"^मूलम् \(गोरक्षपुर-पाठः\)$",
    attribution_index_path=idx_p,
    payload=prose_payload,
  )
  assert st_p["files_updated"] == 2 and st_p["inserted_slots"] == 2

  st_c = indike.interleave_human_commentary_into_dir(
    "in.lit.test!vadiraja",
    work_dir,
    summary_title="वादिराजः (लक्षश्लोकालङ्कारः)",
    mula_title_pattern=r"^मूलम् \(गोरक्षपुर-पाठः\)$",
    max_per_mula=1,
    attribution_index_path=idx_p,
    payload=comm_payload,
  )
  assert st_c["files_updated"] == 2 and st_c["matched_entries"] == 2

  md1 = (work_dir / "01.md").read_text(encoding="utf-8")
  assert md1.index("<summary>Ganguli</summary>") < md1.index("<summary>मूलम् (गोरक्षपुर-पाठः)</summary>")
  assert md1.index("<summary>मूलम् (गोरक्षपुर-पाठः)</summary>") < md1.index("<summary>वादिराजः (लक्षश्लोकालङ्कारः)</summary>")
  idx_txt = idx_p.read_text(encoding="utf-8")
  assert "Ganguli - विस्तारः" in idx_txt and "वादिराजः (लक्षश्लोकालङ्कारः) - विस्तारः" in idx_txt

  # 3. CLI guardrail refuses ~en-mt without --allow-mt
  with pytest.raises(SystemExit):
    indike.main(["--mode", "prose", "--slug", "in.purana.varaha~en-mt", "--dir", str(work_dir), "--summary", "MT"])


def test_split_verse_translation_to_couplets_and_banded_opening_dp(tmp_path):
  # 1. Couplet splitter: 5 lines -> [2, 3] with scoped footnote binding + orphan note fallback
  pas = indike.IndikePassage(
    loc="1.1.1",
    section="1.1",
    kind="verse",
    prose=(
      "In the north stands Himalaya[^g_n1] vast and grand,\n"
      "King of the mountains stretching across the land.\n"
      "Immersed in eastern and western ocean tide,\n"
      "A measuring rod of earth in snowy pride,\n"
      "Where gods and sages evermore abide."
    ),
    notes=(
      ("g_n1", "The snowy mountain range."),
      ("g_n2", "Unreferenced stanza-level note."),
    ),
  )
  couplets = indike.split_verse_translation_to_couplets(pas, lines_per_unit=2)
  assert len(couplets) == 2
  assert couplets[0].loc == "1.1.1_c1"
  assert "  \n" in couplets[0].prose
  assert couplets[0].notes == (("g_n1", "The snowy mountain range."),)
  assert couplets[1].loc == "1.1.1_c2"
  assert len(couplets[1].prose.splitlines()) == 3
  assert couplets[1].notes == (("g_n2", "Unreferenced stanza-level note."),)

  # Verse alignment with split_couplets=True preserves poetic line breaks & binds footnotes near use
  mulas = [
    "अस्त्युत्तरस्यां दिशि देवतात्मा हिमालयो नाम नगाधिराजः ॥ १ ॥",
    "पूर्वापरौ तोयनिधी वगाह्य स्थितः पृथिव्या इव मानदण्डः ॥ २ ॥",
  ]
  bodies, _, st = indike.align_prose_translation_to_verses(mulas, [pas], split_couplets=True)
  assert st["inserted_slots"] == 2
  assert st["notes_bound"] == 2
  assert "Himalaya[^g_n1]" in bodies[0] and "[^g_n1]: The snowy mountain range." in bodies[0]
  assert "  \n" in bodies[0]
  assert "measuring rod" in bodies[1] and "[^g_n2]: Unreferenced stanza-level note." in bodies[1]

  # 2. Banded opening-verse + speaker-cue DP keeps near-1:1 chapters locked despite repeated body themes
  prose_chs = [
    ("1", "Narada spoke: Yudhishthira fought at Kurukshetra with Bhishma and Arjuna."),
    ("2", "Sanjaya spoke: Drona led Kurukshetra battle against Arjuna and Bhishma."),
    ("3", "Dhritarashtra spoke: Karna fought Bhishma and Arjuna on Kurukshetra."),
    ("4", "Vaisampayana spoke: Ashvatthama fought at Kurukshetra beside Bhishma."),
  ]
  local_sa = [
    ("c1", "नारद उवाच । युधिष्ठिरः कुरुक्षेत्रे भीष्मः अर्जुनः ॥"),
    ("c2", "सञ्जय उवाच । द्रोणः कुरुक्षेत्रे भीष्मः अर्जुनः ॥"),
    ("c3", "धृतराष्ट्र उवाच । कर्णः कुरुक्षेत्रे भीष्मः अर्जुनः ॥"),
    ("c4", "वैशम्पायन उवाच । अश्वत्थामा कुरुक्षेत्रे भीष्मः ॥"),
  ]
  aligned, _ = indike.map_english_chapters_to_sanskrit_monotonic(
    prose_chs,
    local_sa,
    min_sim=0.02,
    band_width=1,
    opening_weight=0.75,
  )
  assert [(s, l) for s, l, _ in aligned] == [
    (["1"], ["c1"]),
    (["2"], ["c2"]),
    (["3"], ["c3"]),
    (["4"], ["c4"]),
  ]

  # 3. interleave_human_prose_into_dir with split_couplets + band_width + opening_weight
  d = tmp_path / "kumara"
  d.mkdir()
  (d / "01.md").write_text(
    "---\ntitle: 01\n---\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "अस्त्युत्तरस्यां दिशि देवतात्मा हिमालयो नाम नगाधिराजः ॥ १ ॥\n</details>\n</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>मूलम्</summary>\n\n"
    "पूर्वापरौ तोयनिधी वगाह्य स्थितः पृथिव्या इव मानदण्डः ॥ २ ॥\n</details>\n</details>\n",
    encoding="utf-8",
  )
  payload = {
    "path": "in.lit.test~en-griffith",
    "passages": [
      {"loc": "1.1", "kind": "verse", "text": pas.prose.replace("[^g_n1]", "")},
    ],
  }
  st_dir = indike.interleave_human_prose_into_dir(
    "in.lit.test~en-griffith",
    d,
    summary_title="Griffith",
    band_width=1,
    opening_weight=0.6,
    split_couplets=True,
    payload=payload,
  )
  assert st_dir["files_updated"] == 1 and st_dir["inserted_slots"] == 2
  out_txt = (d / "01.md").read_text(encoding="utf-8")
  assert "In the north stands Himalaya" in out_txt and "measuring rod of earth" in out_txt


def test_strip_superscript_digits_and_split_resets_commentary_grouping():
  # 1. Superscript footnote numerals in IAST never produce stray Vedic combining digits (U+A8E0..U+A8F1)
  raw_iast = "nyāya¹vivaraṇa²prastḥāna³ / / iti śrīḥ⁴ /"
  deva = indike.transliterate_indike_sa_to_devanagari(raw_iast)
  assert "न्यायविवरण" in deva
  assert "॥" in deva and "।" in deva
  assert not any("\uA8E0" <= ch <= "\uA8F1" for ch in deva)
  assert indike.strip_superscript_digits("a¹b²\uA8E3c") == "abc"

  # 2. Merged sarga/chapter buckets with `_2` suffix or sharp verse-number resets split cleanly
  payload = {
    "passages": [
      {"loc": "2.1", "kind": "prose", "text": "sarga3 v1"},
      {"loc": "2.30", "kind": "prose", "text": "sarga3 v30"},
      {"loc": "2.1_2", "kind": "prose", "text": "sarga4 v1"},
      {"loc": "2.40_2", "kind": "prose", "text": "sarga4 v40"},
      {"loc": "2.1_2", "kind": "prose", "text": "sarga5 v1 after reset"},
      {"loc": "3.1", "kind": "prose", "text": "sarga6 v1"},
    ]
  }
  default_groups = indike.group_indike_commentary_chapters(payload, chapter_depth=1, split_resets=False)
  assert len(default_groups) == 2

  split_groups = indike.group_indike_commentary_chapters(payload, chapter_depth=1, split_resets=True)
  assert len(split_groups) == 4
  assert [len(items) for _, items in split_groups] == [2, 2, 1, 1]
  assert split_groups[2][1][0][1] == "sarga5 v1 after reset"


def test_fix_avagraha_quotes_in_devanagari_and_transliteration():
  # IAST single-quoted citations become curly quotes while true avagrahas stay ऽ
  iast = (
    "jñeyam | 'ānanda-' iti pāṭhe 'iko'ci vibhaktau' iti, 'ānandamayo'bhyāsāt' | "
    "kṛte'pi maṅgale 'namaḥsvasti-' ityādinā |"
  )
  deva = indike.transliterate_indike_sa_to_devanagari(iast)
  assert "‘आनन्द-’ इति पाठे" in deva
  assert "‘इकोऽचि विभक्तौ’ इति" in deva
  assert "‘आनन्दमयोऽभ्यासात्’" in deva
  assert "कृतेऽपि मङ्गले" in deva
  assert "‘नमःस्वस्ति-’ इत्यादिना" in deva
  assert "ऽआनन्द" not in deva

  # Spaced real avagrahas (both outside and inside quotes), double quotes, mixed curly/avagraha, and unpaired typos
  sample = (
    "भुकुट्यादयो ऽन्ये अनुभावाः । तदुक्तं—ऽषड्विषमे ऽष्टौ समे कलाःऽ इति । "
    "ऽऽअग्निमीऌए पुरोहितम्ऽऽ इति । ‘ऊर्यादिच्विडाचश्चऽ इति । "
    "ऽजिदृक्षि-ऽइत्यादिना इनिः । यथा नैषधेऽआदावेव निपीय-ऽ इति । "
    "ऽइभ्य आढ्यो धनी इत्यमरः । वयसि प्रथमेऽ इति ङीप् ।"
  )
  fixed = indike.fix_avagraha_quotes_in_devanagari(sample)
  assert "भुकुट्यादयो ऽन्ये अनुभावाः" in fixed
  assert "—‘षड्विषमे ऽष्टौ समे कलाः’ इति" in fixed
  assert "“अग्निमीऌए पुरोहितम्” इति" in fixed
  assert "‘ऊर्यादिच्विडाचश्च’ इति" in fixed
  assert "‘जिदृक्षि-’ इत्यादिना" in fixed
  assert "यथा नैषधे ‘आदावेव निपीय-’ इति" in fixed
  assert "‘इभ्य आढ्यो धनी इत्यमरः" in fixed
  assert "वयसि प्रथमे’ इति" in fixed
  # Regression: leading newline before first paragraph must not skip fixing
  assert indike.fix_avagraha_quotes_in_devanagari("\nऽआनन्द-ऽ इति पाठे") == "\n‘आनन्द-’ इति पाठे"
  # Regression: sandhi-merged closing quote before इति (चेऽति) followed closely by another quote
  assert (
    indike.fix_avagraha_quotes_in_devanagari("ऽस्मोत्तरे लङ् चेऽति लङ् । यद्वा ऽमाऽस्मत्प्रकाशीभवेऽति पाठः ।")
    == "‘स्मोत्तरे लङ् चे’ति लङ् । यद्वा ‘माऽस्मत्प्रकाशीभवे’ति पाठः ।"
  )


def test_align_sanskrit_commentary_zero_drop():
  mulas = [
    "अथातो दर्शपूर्णमासौ व्याख्यास्यामः",
    "प्रातर् अग्निहोत्रं हुत्वान्यम् आहवनीयं प्रणयति",
    "न गतश्रियो ऽन्यम् अग्निं प्रणयति",
  ]
  entries = [
    ("1.1", "athāto darśapūrṇamāsau vyākhyāsyāmaḥ iti prathamasūtram"),
    ("1.1.2", "evam bhāṣyakāraḥ sphuṭam avocat"),  # unanchored continuation para
    ("1.3", "na gataśriyo 'nyam agniṃ praṇayati iti pratiṣedhaḥ"),
  ]
  bodies, st = indike.align_sanskrit_commentary_zero_drop(mulas, entries, use_exact_ids=False)
  assert st["source_entries"] == 3
  assert "प्रथमसूत्रम्" in bodies[0]
  # Continuation paragraph stays attached to block 0 (zero drops)
  assert "भाष्यकारः" in bodies[0]
  assert bodies[1] == ""
  assert "प्रतिषेधः" in bodies[2]


def test_align_prose_translation_zero_drop():
  mulas = [
    "श्रुत्वैतान् ऋषयो धर्मान् स्नातकस्य यथोदितान्",
    "प्रजापतिर् इदं शास्त्रं चकार तपसा पुरा",
    "अग्निहोत्रं जुहुयात् स्वर्गकामः",
  ]
  entries = [
    ("p1", ["Having heard these duties of a Snataka from the Rishis."]),
    ("p2", ["Prajapati created this Sastra through austerities of old."]),
    ("p3", ["He who desires heaven should offer the Agnihotra sacrifice."]),
  ]
  bodies, st = indike.align_prose_translation_zero_drop(mulas, entries, use_exact_ids=False)
  assert st["source_entries"] == 3
  assert "Snataka" in bodies[0]
  assert "Prajapati" in bodies[1]
  assert "Agnihotra" in bodies[2]


def test_iast_to_devanagari_preserving_markup():
  assert indike.iast_to_devanagari_preserving_markup("") == ""

  # Preserves superscripts, boundary quotes, internal avagrahas, Markdown links, URLs, code, footnotes, and inline English
  src = (
    "'ānanda-' iti so'ham nyāya¹vivaraṇa² "
    "[Gita 2.11](https://indike.org/pramana/gita) `karma` [[P12]] "
    "See footnote{Cf. [Verse 2](https://example.org/a/b) and {nested} note.} "
    "(Chapter 13, see p. 42) //\n"
    "1. karma yoga\n"
    "2. bhakti yoga\n\n"
    "pāda 1  \n"
    "pāda iti."
  )
  out = indike.iast_to_devanagari_preserving_markup(src, footnote_prefix="g1")
  assert "'आनन्द-' इति सोऽहम् न्याय¹विवरण²" in out
  assert "[Gita 2.11](https://indike.org/pramana/gita)" in out
  assert "`karma`" in out
  assert "[[P12]]" in out
  assert "(Chapter 13, see p. 42) ॥" in out
  assert "1. कर्म योग" in out
  assert "2. भक्ति योग" in out
  assert "पाद १  \nपाद इति।" in out
  assert "[^g1_1]: Cf. [Verse 2](https://example.org/a/b) and {nested} note." in out
  assert "See[^g1_1]" in out

  # Hard breaks preserved while fake single newlines collapse
  prose = "dharmakṣetre kurukṣetre\nsamavetā yuyutsavaḥ ..\npāda 1  \npādaḥ."
  out_p = indike.iast_to_devanagari_preserving_markup(prose)
  assert "धर्मक्षेत्रे कुरुक्षेत्रे समवेता युयुत्सवः ॥" in out_p
  assert "पाद १  \nपादः।" in out_p

  # IAST link label transliterated while URL preserved, and inline English outside parens preserved
  mixed = "Compare [bhagavadgītā](https://indike.org/gita/1) with śrībhāṣyam [^n9]\n\n[^n9]: Old edition."
  out_m = indike.iast_to_devanagari_preserving_markup(mixed)
  assert "Compare [भगवद्गीता](https://indike.org/gita/1) with श्रीभाष्यम् [^n9]" in out_m
  assert "[^n9]: Old edition." in out_m


def test_detect_chapter_verse_offset():
  target_35_v1 = "अर्जुन उवाच । प्रकृतिं पुरुषं चैव क्षेत्रं क्षेत्रज्ञमेव च । एतद्वेदितुमिच्छामि ज्ञानं ज्ञेयं च केशव ॥ १ ॥"
  target_34_v1 = "श्रीभगवानुवाच । इदं शरीरं कौन्तेय क्षेत्रमित्यभिधीयते ॥"

  # 1. Sanskrit 34-verse Ch 13 payload -> +1 offset
  sa_34 = {
    "passages": [
      {"loc": "13.1", "kind": "verse", "text": "śrībhagavān uvāca | idaṃ śarīraṃ kaunteya kṣetram ity abhidhīyate"},
      {"loc": "13.34", "kind": "verse", "text": "kṣetrakṣetrajñayor evam antaram"},
    ]
  }
  assert indike.detect_chapter_verse_offset(sa_34, target_35_v1, chapter=13) == 1

  # 2. Sanskrit 35-verse Ch 13 payload -> 0 offset
  sa_35 = {
    "passages": [
      {"loc": "13.1", "kind": "verse", "text": "arjuna uvāca | prakṛtiṃ puruṣaṃ caiva kṣetraṃ kṣetrajñam eva ca"},
      {"loc": "13.2", "kind": "verse", "text": "idaṃ śarīraṃ kaunteya"},
    ]
  }
  assert indike.detect_chapter_verse_offset(sa_35, target_35_v1, chapter=13) == 0

  # 3. English 34-verse Ch 13 multi-subpassage payload (colophon + avatārikā + verse) -> +1 offset
  en_34 = [
    {"loc": "13.1.p1", "text": "Here ends the Twelfth Discourse."},
    {"loc": "13.1.p2", "text": "Rāmānuja introduces the thirteenth discourse on prakṛti."},
    {"loc": "13.1.p17", "text": "The Blessed Lord said: This, the body, O Kaunteya, is called the Kshetra."},
  ]
  assert indike.detect_chapter_verse_offset(en_34, target_35_v1, chapter=13) == 1

  # 4. Reverse direction (35-verse source vs 34-verse target) -> -1 offset
  assert indike.detect_chapter_verse_offset(sa_35, target_34_v1, chapter=13) == -1

  # 5. Generalized sequence comparison on arbitrary chapter
  ch5_src = [
    ("5.1", "saṃnyāsaḥ karmayogaś ca niḥśreyasakarāv ubhau"),
    ("5.2", "saṃnyāsas tu mahābāho duḥkham āptum ayogataḥ"),
  ]
  ch5_target_plus1 = [
    "अर्जुन उवाच । संन्यासं कर्मणां कृष्ण पुनर्योगं च शंससि ॥ १ ॥",
    "श्रीभगवानुवाच । संन्यासः कर्मयोगश्च निःश्रेयसकरावुभौ ॥ २ ॥",
  ]
  assert indike.detect_chapter_verse_offset(ch5_src, ch5_target_plus1, chapter=5) == 1
  assert indike.detect_chapter_verse_offset(ch5_src, ch5_target_plus1[1:], chapter=5) == 0
  assert indike.detect_chapter_verse_offset(
    [("5.1", "arjuna uvāca | saṃnyāsaṃ karmaṇāṃ kṛṣṇa"), ("5.2", "saṃnyāsaḥ karmayogaś ca niḥśreyasakarāv ubhau")],
    ch5_target_plus1[1],
    chapter=5,
  ) == -1
  assert indike.detect_chapter_verse_offset([], target_35_v1, chapter=13) == 0










