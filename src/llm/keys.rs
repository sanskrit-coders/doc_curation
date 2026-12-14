//! Pure TOML key-ledger surgery and error/limit parsing helpers for `doc_curation.llm.gemini.keys`.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::OnceLock;
use toml::Value;

pub fn status_kind(status: &str) -> Option<&'static str> {
  static RE: OnceLock<Regex> = OnceLock::new();
  let re = RE.get_or_init(|| Regex::new(r"(?i)^\s*(DEAD|QUOTA EXCEEDED)\b").unwrap());
  let caps = re.captures(status)?;
  let m = caps.get(1)?.as_str();
  if m.eq_ignore_ascii_case("DEAD") {
    Some("dead")
  } else {
    Some("quota")
  }
}

pub fn extract_limit_from_error(text: &str) -> Option<i64> {
  static R1: OnceLock<Regex> = OnceLock::new();
  static R2: OnceLock<Regex> = OnceLock::new();
  let r1 = R1.get_or_init(|| Regex::new(r"'quotaValue'\s*:\s*'(\d+)'").unwrap());
  if let Some(c) = r1.captures(text) {
    if let Ok(v) = c.get(1).unwrap().as_str().parse::<i64>() {
      return Some(v);
    }
  }
  let r2 = R2.get_or_init(|| Regex::new(r"\blimit\s*:\s*(\d+)\b").unwrap());
  if let Some(c) = r2.captures(text) {
    if let Ok(v) = c.get(1).unwrap().as_str().parse::<i64>() {
      return Some(v);
    }
  }
  None
}

pub fn extract_model_from_error(text: &str, fallback_model: Option<&str>) -> Option<String> {
  static R1: OnceLock<Regex> = OnceLock::new();
  static R2: OnceLock<Regex> = OnceLock::new();
  let r1 = R1.get_or_init(|| Regex::new(r"'model'\s*:\s*'([^']+)'").unwrap());
  if let Some(c) = r1.captures(text) {
    let m = c.get(1).unwrap().as_str();
    return Some(m.strip_prefix("models/").unwrap_or(m).to_string());
  }
  let r2 = R2.get_or_init(|| Regex::new(r"\bmodel:\s*([A-Za-z0-9_.\-]+)").unwrap());
  if let Some(c) = r2.captures(text) {
    let m = c.get(1).unwrap().as_str();
    return Some(m.strip_prefix("models/").unwrap_or(m).to_string());
  }
  fallback_model.map(|m| m.strip_prefix("models/").unwrap_or(m).to_string())
}

pub fn effective_cap(limit: Option<i64>, pct: Option<f64>) -> Option<i64> {
  let lim = limit?;
  let p = pct?;
  if lim == 0 {
    return Some(0);
  }
  if lim < 0 {
    return None;
  }
  if p <= 0.0 {
    return Some(0);
  }
  if p >= 100.0 {
    return Some(lim);
  }
  Some(((lim as f64) * p / 100.0) as i64)
}

pub fn extract_retry_delay_from_text(text: &str) -> Option<f64> {
  static R1: OnceLock<Regex> = OnceLock::new();
  static R2: OnceLock<Regex> = OnceLock::new();
  let r1 = R1.get_or_init(|| Regex::new(r"'retryDelay':\s*'(\d+)s'").unwrap());
  if let Some(c) = r1.captures(text) {
    if let Ok(v) = c.get(1).unwrap().as_str().parse::<f64>() {
      return Some(v);
    }
  }
  let r2 = R2.get_or_init(|| Regex::new(r"Please retry in ([\d.]+)s").unwrap());
  if let Some(c) = r2.captures(text) {
    if let Ok(v) = c.get(1).unwrap().as_str().parse::<f64>() {
      return Some(v);
    }
  }
  None
}

pub fn format_toml_value(val: &Value) -> String {
  match val {
    Value::Boolean(b) => if *b { "true" } else { "false" }.to_string(),
    Value::Integer(i) => i.to_string(),
    Value::Float(f) => format!("{f}"),
    Value::String(s) => {
      let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
      format!("\"{escaped}\"")
    }
    other => other.to_string(),
  }
}

fn atomic_write_preserve_mode(path: &Path, content: &str, mode: u32) -> Result<(), String> {
  let tmp = Path::new(&format!("{}.tmp", path.display())).to_path_buf();
  fs::write(&tmp, content).map_err(|e| format!("write {}: {e}", tmp.display()))?;
  fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))?;
  let mut perms = fs::metadata(path)
    .map_err(|e| format!("stat {}: {e}", path.display()))?
    .permissions();
  perms.set_mode(mode);
  fs::set_permissions(path, perms).map_err(|e| format!("chmod {}: {e}", path.display()))?;
  Ok(())
}

