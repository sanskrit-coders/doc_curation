//! Port of `doc_curation.llm.session` (.airsession zip/JSONL parser and transcript formatter).

use fancy_regex::Regex as FRegex;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use zip::ZipArchive;

#[derive(Clone, Debug)]
struct Attachment {
  name: String,
  body: String,
}

#[derive(Clone, Debug)]
struct UserMsg {
  content: String,
  attachments: Vec<Attachment>,
  turn_id: Option<String>,
}

#[derive(Clone, Debug)]
struct ToolCall {
  title: String,
  kind: String,
  status: String,
  seq: i64,
  turn_id: Option<String>,
  locations: Vec<String>,
}

#[derive(Clone, Debug)]
struct Turn {
  index: usize,
  turn_id: String,
  user_msgs: Vec<UserMsg>,
  prompt_text: String,
  chunks: Vec<(i64, usize, String, String)>, // (seq, arrival_order, role, delta)
  tool_calls: Vec<ToolCall>,
}

#[derive(Clone, Debug)]
struct Unit {
  index: usize,
  prompt_text: String,
  turns: Vec<Turn>,
}

fn abspath_str(p: &Path) -> String {
  if p.is_absolute() {
    p.to_string_lossy().into_owned()
  } else if let Ok(cwd) = std::env::current_dir() {
    cwd.join(p).to_string_lossy().into_owned()
  } else {
    p.to_string_lossy().into_owned()
  }
}

fn parse_events_reader<R: Read>(reader: R) -> Result<Vec<Value>, String> {
  let br = BufReader::new(reader);
  let mut events = Vec::new();
  for line in br.lines() {
    let l = line.map_err(|e| format!("reading events.jsonl: {e}"))?;
    let t = l.trim();
    if !t.is_empty() {
      let v: Value = serde_json::from_str(t).map_err(|e| format!("invalid event JSON: {e}"))?;
      events.push(v);
    }
  }
  Ok(events)
}

fn load_airsession(session_path: &Path) -> Result<(Value, Vec<Value>), String> {
  if session_path.is_dir() {
    let m_raw = fs::read_to_string(session_path.join("manifest.json"))
      .map_err(|e| format!("reading manifest.json: {e}"))?;
    let manifest: Value =
      serde_json::from_str(&m_raw).map_err(|e| format!("parsing manifest.json: {e}"))?;
    let ef = File::open(session_path.join("events.jsonl"))
      .map_err(|e| format!("opening events.jsonl: {e}"))?;
    let events = parse_events_reader(ef)?;
    return Ok((manifest, events));
  }
  let file = File::open(session_path).map_err(|e| format!("opening archive: {e}"))?;
  let mut za = ZipArchive::new(file).map_err(|e| format!("invalid zip archive: {e}"))?;
  let manifest: Value = {
    let mf = za
      .by_name("manifest.json")
      .map_err(|e| format!("manifest.json missing in archive: {e}"))?;
    serde_json::from_reader(mf).map_err(|e| format!("parsing manifest.json: {e}"))?
  };
  let events = {
    let ef = za
      .by_name("events.jsonl")
      .map_err(|e| format!("events.jsonl missing in archive: {e}"))?;
    parse_events_reader(ef)?
  };
  Ok((manifest, events))
}

pub fn preview_text(text: &str, max_chars: usize) -> String {
  if text.is_empty() {
    return String::new();
  }
  let single: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
  let count = single.chars().count();
  if count <= max_chars {
    return single;
  }
  let take = max_chars.saturating_sub(1).max(1);
  let prefix: String = single.chars().take(take).collect();
  format!("{}…", prefix.trim_end())
}

pub fn parse_index_spec_str(spec: &str, max_index: usize) -> Result<Vec<usize>, String> {
  let mut selected = BTreeSet::new();
  for raw_part in spec.split(',') {
    let part = raw_part.trim();
    if part.is_empty() {
      continue;
    }
    if let Some((start_s, end_s)) = part.split_once('-') {
      let ss = start_s.trim();
      let es = end_s.trim();
      let start: usize = if ss.is_empty() {
        1
      } else {
        ss.parse().map_err(|_| format!("Invalid index '{ss}'"))?
      };
      let end: usize = if es.is_empty() {
        max_index
      } else {
        es.parse().map_err(|_| format!("Invalid index '{es}'"))?
      };
      if start > end {
        return Err(format!("Invalid range '{part}': start > end"));
      }
      let lo = start.max(1);
      let hi = max_index.min(end);
      for idx in lo..=hi {
        selected.insert(idx);
      }
    } else {
      let idx: usize = part.parse().map_err(|_| format!("Invalid index '{part}'"))?;
      if idx >= 1 && idx <= max_index {
        selected.insert(idx);
      }
    }
  }
  Ok(selected.into_iter().collect())
}

