"""Private-skill symlink management in doc_curation.llm.configurer.symlinks.

Private skills live outside the public repo (PRIVATE_SKILLS_ROOT) and are
exposed in the canonical skills dir by a relative symlink, so every harness
picks them up like canonical skills. All tests use tmp_path -- no real
harness config or private vault is touched.
"""
import os

from doc_curation.llm.configurer import symlinks
from doc_curation.llm.configurer.common import private_skill_dirs


def _make_private(root, name):
  skill_dir = root / name
  skill_dir.mkdir(parents=True)
  (skill_dir / "SKILL.md").write_text(
    f"---\nname: {name}\ndescription: test skill\n---\n\n# {name}\n",
    encoding="utf-8",
  )
  return skill_dir


def test_private_skill_dirs(tmp_path):
  root = tmp_path / "private-skills"
  _make_private(root, "investment")
  (root / "not-a-skill").mkdir()  # no SKILL.md: ignored
  assert private_skill_dirs(root) == {"investment": root / "investment"}
  assert private_skill_dirs(tmp_path / "missing") == {}


def test_update_private_creates_relative_link(tmp_path):
  root = tmp_path / "vault" / "skills"
  target = _make_private(root, "investment")
  link = tmp_path / "canonical" / "skills" / "investment"
  assert symlinks._update_private(link, target, dry_run=False) == "created"
  assert link.is_symlink() and link.resolve() == target.resolve()
  assert not os.path.isabs(os.readlink(link))  # stored relative: portable in git
  # Rerun is a no-op even though the stored form is relative.
  assert symlinks._update_private(link, target, dry_run=False) == "unchanged"


def test_update_private_absolute_link_counts_unchanged(tmp_path):
  root = tmp_path / "skills"
  target = _make_private(root, "investment")
  link = tmp_path / "canonical" / "investment"
  link.parent.mkdir(parents=True)
  link.symlink_to(target)  # absolute
  assert symlinks._update_private(link, target, dry_run=False) == "unchanged"
  assert os.path.isabs(os.readlink(link))  # not churned


def test_update_private_dry_run_and_conflict(tmp_path):
  root = tmp_path / "skills"
  target = _make_private(root, "investment")
  link = tmp_path / "canonical" / "investment"
  assert symlinks._update_private(link, target, dry_run=True) == "created"
  assert not link.exists() and not link.is_symlink()

  link.mkdir(parents=True)  # real dir: conflict, never deleted
  (link / "SKILL.md").write_text("real skill\n", encoding="utf-8")
  assert symlinks._update_private(link, target, dry_run=False) == "conflict"
  assert (link / "SKILL.md").exists()


def test_update_private_repoints_wrong_symlink(tmp_path):
  root = tmp_path / "skills"
  target = _make_private(root, "investment")
  elsewhere = tmp_path / "elsewhere"
  elsewhere.mkdir()
  link = tmp_path / "canonical" / "investment"
  link.parent.mkdir(parents=True)
  link.symlink_to(elsewhere)
  assert symlinks._update_private(link, target, dry_run=False) == "updated"
  assert link.resolve() == target.resolve()


def test_private_links_pairing(tmp_path):
  root = tmp_path / "vault"
  target = _make_private(root, "investment")
  canonical = tmp_path / "canonical-skills"
  assert symlinks._private_links(root, canonical) == [(canonical / "investment", target)]
