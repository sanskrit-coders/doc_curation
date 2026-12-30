//! Pure-Rust Vedic corpus curation, deduplication, and sūtra inclusion pipelines
//! ported from `doc_curation_projects/veda/`.

pub mod block_parser;
pub mod dedup;
pub mod ks_ms;
pub mod norm;
pub mod paddhati_cleaner;
pub mod paippalada;
pub mod rk;
pub mod rk_ranganji;
pub mod suutra_includer;
pub mod taittiriya;
pub mod targets;
pub mod vaajasaneyi_dedup;
