//! Reusable multi-repo operations for `vishvAsa` Hugo sister sites
//! (scaffolding, sidebars, URL rewrites, chunked pushes).

use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

pub const DEFAULT_SKIP_REPOS: &[&str] = &[
  "rahaShTippanyaH",
  "dyumatsyAH",
  "agnirahas.bitbucket.org",
  "image-pub",
  "epigraphy",
  "epigraphy_corpora",
  "coins",
];

pub const DEFAULT_THEME_URL: &str =
  "https://github.com/sanskrit-coders/sanskrit-documentation-theme-hugo.git";

fn collect_md_files(dir: &Path, out: &mut Vec<PathBuf>) {
  let Ok(rd) = fs::read_dir(dir) else {
    return;
  };
  let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
  entries.sort();
  for p in entries {
    if p.is_dir() {
      collect_md_files(&p, out);
    } else if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("md") {
      out.push(p);
    }
  }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
  fs::create_dir_all(dst)
    .map_err(|e| format!("Failed to create dir {}: {e}", dst.display()))?;
  let rd = fs::read_dir(src)
    .map_err(|e| format!("Failed to read dir {}: {e}", src.display()))?;
  for entry in rd.flatten() {
    let sp = entry.path();
    let dp = dst.join(entry.file_name());
    if sp.is_dir() {
      copy_dir_recursive(&sp, &dp)?;
    } else if sp.is_file() {
      fs::copy(&sp, &dp)
        .map_err(|e| format!("Failed to copy {} -> {}: {e}", sp.display(), dp.display()))?;
    }
  }
  Ok(())
}

/// Rewrite literal URL prefixes across all `.md` files under `roots`.
/// Returns the number of files updated.
pub fn rewrite_url_prefixes(
  roots: &[PathBuf],
  replacements: &[(String, String)],
) -> Result<usize, String> {
  let pairs: Vec<(&str, &str)> = replacements
    .iter()
    .filter(|(a, b)| a != b)
    .map(|(a, b)| (a.as_str(), b.as_str()))
    .collect();
  if pairs.is_empty() {
    return Ok(0);
  }
  let mut updated = 0usize;
  for root in roots {
    if !root.is_dir() {
      continue;
    }
    let mut files = Vec::new();
    collect_md_files(root, &mut files);
    for md_file in files {
      let Ok(txt) = fs::read_to_string(&md_file) else {
        continue;
      };
      let mut new_txt = txt.clone();
      for &(old, new_val) in &pairs {
        if new_txt.contains(old) {
          new_txt = new_txt.replace(old, new_val);
        }
      }
      if new_txt != txt {
        fs::write(&md_file, &new_txt)
          .map_err(|e| format!("Failed to write {}: {e}", md_file.display()))?;
        updated += 1;
      }
    }
  }
  Ok(updated)
}

/// Switch a Hugo parent/content repo to HTML-only outputs and `hugo --minify` in CI.
pub fn enable_hugo_minify(repo_dir: &Path) -> Result<Vec<PathBuf>, String> {
  let mut modified = Vec::new();

  let cfg = repo_dir.join("config.toml");
  if cfg.is_file() {
    let txt = fs::read_to_string(&cfg)
      .map_err(|e| format!("Failed to read {}: {e}", cfg.display()))?;
    let mut new_txt = txt.clone();
    if new_txt.contains(r#"section = ["HTML", "RSS", "JSON"]"#) {
      new_txt = new_txt.replace(
        r#"section = ["HTML", "RSS", "JSON"]"#,
        "section = [\"HTML\"]\n  taxonomy = [\"HTML\"]\n  term = [\"HTML\"]",
      );
    }
    if new_txt != txt {
      fs::write(&cfg, &new_txt)
        .map_err(|e| format!("Failed to write {}: {e}", cfg.display()))?;
      modified.push(cfg);
    }
  }

  let hugo_line_re = Regex::new(r"(?m)^([ \t]*)hugo[ \t]*$").unwrap();
  for rel in [".github/workflows/build.yml", "content/.github/workflows/build.yml"] {
    let wf = repo_dir.join(rel);
    if wf.is_file() {
      let txt = fs::read_to_string(&wf)
        .map_err(|e| format!("Failed to read {}: {e}", wf.display()))?;
      if !txt.contains("hugo --minify") {
        let new_txt = hugo_line_re.replace_all(&txt, "${1}hugo --minify").to_string();
        if new_txt != txt {
          fs::write(&wf, &new_txt)
            .map_err(|e| format!("Failed to write {}: {e}", wf.display()))?;
          modified.push(wf);
        }
      }
    }
  }

  Ok(modified)
}

