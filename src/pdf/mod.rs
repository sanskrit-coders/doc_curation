//! Port of `doc_curation.pdf`.

pub mod book_extractor;
pub mod compressor;
pub mod detector;
pub mod drive_ocr;
pub mod drive_viewonly;
pub mod font_decoder;
pub mod google_vision;
pub mod ocr;
pub mod splitter;

use image::{DynamicImage, GrayImage, ImageFormat, RgbImage};
use lopdf::{dictionary, Document, Object, Stream};
use rand::seq::SliceRandom;
use scraper::{Html, Selector};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn page_size_pt(name: &str) -> Option<(f64, f64)> {
    match name.to_lowercase().as_str() {
        "a5" => Some((420.0, 595.0)),
        "a4" => Some((595.0, 842.0)),
        "letter" => Some((612.0, 792.0)),
        _ => None,
    }
}

pub fn get_ocr_dir(pdf_path: &Path, small_pdf_pages: Option<usize>) -> PathBuf {
    let parent = pdf_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = pdf_path.file_stem().and_then(|s| s.to_str()).unwrap_or("pdf");
    match small_pdf_pages {
        None => parent.join(format!("{stem}_splits")),
        Some(n) => parent.join(format!("{stem}_{n}_splits")),
    }
}

pub fn get_pdf_page_count(pdf_path: &Path) -> Result<usize, String> {
    if let Ok(doc) = Document::load(pdf_path) {
        return Ok(doc.get_pages().len());
    }
    let out = Command::new("pdfinfo")
        .arg(pdf_path)
        .output()
        .map_err(|e| format!("pdfinfo failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "pdfinfo failed on {}: {}",
            pdf_path.display(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for ln in stdout.lines() {
        if let Some(rest) = ln.strip_prefix("Pages:") {
            if let Ok(n) = rest.trim().parse::<usize>() {
                return Ok(n);
            }
        }
    }
    Err(format!("Could not parse page count for {}", pdf_path.display()))
}

pub fn get_page_box(doc: &Document, page_id: lopdf::ObjectId, key: &[u8]) -> Option<[f64; 4]> {
    let mut cur = Some(page_id);
    let mut hops = 0usize;
    while let Some(id) = cur {
        if hops > 16 {
            break;
        }
        hops += 1;
        let Ok(Object::Dictionary(ref dict)) = doc.get_object(id) else {
            break;
        };
        if let Ok(arr_obj) = dict.get(key) {
            if let Ok(arr) = doc.dereference(arr_obj).and_then(|(_, o)| o.as_array()) {
                if arr.len() == 4 {
                    let num = |o: &Object| -> Option<f64> {
                        match o {
                            Object::Integer(i) => Some(*i as f64),
                            Object::Real(f) => Some(*f),
                            _ => None,
                        }
                    };
                    if let (Some(a), Some(b), Some(c), Some(d)) =
                        (num(&arr[0]), num(&arr[1]), num(&arr[2]), num(&arr[3]))
                    {
                        return Some([a, b, c, d]);
                    }
                }
            }
        }
        cur = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    None
}

pub fn get_pdf_page_rects(pdf_path: &Path) -> Result<Vec<(f64, f64)>, String> {
    let doc = Document::load(pdf_path).map_err(|e| format!("lopdf load {}: {e}", pdf_path.display()))?;
    let pages = doc.get_pages();
    let mut rects = Vec::with_capacity(pages.len());
    for (_, pid) in pages {
        let mut rect = (595.0f64, 842.0f64);
        if let Some(mb) = get_page_box(&doc, pid, b"CropBox").or_else(|| get_page_box(&doc, pid, b"MediaBox")) {
            rect = ((mb[2] - mb[0]).abs(), (mb[3] - mb[1]).abs());
        }
        rects.push(rect);
    }
    Ok(rects)
}

/// Render 1-based page from `pdf_path` via `mutool draw` (in-memory PPM/PGM, falls back to `pdftoppm`).
pub fn render_pdf_page_rgb(
    pdf_path: &Path,
    page_1based: usize,
    dpi: u32,
    max_dim_px: Option<u32>,
) -> Result<RgbImage, String> {
    let mut eff_dpi = dpi as f64;
    if let Some(max_px) = max_dim_px {
        if let Ok(rects) = get_pdf_page_rects(pdf_path) {
            if let Some(&(pw, ph)) = rects.get(page_1based.saturating_sub(1)) {
                let max_pt = pw.max(ph);
                if max_pt > 0.0 {
                    let scale = eff_dpi / 72.0;
                    if max_pt * scale > max_px as f64 {
                        eff_dpi = (max_px as f64 / max_pt) * 72.0;
                    }
                }
            }
        }
    }
    let r_arg = format!("{}", eff_dpi.round().max(10.0) as u32);
    let p_arg = page_1based.to_string();
    let out = Command::new("mutool")
        .args(["draw", "-F", "ppm", "-r", &r_arg, "-o", "-"])
        .arg(pdf_path)
        .arg(&p_arg)
        .output();
    if let Ok(o) = out {
        if o.status.success() && !o.stdout.is_empty() {
            if let Ok(dyn_img) = image::load_from_memory_with_format(&o.stdout, ImageFormat::Pnm) {
                return Ok(dyn_img.to_rgb8());
            }
        }
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let prefix = tmp.path().join("page");
    let st = Command::new("pdftoppm")
        .args(["-png", "-r", &r_arg, "-f", &p_arg, "-l", &p_arg, "-singlefile"])
        .arg(pdf_path)
        .arg(&prefix)
        .status()
        .map_err(|e| format!("pdftoppm failed: {e}"))?;
    if !st.success() {
        return Err(format!("pdftoppm exit {:?} on {}", st.code(), pdf_path.display()));
    }
    let png_path = tmp.path().join("page.png");
    let dyn_img = image::open(&png_path).map_err(|e| e.to_string())?;
    Ok(dyn_img.to_rgb8())
}

pub fn render_pdf_page_gray(
    pdf_path: &Path,
    page_1based: usize,
    dpi: u32,
    max_dim_px: Option<u32>,
) -> Result<GrayImage, String> {
    let rgb = render_pdf_page_rgb(pdf_path, page_1based, dpi, max_dim_px)?;
    Ok(image::imageops::grayscale(&rgb))
}

pub fn get_max_dpi(pdf_path: &Path, sample_pages: usize) -> Result<(f64, Vec<(usize, f64)>), String> {
    let doc = Document::load(pdf_path).map_err(|e| e.to_string())?;
    let pages = doc.get_pages();
    let total_pages = pages.len();
    if total_pages == 0 {
        return Ok((0.0, Vec::new()));
    }
    let mut idxs: Vec<usize> = (1..=total_pages).collect();
    if idxs.len() > sample_pages {
        let mut rng = rand::rng();
        idxs.shuffle(&mut rng);
        idxs.truncate(sample_pages);
        idxs.sort_unstable();
    }

    let mut max_dpi = 0.0f64;
    let mut details = Vec::new();
    for pno in idxs {
        let Some(&pid) = pages.get(&(pno as u32)) else {
            continue;
        };
        let (pw, ph) = match get_page_box(&doc, pid, b"MediaBox") {
            Some(mb) => ((mb[2] - mb[0]).abs(), (mb[3] - mb[1]).abs()),
            None => (595.0, 842.0),
        };
        let width_in = (pw / 72.0).max(0.01);
        let height_in = (ph / 72.0).max(0.01);
        if let Ok(imgs) = doc.get_page_images(pid) {
            for img in imgs {
                let dpi_x = img.width as f64 / width_in;
                let dpi_y = img.height as f64 / height_in;
                let avg_dpi = (dpi_x + dpi_y) / 2.0;
                details.push((pno, avg_dpi));
                if avg_dpi > max_dpi {
                    max_dpi = avg_dpi;
                }
            }
        }
    }
    Ok((max_dpi, details))
}

pub fn get_page_margins(
    pdf_path: &Path,
    page_num: usize,
    page_size: &str,
) -> Result<Option<HashMap<String, f64>>, String> {
    let (width_pt, height_pt) = page_size_pt(page_size)
        .ok_or_else(|| format!("Unknown page_size: {page_size}"))?;
    let p_str = page_num.to_string();
    let out = Command::new("pdftotext")
        .args(["-bbox-layout", "-f", &p_str, "-l", &p_str])
        .arg(pdf_path)
        .arg("-")
        .output()
        .map_err(|e| format!("pdftotext failed: {e}"))?;
    if !out.status.success() {
        return Err(format!("pdftotext failed: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let html = Html::parse_document(&String::from_utf8_lossy(&out.stdout));
    let sel = Selector::parse("word").unwrap();
    let mut xmins = Vec::new();
    let mut xmaxs = Vec::new();
    let mut ymins = Vec::new();
    let mut ymaxs = Vec::new();
    for el in html.select(&sel) {
        let a = el.value();
        if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
            a.attr("xmin").and_then(|s| s.parse::<f64>().ok()),
            a.attr("ymin").and_then(|s| s.parse::<f64>().ok()),
            a.attr("xmax").and_then(|s| s.parse::<f64>().ok()),
            a.attr("ymax").and_then(|s| s.parse::<f64>().ok()),
        ) {
            xmins.push(x0);
            xmaxs.push(x1);
            ymins.push(y0);
            ymaxs.push(y1);
        }
    }
    if xmins.is_empty() {
        return Ok(None);
    }
    let pt_to_mm = 0.3528;
    let mut res = HashMap::new();
    res.insert("left_mm".to_string(), xmins.into_iter().fold(f64::INFINITY, f64::min) * pt_to_mm);
    res.insert("right_mm".to_string(), (width_pt - xmaxs.into_iter().fold(f64::NEG_INFINITY, f64::max)) * pt_to_mm);
    res.insert("top_mm".to_string(), ymins.into_iter().fold(f64::INFINITY, f64::min) * pt_to_mm);
    res.insert("bottom_mm".to_string(), (height_pt - ymaxs.into_iter().fold(f64::NEG_INFINITY, f64::max)) * pt_to_mm);
    Ok(Some(res))
}

pub fn sample_pdf_margins(
    pdf_path: &Path,
    n: usize,
    page_size: &str,
    page_type: &str,
) -> Result<(HashMap<String, f64>, Vec<usize>), String> {
    let pages = get_pdf_page_count(pdf_path)?;
    let mut candidates: Vec<usize> = match page_type {
        "odd" => (1..=pages).filter(|p| p % 2 == 1).collect(),
        "even" => (1..=pages).filter(|p| p % 2 == 0).collect(),
        _ => (1..=pages).collect(),
    };
    let mut rng = rand::rng();
    candidates.shuffle(&mut rng);
    candidates.truncate(n.min(candidates.len()));
    let mut margins_list = Vec::new();
    for &p in &candidates {
        if let Some(m) = get_page_margins(pdf_path, p, page_size)? {
            margins_list.push(m);
        }
    }
    if margins_list.is_empty() {
        return Err("No text pages found to sample margins".to_string());
    }
    let mut avg = HashMap::new();
    for k in ["left_mm", "right_mm", "top_mm", "bottom_mm"] {
        let sum: f64 = margins_list.iter().filter_map(|m| m.get(k)).sum();
        avg.insert(k.to_string(), sum / margins_list.len() as f64);
    }
    Ok((avg, candidates))
}

pub fn split_into_small_pdfs(
    pdf_path: &Path,
    output_directory: Option<&Path>,
    start_page: usize,
    end_page: Option<usize>,
    small_pdf_pages: usize,
) -> Result<Vec<PathBuf>, String> {
    let total = get_pdf_page_count(pdf_path)?;
    let end_p = end_page.unwrap_or(total).min(total);
    let out_dir = output_directory
        .map(PathBuf::from)
        .unwrap_or_else(|| get_ocr_dir(pdf_path, Some(small_pdf_pages)));
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let stem = pdf_path.file_stem().and_then(|s| s.to_str()).unwrap_or("pdf");
    let step = small_pdf_pages.max(1);
    let mut dest_pdfs = Vec::new();
    let mut cur = start_page.max(1);
    while cur <= end_p {
        let chunk_end = (cur + step - 1).min(end_p);
        let dest = out_dir.join(format!("{stem}_{cur:04}-{chunk_end:04}.pdf"));
        if !dest.exists() {
            let range = format!("{cur}-{chunk_end}");
            let st = Command::new("mutool")
                .args(["merge", "-o"])
                .arg(&dest)
                .arg(pdf_path)
                .arg(&range)
                .status()
                .map_err(|e| format!("mutool merge failed: {e}"))?;
            if !st.success() {
                return Err(format!("mutool merge failed on {} ({range})", pdf_path.display()));
            }
        }
        dest_pdfs.push(dest);
        cur = chunk_end + 1;
    }
    Ok(dest_pdfs)
}

pub fn compress_with_gs(
    input_file_path: &Path,
    output_file_path: Option<&Path>,
    quality: &str,
) -> Result<f64, String> {
    if !input_file_path.is_file() {
        return Err(format!("Invalid input PDF path: {}", input_file_path.display()));
    }
    let init_size = fs::metadata(input_file_path).map_err(|e| e.to_string())?.len() as f64;
    let out_path = output_file_path
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let s = input_file_path.to_string_lossy();
            PathBuf::from(s.replace(".pdf", "_small.pdf"))
        });
    let tmp_path = PathBuf::from(format!("{}.tmp.pdf", out_path.display()));
    let gs_res = Command::new("gs")
        .args([
            "-sDEVICE=pdfwrite",
            "-dCompatibilityLevel=1.4",
            &format!("-dPDFSETTINGS=/{quality}"),
            "-dFILTERTEXT",
            "-dNOPAUSE",
            "-dQUIET",
            "-dBATCH",
            &format!("-sOutputFile={}", tmp_path.display()),
        ])
        .arg(input_file_path)
        .status();
    match gs_res {
        Ok(st) if st.success() => {
            fs::rename(&tmp_path, &out_path).map_err(|e| e.to_string())?;
        }
        Ok(st) => {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("gs exited with {:?}", st.code()));
        }
        Err(_) => {
            fs::copy(input_file_path, &out_path).map_err(|e| e.to_string())?;
        }
    }
    let final_size = fs::metadata(&out_path).map_err(|e| e.to_string())?.len() as f64;
    Ok(if init_size > 0.0 { 1.0 - (final_size / init_size) } else { 0.0 })
}

pub fn detext_via_ps(input_file_path: &Path, output_file_path: &Path) -> Result<(), String> {
    if let Some(p) = output_file_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let ps_path = PathBuf::from(format!("{}.ps", input_file_path.with_extension("").display()));
    let st1 = Command::new("pdf2ps").arg(input_file_path).arg(&ps_path).status().map_err(|e| e.to_string())?;
    if !st1.success() {
        return Err("pdf2ps failed".to_string());
    }
    let st2 = Command::new("ps2pdf").arg(&ps_path).arg(output_file_path).status().map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&ps_path);
    if !st2.success() {
        return Err("ps2pdf failed".to_string());
    }
    Ok(())
}

pub fn dump_images(input_file_path: &Path, output_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let existing = fs::read_dir(output_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .any(|e| e.path().extension().and_then(|s| s.to_str()) == Some("jpg"));
    if existing {
        return Ok(());
    }
    let stem = input_file_path.file_stem().and_then(|s| s.to_str()).unwrap_or("page");
    let prefix = output_dir.join(format!("{stem}_"));
    let st = Command::new("pdftoppm")
        .args(["-jpeg"])
        .arg(input_file_path)
        .arg(&prefix)
        .status()
        .map_err(|e| format!("pdftoppm failed: {e}"))?;
    if !st.success() {
        return Err(format!("pdftoppm failed with {:?}", st.code()));
    }
    Ok(())
}

/// Write a multi-page PDF from ordered image bytes (PNG/JPEG) or paths using `lopdf` JPEG embedding.
pub fn image_bytes_list_to_pdf(images_bytes: &[Vec<u8>], output_path: &Path) -> Result<(), String> {
    if images_bytes.is_empty() {
        return Err("No images provided to build PDF".to_string());
    }
    if let Some(p) = output_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut page_ids = Vec::with_capacity(images_bytes.len());

    for raw in images_bytes {
        let dyn_img: DynamicImage = image::load_from_memory(raw).map_err(|e| e.to_string())?;
        let rgb = dyn_img.to_rgb8();
        let w = rgb.width();
        let h = rgb.height();
        let mut jpeg_buf = Vec::new();
        {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut jpeg_buf), 90);
            enc.encode_image(&rgb).map_err(|e| e.to_string())?;
        }
        let img_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => w as i64,
                "Height" => h as i64,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8i64,
                "Filter" => "DCTDecode",
            },
            jpeg_buf,
        ));
        let content = format!("q\n{w} 0 0 {h} 0 0 cm\n/Im0 Do\nQ\n");
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        let resources_id = doc.add_object(dictionary! {
            "XObject" => dictionary! { "Im0" => img_id },
        });
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), (w as i64).into(), (h as i64).into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        page_ids.push(Object::Reference(page_id));
    }

    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Count" => page_ids.len() as i64,
        "Kids" => page_ids,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();
    doc.save(output_path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn images_to_pdf(image_dir: &Path, output_path: &Path) -> Result<(), String> {
    let mut imgs: Vec<PathBuf> = fs::read_dir(image_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jpg"))
        .collect();
    imgs.sort();
    let mut bufs = Vec::with_capacity(imgs.len());
    for p in imgs {
        bufs.push(fs::read(&p).map_err(|e| e.to_string())?);
    }
    image_bytes_list_to_pdf(&bufs, output_path)
}

pub fn detext_via_jpg(input_file_path: &Path, output_file_path: Option<&Path>) -> Result<PathBuf, String> {
    let img_dir = get_ocr_dir(input_file_path, Some(1));
    dump_images(input_file_path, &img_dir)?;
    let out = output_file_path.map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(input_file_path.to_string_lossy().replace(".pdf", "_detexted.pdf"))
    });
    images_to_pdf(&img_dir, &out)?;
    Ok(out)
}