pub fn record_toml_limit(
  keys_file: &Path,
  tier: &str,
  limit_name: &str,
  value: i64,
  model_id: Option<&str>,
) -> Result<bool, String> {
  if !keys_file.exists() {
    return Ok(false);
  }
  let orig_mode = fs::metadata(keys_file)
    .map_err(|e| format!("stat {}: {e}", keys_file.display()))?
    .permissions()
    .mode()
    & 0o777;
  let raw = fs::read_to_string(keys_file).map_err(|e| format!("read {}: {e}", keys_file.display()))?;
  let mut parts: Vec<String> = raw.split('\n').map(|s| s.to_string()).collect();

  let section = format!("limits.gemini.{tier}");
  let target: Vec<&str> = section.split('.').collect();
  let key_lhs = match model_id {
    Some(mid) => format!("\"{mid}\""),
    None => limit_name.to_string(),
  };

  let header_re = Regex::new(r"^[ \t]*\[([^\[\]]+)\][ \t]*$").unwrap();
  let key_pat = match model_id {
    Some(mid) => format!(
      r#"^\s*(?:"{}"|{})\s*=\s*(.*)$"#,
      regex::escape(mid),
      regex::escape(mid)
    ),
    None => format!(r"^\s*{}\s*=\s*(.*)$", regex::escape(limit_name)),
  };
  let key_re = Regex::new(&key_pat).unwrap();

  let mut current: Option<Vec<String>> = None;
  let mut section_start: Option<usize> = None;
  let mut section_end: usize = parts.len();
  let mut found_idx: Option<usize> = None;

  for (idx, line) in parts.iter().enumerate() {
    if let Some(h) = header_re.captures(line) {
      if current.as_ref().map(|c| c.iter().map(|s| s.as_str()).collect::<Vec<_>>() == target).unwrap_or(false)
        && section_end == parts.len()
      {
        section_end = idx;
      }
      let inner = h.get(1).unwrap().as_str().trim();
      let cur: Vec<String> = inner.split('.').map(|p| p.trim().to_string()).collect();
      if cur.iter().map(|s| s.as_str()).collect::<Vec<_>>() == target {
        section_start = Some(idx);
      }
      current = Some(cur);
      continue;
    }
    let in_target = current
      .as_ref()
      .map(|c| c.iter().map(|s| s.as_str()).collect::<Vec<_>>() == target)
      .unwrap_or(false);
    if in_target && !line.trim_start().starts_with('#') && key_re.is_match(line) {
      found_idx = Some(idx);
      break;
    }
  }

  if let Some(fidx) = found_idx {
    if model_id.is_some() {
      let inline_re = Regex::new(r"^(\s*\S+\s*=\s*)(\{.*\})(.*)$").unwrap();
      let existing = parts[fidx].clone();
      if let Some(c) = inline_re.captures(&existing) {
        let lhs_part = c.get(1).unwrap().as_str();
        let tbl_str = c.get(2).unwrap().as_str();
        let trail = c.get(3).unwrap().as_str();
        let parsed: Option<Value> = format!("x = {tbl_str}")
          .parse::<toml::Table>()
          .ok()
          .and_then(|t| t.get("x").cloned());
        if let Some(Value::Table(mut tbl)) = parsed {
          if tbl.get(limit_name).and_then(|v| v.as_integer()) == Some(value) {
            return Ok(false);
          }
          tbl.insert(limit_name.to_string(), Value::Integer(value));
          let fields: Vec<String> = tbl
            .iter()
            .map(|(k, v)| format!("{k} = {}", format_toml_value(v)))
            .collect();
          parts[fidx] = format!("{lhs_part}{{{}}}{trail}", fields.join(", "));
        } else {
          parts[fidx] = format!("{key_lhs} = {{{limit_name} = {value}}}");
        }
      } else {
        parts[fidx] = format!("{key_lhs} = {{{limit_name} = {value}}}");
      }
    } else {
      let new_line = format!("{limit_name} = {value}");
      if parts[fidx].trim() == new_line {
        return Ok(false);
      }
      parts[fidx] = new_line;
    }
  } else if let Some(sstart) = section_start {
    let insert_line = if model_id.is_some() {
      format!("{key_lhs} = {{{limit_name} = {value}}}")
    } else {
      format!("{limit_name} = {value}")
    };
    let mut insert_at = section_end;
    while insert_at > sstart + 1 && parts[insert_at - 1].trim().is_empty() {
      insert_at -= 1;
    }
    parts.insert(insert_at, insert_line);
  } else {
    if let Some(last) = parts.last() {
      if !last.trim().is_empty() {
        parts.push(String::new());
      }
    }
    parts.push(format!("[{section}]"));
    parts.push(if model_id.is_some() {
      format!("{key_lhs} = {{{limit_name} = {value}}}")
    } else {
      format!("{limit_name} = {value}")
    });
  }

  atomic_write_preserve_mode(keys_file, &parts.join("\n"), orig_mode)?;
  Ok(true)
}