pub fn push_with_retry(
  repo_dir: &Path,
  branch: &str,
  remote: &str,
  max_retries: usize,
  retry_delay_s: f64,
) -> Result<(), String> {
  let mut last_err = String::new();
  for attempt in 0..max_retries {
    let out = Command::new("git")
      .arg("-C")
      .arg(repo_dir)
      .args(["push", remote, branch])
      .output()
      .map_err(|e| format!("Failed to spawn git push in {}: {e}", repo_dir.display()))?;
    if out.status.success() {
      return Ok(());
    }
    last_err = String::from_utf8_lossy(&out.stderr).to_string();
    if attempt + 1 < max_retries && retry_delay_s > 0.0 {
      thread::sleep(Duration::from_secs_f64(retry_delay_s * (attempt + 1) as f64));
    }
  }
  Err(format!(
    "git push {remote} {branch} failed in {}: {last_err}",
    repo_dir.display()
  ))
}

pub fn chunked_git_commit_push(
  repo_dir: &Path,
  paths: &[PathBuf],
  message_prefix: &str,
  branch: &str,
  batch_size: usize,
  push: bool,
) -> Result<usize, String> {
  if batch_size == 0 {
    return Err("batch_size must be positive".to_string());
  }
  let mut commits = 0usize;
  let total = paths.len();
  for (idx, chunk) in paths.chunks(batch_size).enumerate() {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo_dir).args(["add", "--"]);
    for p in chunk {
      cmd.arg(p);
    }
    let add_out = cmd
      .output()
      .map_err(|e| format!("Failed to spawn git add: {e}"))?;
    if !add_out.status.success() {
      return Err(format!(
        "git add failed: {}",
        String::from_utf8_lossy(&add_out.stderr)
      ));
    }
    let msg = if total > batch_size {
      format!("{message_prefix} (part {})", idx + 1)
    } else {
      message_prefix.to_string()
    };
    let c_out = Command::new("git")
      .arg("-C")
      .arg(repo_dir)
      .args(["commit", "-m", &msg])
      .output()
      .map_err(|e| format!("Failed to spawn git commit: {e}"))?;
    if c_out.status.success() {
      commits += 1;
      if push {
        push_with_retry(repo_dir, branch, "origin", 5, 3.0)?;
      }
    }
  }
  Ok(commits)
}

pub fn update_sibling_sidebars(
  vishvasa_dir: &Path,
  replace_pairs: &[(String, String)],
  skip_repos: Option<&[&str]>,
  commit_message: &str,
  push: bool,
) -> Result<Vec<PathBuf>, String> {
  let skip_set: HashSet<&str> = skip_repos
    .unwrap_or(DEFAULT_SKIP_REPOS)
    .iter()
    .copied()
    .collect();
  let pairs: Vec<(&str, &str)> = replace_pairs
    .iter()
    .filter(|(a, b)| a != b)
    .map(|(a, b)| (a.as_str(), b.as_str()))
    .collect();
  let mut updated_files = Vec::new();
  if pairs.is_empty() || !vishvasa_dir.is_dir() {
    return Ok(updated_files);
  }

  let mut repos: Vec<PathBuf> = fs::read_dir(vishvasa_dir)
    .map_err(|e| format!("Failed to read {}: {e}", vishvasa_dir.display()))?
    .flatten()
    .map(|e| e.path())
    .filter(|p| p.is_dir())
    .collect();
  repos.sort();

  for repo in repos {
    let Some(repo_name) = repo.file_name().and_then(|s| s.to_str()) else {
      continue;
    };
    if skip_set.contains(repo_name) {
      continue;
    }
    let sb_dir = repo.join("data").join("sidebars");
    if !sb_dir.is_dir() {
      continue;
    }
    let mut ymls: Vec<PathBuf> = fs::read_dir(&sb_dir)
      .ok()
      .into_iter()
      .flatten()
      .flatten()
      .map(|e| e.path())
      .filter(|p| {
        p.is_file()
          && p
            .file_name()
            .and_then(|s| s.to_str())
            .map(|n| {
              n.ends_with("_sidebar.yml")
                && n != "conversations_sidebar.yml"
                && !n.contains("top_bar")
            })
            .unwrap_or(false)
      })
      .collect();
    ymls.sort();

    for yml in ymls {
      let txt = fs::read_to_string(&yml)
        .map_err(|e| format!("Failed to read {}: {e}", yml.display()))?;
      let mut new_txt = txt.clone();
      for &(old, new_val) in &pairs {
        if new_txt.contains(old) {
          new_txt = new_txt.replace(old, new_val);
        }
      }
      if new_txt == txt {
        continue;
      }
      fs::write(&yml, &new_txt)
        .map_err(|e| format!("Failed to write {}: {e}", yml.display()))?;
      updated_files.push(yml.clone());

      if push {
        let rel = yml
          .strip_prefix(&repo)
          .map_err(|e| format!("strip_prefix failed: {e}"))?
          .to_string_lossy()
          .to_string();
        let _ = Command::new("git")
          .arg("-C")
          .arg(&repo)
          .args(["fetch", "-q"])
          .output();
        let behind = Command::new("git")
          .arg("-C")
          .arg(&repo)
          .args(["rev-list", "--count", "HEAD..@{u}"])
          .output();
        if let Ok(b) = behind {
          if String::from_utf8_lossy(&b.stdout).trim() != "0" {
            continue;
          }
        }
        let add_ok = Command::new("git")
          .arg("-C")
          .arg(&repo)
          .args(["add", "--", &rel])
          .status()
          .map(|s| s.success())
          .unwrap_or(false);
        if !add_ok {
          return Err(format!("git add failed for {}", yml.display()));
        }
        let c_out = Command::new("git")
          .arg("-C")
          .arg(&repo)
          .args(["commit", "--only", &rel, "-m", commit_message])
          .output()
          .map_err(|e| format!("git commit failed: {e}"))?;
        if c_out.status.success() {
          push_with_retry(&repo, "HEAD", "origin", 5, 3.0)?;
        }
      }
    }
  }

  Ok(updated_files)
}

