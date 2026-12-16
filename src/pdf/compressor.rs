//! OCR-safe selective PDF downsizing and duplicate/obsolete scan cleanup (`doc_curation.pdf.compressor`).

use flate2::read::ZlibDecoder;
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, GenericImageView};
use lopdf::{Document, Object, ObjectId};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use walkdir::WalkDir;

pub fn is_likely_monochrome_from_stats(
    max_channel_diff_std: f64,
    spread_p95: f64,
    max_channel_diff_std_limit: f64,
    max_spread_p95_limit: f64,
) -> bool {
    max_channel_diff_std <= max_channel_diff_std_limit && spread_p95 <= max_spread_p95_limit
}

pub fn compute_sha256(path: &Path) -> Result<String, String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    let mut reader = BufReader::with_capacity(1024 * 1024, f);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn is_monochrome_image(
    im: &DynamicImage,
    max_channel_diff_std: f64,
    max_spread_p95: f64,
) -> bool {
    if matches!(im.color(), ColorType::L8 | ColorType::L16 | ColorType::La8 | ColorType::La16) {
        return true;
    }
    let rgb = im.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let tw = w.clamp(1, 256);
    let th = h.clamp(1, 256);
    let thumb = if tw != w || th != h {
        image::imageops::resize(&rgb, tw, th, FilterType::Triangle)
    } else {
        rgb
    };
    let n = (tw * th) as usize;
    if n == 0 {
        return true;
    }
    let raw = thumb.as_raw();
    let mut rg_diffs = Vec::with_capacity(n);
    let mut bg_diffs = Vec::with_capacity(n);
    let mut spreads = Vec::with_capacity(n);
    for px in raw.chunks_exact(3) {
        let r = px[0] as f64;
        let g = px[1] as f64;
        let b = px[2] as f64;
        rg_diffs.push(r - g);
        bg_diffs.push(b - g);
        spreads.push(r.max(g).max(b) - r.min(g).min(b));
    }
    let stddev = |xs: &[f64]| -> f64 {
        let mean = xs.iter().sum::<f64>() / xs.len() as f64;
        let var = xs.iter().map(|&x| (x - mean) * (x - mean)).sum::<f64>() / xs.len() as f64;
        var.sqrt()
    };
    let max_std = stddev(&rg_diffs).max(stddev(&bg_diffs));
    spreads.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let idx95 = ((spreads.len() - 1) as f64 * 0.95).round() as usize;
    let p95 = spreads[idx95];
    is_likely_monochrome_from_stats(max_std, p95, max_channel_diff_std, max_spread_p95)
}

