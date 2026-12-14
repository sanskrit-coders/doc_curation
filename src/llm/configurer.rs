//! Port of `doc_curation.llm.configurer.{adapters,common,sync}` pure frontmatter,
//! agent/command validation, per-harness conversion, and file sync logic.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const ANTIGRAVITY_TOOLS: &[&str] = &[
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
];

pub const MUSE_PASSTHROUGH_KEYS: &[&str] = &["model", "effort", "tools", "disallowedTools"];

#[derive(Clone, Debug)]
pub struct Agent {
  pub name: String,
  pub description: String,
  pub frontmatter: String,
  pub body: String,
  pub source: String,
}

#[derive(Clone, Debug)]
pub struct Command {
  pub name: String,
  pub description: String,
  pub frontmatter: String,
  pub body: String,
  pub source: String,
}

fn frontmatter_re() -> &'static FRegex {
  static R: OnceLock<FRegex> = OnceLock::new();
  R.get_or_init(|| FRegex::new(r"(?s)^---\r?\n(.*?)\r?\n---\r?\n?(.*)$").unwrap())
}

fn agent_name_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"^[a-z]+(?:-[a-z]+)*$").unwrap())
}

fn command_name_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"^[a-z0-9]+(?:[-_][a-z0-9]+)*$").unwrap())
}

pub fn split_frontmatter(text: &str, source: &str) -> Result<(String, String), String> {
  let caps = frontmatter_re()
    .captures(text)
    .ok()
    .flatten()
    .ok_or_else(|| format!("{source} has no YAML frontmatter"))?;
  Ok((
    caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string(),
    caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string(),
  ))
}

pub fn frontmatter_value(frontmatter: &str, key: &str) -> Option<String> {
  let pat = format!(r"(?m)^{}:\s*(.*?)\s*$", regex::escape(key));
  let re = Regex::new(&pat).ok()?;
  let caps = re.captures(frontmatter)?;
  Some(caps.get(1)?.as_str().trim().to_string())
}

pub fn load_agent(source: &Path) -> Result<Agent, String> {
  let src_str = source.to_string_lossy().into_owned();
  let raw = fs::read_to_string(source).map_err(|e| format!("reading {src_str}: {e}"))?;
  let (frontmatter, body) = split_frontmatter(&raw, &src_str)?;
  let name = frontmatter_value(&frontmatter, "name").unwrap_or_default();
  let description = frontmatter_value(&frontmatter, "description").unwrap_or_default();
  if name.is_empty() || description.is_empty() {
    return Err(format!("{src_str} must define name and description"));
  }
  if !agent_name_re().is_match(&name) {
    return Err(format!(
      "{src_str}: name {name:?} is invalid (use lowercase words separated by single hyphens)"
    ));
  }
  Ok(Agent {
    name,
    description,
    frontmatter,
    body,
    source: src_str,
  })
}

pub fn load_command(source: &Path) -> Result<Command, String> {
  let src_str = source.to_string_lossy().into_owned();
  let raw = fs::read_to_string(source).map_err(|e| format!("reading {src_str}: {e}"))?;
  let (frontmatter, body) = split_frontmatter(&raw, &src_str)?;
  let description = frontmatter_value(&frontmatter, "description").unwrap_or_default();
  if description.is_empty() {
    return Err(format!("{src_str} must define description"));
  }
  let name = source
    .file_stem()
    .and_then(|s| s.to_str())
    .unwrap_or("")
    .to_string();
  if !command_name_re().is_match(&name) {
    return Err(format!(
      "{src_str}: name {name:?} is invalid (use lowercase words separated by hyphens or underscores)"
    ));
  }
  Ok(Command {
    name,
    description,
    frontmatter,
    body,
    source: src_str,
  })
}

pub fn to_copilot(agent: &Agent) -> String {
  format!(
    "---\nname: {}\ndescription: >-\n  {}\n---\n{}",
    agent.name, agent.description, agent.body
  )
}

