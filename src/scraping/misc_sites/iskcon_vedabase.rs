use crate::sanskrit::fixer::fix_anunaasikaadi;
use crate::scraping::html_scraper::souper;
use md_curation::content_processor::{remove_links, transliterate};
use md_curation::file::{FrontmatterType, MdFile};
use md_curation::library::{arrangement, metadata_helper};
use scraper::{Html, Selector};
use std::path::Path;
use walkdir::WalkDir;

pub fn next_url_getter(doc: &Html, _cur: &str) -> Option<String> {
    let sel = Selector::parse("a > svg.ml-2").unwrap();
    let svg = doc.select(&sel).next()?;
    let parent = scraper::ElementRef::wrap(svg.parent()?)?;
    let href = parent.value().attr("href")?;
    let next = format!("https://vedabase.io{href}");
    if next.contains("/advanced-view") {
        Some(next)
    } else {
        Some(format!("{next}/advanced-view"))
    }
}

pub fn dump_all(url: &str, dest_dir: &Path, source_script: &str) -> Result<(), String> {
    let md_fixer = |c: &str| -> Option<String> {
        if source_script == "bengali" {
            let mut out = transliterate(c, "bengali", "devanagari").unwrap_or_else(|_| c.to_string());
            out = fix_anunaasikaadi(&out, 2);
            out = remove_links(&out);
            Some(out)
        } else {
            Some(c.to_string())
        }
    };
    let title_maker = |doc: &Html, pfx: &str| -> String {
        let t = souper::title_from_element(doc, Some("h1"), pfx);
        format!("{pfx} {t}").trim().to_string()
    };
    let dumper = |u: &str, outfile: &Path, pfx: &str, dry_run: bool| -> Result<Html, String> {
        souper::dump_text_from_element(
            u,
            outfile,
            "main",
            &title_maker,
            pfx,
            None,
            None,
            Some(&md_fixer),
            false,
            dry_run,
        )
    };
    souper::dump_series(url, dest_dir, &dumper, &next_url_getter, None, 1, false)?;
    for entry in WalkDir::new(dest_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && e.file_name().to_string_lossy().ends_with(".md"))
    {
        let mut mf = MdFile::new(entry.path().to_string_lossy().into_owned(), None);
        let _ = metadata_helper::set_title_from_filename(&mut mf, Some("devanagari"), false, false, None);
    }
    if let Some(p) = dest_dir.parent() {
        let _ = arrangement::fix_index_files(
            &p.to_string_lossy(),
            FrontmatterType::Toml,
            None,
            false,
            false,
        );
    }
    Ok(())
}
