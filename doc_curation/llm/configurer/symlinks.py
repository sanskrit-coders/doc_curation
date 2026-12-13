"""Create and refresh the per-harness symlinks that point into ``data/``.

Every coding-agent CLI reads user-level rules, agents and skills from its own fixed
location. Linking those locations to the canonical files here means one edit updates
every harness at once, and running this script after a move or a new harness keeps
them all in step.

Muse Code's agent definitions are the exception: Muse rejects a symlinked Agent
Definition source root, so ``sync`` copies real files into ``~/.config/muse/agents/``
and that path is not managed here. Muse's rules and skills are symlinked normally.

Private skills (kept outside this public repo, e.g. in a private Hugo vault under
``PRIVATE_SKILLS_ROOT``) are managed the same way: a relative symlink of the skill's
name inside ``CANONICAL_SKILLS`` points at the private directory, so all harness
skill-dir links pick it up with no further configuration.
"""

from __future__ import annotations

import argparse
import os
from pathlib import Path

from doc_curation.llm.configurer.common import (
  CANONICAL_AGENTS,
  CANONICAL_AGENTS_DIR,
  CANONICAL_SKILLS,
  CANONICAL_COMMANDS,
  DATA_DIR,
  PRIVATE_SKILLS_ROOT,
  frontmatter_value,
  private_skill_dirs,
  split_frontmatter,
)

Manager = tuple[str, Path]

# (link path, canonical target)
MANAGED_LINKS: list[Manager] = [
  # OpenCode
  ("~/.config/opencode/AGENTS.md", CANONICAL_AGENTS),
  ("~/.config/opencode/agents", CANONICAL_AGENTS_DIR),
  ("~/.config/opencode/skills", CANONICAL_SKILLS),
  ("~/.config/opencode/commands", CANONICAL_COMMANDS),
  # Muse Code (rules and skills; agents are copied by `sync`, see module docstring)
  ("~/.config/muse/AGENTS.md", CANONICAL_AGENTS),
  ("~/.config/muse/skills", CANONICAL_SKILLS),
  # Kilo
  ("~/.config/kilo/AGENTS.md", CANONICAL_AGENTS),
  ("~/.config/kilo/agents", CANONICAL_AGENTS_DIR),
  ("~/.config/kilo/commands", CANONICAL_COMMANDS),
  ("~/.kilo/skills", CANONICAL_SKILLS),
  ("~/.kilo/commands", CANONICAL_COMMANDS),
  # Legacy .kilocode (Kilo also reads from here)
  ("~/.kilocode/AGENTS.md", CANONICAL_AGENTS),
  ("~/.kilocode/agents", CANONICAL_AGENTS_DIR),
  ("~/.kilocode/commands", CANONICAL_COMMANDS),
  ("~/.kilocode/skills", CANONICAL_SKILLS),
  # Mistral Vibe
  ("~/.vibe/AGENTS.md", CANONICAL_AGENTS),
  ("~/.vibe/agents", DATA_DIR / "vibe" / "agents"),
  ("~/.vibe/skills", CANONICAL_SKILLS),
  # GitHub Copilot
  ("~/.copilot/copilot-instructions.md", CANONICAL_AGENTS),
  ("~/.copilot/agents", DATA_DIR / "copilot" / "agents"),
  # Antigravity
  ("~/.gemini/config/AGENTS.md", CANONICAL_AGENTS),
  ("~/.gemini/config/agents", DATA_DIR / "antigravity" / "agents"),
  ("~/.gemini/config/skills", CANONICAL_SKILLS),
  ("~/.gemini/commands", DATA_DIR / "antigravity" / "commands"),
  ("~/.agents/skills", CANONICAL_SKILLS),
]

WATCHED_DIRS = sorted({Path(link).expanduser().parent for link, _ in MANAGED_LINKS})


def _managed_paths() -> set[Path]:
  return {Path(link).expanduser() for link, _ in MANAGED_LINKS}


def _points_into_data(path: Path) -> bool:
  if not path.is_symlink():
    return False
  resolved = (path.parent / path.readlink()).resolve()
  return resolved == DATA_DIR or DATA_DIR in resolved.parents


def _private_links(
  root: Path = PRIVATE_SKILLS_ROOT, canonical: Path = CANONICAL_SKILLS
) -> list[tuple[Path, Path]]:
  """Canonical-place -> private-dir pairs for every private skill found."""
  return [(canonical / name, target) for name, target in private_skill_dirs(root).items()]