fn sample_text_chars_via_pdftotext(pdf_path: &Path, total_pages: usize, max_pages: usize) -> usize {
    if total_pages == 0 {
        return 0;
    }
    let step = (total_pages / max_pages).max(1);
    let mut total = 0usize;
    let mut p = 1usize;
    while p <= total_pages {
        let ps = p.to_string();
        if let Ok(out) = Command::new("pdftotext")
            .args(["-f", &ps, "-l", &ps])
            .arg(pdf_path)
            .arg("-")
            .output()
        {
            if out.status.success() {
                total += String::from_utf8_lossy(&out.stdout).trim().len();
            }
        }
        p += step;
    }
    total
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownsizeReport {
    pub path: String,
    pub status: String,
    pub orig_bytes: u64,
    pub new_bytes: u64,
    pub saved_bytes: i64,
    pub saved_ratio: f64,
    pub recompressed_images: usize,
    pub skipped_images: usize,
    pub kept_color_images: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn downsize_pdf(
    pdf_path: &Path,
    target_dpi: u32,
    jpeg_quality: u8,
    convert_monochrome_to_gray: bool,
    min_image_dim: u32,
    skip_efficient_jpeg_bytes: usize,
    min_savings_ratio: f64,
    min_savings_bytes: u64,
    dry_run: bool,
) -> Result<DownsizeReport, String> {
    let orig_size = fs::metadata(pdf_path).map_err(|e| e.to_string())?.len();
    let parent = pdf_path.parent().unwrap_or_else(|| Path::new("."));
    let fname = pdf_path.file_name().and_then(|s| s.to_str()).unwrap_or("doc.pdf");
    let tmp_path = parent.join(format!(".{fname}.downsize.{}.tmp.pdf", std::process::id()));
    let _ = fs::remove_file(&tmp_path);

    let mut doc = Document::load(pdf_path).map_err(|e| e.to_string())?;
    let pages = doc.get_pages();
    let orig_pages = pages.len();
    let orig_text_chars = sample_text_chars_via_pdftotext(pdf_path, orig_pages, 12);

    let mut xref_max_dpi: HashMap<ObjectId, f64> = HashMap::new();
    for &pid in pages.values() {
        let (pw_in, ph_in) = match crate::pdf::get_page_box(&doc, pid, b"MediaBox") {
            Some(mb) => (
                ((mb[2] - mb[0]).abs() / 72.0).max(0.05),
                ((mb[3] - mb[1]).abs() / 72.0).max(0.05),
            ),
            None => (8.27, 11.69),
        };
        if let Ok(imgs) = doc.get_page_images(pid) {
            for img in imgs {
                let dpi = (img.width as f64 / pw_in).max(img.height as f64 / ph_in);
                let e = xref_max_dpi.entry(img.id).or_insert(0.0);
                if dpi > *e {
                    *e = dpi;
                }
            }
        }
    }

    let mut recompressed_images = 0usize;
    let mut skipped_images = 0usize;
    let mut kept_color_images = 0usize;

    for (obj_id, cur_dpi) in xref_max_dpi {
        let Ok(Object::Stream(ref st)) = doc.get_object(obj_id) else {
            skipped_images += 1;
            continue;
        };
        if st.dict.has(b"SMask") {
            skipped_images += 1;
            continue;
        }
        let bpc = st.dict.get(b"BitsPerComponent").and_then(|o| o.as_i64()).unwrap_or(8);
        let w = st.dict.get(b"Width").and_then(|o| o.as_i64()).unwrap_or(0) as u32;
        let h = st.dict.get(b"Height").and_then(|o| o.as_i64()).unwrap_or(0) as u32;
        if bpc == 1 || (w < min_image_dim && h < min_image_dim) {
            skipped_images += 1;
            continue;
        }
        let filter_str = st
            .dict
            .get(b"Filter")
            .ok()
            .map(|o| format!("{o:?}"))
            .unwrap_or_default();
        let is_jpeg = filter_str.contains("DCTDecode");
        let raw_bytes = st.content.len();
        let needs_downsample = cur_dpi > (target_dpi as f64) * 1.1;

        let dyn_img = if is_jpeg {
            image::load_from_memory_with_format(&st.content, image::ImageFormat::Jpeg).ok()
        } else {
            None
        };
        let Some(mut im) = dyn_img else {
            skipped_images += 1;
            continue;
        };

        let mono = if convert_monochrome_to_gray {
            is_monochrome_image(&im, 20.0, 90.0)
        } else {
            matches!(im.color(), ColorType::L8 | ColorType::L16)
        };
        let use_gray = convert_monochrome_to_gray && mono;
        if !use_gray && !matches!(im.color(), ColorType::L8 | ColorType::L16) {
            kept_color_images += 1;
        }
        let already_gray = matches!(im.color(), ColorType::L8 | ColorType::L16);
        if is_jpeg
            && !needs_downsample
            && (already_gray == use_gray || raw_bytes < skip_efficient_jpeg_bytes)
            && raw_bytes < skip_efficient_jpeg_bytes
        {
            skipped_images += 1;
            continue;
        }

        if needs_downsample {
            let scale = target_dpi as f64 / cur_dpi;
            let (cw, ch) = im.dimensions();
            let nw = ((cw as f64 * scale).round() as u32).max(1);
            let nh = ((ch as f64 * scale).round() as u32).max(1);
            im = im.resize_exact(nw, nh, FilterType::Lanczos3);
        }

        let (nw, nh) = im.dimensions();
        let mut jpeg_buf = Vec::new();
        if use_gray {
            let gray = im.to_luma8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                Cursor::new(&mut jpeg_buf),
                jpeg_quality,
            );
            if enc.encode_image(&gray).is_err() {
                skipped_images += 1;
                continue;
            }
        } else {
            let rgb = im.to_rgb8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                Cursor::new(&mut jpeg_buf),
                jpeg_quality,
            );
            if enc.encode_image(&rgb).is_err() {
                skipped_images += 1;
                continue;
            }
        }

        if jpeg_buf.len() as f64 >= raw_bytes as f64 * 0.92 && is_jpeg && !needs_downsample {
            skipped_images += 1;
            continue;
        }

        if let Ok(Object::Stream(ref mut mut_st)) = doc.get_object_mut(obj_id) {
            mut_st.set_plain_content(jpeg_buf);
            mut_st.dict.set("Filter", lopdf::Object::Name(b"DCTDecode".to_vec()));
            mut_st.dict.set(
                "ColorSpace",
                lopdf::Object::Name(if use_gray { b"DeviceGray".to_vec() } else { b"DeviceRGB".to_vec() }),
            );
            mut_st.dict.set("Width", lopdf::Object::Integer(nw as i64));
            mut_st.dict.set("Height", lopdf::Object::Integer(nh as i64));
            mut_st.dict.set("BitsPerComponent", lopdf::Object::Integer(8));
            mut_st.dict.remove(b"DecodeParms");
            mut_st.dict.remove(b"Decode");
            recompressed_images += 1;
        }
    }

    doc.prune_objects();
    doc.save(&tmp_path).map_err(|e| e.to_string())?;
    let out_bytes = fs::metadata(&tmp_path).map_err(|e| e.to_string())?.len();

    let saved_bytes = orig_size as i64 - out_bytes as i64;
    let saved_ratio = if orig_size > 0 {
        saved_bytes as f64 / orig_size as f64
    } else {
        0.0
    };
    let worth_keeping = saved_bytes >= min_savings_bytes as i64 && saved_ratio >= min_savings_ratio;

    let mut status = "skipped_insignificant_savings".to_string();
    if dry_run {
        let _ = fs::remove_file(&tmp_path);
        status = if worth_keeping {
            "would_downsize".to_string()
        } else {
            "would_skip".to_string()
        };
    } else if worth_keeping {
        let out_pages = crate::pdf::get_pdf_page_count(&tmp_path)?;
        if out_pages != orig_pages {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "Page count mismatch downsizing {}: orig={orig_pages}, new={out_pages}",
                pdf_path.display()
            ));
        }
        if orig_text_chars > 100 {
            let out_text_chars = sample_text_chars_via_pdftotext(&tmp_path, out_pages, 12);
            if out_text_chars < (orig_text_chars * 9) / 10 {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!(
                    "Text layer degraded downsizing {}: orig={orig_text_chars}, new={out_text_chars}",
                    pdf_path.display()
                ));
            }
        }
        fs::rename(&tmp_path, pdf_path).map_err(|e| e.to_string())?;
        status = "downsized".to_string();
    } else {
        let _ = fs::remove_file(&tmp_path);
    }

    Ok(DownsizeReport {
        path: pdf_path.to_string_lossy().into_owned(),
        status,
        orig_bytes: orig_size,
        new_bytes: if worth_keeping { out_bytes } else { orig_size },
        saved_bytes: if worth_keeping { saved_bytes } else { 0 },
        saved_ratio: if worth_keeping {
            (saved_ratio * 10000.0).round() / 10000.0
        } else {
            0.0
        },
        recompressed_images,
        skipped_images,
        kept_color_images,
        error: None,
    })
}

