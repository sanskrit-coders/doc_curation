"""Report Antigravity (opencode-antigravity-auth) quota for configured accounts.

This reads the local OpenCode Antigravity accounts/config and calls the
installed opencode-antigravity-auth plugin's quota checker via Node. It never
prints refresh tokens or other secrets.
"""

from __future__ import annotations

import argparse
import glob
import json
import os
import subprocess
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


DEFAULT_ACCOUNTS_PATH = Path.home() / ".config/opencode/antigravity-accounts.json"
DEFAULT_CONFIG_PATH = Path.home() / ".config/opencode/antigravity.json"
PLUGIN_QUOTA_GLOB = (
  "~/.cache/opencode/npm/opencode-antigravity-auth@latest/"
  "*/node_modules/opencode-antigravity-auth/dist/src/plugin/quota.js"
)


def find_quota_module(pattern: str = PLUGIN_QUOTA_GLOB) -> Path:
  matches = sorted(glob.glob(os.path.expanduser(pattern)))
  if not matches:
    raise FileNotFoundError(
      "opencode-antigravity-auth quota module not found. "
      "Is the opencode-antigravity-auth plugin installed in OpenCode?"
    )
  return Path(matches[-1])


def load_accounts(path: Path = DEFAULT_ACCOUNTS_PATH) -> list[dict[str, Any]]:
  data = json.loads(path.read_text(encoding="utf-8"))
  accounts = data.get("accounts", [])
  if not isinstance(accounts, list):
    raise ValueError(f"Malformed accounts file: {path}")
  return accounts


def load_soft_threshold_percent(config_path: Path = DEFAULT_CONFIG_PATH) -> int | None:
  if not config_path.exists():
    return None
  try:
    data = json.loads(config_path.read_text(encoding="utf-8"))
  except Exception:
    return None
  value = data.get("soft_quota_threshold_percent")
  if value is None:
    return None
  return int(value)


def _node_check_quota(accounts: list[dict[str, Any]], quota_module: Path) -> list[dict[str, Any]]:
  code = r'''
import fs from "node:fs";
const modPath = process.argv[1];
const { checkAccountsQuota } = await import(modPath);
const input = JSON.parse(fs.readFileSync(0, "utf8"));
const results = await checkAccountsQuota(input.accounts || [], {}, "google");
console.log(JSON.stringify(results));
'''
  proc = subprocess.run(
    ["node", "--input-type=module", "-e", code, str(quota_module)],
    input=json.dumps({"accounts": accounts}),
    text=True,
    capture_output=True,
  )
  if proc.returncode != 0:
    detail = (proc.stderr or proc.stdout or "").strip()
    raise RuntimeError(f"Quota check failed: {detail}")
  try:
    return json.loads(proc.stdout)
  except json.JSONDecodeError as exc:
    raise RuntimeError(f"Quota check returned non-JSON: {proc.stdout[:500]}") from exc


_SENSITIVE_KEYS = {"refreshToken", "accessToken", "idToken", "token", "secret", "password"}


def _redact(value: Any) -> Any:
  if isinstance(value, dict):
    out = {}
    for k, v in value.items():
      if k in _SENSITIVE_KEYS:
        out[k] = "<redacted>"
      else:
        out[k] = _redact(v)
    return out
  if isinstance(value, list):
    return [_redact(v) for v in value]
  return value


def fetch_quota(
  accounts_path: Path = DEFAULT_ACCOUNTS_PATH,
  quota_module: Path | None = None,
) -> list[dict[str, Any]]:
  accounts = load_accounts(accounts_path)
  quota_module = quota_module or find_quota_module()
  return _redact(_node_check_quota(accounts, quota_module))


def _format_reset_time(value: str | None) -> str:
  if not value:
    return "unknown"
  try:
    dt = datetime.fromisoformat(value.replace("Z", "+00:00"))
  except ValueError:
    return value
  utc = dt.astimezone(timezone.utc)
  local = dt.astimezone()
  return f"{local.strftime('%a %b %d %I:%M %p %Z')} ({utc.strftime('%Y-%m-%dT%H:%M:%SZ')})"


