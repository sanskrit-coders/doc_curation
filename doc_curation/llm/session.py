"""Helpers for reading LLM/agent session logs and producing readable transcripts.

Core parsing, filtering, and Markdown formatting run in Rust (``doc_curation._core``).
"""
import logging
import os

from doc_curation import _core


def parse_index_spec(spec, max_index):
  """Parse a 1-based index/range selector into a set of valid indices."""
  if spec is None:
    return None
  if isinstance(spec, int):
    return {spec} if 1 <= spec <= max_index else set()
  if not isinstance(spec, str):
    return {int(i) for i in spec if 1 <= int(i) <= max_index}
  return set(_core.llm_session_parse_index_spec(spec, max_index))


def _resolve_turns_arg(turns):
  if turns is None:
    return None, None
  if isinstance(turns, int):
    return [turns] if turns >= 1 else [], str(turns)
  if isinstance(turns, str):
    return list(_core.llm_session_parse_index_spec(turns, 10**9)), turns
  return [int(i) for i in turns if int(i) >= 1], repr(turns)


def list_airsession_prompts(session_path, dest_path=None, group_by_user=True, prompt_filter=None,
                            turn_ids=None, turns=None, max_preview_chars=120):
  """Produce a compact Markdown index of prompts/turns in an Air session for fast browsing."""
  tids = [turn_ids] if isinstance(turn_ids, str) else (list(turn_ids) if turn_ids else None)
  turns_indices, _ = _resolve_turns_arg(turns)
  output = _core.llm_session_list_prompts(
    session_path,
    group_by_user=group_by_user,
    prompt_filter=prompt_filter,
    turn_ids=tids,
    turns_indices=turns_indices,
    max_preview_chars=max_preview_chars,
  )
  if dest_path is not None:
    os.makedirs(os.path.dirname(os.path.abspath(dest_path)), exist_ok=True)
    with open(dest_path, "w", encoding="utf-8") as f:
      f.write(output)
    logging.info(f"Wrote prompt index to {dest_path}")
  return output


def airsession_to_transcript(session_path, dest_path=None, include_user=False, include_tool_calls=False,
                             include_thoughts=True, include_agent=True,
                             group_by_user=False, prompt_filter=None, turn_ids=None,
                             turns=None, include_toc=None):
  """Create a readable Markdown transcript from a JetBrains Air session log."""
  tids = [turn_ids] if isinstance(turn_ids, str) else (list(turn_ids) if turn_ids else None)
  turns_indices, turns_desc = _resolve_turns_arg(turns)
  transcript = _core.llm_session_to_transcript(
    session_path,
    include_user=include_user,
    include_tool_calls=include_tool_calls,
    include_thoughts=include_thoughts,
    include_agent=include_agent,
    group_by_user=group_by_user,
    prompt_filter=prompt_filter,
    turn_ids=tids,
    turns_indices=turns_indices,
    turns_filter_desc=turns_desc,
    include_toc=include_toc,
  )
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
