use crate::scraping::html_scraper::souper;
use fancy_regex::Regex as FRegex;
use md_curation::content_processor::details::common::remove_details;
use md_curation::content_processor::details::model::Detail;
use md_curation::file::{MdFile, Metadata};
use md_curation::library::metadata_helper;
use md_curation::utils::text_utils::edit_distance_match;
use regex::Regex;
use scraper::{Html, Selector};
use std::path::Path;
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForceMode(pub u8);

impl ForceMode {
    pub const NONE: Self = Self(0);
    pub const MANTRA: Self = Self(1);
    pub const PADA: Self = Self(2);
    pub const COMMENT_ONLY: Self = Self(4);
    pub const COMMENT: Self = Self(2 | 4);
    pub const MANTRA_COMMENT: Self = Self(1 | 2 | 4);
    pub fn has(self, flag: Self) -> bool {
        (self.0 & flag.0) != 0
    }
}

pub fn fix_jaatya_svarita(text: &str) -> String {
    let r1 = Regex::new(r"([यव][\u{093E}-\u{094C}\u{0901}-\u{0903}]*)\u{F11E}").unwrap();
    let mut s = r1.replace_all(text, "${1}\u{1CE1}").into_owned();
    let r2 = Regex::new(r"\u{1CE1}([ःं])").unwrap();
    s = r2.replace_all(&s, "${1}\u{1CE1}").into_owned();
    s.replace("[\u{1CE1}\u{F11E}]ऽ", "ऽ")
}

pub fn check_mantra_match(
    doc: &Html,
    dest_path: &Path,
    strip_svaras: bool,
) -> Result<(bool, String, String, f64), String> {
    let m_sel = Selector::parse("div.block-mantra").unwrap();
    let ms_sel = Selector::parse("div.block-mantra-swara").unwrap();
    let mut mantra = doc
        .select(&m_sel)
        .next()
        .map(|e| e.text().collect::<Vec<_>>().join("").trim().to_string())
        .unwrap_or_default();
    let mantra_svara = if let Some(ms) = doc.select(&ms_sel).next() {
        let frag_html = Regex::new(r"(?is)<small\b[^>]*>.*?</small>")
            .unwrap()
            .replace_all(&ms.html(), "")
            .into_owned();
        Html::parse_fragment(&frag_html)
            .root_element()
            .text()
            .collect::<Vec<_>>()
            .join("")
            .trim()
            .to_string()
    } else {
        mantra.clone()
    };
    let dest_str = dest_path.to_string_lossy();
    if dest_str.contains("atharva") {
        mantra = fix_jaatya_svarita(&mantra);
    } else {
        mantra = mantra.replace('\u{F11E}', "ऽ");
    }
    mantra = mantra
        .replace('\u{F185}', "३॒॑")
        .replace("\u{F184}\u{F1A2}", "१॒॑");
    mantra = Regex::new(r"([३१]?)\u{F1A2}\u{F030}([३१]?)")
        .unwrap()
        .replace_all(&mantra, "$1$2॒॑")
        .into_owned();

    let mula_path = Path::new(&dest_str.replace("sarvASh_TIkAH", "mUlam")).to_path_buf();
    let mut mf = MdFile::new(mula_path.to_string_lossy().into_owned(), None);
    if !mula_path.exists() {
        mf.dump_to_file(&Metadata::new(), &mantra_svara, false, false)
            .map_err(|e| e.to_string())?;
        let _ = metadata_helper::set_title_from_filename(&mut mf, None, true, false, None);
        let _ = metadata_helper::add_init_words_to_title(&mut mf, 2, None, "devanagari", false, false);
        return Ok((false, mantra_svara, mantra, 0.0));
    }
    let (_, content) = mf.read().map_err(|e| e.to_string())?;
    let clean = remove_details(&content, None, false, false, false).map_err(|e| e.to_string())?;
    let (has_match, dist) = edit_distance_match(&clean, &mantra_svara, 0.2, strip_svaras);
    Ok((has_match, mantra_svara, mantra, dist))
}

