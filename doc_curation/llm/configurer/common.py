"""Shared paths and helpers for the coding-agent configurer (Rust-backed)."""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable

from doc_curation import _core

PACKAGE_DIR = Path(__file__).resolve().parent
DATA_DIR = PACKAGE_DIR / "data"

CANONICAL_AGENTS = DATA_DIR / "opencode" / "AGENTS.md"
CANONICAL_AGENTS_DIR = DATA_DIR / "opencode" / "agents"
CANONICAL_SKILLS = DATA_DIR / "opencode" / "skills"
CANONICAL_COMMANDS = DATA_DIR / "opencode" / "commands"

PRIVATE_SKILLS_ROOT = Path(
  os.environ.get(
    "DOC_CURATION_PRIVATE_SKILLS_ROOT",
    "~/gitland/vishvAsa/rahaShTippanyaH/content/opencode/skills",
  )
).expanduser()


def private_skill_dirs(root: Path = PRIVATE_SKILLS_ROOT) -> dict[str, Path]:
  """Map private-skill name -> its directory, for dirs holding a SKILL.md."""
  if not root.is_dir():
    return {}
  return {
    entry.name: entry
    for entry in sorted(root.iterdir())
    if entry.is_dir() and (entry / "SKILL.md").is_file()
  }


class ConfigurerError(RuntimeError):
  """A harness configuration cannot be converted or installed."""


@dataclass(frozen=True)
class Agent:
  """A canonical OpenCode agent definition, split into its parts."""

  name: str
  description: str
  frontmatter: str
  body: str
  source: Path


def user_config_dir() -> Path:
  """The per-user config root, honouring ``XDG_CONFIG_HOME``."""
  xdg_config_home = os.environ.get("XDG_CONFIG_HOME")
  base = Path(xdg_config_home) if xdg_config_home else Path.home() / ".config"
  return base


def split_frontmatter(text: str, source: Path) -> tuple[str, str]:
  try:
    return _core.cfg_split_frontmatter(text, str(source))
  except ValueError as e:
    raise ConfigurerError(str(e)) from e


def frontmatter_value(frontmatter: str, key: str) -> str | None:
  return _core.cfg_frontmatter_value(frontmatter, key)


def load_agent(source: Path) -> Agent:
  try:
    name, description, fm, body, src = _core.cfg_load_agent(str(source))
  except ValueError as e:
    raise ConfigurerError(str(e)) from e
  return Agent(name=name, description=description, frontmatter=fm, body=body, source=Path(src))


@dataclass(frozen=True)
class Command:
  """A canonical OpenCode command definition, split into its parts."""

  name: str
  description: str
  frontmatter: str
  body: str
  source: Path


def load_command(source: Path) -> Command:
  try:
    name, description, fm, body, src = _core.cfg_load_command(str(source))
  except ValueError as e:
    raise ConfigurerError(str(e)) from e
  return Command(name=name, description=description, frontmatter=fm, body=body, source=Path(src))


def command_sources(source_dir: Path = CANONICAL_COMMANDS) -> Iterable[Path]:
  for source in sorted(source_dir.glob("*.md")):
    if not source.name.startswith("_"):
      yield source


def write_text(path: Path, text: str, dry_run: bool = False) -> bool:
  """Write ``text`` unless the file already has it. Returns True when it changed."""
  return _core.cfg_write_text(str(path), text, dry_run=dry_run)


def agent_sources(source_dir: Path = CANONICAL_AGENTS_DIR) -> Iterable[Path]:
  for source in sorted(source_dir.glob("*.md")):
    if not source.name.startswith("_"):
      yield source


def sync_agents(
  dest_dir: Path,
  convert: Callable[[Agent], str],
  suffix: str = ".md",
  source_dir: Path = CANONICAL_AGENTS_DIR,
  dry_run: bool = False,
) -> list[str]:
  """Convert every canonical agent into ``dest_dir``, pruning stale files."""
  written: list[str] = []
  for source in agent_sources(source_dir):
    destination = dest_dir / f"{source.stem}{suffix}"
    write_text(destination, convert(load_agent(source)), dry_run=dry_run)
    written.append(destination.name)

  if dest_dir.is_dir():
    for stale in dest_dir.glob(f"*{suffix}"):
      if stale.name.startswith("_") or stale.name in written or not stale.is_file():
        continue
      if not dry_run:
        stale.unlink()

  return written


def mirror_files(
  source_dir: Path, dest_dir: Path, pattern: str = "*.md", dry_run: bool = False
) -> list[str]:
  """Copy ``pattern`` files verbatim from ``source_dir`` to ``dest_dir``, pruning stale ones."""
  if pattern.startswith("*.") and "/" not in pattern:
    return list(_core.cfg_mirror_files(str(source_dir), str(dest_dir), pattern[2:], dry_run=dry_run))
  written: list[str] = []
  for source in sorted(source_dir.glob(pattern)):
    if source.name.startswith("_"):
      continue
    write_text(dest_dir / source.name, source.read_text(encoding="utf-8"), dry_run=dry_run)
    written.append(source.name)

  if dest_dir.is_dir():
    for stale in dest_dir.glob(pattern):
      if stale.name.startswith("_") or stale.name in written or not stale.is_file():
        continue
      if not dry_run:
        stale.unlink()

  return written