pub fn mark_key_status(
  keys_file: &Path,
  table_path: &str,
  key_name: &str,
  status: Option<&str>,
  retry_after: Option<i64>,
  ist_now_iso: &str,
) -> Result<bool, String> {
  let orig_mode = fs::metadata(keys_file)
    .map_err(|e| format!("stat {}: {e}", keys_file.display()))?
    .permissions()
    .mode()
    & 0o777;
  let raw = fs::read_to_string(keys_file).map_err(|e| format!("read {}: {e}", keys_file.display()))?;
  let target: Vec<&str> = table_path.split('.').collect();

  let header_re = Regex::new(r"^[ \t]*\[([^\[\]]+)\][ \t]*$").unwrap();
  let key_re = FRegex::new(&format!(r"(?s)^(\s*){}\s*=\s*(.*)$", fancy_regex::escape(key_name))).unwrap();
  let str_re = FRegex::new(r#"(?s)^("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')(.*)$"#).unwrap();
  let inline_re = FRegex::new(r"(?s)^(\{.*\})(.*)$").unwrap();
  let inner_key_re = FRegex::new(r#"\bkey\s*=\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')"#).unwrap();

  let mut current: Option<Vec<String>> = None;
  let mut changed = false;
  let mut out: Vec<String> = Vec::new();

  for line in raw.split('\n') {
    if let Some(h) = header_re.captures(line) {
      let inner = h.get(1).unwrap().as_str().trim();
      let cur = if inner.len() >= 2
        && ((inner.starts_with('"') && inner.ends_with('"'))
          || (inner.starts_with('\'') && inner.ends_with('\'')))
      {
        vec![inner[1..inner.len() - 1].to_string()]
      } else {
        inner.split('.').map(|p| p.trim().to_string()).collect()
      };
      current = Some(cur);
      out.push(line.to_string());
      continue;
    }
    let in_target = current
      .as_ref()
      .map(|c| c.iter().map(|s| s.as_str()).collect::<Vec<_>>() == target)
      .unwrap_or(false);
    if in_target && !line.trim_start().starts_with('#') {
      if let Ok(Some(m)) = key_re.captures(line) {
        let indent = m.get(1).unwrap().as_str();
        let value = m.get(2).unwrap().as_str().trim();
        let mut secret: Option<String> = None;
        let mut extras: Vec<(String, Value)> = Vec::new();
        let mut trailing = String::new();

        if let Ok(Some(sm)) = str_re.captures(value) {
          secret = Some(sm.get(1).unwrap().as_str().to_string());
          trailing = sm.get(2).unwrap().as_str().to_string();
        } else if let Ok(Some(im)) = inline_re.captures(value) {
          let tbl_str = im.get(1).unwrap().as_str();
          if let Ok(Some(km)) = inner_key_re.captures(tbl_str) {
            secret = Some(km.get(1).unwrap().as_str().to_string());
            trailing = im.get(2).unwrap().as_str().to_string();
            if let Ok(tbl) = format!("x = {tbl_str}").parse::<toml::Table>() {
              if let Some(Value::Table(inner_tbl)) = tbl.get("x") {
                for (k, v) in inner_tbl {
                  if k != "key" && k != "status" && k != "retry_after" {
                    extras.push((k.clone(), v.clone()));
                  }
                }
              }
            }
          }
        }
        if let Some(sec) = secret {
          if trailing.trim().is_empty() || trailing.trim_start().starts_with('#') {
            let mut fields = vec![format!("key = {sec}")];
            for (ek, ev) in extras {
              fields.push(format!("{ek} = {}", format_toml_value(&ev)));
            }
            if let Some(st) = status {
              fields.push(format!("status = \"{st} - {ist_now_iso}\""));
              if let Some(ra) = retry_after {
                fields.push(format!("retry_after = {ra}"));
              }
            }
            out.push(format!("{indent}{key_name} = {{{}}}{trailing}", fields.join(", ")));
            changed = true;
            continue;
          }
        }
      }
    }
    out.push(line.to_string());
  }

  if !changed {
    return Ok(false);
  }
  atomic_write_preserve_mode(keys_file, &out.join("\n"), orig_mode)?;
  Ok(true)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_status_and_extract() {
    assert_eq!(status_kind("DEAD - bad"), Some("dead"));
    assert_eq!(status_kind("QUOTA EXCEEDED - 2026Z"), Some("quota"));
    assert_eq!(status_kind("ok"), None);
    assert_eq!(
      extract_limit_from_error("429 'quotaValue': '20', 'model': 'models/gemini-3-flash'"),
      Some(20)
    );
    assert_eq!(
      extract_model_from_error("'model': 'models/gemini-3-flash'", None).as_deref(),
      Some("gemini-3-flash")
    );
    assert_eq!(effective_cap(Some(20), Some(90.0)), Some(18));
  }
}
