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
