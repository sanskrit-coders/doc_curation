//! Port of `doc_curation.blog.json_importer`.

use curation_utils::file_helper::clean_file_path;
use md_curation::file::{MdFile, Metadata};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub fn json_obj_to_post(
    obj: &Map<String, Value>,
    dest_dir: &Path,
    post_field_to_json_field: &BTreeMap<String, String>,
    section_fields: &[String],
    dry_run: bool,
) -> Result<(), String> {
    let mut metadata = Metadata::new();
    for (post_field, json_field) in post_field_to_json_field {
        let Some(val) = obj.get(json_field) else {
            continue;
        };
        if post_field.contains("date") {
            if let Some(s) = val.as_str() {
                let trunc: String = s.chars().take(10).collect();
                if !trunc.is_empty() {
                    metadata.insert(post_field.clone(), Value::String(trunc));
                }
            }
        } else if !val.is_null() && val.as_str().map(|s| !s.is_empty()).unwrap_or(true) {
            metadata.insert(post_field.clone(), val.clone());
        }
    }

    let mut content = String::new();
    for field in section_fields {
        let text = obj.get(field).and_then(|v| v.as_str()).unwrap_or("");
        if text.is_empty() {
            continue;
        }
        content.push_str(&format!("\n## {field}\n{}\n\n", text.replace('\n', "\n\n")));
    }

    let title = metadata
        .get("title")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing title in metadata".to_string())?;
    let mut file_name = title.replace('/', "\\").replace('\n', " ");
    if let Some(ds) = metadata.get("date_start").and_then(|v| v.as_str()) {
        file_name = format!("{ds}_{file_name}");
    }
    let raw_path = dest_dir.join(format!("{file_name}.md"));
    let cleaned = clean_file_path(&raw_path.to_string_lossy());
    let mut md_file = MdFile::new(cleaned, None);
    md_file
        .dump_to_file(&metadata, &content, dry_run, false)
        .map_err(|e| e.to_string())
}

pub fn dump_posts(
    objs: &[Map<String, Value>],
    dest_dir: &Path,
    post_field_to_json_field: &BTreeMap<String, String>,
    section_fields: &[String],
    dry_run: bool,
) -> Result<(), String> {
    for obj in objs {
        json_obj_to_post(obj, dest_dir, post_field_to_json_field, section_fields, dry_run)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_json_obj_to_post_writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut obj = Map::new();
        obj.insert("heading".into(), json!("My/Post"));
        obj.insert("created".into(), json!("2024-05-01T12:00:00Z"));
        obj.insert("body".into(), json!("Line 1\nLine 2"));

        let mut mapping = BTreeMap::new();
        mapping.insert("title".into(), "heading".into());
        mapping.insert("date_start".into(), "created".into());

        json_obj_to_post(
            &obj,
            dir.path(),
            &mapping,
            &["body".into()],
            false,
        )
        .unwrap();

        let md_files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("md"))
            .collect();
        assert_eq!(md_files.len(), 1);
        let txt = std::fs::read_to_string(md_files[0].path()).unwrap();
        assert!(txt.contains("## body"));
        assert!(txt.contains("Line 1\n\nLine 2"));
    }
}