pub fn detext_with_pdfimages(input_file_path: &Path, output_file_path: &Path) -> Result<(), String> {
    let img_dir = get_ocr_dir(input_file_path, Some(1));
    fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;
    let st = Command::new("pdfimages")
        .args(["-j"])
        .arg(input_file_path)
        .arg(img_dir.join("page"))
        .status()
        .map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("pdfimages failed".to_string());
    }
    images_to_pdf(&img_dir, output_file_path)?;
    let _ = fs::remove_dir_all(&img_dir);
    Ok(())
}

#[derive(Deserialize)]
struct CropBoxItem {
    page: usize,
    box_2d: [f64; 4],
}

pub fn crop_pdf_with_json(
    input_pdf_path: &Path,
    output_pdf_path: &Path,
    json_path: &Path,
) -> Result<(), String> {
    let raw = fs::read_to_string(json_path).map_err(|e| e.to_string())?;
    let items: Vec<CropBoxItem> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut doc = Document::load(input_pdf_path).map_err(|e| e.to_string())?;
    let pages = doc.get_pages();
    for item in items {
        let pno = item.page as u32;
        let Some(&pid) = pages.get(&pno) else {
            continue;
        };
        let orig_h = match get_page_box(&doc, pid, b"MediaBox") {
            Some(mb) => (mb[3] - mb[1]).abs(),
            None => 842.0,
        };
        let [jx, jy, jw, jh] = item.box_2d;
        let left = jx;
        let right = jx + jw;
        let top = orig_h - jy;
        let bottom = orig_h - (jy + jh);
        let arr = Object::Array(vec![
            Object::Real(left),
            Object::Real(bottom),
            Object::Real(right),
            Object::Real(top),
        ]);
        if let Ok(Object::Dictionary(ref mut dict)) = doc.get_object_mut(pid) {
            dict.set("CropBox", arr.clone());
            dict.set("MediaBox", arr);
        }
    }
    doc.save(output_pdf_path).map_err(|e| e.to_string())?;
    Ok(())
}

