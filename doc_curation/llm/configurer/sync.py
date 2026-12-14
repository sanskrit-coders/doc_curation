"""Regenerate the per-harness agent files from the canonical OpenCode definitions (Rust-backed)."""

from __future__ import annotations

import argparse
from pathlib import Path
from typing import Callable

from doc_curation import _core
from doc_curation.llm.configurer.common import (
  CANONICAL_AGENTS_DIR,
  CANONICAL_COMMANDS,
  ConfigurerError,
  DATA_DIR,
  mirror_files,
  user_config_dir,
)


def _sync_harness(harness: str, dest_dir: Path, dry_run: bool = False) -> list[str]:
  try:
    return list(
      _core.cfg_sync_agents_harness(
        str(CANONICAL_AGENTS_DIR), str(dest_dir), harness, str(Path.home()), dry_run=dry_run
      )
    )
  except ValueError as e:
    raise ConfigurerError(str(e)) from e


def _sync_antigravity(dry_run: bool = False) -> list[str]:
  return _sync_harness("antigravity", DATA_DIR / "antigravity" / "agents", dry_run=dry_run)


def _sync_copilot(dry_run: bool = False) -> list[str]:
  return _sync_harness("copilot", DATA_DIR / "copilot" / "agents", dry_run=dry_run)


def _sync_kilo(dry_run: bool = False) -> list[str]:
  return _sync_harness("kilo", DATA_DIR / "kilo" / "agents", dry_run=dry_run)


def _sync_vibe(dry_run: bool = False) -> list[str]:
  return _sync_harness("vibe", DATA_DIR / "vibe" / "agents", dry_run=dry_run)


def _sync_gemini_commands(dry_run: bool = False) -> list[str]:
  """Convert canonical commands to TOML for Gemini CLI."""
  try:
    return list(
      _core.cfg_sync_gemini_commands(
        str(CANONICAL_COMMANDS), str(DATA_DIR / "antigravity" / "commands"), dry_run=dry_run
      )
    )
  except ValueError as e:
    raise ConfigurerError(str(e)) from e


def _sync_muse(dry_run: bool = False) -> list[str]:
  """Convert for Muse, then copy into ``~/.config/muse/agents/`` as real files."""
  written = _sync_harness("muse", DATA_DIR / "muse" / "agents", dry_run=dry_run)
  destination = user_config_dir() / "muse" / "agents"
  if destination.is_symlink():
    raise ConfigurerError(
      f"{destination} is a symlink; Muse ignores symlinked agent sources. "
      "Remove the link and run `sync` again."
    )
  mirror_files(DATA_DIR / "muse" / "agents", destination, dry_run=dry_run)
  return written


MUSE_AGENTS = user_config_dir() / "muse" / "agents"

SYNCERS: dict[str, tuple[Callable[..., list[str]], Path, Path | None]] = {
  "antigravity": (_sync_antigravity, DATA_DIR / "antigravity" / "agents", None),
  "copilot": (_sync_copilot, DATA_DIR / "copilot" / "agents", None),
  "kilo": (_sync_kilo, DATA_DIR / "kilo" / "agents", None),
  "muse": (_sync_muse, DATA_DIR / "muse" / "agents", MUSE_AGENTS),
  "vibe": (_sync_vibe, DATA_DIR / "vibe" / "agents", None),
  "gemini_commands": (_sync_gemini_commands, DATA_DIR / "antigravity" / "commands", None),
}


def main(argv: list[str] | None = None) -> int:
  parser = argparse.ArgumentParser(
    prog="python -m doc_curation.llm.configurer sync",
    description="Convert data/opencode/agents/*.md into each harness's agent files.",
  )
  parser.add_argument(
    "--harness",
    action="append",
    choices=sorted(SYNCERS),
    help="harness to sync (repeatable; default: all)",
  )
  parser.add_argument("--dry-run", action="store_true", help="report without writing")
  args = parser.parse_args(argv)

  harnesses = args.harness or sorted(SYNCERS)
  for harness in harnesses:
    sync_harness, destination, mirror = SYNCERS[harness]
    try:
      written = sync_harness(dry_run=args.dry_run)
    except ConfigurerError as error:
      print(f"{harness}: {error}")
      return 1
    verb = "would sync" if args.dry_run else "synced"
    print(f"{harness}: {verb} {len(written)} agents -> {destination}")
    if mirror:
      mirror_verb = "would copy" if args.dry_run else "copied"
      print(f"{harness}: {mirror_verb} {len(written)} agents -> {mirror}")
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