pub fn update_muula(dest_path: &Path, mantra: &str, mantra_svara: &str, visvara_only: bool) -> Result<(), String> {
    let mula_path = dest_path.to_string_lossy().replace("sarvASh_TIkAH", "mUlam");
    let mut mf = MdFile::new(mula_path, None);
    let (_, mut content) = mf.read().map_err(|e| e.to_string())?;
    if !content.contains("मूलम् (VC)") {
        if !visvara_only {
            let det = Detail::new(Some("मूलम् (VC)".to_string()), mantra_svara.to_string());
            content = format!("{content}\n\n{}", det.to_md_html(None).map_err(|e| e.to_string())?);
        }
        if mantra_svara != mantra {
            let det = Detail::new(Some("विस्वर-मूलम् (VC)".to_string()), mantra.to_string());
            content = format!("{content}\n\n{}", det.to_md_html(None).map_err(|e| e.to_string())?);
        }
        mf.replace_content_metadata(Some(&content), None, false, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn comments_from_div(div: scraper::ElementRef<'_>, titles: &mut Vec<String>) -> Vec<Detail> {
    let mut out = Vec::new();
    let hl_sel = Selector::parse("div.headline").unwrap();
    let Some(tdiv) = div.select(&hl_sel).next() else {
        return out;
    };
    let mut title = Regex::new(r"\s+")
        .unwrap()
        .replace_all(tdiv.text().collect::<Vec<_>>().join("").trim(), " ")
        .into_owned();
    if title == "स्वामी दयानन्द सरस्वती" {
        if titles.iter().any(|t| t == "स्वामी दयानन्द सरस्वती") {
            title = "दयानन्द-सरस्वती (सं)".to_string();
        } else {
            title = "दयानन्द-सरस्वती (हि)".to_string();
        }
    } else if title.contains("माता सविता जोशी (यह अनुवाद स्वामी दयानन्द सरस्वती जी के आधार पर किया गया है।)") {
        title = "सविता जोशी ← दयानन्द-सरस्वती (म)".to_string();
    }
    titles.push(title.clone());

    let b_sel = Selector::parse("div.mantra-bhashya").unwrap();
    for _ in div.select(&b_sel) {
        for (css, app) in [
            ("div.anavay", "अन्वयः"),
            ("div.mb_subject", "विषयः"),
            ("div.padarth", "पदार्थः"),
            ("div.bhavarth", "भावार्थः"),
            ("div.footnote", "पादटिप्पनी"),
        ] {
            if let Ok(sel) = Selector::parse(css) {
                if let Some(tag) = div.select(&sel).next() {
                    let txt = tag.text().collect::<Vec<_>>().join("");
                    out.push(Detail::new(Some(format!("{title} - {app}")), txt));
                }
            }
        }
    }
    out
}

pub fn dump_mantra_details(
    dest_path: &Path,
    url: &str,
    comment_detection_str: &str,
    mode: ForceMode,
) -> Result<String, String> {
    let html = souper::get_html(url)?;
    let doc = Html::parse_document(&html);
    let next_sel = Selector::parse("li.next a").unwrap();
    let base = Url::parse("https://xn--j2b3a4c.com/").unwrap();
    let next_url = doc
        .select(&next_sel)
        .next()
        .and_then(|a| a.value().attr("href"))
        .and_then(|h| base.join(h).ok())
        .map(|u| u.to_string())
        .unwrap_or_else(|| url.to_string());
    if dest_path.to_string_lossy().contains("SKIP") {
        return Ok(next_url);
    }
    let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    let content = if dest_path.exists() {
        mf.read().map(|(_, c)| c).unwrap_or_default()
    } else {
        String::new()
    };
    let (has_match, mantra_svara, mantra, distance) = check_mantra_match(&doc, dest_path, false)?;
    if (has_match || mode.has(ForceMode::MANTRA)) && distance != 0.0 {
        update_muula(dest_path, &mantra, &mantra_svara, false)?;
    }
    if !content.contains("विस्वर-मूलम् (VC)") {
        update_muula(dest_path, &mantra, &mantra_svara, true)?;
    }
    if !mode.has(ForceMode::COMMENT) && !has_match {
        return Ok(next_url);
    }
    if content.contains(comment_detection_str) {
        return Ok(next_url);
    }
    let mut comment_details = Vec::new();
    if mode.has(ForceMode::PADA) {
        let psel = Selector::parse("div.block-pad p").unwrap();
        if let Some(pel) = doc.select(&psel).next() {
            let raw = pel.text().collect::<Vec<_>>().join("");
            let pada = FRegex::new(r" *[।॥] *")
                .unwrap()
                .replace_all(&raw, "। ")
                .replace(':', "ः");
            comment_details.push(Detail::new(Some("पदपाठः".to_string()), fix_jaatya_svarita(&pada)));
        }
    }
    let asel = Selector::parse("div.mantra-bhag>.alert a").unwrap();
    let annots: Vec<String> = doc
        .select(&asel)
        .map(|a| a.text().collect::<Vec<_>>().join("").trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    comment_details.push(Detail::new(
        Some("अधिमन्त्रम् (VC)".to_string()),
        format!("- {}", annots.join("\n- ")),
    ));

    let mut titles = Vec::new();
    for css in ["div.bhashya_show", "div.bhashya_hide"] {
        if let Ok(sel) = Selector::parse(css) {
            for d in doc.select(&sel) {
                comment_details.extend(comments_from_div(d, &mut titles));
            }
        }
    }
    let new_content = comment_details
        .into_iter()
        .filter_map(|d| d.to_md_html(None).ok())
        .collect::<Vec<_>>()
        .join("\n\n");
    if !dest_path.exists() {
        mf.dump_to_file(&Metadata::new(), &new_content, false, false)
            .map_err(|e| e.to_string())?;
    } else {
        mf.replace_content_metadata(Some(&format!("{content}\n\n{new_content}")), None, false, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(next_url)
}
