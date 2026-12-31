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

pub fn default_data_dir() -> PathBuf {
  if let Ok(env_d) = std::env::var("DOC_CURATION_CONFIGURER_DATA_DIR") {
    let p = PathBuf::from(env_d);
    if p.is_dir() {
      return p;
    }
  }
  let manifest_cand = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("doc_curation/llm/configurer/data");
  if manifest_cand.is_dir() {
    return manifest_cand;
  }
  PathBuf::from("doc_curation/llm/configurer/data")
}

pub fn default_private_skills_root() -> PathBuf {
  let raw = std::env::var("DOC_CURATION_PRIVATE_SKILLS_ROOT")
    .unwrap_or_else(|_| "~/gitland/vishvAsa/rahaShTippanyaH/static/opencode/skills".to_string());
  PathBuf::from(crate::hugo_site::expanduser(&raw))
}

pub fn private_skill_dirs(root: &Path) -> std::collections::BTreeMap<String, PathBuf> {
  let mut map = std::collections::BTreeMap::new();
  if !root.is_dir() {
    return map;
  }
  if let Ok(rd) = fs::read_dir(root) {
    for entry in rd.flatten() {
      let p = entry.path();
      if p.is_dir() && p.join("SKILL.md").is_file() {
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
          map.insert(name.to_string(), p);
        }
      }
    }
  }
  map
}

fn expand_home(p: &str) -> PathBuf {
  PathBuf::from(crate::hugo_site::expanduser(p))
}

fn user_config_dir() -> PathBuf {
  if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
    if !xdg.is_empty() {
      return PathBuf::from(xdg);
    }
  }
  expand_home("~/.config")
}

fn relpath(target: &Path, start_dir: &Path) -> PathBuf {
  let target_abs = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
  let start_abs = fs::canonicalize(start_dir).unwrap_or_else(|_| start_dir.to_path_buf());
  let t_comps: Vec<_> = target_abs.components().collect();
  let s_comps: Vec<_> = start_abs.components().collect();
  let mut common = 0usize;
  while common < t_comps.len() && common < s_comps.len() && t_comps[common] == s_comps[common] {
    common += 1;
  }
  let mut out = PathBuf::new();
  for _ in common..s_comps.len() {
    out.push("..");
  }
  for c in &t_comps[common..] {
    out.push(c.as_os_str());
  }
  if out.as_os_str().is_empty() {
    out.push(".");
  }
  out
}

pub fn managed_links(data_dir: &Path) -> Vec<(PathBuf, PathBuf)> {
  let ca = data_dir.join("opencode/AGENTS.md");
  let cad = data_dir.join("opencode/agents");
  let cs = data_dir.join("opencode/skills");
  let cc = data_dir.join("opencode/commands");
  vec![
    (expand_home("~/.config/opencode/AGENTS.md"), ca.clone()),
    (expand_home("~/.config/opencode/agents"), cad.clone()),
    (expand_home("~/.config/opencode/skills"), cs.clone()),
    (expand_home("~/.config/opencode/commands"), cc.clone()),
    (expand_home("~/.config/muse/AGENTS.md"), ca.clone()),
    (expand_home("~/.config/muse/skills"), cs.clone()),
    (expand_home("~/.config/kilo/AGENTS.md"), ca.clone()),
    (expand_home("~/.config/kilo/agents"), cad.clone()),
    (expand_home("~/.config/kilo/commands"), cc.clone()),
    (expand_home("~/.kilo/skills"), cs.clone()),
    (expand_home("~/.kilo/commands"), cc.clone()),
    (expand_home("~/.kilocode/AGENTS.md"), ca.clone()),
    (expand_home("~/.kilocode/agents"), cad),
    (expand_home("~/.kilocode/commands"), cc),
    (expand_home("~/.kilocode/skills"), cs.clone()),
    (expand_home("~/.vibe/AGENTS.md"), ca.clone()),
    (expand_home("~/.vibe/agents"), data_dir.join("vibe/agents")),
    (expand_home("~/.vibe/skills"), cs.clone()),
    (expand_home("~/.copilot/copilot-instructions.md"), ca.clone()),
    (expand_home("~/.copilot/agents"), data_dir.join("copilot/agents")),
    (expand_home("~/.gemini/config/AGENTS.md"), ca),
    (expand_home("~/.gemini/config/agents"), data_dir.join("antigravity/agents")),
    (expand_home("~/.gemini/config/skills"), cs.clone()),
    (expand_home("~/.gemini/commands"), data_dir.join("antigravity/commands")),
    (expand_home("~/.agents/skills"), cs),
  ]
}

