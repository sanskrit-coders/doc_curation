use fancy_regex::Regex as FRegex;
use regex::Regex;
use reqwest::blocking::Client;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

const VIEW_URL_PREFIX: &str = "https://drive.google.com/file/d/";
const DIRECT_URL_PREFIX: &str = "https://drive.google.com/uc?id=";
const VIEWER_BASE: &str = "https://drive.google.com/viewer/";
const DRIVE_API_FILES: &str = "https://www.googleapis.com/drive/v3/files";
pub const DEFAULT_DRIVE_TOKEN_FILE: &str =
    "/home/vvasuki/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/tokens.json";
const JSON_PREFIX: &str = ")]}'\n";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

fn id_folder_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"/folders/([A-Za-z0-9_-]+)").unwrap())
}

fn id_file_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"/file/d/([A-Za-z0-9_-]+)").unwrap())
}
fn id_query_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"[?&]id=([A-Za-z0-9_-]+)").unwrap())
}
fn bare_id_re() -> &'static FRegex {
    static RE: OnceLock<FRegex> = OnceLock::new();
    RE.get_or_init(|| FRegex::new(r"^[A-Za-z0-9_-]{10,}$").unwrap())
}
fn upload_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"https://drive\.google\.com/viewer/upload\?ds(?:\\u003d|=)([A-Za-z0-9_\-%]+)").unwrap()
    })
}
fn title_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"<meta property="og:title" content="([^"]+)""#).unwrap())
}

/// Return the Drive file id from a share URL or a bare id.
pub fn extract_file_id(share_url_or_id: &str) -> Result<String, String> {
    let text = share_url_or_id.trim();
    for re in [id_file_re(), id_query_re()] {
        if let Ok(Some(caps)) = re.captures(text) {
            if let Some(m) = caps.get(1) {
                return Ok(m.as_str().to_string());
            }
        }
    }
    if bare_id_re().is_match(text).unwrap_or(false) {
        return Ok(text.to_string());
    }
    Err(format!("Could not find a Drive file id in: {:?}", text))
}

fn strip_json_prefix(text: &str, what: &str) -> Result<serde_json::Value, String> {
    let body = text
        .strip_prefix(JSON_PREFIX)
        .ok_or_else(|| format!("Unexpected {what} response: {:?}", &text[..text.len().min(120)]))?;
    serde_json::from_str(body).map_err(|e| format!("{what} JSON parse failed: {e}"))
}

fn new_http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())
}

