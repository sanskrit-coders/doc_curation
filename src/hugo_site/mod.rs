//! Port of `doc_curation.hugo_site`.

pub mod appscript_client;
pub mod audit;
pub mod catalog_tsv;
pub mod indike_library;
pub mod janah_denomination;
pub mod janah_xetrasha;
pub mod ocr_ingest;
pub mod page_index;
pub mod repo_ops;
pub mod search_console;
pub mod tsv_store;
pub mod vv_pdf_library;

pub const VISHVASA_DIR: &str = "~/gitland/vishvAsa";
pub const SITE_BASE: &str = "https://vishvasa.github.io/";

pub fn expanduser(p: &str) -> String {
  if p == "~" {
    if let Ok(home) = std::env::var("HOME") { return home; }
  }
  if let Some(rest) = p.strip_prefix("~/") {
    if let Ok(home) = std::env::var("HOME") { return format!("{}/{}", home, rest); }
  }
  p.to_string()
}

pub fn md_to_site_path(md_path: &str, site_base: &str) -> String {
  let mut md_path = md_path.trim().to_string();
  if md_path.is_empty() { return String::new(); }
  if let Some(pos) = md_path.find("/content/") {
    let prefix = &md_path[..pos];
    let rest = &md_path[pos + "/content/".len()..];
    md_path = format!("{}/{}", prefix, rest);
  } else {
    md_path = md_path.trim_start_matches('/').to_string();
  }
  if md_path.ends_with("/_index.md") {
    md_path = format!("{}/", &md_path[..md_path.len() - "/_index.md".len()]);
  } else if md_path.ends_with("/index.md") {
    md_path = format!("{}/", &md_path[..md_path.len() - "/index.md".len()]);
  } else if md_path.ends_with(".md") {
    md_path = format!("{}/", &md_path[..md_path.len() - ".md".len()]);
  } else if !md_path.ends_with('/') {
    md_path.push('/');
  }
  format!("{}{}", site_base, md_path)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_md_to_site_path_regular_and_index_files() {
    assert_eq!(md_to_site_path("", SITE_BASE), "");
    assert_eq!(md_to_site_path("   ", SITE_BASE), "");
    assert_eq!(
      md_to_site_path(
        "AgamaH_vaiShNavaH/content/vaikhAnasaH/AgamaH/atri-saMhitA/samUrtArchanAdhikaraNam.md",
        SITE_BASE
      ),
      format!(
        "{}AgamaH_vaiShNavaH/vaikhAnasaH/AgamaH/atri-saMhitA/samUrtArchanAdhikaraNam/",
        SITE_BASE
      )
    );
    assert_eq!(
      md_to_site_path("vedAH/content/yajuH/goldman/_index.md", SITE_BASE),
      format!("{}vedAH/yajuH/goldman/", SITE_BASE)
    );
    assert_eq!(
      md_to_site_path("vedAH/content/yajuH/goldman/index.md", SITE_BASE),
      format!("{}vedAH/yajuH/goldman/", SITE_BASE)
    );
    assert_eq!(
      md_to_site_path("/vedAH/yajuH/goldman", "https://example.org/"),
      "https://example.org/vedAH/yajuH/goldman/"
    );
  }
}
