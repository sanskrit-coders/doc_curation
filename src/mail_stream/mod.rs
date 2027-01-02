//! Port of `doc_curation.mail_stream`.

pub mod dedup;
pub mod google_groups;
pub mod indiadivine;
pub mod mailman;
pub mod projects;
pub mod ramanuja_org;
pub mod reconciler;

use curation_utils::file_helper::glob_paths;
use std::fs;
use std::path::Path;

pub fn delete_month_dir(md_path: &Path, month_dir_pattern: &str) -> Result<(), String> {
    let mut month_dir = md_path.to_path_buf();
    for _ in month_dir_pattern.split('/') {
        if let Some(p) = month_dir.parent() {
            month_dir = p.to_path_buf();
        }
    }
    if month_dir.is_dir() {
        fs::remove_dir_all(&month_dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn delete_last_month(dest_dir_base: &Path, month_dir_pattern: &str) -> Result<(), String> {
    let mut files = glob_paths(dest_dir_base, "**/*.md").map_err(|e| e.to_string())?;
    files.retain(|p| p.file_name().and_then(|s| s.to_str()) != Some("_index.md"));
    files.sort();
    files.reverse();
    if let Some(latest) = files.first() {
        delete_month_dir(latest, month_dir_pattern)?;
    }
    Ok(())
}
