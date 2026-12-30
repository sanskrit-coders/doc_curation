//! Pure-Rust Pramāṇa bulk mirror & incremental updater
//! ported from `doc_curation_projects/sites/pramana_sync.py`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use chrono::Utc;
use reqwest::blocking::Client;
use reqwest::header::{ETAG, IF_NONE_MATCH, RETRY_AFTER};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

pub const DEFAULT_PRAMANA_BASE: &str = "https://indike.org/pramana";
const UA: &str = "pramana-sync/1 (+https://indike.org/pramana/about/api)";
const STATE_FILE: &str = ".pramana-sync.json";
const META: &str = "metadata.json";
const TEXT: &str = "text.md";
const PASSAGES: &str = "_passages";
const SECTION_TEXT: &str = "_.md";

pub fn doc_dir(path: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in path.chars() {
        if matches!(ch, '.' | '*' | '!' | '~') {
            out.push(std::mem::take(&mut cur));
            match ch {
                '*' => out.push("_recensions".to_string()),
                '!' => out.push("_commentaries".to_string()),
                '~' => out.push("_translations".to_string()),
                _ => {}
            }
        } else {
            cur.push(ch);
        }
    }
    out.push(cur);
    out.join("/")
}

pub fn passage_path(doc_path: &str, loc: &str, section: bool) -> String {
    let parts: Vec<String> = loc
        .split('.')
        .map(|p| {
            if p.starts_with('_') {
                format!("_{p}")
            } else {
                p.to_string()
            }
        })
        .collect();
    let prefix = if parts.len() > 1 {
        parts[..parts.len() - 1].join("/")
    } else {
        String::new()
    };
    let base = format!("{}/{PASSAGES}/{prefix}", doc_dir(doc_path));
    let base = base.trim_end_matches('/');
    let last = parts.last().map(String::as_str).unwrap_or("");
    if section {
        format!("{base}/{last}")
    } else {
        format!("{base}/{last}.md")
    }
}

pub fn quote_path(path: &str) -> String {
    if path.is_empty() {
        return "%2F".to_string();
    }
    percent_encoding::utf8_percent_encode(path, percent_encoding::NON_ALPHANUMERIC)
        .to_string()
        .replace("%2E", ".")
        .replace("%2A", "*")
        .replace("%21", "!")
        .replace("%7E", "~")
        .replace("%40", "@")
        .replace("%2D", "-")
        .replace("%5F", "_")
}

fn under(path: &str, parts: &[String]) -> bool {
    if parts.is_empty() {
        return true;
    }
    parts.iter().any(|p| {
        path == p
            || ['.', '*', '!', '~']
                .iter()
                .any(|sep| path.starts_with(&format!("{p}{sep}")))
    })
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(UA)
        .build()
        .map_err(|e| e.to_string())
}