fn try_direct_download(client: &Client, file_id: &str, output_path: &Path) -> Result<Option<PathBuf>, String> {
    let url = format!("{DIRECT_URL_PREFIX}{file_id}&export=download");
    let resp = client.get(&url).send().map_err(|e| e.to_string())?;
    let ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let disp = resp
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    if ctype.contains("application/pdf") && bytes.starts_with(b"%PDF") {
        let mut out = output_path.to_path_buf();
        let re_fn = Regex::new(r#"filename\*=UTF-8''([^;]+)|filename="?([^;"]+)"?"#).unwrap();
        if let Some(c) = re_fn.captures(&disp) {
            if out.file_name().and_then(|s| s.to_str()) == Some(&format!("{file_id}.pdf")) {
                if let Some(name) = c.get(1).or_else(|| c.get(2)).map(|m| m.as_str()) {
                    out = out.with_file_name(name);
                }
            }
        }
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(&out, &bytes).map_err(|e| e.to_string())?;
        return Ok(Some(out));
    }
    Ok(None)
}

fn get_viewer_session(client: &Client, file_id: &str) -> Result<(String, String, usize), String> {
    let view_url = format!("{VIEW_URL_PREFIX}{file_id}/view");
    let html = client
        .get(&view_url)
        .send()
        .map_err(|e| e.to_string())?
        .text()
        .map_err(|e| e.to_string())?;
    let m = upload_re().captures(&html).ok_or_else(|| {
        if html.contains("ServiceLogin") || (html.to_lowercase().contains("signin") && html.to_lowercase().contains("denied")) {
            "File is not shared publicly; sign-in required.".to_string()
        } else {
            "No viewer session found; is the link a public file share?".to_string()
        }
    })?;
    let ds = m.get(1).unwrap().as_str();
    let upload_url = format!("{VIEWER_BASE}upload?ds={ds}&ck=drive&dsmi=texmex&p=proj");
    let title = title_re()
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| format!("{file_id}.pdf"));

    let up_resp = client.get(&upload_url).send().map_err(|e| e.to_string())?;
    if !up_resp.status().is_success() {
        return Err(format!("viewer/upload failed: HTTP {}", up_resp.status()));
    }
    let endpoints = strip_json_prefix(&up_resp.text().map_err(|e| e.to_string())?, "viewer/upload")?;
    let meta_rel = endpoints["meta"].as_str().ok_or("missing endpoints.meta")?;
    let img_rel = endpoints["img"].as_str().ok_or("missing endpoints.img")?;
    let meta_url = format!("{VIEWER_BASE}{meta_rel}");
    let img_template = format!("{VIEWER_BASE}{img_rel}");

    let meta_resp = client.get(&meta_url).send().map_err(|e| e.to_string())?;
    if !meta_resp.status().is_success() {
        return Err(format!("viewer/meta failed: HTTP {}", meta_resp.status()));
    }
    let meta = strip_json_prefix(&meta_resp.text().map_err(|e| e.to_string())?, "viewer/meta")?;
    let pages = meta["pages"].as_u64().unwrap_or(0) as usize;
    if pages == 0 {
        return Err(format!("Unexpected page count in viewer/meta: {meta}"));
    }
    Ok((title, img_template, pages))
}

fn fetch_page_png(
    client: &Client,
    img_template: &str,
    page: usize,
    width: usize,
    max_retries: usize,
) -> Result<Vec<u8>, String> {
    let url = format!("{img_template}&page={page}&skiphighlight=true&w={width}");
    let mut last_err = String::new();
    for attempt in 1..=max_retries.max(1) {
        match client.get(&url).send() {
            Ok(resp) => {
                let st = resp.status();
                let ctype = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                match resp.bytes() {
                    Ok(body) => {
                        if st.is_success() && ctype.contains("image/") && body.starts_with(PNG_MAGIC) {
                            return Ok(body.to_vec());
                        }
                        last_err = format!("HTTP {st} {ctype}");
                    }
                    Err(e) => last_err = e.to_string(),
                }
            }
            Err(e) => last_err = e.to_string(),
        }
        std::thread::sleep(Duration::from_secs(1u64 << attempt.min(5)));
    }
    Err(format!("Page {page} failed after {max_retries} tries: {last_err}"))
}

pub fn download_drive_pdf(
    share_url_or_id: &str,
    output_path: Option<&Path>,
    width: usize,
    max_workers: usize,
    max_retries: usize,
    start_page: usize,
    end_page: Option<usize>,
    keep_images: bool,
    image_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    use rayon::prelude::*;

    let file_id = extract_file_id(share_url_or_id)?;
    let client = new_http_client()?;
    let tentative = match output_path {
        None => PathBuf::from(format!("{file_id}.pdf")),
        Some(p) if p.is_dir() => p.join(format!("{file_id}.pdf")),
        Some(p) => p.to_path_buf(),
    };
    if let Some(direct) = try_direct_download(&client, &file_id, &tentative)? {
        return Ok(direct);
    }

    let (title, img_template, total_pages) = get_viewer_session(&client, &file_id)?;
    let out_path = match output_path {
        None => std::env::current_dir().map_err(|e| e.to_string())?.join(&title),
        Some(p) if p.is_dir() => p.join(&title),
        Some(p) => p.to_path_buf(),
    };
    let last_page = end_page.map(|e| e.min(total_pages.saturating_sub(1))).unwrap_or(total_pages - 1);
    if start_page > last_page {
        return Err(format!("Empty page range: start={start_page}, end={last_page}, total={total_pages}"));
    }
    let pages: Vec<usize> = (start_page..=last_page).collect();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(max_workers.max(1).min(pages.len().max(1)))
        .build()
        .map_err(|e| e.to_string())?;
    let fetched: Vec<Result<(usize, Vec<u8>), String>> = pool.install(|| {
        pages
            .par_iter()
            .map(|&p| {
                let bytes = fetch_page_png(&client, &img_template, p, width, max_retries)?;
                Ok((p, bytes))
            })
            .collect()
    });
    let mut ordered = Vec::with_capacity(fetched.len());
    for item in fetched {
        ordered.push(item?);
    }
    ordered.sort_by_key(|(p, _)| *p);

    if keep_images {
        let img_dir = image_dir.map(PathBuf::from).unwrap_or_else(|| {
            out_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!("{}_pages", out_path.file_stem().and_then(|s| s.to_str()).unwrap_or("drive")))
        });
        fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;
        for (p, bytes) in &ordered {
            fs::write(img_dir.join(format!("page_{:04}.png", p + 1)), bytes).map_err(|e| e.to_string())?;
        }
    }

    let raw_list: Vec<Vec<u8>> = ordered.into_iter().map(|(_, b)| b).collect();
    crate::pdf::image_bytes_list_to_pdf(&raw_list, &out_path)?;
    Ok(out_path)
}

