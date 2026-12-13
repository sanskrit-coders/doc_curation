//! Port of `doc_curation.scraping.html_scraper.css`.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Group CSS class ids by their (optionally filtered) definition JSON string.
/// Returns a map from definition JSON string to sorted list of class ids.
pub fn group_equivalent_classes(css_dict: &Map<String, Value>, filter_keys: Option<&[String]>) -> BTreeMap<String, Vec<String>> {
    let mut definition_to_class: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (class_id, definition) in css_dict.iter() {
        let def_filtered = match filter_keys {
            Some(keys) => {
                let mut m = Map::new();
                if let Some(obj) = definition.as_object() {
                    for k in keys {
                        if let Some(v) = obj.get(k) {
                            m.insert(k.clone(), v.clone());
                        }
                    }
                }
                Value::Object(m)
            }
            None => definition.clone(),
        };
        let def_str = serde_json::to_string(&def_filtered).unwrap_or_else(|_| "{}".to_string());
        definition_to_class.entry(def_str).or_default().push(class_id.clone());
    }
    for v in definition_to_class.values_mut() {
        v.sort();
        v.dedup();
    }
    definition_to_class
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn test_group_equivalent_classes() {
        let mut m = Map::new();
        m.insert("a".to_string(), json!({"color":"red","size":"1"}));
        m.insert("b".to_string(), json!({"color":"red","size":"1"}));
        m.insert("c".to_string(), json!({"color":"blue","size":"1"}));
        let g = group_equivalent_classes(&m, None);
        assert_eq!(g.len(), 2);
    }
}
