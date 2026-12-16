use crate::scraping::html_scraper::souper;
use regex::Regex;
use scraper::Html;
use std::path::Path;

pub fn dump_item(
    item_url: &str,
    outfile_path: &Path,
    title_maker: &dyn Fn(&Html, &str) -> String,
) -> Result<Html, String> {
    let html_fixer = |raw: &str| -> String {
        let s = souper::tag_replacer_html(raw, "table", "div");
        souper::element_remover_html(&s, "div.view-filters")
    };
    let out_str = outfile_path.to_string_lossy().into_owned();
    let md_fixer = |md: &str| -> Option<String> {
        let mut s = md
            .replace("।।", " ॥ ")
            .replace(':', "ः")
            .replace("\n  \n", "\n\n");
        s = Regex::new(r"\n{3,13}")
            .unwrap()
            .replace_all(&s, "\n\n")
            .into_owned();
        s = sanscript::transliterate_named(&s, "iast", "devanagari").unwrap_or(s);
        if out_str.contains("rAmAyaNa") && !s.contains("राम") {
            return None;
        }
        Some(s)
    };
    souper::dump_text_from_element(
        item_url,
        outfile_path,
        "div.field-content",
        title_maker,
        "",
        Some(&html_fixer),
        None,
        Some(&md_fixer),
        false,
        false,
    )
}
