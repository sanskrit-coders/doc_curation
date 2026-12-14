import doc_curation.hugo_site.audit as audit
from doc_curation.hugo_site.audit import (
  audit_catalog_site_paths,
  audit_catalog_sync,
  audit_duplicate_pramana_urls,
  audit_hugo_collisions,
  audit_markdown_tree,
  find_vishvasa_duplicates,
  find_vishvasa_duplicates_batch,
  find_vishvasa_content_duplicates,
  find_vishvasa_content_duplicates_batch,
)


def test_audit_hugo_collisions_and_markdown_tree(tmp_path):
  (tmp_path / "_index.md").write_text('+++\ntitle = "+Root"\n+++\n', encoding="utf-8")
  # Good section
  good = tmp_path / "sec"
  good.mkdir()
  (good / "_index.md").write_text('+++\ntitle = "+Sec"\n+++\n', encoding="utf-8")
  (good / "01.md").write_text(
    '+++\ntitle = "01"\n+++\n\n<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\nनमः\n</details>\n',
    encoding="utf-8",
  )
  assert audit_markdown_tree([tmp_path]).ok

  # Introduce Hugo collision (sub/ + sub.md), missing _index.md, unbalanced <details>
  sub = good / "sub"
  sub.mkdir()
  (sub / "a.md").write_text('+++\ntitle = "A"\n+++\n\n<details><summary>X</summary>\n', encoding="utf-8")
  (good / "sub.md").write_text('+++\ntitle = "Sub"\n+++\n', encoding="utf-8")

  report = audit_markdown_tree([tmp_path])
  assert not report.ok
  assert audit_hugo_collisions([tmp_path]) == [(sub, good / "sub.md")]
  assert sub in report.missing_index
  assert any(f == sub / "a.md" for f, _, _ in report.unbalanced_details)


def test_audit_duplicate_pramana_urls(tmp_path):
  r1 = tmp_path / "vedAH" / "content" / "a" / "_index.md"
  r2 = tmp_path / "vedAH_yajuH" / "content" / "b" / "_index.md"
  child = tmp_path / "vedAH_yajuH" / "content" / "b" / "sub" / "_index.md"
  for p in (r1, r2, child):
    p.parent.mkdir(parents=True, exist_ok=True)
  r1.write_text("https://indike.org/pramana/in.vedanga.kalpa.test\n", encoding="utf-8")
  r2.write_text("https://indike.org/pramana/in.vedanga.kalpa.test\n", encoding="utf-8")
  child.write_text("https://indike.org/pramana/in.vedanga.kalpa.test\n", encoding="utf-8")

  dups = audit_duplicate_pramana_urls(tmp_path)
  assert list(dups.keys()) == ["in.vedanga.kalpa.test"]
  # Parent-child re-citation under vedAH_yajuH/content/b is collapsed to the ancestor
  assert dups["in.vedanga.kalpa.test"] == [r1, r2]


def test_audit_catalog_sync(tmp_path):
  idx1 = tmp_path / "vedAH" / "content" / "a" / "_index.md"
  idx2 = tmp_path / "vedAH" / "content" / "b" / "_index.md"
  for p in (idx1, idx2):
    p.parent.mkdir(parents=True, exist_ok=True)
  idx1.write_text("https://indike.org/pramana/in.test.moved\n", encoding="utf-8")
  idx2.write_text("https://indike.org/pramana/in.test.new\n", encoding="utf-8")

  tsv = tmp_path / "map.tsv"
  tsv.write_text(
    "source_path\tarchive_urls\tsite_path\tmap_source\tPending\n"
    "indike:in.test.moved\thttps://indike.org/pramana/in.test.moved\thttps://vishvasa.github.io/vedAH/old/\tLLM-gemini-4-neon\t\n",
    encoding="utf-8",
  )
  new_rows, moved = audit_catalog_sync(tmp_path, tsv_path=tsv)
  assert [r["source_path"] for r in new_rows] == ["indike:in.test.new"]
  assert list(moved.keys()) == ["indike:in.test.moved"]
  assert moved["indike:in.test.moved"][1].endswith("/vedAH/a/")


