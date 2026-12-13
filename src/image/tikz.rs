//! Port of pure parts of `doc_curation.image.tikz`.
//! Subprocess execution (pdflatex/pdf2svg), filesystem memoization and chdir stay in Python glue.

/// Exact template as in the original Python module (preserved faithfully).
pub const LATEX_DOC_TEMPLATE: &str = "\n\\documentclass[border=2bp]{standalone}\n\\usepackage{tikz}\n\\\\begin{document}\n\\\\begingroup\n\\\\tikzset{every picture/.style={scale=1}}\n%(content)s\n\\endgroup\n\\end{document}\n";

/// Render the LaTeX document wrapper for a TikZ snippet.
pub fn tikz2tex(tikz: &str) -> String {
  LATEX_DOC_TEMPLATE.replace("%(content)s", tikz)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_tikz2tex_embeds_content() {
    let out = tikz2tex("\\draw (0,0) -- (1,1);");
    assert!(out.contains("\\draw (0,0) -- (1,1);"));
    assert!(out.contains("\\begin{document}"));
    assert!(out.contains("\\end{document}"));
    assert!(out.starts_with('\n'));
  }

  #[test]
  fn test_template_preserved() {
    // Preserve the odd double-backslash lines from the original template.
    assert!(LATEX_DOC_TEMPLATE.contains("\n\\\\begin{document}\n"));
    assert!(LATEX_DOC_TEMPLATE.contains("\n\\usepackage{tikz}\n"));
  }
}
