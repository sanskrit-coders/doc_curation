//! Google Cloud Vision PDF batch annotation (`doc_curation.pdf.google_vision_pdf`).

use base64::Engine;
use curation_utils::google::api_helper::build_authenticator;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn batch_annotate_pdf(file_path: &Path, service_account_key: Option<&Path>) -> Result<PathBuf, String> {
    let dest_pdfs = crate::pdf::split_into_small_pdfs(file_path, None, 1, None, 5)?;
    let final_ocr_path = PathBuf::from(format!("{}.txt", file_path.display()));
    let key_path = service_account_key
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(curation_utils::google::drive::DEFAULT_SERVICE_ACCOUNT_KEY));

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let scopes = ["https://www.googleapis.com/auth/cloud-vision"];
    let auth = rt
        .block_on(build_authenticator(Some(&key_path), None, None, &scopes, false))
        .map_err(|e| e.to_string())?;
    let tok = rt
        .block_on(auth.token(&scopes))
        .map_err(|e| e.to_string())?;
    let bearer = tok.token().ok_or("No bearer token from authenticator")?;

    let client = reqwest::blocking::Client::new();
    let mut out = File::create(&final_ocr_path).map_err(|e| e.to_string())?;
    for dest_pdf in dest_pdfs {
        let bytes = fs::read(&dest_pdf).map_err(|e| e.to_string())?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let body = json!({
            "requests": [{
                "inputConfig": {
                    "mimeType": "application/pdf",
                    "content": b64,
                },
                "features": [{"type": "DOCUMENT_TEXT_DETECTION"}],
                "pages": [1, 2, 3, 4, 5],
            }]
        });
        let resp = client
            .post("https://vision.googleapis.com/v1/files:annotate")
            .bearer_auth(bearer)
            .json(&body)
            .send()
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().unwrap_or_default();
            return Err(format!("Vision API HTTP {st}: {txt}"));
        }
        let val: Value = resp.json().map_err(|e| e.to_string())?;
        if let Some(resps) = val["responses"][0]["responses"].as_array() {
            for ir in resps {
                if let Some(txt) = ir["fullTextAnnotation"]["text"].as_str() {
                    out.write_all(txt.as_bytes()).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(final_ocr_path)
}