fn val_str(v: &Value, key: &str) -> String {
  v.get(key)
    .and_then(|x| x.as_str())
    .unwrap_or("")
    .to_string()
}

fn parse_attachments(arr: Option<&Vec<Value>>) -> Vec<Attachment> {
  let mut out = Vec::new();
  if let Some(items) = arr {
    for it in items {
      let name = it
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or("Attachment")
        .to_string();
      let body = it
        .get("body")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
      out.push(Attachment { name, body });
    }
  }
  out
}

fn extract_turns(events: &[Value]) -> Vec<Turn> {
  let mut user_msg_order: Vec<String> = Vec::new();
  let mut user_msgs: HashMap<String, UserMsg> = HashMap::new();
  let mut followup_msgs: HashMap<String, UserMsg> = HashMap::new();
  let mut chunks: HashMap<String, Vec<(i64, usize, String, String)>> = HashMap::new();
  let mut tool_calls: HashMap<String, ToolCall> = HashMap::new();
  let mut turn_order: Vec<String> = Vec::new();
  let mut seen_turns: HashSet<String> = HashSet::new();

  for (ev_idx, e) in events.iter().enumerate() {
    let turn_id = e.get("turnId").and_then(|x| x.as_str()).map(|s| s.to_string());
    if let Some(ref tid) = turn_id {
      if !tid.is_empty() && seen_turns.insert(tid.clone()) {
        turn_order.push(tid.clone());
      }
    }
    let etype = e.get("type").and_then(|x| x.as_str()).unwrap_or("");
    let payload = e.get("payload").unwrap_or(&Value::Null);

    if etype == "MessageDelta" && val_str(payload, "role") == "User" {
      if let Some(mid) = payload.get("messageId").and_then(|x| x.as_str()) {
        let entry = user_msgs.entry(mid.to_string()).or_insert_with(|| {
          user_msg_order.push(mid.to_string());
          UserMsg {
            content: String::new(),
            attachments: Vec::new(),
            turn_id: turn_id.clone(),
          }
        });
        if let Some(delta) = payload.get("contentDelta").and_then(|x| x.as_str()) {
          entry.content.push_str(delta);
        }
        if let Some(att) = payload.get("attachments").and_then(|x| x.as_array()) {
          if !att.is_empty() {
            entry.attachments = parse_attachments(Some(att));
          }
        }
      }
    } else if etype == "FollowUpQueueMutationApplied" {
      let sr = payload.get("sessionRequest").unwrap_or(&Value::Null);
      let gr = payload.get("guiRequest").unwrap_or(&Value::Null);
      let fid = sr
        .get("followUpQueueItemId")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
      let text = sr
        .get("text")
        .and_then(|x| x.as_str())
        .or_else(|| gr.get("text").and_then(|x| x.as_str()));
      if let (Some(fid), Some(txt)) = (fid, text) {
        if !fid.is_empty() {
          let att_arr = sr
            .get("attachments")
            .and_then(|x| x.as_array())
            .filter(|a| !a.is_empty())
            .or_else(|| gr.get("attachments").and_then(|x| x.as_array()));
          let mut attachments = parse_attachments(att_arr);
          let ctx_arr = sr
            .get("explicitContextItems")
            .and_then(|x| x.as_array())
            .filter(|a| !a.is_empty())
            .or_else(|| gr.get("explicitContextItems").and_then(|x| x.as_array()));
          if let Some(ctx) = ctx_arr {
            for item in ctx {
              let name = item
                .get("title")
                .and_then(|x| x.as_str())
                .or_else(|| item.get("rendererId").and_then(|x| x.as_str()))
                .unwrap_or("Context")
                .to_string();
              let body = item
                .get("body")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
              attachments.push(Attachment { name, body });
            }
          }
          followup_msgs.insert(
            fid.clone(),
            UserMsg {
              content: txt.to_string(),
              attachments,
              turn_id: Some(fid),
            },
          );
        }
      }
    } else if etype == "MessageChunk" {
      let role = val_str(payload, "role");
      if role == "Runtime" || role == "Agent" {
        if let Some(tid) = turn_id {
          let seq = e.get("seq").and_then(|x| x.as_i64()).unwrap_or(0);
          let delta = val_str(payload, "contentDelta");
          chunks.entry(tid).or_default().push((seq, ev_idx, role, delta));
        }
      }
    } else if etype == "ToolCallUpdated" {
      if let Some(tcid) = payload.get("toolCallId").and_then(|x| x.as_str()) {
        if tcid.is_empty() {
          continue;
        }
        let locs: Vec<String> = payload
          .get("locations")
          .and_then(|x| x.as_array())
          .map(|arr| {
            arr
              .iter()
              .filter_map(|l| l.get("path").and_then(|p| p.as_str()).filter(|p| !p.is_empty()).map(|s| s.to_string()))
              .collect()
          })
          .unwrap_or_default();
        if let Some(existing) = tool_calls.get_mut(tcid) {
          let st = val_str(payload, "status");
          if !st.is_empty() {
            existing.status = st;
          }
          let ti = val_str(payload, "title");
          if !ti.is_empty() {
            existing.title = ti;
          }
          if !locs.is_empty() {
            existing.locations = locs;
          }
        } else {
          tool_calls.insert(
            tcid.to_string(),
            ToolCall {
              title: val_str(payload, "title"),
              kind: val_str(payload, "kind"),
              status: val_str(payload, "status"),
              seq: e.get("seq").and_then(|x| x.as_i64()).unwrap_or(0),
              turn_id,
              locations: locs,
            },
          );
        }
      }
    }
  }

  let mut turns = Vec::with_capacity(turn_order.len());
  for (idx, tid) in turn_order.into_iter().enumerate() {
    let mut turn_user_msgs: Vec<UserMsg> = user_msg_order
      .iter()
      .filter_map(|mid| user_msgs.get(mid))
      .filter(|m| m.turn_id.as_deref() == Some(tid.as_str()))
      .cloned()
      .collect();
    if turn_user_msgs.is_empty() {
      if let Some(fm) = followup_msgs.get(&tid) {
        turn_user_msgs.push(fm.clone());
      }
    }
    let prompt_text = turn_user_msgs
      .iter()
      .map(|m| m.content.trim())
      .filter(|s| !s.is_empty())
      .collect::<Vec<_>>()
      .join("\n\n");
    let mut turn_chunks = chunks.remove(&tid).unwrap_or_default();
    turn_chunks.sort_by_key(|(seq, ord, _, _)| (*seq, *ord));
    let mut turn_tool_calls: Vec<ToolCall> = tool_calls
      .values()
      .filter(|tc| tc.turn_id.as_deref() == Some(tid.as_str()))
      .cloned()
      .collect();
    turn_tool_calls.sort_by_key(|tc| tc.seq);

    turns.push(Turn {
      index: idx + 1,
      turn_id: tid,
      user_msgs: turn_user_msgs,
      prompt_text,
      chunks: turn_chunks,
      tool_calls: turn_tool_calls,
    });
  }
  turns
}

