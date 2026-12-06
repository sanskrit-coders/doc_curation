"""Reusable multi-repo operations for vishvAsa Hugo sister sites (scaffolding, sidebars, URL rewrites, chunked pushes)."""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import time
from pathlib import Path
from typing import Iterable, Sequence

from doc_curation.hugo_site import VISHVASA_DIR

DEFAULT_SKIP_REPOS: frozenset[str] = frozenset({
  "rahaShTippanyaH",
  "dyumatsyAH",
  "agnirahas.bitbucket.org",
  "image-pub",
  "epigraphy",
  "epigraphy_corpora",
  "coins",
})
DEFAULT_THEME_URL = "https://github.com/sanskrit-coders/sanskrit-documentation-theme-hugo.git"


def rewrite_url_prefixes(
  roots: Sequence[str | os.PathLike[str]],
  replacements: Sequence[tuple[str, str]],
) -> int:
  """Rewrite literal URL prefixes across all Markdown files under ``roots``.

  Returns the number of files updated.
  """
  pairs = [(old, new) for old, new in replacements if old != new]
  if not pairs:
    return 0
  updated = 0
  for raw_root in roots:
    root = Path(raw_root)
    if not root.is_dir():
      continue
    for md_file in sorted(root.rglob("*.md")):
      if not md_file.is_file():
        continue
      txt = md_file.read_text(encoding="utf-8", errors="ignore")
      new_txt = txt
      for old, new in pairs:
        if old in new_txt:
          new_txt = new_txt.replace(old, new)
      if new_txt != txt:
        md_file.write_text(new_txt, encoding="utf-8")
        updated += 1
  return updated


def enable_hugo_minify(repo_dir: str | os.PathLike[str]) -> list[Path]:
  """Switch a Hugo parent/content repo to HTML-only outputs and ``hugo --minify`` in CI."""
  root = Path(repo_dir)
  modified: list[Path] = []

  cfg = root / "config.toml"
  if cfg.is_file():
    txt = cfg.read_text(encoding="utf-8")
    new_txt = txt
    if 'section = ["HTML", "RSS", "JSON"]' in new_txt:
      new_txt = new_txt.replace(
        'section = ["HTML", "RSS", "JSON"]',
        'section = ["HTML"]\n  taxonomy = ["HTML"]\n  term = ["HTML"]',
      )
    if new_txt != txt:
      cfg.write_text(new_txt, encoding="utf-8")
      modified.append(cfg)

  for rel in (".github/workflows/build.yml", "content/.github/workflows/build.yml"):
    wf = root / rel
    if wf.is_file():
      txt = wf.read_text(encoding="utf-8")
      if "hugo --minify" not in txt:
        new_txt = re.sub(r"^([ \t]*)hugo\s*$", r"\1hugo --minify", txt, flags=re.M)
        if new_txt != txt:
          wf.write_text(new_txt, encoding="utf-8")
          modified.append(wf)

  return modified


def push_with_retry(
  repo_dir: str | os.PathLike[str],
  branch: str,
  *,
  remote: str = "origin",
  max_retries: int = 5,
  retry_delay_s: float = 3.0,
) -> None:
  """Push ``branch`` to ``remote`` with linear backoff on transient network failures."""
  last_err = ""
  for attempt in range(max_retries):
    res = subprocess.run(
      ["git", "-C", str(repo_dir), "push", remote, branch],
      capture_output=True,
      text=True,
    )
    if res.returncode == 0:
      return
    last_err = res.stderr
    if attempt + 1 < max_retries:
      time.sleep(retry_delay_s * (attempt + 1))
  raise RuntimeError(f"git push {remote} {branch} failed in {repo_dir}: {last_err}")