fn is_symlink(p: &Path) -> bool {
  fs::symlink_metadata(p)
    .map(|m| m.file_type().is_symlink())
    .unwrap_or(false)
}

#[cfg(unix)]
fn create_symlink(target: &Path, link: &Path) -> Result<(), String> {
  std::os::unix::fs::symlink(target, link)
    .map_err(|e| format!("symlink {} -> {}: {e}", link.display(), target.display()))
}

#[cfg(not(unix))]
fn create_symlink(target: &Path, link: &Path) -> Result<(), String> {
  let _ = (target, link);
  Err("symlinks only supported on unix".to_string())
}

pub fn update_private_symlink(link: &Path, target: &Path, dry_run: bool) -> Result<&'static str, String> {
  if is_symlink(link) {
    let resolved_link = fs::canonicalize(link).ok();
    let resolved_target = fs::canonicalize(target).ok();
    if resolved_link.is_some() && resolved_link == resolved_target {
      return Ok("unchanged");
    }
    if !dry_run {
      fs::remove_file(link).map_err(|e| e.to_string())?;
      let parent = link.parent().unwrap_or_else(|| Path::new("."));
      create_symlink(&relpath(target, parent), link)?;
    }
    return Ok("updated");
  }
  if link.exists() {
    eprintln!("  conflict: {} exists and is not a symlink; leaving it alone", link.display());
    return Ok("conflict");
  }
  if !dry_run {
    let parent = link.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    create_symlink(&relpath(target, parent), link)?;
  }
  Ok("created")
}

pub fn update_managed_symlink(link: &Path, target: &Path, dry_run: bool) -> Result<&'static str, String> {
  if !target.exists() {
    eprintln!("  warning: target is missing: {}", target.display());
  }
  if is_symlink(link) {
    if fs::read_link(link).ok().as_deref() == Some(target) {
      return Ok("unchanged");
    }
    if !dry_run {
      fs::remove_file(link).map_err(|e| e.to_string())?;
      create_symlink(target, link)?;
    }
    return Ok("updated");
  }
  if link.exists() {
    eprintln!("  conflict: {} exists and is not a symlink; leaving it alone", link.display());
    return Ok("conflict");
  }
  if !dry_run {
    if let Some(parent) = link.parent() {
      fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    create_symlink(target, link)?;
  }
  Ok("created")
}

pub fn run_symlinks(
  data_dir: Option<&Path>,
  private_root: Option<&Path>,
  dry_run: bool,
  prune: bool,
) -> Result<(), String> {
  let ddir = data_dir.map(PathBuf::from).unwrap_or_else(default_data_dir);
  let proot = private_root
    .map(PathBuf::from)
    .unwrap_or_else(default_private_skills_root);
  let links = managed_links(&ddir);
  let mut conflicts = 0usize;

  for (link, target) in &links {
    let status = update_managed_symlink(link, target, dry_run)?;
    if status == "conflict" {
      conflicts += 1;
    }
    if status != "unchanged" {
      let pref = if dry_run { "would " } else { "" };
      println!("  {pref}{status}: {} -> {}", link.display(), target.display());
    }
  }

  let canonical_skills = ddir.join("opencode/skills");
  for (name, target) in private_skill_dirs(&proot) {
    let smd = target.join("SKILL.md");
    if let Ok(txt) = fs::read_to_string(&smd) {
      if let Ok((fm, _)) = split_frontmatter(&txt, &smd.to_string_lossy()) {
        if frontmatter_value(&fm, "name").as_deref() != Some(name.as_str()) {
          eprintln!("  warning: {}: frontmatter name mismatch for {name}", smd.display());
        }
      }
    }
    let link = canonical_skills.join(&name);
    let status = update_private_symlink(&link, &target, dry_run)?;
    if status == "conflict" {
      conflicts += 1;
    }
    if status != "unchanged" {
      let pref = if dry_run { "would " } else { "" };
      println!("  {pref}{status} (private): {} -> {}", link.display(), target.display());
    }
  }

  if prune {
    let managed_set: std::collections::HashSet<PathBuf> =
      links.iter().map(|(l, _)| l.clone()).collect();
    let watched_dirs: std::collections::BTreeSet<PathBuf> = links
      .iter()
      .filter_map(|(l, _)| l.parent().map(PathBuf::from))
      .collect();
    let data_resolved = fs::canonicalize(&ddir).unwrap_or_else(|_| ddir.clone());
    for watched in watched_dirs {
      if !watched.is_dir() {
        continue;
      }
      if let Ok(rd) = fs::read_dir(&watched) {
        for entry in rd.flatten() {
          let p = entry.path();
          if managed_set.contains(&p) || !is_symlink(&p) {
            continue;
          }
          if let Ok(rl) = fs::read_link(&p) {
            let joined = p.parent().unwrap_or_else(|| Path::new(".")).join(rl);
            let res = fs::canonicalize(&joined).unwrap_or(joined);
            if res == data_resolved || res.starts_with(&data_resolved) {
              println!(
                "  {}: {}",
                if dry_run { "would prune" } else { "pruned" },
                p.display()
              );
              if !dry_run {
                let _ = fs::remove_file(&p);
              }
            }
          }
        }
      }
    }
  }

  let missing = links.iter().filter(|(_, t)| !t.exists()).count();
  if conflicts > 0 || missing > 0 {
    return Err(format!("{conflicts} conflicts, {missing} missing canonical targets"));
  }
  Ok(())
}

