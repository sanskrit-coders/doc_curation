//! Download documents/PDFs from a Telegram channel with dedupe and resume (`doc_curation.scraping.telegram.channel_pdfs`).

use curation_utils::social::telegram::{
    download_documents_sync, fetch_messages_sync, plan_download_path, resolve_credentials,
};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub const DEFAULT_EXTENSIONS: &[&str] = &[".pdf"];

pub fn load_message_index(path: &Path) -> Result<Vec<Map<String, Value>>, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

pub fn save_message_index(messages: &[Map<String, Value>], path: &Path) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let body = format!("{}\n", serde_json::to_string_pretty(messages).unwrap());
    fs::write(path, body).map_err(|e| e.to_string())
}

pub fn fetch_message_index(
    chat: &str,
    limit: usize,
    extensions: &[String],
    tokens_toml: Option<&str>,
) -> Result<Vec<Map<String, Value>>, String> {
    let creds = resolve_credentials(None, None, None, None, None, tokens_toml)
        .map_err(|e| e.to_string())?;
    fetch_messages_sync(
        &creds,
        chat,
        None,
        limit,
        0,
        0,
        None,
        None,
        false,
        true,
        extensions,
        None,
    )
    .map_err(|e| e.to_string())
}

pub fn document_size(message: &Map<String, Value>) -> u64 {
    message
        .get("document")
        .and_then(|d| d.get("size_bytes"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
}

fn matches_extensions(filename: &str, extensions: &[&str]) -> bool {
    if extensions.is_empty() {
        return true;
    }
    let low = filename.to_lowercase();
    extensions.iter().any(|ext| {
        let e = if ext.starts_with('.') {
            ext.to_lowercase()
        } else {
            format!(".{}", ext.to_lowercase())
        };
        low.ends_with(&e)
    })
}

pub fn existing_sizes(dirs: &[PathBuf], extensions: &[&str]) -> HashSet<u64> {
    let mut sizes = HashSet::new();
    for root in dirs {
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if name.ends_with(".part") || !matches_extensions(&name, extensions) {
                continue;
            }
            if let Ok(md) = fs::metadata(entry.path()) {
                sizes.insert(md.len());
            }
        }
    }
    sizes
}

pub fn parse_download_log(path: &Path) -> HashSet<i64> {
    let mut done = HashSet::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return done;
    };
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if let Some(id) = v.get("id").and_then(|x| x.as_i64()) {
                done.insert(id);
            }
        }
    }
    done
}

pub fn read_size_snapshot(path: &Path) -> Result<HashSet<u64>, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut sizes = HashSet::new();
    match val {
        Value::Object(map) => {
            for k in map.keys() {
                if let Ok(n) = k.parse::<u64>() {
                    sizes.insert(n);
                }
            }
        }
        Value::Array(arr) => {
            for v in arr {
                if let Some(n) = v.as_u64() {
                    sizes.insert(n);
                } else if let Some(s) = v.as_str() {
                    if let Ok(n) = s.parse::<u64>() {
                        sizes.insert(n);
                    }
                }
            }
        }
        _ => return Err("size snapshot must be JSON list or dict".to_string()),
    }
    Ok(sizes)
}

pub fn logged_sizes(path: &Path) -> HashSet<u64> {
    let mut sizes = HashSet::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return sizes;
    };
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if let Some(sz) = v.get("size_bytes").and_then(|x| x.as_u64()) {
                if sz > 0 {
                    sizes.insert(sz);
                }
            }
        }
    }
    sizes
}

pub fn select_pending(
    messages: &[Map<String, Value>],
    extensions: &[&str],
    skip_sizes: &HashSet<u64>,
    done_ids: &HashSet<i64>,
    unique_by_size: bool,
) -> Vec<Map<String, Value>> {
    let mut rows = Vec::new();
    for m in messages {
        let Some(doc) = m.get("document").and_then(|d| d.as_object()) else {
            continue;
        };
        let fname = doc.get("filename").and_then(|v| v.as_str()).unwrap_or("");
        if !matches_extensions(fname, extensions) {
            continue;
        }
        let id = m.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        if done_ids.contains(&id) {
            continue;
        }
        if skip_sizes.contains(&document_size(m)) {
            continue;
        }
        rows.push(m.clone());
    }
    if unique_by_size {
        rows.sort_by(|a, b| {
            let ida = a.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let idb = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            idb.cmp(&ida)
        });
        let mut by_sz: HashMap<u64, Map<String, Value>> = HashMap::new();
        for m in rows {
            by_sz.entry(document_size(&m)).or_insert(m);
        }
        rows = by_sz.into_values().collect();
    }
    rows.sort_by_key(document_size);
    rows
}