/// Extract a Google Drive folder id from a folder share URL, `?id=...` URL, or bare id.
pub fn extract_folder_id(share_url_or_id: &str) -> Result<String, String> {
    let text = share_url_or_id.trim();
    for re in [id_folder_re(), id_query_re()] {
        if let Ok(Some(caps)) = re.captures(text) {
            if let Some(m) = caps.get(1) {
                return Ok(m.as_str().to_string());
            }
        }
    }
    if bare_id_re().is_match(text).unwrap_or(false) {
        return Ok(text.to_string());
    }
    Err(format!("Could not find a Drive folder id in: {:?}", text))
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DriveDownloadedItem {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub local_path: PathBuf,
    pub bytes: u64,
    pub status: String,
}

pub fn export_spec_for_google_mime(mime_type: &str) -> Option<(&'static str, &'static str)> {
    match mime_type {
        "application/vnd.google-apps.document" => {
            Some(("application/vnd.openxmlformats-officedocument.wordprocessingml.document", ".docx"))
        }
        "application/vnd.google-apps.spreadsheet" => {
            Some(("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", ".xlsx"))
        }
        "application/vnd.google-apps.presentation" => {
            Some(("application/vnd.openxmlformats-officedocument.presentationml.presentation", ".pptx"))
        }
        _ => None,
    }
}

pub fn resolve_unique_download_path(
    out_dir: &Path,
    raw_name: &str,
    file_id: &str,
    mime_type: &str,
    used_paths: &mut std::collections::HashSet<PathBuf>,
) -> PathBuf {
    let mut clean_name = raw_name.replace(['/', '\\'], "_").trim().to_string();
    if clean_name.is_empty() {
        clean_name = file_id.to_string();
    }
    if mime_type == "application/pdf" && !clean_name.to_lowercase().ends_with(".pdf") {
        clean_name.push_str(".pdf");
    } else if let Some((_, ext)) = export_spec_for_google_mime(mime_type) {
        if !clean_name.to_lowercase().ends_with(ext) {
            clean_name.push_str(ext);
        }
    }
    let mut candidate = out_dir.join(&clean_name);
    if used_paths.contains(&candidate) {
        let p = Path::new(&clean_name);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(&clean_name);
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
        let short_id: String = file_id.chars().take(6).collect();
        let disambig = if ext.is_empty() {
            format!("{stem}_{short_id}")
        } else {
            format!("{stem}_{short_id}.{ext}")
        };
        candidate = out_dir.join(disambig);
    }
    used_paths.insert(candidate.clone());
    candidate
}

fn list_folder_children(
    client: &Client,
    token: &str,
    folder_id: &str,
) -> Result<Vec<serde_json::Value>, String> {
    let mut items = Vec::new();
    let mut page_token: Option<String> = None;
    loop {
        let mut req = client
            .get(DRIVE_API_FILES)
            .bearer_auth(token)
            .query(&[
                ("q", format!("'{folder_id}' in parents and trashed = false")),
                (
                    "fields",
                    "nextPageToken, files(id, name, mimeType, size)".to_string(),
                ),
                ("supportsAllDrives", "true".to_string()),
                ("includeItemsFromAllDrives", "true".to_string()),
                ("pageSize", "100".to_string()),
            ]);
        if let Some(ref pt) = page_token {
            req = req.query(&[("pageToken", pt.as_str())]);
        }
        let resp = req.send().map_err(|e| format!("Drive files.list failed: {e}"))?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().unwrap_or_default();
            return Err(format!("Drive files.list HTTP {st}: {body}"));
        }
        let body: serde_json::Value = resp.json().map_err(|e| e.to_string())?;
        if let Some(arr) = body.get("files").and_then(|v| v.as_array()) {
            items.extend(arr.iter().cloned());
        }
        match body.get("nextPageToken").and_then(|v| v.as_str()) {
            Some(tok) if !tok.is_empty() => page_token = Some(tok.to_string()),
            _ => break,
        }
    }
    Ok(items)
}