pub fn to_antigravity(agent: &Agent, home: &str) -> String {
  static TOOLS_RE: OnceLock<Regex> = OnceLock::new();
  let tools_re = TOOLS_RE.get_or_init(|| Regex::new(r"(?m)^tools\s*:").unwrap());
  let frontmatter = if !tools_re.is_match(&agent.frontmatter) {
    let mut tools_yaml = String::from("tools:\n");
    for tool in ANTIGRAVITY_TOOLS {
      tools_yaml.push_str(&format!("  - {tool}\n"));
    }
    format!("{}\n{}", agent.frontmatter.trim_end_matches('\n'), tools_yaml)
  } else {
    agent.frontmatter.clone()
  };
  let body = agent.body.replace("](~/", &format!("]({home}/"));
  format!("---\n{frontmatter}---\n{body}")
}

pub fn to_kilo(agent: &Agent) -> String {
  let mode_raw = frontmatter_value(&agent.frontmatter, "mode").unwrap_or_else(|| "subagent".to_string());
  let mode = match mode_raw.as_str() {
    "primary" | "subagent" | "all" => mode_raw.as_str(),
    _ => "subagent",
  };
  format!(
    "---\ndescription: {}\nmode: {mode}\n---\n\n{}",
    agent.description, agent.body
  )
}

pub fn to_vibe(agent: &Agent) -> String {
  format!(
    "description = \"\"\"{}\"\"\"\nagent_type = 'subagent'\ninstructions = '''\n{}\n'''\n",
    agent.description,
    agent.body.trim()
  )
}

pub fn to_muse(agent: &Agent) -> String {
  let mut lines = vec![
    format!("name: {}", agent.name),
    format!("description: {}", agent.description),
  ];
  for &key in MUSE_PASSTHROUGH_KEYS {
    if let Some(value) = frontmatter_value(&agent.frontmatter, key) {
      if !value.is_empty() {
        lines.push(format!("{key}: {value}"));
      }
    }
  }
  format!(
    "---\n{}\n---\n\n{}\n",
    lines.join("\n"),
    agent.body.trim()
  )
}

pub fn command_to_toml(name: &str, description: &str, body: &str) -> String {
  let gemini_body = body.trim().replace("$ARGUMENTS", "{{args}}");
  format!(
    "name = \"{name}\"\ndescription = \"\"\"{description}\"\"\"\nprompt = \"\"\"\n{gemini_body}\n\"\"\"\n"
  )
}

pub fn write_text_if_changed(path: &Path, text: &str, dry_run: bool) -> Result<bool, String> {
  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
  }
  if path.exists() {
    if let Ok(cur) = fs::read_to_string(path) {
      if cur == text {
        return Ok(false);
      }
    }
  }
  if !dry_run {
    fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))?;
  }
  Ok(true)
}

fn sorted_files_with_ext(dir: &Path, ext_without_dot: &str) -> Result<Vec<PathBuf>, String> {
  let mut files = Vec::new();
  if !dir.is_dir() {
    return Ok(files);
  }
  for entry in fs::read_dir(dir).map_err(|e| format!("readdir {}: {e}", dir.display()))? {
    let entry = entry.map_err(|e| format!("readdir entry: {e}"))?;
    let p = entry.path();
    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
      if ext == ext_without_dot {
        files.push(p);
      }
    }
  }
  files.sort();
  Ok(files)
}

