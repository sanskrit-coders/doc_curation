//! Port of the `doc_curation` Python package core to Rust.
//!
//! Layout mirrors the Python packages. Offline text logic lives here;
//! impure edges (network clients, LLM APIs, OCR/binary subprocesses,
//! selenium/playwright) stay as thin Python glue in the shell modules.

pub mod blog;
pub mod book_data;
pub mod csv_to_yaml_md;
pub mod ebook;
pub mod error;
pub mod hugo_site;
pub mod image;
pub mod llm;
pub mod mail_stream;
pub mod pdf;
pub mod sanskrit;
pub mod scraping;
pub mod tei;
pub mod translation;
pub mod utils;

pub use error::{DocError, Result};
