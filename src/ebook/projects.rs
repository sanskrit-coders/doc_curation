//! Project ebook build recipes ported from `doc_curation_projects/ebooks/`.

use crate::ebook::{self, pdf_book::pdf_maker::BookletSpec};
use md_curation::content_processor::details::common as details_common;
use md_curation::file::Metadata;
use regex::Regex;
use sanscript::accent::{add_dependent_accents, DependentAccentParams};
use serde_json::Value;
use std::path::Path;
use std::sync::OnceLock;

pub const CSS_PATH: &str =
    "/home/vvasuki/gitland/sanskrit-coders/doc_curation/doc_curation/ebook/epub_style.css";
pub const OUT_PATH_BASE: &str = "/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/";
pub const APPENDIX_DG: &str =
    "/home/vvasuki/gitland/sanskrit/sanskrit.github.io/content/groups/dyuganga/_index.md";

pub const APASTAMBA_SRC_BASE: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH";

fn svara_split_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(\+\+\+\(.+?\)\+\+\+|[→|\[\]])").unwrap())
}

fn pada_header_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^पद-पाठः").unwrap())
}

/// Add dependent svaras (default ॒ / ᳜) alongside existing US accents (᳓ / ᳙) line-by-line.
pub fn add_dependent_svaras_linewise(text: &str) -> String {
    let params = DependentAccentParams {
        pauses: "[।॥\n,;]+".to_string(),
        ..DependentAccentParams::default()
    };
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if line.contains('᳓') || line.contains('᳙') {
            let mut last = 0;
            for m in svara_split_re().find_iter(line) {
                let seg = &line[last..m.start()];
                if !seg.is_empty() {
                    out.push_str(&add_dependent_accents(seg, &params));
                }
                out.push_str(m.as_str());
                last = m.end();
            }
            if last < line.len() {
                out.push_str(&add_dependent_accents(&line[last..], &params));
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Keep only `→` lines in `पद-पाठः` blocks, add `---` before top-level `वि॰प्र॰`/`विश्वास-प्रस्तुतिः` blocks,
/// and add dependent svaras linewise.
pub fn filter_ek_agnikandam(content: &str) -> String {
    let blocks = match details_common::parse_details(content, None, false, false, false, true) {
        Ok(b) => b,
        Err(_) => return add_dependent_svaras_linewise(content),
    };
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for blk in &blocks {
        let title = blk.title.trim();
        if pada_header_re().is_match(title) {
            let corr_lines: Vec<&str> = blk
                .body
                .lines()
                .map(str::trim)
                .filter(|l| l.contains('→'))
                .collect();
            let rep = if corr_lines.is_empty() {
                String::new()
            } else {
                format!(
                    "<details><summary>{}</summary>\n\n{}\n</details>",
                    blk.title_raw.trim(),
                    corr_lines.join("\n")
                )
            };
            edits.push((blk.start, blk.end, rep));
        } else if title.starts_with("वि॰प्र॰") || title.starts_with("विश्वास-प्रस्तुतिः") {
            let chars: Vec<char> = content.chars().collect();
            let raw: String = chars[blk.start..blk.end].iter().collect();
            edits.push((blk.start, blk.end, format!("\n\n---\n\n{raw}")));
        }
    }
    let out = if edits.is_empty() {
        content.to_string()
    } else {
        let mut chars: Vec<char> = content.chars().collect();
        edits.sort_by(|a, b| b.0.cmp(&a.0));
        for (s, e, rep) in edits {
            chars.splice(s..e, rep.chars());
        }
        chars.into_iter().collect()
    };
    add_dependent_svaras_linewise(&out)
}

fn meta_author_title(author: &str, title: Option<&str>) -> Metadata {
    let mut m = Metadata::new();
    m.insert("author".to_string(), Value::String(author.to_string()));
    if let Some(t) = title {
        m.insert("title".to_string(), Value::String(t.to_string()));
    }
    m
}

pub fn make_vedah_rk(overwrite: &str) -> Result<(), String> {
    let out_path = Path::new(OUT_PATH_BASE)
        .join("vedAH_Rk")
        .join("AshvalAyanaH/gRhyam");
    let meta = meta_author_title("आश्वलायनः, Oldenberg", None);
    ebook::make_all(
        Path::new("/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/sUtram/AshvalAyanaH/gRhyam/sarva-prastutiH"),
        &out_path,
        None,
        Some(Path::new(CSS_PATH)),
        Some(&meta),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        Some(r"मूलम्.*"),
        None,
        &[],
        &[],
        false,
        None,
        true,
    )
}

pub fn make_apastamba_dharma_sutram(overwrite: &str) -> Result<(), String> {
    let out_base = Path::new(OUT_PATH_BASE).join("vedAH_yajuH").join("ApastambaH");
    let src = Path::new(APASTAMBA_SRC_BASE).join("dharma-sUtram/sarva-prastutiH");
    let meta1 = meta_author_title("ApastambaH", Some("आपस्तम्ब-धर्म-सूत्राणि"));
    ebook::make_all(
        &src,
        &out_base.join("dharma-sUtram"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&meta1),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        Some(r"मूलम्.*"),
        None,
        &[],
        &[],
        false,
        Some(&add_dependent_svaras_linewise),
        true,
    )?;

    let meta2 = meta_author_title("ApastambaH", Some("आपस्तम्ब-धर्म-सूत्राणि (En)"));
    let a4 = [BookletSpec::parse("a4")];
    ebook::make_all(
        &src,
        &out_base.join("dharma-sUtram-en"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&meta2),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        Some(".*सर्वाष् .*"),
        Some(r"(मूलम्|हर|शङ्क).*"),
        Some(r".*"),
        &["iso"],
        &a4,
        false,
        Some(&add_dependent_svaras_linewise),
        true,
    )?;

    let meta3 = meta_author_title("ApastambaH", Some("आपस्तम्ब-धर्म-सूत्राणि - विषय-विभागः"));
    ebook::make_all(
        &Path::new(APASTAMBA_SRC_BASE).join("dharma-sUtram/viShaya-vibhAgaH"),
        &out_base.join("dharma-sUtra-viShaya-vibhAgaH"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&meta3),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        None,
        Some(r".*"),
        &[],
        &a4,
        false,
        Some(&add_dependent_svaras_linewise),
        true,
    )
}

pub fn make_apastamba_grhyam(overwrite: &str) -> Result<(), String> {
    let out_base = Path::new(OUT_PATH_BASE).join("vedAH_yajuH").join("ApastambaH");
    let src = Path::new(APASTAMBA_SRC_BASE).join("gRhyam/sarva-prastutiH");
    let m1 = meta_author_title("ApastambaH", Some("आपस्तम्ब-गृह्य-सूत्राणि"));
    ebook::make_all(
        &src,
        &out_base.join("gRhyam"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&m1),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        Some(r"मूलम्.*"),
        None,
        &[],
        &[],
        false,
        Some(&add_dependent_svaras_linewise),
        true,
    )?;

    let m2 = meta_author_title("ApastambaH", Some("आपस्तम्ब-गृह्य-सूत्राणि - कर्म-सङ्ग्रहः"));
    ebook::make_all(
        &Path::new(APASTAMBA_SRC_BASE).join("gRhyam/karmANi"),
        &out_base.join("gRhyam_karma-sangrahaH"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&m2),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        Some(r"मूलम्.*"),
        None,
        &[],
        &[],
        false,
        Some(&add_dependent_svaras_linewise),
        true,
    )?;

    let m3 = meta_author_title("ApastambaH", Some("आपस्तम्ब-गृह्य-सूत्राणि (En)"));
    ebook::make_all(
        &src,
        &out_base.join("gRhyam-en"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&m3),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        Some(r"(मूलम्|हर|सुद).*"),
        None,
        &[],
        &[],
        false,
        Some(&add_dependent_svaras_linewise),
        true,
    )
}

pub fn make_ek_agnikandam(overwrite: &str, use_sa_sutra: bool) -> Result<(), String> {
    const EK_EN_TRANSLATIONS: &str = "(?:C R Swaminathan|Eggeling|Gemini 3\\.8 Flash|Griffith|Jamison Brereton(?! Notes)|Keith|Macdonell|Oldenberg|Whitney|Wilson)(?:\\s*\\(.*\\))?";
    const EK_KEEP_DETAILS_BASE: &str = "वि॰प्र॰.*|विश्वास-प्रस्तुतिः.*|.*सर्वाष् .*|पद-पाठः.*";
    let rem_en_alt = format!("(?s)(?!(?:{EK_KEEP_DETAILS_BASE}|{EK_EN_TRANSLATIONS})$).*");
    let rem_no_tr_alt = format!("(?s)(?!(?:{EK_KEEP_DETAILS_BASE})$).*");
    let rem_no_tr_sa = format!("(?:मूलम्.*|छन्द-आदि.*|{EK_EN_TRANSLATIONS})");
    let rem_en_sa = "(?:मूलम्.*|छन्द-आदि.*)".to_string();

    let (ek_src, rem_en, rem_no_tr) = if use_sa_sutra {
        (
            "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/sa-sUtra-prastutiH",
            rem_en_sa,
            rem_no_tr_sa,
        )
    } else {
        (
            "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/sarva-prastutiH",
            rem_en_alt,
            rem_no_tr_alt,
        )
    };
    let out_path = Path::new(OUT_PATH_BASE).join("vedAH_yajuH/ApastambaH");
    let ek_omit = r".*1_02_hiraNyavarNAsh.*";
    let a4 = [BookletSpec::parse("a4")];

    let m_en = meta_author_title("ApastambaH", Some("एकाग्निकाण्डम् (En)"));
    ebook::make_all(
        Path::new(ek_src),
        &out_path.join("ekAgnikANDam-en"),
        Some(ek_omit),
        Some(Path::new(CSS_PATH)),
        Some(&m_en),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        Some(".*सर्वाष् .*"),
        Some(&rem_en),
        Some(".*"),
        &["iso"],
        &a4,
        false,
        Some(&filter_ek_agnikandam),
        false,
    )?;

    let m_sa = meta_author_title("ApastambaH", Some("एकाग्निकाण्डम्"));
    ebook::make_all(
        Path::new(ek_src),
        &out_path.join("ekAgnikANDam"),
        Some(ek_omit),
        Some(Path::new(CSS_PATH)),
        Some(&m_sa),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        Some(".*सर्वाष् .*"),
        Some(&rem_no_tr),
        Some(".*"),
        &["iso"],
        &a4,
        false,
        Some(&filter_ek_agnikandam),
        false,
    )
}

pub fn make_vedah_yajuh_shukla(overwrite: &str) -> Result<(), String> {
    let out_path = Path::new(OUT_PATH_BASE)
        .join("vedAH_yajuH")
        .join("mAdhyandinam")
        .join("shatapatha-brAhmaNam_mUlam");
    ebook::make_all(
        Path::new("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH"),
        &out_path,
        None,
        Some(Path::new(CSS_PATH)),
        None,
        2,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        Some(r"मूलम् - वि.*|वि.*|Egge.*|श्रीम.*|साय.*"),
        None,
        &[],
        &[],
        false,
        None,
        true,
    )
}

pub fn make_ramanujiiyam(overwrite: &str) -> Result<(), String> {
    let out_base = Path::new(OUT_PATH_BASE).join("rAmAnujIyam");
    let m1 = meta_author_title("यामुनः", None);
    let b1 = [BookletSpec {
        page_size: "a4".to_string(),
        sig_pages: None,
        split_locus: Some(vec!["+०२ उत्तर-पक्षः ①".to_string()]),
        dup: false,
    }];
    ebook::make_all(
        Path::new("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/yAmunaH/Agama-prAmANyam/sarva-prastutiH"),
        &out_base.join("yAmunaH/Agama-prAmANyam"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&m1),
        2,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        None,
        None,
        &[],
        &b1,
        false,
        None,
        true,
    )?;

    let m2 = meta_author_title("विश्वासः", None);
    let a4 = [BookletSpec::parse("a4")];
    ebook::make_all(
        Path::new("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/uttamUru-vIrarAghavaH/vaikhAnasa-vijayaH"),
        &out_base.join("uttamUru-vIrarAghavaH/vaikhAnasa-vijayaH"),
        None,
        Some(Path::new(CSS_PATH)),
        Some(&m2),
        1,
        3,
        overwrite,
        Some(Path::new(APPENDIX_DG)),
        None,
        Some(""),
        None,
        &[],
        &a4,
        false,
        None,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependent_svaras_preserve_gloss_and_arrows() {
        let inp = "आ᳓त्वा +++(राष्ट्रे)+++ अ᳓भूः→भूयाः ।\nplain line\n";
        let out = add_dependent_svaras_linewise(inp);
        assert!(out.contains("+++(राष्ट्रे)+++"));
        assert!(out.contains("→"));
        assert!(out.ends_with("plain line\n"));
    }

    #[test]
    fn filter_ekagnikandam_keeps_arrow_lines_and_breaks() {
        let md = "<details open><summary>वि॰प्र॰ - ०१</summary>\n\nअ᳓ग्निम्\n</details>\n\n\
                  <details><summary>पद-पाठः (यान्त्रिकः)</summary>\n\n- क\n- ख → **ख᳓**\n</details>\n\n\
                  <details><summary>पद-पाठः</summary>\n\n- अ\n</details>\n";
        let out = filter_ek_agnikandam(md);
        assert!(out.contains("---\n\n<details open><summary>वि॰प्र॰ - ०१</summary>"));
        assert!(out.contains("ख → **ख᳓**"));
        assert!(!out.contains("- क\n"));
        assert!(!out.contains("<summary>पद-पाठः</summary>"));
    }
}