fn download_folder_recursive(
    client: &Client,
    token: &str,
    folder_id: &str,
    out_dir: &Path,
    dry_run: bool,
    out: &mut Vec<DriveDownloadedItem>,
) -> Result<(), String> {
    if !dry_run {
        fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    }
    let items = list_folder_children(client, token, folder_id)?;
    let mut used_paths = std::collections::HashSet::new();
    for item in items {
        let id = item["id"].as_str().unwrap_or("").to_string();
        let name = item["name"].as_str().unwrap_or("").to_string();
        let mime = item["mimeType"].as_str().unwrap_or("").to_string();
        let expected_size = item["size"].as_str().and_then(|s| s.parse::<u64>().ok());
        if id.is_empty() {
            continue;
        }
        if mime == "application/vnd.google-apps.folder" {
            let sub_name = name.replace(['/', '\\'], "_");
            download_folder_recursive(client, token, &id, &out_dir.join(sub_name), dry_run, out)?;
            continue;
        }
        if mime.starts_with("application/vnd.google-apps.") && export_spec_for_google_mime(&mime).is_none() {
            out.push(DriveDownloadedItem {
                id,
                name,
                mime_type: mime,
                local_path: out_dir.to_path_buf(),
                bytes: 0,
                status: "skipped_google_native".to_string(),
            });
            continue;
        }
        let dest_path = resolve_unique_download_path(out_dir, &name, &id, &mime, &mut used_paths);
        if dest_path.exists() {
            if let Some(exp) = expected_size {
                if fs::metadata(&dest_path).map(|m| m.len() == exp).unwrap_or(false) {
                    out.push(DriveDownloadedItem {
                        id,
                        name,
                        mime_type: mime,
                        local_path: dest_path,
                        bytes: exp,
                        status: "exists".to_string(),
                    });
                    continue;
                }
            }
        }
        if dry_run {
            out.push(DriveDownloadedItem {
                id,
                name,
                mime_type: mime,
                local_path: dest_path,
                bytes: expected_size.unwrap_or(0),
                status: "dry_run".to_string(),
            });
            continue;
        }

        let mut last_err = String::new();
        let mut downloaded_bytes: Option<u64> = None;
        for attempt in 1..=3usize {
            let req = if let Some((export_mime, _)) = export_spec_for_google_mime(&mime) {
                client
                    .get(format!("{DRIVE_API_FILES}/{id}/export"))
                    .bearer_auth(token)
                    .query(&[("mimeType", export_mime)])
            } else {
                client
                    .get(format!("{DRIVE_API_FILES}/{id}"))
                    .bearer_auth(token)
                    .query(&[("alt", "media"), ("supportsAllDrives", "true")])
            };
            match req.send() {
                Ok(mut resp) if resp.status().is_success() => {
                    let mut f = fs::File::create(&dest_path).map_err(|e| e.to_string())?;
                    match std::io::copy(&mut resp, &mut f) {
                        Ok(n) => {
                            downloaded_bytes = Some(n);
                            break;
                        }
                        Err(e) => {
                            let _ = fs::remove_file(&dest_path);
                            last_err = e.to_string();
                        }
                    }
                }
                Ok(resp) => {
                    let st = resp.status();
                    let body = resp.text().unwrap_or_default();
                    last_err = format!("HTTP {st}: {body}");
                }
                Err(e) => last_err = e.to_string(),
            }
            std::thread::sleep(Duration::from_secs(1u64 << attempt));
        }
        let n = downloaded_bytes.ok_or_else(|| format!("Failed downloading {name} ({id}): {last_err}"))?;
        out.push(DriveDownloadedItem {
            id,
            name,
            mime_type: mime,
            local_path: dest_path,
            bytes: n,
            status: "downloaded".to_string(),
        });
    }
    Ok(())
}