#[allow(clippy::too_many_arguments)]
pub fn download_channel_pdfs(
    chat: &str,
    out_dir: &Path,
    dedupe_dirs: &[PathBuf],
    dedupe_sizes_file: Option<&Path>,
    extensions: &[String],
    index_file: Option<&Path>,
    log_file: Option<&Path>,
    unique_by_size: bool,
    limit: usize,
    retries: usize,
    stall_timeout: f64,
    file_timeout: Option<f64>,
    dry_run: bool,
    tokens_toml: Option<&str>,
) -> Result<Value, String> {
    let log_path = log_file
        .map(PathBuf::from)
        .unwrap_or_else(|| out_dir.join("download_log.jsonl"));
    if !dry_run {
        fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    }
    let ext_refs: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let messages = if let Some(idx_p) = index_file.filter(|p| p.exists()) {
        load_message_index(idx_p)?
    } else {
        let msgs = fetch_message_index(chat, 0, extensions, tokens_toml)?;
        if let Some(idx_p) = index_file {
            save_message_index(&msgs, idx_p)?;
        }
        msgs
    };
    let mut skip_sizes = existing_sizes(dedupe_dirs, &ext_refs);
    skip_sizes.extend(logged_sizes(&log_path));
    if let Some(sf) = dedupe_sizes_file {
        skip_sizes.extend(read_size_snapshot(sf)?);
    }
    let done_ids = parse_download_log(&log_path);
    let mut pending = select_pending(&messages, &ext_refs, &skip_sizes, &done_ids, unique_by_size);
    if limit > 0 {
        pending.truncate(limit);
    }
    if dry_run {
        let mut items = Vec::new();
        let mut skipped_existing = 0usize;
        let mut bytes = 0u64;
        for m in &pending {
            let doc = m.get("document").and_then(|v| v.as_object());
            let fname = doc.and_then(|d| d.get("filename")).and_then(|v| v.as_str()).unwrap_or("");
            let id = m.get("id").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let sz = document_size(m);
            let (target, exists) = plan_download_path(out_dir, fname, id as i64, sz);
            if exists {
                skipped_existing += 1;
            } else {
                bytes += sz;
            }
            items.push(json!({
                "id": id,
                "filename": fname,
                "size_bytes": sz,
                "local_path": target,
                "status": if exists { "skipped_existing" } else { "would_download" },
            }));
        }
        return Ok(json!({
            "queued": pending.len(),
            "downloaded": 0,
            "failed": 0,
            "skipped_existing": skipped_existing,
            "bytes": bytes,
            "items": items,
        }));
    }

    let creds = resolve_credentials(None, None, None, None, None, tokens_toml)
        .map_err(|e| e.to_string())?;
    let res = download_documents_sync(
        &creds,
        chat,
        out_dir,
        None,
        limit,
        0,
        0,
        None,
        None,
        false,
        extensions,
        false,
        false,
        Some(&log_path),
        retries,
        stall_timeout,
        file_timeout,
    )
    .map_err(|e| e.to_string())?;
    Ok(Value::Object(res))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_msg(id: i64, fname: &str, sz: u64) -> Map<String, Value> {
        let mut doc = Map::new();
        doc.insert("filename".into(), json!(fname));
        doc.insert("size_bytes".into(), json!(sz));
        let mut m = Map::new();
        m.insert("id".into(), json!(id));
        m.insert("document".into(), Value::Object(doc));
        m
    }

    #[test]
    fn test_log_sizes_and_select_pending() {
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("download_log.jsonl");
        fs::write(
            &log,
            "{\"id\": 5, \"filename\": \"a.pdf\"}\nnot json\n{\"filename\": \"x\"}\n\n",
        )
        .unwrap();
        assert_eq!(parse_download_log(&log), HashSet::from([5]));

        fs::create_dir_all(tmp.path().join("sub")).unwrap();
        fs::write(tmp.path().join("a.pdf"), vec![b'x'; 123]).unwrap();
        fs::write(tmp.path().join("sub/b.PDF"), vec![b'y'; 456]).unwrap();
        fs::write(tmp.path().join("c.txt"), vec![b'z'; 789]).unwrap();
        fs::write(tmp.path().join("d.pdf.part"), vec![b'w'; 11]).unwrap();
        assert_eq!(existing_sizes(&[tmp.path().to_path_buf()], DEFAULT_EXTENSIONS), HashSet::from([123, 456]));

        let msgs = vec![
            mk_msg(30, "dup_old.pdf", 100),
            mk_msg(31, "dup.pdf", 100),
            mk_msg(32, "big.pdf", 500),
            mk_msg(33, "img.jpg", 50),
        ];
        let pending = select_pending(&msgs, DEFAULT_EXTENSIONS, &HashSet::new(), &HashSet::new(), true);
        let ids: Vec<i64> = pending.iter().map(|m| m["id"].as_i64().unwrap()).collect();
        assert_eq!(ids, vec![31, 32]);
    }
}

