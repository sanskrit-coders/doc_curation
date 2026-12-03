from pathlib import Path

from doc_curation.hugo_site import search_console


def test_discover_vishvasa_sitemaps_without_network(tmp_path: Path):
  for name in ("vishvAsa.github.io", "vedAH_yajuH", "dyumatsyAH", "image-pub", "agnirahas.bitbucket.org"):
    (tmp_path / name).mkdir()

  urls = search_console.discover_vishvasa_sitemaps(vishvasa_root=str(tmp_path), verify_http=False)
  assert urls == [
    "https://vishvasa.github.io/sitemap.xml",
    "https://vishvasa.github.io/book-pub/sitemap.xml",
    "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml",
  ]


def test_ensure_vishvasa_sitemaps_submits_only_missing(monkeypatch):
  sitemaps = [
    "https://vishvasa.github.io/sitemap.xml",
    "https://vishvasa.github.io/book-pub/sitemap.xml",
    "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml",
  ]
  monkeypatch.setattr(search_console, "discover_vishvasa_sitemaps", lambda **_: sitemaps)

  submitted_calls = []

  class FakeReq:
    def __init__(self, payload):
      self._payload = payload

    def execute(self):
      return self._payload

  class FakeSites:
    def list(self):
      return FakeReq({"siteEntry": [{"siteUrl": "https://vishvasa.github.io/"}]})

  class FakeSitemaps:
    def list(self, siteUrl):
      return FakeReq({"sitemap": [{"path": "https://vishvasa.github.io/sitemap.xml"}]})

    def submit(self, siteUrl, feedpath):
      submitted_calls.append((siteUrl, feedpath))
      return FakeReq({})

  class FakeSvc:
    def sites(self):
      return FakeSites()

    def sitemaps(self):
      return FakeSitemaps()

  res = search_console.ensure_vishvasa_sitemaps(svc=FakeSvc())
  assert res["already_present"] == ["https://vishvasa.github.io/sitemap.xml"]
  assert res["submitted"] == [
    "https://vishvasa.github.io/book-pub/sitemap.xml",
    "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml",
  ]
  assert res["unregistered"] == []
  assert submitted_calls == [
    ("https://vishvasa.github.io/", "https://vishvasa.github.io/book-pub/sitemap.xml"),
    ("https://vishvasa.github.io/", "https://vishvasa.github.io/vedAH_yajuH/sitemap.xml"),
  ]