/// Recursively download all files from a Google Drive folder using OAuth `tokens.json`.
pub fn download_drive_folder(
    share_url_or_id: &str,
    out_dir: &Path,
    token_file: Option<&Path>,
    dry_run: bool,
) -> Result<Vec<DriveDownloadedItem>, String> {
    let folder_id = extract_folder_id(share_url_or_id)?;
    let tok_path = token_file
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_DRIVE_TOKEN_FILE));
    let token = crate::hugo_site::search_console::load_access_token(&tok_path)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    let mut results = Vec::new();
    download_folder_recursive(&client, &token, &folder_id, out_dir, dry_run, &mut results)?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_extract_file_id() {
        assert_eq!(
            extract_file_id("https://drive.google.com/file/d/ABC123def_-xyz/view?usp=sharing").unwrap(),
            "ABC123def_-xyz"
        );
        assert_eq!(
            extract_file_id("https://drive.google.com/open?id=ABC123def_-xyz").unwrap(),
            "ABC123def_-xyz"
        );
        assert_eq!(extract_file_id("ABC123def_-xyz").unwrap(), "ABC123def_-xyz");
        assert!(extract_file_id("nope").is_err());
    }

    #[test]
    fn test_extract_folder_id() {
        assert_eq!(
            extract_folder_id("https://drive.google.com/drive/folders/1iFSR7b119Tx7j6LisqU4ugprTjYB4Ufg?usp=sharing").unwrap(),
            "1iFSR7b119Tx7j6LisqU4ugprTjYB4Ufg"
        );
        assert_eq!(
            extract_folder_id("https://drive.google.com/drive/u/0/folders/1iFSR7b119Tx7j6LisqU4ugprTjYB4Ufg").unwrap(),
            "1iFSR7b119Tx7j6LisqU4ugprTjYB4Ufg"
        );
        assert_eq!(
            extract_folder_id("1iFSR7b119Tx7j6LisqU4ugprTjYB4Ufg").unwrap(),
            "1iFSR7b119Tx7j6LisqU4ugprTjYB4Ufg"
        );
        assert!(extract_folder_id("nope").is_err());
    }

    #[test]
    fn test_resolve_unique_download_path() {
        let mut used = std::collections::HashSet::new();
        let dir = Path::new("/tmp/test_drive");
        let p1 = resolve_unique_download_path(dir, "Audit report", "id111111", "application/pdf", &mut used);
        assert_eq!(p1, dir.join("Audit report.pdf"));
        let p2 = resolve_unique_download_path(dir, "PHOTO.jpg", "id222222", "image/jpeg", &mut used);
        assert_eq!(p2, dir.join("PHOTO.jpg"));
        let p3 = resolve_unique_download_path(dir, "PHOTO.jpg", "id333333", "image/jpeg", &mut used);
        assert_eq!(p3, dir.join("PHOTO_id3333.jpg"));
        let p4 = resolve_unique_download_path(dir, "Notes", "id444444", "application/vnd.google-apps.document", &mut used);
        assert_eq!(p4, dir.join("Notes.docx"));
    }
}
