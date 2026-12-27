//! Pure-Rust PII image redaction and post-OCR leak auditing (`doc-curation legal redact-images` / `audit-leaks`).
//!
//! Detects personal street addresses, phone numbers, emails, or ID numbers via Gemini
//! (`box_2d` normalized `[ymin, xmin, ymax, xmax]` in `0..1000`), blurs them locally with
//! `image::imageops::blur`, flags anomalous/swapped bounding boxes, and audits OCR text for
//! any leaked PII substrings.

use crate::llm::backend::LlmPart;
use crate::llm::gemini::{
    call_gemini_generate_with_config, call_with_keys, get_toml_json_value, part_to_gemini_json,
    resolve_secret,
};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use image::{imageops, DynamicImage, GenericImageView, RgbaImage};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use walkdir::WalkDir;

pub const DEFAULT_REDACT_MODEL: &str = "gemini-3-flash-preview";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PiiBox {
    #[serde(alias = "box")]
    pub box_2d: [f64; 4],
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxAnomaly {
    pub file: String,
    pub box_2d: [f64; 4],
    pub reason: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactImagesOptions {
    pub model: String,
    pub api_key_paths: Vec<String>,
    pub thinking_level: String,
    pub pii_hints: Vec<String>,
    pub custom_prompt: Option<String>,
    pub pad_x: f64,
    pub pad_y: f64,
    pub blur_sigma: f32,
    pub workers: usize,
    pub apply_only: bool,
    pub boxes_json: Option<PathBuf>,
    pub cred_path: Option<PathBuf>,
}

impl Default for RedactImagesOptions {
    fn default() -> Self {
        Self {
            model: DEFAULT_REDACT_MODEL.to_string(),
            api_key_paths: vec!["gemini".to_string(), "gemini_friends".to_string()],
            thinking_level: "MEDIUM".to_string(),
            pii_hints: Vec::new(),
            custom_prompt: None,
            pad_x: 6.0,
            pad_y: 4.0,
            blur_sigma: 20.0,
            workers: 2,
            apply_only: false,
            boxes_json: None,
            cred_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactImagesSummary {
    pub processed: usize,
    pub blurred_boxes: usize,
    pub anomalies: Vec<BoxAnomaly>,
    pub failed_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeakHit {
    pub file: String,
    pub line_no: usize,
    pub pattern: String,
    pub snippet: String,
}

pub fn build_default_pii_prompt(pii_hints: &[String]) -> String {
    let hints_block = if pii_hints.is_empty() {
        String::new()
    } else {
        format!(
            "\nSpecific personal identifiers/fragments to watch for (including local-script translations or typos):\n- {}\n",
            pii_hints.join("\n- ")
        )
    };
    format!(
        "Find ALL occurrences in this document image of:\n\
1. Personal residential/postal street addresses (including house/flat number, street/main/cross, stage/block, locality, and PIN code, whether in To/From/CC blocks or inline in paragraphs). Do NOT blur official government/institutional addresses in letterheads.\n\
2. Personal mobile/phone numbers (printed or handwritten, including prefixes like Mob/Ph/Phone). Do NOT blur official office phone/fax numbers in letterheads.\n\
3. Personal email addresses or government ID numbers (Aadhaar/PAN/passport/DOB) belonging to private individuals. Do NOT blur official institutional email addresses.\n\
{hints_block}\n\
Return ONLY a JSON array of objects, each with:\n\
- \"box_2d\": [ymin, xmin, ymax, xmax] normalized 0..1000\n\
- \"label\": \"address\" | \"phone\" | \"email\" | \"id\"\n\
- \"text\": exact text inside that box\n\
If none are present, return []."
    )
}

pub fn strip_json_fences(raw: &str) -> &str {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix("```json") {
        return rest.trim().strip_suffix("```").unwrap_or(rest).trim();
    }
    if let Some(rest) = s.strip_prefix("```") {
        return rest.trim().strip_suffix("```").unwrap_or(rest).trim();
    }
    s
}

pub fn parse_pii_boxes_json(raw: &str) -> Result<Vec<PiiBox>, String> {
    let cleaned = strip_json_fences(raw);
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str::<Vec<PiiBox>>(cleaned)
        .map_err(|e| format!("Failed parsing PII bounding boxes JSON: {e}; raw={cleaned}"))
}

/// Flag degenerate or likely-swapped `[ymin, xmin, ymax, xmax]` boxes (e.g. `h > 120 && w < 30`).
pub fn check_box_anomaly(file: &str, b: &PiiBox) -> Option<BoxAnomaly> {
    let [ymin, xmin, ymax, xmax] = b.box_2d;
    let h = ymax - ymin;
    let w = xmax - xmin;
    if h <= 0.0 || w <= 0.0 {
        return Some(BoxAnomaly {
            file: file.to_string(),
            box_2d: b.box_2d,
            reason: format!("non-positive span (h={h:.1}, w={w:.1})"),
            text: b.text.clone(),
        });
    }
    if h > 120.0 && w < 30.0 {
        return Some(BoxAnomaly {
            file: file.to_string(),
            box_2d: b.box_2d,
            reason: format!("tall narrow stripe likely swapped ymax/xmax (h={h:.1}, w={w:.1})"),
            text: b.text.clone(),
        });
    }
    None
}

pub fn box_to_pixel_rect(
    box_2d: [f64; 4],
    img_w: u32,
    img_h: u32,
    pad_x: f64,
    pad_y: f64,
) -> Option<(u32, u32, u32, u32)> {
    let [ymin, xmin, ymax, xmax] = box_2d;
    if ymax <= ymin || xmax <= xmin || img_w == 0 || img_h == 0 {
        return None;
    }
    let x0 = (((xmin - pad_x).max(0.0) / 1000.0) * img_w as f64).floor() as u32;
    let y0 = (((ymin - pad_y).max(0.0) / 1000.0) * img_h as f64).floor() as u32;
    let x1 = (((xmax + pad_x).min(1000.0) / 1000.0) * img_w as f64).ceil() as u32;
    let y1 = (((ymax + pad_y).min(1000.0) / 1000.0) * img_h as f64).ceil() as u32;
    let x1 = x1.min(img_w);
    let y1 = y1.min(img_h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0, y0, x1 - x0, y1 - y0))
}

/// Apply Gaussian blur to all specified normalized `[0..1000]` boxes on `img`.
pub fn blur_regions_on_image(
    img: &DynamicImage,
    boxes: &[PiiBox],
    pad_x: f64,
    pad_y: f64,
    blur_sigma: f32,
) -> (DynamicImage, usize) {
    let (w, h) = img.dimensions();
    let mut rgba: RgbaImage = img.to_rgba8();
    let mut applied = 0usize;
    for b in boxes {
        if let Some((x0, y0, rw, rh)) = box_to_pixel_rect(b.box_2d, w, h, pad_x, pad_y) {
            let sub = imageops::crop_imm(&rgba, x0, y0, rw, rh).to_image();
            let blurred = imageops::blur(&sub, blur_sigma.max(1.0));
            imageops::overlay(&mut rgba, &blurred, x0 as i64, y0 as i64);
            applied += 1;
        }
    }
    (DynamicImage::ImageRgba8(rgba), applied)
}

fn save_image_matching_ext(img: &DynamicImage, out_path: &Path) -> Result<(), String> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let ext = out_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "jpg" || ext == "jpeg" {
        DynamicImage::ImageRgb8(img.to_rgb8())
            .save(out_path)
            .map_err(|e| format!("Failed saving {}: {e}", out_path.display()))
    } else {
        img.save(out_path)
            .map_err(|e| format!("Failed saving {}: {e}", out_path.display()))
    }
}

fn mime_for_image(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("tif") | Some("tiff") => "image/tiff",
        _ => "image/jpeg",
    }
}

pub fn collect_image_files(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for inp in inputs {
        if inp.is_file() {
            out.push(inp.clone());
        } else if inp.is_dir() {
            for entry in WalkDir::new(inp).into_iter().filter_map(|e| e.ok()) {
                if entry.file_type().is_file() {
                    let ext = entry
                        .path()
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "tif" | "tiff") {
                        out.push(entry.path().to_path_buf());
                    }
                }
            }
        } else {
            return Err(format!("Input path does not exist: {}", inp.display()));
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

fn detect_boxes_with_gemini(
    img_path: &Path,
    prompt: &str,
    opts: &RedactImagesOptions,
) -> Result<Vec<PiiBox>, String> {
    let bytes = fs::read(img_path).map_err(|e| e.to_string())?;
    let b64 = B64.encode(&bytes);
    let mime = mime_for_image(img_path).to_string();
    let parts = vec![
        part_to_gemini_json(&LlmPart::InlineBase64 {
            media_type: mime,
            data: b64,
        }),
        part_to_gemini_json(&LlmPart::Text(prompt.to_string())),
    ];
    let contents = vec![json!({"role": "user", "parts": parts})];
    let gen_cfg = json!({
        "responseMimeType": "application/json",
        "temperature": 0.0,
        "thinkingConfig": {
            "thinkingLevel": opts.thinking_level
        }
    });

    let mut last_err = String::new();
    for kp in &opts.api_key_paths {
        let res = call_with_keys(
            kp,
            opts.cred_path.as_deref(),
            None,
            Some(&opts.model),
            None,
            1,
            |full_key_path, cred_opt| {
                let val = get_toml_json_value(full_key_path, cred_opt)
                    .map_err(|e| crate::llm::backend::LlmError::new(e))?;
                let api_key = resolve_secret(&val).ok_or_else(|| {
                    crate::llm::backend::LlmError::new(format!(
                        "Missing API key at {full_key_path}"
                    ))
                    .with_status(401)
                })?;
                let (reply, _) = call_gemini_generate_with_config(
                    &api_key,
                    &opts.model,
                    None,
                    &contents,
                    Some(&gen_cfg),
                )?;
                parse_pii_boxes_json(&reply).map_err(crate::llm::backend::LlmError::new)
            },
        );
        match res {
            Ok(boxes) => return Ok(boxes),
            Err(e) => {
                last_err = e.message;
            }
        }
    }
    Err(format!(
        "Gemini PII detection failed for {}: {last_err}",
        img_path.display()
    ))
}

/// Detect PII boxes (unless `apply_only` or cached in `boxes_json`), blur all regions,
/// and write redacted images to `out_dir`.
pub fn redact_images(
    inputs: &[PathBuf],
    out_dir: &Path,
    opts: &RedactImagesOptions,
) -> Result<RedactImagesSummary, String> {
    let files = collect_image_files(inputs)?;
    if files.is_empty() {
        return Err("No image files found in inputs".to_string());
    }
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    let mut cache: BTreeMap<String, Vec<PiiBox>> = if let Some(cp) = &opts.boxes_json {
        if cp.is_file() {
            let raw = fs::read_to_string(cp).map_err(|e| e.to_string())?;
            serde_json::from_str(&raw).map_err(|e| format!("Invalid boxes JSON: {e}"))?
        } else {
            BTreeMap::new()
        }
    } else {
        BTreeMap::new()
    };

    let prompt = opts
        .custom_prompt
        .clone()
        .unwrap_or_else(|| build_default_pii_prompt(&opts.pii_hints));

    let failed: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    if !opts.apply_only {
        let pending: Vec<PathBuf> = files
            .iter()
            .filter(|p| {
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                !cache.contains_key(name)
            })
            .cloned()
            .collect();

        if !pending.is_empty() {
            let cache_mutex = Arc::new(Mutex::new(cache));
            let workers = opts.workers.clamp(1, 4);
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .map_err(|e| e.to_string())?;
            pool.install(|| {
                use rayon::prelude::*;
                pending.par_iter().for_each(|path| {
                    let fname = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                        .to_string();
                    match detect_boxes_with_gemini(path, &prompt, opts) {
                        Ok(boxes) => {
                            let mut guard = cache_mutex.lock().unwrap();
                            guard.insert(fname, boxes);
                            if let Some(cp) = &opts.boxes_json {
                                if let Some(parent) = cp.parent() {
                                    let _ = fs::create_dir_all(parent);
                                }
                                let _ = fs::write(
                                    cp,
                                    serde_json::to_string_pretty(&*guard).unwrap_or_default(),
                                );
                            }
                        }
                        Err(e) => {
                            eprintln!("WARN: {e}");
                            failed.lock().unwrap().push(fname);
                        }
                    }
                });
            });
            cache = Arc::try_unwrap(cache_mutex).unwrap().into_inner().unwrap();
        }
    }

    let mut anomalies = Vec::new();
    let mut blurred_boxes = 0usize;
    let mut processed = 0usize;

    for path in &files {
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let boxes = cache.get(&fname).cloned().unwrap_or_default();
        for b in &boxes {
            if let Some(anom) = check_box_anomaly(&fname, b) {
                anomalies.push(anom);
            }
        }
        let dyn_img = image::open(path)
            .map_err(|e| format!("Failed opening image {}: {e}", path.display()))?;
        let (redacted, count) =
            blur_regions_on_image(&dyn_img, &boxes, opts.pad_x, opts.pad_y, opts.blur_sigma);
        let dest = out_dir.join(&fname);
        save_image_matching_ext(&redacted, &dest)?;
        blurred_boxes += count;
        processed += 1;
    }

    let failed_files = failed.lock().unwrap().clone();
    Ok(RedactImagesSummary {
        processed,
        blurred_boxes,
        anomalies,
        failed_files,
    })
}

/// Scan `.txt`/`.md` files (or directories of them) for leaked PII patterns, skipping lines
/// containing any `ignore_substrings`.
pub fn audit_text_for_leaks(
    paths: &[PathBuf],
    patterns: &[String],
    ignore_substrings: &[String],
) -> Result<Vec<LeakHit>, String> {
    let compiled: Vec<(String, Regex)> = patterns
        .iter()
        .map(|p| {
            Regex::new(&format!("(?i){p}"))
                .map(|r| (p.clone(), r))
                .map_err(|e| format!("Invalid regex '{p}': {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut files = Vec::new();
    for p in paths {
        if p.is_file() {
            files.push(p.clone());
        } else if p.is_dir() {
            for entry in WalkDir::new(p).into_iter().filter_map(|e| e.ok()) {
                if entry.file_type().is_file() {
                    let ext = entry
                        .path()
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if ext == "txt" || ext == "md" {
                        files.push(entry.path().to_path_buf());
                    }
                }
            }
        } else {
            return Err(format!("Audit path does not exist: {}", p.display()));
        }
    }
    files.sort();
    files.dedup();

    let mut hits = Vec::new();
    for f in files {
        let content = fs::read_to_string(&f).map_err(|e| e.to_string())?;
        let fname = f.to_string_lossy().to_string();
        for (idx, line) in content.lines().enumerate() {
            if ignore_substrings.iter().any(|ig| line.contains(ig)) {
                continue;
            }
            for (pat_str, re) in &compiled {
                if re.is_match(line) {
                    hits.push(LeakHit {
                        file: fname.clone(),
                        line_no: idx + 1,
                        pattern: pat_str.clone(),
                        snippet: line.chars().take(160).collect(),
                    });
                }
            }
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn test_parse_pii_boxes_with_fences_and_alias() {
        let raw = "```json\n[\n  {\"box\": [100, 200, 140, 800], \"label\": \"address\", \"text\": \"129 Main\"},\n  {\"box_2d\": [900, 100, 950, 450], \"label\": \"phone\", \"text\": \"9845816781\"}\n]\n```";
        let boxes = parse_pii_boxes_json(raw).unwrap();
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0].box_2d, [100.0, 200.0, 140.0, 800.0]);
        assert_eq!(boxes[1].label, "phone");
    }

    #[test]
    fn test_check_box_anomaly_catches_swapped_coords() {
        let bad = PiiBox {
            box_2d: [213.0, 221.0, 405.0, 230.0],
            label: "address".into(),
            text: "7th B.Main".into(),
        };
        let anom = check_box_anomaly("test.jpg", &bad).expect("should flag swapped box");
        assert!(anom.reason.contains("swapped"));

        let good = PiiBox {
            box_2d: [210.0, 105.0, 234.0, 415.0],
            label: "address".into(),
            text: "7th B.Main".into(),
        };
        assert!(check_box_anomaly("test.jpg", &good).is_none());
    }

    #[test]
    fn test_blur_regions_on_image_modifies_only_target_box() {
        // 200x200 white image with black high-contrast stripe inside box [100..200, 100..300]
        // and another black pixel far outside at (180, 180)
        let mut rgb = RgbImage::from_pixel(200, 200, Rgb([255, 255, 255]));
        for y in 24..34 {
            for x in 24..56 {
                rgb.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        rgb.put_pixel(180, 180, Rgb([0, 0, 0]));
        let dyn_img = DynamicImage::ImageRgb8(rgb);

        let boxes = vec![PiiBox {
            box_2d: [100.0, 100.0, 200.0, 300.0],
            label: "address".into(),
            text: "secret".into(),
        }];
        let (out, count) = blur_regions_on_image(&dyn_img, &boxes, 0.0, 0.0, 8.0);
        assert_eq!(count, 1);

        let out_rgb = out.to_rgb8();
        // Inside the black stripe (29, 40), blurring against surrounding white raises brightness > 0
        assert!(out_rgb.get_pixel(40, 29)[0] > 0);
        // Far outside the box (180, 180) remains untouched pure black
        assert_eq!(out_rgb.get_pixel(180, 180), &Rgb([0, 0, 0]));
    }

    #[test]
    fn test_redact_images_apply_only_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let in_dir = tmp.path().join("in");
        let out_dir = tmp.path().join("out");
        fs::create_dir_all(&in_dir).unwrap();

        let mut rgb = RgbImage::from_pixel(100, 100, Rgb([255, 255, 255]));
        for y in 20..30 {
            for x in 20..80 {
                rgb.put_pixel(x, y, Rgb([10, 10, 10]));
            }
        }
        let img_path = in_dir.join("page1.jpg");
        DynamicImage::ImageRgb8(rgb).save(&img_path).unwrap();

        let boxes_path = tmp.path().join("boxes.json");
        fs::write(
            &boxes_path,
            r#"{"page1.jpg": [{"box_2d": [180, 180, 320, 820], "label": "address", "text": "129"}]}"#,
        )
        .unwrap();

        let opts = RedactImagesOptions {
            apply_only: true,
            boxes_json: Some(boxes_path),
            blur_sigma: 6.0,
            ..Default::default()
        };
        let summary = redact_images(&[in_dir], &out_dir, &opts).unwrap();
        assert_eq!(summary.processed, 1);
        assert_eq!(summary.blurred_boxes, 1);
        assert!(summary.anomalies.is_empty());
        assert!(out_dir.join("page1.jpg").is_file());
    }

    #[test]
    fn test_audit_text_for_leaks() {
        let tmp = tempfile::tempdir().unwrap();
        let f1 = tmp.path().join("a.txt");
        fs::write(
            &f1,
            "No. RaLePa 129 Cinema 2014\nTo: Sri X, 129, 7th B Main, 560079\n",
        )
        .unwrap();
        let hits = audit_text_for_leaks(
            &[f1],
            &[r"\b129\b".into(), r"560\s*079".into()],
            &["RaLePa 129".into()],
        )
        .unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line_no, 2);
    }
}
