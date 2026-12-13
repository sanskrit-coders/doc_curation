//! Port of `doc_curation.book_data`.
//! Reads JSON/TOML book structure data and computes subunit lists/paths.

use serde_json::Value as JsonValue;
use std::fs;
use std::path::Path;

use crate::{DocError, Result};

pub fn get_subunit_data(file_path: &Path, unit_path_list: &[String]) -> Result<Option<JsonValue>> {
  let text = fs::read_to_string(file_path).map_err(|e| DocError::msg(format!("{}: {}", file_path.display(), e)))?;
  let mut unit_data: JsonValue = if file_path.extension().and_then(|s| s.to_str()) == Some("json") {
    serde_json::from_str(&text).map_err(|e| DocError::msg(format!("{}: {}", file_path.display(), e)))?
  } else if file_path.extension().and_then(|s| s.to_str()) == Some("toml") {
    let tv: toml::Value = toml::from_str(&text).map_err(|e| DocError::msg(format!("{}: {}", file_path.display(), e)))?;
    // convert via serde
    serde_json::to_value(tv).map_err(|e| DocError::msg(e.to_string()))?
  } else {
    return Err(DocError::msg(format!("Unsupported file type: {}", file_path.display())));
  };
  for unit in unit_path_list {
    let key = unit.to_string();
    match &unit_data {
      JsonValue::Object(map) => {
        if !map.contains_key(&key) { return Ok(None); }
        unit_data = map.get(&key).cloned().unwrap();
      }
      _ => return Ok(None),
    }
  }
  Ok(Some(unit_data))
}

pub fn get_subunit_list(file_path: &Path, unit_path_list: &[String], length_fields: &[String]) -> Result<Vec<i64>> {
  let unit_data = match get_subunit_data(file_path, unit_path_list)? {
    None => return Ok(vec![]),
    Some(v) => v,
  };
  if let JsonValue::Object(map) = &unit_data {
    for field in length_fields {
      if let Some(v) = map.get(field) {
        if let Some(n) = v.as_i64() {
          return Ok((1..=n).collect());
        }
        if let Some(n) = v.as_u64() {
          return Ok((1..=(n as i64)).collect());
        }
      }
    }
  }
  Ok(vec![])
}

pub fn get_subunit_path_list(file_path: &Path, unit_path_list: &[String]) -> Result<Vec<Vec<i64>>> {
  let subunit_list = get_subunit_list(file_path, unit_path_list, &["length".to_string()])?;
  if subunit_list.is_empty() {
    return Ok(vec![]);
  }
  let mut subunit_path_list: Vec<Vec<i64>> = Vec::new();
  for subunit in subunit_list {
    let mut next_path = unit_path_list.to_vec();
    next_path.push(subunit.to_string());
    let subsub = get_subunit_path_list(file_path, &next_path)?;
    if subsub.is_empty() {
      subunit_path_list.push(vec![subunit]);
    } else {
      for mut subsubunit_path in subsub {
        let mut v = vec![subunit];
        v.append(&mut subsubunit_path);
        subunit_path_list.push(v);
      }
    }
  }
  Ok(subunit_path_list)
}

/// Traverse dir_path and dump a JSON structure counting numbered files.
pub fn dump_structure(dir_path: &Path, output_file: &Path) -> Result<()> {
  fn traverse_dir(path: &Path) -> JsonValue {
    let mut dir_structure = serde_json::Map::new();
    let mut entries: Vec<_> = fs::read_dir(path).ok().into_iter().flat_map(|rd| rd.flatten()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
      let item_path = entry.path();
      let item_name = entry.file_name().to_string_lossy().to_string();
      if item_path.is_dir() {
        dir_structure.insert(item_name, traverse_dir(&item_path));
      } else if item_path.is_file() {
        if item_name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
          let cur = dir_structure.get("length").and_then(|v| v.as_i64()).unwrap_or(0);
          dir_structure.insert("length".to_string(), JsonValue::from(cur + 1));
        }
      }
    }
    JsonValue::Object(dir_structure)
  }
  let structure = traverse_dir(dir_path);
  let out = serde_json::to_string_pretty(&structure).map_err(|e| DocError::msg(e.to_string()))?;
  fs::write(output_file, out).map_err(|e| DocError::msg(format!("{}: {}", output_file.display(), e)))?;
  Ok(())
}