fn to_units(turns: Vec<Turn>, group_by_user: bool) -> Vec<Unit> {
  if !group_by_user {
    return turns
      .into_iter()
      .map(|t| Unit {
        index: t.index,
        prompt_text: t.prompt_text.clone(),
        turns: vec![t],
      })
      .collect();
  }
  let mut groups: Vec<Unit> = Vec::new();
  for t in turns {
    if !t.prompt_text.is_empty() || groups.is_empty() {
      let idx = groups.len() + 1;
      groups.push(Unit {
        index: idx,
        prompt_text: t.prompt_text.clone(),
        turns: vec![t],
      });
    } else if let Some(last) = groups.last_mut() {
      last.turns.push(t);
    }
  }
  groups
}

fn match_turn_id(turn_id: &str, turn_ids: &[String]) -> bool {
  turn_ids
    .iter()
    .any(|tid| turn_id == tid || turn_id.starts_with(tid.as_str()))
}

fn filter_units(
  units: Vec<Unit>,
  is_grouped: bool,
  prompt_filter: Option<&str>,
  turn_ids: Option<&[String]>,
  selected_indices: Option<&[usize]>,
) -> Result<Vec<Unit>, String> {
  let sel_set: Option<HashSet<usize>> = selected_indices.map(|s| s.iter().copied().collect());
  let pat: Option<FRegex> = match prompt_filter {
    Some(p) if !p.is_empty() => Some(
      FRegex::new(&format!("(?i){p}"))
        .map_err(|e| format!("Invalid prompt_filter regex {p:?}: {e}"))?,
    ),
    _ => None,
  };

  let mut filtered = Vec::new();
  for mut unit in units {
    if let Some(ref set) = sel_set {
      if !set.contains(&unit.index) {
        continue;
      }
    }
    if let Some(ref re) = pat {
      if !re.is_match(&unit.prompt_text).unwrap_or(false) {
        continue;
      }
    }
    if let Some(tids) = turn_ids {
      if !tids.is_empty() {
        if is_grouped {
          let matching: Vec<Turn> = unit
            .turns
            .into_iter()
            .filter(|t| match_turn_id(&t.turn_id, tids))
            .collect();
          if matching.is_empty() {
            continue;
          }
          unit.turns = matching;
        } else if !match_turn_id(&unit.turns[0].turn_id, tids) {
          continue;
        }
      }
    }
    filtered.push(unit);
  }
  Ok(filtered)
}