def chunked_git_commit_push(
  repo_dir: str | os.PathLike[str],
  paths: Sequence[str | os.PathLike[str]],
  *,
  message_prefix: str,
  branch: str = "content",
  batch_size: int = 25,
  push: bool = True,
) -> int:
  """Stage, commit, and optionally push ``paths`` in batches of ``batch_size``.

  Returns the number of commits created.
  """
  if batch_size <= 0:
    raise ValueError("batch_size must be positive")
  commits = 0
  rel_paths = [Path(p).as_posix() for p in paths]
  for idx, start in enumerate(range(0, len(rel_paths), batch_size), 1):
    batch = rel_paths[start : start + batch_size]
    subprocess.run(["git", "-C", str(repo_dir), "add", "--", *batch], check=True)
    msg = f"{message_prefix} (part {idx})" if len(rel_paths) > batch_size else message_prefix
    res = subprocess.run(
      ["git", "-C", str(repo_dir), "commit", "-m", msg],
      capture_output=True,
      text=True,
    )
    if res.returncode == 0:
      commits += 1
      if push:
        push_with_retry(repo_dir, branch)
  return commits


def update_sibling_sidebars(
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  replace_pairs: Sequence[tuple[str, str]],
  skip_repos: Iterable[str] = DEFAULT_SKIP_REPOS,
  commit_message: str = "Update sibling sidebars",
  push: bool = False,
) -> list[Path]:
  """Apply ``replace_pairs`` across active ``*_sidebar.yml`` files under ``vishvasa_dir``.

  Skips ``conversations_sidebar.yml``, ``*top_bar*``, and repositories in ``skip_repos``.
  When ``push=True``, commits only the touched sidebar file and pushes if not behind upstream.
  """
  root = Path(vishvasa_dir)
  skip_set = set(skip_repos)
  pairs = [(old, new) for old, new in replace_pairs if old != new]
  updated_files: list[Path] = []
  if not pairs or not root.is_dir():
    return updated_files

  for repo in sorted(root.iterdir()):
    if not repo.is_dir() or repo.name in skip_set:
      continue
    sb_dir = repo / "data" / "sidebars"
    if not sb_dir.is_dir():
      continue
    for yml in sorted(sb_dir.glob("*_sidebar.yml")):
      if yml.name == "conversations_sidebar.yml" or "top_bar" in yml.name:
        continue
      txt = yml.read_text(encoding="utf-8")
      new_txt = txt
      for old, new in pairs:
        if old in new_txt:
          new_txt = new_txt.replace(old, new)
      if new_txt == txt:
        continue
      yml.write_text(new_txt, encoding="utf-8")
      updated_files.append(yml)
      if push:
        rel = yml.relative_to(repo).as_posix()
        subprocess.run(["git", "-C", str(repo), "fetch", "-q"], check=False)
        behind = subprocess.check_output(
          ["git", "-C", str(repo), "rev-list", "--count", "HEAD..@{u}"],
          text=True,
        ).strip()
        if behind != "0":
          continue
        subprocess.run(["git", "-C", str(repo), "add", "--", rel], check=True)
        rc = subprocess.run(
          ["git", "-C", str(repo), "commit", "--only", rel, "-m", commit_message],
          capture_output=True,
          text=True,
        )
        if rc.returncode == 0:
          push_with_retry(repo, "HEAD")

  return updated_files


