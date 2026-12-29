//! Port of `doc_curation.sanskrit.accent`.
//! Accent logic delegates to the `sanscript` crate; corpus/dict IO ports here.

pub mod kosha;
pub mod sandhi_check;
pub mod samasa;
pub mod us_converter;
pub mod reconciler;
pub mod validator;
pub mod samhita_splitter;
pub mod taittiriya_padapatha;
pub mod svarita_repair;
pub mod provenance;
pub mod backfill;
pub mod shatapatha;
pub mod shatapatha_solver;
pub mod auditor;
pub mod padapatha_fixer;
pub mod vyutpatti;
pub mod rebuild_dicts;
pub mod shatapatha_batch;
pub mod padapatha_samhita_audit;
pub mod stats;
pub mod tb_dicts;
pub mod vaikhanasa_621;
pub mod mula_recovery;
pub mod split_repair;