pub const STALE_SKILL_IDS: &[&str] = &["commentary_translation", "session-attribution", "upavishvAsa"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillIssue {
  pub file: PathBuf,
  pub line: Option<usize>,
  pub kind: &'static str,
  pub message: String,
}

fn deep_nesting_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"^ {4,}(?:[-*]|[0-9]+\.) ").unwrap())
}

fn fence_prefix(trimmed: &str) -> Option<char> {
  if trimmed.starts_with("```") {
    Some('`')
  } else if trimmed.starts_with("~~~") {
    Some('~')
  } else {
    None
  }
}

fn skill_id_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap())
}

fn credential_path_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(
      r"(?i)(?:kunchikA|tokens\.toml|[a-z0-9_]*tokens\.json|ocr_app_oauth\.json|yt_access_token\.json|client_secret\.json|antigravity-accounts\.json|\.config/(?:money|misc-rust|internetarchive)\b|\.kaggle/(?:access_token|kaggle\.json)\b|telegram\.session|\.yt_cookies\.local|\b(?:dhan|cas|simplefin|teller)\.env\b|\bia(?:_vishvas_vasuki)?\.ini\b)",
    )
    .unwrap()
  })
}

fn non_primary_gmail_re() -> &'static Regex {
  static R: OnceLock<Regex> = OnceLock::new();
  R.get_or_init(|| {
    Regex::new(r"(?i)(?:[a-z0-9._%+-]+@gmail\.com|chrome-agent\s+--account\b|google-chrome-agent-[a-z0-9_-]+)").unwrap()
  })
}

pub fn check_skill_file(
  skill_dir_name: &str,
  skill_md: &Path,
  max_line_len: usize,
  max_desc_len: usize,
  stale_ids: &[&str],
) -> Vec<SkillIssue> {
  check_skill_file_with_privacy(skill_dir_name, skill_md, max_line_len, max_desc_len, stale_ids, false)
}

