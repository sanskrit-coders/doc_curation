pub mod para_translation;
pub mod serial;

use scraper::{Html, Selector};

pub fn footnote_extractor(doc: &Html) -> String {
    let sel = Selector::parse("section.footnotes div.f").unwrap();
    let nr_sel = Selector::parse("p.nr").unwrap();
    let div_sel = Selector::parse("div").unwrap();
    let mut out = String::new();
    for tag in doc.select(&sel) {
        let fn_id = tag
            .select(&nr_sel)
            .next()
            .map(|n| n.text().collect::<Vec<_>>().join("").replace('[', "[^"))
            .unwrap_or_default();
        let def = tag
            .select(&div_sel)
            .next()
            .map(|d| d.text().collect::<Vec<_>>().join("").trim().to_string())
            .unwrap_or_default();
        out.push_str(&format!("\n\n{fn_id} {def}"));
    }
    out.replace('—', " - ")
}