def test_audit_catalog_site_paths(tmp_path):
  (tmp_path / "vedAH" / "content" / "good").mkdir(parents=True)
  (tmp_path / "vedAH" / "content" / "good" / "_index.md").write_text("+++\ntitle = \"G\"\n+++\n", encoding="utf-8")
  (tmp_path / "vedAH" / "content" / "single.md").write_text("+++\ntitle = \"S\"\n+++\n", encoding="utf-8")

  tsv = tmp_path / "map.tsv"
  tsv.write_text(
    "source_path\tarchive_urls\tsite_path\tmap_source\tPending\n"
    # Valid single-folder multi-volume book (should NOT be flagged as cross-dir collision)
    "vv-pdfs:series/book/1.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n"
    "vv-pdfs:series/book/2.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n"
    "vv-pdfs:series/book/3.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n"
    "vv-pdfs:series/book/4.pdf\t\thttps://vishvasa.github.io/vedAH/single/\tLLM-gemini-4-neon\t\n"
    # Cross-directory collision cluster (>=4 vv-pdfs across >=2 folders -> SHOULD be flagged)
    "vv-pdfs:dirA/a.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n"
    "vv-pdfs:dirB/b.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n"
    "vv-pdfs:dirC/c.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n"
    "vv-pdfs:dirD/d.pdf\t\thttps://vishvasa.github.io/vedAH/good/\tLLM-claude\t\n"
    # Multi-URL cell
    "vv-pdfs:multi.pdf\t\thttps://vishvasa.github.io/vedAH/good/ https://vishvasa.github.io/vedAH/single/\tLLM-claude\t\n"
    # Dead URL
    "vv-pdfs:dead.pdf\t\thttps://vishvasa.github.io/vedAH/missing/\tLLM-claude\t\n"
    # Static book-pub URL (not dead)
    "vv-pdfs:static.pdf\t\thttps://vishvasa.github.io/book-pub/foo/\tLLM-claude\t\n",
    encoding="utf-8",
  )

  multi, dead, collisions = audit_catalog_site_paths(tmp_path, tsv_path=tsv, collision_threshold=4)
  assert [sp for sp, _ in multi] == ["vv-pdfs:multi.pdf"]
  assert [sp for sp, _ in dead] == ["vv-pdfs:dead.pdf"]
  assert list(collisions.keys()) == ["https://vishvasa.github.io/vedAH/good/"]
  assert len(collisions["https://vishvasa.github.io/vedAH/good/"]) == 4


def test_audit_main_reports_all_moved_rows(tmp_path, monkeypatch, capsys):
  # Regression: main() used to cap each report section at 20 lines, silently
  # hiding drift rows beyond the first 20 in automation output.
  moved = {
    f"indike:in.test.{i}": (f"https://vishvasa.github.io/old/{i}/", f"https://vishvasa.github.io/new/{i}/")
    for i in range(25)
  }
  monkeypatch.setattr(audit, "audit_catalog_sync", lambda *a, **k: ([], moved))
  monkeypatch.setattr(audit, "audit_duplicate_pramana_urls", lambda *a, **k: {})

  assert audit.main(["--pramana-dups", "--check-catalog", "--vishvasa-dir", str(tmp_path)]) == 1
  out = capsys.readouterr().out
  assert "catalog_moved=25" in out
  assert out.count("CATALOG MOVED") == 25
  assert "indike:in.test.24" in out


def test_find_vishvasa_duplicates_cross_repo_and_variants(tmp_path):
  p1 = tmp_path / "rAmAnujIyam" / "content" / "tattvam" / "kRShNa" / "chapetika.md"
  p2 = tmp_path / "AgamaH_vaiShNavaH" / "content" / "vaikhAnasaH" / "venkaTesha-tApiny_upaniShat" / "01_pUrvA.md"
  p3 = tmp_path / "rAmAnujIyam" / "content" / "tattvam" / "kRShNa" / "vAvadUka-kutUhalam" / "_index.md"
  for p in (p1, p2, p3):
    p.parent.mkdir(parents=True, exist_ok=True)
  p1.write_text('+++\ntitle = "परमुख-चपेटिका"\n+++\n', encoding="utf-8")
  p2.write_text('+++\ntitle = "०१ पूर्वा"\n+++\n', encoding="utf-8")
  p3.write_text('+++\ntitle = "+वावदूक-कुतूहलम्"\n+++\n', encoding="utf-8")

  res = find_vishvasa_duplicates_batch(
    ["paramukha chapetika", "venkatesha tapini", "vavaduka kautuhalam"],
    tmp_path,
  )
  assert res[0] and res[0][0][0].endswith("chapetika.md")
  assert res[1] and "venkaTesha-tApiny_upaniShat" in res[1][0][0]
  assert res[2] and "vAvadUka-kutUhalam" in res[2][0][0]
  assert find_vishvasa_duplicates("vavaduka kautuhalam", tmp_path) == res[2]


def test_find_vishvasa_content_duplicates_cross_script(tmp_path):
  f = tmp_path / "AgamaH_vaiShNavaH" / "content" / "vaikhAnasaH" / "stotra-ratnAvalI.md"
  f.parent.mkdir(parents=True, exist_ok=True)
  f.write_text(
    '+++\ntitle = "स्तोत्ररत्नावळिः"\n+++\n\n'
    "श्री विखनस स्तोत्ररत्नावळिः दीवि श्रीनिवास दीक्षितुलु सॆल् 9949477633 ज्ञानानन्दमयं देवं निर्मल स्पटिकाकृतिम्।\n",
    encoding="utf-8",
  )
  tel_q = "శ్రీ విఖనస స్తోత్రరత్నావళిః దీవి శ్రీనివాస దీక్షితులు సెల్ 9949477633 జ్ఞానానందమయం"
  # Mixed Telugu/Sanskrit + Tamil check
  tam_q = "ஸ்தோத்ரரத்னாவளி ஸ்ரீநிவாஸ 9949477633 ஜ்ஞாநாநந்தமயம்"
  res = find_vishvasa_content_duplicates_batch([tel_q, tam_q], tmp_path, repos=["AgamaH_vaiShNavaH"])
  assert res[0] and res[0][0][0].endswith("stotra-ratnAvalI.md")
  assert res[1] and res[1][0][0].endswith("stotra-ratnAvalI.md")
  assert find_vishvasa_content_duplicates(tel_q, tmp_path, repos=["AgamaH_vaiShNavaH"]) == res[0]
