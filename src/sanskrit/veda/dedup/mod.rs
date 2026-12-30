//! Cross-Veda deduplication, Mūlam consolidation, static cleanup, and commentary pruning
//! ported from `doc_curation_projects/veda/dedup/`.

pub mod cascade;
pub mod commentary_merger;
pub mod matcher;
pub mod mulam_merger;
pub mod sarva_extractor;
pub mod static_fixer;