def scaffold_sister_repo(
  repo_name: str,
  *,
  template_repo_dir: str | os.PathLike[str],
  site_title: str,
  root_title: str,
  root_body: str = "",
  template_slug: str | None = None,
  template_site_title: str | None = None,
  base_dir: str | os.PathLike[str] = VISHVASA_DIR,
  github_org: str = "vishvAsa",
  desc: str = "",
  theme_url: str = DEFAULT_THEME_URL,
  create_remote: bool = False,
  push: bool = False,
) -> Path:
  """Scaffold a new ``vishvAsa`` Hugo sister repo (``master`` + ``content`` branches).

  When ``create_remote=False, push=False``, builds a local parent scaffold with a
  ``content/`` repo inside (no GitHub calls), suitable for offline preparation or testing.
  """
  tpl = Path(template_repo_dir)
  base = Path(base_dir)
  mroot = base / repo_name
  if mroot.exists():
    shutil.rmtree(mroot)
  mroot.mkdir(parents=True)

  slug = template_slug or tpl.name
  repo_url = f"https://github.com/{github_org}/{repo_name}.git"

  if create_remote:
    chk = subprocess.run(["gh", "repo", "view", f"{github_org}/{repo_name}"], capture_output=True, text=True)
    if chk.returncode != 0:
      cmd = ["gh", "repo", "create", f"{github_org}/{repo_name}", "--public"]
      if desc:
        cmd.extend(["--description", desc])
      subprocess.run(cmd, check=True)

  # Build content repo first (either pushed as standalone branch or nested locally)
  cdir = mroot / "content"
  cdir.mkdir(parents=True)
  subprocess.run(["git", "init", "-b", "content"], cwd=cdir, check=True)
  if (tpl / "content" / ".github").is_dir():
    shutil.copytree(tpl / "content" / ".github", cdir / ".github")
  index_txt = f'+++\ntitle = "{root_title}"\nunicode_script = "devanagari"\n+++\n'
  if root_body:
    index_txt += "\n" + root_body.rstrip() + "\n"
  (cdir / "_index.md").write_text(index_txt, encoding="utf-8")
  enable_hugo_minify(mroot)

  # Initialize parent repo
  subprocess.run(["git", "init", "-b", "master"], cwd=mroot, check=True)
  for cfg_name in ("config.toml", "config_offline_android.toml"):
    src_cfg = tpl / cfg_name
    if src_cfg.is_file():
      cfg = src_cfg.read_text(encoding="utf-8").replace(f"/{slug}/", f"/{repo_name}/")
      if template_site_title:
        cfg = cfg.replace(template_site_title, site_title)
      (mroot / cfg_name).write_text(cfg, encoding="utf-8")
  if (tpl / ".gitignore").is_file():
    shutil.copy2(tpl / ".gitignore", mroot / ".gitignore")
  if (tpl / ".github").is_dir():
    shutil.copytree(tpl / ".github", mroot / ".github")
  if (tpl / "data").is_dir():
    shutil.copytree(tpl / "data", mroot / "data")
  enable_hugo_minify(mroot)

  if push:
    subprocess.run(["git", "add", "."], cwd=cdir, check=True)
    subprocess.run(["git", "commit", "-m", f"Initialize {repo_name} content branch"], cwd=cdir, check=True)
    subprocess.run(["git", "remote", "add", "origin", repo_url], cwd=cdir, check=True)
    subprocess.run(["git", "push", "-u", "origin", "content"], cwd=cdir, check=True)
    shutil.rmtree(cdir)

    subprocess.run(["git", "add", "."], cwd=mroot, check=True)
    subprocess.run(["git", "commit", "-m", f"Initialize {repo_name} Hugo site scaffold"], cwd=mroot, check=True)
    subprocess.run(["git", "remote", "add", "origin", repo_url], cwd=mroot, check=True)
    subprocess.run(["git", "push", "-u", "origin", "master"], cwd=mroot, check=True)
    subprocess.run(["gh", "repo", "edit", f"{github_org}/{repo_name}", "--default-branch", "content"], check=True)
    subprocess.run(["git", "submodule", "add", "-b", "content", repo_url, "content"], cwd=mroot, check=True)
    subprocess.run(["git", "submodule", "add", theme_url, "themes/sanskrit-documentation-theme-hugo"], cwd=mroot, check=True)
    subprocess.run(["git", "commit", "-m", "Add content and theme submodules"], cwd=mroot, check=True)
    subprocess.run(["git", "push", "origin", "master"], cwd=mroot, check=True)
    subprocess.run(["gh", "api", f"repos/{github_org}/{repo_name}/pages", "-X", "POST", "-f", "source[branch]=gh-pages"], check=False)

  return mroot
