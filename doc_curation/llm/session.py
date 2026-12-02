"""Helpers for reading LLM/agent session logs and producing readable transcripts.

Currently supports JetBrains Air ``.airsession`` archives (zip files containing
``manifest.json`` and ``events.jsonl``).
"""
import json
import logging
import os
import re
import zipfile
from collections import defaultdict


def _load_airsession(session_path):
  """Return (manifest, events) from an .airsession archive or extracted directory."""
  if os.path.isdir(session_path):
    manifest_path = os.path.join(session_path, "manifest.json")
    events_path = os.path.join(session_path, "events.jsonl")
    with open(manifest_path, encoding="utf-8") as f:
      manifest = json.load(f)
    events = []
    with open(events_path, encoding="utf-8") as f:
      for line in f:
        line = line.strip()
        if line:
          events.append(json.loads(line))
    return manifest, events

  with zipfile.ZipFile(session_path) as zf:
    with zf.open("manifest.json") as f:
      manifest = json.load(f)
    events = []
    with zf.open("events.jsonl") as f:
      for raw_line in f:
        line = raw_line.decode("utf-8").strip()
        if line:
          events.append(json.loads(line))
  return manifest, events


def _preview_text(text, max_chars=100):
  """Collapse whitespace and truncate text to a single-line preview."""
  if not text:
    return ""
  single = " ".join(text.split())
  if len(single) <= max_chars:
    return single
  return single[: max(1, max_chars - 1)].rstrip() + "…"


def parse_index_spec(spec, max_index):
  """Parse a 1-based index/range selector into a set of valid indices.

  Accepts an int, an iterable of ints, or a string like ``"1,3-5,10-"`` or ``"-3"``.
  """
  if spec is None:
    return None
  if isinstance(spec, int):
    return {spec} if 1 <= spec <= max_index else set()
  if not isinstance(spec, str):
    return {int(i) for i in spec if 1 <= int(i) <= max_index}

  selected = set()
  for raw_part in spec.split(","):
    part = raw_part.strip()
    if not part:
      continue
    if "-" in part:
      bounds = part.split("-", 1)
      start_str, end_str = bounds[0].strip(), bounds[1].strip()
      start = int(start_str) if start_str else 1
      end = int(end_str) if end_str else max_index
      if start > end:
        raise ValueError(f"Invalid range '{part}': start > end")
      for idx in range(max(1, start), min(max_index, end) + 1):
        selected.add(idx)
    else:
      idx = int(part)
      if 1 <= idx <= max_index:
        selected.add(idx)
  return selected


