import json
import zipfile

import pytest

from doc_curation.llm import session


def _write_airsession(path, manifest, events, as_zip=True):
  if as_zip:
    with zipfile.ZipFile(path, "w") as zf:
      zf.writestr("manifest.json", json.dumps(manifest))
      zf.writestr("events.jsonl", "\n".join(json.dumps(e) for e in events) + "\n")
  else:
    path.mkdir(parents=True, exist_ok=True)
    (path / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
    (path / "events.jsonl").write_text("\n".join(json.dumps(e) for e in events) + "\n", encoding="utf-8")
  return str(path)


def _sample_events():
  return [
    # Turn 1: direct user MessageDelta + tool call + runtime thought + agent response
    {"seq": 1, "turnId": "user-1111", "type": "MessageDelta",
     "payload": {"messageId": "m1", "role": "User", "contentDelta": "Build a PR review tool.\nWith diffs."}},
    {"seq": 2, "turnId": "user-1111", "type": "MessageChunk",
     "payload": {"role": "Runtime", "contentDelta": "Planning architecture."}},
    {"seq": 3, "turnId": "user-1111", "type": "ToolCallUpdated",
     "payload": {"toolCallId": "tc1", "kind": "read", "title": "Read file", "status": "completed",
                 "locations": [{"path": "foo.py"}]}},
    {"seq": 4, "turnId": "user-1111", "type": "MessageChunk",
     "payload": {"role": "Agent", "contentDelta": "Created initial tool."}},

    # Turn 2: continuation turn with no user prompt (should group under Turn 1 when group_by_user=True)
    {"seq": 5, "turnId": "cont-2222", "type": "MessageChunk",
     "payload": {"role": "Runtime", "contentDelta": "Finishing background check."}},
    {"seq": 6, "turnId": "cont-2222", "type": "MessageChunk",
     "payload": {"role": "Agent", "contentDelta": "All checks passed."}},

    # Turn 3: queued follow-up prompt (updated via ITEMS_MERGED) with explicitContextItems
    {"seq": 7, "turnId": None, "type": "FollowUpQueueMutationApplied",
     "payload": {
       "mutation": "ITEM_ACCEPTED",
       "sessionRequest": {"followUpQueueItemId": "fup-3333", "text": "Fix intra-word highlights"},
     }},
    {"seq": 8, "turnId": None, "type": "FollowUpQueueMutationApplied",
     "payload": {
       "mutation": "ITEMS_MERGED",
       "sessionRequest": {
         "followUpQueueItemId": "fup-3333",
         "text": "Fix intra-word highlights for पा०पा॰",
         "explicitContextItems": [{"title": "shot.png", "body": "/tmp/shot.png"}],
       },
     }},
    {"seq": 9, "turnId": "fup-3333", "type": "MessageChunk",
     "payload": {"role": "Runtime", "contentDelta": "Switching to character granularity."}},
    {"seq": 10, "turnId": "fup-3333", "type": "MessageChunk",
     "payload": {"role": "Agent", "contentDelta": "Fixed intra-word diffing."}},
  ]


def test_parse_index_spec():
  assert session.parse_index_spec("1,3-5", 10) == {1, 3, 4, 5}
  assert session.parse_index_spec("-2,9-", 10) == {1, 2, 9, 10}
  assert session.parse_index_spec(3, 5) == {3}
  assert session.parse_index_spec([2, 4, 99], 5) == {2, 4}
  with pytest.raises(ValueError):
    session.parse_index_spec("5-2", 10)


def test_followup_recovery_and_group_by_user(tmp_path):
  archive = _write_airsession(
    tmp_path / "demo.airsession",
    {"title": "Demo Session", "projectPathPrefix": "/proj"},
    _sample_events(),
    as_zip=True,
  )

  # Ungrouped default still emits Turn headings and recovers follow-up user prompts
  ungrouped = session.airsession_to_transcript(archive, include_user=True, include_tool_calls=True)
  assert "## Turn `user-1111`" in ungrouped
  assert "## Turn `cont-2222`" in ungrouped
  assert "## Turn `fup-3333`" in ungrouped
  assert "Fix intra-word highlights for पा०पा॰" in ungrouped
  assert "> Attachment: shot.png - /tmp/shot.png" in ungrouped
  assert "## Prompt Index" not in ungrouped

  # Grouped mode merges cont-2222 under Prompt 1 and includes Prompt Index
  grouped = session.airsession_to_transcript(
    archive, include_user=True, include_tool_calls=True, group_by_user=True
  )
  assert "## Prompt Index" in grouped
  assert "## Prompt 1: Build a PR review tool. With diffs." in grouped
  assert "### Turn `user-1111`" in grouped
  assert "### Turn `cont-2222`" in grouped
  assert "## Prompt 2: Fix intra-word highlights for पा०पा॰" in grouped
  assert "- **Turn**: `fup-3333`" in grouped


def test_filtering_and_list_prompts(tmp_path):
  extracted = _write_airsession(
    tmp_path / "extracted_session",
    {"title": "Demo Session"},
    _sample_events(),
    as_zip=False,
  )

  # Prompt index listing
  idx = session.list_airsession_prompts(extracted)
  assert "Prompt groups shown**: 2/2" in idx
  assert "1. `user-1111` (2 turns, 1 tools," in idx
  assert "2. `fup-3333` (1 turn, 0 tools," in idx

  # Regex prompt filter (case-insensitive)
  filtered_regex = session.airsession_to_transcript(
    extracted, include_user=True, group_by_user=True, prompt_filter="INTRA-WORD"
  )
  assert "Prompt 2:" in filtered_regex
  assert "Prompt 1:" not in filtered_regex
  assert "Switching to character granularity." in filtered_regex

  # Range filter on prompt groups
  filtered_range = session.airsession_to_transcript(
    extracted, include_user=True, group_by_user=True, turns="1"
  )
  assert "Prompt 1:" in filtered_range
  assert "Prompt 2:" not in filtered_range
  assert "Finishing background check." in filtered_range

  # Turn ID prefix filter
  filtered_tid = session.airsession_to_transcript(
    extracted, include_thoughts=True, include_agent=False, turn_ids=["cont-"]
  )
  assert "## Turn `cont-2222`" in filtered_tid
  assert "## Turn `user-1111`" not in filtered_tid
  assert "All checks passed." not in filtered_tid
