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


def test_discover_org_sitemaps_sanskrit_coders(tmp_path: Path):
  (tmp_path / "sanskrit-coders.github.io").mkdir()
  (tmp_path / "llm-eval").mkdir()
  (tmp_path / "llm-eval" / "config.toml").write_text("", encoding="utf-8")
  (tmp_path / "doc_curation").mkdir()  # Python package, not a Hugo site

  urls = search_console.discover_org_sitemaps("sanskrit-coders", root_dir=str(tmp_path), verify_http=False)
  assert urls == [
    "https://sanskrit-coders.github.io/sitemap.xml",
    "https://sanskrit-coders.github.io/llm-eval/sitemap.xml",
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


def test_ensure_sitemaps_handles_unverified_403():
  class FakeReq:
    def __init__(self, payload=None, err=None):
      self._payload = payload
      self._err = err

    def execute(self):
      if self._err:
        raise self._err
      return self._payload

  class FakeSites:
    def list(self):
      return FakeReq({"siteEntry": [{"siteUrl": "https://sanskrit-coders.github.io/", "permissionLevel": "siteUnverifiedUser"}]})

  class FakeSitemaps:
    def list(self, siteUrl):
      raise AssertionError("should not list unverified site")

  class FakeSvc:
    def sites(self):
      return FakeSites()

    def sitemaps(self):
      return FakeSitemaps()

  res = search_console.ensure_sitemaps(
    ["https://sanskrit-coders.github.io/sitemap.xml", "https://sanskrit-coders.github.io/llm-eval/sitemap.xml"],
    svc=FakeSvc(),
  )
  assert res["submitted"] == []
  assert res["unverified"] == [
    "https://sanskrit-coders.github.io/sitemap.xml",
    "https://sanskrit-coders.github.io/llm-eval/sitemap.xml",
  ]


def test_parse_sitemap_urls_and_submit_indexnow(monkeypatch):
  xml = b"""<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://sanskrit-coders.github.io/llm-eval/</loc></url>
  <url><loc>https://sanskrit-coders.github.io/llm-eval/ocr/comparison/</loc></url>
</urlset>"""
  assert search_console.parse_sitemap_urls(xml) == [
    "https://sanskrit-coders.github.io/llm-eval/",
    "https://sanskrit-coders.github.io/llm-eval/ocr/comparison/",
  ]

  seen = []

  class FakeResp:
    def __init__(self, body: bytes, status: int = 200):
      self._body = body
      self.status = status

    def read(self):
      return self._body

    def __enter__(self):
      return self

    def __exit__(self, *args):
      return False

  def fake_urlopen(req, timeout=15):
    if isinstance(req, str):
      return FakeResp(xml)
    seen.append((req.full_url, req.data.decode("utf-8")))
    return FakeResp(b"", status=202)

  monkeypatch.setattr(search_console.urllib.request, "urlopen", fake_urlopen)
  out = search_console.submit_indexnow(
    ["https://sanskrit-coders.github.io/llm-eval/sitemap.xml"],
    key="deadbeef1234",
  )
  assert out == [{
    "host": "sanskrit-coders.github.io",
    "count": 2,
    "total_host_urls": 2,
    "keyLocation": "https://sanskrit-coders.github.io/deadbeef1234.txt",
    "status": 202,
  }]
  assert seen[0][0] == search_console.INDEXNOW_ENDPOINT
  assert '"key": "deadbeef1234"' in seen[0][1]

  # Chunking when URLs exceed batch_size
  seen.clear()
  xml3 = b"""<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://sanskrit-coders.github.io/a</loc></url>
  <url><loc>https://sanskrit-coders.github.io/b</loc></url>
  <url><loc>https://sanskrit-coders.github.io/c</loc></url>
</urlset>"""
  monkeypatch.setattr(
    search_console.urllib.request,
    "urlopen",
    lambda req, timeout=15: FakeResp(xml3) if isinstance(req, str) else (seen.append(req.data.decode("utf-8")) or FakeResp(b"", status=202)),
  )
  out_chunked = search_console.submit_indexnow(["https://sanskrit-coders.github.io/sitemap.xml"], key="k1", batch_size=2)
  assert [r["count"] for r in out_chunked] == [2, 1]
  assert len(seen) == 2


def test_account_routing_and_verify_flow():
  assert search_console.account_for_sitemap("https://hindutva.github.io/sitemap.xml") == "kashcidv"
  assert search_console.account_for_sitemap("https://become-hindu.github.io/sitemap.xml") == "kashcidv"
  assert search_console.account_for_sitemap("https://sanskrit-coders.github.io/llm-eval/sitemap.xml") == "main"

  verified_sites = []
  added_sites = []
  submitted = []

  class FakeReq:
    def __init__(self, payload=None):
      self._payload = payload or {}

    def execute(self):
      return self._payload

  class FakeSites:
    def list(self):
      return FakeReq({"siteEntry": []})

    def add(self, siteUrl):
      added_sites.append(siteUrl)
      return FakeReq({})

  class FakeSitemaps:
    def list(self, siteUrl):
      return FakeReq({"sitemap": []})

    def submit(self, siteUrl, feedpath):
      submitted.append((siteUrl, feedpath))
      return FakeReq({})

  class FakeScSvc:
    def sites(self):
      return FakeSites()

    def sitemaps(self):
      return FakeSitemaps()

  class FakeWebResource:
    def insert(self, verificationMethod, body):
      verified_sites.append((verificationMethod, body["site"]["identifier"]))
      return FakeReq({"id": body["site"]["identifier"]})

  class FakeVerifSvc:
    def webResource(self):
      return FakeWebResource()

  res = search_console.ensure_sitemaps(
    ["https://sanskrit-coders.github.io/sitemap.xml", "https://sanskrit-coders.github.io/llm-eval/sitemap.xml"],
    svc=FakeScSvc(),
    verif_svc=FakeVerifSvc(),
    verify=True,
  )
  assert verified_sites == [("FILE", "https://sanskrit-coders.github.io/")]
  assert added_sites == ["https://sanskrit-coders.github.io/"]
  assert res["verified"] == ["https://sanskrit-coders.github.io/"]
  assert len(res["submitted"]) == 2