/// True if `pdftotext` over the first `sample_pages` yields more than `min_chars`
/// non-whitespace characters (used to detect embedded/stale OCR text layers).
pub fn has_text_layer(pdf_path: &Path, sample_pages: usize, min_chars: usize) -> bool {
    let last_page = sample_pages.max(1).to_string();
    let Ok(out) = Command::new("pdftotext")
        .args(["-f", "1", "-l", &last_page])
        .arg(pdf_path)
        .arg("-")
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.chars().filter(|c| !c.is_whitespace()).count() > min_chars
}

/// Combine consecutive pairs of pages `(1,2), (3,4), ...` side-by-side horizontally
/// into a rasterized (detexted) PDF — useful for 2-up slide exports before Drive OCR.
pub fn stitch_two_up_pdf(
    pdf_path: &Path,
    output_path: Option<&Path>,
    dpi: u32,
    jpeg_quality: u8,
) -> Result<PathBuf, String> {
    let total = get_pdf_page_count(pdf_path)?;
    if total == 0 {
        return Err(format!("Empty PDF: {}", pdf_path.display()));
    }
    let out = output_path.map(PathBuf::from).unwrap_or_else(|| {
        let stem = pdf_path.file_stem().and_then(|s| s.to_str()).unwrap_or("pdf");
        pdf_path.with_file_name(format!("{stem}_stitched.pdf"))
    });
    let mut page_bytes: Vec<Vec<u8>> = Vec::with_capacity(total.div_ceil(2));
    let mut pno = 1usize;
    while pno <= total {
        let left = render_pdf_page_rgb(pdf_path, pno, dpi, None)?;
        let combined = if pno + 1 <= total {
            let right = render_pdf_page_rgb(pdf_path, pno + 1, dpi, None)?;
            let w = left.width() + right.width();
            let h = left.height().max(right.height());
            let mut canvas = RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
            image::imageops::overlay(&mut canvas, &left, 0, 0);
            image::imageops::overlay(&mut canvas, &right, left.width() as i64, 0);
            canvas
        } else {
            left
        };
        let mut jpeg_buf = Vec::new();
        {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                Cursor::new(&mut jpeg_buf),
                jpeg_quality.clamp(30, 98),
            );
            enc.encode_image(&combined).map_err(|e| e.to_string())?;
        }
        page_bytes.push(jpeg_buf);
        pno += 2;
    }
    image_bytes_list_to_pdf(&page_bytes, &out)?;
    Ok(out)
}