pub fn repair_mislabeled_dct_streams(pdf_path: &Path, dry_run: bool) -> Result<usize, String> {
    let mut doc = Document::load(pdf_path).map_err(|e| e.to_string())?;
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut candidates: Vec<(ObjectId, Vec<u8>)> = Vec::new();
    for pid in doc.get_pages().values().copied() {
        if let Ok(imgs) = doc.get_page_images(pid) {
            for img in imgs {
                if !seen.insert(img.id) {
                    continue;
                }
                if let Ok(Object::Stream(ref st)) = doc.get_object(img.id) {
                    let flt = st.dict.get(b"Filter").ok().map(|o| format!("{o:?}")).unwrap_or_default();
                    if flt.contains("DCTDecode") && st.content.first() == Some(&0x78) {
                        let mut dec = Vec::new();
                        if ZlibDecoder::new(&st.content[..]).read_to_end(&mut dec).is_ok()
                            && dec.starts_with(&[0xFF, 0xD8])
                        {
                            candidates.push((img.id, dec));
                        }
                    }
                }
            }
        }
    }
    let fixed = candidates.len();
    if fixed > 0 && !dry_run {
        for (id, dec) in candidates {
            if let Ok(Object::Stream(ref mut st)) = doc.get_object_mut(id) {
                st.set_plain_content(dec);
                st.dict.set("Filter", lopdf::Object::Name(b"DCTDecode".to_vec()));
            }
        }
        let tmp_path = pdf_path.with_extension("repair_tmp.pdf");
        doc.save(&tmp_path).map_err(|e| e.to_string())?;
        fs::rename(&tmp_path, pdf_path).map_err(|e| e.to_string())?;
    }
    Ok(fixed)
}