fn format_index_lines(units: &[Unit], is_grouped: bool, max_preview_chars: usize) -> Vec<String> {
  let mut lines = Vec::with_capacity(units.len());
  for unit in units {
    let turn_count = unit.turns.len();
    let tool_count: usize = unit.turns.iter().map(|t| t.tool_calls.len()).sum();
    let thought_chars: usize = unit
      .turns
      .iter()
      .flat_map(|t| t.chunks.iter())
      .filter(|(_, _, role, _)| role == "Runtime")
      .map(|(_, _, _, delta)| delta.chars().count())
      .sum();
    let agent_chars: usize = unit
      .turns
      .iter()
      .flat_map(|t| t.chunks.iter())
      .filter(|(_, _, role, _)| role == "Agent")
      .map(|(_, _, _, delta)| delta.chars().count())
      .sum();
    let first_turn_id = unit
      .turns
      .first()
      .map(|t| t.turn_id.as_str())
      .unwrap_or("");
    let pv = preview_text(&unit.prompt_text, max_preview_chars);
    let preview = if pv.is_empty() { "(no user prompt)" } else { &pv };
    let mut parts: Vec<String> = Vec::new();
    if is_grouped {
      parts.push(format!(
        "{turn_count} turn{}",
        if turn_count != 1 { "s" } else { "" }
      ));
    }
    parts.push(format!("{tool_count} tools"));
    parts.push(format!("{thought_chars} thought chars"));
    if agent_chars > 0 {
      parts.push(format!("{agent_chars} agent chars"));
    }
    lines.push(format!(
      "{}. `{}` ({}) — {}",
      unit.index,
      first_turn_id,
      parts.join(", "),
      preview
    ));
  }
  lines
}

fn turn_has_visible_content(
  turn: &Turn,
  include_user: bool,
  include_tool_calls: bool,
  include_thoughts: bool,
  include_agent: bool,
) -> bool {
  if include_user && !turn.user_msgs.is_empty() {
    return true;
  }
  if include_tool_calls && !turn.tool_calls.is_empty() {
    return true;
  }
  turn.chunks.iter().any(|(_, _, role, _)| {
    (role == "Runtime" && include_thoughts) || (role == "Agent" && include_agent)
  })
}

