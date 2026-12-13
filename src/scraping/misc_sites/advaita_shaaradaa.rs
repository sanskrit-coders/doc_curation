//! Pure helpers for `doc_curation.scraping.misc_sites.advaita_shaaradaa`.
//! Network/browser/page-walk logic stays in Python.

use fancy_regex::Regex;

fn replace_br_with_sep(html: &str, sep: &str) -> String {
    Regex::new(r"(?is)<br\s*/?>").unwrap().replace_all(html, sep).to_string()
}

fn strip_tags(html: &str) -> String {
    Regex::new(r"(?is)<[^>]+>").unwrap().replace_all(html, "").to_string()
}

/// Decode common HTML entities (mirrors BeautifulSoup text extraction):
/// named (&nbsp; &amp; &lt; &gt; &quot; &apos;), decimal and hex numeric refs.
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let decoded: Option<(String, usize)> = if let Some(stripped) = tail.strip_prefix("&nbsp;") {
            Some(("\u{00a0}".to_string(), tail.len() - stripped.len()))
        } else if let Some(stripped) = tail.strip_prefix("&amp;") {
            Some(("&".to_string(), tail.len() - stripped.len()))
        } else if let Some(stripped) = tail.strip_prefix("&lt;") {
            Some(("<".to_string(), tail.len() - stripped.len()))
        } else if let Some(stripped) = tail.strip_prefix("&gt;") {
            Some((">".to_string(), tail.len() - stripped.len()))
        } else if let Some(stripped) = tail.strip_prefix("&quot;") {
            Some(("\"".to_string(), tail.len() - stripped.len()))
        } else if let Some(stripped) = tail.strip_prefix("&apos;") {
            Some(("'".to_string(), tail.len() - stripped.len()))
        } else if tail.starts_with("&#") {
            let semi = tail.find(';');
            semi.and_then(|semi| {
                let num_str = &tail[2..semi];
                let cp = if let Some(hex) = num_str.strip_prefix('x').or_else(|| num_str.strip_prefix('X')) {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    num_str.parse::<u32>().ok()
                };
                cp.and_then(char::from_u32).map(|c| (c.to_string(), semi + 1))
            })
        } else {
            None
        };
        match decoded {
            Some((txt, consumed)) => {
                out.push_str(&txt);
                rest = &tail[consumed..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for ch in s.chars() {
        if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r' {
            if !prev_space { out.push(' '); prev_space = true; }
        } else {
            out.push(ch); prev_space = false;
        }
    }
    out.trim().to_string()
}

pub fn html_to_text(html: &str, line_separator: &str) -> String {
    let s = replace_br_with_sep(html, line_separator);
    let mut text = decode_entities(&strip_tags(&s));
    text = text.replace('\u{00ad}', "").replace('\u{00a0}', " ");
    // trim trailing spaces on lines
    let re_trail = Regex::new(r"[ \t]+\n").unwrap();
    text = re_trail.replace_all(&text, "\n").to_string();
    let re_nl = Regex::new(r"\n{3,}").unwrap();
    text = re_nl.replace_all(&text, "\n\n").to_string();
    text.trim().to_string()
}

pub fn first_sentence(text: &str, max_length: usize) -> String {
    let mut t = text.split('\n').next().unwrap_or("").trim().to_string();
    // match up to first danda/double danda
    if let Ok(re) = Regex::new(r"^.*?[।॥]") {
        if let Ok(Some(m)) = re.find(&t) {
            t = m.as_str().trim().to_string();
        }
    }
    if t.chars().count() > max_length {
        let truncated: String = t.chars().take(max_length).collect();
        t = truncated.trim_end().to_string() + "...";
    }
    t
}

pub fn clean_split_html(html: &str, line_sep: &str) -> String {
    // Replace span.pratika-head / span.pratika with **text**
    let mut s = html.to_string();
    // handle spans that may have attributes in any order; match class containing pratika or pratika-head
    let re_span = Regex::new(r#"(?is)<span\b([^>]*)>(.*?)</span>"#).unwrap();
    s = re_span.replace_all(&s, |caps: &fancy_regex::Captures| {
        let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let is_pratika = Regex::new(r#"(?i)class\s*=\s*["'][^"']*\bpratika(?:-head)?\b[^"']*["']"#).unwrap().is_match(attrs).unwrap_or(false);
        if is_pratika {
            let txt = decode_entities(&strip_tags(inner)).replace('\u{00ad}', "").replace('\u{00a0}', " ");
            let txt = collapse_ws(&txt);
            if txt.is_empty() { String::new() } else { format!("**{}**", txt) }
        } else {
            caps.get(0).unwrap().as_str().to_string()
        }
    }).to_string();

    let raw = Regex::new(r"(?is)<br\s*/?>").unwrap().replace_all(&s, "\n").to_string();
    let mut text = decode_entities(&strip_tags(&raw));
    text = text.replace('\u{00ad}', "").replace('\u{00a0}', " ");
    let mut lines: Vec<String> = Vec::new();
    for ln in text.split('\n') {
        let ln = Regex::new(r"[ \t]+").unwrap().replace_all(ln, " ").trim().to_string();
        if !ln.is_empty() { lines.push(ln); }
    }
    lines.join(line_sep).trim().to_string()
}

pub fn format_vyakhya_items(items: &serde_json::Value) -> String {
    let Some(arr) = items.as_array() else { return String::new(); };
    let mut parts: Vec<String> = Vec::new();
    for it in arr {
        let lemma = it.get("lemma").and_then(|v| v.as_str()).unwrap_or("").replace('\u{00ad}', "").trim().to_string();
        let html = it.get("html").and_then(|v| v.as_str()).unwrap_or("");
        let body = clean_split_html(html, "  \n");
        if body.is_empty() { continue; }
        let starts = body.starts_with(&format!("**{}", lemma));
        let contains = body.contains(&format!("**{}**", lemma));
        if !lemma.is_empty() && lemma.chars().count() <= 120 && !lemma.contains('\n') && !starts && !contains {
            parts.push(format!("**{}**  \n{}", lemma, body));
        } else {
            parts.push(body);
        }
    }
    parts.join("\n\n")
}

pub fn render_multitika_cluster(mula_text: &str, tika_blocks: &[(String, String)]) -> String {
    let vp = format!("<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{}\n</details>", mula_text);
    let mut inner: Vec<String> = Vec::new();
    inner.push(format!("<details><summary>मूलम्</summary>\n\n{}\n</details>", mula_text));
    for (title, body) in tika_blocks {
        if !body.trim().is_empty() {
            inner.push(format!("<details><summary>{}</summary>\n\n{}\n</details>", title, body.trim()));
        }
    }
    let st = format!("<details><summary>सर्वाष् टीकाः</summary>\n\n{}\n</details>", inner.join("\n\n"));
    format!("{}\n\n{}", vp, st)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_clean_split_html() {
        let html = "अथ <span class=\"pratika\">युष्म\u{00ad}दस्मद्</span> इति ।<br/>द्वितीयं वाक्यम्&nbsp;।";
        let out = clean_split_html(html, "  \n");
        assert!(!out.contains('\u{00ad}'));
        assert!(!out.contains('\u{00a0}'));
        assert_eq!(out, "अथ **युष्मदस्मद्** इति ।  \nद्वितीयं वाक्यम् ।");
    }

    #[test]
    fn test_format_vyakhya_items() {
        let items = json!([
            {"lemma": "अथातः", "html": "व्याख्यानम्<br/>अग्रिमम्"},
            {"lemma": "इति", "html": "<span class=\"pratika\">इति</span> समाप्तिः"}
        ]);
        let out = format_vyakhya_items(&items);
        assert!(out.contains("**अथातः**  \nव्याख्यानम्  \nअग्रिमम्"));
        assert!(out.contains("**इति** समाप्तिः"));
        assert_eq!(out.matches("**इति**").count(), 1);
    }
}
