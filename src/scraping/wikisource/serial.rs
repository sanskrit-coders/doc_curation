use crate::scraping::html_scraper::souper;
use md_curation::file::FrontmatterType;
use md_curation::library::{arrangement, metadata_helper};
use regex::Regex;
use scraper::Html;
use std::path::Path;

pub fn html_fixer(html: &str) -> String {
    let mut s = souper::tag_replacer_html(html, "big", "h2");
    s = souper::tag_replacer_html(&s, "table", "div");
    s = souper::tag_replacer_html(&s, "tbody", "div");
    let bold_span = Regex::new(r#"(?is)<span\b[^>]*style="[^"]*font-weight:bold;[^"]*"[^>]*>(.*?)</span>"#).unwrap();
    s = bold_span.replace_all(&s, "<b>$1</b>").into_owned();
    souper::element_remover_html(&s, ".noprint")
}

pub fn dump_text(
    start_url: &str,
    out_path: &Path,
    text_css_selector: &str,
    next_url_css: &str,
    transliteration_source: Option<&str>,
    dry_run: bool,
) -> Result<(), String> {
    let next_url_getter = |doc: &Html, cur_url: &str| {
        souper::anchor_url_from_soup_css(doc, next_url_css, cur_url, None)
    };
    let title_maker = |doc: &Html, prefix: &str| -> String {
        let t = souper::title_from_element(doc, Some("h1"), prefix);
        Regex::new(r" .+/").unwrap().replace_all(&t, " ").trim().to_string()
    };
    let dumper = |url: &str, outfile: &Path, prefix: &str, dr: bool| -> Result<Html, String> {
        souper::dump_text_from_element(
            url,
            outfile,
            text_css_selector,
            &title_maker,
            prefix,
            Some(&html_fixer),
            None,
            None,
            false,
            dr,
        )
    };
    souper::dump_series(start_url, out_path, &dumper, &next_url_getter, None, 1, dry_run)?;
    arrangement::fix_index_files(
        &out_path.to_string_lossy(),
        FrontmatterType::Toml,
        transliteration_source,
        true,
        dry_run,
    )
    .map_err(|e| e.to_string())?;
    for entry in walkdir::WalkDir::new(out_path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && e.file_name().to_string_lossy().ends_with(".md"))
    {
        let mut mf = md_curation::file::MdFile::new(entry.path().to_string_lossy().into_owned(), None);
        let _ = metadata_helper::set_filename_from_title(
            &mut mf,
            transliteration_source,
            false,
            80,
            dry_run,
            true,
            "",
            false,
        );
    }
    Ok(())
}
