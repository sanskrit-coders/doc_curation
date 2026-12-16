use curation_utils::scraping::BrowserSession;
use md_curation::file::MdFile;
use scraper::{Html, Selector};
use std::fs;
use std::path::Path;

pub fn generic_selenium_dumper(
    browser: &BrowserSession,
    title: &str,
    url: &str,
    outfile_path: &Path,
    get_collapsible_content: bool,
    dry_run: bool,
) -> Result<(), String> {
    if outfile_path.exists() {
        return Ok(());
    }
    browser.get(url).map_err(|e| e.to_string())?;
    let html = browser.page_source().map_err(|e| e.to_string())?;
    let doc = Html::parse_document(&html);
    let text = if get_collapsible_content {
        let sel = Selector::parse(".mw-collapsible-content").unwrap();
        doc.select(&sel)
            .next()
            .map(|e| e.text().collect::<Vec<_>>().join(""))
            .unwrap_or_default()
    } else {
        let poem_sel = Selector::parse("div.poem").unwrap();
        if let Some(poem) = doc.select(&poem_sel).next() {
            poem.text().collect::<Vec<_>>().join("")
        } else {
            let p_sel = Selector::parse(".mw-parser-output p").unwrap();
            doc.select(&p_sel)
                .map(|p| p.text().collect::<Vec<_>>().join(""))
                .collect::<Vec<_>>()
                .join("\n\n")
        }
    };
    if let Some(p) = outfile_path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::write(outfile_path, text.replace('\n', "  \n")).map_err(|e| e.to_string())?;
    let mut mf = MdFile::new(outfile_path.to_string_lossy().into_owned(), None);
    mf.set_title(title, true, dry_run)
        .map_err(|e| e.to_string())
}
