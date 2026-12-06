from pathlib import Path

from doc_curation.hugo_site import repo_ops, search_console


def test_rewrite_url_prefixes(tmp_path: Path):
  a = tmp_path / "a.md"
  b = tmp_path / "sub" / "b.md"
  b.parent.mkdir()
  a.write_text('{{< js_include url="/epigraphy_corpora/ec/01.md" >}}\n', encoding="utf-8")
  b.write_text("no change here\n", encoding="utf-8")

  count = repo_ops.rewrite_url_prefixes(
    [tmp_path],
    [("/epigraphy_corpora/ec/", "/epigraphy_karNATa/corpora/ec/")],
  )
  assert count == 1
  assert "/epigraphy_karNATa/corpora/ec/01.md" in a.read_text(encoding="utf-8")
  assert b.read_text(encoding="utf-8") == "no change here\n"


def test_enable_hugo_minify(tmp_path: Path):
  (tmp_path / "config.toml").write_text(
    '[outputs]\n  section = ["HTML", "RSS", "JSON"]\n',
    encoding="utf-8",
  )
  wf = tmp_path / ".github" / "workflows" / "build.yml"
  wf.parent.mkdir(parents=True)
  wf.write_text("      - run: |\n        hugo\n", encoding="utf-8")

  changed = repo_ops.enable_hugo_minify(tmp_path)
  assert len(changed) == 2
  assert 'section = ["HTML"]' in (tmp_path / "config.toml").read_text(encoding="utf-8")
  assert "hugo --minify" in wf.read_text(encoding="utf-8")


def test_update_sibling_sidebars_skips_excluded_and_conversations(tmp_path: Path):
  for repo in ("purANam", "epigraphy"):
    sb_dir = tmp_path / repo / "data" / "sidebars"
    sb_dir.mkdir(parents=True)
    (sb_dir / "home_sidebar.yml").write_text("url: ../epigraphy/\nurl: ../epigraphy_karNATa/\n", encoding="utf-8")
    (sb_dir / "conversations_sidebar.yml").write_text("url: ../epigraphy/\n", encoding="utf-8")

  updated = repo_ops.update_sibling_sidebars(
    tmp_path,
    replace_pairs=[("url: ../epigraphy/\n", "")],
    push=False,
  )
  assert updated == [tmp_path / "purANam" / "data" / "sidebars" / "home_sidebar.yml"]
  assert (tmp_path / "purANam/data/sidebars/home_sidebar.yml").read_text(encoding="utf-8") == "url: ../epigraphy_karNATa/\n"
  assert "epigraphy/" in (tmp_path / "purANam/data/sidebars/conversations_sidebar.yml").read_text(encoding="utf-8")
  assert "epigraphy/" in (tmp_path / "epigraphy/data/sidebars/home_sidebar.yml").read_text(encoding="utf-8")


def test_scaffold_sister_repo_local(tmp_path: Path):
  tpl = tmp_path / "tpl_repo"
  (tpl / ".github" / "workflows").mkdir(parents=True)
  (tpl / ".github" / "workflows" / "build.yml").write_text("        hugo\n", encoding="utf-8")
  (tpl / "content" / ".github" / "workflows").mkdir(parents=True)
  (tpl / "content" / ".github" / "workflows" / "build.yml").write_text("        hugo\n", encoding="utf-8")
  (tpl / "data" / "sidebars").mkdir(parents=True)
  (tpl / "config.toml").write_text(
    'baseURL = "https://vishvasa.github.io/tpl_repo/"\ntitle = "OLD_TITLE"\n[outputs]\n  section = ["HTML", "RSS", "JSON"]\n',
    encoding="utf-8",
  )

  out = repo_ops.scaffold_sister_repo(
    "new_site",
    template_repo_dir=tpl,
    site_title="NEW_TITLE",
    template_site_title="OLD_TITLE",
    root_title="+New Site",
    root_body="Intro text",
    base_dir=tmp_path,
    create_remote=False,
    push=False,
  )
  assert (out / ".git").is_dir()
  assert (out / "content" / ".git").is_dir()
  cfg = (out / "config.toml").read_text(encoding="utf-8")
  assert "/new_site/" in cfg and "NEW_TITLE" in cfg and 'section = ["HTML"]' in cfg
  assert 'title = "+New Site"' in (out / "content" / "_index.md").read_text(encoding="utf-8")
  assert "hugo --minify" in (out / ".github/workflows/build.yml").read_text(encoding="utf-8")


def test_search_console_excludes_retired_epigraphy_repos(tmp_path: Path):
  for name in ("vishvAsa.github.io", "epigraphy", "epigraphy_corpora", "coins", "epigraphy_karNATa"):
    (tmp_path / name).mkdir()
  urls = search_console.discover_vishvasa_sitemaps(vishvasa_root=str(tmp_path), verify_http=False)
  assert "https://vishvasa.github.io/epigraphy_karNATa/sitemap.xml" in urls
  for retired in ("epigraphy", "epigraphy_corpora", "coins"):
    assert f"https://vishvasa.github.io/{retired}/sitemap.xml" not in urls