pub fn check_skill_file_with_privacy(
  skill_dir_name: &str,
  skill_md: &Path,
  max_line_len: usize,
  max_desc_len: usize,
  stale_ids: &[&str],
  is_private: bool,
) -> Vec<SkillIssue> {
  let mut issues = Vec::new();
  if !skill_id_re().is_match(skill_dir_name) || skill_dir_name.chars().count() > 64 {
    issues.push(SkillIssue {
      file: skill_md.to_path_buf(),
      line: None,
      kind: "skill_id",
      message: format!(
        "skill id {skill_dir_name:?} must match ^[a-z0-9]+(-[a-z0-9]+)*$ and be <= 64 chars"
      ),
    });
  }
  let raw = match fs::read_to_string(skill_md) {
    Ok(s) => s,
    Err(e) => {
      issues.push(SkillIssue {
        file: skill_md.to_path_buf(),
        line: None,
        kind: "read_error",
        message: format!("failed to read {}: {e}", skill_md.display()),
      });
      return issues;
    }
  };

  let src = skill_md.to_string_lossy().into_owned();
  let (fm_text, body) = match split_frontmatter(&raw, &src) {
    Ok(parts) => parts,
    Err(e) => {
      issues.push(SkillIssue {
        file: skill_md.to_path_buf(),
        line: Some(1),
        kind: "frontmatter",
        message: e,
      });
      return issues;
    }
  };

  match serde_yaml::from_str::<serde_yaml::Value>(&fm_text) {
    Ok(serde_yaml::Value::Mapping(map)) => {
      let name = map
        .get(serde_yaml::Value::String("name".into()))
        .and_then(|v| v.as_str())
        .unwrap_or("");
      if name != skill_dir_name {
        issues.push(SkillIssue {
          file: skill_md.to_path_buf(),
          line: Some(1),
          kind: "frontmatter_name",
          message: format!("frontmatter name {name:?} != directory {skill_dir_name:?}"),
        });
      }
      let desc = map
        .get(serde_yaml::Value::String("description".into()))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
      if desc.is_empty() {
        issues.push(SkillIssue {
          file: skill_md.to_path_buf(),
          line: Some(1),
          kind: "frontmatter_description",
          message: "frontmatter description is empty".to_string(),
        });
      } else {
        let dlen = desc.chars().count();
        if dlen > max_desc_len {
          issues.push(SkillIssue {
            file: skill_md.to_path_buf(),
            line: Some(1),
            kind: "frontmatter_description",
            message: format!("description length {dlen} > {max_desc_len} chars"),
          });
        }
      }
    }
    Ok(_) => issues.push(SkillIssue {
      file: skill_md.to_path_buf(),
      line: Some(1),
      kind: "frontmatter",
      message: "frontmatter is not a YAML mapping".to_string(),
    }),
    Err(e) => issues.push(SkillIssue {
      file: skill_md.to_path_buf(),
      line: Some(1),
      kind: "frontmatter",
      message: format!("invalid YAML frontmatter: {e}"),
    }),
  }

  let body_start_offset = raw.len().saturating_sub(body.len());
  let body_start_line = raw[..body_start_offset].matches('\n').count() + 1;
  let mut active_fence: Option<char> = None;

  for (idx, line) in body.lines().enumerate() {
    let ln = body_start_line + idx;
    let trimmed = line.trim_start();
    if let Some(fc) = active_fence {
      if let Some(c) = fence_prefix(trimmed) {
        if c == fc {
          active_fence = None;
        }
      }
    } else if let Some(fc) = fence_prefix(trimmed) {
      active_fence = Some(fc);
    } else if deep_nesting_re().is_match(line) {
      issues.push(SkillIssue {
        file: skill_md.to_path_buf(),
        line: Some(ln),
        kind: "deep_nesting",
        message: "list nested 3+ levels (promote to ###/#### subsection)".to_string(),
      });
    }

    let char_len = line.chars().count();
    if char_len > max_line_len {
      issues.push(SkillIssue {
        file: skill_md.to_path_buf(),
        line: Some(ln),
        kind: "long_line",
        message: format!("line length {char_len} > {max_line_len} chars"),
      });
    }

    for &stale in stale_ids {
      if line.contains(stale) {
        issues.push(SkillIssue {
          file: skill_md.to_path_buf(),
          line: Some(ln),
          kind: "stale_skill_id",
          message: format!("stale skill id {stale:?}"),
        });
      }
    }

    if skill_dir_name != "keys" {
      if let Some(m) = credential_path_re().find(line) {
        issues.push(SkillIssue {
          file: skill_md.to_path_buf(),
          line: Some(ln),
          kind: "credential_path",
          message: format!(
            "direct credential path {:?} belongs in the private keys skill",
            m.as_str()
          ),
        });
      }
    }

    if !is_private {
      for m in non_primary_gmail_re().find_iter(line) {
        let matched = m.as_str();
        if matched.eq_ignore_ascii_case("vishvas.vasuki@gmail.com")
          || matched.eq_ignore_ascii_case("example@gmail.com")
        {
          continue;
        }
        issues.push(SkillIssue {
          file: skill_md.to_path_buf(),
          line: Some(ln),
          kind: "non_primary_google_account",
          message: format!(
            "reference to non-vishvas.vasuki Google account ({matched:?}) requires making this skill private"
          ),
        });
      }
    }
  }

  issues
}