def _extract_turns(events):
  """Extract ordered turn records from Air session events.

  Recovers user prompts from both direct ``MessageDelta`` (role ``User``) events
  and queued follow-up ``FollowUpQueueMutationApplied`` events whose
  ``sessionRequest.followUpQueueItemId`` matches the dispatched ``turnId``.
  """
  user_msgs = {}
  followup_msgs = {}
  chunks = defaultdict(list)  # turnId -> [(seq, role, delta)]
  tool_calls = {}
  turn_order = []
  seen_turns = set()

  for e in events:
    turn_id = e.get("turnId")
    if turn_id and turn_id not in seen_turns:
      seen_turns.add(turn_id)
      turn_order.append(turn_id)

    etype = e.get("type")
    payload = e.get("payload", {}) or {}
    if etype == "MessageDelta" and payload.get("role") == "User":
      mid = payload["messageId"]
      user_msgs.setdefault(mid, {"content": "", "attachments": [], "turnId": turn_id})
      user_msgs[mid]["content"] += payload.get("contentDelta", "")
      if payload.get("attachments"):
        user_msgs[mid]["attachments"] = payload["attachments"]
    elif etype == "FollowUpQueueMutationApplied":
      sr = payload.get("sessionRequest") or {}
      gr = payload.get("guiRequest") or {}
      fid = sr.get("followUpQueueItemId")
      text = sr.get("text") if sr.get("text") is not None else gr.get("text")
      if fid and text is not None:
        attachments = list(sr.get("attachments") or gr.get("attachments") or [])
        for item in (sr.get("explicitContextItems") or gr.get("explicitContextItems") or []):
          attachments.append({
            "name": item.get("title") or item.get("rendererId") or "Context",
            "body": item.get("body", ""),
          })
        followup_msgs[fid] = {"content": text, "attachments": attachments, "turnId": fid}
    elif etype == "MessageChunk":
      role = payload.get("role")
      if role in ("Runtime", "Agent"):
        chunks[turn_id].append((e.get("seq", 0), role, payload.get("contentDelta", "")))
    elif etype == "ToolCallUpdated":
      tcid = payload.get("toolCallId")
      if not tcid:
        continue
      if tcid not in tool_calls:
        tool_calls[tcid] = {
          "title": payload.get("title", ""),
          "kind": payload.get("kind", ""),
          "status": payload.get("status", ""),
          "seq": e.get("seq", 0),
          "turnId": turn_id,
          "locations": payload.get("locations", []) or [],
        }
      else:
        if payload.get("status"):
          tool_calls[tcid]["status"] = payload["status"]
        if payload.get("title"):
          tool_calls[tcid]["title"] = payload["title"]
        if payload.get("locations"):
          tool_calls[tcid]["locations"] = payload["locations"]

  turns = []
  for idx, turn_id in enumerate(turn_order, 1):
    turn_user_msgs = [m for m in user_msgs.values() if m.get("turnId") == turn_id]
    if not turn_user_msgs and turn_id in followup_msgs:
      turn_user_msgs = [followup_msgs[turn_id]]
    prompt_text = "\n\n".join(m.get("content", "").strip() for m in turn_user_msgs if m.get("content", "").strip())
    turn_chunks = sorted(chunks.get(turn_id, []))
    turn_tool_calls = [tc for _, tc in sorted((v["seq"], v) for v in tool_calls.values() if v.get("turnId") == turn_id)]
    turns.append({
      "index": idx,
      "turn_id": turn_id,
      "user_msgs": turn_user_msgs,
      "prompt_text": prompt_text,
      "chunks": turn_chunks,
      "tool_calls": turn_tool_calls,
    })
  return turns


def _group_turns_by_user(turns):
  """Group consecutive turns under the user prompt that started them."""
  groups = []
  current = None
  for turn in turns:
    if turn["prompt_text"] or current is None:
      current = {
        "index": len(groups) + 1,
        "prompt_text": turn["prompt_text"],
        "turns": [turn],
      }
      groups.append(current)
    else:
      current["turns"].append(turn)
  return groups


def _match_turn_id(turn_id, turn_ids):
  return any(turn_id == tid or turn_id.startswith(tid) for tid in turn_ids)


def _filter_units(units, is_grouped, prompt_filter=None, turn_ids=None, turns=None):
  """Filter turns or user-prompt groups by index spec, turn_id prefixes, and prompt regex."""
  selected_indices = parse_index_spec(turns, len(units)) if turns is not None else None
  pattern = re.compile(prompt_filter, re.IGNORECASE) if prompt_filter else None
  if isinstance(turn_ids, str):
    turn_ids = [turn_ids]

  filtered = []
  for unit in units:
    if selected_indices is not None and unit["index"] not in selected_indices:
      continue
    if pattern is not None and not pattern.search(unit.get("prompt_text", "")):
      continue
    if turn_ids:
      if is_grouped:
        matching_turns = [t for t in unit["turns"] if _match_turn_id(t["turn_id"], turn_ids)]
        if not matching_turns:
          continue
        unit = dict(unit, turns=matching_turns)
      else:
        if not _match_turn_id(unit["turn_id"], turn_ids):
          continue
    filtered.append(unit)
  return filtered


def _unit_stats(unit, is_grouped):
  unit_turns = unit["turns"] if is_grouped else [unit]
  tool_count = sum(len(t["tool_calls"]) for t in unit_turns)
  thought_chars = sum(len(delta) for t in unit_turns for _, role, delta in t["chunks"] if role == "Runtime")
  agent_chars = sum(len(delta) for t in unit_turns for _, role, delta in t["chunks"] if role == "Agent")
  first_turn_id = unit_turns[0]["turn_id"] if unit_turns else ""
  return {
    "turn_count": len(unit_turns),
    "tool_count": tool_count,
    "thought_chars": thought_chars,
    "agent_chars": agent_chars,
    "first_turn_id": first_turn_id,
  }


