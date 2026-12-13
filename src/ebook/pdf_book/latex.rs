//! Port of pure text parts of `doc_curation.ebook.pdf_book.latex`.
//! `to_pdf` (xelatex subprocess + tempdir) stays in the Python shell.

use fancy_regex::Regex as FRegex;
use md_curation::content_processor::details::transformer as details_transformer;
use md_curation::content_processor::footnote::helper as footnote_helper;
use md_curation::content_processor::quote_helper;
use std::sync::OnceLock;

fn md_link_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\[([^\]]+)\]\(([^)]+)\)").unwrap())
}

fn re_h1() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?m)^# (.*)$").unwrap()) }
fn re_h2() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?m)^## (.*)$").unwrap()) }
fn re_h3() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?m)^### (.*)$").unwrap()) }
fn re_h4() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?m)^#### (.*)$").unwrap()) }
fn re_h5() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?m)^##### (.*)$").unwrap()) }
fn re_h6() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?m)^###### (.*)$").unwrap()) }
fn re_inline_comment() -> &'static FRegex { static R: OnceLock<FRegex> = OnceLock::new(); R.get_or_init(|| FRegex::new(r"(?s)\+\+\+(\(.+?\))\+\+\+").unwrap()) }

/// Escape LaTeX special characters in text.
pub fn escape_latex(text: &str) -> String {
  // Order matters (backslash first), mirroring the Python dict insertion order.
  let mut out = String::with_capacity(text.len());
  for ch in text.chars() {
    match ch {
      '\\' => out.push_str(r"\textbackslash{}"),
      '{' => out.push_str(r"\{"),
      '}' => out.push_str(r"\}"),
      '$' => out.push_str(r"\$"),
      '%' => out.push_str(r"\%"),
      '&' => out.push_str(r"\&"),
      '_' => out.push_str(r"\_"),
      '^' => out.push_str(r"\^{}"),
      '~' => out.push_str(r"\textasciitilde{}"),
      _ => out.push(ch),
    }
  }
  out
}

/// Convert Markdown links `[text](url)` into LaTeX `\href{url}{text}`.
pub fn md_links_to_latex(content: &str) -> String {
  // Manual replacement to apply per-match escaping.
  let mut out = String::with_capacity(content.len());
  let mut last = 0usize;
  for m in md_link_re().find_iter(content) {
    let m = match m { Ok(m) => m, Err(_) => continue };
    out.push_str(&content[last..m.start()]);
    let caps = md_link_re().captures(&content[m.start()..m.end()]).ok().flatten();
    if let Some(caps) = caps {
      let text = caps.get(1).map(|x| x.as_str()).unwrap_or("");
      let url = caps.get(2).map(|x| x.as_str()).unwrap_or("");
      let text = text.replace('&', r"\&").replace('%', r"\%");
      out.push_str(&format!(r"\href{{{}}}{{{}}}", url, text));
    } else {
      out.push_str(m.as_str());
    }
    last = m.end();
  }
  out.push_str(&content[last..]);
  out
}

/// Convert Markdown headings to LaTeX sectioning commands.
pub fn headings_to_sections(content: &str) -> String {
  // Python does: h1 (adds \n), h2, h3, h4, h5, h6, h6 again, then '#' -> '\#'
  let mut c = content.to_string();
  c = re_h1().replace_all(&c, "\\part{$1}\n").to_string();
  c = re_h2().replace_all(&c, r"\part{$1}").to_string();
  c = re_h3().replace_all(&c, r"\chapter{$1}").to_string();
  c = re_h4().replace_all(&c, r"\section{$1}").to_string();
  c = re_h5().replace_all(&c, r"\subsection{$1}").to_string();
  c = re_h6().replace_all(&c, r"\subsubsection{$1}").to_string();
  c = re_h6().replace_all(&c, r"\subsubsection{$1}").to_string();
  c = c.replace('#', r"\#");
  c
}

/// Convert custom Markdown into LaTeX body (pure text transform).
///
/// Uses `md_curation` Rust crate for quote/details/footnote transforms.
pub fn from_md(content: &str, _appendix: Option<&str>) -> Result<String, String> {
  let mut c = escape_latex(content);
  c = re_inline_comment().replace_all(&c, r"\inlinecomment{$1}").to_string();
  c = headings_to_sections(&c);
  c = quote_helper::convert_markdown_to_latex_leftbar(&c);
  c = details_transformer::details_to_latex(&c).map_err(|e| e.to_string())?;
  c = footnote_helper::to_latex_footnotes(&c).map_err(|e| e.to_string())?;
  c = md_links_to_latex(&c);
  Ok(c)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_escape_latex_basic() {
    assert_eq!(escape_latex("a_b%$"), r"a\_b\%\$");
    assert_eq!(escape_latex("#"), "#");
    assert_eq!(escape_latex("\\"), r"\textbackslash{}");
  }

  #[test]
  fn test_md_links_to_latex() {
    let out = md_links_to_latex("see [x](http://e.com/a_b)");
    assert_eq!(out, r"see \href{http://e.com/a_b}{x}");
  }

  #[test]
  fn test_headings_to_sections() {
    let out = headings_to_sections("# A\n## B\n### C\n");
    assert!(out.contains(r"\part{A}"));
    assert!(out.contains(r"\part{B}"));
    assert!(out.contains(r"\chapter{C}"));
    assert!(!out.contains("# A"));
  }

  #[test]
  fn test_from_md_inline_comment() {
    let out = from_md("+++((note))+++", None).unwrap();
    // Matches Python: group 1 captures ((note)) including parens.
    assert!(out.contains(r"\inlinecomment{((note))}"));
  }
}
