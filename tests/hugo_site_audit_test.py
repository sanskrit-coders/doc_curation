from doc_curation.hugo_site.audit import (
  audit_duplicate_pramana_urls,
  audit_hugo_collisions,
  audit_markdown_tree,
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