fn render_turn_body(
  turn: &Turn,
  lines: &mut Vec<String>,
  include_user: bool,
  include_tool_calls: bool,
  include_thoughts: bool,
  include_agent: bool,
  heading_level: usize,
) {
  let prefix = "#".repeat(heading_level);
  if include_user {
    for msg in &turn.user_msgs {
      lines.push(format!("{prefix} User"));
      lines.push(String::new());
      lines.push(msg.content.clone());
      for att in &msg.attachments {
        lines.push(format!("\n> Attachment: {} - {}", att.name, att.body));
      }
      lines.push(String::new());
    }
  }
  if include_tool_calls && !turn.tool_calls.is_empty() {
    lines.push(format!("{prefix} Tool calls"));
    for tc in &turn.tool_calls {
      let loc = if tc.locations.is_empty() {
        String::new()
      } else {
        format!(" ({})", tc.locations.join(", "))
      };
      let line = format!("- [{}] {}: {}{}", tc.status, tc.kind, tc.title, loc);
      lines.push(line.trim_end().to_string());
    }
    lines.push(String::new());
  }

  let mut cur_role: Option<String> = None;
  let mut buf = String::new();
  let flush = |cur_role: &Option<String>, buf: &mut String, lines: &mut Vec<String>| {
    if let Some(ref role) = cur_role {
      let label = if role == "Runtime" {
        "Runtime thinking"
      } else {
        "Agent"
      };
      lines.push(format!("{prefix} {label}"));
      lines.push(String::new());
      lines.push(std::mem::take(buf));
      lines.push(String::new());
    }
  };
  for (_, _, role, delta) in &turn.chunks {
    if (role == "Runtime" && !include_thoughts) || (role == "Agent" && !include_agent) {
      continue;
    }
    if cur_role.as_deref() != Some(role.as_str()) {
      flush(&cur_role, &mut buf, lines);
      cur_role = Some(role.clone());
      buf.push_str(delta);
    } else {
      buf.push_str(delta);
    }
  }
  flush(&cur_role, &mut buf, lines);
}

pub fn list_airsession_prompts(
  session_path: &Path,
  group_by_user: bool,
  prompt_filter: Option<&str>,
  turn_ids: Option<&[String]>,
  turns_indices: Option<&[usize]>,
  max_preview_chars: usize,
) -> Result<String, String> {
  let (manifest, events) = load_airsession(session_path)?;
  let extracted = extract_turns(&events);
  let total_turns = extracted.len();
  let units = to_units(extracted, group_by_user);
  let total_units = units.len();
  let filtered = filter_units(units, group_by_user, prompt_filter, turn_ids, turns_indices)?;

  let title = manifest
    .get("title")
    .and_then(|x| x.as_str())
    .unwrap_or("Air Session");
  let mut lines = vec![
    format!("# {title} (Index)"),
    String::new(),
    format!("- **Source**: `{}`", abspath_str(session_path)),
  ];
  if let Some(proj) = manifest.get("projectPathPrefix").and_then(|x| x.as_str()) {
    if !proj.is_empty() {
      lines.push(format!("- **Project**: `{proj}`"));
    }
  }
  let kind_label = if group_by_user { "Prompt groups" } else { "Turns" };
  lines.push(format!(
    "- **Events**: {} | **Turns**: {} | **{} shown**: {}/{}",
    events.len(),
    total_turns,
    kind_label,
    filtered.len(),
    total_units
  ));
  lines.push(String::new());
  lines.extend(format_index_lines(&filtered, group_by_user, max_preview_chars));
  lines.push(String::new());
  Ok(lines.join("\n"))
}

