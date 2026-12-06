import pytest

from doc_curation.hugo_site.catalog import (
  check_sheet, get_catalog_source_path, indike_library, vv_pdf_library)
from doc_curation.hugo_site.catalog.appscript_client import (
  _rows_to_delete_requests, clear_pending, delete_sheet_rows)


def test_grantha_absolute_paths_get_vv_pdfs_prefix():
  assert get_catalog_source_path(
    "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/book.pdf") == "vv-pdfs:AgamaH/book.pdf"
  assert get_catalog_source_path(
    "/home/vvasuki/Documents/books/granthasangrahaH/vedAH/x.pdf") == "vv-pdfs:vedAH/x.pdf"


def test_bare_relative_paths_get_vv_pdfs_prefix():
  assert get_catalog_source_path("AgamaH/book.pdf") == "vv-pdfs:AgamaH/book.pdf"


def test_already_prefixed_paths_are_idempotent():
  assert get_catalog_source_path("vv-pdfs:AgamaH/book.pdf") == "vv-pdfs:AgamaH/book.pdf"
  assert get_catalog_source_path("vv-pdfs:/AgamaH/book.pdf") == "vv-pdfs:AgamaH/book.pdf"
  assert get_catalog_source_path("ut-dharma:manava") == "ut-dharma:manava"
  assert get_catalog_source_path("muktabodha:M00001") == "muktabodha:M00001"
  assert get_catalog_source_path("indike:in.darsana.all.gita!bhaskara") == "indike:in.darsana.all.gita!bhaskara"
  assert get_catalog_source_path("indike:/in.darsana.all.gita!bhaskara") == "indike:in.darsana.all.gita!bhaskara"
  assert get_catalog_source_path("advaitasharada:bhamati") == "advaitasharada:bhamati"
  assert get_catalog_source_path("advaitasharada:/bhamati") == "advaitasharada:bhamati"


def test_advaita_sharada_urls_get_advaitasharada_prefix():
  assert get_catalog_source_path(
    "https://advaitasharada.sringeri.net/read/bhamati/1-1/"
  ) == "advaitasharada:bhamati"
  assert get_catalog_source_path(
    "https://advaitasharada.sringeri.net/split/brahmasutra-bhashya/1/BM/"
  ) == "advaitasharada:brahmasutra-bhashya/BM"
  assert get_catalog_source_path(
    "https://advaitasharada.sringeri.net/"
  ) == "https://advaitasharada.sringeri.net/"


def test_indike_pramana_urls_get_indike_prefix():
  assert get_catalog_source_path(
    "https://indike.org/pramana/in.lit.subhasita.satakatraya!ramacandra-budhendra"
  ) == "indike:in.lit.subhasita.satakatraya!ramacandra-budhendra"
  assert get_catalog_source_path(
    "https://indike.org/pramana/in.darsana.all.gita~en-telang/?format=md"
  ) == "indike:in.darsana.all.gita~en-telang"
  assert get_catalog_source_path(
    "https://indike.org/pramana/api/v1/nodes/in.darsana.vedanta.brahmasutra-works.brahmasutra!srikantha/content?format=json"
  ) == "indike:in.darsana.vedanta.brahmasutra-works.brahmasutra!srikantha"
  # Index root names no work: leave unchanged.
  assert get_catalog_source_path(
    "https://indike.org/pramana/"
  ) == "https://indike.org/pramana/"


def test_utexas_dharmasastra_urls_get_ut_dharma_prefix():
  assert get_catalog_source_path(
    "https://sites.utexas.edu/sanskrit/resources/dharmasastra/manava/") == "ut-dharma:manava"
  assert get_catalog_source_path(
    "https://sites.utexas.edu/sanskrit/resources/dharmasastra/mitak%E1%B9%A3ara/?x=1") == "ut-dharma:mitakṣara"
  # The library index page itself names no text: leave it alone.
  assert get_catalog_source_path(
    "https://sites.utexas.edu/sanskrit/resources/dharmasastra/") == "https://sites.utexas.edu/sanskrit/resources/dharmasastra/"


def test_muktabodha_urls_get_muktabodha_prefix():
  assert get_catalog_source_path(
    "https://muktabodha-digital-library.org/texts/DEV/M00001") == "muktabodha:M00001"
  assert get_catalog_source_path(
    "https://muktalib7.com/DL_CATALOG_ROOT/MUKTABODHA-LIBRARY-DEVANAGARI/M00002.html") == "muktabodha:M00002"


def test_unrelated_inputs_pass_through():
  assert get_catalog_source_path("") == ""
  assert get_catalog_source_path("   ") == ""
  assert get_catalog_source_path(
    "https://archive.org/details/some-item") == "https://archive.org/details/some-item"
  assert get_catalog_source_path("/tmp/x.pdf") == "/tmp/x.pdf"