pub fn check_skills_and_refs(
  data_dir: &Path,
  skills_filter: &[String],
  max_line_len: usize,
  max_desc_len: usize,
  stale_ids: &[&str],
) -> Result<(usize, Vec<SkillIssue>), String> {
  let opencode_dir = data_dir.join("opencode");
  let skills_dir = opencode_dir.join("skills");
  if !skills_dir.is_dir() {
    return Err(format!("skills directory missing: {}", skills_dir.display()));
  }

  let mut dirs: Vec<PathBuf> = fs::read_dir(&skills_dir)
    .map_err(|e| format!("readdir {}: {e}", skills_dir.display()))?
    .filter_map(|e| e.ok().map(|x| x.path()))
    .collect();
  dirs.sort();

  let mut checked = 0usize;
  let mut issues = Vec::new();

  for entry in dirs {
    let fname = entry
      .file_name()
      .and_then(|s| s.to_str())
      .unwrap_or("")
      .to_string();
    if fname.is_empty() || fname.starts_with('.') {
      continue;
    }
    if !skills_filter.is_empty() && !skills_filter.iter().any(|s| s == &fname) {
      continue;
    }
    // Skip dangling symlinks (e.g. private skills absent on clean CI).
    let entry_is_private = is_symlink(&entry);
    if entry_is_private && !entry.exists() {
      continue;
    }
    if !entry.is_dir() {
      continue;
    }
    checked += 1;
    let skill_md = entry.join("SKILL.md");
    if !skill_md.is_file() {
      issues.push(SkillIssue {
        file: skill_md,
        line: None,
        kind: "missing_skill_md",
        message: format!("missing SKILL.md in skill dir {fname:?}"),
      });
      continue;
    }
    issues.extend(check_skill_file_with_privacy(
      &fname,
      &skill_md,
      max_line_len,
      max_desc_len,
      stale_ids,
      entry_is_private,
    ));
  }

  if skills_filter.is_empty() && !stale_ids.is_empty() {
    let mut extra_files = Vec::new();
    let agents_md = opencode_dir.join("AGENTS.md");
    if agents_md.is_file() {
      extra_files.push(agents_md);
    }
    for sub in ["agents", "commands"] {
      if let Ok(files) = sorted_files_with_ext(&opencode_dir.join(sub), "md") {
        extra_files.extend(files);
      }
    }
    for path in extra_files {
      if let Ok(raw) = fs::read_to_string(&path) {
        for (idx, line) in raw.lines().enumerate() {
          for &stale in stale_ids {
            if line.contains(stale) {
              issues.push(SkillIssue {
                file: path.clone(),
                line: Some(idx + 1),
                kind: "stale_skill_id",
                message: format!("stale skill id {stale:?}"),
              });
            }
          }
        }
      }
    }
  }

  Ok((checked, issues))
}

pub fn run_skill_review(
  data_dir: Option<&Path>,
  skills: &[String],
  max_line_len: usize,
  max_desc_len: usize,
) -> Result<(), String> {
  let ddir = data_dir.map(PathBuf::from).unwrap_or_else(default_data_dir);
  let (checked, issues) = check_skills_and_refs(
    &ddir,
    skills,
    max_line_len,
    max_desc_len,
    STALE_SKILL_IDS,
  )?;
  for iss in &issues {
    match iss.line {
      Some(ln) => eprintln!("  [{}] {}:{}: {}", iss.kind, iss.file.display(), ln, iss.message),
      None => eprintln!("  [{}] {}: {}", iss.kind, iss.file.display(), iss.message),
    }
  }
  if issues.is_empty() {
    println!("skill-review: checked {checked} skills, 0 issues");
    Ok(())
  } else {
    Err(format!(
      "skill-review: checked {checked} skills, found {} issue(s)",
      issues.len()
    ))
  }
}

