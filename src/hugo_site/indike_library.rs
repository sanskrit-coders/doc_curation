//! Discover `indike.org/pramana` sources cited in `vishvAsa` `_index.md` files
//! and sync them to `pdf-lib/map.tsv`.

use crate::hugo_site::audit::discover_indike_mappings_with_rollups;
use crate::hugo_site::catalog_tsv::TsvRow;
use crate::hugo_site::tsv_store;
use crate::hugo_site::{expanduser, VISHVASA_DIR};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub const DEFAULT_MAP_SOURCE: &str = "LLM-gemini-4-neon";

pub const DEFAULT_VEDA_ROLLUPS: &[(&str, &str)] = &[
  (
    "in.veda.samhita.krsnayajur*kathaka",
    "vedAH_yajuH/content/kAThakam/kaTha-kapiShTalAH/saMhitA/sarva-prastutiH/_index.md",
  ),
  (
    "in.veda.samhita.krsnayajur*maitrayani",
    "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md",
  ),
  (
    "in.veda.samhita.krsnayajur*maitrayani*unaccented",
    "vedAH_yajuH/content/maitrAyaNIyam/saMhitA/sarva-prastutiH/_index.md",
  ),
];

pub fn discover_indike_mappings(
  vishvasa_dir: Option<&Path>,
  rollups: Option<&[(&str, &str)]>,
) -> HashMap<String, (String, String)> {
  let dir = vishvasa_dir
    .map(|p| p.to_string_lossy().to_string())
    .unwrap_or_else(|| expanduser(VISHVASA_DIR));
  let ru = rollups.unwrap_or(DEFAULT_VEDA_ROLLUPS);
  discover_indike_mappings_with_rollups(&dir, ru)
}

pub fn build_new_indike_rows(
  mappings: &HashMap<String, (String, String)>,
  existing_source_paths: &HashSet<String>,
  map_source: &str,
) -> Vec<TsvRow> {
  let mut keys: Vec<&String> = mappings.keys().collect();
  keys.sort();
  let mut out = Vec::new();
  for key in keys {
    if existing_source_paths.contains(key) {
      continue;
    }
    let (archive_url, site_path) = &mappings[key];
    let mut row = HashMap::new();
    row.insert("source_path".to_string(), key.clone());
    row.insert("archive_urls".to_string(), archive_url.clone());
    row.insert("site_path".to_string(), site_path.clone());
    row.insert("map_source".to_string(), map_source.to_string());
    out.push(row);
  }
  out
}

pub fn build_moved_indike_updates(
  mappings: &HashMap<String, (String, String)>,
  sheet_rows: &[TsvRow],
) -> BTreeMap<String, (String, String)> {
  let mut moved = BTreeMap::new();
  for r in sheet_rows {
    let sp = r.get("source_path").map(String::as_str).unwrap_or("");
    let Some((_, new_url)) = mappings.get(sp) else {
      continue;
    };
    let old_url = r.get("site_path").map(String::as_str).unwrap_or("");
    if old_url != new_url {
      moved.insert(sp.to_string(), (old_url.to_string(), new_url.clone()));
    }
  }
  moved
}

#[derive(Debug, Clone, Serialize)]
pub struct IndikeSyncResult {
  pub discovered: usize,
  pub already_in_sheet: usize,
  pub new_rows: usize,
  pub moved_rows: usize,
  pub dry_run: bool,
  pub backend: String,
  pub rows: Vec<TsvRow>,
  pub moved: BTreeMap<String, (String, String)>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub append_response: Option<tsv_store::AppendResult>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub update_response: Option<tsv_store::UpdateSitePathsResult>,
}

pub fn sync_indike_to_sheet(
  vishvasa_dir: Option<&Path>,
  tsv_path: Option<&Path>,
  map_source: &str,
  update_moved: bool,
  dry_run: bool,
) -> Result<IndikeSyncResult, String> {
  let mappings = discover_indike_mappings(vishvasa_dir, None);
  let sheet = tsv_store::read_tsv(tsv_path)?;
  let existing: HashSet<String> = sheet
    .rows
    .iter()
    .filter_map(|r| r.get("source_path").cloned())
    .collect();
  let to_add = build_new_indike_rows(&mappings, &existing, map_source);
  let moved = if update_moved {
    build_moved_indike_updates(&mappings, &sheet.rows)
  } else {
    BTreeMap::new()
  };

  let mut append_response = None;
  let mut update_response = None;
  if !dry_run {
    if !to_add.is_empty() {
      append_response = Some(tsv_store::append_rows(&to_add, tsv_path, "add", false)?);
    }
    if update_moved && !moved.is_empty() {
      let upd_map: HashMap<String, String> = moved
        .iter()
        .map(|(sp, (_, new_u))| (sp.clone(), new_u.clone()))
        .collect();
      update_response = Some(tsv_store::update_site_paths(&upd_map, tsv_path, false)?);
    }
  }

  Ok(IndikeSyncResult {
    discovered: mappings.len(),
    already_in_sheet: mappings.len().saturating_sub(to_add.len()),
    new_rows: to_add.len(),
    moved_rows: moved.len(),
    dry_run,
    backend: "map.tsv".to_string(),
    rows: to_add,
    moved,
    append_response,
    update_response,
  })
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::fs;

  #[test]
  fn test_indike_library_discover_and_diff() {
    let tmp = std::env::temp_dir().join(format!("doc_curation_indike_lib_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let idx = tmp.join("kAvyam/content/laxyam/padyam/jayadevaH/sarva-prastutiH/_index.md");
    fs::create_dir_all(idx.parent().unwrap()).unwrap();
    fs::write(
      &idx,
      "Source: [Pramāṇa](https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka) and \
       [EN](https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold).\n",
    )
    .unwrap();
    let child = idx.parent().unwrap().join("sub/_index.md");
    fs::create_dir_all(child.parent().unwrap()).unwrap();
    fs::write(
      &child,
      "Also [Pramāṇa](https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka).\n",
    )
    .unwrap();

    let mappings = discover_indike_mappings(Some(&tmp), Some(&[]));
    assert_eq!(mappings.len(), 2);
    let (url, site_path) = &mappings["indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"];
    assert_eq!(
      url,
      "https://indike.org/pramana/in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"
    );
    assert!(site_path.ends_with("/kAvyam/laxyam/padyam/jayadevaH/sarva-prastutiH/"));

    let mut existing = HashSet::new();
    existing.insert("indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka".to_string());
    let new_rows = build_new_indike_rows(&mappings, &existing, "LLM-test");
    assert_eq!(new_rows.len(), 1);
    assert_eq!(
      new_rows[0]["source_path"],
      "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold"
    );
    assert_eq!(new_rows[0]["map_source"], "LLM-test");

    let mut r1 = HashMap::new();
    r1.insert(
      "source_path".to_string(),
      "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka".to_string(),
    );
    r1.insert(
      "site_path".to_string(),
      "https://vishvasa.github.io/old/location/".to_string(),
    );
    let mut r2 = HashMap::new();
    r2.insert(
      "source_path".to_string(),
      "indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold".to_string(),
    );
    r2.insert(
      "site_path".to_string(),
      mappings["indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2~en-arnold"]
        .1
        .clone(),
    );
    let moved = build_moved_indike_updates(&mappings, &[r1, r2]);
    assert_eq!(moved.len(), 1);
    assert_eq!(
      moved["indike:in.lit.kavya.khanda.gitakavya.gitagovinda-2!mananka"],
      (
        "https://vishvasa.github.io/old/location/".to_string(),
        site_path.clone()
      )
    );

    let _ = fs::remove_dir_all(&tmp);
  }
}