def _format_index_lines(units, is_grouped, max_preview_chars=120):
  lines = []
  for unit in units:
    stats = _unit_stats(unit, is_grouped)
    preview = _preview_text(unit.get("prompt_text", ""), max_chars=max_preview_chars) or "(no user prompt)"
    turn_info = f"{stats['turn_count']} turn" + ("s" if stats["turn_count"] != 1 else "")
    parts = [turn_info] if is_grouped else []
    parts.append(f"{stats['tool_count']} tools")
    parts.append(f"{stats['thought_chars']} thought chars")
    if stats["agent_chars"]:
      parts.append(f"{stats['agent_chars']} agent chars")
    tid_display = stats["first_turn_id"]
    lines.append(f"{unit['index']}. `{tid_display}` ({', '.join(parts)}) — {preview}")
  return lines


def list_airsession_prompts(session_path, dest_path=None, group_by_user=True, prompt_filter=None,
                            turn_ids=None, turns=None, max_preview_chars=120):
  """Produce a compact Markdown index of prompts/turns in an Air session for fast browsing."""
  manifest, events = _load_airsession(session_path)
  extracted = _extract_turns(events)
  units = _group_turns_by_user(extracted) if group_by_user else extracted
  filtered = _filter_units(units, is_grouped=group_by_user, prompt_filter=prompt_filter,
                           turn_ids=turn_ids, turns=turns)

  title = manifest.get("title", "Air Session")
  lines = [
    f"# {title} (Index)",
    "",
    f"- **Source**: `{os.path.abspath(session_path)}`",
  ]
  project = manifest.get("projectPathPrefix", "")
  if project:
    lines.append(f"- **Project**: `{project}`")
  kind_label = "Prompt groups" if group_by_user else "Turns"
  lines.append(f"- **Events**: {len(events)} | **Turns**: {len(extracted)} | **{kind_label} shown**: {len(filtered)}/{len(units)}")
  lines.append("")
  lines.extend(_format_index_lines(filtered, is_grouped=group_by_user, max_preview_chars=max_preview_chars))
  lines.append("")

  output = "\n".join(lines)
  if dest_path is not None:
    os.makedirs(os.path.dirname(os.path.abspath(dest_path)), exist_ok=True)
    with open(dest_path, "w", encoding="utf-8") as f:
      f.write(output)
    logging.info(f"Wrote prompt index to {dest_path}")
  return output


def _render_turn_body(turn, lines, include_user, include_tool_calls, include_thoughts, include_agent, heading_level=3):
  prefix = "#" * heading_level
  if include_user:
    for msg in turn["user_msgs"]:
      lines.append(f"{prefix} User")
      lines.append("")
      lines.append(msg.get("content", ""))
      for attachment in msg.get("attachments", []):
        name = attachment.get("name", "Attachment")
        body = attachment.get("body", "")
        lines.append(f"\n> Attachment: {name} - {body}")
      lines.append("")

  if include_tool_calls and turn["tool_calls"]:
    lines.append(f"{prefix} Tool calls")
    for tc in turn["tool_calls"]:
      locations = tc.get("locations", []) or []
      loc = ""
      if locations:
        loc = " (" + ", ".join(l.get("path", "") for l in locations if l.get("path")) + ")"
      lines.append(f"- [{tc.get('status', '')}] {tc.get('kind', '')}: {tc.get('title', '')}{loc}".rstrip())
    lines.append("")

  cur_role = None
  buf = []

  def flush():
    if cur_role is None:
      return
    label = "Runtime thinking" if cur_role == "Runtime" else "Agent"
    lines.append(f"{prefix} {label}")
    lines.append("")
    lines.append("".join(buf))
    lines.append("")

  for _, role, delta in turn["chunks"]:
    if (role == "Runtime" and not include_thoughts) or (role == "Agent" and not include_agent):
      continue
    if role != cur_role:
      flush()
      cur_role = role
      buf = [delta]
    else:
      buf.append(delta)
  flush()