def _pct(fraction: float | None) -> str:
  if fraction is None:
    return "unknown"
  return f"{fraction * 100:.2f}%"


def format_report(
  results: list[dict[str, Any]],
  soft_threshold_percent: int | None = None,
  now: datetime | None = None,
) -> str:
  lines: list[str] = []
  now = now or datetime.now().astimezone()
  lines.append(f"Antigravity quota (checked {now.strftime('%Y-%m-%d %H:%M:%S %Z')})")
  if soft_threshold_percent is not None:
    lines.append(f"Soft quota threshold: {soft_threshold_percent}% used")
  if not results:
    lines.append("No accounts found.")
    return "\n".join(lines)

  for result in results:
    email = result.get("email") or f"Account {result.get('index', '?')}"
    status = result.get("status", "unknown")
    disabled = result.get("disabled")
    suffix = " [disabled]" if disabled else ""
    lines.append("")
    lines.append(f"Account: {email}{suffix} ({status})")

    error = result.get("error")
    if error:
      lines.append(f"  Error: {error}")
      continue

    quota = result.get("quota") or {}
    groups = quota.get("groups") or {}
    if not groups:
      lines.append("  No Antigravity quota groups reported.")
    for group_name, group in sorted(groups.items()):
      remaining = group.get("remainingFraction")
      remaining_pct = remaining * 100 if isinstance(remaining, (int, float)) else None
      used_pct = 100 - remaining_pct if remaining_pct is not None else None
      reset = _format_reset_time(group.get("resetTime"))
      model_count = group.get("modelCount")
      model_note = f", {model_count} models" if model_count is not None else ""
      flag = ""
      if used_pct is not None and soft_threshold_percent is not None:
        if used_pct >= soft_threshold_percent:
          flag = "  [AT/OVER SOFT THRESHOLD]"
        elif used_pct >= soft_threshold_percent - 2:
          flag = "  [near soft threshold]"
      if remaining_pct is None:
        lines.append(f"  - {group_name}: remaining unknown; resets {reset}{model_note}{flag}")
      else:
        lines.append(
          f"  - {group_name}: {remaining_pct:.2f}% remaining ({used_pct:.2f}% used); resets {reset}{model_note}{flag}"
        )

    gemini_cli = result.get("geminiCliQuota") or {}
    gemini_error = gemini_cli.get("error")
    gemini_models = gemini_cli.get("models") or []
    if gemini_error:
      lines.append(f"  Gemini CLI: {gemini_error}")
    for model in gemini_models:
      model_id = model.get("modelId", "unknown-model")
      remaining = model.get("remainingFraction")
      remaining_pct = remaining * 100 if isinstance(remaining, (int, float)) else None
      used_pct = 100 - remaining_pct if remaining_pct is not None else None
      reset = _format_reset_time(model.get("resetTime"))
      if remaining_pct is None:
        lines.append(f"  - Gemini CLI {model_id}: remaining unknown; resets {reset}")
      else:
        lines.append(f"  - Gemini CLI {model_id}: {remaining_pct:.2f}% remaining ({used_pct:.2f}% used); resets {reset}")

  return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
  parser = argparse.ArgumentParser(description="Show Antigravity quota for configured OpenCode accounts.")
  parser.add_argument(
    "--accounts-file",
    type=Path,
    default=DEFAULT_ACCOUNTS_PATH,
    help=f"Path to antigravity-accounts.json (default: {DEFAULT_ACCOUNTS_PATH})",
  )
  parser.add_argument(
    "--config-file",
    type=Path,
    default=DEFAULT_CONFIG_PATH,
    help=f"Path to antigravity.json (default: {DEFAULT_CONFIG_PATH})",
  )
  parser.add_argument(
    "--json",
    action="store_true",
    help="Print raw JSON results (secrets are not added, but avoid sharing).",
  )
  args = parser.parse_args(argv)

  results = fetch_quota(accounts_path=args.accounts_file)
  if args.json:
    print(json.dumps(results, indent=2, ensure_ascii=False))
    return 0
  threshold = load_soft_threshold_percent(args.config_file)
  print(format_report(results, soft_threshold_percent=threshold))
  return 0


if __name__ == "__main__":
  raise SystemExit(main())