fn run_checked(cmd: &mut Command, label: &str) -> Result<(), String> {
  let out = cmd
    .output()
    .map_err(|e| format!("Failed to run {label}: {e}"))?;
  if !out.status.success() {
    return Err(format!(
      "{label} failed: {}",
      String::from_utf8_lossy(&out.stderr)
    ));
  }
  Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn scaffold_sister_repo(
  repo_name: &str,
  template_repo_dir: &Path,
  site_title: &str,
  root_title: &str,
  root_body: &str,
  template_slug: Option<&str>,
  template_site_title: Option<&str>,
  base_dir: &Path,
  github_org: &str,
  desc: &str,
  theme_url: &str,
  create_remote: bool,
  push: bool,
) -> Result<PathBuf, String> {
  let mroot = base_dir.join(repo_name);
  if mroot.exists() {
    fs::remove_dir_all(&mroot)
      .map_err(|e| format!("Failed to clean existing {}: {e}", mroot.display()))?;
  }
  fs::create_dir_all(&mroot)
    .map_err(|e| format!("Failed to create {}: {e}", mroot.display()))?;

  let slug = template_slug
    .map(str::to_string)
    .or_else(|| {
      template_repo_dir
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_string)
    })
    .unwrap_or_default();
  let repo_url = format!("https://github.com/{github_org}/{repo_name}.git");

  if create_remote {
    let chk = Command::new("gh")
      .args(["repo", "view", &format!("{github_org}/{repo_name}")])
      .output()
      .map_err(|e| format!("Failed to invoke gh: {e}"))?;
    if !chk.status.success() {
      let mut cmd = Command::new("gh");
      cmd.args(["repo", "create", &format!("{github_org}/{repo_name}"), "--public"]);
      if !desc.is_empty() {
        cmd.args(["--description", desc]);
      }
      run_checked(&mut cmd, "gh repo create")?;
    }
  }

  let cdir = mroot.join("content");
  fs::create_dir_all(&cdir)
    .map_err(|e| format!("Failed to create {}: {e}", cdir.display()))?;
  run_checked(
    Command::new("git").args(["init", "-b", "content"]).current_dir(&cdir),
    "git init content",
  )?;

  let tpl_cgh = template_repo_dir.join("content").join(".github");
  if tpl_cgh.is_dir() {
    copy_dir_recursive(&tpl_cgh, &cdir.join(".github"))?;
  }

  let mut index_txt =
    format!("+++\ntitle = \"{root_title}\"\nunicode_script = \"devanagari\"\n+++\n");
  if !root_body.is_empty() {
    index_txt.push('\n');
    index_txt.push_str(root_body.trim_end());
    index_txt.push('\n');
  }
  fs::write(cdir.join("_index.md"), index_txt)
    .map_err(|e| format!("Failed to write _index.md: {e}"))?;
  enable_hugo_minify(&mroot)?;

  run_checked(
    Command::new("git").args(["init", "-b", "master"]).current_dir(&mroot),
    "git init master",
  )?;
  for cfg_name in ["config.toml", "config_offline_android.toml"] {
    let src_cfg = template_repo_dir.join(cfg_name);
    if src_cfg.is_file() {
      let mut cfg = fs::read_to_string(&src_cfg)
        .map_err(|e| format!("Failed to read {}: {e}", src_cfg.display()))?
        .replace(&format!("/{slug}/"), &format!("/{repo_name}/"));
      if let Some(tst) = template_site_title {
        cfg = cfg.replace(tst, site_title);
      }
      fs::write(mroot.join(cfg_name), cfg)
        .map_err(|e| format!("Failed to write {cfg_name}: {e}"))?;
    }
  }
  let tpl_gi = template_repo_dir.join(".gitignore");
  if tpl_gi.is_file() {
    fs::copy(&tpl_gi, mroot.join(".gitignore"))
      .map_err(|e| format!("Failed to copy .gitignore: {e}"))?;
  }
  let tpl_gh = template_repo_dir.join(".github");
  if tpl_gh.is_dir() {
    copy_dir_recursive(&tpl_gh, &mroot.join(".github"))?;
  }
  let tpl_data = template_repo_dir.join("data");
  if tpl_data.is_dir() {
    copy_dir_recursive(&tpl_data, &mroot.join("data"))?;
  }
  enable_hugo_minify(&mroot)?;

  if push {
    run_checked(Command::new("git").args(["add", "."]).current_dir(&cdir), "git add content")?;
    run_checked(
      Command::new("git")
        .args(["commit", "-m", &format!("Initialize {repo_name} content branch")])
        .current_dir(&cdir),
      "git commit content",
    )?;
    run_checked(
      Command::new("git")
        .args(["remote", "add", "origin", &repo_url])
        .current_dir(&cdir),
      "git remote add content",
    )?;
    run_checked(
      Command::new("git")
        .args(["push", "-u", "origin", "content"])
        .current_dir(&cdir),
      "git push content",
    )?;
    fs::remove_dir_all(&cdir)
      .map_err(|e| format!("Failed to remove temp content dir: {e}"))?;

    run_checked(Command::new("git").args(["add", "."]).current_dir(&mroot), "git add master")?;
    run_checked(
      Command::new("git")
        .args(["commit", "-m", &format!("Initialize {repo_name} Hugo site scaffold")])
        .current_dir(&mroot),
      "git commit master",
    )?;
    run_checked(
      Command::new("git")
        .args(["remote", "add", "origin", &repo_url])
        .current_dir(&mroot),
      "git remote add master",
    )?;
    run_checked(
      Command::new("git")
        .args(["push", "-u", "origin", "master"])
        .current_dir(&mroot),
      "git push master",
    )?;
    run_checked(
      Command::new("gh").args([
        "repo",
        "edit",
        &format!("{github_org}/{repo_name}"),
        "--default-branch",
        "content",
      ]),
      "gh repo edit default-branch",
    )?;
    run_checked(
      Command::new("git")
        .args(["submodule", "add", "-b", "content", &repo_url, "content"])
        .current_dir(&mroot),
      "git submodule add content",
    )?;
    run_checked(
      Command::new("git")
        .args([
          "submodule",
          "add",
          theme_url,
          "themes/sanskrit-documentation-theme-hugo",
        ])
        .current_dir(&mroot),
      "git submodule add theme",
    )?;
    run_checked(
      Command::new("git")
        .args(["commit", "-m", "Add content and theme submodules"])
        .current_dir(&mroot),
      "git commit submodules",
    )?;
    run_checked(
      Command::new("git")
        .args(["push", "origin", "master"])
        .current_dir(&mroot),
      "git push master submodules",
    )?;
    let _ = Command::new("gh")
      .args([
        "api",
        &format!("repos/{github_org}/{repo_name}/pages"),
        "-X",
        "POST",
        "-f",
        "source[branch]=gh-pages",
      ])
      .output();
  }

  Ok(mroot)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_rewrite_url_prefixes() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_repo_ops_rw_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("sub")).unwrap();
    let a = tmp.join("a.md");
    let b = tmp.join("sub/b.md");
    fs::write(&a, "{{< js_include url=\"/epigraphy_corpora/ec/01.md\" >}}\n").unwrap();
    fs::write(&b, "no change here\n").unwrap();

    let count = rewrite_url_prefixes(
      &[tmp.clone()],
      &[(
        "/epigraphy_corpora/ec/".to_string(),
        "/epigraphy_karNATa/corpora/ec/".to_string(),
      )],
    )
    .unwrap();
    assert_eq!(count, 1);
    assert!(fs::read_to_string(&a)
      .unwrap()
      .contains("/epigraphy_karNATa/corpora/ec/01.md"));
    assert_eq!(fs::read_to_string(&b).unwrap(), "no change here\n");
    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_enable_hugo_minify() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_repo_ops_min_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join(".github/workflows")).unwrap();
    fs::write(
      tmp.join("config.toml"),
      "[outputs]\n  section = [\"HTML\", \"RSS\", \"JSON\"]\n",
    )
    .unwrap();
    let wf = tmp.join(".github/workflows/build.yml");
    fs::write(&wf, "      - run: |\n        hugo\n").unwrap();

    let changed = enable_hugo_minify(&tmp).unwrap();
    assert_eq!(changed.len(), 2);
    assert!(fs::read_to_string(tmp.join("config.toml"))
      .unwrap()
      .contains("section = [\"HTML\"]"));
    assert!(fs::read_to_string(&wf).unwrap().contains("hugo --minify"));
    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_update_sibling_sidebars_skips_excluded_and_conversations() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_repo_ops_sb_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    for repo in ["purANam", "epigraphy"] {
      let sb_dir = tmp.join(repo).join("data/sidebars");
      fs::create_dir_all(&sb_dir).unwrap();
      fs::write(
        sb_dir.join("home_sidebar.yml"),
        "url: ../epigraphy/\nurl: ../epigraphy_karNATa/\n",
      )
      .unwrap();
      fs::write(sb_dir.join("conversations_sidebar.yml"), "url: ../epigraphy/\n").unwrap();
    }

    let updated = update_sibling_sidebars(
      &tmp,
      &[("url: ../epigraphy/\n".to_string(), "".to_string())],
      None,
      "Update sibling sidebars",
      false,
    )
    .unwrap();
    assert_eq!(updated, vec![tmp.join("purANam/data/sidebars/home_sidebar.yml")]);
    assert_eq!(
      fs::read_to_string(tmp.join("purANam/data/sidebars/home_sidebar.yml")).unwrap(),
      "url: ../epigraphy_karNATa/\n"
    );
    assert!(fs::read_to_string(tmp.join("purANam/data/sidebars/conversations_sidebar.yml"))
      .unwrap()
      .contains("epigraphy/"));
    assert!(fs::read_to_string(tmp.join("epigraphy/data/sidebars/home_sidebar.yml"))
      .unwrap()
      .contains("epigraphy/"));
    let _ = fs::remove_dir_all(&tmp);
  }

  #[test]
  fn test_scaffold_sister_repo_local() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_repo_ops_sc_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let tpl = tmp.join("tpl_repo");
    fs::create_dir_all(tpl.join(".github/workflows")).unwrap();
    fs::write(tpl.join(".github/workflows/build.yml"), "        hugo\n").unwrap();
    fs::create_dir_all(tpl.join("content/.github/workflows")).unwrap();
    fs::write(tpl.join("content/.github/workflows/build.yml"), "        hugo\n").unwrap();
    fs::create_dir_all(tpl.join("data/sidebars")).unwrap();
    fs::write(
      tpl.join("config.toml"),
      "baseURL = \"https://vishvasa.github.io/tpl_repo/\"\ntitle = \"OLD_TITLE\"\n[outputs]\n  section = [\"HTML\", \"RSS\", \"JSON\"]\n",
    )
    .unwrap();

    let out = scaffold_sister_repo(
      "new_site",
      &tpl,
      "NEW_TITLE",
      "+New Site",
      "Intro text",
      None,
      Some("OLD_TITLE"),
      &tmp,
      "vishvAsa",
      "",
      DEFAULT_THEME_URL,
      false,
      false,
    )
    .unwrap();
    assert!(out.join(".git").is_dir());
    assert!(out.join("content/.git").is_dir());
    let cfg = fs::read_to_string(out.join("config.toml")).unwrap();
    assert!(cfg.contains("/new_site/") && cfg.contains("NEW_TITLE") && cfg.contains("section = [\"HTML\"]"));
    assert!(fs::read_to_string(out.join("content/_index.md"))
      .unwrap()
      .contains("title = \"+New Site\""));
    assert!(fs::read_to_string(out.join(".github/workflows/build.yml"))
      .unwrap()
      .contains("hugo --minify"));
    let _ = fs::remove_dir_all(&tmp);
  }
}