def _turn_has_visible_content(turn, include_user, include_tool_calls, include_thoughts, include_agent):
  if include_user and turn["user_msgs"]:
    return True
  if include_tool_calls and turn["tool_calls"]:
    return True
  for _, role, _ in turn["chunks"]:
    if (role == "Runtime" and include_thoughts) or (role == "Agent" and include_agent):
      return True
  return False


def airsession_to_transcript(session_path, dest_path=None, include_user=False, include_tool_calls=False,
                             include_thoughts=True, include_agent=True,
                             group_by_user=False, prompt_filter=None, turn_ids=None,
                             turns=None, include_toc=None):
  """Create a readable Markdown transcript from a JetBrains Air session log.

  :param session_path: Path to a ``.airsession`` zip archive, or an extracted directory
      containing ``manifest.json`` and ``events.jsonl``.
  :param dest_path: If given, write the transcript to this path.
  :param include_user: Include user messages.
  :param include_tool_calls: Include tool-call summaries (name/status/location), not outputs.
  :param include_thoughts: Include ``Runtime`` MessageChunk content (LLM thinking).
  :param include_agent: Include ``Agent`` MessageChunk content (visible agent messages).
  :param group_by_user: Group consecutive turns under the user prompt that started them,
      using ``## Prompt N: <preview>`` headings.
  :param prompt_filter: Optional case-insensitive regex to include only turns/groups whose
      user prompt matches.
  :param turn_ids: Optional turn ID (or iterable of IDs/prefixes) to include.
  :param turns: Optional 1-based index or range spec (e.g. ``"1,3-5,10-"``) selecting
      prompt groups (when ``group_by_user=True``) or turns (when ``group_by_user=False``).
  :param include_toc: Include a compact Prompt/Turn Index at the top of the transcript.
      Defaults to ``True`` when ``group_by_user=True``, else ``False``.
  :return: Transcript text.
  """
  manifest, events = _load_airsession(session_path)
  extracted = _extract_turns(events)
  units = _group_turns_by_user(extracted) if group_by_user else extracted
  filtered = _filter_units(units, is_grouped=group_by_user, prompt_filter=prompt_filter,
                           turn_ids=turn_ids, turns=turns)

  if include_toc is None:
    include_toc = bool(group_by_user)

  lines = []
  title = manifest.get("title", "Air Session")
  lines.append(f"# {title}")
  lines.append("")
  lines.append(f"- **Source**: `{os.path.abspath(session_path)}`")
  project = manifest.get("projectPathPrefix", "")
  if project:
    lines.append(f"- **Project**: `{project}`")
  lines.append(f"- **Events**: {len(events)}")
  included = []
  if include_user:
    included.append("user messages")
  if include_thoughts:
    included.append("Runtime thinking")
  if include_agent:
    included.append("Agent messages")
  if include_tool_calls:
    included.append("tool-call summaries")
  lines.append(f"- **Included**: {', '.join(included) if included else 'nothing'}")
  if prompt_filter or turn_ids or turns is not None:
    filter_desc = []
    if turns is not None:
      filter_desc.append(f"turns={turns}")
    if prompt_filter:
      filter_desc.append(f"prompt_filter=/{prompt_filter}/i")
    if turn_ids:
      filter_desc.append(f"turn_ids={turn_ids}")
    lines.append(f"- **Filter**: {', '.join(filter_desc)} ({len(filtered)}/{len(units)} matched)")
  lines.append("")

  if include_toc and filtered:
    lines.append("## Prompt Index" if group_by_user else "## Turn Index")
    lines.append("")
    lines.extend(_format_index_lines(filtered, is_grouped=group_by_user))
    lines.append("")

  if group_by_user:
    for group in filtered:
      visible_turns = [
        t for t in group["turns"]
        if _turn_has_visible_content(t, include_user, include_tool_calls, include_thoughts, include_agent)
      ]
      if not visible_turns:
        continue
      preview = _preview_text(group["prompt_text"], max_chars=100) or "(no user prompt)"
      lines.append(f"## Prompt {group['index']}: {preview}")
      lines.append("")
      if len(visible_turns) == 1:
        t = visible_turns[0]
        lines.append(f"- **Turn**: `{t['turn_id']}`")
        lines.append("")
        _render_turn_body(t, lines, include_user, include_tool_calls, include_thoughts, include_agent, heading_level=3)
      else:
        for t in visible_turns:
          lines.append(f"### Turn `{t['turn_id']}`")
          lines.append("")
          _render_turn_body(t, lines, include_user, include_tool_calls, include_thoughts, include_agent, heading_level=4)
  else:
    for turn in filtered:
      if not _turn_has_visible_content(turn, include_user, include_tool_calls, include_thoughts, include_agent):
        continue
      lines.append(f"## Turn `{turn['turn_id']}`")
      lines.append("")
      _render_turn_body(turn, lines, include_user, include_tool_calls, include_thoughts, include_agent, heading_level=3)

  transcript = "\n".join(lines)
  if dest_path is not None:
    os.makedirs(os.path.dirname(os.path.abspath(dest_path)), exist_ok=True)
    with open(dest_path, "w", encoding="utf-8") as f:
      f.write(transcript)
    logging.info(f"Wrote transcript to {dest_path}")
  return transcript