pub fn downsize_directory(
    dir_path: &Path,
    min_size_mb: f64,
    target_dpi: u32,
    jpeg_quality: u8,
    convert_monochrome_to_gray: bool,
    min_savings_ratio: f64,
    min_savings_bytes: u64,
    workers: usize,
    limit: usize,
    state_jsonl: Option<&Path>,
    dry_run: bool,
    exclude_dirs: &[String],
) -> Result<serde_json::Value, String> {
    let min_bytes = (min_size_mb * 1024.0 * 1024.0) as u64;
    let mut exclude_names = HashSet::new();
    let mut exclude_paths = HashSet::new();
    for entry in exclude_dirs {
        let s = entry.trim_end_matches('/');
        if s.is_empty() {
            continue;
        }
        let p = Path::new(s);
        if p.is_absolute() {
            exclude_paths.insert(p.to_path_buf());
        } else if s.contains('/') {
            exclude_paths.insert(dir_path.join(p));
        } else {
            exclude_names.insert(s.to_string());
        }
    }

    let mut done_keys: HashSet<(String, u64)> = HashSet::new();
    if let Some(sp) = state_jsonl {
        if sp.is_file() {
            if let Ok(raw) = fs::read_to_string(sp) {
                for ln in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(ln) {
                        if v["status"].as_str() != Some("error") {
                            if let (Some(p), Some(nb)) = (v["path"].as_str(), v["new_bytes"].as_u64()) {
                                done_keys.insert((p.to_string(), nb));
                            }
                        }
                    }
                }
            }
        }
    }

    let mut candidates: Vec<(u64, PathBuf)> = Vec::new();
    for entry in WalkDir::new(dir_path)
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_dir() {
                let name = e.file_name().to_str().unwrap_or("");
                if exclude_names.contains(name) || exclude_paths.contains(e.path()) {
                    return false;
                }
            }
            true
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let fn_s = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !fn_s.to_lowercase().ends_with(".pdf") || fn_s.contains(".downsize.") {
            continue;
        }
        if let Ok(md) = fs::metadata(p) {
            let sz = md.len();
            if sz >= min_bytes && !done_keys.contains(&(p.to_string_lossy().into_owned(), sz)) {
                candidates.push((sz, p.to_path_buf()));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    if limit > 0 {
        candidates.truncate(limit);
    }

    if let Some(sp) = state_jsonl {
        if !dry_run {
            if let Some(parent) = sp.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
    }

    let state_lock = Mutex::new(());
    let run_one = |p: &Path| -> DownsizeReport {
        let rep = match downsize_pdf(
            p,
            target_dpi,
            jpeg_quality,
            convert_monochrome_to_gray,
            400,
            550 * 1024,
            min_savings_ratio,
            min_savings_bytes,
            dry_run,
        ) {
            Ok(r) => r,
            Err(e) => {
                let sz = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                DownsizeReport {
                    path: p.to_string_lossy().into_owned(),
                    status: "error".into(),
                    orig_bytes: sz,
                    new_bytes: sz,
                    saved_bytes: 0,
                    saved_ratio: 0.0,
                    recompressed_images: 0,
                    skipped_images: 0,
                    kept_color_images: 0,
                    error: Some(e),
                }
            }
        };
        if let Some(sp) = state_jsonl {
            if !dry_run {
                let _g = state_lock.lock().unwrap();
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(sp) {
                    let _ = writeln!(f, "{}", serde_json::to_string(&rep).unwrap_or_default());
                }
            }
        }
        rep
    };

    let results: Vec<DownsizeReport> = if workers <= 1 || candidates.len() <= 1 {
        candidates.iter().map(|(_, p)| run_one(p)).collect()
    } else {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers.min(candidates.len()))
            .build()
            .map_err(|e| e.to_string())?;
        pool.install(|| candidates.par_iter().map(|(_, p)| run_one(p)).collect())
    };

    let total_orig: u64 = results.iter().map(|r| r.orig_bytes).sum();
    let total_saved: i64 = results.iter().map(|r| r.saved_bytes).sum();
    let downsized = results
        .iter()
        .filter(|r| matches!(r.status.as_str(), "downsized" | "would_downsize"))
        .count();
    let errors = results.iter().filter(|r| r.status == "error").count();
    Ok(serde_json::json!({
        "scanned": results.len(),
        "downsized": downsized,
        "errors": errors,
        "orig_bytes": total_orig,
        "saved_bytes": total_saved,
        "excluded_dirs": exclude_dirs,
        "results": results,
    }))
}

#[derive(Clone, Debug, Serialize)]
pub struct ObsoleteDoubleItem {
    pub double_path: String,
    pub counterpart_path: String,
    pub safe: bool,
    pub reason: String,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double_pages: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counterpart_pages: Option<usize>,
}

pub fn find_obsolete_double_pdfs(root_dir: &Path) -> Vec<ObsoleteDoubleItem> {
    let mut items = Vec::new();
    for entry in WalkDir::new(root_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let low = fname.to_lowercase();
        let c_name = if low.ends_with("-double.pdf") {
            format!("{}.pdf", &fname[..fname.len() - "-double.pdf".len()])
        } else if low.ends_with("_double.pdf") {
            format!("{}.pdf", &fname[..fname.len() - "_double.pdf".len()])
        } else {
            continue;
        };
        let cnt = p.parent().unwrap_or_else(|| Path::new(".")).join(c_name);
        let sz = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        if !cnt.exists() {
            items.push(ObsoleteDoubleItem {
                double_path: p.to_string_lossy().into_owned(),
                counterpart_path: cnt.to_string_lossy().into_owned(),
                safe: false,
                reason: "missing_counterpart".into(),
                size_bytes: sz,
                double_pages: None,
                counterpart_pages: None,
            });
            continue;
        }
        match (
            crate::pdf::get_pdf_page_count(p),
            crate::pdf::get_pdf_page_count(&cnt),
        ) {
            (Ok(n1), Ok(n2)) => {
                let safe = n2 >= n1 && n2 > 0;
                items.push(ObsoleteDoubleItem {
                    double_path: p.to_string_lossy().into_owned(),
                    counterpart_path: cnt.to_string_lossy().into_owned(),
                    safe,
                    reason: if safe {
                        "ok".into()
                    } else {
                        format!("counterpart_pages_{n2}_lt_{n1}")
                    },
                    size_bytes: sz,
                    double_pages: Some(n1),
                    counterpart_pages: Some(n2),
                });
            }
            (Err(e), _) | (_, Err(e)) => {
                items.push(ObsoleteDoubleItem {
                    double_path: p.to_string_lossy().into_owned(),
                    counterpart_path: cnt.to_string_lossy().into_owned(),
                    safe: false,
                    reason: format!("open_error:{e}"),
                    size_bytes: sz,
                    double_pages: None,
                    counterpart_pages: None,
                });
            }
        }
    }
    items.sort_by(|a, b| a.double_path.cmp(&b.double_path));
    items
}

pub fn clean_obsolete_double_pdfs(
    root_dir: &Path,
    tsv_path: Option<&Path>,
    hash_archive_json: Option<&Path>,
    dry_run: bool,
) -> Result<serde_json::Value, String> {
    let items = find_obsolete_double_pdfs(root_dir);
    let safe_items: Vec<&ObsoleteDoubleItem> = items.iter().filter(|x| x.safe).collect();

    let mut deleted_hashes: BTreeMap<String, String> = BTreeMap::new();
    if !dry_run {
        if let Some(hp) = hash_archive_json {
            if hp.is_file() {
                let raw = fs::read_to_string(hp).map_err(|e| e.to_string())?;
                deleted_hashes = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            }
        }
    }

    let mut tsv_migrated = 0usize;
    let mut tsv_merged = 0usize;
    if let Some(tp) = tsv_path {
        let pairs: Vec<(String, String)> = safe_items
            .iter()
            .map(|it| (it.double_path.clone(), it.counterpart_path.clone()))
            .collect();
        if !pairs.is_empty() {
            let res = crate::hugo_site::tsv_store::migrate_double_pairs(&pairs, Some(tp), dry_run)?;
            tsv_migrated = res.migrated;
            tsv_merged = res.merged;
        }
    }

    let mut removed_count = 0usize;
    let mut removed_bytes = 0u64;
    for item in &safe_items {
        let p = Path::new(&item.double_path);
        if !dry_run {
            if hash_archive_json.is_some() {
                deleted_hashes.insert(compute_sha256(p)?, item.counterpart_path.clone());
            }
            fs::remove_file(p).map_err(|e| e.to_string())?;
        }
        removed_count += 1;
        removed_bytes += item.size_bytes;
    }

    if !dry_run {
        if let Some(hp) = hash_archive_json {
            if let Some(parent) = hp.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(
                hp,
                format!("{}\n", serde_json::to_string_pretty(&deleted_hashes).unwrap()),
            )
            .map_err(|e| e.to_string())?;
        }
    }

    Ok(serde_json::json!({
        "total_double": items.len(),
        "safe_removed": removed_count,
        "skipped": items.len() - safe_items.len(),
        "removed_bytes": removed_bytes,
        "tsv_migrated": tsv_migrated,
        "tsv_merged": tsv_merged,
        "dry_run": dry_run,
    }))
}

#[derive(Clone, Debug, Serialize)]
pub struct DuplicatePdfGroup {
    pub sha256: String,
    pub size_bytes: u64,
    pub wasted_bytes: u64,
    pub paths: Vec<String>,
}

pub fn find_exact_duplicate_pdfs(root_dir: &Path, min_size_bytes: u64) -> Result<Vec<DuplicatePdfGroup>, String> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for entry in WalkDir::new(root_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()).map(|s| s.to_lowercase()) != Some("pdf".to_string()) {
            continue;
        }
        if let Ok(md) = fs::metadata(p) {
            if md.len() >= min_size_bytes {
                by_size.entry(md.len()).or_default().push(p.to_path_buf());
            }
        }
    }
    let mut groups = Vec::new();
    for (sz, mut paths) in by_size {
        if paths.len() < 2 {
            continue;
        }
        paths.sort();
        let mut by_hash: HashMap<String, Vec<String>> = HashMap::new();
        for p in paths {
            if let Ok(h) = compute_sha256(&p) {
                by_hash.entry(h).or_default().push(p.to_string_lossy().into_owned());
            }
        }
        for (digest, gpaths) in by_hash {
            if gpaths.len() > 1 {
                groups.push(DuplicatePdfGroup {
                    sha256: digest,
                    size_bytes: sz,
                    wasted_bytes: sz * (gpaths.len() as u64 - 1),
                    paths: gpaths,
                });
            }
        }
    }
    groups.sort_by(|a, b| b.wasted_bytes.cmp(&a.wasted_bytes));
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_likely_monochrome_from_stats() {
        assert!(is_likely_monochrome_from_stats(1.0, 2.0, 20.0, 90.0));
        assert!(!is_likely_monochrome_from_stats(30.0, 2.0, 20.0, 90.0));
    }

    #[test]
    fn test_is_monochrome_image_gray_and_color() {
        let g = DynamicImage::new_luma8(16, 16);
        assert!(is_monochrome_image(&g, 20.0, 90.0));
        let mut rgb = image::RgbImage::new(16, 16);
        for (x, _, px) in rgb.enumerate_pixels_mut() {
            *px = if x < 8 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) };
        }
        assert!(!is_monochrome_image(&DynamicImage::ImageRgb8(rgb), 20.0, 90.0));
    }
}
