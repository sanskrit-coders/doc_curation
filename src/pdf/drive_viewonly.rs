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
const JSON_PREFIX: &str = ")]}'\n";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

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
}
