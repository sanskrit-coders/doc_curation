//! Port of pure text post-processing from `doc_curation.ebook.pandoc_helper`.
//! `pypandoc`/subprocess calls stay in the Python shell.

use fancy_regex::Regex as FRegex;
use std::sync::OnceLock;

fn multi_newline_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\n\n+").unwrap())
}
fn soft_wrap_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"([^\s|])\n([^\-\s|>])").unwrap())
}
fn inline_comment_re() -> &'static FRegex {
  static RE: OnceLock<FRegex> = OnceLock::new();
  RE.get_or_init(|| FRegex::new(r"\+\+\+(\(.+?\))\+\+\+").unwrap())
}

/// Clean pandoc markdown output (post-processing done after `pypandoc.convert_text`).
pub fn clean_pandoc_md(content: &str) -> String {
  let mut c = content.to_string();
  c = multi_newline_re().replace_all(&c, "\n\n").into_owned();
  // Careful to exclude |-ending-lines in tables.
  c = soft_wrap_re().replace_all(&c, "$1 $2").into_owned();
  c
}

/// Convert `+++((...))+++` markers to inline comment spans (EPUB path).
pub fn inline_comments_to_span(content: &str) -> String {
  inline_comment_re().replace_all(content, r#"<span class="inline_comment">$1</span>"#).into_owned()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_clean_pandoc_md_collapses_newlines() {
    assert_eq!(clean_pandoc_md("a\n\n\n\nb"), "a\n\nb");
  }

  #[test]
  fn test_clean_pandoc_md_joins_soft_wraps() {
    assert_eq!(clean_pandoc_md("hello\nworld"), "hello world");
    // keep table-ish lines
    assert_eq!(clean_pandoc_md("a|\n|b"), "a|\n|b");
  }

  #[test]
  fn test_inline_comments_to_span() {
    let out = inline_comments_to_span("x +++((hi))+++ y");
    // Matches Python: group 1 is ((hi)) including the parens.
    assert_eq!(out, "x <span class=\"inline_comment\">((hi))</span> y");
  }
}