fn http_get(
    client: &Client,
    base: &str,
    url_or_path: &str,
    if_none_match: Option<&str>,
    tries: usize,
) -> Result<(u16, Option<String>, Vec<u8>), String> {
    let url = if url_or_path.starts_with('/') {
        format!("{}{}", base.trim_end_matches('/'), url_or_path)
    } else {
        url_or_path.to_string()
    };
    let mut last_err = String::new();
    for k in 0..tries.max(1) {
        let mut req = client.get(&url);
        if let Some(etag) = if_none_match {
            req = req.header(IF_NONE_MATCH, etag);
        }
        match req.send() {
            Ok(resp) => {
                let status = resp.status().as_u16();
                if status == 304 {
                    return Ok((304, None, Vec::new()));
                }
                if matches!(status, 429 | 500 | 502 | 503 | 504) && k + 1 < tries {
                    let wait = resp
                        .headers()
                        .get(RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(1u64 << (k + 1))
                        .min(120);
                    std::thread::sleep(Duration::from_secs(wait));
                    continue;
                }
                if !resp.status().is_success() {
                    return Err(format!("HTTP {status} for {url}"));
                }
                let etag = resp
                    .headers()
                    .get(ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                let bytes = resp.bytes().map_err(|e| e.to_string())?.to_vec();
                return Ok((status, etag, bytes));
            }
            Err(e) => {
                last_err = e.to_string();
                if k + 1 < tries {
                    std::thread::sleep(Duration::from_secs((1u64 << (k + 1)).min(120)));
                }
            }
        }
    }
    Err(format!("GET failed for {url}: {last_err}"))
}

fn get_json(client: &Client, base: &str, url_or_path: &str) -> Result<Value, String> {
    let (_, _, bytes) = http_get(client, base, url_or_path, None, 6)?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

fn load_state(dir: &Path) -> Result<Value, String> {
    let f = dir.join(STATE_FILE);
    if !f.is_file() {
        return Ok(Value::Null);
    }
    let raw = fs::read_to_string(&f).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

fn save_state(dir: &Path, st: &Value) -> Result<(), String> {
    let f = dir.join(STATE_FILE);
    let tmp = dir.join(format!("{STATE_FILE}.tmp"));
    let body = serde_json::to_string_pretty(st).map_err(|e| e.to_string())?;
    fs::write(&tmp, body).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &f).map_err(|e| e.to_string())
}

fn dump_file_bytes(client: &Client, base: &str, dumps_src: &str, name: &str) -> Result<Vec<u8>, String> {
    if !dumps_src.is_empty() && !dumps_src.starts_with("http://") && !dumps_src.starts_with("https://") {
        return fs::read(Path::new(dumps_src).join(name)).map_err(|e| e.to_string());
    }
    let prefix = if dumps_src.is_empty() {
        format!("{}/api/v1/dumps", base.trim_end_matches('/'))
    } else {
        dumps_src.trim_end_matches('/').to_string()
    };
    let url = format!("{prefix}/{name}");
    Ok(http_get(client, base, &url, None, 6)?.2)
}

fn dump_file_to_path(
    client: &Client,
    base: &str,
    dumps_src: &str,
    name: &str,
    dest: &Path,
) -> Result<(), String> {
    if !dumps_src.is_empty() && !dumps_src.starts_with("http://") && !dumps_src.starts_with("https://") {
        fs::copy(Path::new(dumps_src).join(name), dest).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let prefix = if dumps_src.is_empty() {
        format!("{}/api/v1/dumps", base.trim_end_matches('/'))
    } else {
        dumps_src.trim_end_matches('/').to_string()
    };
    let url = format!("{prefix}/{name}");
    let tmp = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|s| s.to_str()).unwrap_or("dl")
    ));
    let mut resp = client
        .get(&url)
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut fh = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp, &mut fh).map_err(|e| e.to_string())?;
    fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

pub fn sync_init(
    dir: &Path,
    base: &str,
    parts: &[String],
    release: Option<&str>,
    form: &str,
    dumps: &str,
    keep: bool,
    open_only: bool,
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let client = http_client()?;
    let idx: Value = serde_json::from_slice(&dump_file_bytes(&client, base, dumps, "index.json")?)
        .map_err(|e| e.to_string())?;
    let rel = release
        .map(str::to_string)
        .or_else(|| idx.get("latest").and_then(|v| v.as_str()).map(str::to_string))
        .ok_or_else(|| "Missing latest release in dumps/index.json".to_string())?;
    let manifest: Value =
        serde_json::from_slice(&dump_file_bytes(&client, base, dumps, &format!("{rel}/manifest.json"))?)
            .map_err(|e| e.to_string())?;
    let files = manifest
        .get("files")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Missing files in manifest.json".to_string())?;
    let selected: Vec<&Value> = files
        .iter()
        .filter(|f| f.get("form").and_then(|v| v.as_str()) == Some(form))
        .filter(|f| {
            if parts.is_empty() {
                return true;
            }
            let fp = f.get("part").and_then(|v| v.as_str()).unwrap_or("");
            parts.iter().any(|p| {
                fp == p || fp.starts_with(&format!("{p}.")) || p.starts_with(&format!("{fp}."))
            })
        })
        .collect();
    let dl = dir.join(".downloads");
    fs::create_dir_all(&dl).map_err(|e| e.to_string())?;
    for f in selected {
        let rel_path = f.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let expected_bytes = f.get("bytes").and_then(|v| v.as_u64()).unwrap_or(0);
        let expected_sha = f.get("sha256").and_then(|v| v.as_str()).unwrap_or("");
        let fname = Path::new(rel_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("part.tar.zst");
        let local = dl.join(fname);
        let cached_ok = local.is_file()
            && fs::metadata(&local).map(|m| m.len()).unwrap_or(0) == expected_bytes
            && sha256_file(&local).map(|s| s == expected_sha).unwrap_or(false);
        if !cached_ok {
            dump_file_to_path(&client, base, dumps, &format!("{rel}/{rel_path}"), &local)?;
            if sha256_file(&local)? != expected_sha {
                return Err(format!("sha256 of {rel_path} differs from manifest"));
            }
        }
        if form == "md" {
            let st = Command::new("tar")
                .arg("--zstd")
                .arg("-xf")
                .arg(&local)
                .arg("-C")
                .arg(dir)
                .status()
                .map_err(|e| e.to_string())?;
            if !st.success() {
                return Err(format!("tar extraction failed for {}", local.display()));
            }
            if open_only {
                for ent in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
                    if ent.file_name().to_str() == Some(META) {
                        if let Ok(raw) = fs::read_to_string(ent.path()) {
                            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                                if !val.get("open_licence").and_then(|v| v.as_bool()).unwrap_or(false) {
                                    if let Some(parent) = ent.path().parent() {
                                        let txt = parent.join(TEXT);
                                        if txt.is_file() {
                                            let _ = fs::remove_file(txt);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if !keep {
            let _ = fs::remove_file(&local);
        }
    }
    let state = json!({
        "release": rel,
        "parts": parts,
        "form": form,
        "dumps": dumps,
        "base": base,
        "mode": "dump",
        "open_only": open_only,
        "created": Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
    });
    save_state(dir, &state)
}

fn write_doc(
    client: &Client,
    base: &str,
    dir: &Path,
    path: &str,
    node: &Value,
    keep_text: bool,
) -> Result<(), String> {
    let out = dir.join(doc_dir(path));
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let meta = node.get("metadata").cloned().unwrap_or_else(|| json!({}));
    fs::write(
        out.join(META),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?
        ),
    )
    .map_err(|e| e.to_string())?;
    let t = out.join(TEXT);
    if keep_text && node.get("own_text").and_then(|v| v.as_bool()).unwrap_or(false) {
        let (_, _, body) = http_get(
            client,
            base,
            &format!("/api/v1/nodes/{}/content?format=md", quote_path(path)),
            None,
            6,
        )?;
        fs::write(&t, body).map_err(|e| e.to_string())?;
    } else if t.is_file() {
        let _ = fs::remove_file(&t);
    }
    Ok(())
}

fn remove_doc(dir: &Path, path: &str) {
    let mut out = dir.join(doc_dir(path));
    for n in [META, TEXT] {
        let p = out.join(n);
        if p.is_file() {
            let _ = fs::remove_file(p);
        }
    }
    while out != dir && out.is_dir() {
        let empty = fs::read_dir(&out).map(|mut r| r.next().is_none()).unwrap_or(false);
        if !empty {
            break;
        }
        let _ = fs::remove_dir(&out);
        if let Some(p) = out.parent() {
            out = p.to_path_buf();
        } else {
            break;
        }
    }
}

pub fn sync_update(dir: &Path, base_override: Option<&str>) -> Result<(String, String, usize, usize), String> {
    let mut st = load_state(dir)?;
    if st.is_null() {
        return Err(format!("{} has no {STATE_FILE}: run init or mirror first", dir.display()));
    }
    let base = base_override
        .or_else(|| st.get("base").and_then(|v| v.as_str()))
        .unwrap_or(DEFAULT_PRAMANA_BASE)
        .to_string();
    let since = st
        .get("release")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let parts: Vec<String> = st
        .get("parts")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let open_only = st.get("open_only").and_then(|v| v.as_bool()).unwrap_or(false);
    let client = http_client()?;
    let mut cursor: Option<String> = None;
    let (mut total_changes, mut applied) = (0usize, 0usize);
    let mut current = since.clone();
    loop {
        let mut url = format!("/api/v1/changes?since={}&limit=5000", quote_path(&since));
        if let Some(ref c) = cursor {
            url.push_str(&format!("&cursor={c}"));
        }
        let r = get_json(&client, &base, &url)?;
        if let Some(c) = r.get("current").and_then(|v| v.as_str()) {
            current = c.to_string();
        }
        if let Some(changes) = r.get("changes").and_then(|v| v.as_array()) {
            for c in changes {
                total_changes += 1;
                let path = c.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let old = c.get("old_path").and_then(|v| v.as_str());
                if !(under(path, &parts) || old.map(|o| under(o, &parts)).unwrap_or(false)) {
                    continue;
                }
                let keep = c.get("open_licence").and_then(|v| v.as_bool()).unwrap_or(false) || !open_only;
                let op = c.get("op").and_then(|v| v.as_str()).unwrap_or("");
                if op == "removed" {
                    remove_doc(dir, path);
                } else if op == "moved" {
                    if let Some(o) = old {
                        let src = dir.join(doc_dir(o));
                        let dst = dir.join(doc_dir(path));
                        if src.exists() && !dst.exists() {
                            if let Some(p) = dst.parent() {
                                let _ = fs::create_dir_all(p);
                            }
                            let _ = fs::rename(&src, &dst);
                        } else if src.exists() {
                            remove_doc(dir, o);
                        }
                    }
                    let node = get_json(&client, &base, &format!("/api/v1/nodes/{}", quote_path(path)))?;
                    write_doc(&client, &base, dir, path, &node, keep)?;
                } else if let Ok(node) = get_json(&client, &base, &format!("/api/v1/nodes/{}", quote_path(path))) {
                    if node.get("path").and_then(|v| v.as_str()) != Some(path) {
                        continue;
                    }
                    write_doc(&client, &base, dir, path, &node, keep)?;
                }
                applied += 1;
            }
        }
        cursor = r
            .get("next_cursor")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    if let Some(obj) = st.as_object_mut() {
        obj.insert("release".to_string(), json!(current));
        obj.insert(
            "updated".to_string(),
            json!(Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()),
        );
    }
    save_state(dir, &st)?;
    Ok((since, current, total_changes, applied))
}

fn api_children(client: &Client, base: &str, path: &str, passages: bool) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut url = format!("/api/v1/nodes/{}/children?limit=1000", quote_path(path));
        if passages {
            url.push_str("&passages=1");
        }
        if let Some(ref c) = cursor {
            url.push_str(&format!("&cursor={c}"));
        }
        let r = get_json(client, base, &url)?;
        if let Some(arr) = r.get("children").and_then(|v| v.as_array()) {
            out.extend(arr.iter().cloned());
        }
        cursor = r
            .get("next_cursor")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    Ok(out)
}

fn mirror_passages(client: &Client, base: &str, dir: &Path, doc: &str, reference: Option<&str>) -> Result<(), String> {
    let key = reference.unwrap_or(doc);
    for c in api_children(client, base, key, reference.is_none())? {
        let kind = c.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let fs_rel = c.get("fs").and_then(|v| v.as_str()).unwrap_or("");
        let cref = c.get("ref").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "section" {
            let sd = dir.join(fs_rel);
            fs::create_dir_all(&sd).map_err(|e| e.to_string())?;
            if c.get("has_text").and_then(|v| v.as_bool()).unwrap_or(false)
                || c.get("title").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false)
            {
                let (_, _, body) = http_get(client, base, &format!("/api/v1/nodes/{}/content", quote_path(cref)), None, 6)?;
                fs::write(sd.join(SECTION_TEXT), body).map_err(|e| e.to_string())?;
            }
            mirror_passages(client, base, dir, doc, Some(cref))?;
        } else {
            let f = dir.join(fs_rel);
            if let Some(p) = f.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let (_, _, body) = http_get(client, base, &format!("/api/v1/nodes/{}/content", quote_path(cref)), None, 6)?;
            fs::write(f, body).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn sync_mirror(
    dir: &Path,
    base: &str,
    root_path: &str,
    passages: bool,
    open_only: bool,
) -> Result<(usize, String), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut st = load_state(dir)?;
    if st.is_null() {
        st = json!({"mode": "mirror", "base": base, "parts": [], "etags": {}});
    }
    let client = http_client()?;
    let rel = get_json(&client, base, "/api/v1")?
        .get("release")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut todo = vec![root_path.to_string()];
    let mut n = 0usize;
    let mut etags: HashMap<String, String> = st
        .get("etags")
        .and_then(|v| v.as_object())
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();

    while let Some(path) = todo.pop() {
        let node = get_json(&client, base, &format!("/api/v1/nodes/{}", quote_path(&path)))?;
        let out = dir.join(doc_dir(&path));
        fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let meta = node.get("metadata").cloned().unwrap_or_else(|| json!({}));
        fs::write(
            out.join(META),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?
            ),
        )
        .map_err(|e| e.to_string())?;
        let own_text = node.get("own_text").and_then(|v| v.as_bool()).unwrap_or(false);
        let is_open = node.get("open_licence").and_then(|v| v.as_bool()).unwrap_or(false);
        if own_text && (!open_only || is_open) {
            let tag = if out.join(TEXT).is_file() {
                etags.get(&path).map(String::as_str)
            } else {
                None
            };
            let (code, new_etag, body) = http_get(
                &client,
                base,
                &format!("/api/v1/nodes/{}/content?format=md", quote_path(&path)),
                tag,
                6,
            )?;
            if code == 200 {
                fs::write(out.join(TEXT), body).map_err(|e| e.to_string())?;
                if let Some(et) = new_etag {
                    etags.insert(path.clone(), et);
                }
            }
            if passages {
                mirror_passages(&client, base, dir, &path, None)?;
            }
        }
        n += 1;
        if node.get("children_count").and_then(|v| v.as_u64()).unwrap_or(0) > 0 {
            let mut kids = api_children(&client, base, &path, false)?;
            kids.reverse();
            for c in kids {
                if let Some(p) = c.get("path").and_then(|v| v.as_str()) {
                    todo.push(p.to_string());
                }
            }
        }
    }
    let mut parts_set: HashSet<String> = st
        .get("parts")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    parts_set.insert(root_path.to_string());
    let mut parts_vec: Vec<String> = parts_set.into_iter().collect();
    parts_vec.sort();
    if let Some(obj) = st.as_object_mut() {
        obj.insert("parts".to_string(), json!(parts_vec));
        obj.insert("release".to_string(), json!(rel));
        obj.insert("etags".to_string(), json!(etags));
    }
    save_state(dir, &st)?;
    Ok((n, rel))
}

pub fn sync_plan(base: &str, path: &str, depth: usize, top: usize) -> Result<String, String> {
    let client = http_client()?;
    let node = get_json(&client, base, &format!("/api/v1/nodes/{}", quote_path(path)))?;
    let mut out = String::new();
    fn show(
        client: &Client,
        base: &str,
        n: &Value,
        depth: usize,
        top: usize,
        ind: &str,
        out: &mut String,
    ) -> Result<(), String> {
        let t = n.get("tree").and_then(|v| v.as_object());
        let p = n.get("path").and_then(|v| v.as_str()).unwrap_or("/");
        let kind = n.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let docs = t.and_then(|m| m.get("docs")).and_then(|v| v.as_u64()).unwrap_or(0);
        let md_b = t.and_then(|m| m.get("md_bytes")).and_then(|v| v.as_u64()).unwrap_or(0);
        let open_b = t.and_then(|m| m.get("open_md_bytes")).and_then(|v| v.as_u64()).unwrap_or(0);
        let words = t.and_then(|m| m.get("words")).and_then(|v| v.as_u64()).unwrap_or(0);
        let exact = t.and_then(|m| m.get("exact")).and_then(|v| v.as_bool()).unwrap_or(false);
        let est = if exact { "" } else { "  (estimate)" };
        out.push_str(&format!(
            "{ind}{p:50} {kind:11} docs {docs:>9}  md {:>10.1} MB  open {:>9.1} MB  words {words:>13}{est}\n",
            md_b as f64 / 1e6,
            open_b as f64 / 1e6
        ));
        if depth > 0 && n.get("children_count").and_then(|v| v.as_u64()).unwrap_or(0) > 0 {
            let mut kids = api_children(client, base, n.get("path").and_then(|v| v.as_str()).unwrap_or(""), false)?;
            kids.sort_by(|a, b| {
                let ab = a.get("tree").and_then(|v| v.get("md_bytes")).and_then(|v| v.as_u64()).unwrap_or(0);
                let bb = b.get("tree").and_then(|v| v.get("md_bytes")).and_then(|v| v.as_u64()).unwrap_or(0);
                bb.cmp(&ab)
            });
            for c in kids.iter().take(top) {
                show(client, base, c, depth - 1, top, &format!("{ind}  "), out)?;
            }
            if kids.len() > top {
                out.push_str(&format!("{ind}  … {} more\n", kids.len() - top));
            }
        }
        Ok(())
    }
    show(&client, base, &node, depth, top, "", &mut out)?;
    Ok(out)
}

pub fn sync_status(dir: &Path, base_override: Option<&str>) -> Result<String, String> {
    let mut st = load_state(dir)?;
    if st.is_null() {
        return Err(format!("no copy at {}", dir.display()));
    }
    let base = base_override
        .or_else(|| st.get("base").and_then(|v| v.as_str()))
        .unwrap_or(DEFAULT_PRAMANA_BASE)
        .to_string();
    let client = http_client()?;
    let cur = get_json(&client, &base, "/api/v1")?
        .get("release")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let rel = st.get("release").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if let Some(obj) = st.as_object_mut() {
        obj.remove("etags");
    }
    let mut out = serde_json::to_string_pretty(&st).map_err(|e| e.to_string())?;
    out.push('\n');
    out.push_str(&format!(
        "current release: {cur}{}\n",
        if cur == rel {
            String::new()
        } else {
            format!(" — run: doc-curation indike sync update {}", dir.display())
        }
    ));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_dir_and_passage_path_mapping() {
        assert_eq!(doc_dir("in.veda.rv~en-mt"), "in/veda/rv/_translations/en-mt");
        assert_eq!(doc_dir("in.lit.mbh!nilakantha*k"), "in/lit/mbh/_commentaries/nilakantha/_recensions/k");
        assert_eq!(
            passage_path("in.veda.rv", "1.1._intro", false),
            "in/veda/rv/_passages/1/1/__intro.md"
        );
    }
}
