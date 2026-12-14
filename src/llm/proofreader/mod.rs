//! Port of `doc_curation.llm.proofreader` pure-text transforms.
//! LLM/VLM call orchestration stays in the Python shell.

pub mod guards;
pub mod prompts;
pub mod interleave_aligner;
pub mod translation_aligner;
pub mod cluster_splitter;
pub mod block_splitter;
pub mod cross_recension;
pub mod interleave_helper;
pub mod block_auditor;
pub mod accent_helper;
pub mod text_normalizer;
pub mod giant_block_fixer;
