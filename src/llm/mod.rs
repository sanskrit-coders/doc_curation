//! Port of `doc_curation.llm`.

pub mod antigravity_quota;
pub mod backend;
pub mod chunker;
pub mod claude;
pub mod configurer;
pub mod gemini;
pub mod keys;
pub mod opencode;
pub mod proofreader;
pub mod session;
pub mod translation_matcher;

use md_curation::content_processor::{self, details::model::Detail};
use md_curation::file::{MdFile, Metadata};
use std::path::Path;

pub fn get_prompt(md_path: &Path, block_index: usize) -> Result<String, String> {
    let mut mf = MdFile::new(md_path.to_string_lossy().into_owned(), None);
    let (_, content) = mf.read().map_err(|e| e.to_string())?;
    content_processor::extract_codeblock(&content, block_index).map_err(|e| e.to_string())
}

pub fn dump_to_md(
    dest_path: &Path,
    prompt: &str,
    response_headers: &str,
    content: &str,
    metadata: Option<Metadata>,
) -> Result<(), String> {
    let mut mf = MdFile::new(dest_path.to_string_lossy().into_owned(), None);
    let d1 = Detail::new(Some("AI Prompt".into()), prompt.to_string())
        .to_md_html(Some(""))
        .map_err(|e| e.to_string())?;
    let d2 = Detail::new(Some("AI Response Headers".into()), response_headers.to_string())
        .to_md_html(Some(""))
        .map_err(|e| e.to_string())?;
    let combined = format!("{d1}\n\n{d2}\n\n{content}");
    let meta = match metadata {
        Some(m) => m,
        None if dest_path.exists() => mf.read().map_err(|e| e.to_string())?.0,
        None => Metadata::new(),
    };
    mf.dump_to_file(&meta, &combined, false, false)
        .map_err(|e| e.to_string())
}
