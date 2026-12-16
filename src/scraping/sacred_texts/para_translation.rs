use super::get_text_from_node;
use regex::Regex;
use scraper::{Html, Selector};

pub fn get_main_content(main_html: &str, para_title_to_heading: bool) -> String {
    let frag = Html::parse_fragment(main_html);
    let sel = Selector::parse("p, h1, h2, h3, h4, h5, h6").unwrap();
    let num_re = Regex::new(r"^(\d[^ \[\.]*)").unwrap();
    let mut out = String::new();
    for el in frag.select(&sel) {
        let name = el.value().name().to_lowercase();
        let body = get_text_from_node(el.into());
        if name == "p" {
            if para_title_to_heading {
                let raw_t: String = el.text().collect();
                if let Some(cap) = num_re.captures(raw_t.trim()) {
                    let pt = cap[1].trim();
                    let hdr = if let Ok(n) = pt.parse::<usize>() {
                        format!("{n:02}")
                    } else {
                        pt.to_string()
                    };
                    out.push_str(&format!("## {hdr}\n{body}"));
                } else {
                    out.push_str(&body);
                }
            } else {
                out.push_str(&body);
            }
        } else if let Some(lvl) = name.strip_prefix('h').and_then(|d| d.parse::<usize>().ok()) {
            out.push_str(&format!("{} {body}", "#".repeat(lvl)));
        }
        out.push_str("\n\n");
    }
    out
}