pub fn sync_agents_harness(
  source_dir: &Path,
  dest_dir: &Path,
  harness: &str,
  home: &str,
  dry_run: bool,
) -> Result<Vec<String>, String> {
  let suffix = match harness {
    "copilot" => ".agent.md",
    "vibe" => ".toml",
    _ => ".md",
  };
  let mut written = Vec::new();
  for source in sorted_files_with_ext(source_dir, "md")? {
    let fname = source.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if fname.starts_with('_') {
      continue;
    }
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let agent = load_agent(&source)?;
    let converted = match harness {
      "antigravity" => to_antigravity(&agent, home),
      "copilot" => to_copilot(&agent),
      "kilo" => to_kilo(&agent),
      "vibe" => to_vibe(&agent),
      "muse" => to_muse(&agent),
      _ => return Err(format!("Unknown harness: {harness}")),
    };
    let dest_name = format!("{stem}{suffix}");
    write_text_if_changed(&dest_dir.join(&dest_name), &converted, dry_run)?;
    written.push(dest_name);
  }

  if dest_dir.is_dir() {
    for entry in fs::read_dir(dest_dir).map_err(|e| format!("readdir {}: {e}", dest_dir.display()))? {
      let entry = entry.map_err(|e| format!("readdir entry: {e}"))?;
      let p = entry.path();
      if !p.is_file() {
        continue;
      }
      let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
      if fname.ends_with(suffix) && !fname.starts_with('_') && !written.iter().any(|w| w == fname) {
        if !dry_run {
          fs::remove_file(&p).map_err(|e| format!("unlink {}: {e}", p.display()))?;
        }
      }
    }
  }
  Ok(written)
}

pub fn sync_gemini_commands(
  commands_dir: &Path,
  dest_dir: &Path,
  dry_run: bool,
) -> Result<Vec<String>, String> {
  let mut written = Vec::new();
  for source in sorted_files_with_ext(commands_dir, "md")? {
    let fname = source.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if fname.starts_with('_') {
      continue;
    }
    let cmd = load_command(&source)?;
    let dest_name = format!("{}.toml", cmd.name);
    let toml_txt = command_to_toml(&cmd.name, &cmd.description, &cmd.body);
    write_text_if_changed(&dest_dir.join(&dest_name), &toml_txt, dry_run)?;
    written.push(dest_name);
  }

  if dest_dir.is_dir() {
    for p in sorted_files_with_ext(dest_dir, "toml")? {
      if !p.is_file() {
        continue;
      }
      let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
      if !written.iter().any(|w| w == fname) {
        if !dry_run {
          fs::remove_file(&p).map_err(|e| format!("unlink {}: {e}", p.display()))?;
        }
      }
    }
  }
  Ok(written)
}

pub fn mirror_files_ext(
  source_dir: &Path,
  dest_dir: &Path,
  ext_without_dot: &str,
  dry_run: bool,
) -> Result<Vec<String>, String> {
  let mut written = Vec::new();
  for source in sorted_files_with_ext(source_dir, ext_without_dot)? {
    let fname = source.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if fname.starts_with('_') {
      continue;
    }
    let content =
      fs::read_to_string(&source).map_err(|e| format!("reading {}: {e}", source.display()))?;
    write_text_if_changed(&dest_dir.join(fname), &content, dry_run)?;
    written.push(fname.to_string());
  }

  if dest_dir.is_dir() {
    for p in sorted_files_with_ext(dest_dir, ext_without_dot)? {
      if !p.is_file() {
        continue;
      }
      let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
      if !fname.starts_with('_') && !written.iter().any(|w| w == fname) {
        if !dry_run {
          fs::remove_file(&p).map_err(|e| format!("unlink {}: {e}", p.display()))?;
        }
      }
    }
  }
  Ok(written)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_frontmatter_and_adapters() {
    let raw = "---\nname: my-agent\ndescription: Does things\nmode: primary\n---\nSee [doc](~/foo.md)\n";
    let (fm, body) = split_frontmatter(raw, "test.md").unwrap();
    assert_eq!(frontmatter_value(&fm, "name").as_deref(), Some("my-agent"));
    let agent = Agent {
      name: "my-agent".into(),
      description: "Does things".into(),
      frontmatter: fm,
      body,
      source: "test.md".into(),
    };
    assert!(to_antigravity(&agent, "/home/u").contains("](/home/u/foo.md)"));
    assert!(to_copilot(&agent).contains("name: my-agent"));
    assert!(to_kilo(&agent).contains("mode: primary"));
    assert!(to_vibe(&agent).contains("agent_type = 'subagent'"));
    assert!(!to_muse(&agent).contains("mode:"));
    assert!(command_to_toml("cmd", "desc", "run $ARGUMENTS").contains("{{args}}"));
  }
}
