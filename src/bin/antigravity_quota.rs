//! CLI binary for reporting Antigravity (`opencode-antigravity-auth`) quota.

use doc_curation::llm::antigravity_quota::{
  default_accounts_path, default_config_path, fetch_quota, format_report,
  load_soft_threshold_percent,
};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn print_help(accounts_default: &str, config_default: &str) {
  println!(
    "\
Usage: antigravity-quota [OPTIONS]

Show live Antigravity (opencode-antigravity-auth) quota for configured OpenCode accounts.
Refresh tokens and other secrets are always redacted.

Options:
  --accounts-file <PATH>  Path to antigravity-accounts.json
                          (default: {accounts_default})
  --config-file <PATH>    Path to antigravity.json
                          (default: {config_default})
  --quota-module <PATH>   Explicit path to opencode-antigravity-auth quota.js
  --account <SUBSTR>      Filter accounts by case-insensitive email substring
  --json                  Print redacted JSON results
  -h, --help              Show this help message and exit"
  );
}

fn run() -> Result<(), String> {
  let mut accounts_path: Option<PathBuf> = None;
  let mut config_path: Option<PathBuf> = None;
  let mut quota_module: Option<PathBuf> = None;
  let mut account_filter: Option<String> = None;
  let mut raw_json = false;

  let mut args = env::args().skip(1);
  while let Some(arg) = args.next() {
    match arg.as_str() {
      "-h" | "--help" => {
        let acc = default_accounts_path()
          .map(|p| p.display().to_string())
          .unwrap_or_else(|_| "~/.config/opencode/antigravity-accounts.json".to_string());
        let cfg = default_config_path()
          .map(|p| p.display().to_string())
          .unwrap_or_else(|_| "~/.config/opencode/antigravity.json".to_string());
        print_help(&acc, &cfg);
        return Ok(());
      }
      "--json" => raw_json = true,
      "--accounts-file" => {
        let val = args
          .next()
          .ok_or_else(|| "--accounts-file requires a path argument".to_string())?;
        accounts_path = Some(PathBuf::from(val));
      }
      "--config-file" => {
        let val = args
          .next()
          .ok_or_else(|| "--config-file requires a path argument".to_string())?;
        config_path = Some(PathBuf::from(val));
      }
      "--quota-module" => {
        let val = args
          .next()
          .ok_or_else(|| "--quota-module requires a path argument".to_string())?;
        quota_module = Some(PathBuf::from(val));
      }
      "--account" => {
        let val = args
          .next()
          .ok_or_else(|| "--account requires a filter value".to_string())?;
        account_filter = Some(val);
      }
      other => {
        if let Some(val) = other.strip_prefix("--accounts-file=") {
          accounts_path = Some(PathBuf::from(val));
        } else if let Some(val) = other.strip_prefix("--config-file=") {
          config_path = Some(PathBuf::from(val));
        } else if let Some(val) = other.strip_prefix("--quota-module=") {
          quota_module = Some(PathBuf::from(val));
        } else if let Some(val) = other.strip_prefix("--account=") {
          account_filter = Some(val.to_string());
        } else {
          return Err(format!("Unknown argument: {other} (try --help)"));
        }
      }
    }
  }

  let accounts_path = match accounts_path {
    Some(p) => p,
    None => default_accounts_path()?,
  };
  let config_path = match config_path {
    Some(p) => p,
    None => default_config_path()?,
  };

  let results = fetch_quota(
    &accounts_path,
    quota_module.as_deref(),
    account_filter.as_deref(),
  )?;
  if raw_json {
    let out = serde_json::to_string_pretty(&results)
      .map_err(|e| format!("Failed to serialize JSON: {e}"))?;
    println!("{out}");
    return Ok(());
  }

  let threshold = load_soft_threshold_percent(&config_path);
  println!("{}", format_report(&results, threshold, None));
  Ok(())
}

fn main() -> ExitCode {
  match run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(err) => {
      eprintln!("Error: {err}");
      ExitCode::FAILURE
    }
  }
}
