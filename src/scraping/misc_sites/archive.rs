//! Pure helpers for `doc_curation.scraping.misc_sites.archive`.
//! Browser/download/PDF orchestration remains in Python.

use serde_json::{json, Map, Value};
use std::path::Path;

pub fn identifier_from_url(url_or_id: &str) -> String {
    let mut s = url_or_id.trim().to_string();
    if let Some(pos) = s.find("archive.org/details/") {
        s = s[pos + "archive.org/details/".len()..].to_string();
    }
    let s = s.trim_matches('/').to_string();
    let s = s.split('/').next().unwrap_or("").to_string();
    let s = s.split('?').next().unwrap_or("").to_string();
    let s = s.split('#').next().unwrap_or("").to_string();
    s
}

pub fn leaf_count(metadata: &Value) -> Option<i64> {
    let v = metadata.get("metadata")?.get("imagecount")?;
    match v {
        Value::String(s) => s.parse::<i64>().ok(),
        Value::Number(n) => n.as_i64(),
        _ => None,
    }
}

const CHROME_EPOCH_OFFSET_S: i64 = 11_644_473_600;

pub fn normalize_expires(expires: &Value) -> Option<i64> {
    let mut e: i64 = match expires {
        Value::Null => return None,
        Value::Number(n) => n.as_i64()?,
        Value::String(s) => s.parse::<i64>().ok()?,
        Value::Bool(_) => return None,
        _ => return None,
    };
    if e <= 0 {
        return None;
    }
    if e > 10_i64.pow(12) {
        e = e / 1_000_000 - CHROME_EPOCH_OFFSET_S;
    }
    if e <= 0 || e > 4_102_444_800 {
        return None;
    }
    Some(e)
}

pub fn leaf_path(image_dir: &str, leaf: i64) -> String {
    Path::new(image_dir).join(format!("{:04}.jpg", leaf)).to_string_lossy().to_string()
}

pub fn is_jpeg_file(path: &str) -> bool {
    let p = Path::new(path);
    let mut f = match std::fs::File::open(p) {
        Ok(f) => f,
        Err(_) => return false,
    };
    use std::io::Read;
    let mut buf = [0u8; 2];
    match f.read_exact(&mut buf) {
        Ok(_) => buf[0] == 0xff && buf[1] == 0xd8,
        Err(_) => false,
    }
}

fn playwright_cookie(name: &str, value: &str, domain: &str, path: &str, expires: &Value, secure: bool) -> Value {
    let mut m = Map::new();
    m.insert("name".to_string(), json!(name));
    m.insert("value".to_string(), json!(value));
    m.insert("domain".to_string(), json!(domain));
    m.insert("path".to_string(), json!(if path.is_empty() { "/" } else { path }));
    if let Some(exp) = normalize_expires(expires) {
        m.insert("expires".to_string(), json!(exp));
    }
    if secure {
        m.insert("secure".to_string(), json!(true));
    }
    Value::Object(m)
}

pub fn cookies_from_netscape_file(path: &str) -> Result<Vec<Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut cookies = Vec::new();
    for raw_line in text.lines() {
        let mut line = raw_line.to_string();
        let http_only = line.starts_with("#HttpOnly_");
        if http_only {
            line = line["#HttpOnly_".len()..].to_string();
        } else if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 7 {
            continue;
        }
        let domain = parts[0];
        let cpath = parts[2];
        let secure = parts[3].eq_ignore_ascii_case("TRUE");
        let expires_raw = parts[4];
        let name = parts[5];
        let value = parts[6];
        let expires_val = match expires_raw.parse::<i64>() {
            Ok(n) => Value::Number(n.into()),
            Err(_) => Value::String(expires_raw.to_string()),
        };
        cookies.push(playwright_cookie(name, value, domain, cpath, &expires_val, secure));
    }
    Ok(cookies)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_identifier_from_url() {
        assert_eq!(identifier_from_url("https://archive.org/details/cartoonguidetoch00gonirich/page/12/mode/2up"), "cartoonguidetoch00gonirich");
        assert_eq!(identifier_from_url("cartoonguidetoch00gonirich"), "cartoonguidetoch00gonirich");
        assert_eq!(identifier_from_url("https://archive.org/details/foo_bar/"), "foo_bar");
    }

    #[test]
    fn test_leaf_count() {
        assert_eq!(leaf_count(&json!({"metadata": {"imagecount": "264"}})), Some(264));
        assert_eq!(leaf_count(&json!({"metadata": {}})), None);
        assert_eq!(leaf_count(&json!({})), None);
    }

    #[test]
    fn test_normalize_expires() {
        assert_eq!(normalize_expires(&json!(1_800_000_000)), Some(1_800_000_000));
        let chrome_us: i64 = (1_800_000_000_i64 + 11_644_473_600_i64) * 1_000_000_i64;
        assert_eq!(normalize_expires(&json!(chrome_us)), Some(1_800_000_000));
        assert_eq!(normalize_expires(&json!(0)), None);
        assert_eq!(normalize_expires(&json!(-1)), None);
        assert_eq!(normalize_expires(&Value::Null), None);
        assert_eq!(normalize_expires(&json!("junk")), None);
    }
}