def test_rows_to_delete_requests_merges_contiguous_and_runs_bottom_up():
  reqs = _rows_to_delete_requests(123, [2, 3, 4, 10, 4102, 4104, 4103])
  ranges = [r["deleteDimension"]["range"] for r in reqs]
  assert [(x["startIndex"], x["endIndex"]) for x in ranges] == [(4101, 4104), (9, 10), (1, 4)]
  assert all(x["sheetId"] == 123 and x["dimension"] == "ROWS" for x in ranges)


def test_rows_to_delete_requests_empty():
  assert _rows_to_delete_requests(123, []) == []


def test_delete_sheet_rows_refuses_header_and_supports_dry_run():
  with pytest.raises(ValueError):
    delete_sheet_rows([1, 5], dry_run=True)
  assert delete_sheet_rows([5, 5, 6], dry_run=True) == {
    "ok": True, "dry_run": True, "rows": [5, 6]}


def test_clear_pending_dry_run_whole_column(tmp_path):
  assert clear_pending(spreadsheet_id="sheet1", dry_run=True) == {
    "ok": True, "dry_run": True, "ranges": ["map!E2:E"]}
  tsv = tmp_path / "map.tsv"
  res = clear_pending(tsv_path=tsv, dry_run=True)
  assert res["ok"] is True and res["dry_run"] is True and res["cleared"] == 0


def test_catalog_submodules_import_and_helpers_work():
  assert vv_pdf_library.normalize("Atri-SaMhitA_1") == "atrisamhita1"
  assert vv_pdf_library.is_exempt("bhAShA/test.pdf")
  assert not vv_pdf_library.is_exempt("AgamaH/test.pdf")
  assert callable(check_sheet.main)
  assert callable(indike_library.main)


def test_indike_library_discover_and_diff(tmp_path):
  idx = tmp_path / "kAvyam" / "content" / "laxyam" / "padyam" / "jayadevaH" / "sarva-prastutiH" / "_index.md"
  idx.parent.mkdir(parents=True)
  idx.write_text(
    "Source: [Pramāṇa](https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka) and "
    "[EN](https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold).\n",
    encoding="utf-8",
  )
  # Child page citing the same work should NOT override the shorter parent root URL
  child = idx.parent / "sub" / "_index.md"
  child.parent.mkdir()
  child.write_text(
    "Also [Pramāṇa](https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka).\n",
    encoding="utf-8",
  )
  mappings = indike_library.discover_indike_mappings(tmp_path, rollups=())
  assert set(mappings) == {
    "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka",
    "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold",
  }
  url, site_path = mappings["indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"]
  assert url == "https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"
  assert site_path.endswith("/kAvyam/laxyam/padyam/jayadevaH/sarva-prastutiH/")

  new_rows = indike_library.build_new_indike_rows(
    mappings,
    existing_source_paths={"indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"},
    map_source="LLM-test",
  )
  assert len(new_rows) == 1
  assert new_rows[0]["source_path"] == "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold"
  assert new_rows[0]["map_source"] == "LLM-test"

  moved = indike_library.build_moved_indike_updates(
    mappings,
    sheet_rows=[
      {
        "source_path": "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka",
        "site_path": "https://vishvasa.github.io/old/location/",
        "__row": 42,
      },
      {
        "source_path": "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold",
        "site_path": mappings["indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold"][1],
        "__row": 43,
      },
    ],
  )
  assert list(moved.keys()) == ["indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"]
  assert moved["indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"] == (
    "https://vishvasa.github.io/old/location/",
    site_path,
  )


def test_update_site_paths_dry_run_and_header_guard():
  from doc_curation.hugo_site.catalog.appscript_client import update_site_paths

  fake_sheet = {
    "ok": True,
    "rows": [
      {"source_path": "indike:a.b", "site_path": "https://vishvasa.github.io/old/", "__row": 10},
      {"source_path": "indike:c.d", "site_path": "https://vishvasa.github.io/same/", "__row": 11},
    ],
  }
  res = update_site_paths(
    {
      "https://indike.org/pramana/a.b": "https://vishvasa.github.io/new/",
      "indike:c.d": "https://vishvasa.github.io/same/",
      "indike:missing.node": "https://vishvasa.github.io/x/",
    },
    sheet=fake_sheet,
    dry_run=True,
  )
  assert res["ok"] is True
  assert res["updated"] == 1
  assert res["missing"] == ["indike:missing.node"]
  assert res["data"] == [{"range": "map!C10", "values": [["https://vishvasa.github.io/new/"]]}]

  with pytest.raises(ValueError):
    update_site_paths(
      {"indike:hdr": "https://vishvasa.github.io/x/"},
      sheet={"ok": True, "rows": [{"source_path": "indike:hdr", "site_path": "old", "__row": 1}]},
      dry_run=True,
    )


