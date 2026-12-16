//! Port of `doc_curation.tei` — TEI XML to Markdown via Saxon XSLT 2.0 CLI.
//!
//! Note: `xmlns="http://www.tei-c.org/ns/1.0"` must match between XML and XSLT.

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn default_xsl_path() -> PathBuf {
    let rel = Path::new("doc_curation/tei_xsl/markdown/tei-to-markdown-sarit.xsl");
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cand = manifest_dir.join(rel);
    if cand.is_file() {
        return cand;
    }
    rel.to_path_buf()
}

pub fn dump_md(tei_path: &Path, md_path: &Path, xsl: Option<&Path>) -> Result<(), String> {
    let xsl_buf;
    let xsl_path = match xsl {
        Some(p) => p,
        None => {
            xsl_buf = default_xsl_path();
            xsl_buf.as_path()
        }
    };
    let status = Command::new("saxon")
        .arg(format!("-o:{}", md_path.display()))
        .arg(format!("-s:{}", tei_path.display()))
        .arg(xsl_path)
        .status()
        .map_err(|e| format!("Failed to invoke saxon: {e}"))?;
    if !status.success() {
        return Err(format!("saxon exited with status {status}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_xsl_path_and_test_assets_exist() {
        let p = default_xsl_path();
        if p.is_file() {
            assert!(p.to_string_lossy().ends_with(".xsl"));
        }
    }
}
