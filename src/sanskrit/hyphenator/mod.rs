//! Port of `doc_curation.sanskrit.hyphenator`.
//!
//! Pure/algorithmic pieces are ported to Rust. ONNX inference stays in Python
//! (`neural_slp1.py`). Lexicon trie lookups are abstracted behind traits; Python
//! supplies a marisa-trie adapter.

pub mod slp1_codec;
pub mod iast;
pub mod mixed;
pub mod token_map;
pub mod lexicon;
