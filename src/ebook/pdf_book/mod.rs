//! Port of `doc_curation.ebook.pdf_book`.

pub mod booklet_maker;
pub mod latex;
pub mod pdf_maker;

use lopdf::Document;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

pub const SKT_FONT: &str =
    "/home/vvasuki/gitland/indic-transliteration/sanskrit-fonts/fonts/ttf-devanagari/TiroDevanagariSanskrit-Regular.ttf";

fn xelatex_render_snippet(tex_src: &str, out_pdf: &Path) -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let tex_path = tmp.path().join("page.tex");
    fs::write(&tex_path, tex_src).map_err(|e| e.to_string())?;
    let st = Command::new("xelatex")
        .args(["-interaction=nonstopmode"])
        .arg(&tex_path)
        .current_dir(tmp.path())
        .output()
        .map_err(|e| e.to_string())?;
    let pdf = tmp.path().join("page.pdf");
    if !pdf.is_file() {
        return Err(format!(
            "xelatex failed: {}",
            String::from_utf8_lossy(&st.stdout)
        ));
    }
    if let Some(p) = out_pdf.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    curation_utils::file_helper::move_file_cross_device_safe(
        &pdf.to_string_lossy(),
        &out_pdf.to_string_lossy(),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn save_grid_a3_pdf(
    text_or_md_path: &str,
    dest_file: &Path,
    num_cols: usize,
    num_rows: usize,
    font_path: &str,
    font_size: f64,
) -> Result<(), String> {
    let text = if Path::new(text_or_md_path).is_file() {
        let mut mf = md_curation::file::MdFile::new(text_or_md_path.to_string(), None);
        mf.read().map(|(_, c)| c).unwrap_or_else(|_| text_or_md_path.to_string())
    } else {
        text_or_md_path.to_string()
    };
    let escaped = latex::escape_latex(&text).replace('\n', r"\\ ");
    let mut rows_tex = String::new();
    for _r in 0..num_rows {
        let cells: Vec<String> = (0..num_cols)
            .map(|_| format!(r"\begin{{minipage}}[c][{:.2}cm][c]{{{:.2}cm}}\centering {escaped}\end{{minipage}}", 27.0 / num_rows as f64, 39.0 / num_cols as f64))
            .collect();
        rows_tex.push_str(&cells.join(" & "));
        rows_tex.push_str(" \\\\\\hline\n");
    }
    let col_spec = format!("|{}|", vec!["c"; num_cols].join("|"));
    let font_dir = Path::new(font_path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let font_file = Path::new(font_path).file_name().and_then(|s| s.to_str()).unwrap_or("TiroDevanagariSanskrit-Regular.ttf");
    let tex = format!(
        r"\documentclass{{article}}
\usepackage[a3paper,landscape,margin=5mm]{{geometry}}
\usepackage{{fontspec}}
\usepackage{{array}}
\setmainfont{{{font_file}}}[Path={font_dir}/,Script=Devanagari,Renderer=HarfBuzz]
\fontsize{{{font_size}pt}}{{{:.1}pt}}\selectfont
\pagestyle{{empty}}
\begin{{document}}
\begin{{center}}
\begin{{tabular}}{{{col_spec}}}
\hline
{rows_tex}\end{{tabular}}
\end{{center}}
\end{{document}}
",
        font_size * 1.4
    );
    xelatex_render_snippet(&tex, dest_file)
}

pub fn create_page_pdf(
    text: &str,
    width_pt: f64,
    height_pt: f64,
    font_path: &str,
    font_size: f64,
    out_pdf: &Path,
) -> Result<(), String> {
    let escaped = latex::escape_latex(text.trim()).replace('\n', r"\\ ");
    let font_dir = Path::new(font_path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let font_file = Path::new(font_path).file_name().and_then(|s| s.to_str()).unwrap_or("TiroDevanagariSanskrit-Regular.ttf");
    let tex = format!(
        r"\documentclass{{article}}
\usepackage[paperwidth={width_pt}pt,paperheight={height_pt}pt,margin=12pt]{{geometry}}
\usepackage{{fontspec}}
\setmainfont{{{font_file}}}[Path={font_dir}/,Script=Devanagari,Renderer=HarfBuzz]
\pagestyle{{empty}}
\begin{{document}}
\vspace*{{\fill}}
\begin{{center}}
{{\fontsize{{{font_size}pt}}{{{:.1}pt}}\selectfont {escaped}}}
\end{{center}}
\vspace*{{\fill}}
\end{{document}}
",
        font_size * 1.2
    );
    xelatex_render_snippet(&tex, out_pdf)
}

pub fn insert_text_at_index(
    text: &str,
    input_pdf_path: &Path,
    font_size: f64,
    index: isize,
    output_pdf_path: Option<&Path>,
) -> Result<(), String> {
    let out = output_pdf_path.unwrap_or(input_pdf_path);
    let rects = crate::pdf::get_pdf_page_rects(input_pdf_path)?;
    let (w, h) = rects.first().copied().unwrap_or((595.0, 842.0));
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let page_pdf = tmp.path().join("title.pdf");
    create_page_pdf(text, w, h, SKT_FONT, font_size, &page_pdf)?;

    let mut base = Document::load(input_pdf_path).map_err(|e| e.to_string())?;
    let ins = Document::load(&page_pdf).map_err(|e| e.to_string())?;
    let n = base.get_pages().len();
    let target_pos = if index < 0 { n } else { (index as usize).min(n) };
    // Append via pdfunite / qpdf for lossless page insertion at exact index
    let mut parts: Vec<PathBuf> = Vec::new();
    let split_part = |src: &Path, start1: usize, end1: usize, dst: &Path| -> Result<(), String> {
        let st = Command::new("qpdf")
            .arg(src)
            .arg("--pages")
            .arg(src)
            .arg(format!("{start1}-{end1}"))
            .arg("--")
            .arg(dst)
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err(format!("qpdf slice failed: {:?}", st.code()));
        }
        Ok(())
    };
    if target_pos > 0 && n > 0 {
        let p1 = tmp.path().join("part1.pdf");
        split_part(input_pdf_path, 1, target_pos, &p1)?;
        parts.push(p1);
    }
    parts.push(page_pdf);
    if target_pos < n {
        let p2 = tmp.path().join("part2.pdf");
        split_part(input_pdf_path, target_pos + 1, n, &p2)?;
        parts.push(p2);
    }
    let _ = (&mut base, &ins);
    let merged = tmp.path().join("merged.pdf");
    let mut cmd = Command::new("pdfunite");
    for p in &parts {
        cmd.arg(p);
    }
    cmd.arg(&merged);
    let st = cmd.status().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err(format!("pdfunite failed: {:?}", st.code()));
    }
    curation_utils::file_helper::move_file_cross_device_safe(
        &merged.to_string_lossy(),
        &out.to_string_lossy(),
    )
    .map_err(|e| e.to_string())
}

pub fn trim_pdf_until_text(
    input_pdf_path: &Path,
    target_pattern: &str,
    output_pdf_path: Option<&Path>,
    start_index: usize,
    case_sensitive: bool,
) -> Result<(), String> {
    let out = output_pdf_path.unwrap_or(input_pdf_path);
    let n = crate::pdf::get_pdf_page_count(input_pdf_path)?;
    let pat = if case_sensitive {
        format!("(?s){target_pattern}")
    } else {
        format!("(?is){target_pattern}")
    };
    let re = Regex::new(&pat).map_err(|e| e.to_string())?;
    let mut trigger = None;
    for i in start_index..n {
        let p = (i + 1).to_string();
        if let Ok(po) = Command::new("pdftotext")
            .args(["-f", &p, "-l", &p])
            .arg(input_pdf_path)
            .arg("-")
            .output()
        {
            if po.status.success() {
                let txt = String::from_utf8_lossy(&po.stdout);
                if re.is_match(txt.trim()) {
                    trigger = Some(i);
                    break;
                }
            }
        }
    }
    let Some(trig) = trigger else {
        return Ok(());
    };
    let mut keep_0: Vec<usize> = (0..start_index.min(n)).collect();
    keep_0.extend(trig..n);
    crate::ebook::calibre_helper::reorder_and_drop_blank_pages(input_pdf_path, &keep_0)?;
    if out != input_pdf_path {
        fs::copy(input_pdf_path, out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn get_page_index_with_pattern(
    target_pattern: &str,
    pdf_path: &Path,
    start_index: usize,
    search_direction: Option<&str>,
) -> Result<isize, String> {
    let n = crate::pdf::get_pdf_page_count(pdf_path)?;
    let re = Regex::new(&format!("(?is){target_pattern}")).map_err(|e| e.to_string())?;
    let indices: Vec<usize> = if search_direction.is_some() {
        (start_index..n).rev().collect()
    } else {
        (start_index..n).collect()
    };
    for i in indices {
        let p = (i + 1).to_string();
        if let Ok(po) = Command::new("pdftotext")
            .args(["-f", &p, "-l", &p])
            .arg(pdf_path)
            .arg("-")
            .output()
        {
            if po.status.success() {
                let txt = String::from_utf8_lossy(&po.stdout);
                if re.is_match(&txt) {
                    return Ok(i as isize);
                }
            }
        }
    }
    Ok(-1)
}

pub fn cbr_to_temp_pdf(cbr_path: &Path, temp_pdf_path: &Path) -> Result<(), String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let st = Command::new("unrar")
        .args(["x", "-o+"])
        .arg(cbr_path)
        .arg(tmp.path())
        .status()
        .or_else(|_| {
            Command::new("7z")
                .args(["x", "-y", &format!("-o{}", tmp.path().display())])
                .arg(cbr_path)
                .status()
        })
        .map_err(|e| e.to_string())?;
    if !st.success() {
        return Err(format!("Failed to extract CBR {}: {:?}", cbr_path.display(), st.code()));
    }
    let mut imgs: Vec<PathBuf> = WalkDir::new(tmp.path())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp"))
        })
        .collect();
    imgs.sort();
    let mut img_bytes = Vec::with_capacity(imgs.len());
    for p in imgs {
        let dyn_im = image::open(&p).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        dyn_im
            .to_rgb8()
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Jpeg)
            .map_err(|e| e.to_string())?;
        img_bytes.push(buf);
    }
    crate::pdf::image_bytes_list_to_pdf(&img_bytes, temp_pdf_path)
}
