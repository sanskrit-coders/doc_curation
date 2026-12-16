//! Port of `doc_curation.llm`.
//! LLM client rotators (gemini/claude/meta/opencode) stay in the Python shell;
//! proofreader text transforms port to `proofreader`.
pub mod antigravity_quota;
pub mod chunker;
pub mod configurer;
pub mod keys;
pub mod proofreader;
pub mod session;
pub mod translation_matcher;
