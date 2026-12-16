use super::footnote_extractor;
use crate::scraping::html_scraper::souper;
use fancy_regex::Regex as FRegex;
use md_curation::file::MdFile;
use md_curation::library::combination;
use regex::Regex;
use scraper::Html;
use std::path::Path;

pub fn dumper(url: &str, outfile_path: &Path, title_prefix: &str, dry_run: bool) -> Result<Html, String> {
    let title_maker = |doc: &Html, pfx: &str| souper::title_from_element(doc, Some("h1"), pfx);
    let html_fixer = |raw: &str| -> String {
        let mut s = souper::element_remover_html(raw, "section.footnotes");
        let sup_re = Regex::new(r#"(?is)<sup\b[^>]*class="[^"]*ftnt[^"]*"[^>]*>(.*?)</sup>"#).unwrap();
        s = sup_re
            .replace_all(&s, |c: &regex::Captures| c[1].replace('[', "[^"))
            .into_owned();
        let def_re = Regex::new(r#"(?is)<a\b[^>]*href="/definition[^"]*"[^>]*>(.*?)</a>"#).unwrap();
        def_re.replace_all(&s, "$1").into_owned()
    };
    let md_fixer = |content: &str| -> Option<String> {
        let mut c = content.replace("\\[", "[").replace("\\]", "]");
        c = c.replace(" > ", " ");
        c = FRegex::new(r"(?<!\n)>\n")
            .unwrap()
            .replace_all(&c, "\n>\n")
            .into_owned();
        Some(c)
    };
    souper::dump_text_from_element(
        url,
        outfile_path,
        "#scontent",
        &title_maker,
        title_prefix,
        Some(&html_fixer),
        Some(&footnote_extractor),
        Some(&md_fixer),
        true,
        dry_run,
    )
}

pub fn dump_series(
    start_url: &str,
    out_path: &Path,
    index: usize,
    end_url: Option<&str>,
    join: bool,
    dry_run: bool,
) -> Result<(), String> {
    let next_getter = |doc: &Html, _u: &str| {
        souper::anchor_url_from_soup_css(doc, "div.order-3 a", "https://www.wisdomlib.org/", None)
    };
    souper::dump_series(start_url, out_path, &dumper, &next_getter, end_url, index, dry_run)?;
    if join {
        let mut mf = MdFile::new(out_path.join("_index.md").to_string_lossy().into_owned(), None);
        combination::combine_files_in_dir(&mut mf, "{title}", dry_run)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
