//! Convert `.docx` documents with embedded images and tables into Markdown + JPEG-optimized `images/`.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use quick_xml::events::Event;
use quick_xml::Reader;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

/// Options controlling `.docx` → Markdown conversion and JPEG image extraction.
#[derive(Debug, Clone)]
pub struct DocxToMdOptions {
    pub title: Option<String>,
    pub images_dir: PathBuf,
    pub image_url_prefix: String,
    pub max_dim: u32,
    pub jpeg_quality: u8,
    pub write_gallery_index: bool,
    pub gallery_title: String,
}

impl DocxToMdOptions {
    pub fn new(images_dir: PathBuf, image_url_prefix: String) -> Self {
        Self {
            title: None,
            images_dir,
            image_url_prefix,
            max_dim: 1800,
            jpeg_quality: 85,
            write_gallery_index: true,
            gallery_title: "+चित्राणि".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DocxToMdReport {
    pub out_md: PathBuf,
    pub images_dir: PathBuf,
    pub unique_images: usize,
    pub total_image_refs: usize,
}

fn attr_val(e: &quick_xml::events::BytesStart<'_>, suffix: &str) -> Option<String> {
    for a in e.attributes().flatten() {
        let k = a.key.as_ref();
        if k == suffix
            || (k.ends_with(suffix)
                && (k.len() == suffix.len() || k.as_bytes()[k.len() - suffix.len() - 1] == b':'))
        {
            return Some(html_escape::decode_html_entities(a.value.as_ref()).into_owned());
        }
    }
    None
}

fn parse_rels(xml: &str) -> Result<HashMap<String, String>, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut map = HashMap::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == "Relationship" {
                    if let (Some(id), Some(target)) = (attr_val(&e, "Id"), attr_val(&e, "Target")) {
                        map.insert(id, target);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error in document.xml.rels: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(map)
}

fn save_optimized_jpeg(raw: &[u8], out_path: &Path, max_dim: u32, quality: u8) -> Result<(), String> {
    let mut dyn_img: DynamicImage =
        image::load_from_memory(raw).map_err(|e| format!("Failed decoding image {}: {e}", out_path.display()))?;
    let (w, h) = dyn_img.dimensions();
    if max_dim > 0 && w.max(h) > max_dim {
        let scale = max_dim as f64 / w.max(h) as f64;
        let nw = ((w as f64 * scale).round() as u32).max(1);
        let nh = ((h as f64 * scale).round() as u32).max(1);
        dyn_img = dyn_img.resize(nw, nh, FilterType::Lanczos3);
    }
    let rgb = match dyn_img {
        DynamicImage::ImageRgb8(img) => img,
        other => {
            let rgba: RgbaImage = other.to_rgba8();
            let (rw, rh) = rgba.dimensions();
            let mut out = image::RgbImage::new(rw, rh);
            for (x, y, Rgba([r, g, b, a])) in rgba.enumerate_pixels() {
                if *a == 255 {
                    out.put_pixel(x, y, image::Rgb([*r, *g, *b]));
                } else {
                    let alpha = *a as f32 / 255.0;
                    let blend = |c: u8| -> u8 {
                        ((c as f32 * alpha) + (255.0 * (1.0 - alpha))).round().clamp(0.0, 255.0) as u8
                    };
                    out.put_pixel(x, y, image::Rgb([blend(*r), blend(*g), blend(*b)]));
                }
            }
            out
        }
    };
    if let Some(p) = out_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let mut jpeg_buf = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(Cursor::new(&mut jpeg_buf), quality.clamp(30, 98));
    enc.encode_image(&rgb).map_err(|e| e.to_string())?;
    fs::write(out_path, jpeg_buf).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Default)]
struct ParaState {
    style: String,
    is_num: bool,
    runs_text: String,
    pending_font: Option<String>,
    pending_buf: String,
    all_bold: bool,
    has_non_ws: bool,
    img_rids: Vec<String>,
}

const PUA_NEONATRAJ_SENTINEL: &str = "__pua_neonatraj__";

fn detect_legacy_font(fonts: &[String], text: &str) -> Option<String> {
    for f in fonts {
        if font_converter::decode_known_font_text(f, text, 0).is_some() {
            return Some(f.clone());
        }
    }
    if text.chars().any(|c| ('\u{F020}'..='\u{F0FE}').contains(&c)) {
        return Some(PUA_NEONATRAJ_SENTINEL.to_string());
    }
    None
}

impl ParaState {
    fn new() -> Self {
        Self {
            all_bold: true,
            ..Self::default()
        }
    }

    fn flush_font(&mut self) {
        if self.pending_buf.is_empty() {
            self.pending_font = None;
            return;
        }
        let raw = std::mem::take(&mut self.pending_buf);
        if let Some(font) = self.pending_font.take() {
            let decoded = if font == PUA_NEONATRAJ_SENTINEL {
                font_converter::decode_neonatraj(&raw)
            } else {
                font_converter::decode_known_font_text(&font, &raw, 0).unwrap_or(raw)
            };
            self.runs_text.push_str(&decoded);
        } else {
            self.runs_text.push_str(&raw);
        }
    }

    fn push_run(&mut self, fonts: &[String], text: &str) {
        if text.is_empty() {
            return;
        }
        let eff_font = detect_legacy_font(fonts, text);
        if eff_font != self.pending_font {
            self.flush_font();
            self.pending_font = eff_font;
        }
        self.pending_buf.push_str(text);
    }
}

#[derive(Default)]
struct TableState {
    rows: Vec<Vec<String>>,
    cur_row: Vec<String>,
    /// Depth inside cell: 0 = direct cell paragraphs, >=1 = nested table
    nested_tbl_depth: usize,
    cell_paras: Vec<String>,
    nested_rows: Vec<Vec<String>>,
    cur_nested_row: Vec<String>,
}

/// Convert a `.docx` file to Markdown and extract/deduplicate embedded images as JPEGs.
pub fn convert_docx_to_md(
    docx_path: &Path,
    out_md: &Path,
    opts: &DocxToMdOptions,
) -> Result<DocxToMdReport, String> {
    let file = fs::File::open(docx_path)
        .map_err(|e| format!("Failed to open {}: {e}", docx_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Invalid docx zip {}: {e}", docx_path.display()))?;

    let rels_xml = {
        let mut f = archive
            .by_name("word/_rels/document.xml.rels")
            .map_err(|e| format!("Missing word/_rels/document.xml.rels: {e}"))?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| e.to_string())?;
        s
    };
    let rel_map = parse_rels(&rels_xml)?;

    let doc_xml = {
        let mut f = archive
            .by_name("word/document.xml")
            .map_err(|e| format!("Missing word/document.xml: {e}"))?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| e.to_string())?;
        s
    };

    fs::create_dir_all(&opts.images_dir).map_err(|e| e.to_string())?;

    let mut target_to_fname: HashMap<String, String> = HashMap::new();
    let mut hash_to_fname: HashMap<String, String> = HashMap::new();
    let mut unique_count = 0usize;
    let mut total_refs = 0usize;

    let mut resolve_image = |rid: &str| -> Result<Option<String>, String> {
        let Some(target) = rel_map.get(rid) else {
            return Ok(None);
        };
        total_refs += 1;
        if let Some(fname) = target_to_fname.get(target) {
            return Ok(Some(fname.clone()));
        }
        let zpath = if target.starts_with("word/") {
            target.clone()
        } else {
            format!("word/{target}")
        };
        let raw = {
            let Ok(mut zf) = archive.by_name(&zpath) else {
                return Ok(None);
            };
            let mut buf = Vec::new();
            zf.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            buf
        };
        let digest = format!("{:x}", Sha256::digest(&raw));
        if let Some(existing) = hash_to_fname.get(&digest) {
            target_to_fname.insert(target.clone(), existing.clone());
            return Ok(Some(existing.clone()));
        }
        unique_count += 1;
        let fname = format!("{unique_count:02}.jpg");
        let out_img = opts.images_dir.join(&fname);
        save_optimized_jpeg(&raw, &out_img, opts.max_dim, opts.jpeg_quality)?;
        target_to_fname.insert(target.clone(), fname.clone());
        hash_to_fname.insert(digest, fname.clone());
        Ok(Some(fname))
    };

    let mut reader = Reader::from_str(&doc_xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    let mut in_body = false;
    let mut in_p = false;
    let mut in_r = false;
    let mut in_rpr = false;
    let mut in_ppr = false;
    let mut in_t = false;
    let mut cur_run_bold = false;
    let mut cur_run_fonts: Vec<String> = Vec::new();
    let mut cur_run_text = String::new();
    let mut cur_para = ParaState::new();
    let mut tbl_stack: Vec<TableState> = Vec::new();
    let mut in_tc = false;
    let mut out_lines: Vec<String> = Vec::new();
    let url_prefix = opts.image_url_prefix.trim_end_matches('/');

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let ln = e.local_name();
                match ln.as_ref() {
                    "body" => in_body = true,
                    "tbl" if in_body => {
                        if let Some(top) = tbl_stack.last_mut() {
                            top.nested_tbl_depth += 1;
                        } else {
                            tbl_stack.push(TableState::default());
                        }
                    }
                    "tr" if !tbl_stack.is_empty() => {
                        let top = tbl_stack.last_mut().unwrap();
                        if top.nested_tbl_depth > 0 {
                            top.cur_nested_row.clear();
                        } else {
                            top.cur_row.clear();
                        }
                    }
                    "tc" if !tbl_stack.is_empty() => {
                        let top = tbl_stack.last_mut().unwrap();
                        if top.nested_tbl_depth == 0 {
                            in_tc = true;
                            top.cell_paras.clear();
                            top.nested_rows.clear();
                        }
                    }
                    "p" if in_body => {
                        in_p = true;
                        cur_para = ParaState::new();
                    }
                    "pPr" if in_p => in_ppr = true,
                    "pStyle" if in_ppr => {
                        if let Some(v) = attr_val(&e, "val") {
                            cur_para.style = v;
                        }
                    }
                    "numPr" if in_ppr => cur_para.is_num = true,
                    "r" if in_p => {
                        in_r = true;
                        cur_run_bold = false;
                        cur_run_fonts.clear();
                        cur_run_text.clear();
                    }
                    "rPr" if in_r => in_rpr = true,
                    "rFonts" if in_rpr => {
                        for k in ["ascii", "hAnsi", "cs"] {
                            if let Some(v) = attr_val(&e, k) {
                                if !v.is_empty() && !cur_run_fonts.contains(&v) {
                                    cur_run_fonts.push(v);
                                }
                            }
                        }
                    }
                    "b" if in_rpr => {
                        let val = attr_val(&e, "val").unwrap_or_default();
                        if val != "0" && val != "false" {
                            cur_run_bold = true;
                        }
                    }
                    "t" if in_r => in_t = true,
                    "blip" if in_p => {
                        if let Some(rid) = attr_val(&e, "embed") {
                            cur_para.img_rids.push(rid);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let ln = e.local_name();
                match ln.as_ref() {
                    "pStyle" if in_ppr => {
                        if let Some(v) = attr_val(&e, "val") {
                            cur_para.style = v;
                        }
                    }
                    "numPr" if in_ppr => cur_para.is_num = true,
                    "rFonts" if in_rpr => {
                        for k in ["ascii", "hAnsi", "cs"] {
                            if let Some(v) = attr_val(&e, k) {
                                if !v.is_empty() && !cur_run_fonts.contains(&v) {
                                    cur_run_fonts.push(v);
                                }
                            }
                        }
                    }
                    "b" if in_rpr => {
                        let val = attr_val(&e, "val").unwrap_or_default();
                        if val != "0" && val != "false" {
                            cur_run_bold = true;
                        }
                    }
                    "blip" if in_p => {
                        if let Some(rid) = attr_val(&e, "embed") {
                            cur_para.img_rids.push(rid);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if in_t => {
                let s = html_escape::decode_html_entities(e.as_ref());
                cur_run_text.push_str(&s);
            }
            Ok(Event::End(e)) => {
                let ln = e.local_name();
                match ln.as_ref() {
                    "body" => in_body = false,
                    "t" => in_t = false,
                    "rPr" => in_rpr = false,
                    "r" if in_r => {
                        if !cur_run_text.trim().is_empty() {
                            cur_para.has_non_ws = true;
                            if !cur_run_bold {
                                cur_para.all_bold = false;
                            }
                        }
                        cur_para.push_run(&cur_run_fonts, &cur_run_text);
                        in_r = false;
                    }
                    "pPr" => in_ppr = false,
                    "p" if in_p => {
                        cur_para.flush_font();
                        let collapsed = cur_para
                            .runs_text
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        if let Some(top) = tbl_stack.last_mut() {
                            if top.nested_tbl_depth > 0 {
                                if !collapsed.is_empty() {
                                    top.cur_nested_row.push(collapsed);
                                }
                            } else if in_tc && !collapsed.is_empty() {
                                top.cell_paras.push(collapsed);
                            }
                        } else {
                            if !collapsed.is_empty() && collapsed != "." {
                                if collapsed.to_ascii_lowercase().starts_with("note:") {
                                    out_lines.push(format!("\n*{collapsed}*\n"));
                                } else if let Some(rest) = cur_para.style.strip_prefix("Heading") {
                                    let lvl = rest.parse::<usize>().unwrap_or(1) + 1;
                                    let hashes = "#".repeat(lvl.min(6));
                                    out_lines.push(format!("\n{hashes} {collapsed}\n"));
                                } else if cur_para.is_num {
                                    out_lines.push(format!("- {collapsed}"));
                                } else if cur_para.all_bold && cur_para.has_non_ws && collapsed.len() < 100 {
                                    out_lines.push(format!("\n## {collapsed}\n"));
                                } else {
                                    out_lines.push(format!("{collapsed}\n"));
                                }
                            }
                            for rid in &cur_para.img_rids {
                                if let Some(fname) = resolve_image(rid)? {
                                    if url_prefix.is_empty() {
                                        out_lines.push(format!("![]({fname})\n"));
                                    } else {
                                        out_lines.push(format!("![]({url_prefix}/{fname})\n"));
                                    }
                                }
                            }
                        }
                        in_p = false;
                    }
                    "tc" if !tbl_stack.is_empty() => {
                        let top = tbl_stack.last_mut().unwrap();
                        if top.nested_tbl_depth == 0 {
                            in_tc = false;
                            let cell_str = if !top.nested_rows.is_empty() {
                                let mut parts = top.cell_paras.clone();
                                for nr in &top.nested_rows {
                                    if nr.is_empty() {
                                        continue;
                                    }
                                    if nr.len() >= 2 && nr[0] == "Occasion" && nr[1].contains("Monthly") {
                                        continue;
                                    }
                                    if nr.len() > 1 {
                                        parts.push(format!("{} ({})", nr[0], nr[1..].join(", ")));
                                    } else {
                                        parts.push(nr[0].clone());
                                    }
                                }
                                parts.join("; ")
                            } else {
                                top.cell_paras.join("<br>")
                            };
                            top.cur_row.push(cell_str.replace('|', "\\|"));
                        }
                    }
                    "tr" if !tbl_stack.is_empty() => {
                        let top = tbl_stack.last_mut().unwrap();
                        if top.nested_tbl_depth > 0 {
                            if !top.cur_nested_row.is_empty() {
                                let r = std::mem::take(&mut top.cur_nested_row);
                                top.nested_rows.push(r);
                            }
                        } else if top.cur_row.iter().any(|c| !c.is_empty()) {
                            let r = std::mem::take(&mut top.cur_row);
                            top.rows.push(r);
                        }
                    }
                    "tbl" if !tbl_stack.is_empty() => {
                        let top = tbl_stack.last_mut().unwrap();
                        if top.nested_tbl_depth > 0 {
                            top.nested_tbl_depth -= 1;
                        } else {
                            let tbl = tbl_stack.pop().unwrap();
                            if !tbl.rows.is_empty() {
                                let ncols = tbl.rows.iter().map(|r| r.len()).max().unwrap_or(1);
                                out_lines.push(String::new());
                                for (ri, mut r) in tbl.rows.into_iter().enumerate() {
                                    while r.len() < ncols {
                                        r.push(String::new());
                                    }
                                    out_lines.push(format!("| {} |", r.join(" | ")));
                                    if ri == 0 {
                                        let sep = vec!["---"; ncols].join(" | ");
                                        out_lines.push(format!("| {sep} |"));
                                    }
                                }
                                out_lines.push(String::new());
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error in document.xml: {e}")),
            _ => {}
        }
        buf.clear();
    }

    let body = out_lines.join("\n").trim().to_string();
    let final_md = if let Some(ref t) = opts.title {
        let escaped = t.replace('"', "\\\"");
        format!("+++\ntitle = \"{escaped}\"\n+++\n\n{body}\n")
    } else {
        format!("{body}\n")
    };
    if let Some(p) = out_md.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::write(out_md, final_md).map_err(|e| e.to_string())?;

    if opts.write_gallery_index {
        let gallery_md = format!(
            "---\ntitle: {}\nunicode_script: devanagari\n---\n\n{{{{< gallery dir=\".\" figureClass=\"thumbnail\">}}}}\n",
            opts.gallery_title
        );
        fs::write(opts.images_dir.join("_index.md"), gallery_md).map_err(|e| e.to_string())?;
    }

    Ok(DocxToMdReport {
        out_md: out_md.to_path_buf(),
        images_dir: opts.images_dir.clone(),
        unique_images: unique_count,
        total_image_refs: total_refs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn test_convert_docx_to_md_with_table_and_dedup_image() {
        let tmp = tempfile::tempdir().unwrap();
        let docx_path = tmp.path().join("sample.docx");
        let out_md = tmp.path().join("sample.md");
        let images_dir = tmp.path().join("images");

        // Build a minimal valid PNG in memory
        let img = ImageBuffer::<Rgb<u8>, Vec<u8>>::from_pixel(4, 4, Rgb([200, 100, 50]));
        let mut png_bytes = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();

        let rels_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/img1.png"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/img2.png"/>
</Relationships>"#;

        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Section One</w:t></w:r></w:p>
    <w:p><w:r><w:t>Hello world</w:t></w:r></w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r><w:t>Col A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Col B</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>2</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:p><w:r><w:drawing><a:blip r:embed="rId1"/></w:drawing></w:r></w:p>
    <w:p><w:r><w:drawing><a:blip r:embed="rId2"/></w:drawing></w:r></w:p>
  </w:body>
</w:document>"#;

        {
            let f = fs::File::create(&docx_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let zopts = SimpleFileOptions::default();
            zw.start_file("word/_rels/document.xml.rels", zopts).unwrap();
            zw.write_all(rels_xml.as_bytes()).unwrap();
            zw.start_file("word/document.xml", zopts).unwrap();
            zw.write_all(doc_xml.as_bytes()).unwrap();
            zw.start_file("word/media/img1.png", zopts).unwrap();
            zw.write_all(&png_bytes).unwrap();
            zw.start_file("word/media/img2.png", zopts).unwrap();
            zw.write_all(&png_bytes).unwrap();
            zw.finish().unwrap();
        }

        let mut opts = DocxToMdOptions::new(images_dir.clone(), "/site/images".to_string());
        opts.title = Some("Sample Doc".to_string());
        let rep = convert_docx_to_md(&docx_path, &out_md, &opts).unwrap();

        assert_eq!(rep.unique_images, 1);
        assert_eq!(rep.total_image_refs, 2);
        assert!(images_dir.join("01.jpg").is_file());
        assert!(images_dir.join("_index.md").is_file());

        let md = fs::read_to_string(&out_md).unwrap();
        assert!(md.contains("title = \"Sample Doc\""));
        assert!(md.contains("## Section One"));
        assert!(md.contains("| Col A | Col B |"));
        assert!(md.contains("![](/site/images/01.jpg)"));
    }

    #[test]
    fn test_convert_docx_to_md_decodes_legacy_fonts() {
        let tmp = tempfile::tempdir().unwrap();
        let docx_path = tmp.path().join("legacy.docx");
        let out_md = tmp.path().join("legacy.md");
        let images_dir = tmp.path().join("images");

        let rels_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
</Relationships>"#;

        let doc_xml = concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:body>"#,
            r#"<w:p>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Times New Roman"/></w:rPr><w:t xml:space="preserve">Intro: </w:t></w:r>"#,
            // Split across two NeoNatrajMedium runs (second starts mid-word)
            r#"<w:r><w:rPr><w:rFonts w:ascii="NeoNatrajMedium"/></w:rPr><w:t>"#,
            "\u{F045}\u{F0CB}\u{F0AE}\u{F020}\u{F09C}\u{F0BA}\u{F0E7}\u{F057}\u{F0BD}",
            r#"</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="NeoNatrajMedium"/></w:rPr><w:t>"#,
            "\u{F04E}\u{F0FC}\u{F0FE}\u{F0C6}\u{F0AA}\u{F0EC}\u{F08C}\u{F07A}\u{F03A}",
            r#"</w:t></w:r>"#,
            r#"</w:p>"#,
            // PUA run without explicit rFonts + KrutiDev010 run
            r#"<w:p>"#,
            r#"<w:r><w:t>"#,
            "\u{F045}\u{F0CB}\u{F0AE}",
            r#"</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="Times New Roman"/></w:rPr><w:t xml:space="preserve"> and </w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rFonts w:ascii="KrutiDev010"/></w:rPr><w:t>Jherh</w:t></w:r>"#,
            r#"</w:p>"#,
            r#"</w:body></w:document>"#,
        );

        {
            let f = fs::File::create(&docx_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let zopts = SimpleFileOptions::default();
            zw.start_file("word/_rels/document.xml.rels", zopts).unwrap();
            zw.write_all(rels_xml.as_bytes()).unwrap();
            zw.start_file("word/document.xml", zopts).unwrap();
            zw.write_all(doc_xml.as_bytes()).unwrap();
            zw.finish().unwrap();
        }

        let mut opts = DocxToMdOptions::new(images_dir, String::new());
        opts.write_gallery_index = false;
        convert_docx_to_md(&docx_path, &out_md, &opts).unwrap();
        let md = fs::read_to_string(&out_md).unwrap();
        assert!(md.contains("Intro: अस्य पराङ्कुशमुनेः"), "got: {md}");
        assert!(md.contains("अस्य and श्रीमती"), "got: {md}");
    }
}
