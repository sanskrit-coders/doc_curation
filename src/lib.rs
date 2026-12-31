//! Port of the `doc_curation` Python package core to Rust.
//!
//! Layout mirrors the Python packages. Offline text logic lives here;
//! impure edges (network clients, LLM APIs, OCR/binary subprocesses,
//! selenium/playwright) stay as thin Python glue in the shell modules.

pub mod blog;
pub mod book_data;
pub mod colab_cdp;
pub mod ebook;
pub mod error;
pub mod hugo_site;
pub mod image;
pub mod kaggle_accounts;
pub mod legal;
pub mod legal_redact;
pub mod legal_rti;
pub mod llm;
pub mod mail_stream;
pub mod pdf;
pub mod remote_jobs;
pub mod sanskrit;
pub mod scraping;
pub mod tei;
pub mod translation;

pub use error::{DocError, Result};