def test_update_map_sources_coalesces_ranges_and_guards_header():
  from doc_curation.hugo_site.catalog.appscript_client import update_map_sources

  fake_sheet = {
    "ok": True,
    "rows": [
      {"source_path": "a", "map_source": "LLM-antigravity", "__row": 2},
      {"source_path": "b", "map_source": "LLM-agy", "__row": 3},
      {"source_path": "c", "map_source": "LLM-claude", "__row": 4},
      {"source_path": "d", "map_source": "LLM-zero-ocr", "__row": 5},
    ],
  }
  res = update_map_sources(
    {
      "LLM-antigravity": "LLM-gemini-4-neon",
      "LLM-agy": "LLM-gemini-4-neon",
      "LLM-zero-ocr": "LLM-gemini-4-hydrogen",
    },
    sheet=fake_sheet,
    dry_run=True,
  )
  assert res["ok"] is True
  assert res["updated"] == 3
  assert res["ranges"] == 2
  assert res["data"] == [
    {"range": "map!D2:D3", "values": [["LLM-gemini-4-neon"], ["LLM-gemini-4-neon"]]},
    {"range": "map!D5:D5", "values": [["LLM-gemini-4-hydrogen"]]},
  ]

  with pytest.raises(ValueError):
    update_map_sources(
      {"LLM-agy": "LLM-gemini-4-neon"},
      sheet={"ok": True, "rows": [{"source_path": "h", "map_source": "LLM-agy", "__row": 1}]},
      dry_run=True,
    )


def test_indike_library_direct_sheets_and_timeout_fallback(tmp_path, monkeypatch):
  from doc_curation.hugo_site.catalog import appscript_client, indike_library, tsv_store

  repo_idx = tmp_path / "notes" / "content" / "maratha" / "_index.md"
  repo_idx.parent.mkdir(parents=True)
  repo_idx.write_text(
    '+++\ntitle = "+Peshwa Daftar"\n+++\nhttps://indike.org/pramana/in.darkages.maratha.daftar.peshwa-daftar\n',
    encoding="utf-8",
  )
  tsv_file = tmp_path / "map.tsv"

  # 1. Default sync writes directly to local map.tsv
  res = indike_library.sync_indike_to_sheet(tmp_path, tsv_path=tsv_file, dry_run=False)
  assert res["backend"] == "map.tsv"
  assert res["new_rows"] == 1
  data = tsv_store.read_tsv(tsv_file)
  assert len(data["rows"]) == 1
  assert data["rows"][0]["source_path"] == "indike:in.darkages.maratha.daftar.peshwa-daftar"

  # 2. Idempotent re-run sees 0 new rows
  res2 = indike_library.sync_indike_to_sheet(tmp_path, tsv_path=tsv_file, dry_run=False)
  assert res2["new_rows"] == 0

  # 3. Timeout on explicit legacy Apps Script URL falls back cleanly to local map.tsv
  monkeypatch.setattr(appscript_client, "get_sheet", lambda *a, **kw: (_ for _ in ()).throw(TimeoutError("timed out")))
  res3 = indike_library.sync_indike_to_sheet(tmp_path, url="https://example.invalid/exec", tsv_path=tsv_file, dry_run=True)
  assert res3["backend"] == "map.tsv"
  assert res3["already_in_sheet"] == 1


def test_tsv_store_concurrent_writes_and_crud(tmp_path):
  from concurrent.futures import ThreadPoolExecutor
  from doc_curation.hugo_site.catalog import tsv_store

  tsv_file = tmp_path / "map.tsv"

  def _worker(wid: int):
    rows = [
      {
        "source_path": f"indike:in.test.w{wid}.item{i}",
        "archive_urls": f"https://archive.org/details/a{wid}_{i}\nhttps://archive.org/details/b{wid}_{i}",
        "site_path": f"https://vishvasa.github.io/test/w{wid}/i{i}/",
        "map_source": "LLM-old",
      }
      for i in range(10)
    ]
    return tsv_store.append_rows(rows, tsv_path=tsv_file)

  with ThreadPoolExecutor(max_workers=8) as pool:
    results = list(pool.map(_worker, range(8)))
  assert all(r["ok"] and r["added"] == 10 for r in results)

  # All 80 rows preserved with zero lost updates, sorted, strictly 1 physical line each
  raw_lines = tsv_file.read_text(encoding="utf-8").splitlines()
  assert len(raw_lines) == 81
  assert all(len(ln.split("\t")) == 5 for ln in raw_lines)
  sheet = tsv_store.read_tsv(tsv_file)
  assert len(sheet["rows"]) == 80
  assert " " in sheet["rows"][0]["archive_urls"] and "\n" not in sheet["rows"][0]["archive_urls"]

  # Update site_path, map_source, clear pending, delete
  u = tsv_store.update_site_paths({"indike:in.test.w0.item0": "https://vishvasa.github.io/moved/"}, tsv_path=tsv_file)
  assert u["updated"] == 1
  m = tsv_store.update_map_sources({"LLM-old": "LLM-gemini-4-neon"}, tsv_path=tsv_file)
  assert m["updated"] == 80
  c = tsv_store.clear_pending(tsv_path=tsv_file)
  assert c["cleared"] == 80
  d = tsv_store.delete_rows_by_source_path(["indike:in.test.w0.item0"], tsv_path=tsv_file)
  assert d["deleted"] == 1
  assert len(tsv_store.read_tsv(tsv_file)["rows"]) == 79