pub fn run_sync(data_dir: Option<&Path>, harnesses: &[String], dry_run: bool) -> Result<(), String> {
  let ddir = data_dir.map(PathBuf::from).unwrap_or_else(default_data_dir);
  let canonical_agents = ddir.join("opencode/agents");
  let canonical_commands = ddir.join("opencode/commands");
  let home = expand_home("~").to_string_lossy().into_owned();
  let all = [
    "antigravity".to_string(),
    "copilot".to_string(),
    "gemini_commands".to_string(),
    "kilo".to_string(),
    "muse".to_string(),
    "vibe".to_string(),
  ];
  let chosen = if harnesses.is_empty() { &all[..] } else { harnesses };
  for h in chosen {
    match h.as_str() {
      "antigravity" | "copilot" | "kilo" | "vibe" => {
        let dest = ddir.join(h).join("agents");
        let w = sync_agents_harness(&canonical_agents, &dest, h, &home, dry_run)?;
        println!("{h}: {} {} agents -> {}", if dry_run { "would sync" } else { "synced" }, w.len(), dest.display());
      }
      "muse" => {
        let dest = ddir.join("muse/agents");
        let w = sync_agents_harness(&canonical_agents, &dest, "muse", &home, dry_run)?;
        let mirror = user_config_dir().join("muse/agents");
        if is_symlink(&mirror) {
          return Err(format!("{} is a symlink; Muse ignores symlinked agent sources.", mirror.display()));
        }
        mirror_files_ext(&dest, &mirror, "md", dry_run)?;
        println!("muse: {} {} agents -> {} and {}", if dry_run { "would sync" } else { "synced" }, w.len(), dest.display(), mirror.display());
      }
      "gemini_commands" => {
        let dest = ddir.join("antigravity/commands");
        let w = sync_gemini_commands(&canonical_commands, &dest, dry_run)?;
        println!("gemini_commands: {} {} commands -> {}", if dry_run { "would sync" } else { "synced" }, w.len(), dest.display());
      }
      other => return Err(format!("Unknown harness: {other}")),
    }
  }
  Ok(())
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

  fn make_private(root: &Path, name: &str) -> PathBuf {
    let sd = root.join(name);
    fs::create_dir_all(&sd).unwrap();
    fs::write(
      sd.join("SKILL.md"),
      format!("---\nname: {name}\ndescription: test skill\n---\n\n# {name}\n"),
    )
    .unwrap();
    sd
  }

  #[test]
  fn test_private_skill_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("private-skills");
    make_private(&root, "investment");
    fs::create_dir_all(root.join("not-a-skill")).unwrap();
    let dirs = private_skill_dirs(&root);
    assert_eq!(dirs.len(), 1);
    assert_eq!(dirs.get("investment"), Some(&root.join("investment")));
    assert!(private_skill_dirs(&tmp.path().join("missing")).is_empty());
  }

  #[test]
  fn test_update_private_symlink_cases() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault/skills");
    let target = make_private(&root, "investment");
    let link = tmp.path().join("canonical/skills/investment");
    assert_eq!(update_private_symlink(&link, &target, false).unwrap(), "created");
    assert!(is_symlink(&link));
    assert_eq!(fs::canonicalize(&link).unwrap(), fs::canonicalize(&target).unwrap());
    assert!(!fs::read_link(&link).unwrap().is_absolute());
    assert_eq!(update_private_symlink(&link, &target, false).unwrap(), "unchanged");

    // dry-run + conflict
    let link2 = tmp.path().join("canonical/investment2");
    assert_eq!(update_private_symlink(&link2, &target, true).unwrap(), "created");
    assert!(!link2.exists() && !is_symlink(&link2));
    fs::create_dir_all(&link2).unwrap();
    fs::write(link2.join("SKILL.md"), "real\n").unwrap();
    assert_eq!(update_private_symlink(&link2, &target, false).unwrap(), "conflict");

    // repoint wrong symlink
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    let link3 = tmp.path().join("canonical/investment3");
    create_symlink(&elsewhere, &link3).unwrap();
    assert_eq!(update_private_symlink(&link3, &target, false).unwrap(), "updated");
    assert_eq!(fs::canonicalize(&link3).unwrap(), fs::canonicalize(&target).unwrap());
  }

  #[test]
  fn test_skill_review_checks() {
    let tmp = tempfile::tempdir().unwrap();
    let ddir = tmp.path().join("data");
    let skills = ddir.join("opencode/skills");

    // 1. Clean skill (including fenced code block with 4-space indent inside a list — allowed)
    let ok_dir = skills.join("clean-skill");
    fs::create_dir_all(&ok_dir).unwrap();
    fs::write(
      ok_dir.join("SKILL.md"),
      "---\nname: clean-skill\ndescription: Short valid description.\n---\n\n- Top item\n  - Nested bullet\n  ```bash\n    echo ok\n  ```\n",
    )
    .unwrap();
    let (checked, issues) = check_skills_and_refs(&ddir, &[], 400, 700, STALE_SKILL_IDS).unwrap();
    assert_eq!(checked, 1);
    assert!(issues.is_empty(), "unexpected issues: {issues:?}");

    // 2. Broken skill: invalid skill id, name mismatch, long description, long line, 3rd-level nesting, stale id, credential path
    let bad_dir = skills.join("Bad_Skill");
    fs::create_dir_all(&bad_dir).unwrap();
    let long_desc = "x".repeat(710);
    let long_line = "y".repeat(410);
    fs::write(
      bad_dir.join("SKILL.md"),
      format!(
        "---\nname: wrong-name\ndescription: {long_desc}\n---\n\n{long_line}\n    - too deep\nUse commentary_translation.\nRead tokens.toml.\n"
      ),
    )
    .unwrap();
    let (checked2, issues2) = check_skills_and_refs(&ddir, &["Bad_Skill".into()], 400, 700, STALE_SKILL_IDS).unwrap();
    assert_eq!(checked2, 1);
    let kinds: Vec<&str> = issues2.iter().map(|i| i.kind).collect();
    assert!(kinds.contains(&"skill_id"), "{kinds:?}");
    assert!(kinds.contains(&"frontmatter_name"), "{kinds:?}");
    assert!(kinds.contains(&"frontmatter_description"), "{kinds:?}");
    assert!(kinds.contains(&"long_line"), "{kinds:?}");
    assert!(kinds.contains(&"deep_nesting"), "{kinds:?}");
    assert!(kinds.contains(&"stale_skill_id"), "{kinds:?}");
    assert!(kinds.contains(&"credential_path"), "{kinds:?}");

    // 3. The keys skill itself may document credential paths
    let keys_dir = skills.join("keys");
    fs::create_dir_all(&keys_dir).unwrap();
    fs::write(
      keys_dir.join("SKILL.md"),
      "---\nname: keys\ndescription: Credential locations.\n---\n\n- Store in `tokens.toml` and `~/.config/money/dhan.env`.\n",
    )
    .unwrap();
    let (checked3, issues3) = check_skills_and_refs(&ddir, &["keys".into()], 400, 700, STALE_SKILL_IDS).unwrap();
    assert_eq!(checked3, 1);
    assert!(issues3.is_empty(), "unexpected issues for keys skill: {issues3:?}");

    // 4. Non-primary Google account fails in a public skill, passes in a private symlinked skill
    let leak_dir = skills.join("leak-skill");
    fs::create_dir_all(&leak_dir).unwrap();
    fs::write(
      leak_dir.join("SKILL.md"),
      "---\nname: leak-skill\ndescription: Short valid description.\n---\n\n- Use secondary@gmail.com or `chrome-agent --account alt`.\n",
    )
    .unwrap();
    let (_, issues4) = check_skills_and_refs(&ddir, &["leak-skill".into()], 400, 700, STALE_SKILL_IDS).unwrap();
    assert!(issues4.iter().any(|i| i.kind == "non_primary_google_account"), "{issues4:?}");

    let priv_root = tmp.path().join("private");
    let priv_skill = make_private(&priv_root, "priv-skill");
    fs::write(
      priv_skill.join("SKILL.md"),
      "---\nname: priv-skill\ndescription: Short valid description.\n---\n\n- Use secondary@gmail.com.\n",
    )
    .unwrap();
    let priv_link = skills.join("priv-skill");
    update_private_symlink(&priv_link, &priv_skill, false).unwrap();
    let (_, issues5) = check_skills_and_refs(&ddir, &["priv-skill".into()], 400, 700, STALE_SKILL_IDS).unwrap();
    assert!(issues5.is_empty(), "unexpected issues for private skill: {issues5:?}");
  }

  #[test]
  fn test_repo_skills_pass_skill_review() {
    let ddir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("doc_curation/llm/configurer/data");
    let (checked, issues) = check_skills_and_refs(&ddir, &[], 400, 700, STALE_SKILL_IDS).unwrap();
    assert!(checked >= 20, "expected >=20 public skills, got {checked}");
    assert!(issues.is_empty(), "repo skill-review issues: {issues:#?}");
  }
}