#[allow(clippy::too_many_arguments)]
pub fn airsession_to_transcript(
  session_path: &Path,
  include_user: bool,
  include_tool_calls: bool,
  include_thoughts: bool,
  include_agent: bool,
  group_by_user: bool,
  prompt_filter: Option<&str>,
  turn_ids: Option<&[String]>,
  turns_indices: Option<&[usize]>,
  turns_filter_desc: Option<&str>,
  include_toc: Option<bool>,
) -> Result<String, String> {
  let (manifest, events) = load_airsession(session_path)?;
  let extracted = extract_turns(&events);
  let units = to_units(extracted, group_by_user);
  let total_units = units.len();
  let filtered = filter_units(units, group_by_user, prompt_filter, turn_ids, turns_indices)?;
  let show_toc = include_toc.unwrap_or(group_by_user);

  let title = manifest
    .get("title")
    .and_then(|x| x.as_str())
    .unwrap_or("Air Session");
  let mut lines = vec![
    format!("# {title}"),
    String::new(),
    format!("- **Source**: `{}`", abspath_str(session_path)),
  ];
  if let Some(proj) = manifest.get("projectPathPrefix").and_then(|x| x.as_str()) {
    if !proj.is_empty() {
      lines.push(format!("- **Project**: `{proj}`"));
    }
  }
  lines.push(format!("- **Events**: {}", events.len()));
  let mut included = Vec::new();
  if include_user {
    included.push("user messages");
  }
  if include_thoughts {
    included.push("Runtime thinking");
  }
  if include_agent {
    included.push("Agent messages");
  }
  if include_tool_calls {
    included.push("tool-call summaries");
  }
  lines.push(format!(
    "- **Included**: {}",
    if included.is_empty() {
      "nothing".to_string()
    } else {
      included.join(", ")
    }
  ));
  let has_turn_ids = turn_ids.map(|s| !s.is_empty()).unwrap_or(false);
  if prompt_filter.is_some() || has_turn_ids || turns_filter_desc.is_some() {
    let mut filter_desc = Vec::new();
    if let Some(td) = turns_filter_desc {
      filter_desc.push(format!("turns={td}"));
    }
    if let Some(pf) = prompt_filter {
      filter_desc.push(format!("prompt_filter=/{pf}/i"));
    }
    if let Some(tids) = turn_ids {
      if !tids.is_empty() {
        filter_desc.push(format!("turn_ids={tids:?}"));
      }
    }
    lines.push(format!(
      "- **Filter**: {} ({}/{} matched)",
      filter_desc.join(", "),
      filtered.len(),
      total_units
    ));
  }
  lines.push(String::new());

  if show_toc && !filtered.is_empty() {
    lines.push(if group_by_user {
      "## Prompt Index".to_string()
    } else {
      "## Turn Index".to_string()
    });
    lines.push(String::new());
    lines.extend(format_index_lines(&filtered, group_by_user, 120));
    lines.push(String::new());
  }

  if group_by_user {
    for group in &filtered {
      let visible_turns: Vec<&Turn> = group
        .turns
        .iter()
        .filter(|t| {
          turn_has_visible_content(
            t,
            include_user,
            include_tool_calls,
            include_thoughts,
            include_agent,
          )
        })
        .collect();
      if visible_turns.is_empty() {
        continue;
      }
      let pv = preview_text(&group.prompt_text, 100);
      let preview = if pv.is_empty() { "(no user prompt)" } else { &pv };
      lines.push(format!("## Prompt {}: {preview}", group.index));
      lines.push(String::new());
      if visible_turns.len() == 1 {
        let t = visible_turns[0];
        lines.push(format!("- **Turn**: `{}`", t.turn_id));
        lines.push(String::new());
        render_turn_body(
          t,
          &mut lines,
          include_user,
          include_tool_calls,
          include_thoughts,
          include_agent,
          3,
        );
      } else {
        for t in visible_turns {
          lines.push(format!("### Turn `{}`", t.turn_id));
          lines.push(String::new());
          render_turn_body(
            t,
            &mut lines,
            include_user,
            include_tool_calls,
            include_thoughts,
            include_agent,
            4,
          );
        }
      }
    }
  } else {
    for unit in &filtered {
      let turn = &unit.turns[0];
      if !turn_has_visible_content(
        turn,
        include_user,
        include_tool_calls,
        include_thoughts,
        include_agent,
      ) {
        continue;
      }
      lines.push(format!("## Turn `{}`", turn.turn_id));
      lines.push(String::new());
      render_turn_body(
        turn,
        &mut lines,
        include_user,
        include_tool_calls,
        include_thoughts,
        include_agent,
        3,
      );
    }
  }

  Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_parse_index_spec_str() {
    assert_eq!(parse_index_spec_str("1,3-5", 10).unwrap(), vec![1, 3, 4, 5]);
    assert_eq!(parse_index_spec_str("-2,9-", 10).unwrap(), vec![1, 2, 9, 10]);
    assert!(parse_index_spec_str("5-2", 10).is_err());
  }

  fn sample_events_jsonl() -> String {
    let events = vec![
      serde_json::json!({"seq": 1, "turnId": "user-1111", "type": "MessageDelta",
        "payload": {"messageId": "m1", "role": "User", "contentDelta": "Build a PR review tool.\nWith diffs."}}),
      serde_json::json!({"seq": 2, "turnId": "user-1111", "type": "MessageChunk",
        "payload": {"role": "Runtime", "contentDelta": "Planning architecture."}}),
      serde_json::json!({"seq": 3, "turnId": "user-1111", "type": "ToolCallUpdated",
        "payload": {"toolCallId": "tc1", "kind": "read", "title": "Read file", "status": "completed",
                    "locations": [{"path": "foo.py"}]}}),
      serde_json::json!({"seq": 4, "turnId": "user-1111", "type": "MessageChunk",
        "payload": {"role": "Agent", "contentDelta": "Created initial tool."}}),
      serde_json::json!({"seq": 5, "turnId": "cont-2222", "type": "MessageChunk",
        "payload": {"role": "Runtime", "contentDelta": "Finishing background check."}}),
      serde_json::json!({"seq": 6, "turnId": "cont-2222", "type": "MessageChunk",
        "payload": {"role": "Agent", "contentDelta": "All checks passed."}}),
      serde_json::json!({"seq": 7, "turnId": serde_json::Value::Null, "type": "FollowUpQueueMutationApplied",
        "payload": {"mutation": "ITEM_ACCEPTED",
          "sessionRequest": {"followUpQueueItemId": "fup-3333", "text": "Fix intra-word highlights"}}}),
      serde_json::json!({"seq": 8, "turnId": serde_json::Value::Null, "type": "FollowUpQueueMutationApplied",
        "payload": {"mutation": "ITEMS_MERGED",
          "sessionRequest": {"followUpQueueItemId": "fup-3333",
            "text": "Fix intra-word highlights for पा०पा॰",
            "explicitContextItems": [{"title": "shot.png", "body": "/tmp/shot.png"}]}}}),
      serde_json::json!({"seq": 9, "turnId": "fup-3333", "type": "MessageChunk",
        "payload": {"role": "Runtime", "contentDelta": "Switching to character granularity."}}),
      serde_json::json!({"seq": 10, "turnId": "fup-3333", "type": "MessageChunk",
        "payload": {"role": "Agent", "contentDelta": "Fixed intra-word diffing."}}),
    ];
    events.into_iter().map(|v| v.to_string()).collect::<Vec<_>>().join("\n") + "\n"
  }

  #[test]
  fn test_followup_recovery_and_filtering() {
    let tmp = tempfile::tempdir().unwrap();
    let sess_dir = tmp.path().join("extracted_session");
    fs::create_dir_all(&sess_dir).unwrap();
    fs::write(
      sess_dir.join("manifest.json"),
      r#"{"title": "Demo Session", "projectPathPrefix": "/proj"}"#,
    )
    .unwrap();
    fs::write(sess_dir.join("events.jsonl"), sample_events_jsonl()).unwrap();
    let path_str = sess_dir.to_string_lossy().into_owned();

    let ungrouped = airsession_to_transcript(
      &sess_dir, true, true, true, true, false, None, None, None, None, None,
    )
    .unwrap();
    assert!(ungrouped.contains("## Turn `user-1111`"));
    assert!(ungrouped.contains("## Turn `cont-2222`"));
    assert!(ungrouped.contains("## Turn `fup-3333`"));
    assert!(ungrouped.contains("Fix intra-word highlights for पा०पा॰"));
    assert!(ungrouped.contains("> Attachment: shot.png - /tmp/shot.png"));

    let grouped = airsession_to_transcript(
      &sess_dir, true, true, true, true, true, None, None, None, None, None,
    )
    .unwrap();
    assert!(grouped.contains("## Prompt Index"));
    assert!(grouped.contains("## Prompt 1: Build a PR review tool. With diffs."));
    assert!(grouped.contains("### Turn `user-1111`"));
    assert!(grouped.contains("### Turn `cont-2222`"));
    assert!(grouped.contains("## Prompt 2: Fix intra-word highlights for पा०पा॰"));

    let idx = list_airsession_prompts(&sess_dir, true, None, None, None, 120).unwrap();
    assert!(idx.contains("Prompt groups shown**: 2/2"));

    let filtered_regex = airsession_to_transcript(
      &sess_dir, true, false, true, true, true, Some("INTRA-WORD"), None, None, None, None,
    )
    .unwrap();
    assert!(filtered_regex.contains("Prompt 2:"));
    assert!(!filtered_regex.contains("Prompt 1:"));
    assert!(filtered_regex.contains("Switching to character granularity."));

    let tids = vec!["cont-".to_string()];
    let filtered_tid = airsession_to_transcript(
      &sess_dir, false, false, true, false, false, None, Some(&tids), None, None, None,
    )
    .unwrap();
    assert!(filtered_tid.contains("## Turn `cont-2222`"));
    assert!(!filtered_tid.contains("## Turn `user-1111`"));
    assert!(!filtered_tid.contains("All checks passed."));
  }
}
