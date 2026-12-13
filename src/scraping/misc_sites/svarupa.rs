//! Pure helpers for `doc_curation.scraping.misc_sites.svarupa`.
//! HTTP client/token/browser extraction stay in Python.

use fancy_regex::Regex;
use serde_json::{json, Map, Value};

pub fn to_madhyandina_svara(text: &str) -> String {
    text.trim().replace('\u{0952}', "\u{1CD8}")
}

pub fn clean_overview_html(html_text: Option<&str>) -> String {
    let Some(html_text) = html_text else { return String::new(); };
    if html_text.is_empty() { return String::new(); }
    let mut s = Regex::new(r"(?is)</p>\s*<p\b[^>]*>").unwrap().replace_all(html_text, "\n\n").to_string();
    s = Regex::new(r"(?is)<br\s*/?>").unwrap().replace_all(&s, "\n").to_string();
    s = Regex::new(r"(?is)</?p\b[^>]*>").unwrap().replace_all(&s, "").to_string();
    s = Regex::new(r"(?is)<[^>]+>").unwrap().replace_all(&s, "").to_string();
    s = html_unescape(&s);
    s.trim().to_string()
}

fn html_unescape(s: &str) -> String {
    // minimal entities used in tests/data
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn extract_group_commentaries(groups: &Value) -> Vec<Value> {
    let mut comms: Vec<Value> = Vec::new();
    let Some(groups_arr) = groups.as_array() else { return comms; };
    for grp in groups_arr {
        let Some(grp_obj) = grp.as_object() else { continue; };
        let Some(group_content) = grp_obj.get("groupContent").and_then(|v| v.as_array()) else { continue; };
        for item in group_content {
            let Some(item_obj) = item.as_object() else { continue; };
            if item_obj.get("name").and_then(|v| v.as_str()) != Some("commentary") { continue; }
            let Some(raw_values) = item_obj.get("value").and_then(|v| v.as_array()) else { continue; };
            for mahatma_entry in raw_values {
                let Some(me) = mahatma_entry.as_object() else { continue; };
                let mut vals: Vec<Value> = Vec::new();
                if let Some(data_arr) = me.get("data").and_then(|v| v.as_array()) {
                    for d in data_arr {
                        let Some(dobj) = d.as_object() else { continue; };
                        if dobj.get("value").is_none() || dobj.get("value") == Some(&Value::Null) { continue; }
                        let mut vm = Map::new();
                        vm.insert("key".to_string(), dobj.get("key").cloned().unwrap_or(Value::Null));
                        vm.insert("source".to_string(), dobj.get("source").cloned().unwrap_or(Value::Null));
                        vm.insert("value".to_string(), dobj.get("value").cloned().unwrap_or(Value::Null));
                        vals.push(Value::Object(vm));
                    }
                }
                if !vals.is_empty() {
                    let mut cm = Map::new();
                    cm.insert("mahatmaId".to_string(), me.get("mahatmaId").cloned().unwrap_or(Value::Null));
                    cm.insert("mahatmaName".to_string(), me.get("mahatmaName").cloned().unwrap_or(Value::Null));
                    cm.insert("data".to_string(), Value::Array(vals));
                    comms.push(Value::Object(cm));
                }
            }
        }
    }
    comms
}

pub fn extract_mantra_view_summary(view_json: &Value) -> Option<Value> {
    let obj = view_json.as_object()?;
    let mut out = Map::new();
    out.insert("mantraIndex".to_string(), obj.get("mantraIndex").cloned().unwrap_or(Value::Null));
    out.insert("displayIndex".to_string(), obj.get("displayIndex").cloned().unwrap_or(Value::Null));
    let mut languages = Map::new();
    if let Some(lang_arr) = obj.get("language").and_then(|v| v.as_array()) {
        for lang in lang_arr {
            let Some(lang_obj) = lang.as_object() else { continue; };
            let Some(lang_name) = lang_obj.get("languageName").and_then(|v| v.as_str()) else { continue; };
            let mut entry = Map::new();
            for field in ["chanda", "devata", "rishi", "overview", "padapatha"] {
                if let Some(v) = lang_obj.get(field) {
                    if !v.is_null() && !(v.is_string() && v.as_str() == Some("")) {
                        entry.insert(field.to_string(), v.clone());
                    }
                }
            }
            let groups = lang_obj.get("groups").cloned().unwrap_or_else(|| json!([]));
            let comms = extract_group_commentaries(&groups);
            if !comms.is_empty() {
                entry.insert("commentary".to_string(), Value::Array(comms));
            }
            if !entry.is_empty() {
                languages.insert(lang_name.to_string(), Value::Object(entry));
            }
        }
    }
    out.insert("languages".to_string(), Value::Object(languages));
    Some(Value::Object(out))
}

pub fn extract_commentary_blocks(view_summary: &Value, language: &str, preferred_mahatma: Option<&str>) -> Vec<(String, String)> {
    let mut blocks: Vec<(String, String)> = Vec::new();
    let Some(obj) = view_summary.as_object() else { return blocks; };
    let lang_entry = obj.get("languages").and_then(|v| v.as_object()).and_then(|m| m.get(language)).and_then(|v| v.as_object());
    let Some(lang_entry) = lang_entry else { return blocks; };
    let preferred_norm = preferred_mahatma.map(|s| s.trim().to_string());
    let Some(commentary) = lang_entry.get("commentary").and_then(|v| v.as_array()) else { return blocks; };
    for comm in commentary {
        let Some(comm_obj) = comm.as_object() else { continue; };
        let name = comm_obj.get("mahatmaName").and_then(|v| v.as_str()).unwrap_or("").trim();
        let name = if name.is_empty() { "Commentary".to_string() } else { name.to_string() };
        if let Some(pref) = &preferred_norm {
            if &name != pref { continue; }
        }
        let mut parts: Vec<String> = Vec::new();
        if let Some(data_arr) = comm_obj.get("data").and_then(|v| v.as_array()) {
            for d in data_arr {
                let Some(dobj) = d.as_object() else { continue; };
                if let Some(val) = dobj.get("value") {
                    if val.is_null() { continue; }
                    let s = match val { Value::String(s) => s.clone(), _ => val.to_string() };
                    let cleaned = clean_overview_html(Some(&s));
                    if !cleaned.is_empty() { parts.push(cleaned); }
                }
            }
        }
        let joined = parts.join("\n\n");
        if !joined.is_empty() {
            blocks.push((name, joined));
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_madhyandina_svara() {
        let src = "ॐ स वै॒ संभारान्त्सं॒भरति ॥१॥";
        assert_eq!(to_madhyandina_svara(src), "ॐ स वै᳘ संभारान्त्सं᳘भरति ॥१॥");
        assert!(!to_madhyandina_svara(src).contains('\u{0952}'));
    }

    #[test]
    fn test_clean_overview_html() {
        assert_eq!(clean_overview_html(Some("<p>प्रथमकाण्डः</p>")), "प्रथमकाण्डः");
        assert_eq!(clean_overview_html(Some("<p>First.</p><p>Second &amp; third.<br/>Line 2</p>")), "First.\n\nSecond & third.\nLine 2");
        assert_eq!(clean_overview_html(None), "");
    }
}