if __name__ == "__main__":
  import argparse
  parser = argparse.ArgumentParser(
    description="Convert an Air session (.airsession zip or directory) to a Markdown transcript."
  )
  parser.add_argument(
    "session_path",
    help="Path to .airsession zip archive or directory containing manifest.json and events.jsonl",
  )
  parser.add_argument("--dest", "-o", default=None, help="Destination Markdown file path")
  parser.add_argument("--user", action="store_true", default=False, help="Include user messages")
  parser.add_argument("--tools", action="store_true", default=False, help="Include tool-call summaries")
  parser.add_argument("--no-thoughts", dest="include_thoughts", action="store_false", default=True,
                      help="Omit runtime thinking/thoughts")
  parser.add_argument("--no-agent", dest="include_agent", action="store_false", default=True,
                      help="Omit visible agent messages")
  parser.add_argument("--all", action="store_true", default=False,
                      help="Include everything (user messages, tool-call summaries, thoughts, and agent messages)")
  parser.add_argument("--group-by-user", "-g", action="store_true", default=False,
                      help="Group turns by user prompt with '## Prompt N: ...' headings and a Prompt Index")
  parser.add_argument("--prompt-filter", "-q", default=None,
                      help="Case-insensitive regex to include only turns/prompts whose user message matches")
  parser.add_argument("--turns", "-t", default=None,
                      help="1-based indices/ranges to include, e.g. '1,3-5,10-' (prompt numbers with -g, else turns)")
  parser.add_argument("--turn-id", action="append", default=None,
                      help="Filter to turn ID(s) matching this exact ID or prefix (repeatable)")
  parser.add_argument("--list-prompts", "-l", action="store_true", default=False,
                      help="Print a compact index of prompts/turns without full bodies")
  parser.add_argument("--toc", dest="include_toc", action="store_true", default=None,
                      help="Include a Prompt/Turn Index at the top of the transcript")
  parser.add_argument("--no-toc", dest="include_toc", action="store_false",
                      help="Omit the Prompt/Turn Index even when --group-by-user is enabled")
  args = parser.parse_args()

  if args.list_prompts:
    output = list_airsession_prompts(
      args.session_path,
      dest_path=args.dest,
      group_by_user=True,
      prompt_filter=args.prompt_filter,
      turn_ids=args.turn_id,
      turns=args.turns,
    )
  else:
    include_user = args.user or args.all
    include_tool_calls = args.tools or args.all
    include_thoughts = args.include_thoughts if not args.all else True
    include_agent = args.include_agent if not args.all else True

    output = airsession_to_transcript(
      args.session_path,
      dest_path=args.dest,
      include_user=include_user,
      include_tool_calls=include_tool_calls,
      include_thoughts=include_thoughts,
      include_agent=include_agent,
      group_by_user=args.group_by_user,
      prompt_filter=args.prompt_filter,
      turn_ids=args.turn_id,
      turns=args.turns,
      include_toc=args.include_toc,
    )
  if args.dest is None:
    print(output)