def _update_private(link: Path, target: Path, dry_run: bool) -> str:
  """Create/repair a canonical -> private symlink (stored relative, so the
  tracked link stays portable across checkout locations). Resolved-path
  comparison means an existing absolute link to the same target counts as
  unchanged and is not churned on every run."""
  if link.is_symlink():
    if link.resolve() == target.resolve():
      return "unchanged"
    if not dry_run:
      link.unlink()
      link.symlink_to(os.path.relpath(target, link.parent))
    return "updated"

  if link.exists():
    print(f"  conflict: {link} exists and is not a symlink; leaving it alone")
    return "conflict"

  if not dry_run:
    link.parent.mkdir(parents=True, exist_ok=True)
    link.symlink_to(os.path.relpath(target, link.parent))
  return "created"


def _check_private_names(root: Path = PRIVATE_SKILLS_ROOT) -> None:
  """Warn when a private SKILL.md frontmatter name != its directory name."""
  for name, directory in private_skill_dirs(root).items():
    skill_md = directory / "SKILL.md"
    try:
      frontmatter, _ = split_frontmatter(skill_md.read_text(encoding="utf-8"), skill_md)
    except Exception as e:
      print(f"  warning: {skill_md}: {e}")
      continue
    fm_name = frontmatter_value(frontmatter, "name")
    if fm_name != name:
      print(f"  warning: {skill_md}: frontmatter name {fm_name!r} != directory {name!r}")


def _update(link: Path, target: Path, dry_run: bool) -> str:
  """Create or repair one symlink. Returns created/updated/unchanged/conflict."""
  if not target.exists():
    print(f"  warning: target is missing: {target}")

  if link.is_symlink():
    if link.readlink() == target:
      return "unchanged"
    if not dry_run:
      link.unlink()
      link.symlink_to(target)
    return "updated"

  if link.exists():
    print(f"  conflict: {link} exists and is not a symlink; leaving it alone")
    return "conflict"

  if not dry_run:
    link.parent.mkdir(parents=True, exist_ok=True)
    link.symlink_to(target)
  return "created"


def main(argv: list[str] | None = None) -> int:
  parser = argparse.ArgumentParser(
    prog="python -m doc_curation.llm.configurer symlinks",
    description="Create/repair the harness config symlinks pointing into data/.",
  )
  parser.add_argument("--dry-run", action="store_true", help="report without changing anything")
  parser.add_argument(
    "--prune", action="store_true", help="remove unmanaged repo-pointing links in the harness dirs"
  )
  args = parser.parse_args(argv)

  counts = {"created": 0, "updated": 0, "unchanged": 0, "conflict": 0, "pruned": 0}
  for link_str, target in MANAGED_LINKS:
    link = Path(link_str).expanduser()
    status = _update(link, target, args.dry_run)
    counts[status] += 1
    if status != "unchanged":
      prefix = "would " if args.dry_run else ""
      print(f"  {prefix}{status}: {link} -> {target}")

  # Private skills: canonical-place symlinks into PRIVATE_SKILLS_ROOT.
  _check_private_names()
  for link, target in _private_links():
    status = _update_private(link, target, args.dry_run)
    counts[status] += 1
    if status != "unchanged":
      prefix = "would " if args.dry_run else ""
      print(f"  {prefix}{status} (private): {link} -> {target}")

  if args.prune:
    # Dangling canonical private-skill links (private dir removed/renamed).
    root_resolved = PRIVATE_SKILLS_ROOT.resolve()
    for entry in sorted(CANONICAL_SKILLS.iterdir()) if CANONICAL_SKILLS.is_dir() else []:
      if not entry.is_symlink() or entry.exists():
        continue
      if root_resolved not in entry.resolve().parents:
        continue
      counts["pruned"] += 1
      prefix = "would prune" if args.dry_run else "pruned"
      print(f"  {prefix} (private, dangling): {entry} -> {entry.readlink()}")
      if not args.dry_run:
        entry.unlink()
    managed = _managed_paths()
    for watched in WATCHED_DIRS:
      if not watched.is_dir():
        continue
      for entry in sorted(watched.iterdir()):
        if entry in managed or not _points_into_data(entry):
          continue
        counts["pruned"] += 1
        prefix = "would prune" if args.dry_run else "pruned"
        print(f"  {prefix}: {entry} -> {entry.readlink()}")
        if not args.dry_run:
          entry.unlink()

  missing = [target for _, target in MANAGED_LINKS if not target.exists()]
  for target in missing:
    print(f"  note: missing canonical target: {target}")

  print(
    "Summary: {created} created, {updated} updated, {unchanged} unchanged, "
    "{conflict} conflicts, {pruned} pruned".format(**counts)
  )
  return 1 if counts["conflict"] or missing else 0


if __name__ == "__main__":
  raise SystemExit(main())
