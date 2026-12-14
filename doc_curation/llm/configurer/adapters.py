"""Per-harness conversions of the canonical OpenCode agent definitions (Rust-backed)."""

from __future__ import annotations

from pathlib import Path

from doc_curation import _core
from doc_curation.llm.configurer.common import Agent

ANTIGRAVITY_TOOLS = [
  "send_message",
  "view_file",
  "search_web",
  "schedule",
  "generate_image",
  "write_file",
  "edit_file",
  "run_command",
  "manage_task",
  "define_subagent",
  "invoke_subagent",
  "manage_subagents",
]

MUSE_PASSTHROUGH_KEYS = ["model", "effort", "tools", "disallowedTools"]


def to_copilot(agent: Agent) -> str:
  """Copilot profile: only ``name`` and ``description``, plus the body."""
  return _core.cfg_to_copilot(agent.name, agent.description, agent.frontmatter, agent.body, str(agent.source))


def to_antigravity(agent: Agent, home: Path | None = None) -> str:
  """Antigravity agent: OpenCode frontmatter plus an explicit ``tools:`` list."""
  return _core.cfg_to_antigravity(
    agent.name, agent.description, agent.frontmatter, agent.body, str(agent.source), str(home or Path.home())
  )


def to_kilo(agent: Agent) -> str:
  """Kilo agent: ``description`` + ``mode`` frontmatter; the filename is the name."""
  return _core.cfg_to_kilo(agent.name, agent.description, agent.frontmatter, agent.body, str(agent.source))


def to_vibe(agent: Agent) -> str:
  """Vibe subagent: a TOML file whose filename is the agent name."""
  return _core.cfg_to_vibe(agent.name, agent.description, agent.frontmatter, agent.body, str(agent.source))


def to_muse(agent: Agent) -> str:
  """Muse Code agent definition: Markdown frontmatter + prompt body."""
  return _core.cfg_to_muse(agent.name, agent.description, agent.frontmatter, agent.body, str(agent.source))


def command_to_toml(name: str, description: str, body: str) -> str:
  """Convert a command to TOML format for Gemini."""
  return _core.cfg_command_to_toml(name, description, body)
